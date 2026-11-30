//! The tests of the text. Those that read the fonts of the system skip, said, where they are
//! missing (they are the fonts of macOS).

use super::*;
use crate::canvas::rgb;

/// The font of the system the preview reads by default.
const SYSTEM_FONT: &str = "/System/Library/Fonts/SFNS.ttf";

const WHITE: Pixel = rgb(255, 255, 255);
const BLACK: Pixel = rgb(0, 0, 0);

/// The text of the fonts of the system at `scale` pixels to the point; `None`, said, where they
/// are missing.
fn system_text(scale: f64) -> Option<Text> {
    let mono = DEFAULT_MONO_FONTS.map(Path::new);
    match Text::try_load(Path::new(SYSTEM_FONT), &mono) {
        Ok(mut text) => {
            text.prepare(scale);
            Some(text)
        }
        Err(error) => {
            eprintln!("skipped: {error}");
            None
        }
    }
}

fn canvas(width: u32, height: u32, color: Pixel) -> Canvas {
    let mut canvas = Canvas::with_capacity(width as usize * height as usize);
    canvas.resize(width, height);
    canvas.fill(0, 0, i64::from(width), i64::from(height), color);
    canvas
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
        .bytes()
        .as_chunks::<4>()
        .0
        .iter()
        .map(|pixel| u64::from(pixel[1]))
        .sum()
}

#[test]
fn a_text_is_measured_cut_and_drawn_smoothed() {
    let mut text = Text::load(Path::new(SYSTEM_FONT));
    text.prepare(2.0);
    let wide = text.width(Style::Body, "Entity 12");
    assert!(wide > text.width(Style::Body, "Entity"));
    assert!(text.width(Style::Title, "Entity") >= text.width(Style::Body, "Entity"));
    assert_eq!(text.fit(Style::Body, "Entity 12", wide), "Entity 12");
    assert!(text.fit(Style::Body, "Entity 12", wide / 2).len() < "Entity 12".len());
    let mut canvas = canvas(200, 60, BLACK);
    let end = text.draw(&mut canvas, (4, 4), Style::Body, WHITE, "Ag");
    assert!(end > 4);
    let pixels = canvas.bytes().as_chunks::<4>().0;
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
    let mut text = Text::load(Path::new("/no/such/font.ttf"));
    text.prepare(2.0);
    assert!(!text.smooth());
    assert!(text.width(Style::Label, "OK") > 0);
    let fitted = text.fit_cut(Style::Label, "A long name", 30, Cut::End);
    assert!(fitted.width() <= 30);
    let mut canvas = canvas(100, 30, BLACK);
    text.draw_fitted(&mut canvas, (0, 0), Style::Label, WHITE, fitted);
    let not_a_font = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
    for path in [Path::new("/no/such/font.ttf"), not_a_font.as_path()] {
        let Err(error) = Text::try_load(path, &[]) else {
            panic!("{} read as a font", path.display());
        };
        assert_eq!(error.path, path);
        assert!(!error.to_string().is_empty());
    }
}

#[test]
fn the_words_of_the_interface_in_french_draw_without_a_question_mark() {
    let Some(text) = system_text(2.0) else {
        return;
    };
    let question = text.width(Style::Row, "?");
    for word in [
        "Propriétés",
        "Scène",
        "Créer",
        "Édition",
        "Fenêtre",
        "pas encore dans le moteur",
        "Œuvre, cœur, ça, où, île, naïf, août",
        "« Lumière » — l’éclairage – 90° × 2 … ‹ › ·",
        "▸ ▾",
    ] {
        let mut canvas = canvas(900, 60, BLACK);
        let end = text.draw(&mut canvas, (0, 0), Style::Row, WHITE, word);
        assert_eq!(end, text.width(Style::Row, word), "{word}");
        // Each letter is drawn as itself: a word does not measure as many question marks.
        let count = i64::try_from(word.chars().count()).unwrap_or(i64::MAX);
        assert_ne!(text.width(Style::Row, word), count * question, "{word}");
    }
    // The letter with its accent differs from the letter alone, in ink and in place.
    for (plain, accented) in [("e", "é"), ("E", "É"), ("c", "ç"), ("oe", "œ")] {
        let mut first = canvas(60, 60, BLACK);
        let mut second = canvas(60, 60, BLACK);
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
    let mut canvas = canvas(200, 40, BLACK);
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
