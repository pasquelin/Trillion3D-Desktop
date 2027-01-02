//! The files of the author, in TOML (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/168-reglages-les-fichiers.md` §3.11), behind the option
//! `author-files`: their syntax by `toml_edit`, which keeps the position of each value; their
//! meaning by the reader of the reflection, one error per wrong entry; their edition, which
//! keeps the comments and the order of the author and changes one line per value; their
//! creation in TOML 1.0, the directive of the schema on the first line; their migration.

use core::borrow::Borrow;

use t3dd_base::NameKey;
use t3dd_command::StoragePath;
use t3dd_reflect::{TextSpan, ValueEvent};
use toml_edit::{
    ArrayIter, ArrayOfTables, ArrayOfTablesIter, Document, DocumentMut, InlineTableIter, Item,
    Iter as TableIter, Key, Table, TableLike, Value,
};

use crate::codes;
use crate::decl::Source;
use crate::fact::FactValue;
use crate::file::meaning::{EventSink, ValueReader, ValueSyntax};
use crate::file::merge::MergeConflict;
use crate::file::migrate::{MigrationReport, RenamedEntry};
use crate::file::player::{TOO_NEW, source_of, source_refusal};
use crate::file::text::FLOAT_64_BITS;
use crate::file::toml_text::{toml_float, toml_value};
use crate::file::{
    AUTO, FORMAT, FormatCheck, LineIndex, SELECT, SettingsFileError, VALUES, check_format,
    exact_fact_integer, newer_format_in, unknown_name_message,
};
use crate::index::{DeclIndex, Lookup, SettingKey};
use crate::own::{LIST_ITEMS_MOST, RegistrySettings};
use crate::source::{
    ConditionTest, EntryValue, FileCondition, FileEntry, FileError, FileLayer, FileLimit,
    FileOrigin, InlineWriting, KeptEntry, ParsedSettingsFile, ProfileDef, SourceSnapshot,
};
use crate::value::{EXACT_FLOAT_INTEGER, SettingValue};

/// The key of the identifier of the format.
pub(crate) const FORMAT_KEY: &str = "format";
/// The order of the platforms, in the file of the project.
const PLATFORMS: &str = "platforms";
/// The key of the order, in `[platforms]`.
const ORDER: &str = "order";
/// The profiles.
pub(crate) const PROFILES: &str = "profiles";
/// The parent of a profile.
const EXTENDS: &str = "extends";
/// The free profiles a profile comes after.
const AFTER: &str = "after";
/// The conditions of a platform file.
const MATCH: &str = "match";
/// The limits of a platform file.
const LIMITS: &str = "limits";
/// The bounds of a limit or of a condition.
const MIN: &str = "min";
/// See `MIN`.
const MAX: &str = "max";
/// The conflicts a merge kept (DEC-188).
pub(crate) const MERGE_CONFLICT: &str = "merge_conflict";
/// The fields of a conflict.
pub(crate) const CONFLICT_SECTION: &str = "section";
/// See `CONFLICT_SECTION`.
pub(crate) const CONFLICT_NAME: &str = "name";
/// See `CONFLICT_SECTION`.
pub(crate) const CONFLICT_BASE: &str = "base";
/// See `CONFLICT_SECTION`.
pub(crate) const CONFLICT_OURS: &str = "ours";
/// See `CONFLICT_SECTION`.
pub(crate) const CONFLICT_THEIRS: &str = "theirs";
/// The prefix of the directive of the schema, on the first line of a file the engine creates.
const SCHEMA_DIRECTIVE: &str = "#:schema ";

/// The sections a file of `layer` may hold.
fn sections_of(layer: FileLayer) -> &'static [&'static str] {
    match layer {
        FileLayer::Project => &[VALUES, SELECT, PLATFORMS, PROFILES],
        FileLayer::Platform(_) => &[MATCH, VALUES, SELECT, LIMITS],
        FileLayer::EngineProfiles | FileLayer::ProjectProfiles => &[PROFILES],
        FileLayer::AllProjects
        | FileLayer::User
        | FileLayer::UserProfile(_)
        | FileLayer::Scene(_)
        | FileLayer::Session => &[VALUES, SELECT],
    }
}

/// Why a section of the file for all the projects is refused: the profiles and the platforms are
/// the project's, and a file of the person that defined them would change what the choices of the
/// project mean (`001-socle-du-moteur-et-reglages/205-reglages-decision-026-global.md`, point 4).
const ALL_PROJECTS_SECTIONS: &str =
    "the all-projects file holds values and choices of profiles only";

/// A span of `toml_edit`, or none.
pub(crate) fn span_of(range: Option<core::ops::Range<usize>>) -> TextSpan {
    range.map_or(TextSpan::NONE, |range| TextSpan {
        start: range.start,
        end: range.end,
    })
}

