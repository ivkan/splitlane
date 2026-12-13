//! A new session from the Overview: which project, which agent, and what to
//! do, in one card under the `+` in its header (also `⌘N` while it is open).
//!
//! The project is chosen, never guessed from the task: what is chosen first is
//! the project the filter shows, else the selected row's, else the one the
//! Overview last started a session in, else the one on screen. General is
//! always the last choice, for a session that belongs to no project. The agent
//! is the project's own default, as `⌘N` in the panes starts it. The task is
//! optional; `⏎` starts with what is chosen.
//!
//! The session starts in the rail, not in a pane - the Overview is where the
//! person is - and is selected, so its terminal is the right side at once. A
//! project that gives each session its own branch makes the branch first, as
//! everywhere else; the session waits for it as a row that is starting.

use gpui::{
    AnyElement, ClickEvent, Context, Entity, InteractiveElement, IntoElement, KeyDownEvent,
    ParentElement, SharedString, Styled, Window, div, prelude::*,
};

use crate::SplitlaneApp;
use crate::agent_launcher::TerminalAgent;
use crate::app::agents_sidebar::create::STREAMING_AGENTS;
use crate::app::overview::model::{OverviewFilter, SessionKey};
use crate::ui_tokens as tok;
use crate::widgets::text_input::TextInput;

/// The card while it is open.
pub(crate) struct NewSession {
    /// The chosen project, by id: an index moves when a project closes.
    pub(crate) project: u64,
    pub(crate) agent: TerminalAgent,
    pub(crate) task: Entity<TextInput>,
}

/// What the journal records as the way an Overview session was started.
const VIA: &str = "overview";

impl SplitlaneApp {
    /// The agents the card offers: the ones that are installed and shown.
    fn new_session_agents(&self) -> Vec<TerminalAgent> {
        STREAMING_AGENTS
            .into_iter()
            .filter(|agent| agent.is_visible(&self.cached_config) && agent.is_installed())
            .collect()
    }

    /// The projects the card lists, in the rail's order, General last.
    fn new_session_projects(&self) -> Vec<usize> {
        let positions = self.rail_project_positions();
        let mut order: Vec<usize> = (0..self.workspaces.len()).collect();
        order.sort_by_key(|ws_idx| positions.get(ws_idx).copied().unwrap_or(usize::MAX));
        if let Some(general) = self.general_idx() {
            order.retain(|&ws_idx| ws_idx != general);
            order.push(general);
        }
        order
    }

    /// The project chosen when the card opens.
    fn new_session_first_project(&self, cx: &Context<Self>) -> Option<usize> {
        let state = self.overview.as_ref()?;
        let open = |id: u64| self.workspaces.iter().position(|ws| ws.id == id);
        if let OverviewFilter::Project(ws_idx) = self.resolve_overview_filter() {
            return Some(ws_idx);
        }
        if let Some(key) = state.selected {
            let (facts, _) = self.overview_facts(cx);
            if let Some(fact) = facts.iter().find(|fact| fact.key == key) {
                return Some(fact.ws_idx);
            }
        }
        self.overview_last_project
            .and_then(open)
            .or_else(|| (self.active_idx < self.workspaces.len()).then_some(self.active_idx))
            .or_else(|| self.general_idx())
    }

    /// `+` and `⌘N` in the Overview: open the card, or close it.
    pub(crate) fn toggle_overview_new_session(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self
            .overview
            .as_ref()
            .is_some_and(|state| state.new_session.is_some())
        {
            self.close_overview_new_session(window, cx);
            return;
        }
        let Some(ws_idx) = self.new_session_first_project(cx) else {
            self.show_toast("Open a project to start a session in", cx);
            return;
        };
        let agents = self.new_session_agents();
        let Some(agent) = self
            .default_agent_for(ws_idx)
            .filter(|agent| agents.contains(agent))
            .or_else(|| agents.first().copied())
        else {
            self.show_toast("Neither Claude Code nor Codex is installed", cx);
            return;
        };
        let task = cx.new(|cx| TextInput::new("", "What should it do? Optional", cx));
        let focus = task.read(cx).focus_handle.clone();
        let project = self.workspaces[ws_idx].id;
        if let Some(state) = self.overview.as_mut() {
            state.filter_open = false;
            state.new_session = Some(NewSession {
                project,
                agent,
                task,
            });
        }
        window.focus(&focus, cx);
        cx.notify();
    }

