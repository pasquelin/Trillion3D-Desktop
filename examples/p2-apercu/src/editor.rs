//! The layout of the window as an editor, after the style of the editor (`theme.rs`): a frame of
//! mid-grey (the chassis) holding, from top to bottom, the bar of tools; then the panel of the
//! entities on the left, the view in the middle (the largest part), the panel of the properties on
//! the right, each a darker rounded surface parted from the others by a gutter; then the status
//! bar, which says the last command on its left and the figures on its right. A panel opens on a
//! line of title, with no rule under it. In an image too narrow, the panels hide by themselves (the
//! left one first) rather than squeeze the view; a key shows and hides each.
//!
//! The layout is a pure function of the size, the density and the panels asked, which the tests
//! call without a window; its painting (the chassis, the surfaces, the titles) goes into the layer
//! the images are copied from, once per layout.

use crate::canvas::Canvas;
use crate::panel::Rect;
use crate::space::Viewport;
use crate::text::{Style, Text};
use crate::theme::{self, px};

/// The width of the left panel, and of the right one, in points.
const LIST_POINTS: f64 = 260.0;
const RIGHT_POINTS: f64 = 340.0;

/// The width the view keeps at least, in points: narrower, a panel hides.
const MIN_VIEW_POINTS: f64 = 320.0;

/// The share of the status bar that says the last command, on its left.
const BAND_SHARE: f64 = 0.4;

/// The titles of the panels.
const LIST_TITLE: &str = "Entities";
const RIGHT_TITLE: &str = "Properties";

/// The panels asked: a key shows and hides each.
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
    /// The left panel, its line of title included, if shown.
    pub(crate) list: Option<Rect>,
    /// The view.
    pub(crate) middle: Rect,
    /// The right panel, its line of title included, if shown.
    pub(crate) right: Option<Rect>,
    /// The status bar: the last command on its left, the figures on its right.
    pub(crate) band: Rect,
    pub(crate) status: Rect,
    /// The height of the line of title of a panel, and the rounding of a panel.
    pub(crate) header: i64,
    pub(crate) radius: i64,
}

impl Zones {
    /// The view.
    pub(crate) fn view(&self) -> Viewport {
        Viewport {
            left: self.middle.x,
            top: self.middle.y,
            width: self.middle.width,
            height: self.middle.height,
        }
    }

    /// The body of a panel, under its line of title.
    pub(crate) fn below_title(&self, column: Rect) -> Rect {
        Rect {
            y: column.y + self.header,
            height: (column.height - self.header).max(0),
            ..column
        }
    }

    /// Checks that every zone lies within an image of `width` by `height` pixels, that no two
    /// share a pixel, and that the view keeps its least width when a panel is shown.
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
        let mut shown = [None; 6];
        for (slot, zone) in shown.iter_mut().zip(zones) {
            *slot = zone.filter(|zone| zone.width > 0 && zone.height > 0);
        }
        for (index, zone) in shown.iter().enumerate() {
            let Some(zone) = zone else {
                continue;
            };
            if !zone.within(&image) {
                return Err("a zone spills over the image");
            }
            if shown[index + 1..]
                .iter()
                .flatten()
                .any(|other| other.overlaps(zone))
            {
                return Err("two zones overlap");
            }
        }
        let panel_shown = self.list.is_some() || self.right.is_some();
        if panel_shown && self.middle.width < px(MIN_VIEW_POINTS, scale) {
            return Err("a panel leaves the view too narrow");
        }
        Ok(())
    }
}

