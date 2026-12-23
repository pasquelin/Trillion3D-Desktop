use t3dd_base::HasErrorCode;

use super::*;
use crate::backend::submit::{BatchList, DeclaredWait, EntryFull, EntryPlaces};
use crate::conformance::whole;
use crate::device::GpuDevice;
use crate::memory::kinds::BufferUsage;
use crate::model::error::codes;
use crate::model::handles::BufferId;
use crate::retire::tests::{buffer_with, device, texture_desc};
use crate::tape::cut::{PassKinds, SubresourceRange};
use crate::tape::format::{
    CHANNELS, ColorAttachment, LoadAction, RenderPassDesc, StoreAction, TextureRegion,
};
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

/// The tape of the pass 1 on `device`, writing `target` by a copy, then filling `scratch`.
fn write_of(device: &GpuDevice, target: BufferId, scratch: BufferId) -> CommandTape {
    pass_tape(device, 1, &[copy_access(target, true)], &[], scratch)
}

/// The tape of the pass 2 on `device`, reading `target` by a copy without a cut, then filling
/// `scratch`.
fn read_of(device: &GpuDevice, target: BufferId, scratch: BufferId) -> CommandTape {
    pass_tape(device, 2, &[copy_access(target, false)], &[], scratch)
}

/// A device of the reference, the verifier on, with a target and a scratch buffer, and the tape
/// of the pass 1 writing the target.
fn written() -> (GpuDevice, BufferId, BufferId, CommandTape) {
    let device = tracked_device();
    let (target, scratch) = (buffer(&device), buffer(&device));
    let write = write_of(&device, target, scratch);
    (device, target, scratch, write)
}

/// The change of the layout of the first level of `texture` from `from` to `to`.
fn layout(texture: TextureId, from: Layout, to: Layout) -> SyncCut {
    SyncCut::Layout {
        texture,
        range: SubresourceRange::FIRST_LEVEL,
        from,
        to,
    }
}

/// A list on `device` declaring `tapes`, each with the mark of its head.
fn list_of(device: &GpuDevice, tapes: &[(&CommandTape, PassKinds)]) -> BatchList {
    let mut list = BatchList::with_places(1, 0).declaring(PLACES);
    for (tape, head) in tapes {
        declare_tape(list.declared_mut(), tape, *head, device)
            .unwrap_or_else(|_| panic!("an entry of room"));
    }
    list
}

/// Judges `list` on `device` and sends it at `value` when the verifier lets it go.
fn judge(device: &GpuDevice, list: &BatchList, value: Option<u64>) -> Result<(), GpuError> {
    let judged = device.verify.judge(device.queues(), list)?;
    if let (Some(judged), Some(value)) = (judged, value) {
        judged.sent(value);
    }
    Ok(())
}

/// Judges `list` on `device` while the next two borrows of the state are refused: the judgement
/// answers `gpu.queue_busy`.
#[track_caller]
fn busy_after_two_refusals(device: &GpuDevice, list: &BatchList) {
    device.verify.refuse_borrows(2);
    assert_eq!(
        device.verify.judge(device.queues(), list).err(),
        Some(GpuError::QueueBusy)
    );
}

/// The codes of the faults of the ring, since the opening.
fn faults(device: &GpuDevice) -> Vec<ErrorCode> {
    let faults = device.verify_faults_for_tests();
    faults.into_iter().map(|(code, _)| code).collect()
}

/// The cut of the copies after the copies.
const COPY_CUT: SyncCut = SyncCut::Stages {
    before: StageMask::COPY,
    after: StageMask::COPY,
    before_access: AccessMask::COPY_WRITE,
    after_access: AccessMask::COPY_READ,
};

/// A pass written by two tapes, the second going on with the first, is one pass: judged against
/// the cuts of its first tape, its accesses declared once, a new access of its second tape added; the
/// same from the entries of their kept forms. Faults seen failing: the second tape not said to go
/// on, the list is refused (`gpu.cut_missing`); the entry of its kept form opening a pass again.
#[test]
fn a_pass_of_two_tapes_is_judged_once() {
    let device = tracked_device();
    let (target, other, scratch) = (buffer(&device), buffer(&device), buffer(&device));
    let accesses = [copy_access(target, true), copy_access(other, true)];
    let part = |shown: &[DeclaredAccess], goes_on: bool| {
        let header = PassHeader {
            accesses: shown,
            ..PassHeader::main(1, PassRegion::image(0))
        };
        crate::encode::tests::copy_tape(&device, &header, |recorder| {
            if goes_on {
                recorder.continues_pass();
            }
            recorder.fill_buffer(whole(scratch, 16), 1);
        })
    };
    let (one, _) = accesses.split_at(1);
    let first = part(one, false);
    let list = |second: &CommandTape| {
        list_of(
            &device,
            &[(&first, PassKinds::NONE), (second, PassKinds::NONE)],
        )
    };
    let whole_pass = list(&part(&accesses, true));
    let declared = whole_pass.declared();
    assert_eq!((declared.passes.len(), declared.uses.len()), (1, 2));
    judge(&device, &whole_pass, Some(1)).unwrap_or_else(|error| panic!("one pass: {error}"));
    let mut kept = BatchList::with_places(1, 0).declaring(PLACES);
    for tape in [&first, &part(&accesses, true)] {
        kept.declared_mut()
            .append(&crate::verify::entry::declared_entry_of(tape, &device))
            .unwrap_or_else(|_| panic!("an entry of room"));
    }
    assert_eq!(kept.declared().passes, whole_pass.declared().passes);
    assert_eq!(kept.declared().uses, whole_pass.declared().uses);
    let refused = judge(&device, &list(&part(&accesses, false)), Some(2));
    assert!(matches!(refused, Err(GpuError::CutMissing { .. })));
}

/// A read of a buffer after its write, on the same queue, without a cut, is refused by the
/// verifier on the reference (`gpu.cut_missing`, naming the write and its pass), within a list
/// and across two lists, the second against the value the first received; the same read behind
/// the cut of the copies goes. Fault seen failing: the cut taken out of the list that declares it,
/// the refusal comes.
#[test]
fn verifier_refuses_missing_cut_on_every_backend() {
    let (device, target, scratch, write) = written();
    let read = read_of(&device, target, scratch);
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
    // The refusal is a fault found too, kept in the ring.
    assert_eq!(faults(&device), vec![codes::CUT_MISSING]);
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
    let (device, target, scratch, write) = written();
    let read = read_of(&device, target, scratch);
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

/// `the_cuts_of_a_render_pass_that_clears_are_those_of_its_border` (spec
/// `331-carte-graphique-metal-dessin-et-calcul` point 20): a target written by a copy, then cleared
/// and drawn by a render pass whose cut is recorded inside it, as the render graph records it: the
/// cut orders the whole pass, the list goes; a cut that holds back the copies alone does not order
/// it. Fault seen failing: the cuts after a `BeginRender` that clears left out of the border, the
/// first list refused.
#[test]
fn the_cuts_of_a_render_pass_that_clears_are_those_of_its_border() {
    let device = tracked_device();
    let scratch = buffer(&device);
    let target = device
        .create_texture(&texture_desc(4), None)
        .unwrap_or_else(|error| panic!("a texture: {error}"));
    let access = |stages, accesses| DeclaredAccess {
        resource: DeviceObject::Texture(target),
        stages,
        accesses,
        writes: true,
    };
    let drawn = |pass, after| {
        let header = PassHeader {
            accesses: &[access(StageMask::COLOR_OUTPUT, AccessMask::COLOR_WRITE)],
            ..PassHeader::main(pass, PassRegion::image(0))
        };
        device
            .begin_render(
                &RenderPassDesc {
                    colors: &[ColorAttachment {
                        target: TextureRegion::corner(target),
                        load: LoadAction::Clear([0.0; CHANNELS]),
                        store: StoreAction::Store,
                    }],
                    depth: None,
                    resumes: false,
                    suspends: false,
                },
                &header,
            )
            .and_then(|mut recorder| {
                recorder.cuts(&[SyncCut::Stages {
                    before: StageMask::COPY,
                    after,
                    before_access: AccessMask::COPY_WRITE,
                    after_access: AccessMask::ALL,
                }]);
                recorder.finish()
            })
            .unwrap_or_else(|error| panic!("a render pass: {error}"))
    };
    let write = pass_tape(
        &device,
        1,
        &[access(StageMask::COPY, AccessMask::COPY_WRITE)],
        &[],
        scratch,
    );
    let judged = |render: &CommandTape| {
        judge(
            &device,
            &list_of(
                &device,
                &[(&write, PassKinds::NONE), (render, PassKinds::NONE)],
            ),
            None,
        )
    };
    assert_eq!(judged(&drawn(2, StageMask::COLOR_OUTPUT)), Ok(()));
    assert!(matches!(
        judged(&drawn(3, StageMask::COPY)),
        Err(GpuError::CutMissing { pass: 3, .. })
    ));
}

/// A list judged and not sent leaves the state as it was: a later read finds no write to be
/// ordered after, and says it reads what nothing wrote (`gpu.read_before_written`).
#[test]
fn a_list_not_sent_is_undone() {
    let (device, target, scratch, write) = written();
    let read = read_of(&device, target, scratch);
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
    let declared = read_of(&device, gone, scratch);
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
        &[layout(texture, Layout::ColorTarget, Layout::ShaderRead)],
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
        &[layout(texture, Layout::Undefined, Layout::ShaderRead)],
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
        &[layout(texture, Layout::ShaderRead, Layout::CopySource)],
        scratch,
    );
    judge(
        &device,
        &list_of(&device, &[(&again, PassKinds::NONE)]),
        Some(2),
    )
    .unwrap_or_else(|error| panic!("the layout a list sent left: {error}"));
}

