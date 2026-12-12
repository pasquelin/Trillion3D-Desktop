//! The clipboard of the system (its general pasteboard), given once at the opening to every field
//! of text of the controls ([`t3dd_controls::widgets::use_system_clipboard`]): a text copied in
//! the editor is pasted in another application, and the other way round. It is read and written
//! only when a key asks it (Command-C, Command-X, Command-V in a field edited), never while an
//! image is drawn; a paste reads no more of it than the field can take
//! ([`t3dd_controls::widgets::kept_units`]).
//!
//! The tests never touch the system's clipboard (the maintainer's, on the machine they run on):
//! they read and write a pasteboard of their own, and never give the system's to the fields.

use objc2_app_kit::NSPasteboard;
use objc2_foundation::{NSRange, NSString};
use t3dd_controls::widgets::{SystemClipboard, kept_units, use_system_clipboard};

/// Fixed (format): the type of a plain text on the system's clipboard, its uniform type
/// identifier (the one the system's constant for a string names).
const PLAIN_TEXT: &str = "public.utf8-plain-text";

/// Gives the clipboard of the system to every field of text: at the opening, once, off the images.
/// Whether it was taken (a second time it is not).
pub(crate) fn give() -> bool {
    use_system_clipboard(SystemClipboard {
        put: |text| put_on(&NSPasteboard::generalPasteboard(), text),
        text: |most, past_blanks| text_of(&NSPasteboard::generalPasteboard(), most, past_blanks),
    })
}

/// Puts `text` on the clipboard of the system as a plain text: the technical name of a setting
/// its command copies (`editor.setting.export_name`), at a gesture, never while an image is drawn.
pub(crate) fn put(text: &str) {
    put_on(&NSPasteboard::generalPasteboard(), text);
}

/// Puts `text` on `board` as a plain text, in place of what it held.
fn put_on(board: &NSPasteboard, text: &str) {
    board.clearContents();
    let kind = NSString::from_str(PLAIN_TEXT);
    board.setString_forType(&NSString::from_str(text), &kind);
}

/// The plain text `board` holds, read as [`read`] reads it; none when it holds no text (an image,
/// a file, nothing).
fn text_of(board: &NSPasteboard, most: usize, past_blanks: bool) -> Option<String> {
    let kind = NSString::from_str(PLAIN_TEXT);
    let whole = board.stringForType(&kind)?;
    read(&whole, most, past_blanks)
}

/// The text `whole` holds, at most `most` units of UTF-16 of it, never cut inside a character;
/// with `past_blanks`, the spaces and the breaks at its start left out before it is bounded; none
/// when nothing is left. Only what is kept is copied out of the system's string: neither the
/// blanks left out nor the part past the bound.
fn read(whole: &NSString, most: usize, past_blanks: bool) -> Option<String> {
    let length = whole.length();
    let (lead, end) = kept_units(length, (most, past_blanks), &|at| {
        whole.characterAtIndex(at)
    });
    if end <= lead {
        return None;
    }
    let text = if (lead, end) == (0, length) {
        whole.to_string()
    } else {
        whole
            .substringWithRange(NSRange::new(lead, end - lead))
            .to_string()
    };
    (!text.is_empty()).then_some(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Fixed (format): the name of the one pasteboard of the tests, the system's general one never
    /// touched. One name, reused by every run: a pasteboard named stays with the system's service
    /// until the session ends, and the call that would let it go is not given by the bindings
    /// without an unsafe call; so the runs share it, emptied after each, rather than leave one
    /// behind per run.
    const TEST_BOARD: &str = "org.trillion3d.desktop.tests.clipboard";

    /// Fixed (format): the name of the file, in the system's temporary folder, whose lock keeps
    /// two runs of the test at once from writing the shared pasteboard together. The file stays
    /// there, empty, one for every run, on purpose: a run that removed it at its end would let the
    /// next run lock a file of its own while a third still waits on the one removed, and the two
    /// would write the pasteboard together again.
    const TEST_BOARD_LOCK: &str = "org.trillion3d.desktop.tests.clipboard.lock";

    /// Empties the pasteboard of a test when the test ends, fallen or not: nothing it wrote stays
    /// on the machine's pasteboards.
    struct Emptied<'a>(&'a NSPasteboard);

    impl Drop for Emptied<'_> {
        fn drop(&mut self) {
            self.0.clearContents();
        }
    }

    /// A text read from the system's string is bounded, never cut inside a character, its blanks
    /// at the start left out when asked, and an empty one is none.
    #[test]
    fn a_text_of_the_system_is_read_bounded_never_cut_inside_a_character() {
        let tree = NSString::from_str("forêt 🌲 haute");
        assert_eq!(read(&tree, 100, false).as_deref(), Some("forêt 🌲 haute"));
        assert_eq!(read(&tree, 3, false).as_deref(), Some("for"));
        // The tree is two units: cut after its first, it is left out whole.
        assert_eq!(read(&tree, 7, false).as_deref(), Some("forêt "));
        assert_eq!(read(&tree, 8, false).as_deref(), Some("forêt 🌲"));
        let blanks = NSString::from_str("      \n2.5 et plus");
        assert_eq!(read(&blanks, 4, true).as_deref(), Some("2.5 "));
        assert_eq!(read(&blanks, 4, false).as_deref(), Some("    "));
        assert_eq!(read(&NSString::from_str(" \t\r\n "), 4, true), None);
        assert_eq!(read(&NSString::from_str(""), 4, false), None);
    }

    /// A text copied is put on the pasteboard as the plain text another application reads, and a
    /// plain text another application put there is pasted: through a pasteboard of the system
    /// other than the general one.
    #[test]
    fn a_text_copied_is_read_by_another_application_and_the_other_way_round() {
        // Held until the test ends, after the pasteboard is emptied: a run at once waits here.
        let path = std::env::temp_dir().join(TEST_BOARD_LOCK);
        let lock = match std::fs::File::create(&path) {
            Ok(lock) => lock,
            Err(error) => panic!("{}: {error}", path.display()),
        };
        if let Err(error) = lock.lock() {
            panic!("{}: {error}", path.display());
        }
        let board = NSPasteboard::pasteboardWithName(&NSString::from_str(TEST_BOARD));
        let _emptied = Emptied(&board);
        let kind = NSString::from_str(PLAIN_TEXT);
        put_on(&board, "Cube 12");
        let read_there = board.stringForType(&kind).map(|text| text.to_string());
        board.clearContents();
        board.setString_forType(&NSString::from_str("  Sphère"), &kind);
        let pasted = text_of(&board, 64, true);
        board.clearContents();
        assert_eq!(read_there.as_deref(), Some("Cube 12"), "copied out");
        assert_eq!(pasted.as_deref(), Some("Sphère"), "pasted in");
        assert_eq!(
            text_of(&board, 64, false),
            None,
            "an empty pasteboard holds no text"
        );
    }
}
