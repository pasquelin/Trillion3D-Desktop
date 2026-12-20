//! The cutting of a file into blocks, by a vectorised search (`memchr::memmem`, retained by
//! rule 7 of `prep-scene-formats`): a block starts at each line that opens an object, however
//! TOML lets a person write it (`object_line`), with the comments and blank lines just above it.
//! Each block is a TOML document of its own, read alone, in parallel with the others; the text
//! before the first block is the header of the file.
//!
//! The cut follows the texts: such a line inside a text of several lines, which a person
//! can write by hand, opens no block (`Texts`). The delimiters of those texts are looked for by
//! the same vectorised search, in the same walk forward; only a line that holds one is read byte
//! by byte. A text that never ends hides nothing: the file is cut as if it were not there, so
//! that its block alone is faulty. A document in shards is cut file by file (`SceneText`): a text
//! left open in one never takes the objects of the next, and what a shard file holds before its
//! first object, or without any, is a block of its own.

use core::ops::Range;

use memchr::memmem;

/// The line that opens the block of an object, as a save writes it.
#[cfg(feature = "engine")]
pub(crate) const OBJECT_LINE_TEXT: &str = "[[object]]";

/// The name of the tables of the objects.
const OBJECT_NAME: &[u8] = b"object";

/// What the search looks for: what opens the line of an object, however it is written.
const OBJECT_SEARCH: &[u8] = b"[[";

/// What closes the line of an object.
const OBJECT_CLOSE: &[u8] = b"]]";

/// Fixed (format): the length of an escape of TOML, a backslash and the character after it,
/// before the digits that `x`, `u` and `U` take.
const ESCAPE_LENGTH: usize = 2;
/// Fixed (format): the digits after `\x`.
const BYTE_DIGITS: usize = 2;
/// Fixed (format): the digits after `\u`.
const SHORT_DIGITS: usize = 4;
/// Fixed (format): the digits after `\U`.
const LONG_DIGITS: usize = 8;

/// The line of the schema directive (`#:schema <path>`), first line of a file.
pub(crate) const SCHEMA_PREFIX: &str = "#:schema ";

/// The blocks of a file, as ranges of its bytes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Blocks {
    /// The schema directive, its line break excluded, when the file has one.
    pub schema: Option<Range<usize>>,
    /// The header: from after the directive to the first block.
    pub header: Range<usize>,
    /// The blocks of the objects, in the order of the file. In a document in shards, the text a
    /// shard file holds before its first object — all of it without one — is a block too.
    pub objects: Vec<Range<usize>>,
}

impl Blocks {
    /// No block.
    pub fn new() -> Self {
        Self::default()
    }
}

/// The text of a document, read from one file or put together from the files of its shards.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SceneText {
    /// The text: that of the one file, or the header then each shard file, in their order.
    pub text: String,
    /// Where each shard file starts in `text`, by its rank — a shard without a file starts where
    /// the next one does —; empty for a document of one file.
    pub shards: Vec<usize>,
}

impl SceneText {
    /// The shard file the byte at `offset` was read from; `None` in the header, or in a document
    /// of one file.
    pub fn shard_at(&self, offset: usize) -> Option<usize> {
        self.shards
            .partition_point(|&start| start <= offset)
            .checked_sub(1)
    }

    /// Where the text of the shard file of rank `shard` lies; empty for no such file.
    #[cfg(feature = "engine")]
    pub(crate) fn shard_range(&self, shard: usize) -> Range<usize> {
        let end = self.text.len();
        let start = self.shards.get(shard).copied().unwrap_or(end);
        let next = self.shards.get(shard + 1).copied().unwrap_or(end);
        start..next
    }
}

impl From<String> for SceneText {
    /// The text of one file.
    fn from(text: String) -> Self {
        Self {
            text,
            shards: Vec::new(),
        }
    }
}

/// Cuts `text` into its header and its blocks, into `out` (its capacity kept), each file alone: a
/// text or a comment never goes past the end of its file.
pub fn cut_scene_text(text: &SceneText, out: &mut Blocks) {
    cut_files(&text.text, &text.shards, out);
}

