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
}
