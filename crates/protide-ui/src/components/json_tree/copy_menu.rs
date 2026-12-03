use gpui::{App, ClipboardItem, Div, IntoElement, Stateful};
use gpui_component::menu::{ContextMenuExt, PopupMenuItem};

use super::{JsonRow, PrimVal, RowKind};

/// What a right click on `row` offers to copy, as (label, text): first the
/// `selected` text, if any, and last the whole `body`. A closing bracket
/// offers only the selection.
pub(crate) fn copy_items(
    row: &JsonRow,
    body: &str,
    selected: Option<String>,
) -> Vec<(String, String)> {
    let mut items: Vec<(String, String)> = selected
        .map(|text| ("Copy".to_string(), text))
        .into_iter()
        .collect();
    let (key, path, value) = match &row.kind {
        RowKind::Leaf { key, val, path } => {
            let value = match val {
                PrimVal::Null => "null".to_string(),
                PrimVal::Bool(b) => b.to_string(),
                PrimVal::Num(n) => n.to_string(),
                PrimVal::Str { raw, .. } => raw.clone(),
                PrimVal::EmptyArr => "[]".to_string(),
                PrimVal::EmptyObj => "{}".to_string(),
            };
            (key, path, Some(value))
        }
        RowKind::Open { key, path, .. } | RowKind::Folded { key, path, .. } => (key, path, None),
        RowKind::Close { .. } => return items,
    };

    if let Some(value) = value {
        items.push(("Copy Value".to_string(), value));
    }
    if let Some(k) = key {
        items.push(("Copy Key".to_string(), k.clone()));
    }
    items.push(("Copy Path".to_string(), path.clone()));
    items.push(("Copy Body".to_string(), body.to_string()));
    items
}

/// `row_div` with a right click menu of the `items` it reads when it opens.
pub(crate) fn with_copy_menu(
    row_div: Stateful<Div>,
    items: impl Fn(&App) -> Vec<(String, String)> + 'static,
) -> impl IntoElement {
    row_div.context_menu(move |menu, _, cx| {
        items(cx).into_iter().fold(menu, |menu, (label, text)| {
            menu.item(PopupMenuItem::new(label).on_click(move |_, _, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
            }))
        })
    })
}
