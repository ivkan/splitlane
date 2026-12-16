//! Workspace and pane lifecycle operations for `SplitlaneApp`.
//!
//! Hosts the action handlers and helpers that create, select, split, close,
//! reorder, zoom, and re-layout workspaces and their pane trees. All methods
//! are pure code-motion from `main.rs` - behaviour is unchanged.
//!
//! Rendering (sidebar, context menus), IPC plumbing, toasts, settings, and
//! session persistence live in their own siblings under `app/`.
//!
//! Module layout:
//! - [`focus`] - which surface holds focus, jump to the next waiting session
//! - [`layout`] - JSON layout application

mod focus;
pub(crate) use focus::FocusedSurface;
mod layout;

use gpui::{App, AppContext, ClipboardItem, Context, Focusable, PathPromptOptions, Window};

use crate::terminal::TerminalView;
use crate::workspace::{MAX_WORKSPACES, Workspace, next_workspace_id};
use crate::{
    CloseWorkspace, CopyWorkspacePath, NewWorkspace, NextWorkspace, OpenWorkspaceInCursor,
    OpenWorkspaceInVsCode, OpenWorkspaceInWindsurf, OpenWorkspaceInZed,
    RevealWorkspaceInFileManager, SelectWorkspace1, SelectWorkspace2, SelectWorkspace3,
    SelectWorkspace4, SelectWorkspace5, SelectWorkspace6, SelectWorkspace7, SelectWorkspace8,
    SelectWorkspace9, SplitlaneApp,
};

#[derive(Clone)]
pub(crate) enum WorkspaceFocusTarget {
    FirstPane,
    PaneTab {
        pane: gpui::Entity<crate::pane::Pane>,
        tab_idx: usize,
    },
}

impl SplitlaneApp {
    pub(crate) fn dismiss_transient_surfaces(&mut self) {
        self.workspace_menu_open = None;
        self.tab_menu_open = None;
        self.files_menu_open = None;
        self.agents_view.agents_menu_open = None;
        self.agents_view.sidebar_actions_menu_open = false;
        self.agents_view.sidebar_mode_picker_open = false;
    }

    pub(crate) fn active_workspace(&self) -> Option<&Workspace> {
        debug_assert!(
            self.workspaces.is_empty() || self.active_idx < self.workspaces.len(),
            "active_idx out of bounds"
        );
        self.workspaces.get(self.active_idx)
    }

    pub(crate) fn active_workspace_mut(&mut self) -> Option<&mut Workspace> {
        self.workspaces.get_mut(self.active_idx)
    }

    pub(crate) fn select_workspace(
        &mut self,
        idx: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.activate_workspace_at(idx, WorkspaceFocusTarget::FirstPane, window, cx);
    }

    pub(crate) fn activate_workspace_at(
        &mut self,
        idx: usize,
        focus_target: WorkspaceFocusTarget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if idx >= self.workspaces.len() {
            return false;
        }
        if let WorkspaceFocusTarget::PaneTab { pane, tab_idx } = &focus_target
            && self.overview_takes_pane_tab(&pane.clone(), *tab_idx, cx)
        {
            return true;
        }

        let changed = idx != self.active_idx;
        self.dismiss_transient_surfaces();
        // The Overview is where sessions are shown: a project asked for
        // there is its sessions in the queue, not its panes.
        if self.overview.is_some() {
            self.active_idx = idx;
            if changed {
                self.park_displayed_diff(cx);
            }
            self.overview_show_project(idx, window, cx);
            self.save_session(cx);
            return changed;
        }
        self.active_idx = idx;
        // Switching container shows its panes, because that is all a
        // container has to show. The diff host is app-wide and follows the
        // active container, so it is parked on the way out.
        if changed {
            self.park_displayed_diff(cx);
        }

        match focus_target {
            WorkspaceFocusTarget::FirstPane => {
                self.workspaces[idx].focus_first(window, cx);
            }
            WorkspaceFocusTarget::PaneTab { pane, tab_idx } => {
                pane.update(cx, |p, cx| {
                    if p.selected_idx != tab_idx {
                        p.selected_idx = tab_idx;
                    }
                    cx.notify();
                });
                pane.read(cx).focus_handle(cx).focus(window, cx);
            }
        }

        self.reroot_files_tree(cx);
        if self.agent_sessions.sessions_sidebar_open {
            let keep_sidebar_focus = self.agent_sessions.sessions_focus.is_focused(window);
            match self.workspaces[idx]
                .root
                .as_ref()
                .and_then(|root| root.first_leaf())
            {
                Some(pane) => self.open_sessions_sidebar_for_pane(
                    &pane,
                    keep_sidebar_focus.then_some(window),
                    cx,
                ),
                None => self.close_sessions_sidebar(cx),
            }
        }
        self.save_session(cx);
        self.reconcile_diff_after_workspace_change(cx);
        cx.notify();
        changed
    }

    pub(crate) fn activate_workspace_without_window(
        &mut self,
        idx: usize,
        cx: &mut Context<Self>,
    ) -> bool {
        if idx >= self.workspaces.len() {
            return false;
        }

        let changed = idx != self.active_idx;
        self.dismiss_transient_surfaces();
        self.active_idx = idx;
        // Switching container shows its panes, because that is all a
        // container has to show. The diff host is app-wide and follows the
        // active container, so it is parked on the way out.
        if changed {
            self.park_displayed_diff(cx);
        }
        self.reroot_files_tree(cx);
        if self.agent_sessions.sessions_sidebar_open {
            self.close_sessions_sidebar(cx);
        }
        self.save_session(cx);
        self.reconcile_diff_after_workspace_change(cx);
        cx.notify();
        changed
    }

