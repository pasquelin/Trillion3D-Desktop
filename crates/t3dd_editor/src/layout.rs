//! Where each panel lies (the panels of the rail move by drag and drop, and the place chosen is
//! kept): the zone it takes (a half of a column, or of the low band), its rank among the icons
//! of that zone on its rail, whether its icon is on the rail at all, and the sizes of the
//! zones. Moved by a drag of its icon, by its menu or by a command; put back as at the opening
//! by one command.

use t3dd_math::Rect;

use crate::editor::Sizes;
use crate::readout::ReadoutMode;
use crate::session::{PANEL_COUNT, PanelId, PanelZone};

/// Where the panels lie.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Layout {
    /// The zone of each panel, by [`PanelId::rank`].
    zones: [PanelZone; PANEL_COUNT],
    /// Every panel, in the order its rail shows the icons of its zone.
    order: [PanelId; PANEL_COUNT],
    /// Whether the icon of each panel is on its rail, by [`PanelId::rank`]: one taken off is
    /// found again by the menu Window.
    railed: [bool; PANEL_COUNT],
    /// The sizes of the zones.
    pub(crate) sizes: Sizes,
    /// The window of its own each panel detached shows in, by [`PanelId::rank`]: it keeps its
    /// zone and its rank, where it comes back.
    windows: [Option<Rect>; PANEL_COUNT],
}

/// Where the outer corner of a window goes for its content to lie at the corner of `frame` (where
/// a window lies on the screens and its size, in points: the left and the top of its content, its
/// width and its height), the window's content lying now at `inner` and its outer corner at
/// `outer`: the system places a window by its outer corner, which its bar of title may stand above
/// its content.
pub(crate) fn outer_corner(frame: Rect, inner: (f64, f64), outer: (f64, f64)) -> (f64, f64) {
    (
        frame.left - (inner.0 - outer.0),
        frame.top - (inner.1 - outer.1),
    )
}

/// `frame` brought onto the screens `screens` (each a frame): one that shows less than `least`
/// points of width or of height on every screen goes onto the first, as near its place as it fits
/// there, no larger than it. None, it stays.
pub(crate) fn on_screens(frame: Rect, screens: &[Rect], least: f64) -> Rect {
    let shows = |screen: &Rect| {
        let across = frame.right().min(screen.right()) - frame.left.max(screen.left);
        let down = frame.bottom().min(screen.bottom()) - frame.top.max(screen.top);
        across >= least.min(frame.width) && down >= least.min(frame.height)
    };
    let Some(first) = screens.first() else {
        return frame;
    };
    if screens.iter().any(shows) {
        return frame;
    }
    let width = frame.width.min(first.width);
    let height = frame.height.min(first.height);
    Rect {
        left: within(frame.left, first.left, first.right() - width),
        top: within(frame.top, first.top, first.bottom() - height),
        width,
        height,
    }
}

/// `value` brought between `low` and `high`, `low` winning should the two cross: a frame as wide
/// as its screen may find its last place a hair before its first, the sum rounded.
fn within(value: f64, low: f64, high: f64) -> f64 {
    value.min(high).max(low)
}

/// The panels in the order of the rails at the opening: the left column's, the right column's,
/// then the low band's.
const OPENING_ORDER: [PanelId; PANEL_COUNT] = [
    PanelId::Palette,
    PanelId::Generation,
    PanelId::SceneTree,
    PanelId::Properties,
    PanelId::Quality,
    PanelId::GameSetup,
    PanelId::Debug,
    PanelId::Files,
    PanelId::Library,
    PanelId::Log,
    PanelId::Problems,
    PanelId::History,
];

/// Fixed (format): the panels made after the files of the same version were first written: a file
/// without one is read, the panel taking its place of the opening, closed.
const MADE_LATER: [PanelId; 1] = [PanelId::Debug];

impl Layout {
    /// The layout at the opening: each panel in its home zone, on its rail.
    pub(crate) fn opening() -> Self {
        let mut zones = [PanelZone::Left; PANEL_COUNT];
        let mut index = 0;
        while index < PANEL_COUNT {
            zones[index] = PanelId::ALL[index].home();
            index += 1;
        }
        Self {
            zones,
            order: OPENING_ORDER,
            railed: [true; PANEL_COUNT],
            sizes: Sizes::opening(),
            windows: [None; PANEL_COUNT],
        }
    }

