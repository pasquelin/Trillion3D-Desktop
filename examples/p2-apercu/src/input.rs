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

    #[test]
    fn a_position_in_the_window_is_the_same_place_in_the_image() {
        assert_eq!(
            cursor_in_image(PhysicalPosition::new(120.5, 80.0)),
            (120.5, 80.0)
        );
    }
}
