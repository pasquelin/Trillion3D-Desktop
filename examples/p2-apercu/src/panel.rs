//! The panel of commands, on the right side of the image: the first piece of interface one
//! handles. A section of state (the figures of the banner, from the same values) and a section of
//! buttons, each saying what it does and the key that does the same. A button under the mouse is
//! lighter, a button held down is lit, and its action goes when the button of the mouse is
//! released over it, as in any application. The panel follows the size and the density of the
//! image, and hides by itself in an image too small for it.
//!
//! The layout and the search of the button under a point are pure functions of sizes and
//! positions, which the tests call without a window. The texts are written twice a second in rooms
//! reserved once. The panel is painted into the layer the images are copied from (the layer of the
//! pattern), and painted again only when something in it changes: its texts twice a second, a
//! button under the mouse or held. An image costs it nothing more than the copy it already makes.

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use crate::banner::Figures;
use crate::canvas::{Canvas, Pixel, rgb};
use crate::font;
use crate::input::Action;

/// The width of the panel, in points.
const PANEL_POINTS: f64 = 300.0;

/// The width the image keeps on the left of the panel at least, in points: in a narrower image,
/// the panel hides by itself.
const MIN_FREE_POINTS: f64 = 300.0;

/// The side of a dot of the font, in points: the size of the banner's.
const DOT_POINTS: f64 = 1.5;

/// The space between the edges of the panel and what it holds, in points.
const PADDING_POINTS: f64 = 10.0;

/// The space under a line of state, in dots.
const ROW_GAP_DOTS: i64 = 3;

/// The space under the title of a section, in dots.
const TITLE_GAP_DOTS: i64 = 4;

/// The space between the two sections, in points.
const SECTION_GAP_POINTS: f64 = 10.0;

/// The height of a button, in points.
const BUTTON_POINTS: f64 = 24.0;

/// The space between two buttons, in points.
const BUTTON_GAP_POINTS: f64 = 5.0;

/// The space between the edge of a button and its text, in points.
const BUTTON_INSET_POINTS: f64 = 6.0;

/// The space between the label of a button and its key, at least, in dots: two signs.
const KEY_GAP_DOTS: i64 = 2 * font::ADVANCE;

/// The thickness of the edge of a button, and of the rule of the panel, in pixels.
const EDGE_PIXELS: i64 = 1;

/// The room reserved for a value of the state, in bytes.
const VALUE_BYTES: usize = 64;

/// Fixed (unit): milliseconds in a second.
const MILLIS_PER_SECOND: f64 = 1000.0;

/// The background of the panel.
const BACKGROUND: Pixel = rgb(16, 17, 22);

/// The rule along the left side of the panel: the color of the banner's.
const RULE: Pixel = rgb(0, 220, 255);

/// The title of a section.
const TITLE: Pixel = rgb(0, 220, 255);

/// The name of a line of state.
const NAME: Pixel = rgb(140, 145, 160);

/// The value of a line of state, and the label of a button.
const INK: Pixel = rgb(235, 235, 235);

/// The key written on a button.
const KEY_INK: Pixel = rgb(120, 205, 230);

/// A button at rest.
const RESTING: Pixel = rgb(38, 40, 50);

/// A button under the mouse.
const HOVERED: Pixel = rgb(64, 68, 88);

/// A button held down under the mouse.
const PRESSED: Pixel = rgb(0, 130, 160);

/// The edge of a button.
const BUTTON_EDGE: Pixel = rgb(90, 95, 115);

/// The title of the section of state.
const STATE_TITLE: &str = "STATE";

/// The title of the section of buttons.
const BUTTONS_TITLE: &str = "COMMANDS";

/// The names of the lines of state, top first; [`Panel::update`] writes their values in this
/// order.
const ROWS: [&str; 10] = [
    "ADAPTER",
    "GENERATION",
    "SIZE",
    "RATE",
    "MEAN",
    "WORST",
    "ENTITIES",
    "WORLD",
    "SQUARES",
    "PANEL",
];

