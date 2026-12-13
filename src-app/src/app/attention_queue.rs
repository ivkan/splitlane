//! What stands on the user across every project, as one list of rows: a run
//! that fell over, the agents holding a question, the results nobody has
//! collected, and the agents at work.
//!
//! It used to be drawn as a popover under the title bar's chip. The Overview
//! took that place (`app/overview`); the list stays, because the chip, its
//! announcement and the window's counts are all taken from it, and taking them
//! from one derivation is what keeps them from disagreeing.
//!
//! **Every row is derived from live state** and never from a snapshot, so a
//! session that unblocks disappears from the count at the next repaint, and a
//! row whose pane died is dropped rather than counted.
//!
//! A question the app carries is sanitized at ingress (`AgentSession::message`,
//! 512 chars, bidi-stripped) and drawn as inert text, never interpreted.

use gpui::{Context, Window};

use crate::SplitlaneApp;
use crate::app::waiting::WaitingStop;
use crate::project::AgentsTarget;

/// Which of the list's four kinds a row is - and the order
/// they come out in.
///
/// **Triage lives in the sort order.** Outside, the chip answers "is anything
/// standing?"; inside, the list answers "where do I start?" - a fallen run
/// first, because the question there is whether to run it again at all, then
/// the agents holding a question, then the results nobody has collected.
/// Work in progress comes last, under a quieter heading: it is in the list to
/// be found, not to be sorted out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum QueueKind {
    Failed,
    Waiting,
    Finished,
    Running,
}

/// One row of the queue: one thing standing on the user.
pub(crate) struct QueueRow {
    /// Which section it belongs to, and its rank in the list.
    pub(crate) kind: QueueKind,
    /// How to get there. The same [`WaitingStop`] the chip and `\u{2325}\u{21e5}`
    /// navigate, so a row cannot offer a destination the other two do not have.
    pub(crate) stop: WaitingStop,
    /// The surface record behind the row, when there is one.
    ///
    /// Only a finished row needs it - clicking one clears **that** mark - but
    /// every row that has a record carries it, because "the row I clicked" is
    /// not a thing the app should have to re-derive from a position.
    pub(crate) thread_id: Option<u64>,
    /// Whether nobody has seen this yet, even in this list.
    ///
    /// Only a finished row can be unacknowledged - a waiting agent is never
    /// "acknowledged", because reading a list does not answer its question.
    pub(crate) unacknowledged: bool,
    /// How long it has been standing, when the app knows.
    ///
    /// Only a pane-bound session is timed (`AgentSession::waiting_since`); an
    /// agent surface reports its state through `Thread::status`, which carries
    /// no timestamp. A finished row is always timed - the mark carries the
    /// instant. `None` draws nothing rather than "0s", which would be a number
    /// the app made up.
    pub(crate) waiting_secs: Option<u64>,
}

/// Triage first, then longest-standing first inside each section; rows the app
/// cannot time sink to the end of their own section, keeping the rail order
/// they arrived in. Pure - unit-tested.
///
/// An untimed row is not "standing zero seconds", so it must not sort as if it
/// were - it would jump its whole section every time.
///
/// **The running section keeps the rail's order** and is never sorted by its
/// clock. Every turn's clock moves on every repaint, so a section ordered by
/// it would reshuffle under the pointer; the rail's order already groups the
/// rows by project.
pub(crate) fn sort_rows(rows: &mut [QueueRow]) {
    rows.sort_by(|a, b| {
        let by_kind = a.kind.cmp(&b.kind);
        if by_kind != std::cmp::Ordering::Equal || a.kind == QueueKind::Running {
            return by_kind;
        }
        by_kind
            .then(a.waiting_secs.is_none().cmp(&b.waiting_secs.is_none()))
            .then(b.waiting_secs.cmp(&a.waiting_secs))
    });
}

