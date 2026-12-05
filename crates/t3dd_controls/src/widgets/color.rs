//! The field of a color, the one way to show and set a color.
//!
//! In its row: a swatch 32 points wide and the height of a control (its edge, a thin space, the
//! color; its edge in the accent under the pointer), then the value in hexadecimal, monospace,
//! capitals, muted, that a click edits (`#RRGGBB`, `RRGGBB` or `#RGB` read; Enter or a press
//! outside validates, Escape puts it back), then, when the field has a default, the button that
//! puts it back, played only while the color differs from it.
//!
//! A line of the settings shows its swatch alone, 64 points wide, as the web editor's.
//!
//! A click on the swatch opens the picker, the content of a window of the editor of its own, not
//! modal (the host gives it the window, with our head and the name of the property as its title;
//! a click on the swatch again brings it to the front): a square of saturation (across) and
//! brightness (down) in the hue chosen, a band of hues under it, the fields of red, green and
//! blue (0 to 255), and two buttons, the one that keeps the color and the one that puts it back.
//! A drag in the square or the band, or a value typed, changes the color as it goes; all that is
//! done while the picker is open is one step of undo, the color from before to after, when it
//! closes keeping the color (its button, Enter away from a field, the button of its window that
//! closes it, or what it sets going away); Escape or the button that puts back closes it putting
//! back the color it opened with, no step. A press elsewhere in the editor leaves it open. The
//! picture of the square is made again only when the hue or the size changes.

use std::fmt::Write;

use super::number::NumberFace;
use super::pointer::Pointer;
use super::{
    Button, ButtonKind, ButtonState, Cursor, Event, FieldKind, Intent, Key, Look, NumberField,
    NumberSpec, Rect, ResetButton, Small, TextField, paint,
};
use crate::canvas::{Canvas, Pixel, rgb};
use crate::numbers::{HALVES_F32, TWICE, TWICE_F32};
use crate::text::{Style, Text};

/// Fixed (format): the channels of a colour a person reads and types: red, green, blue.
const RGB_CHANNELS: usize = 3;

/// Fixed (format): the parts of a colour by its hue: hue, saturation, brightness.
const HSV_PARTS: usize = 3;

/// Fixed (structure): the buttons of the window of the picker: the one that puts back, the one
/// that keeps.
const PICKER_BUTTONS: usize = 2;

/// Fixed (structure): the gaps the picker stands in, down: above its square, between the square
/// and the band of hues, between the band and the fields, under the fields.
const PICKER_GAPS: i64 = 4;

/// Fixed (structure): the fields of the channels, side by side in thirds of the width.
const CHANNEL_FIELDS: i64 = 3;

/// Fixed (structure): the marker of the band of hues, four edges wide.
const HUE_MARKER_EDGES: i64 = 4;

/// Fixed (format): a digit of a short hexadecimal colour stands for two equal digits: times
/// seventeen (0x11).
const SHORT_DIGIT: u8 = 17;

/// Fixed (format): where each channel of a colour written in hexadecimal starts and how many
/// digits it holds, in the long form `RRGGBB`.
const LONG_HEX: [(usize, usize); RGB_CHANNELS] = [(0, 2), (2, 2), (4, 2)];

/// Fixed (format): the same for the short form `RGB`.
const SHORT_HEX: [(usize, usize); RGB_CHANNELS] = [(0, 1), (1, 1), (2, 1)];

/// Fixed (math): the degrees of a sector of hue, a sixth of a turn.
const SECTOR_DEGREES: f32 = 60.0;

/// Fixed (math): the sectors of a turn of hue.
const SECTORS: f32 = 6.0;

/// Fixed (math): the sector where green is the highest channel starts at.
const GREEN_SECTOR: f32 = 2.0;

/// Fixed (math): the sector where blue is the highest channel starts at.
const BLUE_SECTOR: f32 = 4.0;

/// Fixed (math): the two sectors over which a second channel rises and falls.
const SECTOR_PAIR: f32 = 2.0;

/// Fixed (format): the bytes a value in hexadecimal holds.
const HEX_BYTES: usize = 16;

/// What the field of a color means.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ColorIntent {
    /// Nothing to do.
    None,
    /// The picker opened.
    Opened,
    /// The picker closed keeping its color, the one it opened with: nothing changed.
    Closed,
    /// The picker was given up (its button that puts back, or Escape) on the color it opened
    /// with: nothing to put back.
    Dismissed,
    /// The color changes as the user goes: the caller shows it; the step of undo stays open.
    Changed(Pixel),
    /// The color is final: one step of undo.
    Committed(Pixel),
    /// The edit was undone: the color before it, to put back.
    Cancelled(Pixel),
}

/// The words of the two buttons of the window of a picker: the one that keeps the color, and the
/// one that puts it back.
pub type PickerWords<'a> = (&'a str, &'a str);

/// What is seen of the content of the window of a picker: its color, its hue kept, what is
/// dragged, its two buttons, the face of each field of a channel.
type WindowFace = (
    Pixel,
    [u32; HSV_PARTS],
    Option<Drag>,
    [ButtonState; PICKER_BUTTONS],
    [NumberFace; RGB_CHANNELS],
);

/// What is dragged in the picker.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Drag {
    /// The square of saturation and brightness.
    Square,
    /// The band of hues.
    Hue,
}

/// The parts of the picker.
#[derive(Clone, Copy, Debug)]
struct Picker {
    /// The square.
    square: Rect,
    /// The band of hues.
    hue: Rect,
    /// The fields of red, green and blue.
    channels: [Rect; RGB_CHANNELS],
}

/// The state of the field of a color, kept by the caller: the color lives in it.
#[derive(Clone, Debug)]
pub struct ColorField {
    /// The color.
    color: Pixel,
    /// Its default, if it has one.
    default: Option<Pixel>,
    /// Its hue, saturation and brightness, kept apart so that a grey keeps its hue.
    hsv: [f32; HSV_PARTS],
    /// The pointer over the swatch.
    swatch: Pointer,
    /// The value in hexadecimal, edited.
    hex: TextField,
    /// The button that puts back the default.
    reset: ResetButton,
    /// Whether the picker is open.
    open: bool,
    /// The color when the picker opened: what Escape puts back.
    opened_with: Pixel,
    /// What is dragged in the picker.
    drag: Option<Drag>,
    /// The color before the value in hexadecimal began to be typed, while it is.
    typed_from: Option<Pixel>,
    /// The fields of red, green and blue of the picker.
    channels: [NumberField; RGB_CHANNELS],
    /// The picture of the square, and the hue and the size it was made for.
    square: (Vec<Pixel>, u32, (i64, i64)),
    /// The row of the band of hues, made again only when its width changes.
    hues: Vec<Pixel>,
    /// The two buttons of the window of the picker: the one that puts back, the one that keeps.
    buttons: [ButtonState; PICKER_BUTTONS],
    /// Whether it cannot be played.
    pub disabled: bool,
    /// Whether it is its swatch alone, as wide as its room, with no value in hexadecimal (a line
    /// of the settings).
    pub swatch_only: bool,
}

