//! The layout of the window as the editor of the style (`docs/references/trillion3d-interface.md`
//! §1.3, P3b « La gestion des panneaux »): a frame of mid-grey (the chassis) holding, from top
//! to bottom, the header (one row), the middle zone and the status bar. The middle zone has a
//! rail of icons on the left and one on the right, always shown; between them, the left column
//! (the palette), the document in the middle (the 3D view), the right column (the tree of the
//! scene over the details, two halves) and the low band: the files alone under the left column
//! and the document, the right column going down to the bottom; with the log, the problems or the
//! history open, the band runs the whole width, the files and that panel side by side, and the
//! right column stops above it. Each panel is a darker rounded card parted from the others, from
//! the header and from the status bar by a gutter; a zone no panel takes takes no room.
//!
//! The layout is a pure function of the size, the density, the panels open and the sizes of
//! the zones, which the tests call without a window.

use crate::session::{Editor, PanelId, PanelZone};
use crate::space::Viewport;
use crate::theme::{self, px};
use crate::ui::Rect;

/// The width the document keeps at least, in points: narrower, a column hides.
pub(crate) const MIN_DOCUMENT_POINTS: f64 = 320.0;

/// The least and the most share of the right column its first half takes.
pub(crate) const SPLIT_RANGE: (f64, f64) = (0.1, 0.9);

/// The sizes of the zones, in points: the left column, the right column, the low zone, the share
/// of the right column its top half takes, and the share of the low band its start takes when it
/// runs in two halves. A drag on an edge changes them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Sizes {
    pub(crate) left: f64,
    pub(crate) right: f64,
    pub(crate) low: f64,
    pub(crate) split: f64,
    pub(crate) low_split: f64,
}

impl Sizes {
    /// The sizes at the opening.
    pub(crate) const OPENING: Self = Self {
        left: theme::LEFT_COLUMN,
        right: theme::RIGHT_COLUMN,
        low: theme::LOW_ZONE,
        split: theme::RIGHT_SPLIT,
        low_split: theme::LOW_SPLIT,
    };
}

/// Where each zone goes in an image, in pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct Zones {
    pub(crate) header: Rect,
    pub(crate) status: Rect,
    pub(crate) left_rail: Rect,
    pub(crate) right_rail: Rect,
    /// The panels, if open and with room.
    pub(crate) palette: Option<Rect>,
    pub(crate) tree: Option<Rect>,
    pub(crate) properties: Option<Rect>,
    pub(crate) low: Option<Rect>,
    /// The end of the low band: the log, the problems, the history.
    pub(crate) log: Option<Rect>,
    /// The document: its band of tabs and the view under it.
    pub(crate) document: Rect,
    pub(crate) view: Rect,
}

impl Zones {
    /// The view.
    pub(crate) fn viewport(&self) -> Viewport {
        Viewport {
            left: self.view.x,
            top: self.view.y,
            width: self.view.width,
            height: self.view.height,
        }
    }

    /// The zone of `panel`, if shown.
    pub(crate) fn of(&self, panel: PanelId) -> Option<Rect> {
        match panel.zone() {
            PanelZone::Left => self.palette,
            PanelZone::RightTop => self.tree,
            PanelZone::RightBottom => self.properties,
            PanelZone::LowStart => self.low,
            PanelZone::LowEnd => self.log,
        }
    }

    /// Checks that every zone lies within an image of `width` by `height` pixels and that no
    /// two share a pixel.
    pub(crate) fn check(&self, width: u32, height: u32) -> Result<(), &'static str> {
        let image = Rect::new(0, 0, i64::from(width), i64::from(height));
        let zones = [
            Some(self.header),
            Some(self.status),
            Some(self.left_rail),
            Some(self.right_rail),
            self.palette,
            self.tree,
            self.properties,
            self.low,
            self.log,
            Some(self.document),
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
        if !self.view.within(&self.document) {
            return Err("the view spills over its document");
        }
        Ok(())
    }
}