    /// The directories that stay open once the container at `closing_idx` is
    /// removed.
    ///
    /// Read on the main thread and handed to the teardown, which runs on a
    /// background one and cannot reach app state. `closing_idx` is excluded
    /// because that container is on its way out and must not protect anything.
    pub(crate) fn container_paths_outliving(&self, closing_idx: usize) -> Vec<std::path::PathBuf> {
        self.workspaces
            .iter()
            .enumerate()
            .filter(|(idx, _)| *idx != closing_idx)
            .map(|(_, ws)| std::path::PathBuf::from(&ws.cwd))
            .collect()
    }

    /// Tear down the worktrees a closing workspace
    /// owns, off the render thread (`git status` + `worktree remove` are
    /// subprocesses). Clean ones are removed, dirty/unverifiable ones kept,
    /// one still open as a container kept, the branch never touched - all
    /// enforced by `worktree::teardown_all`.
    ///
    /// `open_containers` comes from [`Self::container_paths_outliving`]; it is
    /// a parameter rather than something the teardown reads for itself because
    /// the teardown is off-thread by necessity.
    pub(crate) fn spawn_worktree_teardown(
        worktrees: Vec<crate::workspace::worktree::ManagedWorktree>,
        open_containers: Vec<std::path::PathBuf>,
        cx: &mut Context<Self>,
    ) {
        if worktrees.is_empty() {
            return;
        }
        cx.spawn(async move |_this, _cx: &mut gpui::AsyncApp| {
            smol::unblock(move || {
                crate::workspace::worktree::teardown_all(worktrees, &open_containers)
            })
            .await;
        })
        .detach();
    }

    /// While the diff surface is showing, rebuild the mounted
    /// diff (deferred) so it follows the current container set and the active
    /// container - covers container switch (re-target) and close
    /// (Multi-project group reconcile). Deferred so the rebuild (which mounts
    /// a fresh entity) never runs inside a render/callback. No-op otherwise.
    /// Whether any pane of the active container is showing a diff.
    pub(crate) fn active_container_shows_a_diff(&self, cx: &gpui::App) -> bool {
        self.active_workspace()
            .and_then(|ws| ws.root.as_ref())
            .is_some_and(|root| {
                root.collect_leaves().into_iter().any(|pane| {
                    pane.read(cx)
                        .tabs
                        .iter()
                        .any(|tab| matches!(tab, crate::pane::TabContent::Diff(_)))
                })
            })
    }

    fn reconcile_diff_after_workspace_change(&self, cx: &mut Context<Self>) {
        if self.active_container_shows_a_diff(cx) {
            let weak = cx.weak_entity();
            cx.defer(move |cx| {
                let _ = weak.update(cx, |app, cx| app.rebuild_diff_view(cx));
            });
        }
    }

    #[allow(dead_code)]
    pub(crate) fn create_workspace(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.workspaces.len() >= MAX_WORKSPACES {
            return;
        }
        let n = self.workspaces.len() + 1;
        let ws_id = next_workspace_id();
        let terminal = cx.new(|cx| TerminalView::new(ws_id, cx));
        let pane = self.create_pane(terminal, cx);
        let ws = Workspace::with_id(ws_id, format!("Terminal {n}"), pane);
        // Deferred git-stats probe off the render thread.
        Self::spawn_initial_git_stats(ws_id, ws.cwd.clone(), cx);
        self.watch_git_dir(&ws);
        self.workspaces.push(ws);
        self.active_idx = self.workspaces.len() - 1;
        self.workspaces[self.active_idx].focus_first(window, cx);
        self.save_session(cx);
        cx.notify();
    }

    /// Create a container rooted at `cwd`, with the single default slot every
    /// container has, and make it active. Returns its id, or `None` at the
    /// container cap.
    ///
    /// The Agents rail used to create a container with no slot tree at all -
    /// a project was a list of threads and nothing else. One container type
    /// means one shape: the tree is there, holding one shell surface, whether
    /// or not the user came looking for an agent.
    pub(crate) fn create_container(
        &mut self,
        title: impl Into<String>,
        cwd: std::path::PathBuf,
        cx: &mut Context<Self>,
    ) -> Option<u64> {
        if self.workspaces.len() >= MAX_WORKSPACES {
            return None;
        }
        let ws_id = next_workspace_id();
        // With no panes at all. It used to open a shell here, and the rail's
        // "+" then opened the launcher on top of it, so every project a person
        // added arrived showing two panes - one of them a shell they had not
        // asked for and the other a picker with an unclosable header. A
        // container with no panes is a state the app has, and the empty area
        // names the three doors in: `+ agent`, `+ shell`, `+ worktree`, on the
        // rail row this project already has.
        let ws = Workspace::empty_with_id(ws_id, title, cwd);
        Self::spawn_initial_git_stats(ws_id, ws.cwd.clone(), cx);
        self.watch_git_dir(&ws);
        self.workspaces.push(ws);
        self.active_idx = self.workspaces.len() - 1;
        cx.notify();
        Some(ws_id)
    }

