//! The translation of the events of the syntax into the events of the value reader of the
//! reflection (`ReflectReader`), one component table at a time; and, on the way, the
//! references to entities: the file writes the identity of the object referred to, the world
//! holds a handle, and the caller says which (`EntityIds`). To know which text is a reference,
//! the translation follows the descriptors of the type being read, but only for a type that
//! holds a reference somewhere: any other type pays nothing for it.

use t3dd_base::{RAW_HANDLE_TEXT_BYTES, RawHandle, StableId};
use t3dd_reflect::{FieldDesc, TypeDesc, TypeKind, ValueEvent, ValueKind, VariantDesc};

use crate::format::syntax::SyntaxEvent;

/// The handles of the objects of a document in the world being filled, and back.
pub trait EntityIds {
    /// The handle of the object `id`; `None` when the world holds none for it, and the
    /// reference is then refused by the reader (`scene.value_invalid`).
    fn handle_of(&mut self, id: StableId) -> Option<RawHandle>;
    /// The identity of the object whose entity is `handle`; `None` when the document holds
    /// none, and the value cannot be written.
    fn id_of(&self, handle: RawHandle) -> Option<StableId>;
}

/// No entity: a document read without a world (a tool, a check).
#[derive(Clone, Copy, Debug, Default)]
pub struct NoEntities;

impl EntityIds for NoEntities {
    fn handle_of(&mut self, _id: StableId) -> Option<RawHandle> {
        None
    }

    fn id_of(&self, _handle: RawHandle) -> Option<StableId> {
        None
    }
}

