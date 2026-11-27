//! The build mark: a constant text that the generated module list puts in the game, so
//! that the binary says what it was built with (docs/design/core.md §3.6, §3.12). The
//! facade reads it at start and `engine.info` gives it, so the link keeps it; and
//! `project.module.check_presence` finds it in a shipped binary, read as bytes, without
//! running it.
//!
//! One line of ASCII, fields separated by `;`, each `key=value`, lists separated by `,`:
//!
//! ```text
//! t3dd.build_mark.v1;output=test;features=t3dd-test;modules=link,scene;rollback=off;
//! paired-tracks=off;replication=off;texts=present;target=aarch64-apple-darwin;os=macos;
//! arch=aarch64;allocator=mimalloc;graph=<64 hexadecimal digits>;end;
//! ```
//!
//! (written on one line). A build whose options the generated list had no variant for
//! carries `output=ungenerated` and no graph: it is refused as such.

use std::io::Read;

use memchr::memmem;
use t3dd_base::{BuiltDetail, EngineError, MessageTemplate};
use t3dd_collections::ContentHash;

use crate::codes;
use crate::error::{fail, io_failed, text};
use crate::only_in::Output;

/// The format of the mark, its first field.
pub const BUILD_MARK_FORMAT: &str = "t3dd.build_mark.v1";

/// Fixed (format): the options of the multiplayer that crates of the foundation carry
/// (docs/design/core.md §3.12), each a field of the mark: a solo game is built without any
/// of them, and its mark says so.
pub const MULTIPLAYER_OPTIONS: [&str; 3] = ["rollback", "paired-tracks", "replication"];

/// The option of a crate that puts the explanations of the commands in a build: the level
/// "texts" of the reflection, and the option of a crate that turns it on
/// (docs/design/core.md §3.2, amendment 24, point 16).
pub const DESCRIPTIONS_OPTION: &str = "descriptions";

/// The crate whose option [`DESCRIPTIONS_OPTION`] says whether the explanations of the
/// commands are in a build: the reflection, which holds them.
pub const DESCRIPTIONS_CRATE: &str = "t3dd_reflect";

/// The last field of a mark, followed by its separator.
const END_FIELD: &str = "end";

/// Separates the fields.
const FIELD_SEPARATOR: char = ';';

/// Separates the elements of a list.
const LIST_SEPARATOR: &str = ",";

/// Separates a key from its value.
const KEY_SEPARATOR: char = '=';

/// The value of `output` of a build the generated list has no variant for.
const UNGENERATED: &str = "ungenerated";

/// The values of `texts`.
const TEXTS_PRESENT: &str = "present";
const TEXTS_ABSENT: &str = "absent";

/// The values of an option.
const OPTION_ON: &str = "on";
const OPTION_OFF: &str = "off";

/// The keys of the fields.
mod key {
    pub const OUTPUT: &str = "output";
    pub const FEATURES: &str = "features";
    pub const MODULES: &str = "modules";
    pub const TEXTS: &str = "texts";
    pub const TARGET: &str = "target";
    pub const OS: &str = "os";
    pub const ARCH: &str = "arch";
    pub const ALLOCATOR: &str = "allocator";
    pub const GRAPH: &str = "graph";
}

/// What a build mark says. The default is the mark of a build the generated list has no
/// variant for, with nothing named yet.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct BuildMarkText {
    /// The output of the build; `None` when the generated list had no variant for its
    /// options.
    pub output: Option<Output>,
    /// The features of the game the build turned on, among those that change its graph, in
    /// the order of their names.
    pub features: Vec<String>,
    /// The modules linked, in the order of their names.
    pub modules: Vec<String>,
    /// Each option of the multiplayer, in the order of [`MULTIPLAYER_OPTIONS`], and whether
    /// a crate of the foundation is built with it.
    pub options: Vec<(String, bool)>,
    /// Whether the explanations of the commands are in the binary.
    pub command_texts: bool,
    /// The target built for.
    pub target: String,
    /// Its system.
    pub os: String,
    /// Its architecture.
    pub arch: String,
    /// The global allocator installed.
    pub allocator: String,
    /// The content hash of the graph Cargo resolved for these options and this target.
    pub graph: Option<ContentHash>,
}

