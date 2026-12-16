//! Deferred-layer rendering for the Agents-mode context menus and the
//! delete-confirmation dialog's copy (the card is `app::confirm_dialog`).
//!
//! Lives in its own file so [`super::SplitlaneApp::render_agents_sidebar`]
//! does not have to host another 200 lines of menu plumbing. Both
//! renderers reuse [`SplitlaneApp::render_context_menu_item`] +
//! [`SplitlaneApp::shortcut_for_action`] from the workspace
//! context-menu module so the visual language stays identical.

use gpui::{
    AnyElement, ClickEvent, Context, IntoElement, MouseButton, ParentElement, SharedString, Styled,
    Window, deferred, div, prelude::*, px,
};

use super::state::{AgentsContextMenu, AgentsDeleteTarget, MenuOrigin};
use crate::SplitlaneApp;
use crate::app::sidebar::context_menu::clamped_context_menu_position;
use crate::settings::components::{menu_divider_color, select_menu};
use crate::ui_tokens as tok;

impl SplitlaneApp {
    /// A session's menu: Rename, Duplicate, Restart terminal, Reveal,
    /// the last answer, Delete.
    ///
    /// Parameterized by [`crate::project::AgentsTarget`] so the
    /// project-thread row and the free-chat row share one menu renderer (no
    /// divergent duplicate). The concrete dispatch lives in the
    /// `*_for_target` affordance helpers. The Overview opens it from a
    /// column's `⋯` and from a right-click on a queue row.
    pub(crate) fn render_agents_thread_context_menu(
        &self,
        target: crate::project::AgentsTarget,
        position: gpui::Point<gpui::Pixels>,
        origin: MenuOrigin,
        ui: crate::theme::UiColors,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        // Getting the answer out acts on the conversation on screen, not on
        // the surface record, so the design puts it in the panel's overflow
        // menu - and only there. Two further conditions: a shell has no
        // conversation, and an agent whose session file does not exist yet has
        // nothing to copy out of.
        let can_copy = origin == MenuOrigin::SlotHeader
            && self
                .thread_for_target(target)
                .is_some_and(|thread| crate::claude_sessions::transcript_path(thread).is_some());
        // Where that answer can be sent: the other agents on screen beside it.
        // Only where it can be copied, because it is the same answer.
        let send_to: Vec<crate::app::send_answer::AnswerDestination> = if can_copy {
            self.thread_for_target(target)
                .map(|thread| self.answer_destinations(thread.id, cx))
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        let source_thread_id = self.thread_for_target(target).map(|thread| thread.id);
        // 5 items (Rename, Duplicate, Restart, Reveal, Delete) + 1 separator
        // + 8px padding => ~200px; one more when the answer can be copied
        // out, and one per session it can be sent to.
        // Handing the session to another to drive, or taking it back: one
        // entry for the session that drives it now, otherwise one for each
        // session that could.
        let driver = source_thread_id.and_then(|id| self.driver_name(id));
        let drive_candidates = match (source_thread_id, &driver) {
            (Some(id), None) => self.drive_candidates(id),
            _ => Vec::new(),
        };
        let drive_rows = drive_candidates.len() + usize::from(driver.is_some());
        let menu_height =
            px(if can_copy { 228. } else { 200. } + (send_to.len() + drive_rows) as f32 * 28.);
        let menu_pos = clamped_context_menu_position(position, px(220.), menu_height, window);
        let rename_label = "Rename session";

        let mut menu = select_menu("agents-thread-context-menu", ui)
            .occlude()
            .absolute()
            .left(menu_pos.x)
            .top(menu_pos.y)
            .w(px(220.))
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                this.close_agents_menu(cx);
            }))
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation());

        menu = menu.child(self.render_select_menu_item(
            "agents-thread-rename".into(),
            rename_label,
            None,
            ui,
            cx.listener(move |this, _: &ClickEvent, w, cx| {
                this.close_agents_menu(cx);
                this.begin_agents_rename_for_target(target, w, cx);
                cx.stop_propagation();
            }),
        ));

        if let Some(source_thread_id) = source_thread_id {
            if let Some(driver) = driver {
                menu = menu.child(self.render_select_menu_item(
                    "agents-thread-stop-driving".into(),
                    &format!("Stop {driver} driving"),
                    None,
                    ui,
                    cx.listener(move |this, _: &ClickEvent, _w, cx| {
                        this.close_agents_menu(cx);
                        this.stop_drive(source_thread_id, cx);
                        cx.stop_propagation();
                    }),
                ));
            }
            for (idx, (candidate, name)) in drive_candidates.into_iter().enumerate() {
                menu = menu.child(self.render_select_menu_item(
                    SharedString::from(format!("agents-thread-let-drive-{idx}")),
                    &format!("Let {name} drive"),
                    None,
                    ui,
                    cx.listener(move |this, _: &ClickEvent, _w, cx| {
                        this.close_agents_menu(cx);
                        this.give_drive(candidate, source_thread_id, cx);
                        cx.stop_propagation();
                    }),
                ));
            }
        }

        // A session whose worktree could not be made waits; this is the way
        // to start it anyway, in the project folder, by choice.
        if let Some(thread_id) = source_thread_id.filter(|id| {
            self.thread_by_id(*id)
                .is_some_and(|thread| thread.worktree_failed.is_some())
        }) {
            menu = menu.child(self.render_select_menu_item(
                "agents-thread-open-without-branch".into(),
                "Open without branch",
                None,
                ui,
                cx.listener(move |this, _: &ClickEvent, _w, cx| {
                    this.close_agents_menu(cx);
                    this.open_session_without_branch(thread_id, cx);
                    cx.stop_propagation();
                }),
            ));
        }

        menu = menu.child(self.render_select_menu_item(
            "agents-thread-duplicate".into(),
            "Duplicate",
            None,
            ui,
            cx.listener(move |this, _: &ClickEvent, _w, cx| {
                this.close_agents_menu(cx);
                this.duplicate_agents_target(target, cx);
                cx.stop_propagation();
            }),
        ));

        menu = menu.child(self.render_select_menu_item(
            "agents-thread-restart-terminal".into(),
            "Restart terminal",
            None,
            ui,
            cx.listener(move |this, _: &ClickEvent, _w, cx| {
                this.restart_agents_target_terminal(target, cx);
                cx.stop_propagation();
            }),
        ));

        // Reveal the target's cwd (the project dir for a thread, the
        // home dir for a chat). Surfaced both here (right-click) and in the
        // title-bar `⋯` overflow menu (same renderer).
        menu = menu.child(self.render_select_menu_item(
            "agents-thread-reveal".into(),
            "Reveal in File Manager",
            None,
            ui,
            cx.listener(move |this, _: &ClickEvent, _w, cx| {
                this.reveal_agents_target(target, cx);
                cx.stop_propagation();
            }),
        ));

        if can_copy {
            // The design's ⌥⌘C, and the main scenario for it: moving a final
            // report into another session without hunting for its first line.
            menu = menu.child(
                self.render_select_menu_item(
                    "agents-thread-copy-last-answer".into(),
                    "Copy last answer",
                    self.effective_shortcuts
                        .iter()
                        .find(|entry| entry.action_name == "copy_last_answer")
                        .map(|entry| {
                            gpui::SharedString::from(crate::keybindings::format_keystroke(
                                &entry.key,
                            ))
                        }),
                    ui,
                    cx.listener(move |this, _: &ClickEvent, _w, cx| {
                        this.close_agents_menu(cx);
                        this.copy_last_answer_for_agents_target(target, cx);
                        cx.stop_propagation();
                    }),
                ),
            );
        }
        if let Some(source_thread_id) = source_thread_id {
            for (idx, destination) in send_to.into_iter().enumerate() {
                let hint =
                    (!destination.slot.is_empty()).then(|| SharedString::from(destination.slot));
                menu = menu.child(self.render_select_menu_item(
                    SharedString::from(format!("agents-thread-send-answer-{idx}")),
                    &format!("Send last answer to {}", destination.label),
                    hint,
                    ui,
                    cx.listener(move |this, _: &ClickEvent, w, cx| {
                        this.close_agents_menu(cx);
                        this.send_last_answer(source_thread_id, destination.clone(), w, cx);
                        cx.stop_propagation();
                    }),
                ));
            }
        }

        menu = menu.child(
            div()
                .mx(tok::space::XS)
                .my(tok::space::XS)
                .flex_none()
                .h(px(1.))
                .bg(menu_divider_color(ui)),
        );

        menu = menu.child(self.render_select_menu_item(
            "agents-thread-delete".into(),
            "Delete",
            None,
            ui,
            cx.listener(move |this, _: &ClickEvent, _w, cx| {
                this.request_delete_for_target(target, cx);
                cx.stop_propagation();
            }),
        ));

        deferred(menu).priority(3).into_any_element()
    }

    /// Center-screen confirmation dialog for a pending delete: the copy is
    /// here, the card is [`crate::app::confirm_dialog::render_confirm_dialog`].
    pub(crate) fn render_agents_confirm_delete_dialog(
        &self,
        target: AgentsDeleteTarget,
        ui: crate::theme::UiColors,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if let AgentsDeleteTarget::Thread { thread_id } = target
            && let Some(asked) = self
                .agents_view
                .delete_branch
                .as_ref()
                .filter(|asked| asked.thread_id == thread_id)
        {
            return self.render_session_branch_delete(thread_id, asked, ui, cx);
        }
        let (title, body, danger_label) = match target {
            AgentsDeleteTarget::Project { ws_idx } => {
                let (name, thread_count) = self
                    .workspaces
                    .get(ws_idx)
                    .map(|p| (p.title.clone(), p.threads.len()))
                    .unwrap_or_default();
                // Built the same way as the session's, below: name what goes,
                // then say what actually happens. The old copy said "this
                // cannot be undone", which is not true of the part that
                // matters - the folder is untouched and every session's
                // transcript stays where its CLI wrote it. What ends is the
                // processes and the row.
                let body = match thread_count {
                    0 => format!("Delete project \"{name}\"? Splitlane drops its row."),
                    1 => format!(
                        "Delete project \"{name}\"? Splitlane stops its 1 session and drops its row."
                    ),
                    n => format!(
                        "Delete project \"{name}\"? Splitlane stops its {n} sessions and drops its row."
                    ),
                };
                ("Delete project".to_string(), body, "Delete".to_string())
            }
            AgentsDeleteTarget::Thread { thread_id } => {
                let name = self
                    .thread_by_id(thread_id)
                    .map(|t| t.title.clone())
                    .unwrap_or_else(|| "this session".to_string());
                (
                    "Delete session".to_string(),
                    // Not "this cannot be undone": the agent CLI writes its own
                    // transcript and we never touch it, so for every agent the
                    // palette's History tab can read, the conversation comes
                    // back. What is actually lost is the running process and
                    // the row - so that is what the sentence says.
                    format!("Delete session \"{name}\"? Splitlane stops it and drops its row."),
                    "Delete".to_string(),
                )
            }
        };
        crate::app::confirm_dialog::render_confirm_dialog(
            crate::app::confirm_dialog::ConfirmDialog {
                body_code: None,
                note: None,
                id: "agents-confirm",
                title,
                body,
                confirm_label: danger_label,
                safe: None,
                focus: None,
                on_cancel: std::rc::Rc::new(|this, _window, cx| {
                    this.cancel_agents_confirm_delete(cx);
                }),
                on_confirm: std::rc::Rc::new(|this, window, cx| {
                    this.execute_agents_confirm_delete(window, cx);
                }),
                aside: None,
                tone: crate::app::confirm_dialog::ConfirmTone::Danger,
            },
            ui,
            cx,
        )
    }
}