/// A node of the tree: a value, a table, or an array of tables.
#[derive(Clone, Copy)]
enum Node<'a> {
    Value(&'a Value),
    Table(&'a Table),
    Tables(&'a ArrayOfTables),
}

impl<'a> Node<'a> {
    fn of(item: &'a Item) -> Option<Self> {
        match item {
            Item::None => None,
            Item::Value(value) => Some(Self::Value(value)),
            Item::Table(table) => Some(Self::Table(table)),
            Item::ArrayOfTables(tables) => Some(Self::Tables(tables)),
        }
    }

    fn span(self) -> TextSpan {
        match self {
            Self::Value(value) => span_of(value.span()),
            Self::Table(table) => span_of(table.span()),
            Self::Tables(tables) => span_of(tables.span()),
        }
    }

    /// The text, when the node is a string.
    fn as_str(self) -> Option<&'a str> {
        match self {
            Self::Value(value) => value.as_str(),
            _ => None,
        }
    }

    /// Whether the node is an empty table, inline or not.
    fn is_empty_table(self) -> bool {
        match self {
            Self::Value(Value::InlineTable(table)) => table.is_empty(),
            Self::Table(table) => table.is_empty(),
            _ => false,
        }
    }

    /// Checks the node before it is read: no deeper than `max_depth` tables and lists, no
    /// date (no setting holds one); the first fault in the order of the text is given. By an
    /// explicit stack: the text never decides the depth of a call. A scalar is judged in
    /// place, never stacked; the stack holds one entry per level open, the children still to
    /// judge there and their depth, so never more than `max_depth + 1` entries, however many
    /// items a list holds.
    fn check(self, max_depth: usize) -> Result<(), (TextSpan, &'static str)> {
        let mut open: Vec<(Children<'a>, usize)> = Vec::new();
        let mut next = Some((self, 0));
        loop {
            if let Some((node, depth)) = next.take() {
                if depth > max_depth {
                    return Err((node.span(), "nested deeper than the setting holds"));
                }
                let children = match node {
                    Self::Value(Value::Datetime(date)) => {
                        return Err((span_of(date.span()), "a date is no value of a setting"));
                    }
                    Self::Value(Value::Array(array)) => Some(Children::Items(array.iter())),
                    Self::Value(Value::InlineTable(inline)) => {
                        Some(Children::Fields(inline.iter()))
                    }
                    Self::Table(table) => Some(Children::Entries(table.iter())),
                    Self::Tables(tables) => Some(Children::Tables(tables.iter())),
                    // A text, a number or a flag: judged, nothing under it.
                    Self::Value(_) => None,
                };
                if let Some(children) = children {
                    open.push((children, depth + 1));
                }
            }
            let Some((children, depth)) = open.last_mut() else {
                return Ok(());
            };
            match children.next() {
                Some(child) => next = Some((child, *depth)),
                None => {
                    open.pop();
                }
            }
        }
    }

    /// Gives the events of the node, in order. Called on a node checked: its depth is
    /// bounded.
    fn emit(self, out: &mut EventSink<'_>) {
        let span = self.span();
        match self {
            Self::Value(value) => match value {
                Value::String(text) => out(ValueEvent::Text(text.value()), span),
                Value::Integer(number) => out(ValueEvent::Int(*number.value()), span),
                Value::Float(number) => out(ValueEvent::Float(*number.value()), span),
                Value::Boolean(flag) => out(ValueEvent::Bool(*flag.value()), span),
                // Refused by `check` before any event.
                Value::Datetime(_) => {}
                Value::Array(array) => {
                    out(ValueEvent::ListStart, span);
                    for item in array.iter() {
                        Self::Value(item).emit(out);
                    }
                    out(ValueEvent::ListEnd, span);
                }
                Value::InlineTable(inline) => {
                    out(ValueEvent::TableStart, span);
                    for (key, item) in inline.iter() {
                        out(ValueEvent::Key(key), span_of(item.span()));
                        Self::Value(item).emit(out);
                    }
                    out(ValueEvent::TableEnd, span);
                }
            },
            Self::Table(table) => {
                out(ValueEvent::TableStart, span);
                for (key, item) in table.iter() {
                    if let Some(child) = Self::of(item) {
                        out(ValueEvent::Key(key), child.span());
                        child.emit(out);
                    }
                }
                out(ValueEvent::TableEnd, span);
            }
            Self::Tables(tables) => {
                out(ValueEvent::ListStart, span);
                for each in tables.iter() {
                    Self::Table(each).emit(out);
                }
                out(ValueEvent::ListEnd, span);
            }
        }
    }
}

/// The children of a node still to check, in the order of the text: one level open of
/// `Node::check`.
enum Children<'a> {
    /// The items of a list.
    Items(ArrayIter<'a>),
    /// The fields of a table in line.
    Fields(InlineTableIter<'a>),
    /// The entries of a table.
    Entries(TableIter<'a>),
    /// The tables of an array of tables.
    Tables(ArrayOfTablesIter<'a>),
}

impl<'a> Iterator for Children<'a> {
    type Item = Node<'a>;

    fn next(&mut self) -> Option<Node<'a>> {
        match self {
            Self::Items(items) => items.next().map(Node::Value),
            Self::Fields(fields) => fields.next().map(|(_, item)| Node::Value(item)),
            Self::Entries(entries) => entries.find_map(|(_, item)| Node::of(item)),
            Self::Tables(tables) => tables.next().map(Node::Table),
        }
    }
}

/// The reading of one file of the author.
struct AuthorReading<'t, 'i> {
    lines: LineIndex<'t>,
    values: ValueReader<'i>,
    own: &'t RegistrySettings,
    /// The source the file feeds: what each entry is checked against (`001-socle-du-moteur-et-reglages/190-reglages-decision-015-validation.md`, point 2).
    source: Source,
    max_depth: usize,
    errors: Vec<FileError>,
}

impl AuthorReading<'_, '_> {
    fn error(&mut self, code: t3dd_base::ErrorCode, span: TextSpan, message: impl Into<Box<str>>) {
        let error = self.lines.error(code, span, message);
        self.errors.push(error);
    }

    /// An error of the entry of `key`.
    fn entry_error(
        &mut self,
        key: SettingKey,
        code: t3dd_base::ErrorCode,
        span: TextSpan,
        message: impl Into<Box<str>>,
    ) {
        let error = self.lines.entry_error(key, code, span, message);
        self.errors.push(error);
    }

    /// Reads the value of `key` from `node`.
    fn value(&mut self, key: SettingKey, node: Node<'_>) -> Option<EntryValue> {
        if let Err((span, message)) = node.check(self.max_depth) {
            self.entry_error(key, codes::WRONG_TYPE, span, message);
            return None;
        }
        let emit = |out: &mut EventSink<'_>| node.emit(out);
        let syntax = ValueSyntax {
            span: node.span(),
            is_auto: node.as_str() == Some(AUTO),
            is_empty_table: node.is_empty_table(),
            emit: &emit,
        };
        // A file of the author may raise the cap of every list itself, or be read before it
        // is resolved: read at the most it admits; the registry judges at the cap resolved.
        self.values.read(
            key,
            &syntax,
            (&mut self.errors, &self.lines),
            LIST_ITEMS_MOST,
        )
    }

    /// The setting `name`: its key, or why there is none (an entry of an absent module is
    /// added to `kept`).
    fn setting(
        &mut self,
        name: &str,
        span: TextSpan,
        kept: &mut Vec<KeptEntry>,
    ) -> Option<SettingKey> {
        let index = self.values.index();
        match index.lookup(name) {
            Lookup::Found { key, .. } => Some(key),
            Lookup::ModuleAbsent(_) => {
                kept.push(KeptEntry {
                    name: Box::from(name),
                    at: self.lines.at(span),
                });
                None
            }
            Lookup::Unknown => {
                let message = unknown_name_message(index, self.own, name);
                self.error(codes::UNKNOWN, span, message);
                None
            }
        }
    }

    /// Reads the entries of `table`, but the keys in `skip`, into `out`. In `[values]`
    /// (`selectors` false) and `[select]` (true), an entry in the other section is refused.
    fn entries(
        &mut self,
        table: &dyn TableLike,
        skip: &[&str],
        selectors: Option<bool>,
        out: &mut Vec<FileEntry>,
        kept: &mut Vec<KeptEntry>,
    ) {
        for (name, item) in table.iter() {
            if skip.contains(&name) {
                continue;
            }
            let Some(node) = Node::of(item) else {
                continue;
            };
            let span = key_place(table, name, node.span());
            let Some(key) = self.setting(name, span, kept) else {
                continue;
            };
            // The same refusal as the file of the player: the build first, then the source.
            if let Some(decl) = self.values.index().decl(key)
                && let Some((code, message)) = source_refusal(name, decl, self.source)
            {
                self.entry_error(key, code, span, message);
                continue;
            }
            if let Some(selectors) = selectors
                && self.values.is_selector(key) != selectors
            {
                let message = if selectors {
                    format!("`{name}` is no selector: it goes in [values]")
                } else {
                    format!("`{name}` is a selector: its choice goes in [select]")
                };
                self.entry_error(key, codes::FILE_INVALID, span, message);
                continue;
            }
            if let Some(value) = self.value(key, node) {
                out.push(FileEntry {
                    key,
                    value,
                    at: self.lines.at(span),
                });
            }
        }
    }

    /// A name key of a profile or a platform.
    fn name_key(&mut self, text: &str, span: TextSpan) -> Option<NameKey> {
        match NameKey::new(text) {
            Ok(key) => Some(key),
            Err(_) => {
                self.error(
                    codes::FILE_INVALID,
                    span,
                    format!(
                        "`{text}` is not a name `[a-z][a-z0-9_]*` of {} bytes at most",
                        t3dd_base::NAME_KEY_MAX_BYTES
                    ),
                );
                None
            }
        }
    }

    /// The names of a list of texts.
    fn name_list(&mut self, node: Node<'_>) -> Option<Vec<NameKey>> {
        let Node::Value(Value::Array(array)) = node else {
            self.error(codes::FILE_INVALID, node.span(), "a list of names");
            return None;
        };
        let mut names = Vec::with_capacity(array.len());
        for item in array.iter() {
            let span = span_of(item.span());
            let Some(text) = item.as_str() else {
                self.error(codes::FILE_INVALID, span, "a name, as a text");
                return None;
            };
            names.push(self.name_key(text, span)?);
        }
        Some(names)
    }

    /// The selector a table `[profiles.<selector>]` names ([`selector_of_table`]).
    fn selector(
        &mut self,
        by_group: &SelectorsByGroup,
        name: &str,
        span: TextSpan,
    ) -> Option<SettingKey> {
        let found = selector_of_table(self.values.index(), by_group, name);
        if found.is_none() {
            self.error(
                codes::UNKNOWN,
                span,
                format!("`{name}`: no selector of this name"),
            );
        }
        found
    }

    /// Reads `[profiles.<selector>.<name>]`.
    fn profiles(&mut self, node: Node<'_>, parsed: &mut ParsedSettingsFile) {
        let Some(selectors) = table_like(node) else {
            self.error(codes::FILE_INVALID, node.span(), "`profiles` is a table");
            return;
        };
        let by_group = SelectorsByGroup::of(self.values.index());
        for (selector_name, item) in selectors.iter() {
            let Some(by_name) = Node::of(item) else {
                continue;
            };
            let span = key_place(selectors, selector_name, by_name.span());
            let Some(selector) = self.selector(&by_group, selector_name, span) else {
                continue;
            };
            let Some(profiles) = table_like(by_name) else {
                self.error(codes::FILE_INVALID, span, "a table of profiles");
                continue;
            };
            for (profile_name, item) in profiles.iter() {
                let Some(profile) = Node::of(item) else {
                    continue;
                };
                let span = profile_place(profiles, profile_name, profile);
                let Some(name) = self.name_key(profile_name, span) else {
                    continue;
                };
                let Some(content) = table_like(profile) else {
                    self.error(codes::FILE_INVALID, span, "a profile is a table");
                    continue;
                };
                let extends = match content.get(EXTENDS).and_then(Node::of) {
                    Some(parent) => match parent.as_str() {
                        Some(text) => self.name_key(text, parent.span()),
                        None => {
                            self.error(codes::FILE_INVALID, parent.span(), "a name, as a text");
                            None
                        }
                    },
                    None => None,
                };
                let after = match content.get(AFTER).and_then(Node::of) {
                    Some(list) => self.name_list(list).unwrap_or_default(),
                    None => Vec::new(),
                };
                let mut values = Vec::new();
                self.entries(
                    content,
                    &[EXTENDS, AFTER],
                    None,
                    &mut values,
                    &mut parsed.kept,
                );
                // The first table on the way written inline, as an edit finds it.
                let inline = [
                    (node, PROFILES),
                    (by_name, selector_name),
                    (profile, profile_name),
                ]
                .iter()
                .position(|(node, _)| matches!(node, Node::Value(_)))
                .map(|rank| {
                    let parts = [PROFILES, selector_name, profile_name];
                    InlineWriting {
                        section: Box::from(parts[..=rank].join(".")),
                        part: Box::from(parts[rank]),
                    }
                });
                parsed.profiles.push(ProfileDef {
                    selector,
                    name,
                    extends,
                    after,
                    values,
                    at: self.lines.at(span),
                    inline,
                });
            }
        }
    }

    /// Reads `[platforms] order`.
    fn platforms(&mut self, node: Node<'_>, parsed: &mut ParsedSettingsFile) {
        let Some(platforms) = table_like(node) else {
            self.error(codes::FILE_INVALID, node.span(), "`platforms` is a table");
            return;
        };
        for (name, item) in platforms.iter() {
            let Some(child) = Node::of(item) else {
                continue;
            };
            if name == ORDER {
                parsed.platform_order = self.name_list(child);
            } else {
                let span = key_place(platforms, name, child.span());
                self.error(
                    codes::FILE_INVALID,
                    span,
                    format!("`{name}` is no key of `platforms`"),
                );
            }
        }
    }

    /// A fact value of a condition.
    fn fact_value(&mut self, node: Node<'_>) -> Option<FactValue> {
        let Node::Value(value) = node else {
            self.error(codes::FILE_INVALID, node.span(), "a value of a fact");
            return None;
        };
        match value {
            Value::String(text) => Some(FactValue::Text(Box::from(text.value().as_str()))),
            Value::Boolean(flag) => Some(FactValue::Bool(*flag.value())),
            Value::Integer(number) => match exact_fact_integer(i128::from(*number.value())) {
                Some(fact) => Some(fact),
                None => {
                    self.error(
                        codes::OUT_OF_RANGE,
                        node.span(),
                        "an integer of a fact is within ±2^53, which a float holds exactly",
                    );
                    None
                }
            },
            Value::Float(number) => Some(FactValue::Float(*number.value())),
            _ => {
                self.error(codes::FILE_INVALID, node.span(), "a value of a fact");
                None
            }
        }
    }

    /// A bound of a condition: a number.
    fn bound(&mut self, node: Node<'_>) -> Option<f64> {
        match node {
            Node::Value(Value::Integer(number)) => {
                let whole = *number.value();
                if whole.unsigned_abs() <= EXACT_FLOAT_INTEGER {
                    // Within 2⁵³ the conversion is exact.
                    Some(whole as f64)
                } else {
                    self.error(
                        codes::FILE_INVALID,
                        node.span(),
                        "a bound past 2^53, which a float does not hold exactly",
                    );
                    None
                }
            }
            Node::Value(Value::Float(number)) => Some(*number.value()),
            _ => {
                self.error(codes::FILE_INVALID, node.span(), "a bound is a number");
                None
            }
        }
    }

    /// Refuses every key of a table of bounds but `min` and `max`; whether all were.
    fn only_bounds(
        &mut self,
        bounds: &dyn TableLike,
        fallback: TextSpan,
        setting: Option<SettingKey>,
    ) -> bool {
        let mut clean = true;
        for (key, _) in bounds.iter() {
            if key != MIN && key != MAX {
                let span = key_place(bounds, key, fallback);
                let message = format!("`{key}` is no bound: a bound is `min` or `max`");
                match setting {
                    Some(setting) => {
                        self.entry_error(setting, codes::FILE_INVALID, span, message);
                    }
                    None => self.error(codes::FILE_INVALID, span, message),
                }
                clean = false;
            }
        }
        clean
    }

    /// Reads `[match]`.
    fn conditions(&mut self, node: Node<'_>, parsed: &mut ParsedSettingsFile) {
        let Some(conditions) = table_like(node) else {
            self.error(codes::FILE_INVALID, node.span(), "`match` is a table");
            return;
        };
        for (fact, item) in conditions.iter() {
            let Some(child) = Node::of(item) else {
                continue;
            };
            let span = key_place(conditions, fact, child.span());
            let test = match table_like(child) {
                Some(bounds) => {
                    // A condition with a bound refused is refused whole: never half applied.
                    let mut whole = self.only_bounds(bounds, child.span(), None);
                    let mut bound = |which: &str| match bounds.get(which).and_then(Node::of) {
                        Some(node) => {
                            let read = self.bound(node);
                            whole &= read.is_some();
                            read
                        }
                        None => None,
                    };
                    let (min, max) = (bound(MIN), bound(MAX));
                    if !whole {
                        continue;
                    }
                    ConditionTest::Within { min, max }
                }
                None => match self.fact_value(child) {
                    Some(value) => ConditionTest::Equals(value),
                    None => continue,
                },
            };
            parsed.conditions.push(FileCondition {
                fact: Box::from(fact),
                test,
                at: self.lines.at(span),
            });
        }
    }

    /// Reads `[limits]`: `name = { min = …, max = … }`, each bound a value of the setting.
    fn limits(&mut self, node: Node<'_>, parsed: &mut ParsedSettingsFile) {
        let Some(limits) = table_like(node) else {
            self.error(codes::FILE_INVALID, node.span(), "`limits` is a table");
            return;
        };
        for (name, item) in limits.iter() {
            let Some(child) = Node::of(item) else {
                continue;
            };
            let span = key_place(limits, name, child.span());
            let Some(key) = self.setting(name, span, &mut parsed.kept) else {
                continue;
            };
            // A limit of the device bounds one number: on any other setting it bounds nothing.
            let numeric = self.values.kind(key).is_some_and(|kind| {
                kind.shape == crate::registry::kind::Shape::One
                    && matches!(
                        kind.scalar,
                        crate::registry::kind::ScalarKind::Int { .. }
                            | crate::registry::kind::ScalarKind::Float { .. }
                    )
            });
            if !numeric {
                self.entry_error(
                    key,
                    codes::WRONG_TYPE,
                    span,
                    format!("`{name}` is not one number: a limit of the device bounds a number"),
                );
                continue;
            }
            let Some(bounds) = table_like(child) else {
                self.entry_error(
                    key,
                    codes::FILE_INVALID,
                    span,
                    "a limit is `{ min = …, max = … }`",
                );
                continue;
            };
            // A limit with a bound refused is refused whole: never half applied.
            let mut whole = self.only_bounds(bounds, child.span(), Some(key));
            let mut bound = |which: &str| {
                let node = bounds.get(which).and_then(Node::of)?;
                if node.as_str() == Some(AUTO) {
                    self.entry_error(
                        key,
                        codes::FILE_INVALID,
                        node.span(),
                        "a limit is a value: `auto` is the rule of a default, no bound",
                    );
                    whole = false;
                    return None;
                }
                match self.value(key, node) {
                    Some(EntryValue::Value(value)) => Some(value),
                    _ => {
                        whole = false;
                        None
                    }
                }
            };
            let (min, max) = (bound(MIN), bound(MAX));
            if !whole {
                continue;
            }
            parsed.limits.push(FileLimit {
                key,
                min,
                max,
                at: self.lines.at(span),
            });
        }
    }
}

/// The node as a table, inline or not.
fn table_like(node: Node<'_>) -> Option<&dyn TableLike> {
    match node {
        Node::Value(Value::InlineTable(inline)) => Some(inline),
        Node::Table(table) => Some(table),
        _ => None,
    }
}

/// Fixed (format): the keys of the path of a profile's table: `[profiles.<selector>.<name>]`.
const PROFILE_PATH: usize = 3;

/// Fixed (format): the deepest value of a setting, and the tables around it in a file: a limit
/// (`{ min = …, max = … }`) holds a value one table deeper.
const LIMIT_DEPTH: usize = 1;

/// Reads the file of the author `text`. Never panics: a text that is not TOML gives one error,
/// at its place, and nothing else; any other fault gives one error per wrong entry, the file
/// read to its end. A file of a newer engine is not read.
pub fn parse_settings_file(
    text: &str,
    origin: FileOrigin,
    index: &DeclIndex,
    own: &RegistrySettings,
) -> ParsedSettingsFile {
    let layer = origin.layer;
    let mut parsed = ParsedSettingsFile::new(origin);
    let lines = LineIndex::new(text);
    let document = match Document::parse(text) {
        Ok(document) => document,
        Err(error) => {
            let span = span_of(error.span());
            // A file of a newer engine stays known as such, whatever this engine reads of it.
            let error = if newer_format_in(text.as_bytes()) {
                lines.error(codes::FILE_VERSION_TOO_NEW, span, TOO_NEW)
            } else {
                lines.error(codes::FILE_INVALID, span, error.message())
            };
            parsed.errors.push(error);
            parsed.whole_refused = true;
            return parsed;
        }
    };
    let values = ValueReader::of_many(index, own);
    let max_depth = index.max_value_depth() + LIMIT_DEPTH;
    let mut reading = AuthorReading {
        lines,
        values,
        own,
        source: source_of(layer),
        max_depth,
        errors: Vec::new(),
    };
    let root = document.as_table();
    match root.get(FORMAT_KEY).and_then(Node::of) {
        Some(node) => match node.as_str().map(check_format) {
            Some(FormatCheck::Readable) => {}
            Some(FormatCheck::TooNew) => {
                reading.error(codes::FILE_VERSION_TOO_NEW, node.span(), TOO_NEW);
                parsed.errors = reading.errors;
                parsed.whole_refused = true;
                return parsed;
            }
            _ => reading.error(
                codes::FILE_INVALID,
                node.span(),
                "not the identifier of this format",
            ),
        },
        None => reading.error(
            codes::FILE_INVALID,
            TextSpan::NONE,
            "the key `format` is missing",
        ),
    }
    let allowed = sections_of(layer);
    for (name, item) in root.iter() {
        let Some(node) = Node::of(item) else {
            continue;
        };
        if name == FORMAT_KEY || name == MERGE_CONFLICT {
            continue;
        }
        let span = key_place(root, name, node.span());
        if !allowed.contains(&name) {
            let message = if layer == FileLayer::AllProjects {
                format!("`{name}`: {ALL_PROJECTS_SECTIONS}")
            } else {
                format!("`{name}` is no section of this file")
            };
            reading.error(codes::FILE_INVALID, span, message);
            continue;
        }
        match name {
            VALUES | SELECT => match table_like(node) {
                Some(entries) => {
                    let selectors = Some(name == SELECT);
                    reading.entries(
                        entries,
                        &[],
                        selectors,
                        &mut parsed.values,
                        &mut parsed.kept,
                    );
                }
                None => reading.error(codes::FILE_INVALID, span, format!("`{name}` is a table")),
            },
            PLATFORMS => reading.platforms(node, &mut parsed),
            PROFILES => reading.profiles(node, &mut parsed),
            MATCH => reading.conditions(node, &mut parsed),
            _ => reading.limits(node, &mut parsed),
        }
    }
    parsed.errors.append(&mut reading.errors);
    parsed
}

/// The selectors, by the group or the free profile each selects: made once for a file read or
/// edited, never searched among every setting for each table (DEC-080).
struct SelectorsByGroup(Vec<(&'static str, SettingKey)>);

impl SelectorsByGroup {
    /// The selectors of `index`, in the order of their keys.
    fn of(index: &DeclIndex) -> Self {
        Self(
            (0..index.len())
                .filter_map(|at| u32::try_from(at).ok().map(SettingKey))
                .filter_map(|key| selected_name(index, key).map(|group| (group, key)))
                .collect(),
        )
    }

    /// The first selector of the group or free profile `name`.
    fn get(&self, name: &str) -> Option<SettingKey> {
        self.0
            .iter()
            .find(|(group, _)| *group == name)
            .map(|(_, key)| *key)
    }
}

/// The selector the key of a table `[profiles.<key>]` names: a setting that selects, by its
/// name (or a former one), or by the group or the free profile it selects. The reader and the
/// edit resolve it alike (`001-socle-du-moteur-et-reglages/226-reglages-decision-048-une-edition-ecrit-dans-la-table-que-le-fichie.md`).
fn selector_of_table(
    index: &DeclIndex,
    by_group: &SelectorsByGroup,
    name: &str,
) -> Option<SettingKey> {
    if let Lookup::Found { key, .. } = index.lookup(name)
        && index.decl(key).is_some_and(|decl| decl.selects.is_some())
    {
        return Some(key);
    }
    by_group.get(name)
}

/// The group or the free profile the selector `key` selects: the key a new table of its
/// profiles is written under, `[profiles.<group>.<name>]`, the form the design shows.
fn selected_name(index: &DeclIndex, key: SettingKey) -> Option<&'static str> {
    match index.decl(key)?.selects? {
        crate::decl::Selects::Group(selected) | crate::decl::Selects::Free(selected) => {
            Some(selected)
        }
    }
}

/// The place of the key `name` of `table`, or of `fallback`.
fn key_place(table: &dyn TableLike, name: &str, fallback: TextSpan) -> TextSpan {
    match table.key(name).and_then(Key::span) {
        Some(range) => span_of(Some(range)),
        None => fallback,
    }
}

/// The place a writing of a profile counts from: the key of the profile in its table of
/// profiles, a header, a dotted key or an inline entry alike, else its value. The reader ranks
/// the writings of one profile by it, and the edit finds the one kept by it
/// (`001-socle-du-moteur-et-reglages/226-reglages-decision-048-une-edition-ecrit-dans-la-table-que-le-fichie.md`).
fn profile_place(profiles: &dyn TableLike, name: &str, profile: Node<'_>) -> TextSpan {
    key_place(profiles, name, profile.span())
}

/// Every name a table `[profiles.<name>]` may give the selector `selector`: its name, the group
/// or free profile it selects, its former names.
fn selector_names(index: &DeclIndex, selector: SettingKey) -> impl Iterator<Item = &str> {
    let former = index
        .decl(selector)
        .map_or(&[][..], |decl| decl.renamed_from);
    core::iter::once(index.name(selector))
        .chain(selected_name(index, selector))
        .chain(former.iter().copied())
}

/// Whether the key `key` of a table `[profiles.<key>]` names `selector`: one of its names, which
/// resolves to it as the reader resolves it.
fn names_selector(
    index: &DeclIndex,
    by_group: &SelectorsByGroup,
    selector: SettingKey,
    key: &str,
) -> bool {
    selector_names(index, selector).any(|named| named == key)
        && selector_of_table(index, by_group, key) == Some(selector)
}

/// The key a new table of the profiles of `selector` is written under: the name of its group
/// (or free profile), the form the design shows, when it names `selector` back; the name of the
/// setting otherwise, which always does (`001-socle-du-moteur-et-reglages/226-reglages-decision-048-une-edition-ecrit-dans-la-table-que-le-fichie.md`).
fn new_table_key<'i>(
    index: &'i DeclIndex,
    by_group: &SelectorsByGroup,
    selector: SettingKey,
) -> &'i str {
    selected_name(index, selector)
        .filter(|group| names_selector(index, by_group, selector, group))
        .unwrap_or_else(|| index.name(selector))
}

/// The key a new table of the profiles of `selector` is written under ([`new_table_key`]), for
/// the dry run of a command, which reads no file.
pub(crate) fn new_profile_table_key(index: &DeclIndex, selector: SettingKey) -> &str {
    new_table_key(index, &SelectorsByGroup::of(index), selector)
}

/// The key of the table `[profiles.<key>]` of the text as read that holds the writing of the
/// profile `name` of `selector` the reader keeps: the first by the place of the profile
/// (`profile_place`); the others it says `setting.profile_exists`.
fn kept_writing(
    root: &Table,
    (index, by_group): (&DeclIndex, &SelectorsByGroup),
    selector: SettingKey,
    name: NameKey,
) -> Option<String> {
    let selectors = root.get(PROFILES).and_then(Item::as_table_like)?;
    selectors
        .iter()
        // Only a name the selector can have is resolved.
        .filter(|(key, _)| names_selector(index, by_group, selector, key))
        .filter_map(|(key, item)| {
            let profiles = table_like(Node::of(item)?)?;
            let profile = Node::of(profiles.get(name.as_str())?)?;
            // A table or an inline table, as the reader reads a profile; an array of tables
            // is none.
            table_like(profile)?;
            Some((profile_place(profiles, name.as_str(), profile).start, key))
        })
        .min_by_key(|(place, _)| *place)
        .map(|(_, key)| String::from(key))
}

/// The tables the profiles an edit writes in are held in, found once for the whole edit on the
/// text as read (`001-socle-du-moteur-et-reglages/226-reglages-decision-048-une-edition-ecrit-dans-la-table-que-le-fichie.md`): never one search per value written.
struct ProfileTables {
    /// The key of the table of the writing the reader keeps, for each profile the text holds;
    /// a profile it does not hold gets a new table ([`new_table_key`]).
    kept: Vec<(SettingKey, NameKey, String)>,
    /// The selectors by group, made once for the edit.
    by_group: SelectorsByGroup,
}

impl ProfileTables {
    /// Finds the tables of the profiles `edits` write in, in `root`, the text as read; refuses
    /// at once, before any change, a profile on whose way the text writes a table inline or an
    /// array of tables. A removal needs none: it removes under every name of the selector.
    fn resolve(
        root: &Table,
        edits: &[FileEdit],
        index: &DeclIndex,
        lines: &LineIndex<'_>,
    ) -> Result<Self, SettingsFileError> {
        let mut tables = Self {
            kept: Vec::new(),
            by_group: SelectorsByGroup::of(index),
        };
        let mut seen: t3dd_collections::FastSet<(SettingKey, NameKey)> =
            t3dd_collections::FastSet::default();
        for edit in edits {
            let (selector, name) = match edit {
                FileEdit::Set {
                    section: FileSection::Profile { selector, name },
                    ..
                }
                | FileEdit::Remove {
                    section: FileSection::Profile { selector, name },
                    ..
                }
                | FileEdit::SetProfileLinks { selector, name, .. } => (*selector, *name),
                _ => continue,
            };
            // Once per profile, whatever the count of its changes.
            if !seen.insert((selector, name)) {
                continue;
            }
            if let Some(key) = kept_writing(root, (index, &tables.by_group), selector, name) {
                tables.kept.push((selector, name, key));
            }
            refuse_inline(root, &tables.path(index, selector, &name), lines)?;
        }
        Ok(tables)
    }

    /// The path of the table of the profile `name` of `selector`: the writing the reader keeps,
    /// or a new table. Never fails: a profile the text does not hold gets a new table.
    fn path<'t>(
        &'t self,
        index: &'t DeclIndex,
        selector: SettingKey,
        name: &'t NameKey,
    ) -> [&'t str; PROFILE_PATH] {
        let key = self
            .kept
            .iter()
            .find(|(held, profile, _)| *held == selector && profile == name)
            .map_or_else(
                || new_table_key(index, &self.by_group, selector),
                |(_, _, key)| key.as_str(),
            );
        [PROFILES, key, name.as_str()]
    }
}

/// A section of a file of the author, for an edit.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum FileSection {
    /// `[values]`.
    Values,
    /// `[select]`.
    Select,
    /// `[profiles.<selector>.<name>]`: the table the file holds the profile in, under either
    /// name of its selector, or a new one under the name of its group (`001-socle-du-moteur-et-reglages/226-reglages-decision-048-une-edition-ecrit-dans-la-table-que-le-fichie.md`).
    Profile {
        /// The selector.
        selector: SettingKey,
        /// The profile.
        name: NameKey,
    },
}

/// Whether `key` chooses a profile: its value lives in `[select]`, any other in `[values]`. The
/// one rule of the section of a value (`001-socle-du-moteur-et-reglages/230-reglages-decision-052-validation.md`, point 6).
fn selects(index: &DeclIndex, key: SettingKey) -> bool {
    index.decl(key).is_some_and(|decl| decl.selects.is_some())
}

impl FileSection {
    /// The section of a file that holds the value of `key`: `[select]` for a selector, `[values]`
    /// otherwise.
    pub(crate) fn of_value(index: &DeclIndex, key: SettingKey) -> Self {
        if selects(index, key) {
            Self::Select
        } else {
            Self::Values
        }
    }

    /// Calls `with` on the path of its table: a profile's, as `tables` found it. The one writing
    /// of the path of a section, for an edit and for a value (`author_values_text`, which writes
    /// no profile and gives no tables: a profile without them is refused).
    fn with_path<R>(
        &self,
        (tables, index): (Option<&ProfileTables>, &DeclIndex),
        with: impl FnOnce(&[&str]) -> Result<R, SettingsFileError>,
    ) -> Result<R, SettingsFileError> {
        match self {
            Self::Values => with(&[VALUES]),
            Self::Select => with(&[SELECT]),
            Self::Profile { selector, name } => match tables {
                Some(tables) => with(&tables.path(index, *selector, name)),
                None => Err(value_error(index, *selector)),
            },
        }
    }
}

/// One change of a file of the author.
#[derive(Clone, PartialEq, Debug)]
pub enum FileEdit {
    /// Sets the entry of `key`, in place when the section holds it already (under its name or
    /// a former one), at the end of the section otherwise. Like every edit, it settles the
    /// conflicts a merge kept on what it writes.
    Set {
        /// The section.
        section: FileSection,
        /// The setting.
        key: SettingKey,
        /// Its value.
        value: EntryValue,
    },
    /// Removes the entry of `key` from `section`, under any of its names.
    Remove {
        /// The section.
        section: FileSection,
        /// The setting.
        key: SettingKey,
    },
    /// Sets the limit of `key` in `[limits]`.
    SetLimit {
        /// The setting.
        key: SettingKey,
        /// The least value.
        min: Option<SettingValue>,
        /// The greatest value.
        max: Option<SettingValue>,
    },
    /// Removes the limit of `key`.
    RemoveLimit {
        /// The setting.
        key: SettingKey,
    },
    /// Sets a condition of `[match]`.
    SetCondition {
        /// The fact.
        fact: Box<str>,
        /// Its test.
        test: ConditionTest,
    },
    /// Removes a condition of `[match]`.
    RemoveCondition {
        /// The fact.
        fact: Box<str>,
    },
    /// Writes `[platforms] order`.
    SetOrder {
        /// The platforms, in order.
        order: Vec<NameKey>,
    },
    /// Sets the parent and the predecessors of a profile, creating it when it is absent.
    SetProfileLinks {
        /// The selector.
        selector: SettingKey,
        /// The profile.
        name: NameKey,
        /// Its parent.
        extends: Option<NameKey>,
        /// The free profiles it comes after.
        after: Vec<NameKey>,
    },
    /// Removes a profile, under every name of its selector the file holds it by.
    RemoveProfile {
        /// The selector.
        selector: SettingKey,
        /// The profile.
        name: NameKey,
    },
}

/// An error of an edit that names a setting.
fn value_error(index: &DeclIndex, key: SettingKey) -> SettingsFileError {
    SettingsFileError::Value {
        name: Box::from(index.name(key)),
    }
}

/// The value of `key` as `toml_edit` holds it, written in TOML 1.0.
fn toml_of(
    values: &mut ValueReader<'_>,
    key: SettingKey,
    value: &EntryValue,
) -> Result<Value, SettingsFileError> {
    let index = values.index();
    let plain = values
        .plain_entry(key, value)
        .ok_or_else(|| value_error(index, key))?;
    let mut text = String::new();
    toml_value(&plain, &mut text);
    text.parse::<Value>().map_err(|_| value_error(index, key))
}

/// The table at `path` under `root`, created when `create`: the tables on the way are
/// implicit, so that the file shows one header, `[profiles.<selector>.<name>]`.
fn table_at<'d, S: Borrow<str>>(
    root: &'d mut Table,
    path: &[S],
    create: bool,
) -> Option<&'d mut Table> {
    let mut at = root;
    for (rank, part) in path.iter().enumerate() {
        let part = part.borrow();
        if !at.contains_key(part) {
            if !create {
                return None;
            }
            let mut fresh = Table::new();
            fresh.set_implicit(rank + 1 < path.len());
            at.insert(part, Item::Table(fresh));
        }
        at = at.get_mut(part)?.as_table_mut()?;
    }
    Some(at)
}

