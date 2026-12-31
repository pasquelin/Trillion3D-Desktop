//! The frame of a panel in a window of its own, between its window and the layout of the editor.

use t3dd_math::Rect;

/// The frame of the window of a panel, in points of the screens. The person changes it by the window,
/// which sends it to the layout; a command changes it by the layout, which lays the window.
#[derive(Debug)]
pub(super) struct KeptFrame {
    /// Where the window is.
    now: Rect,
    /// The pixels to the point of its screen when it was read.
    scale: f64,
    /// The frame the layout last said.
    said: Rect,
    /// The frames sent to the layout that it did not say yet, the oldest first.
    sent: Vec<Rect>,
}

impl KeptFrame {
    /// The window just laid on `frame`, on a screen of `scale` pixels to the point.
    pub(super) const fn new(frame: Rect, scale: f64) -> Self {
        Self {
            now: frame,
            scale,
            said: frame,
            sent: Vec::new(),
        }
    }

    /// The window is `read` there, at `scale` pixels to the point: the frame to send to the layout, if
    /// it changed. A window that takes another density keeps its size in points: its size in pixels
    /// follows by an event of its own, and until then says nothing.
    pub(super) fn moved(&mut self, mut read: Rect, scale: f64) -> Option<Rect> {
        if std::mem::replace(&mut self.scale, scale) != scale {
            read.width = self.now.width;
            read.height = self.now.height;
        }
        if read == self.now {
            return None;
        }
        self.now = read;
        self.sent.push(read);
        Some(read)
    }

    /// The layout says `frame`: whether the window is to be laid on it. One the window sent is where the
    /// window was: it is never moved back there.
    pub(super) fn follow(&mut self, frame: Rect) -> bool {
        if frame == self.said {
            return false;
        }
        self.said = frame;
        if let Some(at) = self.sent.iter().position(|sent| *sent == frame) {
            self.sent.drain(..=at);
            return false;
        }
        self.sent.clear();
        self.now = frame;
        true
    }

    /// The window was laid at `scale` pixels to the point.
    pub(super) const fn laid(&mut self, scale: f64) {
        self.scale = scale;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn frame(left: f64, width: f64) -> Rect {
        Rect {
            left,
            top: 0.0,
            width,
            height: width,
        }
    }

    /// A panel that goes from a screen of one pixel to the point to one of two keeps its size in
    /// points, though the system says the density before the size. Fault seen failing: the old size
    /// read at the new density, half as large, kept.
    #[test]
    fn a_panel_keeps_its_size_from_a_screen_to_another() {
        let mut kept = KeptFrame::new(frame(0.0, 300.0), 1.0);
        assert_eq!(
            kept.moved(frame(10.0, 300.0), 1.0),
            Some(frame(10.0, 300.0))
        );
        // Its 300 pixels, at two pixels to the point.
        assert_eq!(
            kept.moved(frame(20.0, 150.0), 2.0),
            Some(frame(20.0, 300.0))
        );
        // Then its 600 pixels.
        assert_eq!(kept.moved(frame(20.0, 300.0), 2.0), None);
        // Resized there by the person.
        assert_eq!(
            kept.moved(frame(20.0, 350.0), 2.0),
            Some(frame(20.0, 350.0))
        );
    }

    /// The layout that says late where the window was never moves it back; a frame a command gave does.
    /// Fault seen failing: the window laid on each frame that is not the one it has now.
    #[test]
    fn a_window_is_never_laid_where_it_was() {
        let mut kept = KeptFrame::new(frame(0.0, 300.0), 1.0);
        kept.moved(frame(10.0, 300.0), 1.0);
        assert!(!kept.follow(frame(0.0, 300.0)), "not said yet");
        kept.moved(frame(20.0, 300.0), 1.0);
        assert!(!kept.follow(frame(10.0, 300.0)));
        assert!(!kept.follow(frame(20.0, 300.0)));
        assert!(kept.follow(frame(500.0, 200.0)), "a command gave it");
        assert!(!kept.follow(frame(500.0, 200.0)));
        assert_eq!(kept.moved(frame(500.0, 200.0), 1.0), None);
    }
}
