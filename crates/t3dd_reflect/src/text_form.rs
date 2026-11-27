//! The grammar of a key of text. The canonical decimals (the 64-bit integers carried as
//! texts, the coordinates of a cell) and the segment of a name come from `t3dd_base`, their
//! one place.

use t3dd_base::is_name_segment;

/// Whether `text` is a key of text: segments of `[a-z][a-z0-9_]*` joined by single dots
/// (`menu.start`). A sentence, a capital or a blank is a literal text, never a key. Its
/// length is bounded by the field (`length`), like any text.
pub const fn is_text_key(text: &str) -> bool {
    dotted_segments(text) >= 1
}

/// The grammar of a key of text: the count of segments `[a-z][a-z0-9_]*` of `text` joined by
/// single dots; zero when one segment is outside the grammar, or empty. A stable name, two
/// segments at least, is a name of the engine of `t3dd_base` (`is_dotted_name`).
pub(crate) const fn dotted_segments(text: &str) -> usize {
    let bytes = text.as_bytes();
    let mut start = 0;
    let mut at = 0;
    let mut segments = 0;
    while at <= bytes.len() {
        if at == bytes.len() || bytes[at] == b'.' {
            let (_, rest) = bytes.split_at(start);
            let (segment, _) = rest.split_at(at - start);
            let valid = match core::str::from_utf8(segment) {
                Ok(segment) => is_name_segment(segment),
                Err(_) => false,
            };
            if !valid {
                return 0;
            }
            segments += 1;
            start = at + 1;
        }
        at += 1;
    }
    segments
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
            assert_eq!(dotted_segments(literal), 0, "{literal}");
        }
        // The grammar counts the segments: a key of text needs one.
        assert_eq!(dotted_segments("menu"), 1);
        assert_eq!(dotted_segments("physics.rigid_body"), 2);
        assert_eq!(dotted_segments("a.b.c2"), 3);
    }
}
