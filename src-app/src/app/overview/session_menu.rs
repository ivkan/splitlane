//! A session's menu in the Overview: `⋯` in its column's header, and a
//! right-click on its row in the queue.
//!
//! It is the rail's session menu - rename, restart, duplicate, delete, copy
//! or send the last answer - because the rail that used to carry it is thin
//! while the Overview is open, and the menu had no other door.
//!
//! A right-click selects the row first, the way a click does, so the session
//! is in a column when the menu opens. That keeps one meaning for both doors:
//! the menu is about the session on screen, which is what lets it offer the
//! conversation's last answer, and a rename has one place to happen - the
//! column's title.

use gpui::{Context, Entity, Pixels, Point, Window};

use crate::SplitlaneApp;
use crate::app::overview::model::SessionKey;
use crate::project::AgentsTarget;

impl SplitlaneApp {
    /// The record behind `key`, as the menus name it. A plain shell has none,
    /// and so no menu.
    pub(crate) fn overview_thread_target(&self, key: SessionKey) -> Option<AgentsTarget> {
        let SessionKey::Surface(thread_id) = key else {
            return None;
        };
        self.workspaces.iter().enumerate().find_map(|(ws_idx, ws)| {
            let thread_idx = ws
                .threads
                .iter()
                .position(|thread| thread.id == thread_id)?;
            Some(AgentsTarget::Thread { ws_idx, thread_idx })
        })
    }

    /// Open `key`'s menu at `position`.
    pub(crate) fn overview_open_session_menu(
        &mut self,
        key: SessionKey,
        position: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        let Some(target) = self.overview_thread_target(key) else {
            return;
        };
        self.open_agents_menu_for_target(
            target,
            position,
            crate::app::agents_sidebar::MenuOrigin::SlotHeader,
            cx,
        );
    }

    /// A row's right-click: select it, as a click would, then open its menu
    /// where the pointer is.
    pub(crate) fn overview_row_menu(
        &self,
        key: SessionKey,
        cx: &mut Context<Self>,
    ) -> impl Fn(&gpui::MouseDownEvent, &mut gpui::Window, &mut gpui::App) + 'static {
        cx.listener(move |this, event: &gpui::MouseDownEvent, _, cx| {
            if this.overview_thread_target(key).is_none() {
                return;
            }
            this.overview_select(key, cx);
            this.overview_open_session_menu(key, event.position, cx);
            cx.stop_propagation();
        })
    }

    /// The name field, while `key` is being renamed.
    pub(crate) fn overview_rename_input(
        &self,
        key: SessionKey,
    ) -> Option<Entity<crate::widgets::text_area::TextArea>> {
        let renaming = self.agents_view.agents_renaming?;
        let crate::app::agents_sidebar::AgentsRenameTarget::Thread { ws_idx, thread_idx } =
            renaming
        else {
            return None;
        };
        (self.overview_thread_target(key) == Some(AgentsTarget::Thread { ws_idx, thread_idx }))
            .then(|| self.agents_view.agents_rename_input.clone())
            .flatten()
    }

    /// Make the column showing `terminal` current and put the keyboard in
    /// it. `false` when no column shows it.
    pub(crate) fn overview_focus_terminal(
        &mut self,
        terminal: &Entity<crate::terminal::TerminalView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(at) = self.overview.as_ref().and_then(|state| {
            state.panes.keys().iter().position(|&key| {
                !state.in_column.contains_key(&key)
                    && self.overview_terminal(key, cx).as_ref() == Some(terminal)
            })
        }) else {
            return false;
        };
        self.overview_focus_pane(at, cx);
        gpui::Focusable::focus_handle(terminal.read(cx), cx).focus(window, cx);
        true
    }

    /// A rename whose session has left every column is committed: its field
    /// is drawn only in the column's title, and a field nobody can see must
    /// not keep the keyboard. Committed rather than dropped, because what was
    /// typed is what the person meant; the rail's field does the same when a
    /// click lands elsewhere.
    pub(crate) fn overview_settle_rename(&mut self, cx: &mut Context<Self>) {
        let Some(crate::app::agents_sidebar::AgentsRenameTarget::Thread { .. }) =
            self.agents_view.agents_renaming
        else {
            return;
        };
        let shown = self.overview.as_ref().is_some_and(|state| {
            state
                .panes
                .keys()
                .iter()
                .any(|&key| self.overview_rename_input(key).is_some())
        });
        if !shown {
            self.commit_agents_rename(cx);
        }
    }
}
