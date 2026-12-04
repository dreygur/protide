use super::*;

#[test]
fn an_error_over_40_chars_is_cut_on_a_char_boundary() {
    assert_eq!(
        types::truncate_error("connection refused"),
        "connection refused"
    );
    let forty = "a".repeat(40);
    assert_eq!(types::truncate_error(&forty), forty);
    assert!(types::truncate_error(&"a".repeat(41)).ends_with("..."));
    // 41 kanji are 123 bytes: a byte slice at 37 would split a char and panic.
    assert!(types::truncate_error(&"日".repeat(41)).ends_with("..."));
}

#[test]
fn sizes_format_in_the_largest_whole_unit() {
    assert_eq!(format_size(0), "0 B");
    assert_eq!(format_size(1023), "1023 B");
    assert_eq!(format_size(1024), "1.0 KB");
    assert_eq!(format_size(1536), "1.5 KB");
    assert_eq!(format_size(1024 * 1024 - 1), "1024.0 KB");
    assert_eq!(format_size(1024 * 1024), "1.0 MB");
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
