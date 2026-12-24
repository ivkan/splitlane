#![allow(dead_code)]

//! Agent-surface lifecycle operations for `SplitlaneApp`.
//!
//! Sibling of [`crate::app::workspace_ops`], which owns the container itself:
//! every method here is a thin state mutation on a container's parked agent
//! surfaces (`Workspace::threads`), followed by
//! [`cx.notify`] so the next render sees the change.
//!
//! `save_session` is invoked at the call site (matching the workspace_ops
//! pattern -- some op chains save once at the end, not after every step).

use gpui::Context;

use crate::SplitlaneApp;
use crate::project::{AgentsTarget, Thread};

/// Hard cap on parked agent surfaces per container.
pub const MAX_THREADS_PER_PROJECT: usize = 100;

/// Outcome of an op that may fail with a user-facing reason.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OpError {
    /// Too many containers already exist.
    ProjectLimitReached,
    /// Too many threads already exist in the target container.
    ThreadLimitReached,
    /// The target container index does not exist.
    ProjectNotFound,
    /// The target thread does not exist within the target container.
    ThreadNotFound,
}

impl SplitlaneApp {
    /// Append a Terminal Thread to `ws_idx`. Same shape as
    /// [`Self::add_thread`] but stamps [`crate::project::ThreadKind::Terminal`]
    /// and never touches `threads.db` - the PTY is the source of truth
    /// for Terminal Threads and no message rows exist to persist.
    /// `terminal_agent` is the CLI auto-launched on first PTY mount
    /// (`None` for a bare shell).
    pub(crate) fn add_terminal_thread(
        &mut self,
        ws_idx: usize,
        title: impl Into<String>,
        terminal_agent: Option<crate::agent_launcher::TerminalAgent>,
        cx: &mut Context<Self>,
    ) -> Result<u64, OpError> {
        let project = self
            .workspaces
            .get_mut(ws_idx)
            .ok_or(OpError::ProjectNotFound)?;
        if project.threads.len() >= MAX_THREADS_PER_PROJECT {
            return Err(OpError::ThreadLimitReached);
        }
        let thread =
            crate::project::Thread::new_terminal(title, project.cwd.clone(), terminal_agent);
        let id = thread.id;
        project.threads.push(thread);
        cx.notify();
        Ok(id)
    }

    /// [`Self::add_terminal_thread`] bound to an existing agent session
    /// instead of a freshly minted one - the data half of "open a session
    /// from history". The thread's first PTY mount resolves the adopted id to
    /// [`crate::agent_launcher::SessionBinding::Resume`], so the conversation
    /// is restored rather than replaced.
    ///
    /// Returns [`OpError::ThreadNotFound`] when the project already holds a
    /// thread bound to this session: two live PTYs writing one transcript is
    /// exactly the collision the forced session id exists to prevent, and the
    /// caller selects the existing thread instead.
    pub(crate) fn add_terminal_thread_for_session(
        &mut self,
        ws_idx: usize,
        title: impl Into<String>,
        terminal_agent: Option<crate::agent_launcher::TerminalAgent>,
        session_id: &str,
        session_cwd: Option<&str>,
        cx: &mut Context<Self>,
    ) -> Result<u64, OpError> {
        let project = self
            .workspaces
            .get_mut(ws_idx)
            .ok_or(OpError::ProjectNotFound)?;
        if project.threads.len() >= MAX_THREADS_PER_PROJECT {
            return Err(OpError::ThreadLimitReached);
        }
        if project
            .threads
            .iter()
            .any(|t| t.session_id.as_deref() == Some(session_id))
        {
            return Err(OpError::ThreadNotFound);
        }
        let (cwd, transcript_cwd) = session_placement(&project.cwd, session_cwd);
        let mut thread = crate::project::Thread::new_terminal_for_session(
            title,
            cwd,
            terminal_agent,
            session_id,
        );
        thread.transcript_cwd = transcript_cwd;
        let id = thread.id;
        project.threads.push(thread);
        cx.notify();
        Ok(id)
    }