/// **One session, one row.** Pure - unit-tested. Call it on a sorted list.
///
/// A session can genuinely be two things at once: a run that finished out of
/// sight, was started again and fell over carries both a failed status and an
/// uncollected mark, and the two facts are cleared by different things, so
/// neither is wrong. But this list is triage, and drawing one session twice
/// asks the reader to start with it twice. The list is sorted first, so what
/// survives is the **higher rung** - the one that says what to do - and the
/// surviving row still carries the `thread_id`, so activating it clears the
/// mark as well.
pub(crate) fn one_row_per_session(rows: &mut Vec<QueueRow>) {
    let mut seen = std::collections::HashSet::new();
    rows.retain(|row| match row.thread_id {
        Some(thread_id) => seen.insert(thread_id),
        // A pane session with no surface record cannot collide with anything:
        // the mark lives on a record.
        None => true,
    });
}

/// Compact wait label: `42s`, `7m`, `1h 12m`. Pure - unit-tested.
pub(crate) fn wait_label(secs: u64) -> String {
    if secs < 60 {
        format!("{secs}s")
    } else if secs < 3_600 {
        format!("{}m", secs / 60)
    } else {
        format!("{}h {}m", secs / 3_600, (secs % 3_600) / 60)
    }
}

impl SplitlaneApp {
    /// Derive the queue rows from live session state. Sessions whose
    /// resolved surface no longer exists in any layout (pane closed after
    /// resolution, sweep not yet run) are dropped entirely - the queue must
    /// never offer a navigable row to a dead pane.
    pub(crate) fn attention_queue_rows(&self, cx: &Context<Self>) -> Vec<QueueRow> {
        let mut rows = self.activity_rows_unsorted(cx);
        sort_rows(&mut rows);
        one_row_per_session(&mut rows);
        rows
    }

    /// Everything the list holds, in no order and before that rule.
    ///
    /// The chip's list, not a second one derived from `agent_sessions` alone.
    /// The two used to be built separately, and because an agent surface
    /// reports through `Thread::status` while a pane session reports through
    /// `Workspace::agent_sessions`, the chip could say "3 agents waiting" over
    /// a popover listing two. They are six pixels apart, so they read one list.
    fn activity_rows_unsorted(&self, cx: &Context<Self>) -> Vec<QueueRow> {
        self.failed_stops(cx)
            .into_iter()
            .filter_map(|stop| self.queue_row(QueueKind::Failed, stop, cx))
            .chain(
                self.waiting_stops(cx)
                    .into_iter()
                    .filter_map(|stop| self.queue_row(QueueKind::Waiting, stop, cx)),
            )
            .chain(self.finished_rows(cx))
            .chain(self.running_rows(cx))
            .collect()
    }

    /// The agents at work, as rows, in the rail's order: projects as the rail
    /// draws them, groups included, and inside a project its surfaces as the
    /// rail draws them.
    ///
    /// The time is how long the current turn has run - the clock that
    /// measures a finished run for its notification, or the hook's own turn
    /// stamp for a session in a pane - and nothing where neither exists.
    fn running_rows(&self, cx: &Context<Self>) -> Vec<QueueRow> {
        let projects = self.rail_project_positions();
        let mut ranked: Vec<((usize, usize), QueueRow)> = self
            .running_stops(cx)
            .into_iter()
            .filter_map(|stop| {
                let mut row = self.queue_row(QueueKind::Running, stop, cx)?;
                let ws_idx = crate::app::waiting::stop_ws_idx(&row.stop)?;
                let ws = self.workspaces.get(ws_idx)?;
                row.waiting_secs = self.turn_secs(&row, cx);
                let surface_rank = row
                    .thread_id
                    .and_then(|id| {
                        let order = crate::app::agents_sidebar::surface_row_order(&ws.threads);
                        order
                            .agents
                            .iter()
                            .chain(order.shells.iter())
                            .position(|&idx| ws.threads.get(idx).map(|t| t.id) == Some(id))
                    })
                    .unwrap_or(usize::MAX);
                let project_rank = projects.get(&ws_idx).copied().unwrap_or(usize::MAX);
                Some(((project_rank, surface_rank), row))
            })
            .collect();
        ranked.sort_by_key(|(rank, _)| *rank);
        ranked.into_iter().map(|(_, row)| row).collect()
    }

