//! The meaning of a value of a file (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/168-reglages-les-fichiers.md` §3.11, step 2): the events of
//! its syntax go to the reader of the reflection (`ReflectReader`), on the declaration of its
//! setting, in a set of the setting's type made for the reading. Strict kinds, bounds, names
//! of variants and names interned are the reader's; this module only places the value in its
//! set and reads it back as a `SettingValue`. The same set, walked by `Reflect::visit`, gives
//! the text a file writes: what is written is what is read.

use core::fmt::Write as _;

use t3dd_base::{ErrorCode, FieldPath};
use t3dd_collections::FastMap;
use t3dd_reflect::{
    Admitted, FieldDesc, NameRule, ReadError, ReaderStacks, Reflect, ReflectError, ReflectReader,
    TextSpan, TypeDesc, UnknownFields, ValueEvent,
};

use crate::codes;
use crate::decl::{FieldIndex, SettingDecl, SettingSetDecl, SettingSetValue};
use crate::file::text::{Plain, PlainVisitor};
use crate::file::{AUTO, LineIndex};
use crate::index::{DeclIndex, SettingKey};
use crate::own::{LIST_ITEMS_MOST, RegistrySettings};
use crate::registry::kind::{ScalarKind, SettingKind, Shape};
use crate::source::{ElementFault, EntryValue, FileError};
use crate::value::SettingValue;

/// The index a rank of a path or a slot of a key gives: a `u32` holds in a `usize` on every
/// target the engine runs on; past it, an index no field has, which every read refuses.
fn as_index(rank: u32) -> usize {
    usize::try_from(rank).unwrap_or(usize::MAX)
}

/// What receives the events of a value, each with its span: the reader of the reflection.
pub(crate) type EventSink<'s> = dyn FnMut(ValueEvent<'_>, TextSpan) + 's;

/// An error of the meaning of one value.
#[derive(Clone, PartialEq, Debug)]
pub(crate) struct ValueError {
    /// The code of the domain `setting`.
    pub(crate) code: ErrorCode,
    /// Where in the text.
    pub(crate) span: TextSpan,
    /// What, with the path of the field and what it admits.
    pub(crate) message: Box<str>,
}

/// How the syntax of a value is given to the reader.
pub(crate) struct ValueSyntax<'e> {
    /// The span of the whole value.
    pub(crate) span: TextSpan,
    /// The value is the text `auto`.
    pub(crate) is_auto: bool,
    /// The value is an empty table: the empty value of an optional setting in TOML.
    pub(crate) is_empty_table: bool,
    /// Gives the events of the value, in order.
    pub(crate) emit: &'e dyn Fn(&mut EventSink<'_>),
}

/// Reads and writes the values of the settings of one index.
pub(crate) struct ValueReader<'i> {
    index: &'i DeclIndex,
    /// One set per declaration met, made once for the reading and the writing, found by the
    /// address of its static declaration: no lookup by name. Each with the defaults of the
    /// host, untouched: a value read starts from them, never from the value read before.
    sets: FastMap<usize, ReadingSet>,
    /// The sorts of the faults at items of the value being read, kept from one value to the
    /// next so that reading allocates them once.
    sorts: Vec<(FaultSort, usize)>,
    /// The stacks of the reader of the reflection, lent to the reader of each value and kept
    /// from one value to the next: once the first values have grown them, a reading allocates
    /// nothing for them.
    stacks: ReaderStacks,
    /// Where the text of each fault is written, emptied for each: the fault receives an exact
    /// copy, one allocation per text.
    text: String,
}

/// A set made for the reading, and the defaults of the host it starts each value from.
struct ReadingSet {
    working: Box<dyn SettingSetValue>,
    defaults: Box<dyn SettingSetValue>,
}

impl<'i> ValueReader<'i> {
    /// A reader that keeps no memory of its readings: what writes values, or reads a few.
    pub(crate) fn new(index: &'i DeclIndex) -> Self {
        Self::keeping_at_most(index, 0)
    }

