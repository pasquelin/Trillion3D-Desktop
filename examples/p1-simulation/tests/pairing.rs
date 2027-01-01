//! The role `local_pair` from end to end in the host of the game
//! (`docs/specs/P1-coeur-du-moteur/094-boucle-d-image-retour-en-arriere/001-boucle-d-image-retour-en-arriere.md`):
//! the program starts with two worlds, the authority born beside the main track and the main track
//! its mirror; the module of the game is installed once, and each world makes the rules of the swarm
//! itself. Paused on a common step then resumed, the pair plays on: the resume compares the two
//! worlds and refuses two that differ. `frame.pairing.destroy` then leaves the main track alone.
//!
//! The same game played in one world, then in a pair
//! (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/011-plan-de-tests-et-mesures.md`): two local
//! players, their actions dated, births, deaths and draws, over 1 000 steps. Every 100 steps, the
//! world alone, the authority and its mirror have the same fingerprints.
//!
//! A module whose systems of simulation read a resource of the session refuses the pair, and a pair
//! whose worlds differ by a resource of the simulation does not play again.
//!
//! The settings of simulation changed while a pair plays reach both worlds at one step, and only
//! the authority decides them.

#![cfg(feature = "multiplayer-test")]

mod common;

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use p1_simulation::world_demo::{self, DemoRules, Lifespan, OutputLook};
use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::{EngineError, HostKind, HostSet, ModuleName, TickIndex};
use t3dd_collections::{ContentHash, name_head};
use t3dd_command::test_support::Heard;
use t3dd_command::{
    CallRequest, CallSource, CallTicket, DateTarget, Grants, Registry, Script, ScriptRun, Status,
};
use t3dd_ecs::change::WorldVersion;
use t3dd_ecs::query::QueryState;
use t3dd_ecs::spatial::Placement;
use t3dd_ecs::{
    Component, ComponentFilter, EcsError, EntityHandle, IdentityKeys, ResourceRead, SystemDecl,
    World, WorldSeed, system,
};
use t3dd_engine::Engine;
use t3dd_frame::clock::SimClock;
use t3dd_module::{
    ModuleDeclarations, ModuleDefinition, PrepareContext, PreparedModule, PresentModule,
    RunningModule,
};

use self::common::{
    Folder, Served, answer, ask_stop, nothing_at_stop, present, run_to_its_stop, started,
};

/// Held by each test that runs an engine: what the modules of the tests keep is one per process.
static ENGINES: Mutex<()> = Mutex::new(());

/// Fixed (test): how often the hand of the host looks at a run.
const HAND_PERIOD: Duration = Duration::from_millis(1);

/// Fixed (test): how long a run may last before the hand gives up, which its test sees.
const RUN_DEADLINE: Duration = Duration::from_secs(120);

/// Ends the run of an engine whatever becomes of its hand, a test that fails in it included: the
/// track resumed, should it stand paused, then the stop asked.
struct EndsTheRun(Arc<Registry>);

impl Drop for EndsTheRun {
    fn drop(&mut self) {
        let _resumed = answer(&self.0, "frame.resume", "{}");
        ask_stop(&self.0);
    }
}

/// Runs `engine` to its stop under the hand of the host, a thread that calls `look` until it says the
/// run is over: while the main track stands paused no lot of service runs.
fn run_under_a_hand(engine: Engine, commands: Arc<Registry>, look: fn(&Registry) -> bool) {
    let stopped = Arc::new(AtomicBool::new(false));
    let hand = std::thread::spawn({
        let stopped = Arc::clone(&stopped);
        move || {
            let ends = EndsTheRun(commands);
            let limit = Instant::now() + RUN_DEADLINE;
            while !stopped.load(Ordering::Acquire) && Instant::now() < limit && !look(&ends.0) {
                std::thread::sleep(HAND_PERIOD);
            }
        }
    });
    run_to_its_stop(engine);
    stopped.store(true, Ordering::Release);
    if let Err(failed) = hand.join() {
        std::panic::resume_unwind(failed);
    }
}

/// A module of the tests that only lends the registry of commands.
fn nothing_at_service(_commands: &Registry) {}

static IDLE: Served = Served(nothing_at_service, nothing_at_stop);

static IDLE_ENTRY: PresentModule = present(&IDLE);

/// Fixed (test): the steps the pair plays before its pause, and again after its resume.
const PLAYED: u64 = 30;

/// Where the test is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Phase {
    /// The pair forms and plays.
    Plays,
    /// Its pause was asked: both worlds stop on one step.
    Pauses,
    /// Its resume was asked from this step: the worlds were compared.
    Resumes(u64),
    /// Its end was asked.
    Ends,
    /// The main track plays alone.
    Alone,
}

static PHASE: Mutex<Phase> = Mutex::new(Phase::Plays);

/// What `frame.pairing.status` answers.
fn pairs(commands: &Registry) -> Vec<serde_json::Value> {
    let said = answer(commands, "frame.pairing.status", "{}")
        .unwrap_or_else(|| panic!("the status is read at once"));
    said["result"]["pairs"]
        .as_array()
        .unwrap_or_else(|| panic!("the pairs: {said}"))
        .clone()
}

/// The count `name` of what a command answered: 64 bits travel as a text, which every reader of JSON
/// keeps whole.
fn count(said: &serde_json::Value, name: &str) -> u64 {
    said[name]
        .as_str()
        .and_then(|text| text.parse().ok())
        .unwrap_or_else(|| panic!("the count {name}: {said}"))
}

