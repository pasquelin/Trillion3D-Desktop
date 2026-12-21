//! What the tests of this crate share: a test directory removed at the end, a writer of
//! project files, and a small engine to build games against.
//!
//! The engine of the tests is a workspace of tiny crates written by the test into its own
//! directory, never in the repository: crates of the foundation shaped as the generated
//! module list names them, a crate of the foundation with the three options of the
//! multiplayer, the reflection with its option of the texts, which the facade offers, and a
//! few modules; its crates take their edition from its manifest. None has a dependency
//! outside it, so Cargo resolves and builds it offline.

use std::path::{Path, PathBuf};

use t3dd_alloc::AllocatorChoice;
use t3dd_base::{EngineError, HostKind};
use t3dd_project::{
    CreateReport, GitProgram, ModuleCatalog, NewProject, Project, ProjectSettings, ProjectWriter,
    RustTools, SceneTypeScanner, VcsSettings,
};

use t3dd_base::test_support::Outcome;
use t3dd_base::test_support::TestFolder;

/// The toolchain of the repository, written beside the engine and the games of a test so
/// that Cargo and the compiler there are the repository's.
const TOOLCHAIN_FILE: &str = include_str!("../../../../rust-toolchain.toml");

/// A directory of the system's temporary directory, holding the toolchain of the repository,
/// removed with what it holds when dropped.
pub struct TestDirectory {
    folder: TestFolder,
}

impl TestDirectory {
    /// A new directory of the system's temporary directory, named after `label`.
    pub fn new(label: &str) -> std::io::Result<Self> {
        Self::new_in(&std::env::temp_dir(), label)
    }

    /// A new directory of `base`, named after `label`.
    pub fn new_in(base: &Path, label: &str) -> std::io::Result<Self> {
        let folder = TestFolder::new_in(base, &format!("t3dd-project-{label}"));
        std::fs::write(folder.path().join("rust-toolchain.toml"), TOOLCHAIN_FILE)?;
        Ok(Self { folder })
    }

    /// Its path.
    pub fn path(&self) -> &Path {
        self.folder.path()
    }
}

/// Writes files straight to the disk; the tool writes through its command registry, which
/// keeps a copy.
#[derive(Default)]
pub struct DiskWriter {
    /// Every file written, in order.
    pub written: Vec<PathBuf>,
}

impl ProjectWriter for DiskWriter {
    fn replace_file(&mut self, path: &Path, bytes: &[u8]) -> Result<(), EngineError> {
        let failed = |error: std::io::Error| {
            let at = path.display().to_string();
            let reason = error.to_string();
            EngineError::new(
                t3dd_project::codes::IO_FAILED,
                t3dd_base::message!(
                    "cannot write {at}: {reason}",
                    at = at.as_str(),
                    reason = reason.as_str()
                ),
            )
        };
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(failed)?;
        }
        std::fs::write(path, bytes).map_err(failed)?;
        self.written.push(path.to_path_buf());
        Ok(())
    }
}

/// Writes on the disk as [`DiskWriter`] does, another program writing `OTHER` at `at` just before.
pub struct AnotherWritesFirst {
    /// The file the other program writes.
    pub at: PathBuf,
}

impl AnotherWritesFirst {
    /// What the other program writes.
    pub const OTHER: &str = "# Of another.\n";

    /// The other program writes, when `path` is its file.
    fn other_writes(&self, path: &Path) {
        if path == self.at {
            assert!(std::fs::write(path, Self::OTHER).is_ok());
        }
    }
}

impl ProjectWriter for AnotherWritesFirst {
    fn replace_file(&mut self, path: &Path, bytes: &[u8]) -> Result<(), EngineError> {
        self.other_writes(path);
        DiskWriter::default().replace_file(path, bytes)
    }

    fn create_file(&mut self, path: &Path, bytes: &[u8]) -> Result<bool, EngineError> {
        self.other_writes(path);
        DiskWriter::default().create_file(path, bytes)
    }
}