/// Where the zones go in an image of `width` by `height` pixels at `scale` pixels to the point,
/// the panels `asked` shown when the view keeps its least width beside them (the right one first).
pub(crate) fn arrange(width: u32, height: u32, scale: f64, asked: Columns) -> Zones {
    let (width, height) = (i64::from(width), i64::from(height));
    let gutter = px(theme::GUTTER, scale);
    let top = Rect {
        x: 0,
        y: 0,
        width,
        height: px(theme::TITLE_BAR, scale).min(height),
    };
    let bar_height = px(theme::STATUS_BAR, scale).min((height - top.height).max(0));
    let bar_y = height - bar_height;
    let band_width = (width as f64 * BAND_SHARE) as i64;
    let band = Rect {
        x: 0,
        y: bar_y,
        width: band_width,
        height: bar_height,
    };
    let status = Rect {
        x: band_width,
        y: bar_y,
        width: width - band_width,
        height: bar_height,
    };
    let body_top = top.bottom();
    let body_height = (bar_y - body_top).max(0);
    let view_least = px(MIN_VIEW_POINTS, scale);
    let right_width = px(RIGHT_POINTS, scale);
    let list_width = px(LIST_POINTS, scale);
    let room = width - 2 * gutter;
    let right_shown = asked.right && room >= right_width + gutter + view_least;
    let right_taken = if right_shown { right_width + gutter } else { 0 };
    let list_shown = asked.list && room >= right_taken + list_width + gutter + view_least;
    let panel = |x: i64, panel_width: i64| Rect {
        x,
        y: body_top,
        width: panel_width,
        height: body_height,
    };
    let list = list_shown.then(|| panel(gutter, list_width));
    let right = right_shown.then(|| panel(width - gutter - right_width, right_width));
    let middle_left = list.map_or(gutter, |list| list.right() + gutter);
    let middle_right = right.map_or(width - gutter, |right| right.x - gutter);
    Zones {
        top,
        list,
        middle: panel(middle_left, (middle_right - middle_left).max(0)),
        right,
        band,
        status,
        header: px(theme::HEADER, scale),
        radius: px(theme::RADIUS_LARGE, scale),
    }
}

/// Paints the frame of `zones` into `layer`: the chassis, the surface of each panel and its
/// title, and the view's own background, all at `scale` pixels to the point.
pub(crate) fn paint_frame(layer: &mut Canvas, zones: &Zones, text: &Text, scale: f64) {
    let (width, height) = (i64::from(layer.width()), i64::from(layer.height()));
    layer.fill(0, 0, width, height, theme::CHASSIS);
    for (panel, title) in [(zones.list, LIST_TITLE), (zones.right, RIGHT_TITLE)] {
        let Some(panel) = panel else {
            continue;
        };
        layer.fill_rounded(
            (panel.x, panel.y, panel.width, panel.height),
            zones.radius,
            theme::PANEL,
        );
        let start = px(theme::HEADER_START, scale);
        let y = text.centred(Style::Title, panel.y, zones.header);
        let title = text.fit(Style::Title, title, panel.width - 2 * start);
        text.draw(
            layer,
            (panel.x + start, y),
            Style::Title,
            theme::TEXT,
            title,
        );
    }
    let middle = zones.middle;
    layer.fill_rounded(
        (middle.x, middle.y, middle.width, middle.height),
        zones.radius,
        theme::VIEWPORT,
    );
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
                panic!("both panels at the opening size");
            };
            assert!(
                zones.middle.width > list.width + right.width,
                "the view, the largest"
            );
            assert_eq!(zones.view().top, zones.middle.y);
        }
    }

    #[test]
    fn the_panels_hide_when_asked_or_without_room_the_list_first() {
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
        assert_eq!(
            hidden.middle.x,
            px(theme::GUTTER, scale),
            "the view takes the room"
        );
        let narrow = arrange(1500, 1000, scale, BOTH);
        assert_eq!(
            (narrow.list.is_some(), narrow.right.is_some()),
            (false, true)
        );
        let narrower = arrange(900, 1000, scale, BOTH);
        assert_eq!((narrower.list, narrower.right), (None, None));
    }

    #[test]
    fn the_frame_is_the_chassis_around_the_panels_and_the_view() {
        let mut layer = Canvas::with_capacity(1600 * 1000);
        layer.resize(1600, 1000);
        let zones = arrange(1600, 1000, 1.0, BOTH);
        let text = Text::load(std::path::Path::new("/no/such/font.ttf"));
        paint_frame(&mut layer, &zones, &text, 1.0);
        let middle = zones.view().middle();
        assert_eq!(
            layer.pixel(middle.0 as i64, middle.1 as i64),
            Some(theme::VIEWPORT)
        );
        let Some(list) = zones.list else {
            panic!("a list");
        };
        assert_eq!(
            layer.pixel(list.right(), list.y + 50),
            Some(theme::CHASSIS),
            "the gutter"
        );
        assert_eq!(
            layer.pixel(list.x + 50, list.bottom() - 50),
            Some(theme::PANEL)
        );
    }
}
