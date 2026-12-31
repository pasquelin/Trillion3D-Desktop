//! Which font draws a letter the font of the text lacks, writing by writing: the families named by
//! the settings, those of the system, and the fonts the program ships ([`ShippedFont`]).
//!
//! A shipped font is read the first time a letter of it lacks, never before: a text whose system has
//! every letter costs nothing more. Its bytes stay where the program holds them, never copied.
//!
//! The ideographs of Chinese, Japanese and Korean share their numbers in Unicode, not their forms:
//! the language of the text says which families are asked first ([`Forms`]).

use std::sync::Arc;

use parley::FontContext;
use parley::fontique::{Blob, FamilyId, FontInfoOverride, GenericFamily, Script};
use skrifa::MetadataProvider as _;
use t3dd_reflect::Reflect;
use t3dd_settings::SettingChoice;

use super::lacking::{is_regional, scripts_of, writings};
use super::{HAN_SCRIPTS, IDEOGRAPHS, ScriptCode};
use crate::settings::TextValues;

/// A font the program ships, given by the host of the text.
#[derive(Clone, Copy)]
pub struct ShippedFont {
    /// The language whose forms its ideographs have (`zh`, `ja`, `ko`); empty for a font without
    /// ideographs.
    pub language: &'static str,
    /// Its file.
    pub data: &'static [u8],
}

impl ShippedFont {
    /// Whether it has `character`.
    fn has(&self, character: char) -> bool {
        skrifa::FontRef::from_index(self.data, 0)
            .is_ok_and(|font| font.charmap().map(character).is_some())
    }
}

/// When the fonts the program ships draw a text (`controls.text.shipped_fonts`): the type the
/// setting holds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, SettingChoice, Reflect)]
#[reflect(name = "controls.shipped_fonts_choice")]
pub enum ShippedFonts {
    /// The fonts of the system first, a shipped one for the letters they lack: the text looks as
    /// the other programs of the machine.
    #[default]
    AfterSystem,
    /// The shipped fonts first, those of the system for the letters they lack: the text looks the
    /// same on every machine.
    BeforeSystem,
    /// Never.
    Off,
}

/// The forms the ideographs are drawn in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Forms {
    /// Those of Chinese, for every language that asks no other.
    #[default]
    Chinese,
    /// Those of Japanese.
    Japanese,
    /// Those of Korean.
    Korean,
}

impl Forms {
    /// The forms of the language `code` (`ja`, `ko-KR`…), and whether it writes ideographs.
    fn of(code: &str) -> (Self, bool) {
        match code.split(['-', '_']).next().unwrap_or_default() {
            "zh" => (Self::Chinese, true),
            "ja" => (Self::Japanese, true),
            "ko" => (Self::Korean, true),
            _ => (Self::default(), false),
        }
    }

    /// Its language, as [`ShippedFont::language`] says it.
    fn language(self) -> &'static str {
        match self {
            Self::Chinese => "zh",
            Self::Japanese => "ja",
            Self::Korean => "ko",
        }
    }

    /// The families of the settings asked first for it.
    fn families(self, values: &TextValues) -> Vec<&str> {
        match self {
            Self::Chinese => values.han_families(),
            Self::Japanese => values.japanese_fallbacks.texts(),
            Self::Korean => values.korean_fallbacks.texts(),
        }
    }
}

/// Fixed (name): the family a shipped font is kept under, before its place: a name of no font of a
/// system, whose own faces of the same family stay.
const SHIPPED_FAMILY: &str = "t3dd shipped font";

