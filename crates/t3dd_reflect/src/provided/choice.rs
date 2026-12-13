//! The closed choices of the foundation crates: the unit of light, and those a setting holds,
//! the level of a channel of the journal, the choices of the memory, the placement of the frame
//! workers. Each is an enumeration of variants without fields, listed once by its crate in its
//! table `ALL` and named there by its text; reflected here, the one crate that may: none of
//! those crates depends on the reflection. A setting holds the type of its crate itself, never a
//! copy of its variants.

use t3dd_alloc::settings::{ArenaRetention, HugePages, Prefault, ReleaseOn, TrimOnPressure};
use t3dd_alloc::{AllocatorChoice, PoolLayout, PoolOverflow};
use t3dd_base::PhotometricUnit;
use t3dd_journal::JournalLevel;
use t3dd_topology::Placement;

/// Implements the reflection of a closed choice of a foundation crate: its variants named by
/// `$text` at their rank in `$ty::ALL`, read from a value of its type or from the rank of a
/// variant chosen by its name; its starting value `$starting`, written once.
macro_rules! reflect_choice {
    ($(#[$doc:meta])* $ty:ty, $name:literal, $text:ident, $starting:expr) => {
        const _: () = {
            use $crate::desc::{PROVIDED_TYPE_VERSION, TypeDesc, ValueKind, VariantDesc};
            use $crate::error::ReflectError;
            use $crate::reflect::{Reflect, Reflected, value_as, visit_composite};
            use $crate::visit::ValueVisitor;

            /// Fixed (structure): the variants, each named by its text at its rank in `ALL`.
            const VARIANTS: [VariantDesc; <$ty>::ALL.len()] = {
                let mut variants = [VariantDesc::unit(""); <$ty>::ALL.len()];
                let mut rank = 0;
                while rank < variants.len() {
                    variants[rank] = VariantDesc::unit(<$ty>::ALL[rank].$text());
                    rank += 1;
                }
                variants
            };

            /// The starting value, boxed for the descriptor.
            fn boxed_starting() -> Box<dyn Reflect> {
                Box::new($starting)
            }

            $(#[$doc])*
            impl Reflected for $ty {
                const VALUE_KIND: ValueKind = ValueKind::Composite;
                const TYPE_DESC: &'static TypeDesc = &TypeDesc::enumeration(
                    core::any::TypeId::of::<Self>(),
                    $name,
                    PROVIDED_TYPE_VERSION,
                    &VARIANTS,
                    Some(boxed_starting),
                );

                fn starting() -> Option<Self> {
                    Some($starting)
                }

                /// From a value of its type, or from the rank of a variant chosen by its name.
                fn from_reflected(value: &dyn Reflect) -> Option<Self> {
                    super::base::chosen_or_copied(value, &<$ty>::ALL)
                }
            }

            impl Reflect for $ty {
                fn type_desc(&self) -> &'static TypeDesc {
                    Self::TYPE_DESC
                }

                fn field(&self, _index: usize) -> Option<&dyn Reflect> {
                    None
                }

                fn field_mut(&mut self, _index: usize) -> Option<&mut dyn Reflect> {
                    None
                }

                fn set_from(&mut self, other: &dyn Reflect) -> Result<(), ReflectError> {
                    *self = *value_as::<Self>(other).ok_or(ReflectError::TypeMismatch)?;
                    Ok(())
                }

                fn visit(&self, visitor: &mut dyn ValueVisitor) {
                    visit_composite(self, visitor);
                }

                fn variant_rank(&self) -> Option<usize> {
                    <$ty>::ALL.iter().position(|choice| choice == self)
                }

                fn select_variant(&mut self, rank: usize) -> Result<(), ReflectError> {
                    *self = *<$ty>::ALL.get(rank).ok_or(ReflectError::NoSuchField)?;
                    Ok(())
                }
            }
        };
    };
}

