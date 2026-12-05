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

/// The text the clipboard holds, at most `most` units of UTF-16 of it (each unit is at least a
/// byte of the text: a field that holds `most` bytes more needs no more), never cut inside a
/// character; with `past_blanks`, the spaces and the breaks at its start left out before it is
/// bounded, so that they never take the room of what follows them; none when it holds no text
/// (an image, a file, nothing) or nothing past them.
#[cfg(not(test))]
pub(crate) fn text(most: usize, past_blanks: bool) -> Option<String> {
    let board = objc2_app_kit::NSPasteboard::generalPasteboard();
    let kind = objc2_foundation::NSString::from_str(PLAIN_TEXT);
    let whole = board.stringForType(&kind)?;
    let length = whole.length();
    let (lead, end) = kept(length, (most, past_blanks), |at| whole.characterAtIndex(at));
    let mut text = if end == length {
        whole.to_string()
    } else {
        whole.substringToIndex(end).to_string()
    };
    // The blanks left out are signs of one byte, as many as their units: taken off in place, the
    // text read never copied a second time.
    if !text.is_char_boundary(lead) {
        return None;
    }
    text.drain(..lead);
    (!text.is_empty()).then_some(text)
}

/// Whether the unit of UTF-16 `unit` is a blank at the start of a text: a space, a tab, a break.
fn blank(unit: u16) -> bool {
    matches!(unit, 0x20 | 0x09 | 0x0A | 0x0D)
}

/// The units of a text of `length` units of UTF-16 that are read, `unit` reading one: the blanks
/// at its start with `past_blanks` (left out), then at most `most` units, one less when the last
/// one kept is the first half of a pair. Gives where what is kept starts and where it ends.
fn kept(
    length: usize,
    (most, past_blanks): (usize, bool),
    unit: impl Fn(usize) -> u16,
) -> (usize, usize) {
    let lead = if past_blanks {
        (0..length).take_while(|at| blank(unit(*at))).count()
    } else {
        0
    };
    let end = lead.saturating_add(most).min(length);
    let end = if end < length && end > lead && LEADING_HALF.contains(&unit(end - 1)) {
        end - 1
    } else {
        end
    };
    (lead, end)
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

/// The text the clipboard of the tests holds, read as the system's is ([`kept`]).
#[cfg(test)]
pub(crate) fn text(most: usize, past_blanks: bool) -> Option<String> {
    HELD.with(|held| {
        let held = held.borrow();
        let whole = held.as_deref()?;
        let units: Vec<u16> = whole.encode_utf16().collect();
        let (lead, end) = kept(units.len(), (most, past_blanks), |at| units[at]);
        let text = String::from_utf16_lossy(&units[lead..end]);
        (!text.is_empty()).then_some(text)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_read_is_bounded_never_cut_inside_a_character_and_an_empty_one_is_none() {
        put("forêt 🌲 haute");
        assert_eq!(text(100, false).as_deref(), Some("forêt 🌲 haute"));
        assert_eq!(text(3, false).as_deref(), Some("for"));
        // The tree is two units: cut after its first, it is left out whole.
        assert_eq!(text(7, false).as_deref(), Some("forêt "));
        assert_eq!(text(8, false).as_deref(), Some("forêt 🌲"));
        put("");
        assert_eq!(text(100, false), None);
    }

    #[test]
    fn the_blanks_at_the_start_never_take_the_room_of_what_follows_them() {
        put("      \n2.5 et plus");
        assert_eq!(text(4, true).as_deref(), Some("2.5 "));
        assert_eq!(text(4, false).as_deref(), Some("    "));
        put(" \t\r\n ");
        assert_eq!(text(4, true), None, "nothing past the blanks");
    }
}
