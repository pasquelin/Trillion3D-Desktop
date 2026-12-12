//! The layout of the window as the editor of the style (`docs/references/trillion3d-interface.md`
//! §1.3, P3b « La gestion des panneaux »): a frame of mid-grey (the chassis) holding, from top
//! to bottom, the header (one row), the middle zone and the status bar. The middle zone has a
//! rail of icons on the left and one on the right, always shown; between them, the left column
//! (the palette), the document in the middle (the 3D view), the right column (the tree of the
//! scene over the properties, two halves) and the low band: the files alone under the left column
//! and the document, the right column going down to the bottom; with the log, the problems or the
//! history open, the band runs the whole width, the files and that panel side by side, and the
//! right column stops above it. Each end of the band has two halves side by side, as each column
//! has two stacked. Each panel is a darker rounded card parted from the others, from
//! the header and from the status bar by a gutter; a zone no panel takes takes no room.
//!
//! The layout is a pure function of the size, the density, the panels open and the sizes of
//! the zones, which the tests call without a window.

use crate::session::{Editor, PanelId, PanelZone};
use crate::theme::{self, px};
use crate::ui::Rect;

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
    /// The share of the left column its top half takes.
    pub(crate) left_split: f64,
    /// The share of the start of the low band its first half takes, and of its end.
    pub(crate) start_split: f64,
    pub(crate) end_split: f64,
}

impl Sizes {
    /// The sizes at the opening.
    pub(crate) fn opening() -> Self {
        let chart = theme::chart();
        Self {
            left: chart.left_column,
            right: chart.right_column,
            low: chart.low_zone,
            split: chart.right_split,
            low_split: chart.low_split,
            left_split: chart.left_split,
            start_split: chart.low_half_split,
            end_split: chart.low_half_split,
        }
    }

    /// The size the handle of `edge` sets: the width of a column or the height of the low band,
    /// in points, or the share of a zone its first half takes.
    pub(crate) fn of(&self, edge: crate::ui::Edge) -> f64 {
        use crate::ui::Edge;
        match edge {
            Edge::Left => self.left,
            Edge::Right => self.right,
            Edge::Low => self.low,
            Edge::Split => self.split,
            Edge::LowSplit => self.low_split,
            Edge::LeftSplit => self.left_split,
            Edge::LowStartSplit => self.start_split,
            Edge::LowEndSplit => self.end_split,
        }
    }

    /// The sizes with `size` set by the handle of `edge` (`editor.layout.size.set`), if it fits:
    /// finite, a column or the low band no narrower than `editor.chart.column_least` points, a
    /// share within `editor.chart.split_least` and `split_most`. The one rule the handle dragged
    /// and the command read.
    pub(crate) fn with(mut self, edge: crate::ui::Edge, size: f64) -> Option<Self> {
        use crate::ui::Edge;
        let chart = theme::chart();
        let (least, most) = chart.split_range;
        let fits = size.is_finite()
            && match edge {
                Edge::Left | Edge::Right | Edge::Low => size >= chart.column_least,
                _ => (least..=most).contains(&size),
            };
        if !fits {
            return None;
        }
        *match edge {
            Edge::Left => &mut self.left,
            Edge::Right => &mut self.right,
            Edge::Low => &mut self.low,
            Edge::Split => &mut self.split,
            Edge::LowSplit => &mut self.low_split,
            Edge::LeftSplit => &mut self.left_split,
            Edge::LowStartSplit => &mut self.start_split,
            Edge::LowEndSplit => &mut self.end_split,
        } = size;
        Some(self)
    }
}

/// Where each zone goes in an image, in pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct Zones {
    pub(crate) header: Rect,
    pub(crate) status: Rect,
    pub(crate) left_rail: Rect,
    pub(crate) right_rail: Rect,
    /// The zones of the panels ([`PanelZone`]), if a panel is open there and has room: the two
    /// halves of the left column, of the right column, of the start and of the end of the low
    /// band.
    pub(crate) left: Option<Rect>,
    pub(crate) left_bottom: Option<Rect>,
    pub(crate) right_top: Option<Rect>,
    pub(crate) right_bottom: Option<Rect>,
    pub(crate) low_start: Option<Rect>,
    pub(crate) low_start_second: Option<Rect>,
    pub(crate) low_end: Option<Rect>,
    pub(crate) low_end_second: Option<Rect>,
    /// The document: its band of tabs and the view under it.
    pub(crate) document: Rect,
    pub(crate) view: Rect,
}

