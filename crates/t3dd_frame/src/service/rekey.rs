//! The new keys of the types of a world in a running host
//! (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md`
//! A40.4): `world.types.reload` is answered at once, the facade compiles the graphs of the track
//! again beside the frame for the types reloaded, and the point of service of the track gives the
//! keys in two phases.
//!
//! - **Node S6 prepares** (`prepare_exchange`): the tables at the new keys are made beside the
//!   world (`World::prepare_rekey`), its graphs still bound. A refusal leaves the world and its
//!   graphs as they were, and is said.
//! - **The lot of rekey exchanges** (`RekeyLoad::exchange`), alone in its graph, on a worker of the
//!   frame: the conductor emptied the slots of the track first, and launches it once no worker
//!   holds the graphs before. It lets those go, exchanges the tables (`World::apply_rekey`), then
//!   binds the new graphs, which the conductor installs on its return, before any step.

use std::sync::Arc;

use t3dd_base::{ErrorCode, HasErrorCode, TrackId};
use t3dd_ecs::{
    AuthorityCheck, EcsError, FrozenTypes, PreparedRekey, RekeyRefusal, RekeyReport, World,
};
use t3dd_settings::DeclIndex;
use t3dd_tasks::{
    BoundGraph, CompiledGraph, ExclusiveOutcome, ExclusiveTask, GraphCompiler, GraphSpec, NodeKind,
    NodeOrigin, NodeSpec, RunInput, TaskContext, TaskFault,
};

use super::ServiceGraph;
use super::template::{CompiledService, ServiceBindRefused};
use crate::conductor::{ServiceBundle, ServiceLoad, TrackLot};
use crate::history::StepHistory;
use crate::step::{CompiledStep, FRAME_MODULE, StepBindRefused, errors, lot_of};
use crate::track::FrameError;

/// Fixed (format): the name of the graph of the lot of rekey, as `task.graph.list` shows it.
const REKEY_GRAPH_NAME: &str = "frame.service.rekey";

/// The types the graphs of a bundle were compiled for, when they are those of a reload the world
/// waits for (`CompiledTrackGraphs::types`): what its point of service needs beside its graph of
/// steps and its graph of service. Made off the frame.
pub struct CompiledTypes {
    types: Arc<FrozenTypes>,
    /// The registry of the settings the copies of the world come from: a type of link added by
    /// the reload finds its rule there (`World::follow_relation_keys`).
    index: Arc<DeclIndex>,
    /// The other graphs of the track, in the order of its slots (`TrackSlots::more`).
    more: Vec<CompiledStep>,
    /// The graph of the lot of rekey.
    lot: CompiledGraph,
}

impl CompiledTypes {
    /// For the types `types`, in a world whose copies come from `index`.
    ///
    /// # Errors
    ///
    /// The scheduler refused the graph of the lot of rekey.
    pub fn new(
        types: Arc<FrozenTypes>,
        index: Arc<DeclIndex>,
        compiler: &GraphCompiler,
    ) -> Result<Self, FrameError> {
        let mut node = NodeSpec::new(
            REKEY_GRAPH_NAME,
            FRAME_MODULE,
            NodeKind::Exclusive(Box::new(TypesExchange)),
        );
        node.origin = NodeOrigin::Template;
        let lot = compiler
            .compile_graph(GraphSpec::new(REKEY_GRAPH_NAME, vec![node]))
            .map_err(|error| errors::of_code(error.code(), "the scheduler"))?;
        Ok(Self {
            types,
            index,
            more: Vec::new(),
            lot,
        })
    }

    /// The same, with the other graphs of the track compiled for these types, in the order of its
    /// slots: a track that has others refuses a reload that does not bring each of them.
    #[must_use]
    pub fn with_more(mut self, more: Vec<CompiledStep>) -> Self {
        self.more = more;
        self
    }
}

/// A new keying prepared at node S6, until the conductor installs the graphs it bound: it moves
/// with the lot of its track.
pub(crate) struct RekeyLoad {
    types: Arc<FrozenTypes>,
    index: Arc<DeclIndex>,
    /// What node S6 prepared; taken by the first exchange, made again when one was refused.
    prepared: Option<PreparedRekey>,
    /// Whether the world has its new keys, the rules of its links and its outcome.
    keyed: bool,
    /// The mode of authority the graphs were compiled for, when the world waits for it.
    authority: Option<AuthorityCheck>,
    step: Option<CompiledStep>,
    service: Option<CompiledService>,
    /// The other graphs, those left to bind, the last first.
    more: Vec<CompiledStep>,
    /// Whether the exchange was refused once: said in the journal once.
    said: bool,
    /// The graph of the lot of rekey, bound: the conductor installs it in the slot of service.
    pub(crate) lot: Option<BoundGraph>,
    /// The graphs the conductor took out of the slots of the track, let go on the worker. Room
    /// for each of them, made at node S6.
    pub(crate) old: Vec<BoundGraph>,
    /// The graphs bound at the new keys, for the conductor to install.
    pub(crate) bound_step: Option<BoundGraph>,
    /// Its graph of service.
    pub(crate) bound_service: Option<ServiceGraph>,
    /// Its other graphs, in the order of its slots.
    pub(crate) bound_more: Vec<BoundGraph>,
    /// What the facade lent the lot of service that prepared the keys: it goes back once the
    /// graphs are installed.
    pub(crate) bundle: Option<ServiceBundle>,
    /// Whether the lot of rekey is out.
    pub(crate) out: bool,
}

