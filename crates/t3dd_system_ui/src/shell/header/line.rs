//! The line of the headers the loop of the windows calls on the main thread: one [`Follow`] per
//! window whose header is ours; what it leaves is said to the other threads only when it changes.

use core::sync::atomic::Ordering;
use std::sync::Arc;

use t3dd_base::Nanos;
use t3dd_math::PAIR_PARTS;
use t3dd_platform::{HeaderLine, HeaderMoment, HeaderPress, HeaderWindow, HeaderWindows, WindowId};

use super::system_buttons::{ButtonsBridge, Follow};
use crate::settings::Values;
use crate::state::{ExitAsked, Shared, SystemButtonsState};

/// What makes the calls to the system for a window.
pub(crate) type BridgeMaker = Box<dyn Fn() -> Box<dyn ButtonsBridge>>;

/// What the line tells of a window, by an event.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Told {
    /// Its buttons, or the band above its header, changed.
    ButtonsChanged,
    /// The exit from its full screen was given up after so many sends.
    ExitGivenUp(u64),
}

/// What tells the other threads, by the events of the module.
pub(crate) type Tell = Box<dyn Fn(WindowId, Told)>;

/// One window followed.
struct Followed {
    id: WindowId,
    follow: Follow,
    pointer_px: Option<[f64; PAIR_PARTS]>,
    said: Option<SystemButtonsState>,
    said_exit: Option<ExitAsked>,
}

/// The line of the headers.
pub(crate) struct ButtonsLine {
    shared: Arc<Shared>,
    make: BridgeMaker,
    tell: Tell,
    windows: Vec<Followed>,
    /// The settings last followed.
    values: Arc<Values>,
    ended: bool,
}

impl ButtonsLine {
    pub(crate) fn new(shared: Arc<Shared>, make: BridgeMaker, tell: Tell) -> Self {
        Self {
            values: shared.values.load_full(),
            shared,
            make,
            tell,
            windows: Vec::new(),
            ended: false,
        }
    }

    /// Gives `act` the window `id`, then says what changed of its buttons.
    fn with<R>(
        &mut self,
        id: WindowId,
        act: impl FnOnce(&mut Followed, &Values) -> R,
    ) -> Option<R> {
        let one = self.windows.iter_mut().find(|one| one.id == id)?;
        let done = act(one, &self.values);
        say(&self.shared, &self.tell, one);
        Some(done)
    }
}

/// Says the buttons and the exit asked of `one` to the other threads, when they changed; the signs
/// apart, which make no event.
fn say(shared: &Shared, tell: &Tell, one: &mut Followed) {
    let state = one.follow.state();
    shared.say_signs(one.id, one.follow.signs_shown());
    if one.said != Some(state) {
        one.said = Some(state);
        shared.say_state(one.id, state);
        tell(one.id, Told::ButtonsChanged);
    }
    let exit = one.follow.exit_asked();
    if one.said_exit != exit {
        one.said_exit = exit;
        shared.say_exit(one.id, exit);
    }
    if let Some(sends) = one.follow.take_given_up() {
        tell(one.id, Told::ExitGivenUp(sends));
    }
}

impl HeaderLine for ButtonsLine {
    fn moment(
        &mut self,
        id: WindowId,
        moment: HeaderMoment,
        window: &dyn HeaderWindow,
        now: Nanos,
    ) {
        let _zone = t3dd_profiling::cpu_zone!("system_ui.header.moment");
        match moment {
            HeaderMoment::Opened if !self.windows.iter().any(|one| one.id == id) => {
                let follow = Follow::new((self.make)(), Arc::clone(&self.shared));
                self.windows.push(Followed {
                    id,
                    follow,
                    pointer_px: None,
                    said: None,
                    said_exit: None,
                });
            }
            HeaderMoment::Closing => {
                let _ended = self.with(id, |one, values| one.follow.end(window, values));
                self.windows.retain(|one| one.id != id);
                self.shared.forget(id);
                return;
            }
            _ => {}
        }
        let row = self.shared.row(id);
        self.with(id, |one, values| {
            match moment {
                HeaderMoment::FullScreenAsked { exclusive } => {
                    let settings = (!exclusive).then_some(&values.full_screen);
                    one.follow.full_screen_asked(window, settings, now);
                }
                HeaderMoment::FullScreenLeft => one.follow.full_screen_left(window, values),
                HeaderMoment::FocusLost => one.follow.show_signs(false),
                _ => {}
            }
            let _changed = one.follow.ask(row, false, values);
            one.follow.settle(window, values, now);
            one.follow.moment(window, values);
        });
    }

    fn pointer(
        &mut self,
        id: WindowId,
        at_px: Option<[f64; PAIR_PARTS]>,
        window: &dyn HeaderWindow,
    ) -> HeaderPress {
        self.with(id, |one, values| {
            one.pointer_px = at_px;
            one.follow.pointer(at_px, window, values);
        });
        HeaderPress::Passed
    }

    fn pressed(&mut self, id: WindowId, window: &dyn HeaderWindow) -> HeaderPress {
        let Some(one) = self.windows.iter().find(|one| one.id == id) else {
            return HeaderPress::Passed;
        };
        if one.pointer_px.is_some_and(|at| self.shared.drags(id, at)) {
            one.follow.pressed(window, self.values.header.double_click)
        } else {
            HeaderPress::Passed
        }
    }

    fn leave_full_screen(&mut self, id: WindowId, window: &dyn HeaderWindow, now: Nanos) -> bool {
        self.with(id, |one, values| {
            one.follow.leave_asked(window, &values.full_screen, now)
        })
        .unwrap_or(false)
    }

    fn serve(&mut self, windows: &mut dyn HeaderWindows, now: Nanos) {
        let _zone = t3dd_profiling::cpu_zone!("system_ui.header.serve");
        let stopping = self.shared.stopping.load(Ordering::Acquire);
        let values = self.shared.values.load_full();
        let again = !Arc::ptr_eq(&values, &self.values);
        self.values = values;
        for one in &mut self.windows {
            let Some(window) = windows.window(one.id) else {
                continue;
            };
            if stopping {
                one.follow.end(window, &self.values);
                self.shared.say_exit(one.id, None);
                continue;
            }
            if again && !self.values.full_screen.hover_signs {
                one.follow.show_signs(false);
            }
            // In full screen, the looks of `settle` ask it.
            if one.follow.ask(self.shared.row(one.id), again, &self.values) && !window.full_screen()
            {
                one.follow.moment(window, &self.values);
            }
            one.follow.settle(window, &self.values, now);
            say(&self.shared, &self.tell, one);
        }
        if stopping {
            self.windows.clear();
            self.ended = true;
        }
    }

    fn due(&self) -> Option<Nanos> {
        self.windows.iter().filter_map(|one| one.follow.due()).min()
    }

    fn ended(&self) -> bool {
        self.ended
    }
}
