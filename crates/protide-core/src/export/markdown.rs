//! Export a collection directory as Markdown documentation

use std::path::Path;

use http_parser::Request;

use super::walk::{read_requests, skipped_note, visible_entries};
use super::{BodyKind, ExportError, collection_title};
/// Top level folders and requests sit under the `#` title.
const FIRST_LEVEL: usize = 2;
/// Markdown has no heading deeper than `######`.
const DEEPEST_LEVEL: usize = 6;

/// Longest run of backticks in `content`.
fn longest_backtick_run(content: &str) -> usize {
    let mut longest_run = 0usize;
    let mut current_run = 0usize;
    for ch in content.chars() {
        if ch == '`' {
            current_run += 1;
            longest_run = longest_run.max(current_run);
        } else {
            current_run = 0;
        }
    }
    longest_run
}

/// A table cell as inline code. Backslash escapes do not work inside a
/// code span, so the delimiter is one backtick longer than any run in the
/// text, padded when the text touches a backtick. GFM still splits cells
/// on `|` inside code spans, so pipes are escaped.
fn code_cell(s: &str) -> String {
    let delim = "`".repeat(longest_backtick_run(s) + 1);
    let pad = if s.starts_with('`') || s.ends_with('`') {
        " "
    } else {
        ""
    };
    format!("{delim}{pad}{}{pad}{delim}", s.replace('|', "\\|"))
}

/// A fence one backtick longer than any run in `content` (at least three),
/// so the content cannot close it early.
fn code_fence(content: &str) -> String {
    "`".repeat((longest_backtick_run(content) + 1).max(3))
}

/// A bold label and `text` in a fenced block, unless `text` is blank.
fn push_fenced(md: &mut String, label: &str, lang: &str, text: Option<&str>) {
    let Some(trimmed) = text.map(str::trim).filter(|t| !t.is_empty()) else {
        return;
    };
    let fence = code_fence(trimmed);
    md.push_str(&format!(
        "**{label}**\n\n{fence}{lang}\n{trimmed}\n{fence}\n\n"
    ));
}

/// One section per request of an .http file, named after the file when the
/// request has no `@name`.
fn append_http_request(md: &mut String, name: &str, requests: &[Request], heading_level: usize) {
    let hashes = "#".repeat(heading_level);

    for (i, req) in requests.iter().enumerate() {
        let display_name = req
            .meta
            .name
            .as_deref()
            .map(|s| s.to_string())
            .unwrap_or_else(|| {
                if requests.len() > 1 {
                    format!("{} ({})", name, i + 1)
                } else {
                    name.to_string()
                }
            });

        md.push_str(&format!("\n{} {}\n\n", hashes, display_name));

        if let Some(desc) = &req.meta.description {
            md.push_str(&format!("{}\n\n", desc));
        }

        md.push_str(&format!("**`{} {}`**\n\n", req.method.as_str(), req.url));

        let enabled_headers: Vec<_> = req.headers.iter().filter(|h| h.enabled).collect();
        if !enabled_headers.is_empty() {
            md.push_str("**Headers**\n\n");
            md.push_str("| Name | Value |\n");
            md.push_str("|------|-------|\n");
            for h in &enabled_headers {
                md.push_str(&format!(
                    "| {} | {} |\n",
                    code_cell(&h.key),
                    code_cell(&h.value)
                ));
            }
            md.push('\n');
        }

        let body = req.body.as_deref();
        let lang = BodyKind::of(body.unwrap_or_default()).fence_lang();
        push_fenced(md, "Request Body", lang, body);
        push_fenced(
            md,
            "Test Scripts",
            "javascript",
            req.scripts.tests.as_deref(),
        );

        md.push_str("---\n");
    }
}

/// Append `dir` in folder order: a folder becomes a heading one level
/// deeper, an .http file its requests.
fn collect_dir(
    root: &Path,
    dir: &Path,
    md: &mut String,
    heading_level: usize,
    skipped: &mut Vec<String>,
) -> Result<(), ExportError> {
    let hashes = "#".repeat(heading_level);
    for entry in visible_entries(dir)? {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if path.is_dir() {
            md.push_str(&format!("\n{} {}\n\n", hashes, name));
            let deeper = (heading_level + 1).min(DEEPEST_LEVEL);
            collect_dir(root, &path, md, deeper, skipped)?;
        } else if let Some(requests) = read_requests(root, &path, skipped) {
            let request_name = path.file_stem().and_then(|s| s.to_str()).unwrap_or(&name);
            append_http_request(md, request_name, &requests, heading_level);
        }
    }
    Ok(())
}

