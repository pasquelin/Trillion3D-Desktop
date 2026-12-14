//! The word of a closed choice in a tape of commands.

/// Writes, for a closed choice a tape holds by its rank, `word`, its word, and with `read`,
/// `of_word`, the choice a word says (`None` for a word no choice has): the one writing of the
/// passage between the table of a choice and a word of a tape, for the formats here and for the
/// choices of the layer (`t3dd_gpu`). Every rank fits a word: the table holds at most
/// `t3dd_base::CHOICE_RANKS` choices, checked by the compiler.
#[macro_export]
macro_rules! tape_word {
    ($vis:vis $ty:ident) => {
        impl $ty {
            /// Its word in a tape: its rank, which a word holds whole.
            $vis const fn word(self) -> u32 {
                self.rank() as u32
            }
        }
    };
    ($vis:vis $ty:ident, read $($read_vis:tt)*) => {
        $crate::tape_word!($vis $ty);

        impl $ty {
            /// The choice the word `word` says; `None` for a word no choice has.
            $($read_vis)* fn of_word(word: u32) -> Option<Self> {
                usize::try_from(word).ok().and_then(Self::from_rank)
            }
        }
    };
}
