//! The meaning of a value of a file (`docs/design/reglages.md` §3.11, step 2): the events of
//! its syntax go to the reader of the reflection (`ReflectReader`), on the declaration of its
//! setting, in a set of the setting's type made for the reading. Strict kinds, bounds, names
//! of variants and names interned are the reader's; this module only places the value in its
//! set and reads it back as a `SettingValue`. The same set, walked by `Reflect::visit`, gives
//! the text a file writes: what is written is what is read.

use core::fmt::Write as _;

use t3dd_base::ErrorCode;
use t3dd_collections::FastMap;
use t3dd_reflect::{
    Admitted, FieldDesc, NameRule, ReadError, Reflect, ReflectError, ReflectReader, TextSpan,
    TypeDesc, UnknownFields, ValueEvent,
};

use crate::codes;
use crate::decl::{FieldIndex, SettingDecl, SettingSetDecl, SettingSetValue};
use crate::file::AUTO;
use crate::file::text::{Plain, PlainVisitor};
use crate::index::{DeclIndex, SettingKey};
use crate::own::LIST_ITEMS_MOST;
use crate::registry::kind::{ScalarKind, SettingKind, Shape};
use crate::source::EntryValue;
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
    pub(crate) message: String,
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
}

/// A set made for the reading, and the defaults of the host it starts each value from.
struct ReadingSet {
    working: Box<dyn SettingSetValue>,
    defaults: Box<dyn SettingSetValue>,
}

impl<'i> ValueReader<'i> {
    pub(crate) fn new(index: &'i DeclIndex) -> Self {
        Self {
            index,
            sets: FastMap::default(),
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
        let address = core::ptr::from_ref(decl).addr();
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
    /// `span`; `None` within them. Only the value read is checked, against the bounds the list
    /// gives each of its items: a key refused before never refuses this one, and reading N keys
    /// costs N checks.
    fn keyed_bounds(
        &mut self,
        (set, key, decl): (&'static SettingSetDecl, SettingKey, &'static SettingDecl),
        (slot, kind): (usize, Option<SettingKind>),
        span: TextSpan,
        item: &'static TypeDesc,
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
        ))
    }

    /// Whether `key` is a selector: its entry goes in `select`.
    pub(crate) fn is_selector(&self, key: SettingKey) -> bool {
        self.locate(key)
            .is_some_and(|(_, _, decl)| decl.selects.is_some())
    }

    /// Puts the field of `key` back to the default of the host: a value read starts from
    /// it, never from another host nor from the value read before (amendment 14, point 10).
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

    /// Reads the value of `key` from `syntax`: the entry, or its errors, each at its place. A
    /// list of the value is refused at its first item past `max_list_items`
    /// (`setting.max_list_items`), while it is read.
    pub(crate) fn read(
        &mut self,
        key: SettingKey,
        syntax: &ValueSyntax<'_>,
        errors: &mut Vec<ValueError>,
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
        let before = errors.len();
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
                        errors.push(ValueError {
                            code: codes::WRONG_TYPE,
                            span: syntax.span,
                            message: String::from("a setting per key without its list of keys"),
                        });
                        return None;
                    };
                    let item_desc = item.type_desc();
                    (item, item_desc, &[])
                }
            };
        let mut reader = ReflectReader::new(reflected, UnknownFields::Refuse, NameRule::Intern)
            .with_list_cap(max_list_items);
        let cap = Some(max_list_items);
        let span = syntax.span;
        let mut feed = |event: ValueEvent<'_>, at: TextSpan| {
            if let Err(error) = reader.push(event, at) {
                errors.push(value_error(&error, root_desc, kind, cap));
            }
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
        drain(&mut reader, errors, root_desc, kind, cap);
        if let Err(error) = reader.finish() {
            let mut error = value_error(&error, root_desc, kind, cap);
            // A value left incomplete has no place of its own: the place of the value.
            if error.span == TextSpan::NONE {
                error.span = span;
            }
            errors.push(error);
        }
        if errors.len() > before {
            // `auto` refused for an optional setting: what it may have meant, the empty value,
            // and how it is written (amendment 19, point 45 (c)).
            // Not for a text, where `auto` is a text like another (point 48 (d)).
            if syntax.is_auto
                && kind.is_some_and(|kind| {
                    kind.shape == Shape::Optional && kind.scalar != ScalarKind::Text
                })
                && let Some(error) = errors.get_mut(before)
            {
                error.message.push_str(
                    "; `auto` is the rule of a derived default, which this setting has not: its \
                     empty value is written `{}` in a file of the author, `null` in JSON",
                );
            }
            return None;
        }
        // The bounds of a setting per key lie on its list of keys, never on the item read
        // alone: the value read is checked against them, and put back to its default when
        // refused, so that nothing of it stays in the set of the reading.
        if let Some(at) = slot
            && let Some(error) =
                self.keyed_bounds((set, key, decl), (as_index(at), kind), span, root_desc)
        {
            errors.push(error);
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
        if max == LIST_ITEMS_MOST {
            write!(
                out,
                "a list past {max} items, the most setting.max_list_items admits"
            )
        } else {
            write!(out, "a list past {max} items (setting.max_list_items)")
        }
    }
}

/// The further errors the reader holds after one it gave.
fn drain(
    reader: &mut ReflectReader<'_>,
    errors: &mut Vec<ValueError>,
    root: &'static TypeDesc,
    kind: Option<SettingKind>,
    cap: Option<u32>,
) {
    while let Some(error) = reader.next_error() {
        errors.push(value_error(&error, root, kind, cap));
    }
}

/// An error of the reader, in the codes of the domain `setting`. A list refused at the cap
/// `cap` of every list (`setting.max_list_items`) names the setting that caps it.
fn value_error(
    error: &ReadError,
    root: &'static TypeDesc,
    kind: Option<SettingKind>,
    cap: Option<u32>,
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
    let mut message = String::new();
    if error.write_with_names(root, &mut message).is_err() {
        // Writing into a `String` cannot fail; the plain form stays.
        message.clear();
        let _ = write!(message, "{error}");
    }
    // A list past the cap of every list says which setting to raise, as a command refusing
    // it does.
    if code == codes::LIST_TOO_LONG
        && let Some(cap) = cap
        && matches!(error.admitted, Admitted::Length(length) if length.max == cap)
    {
        let _ = write!(message, "; {}", ListCapText { max: cap });
    }
    // A text that is no key says the form of a key (amendment 19, point 45 (b)).
    if code == codes::WRONG_TYPE && kind.is_some_and(|kind| kind.scalar == ScalarKind::NameKey) {
        let _ = write!(
            message,
            "; a name key is a lowercase letter, then lowercase letters, digits and `_`, \
             {} bytes at most",
            t3dd_base::NAME_KEY_MAX_BYTES
        );
    }
    ValueError {
        code,
        span: error.span,
        message,
    }
}

#[cfg(test)]
mod tests {
    use t3dd_base::{HostKind, HostProfile};

    use super::*;
    use crate::index::Lookup;
    use crate::registry::SettingsBuilder;

    #[test]
    fn a_value_starts_from_the_default_of_the_host_never_from_the_last_one() {
        let builder = SettingsBuilder::new(&[], HostKind::Game, HostProfile::ShippedGame);
        let index = builder.decl_index();
        let Lookup::Found { key, .. } = index.lookup("setting.max_text_bytes") else {
            panic!("the registry declares its own settings");
        };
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
        let max_list_items = crate::own::RegistrySettings::default().max_list_items;
        assert_eq!(
            reader.read(key, &syntax, &mut errors, max_list_items),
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