/// A pass `pass` on `device` that copies into `scratch`, its texture `texture` entered from `from`
/// by its border, then given back for a copy that reads it, by a cut after its command.
fn given_back(
    device: &GpuDevice,
    (scratch, texture): (BufferId, TextureId),
    pass: u32,
    from: Layout,
) -> CommandTape {
    let access = DeclaredAccess {
        resource: DeviceObject::Texture(texture),
        stages: StageMask::COPY,
        accesses: AccessMask::COPY_WRITE,
        writes: true,
    };
    let header = PassHeader {
        accesses: &[access],
        ..PassHeader::main(pass, PassRegion::image(0))
    };
    crate::encode::tests::copy_tape(device, &header, |recorder| {
        recorder.cuts(&[COPY_CUT, layout(texture, from, Layout::CopyDestination)]);
        recorder.fill_buffer(whole(scratch, 16), pass);
        recorder.cuts(&[
            COPY_CUT,
            layout(texture, Layout::CopyDestination, Layout::CopySource),
        ]);
    })
}

/// `the_layout_a_pass_leaves_is_the_one_the_next_finds`: a pass that gives its texture back in the
/// layout its owner reads, by a cut after its commands, sent again and again as the render graph
/// does at each image: every list goes, and no fault is said; one that enters from another layout
/// is refused still. The same from the entry of a kept form. Fault: the cuts after the commands of
/// a pass left out of its declared entry (the second list refused, and every one after it).
#[test]
fn the_layout_a_pass_leaves_is_the_one_the_next_finds() {
    let device = tracked_device();
    let scratch = buffer(&device);
    let texture = device
        .create_texture(&texture_desc(4), None)
        .unwrap_or_else(|error| panic!("a texture: {error}"));
    let copied = |pass, from| given_back(&device, (scratch, texture), pass, from);
    let first = copied(1, Layout::Undefined);
    let next = copied(2, Layout::CopySource);
    assert_eq!(next.changes(), 1, "the layout it leaves, noted");
    let sent = |tape: &CommandTape, value| {
        judge(
            &device,
            &list_of(&device, &[(tape, PassKinds::NONE)]),
            Some(value),
        )
    };
    assert_eq!(sent(&first, 1), Ok(()));
    assert_eq!(sent(&next, 2), Ok(()));
    let mut kept = BatchList::with_places(1, 0).declaring(PLACES);
    kept.declared_mut()
        .append(&crate::verify::entry::declared_entry_of(&next, &device))
        .unwrap_or_else(|_| panic!("an entry of room"));
    assert_eq!(judge(&device, &kept, Some(3)), Ok(()));
    assert_eq!(sent(&next, 4), Ok(()));
    assert_eq!(faults(&device), Vec::new());
    assert_eq!(
        sent(&copied(3, Layout::CopyDestination), 5),
        Err(GpuError::LayoutMismatch { pass: 3, texture })
    );
}

/// `a_pass_without_a_command_reads_what_was_written`: the last pass that reads a texture written
/// before records no command, and its exit forgets the texture, as the render graph does on an API
/// that keeps layouts: the read is judged before the exit, no fault is said. The same from the
/// entry of a kept form; the next pass that reads the texture is said to read nothing, the content
/// forgotten. Fault: the cuts of the exit taken for those of the border, no command between them
/// (`gpu.read_before_written` said of a texture written).
#[test]
fn a_pass_without_a_command_reads_what_was_written() {
    for kept in [false, true] {
        let device = tracked_device();
        let scratch = buffer(&device);
        let texture = device
            .create_texture(&texture_desc(4), None)
            .unwrap_or_else(|error| panic!("a texture: {error}"));
        let write = given_back(&device, (scratch, texture), 1, Layout::Undefined);
        let access = DeclaredAccess {
            resource: DeviceObject::Texture(texture),
            stages: StageMask::COPY,
            accesses: AccessMask::COPY_READ,
            writes: false,
        };
        let reads = |pass| {
            let header = PassHeader {
                accesses: &[access],
                ..PassHeader::main(pass, PassRegion::image(0))
            };
            crate::encode::tests::copy_tape(&device, &header, |recorder| {
                recorder.cuts(&[COPY_CUT]);
                recorder.exit_cuts(&[SyncCut::Discard { texture }]);
            })
        };
        let sent = |tape: &CommandTape, value| {
            let mut list = BatchList::with_places(1, 0).declaring(PLACES);
            let entry = list.declared_mut();
            let declared = if kept {
                entry.append(&crate::verify::entry::declared_entry_of(tape, &device))
            } else {
                declare_tape(entry, tape, PassKinds::NONE, &device)
            };
            declared.unwrap_or_else(|_| panic!("an entry of room"));
            judge(&device, &list, Some(value))
        };
        assert_eq!(sent(&write, 1), Ok(()));
        let empty = reads(2);
        assert_eq!(empty.changes(), 1, "what it forgets, noted");
        assert_eq!(sent(&empty, 2), Ok(()));
        assert_eq!(faults(&device), Vec::new(), "the texture was written");
        assert_eq!(sent(&reads(3), 3), Ok(()));
        assert_eq!(faults(&device), [codes::READ_BEFORE_WRITTEN], "forgotten");
    }
}

