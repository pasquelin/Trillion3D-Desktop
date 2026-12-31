//! When the memory a peak of publication took is given back
//! (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image`, A71.13). Opening a scene publishes its whole
//! world in one step: the publication then keeps room for it, though almost nothing moves after.
//!
//! The steps are watched by windows of `frame.publish.peak_release_ms`. A window during which no
//! step came near the marks asks one lot of service that brings them down to the most it saw. A
//! load that comes back within a window keeps its room, and at most one trim is asked per window:
//! the delay and the gap between what is kept and what is used are what keeps a load that rises
//! and falls from giving back and taking again, as the allocators that give their pages back after
//! a delay do.

use t3dd_base::{NanoDuration, Nanos, PERMILLE_U32};
use t3dd_ecs::World;

use crate::publish::{PublishReserves, WindowBytes};
use crate::settings::{FramePublishSettings, read_copy};

/// What the settings of a window ask, read as it opens.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
struct PeakRule {
    /// The most of the memory kept a window may need and be well below it, in thousandths.
    below_permille: u32,
    /// The fewest bytes a trim is asked for.
    least_bytes: u64,
}

impl PeakRule {
    /// Whether `bytes`, a window of a track, say a peak is gone.
    fn gone(self, bytes: WindowBytes) -> bool {
        bytes.held > bytes.seen
            && bytes.held - bytes.seen >= self.least_bytes
            && u128::from(bytes.seen) * u128::from(PERMILLE_U32)
                <= u128::from(bytes.held) * u128::from(self.below_permille)
    }

    /// Whether `bytes` are worth another window, which wakes an idle loop.
    fn worth(self, bytes: u64) -> bool {
        bytes > 0 && bytes >= self.least_bytes
    }
}

/// The watch of the memory the publication of one track keeps, held by the conductor.
#[derive(Default)]
pub(super) struct PeakWatch {
    /// The end of the window under way; none while nothing kept is worth a window.
    ends: Option<Nanos>,
    /// What the settings ask of that window; none when they ask no trim, or where memory given back
    /// never returns to the system.
    rule: Option<PeakRule>,
    /// Whether a lot of service that trims is asked, and did not leave yet.
    due: bool,
    /// The trims still allowed for the slots the last one did not reach: one per slot of the ring
    /// at most, so that a consumer of several tracks, whose lanes stay larger than one of them
    /// needs, never asks them for ever.
    more: usize,
}

impl PeakWatch {
    /// Whether the track asks the lot of service that gives a peak back, at `now`: one comparison
    /// while a window is under way, two tests of a flag without one.
    #[inline]
    pub(super) fn asks(
        &mut self,
        reserves: &mut PublishReserves,
        (world, slots): (&World, usize),
        now: Nanos,
    ) -> bool {
        match self.ends {
            _ if self.due => true,
            Some(end) if now < end => false,
            Some(_) => self.close(reserves, (world, slots), now),
            None => {
                if reserves.take_moved() {
                    self.watch(reserves, world, now);
                }
                false
            }
        }
    }

    /// Whether that lot is asked.
    #[inline]
    pub(super) fn due(&self) -> bool {
        self.due
    }

    /// The instant an idle loop wakes at for it: the end of the window; none without a window that
    /// may ask a trim.
    #[inline]
    pub(super) fn wakes_at(&self) -> Option<Nanos> {
        self.ends.filter(|_| self.rule.is_some())
    }

    /// A mark rose, or a slot held lanes of a peak, without a window under way: opens one, unless
    /// what is kept is worth none, so that a small world never wakes a loop at rest.
    #[cold]
    fn watch(&mut self, reserves: &mut PublishReserves, world: &World, now: Nanos) {
        let bytes = reserves.window_bytes();
        self.open(reserves, world, now);
        let worth =
            |rule: PeakRule| rule.worth(bytes.held) || (self.more > 0 && rule.worth(bytes.left));
        if !self.rule.is_none_or(worth) {
            self.ends = None;
        }
    }

    /// Opens a window at `now`, as the copies of `world` ask.
    #[cold]
    fn open(&mut self, reserves: &mut PublishReserves, world: &World, now: Nanos) {
        reserves.open_window();
        self.go_on(world, now);
    }

    /// Sets the end and the rule of the window from `now`, what it saw kept.
    fn go_on(&mut self, world: &World, now: Nanos) {
        let (delay, rule) = rule_of(world);
        self.ends = Some(now.saturating_add(delay));
        self.rule = rule;
    }

    /// The end of a window: whether a trim is asked; otherwise another window when what is kept is
    /// worth it, none until a mark rises again when it is not.
    #[cold]
    fn close(
        &mut self,
        reserves: &mut PublishReserves,
        (world, slots): (&World, usize),
        now: Nanos,
    ) -> bool {
        let bytes = reserves.window_bytes();
        let Some(rule) = self.rule else {
            // The settings may ask it again: read at each window, which wakes nobody.
            self.open(reserves, world, now);
            return false;
        };
        if rule.gone(bytes) {
            self.more = slots;
            self.due = true;
        } else if self.more > 0 && rule.worth(bytes.left) {
            self.more -= 1;
            self.due = true;
        } else if rule.worth(bytes.held) {
            self.open(reserves, world, now);
        } else {
            reserves.open_window();
            self.ends = None;
        }
        self.due
    }

