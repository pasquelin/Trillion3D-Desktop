//! The variants of the template of the step (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/006-multijoueur-par-defaut.md` §3.15, DEC-136): chosen
//! when the graph is compiled, never per step. The ordinary graph is the default variant.

use t3dd_base::TickIndex;
use t3dd_ecs::World;
use t3dd_tasks::{NodeSpec, TaskFault};

/// A source of the actions node 1 applies in place of the surfaces: what a graph of
/// resimulation replays (frame-L9). Called by node 1 at the boundary of each step, before the
/// version of settings due; it applies what it gives on the world, in its own order.
pub trait ActionFeed: Send + Sync + 'static {
    /// Applies the actions of step `tick` to `world`.
    ///
    /// # Errors
    ///
    /// A fault ends the run of the step.
    fn feed(&self, world: &mut World, tick: TickIndex) -> Result<(), TaskFault>;
}

/// Where the actions of node 1 come from.
#[derive(Default)]
pub enum ActionSource {
    /// The calls of the surfaces and the game actions dated for the step.
    #[default]
    Surfaces,
    /// A source given by the variant.
    Provided(Box<dyn ActionFeed>),
}

/// The nodes a variant places beside the publication, after the systems of `publish`
/// (the nodes of photo of a predicting track, frame-L9). None by default.
#[derive(Default)]
pub struct SideNodes(pub Vec<NodeSpec>);

/// When the step publishes for the output.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum PublishPolicy {
    /// At each step.
    #[default]
    EveryStep,
    /// At the last step of a lot only: a burst of resimulation needs only its final state.
    LastOfLot,
}

/// A variant of the template, chosen when the graph is compiled: the source of the actions of
/// node 1, the nodes beside the publication, whether the closing node decides the sleep of
/// the track, and when the step publishes. Its default is the ordinary step.
pub struct StepVariant {
    /// The source of the actions of node 1.
    pub actions: ActionSource,
    /// The nodes beside the publication.
    pub side_nodes: SideNodes,
    /// Whether the closing node decides the sleep of the track: false for a burst, whose
    /// steps replay what was already decided. Read by the decision of the sleep, frame-L5's.
    pub sleep_decided: bool,
    /// When the step publishes. Read by the publication of the template, frame-L4's.
    pub publish: PublishPolicy,
}

impl Default for StepVariant {
    /// The ordinary step: the surfaces, no side node, the sleep decided, a publication at each
    /// step.
    fn default() -> Self {
        Self {
            actions: ActionSource::Surfaces,
            side_nodes: SideNodes::default(),
            sleep_decided: true,
            publish: PublishPolicy::EveryStep,
        }
    }
}
