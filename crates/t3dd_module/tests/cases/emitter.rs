//! What a module emits its own topics through (docs/design/core.md §3.7, §4, §9): an emitter
//! made at its preparation for one topic its sets of commands declare, which emits on the main
//! track while the life it was made for lives, nothing once that life ended, and costs one load
//! more than the emission when nobody listens.

use std::sync::{Arc, Mutex, PoisonError};

use super::common::{
    DIRECTORY, Inert, Outcome, TRACK, closed, command_settings, host_facts, install_launch,
    prepared_host, present, scheduler, switch_and_serve, world,
};
use t3dd_base::{EngineError, ErrorCode, ModuleName};
use t3dd_command::{
    CommandSet, EVENT_PAYLOAD_WORDS, EventSorter, InvocationId, MAIN_TRACK, Registry,
    RegistryBuilder, SourceId, TopicDecl, TopicId,
};
use t3dd_module::commands::ModuleEventWords;
use t3dd_module::{
    ModuleDeclarations, ModuleDefinition, PrepareContext, PreparedModule, PresentModule,
    ServiceContext, TopicEmitter, codes,
};
use t3dd_reflect::Reflected;

/// The topic the emitting modules of the tests declare and emit.
static PLUGGED: TopicDecl = TopicDecl {
    name: "emits.plugged",
    summary: "A device of the tests was plugged in.",
    payload: <ModuleEventWords as Reflected>::TYPE_DESC,
};

/// The sets of commands of the emitting modules: one topic, no command.
static EMITS_SET: CommandSet = CommandSet {
    module: Some(ModuleName("emits")),
    commands: &[],
    topics: &[&PLUGGED],
};

/// The topic of another module.
static ELSEWHERE_PLUGGED: TopicDecl = TopicDecl {
    name: "elsewhere.plugged",
    summary: "A device of the tests was plugged in elsewhere.",
    payload: <ModuleEventWords as Reflected>::TYPE_DESC,
};

/// The set of commands of the other module.
static ELSEWHERE_SET: CommandSet = CommandSet {
    module: Some(ModuleName("elsewhere")),
    commands: &[],
    topics: &[&ELSEWHERE_PLUGGED],
};

/// The payload of the emissions of the tests: a number, the rest 0.
fn payload(number: u64) -> [u64; EVENT_PAYLOAD_WORDS] {
    let mut words = [0; EVENT_PAYLOAD_WORDS];
    words[0] = number;
    words
}

/// The frozen registry of the commands of the tests, with the sets of both modules.
fn registry() -> Outcome<Arc<Registry>> {
    let settings = command_settings();
    let mut builder = RegistryBuilder::new(DIRECTORY, &settings, host_facts());
    builder.add_set(&EMITS_SET)?;
    builder.add_set(&ELSEWHERE_SET)?;
    Ok(Arc::new(builder.freeze()?))
}

/// A listener of the topic the emitting modules declare.
struct Listener {
    topics: [TopicId; 1],
    sorter: EventSorter,
}

impl Listener {
    /// Subscribes to `emits.plugged` in `commands`, and takes its one sorter of events.
    fn of(commands: &Registry) -> Outcome<Self> {
        let topics = [commands
            .topic(PLUGGED.name)
            .ok_or("no topic emits.plugged")?];
        commands
            .subscribe(SourceId::live(1), &topics)
            .ok_or("the subscription was refused")?;
        let sorter = commands.event_sorter().ok_or("the sorter was taken")?;
        Ok(Self { topics, sorter })
    }

    /// The events heard so far: the first word of each payload, after checking that each was
    /// emitted on the main track, at step 0, for no invocation, with the payload of the tests.
    fn heard(&mut self, commands: &Registry) -> Vec<u64> {
        commands.sort_events(&mut self.sorter);
        let none = InvocationId::NONE;
        commands
            .read_events(&self.topics, 0, usize::from(u8::MAX))
            .events
            .iter()
            .map(|event| {
                assert_eq!(event.track, MAIN_TRACK.to_raw());
                assert_eq!(event.tick, 0);
                assert_eq!(event.invocation, (none.source.to_word(), none.seq));
                assert_eq!(event.payload, payload(event.payload[0]));
                event.payload[0]
            })
            .collect()
    }
}