    /// The reader of a file or of a command line: keeps from one value to the next the memory
    /// `own` admits (`setting.reader_kept_bytes`).
    pub(crate) fn of_many(index: &'i DeclIndex, own: &RegistrySettings) -> Self {
        let most = usize::try_from(own.reader_kept_bytes).unwrap_or(usize::MAX);
        Self::keeping_at_most(index, most)
    }

    fn keeping_at_most(index: &'i DeclIndex, most_kept_bytes: usize) -> Self {
        Self {
            index,
            sets: FastMap::default(),
            sorts: Vec::new(),
            stacks: ReaderStacks::keeping_at_most(most_kept_bytes),
            text: String::new(),
        }
    }

    /// The index read.
    pub(crate) fn index(&self) -> &'i DeclIndex {
        self.index
    }

    /// The set made for `decl`, with the defaults of the host of the index; none for an
    /// index that no builder made.
    fn reading_set(&mut self, decl: &'static SettingSetDecl) -> Option<&mut ReadingSet> {
        let host = self.index.host()?;
        let address = decl.address();
        Some(self.sets.entry(address).or_insert_with(|| ReadingSet {
            working: (decl.new_default)(&host),
            defaults: (decl.new_default)(&host),
        }))
    }

    /// The working set of `decl`.
    fn set_of(&mut self, decl: &'static SettingSetDecl) -> Option<&mut dyn SettingSetValue> {
        self.reading_set(decl).map(|set| &mut *set.working)
    }

    /// The declaration of `key`, its set and its field.
    fn locate(
        &self,
        key: SettingKey,
    ) -> Option<(&'static SettingSetDecl, FieldIndex, &'static SettingDecl)> {
        let (set, field) = self.index.location(key)?;
        let decl = set.settings.get(field.index())?;
        Some((set, field, decl))
    }

    /// The descriptor of the field of `key` in its set.
    fn field_desc(&mut self, key: SettingKey) -> Option<&'static FieldDesc> {
        let (set, _, decl) = self.locate(key)?;
        let mut desc: &'static TypeDesc = self.set_of(set)?.type_desc();
        let mut field = None;
        for rank in decl.path {
            let found = desc.fields.get(usize::try_from(*rank).ok()?)?;
            desc = found.type_desc();
            field = Some(found);
        }
        field
    }

    /// What `key` holds; for a setting per key, what each key holds.
    pub(crate) fn kind(&mut self, key: SettingKey) -> Option<SettingKind> {
        let field = self.field_desc(key)?;
        if self.index.key_slot(key).is_some() {
            let item = field.type_desc().item()?;
            return SettingKind::of_field(item);
        }
        SettingKind::of_field(field)
    }

    /// The refusal of the value just read at `slot` for the setting per key `key`, declared by
    /// `decl` in `set` and holding `kind`, when it lies out of the bounds of its list, at
    /// `span`, its text written in `text`; `None` within them. Only the value read is checked,
    /// against the bounds the list gives each of its items: a key refused before never refuses
    /// this one, and reading N keys costs N checks.
    fn keyed_bounds(
        &mut self,
        (set, key, decl): (&'static SettingSetDecl, SettingKey, &'static SettingDecl),
        (slot, kind): (usize, Option<SettingKind>),
        span: TextSpan,
        item: &'static TypeDesc,
        text: &mut String,
    ) -> Option<ValueError> {
        let field = self.field_desc(key)?;
        let range = field.range?;
        let mut list: &dyn Reflect = self.set_of(set)?;
        for rank in decl.path {
            list = list.field(usize::try_from(*rank).ok()?)?;
        }
        let error = t3dd_reflect::check_bounds(field, list.field(slot)?).err()?;
        Some(value_error(
            &ReadError {
                error,
                path: t3dd_reflect::FieldPath::EMPTY,
                span,
                admitted: Admitted::Range(range),
            },
            item,
            kind,
            None,
            text,
        ))
    }

    /// Whether `key` is a selector: its entry goes in `select`.
    pub(crate) fn is_selector(&self, key: SettingKey) -> bool {
        self.locate(key)
            .is_some_and(|(_, _, decl)| decl.selects.is_some())
    }

    /// Puts the field of `key` back to the default of the host: a value read starts from
    /// it, never from another host nor from the value read before (`001-socle-du-moteur-et-reglages/189-reglages-decision-014-validation.md`, point 10).
    fn start_from_default(
        &mut self,
        set: &'static SettingSetDecl,
        field: FieldIndex,
        slot: Option<u32>,
    ) -> Option<()> {
        let reading = self.reading_set(set)?;
        match slot {
            None => {
                let default = reading.defaults.read(field);
                reading.working.write(field, &default).ok()
            }
            Some(slot) => {
                let default = reading.defaults.read_keyed(field, as_index(slot));
                reading
                    .working
                    .write_keyed(field, as_index(slot), &default)
                    .ok()
            }
        }
    }

    /// Reads the value of `key` from `syntax`, a part of the text `lines` indexes: the entry,
    /// or its errors, each at its place, in `errors`. A list of the value is refused at its first
    /// item past `max_list_items` (`setting.max_list_items`), while it is read. The faults of a
    /// list are kept compact: the first of each sort with its text, each further one of the same
    /// sort as its item and its place, beside it (`FileError::further`), without a text.
    pub(crate) fn read(
        &mut self,
        key: SettingKey,
        syntax: &ValueSyntax<'_>,
        (errors, lines): (&mut Vec<FileError>, &LineIndex<'_>),
        max_list_items: u32,
    ) -> Option<EntryValue> {
        let mut sorts = core::mem::take(&mut self.sorts);
        sorts.clear();
        let mut stacks = core::mem::replace(&mut self.stacks, ReaderStacks::keeping_at_most(0));
        let mut text = core::mem::take(&mut self.text);
        let faults = Faults {
            before: errors.len(),
            errors,
            sorts: &mut sorts,
            text: &mut text,
            lines,
            key,
        };
        let read = self.read_into(key, syntax, faults, &mut stacks, max_list_items);
        self.text = text;
        self.stacks = stacks;
        self.sorts = sorts;
        read
    }

    /// `read`, its faults kept by `faults`, its reader working in `stacks`.
    fn read_into(
        &mut self,
        key: SettingKey,
        syntax: &ValueSyntax<'_>,
        mut faults: Faults<'_, '_>,
        stacks: &mut ReaderStacks,
        max_list_items: u32,
    ) -> Option<EntryValue> {
        let (set, field, decl) = self.locate(key)?;
        if syntax.is_auto && decl.default.is_derived() {
            return Some(EntryValue::Auto);
        }
        let kind = self.kind(key);
        let empty = syntax.is_empty_table && kind.is_some_and(|kind| kind.shape == Shape::Optional);
        let slot = self.index.key_slot(key);
        let path = decl.path;
        self.start_from_default(set, field, slot)?;
        let target = self.set_of(set)?;
        // The value read: the set, entered by the path of the field; for a setting per key,
        // the item of its key, entered directly.
        let (reflected, root_desc, prefix): (&mut dyn Reflect, &'static TypeDesc, &[u32]) =
            match slot {
                None => {
                    let root_desc = target.type_desc();
                    let reflected: &mut dyn Reflect = target;
                    (reflected, root_desc, path)
                }
                Some(slot) => {
                    let Some(item) = keyed_item(target, path, as_index(slot)) else {
                        faults.push(ValueError {
                            code: codes::WRONG_TYPE,
                            span: syntax.span,
                            message: Box::from("a setting per key without its list of keys"),
                        });
                        return None;
                    };
                    let item_desc = item.type_desc();
                    (item, item_desc, &[])
                }
            };
        // The rank of an item of a list is the step of the path after the field.
        let item_step = kind
            .is_some_and(|kind| kind.shape == Shape::List)
            .then_some(prefix.len());
        let reading = Reading {
            root: root_desc,
            kind,
            cap: max_list_items,
            item_step,
        };
        let mut reader =
            ReflectReader::reusing(reflected, UnknownFields::Refuse, NameRule::Intern, stacks)
                .with_list_cap(max_list_items);
        let span = syntax.span;
        let mut items = ItemCount::inside(item_step);
        let mut feed = |event: ValueEvent<'_>, at: TextSpan| {
            let item = items.meet(event);
            reader.push_keeping_errors(event, at, &mut |error| {
                faults.keep(reading, &error, item);
            });
        };
        let mut desc = root_desc;
        let mut depth = 0;
        for rank in prefix {
            let Some(found) = desc.fields.get(as_index(*rank)) else {
                break;
            };
            feed(ValueEvent::TableStart, span);
            feed(ValueEvent::Key(found.name), span);
            desc = found.type_desc();
            depth += 1;
        }
        if empty {
            feed(ValueEvent::Null, span);
        } else {
            (syntax.emit)(&mut feed);
        }
        for _ in 0..depth {
            feed(ValueEvent::TableEnd, span);
        }
        drop(feed);
        while let Some(error) = reader.next_error() {
            faults.keep(reading, &error, None);
        }
        if let Err(mut error) = reader.finish() {
            // A value left incomplete has no place of its own: the place of the value.
            if error.span == TextSpan::NONE {
                error.span = span;
            }
            faults.keep(reading, &error, None);
        }
        if faults.any() {
            // `auto` refused for an optional setting: what it may have meant, the empty value, and
            // how it is written
            // (`001-socle-du-moteur-et-reglages/194-reglages-decision-019-2-reglages-amendement-19-suite-2.md`,
            // point 45 (c)). Not for a text, where `auto` is a text like another (point 48 (d)).
            if syntax.is_auto
                && kind.is_some_and(|kind| {
                    kind.shape == Shape::Optional && kind.scalar != ScalarKind::Text
                })
            {
                faults.complete_first(
                    "; `auto` is the rule of a derived default, which this setting has not: \
                     its empty value is written `{}` in a file of the author, `null` in JSON",
                );
            }
            return None;
        }
        // The bounds of a setting per key lie on its list of keys, never on the item read
        // alone: the value read is checked against them, and put back to its default when
        // refused, so that nothing of it stays in the set of the reading.
        if let Some(at) = slot
            && let Some(error) = self.keyed_bounds(
                (set, key, decl),
                (as_index(at), kind),
                span,
                root_desc,
                faults.text,
            )
        {
            faults.push(error);
            self.start_from_default(set, field, slot);
            return None;
        }
        let target = self.set_of(set)?;
        let value = match slot {
            None => target.read(field),
            Some(slot) => target.read_keyed(field, as_index(slot)),
        };
        Some(EntryValue::Value(value))
    }

    /// The plain form of `value` for `key`, as a file writes it; `None` when the setting does
    /// not hold it.
    pub(crate) fn plain(&mut self, key: SettingKey, value: &SettingValue) -> Option<Plain> {
        let (set, field, decl) = self.locate(key)?;
        let slot = self.index.key_slot(key);
        let target = self.set_of(set)?;
        match slot {
            None => target.write(field, value).ok()?,
            Some(slot) => target.write_keyed(field, as_index(slot), value).ok()?,
        }
        let mut leaf: &dyn Reflect = &*target;
        for rank in decl.path {
            leaf = leaf.field(as_index(*rank))?;
        }
        if let Some(slot) = slot {
            leaf = leaf.field(as_index(slot))?;
        }
        let mut visitor = PlainVisitor::default();
        leaf.visit(&mut visitor);
        visitor.finish()
    }

    /// The plain form of an entry: `auto`, or its value.
    pub(crate) fn plain_entry(&mut self, key: SettingKey, value: &EntryValue) -> Option<Plain> {
        match value {
            EntryValue::Auto => Some(Plain::Text(String::from(AUTO))),
            EntryValue::Value(value) => self.plain(key, value),
        }
    }
}

