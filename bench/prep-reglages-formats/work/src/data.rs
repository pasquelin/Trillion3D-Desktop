//! The loads of the bench (C1 to C4 of the demand), drawn from a seed, and their text in each
//! format, with what a reader must give back.
//!
//! The values are drawn from the seed setting; the bounds of the draws are fixed by the commit:
//! two measures of the same commit and the same seed read the same files. The bounds below are
//! the protocol, written once.

use crate::fields;
use crate::tally::{Position, ROOT, Scalar, Sink, Tally, extend};
use bench_runner::SplitMix64;
use std::borrow::Cow;

// --- Protocol ---------------------------------------------------------------------------
/// The format line at the head of every settings file (design `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §3.11).
pub const FORMAT_KEY: &str = "format";
pub const FORMAT_VALUE: &str = "t3dd.settings.v1";
/// Integers are drawn in [-INT_BOUND, INT_BOUND].
const INT_BOUND: i64 = 1_000_000;
/// Floats are k / FLOAT_STEP with k in [-FLOAT_STEPS, FLOAT_STEPS]: exact in binary, written
/// with a point by `{:?}`, read back to the same bits by every candidate.
const FLOAT_STEP: f64 = 1024.0;
const FLOAT_STEPS: i64 = 1 << 20;
/// Texts are 1 to TEXT_LONGEST bytes (the demand: short texts, at most 32 bytes), from a set
/// that no format has to escape.
const TEXT_LONGEST: usize = 32;
const TEXT_CHARACTERS: &[u8] =
    b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789 _-.";
/// A comment every COMMENT_EVERY entries of a table, before the entry (the demand: one every
/// ten lines).
pub const COMMENT_EVERY: usize = 10;
/// C4 only: a comment at the end of the line of the first value of each kind, and of every
/// TRAILING_COMMENT_EVERY-th entry from TRAILING_COMMENT_FIRST but the second value of a kind,
/// so that the edit of F4 meets the decor an author leaves after a value, and every kind with
/// two values or more has one without it. JSON has no comments.
///
/// A constant, not a setting: it fixes the shape of the C4 load, so that two measures of the
/// same commit and the same seed edit the same file (`docs/regles/10-tout-reglable.md`, « Ce
/// qui reste une constante » : an invariant of the load's structure).
pub const TRAILING_COMMENT_EVERY: usize = 10;
/// The first entry of C4, counted from 0, that the every-[`TRAILING_COMMENT_EVERY`] comments
/// fall on. A constant for the same reason: the fixed shape of the C4 load, the same file for
/// two measures of one commit and one seed.
const TRAILING_COMMENT_FIRST: usize = 5;
/// The words of a dotted key `domain.group.name`.
const DOMAINS: [&str; 12] = [
    "render",
    "shadow",
    "audio",
    "input",
    "physics",
    "ui",
    "network",
    "camera",
    "terrain",
    "particles",
    "lighting",
    "streaming",
];
const GROUPS: [&str; 8] = [
    "quality", "budget", "limits", "debug", "filter", "cache", "pool", "timing",
];
const NAMES: [&str; 8] = [
    fields::SIZE,
    fields::COUNT,
    "scale",
    "enabled",
    "mode",
    "bias",
    "distance",
    "rate",
];
/// The number after the group of a dotted key is drawn in [0, GROUP_NUMBERS).
const GROUP_NUMBERS: usize = 10;
/// The selectors of the profile file, and the key that names the profile a profile extends.
const SELECTORS: [&str; 5] = ["platform", "quality", "device", "network", "accessibility"];
pub const EXTENDS_KEY: &str = "extends";
/// The profile the first profile of a selector extends.
const BASE_PROFILE: &str = fields::BASE;
/// The entries of the `[select]` table of the user file (design §3.11), one profile chosen per
/// selector.
const USER_SELECTIONS: usize = 3;
// ------------------------------------------------------------------------------------------

