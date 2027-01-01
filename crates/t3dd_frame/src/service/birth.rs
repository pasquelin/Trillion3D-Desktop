//! The typed part of what a lot of service carries (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md` §3.8, S2
//! and S6): the graphs compiled for the track served, which node S6 binds and the
//! conductor installs on the return of the lot; and the tracks to be born, which node S2 makes
//! in the order of the bundle — world, settings, copies, the facts of its step, the graphs
//! bound, the table of its commands, player 0 — and the conductor adds at their place, paused.
//! A track never exists without its graphs.

use std::sync::Arc;

use t3dd_base::{NameKey, NanoDuration, TrackId};
use t3dd_command::Registry;
use t3dd_ecs::spatial::PropagationCosts;
use t3dd_ecs::{AuthorityCheck, EcsRules, FrozenTypes, ReservedWorldId, World, WorldSeed};
use t3dd_settings::PreparedSource;
use t3dd_settings::commands::SettingsService;

use super::template::{CompiledService, ServiceBindRefused};
use crate::clock::SimStep;
use crate::conductor::{TrackClockSettings, TrackGraphs};
use crate::step::errors as step_errors;
use crate::step::{CompiledStep, StepBindRefused, TrackBoundary, codes as step_codes};
use crate::track::{FrameError, TrackSpec};

/// The graphs of a track compiled off the frame and not bound yet: its steps and its service.
/// Either may be missing (a facade that compiled one again). At node S6, a binding refused gives
/// its graph back here, tried again at the next service. A birth is spent and never tries them
/// again: a binding refused gives back the graph refused and the one not bound yet; a refusal
/// after both are bound gives back neither, both dropped as `complete` returns.
#[derive(Default)]
pub struct CompiledTrackGraphs {
    /// The graph of its steps.
    pub step: Option<CompiledStep>,
    /// The graph of its service lot.
    pub service: Option<CompiledService>,
    /// The mode of authority they were compiled for, when it is one the world waits for:
    /// node S6 sets it on the world before it binds them.
    pub authority: Option<AuthorityCheck>,
}

impl CompiledTrackGraphs {
    /// Whether no graph is left.
    pub fn is_empty(&self) -> bool {
        self.step.is_none() && self.service.is_none()
    }
}

/// The pair a track to be born forms with a track that played no step yet
/// (`docs/specs/P1-coeur-du-moteur/094-boucle-d-image-retour-en-arriere/001-boucle-d-image-retour-en-arriere.md`):
/// the track born holds the truth, the other becomes its mirror. Nothing of the world of the mirror
/// is copied but its seed: the world born makes its resources of the simulation itself. Made by a
/// host built with the option `paired-tracks` alone (`PAIRED_TRACKS_BUILT`).
pub struct PairBirth {
    /// The mirror.
    pub mirror: TrackId,
    /// The registry of the game actions the mirror copies.
    pub registry: Arc<Registry>,
    /// Whether the pair plays as soon as it is formed; else it waits paused.
    pub resume: bool,
}

/// A track to be born at node S2 of the main track's lot of service, as the work of the
/// background that prepared it hands it over: the identity of its world, reserved, its types
/// and rules, its description, its name and the source of its scene, and its two graphs
/// compiled for that identity. The conductor writes its place and the settings of the clock
/// every track reads when the lot leaves; S2 writes why it was not born.
pub struct TrackBirth {
    /// The identity of its world, consumed by its creation at S2.
    pub world: Option<ReservedWorldId>,
    /// The types of its world.
    pub types: FrozenTypes,
    /// The rules its world is made with.
    pub rules: EcsRules,
    /// Its description: it is added paused, whatever it says.
    pub spec: TrackSpec,
    /// Its name, which its settings are resolved under.
    pub name: Option<NameKey>,
    /// The source of the settings of its scene.
    pub scene: Option<PreparedSource>,
    /// Its graphs, compiled for the identity reserved.
    pub graphs: CompiledTrackGraphs,
    /// The place the conductor reserved in the table of tracks: its identity.
    pub place: Option<TrackId>,
    /// The settings of the clock every track reads, written by the conductor: what its copies
    /// do not say.
    pub clock: Option<TrackClockSettings>,
    /// The seed of its world, whoever asks it; for the authority of a pair, that of its mirror,
    /// written by the conductor when the lot leaves. None: the seed 0.
    pub seed: Option<WorldSeed>,
    /// The pair it forms once it is added.
    pub pair: Option<PairBirth>,
    /// Why it was not born; with its place, it was, and its pair was refused.
    pub refused: Option<FrameError>,
}

