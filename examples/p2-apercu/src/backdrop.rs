//! The background of the view in space: a dark blue that lightens a little downwards, drawn once
//! per size of the image into the layer the images are copied from.

use crate::canvas::{Canvas, rgb};

/// The background at the top of the image and at its bottom.
const TOP: [u8; 3] = [14, 16, 24];
const BOTTOM: [u8; 3] = [34, 38, 52];

/// Draws the background over the whole of `canvas`, one row at a time.
pub(crate) fn draw(canvas: &mut Canvas) {
    let (width, height) = (i64::from(canvas.width()), i64::from(canvas.height()));
    let last_row = (height - 1).max(1) as f64;
    for row in 0..height {
        let level = row as f64 / last_row;
        let channel = |top: u8, bottom: u8| {
            (f64::from(top) + (f64::from(bottom) - f64::from(top)) * level).round() as u8
        };
        let color = rgb(
            channel(TOP[0], BOTTOM[0]),
            channel(TOP[1], BOTTOM[1]),
            channel(TOP[2], BOTTOM[2]),
        );
        canvas.fill(0, row, width, 1, color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_background_goes_from_its_top_to_its_bottom() {
        let mut canvas = Canvas::with_capacity(40 * 30);
        canvas.resize(40, 30);
        draw(&mut canvas);
        assert_eq!(canvas.pixel(0, 0), Some(rgb(TOP[0], TOP[1], TOP[2])));
        assert_eq!(
            canvas.pixel(39, 29),
            Some(rgb(BOTTOM[0], BOTTOM[1], BOTTOM[2]))
        );
    }
}