/// SplitMix64 (the one of the benches): the generator of every draw, one stream per load.
pub struct Rng(SplitMix64);

impl Rng {
    /// A stream for `name`, from `seed`.
    pub fn new(seed: u64, name: &str) -> Rng {
        Rng(SplitMix64::new(seed ^ extend(ROOT, name)))
    }

    /// The generator of the stream itself, for what draws through it alone (the order of the
    /// rounds of [`bench_runner::timing::sample_in_rounds`]).
    pub fn into_split_mix(self) -> SplitMix64 {
        self.0
    }

    /// The next 64 bits.
    pub fn next(&mut self) -> u64 {
        self.0.next_u64()
    }

    /// A whole number in [0, n).
    pub fn below(&mut self, n: usize) -> usize {
        // n is far below 2³²: the bias of a modulo is under n / 2⁶⁴.
        (self.next() % n as u64) as usize
    }

    /// A whole number in [-bound, bound].
    fn signed(&mut self, bound: i64) -> i64 {
        (self.next() % (2 * bound as u64 + 1)) as i64 - bound
    }
}

/// A value of a load.
#[derive(Clone, Debug, PartialEq)]
pub enum Val {
    /// An integer.
    Int(i64),
    /// A float.
    Float(f64),
    /// A boolean.
    Bool(bool),
    /// A text, with nothing to escape.
    Text(String),
}

impl Val {
    /// The count of kinds of value: the only one (the kinds the edit checks are an array of
    /// this length, and [`Val::kind_index`] gives an index below it).
    pub const KINDS: usize = 4;

    /// The index of its kind, below [`Val::KINDS`], in the order the draws give them (`kinds`).
    pub fn kind_index(&self) -> usize {
        match self {
            Val::Int(_) => 0,
            Val::Float(_) => 1,
            Val::Bool(_) => 2,
            Val::Text(_) => 3,
        }
    }

    /// The value as a reader gives it.
    pub fn scalar(&self) -> Scalar<'_> {
        match self {
            Val::Int(i) => Scalar::Int(*i),
            Val::Float(f) => Scalar::Float(*f),
            Val::Bool(b) => Scalar::Bool(*b),
            Val::Text(s) => Scalar::Text(s),
        }
    }

    /// The value written in `format`.
    pub fn text(&self, format: Format) -> String {
        match (self, format) {
            (Val::Int(i), _) => i.to_string(),
            (Val::Float(f), _) => format!("{f:?}"),
            (Val::Bool(b), Format::Kdl) => format!("#{b}"),
            (Val::Bool(b), _) => b.to_string(),
            (Val::Text(s), _) => format!("\"{s}\""),
        }
    }

    /// Another value of the same kind, for an edit.
    pub fn changed(&self) -> Val {
        match self {
            Val::Int(i) => Val::Int(i.wrapping_add(1)),
            Val::Float(f) => Val::Float(f + 1.0 / FLOAT_STEP),
            Val::Bool(b) => Val::Bool(!b),
            Val::Text(s) => Val::Text(format!("{s}x")),
        }
    }
}

/// A node of a load: a value, or a table of items.
#[derive(Clone, Debug)]
pub enum Node {
    /// A value.
    Leaf(Val),
    /// A table, its items in the order of the file.
    Branch(Vec<Item>),
}

/// One key of a table.
#[derive(Clone, Debug)]
pub struct Item {
    /// The key.
    pub key: String,
    /// A comment line before it, when the file has one.
    pub comment: Option<String>,
    /// A comment at the end of its line, after its value, when the file has one.
    pub trailing: Option<String>,
    /// What it holds.
    pub node: Node,
}

impl Item {
    fn leaf(key: impl Into<String>, value: Val) -> Item {
        Item {
            key: key.into(),
            comment: None,
            trailing: None,
            node: Node::Leaf(value),
        }
    }

