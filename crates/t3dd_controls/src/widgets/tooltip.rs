//! The bubble of help, the one writing for every control that asks one: a small window of the
//! system without a frame, drawn here, hung at a side of the control the pointer rests on, the
//! pointer going through it. It shows once the pointer has rested on the control for the delay of
//! the look, and goes when the pointer leaves the control, at a press, at a key.
//!
//! It says one sentence: what the control does if it says so, else its name; its shortcut after
//! it in brackets. On the surface of a control, its edge, its rounded corners, its text of a line
//! of a menu wrapped no wider than the most of the look.
//!
//! The clock is given by the caller in milliseconds from an origin of its own: the bubble never
//! reads the time itself, so that a test gives it the time it wants.

use super::empty::{Align, draw_lines, lines_height, lines_width};
use super::surface::{Closes, Side, Surface};
use super::{Look, Rect, paint};
use crate::canvas::Canvas;
use crate::numbers::TWICE;
use crate::text::Text;

/// The side of a control a bubble of help sits at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Placement {
    /// Above: a horizontal bar.
    Top,
    /// To the right: a line of a menu, a vertical bar, a rail.
    Right,
    /// Below.
    Bottom,
    /// To the left: a control at the end of the window (the settings of the header).
    Left,
}

/// What a bubble of help says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tip<'a> {
    /// The name of the control.
    pub name: &'a str,
    /// Its shortcut, empty for none.
    pub shortcut: &'a str,
    /// What it does, or why it cannot be played; empty for nothing more.
    pub explains: &'a str,
}

/// Fixed (format): the bytes the sentence of a bubble keeps room for at its making; a longer one
/// grows it once.
const WORDS_BYTES: usize = 256;

/// The bubble of help, kept by the host: the control the pointer rests on and since when, whether
/// a press or a key put it away, and its sentence as last written.
#[derive(Clone, Debug)]
pub struct Tooltip {
    /// The control the pointer rests on (in the pixels of its window), and the time it came on
    /// it, in milliseconds.
    resting: Option<(Rect, u64)>,
    /// Whether a press, the wheel or a key put it away, until the pointer leaves the control.
    put_away: bool,
    /// Its sentence, written by [`Tooltip::say`].
    words: String,
}

impl Default for Tooltip {
    fn default() -> Self {
        Self::new()
    }
}

impl Tooltip {
    /// A bubble set aside while its host reads what it should say: no room reserved.
    pub const ASIDE: Self = Self {
        resting: None,
        put_away: false,
        words: String::new(),
    };

    /// No bubble. Off the images: it reserves the room of its sentence.
    pub fn new() -> Self {
        Self {
            resting: None,
            put_away: false,
            words: String::with_capacity(WORDS_BYTES),
        }
    }

    /// Follows the control the pointer rests on at `now`: `anchor` the one that asks a bubble, if
    /// any. Another control starts the delay again; none leaves.
    pub fn follow(&mut self, anchor: Option<Rect>, now: u64) {
        match (anchor, self.resting) {
            (Some(anchor), Some((resting, _))) if anchor == resting => {}
            (Some(anchor), _) => {
                self.resting = Some((anchor, now));
                self.put_away = false;
            }
            (None, _) => {
                self.resting = None;
                self.put_away = false;
            }
        }
    }

    /// A press, the wheel or a key came: the bubble goes until the pointer leaves the control.
    pub fn put_away(&mut self) {
        self.put_away = true;
    }

    /// Whether the bubble shows at `now`: the pointer has rested on its control for the delay of
    /// `look`, and nothing put it away since.
    pub fn shown(&self, now: u64, look: &Look) -> bool {
        !self.put_away
            && self
                .resting
                .is_some_and(|(_, since)| now.saturating_sub(since) >= look.tooltip_delay)
    }

    /// When the bubble is due to show, in the milliseconds of the caller, while it waits: the
    /// host wakes then.
    pub fn due(&self, look: &Look) -> Option<u64> {
        if self.put_away {
            return None;
        }
        self.resting
            .map(|(_, since)| since.saturating_add(look.tooltip_delay))
    }

