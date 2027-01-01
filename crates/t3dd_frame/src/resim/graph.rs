//! The third graph of a track, which plays again the steps the track went back over
//! (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/006-multijoueur-par-defaut.md`): the template of
//! the step with a boundary that reads the journal, and the systems `predicted` alone. Every other
//! system leaves a node that plans nothing in its place, so that each node has the rank it has in the
//! graph of the step: the state of the families, kept by rank, serves both, and the deferred changes
//! apply in the same order.
//!
//! It is assembled and compiled with the graph of the step, one for each scope a track may ask. Both
//! wait in the world (`ReplayGraphs`) until the track asks for a window in their scope.

use core::ops::Range;
use std::sync::Arc;

use t3dd_base::{TickIndex, TrackId};
use t3dd_ecs::rollback::RollbackScope;
use t3dd_ecs::{FrozenTypes, GraphSlot, GraphSystems, Predicted, Resource, ResourceDecl, World};
use t3dd_reflect::{TypeDesc, ValueKind};
use t3dd_tasks::{
    BoundGraph, CompiledGraph, FrameTask, PlanInput, TaskContext, TaskFault, WorkPlan,
};

use crate::commands::StepSystems;
use crate::idle::AwakeSystems;
use crate::settings::{FrameResimSettings, read_copy};
use crate::step::{StepSystem, errors};
use crate::track::FrameError;

/// Fixed (structure): the graph that plays steps again in the scope `all`; the graph of the step
/// takes the place before (`STEP_GRAPH`).
const REPLAY_ALL: GraphSlot = GraphSlot(2);

/// Fixed (structure): the graph that plays steps again in the scope `marked`.
const REPLAY_MARKED: GraphSlot = GraphSlot(3);

/// The graph of a world that plays steps again in the scope `scope`, among those the world is
/// prepared for.
pub(crate) const fn replay_slot(scope: RollbackScope) -> GraphSlot {
    match scope {
        RollbackScope::All => REPLAY_ALL,
        RollbackScope::Marked => REPLAY_MARKED,
    }
}

/// Whether something of a world of `types`, which plays `systems`, would come back: a module declares
/// a type or a system `predicted`. A world of none keeps no step, and its graph has no node for it.
pub(crate) fn predicts(types: &FrozenTypes, systems: &[StepSystem]) -> bool {
    types.declares_predicted() || systems.iter().any(|system| system.decl.classes.predicted)
}

/// The scopes a world that predicts may go back in: none in a world that does not declare where the
/// graphs wait.
pub(crate) fn replayed_scopes(types: &FrozenTypes) -> Vec<RollbackScope> {
    if types.resources().key_of::<ReplayGraphs>().is_none() {
        return Vec::new();
    }
    let marked = types.key_of::<Predicted>().is_some();
    core::iter::once(RollbackScope::All)
        .chain(marked.then_some(RollbackScope::Marked))
        .collect()
}

/// The node of a system the graph does not play: it plans nothing.
pub(crate) struct AbsentNode;

impl FrameTask for AbsentNode {
    fn plan(&self, _input: &PlanInput) -> WorkPlan {
        WorkPlan::default()
    }

    fn run(&self, _ctx: &TaskContext<'_>, _blocks: Range<u32>) -> Result<(), TaskFault> {
        Ok(())
    }
}

/// The graph of one scope, compiled, with its systems.
pub(crate) struct ReplayGraph {
    pub(crate) scope: RollbackScope,
    pub(crate) graph: CompiledGraph,
    pub(crate) systems: GraphSystems,
    /// Those of its systems that keep the track awake, for the table of the systems.
    pub(crate) awake: Arc<AwakeSystems>,
}

/// The graphs of a world that play steps again, compiled with its graph of steps, each until it is
/// bound. Placed when the graph of steps is bound, in place of those of the graph before.
#[derive(Default)]
pub(crate) struct ReplayGraphs {
    waiting: Vec<ReplayGraph>,
    /// The scopes whose graph is in a place of the track.
    bound: Vec<RollbackScope>,
    tally: ReplayTally,
}

/// What the steps played again of a track did, since its world was born.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct ReplayTally {
    /// The bursts ended.
    pub(crate) bursts: u64,
    /// Those that left in several lots.
    pub(crate) spread: u64,
    /// The last one.
    pub(crate) last: Option<PlayedAgain>,
}

/// The steps a burst played again.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PlayedAgain {
    /// The track.
    pub(crate) track: TrackId,
    /// The step its world went back to the end of.
    pub(crate) from: TickIndex,
    /// The last step played again.
    pub(crate) to: TickIndex,
    /// From the going back to the last step, in microseconds.
    pub(crate) duration_us: u64,
}

impl PlayedAgain {
    /// The steps played again.
    pub(crate) fn steps(&self) -> u64 {
        self.to.0.saturating_sub(self.from.0)
    }
}

/// A graph bound at a boundary, on its way to the conductor.
#[derive(Default)]
pub(crate) struct BoundReplay(Option<BoundGraph>);

impl BoundReplay {
    /// A handler bound `graph`; none leaves the one that waits.
    pub(super) fn place(&mut self, graph: Option<BoundGraph>) {
        if graph.is_some() {
            self.0 = graph;
        }
    }

    /// The conductor takes it.
    pub(crate) fn take(&mut self) -> Option<BoundGraph> {
        self.0.take()
    }
}