impl BuildMarkText {
    /// The text of the mark.
    pub fn to_text(&self) -> String {
        let mut out = String::from(BUILD_MARK_FORMAT);
        let mut field = |key: &str, value: &str| {
            out.push(FIELD_SEPARATOR);
            out.push_str(key);
            out.push(KEY_SEPARATOR);
            out.push_str(value);
        };
        match self.output {
            None => field(key::OUTPUT, UNGENERATED),
            Some(output) => {
                field(key::OUTPUT, output.as_str());
                field(key::FEATURES, &self.features.join(LIST_SEPARATOR));
                field(key::MODULES, &self.modules.join(LIST_SEPARATOR));
                for (option, on) in &self.options {
                    field(option, if *on { OPTION_ON } else { OPTION_OFF });
                }
                field(
                    key::TEXTS,
                    if self.command_texts {
                        TEXTS_PRESENT
                    } else {
                        TEXTS_ABSENT
                    },
                );
            }
        }
        field(key::TARGET, &self.target);
        field(key::OS, &self.os);
        field(key::ARCH, &self.arch);
        field(key::ALLOCATOR, &self.allocator);
        if let Some(graph) = &self.graph {
            field(key::GRAPH, &graph.to_string());
        }
        out.push(FIELD_SEPARATOR);
        out.push_str(END_FIELD);
        out.push(FIELD_SEPARATOR);
        out
    }

    /// Reads a mark from its text, which ends at its last separator.
    pub fn parse(written: &str) -> Result<Self, EngineError> {
        Self::read(written).map_err(|reason| invalid(&reason))
    }

    fn read(written: &str) -> Result<Self, String> {
        let mut fields = written.split(FIELD_SEPARATOR);
        if fields.next() != Some(BUILD_MARK_FORMAT) {
            return Err(format!("it does not start with `{BUILD_MARK_FORMAT}`"));
        }
        let mut mark = BuildMarkText::default();
        let mut ungenerated = false;
        let mut ended = false;
        for field in fields.by_ref() {
            if field == END_FIELD {
                ended = true;
                break;
            }
            let (name, value) = field
                .split_once(KEY_SEPARATOR)
                .ok_or_else(|| format!("the field `{field}` has no value"))?;
            let list = || -> Vec<String> {
                value
                    .split(LIST_SEPARATOR)
                    .filter(|element| !element.is_empty())
                    .map(str::to_owned)
                    .collect()
            };
            match name {
                key::OUTPUT if value == UNGENERATED => ungenerated = true,
                key::OUTPUT => {
                    mark.output = Some(
                        Output::ALL
                            .into_iter()
                            .find(|output| output.as_str() == value)
                            .ok_or_else(|| format!("unknown output `{value}`"))?,
                    );
                }
                key::FEATURES => mark.features = list(),
                key::MODULES => mark.modules = list(),
                key::TEXTS => {
                    mark.command_texts = match value {
                        TEXTS_PRESENT => true,
                        TEXTS_ABSENT => false,
                        other => return Err(format!("unknown state of the texts `{other}`")),
                    };
                }
                key::TARGET => mark.target = value.to_owned(),
                key::OS => mark.os = value.to_owned(),
                key::ARCH => mark.arch = value.to_owned(),
                key::ALLOCATOR => mark.allocator = value.to_owned(),
                key::GRAPH => {
                    mark.graph = Some(
                        ContentHash::parse(value)
                            .map_err(|_| format!("the graph hash `{value}` is not readable"))?,
                    );
                }
                option if MULTIPLAYER_OPTIONS.contains(&option) => {
                    let on = match value {
                        OPTION_ON => true,
                        OPTION_OFF => false,
                        other => return Err(format!("unknown state `{other}` of `{option}`")),
                    };
                    mark.options.push((option.to_owned(), on));
                }
                other => return Err(format!("unknown field `{other}`")),
            }
        }
        if !ended || fields.next() != Some("") {
            return Err(format!("it does not end with `;{END_FIELD};`"));
        }
        if mark.target.is_empty() || mark.allocator.is_empty() {
            return Err(String::from("it does not name its target and allocator"));
        }
        if ungenerated {
            return Ok(mark);
        }
        if mark.output.is_none() || mark.graph.is_none() {
            return Err(String::from("it names no output or no graph"));
        }
        let mut seen: Vec<&str> = mark
            .options
            .iter()
            .map(|(option, _)| option.as_str())
            .collect();
        seen.sort_unstable();
        let mut expected = MULTIPLAYER_OPTIONS;
        expected.sort_unstable();
        if seen != expected {
            return Err(String::from(
                "it does not say the state of each option of the multiplayer",
            ));
        }
        Ok(mark)
    }

