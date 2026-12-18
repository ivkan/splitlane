//! What the Overview's queue holds, and in what order. Pure - unit-tested.
//!
//! The queue answers one question top to bottom: what do I need to do next?
//!
//! - **Needs you**: sessions waiting for an answer and sessions that failed,
//!   the oldest first, because the oldest has cost the most.
//! - **Finished**: a turn ended and nobody has looked. Newest first.
//! - **Working**: in the rail's order, never by a clock. Every turn's clock
//!   moves on every frame, and a section ordered by it would reshuffle under
//!   the pointer.
//! - **Idle**: folded behind a count. A session idle for more than a day
//!   leaves the queue; it is still in its project and in history.
//!
//! A session another session opened belongs to that work. Its opener's row
//! carries the group in Working, with a summary of every member's state, so
//! five sessions doing one job read as one row. What needs a person - a
//! waiting or failed member, or the opener itself waiting - still comes out
//! into Needs you on its own row, saying who opened it.
//!
//! The selected row does not move when its state changes. A person who
//! answered a question and is typing a follow-up must not have the row slide
//! into another section under them. It stays where it was until another row
//! is selected; the counts follow the real state at once.

use std::collections::{HashMap, HashSet};

/// An idle session leaves the queue after this long.
pub(crate) const IDLE_LIMIT_SECS: u64 = 24 * 60 * 60;

/// How long a session whose turn ended stays in Finished once its result
/// has been read: counted from the later of the turn's end and its last
/// time on screen in a column, so the session you are working with stays
/// while you work with it. Read, it used to drop into Idle at once, among
/// sessions untouched for hours, and had to be looked for there.
pub(crate) const RECENT_SECS: u64 = 30 * 60;

/// Finished: its result is unread, or its turn ended recently. Never while
/// it is at work or asks for a person: those have sections of their own.
fn in_finished(fact: &SessionFact) -> bool {
    if fact.state.needs_a_person() || fact.at_work() {
        return false;
    }
    fact.unread_secs.is_some() || recently_ended(fact)
}

/// Its turn ended, and since then or since it was last in a column no more
/// than [`RECENT_SECS`] have passed.
fn recently_ended(fact: &SessionFact) -> bool {
    let Some(ended) = fact.ended_secs else {
        return false;
    };
    let quiet = fact.shown_secs.map_or(ended, |shown| shown.min(ended));
    quiet <= RECENT_SECS
}

/// How recent a finished session is, for its order: the latest of its
/// turn's end, its unread mark and its last time in a column.
fn finished_recency(fact: &SessionFact) -> Option<u64> {
    [fact.unread_secs, fact.ended_secs, fact.shown_secs]
        .into_iter()
        .flatten()
        .min()
}

/// Which session a fact is about. A surface record survives a restart and is
/// keyed by its id; a pane session the rail keeps no record for is keyed by
/// its terminal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum SessionKey {
    Surface(u64),
    Pane(u64),
}

/// A session's state, as the queue needs it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FactState {
    Starting,
    Running,
    Waiting,
    Failed,
    Idle,
}

impl FactState {
    fn needs_a_person(self) -> bool {
        matches!(self, Self::Waiting | Self::Failed)
    }

    fn at_work(self) -> bool {
        matches!(self, Self::Starting | Self::Running)
    }
}

/// An agent, or a shell. A shell has no turn: it is at work while it runs a
/// command, and idle otherwise.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SessionKind {
    Agent,
    Shell {
        /// What it runs, which its row says: `pnpm dev`.
        command: Option<String>,
    },
}

/// The session that opened this one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Opener {
    /// The opener's surface id.
    pub(crate) id: u64,
    /// Its name as it last was, kept for when it has been closed.
    pub(crate) name: String,
}

/// Everything the queue needs to know about one session.
#[derive(Debug, Clone)]
pub(crate) struct SessionFact {
    pub(crate) key: SessionKey,
    /// The project it belongs to.
    pub(crate) ws_idx: usize,
    /// Its position among its project's rows in the rail.
    pub(crate) rail_rank: usize,
    pub(crate) name: String,
    pub(crate) kind: SessionKind,
    /// For a shell, the caller passes `Running` while a command runs.
    pub(crate) state: FactState,
    /// How long it has been in `state`, when that is known.
    pub(crate) state_secs: Option<u64>,
    /// How long ago its run ended, while nobody has looked since.
    pub(crate) unread_secs: Option<u64>,
    pub(crate) opened_by: Option<Opener>,
    /// The row's text, verbatim: a question, the last line of a failed run.
    pub(crate) text: Option<String>,
    /// Commands an idle agent left running in the background. The agent
    /// wakes when each one ends, so the session is not at rest.
    pub(crate) background_shells: u32,
    /// How long ago it was last on screen in a column, when it has been.
    pub(crate) shown_secs: Option<u64>,
    /// How long ago its last turn ended, seen or not, while it has not been
    /// put away with its row's `×`.
    pub(crate) ended_secs: Option<u64>,
}

impl SessionFact {
    /// At work, or idle with a background command that will wake it. The
    /// state stays idle - the dot says what the agent is doing - but the row
    /// belongs in Working: nothing is asked of anyone, and the session is not
    /// done. As an idle row it fell out of the queue after a day while its
    /// command was still running.
    fn at_work(&self) -> bool {
        self.state.at_work() || (self.state == FactState::Idle && self.background_shells > 0)
    }
}

/// A project as the queue needs it.
#[derive(Debug, Clone)]
pub(crate) struct ProjectFact {
    pub(crate) ws_idx: usize,
    /// Its position in the rail, top to bottom.
    pub(crate) rail_rank: usize,
    pub(crate) group: Option<GroupFact>,
}

/// A project group as the queue needs it.
#[derive(Debug, Clone)]
pub(crate) struct GroupFact {
    pub(crate) name: String,
    /// `Keep names private`.
    pub(crate) private: bool,
}

/// Which sessions the queue shows.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum OverviewFilter {
    #[default]
    All,
    Project(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Section {
    NeedsYou,
    Finished,
    Working,
    Idle,
}

/// Where the selected row stood when it was selected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct HeldPlace {
    pub(crate) key: SessionKey,
    pub(crate) section: Section,
    pub(crate) index: usize,
}

/// What a row may call its session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum RowName {
    Shown(String),
    /// The session is in a group with `Keep names private` and is not the
    /// selected one: the row names the group and nothing else.
    Private {
        group: String,
    },
}

