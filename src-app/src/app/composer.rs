//! Prompt Composer (CLI Cockpit).
//!
//! A multi-line prompt bar anchored to the bottom edge of the
//! focused pane. Delivery goes through the hardened text injection path
//! (`TerminalView::inject_text`) so embedded newlines stay literal - the
//! prompt lands PRE-FILLED in the agent's input box and is NEVER submitted
//! by default. `secondary-enter` is the explicit, documented
//! deliver-then-submit gesture (a separate `\r` write), unavailable in
//! broadcast mode.
//!
//! Targeting a generating (`Thinking`) session - single-pane or any
//! broadcast member - queues the prompt in a per-pane latest-wins buffer
//! (`BroadcastState::pending`) flushed on the session's next transition out
//! of `Thinking`. The flush runs in [`SplitlaneApp::agent_sessions_changed`],
//! called from the `ai.*` hook handlers on the GPUI main thread (serialized
//! no race between transition and flush), and only ever pre-fills.

use std::collections::HashSet;
use std::rc::Rc;

use gpui::{App, Context, Entity, SharedString, WeakEntity};

use crate::SplitlaneApp;
use crate::app::broadcast::state_blocks_delivery;
use crate::app::ipc_handler::find_terminal_by_surface_id;
use crate::pane::Pane;
use crate::widgets::text_area::TextArea;

/// Live Composer session owned by `SplitlaneApp` - the source of truth. The
/// target pane renders the pushed [`ComposerSlot`] snapshot.
pub(crate) struct ComposerState {
    pub(crate) input: Entity<TextArea>,
    /// Weak: the pane can close while the user is typing - validation then
    /// degrades to a clean no-op and the overlay closes.
    pub(crate) target: WeakEntity<Pane>,
    /// Broadcast mode toggle: deliver to every ready member of the
    /// active group instead of the single target pane.
    pub(crate) broadcast: bool,
}

/// Render payload pushed into the target [`Pane`]. The pane stays dumb (no
/// access to app state); the closures route user gestures back to
/// `SplitlaneApp` through a weak handle. Re-pushed by
/// [`SplitlaneApp::refresh_composer_slot`] whenever sessions or groups
/// change, so `busy` / `group_label` / `pending_count` track live state.
#[derive(Clone)]
pub(crate) struct ComposerSlot {
    pub(crate) input: Entity<TextArea>,
    pub(crate) broadcast: bool,
    /// The target pane's mapped session is `Thinking`: the state chip warns
    /// that validation will queue instead of delivering (the chip carries the
    /// unified buffering semantics shared with broadcast).
    pub(crate) busy: bool,
    /// Who this goes to - the target surface's own name. The overlay names
    /// its addressee because it is the one place in the app where the user
    /// writes to a session without looking at it.
    pub(crate) addressee: SharedString,
    /// "name · N members" for the active group, `None` when no group is
    /// defined yet.
    pub(crate) group_label: Option<SharedString>,
    /// Number of queued prompts (drives the cancel affordance).
    pub(crate) pending_count: usize,
    pub(crate) dismiss: Rc<dyn Fn(&mut App)>,
    pub(crate) toggle_broadcast: Rc<dyn Fn(&mut App)>,
    pub(crate) cancel_pending: Rc<dyn Fn(&mut App)>,
}

impl SplitlaneApp {
    /// `true` when a session mapped to `surface_id` is generating - the only
    /// state in which delivery must be withheld (a prompt typed into a
    /// generating agent corrupts its stdin). Sessions without a resolved
    /// surface never block anything (they cannot be attributed to a pane).
    pub(crate) fn surface_busy(&self, surface_id: u64) -> bool {
        self.workspaces.iter().any(|ws| {
            ws.agent_sessions
                .values()
                .any(|s| s.surface_id == Some(surface_id) && state_blocks_delivery(&s.state))
        })
    }

    /// Close the Composer, clear the pushed slot and hand focus back to the
    /// target pane's terminal (via the existing one-shot
    /// `pending_pane_focus`, consumed by `render` which owns a `Window`).
    pub(crate) fn close_composer(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.composer.take() else {
            return;
        };
        if let Some(pane) = state.target.upgrade() {
            pane.update(cx, |p, cx| p.set_composer_slot(None, cx));
            self.pending_pane_focus = Some(pane);
        }
        cx.notify();
    }

    /// Toggle the Composer's broadcast mode. Requires an active
    /// group - otherwise points the user at the picker instead of silently
    /// doing nothing.
    pub(crate) fn toggle_composer_broadcast(&mut self, cx: &mut Context<Self>) {
        if self.composer.is_none() {
            return;
        }
        let has_group = self
            .broadcast
            .active
            .is_some_and(|i| i < self.broadcast.groups.len());
        if !has_group {
            self.show_toast("No broadcast group - open the group picker first", cx);
            return;
        }
        if let Some(state) = &mut self.composer {
            state.broadcast = !state.broadcast;
        }
        self.refresh_composer_slot(cx);
        cx.notify();
    }