impl Zones {
    /// Where `zone` lies, if shown.
    pub(crate) fn of(&self, zone: PanelZone) -> Option<Rect> {
        match zone {
            PanelZone::Left => self.left,
            PanelZone::LeftBottom => self.left_bottom,
            PanelZone::RightTop => self.right_top,
            PanelZone::RightBottom => self.right_bottom,
            PanelZone::LowStart => self.low_start,
            PanelZone::LowStartSecond => self.low_start_second,
            PanelZone::LowEnd => self.low_end,
            PanelZone::LowEndSecond => self.low_end_second,
        }
    }

    /// The start of the low band, its halves shown together, if one is.
    pub(crate) fn low_start_whole(&self) -> Option<Rect> {
        joined(self.low_start, self.low_start_second)
    }

    /// The end of the low band, its halves shown together, if one is.
    pub(crate) fn low_end_whole(&self) -> Option<Rect> {
        joined(self.low_end, self.low_end_second)
    }

    /// The zone shown under the point `at`, if one.
    pub(crate) fn zone_at(&self, at: (f64, f64)) -> Option<PanelZone> {
        PanelZone::ALL
            .into_iter()
            .find(|zone| self.of(*zone).is_some_and(|rect| rect.contains_exact(at)))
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
            self.left,
            self.left_bottom,
            self.right_top,
            self.right_bottom,
            self.low_start,
            self.low_start_second,
            self.low_end,
            self.low_end_second,
            Some(self.document),
        ];
        let shown: Vec<Rect> = zones
            .into_iter()
            .flatten()
            .filter(|zone| zone.w > 0 && zone.h > 0)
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

    /// The zones laid `top` pixels lower: under a band kept free at the top of the window (the
    /// band of the menu bar in full screen).
    pub(crate) fn below(self, top: i64) -> Self {
        let down = |rect: Rect| Rect::new(rect.x, rect.y + top, rect.w, rect.h);
        let down_some = |rect: Option<Rect>| rect.map(down);
        Self {
            header: down(self.header),
            status: down(self.status),
            left_rail: down(self.left_rail),
            right_rail: down(self.right_rail),
            left: down_some(self.left),
            left_bottom: down_some(self.left_bottom),
            right_top: down_some(self.right_top),
            right_bottom: down_some(self.right_bottom),
            low_start: down_some(self.low_start),
            low_start_second: down_some(self.low_start_second),
            low_end: down_some(self.low_end),
            low_end_second: down_some(self.low_end_second),
            document: down(self.document),
            view: down(self.view),
        }
    }
}

/// The rectangle from the left of `first` to the right of `second`, the one shown when the other
/// is not.
fn joined(first: Option<Rect>, second: Option<Rect>) -> Option<Rect> {
    match (first, second) {
        (Some(first), Some(second)) => Some(Rect::new(
            first.x,
            first.y,
            second.right() - first.x,
            first.h,
        )),
        (one, other) => one.or(other),
    }
}

/// `whole` cut across in two, the first taking `share` of it past a `gutter` between them, when
/// both halves are open; else the one open takes it whole.
fn side_by_side(
    whole: Rect,
    (first_open, second_open): (bool, bool),
    share: f64,
    gutter: i64,
) -> (Option<Rect>, Option<Rect>) {
    match (first_open, second_open) {
        (true, true) => {
            let (least, most) = theme::chart().split_range;
            let first = ((whole.w - gutter) as f64 * share.clamp(least, most)) as i64;
            (
                Some(Rect::new(whole.x, whole.y, first, whole.h)),
                Some(Rect::new(
                    whole.x + first + gutter,
                    whole.y,
                    whole.w - first - gutter,
                    whole.h,
                )),
            )
        }
        (true, false) => (Some(whole), None),
        (false, true) => (None, Some(whole)),
        (false, false) => (None, None),
    }
}

/// Where the zones go in an image of `width` by `height` pixels at `scale` pixels to the point,
/// with the panels `editor` has open, at the `sizes` asked; `title_bar` when the header is the
/// bar of the title of the window (its buttons at its start).
pub(crate) fn arrange(size: (u32, u32), scale: f64, editor: &Editor, sizes: Sizes) -> Zones {
    let open = |zone| editor.open_in(zone).is_some();
    arrange_open(size, scale, &open, sizes)
}