/// A module that declares `emits.plugged` and keeps, in `kept`, the emitter its preparation
/// makes for each of its lives.
struct Emits {
    kept: &'static Mutex<Vec<TopicEmitter>>,
}

impl ModuleDefinition for Emits {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        let mut declared = ModuleDeclarations::new();
        declared.commands(&EMITS_SET);
        Ok(declared)
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        let emitter = context.emitter(PLUGGED.name)?;
        self.kept
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(emitter);
        Ok(Box::new(Inert))
    }
}

/// The emitter the preparation of the life `life` (counted from 0) left in `kept`.
fn emitter_of(kept: &Mutex<Vec<TopicEmitter>>, life: usize) -> Outcome<TopicEmitter> {
    kept.lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get(life)
        .cloned()
        .ok_or_else(|| format!("no emitter of the life {life}").into())
}

/// Clears what `kept` holds of a test, before its host is dropped.
fn clear(kept: &Mutex<Vec<TopicEmitter>>) {
    kept.lock().unwrap_or_else(PoisonError::into_inner).clear();
}

/// A value that may be shared between threads and cloned: what a module keeps its emitter in.
fn shared<T: Clone + Send + Sync>(_: &T) {}

static RUNNING_KEPT: Mutex<Vec<TopicEmitter>> = Mutex::new(Vec::new());
static RUNNING: Emits = Emits {
    kept: &RUNNING_KEPT,
};
static P_RUNNING: PresentModule = present("emits", &[], &RUNNING);

/// A module running emits its topic through the emitter its preparation made: the event is
/// heard, on the main track, at step 0 and for no invocation, with its payload.
#[test]
fn a_running_module_emits_its_topic() -> Outcome {
    let scheduler = scheduler()?;
    let commands = registry()?;
    let mut host = prepared_host(&[&P_RUNNING], true, &scheduler, &commands)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    install_launch(&mut host, &mut ctx)?;
    let mut listener = Listener::of(&commands)?;
    let emitter = emitter_of(&RUNNING_KEPT, 0)?;
    shared(&emitter);
    assert!(emitter.emit(payload(7)));
    assert!(emitter.clone().emit(payload(8)));
    assert_eq!(listener.heard(&commands), [7, 8]);
    drop(emitter);
    clear(&RUNNING_KEPT);
    scheduler.stop();
    drop(commands);
    assert!(closed(host), "the host kept its board");
    Ok(())
}

static DEAD_KEPT: Mutex<Vec<TopicEmitter>> = Mutex::new(Vec::new());
static DEAD: Emits = Emits { kept: &DEAD_KEPT };
static P_DEAD: PresentModule = present("emits", &[], &DEAD);

/// The emitter of a life that ended emits nothing and says so, before the module is switched on
/// again and after; the emitter of the next life emits.
#[test]
fn an_emitter_of_a_dead_life_emits_nothing() -> Outcome {
    let scheduler = scheduler()?;
    let commands = registry()?;
    let mut host = prepared_host(&[&P_DEAD], true, &scheduler, &commands)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    install_launch(&mut host, &mut ctx)?;
    let mut listener = Listener::of(&commands)?;
    let first = emitter_of(&DEAD_KEPT, 0)?;
    assert!(first.emit(payload(1)));
    switch_and_serve(&mut host, &mut ctx, "emits", false)?;
    assert!(!first.emit(payload(2)), "a stopped life emitted");
    switch_and_serve(&mut host, &mut ctx, "emits", true)?;
    let second = emitter_of(&DEAD_KEPT, 1)?;
    assert!(
        !first.emit(payload(3)),
        "a life before emitted in the next one"
    );
    assert!(second.emit(payload(4)));
    assert_eq!(listener.heard(&commands), [1, 4]);
    drop((first, second));
    clear(&DEAD_KEPT);
    scheduler.stop();
    drop(commands);
    assert!(closed(host), "the host kept its board");
    Ok(())
}