/// Cuts `text`, the text of one file, into its header and its blocks, into `out` (its capacity
/// kept).
pub fn cut_blocks(text: &str, out: &mut Blocks) {
    cut_files(text, &[], out);
}

/// The cut of `text`, whose shard files start at `shards`.
fn cut_files(text: &str, shards: &[usize], out: &mut Blocks) {
    let bytes = text.as_bytes();
    out.objects.clear();
    let (schema, header_start) = schema_line(bytes);
    out.schema = schema;
    // The starts first, each as an empty range; the ends once the next start is known.
    let mut files = shards;
    each_block_start((bytes, shards), header_start, |start| {
        files = starts_outside_objects(bytes, files, start, &mut out.objects);
        out.objects.push(start..start);
        true
    });
    starts_outside_objects(bytes, files, bytes.len(), &mut out.objects);
    let first = out.objects.first().map_or(bytes.len(), |block| block.start);
    let file_end = shards.first().map_or(first, |&start| start.min(first));
    out.header = header_start..file_end.max(header_start);
    // No block goes past the end of its file.
    let mut files = shards;
    let mut end = bytes.len();
    for block in out.objects.iter_mut().rev() {
        while let Some((&file, before)) = files.split_last()
            && file > block.start
        {
            end = end.min(file);
            files = before;
        }
        block.end = end;
        end = block.start;
    }
}

/// Adds to `out` the start of each shard file of `files` that begins up to `next`, the start of
/// the next object, when it holds more than blanks before it; the files that begin after.
fn starts_outside_objects<'f>(
    bytes: &[u8],
    mut files: &'f [usize],
    next: usize,
    out: &mut Vec<Range<usize>>,
) -> &'f [usize] {
    while let Some((&file, after)) = files.split_first()
        && file <= next
    {
        let end = after.first().map_or(next, |&end| end.min(next));
        if bytes
            .get(file..end)
            .is_some_and(|text| text.iter().any(|byte| !byte.is_ascii_whitespace()))
        {
            out.push(file..file);
        }
        files = after;
    }
    files
}

/// Where the first line of `text` that is neither blank nor a comment starts; `None` when it has
/// none.
#[cfg(feature = "engine")]
pub(crate) fn first_content(text: &str) -> Option<usize> {
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        if !line.trim().is_empty() && !line.trim_start().starts_with('#') {
            return Some(at);
        }
        at += line.len();
    }
    None
}

/// Whether `text`, a block, opens an object: its first line but blanks and comments is the one of
/// an object. What a shard file holds before its first object does not.
#[cfg(feature = "engine")]
pub(crate) fn opens_object(text: &str) -> bool {
    first_content(text).is_some_and(|at| {
        let bytes = text.as_bytes();
        let found = after_blanks(bytes, at);
        let opens = bytes.get(found..).unwrap_or_default();
        opens.starts_with(OBJECT_SEARCH) && object_line(bytes, at, found).is_some()
    })
}

/// The start of the line of an object of the file `bytes`, after `start`, whose `[[` is at
/// `found`; `None` when that line opens no object. TOML reads the same line indented, with blanks
/// between the brackets, or its name in quotes: only a person writes these.
///
/// The name in quotes is also the value `[["object"]]`, alone on a line of a list: a comma or the
/// end of that list then follows it, which nothing that follows the line of an object starts with.
/// Without quotes it is no value: a list left open hides no object.
fn object_line(bytes: &[u8], start: usize, found: usize) -> Option<usize> {
    let before = bytes.get(start..found)?;
    let blanks = before.iter().rev().take_while(|&&byte| is_blank(byte));
    let line = found - blanks.count();
    if line > start && bytes.get(line - 1) != Some(&b'\n') {
        return None;
    }
    let at = after_blanks(bytes, found + OBJECT_SEARCH.len());
    let rest = bytes.get(at..)?;
    let (name_end, quoted) = match rest.first()? {
        &quote @ (b'"' | b'\'') => {
            let name = rest.get(1..)?;
            let name = name.get(..memchr::memchr(quote, name)?)?;
            let written = name == OBJECT_NAME || (quote == b'"' && is_object_escaped(name));
            // Past the two quotes, one on each side of the name.
            (written.then_some(at + 1 + name.len() + 1)?, true)
        }
        _ => (
            rest.starts_with(OBJECT_NAME)
                .then_some(at + OBJECT_NAME.len())?,
            false,
        ),
    };
    let close = after_blanks(bytes, name_end);
    let after = after_blanks(bytes, close + OBJECT_CLOSE.len());
    let ends = bytes.get(close..)?.starts_with(OBJECT_CLOSE)
        && matches!(bytes.get(after), None | Some(b'\n' | b'\r' | b'#'));
    (ends && !(quoted && list_goes_on(bytes, after))).then_some(line)
}

