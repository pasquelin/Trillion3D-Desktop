//! A host of a unit test: its files in memory, its own, so that nothing of the person running the
//! tests is read or written and no test leaves its storage to another; one host at a time in the
//! process, the hosts sharing the globals of the foundation.

use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};

use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::{HostKind, HostProfile};
use t3dd_command::{MemoryStorage, StorageBackend, StorageRoot};
use t3dd_settings::test_support::{project_path, put_text};

use crate::boot::{HostLaunch, ProgramCommands, RunningHost, start_on};
use crate::settings::memory::MemoryPressureSettings;
use crate::test_support::user_fact_arguments;

/// Never two hosts together.
pub(crate) static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

/// A host of a unit test, alone in the process while it lives. Its fields drop in their order:
/// the host first, the hold on the process last, a test that fails included.
pub(crate) struct TestHost {
    /// The host.
    pub(crate) host: RunningHost,
    /// Its files, which the test may make answer later or fail.
    pub(crate) files: Arc<MemoryStorage>,
    /// The hold on the process.
    _alone: MutexGuard<'static, ()>,
}

thread_local! {
    /// The files of the host the test of this thread starts.
    static FILES: RefCell<Option<Arc<MemoryStorage>>> = const { RefCell::new(None) };
}

/// The storage of the host of the test of this thread, on any roots.
fn files_of_the_test(_roots: Vec<(StorageRoot, PathBuf)>) -> Box<dyn StorageBackend> {
    let files = FILES
        .with(|files| files.borrow().clone())
        .unwrap_or_default();
    Box::new(files)
}

/// A host of the kind `tool` on a project in memory, its three folders of the user given, with
/// `more` arguments; the reading of the pressure off unless `more` turns it on. It waits for
/// the host of another test to end.
pub(crate) fn host(more: &[&str]) -> TestHost {
    host_of(ProgramCommands::NONE, more)
}

/// `host`, whose program adds `program`.
pub(crate) fn host_of(program: ProgramCommands, more: &[&str]) -> TestHost {
    host_started(program, MemoryStorage::new(), more)
}

/// `host`, its project holding `settings`: the path of each file in the project, and its text.
pub(crate) fn host_on_project(settings: &[(&str, &str)], more: &[&str]) -> TestHost {
    let files = MemoryStorage::new();
    for (path, text) in settings {
        put_text(&files, &project_path(path), text);
    }
    host_started(ProgramCommands::NONE, files, more)
}

/// A host on `files`, whose program adds `program`.
fn host_started(program: ProgramCommands, files: MemoryStorage, more: &[&str]) -> TestHost {
    let alone = ONE_AT_A_TIME.locked();
    let files = Arc::new(files);
    FILES.with(|held| *held.borrow_mut() = Some(Arc::clone(&files)));
    let mut arguments = vec![String::from("--project=/t3dd-test/project")];
    arguments.extend(user_fact_arguments(std::path::Path::new("/t3dd-test")));
    arguments.push(String::from(t3dd_base::joined_text!(
        t3dd_settings::file::SET_FLAG,
        "=",
        MemoryPressureSettings::POLL_INTERVAL_MS_NAME,
        "=0"
    )));
    arguments.extend(more.iter().map(|argument| (*argument).to_owned()));
    let launch = HostLaunch {
        kind: HostKind::Tool,
        profile: HostProfile::Headless,
        arguments,
        sets: &[],
        program,
    };
    match start_on(launch, None, files_of_the_test) {
        Ok(host) => TestHost {
            host,
            files,
            _alone: alone,
        },
        Err(error) => panic!("the host starts: {}", crate::error_text(&error)),
    }
}
