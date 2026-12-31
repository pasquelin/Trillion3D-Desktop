//! The kept tapes (§3.10, "Keep"): a finished tape the render graph takes again, as it is, for
//! a pass that did not change, and its native form, submitted again image after image.
//!
//! **A kept tape** holds the chunks it was written in, and none more: keeping takes nothing
//! from the reservoir. Its pushed data are words of its own chunks, lasting by construction. A
//! tape that writes a case of reading back is never kept (`gpu.kept_tape_writes_readback`,
//! §3.13), nor one that reads the upload ring (`gpu.kept_tape_names_upload_ring`): each
//! submission again would write the case without anyone asking it, or read bytes the ring gave
//! to another image since.
//!
//! **Its part.** Keeping takes, by one atomic operation, a part of the kept table, reserved with
//! the reservoir of chunks at the opening (`gpu.kept.max_tapes` parts): the shape of the tape
//! (plain data), a word of its holders, the state of its form and the cell of its form. None
//! free, the tape is kept without a part, never gets a form and is encoded at each image. The
//! tape gives up its chunks to the part; whoever ends the last hold (the tape that drops, the
//! service point that ends a request) gives the chunks back by the shape, lets the form go and
//! frees the part. Nothing is allocated after the opening.
//!
//! **Its native form** (`KeptBatch`) is made by the realization (`SubmitBackend::encode_kept`),
//! at the service point of the module, off the image: the plan of an image asks it, the service
//! point makes the forms asked within `gpu.kept.service_budget_us`. A form is faithful to its
//! tape or does not exist: refused for a fault of the tape, it is never asked again; for want of
//! room, it is asked again once a service point gave a form back; for want of residence, after a
//! back-off that doubles at each refusal in a row, up to `gpu.kept.residence_retry_max_points`
//! service points.
//! The data its tape pushes are kept with it (`PushedHome::NativeForm`), copied once at its making: an
//! image that submits it takes nothing from the upload ring. Its end is that of an object: when its part
//! ends, or when it names an object retired since (`KeptStale::Stale`), the form enters the
//! queue of the forms in retreat, reserved at the opening for `gpu.kept.max_tapes` ×
//! `gpu.images_in_flight_capacity` forms, and asks the service of the module. The service point
//! retires each (`ObjectBackend::retire`) and releases it (`ObjectBackend::release`) once the
//! card passed its last submission; a form the card has not passed yet stays in the queue. A
//! form never goes through the queue of the retirements of the objects.

use core::num::NonZeroUsize;
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Instant;

use atomic_refcell::{AtomicRef, AtomicRefCell};
use t3dd_base::HasErrorCode;
use t3dd_collections::BoundedQueue;
use t3dd_journal::journal;
use t3dd_module::ServiceRequester;

use crate::backend::objects::{NativeQueue, NativeSlot, Released};
use crate::backend::submit::{DeclaredEntry, KeptBatch, KeptStale};
use crate::device::GpuDevice;
use crate::model::error::{GpuError, codes};
use crate::module::GPU_CHANNEL;
use crate::retire::widen;
use crate::tape::chunk_pool::ChunkPool;
use crate::tape::recorder::{CommandTape, TapeShape};
use crate::verify::entry::declared_entry_of;

/// Fixed (structure): the mark of the kept tape in the word of the holders of its part.
const HELD_BY_TAPE: u32 = 1;
/// Fixed (structure): the mark of a request of its form in the word of the holders.
const HELD_BY_ASK: u32 = 1 << 1;
/// Fixed (structure): one deposit that names its form, counted in the high bits of the word of
/// the holders.
const HELD_BY_DEPOSIT: u32 = 1 << 2;
/// Fixed (structure): the bits of the count of the deposits in the word of the holders.
const DEPOSITS: u32 = !(HELD_BY_TAPE | HELD_BY_ASK);

/// Fixed (format): the bits of the kind of a state of a form, the lowest of its word.
const KIND_MASK: u64 = 0xFF;
/// Fixed (format): where the refusals in a row for want of residence start in the word.
const REFUSALS_SHIFT: u32 = 8;
/// Fixed (format): the bits of the refusals in a row, the most a word holds.
const REFUSALS_MASK: u64 = 0xFF;
/// Fixed (format): the kind of a form never asked.
const KIND_UNASKED: u64 = 0;
/// Fixed (format): the kind of a form asked.
const KIND_ASKED: u64 = 1;
/// Fixed (format): the kind of a form made.
const KIND_MADE: u64 = 2;
/// Fixed (format): the kind of a form refused for a fault of its tape.
const KIND_FAULTY: u64 = 3;
/// Fixed (format): the kind of a form refused for want of room.
const KIND_WANTS_ROOM: u64 = 4;
/// Fixed (format): the kind of a form refused for want of residence.
const KIND_WANTS_RESIDENCE: u64 = 5;
/// Fixed (format): the kind of a form a plan found stale while a deposit names it.
const KIND_STALE_HELD: u64 = 6;

/// The state of the form of a part, in one atomic word.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum FormState {
    /// No form, never asked.
    Unasked,
    /// Asked, waiting for the service point; `refusals` its refusals in a row for want of
    /// residence before this request.
    Asked { refusals: u32 },
    /// Made: its cell holds it.
    Made,
    /// Refused for a fault of the tape: never asked again.
    Faulty,
    /// Refused for want of room; `seen` the word of retry of room read at the refusal.
    WantsRoom { seen: u32 },
    /// Refused for want of residence; `seen` the word of retry of residence read at the
    /// refusal, `refusals` its refusals in a row.
    WantsResidence { seen: u32, refusals: u32 },
    /// Found stale by a plan while a deposit names it: kept in its cell until the last deposit
    /// is submitted, then put in retreat and asked again.
    StaleHeld,
}

impl FormState {
    /// Its word.
    fn pack(self) -> u64 {
        let (kind, refusals, seen) = match self {
            Self::Unasked => (KIND_UNASKED, 0, 0),
            Self::Asked { refusals } => (KIND_ASKED, refusals, 0),
            Self::Made => (KIND_MADE, 0, 0),
            Self::Faulty => (KIND_FAULTY, 0, 0),
            Self::WantsRoom { seen } => (KIND_WANTS_ROOM, 0, seen),
            Self::WantsResidence { seen, refusals } => (KIND_WANTS_RESIDENCE, refusals, seen),
            Self::StaleHeld => (KIND_STALE_HELD, 0, 0),
        };
        // The value of a word of retry, read at the refusal, in the high half.
        kind | (u64::from(refusals) & REFUSALS_MASK) << REFUSALS_SHIFT
            | t3dd_base::word_of_halves(0, seen)
    }

    /// The state of `word`.
    fn unpack(word: u64) -> Self {
        let refusals = u32::try_from(word >> REFUSALS_SHIFT & REFUSALS_MASK).unwrap_or(0);
        let seen = t3dd_base::high_half(word);
        match word & KIND_MASK {
            KIND_ASKED => Self::Asked { refusals },
            KIND_MADE => Self::Made,
            KIND_FAULTY => Self::Faulty,
            KIND_WANTS_ROOM => Self::WantsRoom { seen },
            KIND_WANTS_RESIDENCE => Self::WantsResidence { seen, refusals },
            KIND_STALE_HELD => Self::StaleHeld,
            _ => Self::Unasked,
        }
    }
}

