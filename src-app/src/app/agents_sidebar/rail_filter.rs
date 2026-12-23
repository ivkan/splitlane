//! The rail's filter: `All`, `Recent`, `Active`.
//!
//! The Activity list answers "where do I go now"; this answers "how do I work
//! in the rail all day" once the projects no longer fit in it. `Active` keeps
//! the sessions something is happening in; `Recent` keeps those and the ones
//! worked with in the last [`RECENT_WINDOW_SECS`]. Both keep the projects that
//! hold a kept session, and the project in focus. The reasons behind each rule
//! are in `docs/internals/agent-state-and-the-rail.md`, under the filter.

use std::collections::HashSet;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, ClickEvent, Context, InteractiveElement, IntoElement, ParentElement, Role,
    SharedString, StatefulInteractiveElement, Styled, Window, div,
};

use crate::SplitlaneApp;
use crate::project::{Thread, ThreadStatus};
use crate::ui_primitives::{AnimatedHoverExt, lerp_color};
use crate::ui_tokens as tok;

/// How long a session stays in `Recent` after it was last worked with. Rolling
/// rather than "today" or "since launch": it covers a working day, still holds
/// last evening's work in the morning, and does not depend on when the app was
/// started or on which side of midnight somebody works.
const RECENT_WINDOW_SECS: i64 = 12 * 60 * 60;

/// How long a session has to hold the keyboard before that counts as working
/// with it. Without it a click on the way to another row would keep a session
/// in `Recent` for half a day.
const VISIT_DWELL: Duration = Duration::from_secs(10);

/// Which sessions the rail shows.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum RailFilter {
    #[default]
    All,
    Recent,
    Active,
}

impl RailFilter {
    /// What the session file says. A word this build does not know shows
    /// everything: hiding rows for a reason nobody can name is the worse error.
    pub(crate) fn from_session(filter: Option<&str>, active_only: bool) -> Self {
        match filter {
            Some("recent") => Self::Recent,
            Some("active") => Self::Active,
            Some(_) => Self::All,
            // Written before the filter had more than an on and an off.
            None if active_only => Self::Active,
            None => Self::All,
        }
    }

    pub(crate) fn as_persisted(self) -> Option<String> {
        match self {
            Self::All => None,
            Self::Recent => Some("recent".to_string()),
            Self::Active => Some("active".to_string()),
        }
    }

    /// Where a toggle for `target` leads: to it, or back to everything.
    fn toggled(self, target: Self) -> Self {
        if self == target { Self::All } else { target }
    }
}

/// The session a person is in now, and since when.
#[derive(Debug, Default)]
pub(crate) struct SessionVisit {
    current: Option<(u64, Instant)>,
}

impl SessionVisit {
    /// Take in which session holds the keyboard. Returns the session just
    /// left, if it was held long enough to count as worked with.
    ///
    /// Dated on leaving, because a window with nothing to redraw draws no
    /// frame at the ten-second mark; the session being left is in focus until
    /// then, and focus keeps its row anyway.
    fn observe(&mut self, focused: Option<u64>, now: Instant) -> Option<u64> {
        if self.current.map(|(id, _)| id) == focused {
            return None;
        }
        let ended = self
            .current
            .map(|(id, _)| id)
            .filter(|id| self.counts_for(*id, now));
        self.current = focused.map(|id| (id, now));
        ended
    }

    /// Whether the visit in progress is to `thread_id` and already counts. The
    /// session file asks, since quitting ends a visit without leaving it.
    pub(crate) fn counts_for(&self, thread_id: u64, now: Instant) -> bool {
        self.current.is_some_and(|(id, since)| {
            id == thread_id && now.saturating_duration_since(since) >= VISIT_DWELL
        })
    }
}

/// What the filter looks at for one session row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct RowFacts {
    pub(crate) status: ThreadStatus,
    /// A run ended out of sight and nobody has looked.
    pub(crate) unread: bool,
    /// Background commands the agent left alive beside an idle turn.
    pub(crate) shells_beside_idle: u32,
    /// A shell in which somebody started an agent by hand.
    pub(crate) shell_runs_agent: bool,
    /// A plain shell with a command running in it: a build, a server.
    pub(crate) shell_runs_command: bool,
    /// The session holds the keyboard.
    pub(crate) focused: bool,
    /// Worked with inside [`RECENT_WINDOW_SECS`].
    pub(crate) recent: bool,
}