/// Whether `name`, the inside of a basic text, is the name of the objects once its escapes are
/// read.
fn is_object_escaped(name: &[u8]) -> bool {
    let mut rest = name;
    let same = OBJECT_NAME.iter().all(|&byte| {
        let digits = match rest {
            [b'\\', b'x', ..] => Some(BYTE_DIGITS),
            [b'\\', b'u', ..] => Some(SHORT_DIGITS),
            [b'\\', b'U', ..] => Some(LONG_DIGITS),
            _ => None,
        };
        let length = digits.map_or(1, |digits| ESCAPE_LENGTH + digits);
        let Some((written, after)) = rest.split_at_checked(length) else {
            return false;
        };
        rest = after;
        if digits.is_none() {
            return written == [byte];
        }
        let code = written.get(ESCAPE_LENGTH..).map(core::str::from_utf8);
        let Some(Ok(code)) = code else { return false };
        u32::from_str_radix(code, 16) == Ok(u32::from(byte))
    });
    same && rest.is_empty()
}

/// Whether what comes after `at` in `bytes`, past the blank lines and the comments, goes on with
/// a list or ends one.
fn list_goes_on(bytes: &[u8], mut at: usize) -> bool {
    loop {
        match bytes.get(at) {
            Some(b'#') => at = line_end(bytes, at),
            Some(byte) if byte.is_ascii_whitespace() => at += 1,
            next => return matches!(next, Some(b',' | b']')),
        }
    }
}

/// Whether `byte` is a blank inside a line.
fn is_blank(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t')
}

/// The first place from `at` in `bytes` that holds no blank.
fn after_blanks(bytes: &[u8], at: usize) -> usize {
    let rest = bytes.get(at..).unwrap_or_default();
    at + rest.iter().take_while(|&&byte| is_blank(byte)).count()
}

/// The line break that ends the line of `at` in `bytes`, or their end.
fn line_end(bytes: &[u8], at: usize) -> usize {
    let rest = bytes.get(at..).unwrap_or_default();
    at + memchr::memchr(b'\n', rest).unwrap_or(rest.len())
}

/// The end of the header of the text `bytes`, its schema directive included: the start of its
/// first block, or the end of the text. The search stops there: no block after it is looked for.
#[cfg(feature = "engine")]
pub(crate) fn cut_header(bytes: &[u8]) -> usize {
    let (_, header_start) = schema_line(bytes);
    let mut end = bytes.len();
    each_block_start((bytes, &[]), header_start, |start| {
        end = start;
        false
    });
    end
}

/// The start of the last block of `text` — the last object, or the header when it has none —
/// as `cut_blocks` would cut it, without keeping the others: where the tables that end a file
/// lie (written by the lot scene-L8, docs/design/scene.md amendment 18 point 9).
/// It searches from the end, so that it costs the last block, not the whole file; only a last
/// block that holds the delimiter of a text of several lines has the file cut from its start,
/// since such a text is known only from where it opens.
#[cfg(feature = "engine")]
pub(crate) fn last_block_start(text: &str) -> usize {
    let bytes = text.as_bytes();
    let (_, header_start) = schema_line(bytes);
    let last = memmem::rfind_iter(bytes.get(header_start..).unwrap_or_default(), OBJECT_SEARCH)
        .find_map(|found| object_line(bytes, header_start, header_start + found))
        // No line of an object: the last block is the header.
        .map_or(header_start, |line| comments_above(bytes, line, header_start));
    // Without a delimiter after it, no text can hold the line found.
    if last == header_start
        || Texts::new(bytes, last)
            .delimiter(last, bytes.len())
            .is_none()
    {
        return last;
    }
    let mut last = header_start;
    each_block_start((bytes, &[]), header_start, |start| {
        last = start;
        true
    });
    last
}