/// The order in which the families are asked for each writing.
#[derive(Clone, Default)]
pub(super) struct Ranking {
    /// The fonts the program ships.
    shipped: &'static [ShippedFont],
    /// The family of each, once read.
    read: Vec<Option<FamilyId>>,
    /// The shipped fonts that draw a script: its tag, and their place among them.
    taken: Vec<(ScriptCode, usize)>,
    /// The fallbacks of the system for each script ranked, as it gave them before any other was
    /// set: what each ranking starts again from.
    own: Vec<(ScriptCode, Vec<FamilyId>)>,
    /// The families of the settings the system has, for the ideographs.
    named: Vec<FamilyId>,
    /// The forms of the ideographs, and whether the language of the text writes some.
    forms: (Forms, bool),
    /// The letters the language of the text writes past those of French ([`sample_of`]).
    letters: &'static str,
    /// When the shipped fonts draw.
    when: ShippedFonts,
}

impl Ranking {
    /// The ranking of `fonts` for a text in `language`, with the fonts `shipped`. Off the images.
    pub(super) fn new(
        fonts: &mut FontContext,
        (shipped, language): (&'static [ShippedFont], &str),
        values: &TextValues,
    ) -> Self {
        let mut ranking = Self {
            shipped,
            read: vec![None; shipped.len()],
            forms: Forms::of(language),
            letters: sample_of(language),
            ..Self::default()
        };
        ranking.apply(fonts, values);
        ranking
    }

    /// The languages of the shipped fonts read ([`ShippedFont::language`]), one for each.
    #[cfg(test)]
    pub(super) fn read(&self) -> Vec<&'static str> {
        let fonts = self.shipped.iter().zip(&self.read);
        fonts
            .filter(|(_, read)| read.is_some())
            .map(|(font, _)| font.language)
            .collect()
    }

