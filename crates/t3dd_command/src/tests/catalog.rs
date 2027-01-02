//! The catalogue, the events, the record and the replay of a script, the options.

use t3dd_base::test_support::{Outcome, allocations_of};

use super::*;
use crate::envelope::Status;
use crate::gate::CallRequest;
use crate::record::{Script, ScriptRun};

#[test]
fn every_declaration_follows_the_rules() -> Outcome {
    let registry = registry()?;
    for decl in registry.decls() {
        crate::grammar::check_command_name(decl.name)
            .map_err(|fault| format!("{}: {}", decl.name, fault.reason()))?;
        assert!(!decl.examples.is_empty(), "{} has an example", decl.name);
        if decl.effect() != crate::decl::Effect::Observe {
            assert!(decl.plan.is_some(), "{} has a plan", decl.name);
        }
    }
    Ok(())
}

#[test]
fn the_names_the_surfaces_read_are_commands_of_the_foundation() {
    for name in [
        crate::SESSION_INFO,
        crate::COMMAND_LIST,
        crate::COMMAND_SEARCH,
        crate::COMMAND_DESCRIBE,
        crate::JOB_WAIT,
        crate::JOB_CANCEL,
        crate::EVENT_READ,
        crate::EVENT_LIST_TOPICS,
        crate::CONFIRMATION_LIST,
        crate::CALL_BY_NAME,
        crate::RUN_BATCH,
    ] {
        assert!(
            crate::CORE_SET
                .commands
                .iter()
                .any(|decl| decl.name == name),
            "{name}"
        );
    }
}

#[test]
fn schemas_validate_examples() -> Outcome {
    let registry = registry()?;
    for decl in registry.decls() {
        for example in decl.examples {
            crate::gate::read_args(decl, example.args)
                .map_err(|error| format!("{}: {error}", decl.name))?;
        }
    }
    Ok(())
}

#[test]
fn every_example_validates_against_its_published_schema() -> Outcome {
    let registry = registry()?;
    let mut checked = 0;
    for decl in registry.decls() {
        let described: serde_json::Value = serde_json::from_slice(&registry.describe(decl.name)?)?;
        let validator = jsonschema::validator_for(&described["input_schema"])
            .map_err(|error| format!("{}: {error}", decl.name))?;
        for example in decl.examples {
            let args: serde_json::Value = serde_json::from_str(example.args)?;
            let faults: Vec<String> = validator
                .iter_errors(&args)
                .map(|error| format!("{error} at {}", error.instance_path()))
                .collect();
            assert!(
                faults.is_empty(),
                "{}: {}: {faults:?}",
                decl.name,
                example.args
            );
            checked += 1;
        }
    }
    assert!(checked >= registry.len());
    // The optional step of `history.get`, bounded under 2⁵³, is a number, as the gate reads it.
    let described: serde_json::Value = serde_json::from_slice(&registry.describe("history.get")?)?;
    let step = &described["input_schema"]["properties"]["step"]["anyOf"][0];
    assert_eq!(step["type"], "integer", "{step}");
    let validator =
        jsonschema::validator_for(&described["input_schema"]).map_err(|error| error.to_string())?;
    assert!(validator.is_valid(&serde_json::json!({"document": "0v1", "step": 1})));
    Ok(())
}

#[test]
fn openapi_body_is_the_arguments() -> Outcome {
    let registry = registry()?;
    let openapi: serde_json::Value = serde_json::from_slice(&crate::catalog::catalog_to_openapi(
        &registry.catalog().full,
    )?)?;
    for decl in registry.decls() {
        let described: serde_json::Value = serde_json::from_slice(&registry.describe(decl.name)?)?;
        let path = format!("{}{}", crate::COMMANDS_ROUTE, decl.name);
        let body = &openapi["paths"][path]["post"]["requestBody"]["content"]
            [crate::JSON_MEDIA_TYPE]["schema"];
        assert_eq!(
            *body,
            crate::schema::nested_schema(described["input_schema"].clone()),
            "{}",
            decl.name
        );
    }
    Ok(())
}