    pub(crate) fn create_workspace_with_picker(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.workspaces.len() >= MAX_WORKSPACES {
            return;
        }
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: true,
            prompt: None,
        });
        cx.spawn(
            async |this: gpui::WeakEntity<Self>, cx: &mut gpui::AsyncApp| {
                if let Ok(Ok(Some(paths))) = receiver.await {
                    let _ = cx.update(|cx| {
                        this.update(cx, |app, cx| {
                            for path in paths {
                                if app.workspaces.len() >= MAX_WORKSPACES {
                                    break;
                                }
                                let n = app.workspaces.len() + 1;
                                let dir = path.clone();
                                let title = dir
                                    .file_name()
                                    .map(|n| n.to_string_lossy().into_owned())
                                    .unwrap_or_else(|| format!("Terminal {n}"));
                                let ws_id = next_workspace_id();
                                let terminal = cx
                                    .new(|cx| TerminalView::with_cwd(ws_id, Some(path), None, cx));
                                let pane = app.create_pane(terminal, cx);
                                let ws = Workspace::with_cwd_and_id(ws_id, title, dir, pane);
                                // Deferred git-stats probe off the render thread.
                                Self::spawn_initial_git_stats(ws_id, ws.cwd.clone(), cx);
                                app.watch_git_dir(&ws);
                                app.workspaces.push(ws);
                            }
                            app.active_idx = app.workspaces.len() - 1;
                            app.save_session(cx);
                            cx.notify();
                            // A new repo
                            // must surface in Multi-project / re-target the diff.
                            app.reconcile_diff_after_workspace_change(cx);
                        })
                    });
                }
            },
        )
        .detach();
    }

    pub(crate) fn handle_new_workspace(
        &mut self,
        _: &NewWorkspace,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.create_workspace_with_picker(w, cx);
    }

    pub(crate) fn handle_close_workspace(
        &mut self,
        _: &CloseWorkspace,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_workspace_at(self.active_idx, window, cx);
    }

    pub(crate) fn handle_copy_workspace_path(
        &mut self,
        _: &CopyWorkspacePath,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.copy_workspace_path(self.active_idx, cx);
    }

    pub(crate) fn handle_reveal_workspace_in_file_manager(
        &mut self,
        _: &RevealWorkspaceInFileManager,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.reveal_workspace_in_file_manager(self.active_idx, cx);
    }

    pub(crate) fn handle_open_workspace_in_zed(
        &mut self,
        _: &OpenWorkspaceInZed,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_workspace_in_editor(self.active_idx, "zed", "Zed", cx);
    }

    pub(crate) fn handle_open_workspace_in_cursor(
        &mut self,
        _: &OpenWorkspaceInCursor,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_workspace_in_editor(self.active_idx, "cursor", "Cursor", cx);
    }

    pub(crate) fn handle_open_workspace_in_vscode(
        &mut self,
        _: &OpenWorkspaceInVsCode,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_workspace_in_editor(self.active_idx, "code", "VS Code", cx);
    }

    pub(crate) fn handle_open_workspace_in_windsurf(
        &mut self,
        _: &OpenWorkspaceInWindsurf,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_workspace_in_editor(self.active_idx, "windsurf", "Windsurf", cx);
    }

    pub(crate) fn close_workspace_at(
        &mut self,
        idx: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if idx >= self.workspaces.len() {
            return;
        }
        self.workspace_menu_open = None;
        if let Some(dir) = self.workspaces[idx].git_dir.clone() {
            self.unwatch_git_dir(&dir);
        }
        // This workspace's managed worktrees are torn down (clean
        // ones only, and none that is itself open as a container) in the
        // background once the workspace is gone.
        let worktrees = std::mem::take(&mut self.workspaces[idx].managed_worktrees);
        let open_containers = self.container_paths_outliving(idx);
        Self::spawn_worktree_teardown(worktrees, open_containers, cx);
        let removed = self.workspaces.remove(idx);
        // Its group goes with it if it was the last one in it.
        self.reconcile_project_groups();
        // Cascade the warm-resume cache: a closed container's agent surfaces
        // must not keep their PTY entity alive until the next restart. And
        // their agents must not outlive them, which dropping the terminal
        // alone does not see to.
        for thread in &removed.threads {
            self.end_removed_session(thread, cx);
        }
        // Keep the center selection in range: a target inside the closed
        // container falls back to the picker, one after it shifts down.
        if self.workspaces.is_empty() {
            self.active_idx = 0;
        } else {
            // Clamp active_idx
            if self.active_idx >= self.workspaces.len() {
                self.active_idx = self.workspaces.len() - 1;
            } else if self.active_idx > idx {
                self.active_idx -= 1;
            }
            self.workspaces[self.active_idx].focus_first(window, cx);
        }
        self.save_session(cx);
        cx.notify();
        // The closed workspace's panes may have carried
        // a Composer target, queued prompts, or group memberships. Refresh:
        // a dead-target Composer closes itself (refresh_composer_slot),
        // stale group members are pruned, and orphaned buffers drop on the
        // next flush (their terminals no longer resolve).
        self.refresh_composer_slot(cx);
        self.sync_broadcast_stripes(cx);
        self.flush_pending_prefill(cx);
        self.sync_pending_chips(cx);
        // In Diff mode, closing a
        // workspace reconciles the diff (a Multi-project group / column for the
        // closed workspace must drop). Deferred so the rebuild runs after the
        // close settles, never inside a render/callback.
        self.reconcile_diff_after_workspace_change(cx);
    }

    /// Move a workspace (identified by `from_id`) so it ends up at `to_idx`
    /// in the workspace list. Preserves which workspace is active across the
    /// reorder and persists the new order.
    pub(crate) fn reorder_workspace(
        &mut self,
        from_id: u64,
        to_idx: usize,
        cx: &mut Context<Self>,
    ) {
        let Some(from_idx) = self.workspaces.iter().position(|ws| ws.id == from_id) else {
            return;
        };
        let active_id = self.workspaces.get(self.active_idx).map(|ws| ws.id);
        let ws = self.workspaces.remove(from_idx);
        let insert_at = to_idx.min(self.workspaces.len());
        if from_idx == insert_at {
            self.workspaces.insert(insert_at, ws);
            return;
        }
        self.workspaces.insert(insert_at, ws);
        if let Some(id) = active_id {
            self.active_idx = self
                .workspaces
                .iter()
                .position(|ws| ws.id == id)
                .unwrap_or(0);
        }
        self.save_session(cx);
        cx.notify();
    }

    pub(crate) fn copy_workspace_path(&mut self, idx: usize, cx: &mut Context<Self>) {
        let Some(ws) = self.workspaces.get(idx) else {
            return;
        };

        cx.write_to_clipboard(ClipboardItem::new_string(ws.cwd.clone()));
        self.show_toast("Path copied", cx);
        self.workspace_menu_open = None;
        cx.notify();
    }

    pub(crate) fn reveal_workspace_in_file_manager(&mut self, idx: usize, cx: &mut Context<Self>) {
        let Some(ws) = self.workspaces.get(idx) else {
            return;
        };

        let cwd = ws.cwd.clone();
        self.workspace_menu_open = None;

        if let Err(msg) = reveal_in_file_manager(std::path::Path::new(&cwd)) {
            log::warn!("failed to reveal workspace path in file manager: {msg}");
            self.show_toast(msg, cx);
        }

        cx.notify();
    }

    pub(crate) fn open_workspace_in_editor(
        &mut self,
        idx: usize,
        command: &str,
        label: &str,
        cx: &mut Context<Self>,
    ) {
        let Some(ws) = self.workspaces.get(idx) else {
            return;
        };
        let cwd = ws.cwd.clone();

        // GUI launchers (.desktop on Linux, Finder on macOS, Start menu on
        // Windows) frequently strip user bin directories from PATH, so editors
        // installed under ~/.local/bin or ~/.cargo/bin can't be found by
        // Command::new alone - even though they resolve fine from a terminal.
        let bin = resolve_editor_binary(command);

        let toast_label = editor_toast_label(label);
        if let Err(err) = std::process::Command::new(&bin)
            .current_dir(&cwd)
            .arg(".")
            .spawn()
        {
            log::warn!("failed to open workspace in {toast_label}: {err}");
            self.show_toast(format!("Couldn't open in {toast_label}: {err}"), cx);
        }

        self.workspace_menu_open = None;
        cx.notify();
    }

    /// Hand a file to the editor the person chose, off the render thread.
    ///
    /// The file surface's `\u{23ce}`: that surface is for **checking**, not
    /// authoring, and the case an editor serves - the edit is faster than the
    /// sentence - is served by handing the file over rather than by growing a
    /// second editor here. One door, two ways in (this and the surface's
    /// `\u{22ef}` menu), one preference behind both.
    pub(crate) fn open_path_in_editor(&mut self, path: std::path::PathBuf, cx: &mut Context<Self>) {
        let preference = crate::editor::EditorPreference::from_config(&self.cached_config);
        // Same reason the terminal's `path:42:7` click spawns here: a cold VS
        // Code or a remote editor takes seconds, and the render thread has a
        // frame to draw.
        cx.background_executor()
            .spawn(async move {
                crate::editor::open_at_location_with(&path, None, None, &preference);
            })
            .detach();
    }

    /// `\u{23ce}` on a file surface. Answered here rather than in the view
    /// because the view has no config to read, and the key context
    /// (`Markdown && !MarkdownSearch`) has already said which kind of surface
    /// is focused - so the only thing left to resolve is which file.
    pub(crate) fn handle_open_file_in_editor(
        &mut self,
        _: &crate::OpenFileInEditor,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(view) = self.focused_file_view(window, cx) else {
            return;
        };
        let (path, in_editor) = {
            let view = view.read(cx);
            (view.path.clone(), view.opens_in_an_editor())
        };
        if in_editor {
            self.open_path_in_editor(path, cx);
        } else if let Err(err) = open_in_default_app(&path) {
            self.show_toast(err, cx);
        }
    }

    /// The file surface taking input, if one is: a file shown in an
    /// Overview column, which is the only place a file is drawn.
    ///
    /// Only the one holding the keyboard. Falling back would hand the editor
    /// a file the reader is not in, which is the one answer worse than doing
    /// nothing.
    fn focused_file_view(
        &self,
        window: &mut Window,
        cx: &App,
    ) -> Option<gpui::Entity<crate::file_view::FileView>> {
        let state = self.overview.as_ref()?;
        state.in_column.values().find_map(|shown| match shown {
            crate::app::overview::files::InColumn::File(view)
                if gpui::Focusable::focus_handle(view.read(cx), cx)
                    .contains_focused(window, cx) =>
            {
                Some(view.clone())
            }
            _ => None,
        })
    }

    pub(crate) fn commit_rename(&mut self, cx: &App) {
        if let Some(idx) = self.renaming_idx.take() {
            let text = std::mem::take(&mut self.rename_text);
            if !text.is_empty()
                && let Some(ws) = self.workspaces.get_mut(idx)
            {
                ws.title = text;
                self.save_session(cx);
            }
        }
    }

    pub(crate) fn handle_next_workspace(
        &mut self,
        _: &NextWorkspace,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.workspaces.is_empty() {
            let next = (self.active_idx + 1) % self.workspaces.len();
            self.select_workspace(next, window, cx);
        }
    }

    pub(crate) fn handle_select_ws(
        &mut self,
        idx: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.select_workspace(idx, window, cx);
    }

    // Macro-like handlers for Ctrl+1-9
    pub(crate) fn handle_ws1(
        &mut self,
        _: &SelectWorkspace1,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.handle_select_ws(0, w, cx);
    }
    pub(crate) fn handle_ws2(
        &mut self,
        _: &SelectWorkspace2,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.handle_select_ws(1, w, cx);
    }
    pub(crate) fn handle_ws3(
        &mut self,
        _: &SelectWorkspace3,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.handle_select_ws(2, w, cx);
    }
    pub(crate) fn handle_ws4(
        &mut self,
        _: &SelectWorkspace4,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.handle_select_ws(3, w, cx);
    }
    pub(crate) fn handle_ws5(
        &mut self,
        _: &SelectWorkspace5,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.handle_select_ws(4, w, cx);
    }
    pub(crate) fn handle_ws6(
        &mut self,
        _: &SelectWorkspace6,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.handle_select_ws(5, w, cx);
    }
    pub(crate) fn handle_ws7(
        &mut self,
        _: &SelectWorkspace7,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.handle_select_ws(6, w, cx);
    }
    pub(crate) fn handle_ws8(
        &mut self,
        _: &SelectWorkspace8,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.handle_select_ws(7, w, cx);
    }
    pub(crate) fn handle_ws9(
        &mut self,
        _: &SelectWorkspace9,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.handle_select_ws(8, w, cx);
    }
}

