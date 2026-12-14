//! A session's files, inside its column.
//!
//! The Files tree used to be one column at the window's right edge, rooted on
//! "the project on screen". With two sessions side by side, from different
//! projects or worktrees, there is no one project on screen, so in the
//! Overview the tree opens from a column's header, roots on that session's
//! own directory, and draws inside that column. The tree's state is still the
//! one the docked panel uses: only one tree is open at a time.

use std::path::PathBuf;

use gpui::Context;

use crate::SplitlaneApp;
use crate::app::overview::model::SessionKey;

impl SplitlaneApp {
    /// The column whose session the open tree belongs to, if any.
    pub(crate) fn overview_files_owner(&self) -> Option<SessionKey> {
        self.overview
            .as_ref()
            .and_then(|state| state.files)
            .filter(|_| self.files_sidebar_open)
    }

    /// Where a session works: its own directory, a worktree's included, for
    /// a session with a rail record; its project's for a plain pane.
    pub(crate) fn overview_session_dir(
        &self,
        key: SessionKey,
        cx: &Context<Self>,
    ) -> Option<PathBuf> {
        let dir = match key {
            SessionKey::Surface(id) => self.thread_by_id(id).map(|thread| thread.cwd.clone()),
            SessionKey::Pane(_) => {
                let (facts, _) = self.overview_facts(cx);
                facts
                    .iter()
                    .find(|fact| fact.key == key)
                    .and_then(|fact| self.workspaces.get(fact.ws_idx))
                    .map(|ws| ws.cwd.clone())
            }
        }?;
        (!dir.is_empty()).then(|| PathBuf::from(dir))
    }

    /// The header's Files button: open this session's tree in its column, or
    /// close it. Opened from another column, the tree moves here.
    pub(crate) fn overview_toggle_files(&mut self, key: SessionKey, cx: &mut Context<Self>) {
        if self.overview_files_owner() == Some(key) {
            self.close_files_sidebar(cx);
            return;
        }
        let Some(root) = self.overview_session_dir(key, cx) else {
            self.show_toast("This session has no directory to show.", cx);
            return;
        };
        if let Some(state) = self.overview.as_mut() {
            state.files = Some(key);
        }
        if self.files_sidebar_open {
            // Open for the docked panel or another column: the tree is one,
            // so it re-roots here.
            self.files_tree_scroll = gpui::ScrollHandle::new();
            self.files_selected = 0;
            let persisted = self.persisted_files_expansion(&root);
            self.spawn_files_hydration(root, persisted, cx);
            cx.notify();
        } else {
            self.open_files_tree(root, cx);
        }
    }

    /// A file picked in a column's tree. There is no pane in the Overview to
    /// open it in, so it goes where its context menu would send it: the
    /// editor for source, the system's app for the rest.
    pub(crate) fn overview_open_file(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        if crate::file_view::path_opens_in_an_editor(&path) {
            self.open_path_in_editor(path, cx);
        } else if let Err(err) = crate::app::workspace_ops::open_in_default_app(&path) {
            self.show_toast(err, cx);
        }
    }

    /// The tree goes with its column: closed, or given another session, the
    /// column takes its files with it.
    pub(crate) fn overview_files_follow(&mut self, open: &[SessionKey], cx: &mut Context<Self>) {
        if let Some(owner) = self.overview_files_owner()
            && !open.contains(&owner)
        {
            self.close_files_sidebar(cx);
        }
    }
}