    /// The window `panel` shows in, if it is detached.
    pub(crate) fn window(&self, panel: PanelId) -> Option<Rect> {
        self.windows[panel.rank()]
    }

    /// Detaches `panel` into a window at `frame`, or moves the window it shows in; its icon
    /// stays on its rail, where it comes back.
    pub(crate) fn detach(&mut self, panel: PanelId, frame: Rect) {
        self.windows[panel.rank()] = Some(frame);
        self.railed[panel.rank()] = true;
    }

    /// Puts `panel` back in its zone: its window closes.
    pub(crate) fn attach(&mut self, panel: PanelId) {
        self.windows[panel.rank()] = None;
    }

    /// The zone of `panel`.
    pub(crate) fn zone(&self, panel: PanelId) -> PanelZone {
        self.zones[panel.rank()]
    }

    /// Whether the icon of `panel` is on its rail.
    pub(crate) fn railed(&self, panel: PanelId) -> bool {
        self.railed[panel.rank()]
    }

    /// The panels whose icons stand in `zone` on its rail, in their order, but `left_out`.
    pub(crate) fn railed_in(
        &self,
        zone: PanelZone,
        left_out: Option<PanelId>,
    ) -> impl Iterator<Item = PanelId> + '_ {
        self.order.into_iter().filter(move |panel| {
            Some(*panel) != left_out && self.railed(*panel) && self.zone(*panel) == zone
        })
    }

    /// Moves `panel` to `zone`, its icon on the rail at `rank` among the icons already there
    /// (past the last: last).
    pub(crate) fn place(&mut self, panel: PanelId, zone: PanelZone, rank: usize) {
        let from = self
            .order
            .iter()
            .position(|one| *one == panel)
            .unwrap_or_default();
        // Out of the order, the others closing up behind it.
        self.order.copy_within(from + 1.., from);
        let others = PANEL_COUNT - 1;
        // Before the icon of the zone at `rank`, else after its last, else at the end.
        let mut seen = 0;
        let mut at = None;
        let mut after_last = None;
        for (place, one) in self.order[..others].iter().enumerate() {
            if self.railed(*one) && self.zone(*one) == zone {
                if seen == rank {
                    at = Some(place);
                    break;
                }
                seen += 1;
                after_last = Some(place + 1);
            }
        }
        let at = at.or(after_last).unwrap_or(others);
        self.order.copy_within(at..others, at + 1);
        self.order[at] = panel;
        self.zones[panel.rank()] = zone;
        self.railed[panel.rank()] = true;
        self.windows[panel.rank()] = None;
    }

    /// Puts the icon of `panel` on its rail, or takes it off (a panel detached comes back in its
    /// zone first).
    pub(crate) fn set_railed(&mut self, panel: PanelId, on: bool) {
        self.railed[panel.rank()] = on;
        if !on {
            self.attach(panel);
        }
    }
}

/// The first word of the file of the layout: what it is. Its version follows it on the line.
const FILE_KIND: &str = "trillion3d-editor-layout";

/// Fixed (format): the version of the writing of the file of the layout. A file of another version
/// is refused, never read through old words: version 3 named the panels `scene_tree`, `properties`
/// and `game_setup`.
const FILE_VERSION: u32 = 3;

/// Fixed (format): the largest side of a tile the file of the layout says, in points: that of the
/// setting `controls.look.tile`.
const TILE_SIDE_MOST: f64 = 1_024.0;

/// The name of the file of the layout, in the folder of the person's preferences of the program.
pub(crate) const FILE_NAME: &str = "layout.txt";

/// Where the system keeps the files each program writes for the person, from the person's home.
pub(crate) const PREFERENCES_FOLDER: &str = "Library/Application Support";

/// The ways of looking the file of the layout keeps beside the panels: how the readout of the header
/// counts, what the log shows, how the file browser shows its files.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(crate) struct Ways {
    pub(crate) readout: ReadoutMode,
    /// The levels and the subjects the log shows, a bit each; none set shows them all.
    pub(crate) log: (u32, u32),
    /// Whether the files show in a grid of tiles, and the side of its tiles, in points (0: the
    /// chart's).
    pub(crate) files: (bool, f64),
}

impl Ways {
    /// Those `kept` holds.
    pub(crate) fn of(kept: &crate::session::Kept) -> Self {
        Self {
            readout: kept.readout,
            log: (kept.log_levels, kept.log_topics),
            files: (kept.files_grid, kept.files_tile),
        }
    }

