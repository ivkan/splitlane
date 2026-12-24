//! What the rail knows about one agent surface, in the shape a script reads.
//!
//! `surface.status` used to answer from the hook's session table alone, which
//! is the weaker of the two sources the rail draws from: during a permission
//! ask the last hook frame is a tool call, so the hook says the agent is
//! working while the rail says it is waiting for a person. A script that waits
//! on the hook's word repeats the mistake the rail was built to stop making.
//! This module is the rail's own word on the wire, with who decided it and how
//! far that source can be trusted.
//!
//! Everything here is plain data and pure functions, so the server, the CLI
//! (the same binary) and the tests share one vocabulary and none of it needs a
//! window.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use crate::project::ThreadStatus;

/// The event type a change of [`RailSnapshot::status`] or
/// [`RailSnapshot::runs_ended`] is published under.
pub const RAIL_EVENT_TYPE: &str = "surface.rail";

/// The five words the rail shows, as they travel.
///
/// Not the hook's vocabulary (`thinking`, `waiting_for_input`, `finished`,
/// ...): those name frames a hook sent, these name what the row says.
pub fn status_word(status: ThreadStatus) -> &'static str {
    match status {
        ThreadStatus::Starting => "starting",
        ThreadStatus::Thinking => "running",
        ThreadStatus::WaitingForInput => "waiting",
        ThreadStatus::Idle => "idle",
        ThreadStatus::Failed => "failed",
    }
}

/// Who last decided the word.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RailSource {
    /// The agent's own file: its status file or its transcript.
    Detector,
    /// An `ai.*` hook frame.
    Hook,
    /// Bytes arriving from the pane, which can only ever say `running`.
    PtyFlow,
    /// The state of the pane's terminal: the agent's interface is up and has
    /// no place to type. It can only ever say `waiting`, and only before the
    /// agent's own file or a hook has spoken.
    Terminal,
    /// Nothing has spoken for this surface yet.
    None,
}

/// What the pane's own terminal last put on a surface's row, when it was the
/// one to speak. Neither is a turn boundary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TerminalClaim {
    None,
    /// Output is arriving.
    Running,
    /// The agent asks something before it will take typed text.
    Asking,
}

impl RailSource {
    pub fn wire_str(self) -> &'static str {
        match self {
            RailSource::Detector => "detector",
            RailSource::Hook => "hook",
            RailSource::PtyFlow => "pty_flow",
            RailSource::Terminal => "terminal",
            RailSource::None => "none",
        }
    }

    /// How much a waiting script may build on this source.
    ///
    /// `T1` reads what the agent wrote for itself. `T2` is the vendor's hook,
    /// which reports a turn ending but depends on a contract the vendor keeps
    /// changing. `T3` has no turn boundary at all: output arriving proves
    /// work, and output stopping proves nothing - an agent thinking, an agent
    /// waiting for a person and an agent that has finished are all silent.
    /// The terminal's `waiting` is on that tier too: it says a person is
    /// needed now, and nothing about a turn.
    pub fn tier(self) -> &'static str {
        match self {
            RailSource::Detector => "T1",
            RailSource::Hook => "T2",
            RailSource::PtyFlow | RailSource::Terminal | RailSource::None => "T3",
        }
    }

    /// Whether a question `agent` puts to a person would show on the rail as
    /// `waiting` while this source speaks for it.
    ///
    /// The agent's own file does say so. A hook does only for the agents
    /// whose hooks have an event for it: the rest report turns and tools, and
    /// one of them stopped at a permission question reads as still running.
    pub fn sees_questions(self, agent: crate::agent_launcher::TerminalAgent) -> bool {
        match self {
            RailSource::Detector => true,
            // Codex is read from its own file or not at all.
            RailSource::Hook => {
                reports_questions(agent) && agent != crate::agent_launcher::TerminalAgent::Codex
            }
            RailSource::PtyFlow | RailSource::Terminal | RailSource::None => false,
        }
    }
}