impl SplitlaneApp {
    /// The delete card for the last session in its own branch. It names the
    /// branch, and when the branch holds work it offers to keep it - the safe
    /// answer, and the one `enter` gives. `Delete everything` is not red:
    /// a snapshot is taken first, so it can be taken back.
    fn render_session_branch_delete(
        &self,
        thread_id: u64,
        asked: &crate::app::session_worktree::DeleteBranch,
        ui: crate::theme::UiColors,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        use crate::app::confirm_dialog::{ConfirmDialog, ConfirmTone};
        let name = self
            .thread_by_id(thread_id)
            .map(|t| t.title.clone())
            .unwrap_or_else(|| "this session".to_string());
        let title = format!("Delete session \"{name}\"?");
        let branch = asked.worktree.branch.clone();
        let on_cancel: crate::app::confirm_dialog::ConfirmHandler =
            std::rc::Rc::new(|this, _window, cx| this.cancel_agents_confirm_delete(cx));
        let dialog = if asked.has_work() {
            ConfirmDialog {
                id: "agents-confirm",
                title,
                body: "Its branch".to_string(),
                body_code: Some((branch, asked.what_it_holds())),
                note: Some(format!(
                    "Keep branch leaves it for git and \u{2318}K \u{203a} Branches. Delete \
                     everything saves a snapshot first; restore it from the same place for {} \
                     days.",
                    crate::workspace::session_branch::SNAPSHOT_DAYS
                )),
                confirm_label: "Delete everything".to_string(),
                safe: Some((
                    "Keep branch".to_string(),
                    std::rc::Rc::new(|this, _window, cx| this.delete_session_keep_branch(cx)),
                )),
                focus: None,
                on_cancel: on_cancel.clone(),
                on_confirm: std::rc::Rc::new(|this, _window, cx| {
                    this.delete_session_and_branch(cx)
                }),
                aside: Some(("Cancel".to_string(), on_cancel)),
                tone: ConfirmTone::SafeForward,
            }
        } else {
            ConfirmDialog {
                id: "agents-confirm",
                title,
                body: "Splitlane stops it and drops its row. Its branch".to_string(),
                body_code: Some((branch, asked.what_it_holds())),
                note: None,
                confirm_label: "Delete".to_string(),
                safe: None,
                focus: None,
                on_cancel,
                on_confirm: std::rc::Rc::new(|this, window, cx| {
                    this.execute_agents_confirm_delete(window, cx);
                }),
                aside: None,
                tone: ConfirmTone::Danger,
            }
        };
        crate::app::confirm_dialog::render_confirm_dialog(dialog, ui, cx)
    }