/// Reads the types of the scenes of the tests: one `type = <name>` per line.
pub struct TypeLines;

impl SceneTypeScanner for TypeLines {
    fn types_used(&self, bytes: &[u8]) -> Result<Vec<String>, EngineError> {
        Ok(String::from_utf8_lossy(bytes)
            .lines()
            .filter_map(|line| line.strip_prefix("type = "))
            .map(str::to_owned)
            .collect())
    }
}

/// The programs of the toolchain this test is built with.
pub fn tools() -> RustTools {
    RustTools {
        cargo: PathBuf::from(env!("CARGO")),
        ..RustTools::default()
    }
}

/// A crate of the engine of the tests: its manifest's extra tables and its library.
pub struct FixtureCrate {
    /// Its name.
    pub name: &'static str,
    /// The tables of its manifest after `[package]`.
    pub manifest: &'static str,
    /// Its library.
    pub library: &'static str,
}

/// The library of a module crate: the definition the generated list points to.
pub const MODULE_LIBRARY: &str = "//! A module of the tests.\n\n/// Its definition.\npub struct Definition;\n\nimpl t3dd_module::ModuleDefinition for Definition {}\n\n/// What the generated list points to.\npub static MODULE: Definition = Definition;\n";

/// The crates of the engine of the tests.
const FIXTURE_CRATES: &[FixtureCrate] = &[
    FixtureCrate {
        name: "t3dd_base",
        manifest: "[package.metadata.t3dd]\nkind = \"socle\"\n",
        library: "//! The foundation types the generated list names.\n\n/// A module's name.\npub struct ModuleName(pub &'static str);\n\n/// A host.\n#[derive(Clone, Copy)]\npub enum HostKind {\n    /// A game.\n    Game,\n    /// The editor.\n    Editor,\n    /// A tool.\n    Tool,\n    /// A server.\n    Server,\n}\n\n/// A launch profile.\npub enum HostProfile {\n    /// Development.\n    Development,\n    /// A shipped game.\n    ShippedGame,\n}\n\n/// A set of hosts.\npub struct HostSet(pub u8);\n\nimpl HostSet {\n    /// The set of `hosts`.\n    pub const fn of(hosts: &[HostKind]) -> Self {\n        let mut bits = 0;\n        let mut at = 0;\n        while at < hosts.len() {\n            bits |= 1 << (hosts[at] as u8);\n            at += 1;\n        }\n        Self(bits)\n    }\n}\n\n/// An entry of the directory.\npub struct KnownModule {\n    /// The name.\n    pub name: ModuleName,\n    /// The other domains.\n    pub extra_domains: &'static [&'static str],\n    /// The hosts.\n    pub hosts: HostSet,\n}\n\n/// An error.\n#[derive(Debug)]\npub struct EngineError;\n",
    },
    FixtureCrate {
        name: "t3dd_alloc",
        manifest: "[package.metadata.t3dd]\nkind = \"socle\"\n\n[features]\nmimalloc-v2 = []\n",
        library: "//! The line of the global allocator.\n\n/// Installs nothing: the tests keep the system's allocator.\n#[macro_export]\nmacro_rules! install_engine_allocator {\n    ($choice:ident) => {\n        /// The choice of the line.\n        pub const ENGINE_ALLOCATOR: &str = stringify!($choice);\n    };\n}\n",
    },
    FixtureCrate {
        name: "t3dd_module",
        manifest: "[package.metadata.t3dd]\nkind = \"socle\"\n\n[dependencies]\nt3dd_base = { path = \"../t3dd_base\" }\n",
        library: "//! The contract of the modules, as the generated list names it.\n\n/// A module's behaviour.\npub trait ModuleDefinition: Sync {}\n\n/// A module of the game.\npub struct PresentModule {\n    /// Its name.\n    pub name: t3dd_base::ModuleName,\n    /// Its other domains.\n    pub extra_domains: &'static [&'static str],\n    /// What it requires.\n    pub requires: &'static [&'static str],\n    /// Its hosts.\n    pub hosts: t3dd_base::HostSet,\n    /// Whether switching it asks `admin`.\n    pub switch_needs_admin: bool,\n    /// Its definition.\n    pub module: &'static dyn ModuleDefinition,\n    /// Whether it reloads.\n    pub reloadable: bool,\n    /// Its load fingerprint.\n    pub fingerprint: LoadFingerprint,\n    /// The facts without which it is blocked.\n    pub needs: &'static [&'static str],\n    /// Whether it is on at the launch.\n    pub initial_state: InitialState,\n}\n\n/// Whether a module is on at the launch, by profile.\npub struct InitialState {\n    /// In development.\n    pub development: bool,\n    /// In a shipped game.\n    pub shipped: bool,\n}\n\n/// A load fingerprint.\npub struct LoadFingerprint {\n    /// The compiler.\n    pub toolchain: [u8; 16],\n    /// The options.\n    pub build_options: [u8; 16],\n    /// The interface.\n    pub api_catalog: [u8; 16],\n}\n\n/// A build mark.\npub struct BuildMark(pub &'static str);\n",
    },
    FixtureCrate {
        name: "t3dd_reflect",
        manifest: "[package.metadata.t3dd]\nkind = \"socle\"\n\n[features]\ndescriptions = []\n",
        library: "//! The reflection, whose option holds the explanations of the commands.\n",
    },
    FixtureCrate {
        name: "t3dd_engine",
        manifest: "[package.metadata.t3dd]\nkind = \"socle\"\n\n[features]\ndescriptions = [\"t3dd_reflect/descriptions\"]\n\n[dependencies]\nt3dd_base = { path = \"../t3dd_base\" }\nt3dd_module = { path = \"../t3dd_module\" }\nt3dd_reflect = { path = \"../t3dd_reflect\" }\n",
        library: "//! The facade, as a new game calls it.\n\n/// Builds the engine.\npub struct EngineBuilder {\n    mark: &'static str,\n}\n\nimpl EngineBuilder {\n    /// A builder.\n    pub fn new(_host: t3dd_base::HostKind, _profile: t3dd_base::HostProfile) -> Self {\n        Self { mark: \"\" }\n    }\n\n    /// The modules of the game.\n    pub fn modules(\n        self,\n        present: &'static [&'static t3dd_module::PresentModule],\n        directory: &'static [t3dd_base::KnownModule],\n        mark: t3dd_module::BuildMark,\n    ) -> Self {\n        std::hint::black_box((present.len(), directory.len()));\n        Self { mark: mark.0 }\n    }\n\n    /// The global allocator of the game.\n    pub fn allocator(self, choice: &'static str) -> Self {\n        std::hint::black_box(choice);\n        self\n    }\n\n    /// Starts the engine.\n    pub fn start(self) -> Result<Engine, t3dd_base::EngineError> {\n        Ok(Engine { mark: self.mark })\n    }\n}\n\n/// The engine.\npub struct Engine {\n    mark: &'static str,\n}\n\nimpl Engine {\n    /// Runs it: reads the mark, as `engine.info` does.\n    pub fn run(&mut self) -> Result<(), t3dd_base::EngineError> {\n        std::hint::black_box(self.mark);\n        Ok(())\n    }\n}\n",
    },
    FixtureCrate {
        name: "t3dd_frame",
        manifest: "[package.metadata.t3dd]\nkind = \"socle\"\n\n[features]\nrollback = []\npaired-tracks = []\nreplication = []\n",
        library: "//! A crate of the foundation with the options of the multiplayer.\n",
    },
    FixtureCrate {
        name: "t3dd_scene",
        manifest: "[package.metadata.t3dd]\nchantier = \"P1\"\nkind = \"module\"\n\n[package.metadata.t3dd.module]\ninitial-state = { development = \"on\", shipped = \"on\" }\nname = \"scene\"\nhosts = [\"game\", \"editor\", \"tool\", \"server\"]\nactive-by-default = true\nprovides = [\"Prop\"]\n\n[features]\nfast = []\n\n[dependencies]\nt3dd_module = { path = \"../t3dd_module\" }\n",
        library: MODULE_LIBRARY,
    },
    FixtureCrate {
        name: "t3dd_link",
        manifest: "[package.metadata.t3dd]\nchantier = \"P1\"\nkind = \"module\"\n\n[package.metadata.t3dd.module]\ninitial-state = { development = \"on\", shipped = \"off\" }\nname = \"link\"\nhosts = [\"game\", \"editor\", \"tool\", \"server\"]\nactive-by-default = true\ndefault-only-in = \"test\"\nswitch-scope = \"admin\"\n\n[dependencies]\nt3dd_module = { path = \"../t3dd_module\" }\n",
        library: MODULE_LIBRARY,
    },
    FixtureCrate {
        name: "t3dd_net",
        manifest: "[package.metadata.t3dd]\nchantier = \"P9\"\nkind = \"module\"\n\n[package.metadata.t3dd.module]\ninitial-state = { development = \"on\", shipped = \"on\" }\nname = \"net\"\nhosts = [\"game\", \"server\"]\nactive-by-default = true\nprovides = [\"NetworkIdentity\"]\n\n[dependencies]\nt3dd_module = { path = \"../t3dd_module\" }\nt3dd_frame = { path = \"../t3dd_frame\", features = [\"rollback\", \"paired-tracks\", \"replication\"] }\n",
        library: MODULE_LIBRARY,
    },
    FixtureCrate {
        name: "t3dd_renderer",
        manifest: "[package.metadata.t3dd]\nchantier = \"P3\"\nkind = \"module\"\n\n[package.metadata.t3dd.module]\ninitial-state = { development = \"on\", shipped = \"on\" }\nname = \"renderer\"\nhosts = [\"game\", \"editor\"]\nactive-by-default = true\n\n[dependencies]\nt3dd_module = { path = \"../t3dd_module\" }\n",
        library: MODULE_LIBRARY,
    },
    FixtureCrate {
        name: "t3dd_sky",
        manifest: "[package.metadata.t3dd]\nchantier = \"P3c\"\nkind = \"module\"\n\n[package.metadata.t3dd.module]\ninitial-state = { development = \"on\", shipped = \"on\" }\nname = \"sky\"\nhosts = [\"game\", \"editor\"]\nrequires = [\"renderer\"]\nneeds = [\"device.gpu\"]\nprovides = [\"ScatteringSky\"]\n\n[dependencies]\nt3dd_module = { path = \"../t3dd_module\" }\nt3dd_renderer = { path = \"../t3dd_renderer\" }\n",
        library: MODULE_LIBRARY,
    },
    FixtureCrate {
        name: "t3dd_inspector",
        manifest: "[package.metadata.t3dd]\nchantier = \"P3b\"\nkind = \"module\"\n\n[package.metadata.t3dd.module]\ninitial-state = { development = \"on\", shipped = \"on\" }\nname = \"inspector\"\nhosts = [\"game\", \"editor\"]\nrequires = [\"sky\"]\ndefault-only-in = \"development\"\nreloadable = true\n\n[dependencies]\nt3dd_module = { path = \"../t3dd_module\" }\nt3dd_sky = { path = \"../t3dd_sky\" }\n",
        library: MODULE_LIBRARY,
    },
];

