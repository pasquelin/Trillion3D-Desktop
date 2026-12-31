//! The tests of the text. What depends on the letters a font has takes a font the tests make
//! (`test_font`), the same on every machine. The others ask the fonts of the system by their generic
//! family, as the text does; those that find none skip, said, except under macOS, which always
//! carries them: there, none found is a fault.

use std::collections::BTreeSet;

use parley::fontique::{Collection, CollectionOptions, FamilyId, Script, SourceCache};

use super::test_font::font_of;
use super::*;
use crate::canvas::rgb;
use crate::settings::TextValues;
use crate::widgets::test_kit::{filled_canvas, keep_sheet};

const WHITE: Pixel = rgb(255, 255, 255);
const BLACK: Pixel = rgb(0, 0, 0);

/// The text of the fonts of the system at `scale` pixels to the point; `None`, said, where they
/// are missing, a failure under macOS.
fn system_text(scale: f64) -> Option<Text> {
    match Text::try_load(&FontSources::default(), &TextValues::default()) {
        Ok(mut text) => {
            text.prepare(scale);
            Some(text)
        }
        // Every macOS carries fonts its system names: none read there is a fault.
        Err(error) if cfg!(target_os = "macos") => panic!("no font of the system read: {error}"),
        Err(error) => {
            eprintln!("skipped: {error}");
            None
        }
    }
}

/// The text at `scale` pixels to the point of the fonts of `families` alone (each a family and its
/// letters), none of the system: the first is the sans-serif, the next ones are what it falls back
/// to, for each writing of the fifteen languages past the Latin letters.
fn given_text(families: &[(&str, &str)], scale: f64) -> Text {
    given_text_with(
        families,
        scale,
        &FontSources::default(),
        &TextValues::default(),
    )
}

/// See [`given_text`], with the fonts shipped and the language of `sources`, made with `values`.
fn given_text_with(
    families: &[(&str, &str)],
    scale: f64,
    sources: &FontSources<'_>,
    values: &TextValues,
) -> Text {
    let mut fonts = FontContext {
        collection: Collection::new(CollectionOptions {
            system_fonts: false,
            ..CollectionOptions::default()
        }),
        source_cache: SourceCache::default(),
    };
    let names: Vec<String> = families
        .iter()
        .map(
            |(family, letters)| match register_bytes(&mut fonts, font_of(family, letters)) {
                Ok(name) => name,
                Err(why) => panic!("the font {family} of the tests: {why}"),
            },
        )
        .collect();
    let next: Vec<FamilyId> = names
        .iter()
        .skip(1)
        .filter_map(|name| fonts.collection.family_id(name))
        .collect();
    let others = [*b"Hang", *b"Arab", *b"Deva", *b"Cyrl"];
    for script in HAN_SCRIPTS.into_iter().chain(others) {
        fonts
            .collection
            .set_fallbacks(Script::from_bytes(script), next.iter().copied());
    }
    let Some(mut text) = Text::of_fonts(fonts, names.first().cloned(), sources, values) else {
        panic!("no sans-serif, given or shipped");
    };
    text.prepare(scale);
    text
}

/// The fonts shipped, all of them, as a host gives them, for a text in `language`.
fn shipped(language: &str) -> FontSources<'_> {
    static SHIPPED: std::sync::LazyLock<Vec<ShippedFont>> = std::sync::LazyLock::new(|| {
        let given = |font: &t3dd_fonts::Font| ShippedFont {
            language: font.language,
            data: font.data,
        };
        t3dd_fonts::FONTS.iter().map(given).collect()
    });
    FontSources {
        path: None,
        shipped: &SHIPPED,
        language,
    }
}

/// How many of the fonts shipped `text` has read.
fn shipped_read(text: &Text) -> usize {
    languages_read(text).len()
}

/// The languages of those `text` has read, empty for one without ideographs.
fn languages_read(text: &Text) -> Vec<&'static str> {
    (text.smooth.as_ref()).map_or_else(Vec::new, |smooth| smooth.borrow().ranking.read())
}

/// The letters of `texts` a font of a Linux with no font added has (`true`: Latin, signs), or
/// those it lacks (`false`).
fn letters_of(texts: &[&str], latin: bool) -> String {
    texts
        .iter()
        .flat_map(|text| text.chars())
        .chain(WARM_SIGNS.chars())
        .filter(|letter| {
            // Vietnamese and the signs are in the second range.
            let has = *letter <= '\u{36F}' || ('\u{1E00}'..='\u{2BFF}').contains(letter);
            has == latin
        })
        // The styles in capitals ask the capital of each letter.
        .flat_map(|letter| std::iter::once(letter).chain(letter.to_uppercase()))
        .collect()
}

/// Whether the text said that none of its fonts has the writing of `character`.
fn has_said(text: &Text, character: char) -> bool {
    text.smooth
        .as_ref()
        .is_some_and(|smooth| smooth.borrow().lacking.has_said(character))
}

/// Checks that each letter of `line` is drawn as itself, or, where the fonts of `text` lack it, that
/// the text says so: never a box without a word. Under macOS, whose fonts have every letter of the
/// fifteen languages, a box is a fault, said or not.
fn drawn_or_said(text: &Text, line: &str) {
    for letter in line.chars() {
        let mut alone = [0; char::MAX_LEN_UTF8];
        let (glyphs, _) = glyphs_of(text, Style::Row, letter.encode_utf8(&mut alone));
        assert!(
            !glyphs.contains(&GLYPH_OF_NONE)
                || (!cfg!(target_os = "macos") && has_said(text, letter)),
            "{line}: a box in place of {letter:?}, said: {}",
            has_said(text, letter)
        );
    }
    let (glyphs, _) = glyphs_of(text, Style::Row, line);
    assert!(
        !glyphs.contains(&GLYPH_OF_NONE)
            || (!cfg!(target_os = "macos") && line.chars().any(|letter| has_said(text, letter))),
        "{line}: a box in the whole line: {glyphs:?}"
    );
}

/// The leftmost and rightmost columns of `canvas` that hold a pixel other than `background`.
fn inked_columns(canvas: &Canvas, background: Pixel) -> Option<(i64, i64)> {
    let mut columns = None::<(i64, i64)>;
    for y in 0..i64::from(canvas.height()) {
        for x in 0..i64::from(canvas.width()) {
            if canvas.pixel(x, y) != Some(background) {
                columns = Some(columns.map_or((x, x), |(low, high)| (low.min(x), high.max(x))));
            }
        }
    }
    columns
}

/// How much ink a white text put on black: the sum of the green channel.
fn ink(canvas: &Canvas) -> u64 {
    canvas
        .pixels()
        .iter()
        .map(|pixel| u64::from(pixel[1]))
        .sum()
}

#[test]
fn a_text_is_measured_cut_and_drawn_smoothed() {
    let mut text = Text::load(None, &TextValues::default());
    text.prepare(2.0);
    let wide = text.width(Style::Body, "Entity 12");
    assert!(wide > text.width(Style::Body, "Entity"));
    assert!(text.width(Style::Title, "Entity") >= text.width(Style::Body, "Entity"));
    assert_eq!(text.fit(Style::Body, "Entity 12", wide), "Entity 12");
    assert!(text.fit(Style::Body, "Entity 12", wide / 2).len() < "Entity 12".len());
    let mut canvas = filled_canvas(200, 60, BLACK);
    let end = text.draw(&mut canvas, (4, 4), Style::Body, WHITE, "Ag");
    assert!(end > 4);
    let pixels = canvas.pixels();
    assert!(pixels.contains(&WHITE), "full coverage inside");
    if text.smooth() {
        assert!(
            pixels
                .iter()
                .any(|pixel| pixel[0] > 0 && pixel[0] < u8::MAX),
            "smoothed edges"
        );
    }
}