#[test]
fn nested_schemas_carry_no_dialect() -> Outcome {
    /// Every `$schema` of `value` but at its root (when `root`), by its path.
    fn dialects(value: &serde_json::Value, path: &str, root: bool, out: &mut Vec<String>) {
        match value {
            serde_json::Value::Object(map) => {
                if !root && map.contains_key("$schema") {
                    out.push(path.to_owned());
                }
                for (key, inner) in map {
                    dialects(inner, &format!("{path}/{key}"), false, out);
                }
            }
            serde_json::Value::Array(items) => {
                for (rank, inner) in items.iter().enumerate() {
                    dialects(inner, &format!("{path}/{rank}"), false, out);
                }
            }
            _ => {}
        }
    }
    let registry = registry()?;
    for decl in registry.decls() {
        let described: serde_json::Value = serde_json::from_slice(&registry.describe(decl.name)?)?;
        for field in ["input_schema", "result_schema"] {
            let mut found = Vec::new();
            dialects(&described[field], "", true, &mut found);
            assert!(found.is_empty(), "{} {field}: {found:?}", decl.name);
        }
    }
    let openapi: serde_json::Value = serde_json::from_slice(&crate::catalog::catalog_to_openapi(
        &registry.catalog().full,
    )?)?;
    let mut found = Vec::new();
    dialects(&openapi, "", false, &mut found);
    assert!(found.is_empty(), "{found:?}");
    Ok(())
}

#[test]
fn catalog_says_its_texts_and_fingerprint() -> Outcome {
    let registry = registry()?;
    let full: serde_json::Value = serde_json::from_slice(&registry.catalog().full)?;
    assert_eq!(full["fingerprint"], registry.fingerprint().to_string());
    let texts = if crate::catalog::texts_present() {
        "present"
    } else {
        "absent"
    };
    assert_eq!(full["texts"], texts);
    let again = super::registry()?;
    assert_eq!(again.fingerprint(), registry.fingerprint());
    let index_bytes = registry.catalog().index.len() / registry.len();
    assert!(
        index_bytes < 512,
        "{index_bytes} bytes per command in the index"
    );
    Ok(())
}

/// The schema of the catalogue, the file the tools validate a catalogue against.
const CATALOG_SCHEMA: &str = include_str!("../../schema/catalog-v1.schema.json");

#[test]
fn the_catalogue_follows_its_schema() -> Outcome {
    let schema: serde_json::Value = serde_json::from_str(CATALOG_SCHEMA)?;
    assert_eq!(schema["title"], crate::catalog::CATALOG_FORMAT);
    assert_eq!(
        schema["properties"]["format"]["const"],
        crate::catalog::CATALOG_FORMAT
    );
    let validator = jsonschema::validator_for(&schema).map_err(|error| error.to_string())?;
    let registry = registry()?;
    let full: serde_json::Value = serde_json::from_slice(&registry.catalog().full)?;
    let faults: Vec<String> = validator
        .iter_errors(&full)
        .map(|error| format!("{}: {error}", error.instance_path()))
        .collect();
    assert!(faults.is_empty(), "{faults:#?}");
    // The schema refuses what the writer of the catalogue never writes.
    let mut wrong = full.clone();
    wrong["commands"][0]["effect"] = serde_json::Value::from("write");
    assert!(!validator.is_valid(&wrong));
    let mut wrong = full.clone();
    wrong["commands"][0]["name"] = serde_json::Value::from("Command");
    assert!(!validator.is_valid(&wrong));
    // With its texts, a command without its summary is refused.
    let mut wrong = full;
    wrong["texts"] = serde_json::Value::from("present");
    if let Some(command) = wrong["commands"][0].as_object_mut() {
        command.remove("summary");
    }
    assert!(!validator.is_valid(&wrong));
    Ok(())
}

#[test]
fn events_ordered_per_topic_and_gap_reported() -> Outcome {
    let mut values = settings();
    values.event_ring_capacity = 64;
    let registry = registry_with(&values, host(true), |_| Ok(()))?;
    let topic = registry.topic("job.finished").ok_or("a topic")?;
    let invocation = crate::ids::InvocationId::NONE;
    assert!(
        !registry.emit(topic, TrackId::MAIN, TickIndex(0), invocation, [0; 6]),
        "nobody listens: nothing built"
    );
    registry
        .subscribe(crate::ids::SourceId::live(1), &[topic])
        .ok_or("subscribed")?;
    let mut sorter = registry.event_sorter().ok_or("one sorter")?;
    assert!(registry.event_sorter().is_none());
    for word in 0..10 {
        assert!(registry.emit(topic, TrackId::MAIN, TickIndex(word), invocation, [word; 6]));
    }
    registry.sort_events(&mut sorter);
    let read = registry.read_events(&[topic], 0, 100);
    let ticks: Vec<u64> = read.events.iter().map(|event| event.tick).collect();
    assert_eq!(ticks, (0..10).collect::<Vec<_>>());
    // A full queue loses events: the gap is said.
    for word in 0..100 {
        registry.emit(topic, TrackId::MAIN, TickIndex(word), invocation, [word; 6]);
    }
    registry.sort_events(&mut sorter);
    let read = registry.read_events(&[topic], read.last, 1000);
    assert!(!read.gaps.is_empty(), "{read:?}");
    Ok(())
}

