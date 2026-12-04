//! One row as a line of `serde_json::to_string_pretty` output: its real
//! indent and comma, a folded row its whole subtree, and where each byte
//! of the row's shown line falls in that JSON.

use std::borrow::Cow;
use std::ops::Range;

use serde_json::Value;

use super::lines::{KEY_SEP, brackets, key_len, quoted_key, row_key, row_line_text, value_text};
use super::{JsonRow, PrimVal, RowKind};
use crate::components::selectable_text::floor_char_boundary;

/// What `to_string_pretty` indents each level by.
const INDENT: &str = "  ";

/// How a stretch of a row's shown line maps onto its JSON.
enum Kind<'a> {
    /// Shown as written.
    Verbatim,
    /// A key or string, shown unescaped: the string itself.
    Str(&'a str),
    /// A folded block, copied whole or not at all.
    Whole,
}

struct Seg<'a> {
    shown: Range<usize>,
    json: String,
    kind: Kind<'a>,
}

/// Which end of a selection an offset is.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Side {
    Start,
    End,
}

fn escaped(text: &str) -> String {
    serde_json::to_string(text).unwrap_or_default()
}

/// The value each row stands for, found by walking `rows` against `root`
/// in the order `flatten_json` emitted them. A closing row has none.
pub(super) fn row_values<'a>(root: &'a Value, rows: &[JsonRow]) -> Vec<Option<&'a Value>> {
    let mut open: Vec<Box<dyn Iterator<Item = &'a Value> + 'a>> = Vec::new();
    rows.iter()
        .map(|row| {
            if let RowKind::Close { .. } = row.kind {
                open.pop();
                return None;
            }
            let value = match open.last_mut() {
                Some(children) => children.next(),
                None => Some(root),
            };
            if let (RowKind::Open { .. }, Some(block)) = (&row.kind, value) {
                open.push(match block {
                    Value::Array(arr) => Box::new(arr.iter()),
                    Value::Object(obj) => Box::new(obj.values()),
                    _ => Box::new(std::iter::empty()),
                });
            }
            value
        })
        .collect()
}

/// A row is followed by a comma when a sibling comes after it.
pub(super) fn has_comma(rows: &[JsonRow], i: usize) -> bool {
    !matches!(rows[i].kind, RowKind::Open { .. })
        && rows
            .get(i + 1)
            .is_some_and(|next| !matches!(next.kind, RowKind::Close { .. }))
}

/// `row`'s line cut into stretches, each with the JSON it stands for.
fn segments<'a>(row: &'a JsonRow, value: Option<&Value>, shown_len: usize) -> Vec<Seg<'a>> {
    let mut segs = Vec::new();
    let mut at = 0;
    let mut push = |len: usize, json: String, kind: Kind<'a>| {
        segs.push(Seg {
            shown: at..at + len,
            json,
            kind,
        });
        at += len;
    };
    if let Some(key) = row_key(row) {
        push(quoted_key(key).len(), escaped(key), Kind::Str(key));
        push(KEY_SEP.len(), KEY_SEP.to_string(), Kind::Verbatim);
    }
    match &row.kind {
        RowKind::Leaf {
            val: val @ PrimVal::Str { display, .. },
            ..
        } => {
            let raw = val.raw_str().unwrap_or_default();
            push(display.len(), escaped(raw), Kind::Str(raw))
        }
        RowKind::Leaf { val, .. } => {
            let text = value_text(val);
            push(text.len(), text.to_string(), Kind::Verbatim);
        }
        RowKind::Open { arr, .. } => push(1, brackets(*arr).0.to_string(), Kind::Verbatim),
        RowKind::Close { arr } => push(1, brackets(*arr).1.to_string(), Kind::Verbatim),
        RowKind::Folded { .. } => {
            let pretty = value
                .and_then(|v| serde_json::to_string_pretty(v).ok())
                .unwrap_or_default();
            let json = pretty.replace('\n', &format!("\n{}", INDENT.repeat(row.depth)));
            push(shown_len - key_len(row_key(row)), json, Kind::Whole);
        }
    }
    segs
}

/// Where byte `off` of a string stretch shown as `shown` falls in its
/// escaped JSON: counted in chars, since the shown and raw strings differ
/// byte for byte but never char for char.
fn str_offset(raw: &str, json: &str, shown: &str, off: usize) -> usize {
    let char_ix = shown[..floor_char_boundary(shown, off)].chars().count();
    if char_ix == 0 {
        return 0;
    }
    if char_ix >= raw.chars().count() + 2 {
        return json.len();
    }
    let prefix: String = raw.chars().take(char_ix - 1).collect();
    escaped(&prefix).len() - 1
}

/// A row as its line of pretty JSON.
pub(super) struct SourceLine<'a> {
    shown: Cow<'a, str>,
    segs: Vec<Seg<'a>>,
    indent: usize,
    pub(super) text: String,
}

impl<'a> SourceLine<'a> {
    pub(super) fn new(row: &'a JsonRow, value: Option<&Value>, comma: bool) -> Self {
        let shown = row_line_text(row);
        let segs = segments(row, value, shown.len());
        let indent = INDENT.repeat(row.depth);
        let body: String = segs.iter().map(|seg| seg.json.as_str()).collect();
        let comma = if comma { "," } else { "" };
        Self {
            text: format!("{indent}{body}{comma}"),
            indent: indent.len(),
            shown,
            segs,
        }
    }

    /// Where byte `off` of the shown line falls in `text`. A start at the
    /// line's end lands past the comma, so it copies nothing of this line.
    pub(super) fn offset(&self, off: usize, side: Side) -> usize {
        if side == Side::Start && off >= self.shown.len() {
            return self.text.len();
        }
        let mut base = self.indent;
        for seg in &self.segs {
            if off <= seg.shown.start {
                return base;
            }
            if off < seg.shown.end {
                let inner = off - seg.shown.start;
                let shown = &self.shown[seg.shown.clone()];
                return base
                    + match seg.kind {
                        Kind::Verbatim => inner.min(seg.json.len()),
                        Kind::Str(raw) => str_offset(raw, &seg.json, shown, inner),
                        Kind::Whole if side == Side::Start => 0,
                        Kind::Whole => seg.json.len(),
                    };
            }
            base += seg.json.len();
        }
        base
    }
}
