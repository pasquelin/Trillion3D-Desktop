//! The facade: the start of a host without a track, the sets it inscribes, the files and the
//! command line, the values of the foundation put in force, the scheduler, the service loop and the
//! stop. Each test starts a host on a project of its own, in a folder of the temporary folder of
//! the system, its three folders of the user given as facts (`common::Project`), so that nothing of
//! the person running the tests is read or written. The hosts share the globals of the foundation:
//! the tests run one at a time, and never two hosts live together.

#[path = "common/calls.rs"]
mod calls;
mod common;
#[path = "common/program.rs"]
#[expect(
    dead_code,
    reason = "the program of the tests that holds the main track, shared whole: this program uses a part of it"
)]
mod program;
#[path = "common/service.rs"]
mod service;
#[path = "common/setting_get.rs"]
mod setting_get;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use t3dd_base::test_support::allocations_of;

use t3dd_base::{NanoDuration, TrackId};
use t3dd_collections::DEFAULT_NAME_MAX_BYTES;
use t3dd_collections::settings::NAME_MAX_BYTES_HIGHEST;
use t3dd_command::test_support::{Heard, interface_person};
use t3dd_command::{CallRequest, Envelope, Status};
use t3dd_engine::settings::boundary::BOUNDARY_READER;
use t3dd_engine::settings::build::BUILD_SETS;
use t3dd_engine::settings::command::COMMAND_SETS;
use t3dd_engine::settings::command::{
    CommandPlaySettings, CommandSettings, EventSettings, JobSettings,
};
use t3dd_engine::settings::foundation::FOUNDATION_SETS;
use t3dd_engine::settings::foundation::{JournalSettings, LOT_BUDGET_US_UNTIL_RATE};
use t3dd_engine::settings::memory::{MEMORY_SETS, MemoryPressureSettings};
use t3dd_engine::test_support::user_config_folder;
use t3dd_engine::{BootStep, HostState, RunningHost, StopReport, start};
use t3dd_reflect::{Reflect, value_as};
use t3dd_settings::commands::{DEV_USER_FOLDER, FileSettings};
use t3dd_settings::file::{PLAYER_FILE_NAME, stamp_of_today};
use t3dd_settings::{FactSet, FactValue, Lookup, SettingSetDecl, Settings, SettingsEntry};

use self::calls::{call, call_request, json};
use self::common::{
    Project, RecordAtRest, RestCounts, RestLook, Served, a_record_wakes_the_loop_at_rest, alone,
    counts_at_rest, look_for, started, text, wait_for, wait_for_line,
};
use self::service::service_classes_requested;
use self::setting_get::get;
use program::counter_commands::AddCommand;
use t3dd_command::COMMAND_LIST;
use t3dd_engine::EngineStopCommand;
use t3dd_settings::commands::commands::{
    GetCommand, PendingListCommand, ProjectSetCommand, SetCommand, UserSetCommand,
};
use t3dd_tasks::TaskThreadListCommand;

/// The values of `set` the registry of `host` resolved.
fn current<T: Reflect + Clone>(host: &RunningHost, set: &'static SettingSetDecl) -> T {
    match host
        .settings()
        .current(set, None)
        .and_then(|values| value_as::<T>(values))
    {
        Some(values) => values.clone(),
        None => panic!("{} is inscribed", set.type_name),
    }
}

/// Writes `value` into `name`, in the session, and answers the envelope.
fn set(host: &mut RunningHost, name: &str, value: &str) -> Envelope {
    call(
        host,
        SetCommand::NAME,
        &format!(r#"{{"name":"{name}","value":{value:?}}}"#),
    )
}

/// Writes `name` at `value` on `host` by `setting.set`, which must answer in success.
fn set_done(host: &mut RunningHost, name: &str, value: &str) {
    let written = set(host, name, value);
    assert_eq!(written.status, Status::Done, "{:?}", written.error);
}

/// A set of a host that declares a setting the facade declares already.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "journal.twice_settings", version = 1, default)]
#[settings(domain = "journal", group = none)]
pub struct TwiceSettings {
    /// The file of the journal, again.
    #[setting(default = String::new(), machine = none, origin = "reasoning: a test",
              sources = "session", writer = author)]
    pub file: String,
}

/// The set a host passes in the tests.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "probe.settings", version = 1, default)]
#[settings(domain = "probe", group = none)]
pub struct ProbeSettings {
    /// A count.
    #[reflect(range(0..=64), unit = "count(probes)")]
    #[setting(default = 3, machine = none, origin = "reasoning: a test",
              sources = "project, session", writer = author)]
    pub count: u32,
}

/// The sets of a host of the tests.
static PROBE_SETS: [&SettingSetDecl; 1] = [ProbeSettings::DECL];

/// The steps of the start of a host without modules, in their order: the clocks before any
/// thread, the freeze before the scheduler, the values of layer 0 before the scheduler, those of
/// the commands after the freeze of their registry.
const STEPS_WITHOUT_MODULES: [BootStep; 12] = [
    BootStep::Clocks,
    BootStep::HashSeed,
    BootStep::FactsRead,
    BootStep::SetsInscribed,
    BootStep::FilesRead,
    BootStep::SettingsFrozen,
    BootStep::CatalogFrozen,
    BootStep::LayerZeroApplied,
    BootStep::SchedulerStarted,
    BootStep::CommandsFrozen,
    BootStep::ServiceBuilt,
    BootStep::CommandValuesApplied,
];

/// Every set the facade inscribes in a host without modules, each list as its crate publishes
/// it, then `host_sets`: a set added to one is a set the tests look for.
fn inscribed_sets(host_sets: &'static [&'static SettingSetDecl]) -> Vec<&'static SettingSetDecl> {
    [
        MEMORY_SETS,
        FOUNDATION_SETS,
        BUILD_SETS,
        COMMAND_SETS,
        t3dd_frame::SETS_TO_RUN,
        t3dd_tasks::TASK_SETS,
        host_sets,
        t3dd_settings::SETTING_SETS,
    ]
    .into_iter()
    .flatten()
    .copied()
    .chain(t3dd_ecs::settings::inscribed_sets())
    .chain(t3dd_ecs::settings::RELATION_SETS.iter().copied())
    .collect()
}

/// The setting of the links is inscribed with its keys, one per type of link the modules of the
/// host declare (the hierarchy apart), each a setting of the registry found by its name, at
/// the rule its type declares: here the two of the module of the tests, one under the key it
/// gives (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/013-surface-de-commande.md precision 52 point 4, precision 79 point 1).
#[test]
fn a_host_starts_with_the_relation_settings() {
    let _alone = alone();
    let project = Project::new(None);
    let host = started(t3dd_engine::start_declaring(
        project.launching(&[], &PROBE_SETS),
        &t3dd_engine::test_support::WITH_BONDS,
        t3dd_base::NO_MODULES,
    ));
    let registry = host.settings();
    let (head, tail) = t3dd_settings::key_template_parts(
        t3dd_ecs::settings::EcsRelationSettings::ON_TARGET_DESTROYED_NAME,
    );
    let mut lines: Vec<String> = (0..registry.len())
        .filter_map(|rank| u32::try_from(rank).ok())
        .map(|rank| registry.name(t3dd_settings::SettingKey(rank)).to_owned())
        .filter(|name| name.starts_with(head) && name.ends_with(tail))
        .collect();
    lines.sort_unstable();
    assert_eq!(
        lines,
        [
            format!("{head}bonds_tie{tail}"),
            format!("{head}threads{tail}")
        ],
        "one setting per type of link, by its key"
    );
    for name in &lines {
        assert!(
            matches!(
                registry.decl_index().lookup(name),
                Lookup::Found { renamed: false, .. }
            ),
            "{name} is found by its name"
        );
    }
    let copy = registry
        .current(t3dd_ecs::settings::EcsRelationSettings::DECL, None)
        .and_then(|copy| value_as::<t3dd_ecs::settings::EcsRelationSettings>(copy))
        .unwrap_or_else(|| panic!("the set of the links is inscribed"));
    // In the order of the stable names: `bonds.thread`, then `bonds.tie`.
    assert_eq!(
        copy.on_target_destroyed.as_slice(),
        [
            t3dd_ecs::OnTargetDestroyed::KeepDangling,
            t3dd_ecs::OnTargetDestroyed::DestroySource
        ],
        "each key at the rule its type declares"
    );
}

#[test]
fn boot_order_holds() {
    let _alone = alone();
    let project = Project::new(None);
    let host = project.launch(&[], &[]);
    assert_eq!(
        host.boot_steps(),
        STEPS_WITHOUT_MODULES,
        "every step marked once, in its order"
    );
    let once = t3dd_engine::MachineReads {
        memory: 1,
        topology: 1,
        energy: 1,
    };
    assert_eq!(
        host.machine_reads(),
        once,
        "each fact of the machine read once"
    );
}

#[test]
fn every_declared_set_inscribed_once() {
    let _alone = alone();
    let project = Project::new(None);
    let host = project.launch(&[], &PROBE_SETS);
    let registry = host.settings();
    for set in inscribed_sets(&PROBE_SETS) {
        assert!(
            registry.current(set, None).is_some(),
            "{} inscribed",
            set.type_name
        );
        for setting in set.settings.iter().filter(|setting| setting.keys.is_none()) {
            assert!(
                matches!(
                    registry.decl_index().lookup(setting.name),
                    Lookup::Found { renamed: false, .. }
                ),
                "{} is found by its name",
                setting.name
            );
        }
    }
}

