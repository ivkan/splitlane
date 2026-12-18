//! The Overview screen: the queue of every session across projects on the
//! left, the selected session on the right.
//!
//! It is the only mode: it is opened when the window mounts and never closes.
//! Settings covers it while open. Terminals still live in their projects'
//! panes, but no pane is drawn; the columns on the right draw the terminals
//! of the sessions open there.

use std::collections::{HashMap, HashSet};

use gpui::{
    AnyElement, ClickEvent, Context, InteractiveElement, IntoElement, KeyDownEvent, ParentElement,
    SharedString, Styled, Window, div, prelude::*, px,
};

use crate::SplitlaneApp;
use crate::app::overview::answer::{Menu, menu_at_bottom};
use crate::app::overview::model::{
    self, Bracket, CoordinatorGroup, Entry, FactState, HeldPlace, OverviewFilter, OverviewQueue,
    Row, RowName, Section, SessionKey,
};
use crate::app::overview::panes::{self, Divider, DividerDrag};
use crate::app::waiting::WaitingStop;
use crate::ui_primitives::{AnimatedHoverExt, lerp_color};
use crate::ui_tokens as tok;

/// How many of the selected session's last lines the right side keeps.
const SNAPSHOT_LINES: usize = 120;

/// How often the selected session's screen is read again while it prints.
/// Reading is a walk of its whole history on the render thread, so a busy
/// agent must not cost it on every frame.
const SNAPSHOT_EVERY: std::time::Duration = std::time::Duration::from_millis(300);

/// How often the Overview repaints by itself, so the times on its rows and
/// the selected screen move while nothing else is redrawing the window.
const TICK: std::time::Duration = std::time::Duration::from_millis(500);
/// How long the pointer rests on a row before its last lines open under it.
const PEEK_DWELL: std::time::Duration = std::time::Duration::from_millis(450);

/// What the Overview remembers while it is open.
#[derive(Default)]
pub(crate) struct OverviewState {
    pub(crate) selected: Option<SessionKey>,
    /// Where the selected row stood when it was selected.
    pub(crate) held: Option<HeldPlace>,
    /// Which sessions are shown. A project is kept by its id, not its place
    /// in the list, so closing a project above it does not move the filter.
    pub(crate) filter: ChosenFilter,
    /// `Idle · N` unfolded.
    pub(crate) idle_open: bool,
    /// `Idle · N` was unfolded by choosing a filter with nothing else in
    /// it, not by hand, so the next filter folds it again.
    idle_opened_for_filter: bool,
    /// Coordinators whose sessions are shown under them.
    pub(crate) open_groups: HashSet<u64>,
    /// The thin rail lists every project, not only the active ones.
    pub(crate) all_projects: bool,
    /// The filter's menu is down.
    pub(crate) filter_open: bool,
    /// Repaints while the Overview is open; dropped with it.
    _ticker: Option<gpui::Task<()>>,
    snapshot: Option<Snapshot>,
    /// The row the pointer is on.
    pub(crate) hovered: Option<SessionKey>,
    /// The queue has the keyboard, so the arrows walk it.
    walking: bool,
    /// Since when, so its last lines open only once the pointer rests there.
    hovered_at: Option<std::time::Instant>,
    /// The new-session card under the header's `+`, while it is open.
    pub(crate) new_session: Option<crate::app::overview::new_session::NewSession>,
    peek: Option<Peek>,
    /// The sessions open on the right, one or two side by side.
    pub(crate) panes: crate::app::overview::panes::OverviewPanes,
    /// A divider under the pointer, while it is held.
    divider_drag: Option<crate::app::overview::panes::DividerDrag>,
    /// A row being dragged towards the columns. GPUI says whether some drag is
    /// in flight but not of what, and the columns draw their drop zones only
    /// for this one, so the row's drag records it and render clears it.
    row_drag: Option<SessionKey>,
    /// The column the Files tree is open in. The tree itself is the app's
    /// one tree; see `overview::files`.
    pub(crate) files: Option<SessionKey>,
    /// What a column shows in place of its session's terminal, by session:
    /// its diff, or a file picked in its tree. See `overview::files`.
    pub(crate) in_column: HashMap<SessionKey, crate::app::overview::files::InColumn>,
}

/// A row of the queue, dragged onto the sessions on the right.
#[derive(Clone)]
pub(crate) struct OverviewRowDrag {
    key: SessionKey,
    title: SharedString,
}

/// Where a session's column stands on the right.
#[derive(Clone, Copy)]
struct PanePlace {
    at: usize,
    /// Whether it is the current one, when there are two; `None` when it is
    /// alone.
    current: Option<bool>,
}

/// The last lines under one row, and the output they were read at.
struct Peek {
    key: SessionKey,
    terminal: gpui::EntityId,
    generation: u64,
    question: bool,
    read_at: std::time::Instant,
    lines: Vec<SharedString>,
}

/// The filter as chosen: [`OverviewFilter`] with a project named by its id.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum ChosenFilter {
    #[default]
    All,
    Project(u64),
}

/// The selected session's screen as text, and the output it was read at.
struct Snapshot {
    terminal: gpui::EntityId,
    generation: u64,
    read_at: std::time::Instant,
    lines: Vec<SharedString>,
}

impl SplitlaneApp {
    pub(crate) fn overview_open(&self) -> bool {
        self.overview.is_some()
    }

    /// `⌘⇧K` and the title bar's chip. The Overview is the only place
    /// sessions are shown, so there is nothing to leave it for: open, they
    /// bring the keyboard back to its queue.
    pub(crate) fn toggle_overview(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.overview.is_some() {
            if self.settings_section.is_some() {
                self.close_settings(cx);
            }
            self.overview_focus.focus(window, cx);
            cx.notify();
        } else {
            self.open_overview(window, cx);
        }
    }

    /// A project picked in the rail or by its shortcut: the queue shows its
    /// sessions. A project's panes are not shown anywhere any more.
    pub(crate) fn overview_show_project(
        &mut self,
        ws_idx: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(id) = self.workspaces.get(ws_idx).map(|ws| ws.id) else {
            return;
        };
        self.set_overview_filter(ChosenFilter::Project(id), cx);
        if self.settings_section.is_some() {
            self.close_settings(cx);
        }
        self.overview_focus.focus(window, cx);
        cx.notify();
    }

    /// Show the sessions `filter` lets through. A filter with nothing but
    /// idle sessions in it opens `Idle · N`: a folded count would be all the
    /// queue showed, and the project was picked to see its sessions. Folded
    /// again by the next filter unless it was opened by hand.
    pub(crate) fn set_overview_filter(&mut self, filter: ChosenFilter, cx: &mut Context<Self>) {
        let Some(state) = self.overview.as_mut() else {
            return;
        };
        state.filter = filter;
        state.filter_open = false;
        if state.idle_opened_for_filter {
            state.idle_open = false;
            state.idle_opened_for_filter = false;
        }
        let queue = self.overview_queue_now(cx);
        let only_idle = queue.needs_you.is_empty()
            && queue.finished.is_empty()
            && queue.working.is_empty()
            && !queue.idle.is_empty();
        if let Some(state) = self.overview.as_mut()
            && only_idle
            && !state.idle_open
        {
            state.idle_open = true;
            state.idle_opened_for_filter = true;
        }
        cx.notify();
    }

    /// Date every session on screen in a column as seen now, for Idle's
    /// order ([`model::quiet_for`]). Called each frame the Overview draws;
    /// it only writes a number, and the session file picks it up on its next
    /// save.
    fn overview_stamp_shown(&mut self) {
        if self.overview.is_none() {
            return;
        }
        self.overview_expire_turns();
        let Some(state) = self.overview.as_ref() else {
            return;
        };
        let shown: Vec<u64> = state
            .panes
            .keys()
            .iter()
            .filter_map(|key| match key {
                SessionKey::Surface(id) => Some(*id),
                SessionKey::Pane(_) => None,
            })
            .collect();
        if shown.is_empty() {
            return;
        }
        let now = crate::project::now_unix_secs();
        for thread in self
            .workspaces
            .iter_mut()
            .flat_map(|ws| ws.threads.iter_mut())
            .filter(|thread| shown.contains(&thread.id))
        {
            thread.shown_secs = Some(now);
        }
    }

    /// The project the Overview is filtered to, by its place in the rail's
    /// list, for the rail to mark it.
    pub(crate) fn overview_filtered_project(&self) -> Option<usize> {
        match self.resolve_overview_filter() {
            OverviewFilter::Project(ws_idx) => Some(ws_idx),
            _ => None,
        }
    }

    /// Open the Overview with the first session that needs the reader
    /// selected, or nothing when none does.
    pub(crate) fn open_overview(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.settings_section.is_some() {
            self.close_settings(cx);
        }
        let ticker = cx.spawn(async move |this, cx| {
            loop {
                smol::Timer::after(TICK).await;
                let open = this
                    .update(cx, |this, cx| {
                        cx.notify();
                        this.overview.is_some()
                    })
                    .unwrap_or(false);
                if !open {
                    break;
                }
            }
        });
        self.overview = Some(OverviewState {
            _ticker: Some(ticker),
            ..OverviewState::default()
        });
        // Seen in a list, so the chip stops calling. Only looking at a session
        // reads its result: see `overview_select`.
        self.acknowledge_unseen_marks(cx);
        let first = self
            .overview_queue_now(cx)
            .needs_you
            .first()
            .map(|row| row.key);
        if let Some(key) = first {
            self.overview_select(key, cx);
        }
        self.overview_focus.focus(window, cx);
        self.save_session(cx);
        cx.notify();
    }

    /// The Overview as the session file keeps it, or nothing when there is
    /// nothing to keep.
    pub(crate) fn overview_session(&self) -> Option<splitlane_config::schema::OverviewSession> {
        let surface = |key: SessionKey| match key {
            SessionKey::Surface(id) => Some(id),
            SessionKey::Pane(_) => None,
        };
        let (open, columns, current) = match self.overview.as_ref() {
            Some(state) => {
                let columns: Vec<u64> = state
                    .panes
                    .keys()
                    .iter()
                    .copied()
                    .filter_map(surface)
                    .collect();
                let current = state
                    .panes
                    .current()
                    .and_then(surface)
                    .and_then(|id| columns.iter().position(|open| *open == id))
                    .unwrap_or(0);
                (true, columns, current)
            }
            None => (false, Vec::new(), 0),
        };
        let session = splitlane_config::schema::OverviewSession {
            open,
            columns,
            current,
            queue_width: self.overview_sizes.queue_w,
            left_share: self.overview_sizes.left_share,
        };
        (session != Default::default()).then_some(session)
    }

    /// At launch: the Overview open again if it was open at quit, with the
    /// sessions that are still here in the columns they were in.
    pub(crate) fn restore_overview(
        &mut self,
        saved: splitlane_config::schema::OverviewSession,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // `open` is from when the Overview could be closed: it opens
        // either way now.
        self.open_overview(window, cx);
        let kept: Vec<SessionKey> = saved
            .columns
            .iter()
            .filter(|id| self.thread_by_id(**id).is_some())
            .map(|id| SessionKey::Surface(*id))
            .collect();
        if kept.is_empty() {
            return;
        }
        let panes = panes::OverviewPanes::restored(kept, saved.current);
        let current = panes.current();
        if let Some(state) = self.overview.as_mut() {
            state.panes = panes;
        }
        if let Some(key) = current {
            self.overview_select(key, cx);
        }
        // A selected row stays where it was selected, so it does not slide
        // from under the pointer. At launch nothing is under the pointer, and
        // a session still starting up would be held in Working after it
        // settled to idle.
        if let Some(state) = self.overview.as_mut() {
            state.held = None;
        }
    }

    /// Forget a turn's end once it no longer keeps its session in Finished.
    /// Run before the columns are stamped: a session gone to Idle and opened
    /// again from there would otherwise count as recent and jump back to
    /// Finished with no new turn, under the click that opened it.
    fn overview_expire_turns(&mut self) {
        let now = crate::project::now_unix_secs();
        for thread in self
            .workspaces
            .iter_mut()
            .flat_map(|ws| ws.threads.iter_mut())
        {
            let Some(at) = thread.turn_ended_at else {
                continue;
            };
            let ended = at.elapsed().as_secs();
            let shown = thread
                .shown_secs
                .and_then(|shown| u64::try_from(now - shown).ok())
                .unwrap_or(u64::MAX);
            if ended.min(shown) > model::RECENT_SECS {
                thread.turn_ended_at = None;
            }
        }
    }

    /// The queue as it stands now.
    pub(crate) fn overview_queue_now(&self, cx: &Context<Self>) -> OverviewQueue {
        let (facts, projects) = self.overview_facts(cx);
        let (filter, selected, held) = self
            .overview
            .as_ref()
            .map(|state| {
                let held = model::shown_hold(state.held, state.idle_open)
                    .filter(|_| model::hold_still_needed(state.hovered.is_some(), state.walking));
                (state.filter, state.selected, held)
            })
            .unwrap_or((ChosenFilter::All, None, None));
        model::overview_queue(
            &facts,
            &projects,
            self.resolve_filter(filter),
            selected,
            held,
        )
    }

    /// The chosen filter against the projects as they are now. A project that
    /// has been closed filters nothing out.
    /// The filter as it stands, against the projects as they are now.
    pub(crate) fn resolve_overview_filter(&self) -> OverviewFilter {
        self.resolve_filter(
            self.overview
                .as_ref()
                .map_or(ChosenFilter::All, |state| state.filter),
        )
    }

    fn resolve_filter(&self, chosen: ChosenFilter) -> OverviewFilter {
        match chosen {
            ChosenFilter::All => OverviewFilter::All,
            ChosenFilter::Project(id) => self
                .workspaces
                .iter()
                .position(|ws| ws.id == id)
                .map_or(OverviewFilter::All, OverviewFilter::Project),
        }
    }

