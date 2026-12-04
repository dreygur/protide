//! cURL command parser
//!
//! Parses cURL commands into HTTP requests.

mod args;

use http_parser::{HttpMethod, KeyValue, Request, RequestMeta};

use super::{ImportError, ImportResult};
use args::parse_curl_args;

/// Flags whose value means nothing to a request, so it is skipped. Other
/// unknown flags take no value and are dropped on their own.
const IGNORED_WITH_VALUE: [&str; 6] = [
    "-o",
    "--output",
    "--connect-timeout",
    "-m",
    "--max-time",
    "--retry",
];
/// Flags followed by a value this importer reads.
const VALUE_FLAGS: [&str; 20] = [
    "-X",
    "--request",
    "-H",
    "--header",
    "-d",
    "--data",
    "--data-raw",
    "--data-binary",
    "-F",
    "--form",
    "--form-string",
    "--data-urlencode",
    "-u",
    "--user",
    "-A",
    "--user-agent",
    "-e",
    "--referer",
    "-b",
    "--cookie",
];
/// What `--compressed` makes curl accept.
const COMPRESSED_ENCODINGS: &str = "gzip, deflate, br";
/// Path segments too generic to name a request after.
const GENERIC_SEGMENTS: [&str; 3] = ["api", "v1", "v2"];

/// `--data-urlencode` encodes only the content: `name=content` keeps
/// `name=`, and a leading `=` is dropped.
fn urlencode_data(arg: &str) -> String {
    match arg.split_once('=') {
        Some(("", content)) => urlencoding::encode(content).into_owned(),
        Some((name, content)) => format!("{name}={}", urlencoding::encode(content)),
        None => urlencoding::encode(arg).into_owned(),
    }
}

/// Append a data segment to the body, joining repeated segments with '&'.
fn append_body(body: &mut Option<String>, part: &str) {
    match body {
        Some(existing) => {
            existing.push('&');
            existing.push_str(part);
        }
        None => *body = Some(part.to_string()),
    }
}

/// Parse a header string "Key: Value" into (key, value)
fn parse_header(header: &str) -> Option<(String, String)> {
    let (key, value) = header.split_once(':')?;
    Some((key.trim().to_string(), value.trim().to_string()))
}

/// `-u user:password` as the Basic credentials curl would send.
fn base64_encode(input: &str) -> String {
    use base64::{Engine, engine::general_purpose::STANDARD};
    STANDARD.encode(input.as_bytes())
}

/// A request name from the last meaningful path segment, without its
/// extension, else the host.
fn extract_name_from_url(url: &str) -> Option<String> {
    let url = url::Url::parse(url).ok()?;
    let last = url.path().split('/').rfind(|s| !s.is_empty());
    let name = last.and_then(|s| s.split('.').next()).unwrap_or_default();
    if !name.is_empty() && !GENERIC_SEGMENTS.contains(&name) {
        return Some(name.to_string());
    }
    url.host_str().map(str::to_string)
}

/// What the flags of one command have said so far.
#[derive(Default)]
struct Command {
    explicit_method: Option<HttpMethod>,
    data_in_query: bool,
    url: String,
    headers: Vec<KeyValue>,
    body: Option<String>,
}

impl Command {
    /// Record a flag's value.
    fn apply_value(&mut self, flag: &str, value: String) -> Result<(), ImportError> {
        match flag {
            "-X" | "--request" => {
                let method = HttpMethod::from_str(&value)
                    .ok_or_else(|| ImportError::UnknownMethod(value.clone()))?;
                self.explicit_method = Some(method);
            }
            "-H" | "--header" => {
                if let Some((key, value)) = parse_header(&value) {
                    self.headers.push(KeyValue::new(key, value));
                }
            }
            "--data-urlencode" => append_body(&mut self.body, &urlencode_data(&value)),
            "-u" | "--user" => {
                let auth = format!("Basic {}", base64_encode(&value));
                self.headers.push(KeyValue::new("Authorization", auth));
            }
            "-A" | "--user-agent" => self.headers.push(KeyValue::new("User-Agent", value)),
            "-e" | "--referer" => self.headers.push(KeyValue::new("Referer", value)),
            "-b" | "--cookie" => self.headers.push(KeyValue::new("Cookie", value)),
            // Every data and form flag; repeats are joined with '&', as curl does.
            _ => append_body(&mut self.body, &value),
        }
        Ok(())
    }

