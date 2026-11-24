//! The one reader of values of the format, for what the document reads again from a text it
//! keeps: a value with an unknown field to put back into it, a kept block whose texts are
//! checked. The text is read into the tree of values of the format (`ValueTree`), then walked
//! by key and by rank along the descriptors of the reflection. Its buffers are kept from one
//! reading to the next.

use t3dd_reflect::{FieldDesc, TypeDesc, TypeKind, ValueKind, VariantDesc};

use crate::format::syntax::events::{DriveMode, Driver};
use crate::format::syntax::scalars::write_key;
use crate::format::syntax::value::{Children, NodeKind, ROOT, ValueTree, WalkFrame, to_u32};

/// What the walk of a value expects at a node.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Level {
    /// A value of this type, of this kind, its items of that kind (a field refines the kind
    /// of its type: a key of text is a text).
    Value(&'static TypeDesc, ValueKind, ValueKind),
    /// The table of the named fields of a variant.
    Fields(&'static VariantDesc),
    /// The fields by rank of a variant: one written as that field, more as a list.
    Ranked(&'static VariantDesc),
}

impl Level {
    /// The level of a value of the field `field`.
    pub(crate) fn of_field(field: &FieldDesc) -> Self {
        Self::Value(field.type_desc(), field.value_kind, field.item_kind)
    }

    /// The level of the fields of the variant `variant`: by rank, or by name.
    pub(crate) fn of_variant(variant: &'static VariantDesc) -> Self {
        if variant
            .fields
            .first()
            .is_some_and(|first| first.name == "0")
        {
            Self::Ranked(variant)
        } else {
            Self::Fields(variant)
        }
    }
}

/// A value inside another: its node, the step that leads to it (the rank of its field, of
/// its variant, of its item), its level, and whether its own key names it (a field, a
/// variant) rather than being an item or the value itself.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Inner {
    pub(crate) node: u32,
    pub(crate) step: u32,
    pub(crate) level: Level,
    pub(crate) keyed: bool,
}

/// How the values inside a node are found.
#[derive(Clone, Copy, Debug)]
enum Shape {
    /// None inside.
    Nothing,
    /// The node itself, at this level: a wrapper, one field by rank.
    Itself(Level),
    /// The fields of a structure, by their names or former names.
    Struct(&'static TypeDesc),
    /// The variant of an enumeration, by its name or former names.
    Enum(&'static TypeDesc),
    /// The named fields of a variant, by their names or former names.
    Fields(&'static VariantDesc),
    /// Items of a list, each a field by rank.
    ByRank(&'static [FieldDesc]),
    /// Items of a list, each of this type and kind.
    Items(&'static TypeDesc, ValueKind),
}

/// The values inside a node, in the order of the text.
pub(crate) struct InnerValues<'r> {
    tree: &'r ValueTree,
    node: u32,
    shape: Shape,
    children: Children<'r>,
    rank: u32,
}

impl Iterator for InnerValues<'_> {
    type Item = Inner;

    fn next(&mut self) -> Option<Inner> {
        if let Shape::Itself(level) = self.shape {
            self.shape = Shape::Nothing;
            return Some(Inner {
                node: self.node,
                step: 0,
                level,
                keyed: false,
            });
        }
        loop {
            let child = self.children.next()?;
            let rank = self.rank;
            self.rank += 1;
            let key = self.tree.key(child);
            let keyed = |step: Option<usize>, level: &dyn Fn(usize) -> Option<Level>| {
                let step = step?;
                Some(Inner {
                    node: child,
                    step: to_u32(step),
                    level: level(step)?,
                    keyed: true,
                })
            };
            let found = match self.shape {
                Shape::Nothing | Shape::Itself(_) => return None,
                Shape::Struct(desc) => keyed(desc.field_rank(key), &|step| {
                    desc.fields.get(step).map(Level::of_field)
                }),
                Shape::Enum(desc) => keyed(desc.variant_rank(key), &|step| {
                    desc.variants.get(step).map(Level::of_variant)
                }),
                Shape::Fields(variant) => keyed(variant.field_rank(key), &|step| {
                    variant.fields.get(step).map(Level::of_field)
                }),
                Shape::ByRank(fields) => {
                    let field = fields.get(rank as usize)?;
                    Some(Inner {
                        node: child,
                        step: rank,
                        level: Level::of_field(field),
                        keyed: false,
                    })
                }
                Shape::Items(item, items) => Some(Inner {
                    node: child,
                    step: rank,
                    level: Level::Value(item, items, items),
                    keyed: false,
                }),
            };
            if found.is_some() {
                return found;
            }
        }
    }
}

/// The reader, its buffers kept.
#[derive(Debug, Default)]
pub(crate) struct ValueReader {
    pub(crate) tree: ValueTree,
    parser: Driver,
    line: String,
    walk: Vec<WalkFrame>,
}

impl ValueReader {
    /// Reads `text`, a whole TOML document, into the tree; whether it reads.
    pub(crate) fn read(&mut self, text: &str) -> bool {
        self.tree.clear();
        self.tree.build_into(ROOT);
        self.parser
            .run(text, 0, DriveMode::Full, &mut self.tree)
            .is_none()
            && self.tree.error().is_none()
    }

    /// Reads the value `value` under the key `v` of the root; its node.
    pub(crate) fn read_value(&mut self, value: &str) -> Option<u32> {
        let mut line = core::mem::take(&mut self.line);
        line.clear();
        line.push_str("v = ");
        line.push_str(value);
        let read = self.read(&line);
        self.line = line;
        if !read {
            return None;
        }
        self.tree.find(ROOT, "v")
    }

    /// Adds the entry `name = text` to the table `table`; whether it reads.
    pub(crate) fn add_entry(&mut self, table: u32, name: &str, text: &str) -> bool {
        let mut line = core::mem::take(&mut self.line);
        line.clear();
        write_key(name, &mut line);
        line.push_str(" = ");
        line.push_str(text);
        self.tree.build_into(table);
        let read = self
            .parser
            .run(&line, 0, DriveMode::Full, &mut self.tree)
            .is_none()
            && self.tree.error().is_none();
        self.line = line;
        read
    }

    /// Writes the value of `node` in canonical text, as the value of a field of a block.
    pub(crate) fn write(&mut self, node: u32, out: &mut String) {
        self.tree.write_value(node, true, &mut self.walk, out);
    }

    /// The values inside `node` of `level`, in the order of the text; an optional value
    /// takes no step.
    pub(crate) fn inner(&self, node: u32, level: Level) -> InnerValues<'_> {
        let list = self.tree.kind(node) == NodeKind::List;
        let shape = match Self::skip_optional(level) {
            Level::Value(desc, _, items) => match desc.kind {
                TypeKind::Struct => Shape::Struct(desc),
                TypeKind::Tuple if desc.is_wrapper() => {
                    desc.fields.first().map_or(Shape::Nothing, |field| {
                        Shape::Itself(Level::of_field(field))
                    })
                }
                TypeKind::Tuple if list => Shape::ByRank(desc.fields),
                TypeKind::Enum => Shape::Enum(desc),
                TypeKind::Opaque if list => desc
                    .fields
                    .first()
                    .map_or(Shape::Nothing, |item| Shape::Items(item.type_desc(), items)),
                TypeKind::Tuple | TypeKind::Opaque => Shape::Nothing,
            },
            Level::Fields(variant) => Shape::Fields(variant),
            Level::Ranked(variant) => match variant.fields {
                [one] => Shape::Itself(Level::of_field(one)),
                fields if list => Shape::ByRank(fields),
                _ => Shape::Nothing,
            },
        };
        InnerValues {
            tree: &self.tree,
            node,
            shape,
            children: self.tree.children(node),
            rank: 0,
        }
    }

    /// The node and the level the step `step` leads to from `node` of `level`.
    pub(crate) fn enter(&self, node: u32, level: Level, step: u32) -> Option<(u32, Level)> {
        self.inner(node, level)
            .find(|inner| inner.step == step)
            .map(|inner| (inner.node, inner.level))
    }

    /// The level of the value an optional value holds, as its node: an optional value takes
    /// no step. Told by the kind of its type: the kind of a level is that of what it holds.
    pub(crate) fn skip_optional(level: Level) -> Level {
        let mut level = level;
        while let Level::Value(desc, _, items) = level
            && desc.value_kind == ValueKind::Optional
        {
            let Some(item) = desc.fields.first() else {
                break;
            };
            level = Level::Value(item.type_desc(), items, items);
        }
        level
    }
}