/// One row of the queue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Row {
    pub(crate) key: SessionKey,
    pub(crate) ws_idx: usize,
    pub(crate) name: RowName,
    /// The real state, for the dot. A held row can stand in a section its
    /// state no longer belongs to.
    pub(crate) state: FactState,
    pub(crate) shell: bool,
    /// Background commands beside an idle agent, which its row counts.
    pub(crate) background_shells: u32,
    pub(crate) unread: bool,
    pub(crate) text: Option<String>,
    /// Seconds the row's time label measures: in the state for most rows,
    /// since the run ended for a finished one.
    pub(crate) secs: Option<u64>,
    /// The opener's name, for a row that is out on its own in Needs you or
    /// Finished.
    pub(crate) opened_by: Option<String>,
    /// The row is a session that opened others.
    pub(crate) coordinator: bool,
}

/// A member's place in the bracket drawn under its opener.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Bracket {
    Top,
    Mid,
    Last,
}

/// A session that opened others, with them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CoordinatorGroup {
    pub(crate) lead: Row,
    pub(crate) members: Vec<(Bracket, Row)>,
    pub(crate) summary: GroupSummary,
}

/// The counts on a group's row: `5 sessions · 3 working · 1 waiting · 1 done`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct GroupSummary {
    /// The sessions the lead opened, not counting the lead.
    pub(crate) sessions: usize,
    pub(crate) working: usize,
    pub(crate) waiting: usize,
    pub(crate) failed: usize,
    pub(crate) done: usize,
}

impl GroupSummary {
    pub(crate) fn label(&self) -> String {
        let mut parts = vec![format!(
            "{} {}",
            self.sessions,
            if self.sessions == 1 {
                "session"
            } else {
                "sessions"
            }
        )];
        for (count, word) in [
            (self.working, "working"),
            (self.waiting, "waiting"),
            (self.failed, "failed"),
            (self.done, "done"),
        ] {
            if count > 0 {
                parts.push(format!("{count} {word}"));
            }
        }
        parts.join(" \u{b7} ")
    }
}

/// A row of Working or Idle: one session, or a group.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Entry {
    Row(Row),
    Group(CoordinatorGroup),
}

impl Entry {
    pub(crate) fn key(&self) -> SessionKey {
        match self {
            Self::Row(row) => row.key,
            Self::Group(group) => group.lead.key,
        }
    }
}

/// How many sessions each section holds by their real state, before a held
/// row is put back where it was.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct SectionCounts {
    pub(crate) needs_you: usize,
    pub(crate) finished: usize,
    pub(crate) working: usize,
    pub(crate) idle: usize,
}

/// The queue, ready to draw.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct OverviewQueue {
    pub(crate) needs_you: Vec<Row>,
    pub(crate) finished: Vec<Row>,
    pub(crate) working: Vec<Entry>,
    pub(crate) idle: Vec<Entry>,
    /// Counts within the filter.
    pub(crate) counts: SectionCounts,
    /// Sessions that need a person across every project, whatever the
    /// filter: the number in the window's title bar.
    pub(crate) needs_you_total: usize,
}

/// Build the queue.
pub(crate) fn overview_queue(
    facts: &[SessionFact],
    projects: &[ProjectFact],
    filter: OverviewFilter,
    selected: Option<SessionKey>,
    held: Option<HeldPlace>,
) -> OverviewQueue {
    let project_of: HashMap<usize, &ProjectFact> = projects.iter().map(|p| (p.ws_idx, p)).collect();
    let needs_you_total = facts.iter().filter(|f| f.state.needs_a_person()).count();

    let shown: Vec<&SessionFact> = facts
        .iter()
        .filter(|fact| passes(filter, fact.ws_idx))
        .collect();

    // Who leads a group. Like the rail, one level only: a session that was
    // itself opened by a session shown here keeps a row of its own rather
    // than gathering others under a row that is itself folded away.
    let present: HashSet<u64> = shown.iter().filter_map(|f| surface_id(f.key)).collect();
    let opener_in_view = |fact: &SessionFact| {
        fact.opened_by
            .as_ref()
            .map(|by| by.id)
            .filter(|id| Some(*id) != surface_id(fact.key) && present.contains(id))
    };
    let alone: HashSet<u64> = shown
        .iter()
        .filter(|fact| opener_in_view(fact).is_none())
        .filter_map(|fact| surface_id(fact.key))
        .collect();
    let lead_of = |fact: &SessionFact| opener_in_view(fact).filter(|id| alone.contains(id));
    let mut members_of: HashMap<u64, Vec<&SessionFact>> = HashMap::new();
    for fact in &shown {
        if let Some(lead) = lead_of(fact) {
            members_of.entry(lead).or_default().push(fact);
        }
    }
    // The rail puts them under their opener in the order they were opened.
    for members in members_of.values_mut() {
        members.sort_by_key(|member| member.rail_rank);
    }

    let row_of = |fact: &SessionFact, section: Section| {
        let group = project_of
            .get(&fact.ws_idx)
            .and_then(|p| p.group.as_ref())
            .filter(|g| g.private);
        let private = group.is_some() && selected != Some(fact.key);
        let secs = if section == Section::Finished {
            fact.unread_secs.or(fact.ended_secs)
        } else {
            fact.state_secs
        };
        Row {
            key: fact.key,
            ws_idx: fact.ws_idx,
            name: match group.filter(|_| private) {
                Some(group) => RowName::Private {
                    group: group.name.clone(),
                },
                None => RowName::Shown(fact.name.clone()),
            },
            state: fact.state,
            shell: matches!(fact.kind, SessionKind::Shell { .. }),
            background_shells: if fact.state == FactState::Idle {
                fact.background_shells
            } else {
                0
            },
            unread: fact.unread_secs.is_some(),
            text: if private {
                None
            } else {
                match &fact.kind {
                    SessionKind::Shell { command } => fact.text.clone().or(command.clone()),
                    SessionKind::Agent => fact.text.clone(),
                }
            },
            secs,
            opened_by: None,
            coordinator: surface_id(fact.key).is_some_and(|id| members_of.contains_key(&id)),
        }
    };
    let rail_order = |fact: &SessionFact| {
        (
            project_of
                .get(&fact.ws_idx)
                .map_or(usize::MAX, |p| p.rail_rank),
            fact.rail_rank,
        )
    };

    let mut counts = SectionCounts::default();
    let mut needs: Vec<(&SessionFact, Row)> = Vec::new();
    let mut finished: Vec<(&SessionFact, Row)> = Vec::new();
    let mut working: Vec<(&SessionFact, Entry)> = Vec::new();
    let mut idle: Vec<(&SessionFact, Entry)> = Vec::new();

    for fact in &shown {
        let led = surface_id(fact.key).and_then(|id| members_of.get(&id));
        let in_group = lead_of(fact).is_some();
        let out_on_its_own = |row: Row| {
            let mut row = row;
            // A row that may not name its own session may not name its
            // opener either: they are in the same project.
            let named = matches!(row.name, RowName::Shown(_));
            if named && (in_group || (fact.opened_by.is_some() && led.is_none())) {
                row.opened_by = fact.opened_by.as_ref().map(|by| by.name.clone());
            }
            row
        };

        // Needs you and Finished take any session, a member or a lead too.
        if fact.state.needs_a_person() {
            counts.needs_you += 1;
            needs.push((fact, out_on_its_own(row_of(fact, Section::NeedsYou))));
        } else if in_finished(fact) {
            // A session that started another turn is at work, whatever
            // nobody has read yet; its result comes back when it ends.
            counts.finished += 1;
            finished.push((fact, out_on_its_own(row_of(fact, Section::Finished))));
        }

        if in_group {
            // Drawn in its lead's group, and counted there.
            continue;
        }

        if let Some(members) = led {
            let group = group_of(fact, members, &row_of);
            let any_at_work = fact.at_work() || members.iter().any(|member| member.at_work());
            if any_at_work {
                counts.working += 1;
                working.push((fact, Entry::Group(group)));
            } else if fresh(fact) || members.iter().any(|member| fresh(member)) {
                counts.idle += 1;
                idle.push((fact, Entry::Group(group)));
            }
            continue;
        }

        if fact.state.needs_a_person() || in_finished(fact) {
            continue;
        }
        if fact.at_work() {
            counts.working += 1;
            working.push((fact, Entry::Row(row_of(fact, Section::Working))));
        } else if fresh(fact) {
            counts.idle += 1;
            idle.push((fact, Entry::Row(row_of(fact, Section::Idle))));
        }
    }

    // Oldest wait first; a wait nothing timed goes last rather than
    // pretending to be the newest.
    needs.sort_by(|(a, _), (b, _)| {
        a.state_secs
            .is_none()
            .cmp(&b.state_secs.is_none())
            .then(b.state_secs.cmp(&a.state_secs))
            .then(rail_order(a).cmp(&rail_order(b)))
    });
    finished.sort_by(|(a, _), (b, _)| {
        finished_recency(a)
            .cmp(&finished_recency(b))
            .then(rail_order(a).cmp(&rail_order(b)))
    });
    working.sort_by_key(|(fact, _)| rail_order(fact));
    idle.sort_by(|(a, _), (b, _)| {
        quiet_for(a)
            .cmp(&quiet_for(b))
            .then(rail_order(a).cmp(&rail_order(b)))
    });

    let mut queue = OverviewQueue {
        needs_you: needs.into_iter().map(|(_, row)| row).collect(),
        finished: finished.into_iter().map(|(_, row)| row).collect(),
        working: working.into_iter().map(|(_, entry)| entry).collect(),
        idle: idle.into_iter().map(|(_, entry)| entry).collect(),
        counts,
        needs_you_total,
    };
    if let Some(held) = held.filter(|held| Some(held.key) == selected) {
        hold_in_place(&mut queue, held);
    }
    queue
}

