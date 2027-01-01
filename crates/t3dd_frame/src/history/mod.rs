//! The history of the steps of each track, read without a lock on the side of the loop
//! (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/009-surface-de-commande.md` and
//! `004-point-de-service-et-publication.md` and `009-surface-de-commande.md` §9, `002-architecture-conducteur-et-lots.md` A14.128,
//! A17.157).
//!
//! Each track has one ring of steps, a `SequencedRing` of fixed records, whose one writer
//! travels in the carrier of its lots (`TrackLot`): node 1 notes the start of a step, node 10
//! writes its record, node S2 writes the record of a pass of the global commands on the main
//! track. The readers find the ring through a box posted once per track number
//! (`HistoryPost`), in a table the board of the status shares: a ring reserved again is handed
//! to them through a lock-free queue of one place, so that the loop takes no lock, and its
//! numbers go on from the ring before.

use core::num::NonZeroUsize;
use core::ops::ControlFlow;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use t3dd_base::{MonotonicClock, Nanos, Rate, TickIndex, TrackId};
use t3dd_collections::{BoundedQueue, FixedRecord, RingReader, SequencedRing};
use t3dd_ecs::World;
use t3dd_settings::{FieldIndex, ReloadTarget, SettingRef, SettingSetDecl, SettingValue};

use crate::clock::{RateAnchor, RealAnchor, tick_start};
use crate::settings::{FrameFingerprintSettings, FrameHistorySettings, read_copy};
use crate::step::{Waiting, whole};

mod image;
mod print;
mod quota;

pub use image::ImageShown;
pub(crate) use image::{CASE_NAMES, ImageRecord, case_rank, images_for};
pub(crate) use print::{PrintHistory, PrintRecord};
pub(crate) use quota::{QuotaHistory, QuotaRecord};

/// The writer of the history of the images of a stage, in the entry the conductor keeps of it.
pub(crate) type ImageHistory = HistoryRing<ImageRecord>;

/// Fixed (format): the resource whose reload reserves the rings of the history anew
/// (`frame.history.span_ms`, `frame.history.image_rate_ceiling_hz`), as their declarations
/// name it.
pub(crate) const FRAME_HISTORY: ReloadTarget = ReloadTarget::Resource("frame_history");

/// The waits of `frame.history.span_ms` and `frame.history.image_rate_ceiling_hz` for the
/// reload of the rings (`FRAME_HISTORY`): what node S2 of the main track reads of them in a
/// series (`SettingsService::pending_common_reloads`), then what the conductor keeps until every
/// ring is reserved anew and it says them reloaded. Empty, it changes nothing.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct HistoryWaits {
    span_ms: Waiting<u32>,
    ceiling_hz: Waiting<u32>,
}

