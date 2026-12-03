use super::*;
use crate::components::ui_kit::resize_handle;
use gpui::Axis;

impl ResponsePanel {
    pub(super) fn run_extraction(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(response) = &self.response else {
            return;
        };

        let jsonpath = self.jsonpath_input.read(cx).value().to_string();
        if jsonpath.is_empty() {
            self.extraction_result = Some(Err("Enter a JSONPath expression".to_string()));
            cx.notify();
            return;
        }

        let result = chaining::extract_jsonpath(&response.body, &jsonpath);
        if let Err(ref e) = result {
            warn!("JSONPath '{}' extraction failed: {}", jsonpath, e);
        }
        if let Ok(ref value) = result {
            let content = if value.trim().starts_with('{') || value.trim().starts_with('[') {
                serde_json::from_str::<serde_json::Value>(value)
                    .ok()
                    .and_then(|v| serde_json::to_string_pretty(&v).ok())
                    .unwrap_or_else(|| value.clone())
            } else {
                value.clone()
            };
            self.extraction_editor.update(cx, |s, cx| {
                s.set_value(&content, window, cx);
                s.set_highlighter("json", cx);
            });
        }
        self.extraction_result = Some(result);
        cx.notify();
    }

    /// The width of column `drag_id`: 0 the headers' NAME, 1 to 3 the
    /// cookies' NAME, PATH and FLAGS.
    fn column_width(&mut self, drag_id: u8) -> Option<(&mut f32, f32)> {
        Some(match drag_id {
            0 => (&mut self.resp_header_col1_w, 600.0),
            1 => (&mut self.cookie_col1_w, 400.0),
            2 => (&mut self.cookie_col3_w, 300.0),
            3 => (&mut self.cookie_col4_w, 200.0),
            _ => return None,
        })
    }

    /// Follows a column drag to pointer `x`; whether the width moved.
    pub(super) fn drag_column(&mut self, x: f32) -> bool {
        let Some((drag_id, start_x, start_w)) = self.resp_col_drag else {
            return false;
        };
        let Some((width, max)) = self.column_width(drag_id) else {
            return false;
        };
        let new_w = (start_w + x - start_x).clamp(60.0, max);
        let changed = (*width - new_w).abs() > 0.5;
        *width = new_w;
        changed
    }

    /// The 4px handle on the right edge of column `drag_id`.
    pub(super) fn render_col_drag_handle(
        &self,
        drag_id: u8,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let c = theme::current(cx).colors;
        let active = self.resp_col_drag.is_some_and(|(id, _, _)| id == drag_id);
        resize_handle(
            ("col-drag-handle", drag_id as usize),
            Axis::Horizontal,
            active,
            cx,
        )
        .self_stretch()
        .when(!active, |el| el.bg(c.border_control.opacity(0.6)))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                let col_w = this.column_width(drag_id).map_or(0.0, |(w, _)| *w);
                this.resp_col_drag = Some((drag_id, f32::from(event.position.x), col_w));
                cx.notify();
            }),
        )
    }
}
