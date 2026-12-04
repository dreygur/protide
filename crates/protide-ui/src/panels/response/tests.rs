use super::*;

// ResponseData tests
#[test]
fn test_response_data_default() {
    let data = ResponseData::default();
    assert_eq!(data.status, 0);
    assert!(data.status_text.is_empty());
    assert!(data.headers.is_empty());
    assert!(data.body.is_empty());
    assert_eq!(data.size, 0);
}

#[test]
fn test_response_is_success_200() {
    let data = ResponseData {
        status: 200,
        ..Default::default()
    };
    assert!(data.is_success());
    assert!(!data.is_error());
}

#[test]
fn test_response_is_success_201() {
    let data = ResponseData {
        status: 201,
        ..Default::default()
    };
    assert!(data.is_success());
    assert!(!data.is_error());
}

#[test]
fn test_response_is_success_299() {
    let data = ResponseData {
        status: 299,
        ..Default::default()
    };
    assert!(data.is_success());
    assert!(!data.is_error());
}

#[test]
fn test_response_redirect_not_success() {
    let data = ResponseData {
        status: 301,
        ..Default::default()
    };
    assert!(!data.is_success());
    assert!(!data.is_error());
}

#[test]
fn test_response_is_error_400() {
    let data = ResponseData {
        status: 400,
        ..Default::default()
    };
    assert!(!data.is_success());
    assert!(data.is_error());
}

#[test]
fn test_response_is_error_404() {
    let data = ResponseData {
        status: 404,
        ..Default::default()
    };
    assert!(!data.is_success());
    assert!(data.is_error());
}

#[test]
fn test_response_is_error_500() {
    let data = ResponseData {
        status: 500,
        ..Default::default()
    };
    assert!(!data.is_success());
    assert!(data.is_error());
}

#[test]
fn test_response_is_error_503() {
    let data = ResponseData {
        status: 503,
        ..Default::default()
    };
    assert!(!data.is_success());
    assert!(data.is_error());
}

// truncate_error tests
#[test]
fn test_truncate_error_multibyte() {
    // 41 kanji × 3 bytes each = 123 bytes, 41 chars: over the 40 char threshold.
    // Old byte slicing at index 37 would land mid character and panic
    let kanji = "日".repeat(41);
    let result = types::truncate_error(&kanji); // must not panic
    assert!(result.ends_with("..."));
    // Verify result is valid UTF-8 (no split multi byte sequences)
    assert!(std::str::from_utf8(result.as_bytes()).is_ok());
}

#[test]
fn test_truncate_error_short_stays_intact() {
    let short = "connection refused";
    assert_eq!(types::truncate_error(short), "connection refused");
}

#[test]
fn test_truncate_error_exactly_40_chars() {
    let s = "a".repeat(40);
    assert_eq!(types::truncate_error(&s), s); // not truncated
}

#[test]
fn test_truncate_error_41_chars() {
    let s = "a".repeat(41);
    let result = types::truncate_error(&s);
    assert!(result.ends_with("..."));
    assert!(result.len() < 41 + 3); // shorter than original
}

// format_size tests
#[test]
fn test_format_size_bytes() {
    assert_eq!(format_size(0), "0 B");
    assert_eq!(format_size(1), "1 B");
    assert_eq!(format_size(512), "512 B");
    assert_eq!(format_size(1023), "1023 B");
}

#[test]
fn test_format_size_kilobytes() {
    assert_eq!(format_size(1024), "1.0 KB");
    assert_eq!(format_size(1536), "1.5 KB");
    assert_eq!(format_size(10240), "10.0 KB");
    assert_eq!(format_size(1024 * 1024 - 1), "1024.0 KB");
}

#[test]
fn test_format_size_megabytes() {
    assert_eq!(format_size(1024 * 1024), "1.0 MB");
    assert_eq!(format_size(1024 * 1024 * 2), "2.0 MB");
    assert_eq!(format_size(1024 * 1024 + 512 * 1024), "1.5 MB");
}

#[test]
fn a_huge_html_paragraph_is_clipped_in_the_preview() {
    let html = format!("<p>{}</p><p>end</p>", "A".repeat(3_000_000));
    let blocks = render_html_preview::extract_blocks(&html);
    assert!(blocks[0].text.len() < 20_000);
    assert!(blocks[0].text.ends_with("bytes hidden)"));
    assert_eq!(blocks[1].text, "end");
}

// FIXED: the CDATA probe sliced 8 bytes past `<` and split a multibyte char.
#[test]
fn multibyte_xml_tags_pretty_print_without_a_panic() {
    assert_eq!(
        types::pretty_xml("<日本語>x</日本語>"),
        "<日本語>\n  x\n</日本語>"
    );
}

// FIXED: the title was found in a lowercased copy whose byte offsets differ
// from the original once a char changes length when lowercased.
#[test]
fn the_preview_title_survives_chars_that_grow_when_lowercased() {
    let html = format!("{}<TITLE>Docs</TITLE>", "İ".repeat(20));
    let blocks = render_html_preview::extract_blocks(&html);
    assert_eq!(blocks[0].text, "Docs");
}

// FIXED: `&amp;` was decoded first, so `&amp;lt;` turned into `<`.
#[test]
fn an_escaped_entity_decodes_one_level_only() {
    let blocks = render_html_preview::extract_blocks("<p>&amp;lt;b&amp;gt;</p>");
    assert_eq!(blocks[0].text, "&lt;b&gt;");
}

// FIXED: attribute names matched only two casings, and SameSite and Max-Age
// were dropped.
#[test]
fn cookie_attributes_parse_in_any_case() {
    let cookie =
        ParsedCookie::parse("sid=1; PATH=/api; DOMAIN=x.test; SameSite=Lax; MAX-AGE=60; SECURE")
            .expect("a cookie");
    assert_eq!(cookie.path.as_deref(), Some("/api"));
    assert_eq!(cookie.domain.as_deref(), Some("x.test"));
    assert_eq!(cookie.same_site.as_deref(), Some("Lax"));
    assert_eq!(cookie.max_age.as_deref(), Some("60"));
    assert!(cookie.secure);
}