/// The item of rank `slot` of the setting per key at `path` in `set`, the list grown to hold
/// it.
fn keyed_item<'s>(
    set: &'s mut dyn SettingSetValue,
    path: &[u32],
    slot: usize,
) -> Option<&'s mut dyn Reflect> {
    let mut at: &mut dyn Reflect = set;
    for rank in path {
        at = at.field_mut(as_index(*rank))?;
    }
    if at.item_count() <= slot {
        at.resize_items(slot + 1).ok()?;
    }
    at.field_mut(slot)
}

/// The text of a list refused at the cap of every list, `max` items: the one writing of it,
/// for a value read and for a write a command refuses. At the most the cap admits, it says
/// so: raising it would not help.
pub(crate) struct ListCapText {
    /// The cap the list passed.
    pub(crate) max: u32,
}

impl core::fmt::Display for ListCapText {
    fn fmt(&self, out: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let max = self.max;
        let setting = RegistrySettings::MAX_LIST_ITEMS_NAME;
        if max == LIST_ITEMS_MOST {
            write!(out, "a list past {max} items, the most {setting} admits")
        } else {
            write!(out, "a list past {max} items ({setting})")
        }
    }
}

/// The sort of a fault at an item of a list: its error, what is admitted, and the path under
/// the item. Two faults of one sort differ by their item and their place alone.
#[derive(Clone, Copy, PartialEq)]
struct FaultSort {
    error: ReflectError,
    admitted: Admitted,
    under: FieldPath,
}

