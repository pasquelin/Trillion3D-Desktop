//! The service of the objects of the device of the module, at its service point (node S3 of
//! the main track): the objects destroyed given back once every queue passed them, the budget
//! read and the pressure classed, the fact `gpu.memory.budget_bytes` published again when the
//! budget the system gives changes, the events `gpu.memory.pressure_changed` and
//! `gpu.memory.trimmed`, at most three per service point: the pressure classed anew, the trim of
//! a critical pressure, the trims of the command; and `gpu.epoch_stalled`, once per epoch held
//! past its delay. It runs only when the service of the module is asked — by a destruction, by a
//! service point that moved a request forward while some wait, by a trim of the command, by a
//! buffer the upload ring left that waits for the card, by any other path that queues a request
//! or puts one back aside outside a service point, by the watcher at most once per
//! `gpu.epoch.stall_ms` while images pass and at the deadline of an epoch held —, never per image
//! and never at rest.

use t3dd_base::{EngineError, NS_PER_MS};
use t3dd_command::EVENT_PAYLOAD_WORDS;
use t3dd_ecs::ResourceWrite;
use t3dd_journal::journal;
use t3dd_module::{FactOutbox, PrepareContext, TopicEmitter};
use t3dd_settings::FactValue;
use t3dd_settings::fact_names::GPU_MEMORY_BUDGET_BYTES;

use crate::backend::objects::EpochHold;
use crate::commands::memory::{EPOCH_STALLED, PRESSURE_CHANGED, TRIMMED};
use crate::commands::status::GpuState;
use crate::device::GpuDevice;
use crate::memory::budget::{MemoryPressure, pressure_code};
use crate::memory::heap::TrimReport;
use crate::module::GPU_CHANNEL;

/// The words of an event, those not said 0.
type EventWords = [u64; EVENT_PAYLOAD_WORDS];

/// Fixed (format): the third word of `gpu.memory.trimmed` for the trim of a critical pressure.
const TRIMMED_UNDER_PRESSURE: u64 = 0;
/// Fixed (format): the third word of `gpu.memory.trimmed` for the trims of `gpu.memory.trim`.
const TRIMMED_BY_COMMAND: u64 = 1;

/// What the service point of the module does for the objects of its device. Made once, at the
/// preparation, with the device it serves.
pub(crate) struct ObjectService {
    /// The outbox of the facts of the module.
    facts: FactOutbox,
    /// What emits `gpu.memory.pressure_changed`.
    pressure_changed: TopicEmitter,
    /// What emits `gpu.memory.trimmed`.
    trimmed: TopicEmitter,
    /// What emits `gpu.epoch_stalled`.
    epoch_stalled: TopicEmitter,
}

impl ObjectService {
    /// The service of the objects of `device`, opened by the preparation `context`: it keeps the
    /// outbox of the facts of the module and the emitters of its two topics of the memory, and
    /// gives `device` what asks the service of the module, before the device is shared.
    ///
    /// # Errors
    ///
    /// The refusal of an emitter, as it is: `module.topic_not_its_own` when no set of the
    /// module declares the topic, `command.not_found` when the registry was frozen without the
    /// sets of the module.
    pub(crate) fn new(
        context: &PrepareContext<'_>,
        device: &mut GpuDevice,
    ) -> Result<Self, EngineError> {
        let pressure_changed = context.emitter(PRESSURE_CHANGED.name)?;
        let trimmed = context.emitter(TRIMMED.name)?;
        let epoch_stalled = context.emitter(EPOCH_STALLED.name)?;
        device.set_service_requester(context.opener().service_requester());
        device.set_kept_service_requester(context.opener().service_requester());
        // The first service point opens the background regions of the upload ring.
        device.objects.ask_service();
        Ok(Self {
            facts: context.facts_out().clone(),
            pressure_changed,
            trimmed,
            epoch_stalled,
        })
    }

