//! The layout of the window as an editor: the bar of tools across the top; the list of the
//! entities of the world in the left column; the view in the middle, the largest part; the fiche of
//! the entity chosen and the panel of commands in the right column; the band of the last command,
//! then the status bar, across the bottom. Each zone has its title, the zones are parted by a rule
//! of one pixel, and they all follow the size and the density of the image. In an image too narrow,
//! the columns hide by themselves (the list first) rather than squeeze the view; a key shows and
//! hides each.
//!
//! The layout is a pure function of the size, the density and the columns asked, which the tests
//! call without a window; its painting (backgrounds, rules, titles) goes into the layer the images
//! are copied from, once per layout.

use crate::canvas::{Canvas, Pixel};
use crate::command;
use crate::font;
use crate::panel::Rect;
use crate::space::Viewport;
use crate::status;

/// The one palette of the window: dark, its rules and titles in one cyan.
pub(crate) mod palette {
    use crate::canvas::{Pixel, rgb};

    /// The bar of tools, the band and the status bar.
    pub(crate) const BAR: Pixel = rgb(10, 10, 14);
    /// The columns.
    pub(crate) const COLUMN: Pixel = rgb(16, 17, 22);
    /// The strip of the title of a zone.
    pub(crate) const HEADER: Pixel = rgb(22, 24, 31);
    /// The rules between the zones.
    pub(crate) const RULE: Pixel = rgb(0, 150, 180);
    /// The title of a zone or of a section.
    pub(crate) const TITLE: Pixel = rgb(0, 220, 255);
    /// A name, a word that says what follows.
    pub(crate) const NAME: Pixel = rgb(140, 145, 160);
    /// A value, the label of a button.
    pub(crate) const INK: Pixel = rgb(235, 235, 235);
    /// A label of what cannot be played now.
    pub(crate) const DIM: Pixel = rgb(90, 94, 110);
    /// The row or the button of what is chosen.
    pub(crate) const CHOSEN: Pixel = rgb(0, 90, 115);
}

/// The height of the bar of tools, in points.
const TOP_POINTS: f64 = 30.0;

/// The width of the list, and of the right column, in points.
const LIST_POINTS: f64 = 220.0;
const RIGHT_POINTS: f64 = 300.0;

/// The width the view keeps at least, in points: narrower, a column hides.
const MIN_VIEW_POINTS: f64 = 320.0;

/// The side of a dot of the titles, in points, and the space around a title, in dots.
const DOT_POINTS: f64 = 1.5;
const TITLE_PADDING_DOTS: i64 = 3;

/// The thickness of a rule between two zones, in pixels.
const RULE_PIXELS: i64 = 1;

/// The titles of the zones, and what the view says of itself.
const LIST_TITLE: &str = "WORLD";
const RIGHT_TITLE: &str = "ENTITY";
const VIEW_TITLE: &str = "VIEW";
const VIEW_NOTE: &str = "PERSPECTIVE, DRAWN BY THE PROCESSOR: THE ENGINE HAS NO RENDERER YET";

/// The columns asked: a key shows and hides each.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Columns {
    pub(crate) list: bool,
    pub(crate) right: bool,
}

/// Where each zone goes in an image, in pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Zones {
    /// The bar of tools.
    pub(crate) top: Rect,
    /// The left column, its title strip included, if shown.
    pub(crate) list: Option<Rect>,
    /// The middle: the title strip of the view, then the view.
    pub(crate) middle: Rect,
    /// The right column, its title strip included, if shown.
    pub(crate) right: Option<Rect>,
    /// The band of the last command, and the status bar under it.
    pub(crate) band: Rect,
    pub(crate) status: Rect,
    /// The height of the strip of the title of a zone.
    pub(crate) header: i64,
    /// The side of a dot of the titles.
    pub(crate) dot: i64,
}

impl Zones {
    /// The view: the middle under its title strip.
    pub(crate) fn view(&self) -> Viewport {
        Viewport {
            left: self.middle.x,
            top: self.middle.y + self.header,
            width: self.middle.width,
            height: (self.middle.height - self.header).max(0),
        }
    }

    /// The part of a column under its title strip.
    pub(crate) fn below_title(&self, column: Rect) -> Rect {
        Rect {
            y: column.y + self.header,
            height: (column.height - self.header).max(0),
            ..column
        }
    }