#[test]
fn a_font_that_cannot_be_read_leaves_the_dots() {
    let mut text = Text::load(Some(Path::new("/no/such/font.ttf")), &TextValues::default());
    text.prepare(2.0);
    assert!(!text.smooth());
    assert!(text.width(Style::Label, "OK") > 0);
    let fitted = text.fit_cut(Style::Label, "A long name", 30, Cut::End);
    assert!(fitted.width() <= 30);
    let mut canvas = filled_canvas(100, 30, BLACK);
    text.draw_fitted(&mut canvas, (0, 0), Style::Label, WHITE, fitted);
    let not_a_font = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
    for path in [Path::new("/no/such/font.ttf"), not_a_font.as_path()] {
        let sources = FontSources {
            path: Some(path),
            ..FontSources::default()
        };
        let Err(error) = Text::try_load(&sources, &TextValues::default()) else {
            panic!("{} read as a font", path.display());
        };
        assert_eq!(error.path.as_deref(), Some(path));
        assert!(!error.to_string().is_empty());
    }
}

#[test]
fn the_words_of_the_interface_in_french_draw_without_a_question_mark() {
    let words = [
        "Propriétés",
        "Scène",
        "Créer",
        "Édition",
        "Fenêtre",
        "pas encore dans le moteur",
        "Œuvre, cœur, ça, où, île, naïf, août",
        "« Lumière » — l’éclairage – 90° × 2 … ‹ › ·",
        "▸ ▾",
    ];
    let text = given_text(&[("Given Sans", &letters_of(&words, true))], 2.0);
    let own = system_text(2.0);
    for word in words {
        for text in std::iter::once(&text).chain(&own) {
            let mut canvas = filled_canvas(900, 60, BLACK);
            let end = text.draw(&mut canvas, (0, 0), Style::Row, WHITE, word);
            assert_eq!(end, text.width(Style::Row, word), "{word}");
            drawn_or_said(text, word);
        }
        // Each letter is drawn as itself: a glyph for each, that of no other letter.
        let (glyphs, _) = glyphs_of(&text, Style::Row, word);
        assert!(!glyphs.contains(&GLYPH_OF_NONE), "{word}: {glyphs:?}");
        let own_glyphs: BTreeSet<u32> = glyphs.iter().copied().collect();
        let own_letters: BTreeSet<char> = word.chars().collect();
        assert_eq!(glyphs.len(), word.chars().count(), "{word}");
        assert_eq!(own_glyphs.len(), own_letters.len(), "{word}: {glyphs:?}");
    }
    // The letter with its accent differs from the letter alone, in ink and in place.
    for (plain, accented) in [("e", "é"), ("E", "É"), ("c", "ç"), ("oe", "œ")] {
        let mut first = filled_canvas(60, 60, BLACK);
        let mut second = filled_canvas(60, 60, BLACK);
        text.draw(&mut first, (4, 4), Style::Body, WHITE, plain);
        text.draw(&mut second, (4, 4), Style::Body, WHITE, accented);
        assert_ne!(first.bytes(), second.bytes(), "{plain} and {accented}");
    }
}

#[test]
fn a_character_no_font_has_draws_the_box_of_a_missing_glyph() {
    let Some(text) = system_text(1.0) else {
        return;
    };
    let mut canvas = filled_canvas(200, 40, BLACK);
    let odd = "a\u{10FFFF}\u{E000}\u{0}\n\t\u{1F600}b";
    let end = text.draw(&mut canvas, (-5, 4), Style::Body, WHITE, odd);
    assert_eq!(end + 5, text.width(Style::Body, odd));
    assert_eq!(
        text.width(Style::Body, "\n\t\u{0}"),
        0,
        "control characters take no room"
    );
    assert!(
        text.width(Style::Body, "\u{E000}") > 0,
        "a missing glyph takes its box"
    );
    // Far outside the canvas: nothing drawn, nothing fails.
    text.draw(&mut canvas, (-10_000, -10_000), Style::Body, WHITE, odd);
    text.draw(&mut canvas, (10_000, 10_000), Style::Body, WHITE, odd);
    text.draw(&mut canvas, (190, 30), Style::Body, WHITE, odd);
}

#[test]
fn the_width_is_what_is_drawn_and_grows_with_the_text() {
    let Some(text) = system_text(2.0) else {
        return;
    };
    let mut previous = 0;
    for sample in ["W", "Wo", "Wor", "World", "World of ours"] {
        let measured = text.width(Style::Row, sample);
        assert!(measured > previous, "{sample}: {measured} after {previous}");
        previous = measured;
        let mut canvas = filled_canvas(600, 60, BLACK);
        let end = text.draw(&mut canvas, (10, 10), Style::Row, WHITE, sample);
        assert_eq!(end - 10, measured);
        let Some((low, high)) = inked_columns(&canvas, BLACK) else {
            panic!("{sample} drew nothing");
        };
        // The ink lies within the advances, to the side bearings of the first and last letters.
        assert!((10..=12).contains(&low), "{sample}: ink from {low}");
        assert!(
            (10 + measured - 4..=10 + measured).contains(&high),
            "{sample}: ink to {high}, measured {measured}"
        );
    }
    let apart = text.width(Style::Row, "Sun") + text.width(Style::Row, " light");
    let together = text.width(Style::Row, "Sun light");
    assert!((apart - together).abs() <= 1, "{apart} and {together}");
}

#[test]
fn the_digits_of_a_readout_share_one_advance() {
    let letters = letters_of(&[], true);
    let given = given_text(
        &[("Given Sans", &letters), (MONO_FALLBACKS[0], &letters)],
        2.0,
    );
    // The fonts of macOS are known: its own monospace is found, and its digits do the same.
    let own = cfg!(target_os = "macos")
        .then(|| system_text(2.0))
        .flatten();
    for text in std::iter::once(&given).chain(&own) {
        assert!(text.has_mono());
        for style in [Style::Value, Style::Readout, Style::Mini, Style::Figures] {
            let widths: Vec<i64> = ('0'..='9')
                .map(|digit| text.width(style, digit.encode_utf8(&mut [0; char::MAX_LEN_UTF8])))
                .collect();
            assert!(
                widths.iter().all(|width| *width == widths[0]),
                "{style:?}: {widths:?}"
            );
            assert_eq!(text.width(style, "1111"), text.width(style, "8888"));
        }
        // Elsewhere, the digits of the sans-serif keep their own widths.
        assert!(text.width(Style::Row, "1111") < text.width(Style::Row, "8888"));
    }
}

#[test]
fn a_cut_inside_the_capitals_of_one_letter_never_keeps_a_letter_more() {
    // « aßb » in capitals is « ASSB »: its byte 2 lies between the two S of « ß ».
    let text = "aßb";
    assert_eq!(source_index(text, 2, (Case::Capitals, Cut::End)), 1);
    assert_eq!(source_index(text, 2, (Case::Capitals, Cut::Start)), 3);
    assert_eq!(source_index(text, 3, (Case::Capitals, Cut::End)), 3);
    assert_eq!(source_index(text, 1, (Case::AsWritten, Cut::End)), 1);
}

#[test]
fn a_separator_of_lines_takes_no_room_and_breaks_no_line() {
    let Some(text) = system_text(1.0) else {
        return;
    };
    for separator in ['\u{2028}', '\u{2029}'] {
        let mut name = String::from("Sol");
        name.push(separator);
        name.push_str("Ciel");
        assert_eq!(
            text.width(Style::Row, &name),
            text.width(Style::Row, "SolCiel")
        );
    }
}

/// Tied to macOS: it reads a collection of fonts by its path, one every macOS carries at this
/// place; the other systems keep theirs elsewhere.
#[cfg_attr(
    not(target_os = "macos"),
    ignore = "reads a collection of fonts of macOS by its path"
)]
#[test]
fn a_font_in_a_collection_is_read() {
    let collection = Path::new("/System/Library/Fonts/Menlo.ttc");
    assert!(
        collection.exists(),
        "no collection of fonts at {}",
        collection.display()
    );
    let mut fonts = FontContext::new();
    assert!(register(&mut fonts, collection).is_ok());
}