/// What the faults of a value are read against, once the value is entered.
#[derive(Clone, Copy)]
struct Reading {
    /// The type the paths start from.
    root: &'static TypeDesc,
    /// What the setting holds.
    kind: Option<SettingKind>,
    /// The cap of every list of the reading.
    cap: u32,
    /// The step of a path that is the rank of an item, for a setting that holds a list.
    item_step: Option<usize>,
}

/// The faults of the value of one entry, kept compact (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/168-reglages-les-fichiers.md` §3.11): the
/// first fault of each sort in a `FileError` of its own, its text written; each further fault of
/// the same sort, at another item, only its item and its place, in the `further` of that first
/// one. An entry has at most one `FileError` per sort, a count its declaration bounds, never the
/// count of its items; no text is written for a further fault while the value is read.
struct Faults<'f, 'l> {
    errors: &'f mut Vec<FileError>,
    /// The first error of this entry in `errors`.
    before: usize,
    /// Each sort met at an item, with the rank of its `FileError` in `errors`.
    sorts: &'f mut Vec<(FaultSort, usize)>,
    /// Where the text of each fault is written, emptied for each.
    text: &'f mut String,
    lines: &'f LineIndex<'l>,
    key: SettingKey,
}

impl Faults<'_, '_> {
    /// Whether the entry has an error.
    fn any(&self) -> bool {
        self.errors.len() > self.before
    }

