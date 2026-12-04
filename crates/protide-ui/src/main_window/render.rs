use super::*;
use crate::components::selection::selection_root;
use crate::components::ui_kit::{
    AlertButtons, alert_layer, alert_shell, begin_popup_frame, open_alert, resize_handle,
};
use crate::panels::collapsed_response_strip;
use crate::theme::sizes;
use gpui::{
    AnyElement, App, Axis, Context, IntoElement, MouseButton, ParentElement, Render, Styled,
    Window, canvas, div, prelude::*, px, relative,
};

/// The request mode whose response panel starts folded.
const FOLDED_RESPONSE_MODE: &str = "tRPC";

/// The narrowest the request pane gets beside the response: its widest tab
/// strip (HTTP with counts) still fits, so no tab is cut off when a wide aside
/// such as the API Explorer leaves less room.
const REQUEST_MIN_W: f32 = 480.0;

impl MainWindow {
    /// Open the alert queued by `show_modal` or `show_confirm_delete`.
    fn open_pending_alert(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((title, msg, is_confirm)) = self.pending_alert.take() else {
            return;
        };
        if !is_confirm {
            open_alert(window, cx, move |alert, _, cx| {
                let buttons = AlertButtons::ok("OK");
                alert_shell(alert, title.clone(), msg.clone(), buttons, cx)
            });
            return;
        }
        let Some(path) = self.pending_delete.take() else {
            return;
        };
        let explorer = self.explorer.downgrade();
        open_alert(window, cx, move |alert, _, cx| {
            let (explorer, path) = (explorer.clone(), path.clone());
            let buttons = AlertButtons::confirm("OK");
            alert_shell(alert, title.clone(), msg.clone(), buttons, cx).on_ok(move |_, cx| {
                explorer
                    .update(cx, |panel, cx| panel.execute_delete(path.clone(), cx))
                    .ok();
                true
            })
        });
    }

    /// The URL row over the request and response, side by side, and the dock.
    fn render_workspace(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let request = self.request_panel.read(cx);
        let show_response = request.shows_response_panel();
        let mode = request.mode_label();
        if mode != self.shown_mode {
            self.shown_mode = mode;
            self.response_collapsed = mode == FOLDED_RESPONSE_MODE;
        }
        let url_row = self
            .request_panel
            .update(cx, |p, cx| p.render_url_row(window, cx));
        let split = show_response && !self.response_collapsed;
        let entity = cx.entity().downgrade();
        let measure = canvas(
            move |bounds, _, cx| {
                entity
                    .update(cx, |this, _| {
                        this.split_width = f32::from(bounds.size.width)
                    })
                    .ok();
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_full();

        let request = div()
            .h_full()
            .min_w_0()
            .overflow_hidden()
            .when(split, |el| {
                el.flex_none()
                    .w(relative(self.request_ratio))
                    .min_w(px(REQUEST_MIN_W))
            })
            .when(!split, |el| el.flex_1())
            .child(self.request_panel.clone());
        let response: Vec<AnyElement> = match (show_response, self.response_collapsed) {
            (false, _) => vec![],
            (true, true) => {
                let this = cx.entity().downgrade();
                let expand = move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut App| {
                    this.update(cx, |this, cx| {
                        this.response_collapsed = false;
                        cx.notify();
                    })
                    .ok();
                };
                vec![collapsed_response_strip(expand, cx).into_any_element()]
            }
            (true, false) => {
                let ratio = self.request_ratio;
                vec![
                    self.split_handle(
                        "response-resize-handle",
                        "Resize response",
                        Axis::Horizontal,
                        self.drag_response.is_some(),
                        move |this, event| {
                            this.drag_response = Some((f32::from(event.position.x), ratio))
                        },
                        cx,
                    )
                    .into_any_element(),
                    div()
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .overflow_hidden()
                        .child(self.response_panel.clone())
                        .into_any_element(),
                ]
            }
        };
        let dock = self.dock_open.then(|| self.render_dock(cx));

        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .child(url_row)
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .border_t_1()
                    .border_color(theme::current(cx).colors.border)
                    .child(measure)
                    .child(request)
                    .children(response),
            )
            .children(dock.into_iter().flatten())
            .into_any_element()
    }
}

impl Render for MainWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        begin_popup_frame();
        self.open_discard_dialog(window, cx);
        self.open_trust_dialog(window, cx);
        self.open_pending_alert(window, cx);
        let theme = theme::current(cx);
        let show_codegen = self.request_panel.read(cx).codegen_content.is_some();
        let import_modal: Option<AnyElement> =
            self.request_panel.read(cx).import_modal_open.then(|| {
                self.request_panel
                    .update(cx, |p, cx| p.render_import_modal(cx))
            });
        let is_col_drag = self.drag_sidebar.is_some()
            || self.drag_response.is_some()
            || self.drag_codegen.is_some();
        let is_dragging = is_col_drag || self.drag_dock.is_some();
        let aside = (!self.sidebar_collapsed).then(|| self.render_aside(cx));