impl TrackBirth {
    /// A track to be born, of the identity reserved `world`, the types `types`, the rules
    /// `rules`, described by `spec`, with its two graphs compiled for that identity.
    pub fn new(
        world: ReservedWorldId,
        types: FrozenTypes,
        rules: EcsRules,
        spec: TrackSpec,
        graphs: CompiledTrackGraphs,
    ) -> Self {
        Self {
            world: Some(world),
            types,
            rules,
            spec,
            name: None,
            scene: None,
            graphs,
            place: None,
            clock: None,
            seed: None,
            pair: None,
            refused: None,
        }
    }
}

/// A track born at node S2: its place, its description, its world with its copies and the
/// facts of its step, its two graphs bound, and the state of its boundary, its table open when
/// its graph of steps plays commands. The conductor adds it at its place on the return of the
/// lot, paused.
pub struct BornTrack {
    /// Its place in the table of tracks.
    pub place: TrackId,
    /// Its description.
    pub spec: TrackSpec,
    /// Its world.
    pub world: World,
    /// Its graphs, bound.
    pub graphs: TrackGraphs,
    /// The state of its boundary.
    pub boundary: TrackBoundary,
    /// The pair it forms once it is added, and what that pair holds.
    #[cfg(feature = "paired-tracks")]
    pub(crate) pair: Option<(PairBirth, crate::pairing::PairParts)>,
}

/// Makes the track of `birth` at node S2, after the global commands: its world of the identity
/// reserved, its settings resolved and their copies installed (`track_born`), the seed of its
/// mirror given and its resources made (`World::make_resources`), the facts of its step given (`World::apply_step_facts`), the costs of the propagation measured, its two
/// graphs bound, the table of its commands opened, player 0 added. A refusal undoes what the
/// registry took. The birth is spent either way, its identity taken: its graphs are never tried
/// again. Refused before the binding (not prepared, its world, its settings or the facts of its
/// step), it keeps the graphs it brought. At the binding and after, it gives back what
/// `CompiledTrackGraphs` says, for the facade to see; a graph bound is dropped before the world.
/// Off the steady state: it allocates.
pub(crate) fn give_birth(
    birth: &mut TrackBirth,
    service: &mut SettingsService,
    costs: Option<PropagationCosts>,
) -> Result<BornTrack, FrameError> {
    let (Some(place), Some(clock), Some(reserved)) = (birth.place, birth.clock, birth.world.take())
    else {
        return Err(errors::not_prepared());
    };
    let mut world = World::with_reserved_id(reserved, &birth.types, &birth.rules)
        .map_err(|error| step_errors::of_world(&error))?;
    let copies = service
        .registry_mut()
        .track_born(place, birth.name, birth.scene.take());
    let made = complete(
        birth,
        &mut world,
        place,
        clock,
        costs,
        copies,
        service.registry().decl_index(),
    );
    match made {
        Ok((graphs, boundary)) => Ok(BornTrack {
            #[cfg(feature = "paired-tracks")]
            pair: birth.pair.take().map(|pair| {
                let parts = crate::pairing::parts_at_birth(
                    &pair,
                    boundary.clock(),
                    birth.spec.rate,
                    boundary.play_limits(),
                );
                (pair, parts)
            }),
            place,
            spec: birth.spec,
            world,
            graphs,
            boundary,
        }),
        Err(error) => {
            // What the registry resolved for the track goes with it.
            service.registry_mut().track_removed(place);
            Err(error)
        }
    }
}

