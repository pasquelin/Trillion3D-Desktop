//! The letters no font of the system has: a box stands in the place of each, and the text says it,
//! once for each writing, the first time a line that holds one is laid out, so that the person
//! knows which font to install. A system lacks a whole writing far more often than one letter of
//! it: a Linux with no font added draws the Latin, Greek and Cyrillic letters, and none of the
//! Japanese ones.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// A writing the message names.
struct Writing {
    /// Its name, as the message says it.
    name: &'static str,
    /// Its letters, by blocks: the first and the last number of each in Unicode.
    letters: &'static [(u32, u32)],
}

/// Fixed (standard): the writings of the languages of the interface, by the blocks of Unicode that
/// hold their letters.
const WRITINGS: [Writing; 7] = [
    Writing {
        name: "the Latin letters",
        letters: &[(0x0021, 0x024F), (0x1E00, 0x1EFF)],
    },
    Writing {
        name: "the Cyrillic letters",
        letters: &[(0x0400, 0x052F)],
    },
    Writing {
        name: "the Arabic letters",
        letters: &[(0x0600, 0x06FF), (0x0750, 0x077F), (0x08A0, 0x08FF)],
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
        name: "the ideographs of Chinese and Japanese",
        letters: &[(0x3400, 0x4DBF), (0x4E00, 0x9FFF), (0x2_0000, 0x3_FFFF)],
    },
];

/// The name of what belongs to none of [`WRITINGS`]: another writing, a sign, an emoji.
const OTHER: &str = "another writing or a sign";

/// The writings already said, one place each in [`WRITINGS`], the last for all the others. Its
/// clones are one: the texts of the same fonts, at other densities, say a writing once among them.
#[derive(Clone, Debug, Default)]
pub(super) struct Lacking {
    said: Arc<[AtomicBool; WRITINGS.len() + 1]>,
}

impl Lacking {
    /// Says on the error output that no font has `character`, unless its writing was said already.
    pub(super) fn say(&self, character: char) {
        // Relaxed: the place holds no other data to order.
        if !self.said[writing_of(character)].swap(true, Ordering::Relaxed) {
            eprintln!("t3dd_controls: {}", message(character));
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

/// What the person reads when no font has `character`: what is lacking, what is drawn in its
/// place, what to do.
pub(super) fn message(character: char) -> String {
    let name = WRITINGS
        .get(writing_of(character))
        .map_or(OTHER, |writing| writing.name);
    format!(
        "no font of the system has the letter U+{:04X} ({name}): a box is drawn in its place, and in \
         that of any other letter lacking; install a font that has these letters, then open the \
         program again",
        u32::from(character)
    )
}