fn surface_id(key: SessionKey) -> Option<u64> {
    match key {
        SessionKey::Surface(id) => Some(id),
        SessionKey::Pane(_) => None,
    }
}

fn passes(filter: OverviewFilter, ws_idx: usize) -> bool {
    match filter {
        OverviewFilter::All => true,
        OverviewFilter::Project(wanted) => ws_idx == wanted,
    }
}

/// Untouched for less than a day - no turn ended and not shown in a column
/// - or for a time nobody measured.
fn fresh(fact: &SessionFact) -> bool {
    quiet_for(fact).is_none_or(|secs| secs < IDLE_LIMIT_SECS)
}

fn group_of(
    lead: &SessionFact,
    members: &[&SessionFact],
    row_of: &impl Fn(&SessionFact, Section) -> Row,
) -> CoordinatorGroup {
    let mut summary = GroupSummary {
        sessions: members.len(),
        ..GroupSummary::default()
    };
    for member in members {
        match member.state {
            FactState::Waiting => summary.waiting += 1,
            FactState::Failed => summary.failed += 1,
            _ if member.at_work() => summary.working += 1,
            _ => summary.done += 1,
        }
    }
    let last = members.len().saturating_sub(1);
    CoordinatorGroup {
        lead: row_of(lead, Section::Working),
        members: members
            .iter()
            .enumerate()
            .map(|(at, member)| {
                // A lone member closes the bracket: nothing follows it.
                let bracket = match at {
                    at if at == last => Bracket::Last,
                    0 => Bracket::Top,
                    _ => Bracket::Mid,
                };
                (bracket, row_of(member, Section::Working))
            })
            .collect(),
        summary,
    }
}

/// Put the selected row back where it stood when it was selected, if its
/// state has since moved it. A session that left the queue - closed, or
/// filtered out - is not brought back, and neither is one now folded into a
/// group.
///
/// A coordinator can stand in two places at once - its own row in Needs you,
/// its group in Working - so the held section is searched first: what is
/// held is the place that was selected, not the first place the key turns
/// up. And a group is never taken apart to hold its lead: the lead's row is
/// copied, the group stays where it is.
/// How long an idle session has gone untouched, for Idle's order: since its
/// last turn ended or since it was last in a column, whichever is later. A
/// session you looked at without sending anything was in use too. `None` -
/// gone idle at a moment nobody observed - reads as just now, and sorts
/// first, as it did when only the turn was counted.
pub(crate) fn quiet_for(fact: &SessionFact) -> Option<u64> {
    match (fact.state_secs, fact.shown_secs) {
        (None, _) => None,
        (Some(idle), Some(shown)) => Some(idle.min(shown)),
        (Some(idle), None) => Some(idle),
    }
}

/// Whether a selected row is still held where it was selected.
///
/// The hold is there so a row does not leave from under the hand that is
/// on the queue: the pointer on its rows, or the arrows walking it. Either
/// one gone, nothing can slide under it, and a row kept where it was
/// selected only misplaces the session: the one you are typing into stood
/// in Idle where you had picked it, under sessions untouched for hours, and
/// a hold kept after the pointer left came back with the pointer and put a
/// session you had been working in back in Finished. So once neither holds
/// it, the hold is dropped for good and the row stands with its state.
pub(crate) fn hold_still_needed(pointer_on_a_row: bool, walking_the_queue: bool) -> bool {
    pointer_on_a_row || walking_the_queue
}