/// Where the zones go in an image of `width` by `height` pixels at `scale` pixels to the point,
/// with the panels `editor` has open, at the `sizes` asked; `title_bar` when the header is the
/// bar of the title of the window (its buttons at its start).
pub(crate) fn arrange(
    (width, height): (u32, u32),
    scale: f64,
    editor: &Editor,
    sizes: Sizes,
) -> Zones {
    let (width, height) = (i64::from(width), i64::from(height));
    let p = |points: f64| px(points, scale);
    let gutter = p(theme::GUTTER);
    let header = Rect::new(0, 0, width, theme::header_band(scale).min(height));
    let status_height = p(theme::STATUS_BAR).min((height - header.height).max(0));
    let status = Rect::new(0, height - status_height, width, status_height);
    let rail = p(theme::RAIL).min(width / 2);
    let rails_height = (status.y - header.bottom()).max(0);
    let left_rail = Rect::new(0, header.bottom(), rail, rails_height);
    let right_rail = Rect::new(width - rail, header.bottom(), rail, rails_height);
    // The panels keep a gutter from the header and from the status bar.
    let padding = p(theme::COLUMNS_PADDING).min(rails_height / 4);
    let top = header.bottom() + padding;
    let bottom = status.y - padding;
    let middle_height = (bottom - top).max(0);
    let (inner_left, inner_right) = (left_rail.right(), right_rail.x);
    let room = (inner_right - inner_left).max(0);
    let least = p(MIN_DOCUMENT_POINTS);
    let column = |points: f64| p(points.max(theme::COLUMN_LEAST));
    // The right column first, then the left one, each when the document keeps its least width.
    let open = |zone| editor.open_in(zone).is_some();
    let right_open = open(PanelZone::RightTop) || open(PanelZone::RightBottom);
    let right_width = column(sizes.right);
    let right_shown = right_open && room >= right_width + gutter + least;
    let right_taken = if right_shown { right_width + gutter } else { 0 };
    let left_width = column(sizes.left);
    let left_shown = open(PanelZone::Left) && room >= right_taken + left_width + gutter + least;
    let right_x = inner_right - right_width;
    // The low band: its start (the files, the library) under the left column and the document
    // alone, the right column going down to the bottom; its end open (the log, the problems, the
    // history), the band takes the whole width, its start and its end side by side, and the right
    // column stops above it.
    let (start_open, end_open) = (open(PanelZone::LowStart), open(PanelZone::LowEnd));
    let low_height = p(sizes.low.max(theme::COLUMN_LEAST)).min(middle_height / 2);
    let band_y = bottom - low_height;
    let right_height = if end_open {
        (band_y - gutter - top).max(0)
    } else {
        middle_height
    };
    let (tree, properties) = if right_shown {
        let whole = Rect::new(right_x, top, right_width, right_height);
        match (open(PanelZone::RightTop), open(PanelZone::RightBottom)) {
            (true, true) => {
                let first = ((right_height - gutter) as f64
                    * sizes.split.clamp(SPLIT_RANGE.0, SPLIT_RANGE.1))
                    as i64;
                (
                    Some(Rect::new(right_x, top, right_width, first)),
                    Some(Rect::new(
                        right_x,
                        top + first + gutter,
                        right_width,
                        right_height - first - gutter,
                    )),
                )
            }
            (true, false) => (Some(whole), None),
            _ => (None, Some(whole)),
        }
    } else {
        (None, None)
    };
    let centre_right = if right_shown {
        right_x - gutter
    } else {
        inner_right
    };
    let band_right = if end_open { inner_right } else { centre_right };
    let band = (start_open || end_open).then(|| {
        Rect::new(
            inner_left,
            band_y,
            (band_right - inner_left).max(0),
            low_height,
        )
    });
    let (low, log) = match band {
        Some(band) if start_open && end_open => {
            let share = sizes.low_split.clamp(SPLIT_RANGE.0, SPLIT_RANGE.1);
            let half = ((band.width - gutter) as f64 * share) as i64;
            (
                Some(Rect::new(band.x, band.y, half, band.height)),
                Some(Rect::new(
                    band.x + half + gutter,
                    band.y,
                    band.width - half - gutter,
                    band.height,
                )),
            )
        }
        Some(band) if start_open => (Some(band), None),
        Some(band) => (None, Some(band)),
        None => (None, None),
    };
    let upper_bottom = band.map_or(bottom, |band| band.y - gutter);
    let upper_height = (upper_bottom - top).max(0);
    let palette = left_shown.then(|| Rect::new(inner_left, top, left_width, upper_height));
    let document_x = palette.map_or(inner_left, |palette| palette.right() + gutter);
    let document = Rect::new(
        document_x,
        top,
        (centre_right - document_x).max(0),
        upper_height,
    );
    let tab = p(theme::TAB).min(document.height);
    let view = Rect::new(
        document.x,
        document.y + tab,
        document.width,
        document.height - tab,
    );
    Zones {
        header,
        status,
        left_rail,
        right_rail,
        palette,
        tree,
        properties,
        low,
        log,
        document,
        view,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_zones_fit_at_every_size_tried_and_the_document_is_the_largest() {
        let editor = Editor::new(crate::history::DEPTH);
        for scale in [1.0, 2.0] {
            for (width, height) in [
                (1600.0, 1000.0),
                (640.0, 400.0),
                (777.0, 555.0),
                (160.0, 100.0),
            ] {
                let size = ((width * scale) as u32, (height * scale) as u32);
                let zones = arrange(size, scale, &editor, Sizes::OPENING);
                assert_eq!(zones.check(size.0, size.1), Ok(()), "{size:?}");
            }
            let size = ((1600.0 * scale) as u32, (1000.0 * scale) as u32);
            let zones = arrange(size, scale, &editor, Sizes::OPENING);
            let (Some(palette), Some(tree), Some(low)) = (zones.palette, zones.tree, zones.low)
            else {
                panic!("the panels of the opening");
            };
            assert!(zones.document.width > palette.width.max(tree.width));
            assert_eq!(low.x, palette.x, "the low zone under the left column");
            assert_eq!(
                low.right(),
                zones.document.right(),
                "and under the document"
            );
            assert_eq!(zones.properties.map(|rect| rect.x), Some(tree.x));
        }
    }

    #[test]
    fn a_closed_panel_gives_its_room() {
        let mut editor = Editor::new(crate::history::DEPTH);
        editor.panels[PanelId::Palette.index()] = false;
        editor.panels[PanelId::Files.index()] = false;
        let zones = arrange((3200, 2000), 2.0, &editor, Sizes::OPENING);
        assert_eq!(zones.palette, None);
        assert_eq!(zones.low, None);
        assert_eq!(zones.document.x, zones.left_rail.right());
        let padding = px(theme::COLUMNS_PADDING, 2.0);
        assert_eq!(zones.document.bottom(), zones.status.y - padding);
        editor.panels[PanelId::SceneTree.index()] = false;
        let zones = arrange((3200, 2000), 2.0, &editor, Sizes::OPENING);
        assert_eq!(zones.tree, None);
        assert_eq!(
            zones.properties.map(|rect| rect.height),
            Some(zones.left_rail.height - 2 * padding),
            "one half alone takes the column"
        );
    }

    #[test]
    fn the_log_opened_takes_the_whole_width_of_the_low_band_its_half_and_the_right_column_stops_above()
     {
        // The web editor's window of 1440 by 900, at one pixel to the point.
        let mut editor = Editor::new(crate::history::DEPTH);
        let zones = arrange((1440, 900), 1.0, &editor, Sizes::OPENING);
        let (Some(palette), Some(low), Some(tree), Some(details)) =
            (zones.palette, zones.low, zones.tree, zones.properties)
        else {
            panic!("the panels of the opening");
        };
        // By default: the files under the left column and the document alone, 240 high; the
        // right column, 460 wide, down to the bottom; a gutter of 6 around every panel; the
        // panels 6 under the line of the header (28 high, 6 under the top of the window).
        assert_eq!((palette.x, palette.y, palette.width), (48, 40, 320));
        assert_eq!(
            (low.x, low.right(), low.height),
            (48, zones.document.right(), 240)
        );
        assert_eq!((tree.x, tree.width, tree.y), (932, 460, 40));
        assert_eq!(
            details.bottom(),
            low.bottom(),
            "the right column down to the bottom"
        );
        assert_eq!(low.bottom(), zones.status.y - 6);
        editor.panels[PanelId::Problems.index()] = true;
        let zones = arrange((1440, 900), 1.0, &editor, Sizes::OPENING);
        let (Some(low), Some(log), Some(details)) = (zones.low, zones.log, zones.properties) else {
            panic!("the files and the problems");
        };
        assert_eq!((low.x, log.right()), (48, 1392), "the whole width");
        assert_eq!(log.x - low.right(), 6);
        assert!((low.width - log.width).abs() <= 1, "two halves");
        assert_eq!(
            details.bottom() + 6,
            low.y,
            "the right column stops above the band"
        );
        // The handle between the two halves moved: the files take the share it left them.
        let sizes = Sizes {
            low_split: 0.3,
            ..Sizes::OPENING
        };
        let zones = arrange((1440, 900), 1.0, &editor, sizes);
        let (Some(low), Some(log)) = (zones.low, zones.log) else {
            panic!("the files and the problems");
        };
        assert_eq!(low.width, ((1392 - 48 - 6) as f64 * 0.3) as i64);
        assert_eq!((log.x - low.right(), log.right()), (6, 1392));
    }
}
