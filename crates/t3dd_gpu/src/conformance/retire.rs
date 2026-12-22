//! The cases of retirement: an object destroyed outlives every submission that names it, a
//! command naming it is skipped, and a kept form naming it is refused.

use crate::backend::objects::{NativeSlot, NativeWait, NotYet, Released};
use crate::backend::submit::{BatchList, KeptBatch, KeptStale, SkipReason};
use crate::binding::{SamplerAddress, SamplerDesc, SamplerFilter};
use crate::conformance::cuts::AFTER_COPY;
use crate::conformance::{CaseFailure, CaseOutcome, Stage, every_word_is, footprint, holds, whole};
use crate::handle_table::Resolved;
use crate::memory::kinds::DeviceObject;
use crate::model::error::GpuError;
use crate::model::handles::BufferId;
use crate::queue::QueueRole;
use crate::queue::timeline::TimelinePoint;
use crate::readback::ReadSource;
use crate::tape::cut::SyncCut;
use crate::tape::format::{BufferCopy, BufferRef};
use crate::tape::recorder::CommandTape;

/// Fixed (format): the bytes of the buffers of the cases of retirement.
const BUFFER_BYTES: u64 = 16;
/// Fixed (format): the word the source of a copy holds, its four bytes alike, which a
/// realization that fills by bytes writes too.
const SOURCE_WORD: u32 = 0x0505_0505;
/// Fixed (format): the word the target of a copy holds before it, its four bytes alike.
const TARGET_WORD: u32 = 0x0303_0303;
/// Fixed (structure): the service points an object destroyed needs at most to be given back,
/// one that retires it and one that releases it.
const SERVICE_POINTS_OF_A_RELEASE: usize = 2;

/// The failure of a buffer given back before every queue reached its last use.
const GIVEN_BACK_AFTER_ITS_LAST_USE: &str =
    "a buffer is never given back before every queue reached its last use";

/// Descriptions of samplers, each different from the others: what fills a table of samplers, whose
/// equal descriptions share one case. The default one first.
pub fn distinct_samplers() -> impl Iterator<Item = SamplerDesc> {
    const FILTERS: [SamplerFilter; 2] = [SamplerFilter::Nearest, SamplerFilter::Linear];
    const ADDRESSES: [SamplerAddress; 3] = [
        SamplerAddress::Clamp,
        SamplerAddress::Repeat,
        SamplerAddress::Mirror,
    ];
    FILTERS.into_iter().flat_map(|magnify| {
        ADDRESSES.into_iter().flat_map(move |address_u| {
            ADDRESSES.into_iter().flat_map(move |address_v| {
                ADDRESSES.into_iter().map(move |address_w| SamplerDesc {
                    magnify,
                    address_u,
                    address_v,
                    address_w,
                    ..SamplerDesc::default()
                })
            })
        })
    })
}

/// Destroys `buffer` on the device of the stage.
fn destroy(stage: &Stage<'_>, buffer: BufferId) -> Result<(), CaseFailure> {
    stage
        .device
        .destroy(DeviceObject::Buffer(buffer))
        .map_err(|error| CaseFailure::refused("a buffer is destroyed", error))
}

/// A tape that fills `filled` with `word` on the main queue.
fn fill_of(stage: &Stage<'_>, filled: BufferId, word: u32) -> Result<CommandTape, CaseFailure> {
    stage.copies(QueueRole::Main, |pass| {
        pass.fill_buffer(whole(filled, BUFFER_BYTES), word);
        Ok(())
    })
}

/// Pushes the entry of `kept` in `list`.
fn hold_kept(list: &mut BatchList, kept: &KeptBatch) -> Result<(), CaseFailure> {
    list.push_kept(kept)
        .map_err(|error| CaseFailure::refused("a list holds a kept form", error))
}

/// What the handles of the stage resolve `buffer` to.
fn resolved(stage: &Stage<'_>, buffer: BufferId) -> Resolved {
    stage
        .device
        .handles()
        .resolve(BufferRef::Buffer(buffer).handle())
}