    /// The letters the language of the text writes past those of French: laid out off
    /// the images, so that the shipped font its interface needs is read then.
    pub(super) fn letters(&self) -> &'static str {
        self.letters
    }

    /// Whether a shipped font may be asked for `character` and has it.
    pub(super) fn ships(&self, character: char) -> bool {
        self.when != ShippedFonts::Off && self.shipped.iter().any(|font| font.has(character))
    }

    /// Whether the shipped fonts come before those of the system.
    pub(super) fn before_system(&self) -> bool {
        self.when == ShippedFonts::BeforeSystem
    }

    /// Takes the language `language`: whether the ideographs change. Off the images.
    pub(super) fn speak(
        &mut self,
        fonts: &mut FontContext,
        language: &str,
        values: &TextValues,
    ) -> bool {
        let forms = Forms::of(language);
        self.letters = sample_of(language);
        if self.forms == forms {
            return false;
        }
        let changed = self.forms.0 != forms.0 || self.shipped_forms(forms).is_some();
        self.forms = forms;
        if changed {
            self.apply(fonts, values);
        }
        changed
    }

    /// Ranks every writing again with `values`. Off the images.
    pub(super) fn apply(&mut self, fonts: &mut FontContext, values: &TextValues) {
        self.when = values.shipped_fonts;
        self.named = (self.forms.0.families(values).into_iter())
            .filter_map(|name| fonts.collection.family_id(name))
            .collect();
        self.taken.clear();
        match self.when {
            ShippedFonts::BeforeSystem => {
                for writing in writings() {
                    for place in 0..self.shipped.len() {
                        if self.shipped[place].has(writing.sample) {
                            self.take(fonts, place, writing.scripts);
                        }
                    }
                }
            }
            // A machine with a font of another of the three languages alone would draw this one in
            // the forms of that one: the shipped font of the language comes before it.
            ShippedFonts::AfterSystem if self.named.is_empty() => {
                if let Some(place) = self.shipped_forms(self.forms) {
                    self.take(fonts, place, &HAN_SCRIPTS);
                }
            }
            ShippedFonts::AfterSystem | ShippedFonts::Off => {}
        }
        let known = self.own.iter().map(|(script, _)| *script);
        let mut scripts: Vec<ScriptCode> = known.chain(HAN_SCRIPTS).collect();
        scripts.sort_unstable();
        scripts.dedup();
        for script in scripts {
            self.rank(fonts, script);
        }
    }

    /// The place of the shipped font in the forms `forms`, when the language writes ideographs.
    fn shipped_forms(&self, (forms, writes): (Forms, bool)) -> Option<usize> {
        let of_language = |font: &ShippedFont| font.language == forms.language();
        self.shipped.iter().position(of_language).filter(|_| writes)
    }

    /// The place of the shipped font that draws `character`: for an ideograph, that of the language
    /// first; for any other letter or sign, one without ideographs first, far lighter to read; else
    /// the first that has it.
    fn font_of(&self, character: char) -> Option<usize> {
        let regional = is_regional(character);
        let mut places: Vec<usize> = (0..self.shipped.len()).collect();
        places.sort_by_key(|place| self.order(*place, regional));
        places
            .into_iter()
            .find(|place| self.shipped[*place].has(character))
    }

    /// The rank of the shipped font at `place`: after those without ideographs, unless it is asked
    /// for `regional` letters; after the one in the forms of the language; then by its place.
    fn order(&self, place: usize, regional: bool) -> (bool, bool, usize) {
        let language = self.shipped[place].language;
        let heavier = !regional && !language.is_empty();
        (heavier, language != self.forms.0.language(), place)
    }

    /// The family of the first shipped font that has the letters of Latin, read now.
    pub(super) fn sans(&mut self, fonts: &mut FontContext) -> Option<String> {
        if self.when == ShippedFonts::Off {
            return None;
        }
        let place = self.shipped.iter().position(|font| font.has('a'))?;
        let family = self.family(fonts, place)?;
        fonts.collection.family_name(family).map(str::to_owned)
    }

    /// Has the shipped font that has `character`, which no font asked has, draw its writing from now
    /// on; whether one was not asked for it yet, the line then to lay out again. Off the images.
    pub(super) fn find(&mut self, fonts: &mut FontContext, character: char) -> bool {
        if self.when == ShippedFonts::Off {
            return false;
        }
        let Some(place) = self.font_of(character) else {
            return false;
        };
        let mut scripts = scripts_of(character).to_vec();
        // The families of the ideographs are asked for every letter that lacks, whatever its line is
        // written in: a sign alone, or among letters of another writing, is found there. A font of
        // ideographs in the forms of another language never goes there for its other letters.
        if self.shipped[place].language.is_empty() || self.font_of(HAN_SAMPLE) == Some(place) {
            scripts.push(IDEOGRAPHS);
        }
        let new = self.take(fonts, place, &scripts);
        for script in new.iter().copied() {
            self.rank(fonts, script);
        }
        !new.is_empty()
    }

    /// Has the shipped font at `place` draw `scripts`, read now if it was not; those it did not
    /// draw yet.
    fn take(
        &mut self,
        fonts: &mut FontContext,
        place: usize,
        scripts: &[ScriptCode],
    ) -> Vec<ScriptCode> {
        if self.family(fonts, place).is_none() {
            return Vec::new();
        }
        let mut new = Vec::new();
        for script in scripts {
            if !self.taken.contains(&(*script, place)) {
                self.taken.push((*script, place));
                self.own_of(fonts, *script);
                new.push(*script);
            }
        }
        new
    }

    /// The family of the shipped font at `place`, read the first time.
    fn family(&mut self, fonts: &mut FontContext, place: usize) -> Option<FamilyId> {
        if let Some(family) = self.read[place] {
            return Some(family);
        }
        let name = format!("{SHIPPED_FAMILY} {place}");
        let kept = FontInfoOverride {
            family_name: Some(&name),
            ..FontInfoOverride::default()
        };
        let blob = Blob::new(Arc::new(self.shipped[place].data));
        let families = fonts.collection.register_fonts(blob, Some(kept));
        self.read[place] = families.first().map(|(family, _)| *family);
        self.read[place]
    }

    /// The fallbacks of the system for `script`, asked before any other is set.
    fn own_of(&mut self, fonts: &mut FontContext, script: ScriptCode) -> Vec<FamilyId> {
        if let Some((_, own)) = self.own.iter().find(|(known, _)| *known == script) {
            return own.clone();
        }
        let own: Vec<FamilyId> = fonts
            .collection
            .fallback_families(Script::from_bytes(script))
            .collect();
        self.own.push((script, own.clone()));
        own
    }

    /// Sets the families asked for `script`, in their order.
    fn rank(&mut self, fonts: &mut FontContext, script: ScriptCode) {
        let own = self.own_of(fonts, script);
        let (named, system) = if HAN_SCRIPTS.contains(&script) {
            // What the system gives for the language comes before what it gives for the script alone,
            // which is of Chinese.
            let of_language = if script == IDEOGRAPHS && self.forms.0 != Forms::Chinese {
                let key = (Script::from_bytes(script), self.forms.0.language());
                fonts.collection.fallback_families(key).collect()
            } else {
                Vec::new()
            };
            (self.named.clone(), [of_language, own].concat())
        } else {
            (Vec::new(), own)
        };
        let mut places: Vec<usize> = (self.taken.iter())
            .filter(|(taken, _)| *taken == script)
            .map(|(_, place)| *place)
            .collect();
        // The signs that lack are asked there too: in a language that writes no ideograph, the fonts
        // of signs stay first once a name in Chinese is read.
        let (_, writes) = self.forms;
        let regional = script == HANGUL || (writes && HAN_SCRIPTS.contains(&script));
        places.sort_by_key(|place| self.order(*place, regional));
        // Before the system: all of them, or the one of the language when no family named is there.
        let first = match self.when {
            ShippedFonts::BeforeSystem => places.len(),
            _ if named.is_empty() && HAN_SCRIPTS.contains(&script) => {
                let own = self.shipped_forms(self.forms);
                usize::from(own.is_some() && places.first() == own.as_ref())
            }
            _ => 0,
        };
        let families: Vec<FamilyId> = (places.iter())
            .filter_map(|place| self.read[*place])
            .collect();
        let (before, after) = families.split_at(first.min(families.len()));
        let mut ranked = [before, &named, &system, after].concat();
        if self.before_system() {
            // Not asked before the fallbacks any more (`Smooth::place`): last, whatever the letter.
            for generic in [GenericFamily::SystemUi, GenericFamily::SansSerif] {
                ranked.extend(fonts.collection.generic_families(generic));
            }
        }
        let mut kept = Vec::with_capacity(ranked.len());
        for family in ranked {
            if !kept.contains(&family) {
                kept.push(family);
            }
        }
        let script = Script::from_bytes(script);
        fonts.collection.set_fallbacks(script, kept.into_iter());
    }
}

