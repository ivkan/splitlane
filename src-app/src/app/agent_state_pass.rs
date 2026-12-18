//! Telling the rail what every agent is doing, from the file the agent writes
//! for itself plus the liveness of its process.
//!
//! This is where [`crate::agent_state::classify`] reaches a screen. The rule
//! and its two inputs were built and tested away from the pixels; this module
//! is the pass that feeds them and deposits the answer on
//! [`crate::project::Thread::status`], which the rail's dot, the slot header,
//! the title bar's waiting chip and `⌥⇥` all already read.
//!
//! # Why it exists at all
//!
//! Because the product no longer intercepts permission asks by default: a
//! person answers the agent in the agent's own terminal (a decision taken after
//! two days of measuring what the vendors' hooks can and cannot report reliably).
//! What we owe the user instead is not losing agents from view:
//! three answers per surface - working, stopped, waiting for you - and both
//! signals behind those answers are ones no vendor has to keep giving us. A
//! transcript the CLI writes anyway, and a process tree the OS owns.
//!
//! # Shape
//!
//! Three phases, the same as `pane_header::spawn_model_probe`, and for the same
//! reason: both the tail read and the process walk block, and neither may
//! happen on the render thread.
//!
//! 1. main thread - which surfaces to ask about, and where each one's file and
//!    PTY are;
//! 2. `smol::unblock` - one process-table snapshot, then a bounded tail read
//!    per surface;
//! 3. main thread - write what changed, and repaint **only** if something did.
//!
//! It differs from the model probe in two ways that are the point of it:
//!
//! - **Scope is every agent surface, not the visible ones.** The model probe
//!   fills a badge, so it only asks about what is on screen. The whole value of
//!   a dot in the rail is telling you about the agent you are **not** looking
//!   at, so this asks about every mounted agent surface in every container.
//! - **Cadence is seconds, not a quarter minute.** A badge names a fact that
//!   changes when the user changes their model. This one answers "you are being
//!   waited on", and two seconds is the difference between a rail worth
//!   glancing at and a rail worth ignoring.

use std::time::Duration;

use crate::SplitlaneApp;
use crate::agent_state::{AgentProcess, TextEntry, Worker, classify};
use crate::ai_types::AgentState;

/// Long enough for the first agent surfaces to have mounted their PTYs and for
/// a resumed session's transcript to be on disk. Nothing is lost by waiting -
/// there is no state to report before a turn has started.
const FIRST_DELAY: Duration = Duration::from_secs(3);

/// How often the pass runs.
///
/// The read is already bounded on both axes - a 512 KB tail per surface, one
/// process snapshot per pass however many surfaces there are - so the cost of
/// this cadence is a small constant rather than something that grows with the
/// window. Two seconds is chosen against the human, not the machine: it is
/// under the time it takes to look up from another pane.
const INTERVAL: Duration = Duration::from_secs(2);

/// How long "the turn is over" has to keep being true before a working surface
/// is taken to have finished. See [`confirm_run_end`].
///
/// Measured, not chosen: the gap Claude Code 2.1.270 leaves between a
/// background task ending and the woken main agent writing `busy` again was
/// 1.23 s, 1.24 s and 1.36 s over three runs (14 September 2026). This is a
/// little over twice the longest of them, so a gap that runs long under load
/// is still covered. It is deliberately not tied to [`INTERVAL`]: with a
/// two-second pass a real finish lands on the second pass after the first idle
/// reading - four seconds after that reading, and up to six after the agent
/// actually stopped, since the first reading itself trails the stop by up to a
/// pass.
const RUN_END_CONFIRM: Duration = Duration::from_secs(3);

/// How long a turn that ended beside a live background command goes
/// unannounced. See [`ShellWait`].
///
/// Chosen, not measured, and the two sides of it are both costs. Shorter, and
/// an agent waiting on an ordinary test run is announced as finished before
/// the run is over, which is the report this exists to stop. Longer, and
/// somebody who asked for a dev server and walked away hears nothing for that
/// long about an agent that is done. Two minutes is past most test runs and
/// builds and short enough to still be news.
const SHELL_HOLD: Duration = Duration::from_secs(120);

/// How long past the last pass that saw it running a closed Codex surface is
/// still taken to have been alive. The passes are two seconds apart, so this
/// covers one; longer would keep a session opened right after another was
/// closed from ever finding its file.
const RIVAL_GRACE_SECS: i64 = 4;

/// One agent surface to ask about.
struct StateTarget {
    thread_id: u64,
    /// The CLI's own session file **and the reader for it**, when this build
    /// has one for that agent. `None` for the fourteen it does not: those
    /// surfaces are still targets, because the third source below needs no file
    /// at all.
    state_file: Option<crate::agent_sessions::StateFile>,
    /// The pane's PTY child - the user's shell. **Not** the agent, and not
    /// `Thread::agent_pid`; see [`crate::process_tree::agent_under_pty`].
    pty_child: u32,
    /// What this surface's subtree looked like at the end of its last turn,
    /// if it has finished one. `None` makes the worker question answer
    /// [`Worker::Unknown`].
    baseline: Option<crate::process_tree::WorkerBaseline>,
    /// The session uuid Splitlane forced onto this surface's CLI. It is the
    /// guard on the agent's own status file: the file reports the session the
    /// process is really running, and equality is what tells this surface's
    /// file apart from a recycled pid's. `None` where there is no forced id,
    /// which is where [`crate::claude_pid_state`] declines to answer at all.
    session_id: Option<String>,
    /// `TerminalState::output_generation` as of this pass: a monotone count of
    /// PTY-output events, already maintained by **both** VT backends for
    /// `workspace.up`'s readiness poll.
    ///
    /// Two passes' values are the whole of the third source. It advanced, so
    /// bytes came out of that PTY since the last pass, so something in there is
    /// running - a **positive** statement, available for all sixteen agents and
    /// owed to no vendor. Silence is not its opposite: a counter that did not
    /// move says nothing at all, and is never read as a person being waited on.
    output_generation: u64,
    /// The directory this surface is anchored to. The guard on adopting a
    /// session id from the agent's own status file - see
    /// [`crate::claude_pid_state::session_for`] - and what the transcript for
    /// an adopted id is looked for under.
    cwd: String,
    /// Whether this surface's agent is the one whose status file this build
    /// reads. Adoption is asked only of it, for the same reason the status
    /// source is: no other CLI writes the file.
    reads_status_file: bool,
    /// How long this surface's file was when its turn-end marker was last
    /// read. An idle session's file does not grow, so a pass that finds the
    /// same length has nothing new to learn and skips the parse.
    turn_end_len: Option<u64>,
    /// Whether the program in the pane is taking typed text, read off the
    /// pane's terminal modes as this pass began.
    text_entry: TextEntry,
    /// What a Codex surface with no session yet knows about its own launch,
    /// for finding the rollout written for it. `None` for every surface that
    /// has a session or is not Codex.
    codex_claim: Option<crate::codex_state::LaunchClaim>,
    /// What the surface's program reports about itself through OSC 7501,
    /// for the trace and nothing else.
    ///
    /// Filled only when [`TRACE`] logging is on, like the name below, and
    /// never handed to anything that decides a state: a report is written
    /// next to what the sources below concluded so the two can be compared
    /// on real sessions before a report is trusted with anything.
    reported: Option<crate::terminal::program_status::Reported>,
    /// The surface's name, for the trace and nothing else.
    ///
    /// Filled only when [`TRACE`] logging is actually on, because a pass that
    /// nobody is reading should not be cloning strings twice a second. The rail
    /// row is what a person points at when they report a wrong dot, and its
    /// name is the only thing they can quote - a `thread_id` is not on screen
    /// anywhere.
    label: Option<String>,
}

/// The log target the whole detector traces under.
///
/// Its own target rather than the module path, so one variable turns on this
/// and nothing else:
///
/// ```text
/// RUST_LOG=splitlane::agent_state=debug cargo run
/// ```
///
/// It exists because this is the one part of the app whose defects are
/// **intermittent and invisible**: a dot that is missing looks exactly like a
/// session that really is idle, and by the time anyone thinks to look, the
/// moment is gone. There is a one-shot probe next door
/// (`claude_sessions::the_detector_on_a_real_session`), and it answers about
/// one surface at one instant, which is the wrong shape for a fault nobody can
/// reproduce on demand. This says, every two seconds and for every surface,
/// what each source answered and which one decided - so the report becomes a
/// log line instead of a screenshot.
pub(crate) const TRACE: &str = "splitlane::agent_state";

/// What one pass learned about a surface: the state to show, and the baseline
/// to keep for the next pass.
struct StateReading {
    thread_id: u64,
    state: Option<AgentState>,
    /// Echoed back from the target so the deposit phase - which runs on the
    /// main thread and owns the previous values - can compare the two.
    output_generation: u64,
    /// A freshly taken baseline, present only when this pass saw the turn end.
    /// `None` means "keep whatever is already stored" - never "forget it".
    baseline: Option<crate::process_tree::WorkerBaseline>,
    /// A session id the agent's own status file reported for this surface that
    /// is **not** the one Splitlane recorded, and whose transcript exists in
    /// this surface's project. `None` for every ordinary pass.
    ///
    /// A **proposal**, not a decision: see [`crate::claude_pid_state::session_for`]
    /// for what makes it necessary and `apply_agent_states` for why it takes two
    /// passes to act on.
    proposed_session: Option<String>,
    /// The file's length and the newest turn end it records, when this pass
    /// read them. `None` means the marker was not read - no reader for this
    /// agent, or a file that has not changed - and keeps what is known.
    turn_end: Option<TailRead>,
    /// The agent's own status says its turn is over with a background command
    /// still alive. `false` from every source that cannot say.
    background_shell: bool,
    /// What the agent's own status says it is waiting for, when the state is
    /// a wait and the source gives words for it. Only the status file does.
    waiting_for: Option<String>,
    /// The question itself, read from the agent's transcript while the state
    /// is a wait: the call it is waiting on. See [`crate::claude_question`].
    question: Option<String>,
    /// Echoed back from the target, like the output count.
    text_entry: TextEntry,
    /// The agent's own process was found under the pane by this pass.
    agent_found: bool,
}

/// What one read of a session file's tail told the pass, beyond the state.
#[derive(Debug, Clone)]
struct TailRead {
    /// The file's length at the read, so an unchanged file is not parsed again.
    len: u64,
    /// The newest turn end the file records.
    end: Option<crate::rail_state::TurnEnd>,
    /// Background commands started and not yet reported finished.
    background_shells: usize,
    /// A compaction stands after the newest turn record.
    compacted_after_turn: bool,
}

/// The agent's own turn-end marker, read out of turn for a surface whose state
/// came from somewhere other than its transcript.
///
/// Claude Code's status file answers first and the transcript is then not read
/// at all, so the marker has to be fetched separately. Only when the status
/// says the turn is over - a marker cannot matter before that - and only when
/// the file has grown since the last read.
fn read_turn_end(
    state_file: Option<&crate::agent_sessions::StateFile>,
    known_len: Option<u64>,
    now: i64,
) -> Option<TailRead> {
    let state_file = state_file?;
    let Some(len) = state_file_len(state_file) else {
        // Not written yet: a session nothing has been sent to. That is a look
        // at the file all the same, and the one that lets its first turn be
        // counted rather than taken for history.
        return (known_len != Some(0)).then_some(TailRead {
            len: 0,
            end: None,
            background_shells: 0,
            compacted_after_turn: false,
        });
    };
    if known_len == Some(len) {
        return None;
    }
    let probe = match state_file {
        crate::agent_sessions::StateFile::Claude(path) => {
            crate::claude_sessions::probe_state_from_tail(path, now)
        }
        crate::agent_sessions::StateFile::Codex(path) => {
            crate::codex_state::probe_state_from_tail(path, now)
        }
    }?;
    // This is only asked once the status says the turn is over. A prompt
    // that nothing followed is then a turn that ended with no record at all:
    // stopped before the first token, with the prompt put back on the input
    // line. It is given an end of its own, so the stop is counted as one and
    // not announced as an answer.
    let end = match probe.unanswered_prompt {
        Some(marker) => Some(crate::rail_state::TurnEnd {
            marker,
            failed: false,
            interrupted: true,
            prompt_returned: true,
        }),
        None => probe.last_turn_end,
    };
    Some(TailRead {
        len,
        end,
        background_shells: probe.background_shells,
        compacted_after_turn: probe.compacted_after_turn,
    })
}

fn state_file_len(state_file: &crate::agent_sessions::StateFile) -> Option<u64> {
    let (crate::agent_sessions::StateFile::Claude(path)
    | crate::agent_sessions::StateFile::Codex(path)) = state_file;
    std::fs::metadata(path).ok().map(|meta| meta.len())
}

impl SplitlaneApp {
    /// Start the state pass. Called once, from bootstrap.
    pub(crate) fn spawn_agent_state_pass(&self, cx: &mut gpui::Context<Self>) {
        cx.spawn(
            async |this: gpui::WeakEntity<Self>, cx: &mut gpui::AsyncApp| {
                smol::Timer::after(FIRST_DELAY).await;
                loop {
                    let targets = cx.update(|cx| {
                        this.update(cx, |app: &mut Self, cx: &mut gpui::Context<Self>| {
                            app.note_running_agents(cx);
                            let targets = app.agent_state_targets(None, cx);
                            // This is the one place that sees every surface at
                            // once, so it is the one place that can free a
                            // baseline whose surface is gone. A stale baseline
                            // is harmless - its root identity would no longer
                            // match - but it would never be freed.
                            //
                            // Keyed on the surface still **existing**, not on it
                            // being in this pass's targets: a transcript that is
                            // briefly unreadable drops a surface from the target
                            // list for one pass, and forgetting its baseline
                            // there would cost it the worker signal until its
                            // next finished turn for no reason at all.
                            let live: std::collections::HashSet<u64> = app
                                .workspaces
                                .iter()
                                .flat_map(|container| container.threads.iter().map(|t| t.id))
                                .collect();
                            app.worker_baselines.retain(|id, _| live.contains(id));
                            app.pty_flow.retain(|id, _| live.contains(id));
                            app.proposed_sessions.retain(|id, _| live.contains(id));
                            app.turn_ends.retain(|id, _| live.contains(id));
                            // And the one place that can take `starting` off a
                            // surface this pass cannot even look at.
                            //
                            // `agent_state_targets` skips a surface whose PTY
                            // has not spawned (`pty_child == 0`), and a
                            // restored container that is not the active one is
                            // never rendered, so its views never promote and
                            // its launch commands sit in `pending_input`. The
                            // word then had no source that could ever end it:
                            // shipped, and found on a restored second project
                            // still wearing the ring minutes later.
                            //
                            // Taking it down here rather than teaching the
                            // target list to include those surfaces is the
                            // honest direction: a pane we cannot look at is one
                            // we cannot claim anything about, and `starting` is
                            // a claim. `idle` claims less.
                            let watched: std::collections::HashSet<u64> =
                                targets.iter().map(|target| target.thread_id).collect();
                            let mut withdrew = false;
                            for thread in app
                                .workspaces
                                .iter_mut()
                                .flat_map(|container| container.threads.iter_mut())
                            {
                                withdrew |= withdraw_starting_if_unwatched(thread, &watched);
                            }
                            if withdrew {
                                cx.notify();
                                app.publish_rail_changes(cx);
                            }
                            targets
                        })
                    });
                    let Ok(targets) = targets else {
                        break;
                    };
                    if !targets.is_empty() {
                        let read = smol::unblock(move || read_states(targets)).await;
                        let applied = cx.update(|cx| {
                            this.update(cx, |app: &mut Self, cx: &mut gpui::Context<Self>| {
                                app.apply_agent_states(read, cx);
                            })
                        });
                        if applied.is_err() {
                            break;
                        }
                    }
                    // Shells are read on the same beat, from a table of their
                    // own: the agents' read above is ordered against their
                    // transcripts, and nothing here may move it.
                    if !Self::run_census_pass(&this, cx).await {
                        break;
                    }
                    smol::Timer::after(INTERVAL).await;
                }
            },
        )
        .detach();
    }