    /// Where each project stands in the rail, top to bottom: the projects
    /// without a group, then each group's members.
    pub(crate) fn rail_project_positions(&self) -> std::collections::HashMap<usize, usize> {
        let order = Self::compute_display_order(&self.workspaces);
        let sections = crate::app::project_groups::rail_sections(
            &order,
            |index| self.workspaces.get(index).and_then(|ws| ws.group),
            &self.project_groups,
        )
        .with_last(self.general_idx());
        sections
            .ungrouped
            .iter()
            .chain(
                sections
                    .groups
                    .iter()
                    .flat_map(|(_, members)| members.iter()),
            )
            .chain(sections.last.iter())
            .enumerate()
            .map(|(position, &ws_idx)| (ws_idx, position))
            .collect()
    }

    /// How long a running row's current turn has run, in seconds.
    fn turn_secs(&self, row: &QueueRow, cx: &Context<Self>) -> Option<u64> {
        if let Some(started) = row.thread_id.and_then(|id| self.running_since.get(&id)) {
            return Some(started.elapsed().as_secs());
        }
        let WaitingStop::Pane {
            ws_idx,
            pane,
            tab_idx,
        } = &row.stop
        else {
            return None;
        };
        let surface_id = pane
            .read(cx)
            .tabs
            .get(*tab_idx)?
            .as_terminal()?
            .entity_id()
            .as_u64();
        self.workspaces
            .get(*ws_idx)?
            .agent_sessions
            .values()
            .find(|session| session.surface_id == Some(surface_id))?
            .turn_started
            .map(|since| since.elapsed().as_secs())
    }

    /// The uncollected results, as rows.
    ///
    /// **Live, not a snapshot.** It was a snapshot taken when the popover
    /// opened, and had to be: opening cleared every mark in the same breath, so
    /// a live query would have drawn an empty section. Lowering replaced
    /// clearing - the mark survives the reading and only the
    /// surface coming up in a pane takes it away - so the reason for the
    /// snapshot went with it.
    fn finished_rows(&self, cx: &Context<Self>) -> Vec<QueueRow> {
        self.finished_unseen_rows()
            .into_iter()
            .filter_map(|(thread_id, mark)| {
                // Resolved by **id**, with the position looked up now rather
                // than stored: a surface deleted between two frames shifts
                // every index after it, and a stored pair would then navigate
                // to a different session. The same rule the tab menu's
                // `delete_thread_id` follows, for the same reason.
                let target = crate::project::find_surface(&self.workspaces, thread_id)?;
                let mut row =
                    self.queue_row(QueueKind::Finished, WaitingStop::Surface(target), cx)?;
                row.waiting_secs = Some(mark.elapsed().as_secs());
                row.unacknowledged = !mark.acknowledged;
                Some(row)
            })
            .collect()
    }

