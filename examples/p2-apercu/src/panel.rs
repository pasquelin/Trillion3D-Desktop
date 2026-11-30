//! The panel of commands, in the right column of the window, under the fiche of the entity
//! chosen: a section of state (the figures of the status bar, from the same values) and a section
//! of buttons, each saying what it does and the key that does the same. A button under the mouse
//! is lighter, a button held down is lit, and its action goes when the button of the mouse is
//! released over it, as in any application (`press.rs`). The panel follows the size and the
//! density of the image, and hides by itself in a column too short for it.
//!
//! The layout and the search of the button under a point are pure functions of sizes and
//! positions, which the tests call without a window. The texts are written twice a second in rooms
//! reserved once. The panel is painted into the layer the images are copied from, and painted
//! again only when something in it changes: its texts twice a second, a button under the mouse or
//! held. An image costs it nothing more than the copy it already makes.

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use crate::canvas::{Canvas, Pixel};
use crate::command::{Action, BUTTONS, COMMANDS};
use crate::press::{Clicks, Look};
use crate::status::Figures;
use crate::text::{Style, Text};
use crate::theme::{self, px};

/// The height of the line of a value of the state, in points.
const ROW_POINTS: f64 = 22.0;

/// The space between two buttons, in points.
const BUTTON_GAP_POINTS: f64 = 4.0;

/// The room reserved for a value of the state, in bytes.
const VALUE_BYTES: usize = 64;

/// Fixed (unit): milliseconds in a second.
const MILLIS_PER_SECOND: f64 = 1000.0;

/// The surface of the panel, a value, and a name or a key: the colours of the window.
const BACKGROUND: Pixel = theme::PANEL;
const INK: Pixel = theme::TEXT;
const NAME: Pixel = theme::MUTED;

/// The titles of the two sections.
const STATE_TITLE: &str = "STATE";
const COMMANDS_TITLE: &str = "COMMANDS";

/// The names of the lines of state, top first; [`Panel::update`] writes their values in this
/// order.
const ROWS: [&str; 10] = [
    "Adapter",
    "Generation",
    "Size",
    "Rate",
    "Mean",
    "Worst",
    "Entities",
    "World",
    "Drawing",
    "Panel",
];

/// A rectangle of the image, in pixels: its top left corner and its size.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Rect {
    pub(crate) x: i64,
    pub(crate) y: i64,
    pub(crate) width: i64,
    pub(crate) height: i64,
}

impl Rect {
    /// Its right edge, outside it.
    pub(crate) fn right(&self) -> i64 {
        self.x + self.width
    }

    /// Its bottom edge, outside it.
    pub(crate) fn bottom(&self) -> i64 {
        self.y + self.height
    }

    /// Whether the point `x`, `y` of the image, in pixels, is in it.
    pub(crate) fn contains(&self, x: f64, y: f64) -> bool {
        let (x, y) = (x.floor(), y.floor());
        x >= self.x as f64
            && x < self.right() as f64
            && y >= self.y as f64
            && y < self.bottom() as f64
    }

    /// Whether it lies within `outer`.
    pub(crate) fn within(&self, outer: &Self) -> bool {
        self.x >= outer.x
            && self.y >= outer.y
            && self.right() <= outer.right()
            && self.bottom() <= outer.bottom()
    }

    /// Whether it and `other` share a pixel.
    pub(crate) fn overlaps(&self, other: &Self) -> bool {
        self.x < other.right()
            && other.x < self.right()
            && self.y < other.bottom()
            && other.y < self.bottom()
    }

    /// Its middle, in pixels.
    pub(crate) fn middle(&self) -> (f64, f64) {
        (
            self.x as f64 + self.width as f64 / 2.0,
            self.y as f64 + self.height as f64 / 2.0,
        )
    }
}

/// Where the panel and its parts go in an image, in pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Layout {
    /// The panel, the part of its column given it.
    pub(crate) panel: Rect,
    /// The left of the text, and its width.
    text_left: i64,
    text_width: i64,
    /// The top of the title of the state, of its first line, and the height of a line.
    state_title: i64,
    first_row: i64,
    row_height: i64,
    /// The top of the title of the buttons, and the height of a title.
    buttons_title: i64,
    title_height: i64,
    /// The buttons, in the order of [`COMMANDS`].
    pub(crate) buttons: [Rect; BUTTONS],
    /// The space between the edge of a button and its text, and the rounding of a button.
    padding: i64,
    radius: i64,
}