/// The path of the tables that end a file.
#[cfg(feature = "engine")]
pub(crate) const FILE_END_TABLE: &str = "merge_conflict";

/// The lines of `text`, a block, that open a table that ends a file, outside its texts of several
/// lines: where the comments above each start, then the line.
#[cfg(feature = "engine")]
pub(crate) fn file_end_lines(text: &str) -> Vec<(usize, usize)> {
    let bytes = text.as_bytes();
    let mut texts = Texts::new(bytes, 0);
    let mut lines = Vec::new();
    for found in memmem::find_iter(bytes, FILE_END_TABLE) {
        let line =
            memchr::memrchr(b'\n', bytes.get(..found).unwrap_or_default()).map_or(0, |at| at + 1);
        let before = text.get(line..found).unwrap_or_default().trim_start();
        let after = bytes.get(found + FILE_END_TABLE.len()).copied();
        let opens = before.starts_with('[')
            && before
                .bytes()
                .all(|byte| matches!(byte, b'[' | b' ' | b'\t' | b'"' | b'\''))
            && after.is_some_and(|byte| matches!(byte, b']' | b' ' | b'\t' | b'"' | b'\'' | b'.'));
        if opens && !texts.hold(line) {
            lines.push((comments_above(bytes, line, texts.line_after_last()), line));
        }
    }
    lines
}

/// The end of the comments that start at `at` in `text`, right under a block that cannot be read:
/// they are its own when a blank line parts them from what follows; `at` when there are none.
#[cfg(feature = "engine")]
pub(crate) fn own_comments_end(text: &str, at: usize) -> usize {
    let mut end = at;
    for line in text.get(at..).unwrap_or_default().split_inclusive('\n') {
        if line.trim().is_empty() {
            return end;
        }
        if !line.trim_start().starts_with('#') {
            return at;
        }
        end += line.len();
    }
    at
}

/// Where the comments that end the file start in `text`, the text of its last block
/// (`comments_under_blank`); the length of `text` when a text of several lines never ends in it.
#[cfg(feature = "engine")]
pub(crate) fn comments_below(text: &str) -> usize {
    if leaves_text_open(text) {
        return text.len();
    }
    comments_under_blank(text)
}

/// Where the comments that end `text` start, under the first blank line below what it writes. A
/// comment right under a block is its own; the length of `text` when there is none.
#[cfg(feature = "engine")]
pub(crate) fn comments_under_blank(text: &str) -> usize {
    let bytes = text.as_bytes();
    let mut at = comments_above(bytes, bytes.len(), 0);
    if at == 0 || at == bytes.len() {
        return bytes.len();
    }
    let mut below = false;
    for line in text.get(at..).unwrap_or_default().split_inclusive('\n') {
        if line.trim().is_empty() {
            below = true;
        } else if below {
            return at;
        }
        at += line.len();
    }
    bytes.len()
}

/// Whether a text of several lines that `text`, the text of a block, opens never ends in it: what
/// follows it in a file would be read as this text, up to its next delimiter.
#[cfg(feature = "engine")]
pub(crate) fn leaves_text_open(text: &str) -> bool {
    let bytes = text.as_bytes();
    let mut texts = Texts::new(bytes, 0);
    // Looked for a window at a time: a delimiter the text lacks never costs it whole each time.
    let mut from = 0;
    while from < bytes.len() {
        let reach = from.saturating_add(SEARCH_AHEAD);
        let to = reach.saturating_add(BASIC_TEXT.len()).min(bytes.len());
        match texts.delimiter(from, to) {
            None => from = reach,
            Some(found) => {
                texts.plain = texts.after(found);
                from = texts.plain;
            }
        }
    }
    texts.basic_endless || texts.literal_endless
}

/// Whether the block `below`, written under the block `above`, which leaves a text open, is still
/// read apart from it: nothing in it ends that text.
#[cfg(feature = "engine")]
pub(crate) fn stays_apart(above: &str, below: &str) -> bool {
    let both = format!("{above}\n\n{below}");
    let mut blocks = Blocks::new();
    cut_blocks(&both, &mut blocks);
    let [first, _] = blocks.objects.as_slice() else {
        return false;
    };
    both.get(first.clone()).is_some_and(leaves_text_open)
}