/// The most refusals in a row a state holds.
fn refusals_capped(refusals: u32) -> u32 {
    refusals.min(t3dd_base::saturated_u32_of(REFUSALS_MASK))
}

/// A part of the kept table: what a kept tape, the requests of its form and the deposits that
/// name it share.
#[derive(Debug)]
pub(crate) struct KeptPart {
    /// The holders: the mark of the tape, the mark of a request, the count of the deposits.
    holders: AtomicU32,
    /// The state of its form (`FormState`).
    state: AtomicU64,
    /// Whether the plan of the image in progress chose its form, written by the first pass of
    /// the plan, read by the second and by the encoding: the state may change between the two,
    /// the choice not.
    chosen: AtomicBool,
    /// The shape of its tape, written by `keep`, taken by whoever ends the part.
    shape: AtomicRefCell<Option<TapeShape>>,
    /// Its form once made.
    form: AtomicRefCell<Option<KeptForm>>,
}

impl KeptPart {
    /// A free part.
    fn new() -> Self {
        Self {
            holders: AtomicU32::new(0),
            state: AtomicU64::new(FormState::Unasked.pack()),
            chosen: AtomicBool::new(false),
            shape: AtomicRefCell::new(None),
            form: AtomicRefCell::new(None),
        }
    }
}

/// The kept table of a device: its parts, the queue of their free indices and the queue of the
/// forms asked, all reserved at the opening, and the two words of retry.
#[derive(Debug)]
pub(crate) struct KeptParts {
    parts: Box<[KeptPart]>,
    free: BoundedQueue<u32>,
    asked: BoundedQueue<u32>,
    /// Moved by a service point that gave a form back: a form refused for want of room is
    /// asked again.
    room: AtomicU32,
    /// Moved by each service point while a form waits for residence.
    residence: AtomicU32,
    /// The forms waiting for residence now.
    residence_waiting: AtomicU32,
    /// `gpu.kept.residence_retry_max_points`: the most advances of `residence` between two tries.
    residence_retry_max: u32,
    /// The forms a realization refused for its kept reservoir empty, since the opening.
    pools_empty: AtomicU64,
}

impl KeptParts {
    /// The table of `count` parts, every place reserved now, whose forms refused for want of
    /// residence wait `residence_retry_max` service points at most between two tries.
    pub(crate) fn new(count: u32, residence_retry_max: u32) -> Self {
        let places = NonZeroUsize::new(widen(count)).unwrap_or(NonZeroUsize::MIN);
        let free = BoundedQueue::new(places);
        for index in 0..count {
            // The queue holds every part: none is refused.
            let _ = free.push(index);
        }
        Self {
            parts: (0..count).map(|_| KeptPart::new()).collect(),
            free,
            asked: BoundedQueue::new(places),
            room: AtomicU32::new(0),
            residence: AtomicU32::new(0),
            residence_waiting: AtomicU32::new(0),
            residence_retry_max,
            pools_empty: AtomicU64::new(0),
        }
    }

    /// The part `index`.
    fn part(&self, index: u32) -> Option<&KeptPart> {
        self.parts.get(widen(index))
    }

    /// Takes a free part for a tape of `shape`, held by the tape: one pop; `None` when none is
    /// free.
    fn take(&self, shape: TapeShape) -> Option<u32> {
        let index = self.free.pop()?;
        let part = self.part(index)?;
        let Ok(mut held) = part.shape.try_borrow_mut() else {
            // A free part is borrowed by nobody: a fault of the layer, the part kept free.
            let _ = self.free.push(index);
            return None;
        };
        *held = Some(shape);
        drop(held);
        part.state
            .store(FormState::Unasked.pack(), Ordering::Relaxed);
        part.chosen.store(false, Ordering::Relaxed);
        // Release: the shape before the hold any later holder reads.
        part.holders.store(HELD_BY_TAPE, Ordering::Release);
        Some(index)
    }

    /// Whether a form in `state` is to ask: never asked, or refused for a want that the word of
    /// its retry says may have passed.
    fn wants_asking(&self, state: FormState) -> bool {
        match state {
            FormState::Unasked => true,
            FormState::WantsRoom { seen } => self.room.load(Ordering::Acquire) != seen,
            FormState::WantsResidence { seen, refusals } => {
                // At least 2^(k − 1) advances of the word since the refusal, k ≥ 1 the refusals
                // in a row: tried again at the service points 1, 3, 7… after a first refusal; never
                // more than the cap, so that a form resident again is made soon.
                let wait = 1_u32
                    .checked_shl(refusals.saturating_sub(1))
                    .unwrap_or(u32::MAX)
                    .min(self.residence_retry_max);
                self.residence.load(Ordering::Acquire).wrapping_sub(seen) >= wait
            }
            FormState::Asked { .. }
            | FormState::Made
            | FormState::Faulty
            | FormState::StaleHeld => false,
        }
    }

    /// The form of the part `index`, read under the guard of a borrow, if it has one.
    pub(crate) fn form_of(&self, index: u32) -> Option<AtomicRef<'_, KeptBatch>> {
        let form = self.part(index)?.form.try_borrow().ok()?;
        AtomicRef::filter_map(form, |form| form.as_ref().map(|form| &form.batch))
    }

    /// The form of the part `index`, refused `Stale` by the verification of a plan: put in
    /// retreat and asked again; while a deposit names it, left in its cell, marked, for whoever
    /// ends the last deposit. `true` when a request entered.
    fn retreat_stale(&self, index: u32) -> bool {
        let Some(part) = self.part(index) else {
            return false;
        };
        let made = FormState::Made.pack();
        if part.holders.load(Ordering::Acquire) & DEPOSITS != 0 {
            // Lost to another change of state: that one leads the form.
            let _ = part.state.compare_exchange(
                made,
                FormState::StaleHeld.pack(),
                Ordering::AcqRel,
                Ordering::Relaxed,
            );
            return false;
        }
        self.retreat_form(index, made)
    }

    /// Puts the form of the part `index`, in the state `from`, in retreat: one compare-exchange
    /// from `from` to never asked, so that one thread alone leads it, the form taken out of its
    /// cell, then asked again while its tape holds the part. `true` when a request entered.
    fn retreat_form(&self, index: u32, from: u64) -> bool {
        let Some(part) = self.part(index) else {
            return false;
        };
        let unasked = FormState::Unasked.pack();
        if part
            .state
            .compare_exchange(from, unasked, Ordering::AcqRel, Ordering::Relaxed)
            .is_err()
        {
            return false;
        }
        let form = match part.form.try_borrow_mut() {
            Ok(mut cell) => cell.take(),
            Err(_) => {
                // A form a plan reads is borrowed by nobody else: a fault of the layer, said;
                // the tape is encoded in its block, and the next form replaces this one.
                journal!(
                    warn,
                    GPU_CHANNEL,
                    "a stale kept form found borrowed: left in its cell, its tape encoded"
                );
                None
            }
        };
        drop(form);
        part.holders.load(Ordering::Acquire) & HELD_BY_TAPE != 0 && self.ask(index)
    }

    /// Asks the form of the part `index` when it is to ask and no request holds the part: a
    /// compare-exchange to asked, the mark of the request, its index pushed in the queue of the
    /// forms asked. `true` when a request entered. A request still held (a service point
    /// between the form published and the end of its request) leaves the form never asked: the
    /// next plan asks it.
    fn ask(&self, index: u32) -> bool {
        let Some(part) = self.part(index) else {
            return false;
        };
        if part.holders.load(Ordering::Acquire) & HELD_BY_ASK != 0 {
            return false;
        }
        let word = part.state.load(Ordering::Acquire);
        let state = FormState::unpack(word);
        if !self.wants_asking(state) {
            return false;
        }
        let refusals = match state {
            FormState::WantsResidence { refusals, .. } => refusals,
            _ => 0,
        };
        let asked = FormState::Asked { refusals }.pack();
        if part
            .state
            .compare_exchange(word, asked, Ordering::AcqRel, Ordering::Relaxed)
            .is_err()
        {
            return false;
        }
        part.holders.fetch_or(HELD_BY_ASK, Ordering::AcqRel);
        if self.asked.push(index).is_err() {
            // The queue full: the request undone, asked again by the next plan.
            part.holders.fetch_and(!HELD_BY_ASK, Ordering::AcqRel);
            part.state.store(word, Ordering::Release);
            return false;
        }
        if matches!(state, FormState::WantsResidence { .. }) {
            self.residence_waiting.fetch_sub(1, Ordering::AcqRel);
        }
        true
    }
}

