//! The times of presentation of a surface, by the safe way (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/012-gpu-suite-la-surface-ne-peut-pas-survivr.md` §3.20, P149,
//! P177): the images presented come back to their surface once their
//! batch is done, and the thread of presentation keeps them until `presentedTime()` is no longer
//! zero, or until a later image has a time; their times wait, bounded, until
//! `BridgeSurface::take_presented_times` hands each of them once to the realization, which keeps
//! the only history (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 2), without any native call.
//!
//! The bookkeeping lives here, apart from Metal: the images kept are of any type, and their time is
//! read by the caller's function, one call per image kept and per reading.

use std::collections::VecDeque;

pub use t3dd_gpu_words::PresentedKind;

/// The time of presentation of one image, in seconds of the clock of Core Animation (brought to
/// the monotonic clock of the engine by the backend).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PresentedTime {
    /// The identity of the drawable in its layer (`drawableID`).
    pub drawable_id: usize,
    /// The time, in seconds.
    pub seconds: f64,
    /// What the time is.
    pub kind: PresentedKind,
}

/// What a surface does with an image once its batch is done (`gpu.metal.presented_times`, §9):
/// received at `create_surface`; the boundary reads no setting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PresentedTimesMode {
    /// Kept by its surface until Metal gives the time it showed.
    Keep,
    /// Never kept after its batch: the time given is the time aimed at, or the link's, or the time
    /// of its presentation, said `Estimated`, entered once the image is submitted.
    Estimate,
}

/// The counts of the times of a surface.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct TimeCounts {
    /// Images skipped: a later image showed first.
    pub(crate) skipped: u64,
    /// Times lost before they were taken: a newer one came, the times not taken yet full.
    pub(crate) lost: u64,
    /// Images let go without a time from Metal, more being kept than the layer has.
    pub(crate) without_time: u64,
}

/// An image kept until its time, with what its entry needs.
#[derive(Debug)]
struct Kept<T> {
    image: T,
    drawable_id: usize,
    /// The time aimed at, or the link's, if any: the time of an `Estimated` entry.
    expected: Option<f64>,
    /// The time read at the last reading: zero until Metal gives one.
    seen: f64,
    /// The time of the first later image that showed, for an image skipped.
    replaced_at: f64,
}

/// The images a surface keeps until their time, and the times not taken yet, both bounded and
/// reserved at the making of the surface: nothing here allocates afterwards.
#[derive(Debug)]
pub(crate) struct TimeKeeper<T> {
    /// Oldest first: a ring, so that letting go of the oldest moves nothing.
    kept: VecDeque<Kept<T>>,
    /// At most this many images kept: the number of images of the layer in service, which
    /// `configure` lowers or raises, never past `kept_places`.
    kept_bound: usize,
    /// The places of the images kept, reserved at the making of the surface: the number of
    /// images of the layer then.
    kept_places: usize,
    /// The times not taken yet, oldest first: a ring, so that taking them moves nothing.
    untaken: VecDeque<PresentedTime>,
    /// The places of the times not taken yet: `gpu.timing.history_images`.
    untaken_bound: usize,
    counts: TimeCounts,
}

impl<T> TimeKeeper<T> {
    /// A keeper of at most `kept_bound` images and `untaken_bound` times not taken yet. Off the
    /// image: it allocates both, once; `kept_bound` is also the places of the images kept.
    pub(crate) fn new(kept_bound: usize, untaken_bound: usize) -> Self {
        Self {
            kept: VecDeque::with_capacity(kept_bound),
            kept_bound,
            kept_places: kept_bound,
            untaken: VecDeque::with_capacity(untaken_bound),
            untaken_bound,
            counts: TimeCounts::default(),
        }
    }

    /// Keeps `image` until its time: at the bound, the oldest kept is let go first, without a
    /// time, `Estimated` and counted. `now` gives the time of the reading, read only then.
    pub(crate) fn keep(
        &mut self,
        image: T,
        drawable_id: usize,
        expected: Option<f64>,
        now: impl FnOnce() -> f64,
    ) {
        if self.kept_bound == 0 {
            return;
        }
        if self.kept.len() >= self.kept_bound {
            self.let_go_oldest(now);
        }
        self.kept.push_back(Kept {
            image,
            drawable_id,
            expected,
            seen: 0.0,
            replaced_at: 0.0,
        });
    }

