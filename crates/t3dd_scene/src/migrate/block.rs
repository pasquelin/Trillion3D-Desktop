//! The value of a block before it becomes the Rust type (docs/design/scene.md §3.5): ordered
//! tables, lists and scalars, which a migration step reads and changes. The old shape no
//! longer exists in the code; the step works on this value, never on the type.

use crate::format::syntax::events::{DriveMode, Driver};
use crate::format::syntax::read::{VERSION_SEPARATOR, component_key};
use crate::format::syntax::scalars::{write_i64, write_key};
use crate::format::syntax::value::{NodeKind, ValueTree};
use crate::migrate::step::{MigrationError, ValueOp};

/// The value of one block (one component of one object), to change in place.
pub struct BlockValue<'t> {
    pub(crate) tree: &'t mut ValueTree,
    pub(crate) node: u32,
}

impl<'t> BlockValue<'t> {
    pub(crate) fn new(tree: &'t mut ValueTree, node: u32) -> Self {
        Self { tree, node }
    }

    fn child(&self, field: &str) -> Option<u32> {
        self.tree.find(self.node, field)
    }

    /// Whether the block has the field `field`.
    pub fn has(&self, field: &str) -> bool {
        self.child(field).is_some()
    }

    /// The fields of the block, in order.
    pub fn keys(&self) -> impl Iterator<Item = &str> {
        self.tree
            .children(self.node)
            .map(|child| self.tree.key(child))
    }

    /// The number of `field`, an integer or a float.
    pub fn number(&self, field: &str) -> Option<f64> {
        match self.tree.kind(self.child(field)?) {
            NodeKind::Float(value) => Some(value),
            // An integer of a block becomes a float only where a step asks for one.
            NodeKind::Int(value) => Some(value as f64),
            _ => None,
        }
    }

    /// The integer of `field`.
    pub fn integer(&self, field: &str) -> Option<i64> {
        match self.tree.kind(self.child(field)?) {
            NodeKind::Int(value) => Some(value),
            _ => None,
        }
    }

    /// The text of `field`.
    pub fn text(&self, field: &str) -> Option<&str> {
        self.child(field)
            .and_then(|child| match self.tree.kind(child) {
                NodeKind::Text(..) => self.tree.text_of(child),
                _ => None,
            })
    }

    /// The boolean of `field`.
    pub fn boolean(&self, field: &str) -> Option<bool> {
        match self.tree.kind(self.child(field)?) {
            NodeKind::Bool(value) => Some(value),
            _ => None,
        }
    }

    /// The node of `field`, made empty when absent.
    fn slot(&mut self, field: &str) -> u32 {
        match self.child(field) {
            Some(child) => {
                let has_children = self.tree.children(child).next().is_some();
                if has_children {
                    self.tree.unlink(self.node, child);
                    self.tree.add_keyed(self.node, field, NodeKind::Unset)
                } else {
                    child
                }
            }
            None => self.tree.add_keyed(self.node, field, NodeKind::Unset),
        }
    }

    /// Sets `field` to a float.
    pub fn set_number(&mut self, field: &str, value: f64) {
        let slot = self.slot(field);
        self.tree.set_kind(slot, NodeKind::Float(value));
    }

    /// Sets `field` to an integer.
    pub fn set_integer(&mut self, field: &str, value: i64) {
        let slot = self.slot(field);
        self.tree.set_kind(slot, NodeKind::Int(value));
    }

    /// Sets `field` to a text.
    pub fn set_text(&mut self, field: &str, value: &str) {
        let slot = self.slot(field);
        self.tree.set_text(slot, value);
    }

    /// Sets `field` to a boolean.
    pub fn set_boolean(&mut self, field: &str, value: bool) {
        let slot = self.slot(field);
        self.tree.set_kind(slot, NodeKind::Bool(value));
    }

    /// Sets `field` to the TOML value `value` (`2.5`, `"text"`, `[1, 2]`, `{ a = 1 }`).
    pub fn set_value(&mut self, field: &str, value: &str) -> Result<(), MigrationError> {
        let mut line = String::new();
        write_key(field, &mut line);
        line.push_str(" = ");
        line.push_str(value);
        if let Some(child) = self.child(field) {
            self.tree.unlink(self.node, child);
        }
        self.tree.build_into(self.node);
        let unreadable = Driver::new()
            .run(&line, 0, DriveMode::Full, &mut *self.tree)
            .is_some()
            || self.tree.error().is_some();
        if unreadable {
            return Err(MigrationError::ValueUnreadable);
        }
        Ok(())
    }

    /// Copies the value of `from` into `to`; whether `from` exists.
    pub fn copy(&mut self, from: &str, to: &str) -> bool {
        let Some(source) = self.child(from) else {
            return false;
        };
        if let Some(old) = self.child(to) {
            self.tree.unlink(self.node, old);
        }
        let copy = self.tree.add_keyed(self.node, to, NodeKind::Unset);
        self.tree.copy_into(source, copy);
        true
    }

    /// Renames `from` to `to`; whether `from` exists.
    pub fn rename(&mut self, from: &str, to: &str) -> bool {
        match self.child(from) {
            Some(child) => {
                if let Some(old) = self.child(to) {
                    self.tree.unlink(self.node, old);
                }
                self.tree.rename(child, to);
                true
            }
            None => false,
        }
    }