/// A buffer filled on the main queue, then copied from on the copy queue after a wait for the
/// fill, destroyed at once, then served until it is gone: never given back while one of the two
/// queues has not reached its use (on the reference, whose copy queue is held, the main queue
/// having reached the fill, two service points find it retiring), and given back once both have.
pub(super) fn retired_outlives_its_queue(
    stage: &mut Stage<'_>,
) -> Result<CaseOutcome, CaseFailure> {
    let (buffer, copied) = (
        stage.copy_buffer(BUFFER_BYTES)?,
        stage.copy_buffer(BUFFER_BYTES)?,
    );
    let handoff = SyncCut::Handoff {
        object: DeviceObject::Buffer(buffer),
        from: QueueRole::Main,
        to: QueueRole::Copy,
    };
    let fill = stage.copies(QueueRole::Main, |pass| {
        pass.fill_buffer(whole(buffer, BUFFER_BYTES), SOURCE_WORD);
        pass.cuts(&[AFTER_COPY, handoff]);
        Ok(())
    })?;
    let copy = stage.copies(QueueRole::Copy, |pass| {
        pass.cuts(&[handoff, AFTER_COPY]);
        pass.copy_buffer(&BufferCopy {
            from: whole(buffer, BUFFER_BYTES),
            to: copied,
            to_offset: 0,
        });
        Ok(())
    })?;
    let filled = stage.run(QueueRole::Main, &[&fill])?;
    stage.reach(QueueRole::Main, filled)?;
    let held = stage.hold(QueueRole::Copy);
    let batch = stage.encode_whole(QueueRole::Copy, &[&copy])?;
    let wait = NativeWait {
        queue: stage.native(QueueRole::Main),
        value: filled,
    };
    let read = stage.submit(QueueRole::Copy, batch, &[wait])?;
    let points = [
        TimelinePoint {
            role: QueueRole::Main,
            value: filled,
        },
        TimelinePoint {
            role: QueueRole::Copy,
            value: read,
        },
    ];
    destroy(stage, buffer)?;
    if held.is_some() {
        // A retirement and a release ask a service point each: both, the queue held.
        for _ in 0..SERVICE_POINTS_OF_A_RELEASE {
            stage.device.serve_objects();
        }
        holds(
            resolved(stage, buffer) == Resolved::Retiring,
            GIVEN_BACK_AFTER_ITS_LAST_USE,
        )?;
    }
    drop(held);
    loop {
        stage.device.serve_objects();
        match resolved(stage, buffer) {
            Resolved::Stale => {
                holds(
                    points.iter().all(|point| stage.device.reached(*point)),
                    GIVEN_BACK_AFTER_ITS_LAST_USE,
                )?;
                break;
            }
            Resolved::Retiring => {}
            Resolved::Live(_) => {
                return Err(CaseFailure::because("a buffer destroyed is never live"));
            }
        }
        if stage.late() {
            return Err(CaseFailure::because(
                "a buffer is given back once every queue reached its last use",
            ));
        }
        std::thread::yield_now();
    }
    Ok(CaseOutcome::Played {
        footprint: footprint(&[]),
    })
}

/// A copy from a buffer destroyed, its queue past every use: the command is skipped and
/// counted, its target keeps what it held.
pub(super) fn use_after_destroy(stage: &mut Stage<'_>) -> Result<CaseOutcome, CaseFailure> {
    let (source, target) = (
        stage.copy_buffer(BUFFER_BYTES)?,
        stage.copy_buffer(BUFFER_BYTES)?,
    );
    let seed = stage.copies(QueueRole::Main, |pass| {
        pass.fill_buffer(whole(source, BUFFER_BYTES), SOURCE_WORD);
        pass.fill_buffer(whole(target, BUFFER_BYTES), TARGET_WORD);
        Ok(())
    })?;
    let value = stage.run(QueueRole::Main, &[&seed])?;
    stage.reach(QueueRole::Main, value)?;
    destroy(stage, source)?;
    let read = ReadSource::Buffer(whole(target, BUFFER_BYTES));
    let (copy, ticket) = stage.copies_read(QueueRole::Main, read, |pass| {
        pass.cuts(&[AFTER_COPY]);
        pass.copy_buffer(&BufferCopy {
            from: whole(source, BUFFER_BYTES),
            to: target,
            to_offset: 0,
        });
        pass.cuts(&[AFTER_COPY]);
        Ok(())
    })?;
    let (batch, report) = stage.encode(QueueRole::Main, &[&copy])?;
    let value = stage.submit(QueueRole::Main, batch, &[])?;
    stage.reach(QueueRole::Main, value)?;
    holds(
        report.skipped[SkipReason::UseAfterDestroy.rank()] == 1,
        "a command naming a buffer destroyed is skipped and counted",
    )?;
    let bytes = stage.read(ticket, BUFFER_BYTES)?;
    holds(
        every_word_is(&bytes, TARGET_WORD),
        "the target of a command skipped keeps what it held",
    )?;
    Ok(CaseOutcome::Played {
        footprint: footprint(&bytes),
    })
}

