//! What the tests of the rest of the facade share: a folder of a test, removed at its end, whose
//! project folder takes the name the test chooses, with the three folders of the user given as
//! facts, so that nothing of the person running the tests is read or written; one test at a time,
//! since the hosts share the globals of the foundation.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

use t3dd_base::{HostKind, HostProfile};
use t3dd_engine::{HostLaunch, RunningHost, start};

/// Numbers the folders of the tests of a process apart.
static FOLDERS: AtomicU64 = AtomicU64::new(0);

/// The facts of the three folders of the user, each a folder of the test.
const USER_FOLDERS: [&str; 3] = [
    "os.user_config_dir",
    "os.user_data_dir",
    "os.user_cache_dir",
];

/// A folder of a test, removed at the end, failed or not, whose project is named by the test.
pub struct Folder {
    root: PathBuf,
    project: PathBuf,
}

impl Folder {
    /// A folder of a test whose project folder is named `project`.
    pub fn new(project: &str) -> Self {
        let root = std::env::temp_dir().join(format!(
            "t3dd-engine-l7b-{}-{}",
            std::process::id(),
            FOLDERS.fetch_add(1, Ordering::Relaxed)
        ));
        let folder = Self {
            project: root.join(project),
            root,
        };
        let made = USER_FOLDERS
            .iter()
            .map(|fact| folder.root.join(fact))
            .chain([folder.project.clone()]);
        for path in made {
            if let Err(error) = std::fs::create_dir_all(&path) {
                panic!("the folder of a test is made: {error}");
            }
        }
        folder
    }

    /// A host of the kind `tool`, without a track, started on the project.
    pub fn launch(&self) -> RunningHost {
        let mut arguments = vec![
            String::from("--project"),
            self.project.display().to_string(),
        ];
        arguments.extend(USER_FOLDERS.iter().map(|fact| {
            let path = serde_json::Value::from(self.root.join(fact).display().to_string());
            format!("--fact={fact}={path}")
        }));
        let launch = HostLaunch {
            kind: HostKind::Tool,
            profile: HostProfile::Headless,
            arguments,
            sets: &[],
        };
        match start(launch) {
            Ok(host) => host,
            Err(error) => panic!("the host starts: {}", t3dd_engine::error_text(&error)),
        }
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _removed = std::fs::remove_dir_all(&self.root);
    }
}

/// The hosts share the globals of the foundation: one test at a time.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

/// The guard of the test that runs.
pub fn alone() -> MutexGuard<'static, ()> {
    ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner)
}
