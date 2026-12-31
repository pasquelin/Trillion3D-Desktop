//! The thread of the panel: it takes the notes of each window, makes the figures, draws them and hands
//! the picture to the next image of the window. The memory asked of the system, the words and the
//! picture are here, off the image. It asks nothing of a queue of the card: a thread the system may
//! interrupt never holds one.
//!
//! It lives while the panel is shown. A window that draws has its figures changed every
//! `debug_panel.refresh_ms`; once a whole period passed without an image, the thread sleeps until the
//! next one shows. It asks an image of a window as its panel appears, as its output is made again, as a
//! setting of the panel or the list of the windows changes, and after a sending refused: never for a
//! figure that changed, so that a still window stays at rest.

use core::time::Duration;
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::thread::Thread;

use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::{MonotonicClock, NanoDuration, Nanos};
use t3dd_gpu::{BufferId, GpuDevice, ResourceState};
use t3dd_platform::WindowId;
use t3dd_present::{FollowerTurn, OutputShared};
use t3dd_tasks::DedicatedContext;

use crate::lines::{Figures, lines_of};
use crate::meter::{Meter, MeterRules};
use crate::picture::{Colours, texels_of};
use crate::sheet::{Layout, Replaced, Slot};

/// The panel of one window.
#[derive(Debug)]
pub(crate) struct Target {
    pub(crate) shared: Arc<OutputShared>,
    /// Where its figures are drawn over the window; none when they are measured only.
    pub(crate) canvas: Option<PanelCanvas>,
    /// The turn of its thread among those that follow its window, taken as the panel was made: the
    /// thread of a panel hidden before never takes the place of this one.
    pub(crate) turn: FollowerTurn,
}

/// Where the figures of a window are drawn over it.
#[derive(Debug)]
pub(crate) struct PanelCanvas {
    /// The picture, read by the passes of the panel.
    pub(crate) slot: Arc<Slot>,
    /// The buffer the images send it to.
    pub(crate) buffer: BufferId,
    /// How its texels lie.
    pub(crate) layout: Layout,
    pub(crate) place: Place,
}

/// How large a panel is and where it lies, in pixels of its window.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Place {
    /// The side of a dot.
    pub(crate) dot: u32,
    /// Between the panel and the sides of what it lies in.
    pub(crate) margin: u32,
    /// The letters of a line.
    pub(crate) columns: u32,
}

#[cfg(test)]
impl Place {
    /// A panel of dots of a pixel, as wide as the settings say, for the tests.
    pub(crate) const LEAST: Self = Self {
        dot: 1,
        margin: 2,
        columns: 34,
    };
}