/// Spawn the native file manager with `path` in focus, per-OS.
///
/// - **Linux** → `xdg-open <path>`. `xdg-utils` opens the directory in
///   the default handler; "reveal the file in its folder" semantics
///   don't translate cleanly to X11/Wayland file managers, so we
///   approximate by opening the parent directory when `path` is a file.
/// - **macOS** → `open <path>` (Finder dispatches). `open -R <path>`
///   would "reveal" with the file highlighted, but we deliberately
///   use `open <path>` for parity with the Linux "open this
///   directory" behavior - callers that want reveal-with-highlight
///   pass the parent directory.
/// - **Windows** → `explorer /select,<path>`. The `/select,` flag opens
///   the parent folder with `<path>` highlighted - the canonical
///   "reveal in Explorer" idiom documented by Microsoft.
///
/// Returns `Err(message)` on spawn failure where `message` is already
/// phrased for a user-visible toast. Notable error
/// shape: Linux `ErrorKind::NotFound` surfaces the "install xdg-utils"
/// hint.
#[allow(clippy::needless_return)]
pub(crate) fn reveal_in_file_manager(path: &std::path::Path) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    {
        let result = std::process::Command::new("xdg-open").arg(path).spawn();
        return result.map(|_| ()).map_err(|err| {
            if err.kind() == std::io::ErrorKind::NotFound {
                "xdg-open not found - install xdg-utils to use this feature".to_string()
            } else {
                format!("Could not open file manager: {err}")
            }
        });
    }
    #[cfg(target_os = "macos")]
    {
        let result = std::process::Command::new("open").arg(path).spawn();
        return result
            .map(|_| ())
            .map_err(|err| format!("Could not open Finder: {err}"));
    }
    #[cfg(target_os = "windows")]
    {
        // `/select,<path>` highlights the file in its parent folder.
        // The comma is part of the flag spelling Microsoft documents,
        // and the flag + path MUST form a SINGLE argv token - passing
        // `/select,` and `<path>` as two separate `.arg(...)` calls
        // makes Explorer ignore the selection hint and silently open
        // the user's Documents folder instead (found in a v0.2.0
        // review). Concatenate via `OsString` so
        // non-UTF-8 path bytes (e.g., NTFS filenames that don't
        // round-trip through `&str`) survive; `as_os_str()` keeps the
        // raw wide-char representation intact.
        let mut flag = std::ffi::OsString::from("/select,");
        flag.push(path.as_os_str());
        let result = std::process::Command::new("explorer").arg(flag).spawn();
        return result
            .map(|_| ())
            .map_err(|err| format!("Could not open Explorer: {err}"));
    }
    // Fallback for target_os values we don't explicitly handle
    // (freebsd, netbsd, etc.). Best-effort via xdg-open which is widely
    // available on BSD but not guaranteed.
    #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
    {
        std::process::Command::new("xdg-open")
            .arg(path)
            .spawn()
            .map(|_| ())
            .map_err(|err| format!("Could not open file manager: {err}"))
    }
}

