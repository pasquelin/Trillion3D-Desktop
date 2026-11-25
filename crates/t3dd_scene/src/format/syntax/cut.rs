//! The cutting of a file into blocks, by a vectorised search (`memchr::memmem`, retained by
//! rule 7 of `prep-scene-formats`: 34.6 ms instead of 283 ms for 10⁶ objects): a block
//! starts at each line `[[object]]`, with the comments and blank lines just above it. Each
//! block is a TOML document of its own, read alone, in parallel with the others; the text
//! before the first block is the header of the file.
//!
//! The writer never puts inside a text a line that starts with `[` or `#`, leading blanks
//! included (`write_text`): a cut of a file the engine wrote always falls between two objects,
//! and the comments it gives to a block are comments.

use core::ops::Range;

use memchr::memmem;

/// The line that opens the block of an object.
pub(crate) const OBJECT_LINE: &[u8] = b"[[object]]";

/// What the search looks for: the line of an object after a line break.
const OBJECT_SEARCH: &[u8] = b"\n[[object]]";

/// The line of the schema directive (`#:schema <path>`), first line of a file.
pub(crate) const SCHEMA_PREFIX: &str = "#:schema ";

/// The blocks of a file, as ranges of its bytes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Blocks {
    /// The schema directive, its line break excluded, when the file has one.
    pub schema: Option<Range<usize>>,
    /// The header: from after the directive to the first block.
    pub header: Range<usize>,
    /// The blocks of the objects, in the order of the file.
    pub objects: Vec<Range<usize>>,
}

impl Blocks {
    /// No block.
    pub fn new() -> Self {
        Self::default()
    }
}

/// Cuts `text` into its header and its blocks, into `out` (its capacity kept).
pub fn cut_blocks(text: &str, out: &mut Blocks) {
    let bytes = text.as_bytes();
    out.objects.clear();
    let (schema, header_start) = schema_line(text);
    out.schema = schema;
    // The starts first, each as an empty range; the ends once the next start is known.
    each_block_start(bytes, header_start, |start| {
        out.objects.push(start..start);
        true
    });
    let first = out.objects.first().map_or(bytes.len(), |block| block.start);
    out.header = header_start..first;
    let mut end = bytes.len();
    for block in out.objects.iter_mut().rev() {
        block.end = end;
        end = block.start;
    }
}

/// The end of the header of `text`, its schema directive included: the start of its first
/// block, or the end of the text. The search stops there: no block after it is looked for.
#[cfg(feature = "engine")]
pub(crate) fn cut_header(text: &str) -> usize {
    let (_, header_start) = schema_line(text);
    let mut end = text.len();
    each_block_start(text.as_bytes(), header_start, |start| {
        end = start;
        false
    });
    end
}

/// The start of the last block of `text` — the last object, or the header when it has none —
/// as `cut_blocks` would cut it, without keeping the others: where the tables that end a file
/// lie (written by the lot scene-L8, docs/design/scene.md amendment 18 point 9).
/// It searches from the end, so that it costs the last block, not the whole file.
#[cfg(feature = "engine")]
pub(crate) fn last_block_start(text: &str) -> usize {
    let (_, header_start) = schema_line(text);
    let bytes = text.as_bytes();
    let finder = memmem::FinderRev::new(OBJECT_SEARCH);
    finder
        .rfind_iter(bytes.get(header_start..).unwrap_or_default())
        .map(|found| header_start + found + 1)
        .find(|&line| line_ends_after_object(bytes, line))
        // No line of an object after the first: the last block starts with the header, or
        // with the object the file opens with, which `each_block_start` starts there too.
        .map_or(header_start, |line| comments_above(bytes, line, header_start))
}

/// The schema directive of `text`, its line break excluded, when it has one; and where the
/// header starts, after it.
fn schema_line(text: &str) -> (Option<Range<usize>>, usize) {
    if !text.starts_with(SCHEMA_PREFIX) {
        return (None, 0);
    }
    let bytes = text.as_bytes();
    let end = memchr::memchr(b'\n', bytes).unwrap_or(bytes.len());
    let line_end = if end > 0 && bytes.get(end - 1) == Some(&b'\r') {
        end - 1
    } else {
        end
    };
    (Some(0..line_end), (end + 1).min(bytes.len()))
}

/// Calls `each` with the start of each block of `bytes` after `header_start`, in order, while
/// it answers `true`.
fn each_block_start(bytes: &[u8], header_start: usize, mut each: impl FnMut(usize) -> bool) {
    if bytes
        .get(header_start..)
        .is_some_and(|rest| rest.starts_with(OBJECT_LINE))
        && !each(header_start)
    {
        return;
    }
    let finder = memmem::Finder::new(OBJECT_SEARCH);
    for found in finder.find_iter(bytes.get(header_start..).unwrap_or_default()) {
        let line = header_start + found + 1;
        if line_ends_after_object(bytes, line) && !each(comments_above(bytes, line, header_start)) {
            return;
        }
    }
}

