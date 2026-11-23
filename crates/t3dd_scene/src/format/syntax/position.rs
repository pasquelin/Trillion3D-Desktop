//! The line and the column of an offset, computed only when something is to be said there.

use t3dd_base::StableId;

use crate::format::error::SourceSpot;

/// The spot of the byte `offset` of `text`, whose first line is `first_line`: line from
/// `first_line`, column from 1 in characters.
pub(crate) fn spot_at(
    text: &str,
    offset: usize,
    first_line: u32,
    object: Option<StableId>,
) -> SourceSpot {
    let offset = offset.min(text.len());
    let before = text.as_bytes().get(..offset).unwrap_or_default();
    let breaks = memchr::memchr_iter(b'\n', before).count();
    let line_start = memchr::memrchr(b'\n', before).map_or(0, |at| at + 1);
    let column = text
        .get(line_start..offset)
        .map_or(offset - line_start, |line| line.chars().count());
    SourceSpot {
        line: first_line.saturating_add(u32::try_from(breaks).unwrap_or(u32::MAX)),
        column: u32::try_from(column).unwrap_or(u32::MAX).saturating_add(1),
        object,
    }
}

/// Where a conflict marker of a text merge (`<<<<<<<`, `=======`, `>>>>>>>`, `|||||||`)
/// starts a line of `text`, if one does.
pub(crate) fn conflict_marker(text: &str) -> Option<usize> {
    const MARKERS: [&[u8]; 4] = [b"<<<<<<<", b"=======", b">>>>>>>", b"|||||||"];
    let bytes = text.as_bytes();
    let mut line = 0;
    while line < bytes.len() {
        let rest = bytes.get(line..).unwrap_or_default();
        if MARKERS.iter().any(|marker| rest.starts_with(marker)) {
            return Some(line);
        }
        match memchr::memchr(b'\n', rest) {
            Some(at) => line += at + 1,
            None => break,
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spots_count_lines_and_characters() {
        let text = "a = 1\nnamé = 2\n";
        assert_eq!(spot_at(text, 0, 1, None).line, 1);
        let spot = spot_at(text, text.find('2').unwrap_or_default(), 1, None);
        assert_eq!((spot.line, spot.column), (2, 8));
        assert_eq!(spot_at(text, 6, 10, None).line, 11);
    }

    #[test]
    fn markers_are_found_at_the_start_of_a_line() {
        assert_eq!(conflict_marker("a = 1\n<<<<<<< ours\n"), Some(6));
        assert_eq!(conflict_marker("a = \"<<<<<<<\"\n"), None);
    }
}