    /// Select one session: it stays where it stands until another is
    /// selected, and looking at it reads its result.
    pub(crate) fn overview_select(&mut self, key: SessionKey, cx: &mut Context<Self>) {
        let queue = self.overview_queue_now(cx);
        let Some(state) = self.overview.as_ref() else {
            return;
        };
        let place = model::stops(&queue, state.idle_open, &state.open_groups)
            .into_iter()
            .find(|stop| stop.key == key)
            .or_else(|| {
                // A row not in the walk - Idle folded - is held where the
                // model put it.
                model::stops(&queue, true, &state.open_groups)
                    .into_iter()
                    .find(|stop| stop.key == key)
            });
        if let Some(state) = self.overview.as_mut() {
            state.selected = Some(key);
            state.panes.show(key);
            state.held = place.map(|stop| HeldPlace {
                key,
                section: stop.section,
                index: stop.index,
            });
            state.snapshot = None;
        }
        if let SessionKey::Surface(thread_id) = key {
            // A column showing a diff or a file instead does not show what
            // the run ended with, so the mark stays until the terminal is.
            let terminal_shown = self
                .overview
                .as_ref()
                .is_some_and(|state| !state.in_column.contains_key(&key));
            if terminal_shown {
                self.clear_unseen_mark(thread_id, cx);
            }
            self.read_prompts_of(thread_id, cx);
        }
        self.save_session(cx);
        cx.notify();
    }

    /// `⌘⏎`: open a session beside the one you are in, and move to it.
    pub(crate) fn overview_open_beside(&mut self, key: SessionKey, cx: &mut Context<Self>) {
        if let Some(state) = self.overview.as_mut() {
            state.panes.beside(key);
        }
        self.overview_select(key, cx);
    }

    /// A session picked in `⌘K` while the Overview is open: it opens on the
    /// right, in the current column or beside it, and the queue selects it.
    /// The palette names a session by its terminal; the queue by its rail
    /// record when it has one.
    pub(crate) fn overview_open_surface(
        &mut self,
        surface_id: u64,
        beside: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = self.overview_key_of_terminal(surface_id, cx);
        if beside {
            self.overview_open_beside(key, cx);
        } else {
            self.overview_select(key, cx);
        }
        self.overview_focus.focus(window, cx);
    }

    /// The queue's key for a terminal view: its rail record's when it has
    /// one, the view's own otherwise.
    pub(crate) fn overview_key_of_terminal(
        &self,
        surface_id: u64,
        cx: &Context<Self>,
    ) -> SessionKey {
        self.workspaces
            .iter()
            .flat_map(|ws| ws.threads.iter())
            .find(|thread| {
                self.terminal_of(thread.id, cx)
                    .is_some_and(|view| view.entity_id().as_u64() == surface_id)
            })
            .map_or(SessionKey::Pane(surface_id), |thread| {
                SessionKey::Surface(thread.id)
            })
    }

    /// A terminal opened by its own key before the rail gave it a record -
    /// the shell `splitlane up` focuses - is the record's session from then
    /// on. Left under its own key it has no row, and its column would close
    /// on the frame that drew it.
    fn overview_follow_records(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.overview.as_ref() else {
            return;
        };
        let moves: Vec<(SessionKey, SessionKey)> = state
            .panes
            .keys()
            .iter()
            .filter_map(|&key| match key {
                SessionKey::Pane(surface_id) => {
                    let now = self.overview_key_of_terminal(surface_id, cx);
                    (now != key).then_some((key, now))
                }
                SessionKey::Surface(_) => None,
            })
            .collect();
        let Some(state) = self.overview.as_mut() else {
            return;
        };
        for (from, to) in moves {
            state.panes.rekey(from, to);
            if state.selected == Some(from) {
                state.selected = Some(to);
            }
            if let Some(held) = state.held.as_mut()
                && held.key == from
            {
                held.key = to;
            }
            if let Some(shown) = state.in_column.remove(&from) {
                state.in_column.entry(to).or_insert(shown);
            }
        }
    }

    /// While the Overview is open, a session asked for from anywhere - the
    /// rail, `⌥⇥`, a notification, the palette, `splitlane focus` - opens in
    /// the current column with the keyboard in its terminal, rather than in
    /// its project's panes, which would leave the Overview. Returns whether
    /// it did; a session with no terminal in this window yet is left to its
    /// pane, which starts one.
    ///
    /// The keyboard moves on the next frame: most of the ways here carry no
    /// `Window`.
    pub(crate) fn overview_takes_session(
        &mut self,
        key: SessionKey,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.overview.is_none() {
            return false;
        }
        let Some(terminal) = self.overview_terminal(key, cx) else {
            return false;
        };
        self.overview_show_terminal(key, cx);
        self.overview_select(key, cx);
        cx.defer(move |cx| {
            crate::app::ipc_handler::with_app_window(cx, |window, cx| {
                gpui::Focusable::focus_handle(terminal.read(cx), cx).focus(window, cx);
            });
        });
        true
    }

    /// `overview_takes_session` for a terminal in a pane.
    pub(crate) fn overview_takes_pane_tab(
        &mut self,
        pane: &gpui::Entity<crate::pane::Pane>,
        tab_idx: usize,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.overview.is_none() {
            return false;
        }
        let Some(surface_id) = pane
            .read(cx)
            .tabs
            .get(tab_idx)
            .and_then(|tab| tab.as_terminal())
            .map(|view| view.entity_id().as_u64())
        else {
            return false;
        };
        let key = self.overview_key_of_terminal(surface_id, cx);
        self.overview_takes_session(key, cx)
    }

    /// Make a column current, as a click inside it does: the queue selects
    /// its session, so the next row clicked replaces this one.
    pub(crate) fn overview_focus_pane(&mut self, at: usize, cx: &mut Context<Self>) {
        let Some(key) = self.overview.as_mut().and_then(|state| {
            state.panes.focus(at);
            state.panes.current()
        }) else {
            return;
        };
        if self.overview.as_ref().and_then(|state| state.selected) != Some(key) {
            self.overview_select(key, cx);
        }
    }

    /// Close a column. The session goes on and stays in the queue.
    fn overview_close_pane(&mut self, at: usize, cx: &mut Context<Self>) {
        let Some(state) = self.overview.as_mut() else {
            return;
        };
        state.panes.close(at);
        match state.panes.current() {
            Some(key) => self.overview_select(key, cx),
            None => {
                state.selected = None;
                state.held = None;
                self.save_session(cx);
                cx.notify();
            }
        }
    }

    /// A divider: the queue's against the columns, or the one between two
    /// columns. A grip in its middle lights under the pointer, as a pane
    /// divider's does, so it is found before it is grabbed.
    fn overview_divider(
        &self,
        divider: Divider,
        ui: crate::theme::UiColors,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let group: SharedString = match divider {
            Divider::Queue => "overview-divider-queue".into(),
            Divider::Columns => "overview-divider-columns".into(),
        };
        let hover = ui.accent_border;
        div()
            .id(group.clone())
            .group(group.clone())
            .flex_none()
            .w(tok::overview::DIVIDER)
            .h_full()
            .flex()
            .items_center()
            .justify_center()
            .cursor_col_resize()
            .child(
                div()
                    .w(tok::overview::GRIP_W)
                    .h(tok::overview::GRIP_H)
                    .rounded(tok::radius::BADGE)
                    .bg(ui.border_hover)
                    .group_hover(group, move |style| style.bg(hover)),
            )
            .on_mouse_down(
                gpui::MouseButton::Left,
                cx.listener(move |this, event: &gpui::MouseDownEvent, _, cx| {
                    let sizes = &this.overview_sizes;
                    let start_value = match divider {
                        Divider::Queue => sizes.queue_w.unwrap_or(sizes.queue_seen.get()),
                        Divider::Columns => sizes.left_share.unwrap_or(0.5),
                    };
                    if let Some(state) = this.overview.as_mut() {
                        state.divider_drag = Some(DividerDrag {
                            divider,
                            start_x: f32::from(event.position.x),
                            start_value,
                        });
                    }
                    cx.stop_propagation();
                }),
            )
            .into_any_element()
    }

    fn overview_divider_move(
        &mut self,
        event: &gpui::MouseMoveEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(drag) = self.overview.as_ref().and_then(|state| state.divider_drag) else {
            return;
        };
        if event.pressed_button != Some(gpui::MouseButton::Left) {
            self.overview_divider_release(cx);
            return;
        }
        let delta = f32::from(event.position.x) - drag.start_x;
        let columns = self
            .overview
            .as_ref()
            .map_or(0, |state| state.panes.keys().len());
        let divider_w = f32::from(tok::overview::DIVIDER);
        let pane_min = f32::from(tok::overview::PANE_MIN);
        let sizes = &mut self.overview_sizes;
        match drag.divider {
            Divider::Queue => {
                sizes.queue_w = Some(panes::dragged_queue_width(
                    drag.start_value,
                    delta,
                    sizes.row_w.get(),
                    columns,
                    f32::from(tok::overview::QUEUE_MIN),
                    pane_min,
                    divider_w,
                ));
            }
            Divider::Columns => {
                sizes.left_share = Some(panes::dragged_left_share(
                    drag.start_value,
                    delta,
                    sizes.columns_w.get(),
                    pane_min,
                    divider_w,
                ));
            }
        }
        cx.notify();
    }

    fn overview_divider_release(&mut self, cx: &mut Context<Self>) {
        if let Some(state) = self.overview.as_mut()
            && state.divider_drag.take().is_some()
        {
            self.save_session(cx);
            cx.notify();
        }
    }

    /// Which column a row's session is open in: a small frame with the
    /// column's half filled, or all of it when it is alone.
    fn pane_marker(&self, key: SessionKey, ui: crate::theme::UiColors) -> Option<AnyElement> {
        let keys = self.overview.as_ref()?.panes.keys().to_vec();
        let at = keys.iter().position(|open| *open == key)?;
        let alone = keys.len() == 1;
        let fill = div().h_full().rounded(tok::radius::BADGE).bg(ui.muted);
        let fill = if alone {
            fill.w_full()
        } else {
            fill.w(gpui::relative(0.5))
        };
        Some(
            div()
                .flex_none()
                .flex()
                .when(at == 1, |el| el.justify_end())
                .w(tok::overview::MARKER_W)
                .h(tok::overview::MARKER_H)
                .p(px(1.))
                .rounded(tok::radius::BADGE)
                .border_1()
                .border_color(ui.muted)
                .child(fill)
                .into_any_element(),
        )
    }