#[test]
fn a_text_from_right_to_left_cut_at_its_end_has_its_ellipsis_at_its_left() {
    let Some(text) = system_text(1.0) else {
        return;
    };
    let arabic = "مرحبا بالعالم في المحرر";
    let fitted = text.fit_cut(Style::Row, arabic, 60, Cut::End);
    assert!(fitted.is_cut());
    assert_eq!(fitted.pieces[0], ELLIPSIS, "{:?}", fitted.pieces);
    assert!(arabic.starts_with(fitted.kept()));
    let latin = text.fit_cut(Style::Row, "Projets/Demo/assets", 60, Cut::End);
    assert_eq!(latin.pieces[1], ELLIPSIS);
}

#[test]
fn a_text_too_wide_is_cut_with_an_ellipsis_at_its_end_or_its_start() {
    let Some(text) = system_text(2.0) else {
        return;
    };
    let style = Style::Row;
    let path = "Projets/Demo/assets/models/vehicles/a_long_name_of_model.glb";
    let ellipsis = text.width(style, ELLIPSIS);
    for room in [40, 120, 260, 400] {
        for cut in [Cut::End, Cut::Start] {
            let fitted = text.fit_cut(style, path, room, cut);
            assert!(fitted.is_cut());
            assert!(
                fitted.width() <= room,
                "{cut:?} in {room}: {}",
                fitted.width()
            );
            let kept = fitted.kept();
            match cut {
                Cut::End => assert!(path.starts_with(kept)),
                Cut::Start => assert!(path.ends_with(kept)),
            }
            let mut canvas = filled_canvas(600, 60, BLACK);
            let end = text.draw_fitted(&mut canvas, (0, 0), style, WHITE, fitted);
            assert_eq!(end, fitted.width());
            assert_eq!(
                text.draw_within(&mut canvas, (0, 0), style, WHITE, path, room, cut),
                end
            );
            // One character more would not have fit.
            let longer = match cut {
                Cut::End => &path[..(kept.len() + 1).min(path.len())],
                Cut::Start => &path[path.len().saturating_sub(kept.len() + 1)..],
            };
            assert!(
                text.width(style, longer) + ellipsis > room - 1,
                "{cut:?} {room}"
            );
        }
    }
    let whole = text.fit_cut(style, "Sun", 400, Cut::End);
    assert!(!whole.is_cut());
    assert_eq!(whole.kept(), "Sun");
    let none = text.fit_cut(style, path, 2, Cut::Start);
    assert_eq!((none.width(), none.kept()), (0, ""));
    let kept = text.fit_cut(style, path, 200, Cut::Start).kept();
    assert!(
        kept.ends_with("model.glb"),
        "the name of the file stays: {kept}"
    );
    // The cut without an ellipsis keeps its meaning: the longest start that fits.
    let start = text.fit(style, path, 120);
    assert!(path.starts_with(start) && text.width(style, start) <= 120);
}

/// Tied to macOS: the medium and the semibold of the chart are drawn by the axis of weight of the
/// sans-serif of the interface of macOS, a variable font; the sans-serif of another system may
/// hold one weight alone, and then draw them alike.
#[cfg_attr(
    not(target_os = "macos"),
    ignore = "the weights are drawn by the axis of weight of the sans-serif of macOS"
)]
#[test]
fn each_weight_has_its_design_and_sections_are_in_capitals() {
    let Some(text) = system_text(2.0) else {
        return;
    };
    for (lighter, heavier) in [(Style::Row, Style::Button), (Style::Body, Style::Title)] {
        let mut light = filled_canvas(400, 60, BLACK);
        let mut heavy = filled_canvas(400, 60, BLACK);
        text.draw(&mut light, (4, 4), lighter, WHITE, "Weighted words");
        text.draw(&mut heavy, (4, 4), heavier, WHITE, "Weighted words");
        assert!(ink(&heavy) > ink(&light), "{heavier:?} over {lighter:?}");
    }
    assert_eq!(
        text.width(Style::Section, "Transform"),
        text.width(Style::Section, "TRANSFORM")
    );
    // Spaced wide: wider than the same capitals in the label of a field.
    assert!(text.width(Style::Section, "TRANSFORM") > text.width(Style::Label, "TRANSFORM"));
}

#[test]
fn the_scale_of_the_text_keeps_its_bounds_and_its_step() {
    let Some(mut text) = system_text(1.0) else {
        return;
    };
    let small = text.width(Style::Body, "Scale");
    let line = text.line_height(Style::Body);
    text.set_text_scale(1.4);
    assert!(text.width(Style::Body, "Scale") > small);
    assert!(text.line_height(Style::Body) > line);
    for (asked, kept) in [(0.1, 0.85), (9.0, 1.4), (1.12, 1.1), (f32::NAN, 1.0)] {
        text.set_text_scale(asked);
        assert!(
            (text.text_scale() - kept).abs() < 1e-4,
            "{asked}: {}",
            text.text_scale()
        );
    }
}

#[test]
fn a_scale_step_of_nothing_does_not_lose_the_scale() {
    let mut text = Text::load(
        Some(Path::new("/no/such/font.ttf")),
        &TextValues {
            scale_step: 0.0,
            ..TextValues::default()
        },
    );
    text.set_text_scale(1.12);
    assert!(text.text_scale().is_finite(), "{}", text.text_scale());
    assert!(
        (text.text_scale() - 1.12).abs() < 1e-4,
        "{}",
        text.text_scale()
    );
}

/// Changed values applied to `text`: a size changed shows in the measure of its style alone, the
/// scale of the values is taken, and the same values again change nothing.
fn changed_values_apply(mut text: Text) {
    let row = text.width(Style::Row, "Entity");
    let row_line = text.line_height(Style::Row);
    let label = text.width(Style::Label, "Entity");
    let larger = TextValues {
        size_row: SIZE_ROW * 2.0,
        ..TextValues::default()
    };
    assert!(text.apply(&larger));
    assert!(
        text.width(Style::Row, "Entity") > row,
        "the size of the row is applied"
    );
    assert!(text.line_height(Style::Row) > row_line);
    assert_eq!(
        text.width(Style::Label, "Entity"),
        label,
        "the other styles keep theirs"
    );
    assert!(!text.apply(&larger), "the same values change nothing");
    let scaled = TextValues {
        scale: 1.2,
        ..larger
    };
    assert!(text.apply(&scaled));
    assert!(
        (text.text_scale() - 1.2).abs() < 1e-4,
        "{}",
        text.text_scale()
    );
    assert!(text.apply(&TextValues::default()));
    assert_eq!(
        text.width(Style::Row, "Entity"),
        row,
        "back to the defaults"
    );
}

#[test]
fn changed_values_apply_to_the_text_without_reading_it_again() {
    let mut dots = Text::load(Some(Path::new("/no/such/font.ttf")), &TextValues::default());
    dots.prepare(2.0);
    changed_values_apply(dots);
    if let Some(text) = system_text(2.0) {
        changed_values_apply(text);
    }
}

#[test]
fn a_step_of_the_scale_changed_brings_the_scale_to_it() {
    let mut text = Text::load(Some(Path::new("/no/such/font.ttf")), &TextValues::default());
    text.set_text_scale(1.1);
    assert!(text.apply(&TextValues {
        scale_step: 0.25,
        ..TextValues::default()
    }));
    assert!(
        (text.text_scale() - 1.0).abs() < 1e-4,
        "on the new step: {}",
        text.text_scale()
    );
}

#[test]
fn a_size_changed_makes_no_cache_again() {
    let Some(mut text) = system_text(2.0) else {
        return;
    };
    let larger = TextValues {
        size_row: SIZE_ROW * 2.0,
        ..TextValues::default()
    };
    // The caches of the glyphs alone reserve twice their bytes of coverage: made again, the
    // values applied would allocate at least that much.
    let counted = allocation_counter::measure(|| assert!(text.apply(&larger)));
    let bound = u64::from(larger.cache_coverage_bytes);
    assert!(counted.bytes_total < bound, "{counted:?}");
    // A bound changed makes its cache again, at the new bound.
    let bounded = TextValues {
        cache_coverage_bytes: larger.cache_coverage_bytes * 2,
        ..larger
    };
    let counted = allocation_counter::measure(|| assert!(text.apply(&bounded)));
    assert!(counted.bytes_total >= 2 * bound, "{counted:?}");
}