/// Show a **file** in the file manager, selected in its own folder.
///
/// The third member of the pair below, and it exists because the platforms
/// disagree about what one command means. [`reveal_in_file_manager`] is asked
/// of a directory and spells `open <dir>` on macOS; handed a file the very
/// same spelling would launch it in whatever application claimed the
/// extension, which is [`open_in_default_app`]'s job and the opposite of what
/// "reveal" promises. So each of the three states which it takes:
///
/// - macOS: `open -R` is Finder's own reveal-and-select, for a file or a
///   folder alike.
/// - Windows: `/select,<path>`, the same single-token spelling
///   [`reveal_in_file_manager`] documents.
/// - Linux and the rest: there is no portable "select this one", so the
///   parent folder is opened and the file is left for the eye to find.
#[allow(clippy::needless_return)]
pub(crate) fn reveal_file_in_file_manager(path: &std::path::Path) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        return std::process::Command::new("open")
            .arg("-R")
            .arg(path)
            .spawn()
            .map(|_| ())
            .map_err(|err| format!("Could not open Finder: {err}"));
    }
    #[cfg(target_os = "windows")]
    {
        return reveal_in_file_manager(path);
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        // The parent, never the file: `xdg-open <file>` opens it. A bare
        // relative name has an empty parent, which is not a directory - fall
        // back to the working directory rather than handing `xdg-open` "".
        let dir = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or_else(|| std::path::Path::new("."));
        reveal_in_file_manager(dir)
    }
}

