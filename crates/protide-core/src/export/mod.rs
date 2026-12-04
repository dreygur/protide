//! Export functionality for API collections

mod markdown;
mod openapi;
mod walk;

pub use markdown::export_collection_markdown;
pub use openapi::export_openapi;

use std::path::Path;

/// Supported export formats
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportFormat {
    Markdown,
    Html,
}

/// What a body looks like from its first character, when no header says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BodyKind {
    Json,
    Xml,
    Text,
}

impl BodyKind {
    fn of(body: &str) -> Self {
        let trimmed = body.trim_start();
        if trimmed.starts_with('{') || trimmed.starts_with('[') {
            Self::Json
        } else if trimmed.starts_with('<') {
            Self::Xml
        } else {
            Self::Text
        }
    }

    /// The language tag for a fenced code block.
    fn fence_lang(self) -> &'static str {
        match self {
            Self::Json => "json",
            Self::Xml => "xml",
            Self::Text => "text",
        }
    }

    fn content_type(self) -> &'static str {
        match self {
            Self::Json => "application/json",
            Self::Xml => "application/xml",
            Self::Text => "text/plain",
        }
    }
}

/// Export a collection directory to the given format.
/// Returns the document as a String.
pub fn export_collection(root: &Path, format: ExportFormat) -> Result<String, String> {
    match format {
        ExportFormat::Markdown => export_collection_markdown(root),
        ExportFormat::Html => {
            let md = export_collection_markdown(root)?;
            Ok(markdown_to_html(&md))
        }
    }
}

