//! The picker of a colour in a window of the editor of its own (`docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md` §18.7): a
//! window of the system at the editor's head (`WindowHead`), titled with the name of the property
//! it sets, that only closes. It is not modal: it stays open while the editor is used, over the
//! windows of the editor while the application is the active one. Its content is the component's
//! ([`ColorField::draw_window`]), drawn under the head. One picker is open at a time: the host
//! closes the one open, keeping its colour, before it opens another.
//!
//! It draws only when what it shows changed; at rest it asks nothing.

use t3dd_ecs::EntityHandle;
use t3dd_metal_bridge::MainThreadMarker;
use winit::dpi::PhysicalPosition;
use winit::event_loop::ActiveEventLoop;
use winit::window::{Window, WindowLevel};

use crate::panes::{Pane, PaneKind, Place};
use crate::presenter::Gpu;
use crate::ui::Rect;
use t3dd_controls::canvas::{Canvas, pixel_count};
use t3dd_controls::text::Text;
use t3dd_controls::widgets::{ColorField, Event, Look, WindowButton, WindowHead};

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
    /// Its head: it only closes.
    head: WindowHead,
    /// Its content, drawn by the component from its top left, then laid under the head.
    content: Canvas,
    /// Whether it lies over the windows of the editor: while the application is the active one.
    over: bool,
}

impl PickerWindow {
    /// Opens the window of the picker of `owner`, titled `title`, beside `anchor` (the field, in
    /// the pixels of the window `opener` it lies in), within the screen of that window. Off the
    /// images: it makes a window and its surface.
    pub(crate) fn open(
        (event_loop, gpu): (&ActiveEventLoop, &mut Gpu),
        (opener, main): (&Window, MainThreadMarker),
        (owner, title): (PickerOwner, &str),
        (anchor, look): (Rect, &Look),
    ) -> Result<Self, String> {
        let content = ColorField::window_size(look);
        let size = (content.0, content.1 + WindowHead::DIALOG.height(look));
        let origin = opener
            .inner_position()
            .unwrap_or_else(|_| PhysicalPosition::new(0, 0));
        let work = crate::surfaces::work_area(opener, origin);
        let at = beside(anchor, size, look.menu_gap, work);
        let scale = opener.scale_factor();
        let kind = PaneKind::Window {
            title: "",
            least: None,
            under: look.system_buttons,
        };
        let pane = Pane::open(
            (event_loop, gpu),
            kind,
            Place::At(opener, at),
            (size.0 as f64 / scale, size.1 as f64 / scale),
            main,
        )?;
        pane.window.set_title(title);
        pane.window.set_window_level(WindowLevel::AlwaysOnTop);
        let width = u32::try_from(content.0).unwrap_or(0);
        let height = u32::try_from(content.1).unwrap_or(0);
        Ok(Self {
            pane,
            owner,
            title: title.to_owned(),
            head: WindowHead::DIALOG,
            content: Canvas::with_capacity(pixel_count(width, height)),
            over: true,
        })
    }

    /// The size of its content under its head, in pixels.
    pub(crate) fn content_size(&self, look: &Look) -> (i64, i64) {
        let bounds = self.pane.bounds();
        (bounds.w, (bounds.h - self.head.height(look)).max(0))
    }

    /// Takes `event` of its window, in its pixels: whether it asks to close (a button of its head,
    /// where the system draws none); else the event in the pixels of its content, for the field,
    /// which says whether its content changed ([`Self::content_changed`]). Drawn again only when
    /// its head or its content changed.
    pub(crate) fn event<'a>(&mut self, event: Event<'a>, look: &Look) -> Option<Event<'a>> {
        let width = self.pane.bounds().w;
        let before = self.head;
        let asked = self.head.event(event, look, width);
        self.pane.stale |= self.head != before;
        if asked == Some(WindowButton::Close) {
            return None;
        }
        Some(under_head(event, self.head.height(look) as f32))
    }

    /// What its content shows changed: it is drawn again.
    pub(crate) fn content_changed(&mut self, changed: bool) {
        self.pane.stale |= changed;
    }

    /// What the pointer looks like over `point` of its head, in its pixels: the hand over a
    /// button it draws, the arrow elsewhere.
    pub(crate) fn head_cursor(
        &self,
        look: &Look,
        point: (f32, f32),
    ) -> t3dd_controls::widgets::Cursor {
        let bounds = self.pane.bounds();
        match self
            .head
            .part_at(look, ((bounds.w, bounds.h), false), point)
        {
            t3dd_controls::widgets::WindowPart::Button(_) => {
                t3dd_controls::widgets::Cursor::hand(false)
            }
            _ => t3dd_controls::widgets::Cursor::Default,
        }
    }

    /// Whether it lies over the windows of the editor: while the application is the active one;
    /// behind another application's windows when it is not.
    pub(crate) fn lie_over(&mut self, over: bool) {
        if self.over != over {
            self.over = over;
            self.pane.window.set_window_level(if over {
                WindowLevel::AlwaysOnTop
            } else {
                WindowLevel::Normal
            });
        }
    }

    /// Draws it, its content by `field` with the words of its two buttons, and presents it.
    pub(crate) fn draw(
        &mut self,
        gpu: &mut Gpu,
        (text, look): (&Text, &Look),
        (field, words): (&mut ColorField, (&str, &str)),
        main: MainThreadMarker,
    ) -> Result<(), String> {
        self.pane.begin(gpu, main)?;
        let size = self.content_size(look);
        self.content.resize(
            u32::try_from(size.0).unwrap_or(0),
            u32::try_from(size.1).unwrap_or(0),
        );
        field.draw_window(&mut self.content, (text, look), (size, words));
        let canvas = &mut self.pane.canvas;
        self.head.draw(canvas, (text, look), size.0, &self.title);
        canvas.paste(&self.content, (0, self.head.height(look)));
        self.pane.present(gpu)
    }

    /// What it shows, for a snapshot.
    pub(crate) fn canvas(&self) -> &Canvas {
        &self.pane.canvas
    }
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

#[cfg(test)]
mod tests {
    use super::{Rect, beside};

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