    /// Finds the one mark in the bytes of a binary.
    #[cfg(test)]
    fn find_in(bytes: &[u8]) -> Result<Self, EngineError> {
        scan_bytes(bytes).into_one()
    }

    /// Finds the one mark in the file at `path`, read by blocks of `block_bytes`
    /// (`project.presence.read_block_bytes`): a binary is never held whole in memory.
    pub(crate) fn find_in_file(
        path: &std::path::Path,
        block_bytes: usize,
    ) -> Result<Self, EngineError> {
        let mut file =
            std::fs::File::open(path).map_err(|error| io_failed("read", path, &error))?;
        scan(&mut file, block_bytes)
            .map_err(|error| io_failed("read", path, &error))?
            .into_one()
    }

    /// Every readable mark in `bytes`, each once, in the order they come: the marks of each
    /// variant of a generated list, in its text.
    pub fn find_all(bytes: &[u8]) -> Vec<Self> {
        scan_bytes(bytes).marks
    }
}

static UNWRITABLE_TEMPLATE: MessageTemplate = MessageTemplate::checked(
    "the value \"{value}\" cannot be written in the build mark: a value is ASCII letters, digits, '_', '.', '+' and '-'",
    &["value"],
    Some("rename it"),
    None,
);

static UNWRITABLE_TARGET_TEMPLATE: MessageTemplate = MessageTemplate::checked(
    "the target says \"{value}\", which cannot be written in the build mark: a value is ASCII letters, digits, '_', '.', '+' and '-'",
    &["value"],
    Some("correct the file of target specification, or its name"),
    None,
);

/// Who gives a value of a build mark, and so who can change it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MarkValueSource {
    /// The project: its features, its modules, its choices; it renames them.
    Project,
    /// The target, as the compiler describes it: its name, system and architecture; its
    /// file of specification is corrected.
    Target,
}

/// Checks that each of `values`, given by `source`, can be written in a build mark, so that
/// none ends a field or a list; the first that cannot is refused, with the way to change it.
pub(crate) fn check_mark_values<'v>(
    source: MarkValueSource,
    values: impl IntoIterator<Item = &'v str>,
) -> Result<(), EngineError> {
    let template = match source {
        MarkValueSource::Project => &UNWRITABLE_TEMPLATE,
        MarkValueSource::Target => &UNWRITABLE_TARGET_TEMPLATE,
    };
    for value in values {
        if value.is_empty() || !value.bytes().all(is_value_byte) {
            return Err(fail(
                codes::MARK_VALUE_UNWRITABLE,
                template,
                vec![("value", text(value))],
            ));
        }
    }
    Ok(())
}

/// Fixed (format): the longest a mark may be, from its format to its end: far more than the
/// marks the generated list writes (a few hundred bytes for every module of the engine), so
/// that a run of mark characters in a binary that never ends is given up, not kept and read
/// again at each block. Consecutive blocks of a binary overlap by what a mark or its prefix
/// needs.
pub(crate) const MAX_MARK_BYTES: usize = 1 << 16;

/// Fixed (format): the least block a binary is read by, two marks: consecutive blocks
/// overlap by a mark, so a block holds a whole mark besides what the last one kept. The
/// lower bound of `project.presence.read_block_bytes`, in its 32 bits, which the assertion
/// makes exact at compile time.
pub(crate) const LEAST_READ_BLOCK_BYTES: u32 = {
    let least = MAX_MARK_BYTES * 2;
    assert!(
        least <= u32::MAX as usize,
        "two marks fit the 32 bits of the setting"
    );
    least as u32
};

