//! Where each panel lies (`docs/references/trillion3d-interface.md` §1.3: « les panneaux du rail
//! sont déplaçables par glisser-déposer ; l'emplacement choisi est mémorisé »): the zone it takes
//! (a half of a column, or of the low band), its rank among the icons of that zone on its rail,
//! whether its icon is on the rail at all, and the sizes of the zones. Moved by a drag of its
//! icon, by its menu or by a command; put back as at the opening by one command.

use crate::editor::Sizes;
use crate::session::{PANEL_COUNT, PanelId, PanelZone};

/// Where the panels lie.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Layout {
    /// The zone of each panel, by [`PanelId::index`].
    zones: [PanelZone; PANEL_COUNT],
    /// Every panel, in the order its rail shows the icons of its zone.
    order: [PanelId; PANEL_COUNT],
    /// Whether the icon of each panel is on its rail, by [`PanelId::index`]: one taken off is
    /// found again by the menu Window.
    railed: [bool; PANEL_COUNT],
    /// The sizes of the zones.
    pub(crate) sizes: Sizes,
}

/// The panels in the order of the rails at the opening: the left column's, the right column's,
/// then the low band's.
const OPENING_ORDER: [PanelId; PANEL_COUNT] = [
    PanelId::Palette,
    PanelId::Generation,
    PanelId::SceneTree,
    PanelId::Properties,
    PanelId::Quality,
    PanelId::GameMode,
    PanelId::Files,
    PanelId::Library,
    PanelId::Log,
    PanelId::Problems,
    PanelId::History,
];

impl Layout {
    /// The layout at the opening: each panel in its home zone, on its rail.
    pub(crate) const OPENING: Self = {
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
            sizes: Sizes::OPENING,
        }
    };

    /// The zone of `panel`.
    pub(crate) fn zone(&self, panel: PanelId) -> PanelZone {
        self.zones[panel.index()]
    }

    /// Whether the icon of `panel` is on its rail.
    pub(crate) fn railed(&self, panel: PanelId) -> bool {
        self.railed[panel.index()]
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
        self.zones[panel.index()] = zone;
        self.railed[panel.index()] = true;
    }

    /// Puts the icon of `panel` on its rail, or takes it off.
    pub(crate) fn set_railed(&mut self, panel: PanelId, on: bool) {
        self.railed[panel.index()] = on;
    }
}

/// The first line of the file of the layout: what it is and the version of its writing. A file
/// of another version is not read.
const FILE_HEAD: &str = "trillion3d-editor-layout 1";

/// The name of the file of the layout, in the folder of the person's preferences of the program.
pub(crate) const FILE_NAME: &str = "layout.txt";

/// Where the system keeps the files each program writes for the person, from the person's home.
pub(crate) const PREFERENCES_FOLDER: &str = "Library/Application Support";

/// The words of `layout` and of the panels `open` in the file of the layout: its head, a line a
/// panel in the order of the rails (its name, its zone, on its rail or not, open or not), then
/// the sizes of the zones.
pub(crate) fn written(layout: &Layout, open: &[bool; PANEL_COUNT]) -> String {
    use std::fmt::Write as _;
    let mut out = String::new();
    let _ = writeln!(out, "{FILE_HEAD}");
    for panel in layout.order {
        let zone = PanelZone::NAMES[layout.zone(panel).index()];
        let flag = |on: bool| u8::from(on);
        let _ = writeln!(
            out,
            "panel {} {zone} {} {}",
            PanelId::NAMES[panel.index()],
            flag(layout.railed(panel)),
            flag(open[panel.index()]),
        );
    }
    let sizes = layout.sizes;
    let _ = writeln!(
        out,
        "sizes {} {} {} {} {} {}",
        sizes.left, sizes.right, sizes.low, sizes.split, sizes.low_split, sizes.left_split
    );
    out
}