/// The place a selected row is held in, while that place can be seen.
///
/// A row is held where it was selected so that it does not jump under the
/// pointer. Held in a folded `Idle · N` it is not on screen at all: a session
/// selected while idle, then put to work - the one you are typing into - left
/// the queue while it ran. Let go, it stands with its state.
pub(crate) fn shown_hold(held: Option<HeldPlace>, idle_open: bool) -> Option<HeldPlace> {
    held.filter(|held| idle_open || held.section != Section::Idle)
}

fn hold_in_place(queue: &mut OverviewQueue, held: HeldPlace) {
    // Folded into a group since it was selected: its place in Working or
    // Idle is the bracket now, and a row beside the group would draw it twice.
    let in_a_group = queue.working.iter().chain(queue.idle.iter()).any(|entry| {
        matches!(entry, Entry::Group(group) if group.members.iter().any(|(_, m)| m.key == held.key))
    });
    if in_a_group && matches!(held.section, Section::Working | Section::Idle) {
        return;
    }
    // Working and Idle say what a session is doing. Held, a row keeps its
    // place inside its section, so it does not slide under the pointer as
    // the order changes; it is not kept in a section its state has left. A
    // session selected while idle and then put to work - the one you are
    // typing into - stayed in Idle, at the bottom, looking idle.
    if matches!(held.section, Section::Working | Section::Idle)
        && position_in(queue, held.section, held.key).is_none()
    {
        return;
    }
    if let Some(at) = position_in(queue, held.section, held.key) {
        let len = section_len(queue, held.section);
        if at == held.index.min(len - 1) {
            return;
        }
    }
    let order = [
        held.section,
        Section::NeedsYou,
        Section::Finished,
        Section::Working,
        Section::Idle,
    ];
    let Some((from, at)) = order
        .into_iter()
        .find_map(|section| Some((section, position_in(queue, section, held.key)?)))
    else {
        return;
    };
    // A lead held in Needs you or Finished comes back as its own row there
    // and leaves its group where it is: those two take any session, a lead
    // too, beside its group. Working and Idle say where a session stands,
    // and a session stands in one: held in the other of the two, the group
    // moves with its lead rather than leave a copy of it behind.
    let copies_lead = matches!(held.section, Section::NeedsYou | Section::Finished);
    let taken = match from {
        Section::NeedsYou => Entry::Row(queue.needs_you.remove(at)),
        Section::Finished => Entry::Row(queue.finished.remove(at)),
        Section::Working => match &queue.working[at] {
            Entry::Group(group) if copies_lead => Entry::Row(group.lead.clone()),
            _ => queue.working.remove(at),
        },
        Section::Idle => match &queue.idle[at] {
            Entry::Group(group) if copies_lead => Entry::Row(group.lead.clone()),
            _ => queue.idle.remove(at),
        },
    };
    match held.section {
        Section::NeedsYou | Section::Finished => {
            let row = match taken {
                Entry::Row(row) => row,
                Entry::Group(group) => group.lead,
            };
            let list = if held.section == Section::NeedsYou {
                &mut queue.needs_you
            } else {
                &mut queue.finished
            };
            list.insert(held.index.min(list.len()), row);
        }
        Section::Working | Section::Idle => {
            let list = if held.section == Section::Working {
                &mut queue.working
            } else {
                &mut queue.idle
            };
            list.insert(held.index.min(list.len()), taken);
        }
    }
}

fn position_in(queue: &OverviewQueue, section: Section, key: SessionKey) -> Option<usize> {
    match section {
        Section::NeedsYou => queue.needs_you.iter().position(|r| r.key == key),
        Section::Finished => queue.finished.iter().position(|r| r.key == key),
        Section::Working => queue.working.iter().position(|e| e.key() == key),
        Section::Idle => queue.idle.iter().position(|e| e.key() == key),
    }
}

fn section_len(queue: &OverviewQueue, section: Section) -> usize {
    match section {
        Section::NeedsYou => queue.needs_you.len(),
        Section::Finished => queue.finished.len(),
        Section::Working => queue.working.len(),
        Section::Idle => queue.idle.len(),
    }
}

/// One row a person can select, in the order the queue draws them, with the
/// place it stands in - what [`HeldPlace`] records when it is selected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Stop {
    pub(crate) key: SessionKey,
    pub(crate) section: Section,
    pub(crate) index: usize,
}

/// The rows ↑ and ↓ walk, top to bottom: Needs you, Finished, Working with
/// the members of each open group under its lead, and Idle while it is open.
pub(crate) fn stops(
    queue: &OverviewQueue,
    idle_open: bool,
    open_groups: &HashSet<u64>,
) -> Vec<Stop> {
    let mut out = Vec::new();
    let rows = |out: &mut Vec<Stop>, section: Section, rows: &[Row]| {
        for (index, row) in rows.iter().enumerate() {
            out.push(Stop {
                key: row.key,
                section,
                index,
            });
        }
    };
    let entries = |out: &mut Vec<Stop>, section: Section, entries: &[Entry]| {
        for (index, entry) in entries.iter().enumerate() {
            out.push(Stop {
                key: entry.key(),
                section,
                index,
            });
            if let Entry::Group(group) = entry
                && surface_id(group.lead.key).is_some_and(|id| open_groups.contains(&id))
            {
                for (_, member) in &group.members {
                    out.push(Stop {
                        key: member.key,
                        section,
                        index,
                    });
                }
            }
        }
    };
    rows(&mut out, Section::NeedsYou, &queue.needs_you);
    rows(&mut out, Section::Finished, &queue.finished);
    entries(&mut out, Section::Working, &queue.working);
    if idle_open {
        entries(&mut out, Section::Idle, &queue.idle);
    }
    out
}

/// The time on a row: `waiting 6 min`, `failed 11 min`, `4 min ago`,
/// `12 min`. Nothing when nothing measured it, rather than a number the app
/// made up.
pub(crate) fn time_label(section: Section, state: FactState, secs: Option<u64>) -> Option<String> {
    let span = span_label(secs?);
    Some(match (section, state) {
        (_, FactState::Waiting) => format!("waiting {span}"),
        (_, FactState::Failed) => format!("failed {span}"),
        (Section::Finished, _) => format!("{span} ago"),
        (_, FactState::Idle) => "idle".to_string(),
        _ => span,
    })
}

/// `< 1 min`, `6 min`, `1 h 12 min`, `2 d`.
pub(crate) fn span_label(secs: u64) -> String {
    match secs {
        0..60 => "< 1 min".to_string(),
        60..3_600 => format!("{} min", secs / 60),
        3_600..86_400 => {
            let minutes = (secs % 3_600) / 60;
            if minutes == 0 {
                format!("{} h", secs / 3_600)
            } else {
                format!("{} h {minutes} min", secs / 3_600)
            }
        }
        _ => format!("{} d", secs / 86_400),
    }
}

