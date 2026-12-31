//! The fonts shipped with the engine, so that the fifteen languages of the interface are read on a
//! machine whose system has not their letters (request 148): the module `fonts`.
//!
//! The files are those the Noto project publishes, not one byte changed, under the SIL Open Font
//! License 1.1. Each stands in `fonts/`, beside its licence and its authors; [`FONTS`] says where it
//! comes from, at which version, its size and its digest.
//!
//! - **In the program**, as all the data the engine ships: no file to find beside it. The bytes are
//!   part of the image of the program the system maps: a page of them takes memory once a letter
//!   of it is drawn, and never before.
//! - **By writing**: a program holds the fonts of the features it asks and no other.
//! - Only the regular weight of the ideographs is shipped: one file weighs 4 to 8 MB.
//!
//! A program that ships a font ships its licence and its copyright: [`Font::notice`] is that text.

/// A font shipped.
#[derive(Clone, Copy, Debug)]
pub struct Font {
    /// Its name, as its project gives it.
    pub name: &'static str,
    /// The name of its file.
    pub file: &'static str,
    /// Its version.
    pub version: &'static str,
    /// Where its file was read.
    pub source: &'static str,
    /// The digest of its file (SHA-256, in hexadecimal).
    pub sha256: &'static str,
    /// Its copyright, as its file says it.
    pub copyright: &'static str,
    /// The text of its licence, as its project gives it.
    pub licence_text: &'static str,
    /// The language whose forms its ideographs have (BCP 47); empty for a font without ideographs.
    pub language: &'static str,
    /// Its file.
    pub data: &'static [u8],
}

impl Font {
    /// What goes with a copy of it, as its licence asks: its copyright, then the licence. The
    /// licence of some projects starts with the copyright; that of the others does not say it.
    pub fn notice(&self) -> String {
        if self.licence_text.starts_with(self.copyright) {
            return self.licence_text.to_owned();
        }
        format!("{}\n\n{}", self.copyright, self.licence_text)
    }
}

/// Fixed (standard): the licence of every font shipped, by its name in SPDX.
pub const LICENCE: &str = "OFL-1.1";

