use super::*;
use crate::components::json_tree::copy_items;
use crate::components::selection::selection_text;

impl ResponsePanel {
    /// Opens the panel's copy menu of `items` at window point `pos`.
    pub(super) fn open_copy_menu(
        &mut self,
        pos: Point<Pixels>,
        items: Vec<(String, String)>,
        cx: &mut Context<Self>,
    ) {
        let x = f32::from(pos.x) - f32::from(self.bounds_origin.x);
        let y = f32::from(pos.y) - f32::from(self.bounds_origin.y);
        self.json_context_menu = Some(JsonCtxMenu { x, y, items });
        cx.notify();
    }
}

/// `row_div`, the shared rendering of row `row_i`, with this panel's copy menu
/// on right click. Items are read on the click, so a frame copies nothing.
pub(super) fn with_ctx_menu(
    row_div: gpui::Stateful<gpui::Div>,
    row_i: usize,
    weak: WeakEntity<ResponsePanel>,
) -> gpui::AnyElement {
    row_div
        .on_mouse_down(
            MouseButton::Right,
            move |event: &gpui::MouseDownEvent, _, cx| {
                let pos = event.position;
                weak.update(cx, |this, cx| {
                    let Some(row) = this.json_rows.get(row_i) else {
                        return;
                    };
                    let items = copy_items(row, &this.raw_body, selection_text(this));
                    if items.is_empty() {
                        return;
                    }
                    // A closing bracket offers nothing, so only then may the
                    // body's own menu open.
                    cx.stop_propagation();
                    this.open_copy_menu(pos, items, cx);
                })
                .ok();
            },
        )
        .into_any_element()
}