#[cfg(test)]
mod tests {

    #[test]
    fn a_row_held_in_a_folded_idle_is_let_go() {
        let held = HeldPlace {
            key: SessionKey::Surface(1),
            section: Section::Idle,
            index: 0,
        };
        assert_eq!(shown_hold(Some(held), false), None);
        assert_eq!(shown_hold(Some(held), true), Some(held));
        let working = HeldPlace {
            section: Section::Working,
            ..held
        };
        assert_eq!(shown_hold(Some(working), false), Some(working));
    }

    use super::*;

    const MIN: u64 = 60;

    fn fact(id: u64, ws_idx: usize, state: FactState, secs: u64) -> SessionFact {
        SessionFact {
            background_shells: 0,
            key: SessionKey::Surface(id),
            ws_idx,
            rail_rank: id as usize,
            name: format!("s{id}"),
            kind: SessionKind::Agent,
            state,
            state_secs: Some(secs),
            unread_secs: None,
            opened_by: None,
            text: None,
            shown_secs: None,
            ended_secs: None,
        }
    }

    fn opened_by(mut fact: SessionFact, opener: u64) -> SessionFact {
        fact.opened_by = Some(Opener {
            id: opener,
            name: format!("s{opener}"),
        });
        fact
    }

    fn unread(mut fact: SessionFact, secs: u64) -> SessionFact {
        fact.unread_secs = Some(secs);
        fact
    }

    fn projects() -> Vec<ProjectFact> {
        vec![
            ProjectFact {
                ws_idx: 0,
                rail_rank: 0,
                group: Some(GroupFact {
                    name: "Work".into(),
                    private: false,
                }),
            },
            ProjectFact {
                ws_idx: 1,
                rail_rank: 1,
                group: Some(GroupFact {
                    name: "Personal".into(),
                    private: true,
                }),
            },
            ProjectFact {
                ws_idx: 2,
                rail_rank: 2,
                group: None,
            },
        ]
    }

    fn build(facts: &[SessionFact]) -> OverviewQueue {
        overview_queue(facts, &projects(), OverviewFilter::All, None, None)
    }

    fn keys(rows: &[Row]) -> Vec<u64> {
        rows.iter().filter_map(|row| surface_id(row.key)).collect()
    }

    fn entry_keys(entries: &[Entry]) -> Vec<u64> {
        entries.iter().filter_map(|e| surface_id(e.key())).collect()
    }

    /// The prototype's main frame: a failed run and three waits in Needs
    /// you, oldest first, whatever their kind; then the unread results,
    /// newest first; then the work in the rail's order.
    #[test]
    fn sections_and_their_order() {
        let facts = [
            fact(1, 0, FactState::Failed, 11 * MIN),
            fact(2, 0, FactState::Waiting, 6 * MIN),
            fact(3, 2, FactState::Waiting, 2 * MIN),
            fact(4, 2, FactState::Waiting, 14 * MIN),
            unread(fact(5, 0, FactState::Idle, 4 * MIN), 4 * MIN),
            unread(fact(6, 2, FactState::Idle, 12 * MIN), 12 * MIN),
            fact(9, 2, FactState::Running, 3 * MIN),
            fact(8, 0, FactState::Running, 40 * MIN),
            fact(10, 0, FactState::Idle, 2 * 60 * MIN),
        ];
        let queue = build(&facts);
        assert_eq!(keys(&queue.needs_you), [4, 1, 2, 3]);
        assert_eq!(keys(&queue.finished), [5, 6]);
        assert_eq!(entry_keys(&queue.working), [8, 9], "rail order, not age");
        assert_eq!(entry_keys(&queue.idle), [10]);
        assert_eq!(
            queue.counts,
            SectionCounts {
                needs_you: 4,
                finished: 2,
                working: 2,
                idle: 1
            }
        );
        assert_eq!(queue.needs_you_total, 4);
    }

    /// An untimed wait is not the newest one; it goes after the timed ones.
    #[test]
    fn an_untimed_wait_goes_last() {
        let mut untimed = fact(1, 0, FactState::Waiting, 0);
        untimed.state_secs = None;
        let queue = build(&[untimed, fact(2, 0, FactState::Waiting, MIN)]);
        assert_eq!(keys(&queue.needs_you), [2, 1]);
    }

    /// A failure outranks an unread mark: the session is one row, in Needs
    /// you.
    #[test]
    fn a_failed_run_with_an_unread_mark_is_one_row() {
        let queue = build(&[unread(fact(1, 0, FactState::Failed, MIN), MIN)]);
        assert_eq!(keys(&queue.needs_you), [1]);
        assert!(queue.finished.is_empty());
    }

    /// A day idle and the session leaves the queue; an unread result does
    /// not, however old.
    #[test]
    fn idle_for_a_day_leaves_the_queue() {
        let day = IDLE_LIMIT_SECS;
        let queue = build(&[
            fact(1, 0, FactState::Idle, day - 1),
            fact(2, 0, FactState::Idle, day),
            unread(fact(3, 0, FactState::Idle, 3 * day), 3 * day),
        ]);
        assert_eq!(entry_keys(&queue.idle), [1]);
        assert_eq!(keys(&queue.finished), [3]);
    }

    /// A shell is at work while it runs a command, and idle otherwise.
    #[test]
    fn a_shell_works_while_its_command_runs() {
        let mut dev = fact(1, 0, FactState::Running, 42 * MIN);
        dev.kind = SessionKind::Shell {
            command: Some("pnpm dev".into()),
        };
        let mut bare = fact(2, 0, FactState::Idle, MIN);
        bare.kind = SessionKind::Shell { command: None };
        let queue = build(&[dev, bare]);
        assert_eq!(entry_keys(&queue.working), [1]);
        assert_eq!(entry_keys(&queue.idle), [2]);
        let Entry::Row(row) = &queue.working[0] else {
            panic!("a shell is a row")
        };
        assert!(row.shell);
        assert_eq!(
            row.text.as_deref(),
            Some("pnpm dev"),
            "the row says what it runs"
        );
    }