/// The schema directive of the text `bytes`, its line break excluded, when it has one; and where
/// the header starts, after it.
fn schema_line(bytes: &[u8]) -> (Option<Range<usize>>, usize) {
    if !bytes.starts_with(SCHEMA_PREFIX.as_bytes()) {
        return (None, 0);
    }
    let end = memchr::memchr(b'\n', bytes).unwrap_or(bytes.len());
    let line_end = if end > 0 && bytes.get(end - 1) == Some(&b'\r') {
        end - 1
    } else {
        end
    };
    (Some(0..line_end), (end + 1).min(bytes.len()))
}

/// Calls `each` with the start of each block of `bytes` after `header_start`, in order, while
/// it answers `true`. The shard files of `bytes` start at `shards`: the texts are followed in
/// each alone.
fn each_block_start(
    (bytes, shards): (&[u8], &[usize]),
    header_start: usize,
    mut each: impl FnMut(usize) -> bool,
) {
    let finder = memmem::Finder::new(OBJECT_SEARCH);
    // The file being cut: its lines and its texts are looked for within it only.
    let mut starts = shards.iter().copied();
    let mut file_start = header_start;
    let mut file_end = starts.next().unwrap_or(bytes.len());
    let up_to = |end: usize| bytes.get(..end).unwrap_or(bytes);
    let mut texts = Texts::new(up_to(file_end), file_start);
    for found in finder.find_iter(bytes.get(header_start..).unwrap_or_default()) {
        let found = header_start + found;
        while found >= file_end {
            file_start = file_end;
            file_end = starts.next().unwrap_or(bytes.len());
            texts = Texts::new(up_to(file_end), file_start);
        }
        if let Some(line) = object_line(up_to(file_end), file_start, found)
            && !texts.hold(line)
            && !each(comments_above(bytes, line, texts.line_after_last()))
        {
            return;
        }
    }
}

/// Fixed (format): what opens and ends a text of several lines, basic then literal.
const BASIC_TEXT: &[u8] = b"\"\"\"";
const LITERAL_TEXT: &[u8] = b"'''";

/// Fixed (format): the quotes of its own that a text of several lines may have right before its
/// end.
const QUOTES_BEFORE_END: usize = 2;

/// Fixed (structure): how far ahead the delimiters are looked for at once: enough that small
/// blocks share a search, little enough that the header alone never costs the whole file.
const SEARCH_AHEAD: usize = 16 * 1024;

/// The texts of several lines of a file, followed forward: whether a line lies in one.
struct Texts<'b> {
    bytes: &'b [u8],
    basic: memmem::Finder<'static>,
    literal: memmem::Finder<'static>,
    /// A place outside every text and every comment: all before it is read.
    plain: usize,
    /// No delimiter starts between `plain` and here.
    clear: usize,
    /// Where the last text of several lines ended, or where the walk began.
    last_end: usize,
    /// Whether a basic text was met that never ends: none after it ends either.
    basic_endless: bool,
    /// The same of a literal text.
    literal_endless: bool,
}

impl<'b> Texts<'b> {
    /// The texts of `bytes` from `start`, the start of a line outside every text.
    fn new(bytes: &'b [u8], start: usize) -> Self {
        Self {
            bytes,
            basic: memmem::Finder::new(BASIC_TEXT),
            literal: memmem::Finder::new(LITERAL_TEXT),
            plain: start,
            clear: start,
            last_end: start,
            basic_endless: false,
            literal_endless: false,
        }
    }

    /// Whether the line that starts at `line` lies in a text. The lines are asked in order.
    fn hold(&mut self, line: usize) -> bool {
        loop {
            if self.plain > line {
                return true;
            }
            if self.clear >= line {
                return false;
            }
            let reach = line.max(self.clear.saturating_add(SEARCH_AHEAD));
            let to = reach.saturating_add(BASIC_TEXT.len()).min(self.bytes.len());
            match self.delimiter(self.clear, to) {
                // One that would start before `reach` ends before `to`.
                None => self.clear = reach,
                Some(found) if found > line => self.clear = found,
                Some(found) => {
                    self.plain = self.after(found);
                    self.clear = self.plain;
                }
            }
        }
    }