    /// Checks that every zone lies within an image of `width` by `height` pixels, that no two
    /// share a pixel, and that the view keeps its least width when a column is shown.
    pub(crate) fn check(&self, width: u32, height: u32, scale: f64) -> Result<(), &'static str> {
        let image = Rect {
            x: 0,
            y: 0,
            width: i64::from(width),
            height: i64::from(height),
        };
        let zones = [
            Some(self.top),
            self.list,
            Some(self.middle),
            self.right,
            Some(self.band),
            Some(self.status),
        ];
        let shown: Vec<Rect> = zones
            .into_iter()
            .flatten()
            .filter(|zone| zone.width > 0 && zone.height > 0)
            .collect();
        for (index, zone) in shown.iter().enumerate() {
            if !zone.within(&image) {
                return Err("a zone spills over the image");
            }
            if shown[index + 1..].iter().any(|other| other.overlaps(zone)) {
                return Err("two zones overlap");
            }
        }
        let column_shown = self.list.is_some() || self.right.is_some();
        if column_shown && self.middle.width < to_pixels(MIN_VIEW_POINTS, scale) {
            return Err("a column leaves the view too narrow");
        }
        Ok(())
    }
}

/// The pixels of `points` points at `scale`, at least one.
fn to_pixels(points: f64, scale: f64) -> i64 {
    (points * scale).round().max(1.0) as i64
}

/// Where the zones go in an image of `width` by `height` pixels at `scale` pixels to the point,
/// the columns `asked` shown when the view keeps its least width beside them (the right column
/// first).
pub(crate) fn arrange(width: u32, height: u32, scale: f64, asked: Columns) -> Zones {
    let (width, height) = (i64::from(width), i64::from(height));
    let dot = to_pixels(DOT_POINTS, scale);
    let header = font::GLYPH_HEIGHT * dot + 2 * TITLE_PADDING_DOTS * dot;
    let top = Rect {
        x: 0,
        y: 0,
        width,
        height: to_pixels(TOP_POINTS, scale).min(height),
    };
    let status_height = status::height_px(scale);
    let status = Rect {
        x: 0,
        y: (height - status_height).max(0),
        width,
        height: status_height.min(height),
    };
    let band_height = command::height_px(scale);
    let band = Rect {
        x: 0,
        y: (status.y - RULE_PIXELS - band_height).max(0),
        width,
        height: band_height.min((status.y - RULE_PIXELS).max(0)),
    };
    let middle_top = (top.bottom() + RULE_PIXELS).min(height);
    let middle_height = (band.y - RULE_PIXELS - middle_top).max(0);
    let view_least = to_pixels(MIN_VIEW_POINTS, scale);
    let right_width = to_pixels(RIGHT_POINTS, scale);
    let list_width = to_pixels(LIST_POINTS, scale);
    let right_shown = asked.right && width >= right_width + RULE_PIXELS + view_least;
    let right_taken = if right_shown {
        right_width + RULE_PIXELS
    } else {
        0
    };
    let list_shown = asked.list && width >= right_taken + list_width + RULE_PIXELS + view_least;
    let column = |x: i64, column_width: i64| Rect {
        x,
        y: middle_top,
        width: column_width,
        height: middle_height,
    };
    let list = list_shown.then(|| column(0, list_width));
    let right = right_shown.then(|| column(width - right_width, right_width));
    let middle_left = list.map_or(0, |list| list.right() + RULE_PIXELS);
    let middle_right = right.map_or(width, |right| right.x - RULE_PIXELS);
    Zones {
        top,
        list,
        middle: column(middle_left, (middle_right - middle_left).max(0)),
        right,
        band,
        status,
        header,
        dot,
    }
}