/// The letters of the language `code` (`ja`, `ko-KR`…) past those of [`super::WARM_SIGNS`]. Each
/// Latin letter the interface writes: a font with those of French can lack a single one of
/// Vietnamese or of Turkish. One letter of any other writing: a font that has it has the writing.
/// None for French, English and Indonesian, which write no other.
fn sample_of(code: &str) -> &'static str {
    match code.split(['-', '_']).next().unwrap_or_default() {
        "ar" => "\u{627}",
        "de" => "ÄÖÜßäö",
        "es" => "¿ÁÚáíñóú¡",
        "hi" => "\u{915}",
        "it" => "ìò",
        "ja" => "あア中",
        "ko" => "한",
        "pt" => "ÁÍÚáãíóõú",
        "ru" => "я",
        "tr" => "ÖÜöğİıŞş",
        "vi" => "ÁÍáãìíòóõúýăĐđĩũơưạẢảấầẨẩẫậắằẳẵặẹẻẽếềểễệỉịọỏỐốồỔổỗộớờỞởỡợụủứừửữựỳỹ",
        "zh" => "中",
        _ => "",
    }
}

/// Fixed (format): the script of the hangul.
const HANGUL: ScriptCode = *b"Hang";

/// Fixed (standard): an ideograph of the three languages: which font draws the ideographs.
const HAN_SAMPLE: char = '中';