/// What a scan of bytes found.
#[derive(Default)]
struct Found {
    /// The readable marks, each once.
    marks: Vec<BuildMarkText>,
    /// Why the last unreadable mark was not read.
    unreadable: Option<String>,
}

impl Found {
    /// The one mark found.
    fn into_one(mut self) -> Result<BuildMarkText, EngineError> {
        match (self.marks.len(), self.unreadable) {
            (1, _) => Ok(self.marks.remove(0)),
            (0, Some(reason)) => Err(invalid(&reason)),
            (0, None) => Err(fail(codes::MARK_ABSENT, &ABSENT_TEMPLATE, Vec::new())),
            (_, _) => {
                let marks: Vec<String> = self.marks.iter().map(BuildMarkText::to_text).collect();
                Err(fail(
                    codes::MARK_AMBIGUOUS,
                    &AMBIGUOUS_TEMPLATE,
                    vec![("marks", BuiltDetail::Texts(marks))],
                ))
            }
        }
    }
}

/// The searches a scan makes, each prepared once for all the blocks it reads.
struct MarkSearch {
    /// The text a mark starts with: its format, then a field separator.
    prefix: memmem::Finder<'static>,
    /// The text a mark ends with: its last field, between field separators.
    terminator: memmem::Finder<'static>,
}

impl MarkSearch {
    /// Prepares the two searches.
    fn new() -> Self {
        let prefix = format!("{BUILD_MARK_FORMAT}{FIELD_SEPARATOR}");
        let terminator = format!("{FIELD_SEPARATOR}{END_FIELD}{FIELD_SEPARATOR}");
        Self {
            prefix: memmem::Finder::new(prefix.as_bytes()).into_owned(),
            terminator: memmem::Finder::new(terminator.as_bytes()).into_owned(),
        }
    }
}

/// The marks of `bytes`, all of them at hand.
fn scan_bytes(bytes: &[u8]) -> Found {
    let mut found = Found::default();
    scan_window(&MarkSearch::new(), bytes, true, &mut found);
    found
}

/// Reads `reader` by blocks of `block_bytes` and finds its marks. The bytes kept from one
/// block to the next are a mark begun and not yet ended, or else the few bytes a prefix cut
/// in two needs.
fn scan(reader: &mut dyn Read, block_bytes: usize) -> std::io::Result<Found> {
    let search = MarkSearch::new();
    let mut found = Found::default();
    let block_limit = u64::try_from(block_bytes).unwrap_or(u64::MAX);
    let mut window: Vec<u8> = Vec::new();
    loop {
        // Each block is read straight after the bytes kept: no copy, no zeroing.
        let read = Read::take(&mut *reader, block_limit).read_to_end(&mut window)?;
        // A block read short is the last: the reader has nothing after it.
        let ended = read < block_bytes;
        let kept_from = scan_window(&search, &window, ended, &mut found);
        window.drain(..kept_from);
        if ended {
            return Ok(found);
        }
    }
}

/// Finds the marks of `window`, the last bytes of what was read; `ended` when nothing comes
/// after them. Gives where the bytes to keep for the next block start.
fn scan_window(search: &MarkSearch, window: &[u8], ended: bool, found: &mut Found) -> usize {
    let prefix_len = search.prefix.needle().len();
    let terminator_len = search.terminator.needle().len();
    let mut from = 0;
    while let Some(at) = search.prefix.find(&window[from..]) {
        let start = from + at;
        let run = &window[start..];
        let within = run.len().min(MAX_MARK_BYTES);
        let length = run[..within]
            .iter()
            .position(|byte| !is_mark_byte(*byte))
            .unwrap_or(within);
        // A run of mark bytes may go on past the end of the mark, into the next constant:
        // the mark stops at its first `;end;`.
        match search.terminator.find(&run[..length]) {
            Some(end) => {
                match core::str::from_utf8(&run[..end + terminator_len])
                    .map_err(|_| String::from("it is not ASCII"))
                    .and_then(BuildMarkText::read)
                {
                    Ok(mark) => {
                        if !found.marks.contains(&mark) {
                            found.marks.push(mark);
                        }
                    }
                    Err(reason) => found.unreadable = Some(reason),
                }
            }
            // The run goes on past this window: it is read again with the next block.
            None if length == run.len() && !ended => return start,
            // A run as long as a mark may be, without its end: given up.
            None if length == MAX_MARK_BYTES => {
                found.unreadable = Some(format!(
                    "it is too long: no end within {MAX_MARK_BYTES} bytes"
                ));
            }
            None => {}
        }
        from = start + prefix_len;
    }
    if ended {
        window.len()
    } else {
        window.len().saturating_sub(prefix_len - 1).max(from)
    }
}