/// Where the panel goes in the `column` of the image given it, at `scale` pixels to the point,
/// measured by `text`: across the whole column, from its top. `None` when the column is too short
/// or too narrow for its buttons: then it hides rather than spill over.
pub(crate) fn layout(column: Rect, scale: f64, text: &Text) -> Option<Layout> {
    let inset = px(theme::INSET, scale);
    let control = px(theme::CONTROL, scale);
    let text_left = column.x + inset;
    let text_width = column.width - 2 * inset;
    let state_title = column.y;
    let first_row = state_title + control;
    let row_height = px(ROW_POINTS, scale);
    let buttons_title = first_row + ROWS.len() as i64 * row_height + px(theme::GAP, scale);
    let button_step = control + px(BUTTON_GAP_POINTS, scale);
    let first_button = buttons_title + control;
    let buttons = std::array::from_fn(|index| Rect {
        x: text_left,
        y: first_button + index as i64 * button_step,
        width: text_width,
        height: control,
    });
    let padding = px(theme::BUTTON_PADDING, scale);
    // Every button says all it has to say: its longest label, and its key.
    let room = text_width - 2 * padding;
    let texts_fit = COMMANDS[..BUTTONS].iter().all(|button| {
        let label = text.width(Style::Button, button.label).max(
            button
                .label_on
                .map_or(0, |label| text.width(Style::Button, label)),
        );
        label + px(theme::GAP, scale) + text.width(Style::Label, button.key_label) <= room
    });
    let last = buttons[BUTTONS - 1];
    if !texts_fit || last.bottom() + inset > column.bottom() {
        return None;
    }
    Some(Layout {
        panel: column,
        text_left,
        text_width,
        state_title,
        first_row,
        row_height,
        buttons_title,
        title_height: control,
        buttons,
        padding,
        radius: px(theme::RADIUS_MIDDLE, scale),
    })
}

impl Layout {
    /// The button under the point `x`, `y` of the image, in pixels, if one is: its place in
    /// [`COMMANDS`].
    pub(crate) fn button_at(&self, x: f64, y: f64) -> Option<usize> {
        if !self.panel.contains(x, y) {
            return None;
        }
        self.buttons.iter().position(|button| button.contains(x, y))
    }

    /// Checks that nothing spills over nor overlaps: each button inside the panel, no two
    /// buttons sharing a pixel.
    pub(crate) fn check(&self) -> Result<(), &'static str> {
        for (index, button) in self.buttons.iter().enumerate() {
            if !button.within(&self.panel) {
                return Err("a button spills over the panel");
            }
            if self.buttons[index + 1..]
                .iter()
                .any(|other| other.overlaps(button))
            {
                return Err("two buttons overlap");
            }
        }
        Ok(())
    }
}

/// The panel: where it goes, the mouse over it, and its texts.
#[derive(Debug)]
pub(crate) struct Panel {
    /// Where it goes in the image last composed; `None` when hidden or without room.
    layout: Option<Layout>,
    /// The mouse, in pixels of the image, if over the window.
    pointer: Option<(f64, f64)>,
    /// The button under the mouse, and the one held down: places in [`COMMANDS`].
    clicks: Clicks,
    /// The values of the lines of state, in the order of [`ROWS`], in their reserved room.
    values: [String; ROWS.len()],
    /// Where it is painted in the layer, if it is; what its button of the pause says there; and
    /// whether something changed since.
    painted: Option<Layout>,
    painted_paused: bool,
    stale: bool,
    /// The time it took at each image since the last reading, and the images; and over its life.
    draw_time: Duration,
    timed: u32,
    all_draw_time: Duration,
    all_timed: u32,
}

impl Panel {
    /// A panel not placed yet, its values empty until the first figures.
    pub(crate) fn new() -> Self {
        Self {
            layout: None,
            pointer: None,
            clicks: Clicks::default(),
            values: std::array::from_fn(|_| String::with_capacity(VALUE_BYTES)),
            painted: None,
            painted_paused: false,
            stale: true,
            draw_time: Duration::ZERO,
            timed: 0,
            all_draw_time: Duration::ZERO,
            all_timed: 0,
        }
    }

    /// Places the panel in `column`, at `scale` pixels to the point, or hides it (`None`); the
    /// button under the mouse follows.
    pub(crate) fn place(&mut self, column: Option<Rect>, scale: f64, text: &Text) {
        self.layout = column.and_then(|column| layout(column, scale, text));
        self.follow_pointer();
    }

    /// Where it is, if drawn.
    pub(crate) fn drawn_layout(&self) -> Option<&Layout> {
        self.layout.as_ref()
    }