/// The names of the fallbacks of each script of the ideographs `text` holds now, in their order
/// (the identities of the families are those of one collection of fonts).
fn han_order(text: &Text) -> Vec<Vec<String>> {
    let Some(smooth) = &text.smooth else {
        return Vec::new();
    };
    let mut smooth = smooth.borrow_mut();
    let collection = &mut smooth.fonts.collection;
    HAN_SCRIPTS
        .into_iter()
        .map(|script| {
            let families: Vec<FamilyId> = collection
                .fallback_families(Script::from_bytes(script))
                .collect();
            families
                .into_iter()
                .filter_map(|family| collection.family_name(family).map(str::to_owned))
                .collect()
        })
        .collect()
}

#[test]
fn a_family_no_longer_asked_first_goes_back_to_the_place_the_system_gives_it() {
    let with = |families: &[&str]| TextValues {
        han_fallbacks: t3dd_settings::SettingList::of(
            &families
                .iter()
                .map(|name| (*name).to_owned())
                .collect::<Vec<_>>(),
        ),
        ..TextValues::default()
    };
    let loaded = |values: &TextValues| match Text::try_load(&FontSources::default(), values) {
        Ok(text) => Some(han_order(&text)),
        Err(error) => {
            eprintln!("skipped: {error}");
            None
        }
    };
    let (Some(system), Ok(mut text)) = (
        loaded(&with(&[])),
        Text::try_load(&FontSources::default(), &TextValues::default()),
    ) else {
        return;
    };
    // The families of the setting, the first one the system has removed.
    let Some(removed) = HAN_FALLBACKS
        .into_iter()
        .find(|family| text.has_family(family))
    else {
        eprintln!("skipped: none of the families of the setting is on this system");
        return;
    };
    let rest: Vec<&str> = HAN_FALLBACKS
        .into_iter()
        .filter(|family| *family != removed)
        .collect();
    let fewer = with(&rest);
    assert!(text.apply(&fewer));
    assert_eq!(
        Some(han_order(&text)),
        loaded(&fewer),
        "the family removed is no longer before the others"
    );
    assert!(text.apply(&with(&[])));
    assert_eq!(
        han_order(&text),
        system,
        "none asked: the system's own order"
    );
}

#[test]
fn a_line_centres_in_its_box() {
    let Some(text) = system_text(2.0) else {
        return;
    };
    for style in [Style::Row, Style::Value, Style::Title] {
        let top = text.centred(style, 100, 56);
        let height = text.line_height(style);
        assert!(
            ((top - 100) - (156 - (top + height))).abs() <= 1,
            "{style:?}"
        );
        assert!(text.ascent(style) < height && text.ascent(style) > height / 2);
    }
}

/// Draws the sheet of the text on `canvas` from `x`, `top`, at `scale` pixels to the point.
fn sheet(text: &Text, canvas: &mut Canvas, x: i64, top: i64, scale: f64) {
    use crate::canvas::rgb_word;
    let (muted, panel, text_ink) = (
        rgb_word(crate::theme::MUTED),
        rgb_word(crate::theme::PANEL),
        rgb_word(crate::theme::TEXT),
    );
    let at = |points: f64| (points * scale).round() as i64;
    canvas.fill(x, top, at(300.0), at(330.0), panel);
    let left = x + at(12.0);
    let mut y = top;
    let mut line = |style: Style, height: f64| {
        let line_top = text.centred(style, y, at(height));
        y += at(height);
        (line_top, y - at(height))
    };
    let (title, _) = line(Style::Title, 40.0);
    text.draw(canvas, (left, title), Style::Title, text_ink, "Détails");
    let (section, _) = line(Style::Section, 28.0);
    text.draw(
        canvas,
        (left, section),
        Style::Section,
        text_ink,
        "Transform",
    );
    for (depth, name) in [(0.0, "Scène"), (1.0, "Lumière du soleil"), (1.0, "Sol")] {
        let (row, _) = line(Style::Row, 24.0);
        text.draw(
            canvas,
            (left + at(16.0 * depth), row),
            Style::Row,
            text_ink,
            name,
        );
    }
    for (label, values) in [
        ("Position (m)", ["7.17", "5.24", "6.99"]),
        ("Rotation (°)", ["0.00", "90.00", "12.50"]),
    ] {
        let (row, box_top) = line(Style::Label, 28.0);
        text.draw(canvas, (left, row), Style::Label, muted, label);
        let value = text.centred(Style::Value, box_top, at(28.0));
        for (column, number) in [0.0, 1.0, 2.0].into_iter().zip(values) {
            let field = left + at(96.0 + 64.0 * column);
            text.draw(canvas, (field, value), Style::Value, text_ink, number);
        }
    }
    let (row, _) = line(Style::Button, 28.0);
    let end = text.draw(canvas, (left, row), Style::Button, text_ink, "Créer");
    text.draw(
        canvas,
        (end + at(12.0), row),
        Style::Figures,
        muted,
        "120 FPS · 171 Mio",
    );
    let path = "Projets/Demo/assets/models/vehicles/trucks/a_long_name_of_model.glb";
    let (row, _) = line(Style::Row, 24.0);
    text.draw_within(
        canvas,
        (left, row),
        Style::Row,
        muted,
        path,
        at(270.0),
        Cut::Start,
    );
    let name = "Un objet dont le nom est bien trop long pour sa ligne";
    let (row, _) = line(Style::Row, 24.0);
    text.draw_within(
        canvas,
        (left, row),
        Style::Row,
        text_ink,
        name,
        at(200.0),
        Cut::End,
    );
    let (row, _) = line(Style::Body, 28.0);
    text.draw(
        canvas,
        (left, row),
        Style::Body,
        text_ink,
        "« Fenêtre » — l’Édition, pas encore…",
    );
    let (row, _) = line(Style::Readout, 20.0);
    text.draw(
        canvas,
        (left, row),
        Style::Readout,
        muted,
        "X 0,00 · Y 2,61 · Z 8,43 m  #33363B",
    );
}

#[test]
fn the_sheet_draws_and_a_text_seen_does_not_grow_the_cache() {
    let (Some(single), Some(double)) = (system_text(1.0), system_text(2.0)) else {
        return;
    };
    let mut first = filled_canvas(1000, 700, crate::canvas::rgb_word(crate::theme::CHASSIS));
    sheet(&single, &mut first, 10, 10, 1.0);
    sheet(&double, &mut first, 330, 10, 2.0);
    // Drawn again: every glyph is found in the cache, nothing is added to it and its storage
    // stays where it was (the count of allocations is proven by the counter in the tests of the
    // controls, which draw text).
    let state = |text: &Text| {
        text.smooth.as_ref().map(|smooth| {
            let smooth = smooth.borrow();
            (smooth.layouts.len(), smooth.glyphs.storage())
        })
    };
    let before = (state(&single), state(&double));
    let mut second = filled_canvas(1000, 700, crate::canvas::rgb_word(crate::theme::CHASSIS));
    sheet(&single, &mut second, 10, 10, 1.0);
    sheet(&double, &mut second, 330, 10, 2.0);
    assert_eq!((state(&single), state(&double)), before);
    assert_eq!(first.bytes(), second.bytes(), "the same image twice");
    keep_sheet(&second, "T3DD_CONTROLS_TEXT_SHEET");
}