    /// Index of the thread in `ws_idx` already bound to `session_id`.
    /// Lets the caller focus a session that is open rather than refusing to
    /// act on it.
    pub(crate) fn thread_idx_for_session(&self, ws_idx: usize, session_id: &str) -> Option<usize> {
        self.workspaces
            .get(ws_idx)?
            .threads
            .iter()
            .position(|t| t.session_id.as_deref() == Some(session_id))
    }

    /// Select a container's agent surface as the center target. Sets both the
    /// active container (`active_idx`) and the unified target so the rail
    /// highlight and the center stay in sync. Returns `Err` if either index is
    /// out of bounds.
    pub(crate) fn select_thread(
        &mut self,
        ws_idx: usize,
        thread_idx: usize,
        cx: &mut Context<Self>,
    ) -> Result<(), OpError> {
        let project = self
            .workspaces
            .get(ws_idx)
            .ok_or(OpError::ProjectNotFound)?;
        if thread_idx >= project.threads.len() {
            return Err(OpError::ThreadNotFound);
        }
        let cwd = project.cwd.clone();
        let thread = &project.threads[thread_idx];
        // Going to a session whose opener is folded opens the fold: Activity,
        // a notification and the palette all arrive here, and a session that
        // was gone to has to have a row to be selected in.
        if let Some(opener) = thread.opened_by.as_ref().map(|by| by.id) {
            self.folded_openers.remove(&opener);
        }
        let thread_id = thread.id;
        // An agent and a shell are different kinds to the ladder - "the left
        // half stays conversation, the right half stays terminal" is the whole
        // point of its first rung - and the rail's own test is the one that
        // decides which this is.
        let kind = if crate::app::agents_sidebar::is_shell_surface(thread) {
            crate::app::targeting::SurfaceKind::Shell
        } else {
            crate::app::targeting::SurfaceKind::Agent
        };
        self.spawn_agents_environment_git_refresh(cwd, cx);
        // Already open in a pane: nothing is replaced, its pane simply takes
        // focus. It is on screen next to whatever it was split beside, and
        // re-placing it would tear apart the composition the user built.
        if self.agent_surface_in_slot(ws_idx, thread_id, cx) {
            self.reveal_agent_in_slot(ws_idx, thread_id, cx);
            return Ok(());
        }
        self.active_idx = ws_idx;
        let target = AgentsTarget::Thread { ws_idx, thread_idx };
        let Some(view) = self.mount_agents_terminal_for_target(target, cx) else {
            return Err(OpError::ThreadNotFound);
        };
        // The ladder decides where it lands, and `place_surface` hands it the
        // keyboard through `pending_pane_focus`: opening something always
        // focuses it, and a rail click has no `Window` of its own.
        self.place_surface(ws_idx, kind, crate::pane::TabContent::Terminal(view), cx);
        Ok(())
    }

