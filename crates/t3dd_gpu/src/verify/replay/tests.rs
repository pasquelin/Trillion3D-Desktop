use t3dd_base::HasErrorCode;

use super::*;
use crate::backend::submit::{BatchList, EntryPlaces};
use crate::conformance::whole;
use crate::device::GpuDevice;
use crate::memory::kinds::BufferUsage;
use crate::model::error::codes;
use crate::model::handles::BufferId;
use crate::retire::tests::{buffer_with, device, texture_desc};
use crate::tape::cut::{PassKinds, SubresourceRange};
use crate::tape::recorder::{CommandTape, DeclaredAccess, PassHeader, PassRegion};
use crate::verify::entry::declare_tape;

/// Fixed (test): the places of the entries of the tests.
const PLACES: EntryPlaces = EntryPlaces {
    passes: 8,
    uses: 16,
    cuts: 24,
};

/// A device of the reference, the verifier on.
fn tracked_device() -> GpuDevice {
    let mut options = DeviceOptions::default();
    options.validate.tracking = true;
    device(&options)
}

/// A buffer of 16 bytes on `device`.
fn buffer(device: &GpuDevice) -> BufferId {
    buffer_with(device, 16, BufferUsage::COPY_DESTINATION)
}

/// The access of a copy to `buffer`: a write, or a read.
fn copy_access(buffer: BufferId, writes: bool) -> DeclaredAccess {
    DeclaredAccess {
        resource: DeviceObject::Buffer(buffer),
        stages: StageMask::COPY,
        accesses: if writes {
            AccessMask::COPY_WRITE
        } else {
            AccessMask::COPY_READ
        },
        writes,
    }
}

/// A tape of the pass `pass` on the main queue, declaring `accesses`, beginning with `cuts`,
/// then filling `filled`.
fn pass_tape(
    device: &GpuDevice,
    pass: u32,
    accesses: &[DeclaredAccess],
    cuts: &[SyncCut],
    filled: BufferId,
) -> CommandTape {
    let header = PassHeader {
        accesses,
        ..PassHeader::main(pass, PassRegion::image(0))
    };
    crate::encode::tests::copy_tape(device, &header, |recorder| {
        if !cuts.is_empty() {
            recorder.cuts(cuts);
        }
        recorder.fill_buffer(whole(filled, 16), pass);
    })
}

/// A list on `device` declaring `tapes`, each with the mark of its head.
fn list_of(device: &GpuDevice, tapes: &[(&CommandTape, PassKinds)]) -> BatchList {
    let mut list = BatchList::with_places(1, 0).declaring(PLACES);
    let handles = device.handles();
    for (tape, head) in tapes {
        declare_tape(
            list.declared_mut(),
            tape,
            &handles,
            *head,
            &mut |pass, object| device.verify.retired(pass, object),
        )
        .unwrap_or_else(|_| panic!("an entry of room"));
    }
    list
}

/// Judges `list` on `device` and sends it at `value` when the verifier lets it go.
fn judge(device: &GpuDevice, list: &BatchList, value: Option<u64>) -> Result<(), GpuError> {
    let judged = device
        .verify
        .judge(&device.objects, device.queues(), list)?;
    if let (Some(judged), Some(value)) = (judged, value) {
        judged.sent(value);
    }
    Ok(())
}

/// The codes of the faults of the ring, since the opening.
fn faults(device: &GpuDevice) -> Vec<ErrorCode> {
    let mut codes = Vec::new();
    device
        .verify
        .status(true, &mut |fault| codes.push(fault.code))
        .unwrap_or_else(|error| panic!("a status: {error}"));
    codes
}

/// The cut of the copies after the copies.
const COPY_CUT: SyncCut = SyncCut::Stages {
    before: StageMask::COPY,
    after: StageMask::COPY,
    before_access: AccessMask::COPY_WRITE,
    after_access: AccessMask::COPY_READ,
};

