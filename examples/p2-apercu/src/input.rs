//! What the mouse does, apart from the window: functions of a position, that the tests call
//! without a window nor a system. The keys are read by the table of commands (`command.rs`).

use winit::dpi::PhysicalPosition;

/// The place in the image of a position of the mouse in the window: both in pixels, from the top
/// left corner, so one is the other.
pub(crate) fn cursor_in_image(position: PhysicalPosition<f64>) -> (f64, f64) {
    (position.x, position.y)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canvas::Canvas;
    use crate::overlay::{CROSS, MARK, Overlay};

    fn canvas() -> Canvas {
        let mut canvas = Canvas::with_capacity(400 * 300);
        canvas.resize(400, 300);
        canvas
    }

    #[test]
    fn the_cross_follows_the_mouse() {
        let mut overlay = Overlay::new();
        overlay.set_cursor(Some(cursor_in_image(PhysicalPosition::new(120.0, 80.0))));
        let mut image = canvas();
        overlay.draw(&mut image, 1.0, 8.3, crate::overlay::tests::whole(400, 300));
        assert_eq!(image.pixel(120, 80), Some(CROSS));
        assert_eq!(image.pixel(125, 80), Some(CROSS), "an arm of the cross");
        overlay.set_cursor(None);
        let mut image = canvas();
        overlay.draw(&mut image, 1.0, 8.3, crate::overlay::tests::whole(400, 300));
        assert_ne!(
            image.pixel(120, 80),
            Some(CROSS),
            "no cross once the mouse left"
        );
    }

    #[test]
    fn a_click_leaves_a_mark_where_the_mouse_was() {
        let mut overlay = Overlay::new();
        overlay.set_cursor(Some(cursor_in_image(PhysicalPosition::new(50.0, 40.0))));
        overlay.mark();
        overlay.set_cursor(Some(cursor_in_image(PhysicalPosition::new(300.0, 40.0))));
        let mut image = canvas();
        overlay.draw(&mut image, 1.0, 8.3, crate::overlay::tests::whole(400, 300));
        assert_eq!(
            image.pixel(50, 40),
            Some(MARK),
            "the mark stays where the click was"
        );
        assert_eq!(image.pixel(300, 40), Some(CROSS), "the cross moved on");
    }
}
