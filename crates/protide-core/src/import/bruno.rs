//! Bruno (.bru) file format import

mod blocks;

use super::{ImportError, ImportResult};
use crate::CONTENT_TYPE;
use blocks::{auth_header, collect_kv, find_value, parse_blocks, split_kv};
use http_parser::{HttpMethod, KeyValue, Protocol, Request, Scripts};

const GRAPHQL_BODY: &str = "body:graphql";
const MULTIPART_BODY: &str = "body:multipart-form";
const URLENCODED_BODY: &str = "body:form-urlencoded";
const NO_BODY: &str = "none";

/// Bruno writes body modes as `multipartForm` but block names as
/// `body:multipart-form`; both reduce to `multipartform`.
fn mode_key(mode: &str) -> String {
    mode.trim_start_matches("body:")
        .replace('-', "")
        .to_lowercase()
}

/// The body block the method block's `body:` mode selects. Bruno keeps
/// blocks of other modes after a switch, so those are ignored; a file
/// without a mode falls back to the last block.
fn selected_body<'a>(
    bodies: &'a [(String, String)],
    mode: Option<&str>,
) -> Option<&'a (String, String)> {
    match mode {
        Some(NO_BODY) => None,
        Some(mode) => bodies
            .iter()
            .rev()
            .find(|(block, _)| mode_key(block) == mode_key(mode)),
        None => bodies.last(),
    }
}

/// The block text with its indentation and blank edges trimmed.
fn block_text(lines: &[String]) -> String {
    lines.join("\n").trim().to_string()
}

/// A form block as `key=value&...`, skipping disabled fields. Multipart
/// fields go as written; a urlencoded body is encoded here.
fn form_body(block_name: &str, lines: &[String]) -> String {
    let encode = block_name == URLENCODED_BODY;
    lines
        .iter()
        .filter_map(|l| split_kv(l))
        .filter(|(k, _)| !k.starts_with('~'))
        .map(|(k, v)| {
            if encode {
                format!("{}={}", urlencoding::encode(&k), urlencoding::encode(&v))
            } else {
                format!("{k}={v}")
            }
        })
        .collect::<Vec<_>>()
        .join("&")
}

/// The `Authorization: Basic` header, if the block names a user.
fn basic_auth(lines: &[String]) -> Option<KeyValue> {
    use base64::{Engine, engine::general_purpose::STANDARD};
    let user = find_value(lines, "username").filter(|u| !u.is_empty())?;
    let pass = find_value(lines, "password").unwrap_or_default();
    let encoded = STANDARD.encode(format!("{user}:{pass}"));
    Some(auth_header(format!("Basic {encoded}")))
}

/// A GraphQL query as the `{"query", "variables"}` JSON the app sends.
/// Variables that are not JSON become a warning and are left out.
fn graphql_json(query: String, vars: Option<&str>, warnings: &mut Vec<String>) -> String {
    let vars_val = match vars.map(serde_json::from_str::<serde_json::Value>) {
        Some(Ok(vars)) => vars,
        Some(Err(e)) => {
            warnings.push(format!(
                "GraphQL variables are not valid JSON ({e}); not imported"
            ));
            serde_json::Value::Null
        }
        None => serde_json::Value::Null,
    };
    let wrapped = if vars_val.is_null() {
        serde_json::json!({ "query": query })
    } else {
        serde_json::json!({ "query": query, "variables": vars_val })
    };
    format!("{wrapped:#}")
}

/// `url` with the enabled query params it does not already carry. Bruno
/// mirrors `params:query` into the URL's query string, so appending every
/// param would double each one.
fn with_query(url: String, params: &[KeyValue]) -> String {
    let existing = url.split_once('?').map_or("", |(_, q)| q);
    let has_key = |key: &str| {
        existing
            .split('&')
            .any(|pair| pair.split('=').next() == Some(key))
    };
    let qs = params
        .iter()
        .filter(|kv| kv.enabled && !has_key(&kv.key))
        .map(|kv| {
            format!(
                "{}={}",
                urlencoding::encode(&kv.key),
                urlencoding::encode(&kv.value)
            )
        })
        .collect::<Vec<_>>()
        .join("&");
    match (qs.is_empty(), url.contains('?')) {
        (true, _) => url,
        (false, true) => format!("{url}&{qs}"),
        (false, false) => format!("{url}?{qs}"),
    }
}