impl ChunkPool {
    /// Ends the hold `mark` on the part `index`; the last hold ended, gives back the chunks of
    /// its tape by its shape, lets its form go (it enters the retreat) and frees the part.
    fn let_go(&self, index: u32, mark: u32) {
        let parts = &self.kept;
        let Some(part) = parts.part(index) else {
            return;
        };
        if part.holders.fetch_sub(mark, Ordering::AcqRel) != mark {
            return;
        }
        let shape = part
            .shape
            .try_borrow_mut()
            .ok()
            .and_then(|mut shape| shape.take());
        if let Some(shape) = shape {
            self.give_tape(shape.first);
        }
        let form = part
            .form
            .try_borrow_mut()
            .ok()
            .and_then(|mut form| form.take());
        drop(form);
        let ended = part.state.swap(FormState::Unasked.pack(), Ordering::AcqRel);
        if matches!(FormState::unpack(ended), FormState::WantsResidence { .. }) {
            parts.residence_waiting.fetch_sub(1, Ordering::AcqRel);
        }
        // The queue holds every part: none is refused.
        let _ = parts.free.push(index);
    }
}

/// A tape kept from one image to the next, and its part of the kept table, if it took one.
/// Thrown away, it ends its hold on its part: the last holder gives its chunks back and lets its
/// form go.
#[derive(Debug)]
pub struct KeptTape {
    tape: CommandTape,
    part: Option<u32>,
}

impl KeptTape {
    /// Its tape: what is encoded in the batch of an image while it has no native form to
    /// submit again.
    pub fn tape(&self) -> &CommandTape {
        &self.tape
    }

    /// For the tests: asks its native form as the plan of an image of `device` does, when it
    /// has a part and its form is to ask. `true` when a request entered.
    #[cfg(test)]
    pub(crate) fn ask_form(&self, device: &GpuDevice) -> bool {
        let Some(index) = self.part else {
            return false;
        };
        self.tape.is_of(device) && self.tape.pool().kept.ask(index)
    }

    /// For the tests: its native form, read under the guard of a borrow, if it has one.
    #[cfg(test)]
    pub(crate) fn form_guard(&self) -> Option<AtomicRef<'_, KeptBatch>> {
        self.tape.pool().kept.form_of(self.part?)
    }

    /// The first pass of the plan of an image of `device`, for this tape on the native queue
    /// `queue`: asks its form when it is to ask (`asked` set when a request entered); its form
    /// made, reserves first a closure of a block from `closures` when the form `closes` the
    /// current block of its queue, then verifies the form (`SubmitBackend::verify_kept`), which
    /// opens its epoch token. Received, the choice is written in the part, and the part and the
    /// slot of the form returned; refused, the closure comes back to `closures`, a stale form is
    /// put in retreat and asked again, and `None`: the tape is encoded in its block.
    pub(crate) fn choose(
        &self,
        device: &GpuDevice,
        queue: NativeQueue,
        closes: bool,
        closures: &mut u32,
        asked: &mut bool,
    ) -> Option<(u32, NativeSlot)> {
        let index = self.part.filter(|_| self.tape.is_of(device))?;
        let parts = &self.tape.pool().kept;
        let part = parts.part(index)?;
        part.chosen.store(false, Ordering::Relaxed);
        *asked |= parts.ask(index);
        // Acquire, once: the form in its cell before the state that says it made (release).
        let state = part.state.load(Ordering::Acquire);
        match FormState::unpack(state) {
            FormState::Made => {}
            FormState::StaleHeld => {
                // Its last deposit ended before the mark was set: led here. The drainer that
                // ends a deposit leads it too; the compare-exchange from this state in
                // `retreat_form` lets one of the two alone lead it.
                if part.holders.load(Ordering::Acquire) & DEPOSITS == 0 {
                    *asked |= parts.retreat_form(index, state);
                }
                return None;
            }
            _ => return None,
        }
        if closes && *closures == 0 {
            return None;
        }
        let (verified, slot) = {
            let form = parts.form_of(index)?;
            (device.backend_ref().verify_kept(queue, &form), form.slot())
        };
        match verified {
            Ok(()) => {
                if closes {
                    *closures -= 1;
                }
                part.chosen.store(true, Ordering::Relaxed);
                Some((index, slot))
            }
            Err(KeptStale::Stale) => {
                *asked |= parts.retreat_stale(index);
                None
            }
            Err(_) => None,
        }
    }

    /// Whether the plan of the image in progress on `device` chose its form: it enters no
    /// block, its form is resubmitted.
    pub(crate) fn is_chosen(&self, device: &GpuDevice) -> bool {
        self.part
            .filter(|_| self.tape.is_of(device))
            .and_then(|index| self.tape.pool().kept.part(index))
            .is_some_and(|part| part.chosen.load(Ordering::Relaxed))
    }
}

impl Drop for KeptTape {
    fn drop(&mut self) {
        if let Some(index) = self.part {
            self.tape.pool().let_go(index, HELD_BY_TAPE);
        }
    }
}

impl CommandTape {
    /// Keeps the tape, to be submitted again while its pass does not change: nothing is taken
    /// from the reservoir, the tape holds its own chunks; a tape with words takes a part of the
    /// kept table by one atomic operation, and none free, it is kept without a form.
    ///
    /// # Errors
    ///
    /// `gpu.kept_tape_writes_readback` for a tape that writes a case of reading back;
    /// `gpu.kept_tape_names_upload_ring` for one that names the upload ring. The tape is thrown
    /// away, its chunks given back, no part taken.
    pub fn keep(mut self) -> Result<KeptTape, GpuError> {
        if self.writes_readback() {
            return Err(GpuError::KeptTapeWritesReadback);
        }
        if self.names_upload_ring() {
            return Err(GpuError::KeptTapeNamesUploadRing);
        }
        let part = if self.words() == 0 {
            None
        } else {
            self.pool().kept.take(self.shape())
        };
        if part.is_some() {
            self.give_up_chunks();
        }
        Ok(KeptTape { tape: self, part })
    }
}