/// Fixed (structure): the graphs of a track beside its others: its graph of steps, its graph of
/// service, and a graph of steps kept for a mode of authority.
const GRAPHS_BESIDE_MORE: usize = 3;

/// The refusal of a reload whose graphs the host did not build, or not all of them.
pub(crate) fn graphs_not_built() -> EcsError {
    EcsError::RekeyRefused {
        ty: None,
        reason: RekeyRefusal::GraphsNotBuilt,
    }
}

/// Whether the graphs of the lot were compiled for other types than those of `world`: they are then
/// bound once it has their keys. Graphs of a reload whose keys it has already — two recipes built
/// for one reload — are graphs like others, and a reload asked again meanwhile is done. Two tests
/// of an `Option` for any other lot.
pub(super) fn brings_new_keys(served: &mut ServiceLoad, world: &mut World) -> bool {
    let Some(graphs) = served
        .bundle
        .as_mut()
        .and_then(|bundle| bundle.graphs.as_deref_mut())
    else {
        return false;
    };
    let Some(types) = &graphs.types else {
        return false;
    };
    if types.types.stamp() != world.types().stamp() {
        return true;
    }
    graphs.types = None;
    if world.types_waiting() {
        // It waits: the outcome has its call.
        let _ = world.types_reloaded(Ok(RekeyReport::default()));
    }
    false
}

/// Node S6, after the calls of the lot: the new keys the graphs of the bundle were compiled for
/// prepared beside the world, its graphs still bound. Prepared, the graphs leave the bundle for
/// `ServiceLoad::rekey`, which the conductor exchanges on the return. Refused — by the host, which
/// could not build the graphs (`ServiceBundle::types_refused`), by a graph missing, by a running
/// pair or by the world —, the new graphs fall here, on the worker, the outcome is kept for
/// `world.types_reloaded` and the code is left in the bundle of the graphs refused: a refusal the
/// host wrote is taken, so that it knows it said. Two tests of an `Option` for any other lot.
pub(crate) fn prepare_exchange(lot: &mut TrackLot) {
    let TrackLot {
        world,
        service: served,
        ..
    } = lot;
    let Some(bundle) = served.bundle.as_mut() else {
        return;
    };
    let brought = bundle
        .graphs
        .as_deref_mut()
        .and_then(|graphs| graphs.types.take());
    let prepared = match (bundle.types_refused.take(), brought) {
        (None, None) => return,
        (Some(_), _) => Err(graphs_not_built()),
        (None, Some(types)) => {
            let complete = types.more.len() == served.more_graphs
                && bundle.graphs.as_deref().is_some_and(|graphs| {
                    graphs.step.is_some()
                        && graphs
                            .service
                            .as_ref()
                            .is_some_and(|service| service.is_main() || served.main.is_none())
                });
            if world.pair_running() {
                Err(EcsError::PairRunning)
            } else if complete {
                prepare(world, types)
            } else {
                Err(graphs_not_built())
            }
        }
    };
    let graphs = bundle.graphs.take();
    match prepared {
        Ok(mut load) => {
            if let Some(graphs) = graphs {
                load.authority = graphs.authority;
                load.step = graphs.step;
                load.service = graphs.service;
            }
            served.rekey = Some(load);
        }
        Err(error) => {
            if graphs.is_some() {
                bundle.types_refused = Some(error.code());
            }
            // A reload nobody asked has no outcome to keep: its graphs fall all the same.
            let _ = world.types_reloaded(Err(error));
        }
    }
    served.progress = served.progress.saturating_add(1);
}

/// The first phase: the tables at the keys of `types` made beside `world`, the graph of the lot of
/// rekey bound, which holds nothing of the world.
fn prepare(world: &World, types: CompiledTypes) -> Result<Box<RekeyLoad>, EcsError> {
    let prepared = world.prepare_rekey(&types.types)?;
    let lot = types.lot.bind(&mut ()).map_err(|_| graphs_not_built())?;
    let mut more = types.more;
    // Bound from the end of the list: in the order of the slots.
    more.reverse();
    Ok(Box::new(RekeyLoad {
        types: types.types,
        index: types.index,
        prepared: Some(prepared),
        keyed: false,
        authority: None,
        step: None,
        service: None,
        old: Vec::with_capacity(GRAPHS_BESIDE_MORE + more.len()),
        bound_more: Vec::with_capacity(more.len()),
        more,
        said: false,
        lot: Some(lot),
        bound_step: None,
        bound_service: None,
        bundle: None,
        out: false,
    }))
}

