use crate::symbols::{depends_list, lsp_line};
use crate::workspace::workspace_goto_depends;
use http_parser::ParseError;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use tower_lsp::lsp_types::*;

const SOURCE: &str = "protide-lsp";

/// Where depth first cycle detection stands with a request. A request it
/// has not reached yet has no entry.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Visit {
    /// On the current path.
    Open,
    /// Every request it depends on is checked.
    Done,
}

/// The whole of 0 indexed `line`.
pub fn line_range(line: u32) -> Range {
    Range {
        start: Position { line, character: 0 },
        end: Position {
            line,
            character: u32::MAX,
        },
    }
}

fn warning(line: u32, message: String) -> Diagnostic {
    Diagnostic {
        range: line_range(line),
        severity: Some(DiagnosticSeverity::WARNING),
        message,
        source: Some(SOURCE.to_string()),
        ..Default::default()
    }
}

fn find_depends_line(content: &str, dep: &str) -> Option<u32> {
    content
        .lines()
        .position(|line| depends_list(line.trim_start()).contains(&dep))
        .map(|i| i as u32)
}

/// Warns about each `@depends` name that no request in this file, or in the
/// workspace under `root`, carries.
fn check_references(
    content: &str,
    requests: &[http_parser::Request],
    root: Option<&Path>,
) -> Vec<Diagnostic> {
    let names: HashSet<&str> = requests
        .iter()
        .filter_map(|r| r.meta.name.as_deref())
        .collect();

    let mut diagnostics = Vec::new();
    for dep in requests.iter().flat_map(|r| &r.meta.depends) {
        if dep.is_empty() || names.contains(dep.as_str()) {
            continue;
        }
        if root.is_some_and(|root| workspace_goto_depends(root, dep).is_some()) {
            continue;
        }
        if let Some(line_num) = find_depends_line(content, dep) {
            let scope = if root.is_some() { "workspace" } else { "file" };
            let message = format!("Unknown request name: '{dep}' (not found in this {scope})");
            diagnostics.push(warning(line_num, message));
        }
    }
    diagnostics
}

fn cycle_warning(path: &[(&str, usize)], back_to: &str, lines: &HashMap<&str, u32>) -> Diagnostic {
    let start = path.iter().position(|&(n, _)| n == back_to).unwrap_or(0);
    let names: Vec<&str> = path[start..].iter().map(|&(n, _)| n).collect();
    let message = format!("Circular @depends: {} → {back_to}", names.join(" → "));
    warning(lines.get(back_to).copied().unwrap_or(0), message)
}

/// Warns on each `@depends` cycle. Walks with an explicit stack: a file is
/// untrusted input and a long chain would overflow a recursive walk.
fn detect_cycles(requests: &[http_parser::Request]) -> Vec<Diagnostic> {
    let lines: HashMap<&str, u32> = requests
        .iter()
        .filter_map(|r| r.meta.name.as_deref().map(|n| (n, lsp_line(r))))
        .collect();
    let adj: HashMap<&str, Vec<&str>> = requests
        .iter()
        .filter_map(|r| {
            let deps = r.meta.depends.iter().map(String::as_str);
            let known = deps.filter(|d| lines.contains_key(d)).collect();
            r.meta.name.as_deref().map(|n| (n, known))
        })
        .collect();

    let mut visits: HashMap<&str, Visit> = HashMap::new();
    let mut diagnostics = Vec::new();
    for &root in adj.keys() {
        if visits.contains_key(root) {
            continue;
        }
        // Each frame holds a request and the index of its next dependency.
        let mut path: Vec<(&str, usize)> = vec![(root, 0)];
        visits.insert(root, Visit::Open);
        while let Some((node, next)) = path.last_mut() {
            let node = *node;
            let Some(&dep) = adj.get(node).and_then(|deps| deps.get(*next)) else {
                visits.insert(node, Visit::Done);
                path.pop();
                continue;
            };
            *next += 1;
            match visits.get(dep) {
                None => {
                    visits.insert(dep, Visit::Open);
                    path.push((dep, 0));
                }
                Some(Visit::Open) => diagnostics.push(cycle_warning(&path, dep, &lines)),
                Some(Visit::Done) => {}
            }
        }
    }
    diagnostics
}

fn parse_error_diagnostic(e: &ParseError) -> Diagnostic {
    // `ParseError` lines are 1 indexed; LSP lines are 0 indexed.
    let line = match e {
        ParseError::UnexpectedToken { line, .. } => line.saturating_sub(1) as u32,
        ParseError::InvalidMethod { line, .. } => line.saturating_sub(1) as u32,
        ParseError::MissingUrl { line, .. } => line.saturating_sub(1) as u32,
        ParseError::InvalidUrl { line, .. } => line.saturating_sub(1) as u32,
        ParseError::InvalidProtocol { line, .. } => line.saturating_sub(1) as u32,
    };
    Diagnostic {
        range: line_range(line),
        severity: Some(DiagnosticSeverity::ERROR),
        message: e.to_string(),
        source: Some(SOURCE.to_string()),
        ..Default::default()
    }
}

