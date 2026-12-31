//! The game action of the example played from end to end in the host of the game
//! (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/008-commandes-les-commandes-de-jeu-une-estamp.md` §3.16 and §13, `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` `012-ecarts-risques-et-questions.md` A72): the world of
//! the main track has its table of players and its player 0 from its opening, so `demo.move`,
//! called by a person at the interface, bound by default to the local player 0 of the main track,
//! is played at the boundary of a step and gives a mover its velocity, never refused as from an
//! unknown player. A module of the tests notes a mover of the swarm at its service; the module of
//! the tests that holds the registry calls the action on it, then waits for its answer.

mod common;

use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};

use p1_simulation::world_demo;
use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::{EngineError, HostKind, HostSet, ModuleName, Nanos};
use t3dd_command::test_support::KeptAnswers;
use t3dd_command::{CallRequest, CallTicket, Envelope, InvocationId, Registry, Status};
use t3dd_ecs::EntityHandle;
use t3dd_ecs::change::WorldVersion;
use t3dd_ecs::query::QueryState;
use t3dd_module::{
    ModuleDefinition, PrepareContext, PreparedModule, PresentModule, RunningModule, ServiceContext,
};

use self::common::{
    Folder, PASSED, Served, ask_stop, nothing_at_stop, person, present, run_to_its_stop, started,
};

/// Fixed (test): the services the test waits for a mover, then for the answer of the action,
/// before it gives up and asks the stop.
const GIVE_UP_AFTER: u32 = 600;

/// The first mover the watch saw, once it saw one.
static MOVER: Mutex<Option<EntityHandle>> = Mutex::new(None);

/// The first refusal the watch met, if any: the test fails on it.
static WATCH_REFUSED: Mutex<Option<String>> = Mutex::new(None);

/// The watch of the swarm: a module of the tests served at each lot, which notes the first mover
/// of the world.
struct Watch;

impl ModuleDefinition for Watch {
    t3dd_module::declares_nothing!();

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        context.opener().request_service();
        Ok(Box::new(Watching(None)))
    }
}

/// The watch, installed: its query of the movers, once made.
struct Watching(Option<QueryState<&'static world_demo::Lifespan>>);

impl PreparedModule for Watching {
    t3dd_module::installs_as_is!();
}

impl RunningModule for Watching {
    t3dd_module::trims_nothing!();
    t3dd_module::stops_nothing!();

    fn serve(&mut self, ctx: &mut ServiceContext<'_>) {
        if MOVER.locked().is_some() {
            return;
        }
        if self.0.is_none() {
            match QueryState::new(ctx.world.types()) {
                Ok(state) => self.0 = Some(state),
                Err(refused) => {
                    *WATCH_REFUSED.locked() = Some(refused.to_string());
                    return;
                }
            }
        }
        let Some(state) = self.0.as_mut() else {
            return;
        };
        let mut first = None;
        let seen = ctx
            .world
            .query(state, WorldVersion(0))
            .and_then(|mut query| {
                query.for_each_chunk(|view| {
                    first = first.or_else(|| view.entities().first().copied());
                })
            });
        match seen {
            Ok(()) => *MOVER.locked() = first,
            Err(refused) => *WATCH_REFUSED.locked() = Some(refused.to_string()),
        }
    }

    fn service_due(&self) -> Option<Nanos> {
        Some(PASSED)
    }
}

/// The watch.
static WATCH: Watch = Watch;

/// Its entry.
static WATCH_ENTRY: PresentModule = PresentModule::new(
    ModuleName("watch"),
    &[],
    HostSet::of(&[HostKind::Game]),
    &WATCH,
);

/// The services of the module of the tests so far.
static SERVICES: AtomicU32 = AtomicU32::new(0);

/// The call of `demo.move`, once made: its invocation, and the answers taken on the way.
static CALLED: Mutex<Option<(InvocationId, KeptAnswers)>> = Mutex::new(None);

/// The answer to `demo.move`: its status and its code of error, if any.
static ANSWERED: Mutex<Option<(Status, Option<String>)>> = Mutex::new(None);

/// Notes the answer `envelope` to `demo.move`, then asks the stop.
fn note_answer(commands: &Registry, envelope: &Envelope) {
    *ANSWERED.locked() = Some((
        envelope.status,
        envelope.error_code().map(|code| code.as_str().to_owned()),
    ));
    ask_stop(commands);
}

/// At each service: once the watch saw a mover, calls `demo.move` on it; then takes its answer
/// once it came out, and asks the stop; gives up after `GIVE_UP_AFTER` services.
fn play(commands: &Registry) {
    let service = SERVICES.fetch_add(1, Ordering::Relaxed);
    if service >= GIVE_UP_AFTER {
        return ask_stop(commands);
    }
    let mut called = CALLED.locked();
    if let Some((invocation, kept)) = called.as_mut() {
        if let Some(envelope) = kept.take(commands, *invocation) {
            note_answer(commands, &envelope);
        }
        return;
    }
    let Some(mover) = *MOVER.locked() else {
        return;
    };
    let args = format!(r#"{{"entity": "{mover}", "metres_per_second": [0.0, 5.0, 0.0]}}"#);
    match commands.call(&mut person(), CallRequest::json("demo.move", &args)) {
        CallTicket::Queued(invocation) => *called = Some((invocation, KeptAnswers::default())),
        CallTicket::Ready(envelope) => note_answer(commands, &envelope),
    }
}

/// The module of the tests, which plays the action.
static SERVED: Served = Served(play, nothing_at_stop);

/// Its entry.
static ENTRY: PresentModule = present(&SERVED);

/// The module of the game.
static GAME: PresentModule = PresentModule::new(
    world_demo::MODULE_NAME,
    &[],
    HostSet::of(&[HostKind::Game]),
    &world_demo::MODULE,
);

/// The modules of the engine of the test: the game's, the watch, then the module of the tests.
static PRESENT: [&PresentModule; 3] = [&GAME, &WATCH_ENTRY, &ENTRY];

#[test]
fn demo_move_is_played_by_player_zero_of_the_main_track() {
    let folder = Folder::new();
    // The longest span of a mover (`demo.lifespan_steps` at its bound), so that the mover the
    // action names still lives when its step plays it.
    let lifespan = format!(
        "--set=demo.lifespan_steps={}",
        world_demo::LIFESPAN_STEPS_MOST
    );
    let (engine, commands) = started(&folder, &PRESENT, &[&lifespan]);
    drop(commands);
    run_to_its_stop(engine);
    if let Some(refused) = WATCH_REFUSED.locked().take() {
        panic!("the watch could not see the movers: {refused}");
    }
    let (status, code) = ANSWERED
        .locked()
        .take()
        .unwrap_or_else(|| panic!("demo.move was never answered"));
    assert_eq!(code, None, "demo.move is refused");
    assert_eq!(status, Status::Done);
}