    /// Bounds the images kept by `bound`, the number of images of the layer in service, never
    /// past the places reserved at the making: nothing is allocated. The oldest kept past it are
    /// let go first, without a time, `Estimated` and counted, as `keep` does at the bound; `now`
    /// gives the time of the reading, read once at most, and only for one let go without a time
    /// aimed at: all those let go at one reading share its time.
    pub(crate) fn bound_kept(&mut self, bound: usize, mut now: impl FnMut() -> f64) {
        self.kept_bound = bound.min(self.kept_places);
        let mut read = None;
        while self.kept.len() > self.kept_bound {
            self.let_go_oldest(|| *read.get_or_insert_with(&mut now));
        }
    }

    /// Lets the oldest kept go without a time from Metal: `Estimated`, at the time aimed at, or
    /// the time of the reading, counted.
    fn let_go_oldest(&mut self, now: impl FnOnce() -> f64) {
        if let Some(oldest) = self.kept.pop_front() {
            self.counts.without_time += 1;
            self.record(PresentedTime {
                drawable_id: oldest.drawable_id,
                seconds: oldest.expected.unwrap_or_else(now),
                kind: PresentedKind::Estimated,
            });
        }
    }

    /// Reads the time of every image kept, `time_of` called once for each, newest first: an image
    /// with a time is entered as `Shown`, and every older one without a time as
    /// `Replaced`, counted; all of them are let go. Images without a time and with no later one
    /// that has one stay. Newest first, since the times are written oldest first: a time written
    /// during the reading is seen for an older image if it is for a newer one, so an image that
    /// showed is never said skipped.
    pub(crate) fn read(&mut self, mut time_of: impl FnMut(&T) -> f64) {
        let mut last_shown = None;
        // A skipped image takes the time of the first later image that showed.
        let mut later = 0.0;
        for (index, kept) in self.kept.iter_mut().enumerate().rev() {
            kept.seen = time_of(&kept.image);
            if kept.seen > 0.0 {
                later = kept.seen;
                last_shown.get_or_insert(index);
            }
            kept.replaced_at = later;
        }
        let Some(last) = last_shown else {
            return;
        };
        for index in 0..=last {
            let kept = &self.kept[index];
            let entry = if kept.seen > 0.0 {
                PresentedTime {
                    drawable_id: kept.drawable_id,
                    seconds: kept.seen,
                    kind: PresentedKind::Displayed,
                }
            } else {
                self.counts.skipped += 1;
                PresentedTime {
                    drawable_id: kept.drawable_id,
                    seconds: kept.replaced_at,
                    kind: PresentedKind::Replaced,
                }
            };
            self.record(entry);
        }
        self.kept.drain(..=last);
    }

    /// A time of a surface set to `estimate`, entered as is.
    pub(crate) fn estimate(&mut self, drawable_id: usize, seconds: f64) {
        self.record(PresentedTime {
            drawable_id,
            seconds,
            kind: PresentedKind::Estimated,
        });
    }

    /// Hands each time not taken yet to `sink`, once, oldest first, and empties them: nothing is
    /// allocated, nothing is moved but the times handed.
    pub(crate) fn take(&mut self, sink: &mut dyn FnMut(PresentedTime)) {
        for time in self.untaken.drain(..) {
            sink(time);
        }
    }

    /// The counts.
    pub(crate) fn counts(&self) -> TimeCounts {
        self.counts
    }

    /// The images kept, for the tests.
    #[cfg(test)]
    pub(crate) fn kept(&self) -> usize {
        self.kept.len()
    }

    /// The times not taken yet, oldest first, left in place, for the tests.
    #[cfg(test)]
    pub(crate) fn untaken(&self) -> Vec<PresentedTime> {
        self.untaken.iter().copied().collect()
    }