    /// Remove a thread by index within the given project. Returns
    /// the removed [`Thread`] so the caller can cascade-delete its
    /// row from `splitlane-threads`.
    pub(crate) fn remove_thread(
        &mut self,
        ws_idx: usize,
        thread_idx: usize,
        cx: &mut Context<Self>,
    ) -> Result<Thread, OpError> {
        let thread_id = self
            .workspaces
            .get(ws_idx)
            .ok_or(OpError::ProjectNotFound)?
            .threads
            .get(thread_idx)
            .ok_or(OpError::ThreadNotFound)?
            .id;
        let above = crate::app::orchestration::openers_above(thread_id, &self.opener_records());
        let removed = self.workspaces[ws_idx].threads.remove(thread_idx);
        // The sessions it opened go on naming it, and from here on the name
        // in their records is the only one there is. It was written when they
        // were opened, and the session may have been renamed since. The same
        // goes for who stood above it: without that, closing a session in the
        // middle of a tree would cut what is under it loose from the count
        // the tree shares, and from the sessions that answer for it.
        let last_name = crate::project::clean_sidebar_title(&removed.title)
            .unwrap_or_else(|| removed.title.clone());
        for thread in self
            .workspaces
            .iter_mut()
            .flat_map(|container| container.threads.iter_mut())
        {
            if let Some(opened_by) = thread.opened_by.as_mut()
                && opened_by.id == removed.id
            {
                opened_by.title = last_name.clone();
                opened_by.above = above.clone();
            }
        }
        // A surface showing in a slot has to leave the slot too, or deleting
        // its row would leave a running PTY in the layout with nothing in the
        // rail naming it - the one state from which an agent cannot be
        // reached, stopped, or resumed.
        self.remove_agent_from_slots(ws_idx, removed.id, cx);
        // Drop the cached Terminal Thread entity so its PTY is torn down
        // (the alacritty event loop sends `Msg::Shutdown` in `Drop`, see
        // `src/terminal/pty_session.rs`) - and end what was running under it,
        // which the teardown alone does not.
        self.end_removed_session(&removed, cx);
        // Its worktree goes with it, if it was the session's own and holds
        // nothing anybody would miss.
        self.release_session_worktree(ws_idx, &removed.cwd, cx);
        // Keep the unified target in range. Only a target pointing
        // into THIS project's thread list is affected; a different
        // container's target is left untouched. Removing the
        // selected thread clears the target (falls back to the picker);
        // removing an earlier sibling shifts the index down.
        cx.notify();
        Ok(removed)
    }
}

/// How long a session's jobs are given to exit on their own before they are
/// killed. An agent uses it to close its transcript.
#[cfg(unix)]
const JOB_EXIT_GRACE: std::time::Duration = std::time::Duration::from_millis(500);

impl SplitlaneApp {
    /// End what a deleted session ran, shown in this window or not.
    ///
    /// A session with a terminal has it dropped and its processes ended. A
    /// session this window has not shown yet has no terminal, and may still
    /// be running in the session host from an earlier window: that one is
    /// ended there, by the id its record keeps.
    ///
    /// Called once the record is out of the rail, so that any record still
    /// in it is somebody else's.
    pub(crate) fn end_removed_session(
        &mut self,
        thread: &crate::project::Thread,
        cx: &mut Context<Self>,
    ) {
        match self
            .agents_view
            .agents_terminal_view_cache
            .remove(&thread.id)
        {
            Some(view) => Self::end_session_processes(view, cx),
            // Not while another record still names the same host session:
            // that one would be left with a session that is gone.
            None => {
                if let Some(session) = thread.host_session.as_deref()
                    && !self
                        .workspaces
                        .iter()
                        .flat_map(|container| container.threads.iter())
                        .any(|other| {
                            other.id != thread.id && other.host_session.as_deref() == Some(session)
                        })
                {
                    crate::terminal::held_sessions::end_by_id(session);
                }
            }
        }
    }

    /// Drop a deleted session's terminal and end the processes under it.
    ///
    /// Dropping the terminal closes the PTY, and the teardown signals the
    /// shell's process group. An agent is not in that group
    /// ([`crate::process_tree::JobGroups`]), so without this a deleted
    /// session's agent went on running with no row and no pane: the dialog
    /// that says the session is stopped was not telling the truth, and an
    /// opener that closed a session to stop it spending had not stopped it.
    ///
    /// The view is kept alive across the read, because the read needs the
    /// tree as it is while the shell is still there to be the parent.
    pub(crate) fn end_session_processes(
        view: gpui::Entity<crate::terminal::view::TerminalView>,
        cx: &mut Context<Self>,
    ) {
        #[cfg(unix)]
        {
            let (pty_child, exited) = {
                let terminal = &view.read(cx).terminal;
                (terminal.child_pid, terminal.exited.is_some())
            };
            // Nothing spawned, or the shell is gone and its pid with it.
            if pty_child == 0 || exited {
                return;
            }
            cx.spawn(async move |_, _cx: &mut gpui::AsyncApp| {
                let jobs =
                    smol::unblock(move || crate::process_tree::JobGroups::under(pty_child)).await;
                drop(view);
                if jobs.is_empty() {
                    return;
                }
                jobs.signal(libc::SIGTERM);
                smol::Timer::after(JOB_EXIT_GRACE).await;
                jobs.signal(libc::SIGKILL);
            })
            .detach();
        }
        // Windows closes the pseudoconsole with the terminal, which ends the
        // processes attached to it. That it reaches an agent's whole tree
        // there has not been checked on a machine.
        #[cfg(not(unix))]
        {
            let _ = cx;
            drop(view);
        }
    }
}