    fn close_overview_new_session(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(state) = self.overview.as_mut() {
            state.new_session = None;
        }
        self.overview_focus.focus(window, cx);
        cx.notify();
    }

    /// The card's keys, ahead of the queue's while it is open. Returns
    /// whether the key was the card's; anything else - the task's own
    /// letters and digits - goes on to the field, and never to the queue,
    /// where a digit would answer the selected session.
    pub(crate) fn handle_overview_new_session_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(card) = self.overview.as_ref().and_then(|s| s.new_session.as_ref()) else {
            return false;
        };
        let modifiers = event.keystroke.modifiers;
        match event.keystroke.key.as_str() {
            "escape" => self.close_overview_new_session(window, cx),
            "enter" if !modifiers.modified() => self.start_overview_new_session(window, cx),
            key @ ("up" | "down") if !modifiers.modified() => {
                let projects = self.new_session_projects();
                let at = projects
                    .iter()
                    .position(|&ws_idx| self.workspaces[ws_idx].id == card.project);
                let next = match (key, at) {
                    ("down", Some(at)) => (at + 1).min(projects.len().saturating_sub(1)),
                    ("up", Some(at)) => at.saturating_sub(1),
                    _ => 0,
                };
                if let Some(&ws_idx) = projects.get(next) {
                    self.choose_new_session_project(ws_idx, cx);
                }
            }
            "tab" => {
                let agents = self.new_session_agents();
                if let Some(at) = agents.iter().position(|agent| *agent == card.agent) {
                    let step = if modifiers.shift { agents.len() - 1 } else { 1 };
                    let agent = agents[(at + step) % agents.len()];
                    if let Some(card) = self.overview.as_mut().and_then(|s| s.new_session.as_mut())
                    {
                        card.agent = agent;
                    }
                    cx.notify();
                }
            }
            _ => return false,
        }
        true
    }

    fn choose_new_session_project(&mut self, ws_idx: usize, cx: &mut Context<Self>) {
        let Some(project) = self.workspaces.get(ws_idx).map(|ws| ws.id) else {
            return;
        };
        let agents = self.new_session_agents();
        // A project with an agent of its own gets it, as `⌘N` there would.
        let preferred = self
            .default_agent_for(ws_idx)
            .filter(|agent| agents.contains(agent));
        if let Some(card) = self.overview.as_mut().and_then(|s| s.new_session.as_mut()) {
            card.project = project;
            if let Some(agent) = preferred {
                card.agent = agent;
            }
        }
        cx.notify();
    }

    /// `⏎` or `Start`: start the session the card describes and select it.
    fn start_overview_new_session(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(card) = self.overview.as_mut().and_then(|s| s.new_session.take()) else {
            return;
        };
        self.overview_focus.focus(window, cx);
        let Some(ws_idx) = self.workspaces.iter().position(|ws| ws.id == card.project) else {
            self.show_toast("That project is not open any more", cx);
            return;
        };
        let task = card.task.read(cx).value();
        let prompt = Some(task.trim().to_string()).filter(|task| !task.is_empty());
        if let Some(thread_id) = self.start_overview_session(ws_idx, card.agent, prompt, cx) {
            self.overview_select(SessionKey::Surface(thread_id), cx);
        }
        cx.notify();
    }

    /// Start a session in a project from the Overview, in the rail. Returns
    /// its record's id, also while it waits for its branch.
    fn start_overview_session(
        &mut self,
        ws_idx: usize,
        agent: TerminalAgent,
        prompt: Option<String>,
        cx: &mut Context<Self>,
    ) -> Option<u64> {
        if !agent.is_installed() {
            self.show_toast(format!("{} is not installed", agent.display_name()), cx);
            return None;
        }
        let thread_id =
            match self.add_terminal_thread(ws_idx, agent.display_name(), Some(agent), cx) {
                Ok(id) => id,
                Err(err) => {
                    self.show_toast(format!("Could not start a session: {err:?}"), cx);
                    return None;
                }
            };
        self.overview_last_project = self.workspaces.get(ws_idx).map(|ws| ws.id);
        if self.give_session_own_worktree(ws_idx, thread_id, cx) {
            self.overview_awaiting_worktree.insert(thread_id, prompt);
            self.save_session(cx);
            return Some(thread_id);
        }
        self.start_overview_session_or_drop(thread_id, prompt, cx)
            .then_some(thread_id)
    }

    /// Start the terminal of a session the Overview started; when none can
    /// be made, the row goes rather than stay as a session that never ran.
    pub(crate) fn start_overview_session_or_drop(
        &mut self,
        thread_id: u64,
        prompt: Option<String>,
        cx: &mut Context<Self>,
    ) -> bool {
        if self
            .start_session_in_rail(thread_id, prompt, VIA, "person", cx)
            .is_some()
        {
            return true;
        }
        if let Some(ws_idx) = self
            .workspaces
            .iter()
            .position(|ws| ws.threads.iter().any(|t| t.id == thread_id))
            && let Some(thread_idx) = self.thread_index_by_id(ws_idx, thread_id)
        {
            let _ = self.remove_thread(ws_idx, thread_idx, cx);
            self.save_session(cx);
        }
        self.show_toast("The session could not be started", cx);
        false
    }

    /// A session from the Overview whose branch could not be made starts in
    /// the project folder, with a word about why: the person asked for a
    /// session, and the branch was the project's habit, not their request.
    pub(crate) fn start_overview_session_without_branch(
        &mut self,
        thread_id: u64,
        prompt: Option<String>,
        error: &str,
        cx: &mut Context<Self>,
    ) {
        if let Some(thread) = self.thread_by_id_mut(thread_id) {
            thread.worktree_pending = None;
            thread.worktree_failed = None;
        }
        self.show_toast(
            format!("No branch for the new session ({error}); it runs in the project folder"),
            cx,
        );
        self.start_overview_session_or_drop(thread_id, prompt, cx);
    }

    /// The `+` in the Overview's header.
    pub(crate) fn render_overview_new_session_button(
        &self,
        ui: crate::theme::UiColors,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let open = self
            .overview
            .as_ref()
            .is_some_and(|state| state.new_session.is_some());
        let tip = match self.shortcut_for_action("new_agent") {
            Some(chord) => format!("New session  {chord}"),
            None => "New session".to_string(),
        };
        div()
            .id("overview-new-session")
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .size(tok::row::PROJECT)
            .rounded(tok::radius::CONTROL)
            .border_1()
            .border_color(if open { ui.border_hover } else { ui.border })
            .cursor_pointer()
            .hover(|style| style.bg(ui.subtle))
            .tooltip(crate::ui_primitives::text_tooltip(tip))
            .child(
                gpui::svg()
                    .size(tok::mono::INLINE)
                    .path("icons/plus.svg")
                    .text_color(ui.text_secondary),
            )
            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                this.toggle_overview_new_session(window, cx);
            }))
            .into_any_element()
    }

    /// The card under the `+`.
    pub(crate) fn render_overview_new_session(
        &self,
        ui: crate::theme::UiColors,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let card = self.overview.as_ref()?.new_session.as_ref()?;
        let eyebrow = |text: &str| {
            div()
                .px(tok::space::MD)
                .pt(tok::space::LG)
                .pb(tok::space::XS)
                .child(crate::ui_primitives::section_eyebrow(text.to_string(), ui))
        };
        let general = self.general_idx();
        let mut projects = div()
            .id("overview-new-session-projects")
            .max_h(tok::overview::NEW_SESSION_LIST_MAX)
            .overflow_y_scroll()
            .flex()
            .flex_col();
        for ws_idx in self.new_session_projects() {
            let ws = &self.workspaces[ws_idx];
            let chosen = ws.id == card.project;
            let lead = if Some(ws_idx) == general {
                gpui::svg()
                    .size(tok::mono::INLINE)
                    .path("icons/bulb.svg")
                    .text_color(ui.text_tertiary)
                    .into_any_element()
            } else {
                div()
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
                    .child(crate::app::overview::view::project_mark(&ws.title))
                    .into_any_element()
            };
            projects = projects.child(
                div()
                    .id(SharedString::from(format!(
                        "overview-new-session-project-{}",
                        ws.id
                    )))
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
                    .child(
                        div()
                            .flex_none()
                            .w(tok::overview::MARK_W)
                            .flex()
                            .justify_center()
                            .child(lead),
                    )
                    .child(div().flex_1().min_w_0().truncate().child(ws.title.clone()))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.choose_new_session_project(ws_idx, cx);
                    })),
            );
        }
        let agents = self.new_session_agents().into_iter().map(|agent| {
            let chosen = agent == card.agent;
            div()
                .id(SharedString::from(format!(
                    "overview-new-session-agent-{}",
                    agent.tag()
                )))
                .flex()
                .items_center()
                .h(tok::row::PROJECT)
                .px(tok::space::LG)
                .rounded(tok::radius::CONTROL)
                .border_1()
                .border_color(if chosen { ui.border_hover } else { ui.border })
                .when(chosen, |chip| chip.bg(ui.list_selection))
                .text_size(tok::text::CONTROL)
                .text_color(if chosen { ui.text } else { ui.text_secondary })
                .cursor_pointer()
                .hover(|style| style.bg(ui.subtle))
                .child(agent.display_name())
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    if let Some(card) = this.overview.as_mut().and_then(|s| s.new_session.as_mut())
                    {
                        card.agent = agent;
                    }
                    cx.notify();
                }))
        });
        let start = div()
            .id("overview-new-session-start")
            .flex()
            .items_center()
            .gap(tok::space::SM)
            .h(tok::row::SEARCH)
            .px(tok::space::LG)
            .rounded(tok::radius::CONTROL)
            .bg(ui.accent)
            .text_size(tok::text::CONTROL)
            .font_weight(gpui::FontWeight::MEDIUM)
            .text_color(ui.on_accent)
            .cursor_pointer()
            .child("Start")
            .child(
                div()
                    .font_family(tok::font::MONO)
                    .text_size(tok::mono::LABEL)
                    .child("\u{23ce}"),
            )
            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                this.start_overview_new_session(window, cx);
            }));
        Some(
            div()
                .id("overview-new-session-card")
                .absolute()
                .top(tok::row::SEARCH + tok::space::XS)
                .right_0()
                .w(tok::overview::NEW_SESSION)
                .flex()
                .flex_col()
                .p(tok::space::SM)
                .rounded(tok::radius::MENU)
                .bg(ui.overlay)
                .border_1()
                .border_color(ui.border_dialog)
                .shadow(crate::ui_primitives::menu_shadow(ui))
                .occlude()
                .on_mouse_down_out(cx.listener(|this, _, window, cx| {
                    this.close_overview_new_session(window, cx);
                }))
                .child(eyebrow("PROJECT"))
                .child(projects)
                .child(eyebrow("AGENT"))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(tok::space::SM)
                        .px(tok::space::MD)
                        .children(agents),
                )
                .child(eyebrow("TASK"))
                .child(
                    div()
                        .mx(tok::space::MD)
                        .border_1()
                        .border_color(ui.border)
                        .rounded(tok::radius::CONTROL)
                        .px(tok::space::LG)
                        .py(tok::space::MD)
                        .text_size(tok::text::ROW)
                        .child(card.task.clone()),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_end()
                        .gap(tok::space::LG)
                        .px(tok::space::MD)
                        .pt(tok::space::LG)
                        .pb(tok::space::SM)
                        .child(
                            div()
                                .flex_1()
                                .text_size(tok::text::CAPTION)
                                .text_color(ui.muted)
                                .child("\u{2191}\u{2193} project \u{b7} tab agent"),
                        )
                        .child(start),
                )
                .into_any_element(),
        )
    }
}
