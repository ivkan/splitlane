//! What the queue is built from: one fact per session, read from live state.
//!
//! A session reaches the app through one of two doors (see `app/waiting.rs`):
//! its surface record, whose `status` the state pass keeps, or a hook session
//! bound to a pane, which the rail keeps no record for. Each session is read
//! through exactly one of them: a pane session whose terminal belongs to a
//! surface record lends that record its earlier wait time and nothing else,
//! so no session can be counted twice.

use std::collections::HashMap;

use gpui::Context;

use crate::SplitlaneApp;
use crate::ai_types::AgentState;
use crate::app::overview::model::{
    FactState, GroupFact, Opener, ProjectFact, SessionFact, SessionKey, SessionKind,
};
use crate::project::ThreadStatus;

impl SplitlaneApp {
    /// Every session the Overview can show, and every project it can name.
    pub(crate) fn overview_facts(
        &self,
        cx: &Context<Self>,
    ) -> (Vec<SessionFact>, Vec<ProjectFact>) {
        let now = crate::project::now_unix_secs();
        let positions = self.rail_project_positions();
        let projects = self
            .workspaces
            .iter()
            .enumerate()
            .map(|(ws_idx, ws)| ProjectFact {
                ws_idx,
                rail_rank: positions.get(&ws_idx).copied().unwrap_or(usize::MAX),
                group: ws
                    .group
                    .and_then(|id| self.project_group(id))
                    .map(|group| GroupFact {
                        name: group.name.clone(),
                        // `Keep names private` keeps names out of
                        // notifications, which show on a locked screen. The
                        // Overview is where the sessions are worked in, and a
                        // queue of rows that all read "a session in ..." could
                        // not be worked in at all.
                        private: false,
                    }),
            })
            .collect();

        // The terminal behind each pane session, and the record it belongs
        // to when it has one.
        let terminals: HashMap<u64, (gpui::Entity<crate::terminal::TerminalView>, Option<u64>)> =
            self.held_terminals(cx)
                .into_iter()
                .map(|(terminal, thread_id)| (terminal.entity_id().as_u64(), (terminal, thread_id)))
                .collect();
        // The hook's own wait clock, for a record whose terminal reports
        // through a pane session as well. It started when the hook spoke,
        // which can be before the state pass noticed.
        let mut hook_wait: HashMap<u64, u64> = HashMap::new();

        let mut facts = Vec::new();
        // One row per terminal: a hook can leave a second session behind on
        // the same pane, as `waiting_stops` already allows for.
        let mut seen_panes = std::collections::HashSet::new();
        for (ws_idx, ws) in self.workspaces.iter().enumerate() {
            for session in ws.agent_sessions.values() {
                let Some(surface_id) = session.surface_id else {
                    continue;
                };
                if !seen_panes.insert(surface_id) {
                    continue;
                }
                // A pane session whose pane is gone is not offered: the queue
                // must never name a destination that is not there.
                let Some((terminal, thread_id)) = terminals.get(&surface_id) else {
                    continue;
                };
                let waited = session.waiting_since.map(|since| since.elapsed().as_secs());
                // A record the walk below reads: it lends its earlier wait and
                // nothing else. A shell's record the walk skips - the agent in
                // it not noticed yet - leaves the session to this door.
                if let Some(thread_id) = thread_id
                    && self
                        .thread_by_id(*thread_id)
                        .is_some_and(crate::app::agents_sidebar::is_agent_session)
                {
                    if let Some(secs) = waited {
                        hook_wait.insert(*thread_id, secs);
                    }
                    continue;
                }
                let state = match session.state {
                    AgentState::WaitingForInput => FactState::Waiting,
                    AgentState::Thinking | AgentState::Stalled => FactState::Running,
                    AgentState::Errored => FactState::Failed,
                    _ => FactState::Idle,
                };
                let state_secs = match state {
                    FactState::Waiting => waited,
                    FactState::Running => session.turn_started.map(|t| t.elapsed().as_secs()),
                    _ => None,
                };
                facts.push(SessionFact {
                    key: SessionKey::Pane(surface_id),
                    ws_idx,
                    rail_rank: usize::MAX,
                    name: crate::pane::Pane::tab_title(
                        &crate::pane::TabContent::Terminal(terminal.clone()),
                        cx,
                    ),
                    kind: SessionKind::Agent,
                    state,
                    state_secs,
                    unread_secs: None,
                    opened_by: None,
                    background_shells: 0,
                    shown_secs: None,
                    ended_secs: None,
                    text: match state {
                        FactState::Waiting => Some(
                            session
                                .message
                                .clone()
                                .unwrap_or_else(|| WAITING_WORDS.to_string()),
                        ),
                        _ => None,
                    },
                });
            }
        }

        for (ws_idx, ws) in self.workspaces.iter().enumerate() {
            let order = crate::app::agents_sidebar::surface_row_order(&ws.threads);
            for (rail_rank, &thread_idx) in
                order.agents.iter().chain(order.shells.iter()).enumerate()
            {
                let Some(thread) = ws.threads.get(thread_idx) else {
                    continue;
                };
                // A shell is in the queue while it runs a command, as a quiet
                // row of Working, and not at its prompt: an idle shell needs
                // nobody. A shell in which somebody started an agent is an
                // agent session.
                if !crate::app::agents_sidebar::is_agent_session(thread) {
                    let Some(command) =
                        crate::app::running_census::thread_shell_command(thread, now)
                    else {
                        // At its prompt it needs nobody, so it is not in the
                        // queue - unless it is open on the right, where a
                        // terminal just started from the Overview is: it is
                        // an idle row then, rather than a column that closes
                        // because its session has no row.
                        let open = self.overview.as_ref().is_some_and(|state| {
                            state.panes.keys().contains(&SessionKey::Surface(thread.id))
                        });
                        if open {
                            facts.push(SessionFact {
                                key: SessionKey::Surface(thread.id),
                                ws_idx,
                                rail_rank,
                                name: session_name(thread),
                                kind: SessionKind::Shell { command: None },
                                state: FactState::Idle,
                                state_secs: None,
                                unread_secs: None,
                                opened_by: self.overview_opener(thread),
                                text: None,
                                background_shells: 0,
                                shown_secs: None,
                                ended_secs: None,
                            });
                        }
                        continue;
                    };
                    facts.push(SessionFact {
                        key: SessionKey::Surface(thread.id),
                        ws_idx,
                        rail_rank,
                        name: session_name(thread),
                        kind: SessionKind::Shell {
                            command: Some(command.command),
                        },
                        state: FactState::Running,
                        state_secs: command.secs,
                        unread_secs: None,
                        opened_by: self.overview_opener(thread),
                        text: None,
                        background_shells: 0,
                        shown_secs: None,
                        ended_secs: None,
                    });
                    continue;
                }
                let state = match thread.status {
                    ThreadStatus::Starting => FactState::Starting,
                    ThreadStatus::Thinking => FactState::Running,
                    ThreadStatus::WaitingForInput => FactState::Waiting,
                    ThreadStatus::Failed => FactState::Failed,
                    ThreadStatus::Idle => FactState::Idle,
                };
                let observed = thread
                    .status_since_secs()
                    .and_then(|since| u64::try_from(now - since).ok());
                let state_secs = match (state, hook_wait.get(&thread.id)) {
                    (FactState::Waiting, Some(&hook)) => {
                        Some(observed.map_or(hook, |o| o.max(hook)))
                    }
                    _ => observed,
                };
                facts.push(SessionFact {
                    key: SessionKey::Surface(thread.id),
                    ws_idx,
                    rail_rank,
                    name: session_name(thread),
                    kind: SessionKind::Agent,
                    state,
                    state_secs,
                    unread_secs: thread
                        .finished_unseen
                        .map(|mark| mark.at.elapsed().as_secs()),
                    opened_by: self.overview_opener(thread),
                    background_shells: thread.rail.shells_beside_idle(thread.status),
                    ended_secs: thread.turn_ended_at.map(|at| at.elapsed().as_secs()),
                    shown_secs: thread
                        .shown_secs
                        .and_then(|shown| u64::try_from(now - shown).ok()),
                    text: match state {
                        FactState::Waiting => Some(
                            thread
                                .rail
                                .waiting_message
                                .clone()
                                .unwrap_or_else(|| WAITING_WORDS.to_string()),
                        ),
                        _ => None,
                    },
                });
            }
        }
        (facts, projects)
    }

    fn overview_opener(&self, thread: &crate::project::Thread) -> Option<Opener> {
        thread.opened_by.as_ref().map(|by| Opener {
            id: by.id,
            // The opener's name as it is now, and the one kept in the record
            // once the opener is gone.
            name: self
                .thread_by_id(by.id)
                .map(session_name)
                .unwrap_or_else(|| by.title.clone()),
        })
    }
}

/// What a waiting row says when the agent did not say what it asks. Codex's
/// question cannot be read from its files, and saying nothing would look like
/// a row with its text missing.
const WAITING_WORDS: &str = "waiting for input";

/// The name the rail gives a session.
pub(crate) fn session_name(thread: &crate::project::Thread) -> String {
    crate::project::clean_sidebar_title(&thread.title).unwrap_or_else(|| thread.title.clone())
}
