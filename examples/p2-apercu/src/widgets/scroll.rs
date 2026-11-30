//! The bar of a view that scrolls, drawn over its content at its end edge as the system of the
//! Mac draws it: a rounded thumb, faint at rest, full under the pointer or dragged; nothing when
//! all the content fits. The wheel over the view scrolls it; a press on the thumb drags it; a press
//! on the track beside the thumb brings the thumb there.

use super::{Event, Intent, Look, Rect, paint};
use crate::canvas::Canvas;

/// The state of a bar of scrolling, kept by the caller with the place of its view.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct ScrollBar {
    /// While the thumb is dragged: where it was grabbed, from its top, in pixels.
    grab: Option<f32>,
    /// Whether the pointer is over the track.
    hover: bool,
}

/// Where the thumb is.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Thumb {
    /// The track it runs in.
    track: Rect,
    /// Its top.
    top: f32,
    /// Its length.
    length: f32,
}

impl ScrollBar {
    /// The thumb of a view at `view` showing `content` pixels from `offset`; `None` when it all
    /// fits.
    fn thumb(look: &Look, view: Rect, content: f64, offset: f64) -> Option<Thumb> {
        let shown = view.h as f64;
        if content <= shown || view.h <= 0 {
            return None;
        }
        let (width, least) = look.scroll_thumb;
        let track = Rect::new(
            view.right() - look.scroll_inset - width,
            view.y + look.scroll_inset,
            width,
            view.h - 2 * look.scroll_inset,
        );
        let length = (track.h as f64 * shown / content)
            .max(least as f64)
            .min(track.h as f64);
        let room = track.h as f64 - length;
        let share = (offset / (content - shown)).clamp(0.0, 1.0);
        Some(Thumb {
            track,
            top: (track.y as f64 + room * share) as f32,
            length: length as f32,
        })
    }

    /// `offset` brought within the content of `content` pixels in a view of `height`.
    fn within(offset: f64, content: f64, height: i64) -> f64 {
        offset.clamp(0.0, (content - height as f64).max(0.0))
    }

    /// The place of the view that puts the top of the thumb at `top`.
    fn offset_at(thumb: &Thumb, top: f32, content: f64, view: Rect) -> f64 {
        let room = (thumb.track.h as f32 - thumb.length).max(1.0);
        let share = f64::from(((top - thumb.track.y as f32) / room).clamp(0.0, 1.0));
        share * (content - view.h as f64)
    }

    /// Takes `event` for the view at `view` showing `content` pixels from `offset`; gives
    /// [`Intent::Scrolled`] with its new place.
    pub(crate) fn event(
        &mut self,
        event: Event<'_>,
        look: &Look,
        view: Rect,
        (content, offset): (f64, f64),
    ) -> Intent {
        let thumb = Self::thumb(look, view, content, offset);
        let scrolled = |place: f64| {
            let place = Self::within(place, content, view.h);
            if place == offset {
                Intent::None
            } else {
                Intent::Scrolled(place)
            }
        };
        match event {
            Event::Wheel(point, down) if view.contains(point) => scrolled(offset + f64::from(down)),
            Event::Down(point, _) => {
                let Some(thumb) = thumb else {
                    return Intent::None;
                };
                if !thumb.track.contains(point) {
                    return Intent::None;
                }
                let on_thumb = point.1 >= thumb.top && point.1 < thumb.top + thumb.length;
                if on_thumb {
                    self.grab = Some(point.1 - thumb.top);
                    Intent::None
                } else {
                    // The thumb comes under the pointer, centered on it, and is dragged from there.
                    self.grab = Some(thumb.length / 2.0);
                    scrolled(Self::offset_at(
                        &thumb,
                        point.1 - thumb.length / 2.0,
                        content,
                        view,
                    ))
                }
            }
            Event::Move(point, _) => {
                self.hover = thumb.is_some_and(|thumb| thumb.track.contains(point));
                match (self.grab, thumb) {
                    (Some(grab), Some(thumb)) => {
                        scrolled(Self::offset_at(&thumb, point.1 - grab, content, view))
                    }
                    _ => Intent::None,
                }
            }
            Event::Up(..) | Event::FocusLost => {
                self.grab = None;
                Intent::None
            }
            _ => Intent::None,
        }
    }

    /// Draws the bar of the view at `view` showing `content` pixels from `offset`, over it.
    pub(crate) fn draw(
        &self,
        canvas: &mut Canvas,
        look: &Look,
        view: Rect,
        (content, offset): (f64, f64),
    ) {
        let Some(thumb) = Self::thumb(look, view, content, offset) else {
            return;
        };
        let lit = self.hover || self.grab.is_some();
        let mut color = look.muted;
        color[3] = if lit {
            u8::MAX
        } else {
            look.scroll_rest_opacity
        };
        let rect = Rect::new(
            thumb.track.x,
            thumb.top.round() as i64,
            thumb.track.w,
            thumb.length.round() as i64,
        );
        paint::rounded(canvas, rect, rect.w / 2, Some(color), None);
    }
}
