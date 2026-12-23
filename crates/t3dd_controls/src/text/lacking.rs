//! The letters none of the fonts asked has (that of the text and those the system names in its
//! place): a box stands in the place of each, and the text says it, once for each writing, the
//! first time a line that holds one is laid out, so that the person knows which font to install.
//! A system lacks a whole writing far more often than one letter of it: a Linux with no font
//! added draws the Latin, Greek and Cyrillic letters, and none of the Japanese ones.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// A writing the message names.
struct Writing {
    /// Its name, as the message says it.
    name: &'static str,
    /// Its letters, by blocks: the first and the last number of each in Unicode.
    letters: &'static [(u32, u32)],
}

/// Fixed (standard): the writings of the languages of the interface, then others a name given by
/// the person often holds, by the blocks of Unicode that hold their letters.
const WRITINGS: [Writing; 12] = [
    Writing {
        name: "the Latin letters",
        letters: &[(0x0021, 0x02FF), (0x1E00, 0x1EFF)],
    },
    Writing {
        name: "the Cyrillic letters",
        letters: &[(0x0400, 0x052F)],
    },
    Writing {
        name: "the Arabic letters",
        letters: &[
            (0x0600, 0x06FF),
            (0x0750, 0x077F),
            (0x08A0, 0x08FF),
            (0xFB50, 0xFDFF),
            (0xFE70, 0xFEFC),
        ],
    },
    Writing {
        name: "the Devanagari letters of Hindi",
        letters: &[(0x0900, 0x097F)],
    },
    Writing {
        name: "the kana of Japanese",
        letters: &[(0x3040, 0x30FF), (0x31F0, 0x31FF)],
    },
    Writing {
        name: "the hangul of Korean",
        letters: &[(0x1100, 0x11FF), (0x3130, 0x318F), (0xAC00, 0xD7AF)],
    },
    Writing {
        name: "the ideographs and the punctuation of Chinese and Japanese",
        letters: &[
            (0x3000, 0x303F),
            (0x3200, 0x33FF),
            (0x3400, 0x4DBF),
            (0x4E00, 0x9FFF),
            (0xF900, 0xFAFF),
            (0xFF00, 0xFFEF),
            (0x2_0000, 0x3_FFFF),
        ],
    },
    Writing {
        name: "the Greek letters",
        letters: &[(0x0370, 0x03FF), (0x1F00, 0x1FFF)],
    },
    Writing {
        name: "the Hebrew letters",
        letters: &[(0x0590, 0x05FF), (0xFB1D, 0xFB4F)],
    },
    Writing {
        name: "the Thai letters",
        letters: &[(0x0E00, 0x0E7F)],
    },
    Writing {
        name: "the accents and the marks",
        letters: &[(0x0300, 0x036F)],
    },
    Writing {
        name: "the signs and the emoji",
        letters: &[(0x2000, 0x2BFF), (0x1_F000, 0x1_FAFF)],
    },
];

/// The name of what belongs to none of [`WRITINGS`].
const OTHER: &str = "another writing or a sign";

/// The writings already said, one place each in [`WRITINGS`], the last for all the others. Its
/// clones are one: the texts of the same fonts, at other densities, say a writing once among them.
#[derive(Clone, Debug, Default)]
pub(super) struct Lacking {
    said: Arc<[AtomicBool; WRITINGS.len() + 1]>,
}

impl Lacking {
    /// Says on the error output that none of the fonts asked has `character`, unless its writing
    /// was said already.
    pub(super) fn say(&self, character: char) {
        // Relaxed: the place holds no other data to order.
        if !self.said[writing_of(character)].swap(true, Ordering::Relaxed) {
            t3dd_base::say_error!("t3dd_controls: {}", message(character));
        }
    }

    /// Whether the writing of `character` was said.
    #[cfg(test)]
    pub(super) fn has_said(&self, character: char) -> bool {
        self.said[writing_of(character)].load(Ordering::Relaxed)
    }
}

/// The place of the writing of `character` in [`WRITINGS`]; past its end for any other.
fn writing_of(character: char) -> usize {
    let number = u32::from(character);
    WRITINGS
        .iter()
        .position(|writing| {
            writing
                .letters
                .iter()
                .any(|(first, last)| (*first..=*last).contains(&number))
        })
        .unwrap_or(WRITINGS.len())
}

/// What the person reads when none of the fonts asked has `character`: what is lacking, what is
/// drawn in its place, what to do.
pub(super) fn message(character: char) -> String {
    let name = WRITINGS
        .get(writing_of(character))
        .map_or(OTHER, |writing| writing.name);
    format!(
        "none of the fonts asked has the letter U+{:04X} ({name}): a box is drawn in its \
         place, and in that of any other letter lacking; install a font that has these \
         letters, then open the program again",
        u32::from(character)
    )
}