    /// Take `arg` as the URL if it looks like one. Values of flags this
    /// importer does not know arrive here as bare arguments, and the
    /// "contains a dot" test accepts things like "photo.jpg" or
    /// "proxy.internal:8080". So the first URL found stays, and only a later
    /// argument with an explicit scheme replaces one without; otherwise a
    /// stray flag value silently redirects the imported request.
    fn consider_url(&mut self, arg: String) {
        let looks_like_url = arg.contains("://") || arg.contains('.');
        if arg.starts_with('-') || !looks_like_url {
            return;
        }
        let upgrades_scheme = arg.contains("://") && !self.url.contains("://");
        if self.url.is_empty() || upgrades_scheme {
            self.url = arg;
        }
    }

    /// Read one argument, taking a flag's value from `args`.
    fn apply(
        &mut self,
        arg: String,
        args: &mut impl Iterator<Item = String>,
    ) -> Result<(), ImportError> {
        let arg_str = arg.as_str();
        if VALUE_FLAGS.contains(&arg_str) {
            return match args.next() {
                Some(value) => self.apply_value(arg_str, value),
                None => Ok(()),
            };
        }
        if IGNORED_WITH_VALUE.contains(&arg_str) {
            args.next();
            return Ok(());
        }
        match arg_str {
            "--compressed" => {
                let has_encoding = self
                    .headers
                    .iter()
                    .any(|h| h.key.eq_ignore_ascii_case("Accept-Encoding"));
                if !has_encoding {
                    self.headers
                        .push(KeyValue::new("Accept-Encoding", COMPRESSED_ENCODINGS));
                }
            }
            "-I" | "--head" => self.explicit_method = Some(HttpMethod::Head),
            "-G" | "--get" => self.data_in_query = true,
            _ => self.consider_url(arg),
        }
        Ok(())
    }

    /// The request curl would send for these flags.
    fn into_request(mut self) -> Result<Request, ImportError> {
        if self.url.is_empty() {
            return Err(ImportError::NoUrl("cURL command"));
        }
        let name = extract_name_from_url(&self.url);
        let mut url = self.url;
        if !url.contains("://") {
            url = format!("http://{url}");
        }

        // `-G` sends the data as the query string, which keeps the request a GET
        if self.data_in_query
            && let Some(data) = self.body.take()
        {
            let separator = if url.contains('?') { '&' } else { '?' };
            url = format!("{url}{separator}{data}");
        }
        // curl sends data as POST unless a method was named
        let method = match (self.explicit_method, &self.body) {
            (Some(method), _) => method,
            (None, Some(_)) => HttpMethod::Post,
            (None, None) => HttpMethod::Get,
        };

        let mut request = Request::new(method, url);
        request.headers = self.headers;
        request.body = self.body;
        request.meta = RequestMeta {
            name,
            ..Default::default()
        };
        Ok(request)
    }
}

/// Parse a single cURL command
fn parse_single_curl(input: &str) -> Result<Request, ImportError> {
    let mut command = Command::default();
    let mut args = parse_curl_args(input)?.into_iter();
    while let Some(arg) = args.next() {
        command.apply(arg, &mut args)?;
    }
    command.into_request()
}

/// Whether a line starts a curl command.
pub(super) fn starts_curl(line: &str) -> bool {
    line.starts_with("curl ") || line.starts_with("curl\t")
}