impl HistoryWaits {
    /// Takes what a series told of the setting at `location` (its set and its field), when it
    /// is one of the two: `Some` value that waits, or `None` for the end of its wait.
    pub(crate) fn tell(
        &mut self,
        location: (&'static SettingSetDecl, FieldIndex),
        told: Option<&SettingValue>,
    ) {
        let is = |setting: SettingRef| {
            core::ptr::eq(setting.set, location.0) && setting.field == location.1
        };
        if is(FrameHistorySettings::SPAN_MS) {
            self.span_ms.tell(told, whole);
        } else if is(FrameHistorySettings::IMAGE_RATE_CEILING_HZ) {
            self.ceiling_hz.tell(told, whole);
        }
    }

    /// The waits kept, followed by what a later lot of service told (`newer`): a value told
    /// replaces the one kept, an end told empties it.
    pub(crate) fn follow(&mut self, newer: Self) {
        self.span_ms.follow(newer.span_ms);
        self.ceiling_hz.follow(newer.ceiling_hz);
    }

    /// `spans`, `(span_ms, image_rate_ceiling_hz)`, with the values that wait in place of its
    /// own.
    pub(crate) fn over(self, spans: (u32, u32)) -> (u32, u32) {
        (
            self.span_ms.value().unwrap_or(spans.0),
            self.ceiling_hz.value().unwrap_or(spans.1),
        )
    }
}

/// Fixed (format): the word of a value absent from a record (an hour not noted, a step due at
/// no real instant). Shared by every record of the history.
const ABSENT: u64 = u64::MAX;

/// Fixed (format): where the rank of a step in its lot begins in the packed word of
/// `t3dd.frame.step.v1`, after the eight bits of the flags.
const RANK_SHIFT: u32 = 8;

/// Fixed (format): where the count of the calls applied at the boundary of a step begins in
/// the packed word of `t3dd.frame.step.v1`, after the sixteen bits of the rank.
const COMMANDS_SHIFT: u32 = 24;

/// Fixed (format): the flag of a step that wrote the world.
pub(crate) const FLAG_WROTE: u8 = 1;
/// Fixed (format): the flag of a step a version of the settings was applied at.
pub(crate) const FLAG_SETTINGS: u8 = 1 << 1;
/// Fixed (format): the flag of a step a pause cut before it was played.
pub(crate) const FLAG_CUT: u8 = 1 << 2;
/// Fixed (format): the flag of the record of a pass of the global commands (node S2).
pub(crate) const FLAG_SERVICE: u8 = 1 << 3;

/// Fixed (format): the rank of the word of the step in a record of `t3dd.frame.record.v1`.
const STEP_WORD_TICK: usize = 0;
/// Fixed (format): the rank of the word of the instant a step was due at, likewise.
const STEP_WORD_DUE: usize = 1;
/// Fixed (format): the rank of the word of the hour a step began, likewise.
const STEP_WORD_START: usize = 2;
/// Fixed (format): the rank of the word of the hour a step ended, likewise.
const STEP_WORD_END: usize = 3;
/// Fixed (format): the rank of the packed word (flags, rank, calls), likewise.
const STEP_WORD_PACKED: usize = 4;
/// Fixed (format): the rank of the word of the number of the lot, likewise.
const STEP_WORD_LOT: usize = 5;
/// Fixed (format): the rank of the word of the steps skipped asleep, likewise.
const STEP_WORD_SLEPT: usize = 6;
/// Fixed (format): the rank of the word of the duration of a step, likewise.
const STEP_WORD_DURATION: usize = 7;

/// One record of the history of a track (`t3dd.frame.record.v1`, eight words): a step played,
/// a step a pause cut, or a pass of the global commands.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct StepRecord {
    /// The step.
    pub(crate) tick: u64,
    /// The real instant it was due at, under `realtime`.
    pub(crate) due: Option<Nanos>,
    /// The hour node 1 began it, when `frame.history.step_times` is on.
    pub(crate) start: Option<Nanos>,
    /// The hour node 10 ended it, when `frame.history.step_times` is on.
    pub(crate) end: Option<Nanos>,
    /// `FLAG_*`.
    pub(crate) flags: u8,
    /// Its rank in its lot, from zero.
    pub(crate) rank: u16,
    /// The calls applied at its boundary; for a record of service, the global commands.
    pub(crate) commands: u32,
    /// The number of its lot of steps, from one.
    pub(crate) lot: u64,
    /// The steps skipped asleep just before it.
    pub(crate) slept: u64,
    /// Its duration, in nanoseconds: nominal, or that of a variable step.
    pub(crate) duration_ns: u64,
}

/// An optional value as a word.
const fn word_of(value: Option<u64>) -> u64 {
    match value {
        Some(value) => value,
        None => ABSENT,
    }
}

/// A word as an optional value.
const fn value_of(word: u64) -> Option<u64> {
    if word == ABSENT { None } else { Some(word) }
}

/// A word as an optional instant.
fn at_of(word: u64) -> Option<Nanos> {
    value_of(word).map(Nanos)
}

impl FixedRecord for StepRecord {
    /// Fixed (format): the words of a record of `t3dd.frame.record.v1`.
    const WORDS: usize = 8;
    type Words = [u64; Self::WORDS];
    const EMPTY_WORDS: Self::Words = [0; Self::WORDS];

    fn to_words(&self, out: &mut [u64]) {
        let packed = u64::from(self.flags)
            | (u64::from(self.rank) << RANK_SHIFT)
            | (u64::from(self.commands) << COMMANDS_SHIFT);
        let mut words = Self::EMPTY_WORDS;
        words[STEP_WORD_TICK] = self.tick;
        words[STEP_WORD_DUE] = word_of(self.due.map(|at| at.0));
        words[STEP_WORD_START] = word_of(self.start.map(|at| at.0));
        words[STEP_WORD_END] = word_of(self.end.map(|at| at.0));
        words[STEP_WORD_PACKED] = packed;
        words[STEP_WORD_LOT] = self.lot;
        words[STEP_WORD_SLEPT] = self.slept;
        words[STEP_WORD_DURATION] = self.duration_ns;
        for (out, word) in out.iter_mut().zip(words) {
            *out = word;
        }
    }