/// Whether both tracks of the pair say `value` of `field` (`frame.track.list`).
fn both_say(commands: &Registry, field: &str, value: &str) -> bool {
    let said = answer(commands, "frame.track.list", "{}")
        .unwrap_or_else(|| panic!("the tracks are read at once"));
    let tracks = said["result"]["tracks"]
        .as_array()
        .unwrap_or_else(|| panic!("the tracks: {said}"));
    assert_eq!(tracks.len(), 2, "{said}");
    tracks.iter().all(|track| track[field] == value)
}

/// Calls `name`, which must not be refused.
fn asked(commands: &Registry, name: &str, args: &str) {
    if let Some(said) = answer(commands, name, args) {
        assert_eq!(said["status"], "done", "{name}: {said}");
    }
}

/// One phase at a time, at each look; whether the last one came.
fn play(commands: &Registry) -> bool {
    let pairs = pairs(commands);
    let mut phase = PHASE.locked();
    let Some(pair) = pairs.first() else {
        if *phase == Phase::Ends {
            *phase = Phase::Alone;
        }
        return *phase == Phase::Alone;
    };
    assert_eq!(pair["mirror"], 0, "the main track is the mirror: {pair}");
    assert_eq!(count(pair, "differing"), 0, "{pair}");
    let [authority, mirror] = ["authority_tick", "mirror_tick"].map(|side| count(pair, side));
    match *phase {
        Phase::Plays if authority >= PLAYED => {
            let compared = &pair["compared"];
            assert!(count(compared, "tick") > 0, "compared: {pair}");
            assert_eq!(compared["parted"], serde_json::json!([]), "{pair}");
            asked(commands, "frame.pause", "{}");
            *phase = Phase::Pauses;
        }
        Phase::Pauses if authority == mirror && both_say(commands, "state", "paused") => {
            asked(commands, "frame.resume", "{}");
            *phase = Phase::Resumes(authority);
        }
        Phase::Resumes(from) if authority >= from + PLAYED => {
            asked(commands, "frame.pairing.destroy", r#"{"pair": 0}"#);
            *phase = Phase::Ends;
        }
        _ => {}
    }
    false
}

static GAME: PresentModule = PresentModule::new(
    world_demo::MODULE_NAME,
    &[],
    HostSet::of(&[HostKind::Game]),
    &world_demo::MODULE,
);

static PRESENT: [&PresentModule; 2] = [&GAME, &IDLE_ENTRY];

#[test]
fn local_pair_role_starts_a_pair() {
    let _alone = ENGINES.locked();
    let folder = Folder::new();
    let (engine, commands) = started(
        &folder,
        &PRESENT,
        &[
            "--set=engine.role=local_pair",
            "--set=frame.pairing.compare=true",
        ],
    );
    run_under_a_hand(engine, commands, play);
    assert_eq!(
        *PHASE.locked(),
        Phase::Alone,
        "the pair formed, played, paused, played on and ended"
    );
}

/// Fixed (test): the steps of the game compared, the count of the plan of tests.
const STEPS: u64 = 1000;

/// Fixed (test): the steps between two fingerprints, the interval of the plan of tests.
const PRINT_EVERY: u64 = 100;

/// Fixed (test): the step whose systems ask for the second player.
const SECOND_PLAYER_AT: u64 = 60;

/// Fixed (test): the first step whose systems give an action, past the birth of the second player
/// in both worlds of a pair.
const ACTIONS_FROM: u64 = 150;

/// Fixed (test): the steps between two actions, no divisor of the interval of the fingerprints.
const ACTION_EVERY: u64 = 7;

/// Fixed (test): the step every replay starts at, which the record counts its steps from: before the
/// first step an action aims at.
const REPLAYS_FROM: u64 = 100;

/// Fixed (test): how far ahead an action is dated: past every step a lot in flight may play.
const DATED_AHEAD: u64 = 30;

/// Fixed (test): the first number of the sources of the two players, one each.
const FIRST_SOURCE: u32 = 70;

/// Fixed (test): the source of the writes of the settings, neither of the players.
const AUTHOR_SOURCE: u32 = FIRST_SOURCE + 2;

/// Fixed (test): what is written while the pair plays, and at which step of the main world: twice a
/// value of every world, then one of the authority alone, the first track born; the last two aim at a
/// value the other world decides.
const WRITES: [(u64, &str); 5] = [
    (203, r#"{"name": "demo.spawn_per_step", "value": "24"}"#),
    (311, r#"{"name": "demo.speed_m_per_s", "value": "5"}"#),
    (417, r#"{"name": "demo.lifespan_steps@1", "value": "90"}"#),
    (523, r#"{"name": "demo.spawn_per_step@0", "value": "3"}"#),
    (601, r#"{"name": "frame.time_scale@1", "value": "2"}"#),
];

/// The fingerprint of each type and of each resource of the simulation of a world, by name.
type WorldPrint = Vec<(&'static str, ContentHash)>;

/// The game being played: what it gives and what it saw.
struct Game {
    registry: Arc<Registry>,
    /// The two sources of the actions of the main world: two players, or one.
    players: [CallSource; 2],
    /// Whether both act for the first player.
    shared: bool,
    /// The lines of a script of the actions given, in their order.
    record: Vec<String>,
    /// The replays of such a record, in place of the sources.
    replays: Vec<ScriptRun>,
    /// The actions given, and those answered as done at their step.
    given: u32,
    played: u32,
    /// The prints, by the step they were taken at: first of the main world, then of the other.
    prints: [BTreeMap<u64, WorldPrint>; 2],
    /// The seed of the main world, then of the other.
    seeds: [Option<WorldSeed>; 2],
    /// What went wrong first.
    refused: Option<String>,
    /// Whose writes change the settings while the game plays, if they do, and the error of each
    /// answered, if any.
    author: Option<(CallSource, Vec<Option<String>>)>,
    /// The rules of each world at the last step compared.
    rules: [Option<DemoRules>; 2],
}

/// The game going on, if one is.
static GAME_RUN: Mutex<Option<Game>> = Mutex::new(None);

/// What a world is, type by type, what is not of the simulation left out.
fn print_of(world: &World) -> Result<WorldPrint, EcsError> {
    let types = world.types();
    let mut out = vec![("", ContentHash::of(&[])); types.len()];
    let written =
        world.fingerprint_components(&ComponentFilter::All, IdentityKeys::Layout, &mut out)?;
    out.truncate(written.written);
    out.retain(|(name, _)| {
        types
            .type_by_name(name)
            .and_then(|key| types.decl(key))
            .is_ok_and(|decl| !decl.cosmetic)
    });
    world.fingerprint_resources(&mut out)?;
    Ok(out)
}

/// A mover of `world` that still lives at the step `tick`: the same in two worlds that are equal.
fn mover_alive_at(world: &mut World, tick: u64) -> Result<Option<EntityHandle>, EcsError> {
    let mut state = QueryState::<&Lifespan>::new(world.types())?;
    let mut found = None;
    world
        .query(&mut state, WorldVersion(0))?
        .for_each_chunk(|view| {
            for ((_, mover), span) in view.rows().zip(view.split()) {
                if found.is_none() && span.ends_at_tick > tick {
                    found = Some(mover);
                }
            }
        })?;
    Ok(found)
}

/// Fixed (test): the seed of the session of the games.
const SESSION_SEED: u64 = 42;

/// The head of the script of a record, of the seed of the session of the games.
const RECORD_HEAD: &str = r#"{"format": "t3dd.script.v1", "api_level": 0, "catalog": "", "modules": ["demo"], "seed": "000000000000002a", "next": 0}"#;

/// The script of the actions replayed.
static RECORD: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// A number of `registry` no source has.
fn source_number(registry: &Registry) -> u32 {
    registry
        .take_source_number()
        .unwrap_or_else(|| panic!("a number of source is left"))
}

impl Game {
    /// The game of `registry`, nothing given yet.
    fn new(registry: Arc<Registry>) -> Self {
        let players = [FIRST_SOURCE, FIRST_SOURCE + 1].map(|number| {
            let mut source = CallSource::interface(number);
            source.set_grants(Grants::interface().grant_all());
            source
        });
        Self {
            registry,
            players,
            shared: false,
            record: Vec::new(),
            replays: Vec::new(),
            given: 0,
            played: 0,
            prints: [BTreeMap::new(), BTreeMap::new()],
            seeds: [None; 2],
            refused: None,
            author: None,
            rules: [None; 2],
        }
    }

    /// The same, both sources for the first player: the interface, and a script.
    fn shared(registry: Arc<Registry>) -> Self {
        let script = CallSource::replay(source_number(&registry), Grants::interface().grant_all());
        let mut game = Self::new(registry);
        // The sources of one player in one step apply in their order, a script after the interface:
        // the record, in the order given, is then in the order applied.
        assert!(game.players[0].id() < script.id());
        game.players[1] = script;
        game.shared = true;
        game
    }

    /// The same, played by two replays at once of the actions of `RECORD`.
    fn replayed(registry: Arc<Registry>) -> Self {
        let text = RECORD.locked().join("\n");
        let replays = [(); 2].map(|()| {
            let script = Script::parse(&text)
                .unwrap_or_else(|error| panic!("the record reads as a script: {error}"));
            let grants = Grants::interface().grant_all();
            ScriptRun::new(script, source_number(&registry), grants, true)
        });
        Self {
            replays: replays.into(),
            ..Self::new(registry)
        }
    }

    /// The same, whose settings are written while it plays (`WRITES`).
    fn written(registry: Arc<Registry>) -> Self {
        let mut source = CallSource::interface(AUTHOR_SOURCE);
        source.set_grants(Grants::interface().grant_all());
        Self {
            author: Some((source, Vec::new())),
            ..Self::new(registry)
        }
    }

    /// Notes the first thing that went wrong.
    fn refuse(&mut self, said: String) {
        self.refused.get_or_insert(said);
    }

    /// The step `tick` played by `world`, the main one or the other.
    fn at_step(&mut self, world: &mut World, tick: u64, main: bool) -> Result<(), EcsError> {
        if tick > 0 && tick.is_multiple_of(PRINT_EVERY) && tick <= STEPS {
            self.prints[usize::from(!main)].insert(tick, print_of(world)?);
        }
        if tick == STEPS {
            self.rules[usize::from(!main)] = Some(*world.resource::<DemoRules>()?);
            self.seeds[usize::from(!main)] = Some(*world.resource::<WorldSeed>()?);
        }
        if main {
            self.answers();
            self.write(tick);
            if self.replays.is_empty() {
                self.give(world, tick)?;
            }
            for replay in &mut self.replays {
                let next = replay.step_now(&self.registry).max(TickIndex(REPLAYS_FROM));
                replay.at_step(next);
                // The record holds no checkpoint.
                while replay.submit_due(&self.registry, next).is_some() {}
            }
        }
        Ok(())
    }

    /// Takes the answers of the actions given: each done, at the step it aimed at.
    fn answers(&mut self) {
        while let Some(said) = self.registry.take_outbound() {
            if let Some((source, answered)) = &mut self.author
                && source.id() == said.invocation.source
            {
                answered.push(said.error.map(|error| error.0.code.to_string()));
                continue;
            }
            for replay in &mut self.replays {
                replay.collect(&self.registry, &said);
            }
            // An action of a player: no other call has its stamp.
            if said.stamp.is_none() {
                continue;
            }
            if said.status == Status::Done && said.late_by == 0 {
                self.played += 1;
            } else {
                self.refuse(format!("{said:?}"));
            }
        }
    }

    /// Writes what the settings take at the step `tick`, if they are written.
    fn write(&mut self, tick: u64) {
        let Some((source, _)) = &mut self.author else {
            return;
        };
        for (_, args) in WRITES.iter().filter(|(at, _)| *at == tick) {
            let asked = self
                .registry
                .call(source, CallRequest::json("setting.set", args));
            if let CallTicket::Ready(said) = asked {
                self.refused.get_or_insert(format!("{args}: {said:?}"));
            }
        }
    }

    /// What the players do at the step `tick`, which a world equal to this one would do too.
    fn give(&mut self, world: &mut World, tick: u64) -> Result<(), EcsError> {
        if tick == SECOND_PLAYER_AT
            && !self.shared
            && let Some(said) = answer(&self.registry, "play.player.add", "{}")
        {
            self.refuse(format!("the second player waits for a boundary: {said}"));
        }
        if tick == ACTIONS_FROM && !self.shared {
            let binding = CallRequest::json("play.binding.set", r#"{"player": 1}"#);
            match self.registry.call(&mut self.players[1], binding) {
                CallTicket::Ready(said) if said.status == Status::Done => {}
                CallTicket::Ready(said) => {
                    self.refuse(format!("the second player is bound: {said:?}"));
                }
                CallTicket::Queued(_) => self.refuse("the binding waits".to_owned()),
            }
        }
        let at = tick + DATED_AHEAD;
        if !(ACTIONS_FROM..STEPS - DATED_AHEAD).contains(&tick)
            || !tick.is_multiple_of(ACTION_EVERY)
        {
            return Ok(());
        }
        let Some(mover) = mover_alive_at(world, at)? else {
            self.refuse(format!("no mover lives at the step {at}"));
            return Ok(());
        };
        for (player, speed) in [(0, 1.5), (1, -2.5)] {
            let args = format!(
                r#"{{"entity": "{mover}", "metres_per_second": [{speed}, 0.0, {}]}}"#,
                f64::from(self.given) * 0.25
            );
            self.record.push(format!(
                r#"{{"call": "demo.move", "args": {args}, "track": 0, "tick": {}}}"#,
                at - REPLAYS_FROM
            ));
            let action = CallRequest::json("demo.move", &args).at(DateTarget::Tick(TickIndex(at)));
            match self.registry.call(&mut self.players[player], action) {
                CallTicket::Queued(_) => self.given += 1,
                CallTicket::Ready(said) => self.refuse(format!("{said:?}")),
            }
        }
        Ok(())
    }

    /// Whether `worlds` worlds played every step compared.
    fn over(&self, worlds: usize) -> bool {
        self.refused.is_some()
            || self.prints[..worlds]
                .iter()
                .all(|taken| taken.contains_key(&STEPS))
    }
}

/// The players and the witness of each world, after the systems of the game. The world of the main
/// track is the one the module of the game placed its look at the output in.
#[system(
    module = "witness",
    exclusive,
    after = "demo.take_rules",
    after = "demo.spawn",
    after = "demo.advance",
    after = "demo.expire"
)]
fn watch_world(world: &mut World) -> Result<(), EcsError> {
    let tick = world.resource::<SimClock>()?.tick.0;
    let main = world.resource::<OutputLook>().is_ok();
    match GAME_RUN.locked().as_mut() {
        Some(game) => game.at_step(world, tick, main),
        None => Ok(()),
    }
}

/// A module of the tests: its one system.
struct OneSystem(&'static SystemDecl);

impl ModuleDefinition for OneSystem {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        let mut declared = ModuleDeclarations::new();
        declared.system(self.0);
        Ok(declared)
    }

    fn prepare(
        &self,
        _context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        Ok(Box::new(OneSystemInstalled))
    }
}

/// The module of one system, installed: it holds nothing.
struct OneSystemInstalled;

impl PreparedModule for OneSystemInstalled {
    t3dd_module::installs_as_is!();
}

impl RunningModule for OneSystemInstalled {
    t3dd_module::trims_nothing!();
    t3dd_module::stops_nothing!();
}

/// The witness: what it saw is in `GAME_RUN`.
static WITNESS: OneSystem = OneSystem(&WATCH_WORLD);

static WITNESS_ENTRY: PresentModule = PresentModule::new(
    ModuleName("witness"),
    &[],
    HostSet::of(&[HostKind::Game]),
    &WITNESS,
);

/// How many worlds the game going on plays in.
static WORLDS: AtomicU32 = AtomicU32::new(1);

/// At each service of a game compared: its stop, once every world played its steps. In a pair, no
/// action of the mirror came late to the authority.
fn end_game(commands: &Registry) {
    let worlds = WORLDS.load(Ordering::Relaxed);
    let over = GAME_RUN
        .locked()
        .as_ref()
        .is_some_and(|game| game.over(usize::try_from(worlds).unwrap_or(1)));
    if !over {
        return;
    }
    if worlds > 1 {
        let pairs = pairs(commands);
        assert_eq!(pairs.len(), 1, "{pairs:?}");
        assert_eq!(count(&pairs[0], "late"), 0, "{pairs:?}");
        assert_eq!(count(&pairs[0], "differing"), 0, "{pairs:?}");
        assert!(count(&pairs[0], "copied") > 0, "{pairs:?}");
    }
    ask_stop(commands);
}

static GAME_SERVED: Served = Served(end_game, nothing_at_stop);

static GAME_SERVED_ENTRY: PresentModule = present(&GAME_SERVED);

static GAME_PRESENT: [&PresentModule; 3] = [&GAME, &WITNESS_ENTRY, &GAME_SERVED_ENTRY];

/// Plays the game `make` makes in `worlds` worlds, under `role`: what it saw.
fn play_game(worlds: u32, role: &str, make: fn(Arc<Registry>) -> Game) -> Game {
    play_game_with(worlds, role, make, &[], &[])
}

/// `play_game`, the settings `set` written too, and the topics `heard` listened to all along.
fn play_game_with(
    worlds: u32,
    role: &str,
    make: fn(Arc<Registry>) -> Game,
    set: &[&str],
    heard: &[&str],
) -> Game {
    WORLDS.store(worlds, Ordering::Relaxed);
    let folder = Folder::new();
    let (role, seed) = (
        format!("--set=engine.role={role}"),
        format!("--set=id.session_seed={SESSION_SEED}"),
    );
    let mut args = vec![&*role, &*seed, "--set=frame.idle.sleep=false"];
    args.extend(set);
    let (engine, commands) = started(&folder, &GAME_PRESENT, &args);
    let _heard = (!heard.is_empty()).then(|| {
        Heard::sorted_by_the_host(&commands, heard).unwrap_or_else(|said| panic!("{said}"))
    });
    *GAME_RUN.locked() = Some(make(Arc::clone(&commands)));
    // The game ends itself: the hand only bounds it.
    run_under_a_hand(engine, commands, |_| false);
    GAME_RUN
        .locked()
        .take()
        .unwrap_or_else(|| panic!("the game was played"))
}

/// The same game gives the same world alone and in a pair, in the authority and in the mirror.
/// Faults caught: an action copied one step late, a draw or a resource of the simulation that is not
/// the same in both worlds, a system missing from the world of the authority, a world whose seed is
/// not that of the session.
#[test]
fn solo_matches_paired() {
    let _alone = ENGINES.locked();
    let solo = play_game(1, "solo", Game::new);
    let pair = play_game(2, "local_pair", Game::new);
    for (name, game) in [("solo", &solo), ("paired", &pair)] {
        assert_eq!(game.refused, None, "{name}");
        assert!(game.given > 0, "{name}: the players played");
        assert_eq!(game.played, game.given, "{name}: every action at its step");
    }
    let seed = Some(WorldSeed([0, SESSION_SEED]));
    assert_eq!(solo.seeds, [seed, None], "of the session, the first world");
    assert_eq!(
        pair.seeds, [seed; 2],
        "the authority has the seed of its mirror"
    );
    let [solo, _] = solo.prints;
    let [mirror, authority] = pair.prints;
    let taken: Vec<u64> = solo.keys().copied().collect();
    let wanted: Vec<u64> = (1..=STEPS / PRINT_EVERY)
        .map(|rank| rank * PRINT_EVERY)
        .collect();
    assert_eq!(taken, wanted, "the world alone, each interval");
    for (tick, print) in &solo {
        assert!(!print.is_empty());
        assert_eq!(Some(print), mirror.get(tick), "the mirror at {tick}");
        assert_eq!(Some(print), authority.get(tick), "the authority at {tick}");
    }
}

/// What is turned on to look at a game: the journal whole, the time of each step, the check of the
/// sleep and the comparison of the pair.
const TOOLS: [&str; 5] = [
    "--set=journal.level.frame=trace",
    "--set=journal.level.task=trace",
    "--set=frame.history.step_times=true",
    "--set=frame.idle.verify=true",
    "--set=frame.pairing.compare=true",
];

/// The same pair played with every tool of debugging on, and somebody who listens to each step, then
/// with none: the same worlds. Fault caught: a tool that writes what the simulation reads.
#[test]
fn debug_tools_change_nothing() {
    let _alone = ENGINES.locked();
    let bare = play_game(2, "local_pair", Game::new);
    let looked_at = play_game_with(2, "local_pair", Game::new, &TOOLS, &["frame.tick"]);
    for (name, game) in [("bare", &bare), ("looked at", &looked_at)] {
        assert_eq!(game.refused, None, "{name}");
        assert!(
            game.given > 0 && game.played == game.given,
            "{name}: the players played"
        );
    }
    assert!(bare.prints[0].contains_key(&STEPS));
    assert_eq!(bare.prints, looked_at.prints);
}

/// One player acted for by the interface and by a script in the same steps of a pair: each action
/// applies in both worlds, in one order. The record of the game, replayed twice at once in a new pair,
/// gives the same worlds: neither replay is taken for a duplicate of the other. Fault caught:
/// the actions of one of the two sources that the authority does not play.
#[test]
fn script_and_ui_same_player_in_pair() {
    let _alone = ENGINES.locked();
    let game = play_game(2, "local_pair", Game::shared);
    *RECORD.locked() = [RECORD_HEAD.to_owned()]
        .into_iter()
        .chain(game.record.iter().cloned())
        .collect();
    let again = play_game(2, "local_pair", Game::replayed);
    for (name, game) in [("played", &game), ("replayed", &again)] {
        assert_eq!(game.refused, None, "{name}");
        let [mirror, authority] = &game.prints;
        assert_eq!(mirror, authority, "{name}");
    }
    assert!(game.given > 0);
    assert_eq!(game.played, game.given, "every action at its step");
    assert_eq!(again.played, 2 * game.given, "each replay gave each action");
    assert_eq!(game.prints, again.prints);
}

/// The settings of simulation written while the pair plays change both worlds at the same step: their
/// prints stay equal, and both end with the rules written. A world takes no write of a value the other
/// decides. Faults caught: a version each track applies at the first step it has not begun, apart by
/// the lead of the mirror; a setting aimed at the authority alone that parts the worlds; a write to
/// the mirror taken.
#[test]
fn settings_change_at_one_step_in_a_pair() {
    let _alone = ENGINES.locked();
    let game = play_game(2, "local_pair", Game::written);
    assert_eq!(game.refused, None);
    let imposed = Some("setting.imposed_by_authority".to_owned());
    let answered = game.author.map(|(_, answered)| answered);
    assert_eq!(
        answered,
        Some(vec![None, None, None, imposed.clone(), imposed])
    );
    let [mirror, authority] = game.prints;
    for (tick, print) in &mirror {
        assert_eq!(Some(print), authority.get(tick), "at {tick}");
    }
    let written = Some(DemoRules {
        spawn_per_step: 24,
        lifespan_steps: 90,
        speed_m_per_s: 5.0,
    });
    assert_eq!(game.rules, [written; 2]);
}

/// A system of the simulation that reads what the module of the game placed in the session.
#[system(module = "reader", predicted)]
fn read_look(_look: ResourceRead<'_, OutputLook>) {}

static READER: OneSystem = OneSystem(&READ_LOOK);

static READER_ENTRY: PresentModule = PresentModule::new(
    ModuleName("reader"),
    &[world_demo::MODULE_NAME.0],
    HostSet::of(&[HostKind::Game]),
    &READER,
);

/// The ends of the births of pairs, heard by the hand of the host.
static BIRTHS: Mutex<Option<Heard>> = Mutex::new(None);

/// The payload of the birth of the pair, once told.
static TOLD: Mutex<Option<[u64; 6]>> = Mutex::new(None);

/// The end of the birth of a pair to be refused, once told; whether it was.
fn hear_birth(commands: &Registry) -> bool {
    let mut heard = BIRTHS.locked();
    let Some(heard) = heard.as_mut() else {
        panic!("the births are heard from the start");
    };
    let told = heard.all(commands, 1);
    let Some((_, payload)) = told.first() else {
        return false;
    };
    *TOLD.locked() = Some(*payload);
    assert!(pairs(commands).is_empty(), "no pair is formed");
    true
}

static READER_PRESENT: [&PresentModule; 3] = [&GAME, &READER_ENTRY, &IDLE_ENTRY];

/// A system of the simulation that reads a resource of the session refuses the pair, whose event
/// says it: the world of the authority holds no such resource. Fault caught: the system left out of
/// the authority without a word, or run there to fail at its first step.
#[test]
fn a_pair_is_refused_for_a_resource_of_the_session() {
    let _alone = ENGINES.locked();
    let folder = Folder::new();
    let (engine, commands) = started(&folder, &READER_PRESENT, &["--set=engine.role=local_pair"]);
    // No event is told where nobody listens; the birth is asked, and prepared once the engine runs.
    let heard = Heard::sorted_by_the_host(&commands, &["frame.pairing.created"])
        .unwrap_or_else(|said| panic!("{said}"));
    *BIRTHS.locked() = Some(heard);
    run_under_a_hand(engine, commands, hear_birth);
    let told = TOLD.locked().take();
    let refused = name_head("ecs.session_resource_in_simulation");
    assert_eq!(told.map(|words| words[3]), Some(refused), "{told:?}");
}

/// The world of the authority alone ends each step with other rules, a resource of the simulation.
#[system(module = "parting", exclusive, after = "demo.expire")]
fn part_rules(world: &mut World) -> Result<(), EcsError> {
    if world.resource::<OutputLook>().is_err() {
        world.resource_mut::<DemoRules>()?.spawn_per_step += 1;
    }
    Ok(())
}

static PARTING: OneSystem = OneSystem(&PART_RULES);

static PARTING_ENTRY: PresentModule = PresentModule::new(
    ModuleName("parting"),
    &[world_demo::MODULE_NAME.0],
    HostSet::of(&[HostKind::Game]),
    &PARTING,
);

/// Where the test of the worlds that differ is: its pause asked, then the step it asked to resume
/// from, then what was answered with the step of each world after.
#[derive(Clone, PartialEq, Eq, Debug)]
enum Parted {
    Plays,
    Pauses,
    Resumes(u64),
    Answered(String, [u64; 2], u64),
}

static PARTED: Mutex<Parted> = Mutex::new(Parted::Plays);

/// One phase at a time, at each look; whether the resume was answered.
fn part(commands: &Registry) -> bool {
    let pairs = pairs(commands);
    let Some(pair) = pairs.first() else {
        return false;
    };
    let [authority, mirror] = ["authority_tick", "mirror_tick"].map(|side| count(pair, side));
    let mut phase = PARTED.locked();
    match *phase {
        Parted::Plays if authority >= PLAYED => {
            asked(commands, "frame.pause", "{}");
            *phase = Parted::Pauses;
        }
        Parted::Pauses if both_say(commands, "state", "paused") => {
            asked(commands, "frame.resume", "{}");
            // Read anew: the steps read above may be those of before the pause.
            *phase = Parted::Resumes(count(&self::pairs(commands)[0], "authority_tick"));
        }
        Parted::Resumes(from) => {
            // The answers of the calls before come first.
            let resume = commands.find("frame.resume");
            let mut answers = std::iter::from_fn(|| commands.take_outbound());
            // The resume of a group is judged on the return of its lots: it is said to be under way
            // first.
            if let Some(said) =
                answers.find(|said| said.command == resume && said.status != Status::Pending)
            {
                let error = said
                    .error
                    .as_ref()
                    .map(|error| format!("{}: {error}", error.code().as_str()));
                *phase = Parted::Answered(error.unwrap_or_default(), [authority, mirror], from);
                return true;
            }
        }
        _ => {}
    }
    false
}

static PARTED_PRESENT: [&PresentModule; 3] = [&GAME, &PARTING_ENTRY, &IDLE_ENTRY];

/// A resource of the simulation that differs between the two worlds keeps the pair paused: the
/// resume is refused, and names the resource. Fault caught: a comparison of the components alone.
#[test]
fn a_pair_whose_resources_differ_does_not_resume() {
    let _alone = ENGINES.locked();
    let folder = Folder::new();
    let (engine, commands) = started(&folder, &PARTED_PRESENT, &["--set=engine.role=local_pair"]);
    run_under_a_hand(engine, commands, part);
    let Parted::Answered(said, steps, from) = PARTED.locked().clone() else {
        panic!("the resume was answered: {:?}", PARTED.locked());
    };
    assert!(said.contains("frame.pairing_out_of_step"), "{said}");
    assert!(said.contains("demo.rules"), "{said}");
    assert_eq!(steps, [from; 2], "no step played");
}

/// What the commands of the pairs answered in a program without a pair: each with its code.
static REACHED: Mutex<Vec<(&str, String)>> = Mutex::new(Vec::new());

/// At the first service, each command called once; then the answer of the one that waits for a
/// boundary, as every command that destroys.
fn reach(commands: &Registry) {
    let mut reached = REACHED.locked();
    if reached.is_empty() {
        for name in ["frame.pairing.status", "frame.pairing.create"] {
            let said = answer(commands, name, "{}")
                .unwrap_or_else(|| panic!("{name} answers without a boundary"));
            let code = said["error"]["code"].as_str().unwrap_or("done");
            reached.push((name, code.to_owned()));
        }
        let name = "frame.pairing.destroy";
        let waits = answer(commands, name, r#"{"pair": 0}"#);
        assert_eq!(waits, None, "{name}");
    } else if reached.len() == 2
        && let Some(said) = commands.take_outbound()
    {
        let code = said
            .error
            .map_or_else(|| "done".to_owned(), |error| error.0.code.to_string());
        reached.push(("frame.pairing.destroy", code));
        ask_stop(commands);
    }
}

static REACHES: Served = Served(reach, nothing_at_stop);

static REACHES_ENTRY: PresentModule = present(&REACHES);

static REACHED_PRESENT: [&PresentModule; 2] = [&GAME, &REACHES_ENTRY];

/// The commands of the pairs are in the registry of a program of the option, and say why they do
/// nothing where no pair is.
#[test]
fn pairing_commands_reachable() {
    let _alone = ENGINES.locked();
    let folder = Folder::new();
    let (engine, commands) = started(&folder, &REACHED_PRESENT, &[]);
    run_under_a_hand(engine, commands, |_| false);
    let reached = REACHED.locked().clone();
    let expected = [
        ("frame.pairing.status", "done"),
        ("frame.pairing.create", "frame.pairing_needs_fresh_track"),
        ("frame.pairing.destroy", "frame.pairing_unknown"),
    ]
    .map(|(name, code)| (name, code.to_owned()));
    assert_eq!(reached, expected);
}

/// Where the test of a new rate is: nothing written, then the steps of the authority when it was,
/// then its pause asked, then the step both resumed from, then over.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum NewRate {
    Plays,
    Waits(u64),
    Pauses,
    Resumes(u64),
    Taken,
}

static NEW_RATE: Mutex<NewRate> = Mutex::new(NewRate::Plays);

/// One phase at a time, at each look; whether the pair played on with its new rate.
fn change_rate(commands: &Registry) -> bool {
    let pairs = pairs(commands);
    let Some(pair) = pairs.first() else {
        return false;
    };
    let [authority, mirror] = ["authority_tick", "mirror_tick"].map(|side| count(pair, side));
    let mut phase = NEW_RATE.locked();
    match *phase {
        NewRate::Plays if authority >= PLAYED => {
            let rate = r#"{"name": "frame.sim.rate_hz", "value": "60"}"#;
            asked(commands, "setting.set", rate);
            *phase = NewRate::Waits(authority);
        }
        NewRate::Waits(from) if authority >= from + PLAYED => {
            assert!(both_say(commands, "rate", "120"), "no pause came");
            asked(commands, "frame.pause", "{}");
            *phase = NewRate::Pauses;
        }
        NewRate::Pauses if authority == mirror && both_say(commands, "rate", "60") => {
            asked(commands, "frame.resume", "{}");
            *phase = NewRate::Resumes(authority);
        }
        NewRate::Resumes(from) if authority >= from + PLAYED => {
            assert_eq!(count(pair, "differing"), 0, "{pair}");
            *phase = NewRate::Taken;
            return true;
        }
        _ => {}
    }
    false
}

/// A new rate waits while the pair plays, both worlds at the same rate, and both take it at the step
/// they pause at. Fault caught: a clock reloaded in one world steps before the other.
#[test]
fn a_new_rate_waits_for_the_pause_of_its_pair() {
    let _alone = ENGINES.locked();
    let folder = Folder::new();
    let (engine, commands) = started(&folder, &PRESENT, &["--set=engine.role=local_pair"]);
    run_under_a_hand(engine, commands, change_rate);
    assert_eq!(*NEW_RATE.locked(), NewRate::Taken);
}

/// Fixed (test): the step a game rewound from its start goes back to, and the one it is asked at, as
/// in the plan of tests.
const REWOUND_TO: u64 = 100;
const REWOUND_AT: u64 = 300;

/// What the main world was each time the step after `REWOUND_TO` opened.
static OPENED: Mutex<Vec<WorldPrint>> = Mutex::new(Vec::new());

/// The last step the rewound game opened.
static REWIND_STEP: AtomicU64 = AtomicU64::new(0);

/// The steps of a game to rewind, as each opens.
#[system(
    module = "rewound",
    exclusive,
    predicted,
    touches(),
    destroys_with(),
    before = "demo.take_rules",
    before = "demo.spawn",
    before = "demo.advance",
    before = "demo.expire"
)]
fn watch_opening(world: &mut World) -> Result<(), EcsError> {
    let tick = world.resource::<SimClock>()?.tick.0;
    REWIND_STEP.store(tick, Ordering::Relaxed);
    if tick == REWOUND_TO + 1 {
        let mut print = print_of(world)?;
        // A going back marks each placement as a jump until the next publication: the print of the
        // placements says it. Their places are in that of the placements in the world.
        print.retain(|(name, _)| *name != Placement::DECL.desc.stable_name);
        OPENED.locked().push(print);
    }
    Ok(())
}

static OPENINGS: OneSystem = OneSystem(&WATCH_OPENING);

static OPENINGS_ENTRY: PresentModule = PresentModule::new(
    ModuleName("rewound"),
    &[],
    HostSet::of(&[HostKind::Game]),
    &OPENINGS,
);

/// What `frame.rollback.restore` answered: its code, `done` if it did.
static REWOUND: Mutex<Option<String>> = Mutex::new(None);

/// Whether the one command of the rewound game was sent.
static REWIND_ASKED: AtomicBool = AtomicBool::new(false);

/// At each service of the rewound game: its one command at its step, then its stop once the step
/// after the one gone back to opened again, or once the command was refused.
fn rewind_game(commands: &Registry) {
    if REWIND_STEP.load(Ordering::Relaxed) >= REWOUND_AT
        && !REWIND_ASKED.swap(true, Ordering::Relaxed)
    {
        let args = format!(r#"{{"tick": "{REWOUND_TO}"}}"#);
        let said = answer(commands, "frame.rollback.restore", &args);
        assert_eq!(said, None, "it waits for a boundary");
    }
    if let Some(said) = commands.take_outbound() {
        let code = said
            .error
            .map_or_else(|| "done".to_owned(), |error| error.0.code.to_string());
        *REWOUND.locked() = Some(code);
    }
    let refused = REWOUND.locked().as_ref().is_some_and(|code| code != "done");
    if refused || OPENED.locked().len() > 1 {
        ask_stop(commands);
    }
}

static REWINDS: Served = Served(rewind_game, nothing_at_stop);

static REWINDS_ENTRY: PresentModule = present(&REWINDS);

static REWOUND_PRESENT: [&PresentModule; 3] = [&GAME, &OPENINGS_ENTRY, &REWINDS_ENTRY];

/// A game started with `frame.rewind.from_start` is rewound by one command, with no other before.
/// Faults caught: a main track born without its window, a window that begins after the first step, a
/// type of the simulation left as it was.
#[test]
fn rewind_from_start_needs_one_command() {
    let _alone = ENGINES.locked();
    let folder = Folder::new();
    let (engine, commands) = started(
        &folder,
        &REWOUND_PRESENT,
        &[
            "--set=frame.rewind.from_start=true",
            "--set=ecs.rollback.window_ticks=600",
            // A small swarm: the photos of its steps hold in the bound of the memory of any machine.
            "--set=demo.spawn_per_step=1",
            "--set=demo.lifespan_steps=60",
            "--set=frame.idle.sleep=false",
        ],
    );
    run_under_a_hand(engine, commands, |_| false);
    assert_eq!(REWOUND.locked().as_deref(), Some("done"));
    let opened = OPENED.locked();
    assert_eq!(opened.len(), 2, "the step opened again");
    assert!(!opened[0].is_empty());
    assert_eq!(opened[0], opened[1]);
}
