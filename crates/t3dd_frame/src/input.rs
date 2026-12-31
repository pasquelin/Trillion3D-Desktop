//! What the frame loop and the module of the inputs say to each other: where a boundary is
//! sampled and what its sampling did, and the values of the inputs that came since a boundary,
//! which the late presentation of an image receives.
//!
//! `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/003-graphe-d-un-pas.md` A13.111.
//!
//! The loop names no type of the module of the inputs, which fills these. Each type is plain
//! data, copied or lent: nothing here allocates, locks or waits.

use t3dd_base::{Nanos, PlayerId, TickIndex, TrackId};
use t3dd_command::{ActionSources, CommandId, PlayActionSink};

/// The boundary the inputs are sampled at.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct BoundaryAt {
    /// The track of the inputs, the only one sampled.
    pub track: TrackId,
    /// The step this boundary opens: the actions sampled are dated at it.
    pub tick: TickIndex,
    /// The instant of the sampling: what came until then belongs to this step.
    pub now: Nanos,
}

/// What the sampling of a boundary did with the actions of its step.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct SampleReport {
    /// The actions written for the step.
    pub written: u32,
    /// The actions refused, which the step does not play.
    pub refused: u32,
}

/// What samples the inputs at the boundary of each step of the track of the inputs: the module
/// of the inputs places it there (`TrackBoundary::set_sampler`); without it, a step pays one
/// test of an empty option.
///
/// Node 1 calls it first of all, on a worker, before the game actions of the step are played:
/// it writes them in `sink`, and the boundary orders, admits and plays them with the others. It
/// is not called in a lot without a step, nor for a step played again from its journal. It never
/// allocates and never waits.
pub trait BoundarySampler: Send {
    /// Samples the inputs that came until `at.now` into the actions of the step `at.tick`.
    fn sample(&mut self, at: BoundaryAt, sink: &mut dyn PlayActionSink) -> SampleReport;
}

/// The sampler of a track and what it keeps from a step to the next.
pub(crate) struct Sampling {
    pub(crate) sampler: Box<dyn BoundarySampler>,
    /// The sources of the actions, each with its player: they outlive the table of the
    /// commands of the track, which may open again.
    pub(crate) sources: ActionSources,
    /// What the last sampling did.
    pub(crate) last: SampleReport,
}

/// Fixed (structure): the axes a late value holds, as many as an input has at most.
pub const LATE_INPUT_AXES: usize = 2;

/// The value of a command of input that came since the boundary of a step.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct LateInputValue {
    /// The player whose source gave it.
    pub player: PlayerId,
    /// The command of input: its identity in the registry, and no other.
    pub command: CommandId,
    /// The value; a command of one axis leaves the second at zero.
    pub value: [f32; LATE_INPUT_AXES],
}

/// The inputs that came since the boundary of the step an image shows. Read, never consumed:
/// the simulation receives the same inputs at its next boundary.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct InputSinceBoundary<'a> {
    /// The step the image shows, whose boundary the values follow.
    pub boundary_tick: TickIndex,
    /// The instant of the newest input among the values.
    pub newest_at: Nanos,
    /// Whether the system gave that instant; otherwise the engine read it on receipt.
    pub newest_from_os: bool,
    /// The values, lent by the reader of the inputs.
    pub values: &'a [LateInputValue],
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The late presentation runs on a worker and reads the same values twice, at the start of
    /// the image and before its submission: they are lent to another thread, then read again.
    #[test]
    fn late_inputs_are_lent_to_a_worker_and_stay() {
        let values = [LateInputValue {
            player: PlayerId::FIRST_LOCAL,
            command: CommandId(3),
            value: [0.5, -0.25],
        }];
        let inputs = InputSinceBoundary {
            boundary_tick: TickIndex(7),
            newest_at: Nanos(42),
            newest_from_os: true,
            values: &values,
        };
        let seen = std::thread::scope(|scope| {
            scope
                .spawn(move || inputs.values.iter().map(|late| late.value).next())
                .join()
        });
        assert!(matches!(seen, Ok(Some([0.5, -0.25]))));
        assert_eq!(inputs.values, values);
    }
}