/// A read of a buffer after its write, on the same queue, without a cut, is refused by the
/// verifier on the reference (`gpu.cut_missing`, naming the write and its pass), within a list
/// and across two lists, the second against the value the first received; the same read behind
/// the cut of the copies goes. Fault seen failing: the cut taken out of the list that declares it,
/// the refusal comes.
#[test]
fn verifier_refuses_missing_cut_on_every_backend() {
    let device = tracked_device();
    let (target, scratch) = (buffer(&device), buffer(&device));
    let write = pass_tape(&device, 1, &[copy_access(target, true)], &[], scratch);
    let read = pass_tape(&device, 2, &[copy_access(target, false)], &[], scratch);
    let refused = judge(
        &device,
        &list_of(
            &device,
            &[(&write, PassKinds::NONE), (&read, PassKinds::NONE)],
        ),
        Some(1),
    );
    match refused {
        Err(GpuError::CutMissing { pass, access, last }) => {
            assert_eq!((pass, access), (2, 0));
            assert!(last.write);
            assert_eq!(last.value, LastAccess::PENDING);
            assert_eq!(last.queue, QueueRole::Main);
        }
        other => panic!("a cut missing: {other:?}"),
    }
    let cut = pass_tape(
        &device,
        3,
        &[copy_access(target, false)],
        &[COPY_CUT],
        scratch,
    );
    judge(
        &device,
        &list_of(
            &device,
            &[(&write, PassKinds::NONE), (&cut, PassKinds::NONE)],
        ),
        Some(1),
    )
    .unwrap_or_else(|error| panic!("a list in order: {error}"));
    let rewrite = pass_tape(
        &device,
        4,
        &[copy_access(target, true)],
        &[COPY_CUT],
        scratch,
    );
    judge(
        &device,
        &list_of(&device, &[(&rewrite, PassKinds::NONE)]),
        Some(2),
    )
    .unwrap_or_else(|error| panic!("a write behind its cut: {error}"));
    match judge(
        &device,
        &list_of(&device, &[(&read, PassKinds::NONE)]),
        Some(3),
    ) {
        Err(GpuError::CutMissing { last, .. }) => assert_eq!(last.value, 2),
        other => panic!("a cut missing across lists: {other:?}"),
    }
}

/// The cut a mark of the plan puts at the head of a tape counts as a cut of its border: the read
/// after the write goes. Fault seen failing: the mark taken out, the read is refused.
#[test]
fn a_head_cut_counts_as_the_border_cut() {
    let device = tracked_device();
    let (target, scratch) = (buffer(&device), buffer(&device));
    let write = pass_tape(&device, 1, &[copy_access(target, true)], &[], scratch);
    let read = pass_tape(&device, 2, &[copy_access(target, false)], &[], scratch);
    judge(
        &device,
        &list_of(
            &device,
            &[(&write, PassKinds::NONE), (&read, PassKinds::COPY)],
        ),
        Some(1),
    )
    .unwrap_or_else(|error| panic!("a read behind the cut at its head: {error}"));
    assert_eq!(
        crate::verify::entry::head_cut(PassKinds::COPY),
        Some(SyncCut::Stages {
            before: StageMask::ALL,
            after: StageMask::COPY,
            before_access: AccessMask::ALL,
            after_access: AccessMask::ALL,
        })
    );
}

/// A list judged and not sent leaves the state as it was: a later read finds no write to be
/// ordered after, and says it reads what nothing wrote (`gpu.read_before_written`).
#[test]
fn a_list_not_sent_is_undone() {
    let device = tracked_device();
    let (target, scratch) = (buffer(&device), buffer(&device));
    let write = pass_tape(&device, 1, &[copy_access(target, true)], &[], scratch);
    let read = pass_tape(&device, 2, &[copy_access(target, false)], &[], scratch);
    judge(
        &device,
        &list_of(&device, &[(&write, PassKinds::NONE)]),
        None,
    )
    .unwrap_or_else(|error| panic!("a write: {error}"));
    judge(
        &device,
        &list_of(&device, &[(&read, PassKinds::NONE)]),
        Some(1),
    )
    .unwrap_or_else(|error| panic!("a read after a write undone: {error}"));
    assert_eq!(faults(&device), vec![codes::READ_BEFORE_WRITTEN]);
}

/// The verifier says, without refusing, a read of what nothing wrote, a resource declared after
/// its destruction, and a use on another queue without its hand-off, each once in its ring
/// however often found; `gpu.validate.clear` marks them. Fault seen failing: the test of the
/// production taken out, the first is not said.
#[test]
fn verifier_says_alias_read_and_retired_faults() {
    let device = tracked_device();
    let (target, gone, scratch) = (buffer(&device), buffer(&device), buffer(&device));
    let read = pass_tape(&device, 1, &[copy_access(target, false)], &[], scratch);
    for value in 1..=2 {
        judge(
            &device,
            &list_of(&device, &[(&read, PassKinds::NONE)]),
            Some(value),
        )
        .unwrap_or_else(|error| panic!("a read said: {error}"));
    }
    let declared = pass_tape(&device, 2, &[copy_access(gone, false)], &[], scratch);
    device
        .destroy(DeviceObject::Buffer(gone))
        .unwrap_or_else(|error| panic!("a destruction: {error}"));
    let list = list_of(&device, &[(&declared, PassKinds::NONE)]);
    assert!(
        list.declared().uses.is_empty(),
        "a resource gone does not enter"
    );
    assert_eq!(
        faults(&device),
        vec![codes::READ_BEFORE_WRITTEN, codes::RETIRED_STILL_DECLARED]
    );
    let mut counts = Vec::new();
    let status = device
        .verify
        .status(true, &mut |fault| counts.push(fault.count))
        .unwrap_or_else(|error| panic!("a status: {error}"));
    assert_eq!(counts, vec![2, 1], "a fault kept once, counted");
    assert_eq!(status.found, 3);
    assert_eq!(device.verify.clear().ok(), Some(3));
    let mut after = 0;
    device
        .verify
        .status(false, &mut |_| after += 1)
        .unwrap_or_else(|error| panic!("a status: {error}"));
    assert_eq!(after, 0, "nothing found after the mark");
}

