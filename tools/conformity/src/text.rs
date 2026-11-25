//! Small readings of a text shared by the sections.

/// The lines of `text`, each with its number from 1, without their line ending.
pub fn numbered_lines(text: &str) -> impl Iterator<Item = (u32, &str)> {
    text.split('\n').enumerate().map(|(index, line)| {
        (
            u32::try_from(index + 1).unwrap_or(u32::MAX),
            line.strip_suffix('\r').unwrap_or(line),
        )
    })
}

/// Whether `byte` may stand in a word of an identifier: a letter, a digit or `_`.
pub fn is_word_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

/// Whether `line`, its leading blanks left aside, is a fence of a code block (```` ``` ````).
pub fn is_fence(line: &str) -> bool {
    line.trim_start().starts_with("```")
}

/// The language a fence names: what follows ```` ``` ````, blanks around left aside, when
/// nothing else follows it on the line. `None` when `line` is no fence.
pub fn fence_language(line: &str) -> Option<&str> {
    line.trim_start().strip_prefix("```").map(str::trim)
}

/// Whether `line`, its leading blanks left aside, starts a comment of `mark`, or is blank.
pub fn is_blank_or_comment(line: &str, mark: &str) -> bool {
    let line = line.trim_start();
    line.is_empty() || line.starts_with(mark)
}