/// Walk a collection root directory and generate Markdown documentation.
/// Each .http file becomes a documented request; folders become sections.
pub fn export_collection_markdown(root: &Path) -> Result<String, ExportError> {
    let collection_name = collection_title(root);

    let mut md = String::new();
    md.push_str(&format!("# {}\n\n", collection_name));
    md.push_str(&format!(
        "_Generated by Protide on {}_\n\n",
        chrono::Local::now().format("%Y-%m-%d")
    ));

    let mut skipped = Vec::new();
    collect_dir(root, root, &mut md, FIRST_LEVEL, &mut skipped)?;
    if let Some(note) = skipped_note(&skipped) {
        md.push_str(&format!("\n{note}\n"));
    }

    Ok(md)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_detect_body_lang() {
        let lang = |body| BodyKind::of(body).fence_lang();
        assert_eq!(lang("{\"key\": 1}"), "json");
        assert_eq!(lang("[1, 2]"), "json");
        assert_eq!(lang("<root/>"), "xml");
        assert_eq!(lang("plain text"), "text");
    }

    #[test]
    fn test_scripts_do_not_leak_into_body() {
        let content = r#"
### Login
# @name login

POST https://api.example.com/auth
Content-Type: application/json

{"user": "alice"}

# @tests
expect(response.status).toBe(200);
expect(response.json().token).toBeTruthy();
"#;
        let mut md = String::new();
        append_http_request(&mut md, "login", &http_parser::parse(content).unwrap(), 2);

        // Body section must only contain the JSON payload
        let body_start = md
            .find("**Request Body**")
            .expect("should have a body section");
        let tests_start = md
            .find("**Test Scripts**")
            .expect("should have a test scripts section");
        assert!(
            body_start < tests_start,
            "body section must come before test scripts section"
        );

        // The text between **Request Body** and **Test Scripts** must not contain expect()
        let body_section = &md[body_start..tests_start];
        assert!(
            body_section.contains("{\"user\": \"alice\"}"),
            "body section should contain JSON payload"
        );
        assert!(
            !body_section.contains("expect("),
            "expect() must not appear in body section"
        );

        // Test scripts section must contain the assertions
        let tests_section = &md[tests_start..];
        assert!(
            tests_section.contains("expect(response.status).toBe(200)"),
            "test scripts must be documented"
        );
    }

    /// FIXED: a backtick was escaped as `\``, but backslash escapes do not
    /// work inside a code span, so the backtick closed the span early.
    #[test]
    fn a_backtick_in_a_header_stays_inside_its_code_span() {
        let content = "GET https://api.example.com/x\nX-Note: a`b\n";
        let mut md = String::new();
        append_http_request(&mut md, "req", &http_parser::parse(content).unwrap(), 2);
        assert!(md.contains("| ``a`b`` |"), "{md}");
    }

    /// FIXED: an unreadable or unparsable file was left out in silence.
    #[test]
    fn skipped_files_are_listed_in_the_document() {
        let tmp = crate::test_support::TempDir::new("protide_md_skip");
        tmp.write("ok.http", b"GET https://api.example.com/a\n");
        tmp.write("bad.http", b"\xff\xfe not utf8");
        let md = export_collection_markdown(tmp.path()).unwrap();
        assert!(md.contains("Skipped files: bad.http"), "{md}");
    }

    #[test]
    fn test_header_value_with_pipe_is_escaped_in_table() {
        // A header value containing a literal "|" must be escaped so a
        // Markdown table renderer treats it as literal pipe text instead of
        // an extra column delimiter.
        let content =
            "POST https://api.example.com/x\nX-Note: a | b\nContent-Type: application/json\n\n{}\n";
        let mut md = String::new();
        append_http_request(&mut md, "req", &http_parser::parse(content).unwrap(), 2);

        let header_row = md
            .lines()
            .find(|l| l.contains("X-Note"))
            .expect("header row present");
        // A correctly escaped row of two columns has exactly 3 raw
        // (unescaped) '|' chars: leading, the column separator, and
        // trailing. The pipe embedded in the value must be escaped as `\|`
        // and therefore not counted as a raw delimiter.
        assert!(
            header_row.contains("a \\| b"),
            "pipe in header value should be escaped: {:?}",
            header_row
        );
        let raw_pipe_count = header_row.matches('|').count() - header_row.matches("\\|").count();
        assert_eq!(
            raw_pipe_count, 3,
            "escaped pipe must not add a spurious table column: {:?}",
            header_row
        );
    }

    #[test]
    fn test_body_with_code_fence_does_not_break_export_document() {
        // A request body that itself contains a run of three backticks
        // must not prematurely close the Markdown fenced code block used to
        // render it. The exporter should widen the fence so the body's
        // embedded "```" lines stay inside the code block as plain text.
        let content = "POST https://api.example.com/x\nContent-Type: text/plain\n\nline one\n```\ninjected as document text, not code\n```\nline two\n";
        let mut md = String::new();
        append_http_request(&mut md, "req", &http_parser::parse(content).unwrap(), 2);

        // The body's embedded "```" lines must be preserved verbatim inside
        // the (now longer) fence, and there must be exactly one opening and
        // one closing fence delimiter (found via markers of 4 backticks), not
        // extra open or close transitions from the embedded three backticks.
        let body_start = md.find("**Request Body**").expect("body section present");
        let body_section = &md[body_start..];
        assert!(
            body_section.contains("````text"),
            "fence should be widened to 4 backticks to contain the embedded ```: {:?}",
            body_section
        );
        assert!(
            body_section.contains("injected as document text, not code"),
            "embedded ``` line must remain inside the code block: {:?}",
            body_section
        );
        // Exactly 2 fence markers, open and close, each 4 backticks long.
        assert_eq!(body_section.matches("````").count(), 2);
    }

    #[test]
    fn test_pre_scripts_excluded_from_body() {
        let content = r#"
POST https://httpbin.org/post
Content-Type: application/json

{"purpose": "demo"}

# @pre-script
const ts = new Date().toISOString();
request.setHeader("X-Timestamp", ts);

# @tests
expect(response.status).toBe(200);
"#;
        let mut md = String::new();
        append_http_request(&mut md, "demo", &http_parser::parse(content).unwrap(), 2);

        assert!(
            !md.contains("const ts ="),
            "pre-script must not appear in body section"
        );
        assert!(
            !md.contains("request.setHeader"),
            "pre-script must not appear in body section"
        );
        assert!(
            md.contains("{\"purpose\": \"demo\"}"),
            "body must contain JSON payload"
        );
    }
}
