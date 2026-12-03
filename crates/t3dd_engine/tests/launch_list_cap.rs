//! The cap of every list at the launch (`docs/design/reglages.md` §3.11, amendment 25): a
//! launch reads the file of the player and the command line before the freeze resolves
//! `setting.max_list_items`, at the most it admits; the registry judges each list at the cap
//! resolved. A project that raises the cap keeps the long lists of the player and of the
//! command line. The host starts on a project of its own, in a folder of the temporary folder
//! of the system, its three folders of the user given as facts, so that nothing of the person
//! running the tests is read or written; the binary holds one test, so one host.

use std::path::{Path, PathBuf};

use t3dd_base::{HostKind, HostProfile};
use t3dd_command::{CallRequest, CallSource, CallTicket, Grants};
use t3dd_engine::{HostLaunch, RunningHost, start};
use t3dd_reflect::Reflect;
use t3dd_settings::file::PLAYER_FILE_NAME;
use t3dd_settings::{SettingList, SettingSetDecl, Settings};

/// A set of the tests: two lists without a length of their own, which
/// `setting.max_list_items` bounds alone.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "notes.settings", version = 1, default)]
#[settings(domain = "notes", group = none)]
pub struct NoteSettings {
    /// Notes the player gives.
    #[setting(default = SettingList::new(), machine = none, origin = "reasoning: a test",
              sources = "project, user, session", writer = player)]
    pub of_player: SettingList<String>,

    /// Notes the command line gives.
    #[setting(default = SettingList::new(), machine = none, origin = "reasoning: a test",
              sources = "project, user, session", writer = player)]
    pub of_command_line: SettingList<String>,
}

/// The sets of a host of these tests.
static NOTE_SETS: [&SettingSetDecl; 1] = [NoteSettings::DECL];

/// The items each list holds: more than the cap by default, fewer than the cap the project
/// gives.
const NOTES: usize = 1_500;

/// The folder of the test, removed at its end, failed or not.
struct Folder(PathBuf);

impl Drop for Folder {
    fn drop(&mut self) {
        let _removed = std::fs::remove_dir_all(&self.0);
    }
}

/// Writes `text` at `path`, its folders made.
fn put(path: &Path, text: &str) {
    if let Some(folder) = path.parent()
        && let Err(error) = std::fs::create_dir_all(folder)
    {
        panic!("the folder of {} is made: {error}", path.display());
    }
    if let Err(error) = std::fs::write(path, text) {
        panic!("{} is written: {error}", path.display());
    }
}

/// A path as text, quoted as JSON: a value of `--fact`.
fn quoted(path: &Path) -> String {
    serde_json::Value::from(path.display().to_string()).to_string()
}

/// A list of `count` notes, as JSON.
fn notes(count: usize) -> String {
    format!("[{}]", vec!["\"n\""; count].join(","))
}

/// The count of items of the list `name`, as `setting.get` answers it.
fn items_of(host: &mut RunningHost, name: &str) -> usize {
    let mut person = CallSource::interface(u32::MAX);
    person.set_grants(Grants::interface().grant_all());
    let args = format!(r#"{{"names":["{name}"]}}"#);
    let request = CallRequest::json("setting.get", &args);
    let commands = std::sync::Arc::clone(host.commands());
    let envelope = match commands.call(&mut person, request) {
        CallTicket::Ready(envelope) => envelope,
        // Answered in the service batch: one lot of the loop serves it.
        CallTicket::Queued(invocation) => {
            host.service_loop().lot();
            let answered = core::iter::from_fn(|| commands.take_outbound())
                .find(|envelope| envelope.invocation == invocation);
            match answered {
                Some(envelope) => envelope,
                None => panic!("setting.get is answered by the lot"),
            }
        }
    };
    let mut bytes = Vec::new();
    if let Err(error) = envelope.write_json(host.commands(), &mut bytes) {
        panic!("the envelope is written: {error}");
    }
    let answer: serde_json::Value = match serde_json::from_slice(&bytes) {
        Ok(value) => value,
        Err(error) => panic!("the envelope is JSON: {error}"),
    };
    let value = answer["result"]["states"][0]["value"]
        .as_str()
        .unwrap_or_default();
    value.matches("\"n\"").count()
}

#[test]
fn the_launch_reads_a_long_list_under_a_raised_cap() {
    let root =
        Folder(std::env::temp_dir().join(format!("t3dd-engine-list-cap-{}", std::process::id())));
    let project = root.0.join("project");
    let user = root.0.join("user");
    // The project raises the cap.
    put(
        &project.join("settings/project.toml"),
        "format = \"t3dd.settings.v1\"\n[values]\n\"setting.max_list_items\" = 2048\n",
    );
    // The file of the player, read before the freeze, gives a long list: one file per
    // project, named by its folder, under the folder of the projects of the user.
    put(
        &user
            .join(t3dd_settings::commands::DEV_USER_FOLDER)
            .join("project")
            .join(PLAYER_FILE_NAME),
        &format!(
            "{{\"format\": \"t3dd.settings.v1\", \"values\": {{\"notes.of_player\": {}}}}}",
            notes(NOTES)
        ),
    );
    // The command line, read before the freeze too, gives another.
    let mut arguments = vec![
        String::from("--project"),
        project.display().to_string(),
        String::from("--set"),
        format!("notes.of_command_line={}", notes(NOTES)),
    ];
    arguments.extend(
        [
            ("os.user_config_dir", user),
            ("os.user_data_dir", root.0.join("data")),
            ("os.user_cache_dir", root.0.join("cache")),
        ]
        .iter()
        .map(|(fact, folder)| format!("--fact={fact}={}", quoted(folder))),
    );
    let launched = start(HostLaunch {
        kind: HostKind::Tool,
        profile: HostProfile::Headless,
        arguments,
        sets: &NOTE_SETS,
    });
    let mut host = match launched {
        Ok(host) => host,
        Err(error) => panic!("the host starts: {}", t3dd_engine::error_text(&error)),
    };
    assert_eq!(items_of(&mut host, "notes.of_player"), NOTES);
    assert_eq!(items_of(&mut host, "notes.of_command_line"), NOTES);
}
