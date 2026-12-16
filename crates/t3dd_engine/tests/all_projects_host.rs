//! The file for all the projects of the person (shown « Global », `setting.all_projects_file`)
//! as the facade reads it (`docs/design/reglages.md`, amendment 26, points 4, 5 and 12): by a
//! host of development alone, before the files of the project; never by a shipped game nor by a
//! headless host (the CI, a bench, a server, the host that serves the settings to agents); a
//! fault of it never stops a start. Each test writes the file in the folder of configuration of
//! a project of its own (`common::Project`), never in that of the person running the tests.

#[path = "common/calls.rs"]
mod calls;
#[expect(
    dead_code,
    reason = "the helpers of the tests of the facade, shared whole: this program uses some only"
)]
mod common;

use t3dd_base::test_support::write_file;
use t3dd_base::{HostKind, HostProfile};
use t3dd_engine::test_support::user_config_folder;
use t3dd_engine::{HostLaunch, ProgramCommands, RunningHost, start};
use t3dd_reflect::Reflect;
use t3dd_settings::commands::ALL_PROJECTS_FILE_PATH;
use t3dd_settings::{SettingSetDecl, Settings};

use self::calls::{call, json};
use self::common::{Project, alone, started};
use t3dd_settings::commands::commands::{AllProjectsSetCommand, FileListCommand, GetCommand};

/// The set a host passes in these tests.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "probe.settings", version = 1, default)]
#[settings(domain = "probe", group = none)]
pub struct ProbeSettings {
    /// A count, of the project and of the person for all the projects.
    #[reflect(range(0..=64), unit = "count(probes)")]
    #[setting(default = 3, machine = none, origin = "reasoning: a test",
              sources = "project, session", writer = author)]
    pub count: u32,

    /// A flag of the project.
    #[setting(default = false, machine = none, origin = "reasoning: a test",
              sources = "project, session", writer = author)]
    pub flag: bool,
}

/// The sets of a host of these tests.
static PROBE_SETS: [&SettingSetDecl; 1] = [ProbeSettings::DECL];

/// The file for all the projects of the tests.
const GLOBAL: &str = "format = \"t3dd.settings.v1\"\n\n[values]\n\"probe.count\" = 8\n";

/// Writes `text` as the file for all the projects in the folder of configuration of `project`.
fn write_global(project: &Project, text: &str) {
    write_file(
        &user_config_folder(project.root()).join(ALL_PROJECTS_FILE_PATH),
        text,
    );
}

/// A host of `profile` started on `project` with `more`.
fn launch(project: &Project, profile: HostProfile, more: &[&str]) -> RunningHost {
    started(start(launching(project, profile, more)))
}

/// What launches a host of `profile` on `project` with `more`.
fn launching(project: &Project, profile: HostProfile, more: &[&str]) -> HostLaunch {
    HostLaunch {
        kind: HostKind::Tool,
        profile,
        arguments: project.arguments(more),
        sets: &PROBE_SETS,
        program: ProgramCommands::NONE,
    }
}