    /// Re-read one surface's state now, rather than on the next tick.
    ///
    /// This is the hook's job after this change: it no longer says what the
    /// state **is**, it says that the state has probably just moved. A frame
    /// arriving for a surface the detector owns lands here, the file is read
    /// out of turn, and the answer is still the file's. The hook contour going
    /// away therefore costs latency and nothing else - at worst the next tick
    /// finds the same thing two seconds later.
    pub(crate) fn accelerate_agent_state(&mut self, thread_id: u64, cx: &mut gpui::Context<Self>) {
        // One in flight per surface. `PreToolUse` fires before **every** tool
        // call, so an agent working through a turn asks for a re-read a few
        // times a second, and each one is a 512 KB tail parse of the same file.
        // Without this they pile up, all reading the same bytes and all racing
        // to deposit them. A frame that arrives while a read is in flight loses
        // nothing: that read has not happened yet.
        if !self.agent_state_reading.insert(thread_id) {
            return;
        }
        let targets = self.agent_state_targets(Some(thread_id), cx);
        if targets.is_empty() {
            self.agent_state_reading.remove(&thread_id);
            return;
        }
        cx.spawn(
            async move |this: gpui::WeakEntity<Self>, cx: &mut gpui::AsyncApp| {
                let read = smol::unblock(move || read_states(targets)).await;
                let _ = cx.update(|cx| {
                    this.update(cx, |app: &mut Self, cx: &mut gpui::Context<Self>| {
                        app.agent_state_reading.remove(&thread_id);
                        app.apply_agent_states(read, cx);
                    })
                });
            },
        )
        .detach();
    }

    /// Stamp every surface that has a running terminal behind it, so that a
    /// surface closed later is known to have been alive until about now.
    fn note_running_agents(&mut self, cx: &gpui::App) {
        let mut running = std::collections::HashMap::new();
        self.each_agent_terminal(cx, &mut |view| {
            if let Some(thread_id) = view.agent_thread_id
                && view.terminal.child_pid != 0
            {
                running.insert(thread_id, view.terminal.detected_agent.is_some());
            }
        });
        let now = crate::project::now_unix_secs();
        for thread in self
            .workspaces
            .iter_mut()
            .flat_map(|container| container.threads.iter_mut())
        {
            match running.get(&thread.id) {
                Some(&agent_found) => {
                    thread.agent_seen_secs = Some(now);
                    thread.shell_runs_agent = agent_found;
                }
                None => thread.shell_runs_agent = false,
            }
        }
    }

    /// Every terminal view that may hold an agent: the ones in panes first,
    /// then the ones the surface cache holds, in id order so that what a
    /// pass reads does not depend on the map's iteration.
    pub(crate) fn each_agent_terminal(
        &self,
        cx: &gpui::App,
        visit: &mut dyn FnMut(&crate::terminal::view::TerminalView),
    ) {
        for container in &self.workspaces {
            let Some(root) = container.root.as_ref() else {
                continue;
            };
            for pane in root.collect_leaves() {
                for tab in &pane.read(cx).tabs {
                    if let Some(view) = tab.as_terminal() {
                        visit(view.read(cx));
                    }
                }
            }
        }
        let mut cached: Vec<_> = self.agents_view.agents_terminal_view_cache.iter().collect();
        cached.sort_unstable_by_key(|(thread_id, _)| **thread_id);
        for (_, view) in cached {
            visit(view.read(cx));
        }
    }