    fn from_words(words: &[u64]) -> Self {
        let word = |at: usize| words.get(at).copied().unwrap_or_default();
        let packed = word(STEP_WORD_PACKED);
        Self {
            tick: word(STEP_WORD_TICK),
            due: at_of(word(STEP_WORD_DUE)),
            start: at_of(word(STEP_WORD_START)),
            end: at_of(word(STEP_WORD_END)),
            flags: (packed & 0xFF) as u8,
            rank: ((packed >> RANK_SHIFT) & 0xFFFF) as u16,
            commands: (packed >> COMMANDS_SHIFT) as u32,
            lot: word(STEP_WORD_LOT),
            slept: word(STEP_WORD_SLEPT),
            duration_ns: word(STEP_WORD_DURATION),
        }
    }
}

/// Fixed (structure): the turns of a post at most: the one writer frees the place it fills, so
/// the second turn always finds it.
const POST_TURNS: usize = 2;

/// A ring handed to the readers, with the number its first record follows: the numbers of
/// the history go on from one ring to the next.
struct PostedRing<R: FixedRecord> {
    reader: RingReader<R>,
    base: u64,
}

impl<R: FixedRecord> PostedRing<R> {
    /// The number of its newest record, in the numbers of the history.
    fn newest(&self) -> u64 {
        self.base + self.reader.newest()
    }

    /// The number before the oldest record it may still hold.
    fn oldest_after(&self) -> u64 {
        let capacity = u64::try_from(self.reader.capacity()).unwrap_or(u64::MAX);
        self.base + self.reader.newest().saturating_sub(capacity)
    }
}

/// The rings the readers hold: the newest and the one before it, whose records a read that
/// began before the change still finds.
struct PostReaders<R: FixedRecord> {
    current: Option<PostedRing<R>>,
    previous: Option<PostedRing<R>>,
}

/// The box of the history of one track number, or of one place of a stage, posted once in the
/// table the board shares (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/010-reglages.md`
/// A17.157 (c)): the writer hands a ring reserved anew through a lock-free queue of
/// one place; the readers alone take the lock of the rings they hold, on the thread of the caller.
pub(crate) struct HistoryPost<R: FixedRecord = StepRecord> {
    fresh: BoundedQueue<PostedRing<R>>,
    readers: Mutex<PostReaders<R>>,
    /// The number the ring of the next track born at this number follows: written when a
    /// track leaves it, so that the numbers of the history never go back.
    next_base: AtomicU64,
}

/// `frame.history.read_limit` and `frame.history.read_limit_max`, global settings, as the
/// copies of the worlds last said them: what every read of the history takes, of a track, of its
/// quotas or of a stage. Kept once, shared by the conductor, the writers of the tracks and the
/// board, so that a read never depends on a track being there. Only the copies of the main
/// track write them, or those of any track while there is none: a track whose copies lag never
/// takes them back to older values.
pub(crate) struct HistoryLimits {
    read_limit: AtomicU32,
    read_limit_max: AtomicU32,
    /// The number of the main track, `NO_MAIN` while there is none.
    main: AtomicU32,
}

/// Fixed (format): the word of `HistoryLimits::main` while the loop has no main track.
const NO_MAIN: u32 = u32::MAX;

impl HistoryLimits {
    /// The declared values, until a copy says others.
    pub(crate) fn new() -> Self {
        let defaults = FrameHistorySettings::default();
        Self {
            read_limit: AtomicU32::new(defaults.read_limit),
            read_limit_max: AtomicU32::new(defaults.read_limit_max),
            main: AtomicU32::new(NO_MAIN),
        }
    }

    /// The main track is `main`: its copies alone say the limits from now. Off the steady
    /// state.
    pub(crate) fn follow_main(&self, main: Option<TrackId>) {
        let word = main.map_or(NO_MAIN, |main| u32::from(main.to_raw()));
        self.main.store(word, Ordering::Relaxed);
    }

    /// The records a read takes when it names no limit, and the most it takes.
    pub(crate) fn limits(&self) -> (u32, u32) {
        (
            self.read_limit.load(Ordering::Relaxed),
            self.read_limit_max.load(Ordering::Relaxed),
        )
    }

