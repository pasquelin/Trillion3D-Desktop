//! The part « grain » (docs/design/ordonnanceur.md, amendment 40 point 6 (d)): the cost of a
//! batch of a parallel node of fine grain. Each batch takes its blocks on the line of its node —
//! today three read-modify-writes there, `unclaimed`, `batches` and `units_left`; point 6 leaves
//! one where the rule of the last batches does not run.
//!
//! One path, `fine-grain`, on a scheduler of its own: `workers` workers of frame, none of service,
//! the service never helping the frame (so the rule of the last batches, which only a worker of
//! service applies, is off in every run of both builds), and the conductor attached as a
//! `Participant`, which takes batches while it waits. The graph is one
//! parallel node of B blocks whose blocks do nothing but count themselves; the batches of the node
//! are of one block each: `task.batches_per_participant` at its highest and
//! `task.min_blocks_per_batch` at its lowest, B at most the workers times that highest, so that
//! a run has exactly B batches. A lot is R runs, each launched and waited for by the conductor;
//! its value is its time divided by N = R × B batches. A batch of more than one block, or a batch
//! missing, refuses the lot.

use std::time::Instant;

use serde_json::json;
use t3dd_tasks::{
    AttachedRole, Choice, CoreOccupancy, FrameTask, NodeKind, NodeSpec, PlanInput, SchedulerConfig,
    TaskContext, TaskFault, TaskSettings, WorkPlan,
};
use t3dd_topology::CpuTopology;

use bench_runner::ParamsReader;

use crate::common::{self, Lots, Played, count, counted, per_unit, refused_lot};

/// The name of the node of fine grain.
const GRAIN_NODE: &str = "bench.ordonnanceur.grain";
/// The name of the attached thread that conducts.
const CONDUCTOR: &str = "bench.ordonnanceur.conductor";

/// The one path of the part, by its name in the settings and the result.
pub const FINE_GRAIN: &str = "fine-grain";

/// The settings of the part.
#[derive(Clone, Copy, Debug)]
pub struct Grain {
    /// The workers of frame.
    pub workers: u32,
    /// B: the blocks of the node.
    pub blocks: u32,
    /// R: the runs of a lot.
    pub rounds: u64,
    /// The lots.
    pub lots: Lots,
}

/// A parallel node of `blocks` blocks, each counting itself.
struct Blocks {
    blocks: u32,
}

impl FrameTask for Blocks {
    fn plan(&self, _input: &PlanInput) -> WorkPlan {
        WorkPlan {
            blocks: self.blocks,
            rows: None,
        }
    }

    fn run(&self, ctx: &TaskContext<'_>, blocks: core::ops::Range<u32>) -> Result<(), TaskFault> {
        count(ctx, u64::from(blocks.end - blocks.start));
        Ok(())
    }
}

/// The most batches a participant may take of a node: the bound of the setting.
fn most_batches() -> u32 {
    *TaskSettings::BATCHES_PER_PARTICIPANT_RANGE.end()
}

/// The settings of the part's scheduler: `workers` workers of frame, none of service, the probe
/// off; batches of one block (`task.batches_per_participant` at its highest,
/// `task.min_blocks_per_batch` at its lowest); the service never helping the frame
/// (`task.service_helps_frame` off), which it could not without a worker of service: the rule
/// of the last batches is off in every run, whatever the levels of the machine and whatever
/// either build derives from them — the case where point 6 takes two read-modify-writes off a
/// batch.
fn config(grain: &Grain) -> SchedulerConfig {
    let mut config = common::config(grain.workers);
    config.service_helps_frame = Choice::Off;
    config.graph.batches_per_participant = most_batches();
    config.graph.min_blocks_per_batch = *TaskSettings::MIN_BLOCKS_PER_BATCH_RANGE.start();
    config
}

