use super::json_select::JSON_SURFACE;
use super::render_json_row::with_ctx_menu;
use super::*;
use crate::components::json_tree::{Gutter, JsonRowActions, RowLayout, render_json_row};
use crate::components::selection::on_press;

/// Wrap mode rows, for responses of up to `WRAP_MODE_MAX_ROWS` rows.
const WRAP: RowLayout = RowLayout {
    wrap: true,
    gutter: Gutter::LineNumbers,
};
/// Perf mode rows, one fixed height line each, for longer responses.
const LINE: RowLayout = RowLayout {
    wrap: false,
    gutter: Gutter::LineNumbers,
};

impl ResponsePanel {
    /// Row `i` in `layout`, selectable and with its copy menu.
    fn json_row(
        &self,
        i: usize,
        layout: RowLayout,
        colors: &theme::Colors,
        actions: &JsonRowActions,
        cx: &Context<Self>,
    ) -> gpui::AnyElement {
        let paint = self.text_selection.paint(JSON_SURFACE, i, colors);
        let row = &self.json_rows[i];
        let row_div = render_json_row(
            i + 1,
            row,
            colors,
            actions,
            layout,
            &self.expanded_strings,
            &paint,
        )
        .debug_selector(move || format!("json-row-{}", i + 1));
        with_ctx_menu(row_div, i, cx.weak_entity())
    }

    pub(super) fn render_json_tree(&self, cx: &Context<Self>) -> gpui::AnyElement {
        let row_count = self.json_rows.len();
        if row_count == 0 {
            return div().into_any_element();
        }

        let use_wrap = row_count <= WRAP_MODE_MAX_ROWS;

        div()
            .flex_1()
            .w_full()
            .overflow_hidden()
            .on_mouse_down(MouseButton::Left, on_press(JSON_SURFACE, cx))
            .child(if use_wrap {
                // ── Wrap mode: plain scrollable div, variable row heights ──────────
                let colors = theme::current(cx).colors.clone();
                let actions = Self::json_row_actions(cx);
                let rows: Vec<gpui::AnyElement> = (0..row_count)
                    .map(|i| self.json_row(i, WRAP, &colors, &actions, cx))
                    .collect();
                div()
                    .id("json-tree")
                    .debug_selector(|| "json-tree".to_string())
                    .size_full()
                    .overflow_scroll()
                    .font_family(SharedString::from("JetBrains Mono"))
                    .text_size(px(ROW_FONT))
                    .track_scroll(&self.json_scroll_handle_div)
                    .children(rows)
                    .into_any_element()
            } else {
                // ── Perf mode: uniform_list (fixed ROW_H, no wrapping) ────────────
                uniform_list(
                    "json-tree",
                    row_count,
                    cx.processor(|this, range: std::ops::Range<usize>, _window, cx| {
                        let colors = theme::current(cx).colors.clone();
                        let actions = Self::json_row_actions(cx);
                        range
                            .map(|i| this.json_row(i, LINE, &colors, &actions, cx))
                            .collect::<Vec<_>>()
                    }),
                )
                .font_family(SharedString::from("JetBrains Mono"))
                .text_size(px(ROW_FONT))
                .size_full()
                .track_scroll(&self.json_scroll_handle)
                .into_any_element()
            })
            .into_any_element()
    }
}