    /// `limit` and `most` as a copy of the track `from` says them; a value it does not hold
    /// stays, and a track other than the main one changes nothing.
    pub(crate) fn follow(&self, from: TrackId, limit: Option<u32>, most: Option<u32>) {
        let main = self.main.load(Ordering::Relaxed);
        if main != NO_MAIN && main != u32::from(from.to_raw()) {
            return;
        }
        if let Some(limit) = limit {
            self.read_limit.store(limit, Ordering::Relaxed);
        }
        if let Some(most) = most {
            self.read_limit_max.store(most, Ordering::Relaxed);
        }
    }
}

/// What a read of the history did.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct HistoryRead {
    /// The number to read after next time.
    pub(crate) last: u64,
    /// The records after the number asked no longer held: a gap, never a silence.
    pub(crate) lost: u64,
}

impl<R: FixedRecord> HistoryPost<R> {
    /// An empty box: no ring yet.
    pub(crate) fn new() -> Self {
        Self {
            fresh: BoundedQueue::new(NonZeroUsize::MIN),
            readers: Mutex::new(PostReaders {
                current: None,
                previous: None,
            }),
            next_base: AtomicU64::new(0),
        }
    }

    /// Hands `ring`, whose first record follows `base`, to the readers. The writer is alone:
    /// a ring no read took yet is taken back first, and its records are said lost.
    fn post(&self, mut ring: PostedRing<R>) {
        for _ in 0..POST_TURNS {
            match self.fresh.push(ring) {
                Ok(()) => return,
                Err(back) => {
                    ring = back;
                    let _ = self.fresh.pop();
                }
            }
        }
    }

    /// Reads, oldest first, the records numbered after `after` (by default, the oldest still
    /// held), at most `limit`, each with its number, on the thread of the caller.
    pub(crate) fn read(
        &self,
        after: Option<u64>,
        limit: usize,
        mut visit: impl FnMut(u64, R),
    ) -> HistoryRead {
        let mut readers = match self.readers.lock() {
            Ok(readers) => readers,
            Err(poisoned) => poisoned.into_inner(),
        };
        while let Some(ring) = self.fresh.pop() {
            readers.previous = readers.current.replace(ring);
        }
        let first = readers.previous.as_ref().or(readers.current.as_ref());
        let mut cursor = after.unwrap_or_else(|| first.map_or(0, PostedRing::oldest_after));
        let mut lost = 0;
        let mut left = limit;
        for ring in [readers.previous.as_ref(), readers.current.as_ref()]
            .into_iter()
            .flatten()
        {
            if left == 0 {
                break;
            }
            if cursor >= ring.newest() {
                continue;
            }
            if cursor < ring.base {
                lost += ring.base - cursor;
                cursor = ring.base;
            }
            let read = ring
                .reader
                .read_after_while(cursor - ring.base, |sequence, record| {
                    visit(ring.base + sequence, record);
                    left -= 1;
                    if left == 0 {
                        ControlFlow::Break(())
                    } else {
                        ControlFlow::Continue(())
                    }
                });
            lost += read.missed;
            cursor = ring.base + read.last;
        }
        HistoryRead { last: cursor, lost }
    }
}

/// `frame.fingerprint.every_ticks` as the copies of `world` say it; `None` where they hold no
/// copy of it.
pub(crate) fn every_ticks(world: &World) -> Option<u32> {
    read_copy(world, FrameFingerprintSettings::DECL, |copy| {
        copy.read(FrameFingerprintSettings::EVERY_TICKS.field)
            .as_unsigned()
            .and_then(|value| u32::try_from(value).ok())
    })
}

/// The records a ring of the steps of a track at `rate` holds for `span_ms`: ⌈`span_ms` ×
/// rate ÷ 1 000⌉, at least one.
pub(crate) fn steps_for(span_ms: u32, rate: Rate) -> NonZeroUsize {
    let num = u128::from(span_ms) * u128::from(rate.num());
    let den = u128::from(rate.den()) * u128::from(t3dd_base::MS_PER_SECOND);
    let records = num.div_ceil(den.max(1));
    usize::try_from(records)
        .ok()
        .and_then(NonZeroUsize::new)
        .unwrap_or(NonZeroUsize::MIN)
}

/// The writing end of one ring of a history, with the number its first record follows and the
/// box it is handed to the readers through.
pub(crate) struct HistoryRing<R: FixedRecord> {
    ring: SequencedRing<R>,
    /// The number the first record of the ring follows.
    base: u64,
    post: Arc<HistoryPost<R>>,
}