/// Whether anything this build reads from `agent` says that it is asking a
/// person something: its own file, or an event of its hooks.
pub fn reports_questions(agent: crate::agent_launcher::TerminalAgent) -> bool {
    use crate::agent_launcher::TerminalAgent;
    matches!(
        agent,
        TerminalAgent::ClaudeCode
            | TerminalAgent::Codex
            | TerminalAgent::CodeBuddy
            | TerminalAgent::OpenCode
    )
}

/// How the last run ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunOutcome {
    Finished,
    Failed,
    /// Somebody stopped the turn: a person pressing the agent's interrupt
    /// key, or a session doing so to one it opened. The run ended, and it is
    /// counted, but the agent did not finish an answer.
    Interrupted,
}

impl RunOutcome {
    pub fn wire_str(self) -> &'static str {
        match self {
            RunOutcome::Finished => "finished",
            RunOutcome::Failed => "failed",
            RunOutcome::Interrupted => "interrupted",
        }
    }
}

/// What became of the prompt a session was opened with.
///
/// The prompt is written some seconds after the call that opened the session
/// has answered, once the agent is there to read it, and it is not written at
/// all when the agent never gets there. Without this the caller was told the
/// session was open and nothing else, and waited for a turn nobody started.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpeningPrompt {
    /// Not written yet: the agent is not there to read it.
    Pending,
    /// On the agent's input line, for a person to send.
    Written,
    /// Written, with its Enter behind it.
    Submitted,
    /// Not written, and it will not be.
    NotWritten(NotWritten),
}

/// Why an opening prompt was not written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotWritten {
    /// The session is waiting for a person, and what it asks is theirs to
    /// answer. Text written there would be an answer. Or a person is typing
    /// on its input line, and the text came from a session that only messages
    /// it.
    Waiting,
    /// Nothing showed an agent taking text in the pane. What reads the pane's
    /// input may be a shell, and text sent to a shell is a command.
    NoAgent,
    /// The prompt has more than one line and the agent takes no paste, so
    /// every line would be sent by itself.
    NoPaste,
}

impl OpeningPrompt {
    pub fn wire_str(self) -> &'static str {
        match self {
            OpeningPrompt::Pending => "pending",
            OpeningPrompt::Written => "written",
            OpeningPrompt::Submitted => "submitted",
            OpeningPrompt::NotWritten(_) => "not_written",
        }
    }

    pub fn reason(self) -> Option<&'static str> {
        match self {
            OpeningPrompt::NotWritten(NotWritten::Waiting) => Some("waiting"),
            OpeningPrompt::NotWritten(NotWritten::NoAgent) => Some("no_agent"),
            OpeningPrompt::NotWritten(NotWritten::NoPaste) => Some("no_paste"),
            _ => None,
        }
    }
}

/// The end of a turn, as the agent's own file records it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TurnEnd {
    /// An id that differs between turns: the closing record's `uuid` for
    /// Claude Code, the `turn_id` for Codex.
    pub marker: String,
    /// The file says this turn ended in an error.
    pub failed: bool,
    /// The newest thing that closed a turn in the file was a person stopping
    /// it. For Claude Code the marker beside it is still the last turn that
    /// **finished**: an interrupt is a record the person wrote by pressing
    /// Esc, and it leaves the marker where it was.
    pub interrupted: bool,
    /// The turn was stopped before the agent answered at all, and the agent
    /// put the prompt back on its input line. Nothing in the file records
    /// such a stop; it is read from a prompt with nothing after it under a
    /// status that says the turn is over, by the pass and not by a reader.
    pub prompt_returned: bool,
}