    /// The name of an opener or a driver was pressed in the header of the
    /// pane showing `thread_id`.
    ///
    /// An opener is shown: there is nothing else to do about one. A driver
    /// gets a menu, because there are two things - go and look at it, or
    /// take the session back.
    pub(crate) fn surface_origin_pressed(
        &mut self,
        thread_id: u64,
        position: gpui::Point<gpui::Pixels>,
        cx: &mut Context<Self>,
    ) {
        let opener = self
            .thread_by_id(thread_id)
            .and_then(|thread| thread.opened_by.as_ref().map(|by| by.id));
        if let Some(opener) = opener {
            self.show_session(opener, cx);
        } else if self.drive.driver_of(thread_id).is_some() {
            self.dismiss_transient_surfaces();
            self.agents_view.agents_menu_open = Some(AgentsContextMenu::Driver {
                driven: thread_id,
                position,
            });
            cx.notify();
        }
    }

    /// Bring a session up by the ordinary ladder, as a click on its row
    /// would. Nothing happens when it is gone.
    fn show_session(&mut self, thread_id: u64, cx: &mut Context<Self>) {
        if let Some(target) = crate::project::find_surface(&self.workspaces, thread_id) {
            self.select_agents_target(target, cx);
        }
    }

    /// `Show ‹name›` and `Stop ‹name› driving`, for the session that drives
    /// `driven`. `None` once nobody drives it: the menu closes by itself if
    /// the session is taken back from somewhere else while it is open.
    fn render_driver_menu(
        &self,
        driven: u64,
        position: gpui::Point<gpui::Pixels>,
        ui: crate::theme::UiColors,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let driver = self.drive.driver_of(driven)?;
        let name = self.driver_name(driven)?;
        let width = px(220.);
        // Two rows and the menu's padding.
        let height = px(8. + 2. * 29.);
        let menu_pos = clamped_context_menu_position(position, width, height, window);
        let menu = select_menu("pane-driver-menu", ui)
            .occlude()
            .absolute()
            .left(menu_pos.x)
            .top(menu_pos.y)
            .w(width)
            .on_mouse_down_out(cx.listener(|this, _, _, cx| this.close_agents_menu(cx)))
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
            .child(self.render_select_menu_item(
                "pane-driver-menu-show".into(),
                &format!("Show {name}"),
                None,
                ui,
                cx.listener(move |this, _: &ClickEvent, _w, cx| {
                    this.close_agents_menu(cx);
                    this.show_session(driver, cx);
                    cx.stop_propagation();
                }),
            ))
            .child(self.render_select_menu_item(
                "pane-driver-menu-stop".into(),
                &format!("Stop {name} driving"),
                None,
                ui,
                cx.listener(move |this, _: &ClickEvent, _w, cx| {
                    this.close_agents_menu(cx);
                    this.stop_drive(driven, cx);
                    cx.stop_propagation();
                }),
            ));
        Some(deferred(menu).priority(3).into_any_element())
    }
}

