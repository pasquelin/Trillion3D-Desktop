//! The grammar of a key of text. The canonical decimals (the 64-bit integers carried as
//! texts, the coordinates of a cell) and the segment of a name come from `t3dd_base`, their
//! one place.

use t3dd_base::is_name_segment;

/// Whether `text` is a key of text: segments of `[a-z][a-z0-9_]*` joined by single dots
/// (`menu.start`). A sentence, a capital or a blank is a literal text, never a key. Its
/// length is bounded by the field (`length`), like any text.
pub fn is_text_key(text: &str) -> bool {
    text.split('.').all(is_name_segment)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_keys_follow_their_grammar() {
        for key in ["menu", "menu.start", "hud.ammo_count", "a1.b2"] {
            assert!(is_text_key(key), "{key}");
        }
        for literal in [
            "",
            "Start",
            "Press start",
            "menu..start",
            ".menu",
            "menu.",
            "1menu",
            "menu-start",
        ] {
            assert!(!is_text_key(literal), "{literal}");
        }
    }
}