    fn branch(key: impl Into<String>, items: Vec<Item>) -> Item {
        Item {
            key: key.into(),
            comment: None,
            trailing: None,
            node: Node::Branch(items),
        }
    }
}

/// What follows the value on its line in `format`: the separator `nested` writes (`comma`),
/// then the comment at the end of the line, when there is one and the format has comments.
/// Borrowed, without a new string, when there is no comment to write: most values.
pub fn after_value<'a>(format: Format, trailing: Option<&str>, comma: &'a str) -> Cow<'a, str> {
    match (format, trailing) {
        (Format::Toml, Some(c)) => Cow::Owned(format!("{comma} # {c}")),
        (Format::Kdl | Format::Ron, Some(c)) => Cow::Owned(format!("{comma} // {c}")),
        (Format::Json, _) | (_, None) => Cow::Borrowed(comma),
    }
}

/// A load: the content of one file, whatever its format.
#[derive(Clone, Debug)]
pub struct Load {
    /// Its name in the result (`flat-1000`, `profiles`, `user`, `edit`).
    pub name: String,
    /// The items of the root table.
    pub root: Vec<Item>,
}

impl Load {
    /// The values a reader must give, without positions.
    pub fn tally(&self) -> Tally {
        fn walk(items: &[Item], path: u64, tally: &mut Tally) {
            for item in items {
                let here = extend(path, &item.key);
                match &item.node {
                    Node::Leaf(v) => tally.value(here, v.scalar(), None),
                    Node::Branch(children) => walk(children, here, tally),
                }
            }
        }
        let mut tally = Tally::default();
        walk(&self.root, ROOT, &mut tally);
        tally
    }

    /// The count of values.
    pub fn values(&self) -> u64 {
        self.tally().values
    }

    /// The items of the table at `section` (a key of the root).
    pub fn section(&self, section: &str) -> Option<&[Item]> {
        self.root.iter().find_map(|i| match &i.node {
            Node::Branch(items) if i.key == section => Some(items.as_slice()),
            _ => None,
        })
    }
}

/// The formats of the bench.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    /// TOML 1.1.
    Toml,
    /// KDL 2.
    Kdl,
    /// JSON: no comments.
    Json,
    /// RON.
    Ron,
}

impl Format {
    /// Every format.
    pub const ALL: [Format; 4] = [Format::Toml, Format::Kdl, Format::Json, Format::Ron];

    /// Its name, and the extension of its files.
    pub fn name(self) -> &'static str {
        match self {
            Format::Toml => fields::TOML,
            Format::Kdl => fields::KDL,
            Format::Json => fields::JSON,
            Format::Ron => fields::RON,
        }
    }
}

/// A dotted key `domain.group.name`, unique by its index.
fn dotted_key(rng: &mut Rng, index: usize) -> String {
    format!(
        "{}.{}{}.{}_{index}",
        DOMAINS[rng.below(DOMAINS.len())],
        GROUPS[rng.below(GROUPS.len())],
        rng.below(GROUP_NUMBERS),
        NAMES[rng.below(NAMES.len())],
    )
}

fn text_value(rng: &mut Rng) -> String {
    let length = 1 + rng.below(TEXT_LONGEST);
    (0..length)
        .map(|_| char::from(TEXT_CHARACTERS[rng.below(TEXT_CHARACTERS.len())]))
        .collect()
}

/// The kinds of `count` values: a third integers, a third floats, a sixth booleans, the rest
/// texts (a sixth), shuffled.
fn kinds(rng: &mut Rng, count: usize) -> Vec<u8> {
    let (ints, floats, bools) = (count / 3, count / 3, count / 6);
    let mut kinds: Vec<u8> = std::iter::repeat_n(0, ints)
        .chain(std::iter::repeat_n(1, floats))
        .chain(std::iter::repeat_n(2, bools))
        .chain(std::iter::repeat_n(3, count - ints - floats - bools))
        .collect();
    for k in (1..kinds.len()).rev() {
        kinds.swap(k, rng.below(k + 1));
    }
    kinds
}

