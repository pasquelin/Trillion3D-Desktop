//! The cuts owed to a native queue, carried from a batch to the next of the same queue
//! (`docs/design/gpu.md` §3.9, amendment 29 line 1 (g)): on the reference, which counts the marks
//! of a head cut it receives, per native queue, and the sorts they hold back.

use core::sync::atomic::AtomicU8;
use std::time::{Duration, Instant};

use crate::test_images::TestImages;

use super::tests::{
    at_the_case_floor, blocks_of, buffer, copy_on, copy_pass, every_queue_folded, fill_word,
    images, kept_back, lend, lend_all, marks_of, read_word, refused_images, run_waiting,
    taken_back, tape_on, word_of, words,
};
use super::*;
use crate::backend::submit::SubmitBackend;
use crate::memory::kinds::{TextureDesc, TextureUsage};
use crate::memory::upload_ring::BackgroundRegion;
use crate::model::handles::BufferId;
use crate::model::handles::TextureId;
use crate::readback::{ReadSource, ReadbackRing};
use crate::retire::tests::{device, reference};
use crate::retire::tests::{every_queue_native, texture_desc};
use crate::submit::BackgroundSubmit;
use crate::tape::cut::{AccessMask, StageMask, SyncCut};
use crate::tape::format::BufferRange;
use crate::tape::format::{
    BufferCopy, ColorAttachment, LoadAction, RenderPassDesc, StoreAction, TextureCopy,
    TextureRegion, TimingLabel,
};
use crate::tape::recorder::PassRecorder;
use crate::tape::recorder::{PassHeader, PassRegion};

/// Fixed (test): the longest a thread of a test waits for another at a meeting point; a meeting
/// missed fails the test instead of holding it.
const PATIENCE: Duration = Duration::from_secs(5);

/// A cut from the copies to the stages `after`.
const fn cut_to(after: StageMask) -> SyncCut {
    SyncCut::Stages {
        before: StageMask::COPY,
        after,
        before_access: AccessMask::COPY_WRITE,
        after_access: AccessMask::COPY_READ,
    }
}

/// A tape on `role` that fills the word of `buffer`, then cuts towards `after`: it owes the
/// sorts of `after` to its native queue.
fn owing(device: &GpuDevice, role: QueueRole, buffer: BufferId, after: StageMask) -> ImageTape {
    ImageTape::Recorded(owing_tape(device, role, buffer, after))
}

/// The tape of `owing`.
fn owing_tape(
    device: &GpuDevice,
    role: QueueRole,
    buffer: BufferId,
    after: StageMask,
) -> CommandTape {
    tape_on(device, role, 7, |pass| {
        pass.fill_buffer(word_of(buffer), 7);
        pass.cuts(&[cut_to(after)]);
    })
}

/// The native queue of `role` on `device`.
fn native(device: &GpuDevice, role: QueueRole) -> NativeQueue {
    device.queues().native(role)
}

/// The marks of a head cut the reference received on the native queue of `role`, and the sorts
/// they held back since the last reading, taken.
fn received(device: &GpuDevice, role: QueueRole) -> (u64, PassKinds) {
    let queue = native(device, role);
    let reference = reference(device);
    (
        reference.head_cuts_on(queue),
        reference.take_head_cut_afters(queue),
    )
}

/// The marks of a head cut the reference receives on the native queue of `role` while `play`
/// runs, and the sorts they hold back.
fn marks_during(device: &GpuDevice, role: QueueRole, play: impl FnOnce()) -> (u64, PassKinds) {
    let (before, _) = received(device, role);
    play();
    let (after, kinds) = received(device, role);
    (after - before, kinds)
}

/// Runs one image of `tapes` on `device`, without waits of this image.
fn image(device: &Arc<GpuDevice>, images: &mut TestImages, tapes: Vec<ImageTape>) {
    run_waiting(device, images, tapes, &[]);
}

/// Encodes one image of `tapes` on `device` through `encoding`, a graph that does not submit,
/// on region `region`: the caller submits it.
fn encode_only(
    device: &Arc<GpuDevice>,
    encoding: &mut TestImages,
    region: u32,
    tapes: Vec<ImageTape>,
) {
    assert_eq!(device.claim_image_cases(region), Ok(()));
    lend_all(device, tapes);
    encoding.run();
}

/// Submits the image `encode_only` encoded, then takes its tapes back.
fn submit_encoded(device: &GpuDevice) {
    device.submit_image();
    assert!(device.take_back_image_tapes().is_some());
}

/// A device of the reference backend whose image is cut in one block per tape, on `parts`
/// workers: the plan of each of these tests shares its tapes the same way.
fn one_tape_a_block(parts: u32) -> (Arc<GpuDevice>, TestImages) {
    let device = Arc::new(device(&at_the_case_floor(DeviceOptions::default(), parts)));
    device.image.min_block_words.store(1, Ordering::Relaxed);
    let images = images(&device, parts, true);
    (device, images)
}

/// A texture of 4 × 4 texels of `rgba8_unorm` on `device`, a target of render passes and a
/// source and a target of copies.
fn target(device: &GpuDevice) -> TextureId {
    let desc = TextureDesc {
        usage: TextureUsage::RENDER_TARGET
            .with(TextureUsage::COPY_SOURCE)
            .with(TextureUsage::COPY_DESTINATION),
        ..texture_desc(4)
    };
    device
        .create_texture(&desc, None)
        .unwrap_or_else(|error| panic!("a texture: {error}"))
}

