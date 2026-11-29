//! What the tests of the facade share: the
//! wait for a fact, bounded by a count of looks, never by a delay; the folder of a test, removed
//! at its end, with its project and the three folders of the user (configuration, data, cache)
//! given as facts, so that nothing of the person running the tests is read or written.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use t3dd_base::{HostKind, HostProfile};
use t3dd_engine::{HostLaunch, RunningHost, start};
use t3dd_settings::SettingSetDecl;

/// The looks a test gives a fact before it fails: past them, the fact never comes.
pub const LOOKS: usize = 1 << 26;

/// Waits for `fact`, the thread yielding between two looks; fails past `LOOKS` looks.
pub fn wait_for(what: &str, mut fact: impl FnMut() -> bool) {
    wait_for_value(what, || fact().then_some(()));
}

/// Waits for the value `look` gives, the thread yielding between two looks; fails past
/// `LOOKS` looks.
pub fn wait_for_value<T>(what: &str, mut look: impl FnMut() -> Option<T>) -> T {
    for _ in 0..LOOKS {
        if let Some(value) = look() {
            return value;
        }
        std::thread::yield_now();
    }
    panic!("{what} does not come");
}

/// Waits for `line` in the file of the journal `file`, `step` run before each look: what moves
/// the records of the rings to the file (a lot that posts a drain, a drain, or nothing when the
/// loop runs). A record written in the tick of a drain waits for the next one: the line is
/// looked for, never the drain.
pub fn wait_for_line(file: &Path, line: &str, mut step: impl FnMut()) {
    wait_for(&format!("`{line}` in the file of the journal"), || {
        step();
        std::fs::read_to_string(file).is_ok_and(|written| written.contains(line))
    });
}

/// Numbers the folders of the tests of a process apart.
static FOLDERS: AtomicU64 = AtomicU64::new(0);

/// A project of a test, in a folder of its own, removed at the end, failed or not.
pub struct Project {
    /// The folder of the test.
    pub root: PathBuf,
}

impl Project {
    /// A project whose file of settings holds `project_toml`, when given.
    pub fn new(project_toml: Option<&str>) -> Self {
        let project = Self {
            root: std::env::temp_dir().join(format!(
                "t3dd-engine-{}-{}",
                std::process::id(),
                FOLDERS.fetch_add(1, Ordering::Relaxed)
            )),
        };
        let made = project
            .user_folders()
            .map(|(_, folder)| folder)
            .into_iter()
            .chain([project.folder().join("settings")]);
        for folder in made {
            if let Err(error) = std::fs::create_dir_all(&folder) {
                panic!("the folder of a test is made: {error}");
            }
        }
        if let Some(text) = project_toml
            && let Err(error) = std::fs::write(project.folder().join("settings/project.toml"), text)
        {
            panic!("the file of the project is written: {error}");
        }
        project
    }

    /// The folder of the project.
    pub fn folder(&self) -> PathBuf {
        self.root.join("project")
    }

    /// The folder of configuration of the user, given as a fact: the root `user`.
    pub fn user(&self) -> PathBuf {
        self.root.join("user")
    }

    /// The three folders of the user, by the name of their fact, under the folder of the test.
    fn user_folders(&self) -> [(&'static str, PathBuf); 3] {
        [
            ("os.user_config_dir", self.user()),
            ("os.user_data_dir", self.root.join("data")),
            ("os.user_cache_dir", self.root.join("cache")),
        ]
    }

    /// The arguments of a launch on this project, then `more`.
    pub fn arguments(&self, more: &[&str]) -> Vec<String> {
        let mut arguments = vec![
            String::from("--project"),
            self.folder().display().to_string(),
        ];
        arguments.extend(
            self.user_folders()
                .iter()
                .map(|(fact, folder)| format!("--fact={fact}={}", text(folder))),
        );
        arguments.extend(more.iter().map(|argument| (*argument).to_owned()));
        arguments
    }

    /// What launches a host of the kind `tool` on this project with `more`, passing `sets`.
    pub fn launching(&self, more: &[&str], sets: &'static [&'static SettingSetDecl]) -> HostLaunch {
        HostLaunch {
            kind: HostKind::Tool,
            profile: HostProfile::Headless,
            arguments: self.arguments(more),
            sets,
        }
    }

    /// A host started on this project with `more`, passing `sets`.
    pub fn launch(&self, more: &[&str], sets: &'static [&'static SettingSetDecl]) -> RunningHost {
        match start(self.launching(more, sets)) {
            Ok(host) => host,
            Err(error) => panic!("the host starts: {}", t3dd_engine::error_text(&error)),
        }
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _removed = std::fs::remove_dir_all(&self.root);
    }
}

/// A path as text, quoted as JSON: a value of `--fact` or `--set` read as a text.
pub fn text(path: &Path) -> String {
    serde_json::Value::from(path.display().to_string()).to_string()
}
