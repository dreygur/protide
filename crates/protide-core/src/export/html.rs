//! Renders the Markdown export as a standalone HTML page. It reads only the
//! subset the Markdown exporter writes, not Markdown in general.

const PAGE_HEAD: &str = r#"<!DOCTYPE html>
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
"#;
const PAGE_TAIL: &str = "</body>\n</html>\n";
const FENCE: &str = "```";

/// Heading prefixes, deepest first so `####` is not read as `#`.
const HEADINGS: [(&str, &str); 4] = [("#### ", "h4"), ("### ", "h3"), ("## ", "h2"), ("# ", "h1")];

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

/// Whether a row is the `|---|:--:|` line under a table header.
fn is_separator_row(cells: &[String]) -> bool {
    cells.iter().all(|c| {
        c.trim()
            .chars()
            .all(|ch| ch == '-' || ch == ':' || ch == ' ')
    })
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

/// One table: the first row is the header, separator rows are dropped.
fn push_table(html: &mut String, rows: &[&str]) {
    html.push_str("<table>\n");
    let mut body_open = false;
    for (index, row) in rows.iter().enumerate() {
        let cells = table_cells(row);
        if is_separator_row(&cells) {
            continue;
        }
        let is_header = index == 0;
        let tag = if is_header { "th" } else { "td" };
        if is_header {
            html.push_str("<thead>\n");
        } else if !body_open {
            html.push_str("<tbody>\n");
            body_open = true;
        }
        html.push_str("<tr>");
        for cell in &cells {
            html.push_str(&format!("<{tag}>{}</{tag}>", inline_format(cell.trim())));
        }
        html.push_str("</tr>\n");
        if is_header {
            html.push_str("</thead>\n");
        }
    }
    if body_open {
        html.push_str("</tbody>\n");
    }
    html.push_str("</table>\n");
}

/// A line outside code blocks and tables.
fn push_line(html: &mut String, line: &str) {
    for (prefix, tag) in HEADINGS {
        if let Some(rest) = line.strip_prefix(prefix) {
            html.push_str(&format!("<{tag}>{}</{tag}>\n", inline_format(rest)));
            return;
        }
    }
    if line.starts_with("---") {
        html.push_str("<hr>\n");
    } else if let Some(rest) = line.strip_prefix("- ").or_else(|| line.strip_prefix("* ")) {
        html.push_str(&format!("<li>{}</li>\n", inline_format(rest)));
    } else if !line.is_empty() {
        // Blank lines separate blocks; they draw nothing themselves.
        html.push_str(&format!("<p>{}</p>\n", inline_format(line)));
    }
}

/// The Markdown export as a styled HTML page.
pub(super) fn markdown_to_html(md: &str) -> String {
    let mut html = String::from(PAGE_HEAD);
    let lines: Vec<&str> = md.lines().collect();
    let mut i = 0;
    let mut in_code_block = false;

    while i < lines.len() {
        let line = lines[i];
        if line.starts_with(FENCE) {
            if in_code_block {
                html.push_str("</code></pre>\n");
            } else {
                let lang = line.trim_start_matches('`').trim();
                html.push_str(&format!(
                    "<pre><code class=\"language-{}\">",
                    escape_html(lang)
                ));
            }
            in_code_block = !in_code_block;
            i += 1;
        } else if in_code_block {
            html.push_str(&escape_html(line));
            html.push('\n');
            i += 1;
        } else if line.starts_with('|') {
            let end = lines[i..]
                .iter()
                .position(|l| !l.starts_with('|'))
                .map_or(lines.len(), |n| i + n);
            push_table(&mut html, &lines[i..end]);
            i = end;
        } else {
            push_line(&mut html, line);
            i += 1;
        }
    }

    html.push_str(PAGE_TAIL);
    html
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
