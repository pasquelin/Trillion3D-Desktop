//! Where a text names a folder or a user, as the system reads a path: the one reading of it, for
//! the masks of the results of the benches and of the tooling (request 207 and request 213).
//!
//! A program does not write a path as the system gives it: a separator is repeated (a `\` doubled
//! between quotes), the characters an address refuses are written by their bytes (`%20`, in the
//! `file://` of Cargo), and a letter out of ASCII by its number (`\u00e9` in a JSON text, `\u{e9}` in
//! a text Rust quotes). Under Windows, either separator, either case and the short name of a folder
//! (`ANNABE~1` for `annabelle`) name the same folder too.

use std::path;

/// Whether `character` separates the folders of a path, as Windows reads it when `windows` says so.
pub fn is_separator(character: char, windows: bool) -> bool {
    character == '/' || (windows && character == '\\')
}

/// `path` without a final separator, and with no separator doubled after its first
/// character, which may start a network path.
pub fn plain_path(path: &str) -> String {
    let mut plain = String::with_capacity(path.len());
    let mut after_separator = false;
    for character in path.chars() {
        let separator = path::is_separator(character);
        if !(separator && after_separator && plain.len() > 1) {
            plain.push(character);
        }
        after_separator = separator;
    }
    while plain.len() > 1 && plain.ends_with(path::is_separator) {
        plain.pop();
    }
    plain
}

/// The length of the mention of `name`, a folder written plainly ([`plain_path`]) or the name of a
/// user, that starts `text`; `None` when none does. A separator inside it may be repeated, and a
/// character may be written by its bytes or its number; when `windows` says so, either separator, either case and
/// the short name of each folder count too.
pub fn mention_length(text: &str, name: &str, windows: bool) -> Option<usize> {
    let mut read = 0;
    let mut left = name;
    while let Some(wanted) = left.chars().next() {
        if is_separator(wanted, windows) {
            let separator = |text| matched(text, |c| is_separator(c, windows));
            // What stands before the first separator is not of the name: it alone is not repeated.
            let repeated = read > 0;
            read += separator(&text[read..])?;
            left = &left[wanted.len_utf8()..];
            // A `\` that starts the number of the letter that follows is not one more separator.
            let numbered = |text: &str| {
                left.chars().next().is_some_and(|wanted| {
                    escaped_character(text).is_some_and(|(c, _)| same(c, wanted, windows))
                })
            };
            while let Some(more) =
                separator(&text[read..]).filter(|_| repeated && !numbered(&text[read..]))
            {
                read += more;
            }
        } else {
            let end = left
                .find(|c| is_separator(c, windows))
                .unwrap_or(left.len());
            let (part, after) = left.split_at(end);
            read += part_length(&text[read..], part, windows)?;
            left = after;
        }
    }
    (read > 0).then_some(read)
}

/// The first mention of `name` in `text` from `from`, its start and its end.
pub(crate) fn next_mention(
    text: &str,
    from: usize,
    name: &str,
    windows: bool,
) -> Option<(usize, usize)> {
    text[from..].char_indices().find_map(|(at, _)| {
        let at = from + at;
        mention_length(&text[at..], name, windows).map(|length| (at, at + length))
    })
}

/// The character that ends `text` when it is written by its bytes (`%20`) or by its number
/// (`\u0022`); bytes that make none are the character of replacement.
pub(crate) fn last_escaped(text: &str) -> Option<char> {
    let first = text.len().saturating_sub(LONGEST_ESCAPE);
    (first..text.len())
        .filter_map(|at| text.get(at..))
        .find_map(|end| {
            escaped_character(end)
                .filter(|&(_, length)| length == end.len())
                .map(|(c, _)| c)
                .or_else(|| {
                    (end.len() == ESCAPED_BYTE_LENGTH && escaped_byte(end).is_some())
                        .then_some(char::REPLACEMENT_CHARACTER)
                })
        })
}