impl core::fmt::Debug for BoundReplay {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_tuple("BoundReplay")
            .field(&self.0.is_some())
            .finish()
    }
}

/// `frame.resim.budget_permille` in the copies of `world`, its default where it holds none.
pub(crate) fn budget_permille(world: &World) -> u32 {
    read_copy(world, FrameResimSettings::DECL, |copy| {
        t3dd_reflect::value_as::<FrameResimSettings>(copy).map(|values| values.budget_permille)
    })
    .unwrap_or(FrameResimSettings::BUDGET_PERMILLE_DEFAULT)
}

/// Fixed (format): the description of the graphs that play steps again, as a resource.
static REPLAY_GRAPHS_DESC: TypeDesc = TypeDesc::opaque(
    core::any::TypeId::of::<ReplayGraphs>(),
    "frame.replay_graphs",
    ValueKind::Composite,
    None,
);

/// Placed at the binding of the graph of steps, read when a track asks for a window: never in a
/// step.
impl Resource for ReplayGraphs {
    const DECL: &'static ResourceDecl =
        &ResourceDecl::opaque::<Self>(&REPLAY_GRAPHS_DESC).of_each_world();
}

impl ReplayGraphs {
    /// Places `waiting` in `world`, its graph of steps just bound. Off the frame.
    pub(crate) fn place(world: &mut World, waiting: Vec<ReplayGraph>) {
        if world.types().resources().key_of::<ReplayGraphs>().is_some() {
            // The resource is declared, the world out of a step: it cannot fail.
            let tally = Self::tally(world);
            let _ = world.insert_resource(Self {
                waiting,
                bound: Vec::new(),
                tally,
            });
        }
    }

    /// What the bursts of `world` did.
    pub(crate) fn tally(world: &World) -> ReplayTally {
        world
            .resource::<Self>()
            .map_or_else(|_| ReplayTally::default(), |graphs| graphs.tally)
    }

    /// A burst of `world` ended, in several lots or not (`spread`). No allocation.
    pub(crate) fn note(world: &mut World, played: PlayedAgain, spread: bool) {
        if let Ok(mut graphs) = world.resource_mut::<Self>() {
            let tally = &mut graphs.tally;
            tally.bursts = tally.bursts.saturating_add(1);
            tally.spread = tally.spread.saturating_add(u64::from(spread));
            tally.last = Some(played);
        }
    }

    /// The graphs in the places of the track left them.
    pub(crate) fn forget(world: &mut World) {
        if let Ok(mut graphs) = world.resource_mut::<Self>() {
            graphs.bound.clear();
        }
    }

    /// Whether a track may play again the steps of `world` in `scope`: its graph is in its place.
    pub(crate) fn is_bound(world: &World, scope: RollbackScope) -> bool {
        world
            .resource::<Self>()
            .is_ok_and(|graphs| graphs.bound.contains(&scope))
    }

    /// Whether `world` has graphs that play its steps again: none where nothing would come back.
    pub(crate) fn any(world: &World) -> bool {
        world
            .resource::<Self>()
            .is_ok_and(|graphs| !graphs.waiting.is_empty() || !graphs.bound.is_empty())
    }

    /// Binds to `world`, out of a step, its graph of the scope `scope`: for the conductor to install.
    /// None when it is bound already, or when the world has none. Rare: it allocates.
    ///
    /// # Errors
    ///
    /// The world refused it, or a node refused its binding: the graph waits again.
    pub(crate) fn bind(
        world: &mut World,
        scope: RollbackScope,
    ) -> Result<Option<BoundGraph>, FrameError> {
        let Ok(mut graphs) = world.resource_mut::<Self>() else {
            return Ok(None);
        };
        let Some(at) = graphs.waiting.iter().position(|of| of.scope == scope) else {
            return Ok(None);
        };
        let replay = graphs.waiting.remove(at);
        drop(graphs);
        let (graph, refused) = match bind_to(world, replay) {
            Ok(graph) => {
                if let Ok(mut graphs) = world.resource_mut::<Self>() {
                    graphs.bound.push(scope);
                }
                return Ok(Some(graph));
            }
            Err(refused) => *refused,
        };
        if let Ok(mut graphs) = world.resource_mut::<Self>() {
            graphs.waiting.push(graph);
        }
        Err(refused)
    }
}

/// Prepares `world` for `replay`, then binds it; refused, it comes back with why.
fn bind_to(
    world: &mut World,
    replay: ReplayGraph,
) -> Result<BoundGraph, Box<(ReplayGraph, FrameError)>> {
    use t3dd_base::HasErrorCode;
    let of_world = |error: t3dd_ecs::EcsError| errors::of_code(error.code(), "the world");
    if let Err(error) = world.prepare_systems(replay_slot(replay.scope), &replay.systems) {
        return Err(Box::new((replay, of_world(error))));
    }
    let mut binding = match world.storage_binding() {
        Ok(binding) => binding,
        Err(error) => return Err(Box::new((replay, of_world(error)))),
    };
    let ReplayGraph {
        scope,
        graph,
        systems,
        awake,
    } = replay;
    match graph.bind(&mut binding) {
        Ok(graph) => {
            StepSystems::place(world, replay_slot(scope), systems, awake);
            Ok(graph)
        }
        Err(refused) => {
            let replay = ReplayGraph {
                scope,
                graph: refused.graph,
                systems,
                awake,
            };
            Err(Box::new((
                replay,
                errors::of_code(refused.error.code, refused.node),
            )))
        }
    }
}
