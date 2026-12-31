//! The meshes registered by a name, whatever the worlds shown: each scene takes them at its point of
//! service, one made since included.

use t3dd_base::NameKey;
use t3dd_collections::FastMap;
use t3dd_ecs::SameBits as _;

use super::delta::MeshKey;
use crate::component::MeshShape;

/// The shapes registered, by name.
#[derive(Clone, Debug, Default)]
pub struct NamedMeshes {
    /// Each with the revision that last asked its shape: one that could not be built is tried again
    /// when it is another one. Never a count of the name: it would start again with the name.
    names: Vec<(NameKey, MeshShape, u64)>,
    /// The rank in the list of the name of each fingerprint.
    ranks: FastMap<MeshKey, usize>,
    /// Raised by each change; zero before the first.
    revision: u64,
}

impl NamedMeshes {
    /// Registers `shape` under `name`, in place of the one it had. The same again changes nothing.
    ///
    /// # Errors
    ///
    /// The other name whose fingerprint is the same: the instances of both would show one mesh.
    pub fn set(&mut self, name: NameKey, shape: MeshShape) -> Result<(), NameKey> {
        self.set_at(MeshKey::of_name(name), name, shape, false)
    }

    /// The same, but the shape it had already is asked again: a scene where its build failed tries
    /// once more.
    ///
    /// # Errors
    ///
    /// Those of [`Self::set`].
    pub fn ask(&mut self, name: NameKey, shape: MeshShape) -> Result<(), NameKey> {
        self.set_at(MeshKey::of_name(name), name, shape, true)
    }

    /// The same, `key` being the fingerprint of `name`; the shape it had is asked again if `again`.
    fn set_at(
        &mut self,
        key: MeshKey,
        name: NameKey,
        shape: MeshShape,
        again: bool,
    ) -> Result<(), NameKey> {
        let raised = self.revision.wrapping_add(1);
        let rank = self.ranks.get(&key).copied();
        match rank.and_then(|rank| self.names.get_mut(rank)) {
            Some((held, ..)) if *held != name => return Err(*held),
            Some((_, held, _)) if !again && held.same_bits(&shape) => return Ok(()),
            Some((_, held, asked)) => (*held, *asked) = (shape, raised),
            None => {
                self.ranks.insert(key, self.names.len());
                self.names.push((name, shape, raised));
            }
        }
        self.revision = raised;
        Ok(())
    }

    /// Whether [`Self::set`] would take `name`; nothing is changed.
    ///
    /// # Errors
    ///
    /// Those of [`Self::set`].
    pub fn check(&self, name: NameKey) -> Result<(), NameKey> {
        let rank = self.ranks.get(&MeshKey::of_name(name)).copied();
        match rank.and_then(|rank| self.names.get(rank)) {
            Some((held, ..)) if *held != name => Err(*held),
            _ => Ok(()),
        }
    }

    /// Forgets `name`. The shape it had; `None` when nothing is registered under it.
    pub fn remove(&mut self, name: NameKey) -> Option<MeshShape> {
        let rank = self.rank(name)?;
        self.ranks.remove(&MeshKey::of_name(name));
        let (_, shape, _) = self.names.swap_remove(rank);
        if let Some((moved, ..)) = self.names.get(rank) {
            self.ranks.insert(MeshKey::of_name(*moved), rank);
        }
        self.revision = self.revision.wrapping_add(1);
        Some(shape)
    }

    /// The rank of `name` in the list.
    fn rank(&self, name: NameKey) -> Option<usize> {
        let rank = *self.ranks.get(&MeshKey::of_name(name))?;
        (self.names.get(rank)?.0 == name).then_some(rank)
    }

    /// The shape registered under `name`.
    pub fn get(&self, name: NameKey) -> Option<MeshShape> {
        Some(self.names.get(self.rank(name)?)?.1)
    }

    /// The names, their shapes, and the revision that last asked each shape.
    pub fn iter(&self) -> impl Iterator<Item = (NameKey, MeshShape, u64)> + '_ {
        self.names.iter().copied()
    }

    /// Raised by each change.
    pub fn revision(&self) -> u64 {
        self.revision
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn name(text: &'static str) -> NameKey {
        NameKey::new(text).unwrap_or_else(|error| panic!("{text}: {error}"))
    }

    /// A name keeps the last shape given; the scenes are told of a shape changed or asked again, and of
    /// nothing when the same one is set; a name taken away is not found. Faults to see failing: the
    /// number raised by the same shape set; the number not raised by the same shape asked.
    #[test]
    fn a_name_keeps_its_last_shape() {
        let mut names = NamedMeshes::default();
        assert_eq!(names.set(name("rock"), MeshShape::sphere(1.0)), Ok(()));
        let before = names.revision();
        assert_eq!(names.set(name("rock"), MeshShape::sphere(1.0)), Ok(()));
        assert_eq!(names.revision(), before);
        assert_eq!(names.ask(name("rock"), MeshShape::sphere(1.0)), Ok(()));
        assert_ne!(names.revision(), before);
        assert_eq!(names.set(name("rock"), MeshShape::sphere(2.0)), Ok(()));
        assert_eq!(names.get(name("rock")), Some(MeshShape::sphere(2.0)));
        assert_eq!(names.remove(name("rock")), Some(MeshShape::sphere(2.0)));
        assert_eq!(names.remove(name("rock")), None);
        assert_eq!(names.iter().count(), 0);
    }

    /// The names left are found after one is taken away. Fault to see failing: the rank of the one
    /// moved in its place not written.
    #[test]
    fn the_names_left_are_found() {
        let mut names = NamedMeshes::default();
        for (text, radius) in [("rock", 1.0), ("tree", 2.0), ("wall", 3.0)] {
            assert_eq!(names.set(name(text), MeshShape::sphere(radius)), Ok(()));
        }
        assert!(names.remove(name("rock")).is_some());
        assert_eq!(names.get(name("wall")), Some(MeshShape::sphere(3.0)));
        assert_eq!(names.get(name("tree")), Some(MeshShape::sphere(2.0)));
        assert_eq!(names.get(name("rock")), None);
    }

    /// Two names of one fingerprint are never both registered. Fault to see failing: the second one
    /// taking the shape of the first.
    #[test]
    fn two_names_of_one_fingerprint_are_refused() {
        let mut names = NamedMeshes::default();
        let same = MeshKey::of_name(name("rock"));
        assert_eq!(
            names.set_at(same, name("rock"), MeshShape::sphere(1.0), false),
            Ok(())
        );
        let second = names.set_at(same, name("tree"), MeshShape::sphere(2.0), false);
        assert_eq!(second, Err(name("rock")));
        assert_eq!(names.get(name("rock")), Some(MeshShape::sphere(1.0)));
    }
}