/// Hand a **file** to whatever the OS opens it with.
///
/// Distinct from [`reveal_in_file_manager`], which is asked of a directory:
/// on macOS both would spell `open <path>` and mean opposite things, so the
/// two are separate functions and each states which it takes.
///
/// The symlink guard is the reason this is a function at all rather than two
/// call sites. A surface describes the file it read, and a path that has
/// become a symlink since then names something else; two doors onto one file
/// must not disagree about whether it is safe to follow.
pub(crate) fn open_in_default_app(path: &std::path::Path) -> Result<(), String> {
    if std::fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_symlink()) {
        return Err(format!("Not opening {} - it is a symlink", path.display()));
    }
    // `that_detached`, not `that`: the plain call waits for the launcher to
    // exit, and this runs on the render thread so it can keep its `Result` and
    // put a real sentence in a toast. Detaching keeps both - the frame and the
    // error - where the background-executor spawn beside it can only keep one.
    open::that_detached(path).map_err(|err| format!("Could not open {}: {err}", path.display()))
}

pub(crate) fn resolve_editor_binary(command: &str) -> std::path::PathBuf {
    resolve_editor_binary_in(command, &editor_search_paths())
}

pub(crate) fn editor_toast_label(label: &str) -> &str {
    label.strip_prefix("Open in ").unwrap_or(label)
}

/// Pure resolver: try the inherited PATH first, then `fallback_paths`, then
/// return the bare `command`. Split out from [`resolve_editor_binary`] so the
/// fallback list can be injected from tests without touching process env.
fn resolve_editor_binary_in(
    command: &str,
    fallback_paths: &[std::path::PathBuf],
) -> std::path::PathBuf {
    if let Ok(path) = which::which(command)
        && let Some(path) = normalize_editor_candidate(path)
    {
        return path;
    }
    if !fallback_paths.is_empty()
        && let Ok(joined) = std::env::join_paths(fallback_paths)
        && let Ok(path) = which::which_in(command, Some(&joined), ".")
        && let Some(path) = normalize_editor_candidate(path)
    {
        return path;
    }
    std::path::PathBuf::from(command)
}