#[test]
fn replay_twice_same_results_and_ids() -> Outcome {
    let registry = registry()?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    let mut source = interface();
    for value in [3, 4, 5] {
        let _ = registry.call(
            &mut source,
            CallRequest::json("demo.set", &format!("{{\"value\":{value}}}")),
        );
        track.step(&registry);
    }
    let _ = drain(&registry);
    let text = exported_script(&registry, &mut source)?;
    let script = Script::parse(&text)?;
    assert_eq!(script.lines.len(), 3);
    assert!(registry.validate_script(&script).is_empty());
    let mut outcomes = Vec::new();
    for run in [1, 2] {
        let registry = super::registry()?;
        let mut replay = Track::open(&registry, TrackId::MAIN)?;
        let mut runner = ScriptRun::new(
            script.clone(),
            run,
            crate::endpoint::Grants::interface(),
            true,
        );
        // The track draws its identities from the script's seed, as a replay does.
        let _ = replay.commands.install_ids(runner.ids()?);
        let mut values = Vec::new();
        for _ in 0..6 {
            let _ = runner.submit_due(&registry, TickIndex(replay.tick));
            replay.step(&registry);
            for envelope in drain(&registry) {
                runner.collect(&registry, &envelope);
            }
            values.push(replay.world.value);
        }
        assert!(runner.is_done());
        assert!(
            runner
                .results()
                .iter()
                .all(|line| line.status == Status::Done)
        );
        let first_id = replay.commands.ids.next();
        outcomes.push((values, first_id));
    }
    assert_eq!(outcomes[0], outcomes[1]);
    assert_eq!(outcomes[0].0.last(), Some(&5));
    Ok(())
}

#[test]
fn script_validate_names_absent_modules() -> Outcome {
    let registry = registry()?;
    let text = script_text(&[
        r#"{"call":"gi.run","args":{}}"#,
        r#"{"call":"demo.set","args":{"value":"x"}}"#,
    ]);
    let errors = registry.validate_script(&Script::parse(&text)?);
    let codes: Vec<_> = errors
        .iter()
        .map(|(line, error)| (*line, error.code()))
        .collect();
    assert_eq!(
        codes,
        [
            (2, crate::codes::MODULE_ABSENT),
            (3, crate::codes::INVALID_ARGUMENTS)
        ]
    );
    Ok(())
}

#[test]
fn commands_from_systems_run_on_the_world() -> Outcome {
    struct Sink<'a> {
        registry: &'a Registry,
        history: HistoryStore,
        ids: t3dd_base::IdSource,
        recorded: Vec<Status>,
    }
    impl crate::boundary::SentCommandSink for Sink<'_> {
        fn registry(&self) -> &Registry {
            self.registry
        }
        fn tick(&self) -> TickIndex {
            TickIndex(4)
        }
        fn track(&self) -> TrackId {
            TrackId::MAIN
        }
        fn steps(&mut self) -> &mut dyn crate::history::StepSink {
            &mut self.history
        }
        fn ids(&mut self) -> &mut t3dd_base::IdSource {
            &mut self.ids
        }
        fn next_rank(&mut self) -> u32 {
            0
        }
        fn record(&mut self, _command: crate::decl::CommandId, status: Status) {
            self.recorded.push(status);
        }
    }
    struct Move;
    impl crate::decl::TypedCommand for Move {
        type Args = MoveArgs;
        type Result = crate::commands::NoResult;
        const DECL: &'static CommandDecl = &DEMO_MOVE;
    }
    impl crate::decl::SystemSendable for Move {}
    let registry = registry()?;
    let limits = PlayLimits::with_rules(STEPS_NONZERO);
    let mut world = TestWorld::lent(&limits);
    let mut sink = Sink {
        registry: &registry,
        history: HistoryStore::new(HistoryBounds {
            max_steps: crate::settings::bounds::HISTORY_MAX_STEPS_LEAST,
            max_slices: crate::settings::defaults::HISTORY_MAX_SLICES,
            max_bytes: crate::settings::bounds::HISTORY_MAX_BYTES_LEAST,
        }),
        ids: t3dd_base::IdSource::new(t3dd_base::SessionSeed(1), 0)?,
        recorded: Vec::new(),
    };
    let args = MoveArgs { dx: 4 };
    crate::boundary::run_sent::<Move>(&args, &mut world, &mut sink);
    let counted =
        allocations_of!(|| { crate::boundary::run_sent::<Move>(&args, &mut world, &mut sink) });
    assert_eq!(counted, 0);
    assert_eq!(world.value, 8);
    assert_eq!(world.moves[0].0, PlayerId::WORLD.to_raw());
    assert_eq!(sink.recorded, [Status::Done, Status::Done]);
    Ok(())
}