/// A button: the action it plays, what it says, and the key that plays the same action.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Button {
    /// The action, the same a key plays.
    pub(crate) action: Action,
    /// What it says.
    pub(crate) label: &'static str,
    /// What it says while its action holds (the world paused), if something else.
    pub(crate) label_on: Option<&'static str>,
    /// The key that plays the same action.
    pub(crate) key: &'static str,
}

/// The buttons, top first.
pub(crate) const BUTTONS: [Button; 6] = [
    Button {
        action: Action::TogglePause,
        label: "PAUSE THE WORLD",
        label_on: Some("RESUME THE WORLD"),
        key: "P",
    },
    Button {
        action: Action::MoreEntities,
        label: "10× MORE ENTITIES",
        label_on: None,
        key: "+",
    },
    Button {
        action: Action::FewerEntities,
        label: "10× FEWER ENTITIES",
        label_on: None,
        key: "-",
    },
    Button {
        action: Action::NextPattern,
        label: "NEXT PATTERN",
        label_on: None,
        key: "SPACE",
    },
    Button {
        action: Action::TogglePanel,
        label: "HIDE THE PANEL",
        label_on: None,
        key: "H",
    },
    Button {
        action: Action::Quit,
        label: "QUIT",
        label_on: None,
        key: "ESC",
    },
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
    fn right(&self) -> i64 {
        self.x + self.width
    }

    /// Its bottom edge, outside it.
    fn bottom(&self) -> i64 {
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
    fn within(&self, outer: &Self) -> bool {
        self.x >= outer.x
            && self.y >= outer.y
            && self.right() <= outer.right()
            && self.bottom() <= outer.bottom()
    }

    /// Whether it and `other` share a pixel.
    fn overlaps(&self, other: &Self) -> bool {
        self.x < other.right()
            && other.x < self.right()
            && self.y < other.bottom()
            && other.y < self.bottom()
    }

    /// Its middle, in pixels.
    fn middle(&self) -> (f64, f64) {
        (
            self.x as f64 + self.width as f64 / 2.0,
            self.y as f64 + self.height as f64 / 2.0,
        )
    }
}

/// Where the panel and its parts go in an image, in pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Layout {
    /// The panel, from the top of the free band of the image to its bottom.
    pub(crate) panel: Rect,
    /// The side of a dot of the font.
    dot: i64,
    /// The left of the text, and its width.
    text_left: i64,
    text_width: i64,
    /// The top of the title of the state, of its first line, and the height of a line.
    state_title: i64,
    first_row: i64,
    row_height: i64,
    /// The top of the title of the buttons.
    buttons_title: i64,
    /// The buttons, in the order of [`BUTTONS`].
    pub(crate) buttons: [Rect; BUTTONS.len()],
    /// The space between the edge of a button and its text.
    inset: i64,
}

/// Where the panel goes in an image of `width` by `height` pixels at `scale` pixels to the point,
/// between the rows `top` and `bottom` (the band the banner leaves): on the right side, at its
/// width in points. `None` when the image is too small for it: then it hides rather than spill
/// over or cover what it would leave.
pub(crate) fn layout(width: u32, height: u32, scale: f64, top: i64, bottom: i64) -> Option<Layout> {
    let pixels = |points: f64| (points * scale).round().max(1.0) as i64;
    let (width, bottom) = (i64::from(width), bottom.min(i64::from(height)));
    let panel_width = pixels(PANEL_POINTS);
    if width < panel_width + pixels(MIN_FREE_POINTS) {
        return None;
    }
    let dot = pixels(DOT_POINTS);
    let padding = pixels(PADDING_POINTS);
    let text = font::GLYPH_HEIGHT * dot;
    let panel_left = width - panel_width;
    let text_left = panel_left + padding;
    let text_width = panel_width - 2 * padding;
    let state_title = top.max(0) + padding;
    let first_row = state_title + text + TITLE_GAP_DOTS * dot;
    let row_height = text + ROW_GAP_DOTS * dot;
    let buttons_title = first_row + ROWS.len() as i64 * row_height + pixels(SECTION_GAP_POINTS);
    let button_height = pixels(BUTTON_POINTS);
    let button_step = button_height + pixels(BUTTON_GAP_POINTS);
    let first_button = buttons_title + text + TITLE_GAP_DOTS * dot;
    let buttons = std::array::from_fn(|index| Rect {
        x: text_left,
        y: first_button + index as i64 * button_step,
        width: text_width,
        height: button_height,
    });
    let inset = pixels(BUTTON_INSET_POINTS);
    // Every button says all it has to say: its longest label, and its key.
    let room_dots = (text_width - 2 * inset) / dot;
    let texts_fit = BUTTONS.iter().all(|button| {
        let label =
            font::width_in_dots(button.label).max(button.label_on.map_or(0, font::width_in_dots));
        label + KEY_GAP_DOTS + font::width_in_dots(button.key) <= room_dots
    });
    let last = buttons[BUTTONS.len() - 1];
    if !texts_fit || last.bottom() + padding > bottom {
        return None;
    }
    Some(Layout {
        panel: Rect {
            x: panel_left,
            y: top.max(0),
            width: panel_width,
            height: bottom - top.max(0),
        },
        dot,
        text_left,
        text_width,
        state_title,
        first_row,
        row_height,
        buttons_title,
        buttons,
        inset,
    })
}

