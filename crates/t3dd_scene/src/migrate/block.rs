//! The value of a block before it becomes the Rust type (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/003-architecture-format-et-migration.md §3.5): ordered
//! tables, lists and scalars, which a migration step reads and changes. The old shape no
//! longer exists in the code; the step works on this value, never on the type.

use crate::format::syntax::events::DriveMode;
use crate::format::syntax::read::component_key;
use crate::format::syntax::scalars::write_key;
use crate::format::syntax::value::{NONE, NodeKind, ValueTree};
use crate::migrate::step::{MigrationError, ValueOp};

/// The value of one block (one component of one object), to change in place.
pub struct BlockValue<'t> {
    pub(crate) tree: &'t mut ValueTree,
    pub(crate) node: u32,
    /// The table of the block itself, when this value is a table inside it: where a value a
    /// step writes is said to lie.
    root: u32,
}

impl<'t> BlockValue<'t> {
    pub(crate) fn new(tree: &'t mut ValueTree, node: u32) -> Self {
        Self {
            tree,
            node,
            root: node,
        }
    }

    fn child(&self, field: &str) -> Option<u32> {
        self.tree.find(self.node, field)
    }

    /// Whether the block has the field `field`.
    pub fn has(&self, field: &str) -> bool {
        self.child(field).is_some()
    }