/// The edition of Rust the engine of the tests is written in.
pub const ENGINE_EDITION: &str = "2024";

/// Writes the engine of the tests at `root`, written in the edition `edition`, which its
/// crates take from its manifest.
pub fn write_engine(root: &Path, edition: &str) -> std::io::Result<()> {
    std::fs::create_dir_all(root)?;
    std::fs::write(
        root.join("Cargo.toml"),
        format!(
            "[workspace]\nmembers = [\"crates/*\"]\nresolver = \"3\"\n\n[workspace.package]\nedition = \"{edition}\"\n"
        ),
    )?;
    for fixture in FIXTURE_CRATES {
        write_crate(root, fixture)?;
    }
    Ok(())
}

/// Writes the crate `fixture` in the engine of the tests at `root`.
fn write_crate(root: &Path, fixture: &FixtureCrate) -> std::io::Result<()> {
    let directory = root.join("crates").join(fixture.name);
    std::fs::create_dir_all(directory.join("src"))?;
    std::fs::write(
        directory.join("Cargo.toml"),
        format!(
            "[package]\nname = \"{}\"\nversion = \"0.0.0\"\nedition.workspace = true\ndescription = \"The {} of the tests.\"\n\n{}",
            fixture.name, fixture.name, fixture.manifest
        ),
    )?;
    std::fs::write(directory.join("src/lib.rs"), fixture.library)
}