impl Layout {
    /// The button under the point `x`, `y` of the image, in pixels, if one is: its place in
    /// [`BUTTONS`].
    pub(crate) fn button_at(&self, x: f64, y: f64) -> Option<usize> {
        if !self.panel.contains(x, y) {
            return None;
        }
        self.buttons.iter().position(|button| button.contains(x, y))
    }

    /// Checks that nothing spills over nor overlaps in an image of `width` by `height` pixels: the
    /// panel inside the image, each button inside the panel, no two buttons sharing a pixel, and
    /// the free part on the left of the panel no narrower than its least width.
    pub(crate) fn check(&self, width: u32, height: u32, scale: f64) -> Result<(), &'static str> {
        let image = Rect {
            x: 0,
            y: 0,
            width: i64::from(width),
            height: i64::from(height),
        };
        if !self.panel.within(&image) {
            return Err("the panel spills over the image");
        }
        if self.panel.x < (MIN_FREE_POINTS * scale).round() as i64 {
            return Err("the panel leaves too little of the image");
        }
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

/// How a button looks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Look {
    /// At rest.
    Resting,
    /// Under the mouse.
    Hovered,
    /// Held down under the mouse.
    Pressed,
}

impl Look {
    /// Its color.
    fn color(self) -> Pixel {
        match self {
            Self::Resting => RESTING,
            Self::Hovered => HOVERED,
            Self::Pressed => PRESSED,
        }
    }
}