    /// Adds `more` to the text of the first error of the entry, when it has one: the whole
    /// text written in the working text, its copy taken in one allocation.
    fn complete_first(&mut self, more: &str) {
        if let Some(first) = self.errors.get_mut(self.before) {
            self.text.clear();
            self.text.push_str(&first.message);
            self.text.push_str(more);
            first.message = Box::from(self.text.as_str());
        }
    }

    /// Keeps `error`, a fault in its own `FileError`, at no item.
    fn push(&mut self, error: ValueError) {
        let kept = self
            .lines
            .entry_error(self.key, error.code, error.span, error.message);
        self.errors.push(kept);
    }

    /// Keeps the fault of the reader `error`, met while reading the item of rank `item` of the
    /// list of the setting when it is one, judged against `reading`: beside the first fault of
    /// its sort when it is at that item and one was kept, in a `FileError` of its own otherwise.
    fn keep(&mut self, reading: Reading, error: &ReadError, item: Option<u32>) {
        // At an item when its path goes into it: the cap of every list is refused at the
        // list, not at an item.
        let mut steps = error.path.steps();
        let item = reading
            .item_step
            .and_then(|step| steps.nth(step))
            .and(item)
            .map(|rank| (rank, path_of(steps)));
        let mut named = *error;
        if let Some((rank, under)) = item {
            let sort = FaultSort {
                error: error.error,
                admitted: error.admitted,
                under,
            };
            if let Some(&(_, at)) = self.sorts.iter().find(|(held, _)| *held == sort)
                && let Some(first) = self.errors.get_mut(at)
            {
                first.further.push(ElementFault {
                    rank,
                    at: self.lines.at(error.span),
                });
                return;
            }
            self.sorts.push((sort, self.errors.len()));
            // The path names the item by its rank in the list given: the reader names the
            // place the item would take, which refused items before it leave lower.
            if let Some(step) = reading.item_step {
                named.path = path_of(
                    error
                        .path
                        .steps()
                        .take(step)
                        .chain([rank])
                        .chain(under.steps()),
                );
            }
        }
        let error = value_error(
            &named,
            reading.root,
            reading.kind,
            Some(reading.cap),
            self.text,
        );
        self.push(error);
        if let (Some((rank, _)), Some(kept)) = (item, self.errors.last_mut()) {
            kept.element = Some(rank);
        }
    }
}