/// The placeholder name of a `:name` path segment, if it is one.
fn placeholder_name(segment: &str) -> Option<&str> {
    segment
        .strip_prefix(':')
        .filter(|n| !n.is_empty() && n.chars().all(|c| c.is_alphanumeric() || c == '_'))
}

/// Substitute Bruno `:name` path placeholders with their `params:path` values,
/// matching whole segments as Bruno does (so `https://`, `host:8080` and
/// userinfo are never touched). Anything that cannot be paired up is reported
/// as a warning rather than dropped in silence.
fn apply_path_params(url: &str, params: &[KeyValue]) -> (String, Vec<String>) {
    let (path, suffix) = url.find(['?', '#']).map_or((url, ""), |i| url.split_at(i));
    let mut warnings = Vec::new();
    let mut used: Vec<&str> = Vec::new();
    let mut segments = Vec::new();
    for segment in path.split('/') {
        let Some(name) = placeholder_name(segment) else {
            segments.push(segment.to_string());
            continue;
        };
        let Some(param) = params.iter().find(|p| p.key == name) else {
            warnings.push(format!("Path parameter `:{name}` has no value"));
            segments.push(segment.to_string());
            continue;
        };
        used.push(name);
        segments.push(param.value.clone());
    }
    let substituted = segments.join("/");
    for p in params.iter().filter(|p| !used.contains(&p.key.as_str())) {
        warnings.push(format!(
            "Path parameter `{}` matches no `:{}` placeholder in the URL",
            p.key, p.key
        ));
    }
    (format!("{substituted}{suffix}"), warnings)
}

/// What the blocks of one .bru file have said so far.
#[derive(Default)]
struct BruFile {
    name: String,
    method: Option<String>,
    url: String,
    headers: Vec<KeyValue>,
    query_params: Vec<KeyValue>,
    path_params: Vec<KeyValue>,
    protocol: Option<Protocol>,
    scripts: Scripts,
    graphql_vars: Option<String>,
    body_mode: Option<String>,
    bodies: Vec<(String, String)>,
}

impl BruFile {
    /// The request name, and the GraphQL type Bruno records here.
    fn read_meta(&mut self, lines: &[String]) {
        for (k, v) in lines.iter().filter_map(|l| split_kv(l)) {
            match k.as_str() {
                "name" => self.name = v,
                "type" if v == "graphql" => self.protocol = Some(Protocol::GraphQL),
                _ => {}
            }
        }
    }

    /// An API key goes to the query string or the headers, as placed.
    fn read_api_key(&mut self, lines: &[String]) {
        let Some(key) = find_value(lines, "key").filter(|k| !k.is_empty()) else {
            return;
        };
        let kv = KeyValue {
            key,
            value: find_value(lines, "value").unwrap_or_default(),
            enabled: true,
        };
        if find_value(lines, "placement").as_deref() == Some("query") {
            self.query_params.push(kv);
        } else {
            self.headers.push(kv);
        }
    }

    /// Record one block; blocks this importer does not know are ignored.
    fn read_block(&mut self, block_name: &str, lines: &[String]) {
        match block_name {
            "meta" => self.read_meta(lines),
            "get" | "post" | "put" | "delete" | "patch" | "head" | "options" => {
                self.method = Some(block_name.to_uppercase());
                if let Some(v) = find_value(lines, "url") {
                    self.url = v;
                }
                self.body_mode = find_value(lines, "body");
            }
            "headers" => collect_kv(lines, &mut self.headers),
            // `query` is the legacy block name; bru lang v2 writes `params:query`.
            "query" | "params:query" => collect_kv(lines, &mut self.query_params),
            "params:path" => collect_kv(lines, &mut self.path_params),
            "auth:bearer" => {
                if let Some(v) = find_value(lines, "token") {
                    self.headers.push(auth_header(format!("Bearer {v}")));
                }
            }
            "auth:basic" => self.headers.extend(basic_auth(lines)),
            "auth:apikey" => self.read_api_key(lines),
            "body:json" | "body:text" | "body:xml" | GRAPHQL_BODY => {
                self.bodies
                    .push((block_name.to_string(), block_text(lines)));
            }
            "body:graphql:vars" => self.graphql_vars = Some(block_text(lines)),
            MULTIPART_BODY | URLENCODED_BODY => {
                self.bodies
                    .push((block_name.to_string(), form_body(block_name, lines)));
            }
            "script:pre-request" => self.scripts.pre_script = Some(block_text(lines)),
            "script:post-response" => self.scripts.post_script = Some(block_text(lines)),
            "tests" => self.scripts.tests = Some(block_text(lines)),
            _ => {}
        }
    }

