use crate::diagnostics::line_range;
use crate::symbols::lsp_line;
use http_parser::Request;
use std::path::{Path, PathBuf};
use tower_lsp::lsp_types::*;

/// How many directory levels below the root are searched for .http files.
const MAX_DEPTH: usize = 8;
/// Build output and dependency folders that never hold the user's requests.
const SKIP_DIRS: [&str; 2] = ["target", "node_modules"];
const HTTP_EXT: &str = "http";

fn is_skipped_dir(path: &Path) -> bool {
    path.file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.starts_with('.') || SKIP_DIRS.contains(&n))
}

fn collect_http_files(dir: &Path, out: &mut Vec<PathBuf>, depth: usize) {
    if depth == 0 {
        return;
    }
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) => {
            tracing::debug!("skipping {}: {e}", dir.display());
            return;
        }
    };
    for path in entries.flatten().map(|entry| entry.path()) {
        if path.is_dir() && !is_skipped_dir(&path) {
            collect_http_files(&path, out, depth - 1);
        } else if path.extension().is_some_and(|e| e == HTTP_EXT) {
            out.push(path);
        }
    }
}

/// Every .http file under `root` that parses, with its URI and requests. A
/// file that does not parse is skipped: its own diagnostics say why.
/// Lazy, so a search can stop at the first match.
fn parsed_files(root: &Path) -> impl Iterator<Item = (Url, Vec<Request>)> {
    let mut files = Vec::new();
    collect_http_files(root, &mut files, MAX_DEPTH);
    files.into_iter().filter_map(|file| {
        let content = match std::fs::read_to_string(&file) {
            Ok(content) => content,
            Err(e) => {
                tracing::warn!("could not read {}: {e}", file.display());
                return None;
            }
        };
        let requests = http_parser::parse(&content).ok()?;
        let uri = Url::from_file_path(&file).ok()?;
        Some((uri, requests))
    })
}

/// Requests across the workspace whose label contains `query`, in any case.
pub(crate) fn workspace_symbols(root: &Path, query: &str) -> Vec<SymbolInformation> {
    let query_lower = query.to_lowercase();
    let mut symbols = Vec::new();
    for (uri, requests) in parsed_files(root) {
        for req in &requests {
            let name = req.label();
            if !query_lower.is_empty() && !name.to_lowercase().contains(&query_lower) {
                continue;
            }
            let start = Position {
                line: lsp_line(req),
                character: 0,
            };
            #[allow(deprecated)]
            symbols.push(SymbolInformation {
                name,
                kind: SymbolKind::FUNCTION,
                tags: None,
                deprecated: None,
                location: Location {
                    uri: uri.clone(),
                    range: Range { start, end: start },
                },
                container_name: None,
            });
        }
    }
    symbols
}

/// Search all .http files in the workspace for a request named `dep_name`.
pub(crate) fn workspace_goto_depends(
    root: &Path,
    dep_name: &str,
) -> Option<GotoDefinitionResponse> {
    parsed_files(root).find_map(|(uri, requests)| {
        let req = requests
            .iter()
            .find(|r| r.meta.name.as_deref() == Some(dep_name))?;
        Some(GotoDefinitionResponse::Scalar(Location {
            uri,
            range: line_range(lsp_line(req)),
        }))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::Scratch;

    #[test]
    fn workspace_symbols_finds_named_requests_across_files() {
        let s = Scratch::new();
        s.write("a.http", "# @name Login\nPOST https://example.com/login\n");
        s.write(
            "nested/b.http",
            "# @name Profile\nGET https://example.com/me\n",
        );

        let mut names: Vec<String> = workspace_symbols(&s.0, "")
            .into_iter()
            .map(|s| s.name)
            .collect();
        names.sort();
        assert_eq!(names, vec!["Login", "Profile"]);
    }

    #[test]
    fn workspace_symbols_reports_the_zero_indexed_request_line() {
        let s = Scratch::new();
        s.write("a.http", "# @name Login\nPOST https://example.com/login\n");
        let syms = workspace_symbols(&s.0, "Login");
        assert_eq!(syms.len(), 1);
        assert_eq!(
            syms[0].location.range.start.line, 1,
            "`Request::line` is 1-indexed; LSP positions are 0-indexed",
        );
    }

    #[test]
    fn workspace_symbols_filters_case_insensitively_by_query() {
        let s = Scratch::new();
        s.write("a.http", "# @name Login\nPOST https://example.com/login\n");
        s.write("b.http", "# @name Profile\nGET https://example.com/me\n");

        let names: Vec<String> = workspace_symbols(&s.0, "prof")
            .into_iter()
            .map(|s| s.name)
            .collect();
        assert_eq!(names, vec!["Profile"]);
    }

    #[test]
    fn workspace_symbols_skips_non_http_files_hidden_dirs_and_unparseable_files() {
        let s = Scratch::new();
        s.write("a.http", "# @name Login\nPOST https://example.com/login\n");
        s.write("notes.txt", "# @name NotAHttpFile\nGET https://x.com\n");
        s.write(".hidden/c.http", "# @name Hidden\nGET https://x.com\n");
        s.write(
            "node_modules/d.http",
            "# @name Vendored\nGET https://x.com\n",
        );
        s.write("broken.http", "this is not a request\n");

        let names: Vec<String> = workspace_symbols(&s.0, "")
            .into_iter()
            .map(|s| s.name)
            .collect();
        assert_eq!(names, vec!["Login"]);
    }

    #[test]
    fn workspace_symbols_of_a_missing_directory_is_empty_not_a_panic() {
        let s = Scratch::new();
        assert!(workspace_symbols(&s.0.join("missing"), "").is_empty());
    }

    #[test]
    fn workspace_goto_depends_locates_the_request_in_another_file() {
        let s = Scratch::new();
        s.write("a.http", "# @name Login\nPOST https://example.com/login\n");
        let Some(GotoDefinitionResponse::Scalar(loc)) = workspace_goto_depends(&s.0, "Login")
        else {
            panic!("expected to find Login");
        };
        assert!(loc.uri.path().ends_with("a.http"));
        assert_eq!(loc.range.start.line, 1);
    }

    #[test]
    fn workspace_goto_depends_returns_none_for_an_unknown_name() {
        let s = Scratch::new();
        s.write("a.http", "# @name Login\nPOST https://example.com/login\n");
        assert!(workspace_goto_depends(&s.0, "Nope").is_none());
    }
}
