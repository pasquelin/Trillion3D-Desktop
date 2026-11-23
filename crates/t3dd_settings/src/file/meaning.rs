//! The meaning of a value of a file (`docs/design/reglages.md` §3.11, step 2): the events of
//! its syntax go to the reader of the reflection (`ReflectReader`), on the declaration of its
//! setting, in a set of the setting's type made for the reading. Strict kinds, bounds, names
//! of variants and names interned are the reader's; this module only places the value in its
//! set and reads it back as a `SettingValue`. The same set, walked by `Reflect::visit`, gives
//! the text a file writes: what is written is what is read.

use core::fmt::Write as _;

use t3dd_base::{ErrorCode, HostKind, HostProfile};
use t3dd_collections::FastMap;
use t3dd_reflect::{
    FieldDesc, NameRule, ReadError, Reflect, ReflectError, ReflectReader, TextSpan, TypeDesc,
    TypeKind, UnknownFields, ValueEvent, ValueKind,
};

use crate::codes;
use crate::decl::{DefaultContext, FieldIndex, SettingDecl, SettingSetDecl, SettingSetValue};
use crate::file::text::{Plain, PlainVisitor};
use crate::index::{DeclIndex, SettingKey};
use crate::registry::kind::{ScalarKind, SettingKind, Shape};
use crate::source::EntryValue;
use crate::value::SettingValue;

/// The text an entry gives for the rule of a derived default (§3.3, `machine`).
pub(crate) const AUTO: &str = "auto";

/// What the sets made for the reading are made for: their defaults are never read, only
/// written over, so any host does.
const READING_CONTEXT: DefaultContext = DefaultContext {
    host: HostKind::Tool,
    profile: HostProfile::Development,
};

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
    /// address of its static declaration: no lookup by name.
    sets: FastMap<usize, Box<dyn SettingSetValue>>,
    /// The deepest value of the index, once computed.
    depth: Option<usize>,
}

impl<'i> ValueReader<'i> {
    pub(crate) fn new(index: &'i DeclIndex) -> Self {
        Self {
            index,
            sets: FastMap::default(),
            depth: None,
        }
    }

