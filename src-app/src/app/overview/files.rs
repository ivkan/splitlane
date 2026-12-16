//! A session's files, inside its column.
//!
//! The Files tree used to be one column at the window's right edge, rooted on
//! "the project on screen". With two sessions side by side, from different
//! projects or worktrees, there is no one project on screen, so in the
//! Overview the tree opens from a column's header, roots on that session's
//! own directory, and draws inside that column. The tree's state is still the
//! one the docked panel uses: only one tree is open at a time.

use std::path::PathBuf;

use gpui::{AppContext, Context};

use crate::SplitlaneApp;
use crate::app::overview::model::SessionKey;

/// What a column shows in its session's terminal's place.
#[derive(Clone)]
pub(crate) enum InColumn {
    Diff(gpui::Entity<crate::diff::DiffView>),
    File(gpui::Entity<crate::file_view::FileView>),
}

impl InColumn {
    pub(crate) fn element(&self) -> gpui::AnyElement {
        use gpui::IntoElement;
        match self {
            InColumn::Diff(view) => view.clone().into_any_element(),
            InColumn::File(view) => view.clone().into_any_element(),
        }
    }
}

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

    /// A file picked in a column's tree shows in that column, in the
    /// terminal's place, as it would in a pane; the header's `Terminal`
    /// brings the session back. The keyboard stays in the tree, so the
    /// next file is an arrow away.
    pub(crate) fn overview_open_file(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let Some(owner) = self.overview_files_owner() else {
            return;
        };
        self.overview_show_file(owner, path, cx);
    }

    /// Show `path` in `owner`'s column, in the terminal's place. Also where
    /// a file path `⌘`-clicked in a session's terminal opens: the panes it
    /// used to open in are not drawn.
    pub(crate) fn overview_show_file(
        &mut self,
        owner: SessionKey,
        path: PathBuf,
        cx: &mut Context<Self>,
    ) {
        let shown = self
            .overview
            .as_ref()
            .and_then(|state| state.in_column.get(&owner))
            .is_some_and(|instead| match instead {
                InColumn::File(view) => view.read(cx).path == path,
                InColumn::Diff(_) => false,
            });
        if !shown {
            let view = cx.new(|cx| crate::file_view::FileView::open(path, cx));
            if let Some(state) = self.overview.as_mut() {
                state.in_column.insert(owner, InColumn::File(view));
            }
        }
        cx.notify();
    }

    /// `Review diff`: the session's changes in its column, in the
    /// terminal's place, or the terminal back when they are already there.
    /// Returns where the keyboard goes when the diff opens.
    ///
    /// The diff is of the session's own directory - its worktree, if it
    /// has one - not of its project's main checkout.
    pub(crate) fn overview_toggle_diff(
        &mut self,
        key: SessionKey,
        ws_idx: usize,
        cx: &mut Context<Self>,
    ) -> Option<gpui::FocusHandle> {
        let showing = self
            .overview
            .as_ref()
            .and_then(|state| state.in_column.get(&key))
            .is_some_and(|instead| matches!(instead, InColumn::Diff(_)));
        if showing {
            self.overview_show_terminal(key, cx);
            return None;
        }
        let ws = self.workspaces.get(ws_idx)?;
        let Some(repo_root) = ws.repo_root.clone() else {
            self.show_toast("No Git repository in this folder", cx);
            return None;
        };
        let worktree = crate::diff::DiffWorktree {
            path: self
                .overview_session_dir(key, cx)
                .unwrap_or_else(|| ws.worktree_root.clone()),
            branch: ws.git_branch.clone(),
            workspace_id: Some(ws.id),
        };
        let view = cx.new(|cx| crate::diff::DiffView::new(repo_root, vec![worktree], cx));
        let focus = gpui::Focusable::focus_handle(view.read(cx), cx);
        if let Some(state) = self.overview.as_mut() {
            state.in_column.insert(key, InColumn::Diff(view));
        }
        cx.notify();
        Some(focus)
    }

    /// The session in the current column and its project: what an action
    /// from the keyboard, or from a button outside the column's header,
    /// means by "this session".
    pub(crate) fn overview_current_session(
        &self,
        cx: &Context<Self>,
    ) -> Option<(SessionKey, usize)> {
        let key = self.overview.as_ref()?.panes.current()?;
        let (facts, _) = self.overview_facts(cx);
        let ws_idx = facts.into_iter().find(|fact| fact.key == key)?.ws_idx;
        Some((key, ws_idx))
    }

    /// The session's terminal back in its column.
    pub(crate) fn overview_show_terminal(&mut self, key: SessionKey, cx: &mut Context<Self>) {
        if let Some(state) = self.overview.as_mut()
            && state.in_column.remove(&key).is_some()
        {
            cx.notify();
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
        // So does what it showed instead of the terminal.
        if let Some(state) = self.overview.as_mut() {
            state.in_column.retain(|key, _| open.contains(key));
        }
    }
}