    /// Whether it is drawn.
    pub(crate) fn drawn(&self) -> bool {
        self.layout.is_some()
    }

    /// The mouse moved to `x`, `y` pixels of the image, or left the window.
    pub(crate) fn pointer_moved(&mut self, pointer: Option<(f64, f64)>) {
        self.pointer = pointer;
        self.follow_pointer();
    }

    /// The button under the mouse, from the layout drawn; none drawn, none held. A change of
    /// look is painted at the next image.
    fn follow_pointer(&mut self) {
        let under = match (self.layout, self.pointer) {
            (Some(layout), Some((x, y))) => layout.button_at(x, y),
            _ => None,
        };
        self.stale |= self.clicks.hover(under, self.layout.is_some());
    }

    /// The button of the mouse went down on the panel: the button under it, if any, is held.
    pub(crate) fn press(&mut self) {
        self.clicks.press();
        self.stale = true;
    }

    /// The button of the mouse went up: the action of the button held, if the mouse is still
    /// over it; else nothing.
    pub(crate) fn release(&mut self) -> Option<Action> {
        self.stale |= self.clicks.pressed().is_some();
        self.clicks.release().map(|index| COMMANDS[index].action)
    }

    /// The action of the button under the mouse, if any.
    pub(crate) fn hovered(&self) -> Option<Action> {
        self.clicks.hovered().map(|index| COMMANDS[index].action)
    }

    /// The action of the button held down, if any.
    pub(crate) fn pressed(&self) -> Option<Action> {
        self.clicks.pressed().map(|index| COMMANDS[index].action)
    }

    /// The middle of the button of `action`, in pixels of the image, if the panel is drawn.
    pub(crate) fn middle_of(&self, action: Action) -> Option<(f64, f64)> {
        let layout = self.layout.as_ref()?;
        let index = COMMANDS[..BUTTONS]
            .iter()
            .position(|button| button.action == action)?;
        Some(layout.buttons[index].middle())
    }

    /// How the button of `action` looks in `canvas`, read from its pixels: the color inside its
    /// edge. `None` if the panel is not drawn, or the color is none of a button's.
    pub(crate) fn look_in(&self, canvas: &Canvas, action: Action) -> Option<Look> {
        let layout = self.layout.as_ref()?;
        let index = COMMANDS[..BUTTONS]
            .iter()
            .position(|button| button.action == action)?;
        let button = layout.buttons[index];
        Look::of(canvas.pixel(button.x + layout.padding / 2, button.y + button.height / 2)?)
    }

    /// Writes the values of the state from `figures`, the same the status bar says. In their reserved
    /// room: no allocation while they fit it. Twice a second, never at every image.
    pub(crate) fn update(&mut self, figures: &Figures<'_>) {
        self.stale = true;
        for value in &mut self.values {
            value.clear();
        }
        let [
            adapter,
            generation,
            size,
            rate,
            mean,
            worst,
            entities,
            world,
            drawing,
            panel,
        ] = &mut self.values;
        adapter.push_str(figures.adapter);
        generation.push_str(figures.api);
        let _ = write!(size, "{}×{}", figures.width, figures.height);
        let _ = write!(rate, "{:.1} images/s", figures.per_second);
        let _ = write!(mean, "{:.2} ms", figures.mean_ms);
        let _ = write!(worst, "{:.2} ms", figures.worst_ms);
        let _ = write!(entities, "{}", figures.entities);
        match figures.making {
            Some(making) => {
                let _ = write!(world, "Making {making}");
            }
            None if figures.paused => world.push_str("Paused"),
            None => {
                let _ = write!(world, "{:.2} ms", figures.world_ms);
            }
        }
        let _ = write!(drawing, "{:.2} ms", figures.drawing_ms);
        let _ = write!(panel, "{:.2} ms", figures.panel_ms);
    }

    /// The layer was drawn again: the panel is no longer in it.
    pub(crate) fn layer_redrawn(&mut self) {
        self.painted = None;
    }

    /// Paints the panel into `layer`, the image each image is copied from, if drawn and if
    /// something changed since it was painted; `paused` says what the button of the pause says.
    /// Called at every image, whose time it counts. No allocation.
    pub(crate) fn paint(&mut self, layer: &mut Canvas, text: &Text, paused: bool) {
        let began = Instant::now();
        let target = self.layout;
        let unchanged = !self.stale && self.painted == target && self.painted_paused == paused;
        if let (Some(layout), false) = (target, unchanged) {
            self.draw(layer, text, layout, paused);
        }
        self.painted = target;
        self.painted_paused = paused;
        self.stale = false;
        let spent = began.elapsed();
        self.draw_time += spent;
        self.timed += 1;
        self.all_draw_time += spent;
        self.all_timed += 1;
    }

