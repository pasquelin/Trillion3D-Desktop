//! The picker of a colour in a window of the editor of its own (`docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md` §18.7): a
//! window of the system framed as every other (`WindowFrame`), titled with the name of the property
//! it sets, that only closes. It is not modal: it stays open while the editor is used, over the
//! windows of the editor while the application is the active one. Its content is the component's
//! ([`ColorField::draw_window`]), drawn under the head. One picker is open at a time: the host
//! closes the one open, keeping its colour, before it opens another.
//!
//! It draws only when what it shows changed; at rest it asks nothing.

use t3dd_ecs::EntityHandle;
use t3dd_metal_bridge::MainThreadMarker;

use crate::desk::{LoopTurn, SystemWindow};
use crate::panels::write_colour;
use crate::panes::{Pane, PaneKind, Place};
use crate::presenter::Gpu;
use crate::ui::Rect;
use crate::window_said::WindowSaid;
use t3dd_controls::canvas::{Canvas, pixel_count};
use t3dd_controls::text::Text;
use t3dd_controls::widgets::{
    ColorField, Cursor, Event, FootRole, FrameSpec, Look, PICKER_BUTTONS, PickerWords, StopId,
    StopRole, WindowButton, WindowFrame, WindowPlaces, WindowStop,
};

/// The colour itself among the parts a command reads and gives: written as its red, its green and
/// its blue, two digits each.
pub(crate) const COLOUR_STOP: WindowStop = WindowStop {
    id: StopId::new(0, 0),
    role: StopRole::Field,
    rect: Rect::new(0, 0, 0, 0),
    enabled: true,
    scrolls: false,
};

/// Whose field of a colour a picker sets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PickerOwner {
    /// A field of the panel of properties of the main window, by its place in the controls, and the
    /// entity it colours, if one.
    Properties(u8, Option<EntityHandle>),
    /// The field of a line of the window of settings, by the rank of the line.
    Settings(usize),
}

/// Whose picker is open, as the self-test sees it: the field of the properties by its place, or a
/// line of the settings.
#[cfg(feature = "self-test")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PickerSeen {
    Properties(u8),
    Settings,
}

#[cfg(feature = "self-test")]
impl PickerOwner {
    /// Whose it is, as the self-test sees it.
    pub(crate) fn seen(self) -> PickerSeen {
        match self {
            Self::Properties(place, _) => PickerSeen::Properties(place),
            Self::Settings(_) => PickerSeen::Settings,
        }
    }
}

/// The window of the picker open.
#[derive(Debug)]
pub(crate) struct PickerWindow {
    pub(crate) pane: Pane,
    pub(crate) owner: PickerOwner,
    /// Its title: the name of the property it sets.
    title: String,
    /// Its frame: a head that only closes, over a content that fills the rest.
    frame: WindowFrame,
    /// Its content, drawn by the component from its top left, then laid under the head.
    content: Canvas,
}

impl PickerWindow {
    /// Opens the window of the picker of `owner`, titled `title`, beside `anchor` (the field, in
    /// the pixels of the window `opener` it lies in), within the screen of that window. Off the
    /// images: it makes a window and its surface.
    pub(crate) fn open(
        (event_loop, gpu): (&LoopTurn<'_>, &mut Gpu),
        (opener, main): (&SystemWindow, MainThreadMarker),
        (owner, title): (PickerOwner, &str),
        (anchor, (text, look)): (Rect, (&Text, &Look)),
    ) -> Result<Self, String> {
        let origin = opener.inner_position().unwrap_or_default();
        event_loop.read_screens();
        let work = crate::surfaces::work_area(opener, origin);
        let frame = WindowFrame::DIALOG;
        let content = content_size((text, look), &frame, (title, work.w));
        let size = (content.0, content.1 + frame.head_height(look));
        let at = beside(anchor, size, look.menu_gap, work);
        let scale = opener.scale_factor();
        let kind = PaneKind::Window {
            title: "",
            least: None,
            under: look.system_buttons,
            over: true,
        };
        let pane = Pane::open(
            (event_loop, gpu),
            kind,
            Place::At(opener, at),
            (size.0 as f64 / scale, size.1 as f64 / scale),
            main,
        )?;
        pane.window.set_title(title);
        let width = u32::try_from(content.0).unwrap_or(0);
        let height = u32::try_from(content.1).unwrap_or(0);
        Ok(Self {
            pane,
            owner,
            title: title.to_owned(),
            frame,
            content: Canvas::with_capacity(pixel_count(width, height)),
        })
    }

    /// What its frame holds: its title alone.
    fn spec(title: &str) -> FrameSpec<'_> {
        FrameSpec {
            title,
            ..FrameSpec::default()
        }
    }