/// A pass written by two tapes, the last of which gives its texture back, sent again and again on an
/// API that keeps layouts: every list goes, whether that last tape holds a command before its cuts or
/// its cuts alone (a part of the pass that has nothing to do); the same from the entries of their
/// kept forms. Faults: the changes of a tape that goes on with a pass left out of its entry (the
/// second list refused); those before its first command taken for a border (the second list refused,
/// the last tape without a command); those of a kept entry left out as it joins its pass.
#[test]
fn the_last_tape_of_a_pass_says_the_layout_it_leaves() {
    for (last_works, kept) in [(true, false), (false, false), (true, true), (false, true)] {
        let device = tracked_device();
        let scratch = buffer(&device);
        let texture = device
            .create_texture(&texture_desc(4), None)
            .unwrap_or_else(|error| panic!("a texture: {error}"));
        let access = DeclaredAccess {
            resource: DeviceObject::Texture(texture),
            stages: StageMask::COPY,
            accesses: AccessMask::COPY_WRITE,
            writes: true,
        };
        let sent = |pass: u32, from| {
            let header = PassHeader {
                accesses: &[access],
                ..PassHeader::main(pass, PassRegion::image(0))
            };
            let first = crate::encode::tests::copy_tape(&device, &header, |recorder| {
                recorder.cuts(&[COPY_CUT, layout(texture, from, Layout::CopyDestination)]);
                recorder.fill_buffer(whole(scratch, 16), pass);
            });
            let last = crate::encode::tests::copy_tape(&device, &header, |recorder| {
                recorder.continues_pass();
                if last_works {
                    recorder.fill_buffer(whole(scratch, 16), pass);
                }
                recorder.cuts(&[
                    COPY_CUT,
                    layout(texture, Layout::CopyDestination, Layout::CopySource),
                ]);
            });
            assert_eq!(last.changes(), 1, "the layout it leaves, noted");
            let mut list = BatchList::with_places(1, 0).declaring(PLACES);
            for tape in [&first, &last] {
                let entry = list.declared_mut();
                let declared = if kept {
                    entry.append(&crate::verify::entry::declared_entry_of(tape, &device))
                } else {
                    declare_tape(entry, tape, PassKinds::NONE, &device)
                };
                declared.unwrap_or_else(|_| panic!("an entry of room"));
            }
            judge(&device, &list, Some(u64::from(pass)))
        };
        assert_eq!(sent(1, Layout::Undefined), Ok(()), "{last_works} {kept}");
        assert_eq!(sent(2, Layout::CopySource), Ok(()), "{last_works} {kept}");
        assert_eq!(sent(3, Layout::CopySource), Ok(()), "{last_works} {kept}");
        assert_eq!(
            sent(4, Layout::CopyDestination),
            Err(GpuError::LayoutMismatch { pass: 4, texture }),
            "{last_works} {kept}"
        );
    }
}

/// The changes of textures after the commands of a pass: counted in what an entry must hold, and
/// declared for the verifier alone. Faults: the changes left out of the count of `fits` (an entry
/// one cut short said to hold); the changes declared with the verifier off.
#[test]
fn changes_after_the_commands_are_counted_and_declared_for_the_verifier_alone() {
    let device = tracked_device();
    let scratch = buffer(&device);
    let texture = device
        .create_texture(&texture_desc(4), None)
        .unwrap_or_else(|error| panic!("a texture: {error}"));
    let tape = given_back(&device, (scratch, texture), 1, Layout::Undefined);
    let held_in = |cuts| {
        let places = EntryPlaces { cuts, ..PLACES };
        crate::verify::entry::fits(places, &[&tape], |_| PassKinds::NONE)
    };
    assert_eq!(held_in(3), Ok(()), "two cuts of border, one change");
    assert_eq!(held_in(2), Err(EntryFull::Cuts));
    let declared = || {
        let list = list_of(&device, &[(&tape, PassKinds::NONE)]);
        let passes = list.declared().passes;
        passes
            .iter()
            .map(|pass| (pass.cuts, pass.changes))
            .collect::<Vec<_>>()
    };
    assert_eq!(declared(), [(2, 1)], "the verifier on");
    device.verify.want_tracking(false);
    assert_eq!(declared(), [(2, 0)], "the verifier off");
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
    let declared = declare_tape(list.declared_mut(), &tape, PassKinds::NONE, &device);
    assert!(declared.is_err());
    assert_eq!(
        crate::verify::entry::declared_entry_places(&DeviceOptions::default())
            .map(|places| places.cuts == 2 * places.uses + places.passes),
        Ok(true)
    );
    assert_eq!(GpuError::QueueBusy.code(), codes::QUEUE_BUSY);
}

/// A second judgement while the state is held answers `gpu.queue_busy`, and marks the queues
/// to reread once it is given back.
#[test]
fn a_judgement_while_held_is_busy() {
    let (device, _, _, write) = written();
    let list = list_of(&device, &[(&write, PassKinds::NONE)]);
    let held = device
        .verify
        .judge(device.queues(), &list)
        .unwrap_or_else(|error| panic!("a judgement: {error}"));
    assert!(held.is_some());
    assert_eq!(
        device.verify.judge(device.queues(), &list).err(),
        Some(GpuError::QueueBusy)
    );
    drop(held);
    assert!(device.verify.take_contended());
    assert!(!device.verify.take_contended());
}

/// `gpu.validate.api` asked on a realization that does not run with the validation of its API
/// (the reference has none) is said: `gpu.validate.status` says it asked and not in force, and
/// `gpu.status` says `needs_relaunch`; not asked, `off`.
#[test]
fn api_validation_requested_is_said() {
    let mut options = DeviceOptions::default();
    options.validate.api = true;
    let asked = device(&options);
    let status = asked
        .verify
        .status(false, &mut |_| {})
        .unwrap_or_else(|error| panic!("a status: {error}"));
    assert!(status.api);
    assert!(!status.api_active, "the reference runs without it");
    assert_eq!(asked.verify.api_validation_text(), "needs_relaunch");
    let unasked = tracked_device();
    assert_eq!(unasked.verify.api_validation_text(), "off");
}

/// `gpu.status` says the check of the declared accesses: `on` by default, `off` when the project
/// turned it off. Fault seen failing: the field not written, it says nothing.
#[test]
fn the_status_says_the_check_of_the_declared_accesses() {
    let status = |options: &DeviceOptions| {
        let device = device(options);
        crate::commands::status::live_status(crate::commands::status::GpuStatus::default(), &device)
            .declared_access_check
    };
    assert_eq!(status(&DeviceOptions::default()), "on");
    let mut off = DeviceOptions::default();
    off.validate.declared_accesses = false;
    assert_eq!(status(&off), "off");
}

/// Tapes recorded by several threads at once, then submitted in one list: the cut forgotten in
/// one of them is found at the submission, wherever it was recorded. Fault seen failing: the
/// replay of the list taken out, nothing is refused.
#[test]
fn verifier_runs_with_parallel_recording() {
    /// Fixed (test): the threads that record.
    const RECORDERS: u32 = 4;
    let (device, target, scratch, write) = written();
    let reads: Vec<CommandTape> = std::thread::scope(|scope| {
        let recorders: Vec<_> = (0..RECORDERS)
            .map(|rank| {
                let device = &device;
                scope.spawn(move || {
                    // The last forgets its cut.
                    let cuts: &[SyncCut] = if rank + 1 == RECORDERS {
                        &[]
                    } else {
                        &[COPY_CUT]
                    };
                    pass_tape(
                        device,
                        rank + 2,
                        &[copy_access(target, false)],
                        cuts,
                        scratch,
                    )
                })
            })
            .collect();
        recorders
            .into_iter()
            .map(|recorder| {
                recorder
                    .join()
                    .unwrap_or_else(|_| panic!("a recording thread"))
            })
            .collect()
    });
    let mut tapes = vec![(&write, PassKinds::NONE)];
    tapes.extend(reads.iter().map(|tape| (tape, PassKinds::NONE)));
    match judge(&device, &list_of(&device, &tapes), Some(1)) {
        Err(GpuError::CutMissing { pass, .. }) => assert_eq!(pass, RECORDERS + 1),
        other => panic!("the forgotten cut found: {other:?}"),
    }
}