reflect_choice!(
    /// A unit of light, written by its text (`lm`, `cd`…); it starts at the first of the list,
    /// only what an item is made with before its value is read.
    PhotometricUnit,
    "base.photometric_unit",
    as_str,
    PhotometricUnit::ALL[0]
);
reflect_choice!(
    /// The level of a channel of the journal (`journal.level.*`).
    JournalLevel,
    "journal.level_choice",
    as_str,
    JournalLevel::Info
);
reflect_choice!(
    /// What an arena keeps after its stage (`memory.arena.retention`).
    ArenaRetention,
    "memory.retention_choice",
    as_str,
    ArenaRetention::Keep
);
reflect_choice!(
    /// What a pool does when it is full (`memory.pool.default_overflow`).
    PoolOverflow,
    "memory.overflow_choice",
    as_str,
    PoolOverflow::GrowAndReport
);
reflect_choice!(
    /// How a pool lays its slots out (`memory.pool.layout`).
    PoolLayout,
    "memory.layout_choice",
    as_str,
    PoolLayout::Blocks
);
reflect_choice!(
    /// From which pressure the caches are trimmed (`memory.trim.on_pressure`).
    TrimOnPressure,
    "memory.trim_from_choice",
    as_str,
    TrimOnPressure::Warning
);
reflect_choice!(
    /// When the allocator is asked to give its memory back (`memory.release.on`).
    ReleaseOn,
    "memory.release_choice",
    as_str,
    ReleaseOn::Never
);
reflect_choice!(
    /// What is written once at load by the thread that will use it (`memory.prefault`).
    Prefault,
    "memory.prefault_choice",
    as_str,
    Prefault::ArenasAndPools
);
reflect_choice!(
    /// Whether huge pages are asked for (`memory.huge_pages`).
    HugePages,
    "memory.huge_pages_choice",
    as_str,
    HugePages::Off
);
reflect_choice!(
    /// The global allocator chosen at build time (`memory.allocator`).
    AllocatorChoice,
    "memory.allocator_choice",
    as_str,
    AllocatorChoice::Auto
);
reflect_choice!(
    /// How the frame workers are placed (`task.pin_workers`).
    Placement,
    "task.pin_workers_choice",
    name,
    Placement::Off
);

#[cfg(test)]
mod tests {
    use crate::ChosenVariant;
    use crate::reflect::{Reflect, Reflected};

    use super::*;

    /// Each variant of a choice is named by its text at its rank, and comes back from that
    /// rank, chosen by its name or selected.
    fn names_and_ranks<T: Reflected + Reflect + Copy + PartialEq + core::fmt::Debug>(
        all: &[T],
        text: fn(T) -> &'static str,
    ) {
        let variants = T::TYPE_DESC.variants;
        assert_eq!(variants.len(), all.len());
        assert!(T::starting().is_some_and(|starting| all.contains(&starting)));
        for (rank, choice) in all.iter().copied().enumerate() {
            assert_eq!(variants[rank].name, text(choice));
            assert_eq!(choice.variant_rank(), Some(rank));
            assert_eq!(T::from_reflected(&ChosenVariant { rank }), Some(choice));
            assert_eq!(T::from_reflected(&choice), Some(choice));
            let mut selected = all[all.len() - 1 - rank];
            assert!(selected.select_variant(rank).is_ok());
            assert_eq!(selected, choice);
        }
        let past = all.len();
        assert_eq!(T::from_reflected(&ChosenVariant { rank: past }), None);
        let mut kept = all[0];
        assert!(kept.select_variant(past).is_err());
        assert_eq!(kept, all[0]);
    }

    #[test]
    fn every_choice_of_the_foundation_is_named_by_its_text_at_its_rank() {
        names_and_ranks(&PhotometricUnit::ALL, PhotometricUnit::as_str);
        names_and_ranks(&JournalLevel::ALL, JournalLevel::as_str);
        names_and_ranks(&ArenaRetention::ALL, ArenaRetention::as_str);
        names_and_ranks(&PoolOverflow::ALL, PoolOverflow::as_str);
        names_and_ranks(&PoolLayout::ALL, PoolLayout::as_str);
        names_and_ranks(&TrimOnPressure::ALL, TrimOnPressure::as_str);
        names_and_ranks(&ReleaseOn::ALL, ReleaseOn::as_str);
        names_and_ranks(&Prefault::ALL, Prefault::as_str);
        names_and_ranks(&HugePages::ALL, HugePages::as_str);
        names_and_ranks(&AllocatorChoice::ALL, AllocatorChoice::as_str);
        names_and_ranks(&Placement::ALL, Placement::name);
    }
}