impl ColorField {
    /// A field of `color`, with `default` if it has one. Off the images: it allocates the storage
    /// of its texts.
    pub fn new(color: Pixel, default: Option<Pixel>) -> Self {
        let hex_text = hex(color);
        let [blue, green, red, _] = color;
        Self {
            color,
            default,
            hsv: to_hsv(color),
            swatch: Pointer::AT_REST,
            hex: TextField::new(FieldKind::Bare, hex_text.as_str(), HEX_BYTES)
                .styled(Style::Readout),
            reset: ResetButton::default(),
            open: false,
            opened_with: color,
            drag: None,
            typed_from: None,
            channels: [red, green, blue].map(|channel| NumberField::new(f64::from(channel))),
            square: (Vec::new(), u32::MAX, (0, 0)),
            hues: Vec::new(),
            buttons: [ButtonState::default(); PICKER_BUTTONS],
            disabled: false,
            swatch_only: false,
        }
    }

    /// The color: a form reads it as the value of its field (a host reads the color an intent
    /// carries).
    pub fn color(&self) -> Pixel {
        self.color
    }

    /// Shows `color` (from the caller: an undo), unless the field is being used.
    pub fn set(&mut self, color: Pixel) {
        if !self.open && !self.hex.is_editing() {
            self.take(color);
        }
    }

    /// Whether the picker is open.
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Whether its value in hexadecimal is being typed.
    pub fn is_typing(&self) -> bool {
        self.hex.is_editing()
    }

    /// Whether a text is being typed in its open picker: its value in hexadecimal, which the
    /// picker follows, or the field of a channel.
    pub fn typed_in_picker(&self) -> bool {
        self.open && (self.hex.is_editing() || self.channels.iter().any(NumberField::is_editing))
    }

    /// Validates the fields of the channels typed in its open picker, as leaving them does
    /// (`docs/specs/editeur.md`, 18.5): the color follows each. The last change, if any.
    pub fn leave_channels(&mut self, look: &Look, text: &Text) -> ColorIntent {
        let mut typed = ColorIntent::None;
        for index in 0..self.channels.len() {
            if self.channels[index].is_editing() {
                let left = self.channel_event(index, Event::FocusLost, Rect::default(), look, text);
                if left != ColorIntent::None {
                    typed = left;
                }
            }
        }
        typed
    }

    /// Gives up what is under way, if anything is, all its parts with it: the value typed in
    /// hexadecimal and the fields of the channels let the keys go, and its picker closes on the
    /// color it opened with, or the value typed gives way to the color of before the typing.
    /// Gives [`ColorIntent::Cancelled`] when a color changed on the way is to be put back,
    /// [`ColorIntent::Dismissed`] for a picker on which nothing changed, nothing else.
    pub fn give_up(&mut self) -> ColorIntent {
        let typed = self.hex.give_up();
        let typed_from = self.typed_from.take();
        for channel in &mut self.channels {
            channel.give_up();
        }
        if self.open {
            let intent = self.cancel();
            // What the parts given up show again is the color closed on.
            self.sync();
            return intent;
        }
        if typed {
            return self.put_back(typed_from);
        }
        ColorIntent::None
    }

    /// Whether its value in hexadecimal can be typed: it can be played and shows more than its
    /// swatch.
    pub fn can_type(&self) -> bool {
        !self.disabled && !self.swatch_only
    }

    /// Begins the typing of its value in hexadecimal, all of it selected (the field reached by
    /// Tab); nothing when it cannot be typed ([`Self::can_type`]).
    pub fn start_typing(&mut self) {
        if self.can_type() {
            self.hex.start_selected();
        }
    }

    /// The color when the picker opened: where its one step of undo starts.
    pub fn before(&self) -> Pixel {
        self.opened_with
    }

    /// What the pointer looks like over `point` of the field at `rect`: the bar of text over the
    /// value in hexadecimal, the hand over the button of the default (not allowed while the color
    /// is its default) and over the rest, its swatch; not allowed over all of it when it cannot be
    /// played.
    pub fn cursor_at(&self, look: &Look, rect: Rect, point: (f32, f32)) -> Cursor {
        if self.disabled {
            return Cursor::hand(true);
        }
        let (_, hex_rect, reset) = self.parts(look, rect);
        if reset.is_some_and(|reset| reset.contains(point)) {
            Cursor::hand(self.default == Some(self.color))
        } else if hex_rect.contains(point) {
            Cursor::Text
        } else {
            Cursor::hand(false)
        }
    }

    /// Takes `color` as the color, its hue kept when it has none.
    fn take(&mut self, color: Pixel) {
        self.color = color;
        self.keep_hue(to_hsv(color));
        self.sync();
    }

    /// Takes `hsv` as the hue, saturation and brightness, the hue kept when the color has none.
    fn keep_hue(&mut self, hsv: [f32; HSV_PARTS]) {
        self.hsv = if hsv[1] == 0.0 || hsv[2] == 0.0 {
            [self.hsv[0], hsv[1], hsv[2]]
        } else {
            hsv
        };
    }

    /// Writes the color into the value in hexadecimal and the fields of the channels.
    fn sync(&mut self) {
        self.hex.set(hex(self.color).as_str());
        self.sync_channels();
    }

    /// Writes the color into the fields of the channels (those not being used).
    fn sync_channels(&mut self) {
        let [blue, green, red, _] = self.color;
        for (field, channel) in self.channels.iter_mut().zip([red, green, blue]) {
            field.set(f64::from(channel));
        }
    }

    /// The parts of the field at `rect`: the swatch, the value in hexadecimal, the reset. The
    /// swatch alone takes the whole of it, its value nowhere.
    fn parts(&self, look: &Look, rect: Rect) -> (Rect, Rect, Option<Rect>) {
        if self.swatch_only {
            return (rect, Rect::new(rect.right(), rect.y, 0, rect.h), None);
        }
        let swatch = Rect::new(rect.x, rect.y, look.swatch.0, rect.h);
        let reset = self
            .default
            .map(|_| rect.square_at_end(look.control_inline));
        let hex_x = swatch.right() + look.gap;
        let hex_end = reset.map_or(rect.right(), |reset| reset.x - look.gap);
        (
            swatch,
            Rect::new(hex_x, rect.y, (hex_end - hex_x).max(0), rect.h),
            reset,
        )
    }

    /// The size of the picker: its width, and its height with its square, its band and its
    /// fields.
    fn picker_size(look: &Look) -> (i64, i64) {
        let (width, square, hues) = look.picker;
        (width, look.gap * PICKER_GAPS + square + hues + look.control)
    }

    /// The size of the content of the window of the picker: the picker, and the row of its two
    /// buttons under it.
    pub fn window_size(look: &Look) -> (i64, i64) {
        let (width, height) = Self::picker_size(look);
        (width, height + look.control + look.gap)
    }

    /// The parts of the content of the window of the picker, `size` large, `words` the words of
    /// its two buttons (the one that keeps, the one that puts back): the picker, and the buttons
    /// that put back and keep, at the end of the row under it.
    fn window_parts(
        (text, look): (&Text, &Look),
        frame: Rect,
        (keep, put_back): PickerWords<'_>,
    ) -> (Picker, [Rect; PICKER_BUTTONS]) {
        let row = look.control + look.gap;
        let picker = Self::picker(
            look,
            Rect::new(frame.x, frame.y, frame.w, (frame.h - row).max(0)),
        );
        let y = frame.bottom() - look.gap - look.control;
        let keep_width = Button::width(text, look, keep);
        let keep_rect = Rect::new(
            frame.right() - look.gap - keep_width,
            y,
            keep_width,
            look.control,
        );
        let back_width = Button::width(text, look, put_back);
        let back_rect = Rect::new(
            keep_rect.x - look.gap - back_width,
            y,
            back_width,
            look.control,
        );
        (picker, [back_rect, keep_rect])
    }