/// A native form, the declared entry of its tape, and the queue it enters when it ends.
#[derive(Debug)]
struct KeptForm {
    batch: KeptBatch,
    /// What its pass declares, made once with the form, copied into each list it enters; empty when
    /// nothing reads it.
    entry: DeclaredEntry,
    retreat: Arc<KeptRetreat>,
}

impl Drop for KeptForm {
    fn drop(&mut self) {
        self.retreat.put(self.batch.slot());
    }
}

/// The queue of the forms in retreat of a device: shared by its kept forms, so that a form
/// that ends enters it from any thread, one push, and asks the service of the module.
#[derive(Debug)]
pub(crate) struct KeptRetreat {
    forms: BoundedQueue<NativeSlot>,
    /// What asks the service of the module, set once by its preparation; none for a device
    /// opened outside a module, whose owner serves it.
    requester: OnceLock<ServiceRequester>,
}

impl KeptRetreat {
    /// The queue of a device of `kept_tapes` kept tapes (`gpu.kept.max_tapes`) and
    /// `images_in_flight` images in flight, every place reserved now: one per form the
    /// realization may hold.
    pub(crate) fn new(kept_tapes: u32, images_in_flight: u32) -> Self {
        let places = widen(kept_tapes).saturating_mul(widen(images_in_flight.max(1)));
        Self {
            forms: BoundedQueue::new(NonZeroUsize::new(places).unwrap_or(NonZeroUsize::MIN)),
            requester: OnceLock::new(),
        }
    }

    /// Puts the form `slot` in retreat, then asks the service: after the push, never before.
    fn put(&self, slot: NativeSlot) {
        // A place per form the realization may hold, and a form enters once: none is refused.
        let _ = self.forms.push(slot);
        self.ask_service();
    }

    /// Asks the service of the module, when it has a requester.
    fn ask_service(&self) {
        if let Some(requester) = self.requester.get() {
            requester.request();
        }
    }
}

impl GpuDevice {
    /// Gives the kept forms what asks the service of the module: once, by the preparation of
    /// the module, before the device is shared; a second call changes nothing.
    pub(crate) fn set_kept_service_requester(&self, requester: ServiceRequester) {
        // Set once: a second requester is the same service, left out.
        let _ = self.tapes.retreat.requester.set(requester);
    }

    /// Asks the service of the module for the kept forms: after a plan that asked forms.
    pub(crate) fn ask_kept_service(&self) {
        self.tapes.retreat.ask_service();
    }