    /// What a column offers while a row is dragged over the sessions. Alone,
    /// most of it replaces what it shows and its right part opens the row
    /// beside it; with two open, each replaces its own.
    fn overview_drop_zones(
        &self,
        key: SessionKey,
        place: PanePlace,
        ui: crate::theme::UiColors,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let dragged = self.overview.as_ref()?.row_drag?;
        if dragged == key {
            return None;
        }
        let at = place.at;
        let zone = |id: &'static str, beside: bool| {
            div()
                .id(key_id(id, key))
                .h_full()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(tok::space::SM)
                .rounded(tok::radius::PANEL_INNER)
                .text_size(tok::text::CONTROL)
                .text_color(ui.muted)
                .drag_over::<OverviewRowDrag>(move |style, _, _, _| {
                    style.bg(ui.subtle).text_color(ui.text)
                })
                .on_drop(cx.listener(move |this, drag: &OverviewRowDrag, _, cx| {
                    this.overview_drop_row(drag.key, at, beside, cx);
                }))
        };
        let replace = zone("overview-drop-replace", false)
            .flex_1()
            .child("Drop here to replace");
        let overlay = div()
            .absolute()
            .inset_0()
            .flex()
            .gap(tok::space::MD)
            .p(tok::space::MD)
            .bg(ui.base.opacity(0.6))
            .child(replace);
        let overlay = if place.current.is_none() {
            overlay.child(
                zone("overview-drop-beside", true)
                    .w(gpui::relative(0.42))
                    .border_1()
                    .border_color(ui.border_hover)
                    .bg(ui.surface)
                    .child(
                        div()
                            .text_size(tok::text::BODY)
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(ui.text)
                            .child("Open beside"),
                    )
                    .child(
                        div()
                            .text_size(tok::text::CAPTION)
                            .child(format!("or {} on a row", beside_chord())),
                    ),
            )
        } else {
            overlay
        };
        Some(overlay.into_any_element())
    }

    /// A row dropped on column `at`: beside it, or in its place.
    fn overview_drop_row(
        &mut self,
        key: SessionKey,
        at: usize,
        beside: bool,
        cx: &mut Context<Self>,
    ) {
        if let Some(state) = self.overview.as_mut() {
            state.row_drag = None;
            state.panes.focus(at);
        }
        if beside {
            self.overview_open_beside(key, cx);
        } else {
            self.overview_select(key, cx);
        }
    }

    pub(crate) fn handle_overview_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // The new-session card has the keyboard while it is open; what it
        // does not take is the task's own text.
        if self.handle_overview_new_session_key(event, window, cx) {
            cx.stop_propagation();
            return;
        }
        if self
            .overview
            .as_ref()
            .is_some_and(|state| state.new_session.is_some())
        {
            return;
        }
        // The listener sits on the Overview's root, and the columns - a
        // session's terminal, its Files tree - are inside it. A key typed
        // there bubbles up here after the terminal has sent it to its
        // program, so an arrow meant for an agent's question also moved the
        // queue's selection and swapped the session under the answer. The
        // queue's keys are the queue's only while it has the keyboard itself.
        if !self.overview_focus.is_focused(window) {
            return;
        }
        let key = event.keystroke.key.as_str();
        let modifiers = event.keystroke.modifiers;
        if key == "enter" && modifiers.secondary() && !modifiers.shift && !modifiers.alt {
            if let Some(key) = self.overview.as_ref().and_then(|state| state.selected) {
                self.overview_open_beside(key, cx);
                cx.stop_propagation();
            }
            return;
        }
        if modifiers.modified() {
            return;
        }
        match key {
            "escape" if self.overview.as_ref().is_some_and(|s| s.filter_open) => {
                if let Some(state) = self.overview.as_mut() {
                    state.filter_open = false;
                }
                cx.notify();
            }
            "up" | "down" => {
                let queue = self.overview_queue_now(cx);
                let Some(state) = self.overview.as_ref() else {
                    return;
                };
                let stops = model::stops(&queue, state.idle_open, &state.open_groups);
                if stops.is_empty() {
                    return;
                }
                let at = state
                    .selected
                    .and_then(|key| stops.iter().position(|stop| stop.key == key));
                let next = match (key, at) {
                    ("down", None) => 0,
                    ("up", None) => stops.len() - 1,
                    ("down", Some(at)) => (at + 1).min(stops.len() - 1),
                    (_, Some(at)) => at.saturating_sub(1),
                    _ => return,
                };
                let target = stops[next].key;
                self.overview_select(target, cx);
                self.overview_scroll.scroll_to_item(next);
            }
            digit if digit.len() == 1 && digit.chars().all(|c| ('1'..='9').contains(&c)) => {
                // Digits go to the selected session only while the queue has
                // the keyboard, not while the filter's menu is down.
                let Some(key) = self
                    .overview
                    .as_ref()
                    .filter(|state| !state.filter_open)
                    .and_then(|state| state.selected)
                else {
                    return;
                };
                let digit = digit.chars().next().unwrap_or('0');
                if !self.overview_answer(key, digit, window, cx) {
                    return;
                }
            }
            "enter" => {
                if let Some(key) = self.overview.as_ref().and_then(|state| state.selected) {
                    self.overview_open_here(key, window, cx);
                }
            }
            _ => return,
        }
        cx.stop_propagation();
    }

    /// Where a session lives in the panes.
    fn overview_stop(&self, key: SessionKey, cx: &Context<Self>) -> Option<WaitingStop> {
        match key {
            SessionKey::Surface(thread_id) => {
                crate::project::find_surface(&self.workspaces, thread_id).map(WaitingStop::Surface)
            }
            SessionKey::Pane(surface_id) => {
                for (ws_idx, ws) in self.workspaces.iter().enumerate() {
                    let Some(root) = &ws.root else { continue };
                    for pane in root.collect_leaves() {
                        let found = pane.read(cx).tabs.iter().position(|tab| {
                            tab.as_terminal()
                                .is_some_and(|t| t.entity_id().as_u64() == surface_id)
                        });
                        if let Some(tab_idx) = found {
                            return Some(WaitingStop::Pane {
                                ws_idx,
                                pane,
                                tab_idx,
                            });
                        }
                    }
                }
                None
            }
        }
    }

    /// The last lines under the row the pointer is on, or under the
    /// selected one: re-read only when its terminal has printed since, and
    /// at most every [`SNAPSHOT_EVERY`] while it prints.
    fn overview_peek(
        &mut self,
        key: SessionKey,
        question: bool,
        cx: &Context<Self>,
    ) -> Vec<SharedString> {
        let Some(terminal) = self.overview_terminal(key, cx) else {
            if let Some(state) = self.overview.as_mut() {
                state.peek = None;
            }
            return Vec::new();
        };
        let id = terminal.entity_id();
        let generation = terminal.read(cx).terminal.output_generation;
        if let Some(peek) = self.overview.as_ref().and_then(|s| s.peek.as_ref())
            && peek.key == key
            && peek.terminal == id
            && peek.question == question
            && (peek.generation == generation || peek.read_at.elapsed() < SNAPSHOT_EVERY)
        {
            return peek.lines.clone();
        }
        let text = terminal
            .read(cx)
            .terminal
            .extract_text()
            .unwrap_or_default();
        let lines = peek_lines(&text, question);
        if let Some(state) = self.overview.as_mut() {
            state.peek = Some(Peek {
                key,
                terminal: id,
                generation,
                question,
                read_at: std::time::Instant::now(),
                lines: lines.clone(),
            });
        }
        lines
    }

    /// Which row gets its last lines under it: the one the pointer is on,
    /// else the selected one - except a selected row of Needs you, which
    /// has its buttons there. A waiting row shows its question's choices.
    fn refresh_overview_peek(&mut self, queue: &OverviewQueue, cx: &Context<Self>) {
        let Some(state) = self.overview.as_ref() else {
            return;
        };
        let selected = state.selected;
        let in_needs_you = |key| queue.needs_you.iter().find(|row| row.key == key);
        // Only a row the pointer rests on, and not the selected one: the
        // selected session is open on the right, all of it. The lines wait
        // for the pointer to stop, so one passing over the list on its way
        // to a click does not flash a card over every row it crosses.
        let rested = state
            .hovered_at
            .is_some_and(|at| at.elapsed() >= PEEK_DWELL);
        let target = state
            .hovered
            .filter(|_| rested)
            .filter(|key| Some(*key) != selected);
        let Some(key) = target else {
            if let Some(state) = self.overview.as_mut() {
                state.peek = None;
            }
            return;
        };
        let question = in_needs_you(key).is_some_and(|row| row.state == FactState::Waiting);
        self.overview_peek(key, question, cx);
    }

    /// The last lines read for this row, when it is the one that shows them.
    fn overview_peek_of(&self, key: SessionKey) -> Option<Vec<SharedString>> {
        self.overview_peek_lines(key)
            // Nothing to show is no block at all: an empty one still has its
            // padding, and every row the pointer rested on nudged the list.
            .filter(|lines| lines.iter().any(|line| !line.trim().is_empty()))
    }

    /// The lines read for the row the pointer rests on, blank or not.
    fn overview_peek_lines(&self, key: SessionKey) -> Option<Vec<SharedString>> {
        self.overview
            .as_ref()
            .and_then(|state| state.peek.as_ref())
            .filter(|peek| peek.key == key)
            .map(|peek| peek.lines.clone())
    }

    /// The terminal a session runs in, on screen or not.
    pub(crate) fn overview_terminal(
        &self,
        key: SessionKey,
        cx: &gpui::App,
    ) -> Option<gpui::Entity<crate::terminal::TerminalView>> {
        match key {
            SessionKey::Surface(thread_id) => self.terminal_of(thread_id, cx),
            SessionKey::Pane(surface_id) => self
                .held_terminals(cx)
                .into_iter()
                .map(|(terminal, _)| terminal)
                .find(|terminal| terminal.entity_id().as_u64() == surface_id),
        }
    }

    /// The terminals on screen: those the Overview's columns draw, which
    /// is nowhere while Settings covers it. A column showing a diff or a
    /// file instead does not show its terminal. Panes hold terminals too,
    /// but nothing draws a pane, so a session in one is not seen.
    pub(crate) fn terminals_on_screen(
        &self,
        cx: &gpui::App,
    ) -> Vec<gpui::Entity<crate::terminal::TerminalView>> {
        if self.settings_section.is_some() {
            return Vec::new();
        }
        let Some(state) = self.overview.as_ref() else {
            return Vec::new();
        };
        state
            .panes
            .keys()
            .iter()
            .filter(|key| !state.in_column.contains_key(key))
            .filter_map(|&key| self.overview_terminal(key, cx))
            .collect()
    }

    /// `⏎`, a double click, and a choice that asks what to type instead:
    /// the session opens in the current column and the keyboard goes into
    /// its terminal, so what is typed next lands there.
    ///
    /// A session this window has no terminal for - one opened from the
    /// phone and never shown - has nothing to draw in a column, so it is
    /// shown in its pane, which starts its terminal.
    pub(crate) fn overview_open_here(
        &mut self,
        key: SessionKey,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(terminal) = self.overview_terminal(key, cx) else {
            let Some(stop) = self.overview_stop(key, cx) else {
                return;
            };
            self.jump_cursor = self.stop_key(&stop, cx);
            self.go_to_stop(stop, window, cx);
            return;
        };
        self.overview_show_terminal(key, cx);
        self.overview_select(key, cx);
        gpui::Focusable::focus_handle(terminal.read(cx), cx).focus(window, cx);
    }

    /// `Stop`: the key that ends the agent's turn, as `splitlane interrupt`
    /// sends it. Offered only for an agent whose key is known and only while
    /// its turn runs - on an idle input line the same key means something else.
    fn overview_interrupt(&mut self, thread_id: u64, cx: &mut Context<Self>) {
        let Some(key) = self.overview_interrupt_key(thread_id) else {
            return;
        };
        if let Some(terminal) = self.terminal_of(thread_id, cx)
            && let Err(error) = terminal.read(cx).send_keystroke(key)
        {
            log::warn!("overview: stop key not sent: {error}");
        }
    }

    fn overview_interrupt_key(&self, thread_id: u64) -> Option<&'static str> {
        let thread = self.thread_by_id(thread_id)?;
        if thread.status != crate::project::ThreadStatus::Thinking {
            return None;
        }
        thread
            .terminal_agent
            .and_then(crate::agent_launcher::TerminalAgent::interrupt_key)
    }

    /// The Claude Code session behind a key, while it waits for an answer.
    fn waiting_claude(&self, key: SessionKey) -> Option<u64> {
        let SessionKey::Surface(thread_id) = key else {
            return None;
        };
        let thread = self.thread_by_id(thread_id)?;
        (thread.status == crate::project::ThreadStatus::WaitingForInput
            && thread.terminal_agent == Some(crate::agent_launcher::TerminalAgent::ClaudeCode))
        .then_some(thread_id)
    }

    /// The choices the selected session's question offers, read from the
    /// bottom of its screen. Only Claude Code's menus are read: another
    /// agent's question says `waiting for input` and is answered in its terminal.
    fn overview_menu(&mut self, key: SessionKey, cx: &Context<Self>) -> Option<Menu> {
        self.waiting_claude(key)?;
        let lines = self.overview_snapshot(key, cx);
        menu_at_bottom(&lines).filter(|menu| !menu.choices.is_empty())
    }

    /// Press a digit in a waiting session, the way the phone presses it.
    ///
    /// Everything is checked again at the moment of the press, from a fresh
    /// read of the screen rather than the one drawn: the session still
    /// waits, the menu is still the last thing on it, and the digit is one
    /// of its buttons - never the choice left to the terminal.
    ///
    /// A choice that leaves the agent waiting for what to do instead puts
    /// the keyboard in the session's terminal, where that is typed.
    fn overview_answer(
        &mut self,
        key: SessionKey,
        digit: char,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(thread_id) = self.waiting_claude(key) else {
            return false;
        };
        let Some(terminal) = self.terminal_of(thread_id, cx) else {
            return false;
        };
        let text = terminal
            .read(cx)
            .terminal
            .extract_text()
            .unwrap_or_default();
        let lines = last_lines(&text, SNAPSHOT_LINES);
        let Some(choice) = menu_at_bottom(&lines).and_then(|menu| {
            menu.choices
                .into_iter()
                .find(|choice| choice.digit == digit)
        }) else {
            return false;
        };
        if crate::app::ipc_handler::pane_takes_input(&terminal, cx).is_err() {
            // Said here, so the caller does not say something else.
            self.show_toast("The session has exited; nothing was sent", cx);
            return true;
        }
        if let Err(error) = terminal.read(cx).send_keystroke(&digit.to_string()) {
            log::warn!("overview: answer not sent: {error}");
            return false;
        }
        if let Some(state) = self.overview.as_mut() {
            state.snapshot = None;
        }
        if choice.then_type {
            self.overview_open_here(key, window, cx);
        }
        cx.notify();
        true
    }

    /// What is under the selected row in Needs you: its question's choices,
    /// or why it is still standing there.
    fn overview_row_below(
        &self,
        row: &Row,
        menu: Option<&Menu>,
        ui: crate::theme::UiColors,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let area = || {
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(tok::space::MD)
                .pl(tok::overview::BELOW_INDENT)
                .pr(tok::space::LG)
                .pb(tok::space::XL)
        };
        if !matches!(row.state, FactState::Waiting | FactState::Failed) {
            // Held in place after its state moved on: say why it is still here.
            let why = if matches!(row.state, FactState::Starting | FactState::Running) {
                "Answered. The row moves on once the pointer leaves the list."
            } else {
                "Turn ended. The row moves on once the pointer leaves the list."
            };
            return Some(
                area()
                    .text_size(tok::text::CAPTION)
                    .text_color(ui.text_tertiary)
                    .child(why)
                    .into_any_element(),
            );
        }
        let menu = menu?;
        let key = row.key;
        let mut below = area();
        for choice in &menu.choices {
            let digit = choice.digit;
            below = below.child(
                div()
                    .id(SharedString::from(format!("overview-choice-{digit}")))
                    .flex()
                    .items_center()
                    .gap(tok::space::MD)
                    .h(tok::row::SEARCH)
                    .pl(tok::space::SM)
                    .pr(tok::space::LG)
                    .rounded(tok::radius::CONTROL)
                    .border_1()
                    .border_color(ui.border)
                    .bg(ui.base)
                    .text_size(tok::text::CONTROL)
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(ui.text)
                    .cursor_pointer()
                    .hover(|style| style.bg(ui.subtle))
                    .child(
                        div()
                            .min_w(tok::space::SECTION)
                            .px(tok::space::XS)
                            .rounded(tok::radius::TAG)
                            .bg(ui.tag_fill)
                            .flex()
                            .justify_center()
                            .font_family(tok::font::MONO)
                            .text_size(tok::mono::ROW)
                            .text_color(ui.text_secondary)
                            .child(digit.to_string()),
                    )
                    .child(choice.label.clone())
                    .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                        // The button was drawn from an earlier read; say so
                        // when the question has moved on since.
                        if !this.overview_answer(key, digit, window, cx) {
                            this.show_toast("The question has changed; nothing was sent", cx);
                        }
                    })),
            );
        }
        if let Some(kept) = kept_note(&menu.kept) {
            below = below.child(
                div()
                    .text_size(tok::text::CAPTION)
                    .text_color(ui.text_tertiary)
                    .child(kept),
            );
        }
        Some(below.into_any_element())
    }

    /// Bring the selected session's prompts up to date, off the render
    /// thread. The right side draws what was read last until this returns.
    fn read_prompts_of(&self, thread_id: u64, cx: &mut Context<Self>) {
        let Some(path) = self
            .thread_by_id(thread_id)
            .and_then(crate::claude_sessions::transcript_path)
        else {
            return;
        };
        cx.spawn(async move |this, cx| {
            smol::unblock(move || {
                crate::prompt_index::prompts_of(crate::agent_sessions::SessionAgent::Claude, &path)
            })
            .await;
            let _ = this.update(cx, |_, cx| cx.notify());
        })
        .detach();
    }

    /// The selected session's last lines, re-read only when its terminal has
    /// printed since the last read.
    fn overview_snapshot(&mut self, key: SessionKey, cx: &Context<Self>) -> Vec<SharedString> {
        let Some(terminal) = self.overview_terminal(key, cx) else {
            return Vec::new();
        };
        let id = terminal.entity_id();
        let generation = terminal.read(cx).terminal.output_generation;
        if let Some(snapshot) = self.overview.as_ref().and_then(|s| s.snapshot.as_ref())
            && snapshot.terminal == id
            && (snapshot.generation == generation || snapshot.read_at.elapsed() < SNAPSHOT_EVERY)
        {
            return snapshot.lines.clone();
        }
        let text = terminal
            .read(cx)
            .terminal
            .extract_text()
            .unwrap_or_default();
        let lines = last_lines(&text, SNAPSHOT_LINES);
        if let Some(state) = self.overview.as_mut() {
            state.snapshot = Some(Snapshot {
                terminal: id,
                generation,
                read_at: std::time::Instant::now(),
                lines: lines.clone(),
            });
        }
        lines
    }
}

