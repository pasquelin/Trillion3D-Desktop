//! What the tests of this crate and of the programs built on the facade share, and nothing the
//! crate ships (docs/regles/07-conventions-rust.md, the section on the test aids shared between
//! crates; docs/design/core.md amendment 69): the launch of a host of a test, its project and the
//! three folders of the user given as facts, so that nothing of the person running the tests is
//! read or written. The folder itself, removed at the end of the test, is the caller's
//! (`t3dd_base::test_support::TestFolder`).

use std::path::{Path, PathBuf};

use t3dd_base::{EngineError, HostKind, HostSet, ModuleName};
use t3dd_module::{
    ModuleDeclarations, ModuleDefinition, PrepareContext, PreparedModule, PresentModule,
};
use t3dd_reflect::Reflect;
use t3dd_settings::fact_names::{USER_CACHE_DIR, USER_CONFIG_DIR, USER_DATA_DIR};

/// The three facts of the folders of the user, each with the name of its folder under the folder
/// of a test.
const USER_FOLDERS: [(&str, &str); 3] = [
    (USER_CONFIG_DIR, "config"),
    (USER_DATA_DIR, "data"),
    (USER_CACHE_DIR, "cache"),
];

/// The three folders of the user of a launch of a test under `folder`, by the name of their fact:
/// configuration, data, cache, in this order. Nothing is made.
pub fn user_folders(folder: &Path) -> [(&'static str, PathBuf); 3] {
    USER_FOLDERS.map(|(fact, name)| (fact, folder.join(name)))
}

/// The folder of configuration of the user of a launch of a test under `folder`.
pub fn user_config_folder(folder: &Path) -> PathBuf {
    let [(_, config), _, _] = USER_FOLDERS;
    folder.join(config)
}

/// The three folders of the user under `folder` given as facts (`--fact=name=path`), nothing made.
/// A path is written as a text, unquoted: an absolute path never reads as a value of JSON, so it
/// is read back as the text it is on every system, the separators of Windows included.
pub fn user_fact_arguments(folder: &Path) -> [String; 3] {
    user_folders(folder).map(|(fact, path)| format!("--fact={fact}={}", path.display()))
}

/// The arguments of a launch of a test on the project `project`, then `more`: the folder of the
/// project and the three folders of the user under `folder` (absolute) made, those given as
/// facts. A failure of the test, said, when a folder cannot be made.
pub fn launch_arguments(folder: &Path, project: &Path, more: &[&str]) -> Vec<String> {
    let made = user_folders(folder).map(|(_, path)| path);
    for path in made.iter().map(PathBuf::as_path).chain([project]) {
        if let Err(error) = std::fs::create_dir_all(path) {
            panic!("the folder of a test {} is made: {error}", path.display());
        }
    }
    let mut arguments = vec![String::from("--project"), project.display().to_string()];
    arguments.extend(user_fact_arguments(folder));
    arguments.extend(more.iter().map(|argument| (*argument).to_owned()));
    arguments
}

/// The answer of the preparation of a module of the tests that is only declared: a host without a
/// track never prepares it, and a test that would is told so.
pub fn never_prepared() -> Result<Box<dyn PreparedModule>, EngineError> {
    Err(EngineError::new(
        t3dd_module::codes::STEP_FAILED,
        t3dd_base::message!("a module only declared is never prepared"),
    ))
}

/// A tie of the module of the links of the tests: its target gone, its source goes too.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, t3dd_ecs::Component)]
#[reflect(name = "bonds.tie")]
#[component(relation(targets = "one", on_target_destroyed = "destroy_source"))]
struct Tie;

/// A thread of the module of the links of the tests, under a key of its own: kept dangling.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, t3dd_ecs::Component)]
#[reflect(name = "bonds.thread")]
#[component(relation(
    targets = "many",
    on_target_destroyed = "keep_dangling",
    setting_key = "threads"
))]
struct Thread;

/// The components of the module of the links of the tests.
static BOND_TYPES: t3dd_ecs::ComponentSet = t3dd_ecs::component_set!(bonds: Tie, Thread);

/// A module of the tests that declares two types of link, and nothing else: `bonds.tie`, under its
/// own name as its key, and `bonds.thread`, under the key `threads`.
struct Bonds;

impl ModuleDefinition for Bonds {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        let mut declared = ModuleDeclarations::new();
        declared.components(&BOND_TYPES);
        Ok(declared)
    }

    fn prepare(
        &self,
        _context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        never_prepared()
    }
}

/// The module of the links of the tests, for a host of tools or of an editor.
static BONDS: PresentModule = PresentModule::new(
    ModuleName("bonds"),
    &[],
    HostSet::of(&[HostKind::Tool, HostKind::Editor]),
    &Bonds,
);

/// The modules of a host of the tests of the setting of the links (`ecs.relation.*`): the module
/// of the links of the tests alone, only declared.
pub static WITH_BONDS: [&PresentModule; 1] = [&BONDS];