/// The path of the ranks `steps` gives, marked truncated past what a path holds.
fn path_of(steps: impl Iterator<Item = u32>) -> FieldPath {
    let mut path = FieldPath::EMPTY;
    for step in steps {
        if path.push(step).is_err() {
            path.mark_truncated();
            break;
        }
    }
    path
}

/// The rank, in the list of a setting, of the item each event of its value is in: the list
/// read is entered at `inside` levels of tables and lists; each value that begins there is an
/// item.
struct ItemCount {
    inside: Option<usize>,
    depth: usize,
    next: u32,
}

impl ItemCount {
    /// The count of the items of a list entered at `inside` levels; none counted without it.
    fn inside(item_step: Option<usize>) -> Self {
        Self {
            inside: item_step.map(|step| step + 1),
            depth: 0,
            next: 0,
        }
    }

    /// The rank of the item `event` is in, if it is in one.
    fn meet(&mut self, event: ValueEvent<'_>) -> Option<u32> {
        let inside = self.inside?;
        let at = self.depth;
        if event.opens() {
            self.depth += 1;
        } else if event.closes() {
            self.depth = self.depth.saturating_sub(1);
        }
        if at == inside && event.begins_value() {
            self.next = self.next.saturating_add(1);
        }
        // The end of the list itself is no item's.
        (at > inside || (at == inside && event.begins_value())).then(|| self.next.saturating_sub(1))
    }
}