/// How many of a session's last lines are drawn under its row.
const PEEK_LINES: usize = 3;

/// The last `n` lines with something on them, for a glance at a session
/// from its row: blank lines tell a glance nothing, and neither does the
/// agent's own input box and status lines under it.
fn last_written_lines(text: &str, n: usize) -> Vec<SharedString> {
    let mut lines: Vec<SharedString> = without_input_chrome(text)
        .into_iter()
        .rev()
        .filter(|line| !line.trim().is_empty() && !is_rule(line))
        .take(n)
        .map(|line| SharedString::from(line.trim_end().to_string()))
        .collect();
    lines.reverse();
    lines
}

/// How far above the screen's last line an agent's input box may start and
/// still be taken for one: its two rules, the prompt and a few status lines.
/// A rule higher than this is the session's own output and stays.
const CHROME_LINES: usize = 10;

/// The most lines between the input box's two rules: a prompt typed over
/// a few lines. Rules further apart frame something else.
const PROMPT_LINES: usize = 4;

/// A screen's lines without the input box an agent draws at its bottom.
/// Claude Code and agents like it frame the prompt between two horizontal
/// rules and print their model, context and mode under it; to a glance at
/// the session those lines are the same on every screen. Only that shape
/// is cut - two rules close together near the bottom, from the upper one
/// down. A lone rule, or rules far apart, may be the session's own output,
/// a table's say, and the glance must not hide that, so the screen is then
/// left as it is.
fn without_input_chrome(text: &str) -> Vec<&str> {
    let mut lines: Vec<&str> = text.lines().collect();
    while lines.last().is_some_and(|line| line.trim().is_empty()) {
        lines.pop();
    }
    let floor = lines.len().saturating_sub(CHROME_LINES);
    let rules: Vec<usize> = (floor..lines.len())
        .filter(|&at| is_rule(lines[at]))
        .collect();
    if let [.., top, bottom] = rules.as_slice()
        && (2..=PROMPT_LINES + 1).contains(&(bottom - top))
    {
        lines.truncate(*top);
    }
    lines
}

/// A line drawn across the screen: horizontal strokes and nothing else, bar
/// a box's corner at either end and an ellipsis where the screen read cut it
/// short. A table's separator crosses its columns (`┼`, `├`) and is not one.
fn is_rule(line: &str) -> bool {
    let line = line.trim().trim_end_matches(['\u{2026}', '.']);
    let corner =
        |c: char| "\u{256d}\u{256e}\u{256f}\u{2570}\u{250c}\u{2510}\u{2514}\u{2518}".contains(c);
    let line = line.trim_start_matches(corner).trim_end_matches(corner);
    line.chars().count() >= 8
        && line
            .chars()
            .all(|c| matches!(c, '\u{2500}' | '\u{2501}' | '\u{2550}'))
}

/// Keeps which row the pointer is on, for the lines under it.
fn overview_hover(
    key: SessionKey,
    cx: &mut Context<SplitlaneApp>,
) -> impl Fn(&bool, &mut Window, &mut gpui::App) + 'static {
    cx.listener(move |this, hovered: &bool, _, cx| {
        let Some(state) = this.overview.as_mut() else {
            return;
        };
        if *hovered {
            state.hovered = Some(key);
            state.hovered_at = Some(std::time::Instant::now());
            // Draw again once the pointer has rested long enough.
            cx.spawn(async move |this, cx| {
                smol::Timer::after(PEEK_DWELL).await;
                let _ = this.update(cx, |_, cx| cx.notify());
            })
            .detach();
        } else if state.hovered == Some(key) {
            state.hovered = None;
            state.hovered_at = None;
        } else {
            return;
        }
        cx.notify();
    })
}

/// `idle · 1 shell · 6 min`: the rail's words for an agent idle beside a
/// background command, and how long since its turn ended. In place of the
/// row's time, which for an idle session says only `idle`.
fn shells_beside_idle(row: &Row, ui: crate::theme::UiColors) -> Option<AnyElement> {
    (row.background_shells > 0).then(|| {
        div()
            .flex_none()
            .flex()
            .items_center()
            .whitespace_nowrap()
            .font_family(tok::font::MONO)
            .text_size(tok::mono::ROW)
            .child(crate::app::slot_header::idle_with_shells_label(
                row.background_shells,
                ui,
            ))
            .children(row.secs.map(|secs| {
                div()
                    .text_color(ui.muted)
                    .child(format!("\u{a0}\u{b7}\u{a0}{}", model::span_label(secs)))
            }))
            .into_any_element()
    })
}

/// The right side with no session open.
fn empty_pane(ui: crate::theme::UiColors) -> AnyElement {
    let key = |chord: &'static str, what: &'static str| {
        div()
            .flex()
            .gap(tok::space::SM)
            .child(
                div()
                    .font_family(tok::font::MONO)
                    .text_color(ui.text_secondary)
                    .child(chord),
            )
            .child(what)
    };
    div()
        .flex_1()
        .h_full()
        .min_w_0()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(tok::space::LG)
        .rounded(tok::radius::PANEL)
        .border_1()
        .border_dashed()
        .border_color(ui.border)
        .child(
            gpui::svg()
                .size(tok::overview::EMPTY_ICON)
                .path("icons/terminal.svg")
                .text_color(ui.faint),
        )
        .child(
            div()
                .text_size(tok::text::BODY)
                .font_weight(gpui::FontWeight::MEDIUM)
                .text_color(ui.text_secondary)
                .child("No session open"),
        )
        .child(
            div()
                .text_size(tok::text::CONTROL)
                .text_color(ui.muted)
                .child("Select a session in the queue to open it here."),
        )
        .child(
            div()
                .flex()
                .gap(tok::space::XL)
                .text_size(tok::text::CAPTION)
                .text_color(ui.muted)
                .child(key(beside_chord(), "or drag a row: two side by side")),
        )
        .into_any_element()
}

/// A row's drag: the session, and the name its preview shows.
fn row_drag(row: &Row) -> OverviewRowDrag {
    OverviewRowDrag {
        key: row.key,
        title: match &row.name {
            RowName::Shown(name) => name.clone().into(),
            RowName::Private { group } => format!("a session in {group}").into(),
        },
    }
}

/// The preview a dragged row shows under the pointer, recording the drag so
/// the columns can offer where it may land.
fn row_drag_preview(
    app: gpui::WeakEntity<SplitlaneApp>,
) -> impl Fn(
    &OverviewRowDrag,
    gpui::Point<gpui::Pixels>,
    &mut Window,
    &mut gpui::App,
) -> gpui::Entity<crate::pane_drag::TabDragPreview>
+ 'static {
    move |drag, _, _, cx| {
        let key = drag.key;
        // And draw again: the drop zones are drawn from this, and nothing
        // else asks for a frame until the pointer moves over something.
        let _ = app.update(cx, |app, cx| {
            if let Some(state) = app.overview.as_mut() {
                state.row_drag = Some(key);
            }
            cx.notify();
        });
        cx.new(|_| crate::pane_drag::TabDragPreview {
            title: drag.title.clone(),
            icon: SharedString::from("icons/terminal.svg"),
        })
    }
}

/// `⌘⏎` as this platform writes it.
fn beside_chord() -> &'static str {
    if cfg!(target_os = "macos") {
        "\u{2318}\u{23ce}"
    } else {
        "Ctrl+Enter"
    }
}

/// Reads the width its parent was laid out at, without taking any room, so
/// a drag can start from what is on screen.
fn width_probe(into: std::rc::Rc<std::cell::Cell<f32>>) -> impl IntoElement {
    gpui::canvas(
        move |bounds, _, _| into.set(f32::from(bounds.size.width)),
        |_, _, _, _| {},
    )
    .absolute()
    .size_full()
}

/// A row's last lines: verbatim, in the terminal's font, so they read as
/// the session's output and not as another control. A waiting row's whole
/// question comes first, wrapped.
fn peek_block(
    question: Option<String>,
    lines: Vec<SharedString>,
    ui: crate::theme::UiColors,
) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .px(tok::space::MD)
        .py(tok::space::SM)
        .when_some(question, |block, question| {
            block.child(
                div()
                    .pb(tok::space::XS)
                    .text_size(tok::text::ROW)
                    .text_color(ui.text_body)
                    .child(question),
            )
        })
        .children(lines.into_iter().map(|line| {
            div()
                .whitespace_nowrap()
                .truncate()
                .font_family(tok::font::MONO)
                .text_size(tok::mono::INLINE)
                .text_color(ui.text_tertiary)
                .child(line)
        }))
        .into_any_element()
}

/// A row's last lines float over the rows below it instead of pushing them
/// down. Drawn inline, every row the pointer rested on moved the whole list
/// under the pointer, which then landed on another row and opened that one.
/// Deferred, so it paints over the rows that follow and is not clipped by
/// the list's scroll area; it needs a `relative()` row box to hang from.
fn peek_popover(block: AnyElement, ui: crate::theme::UiColors) -> AnyElement {
    gpui::deferred(
        div()
            .occlude()
            .absolute()
            .top(gpui::relative(1.))
            .left(tok::overview::BELOW_INDENT)
            .right(tok::space::LG)
            .bg(ui.overlay)
            .border_1()
            .border_color(ui.border)
            .rounded(tok::radius::MENU)
            .shadow(crate::ui_primitives::menu_shadow(ui))
            .child(block),
    )
    .with_priority(4)
    .into_any_element()
}

/// What goes under a row: for a waiting session, the choices its question
/// ends with when its screen ends with them; otherwise the screen's last
/// lines with something on them.
fn peek_lines(text: &str, question: bool) -> Vec<SharedString> {
    if question
        && let Some(menu) = menu_at_bottom(&last_lines(text, SNAPSHOT_LINES))
            .filter(|menu| !menu.choices.is_empty())
    {
        return menu
            .choices
            .iter()
            .map(|choice| SharedString::from(format!("{}  {}", choice.digit, choice.label)))
            .collect();
    }
    last_written_lines(text, PEEK_LINES)
}

/// The last `n` lines of a screen read, with the blank lines under the
/// cursor dropped: a screen is mostly empty below its prompt.
fn last_lines(text: &str, n: usize) -> Vec<SharedString> {
    let lines: Vec<&str> = text.lines().collect();
    let end = lines
        .iter()
        .rposition(|line| !line.trim().is_empty())
        .map_or(0, |at| at + 1);
    let start = end.saturating_sub(n);
    lines[start..end]
        .iter()
        .map(|line| SharedString::from(line.trim_end().to_string()))
        .collect()
}

/// The line beside the buttons that says which choice stays in the terminal.
fn kept_note(kept: &[char]) -> Option<String> {
    match kept {
        [] => None,
        [one] => Some(format!(
            "Option {one}, which stops asking, stays in the terminal"
        )),
        _ => Some("The options that stop asking stay in the terminal".to_string()),
    }
}

/// Two letters that tell a project from its neighbours on a row.
pub(crate) fn project_mark(title: &str) -> SharedString {
    let letters: String = title
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .take(2)
        .filter_map(|word| word.chars().next())
        .collect();
    let mark = if letters.chars().count() >= 2 {
        letters
    } else {
        title
            .chars()
            .filter(|c| c.is_alphanumeric())
            .take(2)
            .collect()
    };
    SharedString::from(mark.to_lowercase())
}

/// The fill behind the Needs you block: the waiting colour, a little
/// stronger on a light theme.
fn wait_tint(ui: crate::theme::UiColors) -> gpui::Hsla {
    let share = if ui.base.l > 0.5 {
        tok::overview::WAIT_TINT_LIGHT
    } else {
        tok::overview::WAIT_TINT_DARK
    };
    ui.attention.opacity(share)
}

fn state_dot(
    id: SharedString,
    state: FactState,
    unread: bool,
    ui: crate::theme::UiColors,
) -> AnyElement {
    use crate::app::announce::DotFill;
    let fill = match state {
        FactState::Waiting => DotFill::Solid(ui.attention),
        FactState::Failed => DotFill::Solid(ui.agent_error),
        FactState::Running => DotFill::Solid(ui.accent),
        FactState::Starting => DotFill::Ring(ui.muted),
        // The rail's own mark for a result nobody has read: hollow, in the
        // accent - news, not a request, and not the project's colour either.
        FactState::Idle if unread => DotFill::Ring(ui.accent),
        FactState::Idle => DotFill::Solid(ui.faint.opacity(0.5)),
    };
    crate::app::announce::announceable_dot(id, tok::overview::DOT, fill, ui.attention, None)
}