    /// Every mounted agent surface the detector can read, across every
    /// container - or just `only`, when one frame asked about one surface.
    ///
    /// The boundary used to be the two things the **rule** needs: a state file
    /// this build knows how to read (`agent_sessions::state_file_for` decides
    /// that - Claude Code and Codex today) and a live PTY. That excluded the
    /// other agents from the pass entirely, which was right while every source
    /// needed a file.
    ///
    /// The third source needs no file - only the pane's own output counter - so
    /// the boundary is now **a live PTY plus a CLI bound to the surface**. A
    /// surface with no readable transcript still arrives here; it simply gets
    /// no answer from the first two sources, which is what `transcript: None`
    /// says downstream.
    ///
    /// **`terminal_agent.is_some()` is load-bearing and was not needed before.**
    /// A bare shell is a thread with a PTY like any other, and it used to be
    /// excluded for free, because `state_file_for` answers `None` for one.
    /// Widening the boundary to "a live PTY" let shells in, and the third
    /// source would have put a spinner on a shell row for every `ls` - a
    /// statement about the wrong kind of object, and one that reaches the
    /// attention queue and `⌥⇥` through `Thread::status` like any other. The
    /// rail owes three answers about **agents**.
    ///
    /// **A surface that is not in a pane is read too**: the views the surface
    /// cache holds are walked after the panes and merged by surface id. A
    /// session pushed out of its pane keeps its PTY and its row, and the pass
    /// that stopped visiting it left its status standing with nobody to end
    /// it. The case is in `docs/internals/agent-state-and-the-rail.md`.
    fn agent_state_targets(&self, only: Option<u64>, cx: &gpui::App) -> Vec<StateTarget> {
        let mut seen = std::collections::HashSet::new();
        let mut targets = Vec::new();
        // Built over every surface rather than this pass's targets: a pass
        // asked about one surface still has to know who else could own a
        // rollout, and which ones are spoken for.
        // A closed session keeps its row and has no process to own anything.
        let mut running = std::collections::HashSet::new();
        self.each_agent_terminal(cx, &mut |view| {
            if let Some(thread_id) = view.agent_thread_id
                && view.terminal.child_pid != 0
            {
                running.insert(thread_id);
            }
        });
        let codex_threads = || {
            self.workspaces
                .iter()
                .flat_map(|container| container.threads.iter())
                .filter(|t| t.terminal_agent == Some(crate::agent_launcher::TerminalAgent::Codex))
        };
        let codex_taken: std::sync::Arc<std::collections::HashSet<String>> = std::sync::Arc::new(
            codex_threads()
                .filter_map(|t| t.session_id.clone())
                .collect(),
        );
        let codex_claim_of = |thread: &crate::project::Thread| {
            if thread.terminal_agent != Some(crate::agent_launcher::TerminalAgent::Codex)
                || thread.session_id.is_some()
            {
                return None;
            }
            Some(crate::codex_state::LaunchClaim {
                launched_secs: thread.launched_at_secs?,
                rivals: codex_threads()
                    .filter(|other| {
                        other.id != thread.id
                            && other.session_id.is_none()
                            && crate::agent_sessions::cwd_matches(&other.cwd, &thread.cwd)
                    })
                    .filter_map(|other| {
                        let alive = running.contains(&other.id);
                        Some(crate::codex_state::RivalSpan {
                            // A running one whose launch nobody stamped is
                            // taken to have been there all along.
                            from_secs: match other.launched_at_secs {
                                Some(launched) => launched,
                                None if alive => 0,
                                // Restored and not launched in this run.
                                None => return None,
                            },
                            until_secs: if alive {
                                i64::MAX
                            } else {
                                // Closed, or made a moment ago and not yet
                                // seen by a pass.
                                other
                                    .agent_seen_secs
                                    .or(other.launched_at_secs)
                                    .map_or(i64::MAX, |seen| seen + RIVAL_GRACE_SECS)
                            },
                        })
                    })
                    .collect(),
                input_sent_secs: None,
                taken: codex_taken.clone(),
            })
        };
        let mut consider = |view: &crate::terminal::view::TerminalView| {
            let Some(thread_id) = view.agent_thread_id else {
                return;
            };
            if only.is_some_and(|wanted| wanted != thread_id) {
                return;
            }
            if seen.contains(&thread_id) {
                return;
            }
            let pty_child = view.terminal.child_pid;
            if pty_child == 0 {
                return;
            }
            // Ids come from one process-wide counter, so the first record
            // with this id is the only one, whichever container holds it.
            let Some(thread) = self
                .workspaces
                .iter()
                .flat_map(|container| container.threads.iter())
                .find(|t| t.id == thread_id && t.terminal_agent.is_some())
            else {
                return;
            };
            // Marked only now: a view with no PTY must not stand in the way
            // of a live one for the same surface met later in the walk.
            seen.insert(thread_id);
            targets.push(StateTarget {
                thread_id,
                state_file: crate::agent_sessions::state_file_for(thread),
                pty_child,
                baseline: self.worker_baselines.get(&thread_id).cloned(),
                session_id: thread.session_id.clone(),
                output_generation: view.terminal.output_generation,
                text_entry: TextEntry::from_modes(view.terminal.session_backend().modes()),
                cwd: thread.cwd.clone(),
                codex_claim: codex_claim_of(thread).map(|claim| crate::codex_state::LaunchClaim {
                    input_sent_secs: view.terminal.input_sent_at_secs(),
                    ..claim
                }),
                reads_status_file: thread.terminal_agent
                    == Some(crate::agent_launcher::TerminalAgent::ClaudeCode),
                turn_end_len: self
                    .turn_ends
                    .get(&thread_id)
                    .and_then(|watch| watch.file_len),
                reported: log::log_enabled!(target: TRACE, log::Level::Debug)
                    .then(|| {
                        view.terminal
                            .program_status
                            .lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner)
                            .take_for_trace()
                    })
                    .flatten(),
                label: log::log_enabled!(target: TRACE, log::Level::Debug)
                    .then(|| thread.title.clone()),
            });
        };
        self.each_agent_terminal(cx, &mut consider);
        targets
    }

    /// Deposit one pass's readings, taken at `read_at`.
    ///
    /// `None` for a surface means the detector had nothing to say about it this
    /// time - an unreadable or not-yet-written transcript. Two things follow
    /// from that, and the second is the one worth writing down.
    ///
    /// Ownership of the status goes back to the hook until the file speaks
    /// again. And the detector **withdraws** whatever it last said, because a
    /// claim that somebody is being kept waiting has to be renewed by evidence:
    /// left standing, a `WaitingForInput` written just before a transcript
    /// became unreadable would sit in the rail for ever, with nothing behind
    /// it and no hook frame coming to replace it. Withdrawing means `Idle`,
    /// which is the state that draws nothing and claims nothing - not
    /// `Thinking`, which would claim work.
    ///
    /// `read_at` is when the reading was **taken**, and an older reading never
    /// lands on top of a newer one. Two readers write here - the periodic pass
    /// and the hook's out-of-turn re-read - and they can finish out of order,
    /// which without this would let a stale `WaitingForInput` overwrite the
    /// answer that had already corrected it.
    fn apply_agent_states(
        &mut self,
        (read_at, read): (std::time::Instant, Vec<StateReading>),
        cx: &mut gpui::Context<Self>,
    ) {
        let mut changed = false;
        // Adoption is the one thing this pass writes that has to outlive the
        // process. Everything else here is a status, which the next pass takes
        // again in two seconds; a session id is what a **restart** resumes, and
        // an unsaved one would put the surface back on the orphaned session the
        // `/clear` left behind - the exact state this fixes, restored from disk.
        let mut adopted_any = false;
        // Runs that ended this pass, collected rather than announced in place:
        // the loop holds a borrow of `self.workspaces`, and the notification
        // wants to ask `self` whether the pane is on screen.
        let mut finished_runs: Vec<FinishedRun> = Vec::new();
        // Every end counted this pass, announced or not, for who began the
        // turn (`note_turn_end`).
        let mut turns_ended: Vec<u64> = Vec::new();
        // Sessions whose input line holds a prompt our own key put back.
        // Cleared after the loop for the same reason.
        let mut returned_prompts: Vec<u64> = Vec::new();
        // Waits the detector is the first to learn of, announced after the
        // loop for the same reason as the finished runs.
        let mut new_waits: Vec<NewWait> = Vec::new();
        for reading in read {
            // A baseline is only ever **replaced**, never cleared from here: a
            // pass that did not see the turn end has learned nothing about the
            // subtree's resting shape, and dropping the stored one would send
            // the worker question back to `Unknown` for no reason.
            if let Some(baseline) = reading.baseline {
                self.worker_baselines.insert(reading.thread_id, baseline);
            }
            let previous = self.pty_flow.get(&reading.thread_id).copied();
            let previous_generation = previous.map(|flow| flow.generation);
            let mut flow = PtyFlow {
                generation: reading.output_generation,
                ours: false,
                still_since: previous
                    .filter(|flow| flow.generation == reading.output_generation)
                    .map_or(read_at, |flow| flow.still_since),
                asking: false,
                agent_found: reading.agent_found,
            };
            for container in &mut self.workspaces {
                if let Some(thread) = container
                    .threads
                    .iter_mut()
                    .find(|t| t.id == reading.thread_id)
                {
                    // **Two passes have to agree before a surface is
                    // re-bound**, and this is the guard that makes reading a
                    // pid-numbered file safe.
                    //
                    // `<pid>.json` is named by pid alone and nothing ever
                    // removes it, so a hard-killed agent leaves one behind; if
                    // that pid is recycled onto *this* pane's agent, the stale
                    // file names a dead session in the very same directory and
                    // every guard in `session_for` passes. The transcript check
                    // does not help - a dead session's transcript is on disk
                    // too. What does is that the window is **transient**: the
                    // live agent writes its own file about two seconds into its
                    // life (measured 27 August), so a stale reading cannot
                    // survive the next pass, while a real `/clear` reports the
                    // same new id for as long as the session lasts.
                    //
                    // A clock comparison was the other candidate and is refused
                    // for the reason `process_tree::ProcId` states: the start
                    // token is deliberately opaque, because comparing a
                    // process's start against a timestamp of ours needs a
                    // shared clock frame that Linux, macOS and Windows do not
                    // give. Agreement needs no frame at all.
                    //
                    // The cost is one more tick - four seconds after a `/clear`
                    // rather than two - against a surface that has been quietly
                    // wrong since the moment it was cleared.
                    let seen_before = self
                        .proposed_sessions
                        .get(&reading.thread_id)
                        .map(String::as_str);
                    if let Some(proposed) = reading.proposed_session.clone()
                        && seen_before == Some(proposed.as_str())
                        && thread.session_id.as_deref() != Some(proposed.as_str())
                    {
                        log::info!(
                            target: TRACE,
                            "#{} follows session {proposed} (was {:?}); two passes agree",
                            reading.thread_id,
                            thread.session_id,
                        );
                        // A Codex session found by its launch was created
                        // after this surface started, so every turn in its
                        // file is this surface's. The file is taken as seen
                        // empty: a first turn short enough to end before the
                        // two passes agreed is then counted, not adopted as
                        // history.
                        if thread.session_id.is_none()
                            && thread.terminal_agent
                                == Some(crate::agent_launcher::TerminalAgent::Codex)
                        {
                            // A watch of its own, not the row's: the row
                            // may have held another session before.
                            let mut watch = crate::rail_state::TurnEndWatch::default();
                            watch.observe(0, None);
                            self.turn_ends.insert(reading.thread_id, watch);
                        }
                        thread.session_id = Some(proposed);
                        // The new session is filed where the agent runs now.
                        thread.transcript_cwd = None;
                        changed = true;
                        adopted_any = true;
                    }
                    // A question this app put to a person on the session's
                    // behalf is not in the agent's own state, which goes on
                    // saying working or idle. While it stands the reading is
                    // taken as a wait, here and not over the status afterwards:
                    // a word rewritten after the fact would be read back next
                    // pass as a run that started and ended.
                    let reading_state =
                        if reading.state.is_some() && self.drive.has_questions(reading.thread_id) {
                            Some(AgentState::WaitingForInput)
                        } else {
                            reading.state.clone()
                        };
                    let state =
                        confirm_run_end(&mut self.run_end_seen_at, thread, read_at, reading_state);
                    // Taken before the deposit moves it: an older reading
                    // must not rewrite what a newer one already said.
                    let stale = thread.detector_read_at.is_some_and(|seen| seen > read_at);
                    let was_waiting =
                        thread.status == crate::project::ThreadStatus::WaitingForInput;
                    changed |= deposit(thread, read_at, state);
                    // The app's own question, while one is up, is the row's
                    // message and is kept by whoever put it there.
                    if !stale && !self.drive.has_questions(reading.thread_id) {
                        let message = waiting_message_after(
                            thread.rail.waiting_message.as_deref(),
                            reading.state.as_ref(),
                            was_waiting,
                            reading.question.as_deref(),
                            reading.waiting_for.as_deref(),
                        );
                        if thread.rail.waiting_message != message {
                            thread.rail.waiting_message = message;
                            changed = true;
                        }
                    }
                    let watch = self.turn_ends.entry(reading.thread_id).or_default();
                    if let Some(tail) = reading.turn_end.clone() {
                        watch.background_shells = tail.background_shells;
                        watch.compacted_after_turn = tail.compacted_after_turn;
                        watch.observe(tail.len, tail.end);
                    }
                    // Asked of what the source read, not of `reading_state`: a
                    // question this app put to a person is announced where it
                    // is put (`notify_drive_question`).
                    if !stale && wait_is_news(thread, reading.state.as_ref()) {
                        new_waits.push(NewWait {
                            thread_id: reading.thread_id,
                            waiting_for: reading.waiting_for.clone(),
                        });
                    }
                    if !stale {
                        // Rewritten from this reading alone. A reading that
                        // could not say - no status file, a process that is
                        // gone, another agent - says zero, which is what
                        // takes the fact down when its source goes away.
                        //
                        // Asked of the word just deposited and not of the
                        // reading: while the end of a run is being held the
                        // row still says `running`, and the fact is a
                        // property of an idle one.
                        let shells = crate::rail_state::background_shell_count(
                            reading.background_shell
                                && thread.status == crate::project::ThreadStatus::Idle,
                            watch.background_shells,
                        );
                        if thread.rail.background_shells != shells {
                            log::debug!(
                                target: TRACE,
                                "#{} background commands alive: {} -> {shells}",
                                reading.thread_id,
                                thread.rail.background_shells,
                            );
                            thread.rail.background_shells = shells;
                            changed = true;
                        }
                    }
                    let was_in_run = self.running_since.contains_key(&reading.thread_id);
                    // After the deposit, not across it: the clock's own
                    // presence says whether this surface was in a run, so the
                    // status before the write is no longer part of the question.
                    // How the file says the newest turn ended, read during
                    // the span the end was held for: an interrupt is written
                    // the moment it happens, three seconds before this.
                    let file_says_interrupted =
                        watch.current.as_ref().is_some_and(|end| end.interrupted);
                    // When the end now deposited was first read. Taken out
                    // only here, so a held end keeps its clock.
                    let ended_at = (thread.status != crate::project::ThreadStatus::Thinking)
                        .then(|| self.run_end_seen_at.remove(&reading.thread_id))
                        .flatten();
                    let ended =
                        run_ended_at(&mut self.running_since, thread, ended_at).map(|run| {
                            FinishedRun {
                                interrupted: file_says_interrupted,
                                ..run
                            }
                        });
                    // **A compaction is not a turn.** Claude Code compacts an
                    // idle session by itself, about 54 minutes after its last
                    // turn, and says `busy` for the minute that takes. The
                    // pass saw a run, and it ended on no turn record of its
                    // own: nothing to announce, count or mark unread, and the
                    // answer standing from the turn before is still the
                    // newest one. Asked once, here, for both the announcement
                    // and the count below.
                    let compaction_run = ended.is_some() && watch.ended_on_compaction();
                    if compaction_run {
                        log::debug!(
                            target: TRACE,
                            "#{} ran while the agent compacted its conversation; not a turn",
                            reading.thread_id,
                        );
                    }
                    let ended = ended.filter(|_| !compaction_run);
                    // A turn that ended with a background command alive is
                    // held instead of announced: the agent may be waiting on
                    // that command and about to carry on. A turn a person
                    // stopped is not held - it is not announced either way.
                    //
                    // Only a command started during this run can be what the
                    // agent is waiting on. One that was already alive the last
                    // time the session sat idle - a dev server from an earlier
                    // turn - would otherwise delay every finish after it.
                    let shells_before = self
                        .shells_at_rest
                        .get(&reading.thread_id)
                        .copied()
                        .unwrap_or(0);
                    match ended {
                        Some(run)
                            if thread.rail.shells_beside_idle(thread.status) > shells_before
                                && !run.interrupted =>
                        {
                            self.shell_waits
                                .insert(reading.thread_id, ShellWait::begin(read_at, run.ran_for));
                        }
                        Some(run) => {
                            self.shell_waits.remove(&reading.thread_id);
                            finished_runs.push(run);
                        }
                        None => {
                            if let Some(wait) = self.shell_waits.get_mut(&reading.thread_id) {
                                match wait.step(
                                    thread.status,
                                    thread.rail.background_shells,
                                    read_at,
                                ) {
                                    ShellWaitStep::Hold => {}
                                    ShellWaitStep::Resume(started) => {
                                        // One run, not two: the clock goes
                                        // back to where the held turn began,
                                        // so the answer that follows a
                                        // ten-minute test run is not a
                                        // four-second run under the floor.
                                        self.running_since.insert(reading.thread_id, started);
                                        self.shell_waits.remove(&reading.thread_id);
                                    }
                                    ShellWaitStep::Announce {
                                        ran_for,
                                        background_shells,
                                    } => {
                                        self.shell_waits.remove(&reading.thread_id);
                                        finished_runs.push(FinishedRun {
                                            thread_id: reading.thread_id,
                                            ran_for,
                                            interrupted: false,
                                            background_shells,
                                        });
                                    }
                                    ShellWaitStep::Drop => {
                                        self.shell_waits.remove(&reading.thread_id);
                                    }
                                }
                            }
                        }
                    }
                    // After the decision above, which compares against what
                    // stood before this run. Left alone while an end is held,
                    // so a run that resumes and ends again is still measured
                    // against the count it started from.
                    if thread.status == crate::project::ThreadStatus::Idle
                        && !self.shell_waits.contains_key(&reading.thread_id)
                    {
                        self.shells_at_rest
                            .insert(reading.thread_id, thread.rail.background_shells);
                    }
                    // **The count of ended runs is taken here, where the run
                    // clock is emptied**, which is also what leads to the
                    // row's unread mark. One decision, so a script waiting on
                    // the count and a person reading the rail cannot disagree
                    // about whether a run ended. The count is wider than the
                    // mark on purpose: the mark is about what somebody has not
                    // looked at, and a run that ended on screen still ended.
                    //
                    // Only where the detector is the one speaking. A surface
                    // the hook owns is counted by the `ai.stop` handler, and
                    // one that only the byte counter speaks for has no turn
                    // boundary to count: its `running` is withdrawn by output
                    // stopping, which says nothing about a turn.
                    let left_run = was_in_run
                        && !compaction_run
                        && !self.running_since.contains_key(&reading.thread_id);
                    let file_says_failed = watch.current.as_ref().is_some_and(|end| end.failed);
                    if left_run
                        && let Some(asked) = self.interrupts_asked.remove(&reading.thread_id)
                        && asked.elapsed() < crate::app::orchestration::INTERRUPT_ASK_STANDS
                        && watch
                            .current
                            .as_ref()
                            .is_some_and(|end| end.prompt_returned)
                    {
                        returned_prompts.push(reading.thread_id);
                    }
                    if thread.detector_read_at.is_some() {
                        let outcome = match thread.status {
                            crate::project::ThreadStatus::Failed => {
                                Some(crate::rail_state::RunOutcome::Failed)
                            }
                            crate::project::ThreadStatus::Idle if file_says_failed => {
                                Some(crate::rail_state::RunOutcome::Failed)
                            }
                            // Read from the same record that keeps the run
                            // from being announced: a turn somebody stopped
                            // is over, and it is not an answer.
                            crate::project::ThreadStatus::Idle if file_says_interrupted => {
                                Some(crate::rail_state::RunOutcome::Interrupted)
                            }
                            crate::project::ThreadStatus::Idle => {
                                Some(crate::rail_state::RunOutcome::Finished)
                            }
                            _ => None,
                        };
                        if left_run && let Some(outcome) = outcome {
                            watch.settle(read_at);
                            thread.rail.record_run_end(outcome);
                            turns_ended.push(reading.thread_id);
                        } else if watch.unseen_turn_ended(thread.status, read_at, RUN_END_CONFIRM)
                            && let Some(outcome) = outcome
                        {
                            // A turn too short for a two-second sample to catch
                            // running. It is counted from the record the agent
                            // wrote, and nothing else follows: no unread mark
                            // and no notification, which stay with runs this
                            // pass watched.
                            log::debug!(
                                target: TRACE,
                                "#{} ended a turn this pass never saw running; counted from its own record",
                                reading.thread_id,
                            );
                            thread.rail.record_run_end(outcome);
                            // Still a turn that ended: it keeps the session in
                            // the Overview's Finished like any other.
                            thread.turn_ended_at = Some(std::time::Instant::now());
                            turns_ended.push(reading.thread_id);
                        }
                    }
                    thread.rail.turn_marker = watch.current.as_ref().map(|end| end.marker.clone());
                    let was_ours = previous.is_some_and(|flow| flow.ours);
                    let before = thread.status;
                    let (moved, ours) = deposit_pty_flow(
                        thread,
                        previous_generation,
                        reading.output_generation,
                        was_ours,
                    );
                    // This source decides from a byte counter, so a wrong
                    // answer from it looks exactly like a right one on screen.
                    // The line says what it saw and why it spoke or did not.
                    log::debug!(
                        target: TRACE,
                        "#{} pty flow {previous_generation:?} -> {}: {before:?} -> {:?} ({})",
                        reading.thread_id,
                        reading.output_generation,
                        thread.status,
                        match pty_flow_outranked_by(thread) {
                            Some(by) => format!("stands down for {by}"),
                            None if ours => "claims it".to_string(),
                            None => "claims nothing".to_string(),
                        },
                    );
                    changed |= moved;
                    flow.ours = ours;
                    // Last, and only where neither of the sources that report
                    // themselves speaks: an agent standing on a question it
                    // asks before it has a file or a hook frame to its name.
                    let still_for = read_at.saturating_duration_since(flow.still_since);
                    let asks = crate::agent_state::asks_before_taking_text(
                        thread.terminal_agent.is_some_and(
                            crate::agent_launcher::TerminalAgent::cursor_marks_text_entry,
                        ),
                        if reading.agent_found {
                            AgentProcess::Found
                        } else {
                            AgentProcess::NotSeen
                        },
                        reading.text_entry,
                        still_for,
                    );
                    let before = thread.status;
                    let (moved, asking) = deposit_terminal_question(
                        thread,
                        asks,
                        previous.is_some_and(|flow| flow.asking),
                    );
                    log::debug!(
                        target: TRACE,
                        "#{} terminal: text entry {:?}, still for {still_for:?}, agent found {}: \
                         {before:?} -> {:?} ({})",
                        reading.thread_id,
                        reading.text_entry,
                        reading.agent_found,
                        thread.status,
                        if asking {
                            "asks before it takes text"
                        } else {
                            "claims nothing"
                        },
                    );
                    if moved && asking {
                        // Announced like any wait this pass is the first to
                        // learn of. There are no words for it: the question
                        // is on the agent's screen and nowhere else.
                        new_waits.push(NewWait {
                            thread_id: reading.thread_id,
                            waiting_for: None,
                        });
                    }
                    changed |= moved;
                    flow.asking = asking;
                }
            }
            self.pty_flow.insert(reading.thread_id, flow);
            match reading.proposed_session {
                Some(proposed) => {
                    self.proposed_sessions.insert(reading.thread_id, proposed);
                }
                // A pass that proposes nothing clears the standing proposal, so
                // agreement means two passes **in a row** and not two passes
                // ever.
                None => {
                    self.proposed_sessions.remove(&reading.thread_id);
                }
            }
        }
        // An entry may not outlive the surface it measures. `run_ended` empties
        // the clock on every transition out of a run, which covers every
        // surface the pass still visits - and a surface **deleted while it was
        // running** is never visited again, so its entry would stand for the
        // life of the process. Cheap: this map holds at most one id per
        // surface currently working.
        self.running_since.retain(|thread_id, _| {
            crate::project::find_surface(&self.workspaces, *thread_id).is_some()
        });
        // Same reason, same place: a surface deleted while its finish was
        // being confirmed is never visited again.
        self.run_end_seen_at.retain(|thread_id, _| {
            crate::project::find_surface(&self.workspaces, *thread_id).is_some()
        });
        self.interrupts_asked.retain(|thread_id, _| {
            crate::project::find_surface(&self.workspaces, *thread_id).is_some()
        });
        self.shell_waits.retain(|thread_id, _| {
            crate::project::find_surface(&self.workspaces, *thread_id).is_some()
        });
        self.shells_at_rest.retain(|thread_id, _| {
            crate::project::find_surface(&self.workspaces, *thread_id).is_some()
        });
        // A session that was closed drives nothing and is driven by nobody.
        {
            let workspaces = &self.workspaces;
            self.drive
                .keep_only(|id| crate::project::find_surface(workspaces, id).is_some());
        }
        self.folded_openers.retain(|thread_id| {
            crate::project::find_surface(&self.workspaces, *thread_id).is_some()
        });
        self.drive_status_before.retain(|thread_id, _| {
            crate::project::find_surface(&self.workspaces, *thread_id).is_some()
        });
        // A question whose session was closed took its row's wait with it.
        let answered_by_closing: Vec<u64> = self
            .drive_status_before
            .keys()
            .filter(|asker| !self.drive.has_questions(**asker))
            .copied()
            .collect();
        for asker in answered_by_closing {
            self.show_drive_questions(asker, cx);
        }
        // Here as well as once a frame: a window nobody is looking at may not
        // draw for a while, and a wait must be dated when it began, not when
        // somebody looked.
        self.observe_status_changes();
        if adopted_any {
            // Debounced and coalesced by `save_session` itself, and reached
            // only when an id actually moved - which is once per `/clear`, not
            // once per pass.
            self.save_session(cx);
        }
        if changed {
            // The waiting chip and `⌥⇥` are built from `Thread::status`
            // (`app::waiting`), so a state the detector found reaches them the
            // same way a hook-reported one does.
            self.sync_attention(cx);
            cx.notify();
        }
        // Before the count is published: a caller waiting on it sends its
        // next text the moment it moves, and that text must find the line
        // empty.
        for thread_id in returned_prompts {
            self.clear_returned_prompt(thread_id, cx);
        }
        for thread_id in turns_ended {
            self.note_turn_end(thread_id, cx);
        }
        for run in finished_runs {
            self.announce_finished_run(run, cx);
        }
        for wait in new_waits {
            self.announce_wait(wait, cx);
        }
        // Unconditionally, not under `changed`: a counted run moves nothing
        // the rail draws, and it is exactly what a waiting script watches.
        self.publish_rail_changes(cx);
        // Every pass, not only one that saw a run end: a line held back for
        // a busy opener goes in on the pass that finds it idle.
        self.flush_opener_tells(cx);
        // A Claude session alive while the limits read said there was no
        // usable login is what signing in inside a pane looks like from here.
        // Floored inside; a no-op whenever the last read succeeded.
        self.refresh_claude_limits_after_agent_pass(cx);
    }

    /// Tell somebody an agent they cannot see is asking them something.
    ///
    /// Called for a wait the detector was the first to learn of
    /// ([`wait_is_news`]); a wait a hook frame already announced never gets
    /// here. The words and the subject are the hook path's own: the same
    /// constructor, the line saying who opened the session, and the sentence
    /// about the opener counted only when the notification was really shown.
    ///
    /// **Not held, and not floored.** The end of a run waits out a span and
    /// needs ten seconds behind it; a wait does neither. A question asked two
    /// seconds into a run is still a question, and a wait reported late is
    /// the one wrong answer this pass may not give.
    fn announce_wait(&mut self, wait: NewWait, cx: &mut gpui::Context<Self>) {
        let Some(thread) = self.thread_by_id(wait.thread_id) else {
            return;
        };
        let Some(agent) = thread.terminal_agent else {
            return;
        };
        if crate::app::agents_sidebar::is_shell_surface(thread) {
            return;
        }
        let title = crate::project::clean_sidebar_title(&thread.title)
            .unwrap_or_else(|| thread.title.clone());
        // The agent's own question when a hook frame brought it, and the
        // status file's shorter word for it otherwise. While this app has a
        // question of its own up, the row's message is that question and
        // not the agent's.
        let message = thread
            .rail
            .waiting_message
            .clone()
            .filter(|_| !self.drive.has_questions(wait.thread_id))
            .or(wait.waiting_for);
        // No container, no notification, as for a finished run.
        let Some(ws_id) = self
            .workspaces
            .iter()
            .find(|ws| ws.threads.iter().any(|thread| thread.id == wait.thread_id))
            .map(|ws| ws.id)
        else {
            return;
        };
        let seen = self.thread_is_seen(wait.thread_id, cx);
        let (subject, explains) =
            self.notification_subject_of_session(ws_id, wait.thread_id, title, true, cx);
        log::debug!(
            target: TRACE,
            "#{} is waiting, and this pass is the first to know: announcing (seen={seen})",
            wait.thread_id,
        );
        let shown = crate::app::ipc_handler::fire_attention_notification(
            agent,
            subject,
            message.as_deref(),
            &self.cached_config,
            seen,
            cx.background_executor().clone(),
        );
        self.opener_was_explained(explains, shown);
    }

    /// Tell somebody a run they could not see has ended.
    ///
    /// **The detector notifies for the surfaces it reads**, and the `ai.stop`
    /// handler stands down for exactly those - the same split, and the same
    /// reason, as `Thread::status` itself. The two channels used to have
    /// different sources: the detector owned the dot and the hook owned the
    /// toast, so a surface whose shim had gone quiet showed a correct status
    /// and announced nothing at all.
    ///
    /// Whether the end is news at all is asked first, in one place
    /// ([`crate::app::orchestration::run_is_news`]); the case for each of its
    /// three conditions is in `docs/internals/agent-state-and-the-rail.md`.
    fn announce_finished_run(&mut self, run: FinishedRun, cx: &mut gpui::Context<Self>) {
        let claim = self.opener_claim(run.thread_id, cx);
        let Some(thread) = self.thread_by_id(run.thread_id) else {
            return;
        };
        let facts = crate::app::orchestration::RunFacts {
            detector_speaks: thread.detector_read_at.is_some(),
            interrupted: run.interrupted,
            last_message_from_opener: claim.last_message_from_opener,
        };
        let news = crate::app::orchestration::run_is_news(facts);
        // A run that is silently not announced looks exactly like a run that
        // never ended, so the decision is traced with what it was made from.
        log::debug!(
            target: TRACE,
            "#{} run ended after {:?}: news={news} ({facts:?}, {claim:?})",
            run.thread_id,
            run.ran_for,
        );
        // What a person is not told, the opener is; and a turn the agent
        // took up by itself is the opener's as well as the person's.
        if facts.detector_speaks
            && !facts.interrupted
            && crate::app::orchestration::opener_is_owed(claim)
        {
            self.tell_opener_of(run.thread_id, cx);
        }
        if !news {
            return;
        }
        let Some(thread) = self.thread_by_id(run.thread_id) else {
            return;
        };
        let Some(agent) = thread.terminal_agent else {
            return;
        };
        // A shell is not a run and has nothing to announce.
        if crate::app::agents_sidebar::is_shell_surface(thread) {
            return;
        }
        let title = crate::project::clean_sidebar_title(&thread.title)
            .unwrap_or_else(|| thread.title.clone());
        let seen = self.thread_is_seen(run.thread_id, cx);
        self.mark_turn_ended(run.thread_id);
        // The **mark** is not bounded by the duration floor and the
        // **notification** is, which is the whole difference between the two
        // channels: a mark on a row costs nobody an interruption, so a four
        // second run that ended out of sight is still news the rail can hold,
        // while a toast about it is the noise that makes people switch the
        // feature off.
        if !seen {
            self.mark_finished_unseen(run.thread_id, cx);
        }
        if !crate::agents::notifications::turn_was_long_enough(Some(run.ran_for)) {
            return;
        }
        // No container, no notification: naming a run without knowing whose
        // it is could name one a private group was keeping out.
        let Some(ws_id) = self
            .workspaces
            .iter()
            .find(|ws| ws.threads.iter().any(|thread| thread.id == run.thread_id))
            .map(|ws| ws.id)
        else {
            return;
        };
        // A turn announced with a command still alive says so, in the words
        // the agent's own status line uses.
        let still_running = shells_still_running(run.background_shells);
        crate::app::ipc_handler::fire_turn_end_notification(
            agent,
            self.notification_subject(ws_id, title, cx),
            still_running.as_deref(),
            &self.cached_config,
            seen,
            cx.background_executor().clone(),
        );
    }
}