/// An error of the reader, in the codes of the domain `setting`. A list refused at the cap
/// `cap` of every list (`setting.max_list_items`) names the setting that caps it. Its text is
/// written in `text`, emptied first, and the error takes an exact copy of it: one allocation.
fn value_error(
    error: &ReadError,
    root: &'static TypeDesc,
    kind: Option<SettingKind>,
    cap: Option<u32>,
    text: &mut String,
) -> ValueError {
    let choice = kind.is_some_and(|kind| {
        matches!(
            kind.scalar,
            ScalarKind::Choice { .. } | ScalarKind::ColorSpace
        )
    });
    let list = kind.is_some_and(|kind| kind.shape == Shape::List);
    let code = match error.error {
        ReflectError::OutOfRange | ReflectError::TooShort => codes::OUT_OF_RANGE,
        ReflectError::TooLong if list => codes::LIST_TOO_LONG,
        ReflectError::TooLong => codes::TEXT_TOO_LONG,
        ReflectError::NoSuchField | ReflectError::TextInvalid if choice => codes::NOT_IN_CHOICES,
        ReflectError::TypeMismatch
        | ReflectError::NoSuchField
        | ReflectError::TextInvalid
        | ReflectError::PatternMismatch => codes::WRONG_TYPE,
        _ => codes::FILE_INVALID,
    };
    text.clear();
    if error.write_with_names(root, text).is_err() {
        // Writing into a `String` cannot fail; the plain form stays.
        text.clear();
        let _ = write!(text, "{error}");
    }
    // A list past the cap of every list says which setting to raise, as a command refusing
    // it does.
    if code == codes::LIST_TOO_LONG
        && let Some(cap) = cap
        && matches!(error.admitted, Admitted::Length(length) if length.max == cap)
    {
        let _ = write!(text, "; {}", ListCapText { max: cap });
    }
    // A text that is no key says the form of a key
    // (`001-socle-du-moteur-et-reglages/194-reglages-decision-019-2-reglages-amendement-19-suite-2.md`,
    // point 45 (b)).
    if code == codes::WRONG_TYPE && kind.is_some_and(|kind| kind.scalar == ScalarKind::NameKey) {
        let _ = write!(
            text,
            "; a name key is a lowercase letter, then lowercase letters, digits and `_`, \
             {} bytes at most",
            t3dd_base::NAME_KEY_MAX_BYTES
        );
    }
    ValueError {
        code,
        span: error.span,
        message: Box::from(text.as_str()),
    }
}

#[cfg(test)]
mod tests {
    use t3dd_base::{HostKind, HostProfile};

    use super::*;
    use crate::index::Lookup;
    use crate::registry::SettingsBuilder;

    /// The key of the largest text a file may hold, a setting the registry declares itself.
    #[track_caller]
    fn text_limit_key(index: &DeclIndex) -> SettingKey {
        let Lookup::Found { key, .. } = index.lookup(crate::RegistrySettings::MAX_TEXT_BYTES_NAME)
        else {
            panic!("the registry declares its own settings");
        };
        key
    }

    #[test]
    fn a_value_starts_from_the_default_of_the_host_never_from_the_last_one() {
        let builder = SettingsBuilder::new(&[], HostKind::Game, HostProfile::ShippedGame);
        let index = builder.decl_index();
        let key = text_limit_key(index);
        let Some((set, field)) = index.location(key) else {
            panic!("a declared setting has a place");
        };
        let mut reader = ValueReader::new(index);
        let emit = |out: &mut EventSink<'_>| out(ValueEvent::Int(100), TextSpan::NONE);
        let syntax = ValueSyntax {
            span: TextSpan::NONE,
            is_auto: false,
            is_empty_table: false,
            emit: &emit,
        };
        let mut errors = Vec::new();
        let lines = LineIndex::new("100");
        let max_list_items = crate::own::RegistrySettings::default().max_list_items;
        assert_eq!(
            reader.read(key, &syntax, (&mut errors, &lines), max_list_items),
            Some(EntryValue::Value(SettingValue::Unsigned(100)))
        );
        // The next reading of the field starts from the default of this host, 4096.
        assert_eq!(reader.start_from_default(set, field, None), Some(()));
        assert_eq!(
            reader.set_of(set).map(|working| working.read(field)),
            Some(SettingValue::Unsigned(4_096))
        );
        // An index no builder made has no host: nothing is read from a guess.
        let lonely = DeclIndex::default();
        let mut reader = ValueReader::new(&lonely);
        assert!(reader.set_of(set).is_none());
    }

