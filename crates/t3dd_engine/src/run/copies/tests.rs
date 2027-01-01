//! The tests of the measure of the saturation of the copies.

use t3dd_base::test_support::{TEST_WAIT_LIMIT, TestFolder, until_within};

use super::super::tests::{engine_of, launch_in, run_a_little};
use super::*;
use crate::service_only::test_host::ONE_AT_A_TIME;
use crate::test_support::COPY_SATURATION_GIVEN;

/// Fixed (test): the workers of the frame of the hosts of these tests.
const WORKERS: u32 = 2;

/// Fixed (test): a round short enough for a test, long enough for two threads to run together,
/// and rounds enough to lose some on a busy machine.
const PROBE: &str = "format = \"t3dd.settings.v1\"\n[values]\n\"frame.publish.probe.bytes\" = 16777216\n\"frame.publish.probe.rounds\" = 40\n";

fn probe(rounds: u32) -> FramePublishProbeSettings {
    FramePublishProbeSettings {
        rounds,
        ..FramePublishProbeSettings::default()
    }
}

fn series(rounds: u32, workers: u32) -> Series {
    let block = || {
        let bytes = || Box::from([0; 1]);
        Mutex::new(Block {
            from: bytes(),
            to: bytes(),
        })
    };
    Series::new(
        probe(rounds),
        workers,
        (0..BLOCKS).map(|_| block()).collect(),
    )
}

/// Fixed (test): the blocks of a round of a series that copies nothing.
const BLOCKS: usize = 4;

/// `blocks` copied at `speed`, in blocks per millisecond.
fn slice(blocks: usize, speed: u64) -> Option<Slice> {
    Some(Slice {
        blocks,
        time_ns: blocks as u64 * 1_000_000 / speed,
        furthest: blocks,
    })
}

/// The throughput of a round made at `speed`, in blocks per millisecond.
fn rate(speed: u64) -> u64 {
    speed * 1_000 * GRAIN_BYTES as u64
}

/// The series keeps the best round of each number of threads and stops at the first that gains
/// nothing. Faults seen failing: the last round kept in place of the best; the series run to its
/// last thread.
#[test]
fn a_series_stops_at_the_first_thread_that_gains_nothing() {
    let mut series = series(2, 8);
    for (round, verdict) in [
        (100, Verdict::Goes),
        (80, Verdict::Goes),
        (160, Verdict::Goes),
        (200, Verdict::Goes),
        (200, Verdict::Goes),
        (20, Verdict::Over(Some(2))),
    ] {
        assert_eq!(series.take(slice(BLOCKS, round)), verdict, "{round}");
    }
    assert_eq!(series.throughputs, [rate(100), rate(200), rate(200)]);
}

/// A round longer than the time between two steps is the sum of its slices, each going on where
/// the one before stopped; a slice lost takes nothing from it. Fault seen failing: a round begun
/// again at each slice.
#[test]
fn a_round_goes_on_over_its_slices() {
    let mut series = series(1, 3);
    assert_eq!(series.take(slice(1, 100)), Verdict::Goes);
    assert_eq!(series.take(None), Verdict::Goes);
    assert_eq!(series.take(slice(2, 100)), Verdict::Goes);
    assert_eq!((series.counted, series.under_way.furthest), (0, 3));
    assert_eq!(series.take(slice(1, 100)), Verdict::Goes);
    assert_eq!(series.throughputs, [rate(100)], "one round of one thread");
    assert_eq!(series.under_way, Slice::default());
}

/// Each thread gaining, the answer is every worker of the frame; a machine that loses every slice
/// is not measured. Faults seen failing: no bound to the
/// slices lost; the workers alone bound the threads.
#[test]
fn a_series_ends_at_the_workers_or_gives_up() {
    let mut gains = series(1, 3);
    assert_eq!(gains.take(slice(BLOCKS, 100)), Verdict::Goes);
    assert_eq!(gains.take(None), Verdict::Goes);
    assert_eq!(gains.take(slice(BLOCKS, 200)), Verdict::Goes);
    assert_eq!(gains.take(slice(BLOCKS, 400)), Verdict::Over(Some(3)));
    // More workers than blocks: a part without a block would lose every slice.
    let mut few = series(1, 8);
    for speed in [100, 200, 400] {
        assert_eq!(few.take(slice(BLOCKS, speed)), Verdict::Goes, "{speed}");
    }
    assert_eq!(few.take(slice(BLOCKS, 800)), Verdict::Over(Some(4)));
    let mut busy = series(2, 3);
    for lost in 0..6 {
        assert_eq!(busy.take(None), Verdict::Goes, "{lost}");
    }
    assert_eq!(busy.take(None), Verdict::Over(None));
}

