//! The one writing of a set of flags held in one unsigned integer (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`
//! `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`): the type, its constants and its operations, declared by a macro so that
//! each crate gets a concrete type of its own and no public interface is generic.

/// Declares a set of flags held in one unsigned integer: a concrete newtype per use, so that
/// no public interface is generic over what it holds. Every operation is a `const fn` of a
/// few instructions on the integer: nothing allocates, nothing is called through a pointer.
///
/// Two forms. **Named flags**: each flag is a constant of the type, at the bit of its rank in
/// the declaration, the first at bit 0, so that no number is written; a flag added goes last,
/// and the bits already written keep their flag. Each may carry the word the commands say it
/// by, all of them or none.
///
/// ```
/// t3dd_base::define_flags! {
///     /// What a probe holds.
///     #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
///     pub struct ProbeFlags(u8) {
///         /// The first flag.
///         FIRST => "first",
///         /// The second flag.
///         SECOND => "second",
///     }
/// }
/// let both = ProbeFlags::FIRST.with(ProbeFlags::SECOND);
/// assert!(both.contains(ProbeFlags::FIRST) && both == ProbeFlags::ALL);
/// assert_eq!(both.without(ProbeFlags::FIRST), ProbeFlags::SECOND);
/// assert_eq!(both.words().collect::<Vec<_>>(), ["first", "second"]);
/// assert_eq!(ProbeFlags::of_bits(0xff), ProbeFlags::ALL);
/// ```
///
/// The type gets its flags, `NONE`, `ALL` (every flag declared), `with`, `without`,
/// `contains` (every flag of the other set), `intersects` (one of them at least), `is_empty`,
/// `bits` and `of_bits` (the declared flags of a word, the others dropped); with the words,
/// `WORDS` (each flag with its word, in the order of declaration) and `words` (those of the
/// set). A flag past the bits of the integer stops the compilation.
///
/// **Members of an enumeration** without data, whose `ALL` (an array or a slice, constant)
/// lists every member, in the order of their discriminants, from 0: each member is the bit of
/// its discriminant. `ALL` must hold every variant: a member left out of it is out of the set's
/// `ALL` and of `members`, and a member past it is not checked against the integer. A gap or a
/// repeat in `ALL` stops the compilation; so a variant forgotten can only be the last ones.
///
/// ```
/// #[derive(Clone, Copy, PartialEq, Eq, Debug)]
/// pub enum Side {
///     /// Left.
///     Left,
///     /// Right.
///     Right,
/// }
/// impl Side {
///     /// Every side.
///     pub const ALL: [Side; 2] = [Side::Left, Side::Right];
/// }
/// t3dd_base::define_flags! {
///     /// A set of sides.
///     #[derive(Clone, Copy, PartialEq, Eq, Debug)]
///     pub struct SideSet(u8) of Side;
/// }
/// let left = SideSet::NONE.with(Side::Left);
/// assert!(left.contains(Side::Left) && !left.contains(Side::Right));
/// assert_eq!(SideSet::of(&Side::ALL), SideSet::ALL);
/// assert!(left.without(Side::Left).is_empty());
/// assert_eq!(SideSet::of_bits(0xff), SideSet::ALL);
/// assert_eq!(SideSet::ALL.members().collect::<Vec<_>>(), Side::ALL);
/// ```
///
/// The type gets `NONE`, `ALL` (every member), `of` (the members of a slice), `with`,
/// `without`, `contains`, `is_empty`, `bits`, `of_bits` (the members of a word, the other bits
/// dropped) and `members` (those of the set, in the order of `ALL`). A member whose
/// discriminant is past the integer stops the compilation.
///
/// The caller writes the derives (`Clone` and `Copy` at least, never `Default`: the macro writes
/// it, the empty set `NONE`, the one writing of the empty set) and the visibility of the
/// integer, so that each type keeps its own. Meant for public types: the methods are public,
/// and a private type that leaves one unused gets a dead-code warning.
#[macro_export]
macro_rules! define_flags {
    // Named flags, each with its word.
    (
        $(#[$meta:meta])*
        $vis:vis struct $name:ident($field_vis:vis $repr:ty) {
            $($(#[$flag_meta:meta])* $flag:ident => $word:literal),+ $(,)?
        }
    ) => {
        $crate::define_flags! {
            @named
            $(#[$meta])*
            $vis struct $name($field_vis $repr) {
                $($(#[$flag_meta])* $flag),+
            }
        }

        impl $name {
            /// Fixed (format): every flag with its word, as the commands say it, in the order
            /// of the declaration: the one place a flag is named.
            pub const WORDS: [(Self, &'static str); [$($word),+].len()] =
                [$((Self::$flag, $word)),+];

            /// The words of the flags of this set, in the order of `WORDS`.
            pub fn words(self) -> impl Iterator<Item = &'static str> {
                Self::WORDS
                    .into_iter()
                    .filter(move |(flag, _)| self.contains(*flag))
                    .map(|(_, word)| word)
            }
        }
    };
    // Named flags, without words.
    (
        $(#[$meta:meta])*
        $vis:vis struct $name:ident($field_vis:vis $repr:ty) {
            $($(#[$flag_meta:meta])* $flag:ident),+ $(,)?
        }
    ) => {
        $crate::define_flags! {
            @named
            $(#[$meta])*
            $vis struct $name($field_vis $repr) {
                $($(#[$flag_meta])* $flag),+
            }
        }
    };
    // Members of an enumeration.
    (
        $(#[$meta:meta])*
        $vis:vis struct $name:ident($field_vis:vis $repr:ty) of $member:ty;
    ) => {
        $(#[$meta])*
        $vis struct $name($field_vis $repr);

        // `ALL` lists the members in the order of their discriminants, from 0, without a gap,
        // and every member is a bit of the integer: otherwise the compilation stops.
        const _: () = {
            ::core::assert!(
                <$member>::ALL.len() <= <$repr>::BITS as usize,
                "a member of the set is past the bits of its integer"
            );
            let mut at = 0;
            while at < <$member>::ALL.len() {
                ::core::assert!(
                    <$member>::ALL[at] as usize == at,
                    "the ALL of the members of a set skips or repeats a discriminant"
                );
                at += 1;
            }
        };

        $crate::define_flags!(
            @shared $name($repr), "member", member: $member => (1 << (member as $repr))
        );

        impl $name {
            /// Every member.
            pub const ALL: Self = {
                let mut bits = 0;
                let mut at = 0;
                while at < <$member>::ALL.len() {
                    bits |= 1 << (<$member>::ALL[at] as $repr);
                    at += 1;
                }
                Self(bits)
            };

            /// The set of `members`.
            pub const fn of(members: &[$member]) -> Self {
                let mut set = Self::NONE;
                let mut at = 0;
                while at < members.len() {
                    set = set.with(members[at]);
                    at += 1;
                }
                set
            }

            /// The members of the set, in the order of `ALL`.
            pub fn members(self) -> impl Iterator<Item = $member> {
                <$member>::ALL
                    .iter()
                    .copied()
                    .filter(move |member| self.contains(*member))
            }
        }
    };
    (
        @named
        $(#[$meta:meta])*
        $vis:vis struct $name:ident($field_vis:vis $repr:ty) {
            $($(#[$flag_meta:meta])* $flag:ident),+
        }
    ) => {
        $(#[$meta])*
        $vis struct $name($field_vis $repr);

        // One bit a flag: a flag past the bits of the integer stops the compilation.
        const _: () = ::core::assert!(
            [$(::core::stringify!($flag)),+].len() <= <$repr>::BITS as usize,
            "a set of flags holds more flags than its integer has bits"
        );

        $crate::define_flags!(@shared $name($repr), "flag", other: Self => other.0);

        impl $name {
            $crate::define_flags!(@flag 0; $($(#[$flag_meta])* $flag),+);
            /// Every flag.
            pub const ALL: Self = Self(0 $(| Self::$flag.0)+);

            /// Whether a flag of `other` is in this set.
            #[inline]
            pub const fn intersects(self, other: Self) -> bool {
                self.0 & other.0 != 0
            }
        }
    };
    // What both forms share, written once: the empty set, its default, and the operations on
    // `item`, whose bits are `bits` (the bits of a set, or the bit of a member).
    (@shared $name:ident($repr:ty), $what:literal, $item:ident: $arg:ty => $bits:expr) => {
        impl $name {
            #[doc = ::core::concat!("No ", $what, ": the default.")]
            pub const NONE: Self = Self(0);

            #[doc = ::core::concat!("The set with `", ::core::stringify!($item), "` added.")]
            #[must_use]
            #[inline]
            pub const fn with(self, $item: $arg) -> Self {
                Self(self.0 | $bits)
            }

            #[doc = ::core::concat!("The set with `", ::core::stringify!($item), "` taken out.")]
            #[must_use]
            #[inline]
            pub const fn without(self, $item: $arg) -> Self {
                Self(self.0 & !$bits)
            }

            #[doc = ::core::concat!("Whether `", ::core::stringify!($item), "` is all in the set.")]
            #[inline]
            pub const fn contains(self, $item: $arg) -> bool {
                self.0 & $bits == $bits
            }

            #[doc = ::core::concat!("Whether the set holds no ", $what, ".")]
            #[inline]
            pub const fn is_empty(self) -> bool {
                self.0 == 0
            }

            /// Its bits, as a word keeps them.
            #[inline]
            pub const fn bits(self) -> $repr {
                self.0
            }

            #[doc = ::core::concat!(
                "The ", $what, "s of the word `bits`, those it holds of `ALL`; ",
                "its other bits are dropped."
            )]
            #[inline]
            pub const fn of_bits(bits: $repr) -> Self {
                Self(bits & Self::ALL.0)
            }
        }

        impl ::core::default::Default for $name {
            /// The empty set, `NONE`.
            #[inline]
            fn default() -> Self {
                Self::NONE
            }
        }
    };
    // Each flag at the bit of its rank in the declaration: the rank counted one flag at a time.
    (@flag $rank:expr; $(#[$flag_meta:meta])* $flag:ident $(, $($rest:tt)*)?) => {
        $(#[$flag_meta])*
        pub const $flag: Self = Self(1 << ($rank));
        $crate::define_flags!(@flag $rank + 1; $($($rest)*)?);
    };
    (@flag $rank:expr;) => {};
}

#[cfg(test)]
mod tests {
    crate::define_flags! {
        /// A probe of named flags, with their words.
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        pub struct ProbeFlags(u16) {
            /// At bit 0.
            LOW => "low",
            /// At bit 1.
            MIDDLE => "middle",
            /// At bit 2.
            HIGH => "high",
        }
    }

    crate::define_flags! {
        /// A probe of named flags, without words.
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        pub struct ProbeBits(pub u8) {
            /// At bit 0.
            ZERO,
            /// At bit 1.
            ONE,
            /// At bit 2.
            TWO,
            /// At bit 3.
            THREE,
            /// At bit 4.
            FOUR,
            /// At bit 5.
            FIVE,
            /// At bit 6.
            SIX,
            /// At bit 7, the last of the byte.
            SEVEN,
        }
    }

    /// A probe of members.
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    pub enum ProbeMember {
        /// At bit 0.
        First,
        /// At bit 1.
        Second,
        /// At bit 2.
        Third,
    }

    impl ProbeMember {
        /// Every member, a slice.
        pub const ALL: &'static [ProbeMember] = &[Self::First, Self::Second, Self::Third];
    }

    crate::define_flags! {
        /// A probe of a set of members.
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        pub struct ProbeMembers(u8) of ProbeMember;
    }

    #[test]
    fn named_flags_sit_at_their_rank() {
        assert_eq!(ProbeFlags::LOW.bits(), 1);
        assert_eq!(ProbeFlags::MIDDLE.bits(), 1 << 1);
        assert_eq!(ProbeFlags::HIGH.bits(), 1 << 2);
        assert_eq!(ProbeFlags::ALL.bits(), 0b111);
        assert_eq!(ProbeFlags::NONE, ProbeFlags::default());
        assert_eq!(ProbeBits::ONE.0, 1 << 1);
        assert_eq!(ProbeBits::SEVEN.0, 1 << 7);
        assert_eq!(ProbeBits::ALL.0, u8::MAX);
    }

    #[test]
    fn named_flags_combine() {
        let set = ProbeFlags::LOW.with(ProbeFlags::HIGH);
        assert!(set.contains(ProbeFlags::LOW) && set.contains(ProbeFlags::HIGH));
        assert!(!set.contains(ProbeFlags::LOW.with(ProbeFlags::MIDDLE)));
        assert!(set.intersects(ProbeFlags::LOW.with(ProbeFlags::MIDDLE)));
        assert!(!set.intersects(ProbeFlags::MIDDLE));
        assert!(set.contains(ProbeFlags::NONE) && !set.intersects(ProbeFlags::NONE));
        assert_eq!(set.without(ProbeFlags::LOW), ProbeFlags::HIGH);
        assert!(set.without(set).is_empty() && !set.is_empty());
        assert_eq!(ProbeFlags::of_bits(u16::MAX), ProbeFlags::ALL);
        assert_eq!(ProbeFlags::of_bits(set.bits()), set);
        assert_eq!(ProbeBits::of_bits(0b10), ProbeBits::ONE);
    }

    #[test]
    fn named_flags_without_words_combine_alike() {
        let set = ProbeBits::NONE.with(ProbeBits::SEVEN);
        assert_eq!(set.bits(), 1 << 7);
        assert!(set.contains(ProbeBits::SEVEN) && !set.intersects(ProbeBits::ONE));
        assert!(set.without(ProbeBits::SEVEN).is_empty());
    }

    #[test]
    fn named_flags_say_their_words_in_order() {
        assert_eq!(
            ProbeFlags::WORDS,
            [
                (ProbeFlags::LOW, "low"),
                (ProbeFlags::MIDDLE, "middle"),
                (ProbeFlags::HIGH, "high"),
            ]
        );
        let words: Vec<_> = ProbeFlags::HIGH.with(ProbeFlags::LOW).words().collect();
        assert_eq!(words, ["low", "high"]);
        assert_eq!(ProbeFlags::NONE.words().count(), 0);
    }

    /// The next member of `member`, a whole `match`.
    fn next_member(member: ProbeMember) -> Option<ProbeMember> {
        match member {
            ProbeMember::First => Some(ProbeMember::Second),
            ProbeMember::Second => Some(ProbeMember::Third),
            ProbeMember::Third => None,
        }
    }

    #[test]
    fn a_whole_list_follows_the_chain() {
        crate::test_support::lists_every_variant(ProbeMember::First, ProbeMember::ALL, next_member);
    }

    /// A list without its first variant is refused: the chain starts at the first the test
    /// names, never at the head of the list.
    #[test]
    #[should_panic(expected = "the chain runs past the 2 variants of ALL")]
    fn a_list_without_its_first_variant_is_refused() {
        crate::test_support::lists_every_variant(
            ProbeMember::First,
            &[ProbeMember::Second, ProbeMember::Third],
            next_member,
        );
    }

    #[test]
    fn members_sit_at_their_discriminant() {
        assert_eq!(ProbeMembers::NONE, ProbeMembers::default());
        assert_eq!(ProbeMembers::ALL.bits(), 0b111);
        assert_eq!(ProbeMembers::of(ProbeMember::ALL), ProbeMembers::ALL);
        let set = ProbeMembers::of(&[ProbeMember::Third, ProbeMember::First]);
        assert_eq!(set.bits(), 0b101);
        assert!(set.contains(ProbeMember::Third) && !set.contains(ProbeMember::Second));
        assert_eq!(set.with(ProbeMember::Second), ProbeMembers::ALL);
        assert_eq!(set.without(ProbeMember::Third).bits(), 0b001);
        assert!(ProbeMembers::NONE.is_empty() && !set.is_empty());
        assert_eq!(ProbeMembers::of_bits(u8::MAX), ProbeMembers::ALL);
        assert_eq!(
            set.members().collect::<Vec<_>>(),
            [ProbeMember::First, ProbeMember::Third]
        );
    }
}
