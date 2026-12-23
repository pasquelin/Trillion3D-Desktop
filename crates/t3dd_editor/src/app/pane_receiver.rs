//! What each window other than the main one gives the distributor of the events of a window
//! ([`desk::hear`](crate::desk::hear)): the window of settings, a surface that floats (a list, a
//! menu), a window of the editor, the picker of a colour. Which event plays what is never written
//! here.

use t3dd_controls::widgets;
use t3dd_platform::{KeyModifiers, KeyPlace, LogicalKey, WheelUnit};

use super::{Running, host_of, main_marker, wheel_down, window_drawn};
use crate::command::mods_of;
use crate::config::Config;
use crate::desk::{Listener, give_key};
use crate::editor_windows::EditorWindow;
use crate::input;
use crate::panes::{Grip, Pane};
use crate::surfaces::Owner;

/// The window an event is of, other than the main one and those of a panel, which play theirs as the
/// main one does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Heard {
    /// The window of settings.
    Settings,
    /// The surface of a level open: a list, a menu.
    Surface(widgets::Level),
    /// The window of the editor of that rank.
    Window(usize),
    /// The picker of a colour.
    Picker,
}

/// What receives the events of the window `heard`.
pub(super) struct PaneReceiver<'r> {
    pub(super) running: &'r mut Running,
    pub(super) heard: Heard,
    /// Whether the self-test plays: another application in front must not disturb it, and a window
    /// that is no longer the active one keeps what waits.
    pub(super) played: bool,
}

impl PaneReceiver<'_> {
    fn pane(&mut self) -> Option<&mut Pane> {
        let running = &mut *self.running;
        match self.heard {
            Heard::Settings => running.settings_pane.as_mut(),
            Heard::Surface(level) => running.host(level).pane_mut(),
            Heard::Window(index) => running
                .windows
                .get_mut(index)
                .map(|window| &mut window.pane),
            Heard::Picker => running.picker.as_mut().map(|picker| &mut picker.pane),
        }
    }

    /// The owner of the surface open, for a surface.
    fn owner(&mut self) -> Option<Owner> {
        match self.heard {
            Heard::Surface(level) => self.running.host(level).owner(),
            Heard::Settings | Heard::Window(_) | Heard::Picker => None,
        }
    }
}