/// A read on the main queue of what the compute queue, folded on the same native queue, wrote
/// asks the wait of the main queue on the compute queue (`SAME_QUEUE`) beside the cut at its head:
/// the true logical queues are judged, though the native queue orders both. Without the wait,
/// refused; with it, it goes. The compute queue is folded by the options, never left to the
/// machine. Fault seen failing: the folded queues judged as one, the wait forgotten goes.
#[test]
fn verifier_sees_a_folded_wait_forgotten() {
    let mut options = DeviceOptions::default();
    options.validate.tracking = true;
    assert_eq!(
        options.paths.set(
            crate::model::path::Technique::AsyncCompute,
            crate::model::path::PathForce::Fallback
        ),
        Ok(())
    );
    let device = device(&options);
    let queues = device.queues();
    assert_eq!(
        queues.native(QueueRole::Compute),
        queues.native(QueueRole::Main),
        "the compute queue folded by the options"
    );
    let (target, scratch) = (buffer(&device), buffer(&device));
    let compute = [copy_access(target, true)];
    let header = PassHeader {
        accesses: &compute,
        ..PassHeader::on(1, QueueRole::Compute, PassRegion::image(0))
    };
    let write = crate::encode::tests::copy_tape(&device, &header, |recorder| {
        recorder.fill_buffer(whole(scratch, 16), 1);
    });
    let read = read_of(&device, target, scratch);
    let forgotten = list_of(
        &device,
        &[(&write, PassKinds::NONE), (&read, PassKinds::ALL)],
    );
    match judge(&device, &forgotten, Some(1)) {
        Err(GpuError::CutMissing { last, .. }) => assert_eq!(last.queue, QueueRole::Compute),
        other => panic!("the wait forgotten: {other:?}"),
    }
    let mut waited = list_of(
        &device,
        &[(&write, PassKinds::NONE), (&read, PassKinds::ALL)],
    );
    waited.declared_mut().add_wait(DeclaredWait {
        on: QueueRole::Main,
        of: QueueRole::Compute,
        value: DeclaredWait::SAME_QUEUE,
    });
    judge(&device, &waited, Some(1)).unwrap_or_else(|error| panic!("the wait declared: {error}"));
}

/// The entry of an image follows the order of its list, through blocks encoded on several
/// workers: the first tape writes a buffer, each later one reads it behind its cut; the image is
/// submitted, and nothing is said read before written. Fault seen failing: the write taken out of
/// the declaration of the first tape, each read is said before written.
#[test]
fn declared_entry_follows_the_list_order() {
    /// Fixed (test): the tapes that read.
    const READERS: u32 = 6;
    let mut options = DeviceOptions::default();
    options.validate.tracking = true;
    options.tapes.encode.min_block_words = 1;
    let device = std::sync::Arc::new(device(&options));
    let mut images = crate::encode::tests::images(&device, 2, true);
    let (target, scratch) = (buffer(&device), buffer(&device));
    assert_eq!(device.claim_image_cases(0), Ok(()));
    let mut tapes = vec![crate::encode::ImageTape::Recorded(pass_tape(
        &device,
        1,
        &[copy_access(target, true)],
        &[],
        scratch,
    ))];
    for rank in 0..READERS {
        tapes.push(crate::encode::ImageTape::Recorded(pass_tape(
            &device,
            rank + 2,
            &[copy_access(target, false)],
            &[COPY_CUT],
            scratch,
        )));
    }
    crate::encode::tests::lend_all(&device, tapes);
    images.run();
    assert!(device.take_back_image_tapes().is_some());
    assert_eq!(crate::encode::tests::refused_images(&device), 0);
    assert_eq!(faults(&device), Vec::<ErrorCode>::new());
}

/// A buffer of `bytes` bytes placed at `offset` of `heap`.
fn placed(
    device: &GpuDevice,
    heap: crate::model::handles::HeapId,
    offset: u64,
    bytes: u64,
) -> BufferId {
    let desc = crate::retire::tests::buffer_desc(bytes);
    let desc = crate::memory::kinds::BufferDesc {
        usage: desc.usage.with(BufferUsage::COPY_DESTINATION),
        ..desc
    };
    device
        .create_buffer(
            &desc,
            Some(crate::memory::kinds::Placement { heap, offset }),
        )
        .unwrap_or_else(|error| panic!("a placed buffer: {error}"))
}

/// The facts of a buffer are written by its creation and read by the verifier without the table
/// of the objects (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 3): its heap and its range when
/// placed, none for an allocation of its own, nothing for a handle whose slot was taken again.
/// Fault seen failing: the facts not written at the creation, none is read.
#[test]
fn facts_are_read_at_creation_without_the_table() {
    let device = tracked_device();
    let heap = device
        .create_heap(&crate::retire::tests::heap_desc(8_192))
        .unwrap_or_else(|error| panic!("a heap: {error}"));
    let target = placed(&device, heap, 4_096, 1_024);
    assert_eq!(
        device.verify.births.read(DeviceObject::Buffer(target)),
        Some(crate::verify::birth::Facts {
            mips: 1,
            layers: 1,
            placed: Some((heap.raw().index(), 4_096, 1_024)),
        })
    );
    let own = buffer(&device);
    assert_eq!(
        device
            .verify
            .births
            .read(DeviceObject::Buffer(own))
            .map(|facts| facts.placed),
        Some(None)
    );
    device
        .destroy(DeviceObject::Buffer(target))
        .unwrap_or_else(|error| panic!("a destruction: {error}"));
    for _ in 0..3 {
        crate::submit::tests::service_point(&device);
    }
    let again = placed(&device, heap, 0, 1_024);
    if again.raw().index() == target.raw().index() {
        assert_eq!(
            device.verify.births.read(DeviceObject::Buffer(target)),
            None,
            "the slot taken again: the old handle reads nothing"
        );
    }
}

/// Three buffers of one heap: the third overlaps the first and not the second. Accessed after
/// both without a cut `Alias`, it is said, though the second was accessed last; behind its cut,
/// nothing more is said. Made out of the order of their offsets, the list of the heap is kept
/// sorted by offset, its walk stopped past the range. Faults seen failing: only the object
/// accessed last in the heap compared, nothing is said; the third put at the head of its list,
/// the walk stops at the second, past its range, and the first is never read.
#[test]
fn an_alias_is_judged_against_every_overlapping_object() {
    let device = tracked_device();
    let heap = device
        .create_heap(&crate::retire::tests::heap_desc(8_192))
        .unwrap_or_else(|error| panic!("a heap: {error}"));
    let first = placed(&device, heap, 0, 2_048);
    let second = placed(&device, heap, 4_096, 2_048);
    let third = placed(&device, heap, 1_024, 2_048);
    let scratch = buffer(&device);
    let writes = |pass, target, cuts: &[SyncCut]| {
        pass_tape(&device, pass, &[copy_access(target, true)], cuts, scratch)
    };
    let (one, two) = (writes(1, first, &[]), writes(2, second, &[]));
    judge(
        &device,
        &list_of(&device, &[(&one, PassKinds::NONE), (&two, PassKinds::NONE)]),
        Some(1),
    )
    .unwrap_or_else(|error| panic!("two buffers apart: {error}"));
    assert_eq!(faults(&device), Vec::<ErrorCode>::new());
    let unaliased = writes(3, third, &[]);
    judge(
        &device,
        &list_of(&device, &[(&unaliased, PassKinds::NONE)]),
        Some(2),
    )
    .unwrap_or_else(|error| panic!("an alias said, not refused: {error}"));
    assert_eq!(faults(&device), vec![codes::ALIAS_STILL_LIVE]);
    // The first takes its memory back behind its cut, then the third behind its own.
    let back = writes(
        4,
        first,
        &[SyncCut::Alias {
            before: Some(DeviceObject::Buffer(third)),
            after: DeviceObject::Buffer(first),
        }],
    );
    let aliased = writes(
        5,
        third,
        &[SyncCut::Alias {
            before: Some(DeviceObject::Buffer(first)),
            after: DeviceObject::Buffer(third),
        }],
    );
    judge(
        &device,
        &list_of(
            &device,
            &[(&back, PassKinds::NONE), (&aliased, PassKinds::NONE)],
        ),
        Some(3),
    )
    .unwrap_or_else(|error| panic!("the aliases cut: {error}"));
    assert_eq!(faults(&device), vec![codes::ALIAS_STILL_LIVE]);
}

/// A background tape of the pass `pass` on the main queue, declaring `accesses`, beginning with
/// `cuts`, then filling `filled`.
fn background_tape(
    device: &GpuDevice,
    pass: u32,
    accesses: &[DeclaredAccess],
    cuts: &[SyncCut],
    filled: BufferId,
) -> CommandTape {
    let header = PassHeader {
        accesses,
        ..PassHeader::main(pass, PassRegion::without())
    };
    crate::encode::tests::copy_tape(device, &header, |recorder| {
        if !cuts.is_empty() {
            recorder.cuts(cuts);
        }
        recorder.fill_buffer(whole(filled, 16), pass);
    })
}