/// Whether `byte` may be in a mark.
fn is_mark_byte(byte: u8) -> bool {
    is_value_byte(byte) || b",;=".contains(&byte)
}

/// Whether `byte` may be in a value of a mark.
fn is_value_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || b"_.+-".contains(&byte)
}

static INVALID_TEMPLATE: MessageTemplate = MessageTemplate::checked(
    "the build mark cannot be read: {reason}",
    &["reason"],
    Some("generate the module list again, then build again"),
    Some("project.module.generate"),
);

static ABSENT_TEMPLATE: MessageTemplate = MessageTemplate::checked(
    "no build mark in the binary: it was not built with a generated module list",
    &[],
    Some("generate the module list, then build again"),
    Some("project.module.generate"),
);

static AMBIGUOUS_TEMPLATE: MessageTemplate = MessageTemplate::checked(
    "several build marks in one binary: {marks}",
    &["marks"],
    None,
    None,
);

/// A mark that does not follow its format.
fn invalid(reason: &str) -> EngineError {
    fail(
        codes::MARK_INVALID,
        &INVALID_TEMPLATE,
        vec![("reason", text(reason))],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> BuildMarkText {
        BuildMarkText {
            output: Some(Output::Test),
            features: vec![String::from("t3dd-test")],
            modules: vec![String::from("link"), String::from("scene")],
            options: MULTIPLAYER_OPTIONS
                .iter()
                .map(|option| ((*option).to_owned(), *option == "rollback"))
                .collect(),
            command_texts: true,
            target: String::from("aarch64-apple-darwin"),
            os: String::from("macos"),
            arch: String::from("aarch64"),
            allocator: String::from("mimalloc"),
            graph: Some(ContentHash::of(b"graph")),
        }
    }

    #[test]
    fn mark_text_roundtrip() -> Result<(), EngineError> {
        let mark = sample();
        let written = mark.to_text();
        assert!(written.starts_with("t3dd.build_mark.v1;output=test;features=t3dd-test;modules=link,scene;rollback=on;paired-tracks=off;replication=off;texts=present;target=aarch64-apple-darwin;"));
        assert!(written.ends_with(";end;"));
        assert_eq!(BuildMarkText::parse(&written)?, mark);
        let ungenerated = BuildMarkText {
            output: None,
            features: Vec::new(),
            modules: Vec::new(),
            options: Vec::new(),
            command_texts: false,
            graph: None,
            ..mark
        };
        assert_eq!(BuildMarkText::parse(&ungenerated.to_text())?, ungenerated);
        Ok(())
    }

    #[test]
    fn mark_found_among_other_bytes() -> Result<(), EngineError> {
        let mark = sample();
        let mut binary = b"\x7fELF\0\0t3dd.build_mark.v1\0padding".to_vec();
        binary.extend_from_slice(mark.to_text().as_bytes());
        binary.extend_from_slice(b"engine.info\0\xff");
        assert_eq!(BuildMarkText::find_in(&binary)?, mark);
        // The same mark twice is one mark; two different marks are refused.
        binary.extend_from_slice(mark.to_text().as_bytes());
        assert_eq!(BuildMarkText::find_in(&binary)?, mark);
        let other = BuildMarkText {
            output: Some(Output::Production),
            command_texts: false,
            ..sample()
        };
        binary.extend_from_slice(other.to_text().as_bytes());
        assert_eq!(
            BuildMarkText::find_in(&binary).map_err(|error| error.code),
            Err(codes::MARK_AMBIGUOUS)
        );
        assert_eq!(
            BuildMarkText::find_in(b"no mark here").map_err(|error| error.code),
            Err(codes::MARK_ABSENT)
        );
        // A mark cut by the end of every block is still found.
        let mut reader = binary.as_slice();
        let small = scan(&mut reader, 7)
            .map_err(|error| io_failed("read", std::path::Path::new("bytes"), &error))?;
        assert_eq!(small.marks, [mark.clone(), other]);
        let broken = mark.to_text().replace("texts=present", "texts=maybe");
        assert_eq!(
            BuildMarkText::find_in(broken.as_bytes()).map_err(|error| error.code),
            Err(codes::MARK_INVALID)
        );
        Ok(())
    }

    #[test]
    fn values_that_would_break_the_mark_are_refused() {
        let mark = sample();
        assert!(
            check_mark_values(
                MarkValueSource::Target,
                [mark.target.as_str(), mark.os.as_str()]
            )
            .is_ok()
        );
        for broken in ["./targets/console.json", "a;b", ""] {
            let refused = check_mark_values(MarkValueSource::Project, [broken]).err();
            assert_eq!(
                refused.as_ref().map(|error| error.code),
                Some(codes::MARK_VALUE_UNWRITABLE),
                "{broken}"
            );
            // The way out is to rename it, not to generate again, which writes it again.
            assert!(refused.is_some_and(|error| {
                error.message.template().hint == Some("rename it")
                    && error.message.template().hint_command.is_none()
            }));
        }
    }

    /// A reader of bytes that notes the largest read asked of it.
    struct Noting<'b> {
        bytes: &'b [u8],
        largest: usize,
    }

    impl Read for Noting<'_> {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            self.largest = self.largest.max(buf.len());
            self.bytes.read(buf)
        }
    }

    #[test]
    fn a_binary_is_read_by_blocks_of_its_setting() -> Result<(), EngineError> {
        let mark = sample();
        let least = usize::try_from(*crate::PresenceSettings::READ_BLOCK_BYTES_RANGE.start())
            .unwrap_or(usize::MAX);
        let mut binary = vec![0_u8; least * 8];
        binary.extend_from_slice(mark.to_text().as_bytes());
        let mut largest = Vec::new();
        for block in [least, least * 4] {
            let mut reader = Noting {
                bytes: &binary,
                largest: 0,
            };
            let found = scan(&mut reader, block)
                .map_err(|error| io_failed("read", std::path::Path::new("bytes"), &error))?;
            // The same mark whatever the block; never more read at once than a block.
            assert_eq!(found.marks, std::slice::from_ref(&mark));
            assert!(reader.largest <= block, "{} past {block}", reader.largest);
            largest.push(reader.largest);
        }
        // A larger block is read by larger reads.
        assert!(largest[1] > largest[0], "{largest:?}");
        Ok(())
    }

    #[test]
    fn a_mark_without_an_end_is_given_up() -> Result<(), EngineError> {
        let mark = sample();
        // A prefix, then more mark characters than a mark may hold, then a real mark.
        let mut binary = format!("{BUILD_MARK_FORMAT};").into_bytes();
        binary.extend(std::iter::repeat_n(b'a', MAX_MARK_BYTES * 2));
        binary.push(0);
        binary.extend_from_slice(mark.to_text().as_bytes());
        let mut reader = binary.as_slice();
        let found = scan(&mut reader, MAX_MARK_BYTES / 4)
            .map_err(|error| io_failed("read", std::path::Path::new("bytes"), &error))?;
        assert_eq!(found.marks, [mark]);
        // Alone, it is said too long.
        let alone = format!("{BUILD_MARK_FORMAT};{}", "a".repeat(MAX_MARK_BYTES * 2));
        let refused = BuildMarkText::find_in(alone.as_bytes()).err();
        assert!(refused.is_some_and(
            |error| error.code == codes::MARK_INVALID && error.to_string().contains("too long")
        ));
        Ok(())
    }
}