    /// An agent idle beside a background command it started is in Working,
    /// still idle by its dot and counting its commands, and does not leave
    /// the queue after a day: the command wakes it when it ends.
    #[test]
    fn an_idle_agent_with_a_background_command_is_at_work() {
        let day = IDLE_LIMIT_SECS;
        let mut tests = fact(1, 0, FactState::Idle, 3 * MIN);
        tests.background_shells = 2;
        let mut stuck = fact(2, 0, FactState::Idle, 2 * day);
        stuck.background_shells = 1;
        let resting = fact(3, 0, FactState::Idle, MIN);
        let queue = build(&[tests, stuck, resting]);
        assert_eq!(entry_keys(&queue.working), [1, 2]);
        assert_eq!(entry_keys(&queue.idle), [3]);
        let Entry::Row(row) = &queue.working[0] else {
            panic!("a lone session is a row")
        };
        assert_eq!(row.state, FactState::Idle, "the dot says idle");
        assert_eq!(row.background_shells, 2);
        assert_eq!(row.secs, Some(3 * MIN), "since its turn ended");
    }

    /// A member idle beside a background command keeps its coordinator's
    /// row in Working and is counted as working there.
    #[test]
    fn a_member_with_a_background_command_keeps_its_group_at_work() {
        let lead = fact(1, 0, FactState::Idle, MIN);
        let mut member = opened_by(fact(2, 0, FactState::Idle, MIN), 1);
        member.background_shells = 1;
        let queue = build(&[lead, member]);
        assert_eq!(entry_keys(&queue.working), [1]);
        let Entry::Group(group) = &queue.working[0] else {
            panic!("a coordinator is a group")
        };
        assert_eq!(group.summary.working, 1);
        assert_eq!(group.summary.done, 0);
        assert_eq!(group.members[0].1.background_shells, 1);
    }

    /// The coordinator frame: one row for the work in Working with every
    /// member's state counted, and the member that waits out in Needs you
    /// saying who opened it.
    #[test]
    fn a_coordinator_folds_its_sessions_into_one_row() {
        let facts = [
            fact(1, 0, FactState::Running, 26 * MIN),
            opened_by(fact(2, 0, FactState::Running, 12 * MIN), 1),
            opened_by(fact(3, 0, FactState::Idle, 6 * MIN), 1),
            opened_by(fact(4, 0, FactState::Running, 4 * MIN), 1),
            opened_by(fact(5, 0, FactState::Running, 2 * MIN), 1),
            opened_by(fact(6, 0, FactState::Waiting, MIN), 1),
        ];
        let queue = build(&facts);
        assert_eq!(keys(&queue.needs_you), [6]);
        assert_eq!(queue.needs_you[0].opened_by.as_deref(), Some("s1"));
        assert_eq!(queue.working.len(), 1);
        let Entry::Group(group) = &queue.working[0] else {
            panic!("the lead carries a group")
        };
        assert!(group.lead.coordinator);
        assert_eq!(
            group.members.iter().map(|(b, _)| *b).collect::<Vec<_>>(),
            [
                Bracket::Top,
                Bracket::Mid,
                Bracket::Mid,
                Bracket::Mid,
                Bracket::Last
            ]
        );
        assert_eq!(
            group.summary.label(),
            "5 sessions \u{b7} 3 working \u{b7} 1 waiting \u{b7} 1 done"
        );
        assert!(queue.idle.is_empty(), "the idle member stays in its group");
        assert_eq!(queue.counts.working, 1);
    }

    /// The arrow keys walk the rows as they are drawn: an open group's
    /// sessions under their lead, a folded Idle not at all.
    #[test]
    fn the_keys_walk_the_rows_as_drawn() {
        let facts = [
            fact(1, 0, FactState::Running, 26 * MIN),
            opened_by(fact(2, 0, FactState::Running, 12 * MIN), 1),
            opened_by(fact(3, 0, FactState::Waiting, MIN), 1),
            fact(4, 0, FactState::Idle, 2 * MIN),
            unread(fact(5, 0, FactState::Idle, MIN), MIN),
        ];
        let queue = build(&facts);
        let walk = |idle_open: bool, open: &[u64]| -> Vec<(u64, Section)> {
            stops(&queue, idle_open, &open.iter().copied().collect())
                .into_iter()
                .map(|stop| match stop.key {
                    SessionKey::Surface(id) | SessionKey::Pane(id) => (id, stop.section),
                })
                .collect()
        };
        assert_eq!(
            walk(false, &[]),
            [
                (3, Section::NeedsYou),
                (5, Section::Finished),
                (1, Section::Working)
            ]
        );
        assert_eq!(
            walk(true, &[1]),
            [
                (3, Section::NeedsYou),
                (5, Section::Finished),
                (1, Section::Working),
                (2, Section::Working),
                (3, Section::Working),
                (4, Section::Idle)
            ]
        );
    }

    /// The coordinator waits while the sessions it opened work: it is in
    /// Needs you on its own row, and its group stays in Working.
    #[test]
    fn a_waiting_coordinator_with_sessions_at_work() {
        let facts = [
            fact(1, 0, FactState::Waiting, 3 * MIN),
            opened_by(fact(2, 0, FactState::Running, MIN), 1),
        ];
        let queue = build(&facts);
        assert_eq!(keys(&queue.needs_you), [1]);
        assert!(queue.needs_you[0].coordinator);
        assert_eq!(entry_keys(&queue.working), [1]);
    }

    /// When nobody in the group works, the group goes to Idle.
    #[test]
    fn a_quiet_group_goes_to_idle() {
        let facts = [
            fact(1, 0, FactState::Idle, MIN),
            opened_by(fact(2, 0, FactState::Idle, MIN), 1),
        ];
        let queue = build(&facts);
        assert!(queue.working.is_empty());
        assert_eq!(entry_keys(&queue.idle), [1]);
    }

    /// A session whose opener was closed has a row of its own, and still
    /// says who opened it where it asks for something.
    #[test]
    fn an_opened_session_without_its_opener_stands_alone() {
        let queue = build(&[opened_by(fact(2, 0, FactState::Waiting, MIN), 1)]);
        assert_eq!(keys(&queue.needs_you), [2]);
        assert_eq!(queue.needs_you[0].opened_by.as_deref(), Some("s1"));
        assert!(!queue.needs_you[0].coordinator);
    }

    /// One level, like the rail: a session opened by an opened session
    /// keeps its own place.
    #[test]
    fn groups_are_one_level_deep() {
        let facts = [
            fact(1, 0, FactState::Running, MIN),
            opened_by(fact(2, 0, FactState::Running, MIN), 1),
            opened_by(fact(3, 0, FactState::Running, MIN), 2),
        ];
        let queue = build(&facts);
        assert_eq!(entry_keys(&queue.working), [1, 3]);
    }