/// The glyphs of the line of `text` in `style`, in the order drawn, and whether a run of it goes
/// right to left.
fn glyphs_of(text: &Text, style: Style, line: &str) -> (Vec<u32>, bool) {
    let look = STYLES[place(style)];
    let sizes = text.sizes(&look);
    let Some(smooth) = text.smooth.as_ref() else {
        return (Vec::new(), false);
    };
    let mut smooth = smooth.borrow_mut();
    let at = smooth.place(&look, sizes, line);
    let layout = smooth.layouts.get(at);
    let mut glyphs = Vec::new();
    let mut right_to_left = false;
    for line in layout.lines() {
        for item in line.items() {
            if let PositionedLayoutItem::GlyphRun(run) = item {
                right_to_left |= run.run().is_rtl();
                glyphs.extend(run.positioned_glyphs().map(|glyph| glyph.id));
            }
        }
    }
    (glyphs, right_to_left)
}

/// A consonant and its vowel sign, written after it and drawn before it.
const DEVANAGARI_SYLLABLE: &str = "कि";

/// A line of the interface in each of the languages whose letters are not those of French.
const LINES: [(&str, &str); 8] = [
    ("ja", "シーンを開く"),
    ("ko", "장면 열기"),
    ("zh", "打开场景"),
    ("ar", "افتح المشهد"),
    ("hi", "दृश्य खोलें"),
    ("ru", "Открыть сцену"),
    ("vi", "Mở cảnh"),
    ("tr", "Sahneyi aç"),
];

#[test]
fn every_script_of_the_fifteen_languages_finds_its_letters() {
    let words = FIFTEEN.map(|(_, words)| words);
    let lines = LINES.map(|(_, line)| line);
    let all = [words.as_slice(), lines.as_slice(), &[DEVANAGARI_SYLLABLE]].concat();
    let latin = letters_of(&all, true);
    let text = given_text(
        &[
            ("Given Sans", &latin),
            ("Given Writings", &letters_of(&all, false)),
        ],
        2.0,
    );
    for (language, line) in LINES {
        let (glyphs, _) = glyphs_of(&text, Style::Row, line);
        assert!(!glyphs.is_empty(), "{language}: no glyph");
        assert!(
            glyphs.iter().all(|glyph| *glyph != 0),
            "{language}: a box of a missing glyph in {glyphs:?}"
        );
        assert!(text.width(Style::Row, line) > 0, "{language}");
        let mut canvas = filled_canvas(600, 60, BLACK);
        text.draw(&mut canvas, (4, 4), Style::Row, WHITE, line);
        assert!(ink(&canvas) > 0, "{language}: nothing drawn");
        assert!(line.chars().all(|letter| !has_said(&text, letter)));
    }
    // Arabic runs right to left, its letters joined: shaping gives another count of glyphs
    // than of letters, or the same glyphs in another order than letter by letter.
    let arabic = "المشهد";
    let (joined, right_to_left) = glyphs_of(&text, Style::Row, arabic);
    assert!(right_to_left, "Arabic runs right to left");
    let alone: Vec<u32> = arabic
        .chars()
        .flat_map(|letter| {
            glyphs_of(
                &text,
                Style::Row,
                letter.encode_utf8(&mut [0; char::MAX_LEN_UTF8]),
            )
            .0
        })
        .collect();
    assert_ne!(
        joined, alone,
        "the letters are joined and ordered right to left"
    );
    // Devanagari: the vowel sign before its consonant is reordered by shaping.
    let (hindi, _) = glyphs_of(&text, Style::Row, DEVANAGARI_SYLLABLE);
    let (consonant, _) = glyphs_of(&text, Style::Row, "क");
    assert_ne!(
        hindi.first(),
        consonant.first(),
        "the sign i comes first: {hindi:?}"
    );
}

/// The words of the interface in the fifteen languages: their code, and « Properties », « Scene »
/// and « File ».
const FIFTEEN: [(&str, &str); 15] = [
    ("fr", "Propriétés · Scène · Fichier"),
    ("en", "Properties · Scene · File"),
    ("de", "Eigenschaften · Szene · Datei"),
    ("es", "Propiedades · Escena · Archivo"),
    ("hi", "गुण · दृश्य · फ़ाइल"),
    ("id", "Properti · Adegan · Berkas"),
    ("it", "Proprietà · Scena · File"),
    ("ja", "プロパティ · シーン · ファイル"),
    ("ko", "속성 · 장면 · 파일"),
    ("pt", "Propriedades · Cena · Arquivo"),
    ("ru", "Свойства · Сцена · Файл"),
    ("tr", "Özellikler · Sahne · Dosya"),
    ("vi", "Thuộc tính · Cảnh · Tệp"),
    ("zh", "属性 · 场景 · 文件"),
    ("ar", "الخصائص · المشهد · ملف"),
];

#[test]
fn the_sheet_of_the_fifteen_languages() {
    let (Some(single), Some(double)) = (system_text(1.0), system_text(2.0)) else {
        return;
    };
    let mut canvas = filled_canvas(1000, 620, crate::canvas::rgb_word(crate::theme::PANEL));
    for (text, x, scale) in [(&single, 10, 1), (&double, 300, 2)] {
        let mut y = 10;
        for (code, words) in FIFTEEN {
            let (glyphs, _) = glyphs_of(text, Style::Row, words);
            assert!(!glyphs.is_empty(), "{code}: {words}");
            drawn_or_said(text, words);
            text.draw(
                &mut canvas,
                (x, y),
                Style::Label,
                crate::canvas::rgb_word(crate::theme::MUTED),
                code,
            );
            text.draw(
                &mut canvas,
                (x + 24 * scale, y),
                Style::Row,
                crate::canvas::rgb_word(crate::theme::TEXT),
                words,
            );
            y += 20 * scale;
        }
    }
    keep_sheet(&canvas, "T3DD_CONTROLS_LANGUAGES_SHEET");
}

#[test]
fn a_writing_no_font_has_is_said_once_and_the_others_are_drawn() {
    // A Linux with no font added: the Latin letters, and none of the other writings.
    let words = FIFTEEN.map(|(_, words)| words);
    let text = given_text(&[("Given Sans", &letters_of(&words, true))], 1.0);
    assert!(!has_said(&text, 'a'), "nothing lacks before a letter does");
    text.width(Style::Row, "Scène");
    assert!(!has_said(&text, 'a') && !has_said(&text, 'シ'));
    for (letter, name) in [
        ('シ', "kana"),
        ('景', "ideographs"),
        ('장', "hangul"),
        ('द', "Devanagari"),
        ('ا', "Arabic"),
        ('С', "Cyrillic"),
        ('\u{3B1}', "Greek"),
        ('\u{5D0}', "Hebrew"),
        ('\u{E01}', "Thai"),
        ('\u{1F600}', "emoji"),
        ('\u{10A0}', "another writing"),
    ] {
        assert!(!has_said(&text, letter), "{name}: said before it lacks");
        // In the middle of a line, drawn by the layout and by the direct line alike.
        let line = format!("Sol {letter}");
        assert!(text.width(Style::Row, &line) > text.width(Style::Row, "Sol "));
        assert!(has_said(&text, letter), "{name}: a box, and nothing said");
        let message = lacking::message(letter);
        assert!(message.contains(name), "{message}");
        assert!(message.contains(&format!("U+{:04X}", u32::from(letter))));
    }
    assert!(!has_said(&text, 'a'), "the Latin letters are there");
    // The text of a window on a screen of another density says nothing a second time.
    let other = text.at_density(2.0);
    assert!(has_said(&other, 'シ'), "said again at another density");
}

#[test]
fn a_mark_no_font_has_is_said_and_not_the_letter_it_is_on() {
    // A digit in its key: the digit, the selector of its variant, the key.
    let text = given_text(&[("Given Sans", &letters_of(&["1"], true))], 1.0);
    assert!(!has_said(&text, '\u{20E3}') && !has_said(&text, '1'));
    text.width(Style::Row, "1\u{FE0F}\u{20E3}");
    assert!(has_said(&text, '\u{20E3}'), "the key lacks");
    assert!(!has_said(&text, '1'), "the digit is there");
}