    /// The first delimiter that lies whole between `from` and `to`.
    fn delimiter(&self, from: usize, to: usize) -> Option<usize> {
        let part = self.bytes.get(from..to)?;
        let literal = self.literal.find(part);
        let before = part.get(..literal.unwrap_or(part.len())).unwrap_or(part);
        self.basic.find(before).or(literal).map(|at| from + at)
    }

    /// A place after `found`, the first delimiter after `plain`, outside every text and every
    /// comment: the line is read from its start, since the delimiter may lie in a comment or in
    /// a text of one line.
    fn after(&mut self, found: usize) -> usize {
        let before = self.bytes.get(self.plain..found).unwrap_or_default();
        // No delimiter before it: each line break there is outside every text.
        let mut at = self.plain + memchr::memrchr(b'\n', before).map_or(0, |line| line + 1);
        while at <= found {
            at = match self.bytes.get(at) {
                Some(b'#') => line_end(self.bytes, at),
                Some(&quote @ (b'"' | b'\'')) if at == found => self.text_end(at, quote),
                Some(&quote @ (b'"' | b'\'')) => self.short_text_end(at, quote),
                _ => at + 1,
            };
        }
        at
    }

    /// After the text of one line that `quote` opens at `at`, or the end of its line when it is
    /// not closed.
    fn short_text_end(&self, at: usize, quote: u8) -> usize {
        let mut next = at + 1;
        loop {
            match self.bytes.get(next) {
                None | Some(b'\n') => return next,
                Some(&byte) if byte == quote => return next + 1,
                // The character after a backslash closes nothing; a line break still ends it.
                Some(b'\\') if quote == b'"' && self.bytes.get(next + 1) != Some(&b'\n') => {
                    next += ESCAPE_LENGTH;
                }
                Some(_) => next += 1,
            }
        }
    }

    /// After the text of several lines that `quote` opens at `at`; after its delimiter alone
    /// when it never ends.
    fn text_end(&mut self, at: usize, quote: u8) -> usize {
        let basic = quote == b'"';
        let start = at + BASIC_TEXT.len();
        let (finder, endless) = if basic {
            (&self.basic, &mut self.basic_endless)
        } else {
            (&self.literal, &mut self.literal_endless)
        };
        if *endless {
            return start;
        }
        let mut from = start;
        while let Some(found) = self.bytes.get(from..).and_then(|rest| finder.find(rest)) {
            let end = from + found;
            let escapes = self
                .bytes
                .get(start..end)
                .unwrap_or_default()
                .iter()
                .rev()
                .take_while(|&&byte| byte == b'\\')
                .count();
            if basic && escapes & 1 == 1 {
                // Its first quote is one of the text.
                from = end + 1;
                continue;
            }
            let mut end = end + BASIC_TEXT.len();
            for _ in 0..QUOTES_BEFORE_END {
                end += usize::from(self.bytes.get(end) == Some(&quote));
            }
            self.last_end = end;
            return end;
        }
        *endless = true;
        start
    }

    /// The start of the first line after the last text: no line above it is a comment of a
    /// block after it.
    fn line_after_last(&self) -> usize {
        let start = self.last_end;
        if start == 0 || self.bytes.get(start - 1) == Some(&b'\n') {
            return start;
        }
        (line_end(self.bytes, start) + 1).min(self.bytes.len())
    }
}