/// `start` without modules does what it did before a host could declare them: the same steps,
/// the same sets and the same count of settings. Neither `ModuleStateSettings`
/// (`module.*.initial_state`) nor the sets of the modules are inscribed by default: every setting
/// the registry holds comes from a set of the facade or of the host, each setting once, each
/// setting per key once per key of its set (the channels of the journal frozen; no family of
/// systems without a conductor).
#[test]
fn p1_settings_host_is_unchanged() {
    let _alone = alone();
    let project = Project::new(None);
    let host = project.launch(&[], &PROBE_SETS);
    assert_eq!(host.boot_steps(), STEPS_WITHOUT_MODULES, "the same steps");
    let registry = host.settings();
    let index = registry.decl_index();
    let sets = inscribed_sets(&PROBE_SETS);
    // The registry's own set, which its builder inscribes, with them.
    let sets: Vec<&'static SettingSetDecl> = sets
        .into_iter()
        .chain([t3dd_settings::RegistrySettings::DECL])
        .collect();
    assert_eq!(
        registry.set_count(),
        sets.len(),
        "the same sets, and no other"
    );
    let journal_keys = JournalSettings::DECL
        .settings
        .iter()
        .find_map(|setting| setting.keys);
    let mut expected = 0;
    for setting in sets.iter().flat_map(|set| set.settings) {
        expected += match setting.keys {
            None => 1,
            Some(keys) if Some(keys) == journal_keys => t3dd_journal::channels().len(),
            Some(keys) if keys == t3dd_frame::FAMILY_KEYS => 0,
            // No type of link but the hierarchy without a module: no key.
            Some(keys) if keys == t3dd_ecs::settings::RELATION_KEYS => 0,
            Some(keys) => panic!(
                "{}: a set of keys the test does not know, {keys}",
                setting.name
            ),
        };
    }
    assert_eq!(registry.len(), expected, "the same count of settings");
    for key in (0..registry.len()).filter_map(|rank| u32::try_from(rank).ok()) {
        let key = t3dd_settings::SettingKey(key);
        let held = index.location(key).map(|(set, _)| set);
        assert!(
            held.is_some_and(|held| sets.iter().any(|set| core::ptr::eq(*set, held))),
            "{} comes from a set of the facade or of the host",
            registry.name(key)
        );
    }
    // Launched with `ProgramCommands::NONE` (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`): no command of a
    // program inscribed, and the main track served by the facade, without a wake of its own.
    let mut host = host;
    let envelope = call(&mut host, COMMAND_LIST, r#"{"domain":"test"}"#);
    let page = json(&host, &envelope);
    assert_eq!(
        page["result"]["commands"].as_array().map(Vec::len),
        Some(0),
        "{page}"
    );
    assert!(!host.commands().track_ready(TrackId::MAIN));
    set_done(&mut host, "probe.count", "4");
}

#[test]
fn key_declared_twice_names_both_sets() {
    let _alone = alone();
    static TWICE: [&SettingSetDecl; 1] = [TwiceSettings::DECL];
    let project = Project::new(None);
    let refused = match start(project.launching(&[], &TWICE)) {
        Ok(_) => panic!("a key declared twice stops the start"),
        Err(error) => t3dd_engine::error_text(&error),
    };
    assert!(refused.contains("engine.key_declared_twice"), "{refused}");
    assert!(refused.contains(JournalSettings::FILE_NAME), "{refused}");
    assert!(
        refused.contains(JournalSettings::DECL.type_name),
        "{refused}"
    );
    assert!(refused.contains(TwiceSettings::DECL.type_name), "{refused}");
}

#[test]
fn a_project_folder_absent_is_refused_at_start() {
    let _alone = alone();
    let project = Project::new(None);
    let refused = |folder: &Path| {
        let named = folder.display().to_string();
        match start(project.launching(&["--project", &named], &[])) {
            Ok(_) => None,
            Err(error) => Some(t3dd_engine::error_text(&error)),
        }
    };
    let absent = project.root().join("absent");
    let said = refused(&absent).unwrap_or_default();
    assert!(said.contains("engine.project_unreadable"), "{said}");
    assert!(
        said.contains(&absent.display().to_string()),
        "the folder is named: {said}"
    );
    let file = project.root().join("a-file");
    if let Err(error) = std::fs::write(&file, b"not a folder") {
        panic!("the file of the test is written: {error}");
    }
    let said = refused(&file).unwrap_or_default();
    assert!(
        said.contains("engine.project_unreadable") && said.contains("not a folder"),
        "a file in the place of the folder is no folder, never absent: {said}"
    );
    let empty = project.root().join("empty");
    if let Err(error) = std::fs::create_dir_all(&empty) {
        panic!("the folder of the test is made: {error}");
    }
    assert_eq!(
        refused(&empty),
        None,
        "an empty folder is a project without files"
    );
}

/// `engine.project_dir` comes from the command line only, read before any file: written in a
/// file of the session, its line is refused by its name, and the setting keeps saying the folder
/// the host serves.
#[test]
fn the_folder_of_the_project_written_in_a_file_of_the_session_is_refused() {
    let _alone = alone();
    let project = Project::new(None);
    let elsewhere = project.root().join("elsewhere");
    let line = format!(
        "format = \"t3dd.settings.v1\"\n[values]\n\"engine.project_dir\" = {}\n",
        text(&elsewhere)
    );
    let written = std::fs::create_dir_all(&elsewhere).and_then(|()| {
        std::fs::write(
            user_config_folder(project.root()).join("session.toml"),
            line,
        )
    });
    if let Err(error) = written {
        panic!("the file of the session is written: {error}");
    }
    let session = ["--settings-file", "user:session.toml"];
    let strict = [&session[..], &["--set", "setting.strict_files=true"]].concat();
    let refused = match start(project.launching(&strict, &[])) {
        Ok(_) => panic!("the line stops a strict start"),
        Err(error) => t3dd_engine::error_text(&error),
    };
    assert!(refused.contains("engine.file_refused"), "{refused}");
    assert!(refused.contains("setting.source_not_allowed"), "{refused}");
    assert!(
        refused.contains(t3dd_engine::settings::foundation::EngineSettings::PROJECT_DIR_NAME),
        "{refused}"
    );
    // Without `--project` and without strict files: the host serves the working folder, and
    // says it.
    let mut launch = project.launching(&session, &[]);
    launch.arguments.retain(|argument| {
        argument != "--project" && *argument != project.folder().display().to_string()
    });
    let mut host = started(start(launch));
    let working = std::env::current_dir().unwrap_or_default();
    assert_eq!(
        get(
            &mut host,
            t3dd_engine::settings::foundation::EngineSettings::PROJECT_DIR_NAME
        )
        .0,
        text(&working)
    );
}

#[test]
fn command_line_wins_over_files() {
    let _alone = alone();
    let project = Project::new(Some(
        "format = \"t3dd.settings.v1\"\n[values]\n\"name.max_bytes\" = 100\n\"probe.count\" = 5\n",
    ));
    let mut host = project.launch(&["--set", "name.max_bytes=200"], &PROBE_SETS);
    assert_eq!(
        get(
            &mut host,
            t3dd_engine::settings::foundation::NameSettings::MAX_BYTES_NAME
        )
        .0,
        "200"
    );
    let (value, position) = get(&mut host, "probe.count");
    assert_eq!(value, "5", "the file gives what the command line does not");
    assert!(position.contains("project"), "{position}");
}

#[test]
fn file_value_out_of_bounds_reported_with_its_range() {
    let _alone = alone();
    let project = Project::new(Some(
        "format = \"t3dd.settings.v1\"\n[values]\n\"name.max_bytes\" = 99999\n",
    ));
    let strict = ["--set", "setting.strict_files=true"];
    let refused = match start(project.launching(&strict, &[])) {
        Ok(_) => panic!("a value out of its bounds stops a strict start_"),
        Err(error) => t3dd_engine::error_text(&error),
    };
    assert!(refused.contains("engine.file_refused"), "{refused}");
    assert!(refused.contains(t3dd_settings::PROJECT_FILE), "{refused}");
    assert!(
        refused.contains(&NAME_MAX_BYTES_HIGHEST.to_string()),
        "the range is said: {refused}"
    );
    // Without strict files, the host starts on the other values, the default kept.
    let mut host = project.launch(&[], &[]);
    assert_eq!(
        get(
            &mut host,
            t3dd_engine::settings::foundation::NameSettings::MAX_BYTES_NAME
        )
        .0,
        DEFAULT_NAME_MAX_BYTES.to_string()
    );
}

#[test]
fn foundation_settings_take_effect_at_the_next_lot() {
    let _alone = alone();
    let project = Project::new(None);
    // Two workers of frame at the start, whatever the machine gives: the one written at the end is
    // a change on a machine of few cores too.
    let frame_workers = format!("{}=2", t3dd_tasks::TaskSettings::FRAME_WORKERS_NAME);
    let mut host = project.launch(&["--set", &frame_workers], &[]);
    // Memory: the retention of the arenas in force for the arenas made after.
    set_done(
        &mut host,
        t3dd_engine::settings::memory::MemoryArenaSettings::RETENTION_NAME,
        "high_water",
    );
    assert_eq!(
        t3dd_alloc::settings::arena_policy_in_force().retention,
        t3dd_alloc::ArenaRetention::HighWater
    );
    // Names: the next name interned takes the new bound.
    set_done(
        &mut host,
        t3dd_engine::settings::foundation::NameSettings::MAX_BYTES_NAME,
        "8",
    );
    assert!(t3dd_collections::intern("name_longer_than_eight").is_err());
    let default = DEFAULT_NAME_MAX_BYTES.to_string();
    set_done(
        &mut host,
        t3dd_engine::settings::foundation::NameSettings::MAX_BYTES_NAME,
        &default,
    );
    // Journal: its file, at once.
    let (file, _) = project.journal_file();
    set_done(&mut host, JournalSettings::FILE_NAME, &text(&file));
    t3dd_journal::journal!(warn, t3dd_engine::CHANNEL, "a record of the test");
    // Drained by a task of the service the next lot posts.
    wait_for_line(&file, "a record of the test", || {
        host.service_loop().lot();
    });
    set_done(&mut host, JournalSettings::FILE_NAME, "\"\"");
    // Commands: the page of a list.
    set_done(&mut host, CommandSettings::LIST_LIMIT_NAME, "1");
    let listed = call(&mut host, COMMAND_LIST, "{}");
    let answer = json(&host, &listed);
    assert_eq!(
        answer["result"]["commands"].as_array().map(Vec::len),
        Some(1)
    );
    // The scheduler: its workers, an immediate setting of `task.*`.
    set_done(&mut host, t3dd_tasks::TaskSettings::FRAME_WORKERS_NAME, "1");
    assert_eq!(host.scheduler().worker_counts().frame, 1);
}

#[test]
fn reload_host_setting_waits_for_the_next_launch() {
    let _alone = alone();
    let project = Project::new(None);
    let mut host = project.launch(&[], &[]);
    let before = current::<JournalSettings>(&host, JournalSettings::DECL).history_records;
    // Written into the file of the project: what a next launch reads.
    let written = call(
        &mut host,
        ProjectSetCommand::NAME,
        r#"{"name":"journal.history_records","value":"2048"}"#,
    );
    assert_eq!(written.status, Status::Done, "{:?}", written.error);
    let pending = call(&mut host, PendingListCommand::NAME, "{}");
    let listed = json(&host, &pending).to_string();
    assert!(
        listed.contains(JournalSettings::HISTORY_RECORDS_NAME),
        "{listed}"
    );
    let running = current::<JournalSettings>(&host, JournalSettings::DECL).history_records;
    assert_eq!(
        running, before,
        "the running value waits for the next launch"
    );
    // The next launch takes it from the file, nothing on its command line.
    drop(host);
    let next = project.launch(&[], &[]);
    let taken = current::<JournalSettings>(&next, JournalSettings::DECL).history_records;
    assert_eq!(taken, 2048);
}

#[test]
fn kept_settings_resolve_without_their_reader() {
    let _alone = alone();
    let project = Project::new(None);
    let mut host = project.launch(
        &[
            "--set",
            "frame.sim.catchup_span_ms=100",
            "--set",
            "ecs.authority.check=remote",
        ],
        &[],
    );
    for (name, value) in [
        (
            t3dd_frame::settings::FrameSimSettings::CATCHUP_SPAN_MS_NAME,
            "100",
        ),
        (
            t3dd_ecs::settings::EcsAuthoritySettings::CHECK_NAME,
            "\"remote\"",
        ),
    ] {
        let (read, position) = get(&mut host, name);
        assert_eq!(read, value, "{name}");
        assert!(position.contains("session"), "{name}: {position}");
    }
}

/// A value of a build setting as `setting.get` writes it: a count, or `null` where the build has
/// none.
fn built(value: Option<impl ToString>) -> String {
    value.map_or_else(|| String::from("null"), |value| value.to_string())
}

#[test]
fn build_settings_read_and_refused_on_write() {
    let _alone = alone();
    let project = Project::new(None);
    let mut host = project.launch(&[], &[]);
    // Each build setting reads the constant of the crate compiled with this build.
    let expected = [
        (
            t3dd_engine::settings::build::MathSettings::DETERMINISTIC_NAME,
            t3dd_math::DETERMINISTIC_BUILT.to_string(),
        ),
        (
            t3dd_engine::settings::build::ReflectSettings::DESCRIPTIONS_NAME,
            t3dd_reflect::DESCRIPTIONS_BUILT.to_string(),
        ),
        (
            t3dd_engine::settings::build::PatternSettings::PROGRAM_CAPACITY_NAME,
            built(Some(t3dd_reflect::PATTERN_PROGRAM_CAPACITY)),
        ),
        (
            t3dd_engine::settings::build::ProfilingSettings::INSTRUMENTATION_NAME,
            t3dd_profiling::INSTRUMENTED.to_string(),
        ),
        (
            t3dd_engine::settings::build::ProfilingSettings::INSTRUMENTATION_ON_DEMAND_NAME,
            t3dd_profiling::INSTRUMENTATION_ON_DEMAND_BUILT.to_string(),
        ),
        (
            t3dd_engine::settings::build::ProfilingSettings::SINK_PLATFORM_NAME,
            t3dd_profiling::SINK_PLATFORM_BUILT.to_string(),
        ),
        (
            t3dd_engine::settings::build::ProfilingSettings::ZONE_TEXT_MAX_BYTES_NAME,
            built(t3dd_profiling::ZONE_TEXT_MAX_BYTES_BUILT),
        ),
        (
            t3dd_engine::settings::build::ProfilingSettings::ZONE_CALL_STACK_DEPTH_NAME,
            built(t3dd_profiling::ZONE_CALL_STACK_DEPTH_BUILT),
        ),
        (
            t3dd_engine::settings::command::CommandEnvelopeSettings::MAX_WARNINGS_NAME,
            t3dd_command::MAX_WARNINGS_SETTING.value().to_string(),
        ),
    ];
    for (name, value) in &expected {
        assert_eq!(&get(&mut host, name).0, value, "{name}");
        let refused = set(&mut host, name, value);
        assert_eq!(
            refused.error_code().map(|code| code.as_str()),
            Some("setting.build_time"),
            "{name}"
        );
    }
    // This program installs no allocator: the system's is the one it runs on. Fault seen failing:
    // the default of the setting was shown.
    let allocator = t3dd_engine::settings::memory::MemorySettings::ALLOCATOR_NAME;
    assert_eq!(get(&mut host, allocator).0, "\"system\"");
    let refused = set(&mut host, allocator, "system");
    assert_eq!(
        refused.error_code().map(|code| code.as_str()),
        Some("setting.build_time")
    );
}

/// A host without frames whose project writes `idle` for its workers of service: under the
/// systems of Apple, the floor of the class (`task.service_class_floor`, `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`),
/// which holds for every kind of host there, lifts them to `economy`; elsewhere
/// the class written is the class asked. Fault seen failing: the floor read from whether the
/// host plays images — a host of the kind tool kept `idle`.
#[test]
fn a_host_without_frames_lifts_a_written_idle_to_the_floor() {
    let _alone = alone();
    let project = Project::new(Some(
        "format = \"t3dd.settings.v1\"\n[values]\n\"task.service_class\" = \"idle\"\n",
    ));
    let mut host = project.launch(&[], &[]);
    let listed = call(&mut host, TaskThreadListCommand::NAME, "{}");
    let listed = json(&host, &listed);
    let service = service_classes_requested(&listed).unwrap_or_else(|said| panic!("{said}"));
    assert!(
        !service.is_empty(),
        "the host has workers of service: {listed}"
    );
    let lifted = if cfg!(target_vendor = "apple") {
        "economy"
    } else {
        "idle"
    };
    assert!(
        service.iter().all(|requested| requested == lifted),
        "{service:?}"
    );
}

/// A class of service written below its floor is lifted to it: the answer says so and names
/// the floor and its value (`setting.masked`, REG-14, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` `223-reglages-decision-045-une-valeur-quun-autre-reglage-emporte-se-dit.md`); a class at
/// or above the floor answers without warning; a floor written above the class set says that
/// it outweighs it (`setting.outweighs`). The floor is written by the project, so that the
/// test reads the same on every system.
#[test]
fn a_class_written_below_its_floor_names_the_floor() {
    let _alone = alone();
    let project = Project::new(Some(
        "format = \"t3dd.settings.v1\"\n[values]\n\"task.service_class_floor\" = \"economy\"\n",
    ));
    let mut host = project.launch(&[], &[]);
    let mut write = |name: &str, value: &str| {
        let written = call(
            &mut host,
            ProjectSetCommand::NAME,
            &format!(r#"{{"name":"{name}","value":"{value}"}}"#),
        );
        assert_eq!(written.status, Status::Done, "{:?}", written.error);
        let answer = json(&host, &written);
        let warned = |code: &str| {
            answer["warnings"]
                .as_array()
                .is_some_and(|warnings| warnings.iter().any(|warning| warning == code))
        };
        let state = &answer["result"]["states"][0];
        let over: Vec<String> = state["outweighs"]
            .as_array()
            .map(|over| {
                over.iter()
                    .filter_map(|text| text.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default();
        (
            (warned("setting.masked"), warned("setting.outweighs")),
            state["outweighed_by"].as_str().map(String::from),
            over,
        )
    };
    let (warned, by, over) = write(t3dd_tasks::TaskSettings::SERVICE_CLASS_NAME, "idle");
    assert_eq!(warned, (true, false), "idle under the floor is said masked");
    assert_eq!(
        by.as_deref(),
        Some(r#"task.service_class_floor: "economy""#)
    );
    assert!(over.is_empty(), "{over:?}");
    let (warned, by, over) = write(t3dd_tasks::TaskSettings::SERVICE_CLASS_NAME, "standard");
    assert_eq!(warned, (false, false), "standard is above the floor");
    assert_eq!((by, over.len()), (None, 0));
    let (warned, by, over) = write(t3dd_tasks::TaskSettings::SERVICE_CLASS_FLOOR_NAME, "prompt");
    assert_eq!(warned, (false, true), "the floor lifts the class set");
    assert_eq!(by, None);
    assert_eq!(over, [r#"task.service_class: "standard""#]);
}

#[test]
fn topology_reread_only_when_its_settings_differ() {
    let _alone = alone();
    let reread = |values: &str| {
        let project = Project::new(Some(&format!(
            "format = \"t3dd.settings.v1\"\n[values]\n{values}\n"
        )));
        project
            .launch(&[], &[])
            .boot_steps()
            .contains(&BootStep::TopologyReread)
    };
    assert!(!reread(""), "the default read once");
    assert!(reread("\"task.topology.same_level_ratio\" = 0.8"));
    assert!(!reread("\"task.throttle.calibration_runs\" = 5"));
}

#[test]
fn scheduler_has_no_frame_period_without_a_track() {
    let _alone = alone();
    let project = Project::new(None);
    let host = project.launch(&[], &[]);
    assert_eq!(
        host.scheduler().budgets(),
        (NanoDuration(0), NanoDuration(0))
    );
}

#[test]
fn energy_state_follows_power_facts() {
    let _alone = alone();
    let project = Project::new(None);
    let mut host = project.launch(&["--fact", "power.low_power_mode=false"], &[]);
    assert!(!host.scheduler().status().jobs.paused_for_low_power);
    // Means withdrawn apply at once: the next lot passes the new state.
    let facts = FactSet::new().with(
        t3dd_settings::fact_names::POWER_LOW_POWER_MODE,
        FactValue::Bool(true),
    );
    assert!(
        host.settings_service()
            .push(SettingsEntry::Facts(facts))
            .is_ok()
    );
    host.service_loop().lot();
    assert!(host.scheduler().status().jobs.paused_for_low_power);
    drop(host);
    let started = project.launch(&["--fact", "power.low_power_mode=true"], &[]);
    assert!(started.scheduler().status().jobs.paused_for_low_power);
}

impl Served {
    /// Ends the loop and gives the host back.
    fn end(mut self) -> RunningHost {
        match self.stop() {
            Some(Ok(host)) => host,
            _ => panic!("the loop ends"),
        }
    }
}

/// What a loop did between two rests woken by hand: each lot follows a sleep it woke from. A
/// loop that turns without a sleep, or that runs a lot too many for a wake, fails here.
fn assert_one_lot_per_sleep(before: RestCounts, after: RestCounts) {
    let lots = after.lots - before.lots;
    let sleeps = after.sleeps - before.sleeps;
    assert!(
        lots <= sleeps,
        "at most one lot per sleep: {lots} lots, {sleeps} sleeps"
    );
}

/// What a loop did between two rests the journal woke: it was woken, and ran no lot and
/// counted no sleep; its drain was posted on its way back to sleep, and took the record. A wake
/// of the journal that raises the mark of the loop runs a lot, and fails here.
fn assert_woken_by_the_journal_alone(before: RestCounts, after: RestCounts, record: RecordAtRest) {
    assert!(
        after.journal_wakes > before.journal_wakes,
        "the journal woke the loop: {before:?} then {after:?}"
    );
    assert_eq!(
        (after.lots, after.sleeps),
        (before.lots, before.sleeps),
        "a wake of the journal runs no lot and counts no sleep: {before:?} then {after:?}"
    );
    assert!(
        record.in_history(),
        "a loss: the loop rests, and the record is not in the history: {after:?}"
    );
}

/// The rounds of the test of the rest: a wake of the loop by hand, then a record of the
/// journal, by turns.
const REST_ROUNDS: usize = 6;

#[test]
fn service_only_loop_sleeps_at_rest() {
    let _alone = alone();
    let project = Project::new(None);
    let mut host = project.launch(&["--set", "memory.pressure.poll_interval_ms=0"], &[]);
    // Nothing is due: no period wakes the loop, only a wake runs a lot.
    assert_eq!(host.service_loop().next_due(), None);
    let served = Served::start(host);
    for round in 0..REST_ROUNDS {
        if round % 2 == 0 {
            let before = counts_at_rest(&served.state, "the rest of the loop");
            served.waker.wake();
            wait_for("the lot of the wake", || served.state.lots() > before.lots);
            let after = counts_at_rest(&served.state, "the rest after the lot of the wake");
            assert_one_lot_per_sleep(before, after);
        } else {
            // The journal wakes the loop of the host that runs, which posts the drain and
            // sleeps again: its own records (its drain) never wake it into a lot.
            let (before, record) =
                a_record_wakes_the_loop_at_rest(&served.state, "the rest of the loop");
            let after = counts_at_rest(&served.state, "the rest after the record, drained");
            assert_woken_by_the_journal_alone(before, after, record);
        }
    }
    drop(served.end());
}

#[test]
fn a_host_launched_after_another_is_woken_by_the_journal() {
    let _alone = alone();
    let project = Project::new(None);
    let arguments = ["--set", "memory.pressure.poll_interval_ms=0"];
    // A first host, served, then stopped: its hold of the waker of the journal is let go.
    let first = Served::start(project.launch(&arguments, &[]));
    let _rested = counts_at_rest(&first.state, "the rest of the first host");
    drop(first.end());
    // The next host of the process. Records of its own wait at its first lot: a loop that
    // falls asleep leaving them in the rings never comes to rest.
    let next = project.launch(&arguments, &[]);
    t3dd_journal::journal!(
        info,
        "test.next",
        "a record written before the next host serves"
    );
    let next = Served::start(next);
    // Asleep, nothing due: only the journal can wake it now.
    let (before, record) = a_record_wakes_the_loop_at_rest(
        &next.state,
        "the rest of the next host, its records drained",
    );
    // Back at rest, the record drained, by the drain the loop posted on its way back to sleep
    // or by the one still on its way, and no lot run.
    let after = counts_at_rest(&next.state, "the rest of the next host after the record");
    assert_woken_by_the_journal_alone(before, after, record);
    drop(next.end());
}

#[test]
fn a_thread_that_ends_at_rest_leaves_the_loop_at_rest() {
    let _alone = alone();
    let project = Project::new(None);
    let served =
        Served::start(project.launch(&["--set", "memory.pressure.poll_interval_ms=0"], &[]));
    let before = counts_at_rest(&served.state, "the rest of the loop");
    // A thread that makes its ring and ends without a record, as a worker of a host stopped
    // earlier that ends late, at a rest of the host that runs now: its end marks its ring,
    // wakes nothing, and the loop rests on (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
    let ending = std::thread::spawn(|| {
        t3dd_journal::register_current_thread()
            .ok()
            .and_then(|()| t3dd_journal::test_support::ring_thread_of_the_current_thread())
    });
    let thread = ending.join().ok().flatten();
    assert!(thread.is_some(), "the thread makes its ring and ends");
    // Its end marked its own ring: no drain runs at rest to take it.
    assert!(
        thread.is_some_and(t3dd_journal::test_support::ring_marked_by_its_end),
        "the end of the thread marks its ring"
    );
    let after = counts_at_rest(&served.state, "the rest after the end of a thread");
    assert_eq!(
        after, before,
        "the end of a thread runs no lot, wakes nothing and posts no drain"
    );
    drop(served.end());
}

/// A record from a thread of its own: its ring is new and empty, so that the record takes the
/// wake of the journal when it is armed.
fn write_from_a_new_ring() {
    let writer = std::thread::spawn(|| {
        t3dd_journal::journal!(info, "test.next", "a record of a new ring");
    });
    assert!(writer.join().is_ok(), "the writer ends");
}

/// Once the loop of `state` rests, raises `flag` and gives the loop, which runs on the thread
/// that calls this, a return of its park with nothing to do, as the system may give one: the
/// loop leaves its park without a lot, the wake of the journal still armed. The loop runs on
/// the thread of the test, which lives on once the loop ends: the end of a thread that wrote a
/// record takes the armed wake of the journal, and would hide one left armed. The thread
/// returned says whether the loop came to rest.
fn at_rest_raise_and_return_from_park(
    state: &Arc<HostState>,
    flag: &Arc<AtomicBool>,
) -> std::thread::JoinHandle<bool> {
    let (state, flag) = (Arc::clone(state), Arc::clone(flag));
    let loop_thread = std::thread::current();
    std::thread::spawn(move || {
        let rested = look_for(|| RestLook::of(&state).at_rest().then_some(())).is_some();
        flag.store(true, Ordering::Release);
        loop_thread.unpark();
        rested
    })
}

#[test]
fn a_loop_that_ends_at_rest_leaves_the_wake_disarmed() {
    let _alone = alone();
    let project = Project::new(None);
    let arguments = ["--set", "memory.pressure.poll_interval_ms=0"];
    let mut first = project.launch(&arguments, &[]);
    let done = Arc::new(AtomicBool::new(false));
    // The end asked at rest: the loop leaves from its rest, without a lot.
    let ending = at_rest_raise_and_return_from_park(first.state(), &done);
    first
        .service_loop()
        .run_until(&|_| done.load(Ordering::Acquire));
    assert!(
        matches!(ending.join(), Ok(true)),
        "the first host came to rest"
    );
    assert!(
        !t3dd_journal::idle_wake_armed(),
        "a loop that ended at rest leaves the wake of the journal armed"
    );
    drop(first);
    // The next host of the process, not served yet: a record written before its first rest
    // wakes nothing and counts nothing.
    let next = project.launch(&arguments, &[]);
    write_from_a_new_ring();
    assert_eq!(
        next.state().journal_wakes(),
        0,
        "a record written before the first rest of the next host woke it"
    );
    let next = Served::start(next);
    let _rested = counts_at_rest(&next.state, "the first rest of the next host");
    drop(next.end());
}

#[test]
fn a_loop_that_panics_at_rest_leaves_the_wake_disarmed() {
    let _alone = alone();
    let project = Project::new(None);
    let arguments = ["--set", "memory.pressure.poll_interval_ms=0"];
    let mut host = project.launch(&arguments, &[]);
    let panics = Arc::new(AtomicBool::new(false));
    // At rest, the question of the end panics at the return of the park: the loop unwinds from
    // its rest, without a lot.
    let panicking = at_rest_raise_and_return_from_park(host.state(), &panics);
    let unwound = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        host.service_loop().run_until(&|_| {
            assert!(
                !panics.load(Ordering::Acquire),
                "the end of the loop panics at rest"
            );
            false
        });
    }));
    assert!(
        matches!(panicking.join(), Ok(true)),
        "the host came to rest"
    );
    assert!(unwound.is_err(), "the loop unwound");
    assert!(
        !t3dd_journal::idle_wake_armed(),
        "a loop that panicked at rest leaves the wake of the journal armed"
    );
    drop(host);
}

#[test]
fn a_second_running_host_is_refused() {
    let _alone = alone();
    let project = Project::new(None);
    let arguments = ["--set", "memory.pressure.poll_interval_ms=0"];
    let running = Served::start(project.launch(&arguments, &[]));
    let _rested = counts_at_rest(&running.state, "the rest of the running host");
    let said = match start(project.launching(&arguments, &[])) {
        Ok(_) => panic!("a second host starts while one runs"),
        Err(error) => t3dd_engine::error_text(&error),
    };
    assert!(
        said.contains("engine.host_already_running") && said.contains("tool, headless"),
        "the refusal names the host that runs: {said}"
    );
    // Nothing of the running host was touched: the journal still wakes its loop.
    let (before, record) = a_record_wakes_the_loop_at_rest(
        &running.state,
        "the rest of the running host after the refusal",
    );
    let after = counts_at_rest(&running.state, "the rest after the record");
    assert_woken_by_the_journal_alone(before, after, record);
    // Once it stops, the next host starts.
    drop(running.end());
    drop(project.launch(&arguments, &[]));
}

/// The calls a test deposits one after the other while the loop goes to sleep: each one that
/// came while the loop was deciding to sleep and was missed would never be answered.
const DEPOSITS: u32 = 256;

#[test]
fn no_deposit_is_missed_by_the_loop_asleep() {
    let _alone = alone();
    let project = Project::new(None);
    // No reading of the pressure, no due: only a deposit can wake the loop.
    let host = project.launch(&["--set", "memory.pressure.poll_interval_ms=0"], &[]);
    let commands = Arc::clone(host.commands());
    let served = Served::start(host);
    let mut source = interface_person();
    let mut answers = t3dd_command::test_support::KeptAnswers::default();
    for _ in 0..DEPOSITS {
        // Asleep before each deposit, or about to be: the deposit races the sleep.
        // A global read is queued.
        let invocation = t3dd_command::test_support::queued(commands.call(
            &mut source,
            CallRequest::json(GetCommand::NAME, r#"{"names":["name.max_bytes"]}"#),
        ));
        wait_for("the answer of a deposit that wakes the loop asleep", || {
            answers.take_final(&commands, invocation).is_some()
        });
    }
    assert!(
        served.state.sleeps() >= 1,
        "the loop slept between the deposits"
    );
    drop(served.end());
}

/// The values of `--set` that read the pressure of the memory every `interval_ms`, at rest as in
/// play.
fn pressure_every(interval_ms: u32) -> (String, String) {
    (
        format!("memory.pressure.poll_interval_ms={interval_ms}"),
        format!("memory.pressure.idle_poll_max_ms={interval_ms}"),
    )
}

/// `pressure_every` at the longest interval.
fn slowest_pressure() -> (String, String) {
    pressure_every(t3dd_alloc::settings::PRESSURE_POLL_INTERVAL_MS_HIGHEST)
}

#[test]
fn service_only_lot_allocates_nothing_when_nothing_changes() {
    let _alone = alone();
    let project = Project::new(None);
    // The pressure read at its longest interval: the lots measured first are far from its due,
    // whatever the load of the machine.
    let (interval, ceiling) = slowest_pressure();
    let pressure = ["--set", &interval, "--set", &ceiling];
    // In both kinds of host: the facade holds the main track, or the program does
    // (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`), whose lot plays no boundary and makes nothing again
    // for it.
    let settled_lot_allocates_nothing = |host: &mut RunningHost, holder: &str| {
        // The first lots take what they keep: the first reading, the drains of the journal.
        for _ in 0..SETTLE_ROUNDS {
            host.service_loop().lot();
        }
        let between = allocations_of!(|| {
            host.service_loop().lot();
        });
        assert_eq!(
            between, 0,
            "a lot where nothing changes allocates nothing, the main track held by the {holder}"
        );
    };
    let mut host = started(start(program::program_launch(
        &project,
        &pressure,
        program::PROGRAM,
    )));
    settled_lot_allocates_nothing(&mut host, "program");
    drop(host);
    let mut host = project.launch(&pressure, &[]);
    settled_lot_allocates_nothing(&mut host, "facade");
    // Then at its shortest interval, which does not grow at rest: a whole round of the loop at
    // rest is a lot, the sleep until the due of the pressure, and the lot of the due. The
    // reading of the system is the allocator's own: the round adds nothing to it while the
    // level of the pressure stays (a change gives a fact to push: the round is taken again)
    // and the memory the process may use stays, as it does on a machine whose container is
    // not resized during the test.
    let shortest = t3dd_alloc::settings::PRESSURE_POLL_INTERVAL_MS_LOWEST.to_string();
    // The interval first: the ceiling at rest is never under it.
    for name in [
        MemoryPressureSettings::POLL_INTERVAL_MS_NAME,
        MemoryPressureSettings::IDLE_POLL_MAX_MS_NAME,
    ] {
        set_done(&mut host, name, &shortest);
    }
    let reading = probe_allocations();
    let lot = host.service_loop();
    lot.run_until(&|lot| lot.next_pressure_reading().is_some());
    let mut rounds = 0;
    loop {
        let level = t3dd_alloc::pressure();
        let due = lot.next_pressure_reading();
        let round = allocations_of!(|| {
            lot.run_until(&|lot| lot.next_pressure_reading() != due);
        });
        if t3dd_alloc::pressure() == level {
            assert_eq!(
                round, reading,
                "a round of the loop where nothing changes allocates nothing but the reading of the system"
            );
            break;
        }
        rounds += 1;
        assert!(rounds < SETTLE_ROUNDS, "the pressure never stays");
    }
}

/// Without a worker of service, the loop plays the work of the service itself: attached once in a
/// run, its rounds at rest allocate nothing but the reading of the pressure. Fault posed: the
/// player attached anew at each slice → an arena made at each round.
#[test]
fn service_only_rest_without_a_worker_allocates_nothing() {
    // Fixed (test): the rounds of the longer run, past the one of the shorter.
    const MORE_ROUNDS: u64 = 3;
    let _alone = alone();
    let project = Project::new(None);
    let (interval, ceiling) =
        pressure_every(t3dd_alloc::settings::PRESSURE_POLL_INTERVAL_MS_LOWEST);
    let mut host = project.launch(
        &[
            "--set",
            &interval,
            "--set",
            &ceiling,
            "--set",
            "task.service_workers=0",
        ],
        &[],
    );
    let reading = probe_allocations();
    let lot = host.service_loop();
    // A run of the loop until its pressure was read `rounds` times.
    let mut run = |rounds: u64| {
        let due = core::cell::Cell::new(lot.next_pressure_reading());
        let read = core::cell::Cell::new(0);
        allocations_of!(|| {
            lot.run_until(&|lot| {
                let next = lot.next_pressure_reading();
                if due.replace(next) != next {
                    read.set(read.get() + 1);
                }
                read.get() >= rounds
            });
        })
    };
    // What the start left is played, and every ring made.
    let _settled = run(SETTLE_ROUNDS);
    for _ in 0..SETTLE_ROUNDS {
        let level = t3dd_alloc::pressure();
        let (one, more) = (run(1), run(1 + MORE_ROUNDS));
        // A change of the pressure gives a fact to push: the runs are taken again.
        if t3dd_alloc::pressure() == level {
            assert_eq!(
                more,
                one + MORE_ROUNDS * reading,
                "a round at rest without a worker of service allocates more than the reading"
            );
            return;
        }
    }
    panic!("the pressure never stays");
}

/// The allocations one reading of the pressure of the system makes, in the allocator.
fn probe_allocations() -> u64 {
    let memory =
        t3dd_alloc::read_machine_memory_facts(t3dd_alloc::settings::DEFAULT_UNREAD_TOTAL_BYTES);
    let values = t3dd_alloc::MemorySettingsValues::with_rules(&t3dd_alloc::MemoryRuleFacts {
        page_bytes: memory.page_bytes,
        allowed_bytes: memory.allowed_bytes,
        device_class: t3dd_alloc::DeviceClass::Desktop,
        os: std::env::consts::OS,
    });
    let mut watcher =
        match t3dd_alloc::PressureWatcher::new(&values, memory.total_bytes, memory.allowed_bytes) {
            Ok(watcher) => watcher,
            Err(refused) => panic!("the watcher of the pressure is made: {refused}"),
        };
    let _first = watcher.poll(true);
    allocations_of!(|| {
        let _read = watcher.poll(true);
    })
}

/// Rounds of the loop a test lets pass before it measures: the readings and the drains of
/// the start are over.
const SETTLE_ROUNDS: u64 = 8;

/// The calls of the program a test deposits and its window plays.
const PROGRAM_DEPOSITS: usize = 100;

/// The wakes the registry gave the loop of the host, as `engine.host.status` reads them.
fn loop_wakes(registry: &t3dd_command::Registry) -> Result<u64, String> {
    status_count(registry, "wakes")
}

/// The count `field` of `engine.host.status`.
fn status_count(registry: &t3dd_command::Registry, field: &str) -> Result<u64, String> {
    let status = t3dd_command::test_support::answer_json(
        registry,
        &mut interface_person(),
        CallRequest::json("engine.host.status", "{}"),
    )
    .ok_or("engine.host.status answers at once")?;
    // A whole of 64 bits is written as a text.
    status["result"][field]
        .as_str()
        .and_then(|count| count.parse().ok())
        .ok_or_else(|| format!("engine.host.status gives its {field}: {status}"))
}

/// In a host whose program holds the main track, calls of the program deposited and played by its
/// window add no lot to the loop of the service, and none calls its wake: what touches the track
/// wakes the program alone (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`). Fault posed: the own wake
/// of the track not set → each deposit wakes the loop and runs a lot for nothing.
#[test]
fn a_program_deposit_wakes_no_lot_of_the_service() {
    let _alone = alone();
    let project = Project::new(None);
    let mut host = program::program_host(&project, &[]);
    let boundary = host.service_loop().boundary();
    let state = Arc::clone(host.state());
    let (code, _report) = program::serve_program(host, move |served| {
        let window = program::open_window(&served, boundary, program::Plays::OfItself)?;
        let registry = served.commands();
        let before = counts_at_rest(&state, "the loop at rest before the deposits");
        let wakes = loop_wakes(&registry)?;
        let mut source = interface_person();
        let mut answers = t3dd_command::test_support::KeptAnswers::default();
        for _ in 0..PROGRAM_DEPOSITS {
            let invocation = t3dd_command::test_support::queued(registry.call(
                &mut source,
                CallRequest::json(AddCommand::NAME, r#"{"by": 1}"#),
            ));
            program::answer_of(&registry, &mut answers, invocation)?;
        }
        let after = counts_at_rest(&state, "the loop at rest after the deposits");
        let woken = loop_wakes(&registry)?;
        if after.lots != before.lots || woken != wakes {
            return Err(format!(
                "the deposits of the program ran lots or woke the loop: {before:?} then {after:?}, {wakes} wakes then {woken}"
            ));
        }
        window.end(program::WindowEnd::Close).map(drop)
    });
    assert_eq!(code, std::process::ExitCode::SUCCESS);
}

/// Fixed (test): how long the calls before a stop may stay stuck before the stop passes them
/// (`command.stop_wait_max_ms`): short, so that the test waits little, far past the few
/// boundaries the test plays.
const STOP_WAIT_OF_THE_TEST_MS: u64 = 250;

/// Fixed (test): the rounds of calls and boundaries that fill the tables of the main track, the
/// outbound queue being full: the queue, then the tables, at the least capacities, take three.
const FILL_ROUNDS_MOST: u32 = 8;

/// Fixed (test): the sleeps of the loop counted from the arming of the due of the stop to two
/// dues later, at most: the due of the stop runs no lot and counts no sleep.
const SLEEPS_PAST_THE_DUE_MOST: u64 = 2;

/// A host whose program holds the main track, its queues at their least capacities (which the
/// project gives) and `command.stop_wait_max_ms` at `wait_ms`, on a project of its own, kept with
/// it.
fn host_whose_stop_waits(wait_ms: u64) -> (Project, RunningHost) {
    let queues = format!(
        "format = \"t3dd.settings.v1\"\n[values]\n\"command.inbound_capacity\" = {}\n\"command.outbound_capacity\" = {}\n",
        t3dd_command::settings::bounds::INBOUND_CAPACITY_LEAST,
        t3dd_command::settings::bounds::OUTBOUND_CAPACITY_LEAST
    );
    let project = Project::new(Some(&queues));
    let wait = format!("command.stop_wait_max_ms={wait_ms}");
    let host = program::program_host(&project, &["--set", &wait]);
    (project, host)
}

/// Holds the stop of the host behind stuck calls: the outbound queue, which nobody reads, then the
/// tables of the track, then its queue, filled; `engine.stop` deposited; a boundary of `window`
/// that finds it held and arms the due of the wait. That due.
fn hold_the_stop(
    registry: &t3dd_command::Registry,
    window: &program::Window,
) -> Result<t3dd_base::Nanos, String> {
    let mut source = interface_person();
    let mut fill = || {
        while let t3dd_command::CallTicket::Queued(_) = registry.call(
            &mut source,
            CallRequest::json(AddCommand::NAME, r#"{"by": 1}"#),
        ) {}
    };
    let mut rounds = 0;
    loop {
        fill();
        if window.play()?.applied == 0 {
            break;
        }
        rounds += 1;
        if rounds > FILL_ROUNDS_MOST {
            return Err(String::from("the tables of the track never fill"));
        }
    }
    fill();
    let t3dd_command::CallTicket::Queued(_stop) = registry.call(
        &mut interface_person(),
        CallRequest::json(EngineStopCommand::NAME, "{}"),
    ) else {
        return Err(String::from("the stop takes its own place"));
    };
    window.play()?;
    registry
        .stop_due()
        .ok_or_else(|| String::from("a due of the stop is armed"))
}

/// Waits until the own wake of the track of `window` was called more than `before` times, within
/// `limit`.
fn woken_past(
    window: &program::Window,
    before: u64,
    limit: std::time::Duration,
    what: &str,
) -> Result<(), String> {
    let woken =
        t3dd_base::test_support::until_within(limit, std::time::Duration::ZERO, &mut || {
            window.seen.wakes.load(Ordering::SeqCst) > before
        });
    woken
        .then_some(())
        .ok_or_else(|| format!("{what} does not wake the track of the program within {limit:?}"))
}

/// Fixed (test): how soon after the boundary that armed it a due of the stop wakes the track:
/// many times the wait of the test, far under what anything else of the host would take to wake
/// the loop asleep (a wake of the journal, which might read it by chance).
const DUE_WAKES_WITHIN: std::time::Duration =
    std::time::Duration::from_millis(STOP_WAIT_OF_THE_TEST_MS * 20);

/// In a host whose program holds the main track, a stop held behind stuck calls, the window not
/// playing its boundary: at the due of `command.stop_wait_max_ms`, the wake of the track is called
/// once, the loop of the service runs no lot, and its sleeps, from the arming to two dues later,
/// stay at most two. Fault posed: the sleep that keeps `stop_due` in place of what
/// `stop_due_or_wake` gives → the loop runs again without end on a due past.
#[test]
fn the_stop_due_wakes_the_program_track_and_runs_no_lot() {
    let _alone = alone();
    let (_project, mut host) = host_whose_stop_waits(STOP_WAIT_OF_THE_TEST_MS);
    let boundary = host.service_loop().boundary();
    let state = Arc::clone(host.state());
    let (code, _report) = program::serve_program(host, move |served| {
        let window = program::open_window(&served, boundary, program::Plays::WhenTold)?;
        let registry = served.commands();
        let due = hold_the_stop(&registry, &window)?;
        // Read at once: the due may come while the loop is looked at.
        let wakes = || window.seen.wakes.load(Ordering::SeqCst);
        let own = wakes();
        let before = counts_at_rest(&state, "the loop at rest before the due");
        woken_past(&window, own, DUE_WAKES_WITHIN, &format!("the due {due:?}"))?;
        // A second due later: the loop has slept through it too.
        std::thread::sleep(std::time::Duration::from_millis(STOP_WAIT_OF_THE_TEST_MS));
        let after = counts_at_rest(&state, "the loop at rest two dues later");
        let slept = after.sleeps.saturating_sub(before.sleeps);
        if after.lots != before.lots || slept > SLEEPS_PAST_THE_DUE_MOST || wakes() != own + 1 {
            return Err(format!(
                "past the due: {before:?} then {after:?}, {} wakes of the track",
                wakes() - own
            ));
        }
        // Closed, the track lets the stop pass.
        window.end(program::WindowEnd::Close).map(drop)
    });
    assert_eq!(code, std::process::ExitCode::SUCCESS);
}

/// The due of the stop past and the track woken for it, a client takes an answer, and the next
/// boundary moves the calls before the stop: it arms a new due, and the track is woken at that one
/// too, the loop asleep without any due since the first. Fault posed: the boundary that wakes the
/// loop only for a due where none was → the new due never read, the track never woken again.
#[test]
fn a_due_moved_by_a_boundary_wakes_the_track_again() {
    let _alone = alone();
    let (_project, mut host) = host_whose_stop_waits(STOP_WAIT_OF_THE_TEST_MS);
    let boundary = host.service_loop().boundary();
    let (code, _report) = program::serve_program(host, move |served| {
        let window = program::open_window(&served, boundary, program::Plays::WhenTold)?;
        let registry = served.commands();
        let first = hold_the_stop(&registry, &window)?;
        let own = window.seen.wakes.load(Ordering::SeqCst);
        woken_past(&window, own, DUE_WAKES_WITHIN, "the first due")?;
        // A client takes an answer: room for one, which the next boundary moves on.
        registry
            .take_outbound()
            .ok_or_else(|| String::from("an answer waits in the outbound queue"))?;
        window.play()?;
        let second = registry.stop_due();
        if second.is_none() || second == Some(first) {
            return Err(format!(
                "the boundary that moved the calls arms a new due: {first:?} then {second:?}"
            ));
        }
        woken_past(
            &window,
            window.seen.wakes.load(Ordering::SeqCst),
            DUE_WAKES_WITHIN,
            "the second due",
        )?;
        window.end(program::WindowEnd::Close).map(drop)
    });
    assert_eq!(code, std::process::ExitCode::SUCCESS);
}

/// Fixed (test): the answers a slow reader takes, one per boundary, while the due of the stop is
/// ahead: far fewer boundaries than the wait of the test lasts.
const SLOW_READER_TAKES: usize = 8;

/// Fixed (test): how far ahead the due of the stop must be for a boundary of the slow reader to
/// be played: half the wait of the test, far longer than a boundary.
const AHEAD_MARGIN_NS: u64 = STOP_WAIT_OF_THE_TEST_MS * t3dd_base::NS_PER_MS / HALF;

/// Fixed (math): a half.
const HALF: u64 = 2;

/// A slow reader that takes an answer at each image of the program, the stop held: each boundary
/// moves the calls before the stop and arms a new due, while the one before is still ahead — the
/// loop wakes at it and reads the new one —: no wake of the loop for those (DEC-080), only for the
/// first due, and for a due armed once the one before passed. Fault posed: the loop woken at each
/// due that changes → one wake of the service per image.
#[test]
fn a_slow_reader_wakes_the_loop_once_per_due() {
    let _alone = alone();
    let (_project, mut host) = host_whose_stop_waits(STOP_WAIT_OF_THE_TEST_MS);
    let boundary = host.service_loop().boundary();
    let state = Arc::clone(host.state());
    let (code, _report) = program::serve_program(host, move |served| {
        let window = program::open_window(&served, boundary, program::Plays::WhenTold)?;
        let registry = served.commands();
        hold_the_stop(&registry, &window)?;
        let armed = state.due_wakes();
        let clock = registry.clock();
        let mut moved_ahead = 0;
        for _ in 0..SLOW_READER_TAKES {
            // Played only with the due before far enough ahead that it cannot pass during the
            // boundary, whatever the load of the machine: then no wake is due.
            let before = registry.stop_due();
            if before.is_none_or(|due| due.0.saturating_sub(clock.now().0) < AHEAD_MARGIN_NS) {
                break;
            }
            registry
                .take_outbound()
                .ok_or_else(|| String::from("an answer waits in the outbound queue"))?;
            window.play()?;
            moved_ahead += u32::from(registry.stop_due() != before);
        }
        if moved_ahead == 0 {
            return Err(String::from("no boundary moved the calls before the stop"));
        }
        let woken = state.due_wakes().saturating_sub(armed);
        if woken != 0 {
            return Err(format!(
                "{moved_ahead} dues armed while the one before was ahead woke the loop {woken} times"
            ));
        }
        window.end(program::WindowEnd::Close).map(drop)
    });
    assert_eq!(code, std::process::ExitCode::SUCCESS);
}

/// Fixed (test): the wait of the stop the host starts with in the test that lowers it: far past
/// what the test waits for a wake, so that only the lowered due wakes the track in time.
const STOP_WAIT_BEFORE_LOWERED_MS: u64 = 600_000;

/// Fixed (test): the rounds of one call and one boundary that fill the outbound queue and the
/// tables of the track, at their least capacities.
const ONE_BY_ONE_ROUNDS_MOST: u32 = 64;

/// Fixed (test): the calls behind the lowering of the wait, before the stop: the boundaries that
/// hand the lowering to node S2 and that arm the lowered due move some of them, and the stop stays
/// held behind the others.
const CALLS_AFTER_THE_LOWERING: usize = 4;

/// The stop held behind stuck calls under a long `command.stop_wait_max_ms`, the wait lowered
/// meanwhile (a `setting.set` among the calls before the stop, handed to node S2 as a client takes
/// answers): the boundary that moves the calls next arms a due earlier than the one before, still
/// ahead, and the loop is woken to read it, so that the track is woken at the new due. Fault
/// posed: the loop woken only for a due where none was ahead → the track woken at the old due,
/// minutes later.
#[test]
fn a_lowered_stop_wait_wakes_the_track_at_the_new_due() {
    let _alone = alone();
    let (_project, mut host) = host_whose_stop_waits(STOP_WAIT_BEFORE_LOWERED_MS);
    let boundary = host.service_loop().boundary();
    let state = Arc::clone(host.state());
    let (code, _report) = program::serve_program(host, move |served| {
        let window = program::open_window(&served, boundary, program::Plays::WhenTold)?;
        let registry = served.commands();
        let mut source = interface_person();
        let mut queued = |name: &str, args: &str| match registry
            .call(&mut source, CallRequest::json(name, args))
        {
            t3dd_command::CallTicket::Queued(_) => Ok(()),
            t3dd_command::CallTicket::Ready(answer) => {
                Err(format!("{name} is not queued: {answer:?}"))
            }
        };
        let add = r#"{"by": 1}"#;
        // One call at a time, each played, until the tables are full: one call left in the queue.
        let mut rounds = 0;
        loop {
            queued(AddCommand::NAME, add)?;
            if window.play()?.applied == 0 {
                break;
            }
            rounds += 1;
            if rounds > ONE_BY_ONE_ROUNDS_MOST {
                return Err(String::from("the tables of the track never fill"));
            }
        }
        let lowered = format!(
            r#"{{"name":"command.stop_wait_max_ms","value":"{STOP_WAIT_OF_THE_TEST_MS}"}}"#
        );
        queued(SetCommand::NAME, &lowered)?;
        for _ in 0..CALLS_AFTER_THE_LOWERING {
            queued(AddCommand::NAME, add)?;
        }
        queued(EngineStopCommand::NAME, "{}")?;
        // The stop held, its long due armed.
        window.play()?;
        let first = registry
            .stop_due()
            .ok_or_else(|| String::from("a due of the stop is armed"))?;
        let changed = status_count(&registry, "changed_lots")?;
        // Two answers taken, two boundaries: the call before the lowering, then the lowering
        // handed to node S2, which puts it in force.
        for _ in 0..2 {
            registry
                .take_outbound()
                .ok_or_else(|| String::from("an answer waits in the outbound queue"))?;
            window.play()?;
        }
        let in_force = look_for(|| {
            status_count(&registry, "changed_lots")
                .is_ok_and(|now| now > changed)
                .then_some(())
        });
        if in_force.is_none() {
            return Err(String::from("the lowered wait is not put in force"));
        }
        // The lot that counted the change puts it in force before its end: the loop at rest has
        // ended it.
        let _rest = counts_at_rest(&state, "the loop at rest, the lowered wait in force");
        let before = registry.stop_due();
        let armed = state.due_wakes();
        registry
            .take_outbound()
            .ok_or_else(|| String::from("an answer waits in the outbound queue"))?;
        window.play()?;
        // Past the wake the take of an answer gives the track: only the due wakes it now.
        let own = window.seen.wakes.load(Ordering::SeqCst);
        let lowered_due = registry.stop_due();
        if lowered_due.is_none() || lowered_due >= before || before.is_none_or(|due| due < first) {
            return Err(format!(
                "a due earlier than the one before: {first:?}, {before:?}, then {lowered_due:?}"
            ));
        }
        woken_past(&window, own, DUE_WAKES_WITHIN, "the lowered due")?;
        if state.due_wakes() <= armed {
            return Err(String::from("the loop is not woken for the lowered due"));
        }
        window.end(program::WindowEnd::Close).map(drop)
    });
    assert_eq!(code, std::process::ExitCode::SUCCESS);
}

/// The lots that sort an event each while the allocations are counted: fewer than the places of
/// a ring (`event.ring_capacity`), so that none is let go.
const SORTED_LOTS: usize = 4;

/// After the first event of a topic, which makes its ring, lots of the loop that sort its events
/// allocate nothing (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`): the loop sorts them itself, and
/// a reader finds them numbered. Fault posed: a table made again at each sorting → counted.
#[test]
fn sorting_allocates_nothing_once_the_ring_of_the_topic_is_made() {
    let _alone = alone();
    let project = Project::new(None);
    // The pressure read at its longest interval, as in the lot where nothing changes: no lot
    // measured reads it.
    let (interval, ceiling) = slowest_pressure();
    let mut host = project.launch(&["--set", &interval, "--set", &ceiling], &[]);
    let commands = Arc::clone(host.commands());
    let Some(topic) = commands.topic("job.finished") else {
        panic!("the topic is declared");
    };
    // Read, so that its events are kept: the test reads what the loop numbered.
    let mut heard = Heard::sorted_by_the_host(&commands, &["job.finished"])
        .unwrap_or_else(|said| panic!("{said}"));
    let emit = || {
        commands.emit(
            topic,
            TrackId::MAIN,
            t3dd_base::TickIndex(0),
            t3dd_command::InvocationId::NONE,
            [1; t3dd_command::EVENT_PAYLOAD_WORDS],
        )
    };
    // The first event makes the ring of the topic; the first lots take what they keep.
    assert!(emit(), "the event is emitted");
    for _ in 0..SETTLE_ROUNDS {
        host.service_loop().lot();
    }
    assert_eq!(
        heard.all(&commands, 1).len(),
        1,
        "the loop numbered the first event"
    );
    let lots = allocations_of!(|| {
        for _ in 0..SORTED_LOTS {
            let _emitted = emit();
            host.service_loop().lot();
        }
    });
    assert_eq!(
        lots, 0,
        "a lot that sorts the events of a topic whose ring is made allocates nothing"
    );
    assert_eq!(
        heard.all(&commands, SORTED_LOTS + 1).len(),
        SORTED_LOTS + 1,
        "each lot numbered its event"
    );
}

/// The loop of `host` runs its lots within `budget_us` microseconds, and the boundary it plays
/// steps by that budget.
fn assert_lot_budget(host: &mut RunningHost, budget_us: u64) {
    let lot = host.service_loop();
    assert_eq!(lot.lot_budget(), NanoDuration::from_micros(budget_us));
    assert_eq!(
        lot.boundary().0.step_ns,
        NanoDuration::from_micros(budget_us).0
    );
}

#[test]
fn service_only_lot_budget_follows_its_setting() {
    let _alone = alone();
    let project = Project::new(None);
    let mut host = project.launch(&[], &[]);
    assert_eq!(
        host.service_loop().lot_budget(),
        NanoDuration::from_micros(LOT_BUDGET_US_UNTIL_RATE)
    );
    drop(host);
    let budget_us = 500_u64;
    let mut host = project.launch(
        &[
            "--set",
            &format!("engine.service_only.lot_budget_us={budget_us}"),
        ],
        &[],
    );
    assert_lot_budget(&mut host, budget_us);
}

#[test]
fn service_only_settings_follow_a_write() {
    let _alone = alone();
    let project = Project::new(None);
    let mut host = project.launch(&["--set", "memory.pressure.poll_interval_ms=0"], &[]);
    assert_eq!(host.service_loop().next_pressure_reading(), None);
    let budget_us = 500_u64;
    set_done(
        &mut host,
        t3dd_engine::settings::foundation::ServiceOnlySettings::LOT_BUDGET_US_NAME,
        &budget_us.to_string(),
    );
    assert_lot_budget(&mut host, budget_us);
    // The reading of the pressure, turned on in a run, is due again.
    set_done(
        &mut host,
        MemoryPressureSettings::POLL_INTERVAL_MS_NAME,
        "100",
    );
    assert!(host.service_loop().next_pressure_reading().is_some());
}

#[test]
fn boundary_reader_reads_the_declared_sets() {
    let hz = core::num::NonZeroU32::new(120).unwrap_or(core::num::NonZeroU32::MIN);
    let (budget, play) = (BOUNDARY_READER.read)(
        &CommandSettings::default(),
        &CommandPlaySettings::default(),
        t3dd_base::Rate::whole(hz.get()),
    );
    assert_eq!(play, t3dd_command::PlayLimits::with_rules(hz));
    assert_eq!(
        budget,
        t3dd_command::BoundaryBudget::with_defaults(t3dd_base::NS_PER_SECOND / u64::from(hz.get()))
    );
    // Every value of the set reaches the rules of the commands, at a rate that is not whole:
    // each value is not its default, so that one left behind is seen.
    let given = CommandPlaySettings {
        max_per_second: 31,
        max_per_tick: Some(9),
        max_lead_ms: 375,
        late_policy: t3dd_command::LatePolicy::Drop,
        max_players: 3,
        pending_capacity: Some(100),
        seq_sources_per_player: 2,
        held_per_player: 7,
        pair_queue_capacity: Some(32),
        log_capacity: Some(48),
    };
    let ntsc = match t3dd_base::Rate::new(30_000, 1001) {
        Ok(rate) => rate,
        Err(error) => panic!("a rate of the test: {error:?}"),
    };
    let (_, play) = (BOUNDARY_READER.read)(&CommandSettings::default(), &given, ntsc);
    let values = t3dd_command::PlayValues {
        max_per_second: 31,
        max_per_tick: Some(9),
        max_lead_ms: 375,
        late_policy: t3dd_command::LatePolicy::Drop,
        max_players: 3,
        pending_capacity: Some(100),
        seq_sources_per_player: 2,
        held_per_player: 7,
        pair_queue_capacity: Some(32),
        log_capacity: Some(48),
    };
    assert_eq!(play, t3dd_command::PlayLimits::from_values(values, ntsc));
    // Left empty, the rules of the commands give the two counts.
    let auto = CommandPlaySettings {
        max_per_tick: None,
        pending_capacity: None,
        ..given
    };
    let (_, play) = (BOUNDARY_READER.read)(&CommandSettings::default(), &auto, ntsc);
    let expected = t3dd_command::PlayLimits::from_values(
        t3dd_command::PlayValues {
            max_per_tick: None,
            pending_capacity: None,
            ..values
        },
        ntsc,
    );
    assert_eq!(play, expected);
    assert!(core::ptr::eq(BOUNDARY_READER.budget, CommandSettings::DECL));
    assert!(core::ptr::eq(
        BOUNDARY_READER.play,
        CommandPlaySettings::DECL
    ));
}

/// Serves `host` until its stop, the served host let go at once: the program ends in success,
/// and what the stop did.
fn served_to_the_end(host: RunningHost) -> StopReport {
    let (code, report) = host.serve_and_report(Box::new(|served| {
        drop(served);
        Ok(())
    }));
    assert_eq!(code, std::process::ExitCode::SUCCESS);
    report
}

#[test]
fn registry_ends_on_facade_thread() {
    let _alone = alone();
    let project = Project::new(None);
    let host = project.launch(&[], &[]);
    // The waited workers of the service family (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`) rest as those of
    // service do; read at the last moment the scheduler is reachable, as the serve stops it.
    let counts = host.scheduler().worker_counts();
    let service_workers = counts.service + counts.waited;
    let report = served_to_the_end(host);
    // The last handle of the registry went on the thread of the facade.
    assert!(report.registry_ended_here, "{report:?}");
    // The scheduler stopped, held by nobody; the only workers it did not wait for are workers
    // of service at rest, which leave on their own: every worker of frame has left.
    assert!(
        report.workers_left <= service_workers,
        "only workers of service at rest are left: {report:?}, {service_workers} of service"
    );
}

/// The stop of the host stops its scheduler from its own thread while another handle of it
/// lives — held by a task of service under way, as a command of `task.*` holds it while it
/// runs —: the task lets the handle go once it reads the stop written (a post refused by
/// `task.stopping`); the stop says the workers left, of service at rest only; the scheduler then
/// falls, with the registry on the thread of the host. What the stop waited for is read when it
/// returns: the task saw the stop written and ended. A stop that stops the scheduler only when
/// no other handle holds it (`Arc::try_unwrap`) stops nothing here, and returns while the task
/// still looks: neither holds.
#[test]
fn engine_stop_waits_while_a_task_command_holds_the_scheduler() {
    let _alone = alone();
    let project = Project::new(None);
    let host = project.launch(&[], &[]);
    let scheduler = Arc::clone(host.scheduler());
    let gone = Arc::downgrade(&scheduler);
    let began = Arc::new(AtomicBool::new(false));
    let saw_the_stop = Arc::new(AtomicBool::new(false));
    let ended = Arc::new(AtomicBool::new(false));
    let (noted_began, noted_stop, noted_ended) = (
        Arc::clone(&began),
        Arc::clone(&saw_the_stop),
        Arc::clone(&ended),
    );
    let held = Arc::clone(&scheduler);
    let posted = scheduler.spawn_boxed(
        t3dd_tasks::Band::Service,
        t3dd_tasks::TaskTraits::default(),
        Box::new(move |ctx| {
            noted_began.store(true, Ordering::Release);
            // Bounded by the wait of the tests (`look_for`, at most `TEST_WAIT_LIMIT`), never
            // panicking on its worker: past the bound, the test fails on what it reads.
            let stop = look_for(|| {
                let post = ctx.spawn_fixed(
                    &t3dd_tasks::test_support::DOES_NOTHING,
                    t3dd_tasks::TaskPayload::default(),
                    t3dd_tasks::Band::Service,
                );
                (post == Err(t3dd_tasks::TaskError::Stopping)).then_some(())
            });
            noted_stop.store(stop.is_some(), Ordering::Release);
            drop(held);
            noted_ended.store(true, Ordering::Release);
        }),
    );
    assert!(posted.is_ok(), "{posted:?}");
    // Read at the last moment the scheduler is held here: the waited workers of the service
    // family (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`) rest as those of service do.
    let counts = scheduler.worker_counts();
    let service_workers = counts.service + counts.waited;
    drop(scheduler);
    wait_for("the task that holds the scheduler began", || {
        began.load(Ordering::Acquire)
    });
    let report = served_to_the_end(host);
    assert!(
        report.workers_left <= service_workers,
        "only workers of service at rest are left: {report:?}, {service_workers} of service"
    );
    assert!(
        saw_the_stop.load(Ordering::Acquire),
        "the task never saw the stop"
    );
    assert!(
        ended.load(Ordering::Acquire),
        "the stop did not wait for the task"
    );
    assert!(gone.upgrade().is_none(), "the scheduler outlived the host");
    assert!(report.registry_ended_here, "{report:?}");
}

/// The counters of a server of the tests: they hold the registry, as those of a gate do.
struct HeldCounters {
    /// Held, never read: the hold is what the test is about.
    _registry: Arc<t3dd_command::Registry>,
}

impl t3dd_engine::ServerCounters for HeldCounters {
    fn unclaimed_envelopes(&self) -> u64 {
        0
    }
    fn router_rounds(&self) -> u64 {
        0
    }
    fn router_sleeps(&self) -> u64 {
        0
    }
    fn calls_waiting_for_a_place(&self) -> u64 {
        0
    }
}

/// The entries of the folder of the checkpoints `folder`: none when it does not exist.
fn checkpoint_entries(folder: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(folder)
        .map(|entries| {
            entries
                .filter_map(|entry| entry.ok().map(|entry| entry.path()))
                .collect()
        })
        .unwrap_or_default()
}

#[test]
fn a_counted_server_leaves_nothing_at_the_stop() {
    let _alone = alone();
    let project = Project::new(None);
    let host = project.launch(&[], &[]);
    // The folder the registry resolved, its one source.
    let folder = PathBuf::from(current::<JobSettings>(&host, JobSettings::DECL).checkpoint_dir);
    assert!(
        !checkpoint_entries(&folder).is_empty(),
        "the registry holds its folder of checkpoints, locked, while it runs"
    );
    let (code, report) = host.serve_and_report(Box::new(|served| {
        let counters: Arc<dyn t3dd_engine::ServerCounters> = Arc::new(HeldCounters {
            _registry: served.commands(),
        });
        assert!(served.count_server(&counters));
        Ok(())
    }));
    assert_eq!(code, std::process::ExitCode::SUCCESS);
    assert!(report.registry_ended_here, "{report:?}");
    let left = checkpoint_entries(&folder);
    assert!(left.is_empty(), "nothing is left of the registry: {left:?}");
}

#[test]
fn the_file_of_the_journal_is_closed_at_the_stop() {
    let _alone = alone();
    let project = Project::new(None);
    let (file, journal) = project.journal_file();
    let host = project.launch(&["--set", &journal], &[]);
    // Open and written before the stop.
    t3dd_journal::journal!(
        warn,
        t3dd_engine::CHANNEL,
        "a record written before the stop"
    );
    wait_for_line(&file, "before the stop", || {
        let _drained = t3dd_journal::drain();
    });
    let (_code, _report) = host.serve_and_report(Box::new(|_served| Ok(())));
    // Written after the stop: the file is closed, nothing reaches it.
    t3dd_journal::journal!(
        warn,
        t3dd_engine::CHANNEL,
        "a record written after the stop"
    );
    let _drained = t3dd_journal::drain();
    let written = std::fs::read_to_string(&file).unwrap_or_default();
    assert!(!written.contains("after the stop"), "{written}");
}

/// The last records of the stop reach the file of the journal before it is closed: the file of
/// the player that could not be written at the stop is said there.
#[test]
fn the_last_records_of_the_stop_reach_the_file_of_the_journal() {
    let _alone = alone();
    let project = Project::new(None);
    let (file, journal) = project.journal_file();
    // A file where the folder of the player goes: its write fails.
    let folder = player_file(&project, DEV_USER_FOLDER)
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_default();
    let written = folder
        .parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| std::fs::write(&folder, b"not a folder"));
    if let Err(error) = written {
        panic!("the place of the player is blocked: {error}");
    }
    let report = stop_after_a_value_of_the_player(&project, &["--set", &journal]);
    assert_eq!(report.user_files_failed, 1, "{report:?}");
    let written = std::fs::read_to_string(&file).unwrap_or_default();
    assert!(written.contains("was not written at the stop"), "{written}");
}

#[test]
fn a_file_of_facts_wins_over_the_readings_and_says_its_line() {
    let _alone = alone();
    let project = Project::new(None);
    let facts = project.folder().join("facts.txt");
    let given = ["--set", "setting.facts_override=project:facts.txt"];
    let refused = |text: &str| {
        if let Err(error) = std::fs::write(&facts, text) {
            panic!("the file of facts is written: {error}");
        }
        match start(project.launching(&given, &[])) {
            Ok(_) => String::new(),
            Err(error) => t3dd_engine::error_text(&error),
        }
    };
    // A line that is no fact, at its line: comments and empty lines counted.
    let said = refused("# the facts of a test\n\nmemory.allowed_bytes\n");
    assert!(
        said.contains("engine.fact_invalid") && said.contains("line 3"),
        "{said}"
    );
    // A class of device the engine does not know.
    let said = refused("device.class=handehld\n");
    assert!(
        said.contains("engine.fact_invalid") && said.contains("handehld"),
        "{said}"
    );
    // The folder of configuration, placed before the file is read.
    let said = refused(&format!(
        "os.user_config_dir={}\n",
        text(&project.root().join("elsewhere"))
    ));
    assert!(
        said.contains("engine.fact_invalid")
            && said.contains(t3dd_settings::fact_names::USER_CONFIG_DIR),
        "{said}"
    );
    // Levels given, and the units the process may use given apart: the units given win over
    // the sum of the levels.
    if let Err(error) = std::fs::write(
        &facts,
        "cpu.levels=[{\"name\":\"p\",\"available\":2,\"max\":2,\"l1d_bytes\":65536,\"l2_bytes\":4194304,\"cores_per_l2\":2}]\ncpu.allowed_units=1\n",
    ) {
        panic!("the file of facts is written: {error}");
    }
    let host = project.launch(&given, &[]);
    assert_eq!(
        host.settings()
            .facts()
            .get(t3dd_settings::fact_names::CPU_ALLOWED_UNITS),
        &FactValue::Unsigned(1)
    );
}

/// The file of the player of `project`, under the folder `folder` of the configuration folder
/// of the user: one file per project, named by the folder of the project.
fn player_file(project: &Project, folder: &str) -> PathBuf {
    let named = project.folder();
    let name = named.file_name().unwrap_or_default();
    user_config_folder(project.root())
        .join(folder)
        .join(name)
        .join(PLAYER_FILE_NAME)
}

/// A file of settings of the session that writes `setting.dev_user_dir`.
fn folder_of_the_player_written(folder: &str) -> String {
    format!("format = \"t3dd.settings.v1\"\n[values]\n\"setting.dev_user_dir\" = \"{folder}\"\n")
}

/// Starts a host on `project` with `more`, sets a value of the player and stops: the file of the
/// player waits until the stop, which writes it where the host placed it. What the stop did.
fn stop_after_a_value_of_the_player(project: &Project, more: &[&str]) -> StopReport {
    let mut arguments = vec!["--set", "setting.user_save_delay_ms=60000"];
    arguments.extend_from_slice(more);
    let mut host = project.launch(&arguments, &[]);
    let set = call(
        &mut host,
        UserSetCommand::NAME,
        r#"{"name":"setting.list_page_size","value":"42"}"#,
    );
    assert_eq!(set.status, Status::Done, "{:?}", set.error);
    let (_code, report) = host.serve_and_report(Box::new(|_served| Ok(())));
    report
}

/// Starts a host on `project` with `more`, sets a value of the player and stops: the file of
/// the player is written at the stop, where the host placed it.
fn write_a_value_of_the_player(project: &Project, more: &[&str]) {
    let report = stop_after_a_value_of_the_player(project, more);
    assert_eq!(report.user_files_written, 1, "{report:?}");
}

/// `setting.dev_user_dir` is admitted from the session alone: written in the file of the
/// project, it is refused, and the file of the player stays where the rule puts it.
#[test]
fn a_folder_of_the_player_written_in_the_file_of_the_project_moves_nothing() {
    let _alone = alone();
    let project = Project::new(Some(&folder_of_the_player_written("elsewhere")));
    write_a_value_of_the_player(&project, &[]);
    assert!(player_file(&project, DEV_USER_FOLDER).exists());
    assert!(!player_file(&project, "elsewhere").exists());
}

/// Two files of the session that write `setting.dev_user_dir`, given in both orders: the
/// registry takes them by their path, the last winning, and the file of the player is placed
/// the same.
#[test]
fn two_files_of_the_session_place_the_file_of_the_player_the_same_in_both_orders() {
    let _alone = alone();
    let files = [("project:a.toml", "first"), ("project:b.toml", "second")];
    for order in [[0, 1], [1, 0]] {
        let project = Project::new(None);
        let mut arguments = Vec::new();
        for at in order {
            let (logical, folder) = files[at];
            let name = logical.trim_start_matches("project:");
            if let Err(error) = std::fs::write(
                project.folder().join(name),
                folder_of_the_player_written(folder),
            ) {
                panic!("a file of the session is written: {error}");
            }
            arguments.extend(["--settings-file", logical]);
        }
        write_a_value_of_the_player(&project, &arguments);
        assert!(player_file(&project, "second").exists(), "{order:?}");
        assert!(!player_file(&project, "first").exists(), "{order:?}");
    }
}

#[test]
fn pending_user_files_written_at_stop() {
    let _alone = alone();
    let project = Project::new(None);
    write_a_value_of_the_player(&project, &[]);
    // One file per project under the folder of development, the project named by its folder.
    let file = player_file(&project, DEV_USER_FOLDER);
    let text = std::fs::read_to_string(&file).unwrap_or_default();
    assert!(
        text.contains(FileSettings::LIST_PAGE_SIZE_NAME),
        "{}: {text}",
        file.display()
    );
}

/// Starts and stops a host on `project` whose file of the player holds `bytes`, with `more`:
/// the names in the folder of the player after it, and the names the file takes when it is set
/// aside, by the date read on both sides of the start.
fn start_on_the_file_of_the_player(
    project: &Project,
    bytes: &[u8],
    more: &[&str],
) -> (Vec<String>, [String; 2]) {
    let file = player_file(project, DEV_USER_FOLDER);
    let folder = file.parent().map(Path::to_path_buf).unwrap_or_default();
    let written = std::fs::create_dir_all(&folder).and_then(|()| std::fs::write(&file, bytes));
    if let Err(error) = written {
        panic!("the file of the player is written: {error}");
    }
    let before = stamp_of_today();
    let host = project.launch(more, &[]);
    let after = stamp_of_today();
    drop(host);
    let suffix = FileSettings::default().unreadable_user_file_suffix;
    let names = std::fs::read_dir(&folder)
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .map(|entry| entry.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    let aside = [before, after].map(|stamp| format!("{PLAYER_FILE_NAME}{suffix}.{stamp}"));
    (names, aside)
}

/// A file of the player that is no file of settings (not UTF-8) does not stop the start: it is
/// set aside next to itself, under its name, the suffix of `setting.unreadable_user_file_suffix`
/// and the date of today, its bytes kept; nothing is written out of the folder of the test.
#[test]
fn an_unreadable_file_of_the_player_is_set_aside_at_the_start() {
    let _alone = alone();
    let project = Project::new(None);
    let unreadable: &[u8] = &[0xff, 0xfe, 0xfd];
    let (names, aside) = start_on_the_file_of_the_player(&project, unreadable, &[]);
    assert!(names.len() == 1 && aside.contains(&names[0]), "{names:?}");
    let file = player_file(&project, DEV_USER_FOLDER);
    let kept = file.with_file_name(&names[0]);
    assert_eq!(std::fs::read(kept).ok().as_deref(), Some(unreadable));
}

/// The file of the player is read with the limits the launch sets: past `setting.file_max_bytes`
/// given on the command line, it is set aside, though the limit of the engine admits it.
#[test]
fn the_file_of_the_player_is_read_with_the_limits_of_the_launch() {
    let _alone = alone();
    let project = Project::new(None);
    let least = *FileSettings::FILE_MAX_BYTES_RANGE.start();
    // An empty object, its spaces past the least limit: a file of settings but for its size.
    let mut past = b"{}".to_vec();
    past.resize(usize::try_from(least).unwrap_or(usize::MAX) + 1, b' ');
    let limit = format!("setting.file_max_bytes={least}");
    let (names, aside) = start_on_the_file_of_the_player(&project, &past, &["--set", &limit]);
    assert!(names.len() == 1 && aside.contains(&names[0]), "{names:?}");
}

/// The editor does not open a project one of whose files of settings cannot be read whole: its own,
/// that of a platform, a profile, one that is no text, a folder of them that cannot be listed; the
/// refusal says the file, and the place its bytes give. A tool starts on the rest. Faults posed: the
/// platforms, or the profiles, left out of the rule → the editor opens; the place of a file that is
/// no text left out → no line; a file of a newer engine hinted as damaged → « correct the file ».
#[test]
fn the_editor_refuses_a_project_with_a_file_of_settings_refused_whole() {
    let _alone = alone();
    let no_toml: &[u8] = b"format = \"t3dd.settings.v1\"\n[values\n";
    let no_text: &[u8] = b"# caf\xe9\n";
    let newer: &[u8] = b"format = \"t3dd.settings.v9\"\n";
    let cases = [
        (t3dd_settings::PROJECT_FILE, no_toml, Some(2)),
        (t3dd_settings::PROJECT_FILE, newer, Some(1)),
        (t3dd_settings::PROJECT_FILE, no_text, Some(1)),
        ("settings/platforms/windows.toml", no_toml, Some(2)),
        ("settings/profiles/quality.toml", no_toml, Some(2)),
        // A file where the folder of the profiles is expected.
        ("settings/profiles", no_toml, None),
    ];
    for (name, bytes, line) in cases {
        let project = Project::new(None);
        let file = project.folder().join(name);
        let made = file.parent().map(std::fs::create_dir_all).transpose();
        let written = made.and_then(|_| std::fs::write(&file, bytes));
        assert!(written.is_ok(), "{name}: {written:?}");
        let editor = t3dd_engine::HostLaunch {
            kind: t3dd_base::HostKind::Editor,
            ..project.launching(&[], &[])
        };
        let Err(refused) = start(editor) else {
            panic!("{name}: opened without it");
        };
        assert_eq!(refused.code, t3dd_engine::FILE_REFUSED, "{name}");
        let said = t3dd_engine::error_text(&refused);
        assert!(said.contains(name), "{name}: {said}");
        let hinted = if bytes == newer {
            "leave it as it is"
        } else {
            "correct the file"
        };
        assert!(said.contains(hinted), "{name}: {said}");
        let strict = ["--set", "setting.strict_files=true"];
        let Err(refused) = start(project.launching(&strict, &[])) else {
            panic!("{name}: a strict start goes on");
        };
        let said = t3dd_engine::error_text(&refused);
        assert!(said.contains(hinted), "{name}, strict: {said}");
        let t3dd_base::ErrorMessage::Built(built) = &refused.message else {
            panic!("{name}: no details");
        };
        let told = built
            .details
            .iter()
            .find_map(|(detail, value)| match value {
                t3dd_base::BuiltDetail::Unsigned(line) if *detail == t3dd_engine::LINE_DETAIL => {
                    Some(*line)
                }
                _ => None,
            });
        assert_eq!(told, line, "{name}: {said}");
        drop(project.launch(&[], &[]));
        assert_eq!(std::fs::read(&file).ok().as_deref(), Some(bytes), "{name}");
    }
}

/// The thresholds of the pressure on available memory the registry of `host` resolved:
/// (warning, critical).
fn thresholds(host: &RunningHost) -> (u64, u64) {
    let pressure = current::<MemoryPressureSettings>(host, MemoryPressureSettings::DECL);
    (
        pressure.available_warning_bytes,
        pressure.available_critical_bytes,
    )
}

/// Whether `envelope` refuses a write by a combination naming both thresholds of the pressure.
fn refused_inverted(host: &RunningHost, envelope: &Envelope) -> bool {
    let answer = json(host, envelope).to_string();
    envelope.status != Status::Done
        && answer.contains(MemoryPressureSettings::AVAILABLE_CRITICAL_BYTES_NAME)
        && answer.contains(MemoryPressureSettings::AVAILABLE_WARNING_BYTES_NAME)
}

#[test]
fn pressure_thresholds_inverted_are_refused_at_the_write() {
    let _alone = alone();
    let project = Project::new(None);
    let (file, journal) = project.journal_file();
    // 64 GiB allowed: both thresholds are at their ceilings.
    let at_the_ceilings = 64 * t3dd_base::GIB;
    let mut host = project.launch(
        &[
            "--fact",
            &format!("memory.allowed_bytes={at_the_ceilings}"),
            "--set",
            &journal,
        ],
        &[],
    );
    let (warning, critical) = thresholds(&host);
    // What the rule of the warning gives at 64 GiB allowed.
    let warning_at_most = warning;
    // Written above the warning resolved by its rule.
    let written = set(
        &mut host,
        MemoryPressureSettings::AVAILABLE_CRITICAL_BYTES_NAME,
        &(warning + 1).to_string(),
    );
    assert!(refused_inverted(&host, &written), "{:?}", written.error);
    // Written under the critical resolved by its rule.
    let written = set(
        &mut host,
        MemoryPressureSettings::AVAILABLE_WARNING_BYTES_NAME,
        &(critical - 1).to_string(),
    );
    assert!(refused_inverted(&host, &written), "{:?}", written.error);
    // One written, then a factor that moves the rule of the other past it.
    set_done(
        &mut host,
        MemoryPressureSettings::AVAILABLE_WARNING_BYTES_NAME,
        &(critical + 1).to_string(),
    );
    let cap = current::<MemoryPressureSettings>(&host, MemoryPressureSettings::DECL)
        .available_critical_cap_bytes;
    // A factor of the project, written into its file.
    let written = call(
        &mut host,
        ProjectSetCommand::NAME,
        &format!(
            r#"{{"name":"{}","value":"{}"}}"#,
            MemoryPressureSettings::AVAILABLE_CRITICAL_CAP_BYTES_NAME,
            cap + 2
        ),
    );
    assert!(refused_inverted(&host, &written), "{:?}", written.error);
    assert_eq!(thresholds(&host), (critical + 1, critical));
    // One written, then the fact its rule reads grows the other past it: the registry stays
    // in order.
    drop(host);
    // The fact that gives memory back is taken at once.
    let mut host = project.launch(
        &[
            "--fact",
            "memory.allowed_bytes=1073741824",
            "--set",
            &journal,
            "--set",
            "setting.fact_settle_ms=0",
        ],
        &[],
    );
    let (_, critical) = thresholds(&host);
    set_done(
        &mut host,
        MemoryPressureSettings::AVAILABLE_WARNING_BYTES_NAME,
        &(critical + 1).to_string(),
    );
    let allowed = FactValue::Unsigned(at_the_ceilings);
    let grown = FactSet::new().with(
        t3dd_settings::fact_names::MEMORY_ALLOWED_BYTES,
        allowed.clone(),
    );
    assert!(
        host.settings_service()
            .push(SettingsEntry::Facts(grown))
            .is_ok()
    );
    host.service_loop().lot();
    assert_eq!(
        host.settings()
            .facts()
            .get(t3dd_settings::fact_names::MEMORY_ALLOWED_BYTES),
        &allowed,
        "the fact is taken"
    );
    // The rule now puts the critical threshold past the warning written: the registry lets the
    // written value go, the warning takes its rule, and the two stay in order.
    let (warning, grown) = thresholds(&host);
    assert_eq!(warning, warning_at_most);
    assert!(grown > critical + 1, "{grown} over the warning written");
    assert!(grown <= warning, "{grown} over {warning}");
    // The watcher never had to refuse: the registry refused first.
    t3dd_journal::journal!(warn, t3dd_engine::CHANNEL, "the last record of the test");
    wait_for_line(&file, "the last record", || {
        host.service_loop().lot();
    });
    let written = std::fs::read_to_string(&file).unwrap_or_default();
    assert!(
        !written.contains("the watcher of the pressure kept its values"),
        "{written}"
    );
    drop(host);
    // Both written, inverted, in one file: the line is refused at the freeze.
    let inverted = Project::new(Some(
        "format = \"t3dd.settings.v1\"\n[values]\n\"memory.pressure.available_warning_bytes\" = 1000\n\"memory.pressure.available_critical_bytes\" = 2000\n",
    ));
    let refused = match start(inverted.launching(&["--set", "setting.strict_files=true"], &[])) {
        Ok(_) => panic!("thresholds inverted in a file stop a strict start"),
        Err(error) => t3dd_engine::error_text(&error),
    };
    assert!(refused.contains("engine.file_refused"), "{refused}");
    for threshold in [
        MemoryPressureSettings::AVAILABLE_WARNING_BYTES_NAME,
        MemoryPressureSettings::AVAILABLE_CRITICAL_BYTES_NAME,
    ] {
        assert!(refused.contains(threshold), "{threshold}: {refused}");
    }
}

/// The memory allowed the tests of the rules give: 8 GiB.
const ALLOWED_FOR_THE_RULES: u64 = 8 * t3dd_base::GIB;

/// The fact that gives `ALLOWED_FOR_THE_RULES`.
fn allowed_for_the_rules() -> String {
    format!("memory.allowed_bytes={ALLOWED_FOR_THE_RULES}")
}

/// The sets `memory.*` the registry resolves with `values` in the file of the project, 8 GiB of
/// memory allowed given, and the page the facts give.
fn memory_with(values: &str) -> (t3dd_engine::settings::memory::MemorySets, u32) {
    let project = Project::new(Some(&format!(
        "format = \"t3dd.settings.v1\"\n[values]\n{values}\n"
    )));
    let host = project.launch(&["--fact", &allowed_for_the_rules()], &[]);
    let page = match host
        .settings()
        .facts()
        .get(t3dd_settings::fact_names::MEMORY_PAGE_BYTES)
    {
        FactValue::Unsigned(page) => t3dd_base::saturated_u32_of(*page),
        other => panic!("the page is a fact: {other:?}"),
    };
    use t3dd_engine::settings::memory as m;
    let sets = m::MemorySets {
        arena: current(&host, m::MemoryArenaSettings::DECL),
        pool: current(&host, m::MemoryPoolSettings::DECL),
        trim: current(&host, m::MemoryTrimSettings::DECL),
        release: current(&host, m::MemoryReleaseSettings::DECL),
        allocator: current(&host, m::MemoryAllocatorSettings::DECL),
        pressure: current(&host, m::MemoryPressureSettings::DECL),
        block: current(&host, m::MemoryBlockSettings::DECL),
        budget: current(&host, m::MemoryBudgetSettings::DECL),
        memory: current(&host, m::MemorySettings::DECL),
    };
    (sets, page)
}

/// Each factor of a rule of the memory, written in a source, changes what the registry computes
/// as the rule of `t3dd_alloc` does: a rule that reads a wrong name, or a list `reads` that
/// forgets a factor, keeps its default and is seen.
#[test]
fn memory_rules_follow_each_of_their_factors() {
    use t3dd_alloc::rules as r;
    use t3dd_alloc::settings as a;
    let _alone = alone();
    let allowed = ALLOWED_FOR_THE_RULES;
    let mib = t3dd_base::MIB;
    let (sets, page) = memory_with("\"memory.arena.initial_pages\" = 3");
    assert_eq!(sets.arena.initial_bytes, r::arena_initial_rule(page, 3));
    let (sets, page) = memory_with("\"memory.pool.default_block_pages\" = 3");
    assert_eq!(sets.pool.default_block_bytes, r::pool_block_rule(page, 3));
    let direct = |pages: (u32, u32), floor: u64| match r::direct_block_rule(pages.0, pages.1, floor)
    {
        t3dd_alloc::DirectMinBytes::Bytes(bytes) => Some(bytes),
        t3dd_alloc::DirectMinBytes::Never => None,
    };
    // Pages past the floor and past the default on the page read: a rule that forgot them
    // would give another size.
    let pages = t3dd_base::saturated_u32_of(r::DEFAULT_DIRECT_MIN_FLOOR_BYTES / u64::from(page))
        .saturating_add(r::DEFAULT_DIRECT_MIN_PAGES);
    let (sets, page) = memory_with(&format!("\"memory.block.direct_min_pages\" = {pages}"));
    let written = direct((page, pages), r::DEFAULT_DIRECT_MIN_FLOOR_BYTES);
    assert_ne!(
        written,
        direct(
            (page, r::DEFAULT_DIRECT_MIN_PAGES),
            r::DEFAULT_DIRECT_MIN_FLOOR_BYTES
        )
    );
    assert_eq!(sets.block.direct_min_bytes, written);
    let (sets, page) = memory_with("\"memory.block.direct_min_floor_bytes\" = 8388608");
    assert_eq!(
        sets.block.direct_min_bytes,
        direct((page, r::DEFAULT_DIRECT_MIN_PAGES), 8 * mib)
    );
    let (sets, _) = memory_with("\"memory.release.nudge_delay_margin_ms\" = 7");
    assert_eq!(
        sets.release.nudge_delay_ms,
        r::nudge_delay_rule(a::DEFAULT_ALLOCATOR_PURGE_DELAY_MS, 7)
    );
    let (sets, _) = memory_with("\"memory.allocator.purge_delay_ms\" = 9");
    assert_eq!(
        sets.release.nudge_delay_ms,
        r::nudge_delay_rule(9, r::DEFAULT_NUDGE_DELAY_MARGIN_MS)
    );
    let (sets, _) = memory_with("\"memory.pressure.available_warning_fraction\" = 0.0625");
    assert_eq!(
        sets.pressure.available_warning_bytes,
        r::pressure_warning_rule(
            allowed,
            0.0625,
            r::DEFAULT_PRESSURE_AVAILABLE_WARNING_CAP_BYTES
        )
    );
    let (sets, _) = memory_with("\"memory.pressure.available_warning_cap_bytes\" = 524288000");
    assert_eq!(
        sets.pressure.available_warning_bytes,
        r::pressure_warning_rule(
            allowed,
            r::DEFAULT_PRESSURE_AVAILABLE_WARNING_FRACTION,
            500 * mib
        )
    );
    let (sets, _) = memory_with("\"memory.pressure.available_critical_fraction\" = 0.01");
    assert_eq!(
        sets.pressure.available_critical_bytes,
        r::pressure_critical_rule(
            allowed,
            0.01,
            r::DEFAULT_PRESSURE_AVAILABLE_CRITICAL_CAP_BYTES
        )
    );
    let (sets, _) = memory_with("\"memory.pressure.available_critical_cap_bytes\" = 52428800");
    assert_eq!(
        sets.pressure.available_critical_bytes,
        r::pressure_critical_rule(
            allowed,
            r::DEFAULT_PRESSURE_AVAILABLE_CRITICAL_FRACTION,
            50 * mib
        )
    );
    let (sets, _) = memory_with("\"memory.budget.class_cap_bytes\" = 1073741824");
    assert_eq!(
        sets.memory.budget_bytes,
        r::memory_budget_rule(allowed, Some(t3dd_base::GIB))
    );
    let (sets, _) = memory_with("\"memory.budget_bytes\" = 2147483648");
    assert_eq!(sets.pool.max_bytes, r::pool_max_rule(2 * t3dd_base::GIB));
}

/// The budget of the rings the registry computes, 8 GiB of memory allowed given, with `values`
/// in the file of the project.
fn rings_budget(values: &str) -> u64 {
    let project = Project::new(Some(&format!(
        "format = \"t3dd.settings.v1\"\n[values]\n{values}\n"
    )));
    let host = project.launch(&["--fact", &allowed_for_the_rules()], &[]);
    current::<JournalSettings>(&host, JournalSettings::DECL).rings_max_bytes
}

#[test]
fn journal_ring_rule_follows_each_of_its_settings() {
    let _alone = alone();
    let mib = t3dd_base::MIB;
    // A thousand and twenty-fourth of 8 GiB, between the floor and the cap of the defaults.
    assert_eq!(rings_budget(""), 8 * mib);
    assert_eq!(
        rings_budget("\"journal.rings_memory_fraction\" = 0.001953125"),
        16 * mib
    );
    assert_eq!(
        rings_budget("\"journal.rings_derived_floor_bytes\" = 33554432"),
        32 * mib
    );
    assert_eq!(
        rings_budget("\"journal.rings_derived_cap_bytes\" = 4194304"),
        4 * mib
    );
}

#[test]
fn journal_ring_rule_reads_its_declared_settings() {
    let Some(t3dd_settings::DefaultRule::Derived { reads, .. }) = JournalSettings::RINGS_MAX_BYTES
        .decl()
        .map(|setting| setting.default)
    else {
        panic!("the budget of the rings is derived");
    };
    let read = [
        JournalSettings::RINGS_MEMORY_FRACTION,
        JournalSettings::RINGS_DERIVED_FLOOR_BYTES,
        JournalSettings::RINGS_DERIVED_CAP_BYTES,
    ];
    let mut expected = vec![t3dd_settings::fact_names::MEMORY_ALLOWED_BYTES];
    expected.extend(
        read.iter()
            .filter_map(|setting| setting.decl())
            .map(|setting| setting.name),
    );
    assert_eq!(reads, expected.as_slice());
    let defaults = JournalSettings::default();
    assert_eq!(
        defaults.rings_memory_fraction,
        t3dd_journal::rules::DEFAULT_RINGS_MEMORY_FRACTION
    );
    assert_eq!(
        defaults.rings_derived_floor_bytes,
        t3dd_journal::rules::DEFAULT_RINGS_DERIVED_FLOOR_BYTES
    );
    assert_eq!(
        defaults.rings_derived_cap_bytes,
        t3dd_journal::rules::DEFAULT_RINGS_DERIVED_CAP_BYTES
    );
}

/// The set `event.*` the registry resolves with `values` in the file of the project.
fn events_with(values: &str) -> EventSettings {
    let project = Project::new(Some(&format!(
        "format = \"t3dd.settings.v1\"\n[values]\n{values}\n"
    )));
    let host = project.launch(&[], &[]);
    current::<EventSettings>(&host, EventSettings::DECL)
}

/// `event.max_source_subscriptions` derives from `event.max_subscriptions` divided by
/// `event.source_subscriptions_divisor` (4, a quarter), at least one: a project that lowers the places of a topic alone is admitted, its bound per connection
/// following; a bound per connection written above the places of a topic is refused, the set
/// left at values that hold the rule (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md, §3.7.3). Fault
/// posed: a fixed default of 16 → `event.max_subscriptions = 8` alone refused, back to 64.
#[test]
fn the_bound_of_a_connection_follows_the_places_of_a_topic() {
    let _alone = alone();
    let defaults = events_with("");
    assert_eq!(
        (
            defaults.max_subscriptions,
            defaults.max_source_subscriptions
        ),
        (64, 16)
    );
    let lowered = events_with("\"event.max_subscriptions\" = 8");
    assert_eq!(
        (lowered.max_subscriptions, lowered.max_source_subscriptions),
        (8, 2)
    );
    // The divisor is a setting too: at 2, half of 8 places for one connection.
    let halved =
        events_with("\"event.max_subscriptions\" = 8\n\"event.source_subscriptions_divisor\" = 2");
    assert_eq!(
        (
            halved.source_subscriptions_divisor,
            halved.max_source_subscriptions
        ),
        (2, 4)
    );
    let one = events_with("\"event.max_subscriptions\" = 1");
    assert_eq!(
        (one.max_subscriptions, one.max_source_subscriptions),
        (1, 1)
    );
    let above =
        events_with("\"event.max_subscriptions\" = 8\n\"event.max_source_subscriptions\" = 9");
    assert_ne!(above.max_source_subscriptions, 9, "{above:?}");
    assert!(
        above.max_source_subscriptions <= above.max_subscriptions,
        "{above:?}"
    );
}

/// The places of a topic lowered alone, written by the command of the file of the project and by
/// a dry run, are admitted: the check of `event.*` sees the bound per connection its rule gives on
/// the value tried (2), not the one in force (16, of 64). A bound per connection written above
/// them is refused, the line and its message naming both settings (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md,
/// §3.7.3). Fault posed: a dry run that checks the running derived default →
/// `event.max_subscriptions = 8` refused, `setting.invalid_combination`.
#[test]
fn the_places_of_a_topic_lowered_alone_are_written() {
    let _alone = alone();
    let project = Project::new(None);
    let mut host = project.launch(&[], &[]);
    let lower = r#"{"name":"event.max_subscriptions","value":"8"}"#;
    // Its source is the project alone: tried by a dry run of the command of its file.
    let tried = call_request(
        &mut host,
        CallRequest::json(ProjectSetCommand::NAME, lower).dry_run(),
    );
    assert_eq!(tried.status, Status::Done, "{:?}", tried.error);
    let written = call(&mut host, ProjectSetCommand::NAME, lower);
    assert_eq!(written.status, Status::Done, "{:?}", written.error);
    let above = call(
        &mut host,
        ProjectSetCommand::NAME,
        r#"{"name":"event.max_source_subscriptions","value":"9"}"#,
    );
    let said = json(&host, &above).to_string();
    assert_ne!(above.status, Status::Done, "{said}");
    assert!(
        said.contains("setting.invalid_combination")
            && said.contains(EventSettings::MAX_SOURCE_SUBSCRIPTIONS_NAME)
            && said.contains(EventSettings::MAX_SUBSCRIPTIONS_NAME),
        "{said}"
    );
    // The next launch reads the file: 8 places, 2 per connection.
    drop(host);
    let next = project.launch(&[], &[]);
    let read = current::<EventSettings>(&next, EventSettings::DECL);
    assert_eq!(
        (read.max_subscriptions, read.max_source_subscriptions),
        (8, 2)
    );
}