#[test]
fn the_punctuation_of_chinese_and_japanese_is_said_with_their_ideographs() {
    for sign in ['。', '、', '：', '（'] {
        let message = lacking::message(sign);
        assert!(message.contains("Chinese and Japanese"), "{message}");
    }
}

#[test]
fn the_gauge_is_13_points_regular_its_digits_at_one_width() {
    // The readout of the engine in the header of the web editor: 13 on 19.5, 400, `tabular-nums`.
    let gauge = STYLES[place(Style::Gauge)];
    assert_eq!((gauge.points, gauge.weight), (13.0, Weight::Regular));
    assert!(gauge.tabular && gauge.family == Family::Sans);
    // The title of a page of a window: 16 on 24, 600.
    let page = STYLES[place(Style::PageTitle)];
    assert_eq!((page.points, page.weight), (16.0, Weight::Semibold));
}

#[test]
fn a_thousand_readouts_that_change_draw_without_allocating() {
    use std::fmt::Write;
    let Some(text) = system_text(2.0) else {
        return;
    };
    let mut canvas = filled_canvas(400, 60, BLACK);
    let value = |index: u32, style: Style| {
        let mut written = crate::widgets::Small::new();
        let number = f64::from(index) * 1.37 - 300.0;
        let written_ok = match style {
            Style::Figures | Style::Gauge => {
                write!(written, "{index} FPS · {:.1} Mio", number.abs())
            }
            Style::Readout => write!(written, "X {number:.2} · Y {:.2} m", -number),
            _ => write!(written, "{number:.2}"),
        };
        assert!(written_ok.is_ok());
        written
    };
    for style in [
        Style::Figures,
        Style::Gauge,
        Style::Readout,
        Style::Mini,
        Style::Value,
    ] {
        // Warmed: the characters of the readouts are held, their glyphs at every quarter.
        for index in 0..64 {
            let shown = value(index, style);
            text.draw(
                &mut canvas,
                (4 + i64::from(index % 4), 4),
                style,
                WHITE,
                shown.as_str(),
            );
        }
        let counted = allocation_counter::measure(|| {
            for index in 1000..2000 {
                let shown = value(index, style);
                let x = 4 + i64::from(index % 4);
                text.draw(&mut canvas, (x, 4), style, WHITE, shown.as_str());
                assert!(text.width(style, shown.as_str()) > 0);
            }
        });
        assert_eq!(counted.count_total, 0, "{style:?}: {counted:?}");
    }
}

#[test]
fn ideographs_take_a_regular_face_and_a_bold_one_from_the_families_set_first() {
    // The first family of the setting the system has draws the ideographs and the kana: a
    // regular face for the regular and the medium, a bold one for the semibold; never the heavier
    // face the system gives first.
    let Some(text) = system_text(1.0) else {
        return;
    };
    let face = |style, sample| {
        text.faces(style, sample)
            .into_iter()
            .find(|(family, _)| HAN_FALLBACKS.iter().any(|set| family.starts_with(set)))
    };
    let han = "\u{4e2d}\u{6587}";
    let Some((regular, light)) = face(Style::Row, han) else {
        let installed = HAN_FALLBACKS.iter().find(|family| text.has_family(family));
        assert!(
            installed.is_none(),
            "{installed:?} is on this system, yet {:?} draws the ideographs",
            text.faces(Style::Row, han)
        );
        return;
    };
    assert!(light < 500.0, "{regular} at {light}");
    assert_eq!(face(Style::Button, han), Some((regular.clone(), light)));
    assert_eq!(
        face(Style::Row, "\u{3072}\u{3089}"),
        Some((regular.clone(), light))
    );
    let Some((bold, heavy)) = face(Style::Title, han) else {
        panic!("no bold face for the ideographs");
    };
    assert!(heavy > light, "{bold} at {heavy}");
}

#[test]
fn a_screen_of_more_glyphs_than_the_cache_holds_is_soon_drawn_with_none_rasterized_again() {
    let Some(text) = system_text(2.0) else {
        return;
    };
    let Some(smooth) = text.smooth.as_ref() else {
        return;
    };
    // A cache of 32 glyphs a generation, that may grow to 256.
    smooth.borrow_mut().glyphs = Glyphs::new(
        ((32, 1 << 20), (256, 8 << 20)),
        CACHE_HINTERS as usize,
        (SUBPIXEL_STEPS as usize, REGRETS_SHARE as usize),
    );
    let rasterized = || smooth.borrow().glyphs.rasterized();
    let lines = [
        "ABCDEFGHIJKLMNOPQRSTUVWXYZ",
        "abcdefghijklmnopqrstuvwxyz",
        "0123456789 àéèêëîïôöùûüç",
    ];
    let mut canvas = filled_canvas(900, 200, BLACK);
    let draw = |canvas: &mut Canvas| {
        for (row, line) in (0..).zip(lines) {
            text.draw(canvas, (4, 4 + row * 40), Style::Body, WHITE, line);
        }
    };
    for _ in 0..12 {
        draw(&mut canvas);
    }
    let before = rasterized();
    draw(&mut canvas);
    assert_eq!(rasterized(), before, "rasterized again at each image");
    // Emptied, the cache goes back to its first bounds and gives back what it grew past them.
    let ((grown, _), _) = smooth.borrow().glyphs.room();
    assert!(grown > 32, "the cache grew to {grown} glyphs");
    smooth.borrow_mut().glyphs.clear();
    let (bound, rooms) = smooth.borrow().glyphs.room();
    assert_eq!(bound, (32, 1 << 20));
    assert!(rooms.iter().all(|room| *room <= 1 << 20), "{rooms:?}");
}

#[test]
fn the_weight_of_a_light_text_or_the_bounds_of_the_icons_changed_keep_the_lines_and_the_glyphs() {
    let Some(mut text) = system_text(2.0) else {
        return;
    };
    let mut drawn = filled_canvas(400, 60, BLACK);
    text.draw(&mut drawn, (4, 4), Style::Body, WHITE, "Lines kept");
    let held = |text: &Text| {
        text.smooth.as_ref().map(|smooth| {
            let smooth = smooth.borrow();
            (
                smooth.layouts.len(),
                smooth.glyphs.storage(),
                smooth.glyphs.rasterized(),
            )
        })
    };
    let before = held(&text);
    let heavier = TextValues {
        light_gamma: TextValues::default().light_gamma + 0.5,
        ..TextValues::default()
    };
    assert!(text.apply(&heavier));
    assert_eq!(held(&text), before, "the weight of a light text alone");
    let icons = TextValues {
        cache_icons: heavier.cache_icons * 2,
        cache_icon_bytes: heavier.cache_icon_bytes * 2,
        ..heavier.clone()
    };
    assert!(text.apply(&icons));
    assert_eq!(held(&text), before, "the bounds of the icons alone");
    let larger = TextValues {
        size_row: SIZE_ROW * 2.0,
        ..icons
    };
    assert!(text.apply(&larger));
    assert_ne!(held(&text), before, "a size changed lays the lines again");
}

#[test]
fn the_boundary_nearest_a_point_is_found_in_the_line_as_drawn() {
    let Some(text) = system_text(2.0) else {
        return;
    };
    for (style, line) in [
        (Style::Row, "Forêt sous la neige"),
        (Style::Figures, "12.50"),
    ] {
        assert_eq!(text.nearest(style, line, -5.0), 0);
        assert_eq!(text.nearest(style, line, 10_000.0), line.len());
        for (at, _) in line.char_indices().skip(1) {
            let reach = text.width(style, &line[..at]) as f32;
            assert_eq!(
                text.nearest(style, line, reach - 0.5),
                at,
                "{line:?} at {at}"
            );
        }
    }
    assert_eq!(text.nearest(Style::Row, "", 30.0), 0);
}