impl RowFacts {
    pub(crate) fn of(thread: &Thread, focused: bool, now: i64) -> Self {
        Self {
            status: thread.status,
            unread: thread.finished_unseen.is_some(),
            shells_beside_idle: thread.rail.shells_beside_idle(thread.status),
            shell_runs_agent: thread.shell_runs_agent,
            shell_runs_command: crate::app::running_census::thread_shell_command(thread, now)
                .is_some(),
            focused,
            recent: now.saturating_sub(thread.last_worked_secs) < RECENT_WINDOW_SECS,
        }
    }
}

/// Whether `filter` keeps a session row. Pure - unit-tested.
///
/// `Recent` is `Active` and the sessions worked with lately, never a different
/// set: a session that needs somebody is on screen under either.
///
/// Kept by `Active`: running (and starting), waiting, failed, finished and unread, an
/// idle session still holding a shell - a background command it left alive,
/// or an agent somebody started in a shell by hand - and a shell with a
/// command running in it. A shell at its prompt is hidden.
///
/// **And the session in focus, whatever it is doing.** A session that has
/// just gone idle leaves the rail only once focus has left it: otherwise its
/// row would vanish from under the pointer of the person who is reading it.
pub(crate) fn keeps(filter: RailFilter, row: RowFacts) -> bool {
    match filter {
        RailFilter::All => return true,
        RailFilter::Recent if row.recent => return true,
        RailFilter::Recent | RailFilter::Active => {}
    }
    // Exhaustive on purpose: a status word added later has to be placed on
    // one side of the filter here, or the build stops - it can never be
    // hidden by default.
    let at_work = match row.status {
        ThreadStatus::Starting
        | ThreadStatus::Thinking
        | ThreadStatus::WaitingForInput
        | ThreadStatus::Failed => true,
        ThreadStatus::Idle => false,
    };
    at_work
        || row.unread
        || row.shells_beside_idle > 0
        || row.shell_runs_agent
        || row.shell_runs_command
        || row.focused
}

/// What the rail draws with a filter on.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct RailFilterView {
    /// Session rows kept, by surface record id.
    pub(crate) threads: HashSet<u64>,
    /// Projects kept, by index.
    pub(crate) projects: HashSet<usize>,
    /// Session rows hidden.
    pub(crate) hidden_sessions: usize,
    /// Projects something was hidden from: a session, or the project itself.
    pub(crate) hidden_projects: usize,
}

/// Decide the filter for every project at once. Pure - unit-tested.
///
/// A project stays when a session in it stays, and the project in focus stays
/// even when nothing is happening in it - it is where the person is working.
pub(crate) fn rail_filter_view(
    filter: RailFilter,
    projects: &[(usize, Vec<(u64, RowFacts)>)],
    focused_project: Option<usize>,
) -> RailFilterView {
    let mut view = RailFilterView::default();
    for (ws_idx, rows) in projects {
        let mut hidden_here = 0;
        for (thread_id, facts) in rows {
            if keeps(filter, *facts) {
                view.threads.insert(*thread_id);
            } else {
                hidden_here += 1;
            }
        }
        let kept = rows.len() > hidden_here || focused_project == Some(*ws_idx);
        if kept {
            view.projects.insert(*ws_idx);
        }
        view.hidden_sessions += hidden_here;
        if hidden_here > 0 || !kept {
            view.hidden_projects += 1;
        }
    }
    view
}

/// The line at the foot of the filtered rail, before its `Show all`.
/// Pure - unit-tested.
///
/// It is there so a short rail does not read as a broken one; with nothing
/// hidden there is nothing to explain, and no line.
pub(crate) fn hidden_line(sessions: usize, projects: usize) -> Option<String> {
    let projects_word = |count: usize| {
        if count == 1 {
            "1 project".to_string()
        } else {
            format!("{count} projects")
        }
    };
    match (sessions, projects) {
        (0, 0) => None,
        (0, projects) => Some(format!("{} hidden", projects_word(projects))),
        (sessions, projects) => Some(format!("{sessions} hidden in {}", projects_word(projects))),
    }
}

impl SplitlaneApp {
    pub(crate) fn handle_toggle_active_only(
        &mut self,
        _: &crate::ToggleActiveOnly,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.set_rail_filter(self.rail_filter.toggled(RailFilter::Active), cx);
    }

