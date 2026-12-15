//! The one writing of the table of a closed choice (`docs/design/core.md` amendment 78): its
//! variants listed once, and the rank of each, checked against the enumeration by the compiler.

/// Fixed (structure): the most variants a closed choice holds, so that every rank fits a byte
/// (`define_choice_table!`, and `#[derive(SettingChoice)]` when it writes the table).
pub const CHOICE_RANKS: usize = u8::MAX as usize + 1;

/// Declares the table of a closed choice, an enumeration of variants without fields whose first
/// variant is numbered 0: `ALL`, every variant in the order it is written, and `rank`, the place
/// of a variant in `ALL`, which is also its number. With the word `read` after the variants, it
/// also writes `from_rank`, the variant of a rank, for a type whose rank is read back (from a
/// setting, a reflected value or a word). With the word `byte` after them (`read byte`, or
/// `byte` alone for a type whose byte is never read back), it writes `byte`, the rank as a byte,
/// and with `read` `from_byte`, the variant of a byte: the one conversion of a rank to the byte
/// an atomic or a packed word holds, and back. With the word `word` (`read word`, `read byte
/// word`, or `word` alone), it writes `word`, the rank as a number of 32 bits, and with `read`
/// `from_word`, the variant of such a number: the same passage for a choice held in a word of 32
/// bits (an atomic, a word of a tape of commands). With the word `wide`, it writes `wide_word`,
/// the rank as a number of 64 bits, and with `read` `from_wide_word`, the variant of such a
/// number: the same passage for a choice held in a word of 64 bits (a record of a ring, the
/// words of an event, a board). The widths come after `read`, in any order (`read byte word
/// wide`). What is stored of a choice is its rank,
/// written by `rank` (or `byte`, `word`, `wide_word`) and read back by `from_rank` (or
/// `from_byte`, `from_word`, `from_wide_word`): one numbering, never the number of a variant on one side and its place in a
/// table on the other. `pub(crate)` before the type keeps the table inside its crate, for a type
/// nothing outside it reads by its rank; with `read word pub` after its variants, all but
/// `from_word`, public, for a choice another crate reads from a word without ever naming it by
/// its rank. `#[derive(SettingChoice)]` gives a choice of
/// a crate that sees the settings the same table when it is asked for it, by
/// `#[setting_choice(table)]` or `#[setting_choice(table, read)]`, with its byte by the word
/// `byte`, kept inside its crate by the word `crate` (`#[setting_choice(table, read, byte,
/// crate)]`).
///
/// For a choice whose texts another crate gives (the reflection of a choice of a crate that does
/// not see it), the enumeration itself is written inside the macro, followed by `read docs` (or
/// `read byte docs`): the macro writes it as it is, its table with `from_rank` (and its byte),
/// and `VARIANT_DOCS`, the words of the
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
/// With its byte:
///
/// ```
/// #[derive(Clone, Copy, PartialEq, Eq, Debug)]
/// pub enum Side {
///     /// Left.
///     Left,
///     /// Right.
///     Right,
/// }
/// t3dd_base::define_choice_table!(Side { Left, Right } read byte);
/// assert_eq!(Side::Right.byte(), 1);
/// assert_eq!(Side::from_byte(Side::Left.byte()), Some(Side::Left));
/// assert_eq!(Side::from_byte(2), None);
/// ```
///
/// With its word of 32 bits:
///
/// ```
/// #[derive(Clone, Copy, PartialEq, Eq, Debug)]
/// pub enum Side {
///     /// Left.
///     Left,
///     /// Right.
///     Right,
/// }
/// t3dd_base::define_choice_table!(Side { Left, Right } read word);
/// assert_eq!(Side::Right.word(), 1);
/// assert_eq!(Side::from_word(Side::Left.word()), Some(Side::Left));
/// assert_eq!(Side::from_word(2), None);
/// assert_eq!(Side::from_word(u32::MAX), None);
/// ```
///
/// With its word of 64 bits:
///
/// ```
/// #[derive(Clone, Copy, PartialEq, Eq, Debug)]
/// pub enum Side {
///     /// Left.
///     Left,
///     /// Right.
///     Right,
/// }
/// t3dd_base::define_choice_table!(Side { Left, Right } read byte wide);
/// assert_eq!(Side::Right.wide_word(), 1);
/// assert_eq!(Side::from_wide_word(Side::Left.wide_word()), Some(Side::Left));
/// assert_eq!(Side::from_byte(Side::Right.byte()), Some(Side::Right));
/// assert_eq!(Side::from_wide_word(2), None);
/// assert_eq!(Side::from_wide_word(u64::MAX), None);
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
/// Every rank fits a byte: a table holds at most [`CHOICE_RANKS`](crate::CHOICE_RANKS)
/// variants, checked by the compiler, so that `byte`, and any conversion of a rank to a wider
/// integer, never loses a bit. A site that stores a rank in a byte or a word needs no guard of
/// its own; only a rank plus one asks for one.
///
/// ```compile_fail,E0080
/// t3dd_base::define_choice_table! {
///     #[derive(Clone, Copy)]
///     pub enum Wide {
///         V0, V1, V2, V3, V4, V5, V6, V7, V8, V9, V10, V11, V12, V13, V14, V15, V16, V17, V18,
///         V19, V20, V21, V22, V23, V24, V25, V26, V27, V28, V29, V30, V31, V32, V33, V34, V35,
///         V36, V37, V38, V39, V40, V41, V42, V43, V44, V45, V46, V47, V48, V49, V50, V51, V52,
///         V53, V54, V55, V56, V57, V58, V59, V60, V61, V62, V63, V64, V65, V66, V67, V68, V69,
///         V70, V71, V72, V73, V74, V75, V76, V77, V78, V79, V80, V81, V82, V83, V84, V85, V86,
///         V87, V88, V89, V90, V91, V92, V93, V94, V95, V96, V97, V98, V99, V100, V101, V102,
///         V103, V104, V105, V106, V107, V108, V109, V110, V111, V112, V113, V114, V115, V116,
///         V117, V118, V119, V120, V121, V122, V123, V124, V125, V126, V127, V128, V129, V130,
///         V131, V132, V133, V134, V135, V136, V137, V138, V139, V140, V141, V142, V143, V144,
///         V145, V146, V147, V148, V149, V150, V151, V152, V153, V154, V155, V156, V157, V158,
///         V159, V160, V161, V162, V163, V164, V165, V166, V167, V168, V169, V170, V171, V172,
///         V173, V174, V175, V176, V177, V178, V179, V180, V181, V182, V183, V184, V185, V186,
///         V187, V188, V189, V190, V191, V192, V193, V194, V195, V196, V197, V198, V199, V200,
///         V201, V202, V203, V204, V205, V206, V207, V208, V209, V210, V211, V212, V213, V214,
///         V215, V216, V217, V218, V219, V220, V221, V222, V223, V224, V225, V226, V227, V228,
///         V229, V230, V231, V232, V233, V234, V235, V236, V237, V238, V239, V240, V241, V242,
///         V243, V244, V245, V246, V247, V248, V249, V250, V251, V252, V253, V254, V255, V256,
///     }
///     read docs
/// }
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
        $crate::define_choice_table!(@words [pub] $ty [read]);

        impl $ty {
            /// Fixed (structure): the words of the `///` of each variant, its lines joined by a
            /// space, at its rank in `ALL`: the one writing of the text a description gives it.
            pub const VARIANT_DOCS: [&'static str; [$(stringify!($variant)),+].len()] =
                [$($crate::define_choice_table!(@doc [] $(#[$($variant_attr)*])*)),+];
        }
    };
    (
        $(#[$($attr:tt)*])*
        pub enum $ty:ident {
            $($(#[$($variant_attr:tt)*])* $variant:ident),+ $(,)?
        }
        read byte docs
    ) => {
        $crate::define_choice_table! {
            $(#[$($attr)*])*
            pub enum $ty {
                $($(#[$($variant_attr)*])* $variant),+
            }
            read docs
        }
        $crate::define_choice_table!(@words [pub] $ty [byte]);
        $crate::define_choice_table!(@from_byte [pub] $ty);
    };
    (pub(crate) $ty:ident { $($variant:ident),+ $(,)? } read word pub) => {
        $crate::define_choice_table!(@table [pub(crate)] $ty [$($variant)+]);
        $crate::define_choice_table!(@words [pub(crate)] $ty [read]);
        $crate::define_choice_table!(@words [pub(crate)] $ty [word]);
        $crate::define_choice_table!(@from_word [pub] $ty);
    };
    (pub(crate) $ty:ident { $($variant:ident),+ $(,)? } $($word:ident)*) => {
        $crate::define_choice_table!(@table [pub(crate)] $ty [$($variant)+]);
        $crate::define_choice_table!(@words [pub(crate)] $ty [$($word)*]);
    };
    ($ty:ident { $($variant:ident),+ $(,)? } $($word:ident)*) => {
        $crate::define_choice_table!(@table [pub] $ty [$($variant)+]);
        $crate::define_choice_table!(@words [pub] $ty [$($word)*]);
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
                    $(Self::$variant)|+ => self as usize,
                }
            }
        }

        // The first variant numbered 0, then each variant at its rank, once, in the order the
        // variants are written; and every rank held by a byte.
        const _: () = {
            assert!(
                $ty::ALL.len() <= $crate::CHOICE_RANKS,
                "a closed choice holds at most `CHOICE_RANKS` variants: every rank fits a byte"
            );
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
    // The words after the variants: `read` first, if asked, then the widths (`byte`, `word`,
    // `wide`), each writing its rank in that width and, with `read`, its way back.
    (@words $vis:tt $ty:ident []) => {};
    (@words [$($vis:tt)+] $ty:ident [read $($width:ident)*]) => {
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
        $crate::define_choice_table!(@widths [$($vis)+] $ty [read] [$($width)*]);
    };
    (@words $vis:tt $ty:ident [$($width:ident)+]) => {
        $crate::define_choice_table!(@widths $vis $ty [] [$($width)+]);
    };
    (@widths $vis:tt $ty:ident $read:tt []) => {};
    (@widths [$($vis:tt)+] $ty:ident $read:tt [byte $($rest:ident)*]) => {
        impl $ty {
            /// Its rank as a byte, what an atomic or a packed word holds it as: never a lost
            /// bit, a table holding at most `CHOICE_RANKS` variants.
            $($vis)+ const fn byte(self) -> u8 {
                self.rank() as u8
            }
        }
        $crate::define_choice_table!(@back byte [$($vis)+] $ty $read);
        $crate::define_choice_table!(@widths [$($vis)+] $ty $read [$($rest)*]);
    };
    (@widths [$($vis:tt)+] $ty:ident $read:tt [word $($rest:ident)*]) => {
        impl $ty {
            /// Its rank as a number of 32 bits, what an atomic or a word of 32 bits holds it as:
            /// never a lost bit, a table holding at most `CHOICE_RANKS` variants.
            $($vis)+ const fn word(self) -> u32 {
                self.rank() as u32
            }
        }
        $crate::define_choice_table!(@back word [$($vis)+] $ty $read);
        $crate::define_choice_table!(@widths [$($vis)+] $ty $read [$($rest)*]);
    };
    (@widths [$($vis:tt)+] $ty:ident $read:tt [wide $($rest:ident)*]) => {
        impl $ty {
            /// Its rank as a number of 64 bits, what a word of a record, of an event or of a
            /// board holds it as: never a lost bit.
            $($vis)+ const fn wide_word(self) -> u64 {
                self.rank() as u64
            }
        }
        $crate::define_choice_table!(@back wide [$($vis)+] $ty $read);
        $crate::define_choice_table!(@widths [$($vis)+] $ty $read [$($rest)*]);
    };
    (@back $width:ident $vis:tt $ty:ident []) => {};
    (@back byte $vis:tt $ty:ident [read]) => {
        $crate::define_choice_table!(@from_byte $vis $ty);
    };
    (@back word $vis:tt $ty:ident [read]) => {
        $crate::define_choice_table!(@from_word $vis $ty);
    };
    (@back wide [$($vis:tt)+] $ty:ident [read]) => {
        impl $ty {
            /// The choice of the number `word`, as `wide_word` gives it; `None` past the last.
            $($vis)+ const fn from_wide_word(word: u64) -> ::core::option::Option<Self> {
                // Compared as 64 bits first: a `usize` narrower than a word would cut it.
                if word < Self::ALL.len() as u64 {
                    Self::from_rank(word as usize)
                } else {
                    ::core::option::Option::None
                }
            }
        }
    };
    (@from_word [$($vis:tt)+] $ty:ident) => {
        impl $ty {
            /// The choice of the number `word`, as `word` gives it; `None` past the last.
            $($vis)+ const fn from_word(word: u32) -> ::core::option::Option<Self> {
                // Compared as 32 bits first: a `usize` narrower than a word would cut it.
                if word < Self::ALL.len() as u32 {
                    Self::from_rank(word as usize)
                } else {
                    ::core::option::Option::None
                }
            }
        }
    };
    (@from_byte [$($vis:tt)+] $ty:ident) => {
        impl $ty {
            /// The choice of the byte `byte`, as `byte` gives it; `None` past the last.
            $($vis)+ const fn from_byte(byte: u8) -> ::core::option::Option<Self> {
                Self::from_rank(byte as usize)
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
