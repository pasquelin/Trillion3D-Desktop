//! The line and the column of an offset, computed only when something is to be said there.

use t3dd_base::StableId;

use crate::format::error::SourceSpot;

/// The spot of the byte `offset` of `text`: line and column from 1, the column in
/// characters. It counts the lines from the start: for one error. A reading that says many
/// things goes forward with a `LineCursor`.
pub(crate) fn spot_at(text: &str, offset: usize, object: Option<StableId>) -> SourceSpot {
    LineCursor::new().spot(text, offset, object)
}

/// A place in a text whose line is known: the lines of the next spot are counted from it,
/// so that the spots of a reading, which go forward, cost the length of the text once.
#[derive(Clone, Copy, Debug)]
pub(crate) struct LineCursor {
    /// The text the cursor is in, by its address and length: another text starts again.
    text: (usize, usize),
    offset: usize,
    line: u32,
    line_start: usize,
}

impl Default for LineCursor {
    fn default() -> Self {
        Self::new()
    }
}

impl LineCursor {
    /// At the start of a text.
    pub(crate) const fn new() -> Self {
        Self {
            text: (0, 0),
            offset: 0,
            line: 1,
            line_start: 0,
        }
    }

    /// Moves to `offset` of `text`: forward from here, from the start when `offset` lies
    /// before, or in another text.
    pub(crate) fn advance(&mut self, text: &str, offset: usize) -> &mut Self {
        let offset = offset.min(text.len());
        let identity = (text.as_ptr().addr(), text.len());
        if identity != self.text || offset < self.offset {
            *self = Self::new();
            self.text = identity;
        }
        let between = text.as_bytes().get(self.offset..offset).unwrap_or_default();
        let breaks = memchr::memchr_iter(b'\n', between).count();
        if let Some(last) = memchr::memrchr(b'\n', between) {
            self.line_start = self.offset + last + 1;
        }
        self.line = self
            .line
            .saturating_add(u32::try_from(breaks).unwrap_or(u32::MAX));
        self.offset = offset;
        self
    }

    /// The spot of `offset` of `text`, the cursor moved there.
    pub(crate) fn spot(
        &mut self,
        text: &str,
        offset: usize,
        object: Option<StableId>,
    ) -> SourceSpot {
        self.advance(text, offset);
        let column = text
            .get(self.line_start..self.offset)
            .map_or(self.offset - self.line_start, |line| line.chars().count());
        SourceSpot {
            line: self.line,
            column: u32::try_from(column).unwrap_or(u32::MAX).saturating_add(1),
            object,
        }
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
        assert_eq!(spot_at(text, 0, None).line, 1);
        let spot = spot_at(text, text.find('2').unwrap_or_default(), None);
        assert_eq!((spot.line, spot.column), (2, 8));
        let mut cursor = LineCursor::new();
        assert_eq!(cursor.spot(text, 6, None).line, 2);
        assert_eq!(cursor.spot(text, 9, None), spot_at(text, 9, None));
        assert_eq!(cursor.spot(text, 1, None), spot_at(text, 1, None));
    }

    #[test]
    fn markers_are_found_at_the_start_of_a_line() {
        assert_eq!(conflict_marker("a = 1\n<<<<<<< ours\n"), Some(6));
        assert_eq!(conflict_marker("a = \"<<<<<<<\"\n"), None);
    }
}
