//! The meshes registered by a name, whatever the worlds shown: each scene takes them at its point of
//! service, one made since included.

use t3dd_base::NameKey;
use t3dd_ecs::SameBits as _;

use super::delta::MeshKey;
use crate::component::MeshShape;

/// The shapes registered, by name.
#[derive(Clone, Debug, Default)]
pub struct NamedMeshes {
    names: Vec<(NameKey, MeshShape)>,
    /// Raised by each change; zero before the first.
    revision: u64,
}

impl NamedMeshes {
    /// Registers `shape` under `name`, in place of the one it had.
    ///
    /// # Errors
    ///
    /// The other name whose fingerprint is the same: the instances of both would show one mesh.
    pub fn set(&mut self, name: NameKey, shape: MeshShape) -> Result<(), NameKey> {
        self.set_at(MeshKey::of_name, name, shape)
    }

    /// The same, `key_of` giving the fingerprint of a name.
    fn set_at(
        &mut self,
        key_of: impl Fn(NameKey) -> MeshKey,
        name: NameKey,
        shape: MeshShape,
    ) -> Result<(), NameKey> {
        let key = key_of(name);
        match self.names.iter_mut().find(|(held, _)| key_of(*held) == key) {
            Some((held, _)) if *held != name => return Err(*held),
            Some((_, held)) if held.same_bits(&shape) => return Ok(()),
            Some((_, held)) => *held = shape,
            None => self.names.push((name, shape)),
        }
        self.revision = self.revision.wrapping_add(1);
        Ok(())
    }

    /// Forgets `name`. The shape it had; `None` when nothing is registered under it.
    pub fn remove(&mut self, name: NameKey) -> Option<MeshShape> {
        let rank = self.names.iter().position(|(held, _)| *held == name)?;
        self.revision = self.revision.wrapping_add(1);
        Some(self.names.remove(rank).1)
    }

    /// The shape registered under `name`.
    pub fn get(&self, name: NameKey) -> Option<MeshShape> {
        self.iter()
            .find(|(held, _)| *held == name)
            .map(|(_, shape)| shape)
    }

    /// The names and their shapes.
    pub fn iter(&self) -> impl Iterator<Item = (NameKey, MeshShape)> + '_ {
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

    /// A shape given again changes nothing; another one does; a name taken away is not found. Fault
    /// to see failing: the number raised by the same shape, which builds the mesh again.
    #[test]
    fn a_name_keeps_its_last_shape() {
        let mut names = NamedMeshes::default();
        assert_eq!(names.set(name("rock"), MeshShape::sphere(1.0)), Ok(()));
        let before = names.revision();
        assert_eq!(names.set(name("rock"), MeshShape::sphere(1.0)), Ok(()));
        assert_eq!(names.revision(), before);
        assert_eq!(names.set(name("rock"), MeshShape::sphere(2.0)), Ok(()));
        assert_ne!(names.revision(), before);
        assert_eq!(names.get(name("rock")), Some(MeshShape::sphere(2.0)));
        assert_eq!(names.remove(name("rock")), Some(MeshShape::sphere(2.0)));
        assert_eq!(names.remove(name("rock")), None);
        assert_eq!(names.iter().count(), 0);
    }

    /// Two names of one fingerprint are never both registered. Fault to see failing: the second one
    /// taking the shape of the first.
    #[test]
    fn two_names_of_one_fingerprint_are_refused() {
        let mut names = NamedMeshes::default();
        let same = |_: NameKey| MeshKey::of_name(name("rock"));
        assert_eq!(
            names.set_at(same, name("rock"), MeshShape::sphere(1.0)),
            Ok(())
        );
        let second = names.set_at(same, name("tree"), MeshShape::sphere(2.0));
        assert_eq!(second, Err(name("rock")));
        assert_eq!(names.get(name("rock")), Some(MeshShape::sphere(1.0)));
    }
}
