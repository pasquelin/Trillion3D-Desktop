//! What the closing node of a step decides of the sleep of its track (`docs/design/frame.md`
//! §3.7 node 10, §3.10).

use core::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};

use t3dd_base::TickIndex;
use t3dd_ecs::{Activation, BuiltSystem, World};
use t3dd_settings::SettingValue;
use t3dd_tasks::ModulePresence;

use crate::conductor::{SleepRequest, TrackLot};
use crate::settings::FrameIdleSettings;

/// The systems of a graph of steps that keep its track awake: those that run at each step
/// (they read the clock, or are declared `always`), and those that ask to be called back at a
/// step (`WakeAt`), whose deadline the closing node cannot read yet, so that it is never
/// slept past. Gathered when the graph is assembled, off the frame; a system of the core
/// keeps the track awake for good, one of a module only while its module is present.
#[derive(Default, Debug)]
pub(crate) struct AwakeSystems {
    core: bool,
    modules: Vec<ModulePresence>,
}

impl AwakeSystems {
    /// Notes `built`, placed in the graph with the flag of presence of its module, `presence`
    /// (`None` for a system of the core). A system the graph leaves out, or woken only by a
    /// change, keeps nothing awake.
    pub(crate) fn note(&mut self, built: &BuiltSystem, presence: Option<&ModulePresence>) {
        if built.left_out() || built.activation == Activation::OnChange {
            return;
        }
        match presence {
            None => self.core = true,
            Some(_) if self.core => {}
            Some(flag) => self.modules.push(flag.clone()),
        }
    }

    /// Whether one of them is present now: no read for a system of the core, one atomic read
    /// per module otherwise.
    fn any_present(&self) -> bool {
        self.core || self.modules.iter().any(ModulePresence::is_present)
    }
}

/// Fixed (structure): the version of settings of a rule that never read the copy of its
/// world: a version a world never reaches.
const NOT_READ: u64 = u64::MAX;

/// Fixed (structure): the bit of `frame.idle.sleep` among the switches a rule keeps.
const SLEEP: u8 = 1;
/// Fixed (structure): the bit of `frame.idle.verify` among the switches a rule keeps.
const VERIFY: u8 = 1 << 1;

/// What the closing node of a graph of steps decides of the sleep of its track: chosen when
/// the graph is assembled — whether its variant decides the sleep, the systems that keep the
/// track awake — and the values of `frame.idle.*` read from the copy of the world when a
/// version of its settings was applied. The node runs through `&self`, alone in its graph: the
/// values are kept in atomics, which it alone writes and reads.
#[derive(Debug)]
pub(crate) struct SleepRule {
    decides: bool,
    awake: AwakeSystems,
    /// The version of the settings of the world the switches were read at.
    seen: AtomicU64,
    /// `frame.idle.sleep` and `frame.idle.verify`, as bits.
    switches: AtomicU8,
    /// Under `frame.idle.verify`: the steps played since the track would have fallen asleep
    /// are those the sleep would have skipped.
    would_sleep: AtomicBool,
}

impl SleepRule {
    /// The rule of a graph whose variant decides the sleep or not (`decides`), with the
    /// systems that keep its track awake; the switches at their defaults until the world's copy
    /// is read.
    pub(crate) fn new(decides: bool, awake: AwakeSystems) -> Self {
        let defaults = FrameIdleSettings::default();
        Self {
            decides,
            awake,
            seen: AtomicU64::new(NOT_READ),
            switches: AtomicU8::new(switches_of(defaults.sleep, defaults.verify)),
            would_sleep: AtomicBool::new(false),
        }
    }

    /// After the step of `lot` closed, `wrote` saying whether it wrote: at the last step of
    /// the lot, what the track does next — asleep when the step wrote nothing, no system that
    /// keeps it awake is present, its mailbox is empty and `frame.idle.sleep` is on; until the
    /// step of its next dated entry, if one waits past the next step. `None` at an earlier
    /// step, and for a variant that does not decide the sleep. Under `frame.idle.verify`, the
    /// track stays awake and each step the sleep would have skipped that wrote is said. One
    /// atomic read per step, a few more at the last; no allocation.
    pub(crate) fn after_step(
        &self,
        lot: &TrackLot,
        wrote: bool,
        last: bool,
    ) -> Option<SleepRequest> {
        if !self.decides {
            return None;
        }
        let switches = self.switches_of(&lot.world);
        let tick = lot.plan.first;
        if switches & VERIFY != 0 && wrote && self.would_sleep.swap(false, Ordering::Relaxed) {
            t3dd_journal::journal!(
                warn,
                "frame",
                "frame.idle.verify: the step {} of the track {} wrote, which the sleep would have skipped: a system that writes there is not declared to run at each step",
                tick.0,
                lot.track()
            );
        }
        if !last {
            return None;
        }
        let quiet = !wrote && lot.mailbox.is_empty() && !self.awake.any_present();
        if !quiet || switches & SLEEP == 0 {
            self.would_sleep.store(false, Ordering::Relaxed);
            return Some(SleepRequest::Awake);
        }
        if switches & VERIFY != 0 {
            self.would_sleep.store(true, Ordering::Relaxed);
            return Some(SleepRequest::Awake);
        }
        let next = TickIndex(tick.0.saturating_add(1));
        Some(match lot.queue.next_at() {
            Some(at) if at <= next => SleepRequest::Awake,
            Some(at) => SleepRequest::Until(at),
            None => SleepRequest::Indefinitely,
        })
    }

    /// The switches, read again from the copy of `world` when a version of its settings was
    /// applied since the last read: one atomic read otherwise.
    fn switches_of(&self, world: &World) -> u8 {
        let applied = world.settings_changed_at().0;
        if self.seen.swap(applied, Ordering::Relaxed) == applied {
            return self.switches.load(Ordering::Relaxed);
        }
        let mut read = None;
        let _ = world.with_settings(FrameIdleSettings::DECL, &mut |copy, _| {
            let sleep = copy.read(FrameIdleSettings::SLEEP.field);
            let verify = copy.read(FrameIdleSettings::VERIFY.field);
            if let (SettingValue::Bool(sleep), SettingValue::Bool(verify)) = (sleep, verify) {
                read = Some(switches_of(sleep, verify));
            }
        });
        // A world without the copy keeps the defaults.
        let switches = read.unwrap_or_else(|| self.switches.load(Ordering::Relaxed));
        self.switches.store(switches, Ordering::Relaxed);
        switches
    }
}

/// The bits of `frame.idle.sleep` and `frame.idle.verify`.
#[inline]
const fn switches_of(sleep: bool, verify: bool) -> u8 {
    (if sleep { SLEEP } else { 0 }) | (if verify { VERIFY } else { 0 })
}