#[cfg(feature = "rollback")]
#[test]
fn play_log_replays_the_actions_of_a_step() -> Outcome {
    let registry = registry()?;
    let mut log = crate::play_log::PlayLog::new(&registry, 8);
    let decl = registry
        .find("demo.move")
        .and_then(|id| registry.decl(id))
        .ok_or("the input")?;
    let stamp = crate::play::PlayStamp {
        player: PLAYER_0,
        source: crate::ids::SourceId::live(1),
        seq: 0,
        target: crate::play::StampTarget::tick(TickIndex(3)),
        origin: crate::ids::CallOrigin::Local,
        sub_step: 0,
        sampled: false,
        source_left: false,
    };
    assert!(log.record(TickIndex(3), decl, &stamp, &MoveArgs { dx: 2 }));
    assert!(
        !log.record(
            TickIndex(3),
            registry
                .find("demo.set")
                .and_then(|id| registry.decl(id))
                .ok_or("a tool")?,
            &stamp,
            &ValueArgs { value: 1 }
        )
    );
    let limits = PlayLimits::with_rules(STEPS_NONZERO);
    let mut world = TestWorld::lent(&limits);
    let report =
        crate::play_log::replay_logged_inputs(&registry, &mut log, TickIndex(3), &mut world);
    assert_eq!((report.replayed, world.value), (1, 2));
    assert_eq!(log.floor(), Some(TickIndex(3)));
    // Full, the oldest step goes whole; a step bigger than the journal is never a floor.
    for _ in 0..7 {
        assert!(log.record(TickIndex(3), decl, &stamp, &MoveArgs { dx: 1 }));
    }
    assert!(log.record(TickIndex(4), decl, &stamp, &MoveArgs { dx: 1 }));
    assert_eq!((log.len(), log.floor()), (1, Some(TickIndex(4))));
    for _ in 0..8 {
        assert!(log.record(TickIndex(5), decl, &stamp, &MoveArgs { dx: 1 }));
    }
    assert!(log.record(TickIndex(5), decl, &stamp, &MoveArgs { dx: 1 }));
    assert_eq!(log.floor(), None);
    assert!(log.record(TickIndex(6), decl, &stamp, &MoveArgs { dx: 1 }));
    assert_eq!(log.floor(), Some(TickIndex(6)));
    // The replay of a step allocates nothing.
    let mut log = crate::play_log::PlayLog::new(&registry, 8);
    for tick in 0..4 {
        assert!(log.record(TickIndex(tick), decl, &stamp, &MoveArgs { dx: 1 }));
    }
    let mut replayed = crate::play_log::ReplayReport::default();
    let allocations = allocations_of!(|| {
        replayed =
            crate::play_log::replay_logged_inputs(&registry, &mut log, TickIndex(2), &mut world);
    });
    assert_eq!((allocations, replayed.replayed), (0, 1));
    Ok(())
}

#[cfg(feature = "paired-tracks")]
#[test]
fn pair_queue_of_no_game_action_is_not_made() -> Outcome {
    // A registry of the foundation only: no game action, so no lane, and no queue (no ring,
    // nothing reserved), told at its construction.
    let mut builder = RegistryBuilder::new(DIRECTORY, &settings(), host(true));
    builder.add_set(&crate::commands::CORE_SET)?;
    let core = builder.freeze()?;
    let places = crate::play::PLAY_PAIR_QUEUE_CAPACITY_LEAST;
    assert!(crate::pair_queue::PairQueue::new(&core, places).is_none());
    // With a game action, it is made.
    assert!(crate::pair_queue::PairQueue::new(&registry()?, places).is_some());
    Ok(())
}