/// A render pass on `role` into `texture`, loaded as `load` says, then what `record` writes.
fn render_on(
    device: &GpuDevice,
    role: QueueRole,
    texture: TextureId,
    load: LoadAction,
    record: impl FnOnce(&mut PassRecorder<'_>),
) -> ImageTape {
    let colors = [ColorAttachment {
        target: TextureRegion::corner(texture),
        load,
        store: StoreAction::Store,
    }];
    let pass = RenderPassDesc {
        colors: &colors,
        depth: None,
        resumes: false,
        suspends: false,
    };
    let header = PassHeader {
        pass: 9,
        queue: role,
        region: PassRegion::without(),
        accesses: &[],
    };
    let mut recorder = device
        .begin_render(&pass, &header)
        .unwrap_or_else(|error| panic!("a render pass: {error}"));
    record(&mut recorder);
    ImageTape::Recorded(
        recorder
            .finish()
            .unwrap_or_else(|error| panic!("a tape: {error}")),
    )
}

/// The colour a clear of these tests writes.
const CLEARED: LoadAction = LoadAction::Clear([1.0, 0.0, 1.0, 1.0]);

/// Sets the hook of the points of stop of the cuts owed of `device`.
fn set_owed_stop(device: &GpuDevice, hook: Option<OwedStopHook>) {
    if let Ok(mut held) = device.image.owed_stop.try_borrow_mut() {
        *held = hook;
    }
}

/// A meeting point of two threads of a test: one stops at it and waits to be let go, the other
/// waits for it to stop, then lets it go. Never past `PATIENCE`.
struct Meeting {
    state: AtomicU8,
}

impl Meeting {
    /// Fixed (structure): nobody stopped.
    const OPEN: u8 = 0;
    /// Fixed (structure): a thread stopped.
    const STOPPED: u8 = 1;
    /// Fixed (structure): the thread stopped is let go.
    const LET_GO: u8 = 2;

    const fn new() -> Self {
        Self {
            state: AtomicU8::new(Self::OPEN),
        }
    }

    /// Opens it again for a new meeting.
    fn open(&self) {
        self.state.store(Self::OPEN, Ordering::SeqCst);
    }

    /// Waits until the state is `state`.
    fn wait_for(&self, state: u8) {
        let deadline = Instant::now() + PATIENCE;
        while self.state.load(Ordering::SeqCst) != state {
            assert!(Instant::now() < deadline, "a meeting missed");
            std::thread::yield_now();
        }
    }

    /// Stops here until let go.
    fn stop(&self) {
        self.state.store(Self::STOPPED, Ordering::SeqCst);
        self.wait_for(Self::LET_GO);
    }

    /// Waits for the other thread to stop.
    fn stopped(&self) {
        self.wait_for(Self::STOPPED);
    }

    /// Lets the thread stopped go.
    fn let_go(&self) {
        self.state.store(Self::LET_GO, Ordering::SeqCst);
    }
}

/// `a_trailing_cut_crosses_images`: an image whose one tape of `Main` ends with a cut towards the
/// copies, then the next image: its first tape of `Main` is marked at rank 0, towards the copies.
/// Fault seen failing: the plan that starts from no cut owed, no mark.
#[test]
fn a_trailing_cut_crosses_images() {
    let device = Arc::new(device(&DeviceOptions::default()));
    let mut images = images(&device, 1, true);
    let (from, to) = (buffer(&device, 1), buffer(&device, 1));
    image(
        &device,
        &mut images,
        vec![owing(&device, QueueRole::Main, from, StageMask::COPY)],
    );
    let marked = marks_during(&device, QueueRole::Main, || {
        image(
            &device,
            &mut images,
            vec![copy_on(&device, QueueRole::Main, from, to)],
        );
    });
    assert_eq!(marked, (1, PassKinds::COPY));
    assert_eq!(marks_of(&device), [vec![(0, PassKinds::COPY)]]);
    assert_eq!(words(&device, to), [7]);
}

/// A tape of a lease of `device` that fills the word of `buffer`, and the lease, which the caller
/// drops after the image.
fn leased_fill(device: &GpuDevice, buffer: BufferId) -> (ImageTape, BackgroundRegion<'_>) {
    crate::submit::tests::service_point(device);
    let leased = device
        .begin_background_region()
        .unwrap_or_else(|error| panic!("a lease: {error}"));
    let header = PassHeader {
        pass: 40,
        queue: QueueRole::Main,
        region: leased.pass_region(),
        accesses: &[],
    };
    let mut pass = device
        .begin_copy(&header)
        .unwrap_or_else(|error| panic!("a pass: {error}"));
    pass.fill_buffer(word_of(buffer), 40);
    let tape = pass
        .finish()
        .unwrap_or_else(|error| panic!("a tape: {error}"));
    (ImageTape::Recorded(tape), leased)
}

/// A reading of the word of `buffer` encoded at an image before, pushed again: skipped.
fn read_encoded_already(
    device: &Arc<GpuDevice>,
    images: &mut TestImages,
    ring: &ReadbackRing,
    buffer: BufferId,
) -> ImageTape {
    let (read, _ticket) = read_word(device, ring, buffer);
    lend(device, vec![read]);
    images.run();
    let read = taken_back(device)
        .pop()
        .unwrap_or_else(|| panic!("the read given back"));
    ImageTape::Recorded(read)
}

/// `a_trailing_cut_crosses_a_skipped_block`: three blocks of `Main` after the one that owes a cut
/// towards the copies: a reading encoded already, a tape of a lease, both skipped, then a copy:
/// the copy is marked towards the copies. Fault seen failing: the cut owed reset by a tape that
/// does not enter, no mark.
#[test]
fn a_trailing_cut_crosses_a_skipped_block() {
    let (device, mut images) = one_tape_a_block(6);
    let (first, next) = (buffer(&device, 1), buffer(&device, 1));
    let ring = device
        .create_readback_ring(1, 4)
        .unwrap_or_else(|error| panic!("a ring: {error}"));
    let read = read_encoded_already(&device, &mut images, &ring, first);
    let (lease, leased) = leased_fill(&device, first);
    let _ = received(&device, QueueRole::Main);
    run_waiting(
        &device,
        &mut images,
        vec![
            owing(&device, QueueRole::Main, first, StageMask::COPY),
            read,
            lease,
            copy_on(&device, QueueRole::Main, first, next),
        ],
        &[],
    );
    assert_eq!(blocks_of(&device), [(0, 0), (1, 1), (2, 2), (3, 3)]);
    assert_eq!(
        marks_of(&device),
        [vec![], vec![], vec![], vec![(3, PassKinds::COPY)]],
        "the copy after the blocks skipped begins with the cut owed"
    );
    assert_eq!(received(&device, QueueRole::Main).1, PassKinds::COPY);
    assert_eq!(words(&device, next), [7]);
    drop(leased);
}

/// `a_trailing_cut_behind_a_skipped_tape_is_kept`: the tape that owes a cut towards the copies,
/// then a tape of a lease that fills, skipped, then a copy: the copy is marked. Fault seen
/// failing: the tape skipped folded as if it entered, its fill serving the copies, no mark.
#[test]
fn a_trailing_cut_behind_a_skipped_tape_is_kept() {
    let (device, mut images) = one_tape_a_block(6);
    let (first, next) = (buffer(&device, 1), buffer(&device, 1));
    let (lease, leased) = leased_fill(&device, next);
    run_waiting(
        &device,
        &mut images,
        vec![
            owing(&device, QueueRole::Main, first, StageMask::COPY),
            lease,
            copy_on(&device, QueueRole::Main, first, next),
        ],
        &[],
    );
    assert_eq!(
        marks_of(&device),
        [vec![], vec![], vec![(2, PassKinds::COPY)]],
        "the copy begins with the cut owed"
    );
    assert_eq!(words(&device, next), [7]);
    drop(leased);
}

/// `a_cut_owed_past_commands_of_another_sort_is_carried`: a tape that cuts from the copies to the
/// render passes, then copies alone; the next block renders: it is marked towards the render
/// passes. Fault seen failing: the sorts owed reduced to a cut that ends its tape, no mark.
#[test]
fn a_cut_owed_past_commands_of_another_sort_is_carried() {
    let (device, mut images) = one_tape_a_block(2);
    let (from, to) = (buffer(&device, 1), buffer(&device, 1));
    let texture = target(&device);
    let owes_then_copies = tape_on(&device, QueueRole::Main, 1, |pass| {
        pass.fill_buffer(word_of(from), 3);
        pass.cuts(&[cut_to(StageMask::FRAGMENT)]);
        pass.copy_buffer(&BufferCopy {
            from: word_of(from),
            to,
            to_offset: 0,
        });
    });
    assert_eq!(owes_then_copies.kinds().1, PassKinds::RENDER);
    run_waiting(
        &device,
        &mut images,
        vec![
            ImageTape::Recorded(owes_then_copies),
            render_on(&device, QueueRole::Main, texture, CLEARED, |_| {}),
        ],
        &[],
    );
    assert_eq!(blocks_of(&device), [(0, 0), (1, 1)]);
    assert_eq!(
        marks_of(&device),
        [vec![], vec![(1, PassKinds::RENDER)]],
        "the render pass begins with the cut owed to the render passes"
    );
}

/// `a_refused_list_keeps_the_cut_owed`: an image owes a cut towards the copies; the list of
/// `Main` of the next image, which copies, is refused at its submission; the image after is
/// marked towards the copies. Fault seen failing: the cut owed written at the plan, the refused
/// image erased it, no mark.
#[test]
fn a_refused_list_keeps_the_cut_owed() {
    let device = Arc::new(device(&DeviceOptions::default()));
    let mut images = images(&device, 1, true);
    let (from, to) = (buffer(&device, 1), buffer(&device, 1));
    image(
        &device,
        &mut images,
        vec![owing(&device, QueueRole::Main, from, StageMask::COPY)],
    );
    reference(&device).refuse_next_submission(native(&device, QueueRole::Main));
    image(
        &device,
        &mut images,
        vec![copy_on(&device, QueueRole::Main, from, to)],
    );
    assert_eq!(refused_images(&device), 1, "the list refused");
    let marked = marks_during(&device, QueueRole::Main, || {
        image(
            &device,
            &mut images,
            vec![copy_on(&device, QueueRole::Main, from, to)],
        );
    });
    assert_eq!(marked, (1, PassKinds::COPY));
}

/// A hook that submits an empty background batch on `Main` once, at the first publication.
fn background_at_publication(device: &GpuDevice, _queue: NativeQueue, stop: OwedStop) {
    static FIRED: AtomicBool = AtomicBool::new(false);
    if stop == OwedStop::BeforePublication && !FIRED.swap(true, Ordering::SeqCst) {
        assert!(matches!(
            device.submit_background(QueueRole::Main, &[], &[], None),
            Ok(BackgroundSubmit::Submitted(_))
        ));
    }
}

/// `a_background_between_plan_and_send_pays_the_cut_owed`: image N − 1 owes a cut towards the
/// copies; a background batch called after its send, which encodes and enters the queue of
/// deposits between the plan and the send of N, receives its mark; and one called at the point
/// between the place N took and its publication receives it too. Faults seen failing: the plan
/// that writes the cut owed, N erases it before the background batch reads it; the publication
/// before the submission, the background batch stopped between the two takes its place before N
/// without its mark.
#[test]
fn a_background_between_plan_and_send_pays_the_cut_owed() {
    let device = Arc::new(device(&DeviceOptions::default()));
    let mut encoding = images(&device, 1, false);
    let (from, to) = (buffer(&device, 1), buffer(&device, 1));
    for stopped in [false, true] {
        encode_only(
            &device,
            &mut encoding,
            0,
            vec![owing(&device, QueueRole::Main, from, StageMask::COPY)],
        );
        submit_encoded(&device);
        encode_only(
            &device,
            &mut encoding,
            0,
            vec![copy_on(&device, QueueRole::Main, from, to)],
        );
        let marked = marks_during(&device, QueueRole::Main, || {
            if stopped {
                set_owed_stop(&device, Some(background_at_publication));
            } else {
                assert!(matches!(
                    device.submit_background(QueueRole::Main, &[], &[], None),
                    Ok(BackgroundSubmit::Submitted(_))
                ));
            }
            submit_encoded(&device);
            set_owed_stop(&device, None);
        });
        // The mark of the background batch; N was encoded before.
        assert_eq!(marked, (1, PassKinds::COPY), "stopped: {stopped}");
    }
}

/// Gives the token of `queue` back, and drains what it held.
pub(crate) fn give_back(device: &GpuDevice, queue: NativeQueue) {
    reference(device).hold_token(queue, false);
    device.reread_after_token(queue);
}

/// `a_deposit_refused_at_drain_keeps_the_cut_owed`: N − 1 owes a cut towards the copies; the list
/// of N, which copies, is deposited behind a held token, then refused at its drain; N + 1 is
/// marked towards the copies. Fault seen failing: the bits read not kept in the case of the
/// deposit, nothing given back, no mark.
#[test]
fn a_deposit_refused_at_drain_keeps_the_cut_owed() {
    let device = Arc::new(device(&DeviceOptions::default()));
    let mut images = images(&device, 1, true);
    let main = native(&device, QueueRole::Main);
    let (from, to) = (buffer(&device, 1), buffer(&device, 1));
    image(
        &device,
        &mut images,
        vec![owing(&device, QueueRole::Main, from, StageMask::COPY)],
    );
    reference(&device).hold_token(main, true);
    image(
        &device,
        &mut images,
        vec![copy_on(&device, QueueRole::Main, from, to)],
    );
    assert_eq!(
        device.image.owed_in_the_word(main),
        PassKinds::NONE,
        "the deposit published"
    );
    reference(&device).refuse_next_submission(main);
    give_back(&device, main);
    let marked = marks_during(&device, QueueRole::Main, || {
        image(
            &device,
            &mut images,
            vec![copy_on(&device, QueueRole::Main, from, to)],
        );
    });
    assert_eq!(marked, (1, PassKinds::COPY));
}

/// The point the drain of `a_refusal_at_drain_is_seen_by_the_next_plan` stops at, and the
/// meeting of its two threads.
static DRAIN_STOP: AtomicU8 = AtomicU8::new(0);
static DRAIN_MEETING: Meeting = Meeting::new();

/// The stops of `DRAIN_STOP`, by their rank.
const DRAIN_STOPS: [OwedStop; 3] = [
    OwedStop::BeforeCountDown,
    OwedStop::AfterCountDown,
    OwedStop::BeforeWord,
];

/// Stops at the point `DRAIN_STOP` names.
fn stop_at_drain(_device: &GpuDevice, _queue: NativeQueue, stop: OwedStop) {
    let named = DRAIN_STOPS
        .get(usize::from(DRAIN_STOP.load(Ordering::SeqCst)))
        .copied();
    if named == Some(stop) {
        DRAIN_MEETING.stop();
    }
}

/// Plans an image of one copy of `from` into `to` on region `region` of `device`, then says
/// whether its first tape of `Main` is marked towards the copies; the tapes taken back.
fn plan_marks_copy(device: &GpuDevice, region: u32, from: BufferId, to: BufferId) -> bool {
    assert_eq!(device.claim_image_cases(region), Ok(()));
    lend_all(device, vec![copy_on(device, QueueRole::Main, from, to)]);
    device.image.plan(device, 1);
    let marked = marks_of(device)
        .first()
        .is_some_and(|marks| marks.contains(&(0, PassKinds::COPY)));
    assert!(device.take_back_image_tapes().is_some());
    marked
}

/// `a_refusal_at_drain_is_seen_by_the_next_plan`: the deposit of N, which served the cut owed by
/// N − 1 towards the copies, refused at its drain by another thread, stopped between the giving
/// back of its bits and the going down of its count, then after it: the plan of N + 1, played at
/// each stop, marks its head; and the plan of N + 1 stopped between the cases of the deposits and
/// the word while the drain refuses the deposit whole: it marks its head. Faults seen failing:
/// the bits given back after the count goes down, the plan at the second stop reads neither;
/// the word read before the cases, the plan stopped between the two reads neither.
#[test]
fn a_refusal_at_drain_is_seen_by_the_next_plan() {
    let device = Arc::new(device(&DeviceOptions::default()));
    let mut images = images(&device, 1, true);
    let main = native(&device, QueueRole::Main);
    let (from, to) = (buffer(&device, 1), buffer(&device, 1));
    set_owed_stop(&device, Some(stop_at_drain));
    for (rank, stop) in DRAIN_STOPS.iter().enumerate() {
        // The stop named only once the deposit waits for its drain.
        DRAIN_STOP.store(u8::MAX, Ordering::SeqCst);
        DRAIN_MEETING.open();
        image(
            &device,
            &mut images,
            vec![owing(&device, QueueRole::Main, from, StageMask::COPY)],
        );
        reference(&device).hold_token(main, true);
        image(
            &device,
            &mut images,
            vec![copy_on(&device, QueueRole::Main, from, to)],
        );
        reference(&device).refuse_next_submission(main);
        DRAIN_STOP.store(u8::try_from(rank).unwrap_or(u8::MAX), Ordering::SeqCst);
        let marked = std::thread::scope(|scope| {
            if *stop == OwedStop::BeforeWord {
                let planner = scope.spawn(|| plan_marks_copy(&device, 1, from, to));
                DRAIN_MEETING.stopped();
                give_back(&device, main);
                DRAIN_MEETING.let_go();
                planner.join().unwrap_or(false)
            } else {
                let drainer = scope.spawn(|| give_back(&device, main));
                DRAIN_MEETING.stopped();
                let marked = plan_marks_copy(&device, 1, from, to);
                DRAIN_MEETING.let_go();
                assert!(drainer.join().is_ok());
                marked
            }
        });
        DRAIN_STOP.store(u8::MAX, Ordering::SeqCst);
        assert!(marked, "the plan of N + 1 at {stop:?} marks its head");
    }
    set_owed_stop(&device, None);
}

/// A hook that, once, enters a background batch that owes a cut towards the copies into the
/// queue of deposits of `Main` at the first publication: it takes its place behind the list
/// published.
fn owing_background_at_publication(device: &GpuDevice, _queue: NativeQueue, stop: OwedStop) {
    static FIRED: AtomicBool = AtomicBool::new(false);
    if stop == OwedStop::BeforePublication && !FIRED.swap(true, Ordering::SeqCst) {
        let target = buffer(device, 1);
        let tape = owing_tape(device, QueueRole::Main, target, StageMask::COPY);
        assert!(
            device
                .submit_background(QueueRole::Main, &[&tape], &[], None)
                .is_ok()
        );
    }
}

/// `a_lift_during_the_send_is_never_erased`: N − 1 owes a cut towards the copies, N reads it and
/// serves it; stopped between the `Ok` of its submission and its publication, a background batch
/// that owes a cut towards the copies enters the queue and takes its place behind N; N + 1, which
/// copies, is marked towards the copies. Fault seen failing: the publication that erases without
/// comparing the count of the lifts, the lift erased, no mark.
#[test]
fn a_lift_during_the_send_is_never_erased() {
    let device = Arc::new(device(&DeviceOptions::default()));
    let mut encoding = images(&device, 1, false);
    let (from, to) = (buffer(&device, 1), buffer(&device, 1));
    encode_only(
        &device,
        &mut encoding,
        0,
        vec![owing(&device, QueueRole::Main, from, StageMask::COPY)],
    );
    submit_encoded(&device);
    encode_only(
        &device,
        &mut encoding,
        0,
        vec![copy_on(&device, QueueRole::Main, from, to)],
    );
    set_owed_stop(&device, Some(owing_background_at_publication));
    submit_encoded(&device);
    set_owed_stop(&device, None);
    let marked = marks_during(&device, QueueRole::Main, || {
        encode_only(
            &device,
            &mut encoding,
            0,
            vec![copy_on(&device, QueueRole::Main, from, to)],
        );
        submit_encoded(&device);
    });
    assert_eq!(marked, (1, PassKinds::COPY));
}

/// A hook that, once, at the first publication, refuses the deposit just made on `Main` by a
/// drain of another thread.
fn refuse_deposit_at_publication(device: &GpuDevice, queue: NativeQueue, stop: OwedStop) {
    static FIRED: AtomicBool = AtomicBool::new(false);
    if stop == OwedStop::BeforePublication && !FIRED.swap(true, Ordering::SeqCst) {
        reference(device).refuse_next_submission(queue);
        std::thread::scope(|scope| {
            assert!(scope.spawn(|| give_back(device, queue)).join().is_ok());
        });
    }
}

/// `a_refusal_before_the_publication_is_never_erased`: N − 1 owes a cut towards the copies; the
/// list of N, which serves it, deposited behind a held token, is taken by a drain of another
/// thread between its entry in the queue and its publication, and refused; N + 1 is marked
/// towards the copies. Fault seen failing: the giving back that does not raise the count of the
/// lifts, the publication of N erases it, no mark.
#[test]
fn a_refusal_before_the_publication_is_never_erased() {
    let device = Arc::new(device(&DeviceOptions::default()));
    let mut encoding = images(&device, 1, false);
    let main = native(&device, QueueRole::Main);
    let (from, to) = (buffer(&device, 1), buffer(&device, 1));
    encode_only(
        &device,
        &mut encoding,
        0,
        vec![owing(&device, QueueRole::Main, from, StageMask::COPY)],
    );
    submit_encoded(&device);
    encode_only(
        &device,
        &mut encoding,
        0,
        vec![copy_on(&device, QueueRole::Main, from, to)],
    );
    reference(&device).hold_token(main, true);
    set_owed_stop(&device, Some(refuse_deposit_at_publication));
    submit_encoded(&device);
    set_owed_stop(&device, None);
    let marked = marks_during(&device, QueueRole::Main, || {
        encode_only(
            &device,
            &mut encoding,
            0,
            vec![copy_on(&device, QueueRole::Main, from, to)],
        );
        submit_encoded(&device);
    });
    assert_eq!(marked, (1, PassKinds::COPY));
}

/// Takes every case of a batch of image of the main queue of the reference: the batches, to
/// discard. An image encoded meanwhile is refused at its encoding.
fn take_every_image_case(device: &GpuDevice) -> Vec<NativeBatch> {
    let main = native(device, QueueRole::Main);
    let mut held = Vec::new();
    loop {
        let mut batch = NativeBatch::empty(BatchKind::Image, main);
        let report =
            reference(device).encode(&[], &device.handles(), 0, HeadCuts::NONE, &mut batch);
        if report.refused.is_some() {
            return held;
        }
        held.push(batch);
    }
}

/// `a_refused_image_keeps_the_cut_owed`: N − 1 owes a cut towards the copies; an image refused at
/// its plan (a cycle of its waits), then one refused at its encoding; the image after is marked
/// towards the copies. Fault seen failing: the cut owed written before the send, the images
/// refused erase it, no mark.
#[test]
fn a_refused_image_keeps_the_cut_owed() {
    let device = Arc::new(device(&DeviceOptions::default()));
    let mut images = images(&device, 1, true);
    let (from, to) = (buffer(&device, 1), buffer(&device, 1));
    image(
        &device,
        &mut images,
        vec![owing(&device, QueueRole::Main, from, StageMask::COPY)],
    );
    run_waiting(
        &device,
        &mut images,
        vec![
            copy_on(&device, QueueRole::Main, from, to),
            copy_on(&device, QueueRole::Compute, from, to),
        ],
        &[
            (QueueRole::Main, QueueRole::Compute),
            (QueueRole::Compute, QueueRole::Main),
        ],
    );
    assert_eq!(refused_images(&device), 1, "refused at its plan");
    let held = take_every_image_case(&device);
    image(
        &device,
        &mut images,
        vec![copy_on(&device, QueueRole::Main, from, to)],
    );
    assert_eq!(refused_images(&device), 2, "refused at its encoding");
    let mut list = BatchList::with_capacity(held.len());
    for batch in held {
        assert!(list.push(batch).is_ok());
    }
    assert_eq!(reference(&device).discard(&mut list), Ok(()));
    let marked = marks_during(&device, QueueRole::Main, || {
        image(
            &device,
            &mut images,
            vec![copy_on(&device, QueueRole::Main, from, to)],
        );
    });
    assert_eq!(marked, (1, PassKinds::COPY));
}

/// `a_deposited_background_lifts_its_cut_owed_at_once`: a background batch that owes a cut
/// towards the copies, deposited behind a held token, then an image planned before its drain: its
/// first tape is marked towards the copies. Fault seen failing: the lift at the drain, the plan
/// reads nothing, no mark.
#[test]
fn a_deposited_background_lifts_its_cut_owed_at_once() {
    let device = Arc::new(device(&DeviceOptions::default()));
    let mut images = images(&device, 1, true);
    let main = native(&device, QueueRole::Main);
    let (from, to) = (buffer(&device, 1), buffer(&device, 1));
    reference(&device).hold_token(main, true);
    let tape = owing_tape(&device, QueueRole::Main, from, StageMask::COPY);
    assert!(matches!(
        device.submit_background(QueueRole::Main, &[&tape], &[], None),
        Ok(BackgroundSubmit::Queued(_))
    ));
    let marked = marks_during(&device, QueueRole::Main, || {
        image(
            &device,
            &mut images,
            vec![copy_on(&device, QueueRole::Main, from, to)],
        );
    });
    assert_eq!(marked, (1, PassKinds::COPY));
    give_back(&device, main);
    assert_eq!(
        words(&device, to),
        [7],
        "the image ran behind the background batch"
    );
}

/// The marks the image of one copy receives on `Main` after an image whose tape of `Main` fills,
/// then cuts towards `after`.
fn marks_after_a_cut_to(after: StageMask) -> (u64, PassKinds) {
    let device = Arc::new(device(&DeviceOptions::default()));
    let mut images = images(&device, 1, true);
    let (from, to) = (buffer(&device, 1), buffer(&device, 1));
    image(
        &device,
        &mut images,
        vec![owing(&device, QueueRole::Main, from, after)],
    );
    marks_during(&device, QueueRole::Main, || {
        image(
            &device,
            &mut images,
            vec![copy_on(&device, QueueRole::Main, from, to)],
        );
    })
}

/// `a_cut_owed_names_only_its_sorts`: a cut owed towards the render passes alone: the mark the
/// reference receives holds the render passes alone. Fault seen failing: the mark of a cut owed
/// written from every sort to every sort, every sort received.
#[test]
fn a_cut_owed_names_only_its_sorts() {
    assert_eq!(
        marks_after_a_cut_to(StageMask::FRAGMENT),
        (1, PassKinds::RENDER)
    );
}

/// `a_cut_owed_to_indirect_reads_is_carried`: a cut towards the reading of indirect arguments at
/// the end of an image: the next image is marked towards the render and the compute passes.
/// Fault seen failing: `INDIRECT` without a sort, no mark.
#[test]
fn a_cut_owed_to_indirect_reads_is_carried() {
    assert_eq!(
        marks_after_a_cut_to(StageMask::INDIRECT),
        (1, PassKinds::RENDER.with(PassKinds::COMPUTE))
    );
}

/// `a_read_back_serves_copies_not_its_tape`: a cut towards the copies, then a render pass that
/// clears nothing and only reads back: the cut owed is served, the image after has no mark; a cut
/// towards the render passes, then the same pass: the cut owed stays, the image after is marked
/// towards the render passes. Fault seen failing: what a command serves read on the kind of its
/// pass, the reading serves the render passes, the cut towards the copies stays owed.
#[test]
fn a_read_back_serves_copies_not_its_tape() {
    for (after, owed) in [
        (StageMask::COPY, (0, PassKinds::NONE)),
        (StageMask::FRAGMENT, (1, PassKinds::RENDER)),
    ] {
        let device = Arc::new(device(&DeviceOptions::default()));
        let mut images = images(&device, 1, true);
        let (from, to) = (buffer(&device, 1), buffer(&device, 1));
        let texture = target(&device);
        let ring = device
            .create_readback_ring(1, 4)
            .unwrap_or_else(|error| panic!("a ring: {error}"));
        image(
            &device,
            &mut images,
            vec![owing(&device, QueueRole::Main, from, after)],
        );
        let reads = render_on(
            &device,
            QueueRole::Main,
            texture,
            LoadAction::Load,
            |pass| {
                assert!(
                    pass.read_back(&ring, ReadSource::Buffer(word_of(from)))
                        .is_ok()
                );
            },
        );
        image(&device, &mut images, vec![reads]);
        let marked = marks_during(&device, QueueRole::Main, || {
            image(
                &device,
                &mut images,
                vec![copy_on(&device, QueueRole::Main, from, to)],
            );
        });
        assert_eq!(marked, owed, "after a cut towards {after:?}");
    }
}

/// `a_timing_serves_nothing`: a cut towards the copies, then a range of timing, at the end of an
/// image: the next image is marked towards the copies. Fault seen failing: a measure of time
/// counted as a command of every sort, the cut owed served, no mark.
#[test]
fn a_timing_serves_nothing() {
    let device = Arc::new(device(&DeviceOptions::default()));
    let mut images = images(&device, 1, true);
    let (from, to) = (buffer(&device, 1), buffer(&device, 1));
    let label = TimingLabel(
        t3dd_collections::intern("gpu.test.timing").unwrap_or_else(|error| panic!("{error:?}")),
    );
    let timed = tape_on(&device, QueueRole::Main, 7, |pass| {
        pass.fill_buffer(word_of(from), 7);
        pass.cuts(&[cut_to(StageMask::COPY)]);
        pass.begin_timing(label);
        pass.end_timing();
    });
    assert_eq!(timed.kinds().1, PassKinds::COPY);
    image(&device, &mut images, vec![ImageTape::Recorded(timed)]);
    let marked = marks_during(&device, QueueRole::Main, || {
        image(
            &device,
            &mut images,
            vec![copy_on(&device, QueueRole::Main, from, to)],
        );
    });
    assert_eq!(marked, (1, PassKinds::COPY));
}

/// The meeting of `a_lift_seen_by_the_plan_places_its_batch_first`.
static LIFT_MEETING: Meeting = Meeting::new();

/// Stops a background batch before its lift.
fn stop_before_lift(_device: &GpuDevice, _queue: NativeQueue, stop: OwedStop) {
    if stop == OwedStop::BeforeLift {
        LIFT_MEETING.stop();
    }
}

/// `a_lift_seen_by_the_plan_places_its_batch_first`: N − 1 owes nothing; a background batch that
/// owes a cut towards the copies, stopped between the rise of its count and its lift; N, which
/// copies, is planned and sent at the stop, then the background batch goes on; N + 1, which
/// copies, is marked towards the copies. Fault seen failing: the lift before the rise of the
/// count, the batch stopped between the two; N takes its place before it and erases its cut
/// owed, N + 1 has no mark.
#[test]
fn a_lift_seen_by_the_plan_places_its_batch_first() {
    let device = Arc::new(device(&DeviceOptions::default()));
    let mut images = images(&device, 1, true);
    let (from, to) = (buffer(&device, 1), buffer(&device, 1));
    let tape = owing_tape(&device, QueueRole::Main, from, StageMask::COPY);
    LIFT_MEETING.open();
    set_owed_stop(&device, Some(stop_before_lift));
    std::thread::scope(|scope| {
        let background =
            scope.spawn(|| device.submit_background(QueueRole::Main, &[&tape], &[], None));
        LIFT_MEETING.stopped();
        image(
            &device,
            &mut images,
            vec![copy_on(&device, QueueRole::Main, from, to)],
        );
        LIFT_MEETING.let_go();
        assert!(matches!(background.join(), Ok(Ok(_))));
    });
    set_owed_stop(&device, None);
    let marked = marks_during(&device, QueueRole::Main, || {
        image(
            &device,
            &mut images,
            vec![copy_on(&device, QueueRole::Main, from, to)],
        );
    });
    assert_eq!(marked, (1, PassKinds::COPY));
}

/// `a_publication_on_a_second_queue_still_erases`: every queue native; an image that serves, on
/// two native queues, the cut owed to each; the image after is marked on neither. Fault seen
/// failing: the comparison of the whole word, a mark too many received on the second queue.
#[test]
fn a_publication_on_a_second_queue_still_erases() {
    let device = Arc::new(device(&every_queue_native()));
    let mut images = images(&device, 1, true);
    let roles = [QueueRole::Main, QueueRole::Copy];
    assert_ne!(native(&device, roles[0]), native(&device, roles[1]));
    let buffers: Vec<(BufferId, BufferId)> = roles
        .iter()
        .map(|_| (buffer(&device, 1), buffer(&device, 1)))
        .collect();
    let each = |make: &dyn Fn(QueueRole, BufferId, BufferId) -> ImageTape| -> Vec<ImageTape> {
        roles
            .iter()
            .zip(&buffers)
            .map(|(role, (from, to))| make(*role, *from, *to))
            .collect()
    };
    image(
        &device,
        &mut images,
        each(&|role, from, _| owing(&device, role, from, StageMask::COPY)),
    );
    image(
        &device,
        &mut images,
        each(&|role, from, to| copy_on(&device, role, from, to)),
    );
    let (main_before, _) = received(&device, roles[0]);
    let (copy_before, _) = received(&device, roles[1]);
    image(
        &device,
        &mut images,
        each(&|role, from, to| copy_on(&device, role, from, to)),
    );
    assert_eq!(
        received(&device, roles[0]).0,
        main_before,
        "no mark on Main"
    );
    assert_eq!(
        received(&device, roles[1]).0,
        copy_before,
        "no mark on Copy"
    );
}

/// `an_empty_command_serves_nothing`: a cut towards the copies at the end of an image; at the
/// next, a first block of a copy of texels without texel, a fill and a reading of no byte, then
/// a second block that copies: the second is marked towards the copies. The same with a cut
/// towards the render passes, a first block that opens a render pass and clears nothing, a second
/// that clears: the second is marked towards the render passes. Fault seen failing: what a
/// command serves read on its code alone, the first block serves, the second has no mark.
#[test]
fn an_empty_command_serves_nothing() {
    let (device, mut images) = one_tape_a_block(2);
    let (from, to) = (buffer(&device, 1), buffer(&device, 1));
    let (texture, other) = (target(&device), target(&device));
    let ring = device
        .create_readback_ring(1, 4)
        .unwrap_or_else(|error| panic!("a ring: {error}"));
    let empty = tape_on(&device, QueueRole::Main, 3, |pass| {
        pass.copy_texture(&TextureCopy::TextureToTexture {
            from: TextureRegion::corner(texture),
            to: TextureRegion::corner(other),
            extent: [0, 0],
        });
        pass.fill_buffer(
            BufferRange {
                bytes: 0,
                ..word_of(to)
            },
            1,
        );
        assert!(
            pass.read_back(
                &ring,
                ReadSource::Buffer(BufferRange {
                    bytes: 0,
                    ..word_of(from)
                })
            )
            .is_ok()
        );
    });
    assert_eq!(empty.kinds().0, PassKinds::NONE, "the copies touch nothing");
    image(
        &device,
        &mut images,
        vec![owing(&device, QueueRole::Main, from, StageMask::COPY)],
    );
    run_waiting(
        &device,
        &mut images,
        vec![
            ImageTape::Recorded(empty),
            copy_on(&device, QueueRole::Main, from, to),
        ],
        &[],
    );
    assert_eq!(blocks_of(&device), [(0, 0), (1, 1)]);
    assert_eq!(
        marks_of(&device),
        [vec![(0, PassKinds::COPY)], vec![(1, PassKinds::COPY)]]
    );
    image(
        &device,
        &mut images,
        vec![owing(&device, QueueRole::Main, from, StageMask::FRAGMENT)],
    );
    run_waiting(
        &device,
        &mut images,
        vec![
            render_on(&device, QueueRole::Main, texture, LoadAction::Load, |_| {}),
            render_on(&device, QueueRole::Main, texture, CLEARED, |_| {}),
        ],
        &[],
    );
    assert_eq!(blocks_of(&device), [(0, 0), (1, 1)]);
    assert_eq!(
        marks_of(&device),
        [vec![(0, PassKinds::RENDER)], vec![(1, PassKinds::RENDER)]]
    );
}

/// `a_background_batch_pays_the_cut_owed`: an image that owes a cut towards the copies, then a
/// background batch on the same native queue: its mark of rank 0 received, towards the copies;
/// and a background batch that owes a cut towards the copies, then an image: its first tape
/// marked. Faults seen failing: the background batch that ignores the cut owed; the background
/// batch that does not lift the cut it owes.
#[test]
fn a_background_batch_pays_the_cut_owed() {
    let device = Arc::new(device(&DeviceOptions::default()));
    let mut images = images(&device, 1, true);
    let (from, to) = (buffer(&device, 1), buffer(&device, 1));
    image(
        &device,
        &mut images,
        vec![owing(&device, QueueRole::Main, from, StageMask::COPY)],
    );
    let ImageTape::Recorded(copy) = copy_on(&device, QueueRole::Main, from, to) else {
        panic!("a recorded tape");
    };
    let marked = marks_during(&device, QueueRole::Main, || {
        assert!(
            device
                .submit_background(QueueRole::Main, &[&copy], &[], None)
                .is_ok()
        );
    });
    assert_eq!(marked, (1, PassKinds::COPY), "the background batch pays");
    // A background batch erases nothing: an image that copies pays the cut owed again, and
    // leaves none.
    image(
        &device,
        &mut images,
        vec![copy_on(&device, QueueRole::Main, from, to)],
    );
    assert_eq!(
        device
            .image
            .owed_in_the_word(native(&device, QueueRole::Main)),
        PassKinds::NONE
    );
    let tape = owing_tape(&device, QueueRole::Main, from, StageMask::COPY);
    assert!(
        device
            .submit_background(QueueRole::Main, &[&tape], &[], None)
            .is_ok()
    );
    let marked = marks_during(&device, QueueRole::Main, || {
        image(
            &device,
            &mut images,
            vec![copy_on(&device, QueueRole::Main, from, to)],
        );
    });
    assert_eq!(marked, (1, PassKinds::COPY), "the image after it pays");
}

/// A kept tape of the main queue that copies the word of `from` into `to`, then cuts towards the
/// copies, its form made.
fn kept_owing(device: &GpuDevice, from: BufferId, to: BufferId) -> ImageTape {
    let copy = copy_pass(device, |pass| {
        pass.copy_buffer(&BufferCopy {
            from: word_of(from),
            to,
            to_offset: 0,
        });
        pass.cuts(&[cut_to(StageMask::COPY)]);
    });
    let kept = copy.keep().unwrap_or_else(|error| panic!("kept: {error}"));
    assert!(kept.ask_form(device));
    device.serve_kept_forms();
    assert!(kept.form_guard().is_some(), "its form made");
    ImageTape::Kept(kept)
}

/// `a_kept_form_owing_a_cut_marks_the_next`: a kept form whose tape owes a cut towards the
/// copies, resubmitted between two tapes of its queue: the tape after it begins the run that
/// follows with the cut owed; and a kept tape after a tape that owes a cut is not resubmitted,
/// counted in `encode.kept_reencoded`. Faults seen failing: the form that folds nothing, the tape
/// after it has no mark; the form chosen in spite of the cut owed, nothing counted.
#[test]
fn a_kept_form_owing_a_cut_marks_the_next() {
    let device = Arc::new(device(&DeviceOptions::default()));
    let mut images = images(&device, 2, true);
    let (x, y, z) = (buffer(&device, 1), buffer(&device, 1), buffer(&device, 1));
    let kept = kept_owing(&device, x, y);
    assert_eq!(device.claim_image_cases(0), Ok(()));
    lend_all(
        &device,
        vec![
            ImageTape::Recorded(fill_word(&device, x, 1)),
            kept,
            copy_on(&device, QueueRole::Main, y, z),
        ],
    );
    images.run();
    assert_eq!(device.image.kept_reencoded(), 0, "resubmitted");
    let marked: Vec<(u32, PassKinds)> = marks_of(&device).into_iter().flatten().collect();
    assert!(
        marked.contains(&(2, PassKinds::COPY)),
        "the tape after the form begins with the cut owed: {marked:?}"
    );
    assert_eq!(words(&device, z), [1]);
    let kept = ImageTape::Kept(kept_back(&device));
    image(
        &device,
        &mut images,
        vec![owing(&device, QueueRole::Main, x, StageMask::COPY), kept],
    );
    assert_eq!(
        device.image.kept_reencoded(),
        1,
        "the kept tape after a cut owed is encoded"
    );
}

/// `carrying_the_cut_owed_allocates_nothing`: the plan of an image of four logical queues folded
/// on one native queue, each owing a cut, under the counter of allocations. Fault seen failing:
/// an array of the cuts owed made per image.
#[test]
fn carrying_the_cut_owed_allocates_nothing() {
    let device = Arc::new(device(&every_queue_folded()));
    let mut images = images(&device, 1, true);
    let buffers: Vec<BufferId> = (0..4).map(|_| buffer(&device, 1)).collect();
    let owing_each = || -> Vec<ImageTape> {
        QueueRole::ALL
            .into_iter()
            .zip(&buffers)
            .map(|(role, buffer)| owing(&device, role, *buffer, StageMask::COPY))
            .collect()
    };
    image(&device, &mut images, owing_each());
    assert_eq!(device.claim_image_cases(0), Ok(()));
    lend_all(&device, owing_each());
    let counted = allocation_counter::measure(|| {
        assert!(device.image.plan(&device, 2) > 0);
    });
    assert_eq!(counted.count_total, 0, "the plan allocates nothing");
    assert!(!device.image.is_refused());
    let marked: Vec<(u32, PassKinds)> = marks_of(&device).into_iter().flatten().collect();
    assert!(marked.contains(&(0, PassKinds::COPY)), "{marked:?}");
    assert!(device.take_back_image_tapes().is_some());
}