/// Paints the frame of `zones` into `layer`: the backgrounds of the bars and of the columns, the
/// rules between the zones, the title strips and their titles. The view is left to the background
/// under it.
pub(crate) fn paint_frame(layer: &mut Canvas, zones: &Zones) {
    let width = i64::from(layer.width());
    let dot = zones.dot;
    let fill = |layer: &mut Canvas, rect: Rect, color: Pixel| {
        layer.fill(rect.x, rect.y, rect.width, rect.height, color);
    };
    fill(layer, zones.top, palette::BAR);
    layer.fill(0, zones.top.bottom(), width, RULE_PIXELS, palette::RULE);
    layer.fill(
        0,
        zones.band.y - RULE_PIXELS,
        width,
        RULE_PIXELS,
        palette::RULE,
    );
    layer.fill(
        0,
        zones.status.y - RULE_PIXELS,
        width,
        RULE_PIXELS,
        palette::RULE,
    );
    let title = |layer: &mut Canvas, rect: Rect, text: &str, note: &str| {
        layer.fill(rect.x, rect.y, rect.width, zones.header, palette::HEADER);
        let x = rect.x + TITLE_PADDING_DOTS * dot;
        let y = rect.y + TITLE_PADDING_DOTS * dot;
        let room = rect.width / dot - 2 * TITLE_PADDING_DOTS;
        let text = font::prefix_within(text, room);
        font::draw(layer, x, y, dot, palette::TITLE, text);
        let after = font::width_in_dots(text) + font::ADVANCE;
        let note = font::prefix_within(note, room - after);
        font::draw(layer, x + after * dot, y, dot, palette::NAME, note);
    };
    for (column, text) in [(zones.list, LIST_TITLE), (zones.right, RIGHT_TITLE)] {
        let Some(column) = column else {
            continue;
        };
        fill(layer, column, palette::COLUMN);
        title(layer, column, text, "");
        let rule_x = if column.x == 0 {
            column.right()
        } else {
            column.x - RULE_PIXELS
        };
        layer.fill(rule_x, column.y, RULE_PIXELS, column.height, palette::RULE);
    }
    title(layer, zones.middle, VIEW_TITLE, VIEW_NOTE);
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOTH: Columns = Columns {
        list: true,
        right: true,
    };

    #[test]
    fn the_zones_fit_at_every_size_tried_and_the_view_is_the_largest() {
        for scale in [1.0, 2.0, 3.0] {
            for (width, height) in [
                (1600.0, 1000.0),
                (640.0, 400.0),
                (777.0, 555.0),
                (160.0, 100.0),
            ] {
                let (width, height) = ((width * scale) as u32, (height * scale) as u32);
                let zones = arrange(width, height, scale, BOTH);
                assert_eq!(
                    zones.check(width, height, scale),
                    Ok(()),
                    "{width}x{height}"
                );
            }
            let zones = arrange(
                (1600.0 * scale) as u32,
                (1000.0 * scale) as u32,
                scale,
                BOTH,
            );
            let (Some(list), Some(right)) = (zones.list, zones.right) else {
                panic!("both columns at the opening size");
            };
            assert!(
                zones.middle.width > list.width + right.width,
                "the view, the largest"
            );
            assert_eq!(zones.view().top, zones.middle.y + zones.header);
        }
    }

    #[test]
    fn the_columns_hide_when_asked_or_without_room_the_list_first() {
        let scale = 2.0;
        let hidden = arrange(
            3200,
            2000,
            scale,
            Columns {
                list: false,
                right: true,
            },
        );
        assert_eq!(
            (hidden.list.is_some(), hidden.right.is_some()),
            (false, true)
        );
        assert_eq!(hidden.middle.x, 0, "the view takes the room");
        // Room for the view and the right column alone.
        let narrow = arrange(1400, 1000, scale, BOTH);
        assert_eq!(
            (narrow.list.is_some(), narrow.right.is_some()),
            (false, true)
        );
        let narrower = arrange(900, 1000, scale, BOTH);
        assert_eq!((narrower.list, narrower.right), (None, None));
        assert_eq!(narrower.middle.width, 900);
    }

    #[test]
    fn the_frame_leaves_the_view_to_the_background() {
        let mut layer = Canvas::with_capacity(1600 * 1000);
        layer.resize(1600, 1000);
        let zones = arrange(1600, 1000, 1.0, BOTH);
        paint_frame(&mut layer, &zones);
        let view = zones.view();
        assert_eq!(
            layer.pixel(view.left + view.width / 2, view.top + view.height / 2),
            Some(Pixel::default())
        );
        let Some(list) = zones.list else {
            panic!("a list");
        };
        assert_eq!(layer.pixel(list.right(), list.y + 50), Some(palette::RULE));
    }
}