    /// A private group's rows name the group and say nothing else, until
    /// the row is selected.
    #[test]
    fn private_names_show_only_when_selected() {
        let mut waiting = fact(1, 1, FactState::Waiting, MIN);
        waiting.text = Some("Do you want to proceed?".into());
        let facts = [waiting];
        let queue = build(&facts);
        assert_eq!(
            queue.needs_you[0].name,
            RowName::Private {
                group: "Personal".into()
            }
        );
        assert_eq!(queue.needs_you[0].text, None);

        let selected = overview_queue(
            &facts,
            &projects(),
            OverviewFilter::All,
            Some(SessionKey::Surface(1)),
            None,
        );
        assert_eq!(selected.needs_you[0].name, RowName::Shown("s1".into()));
        assert!(selected.needs_you[0].text.is_some());
    }

    /// The filter narrows the rows and the section counts, never the title
    /// bar's count.
    #[test]
    fn the_filter_narrows_rows_but_not_the_total() {
        let facts = [
            fact(1, 0, FactState::Waiting, MIN),
            fact(2, 1, FactState::Waiting, MIN),
            fact(3, 2, FactState::Failed, MIN),
        ];
        let by_project =
            overview_queue(&facts, &projects(), OverviewFilter::Project(2), None, None);
        assert_eq!(keys(&by_project.needs_you), [3]);
        assert_eq!(by_project.counts.needs_you, 1);
        assert_eq!(by_project.needs_you_total, 3);
    }

    /// After "No", the turn ends and the person types. The row stays where
    /// it was, with its real state; the count drops at once.
    #[test]
    fn the_selected_row_stays_where_it_was() {
        let facts = [
            fact(1, 0, FactState::Failed, 11 * MIN),
            fact(2, 0, FactState::Idle, 0),
            fact(3, 0, FactState::Waiting, 2 * MIN),
        ];
        let held = HeldPlace {
            key: SessionKey::Surface(2),
            section: Section::NeedsYou,
            index: 1,
        };
        let queue = overview_queue(
            &facts,
            &projects(),
            OverviewFilter::All,
            Some(held.key),
            Some(held),
        );
        assert_eq!(keys(&queue.needs_you), [1, 2, 3]);
        assert_eq!(queue.needs_you[1].state, FactState::Idle);
        assert!(queue.idle.is_empty());
        assert_eq!(queue.counts.needs_you, 2);
        assert_eq!(
            time_label(Section::NeedsYou, FactState::Idle, Some(0)).as_deref(),
            Some("idle")
        );

        let released = overview_queue(&facts, &projects(), OverviewFilter::All, None, Some(held));
        assert_eq!(
            keys(&released.needs_you),
            [1, 3],
            "selecting another lets it go"
        );
        assert_eq!(entry_keys(&released.idle), [2]);
    }

    /// A held place that runs past the end of a shorter section lands last.
    #[test]
    fn a_held_place_past_the_end_lands_last() {
        let held = HeldPlace {
            key: SessionKey::Surface(1),
            section: Section::NeedsYou,
            index: 9,
        };
        let queue = overview_queue(
            &[
                fact(1, 0, FactState::Running, 0),
                fact(2, 0, FactState::Waiting, MIN),
            ],
            &projects(),
            OverviewFilter::All,
            Some(held.key),
            Some(held),
        );
        assert_eq!(keys(&queue.needs_you), [2, 1]);
        assert!(queue.working.is_empty());
    }

    /// A coordinator selected by its group row in Working is held there, not
    /// pulled out of its own row in Needs you.
    #[test]
    fn a_held_group_row_is_the_group_not_the_lead_s_other_row() {
        let facts = [
            fact(1, 0, FactState::Waiting, MIN),
            opened_by(fact(2, 0, FactState::Running, MIN), 1),
            fact(3, 0, FactState::Running, MIN),
        ];
        let held = HeldPlace {
            key: SessionKey::Surface(1),
            section: Section::Working,
            index: 0,
        };
        let queue = overview_queue(
            &facts,
            &projects(),
            OverviewFilter::All,
            Some(held.key),
            Some(held),
        );
        assert_eq!(keys(&queue.needs_you), [1], "its own row stays");
        assert_eq!(entry_keys(&queue.working), [1, 3]);
        assert!(matches!(queue.working[0], Entry::Group(_)));
    }

    /// A coordinator held in Needs you after it stopped waiting comes back
    /// as its own row there, and its group keeps its place in Working.
    #[test]
    fn holding_a_lead_does_not_take_its_group_apart() {
        let facts = [
            fact(1, 0, FactState::Running, 0),
            opened_by(fact(2, 0, FactState::Running, MIN), 1),
        ];
        let held = HeldPlace {
            key: SessionKey::Surface(1),
            section: Section::NeedsYou,
            index: 0,
        };
        let queue = overview_queue(
            &facts,
            &projects(),
            OverviewFilter::All,
            Some(held.key),
            Some(held),
        );
        assert_eq!(keys(&queue.needs_you), [1]);
        assert_eq!(entry_keys(&queue.working), [1]);
        assert!(matches!(queue.working[0], Entry::Group(_)));
    }

    /// Idle lists the session used last first: looked at in a column counts
    /// as use, as a turn ending does.
    #[test]
    fn idle_counts_a_session_shown_in_a_column_as_used() {
        let mut looked_at = fact(1, 0, FactState::Idle, 3 * MIN);
        looked_at.shown_secs = Some(10);
        let facts = [
            fact(2, 0, FactState::Idle, MIN),
            looked_at,
            fact(3, 0, FactState::Idle, 2 * MIN),
        ];
        let queue = build(&facts);
        assert_eq!(entry_keys(&queue.idle), [1, 2, 3]);
    }

    /// A coordinator selected while its group was quiet, whose sessions then
    /// went to work, stands with its group in Working: a hold does not keep
    /// a session in a section its state has left, nor copy its row there.
    #[test]
    fn a_lead_held_in_idle_goes_to_work_with_its_group() {
        let facts = [
            fact(1, 0, FactState::Idle, MIN),
            opened_by(fact(2, 0, FactState::Running, MIN), 1),
            fact(3, 0, FactState::Idle, MIN),
        ];
        let held = HeldPlace {
            key: SessionKey::Surface(1),
            section: Section::Idle,
            index: 0,
        };
        let queue = overview_queue(
            &facts,
            &projects(),
            OverviewFilter::All,
            Some(held.key),
            Some(held),
        );
        assert_eq!(entry_keys(&queue.working), [1]);
        assert!(matches!(queue.working[0], Entry::Group(_)));
        assert_eq!(entry_keys(&queue.idle), [3], "no copy left in Idle");
    }