fn state_word(state: FactState) -> &'static str {
    match state {
        FactState::Starting => "starting",
        FactState::Running => "running",
        FactState::Waiting => "waiting for you",
        FactState::Failed => "failed",
        FactState::Idle => "idle",
    }
}

fn mark_tag(mark: SharedString, ui: crate::theme::UiColors) -> AnyElement {
    div()
        .flex_none()
        .w(tok::overview::MARK_W)
        .h(tok::overview::MARK_H)
        .rounded(tok::radius::BADGE)
        .bg(ui.tag_fill)
        .flex()
        .items_center()
        .justify_center()
        .font_family(tok::font::MONO)
        .text_size(tok::mono::HINT)
        .text_color(ui.text_secondary)
        .child(mark)
        .into_any_element()
}

fn lock_tag(ui: crate::theme::UiColors) -> AnyElement {
    div()
        .flex_none()
        .w(tok::overview::MARK_W)
        .h(tok::overview::MARK_H)
        .rounded(tok::radius::BADGE)
        .bg(ui.tag_fill)
        .flex()
        .items_center()
        .justify_center()
        .child(
            gpui::svg()
                .size(tok::mono::LABEL)
                .path("icons/lock.svg")
                .text_color(ui.text_secondary),
        )
        .into_any_element()
}

fn small_tag(text: String, ui: crate::theme::UiColors) -> AnyElement {
    div()
        .flex_none()
        .px(tok::space::SM)
        .rounded(tok::radius::BADGE)
        .bg(ui.tag_fill)
        .font_family(tok::font::MONO)
        .text_size(tok::mono::PATH)
        .text_color(ui.text_secondary)
        .whitespace_nowrap()
        .child(text)
        .into_any_element()
}

fn section_heading(label: &'static str, count: usize, ui: crate::theme::UiColors) -> AnyElement {
    div()
        .flex()
        .gap(tok::space::MD)
        .px(tok::space::LG)
        .mb(tok::space::MD)
        .font_family(tok::font::MONO)
        .text_size(tok::mono::ROW)
        .text_color(ui.text_secondary)
        .child(label)
        .child(div().text_color(ui.muted).child(format!("\u{b7} {count}")))
        .into_any_element()
}

fn key_id(prefix: &str, key: SessionKey) -> SharedString {
    match key {
        SessionKey::Surface(id) => format!("{prefix}-s{id}").into(),
        SessionKey::Pane(id) => format!("{prefix}-p{id}").into(),
    }
}