/// The value of `name` as `setting.get` answers it, and its position.
fn get(host: &mut RunningHost, name: &str) -> (String, String) {
    let envelope = call(
        host,
        GetCommand::NAME,
        &format!(r#"{{"names":["{name}"]}}"#),
    );
    let value = json(host, &envelope);
    let state = &value["result"]["states"][0];
    (
        state["value"].as_str().unwrap_or_default().to_owned(),
        state["position"].as_str().unwrap_or_default().to_owned(),
    )
}

/// The sources of the rows of `setting.file.list`.
fn listed_sources(host: &mut RunningHost) -> Vec<String> {
    let envelope = call(host, FileListCommand::NAME, "{}");
    let value = json(host, &envelope);
    value["result"]["files"]
        .as_array()
        .map(|rows| {
            rows.iter()
                .filter_map(|row| row["source"].as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default()
}

/// A host of development reads the file for all the projects: its value holds where the project
/// poses nothing, the project's where it does. Fault seen failing: the facade not reading it.
#[test]
fn all_projects_read_by_a_development_host() {
    let _alone = alone();
    let project = Project::new(Some(
        "format = \"t3dd.settings.v1\"\n[values]\n\"probe.flag\" = true\n",
    ));
    write_global(&project, GLOBAL);
    let mut host = launch(&project, HostProfile::Development, &[]);
    let (value, position) = get(&mut host, "probe.count");
    assert_eq!(value, "8");
    assert!(
        position.starts_with("all_projects, user:t3dd/all-projects.toml"),
        "{position}"
    );
    assert_eq!(get(&mut host, "probe.flag").0, "true");
    assert!(listed_sources(&mut host).contains(&String::from("all_projects")));
    drop(host);
    // The project that poses the count wins over the file for all the projects.
    let project = Project::new(Some(
        "format = \"t3dd.settings.v1\"\n[values]\n\"probe.count\" = 5\n",
    ));
    write_global(&project, GLOBAL);
    let mut host = launch(&project, HostProfile::Development, &[]);
    let (value, position) = get(&mut host, "probe.count");
    assert_eq!(value, "5");
    assert!(position.starts_with("project"), "{position}");
}

/// A shipped game never reads the file for all the projects lying in its folder of
/// configuration: no value of it, and the table it prepares holds nothing of it. Fault seen
/// failing: the lock of the profile taken out of the facade.
#[test]
fn all_projects_never_read_by_a_shipped_game() {
    let _alone = alone();
    let project = Project::new(None);
    write_global(&project, GLOBAL);
    // A shipped game is given no folder of project (`engine.project_dir` is the author's): the
    // facts of the folders of the user alone.
    let mut arguments = project.arguments(&[]);
    arguments.drain(..2);
    let mut host = started(start(HostLaunch {
        kind: HostKind::Game,
        profile: HostProfile::ShippedGame,
        arguments,
        sets: &PROBE_SETS,
        program: ProgramCommands::NONE,
    }));
    assert_eq!(get(&mut host, "probe.count").0, "3");
    assert!(
        !listed_sources(&mut host).contains(&String::from("all_projects")),
        "nothing of it listed"
    );
}

/// A headless host (the CI, a bench, a server) never reads the file for all the projects: the
/// same result on every machine. Fault seen failing: the facade reading it outside development.
#[test]
fn all_projects_never_read_by_a_headless_host() {
    let _alone = alone();
    let project = Project::new(None);
    write_global(&project, GLOBAL);
    let mut host = launch(&project, HostProfile::Headless, &[]);
    assert_eq!(get(&mut host, "probe.count").0, "3");
}

/// A host without a window that serves the settings, as the one of the agents: no row of the
/// file for all the projects, and a write of it answers `setting.all_projects_absent` naming the
/// profile, nothing written. Faults seen failing: a refusal without the profile; a write made.
#[test]
fn a_headless_settings_host_says_it_has_no_all_projects_source() {
    let _alone = alone();
    let project = Project::new(None);
    let mut host = launch(&project, HostProfile::Headless, &[]);
    assert!(
        !listed_sources(&mut host).contains(&String::from("all_projects")),
        "no row of it"
    );
    let refused = call(
        &mut host,
        AllProjectsSetCommand::NAME,
        r#"{"name":"probe.count","value":"9"}"#,
    );
    assert_eq!(
        refused.error_code(),
        Some(t3dd_settings::codes::ALL_PROJECTS_ABSENT),
        "{refused:?}"
    );
    let message = refused
        .error
        .as_ref()
        .map(ToString::to_string)
        .unwrap_or_default();
    assert!(message.contains("headless"), "{message}");
    assert!(
        !user_config_folder(project.root())
            .join(ALL_PROJECTS_FILE_PATH)
            .exists(),
        "nothing written"
    );
}

/// A fault of the file for all the projects never stops a start, even under
/// `setting.strict_files`: the host starts on the other lines; a fault of the project still
/// stops a strict start. Fault seen failing: the rule of a strict start applied to that file.
#[test]
fn a_broken_all_projects_file_never_stops_the_start() {
    let _alone = alone();
    let project = Project::new(None);
    write_global(
        &project,
        "format = \"t3dd.settings.v1\"\n\n[values]\n\"probe.count\" = 99\n\"probe.flag\" = true\n",
    );
    let strict = ["--set", "setting.strict_files=true"];
    let mut host = launch(&project, HostProfile::Development, &strict);
    assert_eq!(
        get(&mut host, "probe.count").0,
        "3",
        "the line out of bounds refused"
    );
    assert_eq!(
        get(&mut host, "probe.flag").0,
        "true",
        "the other line posed"
    );
    drop(host);
    let project = Project::new(Some(
        "format = \"t3dd.settings.v1\"\n[values]\n\"probe.count\" = 99\n",
    ));
    assert!(
        start(launching(&project, HostProfile::Development, &strict)).is_err(),
        "a fault of the project still stops a strict start"
    );
}

/// A file for all the projects that cannot be read at all (not text) never stops a strict
/// start either: it is handed to the registry refused whole, and its row of `setting.file.list`
/// says `unreadable` with why. Faults seen failing: the start stopped; the row absent or said
/// read.
#[test]
fn an_unreadable_all_projects_file_never_stops_a_strict_start() {
    let _alone = alone();
    let project = Project::new(None);
    let path = user_config_folder(project.root()).join(ALL_PROJECTS_FILE_PATH);
    let written = path
        .parent()
        .map(std::fs::create_dir_all)
        .transpose()
        .and_then(|_| std::fs::write(&path, [0xff_u8, 0xfe, 0x00, 0x80]));
    if let Err(error) = written {
        panic!("the file for all the projects is written: {error}");
    }
    let strict = ["--set", "setting.strict_files=true"];
    let mut host = launch(&project, HostProfile::Development, &strict);
    assert_eq!(get(&mut host, "probe.count").0, "3");
    let envelope = call(&mut host, FileListCommand::NAME, "{}");
    let value = json(&host, &envelope);
    let rows = value["result"]["files"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let row = rows
        .iter()
        .find(|row| row["source"].as_str() == Some("all_projects"))
        .unwrap_or_else(|| panic!("a row of the file for all the projects: {rows:?}"));
    assert_eq!(row["state"].as_str(), Some("unreadable"), "{row}");
    assert!(
        row["errors"]
            .as_array()
            .is_some_and(|errors| !errors.is_empty()),
        "{row}"
    );
}

/// A place of the file for all the projects that a file of the session gives refused (an
/// absolute path) leaves the default place read: the freeze refuses that line, and the setting
/// holds its default, whose file the start reads. Fault seen failing: nothing read, the file of
/// the default never in force.
#[test]
fn a_refused_place_reads_the_default_all_projects_file() {
    let _alone = alone();
    let project = Project::new(None);
    write_global(&project, GLOBAL);
    let session = project.folder().join("session.toml");
    if let Err(error) = std::fs::write(
        &session,
        "format = \"t3dd.settings.v1\"\n\n[values]\n\"setting.all_projects_file\" = \"/abs.toml\"\n",
    ) {
        panic!("the file of the session is written: {error}");
    }
    let mut host = launch(
        &project,
        HostProfile::Development,
        &["--settings-file", "project:session.toml"],
    );
    assert_eq!(get(&mut host, "probe.count").0, "8");
    drop(host);
    // On the command line, the same text refuses the start, its argument named.
    let refused = match start(launching(
        &project,
        HostProfile::Development,
        &["--set", "setting.all_projects_file=/abs.toml"],
    )) {
        Ok(_) => panic!("an absolute place refuses the start"),
        Err(error) => t3dd_engine::error_text(&error),
    };
    assert!(
        refused.contains(t3dd_settings::commands::FileSettings::ALL_PROJECTS_FILE_NAME),
        "{refused}"
    );
}
