//! The one writing of the table of a closed choice (`docs/design/core.md` amendment 78): its
//! variants listed once, and the rank of each, checked against the enumeration by the compiler.

/// Declares the table of a closed choice, an enumeration of variants without fields: `ALL`,
/// every variant in the order it is written, and `rank`, the place of a variant in `ALL`, by
/// an exhaustive `match`. What a setting, a reflected value or a byte holds a choice as is its
/// rank, written by `rank` and read back from `ALL`: one numbering, never the number of a
/// variant on one side and its place in a table on the other.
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
/// assert_eq!(Side::ALL[Side::Left.rank()], Side::Left);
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
/// Meant for public types: `ALL` and `rank` are public.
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