/// The part of the rail's answer that is kept on the surface's record.
///
/// Runtime only: a count of runs that ended while this process watched is not
/// a fact about the next launch.
#[derive(Debug, Clone, Default)]
pub struct RailRecord {
    /// Runs that have ended on this surface since it was created. Only ever
    /// grows, so a script can take its value before sending a prompt and wait
    /// for a larger one.
    pub runs_ended: u64,
    pub last_outcome: Option<RunOutcome>,
    /// The newest turn end the agent's own file records, when this build
    /// reads that file.
    pub turn_marker: Option<String>,
    /// The question a hook reported with the current wait, when it gave one.
    pub waiting_message: Option<String>,
    /// The shim reported that the agent binary exited and nothing has started
    /// in the pane since.
    pub agent_exited: bool,
    /// Background commands the agent started that are alive while its turn is
    /// over. Zero whenever the agent is not idle, and for every agent whose
    /// own file does not say.
    ///
    /// Rewritten by every state pass from that pass's reading and never kept
    /// across one: a command that ended and an agent process that is gone
    /// both read as zero on the next pass, the second because the status file
    /// of a process that is not running is never opened. An agent that is
    /// alive and has stopped writing its file keeps whatever word it wrote
    /// last, this one included - the same exposure every word in that file
    /// has.
    ///
    /// Written by the pass only, so between a session starting to work by
    /// some other route and the next pass it can stand beside a word other
    /// than `idle`. Read it through [`Self::shells_beside_idle`].
    pub background_shells: u32,
    /// What became of the prompt this session was opened with. `None` for a
    /// session opened without one.
    pub opening_prompt: Option<OpeningPrompt>,
}

impl RailRecord {
    /// The background commands to report for a session showing `status`:
    /// the count is a property of an idle session and of no other.
    pub fn shells_beside_idle(&self, status: ThreadStatus) -> u32 {
        if status == ThreadStatus::Idle {
            self.background_shells
        } else {
            0
        }
    }

    pub fn record_run_end(&mut self, outcome: RunOutcome) {
        self.runs_ended = self.runs_ended.saturating_add(1);
        self.last_outcome = Some(outcome);
    }
}

/// One surface's answer, ready to serialise.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RailSnapshot {
    pub status: ThreadStatus,
    pub source: RailSource,
    pub runs_ended: u64,
    pub last_outcome: Option<RunOutcome>,
    pub turn_marker: Option<String>,
    /// Background commands the agent left alive beside an idle turn. Zero
    /// under every other status word, and for an agent whose own file does
    /// not say.
    pub background_shells: u32,
    pub exited: bool,
    pub message: Option<String>,
    pub opening_prompt: Option<OpeningPrompt>,
    /// Where the agent's own record of the conversation is, for a client that
    /// reads the last answer from it: the agent's binary name, the session id
    /// and the directory the session was started in. The client reads the
    /// file, not the server - a transcript can be tens of megabytes, and the
    /// server answers requests on the thread that draws the window.
    pub agent: Option<&'static str>,
    pub session_id: Option<String>,
    pub cwd: Option<String>,
}

impl RailSnapshot {
    /// The older `state` word for an agent session, whose hook frames go to
    /// its own record and never to a project's hook sessions.
    ///
    /// `fleet.list` and `surface.status` used to answer `idle` and nothing
    /// else there, so a session in the middle of a turn read as a shell in
    /// one command and was missing from the other while `rail` beside them
    /// said `running`.
    pub fn state_word(&self) -> &'static str {
        match self.status {
            ThreadStatus::Thinking => "thinking",
            ThreadStatus::WaitingForInput => "waiting_for_input",
            ThreadStatus::Failed => "errored",
            ThreadStatus::Idle | ThreadStatus::Starting => "idle",
        }
    }

    /// Whether hook frames decided the status, which is what `hooked` has
    /// always meant. A session the detector reads is tracked and not hooked.
    pub fn hooked(&self) -> bool {
        self.source == RailSource::Hook
    }

    pub fn to_json(&self) -> serde_json::Value {
        serde_json::json!({
            "status": status_word(self.status),
            "source": self.source.wire_str(),
            "tier": self.source.tier(),
            "runs_ended": self.runs_ended,
            "last_outcome": self.last_outcome.map(RunOutcome::wire_str),
            "turn_marker": self.turn_marker,
            "background_shells": self.background_shells,
            "exited": self.exited,
            // A question belongs to a wait. Kept off every other word so a
            // stale one cannot be read as current.
            "message": self
                .message
                .as_deref()
                .filter(|_| self.status == ThreadStatus::WaitingForInput),
            "opening_prompt": self.opening_prompt.map(OpeningPrompt::wire_str),
            "opening_prompt_reason": self.opening_prompt.and_then(OpeningPrompt::reason),
            "agent": self.agent,
            "session_id": self.session_id,
            "cwd": self.cwd,
        })
    }
}

