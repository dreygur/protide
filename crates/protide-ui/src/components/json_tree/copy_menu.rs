use super::lines::value_text;
use super::{JsonRow, RowKind, row_path};

/// What a right click on row `i` offers to copy, as (label, text): first
/// the `selected` text, if any, and last the whole `body`. A closing
/// bracket offers only the selection.
pub(crate) fn copy_items(
    rows: &[JsonRow],
    i: usize,
    body: &str,
    selected: Option<String>,
) -> Vec<(String, String)> {
    let mut items: Vec<(String, String)> = selected
        .map(|text| ("Copy".to_string(), text))
        .into_iter()
        .collect();
    let (key, value) = match &rows[i].kind {
        // A string copies as received, not as drawn.
        RowKind::Leaf { key, val } => (key, Some(val.raw_str().unwrap_or(value_text(val)))),
        RowKind::Open { key, .. } | RowKind::Folded { key, .. } => (key, None),
        RowKind::Close { .. } => return items,
    };

    if let Some(value) = value {
        items.push(("Copy Value".to_string(), value.to_string()));
    }
    if let Some(k) = key {
        items.push(("Copy Key".to_string(), k.to_string()));
    }
    items.push(("Copy Path".to_string(), row_path(rows, i)));
    items.push(("Copy Body".to_string(), body.to_string()));
    items
}