/// A kept form of a fill, received at its verification and run once; its buffer destroyed,
/// then verified again: refused as stale, never resubmitted. Its form is given back after.
pub(super) fn kept_form_after_destroy(stage: &mut Stage<'_>) -> Result<CaseOutcome, CaseFailure> {
    let filled = stage.copy_buffer(BUFFER_BYTES)?;
    let tape = fill_of(stage, filled, SOURCE_WORD)?;
    let Some(kept) = first_kept(stage, &tape)? else {
        return Ok(KEPT_FORMS_BLOCKED);
    };
    let played = run_then_refuse(stage, &kept, filled);
    // The form given back whatever the case found.
    let given = give_back(stage, kept.slot());
    let bytes = played?;
    given?;
    Ok(CaseOutcome::Played {
        footprint: footprint(&bytes),
    })
}

/// What a case of kept forms gives where the realization does not carry them: skipped, as the
/// contract of `encode_kept` lets it refuse them (`gpu.path_blocked`).
const KEPT_FORMS_BLOCKED: CaseOutcome = CaseOutcome::SkippedAndCounted {
    reason: SkipReason::PathBlocked,
};

/// The first kept form of a case, made from `tape` for the main queue; `None` where the
/// realization does not carry kept forms (`gpu.path_blocked`).
fn first_kept(stage: &Stage<'_>, tape: &CommandTape) -> Result<Option<KeptBatch>, CaseFailure> {
    match stage.encode_kept(tape)? {
        Ok(kept) => Ok(Some(kept)),
        Err(GpuError::PathBlocked { .. }) => Ok(None),
        Err(error) => Err(CaseFailure::refused("a kept form is made", error)),
    }
}

/// Gives the kept form `slot` back: retired, then released once its last submission is
/// passed, never past the deadline.
fn give_back(stage: &Stage<'_>, slot: NativeSlot) -> Result<(), CaseFailure> {
    let backend = stage.device.backend_ref();
    let retired = backend
        .retire(slot)
        .map_err(|error| CaseFailure::refused("a kept form is retired", error));
    let mut released = backend.release(slot);
    while released == Err(NotYet) && !stage.late() {
        std::thread::yield_now();
        released = backend.release(slot);
    }
    retired?;
    holds(
        released == Ok(Released::Gone),
        "a kept form is given back once its last submission is passed",
    )
}

/// A kept form whose entry a list holds, given back once the kept reservoir is full, so that
/// the next form made takes its place (on the reference, its case under a new generation); the
/// list discarded, then the new form verified and submitted: it is received and runs its tape.
/// A discard closes the epoch token of a kept entry, never the form nor its place, which may
/// have another occupant already. The form given back is never verified, so that its release
/// waits for no token: its entry names a generation given back, whose token is nothing.
pub(super) fn discarded_kept_entry(stage: &mut Stage<'_>) -> Result<CaseOutcome, CaseFailure> {
    let filled = stage.copy_buffer(BUFFER_BYTES)?;
    let given = fill_of(stage, filled, TARGET_WORD)?;
    let taking = fill_of(stage, filled, SOURCE_WORD)?;
    let Some(first) = first_kept(stage, &given)? else {
        return Ok(KEPT_FORMS_BLOCKED);
    };
    let mut live = vec![first.slot()];
    let played = discard_then_run(stage, &first, &given, &taking, filled, &mut live);
    // Every form still live given back whatever the case found.
    let given_back = live
        .iter()
        .map(|slot| give_back(stage, *slot))
        .fold(Ok(()), Result::and);
    let bytes = played?;
    given_back?;
    Ok(CaseOutcome::Played {
        footprint: footprint(&bytes),
    })
}

/// Puts the entry of `first`, the form of `given`, in a list, fills the kept reservoir with
/// forms of `given`, gives the first form back, makes the form of `taking` in its place,
/// discards the list, then verifies, submits and reads the form of `taking`: the bytes read of
/// `filled`. Every form made and still live is noted in `live`, which holds `first` already.
fn discard_then_run(
    stage: &Stage<'_>,
    first: &KeptBatch,
    given: &CommandTape,
    taking: &CommandTape,
    filled: BufferId,
    live: &mut Vec<NativeSlot>,
) -> Result<Vec<u8>, CaseFailure> {
    let queue = stage.native(QueueRole::Main);
    let backend = stage.device.backend_ref();
    let mut list = BatchList::with_places(0, 1);
    hold_kept(&mut list, first)?;
    // The reservoir filled: the form given back leaves the one free place.
    loop {
        match stage.encode_kept(given)? {
            Ok(kept) => live.push(kept.slot()),
            Err(GpuError::TableFull { .. } | GpuError::PoolExhausted { .. }) => break,
            Err(error) => return Err(CaseFailure::refused("a kept form is made", error)),
        }
        if stage.late() {
            return Err(CaseFailure::because("the kept reservoir fills"));
        }
    }
    live.retain(|slot| *slot != first.slot());
    give_back(stage, first.slot())?;
    let kept = stage
        .encode_kept(taking)?
        .map_err(|error| CaseFailure::refused("a kept form is made", error))?;
    live.push(kept.slot());
    if stage.reference().is_some() {
        holds(
            kept.slot().rank() == first.slot().rank(),
            "the new form takes the case of the form given back",
        )?;
    }
    backend
        .discard(&mut list)
        .map_err(|error| CaseFailure::refused("a list of a kept entry is discarded", error))?;
    backend.verify_kept(queue, &kept).map_err(|_| {
        CaseFailure::because("a discard of a kept entry never touches the form in its place")
    })?;
    run_kept(
        stage,
        &mut list,
        &kept,
        filled,
        "the new form runs its tape",
    )
}

