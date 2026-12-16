//! A session's question to a person - may it send messages to a session they
//! opened - in its column in the Overview.
//!
//! The pane drew it as a strip between its header and its terminal, and the
//! Overview draws no pane, so the question reached the queue (`Needs you`, a
//! notification) with nowhere to answer it. The strip is the pane's, moved:
//! between the column's header and the terminal, pushing the terminal down
//! rather than covering what the agent printed, and only in the column of the
//! session that asks - a wait is answered by going to the session that waits.

use gpui::{
    AnyElement, ClickEvent, Context, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, prelude::FluentBuilder,
};

use crate::SplitlaneApp;
use crate::app::overview::model::SessionKey;
use crate::ui_tokens as tok;

impl SplitlaneApp {
    /// The strip for `key`'s standing questions, or `None` when it asks none.
    pub(crate) fn render_overview_drive_questions(
        &self,
        key: SessionKey,
        ui: crate::theme::UiColors,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let SessionKey::Surface(asker) = key else {
            return None;
        };
        let questions = self.drive_questions_of(asker);
        let (heading, consequence) = crate::pane::drive_question_text(&questions)?;
        let several = questions.len() > 1;
        let button = |cx: &mut Context<Self>, row: usize, target: u64, allow: bool| {
            let base = div()
                .id((
                    if allow {
                        "overview-drive-allow"
                    } else {
                        "overview-drive-decline"
                    },
                    row,
                ))
                .flex_none()
                .px(tok::space::LG)
                .py(tok::space::XS)
                .rounded(tok::radius::CONTROL)
                .text_size(tok::text::CONTROL)
                .text_color(ui.text)
                .border_1()
                .cursor_pointer()
                .child(if allow { "Allow" } else { "Don\u{2019}t allow" })
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.answer_drive(asker, target, allow, cx);
                    cx.notify();
                    cx.stop_propagation();
                }));
            // As in the pane: the one that grants is filled, the one that
            // refuses only outlined, and neither takes the accent - the row's
            // dot and word already say this session is waiting.
            if allow {
                base.border_color(ui.subtle)
                    .bg(ui.subtle)
                    .hover(|style| style.border_color(ui.border_hover))
                    .into_any_element()
            } else {
                base.border_color(ui.border)
                    .hover(|style| style.border_color(ui.border_hover))
                    .into_any_element()
            }
        };
        let rows: Vec<AnyElement> = questions
            .iter()
            .enumerate()
            .map(|(row, question)| {
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(tok::space::MD)
                    .when(several, |el| {
                        el.child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_size(tok::text::ROW)
                                .text_color(ui.text)
                                .child(question.target_name.clone()),
                        )
                    })
                    .child(button(cx, row, question.target, true))
                    .child(button(cx, row, question.target, false))
                    .into_any_element()
            })
            .collect();
        Some(
            div()
                .id("overview-drive-questions")
                .flex_none()
                .flex()
                .flex_col()
                // Gives way and scrolls in a short column rather than push
                // the buttons of the last requests out of reach.
                .flex_shrink_1()
                .min_h_0()
                .max_h(tok::overview::DRIVE_QUESTIONS_MAX)
                .overflow_y_scroll()
                .gap(tok::space::SM)
                .px(tok::space::XL)
                .py(tok::space::MD)
                .bg(ui.surface)
                .border_b_1()
                .border_color(ui.divider)
                .child(
                    div()
                        .text_size(tok::text::ROW)
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(ui.text)
                        .child(heading),
                )
                .child(
                    div()
                        .text_size(tok::text::CAPTION)
                        .text_color(ui.muted)
                        .child(consequence),
                )
                .children(rows)
                .into_any_element(),
        )
    }
}
