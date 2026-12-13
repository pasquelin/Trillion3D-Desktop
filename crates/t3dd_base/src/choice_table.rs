//! The one writing of the table of a closed choice (`docs/design/core.md` amendment 78): its
//! variants listed once, and the rank of each, checked against the enumeration by the compiler.

/// Declares the table of a closed choice, an enumeration of variants without fields: `ALL`,
/// every variant in the order it is written, `rank`, the place of a variant in `ALL`, by an
/// exhaustive `match`, and `from_rank`, the variant of a rank. What a setting, a reflected value,
/// a byte or a word holds a choice as is its rank, written by `rank` and read back by
/// `from_rank`: one numbering, never the number of a variant on one side and its place in a
/// table on the other. `#[derive(SettingChoice)]` gives a choice of a crate that sees the
/// settings the same three, from its variants themselves.
///
/// The compiler checks the list: a variant left out of it stops the compilation (`rank`
/// matches every variant, without a wildcard), and so do a variant listed twice and a list
/// out of the order the variants are written (checked on their discriminants, so that the
/// rank is also the one a derivation numbering the variants in their order gives).
///
/// ```
/// #[derive(Clone, Copy, PartialEq, Eq, Debug)]
/// pub enum Side {
///     /// Left.
///     Left,
///     /// Right.
///     Right,
/// }
/// t3dd_base::define_choice_table!(Side { Left, Right });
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
/// The type is `Copy`. Meant for public types: `ALL`, `rank` and `from_rank` are public.
#[macro_export]
macro_rules! define_choice_table {
    ($ty:ident { $($variant:ident),+ $(,)? }) => {
        impl $ty {
            /// Fixed (structure): every choice, in the order its variants are written, each
            /// at its rank (`rank`).
            pub const ALL: [Self; [$(stringify!($variant)),+].len()] = [$(Self::$variant),+];

            /// Its rank in `ALL`, the order its variants are written: what a setting, a
            /// reflected value or a byte holds it as.
            pub const fn rank(self) -> usize {
                $crate::define_choice_table!(@rank self, [] [$($variant)+] [])
            }

            /// The choice of rank `rank` in `ALL`, as `rank` gives it; `None` past the last.
            pub const fn from_rank(rank: usize) -> ::core::option::Option<Self> {
                if rank < Self::ALL.len() {
                    ::core::option::Option::Some(Self::ALL[rank])
                } else {
                    ::core::option::Option::None
                }
            }
        }

        // Each variant at its rank, once, in the order the variants are written.
        const _: () = {
            let mut rank = 0;
            while rank < $ty::ALL.len() {
                assert!(
                    $ty::ALL[rank].rank() == rank,
                    "a variant is listed twice in the table of a closed choice"
                );
                assert!(
                    $ty::ALL[rank] as isize - $ty::ALL[0] as isize == rank as isize,
                    "the table of a closed choice lists its variants in the order they are written"
                );
                rank += 1;
            }
        };
    };
    // One arm per variant, its rank the number of the variants before it.
    (@rank $choice:ident, [$($before:ident)*] [$first:ident $($rest:ident)*] [$($arms:tt)*]) => {
        $crate::define_choice_table!(
            @rank $choice,
            [$($before)* $first]
            [$($rest)*]
            [$($arms)* Self::$first => <[&str]>::len(&[$(stringify!($before)),*]),]
        )
    };
    (@rank $choice:ident, [$($before:ident)*] [] [$($arms:tt)*]) => {
        match $choice {
            $($arms)*
        }
    };
}