    /// Serves the objects of `device` once: the service point of the device, then that of its
    /// upload ring, back to the size of its setting when a trim asked it; then the budget
    /// it read published again when it changed; then, each at most once, the pressure it
    /// classed anew, the trim of a critical pressure it made, and what the trims of the command
    /// deposited in `state` since the last service point, taken. `state` is the state of the
    /// module the service point found, `None` when the world gives none: the objects are served
    /// and nothing is taken. The state is marked written only when a deposit is taken. A budget
    /// unchanged publishes nothing; a publication refused is said in the journal of the module.
    pub(crate) fn serve(
        &self,
        device: &GpuDevice,
        state: Option<&mut ResourceWrite<'_, GpuState>>,
    ) {
        device.drain_every_queue();
        let report = device.serve_objects();
        if report.waiting != 0 && report.released.saturating_add(report.nulled) == 0 {
            device.arm_service_on_submitted();
        }
        device.serve_releasing_rings();
        // Read, not taken: the state is marked written only when a deposit is taken.
        let shrink = state.as_ref().is_some_and(|state| state.asked.ring_trim);
        let ring = device.serve_upload_ring(shrink);
        if ring.leaving_waits {
            // The buffer the ring left waits for the card: the next service point comes when the
            // card moves, without an image. Left at this point on a card that reached every
            // value submitted, nothing is armed: the service is asked again, once for it.
            if ring.just_left {
                device.arm_or_ask_service();
            } else {
                device.arm_service_on_submitted();
            }
        }
        device.reread_every_queue();
        device.serve_kept_forms();
        device.end_service_point();
        if let Some(budget) = report.budget.budget_bytes {
            let published = self
                .facts
                .publish(GPU_MEMORY_BUDGET_BYTES, FactValue::Unsigned(budget));
            if let Err(error) = published {
                journal!(
                    warn,
                    GPU_CHANNEL,
                    t3dd_base::joined_text!(
                        "the fact ",
                        GPU_MEMORY_BUDGET_BYTES,
                        " was not published: {}"
                    ),
                    error.code
                );
            }
        }
        if let Some(pressure) = report.budget.pressure {
            self.pressure_changed.emit(pressure_words(pressure, device));
        }
        if report.trim != TrimReport::default() {
            self.trimmed
                .emit(trimmed_words(report.trim, TRIMMED_UNDER_PRESSURE));
        }
        if let Some(hold) = report.epoch_stalled {
            let words = stalled_words(hold);
            journal!(
                warn,
                GPU_CHANNEL,
                "the epoch {} has been held for {} ms by {} batches open, {} of them background: a guard kept out of its batch holds the releases back; nothing is given back early",
                hold.epoch,
                words[3],
                hold.open_batches,
                hold.open_background
            );
            self.epoch_stalled.emit(words);
        }
        let Some(state) = state else {
            return;
        };
        if shrink && !ring.shrink_left {
            state.asked.ring_trim = false;
        }
        // Read before it is taken: a service point the command deposited nothing for, and where
        // the ring did not go back, leaves the state unwritten.
        if state.asked.trims == TrimReport::default() && ring.shrunk_bytes == 0 {
            return;
        }
        let mut trims = core::mem::take(&mut state.asked.trims);
        // The bytes of the ring are said at the point that gives them back, never before: a
        // return the realization refuses announces nothing.
        trims.given_back_bytes = trims.given_back_bytes.saturating_add(ring.shrunk_bytes);
        self.trimmed.emit(trimmed_words(trims, TRIMMED_BY_COMMAND));
    }
}

/// The words of `gpu.memory.pressure_changed` for `pressure`, the memory of `device` read just
/// after the service point that classed it.
fn pressure_words(pressure: MemoryPressure, device: &GpuDevice) -> EventWords {
    let status = device.memory_status();
    let mut words = [0; EVENT_PAYLOAD_WORDS];
    words[0] = u64::from(pressure_code(pressure));
    words[1] = status.budget_bytes;
    words[2] = status.used_bytes.unwrap_or(status.taken_bytes);
    words[3] = u64::from(status.used_bytes.is_some());
    words
}

/// Fixed (format): the fifth word of `gpu.epoch_stalled` for a delay of the batches of an image.
const STALLED_IMAGE_BATCH: u64 = 0;
/// Fixed (format): the fifth word of `gpu.epoch_stalled` for a delay of background batches.
const STALLED_BACKGROUND_BATCH: u64 = 1;

/// The words of `gpu.epoch_stalled` for `hold`: the epoch, the batches open, those of the
/// background, the milliseconds held, and the sort of its delay.
fn stalled_words(hold: EpochHold) -> EventWords {
    let mut words = [0; EVENT_PAYLOAD_WORDS];
    words[0] = hold.epoch;
    words[1] = hold.open_batches;
    words[2] = hold.open_background;
    words[3] = hold.held.0 / NS_PER_MS;
    words[4] = if hold.by_an_image() {
        STALLED_IMAGE_BATCH
    } else {
        STALLED_BACKGROUND_BATCH
    };
    words
}

/// The words of `gpu.memory.trimmed` for `trim`, made `by` the pressure or the command.
fn trimmed_words(trim: TrimReport, by: u64) -> EventWords {
    let mut words = [0; EVENT_PAYLOAD_WORDS];
    words[0] = trim.given_back_bytes;
    words[1] = u64::from(trim.refused_blocks);
    words[2] = by;
    words
}
