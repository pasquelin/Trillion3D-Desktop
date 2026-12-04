//! The clipboard every field of text copies to and pastes from: the system's (its general
//! pasteboard), so that a text copied in the editor is pasted in another application and the
//! other way round. It is read and written only when a key asks it (Command-C, Command-X,
//! Command-V), never while an image is drawn; nothing is allocated unless a text is copied or
//! pasted.
//!
//! The tests never touch the system's clipboard (the maintainer's, on the machine they run on):
//! under them it is a text kept by the thread that runs each test.

/// Fixed (format): the type of a plain text on the system's clipboard, its uniform type
/// identifier (the one the system's constant for a string names).
#[cfg(not(test))]
const PLAIN_TEXT: &str = "public.utf8-plain-text";

/// Puts `text` on the clipboard, in place of what it held.
#[cfg(not(test))]
pub(crate) fn put(text: &str) {
    let board = objc2_app_kit::NSPasteboard::generalPasteboard();
    board.clearContents();
    let kind = objc2_foundation::NSString::from_str(PLAIN_TEXT);
    board.setString_forType(&objc2_foundation::NSString::from_str(text), &kind);
}

/// The text the clipboard holds, if it holds one (an image, a file, nothing: none).
#[cfg(not(test))]
pub(crate) fn text() -> Option<String> {
    let board = objc2_app_kit::NSPasteboard::generalPasteboard();
    let kind = objc2_foundation::NSString::from_str(PLAIN_TEXT);
    board
        .stringForType(&kind)
        .map(|text| text.to_string())
        .filter(|text| !text.is_empty())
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

/// The text the clipboard of the tests holds.
#[cfg(test)]
pub(crate) fn text() -> Option<String> {
    HELD.with(|held| held.borrow().clone())
}