    /// The index read.
    pub(crate) fn index(&self) -> &'i DeclIndex {
        self.index
    }

    /// The set made for `decl`.
    fn set_of(&mut self, decl: &'static SettingSetDecl) -> &mut dyn SettingSetValue {
        let address = core::ptr::from_ref(decl).addr();
        &mut **self
            .sets
            .entry(address)
            .or_insert_with(|| (decl.new_default)(&READING_CONTEXT))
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
        let mut desc: &'static TypeDesc = self.set_of(set).type_desc();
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

    /// Whether `key` is a selector: its entry goes in `select`.
    pub(crate) fn is_selector(&self, key: SettingKey) -> bool {
        self.locate(key)
            .is_some_and(|(_, _, decl)| decl.selects.is_some())
    }

    /// The deepest value any setting of the index holds, in nested tables and lists:
    /// computed once from the descriptors of the reflection.
    pub(crate) fn max_value_depth(&mut self) -> usize {
        if let Some(depth) = self.depth {
            return depth;
        }
        let mut deepest = 0;
        for at in 0..self.index.len() {
            let Ok(number) = u32::try_from(at) else {
                break;
            };
            let key = SettingKey(number);
            let Some(field) = self.field_desc(key) else {
                continue;
            };
            let mut depth = type_depth(field.type_desc(), 0);
            // A key of a setting per key holds one item of its list.
            if self.index.key_slot(key).is_some() {
                depth = depth.saturating_sub(1);
            }
            deepest = deepest.max(depth);
        }
        self.depth = Some(deepest);
        deepest
    }

    /// Reads the value of `key` from `syntax`: the entry, or its errors, each at its place.
    pub(crate) fn read(
        &mut self,
        key: SettingKey,
        syntax: &ValueSyntax<'_>,
        errors: &mut Vec<ValueError>,
    ) -> Option<EntryValue> {
        let (set, field, decl) = self.locate(key)?;
        if syntax.is_auto && decl.default.is_derived() {
            return Some(EntryValue::Auto);
        }
        let kind = self.kind(key);
        let empty = syntax.is_empty_table && kind.is_some_and(|kind| kind.shape == Shape::Optional);
        let slot = self.index.key_slot(key);
        let path = decl.path;
        let target = self.set_of(set);
        let before = errors.len();
        let root_desc = target.type_desc();
        match slot {
            None => {
                let reflected: &mut dyn Reflect = &mut *target;
                let mut reader =
                    ReflectReader::new(reflected, UnknownFields::Refuse, NameRule::Intern);
                let mut desc = root_desc;
                let span = syntax.span;
                let mut feed = |event: ValueEvent<'_>, at: TextSpan| {
                    if let Err(error) = reader.push(event, at) {
                        errors.push(value_error(&error, root_desc, kind));
                    }
                };
                let mut depth = 0;
                for rank in path {
                    let Some(found) = desc.fields.get(*rank as usize) else {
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
                drain(&mut reader, errors, root_desc, kind);
                if let Err(error) = reader.finish() {
                    errors.push(value_error(&error, root_desc, kind));
                }
            }
            Some(slot) => {
                let slot = slot as usize;
                let Some(item) = keyed_item(target, path, slot) else {
                    errors.push(ValueError {
                        code: codes::WRONG_TYPE,
                        span: syntax.span,
                        message: String::from("a setting per key without its list of keys"),
                    });
                    return None;
                };
                let item_desc = item.type_desc();
                let mut reader = ReflectReader::new(item, UnknownFields::Refuse, NameRule::Intern);
                let mut feed = |event: ValueEvent<'_>, at: TextSpan| {
                    if let Err(error) = reader.push(event, at) {
                        errors.push(value_error(&error, item_desc, kind));
                    }
                };
                (syntax.emit)(&mut feed);
                drop(feed);
                drain(&mut reader, errors, item_desc, kind);
                if let Err(error) = reader.finish() {
                    errors.push(value_error(&error, item_desc, kind));
                }
            }
        }
        if errors.len() > before {
            return None;
        }
        let target = self.set_of(set);
        let value = match slot {
            None => target.read(field),
            Some(slot) => target.read_keyed(field, slot as usize),
        };
        Some(EntryValue::Value(value))
    }

    /// The plain form of `value` for `key`, as a file writes it; `None` when the setting does
    /// not hold it.
    pub(crate) fn plain(&mut self, key: SettingKey, value: &SettingValue) -> Option<Plain> {
        let (set, field, decl) = self.locate(key)?;
        let slot = self.index.key_slot(key);
        let target = self.set_of(set);
        match slot {
            None => target.write(field, value).ok()?,
            Some(slot) => target.write_keyed(field, slot as usize, value).ok()?,
        }
        let mut leaf: &dyn Reflect = &*target;
        for rank in decl.path {
            leaf = leaf.field(*rank as usize)?;
        }
        if let Some(slot) = slot {
            leaf = leaf.field(slot as usize)?;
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
        at = at.field_mut(*rank as usize)?;
    }
    if at.item_count() <= slot {
        at.resize_items(slot + 1).ok()?;
    }
    at.field_mut(slot)
}

/// The further errors the reader holds after one it gave.
fn drain(
    reader: &mut ReflectReader<'_>,
    errors: &mut Vec<ValueError>,
    root: &'static TypeDesc,
    kind: Option<SettingKind>,
) {
    while let Some(error) = reader.next_error() {
        errors.push(value_error(&error, root, kind));
    }
}

/// An error of the reader, in the codes of the domain `setting`.
fn value_error(
    error: &ReadError,
    root: &'static TypeDesc,
    kind: Option<SettingKind>,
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
    ValueError {
        code,
        span: error.span,
        message,
    }
}

/// How deep a value of `desc` nests tables and lists. `guard` stops a type that would hold
/// itself (none of the admitted types does).
fn type_depth(desc: &'static TypeDesc, guard: usize) -> usize {
    if guard > t3dd_base::FIELD_PATH_BYTES {
        return guard;
    }
    let fields_depth = |fields: &'static [FieldDesc]| {
        fields
            .iter()
            .map(|field| type_depth(field.type_desc(), guard + 1))
            .max()
            .unwrap_or(0)
    };
    match (desc.kind, desc.value_kind) {
        (_, ValueKind::Optional) => desc
            .item()
            .map_or(0, |item| type_depth(item.type_desc(), guard + 1)),
        (_, ValueKind::List { .. }) => {
            1 + desc
                .item()
                .map_or(0, |item| type_depth(item.type_desc(), guard + 1))
        }
        (_, ValueKind::WorldPosition) => 1,
        (TypeKind::Enum, _) => desc
            .variants
            .iter()
            .map(|variant| {
                if variant.fields.is_empty() {
                    0
                } else if variant.is_wrapper() {
                    1 + fields_depth(variant.fields)
                } else {
                    2 + fields_depth(variant.fields)
                }
            })
            .max()
            .unwrap_or(0),
        (TypeKind::Struct | TypeKind::Tuple, _) if desc.is_wrapper() => fields_depth(desc.fields),
        (TypeKind::Struct | TypeKind::Tuple, _) => 1 + fields_depth(desc.fields),
        (TypeKind::Opaque, _) => 0,
    }
}