/// A slice counts only when its parts ran together, over the time from the first start to the last
/// end.
#[test]
fn a_slice_is_timed_over_parts_that_ran_together() {
    let mut together = Spans::default();
    together.add(Nanos(100), Nanos(500), 3);
    together.add(Nanos(200), Nanos(1_100), 5);
    let made = Slice {
        blocks: 8,
        time_ns: 1_000,
        furthest: 5,
    };
    assert_eq!(together.slice(), Some(made));
    let mut apart = Spans::default();
    apart.add(Nanos(100), Nanos(200), 1);
    apart.add(Nanos(200), Nanos(300), 1);
    assert_eq!(apart.slice(), None);
}

/// The parts of a round take every block once.
#[test]
fn the_parts_of_a_round_take_every_block_once() {
    for parts in 1..=7 {
        let taken: Vec<usize> = (0..parts)
            .flat_map(|part| Flight::blocks_of(16, part, parts))
            .collect();
        assert!(taken.iter().copied().eq(0..16), "{parts}: {taken:?}");
    }
}

/// The file of a machine is read only whole and for the same machine, workers and values; any
/// other is measured again, without an error. Fault seen failing: the words not compared.
#[test]
fn a_file_absent_damaged_or_of_another_machine_is_not_read() {
    let folder = TestFolder::new("t3dd-copies-file");
    let file = folder.path().join("made").join("copy-saturation-0");
    let said = words("this machine", 8, &probe(5));
    assert_eq!(read(&file, &said, 8), None, "absent");
    write(&file, &said, 5).unwrap_or_else(|error| panic!("the file is written: {error}"));
    assert_eq!(read(&file, &said, 8), Some(5));
    for other in [
        words("another machine", 8, &probe(5)),
        words("this machine", 6, &probe(5)),
        words("this machine", 8, &probe(6)),
    ] {
        assert_eq!(read(&file, &other, 8), None, "{other}");
    }
    let whole = std::fs::read(&file).unwrap_or_default();
    let head = said.as_bytes();
    for damaged in [
        &[][..],
        &whole[..whole.len() - 1],
        &[head, b"0\n"].concat(),
        &[head, b"9\n"].concat(),
        &[head, b"five\n"].concat(),
        &[0xff, 0xfe, 0x00],
    ] {
        std::fs::write(&file, damaged).unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(read(&file, &said, 8), None, "{damaged:?}");
    }
}

/// A host of these tests: no fact given, two workers of the frame.
fn host(folder: &Path) -> super::super::LocalEngine {
    let mut launch = launch_in(folder, Some(PROBE));
    launch
        .arguments
        .retain(|argument| argument != COPY_SATURATION_GIVEN);
    launch.arguments.extend([
        format!("--set=task.frame_workers={WORKERS}"),
        "--set=frame.idle.sleep=false".to_owned(),
    ]);
    engine_of(&launch)
}

fn parts(engine: &super::super::LocalEngine) -> (Arc<CopyMeasure>, Arc<Scheduler>) {
    engine
        .running
        .as_ref()
        .and_then(|running| {
            let copies = running.services.copies.clone()?;
            Some((copies, Arc::clone(&running.scheduler)))
        })
        .unwrap_or_else(|| panic!("the host measures its copies"))
}

/// Posts the next piece of the measure and waits for its end.
fn piece(copies: &Arc<CopyMeasure>, scheduler: &Scheduler) {
    copies.post_due(scheduler);
    let ended = until_within(TEST_WAIT_LIMIT, std::time::Duration::ZERO, &mut || {
        !copies.in_flight.load(Ordering::SeqCst)
    });
    assert!(ended, "a piece of the measure ends");
}

/// The fact told, the measure run piece after piece.
fn told(copies: &Arc<CopyMeasure>, scheduler: &Scheduler) -> FactValue {
    let answered = until_within(TEST_WAIT_LIMIT, std::time::Duration::ZERO, &mut || {
        piece(copies, scheduler);
        copies.fact_waiting()
    });
    assert!(answered, "the measure answers");
    let mut facts = FactSet::new();
    copies.take_fact(&mut facts);
    facts.get(COPY_SATURATION_FACT).clone()
}

fn threads_of(fact: &FactValue) -> u64 {
    match fact {
        FactValue::Unsigned(threads) if (1..=u64::from(WORKERS)).contains(threads) => *threads,
        other => panic!("{other:?}"),
    }
}