/// An image list and a background submission deposited behind a held token keep their declared
/// entry until they leave: each writes a buffer, and a read of it without a cut after they left
/// is refused against that write (`gpu.cut_missing`). Fault seen failing: the entry of the case
/// of ticket not carried by the list as it leaves, the write of the background is not known and
/// the read after it goes.
#[test]
fn a_deposited_list_keeps_its_entry() {
    use crate::submit::BackgroundSubmit;

    let mut options = DeviceOptions::default();
    options.validate.tracking = true;
    let device = std::sync::Arc::new(device(&options));
    let mut images = crate::encode::tests::images(&device, 2, true);
    let main = device.queues().native(QueueRole::Main);
    let reference = crate::retire::tests::reference(&device);
    let (by_image, by_background, scratch) = (buffer(&device), buffer(&device), buffer(&device));
    // A read after `written` left, without a cut: refused against its write.
    let read_after = |pass, written| {
        let read = pass_tape(&device, pass, &[copy_access(written, false)], &[], scratch);
        match judge(
            &device,
            &list_of(&device, &[(&read, PassKinds::NONE)]),
            None,
        ) {
            Err(GpuError::CutMissing { last, .. }) => assert!(last.write),
            other => panic!("the write of the deposit known: {other:?}"),
        }
    };
    // The image: a write, deposited behind the token, then drained.
    reference.hold_token(main, true);
    assert_eq!(device.claim_image_cases(0), Ok(()));
    let refused = crate::encode::tests::refused_images(&device);
    crate::encode::tests::lend_all(
        &device,
        vec![crate::encode::ImageTape::Recorded(pass_tape(
            &device,
            1,
            &[copy_access(by_image, true)],
            &[],
            scratch,
        ))],
    );
    images.run();
    assert!(device.take_back_image_tapes().is_some());
    assert_eq!(device.image_case_word(main, 0), Some(u64::MAX), "deposited");
    reference.hold_token(main, false);
    device.drain_every_queue();
    assert_eq!(crate::encode::tests::refused_images(&device), refused);
    read_after(2, by_image);
    // The background: a write, deposited behind the token, then drained.
    reference.hold_token(main, true);
    let write = background_tape(
        &device,
        3,
        &[copy_access(by_background, true)],
        &[],
        scratch,
    );
    let queued = device
        .submit_background(QueueRole::Main, &[&write], &[], None)
        .unwrap_or_else(|error| panic!("deposited: {error}"));
    assert!(
        matches!(queued, BackgroundSubmit::Queued(_)),
        "deposited behind the token: {queued:?}"
    );
    reference.hold_token(main, false);
    device.drain_every_queue();
    read_after(4, by_background);
}

/// A list of an image that the verifier refuses as it leaves its deposit (`gpu.cut_missing`, a
/// write then a read without a cut) is discarded with its refusal: its batches give their cases
/// back, the image is said refused, and its case serves the next image, which goes. Fault seen
/// failing: the refused list not discarded, its cases stay taken.
#[test]
fn a_deposited_list_refused_by_the_verifier_is_discarded() {
    let mut options = DeviceOptions::default();
    options.validate.tracking = true;
    let device = std::sync::Arc::new(device(&options));
    let mut images = crate::encode::tests::images(&device, 2, true);
    let main = device.queues().native(QueueRole::Main);
    let reference = crate::retire::tests::reference(&device);
    let (target, scratch) = (buffer(&device), buffer(&device));
    let tape = |pass, writes| {
        crate::encode::ImageTape::Recorded(pass_tape(
            &device,
            pass,
            &[copy_access(target, writes)],
            &[],
            scratch,
        ))
    };
    reference.hold_token(main, true);
    // A background submission waits first behind the token: the image list goes behind it,
    // judged only as it leaves.
    let ahead = buffer(&device);
    let first = background_tape(&device, 9, &[copy_access(ahead, true)], &[], scratch);
    let queued = device.submit_background(QueueRole::Main, &[&first], &[], None);
    assert!(
        matches!(queued, Ok(crate::submit::BackgroundSubmit::Queued(_))),
        "{queued:?}"
    );
    assert_eq!(device.claim_image_cases(0), Ok(()));
    let refused = crate::encode::tests::refused_images(&device);
    crate::encode::tests::lend_all(&device, vec![tape(1, true), tape(2, false)]);
    images.run();
    assert!(device.take_back_image_tapes().is_some());
    assert_eq!(device.image_case_word(main, 0), Some(u64::MAX), "deposited");
    reference.hold_token(main, false);
    device.drain_every_queue();
    assert_ne!(device.image_case_word(main, 0), Some(u64::MAX), "left");
    assert_eq!(
        reference.image_cases_taken(main),
        0,
        "its batches discarded"
    );
    assert!(crate::encode::tests::refused_images(&device) > refused);
    // The next image, in order, goes.
    let refused = crate::encode::tests::refused_images(&device);
    assert_eq!(device.claim_image_cases(0), Ok(()));
    crate::encode::tests::lend_all(&device, vec![tape(3, true)]);
    images.run();
    assert!(device.take_back_image_tapes().is_some());
    device.drain_every_queue();
    assert_eq!(crate::encode::tests::refused_images(&device), refused);
    assert_eq!(reference.image_cases_taken(main), 0);
}

/// A background submission that the verifier refuses as it leaves its deposit is discarded:
/// its ticket says the refusal, its case of ticket and its reserves are given back, and the next
/// background submission on its queue leaves. Fault seen failing: the refused list not
/// discarded, its batch stays in the list of one place, and the next deposit waits forever.
#[test]
fn a_deposited_background_refused_by_the_verifier_is_discarded() {
    use crate::submit::{BackgroundState, BackgroundSubmit};

    let mut options = DeviceOptions::default();
    options.validate.tracking = true;
    let device = device(&options);
    let main = device.queues().native(QueueRole::Main);
    let reference = crate::retire::tests::reference(&device);
    let free = device.free_ticket_cases(main);
    let held = reference.background_reserves_held();
    let (target, scratch) = (buffer(&device), buffer(&device));
    let write = background_tape(&device, 1, &[copy_access(target, true)], &[], scratch);
    let read = background_tape(&device, 2, &[copy_access(target, false)], &[], scratch);
    reference.hold_token(main, true);
    // A first submission waits behind the token: the faulty one goes behind it, judged only as
    // it leaves.
    let ahead = buffer(&device);
    let first = background_tape(&device, 9, &[copy_access(ahead, true)], &[], scratch);
    let first = device.submit_background(QueueRole::Main, &[&first], &[], None);
    assert!(
        matches!(first, Ok(BackgroundSubmit::Queued(_))),
        "{first:?}"
    );
    let queued = device
        .submit_background(QueueRole::Main, &[&write, &read], &[], None)
        .unwrap_or_else(|error| panic!("deposited: {error}"));
    let BackgroundSubmit::Queued(ticket) = queued else {
        panic!("deposited behind the token: {queued:?}");
    };
    reference.hold_token(main, false);
    device.drain_every_queue();
    assert_eq!(
        device.background_state(ticket),
        Ok(BackgroundState::Refused(codes::CUT_MISSING))
    );
    assert_eq!(device.free_ticket_cases(main), free, "its case given back");
    crate::submit::tests::service_point(&device);
    assert_eq!(
        reference.background_reserves_held(),
        held,
        "its batch discarded"
    );
    let again = device.submit_background(QueueRole::Main, &[&write], &[], None);
    assert!(
        matches!(again, Ok(BackgroundSubmit::Submitted(_))),
        "the next leaves: {again:?}"
    );
}

