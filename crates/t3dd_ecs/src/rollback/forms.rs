//! The two forms of the photo of a block and their calibration (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/008-multijoueur-par-defaut-et-liens-entre-entites.md §3.17.2,
//! « La ligne ou le bloc »): the photo of a step keeps the rows marked of a block, one by one,
//! or every row of it in one straight loop. The straight loop costs less per row and keeps more
//! rows, so it is taken when `share × row_ns > ecs.rollback.block_copy_margin × block_ns`, with
//! the two costs timed on the machine where the world runs. The form never changes what a going
//! back gives. Without costs, the rows alone.
//!
//! The costs are timed as those of the propagation are (`spatial::calibrate`: the tick of the
//! clock, the rounds, the trial of `ecs.spatial.calibration_*`), out of a frame, on a world of
//! trial, by the very code of the photo. The caller gives them to each world that predicts
//! (`World::set_photo_costs`).

use t3dd_base::MonotonicClock;
use t3dd_base::noise::real;
use t3dd_math::{AXES, WorldPosition};
use t3dd_tasks::NodeRank;

use super::photo::{PhotoCx, photo_for};
use crate::change::NodeSet;
use crate::entity::world::World;
use crate::registry::error::EcsError;
use crate::registry::frozen::FrozenTypes;
use crate::registry::rules::EcsRules;
use crate::settings::EcsSpatialSettings;
use crate::spatial::{Placement, SpatialKeys, changed_from, make_tree, tick_of, write_row};

/// The costs of one row by each form of the photo, in nanoseconds, timed on this machine
/// (`calibrate_photo`).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct PhotoCosts {
    /// A row marked, found by its mark and kept alone.
    pub row_ns: f64,
    /// A row of a block kept whole.
    pub block_ns: f64,
}

impl PhotoCosts {
    /// The share of the rows of a block past which the block is kept whole, for the margin
    /// `margin` (`ecs.rollback.block_copy_margin`).
    pub(crate) fn block_share(self, margin: f64) -> f64 {
        margin * self.block_ns / self.row_ns
    }
}

/// The costs of the two forms of the photo on this machine, timed on a world of the types
/// `types` made with `rules`, whose rows and rounds `spatial` gives
/// (`ecs.spatial.calibration_*`). Out of a frame: it makes a world of its own, then drops it.
///
/// # Errors
///
/// The world, its rows or its step could not be made (the error of the world, of the creation
/// batch, `Busy`, `NoSuchRow`).
pub fn calibrate_photo(
    types: &FrozenTypes,
    rules: &EcsRules,
    spatial: &EcsSpatialSettings,
) -> Result<PhotoCosts, EcsError> {
    let clock = MonotonicClock::start();
    let clock = || clock.now().0;
    let keys = SpatialKeys::of(types).ok_or(EcsError::UnknownType)?;
    let mut world = World::new(types, rules)?;
    let shape = (spatial.calibration_nodes, spatial.calibration_children);
    let rows = make_tree(&mut world, types, keys, shape, false)?;
    let span = tick_of(&clock, spatial.calibration_tick_reads)
        .saturating_mul(u64::from(spatial.calibration_min_ticks));
    let step = crate::change::VersionRange::after(world.version(), 1);
    world.open_step_untimed(step)?;
    let costs = (|| {
        let version = step.start.0;
        // Each row written by itself, so that each has a mark of its own, as in a step.
        for (rank, &entity) in rows.iter().enumerate() {
            let moved = Placement {
                position: WorldPosition::from_array(
                    [real(u64::try_from(rank).unwrap_or(0).saturating_add(1)); AXES],
                ),
                ..Placement::default()
            };
            write_row(&world.cells, keys.placement, entity, moved, version)?;
        }
        let time = |block_share| {
            time_form(
                &world,
                (keys.placement, version, block_share),
                spatial.calibration_rounds,
                (&clock, span),
            )
        };
        let per_row = |nanos: f64| nanos / f64::from(t3dd_base::saturated_u32(rows.len()));
        Ok(PhotoCosts {
            row_ns: per_row(time(None)?),
            block_ns: per_row(time(Some(0.0))?),
        })
    })();
    let mut executed = NodeSet::with_capacity(1);
    executed.insert(NodeRank(0));
    world.written_in(step, &executed);
    costs
}

/// The fastest of `rounds` rounds of the photo of the type `key` at `version` in the form
/// `block_share` asks for, each repeated from a change of the clock until it covers `span`
/// nanoseconds; the time of one photo.
fn time_form(
    world: &World,
    (key, version, block_share): (crate::registry::ComponentKey, u64, Option<f64>),
    rounds: u32,
    (clock, span): (&dyn Fn() -> u64, u64),
) -> Result<f64, EcsError> {
    let cells = &world.cells;
    let layouts = cells.stores.read_layouts()?;
    let archetypes = cells.archetypes()?;
    let cx = PhotoCx {
        stores: &cells.stores,
        layouts: &layouts,
        archetypes: &archetypes,
        key,
        marked: None,
        followed: None,
        version,
        block_share,
    };
    let mut photo = photo_for::<Placement>();
    photo.fill(&cx)?;
    // One photo before the clock starts: the room of the segment is then taken.
    photo.capture(&cx, 0)?;
    photo.drop_through(0);
    let mut best = f64::INFINITY;
    for _ in 0..rounds {
        let start = changed_from(clock, clock());
        let mut repetitions = 0_u32;
        let took = loop {
            // The rows were marked at the version of the photo: each photo reads them again.
            photo.capture(&cx, 0)?;
            photo.drop_through(0);
            repetitions = repetitions.saturating_add(1);
            let took = clock().saturating_sub(start);
            if took >= span {
                break took;
            }
        };
        best = best.min(real(took) / f64::from(repetitions));
    }
    Ok(best)
}

impl World {
    /// Gives the world the costs of the two forms of the photo timed on this machine
    /// (`calibrate_photo`): the photo of its next step chooses its form by them. Refused
    /// (`OutOfRange`), the costs before stay: a cost that is not finite and strictly positive.
    pub fn set_photo_costs(&mut self, costs: PhotoCosts) -> Result<(), EcsError> {
        let positive = |cost: f64| cost.is_finite() && cost > 0.0;
        if !positive(costs.row_ns) || !positive(costs.block_ns) {
            return Err(EcsError::Reflect(t3dd_reflect::ReflectError::OutOfRange));
        }
        self.rollback.photo_costs = Some(costs);
        self.publish_rollback();
        Ok(())
    }
}
