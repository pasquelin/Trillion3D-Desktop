//! The words of a person inside a text the system reads as markup.

/// What `one` is written as in an element or in an attribute, nothing for a character the format forbids;
/// None when it is written as it is.
pub(super) fn replaced(one: char) -> Option<&'static str> {
    match one {
        '&' => Some("&amp;"),
        '<' => Some("&lt;"),
        '>' => Some("&gt;"),
        '"' => Some("&quot;"),
        '\'' => Some("&apos;"),
        '\n' | '\r' | '\t' => None,
        '\u{FFFE}' | '\u{FFFF}' => Some(""),
        _ if one < ' ' => Some(""),
        _ => None,
    }
}

/// Writes `words` after `out`, as an element or an attribute carries them.
pub(super) fn push_escaped(out: &mut String, words: &str) {
    for one in words.chars() {
        match replaced(one) {
            Some(written) => out.push_str(written),
            None => out.push(one),
        }
    }
}
