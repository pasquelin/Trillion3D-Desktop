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
    /// The bytes the cursor looked at, for the tests of its cost.
    #[cfg(test)]
    scanned: usize,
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
            #[cfg(test)]
            scanned: 0,
        }
    }

    /// Moves to `offset` of `text`, forward or back from here: the lines between counted
    /// once, never from the start again (from the start only in another text).
    pub(crate) fn advance(&mut self, text: &str, offset: usize) -> &mut Self {
        let offset = offset.min(text.len());
        let identity = (text.as_ptr().addr(), text.len());
        if identity != self.text {
            *self = Self::new();
            self.text = identity;
        }
        #[cfg(test)]
        {
            self.scanned += offset.abs_diff(self.offset);
        }
        let bytes = text.as_bytes();
        if offset >= self.offset {
            // One pass: the count of the line breaks between, and the last of them.
            let between = bytes.get(self.offset..offset).unwrap_or_default();
            let mut breaks = 0_usize;
            for at in memchr::memchr_iter(b'\n', between) {
                breaks += 1;
                self.line_start = self.offset + at + 1;
            }
            self.line = self
                .line
                .saturating_add(u32::try_from(breaks).unwrap_or(u32::MAX));
        } else {
            let between = bytes.get(offset..self.offset).unwrap_or_default();
            let breaks = memchr::memchr_iter(b'\n', between).count();
            self.line = self
                .line
                .saturating_sub(u32::try_from(breaks).unwrap_or(u32::MAX));
            // Without a line break between, the offset lies on the line of the cursor.
            if breaks > 0 {
                // The start of the line, searched back from the offset: one line long.
                self.line_start = memchr::memrchr(b'\n', bytes.get(..offset).unwrap_or_default())
                    .map_or(0, |at| at + 1);
                #[cfg(test)]
                {
                    self.scanned += offset - self.line_start;
                }
            }
        }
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
    /// Fixed (standard): the four markers of conflict git writes in a text merge.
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
    fn a_cursor_goes_back_without_counting_from_the_start() {
        let text = "a = 1\nb = 2\n\nc = [\n  3,\n]\nd = 4\n";
        let mut cursor = LineCursor::new();
        // Every pair of offsets, forward and back: the same spot as counted from the start.
        for from in 0..=text.len() {
            for to in 0..=text.len() {
                cursor.spot(text, from, None);
                assert_eq!(
                    cursor.spot(text, to, None),
                    spot_at(text, to, None),
                    "{from} to {to}"
                );
            }
        }
        // Back by one line near the end of a long text: that line is looked at, not the text.
        let long = "x = 1\n".repeat(100_000);
        let mut cursor = LineCursor::new();
        cursor.spot(&long, long.len() - 3, None);
        let before = cursor.scanned;
        let spot = cursor.spot(&long, long.len() - 9, None);
        assert_eq!(spot, spot_at(&long, long.len() - 9, None));
        assert!(
            cursor.scanned - before < 32,
            "{} bytes",
            cursor.scanned - before
        );
    }

    #[test]
    fn markers_are_found_at_the_start_of_a_line() {
        assert_eq!(conflict_marker("a = 1\n<<<<<<< ours\n"), Some(6));
        assert_eq!(conflict_marker("a = \"<<<<<<<\"\n"), None);
    }
}