/// A background submission of more passes than `gpu.validate.background_passes` is refused by
/// `gpu.table_full`, nothing deposited, its case of ticket given back. Fault seen failing: the
/// entry not filled, it goes.
#[test]
fn a_background_entry_full_is_refused() {
    let mut options = DeviceOptions::default();
    options.validate.background_passes = 1;
    let device = device(&options);
    let main = device.queues().native(QueueRole::Main);
    let free = device.free_ticket_cases(main);
    let (target, scratch) = (buffer(&device), buffer(&device));
    let write = background_tape(&device, 1, &[copy_access(target, true)], &[], scratch);
    let again = background_tape(
        &device,
        2,
        &[copy_access(target, true)],
        &[COPY_CUT],
        scratch,
    );
    let refused = device.submit_background(QueueRole::Main, &[&write, &again], &[], None);
    assert!(
        matches!(
            refused,
            Err(GpuError::TableFull { setting, capacity: 1, .. })
                if setting == crate::GpuValidateSettings::BACKGROUND_PASSES_NAME
        ),
        "{refused:?}"
    );
    assert_eq!(device.free_ticket_cases(main), free, "its case given back");
    let alone = device.submit_background(QueueRole::Main, &[&write], &[], None);
    assert!(alone.is_ok(), "{alone:?}");
}

/// A case of subresource holds its layout and its link in eight bytes, what
/// `gpu.validate.max_subresources` says it reserves per case. Fault seen failing: a field added
/// to the case, its size grows past what the setting says.
#[test]
fn a_case_of_subresource_holds_eight_bytes() {
    assert_eq!(size_of::<Subresource>(), 8);
}

/// A judgement refused while another queue held the state, given back between the refusal and
/// the mark, is not lost: the mark, then a full fence, then a second try that finds the state
/// free, its own mark withdrawn then, so that nobody rereads for it. Refused twice, its refusal
/// stays until whoever gives the state back reads it, once; a judgement that succeeds at its
/// second try meanwhile never takes the refusal of another out. Faults seen failing: the second
/// try taken out, the judgement answers `gpu.queue_busy` though the state is free; the mark not
/// withdrawn, a reread for nothing; the word cleared at a success, the refusal is lost.
#[test]
fn a_judgement_refused_once_tries_again_behind_its_mark() {
    let (device, _, _, write) = written();
    let list = list_of(&device, &[(&write, PassKinds::NONE)]);
    device.verify.refuse_borrows(1);
    let judged = device.verify.judge(device.queues(), &list);
    assert!(matches!(judged, Ok(Some(_))), "{:?}", judged.as_ref().err());
    drop(judged);
    assert!(!device.verify.take_contended(), "its own mark withdrawn");
    busy_after_two_refusals(&device, &list);
    device.verify.refuse_borrows(1);
    let judged = device.verify.judge(device.queues(), &list);
    assert!(matches!(judged, Ok(Some(_))), "{:?}", judged.as_ref().err());
    drop(judged);
    assert!(device.verify.take_contended(), "the refusal read once");
    assert!(!device.verify.take_contended());
}

/// A list the verifier refuses for a fault of its own (`gpu.cut_missing`), after it held the
/// state, rereads the queues for a judgement another queue saw refused meanwhile: its list,
/// deposited, would otherwise wait for a send that may never come. Fault seen failing: the
/// refusal returned at once, the mark is still there after it.
#[test]
fn a_refused_list_rereads_for_a_judgement_refused_meanwhile() {
    let (device, target, scratch, write) = written();
    let read = read_of(&device, target, scratch);
    let alone = list_of(&device, &[(&write, PassKinds::NONE)]);
    busy_after_two_refusals(&device, &alone);
    let mut faulty = list_of(
        &device,
        &[(&write, PassKinds::NONE), (&read, PassKinds::NONE)],
    );
    let main = device.queues().native(QueueRole::Main);
    assert!(matches!(
        device.submit_list(main, &mut faulty, &[]),
        Err(GpuError::CutMissing { .. })
    ));
    assert!(!device.verify.take_contended(), "read by the refused list");
}

/// `gpu.validate.status` reads the counts of the state the last judgement published, never the
/// state: while a judgement holds it, the status still says the cases taken, and takes nothing
/// a judgement would find taken. Fault seen failing: the status reads the state, none while
/// it is held.
#[test]
fn the_status_reads_what_the_last_judgement_published() {
    let device = tracked_device();
    let scratch = buffer(&device);
    let texture = device
        .create_texture(&texture_desc(4), None)
        .unwrap_or_else(|error| panic!("a texture: {error}"));
    let access = DeclaredAccess {
        resource: DeviceObject::Texture(texture),
        stages: StageMask::FRAGMENT,
        accesses: AccessMask::SHADER_READ,
        writes: false,
    };
    let read = pass_tape(&device, 1, &[access], &[], scratch);
    let list = list_of(&device, &[(&read, PassKinds::NONE)]);
    judge(&device, &list, Some(1)).unwrap_or_else(|error| panic!("a judgement: {error}"));
    let held = device
        .verify
        .judge(device.queues(), &list)
        .unwrap_or_else(|error| panic!("a judgement: {error}"));
    assert!(held.is_some());
    let status = device
        .verify
        .status(true, &mut |_| {})
        .unwrap_or_else(|error| panic!("a status: {error}"));
    assert!(status.cases > 0, "{status:?}");
    assert!(status.capacity >= status.cases);
    drop(held);
}

/// The cut at the head of a tape holds back, for each mark, the stages whose sorts the mark
/// holds: the table computed at compilation equals the reading of every stage it replaces.
/// Fault seen failing: the table indexed by a mark shifted by one, the stages of another sort
/// are held back.
#[test]
fn the_head_cut_holds_the_stages_of_its_sorts() {
    for bits in 1..(1_u8 << PassKinds::BITS) {
        let mark = PassKinds::of_bits(bits);
        let stages = (0..u32::BITS)
            .map(|bit| StageMask(1 << bit))
            .filter(|stage| StageMask::ALL.intersects(*stage))
            .filter(|stage| PassKinds::of_stages(*stage).intersects(mark))
            .fold(StageMask::NONE, StageMask::with);
        assert!(
            matches!(
                crate::verify::entry::head_cut(mark),
                Some(SyncCut::Stages { before: StageMask::ALL, after, .. }) if after == stages
            ),
            "{mark:?}"
        );
    }
    assert_eq!(crate::verify::entry::head_cut(PassKinds::NONE), None);
}

/// A declared entry found full says the setting that sizes the part full: its passes, the
/// number of tapes of an image for a list and `gpu.validate.background_passes` for a
/// background submission, `gpu.tape.max_growth_factor` and `gpu.tape.reservoir_max_bytes` too
/// for a list, in the journal; its accesses and its cuts, `gpu.validate.declared_per_pass`, with
/// the setting their passes follow; one refusal, `gpu.table_full`.
/// Faults seen failing: one setting named for every part, the accesses of a list name the tapes
/// of an image; the growth not named, the journal names one setting.
#[test]
fn an_entry_full_names_the_setting_of_its_part() {
    use crate::backend::submit::{DeclaredEntry, EntryFull};
    use crate::verify::entry::{BACKGROUND_ENTRY, LIST_ENTRY, entry_full};
    let entry = DeclaredEntry::with_places(PLACES);
    let named = |full, kind| match entry_full(full, &entry, kind) {
        GpuError::TableFull {
            setting, capacity, ..
        } => (setting, capacity),
        other => panic!("not a table full: {other:?}"),
    };
    let per_pass = crate::GpuValidateSettings::DECLARED_PER_PASS_NAME;
    assert_eq!(
        named(EntryFull::Passes, LIST_ENTRY),
        (
            crate::settings::tape::GpuTapeSettings::TAPES_PER_IMAGE_NAME,
            8
        )
    );
    assert_eq!(
        named(EntryFull::Passes, BACKGROUND_ENTRY),
        (crate::GpuValidateSettings::BACKGROUND_PASSES_NAME, 8)
    );
    assert_eq!(named(EntryFull::Uses, LIST_ENTRY), (per_pass, 16));
    assert_eq!(named(EntryFull::Cuts, BACKGROUND_ENTRY), (per_pass, 24));
    assert_eq!(
        entry_full(EntryFull::Uses, &entry, LIST_ENTRY).code(),
        codes::TABLE_FULL
    );
    // The passes of a list are the tapes of an image times their growth: both are named.
    use crate::settings::tape::GpuTapeSettings;
    assert_eq!(
        LIST_ENTRY.sizing(EntryFull::Passes),
        (
            "passes",
            GpuTapeSettings::TAPES_PER_IMAGE_NAME,
            [
                Some(GpuTapeSettings::MAX_GROWTH_FACTOR_NAME),
                Some(GpuTapeSettings::RESERVOIR_MAX_BYTES_NAME)
            ]
        )
    );
    // Its accesses and its cuts, per tape of an image.
    assert_eq!(
        LIST_ENTRY.sizing(EntryFull::Uses).2,
        [Some(GpuTapeSettings::TAPES_PER_IMAGE_NAME), None]
    );
    assert_eq!(
        LIST_ENTRY.sizing(EntryFull::Cuts).2,
        LIST_ENTRY.sizing(EntryFull::Uses).2
    );
    assert_eq!(
        BACKGROUND_ENTRY.sizing(EntryFull::Passes).2,
        [None, None],
        "the passes of a background submission sized by one setting"
    );
    assert_eq!(
        BACKGROUND_ENTRY.sizing(EntryFull::Uses).2,
        [
            Some(crate::GpuValidateSettings::BACKGROUND_PASSES_NAME),
            None
        ]
    );
}