/// The words of the interface of the editor, one line for each label: the text of each in the
/// fifteen languages, in the order of [`FIFTEEN`]. Read from its source: the editor is built under
/// macOS alone, and its languages are read on every system.
fn labels() -> Vec<Vec<String>> {
    let source = include_str!("../../../t3dd_editor/src/labels.rs");
    source
        .split("\n            L::")
        .skip(1)
        .filter_map(|entry| {
            let (name, texts) = entry.split_once(" => [")?;
            let is_label = name.chars().all(char::is_alphanumeric);
            // One word for every language, written once.
            let same =
                (texts.split_once(']')).is_some_and(|(list, _)| list.ends_with("; LANGUAGE_COUNT"));
            let strings = strings_of(texts);
            is_label.then(|| match same {
                true => vec![strings.concat(); FIFTEEN.len()],
                false => strings,
            })
        })
        .collect()
}

/// The strings of the list written in `code`, up to its closing bracket: what a macro joins is one
/// string of the parts it writes between quotes.
fn strings_of(code: &str) -> Vec<String> {
    let mut strings = Vec::new();
    let mut item = String::new();
    let (mut quoted, mut depth) = (false, 0_u32);
    let mut signs = code.chars();
    while let Some(sign) = signs.next() {
        match (quoted, sign) {
            (_, '"') => quoted = !quoted,
            // Escaped: a quote, a backslash or a line; none is a letter to look for.
            (true, '\\') => {
                signs.next();
            }
            (true, letter) => item.push(letter),
            (false, '(') => depth += 1,
            (false, ')') => depth -= 1,
            (false, ',') if depth == 0 => strings.push(std::mem::take(&mut item)),
            (false, ']') => break,
            (false, _) => {}
        }
    }
    // The last one, when no comma closes it.
    if !item.is_empty() {
        strings.push(item);
    }
    strings
}

/// Every word of the interface in the fifteen languages is drawn with no box by the fonts shipped
/// alone, on a machine whose system has no font at all; its styles in capitals too. Fault seen
/// failing: no font shipped, the dots in the place of the fonts and boxes for eleven writings.
#[test]
fn the_fonts_shipped_alone_have_every_letter_of_the_interface_in_its_fifteen_languages() {
    let labels = labels();
    assert!(labels.len() > 1_000, "{} labels read", labels.len());
    for texts in &labels {
        assert_eq!(texts.len(), FIFTEEN.len(), "{texts:?}");
    }
    for (at, (language, _)) in FIFTEEN.into_iter().enumerate() {
        let text = given_text_with(&[], 1.0, &shipped(language), &TextValues::default());
        assert!(text.smooth());
        for style in [Style::Row, Style::Section] {
            for texts in &labels {
                assert!(
                    text.has_letters(style, &texts[at]),
                    "{language}: a box in {:?}",
                    texts[at]
                );
            }
        }
        let mut said = String::new();
        text.write_lacking(&mut said);
        assert_eq!((text.lacking(), said.as_str()), (0, ""), "{language}");
    }
}

/// The same number of Unicode is drawn in the forms of its language, whatever was drawn before:
/// the name of a file in Korean read first never gives its forms to Chinese. Fault seen failing:
/// Japanese and Korean drawn in the forms of Chinese.
#[test]
fn the_ideographs_take_the_forms_of_the_language() {
    let of = |code: &str| {
        let font = t3dd_fonts::FONTS.iter().find(|font| font.language == code);
        font.map_or("", |font| font.name)
    };
    let family = |text: &Text, sample: &str| {
        let faces = text.faces(Style::Row, sample);
        faces.into_iter().map(|(family, _)| family).next()
    };
    let mut text = given_text_with(&[], 1.0, &shipped("fr"), &TextValues::default());
    text.width(Style::Row, "장면");
    for (language, forms) in [
        ("fr", "zh"),
        ("ja", "ja"),
        ("ko", "ko"),
        ("zh", "zh"),
        ("ja-JP", "ja"),
        ("de", "zh"),
    ] {
        text.set_language(language);
        // The punctuation too: a font without ideographs never comes before for it.
        for sample in ["直", "骨", "、", "。"] {
            assert!(text.has_letters(Style::Row, sample));
            assert_eq!(
                family(&text, sample).as_deref(),
                Some(of(forms)),
                "{sample} in {language}"
            );
        }
        // Opened in the language rather than changed to it: the same.
        let opened = given_text_with(&[], 1.0, &shipped(language), &TextValues::default());
        opened.width(Style::Row, "직 直");
        assert_eq!(family(&opened, "直").as_deref(), Some(of(forms)));
    }
}

/// A font shipped is read only once a letter lacks, and then alone; a text the fonts of the system
/// draw whole reads none. Fault seen failing: every font read when the text is.
#[test]
fn a_font_shipped_is_read_only_when_a_letter_lacks() {
    let words = FIFTEEN.map(|(_, words)| words);
    let latin = letters_of(&words, true) + WARM_SHAPES;
    let system: &[(&str, &str)] = &[("Given Sans", &latin)];
    let text = given_text_with(system, 1.0, &shipped("fr"), &TextValues::default());
    text.width(Style::Row, "Scène");
    assert_eq!(shipped_read(&text), 0, "no letter lacks");
    text.width(Style::Row, "दृश्य");
    assert_eq!(shipped_read(&text), 1, "the letters of Hindi alone");
    assert!(text.has_letters(Style::Row, "Scène दृश्य"));
    assert_eq!(text.lacking(), 0);
    // A line already laid is found again with nothing allocated.
    let counted = allocation_counter::measure(|| {
        text.width(Style::Row, "दृश्य");
    });
    assert_eq!(counted.count_total, 0, "{counted:?}");
}

/// The font the language of the text needs is read when the text is made ready or takes the
/// language, never by the first image that draws it; a language the system draws whole reads none.
/// Fault seen failing: the font of Hindi read by the first line drawn in it.
#[test]
fn the_font_of_the_language_is_read_before_the_images() {
    let latin = letters_of(&FIFTEEN.map(|(_, words)| words), true) + WARM_SHAPES;
    let system: &[(&str, &str)] = &[("Given Sans", &latin)];
    let french = given_text_with(system, 1.0, &shipped("fr"), &TextValues::default());
    assert_eq!(shipped_read(&french), 0);
    let mut text = given_text_with(system, 1.0, &shipped("hi"), &TextValues::default());
    let drawn = |text: &Text, words: &str| {
        let ready = shipped_read(text);
        assert!(text.has_letters(Style::Row, words), "{words}");
        assert_eq!(shipped_read(text), ready, "{words} reads no font more");
        ready
    };
    assert_eq!(drawn(&text, "दृश्य"), 1);
    for (code, read) in [("ar", 2), ("ja", 3), ("ko", 4), ("zh", 5)] {
        text.set_language(code);
        let words = FIFTEEN.iter().find(|(of, _)| *of == code);
        assert_eq!(drawn(&text, words.map_or("", |(_, words)| words)), read);
    }
}

/// Every label of the interface, in each of the fifteen languages, is drawn with no font more read
/// than those the preparation read, on a system that has the letters of French and the signs alone;
/// changed to a language or opened in it. Fault seen failing: the letters of Vietnamese and of
/// Turkish read by the first line drawn in them.
#[test]
fn no_label_of_the_fifteen_languages_reads_a_font_during_an_image() {
    let french = letters_of(&[], true) + WARM_SHAPES;
    let system: &[(&str, &str)] = &[("Given Sans", &french)];
    let labels = labels();
    for (at, (language, _)) in FIFTEEN.into_iter().enumerate() {
        let mut changed = given_text_with(system, 1.0, &shipped("en"), &TextValues::default());
        changed.set_language(language);
        let opened = given_text_with(system, 1.0, &shipped(language), &TextValues::default());
        for text in [changed, opened] {
            let ready = shipped_read(&text);
            let own = (text.smooth.as_ref()).map_or("", |smooth| smooth.borrow().ranking.letters());
            // A font can lack a single one of the Latin letters: each is prepared.
            let letters = labels.iter().flat_map(|texts| texts[at].chars());
            let forgotten: BTreeSet<char> = letters
                .filter(|letter| {
                    let latin = *letter < '\u{250}' || ('\u{1E00}'..'\u{1F00}').contains(letter);
                    latin && !WARM_SIGNS.contains(*letter) && !own.contains(*letter)
                })
                .collect();
            assert!(forgotten.is_empty(), "{language}: {forgotten:?}");
            for texts in &labels {
                assert!(text.has_letters(Style::Row, &texts[at]));
                assert_eq!(shipped_read(&text), ready, "{language}: {}", texts[at]);
            }
        }
    }
}