/// Minimal markdown → HTML wrapper (wraps in a styled HTML page).
fn markdown_to_html(md: &str) -> String {
    let mut html = String::from(
        r#"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="UTF-8">
<title>API Documentation</title>
<style>
  body { font-family: system-ui, sans-serif; max-width: 900px; margin: 40px auto; padding: 0 20px; line-height: 1.6; color: #333; }
  h1 { border-bottom: 2px solid #333; padding-bottom: 8px; }
  h2 { border-bottom: 1px solid #ccc; padding-bottom: 4px; margin-top: 2em; }
  h3 { margin-top: 1.5em; }
  code { background: #f5f5f5; padding: 2px 6px; border-radius: 3px; font-size: 0.9em; }
  pre { background: #f5f5f5; padding: 16px; overflow-x: auto; border-left: 4px solid #666; }
  pre code { background: none; padding: 0; }
  table { border-collapse: collapse; width: 100%; margin: 1em 0; }
  th, td { border: 1px solid #ddd; padding: 8px 12px; text-align: left; }
  th { background: #f0f0f0; font-weight: 600; }
  tr:nth-child(even) { background: #fafafa; }
  hr { border: none; border-top: 1px solid #eee; margin: 2em 0; }
</style>
</head>
<body>
"#,
    );

    let lines: Vec<&str> = md.lines().collect();
    let mut i = 0;
    let mut in_code_block = false;

    while i < lines.len() {
        let line = lines[i];

        if line.starts_with("```") {
            if in_code_block {
                html.push_str("</code></pre>\n");
                in_code_block = false;
            } else {
                let lang = line.trim_start_matches('`').trim();
                html.push_str(&format!(
                    "<pre><code class=\"language-{}\">",
                    escape_html(lang)
                ));
                in_code_block = true;
            }
            i += 1;
            continue;
        }
        if in_code_block {
            html.push_str(&escape_html(line));
            html.push('\n');
            i += 1;
            continue;
        }

        // Table: collect consecutive | lines, skip separator row (|---|)
        if line.starts_with('|') {
            let mut rows: Vec<&str> = Vec::new();
            while i < lines.len() && lines[i].starts_with('|') {
                rows.push(lines[i]);
                i += 1;
            }
            html.push_str("<table>\n");
            let mut first_data = true;
            for (ri, row) in rows.iter().enumerate() {
                // Separator row: all cells are dashes/colons
                let cells = table_cells(row);
                if cells.iter().all(|c| {
                    c.trim()
                        .chars()
                        .all(|ch| ch == '-' || ch == ':' || ch == ' ')
                }) {
                    continue;
                }
                let tag = if ri == 0 { "th" } else { "td" };
                if ri == 0 {
                    html.push_str("<thead>\n");
                } else if first_data {
                    html.push_str("<tbody>\n");
                    first_data = false;
                }
                html.push_str("<tr>");
                for cell in &cells {
                    html.push_str(&format!(
                        "<{}>{}</{}>",
                        tag,
                        inline_format(cell.trim()),
                        tag
                    ));
                }
                html.push_str("</tr>\n");
                if ri == 0 {
                    html.push_str("</thead>\n");
                }
            }
            if !first_data {
                html.push_str("</tbody>\n");
            }
            html.push_str("</table>\n");
            continue;
        }

        if let Some(rest) = line.strip_prefix("#### ") {
            html.push_str(&format!("<h4>{}</h4>\n", inline_format(rest)));
        } else if let Some(rest) = line.strip_prefix("### ") {
            html.push_str(&format!("<h3>{}</h3>\n", inline_format(rest)));
        } else if let Some(rest) = line.strip_prefix("## ") {
            html.push_str(&format!("<h2>{}</h2>\n", inline_format(rest)));
        } else if let Some(rest) = line.strip_prefix("# ") {
            html.push_str(&format!("<h1>{}</h1>\n", inline_format(rest)));
        } else if line.starts_with("---") {
            html.push_str("<hr>\n");
        } else if let Some(rest) = line.strip_prefix("- ").or_else(|| line.strip_prefix("* ")) {
            html.push_str(&format!("<li>{}</li>\n", inline_format(rest)));
        } else if line.is_empty() {
            // skip - blank lines are structural separators, not visible breaks
        } else {
            html.push_str(&format!("<p>{}</p>\n", inline_format(line)));
        }
        i += 1;
    }

    html.push_str("</body>\n</html>\n");
    html
}

fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Cells of a table row. `\|` is a pipe inside a cell, as GFM reads it.
fn table_cells(row: &str) -> Vec<String> {
    let inner = row.trim().strip_prefix('|').unwrap_or(row.trim());
    let inner = match inner.strip_suffix('|') {
        Some(rest) if !rest.ends_with('\\') => rest,
        _ => inner,
    };
    let mut cells = Vec::new();
    let mut cell = String::new();
    let mut chars = inner.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\' && chars.peek() == Some(&'|') {
            cell.push('|');
            chars.next();
        } else if c == '|' {
            cells.push(std::mem::take(&mut cell));
        } else {
            cell.push(c);
        }
    }
    cells.push(cell);
    cells
}

/// Byte offset of the next backtick run exactly `len` long in `s`.
fn closing_run(s: &str, len: usize) -> Option<usize> {
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] != b'`' {
            i += 1;
            continue;
        }
        let start = i;
        while i < bytes.len() && bytes[i] == b'`' {
            i += 1;
        }
        if i - start == len {
            return Some(start);
        }
    }
    None
}

/// Code spans (any backtick run, closed by a run of the same length) and
/// `**bold**`; everything else is escaped text.
fn inline_format(s: &str) -> String {
    let mut out = String::new();
    let mut in_bold = false;
    let mut rest = s;
    while let Some(c) = rest.chars().next() {
        if c == '`' {
            let len = rest.len() - rest.trim_start_matches('`').len();
            let after = &rest[len..];
            // An unclosed span runs to the end of the line.
            let end = closing_run(after, len).unwrap_or(after.len());
            let code = &after[..end];
            let code = match code.strip_prefix(' ').and_then(|c| c.strip_suffix(' ')) {
                Some(inner) if !inner.trim().is_empty() => inner,
                _ => code,
            };
            out.push_str(&format!("<code>{}</code>", escape_html(code)));
            rest = after.get(end + len..).unwrap_or("");
        } else if let Some(after) = rest.strip_prefix("**") {
            out.push_str(if in_bold { "</strong>" } else { "<strong>" });
            in_bold = !in_bold;
            rest = after;
        } else {
            out.push_str(&escape_html(&rest[..c.len_utf8()]));
            rest = &rest[c.len_utf8()..];
        }
    }
    if in_bold {
        out.push_str("</strong>");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// FIXED: table rows were split on every `|`, including the escaped
    /// `\|` the Markdown export writes for a pipe inside a value.
    #[test]
    fn an_escaped_pipe_stays_inside_its_html_cell() {
        let html = markdown_to_html("| Name | Value |\n|---|---|\n| `X-Note` | `a \\| b` |\n");
        assert!(html.contains("<td><code>a | b</code></td>"), "{html}");
        assert_eq!(html.matches("<td>").count(), 2, "{html}");
    }

    /// A code span opened by two backticks holds a single backtick.
    #[test]
    fn a_double_backtick_code_span_keeps_its_backtick() {
        let html = markdown_to_html("``a`b``\n");
        assert!(html.contains("<code>a`b</code>"), "{html}");
    }
}