/// The events owed for this set of surfaces, given what was last published.
///
/// One function decides, and it compares against what it last said rather than
/// being told what changed: the word is written from many places, and a
/// publisher that trusts each of them to report its own change is a publisher
/// one of them will forget. A surface seen for the first time is published,
/// so a subscriber that joins late still learns where things stand from the
/// next change of anything.
///
/// It must not be driven from rendering. A minimised or covered window draws no
/// frames while the state pass and the hooks keep running on their own timers,
/// so an event tied to a frame would go quiet exactly when nobody is looking.
pub fn rail_changes(
    published: &mut HashMap<u64, (ThreadStatus, u64, u32)>,
    current: &[(u64, Option<u64>, RailSnapshot)],
    ts: u64,
) -> Vec<(u64, serde_json::Value)> {
    let mut events = Vec::new();
    for (surface_id, thread_id, snapshot) in current {
        let now = (
            snapshot.status,
            snapshot.runs_ended,
            snapshot.background_shells,
        );
        if published.insert(*surface_id, now) == Some(now) {
            continue;
        }
        events.push((
            *surface_id,
            serde_json::json!({
                "type": RAIL_EVENT_TYPE,
                "surface_id": surface_id,
                "thread_id": thread_id,
                "status": status_word(snapshot.status),
                "source": snapshot.source.wire_str(),
                "runs_ended": snapshot.runs_ended,
                "last_outcome": snapshot.last_outcome.map(RunOutcome::wire_str),
                "background_shells": snapshot.background_shells,
                "ts": ts,
            }),
        ));
    }
    // A closed surface must not leave an entry behind, and must be published
    // afresh if its id is ever reused.
    published.retain(|surface_id, _| current.iter().any(|(id, _, _)| id == surface_id));
    events
}

/// How many background commands to report for a session, from the two sources
/// that each know half of it.
///
/// The status file says whether any are alive and not how many; the transcript
/// counts them, but only those started inside the window it reads, and it keeps
/// counting one whose end it never recorded. So the status file decides
/// **whether** and the transcript says **how many**: nothing is reported
/// without the file's word, and with it the count is at least one.
pub fn background_shell_count(status_says_alive: bool, counted_in_transcript: usize) -> u32 {
    if !status_says_alive {
        return 0;
    }
    u32::try_from(counted_in_transcript)
        .unwrap_or(u32::MAX)
        .max(1)
}

/// What the state pass remembers about one surface's turn-end marker.
///
/// It exists for the run the pass never saw. The pass samples every two
/// seconds and reports a finished run only for a surface it watched working, so
/// a turn that starts and ends between two samples leaves no trace in the
/// status and a script waiting for it would wait until its timeout. The agent's
/// own file still records that the turn ended, and this is the bookkeeping that
/// turns that record into a counted run - without touching the row's unread
/// mark or the notification, which stay with runs somebody could have watched.
#[derive(Debug, Clone, Default)]
pub struct TurnEndWatch {
    /// The file's length when the marker was last read, so an idle surface's
    /// unchanged file is not parsed again every pass.
    pub file_len: Option<u64>,
    /// The newest turn end the file records.
    pub current: Option<TurnEnd>,
    /// The marker already accounted for in `runs_ended`.
    counted: Option<String>,
    /// Whether the file has been looked at. The first look adopts whatever
    /// the file already holds: a turn that ended before this process was
    /// watching is not a run that ended now. It is the first **look** that
    /// primes, not the first marker - a fresh session has no marker to see,
    /// and waiting for one would adopt its first turn instead of counting it.
    primed: bool,
    /// When a watched run last ended. A marker that moves just after belongs
    /// to that run - the status can settle a moment before the record lands.
    settled_at: Option<Instant>,
    /// A marker that moved while the surface was idle, and when that was first
    /// seen. Counted once it has stood for the confirmation span.
    pending: Option<(String, Instant)>,
    /// Background commands the file showed alive when it was last read. Kept
    /// here because the file is read only when it has grown, and a command
    /// that is still running adds nothing to it.
    pub background_shells: usize,
    /// The file showed a compaction after its newest turn record when it was
    /// last read. Kept for the same reason as the count above.
    pub compacted_after_turn: bool,
}