impl<R: FixedRecord> HistoryRing<R> {
    /// A ring of `capacity` records, handed to the readers through `post`, its numbers after
    /// those of the ring the box held before. Off the steady state: the ring is reserved here.
    pub(crate) fn new(capacity: NonZeroUsize, post: Arc<HistoryPost<R>>) -> Self {
        let ring = SequencedRing::new(capacity);
        let base = post.next_base.load(Ordering::Acquire);
        post.post(PostedRing {
            reader: ring.reader(),
            base,
        });
        Self { ring, base, post }
    }

    /// Its box leaves this ring: the next ring posted there numbers its records after this
    /// one's.
    pub(crate) fn retire(&self) {
        self.post
            .next_base
            .store(self.base + self.ring.newest(), Ordering::Release);
    }

    /// Takes `ring`, reserved anew, in place of its own, which it gives back: the box hands the
    /// new one to the readers, its numbers after those of the ring before, through the queue of
    /// one place; no lock, no allocation
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/014-decoupage-en-lots.md` A67.8).
    pub(crate) fn take_anew(&mut self, ring: SequencedRing<R>) -> SequencedRing<R> {
        self.base += self.ring.newest();
        self.post.post(PostedRing {
            reader: ring.reader(),
            base: self.base,
        });
        core::mem::replace(&mut self.ring, ring)
    }

    /// Its ring reserved anew for `capacity` records, the ring before dropped here. Off the
    /// steps.
    pub(crate) fn reserve_anew(&mut self, capacity: NonZeroUsize) {
        drop(self.take_anew(SequencedRing::new(capacity)));
    }

    /// Writes `record`: its words and the two barriers of the ring.
    #[inline]
    pub(crate) fn push(&mut self, record: R) {
        self.ring.push(record);
    }
}

/// The writer of the history of a track, in the carrier of its lots, with what node 1 noted of
/// the step under way.
pub(crate) struct StepHistory {
    ring: HistoryRing<StepRecord>,
    /// The history of the quotas of its families, reserved with it.
    quotas: Option<QuotaHistory>,
    /// The history of the fingerprints of its world, reserved with it.
    prints: Option<PrintHistory>,
    /// The limits of the reads, shared, which its copies say, and its track: none, not
    /// followed.
    limits: Option<(Arc<HistoryLimits>, TrackId)>,
    clock: MonotonicClock,
    /// `frame.history.step_times`, as the copies of the world last said it.
    step_times: bool,
    /// The number of the lot of steps under way.
    lot: u64,
    /// The rank of the next step in its lot.
    rank: u16,
    /// The steps the track slept, all told, when its last lot of steps was launched.
    slept_seen: u64,
    /// The steps skipped asleep just before the next step written.
    slept: u64,
    /// Under `realtime`, what the instant each step of the lot is due at is computed from.
    due: Option<(RealAnchor, RateAnchor)>,
    /// What node 1 noted of the step under way.
    start: Option<Nanos>,
    settings: bool,
    commands: u32,
}

impl StepHistory {
    /// The writer of a ring of `capacity` records, handed to the readers through `post`, its
    /// hours read on `clock` when `step_times` is on. Off the steady state: the ring is
    /// reserved here.
    pub(crate) fn new(
        capacity: NonZeroUsize,
        post: Arc<HistoryPost>,
        clock: MonotonicClock,
        step_times: bool,
    ) -> Self {
        Self {
            ring: HistoryRing::new(capacity, post),
            quotas: None,
            prints: None,
            limits: None,
            clock,
            step_times,
            lot: 0,
            rank: 0,
            slept_seen: 0,
            slept: 0,
            due: None,
            start: None,
            settings: false,
            commands: 0,
        }
    }

    /// The track leaves its number: the next track born there numbers its history after this
    /// one. Off the steady state.
    pub(crate) fn retire(&self) {
        self.ring.retire();
        if let Some(quotas) = &self.quotas {
            quotas.retire();
        }
        if let Some(prints) = &self.prints {
            prints.retire();
        }
    }

    /// Its rings reserved anew for `steps` steps, the rings before dropped here: node S6, in a
    /// lot of service, off the steps
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/014-decoupage-en-lots.md` A67.8).
    /// The ring of the quotas keeps the families it follows (`follow_families`).
    pub(crate) fn reserve_anew(&mut self, steps: NonZeroUsize) {
        self.ring.reserve_anew(steps);
        if let Some(quotas) = self.quotas.as_mut() {
            quotas.reserve_anew(steps);
        }
        if let Some(prints) = self.prints.as_mut() {
            prints.reserve_anew(steps);
        }
    }

    /// A graph of the steps bound with `families` families: the history of the quotas follows
    /// them, its ring grown when they are more than it holds. Node S6, off the steps.
    pub(crate) fn follow_families(&mut self, families: usize) {
        if let Some(quotas) = self.quotas.as_mut() {
            quotas.follow_families(families);
        }
    }

    /// Writes the limits of the reads its copies say in `limits`, shared by every read. Off the
    /// steady state.
    pub(crate) fn with_limits(&mut self, limits: Arc<HistoryLimits>, track: TrackId) {
        self.limits = Some((limits, track));
    }

    /// Keeps the history of the quotas of the families of the track in `quotas`. Off the steady
    /// state.
    pub(crate) fn with_quotas(&mut self, quotas: QuotaHistory) {
        self.quotas = Some(quotas);
    }

    /// Keeps the history of the fingerprints of the world of the track in `prints`. Off the
    /// steady state.
    pub(crate) fn with_prints(&mut self, prints: PrintHistory) {
        self.prints = Some(prints);
    }

    /// Node 10, at the end of step `tick` of `world`: its fingerprint written when
    /// `frame.fingerprint.every_ticks` divides `tick`.
    #[inline]
    pub(crate) fn note_print(&mut self, tick: TickIndex, world: &World) {
        if let Some(prints) = self.prints.as_mut() {
            prints.note(tick, world);
        }
    }

    /// The writer of the history of the quotas, when the track has families.
    #[inline]
    pub(crate) fn quotas_mut(&mut self) -> Option<&mut QuotaHistory> {
        self.quotas.as_mut()
    }

    /// The settings `frame.history.*` as the copies of `world` say them now, at the birth of the
    /// track, after a version was applied or when a boundary opens: whether the hours are noted,
    /// and the limits of a read. A value the copies do not hold stays as it was. Off the steps:
    /// at the birth of the track, at a version applied (node 1, in a lot) or at the opening of a
    /// boundary (off the frame). Whether the ring of
    /// the fingerprints asks a reserve anew, which the opening of a boundary or the next lot of
    /// service makes (`reserve_short`).
    pub(crate) fn follow(&mut self, world: &World) -> bool {
        let read = read_copy(world, FrameHistorySettings::DECL, |copy| {
            let limit_of = |setting: SettingRef| {
                copy.read(setting.field)
                    .as_unsigned()
                    .and_then(|value| u32::try_from(value).ok())
            };
            Some((
                copy.read(FrameHistorySettings::STEP_TIMES.field).as_bool(),
                limit_of(FrameHistorySettings::READ_LIMIT),
                limit_of(FrameHistorySettings::READ_LIMIT_MAX),
            ))
        });
        let short = if let Some(prints) = self.prints.as_mut()
            && let Some(every) = every_ticks(world)
        {
            prints.follow(every)
        } else {
            false
        };
        let Some((step_times, limit, most)) = read else {
            return short;
        };
        if let Some(step_times) = step_times {
            self.step_times = step_times;
        }
        if let Some((limits, track)) = &self.limits {
            limits.follow(*track, limit, most);
        }
        short
    }

    /// The ring of the fingerprints reserved anew when its interval asks more records than it
    /// holds: node S6, in a lot of service, or the opening of a boundary; off the steps either
    /// way. Whether it reserved.
    pub(crate) fn reserve_short(&mut self) -> bool {
        self.prints
            .as_mut()
            .is_some_and(PrintHistory::reserve_short)
    }

    /// The interval of the fingerprints in force and the records their ring holds, when the
    /// track keeps them.
    #[cfg(test)]
    pub(crate) fn print_shape(&self) -> Option<(u32, NonZeroUsize)> {
        self.prints.as_ref().map(PrintHistory::shape)
    }

    /// Whether the hours of the steps are noted.
    pub(crate) fn step_times(&self) -> bool {
        self.step_times
    }

    /// A lot of `ticks` steps is launched; the track slept `slept_total` steps since it was
    /// born; `due`, under `realtime`, what the instants of its steps are computed from. A few
    /// integer operations.
    #[inline]
    pub(crate) fn begin_lot(
        &mut self,
        ticks: u32,
        slept_total: u64,
        due: Option<(RealAnchor, RateAnchor)>,
    ) {
        if ticks == 0 {
            return;
        }
        self.lot += 1;
        self.rank = 0;
        self.slept = slept_total.saturating_sub(self.slept_seen);
        self.slept_seen = slept_total;
        self.due = due;
    }

    /// Node 1 opens a step: one read of the clock when the hours are noted.
    #[inline]
    pub(crate) fn open_step(&mut self) {
        self.start = self.step_times.then(|| self.clock.now());
    }

    /// Node 1, its boundary played: the calls the boundaries of the step applied, `commands`.
    #[inline]
    pub(crate) fn note_boundary(&mut self, commands: u32) {
        self.commands = commands;
    }

    /// A version of the settings was applied at a boundary of the step to play next: kept for the
    /// record of that step, which a later lot may open (a track paused, or held by a replay, applies
    /// it in a lot without a step).
    #[inline]
    pub(crate) fn note_settings(&mut self) {
        self.settings = true;
    }

    /// Writes the record of step `tick` of `duration_ns`, which `wrote` the world or not, or
    /// which a pause `cut` before it was played: node 10, or node 1 for a cut. Eight words and
    /// the barriers of the ring, plus one read of the clock when the hours are noted.
    #[inline]
    pub(crate) fn close_step(&mut self, tick: TickIndex, wrote: bool, cut: bool, duration_ns: u64) {
        let mut flags = 0;
        if wrote {
            flags |= FLAG_WROTE;
        }
        if self.settings {
            flags |= FLAG_SETTINGS;
        }
        if cut {
            flags |= FLAG_CUT;
        }
        let end = (self.step_times && !cut).then(|| self.clock.now());
        let due = self
            .due
            .map(|(real, anchor)| real.real_at(tick_start(anchor, tick)));
        self.ring.push(StepRecord {
            tick: tick.0,
            due,
            start: self.start,
            end,
            flags,
            rank: self.rank,
            commands: self.commands,
            lot: self.lot,
            slept: self.slept,
            duration_ns,
        });
        self.rank = self.rank.saturating_add(1);
        self.slept = 0;
        self.start = None;
        self.settings = false;
        self.commands = 0;
    }

    /// Node S2 writes the record of a pass of the global commands, after step `tick`, which
    /// applied `commands` of them. No read of the clock.
    #[inline]
    pub(crate) fn write_service(&mut self, tick: TickIndex, commands: u32) {
        self.ring.push(StepRecord {
            tick: tick.0,
            flags: FLAG_SERVICE,
            commands,
            lot: self.lot,
            ..StepRecord::default()
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A record of step `tick`.
    fn step(tick: u64) -> StepRecord {
        StepRecord {
            tick,
            due: Some(Nanos(tick * 10)),
            start: None,
            end: Some(Nanos(7)),
            flags: FLAG_WROTE | FLAG_CUT,
            rank: 513,
            commands: u32::MAX,
            lot: 3,
            slept: 9,
            duration_ns: 8_333_333,
        }
    }

    /// The ticks a read gives, and what it says.
    fn ticks(
        post: &HistoryPost,
        after: Option<u64>,
        limit: usize,
    ) -> (Vec<(u64, u64)>, HistoryRead) {
        let mut seen = Vec::new();
        let read = post.read(after, limit, |number, record| {
            seen.push((number, record.tick))
        });
        (seen, read)
    }

    #[test]
    fn a_record_reads_back_whole() {
        let record = step(42);
        let mut words = StepRecord::EMPTY_WORDS;
        record.to_words(&mut words);
        assert_eq!(StepRecord::from_words(&words), record);
    }

    #[test]
    fn a_ring_holds_the_steps_of_its_span() {
        assert_eq!(steps_for(16_000, Rate::whole(120)).get(), 1_920);
        assert_eq!(steps_for(1_000, Rate::new_const(1, 3)).get(), 1);
        assert_eq!(steps_for(1_001, Rate::whole(1)).get(), 2);
    }

    /// A ring reserved anew goes on from the numbers of the one before; a read that began in
    /// the old ring reads on into the new one, and what neither holds is said lost.
    #[test]
    fn numbers_go_on_from_one_ring_to_the_next() {
        let post = Arc::new(HistoryPost::new());
        let clock = MonotonicClock::start();
        let mut first = StepHistory::new(
            NonZeroUsize::new(4).unwrap_or(NonZeroUsize::MIN),
            Arc::clone(&post),
            clock,
            false,
        );
        for tick in 0..6 {
            first.begin_lot(1, 0, None);
            first.open_step();
            first.close_step(TickIndex(tick), true, false, 1);
        }
        // By default, from the oldest still held: steps 2 to 5.
        let (seen, read) = ticks(&post, None, 100);
        assert_eq!(seen, [(3, 2), (4, 3), (5, 4), (6, 5)]);
        assert_eq!(read, HistoryRead { last: 6, lost: 0 });
        // From the start: two lost.
        let (_, read) = ticks(&post, Some(0), 100);
        assert_eq!(read.lost, 2);
        // The ring reserved anew: the next track at this number goes on after six.
        first.retire();
        let mut second = StepHistory::new(
            NonZeroUsize::new(8).unwrap_or(NonZeroUsize::MIN),
            Arc::clone(&post),
            clock,
            false,
        );
        second.write_service(TickIndex(6), 2);
        let (seen, read) = ticks(&post, Some(4), 100);
        assert_eq!(seen, [(5, 4), (6, 5), (7, 6)]);
        assert_eq!(read, HistoryRead { last: 7, lost: 0 });
        // A limit stops the read where it stopped.
        let (seen, read) = ticks(&post, Some(4), 2);
        assert_eq!(seen, [(5, 4), (6, 5)]);
        assert_eq!(read.last, 6);
    }

    /// A ring no read took is taken back by the writer: the place of the queue is one.
    #[test]
    fn a_ring_no_read_took_is_replaced() {
        let post = Arc::new(HistoryPost::new());
        let clock = MonotonicClock::start();
        let mut first = StepHistory::new(NonZeroUsize::MIN, Arc::clone(&post), clock, false);
        first.write_service(TickIndex(1), 0);
        first.retire();
        let mut second = StepHistory::new(NonZeroUsize::MIN, Arc::clone(&post), clock, false);
        second.write_service(TickIndex(2), 0);
        let (seen, read) = ticks(&post, Some(0), 10);
        assert_eq!(seen, [(2, 2)]);
        assert_eq!(read, HistoryRead { last: 2, lost: 1 });
    }

    /// The hours are noted only when asked, and a step cut is never ended.
    #[test]
    fn hours_are_noted_only_when_asked() {
        let post = Arc::new(HistoryPost::new());
        let clock = MonotonicClock::start();
        let mut history = StepHistory::new(
            NonZeroUsize::new(4).unwrap_or(NonZeroUsize::MIN),
            Arc::clone(&post),
            clock,
            false,
        );
        history.begin_lot(2, 5, None);
        // Applied in a lot without a step, before the step opens.
        history.note_settings();
        history.open_step();
        history.note_boundary(3);
        history.close_step(TickIndex(10), false, false, 1);
        history.step_times = true;
        history.open_step();
        history.close_step(TickIndex(11), false, true, 1);
        let mut records = Vec::new();
        let _ = post.read(Some(0), 10, |_, record| records.push(record));
        let [first, second] = records.as_slice() else {
            panic!("two records: {records:?}");
        };
        assert_eq!((first.start, first.end), (None, None));
        assert_eq!(
            (first.flags, first.commands, first.slept, first.rank),
            (FLAG_SETTINGS, 3, 5, 0)
        );
        assert!(second.start.is_some() && second.end.is_none());
        assert_eq!((second.flags, second.rank, second.slept), (FLAG_CUT, 1, 0));
    }

    /// The limits of the reads follow the copies of the main track alone, or of any track while
    /// there is none: a track whose copies lag never takes them back.
    #[test]
    fn the_limits_follow_the_main_track_alone() {
        let limits = HistoryLimits::new();
        let (main, other) = (TrackId::from_raw(0), TrackId::from_raw(1));
        limits.follow(other, Some(7), Some(9));
        assert_eq!(
            limits.limits(),
            (7, 9),
            "no main track: any track says them"
        );
        limits.follow_main(Some(main));
        limits.follow(main, Some(11), Some(13));
        limits.follow(other, Some(7), Some(9));
        assert_eq!(
            limits.limits(),
            (11, 13),
            "the other track lags: nothing taken back"
        );
    }
}