/// Whether `key` has former names: only then is a table searched for them.
fn has_former_names(index: &DeclIndex, key: SettingKey) -> bool {
    index
        .decl(key)
        .is_some_and(|decl| !decl.renamed_from.is_empty())
}

/// The key under which `table` holds the entry of `key`: its name, found at once, or a former
/// one, searched only for a setting that has some.
fn held_name(table: &Table, index: &DeclIndex, key: SettingKey) -> Option<String> {
    let name = index.name(key);
    if table.contains_key(name) {
        return Some(String::from(name));
    }
    if !has_former_names(index, key) {
        return None;
    }
    table
        .iter()
        .map(|(name, _)| name)
        .find(|name| matches!(index.lookup(name), Lookup::Found { key: found, .. } if found == key))
        .map(String::from)
}

/// Removes from `table` the entries of `key`, under any of its names; gives the former names
/// it held them by, searched only for a setting that has some.
fn remove_held(table: &mut Table, index: &DeclIndex, key: SettingKey) -> Vec<String> {
    let current = index.name(key);
    if !has_former_names(index, key) {
        table.remove(current);
        return Vec::new();
    }
    let mut former = Vec::new();
    table.retain(|name, _| {
        let held = matches!(index.lookup(name), Lookup::Found { key: found, .. } if found == key);
        if held && name != current {
            former.push(String::from(name));
        }
        !held
    });
    former
}