impl TurnEndWatch {
    /// Take in what this pass read. `None` leaves the standing marker alone:
    /// it means "not read" or "not in the window", never "there is none".
    pub fn observe(&mut self, file_len: u64, end: Option<TurnEnd>) {
        self.file_len = Some(file_len);
        if !self.primed {
            self.primed = true;
            self.counted = end.as_ref().map(|end| end.marker.clone());
        }
        if end.is_some() {
            self.current = end;
        }
    }

    /// The pass watched a run end. Whatever the file says now is that run's.
    pub fn settle(&mut self, at: Instant) {
        self.counted = self.current.as_ref().map(|end| end.marker.clone());
        self.primed = true;
        self.settled_at = Some(at);
        self.pending = None;
    }

    /// Whether a turn the pass never saw running has ended, as of `at`.
    ///
    /// `true` exactly once per such turn, and only after the marker has stood
    /// beside an idle word for `confirm`: the same span a watched run is held
    /// for, and for the same reason - a working session reads idle for about a
    /// second each time a background task ends.
    pub fn unseen_turn_ended(
        &mut self,
        status: ThreadStatus,
        at: Instant,
        confirm: Duration,
    ) -> bool {
        let Some(marker) = self.current.as_ref().map(|end| end.marker.clone()) else {
            return false;
        };
        if self.counted.as_deref() == Some(marker.as_str()) {
            self.pending = None;
            return false;
        }
        if status != ThreadStatus::Idle {
            // A run in flight will be counted when the pass sees it end; the
            // marker is adopted there.
            self.pending = None;
            return false;
        }
        if self
            .settled_at
            .is_some_and(|settled| at.saturating_duration_since(settled) < confirm)
        {
            self.counted = Some(marker);
            self.pending = None;
            return false;
        }
        let first = match &self.pending {
            Some((pending, first)) if *pending == marker => *first,
            _ => {
                self.pending = Some((marker.clone(), at));
                at
            }
        };
        if at.saturating_duration_since(first) < confirm {
            return false;
        }
        self.counted = Some(marker);
        self.pending = None;
        true
    }