impl SplitlaneApp {
    /// The main area while the Overview is open.
    pub(crate) fn render_overview(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let ui = crate::theme::ui_colors();
        let walking = self.overview_focus.is_focused(window);
        if let Some(state) = self.overview.as_mut() {
            state.walking = walking;
            // Let go for good: a hold kept aside came back with the pointer
            // and moved a row you had since worked in back where you picked it.
            if !model::hold_still_needed(state.hovered.is_some(), walking) {
                state.held = None;
            }
        }
        self.overview_settle_rename(cx);
        self.overview_stamp_shown();
        if !cx.has_active_drag()
            && let Some(state) = self.overview.as_mut()
        {
            state.row_drag = None;
        }
        let queue = self.overview_queue_now(cx);
        self.refresh_overview_peek(&queue, cx);
        let menu = self
            .overview
            .as_ref()
            .and_then(|state| state.selected)
            .and_then(|key| self.overview_menu(key, cx));
        let Some(state) = self.overview.as_ref() else {
            return div().into_any_element();
        };
        let selected = state.selected;
        let idle_open = state.idle_open;
        let open_groups = state.open_groups.clone();

        let mut list = div()
            .flex_none()
            .w_full()
            .flex()
            .flex_col()
            .gap(tok::overview::SECTION_GAP);

        if !queue.needs_you.is_empty() {
            let mut block = div()
                .flex()
                .flex_col()
                .gap(px(2.))
                .pt(tok::space::LG)
                .px(tok::space::SM)
                .pb(tok::space::SM)
                .rounded(tok::radius::PANEL)
                .bg(wait_tint(ui))
                .child(section_heading("NEEDS YOU", queue.counts.needs_you, ui));
            for row in &queue.needs_you {
                let below = (selected == Some(row.key))
                    .then(|| self.overview_row_below(row, menu.as_ref(), ui, cx))
                    .flatten();
                block =
                    block.child(self.overview_row(row, Section::NeedsYou, selected, below, ui, cx));
            }
            list = list.child(block);
        }
        if !queue.finished.is_empty() {
            let mut block = div()
                .flex()
                .flex_col()
                .gap(px(2.))
                .px(tok::space::SM)
                .child(section_heading("FINISHED", queue.counts.finished, ui));
            for row in &queue.finished {
                block =
                    block.child(self.overview_row(row, Section::Finished, selected, None, ui, cx));
            }
            list = list.child(block);
        }
        if !queue.working.is_empty() {
            let mut block = div()
                .flex()
                .flex_col()
                .gap(px(2.))
                .px(tok::space::SM)
                .child(section_heading("WORKING", queue.counts.working, ui));
            for entry in &queue.working {
                block = block.child(self.overview_entry(
                    entry,
                    Section::Working,
                    selected,
                    &open_groups,
                    ui,
                    cx,
                ));
            }
            list = list.child(block);
        }
        if !queue.idle.is_empty() {
            let mut block = div().flex().flex_col().gap(px(2.)).px(tok::space::SM);
            block = block.child(
                div()
                    .id("overview-idle-toggle")
                    .flex()
                    .items_center()
                    .gap(tok::space::SM)
                    .h(tok::overview::QUIET_ROW)
                    .px(tok::space::LG)
                    .border_t_1()
                    .border_color(ui.divider)
                    .text_size(tok::text::ROW)
                    .text_color(ui.muted)
                    .cursor_pointer()
                    .child(format!("Idle \u{b7} {}", queue.counts.idle))
                    .child(
                        gpui::svg()
                            .size(tok::mono::LABEL)
                            .path(if idle_open {
                                "icons/chevron-down.svg"
                            } else {
                                "icons/chevron-right.svg"
                            })
                            .text_color(ui.muted),
                    )
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        if let Some(state) = this.overview.as_mut() {
                            state.idle_open = !state.idle_open;
                            state.idle_opened_for_filter = false;
                        }
                        cx.notify();
                    })),
            );
            if idle_open {
                for entry in &queue.idle {
                    block = block.child(self.overview_entry(
                        entry,
                        Section::Idle,
                        selected,
                        &open_groups,
                        ui,
                        cx,
                    ));
                }
            }
            list = list.child(block);
        }
        if queue.needs_you.is_empty()
            && queue.finished.is_empty()
            && queue.working.is_empty()
            && queue.idle.is_empty()
        {
            list = list.child(
                div()
                    .px(tok::space::LG)
                    .text_size(tok::text::BODY)
                    .text_color(ui.text_tertiary)
                    .child("No sessions. Start one from a project in the rail."),
            );
        }

        let queue_card = div()
            .min_w(tok::overview::QUEUE_MIN)
            .h_full()
            .flex()
            .flex_col()
            .gap(tok::space::SECTION)
            .pt(tok::space::XXL)
            .px(tok::space::XL)
            .rounded(tok::radius::PANEL)
            .bg(ui.base)
            .border_1()
            .border_color(ui.pane_border_idle)
            .child(self.render_overview_header(ui, cx))
            .child(
                div()
                    .id("overview-queue")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.overview_scroll)
                    // A row that changes section under the pointer is drawn
                    // as a new element, and the old one never hears the
                    // pointer leave; without this its lines stayed open over
                    // the list after `×` put a finished row away.
                    .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                        if *hovered {
                            return;
                        }
                        if let Some(state) = this.overview.as_mut()
                            && state.hovered.is_some()
                        {
                            state.hovered = None;
                            state.hovered_at = None;
                            cx.notify();
                        }
                    }))
                    .pb(tok::space::SECTION)
                    .child(list),
            );

        self.overview_follow_records(cx);
        // The sessions open on the right. One that has ended since leaves its
        // column; the session in the other stays where it is.
        let alive: HashSet<SessionKey> = self
            .overview_facts(cx)
            .0
            .iter()
            .map(|fact| fact.key)
            .collect();
        let (pane_keys, current) = match self.overview.as_mut() {
            Some(state) => {
                state.panes.retain(|key| alive.contains(&key));
                (state.panes.keys().to_vec(), state.panes.current_index())
            }
            None => (Vec::new(), 0),
        };
        self.overview_files_follow(&pane_keys, cx);
        let side_by_side = pane_keys.len() > 1;
        let columns: Vec<AnyElement> = pane_keys
            .iter()
            .enumerate()
            .filter_map(|(at, key)| {
                let place = PanePlace {
                    at,
                    current: side_by_side.then_some(at == current),
                };
                self.render_overview_detail(*key, place, ui, cx)
            })
            .collect();
        let sizes = self.overview_sizes.clone();
        // The queue's width as drawn, for a drag of its divider to start from.
        let queue_seen = sizes.queue_seen.clone();
        let queue_card = queue_card.relative().child(width_probe(queue_seen));
        // Until a divider is dragged: one session takes the width a session
        // needs and the queue the rest; two take the room and the queue keeps
        // its minimum. After, the queue keeps the width it was dragged to.
        // A set width, not a grown one: a flex item's basis wins over its
        // width, so the queue takes no part in growing once it has one.
        // A width kept from a wider window, or from before a second column
        // opened, gives the columns their minimum back.
        let row_w = sizes.row_w.get();
        let queue_w = sizes.queue_w.map(|w| {
            if row_w > 0.0 {
                panes::dragged_queue_width(
                    w,
                    0.0,
                    row_w,
                    pane_keys.len().max(1),
                    f32::from(tok::overview::QUEUE_MIN),
                    f32::from(tok::overview::PANE_MIN),
                    f32::from(tok::overview::DIVIDER),
                )
            } else {
                w
            }
        });
        let queue_card = match (queue_w, side_by_side) {
            (Some(w), _) => queue_card.flex_none().w(px(w)),
            (None, true) => queue_card.flex_none().w(tok::overview::QUEUE_MIN),
            (None, false) => queue_card.flex_1(),
        };
        let columns_w = sizes.columns_w.get();
        let mut area = div()
            .relative()
            .h_full()
            .min_w_0()
            .flex()
            .flex_row()
            .child(width_probe(sizes.columns_w.clone()));
        area = if sizes.queue_w.is_none() && !side_by_side {
            area.w(tok::overview::DETAIL).flex_shrink_1()
        } else {
            area.flex_1()
        };
        let divider_w = f32::from(tok::overview::DIVIDER);
        // With none open the place stays, saying how to fill it, rather than
        // the queue taking the room and moving under the pointer.
        if columns.is_empty() {
            area = area
                .child(empty_pane(ui))
                .drag_over::<OverviewRowDrag>(move |style, _, _, _| style.bg(ui.subtle))
                .on_drop(cx.listener(|this, drag: &OverviewRowDrag, _, cx| {
                    this.overview_drop_row(drag.key, 0, false, cx);
                }));
        }
        let mut columns = columns.into_iter();
        if let Some(first) = columns.next() {
            let first = div().h_full().min_w_0().child(first);
            let first = match (columns.len(), columns_w > 0.0) {
                (1.., true) => {
                    let share = sizes.left_share.unwrap_or(0.5);
                    first.flex_none().w(px(share * (columns_w - divider_w)))
                }
                _ => first.flex_1(),
            };
            area = area.child(first);
        }
        for column in columns {
            area = area
                .child(self.overview_divider(Divider::Columns, ui, cx))
                .child(div().flex_1().h_full().min_w_0().child(column));
        }

        div()
            .size_full()
            .p(tok::space::LG)
            .track_focus(&self.overview_focus)
            .on_key_down(cx.listener(Self::handle_overview_key_down))
            .child(
                div()
                    .relative()
                    .size_full()
                    .flex()
                    .flex_row()
                    .child(width_probe(sizes.row_w.clone()))
                    .on_mouse_move(cx.listener(Self::overview_divider_move))
                    .on_mouse_up(
                        gpui::MouseButton::Left,
                        cx.listener(|this, _: &gpui::MouseUpEvent, _, cx| {
                            this.overview_divider_release(cx);
                        }),
                    )
                    .on_mouse_up_out(
                        gpui::MouseButton::Left,
                        cx.listener(|this, _: &gpui::MouseUpEvent, _, cx| {
                            this.overview_divider_release(cx);
                        }),
                    )
                    .child(queue_card)
                    .child(self.overview_divider(Divider::Queue, ui, cx))
                    .child(area),
            )
            .into_any_element()
    }

    /// The screen's title and the filter: every project, one group, or one
    /// project.
    fn render_overview_header(
        &self,
        ui: crate::theme::UiColors,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (filter, open) = self
            .overview
            .as_ref()
            .map_or((ChosenFilter::All, false), |state| {
                (state.filter, state.filter_open)
            });
        let label = match self.resolve_filter(filter) {
            OverviewFilter::All => "All projects".to_string(),
            OverviewFilter::Project(ws_idx) => self
                .workspaces
                .get(ws_idx)
                .map_or_else(|| "All projects".to_string(), |ws| ws.title.clone()),
        };
        let button = div()
            .id("overview-filter")
            .flex()
            .items_center()
            .gap(tok::space::SM)
            .h(tok::row::PROJECT)
            .px(tok::space::LG)
            .rounded(tok::radius::CONTROL)
            .border_1()
            .border_color(if open { ui.border_hover } else { ui.border })
            .text_size(tok::text::CONTROL)
            .font_weight(gpui::FontWeight::MEDIUM)
            .text_color(ui.text_secondary)
            .cursor_pointer()
            .hover(|style| style.bg(ui.subtle))
            .child(label)
            .map(|button| {
                if filter == ChosenFilter::All {
                    return button.child(
                        gpui::svg()
                            .size(tok::mono::LABEL)
                            .path("icons/chevron-down.svg")
                            .text_color(ui.text_secondary),
                    );
                }
                // A filter set is one click from gone: `×` shows every
                // project again, the label still opens the menu.
                button.child(
                    div()
                        .id("overview-filter-clear")
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(tok::radius::SMALL)
                        .cursor_pointer()
                        .hover(|style| style.bg(ui.subtle))
                        .tooltip(crate::ui_primitives::text_tooltip("Show all projects"))
                        .child(
                            gpui::svg()
                                .size(tok::mono::LABEL)
                                .path("icons/close.svg")
                                .text_color(ui.text_secondary),
                        )
                        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| {
                            cx.stop_propagation();
                        })
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                            cx.stop_propagation();
                            this.set_overview_filter(ChosenFilter::All, cx);
                        })),
                )
            })
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                if let Some(state) = this.overview.as_mut() {
                    state.filter_open = !state.filter_open;
                    state.new_session = None;
                }
                cx.notify();
            }));
        let menu = open.then(|| self.render_overview_filter_menu(filter, ui, cx));
        div()
            .relative()
            .flex()
            .items_center()
            .gap(tok::space::MD)
            .px(tok::space::SM)
            .child(self.render_overview_search(ui, cx))
            .child(button)
            .child(self.render_overview_new_session_button(ui, cx))
            .children(menu)
            .children(self.render_overview_new_session(ui, cx))
            .into_any_element()
    }

    /// `Go to project or session` at the head of the queue: the rail that
    /// carried it is thin while the Overview is open, and `⌘K` alone is a
    /// door nobody sees. It opens the palette, whose sessions open here.
    fn render_overview_search(
        &self,
        ui: crate::theme::UiColors,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let chord: SharedString = self
            .shortcut_for_action("open_command_palette")
            .unwrap_or("Unassigned")
            .to_string()
            .into();
        div()
            .id("overview-search")
            .flex_1()
            .min_w_0()
            .h(tok::row::PROJECT)
            .px(tok::space::MD)
            .flex()
            .items_center()
            .gap(tok::space::MD)
            .rounded(tok::radius::CONTROL)
            .bg(ui.overlay)
            .border_1()
            .border_color(ui.border)
            .cursor_pointer()
            .hover(|style| style.border_color(ui.border_hover))
            .child(
                gpui::svg()
                    .size(tok::mono::PATH)
                    .flex_none()
                    .path("icons/tool_search.svg")
                    .text_color(ui.muted),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(tok::text::CONTROL)
                    .text_color(ui.muted)
                    .child("Go to project or session"),
            )
            .child(
                div()
                    .flex_none()
                    .font_family(tok::font::MONO)
                    .text_size(tok::mono::LABEL)
                    .text_color(ui.faint)
                    .child(chord),
            )
            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                if let Some(state) = this.overview.as_mut() {
                    state.filter_open = false;
                    state.new_session = None;
                }
                this.open_command_palette(window, cx);
            }))
            .into_any_element()
    }

    fn render_overview_filter_menu(
        &self,
        current: ChosenFilter,
        ui: crate::theme::UiColors,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let item = |id: SharedString,
                    filter: ChosenFilter,
                    lead: Option<AnyElement>,
                    label: String,
                    trail: Option<AnyElement>,
                    cx: &mut Context<Self>| {
            let chosen = filter == current;
            div()
                .id(id)
                .flex()
                .items_center()
                .gap(tok::space::LG)
                .h(tok::row::PROJECT)
                .px(tok::space::MD)
                .rounded(tok::radius::SMALL)
                .when(chosen, |row| row.bg(ui.list_selection))
                .text_size(tok::text::ROW)
                .text_color(if chosen { ui.text } else { ui.text_secondary })
                .cursor_pointer()
                .hover(|style| style.bg(ui.subtle))
                .children(lead)
                .child(div().flex_1().min_w_0().truncate().child(label))
                .children(trail)
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.set_overview_filter(filter, cx);
                }))
                .into_any_element()
        };
        let eyebrow = |text: &str| {
            div()
                .px(tok::space::MD)
                .pt(tok::space::LG)
                .pb(tok::space::XS)
                .child(crate::ui_primitives::section_eyebrow(text.to_string(), ui))
                .into_any_element()
        };
        let mut menu = div()
            .id("overview-filter-menu")
            .absolute()
            .top(tok::row::SEARCH + tok::space::XS)
            .right_0()
            .w(tok::overview::FILTER_MENU)
            .max_h(tok::popover::LIST_MAX)
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .p(tok::space::SM)
            .rounded(tok::radius::MENU)
            .bg(ui.overlay)
            .border_1()
            .border_color(ui.border_dialog)
            .shadow(crate::ui_primitives::menu_shadow(ui))
            .occlude()
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                if let Some(state) = this.overview.as_mut() {
                    state.filter_open = false;
                }
                cx.notify();
            }))
            .child(item(
                "overview-filter-all".into(),
                ChosenFilter::All,
                None,
                "All projects".to_string(),
                None,
                cx,
            ));
        // No GROUPS: project groups are no longer shown or managed anywhere,
        // and a filter by one could not be told apart from its projects.
        if !self.workspaces.is_empty() {
            menu = menu.child(eyebrow("PROJECTS"));
            let positions = self.rail_project_positions();
            let mut order: Vec<usize> = (0..self.workspaces.len()).collect();
            order.sort_by_key(|ws_idx| positions.get(ws_idx).copied().unwrap_or(usize::MAX));
            for ws_idx in order {
                let ws = &self.workspaces[ws_idx];
                menu = menu.child(item(
                    format!("overview-filter-project-{}", ws.id).into(),
                    ChosenFilter::Project(ws.id),
                    Some(mark_tag(project_mark(&ws.title), ui)),
                    ws.title.clone(),
                    None,
                    cx,
                ));
            }
        }
        gpui::deferred(menu).with_priority(1).into_any_element()
    }

    fn overview_row(
        &self,
        row: &Row,
        section: Section,
        selected: Option<SessionKey>,
        below: Option<AnyElement>,
        ui: crate::theme::UiColors,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let is_selected = selected == Some(row.key);
        // Needs you is a tinted block, and a selected row inside it is a card.
        let in_block = section == Section::NeedsYou;
        let key = row.key;
        let has_text = row.text.is_some();
        let mark = self
            .workspaces
            .get(row.ws_idx)
            .map(|ws| project_mark(&ws.title))
            .unwrap_or_default();
        let (name, private) = match &row.name {
            RowName::Shown(name) => (name.clone(), false),
            RowName::Private { group } => (format!("a session in {group}"), true),
        };
        let tag = if row.coordinator && section == Section::NeedsYou {
            Some("coordinator".to_string())
        } else {
            row.opened_by.as_ref().map(|by| format!("opened by {by}"))
        };
        let text_tone = match (section, row.state) {
            (Section::NeedsYou, FactState::Waiting)
                if row.text.as_deref() != Some("waiting for input") =>
            {
                ui.text
            }
            (Section::NeedsYou, _) => ui.text_secondary,
            _ => ui.text_body,
        };
        // A finished session whose result has been read stays a while, a
        // step quieter than one with news in it.
        let quiet_name = section == Section::Finished && !row.unread;
        let time = model::time_label(section, row.state, row.secs);
        let time_tone = match row.state {
            FactState::Failed => ui.agent_error,
            _ if section == Section::NeedsYou => ui.text_tertiary,
            _ => ui.muted,
        };
        let resting = if is_selected {
            if in_block { ui.base } else { ui.list_selection }
        } else {
            ui.subtle.opacity(0.0)
        };
        let line = div()
            .id(key_id("overview-row", key))
            .flex()
            .items_center()
            .gap(tok::space::LG)
            .h(tok::overview::ROW)
            .px(tok::space::LG)
            .rounded(tok::radius::PANEL_INNER)
            .child(state_dot(
                key_id("overview-dot", key),
                row.state,
                row.unread,
                ui,
            ))
            .child(if private {
                lock_tag(ui)
            } else {
                mark_tag(mark, ui)
            })
            .child(
                div()
                    .map(|el| {
                        // The fixed column only lines up the texts beside
                        // the names; with none, the name takes the row.
                        if has_text {
                            el.flex_none().w(tok::overview::NAME)
                        } else {
                            el.flex_1().min_w_0()
                        }
                    })
                    .truncate()
                    .text_size(tok::text::BODY)
                    .font_weight(if quiet_name {
                        gpui::FontWeight::NORMAL
                    } else {
                        gpui::FontWeight::SEMIBOLD
                    })
                    .text_color(if quiet_name { ui.text_body } else { ui.text })
                    .child(name),
            )
            .when_some(tag, |el, tag| el.child(small_tag(tag, ui)))
            .when(has_text, |el| {
                el.child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_size(tok::text::BODY)
                        .text_color(text_tone)
                        .children(row.text.clone()),
                )
            })
            .children(self.pane_marker(row.key, ui))
            .when_some(time, |el, time| {
                el.child(
                    div()
                        .flex_none()
                        .font_family(tok::font::MONO)
                        .text_size(tok::mono::ROW)
                        .text_color(time_tone)
                        .child(time),
                )
            })
            // Only a session with a record has a turn to put away.
            .when(
                section == Section::Finished && matches!(key, SessionKey::Surface(_)),
                |el| el.child(self.overview_put_away_button(key, ui, cx)),
            )
            .cursor_pointer()
            .animated_hover(move |style, delta| {
                style.bg(lerp_color(ui.subtle.opacity(0.0), ui.subtle, delta));
            })
            .on_drag(row_drag(row), row_drag_preview(cx.weak_entity()))
            .on_mouse_down(gpui::MouseButton::Right, self.overview_row_menu(key, cx))
            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                // A session that needs you is clicked to be answered: the
                // keyboard goes to its terminal, where its question takes
                // the arrows and the digits, as a double click does.
                if event.click_count() > 1 {
                    this.overview_open_here(key, window, cx);
                } else if event.modifiers().secondary() {
                    // ⌘-click: beside the session you are in.
                    this.overview_open_beside(key, cx);
                } else if in_block {
                    this.overview_open_here(key, window, cx);
                } else {
                    this.overview_select(key, cx);
                }
            }));
        let question = row
            .text
            .clone()
            .filter(|text| row.state == FactState::Waiting && text != "waiting for input");
        // A waiting session's question opens under it even when its screen
        // has nothing else to show.
        let peek = match (self.overview_peek_of(key), question) {
            (Some(lines), question) => Some(peek_block(question, lines, ui)),
            (None, Some(question)) if self.overview_peek_lines(key).is_some() => {
                Some(peek_block(Some(question), Vec::new(), ui))
            }
            (None, _) => None,
        };
        div()
            .id(key_id("overview-row-box", key))
            .flex()
            .flex_col()
            .rounded(tok::radius::PANEL_INNER)
            .bg(resting)
            .when(is_selected && in_block, |row| {
                row.border_1().border_color(ui.border)
            })
            .relative()
            .on_hover(overview_hover(key, cx))
            .child(line)
            .children(below)
            .children(peek.map(|block| peek_popover(block, ui)))
            .into_any_element()
    }

    /// `×` on a finished row: put the session away into Idle now, read or
    /// not, rather than after [`model::RECENT_SECS`].
    fn overview_put_away_button(
        &self,
        key: SessionKey,
        ui: crate::theme::UiColors,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        div()
            .id(key_id("overview-put-away", key))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(tok::radius::SMALL)
            .cursor_pointer()
            .hover(|style| style.bg(ui.subtle))
            .tooltip(crate::ui_primitives::text_tooltip("Move to Idle"))
            .child(
                gpui::svg()
                    .size(tok::mono::LABEL)
                    .path("icons/close.svg")
                    .text_color(ui.text_tertiary),
            )
            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| {
                cx.stop_propagation();
            })
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                cx.stop_propagation();
                this.overview_put_away(key, cx);
            }))
            .into_any_element()
    }

    /// Put a finished session away into Idle: its turn no longer counts as
    /// recent and its result as unread. Let go of where it was selected too,
    /// or the hold would keep it in Finished under the pointer that clicked.
    pub(crate) fn overview_put_away(&mut self, key: SessionKey, cx: &mut Context<Self>) {
        let SessionKey::Surface(thread_id) = key else {
            return;
        };
        if let Some(thread) = self.thread_by_id_mut(thread_id) {
            thread.turn_ended_at = None;
            thread.finished_unseen = None;
        }
        if let Some(state) = self.overview.as_mut()
            && state.held.is_some_and(|held| held.key == key)
        {
            state.held = None;
        }
        cx.notify();
    }

    fn overview_entry(
        &self,
        entry: &Entry,
        section: Section,
        selected: Option<SessionKey>,
        open_groups: &HashSet<u64>,
        ui: crate::theme::UiColors,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        match entry {
            Entry::Row(row) => self.overview_quiet_row(row, section, selected, None, ui, cx),
            Entry::Group(group) => {
                self.overview_group(group, section, selected, open_groups, ui, cx)
            }
        }
    }

    fn overview_group(
        &self,
        group: &CoordinatorGroup,
        section: Section,
        selected: Option<SessionKey>,
        open_groups: &HashSet<u64>,
        ui: crate::theme::UiColors,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let lead_id = match group.lead.key {
            SessionKey::Surface(id) => id,
            SessionKey::Pane(id) => id,
        };
        let open = open_groups.contains(&lead_id);
        let mut column = div().flex().flex_col().child(self.overview_quiet_row(
            &group.lead,
            section,
            selected,
            Some((group, open, lead_id)),
            ui,
            cx,
        ));
        if open {
            for (bracket, member) in &group.members {
                column = column.child(self.overview_member_row(member, *bracket, selected, ui, cx));
            }
        }
        column.into_any_element()
    }

    fn overview_quiet_row(
        &self,
        row: &Row,
        section: Section,
        selected: Option<SessionKey>,
        group: Option<(&CoordinatorGroup, bool, u64)>,
        ui: crate::theme::UiColors,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let is_selected = selected == Some(row.key);
        let key = row.key;
        let mark = self
            .workspaces
            .get(row.ws_idx)
            .map(|ws| project_mark(&ws.title))
            .unwrap_or_default();
        let (name, private) = match &row.name {
            RowName::Shown(name) => (name.clone(), false),
            RowName::Private { group } => (format!("a session in {group}"), true),
        };
        let summary = group.map(|(group, _, _)| group.summary.label());
        // With nothing beside it the name takes the row; the fixed column is
        // there only to line up the texts beside the names.
        let beside = summary.is_some() || row.text.is_some();
        let lead_waits = group.is_some() && row.state == FactState::Waiting;
        let time = model::time_label(section, row.state, row.secs);
        let resting = if is_selected {
            ui.list_selection
        } else {
            ui.subtle.opacity(0.0)
        };
        let chevron = group.map(|(_, open, lead_id)| {
            div()
                .id(SharedString::from(format!("overview-group-{lead_id}")))
                .flex_none()
                .cursor_pointer()
                .child(
                    gpui::svg()
                        .size(tok::mono::LABEL)
                        .path(if open {
                            "icons/chevron-down.svg"
                        } else {
                            "icons/chevron-right.svg"
                        })
                        .text_color(ui.muted),
                )
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    if let Some(state) = this.overview.as_mut()
                        && !state.open_groups.remove(&lead_id)
                    {
                        state.open_groups.insert(lead_id);
                    }
                    cx.stop_propagation();
                    cx.notify();
                }))
        });
        let line = div()
            .id(key_id("overview-quiet", key))
            .flex()
            .items_center()
            .gap(tok::space::LG)
            .h(tok::overview::QUIET_ROW)
            .px(tok::space::LG)
            .rounded(tok::radius::PANEL_INNER)
            .bg(resting)
            .child(state_dot(
                key_id("overview-dot", key),
                row.state,
                row.unread,
                ui,
            ))
            .child(if private {
                lock_tag(ui)
            } else {
                mark_tag(mark, ui)
            })
            .child(
                div()
                    .map(|el| {
                        if beside {
                            el.flex_none().w(tok::overview::NAME)
                        } else {
                            el.flex_1().min_w_0()
                        }
                    })
                    .truncate()
                    .text_size(tok::text::BODY)
                    .text_color(ui.text_tertiary)
                    .child(name),
            )
            .child(
                div()
                    .when(beside, |el| el.flex_1())
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(tok::space::SM)
                    .font_family(tok::font::MONO)
                    .text_size(tok::mono::INLINE)
                    .text_color(ui.muted)
                    // A group's counts, or what a shell runs.
                    .child(div().min_w_0().truncate().children(summary.or_else(|| {
                        // A shell says what it runs as it was typed.
                        row.text.clone().map(
                            |text| {
                                if row.shell { format!("$ {text}") } else { text }
                            },
                        )
                    })))
                    .children(chevron),
            )
            .children(self.pane_marker(row.key, ui))
            .when(lead_waits, |el| {
                el.child(
                    div()
                        .flex_none()
                        .font_family(tok::font::MONO)
                        .text_size(tok::mono::PATH)
                        .text_color(ui.attention)
                        .child("coordinator waiting"),
                )
            })
            .when(!lead_waits, |el| match shells_beside_idle(row, ui) {
                Some(shells) => el.child(shells),
                None => el.when_some(time, |el, time| {
                    el.child(
                        div()
                            .flex_none()
                            .font_family(tok::font::MONO)
                            .text_size(tok::mono::ROW)
                            .text_color(ui.muted)
                            .child(time),
                    )
                }),
            })
            .cursor_pointer()
            .animated_hover(move |style, delta| {
                style.bg(lerp_color(resting, ui.subtle, delta));
            })
            .on_drag(row_drag(row), row_drag_preview(cx.weak_entity()))
            .on_mouse_down(gpui::MouseButton::Right, self.overview_row_menu(key, cx))
            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                if event.click_count() > 1 {
                    this.overview_open_here(key, window, cx);
                } else if event.modifiers().secondary() {
                    // ⌘-click: beside the session you are in.
                    this.overview_open_beside(key, cx);
                } else {
                    this.overview_select(key, cx);
                }
            }));
        let peek = self
            .overview_peek_of(key)
            .map(|lines| peek_block(None, lines, ui));
        div()
            .id(key_id("overview-quiet-box", key))
            .flex()
            .flex_col()
            .rounded(tok::radius::PANEL_INNER)
            .relative()
            .on_hover(overview_hover(key, cx))
            .child(line)
            .children(peek.map(|block| peek_popover(block, ui)))
            .into_any_element()
    }

    fn overview_member_row(
        &self,
        row: &Row,
        bracket: Bracket,
        selected: Option<SessionKey>,
        ui: crate::theme::UiColors,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let is_selected = selected == Some(row.key);
        let key = row.key;
        let name = match &row.name {
            RowName::Shown(name) => name.clone(),
            RowName::Private { group } => format!("a session in {group}"),
        };
        let glyph = match bracket {
            Bracket::Top => "\u{250c}",
            Bracket::Mid => "\u{251c}",
            Bracket::Last => "\u{2514}",
        };
        let (word, tone) = match row.state {
            FactState::Waiting => ("in Needs you".to_string(), ui.attention),
            FactState::Failed => ("in Needs you".to_string(), ui.agent_error),
            state => (
                model::time_label(Section::Working, state, row.secs)
                    .unwrap_or_else(|| state_word(state).to_string()),
                ui.muted,
            ),
        };
        let resting = if is_selected {
            ui.list_selection
        } else {
            ui.subtle.opacity(0.0)
        };
        let line = div()
            .id(key_id("overview-member", key))
            .flex()
            .items_center()
            .gap(tok::space::LG)
            .h(tok::overview::MEMBER_ROW)
            .px(tok::space::LG)
            .rounded(tok::radius::PANEL_INNER)
            .bg(resting)
            .child(state_dot(
                key_id("overview-dot", key),
                row.state,
                row.unread,
                ui,
            ))
            .child(
                div()
                    .flex_none()
                    .w(tok::overview::MARK_W)
                    .flex()
                    .justify_center()
                    .font_family(tok::font::MONO)
                    .text_size(tok::mono::BODY)
                    .text_color(ui.text_tertiary)
                    .child(glyph),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(tok::text::ROW)
                    .text_color(ui.text_tertiary)
                    .child(name),
            )
            .child(shells_beside_idle(row, ui).unwrap_or_else(|| {
                div()
                    .flex_none()
                    .font_family(tok::font::MONO)
                    .text_size(tok::mono::ROW)
                    .text_color(tone)
                    .child(word)
                    .into_any_element()
            }))
            .cursor_pointer()
            .animated_hover(move |style, delta| {
                style.bg(lerp_color(resting, ui.subtle, delta));
            })
            .on_drag(row_drag(row), row_drag_preview(cx.weak_entity()))
            .on_mouse_down(gpui::MouseButton::Right, self.overview_row_menu(key, cx))
            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                if event.click_count() > 1 {
                    this.overview_open_here(key, window, cx);
                } else if event.modifiers().secondary() {
                    // ⌘-click: beside the session you are in.
                    this.overview_open_beside(key, cx);
                } else {
                    this.overview_select(key, cx);
                }
            }));
        let peek = self
            .overview_peek_of(key)
            .map(|lines| peek_block(None, lines, ui));
        div()
            .id(key_id("overview-member-box", key))
            .flex()
            .flex_col()
            .rounded(tok::radius::PANEL_INNER)
            .relative()
            .on_hover(overview_hover(key, cx))
            .child(line)
            .children(peek.map(|block| peek_popover(block, ui)))
            .into_any_element()
    }

    /// One session a selected coordinator opened, on its side: its state,
    /// and a click selects it.
    fn overview_detail_member(
        &self,
        member: &model::SessionFact,
        private: bool,
        ui: crate::theme::UiColors,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let key = member.key;
        // A group that keeps names private shows the coordinator because it
        // is selected; the sessions it opened are not.
        let name = if private {
            "a session".to_string()
        } else {
            member.name.clone()
        };
        let word = match member.state {
            FactState::Waiting | FactState::Failed => {
                model::time_label(Section::NeedsYou, member.state, member.state_secs)
                    .unwrap_or_else(|| state_word(member.state).to_string())
            }
            FactState::Idle if member.unread_secs.is_some() => "done".to_string(),
            state => model::time_label(Section::Working, state, member.state_secs)
                .map(|span| format!("{} {span}", state_word(state)))
                .unwrap_or_else(|| state_word(state).to_string()),
        };
        let tone = match member.state {
            FactState::Waiting => ui.attention,
            FactState::Failed => ui.agent_error,
            _ => ui.muted,
        };
        div()
            .id(key_id("overview-detail-member", key))
            .h(tok::row::CAPTION)
            .flex()
            .items_center()
            .gap(tok::space::SM)
            .child(state_dot(
                key_id("overview-detail-member-dot", key),
                member.state,
                member.unread_secs.is_some(),
                ui,
            ))
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_size(tok::text::ROW)
                    .text_color(ui.text_body)
                    .child(name),
            )
            .child(
                div()
                    .flex_none()
                    .font_family(tok::font::MONO)
                    .text_size(tok::mono::ROW)
                    .text_color(tone)
                    .child(word),
            )
            .cursor_pointer()
            .hover(|style| style.bg(ui.subtle))
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.overview_select(key, cx);
            }))
            .into_any_element()
    }

    /// The selected session: who it is, its screen as text, what was asked
    /// and on which branch.
    fn render_overview_detail(
        &mut self,
        key: SessionKey,
        place: PanePlace,
        ui: crate::theme::UiColors,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let (facts, _) = self.overview_facts(cx);
        // The sessions it opened, in the order it opened them, for a
        // coordinator: where its work stands is what its side says instead
        // of a branch.
        let mut members: Vec<model::SessionFact> = match key {
            SessionKey::Surface(id) => facts
                .iter()
                .filter(|fact| {
                    fact.key != key && fact.opened_by.as_ref().is_some_and(|by| by.id == id)
                })
                .cloned()
                .collect(),
            SessionKey::Pane(_) => Vec::new(),
        };
        members.sort_by_key(|member| member.rail_rank);
        let fact = facts.into_iter().find(|fact| fact.key == key)?;
        let ws = self.workspaces.get(fact.ws_idx)?;
        let project = ws.title.clone();
        let branch = ws.git_branch.clone();
        let is_repo = ws.is_git_repo;
        let ws_idx = fact.ws_idx;
        // Names show in the Overview; `Keep names private` is for
        // notifications. See `overview_facts`.
        let private = false;
        let thread = match key {
            SessionKey::Surface(id) => self.thread_by_id(id),
            SessionKey::Pane(_) => None,
        };
        let agent = thread
            .and_then(|t| t.terminal_agent)
            .map(|agent| agent.display_name().to_string());
        let asked = thread
            .and_then(crate::claude_sessions::transcript_path)
            .and_then(|path| crate::prompt_index::cached(&path))
            .and_then(|prompts| prompts.last().map(str::to_string));
        let stop_thread = match key {
            SessionKey::Surface(id) => self.overview_interrupt_key(id).map(|_| id),
            SessionKey::Pane(_) => None,
        };
        let state = fact.state;
        let files_open = self.overview_files_owner() == Some(key);
        let instead = self
            .overview
            .as_ref()
            .and_then(|state| state.in_column.get(&key))
            .cloned();
        let diff_open = matches!(
            instead,
            Some(crate::app::overview::files::InColumn::Diff(_))
        );
        let unread = fact.unread_secs.is_some();
        let name = fact.name.clone();
        let at = place.at;

        let mut sub = vec![project.clone()];
        sub.extend(agent);
        let sub = sub.join(" \u{b7} ");

        let button = |id: &'static str, label: &'static str| {
            div()
                .id(id)
                .flex_none()
                .flex()
                .items_center()
                .gap(tok::space::SM)
                .h(tok::row::SEARCH)
                .px(tok::space::LG)
                .rounded(tok::radius::CONTROL)
                .border_1()
                .border_color(ui.border)
                .text_size(tok::text::CONTROL)
                .font_weight(gpui::FontWeight::MEDIUM)
                .text_color(ui.text)
                .whitespace_nowrap()
                .cursor_pointer()
                .hover(|style| style.bg(ui.subtle))
                .child(label)
        };

        let header = div()
            .flex_none()
            .flex()
            .items_center()
            .gap(tok::space::LG)
            .py(tok::space::MD)
            .pl(tok::space::XL)
            .pr(tok::space::LG)
            .bg(ui.slot_header)
            .border_b_1()
            .border_color(ui.divider)
            .child(mark_tag(project_mark(&project), ui))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(match self.overview_rename_input(key) {
                        Some(input) => div()
                            .min_w_0()
                            .bg(ui.overlay)
                            .px_1()
                            .rounded(tok::radius::METER)
                            .text_size(tok::text::TITLE)
                            .child(input)
                            .into_any_element(),
                        None => div()
                            .truncate()
                            .text_size(tok::text::TITLE)
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(ui.text)
                            .child(name)
                            .into_any_element(),
                    })
                    .child(
                        div()
                            .min_w_0()
                            .overflow_hidden()
                            .flex()
                            .items_center()
                            .gap(tok::space::SM)
                            .text_size(tok::text::CAPTION)
                            .text_color(ui.muted)
                            .whitespace_nowrap()
                            // In a narrow column the buttons keep their
                            // room and this line gives way, cut at its
                            // edge rather than drawn under them. Not an
                            // ellipsis: a truncated child in this row
                            // was laid out at no width at all.
                            .child(sub)
                            .child(state_dot(
                                key_id("overview-detail-dot", key),
                                state,
                                unread,
                                ui,
                            ))
                            .child(state_word(state)),
                    ),
            )
            .child(
                div()
                    .id(key_id("overview-files", key))
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(tok::space::SM)
                    .h(tok::row::SEARCH)
                    .px(tok::space::MD)
                    .rounded(tok::radius::CONTROL)
                    .border_1()
                    .border_color(if files_open {
                        ui.focus_border
                    } else {
                        ui.border
                    })
                    .when(files_open, |files| files.bg(ui.subtle))
                    .text_size(tok::text::CONTROL)
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(ui.text)
                    .cursor_pointer()
                    .hover(|style| style.bg(ui.subtle))
                    .tooltip(crate::ui_primitives::text_tooltip(if files_open {
                        "Hide this session's files"
                    } else {
                        "This session's files"
                    }))
                    .child(
                        gpui::svg()
                            .size(tok::mono::LABEL)
                            .path("icons/folder.svg")
                            .text_color(ui.text),
                    )
                    // Two columns side by side keep their room for the
                    // session: the folder alone says it.
                    .when(place.current.is_none(), |files| files.child("Files"))
                    .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                        this.overview_toggle_files(key, cx);
                        if this.files_sidebar_open {
                            this.files_focus.focus(window, cx);
                        }
                        cx.stop_propagation();
                    })),
            )
            .when(instead.is_some(), |header| {
                header.child(
                    button("overview-show-terminal", "")
                        .px(tok::space::MD)
                        .tooltip(crate::ui_primitives::text_tooltip("Back to the terminal"))
                        .child(
                            gpui::svg()
                                .size(tok::mono::LABEL)
                                .path("icons/terminal.svg")
                                .text_color(ui.text),
                        )
                        .when(place.current.is_none(), |back| back.child("Terminal"))
                        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                            this.overview_show_terminal(key, cx);
                            if let Some(terminal) = this.overview_terminal(key, cx) {
                                gpui::Focusable::focus_handle(terminal.read(cx), cx)
                                    .focus(window, cx);
                            }
                            cx.stop_propagation();
                        })),
                )
            })
            .when(is_repo, |header| {
                // Beside another session the icon says it, leaving the
                // column's name its room.
                let review = if place.current.is_some() {
                    button("overview-review-diff", "")
                        .px(tok::space::MD)
                        .tooltip(crate::ui_primitives::text_tooltip("Review diff"))
                        .child(
                            gpui::svg()
                                .size(tok::mono::LABEL)
                                .path("icons/diff-plus-minus.svg")
                                .text_color(ui.text),
                        )
                } else {
                    button("overview-review-diff", "Review diff")
                };
                let review = review
                    .when(diff_open, |review| {
                        review.border_color(ui.focus_border).bg(ui.subtle)
                    })
                    .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                        if let Some(focus) = this.overview_toggle_diff(key, ws_idx, cx) {
                            focus.focus(window, cx);
                        } else if let Some(terminal) = this.overview_terminal(key, cx) {
                            gpui::Focusable::focus_handle(terminal.read(cx), cx).focus(window, cx);
                        }
                        cx.stop_propagation();
                    }));
                header.child(review)
            })
            .when_some(stop_thread, |header, thread_id| {
                header.child(
                    button("overview-stop", "Stop")
                        .tooltip(crate::ui_primitives::text_tooltip("Stop this turn"))
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            this.overview_interrupt(thread_id, cx);
                        })),
                )
            })
            // Rename, restart, delete, the last answer: what the rail's row
            // offered, for the session on screen.
            .when(self.overview_thread_target(key).is_some(), |header| {
                header.child(
                    div()
                        .id(key_id("overview-session-menu", key))
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(tok::row::SEARCH)
                        .rounded(tok::radius::CONTROL)
                        .cursor_pointer()
                        .hover(|style| style.bg(ui.subtle))
                        .tooltip(crate::ui_primitives::text_tooltip("More"))
                        .child(
                            gpui::svg()
                                .size(tok::mono::LABEL)
                                .path("icons/dots.svg")
                                .text_color(ui.muted),
                        )
                        .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                            this.overview_open_session_menu(key, event.position(), cx);
                            cx.stop_propagation();
                        })),
                )
            })
            // Closes the column, not the session: it goes on, and stays
            // in the queue.
            .child(
                div()
                    .id(key_id("overview-close-pane", key))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(tok::row::SEARCH)
                    .rounded(tok::radius::CONTROL)
                    .cursor_pointer()
                    .hover(|style| style.bg(ui.subtle))
                    .tooltip(crate::ui_primitives::text_tooltip(
                        "Close - the session goes on",
                    ))
                    .child(
                        gpui::svg()
                            .size(tok::mono::LABEL)
                            .path("icons/close.svg")
                            .text_color(ui.muted),
                    )
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.overview_close_pane(at, cx);
                        cx.stop_propagation();
                    })),
            );

        // The session's own terminal view rather than a picture of it, at
        // the column's size: no pane draws, so this is the view's only place
        // on screen, and typing, scrolling and selecting work here.
        let live = self.overview_terminal(key, cx);
        let screen = div()
            .id("overview-screen")
            .flex_1()
            .min_h_0()
            .flex()
            .flex_row()
            .overflow_hidden();
        let files = files_open.then(|| self.render_files_in_column(cx));
        let screen = match (instead, live) {
            (Some(instead), _) => {
                screen.child(div().flex_none().size_full().child(instead.element()))
            }
            (None, Some(live)) => screen.child(div().flex_none().size_full().child(live)),
            // A session this window has no terminal for, such as one opened
            // from the phone and never shown: `⏎` starts one.
            (None, None) => screen.items_center().justify_center().child(
                div()
                    .text_size(tok::text::CAPTION)
                    .text_color(ui.muted)
                    .child("Press ⏎ to open the session."),
            ),
        };

        let asked = asked.filter(|_| !private);
        let branch = (!branch.is_empty()).then_some(branch);
        let mut facts: Vec<(&'static str, String, bool)> = Vec::new();
        if let Some(asked) = asked {
            facts.push(("YOU ASKED", asked, false));
        }
        if members.is_empty()
            && let Some(branch) = branch
        {
            facts.push(("BRANCH", branch, true));
        }
        let member_rows: Vec<AnyElement> = members
            .iter()
            .map(|member| self.overview_detail_member(member, private, ui, cx))
            .collect();
        // Labels in one column and values in another, rather than a row per
        // fact: a value truncated inside a row inside a column was given no
        // width and drew only its ellipsis.
        // Two rows whether or not both facts are known yet: the prompt is
        // read in the background, and a footer that grew when it arrived
        // would resize the live terminal above it a second time.
        let footer = {
            let label = |label: &'static str| {
                div()
                    .h(tok::row::CAPTION)
                    .flex()
                    .items_center()
                    .font_family(tok::font::MONO)
                    .text_size(tok::mono::LABEL)
                    .text_color(ui.text_tertiary)
                    .child(label)
                    .into_any_element()
            };
            let mut labels: Vec<AnyElement> =
                facts.iter().map(|(name, _, _)| label(name)).collect();
            let mut values: Vec<AnyElement> = facts
                .iter()
                .map(|(_, value, mono)| {
                    let text = div()
                        .h(tok::row::CAPTION)
                        .flex()
                        .items_center()
                        .truncate()
                        .child(value.clone());
                    if *mono {
                        text.font_family(tok::font::MONO)
                            .text_size(tok::mono::INLINE)
                            .text_color(ui.text_secondary)
                            .into_any_element()
                    } else {
                        text.text_size(tok::text::ROW)
                            .text_color(ui.text_body)
                            .into_any_element()
                    }
                })
                .collect();
            // One label beside the first of the sessions; the rows under it
            // keep the label column's rhythm.
            for (at, row) in member_rows.into_iter().enumerate() {
                labels.push(if at == 0 {
                    label("SESSIONS")
                } else {
                    div().h(tok::row::CAPTION).into_any_element()
                });
                values.push(row);
            }
            div()
                .flex_none()
                .flex()
                .flex_row()
                .gap(tok::space::LG)
                .pt(tok::space::MD)
                .pb(tok::space::LG)
                .px(tok::space::XXL)
                .bg(ui.surface)
                .border_t_1()
                .border_color(ui.divider)
                .child(
                    div()
                        .flex_none()
                        .w(tok::overview::FACT_LABEL)
                        .flex()
                        .flex_col()
                        .children(labels),
                )
                .child(div().flex_1().min_w_0().flex().flex_col().children(values))
                .min_h(tok::row::CAPTION * 2. + tok::space::MD + tok::space::LG)
        };

        let column = div()
            .id(key_id("overview-pane", key))
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .rounded(tok::radius::PANEL)
            .overflow_hidden()
            .bg(ui.base)
            .border_1()
            // With two open, the one a click on a row replaces - and the one
            // your keystrokes land in - has the focus border: a neutral, not
            // the accent, which means an agent at work.
            .border_color(match place.current {
                Some(true) => ui.focus_border,
                _ => ui.border,
            })
            // Any click inside a column makes it current, the terminal's
            // own included, which handles the click itself.
            .capture_any_mouse_down(cx.listener(move |this, _: &gpui::MouseDownEvent, _, cx| {
                this.overview_focus_pane(at, cx);
            }));
        // Drawn last, so they lie over the terminal while a row is dragged.
        let drop_zones = self.overview_drop_zones(key, place, ui, cx);
        let column = column.size_full().relative();
        let questions = self.render_overview_drive_questions(key, ui, cx);
        Some(
            column
                .child(header)
                .children(questions)
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .flex()
                        .flex_row()
                        .children(files)
                        .child(
                            div()
                                .flex_1()
                                .min_w(tok::overview::SCREEN_MIN)
                                .h_full()
                                .flex()
                                .flex_col()
                                .child(screen),
                        ),
                )
                .child(footer)
                .children(drop_zones)
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mark_is_two_letters_from_the_name() {
        assert_eq!(project_mark("topgun"), "to");
        assert_eq!(project_mark("immerss-ai"), "ia");
        assert_eq!(project_mark("Spec Flow"), "sf");
        assert_eq!(project_mark("x"), "x");
    }

    #[test]
    fn a_glance_skips_blank_lines() {
        let lines = last_written_lines("a\nb\n\n  \nc  \n\n", 2);
        let lines: Vec<&str> = lines.iter().map(|line| line.as_ref()).collect();
        assert_eq!(lines, ["b", "c"]);
        assert!(last_written_lines("\n \n", 3).is_empty());
    }

    #[test]
    fn a_glance_leaves_out_the_agents_input_box_and_status_lines() {
        let rule = "\u{2500}".repeat(40);
        let screen = format!(
            "\u{23fa} Done: the tests pass.\n\n{rule}\n> \n{rule}\u{2026}\n  Opus 5.5 \u{2502} splitlane \u{2591}\u{2591} 0%\n  \u{23f5}\u{23f5} auto mode on (shift+tab to cycle)\n"
        );
        let lines = last_written_lines(&screen, 3);
        let lines: Vec<&str> = lines.iter().map(|line| line.as_ref()).collect();
        assert_eq!(lines, ["\u{23fa} Done: the tests pass."]);
    }

    #[test]
    fn a_rule_far_above_the_bottom_is_output_and_stays() {
        let rule = "\u{2500}".repeat(20);
        let mut screen = format!("name  size\n{rule}\n");
        for at in 0..12 {
            screen.push_str(&format!("row {at}\n"));
        }
        let lines = last_written_lines(&screen, 2);
        let lines: Vec<&str> = lines.iter().map(|line| line.as_ref()).collect();
        assert_eq!(lines, ["row 10", "row 11"]);
        assert!(!is_rule("a \u{2500}\u{2500} b"));
        assert!(!is_rule("\u{2500}\u{2500}"));
    }

    #[test]
    fn a_table_at_the_bottom_is_output_and_stays() {
        let rule = "\u{2500}".repeat(20);
        let cross = format!("\u{251c}{rule}\u{253c}{rule}\u{2524}");
        // A lone rule under a header, then the rows.
        let screen = format!("name  size\n{rule}\na     1\nb     2\n");
        let lines = last_written_lines(&screen, 3);
        let lines: Vec<&str> = lines.iter().map(|line| line.as_ref()).collect();
        assert_eq!(lines, ["name  size", "a     1", "b     2"]);
        assert!(
            !is_rule(&cross),
            "a separator crossing columns is not a rule"
        );
        // Rules far apart frame a block of output, not a prompt.
        let screen = format!("{rule}\n1\n2\n3\n4\n5\n6\n{rule}\n");
        assert_eq!(last_written_lines(&screen, 2).len(), 2);
    }

    #[test]
    fn a_waiting_row_shows_its_choices_and_any_other_row_its_last_lines() {
        let screen = "Bash command\n\n Do you want to proceed?\n \u{276f} 1. Yes\n   2. No\n\n esc to cancel\n";
        let choices = peek_lines(screen, true);
        let choices: Vec<&str> = choices.iter().map(|line| line.as_ref()).collect();
        assert_eq!(choices, ["1  Yes", "2  No"]);
        let tail = peek_lines(screen, false);
        let tail: Vec<&str> = tail.iter().map(|line| line.as_ref()).collect();
        assert_eq!(tail, [" \u{276f} 1. Yes", "   2. No", " esc to cancel"]);
        let quiet = peek_lines("cargo build\n   Compiling app\n", true);
        assert_eq!(
            quiet.len(),
            2,
            "a question with no menu on screen shows the last lines"
        );
    }

    #[test]
    fn a_snapshot_ends_at_the_last_line_with_something_on_it() {
        let lines = last_lines("one\ntwo  \n\nthree\n\n\n", 3);
        let lines: Vec<&str> = lines.iter().map(|line| line.as_ref()).collect();
        assert_eq!(lines, ["two", "", "three"]);
        assert!(last_lines("\n\n", 5).is_empty());
    }
}