/// Refuses a section `path` of `root` written inline (`values = { … }`), or under a table
/// written inline: it reads, but an edit keeps a table.
/// `root` is the text as read, its places kept: the refusal says where the section is, in
/// `lines`.
fn refuse_inline<S: Borrow<str>>(
    root: &Table,
    path: &[S],
    lines: &LineIndex<'_>,
) -> Result<(), SettingsFileError> {
    let mut at = root;
    for (rank, part) in path.iter().enumerate() {
        let part = part.borrow();
        match at.get(part) {
            None => break,
            Some(Item::Table(inner)) => at = inner,
            Some(item) => {
                let section = path[..=rank].join(".");
                let message = match item {
                    Item::ArrayOfTables(_) => format!(
                        "the section `{section}` is written as an array of tables ([[{section}]]): write it as one table [{section}] to edit it"
                    ),
                    Item::Value(Value::InlineTable(_)) => inline_text(&section, part),
                    // A value where a table is due (`values = 3`): no section at all.
                    _ => format!(
                        "`{part}` is written as a value where the section `{section}` is due: write it as a table [{section}]"
                    ),
                };
                return Err(SettingsFileError::Invalid(lines.error(
                    codes::FILE_INVALID,
                    key_place(at, part, span_of(item.span())),
                    message,
                )));
            }
        }
    }
    Ok(())
}

