use super::*;

/// Which sub-view is active inside the Body tab
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum BodyViewMode {
    #[default]
    Pretty,
    Raw,
    Preview,
}

impl BodyViewMode {
    pub(crate) const ALL: [BodyViewMode; 3] = [Self::Pretty, Self::Raw, Self::Preview];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Pretty => "Pretty",
            Self::Raw => "Raw",
            Self::Preview => "Preview",
        }
    }
}

/// What the panel asks of the window around it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResponseEvent {
    /// The Collapse response button: fold the panel to its 36px strip.
    ToggleCollapse,
}

/// Response data from an HTTP request
#[derive(Clone, Default)]
pub struct ResponseData {
    pub status: u16,
    pub status_text: String,
    pub headers: Vec<(String, String)>,
    pub body: String,
    pub time: Duration,
    pub size: usize,
}

impl ResponseData {
    pub fn is_success(&self) -> bool {
        (200..300).contains(&self.status)
    }

    pub fn is_error(&self) -> bool {
        self.status >= 400
    }
}

/// Parsed cookie from Set-Cookie header
#[derive(Clone, Debug)]
pub struct ParsedCookie {
    pub name: String,
    pub value: String,
    pub path: Option<String>,
    pub domain: Option<String>,
    pub expires: Option<String>,
    pub secure: bool,
    pub http_only: bool,
}

impl ParsedCookie {
    /// Parse a Set-Cookie header value
    pub fn parse(header_value: &str) -> Option<Self> {
        let mut parts = header_value.split(';');
        let name_value = parts.next()?.trim();
        let mut split = name_value.splitn(2, '=');
        let name = split.next()?.trim().to_string();
        let value = split.next().unwrap_or("").trim().to_string();

        if name.is_empty() {
            return None;
        }

        let mut cookie = ParsedCookie {
            name,
            value,
            path: None,
            domain: None,
            expires: None,
            secure: false,
            http_only: false,
        };

        for part in parts {
            let part = part.trim();
            let lower = part.to_lowercase();
            if lower == "secure" {
                cookie.secure = true;
            } else if lower == "httponly" {
                cookie.http_only = true;
            } else if let Some(val) = part
                .strip_prefix("Path=")
                .or_else(|| part.strip_prefix("path="))
            {
                cookie.path = Some(val.to_string());
            } else if let Some(val) = part
                .strip_prefix("Domain=")
                .or_else(|| part.strip_prefix("domain="))
            {
                cookie.domain = Some(val.to_string());
            } else if let Some(val) = part
                .strip_prefix("Expires=")
                .or_else(|| part.strip_prefix("expires="))
            {
                cookie.expires = Some(val.to_string());
            }
        }
        Some(cookie)
    }
}

/// Copy feedback type
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum CopyFeedback {
    Body,
    Headers,
    HdrVal,
    Extract,
}

pub fn format_size(bytes: usize) -> String {
    if bytes < 1024 {
        format!("{} B", bytes)
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    }
}

/// Truncate a long error for single-line display, on a char boundary.
///
/// Naive byte slicing panics on multibyte input; the tests pin that.
pub(crate) fn truncate_error(error: &str) -> String {
    if error.chars().count() > 40 {
        let end = error
            .char_indices()
            .nth(37)
            .map(|(i, _)| i)
            .unwrap_or(error.len());
        format!("{}...", &error[..end])
    } else {
        error.to_string()
    }
}

pub(super) fn pretty_xml(src: &str) -> String {
    let mut out = String::with_capacity(src.len() + src.len() / 4);
    let mut depth = 0usize;
    let mut i = 0;
    let b = src.as_bytes();
    while i < b.len() {
        if b[i] != b'<' {
            let s = i;
            while i < b.len() && b[i] != b'<' {
                i += 1;
            }
            let t = src[s..i].trim();
            if !t.is_empty() {
                if !out.is_empty() {
                    out.push('\n');
                }
                for _ in 0..depth {
                    out.push_str("  ");
                }
                out.push_str(t);
            }
            continue;
        }
        let s = i;
        i += 1;
        if i + 2 < b.len() && b[i] == b'!' && b[i + 1] == b'-' && b[i + 2] == b'-' {
            if let Some(r) = src[i..].find("-->") {
                i += r + 3;
            } else {
                i = b.len();
            }
        } else if i + 8 <= b.len() && &src[i..i + 8] == "![CDATA[" {
            if let Some(r) = src[i..].find("]]>") {
                i += r + 3;
            } else {
                i = b.len();
            }
        } else {
            let closing = i < b.len() && b[i] == b'/';
            while i < b.len() {
                match b[i] {
                    b'"' => {
                        i += 1;
                        while i < b.len() && b[i] != b'"' {
                            i += 1;
                        }
                        if i < b.len() {
                            i += 1;
                        }
                    }
                    b'\'' => {
                        i += 1;
                        while i < b.len() && b[i] != b'\'' {
                            i += 1;
                        }
                        if i < b.len() {
                            i += 1;
                        }
                    }
                    b'>' => {
                        i += 1;
                        break;
                    }
                    _ => {
                        i += 1;
                    }
                }
            }
            let tag = &src[s..i];
            let self_closing = tag.trim_end_matches('>').trim_end().ends_with('/')
                || tag.starts_with("<?")
                || (tag.starts_with("<!") && !tag.starts_with("<!--"));
            if closing {
                depth = depth.saturating_sub(1);
            }
            if !out.is_empty() {
                out.push('\n');
            }
            for _ in 0..depth {
                out.push_str("  ");
            }
            out.push_str(tag);
            if !closing && !self_closing {
                depth += 1;
            }
            continue;
        }
        if !out.is_empty() {
            out.push('\n');
        }
        for _ in 0..depth {
            out.push_str("  ");
        }
        out.push_str(&src[s..i]);
    }
    out
}
