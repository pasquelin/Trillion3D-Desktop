//! What a module emits its own topics through (docs/design/core.md §3.7, §4, §9): an emitter
//! made at its preparation for one topic its sets of commands declare, which emits on the main
//! track while the life it was made for lives, nothing once that life ended, and allocates
//! nothing: when nobody listens, two atomic loads in all, the life then the listeners of the
//! topic.

use std::sync::{Arc, Mutex, PoisonError};
use t3dd_base::test_support::Outcome;

use super::common::{
    DIRECTORY, Heard, Inert, closed, command_settings, commands, host_facts, install_launch,
    prepared_host, present, scheduler, switch_and_serve, world,
};
use t3dd_base::{EngineError, ErrorCode, ModuleName, TrackId};
use t3dd_command::{
    CommandSet, EVENT_PAYLOAD_WORDS, InvocationId, Registry, RegistryBuilder, TopicDecl,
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

/// The events of `emits.plugged` that `heard` heard so far: the first word of each payload,
/// after checking that each was emitted on the main track, at step 0, for no invocation, with
/// the payload of the tests.
fn plugged(heard: &mut Heard, commands: &Registry) -> Outcome<Vec<u64>> {
    let said = heard.said(commands);
    let topic = commands
        .topic(PLUGGED.name)
        .ok_or("no topic emits.plugged")?;
    let records = commands.read_events(&[topic], 0, said.len() + 1).events;
    assert_eq!(records.len(), said.len());
    let none = InvocationId::NONE;
    for record in &records {
        assert_eq!(record.track, TrackId::MAIN.to_raw());
        assert_eq!(record.tick, 0);
        assert_eq!(record.invocation, (none.source.to_word(), none.seq));
    }
    Ok(said
        .iter()
        .map(|(_, words)| {
            assert_eq!(*words, payload(words[0]));
            words[0]
        })
        .collect())
}

/// A module that declares `emits.plugged` and keeps, in `kept`, the emitter its preparation
/// makes for each of its lives.
struct Emits {
    kept: &'static Mutex<Vec<TopicEmitter>>,
}

impl ModuleDefinition for Emits {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        super::common::declaring(|declared| {
            declared.commands(&EMITS_SET);
        })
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
/// heard, on the main track, at step 0 and for no invocation, with its payload. An emission
/// heard allocates nothing: the queue of the topic is made when it is listened to.
#[test]
fn a_running_module_emits_its_topic() -> Outcome {
    let scheduler = scheduler()?;
    let commands = registry()?;
    let mut host = prepared_host(&[&P_RUNNING], true, &scheduler, &commands)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    install_launch(&mut host, &mut ctx)?;
    let mut heard = Heard::of(&commands, &[PLUGGED.name])?;
    let emitter = emitter_of(&RUNNING_KEPT, 0)?;
    shared(&emitter);
    let clone = emitter.clone();
    let mut recorded = (false, false);
    let counted = allocation_counter::measure(|| {
        recorded = (emitter.emit(payload(7)), clone.emit(payload(8)));
    });
    assert_eq!(recorded, (true, true));
    assert_eq!(counted.count_total, 0, "an emission heard allocated");
    assert_eq!(plugged(&mut heard, &commands)?, [7, 8]);
    drop((emitter, clone));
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
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    install_launch(&mut host, &mut ctx)?;
    let mut heard = Heard::of(&commands, &[PLUGGED.name])?;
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
    assert_eq!(plugged(&mut heard, &commands)?, [1, 4]);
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
        super::common::declaring(|declared| {
            declared.commands(&EMITS_SET);
        })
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
        super::common::declaring(|declared| {
            declared.commands(&ELSEWHERE_SET);
        })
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

/// What the preparation of the unmerged module was answered for its own topic.
static UNMERGED_ASKED: Mutex<Option<Option<ErrorCode>>> = Mutex::new(None);

/// A module that declares `emits.plugged` and asks an emitter of it.
struct Unmerged;

impl ModuleDefinition for Unmerged {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        super::common::declaring(|declared| {
            declared.commands(&EMITS_SET);
        })
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        let asked = context.emitter(PLUGGED.name).err().map(|error| error.code);
        *UNMERGED_ASKED
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(asked);
        Ok(Box::new(Inert))
    }
}

static UNMERGED: Unmerged = Unmerged;
static P_UNMERGED: PresentModule = present("emits", &[], &UNMERGED);

/// A topic the module declares, in a registry frozen without the sets of the module, gives no
/// emitter: `command.not_found`, not a topic of another module.
#[test]
fn a_topic_the_registry_does_not_hold_is_not_found() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let host = prepared_host(&[&P_UNMERGED], true, &scheduler, &commands)?;
    assert!(commands.topic(PLUGGED.name).is_none());
    let asked = UNMERGED_ASKED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take()
        .ok_or("the module was never prepared")?;
    assert_eq!(asked, Some(t3dd_command::codes::NOT_FOUND));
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
fn emitting_unheard_allocates_and_records_nothing() -> Outcome {
    let scheduler = scheduler()?;
    let commands = registry()?;
    let mut host = prepared_host(&[&P_UNHEARD], true, &scheduler, &commands)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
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
