use super::*;
use crate::components::json_tree::copy_items;
use crate::components::selection::selection_text;
use crate::components::ui_kit::with_copy_menu;

/// `row_div`, the shared rendering of row `row_i`, with its copy menu on
/// right click. Items are read on the click, so a frame copies nothing. A
/// closing bracket offers nothing, so only then may the body's menu open.
pub(super) fn with_ctx_menu(
    row_div: gpui::Stateful<gpui::Div>,
    row_i: usize,
    weak: WeakEntity<ResponsePanel>,
) -> gpui::AnyElement {
    with_copy_menu(row_div, move |cx| {
        weak.read_with(cx, |this, _| {
            (row_i < this.json_rows.len()).then(|| {
                copy_items(
                    &this.json_rows,
                    row_i,
                    this.raw_body(),
                    selection_text(this),
                )
            })
        })
        .ok()
        .flatten()
        .unwrap_or_default()
    })
    .into_any_element()
}