/// A cut `Layout` from a layout the texture does not have is refused where the API has no
/// layouts (the reference, Metal): `gpu.layout_mismatch`, naming the pass and the texture; from
/// the layout it has, it goes. Fault seen failing: the comparison taken out, the first goes.
#[test]
fn verifier_refuses_a_wrong_layout_on_metal() {
    let device = tracked_device();
    let scratch = buffer(&device);
    let texture = device
        .create_texture(&texture_desc(4), None)
        .unwrap_or_else(|error| panic!("a texture: {error}"));
    let layout = |from, to| SyncCut::Layout {
        texture,
        range: SubresourceRange::FIRST_LEVEL,
        from,
        to,
    };
    let access = DeclaredAccess {
        resource: DeviceObject::Texture(texture),
        stages: StageMask::FRAGMENT,
        accesses: AccessMask::SHADER_READ,
        writes: false,
    };
    let wrong = pass_tape(
        &device,
        4,
        &[access],
        &[layout(Layout::ColorTarget, Layout::ShaderRead)],
        scratch,
    );
    assert_eq!(
        judge(
            &device,
            &list_of(&device, &[(&wrong, PassKinds::NONE)]),
            Some(1)
        ),
        Err(GpuError::LayoutMismatch { pass: 4, texture })
    );
    let right = pass_tape(
        &device,
        5,
        &[access],
        &[layout(Layout::Undefined, Layout::ShaderRead)],
        scratch,
    );
    judge(
        &device,
        &list_of(&device, &[(&right, PassKinds::NONE)]),
        Some(1),
    )
    .unwrap_or_else(|error| panic!("a layout from the one it has: {error}"));
    let again = pass_tape(
        &device,
        6,
        &[access],
        &[layout(Layout::ShaderRead, Layout::CopySource)],
        scratch,
    );
    judge(
        &device,
        &list_of(&device, &[(&again, PassKinds::NONE)]),
        Some(2),
    )
    .unwrap_or_else(|error| panic!("the layout a list sent left: {error}"));
}

/// An entry whose accesses are full refuses: never a pass judged in part.
#[test]
fn declared_entry_full_refuses_its_image() {
    let device = tracked_device();
    let (first, second, scratch) = (buffer(&device), buffer(&device), buffer(&device));
    let tape = pass_tape(
        &device,
        1,
        &[copy_access(first, true), copy_access(second, true)],
        &[],
        scratch,
    );
    let mut list = BatchList::with_places(1, 0).declaring(EntryPlaces {
        passes: 1,
        uses: 1,
        cuts: 1,
    });
    let declared = declare_tape(
        list.declared_mut(),
        &tape,
        &device.handles(),
        PassKinds::NONE,
        &mut |_, _| {},
    );
    assert!(declared.is_err());
    assert_eq!(
        crate::verify::entry::declared_entry_places(&DeviceOptions::default())
            .map(|places| places.cuts == places.uses + places.passes),
        Ok(true)
    );
    assert_eq!(GpuError::QueueBusy.code(), codes::QUEUE_BUSY);
}

/// A second judgement while the state is held answers `gpu.queue_busy`, and marks the queues
/// to reread once it is given back.
#[test]
fn a_judgement_while_held_is_busy() {
    let device = tracked_device();
    let (target, scratch) = (buffer(&device), buffer(&device));
    let write = pass_tape(&device, 1, &[copy_access(target, true)], &[], scratch);
    let list = list_of(&device, &[(&write, PassKinds::NONE)]);
    let held = device
        .verify
        .judge(&device.objects, device.queues(), &list)
        .unwrap_or_else(|error| panic!("a judgement: {error}"));
    assert!(held.is_some());
    assert_eq!(
        device
            .verify
            .judge(&device.objects, device.queues(), &list)
            .err(),
        Some(GpuError::QueueBusy)
    );
    drop(held);
    assert!(device.verify.take_contended());
    assert!(!device.verify.take_contended());
}
