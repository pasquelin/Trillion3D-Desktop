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