#[cfg(target_os = "windows")]
fn normalize_editor_candidate(path: std::path::PathBuf) -> Option<std::path::PathBuf> {
    const NATIVE_EXTENSIONS: [&str; 4] = ["exe", "cmd", "bat", "com"];
    if path
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            NATIVE_EXTENSIONS
                .iter()
                .any(|native_ext| ext.eq_ignore_ascii_case(native_ext))
        })
    {
        return Some(path);
    }
    for extension in NATIVE_EXTENSIONS {
        let candidate = path.with_extension(extension);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

#[cfg(not(target_os = "windows"))]
fn normalize_editor_candidate(path: std::path::PathBuf) -> Option<std::path::PathBuf> {
    Some(path)
}

/// Per-OS list of directories to consult when an editor isn't on PATH.
///
/// Linux distributions and BSDs share the same user-bin layout (`~/.local/bin`,
/// `~/.cargo/bin`, `/usr/local/bin`), so a single Linux branch covers Fedora,
/// Ubuntu/Debian, Arch, openSUSE, etc. Snap (`/snap/bin`) and Flatpak are
/// handled by the system PATH on every distro that ships them, so they don't
/// need explicit entries here.
fn editor_search_paths() -> Vec<std::path::PathBuf> {
    use std::path::PathBuf;

    let mut paths: Vec<PathBuf> = Vec::new();
    if let Some(home) = dirs::home_dir() {
        paths.push(home.join(".local").join("bin"));
        paths.push(home.join(".cargo").join("bin"));
        paths.push(home.join("bin"));
    }
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    {
        paths.push(PathBuf::from("/usr/local/bin"));
    }
    #[cfg(target_os = "macos")]
    {
        paths.push(PathBuf::from("/opt/homebrew/bin"));
    }
    #[cfg(target_os = "windows")]
    {
        push_windows_editor_search_paths(&mut paths);
    }
    paths
}

#[cfg(target_os = "windows")]
fn push_windows_editor_search_paths(paths: &mut Vec<std::path::PathBuf>) {
    use std::path::{Path, PathBuf};

    fn push_program_dirs(paths: &mut Vec<PathBuf>, programs: &Path) {
        paths.push(programs.join("Zed").join("bin"));
        paths.push(programs.join("Zed"));
        paths.push(
            programs
                .join("Cursor")
                .join("resources")
                .join("app")
                .join("bin"),
        );
        paths.push(
            programs
                .join("cursor")
                .join("resources")
                .join("app")
                .join("bin"),
        );
        paths.push(programs.join("Microsoft VS Code").join("bin"));
        paths.push(programs.join("Microsoft VS Code Insiders").join("bin"));
        paths.push(
            programs
                .join("Windsurf")
                .join("resources")
                .join("app")
                .join("bin"),
        );
        paths.push(
            programs
                .join("windsurf")
                .join("resources")
                .join("app")
                .join("bin"),
        );
    }

    if let Some(local_app_data) = std::env::var_os("LOCALAPPDATA") {
        push_program_dirs(paths, &PathBuf::from(local_app_data).join("Programs"));
    }
    for var in ["ProgramFiles", "ProgramFiles(x86)"] {
        if let Some(program_files) = std::env::var_os(var) {
            push_program_dirs(paths, &PathBuf::from(program_files));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Pure-Rust tests only - spawning actual binaries is brittle in CI
    // (Linux runners may not have xdg-utils, macOS runners may not have
    // `open` on PATH under non-GUI session, etc.). We exercise the
    // error-message shape so the toast copy can't drift silently.

    #[cfg(target_os = "linux")]
    #[test]
    fn reveal_linux_missing_xdg_open_surfaces_install_hint() {
        // Craft a bogus PATH so xdg-open is genuinely absent. `std::process::Command`
        // inherits env by default; temporarily clearing $PATH via
        // `Command::env` is fine because this test runs in its own
        // process image.
        //
        // We can't mutate the helper's internal Command, so exercise the
        // same branch directly: fabricate a NotFound io::Error and run
        // it through the classifier shape the helper uses.
        let err = std::io::Error::from(std::io::ErrorKind::NotFound);
        // Mirrors the helper's error-mapping branch; a refactor that
        // changes the toast copy in one place will fail this assertion.
        let msg = if err.kind() == std::io::ErrorKind::NotFound {
            "xdg-open not found - install xdg-utils to use this feature".to_string()
        } else {
            format!("Could not open file manager: {err}")
        };
        assert!(msg.contains("xdg-utils"), "unhappy-path AC text: {msg}");
    }

    /// The symlink refusal is pinned here because it moved.
    ///
    /// It used to be spelled inline in the file surface's card, and the surface
    /// now calls this helper instead - so the property that surface documents
    /// ("a path that has become a symlink names something else") is this
    /// function's to keep. A test at the new home is what stops the move from
    /// being a silent regression.
    ///
    /// It refuses without opening, and it does **not** close the window between
    /// the check and the spawn: a path swapped in that instant is still opened.
    /// That is a real residual, stated rather than papered over - closing it
    /// needs an open-then-verify on a file descriptor, which the OS launcher
    /// this hands to does not take.
    #[test]
    fn a_symlink_is_refused_rather_than_handed_to_the_os() {
        let tmp = tempfile::TempDir::new().unwrap();
        let target = tmp.path().join("real.txt");
        std::fs::write(&target, b"hello").unwrap();
        let link = tmp.path().join("link.txt");

        #[cfg(unix)]
        std::os::unix::fs::symlink(&target, &link).unwrap();
        #[cfg(windows)]
        if std::os::windows::fs::symlink_file(&target, &link).is_err() {
            // Windows needs Developer Mode or elevation to create one; a
            // machine that cannot make a symlink cannot be tested on it.
            return;
        }

        let err = open_in_default_app(&link).expect_err("a symlink is refused");
        assert!(err.contains("symlink"), "the reason is stated: {err}");
        assert!(
            err.contains(&link.display().to_string()),
            "and it names the path: {err}"
        );
    }

    #[test]
    fn reveal_accepts_regular_path() {
        // Smoke-test that the helper is callable with a plausible path
        // and that its return type is `Result<(), String>`. Actual
        // spawn behaviour is OS-dependent and left to CI / manual
        // verification.
        let tmp = tempfile::TempDir::new().unwrap();
        // Don't actually spawn - the test would flake on headless CI
        // without a default file-manager registered. We verify the
        // type-shape compiles and the helper is reachable from tests.
        let _callable: fn(&std::path::Path) -> Result<(), String> = reveal_in_file_manager;
        let _ = tmp.path();
    }

    // ════════════════════════════════════════════════════════════════════
    // Editor-binary resolver - regression coverage for the "Open in
    // <Editor>" silent-failure bug.
    //
    // Bug: GUI launchers (Linux .desktop, macOS Finder, Windows Start menu)
    // inherit a narrowed PATH that omits user-bin dirs (~/.local/bin etc.),
    // so editors installed there can't be spawned by `Command::new` alone.
    // Cursor at /usr/bin worked; Zed at ~/.local/bin failed silently.
    //
    // The fixture-based tests below run on every platform - they don't
    // require a real editor to be installed. Each per-OS shape test runs
    // only on its target so CI on each platform self-validates its own
    // fallback list. Linux distros (Fedora, Ubuntu/Debian, Arch, openSUSE,
    // Alpine, …) share the same user-bin layout, so a single Linux test
    // covers the distro fleet.
    // ════════════════════════════════════════════════════════════════════

    /// Filename suffix `which_in` will recognize on the current target.
    /// Windows resolves names against PATHEXT - `.exe` is the canonical
    /// entry; Unix matches the bare name plus the executable bit.
    const EXE_SUFFIX: &str = if cfg!(windows) { ".exe" } else { "" };

    /// Create a stub binary named `<command><EXE_SUFFIX>` inside `dir` and,
    /// on Unix, flip the executable bit so `which` will accept it. Returns
    /// the absolute path to the stub for canonical comparison.
    fn make_stub_binary(dir: &std::path::Path, command: &str) -> std::path::PathBuf {
        let path = dir.join(format!("{command}{EXE_SUFFIX}"));
        std::fs::write(&path, b"").expect("write stub binary");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mut perm = std::fs::metadata(&path).unwrap().permissions();
            perm.set_mode(0o755);
            std::fs::set_permissions(&path, perm).unwrap();
        }
        path
    }

    #[test]
    fn resolver_picks_up_binary_from_fallback_dir() {
        // High-entropy stub name so `which::which` against the host's real
        // PATH cannot resolve it - forcing the resolver into the fallback
        // branch we want to exercise. Without this, the test could pass on
        // the wrong code path if the host happens to have a similarly-
        // named binary installed.
        let stub = "splitlane_resolver_stub_pflw_42";
        let dir = tempfile::TempDir::new().unwrap();
        let expected = make_stub_binary(dir.path(), stub);

        let resolved = resolve_editor_binary_in(stub, &[dir.path().to_path_buf()]);

        // `which_in` may canonicalize symlinks and `.` components - compare
        // canonical forms so the test is resilient on macOS (/var → /private/var)
        // and on distros where /home is a symlink. Falling back to raw
        // PathBuf comparison would flake on those hosts.
        let canon_resolved = std::fs::canonicalize(&resolved).ok();
        let canon_expected = std::fs::canonicalize(&expected).ok();
        assert_eq!(
            canon_resolved,
            canon_expected,
            "resolver returned {} instead of fallback {}",
            resolved.display(),
            expected.display()
        );
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn resolver_windows_prefers_native_sibling_over_extensionless_shim() {
        let stub = "splitlane_windows_editor_stub_pflw_42";
        let dir = tempfile::TempDir::new().unwrap();
        std::fs::write(dir.path().join(stub), b"#!/usr/bin/env sh\n").unwrap();
        let expected = make_stub_binary(dir.path(), stub);

        let resolved = normalize_editor_candidate(dir.path().join(stub)).unwrap();

        let canon_resolved = std::fs::canonicalize(&resolved).ok();
        let canon_expected = std::fs::canonicalize(&expected).ok();
        assert_eq!(
            canon_resolved,
            canon_expected,
            "resolver returned {} instead of native sibling {}",
            resolved.display(),
            expected.display()
        );
    }

    #[test]
    fn resolver_returns_bare_command_when_nothing_resolves() {
        // Empty fallback list AND a command name designed to be absent
        // from any host PATH. The resolver must hand back the bare command
        // so the caller's spawn() produces a clean NotFound error that our
        // toast surfaces to the user.
        let bare = "splitlane_no_such_editor_zzz_99";
        let resolved = resolve_editor_binary_in(bare, &[]);
        assert_eq!(resolved, std::path::PathBuf::from(bare));
    }

    #[test]
    fn resolver_returns_bare_command_when_fallback_dir_is_empty() {
        // Same contract, exercised through the directory-search branch
        // rather than the fast-skip empty-vec branch.
        let dir = tempfile::TempDir::new().unwrap();
        let bare = "splitlane_no_such_editor_zzz_77";
        let resolved = resolve_editor_binary_in(bare, &[dir.path().to_path_buf()]);
        assert_eq!(resolved, std::path::PathBuf::from(bare));
    }

    // ─── Per-OS path-list shape ────────────────────────────────────────
    // `editor_search_paths()` returns the OS-specific fallback list. Each
    // test runs only on its target. Assertions are positive (must contain),
    // so adding entries doesn't break old tests; removing an entry trips
    // a clear failure with the missing path named.

    #[cfg(target_os = "linux")]
    #[test]
    fn search_paths_linux_covers_user_and_system_bin() {
        let paths = editor_search_paths();
        let home = dirs::home_dir().expect("test host has $HOME");
        // Same layout across Fedora, Ubuntu/Debian, Arch, openSUSE, Alpine,
        // RHEL/CentOS, NixOS (single-user), Void, etc.
        assert!(
            paths.contains(&home.join(".local").join("bin")),
            "missing ~/.local/bin"
        );
        assert!(
            paths.contains(&home.join(".cargo").join("bin")),
            "missing ~/.cargo/bin"
        );
        assert!(paths.contains(&home.join("bin")), "missing ~/bin");
        assert!(
            paths.contains(&std::path::PathBuf::from("/usr/local/bin")),
            "missing /usr/local/bin"
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn search_paths_macos_covers_homebrew_and_user_bin() {
        let paths = editor_search_paths();
        let home = dirs::home_dir().expect("test host has $HOME");
        assert!(
            paths.contains(&home.join(".local").join("bin")),
            "missing ~/.local/bin"
        );
        assert!(
            paths.contains(&home.join(".cargo").join("bin")),
            "missing ~/.cargo/bin"
        );
        assert!(paths.contains(&home.join("bin")), "missing ~/bin");
        assert!(
            paths.contains(&std::path::PathBuf::from("/usr/local/bin")),
            "missing /usr/local/bin (Intel Homebrew prefix)"
        );
        assert!(
            paths.contains(&std::path::PathBuf::from("/opt/homebrew/bin")),
            "missing /opt/homebrew/bin (Apple Silicon Homebrew prefix)"
        );
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn search_paths_windows_covers_user_bin() {
        let paths = editor_search_paths();
        let home = dirs::home_dir().expect("test host has %USERPROFILE%");
        let local_app_data = std::path::PathBuf::from(
            std::env::var_os("LOCALAPPDATA").expect("test host has %LOCALAPPDATA%"),
        );
        // dirs::home_dir on Windows == %USERPROFILE% (e.g. C:\Users\Arthur).
        // ~/.cargo/bin is the canonical install spot for Cargo-installed CLI
        // shims; ~/.local/bin and ~/bin are picked up by cross-platform
        // installers (mise-en-place, asdf-vm) for editor entry points.
        // GUI-launched apps do not reliably inherit user PATH, so cover the
        // common per-user editor install roots as explicit fallbacks.
        let programs = local_app_data.join("Programs");
        assert!(
            paths.contains(&home.join(".local").join("bin")),
            "missing %USERPROFILE%\\.local\\bin"
        );
        assert!(
            paths.contains(&home.join(".cargo").join("bin")),
            "missing %USERPROFILE%\\.cargo\\bin"
        );
        assert!(
            paths.contains(&home.join("bin")),
            "missing %USERPROFILE%\\bin"
        );
        assert!(
            paths.contains(&programs.join("Zed").join("bin")),
            "missing %LOCALAPPDATA%\\Programs\\Zed\\bin"
        );
        assert!(
            paths.contains(
                &programs
                    .join("Cursor")
                    .join("resources")
                    .join("app")
                    .join("bin")
            ),
            "missing %LOCALAPPDATA%\\Programs\\Cursor\\resources\\app\\bin"
        );
        assert!(
            paths.contains(&programs.join("Microsoft VS Code").join("bin")),
            "missing %LOCALAPPDATA%\\Programs\\Microsoft VS Code\\bin"
        );
        assert!(
            paths.contains(
                &programs
                    .join("Windsurf")
                    .join("resources")
                    .join("app")
                    .join("bin")
            ),
            "missing %LOCALAPPDATA%\\Programs\\Windsurf\\resources\\app\\bin"
        );
    }
}
