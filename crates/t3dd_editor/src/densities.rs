//! The texts of the windows of their own of the panels that lie on a screen of another density
//! than the main window's, out of the loop of the window so that they are tried without one: one
//! text per such density, its fonts shared with the main window's text and its caches its own,
//! made the first time a window draws at that density and forgotten once none does. While a
//! window of its own draws or hears an event, the text at its density stands in the main window's,
//! so that the one code of drawing and measuring serves every density (no second copy of it).

use t3dd_controls::settings::TextValues;
use t3dd_controls::text::Text;
use t3dd_controls::widgets::Look;

/// The texts at the densities of the windows of their own that are not the main window's.
pub(crate) struct Densities {
    /// The texts kept, each at a density no other one is at.
    texts: Vec<Text>,
    /// Whether the density of a window of its own stands in the main window's, and the rank of
    /// the text standing in the main text, if one does.
    traded: bool,
    standing: Option<usize>,
}

impl Densities {
    /// No text kept.
    pub(crate) fn new() -> Self {
        Self {
            texts: Vec::new(),
            traded: false,
            standing: None,
        }
    }

    /// Makes a text ready at `scale` pixels to the point, at the scale of the text of `main`,
    /// unless `main` is at that density: the one kept at it, made again only when the scale of the
    /// text changed; else one made from `main`. Nothing is made again while neither changes. Out
    /// of a trade; off the images (at a draw of a window that changed).
    pub(crate) fn ready(&mut self, main: &Text, scale: f64) {
        if main.scale() == scale {
            return;
        }
        match self.texts.iter_mut().find(|text| text.scale() == scale) {
            Some(text) => text.prepare_like(scale, main),
            None => self.texts.push(main.at_density(scale)),
        }
    }

    /// Gives the settings of the text of the controls `values` to every text kept, as the main
    /// window's takes them ([`Text::apply`]). Out of a trade; off the images (a setting changed).
    pub(crate) fn apply(&mut self, values: &TextValues) {
        for text in &mut self.texts {
            text.apply(values);
        }
    }

    /// Gives the language `code` to every text kept, as the main window's takes it
    /// ([`Text::set_language`]). Out of a trade; off the images.
    pub(crate) fn set_language(&mut self, code: &str) {
        for text in &mut self.texts {
            text.set_language(code);
        }
    }

    /// Forgets the texts at the density of `main` and those at a density `drawn` says no window
    /// draws at any more. Out of a trade.
    pub(crate) fn forget(&mut self, main: &Text, drawn: impl Fn(f64) -> bool) {
        self.texts
            .retain(|text| text.scale() != main.scale() && drawn(text.scale()));
    }

    /// Trades the density of the main window (its text, its look, the pixels to the point of its
    /// screen standing, none for its own) with that of a window of its own (its look and its
    /// screen as last drawn): the text kept at the density of its look stands in the main text, if
    /// one is kept (else the main text serves, at the same density). The next call trades them
    /// back, whatever is kept.
    pub(crate) fn trade(
        &mut self,
        (text, look, screen): (&mut Text, &mut Look, &mut Option<f64>),
        apart: (&mut Look, &mut Option<f64>),
    ) {
        std::mem::swap(look, apart.0);
        std::mem::swap(screen, apart.1);
        self.traded = !self.traded;
        let rank = if self.traded {
            self.standing = self
                .texts
                .iter()
                .position(|kept| kept.scale() == look.scale);
            self.standing
        } else {
            self.standing.take()
        };
        if let Some(kept) = rank.and_then(|rank| self.texts.get_mut(rank)) {
            std::mem::swap(text, kept);
        }
    }

    /// Whether the density of a window of its own stands in the main window's.
    pub(crate) fn traded(&self) -> bool {
        self.traded
    }

    /// The texts kept.
    #[cfg(test)]
    fn kept(&self) -> usize {
        self.texts.len()
    }
}

#[cfg(test)]
mod tests {
    use super::Densities;
    use crate::test_kit;
    use t3dd_controls::text::{Style, Text};
    use t3dd_controls::widgets::Look;

    /// What the main window draws and hears at: its text, its look, and the pixels to the point
    /// of the screen standing (none: its own).
    struct Main {
        text: Text,
        look: Look,
        screen: Option<f64>,
    }

    /// A window of its own: its look and its screen as last drawn.
    struct Apart {
        look: Look,
        screen: Option<f64>,
    }

    impl Main {
        /// The main window, at 2 pixels to the point.
        fn new() -> Self {
            Self {
                text: test_kit::text(2.0),
                look: crate::test_kit::look(2.0),
                screen: None,
            }
        }

        /// A window of its own last drawn on a screen at `screen` pixels to the point, its text
        /// made ready by `densities`.
        fn apart(&self, screen: f64, densities: &mut Densities) -> Apart {
            densities.ready(&self.text, screen);
            Apart {
                look: crate::test_kit::look(screen),
                screen: Some(screen),
            }
        }

        /// Trades its density with that of `apart`.
        fn trade(&mut self, densities: &mut Densities, apart: &mut Apart) {
            let main = (&mut self.text, &mut self.look, &mut self.screen);
            densities.trade(main, (&mut apart.look, &mut apart.screen));
        }
    }