/// Whether the line at `line`, which starts with `[[object]]`, has nothing else but blanks
/// and a comment: `[[object]]x` is not the line of an object.
fn line_ends_after_object(bytes: &[u8], line: usize) -> bool {
    let after = bytes.get(line + OBJECT_LINE.len()..).unwrap_or_default();
    match after.iter().find(|&&byte| byte != b' ' && byte != b'\t') {
        None => true,
        Some(&byte) => byte == b'\n' || byte == b'\r' || byte == b'#',
    }
}

/// The start of the block whose line `[[object]]` is at `line`: the comment lines and the
/// blank lines just above it belong to it. A line of a text never starts with `#` in a file
/// the engine wrote, so the lines taken are comments.
fn comments_above(bytes: &[u8], line: usize, floor: usize) -> usize {
    let mut start = line;
    while start > floor {
        // The line above `start`: from after the line break before it.
        let above_end = start - 1;
        let above_start = memchr::memrchr(b'\n', bytes.get(floor..above_end).unwrap_or_default())
            .map_or(floor, |at| floor + at + 1);
        let content = bytes.get(above_start..above_end).unwrap_or_default();
        // A blank line or a comment line belongs to the block; any other ends the search.
        match content
            .iter()
            .find(|&&byte| byte != b' ' && byte != b'\t' && byte != b'\r')
        {
            None | Some(b'#') => start = above_start,
            Some(_) => break,
        }
    }
    start
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_block_takes_the_comments_above_it() {
        let text = "#:schema s.json\nformat = \"t3dd.scene.v1\"\n\n# a crate\n[[object]]\nid = \"x\"\n\n[[object]]\nid = \"y\"\n";
        let mut blocks = Blocks::new();
        cut_blocks(text, &mut blocks);
        assert_eq!(blocks.schema, Some(0..15));
        assert_eq!(&text[blocks.header.clone()], "format = \"t3dd.scene.v1\"\n");
        assert_eq!(blocks.objects.len(), 2);
        assert!(text[blocks.objects[0].clone()].starts_with("\n# a crate\n[[object]]"));
        assert!(text[blocks.objects[1].clone()].starts_with("\n[[object]]\nid = \"y\""));
    }

    #[test]
    fn a_file_that_starts_with_an_object_has_an_empty_header() {
        let text = "[[object]]\nid = \"x\"\n";
        let mut blocks = Blocks::new();
        cut_blocks(text, &mut blocks);
        assert_eq!(blocks.header, 0..0);
        assert_eq!(blocks.objects, vec![0..text.len()]);
    }

    #[cfg(feature = "engine")]
    #[test]
    fn the_header_ends_at_its_first_block() {
        let text = "#:schema s.json\nid = \"x\"\n# a crate\n[[object]]\nid = \"a\"\n[[object]]\n";
        assert_eq!(&text[..cut_header(text)], "#:schema s.json\nid = \"x\"\n");
        assert_eq!(cut_header("id = \"x\"\n"), 9);
        assert_eq!(cut_header("[[object]]\n"), 0);
    }

    #[cfg(feature = "engine")]
    #[test]
    fn the_last_block_starts_where_the_cut_puts_it() {
        for text in [
            "#:schema s.json\nformat = \"t3dd.scene.v1\"\n\n# a crate\n[[object]]\nid = \"x\"\n\n# end\n[[object]]\nid = \"y\"\n",
            "#:schema s.json\nformat = \"t3dd.scene.v1\"\n",
            "[[object]]\nid = \"x\"\n",
            "a = 1\n[[object]]x\n[[objects]]\n",
            // The last `\n[[object]]` is no line of an object: the block before it is last.
            "a = 1\n\n# a crate\n[[object]]\nid = \"x\"\n[[object]]x\n",
            "[[object]]\nid = \"x\"\n\n# b\n[[object]]\nid = \"y\"\n[[object]]y = 1\n",
            "[[object]]\nid = \"x\"\n[[object]]x\n",
            "",
        ] {
            let mut blocks = Blocks::new();
            cut_blocks(text, &mut blocks);
            let last = blocks.objects.last().unwrap_or(&blocks.header).start;
            assert_eq!(last_block_start(text), last, "{text:?}");
        }
    }

    #[test]
    fn a_longer_header_name_is_no_cut() {
        let text = "a = 1\n[[object]]x\n[[objects]]\n";
        let mut blocks = Blocks::new();
        cut_blocks(text, &mut blocks);
        assert!(blocks.objects.is_empty());
    }
}