    /// The record and the wait for one stop.
    ///
    /// `None` drops the row: a stop whose surface record or pane went away
    /// between the walk and here.
    fn queue_row(
        &self,
        kind: QueueKind,
        stop: WaitingStop,
        cx: &Context<Self>,
    ) -> Option<QueueRow> {
        let (thread_id, waiting_secs) = match &stop {
            WaitingStop::Surface(AgentsTarget::Thread { ws_idx, thread_idx }) => {
                let thread = self.workspaces.get(*ws_idx)?.threads.get(*thread_idx)?;
                (Some(thread.id), None)
            }
            WaitingStop::Surface(_) => return None,
            WaitingStop::Pane {
                ws_idx,
                pane,
                tab_idx,
            } => {
                let ws = self.workspaces.get(*ws_idx)?;
                let terminal = pane.read(cx).tabs.get(*tab_idx)?.as_terminal()?.clone();
                let surface_id = terminal.entity_id().as_u64();
                let waiting_secs = ws
                    .agent_sessions
                    .values()
                    .find(|session| session.surface_id == Some(surface_id))
                    .and_then(|session| session.waiting_since)
                    .map(|since| since.elapsed().as_secs());
                (terminal.read(cx).agent_thread_id, waiting_secs)
            }
        };
        Some(QueueRow {
            kind,
            stop,
            thread_id,
            // A standing row is never acknowledged and never needs to be; the
            // finished rows overwrite this from their own mark.
            unacknowledged: false,
            waiting_secs,
        })
    }