    /// A window of its own on a screen at 1 pixel to the point, the main window's at 2: what
    /// stands in for its draw and its events is at its density (the text measures half the main
    /// window's, the look is at 1, the screen is its own); traded back, the main window has its
    /// own again.
    #[test]
    fn a_window_on_a_screen_of_another_density_draws_at_its_density_and_the_main_one_keeps_its_own()
    {
        let mut densities = Densities::new();
        let mut main = Main::new();
        let mut apart = main.apart(1.0, &mut densities);
        let word = "Properties";
        let (line, width) = (
            main.text.line_height(Style::Body),
            main.text.width(Style::Body, word),
        );
        main.trade(&mut densities, &mut apart);
        assert_eq!(main.text.scale(), 1.0, "the text of its density stands in");
        assert_eq!((main.look.scale, main.screen), (1.0, Some(1.0)));
        assert_eq!(main.look.control * 2, crate::test_kit::look(2.0).control);
        let half = (
            main.text.line_height(Style::Body),
            main.text.width(Style::Body, word),
        );
        assert!(
            (half.0 * 2 - line).abs() <= 2 && (half.1 * 2 - width).abs() <= 2,
            "at half the density, half the measures: {half:?} for {line}, {width}"
        );
        main.trade(&mut densities, &mut apart);
        assert_eq!(main.text.scale(), 2.0, "traded back, the main window's own");
        assert_eq!((main.look.scale, main.screen), (2.0, None));
        assert_eq!((apart.look.scale, apart.screen), (1.0, Some(1.0)));
        assert_eq!(main.text.line_height(Style::Body), line);
    }

    /// A window of its own at the main window's density draws with the main window's text: no
    /// second text is made.
    #[test]
    fn a_window_at_the_density_of_the_main_one_draws_with_its_text() {
        let mut densities = Densities::new();
        let mut main = Main::new();
        let mut apart = main.apart(2.0, &mut densities);
        assert_eq!(densities.kept(), 0);
        main.trade(&mut densities, &mut apart);
        assert_eq!((main.text.scale(), main.screen), (2.0, Some(2.0)));
        main.trade(&mut densities, &mut apart);
        assert_eq!((main.text.scale(), main.screen), (2.0, None));
    }

    /// Traded back, the main window has its own text whatever is kept: even when its look is not
    /// yet at the density of its text (drawn before its screen changed) and a text is kept at
    /// the density of that look, while the window of its own traded with had none.
    #[test]
    fn traded_back_the_main_window_has_its_own_text_whatever_is_kept() {
        let mut densities = Densities::new();
        let mut main = Main::new();
        let _at_one = main.apart(1.0, &mut densities);
        main.look = crate::test_kit::look(1.0);
        let mut apart = Apart {
            look: crate::test_kit::look(3.0),
            screen: Some(3.0),
        };
        main.trade(&mut densities, &mut apart);
        assert!(densities.traded());
        main.trade(&mut densities, &mut apart);
        assert!(!densities.traded());
        assert_eq!(main.text.scale(), 2.0, "the main text, not the one at 1");
        assert_eq!(densities.kept(), 1);
    }

    /// The text at a density is made once and kept while a window draws at it: drawn again at
    /// the same density, its caches stay (a text measured again is not laid out again); the scale
    /// of the text of the main window followed; forgotten once no window draws at it.
    // It reads an aid of the tests of the controls, held only with the debug assertions.
    #[cfg(debug_assertions)]
    #[test]
    fn the_text_at_a_density_is_made_once_kept_while_drawn_at_and_forgotten_after() {
        let words = "Background of the sky";
        let mut densities = Densities::new();
        let mut main = Main::new();
        let mut apart = main.apart(1.0, &mut densities);
        main.trade(&mut densities, &mut apart);
        let _ = main.text.width(Style::Body, words);
        let shaped = main.text.shaped();
        main.trade(&mut densities, &mut apart);
        densities.ready(&main.text, 1.0);
        assert_eq!(densities.kept(), 1, "one text per density");
        main.trade(&mut densities, &mut apart);
        // A text laid out again makes its layout: found in the caches, nothing shaped nor made.
        let counted = allocation_counter::measure(|| {
            let _ = main.text.width(Style::Body, words);
        });
        assert_eq!(main.text.shaped(), shaped, "drawn again: its caches kept");
        assert_eq!(counted.count_total, 0, "drawn again: nothing made");
        main.trade(&mut densities, &mut apart);
        // The scale of the text changed in the main window: the text of the other density follows.
        assert!(main.text.set_text_scale(1.2));
        let asked = main.text.text_scale();
        densities.ready(&main.text, 1.0);
        main.trade(&mut densities, &mut apart);
        assert_eq!(main.text.text_scale(), asked);
        main.trade(&mut densities, &mut apart);
        densities.forget(&main.text, |scale| scale == 1.0);
        assert_eq!(densities.kept(), 1, "kept while a window draws at it");
        densities.forget(&main.text, |_| false);
        assert_eq!(densities.kept(), 0, "forgotten once none does");
    }
}
