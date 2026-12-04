//! Splits a cURL command line into arguments the way bash would.

use std::iter::Peekable;
use std::str::Chars;

use super::super::ImportError;

/// Short flags that take a value, which curl also accepts attached (`-XPOST`).
const SHORT_WITH_VALUE: [&str; 10] = ["-X", "-H", "-d", "-F", "-u", "-A", "-e", "-b", "-o", "-m"];

/// The character a bash `$'...'` escape stands for, after its backslash.
fn ansi_c_escape(chars: &mut Peekable<Chars>) -> Option<char> {
    let escaped = match chars.next()? {
        'n' => '\n',
        't' => '\t',
        'r' => '\r',
        '0' => '\0',
        'e' | 'E' => '\u{1b}',
        'x' => {
            let hex: String = (0..2)
                .filter_map(|_| chars.next_if(char::is_ascii_hexdigit))
                .collect();
            return u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32);
        }
        other => other,
    };
    Some(escaped)
}

/// Read the body of a `$'...'` string, up to its closing quote.
fn ansi_c_string(chars: &mut Peekable<Chars>, out: &mut String) -> Result<(), ImportError> {
    while let Some(ch) = chars.next() {
        match ch {
            '\'' => return Ok(()),
            '\\' => out.extend(ansi_c_escape(chars)),
            _ => out.push(ch),
        }
    }
    Err(ImportError::UnterminatedQuote("$'...'"))
}

/// `-XPOST` becomes `-X`, `POST`; other arguments pass through.
fn split_attached(args: Vec<String>) -> Vec<String> {
    let mut out = Vec::with_capacity(args.len());
    for arg in args {
        let flag = arg
            .get(..2)
            .filter(|f| arg.len() > 2 && SHORT_WITH_VALUE.contains(f));
        match flag {
            Some(flag) => {
                out.push(flag.to_string());
                out.push(arg[2..].to_string());
            }
            None => out.push(arg),
        }
    }
    out
}

/// Parse cURL command into arguments, handling quotes
pub(super) fn parse_curl_args(input: &str) -> Result<Vec<String>, ImportError> {
    let mut args = Vec::new();
    let mut current = String::new();
    let mut in_single_quote = false;
    let mut in_double_quote = false;

    // Skip "curl" prefix
    let input = input.trim_start_matches("curl").trim_start();
    let mut chars = input.chars().peekable();

    while let Some(ch) = chars.next() {
        match ch {
            '\\' if !in_single_quote => {
                if let Some(next) = chars.next().filter(|c| *c != '\n') {
                    current.push(next);
                }
            }
            '$' if !in_single_quote && !in_double_quote && chars.peek() == Some(&'\'') => {
                chars.next();
                ansi_c_string(&mut chars, &mut current)?;
            }
            '\'' if !in_double_quote => {
                in_single_quote = !in_single_quote;
            }
            '"' if !in_single_quote => {
                in_double_quote = !in_double_quote;
            }
            ' ' | '\t' | '\n' if !in_single_quote && !in_double_quote => {
                if !current.is_empty() {
                    args.push(std::mem::take(&mut current));
                }
            }
            _ => {
                current.push(ch);
            }
        }
    }

    if !current.is_empty() {
        args.push(current);
    }

    if in_single_quote {
        return Err(ImportError::UnterminatedQuote("single"));
    }
    if in_double_quote {
        return Err(ImportError::UnterminatedQuote("double"));
    }

    Ok(split_attached(args))
}
