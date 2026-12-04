//! The line a row shows, indent aside: key, colon and value.

use std::borrow::Cow;

use super::{JsonRow, PrimVal, RowKind};

/// What a row shows between its key and its value.
pub(super) const KEY_SEP: &str = ": ";

/// `text` with each control char drawn as a space, so a newline or tab in
/// a key or string never breaks its row. Char for char the same as `text`.
pub(super) fn without_controls(text: &str) -> Cow<'_, str> {
    if !text.chars().any(char::is_control) {
        return Cow::Borrowed(text);
    }
    Cow::Owned(
        text.chars()
            .map(|c| if c.is_control() { ' ' } else { c })
            .collect(),
    )
}

/// `key` as drawn: quoted, its control chars spaces.
pub(super) fn quoted_key(key: &str) -> String {
    format!("\"{}\"", without_controls(key))
}

/// Bytes a row's key takes, as drawn, before its value or bracket.
pub(super) fn key_len(key: Option<&str>) -> usize {
    key.map_or(0, |k| quoted_key(k).len() + KEY_SEP.len())
}

/// The middle of a folded block, between its brackets.
pub(super) fn folded_summary(arr: bool, count: usize) -> String {
    let unit = if arr { "items" } else { "keys" };
    format!(" {count} {unit} ")
}

pub(super) fn brackets(arr: bool) -> (&'static str, &'static str) {
    if arr { ("[", "]") } else { ("{", "}") }
}

pub(super) fn value_text(val: &PrimVal) -> &str {
    match val {
        PrimVal::Null => "null",
        PrimVal::Bool(true) => "true",
        PrimVal::Bool(false) => "false",
        PrimVal::Num(n) => n.as_ref(),
        PrimVal::Str { display, .. } => display.as_ref(),
        PrimVal::EmptyArr => "[]",
        PrimVal::EmptyObj => "{}",
    }
}

/// The key a row leads with, if any.
pub(super) fn row_key(row: &JsonRow) -> Option<&str> {
    match &row.kind {
        RowKind::Leaf { key, .. } | RowKind::Open { key, .. } | RowKind::Folded { key, .. } => {
            key.as_deref()
        }
        RowKind::Close { .. } => None,
    }
}

/// The line a row shows and selects.
pub(crate) fn row_line_text(row: &JsonRow) -> Cow<'_, str> {
    let rest = match &row.kind {
        RowKind::Leaf { val, .. } => Cow::Borrowed(value_text(val)),
        RowKind::Open { arr, .. } => Cow::Borrowed(brackets(*arr).0),
        RowKind::Close { arr } => Cow::Borrowed(brackets(*arr).1),
        RowKind::Folded { arr, count, .. } => {
            let (open, close) = brackets(*arr);
            Cow::Owned(format!("{open}{}{close}", folded_summary(*arr, *count)))
        }
    };
    match row_key(row) {
        Some(k) => Cow::Owned(format!("{}{KEY_SEP}{rest}", quoted_key(k))),
        None => rest,
    }
}