/// The fonts this program holds, those of the writings its features ask: the first one that has a
/// letter draws it, but for the ideographs, whose forms follow the language.
pub static FONTS: &[Font] = &[
    #[cfg(feature = "latin")]
    Font {
        name: "Noto Sans",
        file: "NotoSans[wght].ttf",
        version: "2.015",
        source: "https://github.com/notofonts/latin-greek-cyrillic/releases/download/NotoSans-v2.015/NotoSans-v2.015.zip, NotoSans/unhinted/slim-variable-ttf",
        sha256: "fb53504de62e767a54695416123d68d67f71c9b69722175184ad56e7dd13547b",
        copyright: "Copyright 2022 The Noto Project Authors (https://github.com/notofonts/latin-greek-cyrillic)",
        licence_text: include_str!("../fonts/noto-sans/OFL.txt"),
        language: "",
        data: include_bytes!("../fonts/noto-sans/NotoSans[wght].ttf"),
    },
    #[cfg(feature = "arabic")]
    Font {
        name: "Noto Sans Arabic",
        file: "NotoSansArabic[wght].ttf",
        version: "2.013",
        source: "https://github.com/notofonts/arabic/releases/download/NotoSansArabic-v2.013/NotoSansArabic-v2.013.zip, NotoSansArabic/unhinted/slim-variable-ttf",
        sha256: "3fae4d7239d1faa55b234bda8091019a5251ff79df40d5e29367d84bed2a8138",
        copyright: "Copyright 2022 The Noto Project Authors (https://github.com/notofonts/arabic)",
        licence_text: include_str!("../fonts/noto-sans-arabic/OFL.txt"),
        language: "",
        data: include_bytes!("../fonts/noto-sans-arabic/NotoSansArabic[wght].ttf"),
    },
    #[cfg(feature = "devanagari")]
    Font {
        name: "Noto Sans Devanagari",
        file: "NotoSansDevanagari[wght].ttf",
        version: "2.007",
        source: "https://github.com/notofonts/devanagari/releases/download/NotoSansDevanagari-v2.007/NotoSansDevanagari-v2.007.zip, NotoSansDevanagari/unhinted/slim-variable-ttf",
        sha256: "bf99bf762743ff3259e73196852520ab0ffe8d384238bff3e4806a84b981e972",
        copyright: "Copyright 2022 The Noto Project Authors (https://github.com/notofonts/devanagari)",
        licence_text: include_str!("../fonts/noto-sans-devanagari/OFL.txt"),
        language: "",
        data: include_bytes!("../fonts/noto-sans-devanagari/NotoSansDevanagari[wght].ttf"),
    },
    #[cfg(feature = "symbols")]
    Font {
        name: "Noto Sans Symbols",
        file: "NotoSansSymbols-Regular.ttf",
        version: "2.003",
        source: "https://github.com/notofonts/symbols/releases/download/NotoSansSymbols-v2.003/NotoSansSymbols-v2.003.zip, NotoSansSymbols/unhinted/ttf",
        sha256: "6eea9cb4cd39269ea9f95ba5c2735f80ae74049dfc9e1a7c932a5cfc8f0c3030",
        copyright: "Copyright 2022 The Noto Project Authors (https://github.com/notofonts/symbols)",
        licence_text: include_str!("../fonts/noto-sans-symbols/OFL.txt"),
        language: "",
        data: include_bytes!("../fonts/noto-sans-symbols/NotoSansSymbols-Regular.ttf"),
    },
    #[cfg(feature = "symbols")]
    Font {
        name: "Noto Sans Symbols 2",
        file: "NotoSansSymbols2-Regular.ttf",
        version: "2.008",
        source: "https://github.com/notofonts/symbols/releases/download/NotoSansSymbols2-v2.008/NotoSansSymbols2-v2.008.zip, NotoSansSymbols2/unhinted/ttf",
        sha256: "c4a0a80f0041ce4be81e2478faad22776d23edb98ae3f0d19bd37044820ecf9d",
        copyright: "Copyright 2022 The Noto Project Authors (https://github.com/notofonts/symbols)",
        licence_text: include_str!("../fonts/noto-sans-symbols/OFL.txt"),
        language: "",
        data: include_bytes!("../fonts/noto-sans-symbols/NotoSansSymbols2-Regular.ttf"),
    },
    #[cfg(feature = "chinese")]
    Font {
        name: "Noto Sans SC",
        file: "NotoSansSC-Regular.otf",
        version: "2.004",
        source: "https://github.com/notofonts/noto-cjk, commit 523d033d6cb47f4a80c58a35753646f5c3608a78 (Sans2.004), Sans/SubsetOTF/SC",
        sha256: "faa6c9df652116dde789d351359f3d7e5d2285a2b2a1f04a2d7244df706d5ea9",
        copyright: "© 2014-2021 Adobe (http://www.adobe.com/).",
        licence_text: include_str!("../fonts/noto-sans-cjk/LICENSE"),
        language: "zh",
        data: include_bytes!("../fonts/noto-sans-cjk/NotoSansSC-Regular.otf"),
    },
    #[cfg(feature = "japanese")]
    Font {
        name: "Noto Sans JP",
        file: "NotoSansJP-Regular.otf",
        version: "2.004",
        source: "https://github.com/notofonts/noto-cjk, commit 523d033d6cb47f4a80c58a35753646f5c3608a78 (Sans2.004), Sans/SubsetOTF/JP",
        sha256: "dff723ba59d57d136764a04b9b2d03205544f7cd785a711442d6d2d085ac5073",
        copyright: "© 2014-2021 Adobe (http://www.adobe.com/).",
        licence_text: include_str!("../fonts/noto-sans-cjk/LICENSE"),
        language: "ja",
        data: include_bytes!("../fonts/noto-sans-cjk/NotoSansJP-Regular.otf"),
    },
    #[cfg(feature = "korean")]
    Font {
        name: "Noto Sans KR",
        file: "NotoSansKR-Regular.otf",
        version: "2.004",
        source: "https://github.com/notofonts/noto-cjk, commit 523d033d6cb47f4a80c58a35753646f5c3608a78 (Sans2.004), Sans/SubsetOTF/KR",
        sha256: "69975a0ac8472717870aefeab0a4d52739308d90856b9955313b2ad5e0148d68",
        copyright: "© 2014-2021 Adobe (http://www.adobe.com/).",
        licence_text: include_str!("../fonts/noto-sans-cjk/LICENSE"),
        language: "ko",
        data: include_bytes!("../fonts/noto-sans-cjk/NotoSansKR-Regular.otf"),
    },
];

#[cfg(test)]
mod tests {
    use sha2::{Digest, Sha256};

    use super::*;

    /// Fixed (test): the most the fonts weigh together, as the maintainer chose (« about 21 MB »).
    const MOST_BYTES: usize = 21_000_000;

    /// Each file is the one its record names, whole, under its licence. Faults to see failing: a
    /// file changed by hand or by git (the ends of its lines), a record left at the version before,
    /// a licence given without the copyright.
    #[test]
    fn each_font_is_the_file_its_record_names_under_its_licence() {
        for font in FONTS {
            let digest: String = Sha256::digest(font.data)
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect();
            assert_eq!(digest, font.sha256, "{}", font.file);
            assert!(font.source.starts_with("https://github.com/notofonts/"));
            assert!(font.source.contains(font.version), "{}", font.file);
            // The names of a font are written in UTF-16, the high byte first.
            let units = font.copyright.encode_utf16().flat_map(u16::to_be_bytes);
            let copyright: Vec<u8> = units.collect();
            let mut windows = font.data.windows(copyright.len());
            assert!(windows.any(|window| window == copyright), "{}", font.file);
            let notice = font.notice();
            assert!(notice.starts_with(font.copyright), "{}", font.file);
            assert_eq!(notice.matches(font.copyright).count(), 1, "{}", font.file);
            assert!(
                notice.contains("SIL OPEN FONT LICENSE Version 1.1"),
                "{}",
                font.file
            );
        }
        let bytes: usize = FONTS.iter().map(|font| font.data.len()).sum();
        assert!(bytes <= MOST_BYTES, "{bytes} bytes");
    }
}
