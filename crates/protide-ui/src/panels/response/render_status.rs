use super::json_select::Site;
use super::*;
use crate::components::selection::selectable_text;
use crate::components::ui_kit::counted;
use crate::components::ui_kit::{
    ghost_select, icon_btn, listbox_option, menu_popup, menu_surface, sub_strip, tooltip_text,
};
use crate::main_window::shortcuts::shortcut_label;
use crate::theme::text;
use gpui::{AnyElement, FontWeight};

/// Width of the Pretty / Raw / Preview listbox.
const VIEW_MENU_W: f32 = 120.0;
/// Height of the frameless controls inside the row.
const ROW_CONTROL_H: f32 = 24.0;

impl ResponsePanel {
    /// The 32px row under the tabs, on every tab: "Sending…" while a request
    /// is out, the error's short form once it failed, else status, time and
    /// size. The Body tab adds its line count, view picker, search hint and
    /// Copy. Nothing before the first request.
    pub(super) fn render_status_row(
        &self,
        window: &Window,
        cx: &Context<Self>,
    ) -> Option<AnyElement> {
        let theme = theme::current(cx);
        let c = &theme.colors;
        let row = sub_strip(cx)
            .pl(px(16.0))
            .pr(px(6.0))
            .gap(px(14.0))
            .whitespace_nowrap()
            .text_color(c.text_secondary);
        if self.loading {
            return Some(row.child("Sending…").into_any_element());
        }
        if let Some(error) = &self.error {
            let chip = div()
                .h(px(22.0))
                .px(px(8.0))
                .min_w_0()
                .flex()
                .items_center()
                .overflow_hidden()
                .bg(c.error.opacity(0.1))
                .text_color(c.error)
                .child(selectable_text(
                    &self.text_selection,
                    Site::ErrorSummary.key(0),
                    truncate_error(error),
                    cx,
                ));
            return Some(row.child(chip).into_any_element());
        }
        let response = self.response.as_ref()?;
        let mono = |label: String| div().font_family(theme::MONO_FONT).child(label);
        let has_body = !response.body.trim().is_empty();
        Some(
            row.child(
                mono(format!("{} {}", response.status, response.status_text))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.status_color(response.status)),
            )
            .child(mono(format!("{} ms", response.time.as_millis())))
            .child(mono(format_size(response.size)))
            .child(div().flex_1())
            .when(self.active_tab == Tab::Body && has_body, |el| {
                el.children(self.body_tools(window, cx))
            })
            .into_any_element(),
        )
    }

    /// The Body tab's end of the status row.
    fn body_tools(&self, window: &Window, cx: &Context<Self>) -> Vec<AnyElement> {
        let theme = theme::current(cx);
        let c = &theme.colors;
        let pretty = self.body_view_mode == BodyViewMode::Pretty;
        // Count like the editor gutter does: a trailing newline opens one more line.
        let line_count = self.body_viewer.read(cx).value().split('\n').count();
        let copied = self.copy_feedback == Some(CopyFeedback::Body);
        let mut tools = vec![div().child(counted(line_count, "line")).into_any_element()];
        if pretty {
            tools.push(
                div()
                    .text_size(px(text::HINT))
                    .text_color(c.text_muted)
                    .child(format!("{} to search", shortcut_label("secondary-f")))
                    .into_any_element(),
            );
        }
        if pretty && self.json_invalid {
            tools.push(
                div()
                    .text_size(px(text::HINT))
                    .text_color(c.error)
                    .child(selectable_text(
                        &self.text_selection,
                        Site::InvalidJson.key(0),
                        "Invalid JSON, showing raw text",
                        cx,
                    ))
                    .into_any_element(),
            );
        }
        tools.push(self.view_picker(window, cx));
        tools.push(
            icon_btn(
                "copy-body-btn",
                if copied { ICON_CHECK } else { ICON_COPY },
                cx,
            )
            .tooltip(tooltip_text("Copy response"))
            .on_click(cx.listener(|this, _, _, cx| {
                // The editor holds clipped text; copy the whole body.
                let content = if this.body_view_mode == BodyViewMode::Raw {
                    this.raw_body.clone()
                } else {
                    this.formatted_body.clone()
                };
                cx.write_to_clipboard(ClipboardItem::new_string(content));
                this.show_copy_feedback(CopyFeedback::Body, cx);
            }))
            .into_any_element(),
        );
        tools
    }

    /// The ghost "Pretty ▾" select and, while open, its listbox.
    fn view_picker(&self, window: &Window, cx: &Context<Self>) -> AnyElement {
        let mode = self.body_view_mode;
        let open = self.view_menu_open;
        let accent = theme::current(cx).colors.accent;
        let trigger = ghost_select("response-view-mode", mode.label(), open, cx)
            .h(px(ROW_CONTROL_H))
            .debug_selector(|| "response-view-mode".to_string())
            .on_click(cx.listener(|this, _, _, cx| {
                this.view_menu_open = !this.view_menu_open;
                cx.notify();
            }));
        let weak = cx.weak_entity();
        div()
            .relative()
            .child(trigger)
            .when(open, |el| {
                let options = BodyViewMode::ALL.map(|option| {
                    let label = option.label();
                    let id = format!("bvm-{}", label.to_lowercase());
                    listbox_option(SharedString::from(id.clone()), option == mode, accent, cx)
                        .debug_selector(move || id.clone())
                        .child(label)
                        .on_click(cx.listener(move |this, _, _, cx| this.set_body_view(option, cx)))
                });
                let menu = menu_surface(cx)
                    .absolute()
                    .top(px(ROW_CONTROL_H + 2.0))
                    .right_0()
                    .w(px(VIEW_MENU_W))
                    .children(options);
                el.children(menu_popup(window, menu, move |_, cx| {
                    weak.update(cx, |this, cx| {
                        this.view_menu_open = false;
                        cx.notify();
                    })
                    .ok();
                }))
            })
            .into_any_element()
    }

    /// Shows the body as `mode`: Raw the bytes received, the others the
    /// formatted text.
    pub(super) fn set_body_view(&mut self, mode: BodyViewMode, cx: &mut Context<Self>) {
        let pending = if mode == BodyViewMode::Raw {
            (self.raw_body.clone(), String::new())
        } else {
            (self.formatted_body.clone(), self.formatted_lang.clone())
        };
        self.body_view_mode = mode;
        self.body_pending = Some(pending);
        self.view_menu_open = false;
        cx.notify();
    }
}