    /// The selected body, wrapped as GraphQL JSON when the request is one.
    fn take_body(&mut self, warnings: &mut Vec<String>) -> String {
        let mut body = String::new();
        if let Some((block, text)) = selected_body(&self.bodies, self.body_mode.as_deref()) {
            body = text.clone();
            match block.as_str() {
                GRAPHQL_BODY => self.protocol = Some(Protocol::GraphQL),
                MULTIPART_BODY => self
                    .headers
                    .push(KeyValue::new(CONTENT_TYPE, "multipart/form-data")),
                _ => {}
            }
        }
        if self.protocol == Some(Protocol::GraphQL) && !body.is_empty() {
            body = graphql_json(body, self.graphql_vars.as_deref(), warnings);
        }
        body
    }

    /// The request the file describes, or an error when it has no URL.
    fn into_request(mut self, warnings: &mut Vec<String>) -> Result<Request, ImportError> {
        if self.url.is_empty() {
            return Err(ImportError::NoUrl("Bruno file"));
        }
        let body = self.take_body(warnings);
        let (url, path_warnings) = apply_path_params(&self.url, &self.path_params);
        warnings.extend(path_warnings);

        let method = self.method.as_deref().and_then(HttpMethod::from_str);
        let mut request = Request::new(
            method.unwrap_or(HttpMethod::Get),
            with_query(url, &self.query_params),
        );
        request.meta.name = (!self.name.is_empty()).then_some(self.name);
        request.meta.protocol = self.protocol;
        request.headers = self.headers;
        request.body = (!body.is_empty()).then_some(body);
        request.scripts = self.scripts;
        Ok(request)
    }
}

