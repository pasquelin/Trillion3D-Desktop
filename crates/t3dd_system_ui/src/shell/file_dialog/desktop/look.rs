//! What the desktop has to show a box of files, known before a box is asked: a short thread looks as the
//! module starts, and again after each box refused, for a portal or a program installed meanwhile. It
//! starts no portal.

use core::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::Arc;

use t3dd_base::Nanos;
use t3dd_module::ModuleOpener;
use t3dd_platform::{HeaderWindows, WindowClient, WindowId};
use t3dd_tasks::{DedicatedContext, DedicatedSpec};

use super::{portal, portal_within, ways, zenity};
use crate::settings::LinuxFileBox;
use crate::shell::SystemPart;
use crate::sleeper::Sleeper;
use crate::state::Shared;

/// Fixed (format): the name of the thread that looks, in the list of the threads.
const THREAD_NAME: &str = "system_ui.file_ways";

/// Fixed (format): what [`FileWays::found`] is made of: the desktop was looked at, it has a portal, it
/// has the program.
const LOOKED: u8 = 1;
const PORTAL: u8 = 1 << 1;
const ZENITY: u8 = 1 << 2;

/// What the desktop has to show a box of files.
#[derive(Debug)]
pub(crate) struct FileWays {
    found: AtomicU8,
    /// The desktop is to be looked at, at the next turn of the main thread.
    asked: AtomicBool,
    /// A thread looks: never two of them.
    looking: AtomicBool,
    /// The thread that looks, asleep on the bus.
    looker: Sleeper,
}

impl Default for FileWays {
    fn default() -> Self {
        Self {
            found: AtomicU8::new(0),
            asked: AtomicBool::new(true),
            looking: AtomicBool::new(false),
            looker: Sleeper::default(),
        }
    }
}

impl FileWays {
    /// Whether the desktop was looked at, and has nothing that the choice `chosen` lets show a box. A box
    /// asked before is asked of the desktop, which says it then.
    pub(crate) fn lack(&self, chosen: LinuxFileBox) -> bool {
        let found = self.found.load(Ordering::Relaxed);
        let has = |way: &LinuxFileBox| {
            let bit = if *way == LinuxFileBox::Zenity {
                ZENITY
            } else {
                PORTAL
            };
            found & bit != 0
        };
        found & LOOKED != 0 && !ways(chosen).iter().any(has)
    }

    /// Writes what the desktop has.
    pub(crate) fn say(&self, portal: bool, zenity: bool) {
        let portal = if portal { PORTAL } else { 0 };
        let zenity = if zenity { ZENITY } else { 0 };
        self.found
            .store(LOOKED | portal | zenity, Ordering::Relaxed);
    }

    /// Whether the desktop was looked at.
    #[cfg(test)]
    pub(crate) fn looked(&self) -> bool {
        self.found.load(Ordering::Relaxed) != 0
    }

    /// Whether no look runs nor is asked.
    #[cfg(test)]
    pub(crate) fn at_rest(&self) -> bool {
        !self.asked.load(Ordering::Acquire) && !self.looking.load(Ordering::Acquire)
    }

    /// Asks another look, at the next turn of the main thread.
    pub(crate) fn look_again(&self) {
        self.asked.store(true, Ordering::Release);
    }

    /// Whether a look begins now. Reads one flag at rest.
    fn begins(&self) -> bool {
        self.asked.load(Ordering::Acquire)
            && !self.looking.swap(true, Ordering::AcqRel)
            && self.asked.swap(false, Ordering::AcqRel)
    }

    /// Wakes the thread that looks, which ends when the module stops.
    pub(crate) fn wake(&self) {
        self.looker.wake();
    }
}

/// Lets another look begin once this one is over, even when its thread never ran.
struct Looking {
    shared: Arc<Shared>,
    windows: WindowClient,
}

impl Drop for Looking {
    fn drop(&mut self) {
        let ways = &self.shared.file_ways;
        ways.looking.swap(false, Ordering::AcqRel);
        // Asked again meanwhile: the turn that found this one at work left it waiting.
        if ways.asked.load(Ordering::Acquire) {
            self.windows.wake_loop();
        }
    }
}

impl Looking {
    /// Looks at the desktop; writes nothing once the module stops.
    fn look(&self) {
        let ways = &self.shared.file_ways;
        let within = portal_within(&self.shared.values.load().os_dialog);
        let stopped = || self.shared.stopping.load(Ordering::SeqCst);
        let portal = zbus::block_on(ways.looker.unless(stopped, portal::is_here(within)));
        if let Some(portal) = portal {
            ways.say(portal, zenity::is_here());
        }
    }
}

/// What starts the looks, on the main thread.
pub(crate) struct WaysLine {
    pub(crate) shared: Arc<Shared>,
    pub(crate) opener: ModuleOpener,
    pub(crate) windows: WindowClient,
}

impl SystemPart for WaysLine {
    fn closing(&mut self, _window: WindowId) {}

    fn serve(&mut self, _windows: &mut dyn HeaderWindows, _now: Nanos) {
        if !self.shared.file_ways.begins() {
            return;
        }
        let looking = Looking {
            shared: Arc::clone(&self.shared),
            windows: self.windows.clone(),
        };
        let body = Box::new(move |_: &DedicatedContext| looking.look());
        let spec = DedicatedSpec::sleeping_service(THREAD_NAME);
        // Refused, the desktop is not known, and a box is asked of it.
        let _refused = self.opener.spawn_dedicated(spec, body);
    }

    fn due(&self) -> Option<Nanos> {
        None
    }

    fn ended(&self) -> bool {
        true
    }
}