/// A slice whose parts find a run of the frame open copies nothing and is lost; the same slice
/// makes a round between two runs. Fault seen failing: the parts never look at the frame.
#[test]
fn a_round_gives_way_to_an_image() {
    let _alone = ONE_AT_A_TIME.locked();
    let folder = TestFolder::new("t3dd-copies-way");
    let engine = host(folder.path());
    let (copies, scheduler) = parts(&engine);
    piece(&copies, &scheduler);
    let rounds = || match &copies.stage.locked().step {
        Step::Round(series) => (series.counted, series.lost),
        _ => panic!("the series is open"),
    };
    assert_eq!(rounds(), (0, 0));
    scheduler.open_frame_run();
    piece(&copies, &scheduler);
    scheduler.close_frame_run();
    assert_eq!(rounds(), (0, 1), "cut by the run");
    piece(&copies, &scheduler);
    assert_eq!(rounds(), (1, 0), "one thread alone always counts");
    drop((copies, scheduler));
    let _report = engine.stop();
}

/// The first host measures and keeps its answer; the next reads it, on the same machine only: a
/// file damaged, or a topology that changed, is measured again, the fact absent meanwhile. Faults
/// seen failing: the file not read; the fact kept after the change of the topology.
#[test]
fn the_answer_is_kept_per_machine() {
    let _alone = ONE_AT_A_TIME.locked();
    let folder = TestFolder::new("t3dd-copies-kept");
    let before = MEASURES.load(Ordering::SeqCst);
    let made = || MEASURES.load(Ordering::SeqCst) - before;
    let first = host(folder.path());
    let (copies, scheduler) = parts(&first);
    let answer = told(&copies, &scheduler);
    let threads = threads_of(&answer);
    assert_eq!(copies.shown.load(Ordering::Relaxed), threads, "engine.info");
    // Told before it is kept: the end of the task that writes the file.
    piece(&copies, &scheduler);
    assert_eq!(made(), 1);
    let file = copies
        .file(&copies.machine(&copies.topology()))
        .unwrap_or_else(|| panic!("the test gives a folder of cache"));
    assert!(
        file.starts_with(folder.path()) && file.is_file(),
        "{file:?}"
    );
    drop((copies, scheduler));
    let _report = first.stop();

    let second = host(folder.path());
    let (copies, scheduler) = parts(&second);
    assert_eq!(told(&copies, &scheduler), answer, "read");
    assert_eq!(made(), 1, "the file read, nothing measured");
    // Another machine: absent at once, then measured, each machine with its file.
    copies.topology_changed(&t3dd_topology::test_support::one_level_machine(3));
    let mut facts = FactSet::new();
    copies.take_fact(&mut facts);
    assert_eq!(facts.get(COPY_SATURATION_FACT), &FactValue::Absent);
    assert!(facts.iter().next().is_some(), "said absent");
    assert_eq!(copies.shown.load(Ordering::Relaxed), 0);
    let _threads = threads_of(&told(&copies, &scheduler));
    piece(&copies, &scheduler);
    assert_eq!(made(), 2, "another machine is measured");
    assert!(file.is_file(), "the file of the first machine stays");
    drop((copies, scheduler));
    let _report = second.stop();

    std::fs::write(&file, "damaged").unwrap_or_else(|error| panic!("{error}"));
    let third = host(folder.path());
    let (copies, scheduler) = parts(&third);
    let _threads = threads_of(&told(&copies, &scheduler));
    assert_eq!(made(), 3, "a damaged file is measured again");
    drop((copies, scheduler));
    let _report = third.stop();
}

/// The loop of a host runs the measure by itself, off its steps, and gives the fact to the
/// registry. Fault seen failing: the fact never handed to node S3.
#[test]
fn the_loop_of_a_host_measures_and_gives_the_fact() {
    let _alone = ONE_AT_A_TIME.locked();
    let folder = TestFolder::new("t3dd-copies-loop");
    let mut engine = host(folder.path());
    let (copies, scheduler) = parts(&engine);
    let taken = until_within(TEST_WAIT_LIMIT, std::time::Duration::ZERO, &mut || {
        run_a_little(&mut engine);
        copies.shown.load(Ordering::Relaxed) > 0 && !copies.fact_waiting()
    });
    assert!(taken, "the fact is measured and taken by the registry");
    drop((copies, scheduler));
    let _report = engine.stop();
}

/// A launch that gives the fact is not measured.
#[test]
fn a_fact_given_wins_over_the_measure() {
    let _alone = ONE_AT_A_TIME.locked();
    let folder = TestFolder::new("t3dd-copies-given");
    let engine = engine_of(&launch_in(folder.path(), None));
    assert!(
        engine
            .running
            .as_ref()
            .is_some_and(|running| running.services.copies.is_none())
    );
    let _report = engine.stop();
}