/// Parse one Bruno .bru file into a request.
pub fn parse_bruno(content: &str) -> Result<ImportResult, ImportError> {
    let mut file = BruFile::default();
    for (block_name, lines) in &parse_blocks(content) {
        file.read_block(block_name, lines);
    }
    let mut result = ImportResult::new();
    let request = file.into_request(&mut result.warnings)?;
    result.add_request(request);
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"
meta {
  name: Get Users
  type: http
  seq: 1
}

get {
  url: https://api.example.com/users
  body: none
  auth: none
}

headers {
  Content-Type: application/json
  X-API-Key: secret
  ~X-Disabled: ignored
}
"#;

    const SAMPLE_AUTH: &str = r#"
meta {
  name: Auth Request
  type: http
  seq: 1
}

post {
  url: https://api.example.com/data
  body: json
  auth: bearer
}

auth:bearer {
  token: mytoken123
}

body:json {
  {"key": "value"}
}
"#;

    const SAMPLE_SCRIPTS: &str = r#"
meta {
  name: Scripted Request
  type: http
  seq: 1
}

get {
  url: https://api.example.com/users
  body: none
  auth: none
}

script:pre-request {
  bru.setVar("ts", Date.now());
}

script:post-response {
  bru.setVar("userId", res.body.id);
}

tests {
  test("status 200", function() {
    expect(res.status).to.equal(200);
  });
}
"#;

    #[test]
    fn test_parse_bruno_basic() {
        let result = parse_bruno(SAMPLE).unwrap();
        assert_eq!(result.requests.len(), 1);
        let req = &result.requests[0];
        assert_eq!(req.url, "https://api.example.com/users");
        assert_eq!(req.meta.name.as_deref(), Some("Get Users"));
        // Disabled header (~X-Disabled) must be imported with enabled=false
        let enabled: Vec<_> = req.headers.iter().filter(|h| h.enabled).collect();
        let disabled: Vec<_> = req.headers.iter().filter(|h| !h.enabled).collect();
        assert_eq!(enabled.len(), 2);
        assert_eq!(disabled.len(), 1);
        assert_eq!(disabled[0].key, "X-Disabled");
    }

    #[test]
    fn test_bearer_auth() {
        let result = parse_bruno(SAMPLE_AUTH).unwrap();
        let req = &result.requests[0];
        let auth = req
            .headers
            .iter()
            .find(|h| h.key == "Authorization")
            .unwrap();
        assert_eq!(auth.value, "Bearer mytoken123");
        assert!(req.body.is_some());
    }

    #[test]
    fn test_scripts() {
        let result = parse_bruno(SAMPLE_SCRIPTS).unwrap();
        let req = &result.requests[0];
        assert!(req.scripts.pre_script.is_some());
        assert!(req.scripts.post_script.is_some());
        assert!(req.scripts.tests.is_some());
        assert!(
            req.scripts
                .pre_script
                .as_ref()
                .unwrap()
                .contains("bru.setVar")
        );
    }

    #[test]
    fn test_apikey_query_placement() {
        let bru = r#"
meta {
  name: Apikey Query
  type: http
  seq: 1
}

get {
  url: https://api.example.com/data
  body: none
  auth: apikey
}

auth:apikey {
  key: api_key
  value: secret123
  placement: query
}
"#;
        let result = parse_bruno(bru).unwrap();
        let req = &result.requests[0];
        assert!(
            req.url.contains("api_key=secret123"),
            "query param missing from URL"
        );
        assert!(
            !req.headers.iter().any(|h| h.key == "api_key"),
            "apikey must not be in headers"
        );
    }

    #[test]
    fn test_graphql_with_variables() {
        let bru = r#"
meta {
  name: GQL Query
  type: graphql
  seq: 1
}

post {
  url: https://api.example.com/graphql
  body: graphql
  auth: none
}

body:graphql {
  query GetUser($id: ID!) { user(id: $id) { name } }
}

body:graphql:vars {
  {"id": "42"}
}
"#;
        let result = parse_bruno(bru).unwrap();
        let req = &result.requests[0];
        assert_eq!(req.meta.protocol, Some(Protocol::GraphQL));
        let body = req.body.as_ref().unwrap();
        let parsed: serde_json::Value = serde_json::from_str(body).expect("body must be JSON");
        assert!(parsed.get("query").is_some());
        assert_eq!(parsed["variables"]["id"].as_str(), Some("42"));
    }

    #[test]
    fn test_unterminated_block_is_not_dropped() {
        // A truncated .bru file (or one whose last block simply lacks its
        // closing brace) used to have that whole block discarded, so the
        // headers below were silently lost while the request still imported
        // successfully: data loss with no error and no warning.
        let bru = "meta {\n  name: Truncated\n}\n\nget {\n  url: https://api.example.com/x\n}\n\nheaders {\n  X-Kept: yes\n";
        let result = parse_bruno(bru).unwrap();
        let req = &result.requests[0];
        assert!(
            req.headers.iter().any(|h| h.key == "X-Kept"),
            "headers from the unterminated block must survive: {:?}",
            req.headers
        );
    }

    #[test]
    fn test_degenerate_input_never_panics() {
        for input in [
            "",
            "   ",
            "\n\n\n",
            "{",
            "}",
            "meta {",
            "meta {\n}",
            "get {\n}",
            "get {\n  url:\n}",
            "headers {\n  novalue\n}",
            "body:json {\n  {\"a\": \"}\"}\n}",
            "\u{0}\u{1b}[31m",
            "🙂 {\n  x: 1\n}",
            "{\"info\": {\"name\": \"a postman file\"}}",
            &"{".repeat(5000),
            &"a {\n".repeat(2000),
        ] {
            let _ = parse_bruno(input);
        }
    }

    #[test]
    fn test_missing_url_is_an_error_not_an_empty_request() {
        let err = parse_bruno("meta {\n  name: No URL\n}\n").unwrap_err();
        assert!(
            matches!(err, ImportError::NoUrl("Bruno file")),
            "unexpected error: {err}"
        );
    }

    #[test]
    fn test_unicode_name_url_and_headers() {
        let bru = "meta {\n  name: ユーザー一覧 🙂\n}\n\nget {\n  url: https://例え.テスト/ユーザー\n}\n\nheaders {\n  X-Ünïcödé: välüe-🎉\n}\n";
        let result = parse_bruno(bru).unwrap();
        let req = &result.requests[0];
        assert_eq!(req.meta.name.as_deref(), Some("ユーザー一覧 🙂"));
        assert_eq!(req.url, "https://例え.テスト/ユーザー");
        assert!(
            req.headers
                .iter()
                .any(|h| h.key == "X-Ünïcödé" && h.value == "välüe-🎉")
        );
    }

    #[test]
    fn test_query_params_appended_to_url_that_already_has_a_query() {
        let bru = "meta {\n  name: Q\n}\n\nget {\n  url: https://api.example.com/s?a=1\n}\n\nquery {\n  b: 2\n  ~c: 3\n}\n";
        let result = parse_bruno(bru).unwrap();
        let url = &result.requests[0].url;
        assert!(url.contains("a=1"), "existing query lost: {}", url);
        assert!(url.contains("b=2"), "new query param missing: {}", url);
        assert!(
            !url.contains("c=3"),
            "disabled query param must not be sent: {}",
            url
        );
        assert_eq!(
            url.matches('?').count(),
            1,
            "malformed query string: {}",
            url
        );
    }

    #[test]
    fn test_body_with_braces_in_strings_is_preserved() {
        let bru = "meta {\n  name: Braces\n}\n\npost {\n  url: https://api.example.com/x\n}\n\nbody:json {\n  {\"tpl\": \"{{name}}\", \"brace\": \"}\"}\n}\n";
        let result = parse_bruno(bru).unwrap();
        let body = result.requests[0].body.as_deref().unwrap();
        assert!(body.contains("{{name}}"), "body truncated: {}", body);
        assert!(
            body.contains("\"brace\": \"}\""),
            "body truncated: {}",
            body
        );
    }

    #[test]
    fn test_graphql_with_invalid_variables_json_keeps_the_query() {
        let bru = "meta {\n  name: G\n  type: graphql\n}\n\npost {\n  url: https://api.example.com/graphql\n}\n\nbody:graphql {\n  query { me { id } }\n}\n\nbody:graphql:vars {\n  not json at all\n}\n";
        let result = parse_bruno(bru).unwrap();
        let body = result.requests[0].body.as_deref().unwrap();
        let parsed: serde_json::Value =
            serde_json::from_str(body).expect("body must still be valid JSON");
        assert!(
            parsed["query"].as_str().unwrap_or("").contains("me"),
            "query lost when variables were unparseable: {}",
            body
        );
    }

    /// FIXED: unparsable GraphQL variables were dropped with no warning.
    #[test]
    fn invalid_graphql_variables_are_warned() {
        let bru = "meta {\n  name: G\n  type: graphql\n}\n\npost {\n  url: https://x.test/gql\n}\n\nbody:graphql {\n  query { me }\n}\n\nbody:graphql:vars {\n  not json\n}\n";
        let result = parse_bruno(bru).unwrap();
        assert!(
            result.warnings.iter().any(|w| w.contains("variables")),
            "{:?}",
            result.warnings
        );
    }

    /// FIXED: the method block's `body:` mode was ignored, so a leftover
    /// body block of another mode was imported.
    #[test]
    fn only_the_selected_body_mode_is_imported() {
        let bru = "meta {\n  name: B\n}\n\npost {\n  url: https://x.test/a\n  body: text\n}\n\nbody:json {\n  {\"stale\": true}\n}\n\nbody:text {\n  fresh\n}\n";
        assert_eq!(
            parse_bruno(bru).unwrap().requests[0].body.as_deref(),
            Some("fresh")
        );

        let none = "meta {\n  name: N\n}\n\npost {\n  url: https://x.test/a\n  body: none\n}\n\nbody:json {\n  {\"stale\": true}\n}\n";
        assert_eq!(parse_bruno(none).unwrap().requests[0].body, None);
    }

    /// FIXED: the request bypassed `add_request`, leaving `request_folders`
    /// shorter than `requests`.
    #[test]
    fn request_folders_match_requests() {
        let result = parse_bruno(SAMPLE).unwrap();
        assert_eq!(result.request_folders.len(), result.requests.len());
    }

    #[test]
    fn test_basic_auth_without_password() {
        let bru = "meta {\n  name: B\n}\n\nget {\n  url: https://api.example.com/x\n}\n\nauth:basic {\n  username: alice\n}\n";
        let result = parse_bruno(bru).unwrap();
        let auth = result.requests[0]
            .headers
            .iter()
            .find(|h| h.key == "Authorization")
            .expect("basic auth header must be emitted");
        use base64::{Engine, engine::general_purpose::STANDARD};
        assert_eq!(auth.value, format!("Basic {}", STANDARD.encode("alice:")));
    }

    /// REGRESSION: bru lang v2 carries path variable values in a `params:path`
    /// block, with the URL keeping the `:id` placeholder. Both that block and
    /// v2's `params:query` were unrecognised block names, so every path and
    /// query parameter value was dropped on import with no error and no
    /// warning; the request still imported "successfully", just wrong.
    ///
    /// FIXED: `params:path` values are substituted into the URL path, matching
    /// whole segments as Bruno does, `params:query` is treated as an
    /// alias of the legacy `query` block, and anything that cannot be paired
    /// up is reported through `ImportResult::warnings`.
    #[test]
    fn test_bruno_path_params_are_imported() {
        let bru = "meta {\n  name: P\n}\n\nget {\n  url: https://api.example.com/users/:id\n}\n\nparams:path {\n  id: 42\n}\n";
        let result = parse_bruno(bru).unwrap();
        assert_eq!(result.requests[0].url, "https://api.example.com/users/42");
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    }

    #[test]
    fn test_params_query_block_is_an_alias_of_query() {
        let bru = "meta {\n  name: Q2\n}\n\nget {\n  url: https://api.example.com/s\n}\n\nparams:query {\n  page: 1\n  ~limit: 20\n}\n";
        let url = &parse_bruno(bru).unwrap().requests[0].url;
        assert_eq!(url, "https://api.example.com/s?page=1");
    }

    /// Bruno writes `params:query` entries into the URL string as well, so a
    /// naive append doubles every parameter (`?limit=3&limit=3`).
    #[test]
    fn test_params_query_mirrored_in_url_is_not_duplicated() {
        let bru = "meta {\n  name: M\n}\n\nget {\n  url: https://api.example.com/todos/:num?limit=3\n}\n\nparams:query {\n  limit: 3\n  page: 2\n}\n\nparams:path {\n  num: 1\n}\n";
        let url = &parse_bruno(bru).unwrap().requests[0].url;
        assert_eq!(url, "https://api.example.com/todos/1?limit=3&page=2");
    }

    #[test]
    fn test_path_params_substitute_every_placeholder_and_leave_the_rest_alone() {
        let bru = "meta {\n  name: Multi\n}\n\nget {\n  url: https://user:pw@api.example.com:8443/o/:orgId/u/:userId/raw?a=:notAParam\n}\n\nparams:path {\n  orgId: acme\n  userId: 7\n}\n";
        let result = parse_bruno(bru).unwrap();
        assert_eq!(
            result.requests[0].url,
            "https://user:pw@api.example.com:8443/o/acme/u/7/raw?a=:notAParam"
        );
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    }

    #[test]
    fn test_unpaired_path_params_are_warned_about_not_dropped() {
        let bru = "meta {\n  name: W\n}\n\nget {\n  url: https://api.example.com/users/:id/posts/:postId\n}\n\nparams:path {\n  id: 42\n  stray: 9\n}\n";
        let result = parse_bruno(bru).unwrap();
        // The unfilled placeholder stays in the URL rather than being blanked.
        assert_eq!(
            result.requests[0].url,
            "https://api.example.com/users/42/posts/:postId"
        );
        assert!(
            result.warnings.iter().any(|w| w.contains(":postId")),
            "missing value not reported: {:?}",
            result.warnings
        );
        assert!(
            result.warnings.iter().any(|w| w.contains("stray")),
            "unused path param not reported: {:?}",
            result.warnings
        );
    }

    #[test]
    fn test_path_params_with_unicode_and_no_url_query() {
        let bru = "meta {\n  name: U\n}\n\nget {\n  url: https://api.example.com/ユーザー/:名前\n}\n\nparams:path {\n  名前: 🙂\n}\n";
        let result = parse_bruno(bru).unwrap();
        assert_eq!(
            result.requests[0].url,
            "https://api.example.com/ユーザー/🙂"
        );
    }

    #[test]
    fn test_multipart_form() {
        let bru = r#"
meta {
  name: Upload
  type: http
  seq: 1
}

post {
  url: https://api.example.com/upload
  body: multipart-form
  auth: none
}

body:multipart-form {
  name: John
  file: /path/to/file.txt
}
"#;
        let result = parse_bruno(bru).unwrap();
        let req = &result.requests[0];
        assert!(
            req.headers
                .iter()
                .any(|h| h.key == "Content-Type" && h.value == "multipart/form-data")
        );
        assert!(
            req.body
                .as_ref()
                .map(|b| b.contains("name=John"))
                .unwrap_or(false)
        );
    }
}