/// Type-erased view-side helper: given the live `agents_menu_open`,
/// build the right deferred element. Centralised so the main render
/// path is one line.
pub(crate) fn render_open_agents_menu(
    app: &SplitlaneApp,
    menu: AgentsContextMenu,
    ui: crate::theme::UiColors,
    window: &mut Window,
    cx: &mut Context<SplitlaneApp>,
) -> Option<AnyElement> {
    match menu {
        AgentsContextMenu::Thread {
            ws_idx,
            thread_idx,
            position,
            origin,
        } if ws_idx < app.workspaces.len()
            && app
                .workspaces
                .get(ws_idx)
                .map(|p| thread_idx < p.threads.len())
                .unwrap_or(false) =>
        {
            Some(app.render_agents_thread_context_menu(
                crate::project::AgentsTarget::Thread { ws_idx, thread_idx },
                position,
                origin,
                ui,
                window,
                cx,
            ))
        }
        AgentsContextMenu::NewAgent { ws_idx, position } if ws_idx < app.workspaces.len() => {
            Some(app.render_new_agent_menu(ws_idx, position, ui, window, cx))
        }
        AgentsContextMenu::Group { group_id, position }
            if app.project_group(group_id).is_some() =>
        {
            Some(app.render_group_menu(group_id, position, ui, window, cx))
        }
        AgentsContextMenu::Driver { driven, position } => {
            app.render_driver_menu(driven, position, ui, window, cx)
        }
        _ => None,
    }
}
