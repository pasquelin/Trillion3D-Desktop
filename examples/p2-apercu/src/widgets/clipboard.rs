//! The clipboard every field of text copies to and pastes from: the system's (its general
//! pasteboard), so that a text copied in the editor is pasted in another application and the
//! other way round. It is read and written only when a key asks it (Command-C, Command-X,
//! Command-V in a field edited), never while an image is drawn; nothing is allocated unless a
//! text is copied or pasted, and a paste reads no more of the clipboard than the field can take.
//!
//! The tests never touch the system's clipboard (the maintainer's, on the machine they run on):
//! under them it is a text kept by the thread that runs each test, read as the system's is.

/// Fixed (format): the type of a plain text on the system's clipboard, its uniform type
/// identifier (the one the system's constant for a string names).
#[cfg(not(test))]
const PLAIN_TEXT: &str = "public.utf8-plain-text";

/// Fixed (format): the first and the last unit of the first half of a pair of UTF-16, which a
/// cut must never leave alone at its end.
const LEADING_HALF: std::ops::RangeInclusive<u16> = 0xD800..=0xDBFF;

/// Puts `text` on the clipboard, in place of what it held.
#[cfg(not(test))]
pub(crate) fn put(text: &str) {
    let board = objc2_app_kit::NSPasteboard::generalPasteboard();
    board.clearContents();
    let kind = objc2_foundation::NSString::from_str(PLAIN_TEXT);
    board.setString_forType(&objc2_foundation::NSString::from_str(text), &kind);
}

/// The text the clipboard holds, at most its first `most` units of UTF-16 (each unit is at least
/// a byte of the text: a field that holds `most` bytes more needs no more), never cut inside a
/// character; none when it holds no text (an image, a file, nothing).
#[cfg(not(test))]
pub(crate) fn text(most: usize) -> Option<String> {
    let board = objc2_app_kit::NSPasteboard::generalPasteboard();
    let kind = objc2_foundation::NSString::from_str(PLAIN_TEXT);
    let whole = board.stringForType(&kind)?;
    let length = whole.length();
    let units = cut_at(most.min(length), length, |at| whole.characterAtIndex(at));
    let text = if units == length {
        whole.to_string()
    } else {
        whole.substringToIndex(units).to_string()
    };
    (!text.is_empty()).then_some(text)
}

/// Where a text of `length` units of UTF-16 is cut to keep at most `at` of them, `unit` reading
/// one: one unit less when the last one kept is the first half of a pair.
fn cut_at(at: usize, length: usize, unit: impl Fn(usize) -> u16) -> usize {
    if at < length && at > 0 && LEADING_HALF.contains(&unit(at - 1)) {
        at - 1
    } else {
        at
    }
}

#[cfg(test)]
thread_local! {
    /// The clipboard of the tests: what the thread of a test last copied.
    static HELD: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

/// Puts `text` on the clipboard of the tests.
#[cfg(test)]
pub(crate) fn put(text: &str) {
    HELD.with(|held| *held.borrow_mut() = Some(text.to_owned()));
}

/// The text the clipboard of the tests holds, read as the system's is: at most `most` units of
/// UTF-16, never cut inside a character, none when it is empty.
#[cfg(test)]
pub(crate) fn text(most: usize) -> Option<String> {
    HELD.with(|held| {
        let held = held.borrow();
        let whole = held.as_deref()?;
        let units: Vec<u16> = whole.encode_utf16().collect();
        let kept = cut_at(most.min(units.len()), units.len(), |at| units[at]);
        let text = String::from_utf16_lossy(&units[..kept]);
        (!text.is_empty()).then_some(text)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_read_is_bounded_never_cut_inside_a_character_and_an_empty_one_is_none() {
        put("forêt 🌲 haute");
        assert_eq!(text(100).as_deref(), Some("forêt 🌲 haute"));
        assert_eq!(text(3).as_deref(), Some("for"));
        // The tree is two units: cut after its first, it is left out whole.
        assert_eq!(text(7).as_deref(), Some("forêt "));
        assert_eq!(text(8).as_deref(), Some("forêt 🌲"));
        put("");
        assert_eq!(text(100), None);
    }
}