/// `gpu.validate.tracking` turned on while the device runs: the verifier reserves its state at
/// the next service point and judges from there; an object made before is unknown to it and
/// never refused (a write then a read of it without a cut goes), one made after is judged (the
/// same list refused, `gpu.cut_missing`). Turned off, it judges nothing at once and gives its
/// state back at the next service point. Faults seen failing: the change not carried, the list
/// on the buffer made after goes; the facts of the objects not reserved again, nothing is ever
/// judged.
#[test]
fn tracking_turned_on_while_running_judges_from_the_next_service_point() {
    let mut options = DeviceOptions::default();
    options.validate.tracking = false;
    let device = device(&options);
    let scratch = buffer(&device);
    let before = buffer(&device);
    let unordered = |target| {
        let write = write_of(&device, target, scratch);
        let read = read_of(&device, target, scratch);
        list_of(
            &device,
            &[(&write, PassKinds::NONE), (&read, PassKinds::NONE)],
        )
    };
    let status = |device: &GpuDevice| {
        device
            .verify
            .status(true, &mut |_| {})
            .unwrap_or_else(|error| panic!("a status: {error}"))
    };
    assert!(!status(&device).tracking);
    device.verify.want_tracking(true);
    assert!(!status(&device).tracking, "taken at the service point");
    assert!(!device.verify.serve(), "nothing to reread");
    assert!(status(&device).tracking);
    assert!(status(&device).capacity > 0, "its state reserved");
    judge(&device, &unordered(before), Some(1))
        .unwrap_or_else(|error| panic!("an object made before is unknown: {error}"));
    let after = buffer(&device);
    assert!(matches!(
        judge(&device, &unordered(after), Some(2)),
        Err(GpuError::CutMissing { .. })
    ));
    device.verify.want_tracking(false);
    assert!(!status(&device).tracking, "off at once");
    judge(&device, &unordered(after), Some(3))
        .unwrap_or_else(|error| panic!("nothing judged once off: {error}"));
    assert!(!device.verify.serve(), "nothing to reread");
    assert_eq!(status(&device).capacity, 0, "its state given back");
}

/// `gpu.validate.tracking` turned off then on again before a service point gave its state back:
/// the lists that ran meanwhile, never judged, changed what it held; turned on, every object is
/// unseen again and an object made before is unknown, never refused. A texture moved from
/// `ShaderRead` to `CopySource` and a buffer whose write a cut ordered, both while it did not
/// judge: a list from `CopySource` that reads the buffer without a cut goes. Faults seen
/// failing: the state kept as it was reserved, the list is refused (`gpu.layout_mismatch`); the
/// state reset but the facts of the objects kept, it is refused too, the texture fresh in
/// `Undefined`.
#[test]
fn tracking_turned_on_again_forgets_what_it_did_not_judge() {
    let device = tracked_device();
    let (target, scratch) = (buffer(&device), buffer(&device));
    let texture = device
        .create_texture(&texture_desc(4), None)
        .unwrap_or_else(|error| panic!("a texture: {error}"));
    let read_texture = DeclaredAccess {
        resource: DeviceObject::Texture(texture),
        stages: StageMask::COPY,
        accesses: AccessMask::COPY_READ,
        writes: false,
    };
    let first = pass_tape(
        &device,
        1,
        &[copy_access(target, true), read_texture],
        &[layout(texture, Layout::Undefined, Layout::ShaderRead)],
        scratch,
    );
    judge(
        &device,
        &list_of(&device, &[(&first, PassKinds::NONE)]),
        Some(1),
    )
    .unwrap_or_else(|error| panic!("the first list: {error}"));
    device.verify.want_tracking(false);
    let unjudged = pass_tape(
        &device,
        2,
        &[copy_access(target, false), read_texture],
        &[
            COPY_CUT,
            layout(texture, Layout::ShaderRead, Layout::CopySource),
        ],
        scratch,
    );
    judge(
        &device,
        &list_of(&device, &[(&unjudged, PassKinds::NONE)]),
        Some(2),
    )
    .unwrap_or_else(|error| panic!("nothing judged once off: {error}"));
    device.verify.want_tracking(true);
    assert!(!device.verify.serve(), "nothing to reread");
    assert!(
        device
            .verify
            .status(false, &mut |_| {})
            .is_ok_and(|status| status.tracking)
    );
    let after = pass_tape(
        &device,
        3,
        &[copy_access(target, false), read_texture],
        &[layout(texture, Layout::CopySource, Layout::ShaderRead)],
        scratch,
    );
    judge(
        &device,
        &list_of(&device, &[(&after, PassKinds::NONE)]),
        Some(3),
    )
    .unwrap_or_else(|error| panic!("no fault of a stale state: {error}"));
    // The texture is read before anything wrote it, said by the first list alone.
    let found = faults(&device);
    assert!(
        !found
            .iter()
            .any(|code| [codes::LAYOUT_MISMATCH, codes::CUT_MISSING].contains(code)),
        "{found:?}"
    );
}

/// The service point that gives the state back reads the marks of the judgements refused while
/// it was held: `take_contended` no longer reads them once the verifier is not reserved, and a
/// list deposited behind would wait for nobody. Fault seen failing: the marks left in the word,
/// the service point answers that nothing is to reread.
#[test]
fn giving_the_state_back_rereads_for_a_judgement_refused() {
    let (device, _, _, write) = written();
    let list = list_of(&device, &[(&write, PassKinds::NONE)]);
    busy_after_two_refusals(&device, &list);
    device.verify.want_tracking(false);
    assert!(
        device.verify.serve(),
        "the refusal read by the service point"
    );
    assert_eq!(device.verify.contended.load(Ordering::Relaxed), 0);
    assert!(
        !device.verify.take_contended(),
        "not reserved: nothing to read"
    );
}

/// Turned on while a command reads the ring of the faults, the verifier reserves nothing and
/// tries again at the next service point: never reserved with a ring of no place, which would
/// keep no fault until the next opening. Fault seen failing: the borrow of the ring refused
/// and passed, the verifier reserved and its ring empty for good.
#[test]
fn tracking_waits_for_the_ring_read_by_a_command() {
    let mut options = DeviceOptions::default();
    options.validate.tracking = false;
    let device = device(&options);
    device.verify.want_tracking(true);
    let read = device
        .verify
        .faults
        .try_borrow()
        .unwrap_or_else(|_| panic!("the ring free"));
    assert!(!device.verify.serve());
    assert!(
        !device.verify.reserved.load(Ordering::Relaxed),
        "nothing reserved"
    );
    assert!(!device.verify.tracks());
    drop(read);
    assert!(!device.verify.serve());
    assert!(device.verify.tracks());
    assert!(
        device
            .verify
            .faults
            .try_borrow()
            .is_ok_and(|ring| ring.places > 0),
        "its ring reserved"
    );
}