/// What the next value is, as far as the descriptors say.
#[derive(Clone, Copy, Debug)]
enum Expect {
    /// A value of this type.
    Value(&'static TypeDesc),
    /// A list of these fields, by rank (a tuple, a variant of fields by rank).
    Ranked(&'static [FieldDesc]),
    /// A table of the fields of this variant, by name.
    Named(&'static VariantDesc),
    /// Nothing known: not followed.
    Unknown,
}

/// A table or a list being read.
#[derive(Clone, Copy, Debug)]
enum Frame {
    /// A table of the named fields of a structure.
    Fields(&'static TypeDesc),
    /// A table of the named fields of a variant.
    VariantFields(&'static VariantDesc),
    /// The table of an enumeration: one key, the name of its variant.
    Variants(&'static TypeDesc),
    /// A list of fields by rank; the next rank.
    Ranked(&'static [FieldDesc], usize),
    /// A list of items of one type.
    Items(&'static TypeDesc),
    /// Not followed.
    Unknown,
}

/// The translation of one component: the descriptors followed, the handle written.
#[derive(Default)]
pub(crate) struct Translator {
    frames: Vec<Frame>,
    pending: Option<Expect>,
    follow: bool,
    handle: [u8; RAW_HANDLE_TEXT_BYTES],
}

impl Translator {
    /// Begins a component of type `root`; `follow` when the type holds a reference.
    pub(crate) fn begin(&mut self, root: &'static TypeDesc, follow: bool) {
        self.frames.clear();
        self.follow = follow;
        self.pending = Some(Expect::Value(root));
    }

    /// Translates one event and hands it to `push`.
    pub(crate) fn translate<R>(
        &mut self,
        event: SyntaxEvent<'_>,
        entities: &mut dyn EntityIds,
        push: impl FnOnce(ValueEvent<'_>) -> R,
    ) -> R {
        if !self.follow {
            return push(plain(event));
        }
        match event {
            SyntaxEvent::TableStart | SyntaxEvent::DottedTable => {
                let frame = match self.next_expect() {
                    Expect::Value(desc) => match unwrap(desc).kind {
                        TypeKind::Struct => Frame::Fields(unwrap(desc)),
                        TypeKind::Enum => Frame::Variants(unwrap(desc)),
                        _ => Frame::Unknown,
                    },
                    Expect::Named(variant) => Frame::VariantFields(variant),
                    Expect::Ranked(_) | Expect::Unknown => Frame::Unknown,
                };
                self.frames.push(frame);
            }
            SyntaxEvent::ListStart => {
                let frame = match self.next_expect() {
                    Expect::Value(desc) => {
                        let desc = unwrap(desc);
                        match (desc.kind, desc.value_kind) {
                            (TypeKind::Tuple, _) => Frame::Ranked(desc.fields, 0),
                            (_, ValueKind::List { .. }) => desc
                                .item()
                                .map_or(Frame::Unknown, |item| Frame::Items(item.type_desc())),
                            _ => Frame::Unknown,
                        }
                    }
                    Expect::Ranked(fields) => Frame::Ranked(fields, 0),
                    Expect::Named(_) | Expect::Unknown => Frame::Unknown,
                };
                self.frames.push(frame);
            }
            SyntaxEvent::TableEnd | SyntaxEvent::ListEnd => {
                self.frames.pop();
            }
            SyntaxEvent::Key(key) => {
                let field = match self.frames.last() {
                    Some(Frame::Fields(desc)) => {
                        desc.field_rank(key).and_then(|rank| desc.fields.get(rank))
                    }
                    Some(Frame::VariantFields(variant)) => variant
                        .field_rank(key)
                        .and_then(|rank| variant.fields.get(rank)),
                    _ => None,
                };
                self.pending = Some(match (field, self.frames.last()) {
                    (Some(field), _) => Expect::Value(field.type_desc()),
                    (None, Some(Frame::Variants(desc))) => variant_expect(desc, key),
                    (None, _) => Expect::Unknown,
                });
            }
            SyntaxEvent::Text(text) => {
                if let Expect::Value(desc) = self.next_expect()
                    && unwrap(desc).value_kind == ValueKind::EntityHandle
                    && let Ok(id) = StableId::parse(text)
                    && let Some(handle) = entities.handle_of(id)
                {
                    let len = handle.write_text(&mut self.handle);
                    let text = core::str::from_utf8(self.handle.get(..len).unwrap_or_default())
                        .unwrap_or_default();
                    return push(ValueEvent::Text(text));
                }
            }
            SyntaxEvent::Int(_)
            | SyntaxEvent::Float(_)
            | SyntaxEvent::Bool(_)
            | SyntaxEvent::DateTime(_) => {
                self.next_expect();
            }
        }
        push(plain(event))
    }

    /// What the next value is: the item of the list on top, or the value of the last key.
    fn next_expect(&mut self) -> Expect {
        match self.frames.last_mut() {
            Some(Frame::Items(item)) => Expect::Value(item),
            Some(Frame::Ranked(fields, next)) => {
                let expect = fields
                    .get(*next)
                    .map_or(Expect::Unknown, |field| Expect::Value(field.type_desc()));
                *next += 1;
                expect
            }
            Some(Frame::Unknown) if self.pending.is_none() => Expect::Unknown,
            _ => self.pending.take().unwrap_or(Expect::Unknown),
        }
    }
}

/// The event of the reflection for an event of the syntax; a date is read as its text.
pub(crate) fn plain(event: SyntaxEvent<'_>) -> ValueEvent<'_> {
    match event {
        SyntaxEvent::TableStart | SyntaxEvent::DottedTable => ValueEvent::TableStart,
        SyntaxEvent::TableEnd => ValueEvent::TableEnd,
        SyntaxEvent::Key(key) => ValueEvent::Key(key),
        SyntaxEvent::ListStart => ValueEvent::ListStart,
        SyntaxEvent::ListEnd => ValueEvent::ListEnd,
        SyntaxEvent::Int(value) => ValueEvent::Int(value),
        SyntaxEvent::Float(value) => ValueEvent::Float(value),
        SyntaxEvent::Bool(value) => ValueEvent::Bool(value),
        SyntaxEvent::Text(text) | SyntaxEvent::DateTime(text) => ValueEvent::Text(text),
    }
}

/// The type a value of `desc` is read as: through the wrappers and the optional values,
/// whose shape is that of what they hold.
fn unwrap(mut desc: &'static TypeDesc) -> &'static TypeDesc {
    loop {
        let inner = match (desc.kind, desc.value_kind) {
            (TypeKind::Tuple, _) if desc.is_wrapper() => desc.fields.first(),
            (_, ValueKind::Optional) => desc.item(),
            _ => None,
        };
        match inner {
            Some(field) => desc = field.type_desc(),
            None => return desc,
        }
    }
}

/// What the value of the variant `name` of `desc` is.
fn variant_expect(desc: &'static TypeDesc, name: &str) -> Expect {
    let Some(variant) = desc
        .variant_rank(name)
        .and_then(|rank| desc.variants.get(rank))
    else {
        return Expect::Unknown;
    };
    match (variant.kind, variant.fields) {
        (_, []) => Expect::Unknown,
        (TypeKind::Tuple, [only]) => Expect::Value(only.type_desc()),
        (TypeKind::Tuple, fields) => Expect::Ranked(fields),
        _ => Expect::Named(variant),
    }
}

/// Whether a value of `root` may hold a reference to an entity, at any depth: every type it
/// reaches visited once (`seen`, a buffer kept by the caller), so that a type holding itself
/// ends the search.
pub(crate) fn holds_entities(root: &'static TypeDesc, seen: &mut Vec<&'static TypeDesc>) -> bool {
    seen.clear();
    seen.push(root);
    let mut at = 0;
    while let Some(&desc) = seen.get(at) {
        at += 1;
        if desc.value_kind == ValueKind::EntityHandle {
            return true;
        }
        let fields = desc
            .fields
            .iter()
            .chain(desc.variants.iter().flat_map(|variant| variant.fields));
        for field in fields {
            if field.value_kind == ValueKind::EntityHandle
                || field.item_kind == ValueKind::EntityHandle
            {
                return true;
            }
            let inner = field.type_desc();
            if !seen.iter().any(|known| core::ptr::eq(*known, inner)) {
                seen.push(inner);
            }
        }
    }
    false
}