    /// Draws the panel at `layout` on `canvas`: two sections, their titles in capitals, the
    /// lines of state (a name on the left, its value on the right), the buttons (no edge, the
    /// surface of a control, their key in the muted colour at their end).
    fn draw(&self, canvas: &mut Canvas, text: &Text, layout: Layout, paused: bool) {
        let panel = layout.panel;
        canvas.fill(panel.x, panel.y, panel.width, panel.height, BACKGROUND);
        canvas.fill(
            panel.x,
            panel.y,
            panel.width,
            theme::EDGE_PIXELS,
            theme::BORDER,
        );
        let right = layout.text_left + layout.text_width;
        let title_y = text.centred(Style::Section, layout.state_title, layout.title_height);
        text.draw(
            canvas,
            (layout.text_left, title_y),
            Style::Section,
            NAME,
            STATE_TITLE,
        );
        for (index, (name, value)) in (0..).zip(ROWS.iter().zip(&self.values)) {
            let y = text.centred(
                Style::Label,
                layout.first_row + index * layout.row_height,
                layout.row_height,
            );
            text.draw(canvas, (layout.text_left, y), Style::Label, NAME, name);
            let room = layout.text_width - text.width(Style::Label, name) - layout.padding;
            let value = text.fit(Style::Row, value, room);
            let y = text.centred(
                Style::Row,
                layout.first_row + index * layout.row_height,
                layout.row_height,
            );
            text.draw_right(canvas, (right, y), Style::Row, INK, value);
        }
        let title_y = text.centred(Style::Section, layout.buttons_title, layout.title_height);
        text.draw(
            canvas,
            (layout.text_left, title_y),
            Style::Section,
            NAME,
            COMMANDS_TITLE,
        );
        for (index, (button, rect)) in COMMANDS[..BUTTONS].iter().zip(&layout.buttons).enumerate() {
            let look = self.clicks.look(index);
            canvas.fill_rounded(
                (rect.x, rect.y, rect.width, rect.height),
                layout.radius,
                look.color(),
            );
            let label = match button.label_on {
                Some(label_on) if paused && button.action == Action::TogglePause => label_on,
                _ => button.label,
            };
            let (ink, key_ink) = match look {
                Look::Pressed => (theme::ACCENT_CONTENT, theme::ACCENT_CONTENT),
                _ => (INK, NAME),
            };
            let y = text.centred(Style::Button, rect.y, rect.height);
            text.draw(
                canvas,
                (rect.x + layout.padding, y),
                Style::Button,
                ink,
                label,
            );
            let y = text.centred(Style::Label, rect.y, rect.height);
            text.draw_right(
                canvas,
                (rect.right() - layout.padding, y),
                Style::Label,
                key_ink,
                button.key_label,
            );
        }
    }

    /// The mean time of the panel at an image since the last reading, in milliseconds; the time starts again.
    pub(crate) fn take_time_ms(&mut self) -> f64 {
        let mean = self.draw_time.as_secs_f64() * MILLIS_PER_SECOND / f64::from(self.timed.max(1));
        self.draw_time = Duration::ZERO;
        self.timed = 0;
        mean
    }