    /// Gives them back to `kept`.
    pub(crate) fn restore(self, kept: &mut crate::session::Kept) {
        kept.readout = self.readout;
        (kept.log_levels, kept.log_topics) = self.log;
        (kept.files_grid, kept.files_tile) = self.files;
    }
}

/// The words of `layout` and of the panels `open` in the file of the layout: its head, a line a
/// panel in the order of the rails (its name, its zone, on its rail or not, open or not), the
/// sizes of the zones, then a line a panel detached (its name, its window's place and size), then
/// a line a way of looking (`ways`).
pub(crate) fn written(layout: &Layout, open: &[bool; PANEL_COUNT], ways: &Ways) -> String {
    use std::fmt::Write as _;
    let mut out = String::new();
    let _ = writeln!(out, "{FILE_KIND} {FILE_VERSION}");
    let flag = |on: bool| u8::from(on);
    for panel in layout.order {
        let zone = PanelZone::NAMES[layout.zone(panel).rank()];
        let _ = writeln!(
            out,
            "panel {} {zone} {} {}",
            PanelId::NAMES[panel.rank()],
            flag(layout.railed(panel)),
            flag(open[panel.rank()]),
        );
    }
    let sizes = layout.sizes;
    let _ = writeln!(
        out,
        "sizes {} {} {} {} {} {} {} {}",
        sizes.left,
        sizes.right,
        sizes.low,
        sizes.split,
        sizes.low_split,
        sizes.left_split,
        sizes.start_split,
        sizes.end_split
    );
    for panel in PanelId::ALL {
        if let Some(frame) = layout.window(panel) {
            let _ = writeln!(
                out,
                "window {} {} {} {} {}",
                PanelId::NAMES[panel.rank()],
                frame.left,
                frame.top,
                frame.width,
                frame.height
            );
        }
    }
    let _ = writeln!(out, "readout {}", ways.readout.name());
    let _ = writeln!(out, "log {} {}", ways.log.0, ways.log.1);
    let _ = writeln!(out, "files {} {}", flag(ways.files.0), ways.files.1);
    out
}

/// What the file of the layout keeps: where the panels lie, those open, the ways of looking.
pub(crate) type Kept = (Layout, [bool; PANEL_COUNT], Ways);