    /// Whether a run that just ended was the CLI compacting the conversation
    /// rather than a turn.
    ///
    /// Both halves are needed. The file must show a compaction with nothing
    /// after it that opens a turn, and its newest turn end must be the one
    /// already accounted for: a turn that ended and was then compacted still
    /// moved the marker, and is still a run. Claude Code compacts an idle
    /// session by itself about 54 minutes after its last turn, and its status
    /// says `busy` for the minute that takes.
    pub fn ended_on_compaction(&self) -> bool {
        self.compacted_after_turn
            && self.primed
            && self.counted.as_deref() == self.current.as_ref().map(|end| end.marker.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CONFIRM: Duration = Duration::from_secs(3);

    fn end(marker: &str) -> Option<TurnEnd> {
        Some(TurnEnd {
            marker: marker.to_string(),
            failed: false,
            interrupted: false,
            prompt_returned: false,
        })
    }

    fn snapshot(status: ThreadStatus, runs_ended: u64) -> RailSnapshot {
        RailSnapshot {
            status,
            source: RailSource::Detector,
            runs_ended,
            last_outcome: None,
            turn_marker: None,
            background_shells: 0,
            exited: false,
            message: None,
            opening_prompt: None,
            agent: None,
            session_id: None,
            cwd: None,
        }
    }

    /// The words on the wire are the rail's five, not the hook's.
    #[test]
    fn the_wire_words_are_the_rails() {
        let words: Vec<&str> = [
            ThreadStatus::Starting,
            ThreadStatus::Thinking,
            ThreadStatus::WaitingForInput,
            ThreadStatus::Idle,
            ThreadStatus::Failed,
        ]
        .into_iter()
        .map(status_word)
        .collect();
        assert_eq!(words, ["starting", "running", "waiting", "idle", "failed"]);
    }

    #[test]
    fn an_opening_prompts_fate_travels_as_a_word_and_a_reason() {
        let mut snap = snapshot(ThreadStatus::Idle, 0);
        assert_eq!(snap.to_json()["opening_prompt"], serde_json::Value::Null);
        snap.opening_prompt = Some(OpeningPrompt::Submitted);
        assert_eq!(snap.to_json()["opening_prompt"], "submitted");
        assert_eq!(
            snap.to_json()["opening_prompt_reason"],
            serde_json::Value::Null
        );
        snap.opening_prompt = Some(OpeningPrompt::NotWritten(NotWritten::Waiting));
        assert_eq!(snap.to_json()["opening_prompt"], "not_written");
        assert_eq!(snap.to_json()["opening_prompt_reason"], "waiting");
    }

    #[test]
    fn a_question_is_seen_only_where_something_reports_it() {
        use crate::agent_launcher::TerminalAgent;
        assert!(RailSource::Detector.sees_questions(TerminalAgent::Codex));
        assert!(RailSource::Hook.sees_questions(TerminalAgent::ClaudeCode));
        // Its hooks have no event for a permission question.
        assert!(!RailSource::Hook.sees_questions(TerminalAgent::Codex));
        assert!(!RailSource::Hook.sees_questions(TerminalAgent::Gemini));
        for blind in [RailSource::PtyFlow, RailSource::Terminal, RailSource::None] {
            assert!(!blind.sees_questions(TerminalAgent::ClaudeCode));
        }
    }

    #[test]
    fn the_tier_follows_the_source() {
        assert_eq!(RailSource::Detector.tier(), "T1");
        assert_eq!(RailSource::Hook.tier(), "T2");
        assert_eq!(RailSource::PtyFlow.tier(), "T3");
        assert_eq!(RailSource::Terminal.tier(), "T3");
        assert_eq!(RailSource::None.tier(), "T3");
    }

    /// A question is only reported while it is being asked.
    #[test]
    fn a_message_is_only_shown_with_a_wait() {
        let mut snap = snapshot(ThreadStatus::WaitingForInput, 0);
        snap.message = Some("Allow Bash?".to_string());
        assert_eq!(snap.to_json()["message"], "Allow Bash?");
        snap.status = ThreadStatus::Thinking;
        assert!(snap.to_json()["message"].is_null());
    }

    /// One change, one event; no change, none. And it needs no window: the
    /// whole decision is this function over plain data.
    #[test]
    fn a_change_is_published_exactly_once() {
        let mut published = HashMap::new();
        let idle = [(7, Some(70), snapshot(ThreadStatus::Idle, 0))];
        assert_eq!(
            rail_changes(&mut published, &idle, 1).len(),
            1,
            "first sight"
        );
        assert!(rail_changes(&mut published, &idle, 2).is_empty(), "repeat");

        let running = [(7, Some(70), snapshot(ThreadStatus::Thinking, 0))];
        let events = rail_changes(&mut published, &running, 3);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].0, 7);
        assert_eq!(events[0].1["type"], "surface.rail");
        assert_eq!(events[0].1["status"], "running");
        assert_eq!(events[0].1["thread_id"], 70);
        assert!(rail_changes(&mut published, &running, 4).is_empty());
    }