/// Verifies `kept`, the form of a fill of `filled`, submits it and reads `filled`; destroys
/// `filled`, then verifies `kept` again, which is refused as stale: the bytes read.
fn run_then_refuse(
    stage: &Stage<'_>,
    kept: &KeptBatch,
    filled: BufferId,
) -> Result<Vec<u8>, CaseFailure> {
    let queue = kept.queue();
    let backend = stage.device.backend_ref();
    backend
        .verify_kept(queue, kept)
        .map_err(|_| CaseFailure::because("a kept form of live objects is received"))?;
    let mut list = BatchList::with_places(0, 1);
    let bytes = run_kept(stage, &mut list, kept, filled, "a kept form runs its tape")?;
    destroy(stage, filled)?;
    holds(
        backend.verify_kept(queue, kept) == Err(KeptStale::Stale),
        "a kept form naming a buffer destroyed is refused at its verification",
    )?;
    Ok(bytes)
}

/// Pushes `kept`, a form of a fill of `filled` with the source word made for the main queue, in
/// `list`, submits the list on the main queue, waits for it to reach it and reads `filled`: the
/// bytes read, which hold the source word, or the failure `runs` names.
fn run_kept(
    stage: &Stage<'_>,
    list: &mut BatchList,
    kept: &KeptBatch,
    filled: BufferId,
    runs: &'static str,
) -> Result<Vec<u8>, CaseFailure> {
    hold_kept(list, kept)?;
    let value = stage
        .device
        .backend_ref()
        .submit(stage.native(QueueRole::Main), list, &[])
        .map_err(|error| CaseFailure::refused("a kept form is submitted", error))?;
    stage.reach(QueueRole::Main, value)?;
    let bytes = stage.read_buffer(whole(filled, BUFFER_BYTES))?;
    holds(every_word_is(&bytes, SOURCE_WORD), runs)?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::KEPT_FORMS_BLOCKED;
    use crate::backend::submit::SkipReason;
    use crate::conformance::tests::played_on_the_reference;
    use crate::conformance::{CaseComparison, CaseOutcome, ConformanceCase, play};
    use crate::test_support::TEST_DEVICE_WAIT_LIMIT;

    #[test]
    fn retired_resource_outlives_every_queue() {
        played_on_the_reference(ConformanceCase::RetiredOutlivesItsQueue);
    }

    #[test]
    fn use_after_destroy_is_skipped() {
        played_on_the_reference(ConformanceCase::UseAfterDestroy);
    }

    #[test]
    fn kept_tape_after_destroy_is_not_resubmitted() {
        played_on_the_reference(ConformanceCase::KeptFormAfterDestroy);
    }

    #[test]
    fn a_discarded_kept_entry_touches_only_its_token() {
        played_on_the_reference(ConformanceCase::DiscardedKeptEntry);
    }

    #[test]
    fn a_realization_without_kept_forms_skips_their_cases() {
        let device = crate::retire::tests::device_without_kept_forms();
        for case in [
            ConformanceCase::KeptFormAfterDestroy,
            ConformanceCase::DiscardedKeptEntry,
        ] {
            let comparison = CaseComparison {
                case,
                played: play(&device, case, TEST_DEVICE_WAIT_LIMIT),
                reference: CaseOutcome::Played { footprint: 1 },
            };
            assert_eq!(comparison.played, KEPT_FORMS_BLOCKED, "{}", case.name());
            assert!(comparison.agrees(), "{}", case.name());
        }
        // Blocked is no reason for any other case, nor not resident for a kept one.
        let skipped = |case, reason| CaseComparison {
            case,
            played: CaseOutcome::SkippedAndCounted { reason },
            reference: CaseOutcome::Played { footprint: 1 },
        };
        assert!(!skipped(ConformanceCase::BufferCopy, SkipReason::PathBlocked).agrees());
        assert!(
            !skipped(
                ConformanceCase::KeptFormAfterDestroy,
                SkipReason::NotResidentYet
            )
            .agrees()
        );
    }
}
