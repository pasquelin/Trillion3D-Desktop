//! The letters none of the fonts asked has (that of the text and those the system names in its
//! place): a box stands in the place of each, and the text says it, once for each writing, the
//! first time a line that holds one is laid out, so that the person knows which font to install.
//! A system lacks a whole writing far more often than one letter of it: a Linux with no font
//! added draws the Latin, Greek and Cyrillic letters, and none of the Japanese ones.

use std::fmt::Write as _;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use super::{IDEOGRAPHS, ScriptCode};

/// A writing the message names.
pub(super) struct Writing {
    /// Its name, as the message says it.
    name: &'static str,
    /// Its name in Unicode, the same in every language: the word that finds a font of it.
    script: &'static str,
    /// Whether a font in the forms of a language (Chinese, Japanese, Korean) is made for it: asked
    /// first for its letters, and last for those of any other writing.
    regional: bool,
    /// The scripts its letters are laid out under (ISO 15924).
    pub(super) scripts: &'static [ScriptCode],
    /// A letter of it: a font that has it draws the writing.
    pub(super) sample: char,
    /// Its letters, by blocks: the first and the last number of each in Unicode.
    letters: &'static [(u32, u32)],
}

/// Fixed (standard): the writings of the languages of the interface, then others a name given by
/// the person often holds, by the blocks of Unicode that hold their letters.
const WRITINGS: [Writing; 12] = [
    Writing {
        name: "the Latin letters",
        script: "Latin",
        regional: false,
        scripts: &[*b"Latn"],
        sample: 'a',
        letters: &[(0x0021, 0x02FF), (0x1E00, 0x1EFF)],
    },
    Writing {
        name: "the Cyrillic letters",
        script: "Cyrillic",
        regional: false,
        scripts: &[*b"Cyrl"],
        sample: 'я',
        letters: &[(0x0400, 0x052F)],
    },
    Writing {
        name: "the Arabic letters",
        script: "Arabic",
        regional: false,
        scripts: &[*b"Arab"],
        sample: '\u{627}',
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
        script: "Devanagari",
        regional: false,
        scripts: &[*b"Deva"],
        sample: '\u{915}',
        letters: &[(0x0900, 0x097F)],
    },
    Writing {
        name: "the kana of Japanese",
        script: "Hiragana, Katakana",
        regional: true,
        scripts: &[*b"Hira", *b"Kana"],
        sample: 'あ',
        letters: &[(0x3040, 0x30FF), (0x31F0, 0x31FF)],
    },
    Writing {
        name: "the hangul of Korean",
        script: "Hangul",
        regional: true,
        scripts: &[*b"Hang"],
        sample: '한',
        letters: &[(0x1100, 0x11FF), (0x3130, 0x318F), (0xAC00, 0xD7AF)],
    },
    Writing {
        name: "the ideographs and the punctuation of Chinese and Japanese",
        script: "Han",
        regional: true,
        scripts: &[IDEOGRAPHS, *b"Bopo"],
        sample: '中',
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
        script: "Greek",
        regional: false,
        scripts: &[*b"Grek"],
        sample: 'α',
        letters: &[(0x0370, 0x03FF), (0x1F00, 0x1FFF)],
    },
    Writing {
        name: "the Hebrew letters",
        script: "Hebrew",
        regional: false,
        scripts: &[*b"Hebr"],
        sample: '\u{5D0}',
        letters: &[(0x0590, 0x05FF), (0xFB1D, 0xFB4F)],
    },
    Writing {
        name: "the Thai letters",
        script: "Thai",
        regional: false,
        scripts: &[*b"Thai"],
        sample: '\u{E01}',
        letters: &[(0x0E00, 0x0E7F)],
    },
    Writing {
        name: "the accents and the marks",
        script: "Combining marks",
        regional: false,
        scripts: &[IDEOGRAPHS],
        sample: '\u{301}',
        letters: &[(0x0300, 0x036F)],
    },
    Writing {
        name: "the signs and the emoji",
        script: "Symbols",
        regional: false,
        scripts: &[IDEOGRAPHS],
        sample: '→',
        letters: &[(0x2000, 0x2BFF), (0x1_F000, 0x1_FAFF)],
    },
];

/// The name of what belongs to none of [`WRITINGS`].
const OTHER: &str = "another writing or a sign";

/// Its name in Unicode.
const OTHER_SCRIPT: &str = "Common";

/// The first letter that lacked in each writing (its number; 0, none did), one place each in
/// [`WRITINGS`], the last for all the others. Its clones are one: the texts of the same fonts, at
/// other densities, say a writing once among them.
#[derive(Clone, Debug, Default)]
pub(super) struct Lacking {
    letters: Arc<[AtomicU32; WRITINGS.len() + 1]>,
}

impl Lacking {
    /// Keeps that none of the fonts asked has `character`, and says it on the error output, unless
    /// its writing was said already.
    pub(super) fn say(&self, character: char) {
        // Relaxed: the place holds no other data to order.
        let place = &self.letters[writing_of(character)];
        let kept = place.compare_exchange(
            0,
            u32::from(character),
            Ordering::Relaxed,
            Ordering::Relaxed,
        );
        if kept.is_ok() {
            t3dd_base::say_error!("t3dd_controls: {}", message(character));
        }
    }

    /// Forgets what was said: the fonts asked changed.
    pub(super) fn forget(&self) {
        for place in self.letters.iter() {
            place.store(0, Ordering::Relaxed);
        }
    }

    /// The writings said, a bit each.
    pub(super) fn writings(&self) -> u32 {
        (self.letters.iter().enumerate()).fold(0, |bits, (at, letter)| {
            bits | u32::from(letter.load(Ordering::Relaxed) != 0) << at
        })
    }

    /// Writes after `out` the writings said, by their names in Unicode, the first letter that
    /// lacked of each: « Thai (U+0E01), Hebrew (U+05D0) ».
    pub(super) fn write(&self, out: &mut String) {
        let said = (self.letters.iter().enumerate())
            .map(|(at, letter)| (at, letter.load(Ordering::Relaxed)))
            .filter(|(_, letter)| *letter != 0);
        for (rank, (at, letter)) in said.enumerate() {
            let script = WRITINGS
                .get(at)
                .map_or(OTHER_SCRIPT, |writing| writing.script);
            let apart = if rank == 0 { "" } else { ", " };
            // A text in memory takes every word.
            let _ = write!(out, "{apart}{script} (U+{letter:04X})");
        }
    }

    /// Whether the writing of `character` was said.
    #[cfg(test)]
    pub(super) fn has_said(&self, character: char) -> bool {
        self.writings() >> writing_of(character) & 1 == 1
    }
}

/// The writings, each with a letter of it and its scripts.
pub(super) fn writings() -> impl Iterator<Item = &'static Writing> {
    WRITINGS.iter()
}

/// The scripts the writing of `character` is laid out under.
pub(super) fn scripts_of(character: char) -> &'static [ScriptCode] {
    WRITINGS
        .get(writing_of(character))
        .map_or(&[IDEOGRAPHS], |writing| writing.scripts)
}

/// Whether `character` is an ideograph, a kana, a hangul or their punctuation: what the fonts in the
/// forms of a language are made for.
pub(super) fn is_regional(character: char) -> bool {
    WRITINGS
        .get(writing_of(character))
        .is_some_and(|writing| writing.regional)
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
