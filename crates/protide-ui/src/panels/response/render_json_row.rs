use super::*;
use crate::components::json_tree::copy_items;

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
                    let items = copy_items(row, &this.raw_body);
                    if items.is_empty() {
                        return;
                    }
                    // A closing bracket offers nothing, so only then may the
                    // body's own menu open.
                    cx.stop_propagation();
                    let lx = f32::from(pos.x) - f32::from(this.bounds_origin.x);
                    let ly = f32::from(pos.y) - f32::from(this.bounds_origin.y);
                    this.json_context_menu = Some(JsonCtxMenu {
                        x: lx,
                        y: ly,
                        items,
                    });
                    cx.notify();
                })
                .ok();
            },
        )
        .into_any_element()
}