fn value_of_kind(rng: &mut Rng, kind: u8) -> Val {
    match kind {
        0 => Val::Int(rng.signed(INT_BOUND)),
        1 => Val::Float(rng.signed(FLOAT_STEPS) as f64 / FLOAT_STEP),
        2 => Val::Bool(rng.next() & 1 == 1),
        _ => Val::Text(text_value(rng)),
    }
}

/// `count` dotted keys and their values, a comment every [`COMMENT_EVERY`] when asked.
fn settings(rng: &mut Rng, count: usize, comments: bool) -> Vec<Item> {
    kinds(rng, count)
        .into_iter()
        .enumerate()
        .map(|(i, kind)| {
            let key = dotted_key(rng, i);
            let mut item = Item::leaf(key, value_of_kind(rng, kind));
            if comments && i % COMMENT_EVERY == 0 {
                item.comment = Some(format!("note {i}: set by hand, kept on rewrite"));
            }
            item
        })
        .collect()
}

fn format_item() -> Item {
    Item::leaf(FORMAT_KEY, Val::Text(FORMAT_VALUE.into()))
}

/// C1: a settings file of `keys` dotted keys under `[values]`, a comment every ten.
pub fn flat(seed: u64, keys: usize, name: &str) -> Load {
    let mut rng = Rng::new(seed, name);
    Load {
        name: name.into(),
        root: vec![
            format_item(),
            Item::branch(fields::VALUES, settings(&mut rng, keys, true)),
        ],
    }
}

/// C4: the C1 file of `keys` keys named `name`, the same values, with a comment at the end of
/// the line of the first value of each kind and of every [`TRAILING_COMMENT_EVERY`]-th value,
/// never on the second value of a kind: from [`EDIT_KEYS_LEAST`] keys, every kind has a value
/// with that comment and one without. The comments are added after the draws: the values are
/// those of C1 with the same seed.
pub fn edit_file(seed: u64, keys: usize, name: &str) -> Load {
    let mut load = flat(seed, keys, name);
    // The count of values of each kind seen so far.
    let mut seen = [0usize; Val::KINDS];
    for item in load.root.iter_mut() {
        let Node::Branch(values) = &mut item.node else {
            continue;
        };
        for (i, entry) in values.iter_mut().enumerate() {
            let Node::Leaf(v) = &entry.node else {
                continue;
            };
            let count = &mut seen[v.kind_index()];
            let before = *count;
            *count += 1;
            let every = i % TRAILING_COMMENT_EVERY == TRAILING_COMMENT_FIRST;
            if before == 0 || (before > 1 && every) {
                entry.trailing = Some(format!("tuned {i} by hand"));
            }
        }
    }
    load
}

/// The fewest keys of C4 with two values of each kind (a sixth are booleans, a sixth or more
/// texts: 12 / 6 = 2), so that each kind has a value with a comment at the end of its line
/// and one without, as the edit checks need. The command holds its least setting to it.
pub const EDIT_KEYS_LEAST: usize = 12;

/// C2: `profiles` profiles of `keys` keys each, in `[profiles.<selector>.<name>]` tables, each
/// with an `extends` key; the selectors take the profiles in turn.
pub fn profiles(seed: u64, profiles: usize, keys: usize) -> Load {
    let mut rng = Rng::new(seed, fields::PROFILES);
    let mut by_selector: Vec<Vec<Item>> = vec![Vec::new(); SELECTORS.len()];
    for p in 0..profiles {
        let of_selector = &mut by_selector[p % SELECTORS.len()];
        let extends = of_selector
            .last()
            .map_or_else(|| BASE_PROFILE.to_owned(), |i| i.key.clone());
        let mut items = vec![Item::leaf(EXTENDS_KEY, Val::Text(extends))];
        items.extend(settings(&mut rng, keys, true));
        of_selector.push(Item::branch(format!("p{p}"), items));
    }
    let selectors = SELECTORS
        .iter()
        .zip(by_selector)
        .filter(|(_, items)| !items.is_empty())
        .map(|(s, items)| Item::branch(*s, items))
        .collect();
    Load {
        name: fields::PROFILES.into(),
        root: vec![format_item(), Item::branch(fields::PROFILES, selectors)],
    }
}