    /// A run that ended and left the word where it was is still a change: the
    /// counter is what a waiting script is watching.
    #[test]
    fn a_counted_run_is_a_change_even_when_the_word_stands() {
        let mut published = HashMap::new();
        rail_changes(
            &mut published,
            &[(7, None, snapshot(ThreadStatus::Idle, 1))],
            1,
        );
        let events = rail_changes(
            &mut published,
            &[(7, None, snapshot(ThreadStatus::Idle, 2))],
            2,
        );
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].1["runs_ended"], 2);
    }

    /// A background command ending while the word stays `idle` is a change a
    /// script waiting for the session to settle is watching for.
    #[test]
    fn a_background_command_ending_is_a_change() {
        let mut published = HashMap::new();
        let mut with_shell = snapshot(ThreadStatus::Idle, 1);
        with_shell.background_shells = 1;
        rail_changes(&mut published, &[(7, None, with_shell)], 1);
        let events = rail_changes(
            &mut published,
            &[(7, None, snapshot(ThreadStatus::Idle, 1))],
            2,
        );
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].1["background_shells"], 0);
    }

    #[test]
    fn a_closed_surface_is_forgotten() {
        let mut published = HashMap::new();
        rail_changes(
            &mut published,
            &[(7, None, snapshot(ThreadStatus::Idle, 0))],
            1,
        );
        rail_changes(&mut published, &[], 2);
        assert!(published.is_empty());
    }

    /// The status file's word decides whether anything is reported; the
    /// transcript only says how many.
    #[test]
    fn the_status_word_decides_and_the_transcript_counts() {
        // A command whose end the transcript never recorded: the file says
        // nothing is alive, and nothing is reported.
        assert_eq!(background_shell_count(false, 2), 0);
        assert_eq!(background_shell_count(true, 2), 2);
        // A dev server started before the window the transcript reader sees.
        assert_eq!(background_shell_count(true, 0), 1);
    }

    /// A session that started working again before the pass caught up does
    /// not carry the count along.
    #[test]
    fn the_count_is_reported_beside_idle_only() {
        let record = RailRecord {
            background_shells: 2,
            ..RailRecord::default()
        };
        assert_eq!(record.shells_beside_idle(ThreadStatus::Idle), 2);
        for status in [
            ThreadStatus::Starting,
            ThreadStatus::Thinking,
            ThreadStatus::WaitingForInput,
            ThreadStatus::Failed,
        ] {
            assert_eq!(record.shells_beside_idle(status), 0);
        }
    }

    /// What the file already held when the surface was first seen is history,
    /// not a run that just ended.
    #[test]
    fn the_first_marker_seen_is_adopted_not_counted() {
        let mut watch = TurnEndWatch::default();
        let t0 = Instant::now();
        watch.observe(10, end("a"));
        assert!(!watch.unseen_turn_ended(ThreadStatus::Idle, t0, CONFIRM));
        assert!(!watch.unseen_turn_ended(ThreadStatus::Idle, t0 + CONFIRM * 2, CONFIRM));
    }

    /// The case this exists for: a turn too short for the pass to catch
    /// running. The marker moved, the word never left idle, and the run is
    /// counted once the marker has stood for the span.
    #[test]
    fn a_turn_the_pass_never_saw_running_is_counted_after_the_span() {
        let mut watch = TurnEndWatch::default();
        let t0 = Instant::now();
        watch.observe(10, end("a"));
        watch.unseen_turn_ended(ThreadStatus::Idle, t0, CONFIRM);

        watch.observe(20, end("b"));
        let seen = t0 + Duration::from_secs(10);
        assert!(!watch.unseen_turn_ended(ThreadStatus::Idle, seen, CONFIRM));
        assert!(!watch.unseen_turn_ended(
            ThreadStatus::Idle,
            seen + Duration::from_secs(2),
            CONFIRM
        ));
        assert!(watch.unseen_turn_ended(ThreadStatus::Idle, seen + CONFIRM, CONFIRM));
        assert!(
            !watch.unseen_turn_ended(ThreadStatus::Idle, seen + CONFIRM * 2, CONFIRM),
            "counted once"
        );
    }

    /// A working session reads idle for about a second when a background task
    /// ends, and the turn before it may have just written its closing record.
    /// A blip shorter than the span counts nothing.
    #[test]
    fn an_idle_blip_shorter_than_the_span_counts_nothing() {
        let mut watch = TurnEndWatch::default();
        let t0 = Instant::now();
        watch.observe(10, end("a"));
        watch.unseen_turn_ended(ThreadStatus::Idle, t0, CONFIRM);

        watch.observe(20, end("b"));
        let blip = t0 + Duration::from_secs(10);
        assert!(!watch.unseen_turn_ended(ThreadStatus::Idle, blip, CONFIRM));
        // Working again inside the span: the hold is dropped, not carried.
        assert!(!watch.unseen_turn_ended(
            ThreadStatus::Thinking,
            blip + Duration::from_secs(1),
            CONFIRM
        ));
        assert!(!watch.unseen_turn_ended(
            ThreadStatus::Idle,
            blip + Duration::from_secs(4),
            CONFIRM
        ));
    }

    /// A run the pass watched is counted by the pass. Its marker must not be
    /// counted a second time, whether it was on disk when the run ended or
    /// landed a moment later.
    #[test]
    fn a_watched_run_is_not_counted_twice() {
        let t0 = Instant::now();

        let mut on_disk = TurnEndWatch::default();
        on_disk.observe(10, end("a"));
        on_disk.unseen_turn_ended(ThreadStatus::Idle, t0, CONFIRM);
        on_disk.observe(20, end("b"));
        on_disk.settle(t0);
        assert!(!on_disk.unseen_turn_ended(ThreadStatus::Idle, t0 + CONFIRM * 2, CONFIRM));

        let mut late = TurnEndWatch::default();
        late.observe(10, end("a"));
        late.unseen_turn_ended(ThreadStatus::Idle, t0, CONFIRM);
        late.settle(t0);
        late.observe(20, end("b"));
        let after = t0 + Duration::from_secs(1);
        assert!(!late.unseen_turn_ended(ThreadStatus::Idle, after, CONFIRM));
        assert!(!late.unseen_turn_ended(ThreadStatus::Idle, after + CONFIRM * 2, CONFIRM));
    }

    /// A run that ended on a compaction, with the newest turn end still the
    /// one already counted, was the CLI compacting and not a turn.
    #[test]
    fn a_run_that_only_compacted_is_told_apart() {
        let t0 = Instant::now();
        let mut watch = TurnEndWatch::default();
        watch.observe(10, end("a"));
        watch.settle(t0);
        assert!(!watch.ended_on_compaction(), "no compaction in the file");

        watch.compacted_after_turn = true;
        watch.observe(30, end("a"));
        assert!(watch.ended_on_compaction());

        // A turn that ended and was then compacted moved the marker: that
        // is still a run.
        watch.observe(40, end("b"));
        assert!(!watch.ended_on_compaction());
    }

    /// Before the first look nothing is known about what was counted, so no
    /// run is taken for a compaction.
    #[test]
    fn an_unprimed_watch_does_not_call_a_run_a_compaction() {
        let watch = TurnEndWatch {
            compacted_after_turn: true,
            ..TurnEndWatch::default()
        };
        assert!(!watch.ended_on_compaction());
    }

    /// A session with nothing on disk yet is primed by that first look, so
    /// its first turn is counted even when the pass never saw it running.
    /// Priming on the first marker instead adopted that turn as history.
    #[test]
    fn the_first_turn_of_a_fresh_session_is_counted() {
        let mut watch = TurnEndWatch::default();
        let t0 = Instant::now();
        watch.observe(0, None);
        assert!(!watch.unseen_turn_ended(ThreadStatus::Idle, t0, CONFIRM));

        watch.observe(40, end("first"));
        let seen = t0 + Duration::from_secs(4);
        assert!(!watch.unseen_turn_ended(ThreadStatus::Idle, seen, CONFIRM));
        assert!(watch.unseen_turn_ended(ThreadStatus::Idle, seen + CONFIRM, CONFIRM));
    }

    /// A read that found no marker says nothing about the one already known.
    #[test]
    fn a_read_without_a_marker_keeps_the_standing_one() {
        let mut watch = TurnEndWatch::default();
        watch.observe(10, end("a"));
        watch.observe(20, None);
        assert_eq!(watch.current, end("a"));
        assert_eq!(watch.file_len, Some(20));
    }
}
