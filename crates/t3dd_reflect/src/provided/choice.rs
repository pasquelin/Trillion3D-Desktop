//! The closed choices of the foundation crates: the unit of light, and those a setting holds,
//! the level of a channel of the journal, the choices of the memory, the placement of the frame
//! workers. Each is an enumeration of variants without fields, listed once by its crate in its
//! table `ALL` and named there by its text; reflected here, the one crate that may: none of
//! those crates depends on the reflection. A setting holds the type of its crate itself, never a
//! copy of its variants.

use t3dd_alloc::settings::{
    ArenaRetention, DEFAULT_ALLOCATOR, DEFAULT_ARENA_RETENTION, DEFAULT_HUGE_PAGES,
    DEFAULT_POOL_LAYOUT, DEFAULT_POOL_OVERFLOW, DEFAULT_RELEASE_ON, DEFAULT_TRIM_ON_PRESSURE,
    HugePages, Prefault, ReleaseOn, TrimOnPressure,
};
use t3dd_alloc::{AllocatorChoice, PoolLayout, PoolOverflow};
use t3dd_base::{PhotometricUnit, Placement};
use t3dd_journal::JournalLevel;
use t3dd_journal::settings::DEFAULT_DEVELOPMENT_LEVEL;

/// Implements the reflection of a closed choice of a foundation crate, whose table its crate
/// writes by `t3dd_base::define_choice_table!`: its variants named by `$text` at their rank in
/// `$ty::ALL`, read from a value of its type or from the rank of a variant chosen by its name,
/// their rank given by `rank` and read back by `from_rank`; its starting value `$starting`, the
/// one writing of the default of its crate. With the texts of the level "texts" (the option
/// `descriptions`): `doc`, the documentation of the type, and the documentation of each variant,
/// listed in the order of `ALL`, which the compiler checks; and the former stable names
/// (`aliases`), read only when a name read is unknown. The text of a variant is the words of its
/// `///` in its crate, written again here: the reflection of a type of another crate is written
/// by hand, the derivation that would read them being for the types of the crate that derives.
macro_rules! reflect_choice {
    ($ty:ident, $name:literal, $text:ident, $starting:expr) => {
        reflect_choice!(@impl $ty, $name, $text, $starting, &[], &TypeTexts::NONE,
            [&VariantTexts::NONE; $ty::ALL.len()], $ty::ALL);
    };
    (
        $ty:ident, $name:literal, $text:ident, $starting:expr,
        $(aliases = [$($alias:literal),+],)?
        doc = $doc:literal,
        { $($variant:ident => $variant_doc:literal),+ $(,)? }
    ) => {
        reflect_choice!(@impl $ty, $name, $text, $starting, &[$($($alias),+)?],
            &TypeTexts::documented($doc),
            [$(&VariantTexts::documented($variant_doc)),+], [$($ty::$variant),+]);
    };
    (
        @impl $ty:ident, $name:literal, $text:ident, $starting:expr, $aliases:expr,
        $type_texts:expr, $variant_texts:expr, $listed:expr
    ) => {
        const _: () = {
            use $crate::desc::{PROVIDED_TYPE_VERSION, TypeDesc, ValueKind, VariantDesc};
            use $crate::error::ReflectError;
            use $crate::reflect::{Reflect, Reflected, value_as, visit_composite};
            use $crate::texts::{TypeTexts, VariantTexts};
            use $crate::visit::ValueVisitor;

            /// Fixed (structure): the texts of the variants, at their rank in `ALL`.
            const VARIANT_TEXTS: [&VariantTexts; $ty::ALL.len()] = $variant_texts;

            /// Fixed (structure): the variants the texts are listed for, in the order of `ALL`.
            const LISTED: [$ty; $ty::ALL.len()] = $listed;

            // The texts of each variant at its rank in `ALL`: a list out of its order stops the
            // compilation.
            const _: () = {
                let mut rank = 0;
                while rank < LISTED.len() {
                    assert!(
                        LISTED[rank] as isize == $ty::ALL[rank] as isize,
                        "the texts of a choice are listed in the order of its table `ALL`"
                    );
                    rank += 1;
                }
            };

            /// Fixed (structure): the variants, each named by its text at its rank in `ALL`.
            const VARIANTS: [VariantDesc; $ty::ALL.len()] = {
                let mut variants = [VariantDesc::unit(""); $ty::ALL.len()];
                let mut rank = 0;
                while rank < variants.len() {
                    variants[rank] =
                        VariantDesc::unit($ty::ALL[rank].$text()).with_texts(VARIANT_TEXTS[rank]);
                    rank += 1;
                }
                variants
            };

            /// The starting value, boxed for the descriptor.
            fn boxed_starting() -> Box<dyn Reflect> {
                Box::new($starting)
            }

            impl Reflected for $ty {
                const VALUE_KIND: ValueKind = ValueKind::Composite;
                const TYPE_DESC: &'static TypeDesc = &TypeDesc::enumeration(
                    core::any::TypeId::of::<Self>(),
                    $name,
                    PROVIDED_TYPE_VERSION,
                    &VARIANTS,
                    Some(boxed_starting),
                )
                .with_aliases($aliases)
                .with_texts($type_texts);

                fn starting() -> Option<Self> {
                    Some($starting)
                }

                /// From a value of its type, or from the rank of a variant chosen by its name.
                fn from_reflected(value: &dyn Reflect) -> Option<Self> {
                    super::base::chosen_or_copied(value, &$ty::ALL)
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
                    Some(self.rank())
                }

                fn select_variant(&mut self, rank: usize) -> Result<(), ReflectError> {
                    *self = $ty::from_rank(rank).ok_or(ReflectError::NoSuchField)?;
                    Ok(())
                }
            }
        };
    };
}