    /// The kept form of the part `index`, read under the guard of a borrow, if it has one: what
    /// the submission puts in a list.
    pub(crate) fn kept_form_of(&self, index: u32) -> Option<AtomicRef<'_, KeptBatch>> {
        self.tapes.pool.kept.form_of(index)
    }

    /// A deposit names the form of the part `index`: its count raised, so that neither the
    /// form nor the chunks of its tape are given back before the deposit is submitted.
    pub(crate) fn hold_for_deposit(&self, index: u32) {
        if let Some(part) = self.tapes.pool.kept.part(index) {
            part.holders.fetch_add(HELD_BY_DEPOSIT, Ordering::AcqRel);
        }
    }

    /// A deposit that named the form of the part `index` was submitted or refused: its count
    /// lowered; the last deposit puts in retreat a form a plan found stale meanwhile, and asks
    /// it again; the last hold gives the part back.
    pub(crate) fn end_deposit(&self, index: u32) {
        let pool = &self.tapes.pool;
        let parts = &pool.kept;
        let Some(part) = parts.part(index) else {
            return;
        };
        if part.holders.load(Ordering::Acquire) & DEPOSITS == HELD_BY_DEPOSIT
            && parts.retreat_form(index, FormState::StaleHeld.pack())
        {
            self.ask_kept_service();
        }
        pool.let_go(index, HELD_BY_DEPOSIT);
    }

    /// The service point of the kept forms, off the image: gives back the forms in retreat
    /// (each retired, then released once the card passed its last submission; one the card has
    /// not passed stays in the queue) and, one given back, moves the word of retry of room; then
    /// makes the forms asked within `gpu.kept.service_budget_us`, one at least; then moves the
    /// word of retry of residence while a form waits for it. Nothing is visited while both
    /// queues are empty: two loads. No allocation.
    pub(crate) fn serve_kept_forms(&self) {
        let forms = &self.tapes.retreat.forms;
        let backend = self.backend_ref();
        let mut given_back = false;
        for _ in 0..forms.len() {
            let Some(slot) = forms.pop() else {
                break;
            };
            // Retired at its first service point; at a later one it is retiring already.
            match backend.retire(slot) {
                Ok(()) | Err(GpuError::AlreadyRetiring) => {}
                // Not a live form of the realization: nothing is left to give back.
                Err(_) => continue,
            }
            if matches!(backend.release(slot), Ok(Released::Gone)) {
                given_back = true;
            } else {
                // Still behind the card: back in the queue, for a later service point.
                let _ = forms.push(slot);
            }
        }
        let parts = &self.tapes.pool.kept;
        if given_back {
            parts.room.fetch_add(1, Ordering::AcqRel);
        }
        self.make_asked_forms();
        // Moved after the forms made, never before: a form refused for residence at this point
        // reads the word before it moves, and is tried again at the next point, one try per
        // service point at most.
        if parts.residence_waiting.load(Ordering::Acquire) > 0 {
            parts.residence.fetch_add(1, Ordering::AcqRel);
        }
    }

    /// Makes the forms asked while the time since the first stays under
    /// `gpu.kept.service_budget_us`, one at least; asks the service again when some are left.
    fn make_asked_forms(&self) {
        let asked = &self.tapes.pool.kept.asked;
        if asked.is_empty() {
            return;
        }
        let start = Instant::now();
        while let Some(index) = asked.pop() {
            self.make_form(index);
            if start.elapsed() >= self.tapes.kept_service_budget {
                break;
            }
        }
        if !asked.is_empty() {
            self.ask_kept_service();
        }
    }

    /// Makes the form of the part `index` from the shape of its tape, through a tape that owns
    /// nothing, then ends the hold of the request. A tape thrown away since its request gets
    /// no form: nothing is encoded, and the request ends.
    fn make_form(&self, index: u32) {
        let pool = &self.tapes.pool;
        let Some(part) = pool.kept.part(index) else {
            return;
        };
        let held = part.holders.load(Ordering::Acquire) & HELD_BY_TAPE != 0;
        let shape = held
            .then(|| part.shape.try_borrow().ok().and_then(|shape| *shape))
            .flatten();
        if let Some(shape) = shape {
            let asked = FormState::unpack(part.state.load(Ordering::Acquire));
            let tape = CommandTape::unowned(Arc::clone(pool), shape);
            let queue = self.objects.queues.native(shape.header.queue);
            match self
                .backend_ref()
                .encode_kept(&tape, &self.handles().of_native_form(), queue)
            {
                Ok(batch) => {
                    let entry = self.kept_entry(&tape);
                    self.set_form(part, batch, entry);
                }
                Err(error) => self.refuse_form(part, asked, &error, shape),
            }
        }
        pool.let_go(index, HELD_BY_ASK);
    }

    /// The declared entry of the kept `tape`, made at the service point with its form: sized to
    /// its pass, empty when nothing reads it (`gpu.validate.declared_accesses` and
    /// `gpu.validate.tracking` off).
    fn kept_entry(&self, tape: &CommandTape) -> DeclaredEntry {
        if !self.verify.declares() {
            return DeclaredEntry::default();
        }
        declared_entry_of(tape, self)
    }

    /// The declared entry of the kept form of the part `index`, read under the guard of a borrow,
    /// if it has one: what the submission copies into a list beside its form.
    pub(crate) fn kept_entry_of(&self, index: u32) -> Option<AtomicRef<'_, DeclaredEntry>> {
        let form = self.tapes.pool.kept.part(index)?.form.try_borrow().ok()?;
        AtomicRef::filter_map(form, |form| form.as_ref().map(|form| &form.entry))
    }

    /// Puts `batch` and `entry` in the cell of `part`, then publishes it made.
    fn set_form(&self, part: &KeptPart, batch: KeptBatch, entry: DeclaredEntry) {
        let form = KeptForm {
            batch,
            entry,
            retreat: Arc::clone(&self.tapes.retreat),
        };
        let Ok(mut cell) = part.form.try_borrow_mut() else {
            // A form asked is borrowed by nobody: a fault of the layer; the form let go into
            // the retreat, asked again by the next plan.
            drop(form);
            part.state
                .store(FormState::Unasked.pack(), Ordering::Release);
            return;
        };
        *cell = Some(form);
        drop(cell);
        // Release: the form in its cell before the state that says it made.
        part.state.store(FormState::Made.pack(), Ordering::Release);
    }

    /// Notes the refusal `error` of the form of `part`, asked in `asked`, by its class: a want
    /// of residence, a want of room, or a fault of the tape; and says it.
    fn refuse_form(&self, part: &KeptPart, asked: FormState, error: &GpuError, shape: TapeShape) {
        let parts = &self.tapes.pool.kept;
        let code = error.code();
        let state = if code == codes::NOT_RESIDENT_YET {
            let before = match asked {
                FormState::Asked { refusals } => refusals,
                _ => 0,
            };
            parts.residence_waiting.fetch_add(1, Ordering::AcqRel);
            FormState::WantsResidence {
                seen: parts.residence.load(Ordering::Acquire),
                refusals: refusals_capped(before.saturating_add(1)),
            }
        } else if code == codes::TABLE_FULL || code == codes::POOL_EXHAUSTED {
            FormState::WantsRoom {
                seen: parts.room.load(Ordering::Acquire),
            }
        } else {
            FormState::Faulty
        };
        let empty = if code == codes::POOL_EXHAUSTED {
            parts.pools_empty.fetch_add(1, Ordering::Relaxed) + 1
        } else {
            parts.pools_empty.load(Ordering::Relaxed)
        };
        part.state.store(state.pack(), Ordering::Release);
        journal!(
            warn,
            GPU_CHANNEL,
            "the native form of the kept tape of pass {} refused by {}: the tape is encoded at each image meanwhile ({} kept reservoirs found empty since the opening)",
            shape.header.pass,
            code,
            empty
        );
    }

    /// The kept forms the realization refused for its kept reservoir empty since the opening:
    /// what `gpu.status` says, one atomic load, never in an image.
    pub(crate) fn kept_pools_empty(&self) -> u64 {
        self.tapes.pool.kept.pools_empty.load(Ordering::Relaxed)
    }

    /// For the tests: the kept forms in retreat now.
    #[cfg(test)]
    pub(crate) fn kept_forms_in_retreat(&self) -> usize {
        self.tapes.retreat.forms.len()
    }

    /// For the tests: the parts of the kept table free now.
    #[cfg(test)]
    pub(crate) fn free_kept_parts(&self) -> usize {
        self.tapes.pool.kept.free.len()
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::backend::DeviceOptions;
    use crate::backend::submit::{BatchList, SubmitBackend};
    use crate::commands::status::{encode_status_of, kept_status_of};
    use crate::conformance::whole;
    use crate::encode::ImageTape;
    use crate::encode::tests::{copy_tape, images, lend_all};
    use crate::memory::kinds::DeviceObject;
    use crate::model::handles::BufferId;
    use crate::queue::QueueRole;
    use crate::readback::ReadSource;
    use crate::retire::tests::{buffer_desc, device, reference};
    use crate::settings::tape::{CHUNK_BYTES_LOWEST, WORD_BYTES};
    use crate::tape::format::{BufferCopy, BufferRange, BufferRef};
    use crate::tape::recorder::{PassHeader, PassRegion};

    /// Resubmits `form` alone on `queue` of the reference `device`, as an image does: verified,
    /// then submitted as the entry of a list.
    pub(crate) fn resubmit(
        device: &GpuDevice,
        queue: NativeQueue,
        form: &KeptBatch,
    ) -> Result<u64, KeptStale> {
        let reference = reference(device);
        reference.verify_kept(queue, form)?;
        let mut list = BatchList::with_places(0, 1);
        list.push_kept(form).map_err(KeptStale::Refused)?;
        reference
            .submit(queue, &mut list, &[])
            .map_err(KeptStale::Refused)
    }

    /// The header of a pass of these tests, on the main queue, region 0 of the upload ring.
    const HEADER: PassHeader<'static> = PassHeader::main(5, PassRegion::image(0));

    /// A buffer of `bytes` bytes made on `device`.
    fn buffer(device: &GpuDevice, bytes: u64) -> BufferId {
        device
            .create_buffer(&buffer_desc(bytes), None)
            .unwrap_or_else(|error| panic!("a buffer: {error}"))
    }

    /// A tape of `fills` fills of `range`, kept.
    fn kept_fills(device: &GpuDevice, range: BufferRange, fills: u32) -> KeptTape {
        let tape = copy_tape(device, &HEADER, |recorder| {
            for value in 0..fills {
                recorder.fill_buffer(range, value);
            }
        });
        tape.keep().unwrap_or_else(|error| panic!("kept: {error}"))
    }

    /// The state of the form of `kept`.
    fn state_of(kept: &KeptTape) -> FormState {
        let part = kept
            .part
            .and_then(|index| kept.tape.pool().kept.part(index))
            .unwrap_or_else(|| panic!("a part"));
        FormState::unpack(part.state.load(Ordering::Acquire))
    }

    #[test]
    fn a_kept_tape_holds_only_its_own_chunks() {
        let mut options = DeviceOptions::default();
        options.tapes.tape.chunk_bytes = CHUNK_BYTES_LOWEST;
        let device = device(&options);
        let range = whole(buffer(&device, 64), 64);
        let before = device.tape_chunks().free;
        // Fills over more than one chunk of the smallest size.
        let kept = kept_fills(&device, range, CHUNK_BYTES_LOWEST / WORD_BYTES);
        let written = device.tape_chunks().free;
        assert!(written + 1 < before, "the tape spans several chunks");
        assert!(kept.ask_form(&device));
        device.serve_kept_forms();
        let main = device.objects.queues.native(QueueRole::Main);
        for _ in 0..3 {
            let form = kept.form_guard().unwrap_or_else(|| panic!("a native form"));
            let submitted = resubmit(&device, main, &form);
            assert!(submitted.is_ok(), "{submitted:?}");
            assert_eq!(
                device.tape_chunks().free,
                written,
                "an image that takes it again takes no chunk"
            );
        }
        drop(kept);
        assert_eq!(device.tape_chunks().free, before, "its chunks come back");
    }

    /// The declared entry of a kept tape is made once, with its form, at the service point: its
    /// pass, its accesses resolved and the cuts of its border; the plan that chooses the form reads
    /// its tape no more. Fault seen failing: the entry not made with the form, it is empty.
    #[test]
    fn a_kept_form_keeps_its_entry() {
        let device = device(&DeviceOptions::default());
        let target = buffer(&device, 16);
        let range = whole(target, 16);
        let accesses = [crate::tape::recorder::DeclaredAccess {
            resource: DeviceObject::Buffer(target),
            stages: crate::tape::cut::StageMask::COPY,
            accesses: crate::tape::cut::AccessMask::COPY_WRITE,
            writes: true,
        }];
        let cut = crate::tape::cut::SyncCut::Stages {
            before: crate::tape::cut::StageMask::COPY,
            after: crate::tape::cut::StageMask::COPY,
            before_access: crate::tape::cut::AccessMask::COPY_WRITE,
            after_access: crate::tape::cut::AccessMask::COPY_WRITE,
        };
        let header = PassHeader {
            accesses: &accesses,
            ..HEADER
        };
        let tape = copy_tape(&device, &header, |recorder| {
            recorder.cuts(&[cut]);
            recorder.fill_buffer(range, 1);
        });
        let kept = tape.keep().unwrap_or_else(|error| panic!("kept: {error}"));
        assert!(kept.ask_form(&device));
        device.serve_kept_forms();
        let part = kept.part.unwrap_or_else(|| panic!("a part"));
        let entry = device
            .kept_entry_of(part)
            .unwrap_or_else(|| panic!("an entry with its form"));
        let view = entry.view();
        assert_eq!(view.passes.len(), 1);
        assert_eq!(view.passes.first().map(|pass| pass.pass), Some(HEADER.pass));
        assert_eq!(view.uses.len(), 1);
        assert_eq!(
            view.uses.first().map(|used| used.object),
            Some(DeviceObject::Buffer(target))
        );
        assert_eq!(view.cuts, &[cut]);
    }

    #[test]
    fn keep_takes_no_allocation() {
        let device = device(&DeviceOptions::default());
        let range = whole(buffer(&device, 16), 16);
        let parts = device.free_kept_parts();
        let tape = copy_tape(&device, &HEADER, |recorder| {
            recorder.fill_buffer(range, 1);
        });
        let counted = t3dd_base::test_support::allocations_of!(|| {
            let kept = tape.keep();
            assert!(kept.as_ref().is_ok_and(|kept| kept.part.is_some()));
            drop(kept);
        });
        assert_eq!(counted, 0, "keeping and letting go allocate nothing");
        assert_eq!(device.free_kept_parts(), parts, "the part is free again");
    }

    #[test]
    fn kept_tape_writing_readback_is_refused() {
        let device = device(&DeviceOptions::default());
        let range = whole(buffer(&device, 16), 16);
        let ring = device
            .create_readback_ring(2, 16)
            .unwrap_or_else(|error| panic!("a ring: {error}"));
        // A tape that reads `range` back into `ring`.
        let readback_tape = || {
            copy_tape(&device, &HEADER, |recorder| {
                let ticket = recorder.read_back(&ring, ReadSource::Buffer(range));
                assert!(ticket.is_ok(), "{ticket:?}");
            })
        };
        let tape = readback_tape();
        let before = device.tape_chunks().free;
        let parts = device.free_kept_parts();
        assert_eq!(tape.keep().err(), Some(GpuError::KeptTapeWritesReadback));
        assert!(device.tape_chunks().free > before, "its chunks come back");
        assert_eq!(device.free_kept_parts(), parts, "no part taken");
        // Nor does the realization keep one.
        let tape = readback_tape();
        let main = device.objects.queues.native(QueueRole::Main);
        let made = reference(&device).encode_kept(&tape, &device.handles(), main);
        assert_eq!(made.err(), Some(GpuError::KeptTapeWritesReadback));
    }

    #[test]
    fn kept_tape_naming_the_upload_ring_is_refused() {
        let device = device(&DeviceOptions::default());
        let target = buffer(&device, 16);
        assert!(device.begin_upload_region(0).is_ok());
        let parts = device.free_kept_parts();
        // A copy from an upload.
        let tape = copy_tape(&device, &HEADER, |recorder| {
            let sent = recorder
                .upload(16, &mut |_| {})
                .unwrap_or_else(|error| panic!("an upload: {error}"));
            recorder.copy_buffer(&BufferCopy {
                from: sent,
                to: target,
                to_offset: 0,
            });
        });
        let before = device.tape_chunks().free;
        assert_eq!(tape.keep().err(), Some(GpuError::KeptTapeNamesUploadRing));
        assert!(device.tape_chunks().free > before, "its chunks come back");
        // A copy whose source names the ring by hand.
        let tape = copy_tape(&device, &HEADER, |recorder| {
            recorder.copy_buffer(&BufferCopy {
                from: BufferRange {
                    buffer: BufferRef::Upload,
                    offset: 0,
                    bytes: 16,
                },
                to: target,
                to_offset: 0,
            });
        });
        let before = device.tape_chunks().free;
        assert_eq!(tape.keep().err(), Some(GpuError::KeptTapeNamesUploadRing));
        assert!(device.tape_chunks().free > before, "its chunks come back");
        assert_eq!(device.free_kept_parts(), parts, "no part taken");
    }

    #[test]
    fn a_kept_tape_dropped_while_asked_gives_everything_back() {
        let device = device(&DeviceOptions::default());
        let range = whole(buffer(&device, 16), 16);
        let before = device.tape_chunks().free;
        let parts = device.free_kept_parts();
        let kept = kept_fills(&device, range, 3);
        let held = device.tape_chunks().free;
        assert!(kept.ask_form(&device));
        drop(kept);
        assert_eq!(
            device.tape_chunks().free,
            held,
            "the request holds the chunks: none comes back at the drop of the tape"
        );
        assert_eq!(
            device.free_kept_parts(),
            parts - 1,
            "the request holds the part"
        );
        // Its tape gone, no form is made: the request lets the part go.
        device.serve_kept_forms();
        assert_eq!(
            device.tape_chunks().free,
            before,
            "its chunks come back once"
        );
        assert_eq!(device.free_kept_parts(), parts, "the part is free");
        assert!(
            device.tapes.retreat.forms.is_empty(),
            "no form made for a tape gone: none in retreat"
        );
    }

    #[test]
    fn a_kept_form_with_a_skipped_command_is_refused() {
        let mut options = DeviceOptions::default();
        options.tapes.kept.max_tapes = 1;
        let device = Arc::new(device(&options));
        let source = buffer(&device, 16);
        let range = whole(source, 16);
        let kept = kept_fills(&device, range, 1);
        assert!(device.destroy(DeviceObject::Buffer(source)).is_ok());
        assert!(kept.ask_form(&device));
        device.serve_kept_forms();
        assert!(
            kept.form_guard().is_none(),
            "no form with a command skipped"
        );
        assert_eq!(state_of(&kept), FormState::Faulty);
        assert!(
            !kept.ask_form(&device),
            "a fault of the tape is never asked again"
        );
        // The next image encodes it, skipping the command, and counts it.
        lend_all(&device, vec![ImageTape::Kept(kept)]);
        images(&device, 1, true).run();
        let skipped = encode_status_of(&device).skipped;
        assert_eq!(skipped.use_after_destroy, 1, "the command skipped, counted");
        assert_eq!(device.image.kept_reencoded(), 1, "the tape encoded");
        drop(device.take_back_image_tapes());
        // No case of the realization taken: its only case makes the next form.
        let other = kept_fills(&device, whole(buffer(&device, 16), 16), 1);
        assert!(other.ask_form(&device));
        device.serve_kept_forms();
        assert!(other.form_guard().is_some());
    }

    /// The native form of a kept tape keeps the data its tape pushes (request 214): copied once, off the image,
    /// they stay as recorded while the region of the upload ring its header names opens again and takes
    /// the data of other images; an image that submits the form encodes nothing and takes nothing from
    /// the ring. They go with the form, and only once the card passed its last submission. Faults it
    /// catches: no form at all, the tape encoded and its data copied at each image; a slice of the ring
    /// named by the form; the data kept after the form is given back.
    #[test]
    fn the_native_form_of_a_kept_tape_keeps_its_pushed_data() {
        let device = Arc::new(device(&DeviceOptions::default()));
        let reference = reference(&device);
        let main = device.objects.queues.native(QueueRole::Main);
        let parts = device.free_kept_parts();
        assert!(device.begin_upload_region(0).is_ok());
        let kept = copy_tape(&device, &HEADER, |recorder| {
            assert_eq!(recorder.push_data(&[7; 16]), Ok(()));
            assert_eq!(recorder.push_data(&[1, 2, 3, 4, 5]), Ok(()));
        })
        .keep()
        .unwrap_or_else(|error| panic!("kept: {error}"));
        assert!(kept.ask_form(&device));
        device.serve_kept_forms();
        assert_eq!(state_of(&kept), FormState::Made);
        assert_eq!(
            device.backend_ref().upload_taken(0),
            Ok(0),
            "nothing of the ring"
        );
        let slot = kept
            .form_guard()
            .map(|form| form.slot())
            .unwrap_or_else(|| panic!("a native form"));
        let pushed = [[7_u8; 16].as_slice(), &[1, 2, 3, 4, 5]].concat();
        assert_eq!(reference.kept_pushed(slot), pushed);
        // The region opens again for other images, which write over it.
        for image in 0..3_u8 {
            device.abandon_upload_region(0);
            device.serve_objects();
            assert!(device.begin_upload_region(0).is_ok());
            let _other = copy_tape(&device, &HEADER, |recorder| {
                let sent = recorder.upload(64, &mut |bytes| {
                    assert!(bytes.write(0, &[image; 64]).is_ok());
                });
                assert!(sent.is_ok());
            });
            let form = kept.form_guard().unwrap_or_else(|| panic!("a native form"));
            assert!(resubmit(&device, main, &form).is_ok());
            assert_eq!(reference.kept_pushed(slot), pushed, "image {image}");
        }
        // Through an image: submitted as it is, nothing taken for it.
        let taken = device.backend_ref().upload_taken(0);
        lend_all(&device, vec![ImageTape::Kept(kept)]);
        images(&device, 1, true).run();
        assert_eq!(device.image.kept_reencoded(), 0, "nothing encoded again");
        assert_eq!(device.backend_ref().upload_taken(0), taken);
        // Let go while the card may read it: its data stay, then go with it.
        reference.hold_queue(main, true);
        let last = {
            let mut tapes = device
                .take_back_image_tapes()
                .unwrap_or_else(|| panic!("the tapes given back"));
            let kept = tapes
                .drain()
                .find_map(|tape| match tape {
                    ImageTape::Kept(kept) => Some(kept),
                    ImageTape::Recorded(_) => None,
                })
                .unwrap_or_else(|| panic!("the kept tape"));
            let form = kept.form_guard().unwrap_or_else(|| panic!("a native form"));
            resubmit(&device, main, &form).unwrap_or_else(|stale| panic!("{stale:?}"))
        };
        device.serve_kept_forms();
        assert_eq!(
            reference.kept_pushed(slot),
            pushed,
            "the card may read it still"
        );
        reference.hold_queue(main, false);
        reference.simulate_progress(main, last);
        device.serve_kept_forms();
        assert!(
            reference.kept_pushed(slot).is_empty(),
            "given back with the form"
        );
        assert_eq!(device.kept_forms_in_retreat(), 0);
        assert_eq!(device.free_kept_parts(), parts);
    }

    /// A pass without a region pushes nothing at an image: its form is refused for the same fault, so that
    /// the tape does the same with a form and without. Fault seen failing: the form made, the data pushed at
    /// some images alone.
    #[test]
    fn a_form_is_refused_for_the_data_an_image_would_refuse() {
        let device = device(&DeviceOptions::default());
        let header = PassHeader {
            region: PassRegion::without(),
            ..HEADER
        };
        let kept = copy_tape(&device, &header, |recorder| {
            assert_eq!(recorder.push_data(&[7; 16]), Ok(()));
        })
        .keep()
        .unwrap_or_else(|error| panic!("kept: {error}"));
        assert!(kept.ask_form(&device));
        device.serve_kept_forms();
        assert_eq!(state_of(&kept), FormState::Faulty);
    }

    #[test]
    fn a_form_refused_for_want_comes_back_when_a_form_is_given_back() {
        let mut options = DeviceOptions::default();
        options.tapes.kept.max_tapes = 2;
        let device = device(&options);
        let reference = reference(&device);
        let main = device.objects.queues.native(QueueRole::Main);
        let range = whole(buffer(&device, 16), 16);
        // Two forms resubmitted on a queue held, then let go: their cases wait in retreat.
        reference.hold_queue(main, true);
        let mut last = 0;
        for _ in 0..2 {
            let kept = kept_fills(&device, range, 1);
            assert!(kept.ask_form(&device));
            device.serve_kept_forms();
            let form = kept.form_guard().unwrap_or_else(|| panic!("a native form"));
            last = resubmit(&device, main, &form).unwrap_or_else(|stale| panic!("{stale:?}"));
        }
        let kept = kept_fills(&device, range, 1);
        assert!(kept.ask_form(&device));
        device.serve_kept_forms();
        assert!(kept.form_guard().is_none());
        assert!(matches!(state_of(&kept), FormState::WantsRoom { .. }));
        assert!(!kept.ask_form(&device), "nothing given back yet");
        // The queue passes their last value: a service point gives them back, the plan after
        // asks again, the form is made.
        reference.hold_queue(main, false);
        reference.simulate_progress(main, last);
        device.serve_kept_forms();
        assert!(
            kept.ask_form(&device),
            "a form given back moves the word of room"
        );
        device.serve_kept_forms();
        assert!(kept.form_guard().is_some());
        // For want of residence, refused at each try: tried again after 1, 2 then 4 service
        // points. The reference never refuses for residence: its refusal is noted here as the
        // service point notes it.
        let waiting = kept_fills(&device, range, 1);
        let mut tried = Vec::new();
        for point in 0..8 {
            if waiting.ask_form(&device) {
                tried.push(point);
                refuse_asked(&device, &GpuError::NotResidentYet);
            }
            device.serve_kept_forms();
        }
        assert_eq!(tried, [0, 1, 3, 7]);
    }

    /// The wait between two tries for want of residence stops doubling at its setting. Fault
    /// this test is made to see: without the cap, the tries are 0, 1, 3, 7, then none to 12.
    #[test]
    fn the_wait_for_residence_stops_doubling_at_its_setting() {
        let mut options = DeviceOptions::default();
        options.tapes.kept.residence_retry_max_points = 2;
        let device = device(&options);
        let waiting = kept_fills(&device, whole(buffer(&device, 16), 16), 1);
        let mut tried = Vec::new();
        for point in 0..12 {
            if waiting.ask_form(&device) {
                tried.push(point);
                refuse_asked(&device, &GpuError::NotResidentYet);
            }
            device.serve_kept_forms();
        }
        assert_eq!(tried, [0, 1, 3, 5, 7, 9, 11]);
    }

    #[test]
    fn a_wait_for_residence_out_of_its_range_is_refused() {
        let mut options = crate::settings::tape::TapeOptions::default();
        assert_eq!(options.kept_residence_retry_max_points(), Ok(64));
        options.kept.residence_retry_max_points = 0;
        assert!(matches!(
            options.kept_residence_retry_max_points(),
            Err(GpuError::SettingOutOfRange {
                key: crate::GpuKeptSettings::RESIDENCE_RETRY_MAX_POINTS_NAME,
                ..
            })
        ));
    }

    /// Takes the form asked first, then refuses it by `error` as the service point does.
    fn refuse_asked(device: &GpuDevice, error: &GpuError) {
        let pool = &device.tapes.pool;
        let index = pool.kept.asked.pop().unwrap_or_else(|| panic!("asked"));
        let part = pool.kept.part(index).unwrap_or_else(|| panic!("a part"));
        let asked = FormState::unpack(part.state.load(Ordering::Acquire));
        let shape = part.shape.try_borrow().ok().and_then(|shape| *shape);
        let shape = shape.unwrap_or_else(|| panic!("a shape"));
        device.refuse_form(part, asked, error, shape);
        pool.let_go(index, HELD_BY_ASK);
    }

    #[test]
    fn a_form_found_stale_before_its_request_ends_is_not_asked_twice() {
        let device = device(&DeviceOptions::default());
        let parts = device.free_kept_parts();
        let chunks = device.tape_chunks().free;
        let kept = kept_fills(&device, whole(buffer(&device, 16), 16), 2);
        assert!(kept.ask_form(&device));
        // The service point between its form published made and the end of its request.
        let pool = &device.tapes.pool;
        let index = pool.kept.asked.pop().unwrap_or_else(|| panic!("asked"));
        let part = pool.kept.part(index).unwrap_or_else(|| panic!("a part"));
        let shape = part.shape.try_borrow().ok().and_then(|shape| *shape);
        let shape = shape.unwrap_or_else(|| panic!("a shape"));
        let tape = CommandTape::unowned(Arc::clone(pool), shape);
        let main = device.objects.queues.native(QueueRole::Main);
        let batch = device
            .backend_ref()
            .encode_kept(&tape, &device.handles(), main)
            .unwrap_or_else(|error| panic!("a form: {error}"));
        drop(tape);
        device.set_form(part, batch, DeclaredEntry::default());
        // A plan finds it stale meanwhile: in retreat, never asked under the request held.
        assert!(
            !pool.kept.retreat_stale(index),
            "no second request while the first is held"
        );
        assert_eq!(state_of(&kept), FormState::Unasked);
        assert!(pool.kept.asked.is_empty(), "its index pushed once");
        pool.let_go(index, HELD_BY_ASK);
        assert_eq!(part.holders.load(Ordering::Acquire), HELD_BY_TAPE);
        // The next plan asks it again; dropped, everything comes back.
        assert!(kept.ask_form(&device));
        device.serve_kept_forms();
        assert!(kept.form_guard().is_some(), "a new form made");
        drop(kept);
        assert_eq!(device.free_kept_parts(), parts, "the part is free");
        assert_eq!(device.tape_chunks().free, chunks, "its chunks came back");
    }

    #[test]
    fn a_stale_held_form_without_deposit_goes_back_at_the_next_plan() {
        use crate::encode::tests::{refused_images, words};

        let device = Arc::new(device(&DeviceOptions::default()));
        let target = crate::encode::tests::buffer(&device, 1);
        let kept = kept_fills(&device, whole(target, 4), 2);
        assert!(kept.ask_form(&device));
        device.serve_kept_forms();
        assert!(kept.form_guard().is_some(), "its form made");
        // What a deposit that ended just before the mark leaves: the form marked stale while
        // held, and no deposit counted.
        let part = kept
            .part
            .and_then(|index| device.tapes.pool.kept.part(index))
            .unwrap_or_else(|| panic!("a part"));
        part.state
            .store(FormState::StaleHeld.pack(), Ordering::Release);
        assert_eq!(part.holders.load(Ordering::Acquire) & DEPOSITS, 0);
        lend_all(&device, vec![ImageTape::Kept(kept)]);
        images(&device, 1, true).run();
        assert_eq!(refused_images(&device), 0);
        let kept = device
            .take_back_image_tapes()
            .and_then(|mut tapes| {
                tapes.drain().find_map(|tape| match tape {
                    ImageTape::Kept(kept) => Some(kept),
                    ImageTape::Recorded(_) => None,
                })
            })
            .unwrap_or_else(|| panic!("the kept tape given back"));
        assert_eq!(words(&device, target), [1], "its tape encoded at its place");
        assert_eq!(device.image.kept_reencoded(), 1);
        assert_eq!(
            device.kept_forms_in_retreat(),
            1,
            "the plan put the form in retreat"
        );
        assert!(
            matches!(state_of(&kept), FormState::Asked { .. }),
            "the plan asked it again"
        );
        device.serve_kept_forms();
        assert!(kept.form_guard().is_some(), "a new form made");
    }

    #[test]
    fn the_status_says_the_kept_pools_found_empty() {
        let device = device(&DeviceOptions::default());
        let range = whole(buffer(&device, 16), 16);
        assert_eq!(kept_status_of(&device).pools_empty, 0);
        // The reference never refuses for its kept reservoir empty: the refusal is noted here
        // by the routine of the service point itself.
        let emptied = kept_fills(&device, range, 1);
        assert!(emptied.ask_form(&device));
        refuse_asked(
            &device,
            &GpuError::PoolExhausted {
                reservoir: "kept",
                size: 1,
            },
        );
        assert_eq!(kept_status_of(&device).pools_empty, 1);
        let full = kept_fills(&device, range, 1);
        assert!(full.ask_form(&device));
        refuse_asked(
            &device,
            &GpuError::TableFull {
                table: "kept forms",
                capacity: 1,
                setting: crate::GpuKeptSettings::MAX_TAPES_NAME,
            },
        );
        assert_eq!(
            kept_status_of(&device).pools_empty,
            1,
            "a table full is not a reservoir empty"
        );
    }

    #[test]
    fn the_kept_service_budget_bounds_a_service_point() {
        let mut options = DeviceOptions::default();
        options.tapes.kept.service_budget_us = 1;
        let device = device(&options);
        let range = whole(buffer(&device, 16), 16);
        // Tapes long enough that encoding one takes more than the budget.
        let kept: Vec<KeptTape> = (0..5).map(|_| kept_fills(&device, range, 256)).collect();
        for tape in &kept {
            assert!(tape.ask_form(&device));
        }
        for point in 1..=5 {
            device.serve_kept_forms();
            let made = kept
                .iter()
                .filter(|tape| tape.form_guard().is_some())
                .count();
            assert_eq!(made, point, "one form per service point");
        }
    }
}
