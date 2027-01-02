//! The guard of the files of settings as the facade publishes it
//! (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/006-commandes-securite.md` §3.9.2):
//! made on the real folders of the host and on the files its launch names. A caller without the
//! scope `admin` who writes at such a path waits for a person. The tests share one working folder,
//! set before the first start.

#[expect(
    dead_code,
    reason = "the helpers of the tests of the facade, shared whole: this program uses some only"
)]
mod common;

use std::sync::LazyLock;

use t3dd_base::HostProfile;
use t3dd_base::test_support::{Outcome, TestFolder, write_file};
use t3dd_command::{AuthorKind, CallOrigin, CallRequest, CallSource, CallTicket, Grants, codes};
use t3dd_engine::{HostLaunch, ProgramCommands, RunningHost, start};
use t3dd_settings::commands::commands::FileMigrateCommand;

use self::common::{Project, alone, started};

/// The file of settings the launch names, in the working folder.
const LAUNCH_FILE: &str = "mine/launch.toml";

/// A file of settings that gives nothing.
const EMPTY: &str = "format = \"t3dd.settings.v1\"\n";

/// The working folder of the tests, the current one of the process once read.
static WORKING: LazyLock<std::io::Result<TestFolder>> = LazyLock::new(|| {
    let folder = TestFolder::new("t3dd-engine-files-guard");
    write_file(&folder.path().join(LAUNCH_FILE), EMPTY);
    std::env::set_current_dir(folder.path())?;
    Ok(folder)
});

/// A host of development on `project`, launched with `more` from the working folder.
fn launched(project: &Project, more: &[&str]) -> Outcome<RunningHost> {
    WORKING.as_ref().map_err(ToString::to_string)?;
    Ok(started(start(HostLaunch {
        kind: t3dd_base::HostKind::Tool,
        profile: HostProfile::Development,
        arguments: project.arguments(more),
        sets: &[],
        program: ProgramCommands::NONE,
    })))
}

/// Whether the migration of the file `path` waits for a person, asked by an agent granted every
/// class without `admin`.
fn waits(host: &RunningHost, path: &str) -> bool {
    let mut agent = CallSource::new(
        20,
        CallOrigin::Link,
        Grants::NONE.grant_all(),
        (AuthorKind::Agent, 20),
        false,
    );
    let args = format!(r#"{{"path":"{path}"}}"#);
    match host.commands().call(
        &mut agent,
        CallRequest::json(FileMigrateCommand::NAME, &args),
    ) {
        CallTicket::Ready(envelope) => envelope.error_code() == Some(codes::NEEDS_CONFIRMATION),
        CallTicket::Queued(_) => false,
    }
}

/// Fault posed: the guard not published: every path waits, a free one too.
#[test]
fn the_host_publishes_the_files_guard() -> Outcome {
    let _alone = alone();
    let project = Project::new(Some(EMPTY));
    let host = launched(&project, &[])?;
    for kept in [
        "project:settings/project.toml",
        "project:settings/platforms/mac.toml",
        "user:t3dd/all-projects.toml",
        "backup:x.toml",
    ] {
        assert!(waits(&host, kept), "{kept}");
    }
    for free in ["project:settings/profiles/a.toml", "project:notes.toml"] {
        assert!(!waits(&host, free), "{free}");
    }
    Ok(())
}

/// Fault posed: the files of the launch not given to the guard.
#[test]
fn a_settings_file_of_the_launch_waits_for_a_person() -> Outcome {
    let _alone = alone();
    let project = Project::new(Some(EMPTY));
    let host = launched(&project, &["--settings-file", LAUNCH_FILE])?;
    assert!(waits(&host, &format!("local:{LAUNCH_FILE}")));
    assert!(!waits(&host, "local:mine/other.toml"));
    drop(host);
    let host = launched(&project, &[])?;
    assert!(!waits(&host, &format!("local:{LAUNCH_FILE}")));
    Ok(())
}