    /// A row is held while the pointer is on the rows or the arrows walk
    /// them, and let go once neither does.
    #[test]
    fn a_row_is_held_only_while_a_hand_is_on_the_queue() {
        assert!(hold_still_needed(true, false));
        assert!(hold_still_needed(false, true));
        assert!(!hold_still_needed(false, false));
    }

    /// A session whose turn ended stays in Finished for a while after its
    /// result is read, counted from its turn's end or its last time in a
    /// column, whichever is later; then it goes to Idle. (A session kept in
    /// a column all along stays; one that has left is forgotten by the view,
    /// so opening it again from Idle does not bring it back.)
    #[test]
    fn a_read_session_stays_in_finished_while_its_turn_is_recent() {
        let ended = |id, ended: u64, shown: Option<u64>| {
            let mut fact = fact(id, 0, FactState::Idle, ended);
            fact.ended_secs = Some(ended);
            fact.shown_secs = shown;
            fact
        };
        let facts = [
            ended(1, 5 * 60, None),
            ended(2, RECENT_SECS + 60, None),
            ended(3, RECENT_SECS + 60, Some(2 * 60)),
            fact(4, 0, FactState::Idle, 60),
        ];
        let queue = overview_queue(&facts, &projects(), OverviewFilter::All, None, None);
        assert_eq!(keys(&queue.finished), [3, 1], "latest use first");
        assert!(queue.finished.iter().all(|row| !row.unread));
        assert_eq!(entry_keys(&queue.idle), [4, 2]);
        assert_eq!(queue.counts.finished, 2);
    }

    /// Unread and read finished sessions share one order, the latest first;
    /// one at work again is in Working, not in Finished.
    #[test]
    fn finished_orders_by_latest_and_leaves_sessions_at_work() {
        let mut unread = fact(1, 0, FactState::Idle, 600);
        unread.unread_secs = Some(600);
        unread.ended_secs = Some(600);
        let mut read = fact(2, 0, FactState::Idle, 60);
        read.ended_secs = Some(60);
        let mut again = fact(3, 0, FactState::Running, 10);
        again.ended_secs = Some(120);
        let queue = overview_queue(
            &[unread, read, again],
            &projects(),
            OverviewFilter::All,
            None,
            None,
        );
        assert_eq!(keys(&queue.finished), [2, 1]);
        assert_eq!(entry_keys(&queue.working), [3]);
    }

    /// The session you are typing into, selected while it was idle, moves to
    /// Working when its turn starts.
    #[test]
    fn a_row_held_in_idle_goes_to_working_when_its_session_works() {
        let facts = [
            fact(1, 0, FactState::Running, 0),
            fact(2, 0, FactState::Idle, MIN),
        ];
        let held = HeldPlace {
            key: SessionKey::Surface(1),
            section: Section::Idle,
            index: 1,
        };
        let queue = overview_queue(
            &facts,
            &projects(),
            OverviewFilter::All,
            Some(held.key),
            Some(held),
        );
        assert_eq!(entry_keys(&queue.working), [1]);
        assert_eq!(entry_keys(&queue.idle), [2]);
    }

    /// The opener's name is a name too: a private row does not show it.
    #[test]
    fn a_private_row_does_not_name_its_opener() {
        let facts = [
            fact(1, 1, FactState::Running, MIN),
            opened_by(fact(2, 1, FactState::Waiting, MIN), 1),
        ];
        let queue = build(&facts);
        assert_eq!(keys(&queue.needs_you), [2]);
        assert_eq!(queue.needs_you[0].opened_by, None);
    }

    /// A session that started another turn is at work, even with a result
    /// nobody has read.
    #[test]
    fn a_new_turn_outranks_an_unread_result() {
        let queue = build(&[unread(fact(1, 0, FactState::Running, MIN), 5 * MIN)]);
        assert!(queue.finished.is_empty());
        assert_eq!(entry_keys(&queue.working), [1]);
    }

    /// Members come in the order they were opened, whatever order the facts
    /// arrive in; a lone member closes the bracket.
    #[test]
    fn members_in_rail_order_and_a_lone_one_closes() {
        let facts = [
            opened_by(fact(3, 0, FactState::Running, MIN), 1),
            fact(1, 0, FactState::Running, MIN),
            opened_by(fact(2, 0, FactState::Running, MIN), 1),
        ];
        let queue = build(&facts);
        let Entry::Group(group) = &queue.working[0] else {
            panic!("the lead carries a group")
        };
        assert_eq!(
            group
                .members
                .iter()
                .filter_map(|(_, row)| surface_id(row.key))
                .collect::<Vec<_>>(),
            [2, 3]
        );
        let lone = build(&[
            fact(1, 0, FactState::Running, MIN),
            opened_by(fact(2, 0, FactState::Running, MIN), 1),
        ]);
        let Entry::Group(group) = &lone.working[0] else {
            panic!("the lead carries a group")
        };
        assert_eq!(group.members[0].0, Bracket::Last);
    }

    /// Held in Working while it stood alone, then folded under its opener:
    /// it is drawn in the bracket and its wait stays in Needs you.
    #[test]
    fn a_held_row_folded_into_a_group_is_not_drawn_twice() {
        let facts = [
            fact(1, 0, FactState::Running, MIN),
            opened_by(fact(2, 0, FactState::Waiting, MIN), 1),
        ];
        let held = HeldPlace {
            key: SessionKey::Surface(2),
            section: Section::Working,
            index: 0,
        };
        let queue = overview_queue(
            &facts,
            &projects(),
            OverviewFilter::All,
            Some(held.key),
            Some(held),
        );
        assert_eq!(keys(&queue.needs_you), [2]);
        assert_eq!(entry_keys(&queue.working), [1]);
    }

    #[test]
    fn time_labels() {
        let label = |section, state, secs| time_label(section, state, secs);
        assert_eq!(
            label(Section::NeedsYou, FactState::Waiting, Some(6 * MIN)).as_deref(),
            Some("waiting 6 min")
        );
        assert_eq!(
            label(Section::NeedsYou, FactState::Failed, Some(11 * MIN)).as_deref(),
            Some("failed 11 min")
        );
        assert_eq!(
            label(Section::Finished, FactState::Idle, Some(4 * MIN)).as_deref(),
            Some("4 min ago")
        );
        assert_eq!(
            label(Section::Working, FactState::Running, Some(72 * MIN)).as_deref(),
            Some("1 h 12 min")
        );
        assert_eq!(label(Section::Working, FactState::Running, None), None);
        assert_eq!(span_label(30), "< 1 min");
        assert_eq!(span_label(2 * 3_600), "2 h");
        assert_eq!(span_label(3 * 86_400), "3 d");
    }
}