/// The refusal of an edit in the section `section`, written inline (`part = { … }`): it reads,
/// but an edit keeps a table. The edit and the dry run of a command say it alike.
pub(crate) fn written_inline(section: &str, part: &str) -> SettingsFileError {
    SettingsFileError::Invalid(FileError::unplaced(
        codes::FILE_INVALID,
        inline_text(section, part),
    ))
}

/// What the refusal of a section written inline says.
fn inline_text(section: &str, part: &str) -> String {
    format!(
        "the section `{section}` is written inline (`{part} = {{ … }}`): write it as a table [{section}] to edit it"
    )
}

/// Puts `value` under `name` in `table`, keeping the place, the spaces and the comment of the
/// value it replaces; a new entry takes the spaces of the file, not those `value` came with.
pub(crate) fn put_value(table: &mut dyn TableLike, name: &str, mut value: Value) {
    match table.get_mut(name) {
        Some(Item::Value(former)) => {
            *value.decor_mut() = former.decor().clone();
            *former = value;
        }
        Some(item) => *item = Item::Value(value),
        None => {
            value.decor_mut().clear();
            table.insert(name, Item::Value(value));
        }
    }
}

/// Removes the conflicts a merge kept in `section` on one of `names`, or on any name when
/// `names` is `None` (a whole profile removed).
fn settle_conflicts(document: &mut DocumentMut, section: &str, names: Option<&[&str]>) {
    let Some(Item::ArrayOfTables(conflicts)) = document.get_mut(MERGE_CONFLICT) else {
        return;
    };
    conflicts.retain(|conflict| {
        let field = |key| conflict.get(key).and_then(Item::as_str);
        let named = match (names, field(CONFLICT_NAME)) {
            (None, _) => true,
            (Some(names), Some(name)) => names.contains(&name),
            (Some(_), None) => false,
        };
        !(field(CONFLICT_SECTION) == Some(section) && named)
    });
    if conflicts.is_empty() {
        document.remove(MERGE_CONFLICT);
    }
}