#[cfg(feature = "paired-tracks")]
#[test]
fn pair_queue_input_full_and_slot() -> Outcome {
    let registry = registry()?;
    // The least places a lane holds: each reserved, then the next refused.
    let places = crate::play::PLAY_PAIR_QUEUE_CAPACITY_LEAST;
    let (mut queue, mut consumer) =
        crate::pair_queue::PairQueue::new(&registry, places).ok_or("a queue")?;
    let tool = registry.find("demo.set").ok_or("a tool")?;
    assert_eq!(
        queue.reserve(tool).err().map(|error| error.code()),
        Some(crate::codes::NOT_AN_INPUT)
    );
    let input = registry.find("demo.move").ok_or("the input")?;
    let stamp = crate::play::PlayStamp {
        player: PLAYER_0,
        source: crate::ids::SourceId::live(2),
        seq: 9,
        target: crate::play::StampTarget::tick(TickIndex(1)),
        origin: crate::ids::CallOrigin::Local,
        sub_step: 0,
        sampled: false,
        source_left: false,
    };
    let at = TickIndex(1);
    // Copied with nothing allocated.
    let mut copied = Ok(());
    let allocations = allocations_of!(|| {
        for _ in 1..places {
            if copied.is_ok() {
                copied = queue
                    .reserve(input)
                    .and_then(|slot| slot.commit_erased(at, &stamp, &MoveArgs { dx: 1 }));
            }
        }
    });
    copied?;
    assert_eq!(allocations, 0);
    // A place dropped after a failure of the action, or refused other arguments than those of
    // its command, is free again.
    drop(queue.reserve(input)?);
    assert_eq!(queue.free(input), 1);
    let refused = queue
        .reserve(input)?
        .commit_erased(at, &stamp, &ValueArgs { value: 1 });
    assert_eq!(
        refused.err().map(|error| error.code()),
        Some(crate::codes::INVALID_ARGUMENTS)
    );
    assert_eq!(queue.free(input), 1);
    // The last one is of a later step.
    queue
        .reserve(input)?
        .commit_erased(TickIndex(3), &stamp, &MoveArgs { dx: 100 })?;
    assert_eq!(
        queue.reserve(input).err().map(|error| error.code()),
        Some(crate::codes::PAIR_QUEUE_FULL)
    );
    // The quota of a step holds every copy of the queue.
    let limits = PlayLimits {
        max_per_tick: places,
        ..PlayLimits::with_rules(STEPS_NONZERO)
    };
    let mut world = TestWorld::lent(&limits);
    let mut play = |tick: u64, report: &mut crate::PairReport| {
        *report = consumer.play_step(&mut crate::StepInputs {
            registry: &registry,
            world: &mut world,
            tick: TickIndex(tick),
            budget: crate::BoundaryBudget::with_defaults(8_333_333),
            limits,
        });
    };
    // Each at its step, in order, and nothing allocated; what comes later waits for its step.
    let mut report = crate::PairReport::default();
    let allocations = allocations_of!(|| play(1, &mut report));
    assert_eq!(allocations, 0);
    assert_eq!(
        (report.played, report.differing, report.late),
        (places - 1, 0, 0)
    );
    play(2, &mut report);
    assert_eq!(report, crate::PairReport::default());
    play(3, &mut report);
    assert_eq!(report.played, 1);
    assert_eq!(world.value, i64::from(places - 1) + 100);
    assert!(queue.reserve(input).is_ok(), "the places came back");
    // A source that left takes a place of its own.
    let left = crate::SourceLeft {
        source: stamp.source,
        before: None,
    };
    for _ in 0..places {
        assert!(queue.write_left(at, left));
    }
    assert!(!queue.write_left(at, left), "no place left for it");
    Ok(())
}

#[cfg(feature = "rollback")]
static EARLY_GET: CommandDecl = CommandDecl::new(
    "debug.get",
    "Read the value of the world, early in the catalogue.",
    desc!(crate::commands::NoArgs),
    desc!(ValueResult),
    Entry::Observe(demo_get),
)
.examples(&[Example {
    args: "{}",
    result: None,
}]);

#[cfg(feature = "rollback")]
static EARLY_SET: CommandSet = CommandSet {
    module: Some(ModuleName("debug")),
    commands: &[&EARLY_GET],
    topics: &[],
};