/// The panel: whether it is asked, where it goes, the mouse over it, and its texts.
#[derive(Debug)]
pub(crate) struct Panel {
    /// Whether it is asked (a key, or its button, hides it).
    shown: bool,
    /// Where it goes in the image last composed; `None` when the image is too small.
    layout: Option<Layout>,
    /// The mouse, in pixels of the image, if over the window.
    pointer: Option<(f64, f64)>,
    /// The button under the mouse, and the one held down: places in [`BUTTONS`].
    hovered: Option<usize>,
    pressed: Option<usize>,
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
    /// A panel shown, its values empty until the first figures.
    pub(crate) fn new() -> Self {
        Self {
            shown: true,
            layout: None,
            pointer: None,
            hovered: None,
            pressed: None,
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

    /// Places the panel in an image of `width` by `height` pixels at `scale` pixels to the point,
    /// between the rows `top` and `bottom`; the button under the mouse follows.
    pub(crate) fn place(&mut self, width: u32, height: u32, scale: f64, top: i64, bottom: i64) {
        self.layout = layout(width, height, scale, top, bottom);
        self.follow_pointer();
    }

    /// Where it is, if drawn: asked, and room for it.
    pub(crate) fn drawn_layout(&self) -> Option<&Layout> {
        self.layout.as_ref().filter(|_| self.shown)
    }

    /// Whether it is drawn.
    pub(crate) fn drawn(&self) -> bool {
        self.drawn_layout().is_some()
    }

    /// The width of the image on the left of the panel, for an image `width` pixels wide: the
    /// whole of it when the panel is not drawn.
    pub(crate) fn free_width(&self, width: u32) -> i64 {
        self.drawn_layout()
            .map_or(i64::from(width), |layout| layout.panel.x)
    }

    /// Whether the point `x`, `y` of the image is on the panel drawn.
    pub(crate) fn covers(&self, (x, y): (f64, f64)) -> bool {
        self.drawn_layout()
            .is_some_and(|layout| layout.panel.contains(x, y))
    }

    /// Shows it, or hides it. Hidden, no button is under the mouse nor held.
    pub(crate) fn toggle_shown(&mut self) {
        self.shown = !self.shown;
        self.follow_pointer();
    }

    /// The mouse moved to `x`, `y` pixels of the image, or left the window.
    pub(crate) fn pointer_moved(&mut self, pointer: Option<(f64, f64)>) {
        self.pointer = pointer;
        self.follow_pointer();
    }

    /// The button under the mouse, from the layout drawn; none drawn, none held. A change of
    /// look is painted at the next image.
    fn follow_pointer(&mut self) {
        let before = (self.hovered, self.pressed);
        let layout = self.drawn_layout().copied();
        self.hovered = match (layout, self.pointer) {
            (Some(layout), Some((x, y))) => layout.button_at(x, y),
            _ => None,
        };
        if layout.is_none() {
            self.pressed = None;
        }
        self.stale |= before != (self.hovered, self.pressed);
    }

    /// The button of the mouse went down: true when on the panel, which takes the click (no mark
    /// on what lies under it); the button under the mouse, if any, is held.
    pub(crate) fn press(&mut self) -> bool {
        let on_panel = self.pointer.is_some_and(|pointer| self.covers(pointer));
        if on_panel {
            self.pressed = self.hovered;
            self.stale = true;
        }
        on_panel
    }

    /// The button of the mouse went up: the action of the button held, if the mouse is still
    /// over it; else nothing.
    pub(crate) fn release(&mut self) -> Option<Action> {
        let pressed = self.pressed.take()?;
        self.stale = true;
        (self.hovered == Some(pressed)).then_some(BUTTONS[pressed].action)
    }

    /// The action of the button under the mouse, if any.
    pub(crate) fn hovered(&self) -> Option<Action> {
        self.hovered.map(|index| BUTTONS[index].action)
    }

    /// The action of the button held down, if any.
    pub(crate) fn pressed(&self) -> Option<Action> {
        self.pressed.map(|index| BUTTONS[index].action)
    }

    /// The middle of the button of `action`, in pixels of the image, if the panel is drawn.
    pub(crate) fn middle_of(&self, action: Action) -> Option<(f64, f64)> {
        let layout = self.drawn_layout()?;
        let index = BUTTONS.iter().position(|button| button.action == action)?;
        Some(layout.buttons[index].middle())
    }

    /// How the button of `action` looks in `canvas`, read from its pixels: the color inside its
    /// edge. `None` if the panel is not drawn, or the color is none of a button's.
    pub(crate) fn look_in(&self, canvas: &Canvas, action: Action) -> Option<Look> {
        let layout = self.drawn_layout()?;
        let index = BUTTONS.iter().position(|button| button.action == action)?;
        let button = layout.buttons[index];
        let inside = EDGE_PIXELS + 1;
        let pixel = canvas.pixel(button.x + inside, button.y + inside)?;
        [Look::Resting, Look::Hovered, Look::Pressed]
            .into_iter()
            .find(|look| look.color() == pixel)
    }

    /// How the button at `index` looks now.
    fn look(&self, index: usize) -> Look {
        match (self.hovered == Some(index), self.pressed == Some(index)) {
            (true, true) => Look::Pressed,
            (true, false) => Look::Hovered,
            (false, _) => Look::Resting,
        }
    }

    /// Writes the values of the state from `figures`, the same the banner says. In their reserved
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
            squares,
            panel,
        ] = &mut self.values;
        adapter.push_str(figures.adapter);
        generation.push_str(figures.api);
        let _ = write!(size, "{}×{}", figures.width, figures.height);
        let _ = write!(rate, "{:.1} IMG/S", figures.per_second);
        let _ = write!(mean, "{:.2} MS", figures.mean_ms);
        let _ = write!(worst, "{:.2} MS", figures.worst_ms);
        let _ = write!(entities, "{}", figures.entities);
        match figures.making {
            Some(making) => {
                let _ = write!(world, "MAKING {making}");
            }
            None if figures.paused => world.push_str("PAUSED"),
            None => {
                let _ = write!(world, "{:.2} MS", figures.world_ms);
            }
        }
        let _ = write!(squares, "{:.2} MS", figures.squares_ms);
        let _ = write!(panel, "{:.2} MS", figures.panel_ms);
    }