/// The signs of the interface a system lacks are read before the images, whichever it lacks, from
/// the fonts of signs: never from one of ideographs, far heavier. Faults seen failing: the arrows
/// read from the font of Chinese; « ⌃ » read by the first line that holds it.
#[test]
fn the_signs_of_the_interface_are_read_before_the_images_from_the_fonts_of_signs() {
    let letters = letters_of(&[], true);
    let some = letters.clone() + "←✕";
    for has in [letters, some] {
        let system: &[(&str, &str)] = &[("Given Sans", &has)];
        let text = given_text_with(system, 1.0, &shipped("fr"), &TextValues::default());
        let ready = languages_read(&text);
        assert_eq!(ready, ["", ""], "the two fonts of signs alone");
        for sign in WARM_SHAPES.chars() {
            assert!(text.has_letters(Style::Row, &format!("a{sign}")), "{sign}");
        }
        assert!(text.has_letters(Style::Row, "⌃⌥⎋⇞"));
        assert_eq!(languages_read(&text), ready);
    }
}

/// The names of the languages, shown in their own letters by the settings, read no font during an
/// image once asked for, at another density and after another language too; and none is read before.
/// Fault seen failing: the font of each writing read by the image that opens the list.
#[test]
fn the_words_asked_for_are_read_before_the_images() {
    let names = ["हिन्दी", "日本語", "한국어", "Русский", "中文", "العربية"];
    let has = letters_of(&[], true) + WARM_SHAPES;
    let system: &[(&str, &str)] = &[("Given Sans", &has)];
    let mut text = given_text_with(system, 1.0, &shipped("fr"), &TextValues::default());
    assert_eq!(shipped_read(&text), 0, "not at the opening");
    text.prepare_words(&names.concat());
    let drawn = |text: &Text| {
        let ready = shipped_read(text);
        assert!(ready > 0);
        for name in names {
            assert!(text.has_letters(Style::Row, name), "{name}");
            assert_eq!(shipped_read(text), ready, "{name} reads no font more");
        }
    };
    drawn(&text);
    text.prepare(2.0);
    drawn(&text);
    text.set_language("ja");
    drawn(&text);
}

/// In a language that writes no ideograph, a sign keeps its font once a name in Chinese is drawn,
/// whose punctuation stays that of the font of ideographs. Fault seen failing: « ← » drawn by the
/// font of Chinese after the name.
#[test]
fn a_name_in_chinese_does_not_change_the_font_of_the_signs() {
    let has = letters_of(&[], true);
    let system: &[(&str, &str)] = &[("Given Sans", &has)];
    let text = given_text_with(system, 1.0, &shipped("fr"), &TextValues::default());
    let family = |sample: &str| {
        let faces = text.faces(Style::Row, sample);
        faces.into_iter().map(|(family, _)| family).next()
    };
    let before = family("←");
    assert!(before.is_some());
    assert!(text.has_letters(Style::Row, "场景、中。"));
    assert_eq!(family("←"), before);
    let ideographs = family("中");
    assert_ne!(ideographs, before);
    assert_eq!(
        [family("、"), family("。")],
        [ideographs.clone(), ideographs]
    );
}

/// A sign of a key the system has stays its own beside one that lacks. Fault seen failing: « ↩ »
/// drawn by its twin because « ⇞ » lacks.
#[test]
fn a_sign_the_system_has_is_not_drawn_by_its_twin() {
    let has = letters_of(&[], true) + "↩";
    let system: &[(&str, &str)] = &[("Given Sans", &has)];
    let text = given_text_with(system, 1.0, &shipped("fr"), &TextValues::default());
    let glyphs = |words: &str| {
        let Some(smooth) = &text.smooth else {
            panic!("the font given is read");
        };
        assert!(text.has_letters(Style::Row, words));
        let look = text.styles[place(Style::Row)];
        let mut smooth = smooth.borrow_mut();
        let line = smooth.place(&look, text.sizes(&look), words);
        let runs = smooth
            .layouts
            .get(line)
            .lines()
            .flat_map(|line| line.runs());
        runs.flat_map(|run| run.clusters())
            .flat_map(|cluster| cluster.glyphs().map(|glyph| glyph.id).collect::<Vec<_>>())
            .collect::<Vec<_>>()
    };
    assert_eq!(glyphs("↩⇞"), [glyphs("↩"), glyphs("⎗")].concat());
    assert_ne!(glyphs("↩"), glyphs("⮐"));
}

/// The signs of the keys no shipped font has are drawn by their twins, with no box and nothing said
/// to lack, each at its place in the line; a system that has them draws them. Fault seen failing: a
/// box in the place of each.
#[test]
fn the_signs_of_the_keys_are_drawn_by_the_fonts_shipped() {
    let text = given_text_with(&[], 1.0, &shipped("fr"), &TextValues::default());
    for (sign, twin) in KEY_TWINS.iter().copied() {
        assert_eq!(sign.len_utf8(), twin.len_utf8());
        for style in [Style::Row, Style::Section] {
            let (words, as_twin) = (format!("⌘{sign} a"), format!("⌘{twin} a"));
            assert!(text.has_letters(style, &words), "a box in {words}");
            assert_eq!(text.width(style, &words), text.width(style, &as_twin));
            assert_eq!(text.fit(style, &words, text.width(style, &words)), words);
        }
    }
    assert_eq!(text.lacking(), 0);
    let system: &[(&str, &str)] = &[("Given Sans", "⌘↩⇥⇞⇟ a←✕")];
    let own = given_text_with(system, 1.0, &shipped("fr"), &TextValues::default());
    let faces = |text: &Text| text.faces(Style::Row, "↩").into_iter().next();
    assert_eq!(
        faces(&own).map(|(family, _)| family).as_deref(),
        Some("Given Sans")
    );
}

/// The setting says when the fonts shipped draw, and is taken with no restart. Fault seen failing:
/// a value changed that moves nothing.
#[test]
fn the_setting_says_when_the_fonts_shipped_draw() {
    let words = FIFTEEN.map(|(_, words)| words);
    let latin = letters_of(&words, true);
    let system: &[(&str, &str)] = &[("Given Sans", &latin)];
    let with = |shipped_fonts| TextValues {
        shipped_fonts,
        ..TextValues::default()
    };
    let sans = |text: &Text| {
        let smooth = text.smooth.as_ref()?;
        Some(smooth.borrow().sans.clone())
    };
    let mut text = given_text_with(system, 1.0, &shipped("fr"), &with(ShippedFonts::Off));
    assert!(!text.has_letters(Style::Row, "장면"));
    let mut said = String::new();
    text.write_lacking(&mut said);
    assert_eq!(said, "Hangul (U+C7A5)");
    assert!(text.apply(&with(ShippedFonts::AfterSystem)));
    assert_eq!(text.lacking(), 0, "asked again, nothing said lacks");
    assert!(text.has_letters(Style::Row, "장면"));
    assert_eq!(sans(&text).as_deref(), Some("Given Sans"));
    assert!(text.apply(&with(ShippedFonts::BeforeSystem)));
    assert_ne!(sans(&text).as_deref(), Some("Given Sans"));
    assert!(text.has_letters(Style::Row, "Scène 장면 景"));
    assert!(text.apply(&with(ShippedFonts::Off)));
    assert_eq!(sans(&text).as_deref(), Some("Given Sans"));
    assert!(!text.has_letters(Style::Row, "장면"));
}
