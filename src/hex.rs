//! Hex identifiers, entry ids and commit SHAs alike: the check, the short form and the prefix range.

/// How many leading digits show an id or a SHA.
const SHORT_LENGTH: usize = 8;

pub fn is_hex(text: &str) -> bool {
    text.bytes().all(|byte| byte.is_ascii_hexdigit())
}

pub fn short(hex: &str) -> &str {
    &hex[..hex.len().min(SHORT_LENGTH)]
}

/// Bounds for `column >= start AND column < end`: `g` sorts after every hex digit.
pub fn prefix_range(prefix: &str) -> (String, String) {
    let start = prefix.to_ascii_lowercase();
    let end = format!("{start}g");
    (start, end)
}