/// Physical lines joined where a backslash continues them, so that when
/// several commands are split apart a continuation line (which does not
/// start with "curl ") stays attached to its command instead of being
/// silently dropped.
fn logical_lines(input: &str) -> Vec<String> {
    let mut lines = Vec::new();
    let mut current = String::new();
    for line in input.lines() {
        let trimmed_end = line.trim_end();
        if let Some(stripped) = trimmed_end.strip_suffix('\\') {
            current.push_str(stripped);
            current.push(' ');
        } else {
            current.push_str(trimmed_end);
            lines.push(std::mem::take(&mut current));
        }
    }
    if !current.is_empty() {
        lines.push(current);
    }
    lines
}

/// Parse one or more cURL commands, one request each. A command that fails
/// is a warning while another succeeds.
pub fn parse_curl(input: &str) -> Result<ImportResult, ImportError> {
    let mut result = ImportResult::new();
    let lines = logical_lines(input);
    for command in lines.iter().map(|l| l.trim()).filter(|l| starts_curl(l)) {
        match parse_single_curl(command) {
            Ok(request) => result.add_request(request),
            Err(e) => result.add_warning(e.to_string()),
        }
    }

    // No line started a command, so the whole input is tried as one
    if result.requests.is_empty() {
        let request = parse_single_curl(input.trim())?;
        result.add_request(request);
    }

    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_simple_get() {
        let result = parse_curl("curl https://api.example.com/users").unwrap();
        assert_eq!(result.requests.len(), 1);
        let req = &result.requests[0];
        assert_eq!(req.method, HttpMethod::Get);
        assert_eq!(req.url, "https://api.example.com/users");
    }

    #[test]
    fn test_post_with_data() {
        let result = parse_curl(r#"curl -X POST -H "Content-Type: application/json" -d '{"name":"test"}' https://api.example.com/users"#).unwrap();
        assert_eq!(result.requests.len(), 1);
        let req = &result.requests[0];
        assert_eq!(req.method, HttpMethod::Post);
        assert_eq!(req.body, Some(r#"{"name":"test"}"#.to_string()));
        assert!(
            req.headers
                .iter()
                .any(|h| h.key == "Content-Type" && h.value == "application/json")
        );
    }

    #[test]
    fn test_headers() {
        let result = parse_curl(r#"curl -H "Authorization: Bearer token123" -H "Accept: application/json" https://api.example.com"#).unwrap();
        let req = &result.requests[0];
        assert!(
            req.headers
                .iter()
                .any(|h| h.key == "Authorization" && h.value == "Bearer token123")
        );
        assert!(
            req.headers
                .iter()
                .any(|h| h.key == "Accept" && h.value == "application/json")
        );
    }

    #[test]
    fn test_basic_auth() {
        let result = parse_curl(r#"curl -u "user:password" https://api.example.com"#).unwrap();
        let req = &result.requests[0];
        assert!(
            req.headers
                .iter()
                .any(|h| h.key == "Authorization" && h.value.starts_with("Basic "))
        );
    }

    #[test]
    fn test_implicit_post() {
        let result = parse_curl(r#"curl -d "data=value" https://api.example.com"#).unwrap();
        let req = &result.requests[0];
        assert_eq!(req.method, HttpMethod::Post);
    }

    #[test]
    fn test_quoted_args() {
        let args = parse_curl_args(
            r#"-H "Content-Type: application/json" -d '{"key": "value"}' https://example.com"#,
        )
        .unwrap();
        assert!(args.contains(&"Content-Type: application/json".to_string()));
        assert!(args.contains(&r#"{"key": "value"}"#.to_string()));
    }

    #[test]
    fn test_multiple_multiline_curl_commands_keep_headers() {
        // Two curl commands, each continuing its lines with a backslash (as
        // browsers' "copy as cURL" commonly produce). parse_curl() first joins
        // continued physical lines into logical lines, then splits
        // on lines starting with "curl ", so each command's continuation line
        // stays attached to the right command and no headers are lost.
        let cmd = "curl https://api.example.com/a \\\n  -H \"X-Test: 1\"\ncurl https://api.example.com/b \\\n  -H \"X-Test: 2\"";
        let result = parse_curl(cmd).unwrap();
        assert_eq!(
            result.requests.len(),
            2,
            "expected 2 requests, got {:?}",
            result.requests
        );
        assert!(
            result.requests[0]
                .headers
                .iter()
                .any(|h| h.key == "X-Test" && h.value == "1"),
            "expected X-Test header on first request, got {:?}",
            result.requests[0].headers
        );
        assert!(
            result.requests[1]
                .headers
                .iter()
                .any(|h| h.key == "X-Test" && h.value == "2"),
            "expected X-Test header on second request, got {:?}",
            result.requests[1].headers
        );
    }

    #[test]
    fn test_form_upload_does_not_overwrite_the_url() {
        // `-F` was not recognised, so its value fell through to the URL
        // heuristic (it contains a '.') and replaced the real URL that had
        // already been parsed, so the request silently pointed at
        // "http://file=@photo.jpg" and the form data was dropped entirely.
        let result =
            parse_curl(r#"curl https://api.example.com/upload -F "file=@photo.jpg""#).unwrap();
        let req = &result.requests[0];
        assert_eq!(
            req.url, "https://api.example.com/upload",
            "form field must not be mistaken for the URL"
        );
        assert_eq!(req.method, HttpMethod::Post);
        assert_eq!(
            req.body.as_deref(),
            Some("file=@photo.jpg"),
            "form data must not be dropped"
        );
    }

    #[test]
    fn test_url_is_not_overwritten_by_unknown_flag_values() {
        // An unrecognised flag that takes a value (here `--proxy`) leaves
        // its value as a bareword argument; it must not displace the URL.
        let result =
            parse_curl("curl https://api.example.com/users --proxy proxy.internal:8080").unwrap();
        assert_eq!(result.requests[0].url, "https://api.example.com/users");
    }

    #[test]
    fn test_scheme_bearing_url_wins_over_earlier_bareword() {
        let result = parse_curl("curl -F upload.txt https://api.example.com/users").unwrap();
        assert_eq!(result.requests[0].url, "https://api.example.com/users");
    }

    #[test]
    fn test_repeated_data_flags_are_concatenated() {
        // Real curl joins repeated -d values with '&'. Keeping only the last
        // one silently drops the rest of the payload.
        let result = parse_curl("curl -d a=1 -d b=2 -d c=3 https://api.example.com").unwrap();
        assert_eq!(result.requests[0].body.as_deref(), Some("a=1&b=2&c=3"));
    }

    #[test]
    fn test_empty_and_degenerate_input_never_panics() {
        for input in [
            "",
            "   ",
            "\n\n",
            "curl",
            "curl ",
            "curl -X",
            "curl -H",
            "curl -d",
            "curl -u",
            "curl --data-urlencode",
            "curl -X POST",
            "not a curl command at all",
            "curl '",
            "curl \"",
            "curl \\",
            "curl -H 'X: 1' \u{0}",
            "🙂",
        ] {
            // Must return Ok or Err, never panic.
            let _ = parse_curl(input);
        }
    }

    #[test]
    fn test_unterminated_quote_is_an_error_not_a_panic() {
        assert!(parse_curl("curl 'https://api.example.com").is_err());
        assert!(parse_curl("curl \"https://api.example.com").is_err());
    }

    #[test]
    fn test_missing_url_is_an_error() {
        let err = parse_curl("curl -X POST -H 'Accept: */*'").unwrap_err();
        assert!(
            matches!(err, ImportError::NoUrl("cURL command")),
            "unexpected error: {err}"
        );
    }

    #[test]
    fn test_unicode_url_and_headers_survive() {
        let result =
            parse_curl("curl 'https://例え.テスト/ユーザー?q=🙂' -H 'X-Ünïcödé: välüe-🎉'")
                .unwrap();
        let req = &result.requests[0];
        assert_eq!(req.url, "https://例え.テスト/ユーザー?q=🙂");
        assert!(
            req.headers
                .iter()
                .any(|h| h.key == "X-Ünïcödé" && h.value == "välüe-🎉")
        );
    }

    #[test]
    fn test_header_value_may_contain_colons() {
        let result =
            parse_curl("curl https://api.example.com -H 'X-Time: 12:30:00 +00:00'").unwrap();
        assert_eq!(result.requests[0].headers[0].value, "12:30:00 +00:00");
    }

    #[test]
    fn test_one_bad_command_does_not_drop_the_others() {
        let input = "curl https://api.example.com/a\ncurl -X NOPE https://api.example.com/b\ncurl https://api.example.com/c";
        let result = parse_curl(input).unwrap();
        assert_eq!(result.requests.len(), 2, "good commands must still import");
        assert_eq!(
            result.warnings.len(),
            1,
            "the failed command must be reported, not silently dropped"
        );
    }

    /// FIXED: data flags turned an explicit `-X GET` into POST.
    #[test]
    fn an_explicit_get_with_data_stays_get() {
        let result = parse_curl("curl -X GET -d '{}' https://es.example.com/_search").unwrap();
        assert_eq!(result.requests[0].method, HttpMethod::Get);
        assert_eq!(result.requests[0].body.as_deref(), Some("{}"));
    }

    /// FIXED: `-G` kept the data in the body instead of the query string.
    #[test]
    fn get_flag_moves_data_into_the_query() {
        let result = parse_curl("curl -G -d q=x -d n=1 https://api.example.com/s?a=0").unwrap();
        let req = &result.requests[0];
        assert_eq!(req.method, HttpMethod::Get);
        assert_eq!(req.url, "https://api.example.com/s?a=0&q=x&n=1");
        assert_eq!(req.body, None);
    }

    /// FIXED: the whole `name=value` was encoded, `=` included.
    #[test]
    fn data_urlencode_encodes_only_the_value() {
        let result =
            parse_curl("curl --data-urlencode 'q=a b' --data-urlencode '=c&d' https://x.test")
                .unwrap();
        assert_eq!(result.requests[0].body.as_deref(), Some("q=a%20b&c%26d"));
    }

    /// FIXED: bash `$'...'` quoting, which "copy as cURL" emits for bodies
    /// with quotes or newlines, kept the `$` and broke on `\'`.
    #[test]
    fn ansi_c_quoting_is_decoded() {
        let result = parse_curl(r#"curl https://x.test --data-raw $'{"a":"it\'s\nok"}'"#).unwrap();
        assert_eq!(
            result.requests[0].body.as_deref(),
            Some("{\"a\":\"it's\nok\"}")
        );
    }

    /// FIXED: `-XPOST` and `-H'X: 1'` were ignored.
    #[test]
    fn attached_short_flag_values_are_read() {
        let result = parse_curl("curl -XDELETE -H'X-A: 1' https://x.test/a").unwrap();
        let req = &result.requests[0];
        assert_eq!(req.method, HttpMethod::Delete);
        assert_eq!(req.get_header("X-A"), Some("1"));
    }

    #[test]
    fn test_multiline_backslash_continuation() {
        let cmd = "curl -X POST \\\n  -H \"Content-Type: application/json\" \\\n  https://api.example.com/users";
        let result = parse_curl(cmd).unwrap();
        assert_eq!(result.requests.len(), 1);
        let req = &result.requests[0];
        assert_eq!(req.method, HttpMethod::Post);
        assert_eq!(req.url, "https://api.example.com/users");
        assert!(req.headers.iter().any(|h| h.key == "Content-Type"));
    }
}