        div()
            .size_full()
            .track_focus(&self.focus)
            .key_context("MainWindow")
            .on_action(cx.listener(|this, _: &SendRequest, _, cx| {
                this.request_panel.update(cx, |p, cx| p.send_or_connect(cx));
            }))
            .on_action(cx.listener(|this, _: &SaveRequest, _, cx| {
                this.request_panel.update(cx, |p, cx| p.save_request(cx));
            }))
            .on_action(cx.listener(|this, _: &ToggleSidebar, _, cx| this.toggle_sidebar(cx)))
            .on_action(cx.listener(|this, _: &ToggleMockServer, _, cx| {
                this.toggle_dock(DockTab::MockServer, cx)
            }))
            .on_action(
                cx.listener(|this, _: &ToggleConsole, _, cx| {
                    this.toggle_dock(DockTab::Console, cx)
                }),
            )
            .on_action(cx.listener(|this, _: &ToggleDocs, _, cx| {
                this.toggle_sidebar_view(SidebarView::ApiExplorer, cx)
            }))
            .on_action(cx.listener(|this, _: &ShowHelp, _, cx| {
                this.close_all_overlays();
                this.show_help = true;
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &ShowAbout, _, cx| {
                this.close_all_overlays();
                this.show_about = true;
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &DismissOverlay, _, cx| this.dismiss_overlay(cx)))
            .on_action(|_: &Quit, _, cx: &mut App| cx.quit())
            .child(
                selection_root(&self.selection, cx)
                    .size_full()
                    .flex()
                    .flex_col()
                    .bg(theme.colors.bg_primary)
                    .text_color(theme.colors.text_primary)
                    .child(self.render_title_bar(window, cx))
                    .child(
                        div()
                            .flex_1()
                            .min_h_0()
                            .flex()
                            .overflow_hidden()
                            .child(self.render_rail(cx))
                            .children(aside.into_iter().flatten())
                            .child(self.render_workspace(window, cx))
                            .when(show_codegen, |el| {
                                // The panel draws its own left border.
                                el.child(
                                    resize_handle(
                                        "codegen-resize-handle",
                                        "Resize code panel",
                                        Axis::Horizontal,
                                        self.drag_codegen.is_some(),
                                        cx,
                                    )
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|this, event: &gpui::MouseDownEvent, _, _| {
                                            this.drag_codegen = Some((
                                                f32::from(event.position.x),
                                                this.codegen_panel_width,
                                            ));
                                        }),
                                    ),
                                )
                                .child(self.render_codegen_panel(cx))
                            })
                            .when(is_dragging, |el| {
                                el.child(self.render_drag_overlay(is_col_drag, cx))
                            }),
                    )
                    .child(self.render_status_bar(cx))
                    // A click below the title bar closes the pairing flyout.
                    .when(self.presence.show_pairing, |el| {
                        el.child(
                            div()
                                .absolute()
                                .top(px(sizes::TITLE_BAR))
                                .left_0()
                                .size_full()
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, _, cx| {
                                        this.presence.show_pairing = false;
                                        this.presence.reset_connection();
                                        cx.notify();
                                    }),
                                ),
                        )
                    })
                    .when_some(import_modal, |el, modal| el.child(modal))
                    .when(self.show_help, |el| el.child(self.render_help_overlay(cx)))
                    .when(self.show_about, |el| {
                        el.child(self.render_about_overlay(cx))
                    })
                    .children(alert_layer(window, cx)),
            )
    }
}
