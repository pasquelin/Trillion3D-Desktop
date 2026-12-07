//! The typed part of what a lot of service carries (`docs/design/frame.md` §3.8, S2
//! and S6): the graphs compiled for the track served, which node S6 binds and the
//! conductor installs on the return of the lot; and the tracks to be born, which node S2 makes
//! in the order of the bundle — world, settings, copies, the facts of its step, the graphs
//! bound, the table of its commands, player 0 — and the conductor adds at their place, paused.
//! A track never exists without its graphs.

use t3dd_base::{NameKey, NanoDuration, TrackId};
use t3dd_command::PlayerTable;
use t3dd_ecs::spatial::PropagationCosts;
use t3dd_ecs::{AuthorityCheck, EcsRules, FrozenTypes, ReservedWorldId, World};
use t3dd_settings::PreparedSource;
use t3dd_settings::commands::SettingsService;

use super::template::{CompiledService, ServiceBindRefused};
use crate::clock::SimStep;
use crate::conductor::{TrackClockSettings, TrackGraphs};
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
    /// Why it was not born.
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
}

/// Makes the track of `birth` at node S2, after the global commands: its world of the identity
/// reserved, its settings resolved and their copies installed (`track_born`), the facts of its
/// step given (`World::apply_step_facts`), the costs of the propagation measured, its two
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
        .map_err(|error| errors::of_world(&error))?;
    let copies = service
        .registry_mut()
        .track_born(place, birth.name, birth.scene.take());
    let made = complete(birth, &mut world, place, clock, costs, copies);
    match made {
        Ok((graphs, boundary)) => Ok(BornTrack {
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
) -> Result<(TrackGraphs, TrackBoundary), FrameError> {
    // The lines of its files their sets refused: no answer takes them, the journal says them,
    // each fault on its own line.
    for (path, refused) in copies.refused() {
        let mut said = |at: t3dd_settings::FilePosition, message: &str| {
            t3dd_journal::journal!(
                warn,
                "setting",
                "{}: {}:{}:{}: {}",
                refused.code.as_str(),
                &**path,
                at.line,
                at.column,
                message
            );
        };
        said(refused.at, &refused.message);
        refused.write_further(&mut said);
    }
    world
        .install_settings(copies)
        .map_err(|error| errors::of_world(&error))?;
    let clock = crate::step::read_clock(world, clock);
    let rate = birth.spec.rate;
    world
        .apply_step_facts(
            NanoDuration(SimStep::of_rate(rate).duration_ns),
            clock.catchup_limits(rate).max_backlog_ticks,
        )
        .map_err(|error| errors::of_world(&error))?;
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
    if let Some(limits) = boundary.play_limits() {
        let mut players = PlayerTable::new(&limits).map_err(|error| error.0)?;
        // Player 0, local: a table without its place refuses the birth, never a track without
        // its first player.
        if players.add(true).is_none() {
            return Err(errors::no_player_zero());
        }
        world
            .insert_resource(players)
            .map_err(|error| errors::of_world(&error))?;
    }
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
    match service.bind() {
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
            "frame",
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
    use t3dd_base::{EngineError, HasErrorCode, message};
    use t3dd_ecs::EcsError;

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

    /// The table of the players of a track being born had no place for its player 0.
    pub(super) fn no_player_zero() -> FrameError {
        EngineError::new(
            t3dd_command::codes::TOO_MANY_PLAYERS,
            message!("the table of the players of a track being born has no place for its player 0";
                     hint = "give `command.play.max_players` at least one player for the track"),
        )
    }

    /// The world refused what the birth asked.
    pub(super) fn of_world(error: &EcsError) -> FrameError {
        EngineError::new(
            error.code(),
            message!(
                "a world being born refused it: {error}",
                error = error.to_string()
            ),
        )
    }
}