/// The home directory as a container cwd. Cross-platform via
/// `dirs::home_dir()` - never `$HOME` raw, never a hardcoded POSIX path.
/// Documented fallback chain when home cannot be resolved: the current working
/// directory, then `"."` (always a valid relative cwd). Never panics.
pub(crate) fn home_container_cwd() -> String {
    dirs::home_dir()
        .map(|p| p.to_string_lossy().into_owned())
        .or_else(|| {
            std::env::current_dir()
                .ok()
                .map(|p| p.to_string_lossy().into_owned())
        })
        .unwrap_or_else(|| ".".to_string())
}

fn now_unix_millis() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Where a session opened from history runs, and where its transcript is
/// filed when that is somewhere else.
///
/// A session that started in one of the project's worktrees runs there again
/// while the worktree is on disk. Once it is gone the session runs in the
/// project folder, and the surface keeps the worktree's path, because the CLI
/// goes on writing the transcript it filed there. Only a worktree of this
/// project is taken: the directory comes from a file on disk, and becomes a
/// cwd.
pub(crate) fn session_placement(
    project_cwd: &str,
    session_cwd: Option<&str>,
) -> (String, Option<String>) {
    let worktree_cwd = session_cwd.filter(|dir| {
        crate::agent_sessions::worktree_roots(project_cwd)
            .iter()
            .any(|root| crate::agent_sessions::cwd_within(dir, root))
    });
    match worktree_cwd {
        Some(dir) if std::path::Path::new(dir).is_dir() => (dir.to_string(), None),
        Some(dir) => (project_cwd.to_string(), Some(dir.to_string())),
        None => (project_cwd.to_string(), None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn home_container_cwd_never_empty() {
        let cwd = home_container_cwd();
        assert!(!cwd.trim().is_empty());
    }

    #[test]
    fn a_session_from_a_live_worktree_runs_in_it() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let project = tmp.path().join("app");
        let worktree = tmp.path().join("app.worktrees").join("topic");
        std::fs::create_dir_all(&worktree).expect("mkdir");
        let (project, worktree) = (
            project.to_string_lossy().into_owned(),
            worktree.to_string_lossy().into_owned(),
        );
        assert_eq!(
            session_placement(&project, Some(&worktree)),
            (worktree.clone(), None)
        );
    }

    #[test]
    fn a_session_from_a_removed_worktree_runs_in_the_project_and_keeps_its_transcript() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let project = tmp.path().join("app").to_string_lossy().into_owned();
        let gone = tmp
            .path()
            .join("app.worktrees")
            .join("topic")
            .to_string_lossy()
            .into_owned();
        assert_eq!(
            session_placement(&project, Some(&gone)),
            (project.clone(), Some(gone.clone()))
        );
    }

    #[test]
    fn a_directory_outside_the_projects_worktrees_is_not_taken() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let project = tmp.path().join("app").to_string_lossy().into_owned();
        let elsewhere = tmp.path().join("other").to_string_lossy().into_owned();
        std::fs::create_dir_all(&elsewhere).expect("mkdir");
        assert_eq!(
            session_placement(&project, Some(&elsewhere)),
            (project.clone(), None)
        );
        assert_eq!(
            session_placement(&project, Some(&project)),
            (project.clone(), None)
        );
        assert_eq!(session_placement(&project, None), (project.clone(), None));
    }
}
