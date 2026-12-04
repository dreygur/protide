//! Pairing codes and group secrets: the random values a node makes for
//! itself before any handshake.
#![cfg(feature = "pake-auth")]

use chacha20poly1305::aead::OsRng;
use rand::{Rng, RngCore};

use super::types::GroupSecret;

/// Pairing code vocabulary, kept apart from `types::ADJECTIVES` and
/// `types::NOUNS` so existing display names never change. Exactly 256
/// distinct words of 3 to 5 letters: each word carries 8 bits and a whole
/// code still fits the pairing flyout.
const CODE_WORDS: [&str; 256] = [
    "acorn", "actor", "agent", "alarm", "album", "alpha", "amber", "angel", "apple", "arena",
    "arrow", "atlas", "bacon", "badge", "baker", "basil", "beach", "berry", "bison", "blade",
    "bloom", "board", "bread", "brick", "brook", "cabin", "cable", "camel", "candy", "canoe",
    "cargo", "cedar", "chalk", "chess", "cliff", "clock", "cloud", "comet", "coral", "crane",
    "crown", "daisy", "dance", "delta", "denim", "diary", "donut", "drama", "dream", "drift",
    "drum", "dune", "eagle", "earth", "easel", "elbow", "elder", "ember", "epoch", "essay",
    "fable", "fancy", "feast", "ferry", "fiber", "field", "flame", "flute", "focus", "forge",
    "fox", "frost", "gamma", "gecko", "ghost", "giant", "glass", "globe", "glove", "gold", "goose",
    "grape", "grass", "guide", "hazel", "heart", "hedge", "heron", "hill", "honey", "horse",
    "hotel", "husky", "icon", "igloo", "index", "inlet", "iris", "iron", "ivory", "ivy", "jazz",
    "jelly", "jewel", "joker", "judge", "juice", "jumbo", "kayak", "kebab", "kiosk", "kite",
    "kiwi", "knife", "koala", "label", "lake", "lamp", "laser", "latte", "lava", "lemon", "lime",
    "linen", "lion", "llama", "lotus", "lunar", "magic", "mango", "maple", "march", "medal",
    "melon", "metal", "mint", "moose", "motor", "mouse", "music", "nacho", "navy", "nest", "night",
    "ninja", "noble", "north", "novel", "nylon", "oasis", "ocean", "olive", "omega", "onion",
    "opera", "orbit", "otter", "owl", "panda", "paper", "pasta", "peach", "pearl", "penny",
    "piano", "pilot", "pine", "pixel", "pizza", "plaza", "polar", "prism", "puppy", "quail",
    "queen", "quest", "quiet", "quill", "quilt", "quiz", "radar", "radio", "rain", "ranch",
    "raven", "rhino", "ridge", "river", "robin", "robot", "rose", "ruby", "sail", "salad", "salsa",
    "scarf", "scout", "shark", "shell", "slate", "sloth", "snail", "snow", "solar", "spark",
    "spice", "squid", "stone", "storm", "sugar", "table", "tango", "tempo", "tent", "tiger",
    "toast", "token", "topaz", "torch", "tower", "trail", "train", "tulip", "ultra", "uncle",
    "union", "unity", "urban", "vapor", "vault", "venus", "verse", "video", "villa", "viola",
    "viper", "vocal", "wafer", "wagon", "waltz", "water", "whale", "wheat", "wolf", "world",
    "wren", "xenon", "yacht", "yeti", "yoga", "yolk", "zebra", "zero", "zesty", "zinc", "zone",
];

/// Words per pairing code.
const CODE_WORD_COUNT: usize = 4;

/// The numeric suffix is drawn from `0..CODE_NUMBER_RANGE` (three digits).
const CODE_NUMBER_RANGE: u32 = 1000;

/// Separator of the words of a pairing code, as shown and as compared.
pub(super) const CODE_SEPARATOR: &str = "-";

/// Length of a group secret.
const GROUP_SECRET_LEN: usize = 32;

/// Generate the secret of a new paired group: random bytes from the OS.
pub fn generate_group_secret() -> GroupSecret {
    let mut bytes = [0u8; GROUP_SECRET_LEN];
    OsRng.fill_bytes(&mut bytes);
    GroupSecret(bytes)
}

/// Generate a pairing code that reads aloud easily, such as
/// "amber-otter-river-tiger-482" (Magic Wormhole style).
///
/// The code is both the PAKE password and the seed of the gossip topic, so
/// it must resist enumeration: four words of 8 bits plus three digits give
/// 256^4 * 1000 codes, about 2^41.97.
pub fn generate_pairing_code() -> String {
    let mut rng = OsRng;
    let mut parts: Vec<String> = (0..CODE_WORD_COUNT)
        .map(|_| CODE_WORDS[rng.gen_range(0..CODE_WORDS.len())].to_string())
        .collect();
    parts.push(format!("{:03}", rng.gen_range(0..CODE_NUMBER_RANGE)));
    parts.join(CODE_SEPARATOR)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_generated_code_is_four_known_words_and_three_digits() {
        for _ in 0..50 {
            let code = generate_pairing_code();
            let parts: Vec<&str> = code.split(CODE_SEPARATOR).collect();
            assert_eq!(parts.len(), CODE_WORD_COUNT + 1, "{code}");
            assert!(
                parts[..CODE_WORD_COUNT]
                    .iter()
                    .all(|w| CODE_WORDS.contains(w))
            );
            let number = parts[CODE_WORD_COUNT];
            assert!(number.len() == 3 && number.chars().all(|c| c.is_ascii_digit()));
        }
    }

    /// The code space must stay out of enumeration reach: at least 2^40.
    #[test]
    fn the_code_space_holds_at_least_forty_bits() {
        let unique: std::collections::HashSet<_> = CODE_WORDS.iter().collect();
        assert_eq!(unique.len(), CODE_WORDS.len(), "duplicate code word");
        assert!(
            CODE_WORDS.iter().all(|w| {
                (3..=5).contains(&w.len()) && w.chars().all(|c| c.is_ascii_lowercase())
            })
        );
        let bits = CODE_WORD_COUNT as f64 * (CODE_WORDS.len() as f64).log2()
            + f64::from(CODE_NUMBER_RANGE).log2();
        assert!(bits >= 40.0, "{bits} bits");
    }
}
