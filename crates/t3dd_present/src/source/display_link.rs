//! The signal of the display through its link (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/017-presentation-les-fils-qui-recoit-qui-presente.md`
//! §3.6; `022-presentation-le-rythme-des-images.md` §3.12): the link of the surface of a window, made
//! with it and set on the main thread; each update wakes the thread of presentation, which lets the
//! image of the output leave. The link gives the time alone, never the image: the surface takes that of
//! its layer, whether a signal comes or not.
//!
//! A link rests with its output: paused when the output has nothing new or its window is hidden, so
//! that nothing wakes the program. A link refused, or whose updates no longer come, leaves the timer
//! in its place, said by `present.status`; its first update takes the output back. One whose updates no
//! longer come is made anew once: a display that slept, or was plugged again, may leave it on what the
//! display was.

use core::sync::atomic::{AtomicU64, Ordering};
use core::time::Duration;
use std::sync::Mutex;
use std::thread::Thread;
use std::time::Instant;

use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::{ErrorCode, HasErrorCode, NanoDuration};
use t3dd_gpu::{
    DisplayLinkControl, DisplayLinkDesc, DisplayLinkSink, FrameRateRange, GpuError, GpuSurface,
    MainThreadToken,
};

/// Fixed (format): the bits of the period in the word of the settings of a link: 78 hours.
const PERIOD_BITS: u32 = 48;
/// Fixed (format): the bit of a link paused.
const PAUSED: u64 = 1 << 63;
/// Fixed (format): the bits of the makings anew in the last byte of that word, under `PAUSED`.
const RENEWALS: u8 = 0x7f;
/// Fixed (format): the most images of latency a link takes (Apple gives 1 or 2).
const LATENCY_MOST: u32 = 2;

/// What a display link is set to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct LinkSettings {
    /// Whether it rests: no update comes.
    pub(crate) paused: bool,
    /// Its latency, the images in flight, from 1 to `LATENCY_MOST`.
    latency: u8,
    /// The period of the display it follows, every update of it.
    period: NanoDuration,
    /// How many times it was asked anew, within `RENEWALS`: another number makes it anew.
    renewals: u8,
}

impl LinkSettings {
    /// Those of an output that may keep `in_flight` images in flight on a display of `period`, its link
    /// asked anew `renewals` times.
    pub(crate) fn new(paused: bool, in_flight: u32, period: NanoDuration, renewals: u8) -> Self {
        let latency = in_flight.clamp(1, LATENCY_MOST);
        Self {
            paused,
            latency: u8::try_from(latency).unwrap_or(1),
            period: NanoDuration(period.0.clamp(1, (1 << PERIOD_BITS) - 1)),
            renewals: renewals & RENEWALS,
        }
    }

    /// The word of these settings, never 0.
    fn word(self) -> u64 {
        let paused = if self.paused { PAUSED } else { 0 };
        let bytes = [0, 0, 0, 0, 0, 0, self.latency, self.renewals];
        paused | u64::from_le_bytes(bytes) | self.period.0
    }

    /// The settings of `word`; `None` for 0, none written yet.
    fn of_word(word: u64) -> Option<Self> {
        let [.., latency, high] = word.to_le_bytes();
        (word != 0).then_some(Self {
            paused: word & PAUSED != 0,
            latency,
            period: NanoDuration(word & ((1 << PERIOD_BITS) - 1)),
            renewals: high & RENEWALS,
        })
    }

    /// The rate of the display, alone: the link gives every update of it.
    fn rate(self) -> FrameRateRange {
        FrameRateRange::exactly(t3dd_base::seconds_from_nanoseconds(self.period.0).recip() as f32)
    }
}

/// The link the main thread holds.
#[derive(Debug, Default)]
struct Held {
    control: Option<DisplayLinkControl>,
    /// What refused the last one.
    refused: Option<ErrorCode>,
}

/// The display link of the surface of a window: set by the main thread to what the thread of
/// presentation wants, by one word; no lock on an image.
#[derive(Debug, Default)]
pub(crate) struct WindowLink {
    /// What the thread of presentation wants, as a word (`LinkSettings::word`); 0 before.
    wanted: AtomicU64,
    /// What the main thread set last; 0 without a link.
    set: AtomicU64,
    /// A lock taken by the main thread as a surface is made or its link set, and by a command that
    /// reads the status: never on an image.
    held: Mutex<Held>,
    /// The settings a link refused.
    pub(crate) refusals: AtomicU64,
}