    /// The rectangles of the two buttons of the content of the window of the picker, `size` large,
    /// `words` their words: the one that puts back, the one that keeps. The tests press them so.
    #[cfg(test)]
    pub fn window_buttons(
        (text, look): (&Text, &Look),
        (size, words): ((i64, i64), PickerWords<'_>),
    ) -> [Rect; 2] {
        Self::window_parts((text, look), Rect::new(0, 0, size.0, size.1), words).1
    }

    /// What the pointer looks like over `point` of the content of the window of the picker,
    /// `size` large, `words` the words of its buttons: the hand over the square, the band of hues
    /// and the two buttons; over a value of a channel, what its field says; the arrow elsewhere.
    pub fn cursor_window(
        &self,
        (text, look): (&Text, &Look),
        (size, words): ((i64, i64), PickerWords<'_>),
        point: (f32, f32),
    ) -> Cursor {
        let frame = Rect::new(0, 0, size.0, size.1);
        let (picker, buttons) = Self::window_parts((text, look), frame, words);
        // Over a value, its field says; over the letter before it, the arrow.
        if let Some(index) = (0..picker.channels.len()).find(|index| {
            channel_spec(*index)
                .framed(look, picker.channels[*index])
                .contains(point)
        }) {
            return self.channels[index].cursor();
        }
        let pressed = [picker.square, picker.hue]
            .into_iter()
            .chain(buttons)
            .any(|rect| rect.contains(point));
        if pressed {
            Cursor::hand(false)
        } else {
            Cursor::Default
        }
    }

    /// What is seen of the content of the window of the picker: two equal faces draw the same.
    fn window_face(&self) -> WindowFace {
        let [red, green, blue] = &self.channels;
        (
            self.color,
            self.hsv.map(f32::to_bits),
            self.drag,
            self.buttons,
            [red.face(), green.face(), blue.face()],
        )
    }

    /// Takes `event` as [`Self::event_window`] does, and says whether what the window shows
    /// changed: when it did not (a move that lights nothing, a drag that changes no color), the
    /// window need not be drawn again.
    pub fn event_window_seen(
        &mut self,
        event: Event<'_>,
        (text, look): (&Text, &Look),
        window: ((i64, i64), PickerWords<'_>),
    ) -> (ColorIntent, bool) {
        let before = self.window_face();
        let intent = self.event_window(event, (text, look), window);
        let open = self.open;
        (
            intent,
            intent != ColorIntent::None || !open || self.window_face() != before,
        )
    }

    /// Takes `event`, in the pixels of the content of the window of its picker (`size` large,
    /// `words` the words of its buttons): the square, the band and the fields set the color as
    /// it goes; its button that keeps, or Enter away from a field, closes it keeping the color;
    /// its button that puts back, or Escape, closes it putting back the color it opened with. The
    /// loss of the focus ends a drag and leaves it open.
    pub fn event_window(
        &mut self,
        event: Event<'_>,
        (text, look): (&Text, &Look),
        (size, words): ((i64, i64), PickerWords<'_>),
    ) -> ColorIntent {
        if !self.open {
            return ColorIntent::None;
        }
        let frame = Rect::new(0, 0, size.0, size.1);
        let (picker, [back, keep]) = Self::window_parts((text, look), frame, words);
        if event.is_pointer() || event == Event::FocusLost {
            if self.buttons[0].event(event, back) == Intent::Pressed {
                return self.cancel();
            }
            if self.buttons[1].event(event, keep) == Intent::Pressed {
                return self.close();
            }
        }
        let typing = self.channels.iter().any(NumberField::is_editing);
        if let Event::Key(Key::Enter, _) = event
            && !typing
        {
            return self.close();
        }
        self.picker_event(event, (text, look), picker)
    }

    /// The window of its picker got the focus back: the field of a channel that held the keys
    /// keeps them, all its text selected (`docs/specs/editeur.md`, 18.15).
    pub fn focus_back(&mut self) {
        for channel in &mut self.channels {
            channel.focus_back();
        }
    }

    /// Closes the picker keeping the color: its window was closed by its button, or what it sets
    /// went away. Gives [`ColorIntent::Committed`] if the color changed while it was open,
    /// [`ColorIntent::Closed`] if not, nothing if it was not open.
    pub fn close_window(&mut self) -> ColorIntent {
        if self.open {
            self.close()
        } else {
            ColorIntent::None
        }
    }

    /// Draws the content of the window of its picker at (0, 0) of its canvas, `size` large,
    /// `words` the words of its buttons.
    pub fn draw_window(
        &mut self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        (size, words): ((i64, i64), PickerWords<'_>),
    ) {
        self.draw_window_at(canvas, (text, look), ((0, 0), size, words));
    }

    /// Draws the content of the window of its picker with its top left at `origin` of `canvas`
    /// (a canvas the host lays under the head of the window), `size` large, `words` the words of
    /// its buttons; its events stay in the pixels of the content, from its own top left.
    pub fn draw_window_at(
        &mut self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        (origin, size, words): ((i64, i64), (i64, i64), PickerWords<'_>),
    ) {
        if !self.open {
            return;
        }
        let frame = Rect::new(origin.0, origin.1, size.0, size.1);
        canvas.fill(frame.x, frame.y, frame.w, frame.h, look.panel);
        let (picker, [back, keep]) = Self::window_parts((text, look), frame, words);
        self.draw_parts(canvas, (text, look), picker);
        let (keep_word, back_word) = words;
        Button::draw(
            canvas,
            text,
            look,
            back,
            (back_word, ButtonKind::Neutral),
            &self.buttons[0],
        );
        Button::draw(
            canvas,
            text,
            look,
            keep,
            (keep_word, ButtonKind::Primary),
            &self.buttons[1],
        );
    }

    /// The parts of the picker at `frame`.
    fn picker(look: &Look, frame: Rect) -> Picker {
        let inset = look.gap;
        let (x, y) = (frame.x, frame.y);
        let inner = frame.w - TWICE * inset;
        let (_, square_height, hue_height) = look.picker;
        let square = Rect::new(x + inset, y + inset, inner, square_height);
        let hue = Rect::new(x + inset, square.bottom() + inset, inner, hue_height);
        let third = (inner - TWICE * look.gap) / CHANNEL_FIELDS;
        let channel = |index: i64| {
            Rect::new(
                x + inset + index * (third + look.gap),
                hue.bottom() + inset,
                third,
                look.control,
            )
        };
        Picker {
            square,
            hue,
            channels: std::array::from_fn(|index| channel(index as i64)),
        }
    }

    /// Takes `event` of the window the field at `rect` is in, its picker in a window of its own:
    /// a click on the swatch opens it (or asks it to the front, open), the value in hexadecimal is
    /// edited and the reset plays. A press elsewhere leaves the picker open.
    pub fn event_field(
        &mut self,
        event: Event<'_>,
        rect: Rect,
        look: &Look,
        text: &Text,
    ) -> ColorIntent {
        let (swatch, hex_rect, reset) = self.parts(look, rect);
        if self.disabled {
            return ColorIntent::None;
        }
        if let (Some(reset_rect), Some(default)) = (reset, self.default)
            && event.is_pointer()
            && self.reset.event(event, reset_rect, self.color != default) == Intent::Pressed
        {
            self.take(default);
            return self.settled(default);
        }
        // The swatch sees every press, the one that ends the typing of the value too: its click
        // opens the picker all the same.
        let opens = self.swatch.click(event, swatch);
        match self.hex.event(event, hex_rect, look, text) {
            Intent::Submitted => {
                let typed_from = self.typed_from.take();
                return match parse_hex(self.hex.text()) {
                    Some(color) => {
                        self.take(color);
                        self.settled(color)
                    }
                    // Validated unreadable: the color of before the typing comes back.
                    None => self.put_back(typed_from),
                };
            }
            Intent::Edited => {
                return match parse_hex(self.hex.text()) {
                    Some(color) => {
                        self.typed_from.get_or_insert(self.color);
                        // The text typed stays as typed: the color, its hue and the channels of
                        // an open picker follow it.
                        self.color = color;
                        self.keep_hue(to_hsv(color));
                        self.sync_channels();
                        ColorIntent::Changed(color)
                    }
                    None => ColorIntent::None,
                };
            }
            Intent::Reverted => {
                let typed_from = self.typed_from.take();
                return self.put_back(typed_from);
            }
            _ => {}
        }
        if opens {
            // Open, it stays as it is: the host brings its window to the front.
            if !self.open {
                self.open = true;
                self.opened_with = self.color;
                self.buttons = [ButtonState::default(); PICKER_BUTTONS];
                self.sync();
            }
            return ColorIntent::Opened;
        }
        ColorIntent::None
    }

    /// `color` set by the field, final: one step of undo, unless the picker is open, whose closing
    /// gives the one step of all that was done while it was.
    fn settled(&self, color: Pixel) -> ColorIntent {
        if self.open {
            ColorIntent::Changed(color)
        } else {
            ColorIntent::Committed(color)
        }
    }

    /// Takes `event` for the picker at `picker` while it is open.
    fn picker_event(
        &mut self,
        event: Event<'_>,
        (text, look): (&Text, &Look),
        picker: Picker,
    ) -> ColorIntent {
        // Every field sees the event: the press that ends the typing of one is the press that
        // starts another. The last change carries the color with every channel set. The loss of
        // the focus of the window is not theirs: the field typed in keeps the keys, taken back
        // with all its text selected when the window comes back ([`Self::focus_back`]).
        let mut typed = ColorIntent::None;
        let fields = event != Event::FocusLost;
        for (index, field_rect) in picker.channels.iter().enumerate().filter(|_| fields) {
            let played = self.channel_event(index, event, *field_rect, look, text);
            if played != ColorIntent::None {
                typed = played;
            }
        }
        // A press away from a field typed in ends its typing and still plays where it lands: a
        // drag in the square or the band starts at once.
        let pressed_away = matches!(event, Event::Down(point, _)
            if !picker.channels.iter().any(|field| field.contains(point)));
        if typed != ColorIntent::None && !pressed_away && event != Event::FocusLost {
            return typed;
        }
        let played = self.picker_pointer(event, &picker);
        if played == ColorIntent::None {
            typed
        } else {
            played
        }
    }

    /// Takes `event` of the pointer and the keys for the square and the band of the picker at
    /// `picker`, its fields left aside.
    fn picker_pointer(&mut self, event: Event<'_>, picker: &Picker) -> ColorIntent {
        match event {
            Event::Down(point, _) => {
                if picker.square.contains(point) {
                    self.drag = Some(Drag::Square);
                    return self.dragged(picker, point);
                }
                if picker.hue.contains(point) {
                    self.drag = Some(Drag::Hue);
                    return self.dragged(picker, point);
                }
                ColorIntent::None
            }
            Event::Move(point, _) if self.drag.is_some() => self.dragged(picker, point),
            // The end of a drag is no step of undo: the picker is one gesture, final when it
            // closes.
            Event::Up(..) if self.drag.take().is_some() => ColorIntent::Changed(self.color),
            Event::Key(Key::Escape, _) => self.cancel(),
            Event::FocusLost => {
                self.drag = None;
                ColorIntent::None
            }
            _ => ColorIntent::None,
        }
    }

    /// Gives `event` to the field of the channel `index` at `rect`: the color follows the value it
    /// gives, if it gives one.
    fn channel_event(
        &mut self,
        index: usize,
        event: Event<'_>,
        rect: Rect,
        look: &Look,
        text: &Text,
    ) -> ColorIntent {
        let spec = channel_spec(index);
        match self.channels[index].event(event, rect, &spec, look, text) {
            Intent::Changed(value) | Intent::Cancelled(value) | Intent::Committed(value) => {
                self.channel(index, value)
            }
            _ => ColorIntent::None,
        }
    }

    /// The channel `index` set to `value`: the color changes as it goes.
    fn channel(&mut self, index: usize, value: f64) -> ColorIntent {
        let byte = value.round().clamp(0.0, f64::from(u8::MAX)) as u8;
        let [blue, green, red, _] = self.color;
        let mut channels = [red, green, blue];
        channels[index] = byte;
        let color = rgb(channels[0], channels[1], channels[2]);
        self.take(color);
        ColorIntent::Changed(color)
    }

    /// The color under `point` of what is dragged.
    fn dragged(&mut self, picker: &Picker, point: (f32, f32)) -> ColorIntent {
        let across =
            |rect: Rect| ((point.0 - rect.x as f32) / rect.w.max(1) as f32).clamp(0.0, 1.0);
        let down = |rect: Rect| ((point.1 - rect.y as f32) / rect.h.max(1) as f32).clamp(0.0, 1.0);
        match self.drag {
            Some(Drag::Square) => {
                self.hsv[1] = across(picker.square);
                self.hsv[2] = 1.0 - down(picker.square);
            }
            Some(Drag::Hue) => self.hsv[0] = hue_at(picker.hue, point.0),
            None => return ColorIntent::None,
        }
        self.color = from_hsv(self.hsv);
        self.sync();
        ColorIntent::Changed(self.color)
    }

    /// Puts back `before`, the color of before an edit, if it changed since: gives
    /// [`ColorIntent::Cancelled`]; the value shown is the color's again either way.
    fn put_back(&mut self, before: Option<Pixel>) -> ColorIntent {
        match before {
            Some(before) if before != self.color => {
                self.take(before);
                ColorIntent::Cancelled(before)
            }
            _ => {
                self.sync();
                ColorIntent::None
            }
        }
    }

    /// Closes the picker, keeping the color reached: one step of undo for all that was done in
    /// it (a drag cut short by the loss of the focus too), none when nothing changed.
    fn close(&mut self) -> ColorIntent {
        self.open = false;
        self.drag = None;
        if self.color == self.opened_with {
            return ColorIntent::Closed;
        }
        ColorIntent::Committed(self.color)
    }

    /// Closes the picker, putting back the color it opened with: no step of undo.
    fn cancel(&mut self) -> ColorIntent {
        self.open = false;
        self.drag = None;
        if self.color == self.opened_with {
            return ColorIntent::Dismissed;
        }
        let before = self.opened_with;
        self.take(before);
        ColorIntent::Cancelled(before)
    }

    /// Draws the field at `rect`.
    pub fn draw(&mut self, canvas: &mut Canvas, text: &Text, look: &Look, rect: Rect) {
        let disabled = self.disabled;
        let (swatch, hex_rect, reset) = self.parts(look, rect);
        let edge = (self.swatch.hover() && !disabled).then_some(look.accent);
        paint::field_frame(canvas, look, swatch, disabled, edge);
        let inside = look.edge + look.swatch.1;
        let fill = Rect::new(
            swatch.x + inside,
            swatch.y + inside,
            swatch.w - TWICE * inside,
            swatch.h - TWICE * inside,
        );
        paint::rounded(
            canvas,
            fill,
            fill_radius(look),
            Some(look.faded(self.color, disabled)),
            None,
        );
        self.hex.disabled = disabled;
        self.hex.draw(canvas, text, look, hex_rect, "");
        if let (Some(reset_rect), Some(default)) = (reset, self.default) {
            self.reset
                .draw_kept(canvas, (text, look), reset_rect, self.color != default);
        }
    }

    /// Draws the parts of the picker at `picker`: its square, its band, its markers, its fields.
    fn draw_parts(&mut self, canvas: &mut Canvas, (text, look): (&Text, &Look), picker: Picker) {
        self.draw_square(canvas, picker.square);
        self.draw_hues(canvas, picker.hue);
        // The markers: a ring on the square at the color, a bar on the band at the hue.
        let marker = (
            picker.square.x as f32 + self.hsv[1] * picker.square.w as f32,
            picker.square.y as f32 + (1.0 - self.hsv[2]) * picker.square.h as f32,
        );
        let ring = look.glyph_small as f32 / HALVES_F32;
        paint::disc(canvas, marker, ring, look.accent_content);
        paint::disc(
            canvas,
            marker,
            ring - look.edge as f32 * TWICE_F32,
            self.color,
        );
        let hue_x = hue_column(picker.hue, self.hsv[0]);
        let bar = Rect::new(
            hue_x - look.edge * TWICE,
            picker.hue.y - look.edge,
            look.edge * HUE_MARKER_EDGES,
            picker.hue.h + TWICE * look.edge,
        );
        paint::rounded(canvas, bar, look.edge, Some(look.accent_content), None);
        for (index, field_rect) in picker.channels.iter().enumerate() {
            self.channels[index].draw(canvas, text, look, &channel_spec(index), *field_rect);
        }
    }

    /// Draws the square of saturation and brightness at `rect`, its picture made again only when
    /// the hue or the size changed.
    fn draw_square(&mut self, canvas: &mut Canvas, rect: Rect) {
        let hue = self.hsv[0];
        let (picture, made_hue, made_size) = &mut self.square;
        if *made_hue != hue.to_bits() || *made_size != (rect.w, rect.h) {
            let (width, height) = (rect.w.max(1) as usize, rect.h.max(1) as usize);
            // The pure color of the hue, made once: each pixel is it whitened by its saturation
            // and darkened by its brightness, `v · (1 − s · (1 − pure))`, one product a channel.
            let [blue, green, red, _] = from_hsv([hue, 1.0, 1.0]);
            let most = f32::from(u8::MAX);
            let pure = [red, green, blue].map(|channel| f32::from(channel) / most);
            let byte = |share: f32| (share * most).round().clamp(0.0, most) as u8;
            picture.clear();
            picture.extend((0..width * height).map(|at| {
                let saturation = (at % width) as f32 / (width - 1).max(1) as f32;
                let value = 1.0 - (at / width) as f32 / (height - 1).max(1) as f32;
                let [r, g, b] =
                    pure.map(|channel| byte(value * (1.0 - saturation * (1.0 - channel))));
                rgb(r, g, b)
            }));
            *made_hue = hue.to_bits();
            *made_size = (rect.w, rect.h);
        }
        let width = rect.w.max(1) as usize;
        for (row, pixels) in (0..).zip(picture.chunks_exact(width)) {
            copy_row(canvas, (rect.x, rect.y + row), pixels);
        }
    }

    /// Draws the band of hues at `rect`, the hues across at full saturation and brightness, its
    /// row made again only when the width changed.
    fn draw_hues(&mut self, canvas: &mut Canvas, rect: Rect) {
        let width = rect.w.max(0) as usize;
        if self.hues.len() != width {
            self.hues.clear();
            self.hues.extend(
                (rect.x..rect.x + rect.w).map(|x| from_hsv([hue_at(rect, x as f32), 1.0, 1.0])),
            );
        }
        for row in 0..rect.h {
            copy_row(canvas, (rect.x, rect.y + row), &self.hues);
        }
    }
}

/// The radius of the color inside the swatch: the small radius less the space inside it (4 and 2
/// at one point a pixel, the chart's), never under none.
fn fill_radius(look: &Look) -> i64 {
    (look.radius_small - look.swatch.1).max(0)
}

/// Copies `pixels` into the row of `canvas` from `x`, `y`, only what is inside its clip.
fn copy_row(canvas: &mut Canvas, (x, y): (i64, i64), pixels: &[Pixel]) {
    let width = i64::try_from(pixels.len()).unwrap_or(0);
    if let Some((left, line)) = canvas.span_mut(y, x, width) {
        let first = usize::try_from(left - x).unwrap_or(0);
        if let Some(source) = pixels.get(first..first + line.len()) {
            line.copy_from_slice(source);
        }
    }
}

/// Fixed (format): the letters of the channels.
const CHANNEL_LETTERS: [&str; 3] = ["R", "G", "B"];

/// The number of a channel at `index`: 0 to 255 by one, its letter written.
fn channel_spec(index: usize) -> NumberSpec {
    NumberSpec::new(1.0, 0)
        .within(0.0, f64::from(u8::MAX))
        .letter(CHANNEL_LETTERS[index])
}

/// Fixed (math): a whole turn of hue, in degrees.
const HUE_TURN: f32 = 360.0;

/// The hue at the column `x` of the band of hues at `band`: its first column red, its last a whole
/// turn, the same reading for the drag and the drawing.
fn hue_at(band: Rect, x: f32) -> f32 {
    let last = (band.w - 1).max(1) as f32;
    ((x - band.x as f32) / last).clamp(0.0, 1.0) * HUE_TURN
}

/// The column of the band of hues at `band` that shows `hue`.
fn hue_column(band: Rect, hue: f32) -> i64 {
    band.x + (hue / HUE_TURN * (band.w - 1).max(1) as f32).round() as i64
}

/// `color` written in hexadecimal, `#RRGGBB`, in capitals. No allocation.
pub fn hex(color: Pixel) -> Small {
    let mut written = Small::new();
    let [blue, green, red, _] = color;
    if write!(written, "#{red:02X}{green:02X}{blue:02X}").is_err() {
        // Seven bytes always fit a small text; an empty text otherwise.
        return Small::new();
    }
    written
}

/// The color written in `text`: `#RRGGBB`, `RRGGBB`, `#RGB` or `RGB`, spaces around it left out.
pub fn parse_hex(text: &str) -> Option<Pixel> {
    let written = text.trim();
    // One sign before the digits at most.
    let digits = written.strip_prefix('#').unwrap_or(written);
    // Only digits of base sixteen: a sign the reading of a number would take is refused.
    if !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let value = |(at, width): (usize, usize)| -> Option<u8> {
        let part = digits.get(at..at + width)?;
        let read = u8::from_str_radix(part, 16).ok()?;
        Some(if width == 1 { read * SHORT_DIGIT } else { read })
    };
    let read = |places: [(usize, usize); RGB_CHANNELS]| {
        let [red, green, blue] = places.map(value);
        Some(rgb(red?, green?, blue?))
    };
    let long = LONG_HEX.iter().map(|(_, digits)| digits).sum::<usize>();
    let short = SHORT_HEX.iter().map(|(_, digits)| digits).sum::<usize>();
    match digits.len() {
        length if length == long => read(LONG_HEX),
        length if length == short => read(SHORT_HEX),
        _ => None,
    }
}

/// The hue (0 to 360), saturation and brightness (0 to 1) of `color`.
fn to_hsv(color: Pixel) -> [f32; HSV_PARTS] {
    let [blue, green, red, _] = color.map(|channel| f32::from(channel) / f32::from(u8::MAX));
    let high = red.max(green).max(blue);
    let low = red.min(green).min(blue);
    let span = high - low;
    let hue = if span == 0.0 {
        0.0
    } else if high == red {
        SECTOR_DEGREES * ((green - blue) / span).rem_euclid(SECTORS)
    } else if high == green {
        SECTOR_DEGREES * ((blue - red) / span + GREEN_SECTOR)
    } else {
        SECTOR_DEGREES * ((red - green) / span + BLUE_SECTOR)
    };
    let saturation = if high == 0.0 { 0.0 } else { span / high };
    [hue, saturation, high]
}

#[cfg(test)]
thread_local! {
    /// The colors made from a hue, a saturation and a brightness on this thread.
    static MADE: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The color of hue `hue` (0 to 360), saturation and brightness (0 to 1).
fn from_hsv([hue, saturation, value]: [f32; HSV_PARTS]) -> Pixel {
    #[cfg(test)]
    MADE.with(|made| made.set(made.get() + 1));
    let chroma = value * saturation;
    let sector = hue.rem_euclid(HUE_TURN) / SECTOR_DEGREES;
    let second = chroma * (1.0 - (sector.rem_euclid(SECTOR_PAIR) - 1.0).abs());
    let (red, green, blue) = match sector as u32 {
        0 => (chroma, second, 0.0),
        1 => (second, chroma, 0.0),
        2 => (0.0, chroma, second),
        3 => (0.0, second, chroma),
        4 => (second, 0.0, chroma),
        _ => (chroma, 0.0, second),
    };
    let lift = value - chroma;
    let most = f32::from(u8::MAX);
    let byte = |channel: f32| ((channel + lift) * most).round().clamp(0.0, most) as u8;
    rgb(byte(red), byte(green), byte(blue))
}

#[cfg(test)]
mod tests {
    use super::super::test_kit;
    use super::*;

    #[test]
    fn a_picker_drawn_again_makes_no_color_of_its_square_nor_of_its_band() {
        let (look, text) = (
            Look::chart(
                &crate::settings::LookValues::default(),
                &crate::widgets::SystemLook::default(),
                2.0,
            ),
            test_kit::text(2.0),
        );
        let mut field = ColorField::new(rgb(0x34, 0x6e, 0xf2), None);
        let rect = Rect::new(0, 0, 200, look.control);
        let (swatch, _, _) = field.parts(&look, rect);
        for event in test_kit::click(Rect::middle(swatch)) {
            field.event_field(event, rect, &look, &text);
        }
        assert!(field.is_open());
        let content = (ColorField::window_size(&look), ("Valider", "Annuler"));
        let size = content.0;
        let mut canvas = test_kit::canvas(size.0 as u32, size.1 as u32);
        field.draw_window(&mut canvas, (&text, &look), content);
        let made = MADE.with(std::cell::Cell::get);
        field.draw_window(&mut canvas, (&text, &look), content);
        assert_eq!(MADE.with(std::cell::Cell::get), made);
    }

    #[test]
    fn a_square_made_again_for_another_hue_converts_one_color_not_each_pixel() {
        let mut field = ColorField::new(rgb(0x34, 0x6e, 0xf2), None);
        let rect = Rect::new(0, 0, 200, 140);
        let mut canvas = test_kit::canvas(200, 140);
        field.draw_square(&mut canvas, rect);
        field.hsv[0] = 200.0;
        let made = MADE.with(std::cell::Cell::get);
        field.draw_square(&mut canvas, rect);
        assert_eq!(MADE.with(std::cell::Cell::get) - made, 1);
        // As the conversion gives it, to a step of rounding.
        for (x, y) in [(0, 0), (199, 0), (100, 70), (199, 139), (37, 101)] {
            let saturation = x as f32 / 199.0;
            let value = 1.0 - y as f32 / 139.0;
            let wanted = from_hsv([200.0, saturation, value]);
            let Some(drawn) = canvas.pixel(x, y) else {
                panic!("in the canvas");
            };
            let near = (0..3).all(|at| drawn[at].abs_diff(wanted[at]) <= 1);
            assert!(near, "{x}, {y}: {drawn:?} for {wanted:?}");
        }
    }

    #[test]
    fn a_press_that_ends_a_typing_still_plays_where_it_lands() {
        let (look, text) = (
            Look::chart(
                &crate::settings::LookValues::default(),
                &crate::widgets::SystemLook::default(),
                1.0,
            ),
            test_kit::text(1.0),
        );
        let rect = Rect::new(0, 0, 220, look.control);
        let mut field = ColorField::new(rgb(10, 20, 30), None);
        let (swatch, hex_rect, _) = field.parts(&look, rect);
        let play = |field: &mut ColorField, events: &[Event<'_>]| -> Vec<ColorIntent> {
            events
                .iter()
                .map(|event| field.event_field(*event, rect, &look, &text))
                .filter(|intent| *intent != ColorIntent::None)
                .collect()
        };
        // The value typed, then a click on the swatch: kept, and the picker opens.
        let mut events = test_kit::click(Rect::middle(hex_rect)).to_vec();
        events.push(Event::Key(Key::Letter('a'), test_kit::COMMAND));
        events.push(Event::Text("#ff0000"));
        play(&mut field, &events);
        let intents = play(&mut field, &test_kit::click(Rect::middle(swatch)));
        assert_eq!(
            intents,
            [ColorIntent::Committed(rgb(255, 0, 0)), ColorIntent::Opened]
        );
        // In the picker, a field of a channel typed in, then a press on the square: the drag
        // starts at once.
        let words = ("Valider", "Annuler");
        let size = ColorField::window_size(&look);
        let frame = Rect::new(0, 0, size.0, size.1);
        let (picker, _) = ColorField::window_parts((&text, &look), frame, words);
        let in_picker = |field: &mut ColorField, event| {
            field.event_window(event, (&text, &look), (size, words))
        };
        for event in test_kit::click(Rect::middle(picker.channels[0])) {
            in_picker(&mut field, event);
        }
        in_picker(&mut field, Event::Text("7"));
        let corner = ((picker.square.right() - 1) as f32, picker.square.y as f32);
        let ColorIntent::Changed(pressed) =
            in_picker(&mut field, Event::Down(corner, test_kit::NONE))
        else {
            panic!("the press on the square plays");
        };
        assert_eq!(pressed, field.color());
        assert!(field.drag.is_some(), "the drag started");
    }

    #[test]
    fn a_click_in_a_channel_while_another_is_typed_keeps_the_one_and_types_the_other() {
        let (look, text) = (
            Look::chart(
                &crate::settings::LookValues::default(),
                &crate::widgets::SystemLook::default(),
                1.0,
            ),
            test_kit::text(1.0),
        );
        let rect = Rect::new(0, 0, 220, look.control);
        let mut field = ColorField::new(rgb(10, 20, 30), None);
        let (swatch, _, _) = field.parts(&look, rect);
        for event in test_kit::click(Rect::middle(swatch)) {
            field.event_field(event, rect, &look, &text);
        }
        let words = ("Valider", "Annuler");
        let size = ColorField::window_size(&look);
        let frame = Rect::new(0, 0, size.0, size.1);
        let (picker, _) = ColorField::window_parts((&text, &look), frame, words);
        let mut in_picker = |event| field.event_window(event, (&text, &look), (size, words));
        for event in test_kit::click(Rect::middle(picker.channels[0])) {
            in_picker(event);
        }
        in_picker(Event::Key(Key::Letter('a'), test_kit::COMMAND));
        in_picker(Event::Text("7"));
        // One click in green: red is kept and green is typed, no second click.
        for event in test_kit::click(Rect::middle(picker.channels[1])) {
            in_picker(event);
        }
        assert_eq!(field.color(), rgb(7, 20, 30));
        assert!(!field.channels[0].is_editing(), "red validated");
        assert!(field.channels[1].is_editing(), "green typed at once");
    }

    #[test]
    fn a_channel_typed_keeps_the_keys_over_a_loss_of_the_focus_and_is_typed_over_whole_after() {
        let (look, text) = (
            Look::chart(
                &crate::settings::LookValues::default(),
                &crate::widgets::SystemLook::default(),
                1.0,
            ),
            test_kit::text(1.0),
        );
        let rect = Rect::new(0, 0, 220, look.control);
        let mut field = ColorField::new(rgb(10, 20, 30), None);
        let (swatch, _, _) = field.parts(&look, rect);
        for event in test_kit::click(Rect::middle(swatch)) {
            field.event_field(event, rect, &look, &text);
        }
        let words = ("Valider", "Annuler");
        let size = ColorField::window_size(&look);
        let frame = Rect::new(0, 0, size.0, size.1);
        let (picker, _) = ColorField::window_parts((&text, &look), frame, words);
        let in_picker = |field: &mut ColorField, event| {
            field.event_window(event, (&text, &look), (size, words))
        };
        for event in test_kit::click(Rect::middle(picker.channels[0])) {
            in_picker(&mut field, event);
        }
        in_picker(&mut field, Event::Key(Key::Letter('a'), test_kit::COMMAND));
        in_picker(&mut field, Event::Text("7"));
        // Another application in front, then this window again.
        in_picker(&mut field, Event::FocusLost);
        assert!(field.channels[0].is_editing(), "red still typed");
        field.focus_back();
        in_picker(&mut field, Event::Text("9"));
        assert_eq!(field.color(), rgb(9, 20, 30), "all its text typed over");
    }

    #[test]
    fn the_channels_of_an_open_picker_follow_the_value_typed_in_hexadecimal() {
        let (look, text) = (
            Look::chart(
                &crate::settings::LookValues::default(),
                &crate::widgets::SystemLook::default(),
                1.0,
            ),
            test_kit::text(1.0),
        );
        let rect = Rect::new(0, 0, 220, look.control);
        let mut field = ColorField::new(rgb(10, 20, 30), None);
        let (swatch, hex_rect, _) = field.parts(&look, rect);
        let mut play = |event| field.event_field(event, rect, &look, &text);
        for event in test_kit::click(Rect::middle(swatch)) {
            play(event);
        }
        for event in test_kit::click(Rect::middle(hex_rect)) {
            play(event);
        }
        play(Event::Key(Key::Letter('a'), test_kit::COMMAND));
        assert_eq!(
            play(Event::Text("#ff8000")),
            ColorIntent::Changed(rgb(255, 128, 0))
        );
        assert!(field.is_open());
        let channels = field.channels.each_ref().map(NumberField::value);
        assert_eq!(channels, [255.0, 128.0, 0.0]);
    }

    #[test]
    fn a_value_validated_or_put_back_while_the_picker_is_open_is_one_step_with_it() {
        let (look, text) = (
            Look::chart(
                &crate::settings::LookValues::default(),
                &crate::widgets::SystemLook::default(),
                1.0,
            ),
            test_kit::text(1.0),
        );
        let rect = Rect::new(0, 0, 220, look.control);
        let mut field = ColorField::new(rgb(10, 20, 30), Some(rgb(0, 0, 0)));
        let (swatch, hex_rect, reset) = field.parts(&look, rect);
        let Some(reset) = reset else {
            panic!("a default, a reset");
        };
        let mut steps = Vec::new();
        let mut play = |field: &mut ColorField, event| {
            let intent = field.event_field(event, rect, &look, &text);
            if let ColorIntent::Committed(color) = intent {
                steps.push(color);
            }
        };
        for event in test_kit::click(Rect::middle(swatch)) {
            play(&mut field, event);
        }
        for event in test_kit::click(Rect::middle(hex_rect)) {
            play(&mut field, event);
        }
        play(&mut field, Event::Key(Key::Letter('a'), test_kit::COMMAND));
        play(&mut field, Event::Text("#ff0000"));
        play(&mut field, Event::Key(Key::Enter, test_kit::NONE));
        for event in test_kit::click(Rect::middle(reset)) {
            play(&mut field, event);
        }
        assert!(steps.is_empty(), "no step while open: {steps:?}");
        assert_eq!(field.close_window(), ColorIntent::Committed(rgb(0, 0, 0)));
    }

    /// Given up, an open picker closes on the color it opened with, a value typed gives way to
    /// the color of before: each says the color to put back, or that nothing changed.
    #[test]
    fn a_picker_or_a_value_typed_given_up_puts_back_the_color_of_before() {
        let (look, text) = (
            Look::chart(
                &crate::settings::LookValues::default(),
                &crate::widgets::SystemLook::default(),
                1.0,
            ),
            test_kit::text(1.0),
        );
        let rect = Rect::new(0, 0, 220, look.control);
        let before = rgb(10, 20, 30);
        let mut field = ColorField::new(before, None);
        let (swatch, hex_rect, _) = field.parts(&look, rect);
        let play = |field: &mut ColorField, event| field.event_field(event, rect, &look, &text);
        for event in test_kit::click(Rect::middle(swatch)) {
            play(&mut field, event);
        }
        assert_eq!(field.give_up(), ColorIntent::Dismissed, "nothing changed");
        assert!(!field.is_open());
        for event in test_kit::click(Rect::middle(swatch)) {
            play(&mut field, event);
        }
        for event in test_kit::click(Rect::middle(hex_rect)) {
            play(&mut field, event);
        }
        play(&mut field, Event::Key(Key::Letter('a'), test_kit::COMMAND));
        play(&mut field, Event::Text("#ff0000"));
        assert_eq!(
            field.give_up(),
            ColorIntent::Cancelled(before),
            "the picker"
        );
        assert!(!field.is_open() && field.color() == before);
        assert!(
            !field.is_typing(),
            "its value in hexadecimal given up with it"
        );
        assert_eq!(field.hex.text(), hex(before).as_str());
        field.start_typing();
        play(&mut field, Event::Text("#00ff00"));
        assert!(field.is_typing());
        assert_eq!(field.give_up(), ColorIntent::Cancelled(before), "typed");
        assert!(!field.is_typing() && field.color() == before);
        assert_eq!(field.give_up(), ColorIntent::None, "nothing under way");
    }

    /// Given up, an open picker gives up each field of a channel being typed: none keeps the
    /// keys, each shows the color it closed on.
    #[test]
    fn a_picker_given_up_gives_up_the_channels_typed_in_it() {
        let (look, text) = (
            Look::chart(
                &crate::settings::LookValues::default(),
                &crate::widgets::SystemLook::default(),
                1.0,
            ),
            test_kit::text(1.0),
        );
        let rect = Rect::new(0, 0, 220, look.control);
        let before = rgb(10, 20, 30);
        let mut field = ColorField::new(before, None);
        let (swatch, _, _) = field.parts(&look, rect);
        for event in test_kit::click(Rect::middle(swatch)) {
            field.event_field(event, rect, &look, &text);
        }
        let words = ("Valider", "Annuler");
        let size = ColorField::window_size(&look);
        let frame = Rect::new(0, 0, size.0, size.1);
        let (picker, _) = ColorField::window_parts((&text, &look), frame, words);
        for channel in picker.channels {
            for event in test_kit::click(Rect::middle(channel)) {
                field.event_window(event, (&text, &look), (size, words));
            }
            field.event_window(
                Event::Key(Key::Letter('a'), test_kit::COMMAND),
                (&text, &look),
                (size, words),
            );
            field.event_window(Event::Text("7"), (&text, &look), (size, words));
        }
        assert!(field.channels[2].is_editing(), "blue typed");
        assert_eq!(field.give_up(), ColorIntent::Cancelled(before));
        assert!(field.channels.iter().all(|channel| !channel.is_editing()));
        let channels = field.channels.each_ref().map(NumberField::value);
        assert_eq!(channels, [10.0, 20.0, 30.0]);
    }

    /// A text typed in an open picker is left as leaving its field does, never given up: the
    /// value in hexadecimal of the field and the channel typed are validated, the color follows
    /// them, and the picker closed keeping it gives the one step of all of it.
    #[test]
    fn a_text_typed_in_a_picker_is_left_validated_and_kept_at_its_closing() {
        let (look, text) = (
            Look::chart(
                &crate::settings::LookValues::default(),
                &crate::widgets::SystemLook::default(),
                1.0,
            ),
            test_kit::text(1.0),
        );
        let rect = Rect::new(0, 0, 220, look.control);
        let before = rgb(10, 20, 30);
        let mut field = ColorField::new(before, None);
        let (swatch, hex_rect, _) = field.parts(&look, rect);
        let play = |field: &mut ColorField, event| field.event_field(event, rect, &look, &text);
        for event in test_kit::click(Rect::middle(swatch)) {
            play(&mut field, event);
        }
        assert!(!field.typed_in_picker(), "open, nothing typed");
        for event in test_kit::click(Rect::middle(hex_rect)) {
            play(&mut field, event);
        }
        play(&mut field, Event::Key(Key::Letter('a'), test_kit::COMMAND));
        play(&mut field, Event::Text("#ff0000"));
        assert!(field.typed_in_picker(), "its value in hexadecimal");
        // Left: the value in hexadecimal goes to the picker, which stays open.
        assert_eq!(
            play(&mut field, Event::FocusLost),
            ColorIntent::Changed(rgb(255, 0, 0))
        );
        assert!(field.is_open() && !field.typed_in_picker());
        let words = ("Valider", "Annuler");
        let size = ColorField::window_size(&look);
        let frame = Rect::new(0, 0, size.0, size.1);
        let (picker, _) = ColorField::window_parts((&text, &look), frame, words);
        for event in test_kit::click(Rect::middle(picker.channels[2])) {
            field.event_window(event, (&text, &look), (size, words));
        }
        let select = Event::Key(Key::Letter('a'), test_kit::COMMAND);
        field.event_window(select, (&text, &look), (size, words));
        field.event_window(Event::Text("64"), (&text, &look), (size, words));
        assert!(field.typed_in_picker(), "a channel");
        assert_eq!(
            field.leave_channels(&look, &text),
            ColorIntent::Changed(rgb(255, 0, 64))
        );
        assert!(!field.typed_in_picker());
        assert_eq!(
            field.close_window(),
            ColorIntent::Committed(rgb(255, 0, 64))
        );
        assert_eq!(field.color(), rgb(255, 0, 64));
    }

    #[test]
    fn the_pointer_says_what_each_part_of_the_field_does() {
        let look = Look::chart(
            &crate::settings::LookValues::default(),
            &crate::widgets::SystemLook::default(),
            1.0,
        );
        let rect = Rect::new(0, 0, 220, look.control);
        let mut field = ColorField::new(rgb(10, 20, 30), Some(rgb(10, 20, 30)));
        let (swatch, hex_rect, reset) = field.parts(&look, rect);
        let Some(reset) = reset else {
            panic!("a default, a reset");
        };
        let over = |field: &ColorField, part| field.cursor_at(&look, rect, Rect::middle(part));
        assert_eq!(over(&field, swatch), Cursor::Pointer);
        assert_eq!(over(&field, hex_rect), Cursor::Text, "typed at a click");
        assert_eq!(over(&field, reset), Cursor::NotAllowed, "at its default");
        field.take(rgb(255, 0, 0));
        assert_eq!(over(&field, reset), Cursor::Pointer);
        field.disabled = true;
        assert_eq!(
            over(&field, hex_rect),
            Cursor::NotAllowed,
            "cannot be played"
        );
    }

    #[test]
    fn the_color_of_a_swatch_has_the_inner_radius_of_the_chart() {
        assert_eq!(
            fill_radius(&Look::chart(
                &crate::settings::LookValues::default(),
                &crate::widgets::SystemLook::default(),
                1.0
            )),
            2
        );
        assert_eq!(
            fill_radius(&Look::chart(
                &crate::settings::LookValues::default(),
                &crate::widgets::SystemLook::default(),
                2.0
            )),
            4
        );
    }

    #[test]
    fn the_band_of_hues_is_read_where_it_is_drawn_and_its_marker_stays_on_it() {
        let band = Rect::new(10, 0, 200, 12);
        for x in [10, 11, 100, 208, 209] {
            let hue = hue_at(band, x as f32);
            assert_eq!(hue_column(band, hue), x, "{x}");
        }
        assert_eq!(
            hue_at(band, 209.0),
            HUE_TURN,
            "its last column a whole turn"
        );
        assert_eq!(
            hue_column(band, hue_at(band, 400.0)),
            209,
            "past its end, on its end"
        );
    }

    #[test]
    fn colors_go_to_hue_saturation_brightness_and_back() {
        for color in [
            rgb(0x33, 0x36, 0x3b),
            rgb(255, 0, 0),
            rgb(0x34, 0x6e, 0xf2),
            rgb(0, 0, 0),
            rgb(255, 255, 255),
            rgb(18, 182, 0),
            rgb(128, 128, 128),
            rgb(255, 0, 1),
            rgb(255, 255, 0),
            rgb(0, 255, 255),
            rgb(1, 0, 255),
        ] {
            assert_eq!(from_hsv(to_hsv(color)), color);
        }
    }

    #[test]
    fn a_color_in_hexadecimal_is_read_in_its_forms_and_nothing_else() {
        assert_eq!(parse_hex("#33363b"), Some(rgb(0x33, 0x36, 0x3b)));
        assert_eq!(parse_hex(" fff "), Some(rgb(255, 255, 255)));
        assert_eq!(parse_hex("#12"), None);
        assert_eq!(parse_hex("#zzzzzz"), None);
        assert_eq!(parse_hex("+1+2+3"), None, "no sign");
        assert_eq!(parse_hex("#+12345"), None);
        assert_eq!(parse_hex("##ff0000"), None, "one sign at most");
        assert_eq!(hex(rgb(0x33, 0x36, 0x3b)).as_str(), "#33363B");
    }
}