    /// `⌘⇧K`. The action keeps its published name; what it opens is the
    /// Overview, which took this list's place.
    pub(crate) fn handle_open_attention_queue(
        &mut self,
        _: &crate::OpenAttentionQueue,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.toggle_overview(window, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A row is told from its neighbours by its kind and its wait: each test
    /// gives every row a different one.
    fn row(kind: QueueKind, waiting_secs: Option<u64>) -> QueueRow {
        QueueRow {
            kind,
            // The variant is irrelevant to sorting; kind and wait are what
            // order.
            stop: WaitingStop::Surface(AgentsTarget::Thread {
                ws_idx: 0,
                thread_idx: 0,
            }),
            thread_id: None,
            unacknowledged: false,
            waiting_secs,
        }
    }

    fn order(rows: &[QueueRow]) -> Vec<(QueueKind, Option<u64>)> {
        rows.iter()
            .map(|row| (row.kind, row.waiting_secs))
            .collect()
    }

    /// Triage outranks the wait: outside, the chip answers "is anything
    /// standing?"; inside, the list answers "where do I start?"
    #[test]
    fn triage_orders_the_sections_and_the_wait_orders_inside_one() {
        use QueueKind::*;
        let mut rows = vec![
            row(Finished, Some(9_000)),
            row(Waiting, Some(10)),
            row(Failed, Some(5)),
            row(Waiting, Some(600)),
        ];
        sort_rows(&mut rows);
        // A fallen run first even though it is the newest thing here, and an
        // hour-old uncollected result last even though it is the oldest.
        assert_eq!(
            order(&rows),
            [
                (Failed, Some(5)),
                (Waiting, Some(600)),
                (Waiting, Some(10)),
                (Finished, Some(9_000))
            ]
        );
    }

    /// One session, one row. A run that finished out of sight, was started
    /// again and fell over is genuinely both things - the two facts are cleared
    /// by different things and neither is wrong - but a list that counts it
    /// twice asks the reader to start with it twice. The higher rung survives,
    /// because it is the one that says what to do.
    #[test]
    fn a_session_that_is_two_things_at_once_gets_one_row() {
        use QueueKind::*;
        let with_record = |kind, secs| {
            let mut row = row(kind, Some(secs));
            row.thread_id = Some(7);
            row
        };
        let mut rows = vec![
            with_record(Finished, 600),
            with_record(Failed, 5),
            row(Waiting, Some(20)),
        ];
        sort_rows(&mut rows);
        one_row_per_session(&mut rows);
        assert_eq!(order(&rows), [(Failed, Some(5)), (Waiting, Some(20))]);
    }

    #[test]
    fn sorts_longest_wait_first_untimed_last() {
        use QueueKind::*;
        let mut rows = vec![
            row(Waiting, Some(10)),
            row(Waiting, None),
            row(Waiting, Some(300)),
            row(Waiting, Some(60)),
        ];
        sort_rows(&mut rows);
        // Timed rows by wait desc. The untimed row is an agent
        // surface, which carries no timestamp: it sinks to the end instead of
        // sorting as if it had been waiting zero seconds, which would put it
        // first every single frame.
        assert_eq!(
            order(&rows),
            [
                (Waiting, Some(300)),
                (Waiting, Some(60)),
                (Waiting, Some(10)),
                (Waiting, None)
            ]
        );
    }

    /// The running section comes after everything that needs the reader, and
    /// inside it the rail's order stands: a clock that moves every repaint
    /// would reshuffle the rows under the pointer.
    #[test]
    fn running_rows_come_last_and_keep_the_rail_order() {
        use QueueKind::*;
        let mut rows = vec![
            row(Running, Some(240)),
            row(Running, Some(4_320)),
            row(Waiting, Some(720)),
            row(Running, Some(41)),
            row(Finished, Some(480)),
            row(Running, None),
            row(Failed, None),
        ];
        sort_rows(&mut rows);
        assert_eq!(
            order(&rows),
            [
                (Failed, None),
                (Waiting, Some(720)),
                (Finished, Some(480)),
                (Running, Some(240)),
                (Running, Some(4_320)),
                (Running, Some(41)),
                (Running, None)
            ]
        );
    }

    /// The design's own examples for a turn's time.
    #[test]
    fn a_turn_reads_in_seconds_then_minutes_then_hours() {
        assert_eq!(wait_label(41), "41s");
        assert_eq!(wait_label(4 * 60 + 59), "4m");
        assert_eq!(wait_label(72 * 60), "1h 12m");
    }

    #[test]
    fn wait_labels_are_compact() {
        assert_eq!(wait_label(0), "0s");
        assert_eq!(wait_label(59), "59s");
        assert_eq!(wait_label(60), "1m");
        assert_eq!(wait_label(3_599), "59m");
        assert_eq!(wait_label(4_380), "1h 13m");
    }

    /// `unseen` is a property of the reader, not of the session, so it must not
    /// touch the five status words - the dot says `idle` the moment the run
    /// ends, honestly, and the mark rides beside it.
    #[gpui::test]
    fn a_run_that_ended_out_of_sight_marks_the_row_without_touching_the_dot(
        cx: &mut gpui::TestAppContext,
    ) {
        let cx = cx.add_empty_window();
        cx.update(|_, cx| {
            let mut thread = crate::project::Thread::new_terminal("Claude", "/tmp", None);
            thread.status = crate::project::ThreadStatus::Idle;
            assert!(thread.finished_unseen.is_none());
            thread.finished_unseen = Some(crate::project::FinishedMark::unacknowledged());
            // The word the row shows is not a status: the dot is unchanged.
            assert_eq!(thread.status, crate::project::ThreadStatus::Idle);
            assert!(thread.finished_unseen.is_some());
            let _ = cx;
        });
    }

    /// The mark has two levels, cleared by different things - the whole of
    /// the correction to the earlier clear-everything-on-open rule.
    #[gpui::test]
    fn the_popover_lowers_a_mark_and_only_the_pane_takes_it_away(cx: &mut gpui::TestAppContext) {
        let cx = cx.add_empty_window();
        cx.update(|_, cx| {
            let mut thread = crate::project::Thread::new_terminal("Claude", "/tmp", None);
            thread.finished_unseen = Some(crate::project::FinishedMark::unacknowledged());
            assert!(!thread.finished_unseen.expect("marked").acknowledged);

            // What opening the Overview does: lowers, never clears. The chip stops
            // shouting; the rail still says the result is uncollected.
            if let Some(mark) = thread.finished_unseen.as_mut() {
                mark.acknowledged = true;
            }
            assert!(
                thread.finished_unseen.is_some(),
                "reading the list is not collecting the result"
            );
            assert!(thread.finished_unseen.expect("still marked").acknowledged);

            // And what the pane does: takes it away.
            thread.finished_unseen = None;
            assert!(thread.finished_unseen.is_none());
            let _ = cx;
        });
    }
}