impl RekeyLoad {
    /// Whether the world has its new keys and every graph the track cannot do without is bound.
    /// The graph of steps may be refused: it goes back with the bundle, tried again at the next
    /// service, as at node S6.
    pub(crate) fn is_done(&self) -> bool {
        self.bound_service.is_some() && self.more.is_empty() && self.step.is_none()
    }

    /// The exchange, on the worker of the lot of rekey: the graphs before let go, the tables of
    /// the new keys put in place, the rules of the links found again by the names of the types,
    /// the outcome kept, then the new graphs bound. An exchange refused — a share of the storage
    /// still held, by a read under way — changes nothing: it is made again at the next lot of
    /// rekey, no step played meanwhile, said once.
    fn exchange(&mut self, track: TrackId, world: &mut World, history: Option<&mut StepHistory>) {
        self.old.clear();
        if !self.keyed {
            if let Err(error) = self.take_keys(world) {
                self.wait(track, error.code());
                return;
            }
            self.keyed = true;
        }
        if let Some(mode) = self.authority {
            if let Err(error) = world.set_authority_check(mode) {
                self.wait(track, error.code());
                return;
            }
            self.authority = None;
        }
        if let Some(service) = self.service.take() {
            match service.bind(world) {
                Ok(graph) => self.bound_service = Some(graph),
                Err(refused) => {
                    let ServiceBindRefused { error, service } = *refused;
                    self.service = Some(service);
                    self.wait(track, error.code);
                    return;
                }
            }
        }
        if let Some(step) = self.step.take() {
            match step.bind(world) {
                Ok(graph) => self.bound_step = Some(graph),
                Err(refused) => self.give_step_back(*refused),
            }
            if let Some(history) = history {
                history.follow_families(crate::family::FamilySteps::count_in(world));
            }
        }
        while let Some(more) = self.more.pop() {
            match more.bind(world) {
                Ok(graph) => self.bound_more.push(graph),
                Err(refused) => {
                    let StepBindRefused { error, step } = *refused;
                    self.more.push(step);
                    self.wait(track, error.code);
                    return;
                }
            }
        }
    }

    /// The second phase: `world` takes its new keys, the rules of its links with them, and keeps
    /// the outcome. A world that has the keys already took them in a lot one of its observers ended
    /// by a panic (`StructureObserver::rekeyed`): only what follows is left, its counts lost.
    fn take_keys(&mut self, world: &mut World) -> Result<(), EcsError> {
        let report = if world.types().stamp() == self.types.stamp() {
            RekeyReport::default()
        } else {
            let prepared = match self.prepared.take() {
                Some(prepared) => prepared,
                None => world.prepare_rekey(&self.types)?,
            };
            world.apply_rekey(prepared)?
        };
        if let Err(error) = world.follow_relation_keys(&self.index) {
            t3dd_journal::journal!(
                warn,
                crate::CHANNEL,
                "the rules of the links added by a reload of the types were not read in the settings ({}): each keeps the rule its type declares",
                error.code().as_str()
            );
        }
        // A reload nobody asked has no outcome to keep.
        let _ = world.types_reloaded(Ok(report));
        Ok(())
    }

    /// The graph of steps the world or a node refused goes back to the facade with the bundle.
    fn give_step_back(&mut self, refused: StepBindRefused) {
        let StepBindRefused { error, step } = refused;
        super::nodes::say_refused(&error);
        if let Some(bundle) = self.bundle.as_mut() {
            bundle.graphs.get_or_insert_default().step = Some(step);
        }
    }

    /// The exchange waits for its next lot, refused with `code`: said once.
    fn wait(&mut self, track: TrackId, code: ErrorCode) {
        if !core::mem::replace(&mut self.said, true) {
            t3dd_journal::journal!(
                warn,
                crate::CHANNEL,
                "the new keys of the types of the track {} wait ({}): it plays no step until they are given",
                track,
                code.as_str()
            );
        }
    }
}

/// The one node of the lot of rekey.
struct TypesExchange;

impl ExclusiveTask for TypesExchange {
    fn run(
        &self,
        _ctx: &TaskContext<'_>,
        input: &mut dyn RunInput,
    ) -> Result<ExclusiveOutcome, TaskFault> {
        let lot = lot_of(input)?;
        let track = lot.track();
        if let Some(load) = lot.service.rekey.as_deref_mut() {
            load.exchange(track, &mut lot.world, lot.history.as_mut());
        }
        Ok(ExclusiveOutcome::Finish)
    }
}
