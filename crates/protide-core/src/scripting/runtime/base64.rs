//! `btoa` and `atob` with browser semantics: both work on "binary strings",
//! one JS character per byte (code points 0 to 255).

use base64::Engine;
use base64::alphabet::STANDARD;
use base64::engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig};

/// Browsers accept input with or without padding and ignore trailing bits.
const FORGIVING: GeneralPurpose = GeneralPurpose::new(
    &STANDARD,
    GeneralPurposeConfig::new()
        .with_decode_padding_mode(DecodePaddingMode::Indifferent)
        .with_decode_allow_trailing_bits(true),
);

/// Encode a binary string, or `None` when a character is above 255.
pub(super) fn btoa(input: &str) -> Option<String> {
    let bytes = input
        .chars()
        .map(|c| u8::try_from(u32::from(c)).ok())
        .collect::<Option<Vec<u8>>>()?;
    Some(FORGIVING.encode(bytes))
}

/// Decode to a binary string, or `None` when the input is not base64.
/// ASCII whitespace is skipped, as browsers do.
pub(super) fn atob(input: &str) -> Option<String> {
    let compact: String = input.chars().filter(|c| !c.is_ascii_whitespace()).collect();
    let bytes = FORGIVING.decode(compact).ok()?;
    Some(bytes.into_iter().map(char::from).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atob_decodes_non_utf8_bytes_as_binary_string() {
        // '/w==' decodes to the single byte 0xFF, which is not valid UTF8
        // on its own. Real `atob` still returns a 1 character string whose
        // code point is 255.
        let decoded = atob("/w==").expect("should decode");
        assert_eq!(decoded.chars().count(), 1);
        assert_eq!(decoded.chars().next().unwrap() as u32, 255);
    }
}