    /// Drop every queued prompt (Composer cancel affordance).
    pub(crate) fn cancel_all_pending(&mut self, cx: &mut Context<Self>) {
        if self.broadcast.pending.is_empty() {
            return;
        }
        self.broadcast.pending.clear();
        self.sync_pending_chips(cx);
        self.refresh_composer_slot(cx);
        cx.notify();
    }

    /// Drop the queued prompt of one terminal (pane context-menu cancel).
    pub(crate) fn cancel_pending_for(&mut self, surface_id: u64, cx: &mut Context<Self>) {
        if self.broadcast.pending.remove(&surface_id).is_some() {
            self.sync_pending_chips(cx);
            self.refresh_composer_slot(cx);
            cx.notify();
        }
    }

    /// Recompute the pushed [`ComposerSlot`] from live state. Cheap no-op
    /// when the Composer is closed; closes it when the target pane died.
    pub(crate) fn refresh_composer_slot(&mut self, cx: &mut Context<Self>) {
        let (target, input, broadcast) = match &self.composer {
            Some(s) => (s.target.clone(), s.input.clone(), s.broadcast),
            None => return,
        };
        let Some(pane) = target.upgrade() else {
            self.close_composer(cx);
            return;
        };
        let busy = pane
            .read(cx)
            .active_terminal_opt()
            .is_some_and(|t| self.surface_busy(t.entity_id().as_u64()));
        let group_label = self
            .broadcast
            .active
            .and_then(|i| self.broadcast.groups.get(i))
            .map(|g| {
                let count = self.live_active_group_members(cx).len();
                SharedString::from(format!(
                    "{} · {count} member{}",
                    g.name,
                    if count == 1 { "" } else { "s" }
                ))
            });
        let weak = cx.entity().downgrade();
        let dismiss = Rc::new({
            let w = weak.clone();
            move |cx: &mut App| {
                let _ = w.update(cx, |app, cx| app.close_composer(cx));
            }
        });
        let toggle_broadcast = Rc::new({
            let w = weak.clone();
            move |cx: &mut App| {
                let _ = w.update(cx, |app, cx| app.toggle_composer_broadcast(cx));
            }
        });
        let cancel_pending = Rc::new({
            let w = weak.clone();
            move |cx: &mut App| {
                let _ = w.update(cx, |app, cx| app.cancel_all_pending(cx));
            }
        });
        let addressee = pane
            .read(cx)
            .active_terminal_opt()
            .and_then(|term| term.read(cx).agent_thread_id)
            .and_then(|thread_id| self.thread_by_id(thread_id))
            .map(|thread| {
                crate::project::clean_sidebar_title(&thread.title)
                    .unwrap_or_else(|| thread.title.clone())
            })
            .map(SharedString::from)
            .unwrap_or_else(|| SharedString::from("this pane"));
        let slot = ComposerSlot {
            input,
            addressee,
            broadcast,
            busy,
            group_label,
            pending_count: self.broadcast.pending.len(),
            dismiss,
            toggle_broadcast,
            cancel_pending,
        };
        pane.update(cx, |p, cx| p.set_composer_slot(Some(slot), cx));
    }

    /// Flush every queued prompt whose target is no longer generating -
    /// PREFILL ONLY, never a CR. Buffers whose terminal disappeared
    /// are dropped silently. Idempotent and cheap when nothing
    /// is queued; called on every agent-session transition (main thread, so
    /// transition and flush are serialized).
    pub(crate) fn flush_pending_prefill(&mut self, cx: &mut Context<Self>) {
        if self.broadcast.pending.is_empty() {
            return;
        }
        let ids: Vec<u64> = self.broadcast.pending.keys().copied().collect();
        let mut changed = false;
        for sid in ids {
            let Some(term) = find_terminal_by_surface_id(&self.workspaces, sid, cx) else {
                self.broadcast.pending.remove(&sid);
                changed = true;
                continue;
            };
            if self.surface_busy(sid) {
                continue;
            }
            if let Some(text) = self.broadcast.pending.remove(&sid) {
                term.read(cx).inject_text(&text);
                changed = true;
            }
        }
        if changed {
            self.sync_pending_chips(cx);
            cx.notify();
        }
    }

    /// Push the queued-prompt indicator down into the panes (tab chip).
    /// Mirrors `sync_attention`: recomputed idempotently from
    /// the pending-buffer truth.
    pub(crate) fn sync_pending_chips(&self, cx: &mut Context<Self>) {
        for ws in &self.workspaces {
            if let Some(root) = &ws.root {
                for pane in root.collect_leaves() {
                    let subset: HashSet<gpui::EntityId> = pane
                        .read(cx)
                        .terminals()
                        .filter(|t| self.broadcast.pending.contains_key(&t.entity_id().as_u64()))
                        .map(|t| t.entity_id())
                        .collect();
                    pane.update(cx, |p, cx| p.set_pending_prefill(subset, cx));
                }
            }
        }
    }

    /// One hook for every agent-session mutation site (`ai.*` handlers,
    /// auto-clear, surface resolution, stale-PID sweep): flush newly
    /// deliverable buffers, then refresh the Composer's live chip.
    pub(crate) fn agent_sessions_changed(&mut self, cx: &mut Context<Self>) {
        self.flush_pending_prefill(cx);
        self.refresh_composer_slot(cx);
    }
}