/// A run the detector watched end.
pub(crate) struct FinishedRun {
    thread_id: u64,
    /// How long it ran, measured from the first pass that saw it working.
    ///
    /// Never optional: a completion is only reported for a surface this pass
    /// **watched** enter a run, so there is always a clock to read. A run the
    /// detector never saw start is not a run it can say anything about - it
    /// used to report one with no duration, which asserted a completion on the
    /// strength of a single sample.
    ran_for: std::time::Duration,
    /// The agent's own file says the newest turn was stopped by a person.
    /// Filled in by the pass, which is what reads the file.
    interrupted: bool,
    /// Background commands still alive as this is announced. Non-zero only
    /// for a turn that was held for [`SHELL_HOLD`] and whose command outlived
    /// it.
    background_shells: u32,
}

/// The question the rail keeps for a session after a reading of its status
/// file.
///
/// A hook frame brings the agent's words for a wait when it brings any, and
/// for a session whose status file speaks for it the frame usually brings
/// none: every wait such sessions reported had no question on the rail, so a
/// caller told "waiting" had to read the pane to learn what was asked. The
/// call the agent waits on, read from its transcript, is the question and
/// replaces whatever was there; without it, the status file's own words stand
/// in for a question nobody else gave. Leaving the wait takes the question
/// down, so the next wait cannot show this one's.
fn waiting_message_after(
    current: Option<&str>,
    reading: Option<&AgentState>,
    was_waiting: bool,
    question: Option<&str>,
    words: Option<&str>,
) -> Option<String> {
    match reading {
        Some(AgentState::WaitingForInput) => question.or(current).or(words).map(str::to_string),
        Some(_) if was_waiting => None,
        _ => current.map(str::to_string),
    }
}

/// A wait the detector read before any hook frame spoke of it.
struct NewWait {
    thread_id: u64,
    /// The status file's words for the wait, when it gave any.
    waiting_for: Option<String>,
}

/// Whether this reading is the first anybody has heard of a wait, and so the
/// one that announces it. Keeps [`crate::project::Thread::wait_announced`].
///
/// **One question, one notification, whichever source learns first.** A
/// reading of a wait finds either nothing - the detector is first, and
/// announces - or the name a hook frame left, which it takes over without a
/// word: the wait is the same one, and from here its end is the detector's to
/// see. A reading of anything else is the end of a wait the detector was
/// following, and takes its name down so the next question is news again.
///
/// It does not take down a name the **hook** left. That wait is one this
/// source has not seen yet, and a reading taken a moment before the agent
/// wrote `waiting` would otherwise clear it and then announce the same
/// question a pass later. The hook's name comes down on the hook's next
/// frame, which is what ends a wait the detector never saw.
///
/// A pass that could not read (`None`) changes nothing: one missed read in
/// the middle of a wait is not a second question.
fn wait_is_news(thread: &mut crate::project::Thread, read: Option<&AgentState>) -> bool {
    use crate::project::WaitAnnouncedBy;
    match read {
        Some(AgentState::WaitingForInput) => {
            let first = thread.wait_announced.is_none();
            thread.wait_announced = Some(WaitAnnouncedBy::Detector);
            first
        }
        Some(_) => {
            if thread.wait_announced == Some(WaitAnnouncedBy::Detector) {
                thread.wait_announced = None;
            }
            false
        }
        None => false,
    }
}

/// `1 shell still running` / `2 shells still running`, or nothing for none.
fn shells_still_running(count: u32) -> Option<String> {
    match count {
        0 => None,
        1 => Some("1 shell still running".to_string()),
        many => Some(format!("{many} shells still running")),
    }
}

/// A turn that ended while a background command the agent started was still
/// alive, and has not been announced.
///
/// Claude Code's status file says `shell` for two different things: an agent
/// that started a test run and is waiting to carry on after it, and an agent
/// that started a dev server and is done. Nothing the CLI writes tells them
/// apart - the launch record is the same `Bash` call either way (measured on
/// 2.1.294). Announcing the end at once is wrong for the first: the row said
/// `finished`, a notification went out, and a minute later the session was
/// working again. Never announcing it is wrong for the second.
///
/// So the end is held. If the agent wakes, nothing was announced and the run
/// carries on as one run. If the last command ends and the agent stays idle,
/// the end is announced then. And if the command is still alive after
/// [`SHELL_HOLD`], it is announced once, saying a command is still running:
/// that is the dev server, or a run long enough that somebody may want to
/// know the agent is only waiting.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ShellWait {
    /// When the held run began, so a run that resumes keeps its length.
    run_started: std::time::Instant,
    /// How long the turn had run when it ended.
    ran_for: Duration,
    /// When the turn ended and the hold began.
    held_since: std::time::Instant,
    /// When the session was first read idle with no command left alive.
    quiet_since: Option<std::time::Instant>,
}

/// What one reading does to a [`ShellWait`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ShellWaitStep {
    /// Nothing yet.
    Hold,
    /// The agent is working again; the run began at this instant.
    Resume(std::time::Instant),
    /// Tell somebody the turn ended.
    Announce {
        ran_for: Duration,
        background_shells: u32,
    },
    /// The session moved on to something that has its own announcement.
    Drop,
}

impl ShellWait {
    fn begin(at: std::time::Instant, ran_for: Duration) -> Self {
        Self {
            run_started: at.checked_sub(ran_for).unwrap_or(at),
            ran_for,
            held_since: at,
            quiet_since: None,
        }
    }

    fn step(
        &mut self,
        status: crate::project::ThreadStatus,
        background_shells: u32,
        at: std::time::Instant,
    ) -> ShellWaitStep {
        use crate::project::ThreadStatus;
        match status {
            ThreadStatus::Thinking => ShellWaitStep::Resume(self.run_started),
            ThreadStatus::Idle if background_shells == 0 => {
                // The same span a run's end is confirmed over, for the same
                // reason: one reading between a command ending and the agent
                // waking must not be taken for the agent staying idle.
                let first = *self.quiet_since.get_or_insert(at);
                if at.saturating_duration_since(first) < RUN_END_CONFIRM {
                    ShellWaitStep::Hold
                } else {
                    ShellWaitStep::Announce {
                        ran_for: self.ran_for,
                        background_shells: 0,
                    }
                }
            }
            ThreadStatus::Idle => {
                self.quiet_since = None;
                if at.saturating_duration_since(self.held_since) < SHELL_HOLD {
                    ShellWaitStep::Hold
                } else {
                    ShellWaitStep::Announce {
                        ran_for: self.ran_for,
                        background_shells,
                    }
                }
            }
            // Waiting for a person and failing are announced on their own
            // terms, and a relaunch is a new session as far as this goes.
            ThreadStatus::WaitingForInput | ThreadStatus::Failed | ThreadStatus::Starting => {
                ShellWaitStep::Drop
            }
        }
    }
}

/// Maintain the run clock and report a run that just ended.
///
/// One function for both because they are one rule: a surface is in a run while
/// its status is `Thinking`, and the moment that stops being true is both when
/// the clock is read and when it is thrown away. Keeping them apart is how a
/// map like this leaks entries for surfaces that never come back.
///
/// **A run shorter than the pass's own two seconds is not seen at all**, and
/// that is a limit of sampling rather than a rule: the surface goes idle,
/// working, idle between two readings, and `before` is `Idle` both times. It
/// costs a mark on a run nobody could have been waiting on, which is the same
/// run the notification floor would have silenced anyway.
///
/// Only `Thinking` to `Idle` is a completion. "Waiting for you" is the **middle
/// of a run** - it neither ends it nor stops its clock, and it has a
/// notification of its own; `Failed` ends the run and has one too, and
/// announcing a crash as a finish would be the wrong sentence.
///
/// A completion after a permission ask therefore reads `before ==
/// WaitingForInput`, not `Thinking` - which is why the transition test asks
/// only what the status is **now** and lets the clock's presence carry the
/// rest: an entry exists exactly for a surface that has been in a run.
#[cfg(test)]
fn run_ended(
    running_since: &mut std::collections::HashMap<u64, std::time::Instant>,
    thread: &crate::project::Thread,
) -> Option<FinishedRun> {
    run_ended_at(running_since, thread, None)
}

/// [`run_ended`], for a run whose end was first read at `ended_at` and held
/// since.
///
/// The hold is the detector making sure, not the agent working, so it is not
/// part of how long the run took. Counted in, a seven-second turn was
/// announced as ten and crossed the floor a notification waits for.
fn run_ended_at(
    running_since: &mut std::collections::HashMap<u64, std::time::Instant>,
    thread: &crate::project::Thread,
    ended_at: Option<std::time::Instant>,
) -> Option<FinishedRun> {
    use crate::project::ThreadStatus;
    if thread.status == ThreadStatus::Thinking {
        running_since
            .entry(thread.id)
            .or_insert_with(std::time::Instant::now);
        return None;
    }
    // **A permission ask is the middle of a run, not the end of one**, so the
    // clock stands through it. It used to be emptied on every non-`Thinking`
    // status, which measured a run interrupted twice as three separate
    // segments - and three six-second segments of a twenty-four-second run all
    // fall under the floor, so a long run that ended out of sight said nothing.
    //
    // Found by a cross-vendor pass, and the sharpest thing about the finding is
    // that `ai_types::next_turn_started` - the hook path's clock, forty lines of
    // documentation away - already stated the opposite rule in words ("a run,
    // not a turn segment"). Two clocks for one concept, disagreeing, is the
    // defect this project keeps closing.
    if matches!(
        thread.status,
        ThreadStatus::WaitingForInput | ThreadStatus::Starting
    ) {
        return None;
    }
    let started = running_since.remove(&thread.id);
    // `started.is_some()` is the "was in a run" test now that the ask no longer
    // clears it: `before == Thinking` would miss the run that ends straight out
    // of a permission ask, which is the commonest way a long run finishes.
    (started.is_some() && thread.status == ThreadStatus::Idle).then(|| FinishedRun {
        thread_id: thread.id,
        ran_for: started.map_or(std::time::Duration::ZERO, |at| {
            ended_at.map_or_else(|| at.elapsed(), |ended| ended.saturating_duration_since(at))
        }),
        interrupted: false,
        background_shells: 0,
    })
}

/// Hold back a reading that would end a run until it has stayed true for
/// [`RUN_END_CONFIRM`]. Returns the state to deposit.
///
/// **A working agent says "idle" for about a second in the middle of its work,
/// every time a background task ends.** Measured on Claude Code 2.1.270 by
/// logging its own `sessions/<pid>.json`: a background agent keeps the file on
/// `busy` for as long as it runs, and when it finishes the file reads `idle`
/// for 1.2-1.4 s until the main agent, woken by the task's notification, writes
/// `busy` again. The session never stopped working - its TUI shows it working
/// throughout - but a pass that samples inside that window used to read a
/// finished run: the surface was marked `finished`, and a run past the
/// notification floor sent a toast about a session that was still going.
/// With a two-second pass that is roughly every other background task.
///
/// So a run ends on a **span**, not a sample: the first reading that would end
/// it starts a clock and deposits `Thinking` again, and the run ends only once
/// a later reading still says so at least [`RUN_END_CONFIRM`] after the first.
/// Any reading that is not a finish clears the clock. A span rather than "two
/// passes in a row" because the passes are not evenly spaced: a hook frame
/// asks for an out-of-turn re-read (`accelerate_agent_state`), and two readings
/// a few hundred milliseconds apart can both land in the same window.
///
/// Only `Thinking` to `Idle` is held. `WaitingForInput` is a claim that
/// somebody is being kept waiting, and holding it past its truth would put up
/// the one false answer this detector may not give. A reading of `None` is not
/// held either: that is a source going silent, which `deposit` handles as a
/// withdrawal of its own.
///
/// **A turn that ends and another that starts inside the span are one run**,
/// and that is a cost, stated rather than hidden: from here a real finish
/// followed by `busy` within three seconds is indistinguishable from the blip,
/// so the first turn is never announced. The sequences that produce it are a
/// Stop hook that makes the agent continue - which is not a finish anyone is
/// waiting on - and a message the person queued in that session while it ran,
/// which they already know about. Telling those apart from the blip would need
/// a second signal of a new turn; the status file carries none.
///
/// It holds for every source, not only the status file, because the question
/// is the same for all of them - a run does not end on one sample - and the
/// cost, a finish reported a few seconds late, is the same too.
fn confirm_run_end(
    seen_at: &mut std::collections::HashMap<u64, std::time::Instant>,
    thread: &crate::project::Thread,
    read_at: std::time::Instant,
    state: Option<AgentState>,
) -> Option<AgentState> {
    // A reading older than the one already deposited is dropped by `deposit`;
    // it must not start or clear the clock on its way there.
    if thread.detector_read_at.is_some_and(|seen| seen > read_at) {
        return state;
    }
    let ends_a_run = thread.status == crate::project::ThreadStatus::Thinking
        && matches!(state, Some(AgentState::Finished));
    if !ends_a_run {
        seen_at.remove(&thread.id);
        return state;
    }
    let first = *seen_at.entry(thread.id).or_insert(read_at);
    if read_at.saturating_duration_since(first) < RUN_END_CONFIRM {
        log::debug!(
            target: TRACE,
            "#{} reads finished; holding it as working until it stays so for {:?}",
            thread.id,
            RUN_END_CONFIRM,
        );
        return Some(AgentState::Thinking);
    }
    // Left standing: it is when the run ended, which whoever measures the
    // run takes from here. The next reading clears it either way.
    state
}