/// The manifest of the game at `game`, its text, and its line of the dependency on the facade,
/// for a test that edits it by hand.
pub fn facade_line(game: &Path) -> Outcome<(PathBuf, String, String)> {
    let manifest = game.join("Cargo.toml");
    let text = std::fs::read_to_string(&manifest)?;
    let facade = text
        .lines()
        .find(|line| line.starts_with("t3dd_engine = "))
        .ok_or("the dependency on the facade")?
        .to_owned();
    Ok((manifest, text, facade))
}

/// A test directory with the engine of the tests in `engine/` and its catalogue.
pub struct Fixture {
    /// The test directory.
    pub directory: TestDirectory,
    /// The root of the engine.
    pub engine: PathBuf,
    /// The catalogue drawn from it.
    pub catalog: ModuleCatalog,
    /// The programs of the toolchain.
    pub tools: RustTools,
    /// The target of the machine.
    pub target: String,
    /// Its system.
    pub platform: String,
    /// The settings of the projects made, their defaults.
    pub settings: ProjectSettings,
}

impl Fixture {
    /// Writes the engine and exports its catalogue, in the system's temporary directory.
    pub fn new(label: &str) -> Outcome<Self> {
        Self::in_directory(TestDirectory::new(label)?)
    }

    /// Writes the engine and exports its catalogue, in `directory`.
    pub fn in_directory(directory: TestDirectory) -> Outcome<Self> {
        Self::of_edition(directory, ENGINE_EDITION)
    }

