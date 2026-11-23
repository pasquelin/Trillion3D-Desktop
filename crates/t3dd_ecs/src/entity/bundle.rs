//! The bundle of values an entity is created with: its components, each by its declaration
//! and its value, moved or read through the reflection. No implementation on tuples: a bundle
//! is a type that lists its values (the derivation writes it), or the values of a tool read
//! through the reflection (`ReflectedValues`).

use t3dd_reflect::Reflect;

use crate::registry::decl::{BundleValue, ComponentDecl};

/// What receives the values of a bundle, one by one.
pub trait BundleVisitor {
    /// One component: its declaration and its value.
    fn component(&mut self, decl: &'static ComponentDecl, value: BundleValue<'_>);
}

/// The values an entity is created with. The world walks a bundle twice — once to check
/// every value and find the archetype, once to take the values — so a bundle gives the same
/// components, in the same order, at each walk; a value moved is an `Option<T>`, taken at the
/// second walk.
pub trait ComponentBundle {
    /// Gives each component to `visitor`.
    fn visit(&mut self, visitor: &mut dyn BundleVisitor);
}

/// Values read through the reflection, each with the declaration of its type: what a tool, a
/// command or a loader creates an entity with. Each value is converted and its bounds checked.
#[derive(Clone, Copy)]
pub struct ReflectedValues<'a>(pub &'a [(&'static ComponentDecl, &'a dyn Reflect)]);

impl ComponentBundle for ReflectedValues<'_> {
    fn visit(&mut self, visitor: &mut dyn BundleVisitor) {
        for &(decl, value) in self.0 {
            visitor.component(decl, BundleValue::Reflected(value));
        }
    }
}