impl WindowLink {
    /// Writes what the link is to be: whether the main thread has to set it. One load when nothing
    /// changes.
    pub(crate) fn want(&self, settings: LinkSettings) -> bool {
        let word = settings.word();
        if self.wanted.load(Ordering::Relaxed) != word {
            self.wanted.store(word, Ordering::SeqCst);
        }
        // One total order with `settle`: this reads what the main thread set last, or the main thread
        // reads the word written above.
        let set = self.set.load(Ordering::SeqCst);
        set != 0 && set != word
    }

    /// Whether the surface has a link.
    pub(crate) fn made(&self) -> bool {
        self.set.load(Ordering::Acquire) != 0
    }

    /// The code that refused the link of the surface, if one did.
    pub(crate) fn refused(&self) -> Option<ErrorCode> {
        self.held.locked().refused
    }

    /// Makes the link of `surface`, just made, which wakes `wake`: on the main thread. A surface
    /// without one goes on, at the timer.
    pub(crate) fn make(
        &self,
        surface: &mut GpuSurface,
        wake: Option<Thread>,
        main: MainThreadToken,
    ) {
        let mut held = self.held.locked();
        *held = Held::default();
        self.set.store(0, Ordering::Release);
        let settings = LinkSettings::of_word(self.wanted.load(Ordering::Acquire));
        let (Some(settings), Some(wake)) = (settings, wake) else {
            return;
        };
        let desc = DisplayLinkDesc {
            latency_frames: settings.latency,
            rate: settings.rate(),
        };
        let made = surface
            .display_link(&desc, DisplayLinkSink { wake }, main)
            .and_then(|control| {
                control.set_paused(settings.paused, main)?;
                Ok(control)
            });
        match made {
            Ok(control) => {
                held.control = Some(control);
                self.set.store(settings.word(), Ordering::Release);
            }
            // No link on this card: the timer is its path, nothing was refused.
            Err(GpuError::PathBlocked { .. }) => {}
            Err(error) => {
                t3dd_journal::journal!(
                    warn,
                    crate::module::PRESENT_CHANNEL,
                    "the display link of a window is refused, its images follow the timer: {}",
                    error.code().as_str()
                );
                held.refused = Some(error.code());
            }
        }
    }

    /// The surface of the link ended, on the main thread: nothing is set any more until the next one
    /// is made.
    pub(crate) fn end(&self) {
        let mut held = self.held.locked();
        *held = Held::default();
        self.set.store(0, Ordering::SeqCst);
    }

    /// What the link is set to and what the main thread has to set it to; `None` when it is set so, or
    /// without a link. Two loads.
    pub(crate) fn pending(&self) -> Option<(LinkSettings, LinkSettings)> {
        let set = self.set.load(Ordering::SeqCst);
        let wanted = self.wanted.load(Ordering::SeqCst);
        if set == wanted {
            return None;
        }
        LinkSettings::of_word(set).zip(LinkSettings::of_word(wanted))
    }

    /// Sets, by `set`, the link from what it is to what is wanted, until both are the same: a word
    /// written while `set` runs may be the one set before, which its writer found in place, and woke
    /// nobody for.
    fn settle(&self, mut set: impl FnMut(LinkSettings, LinkSettings)) {
        while let Some((before, wanted)) = self.pending() {
            set(before, wanted);
            // Refused, it is not asked again: the surface ended, or the system does not take it.
            self.set.store(wanted.word(), Ordering::SeqCst);
        }
    }

    /// Sets the link to what is wanted, on the main thread. Refused, counted and said to the journal.
    pub(crate) fn apply(&self, main: MainThreadToken) {
        let held = self.held.locked();
        let Some(control) = held.control.as_ref() else {
            return;
        };
        let set = |before: LinkSettings, wanted: LinkSettings| {
            if before.period != wanted.period {
                control.set_rate_range(wanted.rate(), main)?;
            }
            if before.latency != wanted.latency {
                control.set_latency(wanted.latency, main)?;
            }
            if before.paused != wanted.paused {
                control.set_paused(wanted.paused, main)?;
            }
            // Last: the new one takes the settings of the one before.
            if before.renewals != wanted.renewals {
                control.renew(main)?;
            }
            Ok::<(), GpuError>(())
        };
        self.settle(|before, wanted| {
            if let Err(error) = set(before, wanted) {
                self.refusals.fetch_add(1, Ordering::Relaxed);
                t3dd_journal::journal!(
                    warn,
                    crate::module::PRESENT_CHANNEL,
                    "a setting of the display link of a window is refused, the one before kept: {}",
                    error.code().as_str()
                );
            }
        });
    }
}