/// A service point that finds `gpu.validate.tracking` off turns the verifier off, even when a
/// service point turned it on after the change was carried: never a verifier that judges with
/// its state given back. Its ring is kept: the status still says what it found. Fault seen
/// failing: the store left out, the verifier still says it judges, its state empty.
#[test]
fn a_service_point_turns_the_verifier_off() {
    let (device, target, scratch, write) = written();
    let read = read_of(&device, target, scratch);
    let refused = judge(
        &device,
        &list_of(
            &device,
            &[(&write, PassKinds::NONE), (&read, PassKinds::NONE)],
        ),
        Some(1),
    );
    assert!(matches!(refused, Err(GpuError::CutMissing { .. })));
    // The change carried, then a service point that read the old wish turned it on again.
    device.verify.wanted.store(false, Ordering::Relaxed);
    assert!(device.verify.tracks());
    assert!(!device.verify.serve());
    assert!(!device.verify.tracks(), "off");
    assert_eq!(faults(&device), [codes::CUT_MISSING], "its ring kept");
}

/// The ring of the faults finds a fingerprint kept by its table: a fault found again is counted
/// on its place, one replaced leaves the table, and every fault kept is found after many
/// replacements, the table never holding a fault gone nor growing. Fault seen failing: a fault
/// replaced left in the table, a later one of its fingerprint is counted on the place of another.
#[test]
fn the_ring_of_faults_finds_a_fingerprint_in_its_table() {
    /// Fixed (test): the places of the ring.
    const PLACES: usize = 16;
    /// Fixed (test): the faults found, three rounds of the ring.
    const FOUND: u32 = 48;
    let fault = |pass| VerifyFault {
        code: codes::CUT_MISSING,
        pass,
        resource: None,
        queue: Some(QueueRole::Main),
        count: 1,
        seen: 0,
    };
    let mut ring =
        FaultRing::with_places(PLACES, (0, 0)).unwrap_or_else(|error| panic!("a ring: {error}"));
    let index_room = ring.index.capacity();
    for pass in 0..FOUND {
        assert!(ring.keep(fault(pass)), "new: {pass}");
    }
    assert_eq!(ring.faults.len(), PLACES);
    // The last ones kept, each found once, counted on its place.
    for pass in FOUND - FOUND / 3..FOUND {
        assert!(!ring.keep(fault(pass)), "kept: {pass}");
    }
    assert!(ring.faults.iter().all(|kept| kept.count == 2));
    // One replaced long ago is new again.
    assert!(ring.keep(fault(0)));
    assert_eq!(ring.index.len(), PLACES, "one entry per fault kept");
    assert_eq!(ring.index.capacity(), index_room, "never grown");
}

/// The log of the cases keeps, per cut, the levels of the largest 2D texture the device admits,
/// read from its limits: 16 for a side of 32 768 texels, one for a side of one texel (or none),
/// 32 for the reference, which admits any side. Fault seen failing: a count written for one
/// machine, a device of longer sides loses its changes of the levels beyond.
#[test]
fn the_log_of_the_cases_follows_the_largest_texture() {
    /// Fixed (test): the longest side of a 2D texture under Metal on the machine of measure.
    const SIDE: u32 = 32_768;
    assert_eq!(undo_cases_per_cut(SIDE), 16);
    assert_eq!(undo_cases_per_cut(SIDE - 1), 15);
    assert_eq!(undo_cases_per_cut(1), 1);
    assert_eq!(undo_cases_per_cut(0), 1);
    let device = tracked_device();
    let options = DeviceOptions::default();
    let cuts = crate::verify::entry::declared_entry_places(&options)
        .and_then(|image| {
            crate::verify::entry::background_entry_places(&options)
                .map(|background| image.cuts.max(background.cuts))
        })
        .unwrap_or_else(|error| panic!("the places: {error}"));
    assert_eq!(
        device.verify.sizes.undo_cases,
        cuts.saturating_mul(undo_cases_per_cut(u32::MAX))
    );
    assert_eq!(undo_cases_per_cut(u32::MAX), 32);
}

/// The status of the verifier of `device`.
fn status_of(device: &GpuDevice) -> VerifyStatus {
    device
        .verify
        .status(false, &mut |_| {})
        .unwrap_or_else(|error| panic!("the status: {error}"))
}

/// Whether the verifier of `device` holds nothing: no state, no case, no node.
fn holds_nothing(device: &GpuDevice) -> bool {
    let state = device
        .verify
        .state
        .try_borrow()
        .unwrap_or_else(|_| panic!("the state free"));
    !device.verify.reserved.load(Ordering::Relaxed)
        && state.places.is_empty()
        && state.seen.capacity() == 0
        && state.cases.capacity() == 0
        && status_of(device).capacity == 0
}

/// Its memory refused at the opening, the device opens with the verifier off, which says so; the
/// same wish carried again (another field of `gpu.validate`, the installation of the module) does
/// not try again, nor does a service point; turned off and on again, it turns on. Faults seen
/// failing: the opening refused whole; the reservation tried at each service point or for the
/// same wish; the refusal kept for the next ask (never on again).
#[test]
fn a_refused_opening_waits_for_tracking_turned_off_and_on() {
    refuse_reservation_after(0);
    let device = tracked_device();
    let refused = status_of(&device);
    assert!(!refused.tracking && refused.refused, "{refused:?}");
    assert!(holds_nothing(&device));
    device.verify.want_tracking(true);
    for _ in 0..3 {
        assert!(!device.verify.serve());
    }
    assert!(!status_of(&device).tracking, "not tried again");
    device.verify.want_tracking(false);
    assert!(!device.verify.serve());
    device.verify.want_tracking(true);
    assert!(!device.verify.serve());
    let on = status_of(&device);
    assert!(on.tracking && !on.refused, "{on:?}");
}

/// Refused after a part was reserved (the state, then the facts refused), the verifier gives
/// back what it reserved. Fault seen failing: the state put in place before the facts were
/// asked, kept by a verifier off.
#[test]
fn a_refusal_after_a_part_gives_it_back() {
    let mut options = DeviceOptions::default();
    options.validate.tracking = false;
    let device = device(&options);
    refuse_reservation_after(1);
    device.verify.want_tracking(true);
    assert!(!device.verify.serve());
    assert!(status_of(&device).refused);
    assert!(holds_nothing(&device));
}

/// Turned off and on again before a service point, its state still reserved, then refused its
/// memory: everything it held is given back, the facts of the objects made before included, and
/// nothing holds two reservations at once. Fault seen failing: the old state and facts kept by a
/// verifier off, given back by nothing.
#[test]
fn a_refusal_while_reserved_gives_everything_back() {
    let device = tracked_device();
    let made = buffer(&device);
    assert!(
        device
            .verify
            .births
            .read(DeviceObject::Buffer(made))
            .is_some()
    );
    device.verify.want_tracking(false);
    device.verify.want_tracking(true);
    refuse_reservation_after(0);
    assert!(!device.verify.serve());
    assert!(status_of(&device).refused);
    assert!(holds_nothing(&device));
    assert_eq!(
        device.verify.births.read(DeviceObject::Buffer(made)),
        None,
        "the facts given back"
    );
}

/// Turned off and on again before a service point, its state still reserved, a judgement refused
/// while the state was held (its list deposited behind), then the memory refused: the service
/// point that gives the state back reads the mark and says the queues are to be reread, as when
/// it turns the verifier off. Fault seen failing: the state given back without the marks read,
/// `take_contended` reading them no more, the list deposited never sent.
#[test]
fn a_refusal_while_reserved_rereads_for_a_judgement_refused() {
    let (device, _, _, write) = written();
    let list = list_of(&device, &[(&write, PassKinds::NONE)]);
    busy_after_two_refusals(&device, &list);
    device.verify.want_tracking(false);
    device.verify.want_tracking(true);
    refuse_reservation_after(0);
    assert!(
        device.verify.serve(),
        "the refusal read by the service point"
    );
    assert!(status_of(&device).refused);
    assert_eq!(device.verify.contended.load(Ordering::Relaxed), 0);
    assert!(
        !device.verify.take_contended(),
        "not reserved: nothing to read"
    );
}