/// The layout, the panels open and the ways of looking the file of the layout `text` says, or what
/// is wrong with it: a head of another version, a panel unknown, missing or twice, a zone unknown, a
/// size not a number, a share out of its range, a way of counting unknown, a filter of the log that
/// is no number, a side of the tiles out of its range. Nothing is half read; a file without a way of
/// looking says the default one.
pub(crate) fn read(text: &str) -> Result<Kept, String> {
    let mut lines = text.lines();
    let head = lines.next().unwrap_or_default();
    let version = head
        .strip_prefix(FILE_KIND)
        .and_then(|rest| rest.strip_prefix(' '))
        .ok_or_else(|| format!("its first line is not « {FILE_KIND} {FILE_VERSION} »"))?;
    if version.parse() != Ok(FILE_VERSION) {
        return Err(format!(
            "it is of version {version}, this editor reads only version {FILE_VERSION}"
        ));
    }
    let mut layout = Layout::opening();
    let mut open = [false; PANEL_COUNT];
    let mut seen = [false; PANEL_COUNT];
    let mut placed = 0;
    let mut sized = false;
    let mut ways = Ways::default();
    let flag = |word: Option<&str>| match word {
        Some("0") => Ok(false),
        Some("1") => Ok(true),
        _ => Err("a switch is neither 0 nor 1".to_owned()),
    };
    for line in lines {
        let mut words = line.split_whitespace();
        match words.next() {
            Some("panel") => {
                let name = words.next().unwrap_or_default();
                let panel = PanelId::named(name).ok_or_else(|| format!("no panel « {name} »"))?;
                let place = words.next().unwrap_or_default();
                let zone = PanelZone::named(place).ok_or_else(|| format!("no zone « {place} »"))?;
                if std::mem::replace(&mut seen[panel.rank()], true) || placed >= PANEL_COUNT {
                    return Err(format!("the panel « {name} » twice"));
                }
                layout.order[placed] = panel;
                placed += 1;
                layout.zones[panel.rank()] = zone;
                layout.railed[panel.rank()] = flag(words.next())?;
                open[panel.rank()] = flag(words.next())?;
            }
            Some("sizes") => {
                let number = |word: Option<&str>| -> Result<f64, String> {
                    word.and_then(|word| word.parse::<f64>().ok())
                        .filter(|value| value.is_finite() && *value > 0.0)
                        .ok_or_else(|| "a size is no number above zero".to_owned())
                };
                let sizes = &mut layout.sizes;
                for size in [
                    &mut sizes.left,
                    &mut sizes.right,
                    &mut sizes.low,
                    &mut sizes.split,
                    &mut sizes.low_split,
                    &mut sizes.left_split,
                ] {
                    *size = number(words.next())?;
                }
                // The halves of the ends of the low band came later: a file without their two
                // shares keeps the opening's.
                if let Some(start) = words.next() {
                    sizes.start_split = number(Some(start))?;
                    sizes.end_split = number(words.next())?;
                }
                let shares = [
                    sizes.split,
                    sizes.low_split,
                    sizes.left_split,
                    sizes.start_split,
                    sizes.end_split,
                ];
                if shares.iter().any(|share| *share >= 1.0) {
                    return Err("a share of a zone is not under one".to_owned());
                }
                sized = true;
            }
            Some("window") => {
                let name = words.next().unwrap_or_default();
                let panel = PanelId::named(name).ok_or_else(|| format!("no panel « {name} »"))?;
                let mut number = || -> Result<f64, String> {
                    words
                        .next()
                        .and_then(|word| word.parse::<f64>().ok())
                        .filter(|value| value.is_finite())
                        .ok_or_else(|| "a place of a window is no number".to_owned())
                };
                let (x, y, width, height) = (number()?, number()?, number()?, number()?);
                if width <= 0.0 || height <= 0.0 {
                    return Err("a window has no size".to_owned());
                }
                if layout.windows[panel.rank()].is_some() {
                    return Err(format!("the window of « {name} » twice"));
                }
                layout.windows[panel.rank()] = Some(Rect {
                    left: x,
                    top: y,
                    width,
                    height,
                });
            }
            Some("readout") => {
                let name = words.next().unwrap_or_default();
                ways.readout = ReadoutMode::named(name)
                    .ok_or_else(|| format!("no way of counting « {name} »"))?;
            }
            Some("log") => {
                let mut bits = || {
                    words
                        .next()
                        .and_then(|word| word.parse::<u32>().ok())
                        .ok_or_else(|| "a filter of the log is no number".to_owned())
                };
                ways.log = (bits()?, bits()?);
            }
            Some("files") => {
                let grid = flag(words.next())?;
                let side = words
                    .next()
                    .and_then(|word| word.parse::<f64>().ok())
                    .filter(|side| (0.0..=TILE_SIDE_MOST).contains(side))
                    .ok_or_else(|| "a side of the tiles out of its range".to_owned())?;
                ways.files = (grid, side);
            }
            Some(other) => return Err(format!("a line of « {other} »")),
            None => {}
        }
    }
    for panel in MADE_LATER {
        if !std::mem::replace(&mut seen[panel.rank()], true) && placed < PANEL_COUNT {
            layout.order[placed] = panel;
            placed += 1;
        }
    }
    if placed != PANEL_COUNT {
        return Err(format!("{placed} panels of {PANEL_COUNT}"));
    }
    if !sized {
        return Err("no sizes".to_owned());
    }
    // The panels of one zone take it in turn: one open at most in each, those in a window of
    // their own aside; a window shows its panel open.
    for zone in PanelZone::ALL {
        let mut opened = PanelId::ALL.into_iter().filter(|panel| {
            layout.zone(*panel) == zone && open[panel.rank()] && layout.window(*panel).is_none()
        });
        if opened.nth(1).is_some() {
            return Err("two panels open in one zone".to_owned());
        }
    }
    if PanelId::ALL
        .into_iter()
        .any(|panel| layout.window(panel).is_some() && !open[panel.rank()])
    {
        return Err("a window of a panel closed".to_owned());
    }
    // A panel taken off its rail is attached first: none of them is in a window of its own.
    if PanelId::ALL
        .into_iter()
        .any(|panel| layout.window(panel).is_some() && !layout.railed(panel))
    {
        return Err("a window of a panel off its rail".to_owned());
    }
    Ok((layout, open, ways))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn railed(layout: &Layout, zone: PanelZone) -> Vec<PanelId> {
        layout.railed_in(zone, None).collect()
    }

    #[test]
    fn a_panel_placed_lands_at_its_rank_in_its_zone_and_leaves_the_other() {
        let mut layout = Layout::opening();
        assert_eq!(
            railed(&layout, PanelZone::RightBottom),
            [
                PanelId::Properties,
                PanelId::Quality,
                PanelId::GameSetup,
                PanelId::Debug
            ]
        );
        layout.place(PanelId::Palette, PanelZone::RightBottom, 1);
        assert_eq!(layout.zone(PanelId::Palette), PanelZone::RightBottom);
        assert_eq!(
            railed(&layout, PanelZone::RightBottom),
            [
                PanelId::Properties,
                PanelId::Palette,
                PanelId::Quality,
                PanelId::GameSetup,
                PanelId::Debug
            ]
        );
        assert_eq!(railed(&layout, PanelZone::Left), [PanelId::Generation]);
        // Past the last: last; first: first; an empty zone takes it alone.
        layout.place(PanelId::Log, PanelZone::RightBottom, 99);
        assert_eq!(
            railed(&layout, PanelZone::RightBottom).last(),
            Some(&PanelId::Log)
        );
        layout.place(PanelId::Log, PanelZone::RightBottom, 0);
        assert_eq!(railed(&layout, PanelZone::RightBottom)[0], PanelId::Log);
        layout.place(PanelId::Files, PanelZone::LeftBottom, 0);
        assert_eq!(railed(&layout, PanelZone::LeftBottom), [PanelId::Files]);
        // Within its own zone: a new rank.
        layout.place(PanelId::GameSetup, PanelZone::RightBottom, 0);
        assert_eq!(
            railed(&layout, PanelZone::RightBottom)[0],
            PanelId::GameSetup
        );
        assert_eq!(railed(&layout, PanelZone::RightBottom).len(), 6);
    }

    /// A layout kept before the panel of the debugging was made shows its icon on the rail all the same,
    /// after the others of its column, as a new layout does, and each panel has a sign of its own. Fault
    /// to see failing: an icon missing until the layout is made again, or that of the effects.
    #[test]
    fn the_debugging_has_its_icon_on_a_new_layout_and_on_one_kept_before_it() {
        let opening = Layout::opening();
        let text = written(&opening, &[false; PANEL_COUNT], &Ways::default());
        let name = PanelId::NAMES[PanelId::Debug.rank()];
        let older: String = text
            .lines()
            .filter(|line| !line.split_whitespace().any(|word| word == name))
            .flat_map(|line| [line, "\n"])
            .collect();
        assert_ne!(older, text, "{text}");
        let kept = match read(&older) {
            Ok((layout, ..)) => layout,
            Err(why) => panic!("an older layout is read: {why}"),
        };
        for layout in [&opening, &kept] {
            assert_eq!(
                railed(layout, PanelZone::RightBottom).last(),
                Some(&PanelId::Debug)
            );
        }
        let icon = crate::shell::panel_icon;
        for panel in PanelId::ALL {
            assert!(
                PanelId::ALL
                    .iter()
                    .all(|other| *other == panel || icon(*other) != icon(panel)),
                "{panel:?}"
            );
        }
        assert_eq!(icon(PanelId::Debug), t3dd_controls::icons::Icon::Bug);
    }

    #[test]
    fn a_panel_taken_off_its_rail_keeps_its_zone_and_comes_back_at_its_place() {
        let mut layout = Layout::opening();
        layout.set_railed(PanelId::Quality, false);
        assert!(!layout.railed(PanelId::Quality));
        assert_eq!(
            railed(&layout, PanelZone::RightBottom),
            [PanelId::Properties, PanelId::GameSetup, PanelId::Debug]
        );
        assert_eq!(layout.zone(PanelId::Quality), PanelZone::RightBottom);
        layout.set_railed(PanelId::Quality, true);
        assert_eq!(layout, Layout::opening());
    }

    #[test]
    fn the_layout_written_is_read_back_whole_and_a_file_wrong_or_old_is_refused() {
        let mut layout = Layout::opening();
        layout.place(PanelId::Log, PanelZone::LeftBottom, 0);
        layout.place(PanelId::Quality, PanelZone::RightTop, 0);
        layout.set_railed(PanelId::History, false);
        layout.place(PanelId::Problems, PanelZone::LowEndSecond, 0);
        layout.place(PanelId::Library, PanelZone::LowStartSecond, 0);
        layout.sizes.left = 412.5;
        layout.sizes.left_split = 0.3;
        layout.sizes.end_split = 0.25;
        // The properties in a window of their own, the game setup open in their zone meanwhile.
        let frame = Rect {
            left: -1200.5,
            top: 40.0,
            width: 360.0,
            height: 520.25,
        };
        layout.detach(PanelId::Properties, frame);
        let mut open = crate::session::OPENING_PANELS;
        open[PanelId::Log.rank()] = true;
        open[PanelId::GameSetup.rank()] = true;
        let ways = Ways {
            readout: ReadoutMode::Period,
            log: (6, 1),
            files: (true, 96.5),
        };
        let text = written(&layout, &open, &ways);
        assert!(
            text.contains("\nwindow properties -1200.5 40 360 520.25\n"),
            "{text}"
        );
        assert_eq!(read(&text), Ok((layout, open, ways)));
        assert!(
            text.contains("\npanel problems low-end-second 1 0\n"),
            "{text}"
        );
        // A file written before the halves of the low band: their shares are the opening's; one
        // share of the two alone is refused.
        let before = text.replace(" 0.5 0.25\n", "\n");
        let mut halves = layout;
        halves.sizes.end_split = Sizes::opening().end_split;
        assert_eq!(read(&before), Ok((halves, open, ways)));
        assert!(read(&text.replace(" 0.5 0.25\n", " 0.5\n")).is_err());
        // The way of counting of the readout kept; a file without it says the default; one
        // unknown is refused.
        let without = text.replace("readout period\n", "");
        let counted = |readout| Ways { readout, ..ways };
        assert_eq!(
            read(&without),
            Ok((layout, open, counted(ReadoutMode::Image)))
        );
        assert!(
            read(&text.replace("readout period", "readout smooth")).is_err(),
            "a way of counting unknown"
        );
        // What the log and the files show, kept; a file written before them says the default ones.
        let before = text.replace("log 6 1\n", "").replace("files 1 96.5\n", "");
        let read_before = read(&before).map(|(_, _, ways)| (ways.log, ways.files));
        assert_eq!(read_before, Ok(((0, 0), (false, 0.0))));
        assert!(read(&text.replace("log 6 1", "log 6")).is_err());
        assert!(read(&text.replace("files 1 96.5", "files 1 9000")).is_err());
        // Another version, a panel missing, a zone unknown, a share too large, two open in one
        // zone, a window twice or of a panel closed or with no size: refused, nothing half read.
        assert!(
            read(&format!("{text}window properties 0 0 10 10\n")).is_err(),
            "a window twice"
        );
        let flat = text.replace(" 360 520.25", " 360 0");
        assert!(read(&flat).is_err(), "a window with no size");
        let mut closed = open;
        closed[PanelId::Properties.rank()] = false;
        assert!(
            read(&written(&layout, &closed, &Ways::default())).is_err(),
            "a window of a panel closed"
        );
        // A panel off its rail is never in a window of its own: its icon and the menu would not
        // agree.
        let off_rail: String = text
            .lines()
            .map(|line| match line.strip_prefix("panel properties ") {
                Some(rest) => format!("panel properties {}\n", rest.replace(" 1 1", " 0 1")),
                None => format!("{line}\n"),
            })
            .collect();
        assert_ne!(off_rail, text);
        assert!(read(&off_rail).is_err(), "a window of a panel off its rail");
        let old = text.replacen("layout 3", "layout 2", 1);
        assert_eq!(
            read(&old),
            Err("it is of version 2, this editor reads only version 3".to_owned()),
            "another version, named"
        );
        assert!(
            read(&text.replacen("layout 3", "layout", 1)).is_err(),
            "no version"
        );
        let missing: String = text
            .lines()
            .filter(|line| !line.starts_with("panel history"))
            .map(|line| format!("{line}\n"))
            .collect();
        assert!(read(&missing).is_err(), "a panel missing");
        assert!(
            read(&text.replace("left-bottom", "middle")).is_err(),
            "a zone unknown"
        );
        assert!(
            read(&text.replace(" 0.3 0.5 0.25\n", " 1.5 0.5 0.25\n")).is_err(),
            "a share too large"
        );
        let both = text.replace(
            "panel generation left-top 1 0",
            "panel generation left-top 1 1",
        );
        assert!(read(&both).is_err(), "two open in one zone");
        assert!(read("not a layout").is_err());
        assert!(read("").is_err());
    }

    #[test]
    fn a_window_moved_by_a_command_puts_its_content_at_the_place_kept_whatever_its_bar() {
        let kept = Rect {
            left: 300.0,
            top: 200.0,
            width: 360.0,
            height: 400.0,
        };
        // A bar of title of 28 points above the content: the outer corner 28 points higher.
        assert_eq!(
            outer_corner(kept, (50.0, 128.0), (50.0, 100.0)),
            (300.0, 172.0)
        );
        // The content under the bar, as the main window's: the corners are one.
        assert_eq!(
            outer_corner(kept, (50.0, 100.0), (50.0, 100.0)),
            (300.0, 200.0)
        );
        // On a screen to the left of the first, a frame of the system around the content.
        assert_eq!(
            outer_corner(kept, (-1499.0, 31.0), (-1500.0, 3.0)),
            (299.0, 172.0)
        );
    }

    #[test]
    fn a_window_off_every_screen_comes_onto_the_first_and_one_on_a_screen_stays() {
        let main = Rect {
            left: 0.0,
            top: 0.0,
            width: 1440.0,
            height: 900.0,
        };
        let beside = Rect {
            left: -1920.0,
            top: -100.0,
            width: 1920.0,
            height: 1080.0,
        };
        let screens = [main, beside];
        let on_beside = Rect {
            left: -800.0,
            top: 200.0,
            width: 400.0,
            height: 300.0,
        };
        assert_eq!(on_screens(on_beside, &screens, 40.0), on_beside);
        // Half out of the main screen but showing enough of it: it stays.
        let half = Rect {
            left: 1300.0,
            ..on_beside
        };
        assert_eq!(on_screens(half, &screens, 40.0), half);
        // The screen it lay on unplugged: onto the first, as near as it fits.
        let gone = Rect {
            left: 3000.0,
            ..on_beside
        };
        assert_eq!(
            on_screens(gone, &screens, 40.0),
            Rect {
                left: 1040.0,
                ..gone
            }
        );
        // Showing a sliver only: brought on whole; larger than the screen: its size.
        let sliver = Rect {
            left: 1420.0,
            ..gone
        };
        assert_eq!(on_screens(sliver, &screens[..1], 40.0).left, 1040.0);
        let huge = Rect {
            left: 5000.0,
            top: 5000.0,
            width: 3000.0,
            height: 2000.0,
        };
        assert_eq!(on_screens(huge, &screens, 40.0), main);
        // No screen known: it stays.
        assert_eq!(on_screens(gone, &[], 40.0), gone);
        // As wide as a screen whose start and width add up rounded, a hair short: onto its start.
        let scaled = Rect {
            left: 2560.0,
            top: 0.0,
            width: 2_090.803_177_119_331_4,
            height: 900.0,
        };
        assert!(scaled.left + scaled.width - scaled.width < scaled.left);
        let wide = Rect {
            left: -5000.0,
            ..scaled
        };
        assert_eq!(on_screens(wide, &[scaled], 40.0), scaled);
    }

    #[test]
    fn a_panel_detached_keeps_its_place_on_its_rail_and_a_move_or_its_icon_taken_off_attaches_it() {
        let mut layout = Layout::opening();
        let frame = Rect {
            left: 10.0,
            top: 20.0,
            width: 300.0,
            height: 400.0,
        };
        layout.detach(PanelId::Quality, frame);
        assert_eq!(layout.window(PanelId::Quality), Some(frame));
        assert_eq!(
            railed(&layout, PanelZone::RightBottom),
            [
                PanelId::Properties,
                PanelId::Quality,
                PanelId::GameSetup,
                PanelId::Debug
            ],
            "its icon stays where it comes back"
        );
        layout.attach(PanelId::Quality);
        assert_eq!(layout, Layout::opening());
        layout.detach(PanelId::Quality, frame);
        layout.place(PanelId::Quality, PanelZone::LowStart, 0);
        assert_eq!(layout.window(PanelId::Quality), None, "moved: attached");
        layout.detach(PanelId::Log, frame);
        layout.set_railed(PanelId::Log, false);
        assert_eq!(layout.window(PanelId::Log), None, "off its rail: attached");
    }
}