/// The layout and the panels open the file of the layout `text` says, or what is wrong with it:
/// a head of another version, a panel unknown, missing or twice, a zone unknown, a size not a
/// number, a share out of its range. Nothing is half read.
pub(crate) fn read(text: &str) -> Result<(Layout, [bool; PANEL_COUNT]), String> {
    let mut lines = text.lines();
    if lines.next() != Some(FILE_HEAD) {
        return Err(format!("its first line is not « {FILE_HEAD} »"));
    }
    let mut layout = Layout::OPENING;
    let mut open = [false; PANEL_COUNT];
    let mut seen = [false; PANEL_COUNT];
    let mut placed = 0;
    let mut sized = false;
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
                if std::mem::replace(&mut seen[panel.index()], true) || placed >= PANEL_COUNT {
                    return Err(format!("the panel « {name} » twice"));
                }
                layout.order[placed] = panel;
                placed += 1;
                layout.zones[panel.index()] = zone;
                layout.railed[panel.index()] = flag(words.next())?;
                open[panel.index()] = flag(words.next())?;
            }
            Some("sizes") => {
                let mut number = || -> Result<f64, String> {
                    words
                        .next()
                        .and_then(|word| word.parse::<f64>().ok())
                        .filter(|value| value.is_finite() && *value > 0.0)
                        .ok_or_else(|| "a size is no number above zero".to_owned())
                };
                let sizes = &mut layout.sizes;
                (sizes.left, sizes.right, sizes.low) = (number()?, number()?, number()?);
                (sizes.split, sizes.low_split, sizes.left_split) =
                    (number()?, number()?, number()?);
                if [sizes.split, sizes.low_split, sizes.left_split]
                    .iter()
                    .any(|share| *share >= 1.0)
                {
                    return Err("a share of a zone is not under one".to_owned());
                }
                sized = true;
            }
            Some(other) => return Err(format!("a line of « {other} »")),
            None => {}
        }
    }
    if placed != PANEL_COUNT {
        return Err(format!("{placed} panels of {PANEL_COUNT}"));
    }
    if !sized {
        return Err("no sizes".to_owned());
    }
    // The panels of one zone take it in turn: one open at most in each.
    for zone in PanelZone::ALL {
        let mut opened = PanelId::ALL
            .into_iter()
            .filter(|panel| layout.zone(*panel) == zone && open[panel.index()]);
        if opened.nth(1).is_some() {
            return Err("two panels open in one zone".to_owned());
        }
    }
    Ok((layout, open))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn railed(layout: &Layout, zone: PanelZone) -> Vec<PanelId> {
        layout.railed_in(zone, None).collect()
    }

    #[test]
    fn a_panel_placed_lands_at_its_rank_in_its_zone_and_leaves_the_other() {
        let mut layout = Layout::OPENING;
        assert_eq!(
            railed(&layout, PanelZone::RightBottom),
            [PanelId::Properties, PanelId::Quality, PanelId::GameMode]
        );
        layout.place(PanelId::Palette, PanelZone::RightBottom, 1);
        assert_eq!(layout.zone(PanelId::Palette), PanelZone::RightBottom);
        assert_eq!(
            railed(&layout, PanelZone::RightBottom),
            [
                PanelId::Properties,
                PanelId::Palette,
                PanelId::Quality,
                PanelId::GameMode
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
        layout.place(PanelId::GameMode, PanelZone::RightBottom, 0);
        assert_eq!(
            railed(&layout, PanelZone::RightBottom)[0],
            PanelId::GameMode
        );
        assert_eq!(railed(&layout, PanelZone::RightBottom).len(), 5);
    }

    #[test]
    fn a_panel_taken_off_its_rail_keeps_its_zone_and_comes_back_at_its_place() {
        let mut layout = Layout::OPENING;
        layout.set_railed(PanelId::Quality, false);
        assert!(!layout.railed(PanelId::Quality));
        assert_eq!(
            railed(&layout, PanelZone::RightBottom),
            [PanelId::Properties, PanelId::GameMode]
        );
        assert_eq!(layout.zone(PanelId::Quality), PanelZone::RightBottom);
        layout.set_railed(PanelId::Quality, true);
        assert_eq!(layout, Layout::OPENING);
    }

    #[test]
    fn the_layout_written_is_read_back_whole_and_a_file_wrong_or_old_is_refused() {
        let mut layout = Layout::OPENING;
        layout.place(PanelId::Log, PanelZone::LeftBottom, 0);
        layout.place(PanelId::Quality, PanelZone::RightTop, 0);
        layout.set_railed(PanelId::History, false);
        layout.sizes.left = 412.5;
        layout.sizes.left_split = 0.3;
        let mut open = crate::session::OPENING_PANELS;
        open[PanelId::Log.index()] = true;
        let text = written(&layout, &open);
        assert_eq!(read(&text), Ok((layout, open)));
        // Another version, a panel missing, a zone unknown, a share too large, two open in one
        // zone: refused, nothing half read.
        let old = text.replacen("layout 1", "layout 0", 1);
        assert!(read(&old).is_err(), "another version");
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
            read(&text.replace(" 0.3\n", " 1.5\n")).is_err(),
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
}