/// C3: the user file of a game: `[meta]`, `[values]` of `keys` keys, `[select]`; written by the
/// engine, so without comments.
pub fn user(seed: u64, keys: usize) -> Load {
    let mut rng = Rng::new(seed, "user");
    let meta = vec![
        Item::leaf("game_version", Val::Text("1.4.2".into())),
        Item::leaf("format_version", Val::Int(1)),
    ];
    let select = (0..USER_SELECTIONS)
        .map(|i| Item::leaf(SELECTORS[i % SELECTORS.len()], Val::Text(format!("p{i}"))))
        .collect();
    Load {
        name: "user".into(),
        root: vec![
            format_item(),
            Item::branch("meta", meta),
            Item::branch(fields::VALUES, settings(&mut rng, keys, false)),
            Item::branch("select", select),
        ],
    }
}

/// A file written from a load: its text, and the tally a reader of that format must give,
/// with the position of each value where the format's reader has them (TOML, KDL).
pub struct Written {
    /// The text.
    pub text: String,
    /// The values, with their positions.
    pub tally: Tally,
}

/// The text being written, line by line, and the tally of what it holds.
struct Out {
    text: String,
    line: usize,
    tally: Tally,
}

impl Out {
    fn new() -> Out {
        Out {
            text: String::new(),
            line: 0,
            tally: Tally::default(),
        }
    }

    fn line(&mut self, text: &str) {
        self.text.push_str(text);
        self.text.push('\n');
        self.line += 1;
    }

    /// A line `prefix value suffix`, the value at its position.
    fn value(&mut self, path: u64, prefix: &str, value: &Val, format: Format, suffix: &str) {
        let at = Position {
            line: self.line + 1,
            column: prefix.len() + 1,
        };
        self.tally.value(path, value.scalar(), Some(at));
        let line = format!("{prefix}{}{suffix}", value.text(format));
        self.line(&line);
    }
}

/// A key that every format takes bare: a letter, then letters, digits and `_`.
fn bare(key: &str) -> bool {
    key.starts_with(|c: char| c.is_ascii_lowercase())
        && key
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

/// A key as TOML and KDL write it: bare when it can be, quoted otherwise.
pub fn key_text(key: &str) -> String {
    if bare(key) {
        key.to_owned()
    } else {
        format!("\"{key}\"")
    }
}

/// The text of `load` in `format`.
pub fn write(load: &Load, format: Format) -> Written {
    let mut out = Out::new();
    match format {
        Format::Toml => toml(&mut out, &load.root, ROOT, &mut Vec::new()),
        Format::Kdl => kdl(&mut out, &load.root, ROOT, 0),
        Format::Json | Format::Ron => {
            out.line("{");
            nested(&mut out, &load.root, ROOT, 1, format);
            out.line("}");
        }
    }
    let tally = match format {
        Format::Toml | Format::Kdl => out.tally,
        Format::Json | Format::Ron => out.tally.without_positions(),
    };
    Written {
        text: out.text,
        tally,
    }
}

/// TOML: the values of a table under its header, then its tables, each under its own header
/// (`[profiles.quality.p0]`); a table with no values of its own has no header.
fn toml<'a>(out: &mut Out, items: &'a [Item], path: u64, header: &mut Vec<&'a str>) {
    let leaves = items.iter().any(|i| matches!(i.node, Node::Leaf(_)));
    if leaves && !header.is_empty() {
        out.line("");
        let line = format!("[{}]", header.join("."));
        out.line(&line);
    }
    for item in items {
        if let Node::Leaf(v) = &item.node {
            if let Some(c) = &item.comment {
                out.line(&format!("# {c}"));
            }
            let prefix = format!("{} = ", key_text(&item.key));
            let suffix = after_value(Format::Toml, item.trailing.as_deref(), "");
            out.value(extend(path, &item.key), &prefix, v, Format::Toml, &suffix);
        }
    }
    for item in items {
        if let Node::Branch(children) = &item.node {
            header.push(&item.key);
            toml(out, children, extend(path, &item.key), header);
            header.pop();
        }
    }
}