impl Listener for PaneReceiver<'_> {
    fn held(&mut self) -> &mut KeyModifiers {
        &mut self.running.modifiers
    }

    fn pointer(&mut self) -> Option<(f64, f64)> {
        self.pane().and_then(|pane| pane.cursor)
    }

    fn moved(&mut self, at: (f64, f64)) -> (f64, f64) {
        if let Heard::Surface(level) = self.heard {
            // Past the margins of its shadow.
            return self.running.host(level).pointer_at(Some(at)).unwrap_or(at);
        }
        if let Some(pane) = self.pane() {
            pane.pointer_moved(at);
        }
        at
    }

    fn grip(&mut self) -> Option<&mut Grip> {
        if matches!(self.heard, Heard::Surface(_)) {
            return None;
        }
        self.pane().map(|pane| &mut pane.grip)
    }

    fn gone(&mut self, mods: widgets::Mods) {
        if let Some(pane) = self.pane() {
            pane.cursor = None;
        }
        // Of the surfaces, a menu of a button alone hears the pointer gone from its window: it
        // closes unless the pointer is on its button or its submenu.
        if !matches!(self.heard, Heard::Surface(_)) || self.owner().is_some_and(Owner::of_button) {
            self.give(widgets::pointer_gone(mods));
        }
    }

    fn give(&mut self, event: widgets::Event<'_>) {
        match self.heard {
            Heard::Settings => {
                self.running.give_settings(event);
            }
            Heard::Surface(level) => self.running.give_surface(level, event),
            Heard::Window(index) => self.running.give_window(index, event),
            Heard::Picker => self.running.give_picker(event),
        }
    }

    fn key(&mut self, logical: &LogicalKey<'_>, code: Option<u16>) {
        if self.heard == Heard::Settings {
            let typed = input::typed_by(logical, self.running.modifiers);
            let place = code.and_then(KeyPlace::of_usage);
            self.running.settings_key(logical, place, typed);
        } else {
            give_key(self, logical);
        }
    }

    fn press_mods(&mut self, point: (f32, f32)) -> widgets::Mods {
        let window = match self.heard {
            Heard::Window(_) => self.pane().map(|pane| pane.id()),
            Heard::Settings | Heard::Surface(_) | Heard::Picker => None,
        };
        match window {
            Some(window) => self.running.press_mods(window, point),
            None => mods_of(self.running.modifiers),
        }
    }

    fn clock(&mut self) -> Option<widgets::Event<'static>> {
        let barred = match self.heard {
            Heard::Settings | Heard::Window(_) => true,
            Heard::Surface(_) => self.owner().is_some_and(Owner::has_bar),
            Heard::Picker => false,
        };
        barred.then(|| self.running.tick())
    }

    fn lingers(&mut self) -> bool {
        let running = &*self.running;
        match self.heard {
            Heard::Settings => running.config.as_ref().is_some_and(Config::bars_linger),
            Heard::Surface(level) => running.surface_lingers(level),
            Heard::Window(index) => running
                .windows
                .get(index)
                .is_some_and(EditorWindow::bars_linger),
            Heard::Picker => false,
        }
    }

    fn scrolled(&mut self) {
        self.running.scrolled();
    }

    fn wheel_down(&mut self, delta: (f64, WheelUnit)) -> Option<f32> {
        let control = match self.heard {
            Heard::Settings | Heard::Window(_) => self.running.inputs.look.control,
            Heard::Surface(level) => {
                // A line is a control of the window it opened from, at its density.
                let control = match self.running.opener_rank(level) {
                    Some(index) => self.running.detached[index].look.control,
                    None => self.running.inputs.look.control,
                };
                let (down, unit) = delta;
                return Some(match unit {
                    WheelUnit::Lines => -down as f32 * control as f32,
                    WheelUnit::Pixels => -down as f32,
                });
            }
            Heard::Picker => return None,
        };
        let scale = self.pane().map_or(1.0, |pane| pane.window.scale_factor());
        Some(wheel_down(
            delta,
            (scale, self.running.wheel_points()),
            control,
        ))
    }

    fn focus_lost(&mut self) {
        match self.heard {
            // A capture that waits ends.
            Heard::Settings if !self.played => self.running.settings_keys_gone(),
            // Nothing stays pressed nor lit.
            Heard::Window(_) if !self.played => self.give(widgets::Event::FocusLost),
            Heard::Picker => self.give(widgets::Event::FocusLost),
            Heard::Settings | Heard::Window(_) | Heard::Surface(_) => {}
        }
    }

    /// The field that held the keys keeps them, all its text selected (18.15).
    fn focus_back(&mut self) {
        let running = &mut *self.running;
        match self.heard {
            Heard::Settings => {
                if let Some(config) = running.config.as_mut() {
                    config.focus_back();
                }
                if let Some(pane) = running.settings_pane.as_mut() {
                    pane.stale = true;
                }
            }
            // A surface never stays the active window: a click on it makes it so, and the focus
            // goes back at once to the window that opened it, which keeps the look of the active
            // window and the keys.
            Heard::Surface(level) => running.give_focus_back(level),
            Heard::Window(index) => {
                if let Some(window) = running.windows.get_mut(index) {
                    window.focus_back();
                }
            }
            Heard::Picker => running.picker_focus_back(),
        }
    }

    fn close(&mut self) {
        match self.heard {
            // As by Escape, a question first when a value waits.
            Heard::Settings => self.running.close_settings_by_system(),
            Heard::Window(index) => self.running.close_window_by_system(index),
            // It keeps its colour.
            Heard::Picker => self.running.close_picker(),
            Heard::Surface(_) => {}
        }
    }

    fn resized(&mut self) {
        if let Some(pane) = self.pane() {
            pane.stale = true;
        }
        if let Heard::Surface(level) = self.heard {
            let running = &mut *self.running;
            host_of(level, &mut running.surface, &mut running.sub_surface).request(&running.gpu);
        } else {
            self.draw();
        }
    }

    /// A failure closes that window alone.
    fn draw(&mut self) {
        let running = &mut *self.running;
        window_drawn(match self.heard {
            Heard::Settings => running.draw_settings(),
            Heard::Surface(level) => running.draw_surface(level),
            Heard::Window(index) => match running.windows.get_mut(index) {
                Some(window) => main_marker().and_then(|main| {
                    window.draw(
                        &mut running.gpu,
                        (&running.text, &running.inputs.look),
                        &running.session.editor.kept().modules,
                        main,
                    )
                }),
                None => Ok(()),
            },
            Heard::Picker => running.draw_picker(),
        });
    }
}