    #[test]
    fn a_warm_value_reader_allocates_only_the_text_of_a_fault() {
        let builder = SettingsBuilder::new(&[], HostKind::Game, HostProfile::ShippedGame);
        let index = builder.decl_index();
        let key = text_limit_key(index);
        let syntax = |emit: &'static dyn Fn(&mut EventSink<'_>)| ValueSyntax {
            span: TextSpan::NONE,
            is_auto: false,
            is_empty_table: false,
            emit,
        };
        // Within the bounds of the setting, then under them.
        let admitted = syntax(&|out| out(ValueEvent::Int(100), TextSpan::NONE));
        let refused = syntax(&|out| out(ValueEvent::Int(1), TextSpan::NONE));
        let mut reader = ValueReader::of_many(index, &RegistrySettings::default());
        // One table of the lines for the four readings: it is made at the first place asked.
        let lines = LineIndex::new("100\n1");
        let mut errors = Vec::with_capacity(1);
        let cap = crate::own::RegistrySettings::default().max_list_items;
        // Warmed by a first value of each: the set of the reading, the stacks of the reader.
        assert!(
            reader
                .read(key, &admitted, (&mut errors, &lines), cap)
                .is_some()
        );
        assert!(
            reader
                .read(key, &refused, (&mut errors, &lines), cap)
                .is_none()
        );
        errors.clear();
        let mut read = None;
        let counted = t3dd_base::test_support::allocations_of!(|| {
            read = reader.read(key, &admitted, (&mut errors, &lines), cap);
        });
        assert_eq!(read, Some(EntryValue::Value(SettingValue::Unsigned(100))));
        assert_eq!(counted, 0, "allocations of a value admitted");
        let counted = allocation_counter::measure(|| {
            read = reader.read(key, &refused, (&mut errors, &lines), cap);
        });
        assert_eq!(read, None);
        let [error] = errors.as_slice() else {
            panic!("one error: {errors:?}");
        };
        assert_eq!(error.code, codes::OUT_OF_RANGE);
        // Its text alone, allocated once at its own length: the reader of the reflection
        // allocates nothing more for a number out of the bounds of a setting.
        assert_eq!(
            (counted.count_total, counted.bytes_total),
            (1, u64::try_from(error.message.len()).unwrap_or(u64::MAX)),
            "allocations and bytes of a value refused: {}",
            error.message
        );
    }

    #[test]
    fn the_memory_kept_between_values_is_that_of_the_setting() {
        let builder = SettingsBuilder::new(&[], HostKind::Game, HostProfile::ShippedGame);
        let index = builder.decl_index();
        let key = text_limit_key(index);
        let syntax = ValueSyntax {
            span: TextSpan::NONE,
            is_auto: false,
            is_empty_table: false,
            emit: &|out| out(ValueEvent::Int(100), TextSpan::NONE),
        };
        let lines = LineIndex::new("100");
        let mut errors = Vec::new();
        let default = RegistrySettings::default();
        let none = RegistrySettings {
            reader_kept_bytes: 0,
            ..RegistrySettings::default()
        };
        for (own, keeps) in [(&default, true), (&none, false)] {
            let mut reader = ValueReader::of_many(index, own);
            let read = reader.read(key, &syntax, (&mut errors, &lines), own.max_list_items);
            assert_eq!(read, Some(EntryValue::Value(SettingValue::Unsigned(100))));
            assert_eq!(reader.stacks.kept_bytes() > 0, keeps);
        }
    }

    #[test]
    fn the_cap_message_names_the_most_when_it_reads_at_it() {
        // At a cap resolved, the setting to raise.
        assert_eq!(
            ListCapText { max: 1_024 }.to_string(),
            "a list past 1024 items (setting.max_list_items)"
        );
        // At the most the cap admits, that raising it would not help.
        assert_eq!(
            ListCapText {
                max: LIST_ITEMS_MOST
            }
            .to_string(),
            "a list past 1048576 items, the most setting.max_list_items admits"
        );
    }
}