/// The start of the block whose first line is at `line`: the comment lines and the
/// blank lines just above it belong to it, down to `floor`, under the last text of several
/// lines: the lines taken are comments.
fn comments_above(bytes: &[u8], line: usize, floor: usize) -> usize {
    let mut start = line;
    while start > floor {
        // The line above `start`: from after the line break before it. A text may end without one.
        let above_end = start - usize::from(bytes.get(start - 1) == Some(&b'\n'));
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

    #[cfg(feature = "engine")]
    #[test]
    fn a_last_line_under_a_blank_one_is_no_comment() {
        for text in ["x = [1,\n\n]", "x = [1,\n\n]\n"] {
            assert_eq!(comments_below(text), text.len(), "{text:?}");
        }
        assert_eq!(comments_below("x = 1\n\n# c"), 7);
    }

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
        assert_eq!(
            &text[..cut_header(text.as_bytes())],
            "#:schema s.json\nid = \"x\"\n"
        );
        assert_eq!(cut_header(b"id = \"x\"\n"), 9);
        assert_eq!(cut_header(b"[[object]]\n"), 0);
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
            // Texts of several lines: after, before and around the last line of an object.
            "[[object]]\nid = \"x\"\n[[object]]\na = '''\n[[object]]\n'''\n",
            "[[object]]\na = '''\n# b\n# c'''\n[[object]]\nid = \"y\"\n",
            "a = \"\"\"\n[[object]]\n\"\"\"\n",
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

    #[cfg(feature = "engine")]
    #[test]
    fn an_object_a_person_opened_is_known_however_it_is_written() {
        for line in [
            "[[object]]",
            "  [[object]] # a crate",
            "[[ object ]]",
            "\t[[\"object\"]]\r",
            "[['object'\t]]",
        ] {
            let text = format!("# a note\n\n{line}\nid = 1\n");
            assert!(opens_object(&text), "{line}");
        }
        for line in [
            "[[objects]]",
            "[[object.override]]",
            "[object]",
            "[[object]]x",
            "[[\"object]]",
            "<<<<<<< HEAD\n[[object]]",
            "# [[object]]",
        ] {
            assert!(!opens_object(line), "{line}");
        }
    }

    /// The blocks of `text`, each as its text.
    fn cut(text: &str) -> Vec<&str> {
        let mut blocks = Blocks::new();
        cut_blocks(text, &mut blocks);
        blocks
            .objects
            .into_iter()
            .map(|block| &text[block])
            .collect()
    }

    #[test]
    fn a_line_of_an_object_inside_a_text_is_no_cut() {
        // Each first block holds the line inside a text; the second is an object.
        for value in [
            "'''\n[[object]]\n'''",
            "\"\"\"\n[[object]]\n\"\"\"",
            // Escaped quotes, and quotes right before the end.
            "\"\"\"\n\\\"\"\"\n[[object]]\n\"\"\"",
            "\"\"\"\n[[object]]\n\\\\\"\"\"",
            "\"\"\"\n[[object]]\n\"\"\"\"\"",
            "'''\n[[object]]\n'''''",
            // The delimiter of the other kind inside.
            "'''\n\"\"\"\n[[object]]\n'''",
            // Two texts on one line, the second open.
            "['''a''', '''\n[[object]]\n''']",
        ] {
            let first = format!("[[object]]\na = {value}\n");
            let text = format!("{first}\n# b\n[[object]]\nid = \"y\"\n");
            assert_eq!(
                cut(&text),
                [first.as_str(), "\n# b\n[[object]]\nid = \"y\"\n"],
                "{value}"
            );
        }
    }

    #[test]
    fn a_delimiter_that_opens_no_text_hides_no_object() {
        for line in [
            "# it's '''",
            "a = \"'''\"",
            "a = '\"\"\"'",
            "a = \"\\\"'''\" # \"\"\"",
            "a = ''",
            // A text that never ends: cut as if it were not there.
            "a = '''",
            "a = \"\"\"",
        ] {
            let text = format!("[[object]]\n{line}\nb = 1\n[[object]]\nid = \"y\"\n");
            assert_eq!(cut(&text).len(), 2, "{line}");
        }
    }

    #[test]
    fn the_end_of_a_text_is_no_comment_of_the_next_block() {
        let text = "[[object]]\na = '''\nb\n# c'''\n# d\n[[object]]\n";
        assert_eq!(
            cut(text),
            ["[[object]]\na = '''\nb\n# c'''\n", "# d\n[[object]]\n"]
        );
    }

    #[test]
    fn a_text_longer_than_a_search_ahead_still_hides_its_lines() {
        let filler = "x = 1\n".repeat(SEARCH_AHEAD);
        let first = format!("[[object]]\n{filler}a = '''\n{filler}[[object]]\n'''\n");
        let text = format!("{first}[[object]]\n");
        assert_eq!(cut(&text), [first.as_str(), "[[object]]\n"]);
    }
}