    /// Removes `field`; whether it existed.
    pub fn remove(&mut self, field: &str) -> bool {
        match self.child(field) {
            Some(child) => {
                self.tree.unlink(self.node, child);
                true
            }
            None => false,
        }
    }

    /// Takes `field` out of the block and keeps it as a field the type does not know: it is
    /// said (`scene.field_unknown`) and written again as it was. Whether it existed.
    pub fn set_aside(&mut self, field: &str) -> bool {
        match self.child(field) {
            Some(child) => {
                self.tree.unlink(self.node, child);
                self.tree.set_aside.push((self.node, child));
                true
            }
            None => false,
        }
    }

    /// The table of `field`, to change inside a composite.
    pub fn table(&mut self, field: &str) -> Option<BlockValue<'_>> {
        let child = self.child(field)?;
        (self.tree.kind(child) == NodeKind::Table).then(|| BlockValue::new(self.tree, child))
    }

    /// Applies one declared operation.
    pub fn apply(&mut self, op: &ValueOp) -> Result<(), MigrationError> {
        match *op {
            ValueOp::RenameField { from, to } => {
                self.rename(from, to);
            }
            ValueOp::RemoveField { name, keep } => {
                if keep {
                    self.set_aside(name);
                } else {
                    self.remove(name);
                }
            }
            ValueOp::AddField { name, value } => {
                if !self.has(name) {
                    self.set_value(name, value)?;
                }
            }
            ValueOp::ScaleNumber { field, factor } => {
                if self.has(field) {
                    let number = self.number(field).ok_or(MigrationError::NotANumber)?;
                    self.set_number(field, number * factor);
                }
            }
            ValueOp::RenameVariant { field, from, to } => self.rename_variant(field, from, to),
        }
        Ok(())
    }

    /// Renames the variant `from` of the enumeration `field` to `to`: a variant without data
    /// is a text, one with data the one key of a table.
    fn rename_variant(&mut self, field: &str, from: &str, to: &str) {
        let Some(child) = self.child(field) else {
            return;
        };
        match self.tree.kind(child) {
            NodeKind::Text(..) if self.tree.text_of(child) == Some(from) => {
                self.tree.set_text(child, to);
            }
            NodeKind::Table => {
                if let Some(variant) = self.tree.find(child, from) {
                    self.tree.rename(variant, to);
                }
            }
            _ => {}
        }
    }
}

/// The value of every block of one object: what a step of an object receives, to split a
/// component in two or to merge two (docs/design/scene.md §3.5).
pub struct ObjectValue<'t> {
    pub(crate) tree: &'t mut ValueTree,
    pub(crate) node: u32,
}

impl<'t> ObjectValue<'t> {
    pub(crate) fn new(tree: &'t mut ValueTree, node: u32) -> Self {
        Self { tree, node }
    }

    fn find_block(&self, type_name: &str) -> Option<(u32, u32)> {
        self.tree.children(self.node).find_map(|child| {
            let (name, version) = component_key(self.tree.key(child))?;
            (name == type_name && self.tree.kind(child) == NodeKind::Table)
                .then_some((child, version))
        })
    }

    /// The blocks of the object: stable type name and version.
    pub fn blocks(&self) -> impl Iterator<Item = (&str, u32)> {
        self.tree.children(self.node).filter_map(|child| {
            (self.tree.kind(child) == NodeKind::Table)
                .then(|| component_key(self.tree.key(child)))
                .flatten()
        })
    }

    /// The version of the block of `type_name`.
    pub fn version(&self, type_name: &str) -> Option<u32> {
        self.find_block(type_name).map(|(_, version)| version)
    }

    /// The block of `type_name`, whatever its version.
    pub fn block(&mut self, type_name: &str) -> Option<BlockValue<'_>> {
        let (node, _) = self.find_block(type_name)?;
        Some(BlockValue::new(self.tree, node))
    }

    /// Adds an empty block of `type_name` at `version`; the block of that type already
    /// there, if any.
    pub fn add_block(&mut self, type_name: &str, version: u32) -> BlockValue<'_> {
        if let Some((node, _)) = self.find_block(type_name) {
            return BlockValue::new(self.tree, node);
        }
        let mut key = String::new();
        block_key(type_name, version, &mut key);
        let node = self.tree.add_keyed(self.node, &key, NodeKind::Table);
        BlockValue::new(self.tree, node)
    }

    /// Removes the block of `type_name`; whether it existed.
    pub fn remove_block(&mut self, type_name: &str) -> bool {
        match self.find_block(type_name) {
            Some((node, _)) => {
                self.tree.unlink(self.node, node);
                true
            }
            None => false,
        }
    }

    /// Sets the version the block of `type_name` carries.
    pub fn set_version(&mut self, type_name: &str, version: u32) {
        if let Some((node, _)) = self.find_block(type_name) {
            let mut key = String::new();
            block_key(type_name, version, &mut key);
            self.tree.rename(node, &key);
        }
    }
}

/// The key of a block: `<type>@<version>`.
pub(crate) fn block_key(type_name: &str, version: u32, out: &mut String) {
    out.push_str(type_name);
    out.push(VERSION_SEPARATOR);
    write_i64(i64::from(version), out);
}
