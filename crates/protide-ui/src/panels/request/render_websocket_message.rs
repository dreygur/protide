//! One WebSocket message card: a clickable header and a selectable body.

use gpui::{Context, IntoElement, ParentElement, SharedString, Styled, div, prelude::*, px};
use gpui_component::text::{TextView, TextViewStyle};

use super::RequestPanel;
use crate::components::clip::clip_body;
use crate::components::icons::{
    ICON_ARROW_LEFT, ICON_ARROW_RIGHT, ICON_CHEVRON_DOWN, ICON_CHEVRON_RIGHT, ICON_SM, icon,
};
use protide_core::execution::ws::{WebSocketExecutor, WsDirection, WsMessage};

const PREVIEW_CHARS: usize = 120;

impl<E: WebSocketExecutor> RequestPanel<E> {
    pub(super) fn render_ws_message(
        &self,
        seq: usize,
        msg: &WsMessage,
        body_style: &TextViewStyle,
        theme: &crate::theme::Theme,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let is_sent = msg.direction == WsDirection::Sent;
        let collapsed = self.ws_collapsed.contains(&seq);
        let dir_color = if is_sent {
            theme.colors.accent
        } else {
            theme.colors.method_get
        };

        let header = div()
            .id(SharedString::from(format!("ws-msg-head-{seq}")))
            .debug_selector(move || format!("ws-msg-head-{seq}"))
            .flex()
            .items_center()
            .gap(px(6.0))
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, _, cx| {
                if !this.ws_collapsed.remove(&seq) {
                    this.ws_collapsed.insert(seq);
                }
                cx.notify();
            }))
            .child(icon(
                if collapsed {
                    ICON_CHEVRON_RIGHT
                } else {
                    ICON_CHEVRON_DOWN
                },
                ICON_SM,
                theme.colors.text_muted,
            ))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .text_size(px(10.0))
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(dir_color)
                    .child(icon(
                        if is_sent {
                            ICON_ARROW_RIGHT
                        } else {
                            ICON_ARROW_LEFT
                        },
                        ICON_SM,
                        dir_color,
                    ))
                    .child(if is_sent { "Sent" } else { "Received" }),
            )
            .child(
                div()
                    .text_size(px(9.0))
                    .text_color(theme.colors.text_muted)
                    .child(msg.timestamp.format("%H:%M:%S").to_string()),
            )
            .when(collapsed, |el| {
                el.child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_size(px(10.0))
                        .font_family("JetBrains Mono")
                        .text_color(theme.colors.text_muted)
                        .child(preview(&msg.content)),
                )
            });

        div()
            .id(SharedString::from(format!("ws-msg-{seq}")))
            .w_full()
            .p(px(8.0))
            .bg(if is_sent {
                theme.colors.accent.opacity(0.08)
            } else {
                theme.colors.bg_secondary
            })
            .flex()
            .flex_col()
            .gap(px(4.0))
            .child(header)
            .when(!collapsed, |el| {
                el.child(
                    div().text_color(theme.colors.text_primary).child(
                        TextView::markdown(
                            SharedString::from(format!("ws-msg-text-{seq}")),
                            fenced_code(&clip_body(&msg.content)),
                        )
                        .style(body_style.clone())
                        .selectable(true),
                    ),
                )
            })
            .into_any_element()
    }
}

/// First line of `text`, cut to `PREVIEW_CHARS` characters.
fn preview(text: &str) -> String {
    let line = text.lines().next().unwrap_or("");
    let mut out: String = line.chars().take(PREVIEW_CHARS).collect();
    if out.len() < line.len() || text.lines().nth(1).is_some() {
        out.push('…');
    }
    out
}

/// Wraps `text` in a Markdown code fence longer than any backtick run inside
/// it, so the message is shown verbatim whatever it contains.
pub(super) fn fenced_code(text: &str) -> String {
    let longest_run = text.split(|c| c != '`').map(str::len).max().unwrap_or(0);
    let fence = "`".repeat(longest_run.max(2) + 1);
    format!("{fence}\n{text}\n{fence}")
}

#[cfg(test)]
mod tests {
    use super::{fenced_code, preview};

    #[test]
    fn the_fence_outgrows_any_backtick_run_in_the_message() {
        assert_eq!(fenced_code("hi"), "```\nhi\n```");
        assert_eq!(fenced_code("a ``` b"), "````\na ``` b\n````");
        assert_eq!(fenced_code("`````"), "``````\n`````\n``````");
    }

    #[test]
    fn a_preview_is_one_line_and_marks_what_it_hides() {
        assert_eq!(preview("pong"), "pong");
        assert_eq!(preview(""), "");
        assert_eq!(preview("{\n  \"a\": 1\n}"), "{…");
        let long = "é".repeat(200);
        let p = preview(&long);
        assert_eq!(p.chars().count(), 121);
        assert!(p.ends_with('…'));
    }
}