    /// Whether the layer holds the panel where it no longer is (moved, or hidden): the layer
    /// must be drawn again under it, then [`Panel::layer_redrawn`] said.
    pub(crate) fn layer_outdated(&self) -> bool {
        self.painted.is_some() && self.painted.as_ref() != self.drawn_layout()
    }

    /// The layer was drawn again: the panel is no longer in it.
    pub(crate) fn layer_redrawn(&mut self) {
        self.painted = None;
    }

    /// Paints the panel into `layer`, the image each image is copied from, if drawn and if
    /// something changed since it was painted; `paused` says what the button of the pause says.
    /// Called at every image, whose time it counts. No allocation.
    pub(crate) fn paint(&mut self, layer: &mut Canvas, paused: bool) {
        let began = Instant::now();
        let target = self.drawn_layout().copied();
        let unchanged = !self.stale && self.painted == target && self.painted_paused == paused;
        if let (Some(layout), false) = (target, unchanged) {
            self.draw(layer, layout, paused);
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

    /// Draws the panel at `layout` on `canvas`.
    fn draw(&self, canvas: &mut Canvas, layout: Layout, paused: bool) {
        let dot = layout.dot;
        let panel = layout.panel;
        canvas.fill(panel.x, panel.y, panel.width, panel.height, BACKGROUND);
        canvas.fill(panel.x, panel.y, EDGE_PIXELS, panel.height, RULE);
        let text_dots = layout.text_width / dot;

        font::draw(
            canvas,
            layout.text_left,
            layout.state_title,
            dot,
            TITLE,
            STATE_TITLE,
        );
        for (index, (name, value)) in (0..).zip(ROWS.iter().zip(&self.values)) {
            let y = layout.first_row + index * layout.row_height;
            font::draw(canvas, layout.text_left, y, dot, NAME, name);
            let room = text_dots - font::width_in_dots(name) - font::ADVANCE;
            let value = font::prefix_within(value, room);
            let x = layout.text_left + layout.text_width - font::width_in_dots(value) * dot;
            font::draw(canvas, x, y, dot, INK, value);
        }

        font::draw(
            canvas,
            layout.text_left,
            layout.buttons_title,
            dot,
            TITLE,
            BUTTONS_TITLE,
        );
        let text_top = (layout.buttons[0].height - font::GLYPH_HEIGHT * dot) / 2;
        for (index, (button, rect)) in BUTTONS.iter().zip(&layout.buttons).enumerate() {
            let look = self.look(index);
            canvas.fill(rect.x, rect.y, rect.width, rect.height, look.color());
            canvas.frame(
                rect.x,
                rect.y,
                rect.width,
                rect.height,
                EDGE_PIXELS,
                BUTTON_EDGE,
            );
            let label = match button.label_on {
                Some(label_on) if paused && button.action == Action::TogglePause => label_on,
                _ => button.label,
            };
            let y = rect.y + text_top;
            font::draw(canvas, rect.x + layout.inset, y, dot, INK, label);
            let key_x = rect.right() - layout.inset - font::width_in_dots(button.key) * dot;
            font::draw(canvas, key_x, y, dot, KEY_INK, button.key);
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

    /// The sizes the self-test tries, in points, and the size at the opening.
    const SIZES_POINTS: [(f64, f64); 5] = [
        (640.0, 400.0),
        (1440.0, 900.0),
        (777.0, 555.0),
        (160.0, 100.0),
        (1280.0, 800.0),
    ];

    /// The top of the free band under the banner, at `scale`.
    fn top(scale: f64) -> i64 {
        crate::banner::height_px(scale) + 1
    }

    fn layout_of(points: (f64, f64), scale: f64) -> (u32, u32, Option<Layout>) {
        let width = (points.0 * scale).round() as u32;
        let height = (points.1 * scale).round() as u32;
        let found = layout(width, height, scale, top(scale), i64::from(height));
        (width, height, found)
    }

    #[test]
    fn nothing_spills_over_nor_overlaps_at_any_size_tried() {
        for scale in [1.0, 2.0, 3.0] {
            for points in SIZES_POINTS {
                let (width, height, found) = layout_of(points, scale);
                if let Some(found) = found {
                    assert_eq!(
                        found.check(width, height, scale),
                        Ok(()),
                        "{points:?} at {scale}"
                    );
                    assert!(
                        found.panel.y > crate::banner::height_px(scale),
                        "under the banner"
                    );
                }
            }
            let (_, _, opening) = layout_of((1280.0, 800.0), scale);
            assert!(opening.is_some(), "shown at the opening size, at {scale}");
            let (_, _, tiny) = layout_of((160.0, 100.0), scale);
            assert_eq!(tiny, None, "hidden in a tiny window");
        }
    }

    #[test]
    fn the_panel_hides_in_an_image_too_short_or_too_narrow() {
        let scale = 2.0;
        assert!(layout(2560, 1600, scale, top(scale), 1600).is_some());
        assert_eq!(layout(2560, 300, scale, top(scale), 300), None, "too short");
        assert_eq!(
            layout(900, 1600, scale, top(scale), 1600),
            None,
            "too narrow"
        );
    }

    #[test]
    fn the_button_under_a_point_is_found() {
        let scale = 2.0;
        let Some(found) = layout(2560, 1600, scale, top(scale), 1600) else {
            panic!("room for the panel");
        };
        for (index, button) in found.buttons.iter().enumerate() {
            let (x, y) = button.middle();
            assert_eq!(found.button_at(x, y), Some(index));
            // Its corners are in it; the pixel past its right edge is not.
            assert_eq!(
                found.button_at(button.x as f64, button.y as f64),
                Some(index)
            );
            let right = button.right() as f64;
            assert_eq!(found.button_at(right - 0.5, y), Some(index));
            assert_eq!(found.button_at(right + 0.5, y), None);
        }
        let first = found.buttons[0];
        assert_eq!(
            found.button_at(first.middle().0, first.y as f64 - 1.0),
            None,
            "above"
        );
        assert_eq!(found.button_at(10.0, 10.0), None, "off the panel");
    }

    #[test]
    fn a_click_plays_on_release_over_the_same_button() {
        let scale = 2.0;
        let mut panel = Panel::new();
        panel.place(2560, 1600, scale, top(scale), 1600);
        let Some(more) = panel.middle_of(Action::MoreEntities) else {
            panic!("drawn");
        };
        let Some(fewer) = panel.middle_of(Action::FewerEntities) else {
            panic!("drawn");
        };

        panel.pointer_moved(Some(more));
        assert_eq!(panel.hovered(), Some(Action::MoreEntities));
        assert!(panel.press(), "the panel takes the click");
        assert_eq!(panel.pressed(), Some(Action::MoreEntities));
        assert_eq!(panel.release(), Some(Action::MoreEntities));
        assert_eq!(panel.pressed(), None);

        // Released over another button, or off the panel: nothing.
        panel.pointer_moved(Some(more));
        assert!(panel.press());
        panel.pointer_moved(Some(fewer));
        assert_eq!(panel.release(), None);
        panel.pointer_moved(Some(more));
        assert!(panel.press());
        panel.pointer_moved(Some((10.0, 10.0)));
        assert_eq!(panel.hovered(), None);
        assert_eq!(panel.release(), None);

        // Off the panel, the click is not the panel's.
        assert!(!panel.press());
        assert_eq!(panel.release(), None);

        // Hidden, the panel takes nothing.
        panel.pointer_moved(Some(more));
        panel.toggle_shown();
        assert!(!panel.drawn());
        assert_eq!(panel.hovered(), None);
        assert!(!panel.press());
        assert_eq!(panel.free_width(2560), 2560);
        panel.toggle_shown();
        assert!(panel.free_width(2560) < 2560);
    }

    #[test]
    fn the_looks_are_drawn_and_read_back() {
        let scale = 2.0;
        let mut panel = Panel::new();
        panel.place(2560, 1600, scale, top(scale), 1600);
        let Some(pause) = panel.middle_of(Action::TogglePause) else {
            panic!("drawn");
        };
        let mut canvas = Canvas::with_capacity(2560 * 1600);
        canvas.resize(2560, 1600);
        panel.paint(&mut canvas, false);
        assert_eq!(
            panel.look_in(&canvas, Action::TogglePause),
            Some(Look::Resting)
        );
        panel.pointer_moved(Some(pause));
        panel.paint(&mut canvas, false);
        assert_eq!(
            panel.look_in(&canvas, Action::TogglePause),
            Some(Look::Hovered)
        );
        assert_eq!(panel.look_in(&canvas, Action::Quit), Some(Look::Resting));
        panel.press();
        panel.paint(&mut canvas, true);
        assert_eq!(
            panel.look_in(&canvas, Action::TogglePause),
            Some(Look::Pressed)
        );
        assert!(panel.take_time_ms() >= 0.0);
    }

    #[test]
    fn the_panel_is_painted_again_only_when_something_changed() {
        let scale = 2.0;
        let mut panel = Panel::new();
        panel.place(2560, 1600, scale, top(scale), 1600);
        let mut layer = Canvas::with_capacity(2560 * 1600);
        layer.resize(2560, 1600);
        panel.paint(&mut layer, false);
        let Some(&layout) = panel.drawn_layout() else {
            panic!("drawn");
        };
        let corner = (layout.panel.x + 2, layout.panel.y + 2);
        assert_eq!(layer.pixel(corner.0, corner.1), Some(BACKGROUND));
        // Nothing changed: the layer is left as it is.
        layer.fill(corner.0, corner.1, 1, 1, INK);
        panel.paint(&mut layer, false);
        assert_eq!(layer.pixel(corner.0, corner.1), Some(INK));
        // The pause changes what a button says: painted again.
        panel.paint(&mut layer, true);
        assert_eq!(layer.pixel(corner.0, corner.1), Some(BACKGROUND));
        assert!(!panel.layer_outdated());
        // Hidden, the layer holds it where it no longer is.
        panel.toggle_shown();
        assert!(panel.layer_outdated());
        panel.layer_redrawn();
        panel.paint(&mut layer, true);
        assert!(!panel.layer_outdated());
    }

    #[test]
    fn the_values_keep_their_room_and_a_long_one_is_cut() {
        let mut panel = Panel::new();
        let rooms = panel.values.each_ref().map(String::capacity);
        let figures = Figures {
            adapter: "A GRAPHICS ADAPTER OF A VERY LONG NAME INDEED",
            api: "Metal 3",
            width: 2560,
            height: 1600,
            per_second: 119.94,
            mean_ms: 8.337,
            worst_ms: 12.5,
            entities: 4000,
            making: Some(40000),
            world_ms: 0.126,
            squares_ms: 1.5,
            panel_ms: 0.05,
            paused: false,
        };
        panel.update(&figures);
        assert_eq!(panel.values[2], "2560×1600");
        assert_eq!(panel.values[7], "MAKING 40000");
        assert_eq!(panel.values.each_ref().map(String::capacity), rooms);
        let scale = 1.0;
        panel.place(1280, 800, scale, top(scale), 800);
        let mut canvas = Canvas::with_capacity(1280 * 800);
        canvas.resize(1280, 800);
        panel.paint(&mut canvas, false);
        // Nothing of the long name is drawn on the left of the panel.
        let Some(layout) = panel.drawn_layout() else {
            panic!("drawn");
        };
        let layout = *layout;
        for y in 0..800 {
            assert_ne!(canvas.pixel(layout.panel.x - 1, y), Some(INK));
        }
    }
}