/// Where the panel `panel`, its icon carried and aimed at `zone`, would open in an image of
/// `size` pixels at `scale`: the rectangle that zone would take, `panel` open in it and gone from
/// the zone it leaves, the other panels as `editor` has them. None when the zone has no room.
pub(crate) fn arrival(
    (size, scale): ((u32, u32), f64),
    editor: &Editor,
    panel: PanelId,
    zone: PanelZone,
) -> Option<Rect> {
    let open = |one| one == zone || editor.open_in(one).is_some_and(|other| other != panel);
    arrange_open(size, scale, &open, editor.kept().layout.sizes).of(zone)
}

/// Where the zones go in an image of `width` by `height` pixels at `scale` pixels to the point,
/// the zones `open` says holding a panel open, at the `sizes` asked.
fn arrange_open(
    (width, height): (u32, u32),
    scale: f64,
    open: &dyn Fn(PanelZone) -> bool,
    sizes: Sizes,
) -> Zones {
    let (width, height) = (i64::from(width), i64::from(height));
    let p = |points: f64| px(points, scale);
    let chart = theme::chart();
    let gutter = p(chart.gutter);
    let window = Rect::new(0, 0, width, height);
    let header = window.split_top(theme::header_band(scale)).0;
    let status = window
        .split_bottom(p(chart.status_bar).min(height - header.h))
        .1;
    let rail = p(chart.rail).min(width / crate::numbers::HALVES);
    let rails_height = (status.y - header.bottom()).max(0);
    let left_rail = Rect::new(0, header.bottom(), rail, rails_height);
    let right_rail = Rect::new(width - rail, header.bottom(), rail, rails_height);
    // The panels start right under the band of the header (its own air under its line is their
    // room), and keep a gutter from the status bar.
    let padding = p(chart.columns_padding).min(rails_height / crate::numbers::QUARTERS);
    let top = header.bottom();
    let bottom = status.y - padding;
    let middle_height = (bottom - top).max(0);
    let (inner_left, inner_right) = (left_rail.right(), right_rail.x);
    let room = (inner_right - inner_left).max(0);
    let least = p(chart.min_document_points);
    let column = |points: f64| p(points.max(chart.column_least));
    // The right column first, then the left one, each when the document keeps its least width.
    let right_open = open(PanelZone::RightTop) || open(PanelZone::RightBottom);
    let right_width = column(sizes.right);
    let right_shown = right_open && room >= right_width + gutter + least;
    let right_taken = if right_shown { right_width + gutter } else { 0 };
    let left_width = column(sizes.left);
    let left_open = open(PanelZone::Left) || open(PanelZone::LeftBottom);
    let left_shown = left_open && room >= right_taken + left_width + gutter + least;
    let right_x = inner_right - right_width;
    // The low band: its start (the files, the library) under the left column and the document
    // alone, the right column going down to the bottom; its end open (the log, the problems, the
    // history), the band takes the whole width, its start and its end side by side, and the right
    // column stops above it.
    // Each end of the band has two halves side by side, its first on the left.
    let start_halves = (open(PanelZone::LowStart), open(PanelZone::LowStartSecond));
    let end_halves = (open(PanelZone::LowEnd), open(PanelZone::LowEndSecond));
    let (start_open, end_open) = (
        start_halves.0 || start_halves.1,
        end_halves.0 || end_halves.1,
    );
    let low_height =
        p(sizes.low.max(chart.column_least)).min(middle_height / crate::numbers::HALVES);
    let band_y = bottom - low_height;
    let right_height = if end_open {
        (band_y - gutter - top).max(0)
    } else {
        middle_height
    };
    // A column shown: its two halves, stacked when both are open, else the one open whole.
    let halves = |whole: Rect, (top_open, bottom_open): (bool, bool), split: f64| match (
        top_open,
        bottom_open,
    ) {
        (true, true) => {
            let (least, most) = chart.split_range;
            let first = ((whole.h - gutter) as f64 * split.clamp(least, most)) as i64;
            let (top, rest) = whole.split_top(first);
            let (_, bottom) = rest.split_top(gutter);
            (Some(top), Some(bottom))
        }
        (true, false) => (Some(whole), None),
        _ => (None, Some(whole)),
    };
    let (right_top, right_bottom) = if right_shown {
        let whole = Rect::new(right_x, top, right_width, right_height);
        let opened = (open(PanelZone::RightTop), open(PanelZone::RightBottom));
        halves(whole, opened, sizes.split)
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
    let (start, end) = band.map_or((None, None), |band| {
        side_by_side(band, (start_open, end_open), sizes.low_split, gutter)
    });
    let (low_start, low_start_second) = start.map_or((None, None), |start| {
        side_by_side(start, start_halves, sizes.start_split, gutter)
    });
    let (low_end, low_end_second) = end.map_or((None, None), |end| {
        side_by_side(end, end_halves, sizes.end_split, gutter)
    });
    let upper_bottom = band.map_or(bottom, |band| band.y - gutter);
    let upper_height = (upper_bottom - top).max(0);
    let (left, left_bottom) = if left_shown {
        let whole = Rect::new(inner_left, top, left_width, upper_height);
        let opened = (open(PanelZone::Left), open(PanelZone::LeftBottom));
        halves(whole, opened, sizes.left_split)
    } else {
        (None, None)
    };
    let document_x = left
        .or(left_bottom)
        .map_or(inner_left, |column| column.right() + gutter);
    let document = Rect::new(
        document_x,
        top,
        (centre_right - document_x).max(0),
        upper_height,
    );
    let tab = p(chart.tab).min(document.h);
    let view = document.split_top(tab).1;
    Zones {
        header,
        status,
        left_rail,
        right_rail,
        left,
        left_bottom,
        right_top,
        right_bottom,
        low_start,
        low_start_second,
        low_end,
        low_end_second,
        document,
        view,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_zone_a_carried_panel_would_open_in_is_the_one_aimed_at_for_each_of_the_eight() {
        let editor = Editor::new(crate::history::DEPTH);
        let size = ((1440, 900), 1.0);
        // The palette, open on the left, carried to each zone in turn.
        for zone in PanelZone::ALL {
            let veil = arrival(size, &editor, PanelId::Palette, zone);
            let Some(veil) = veil else {
                panic!("{zone:?}: no room");
            };
            // The place it would take: the zone of the layout with the palette moved there open.
            let mut moved = Editor::new(crate::history::DEPTH);
            moved
                .kept_mut(crate::command::Writ::for_tests())
                .layout
                .place(PanelId::Palette, zone, 0);
            moved.set_open(crate::command::Writ::for_tests(), PanelId::Palette, true);
            let zones = arrange(size.0, 1.0, &moved, moved.kept().layout.sizes);
            assert_eq!(Some(veil), zones.of(zone), "{zone:?}");
            assert_eq!(zones.zone_at(veil.centre()), Some(zone), "{zone:?}");
        }
        // To the left column's second half, the column holding nothing else open: it takes the
        // column whole, as it would.
        let whole = arrival(size, &editor, PanelId::Palette, PanelZone::LeftBottom);
        let now = arrange(size.0, 1.0, &editor, editor.kept().layout.sizes);
        assert_eq!(
            whole.map(|rect| (rect.y, rect.h)),
            now.left.map(|rect| (rect.y, rect.h))
        );
        // The generation carried under the palette open: the column in two halves, the second.
        let mut both = Editor::new(crate::history::DEPTH);
        both.set_open(crate::command::Writ::for_tests(), PanelId::Palette, true);
        let half = arrival(size, &both, PanelId::Generation, PanelZone::LeftBottom);
        let column = now.left.unwrap_or_default();
        assert!(half.is_some_and(|rect| rect.y > column.y && rect.bottom() == column.bottom()));
    }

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
                let zones = arrange(size, scale, &editor, Sizes::opening());
                assert_eq!(zones.check(size.0, size.1), Ok(()), "{size:?}");
            }
            let size = ((1600.0 * scale) as u32, (1000.0 * scale) as u32);
            let zones = arrange(size, scale, &editor, Sizes::opening());
            let (Some(palette), Some(tree), Some(low)) =
                (zones.left, zones.right_top, zones.low_start)
            else {
                panic!("the panels of the opening");
            };
            assert!(zones.document.w > palette.w.max(tree.w));
            assert_eq!(low.x, palette.x, "the low zone under the left column");
            assert_eq!(
                low.right(),
                zones.document.right(),
                "and under the document"
            );
            assert_eq!(zones.right_bottom.map(|rect| rect.x), Some(tree.x));
        }
    }

    #[test]
    fn a_panel_moved_under_the_left_column_s_first_shares_the_column_in_two_halves() {
        let mut editor = Editor::new(crate::history::DEPTH);
        editor
            .kept_mut(crate::command::Writ::for_tests())
            .layout
            .place(PanelId::Files, PanelZone::LeftBottom, 0);
        editor.set_open(crate::command::Writ::for_tests(), PanelId::Files, true);
        let zones = arrange((1440, 900), 1.0, &editor, Sizes::opening());
        let (Some(first), Some(second)) = (zones.left, zones.left_bottom) else {
            panic!("the two halves of the left column");
        };
        assert_eq!((first.x, first.w), (second.x, second.w));
        assert_eq!(second.y - first.bottom(), 6, "a gutter between them");
        assert!((first.h - second.h).abs() <= 1, "two halves");
        assert_eq!(zones.low_start, None, "the files left the low band");
        assert_eq!(zones.document.x, first.right() + 6);
        assert_eq!(zones.check(1440, 900), Ok(()));
        // The palette closed: the files take the column whole.
        editor.set_open(crate::command::Writ::for_tests(), PanelId::Palette, false);
        let zones = arrange((1440, 900), 1.0, &editor, Sizes::opening());
        assert_eq!(zones.left, None);
        assert_eq!(zones.left_bottom.map(|rect| rect.y), Some(first.y));
    }

    #[test]
    fn each_end_of_the_low_band_shows_its_two_halves_side_by_side_its_first_on_the_left() {
        let mut editor = Editor::new(crate::history::DEPTH);
        editor
            .kept_mut(crate::command::Writ::for_tests())
            .layout
            .place(PanelId::Library, PanelZone::LowStartSecond, 0);
        editor.set_open(crate::command::Writ::for_tests(), PanelId::Library, true);
        let zones = arrange((1440, 900), 1.0, &editor, Sizes::opening());
        let (Some(files), Some(library)) = (zones.low_start, zones.low_start_second) else {
            panic!("the two halves of the start of the low band");
        };
        // Side by side on one line, a gutter between them, as wide as the start alone was.
        assert_eq!((files.y, files.h), (library.y, library.h));
        assert_eq!(library.x - files.right(), 6);
        assert!((files.w - library.w).abs() <= 1, "two halves");
        assert_eq!(
            (files.x, library.right()),
            (48, zones.document.right()),
            "under the left column and the document"
        );
        assert_eq!(
            zones.low_start_whole().map(|rect| rect.w),
            Some(library.right() - 48)
        );
        assert_eq!(zones.check(1440, 900), Ok(()));
        // The end of the band in its two halves too: the band the whole width, in four.
        editor
            .kept_mut(crate::command::Writ::for_tests())
            .layout
            .place(PanelId::History, PanelZone::LowEndSecond, 0);
        editor.set_open(crate::command::Writ::for_tests(), PanelId::Log, true);
        editor.set_open(crate::command::Writ::for_tests(), PanelId::History, true);
        let sizes = Sizes {
            start_split: 0.3,
            ..Sizes::opening()
        };
        let zones = arrange((1440, 900), 1.0, &editor, sizes);
        let halves = [
            zones.low_start,
            zones.low_start_second,
            zones.low_end,
            zones.low_end_second,
        ];
        let [Some(first), Some(second), Some(third), Some(fourth)] = halves else {
            panic!("four halves: {halves:?}");
        };
        assert_eq!((first.x, fourth.right()), (48, 1392), "the whole width");
        for (left, right) in [(first, second), (second, third), (third, fourth)] {
            assert_eq!(right.x - left.right(), 6, "{left:?} {right:?}");
        }
        let start = zones.low_start_whole().unwrap_or_default();
        assert_eq!(first.w, ((start.w - 6) as f64 * 0.3) as i64);
        assert!((third.w - fourth.w).abs() <= 1);
        assert_eq!(zones.check(1440, 900), Ok(()));
        // The first half of an end closed: its second takes the end whole.
        editor.set_open(crate::command::Writ::for_tests(), PanelId::Files, false);
        let zones = arrange((1440, 900), 1.0, &editor, sizes);
        assert_eq!(zones.low_start, None);
        assert_eq!(zones.low_start_second, Some(start));
    }

    /// The band of the header and the head of the main window drawn in it have one height at every
    /// scale, fractional ones too: red if the band is written apart from the head (it lost a
    /// pixel where the room around the line was odd, and the head overlapped what is under it).
    #[test]
    fn the_band_of_the_header_is_as_high_as_the_head_of_the_window() {
        for scale in [1.0, 1.25, 1.5, 1.75, 2.0, 2.5] {
            let look = crate::test_kit::look(scale);
            assert_eq!(
                theme::header_band(scale),
                t3dd_controls::widgets::WindowHead::MAIN.height(&look),
                "at {scale}"
            );
        }
    }

    #[test]
    fn the_panels_the_rails_and_the_document_start_right_under_the_band_of_the_header() {
        let editor = Editor::new(crate::history::DEPTH);
        for scale in [1.0, 2.0] {
            let size = ((1440.0 * scale) as u32, (900.0 * scale) as u32);
            let zones = arrange(size, scale, &editor, Sizes::opening());
            let under = zones.header.bottom();
            // The band of the header is the head of the main window, whole.
            assert_eq!(under, theme::header_band(scale));
            for top in [
                zones.left.map(|rect| rect.y),
                zones.right_top.map(|rect| rect.y),
                Some(zones.document.y),
                Some(zones.left_rail.y),
                Some(zones.right_rail.y),
            ] {
                assert_eq!(top, Some(under), "at {scale}");
            }
        }
    }

    #[test]
    fn a_closed_panel_gives_its_room() {
        let mut editor = Editor::new(crate::history::DEPTH);
        editor.kept_mut(crate::command::Writ::for_tests()).panels[PanelId::Palette.index()] = false;
        editor.kept_mut(crate::command::Writ::for_tests()).panels[PanelId::Files.index()] = false;
        let zones = arrange((3200, 2000), 2.0, &editor, Sizes::opening());
        assert_eq!(zones.left, None);
        assert_eq!(zones.low_start, None);
        assert_eq!(zones.document.x, zones.left_rail.right());
        let padding = px(theme::chart().columns_padding, 2.0);
        assert_eq!(zones.document.bottom(), zones.status.y - padding);
        editor.kept_mut(crate::command::Writ::for_tests()).panels[PanelId::SceneTree.index()] =
            false;
        let zones = arrange((3200, 2000), 2.0, &editor, Sizes::opening());
        assert_eq!(zones.right_top, None);
        assert_eq!(
            zones.right_bottom.map(|rect| rect.h),
            Some(zones.left_rail.h - padding),
            "one half alone takes the column"
        );
    }

    #[test]
    fn the_log_opened_takes_the_whole_width_of_the_low_band_its_half_and_the_right_column_stops_above()
     {
        // The web editor's window of 1440 by 900, at one pixel to the point.
        let mut editor = Editor::new(crate::history::DEPTH);
        let zones = arrange((1440, 900), 1.0, &editor, Sizes::opening());
        let (Some(palette), Some(low), Some(tree), Some(properties)) = (
            zones.left,
            zones.low_start,
            zones.right_top,
            zones.right_bottom,
        ) else {
            panic!("the panels of the opening");
        };
        // By default: the files under the left column and the document alone, 240 high; the
        // right column, 460 wide, down to the bottom; a gutter of 6 between the panels and over
        // the status bar; the header 40 high (6 of air over and under its line of 28), the panels
        // right under it.
        assert_eq!((palette.x, palette.y, palette.w), (48, 40, 320));
        assert_eq!(
            (low.x, low.right(), low.h),
            (48, zones.document.right(), 240)
        );
        assert_eq!((tree.x, tree.w, tree.y), (932, 460, 40));
        assert_eq!(
            properties.bottom(),
            low.bottom(),
            "the right column down to the bottom"
        );
        assert_eq!(low.bottom(), zones.status.y - 6);
        editor.kept_mut(crate::command::Writ::for_tests()).panels[PanelId::Problems.index()] = true;
        let zones = arrange((1440, 900), 1.0, &editor, Sizes::opening());
        let (Some(low), Some(log), Some(properties)) =
            (zones.low_start, zones.low_end, zones.right_bottom)
        else {
            panic!("the files and the problems");
        };
        assert_eq!((low.x, log.right()), (48, 1392), "the whole width");
        assert_eq!(log.x - low.right(), 6);
        assert!((low.w - log.w).abs() <= 1, "two halves");
        assert_eq!(
            properties.bottom() + 6,
            low.y,
            "the right column stops above the band"
        );
        // The handle between the two halves moved: the files take the share it left them.
        let sizes = Sizes {
            low_split: 0.3,
            ..Sizes::opening()
        };
        let zones = arrange((1440, 900), 1.0, &editor, sizes);
        let (Some(low), Some(log)) = (zones.low_start, zones.low_end) else {
            panic!("the files and the problems");
        };
        assert_eq!(low.w, ((1392 - 48 - 6) as f64 * 0.3) as i64);
        assert_eq!((log.x - low.right(), log.right()), (6, 1392));
    }
}