/// Puts `value` as the entry of `key` in the section `path`, under the name the section holds
/// it by already (its name or a former one), and settles the conflicts kept on either name.
fn set_entry<S: Borrow<str>>(
    document: &mut DocumentMut,
    index: &DeclIndex,
    key: SettingKey,
    path: &[S],
    value: Value,
) -> Result<(), SettingsFileError> {
    let table =
        table_at(document.as_table_mut(), path, true).ok_or_else(|| value_error(index, key))?;
    let name = held_name(table, index, key).unwrap_or_else(|| String::from(index.name(key)));
    put_value(table, &name, value);
    settle_conflicts(
        document,
        &path.join("."),
        Some(&[name.as_str(), index.name(key)]),
    );
    Ok(())
}

/// Removes the entries of `key` from the section `path`, under any of its names, and settles
/// the conflicts kept on them.
fn remove_entry<S: Borrow<str>>(
    document: &mut DocumentMut,
    index: &DeclIndex,
    key: SettingKey,
    path: &[S],
) -> Result<(), SettingsFileError> {
    let former = match table_at(document.as_table_mut(), path, false) {
        Some(table) => remove_held(table, index, key),
        None => Vec::new(),
    };
    let mut names = vec![index.name(key)];
    names.extend(former.iter().map(String::as_str));
    settle_conflicts(document, &path.join("."), Some(&names));
    Ok(())
}

/// Sets the entry of `key` in the section `path` to `value` (`Some`), or removes it under any of
/// its names (`None`), and settles the conflicts kept on it: the one edit of a value, that of
/// `FileEdit::Set` and `FileEdit::Remove` and of a value of a file of the author
/// ([`author_values_text`]), applied borrowed.
fn edit_value<S: Borrow<str>>(
    document: &mut DocumentMut,
    values: &mut ValueReader<'_>,
    key: SettingKey,
    path: &[S],
    value: Option<&EntryValue>,
) -> Result<(), SettingsFileError> {
    let index = values.index();
    match value {
        Some(value) => {
            let value = toml_of(values, key, value)?;
            set_entry(document, index, key, path, value)
        }
        None => remove_entry(document, index, key, path),
    }
}

/// Refuses `edit` when the section it writes in is no table of `root`, the text as read
/// ([`refuse_inline`]). The removal of a profile takes any form away.
fn refuse_section(
    root: &Table,
    edit: &FileEdit,
    (tables, index): (&ProfileTables, &DeclIndex),
    lines: &LineIndex<'_>,
) -> Result<(), SettingsFileError> {
    match edit {
        FileEdit::Set { section, .. } | FileEdit::Remove { section, .. } => section
            .with_path((Some(tables), index), |path| {
                refuse_inline(root, path, lines)
            }),
        FileEdit::SetLimit { .. } | FileEdit::RemoveLimit { .. } => {
            refuse_inline(root, &[LIMITS], lines)
        }
        FileEdit::SetCondition { .. } | FileEdit::RemoveCondition { .. } => {
            refuse_inline(root, &[MATCH], lines)
        }
        FileEdit::SetOrder { .. } => refuse_inline(root, &[PLATFORMS], lines),
        FileEdit::SetProfileLinks { selector, name, .. } => {
            refuse_inline(root, &tables.path(index, *selector, name), lines)
        }
        FileEdit::RemoveProfile { .. } => Ok(()),
    }
}

/// Applies `edit` to `document`, its section checked ([`refuse_section`]), and settles the
/// conflicts kept on what it writes
/// (`001-socle-du-moteur-et-reglages/189-reglages-decision-014-validation.md`, point 3).
fn apply(
    document: &mut DocumentMut,
    edit: &FileEdit,
    values: &mut ValueReader<'_>,
    tables: &ProfileTables,
) -> Result<(), SettingsFileError> {
    let index = values.index();
    match edit {
        FileEdit::Set {
            section,
            key,
            value,
        } => {
            section.with_path((Some(tables), index), |path| {
                edit_value(document, values, *key, path, Some(value))
            })?;
        }
        FileEdit::Remove { section, key } => {
            section.with_path((Some(tables), index), |path| {
                edit_value(document, values, *key, path, None)
            })?;
        }
        FileEdit::SetLimit { key, min, max } => {
            let mut bounds = toml_edit::InlineTable::new();
            for (which, bound) in [(MIN, min), (MAX, max)] {
                if let Some(bound) = bound {
                    let bound = toml_of(values, *key, &EntryValue::Value(bound.clone()))?;
                    bounds.insert(which, bound);
                }
            }
            set_entry(document, index, *key, &[LIMITS], Value::InlineTable(bounds))?;
        }
        FileEdit::RemoveLimit { key } => {
            remove_entry(document, index, *key, &[LIMITS])?;
        }
        FileEdit::SetCondition { fact, test } => {
            let value = match test {
                ConditionTest::Equals(value) => fact_toml(value)
                    .ok_or_else(|| SettingsFileError::Value { name: fact.clone() })?,
                ConditionTest::Within { min, max } => {
                    let mut bounds = toml_edit::InlineTable::new();
                    for (which, bound) in [(MIN, min), (MAX, max)] {
                        if let Some(bound) = bound {
                            bounds.insert(which, number_toml(*bound));
                        }
                    }
                    Value::InlineTable(bounds)
                }
            };
            let table = table_at(document.as_table_mut(), &[MATCH], true)
                .ok_or_else(|| SettingsFileError::Value { name: fact.clone() })?;
            put_value(table, fact, value);
            settle_conflicts(document, MATCH, Some(&[fact]));
        }
        FileEdit::RemoveCondition { fact } => {
            if let Some(table) = table_at(document.as_table_mut(), &[MATCH], false) {
                table.remove(fact);
            }
            settle_conflicts(document, MATCH, Some(&[fact]));
        }
        FileEdit::SetOrder { order } => {
            let list: toml_edit::Array = order.iter().map(|name| name.as_str()).collect();
            let table = table_at(document.as_table_mut(), &[PLATFORMS], true).ok_or_else(|| {
                SettingsFileError::Value {
                    name: Box::from(PLATFORMS),
                }
            })?;
            put_value(table, ORDER, Value::Array(list));
            settle_conflicts(document, PLATFORMS, Some(&[ORDER]));
        }
        FileEdit::SetProfileLinks {
            selector,
            name,
            extends,
            after,
        } => {
            let path = tables.path(index, *selector, name);
            let table = table_at(document.as_table_mut(), &path, true).ok_or_else(|| {
                SettingsFileError::Value {
                    name: Box::from(index.name(*selector)),
                }
            })?;
            match extends {
                Some(parent) => put_value(table, EXTENDS, Value::from(parent.as_str())),
                None => {
                    table.remove(EXTENDS);
                }
            }
            if after.is_empty() {
                table.remove(AFTER);
            } else {
                let list: toml_edit::Array = after.iter().map(|name| name.as_str()).collect();
                put_value(table, AFTER, Value::Array(list));
            }
            settle_conflicts(document, &path.join("."), Some(&[EXTENDS, AFTER]));
        }
        FileEdit::RemoveProfile { selector, name } => {
            // Under every name of its selector, whatever its form (a table, an inline table, an
            // array of tables): a writing left would be read as the profile, or refused.
            let by_group = &tables.by_group;
            let names: Vec<&str> = selector_names(index, *selector)
                .filter(|key| names_selector(index, by_group, *selector, key))
                .collect();
            if let Some(selectors) = document.get_mut(PROFILES).and_then(Item::as_table_like_mut) {
                for key in &names {
                    if let Some(profiles) = selectors.get_mut(key).and_then(Item::as_table_like_mut)
                    {
                        profiles.remove(name.as_str());
                    }
                }
            }
            // The conflicts in the profile, and the one on the profile itself: kept when one
            // side did not hold it as a table, or by an earlier merge; under every name of its
            // selector.
            for key in selector_names(index, *selector) {
                settle_conflicts(document, &[PROFILES, key, name.as_str()].join("."), None);
                settle_conflicts(document, &[PROFILES, key].join("."), Some(&[name.as_str()]));
            }
        }
    }
    Ok(())
}

/// A fact value in TOML.
fn fact_toml(value: &FactValue) -> Option<Value> {
    Some(match value {
        FactValue::Bool(flag) => Value::from(*flag),
        FactValue::Unsigned(count) => Value::from(i64::try_from(*count).ok()?),
        FactValue::Float(number) => number_toml(*number),
        FactValue::Text(text) => Value::from(&**text),
        FactValue::Absent | FactValue::Levels(_) => return None,
    })
}

/// A number in TOML: its shortest text; `inf`, `-inf` and `nan` written by hand.
fn number_toml(number: f64) -> Value {
    let mut text = String::new();
    toml_float(number, FLOAT_64_BITS, &mut text);
    text.parse::<Value>()
        .unwrap_or_else(|_| Value::from(number))
}