/// What the asker saw: the code refusing the topic of the other module, the code refusing a
/// topic no set declares, and whether its own topic was given.
type Asked = (Option<ErrorCode>, Option<ErrorCode>, bool);

static ASKED: Mutex<Option<Asked>> = Mutex::new(None);

/// A module that declares `emits.plugged` and asks emitters of the topic of another module, of
/// a topic no set declares, and of its own.
struct Asker;

impl ModuleDefinition for Asker {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        let mut declared = ModuleDeclarations::new();
        declared.commands(&EMITS_SET);
        Ok(declared)
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        let code = |asked: Result<TopicEmitter, EngineError>| asked.err().map(|error| error.code);
        let asked = (
            code(context.emitter(ELSEWHERE_PLUGGED.name)),
            code(context.emitter("emits.unplugged")),
            context.emitter(PLUGGED.name).is_ok(),
        );
        *ASKED.lock().unwrap_or_else(PoisonError::into_inner) = Some(asked);
        Ok(Box::new(Inert))
    }
}

/// The other module: it declares `elsewhere.plugged`.
struct Elsewhere;

impl ModuleDefinition for Elsewhere {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        let mut declared = ModuleDeclarations::new();
        declared.commands(&ELSEWHERE_SET);
        Ok(declared)
    }

    fn prepare(
        &self,
        _context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        Ok(Box::new(Inert))
    }
}

static ASKER: Asker = Asker;
static P_ASKER: PresentModule = present("emits", &[], &ASKER);
static ELSEWHERE: Elsewhere = Elsewhere;
static P_ELSEWHERE: PresentModule = present("elsewhere", &[], &ELSEWHERE);

/// A preparation is refused an emitter of a topic of another module, and of a topic no set
/// declares, by `module.topic_not_its_own`, the registry holding the first; it is given one of
/// its own.
#[test]
fn a_topic_of_another_module_is_refused() -> Outcome {
    let scheduler = scheduler()?;
    let commands = registry()?;
    let host = prepared_host(&[&P_ELSEWHERE, &P_ASKER], true, &scheduler, &commands)?;
    assert!(commands.topic(ELSEWHERE_PLUGGED.name).is_some());
    let asked = ASKED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take()
        .ok_or("the asker was never prepared")?;
    assert_eq!(
        asked,
        (
            Some(codes::TOPIC_NOT_ITS_OWN),
            Some(codes::TOPIC_NOT_ITS_OWN),
            true
        )
    );
    scheduler.stop();
    drop(commands);
    assert!(closed(host), "the host kept its board");
    Ok(())
}

static UNHEARD_KEPT: Mutex<Vec<TopicEmitter>> = Mutex::new(Vec::new());
static UNHEARD: Emits = Emits {
    kept: &UNHEARD_KEPT,
};
static P_UNHEARD: PresentModule = present("emits", &[], &UNHEARD);

/// Fixed (structure): the emissions the test of the cost makes.
const EMISSIONS: u64 = 1_000;

/// A module running emits a topic nobody listens to: a thousand emissions allocate nothing and
/// record nothing — the load of the life, then the load of the listeners.
#[test]
fn emitting_unheard_costs_one_load() -> Outcome {
    let scheduler = scheduler()?;
    let commands = registry()?;
    let mut host = prepared_host(&[&P_UNHEARD], true, &scheduler, &commands)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    install_launch(&mut host, &mut ctx)?;
    let emitter = emitter_of(&UNHEARD_KEPT, 0)?;
    let mut recorded = false;
    let counted = allocation_counter::measure(|| {
        for number in 0..EMISSIONS {
            recorded |= emitter.emit(payload(number));
        }
    });
    assert!(!recorded, "an emission nobody listens to was recorded");
    assert_eq!(counted.count_total, 0);
    drop(emitter);
    clear(&UNHEARD_KEPT);
    scheduler.stop();
    drop(commands);
    assert!(closed(host), "the host kept its board");
    Ok(())
}