#[cfg(feature = "rollback")]
#[test]
fn play_log_replays_by_declaration_after_a_reload() -> Outcome {
    let before = registry()?;
    let id = before.find("demo.move").ok_or("the input")?;
    let decl = before.decl(id).ok_or("its declaration")?;
    let mut log = crate::play_log::PlayLog::new(&before, 8);
    let stamp = crate::play::PlayStamp {
        player: PLAYER_0,
        source: crate::ids::SourceId::live(1),
        seq: 0,
        target: crate::play::StampTarget::tick(TickIndex(2)),
        origin: crate::ids::CallOrigin::Local,
        sub_step: 0,
        sampled: false,
        source_left: false,
    };
    assert!(log.record(TickIndex(2), decl, &stamp, &MoveArgs { dx: 3 }));
    // A reload adds a command before it: the numbers move, the declaration does not.
    let after = registry_with(&settings(), host(true), |builder| {
        builder.add_set(&EARLY_SET).map(|_| ())
    })?;
    assert_ne!(after.find("demo.move"), Some(id));
    let limits = PlayLimits::with_rules(STEPS_NONZERO);
    let mut world = TestWorld::lent(&limits);
    let report = crate::play_log::replay_logged_inputs(&after, &mut log, TickIndex(2), &mut world);
    assert_eq!((report.replayed, world.value), (1, 3));
    // An action kept after the reload goes to the lane of its declaration, whatever its number.
    let moved = after
        .find("demo.move")
        .and_then(|id| after.decl(id))
        .ok_or("the input")?;
    assert!(log.record(TickIndex(3), moved, &stamp, &MoveArgs { dx: 4 }));
    let report = crate::play_log::replay_logged_inputs(&after, &mut log, TickIndex(3), &mut world);
    assert_eq!((report.replayed, world.value), (1, 7));
    // A registry that no longer holds the command replays none of its actions; one that holds
    // it replays them again.
    let mut builder = RegistryBuilder::new(DIRECTORY, &settings(), host(true));
    builder.add_set(&crate::commands::CORE_SET)?;
    let without = builder.freeze()?;
    // Each registry is asked for the declaration once, not at each action it replays.
    for (registry, replayed) in [(&without, 0), (&after, 1)] {
        let before = crate::probe::counted(crate::probe::Probe::DeclLookup);
        let report =
            crate::play_log::replay_logged_inputs(registry, &mut log, TickIndex(3), &mut world);
        assert_eq!(report.replayed, replayed);
        for tick in [TickIndex(2), TickIndex(3)] {
            let again = crate::play_log::replay_logged_inputs(registry, &mut log, tick, &mut world);
            assert_eq!(again.replayed, replayed);
        }
        let looked = crate::probe::counted(crate::probe::Probe::DeclLookup) - before;
        assert_eq!(looked, 1);
    }
    Ok(())
}

#[test]
fn openapi_describes_an_ordinary_command_with_its_details() -> Outcome {
    // A command that no other name replaces, with details: its summary once, in `summary`; its
    // details in `description`, as MCP and UTCP give them; no mark of a former name.
    let full = serde_json::json!({"commands": [{
        "name": "demo.sum.get", "title": "demo.sum.get", "summary": "Add two numbers.",
        "details": "Both are whole numbers.", "effect": "observe", "undo": "none",
    }]});
    let openapi: serde_json::Value = serde_json::from_slice(&crate::catalog::catalog_to_openapi(
        &serde_json::to_vec(&full)?,
    )?)?;
    let path = format!("{}demo.sum.get", crate::COMMANDS_ROUTE);
    let operation = &openapi["paths"][path]["post"];
    assert_eq!(operation["summary"], "Add two numbers.", "{operation}");
    assert_eq!(
        operation["description"], "Both are whole numbers.",
        "{operation}"
    );
    assert!(operation.get("deprecated").is_none(), "{operation}");
    Ok(())
}