/// Take `starting` off a surface this pass has no way to look at. `true` when
/// it moved.
///
/// `starting` is the one word set by the launch rather than by a reading, so it
/// is also the one word with no source of its own to end it. Every other status
/// is somebody's claim and is withdrawn by whoever made it; this one has to be
/// withdrawn by the pass that finds it unattended.
///
/// The direction is deliberate: a pane we cannot look at is a pane we cannot
/// claim anything about, and `idle` claims less than `starting` does. The cost
/// is that a surface whose PTY is a few milliseconds from spawning can lose the
/// word before it is seen - which is a missing word rather than a false one.
fn withdraw_starting_if_unwatched(
    thread: &mut crate::project::Thread,
    watched: &std::collections::HashSet<u64>,
) -> bool {
    if thread.status != crate::project::ThreadStatus::Starting || watched.contains(&thread.id) {
        return false;
    }
    thread.status = crate::project::ThreadStatus::Idle;
    true
}

/// Apply one surface's reading to its record. `true` when something moved.
///
/// A free function over one thread because that is the whole of the rule: the
/// caller's loop only finds which record to hand here, and keeping the rule out
/// of that loop is what lets it be tested without a window.
fn deposit(
    thread: &mut crate::project::Thread,
    read_at: std::time::Instant,
    state: Option<AgentState>,
) -> bool {
    if thread.detector_read_at.is_some_and(|seen| seen > read_at) {
        return false;
    }
    let was_owned = thread.detector_read_at.is_some();
    thread.detector_read_at = state.is_some().then_some(read_at);
    let Some(state) = state else {
        // Withdraw - but only what the detector itself put there. A surface it
        // has never spoken for is the hook's, and a pass that could not read a
        // file has no business clearing what the hook said.
        if was_owned && thread.status != crate::project::ThreadStatus::Idle {
            thread.status = crate::project::ThreadStatus::Idle;
            return true;
        }
        return false;
    };
    let status = crate::project::ThreadStatus::from_agent_state(state);
    // `agent_pid` and `agent_proc_start` are deliberately left alone. They are
    // the stale-PID sweep's bookkeeping about the shim, not a statement about
    // the turn, and clearing them here - as the hook path does when it writes
    // `Idle` - would take the sweep's only handle on a killed agent away every
    // time a turn ended normally.
    if thread.status != status {
        thread.status = status;
        return true;
    }
    false
}

/// What the previous pass saw of one surface's PTY output, and whether the
/// status it is looking at was put there by this source.
#[derive(Clone, Copy)]
pub(crate) struct PtyFlow {
    pub(crate) generation: u64,
    /// `true` when the last thing written to `Thread::status` for this surface
    /// came from here. Only what this source wrote does it ever take back -
    /// the same rule `deposit` follows for the detector, and for the same
    /// reason.
    pub(crate) ours: bool,
    /// When the count was last seen to have moved. How long the pane has
    /// printed nothing is measured from here.
    pub(crate) still_since: std::time::Instant,
    /// `true` when the `waiting` on this surface was put up from the state of
    /// the pane's terminal ([`deposit_terminal_question`]). The same rule as
    /// [`Self::ours`]: only what was put up from there is taken back.
    pub(crate) asking: bool,
    /// The agent's own process was under the pane at the last pass. What an
    /// opening prompt waits for where nothing else speaks for the agent.
    pub(crate) agent_found: bool,
}

impl PtyFlow {
    /// The record for a surface whose launch command has just been issued,
    /// with the count the first output is measured against.
    pub(crate) fn at_launch(generation: u64) -> Self {
        Self {
            generation,
            // Not ours: `starting` is the launch's claim, not this source's.
            // All this source does is take it back down.
            ours: false,
            still_since: std::time::Instant::now(),
            asking: false,
            agent_found: false,
        }
    }

    /// What the pane's terminal put on the row, if it was the one to speak.
    pub(crate) fn claim(&self) -> crate::rail_state::TerminalClaim {
        use crate::rail_state::TerminalClaim;
        if self.asking {
            TerminalClaim::Asking
        } else if self.ours {
            TerminalClaim::Running
        } else {
            TerminalClaim::None
        }
    }
}

/// The third source: bytes came out of that PTY, so something in there is
/// running.
///
/// Returns `(status moved, this source owns the status now)`.
///
/// # Why it is ranked last, and how it stays there
///
/// It is the weakest true thing anyone can say about an agent, and the only one
/// available for all sixteen: no vendor has to keep giving it, no file has to
/// exist, and both VT backends already count it for `workspace.up`. What it
/// cannot do is tell *what* is running - the agent, the shell echoing a
/// keystroke, a TUI repainting a clock - so the single word it is allowed is
/// `Thinking`, and it may only say it where nothing better speaks:
///
/// - **the detector outranks it** by `detector_read_at`, which is `Some` for
///   every surface the first two sources answered for;
/// - **the hook outranks it** by [`crate::project::Thread::hook_has_spoken`].
///   That guard is not decoration: the hook writes `Idle` at the end of every
///   turn, and without it this source would contradict that within two seconds
///   and the dot would blink for the whole life of the pane;
/// - **an agent with a reader of its own outranks it from launch**
///   ([`crate::agent_launcher::TerminalAgent::reports_state`]), before that
///   reader has a file to read - see [`pty_flow_outranked_by`];
/// - **and it never overwrites a standing claim.** It writes only over `Idle`,
///   the state that draws nothing.
///
/// # Silence means nothing, deliberately
///
/// A counter that did not advance is not evidence of anything - a person
/// reading output, an agent waiting on a person and an agent that has finished
/// all look identical from here. So the only thing a still counter does is take
/// back what **this** source put up, and it takes it back to `Idle`, which
/// claims nothing. Reading it as "waiting for you" is the negative-signal trap
/// the roadmap names and refuses.
fn deposit_pty_flow(
    thread: &mut crate::project::Thread,
    previous: Option<u64>,
    current: u64,
    was_ours: bool,
) -> (bool, bool) {
    use crate::project::ThreadStatus;

    // **`starting` comes down here, before the ranking, for all sixteen.**
    // The design scopes the word to "from the launch command until the first
    // output from that pane", and this counter is exactly that output - the
    // one signal no vendor has to keep giving us. It is taken down ahead of
    // the rank check because `starting` is not a claim any of the three
    // sources owns: it is the launch's own, and this is the only source
    // guaranteed to run for every agent. Left behind the check it would
    // outlive its truth on a surface whose hook has spoken once and gone
    // quiet - a restored session whose shim is no longer installed.
    //
    // Reaching here means a second pass has run with something to compare
    // against, so the word goes whether the counter moved or not: an agent
    // that printed nothing is not still starting, and `idle` claims less than
    // `starting` does.
    let better_source = pty_flow_outranked_by(thread).is_some();
    if thread.status == ThreadStatus::Starting && previous.is_some() {
        let moved = previous.is_some_and(|previous| current > previous);
        thread.status = if moved && !better_source {
            ThreadStatus::Thinking
        } else {
            ThreadStatus::Idle
        };
        return (true, moved && !better_source);
    }
    if better_source {
        // Something that reports itself speaks for this surface. Stand down -
        // and stop claiming whatever this source last put up, without touching
        // the status, which now belongs to the better source.
        return (false, false);
    }
    // The first pass for a surface has nothing to compare against. A counter is
    // only evidence as a *difference*: its absolute value says how much output
    // a pane has ever produced, which is not a statement about now.
    let Some(previous) = previous else {
        return (false, was_ours);
    };
    if current > previous {
        if thread.status == ThreadStatus::Idle {
            thread.status = ThreadStatus::Thinking;
            return (true, true);
        }
        // Output that keeps coming renews this source's own claim; it is not
        // somebody else's. Disowning it here left a `Thinking` that nothing
        // would ever take back: a CLI that paints its screen across two passes
        // at launch and then waits for a prompt showed as working until a
        // hook first spoke.
        if was_ours && thread.status == ThreadStatus::Thinking {
            return (false, true);
        }
        // Somebody else's claim is standing. Leave it, and do not adopt it.
        return (false, false);
    }
    if was_ours && thread.status == ThreadStatus::Thinking {
        thread.status = ThreadStatus::Idle;
        return (true, false);
    }
    (false, was_ours)
}

/// The fourth source: the agent's interface is up, has no place to type, and
/// has stood still - it is asking something before it will take a prompt.
///
/// `asks` is [`crate::agent_state::asks_before_taking_text`] for this pass.
/// Returns `(status moved, this source owns the status now)`.
///
/// Ranked like [`deposit_pty_flow`], and for the same reasons: it speaks only
/// where neither the detector nor a hook does, it writes only over `Idle`, and
/// it takes back only what it put up. Unlike that source it may say `waiting`,
/// because it does not read silence: a hidden text cursor is something the
/// agent did.
fn deposit_terminal_question(
    thread: &mut crate::project::Thread,
    asks: bool,
    was_ours: bool,
) -> (bool, bool) {
    use crate::project::ThreadStatus;
    if thread.detector_read_at.is_some() || thread.hook_has_spoken {
        // The status is a better source's now, whatever stood here before.
        return (false, false);
    }
    if asks {
        if thread.status == ThreadStatus::Idle {
            thread.status = ThreadStatus::WaitingForInput;
            return (true, true);
        }
        return (
            false,
            was_ours && thread.status == ThreadStatus::WaitingForInput,
        );
    }
    if was_ours && thread.status == ThreadStatus::WaitingForInput {
        thread.status = ThreadStatus::Idle;
        return (true, false);
    }
    (false, false)
}

/// Who speaks for this surface instead of the PTY-flow source, or `None` when
/// nobody does and the byte counter may claim `Thinking`.
///
/// **An agent with a state reader of its own is never this source's to
/// claim**, even before its reader has anything to read: until its first turn
/// it is idle by definition, and the first turn writes the record the reader
/// reads. A repainting idle prompt (Codex 0.158 animates one) is otherwise
/// indistinguishable from work. The reasoning and its price are in
/// `docs/internals/agent-state-and-the-rail.md`.
fn pty_flow_outranked_by(thread: &crate::project::Thread) -> Option<&'static str> {
    if thread.detector_read_at.is_some() {
        Some("the detector")
    } else if thread.hook_has_spoken {
        Some("the hook")
    } else if thread
        .terminal_agent
        .is_some_and(crate::agent_launcher::TerminalAgent::reports_state)
    {
        Some("its own state reader")
    } else {
        None
    }
}

