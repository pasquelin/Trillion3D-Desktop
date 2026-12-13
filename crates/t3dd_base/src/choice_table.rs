//! The one writing of the table of a closed choice (`docs/design/core.md` amendment 78): its
//! variants listed once, and the rank of each, checked against the enumeration by the compiler.

/// Declares the table of a closed choice, an enumeration of variants without fields whose first
/// variant is numbered 0: `ALL`, every variant in the order it is written, and `rank`, the place
/// of a variant in `ALL`, which is also its number. With the word `read` after the variants, it
/// also writes `from_rank`, the variant of a rank, for a type whose rank is read back (from a
/// setting, a reflected value, a byte or a word). What is stored of a choice is its rank, written
/// by `rank` and read back by `from_rank`: one numbering, never the number of a variant on one
/// side and its place in a table on the other. `pub(crate)` before the type keeps the table
/// inside its crate, for a type nothing outside it reads by its rank. `#[derive(SettingChoice)]`
/// gives a choice of a crate that sees the settings the same table when it is asked for it, by
/// `#[setting_choice(table)]` or `#[setting_choice(table, read)]`.
///
/// For a choice whose texts another crate gives (the reflection of a choice of a crate that does
/// not see it), the enumeration itself is written inside the macro, followed by `read docs`: the
/// macro writes it as it is, its table with `from_rank`, and `VARIANT_DOCS`, the words of the
/// `///` of each variant at its rank. The text of a variant is so written once, where the variant
/// is; a constant, it is in no build that does not read it.
///
/// The compiler checks the list: a variant left out of it stops the compilation (`rank`
/// matches every variant, without a wildcard), and so do a variant listed twice, a list out of
/// the order the variants are written and a first variant not numbered 0 (checked on their
/// discriminants, so that the rank is the number of the variant, the one a derivation numbering
/// the variants in their order also gives, and `as` never disagrees with it).
///
/// ```
/// #[derive(Clone, Copy, PartialEq, Eq, Debug)]
/// pub enum Side {
///     /// Left.
///     Left,
///     /// Right.
///     Right,
/// }
/// t3dd_base::define_choice_table!(Side { Left, Right } read);
/// assert_eq!(Side::ALL, [Side::Left, Side::Right]);
/// assert_eq!(Side::Right.rank(), 1);
/// assert_eq!(Side::from_rank(Side::Left.rank()), Some(Side::Left));
/// assert_eq!(Side::from_rank(2), None);
/// ```
///
/// A variant left out stops the compilation:
///
/// ```compile_fail
/// #[derive(Clone, Copy, PartialEq, Eq, Debug)]
/// pub enum Side {
///     /// Left.
///     Left,
///     /// Right.
///     Right,
/// }
/// t3dd_base::define_choice_table!(Side { Left });
/// ```
///
/// And so does a list out of the order the variants are written:
///
/// ```compile_fail
/// #[derive(Clone, Copy, PartialEq, Eq, Debug)]
/// pub enum Side {
///     /// Left.
///     Left,
///     /// Right.
///     Right,
/// }
/// t3dd_base::define_choice_table!(Side { Right, Left });
/// ```
///
/// And a first variant not numbered 0:
///
/// ```compile_fail
/// #[derive(Clone, Copy, PartialEq, Eq, Debug)]
/// pub enum Side {
///     /// Left.
///     Left = 1,
///     /// Right.
///     Right,
/// }
/// t3dd_base::define_choice_table!(Side { Left, Right });
/// ```
///
/// Without `read`, no `from_rank`:
///
/// ```compile_fail
/// #[derive(Clone, Copy, PartialEq, Eq, Debug)]
/// pub enum Side {
///     /// Left.
///     Left,
///     /// Right.
///     Right,
/// }
/// t3dd_base::define_choice_table!(Side { Left, Right });
/// let _ = Side::from_rank(0);
/// ```
///
/// With its texts:
///
/// ```
/// t3dd_base::define_choice_table! {
///     /// A side.
///     #[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
///     pub enum Side {
///         /// The left side,
///         /// on two lines.
///         #[default]
///         Left,
///         /// The right side.
///         Right,
///     }
///     read docs
/// }
/// assert_eq!(Side::VARIANT_DOCS, ["The left side, on two lines.", "The right side."]);
/// assert_eq!(Side::from_rank(1), Some(Side::Right));
/// assert_eq!(Side::default(), Side::Left);
/// ```
///
/// The type is `Copy`.
#[macro_export]
macro_rules! define_choice_table {
    (
        $(#[$($attr:tt)*])*
        pub enum $ty:ident {
            $($(#[$($variant_attr:tt)*])* $variant:ident),+ $(,)?
        }
        read docs
    ) => {
        $(#[$($attr)*])*
        pub enum $ty {
            $($(#[$($variant_attr)*])* $variant),+
        }

        $crate::define_choice_table!(@table [pub] $ty [$($variant)+]);
        $crate::define_choice_table!(@read [pub] $ty);

        impl $ty {
            /// Fixed (structure): the words of the `///` of each variant, its lines joined by a
            /// space, at its rank in `ALL`: the one writing of the text a description gives it.
            pub const VARIANT_DOCS: [&'static str; [$(stringify!($variant)),+].len()] =
                [$($crate::define_choice_table!(@doc [] $(#[$($variant_attr)*])*)),+];
        }
    };
    (pub(crate) $ty:ident { $($variant:ident),+ $(,)? } read) => {
        $crate::define_choice_table!(@table [pub(crate)] $ty [$($variant)+]);
        $crate::define_choice_table!(@read [pub(crate)] $ty);
    };
    (pub(crate) $ty:ident { $($variant:ident),+ $(,)? }) => {
        $crate::define_choice_table!(@table [pub(crate)] $ty [$($variant)+]);
    };
    ($ty:ident { $($variant:ident),+ $(,)? } read) => {
        $crate::define_choice_table!(@table [pub] $ty [$($variant)+]);
        $crate::define_choice_table!(@read [pub] $ty);
    };
    ($ty:ident { $($variant:ident),+ $(,)? }) => {
        $crate::define_choice_table!(@table [pub] $ty [$($variant)+]);
    };
    (@table [$($vis:tt)+] $ty:ident [$($variant:ident)+]) => {
        impl $ty {
            /// Fixed (structure): every choice, in the order its variants are written, each
            /// at its rank (`rank`).
            $($vis)+ const ALL: [Self; [$(stringify!($variant)),+].len()] = [$(Self::$variant),+];

            /// Its rank in `ALL`, the order its variants are written, which is also its number:
            /// what a setting, a reflected value or a byte holds it as.
            $($vis)+ const fn rank(self) -> usize {
                match self {
                    $(Self::$variant)|+ => (self as isize - Self::ALL[0] as isize) as usize,
                }
            }
        }

        // The first variant numbered 0, then each variant at its rank, once, in the order the
        // variants are written.
        const _: () = {
            assert!(
                $ty::ALL[0] as isize == 0,
                "the first variant of a closed choice is numbered 0"
            );
            let mut rank = 0;
            while rank < $ty::ALL.len() {
                assert!(
                    $ty::ALL[rank] as isize == rank as isize,
                    "the table of a closed choice lists each variant once, in the order they \
                     are written"
                );
                rank += 1;
            }
        };
    };
    (@read [$($vis:tt)+] $ty:ident) => {
        impl $ty {
            /// The choice of rank `rank` in `ALL`, as `rank` gives it; `None` past the last.
            $($vis)+ const fn from_rank(rank: usize) -> ::core::option::Option<Self> {
                if rank < Self::ALL.len() {
                    ::core::option::Option::Some(Self::ALL[rank])
                } else {
                    ::core::option::Option::None
                }
            }
        }
    };
    (@doc [$($line:literal)*] #[doc = $doc:literal] $($rest:tt)*) => {
        $crate::define_choice_table!(@doc [$($line)* $doc] $($rest)*)
    };
    (@doc [$($line:literal)*] #[$($other:tt)*] $($rest:tt)*) => {
        $crate::define_choice_table!(@doc [$($line)*] $($rest)*)
    };
    (@doc [$($line:literal)*]) => {
        ::core::concat!($($line),*).trim_ascii()
    };
}
