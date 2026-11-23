//! The one reader of values of the format, for what the document reads again from a text it
//! keeps: a value with an unknown field to put back into it, a kept block whose texts are
//! checked. The text is read into the tree of values of the format (`ValueTree`), then walked
//! by key and by rank along the descriptors of the reflection. Its buffers are kept from one
//! reading to the next.

use t3dd_reflect::{FieldDesc, TypeDesc, TypeKind, ValueKind, VariantDesc};

use crate::format::syntax::events::{DriveMode, Driver};
use crate::format::syntax::scalars::write_key;
use crate::format::syntax::value::{NONE, NodeKind, ROOT, ValueTree, WalkFrame};

/// What the walk of a value expects at a node.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Level {
    /// A value of this type, of this kind, its items of that kind (a field refines the kind
    /// of its type: a key of text is a text).
    Value(&'static TypeDesc, ValueKind, ValueKind),
    /// The table of the named fields of a variant.
    Fields(&'static [FieldDesc]),
    /// The fields by rank of a variant: one written as that field, more as a list.
    Ranked(&'static [FieldDesc]),
}

impl Level {
    /// The level of a value of the field `field`.
    pub(crate) fn of_field(field: &FieldDesc) -> Self {
        Self::Value(field.type_desc(), field.value_kind, field.item_kind)
    }

    /// The level of the fields of the variant `variant`: by rank, or by name.
    pub(crate) fn of_variant(variant: &VariantDesc) -> Self {
        if variant
            .fields
            .first()
            .is_some_and(|first| first.name == "0")
        {
            Self::Ranked(variant.fields)
        } else {
            Self::Fields(variant.fields)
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

    /// The node and the level the step `step` leads to from `node` of `level`; an optional
    /// value takes no step (`skip_optional` first).
    pub(crate) fn enter(&self, node: u32, level: Level, step: u32) -> Option<(u32, Level)> {
        let step = step as usize;
        match level {
            Level::Value(desc, _, items) => match desc.kind {
                TypeKind::Struct => {
                    let field = desc.fields.get(step)?;
                    Some((self.tree.find(node, field.name)?, Level::of_field(field)))
                }
                TypeKind::Tuple if desc.is_wrapper() => {
                    let field = desc.fields.first()?;
                    (step == 0).then_some((node, Level::of_field(field)))
                }
                TypeKind::Tuple => {
                    let field = desc.fields.get(step)?;
                    Some((self.item(node, step)?, Level::of_field(field)))
                }
                TypeKind::Enum => {
                    let variant = desc.variants.get(step)?;
                    let inner = self.tree.find(node, variant.name)?;
                    Some((inner, Level::of_variant(variant)))
                }
                TypeKind::Opaque => {
                    let item = desc.fields.first()?;
                    let level = Level::Value(item.type_desc(), items, items);
                    Some((self.item(node, step)?, level))
                }
            },
            Level::Fields(fields) => {
                let field = fields.get(step)?;
                Some((self.tree.find(node, field.name)?, Level::of_field(field)))
            }
            Level::Ranked(fields) => {
                let field = fields.get(step)?;
                let found = if fields.len() == 1 {
                    (step == 0).then_some(node)?
                } else {
                    self.item(node, step)?
                };
                Some((found, Level::of_field(field)))
            }
        }
    }

    /// The level of the value an optional value holds, as its node: an optional value takes
    /// no step.
    pub(crate) fn skip_optional(level: Level) -> Level {
        let mut level = level;
        while let Level::Value(desc, ValueKind::Optional, items) = level {
            let Some(item) = desc.fields.first() else {
                break;
            };
            level = Level::Value(item.type_desc(), items, items);
        }
        level
    }

    /// The item `rank` of the list `node`.
    fn item(&self, node: u32, rank: usize) -> Option<u32> {
        if self.tree.kind(node) != NodeKind::List {
            return None;
        }
        self.tree
            .children(node)
            .nth(rank)
            .filter(|&item| item != NONE)
    }
}
