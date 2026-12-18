//! The rail beside the Overview.
//!
//! The rail thins to the projects with something going on - a session at
//! work, waiting, failed or with a result nobody has read - each with one dot
//! for the most pressing of them. The quiet ones fold behind a count. A click
//! on a project shows its sessions in the queue, and the rail marks it; the
//! filter's `×` or `All projects` shows every project again.

use gpui::{
    AnyElement, ClickEvent, Context, InteractiveElement, IntoElement, ParentElement, SharedString,
    Styled, div, prelude::*,
};

use crate::SplitlaneApp;
use crate::app::overview::model::{FactState, SessionFact};
use crate::ui_primitives::{AnimatedHoverExt, lerp_color};
use crate::ui_tokens as tok;

/// The most pressing thing in one project, for its dot in the thin rail.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum ProjectPulse {
    Working,
    Unread,
    Waiting,
    Failed,
}

/// Each project's pulse, by index; `None` for a quiet one. Pure - unit-tested.
pub(crate) fn project_pulses(facts: &[SessionFact], projects: usize) -> Vec<Option<ProjectPulse>> {
    let mut pulses = vec![None; projects];
    for fact in facts {
        let pulse = match fact.state {
            FactState::Failed => Some(ProjectPulse::Failed),
            FactState::Waiting => Some(ProjectPulse::Waiting),
            FactState::Starting | FactState::Running => Some(ProjectPulse::Working),
            FactState::Idle if fact.unread_secs.is_some() => Some(ProjectPulse::Unread),
            FactState::Idle => None,
        };
        if let Some(slot) = pulses.get_mut(fact.ws_idx) {
            *slot = (*slot).max(pulse);
        }
    }
    pulses
}