    /// The mean time of the panel at an image over its life, in milliseconds.
    pub(crate) fn mean_time_ms(&self) -> f64 {
        self.all_draw_time.as_secs_f64() * MILLIS_PER_SECOND / f64::from(self.all_timed.max(1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text() -> Text {
        let mut text = Text::load(std::path::Path::new("/System/Library/Fonts/SFNS.ttf"));
        text.prepare(2.0);
        text
    }

    /// A column of the right side of an image `height` pixels high, at `scale`.
    fn column(height: i64, scale: f64) -> Rect {
        let width = (300.0 * scale) as i64;
        Rect {
            x: 2000,
            y: 0,
            width,
            height,
        }
    }

    #[test]
    fn nothing_spills_over_nor_overlaps_and_a_short_column_hides_it() {
        for scale in [1.0, 2.0, 3.0] {
            let Some(found) = layout(column((800.0 * scale) as i64, scale), scale, &text()) else {
                panic!("room at {scale}");
            };
            assert_eq!(found.check(), Ok(()), "at {scale}");
            assert_eq!(
                layout(column((150.0 * scale) as i64, scale), scale, &text()),
                None,
                "too short"
            );
        }
        let narrow = Rect {
            width: 200,
            ..column(1600, 2.0)
        };
        assert_eq!(
            layout(narrow, 2.0, &text()),
            None,
            "too narrow for its labels"
        );
    }

    #[test]
    fn the_button_under_a_point_is_found() {
        let Some(found) = layout(column(1600, 2.0), 2.0, &text()) else {
            panic!("room for the panel");
        };
        for (index, button) in found.buttons.iter().enumerate() {
            let (x, y) = button.middle();
            assert_eq!(found.button_at(x, y), Some(index));
            assert_eq!(
                found.button_at(button.x as f64, button.y as f64),
                Some(index)
            );
            let right = button.right() as f64;
            assert_eq!(found.button_at(right - 0.5, y), Some(index));
            assert_eq!(found.button_at(right + 0.5, y), None);
        }
        assert_eq!(found.button_at(10.0, 10.0), None, "off the panel");
    }

    #[test]
    fn a_click_plays_on_release_over_the_same_button() {
        let mut panel = Panel::new();
        panel.place(Some(column(1600, 2.0)), 2.0, &text());
        let (Some(more), Some(fewer)) = (
            panel.middle_of(Action::MoreEntities),
            panel.middle_of(Action::FewerEntities),
        ) else {
            panic!("drawn");
        };
        panel.pointer_moved(Some(more));
        assert_eq!(panel.hovered(), Some(Action::MoreEntities));
        panel.press();
        assert_eq!(panel.pressed(), Some(Action::MoreEntities));
        assert_eq!(panel.release(), Some(Action::MoreEntities));
        panel.press();
        panel.pointer_moved(Some(fewer));
        assert_eq!(panel.release(), None, "released over another");
        // Hidden, the panel takes nothing.
        panel.place(None, 2.0, &text());
        assert!(!panel.drawn());
        assert_eq!(panel.hovered(), None);
    }

    #[test]
    fn the_looks_are_drawn_read_back_and_painted_again_only_on_a_change() {
        let mut panel = Panel::new();
        panel.place(Some(column(1600, 2.0)), 2.0, &text());
        let Some(pause) = panel.middle_of(Action::TogglePause) else {
            panic!("drawn");
        };
        let mut canvas = Canvas::with_capacity(2600 * 1600);
        canvas.resize(2600, 1600);
        panel.paint(&mut canvas, &text(), false);
        assert_eq!(
            panel.look_in(&canvas, Action::TogglePause),
            Some(Look::Resting)
        );
        panel.pointer_moved(Some(pause));
        panel.paint(&mut canvas, &text(), false);
        assert_eq!(
            panel.look_in(&canvas, Action::TogglePause),
            Some(Look::Hovered)
        );
        panel.press();
        panel.paint(&mut canvas, &text(), true);
        assert_eq!(
            panel.look_in(&canvas, Action::TogglePause),
            Some(Look::Pressed)
        );
        let corner = (2002, 2);
        canvas.fill(corner.0, corner.1, 1, 1, INK);
        panel.paint(&mut canvas, &text(), true);
        assert_eq!(
            canvas.pixel(corner.0, corner.1),
            Some(INK),
            "nothing changed"
        );
        panel.layer_redrawn();
        panel.paint(&mut canvas, &text(), true);
        assert_eq!(
            canvas.pixel(corner.0, corner.1),
            Some(BACKGROUND),
            "painted again"
        );
        assert!(panel.take_time_ms() >= 0.0);
    }

    #[test]
    fn the_values_keep_their_room_and_a_long_one_is_cut() {
        let mut panel = Panel::new();
        let rooms = panel.values.each_ref().map(String::capacity);
        let figures = Figures {
            adapter: "A GRAPHICS ADAPTER OF A VERY LONG NAME INDEED",
            making: Some(40000),
            ..Figures::EXAMPLE
        };
        panel.update(&figures);
        assert_eq!(panel.values[2], "2560×1600");
        assert_eq!(panel.values[7], "Making 40000");
        assert_eq!(panel.values.each_ref().map(String::capacity), rooms);
        panel.place(Some(column(800, 1.0)), 1.0, &text());
        let mut canvas = Canvas::with_capacity(2400 * 800);
        canvas.resize(2400, 800);
        panel.paint(&mut canvas, &text(), false);
        for y in 0..800 {
            assert_ne!(
                canvas.pixel(1999, y),
                Some(INK),
                "nothing on the left of the panel"
            );
        }
    }
}
