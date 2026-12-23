//! The hook of the inputs at the start of node 1 (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/003-graphe-d-un-pas.md`
//! A13.111, A13.112): the actions sampled play in the step whose boundary samples them, before
//! any other work of it; without a sampler, nothing is sampled nor marked.

use std::sync::{Arc, Mutex};

use t3dd_base::{FrameIndex, NanoDuration, Nanos, TickIndex};
use t3dd_command::{CommandId, InputPress, PlayActionSink, PlayArgs, SourceId};
use t3dd_frame::input::{BoundaryAt, BoundarySampler, SampleReport};
use t3dd_frame::pacing::{PacingMarker, PacingMarkers};

use super::boundary::{played_world, tally_of};
use super::global::served_tally_rig;
use super::tally::PRESS_DIGIT;
use super::tally::calls::PressDigitCommand;
use crate::l2_common::{STEP_120, within};

/// The steps each test plays: as many digits as a tally holds with room to spare.
const STEPS: u64 = 8;

/// A press, as a sampler hands it.
struct Press(CommandId, InputPress);

impl PlayArgs for Press {
    fn command(&self) -> CommandId {
        self.0
    }

    fn as_any(&self) -> &dyn core::any::Any {
        &self.1
    }
}

/// A sampler that presses once a step and notes where it was called.
struct Pressing {
    command: CommandId,
    seen: Arc<Mutex<Vec<BoundaryAt>>>,
}

impl BoundarySampler for Pressing {
    fn sample(&mut self, at: BoundaryAt, sink: &mut dyn PlayActionSink) -> SampleReport {
        if let Ok(mut seen) = self.seen.lock() {
            seen.push(at);
        }
        let press = Press(self.command, InputPress { down: true });
        match sink.push(self.command, SourceId::live(1), &press) {
            Ok(()) => SampleReport {
                written: 1,
                refused: 0,
            },
            Err(_) => SampleReport {
                written: 0,
                refused: 1,
            },
        }
    }
}

/// The markers set, in their order.
struct Marks(Arc<Mutex<Vec<PacingMarker>>>);

impl PacingMarkers for Marks {
    fn mark(&self, marker: PacingMarker, _: FrameIndex) {
        if let Ok(mut marks) = self.0.lock() {
            marks.push(marker);
        }
    }
}

/// What a run of `STEPS` steps gave: the tally after each, the boundaries sampled, the markers.
struct Run {
    tallies: Vec<u64>,
    seen: Vec<BoundaryAt>,
    marks: Vec<PacingMarker>,
    last: Option<SampleReport>,
}

/// Plays `STEPS` steps of the main track, one a settling, its inputs sampled when `sampled`.
fn run(sampled: bool) -> Run {
    let (mut rig, registry, main) = served_tally_rig(played_world(), None);
    let seen = Arc::new(Mutex::new(Vec::new()));
    let marks = Arc::new(Mutex::new(Vec::new()));
    rig.conductor
        .set_pacing_markers(Some(Box::new(Marks(Arc::clone(&marks)))));
    if sampled {
        let Some(command) = registry.find(PressDigitCommand::NAME) else {
            panic!("the command of a press");
        };
        let sampler = Pressing {
            command,
            seen: Arc::clone(&seen),
        };
        let before = rig
            .home_lot(main)
            .boundary
            .set_sampler(Some(Box::new(sampler)));
        assert!(before.is_none());
    }
    let start = rig.conductor.time();
    let tallies = (0..STEPS)
        .map(|step| {
            rig.settle(start.saturating_add(NanoDuration(step * STEP_120)));
            tally_of(&mut rig, main)
        })
        .collect();
    let last = rig.home_lot(main).boundary.last_sample();
    let copied = |list: &Mutex<Vec<_>>| list.lock().map(|it| it.clone()).unwrap_or_default();
    let marks = marks.lock().map(|it| it.clone()).unwrap_or_default();
    Run {
        tallies,
        seen: copied(&seen),
        marks,
        last,
    }
}

/// The count of `marker` in `marks`.
fn count(marks: &[PacingMarker], marker: PacingMarker) -> usize {
    marks.iter().filter(|seen| **seen == marker).count()
}

#[test]
fn boundary_hook_runs_before_step_a_prime() {
    within(|| {
        let run = run(true);
        // Each step plays the press its own boundary sampled: a digit more after each.
        let mut digits = 0;
        let expected: Vec<u64> = (0..STEPS)
            .map(|_| {
                digits = digits * 10 + u64::from(PRESS_DIGIT);
                digits
            })
            .collect();
        assert_eq!(run.tallies, expected);
        // Once a step, at the step it opens, the instants never going back.
        let ticks: Vec<TickIndex> = run.seen.iter().map(|at| at.tick).collect();
        assert_eq!(ticks, (0..STEPS).map(TickIndex).collect::<Vec<_>>());
        assert!(run.seen.windows(2).all(|pair| pair[0].now <= pair[1].now));
        assert!(run.seen.iter().all(|at| at.now > Nanos(0)));
        let once = SampleReport {
            written: 1,
            refused: 0,
        };
        assert_eq!(run.last, Some(once));
        // Marked once a lot of steps, as its start is.
        let marked = count(&run.marks, PacingMarker::InputSample);
        assert!(marked > 0);
        assert_eq!(marked, count(&run.marks, PacingMarker::SimStart));
    });
}

#[test]
fn boundary_hook_absent_costs_one_test() {
    within(|| {
        let run = run(false);
        assert!(run.tallies.iter().all(|tally| *tally == 0));
        assert!(run.seen.is_empty() && run.last.is_none());
        assert!(count(&run.marks, PacingMarker::SimStart) > 0);
        assert_eq!(count(&run.marks, PacingMarker::InputSample), 0);
    });
}