    /// Where its head and its content lie, in the pixels of its window.
    pub(crate) fn places(&self, setup: (&Text, &Look)) -> WindowPlaces {
        let spec = Self::spec(&self.title);
        self.frame.places(setup, self.pane.bounds(), &spec)
    }

    /// Takes `event` of its window, in its pixels: whether it asks to close (a button of its head,
    /// where the system draws none); else the event in the pixels of its content, for the field,
    /// which says whether its content changed ([`Self::content_changed`]). Drawn again only when
    /// its head or its content changed.
    pub(crate) fn event<'a>(
        &mut self,
        event: Event<'a>,
        (text, look): (&Text, &Look),
    ) -> Option<Event<'a>> {
        let places = self.places((text, look));
        let before = self.frame;
        let asked = self.frame.event_head(event, look, &places);
        self.pane.stale |= self.frame != before;
        if asked == Some(WindowButton::Close) {
            return None;
        }
        Some(under_head(event, places.head.h as f32))
    }

    /// What its content shows changed: it is drawn again.
    pub(crate) fn content_changed(&mut self, changed: bool) {
        self.pane.stale |= changed;
    }

    /// What the pointer looks like over `point` of its head, in its pixels: the hand over a
    /// button it draws, the arrow elsewhere.
    pub(crate) fn head_cursor(&self, setup: (&Text, &Look), point: (f32, f32)) -> Cursor {
        let places = self.places(setup);
        self.frame
            .cursor_at(setup.1, &places, point)
            .unwrap_or(Cursor::Default)
    }

    /// Draws it, its content by `field` with the words of its two buttons, and presents it.
    pub(crate) fn draw(
        &mut self,
        gpu: &mut Gpu,
        (text, look): (&Text, &Look),
        (field, words): (&mut ColorField, PickerWords<'_>),
        main: MainThreadMarker,
    ) -> Result<(), String> {
        self.pane.begin(gpu, main)?;
        let places = self.places((text, look));
        let under = places.content;
        self.content.resize(
            u32::try_from(under.w).unwrap_or(0),
            u32::try_from(under.h).unwrap_or(0),
        );
        field.draw_window(&mut self.content, (text, look), ((under.w, under.h), words));
        let canvas = &mut self.pane.canvas;
        let bounds = Rect::new(0, 0, under.w, under.bottom());
        let spec = Self::spec(&self.title);
        self.frame
            .draw(canvas, (text, look), bounds, (&places, &spec));
        canvas.paste(&self.content, (under.x, under.y));
        self.pane.present(gpu)
    }

    /// Writes in `said` what it shows: the colour of `field`, the buttons that give it up and keep
    /// it, of the words `words`.
    pub(crate) fn say(
        &self,
        said: &mut WindowSaid,
        (field, words): (&ColorField, PickerWords<'_>),
        setup: (&Text, &Look),
        guarded: bool,
    ) {
        said.begin(&self.title, "", &[]);
        let value = said.part(&COLOUR_STOP, false, ("", &self.title));
        write_colour(value, field.color());
        if guarded {
            said.guard();
        }
        for (stop, name) in &self.foot(words, setup) {
            // With the name of what it sets: a program names it to the person who agrees.
            said.part(stop, false, (&self.title, name));
            if guarded {
                said.guard();
            }
        }
    }

    /// The buttons of its content with their words, in the pixels of its window ([`foot_parts`]).
    pub(crate) fn foot<'w>(
        &self,
        words: PickerWords<'w>,
        setup: (&Text, &Look),
    ) -> [(WindowStop, &'w str); PICKER_BUTTONS] {
        foot_parts(self.places(setup).content, words, setup)
    }

    /// What it shows, for a snapshot.
    pub(crate) fn canvas(&self) -> &Canvas {
        &self.pane.canvas
    }
}

/// The size of the content of a picker under `frame`: wide enough for `title` whole, within the
/// `most` pixels of the screen.
fn content_size(
    setup: (&Text, &Look),
    frame: &WindowFrame,
    (title, most): (&str, i64),
) -> (i64, i64) {
    let (width, height) = ColorField::window_size(setup.1);
    let (needed, _) = frame.least(setup, &PickerWindow::spec(title), (0, 0));
    (width.max(needed.min(most)), height)
}

/// The buttons of the content of a picker, which lies at `under` in its window, with their words: the
/// one that gives the colour up, the one that keeps it.
fn foot_parts<'w>(
    under: Rect,
    words: PickerWords<'w>,
    setup: (&Text, &Look),
) -> [(WindowStop, &'w str); PICKER_BUTTONS] {
    let (keep, put_back) = words;
    let [back_rect, keep_rect] = ColorField::window_buttons(setup, ((under.w, under.h), words));
    let part = |role, rect: Rect, name| {
        let stop = WindowStop {
            id: StopId::foot(role),
            role: StopRole::Button,
            rect: Rect {
                x: rect.x + under.x,
                y: rect.y + under.y,
                ..rect
            },
            enabled: true,
            scrolls: false,
        };
        (stop, name)
    };
    [
        part(FootRole::Cancel, back_rect, put_back),
        part(FootRole::Act, keep_rect, keep),
    ]
}

/// `event`, from a window whose head is `head` pixels high, in the pixels of the content under
/// the head.
fn under_head(event: Event<'_>, head: f32) -> Event<'_> {
    let down = |(x, y): (f32, f32)| (x, y - head);
    match event {
        Event::Down(at, mods) => Event::Down(down(at), mods),
        Event::Move(at, mods) => Event::Move(down(at), mods),
        Event::Up(at, mods) => Event::Up(down(at), mods),
        Event::Secondary(at, mods) => Event::Secondary(down(at), mods),
        Event::Wheel(at, lines) => Event::Wheel(down(at), lines),
        other => other,
    }
}

/// Where a window `size` large opens beside `anchor`, `gap` away, within `work` (all in the pixels
/// of the window of the anchor): under it, lined up with its start; over it when the room under it
/// is short; kept within `work`.
fn beside(anchor: Rect, (width, height): (i64, i64), gap: i64, work: Rect) -> (i64, i64) {
    let under = anchor.bottom() + gap;
    let y = if under + height <= work.bottom() {
        under
    } else {
        anchor.y - gap - height
    };
    let x = anchor.x.min(work.right() - width).max(work.x);
    (x, y.min(work.bottom() - height).max(work.y))
}

/// The window of a picker as it opens, without a surface: its size, where its parts lie and its two
/// buttons, the one that gives the colour up first.
#[cfg(test)]
pub(crate) fn laid(setup: (&Text, &Look)) -> ((i64, i64), WindowPlaces, [Rect; PICKER_BUTTONS]) {
    let (frame, title) = (WindowFrame::DIALOG, "Colour");
    let (width, height) = content_size(setup, &frame, (title, i64::MAX));
    let size = (width, height + frame.head_height(setup.1));
    let room = Rect::new(0, 0, size.0, size.1);
    let places = frame.places(setup, room, &PickerWindow::spec(title));
    let buttons = foot_parts(places.content, ("OK", "Cancel"), setup);
    (size, places, buttons.map(|(stop, _)| stop.rect))
}

#[cfg(test)]
mod tests {
    use super::*;
    use t3dd_controls::widgets::{ColorIntent, Mods};

    /// Each button of a picker is said with its own words: the one said to keep the colour keeps
    /// it, the one said to give it up gives it up. Fault caught: the words of one said of the
    /// other, which a person would agree to.
    #[test]
    fn each_button_of_the_picker_is_said_with_its_own_words() {
        let (text, look) = (crate::test_kit::loaded(), crate::test_kit::look(1.0));
        let setup = (&text, &look);
        let words = ("OK", "Annuler");
        let (width, height) = ColorField::window_size(&look);
        let under = Rect::new(0, 28, width, height);
        let line = Rect::new(0, 0, 220, look.control);
        let click = |rect: Rect| {
            let at = rect.middle();
            [Event::Down(at, Mods::NONE), Event::Up(at, Mods::NONE)]
        };
        for (name, role) in [("OK", FootRole::Act), ("Annuler", FootRole::Cancel)] {
            let mut field = ColorField::new(t3dd_controls::canvas::rgb(0x20, 0x40, 0x60), None);
            for event in click(line.square_at_start(line.h)) {
                let _ = field.event_field(event, line, &look, &text);
            }
            assert!(field.is_open());
            let parts = foot_parts(under, words, setup);
            let Some((stop, _)) = parts.iter().find(|(_, said)| *said == name) else {
                panic!("{name} is said");
            };
            assert_eq!(stop.id, StopId::foot(role), "{name}");
            let inside = Rect {
                y: stop.rect.y - under.y,
                ..stop.rect
            };
            let mut meant = ColorIntent::None;
            for event in click(inside) {
                meant = field.event_window(event, setup, ((width, height), words));
            }
            let kept = name == "OK";
            let wanted = if kept {
                ColorIntent::Closed
            } else {
                ColorIntent::Dismissed
            };
            assert_eq!(meant, wanted, "{name}");
        }
    }

    /// The window of a picker is as wide as its title needs, on the screen. Fault caught: the width
    /// of its content alone, where a long name is cut.
    #[test]
    fn a_picker_opens_wide_enough_for_its_title() {
        for scale in [1.0, 2.0] {
            let (text, look) = (crate::test_kit::text(scale), crate::test_kit::look(scale));
            let setup = (&text, &look);
            let frame = WindowFrame::DIALOG;
            let wide = |title, most| content_size(setup, &frame, (title, most));
            let plain = ColorField::window_size(&look);
            assert_eq!(wide("", i64::MAX), plain, "at {scale}");
            let long = "The colour of the edges of what is chosen, seen through a wall".repeat(4);
            let long = long.as_str();
            let words = text.width(t3dd_controls::text::Style::Title, long);
            assert!(words > plain.0, "a title wider than the picker");
            let (width, height) = wide(long, i64::MAX);
            assert!(width >= words + look.window_title_room, "at {scale}");
            assert_eq!(height, plain.1);
            assert_eq!(wide(long, words).0, words, "kept on the screen");
        }
    }

    #[test]
    fn the_window_opens_under_its_field_or_over_it_and_stays_on_the_screen() {
        let work = Rect::new(0, 0, 1000, 800);
        let field = Rect::new(100, 100, 50, 20);
        assert_eq!(beside(field, (200, 300), 2, work), (100, 122));
        let low = Rect::new(100, 700, 50, 20);
        assert_eq!(beside(low, (200, 300), 2, work), (100, 398));
        let right = Rect::new(950, 100, 50, 20);
        assert_eq!(beside(right, (200, 300), 2, work), (800, 122));
        let tall = Rect::new(100, 300, 50, 20);
        assert_eq!(beside(tall, (200, 900), 2, work), (100, 0));
    }
}