    /// Writes its sentence from `tip`: what the control does, else its name; its shortcut after
    /// it in brackets. No allocation while the sentence fits the room reserved.
    pub fn say(&mut self, tip: &Tip<'_>) {
        let words = &mut self.words;
        words.clear();
        words.push_str(if tip.explains.is_empty() {
            tip.name
        } else {
            tip.explains
        });
        if !tip.shortcut.is_empty() {
            words.push_str(" (");
            words.push_str(tip.shortcut);
            words.push(')');
        }
    }

    /// Its sentence, as last written: the tests read it.
    #[cfg(test)]
    pub fn words(&self) -> &str {
        &self.words
    }

    /// The room its sentence takes within, in pixels: the most of the look less its padding and
    /// its edges.
    fn room(look: &Look) -> i64 {
        (look.tooltip_most - TWICE * look.tooltip_padding.0 - TWICE * look.edge).max(0)
    }

    /// What it opens over the content while it shows at `now`, at `placement` of its control,
    /// its size its sentence's ([`Tooltip::say`]); `None` while it waits or was put away.
    pub fn surface(
        &self,
        now: u64,
        (text, look): (&Text, &Look),
        placement: Placement,
    ) -> Option<Surface> {
        let (anchor, _) = self.resting?;
        if !self.shown(now, look) || self.words.is_empty() {
            return None;
        }
        let style = look.menu_style;
        let room = Self::room(look);
        let (across, down) = look.tooltip_padding;
        let size = (
            lines_width(text, style, &self.words, room) + TWICE * (across + look.edge),
            lines_height(text, style, &self.words, room) + TWICE * (down + look.edge),
        );
        let side = match placement {
            Placement::Top => Side::Above,
            Placement::Right => Side::Right,
            Placement::Bottom => Side::Below,
            Placement::Left => Side::Left,
        };
        Some(Surface {
            anchor,
            side,
            align: Align::Middle,
            gap: look.tooltip_offset,
            size,
            least: size,
            pointer_through: true,
            closes: Closes::ALL,
        })
    }

    /// Draws its sentence at (0, 0) of the canvas of its window, `size` large: the surface of a
    /// control, its edge, its rounded corners, the text wrapped in it.
    pub fn draw_surface(
        &self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        size: (i64, i64),
    ) {
        paint::bubble_frame(canvas, look, Rect::new(0, 0, size.0, size.1));
        let (across, down) = look.tooltip_padding;
        draw_lines(
            canvas,
            text,
            ((across + look.edge, down + look.edge), Self::room(look)),
            (look.menu_style, look.text, Align::Start),
            &self.words,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_kit::{canvas, text};
    use super::*;

    const CONTROL: Rect = Rect::new(400, 10, 28, 28);

    #[test]
    fn the_look_of_a_bubble_is_the_web_editor_s() {
        // Shown after a second (the chart §4.14, DEC-287); `01-en-tete.md`: 4 8 inside, 291 at
        // most, radius 6.
        let look = Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        );
        assert_eq!(look.tooltip_delay, 1_000);
        assert_eq!(look.tooltip_padding, (8, 4));
        assert_eq!(look.tooltip_most, 291);
        assert_eq!(look.radius_middle, 6);
        assert_eq!(
            Look::chart(
                &crate::settings::LookValues::default(),
                &crate::widgets::SystemLook::default(),
                2.0
            )
            .tooltip_most,
            582,
            "in points"
        );
    }

    #[test]
    fn a_bubble_shows_after_the_delay_on_one_control_and_starts_again_on_another() {
        let look = Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        );
        let mut tip = Tooltip::new();
        tip.follow(Some(CONTROL), 1_000);
        assert_eq!(tip.due(&look), Some(2_000));
        tip.follow(Some(CONTROL), 1_999);
        assert!(!tip.shown(1_999, &look), "not before the delay");
        assert!(tip.shown(2_000, &look));
        let other = Rect::new(440, 10, 28, 28);
        tip.follow(Some(other), 2_100);
        assert!(!tip.shown(2_100, &look), "another control waits again");
        assert!(tip.shown(3_100, &look));
        tip.follow(None, 3_200);
        assert!(!tip.shown(5_000, &look), "the pointer left: none");
        assert_eq!(tip.due(&look), None);
    }