impl SplitlaneApp {
    /// The thin rail: the projects with something going on, and a fold for
    /// the rest.
    pub(crate) fn render_overview_rail_list(
        &self,
        ui: crate::theme::UiColors,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (facts, _) = self.overview_facts(cx);
        let pulses = project_pulses(&facts, self.workspaces.len());
        let all = self
            .overview
            .as_ref()
            .is_some_and(|state| state.all_projects);
        let mut order: Vec<usize> = Self::compute_display_order(&self.workspaces);
        let positions = self.rail_project_positions();
        order.sort_by_key(|ws_idx| positions.get(ws_idx).copied().unwrap_or(usize::MAX));
        // General stands under everything, folded or not: it is the way in
        // for a session without a project.
        let general = self.general_idx();
        order.retain(|&ws_idx| Some(ws_idx) != general);
        // The project the queue is filtered to stays in sight while it is
        // quiet, so the rail can say which one is showing.
        let picked = self.overview_filtered_project();
        let quiet = order
            .iter()
            .filter(|&&ws_idx| pulses[ws_idx].is_none() && Some(ws_idx) != picked)
            .count();

        let mut list = div()
            .flex_none()
            .w_full()
            .flex()
            .flex_col()
            .gap(tok::space::XS);
        let eyebrow = if all {
            Some("PROJECTS")
        } else {
            // A quiet project kept in sight because it is picked is not
            // active, and must not raise the heading alone.
            order
                .iter()
                .any(|&ws_idx| pulses[ws_idx].is_some())
                .then_some("ACTIVE")
        };
        if let Some(eyebrow) = eyebrow {
            list = list.child(
                div()
                    .px(tok::space::LG)
                    .pt(tok::space::SECTION)
                    .pb(tok::space::SM)
                    .child(crate::ui_primitives::section_eyebrow(
                        eyebrow.to_string(),
                        ui,
                    )),
            );
        }
        for &ws_idx in &order {
            let pulse = pulses[ws_idx];
            if pulse.is_none() && !all && Some(ws_idx) != picked {
                continue;
            }
            list = list.child(self.overview_rail_project(ws_idx, pulse, false, ui, cx));
        }
        if quiet > 0 {
            let label = if all {
                "Hide quiet projects".to_string()
            } else {
                format!(
                    "{quiet} quiet {} \u{b7} Show all",
                    if quiet == 1 { "project" } else { "projects" }
                )
            };
            list = list.child(
                div()
                    .id("rail-overview-quiet")
                    .flex()
                    .items_center()
                    .h(tok::row::PROJECT)
                    .px(tok::space::LG)
                    .rounded(tok::radius::SMALL)
                    .text_size(tok::text::CONTROL)
                    .text_color(ui.text_tertiary)
                    .cursor_pointer()
                    .hover(|style| style.bg(ui.subtle))
                    .child(label)
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        if let Some(state) = this.overview.as_mut() {
                            state.all_projects = !state.all_projects;
                        }
                        cx.notify();
                    })),
            );
        }
        if let Some(ws_idx) = general {
            list = list.child(self.overview_rail_project(ws_idx, pulses[ws_idx], true, ui, cx));
        }
        // The way to a new project, which the rail of panes had in its
        // header and this rail did not: only `⌘⇧O` reached it.
        let chord = self
            .shortcut_for_action("new_workspace")
            .map(|key| SharedString::from(key.to_string()));
        list = list.child(
            div()
                .id("rail-overview-new-project")
                .flex()
                .items_center()
                .gap(tok::space::LG)
                .h(tok::row::PROJECT)
                .px(tok::space::LG)
                .rounded(tok::radius::SMALL)
                .text_size(tok::text::CONTROL)
                .text_color(ui.text_tertiary)
                .cursor_pointer()
                .hover(|style| style.bg(ui.subtle))
                .child(
                    div()
                        .flex_none()
                        .w(tok::overview::MARK_W)
                        .flex()
                        .justify_center()
                        .child(
                            gpui::svg()
                                .size(tok::mono::INLINE)
                                .path("icons/plus.svg")
                                .text_color(ui.text_tertiary),
                        ),
                )
                .child(div().flex_1().min_w_0().truncate().child("New project"))
                .children(chord.map(|chord| {
                    div()
                        .flex_none()
                        .font_family(tok::font::MONO)
                        .text_size(tok::mono::LABEL)
                        .text_color(ui.dim)
                        .child(chord)
                }))
                .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                    this.create_workspace_with_picker(window, cx);
                })),
        );
        div()
            .id("rail-overview-list")
            .flex_1()
            .min_w_0()
            .overflow_x_hidden()
            .overflow_y_scroll()
            .px(tok::space::MD)
            // The `Overview` row above used to give the list its top margin.
            .pt(tok::space::SM)
            .pb(tok::space::MD)
            .child(list)
            .into_any_element()
    }

    fn overview_rail_project(
        &self,
        ws_idx: usize,
        pulse: Option<ProjectPulse>,
        general: bool,
        ui: crate::theme::UiColors,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        use crate::app::announce::DotFill;
        let Some(ws) = self.workspaces.get(ws_idx) else {
            return div().into_any_element();
        };
        let title = ws.title.clone();
        let fill = match pulse {
            Some(ProjectPulse::Failed) => DotFill::Solid(ui.agent_error),
            Some(ProjectPulse::Waiting) => DotFill::Solid(ui.attention),
            Some(ProjectPulse::Unread) => DotFill::Ring(ui.accent),
            Some(ProjectPulse::Working) => DotFill::Solid(ui.accent),
            None => DotFill::Solid(ui.faint.opacity(0.5)),
        };
        let project_id = ws.id;
        let rename_input = (self.agents_view.agents_renaming
            == Some(crate::app::agents_sidebar::AgentsRenameTarget::Project { ws_idx }))
        .then(|| self.agents_view.agents_rename_input.clone())
        .flatten();
        let selected = self.overview_filtered_project() == Some(ws_idx);
        let resting = if selected {
            crate::app::constants::sidebar_tab_active_background()
        } else {
            ui.subtle.opacity(0.0)
        };
        div()
            .id(SharedString::from(format!(
                "rail-overview-project-{project_id}"
            )))
            .flex()
            .items_center()
            .gap(tok::space::LG)
            .h(tok::row::PROJECT)
            .px(tok::space::LG)
            .rounded(tok::radius::SMALL)
            .bg(resting)
            .text_size(tok::text::ROW)
            .text_color(if selected {
                ui.text
            } else if pulse.is_some() {
                ui.text_secondary
            } else {
                ui.text_tertiary
            })
            .child(
                div()
                    .flex_none()
                    .w(tok::overview::MARK_W)
                    .h(tok::overview::MARK_H)
                    .flex()
                    .items_center()
                    .justify_center()
                    .map(|mark| {
                        // General has no letters to tell it apart: it is not
                        // one project among others but the way in without
                        // one, and its sign says so.
                        if general {
                            mark.child(
                                gpui::svg()
                                    .size(tok::mono::INLINE)
                                    .path("icons/message.svg")
                                    .text_color(ui.text_tertiary),
                            )
                        } else {
                            mark.rounded(tok::radius::BADGE)
                                .bg(ui.tag_fill)
                                .font_family(tok::font::MONO)
                                .text_size(tok::mono::HINT)
                                .text_color(ui.text_secondary)
                                .child(crate::app::overview::view::project_mark(&title))
                        }
                    }),
            )
            .child(match rename_input {
                // Committed, not dropped, when a click lands elsewhere: what
                // was typed is what the person meant, as in a column's title.
                Some(input) => div()
                    .flex_1()
                    .min_w_0()
                    .bg(ui.overlay)
                    .px_1()
                    .rounded(tok::radius::METER)
                    .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                        this.commit_agents_rename(cx);
                    }))
                    .child(input)
                    .into_any_element(),
                None => div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(title)
                    .into_any_element(),
            })
            // A quiet General carries no dot: a dot there would be read as a
            // state it does not have.
            .when(!(general && pulse.is_none()), |row| {
                row.child(crate::app::announce::announceable_dot(
                    SharedString::from(format!("rail-overview-dot-{project_id}")),
                    tok::overview::PROJECT_DOT,
                    fill,
                    ui.attention,
                    None,
                ))
            })
            .cursor_pointer()
            .animated_hover(move |style, delta| {
                style.bg(lerp_color(resting, ui.subtle, delta));
            })
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                this.select_workspace(ws_idx, window, cx);
            }))
            // The project's menu: delete it, copy its path, rename it, and
            // the rest the old rail's right-click carried. General is not a
            // project and has none.
            .when(!general, |row| {
                row.on_mouse_down(
                    gpui::MouseButton::Right,
                    cx.listener(move |this, event: &gpui::MouseDownEvent, _, cx| {
                        this.commit_agents_rename(cx);
                        this.open_agents_project_menu(ws_idx, event.position, cx);
                        cx.stop_propagation();
                    }),
                )
            })
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::overview::model::{SessionKey, SessionKind};

    fn fact(ws_idx: usize, state: FactState, unread: bool) -> SessionFact {
        SessionFact {
            background_shells: 0,
            shown_secs: None,
            ended_secs: None,
            key: SessionKey::Surface(ws_idx as u64 * 10 + state as u64),
            ws_idx,
            rail_rank: 0,
            name: String::new(),
            kind: SessionKind::Agent,
            state,
            state_secs: None,
            unread_secs: unread.then_some(60),
            opened_by: None,
            text: None,
        }
    }

    #[test]
    fn a_project_takes_its_most_pressing_session() {
        let facts = [
            fact(0, FactState::Running, false),
            fact(0, FactState::Waiting, false),
            fact(1, FactState::Idle, true),
            fact(1, FactState::Running, false),
            fact(2, FactState::Idle, false),
            fact(3, FactState::Failed, false),
            fact(3, FactState::Waiting, false),
        ];
        assert_eq!(
            project_pulses(&facts, 5),
            vec![
                Some(ProjectPulse::Waiting),
                Some(ProjectPulse::Unread),
                None,
                Some(ProjectPulse::Failed),
                None,
            ]
        );
    }
}
