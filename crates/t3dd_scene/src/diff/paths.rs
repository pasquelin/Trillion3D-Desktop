//! The readable path of an object of a syntax tree (docs/design/scene.md §3.8, §3.19):
//! `/Level/Props/Crate`, from the root of its file, computed from the names and the parents
//! the tree holds — the same form as the path of an object of a document. An object without
//! a name, or with an empty one, is written by its identity; an object whose parent is not in
//! the file is a root. A file may hold a loop of parents, which a document breaks on reading:
//! the path stops before the first object met twice.

use t3dd_base::STABLE_ID_TEXT_BYTES;

use crate::document::id_text;
use crate::format::syntax::tree::{ObjectNode, SourceTree};
use crate::identity::write_segment;

/// The buffers of the paths: kept from one path to the next.
#[derive(Default)]
pub(crate) struct TreePaths {
    /// The ranks of the ancestors of the object, from its parent up.
    chain: Vec<u32>,
    /// The stamp of the last path that met each object, by rank: a loop is met in one look.
    marks: Vec<u32>,
    stamp: u32,
}

impl TreePaths {
    /// Writes into `out` (emptied first) the readable path of `object` of `tree`.
    pub(crate) fn write(&mut self, tree: &SourceTree, object: &ObjectNode, out: &mut String) {
        out.clear();
        self.next_stamp(tree.objects.len());
        self.chain.clear();
        self.mark(tree, object);
        let mut up = object.parent;
        while let Some(parent) = up {
            let Some(&rank) = tree.index.get(&parent) else {
                break;
            };
            let Some(mark) = self.marks.get_mut(rank as usize) else {
                break;
            };
            if *mark == self.stamp {
                break;
            }
            *mark = self.stamp;
            let Some(node) = tree.objects.get(rank as usize) else {
                break;
            };
            self.chain.push(rank);
            up = node.parent;
        }
        let ancestors = self
            .chain
            .iter()
            .rev()
            .filter_map(|&rank| tree.objects.get(rank as usize));
        for node in ancestors.chain(core::iter::once(object)) {
            out.push('/');
            match tree.object_name(node).filter(|name| !name.is_empty()) {
                Some(name) => write_segment(name, out),
                None => out.push_str(id_text(node.id, &mut [0_u8; STABLE_ID_TEXT_BYTES])),
            }
        }
    }

    /// A stamp no object holds yet, the marks long enough for `objects`.
    fn next_stamp(&mut self, objects: usize) {
        if self.marks.len() < objects {
            self.marks.resize(objects, 0);
        }
        self.stamp = self.stamp.wrapping_add(1);
        if self.stamp == 0 {
            self.marks.fill(0);
            self.stamp = 1;
        }
    }

    /// Marks the object of the identity of `object`, as its parents find it.
    fn mark(&mut self, tree: &SourceTree, object: &ObjectNode) {
        if let Some(mark) = tree
            .index
            .get(&object.id)
            .and_then(|&rank| self.marks.get_mut(rank as usize))
        {
            *mark = self.stamp;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::format::syntax::read_source_tree;

    fn path_of(text: &str, rank: usize) -> Result<String, Box<dyn std::error::Error>> {
        let mut tree = SourceTree::new();
        read_source_tree(text, &mut tree)?;
        let object = *tree.objects().get(rank).ok_or("the object")?;
        let mut out = String::new();
        TreePaths::default().write(&tree, &object, &mut out);
        Ok(out)
    }

    #[test]
    fn a_loop_of_parents_stops_before_the_object_met_twice()
    -> Result<(), Box<dyn std::error::Error>> {
        let text = "format = \"t3dd.scene.v1\"\n\n\
            [[object]]\nid = \"0000000000000001-0000000000000001\"\nname = \"A\"\n\
            parent = \"0000000000000001-0000000000000002\"\n\n\
            [[object]]\nid = \"0000000000000001-0000000000000002\"\nname = \"B\"\n\
            parent = \"0000000000000001-0000000000000001\"\n";
        assert_eq!(path_of(text, 0)?, "/B/A");
        assert_eq!(path_of(text, 1)?, "/A/B");
        Ok(())
    }

    #[test]
    fn a_name_is_escaped_and_no_name_is_the_identity() -> Result<(), Box<dyn std::error::Error>> {
        let text = "format = \"t3dd.scene.v1\"\n\n\
            [[object]]\nid = \"0000000000000001-0000000000000001\"\nname = \"\"\n\n\
            [[object]]\nid = \"0000000000000001-0000000000000002\"\nname = \"a/b\"\n\
            parent = \"0000000000000001-0000000000000001\"\n";
        assert_eq!(
            path_of(text, 1)?,
            "/0000000000000001-0000000000000001/a\\/b"
        );
        Ok(())
    }
}