    pub(crate) fn handle_toggle_recent_only(
        &mut self,
        _: &crate::ToggleRecentOnly,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.set_rail_filter(self.rail_filter.toggled(RailFilter::Recent), cx);
    }

    /// Choose what the rail shows, and remember it for the next launch.
    pub(crate) fn set_rail_filter(&mut self, filter: RailFilter, cx: &mut Context<Self>) {
        if self.rail_filter == filter {
            return;
        }
        self.rail_filter = filter;
        self.save_session(cx);
        cx.notify();
    }

    /// Date the session a person is in, once they have been in it for
    /// [`VISIT_DWELL`]. Called once a frame.
    pub(crate) fn note_session_visit(&mut self, window: &Window, cx: &mut Context<Self>) {
        // A window behind another one is not being read.
        let focused = if window.is_window_active() {
            match self.focused_surface(window, cx) {
                Some(crate::app::workspace_ops::FocusedSurface::Agent { thread_id, .. }) => {
                    Some(thread_id)
                }
                _ => None,
            }
        } else {
            None
        };
        let Some(ended) = self.session_visit.observe(focused, Instant::now()) else {
            return;
        };
        let now = crate::project::now_unix_secs();
        for thread in self.workspaces.iter_mut().flat_map(|ws| &mut ws.threads) {
            if thread.id == ended {
                thread.last_worked_secs = now;
            }
        }
        self.save_session(cx);
    }

    /// The filter's decision for this frame, or `None` while it is off.
    ///
    /// `focus` is the surface holding the keyboard, as the rail already reads
    /// it for its own rows.
    pub(super) fn rail_filter_view(
        &self,
        focus: Option<crate::app::workspace_ops::FocusedSurface>,
    ) -> Option<RailFilterView> {
        if self.rail_filter == RailFilter::All {
            return None;
        }
        let focused_thread = match focus {
            Some(crate::app::workspace_ops::FocusedSurface::Agent { thread_id, .. }) => {
                Some(thread_id)
            }
            _ => None,
        };
        let now = crate::project::now_unix_secs();
        let projects: Vec<(usize, Vec<(u64, RowFacts)>)> = self
            .workspaces
            .iter()
            .enumerate()
            .map(|(ws_idx, ws)| {
                let rows = ws
                    .threads
                    .iter()
                    .map(|thread| {
                        (
                            thread.id,
                            RowFacts::of(thread, focused_thread == Some(thread.id), now),
                        )
                    })
                    .collect();
                (ws_idx, rows)
            })
            .collect();
        let focused_project = (!self.workspaces.is_empty()).then_some(self.active_idx);
        Some(rail_filter_view(
            self.rail_filter,
            &projects,
            focused_project,
        ))
    }

    /// The filter's three settings, in the `PROJECTS` row beside its `+`.
    pub(super) fn render_rail_filter(
        &self,
        ui: crate::theme::UiColors,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        div()
            .flex_none()
            .mr(tok::space::XS)
            .flex()
            .flex_row()
            .items_center()
            .children(
                [RailFilter::All, RailFilter::Recent, RailFilter::Active]
                    .map(|filter| self.render_rail_filter_choice(filter, ui, cx)),
            )
            .into_any_element()
    }

