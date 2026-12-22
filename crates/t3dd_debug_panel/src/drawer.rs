//! The thread of the panel: it takes the notes of each window, makes the figures, draws them and hands
//! the picture to the next image of the window. The memory asked of the system, the words and the
//! picture are here, off the image. It asks nothing of a queue of the card: a thread the system may
//! interrupt never holds one.
//!
//! It lives while the panel is shown. A window that draws has its figures changed every
//! `debug_panel.refresh_ms`; once a whole period passed without an image, the thread sleeps until the
//! next one shows. It asks an image of a window only as its panel appears or as its output is made
//! again: never for a figure that changed, so that a still window stays at rest.

use core::time::Duration;
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::thread::Thread;

use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::{MonotonicClock, NanoDuration, Nanos};
use t3dd_gpu::{BufferId, GpuDevice, ResourceState};
use t3dd_platform::WindowId;
use t3dd_present::OutputShared;
use t3dd_tasks::DedicatedContext;

use crate::lines::{Figures, lines_of};
use crate::meter::{Meter, MeterRules};
use crate::picture::texels_of;
use crate::sheet::{Layout, Replaced, Slot};

/// The panel of one window: where its picture goes, and how large its dots are.
#[derive(Debug)]
pub(crate) struct Target {
    pub(crate) shared: Arc<OutputShared>,
    /// Its picture, read by the passes of the panel.
    pub(crate) slot: Arc<Slot>,
    /// The buffer the images send it to.
    pub(crate) buffer: BufferId,
    /// How its texels lie.
    pub(crate) layout: Layout,
    /// The side of a dot, in pixels of the window.
    pub(crate) dot: u32,
}

/// What the thread follows of the settings.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Pace {
    pub(crate) refresh: NanoDuration,
    pub(crate) meter: MeterRules,
}

/// The figures of a window, as last drawn: what `debug_panel.status` says.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Reading {
    pub(crate) window: WindowId,
    pub(crate) figures: Figures,
}

/// The panels to draw, and their pace.
#[derive(Debug)]
struct Orders {
    targets: Vec<Arc<Target>>,
    pace: Pace,
    /// Whether they were given since the thread last took them.
    new: bool,
}

/// What the module gives the thread. Its locks are taken by the thread and at the point of service
/// of the module, never on an image.
#[derive(Debug)]
pub(crate) struct Desk {
    orders: Mutex<Orders>,
    thread: OnceLock<Thread>,
    readings: Mutex<Vec<Reading>>,
}

impl Desk {
    /// A desk without a panel.
    pub(crate) fn new(pace: Pace) -> Self {
        Self {
            orders: Mutex::new(Orders {
                targets: Vec::new(),
                pace,
                new: false,
            }),
            thread: OnceLock::new(),
            readings: Mutex::default(),
        }
    }

    /// Gives the panels to draw: each is drawn again at once.
    pub(crate) fn give(&self, targets: Vec<Arc<Target>>, pace: Pace) {
        *self.orders.locked() = Orders {
            targets,
            pace,
            new: true,
        };
        self.wake();
    }

    /// Reads the figures last drawn.
    pub(crate) fn with_readings<R>(&self, read: impl FnOnce(&[Reading]) -> R) -> R {
        read(&self.readings.locked())
    }

    /// Wakes the thread, once it started.
    pub(crate) fn wake(&self) {
        if let Some(thread) = self.thread.get() {
            thread.unpark();
        }
    }
}

/// A window the thread follows.
struct Followed {
    target: Arc<Target>,
    meter: Meter,
    /// Its pictures replaced.
    replaced: Replaced,
}

/// The thread of the panel.
pub(crate) struct Drawer<'a> {
    pub(crate) context: &'a DedicatedContext,
    pub(crate) desk: &'a Desk,
    pub(crate) device: &'a Weak<GpuDevice>,
    pub(crate) clock: MonotonicClock,
}