/// The blocking half: one process snapshot, then one bounded tail read per
/// surface.
///
/// The snapshot is taken once for the whole pass rather than once per surface,
/// because every platform answers "who are this pid's children" by enumerating
/// - so per-surface asking would repeat the walk for every pane on screen.
fn read_states(mut targets: Vec<StateTarget>) -> (std::time::Instant, Vec<StateReading>) {
    // Stamped before the reads rather than after, so a slow pass is ordered by
    // the state of the world it saw and not by when it happened to finish.
    let read_at = std::time::Instant::now();
    // Taken out before the sources are asked, so that nothing below can come
    // to depend on it; it meets their answer again only in the trace.
    let reported: Vec<_> = targets
        .iter_mut()
        .filter_map(|target| {
            let reported = target.reported.take()?;
            Some((target.thread_id, target.label.clone(), reported))
        })
        .collect();
    // **Taken before the transcripts, and that order is load-bearing.** The
    // baseline below is only allowed to be taken when the tail says the turn is
    // over, and the tail is read *after* this. Calls are only ever added to a
    // transcript, so a tail with nothing open means nothing was open at this
    // instant either - which is what stops a running command's worker from
    // being absorbed into the baseline as furniture and hidden for the rest of
    // the session. Swapping these two lines would open exactly that hole.
    let snapshot = crate::process_tree::ProcessSnapshot::capture();
    // The directory this build staged its shim binaries into, which is what
    // identifies our own process in a chain that otherwise has two processes
    // with the same name. Canonicalised because the executable path the kernel
    // reports is resolved (`/tmp` is `/private/tmp` on macOS) and a
    // `starts_with` between an unresolved and a resolved path silently never
    // matches - which would look exactly like "this platform cannot answer".
    let shim_dir = crate::ai_hooks::extract::ensure_binaries_extracted()
        .ok()
        .map(|dir| dir.canonicalize().unwrap_or(dir));
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs() as i64);
    // The Codex store is read once for the pass, and only when a surface
    // has to look for its session in it.
    let earliest_codex_launch = targets
        .iter()
        .filter_map(|target| target.codex_claim.as_ref())
        .map(|claim| claim.launched_secs)
        .min();
    let codex_heads = std::cell::OnceCell::new();
    let states = targets
        .into_iter()
        .map(|target| {
            // The agent's real pid, resolved from this pass's snapshot. Both
            // sources below need it, and resolving it here rather than twice is
            // also what makes the status file safe to read: this module never
            // touches a pid that a live process table did not just hand it.
            let agent_pid = match (&snapshot, &shim_dir) {
                (Some(snapshot), Some(shim_dir)) => {
                    crate::process_tree::agent_under_pty(snapshot, target.pty_child, shim_dir)
                }
                _ => None,
            };

            // **First source: what the agent says about itself.**
            //
            // Asked before the transcript, and that order is the point. The
            // rule below infers a wait from a call left open in the file, and
            // on Claude Code 2.1.246 a `Bash` permission ask writes *nothing*
            // to the file until after the person answers - so the rule cannot
            // see the single most common way an agent waits for you. The status
            // file says `waiting` while that prompt is on screen. Measured
            // 27 August.
            //
            // Silence here is not an answer: a missing file, a file with no
            // `status` (an IDE-entrypoint session), a word this build does not
            // know, or a file naming another session all fall through to the
            // rule, which is exactly where this surface was before.
            let named = || target.label.as_deref().unwrap_or("?");

            // **Has this surface's session been renamed under us?** `/clear`
            // mints a new uuid and a new transcript, and from that moment every
            // reader still pointed at the old id is reading a file that will
            // never grow again. Asked before either source, because both of
            // them are what goes wrong.
            //
            // Three things have to agree before anything moves: the pid was
            // resolved under this pane's own PTY child, the status file says it
            // is running in this surface's directory, and the session it names
            // has a transcript in that directory's project. Any one of them
            // missing leaves the surface exactly as it was.
            let reported = agent_pid
                .filter(|_| target.reads_status_file)
                .and_then(|pid| crate::claude_pid_state::session_for(pid, &target.cwd));
            let proposed_session = reported
                .filter(|id| Some(id.as_str()) != target.session_id.as_deref())
                .filter(|id| {
                    // A live session has a transcript. This does not defend
                    // against a **stale** file - a dead session's transcript is
                    // on disk too - which is what the two-pass agreement in
                    // `apply_agent_states` is for; it defends against composing
                    // a path to a file that is not there at all.
                    let exists = crate::claude_sessions::session_file_exists(&target.cwd, id);
                    if !exists {
                        // The refusals are where an invisible fault will live,
                        // so they are as loud as the success. A surface that
                        // silently stays on a dead transcript reports `idle`
                        // for ever with nothing anywhere to say why.
                        log::debug!(
                            target: TRACE,
                            "{} (#{}) reports session {id}, but no transcript for it \
                             under {} - not following",
                            named(),
                            target.thread_id,
                            target.cwd,
                        );
                    }
                    exists
                });
            // A Codex surface nothing has named a session for looks for the
            // rollout that can only be its own. A proposal like the one
            // above, and adopted the same way: by two passes agreeing.
            let proposed_session = proposed_session.or_else(|| {
                let claim = target.codex_claim.as_ref()?;
                let heads = codex_heads.get_or_init(|| {
                    crate::codex_state::heads_since(earliest_codex_launch.unwrap_or(i64::MAX))
                });
                crate::codex_state::rollout_for_launch(&target.cwd, claim, heads)
            });
            if let Some(proposed) = proposed_session.as_deref() {
                log::debug!(
                    target: TRACE,
                    "{} (#{}) reports session {proposed}, not {:?} - proposing to follow it",
                    named(),
                    target.thread_id,
                    target.session_id,
                );
            }

            if let Some(pid) = agent_pid
                && let Some(crate::claude_pid_state::StatusReading {
                    state,
                    background_shell,
                    waiting_for,
                }) = crate::claude_pid_state::state_for(pid, target.session_id.as_deref())
            {
                log::debug!(
                    target: TRACE,
                    "{} (#{}) pty={} agent={pid} -> status file says {state:?}{}",
                    named(),
                    target.thread_id,
                    target.pty_child,
                    if background_shell {
                        ", with a background command alive"
                    } else {
                        ""
                    },
                );
                // The baseline is still refreshed at the end of a turn, so the
                // rule stays warm and correct for the day this file stops
                // answering - a CLI release that drops the field must degrade
                // to the old behaviour, not to a stale one.
                let baseline = (state == AgentState::Finished)
                    .then(|| {
                        snapshot.as_ref().and_then(|snapshot| {
                            crate::process_tree::WorkerBaseline::take(snapshot, target.pty_child)
                        })
                    })
                    .flatten();
                let turn_end = (state == AgentState::Finished)
                    .then(|| read_turn_end(target.state_file.as_ref(), target.turn_end_len, now))
                    .flatten();
                // Read here, off the main thread, so the question is on the
                // rail in the same pass that says the session waits: a
                // `wait` returns on that pass and reports it.
                let question = match (&state, target.state_file.as_ref()) {
                    (
                        AgentState::WaitingForInput,
                        Some(crate::agent_sessions::StateFile::Claude(path)),
                    ) => crate::claude_question::pending_question(path),
                    _ => None,
                };
                return StateReading {
                    thread_id: target.thread_id,
                    state: Some(state),
                    output_generation: target.output_generation,
                    baseline,
                    proposed_session,
                    turn_end,
                    background_shell,
                    waiting_for,
                    question,
                    text_entry: target.text_entry,
                    agent_found: true,
                };
            }

            // Second source: the rule, over the transcript plus the process.
            //
            // A surface whose agent this build has no reader for stops here.
            // It is not reported wrongly - it is not reported by these two
            // sources at all, and the deposit phase's third source is what
            // speaks for it.
            let Some(state_file) = target.state_file.as_ref() else {
                log::debug!(
                    target: TRACE,
                    "{} (#{}) pty={} agent={agent_pid:?} -> no reader for this agent, \
                     the hook speaks for it",
                    named(),
                    target.thread_id,
                    target.pty_child,
                );
                return StateReading {
                    thread_id: target.thread_id,
                    state: None,
                    output_generation: target.output_generation,
                    baseline: None,
                    proposed_session,
                    turn_end: None,
                    background_shell: false,
                    waiting_for: None,
                    question: None,
                    text_entry: target.text_entry,
                    agent_found: agent_pid.is_some(),
                };
            };
            // Each agent's own reader, over its own file's shape. What comes
            // back is the same `TranscriptProbe` either way - the rule below is
            // agent-neutral, and each reader is what makes it so by stating the
            // execution kind of every call it reports.
            let probe = match state_file {
                crate::agent_sessions::StateFile::Claude(path) => {
                    crate::claude_sessions::probe_state_from_tail(path, now)
                }
                crate::agent_sessions::StateFile::Codex(path) => {
                    crate::codex_state::probe_state_from_tail(path, now)
                }
            };
            let Some(probe) = probe else {
                log::debug!(
                    target: TRACE,
                    "{} (#{}) pty={} agent={agent_pid:?} -> transcript {state_file:?} \
                     unreadable or empty; the detector withdraws what it last said",
                    named(),
                    target.thread_id,
                    target.pty_child,
                );
                return StateReading {
                    thread_id: target.thread_id,
                    state: None,
                    output_generation: target.output_generation,
                    baseline: None,
                    proposed_session,
                    turn_end: None,
                    background_shell: false,
                    waiting_for: None,
                    question: None,
                    text_entry: target.text_entry,
                    agent_found: agent_pid.is_some(),
                };
            };
            let (agent, worker) = match (&snapshot, &shim_dir) {
                (Some(snapshot), Some(_shim_dir)) => {
                    // The shim resolution is kept, but for what it **refuses**
                    // rather than for the pid it returns. It answers `None`
                    // whenever the chain is not the measured shape - no shim,
                    // two of them, or a shim without exactly one child - and
                    // that last case is what a **dead agent** looks like. A
                    // dead agent leaves its transcript frozen with a call still
                    // open, and reporting a person waiting on that is a claim
                    // about a session that is gone.
                    //
                    // That refusal used to be carried as `Worker::Unknown`, and
                    // it did not defend what it was written to defend: only the
                    // `Spawns` arm demands `Absent`, so `Instant` accepted the
                    // `Unknown` and reported waiting anyway. Measured live on
                    // 27 August with a `Write` ask and a SIGKILLed agent.
                    // The fact now travels as itself.
                    if agent_pid.is_none() {
                        (AgentProcess::NotSeen, Worker::Unknown)
                    } else {
                        (
                            AgentProcess::Found,
                            crate::process_tree::worker_against(
                                snapshot,
                                target.baseline.as_ref(),
                                target.pty_child,
                            ),
                        )
                    }
                }
                // Not asked, which the rule reads as no evidence - never as
                // "no worker", which is the reading that would claim a person
                // is being kept waiting.
                _ => (AgentProcess::NotSeen, Worker::Unknown),
            };
            let state = classify(&probe, worker, agent);
            log::debug!(
                target: TRACE,
                "{} (#{}) pty={} agent={agent_pid:?}/{agent:?} worker={worker:?} \
                 calls={} turn={:?} errored={} incomplete={} -> rule says {state:?}",
                named(),
                target.thread_id,
                target.pty_child,
                probe
                    .open_calls
                    .iter()
                    .map(|call| format!("{}@{:?}", call.name, call.age))
                    .collect::<Vec<_>>()
                    .join(","),
                probe.open_turn,
                probe.errored,
                probe.incomplete,
            );
            // The turn is over exactly when the file has nothing in flight, so
            // this is where the subtree's resting shape can be read - and it is
            // re-read at the end of **every** turn rather than once, which is
            // what lets a restarted agent, a respawned MCP server or a new
            // wrapper be absorbed instead of counting as a worker for ever.
            //
            // **That sentence is the condition now.** It used to be spelled
            // `state == Finished`, which was the same thing only by accident:
            // the one way to reach `Finished` was an empty set of open calls.
            // Since the trust horizon started filtering expired calls out of
            // that set, a file frozen with an ancient call reaches `Finished`
            // too - and taking a baseline there would absorb whatever is running
            // under the pane into the resting shape, hiding it as a worker for
            // the rest of the session. That is precisely what the paragraph
            // above exists to prevent, so the condition asks the file directly.
            //
            // So this deliberately does **not** agree with `classify`'s answer:
            // an expired-only probe is `Finished` there and non-empty here. The
            // asymmetry is the point, and it is written down on both sides so
            // that reconciling them reads as the change it would be.
            let baseline = probe
                .nothing_in_flight()
                .then(|| {
                    snapshot.as_ref().and_then(|snapshot| {
                        crate::process_tree::WorkerBaseline::take(snapshot, target.pty_child)
                    })
                })
                .flatten();
            StateReading {
                thread_id: target.thread_id,
                state: Some(state),
                output_generation: target.output_generation,
                baseline,
                proposed_session,
                turn_end: state_file_len(state_file).map(|len| TailRead {
                    len,
                    end: probe.last_turn_end.clone(),
                    background_shells: probe.background_shells,
                    compacted_after_turn: probe.compacted_after_turn,
                }),
                // The transcript counts commands; only the status file says
                // any is alive, and it did not answer for this surface.
                background_shell: false,
                waiting_for: None,
                question: None,
                text_entry: target.text_entry,
                agent_found: agent_pid.is_some(),
            }
        })
        .collect::<Vec<_>>();
    for (thread_id, label, reported) in reported {
        let concluded = states
            .iter()
            .find(|reading| reading.thread_id == thread_id)
            .and_then(|reading| reading.state.as_ref());
        trace_reported(
            label.as_deref().unwrap_or("?"),
            thread_id,
            &reported,
            concluded,
            read_at,
        );
    }
    (read_at, states)
}

/// Write what a surface's program reported about itself next to what this
/// pass concluded about it.
///
/// One line for every change since the last pass, because a pass sees a
/// surface every two seconds and a program can go from working to blocked
/// and back inside that; then one line that compares. A report that has
/// stood for less than a pass and differs is the two sources being read at
/// different moments. One that has stood longer and differs is what this
/// trace exists to find.
fn trace_reported(
    name: &str,
    thread_id: u64,
    reported: &crate::terminal::program_status::Reported,
    concluded: Option<&AgentState>,
    read_at: std::time::Instant,
) {
    use crate::terminal::program_status::Said;

    let describe = |record: &crate::terminal::program_status::Record| {
        let mut text = record.state.as_str().to_owned();
        if let Some(kind) = record.kind {
            text.push('/');
            text.push_str(kind.as_str());
        }
        if let Some(app) = &record.app {
            text.push_str(" app=");
            text.push_str(app);
        }
        if let Some(msg) = &record.msg {
            // Shortened, and quoted so that nothing in it reads as part of
            // the line it is written into.
            let short: String = msg.chars().take(80).collect();
            text.push_str(&format!(" msg={short:?}"));
        }
        text
    };
    if reported.lost > 0 {
        log::debug!(
            target: TRACE,
            "{name} (#{thread_id}) program status: {} earlier changes not kept",
            reported.lost,
        );
    }
    for entry in &reported.since_last {
        let said = match &entry.said {
            Said::Root(record) => describe(record),
            Said::Cleared => "clear".to_owned(),
            Said::EndedByPrompt => "ended by a new shell prompt".to_owned(),
            Said::Child { id, state } => format!(
                "{} for record {id:?} (not kept)",
                state.map_or("clear", |state| state.as_str()),
            ),
        };
        log::debug!(
            target: TRACE,
            "{name} (#{thread_id}) program status: {said}, {:.2}s before this pass",
            read_at.saturating_duration_since(entry.at).as_secs_f32(),
        );
    }
    let state = reported.root.as_ref().map(|(record, _)| record.state);
    log::debug!(
        target: TRACE,
        "{name} (#{thread_id}) program status: reports {}; sources say {concluded:?} -> {}",
        match &reported.root {
            Some((record, since)) => format!(
                "{} for {:.1}s",
                describe(record),
                read_at.saturating_duration_since(*since).as_secs_f32(),
            ),
            None => "nothing".to_owned(),
        },
        if report_agrees(state, concluded) {
            "same"
        } else {
            "differs"
        },
    );
}