/// What the thread follows of the settings.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Pace {
    pub(crate) refresh: NanoDuration,
    pub(crate) meter: MeterRules,
    pub(crate) colours: Colours,
    /// `debug_panel.screen_share_least`.
    pub(crate) screen_share_least: f64,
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
        // Whether an image showed since the figures were last drawn.
        let mut moved = false;
        // Whether a panel just ordered is still to appear.
        let mut appears = false;
        // When the figures are due again.
        let mut due = Nanos(0);
        while !self.context.should_stop() {
            let ordered = self.take_orders(&mut pace, &mut followed);
            for window in &mut followed {
                moved |= window.listen(pace.meter);
            }
            let now = self.clock.now();
            appears |= ordered;
            if ordered || ((moved || appears) && now >= due) {
                appears &= !self.draw_all(&mut followed, &pace, appears);
                moved = false;
                due = self.clock.now().saturating_add(pace.refresh);
            } else if !moved && !appears && now >= due {
                for window in &followed {
                    let target = &window.target;
                    let events = &target.shared.events;
                    events.wake_at_next(target.turn, std::thread::current());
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

    /// Draws the figures of every window, and keeps them for the commands. `false` while one of them
    /// could not be drawn yet.
    fn draw_all(&self, followed: &mut [Followed], pace: &Pace, appears: bool) -> bool {
        let _zone = t3dd_profiling::cpu_zone!("debug_panel.draw");
        let mut drawn = true;
        let mut readings = Vec::with_capacity(followed.len());
        if let Some(device) = self.device.upgrade() {
            for window in followed {
                // Read once: the memory of the program is a call into the system.
                let figures = figures_of(window, &device, pace.screen_share_least);
                drawn &= window.draw(&figures, &pace.colours, &device, appears);
                readings.push(Reading {
                    window: window.target.shared.window(),
                    figures,
                });
            }
        }
        *self.desk.readings.locked() = readings;
        drawn
    }
}

impl Followed {
    /// Draws `figures` and hands their picture to the next image of the window. An image is asked for
    /// a window whose panel `appears`, and again when the upload ring had no room for the picture
    /// before. `false` while the card did not lay the buffer in place: a copy that names it before
    /// would be skipped. Nothing is drawn for a window measured only.
    fn draw(
        &mut self,
        figures: &Figures,
        colours: &Colours,
        device: &GpuDevice,
        appears: bool,
    ) -> bool {
        let target = &self.target;
        let Some(canvas) = &target.canvas else {
            return true;
        };
        if device.buffer_state(canvas.buffer) != ResourceState::Ready {
            return false;
        }
        let Layout {
            format, row_bytes, ..
        } = canvas.layout;
        let texels = texels_of(
            &lines_of(figures),
            colours,
            (format, target.shared.light()),
            canvas.place,
            row_bytes,
        );
        let refused = canvas.slot.take_refused();
        self.replaced.put(&canvas.slot, &target.shared, texels);
        if appears || refused {
            target.shared.ask_image();
        }
        true
    }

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

/// The figures of `window` now, on `device`; the images are at the cadence of the screen from
/// `screen_share_least` of it.
fn figures_of(window: &Followed, device: &GpuDevice, screen_share_least: f64) -> Figures {
    let shared = &window.target.shared;
    let memory = device.memory_status();
    Figures {
        rates: window.meter.rates(),
        screen_hz: shared
            .screen_period()
            .map(|period| t3dd_base::seconds_from_nanoseconds(period.0).recip()),
        screen_share_least,
        ram_bytes: t3dd_alloc::resident_bytes(),
        // What the system says the program uses; where it says nothing, what the engine took.
        gpu_bytes: Some(memory.used_bytes.unwrap_or(memory.taken_bytes)),
        // Under a painted interface, the image is that of the view.
        image: shared
            .view_area()
            .map(|view| [view.w, view.h])
            .or_else(|| shared.output().map(|(_, extent)| extent)),
    }
}

#[cfg(test)]
mod tests {
    use t3dd_base::test_support::{TEST_PAUSE, TEST_WAIT_LIMIT, until_within};
    use t3dd_tasks::{DedicatedSpec, NativeThreads, Scheduler, SchedulerConfig};
    use t3dd_topology::test_support::{TEST_CORES, one_level_machine};

    use super::*;
    use crate::contribution::tests::Rig;
    use crate::picture::extent_of;
    use crate::settings::DebugPanelSettings;

    /// A window measured only keeps its figures and is never asked an image, though its panel just
    /// came. Fault to see failing: an image asked as it appears.
    #[test]
    fn a_window_measured_only_is_asked_no_image() {
        let rig = Rig::with(|_| extent_of(Place::LEAST));
        let mut window = Followed {
            target: Arc::new(Target {
                shared: Arc::clone(&rig.shared),
                canvas: None,
                turn: rig.shared.events.next_turn(),
            }),
            meter: Meter::default(),
            replaced: Replaced::default(),
        };
        let figures = figures_of(&window, &rig.device, 0.97);
        let colours = Colours::of(&DebugPanelSettings::default());
        assert!(window.draw(&figures, &colours, &rig.device, true));
        assert!(!rig.shared.take_image_asked_for_tests());
    }

    /// The thread asks an image as the panel appears, none for a figure, and one again after the
    /// upload ring refused a picture. Fault seen failing: an image asked at each drawing.
    #[test]
    fn the_thread_asks_no_image_for_a_figure_and_one_after_a_refusal() {
        const DRAWINGS: u32 = 3;
        let rig = Rig::with(|_| extent_of(Place::LEAST));
        let pace = Pace {
            refresh: NanoDuration::from_millis(1),
            meter: MeterRules {
                window: NanoDuration::from_millis(1_000),
                rest_gap: NanoDuration::from_millis(250),
                untold_most: 16,
            },
            colours: Colours::of(&DebugPanelSettings::default()),
            screen_share_least: 0.97,
        };
        let desk = Arc::new(Desk::new(pace));
        desk.give(vec![rig.target()], pace);
        let clock = MonotonicClock::start();
        let (given, device) = (Arc::clone(&desk), Arc::downgrade(&rig.device));
        // Its own: that of the device holds places for its watcher alone.
        let scheduler = Scheduler::start_with(
            &SchedulerConfig::for_tests(1, 1),
            &one_level_machine(TEST_CORES),
            Box::new(NativeThreads),
        )
        .unwrap_or_else(|error| panic!("a scheduler: {error}"));
        let thread = scheduler
            .spawn_dedicated(
                DedicatedSpec::sleeping_service("debug_panel.tests"),
                Box::new(move |context| {
                    Drawer {
                        context,
                        desk: &given,
                        device: &device,
                        clock,
                    }
                    .run();
                }),
            )
            .unwrap_or_else(|error| panic!("the thread of the panel: {error}"));
        let mut image = 0;
        // Images leave the window at each look.
        let mut until = |done: &mut dyn FnMut() -> bool| {
            until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || {
                image += 1;
                rig.shared.tell_presented_for_tests(image, &clock);
                done()
            })
        };
        assert!(
            until(&mut || rig.shared.take_image_asked_for_tests()),
            "the panel appears"
        );
        let (mut drawings, mut last) = (0, None);
        let mut another_figure = || {
            let fps = desk.with_readings(|all| all.first().and_then(|one| one.figures.rates.fps));
            if fps.is_some() && fps != last {
                last = fps;
                drawings += 1;
            }
            drawings > DRAWINGS
        };
        assert!(until(&mut another_figure), "the figures are drawn");
        assert!(!rig.shared.take_image_asked_for_tests(), "for a figure");
        rig.slot.note_refused();
        assert!(
            until(&mut || rig.shared.take_image_asked_for_tests()),
            "after a refusal"
        );
        thread.request_stop();
        desk.wake();
        assert!(
            until(&mut || thread.is_finished()),
            "the thread of the panel ends"
        );
    }
}