/// Plays `fine-grain` on a scheduler of its own, started on `topology` and stopped after.
pub fn play(grain: &Grain, topology: &CpuTopology) -> Result<Played, String> {
    let most = u64::from(grain.workers) * u64::from(most_batches());
    if grain.workers == 0 || u64::from(grain.blocks) > most {
        return Err(format!(
            "{FINE_GRAIN}: {} blocks over {} workers make batches of more than one block (at \
             most {most} blocks: the workers times task.batches_per_participant at its highest)",
            grain.blocks, grain.workers
        ));
    }
    // The workers and the conductor.
    common::fits(u64::from(grain.workers) + 1, topology, FINE_GRAIN)?;
    let config = config(grain);
    let scheduler = common::started(&config, topology, grain.workers, FINE_GRAIN)?;
    let scheduler_config = format!("{config:?}");
    let played = (|| {
        let mut conductor = scheduler
            .attach_current_thread(
                AttachedRole::Participant(CONDUCTOR),
                CoreOccupancy::DuringFrame,
            )
            .map_err(|e| format!("attaching the conductor: {e}"))?;
        let slot = common::install(
            &scheduler,
            vec![NodeSpec::new(
                GRAIN_NODE,
                common::MODULE,
                NodeKind::Parallel(Box::new(Blocks {
                    blocks: grain.blocks,
                })),
            )],
        )?;
        let units = grain.rounds.saturating_mul(u64::from(grain.blocks));
        let places = scheduler.participant_slots();
        if units == 0 {
            return Err(format!("{FINE_GRAIN}: a lot of no batch measures nothing"));
        }
        let mut values = Vec::new();
        let mut refused = None;
        for lot in 0..grain.lots.all() {
            let (calls, blocks) = counted(places);
            let start = Instant::now();
            for _ in 0..grain.rounds {
                common::run_once(&mut conductor, slot)?;
            }
            let took = start.elapsed();
            let (after_calls, after_blocks) = counted(places);
            // Each batch of one block: as many batches as blocks, and every block run.
            let batches = refused_lot(lot, units, after_calls.wrapping_sub(calls));
            let ran = refused_lot(lot, units, after_blocks.wrapping_sub(blocks));
            if let Some(lot) = batches.or(ran) {
                refused = Some(lot);
                break;
            }
            if grain.lots.keeps(lot) {
                values.push(per_unit(took, units));
            }
        }
        Ok(Played {
            units,
            values,
            refused,
            table: json!({
                "blocks": grain.blocks,
                "runs_per_lot": grain.rounds,
                "workers": grain.workers,
                "blocks_per_batch": 1,
            }),
            scheduler_config,
        })
    })();
    scheduler.stop();
    played
}

/// The part: `fine-grain`, when `params` names it.
pub fn run(params: &ParamsReader) -> Result<serde_json::Value, String> {
    let names = params.texts("paths")?;
    if let Some(unknown) = names.iter().find(|n| n.as_str() != FINE_GRAIN) {
        return Err(format!("unknown path '{unknown}'"));
    }
    let grain = Grain {
        workers: common::narrow(params, "workers")?,
        blocks: common::narrow(params, "blocks")?,
        rounds: params.whole("rounds")?,
        lots: Lots::read(params)?,
    };
    let topology = crate::fire::machine()?;
    let mut played = Vec::new();
    if !names.is_empty() {
        played.push(play(&grain, &topology)?.written(FINE_GRAIN));
    }
    common::result(params, played)
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::time::Duration;

    fn small(blocks: u32) -> Grain {
        Grain {
            workers: 2,
            blocks,
            rounds: 2,
            lots: Lots {
                kept: 3,
                warmup: 1,
                wait_limit: Duration::from_secs(10),
            },
        }
    }

    /// The path plays its lots whole: every batch of one block, counted.
    #[test]
    fn the_path_plays_its_lots_whole() {
        let _turn = crate::one_at_a_time();
        let topology = crate::fire::machine().unwrap_or_else(|e| panic!("{e}"));
        let played = play(&small(64), &topology).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(played.refused, None);
        assert_eq!(played.values.len(), 3);
        assert_eq!(played.units, 2 * 64);
    }

    /// Blocks past the workers times the most batches each would make batches of more than one
    /// block: refused before anything runs.
    #[test]
    fn batches_of_more_than_one_block_are_refused() {
        let topology = crate::fire::machine().unwrap_or_else(|e| panic!("{e}"));
        let too_many = 2 * most_batches() + 1;
        assert!(play(&small(too_many), &topology).is_err());
    }
}