/// A branch taken back leaves the loss of the steps played since, and a loss older than both stays
/// known. Fault caught: a journal that says whole the steps of an older loss.
#[cfg(feature = "rollback")]
#[test]
fn play_log_remembers_a_loss_before_its_branch() -> Outcome {
    let registry = registry()?;
    let mut log = crate::play_log::PlayLog::keeping_branch(&registry, 8);
    log.lose(TickIndex(2));
    log.abandon_after(TickIndex(3), TickIndex(4));
    log.lose(TickIndex(5));
    assert_eq!(
        log.swap_branch(TickIndex(5)),
        Some((TickIndex(3), TickIndex(4)))
    );
    assert!(log.whole_after(TickIndex(3)));
    assert!(!log.whole_after(TickIndex(1)));
    Ok(())
}

/// A track that goes back to a step for good keeps what it leaves, one branch: taken back, it is
/// replayed as it was, and what was played since is the branch. Fault caught: a place of the branch
/// written over by the actions played since.
#[cfg(feature = "rollback")]
#[test]
fn play_log_swaps_its_one_branch() -> Outcome {
    let registry = registry()?;
    let decl = registry
        .find("demo.move")
        .and_then(|id| registry.decl(id))
        .ok_or("the input")?;
    let stamp = crate::play::PlayStamp {
        player: PLAYER_0,
        source: crate::ids::SourceId::live(1),
        seq: 0,
        target: crate::play::StampTarget::tick(TickIndex(0)),
        origin: crate::ids::CallOrigin::Local,
        sub_step: 0,
        sampled: false,
        source_left: false,
    };
    let limits = PlayLimits::with_rules(STEPS_NONZERO);
    let mut log = crate::play_log::PlayLog::keeping_branch(&registry, 8);
    let play = |log: &mut crate::play_log::PlayLog, steps: core::ops::Range<u64>| {
        let mut world = TestWorld::lent(&limits);
        for tick in steps {
            crate::play_log::replay_logged_inputs(&registry, log, TickIndex(tick), &mut world);
        }
        world.value
    };
    for tick in 0..8 {
        assert!(log.record(TickIndex(tick), decl, &stamp, &MoveArgs { dx: 1 }));
    }
    assert_eq!(log.swap_branch(TickIndex(7)), None);
    let mut swapped = [None; 2];
    let allocations = allocations_of!(|| {
        log.abandon_after(TickIndex(3), TickIndex(7));
        for tick in 4..8 {
            log.record(TickIndex(tick), decl, &stamp, &MoveArgs { dx: 10 });
        }
        swapped[0] = log.swap_branch(TickIndex(7));
    });
    assert_eq!(allocations, 0);
    let parted = Some((TickIndex(3), TickIndex(7)));
    assert_eq!((swapped[0], play(&mut log, 0..8)), (parted, 8));
    swapped[1] = log.swap_branch(TickIndex(7));
    assert_eq!((swapped[1], play(&mut log, 0..8)), (parted, 44));
    // A second going back leaves the first branch; its places serve again, however often.
    for _ in 0..20 {
        log.abandon_after(TickIndex(5), TickIndex(7));
        for tick in 6..8 {
            assert!(log.record(TickIndex(tick), decl, &stamp, &MoveArgs { dx: 2 }));
        }
    }
    assert_eq!(log.branch(), Some((TickIndex(5), TickIndex(7))));
    assert_eq!(play(&mut log, 0..8), 28);
    log.forget_branch();
    assert_eq!(log.swap_branch(TickIndex(7)), None);
    // Without the places of a branch, what is left is gone.
    let mut alone = crate::play_log::PlayLog::new(&registry, 8);
    for tick in 0..4 {
        assert!(alone.record(TickIndex(tick), decl, &stamp, &MoveArgs { dx: 1 }));
    }
    alone.abandon_after(TickIndex(1), TickIndex(3));
    assert_eq!((alone.len(), alone.branch()), (2, None));
    // A branch that lost the actions of a step is never played again, and no step from that one on
    // is whole. Fault caught: the branch forgets that a step lost something.
    let mut short = crate::play_log::PlayLog::keeping_branch(&registry, 2);
    for dx in 1..4 {
        assert!(short.record(TickIndex(5), decl, &stamp, &MoveArgs { dx }));
    }
    assert!(!short.whole_after(TickIndex(4)) && short.whole_after(TickIndex(5)));
    short.abandon_after(TickIndex(4), TickIndex(5));
    assert!(
        short.whole_after(TickIndex(4)),
        "the loss left with the branch"
    );
    assert!(
        !short.whole_after(TickIndex(3)),
        "the steps before may have lost something too"
    );
    assert_eq!(
        (short.branch(), short.swap_branch(TickIndex(5))),
        (None, None)
    );
    Ok(())
}