/// Parses `text` for an edit, refusing a file of a newer engine.
pub(crate) fn editable(text: &str) -> Result<DocumentMut, SettingsFileError> {
    parsed(text).map(Document::into_mut)
}

/// Parses `text` for an edit, the places of its keys kept, refusing a file of a newer engine.
fn parsed(text: &str) -> Result<Document<&str>, SettingsFileError> {
    let document = Document::parse(text).map_err(|error| {
        if newer_format_in(text.as_bytes()) {
            return SettingsFileError::VersionTooNew;
        }
        let lines = LineIndex::new(text);
        SettingsFileError::Invalid(lines.error(
            codes::FILE_INVALID,
            span_of(error.span()),
            error.message(),
        ))
    })?;
    if document
        .as_table()
        .get(FORMAT_KEY)
        .and_then(Item::as_str)
        .is_some_and(|format| check_format(format) == FormatCheck::TooNew)
    {
        return Err(SettingsFileError::VersionTooNew);
    }
    Ok(document)
}

/// Edits the file of the author `text`: only the lines of the entries changed change, the
/// comments and the order of the author are kept.
pub fn edit_settings_file(
    text: &str,
    edits: &[FileEdit],
    index: &DeclIndex,
) -> Result<String, SettingsFileError> {
    let read = parsed(text)?;
    let lines = LineIndex::new(text);
    let tables = ProfileTables::resolve(read.as_table(), edits, index, &lines)?;
    for edit in edits {
        refuse_section(read.as_table(), edit, (&tables, index), &lines)?;
    }
    let mut document = read.into_mut();
    let mut values = ValueReader::new(index);
    for edit in edits {
        apply(&mut document, edit, &mut values, &tables)?;
    }
    Ok(document.to_string())
}

/// A new file of the author, in TOML 1.0: on its first line the directive of the schema
/// `directive` (a path relative to the file; none when `setting.schema_directive` is off),
/// then the format, then `edits`, the entries of each section sorted by name.
pub fn new_settings_file(
    directive: Option<&str>,
    edits: &[FileEdit],
    index: &DeclIndex,
) -> Result<String, SettingsFileError> {
    let mut document = new_document(directive);
    let mut sorted: Vec<&FileEdit> = edits.iter().collect();
    sorted.sort_by(|a, b| sort_name(index, a).cmp(sort_name(index, b)));
    let tables = ProfileTables::resolve(document.as_table(), edits, index, &LineIndex::new(""))?;
    let mut values = ValueReader::new(index);
    for edit in sorted {
        apply(&mut document, edit, &mut values, &tables)?;
    }
    Ok(new_file_text(&document))
}

/// The text of a file of the author that says what `source` holds: its values, its profiles, its
/// conditions, its limits and its order, in the form of a new file, without the directive of the
/// schema. What a reading of the file again keeps of the version it replaces.
pub(crate) fn author_source_text(
    source: &SourceSnapshot,
    index: &DeclIndex,
) -> Result<String, SettingsFileError> {
    let mut edits: Vec<FileEdit> = Vec::new();
    edits.extend(source.values.iter().map(|(key, entry)| FileEdit::Set {
        section: FileSection::of_value(index, *key),
        key: *key,
        value: entry.value.clone(),
    }));
    for profile in &source.profiles {
        edits.push(FileEdit::SetProfileLinks {
            selector: profile.selector,
            name: profile.name,
            extends: profile.extends,
            after: profile.after.clone(),
        });
        edits.extend(profile.values.iter().map(|entry| FileEdit::Set {
            section: FileSection::Profile {
                selector: profile.selector,
                name: profile.name,
            },
            key: entry.key,
            value: entry.value.clone(),
        }));
    }
    edits.extend(
        source
            .conditions
            .iter()
            .map(|condition| FileEdit::SetCondition {
                fact: condition.fact.clone(),
                test: condition.test.clone(),
            }),
    );
    edits.extend(source.limits.iter().map(|limit| FileEdit::SetLimit {
        key: limit.key,
        min: limit.min.clone(),
        max: limit.max.clone(),
    }));
    edits.extend(
        source
            .platform_order
            .as_ref()
            .map(|order| FileEdit::SetOrder {
                order: order.clone(),
            }),
    );
    new_settings_file(None, &edits, index)
}

/// The document of a new file of the author: the format, and on the first line the directive of
/// the schema `directive` when there is one.
fn new_document(directive: Option<&str>) -> DocumentMut {
    let mut document = DocumentMut::new();
    document.insert(FORMAT_KEY, toml_edit::value(FORMAT));
    if let Some(directive) = directive
        && let Some(mut format) = document.as_table_mut().key_mut(FORMAT_KEY)
    {
        format
            .leaf_decor_mut()
            .set_prefix(format!("{SCHEMA_DIRECTIVE}{directive}\n"));
    }
    document
}

/// The text of the new file `document`, which ends with a line break.
fn new_file_text(document: &DocumentMut) -> String {
    let mut text = document.to_string();
    if !text.ends_with('\n') {
        text.push('\n');
    }
    text
}

/// One value of a file of the author a call writes (`001-socle-du-moteur-et-reglages/230-reglages-decision-052-validation.md`,
/// point 6): a setting and the value posed, or `None` for its entry removed.
#[derive(Clone, PartialEq, Debug)]
pub struct AuthorValue {
    /// The setting.
    pub key: SettingKey,
    /// Its value; none: its entry removed, under any of its names.
    pub value: Option<EntryValue>,
}

/// What an absent file of the author becomes when values are written to it.
#[derive(Clone, Copy, Debug)]
pub enum NewAuthorFile<'a> {
    /// Refused: the file must exist (a platform file); `path` names it in the refusal.
    Refused {
        /// The file.
        path: &'a StoragePath,
    },
    /// Made, as a command makes a file of the author: the directive of its schema on its first
    /// line when `directive` (none for the file for all the projects), then the format.
    Made {
        /// The directive of the schema, a path relative to the file.
        directive: Option<&'a str>,
    },
}

/// The text of a file of the author once `values` are written to it, in the order of the call
/// (`001-socle-du-moteur-et-reglages/230-reglages-decision-052-validation.md`, point 6). The file `read`: each value posed in place
/// under the name the file holds it by (its name or a former one), its place, its spaces and the
/// comment at the end of its line kept, a new one at the end of its section, a removal under every
/// one of its names; the conflicts a merge kept on what is written settled. An absent file is
/// refused or made as `new_file` says, its sections sorted by name, a removal alone giving its
/// minimal file. `None` when the text is the one read: nothing to write. The section of each value
/// is read in its declaration: `[select]` for a selector, `[values]` otherwise. One parse of the
/// text, one write of it: no edit is made or copied.
pub fn author_values_text(
    read: Option<&str>,
    values: &[AuthorValue],
    new_file: NewAuthorFile<'_>,
    index: &DeclIndex,
) -> Result<Option<String>, SettingsFileError> {
    let mut reader = ValueReader::new(index);
    let edit = |document: &mut DocumentMut,
                reader: &mut ValueReader<'_>,
                value: &AuthorValue|
     -> Result<(), SettingsFileError> {
        FileSection::of_value(index, value.key).with_path((None, index), |path| {
            edit_value(document, reader, value.key, path, value.value.as_ref())
        })
    };
    match (read, new_file) {
        (Some(read), _) => {
            let document = parsed(read)?;
            let lines = LineIndex::new(read);
            for value in values {
                FileSection::of_value(index, value.key).with_path((None, index), |path| {
                    refuse_inline(document.as_table(), path, &lines)
                })?;
            }
            let mut document = document.into_mut();
            for value in values {
                edit(&mut document, &mut reader, value)?;
            }
            let text = document.to_string();
            Ok((text != read).then_some(text))
        }
        (None, NewAuthorFile::Refused { path }) => Err(SettingsFileError::not_found(path)),
        (None, NewAuthorFile::Made { directive }) => {
            let mut document = new_document(directive);
            let mut sorted: Vec<&AuthorValue> = values.iter().collect();
            sorted.sort_by(|a, b| index.name(a.key).cmp(index.name(b.key)));
            for value in sorted {
                edit(&mut document, &mut reader, value)?;
            }
            Ok(Some(new_file_text(&document)))
        }
    }
}

/// The name an edit is sorted by in a new file.
fn sort_name<'i>(index: &'i DeclIndex, edit: &'i FileEdit) -> &'i str {
    match edit {
        FileEdit::Set { key, .. }
        | FileEdit::Remove { key, .. }
        | FileEdit::SetLimit { key, .. }
        | FileEdit::RemoveLimit { key } => index.name(*key),
        FileEdit::SetCondition { fact, .. } | FileEdit::RemoveCondition { fact } => fact,
        FileEdit::SetOrder { .. }
        | FileEdit::SetProfileLinks { .. }
        | FileEdit::RemoveProfile { .. } => "",
    }
}

/// The path of the directive of the schema for a file at `file`, both paths relative to the
/// project: `../.t3dd/schema/settings.schema.json` for `settings/project.toml` and the schema
/// at `.t3dd/schema/settings.schema.json`, where `setting.schema.generate {path?}` writes it.
pub fn schema_directive(file: &str, schema: &str) -> String {
    let depth = file.trim_matches('/').matches('/').count();
    let mut path = "../".repeat(depth);
    path.push_str(schema.trim_start_matches('/'));
    path
}