impl Drawer<'_> {
    /// The body of the thread.
    pub(crate) fn run(&self) {
        let _ = self.desk.thread.set(std::thread::current());
        let mut pace = self.desk.orders.locked().pace;
        let mut followed: Vec<Followed> = Vec::new();
        // Whether an image showed since the figures were last drawn, and when they are due again.
        let mut moved = false;
        // Whether a panel just ordered is still to appear.
        let mut appears = false;
        let mut due = Nanos(0);
        while !self.context.should_stop() {
            let ordered = self.take_orders(&mut pace, &mut followed);
            for window in &mut followed {
                moved |= window.listen(pace.meter);
            }
            let now = self.clock.now();
            appears |= ordered;
            if ordered || ((moved || appears) && now >= due) {
                let mut drawn = true;
                for window in &mut followed {
                    drawn &= self.draw(window, appears);
                }
                appears = appears && !drawn;
                self.keep_readings(&followed);
                moved = false;
                due = self.clock.now().saturating_add(pace.refresh);
            } else if !moved && !appears && now >= due {
                for window in &followed {
                    let events = &window.target.shared.events;
                    events.wake_at_next(std::thread::current());
                }
                // Asked first, then looked at once more: an image shown meanwhile is taken here.
                for window in &mut followed {
                    moved |= window.listen(pace.meter);
                }
                if !moved {
                    std::thread::park();
                }
                // The figures of the movement that begins are drawn once a period of it passed.
                due = self.clock.now().saturating_add(pace.refresh);
            } else {
                std::thread::park_timeout(Duration::from_nanos(due.0.saturating_sub(now.0)));
            }
        }
        for window in &followed {
            window.target.shared.events.unfollow();
        }
    }

    /// Takes the orders given since the last look: the windows let go, those that come. Whether
    /// some were given.
    fn take_orders(&self, pace: &mut Pace, followed: &mut Vec<Followed>) -> bool {
        let targets = {
            let mut orders = self.desk.orders.locked();
            if !core::mem::take(&mut orders.new) {
                return false;
            }
            *pace = orders.pace;
            orders.targets.clone()
        };
        followed.retain_mut(|window| {
            let kept = targets
                .iter()
                .any(|target| Arc::ptr_eq(target, &window.target));
            if !kept {
                window.target.shared.events.unfollow();
            }
            kept
        });
        for target in targets {
            if !followed
                .iter()
                .any(|window| Arc::ptr_eq(&target, &window.target))
            {
                target.shared.events.follow();
                followed.push(Followed {
                    target,
                    meter: Meter::default(),
                    replaced: Replaced::default(),
                });
            }
        }
        true
    }

    /// Draws the figures of `window` and hands their picture to its next image. An image is asked for
    /// a window whose panel `appears`. `false` while the card did not lay the buffer in place: a copy
    /// that names it before would be skipped.
    fn draw(&self, window: &mut Followed, appears: bool) -> bool {
        let Some(device) = self.device.upgrade() else {
            return true;
        };
        let target = &window.target;
        if device.buffer_state(target.buffer) != ResourceState::Ready {
            return false;
        }
        let lines = lines_of(&figures_of(window, &device));
        let Layout {
            format, row_bytes, ..
        } = target.layout;
        let texels = texels_of(&lines, format, target.dot, row_bytes);
        window.replaced.put(&target.slot, &target.shared, texels);
        if appears {
            target.shared.ask_image();
        }
        true
    }

    /// Writes the figures of the windows for the commands.
    fn keep_readings(&self, followed: &[Followed]) {
        let device = self.device.upgrade();
        *self.desk.readings.locked() = followed
            .iter()
            .filter_map(|window| {
                Some(Reading {
                    window: window.target.shared.window(),
                    figures: figures_of(window, device.as_ref()?),
                })
            })
            .collect();
    }
}

impl Followed {
    /// Takes the notes written since the last look. Whether an image showed.
    fn listen(&mut self, rules: MeterRules) -> bool {
        let events = &self.target.shared.events;
        let mut shown = false;
        while let Some(event) = events.next() {
            shown |= self.meter.take(event, rules);
        }
        if events.take_missed() {
            self.meter.broken();
        }
        shown
    }
}

/// The figures of `window` now, on `device`.
fn figures_of(window: &Followed, device: &GpuDevice) -> Figures {
    let shared = &window.target.shared;
    let memory = device.memory_status();
    let period = shared.period().0;
    Figures {
        rates: window.meter.rates(),
        screen_hz: (period > 0).then(|| t3dd_base::seconds_from_nanoseconds(period).recip()),
        ram_bytes: t3dd_alloc::resident_bytes(),
        // What the system says the program uses; where it says nothing, what the engine took.
        gpu_bytes: Some(memory.used_bytes.unwrap_or(memory.taken_bytes)),
        image: shared.output().map(|(_, extent)| extent),
    }
}