// A unit of light, written by its text (`lm`, `cd`…); it starts at the first of the list, only
// what an item is made with before its value is read. Without texts, as it always was.
reflect_choice!(
    PhotometricUnit,
    "base.photometric_unit",
    as_str,
    PhotometricUnit::ALL[0]
);
reflect_choice!(
    JournalLevel, "journal.level_choice", as_str, DEFAULT_DEVELOPMENT_LEVEL,
    doc = "The level of a channel of the journal (`journal.level.*`).",
    {
        Trace => "The detail of a computation, for whoever follows it step by step.",
        Debug => "What helps a developer understand a behaviour.",
        Info => "What happened: a module started, a file was read.",
        Warning => "Something is off, the engine goes on.",
        Error => "Something failed.",
    }
);
reflect_choice!(
    ArenaRetention, "memory.retention_choice", as_str, DEFAULT_ARENA_RETENTION,
    doc = "What an arena keeps after its stage (`memory.arena.retention`).",
    {
        Keep => "`keep`: the arena keeps its largest chunk; it shrinks only on a trim request.",
        HighWater => "`high_water`: the arena also shrinks by itself, to its recent high-water \
                      mark, when a window of `memory.arena.high_water_window_s` ends.",
    }
);
reflect_choice!(
    PoolOverflow, "memory.overflow_choice", as_str, DEFAULT_POOL_OVERFLOW,
    doc = "What a pool does when it is full (`memory.pool.default_overflow`).",
    {
        Refuse => "`refuse`: the pool never grows after its creation.",
        GrowAndReport => "`grow_and_report`: the pool grows by one block, up to `max_blocks`; each \
                          growth is counted, and its owner reports it.",
    }
);
reflect_choice!(
    PoolLayout, "memory.layout_choice", as_str, DEFAULT_POOL_LAYOUT,
    doc = "How a pool lays its slots out (`memory.pool.layout`).",
    {
        Blocks => "`blocks`: fixed-size blocks; grows without moving anything.",
        Flat => "`flat`: one array, its capacity fixed at creation (`initial_blocks × \
                 slots_per_block`); the overflow must be `refuse`.",
    }
);
reflect_choice!(
    TrimOnPressure, "memory.trim_from_choice", as_str, DEFAULT_TRIM_ON_PRESSURE,
    doc = "From which pressure the caches are trimmed (`memory.trim.on_pressure`).",
    {
        Never => "`never`.",
        Warning => "`warning`: from the warning level.",
        Critical => "`critical`: at the critical level only.",
    }
);
reflect_choice!(
    ReleaseOn, "memory.release_choice", as_str, DEFAULT_RELEASE_ON,
    doc = "When the allocator is asked to give its memory back (`memory.release.on`).",
    {
        Never => "`never`: nothing is forced; the scope `allocator` of a trim is refused.",
        Trim => "`trim`: the scope `allocator` joins every trim, asked or set off by pressure.",
        TrimAndRest => "`trim_and_rest`: also when the loop goes to rest.",
    }
);
reflect_choice!(
    Prefault, "memory.prefault_choice", as_str, Prefault::default(),
    doc = "What is written once at load by the thread that will use it (`memory.prefault`).",
    {
        Off => "`off`.",
        Arenas => "`arenas`: each worker writes its arena's first chunk.",
        ArenasAndPools => "`arenas_and_pools`: arenas, the first blocks of pools and the direct \
                           buffers.",
    }
);
reflect_choice!(
    HugePages, "memory.huge_pages_choice", as_str, DEFAULT_HUGE_PAGES,
    doc = "Whether huge pages are asked for (`memory.huge_pages`).",
    {
        Off => "`off`.",
        On => "`on`: on Linux, advice on the direct buffers; on Windows, the large pages of the \
               allocator, set by what launches the process, for its own memory (a direct buffer is \
               refused with its reason); refused with its reason elsewhere.",
    }
);
reflect_choice!(
    AllocatorChoice, "memory.allocator_choice", as_str, DEFAULT_ALLOCATOR,
    doc = "The global allocator chosen at build time (`memory.allocator`).",
    {
        Auto => "`auto`: the system's allocator on iOS, iPadOS and Android, whose hardware memory \
                 tagging a replacement allocator would bypass, and in WebAssembly; mimalloc \
                 (version 3) elsewhere.",
        Mimalloc => "`mimalloc`: mimalloc, version 3 unless the option `mimalloc-v2` is on.",
        MimallocV2 => "`mimalloc_v2`: mimalloc version 2, through the option `mimalloc-v2` of this \
                       crate.",
        System => "`system`: the allocator of the system.",
    }
);
// Named by the foundation, which declares it (`ecs.md` §3.4); its former name, from when the
// scheduler held a copy of it, is kept as an alias.
reflect_choice!(
    Placement, "base.worker_placement", name, Placement::default(),
    aliases = ["task.pin_workers_choice"],
    doc = "How the frame workers are placed (`task.pin_workers`).",
    {
        Off => "Not placed: the class alone steers them.",
        Level => "Each frame worker's mask is the units of the fast levels.",
        LevelSoft => "The same preference, soft: the system may move the thread under contention; \
                      the only placement that crosses the groups of 64 processors of Windows.",
        Core => "One core per worker, along the domains: on a measure only, never a default.",
    }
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

    /// The starting value of each choice is the default its crate writes, and the placement of
    /// the frame workers is still read under the name it had.
    #[test]
    fn every_choice_starts_at_the_default_of_its_crate() {
        assert_eq!(JournalLevel::starting(), Some(DEFAULT_DEVELOPMENT_LEVEL));
        assert_eq!(ArenaRetention::starting(), Some(DEFAULT_ARENA_RETENTION));
        assert_eq!(PoolOverflow::starting(), Some(DEFAULT_POOL_OVERFLOW));
        assert_eq!(PoolLayout::starting(), Some(DEFAULT_POOL_LAYOUT));
        assert_eq!(TrimOnPressure::starting(), Some(DEFAULT_TRIM_ON_PRESSURE));
        assert_eq!(ReleaseOn::starting(), Some(DEFAULT_RELEASE_ON));
        assert_eq!(Prefault::starting(), Some(Prefault::default()));
        assert_eq!(HugePages::starting(), Some(DEFAULT_HUGE_PAGES));
        assert_eq!(AllocatorChoice::starting(), Some(DEFAULT_ALLOCATOR));
        assert_eq!(Placement::starting(), Some(Placement::default()));
        assert_eq!(Placement::TYPE_DESC.stable_name, "base.worker_placement");
        assert_eq!(Placement::TYPE_DESC.aliases, ["task.pin_workers_choice"]);
    }

    /// The documentation of a choice and of each of its variants: carried with the option
    /// `descriptions`, never without it.
    fn texts_carried<T: Reflected>() {
        let desc = T::TYPE_DESC;
        let carried = cfg!(feature = "descriptions");
        assert_eq!(desc.texts.doc().is_some(), carried, "{}", desc.stable_name);
        for variant in desc.variants {
            assert_eq!(
                variant.texts.doc().is_some(),
                carried,
                "{}.{}",
                desc.stable_name,
                variant.name
            );
        }
    }

    #[test]
    fn every_choice_a_setting_holds_carries_its_texts() {
        texts_carried::<JournalLevel>();
        texts_carried::<ArenaRetention>();
        texts_carried::<PoolOverflow>();
        texts_carried::<PoolLayout>();
        texts_carried::<TrimOnPressure>();
        texts_carried::<ReleaseOn>();
        texts_carried::<Prefault>();
        texts_carried::<HugePages>();
        texts_carried::<AllocatorChoice>();
        texts_carried::<Placement>();
        #[cfg(feature = "descriptions")]
        {
            let level = JournalLevel::TYPE_DESC;
            assert_eq!(
                level.texts.doc(),
                Some("The level of a channel of the journal (`journal.level.*`).")
            );
            assert_eq!(level.variants[4].texts.doc(), Some("Something failed."));
        }
    }
}