/// The length of the name `part` of one folder at the start of `text`: whole, or under Windows its
/// short name, the longest of the two.
fn part_length(text: &str, part: &str, windows: bool) -> Option<usize> {
    let whole = spelled(text, part, windows);
    let short = if windows {
        short_name_length(text, part)
    } else {
        None
    };
    whole.max(short)
}

/// The length of `part` at the start of `text`, character by character.
fn spelled(text: &str, part: &str, windows: bool) -> Option<usize> {
    part.chars().try_fold(0, |read, wanted| {
        matched(&text[read..], |c| same(c, wanted, windows)).map(|length| read + length)
    })
}

/// Whether `c` is `wanted`, in either case when `windows` says so.
fn same(c: char, wanted: char, windows: bool) -> bool {
    c == wanted || (windows && c.to_lowercase().eq(wanted.to_lowercase()))
}

/// Fixed (standard): the characters of a name its short name keeps before the `~`; those it keeps
/// when a sum of the name follows them; the digits of that sum; the characters of the extension.
const SHORT_NAME_START: usize = 6;
/// Fixed (standard): see [`SHORT_NAME_START`].
const SUMMED_NAME_START: usize = 2;
/// Fixed (standard): see [`SHORT_NAME_START`].
const SUM_DIGITS: usize = 4;
/// Fixed (standard): see [`SHORT_NAME_START`].
const SHORT_EXTENSION: usize = 3;

/// The length of a short name of `part` at the start of `text`, as Windows makes one (« 8.3 »): the
/// start of the name without its spaces nor its dots, or its first two characters and a sum of it in
/// hexadecimal, then `~`, a number, and the start of the extension. The number is the choice of the
/// disk: any is read.
fn short_name_length(text: &str, part: &str) -> Option<usize> {
    let (base, extension) = part.rsplit_once('.').unwrap_or((part, ""));
    let kept = |text: &str, most: usize| -> String {
        text.chars()
            .filter(|c| *c != ' ' && *c != '.')
            .take(most)
            .collect()
    };
    let start = |most: usize| {
        kept(base, most).chars().try_fold(0, |read, wanted| {
            // A character the short names do not take is written `_`.
            matched(&text[read..], |c| {
                same(c, wanted, true) || (c == '_' && !wanted.is_ascii_alphanumeric())
            })
            .map(|length| read + length)
        })
    };
    let digits = |from: usize, digit: fn(&char) -> bool| {
        from + text[from..].chars().take_while(digit).count()
    };
    let mark = |at: usize| text[at..].starts_with('~').then(|| at + '~'.len_utf8());
    let after_mark = start(SHORT_NAME_START).and_then(mark).or_else(|| {
        let summed = start(SUMMED_NAME_START)?;
        let end = digits(summed, char::is_ascii_hexdigit);
        (end == summed + SUM_DIGITS).then(|| mark(end))?
    })?;
    let end = digits(after_mark, char::is_ascii_digit);
    if end == after_mark || base.is_empty() {
        return None;
    }
    let extension = kept(extension, SHORT_EXTENSION);
    let with_extension = text[end..]
        .strip_prefix('.')
        .filter(|_| !extension.is_empty())
        .and_then(|after| spelled(after, &extension, true))
        .map(|length| end + '.'.len_utf8() + length);
    Some(with_extension.unwrap_or(end))
}

/// The length of the character at the start of `text` when `test` takes it, written by its bytes or
/// its number, or plainly.
fn matched(text: &str, test: impl Fn(char) -> bool) -> Option<usize> {
    escaped_character(text)
        .filter(|&(c, _)| test(c))
        .map(|(_, length)| length)
        .or_else(|| text.chars().next().filter(|&c| test(c)).map(char::len_utf8))
}

/// Fixed (standard): the length of a byte of an address written in hexadecimal, `%20` (RFC 3986).
const ESCAPED_BYTE_LENGTH: usize = "%20".len();