/// Whether a program's own report and the pass's conclusion say the same
/// thing about a surface.
///
/// The two do not share a vocabulary. A program tells a finished turn
/// nobody has looked at from a prompt at rest; the pass has one word for a
/// turn that is over and none at all for a surface at rest. Both of the
/// program's words are taken to match either of the pass's.
fn report_agrees(
    reported: Option<crate::terminal::program_status::State>,
    concluded: Option<&AgentState>,
) -> bool {
    use crate::terminal::program_status::State;
    match reported {
        Some(State::Working) => {
            matches!(concluded, Some(AgentState::Thinking | AgentState::Stalled))
        }
        Some(State::Blocked) => matches!(concluded, Some(AgentState::WaitingForInput)),
        Some(State::Error) => matches!(concluded, Some(AgentState::Errored)),
        Some(State::Idle | State::Done) | None => {
            matches!(concluded, None | Some(AgentState::Finished))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::run_ended;
    use crate::ai_types::AgentState;
    use crate::project::{Thread, ThreadStatus};

    use std::collections::HashSet;
    use std::time::{Duration, Instant};

    use super::{
        RUN_END_CONFIRM, confirm_run_end, deposit, deposit_pty_flow, deposit_terminal_question,
        withdraw_starting_if_unwatched,
    };

    /// A session the status file reads gets the question it waits on, from
    /// its transcript before anything else; the file's own words only where
    /// nothing better was given; and nothing once the wait is over.
    #[test]
    fn a_wait_read_from_the_status_file_carries_its_question() {
        use super::waiting_message_after;
        let waiting = Some(&AgentState::WaitingForInput);
        assert_eq!(
            waiting_message_after(
                None,
                waiting,
                false,
                Some("Permission to use Bash: make"),
                Some("permission prompt")
            )
            .as_deref(),
            Some("Permission to use Bash: make")
        );
        assert_eq!(
            waiting_message_after(
                Some("Claude needs your permission"),
                waiting,
                true,
                Some("Permission to use Bash: make"),
                None
            )
            .as_deref(),
            Some("Permission to use Bash: make")
        );
        assert_eq!(
            waiting_message_after(
                Some("Claude needs your permission"),
                waiting,
                true,
                None,
                Some("permission prompt")
            )
            .as_deref(),
            Some("Claude needs your permission")
        );
        assert_eq!(
            waiting_message_after(None, waiting, false, None, Some("input needed")).as_deref(),
            Some("input needed")
        );
        // The wait is over: its question goes with it.
        assert_eq!(
            waiting_message_after(Some("old"), Some(&AgentState::Thinking), true, None, None),
            None
        );
        // A frame's words that arrived ahead of the file's wait are kept.
        assert_eq!(
            waiting_message_after(Some("new"), Some(&AgentState::Thinking), false, None, None)
                .as_deref(),
            Some("new")
        );
        assert_eq!(
            waiting_message_after(Some("kept"), None, true, None, None).as_deref(),
            Some("kept")
        );
    }

    fn surface() -> Thread {
        Thread::new_terminal("agent", "/tmp", None)
    }

    #[test]
    fn a_report_is_compared_in_the_passes_own_words() {
        use super::report_agrees;
        use crate::terminal::program_status::State;

        for (reported, concluded, same) in [
            (Some(State::Working), Some(AgentState::Thinking), true),
            (Some(State::Working), Some(AgentState::Stalled), true),
            (Some(State::Working), Some(AgentState::Finished), false),
            (
                Some(State::Blocked),
                Some(AgentState::WaitingForInput),
                true,
            ),
            (Some(State::Blocked), Some(AgentState::Thinking), false),
            // A question asked in plain text: the program reports its turn
            // as done, and a pass that says a person is waited on differs.
            (Some(State::Done), Some(AgentState::WaitingForInput), false),
            (Some(State::Done), Some(AgentState::Finished), true),
            (Some(State::Done), None, true),
            (Some(State::Idle), None, true),
            (Some(State::Idle), Some(AgentState::Thinking), false),
            (Some(State::Error), Some(AgentState::Errored), true),
            (None, None, true),
            (None, Some(AgentState::WaitingForInput), false),
        ] {
            assert_eq!(
                report_agrees(reported, concluded.as_ref()),
                same,
                "{reported:?} against {concluded:?}"
            );
        }
    }

    /// Asked once the status says the turn is over, a transcript that ends on
    /// a prompt nothing followed is a turn stopped before its first token.
    /// One with an answer after the prompt is an ordinary finished turn.
    #[test]
    fn a_prompt_nothing_followed_under_an_idle_status_is_a_returned_prompt() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("s.jsonl");
        let prompt = r#"{"type":"user","uuid":"p-1","timestamp":"2026-10-07T17:22:46.000Z","message":{"role":"user","content":"count to sixty"}}"#;
        let answer = r#"{"type":"assistant","uuid":"a-1","timestamp":"2026-10-07T17:22:50.000Z","message":{"model":"claude-opus-5-5","role":"assistant","content":[{"type":"text","text":"one"}],"stop_reason":"end_turn"}}"#;
        let now = crate::agent_sessions::last_activity_secs_from_iso("2026-10-07T17:22:55.000Z");
        let file = crate::agent_sessions::StateFile::Claude(path.clone());

        std::fs::write(&path, format!("{prompt}\n")).expect("write");
        let tail = super::read_turn_end(Some(&file), None, now).expect("read");
        let end = tail.end.expect("an end");
        assert_eq!(end.marker, "p-1");
        assert!(end.interrupted && end.prompt_returned);

        std::fs::write(&path, format!("{prompt}\n{answer}\n")).expect("write");
        let tail = super::read_turn_end(Some(&file), None, now).expect("read");
        let end = tail.end.expect("an end");
        assert_eq!(end.marker, "a-1");
        assert!(!end.interrupted && !end.prompt_returned);
    }

    /// The case this exists for: the agent started a test run, said it would
    /// wait, and carried on when the run was over. Nothing is announced in
    /// between, and the run keeps the start it had.
    #[test]
    fn an_agent_that_wakes_after_its_command_was_never_announced() {
        use super::{ShellWait, ShellWaitStep};
        let started = Instant::now();
        let ended = started + Duration::from_secs(20);
        let mut wait = ShellWait::begin(ended, Duration::from_secs(20));
        assert_eq!(
            wait.step(ThreadStatus::Idle, 1, ended + Duration::from_secs(60)),
            ShellWaitStep::Hold
        );
        assert_eq!(
            wait.step(ThreadStatus::Thinking, 0, ended + Duration::from_secs(62)),
            ShellWaitStep::Resume(started)
        );
    }

    /// A dev server does not end. Whoever left one running and walked away
    /// is told the agent finished, once, with the command named.
    #[test]
    fn a_command_that_outlives_the_hold_is_announced_as_still_running() {
        use super::{SHELL_HOLD, ShellWait, ShellWaitStep};
        let ended = Instant::now();
        let mut wait = ShellWait::begin(ended, Duration::from_secs(20));
        assert_eq!(
            wait.step(
                ThreadStatus::Idle,
                2,
                ended + SHELL_HOLD - Duration::from_secs(1)
            ),
            ShellWaitStep::Hold
        );
        assert_eq!(
            wait.step(ThreadStatus::Idle, 2, ended + SHELL_HOLD),
            ShellWaitStep::Announce {
                ran_for: Duration::from_secs(20),
                background_shells: 2,
            }
        );
        assert_eq!(
            super::shells_still_running(2).as_deref(),
            Some("2 shells still running")
        );
        assert_eq!(
            super::shells_still_running(1).as_deref(),
            Some("1 shell still running")
        );
        assert_eq!(super::shells_still_running(0), None);
    }

    /// The command ended and the agent did not pick up again - it was killed
    /// with its command, or the status went quiet. The end is announced after
    /// the confirmation span, not on the first reading.
    #[test]
    fn a_command_that_ends_without_waking_the_agent_is_announced_after_the_span() {
        use super::{ShellWait, ShellWaitStep};
        let ended = Instant::now();
        let mut wait = ShellWait::begin(ended, Duration::from_secs(20));
        let quiet = ended + Duration::from_secs(30);
        assert_eq!(wait.step(ThreadStatus::Idle, 0, quiet), ShellWaitStep::Hold);
        assert_eq!(
            wait.step(ThreadStatus::Idle, 0, quiet + RUN_END_CONFIRM),
            ShellWaitStep::Announce {
                ran_for: Duration::from_secs(20),
                background_shells: 0,
            }
        );
    }

    /// One of two commands ending wakes the agent, and the other still being
    /// alive when it stops again starts the span over rather than carrying
    /// a half-counted one.
    #[test]
    fn a_command_seen_alive_again_restarts_the_quiet_span() {
        use super::{ShellWait, ShellWaitStep};
        let ended = Instant::now();
        let mut wait = ShellWait::begin(ended, Duration::from_secs(20));
        let t = ended + Duration::from_secs(10);
        assert_eq!(wait.step(ThreadStatus::Idle, 0, t), ShellWaitStep::Hold);
        assert_eq!(
            wait.step(ThreadStatus::Idle, 1, t + Duration::from_secs(2)),
            ShellWaitStep::Hold
        );
        assert_eq!(
            wait.step(ThreadStatus::Idle, 0, t + Duration::from_secs(4)),
            ShellWaitStep::Hold
        );
    }

    /// A question and a failure have announcements of their own.
    #[test]
    fn a_wait_or_a_failure_ends_the_hold_without_a_finish() {
        use super::{ShellWait, ShellWaitStep};
        let ended = Instant::now();
        for status in [
            ThreadStatus::WaitingForInput,
            ThreadStatus::Failed,
            ThreadStatus::Starting,
        ] {
            let mut wait = ShellWait::begin(ended, Duration::from_secs(20));
            assert_eq!(wait.step(status, 1, ended), ShellWaitStep::Drop);
        }
    }

    /// A surface the pass cannot look at wears no claim.
    ///
    /// `agent_state_targets` skips a PTY that has not spawned, and a restored
    /// container that is not the active one is never rendered, so its views
    /// never promote and their launch commands sit buffered. Nothing in the
    /// three sources could ever end `starting` there - found on a shipped
    /// build, on a second project still wearing the ring minutes after
    /// restore.
    #[test]
    fn starting_is_withdrawn_from_a_surface_the_pass_cannot_see() {
        let mut t = surface();
        t.status = ThreadStatus::Starting;
        assert!(withdraw_starting_if_unwatched(&mut t, &HashSet::new()));
        assert_eq!(t.status, ThreadStatus::Idle);
    }

    /// And kept on one it can: that surface has a source that will end the
    /// word on its own terms, which is the whole of the word's scope.
    #[test]
    fn starting_survives_on_a_surface_the_pass_is_watching() {
        let mut t = surface();
        t.status = ThreadStatus::Starting;
        let watched = HashSet::from([t.id]);
        assert!(!withdraw_starting_if_unwatched(&mut t, &watched));
        assert_eq!(t.status, ThreadStatus::Starting);
    }

    /// It withdraws `starting` and nothing else. A pane out of sight says
    /// nothing about a turn somebody else reported.
    #[test]
    fn the_sweep_touches_no_other_word() {
        for status in [
            ThreadStatus::Thinking,
            ThreadStatus::WaitingForInput,
            ThreadStatus::Failed,
            ThreadStatus::Idle,
        ] {
            let mut t = surface();
            t.status = status;
            assert!(!withdraw_starting_if_unwatched(&mut t, &HashSet::new()));
            assert_eq!(t.status, status);
        }
    }

    /// The design scopes `starting` to "from the launch command until the first
    /// output from that pane". Output arrived, so the word goes.
    #[test]
    fn starting_ends_at_the_first_output() {
        let mut t = surface();
        t.status = ThreadStatus::Starting;
        let (moved, ours) = deposit_pty_flow(&mut t, Some(10), 11, false);
        assert!(moved);
        assert!(ours);
        assert_eq!(t.status, ThreadStatus::Thinking);
    }

    /// And it goes even when nothing came out. An agent that printed nothing is
    /// not still starting, and `idle` claims less than `starting` does.
    ///
    /// Deliberately `Idle` and **not** `Failed`, though a cross-vendor review
    /// argued for it: "no bytes in one pass" is not evidence a launch died -
    /// it is the absence of evidence, and the detector must never claim
    /// anything from a lack of evidence (the negative-signal trap). A PTY
    /// that really exited says so through `ChildExited`, which is a positive
    /// fact and has its own path.
    ///
    /// Without this arm the word outlives its truth.
    #[test]
    fn starting_ends_even_when_nothing_was_printed() {
        let mut t = surface();
        t.status = ThreadStatus::Starting;
        let (moved, ours) = deposit_pty_flow(&mut t, Some(10), 10, false);
        assert!(moved);
        assert!(!ours);
        assert_eq!(t.status, ThreadStatus::Idle);
    }

    /// The first pass has nothing to compare against, so it is not evidence
    /// that the pane has produced anything: the word stays up for it.
    #[test]
    fn starting_survives_the_pass_that_cannot_compare() {
        let mut t = surface();
        t.status = ThreadStatus::Starting;
        let (moved, _) = deposit_pty_flow(&mut t, None, 10, false);
        assert!(!moved);
        assert_eq!(t.status, ThreadStatus::Starting);
    }

    /// `starting` is nobody's claim to keep - it is the launch's - so it comes
    /// down ahead of the ranking. A surface whose hook spoke once and went
    /// quiet (a restored session whose shim is gone) would otherwise wear the
    /// word forever, because this source stands down for it everywhere else.
    #[test]
    fn starting_comes_down_even_where_a_better_source_speaks() {
        let mut t = surface();
        t.status = ThreadStatus::Starting;
        t.hook_has_spoken = true;
        let (moved, ours) = deposit_pty_flow(&mut t, Some(10), 11, false);
        assert!(moved);
        assert!(
            !ours,
            "this source does not adopt a surface a hook speaks for"
        );
        assert_eq!(t.status, ThreadStatus::Idle);
    }

    /// The one thing this source is allowed to say, and the evidence it needs:
    /// the counter moved, so bytes came out of that PTY since the last pass.
    #[test]
    fn output_since_the_last_pass_reads_as_work() {
        let mut t = surface();
        let (moved, ours) = deposit_pty_flow(&mut t, Some(10), 11, false);
        assert!(moved);
        assert!(ours);
        assert_eq!(t.status, ThreadStatus::Thinking);
    }

    /// A still counter is not evidence of anything - a person reading output, an
    /// agent waiting on one, and an agent that has finished all look identical
    /// from here. So it takes back only what this source put up, and takes it
    /// back to the state that draws nothing.
    #[test]
    fn silence_withdraws_only_this_sources_own_claim() {
        let mut t = surface();
        deposit_pty_flow(&mut t, Some(10), 11, false);
        assert_eq!(t.status, ThreadStatus::Thinking);

        let (moved, ours) = deposit_pty_flow(&mut t, Some(11), 11, true);
        assert!(moved);
        assert!(!ours);
        assert_eq!(t.status, ThreadStatus::Idle, "withdrawn, not left standing");
    }

    /// Output on two passes in a row is still this source's claim, so the
    /// silence after it can take it back.
    #[test]
    fn continued_output_keeps_the_claim_this_source_made() {
        let mut t = surface();
        let (_, ours) = deposit_pty_flow(&mut t, Some(10), 11, false);
        assert!(ours);
        let (moved, ours) = deposit_pty_flow(&mut t, Some(11), 14, ours);
        assert!(!moved);
        assert!(ours, "its own claim, renewed");
        assert_eq!(t.status, ThreadStatus::Thinking);
        deposit_pty_flow(&mut t, Some(14), 14, ours);
        assert_eq!(t.status, ThreadStatus::Idle);
    }

    /// The launch as a pane sees it for a CLI with no status reader and no
    /// hook frame before the first turn: the launch word, a first paint, a
    /// later paint - an update notice dismissed, the prompt drawn - and then
    /// nothing, while it waits for a prompt. Driven through the same carry of
    /// `ours` the pass does.
    #[test]
    fn an_agent_started_with_no_turn_settles_to_idle() {
        let mut t = surface();
        t.status = ThreadStatus::Starting;
        let mut ours = false;
        let mut previous = Some(0);
        for current in [6, 6, 7, 10, 10, 10] {
            (_, ours) = deposit_pty_flow(&mut t, previous, current, ours);
            previous = Some(current);
        }
        assert_eq!(t.status, ThreadStatus::Idle, "silent, so not working");
        assert!(!ours);
    }

    /// Silence must never be read as a person being kept waiting. That is the
    /// negative-signal trap the roadmap names and refuses, and it is the one
    /// mistake in this file that would cost the rail its credibility.
    #[test]
    fn silence_is_never_read_as_waiting() {
        for previous in [None, Some(0), Some(41)] {
            let mut t = surface();
            deposit_pty_flow(&mut t, previous, 41, false);
            assert_ne!(t.status, ThreadStatus::WaitingForInput, "{previous:?}");
        }
    }

    /// An agent standing on a question of its own shows `waiting`, and the
    /// word goes when the question does.
    #[test]
    fn a_question_before_the_first_prompt_is_a_wait_until_it_is_answered() {
        let mut t = surface();
        let (moved, ours) = deposit_terminal_question(&mut t, true, false);
        assert!(moved && ours);
        assert_eq!(t.status, ThreadStatus::WaitingForInput);
        // The next pass sees the same thing: the claim stands, nothing moves.
        assert_eq!(deposit_terminal_question(&mut t, true, true), (false, true));
        // The person answered: the screen changed, the claim is taken back.
        assert_eq!(
            deposit_terminal_question(&mut t, false, true),
            (true, false)
        );
        assert_eq!(t.status, ThreadStatus::Idle);
    }

    /// It writes only over `idle`, like the byte counter: a launch still in
    /// progress and a run somebody else reported are not its to replace.
    #[test]
    fn a_question_is_never_put_over_another_word() {
        for standing in [
            ThreadStatus::Starting,
            ThreadStatus::Thinking,
            ThreadStatus::Failed,
        ] {
            let mut t = surface();
            t.status = standing;
            assert_eq!(
                deposit_terminal_question(&mut t, true, false),
                (false, false)
            );
            assert_eq!(t.status, standing);
        }
    }

    /// A `waiting` the detector or a hook put up is theirs to end. This
    /// source did not put it there and does not take it down.
    #[test]
    fn a_wait_somebody_else_reported_is_left_alone() {
        let mut t = surface();
        t.status = ThreadStatus::WaitingForInput;
        assert_eq!(
            deposit_terminal_question(&mut t, false, false),
            (false, false)
        );
        assert_eq!(t.status, ThreadStatus::WaitingForInput);
    }

    /// Once the agent's own file or a hook speaks, the status is that
    /// source's, and what the terminal shows decides nothing.
    #[test]
    fn a_source_that_reports_itself_outranks_the_terminal() {
        let mut read = surface();
        read.detector_read_at = Some(std::time::Instant::now());
        assert_eq!(
            deposit_terminal_question(&mut read, true, false),
            (false, false)
        );
        assert_eq!(read.status, ThreadStatus::Idle);

        // A claim that was standing is dropped without touching the word the
        // better source has written since.
        let mut hooked = surface();
        hooked.hook_has_spoken = true;
        hooked.status = ThreadStatus::Thinking;
        assert_eq!(
            deposit_terminal_question(&mut hooked, false, true),
            (false, false)
        );
        assert_eq!(hooked.status, ThreadStatus::Thinking);
    }

    /// A surface the detector answers for is not this source's to touch: the
    /// detector reads what the agent wrote about itself, and this counts bytes.
    #[test]
    fn the_detector_outranks_it() {
        let mut t = surface();
        t.detector_read_at = Some(std::time::Instant::now());
        let (moved, ours) = deposit_pty_flow(&mut t, Some(10), 99, false);
        assert!(!moved);
        assert!(!ours);
        assert_eq!(t.status, ThreadStatus::Idle);
    }

    /// And so is a surface a hook speaks for - this guard is not decoration.
    /// The hook writes `Idle` at the end of every turn; without it this source
    /// would contradict that within two seconds, for the life of the pane.
    #[test]
    fn a_hook_that_has_spoken_outranks_it_for_good() {
        let mut t = surface();
        t.hook_has_spoken = true;
        t.status = ThreadStatus::Idle;
        let (moved, ours) = deposit_pty_flow(&mut t, Some(10), 99, true);
        assert!(!moved);
        assert!(!ours, "and it stops claiming what it last put up");
        assert_eq!(t.status, ThreadStatus::Idle);
    }

    /// An agent with a state reader of its own is idle until its first turn,
    /// however much its idle prompt repaints. Codex 0.158 animates that prompt
    /// for about fifteen seconds after launch and again on every focus-in, with
    /// no rollout and no hook frame yet, and this source read it as a turn:
    /// `running` and a Stop button over an agent nobody had asked anything.
    #[test]
    fn a_reader_agent_repainting_its_idle_prompt_stays_idle() {
        use crate::agent_launcher::TerminalAgent;
        for agent in [TerminalAgent::Codex, TerminalAgent::ClaudeCode] {
            let mut t = Thread::new_terminal("agent", "/tmp", Some(agent));
            t.status = ThreadStatus::Starting;
            let mut ours = false;
            let mut previous = Some(0);
            for current in [40, 90, 150, 210, 260, 260, 263, 270] {
                let moved;
                (moved, ours) = deposit_pty_flow(&mut t, previous, current, ours);
                assert!(!ours, "{agent:?} at {current}");
                assert_eq!(t.status, ThreadStatus::Idle, "{agent:?} at {current}");
                assert!(!moved || current == 40, "{agent:?}: only `starting` moves");
                previous = Some(current);
            }
        }
    }

    /// And the agents without a reader keep the byte counter exactly as it
    /// was: for them it is the only source there is.
    #[test]
    fn an_agent_without_a_reader_still_reads_output_as_work() {
        use crate::agent_launcher::TerminalAgent;
        let without_reader: Vec<_> = TerminalAgent::ALL
            .into_iter()
            .filter(|agent| !agent.reports_state())
            .collect();
        assert_eq!(without_reader.len(), 14);
        for agent in without_reader {
            let mut t = Thread::new_terminal("agent", "/tmp", Some(agent));
            t.status = ThreadStatus::Starting;
            let (moved, ours) = deposit_pty_flow(&mut t, Some(0), 40, false);
            assert!(moved && ours, "{agent:?}");
            assert_eq!(t.status, ThreadStatus::Thinking, "{agent:?}");
            let (_, ours) = deposit_pty_flow(&mut t, Some(40), 90, ours);
            assert!(ours, "{agent:?}: renewed");
            let (moved, ours) = deposit_pty_flow(&mut t, Some(90), 90, ours);
            assert!(moved && !ours, "{agent:?}");
            assert_eq!(t.status, ThreadStatus::Idle, "{agent:?}");
        }
    }

    /// A standing claim from anyone else is left alone. This source writes over
    /// `Idle` - the state that draws nothing - and over nothing else.
    #[test]
    fn it_never_overwrites_a_standing_claim() {
        for standing in [
            ThreadStatus::WaitingForInput,
            ThreadStatus::Failed,
            ThreadStatus::Thinking,
        ] {
            let mut t = surface();
            t.status = standing;
            let (moved, ours) = deposit_pty_flow(&mut t, Some(1), 2, false);
            assert!(!moved, "{standing:?}");
            assert!(!ours, "{standing:?}");
            assert_eq!(t.status, standing);
        }
    }

    /// A counter is evidence only as a difference. Its absolute value says how
    /// much output a pane has ever produced, which is not a claim about now -
    /// so the first pass for a surface says nothing at all.
    #[test]
    fn the_first_pass_for_a_surface_says_nothing() {
        let mut t = surface();
        let (moved, ours) = deposit_pty_flow(&mut t, None, 5_000, false);
        assert!(!moved);
        assert!(!ours);
        assert_eq!(t.status, ThreadStatus::Idle);
    }

    /// The detector taking over mid-life must not leave this source's claim
    /// standing behind it, nor let it be taken back later by a still counter.
    #[test]
    fn a_claim_is_dropped_when_a_better_source_arrives() {
        let mut t = surface();
        deposit_pty_flow(&mut t, Some(1), 2, false);
        assert_eq!(t.status, ThreadStatus::Thinking);

        t.detector_read_at = Some(std::time::Instant::now());
        t.status = ThreadStatus::WaitingForInput;
        let (moved, ours) = deposit_pty_flow(&mut t, Some(2), 2, true);
        assert!(!moved);
        assert!(!ours);
        assert_eq!(
            t.status,
            ThreadStatus::WaitingForInput,
            "the detector's answer stands"
        );
    }

    /// A claim that somebody is being kept waiting has to be renewed by
    /// evidence. If the transcript stops being readable the moment after the
    /// detector wrote `WaitingForInput`, leaving it there would put a dot in
    /// the rail for ever with nothing behind it and no hook frame coming - the
    /// agent that would have sent one is the thing that went away.
    #[test]
    fn a_silent_pass_withdraws_the_claim_it_made() {
        let now = std::time::Instant::now();
        let mut thread = Thread::new_terminal("Claude", "/tmp", None);
        assert!(deposit(&mut thread, now, Some(AgentState::WaitingForInput)));
        assert_eq!(thread.status, ThreadStatus::WaitingForInput);

        let later = now + std::time::Duration::from_secs(2);
        assert!(deposit(&mut thread, later, None));
        assert_eq!(thread.status, ThreadStatus::Idle);
        assert_eq!(
            thread.detector_read_at, None,
            "and the hook gets the surface back"
        );
    }

    /// Withdrawing only takes back what the detector itself put there. A
    /// surface it has never spoken for is the hook's, and a pass that cannot
    /// read its file has no business clearing what the hook said.
    #[test]
    fn a_silent_pass_does_not_clear_what_the_hook_said() {
        let mut thread = Thread::new_terminal("Codex", "/tmp", None);
        thread.status = ThreadStatus::Thinking;
        assert!(!deposit(&mut thread, std::time::Instant::now(), None));
        assert_eq!(thread.status, ThreadStatus::Thinking);
    }

    /// Two readers write here - the periodic pass and the hook's out-of-turn
    /// re-read - and they can finish out of order. An older reading landing on
    /// top of a newer one is how a `WaitingForInput` that has already been
    /// answered gets put back.
    #[test]
    fn an_older_reading_never_lands_on_a_newer_one() {
        let early = std::time::Instant::now();
        let late = early + std::time::Duration::from_millis(50);
        let mut thread = Thread::new_terminal("Claude", "/tmp", None);

        assert!(deposit(&mut thread, late, Some(AgentState::Thinking)));
        assert!(!deposit(
            &mut thread,
            early,
            Some(AgentState::WaitingForInput)
        ));
        assert_eq!(thread.status, ThreadStatus::Thinking);
        // A stale silence must not withdraw a fresh reading either.
        assert!(!deposit(&mut thread, early, None));
        assert_eq!(thread.status, ThreadStatus::Thinking);
        assert_eq!(thread.detector_read_at, Some(late));
    }
    #[test]
    fn a_run_is_clocked_from_the_first_pass_that_sees_it_working() {
        let mut clock = std::collections::HashMap::new();
        let mut thread = Thread::new_terminal("Claude", "/tmp", None);

        // Enters a run: the clock starts and nothing is announced.
        thread.status = ThreadStatus::Thinking;
        assert!(run_ended(&mut clock, &thread).is_none());
        assert!(clock.contains_key(&thread.id));

        // Still working two seconds later: the original stamp survives, so the
        // run is measured from where it began and not from the last pass.
        let first = clock[&thread.id];
        assert!(run_ended(&mut clock, &thread).is_none());
        assert_eq!(clock[&thread.id], first);

        // Ends: announced once, and the clock is emptied in the same breath.
        thread.status = ThreadStatus::Idle;
        let run = run_ended(&mut clock, &thread).expect("a run that ended is a run to announce");
        assert_eq!(run.thread_id, thread.id);
        assert!(
            run.ran_for < std::time::Duration::from_secs(5),
            "just measured"
        );
        assert!(clock.is_empty(), "no entry outlives the run it measures");

        // And it is announced once: the next pass sees Idle to Idle.
        assert!(run_ended(&mut clock, &thread).is_none());
    }

    /// The case that forced the rule: a session nothing reports frames for
    /// stood on a permission ask with a correct row and no notification.
    #[test]
    fn a_wait_only_the_detector_sees_is_announced_once() {
        use super::wait_is_news;
        let mut thread = surface();
        let waiting = AgentState::WaitingForInput;
        assert!(!wait_is_news(&mut thread, Some(&AgentState::Thinking)));
        assert!(wait_is_news(&mut thread, Some(&waiting)));
        // The same question, read again every two seconds.
        assert!(!wait_is_news(&mut thread, Some(&waiting)));
        // One missed read in the middle of it is not a second question.
        assert!(!wait_is_news(&mut thread, None));
        assert!(!wait_is_news(&mut thread, Some(&waiting)));
        // Answered, and then asked again: that one is news.
        assert!(!wait_is_news(&mut thread, Some(&AgentState::Thinking)));
        assert!(wait_is_news(&mut thread, Some(&waiting)));
        // A run that ends straight out of the ask ends the wait too.
        assert!(!wait_is_news(&mut thread, Some(&AgentState::Finished)));
        assert_eq!(thread.wait_announced, None);
    }

    #[test]
    fn a_wait_the_hook_announced_is_not_announced_again() {
        use super::wait_is_news;
        use crate::project::WaitAnnouncedBy;
        let mut thread = surface();
        thread.wait_announced = Some(WaitAnnouncedBy::Hook);
        // A reading taken just before the agent wrote `waiting` must not
        // clear the name: the next one would announce the same question.
        assert!(!wait_is_news(&mut thread, Some(&AgentState::Thinking)));
        assert_eq!(thread.wait_announced, Some(WaitAnnouncedBy::Hook));
        // Seeing the wait takes it over without a word, and its end is then
        // the detector's to see.
        assert!(!wait_is_news(
            &mut thread,
            Some(&AgentState::WaitingForInput)
        ));
        assert_eq!(thread.wait_announced, Some(WaitAnnouncedBy::Detector));
        assert!(!wait_is_news(&mut thread, Some(&AgentState::Thinking)));
        assert_eq!(thread.wait_announced, None);
    }

    #[test]
    fn waiting_for_you_and_failed_are_not_completions() {
        let mut clock = std::collections::HashMap::new();
        let mut thread = Thread::new_terminal("Claude", "/tmp", None);
        thread.status = ThreadStatus::Thinking;
        run_ended(&mut clock, &thread);

        // A permission ask is the middle of a run and has its own notification.
        thread.status = ThreadStatus::WaitingForInput;
        assert!(run_ended(&mut clock, &thread).is_none());

        thread.status = ThreadStatus::Thinking;
        run_ended(&mut clock, &thread);
        // A crash has one too, and calling it a finish is the wrong sentence.
        thread.status = ThreadStatus::Failed;
        assert!(run_ended(&mut clock, &thread).is_none());
        assert!(clock.is_empty(), "and the clock is still emptied");
    }

    /// A run already in flight when the detector first reaches it has no start,
    /// and that is reported as `None` rather than as a zero-length run - the
    /// difference between "it was quick" and "we do not know".
    /// A run the pass never watched start is not a run it can report.
    ///
    /// It used to be reported with no duration, which asserted a completion on
    /// the strength of one sample - and, with the floor reading "unknown" as
    /// "announce it", turned every first sighting of an idle surface into a
    /// notification. The clock's presence is the evidence.
    #[test]
    fn a_run_the_pass_never_saw_start_is_not_reported() {
        let mut clock = std::collections::HashMap::new();
        let mut thread = Thread::new_terminal("Claude", "/tmp", None);
        thread.status = ThreadStatus::Idle;
        assert!(run_ended(&mut clock, &thread).is_none());
    }

    /// The clock stands through a permission ask, so a run interrupted twice is
    /// still one run. Three six-second segments of a twenty-four-second run all
    /// fall under the floor; the run does not.
    #[test]
    fn a_permission_ask_does_not_restart_the_run_clock() {
        let mut clock = std::collections::HashMap::new();
        let mut thread = Thread::new_terminal("Claude", "/tmp", None);
        thread.status = ThreadStatus::Thinking;
        run_ended(&mut clock, &thread);
        let started = clock[&thread.id];

        thread.status = ThreadStatus::WaitingForInput;
        assert!(run_ended(&mut clock, &thread).is_none(), "not a completion");
        assert_eq!(clock.get(&thread.id), Some(&started), "and not a reset");

        thread.status = ThreadStatus::Thinking;
        run_ended(&mut clock, &thread);
        assert_eq!(clock[&thread.id], started, "the run is still the same run");

        // And it ends straight out of the ask on the next reading, which is the
        // commonest way a long run finishes.
        thread.status = ThreadStatus::WaitingForInput;
        run_ended(&mut clock, &thread);
        thread.status = ThreadStatus::Idle;
        assert!(run_ended(&mut clock, &thread).is_some());
        assert!(clock.is_empty());
    }

    /// One pass of the real pipeline over one reading: hold, deposit, clock.
    /// Returns whether that pass announced a finished run.
    fn pass(
        seen_at: &mut std::collections::HashMap<u64, std::time::Instant>,
        clock: &mut std::collections::HashMap<u64, std::time::Instant>,
        thread: &mut Thread,
        read_at: std::time::Instant,
        state: AgentState,
    ) -> bool {
        let state = confirm_run_end(seen_at, thread, read_at, Some(state));
        deposit(thread, read_at, state);
        let ended_at = (thread.status != ThreadStatus::Thinking)
            .then(|| seen_at.remove(&thread.id))
            .flatten();
        super::run_ended_at(clock, thread, ended_at).is_some()
    }

    /// The hold is the detector making sure, not the agent working. A run
    /// that was first read as finished seven seconds in is a seven-second
    /// run, whenever the hold lets it be said.
    #[test]
    fn the_hold_is_not_part_of_how_long_a_run_took() {
        let t0 = std::time::Instant::now();
        let at = |ms: u64| t0 + std::time::Duration::from_millis(ms);
        let mut seen_at = std::collections::HashMap::new();
        let mut clock = std::collections::HashMap::new();
        let mut thread = surface();
        thread.status = ThreadStatus::Thinking;
        clock.insert(thread.id, at(0));

        // First read as finished at seven seconds: held.
        let held = confirm_run_end(&mut seen_at, &thread, at(7_000), Some(AgentState::Finished));
        deposit(&mut thread, at(7_000), held);
        assert_eq!(thread.status, ThreadStatus::Thinking);

        // Still finished after the hold: the run ends now, and ended then.
        let confirmed = confirm_run_end(
            &mut seen_at,
            &thread,
            at(7_000) + RUN_END_CONFIRM,
            Some(AgentState::Finished),
        );
        deposit(&mut thread, at(7_000) + RUN_END_CONFIRM, confirmed);
        assert_eq!(thread.status, ThreadStatus::Idle);
        let ended_at = seen_at.remove(&thread.id);
        assert_eq!(ended_at, Some(at(7_000)), "the hold keeps when it began");
        let run = super::run_ended_at(&mut clock, &thread, ended_at).expect("the run ended");
        assert_eq!(run.ran_for, std::time::Duration::from_secs(7));
    }

    /// The case that was reported: a session still working, whose status file
    /// said `idle` for the second between a background task ending and the
    /// main agent waking up. One pass sampled that second. Nothing may be
    /// announced, and the surface stays `running` throughout.
    #[test]
    fn an_idle_blip_inside_a_run_is_not_a_finish() {
        let t0 = std::time::Instant::now();
        let at = |ms: u64| t0 + std::time::Duration::from_millis(ms);
        let (mut seen_at, mut clock) = (Default::default(), Default::default());
        let mut thread = surface();

        assert!(!pass(
            &mut seen_at,
            &mut clock,
            &mut thread,
            at(0),
            AgentState::Thinking
        ));
        // Sampled inside the window - and an out-of-turn re-read lands in it too.
        assert!(!pass(
            &mut seen_at,
            &mut clock,
            &mut thread,
            at(2_000),
            AgentState::Finished
        ));
        assert_eq!(thread.status, ThreadStatus::Thinking);
        assert!(!pass(
            &mut seen_at,
            &mut clock,
            &mut thread,
            at(2_300),
            AgentState::Finished
        ));
        assert_eq!(thread.status, ThreadStatus::Thinking);
        // The main agent is back.
        assert!(!pass(
            &mut seen_at,
            &mut clock,
            &mut thread,
            at(4_000),
            AgentState::Thinking
        ));
        assert!(
            seen_at.is_empty(),
            "working again clears the pending finish"
        );
        // A later blip starts from nothing rather than from the old stamp.
        assert!(!pass(
            &mut seen_at,
            &mut clock,
            &mut thread,
            at(9_000),
            AgentState::Finished
        ));
        assert_eq!(thread.status, ThreadStatus::Thinking);
    }

    /// A real finish still arrives, once it has stayed a finish for the span -
    /// and it is announced once, as the same run.
    #[test]
    fn a_finish_that_holds_ends_the_run() {
        let t0 = std::time::Instant::now();
        let (mut seen_at, mut clock) = (Default::default(), Default::default());
        let mut thread = surface();

        assert!(!pass(
            &mut seen_at,
            &mut clock,
            &mut thread,
            t0,
            AgentState::Thinking
        ));
        let first_idle = t0 + std::time::Duration::from_secs(2);
        assert!(!pass(
            &mut seen_at,
            &mut clock,
            &mut thread,
            first_idle,
            AgentState::Finished
        ));
        assert!(pass(
            &mut seen_at,
            &mut clock,
            &mut thread,
            first_idle + RUN_END_CONFIRM,
            AgentState::Finished
        ));
        assert_eq!(thread.status, ThreadStatus::Idle);
        assert!(seen_at.is_empty());
        let later = first_idle + RUN_END_CONFIRM * 2;
        assert!(!pass(
            &mut seen_at,
            &mut clock,
            &mut thread,
            later,
            AgentState::Finished
        ));
    }

    /// A reading that `deposit` will drop as older than the one already there
    /// must not touch the hold on its way: an out-of-turn re-read that took the
    /// `busy` before the blip, and finished after the pass that read the blip,
    /// would otherwise clear the clock and restart the span from nothing.
    #[test]
    fn a_stale_reading_does_not_touch_a_pending_finish() {
        let t0 = std::time::Instant::now();
        let at = |ms: u64| t0 + std::time::Duration::from_millis(ms);
        let (mut seen_at, mut clock) = (Default::default(), Default::default());
        let mut thread = surface();

        assert!(!pass(
            &mut seen_at,
            &mut clock,
            &mut thread,
            at(0),
            AgentState::Thinking
        ));
        assert!(!pass(
            &mut seen_at,
            &mut clock,
            &mut thread,
            at(2_000),
            AgentState::Finished
        ));
        // Taken at 1.9 s, arriving now.
        assert!(!pass(
            &mut seen_at,
            &mut clock,
            &mut thread,
            at(1_900),
            AgentState::Thinking
        ));
        assert_eq!(
            seen_at.get(&thread.id),
            Some(&at(2_000)),
            "the clock stands"
        );
        assert!(pass(
            &mut seen_at,
            &mut clock,
            &mut thread,
            at(2_000) + RUN_END_CONFIRM,
            AgentState::Finished
        ));
    }

    /// Only a run's end is held. A permission ask goes up at once, and an idle
    /// surface reading idle has nothing to confirm.
    #[test]
    fn only_the_end_of_a_run_is_held() {
        let now = std::time::Instant::now();
        let mut seen_at = std::collections::HashMap::new();

        let mut thread = surface();
        thread.status = ThreadStatus::Thinking;
        assert_eq!(
            confirm_run_end(
                &mut seen_at,
                &thread,
                now,
                Some(AgentState::WaitingForInput)
            ),
            Some(AgentState::WaitingForInput)
        );

        let mut idle = surface();
        idle.status = ThreadStatus::Idle;
        assert_eq!(
            confirm_run_end(&mut seen_at, &idle, now, Some(AgentState::Finished)),
            Some(AgentState::Finished)
        );

        // And silence is `deposit`'s to handle, not a finish to hold.
        assert_eq!(confirm_run_end(&mut seen_at, &thread, now, None), None);
        assert!(seen_at.is_empty());
    }
}
