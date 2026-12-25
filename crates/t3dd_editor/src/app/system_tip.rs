//! The bubbles of help of the system over the windows of the editor
//! (docs/specs/P2-fenetre-carte-graphique-et-affichage/408-fenetre-bulles-du-systeme/001-fenetre-bulles-du-systeme.md).
//!
//! The editor finds the control under the pointer and writes what its bubble says, whoever draws it
//! (`widgets::Tooltip`). With the bubbles of the system, it asks one of the module `system_ui` once its
//! windows are lent ([`SystemTips::serve`]), the one window whose control the pointer is on.

use t3dd_platform::{NativeWindowId, WindowId};
use t3dd_system_ui::SystemUi;

use crate::settings::TooltipHost;
use t3dd_controls::widgets::{Rect, Tooltip};

/// Who draws the bubble of the control under the pointer.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum TipDrawer {
    /// The editor.
    Editor,
    /// The system.
    System,
    /// Nobody.
    Nobody,
}

/// Who draws a bubble with the host `host` (`editor.tooltip.host`), `served` while the module asks those
/// of the system. That of the readout (`readout`), whose curves the system cannot draw, is always the
/// editor's (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/010-editeur-architecture.md §3.3);
/// so are the others while the module that asks the system is off. Where the engine asks none of the
/// system, that choice is said blocked and shows none.
pub(super) fn tip_drawer(host: TooltipHost, readout: bool, served: bool) -> TipDrawer {
    match host {
        TooltipHost::System if readout => TipDrawer::Editor,
        TooltipHost::System if served => TipDrawer::System,
        TooltipHost::System if TooltipHost::SYSTEM_READY => TipDrawer::Editor,
        TooltipHost::System => TipDrawer::Nobody,
        TooltipHost::Own => TipDrawer::Editor,
    }
}

/// What the editor asks of the bubbles of the system.
#[derive(Debug, Default)]
pub(super) struct SystemTips {
    /// The window whose control the pointer is on, and where the control is, in its pixels.
    pub(super) asked: Option<(NativeWindowId, Rect)>,
    /// The window that has a bubble of ours.
    held: Option<WindowId>,
}

impl SystemTips {
    /// Asks of `ui` the bubble `tooltip` says, or takes back the one asked before; `known` names a window
    /// for the module. A window the module does not know yet is asked at the next turn. Nothing asked and
    /// nothing held costs nothing.
    pub(super) fn serve(
        &mut self,
        ui: impl FnOnce() -> Option<std::sync::Arc<SystemUi>>,
        tooltip: &Tooltip,
        known: impl FnOnce(NativeWindowId) -> Option<WindowId>,
    ) {
        let asked = self.asked.filter(|_| tooltip.waits());
        if asked.is_none() && self.held.is_none() {
            return;
        }
        let asked = asked.and_then(|(window, place)| Some((known(window)?, place)));
        let Some(ui) = ui() else {
            self.held = None;
            return;
        };
        let before = self.held.take();
        if let Some(before) = before.filter(|before| asked.is_none_or(|(now, _)| now != *before)) {
            let _ = ui.clear_tip(before);
        }
        if let Some((window, place)) = asked {
            let place = [place.x, place.y, place.w, place.h].map(|part| part as f64);
            let place = t3dd_math::Rect::of(place);
            self.held = ui
                .set_tip(window, place, tooltip.words())
                .is_ok()
                .then_some(window);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::hosted::tests::beside_the_conductor;
    use t3dd_controls::widgets::Tip;

    const SAVE: Rect = Rect::new(40, 80, 120, 24);
    const NATIVE: NativeWindowId = NativeWindowId(1);

    /// A bubble that says `name`, the pointer on `SAVE`.
    fn on_save(name: &str) -> Tooltip {
        let mut tooltip = Tooltip::new();
        tooltip.follow(Some(SAVE), 0);
        tooltip.say(&Tip {
            name,
            shortcut: "",
            explains: "",
        });
        tooltip
    }

    /// The module holds the bubble of the control under the pointer, and no other: taken back as the
    /// pointer leaves it, at a press, as the module knows its window no more. Fault seen failing: the
    /// bubble left at a press.
    #[test]
    fn the_module_holds_the_bubble_under_the_pointer_alone() {
        beside_the_conductor(&[], |_, window| {
            let service = crate::own_header::service;
            let said = || {
                let tips = service().map(|ui| ui.tips()).unwrap_or_default();
                tips.into_iter()
                    .map(|tip| (tip.window, tip.rect_px, tip.text))
                    .collect::<Vec<_>>()
            };
            let place = t3dd_math::Rect::of([40.0, 80.0, 120.0, 24.0]);
            let held = |name: &str| {
                let tip = (window, place, name.to_owned());
                TooltipHost::SYSTEM_READY.then_some(tip).into_iter()
            };
            let mut tips = SystemTips::default();
            let mut tooltip = on_save("Save");
            tips.serve(service, &tooltip, |_| Some(window));
            assert_eq!(said(), [], "no control asked");
            tips.asked = Some((NATIVE, SAVE));
            tips.serve(service, &tooltip, |_| Some(window));
            assert!(said().into_iter().eq(held("Save")), "{:?}", said());
            tips.serve(service, &on_save("Saved"), |_| Some(window));
            assert!(said().into_iter().eq(held("Saved")), "{:?}", said());
            tooltip.put_away();
            tips.serve(service, &tooltip, |_| Some(window));
            assert_eq!(said(), [], "a press");
            let tooltip = on_save("Save");
            for leaves in [true, false] {
                tips.asked = Some((NATIVE, SAVE));
                tips.serve(service, &tooltip, |_| Some(window));
                assert!(said().into_iter().eq(held("Save")), "{:?}", said());
                tips.asked = tips.asked.filter(|_| !leaves);
                tips.serve(service, &tooltip, |_| None);
                assert_eq!(said(), [], "the pointer leaves: {leaves}");
            }
        });
    }
}