/// Fixed (standard): the longest character written otherwise than plainly: four bytes, or two halves
/// of a number of JSON.
const LONGEST_ESCAPE: usize = "%F0%9F%98%80".len();

/// Fixed (standard): what starts the number of a character, and the digits of one in JSON (RFC 8259).
const NUMBER_START: &str = "\\u";
/// Fixed (standard): see [`NUMBER_START`].
const NUMBER_DIGITS: usize = 4;

/// The byte written `%20` that starts `text`.
fn escaped_byte(text: &str) -> Option<u8> {
    let digits = text.get(..ESCAPED_BYTE_LENGTH)?.strip_prefix('%')?;
    digits
        .bytes()
        .all(|digit| digit.is_ascii_hexdigit())
        .then(|| u8::from_str_radix(digits, 16).ok())?
}

/// The character that starts `text`, written by its bytes or by its number, and the length read.
fn escaped_character(text: &str) -> Option<(char, usize)> {
    if text.starts_with('%') {
        character_of_bytes(text)
    } else {
        numbered_character(text)
    }
}

/// The character whose number starts `text`, `\u00e9` as JSON writes it, in two halves past sixteen
/// bits, or `\u{e9}` as Rust does, and the length read. A half alone is the character of replacement.
fn numbered_character(text: &str) -> Option<(char, usize)> {
    let digits = text.strip_prefix(NUMBER_START)?;
    if let Some((number, _)) = digits
        .strip_prefix('{')
        .and_then(|rest| rest.split_once('}'))
    {
        let c = u32::from_str_radix(number, 16)
            .ok()
            .and_then(char::from_u32)?;
        return Some((c, NUMBER_START.len() + "{}".len() + number.len()));
    }
    let half = |text: &str| {
        let digits = text.strip_prefix(NUMBER_START)?.get(..NUMBER_DIGITS)?;
        let written = digits.bytes().all(|digit| digit.is_ascii_hexdigit());
        written.then(|| u16::from_str_radix(digits, 16).ok())?
    };
    let length = NUMBER_START.len() + NUMBER_DIGITS;
    let first = half(text)?;
    let read = |halves: &[u16]| {
        char::decode_utf16(halves.iter().copied())
            .next()
            .and_then(Result::ok)
    };
    if let Some(c) = read(&[first]) {
        return Some((c, length));
    }
    let whole = text
        .get(length..)
        .and_then(half)
        .and_then(|second| read(&[first, second]));
    Some(whole.map_or((char::REPLACEMENT_CHARACTER, length), |c| {
        (c, length + length)
    }))
}