    #[test]
    fn a_press_or_a_key_puts_it_away_until_the_pointer_leaves_its_control() {
        let look = Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        );
        let mut tip = Tooltip::new();
        tip.follow(Some(CONTROL), 0);
        assert!(tip.shown(1_100, &look));
        tip.put_away();
        tip.follow(Some(CONTROL), 700);
        assert!(!tip.shown(5_000, &look), "gone while the pointer stays");
        assert_eq!(tip.due(&look), None, "nothing to wake for");
        tip.follow(None, 5_100);
        tip.follow(Some(CONTROL), 5_200);
        assert!(tip.shown(6_200, &look), "back once the pointer came again");
    }

    #[test]
    fn it_says_what_the_control_does_else_its_name_and_its_shortcut_in_brackets() {
        let mut tip = Tooltip::new();
        let named = Tip {
            name: "Réglages",
            shortcut: "⌘,",
            explains: "",
        };
        tip.say(&named);
        assert_eq!(tip.words(), "Réglages (⌘,)");
        tip.say(&Tip {
            explains: "Ouvre les réglages",
            ..named
        });
        assert_eq!(tip.words(), "Ouvre les réglages (⌘,)", "never the name too");
        tip.say(&Tip {
            shortcut: "",
            ..named
        });
        assert_eq!(tip.words(), "Réglages");
    }

    #[test]
    fn its_window_holds_its_sentence_wrapped_within_291_at_its_side_the_pointer_through() {
        let (look, text) = (
            Look::chart(
                &crate::settings::LookValues::default(),
                &crate::widgets::SystemLook::default(),
                1.0,
            ),
            text(1.0),
        );
        let mut tip = Tooltip::new();
        tip.follow(Some(CONTROL), 0);
        tip.say(&Tip {
            name: "Relevé",
            shortcut: "",
            explains: "Images dessinées par seconde, mémoire de la carte graphique et mémoire de \
                       la page. Un tiret : le moteur ne dessine que si quelque chose change.",
        });
        assert_eq!(tip.surface(100, (&text, &look), Placement::Left), None);
        let Some(surface) = tip.surface(1_000, (&text, &look), Placement::Left) else {
            panic!("shown after the delay");
        };
        // A long sentence wraps within the most: its widest line, never past it.
        let width = surface.size.0;
        assert!(
            width <= look.tooltip_most && width > look.tooltip_most * 3 / 4,
            "{width}"
        );
        let line = text.line_height(look.menu_style);
        assert!(
            surface.size.1 >= 2 * line + 2 * look.tooltip_padding.1,
            "wrapped"
        );
        assert_eq!(
            (surface.side, surface.gap),
            (Side::Left, look.tooltip_offset)
        );
        assert!(surface.pointer_through);
        // A short one: its words and its padding, no wider.
        tip.say(&Tip {
            name: "Réglages",
            shortcut: "",
            explains: "",
        });
        let Some(short) = tip.surface(1_000, (&text, &look), Placement::Bottom) else {
            panic!("shown");
        };
        let words = text.width(look.menu_style, "Réglages");
        assert_eq!(
            short.size,
            (
                words + 2 * (look.tooltip_padding.0 + look.edge),
                line + 2 * (look.tooltip_padding.1 + look.edge)
            )
        );
        assert_eq!(short.side, Side::Below);
    }

    #[test]
    fn it_is_drawn_on_the_surface_of_a_control_within_its_edge() {
        let (look, text) = (
            Look::chart(
                &crate::settings::LookValues::default(),
                &crate::widgets::SystemLook::default(),
                2.0,
            ),
            text(2.0),
        );
        let mut tip = Tooltip::new();
        tip.say(&Tip {
            name: "Réglages",
            shortcut: "",
            explains: "",
        });
        let size = (200, 60);
        let mut drawn = canvas(200, 60);
        tip.draw_surface(&mut drawn, (&text, &look), size);
        assert_eq!(drawn.pixel(100, 0), Some(look.border), "its edge");
        assert_eq!(
            drawn.pixel(100, look.edge),
            Some(look.surface),
            "then its ground"
        );
        assert_ne!(drawn.pixel(0, 0), Some(look.surface), "its corners rounded");
        let inked = (0..size.0).any(|x| (0..size.1).any(|y| drawn.pixel(x, y) == Some(look.text)));
        assert!(inked, "its words in the ink of text");
    }
}