/// What the thread of presentation finds as it looks for an update that does not come.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Missing {
    /// Not late.
    NotYet,
    /// One more missed (`present.signal_timeout_periods`).
    Missed,
    /// As many in a row as make the path lost (`present.signal_fallback_after`).
    Lost,
}

/// The wait of the thread of presentation for the updates of its link.
#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct SignalWatch {
    /// Since when none came.
    since: Option<Instant>,
    missed: u32,
}

impl SignalWatch {
    /// An update came, or none is awaited: the misses in a row start again.
    pub(crate) fn restart(&mut self) {
        *self = Self::default();
    }

    /// The time left at `now` before the update awaited is missed.
    pub(crate) fn left(&mut self, now: Instant, bound: Duration) -> Duration {
        let since = *self.since.get_or_insert(now);
        bound.saturating_sub(now.saturating_duration_since(since))
    }

    /// Looks at `now` for an update awaited, missed after `bound`, lost after `most` misses in a row.
    pub(crate) fn look(&mut self, now: Instant, bound: Duration, most: u32) -> Missing {
        if !self.left(now, bound).is_zero() {
            return Missing::NotYet;
        }
        self.since = Some(now);
        self.missed = self.missed.saturating_add(1);
        if self.missed >= most {
            self.restart();
            Missing::Lost
        } else {
            Missing::Missed
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The settings of a link go through one word whole.
    #[test]
    fn the_settings_of_a_link_come_back_from_their_word() {
        for paused in [false, true] {
            for (in_flight, latency) in [(0, 1), (1, 1), (2, 2), (7, 2)] {
                for renewals in [0, 1, RENEWALS] {
                    let settings =
                        LinkSettings::new(paused, in_flight, NanoDuration(8_333_333), renewals);
                    assert_eq!((settings.latency, settings.renewals), (latency, renewals));
                    assert_eq!(LinkSettings::of_word(settings.word()), Some(settings));
                }
            }
        }
        assert_eq!(LinkSettings::of_word(0), None);
        let rate = LinkSettings::new(false, 1, NanoDuration(10_000_000), 0).rate();
        assert!((rate.maximum_hz - 100.0).abs() < 0.01);
    }

    /// A word written while the main thread sets the one before is set too, even back to what the link
    /// was: its writer saw that word in place and woke nobody (request 182). Fault to see failing: one word
    /// set at each call (the link of a window that shows images left paused).
    #[test]
    fn a_setting_wanted_while_another_is_set_is_set_too() {
        let of = |paused| LinkSettings::new(paused, 1, NanoDuration(8_333_333), 0);
        let link = WindowLink::default();
        assert!(!link.want(of(false)), "no link yet");
        link.set.store(of(false).word(), Ordering::SeqCst);
        assert!(link.want(of(true)));
        let mut done = Vec::new();
        link.settle(|before, wanted| {
            if done.is_empty() {
                assert!(!link.want(of(false)), "found in place: nobody woken");
            }
            done.push((before.paused, wanted.paused));
        });
        assert_eq!(done, [(false, true), (true, false)]);
        assert_eq!(link.pending(), None);
    }

    /// An update late once is no path lost; as many in a row as the setting are. Fault to see
    /// failing: the misses kept through an update.
    #[test]
    fn a_path_is_lost_after_its_misses_in_a_row() {
        /// Fixed (test): the bound of an update, and the misses that lose the path.
        const BOUND: Duration = Duration::from_millis(40);
        const MOST: u32 = 3;
        let mut watch = SignalWatch::default();
        let mut now = Instant::now();
        assert_eq!(watch.look(now, BOUND, MOST), Missing::NotYet);
        for _ in 1..MOST {
            now += BOUND;
            assert_eq!(watch.look(now, BOUND, MOST), Missing::Missed);
        }
        watch.restart();
        assert_eq!(watch.look(now, BOUND, MOST), Missing::NotYet);
        for _ in 1..MOST {
            now += BOUND;
            assert_eq!(watch.look(now, BOUND, MOST), Missing::Missed);
        }
        now += BOUND;
        assert_eq!(watch.look(now, BOUND, MOST), Missing::Lost);
    }
}