/// Parse errors, unknown `@depends` names and dependency cycles in
/// `content`. With a workspace `root`, a name defined in another file there
/// counts as known.
pub fn compute_diagnostics(content: &str, root: Option<&Path>) -> Vec<Diagnostic> {
    match http_parser::parse(content) {
        Ok(requests) => {
            let mut diags = check_references(content, &requests, root);
            diags.extend(detect_cycles(&requests));
            diags
        }
        Err(e) => vec![parse_error_diagnostic(&e)],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn diags(content: &str) -> Vec<Diagnostic> {
        compute_diagnostics(content, None)
    }

    #[test]
    fn parse_error_diagnostic_points_at_correct_zero_indexed_line() {
        // Line 1: "### Bad Request", line 2: "", line 3: the malformed line
        // (no HTTP method, no colon, no URL scheme, so not a valid token
        // sequence). The diagnostic's range should point at 0 indexed line 2,
        // matching the 1 indexed source line 3 where the bad token actually is.
        let content = "### Bad Request\n\nthis is not a valid request line\n";
        let diags = diags(content);
        assert_eq!(diags.len(), 1);
        assert_eq!(diags[0].range.start.line, 2);
        assert_eq!(diags[0].severity, Some(DiagnosticSeverity::ERROR));
    }

    #[test]
    fn a_valid_document_has_no_diagnostics() {
        let content = "\
# @name Login
POST https://example.com/login

###
# @depends Login
GET https://example.com/me
";
        assert!(diags(content).is_empty());
    }

    #[test]
    fn an_unknown_depends_target_is_warned_about_on_its_own_line() {
        let content = "\
# @name Login
POST https://example.com/login

###
# @depends Missing
GET https://example.com/me
";
        let diags = diags(content);
        assert_eq!(diags.len(), 1);
        assert_eq!(diags[0].severity, Some(DiagnosticSeverity::WARNING));
        assert!(diags[0].message.contains("Missing"), "{}", diags[0].message);
        assert_eq!(diags[0].range.start.line, 4);
    }

    #[test]
    fn a_dependency_cycle_is_reported() {
        let content = "\
# @name A
# @depends B
GET https://example.com/a

###
# @name B
# @depends A
GET https://example.com/b
";
        let diags = diags(content);
        assert!(
            diags
                .iter()
                .any(|d| d.message.starts_with("Circular @depends")),
            "expected a cycle diagnostic, got {diags:?}",
        );
    }

    #[test]
    fn a_self_dependency_is_reported_as_a_cycle() {
        let content = "# @name A\n# @depends A\nGET https://example.com/a\n";
        let diags = diags(content);
        assert!(
            diags
                .iter()
                .any(|d| d.message.starts_with("Circular @depends")),
            "a request depending on itself is a cycle, got {diags:?}",
        );
    }

    #[test]
    fn a_long_dependency_chain_is_not_mistaken_for_a_cycle() {
        let content = "\
# @name A
GET https://example.com/a

###
# @name B
# @depends A
GET https://example.com/b

###
# @name C
# @depends B
GET https://example.com/c
";
        assert!(diags(content).is_empty());
    }

    /// FIXED: the warning sat one line below the request, past the end of
    /// the document when the request was the last line.
    #[test]
    fn a_cycle_is_reported_on_the_request_line() {
        let diags = diags("# @name A\n# @depends A\nGET https://example.com/a\n");
        assert_eq!(diags.len(), 1, "{diags:?}");
        assert_eq!(diags[0].range.start.line, 2);
    }

    /// FIXED: a `@depends a, b` list was compared as one name, so an unknown
    /// name in it was never reported.
    #[test]
    fn an_unknown_name_in_a_depends_list_is_warned_about() {
        let content = "# @name Login\nPOST https://x.com\n\n###\n# @depends Login, Missing\nGET https://x.com/me\n";
        let diags = diags(content);
        assert_eq!(diags.len(), 1, "{diags:?}");
        assert!(diags[0].message.contains("Missing"));
        assert_eq!(diags[0].range.start.line, 4);
    }

    /// FIXED: goto resolves a dependency in another file, but the warning
    /// still called it unknown.
    #[test]
    fn a_dependency_defined_elsewhere_in_the_workspace_is_not_warned_about() {
        let s = crate::test_support::Scratch::new();
        s.write("auth.http", "# @name Login\nPOST https://x.com/login\n");
        let content = "# @depends Login\nGET https://x.com/me\n";
        assert!(compute_diagnostics(content, Some(&s.0)).is_empty());
        assert_eq!(compute_diagnostics(content, None).len(), 1);
    }

    /// FIXED: cycle detection recursed once per request in a chain, so a long
    /// generated chain overflowed the stack.
    #[test]
    fn a_long_dependency_chain_does_not_exhaust_the_stack() {
        let mut doc = String::from("# @name r0\nGET https://x.com\n");
        for i in 1..20_000 {
            doc.push_str(&format!(
                "###\n# @name r{i}\n# @depends r{}\nGET https://x.com\n",
                i - 1
            ));
        }
        let count = std::thread::Builder::new()
            .stack_size(512 * 1024)
            .spawn(move || diags(&doc).len())
            .expect("spawn")
            .join()
            .expect("cycle detection must not overflow the stack");
        assert_eq!(count, 0);
    }

    #[test]
    fn an_empty_document_produces_no_diagnostics() {
        assert!(diags("").is_empty());
    }

    #[test]
    fn a_multibyte_document_does_not_panic() {
        let _ = diags("# @name 日本語\nGET https://例え.com/ユーザー\n");
    }
}