/// The conflicts a merge kept in the file `text`: `setting.file.check` lists them, the CI
/// (`setting.strict_files`) refuses a file that keeps one.
pub fn merge_conflicts(text: &str) -> Result<Vec<MergeConflict>, SettingsFileError> {
    Ok(crate::file::merge::conflicts_of(&editable(text)?))
}

/// Migrates the file of the author `text`, in place: each entry under a former name renamed
/// at its place, its comments kept; each entry of a setting the engine no longer knows
/// dropped, with its value in the report; the entries of an absent module kept; the format
/// brought to the current one.
pub fn migrate_settings_file(
    text: &str,
    index: &DeclIndex,
) -> Result<(String, MigrationReport), SettingsFileError> {
    let mut document = editable(text)?;
    let mut report = MigrationReport::default();
    if let Some(Item::Value(format)) = document.get_mut(FORMAT_KEY) {
        let mut current = Value::from(FORMAT);
        *current.decor_mut() = format.decor().clone();
        *format = current;
    } else {
        // An old file without its format: the format first, the other keys of the root after.
        let root = document.as_table_mut();
        let others: Vec<(Key, Item)> = root
            .iter()
            .filter(|(_, item)| item.is_value())
            .filter_map(|(name, item)| Some((root.key(name)?.clone(), item.clone())))
            .collect();
        for (key, _) in &others {
            root.remove(key.get());
        }
        // A `format` that is no value (a table `[format]`) gives way to the format: what it
        // held is in the report, never dropped in silence.
        if let Some(former) = root.remove(FORMAT_KEY) {
            report.drop_entry(FORMAT_KEY, former.to_string().trim());
        }
        root.insert(FORMAT_KEY, toml_edit::value(FORMAT));
        for (key, item) in others {
            root.entry_format(&key).or_insert(item);
        }
    }
    let root = document.as_table_mut();
    for section in [VALUES, SELECT, LIMITS] {
        if let Some(table) = root.get_mut(section).and_then(Item::as_table_like_mut) {
            migrate_table(table, index, &[], &mut report);
        }
    }
    if let Some(selectors) = root.get_mut(PROFILES).and_then(Item::as_table_like_mut) {
        rename_selectors(selectors, index, &mut report);
        for (_, by_name) in selectors.iter_mut() {
            let Some(profiles) = by_name.as_table_like_mut() else {
                continue;
            };
            for (_, profile) in profiles.iter_mut() {
                if let Some(profile) = profile.as_table_like_mut() {
                    migrate_table(profile, index, &[EXTENDS, AFTER], &mut report);
                }
            }
        }
    }
    Ok((document.to_string(), report))
}

/// Migrates the entries of one table, its order kept, the keys in `skip` untouched.
fn migrate_table(
    table: &mut dyn TableLike,
    index: &DeclIndex,
    skip: &[&str],
    report: &mut MigrationReport,
) {
    let entries: Vec<(Key, Item)> = table
        .iter()
        .filter_map(|(name, item)| {
            let (key, _) = table.get_key_value(name)?;
            Some((key.clone(), item.clone()))
        })
        .collect();
    table.clear();
    let mut seen = t3dd_collections::FastSet::default();
    for (key, item) in entries {
        let name = key.get();
        if skip.contains(&name) {
            table.entry_format(&key).or_insert(item);
            continue;
        }
        let Some(kept) = report.record(index, name, &mut seen) else {
            // The text of the value, without its spaces and comments, only for what is
            // dropped.
            let written = match &item {
                Item::Value(value) => {
                    let mut bare = value.clone();
                    bare.decor_mut().clear();
                    bare.to_string()
                }
                other => other.to_string(),
            };
            report.drop_entry(name, written.trim());
            continue;
        };
        if &*kept == name {
            table.entry_format(&key).or_insert(item);
        } else {
            let renamed = Key::new(&*kept).with_leaf_decor(key.leaf_decor().clone());
            table.entry_format(&renamed).or_insert(item);
        }
    }
}

/// Renames, at their place, the tables `[profiles."<former name>"]` of a selector renamed
/// (`001-socle-du-moteur-et-reglages/189-reglages-decision-014-validation.md`, point 5). A table whose current name the file holds already, or another
/// table renamed before it, keeps its former name, said in the report: both read, nothing is
/// lost, whatever the order of the file.
fn rename_selectors(
    selectors: &mut dyn TableLike,
    index: &DeclIndex,
    report: &mut MigrationReport,
) {
    let renamed = |name: &str| match index.lookup(name) {
        Lookup::Found { key, renamed: true }
            if index.decl(key).is_some_and(|decl| decl.selects.is_some()) =>
        {
            Some(index.name(key))
        }
        _ => None,
    };
    if !selectors.iter().any(|(name, _)| renamed(name).is_some()) {
        return;
    }
    let entries: Vec<(Key, Item)> = selectors
        .iter()
        .filter_map(|(name, item)| Some((selectors.key(name)?.clone(), item.clone())))
        .collect();
    selectors.clear();
    let mut entries = entries.into_iter();
    while let Some((key, item)) = entries.next() {
        let Some(current) = renamed(key.get()) else {
            selectors.entry_format(&key).or_insert(item);
            continue;
        };
        let entry = RenamedEntry {
            from: Box::from(key.get()),
            to: Box::from(current),
        };
        // A table of the current name, never renamed itself, is in `selectors` once passed,
        // still in `entries` before.
        let taken = selectors.contains_key(current)
            || entries
                .as_slice()
                .iter()
                .any(|(held, _)| held.get() == current);
        if taken {
            report.left_unrenamed.push(entry);
            selectors.entry_format(&key).or_insert(item);
        } else {
            report.renamed.push(entry);
            let fresh = Key::new(current).with_leaf_decor(key.leaf_decor().clone());
            selectors.entry_format(&fresh).or_insert(item);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_directive_climbs_to_the_project() {
        let schema = ".t3dd/schema/settings.schema.json";
        assert_eq!(
            schema_directive(crate::PROJECT_FILE, schema),
            "../.t3dd/schema/settings.schema.json"
        );
        assert_eq!(
            schema_directive("settings/platforms/small.toml", "schemas/settings.json"),
            "../../schemas/settings.json"
        );
    }

    #[test]
    fn checks_refuse_dates_and_depth() {
        let Ok(document) = Document::parse("a = [[1]]\nb = 1979-05-27\nc = [1]") else {
            panic!("a document");
        };
        let root = document.as_table();
        let node = |name| root.get(name).and_then(Node::of);
        assert!(node("a").is_some_and(|node| node.check(1).is_err()));
        assert!(node("a").is_some_and(|node| node.check(2).is_ok()));
        assert!(node("b").is_some_and(|node| node.check(4).is_err()));
        assert!(node("c").is_some_and(|node| node.check(1).is_ok()));
    }

    /// The allocations `Node::check` makes for the entry `a` of `text`, at the depth `max_depth`,
    /// and what it gives.
    fn check_counted(text: &str, max_depth: usize) -> (Result<(), (TextSpan, &str)>, u64) {
        let Ok(document) = Document::parse(text) else {
            panic!("a document");
        };
        let Some(node) = document.as_table().get("a").and_then(Node::of) else {
            panic!("an entry `a`");
        };
        let mut checked = Ok(());
        let counted = t3dd_base::test_support::allocations_of!(|| checked = node.check(max_depth));
        (checked, counted)
    }

    /// The span of the first `piece` of `text`.
    fn span_in(text: &str, piece: &str) -> TextSpan {
        let Some(start) = text.find(piece) else {
            panic!("{piece} is in {text}");
        };
        TextSpan {
            start,
            end: start + piece.len(),
        }
    }

    #[test]
    fn checking_a_list_of_scalars_stacks_none_of_its_items() {
        const LONG: usize = 65_536;
        let long = format!("a = [{}]", vec!["0"; LONG].join(", "));
        let (checked, short_allocations) = check_counted("a = [0, 0]", 1);
        assert_eq!(checked, Ok(()));
        let (checked, long_allocations) = check_counted(&long, 1);
        assert_eq!(checked, Ok(()));
        // A scalar is judged in place: the items of a list cost nothing, however many.
        assert_eq!(
            long_allocations, short_allocations,
            "allocations of {LONG} items"
        );
        // A list of small vectors deeper than the setting holds: refused at the item at fault.
        let deep = "a = [[1, 2], [3, 4]]";
        assert_eq!(
            check_counted(deep, 1).0,
            Err((span_in(deep, "1"), "nested deeper than the setting holds"))
        );
        // A date in a list, at its own place.
        let dated = "a = [1, 1979-05-27]";
        assert_eq!(
            check_counted(dated, 4).0,
            Err((
                span_in(dated, "1979-05-27"),
                "a date is no value of a setting"
            ))
        );
        // Two faults in one value: the first in the order of the text is the one given.
        let both = "a = [[1], 1979-05-27]";
        assert_eq!(
            check_counted(both, 1).0,
            Err((span_in(both, "1"), "nested deeper than the setting holds"))
        );
    }
}