    /// The lot that gave the peak back came home, `done` when it reached its trim: the next window,
    /// if what is kept is still worth one. A lot that did not is asked again at the end of the
    /// window after, never in a loop.
    pub(super) fn came_back(
        &mut self,
        done: bool,
        reserves: &mut PublishReserves,
        world: &World,
        now: Nanos,
    ) {
        self.due = false;
        let kept = reserves.window_bytes().held;
        if !done {
            self.go_on(world, now);
        } else if self.rule.is_some_and(|rule| rule.worth(kept)) {
            self.open(reserves, world, now);
        } else {
            self.ends = None;
        }
    }
}

/// The length of a window and what it asks, read in the copies of `world`, the declared defaults
/// where it holds none. Without a delay, the length is the default one: how often the settings are
/// read again.
fn rule_of(world: &World) -> (NanoDuration, Option<PeakRule>) {
    let defaults = (
        FramePublishSettings::PEAK_RELEASE_MS_DEFAULT,
        FramePublishSettings::PEAK_RELEASE_PERMILLE_DEFAULT,
        FramePublishSettings::PEAK_RELEASE_MIN_BYTES_DEFAULT,
    );
    let (delay, below_permille, least_bytes) =
        read_copy(world, FramePublishSettings::DECL, |copy| {
            t3dd_reflect::value_as::<FramePublishSettings>(copy).map(|set| {
                (
                    set.peak_release_ms,
                    set.peak_release_permille,
                    set.peak_release_min_bytes,
                )
            })
        })
        .unwrap_or(defaults);
    let returns = world.rules().facts.returns_to_system;
    let rule = delay.filter(|_| returns).map(|_| PeakRule {
        below_permille,
        least_bytes,
    });
    let length = delay.or(defaults.0).unwrap_or_default();
    (NanoDuration::from_millis(u64::from(length)), rule)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Fixed (test): a rule of a quarter, from a thousand bytes.
    const RULE: PeakRule = PeakRule {
        below_permille: 250,
        least_bytes: 1_000,
    };

    /// A window that kept `held` bytes and needed `seen`.
    fn window(held: u64, seen: u64) -> WindowBytes {
        WindowBytes {
            held,
            seen,
            left: 0,
        }
    }

    /// A lot that failed before its trim gave nothing back: the trim is asked again at the end of
    /// the next window, never before; one that reached it is not asked again.
    #[test]
    fn a_lot_that_missed_its_trim_is_asked_again() {
        /// Fixed (test): the records of the peak, past the fewest bytes worth a trim by default.
        const PEAK: usize = 1 << 19;
        let world = crate::step::tests::world(0).unwrap_or_else(|error| panic!("{error}"));
        let Ok(account) = t3dd_alloc::declare_account("test.frame.peak_missed") else {
            panic!("an account");
        };
        let window = rule_of(&world).0;
        for done in [false, true] {
            let mut reserves = PublishReserves::default();
            reserves.mark_placements(PEAK, account);
            let mut watch = PeakWatch::default();
            let start = Nanos(1);
            watch.open(&mut reserves, &world, start);
            let ends = start.saturating_add(window);
            assert!(
                watch.asks(&mut reserves, (&world, 1), ends),
                "the peak gone"
            );
            watch.came_back(done, &mut reserves, &world, ends);
            assert!(!watch.due());
            assert!(
                !watch.asks(&mut reserves, (&world, 1), ends),
                "never in a loop"
            );
            // Seen again as large: nothing more to give back once the lot reached its trim.
            if done {
                reserves.mark_placements(PEAK, account);
            }
            let next = ends.saturating_add(window);
            assert_eq!(watch.wakes_at(), Some(next));
            assert_eq!(watch.asks(&mut reserves, (&world, 1), next), !done);
        }
    }

    /// A peak is gone at the share asked, never above it, and only for the bytes asked at least; a
    /// track that keeps less than those opens no window, which would wake a loop at rest.
    #[test]
    fn a_peak_is_gone_well_below_and_for_enough_bytes() {
        assert!(RULE.gone(window(4_000, 1_000)));
        assert!(!RULE.gone(window(4_000, 1_001)), "not well below");
        assert!(!RULE.gone(window(1_200, 201)), "too few bytes");
        assert!(RULE.worth(1_000) && !RULE.worth(999));
        let anything = PeakRule {
            below_permille: PERMILLE_U32,
            least_bytes: 0,
        };
        assert!(
            !anything.gone(window(0, 0)) && !anything.worth(0),
            "never for nothing"
        );
    }
}
