//! The cap of every list at the launch (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/168-reglages-les-fichiers.md` §3.11, amendment 25): a
//! launch reads the file of the player and the command line before the freeze resolves
//! `setting.max_list_items`, at the most it admits; the registry judges each list at the cap
//! resolved. A project that raises the cap keeps the long lists of the player and of the
//! command line. The host starts on a project of its own, in a folder of the temporary folder
//! of the system, its three folders of the user given as facts, so that nothing of the person
//! running the tests is read or written; the binary holds one test, so one host.

#[expect(
    dead_code,
    reason = "the helpers of the tests of the facade, shared whole: this program uses the project only"
)]
mod common;

use t3dd_command::test_support::{envelope_json, interface_person};
use t3dd_command::{CallRequest, CallTicket};
use t3dd_engine::RunningHost;
use t3dd_engine::test_support::user_config_folder;

use common::Project;
use t3dd_reflect::Reflect;
use t3dd_settings::commands::commands::GetCommand;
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

/// The count of items of the list `name`, as `setting.get` answers it.
fn items_of(host: &mut RunningHost, name: &str) -> usize {
    let mut person = interface_person();
    let args = format!(r#"{{"names":["{name}"]}}"#);
    let request = CallRequest::json(GetCommand::NAME, &args);
    let commands = std::sync::Arc::clone(host.commands());
    let envelope = match commands.call(&mut person, request) {
        CallTicket::Ready(envelope) => envelope,
        // Answered in the service batch: one lot of the loop serves it.
        CallTicket::Queued(invocation) => {
            host.service_loop().lot();
            let answered =
                t3dd_command::test_support::KeptAnswers::default().take(&commands, invocation);
            match answered {
                Some(envelope) => envelope,
                None => panic!("setting.get is answered by the lot"),
            }
        }
    };
    let answer = envelope_json(host.commands(), &envelope);
    let value = answer["result"]["states"][0]["value"]
        .as_str()
        .unwrap_or_default();
    value.matches("\"n\"").count()
}

#[test]
fn the_launch_reads_a_long_list_under_a_raised_cap() {
    // The project raises the cap.
    let project = Project::new(Some(
        "format = \"t3dd.settings.v1\"\n[values]\n\"setting.max_list_items\" = 2048\n",
    ));
    // The file of the player, read before the freeze, gives a long list: one file per
    // project, named by its folder, under the folder of the projects of the user.
    t3dd_base::test_support::write_file(
        &user_config_folder(project.root())
            .join(t3dd_settings::commands::DEV_USER_FOLDER)
            .join("project")
            .join(PLAYER_FILE_NAME),
        &format!(
            "{{\"format\": \"t3dd.settings.v1\", \"values\": {{\"notes.of_player\": {}}}}}",
            t3dd_settings::test_support::notes_json(NOTES)
        ),
    );
    // The command line, read before the freeze too, gives another.
    let set = format!(
        "notes.of_command_line={}",
        t3dd_settings::test_support::notes_json(NOTES)
    );
    let mut host = project.launch(&["--set", &set], &NOTE_SETS);
    assert_eq!(items_of(&mut host, "notes.of_player"), NOTES);
    assert_eq!(items_of(&mut host, "notes.of_command_line"), NOTES);
}