    fn render_rail_filter_choice(
        &self,
        filter: RailFilter,
        ui: crate::theme::UiColors,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (id, label, says, action) = match filter {
            RailFilter::All => ("rail-filter-all", "All", "Show all sessions", None),
            RailFilter::Recent => (
                "rail-filter-recent",
                "Recent",
                "Show the sessions at work and those you worked with in the last 12 hours",
                Some("toggle_recent_only"),
            ),
            RailFilter::Active => (
                "rail-filter-active",
                "Active",
                "Show only the sessions at work",
                Some("toggle_active_only"),
            ),
        };
        let tooltip = match action.and_then(|action| self.shortcut_for_action(action)) {
            // The default chord is scoped away from terminals and text fields,
            // and the tooltip says so: otherwise a press in a pane looks like
            // a bug.
            Some(chord) => format!("{says} ({chord} outside a terminal)"),
            None => says.to_string(),
        };
        let chosen = self.rail_filter == filter;
        let resting_fill = if chosen {
            ui.subtle
        } else {
            ui.subtle.opacity(0.0)
        };
        let resting_text = if chosen { ui.text } else { ui.dim };
        div()
            .id(id)
            .role(Role::Button)
            .aria_label(says)
            .flex_none()
            .h(tok::space::SECTION)
            // The tight step: at the rail's narrowest the three words and the
            // section label share one row.
            .px(tok::space::XS)
            .flex()
            .flex_row()
            .items_center()
            .rounded(tok::radius::TAG)
            .bg(resting_fill)
            .text_size(tok::mono::PATH)
            .text_color(resting_text)
            .child(label)
            .cursor_pointer()
            .animated_hover(move |style, delta| {
                style
                    .bg(lerp_color(resting_fill, ui.subtle, delta))
                    .text_color(lerp_color(resting_text, ui.text, delta));
            })
            .tooltip(crate::ui_primitives::text_tooltip(tooltip))
            .on_click(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                this.set_rail_filter(filter, cx);
                cx.stop_propagation();
            }))
            .into_any_element()
    }

    /// `14 hidden in 6 projects · Show all`, under the filtered list.
    pub(super) fn render_hidden_line(
        &self,
        view: &RailFilterView,
        ui: crate::theme::UiColors,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let line = hidden_line(view.hidden_sessions, view.hidden_projects)?;
        let resting = ui.text_secondary;
        Some(
            div()
                .flex_none()
                .mx(tok::space::MD)
                .px(tok::space::LG)
                .py(tok::space::MD)
                .border_t_1()
                .border_color(ui.divider)
                .flex()
                .flex_row()
                .items_center()
                .gap(tok::space::XS)
                .text_size(tok::mono::PATH)
                .text_color(ui.faint)
                .child(div().min_w_0().truncate().child(SharedString::from(line)))
                .child(div().flex_none().child("\u{b7}"))
                .child(
                    div()
                        .id("rail-show-all")
                        .role(Role::Button)
                        .flex_none()
                        .underline()
                        .text_color(resting)
                        .cursor_pointer()
                        .animated_hover(move |style, delta| {
                            style.text_color(lerp_color(resting, ui.text, delta));
                        })
                        .on_click(cx.listener(|this, _: &ClickEvent, _window, cx| {
                            this.set_rail_filter(RailFilter::All, cx);
                            cx.stop_propagation();
                        }))
                        .child("Show all"),
                )
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts(status: ThreadStatus) -> RowFacts {
        RowFacts {
            status,
            unread: false,
            shells_beside_idle: 0,
            shell_runs_agent: false,
            shell_runs_command: false,
            focused: false,
            recent: false,
        }
    }

    #[test]
    fn the_filter_keeps_what_is_happening_and_hides_what_is_not() {
        for status in [
            ThreadStatus::Starting,
            ThreadStatus::Thinking,
            ThreadStatus::WaitingForInput,
            ThreadStatus::Failed,
        ] {
            assert!(
                keeps(RailFilter::Active, facts(status)),
                "{status:?} is kept"
            );
        }
        assert!(
            !keeps(RailFilter::Active, facts(ThreadStatus::Idle)),
            "idle is hidden"
        );
        assert!(keeps(
            RailFilter::Active,
            RowFacts {
                unread: true,
                ..facts(ThreadStatus::Idle)
            }
        ));
        assert!(keeps(
            RailFilter::Active,
            RowFacts {
                shells_beside_idle: 1,
                ..facts(ThreadStatus::Idle)
            }
        ));
        assert!(keeps(
            RailFilter::Active,
            RowFacts {
                shell_runs_agent: true,
                ..facts(ThreadStatus::Idle)
            }
        ));
        assert!(
            keeps(
                RailFilter::Active,
                RowFacts {
                    shell_runs_command: true,
                    ..facts(ThreadStatus::Idle)
                }
            ),
            "a shell running a build is at work"
        );
    }

    /// The row a person is reading does not vanish when its agent goes idle;
    /// it goes once focus has left it.
    #[test]
    fn a_session_that_went_idle_leaves_only_after_focus_does() {
        let idle_in_focus = RowFacts {
            focused: true,
            ..facts(ThreadStatus::Idle)
        };
        assert!(keeps(RailFilter::Active, idle_in_focus));
        let focus_left = RowFacts {
            focused: false,
            ..idle_in_focus
        };
        assert!(!keeps(RailFilter::Active, focus_left));
    }

    #[test]
    fn projects_stay_with_their_kept_sessions_and_the_one_in_focus_always_does() {
        let projects = vec![
            // A project at work: one session kept, one hidden.
            (
                0,
                vec![
                    (10, facts(ThreadStatus::Thinking)),
                    (11, facts(ThreadStatus::Idle)),
                ],
            ),
            // Nothing happening: hidden whole.
            (
                1,
                vec![
                    (20, facts(ThreadStatus::Idle)),
                    (21, facts(ThreadStatus::Idle)),
                ],
            ),
            // Nothing happening, but in focus.
            (2, vec![(30, facts(ThreadStatus::Idle))]),
            // Empty and not in focus.
            (3, vec![]),
        ];
        let view = rail_filter_view(RailFilter::Active, &projects, Some(2));
        assert_eq!(view.threads, HashSet::from([10]));
        assert_eq!(view.projects, HashSet::from([0, 2]));
        assert_eq!(view.hidden_sessions, 4);
        assert_eq!(view.hidden_projects, 4);
        assert_eq!(
            hidden_line(view.hidden_sessions, view.hidden_projects).as_deref(),
            Some("4 hidden in 4 projects")
        );
    }

    #[test]
    fn the_hidden_line_counts_and_says_nothing_when_nothing_is_hidden() {
        assert_eq!(hidden_line(0, 0), None);
        assert_eq!(
            hidden_line(14, 6).as_deref(),
            Some("14 hidden in 6 projects")
        );
        assert_eq!(hidden_line(1, 1).as_deref(), Some("1 hidden in 1 project"));
        assert_eq!(hidden_line(0, 2).as_deref(), Some("2 projects hidden"));
    }

    #[test]
    fn recent_adds_what_was_worked_with_and_drops_nothing_active_keeps() {
        let recent_idle = RowFacts {
            recent: true,
            ..facts(ThreadStatus::Idle)
        };
        assert!(keeps(RailFilter::Recent, recent_idle));
        assert!(!keeps(RailFilter::Active, recent_idle));
        assert!(!keeps(RailFilter::Recent, facts(ThreadStatus::Idle)));
        assert!(
            keeps(RailFilter::Recent, facts(ThreadStatus::WaitingForInput)),
            "a session waiting since yesterday is still on screen"
        );
    }

    #[test]
    fn a_session_is_recent_for_twelve_hours() {
        let mut thread = Thread::new_terminal("shell".to_string(), "/".to_string(), None);
        thread.last_worked_secs = 1_000_000;
        let recent = |now| RowFacts::of(&thread, false, now).recent;
        assert!(recent(1_000_000 + RECENT_WINDOW_SECS - 1));
        assert!(!recent(1_000_000 + RECENT_WINDOW_SECS));
        assert!(recent(999_000), "a clock set back hides nothing");
    }

    #[test]
    fn a_visit_counts_only_once_it_has_lasted() {
        let start = Instant::now();
        let mut visit = SessionVisit::default();
        assert_eq!(visit.observe(Some(1), start), None);
        let passing = start + VISIT_DWELL / 2;
        assert!(!visit.counts_for(1, passing));
        assert_eq!(visit.observe(Some(2), passing), None, "passed through");

        // Looked at again and again while it holds the keyboard: one visit.
        let later = passing + VISIT_DWELL;
        assert_eq!(visit.observe(Some(2), later), None);
        assert!(visit.counts_for(2, later));
        assert!(!visit.counts_for(1, later));
        assert_eq!(visit.observe(None, later), Some(2));
        assert_eq!(visit.observe(None, later + VISIT_DWELL), None);
    }

    #[test]
    fn the_filter_survives_the_session_file() {
        for filter in [RailFilter::All, RailFilter::Recent, RailFilter::Active] {
            let word = filter.as_persisted();
            assert_eq!(RailFilter::from_session(word.as_deref(), false), filter);
        }
        assert_eq!(RailFilter::from_session(None, true), RailFilter::Active);
        assert_eq!(
            RailFilter::from_session(Some("someday"), true),
            RailFilter::All
        );
    }

    #[test]
    fn a_toggle_goes_to_its_filter_and_back_to_everything() {
        assert_eq!(
            RailFilter::Recent.toggled(RailFilter::Active),
            RailFilter::Active
        );
        assert_eq!(
            RailFilter::Active.toggled(RailFilter::Active),
            RailFilter::All
        );
    }
}