/// The indentation of a nesting level.
fn indent(depth: usize) -> String {
    "    ".repeat(depth)
}

/// KDL 2: a node per key, its value as its only argument; a node with children per table.
fn kdl(out: &mut Out, items: &[Item], path: u64, depth: usize) {
    let pad = indent(depth);
    for item in items {
        if let Some(c) = &item.comment {
            out.line(&format!("{pad}// {c}"));
        }
        let here = extend(path, &item.key);
        match &item.node {
            Node::Leaf(v) => {
                let prefix = format!("{pad}{} ", key_text(&item.key));
                let suffix = after_value(Format::Kdl, item.trailing.as_deref(), "");
                out.value(here, &prefix, v, Format::Kdl, &suffix);
            }
            Node::Branch(children) => {
                if depth == 0 {
                    out.line("");
                }
                out.line(&format!("{pad}{} {{", key_text(&item.key)));
                kdl(out, children, here, depth + 1);
                out.line(&format!("{pad}}}"));
            }
        }
    }
}

/// JSON and RON: nested maps. JSON has no comments and separates its items by commas; RON has
/// `//` comments and ends every item with a comma.
fn nested(out: &mut Out, items: &[Item], path: u64, depth: usize, format: Format) {
    let pad = indent(depth);
    for (k, item) in items.iter().enumerate() {
        let comma = if format == Format::Ron || k + 1 < items.len() {
            ","
        } else {
            ""
        };
        if let (Some(c), Format::Ron) = (&item.comment, format) {
            out.line(&format!("{pad}// {c}"));
        }
        let here = extend(path, &item.key);
        let prefix = format!("{pad}\"{}\": ", item.key);
        match &item.node {
            Node::Leaf(v) => {
                let suffix = after_value(format, item.trailing.as_deref(), comma);
                out.value(here, &prefix, v, format, &suffix);
            }
            Node::Branch(children) => {
                out.line(&format!("{prefix}{{"));
                nested(out, children, here, depth + 1, format);
                out.line(&format!("{pad}}}{comma}"));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_flat_file_has_the_mix_of_the_demand() {
        let load = flat(7, 1200, "flat");
        let values = load.section("values").unwrap_or_default();
        assert_eq!(values.len(), 1200);
        let count = |f: fn(&Val) -> bool| {
            values
                .iter()
                .filter(|i| matches!(&i.node, Node::Leaf(v) if f(v)))
                .count()
        };
        assert_eq!(count(|v| matches!(v, Val::Int(_))), 400);
        assert_eq!(count(|v| matches!(v, Val::Float(_))), 400);
        assert_eq!(count(|v| matches!(v, Val::Bool(_))), 200);
        assert_eq!(count(|v| matches!(v, Val::Text(_))), 200);
        assert!(values.iter().all(|i| match &i.node {
            Node::Leaf(Val::Text(s)) => (1..=TEXT_LONGEST).contains(&s.len()),
            _ => true,
        }));
        assert_eq!(values.iter().filter(|i| i.comment.is_some()).count(), 120);
        let mut keys: Vec<&str> = values.iter().map(|i| i.key.as_str()).collect();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), 1200);
    }

    #[test]
    fn the_index_of_a_kind_is_the_one_its_draw_takes() {
        let mut rng = Rng::new(2, "kinds");
        for kind in 0..Val::KINDS {
            let drawn = u8::try_from(kind).map(|k| value_of_kind(&mut rng, k));
            assert_eq!(drawn.map(|v| v.kind_index()), Ok(kind));
        }
    }

    #[test]
    fn floats_are_written_with_a_point_and_read_back_exactly() {
        let mut rng = Rng::new(1, "floats");
        for _ in 0..10_000 {
            let Val::Float(f) = value_of_kind(&mut rng, 1) else {
                continue;
            };
            let text = Val::Float(f).text(Format::Toml);
            assert!(text.contains('.') && !text.contains('e'), "{text}");
            assert_eq!(text.parse::<f64>().map(f64::to_bits), Ok(f.to_bits()));
        }
    }

    #[test]
    fn the_profile_file_has_its_profiles_and_their_parents() {
        let load = profiles(3, 50, 200);
        assert_eq!(load.values(), 1 + 50 * 201);
        let toml = write(&load, Format::Toml).text;
        assert_eq!(toml.matches("\n[profiles.").count(), 50);
        assert_eq!(toml.matches("\nextends = ").count(), 50);
        assert!(toml.contains("[profiles.quality.p1]\nextends = \"base\""));
        assert!(toml.contains("[profiles.quality.p6]\nextends = \"p1\""));
    }

    #[test]
    fn json_has_no_comment_and_the_others_have_them() {
        let load = flat(5, 100, "flat");
        let text = |f| write(&load, f).text;
        assert!(!text(Format::Json).contains("note"));
        assert_eq!(text(Format::Toml).matches("# note").count(), 10);
        assert_eq!(text(Format::Kdl).matches("// note").count(), 10);
        assert_eq!(text(Format::Ron).matches("// note").count(), 10);
    }

    #[test]
    fn the_edit_file_has_trailing_comments_where_the_format_has_comments() {
        let load = edit_file(5, 100, "edit");
        let values = load.section("values").unwrap_or_default();
        // The values of C1 with the same seed and name, a comment added after some.
        let same = flat(5, 100, "edit");
        let plain = same.section("values").unwrap_or_default();
        assert!(values.iter().zip(plain).all(|(a, b)| a.key == b.key
            && matches!((&a.node, &b.node), (Node::Leaf(x), Node::Leaf(y)) if x == y)));
        let trailing: Vec<&Item> = values.iter().filter(|i| i.trailing.is_some()).collect();
        assert!(
            trailing.len() >= 100 / TRAILING_COMMENT_EVERY,
            "{}",
            trailing.len()
        );
        for kind in ["integer", "float", "boolean", "text"] {
            let first = values.iter().find(|i| match &i.node {
                Node::Leaf(v) => v.scalar().kind() == kind,
                Node::Branch(_) => false,
            });
            assert!(first.is_some_and(|i| i.trailing.is_some()), "{kind}");
        }
        let text = |f| write(&load, f).text;
        let count = trailing.len();
        assert_eq!(text(Format::Toml).matches(" # tuned ").count(), count);
        assert_eq!(text(Format::Kdl).matches(" // tuned ").count(), count);
        assert_eq!(text(Format::Ron).matches(", // tuned ").count(), count);
        assert!(!text(Format::Json).contains("tuned"));
        // C1 keeps none.
        assert!(!write(&same, Format::Toml).text.contains("tuned"));
    }

    #[test]
    fn every_format_holds_the_same_values() {
        for load in [
            flat(9, 60, "flat"),
            edit_file(9, 60, "edit"),
            profiles(9, 6, 20),
            user(9, 30),
        ] {
            let expected = load.tally();
            for format in Format::ALL {
                let written = write(&load, format);
                assert_eq!(written.tally.without_positions(), expected, "{format:?}");
            }
        }
    }
}