    /// Writes the engine, written in the edition `edition`, and exports its catalogue, in
    /// `directory`.
    pub fn of_edition(directory: TestDirectory, edition: &str) -> Outcome<Self> {
        Self::of_edition_with(directory, edition, &[])
    }

    /// Writes the engine with the crates `more` besides its own, and exports its catalogue,
    /// in the system's temporary directory.
    pub fn with_crates(label: &str, more: &[FixtureCrate]) -> Outcome<Self> {
        Self::of_edition_with(TestDirectory::new(label)?, ENGINE_EDITION, more)
    }

    /// Writes the engine, written in the edition `edition`, with the crates `more` besides
    /// its own, and exports its catalogue, in `directory`.
    fn of_edition_with(
        directory: TestDirectory,
        edition: &str,
        more: &[FixtureCrate],
    ) -> Outcome<Self> {
        let engine = directory.path().join("engine");
        write_engine(&engine, edition)?;
        for fixture in more {
            write_crate(&engine, fixture)?;
        }
        let tools = tools();
        let mut writer = DiskWriter::default();
        let catalog_file = directory.path().join("modules.toml");
        let exported = t3dd_project::export_catalog(&engine, &catalog_file, &tools, &mut writer)?;
        let target = tools.host_triple(directory.path())?;
        let platform = tools.target_facts(&target, directory.path())?.os;
        Ok(Self {
            catalog: exported.catalog,
            directory,
            engine,
            tools,
            target,
            platform,
            settings: ProjectSettings::default(),
        })
    }