    /// Enters `entry`, the newest, until it is taken; the times not taken yet full, the oldest is
    /// lost, counted.
    fn record(&mut self, entry: PresentedTime) {
        if self.untaken_bound == 0 {
            return;
        }
        if self.untaken.len() >= self.untaken_bound {
            self.untaken.pop_front();
            self.counts.lost += 1;
        }
        self.untaken.push_back(entry);
    }
}

/// The image, the time and the kind of each time in `entries`, in their order: what the tests of
/// the times and of the surface compare.
#[cfg(test)]
pub(crate) fn ids_times_and_kinds(entries: &[PresentedTime]) -> Vec<(usize, f64, PresentedKind)> {
    entries
        .iter()
        .map(|entry| (entry.drawable_id, entry.seconds, entry.kind))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The image and the kind of each time in `entries`, in their order.
    fn ids_and_kinds(entries: &[PresentedTime]) -> Vec<(usize, PresentedKind)> {
        entries
            .iter()
            .map(|entry| (entry.drawable_id, entry.kind))
            .collect()
    }

    /// `presented_image_is_kept_until_its_time` (P149), the bookkeeping, with times given by the
    /// test: an image is kept until its time, then let go as `Shown`; an older one without a time
    /// is `Replaced` and counted; past the bound of the layer, the oldest is let go `Estimated` and
    /// counted; the times not taken yet full lose their oldest and count it, oldest first always.
    #[test]
    fn presented_image_is_kept_until_its_time() {
        let mut keeper = TimeKeeper::new(2, 3);
        let mut times = [0.0_f64; 4];
        keeper.keep(0, 10, None, || 1.0);
        keeper.read(|image: &usize| times[*image]);
        assert_eq!(keeper.kept(), 1, "kept until its time");
        times[0] = 5.0;
        keeper.read(|image| times[*image]);
        assert_eq!(keeper.kept(), 0, "let go once it has its time");
        keeper.keep(1, 11, Some(6.0), || 6.0);
        keeper.keep(2, 12, None, || 6.0);
        times[2] = 7.0;
        keeper.read(|image| times[*image]);
        assert_eq!(keeper.kept(), 0);
        assert_eq!(keeper.counts().skipped, 1, "the older one was skipped");
        let entries = keeper.untaken();
        assert_eq!(
            ids_and_kinds(&entries),
            [
                (10, PresentedKind::Displayed),
                (11, PresentedKind::Replaced),
                (12, PresentedKind::Displayed)
            ]
        );
        assert_eq!(
            entries[1].seconds, 7.0,
            "a skipped image takes the later time"
        );
        // Past the bound of the layer: the oldest kept goes without a time.
        keeper.keep(3, 13, Some(9.0), || 8.0);
        keeper.keep(0, 14, None, || 8.0);
        keeper.keep(1, 15, None, || 8.5);
        assert_eq!(keeper.counts().without_time, 1);
        assert_eq!(keeper.counts().lost, 1, "the times not taken were full");
        let entries = keeper.untaken();
        assert_eq!(entries.len(), 3);
        let newest = entries[2];
        assert_eq!(
            (newest.drawable_id, newest.seconds, newest.kind),
            (13, 9.0, PresentedKind::Estimated)
        );
        assert_eq!(entries[0].drawable_id, 11, "the oldest was replaced");
    }

    /// `a_time_written_during_a_reading_never_skips_an_image`: two images kept without a time;
    /// both times are written while the keeper reads, after its first read: the image read after
    /// the writing is `Shown`, the other stays for the next reading, and none is said skipped.
    #[test]
    fn a_time_written_during_a_reading_never_skips_an_image() {
        let mut keeper = TimeKeeper::new(2, 4);
        keeper.keep(0, 10, None, || 1.0);
        keeper.keep(1, 11, None, || 1.0);
        let mut reads = 0;
        keeper.read(|image: &usize| {
            reads += 1;
            // The times are written between the first read and the second.
            if reads == 1 { 0.0 } else { [2.0, 3.0][*image] }
        });
        assert_eq!(
            keeper.counts().skipped,
            0,
            "no image that showed is skipped"
        );
        assert_eq!(keeper.kept(), 1, "the image read before the writing stays");
        keeper.read(|image| [2.0, 3.0][*image]);
        assert_eq!(
            ids_and_kinds(&keeper.untaken()),
            [
                (10, PresentedKind::Displayed),
                (11, PresentedKind::Displayed)
            ]
        );
    }

    /// `kept_images_follow_the_layer_number` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`): three images
    /// kept at a bound of three; the bound lowered to two lets the oldest go, `Estimated` at its
    /// time aimed at and counted, and the next image kept lets one more go; raised to three, three
    /// are kept again; asked past the places of the making, the bound stays at them; lowered to
    /// one, the two let go share one reading of the time.
    #[test]
    fn kept_images_follow_the_layer_number() {
        let mut keeper = TimeKeeper::new(3, 8);
        keeper.keep(0, 10, Some(1.0), || 9.0);
        keeper.keep(1, 11, None, || 9.0);
        keeper.keep(2, 12, None, || 9.0);
        keeper.bound_kept(2, || 9.0);
        assert_eq!(
            keeper.kept(),
            2,
            "the oldest past the lowered bound is let go"
        );
        assert_eq!(keeper.counts().without_time, 1);
        let entries = keeper.untaken();
        assert_eq!(
            ids_times_and_kinds(&entries),
            [(10, 1.0, PresentedKind::Estimated)]
        );
        keeper.keep(3, 13, None, || 9.0);
        assert_eq!(keeper.kept(), 2, "the lowered bound holds");
        assert_eq!(keeper.counts().without_time, 2);
        keeper.bound_kept(3, || 9.0);
        keeper.keep(4, 14, None, || 9.0);
        assert_eq!(keeper.kept(), 3, "the raised bound holds three");
        keeper.bound_kept(4, || 9.0);
        keeper.keep(5, 15, None, || 9.0);
        assert_eq!(keeper.kept(), 3, "never past the places of the making");
        let mut reads = 0;
        keeper.bound_kept(1, || {
            reads += 1;
            9.0
        });
        assert_eq!(keeper.kept(), 1, "lowered to one, two let go at once");
        assert_eq!(
            reads, 1,
            "one reading of the time for all those let go at once"
        );
    }

    /// A reading that settles several images into full times not taken keeps them oldest first.
    #[test]
    fn full_times_not_taken_stay_oldest_first() {
        let mut keeper = TimeKeeper::new(3, 2);
        keeper.estimate(1, 1.0);
        keeper.estimate(2, 2.0);
        keeper.keep(0, 3, None, || 3.0);
        keeper.keep(1, 4, None, || 3.0);
        keeper.read(|image: &usize| [0.0, 4.0][*image]);
        let entries = keeper.untaken();
        assert_eq!(
            entries
                .iter()
                .map(|entry| entry.drawable_id)
                .collect::<Vec<_>>(),
            [3, 4]
        );
        assert_eq!(keeper.counts().lost, 2);
    }

    /// `times_are_handed_once`, the bookkeeping (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 2 (d)): a
    /// taking hands the times entered, oldest first; a second hands none; a time entered after is
    /// handed by the next. Fault posed: the taking that does not empty the times, the second hands
    /// them again, seen failing.
    #[test]
    fn times_are_handed_once() {
        let mut keeper = TimeKeeper::<usize>::new(1, 4);
        keeper.estimate(1, 1.0);
        keeper.estimate(2, 2.0);
        let mut handed = Vec::new();
        keeper.take(&mut |time| handed.push(time.drawable_id));
        assert_eq!(handed, [1, 2]);
        handed.clear();
        keeper.take(&mut |time| handed.push(time.drawable_id));
        assert!(handed.is_empty(), "handed once: {handed:?}");
        keeper.estimate(3, 3.0);
        keeper.take(&mut |time| handed.push(time.drawable_id));
        assert_eq!(handed, [3]);
        assert_eq!(keeper.counts().lost, 0);
    }
}