/// The rest of a birth, once the world is made and its copies resolved.
fn complete(
    birth: &mut TrackBirth,
    world: &mut World,
    place: TrackId,
    clock: TrackClockSettings,
    costs: Option<PropagationCosts>,
    copies: t3dd_settings::PublishedCopies,
    index: &t3dd_settings::DeclIndex,
) -> Result<(TrackGraphs, TrackBoundary), FrameError> {
    // The lines of its files their sets refused: the journal says them.
    copies.journal_refused();
    world
        .install_settings(copies, index)
        .map_err(|error| step_errors::of_world(&error))?;
    if let Some(seed) = birth.seed {
        world
            .set_world_seed(seed)
            .map_err(|error| step_errors::of_world(&error))?;
    }
    world
        .make_resources()
        .map_err(|error| step_errors::of_world(&error))?;
    let clock = crate::step::read_clock(world, clock);
    let rate = birth.spec.rate;
    world
        .apply_step_facts(
            NanoDuration(SimStep::of_rate(rate).duration_ns),
            clock.catchup_limits(rate).max_backlog_ticks,
        )
        .map_err(|error| step_errors::of_world(&error))?;
    // A world that does not take them keeps going in series: nothing more to do at a birth.
    if let Some(costs) = costs {
        give_costs(world, costs);
    }
    let (step, service) = bind_both(&mut birth.graphs, world)?;
    let mut boundary = TrackBoundary::new(clock);
    match boundary.open(place, world, rate) {
        Ok(()) => {}
        // A graph of steps that plays no command: a track without a table, as a host adds one.
        Err(error) if error.code == step_codes::TRACK_WITHOUT_COMMANDS => {}
        Err(error) => return Err(error),
    }
    // Player 0, as at the opening of a track the host added: a table without its place
    // refuses the birth, never a track without its first player.
    boundary.seat_players(world)?;
    Ok((
        TrackGraphs {
            step,
            service,
            more: Vec::new(),
        },
        boundary,
    ))
}

/// Binds the graph of steps and the graph of service of `graphs` to `world`; a refusal leaves in
/// `graphs` the graph refused and the one not bound yet, with the error. A graph of steps already
/// bound when the graph of service is refused is a local here, dropped as this returns, before
/// the world.
fn bind_both(
    graphs: &mut CompiledTrackGraphs,
    world: &mut World,
) -> Result<(t3dd_tasks::BoundGraph, super::ServiceGraph), FrameError> {
    let (step, service) = match (graphs.step.take(), graphs.service.take()) {
        (Some(step), Some(service)) => (step, service),
        // The one graph a birth brings stays in it.
        (step, service) => {
            graphs.step = step;
            graphs.service = service;
            return Err(errors::graphs_missing());
        }
    };
    let step = match step.bind(world) {
        Ok(bound) => bound,
        Err(refused) => {
            let StepBindRefused { error, step } = *refused;
            graphs.step = Some(step);
            graphs.service = Some(service);
            return Err(error);
        }
    };
    match service.bind(world) {
        Ok(service) => Ok((step, service)),
        Err(refused) => {
            let ServiceBindRefused { error, service } = *refused;
            graphs.service = Some(service);
            Err(error)
        }
    }
}

/// Gives `world` the costs of the propagation measured on this machine: whether it took them.
/// A world without the module `spatial` has nothing to take them, and keeps going in series.
pub(crate) fn give_costs(world: &mut World, costs: PropagationCosts) -> bool {
    let Err(error) = world.set_propagation_costs(costs) else {
        return true;
    };
    if world
        .types()
        .resources()
        .key_of::<t3dd_ecs::spatial::HierarchyTable>()
        .is_some()
    {
        t3dd_journal::journal!(
            warn,
            crate::CHANNEL,
            "the costs of the propagation were refused by a world ({}): it keeps its costs before",
            t3dd_base::HasErrorCode::code(&error).as_str()
        );
    }
    false
}

/// Takes back from `world` the costs of the propagation it was given: its propagation goes in
/// series again. A world that does not keep its hierarchy has none to take back: nothing said.
/// Whether it took them back.
pub(crate) fn clear_costs(world: &mut World) -> bool {
    world.clear_propagation_costs().is_ok()
}

/// The errors of a birth, built off the frame.
pub(crate) mod errors {
    use t3dd_base::{EngineError, message};

    use crate::service::codes;
    use crate::track::FrameError;

    /// A birth without its place, its settings of the clock or the identity of its world: the
    /// conductor gives the first two when the lot of service of the main track leaves, the only
    /// lot whose node S2 makes tracks; the identity is consumed once.
    pub(crate) fn not_prepared() -> FrameError {
        EngineError::new(
            codes::BIRTH_OUTSIDE_MAIN_SERVICE,
            message!("a track is born only in the lot of service of the main track, with a place reserved and the identity of its world";
                     hint = "hand the birth to the lot of service of the main track"),
        )
    }

    /// A birth without one of its two graphs: a track never exists without them.
    pub(super) fn graphs_missing() -> FrameError {
        EngineError::new(
            codes::BIRTH_WITHOUT_GRAPHS,
            message!("a track is born with its graph of steps and its graph of service, both compiled";
                     hint = "compile both graphs for the identity reserved before the birth"),
        )
    }
}