    /// The fields of the block, in order; a field set aside is none.
    pub fn keys(&self) -> impl Iterator<Item = &str> {
        self.tree
            .children(self.node)
            .filter(|&child| !self.tree.is_set_aside(child))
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

    /// The node of `field`, made empty when absent; `None` when the field would take the
    /// name of a field set aside (the step then fails). A table replaced leaves the fields
    /// set aside inside it with the block; the name is checked once they are brought up.
    fn slot(&mut self, field: &str) -> Option<u32> {
        if let Some(child) = self.child(field) {
            if self.tree.children(child).next().is_none() {
                return Some(child);
            }
            self.drop_child(child, NONE);
        }
        if self.takes_aside_name(field) {
            return None;
        }
        Some(self.tree.add_keyed(self.node, field, NodeKind::Unset))
    }

    /// Whether a field named `field`, made or renamed now, would take the name of a field
    /// set aside (one already there, or one just brought up): if so, it is refused, and the
    /// step fails (`MigrationError::NameSetAside`).
    fn takes_aside_name(&mut self, field: &str) -> bool {
        let taken = self.tree.aside_named(self.node, field);
        if taken {
            self.tree.refuse_aside_name();
        }
        taken
    }

    /// Takes `child` out of the block, the fields set aside inside it kept with the block;
    /// `leaving`, a field that leaves under another name (`NONE` for none), frees its name.
    fn drop_child(&mut self, child: u32, leaving: u32) {
        self.tree.rescue_aside(child, self.root, leaving);
        self.tree.unlink(self.node, child);
    }

    /// Sets `field` to a float.
    pub fn set_number(&mut self, field: &str, value: f64) {
        if let Some(slot) = self.slot(field) {
            self.tree.set_kind(slot, NodeKind::Float(value));
        }
    }

    /// Sets `field` to an integer.
    pub fn set_integer(&mut self, field: &str, value: i64) {
        if let Some(slot) = self.slot(field) {
            self.tree.set_kind(slot, NodeKind::Int(value));
        }
    }

    /// Sets `field` to a text.
    pub fn set_text(&mut self, field: &str, value: &str) {
        if let Some(slot) = self.slot(field) {
            self.tree.set_text(slot, value);
        }
    }

    /// Sets `field` to a boolean.
    pub fn set_boolean(&mut self, field: &str, value: bool) {
        if let Some(slot) = self.slot(field) {
            self.tree.set_kind(slot, NodeKind::Bool(value));
        }
    }

    /// Sets `field` to the TOML value `value` (`2.5`, `"text"`, `[1, 2]`, `{ a = 1 }`).
    pub fn set_value(&mut self, field: &str, value: &str) -> Result<(), MigrationError> {
        if let Some(child) = self.child(field) {
            self.drop_child(child, NONE);
        }
        if self.takes_aside_name(field) {
            return Err(MigrationError::NameSetAside);
        }
        // The reader and its line are kept by the tree, from one block to the next.
        let mut parser = core::mem::take(&mut self.tree.parser);
        let mut line = core::mem::take(&mut self.tree.line);
        line.clear();
        write_key(field, &mut line);
        line.push_str(" = ");
        line.push_str(value);
        self.tree.build_into(self.node);
        let first_new = self.tree.nodes.len();
        let unreadable = parser
            .run(&line, 0, DriveMode::Full, &mut *self.tree)
            .is_some()
            || self.tree.error().is_some();
        self.tree.parser = parser;
        self.tree.line = line;
        // The value lies in no file: its nodes take the place of the block in the file, not
        // their place in the line read, which would lead a remark astray.
        let block = self.tree.node(self.root).map_or(0, |found| found.start);
        for node in self.tree.nodes.iter_mut().skip(first_new) {
            node.start = block;
            node.end = block;
            node.value_start = block;
            node.value_end = block;
        }
        if unreadable {
            return Err(MigrationError::ValueUnreadable);
        }
        Ok(())
    }

    /// Copies the value of `from` into `to`; whether `from` exists. The fields set aside
    /// inside `from` are not copied: they stay with the block.
    pub fn copy(&mut self, from: &str, to: &str) -> bool {
        let Some(source) = self.child(from) else {
            return false;
        };
        if let Some(old) = self.child(to) {
            self.drop_child(old, NONE);
        }
        if self.takes_aside_name(to) {
            return true;
        }
        let copy = self.tree.add_keyed(self.node, to, NodeKind::Unset);
        self.tree.copy_into(source, copy);
        true
    }

    /// Renames `from` to `to`; whether `from` exists. A field renamed to its own name stays;
    /// the fields set aside inside a table renamed stay with the block.
    pub fn rename(&mut self, from: &str, to: &str) -> bool {
        if from == to {
            return self.has(from);
        }
        let Some(child) = self.child(from) else {
            return false;
        };
        // The field renamed leaves its name: a field set aside of that name may come up.
        if let Some(old) = self.child(to) {
            self.drop_child(old, child);
        }
        self.tree.rescue_aside(child, self.root, NONE);
        if self.takes_aside_name(to) {
            return true;
        }
        self.tree.rename(child, to);
        true
    }

    /// Removes `field`; whether it existed. The fields set aside inside it stay with the
    /// block.
    pub fn remove(&mut self, field: &str) -> bool {
        match self.child(field) {
            Some(child) => {
                self.drop_child(child, NONE);
                true
            }
            None => false,
        }
    }

    /// Takes `field` out of the reach of the block and keeps it as a field the type does not
    /// know, where it lies, inside a table as at the top: it is said (`scene.field_unknown`)
    /// and written again as it was, at its own path. Whether it existed.
    pub fn set_aside(&mut self, field: &str) -> bool {
        match self.child(field) {
            Some(child) => {
                self.tree.set_field_aside(child);
                true
            }
            None => false,
        }
    }

    /// The table of `field`, to change inside a composite.
    pub fn table(&mut self, field: &str) -> Option<BlockValue<'_>> {
        let child = self.child(field)?;
        if self.tree.kind(child) != NodeKind::Table {
            return None;
        }
        Some(BlockValue {
            tree: &mut *self.tree,
            node: child,
            root: self.root,
        })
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
            ValueOp::ScaleNumber { field, factor } => self.scale(field, factor)?,
            ValueOp::RenameVariant { field, from, to } => self.rename_variant(field, from, to),
        }
        Ok(())
    }

    /// Multiplies the number of `field` by `factor`, when the field is there: a float stays a
    /// float; an integer stays an integer, and a result that is not one is refused.
    fn scale(&mut self, field: &str, factor: f64) -> Result<(), MigrationError> {
        let Some(child) = self.child(field) else {
            return Ok(());
        };
        match self.tree.kind(child) {
            NodeKind::Float(value) => {
                self.tree.set_kind(child, NodeKind::Float(value * factor));
                Ok(())
            }
            NodeKind::Int(value) => {
                let scaled = scale_integer(value, factor).ok_or(MigrationError::NotAnInteger)?;
                self.tree.set_kind(child, NodeKind::Int(scaled));
                Ok(())
            }
            _ => Err(MigrationError::NotANumber),
        }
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

/// The integer `value` times `factor`, when the product is an integer of 64 bits: exact for an
/// integer factor, through the floats otherwise (a product with a fractional part is none).
fn scale_integer(value: i64, factor: f64) -> Option<i64> {
    /// Past this magnitude, 2^53, a float no longer holds every integer.
    const EXACT_FLOAT_INTEGERS: f64 = (1_u64 << f64::MANTISSA_DIGITS) as f64;
    if factor.fract() == 0.0 && factor.abs() < EXACT_FLOAT_INTEGERS {
        // An integer factor below 2^53 converts exactly.
        return value.checked_mul(factor as i64);
    }
    // Both the integer and the product exact in a float, or no result.
    let exact = |number: f64| number.is_finite() && number.abs() < EXACT_FLOAT_INTEGERS;
    let widened = value as f64;
    let product = widened * factor;
    (exact(widened) && exact(product) && product.fract() == 0.0).then_some(product as i64)
}

/// The value of every block of one object: what a step of an object receives, to split a
/// component in two or to merge two (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/003-architecture-format-et-migration.md §3.5).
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
        let key = self.tree.store_block_key(type_name, version);
        let node = self.tree.add(self.node, key, NodeKind::Table);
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
            let key = self.tree.store_block_key(type_name, version);
            self.tree.set_key(node, key);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::format::syntax::value::ROOT;

    /// A block holding a nested list, built anew in `tree`.
    fn fill(tree: &mut ValueTree) -> Result<u32, MigrationError> {
        tree.clear();
        let key = tree.store_block_key("test.copy", 1);
        let node = tree.add(ROOT, key, NodeKind::Table);
        BlockValue::new(tree, node).set_value("list", "[[1, 2], [3, { a = 4 }]]")?;
        Ok(node)
    }

    #[test]
    fn a_warm_copy_allocates_nothing() -> Result<(), MigrationError> {
        let mut tree = ValueTree::new();
        let node = fill(&mut tree)?;
        assert!(BlockValue::new(&mut tree, node).copy("list", "copy"));
        let node = fill(&mut tree)?;
        let mut copied = false;
        let counted = t3dd_base::test_support::allocations_of!(|| {
            copied = BlockValue::new(&mut tree, node).copy("list", "copy");
        });
        assert!(copied);
        assert_eq!(counted, 0);
        Ok(())
    }
}