/// The character whose bytes in UTF-8 start `text`, each written `%20`, and the length read.
fn character_of_bytes(text: &str) -> Option<(char, usize)> {
    let mut bytes = Vec::new();
    while bytes.len() < char::MAX.len_utf8() {
        let length = bytes.len() * ESCAPED_BYTE_LENGTH;
        bytes.push(escaped_byte(text.get(length..)?)?);
        if let Some(c) = std::str::from_utf8(&bytes)
            .ok()
            .and_then(|read| read.chars().next())
        {
            return Some((c, length + ESCAPED_BYTE_LENGTH));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a mention of `name` at the start of `text` holds.
    fn mention<'a>(text: &'a str, name: &str, windows: bool) -> Option<&'a str> {
        mention_length(text, name, windows).map(|length| &text[..length])
    }

    /// Windows reads either separator, either case, a doubled separator and the short name as the
    /// same folder; elsewhere they are others. Faults: the case compared; the short name not read.
    #[test]
    fn a_folder_of_windows_is_named_in_every_form() {
        let home = "C:\\Kept\\Annabelle.Smith";
        for written in [
            "C:\\Kept\\Annabelle.Smith",
            "c:/kept/ANNABELLE.smith",
            "C:\\\\Kept\\\\annabelle.smith",
            "C:\\\\\\\\Kept\\\\\\\\Annabelle.Smith",
            "C:\\KEPT\\ANNABE~1.SMI",
            "c:\\kept\\annabe~12.smi",
            "C:/Kept/AN3F0C~1.SMI",
            "C:%5CKept%5cannabelle%2Esmith",
        ] {
            assert_eq!(mention(written, home, true), Some(written));
            assert_eq!(mention(&format!("{written}\\x"), home, true), Some(written));
            assert_eq!(
                mention(written, home, false).is_some(),
                written == home,
                "{written}"
            );
        }
        for other in [
            "C:\\Kept\\Annab",
            "C:\\Kept\\ANNABE~",
            "C:\\Kept\\ANNABE1",
            "D:\\Home",
        ] {
            assert_eq!(mention(other, home, true), None, "{other}");
        }
    }

    /// A name with a space, or with a letter out of ASCII, is read in the address of Cargo, on
    /// every system, and in its short name.
    #[test]
    fn a_name_is_read_where_its_bytes_are_written() {
        assert_eq!(
            mention("/kept/ann%20b%C3%A9a/x", "/kept/ann b\u{e9}a", false),
            Some("/kept/ann%20b%C3%A9a")
        );
        assert_eq!(mention("B%C3%89A", "b\u{e9}a", true), Some("B%C3%89A"));
        assert_eq!(mention("ANNB_A~1", "ann b\u{e9}a", true), Some("ANNB_A~1"));
        for broken in ["ann%2", "ann%+0b", "ann%C3b", "ann%FF%FF%FF%FF"] {
            assert_eq!(mention(broken, "ann b\u{e9}a", false), None, "{broken}");
        }
        for (text, last) in [
            ("a%20", Some(' ')),
            ("a%C3%A9", Some('\u{e9}')),
            ("a%FF", Some(char::REPLACEMENT_CHARACTER)),
            ("a\\u0022", Some('"')),
            ("a\\u{1f600}", Some('\u{1f600}')),
            ("a\\ud83d\\ude00", Some('\u{1f600}')),
            ("\u{e9}20", None),
            ("%2", None),
            ("u0022", None),
        ] {
            assert_eq!(last_escaped(text), last, "{text}");
        }
    }

    /// A letter out of ASCII is read by its number, as a JSON text or Rust writes it, after the
    /// separators of Windows too, doubled or not. Fault: the number not read, which leaves the name in
    /// a published result.
    #[test]
    fn a_name_is_read_where_its_letters_are_numbers() {
        let home = "C:\\Kept\\\u{e9}lo\u{ef}se\u{1f600}";
        for written in [
            "C:\\\\Kept\\\\\\u00e9lo\\u00EFse\\ud83d\\ude00",
            "C:\\\\\\\\Kept\\\\\\\\\\u00e9lo\\u00efse\\uD83D\\uDE00",
            "c:/kept/\\u{c9}lo\\u{ef}se\\u{1f600}",
            "C:\\u005ckept\\u002f\u{e9}lo\u{ef}se\u{1f600}",
        ] {
            assert_eq!(mention(written, home, true), Some(written));
        }
        // A folder whose name only looks like a number stays one.
        let plain = "C:\\Kept\\u00e9x";
        assert_eq!(mention(plain, plain, true), Some(plain));
        assert_eq!(mention("\\u00e", "\u{e9}", false), None);
    }

    /// The canonical form of Windows starts with two separators, doubled between quotes.
    #[test]
    fn a_canonical_folder_is_named_doubled_too() {
        let folder = "\\\\?\\C:\\Temp";
        for written in [folder.to_owned(), folder.replace('\\', "\\\\")] {
            assert_eq!(mention(&written, folder, true), Some(&*written));
        }
        // The first separator is not repeated: what stands before is not of the name.
        assert_eq!(mention("//tmp", "/tmp", false), None);
        assert_eq!(next_mention("//tmp//tmp", 0, "/tmp", false), Some((1, 5)));
        assert_eq!(mention("x", "", true), None);
    }
}
