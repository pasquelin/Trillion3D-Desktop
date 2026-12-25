//! The words of a program, cut where a surface of the system takes no more of them.

use unicode_segmentation::UnicodeSegmentation;

/// Fixed (format): what says that words are left out.
const LEFT_OUT: &str = "\u{2026}";

/// The start of `words` that keeps within `most`, and what follows it: [`LEFT_OUT`], whose room is counted,
/// when the end is left out, else nothing. `room` is what one sign takes, as a person sees a sign: an
/// accent goes with its letter, an emoji is whole.
pub(crate) fn cut(
    words: &str,
    most: usize,
    mut room: impl FnMut(&str) -> usize,
) -> (&str, &'static str) {
    let mark = room(LEFT_OUT);
    let (mut kept, mut used) = (0, 0usize);
    for (at, sign) in words.grapheme_indices(true) {
        if used.saturating_add(mark) <= most {
            kept = at;
        }
        used = used.saturating_add(room(sign));
        if used > most {
            return (&words[..kept], LEFT_OUT);
        }
    }
    (words, "")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A family, a flag, a letter and its accent, the end of a line: each is one sign, kept or left out
    /// whole.
    #[test]
    fn a_sign_is_never_cut_in_two() {
        let words = "a\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}\u{1F1EB}\u{1F1F7}e\u{301}\r\nb";
        let kept: Vec<_> = (0..=7).map(|most| cut(words, most, |_| 1)).collect();
        assert_eq!(
            kept,
            [
                ("", LEFT_OUT),
                ("", LEFT_OUT),
                ("a", LEFT_OUT),
                ("a\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}", LEFT_OUT),
                (&words[..words.len() - 6], LEFT_OUT),
                (&words[..words.len() - 3], LEFT_OUT),
                (words, ""),
                (words, ""),
            ]
        );
    }

    /// The mark takes its room among the rest, and only when words are left out.
    #[test]
    fn the_mark_is_within_the_most() {
        assert_eq!(cut("eight888", 8, str::len), ("eight888", ""));
        assert_eq!(cut("nine99999", 8, str::len), ("nine9", LEFT_OUT));
    }
}