    /// The project of the game at `game`, built for the machine's target.
    pub fn project(&self, game: &Path) -> Result<Project<'_>, EngineError> {
        self.project_with(game, &self.settings)
    }

    /// The project of the game at `game`, built for the machine's target, with `settings`.
    pub fn project_with(
        &self,
        game: &Path,
        settings: &ProjectSettings,
    ) -> Result<Project<'_>, EngineError> {
        Project::new(
            game.to_path_buf(),
            self.engine.clone(),
            &self.catalog,
            &self.tools,
            &self.target,
            settings,
        )
    }

    /// The directory of a game named `name`.
    pub fn game_path(&self, name: &str) -> PathBuf {
        self.directory.path().join(name)
    }

    /// The new game `name`, with `modules` (those a new game takes when none), prepared for
    /// git as `vcs` says.
    pub fn new_project(
        &self,
        name: &str,
        modules: Option<&[&str]>,
        vcs: Option<bool>,
    ) -> NewProject<'_> {
        NewProject {
            path: self.game_path(name),
            host: HostKind::Game,
            platform: self.platform.clone(),
            modules: modules.map(|names| names.iter().map(|name| (*name).to_owned()).collect()),
            vcs,
            engine_root: self.engine.clone(),
            catalog: &self.catalog,
            tools: &self.tools,
            target: self.target.clone(),
            allocator: AllocatorChoice::Auto,
            settings: &self.settings,
        }
    }

    /// Creates the game `name` with `modules` (those a new game takes when none), not
    /// prepared for git.
    pub fn create_game(
        &self,
        name: &str,
        modules: Option<&[&str]>,
    ) -> Result<(PathBuf, CreateReport), EngineError> {
        let settings = VcsSettings::default();
        self.create_game_for_git(
            name,
            modules,
            Some(false),
            &settings,
            &GitProgram::new(&settings),
        )
    }

    /// Creates the game `name` with `modules` (those a new game takes when none), prepared for
    /// git as `vcs` and `settings` say, through `git`.
    pub fn create_game_for_git(
        &self,
        name: &str,
        modules: Option<&[&str]>,
        vcs: Option<bool>,
        settings: &VcsSettings,
        git: &GitProgram,
    ) -> Result<(PathBuf, CreateReport), EngineError> {
        let game = self.new_project(name, modules, vcs);
        let report = game.create(settings, git, &mut DiskWriter::default())?;
        Ok((game.path, report))
    }
}

/// A program of the tests that notes each run, its arguments on one line, then runs the
/// real one.
#[cfg(unix)]
pub struct CountedProgram {
    /// The program to run in place of the real one.
    pub program: PathBuf,
    /// Where each run is noted.
    log: PathBuf,
}

#[cfg(unix)]
impl CountedProgram {
    /// A program named `name` in `directory` that notes its runs and runs `real`.
    pub fn new(directory: &Path, name: &str, real: &Path) -> std::io::Result<Self> {
        use std::os::unix::fs::PermissionsExt;

        let program = directory.join(name);
        let log = directory.join(format!("{name}.runs"));
        std::fs::write(
            &program,
            format!(
                "#!/bin/sh\necho \"$*\" >> '{}'\nexec '{}' \"$@\"\n",
                log.display(),
                real.display()
            ),
        )?;
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755))?;
        Ok(Self { program, log })
    }

    /// The runs noted whose arguments hold `word`.
    pub fn runs_with(&self, word: &str) -> std::io::Result<usize> {
        match std::fs::read_to_string(&self.log) {
            Ok(text) => Ok(text.lines().filter(|line| line.contains(word)).count()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(0),
            Err(error) => Err(error),
        }
    }

    /// Forgets the runs noted so far.
    pub fn forget(&self) -> std::io::Result<()> {
        match std::fs::remove_file(&self.log) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        }
    }
}
