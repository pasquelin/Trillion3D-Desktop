//! The cases of retirement: an object destroyed outlives every submission that names it, a
//! command naming it is skipped, and a kept form naming it is refused.

use crate::backend::objects::{NativeWait, NotYet, Released};
use crate::backend::submit::{BatchList, KeptBatch, KeptStale, SkipReason};
use crate::conformance::cuts::AFTER_COPY;
use crate::conformance::{CaseFailure, CaseOutcome, Stage, every_word_is, footprint, holds, whole};
use crate::handle_table::Resolved;
use crate::memory::kinds::DeviceObject;
use crate::model::handles::BufferId;
use crate::queue::QueueRole;
use crate::queue::timeline::TimelinePoint;
use crate::readback::ReadSource;
use crate::tape::cut::SyncCut;
use crate::tape::format::{BufferCopy, BufferRef};

/// Fixed (format): the bytes of the buffers of the cases of retirement.
const BUFFER_BYTES: u64 = 16;
/// Fixed (format): the word the source of a copy holds.
const SOURCE_WORD: u32 = 5;
/// Fixed (format): the word the target of a copy holds before it.
const TARGET_WORD: u32 = 3;
/// Fixed (structure): the service points an object destroyed needs at most to be given back,
/// one that retires it and one that releases it.
const SERVICE_POINTS_OF_A_RELEASE: usize = 2;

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
    stage
        .device
        .destroy(DeviceObject::Buffer(buffer))
        .map_err(|error| CaseFailure::refused("a buffer is destroyed", error))?;
    if held.is_some() {
        // A retirement and a release ask a service point each: both, the queue held.
        for _ in 0..SERVICE_POINTS_OF_A_RELEASE {
            stage.device.serve_objects();
        }
        holds(
            resolved(stage, buffer) == Resolved::Retiring,
            "a buffer is never given back before every queue reached its last use",
        )?;
    }
    drop(held);
    loop {
        stage.device.serve_objects();
        match resolved(stage, buffer) {
            Resolved::Stale => {
                holds(
                    points.iter().all(|point| stage.device.reached(*point)),
                    "a buffer is never given back before every queue reached its last use",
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
    stage
        .device
        .destroy(DeviceObject::Buffer(source))
        .map_err(|error| CaseFailure::refused("a buffer is destroyed", error))?;
    let mut ticket = None;
    let copy = stage.copies(QueueRole::Main, |pass| {
        pass.cuts(&[AFTER_COPY]);
        pass.copy_buffer(&BufferCopy {
            from: whole(source, BUFFER_BYTES),
            to: target,
            to_offset: 0,
        });
        pass.cuts(&[AFTER_COPY]);
        ticket = Some(
            pass.read_back(&stage.ring, ReadSource::Buffer(whole(target, BUFFER_BYTES)))
                .map_err(|error| CaseFailure::refused("a reading is recorded", error))?,
        );
        Ok(())
    })?;
    let (batch, report) = stage.encode(QueueRole::Main, &[&copy])?;
    let value = stage.submit(QueueRole::Main, batch, &[])?;
    stage.reach(QueueRole::Main, value)?;
    holds(
        report.skipped[SkipReason::UseAfterDestroy as usize] == 1,
        "a command naming a buffer destroyed is skipped and counted",
    )?;
    let ticket = ticket.ok_or(CaseFailure::because("a reading is recorded"))?;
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
    let tape = stage.copies(QueueRole::Main, |pass| {
        pass.fill_buffer(whole(filled, BUFFER_BYTES), SOURCE_WORD);
        Ok(())
    })?;
    let queue = stage.native(QueueRole::Main);
    let backend = stage.device.backend_ref();
    let kept = backend
        .encode_kept(&tape, &stage.device.handles(), queue)
        .map_err(|error| CaseFailure::refused("a kept form is made", error))?;
    let slot = kept.slot();
    let played = run_then_refuse(stage, &kept, filled);
    // The form given back whatever the case found: retired, then released once its last
    // submission is passed.
    let retired = backend
        .retire(slot)
        .map_err(|error| CaseFailure::refused("a kept form is retired", error));
    let mut released = backend.release(slot);
    while released == Err(NotYet) && !stage.late() {
        std::thread::yield_now();
        released = backend.release(slot);
    }
    let bytes = played?;
    retired?;
    holds(
        released == Ok(Released::Gone),
        "a kept form is given back once its last submission is passed",
    )?;
    Ok(CaseOutcome::Played {
        footprint: footprint(&bytes),
    })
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
    list.push_kept(kept)
        .map_err(|error| CaseFailure::refused("a list holds a kept form", error))?;
    let value = backend
        .submit(queue, &mut list, &[])
        .map_err(|error| CaseFailure::refused("a kept form is submitted", error))?;
    stage.reach(QueueRole::Main, value)?;
    let mut ticket = None;
    let read = stage.copies(QueueRole::Main, |pass| {
        pass.cuts(&[AFTER_COPY]);
        ticket = Some(
            pass.read_back(&stage.ring, ReadSource::Buffer(whole(filled, BUFFER_BYTES)))
                .map_err(|error| CaseFailure::refused("a reading is recorded", error))?,
        );
        Ok(())
    })?;
    let value = stage.run(QueueRole::Main, &[&read])?;
    stage.reach(QueueRole::Main, value)?;
    let ticket = ticket.ok_or(CaseFailure::because("a reading is recorded"))?;
    let bytes = stage.read(ticket, BUFFER_BYTES)?;
    holds(
        every_word_is(&bytes, SOURCE_WORD),
        "a kept form runs its tape",
    )?;
    stage
        .device
        .destroy(DeviceObject::Buffer(filled))
        .map_err(|error| CaseFailure::refused("a buffer is destroyed", error))?;
    holds(
        backend.verify_kept(queue, kept) == Err(KeptStale::Stale),
        "a kept form naming a buffer destroyed is refused at its verification",
    )?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use crate::conformance::ConformanceCase;
    use crate::conformance::tests::played_on_the_reference;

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
}
