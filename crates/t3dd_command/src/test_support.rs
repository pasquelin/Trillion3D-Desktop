//! What the tests of this crate and of the crates that lend a world to commands share, and nothing
//! the crate ships (docs/regles/07-conventions-rust.md, the section on the test aids shared between
//! crates; docs/design/commandes.md amendment 50 point 2 (b)): the two forms of a world of the
//! tests, each written once.

use core::any::{Any, TypeId};

use crate::context::{WorldAccess, WorldRead};

/// A world of the tests that holds a list of resources, each found by its type: the first of
/// the type answers.
#[derive(Default)]
pub struct ResourceList {
    /// The resources, in the order they were given.
    pub resources: Vec<Box<dyn Any + Send + Sync>>,
}

impl ResourceList {
    /// A world of `resources`.
    pub fn new(resources: Vec<Box<dyn Any + Send + Sync>>) -> Self {
        Self { resources }
    }

    /// The resource of type `T`, to write; `None` when the world has none.
    pub fn resource<T: 'static>(&mut self) -> Option<&mut T> {
        self.resources
            .iter_mut()
            .find_map(|resource| resource.as_mut().downcast_mut::<T>())
    }
}

impl WorldRead for ResourceList {
    fn with_resource(&self, id: TypeId, f: &mut dyn FnMut(&dyn Any)) -> bool {
        for resource in &self.resources {
            let any: &dyn Any = resource.as_ref();
            if any.type_id() == id {
                f(any);
                return true;
            }
        }
        false
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl WorldAccess for ResourceList {
    fn with_resource_mut(&mut self, id: TypeId, f: &mut dyn FnMut(&mut dyn Any)) -> bool {
        for resource in &mut self.resources {
            let any: &mut dyn Any = resource.as_mut();
            if (*any).type_id() == id {
                f(any);
                return true;
            }
        }
        false
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

/// A world of the tests that holds one resource, given typed back to the test, and answers
/// for its type alone: what a service lot lends a node (the settings service to node S2, the
/// table of reads to the boundary of a track).
#[derive(Default)]
pub struct OneResource<T>(pub T);

impl<T: Any + Send + Sync> WorldRead for OneResource<T> {
    fn with_resource(&self, id: TypeId, f: &mut dyn FnMut(&dyn Any)) -> bool {
        let found = id == TypeId::of::<T>();
        if found {
            f(&self.0);
        }
        found
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl<T: Any + Send + Sync> WorldAccess for OneResource<T> {
    fn with_resource_mut(&mut self, id: TypeId, f: &mut dyn FnMut(&mut dyn Any)) -> bool {
        let found = id == TypeId::of::<T>();
        if found {
            f(&mut self.0);
        }
        found
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_answers_for_the_first_resource_of_a_type_and_no_other() {
        let mut world = ResourceList::new(vec![Box::new(1_u32), Box::new(2_u32), Box::new('a')]);
        let mut seen = None;
        assert!(world.with_resource(TypeId::of::<u32>(), &mut |any| {
            seen = any.downcast_ref::<u32>().copied();
        }));
        assert_eq!(seen, Some(1));
        assert!(world.with_resource_mut(TypeId::of::<char>(), &mut |any| {
            if let Some(c) = any.downcast_mut::<char>() {
                *c = 'b';
            }
        }));
        assert_eq!(world.resource::<char>().copied(), Some('b'));
        assert!(!world.with_resource(TypeId::of::<u64>(), &mut |_| {}));
    }

    #[test]
    fn one_resource_answers_for_its_type_alone() {
        let mut world = OneResource(5_u8);
        assert!(world.with_resource_mut(TypeId::of::<u8>(), &mut |any| {
            if let Some(n) = any.downcast_mut::<u8>() {
                *n += 1;
            }
        }));
        assert_eq!(world.0, 6);
        assert!(!world.with_resource(TypeId::of::<u16>(), &mut |_| {}));
    }
}
