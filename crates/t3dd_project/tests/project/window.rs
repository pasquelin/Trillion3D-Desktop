//! Each action of the module window of the editor (docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/014-core-surface-de-commande.md §9, « Dans
//! l'éditeur ») played through the command behind it, and the check that asks to generate
//! the list again after a dependency added by hand.

use std::path::Path;

use t3dd_base::EngineError;
use t3dd_base::test_support::Outcome;
use t3dd_project::{
    BuildMarkSettings, CommandClass, ListFilter, OnlyIn, Project, ProjectSettings, Suggestion,
    codes, command,
};

use crate::support::{AnotherWritesFirst, DiskWriter, Fixture, TypeLines, facade_line};

/// The settings of a project whose list holds one build mark.
fn one_build_mark() -> ProjectSettings {
    ProjectSettings {
        build_mark: BuildMarkSettings { max_variants: 1 },
        ..ProjectSettings::default()
    }
}

/// The project of `game` under one build mark allowed, checked to refuse the adding of `sky`
/// as too many build variants.
#[track_caller]
fn refusing_a_second_build_mark<'f>(fixture: &'f Fixture, game: &Path) -> Outcome<Project<'f>> {
    let project = fixture.project_with(game, &one_build_mark())?;
    let refused = project
        .add_module("sky", None, false, &mut DiskWriter::default())
        .err()
        .ok_or("one build mark allowed")?;
    assert_eq!(refused.code, codes::TOO_MANY_BUILD_VARIANTS);
    Ok(project)
}

/// The action of the window is played by the command `name`, of class `class`.
fn played_by(name: &str, class: CommandClass) {
    assert_eq!(
        command(name).map(|found| found.class),
        Some(class),
        "{name}"
    );
}

/// The names of the modules of `list`, the game's manifest read without a refusal.
fn names(list: &t3dd_project::ModuleList) -> Vec<&str> {
    assert!(list.game_refused.is_none(), "{:?}", list.game_refused);
    list.rows.iter().map(|row| row.name.as_str()).collect()
}

#[test]
fn module_window_actions_played_by_their_commands() -> Outcome {
    let fixture = Fixture::new("window")?;
    let (game, _) = fixture.create_game("window", Some(&["scene", "sky"]))?;
    let project = fixture.project(&game)?;
    let mut writer = DiskWriter::default();

    // List the modules of the engine, with what the window shows, and filter them.
    played_by("project.module.list", CommandClass::Observe);
    let all = project.list_modules(ListFilter::All, None)?;
    assert_eq!(all.rows.len(), fixture.catalog.modules().len());
    let taken = project.list_modules(ListFilter::Taken, None)?;
    assert_eq!(names(&taken), ["renderer", "scene", "sky"]);
    let renderer = taken.rows.first().ok_or("the renderer")?;
    assert_eq!(renderer.required_by, ["sky"]);
    assert_eq!(renderer.only_in, Some(OnlyIn::All));
    assert_eq!(renderer.work_package, "P3");
    assert_eq!(
        names(&project.list_modules(ListFilter::NotTaken, None)?),
        ["inspector", "link", "net"]
    );
    assert_eq!(
        names(&project.list_modules(ListFilter::Default, None)?),
        ["link", "net", "renderer", "scene"]
    );

    // The detail of one module.
    played_by("project.module.describe", CommandClass::Observe);
    let sky = project.describe_module("sky", None)?;
    assert_eq!(sky.requires, ["renderer"]);
    assert_eq!(sky.provides, ["ScatteringSky"]);
    assert_eq!(sky.domains, ["sky"]);
    assert_eq!(sky.row.description, "The t3dd_sky of the tests.");
    assert_eq!(
        project
            .describe_module("water", None)
            .map_err(|error| error.code)
            .err(),
        Some(codes::MODULE_UNKNOWN)
    );

    // The switch, on: what comes with the module is shown before the click.
    played_by("project.module.add", CommandClass::Persist);
    let manifest_before = std::fs::read(game.join("Cargo.toml"))?;
    let preview = project.add_module("inspector", None, true, &mut writer)?;
    assert!(preview.dry_run && preview.list.is_none());
    assert_eq!(preview.added.len(), 1);
    assert_eq!(
        preview.added[0].only_in,
        OnlyIn::Development,
        "its default mark"
    );
    assert_eq!(
        std::fs::read(game.join("Cargo.toml"))?,
        manifest_before,
        "a dry run writes nothing"
    );
    let added = project.add_module("inspector", None, false, &mut writer)?;
    assert!(added.list.is_some_and(|list| list.written));

    // The mark, at the taking.
    let link = project.add_module("link", Some(OnlyIn::Development), false, &mut writer)?;
    assert_eq!(link.added[0].only_in, OnlyIn::Development);
    assert_eq!(
        project
            .add_module("link", Some(OnlyIn::All), false, &mut writer)
            .map_err(|error| error.code)
            .err(),
        Some(codes::MODULE_TAKEN_WITH_OTHER_MARK)
    );

    // The mark, afterwards; refused when a module would be kept without what it requires.
    played_by("project.module.set", CommandClass::Persist);
    let marked = project.set_module_mark("link", OnlyIn::Test, false, &mut writer)?;
    assert_eq!(marked.marked[0].only_in, OnlyIn::Test);
    let refused = project
        .set_module_mark("renderer", OnlyIn::Test, false, &mut writer)
        .err()
        .ok_or("a renderer kept only in test leaves the sky without it")?;
    assert_eq!(refused.code, codes::ONLY_IN_WIDENS);
    assert!(refused.to_string().contains("sky"));

    // The switch, off: refused while a taken module requires it, with the modules named;
    // with `cascade`, they leave too, in stop order, shown first.
    played_by("project.module.remove", CommandClass::Persist);
    let required = project
        .remove_module("sky", false, false, &mut writer)
        .err()
        .ok_or("the inspector requires the sky")?;
    assert_eq!(required.code, codes::MODULE_REQUIRED);
    assert!(required.to_string().contains("inspector"));
    let preview = project.remove_module("sky", true, true, &mut writer)?;
    let leaving: Vec<&str> = preview
        .removed
        .iter()
        .map(|change| change.module.as_str())
        .collect();
    assert_eq!(leaving, ["inspector", "sky"]);
    project.remove_module("sky", true, false, &mut writer)?;
    assert_eq!(
        names(&project.list_modules(ListFilter::Taken, None)?),
        ["link", "renderer", "scene"]
    );

    // The advice: a taken module no scene needs, a module a scene needs, and, for
    // information, a module a new project takes.
    played_by("project.module.suggest", CommandClass::Control);
    project.add_module("sky", None, false, &mut writer)?;
    let levels = game.join("levels");
    std::fs::create_dir_all(&levels)?;
    std::fs::write(
        levels.join("start.scene.toml"),
        "type = Prop\ntype = NetworkIdentity\n",
    )?;
    let advice = project.suggest(Some(&TypeLines))?;
    assert_eq!(advice.scenes_read, [levels.join("start.scene.toml")]);
    assert_eq!(
        advice.suggestions,
        [
            Suggestion::Unused {
                module: String::from("sky"),
                provided: vec![String::from("ScatteringSky")],
            },
            Suggestion::Missing {
                module: String::from("net"),
                type_name: String::from("NetworkIdentity"),
                scene: levels.join("start.scene.toml"),
            },
            Suggestion::DefaultAbsent {
                module: String::from("net"),
            },
        ]
    );
    assert_eq!(
        names(&project.list_modules(ListFilter::Suggested, Some(&TypeLines))?),
        ["net", "sky"]
    );
    let net = project.describe_module("net", Some(&TypeLines))?;
    assert_eq!(net.suggestions.len(), 2);
    Ok(())
}

#[test]
fn check_asks_to_generate_after_a_hand_edit() -> Outcome {
    let fixture = Fixture::new("check")?;
    let (game, _) = fixture.create_game("edited", Some(&["scene"]))?;
    let project = fixture.project(&game)?;
    project.check()?;

    // A module dependency added by hand, as a merge of two branches can leave it.
    let manifest = game.join("Cargo.toml");
    let text = std::fs::read_to_string(&manifest)?;
    let scene_line = text
        .lines()
        .find(|line| line.starts_with("t3dd_scene"))
        .ok_or("the dependency on the scene")?;
    let sky_line = scene_line.replace("t3dd_scene", "t3dd_sky");
    std::fs::write(
        &manifest,
        text.replace(scene_line, &format!("{scene_line}\n{sky_line}")),
    )?;
    // The sky brings the renderer, which the game's code cannot name: refused, named.
    let indirect = project
        .check()
        .err()
        .ok_or("the renderer is linked only through the sky")?;
    assert_eq!(indirect.code, codes::MODULE_INDIRECT);
    assert!(indirect.to_string().contains("renderer"), "{indirect}");
    assert_eq!(
        indirect.message.template().hint_command,
        Some("project.module.add")
    );
    let renderer_line = scene_line.replace("t3dd_scene", "t3dd_renderer");
    let text = std::fs::read_to_string(&manifest)?;
    std::fs::write(
        &manifest,
        text.replace(scene_line, &format!("{renderer_line}\n{scene_line}")),
    )?;

    let stale = project
        .check()
        .err()
        .ok_or("the list no longer matches the game")?;
    assert_eq!(stale.code, codes::LIST_STALE);
    assert_eq!(
        stale.message.template().hint_command,
        Some("project.module.generate")
    );
    assert!(stale.to_string().contains("renderer, sky"), "{stale}");
    let advice = project.suggest(None)?;
    assert!(advice.suggestions.contains(&Suggestion::NotGenerated {
        module: String::from("sky")
    }));

    project.generate(&mut DiskWriter::default())?;
    project.check()?;
    Ok(())
}

#[test]
fn network_module_that_serves_nothing_is_suggested() -> Outcome {
    let fixture = Fixture::new("unused-net")?;
    // A new game takes the network by default; its one scene names none of its types.
    let (game, _) = fixture.create_game("lonely", Some(&["scene", "net"]))?;
    // Without a scene, nothing says the network serves none.
    let before = fixture.project(&game)?.file_suggestions(Some(&TypeLines))?;
    assert!(
        !before
            .suggestions
            .iter()
            .any(|suggestion| matches!(suggestion, Suggestion::Unused { .. }))
    );
    let parts = game.join("levels").join("start.scene");
    std::fs::create_dir_all(&parts)?;
    std::fs::write(parts.join("props.toml"), "type = Prop\n")?;
    let built = game.join("target").join("copy.scene");
    std::fs::create_dir_all(&built)?;
    std::fs::write(built.join("old.toml"), "type = Gone\n")?;
    let advice = fixture.project(&game)?.file_suggestions(Some(&TypeLines))?;
    assert_eq!(
        advice.scenes_read,
        [parts.join("props.toml")],
        "the build directory is not read"
    );
    assert!(advice.suggestions.contains(&Suggestion::Unused {
        module: String::from("net"),
        provided: vec![String::from("NetworkIdentity")],
    }));
    assert!(!advice.suggestions.iter().any(|suggestion| matches!(
        suggestion,
        Suggestion::Unused { module, .. } if module == "scene"
    )));
    Ok(())
}

#[test]
fn catalogue_drawn_from_the_manifests_of_the_engine() -> Outcome {
    let fixture = Fixture::new("catalogue")?;
    let catalog = &fixture.catalog;
    let modules: Vec<&str> = catalog
        .modules()
        .iter()
        .map(|module| module.name.as_str())
        .collect();
    assert_eq!(
        modules,
        ["inspector", "link", "net", "renderer", "scene", "sky"]
    );
    let link = catalog.module("link").ok_or("the link")?;
    assert_eq!(link.crate_name, "t3dd_link");
    assert_eq!(link.path, "crates/t3dd_link");
    assert_eq!(link.default_only_in, OnlyIn::Test);
    assert!(link.switch_needs_admin && link.active_by_default);
    assert_eq!(link.description, "The t3dd_link of the tests.");
    let inspector = catalog.module("inspector").ok_or("the inspector")?;
    assert!(inspector.reloadable && !inspector.active_by_default);
    assert_eq!(inspector.work_package, "P3b");
    let crates: Vec<&str> = catalog
        .engine_crates()
        .iter()
        .map(|known| known.name.as_str())
        .collect();
    assert_eq!(crates, t3dd_project::ENGINE_CRATES);
    // The written catalogue reads back the same.
    let written = std::fs::read_to_string(fixture.directory.path().join("modules.toml"))?;
    assert_eq!(&t3dd_project::ModuleCatalog::parse(&written)?, catalog);
    Ok(())
}

#[test]
fn a_change_that_cannot_generate_its_list_leaves_the_manifest() -> Outcome {
    let fixture = Fixture::new("rollback")?;
    let (game, _) = fixture.create_game("steady", Some(&["scene"]))?;
    let manifest = game.join("Cargo.toml");
    let before = std::fs::read(&manifest)?;
    let broken_tools = t3dd_project::RustTools {
        cargo: fixture.directory.path().join("no-cargo-here"),
        ..fixture.tools.clone()
    };
    let mut broken = fixture.project(&game)?;
    broken.tools = &broken_tools;
    let mut writer = DiskWriter::default();
    assert_eq!(
        broken
            .add_module("sky", None, false, &mut writer)
            .map_err(|error| error.code)
            .err(),
        Some(codes::PROGRAM_FAILED)
    );
    assert_eq!(
        std::fs::read(&manifest)?,
        before,
        "the manifest is given back"
    );
    // Only what changed is written back: the lock file Cargo never reached is left.
    assert!(
        !writer
            .written
            .iter()
            .any(|written| written.ends_with("Cargo.lock")),
        "{:?}",
        writer.written
    );
    // Asked again, the change is made whole.
    let project = fixture.project(&game)?;
    let added = project.add_module("sky", None, false, &mut writer)?;
    assert_eq!(added.added.len(), 2, "the sky and the renderer it requires");
    project.check()?;
    // A change that changes nothing still mends a stale list.
    std::fs::remove_file(project.engine_modules_path())?;
    let again = project.add_module("sky", None, false, &mut writer)?;
    assert!(again.is_empty());
    assert!(again.list.is_some_and(|list| list.written));
    project.check()?;
    Ok(())
}

#[test]
fn adding_a_module_never_leaves_a_taker_without_it() -> Outcome {
    let fixture = Fixture::new("widening")?;
    let (game, _) = fixture.create_game("taker", Some(&["scene", "renderer"]))?;
    // The inspector, kept in every output by hand, requires the sky, which is not taken.
    let manifest = game.join("Cargo.toml");
    let text = std::fs::read_to_string(&manifest)?;
    let scene_line = text
        .lines()
        .find(|line| line.starts_with("t3dd_scene"))
        .ok_or("the dependency on the scene")?;
    let inspector_line = scene_line.replace("t3dd_scene", "t3dd_inspector");
    std::fs::write(
        &manifest,
        text.replace(scene_line, &format!("{inspector_line}\n{scene_line}")),
    )?;
    let refused = fixture
        .project(&game)?
        .add_module(
            "sky",
            Some(OnlyIn::Development),
            false,
            &mut DiskWriter::default(),
        )
        .err()
        .ok_or("the inspector would be shipped without the sky")?;
    assert_eq!(refused.code, codes::ONLY_IN_WIDENS);
    assert!(refused.to_string().contains("inspector"), "{refused}");
    Ok(())
}

#[test]
fn creation_is_whole_and_can_be_asked_again() -> Outcome {
    let fixture = Fixture::new("create")?;
    let broken_tools = t3dd_project::RustTools {
        cargo: fixture.directory.path().join("no-cargo-here"),
        ..fixture.tools.clone()
    };
    let mut request = fixture.new_project("fresh", Some(&["scene"]), Some(false));
    request.tools = &broken_tools;
    let settings = t3dd_project::VcsSettings::default();
    let git = t3dd_project::GitProgram::new(&settings);
    assert!(
        request
            .create(&settings, &git, &mut DiskWriter::default())
            .is_err()
    );
    let game = fixture.game_path("fresh");
    assert!(!game.join("Cargo.toml").exists(), "nothing written");
    let siblings: Vec<String> = std::fs::read_dir(fixture.directory.path())?
        .filter_map(Result::ok)
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| name.contains("fresh") && name != "fresh")
        .collect();
    assert!(siblings.is_empty(), "no copy left: {siblings:?}");
    // Asked again, it is made; git that cannot be started is a warning, which says to
    // install it.
    let missing_git = t3dd_project::GitProgram {
        program: fixture.directory.path().join("no-git-here"),
        search_path: None,
    };
    let created = fixture
        .new_project("fresh", Some(&["scene"]), Some(true))
        .create(&settings, &missing_git, &mut DiskWriter::default())?;
    assert!(created.vcs.is_none());
    let warning = created.warnings.first().ok_or("git missing said")?;
    assert_eq!(warning.code, codes::VCS_PROGRAM_MISSING);
    assert!(
        warning
            .message
            .template()
            .hint
            .is_some_and(|hint| hint.contains("install git"))
    );
    assert!(game.join("Cargo.toml").is_file() && game.join("src/engine_modules.rs").is_file());
    // A file of the project already there is never replaced.
    let other = fixture.game_path("kept");
    std::fs::create_dir_all(other.join("src"))?;
    std::fs::write(other.join("src/main.rs"), "fn main() {}\n")?;
    assert_eq!(
        fixture
            .new_project("kept", Some(&["scene"]), Some(false))
            .create(&settings, &git, &mut DiskWriter::default())
            .map_err(|error| error.code)
            .err(),
        Some(codes::PROJECT_FILE_EXISTS)
    );
    assert_eq!(
        std::fs::read_to_string(other.join("src/main.rs"))?,
        "fn main() {}\n"
    );
    Ok(())
}

/// A writer that writes the first `left` files and refuses the others.
struct WritesThenFails {
    inner: DiskWriter,
    left: usize,
}

impl t3dd_project::ProjectWriter for WritesThenFails {
    fn replace_file(&mut self, path: &std::path::Path, bytes: &[u8]) -> Result<(), EngineError> {
        self.takes_one()?;
        self.inner.replace_file(path, bytes)
    }

    fn create_file(&mut self, path: &std::path::Path, bytes: &[u8]) -> Result<bool, EngineError> {
        self.takes_one()?;
        self.inner.create_file(path, bytes)
    }
}

impl WritesThenFails {
    /// Counts a file among those it may write: refused past them.
    fn takes_one(&mut self) -> Result<(), EngineError> {
        if self.left == 0 {
            return Err(EngineError::new(
                codes::IO_FAILED,
                t3dd_base::ErrorMessage::built(
                    &REFUSED_WRITE,
                    String::from("the disk is full"),
                    Vec::new(),
                ),
            ));
        }
        self.left -= 1;
        Ok(())
    }
}

static REFUSED_WRITE: t3dd_base::MessageTemplate =
    t3dd_base::MessageTemplate::checked("the disk is full", &[], None, None);

#[test]
fn a_failed_change_gives_back_the_manifest_and_the_lock_file() -> Outcome {
    let fixture = Fixture::new("lock")?;
    let (game, _) = fixture.create_game("locked", Some(&["scene"]))?;
    let manifest = game.join("Cargo.toml");
    let lock = game.join("Cargo.lock");
    let (manifest_before, lock_before) = (std::fs::read(&manifest)?, std::fs::read(&lock)?);
    // Cargo resolves the new manifest, and writes its lock file, before the list is
    // refused: one build mark allowed, three outputs.
    let project = refusing_a_second_build_mark(&fixture, &game)?;
    assert_eq!(std::fs::read(&manifest)?, manifest_before);
    assert_eq!(std::fs::read(&lock)?, lock_before);
    // When even the giving back fails, the error of the list is the one told, the other
    // joined.
    let mut failing = WritesThenFails {
        inner: DiskWriter::default(),
        left: 1,
    };
    let refused = project
        .add_module("sky", None, false, &mut failing)
        .err()
        .ok_or("one build mark allowed")?;
    assert_eq!(refused.code, codes::TOO_MANY_BUILD_VARIANTS);
    // Both failures are kept: the manifest and the lock file, which Cargo wrote again.
    for detail_name in ["manifest_not_given_back", "lock_not_given_back"] {
        let joined = match &refused.message {
            t3dd_base::ErrorMessage::Built(built) => built
                .details
                .iter()
                .any(|(name, detail)| *name == detail_name && detail.to_string().contains("full")),
            t3dd_base::ErrorMessage::Encoded { .. } => false,
        };
        assert!(joined, "{detail_name}: {refused:?}");
    }
    Ok(())
}

#[test]
fn a_failed_preparation_for_git_leaves_the_project_made() -> Outcome {
    let fixture = Fixture::new("bad-ignore")?;
    let game = fixture.game_path("odd");
    std::fs::create_dir_all(&game)?;
    // A file of the preparation that is not text: git is not the reason, the project is
    // still made, and the answer says which files are written.
    std::fs::write(game.join(".gitignore"), b"\xff\xfe target/\n")?;
    let settings = t3dd_project::VcsSettings::default();
    let git = t3dd_project::GitProgram::new(&settings);
    let created = fixture
        .new_project("odd", Some(&["scene"]), Some(true))
        .create(&settings, &git, &mut DiskWriter::default())?;
    assert!(created.vcs.is_none());
    let warning = created.warnings.first().ok_or("the failure said")?;
    assert_eq!(warning.code, codes::VCS_UNAVAILABLE);
    assert_eq!(
        warning.message.template().hint_command,
        Some("project.vcs.generate")
    );
    for file in ["Cargo.toml", "src/main.rs", "src/engine_modules.rs"] {
        assert!(created.files.contains(&game.join(file)), "{file}");
    }
    Ok(())
}

#[test]
fn the_copy_of_a_new_game_sees_its_directory() -> Outcome {
    let fixture = Fixture::new("config")?;
    let game = fixture.game_path("configured");
    std::fs::create_dir_all(game.join(".cargo"))?;
    // A configuration of Cargo in the game's directory is read by the copy: broken, it
    // stops the creation, which writes nothing.
    std::fs::write(game.join(".cargo/config.toml"), "this is not = = toml\n")?;
    let settings = t3dd_project::VcsSettings::default();
    let git = t3dd_project::GitProgram::new(&settings);
    let refused = fixture
        .new_project("configured", Some(&["scene"]), Some(false))
        .create(&settings, &git, &mut DiskWriter::default())
        .err()
        .ok_or("the configuration of the game's directory is read")?;
    assert_eq!(refused.code, codes::PROGRAM_FAILED);
    assert!(!game.join("Cargo.toml").exists());
    Ok(())
}

#[cfg(unix)]
#[test]
fn a_parent_that_cannot_be_written_puts_the_copy_apart() -> Outcome {
    use std::os::unix::fs::PermissionsExt;

    let fixture = Fixture::new("read-only")?;
    let parent = fixture.directory.path().join("shelf");
    let game = parent.join("boxed");
    std::fs::create_dir_all(&game)?;
    std::fs::set_permissions(&parent, std::fs::Permissions::from_mode(0o555))?;
    let settings = t3dd_project::VcsSettings::default();
    let git = t3dd_project::GitProgram::new(&settings);
    let mut request = fixture.new_project("boxed", Some(&["scene"]), Some(false));
    request.path = game.clone();
    let created = request.create(&settings, &git, &mut DiskWriter::default());
    std::fs::set_permissions(&parent, std::fs::Permissions::from_mode(0o755))?;
    let created = created?;
    assert!(game.join("src/engine_modules.rs").is_file());
    fixture.project(&game)?.check()?;
    assert!(!created.list.list.modules.is_empty());
    Ok(())
}

#[cfg(unix)]
#[test]
fn the_facts_of_the_target_are_read_once() -> Outcome {
    let fixture = Fixture::new("facts-once")?;
    let (game, _) = fixture.create_game("watched", Some(&["scene"]))?;
    let rustc = crate::support::CountedProgram::new(
        fixture.directory.path(),
        "rustc-counted",
        std::path::Path::new("rustc"),
    )?;
    let tools = t3dd_project::RustTools {
        rustc: rustc.program.clone(),
        ..fixture.tools.clone()
    };
    let mut project = fixture.project(&game)?;
    project.tools = &tools;
    // The module window opened, its module described, its advice asked.
    project.list_modules(ListFilter::All, None)?;
    project.list_modules(ListFilter::Default, None)?;
    project.describe_module("scene", None)?;
    project.suggest(None)?;
    assert_eq!(rustc.runs_with("--print cfg")?, 1);
    Ok(())
}

/// Writes a workspace manifest at `directory` that lists `members` and leaves the engine of
/// the tests out.
fn workspace_listing(directory: &std::path::Path, members: &[&str]) -> std::io::Result<()> {
    let listed: Vec<String> = members
        .iter()
        .map(|member| format!("\"{member}\""))
        .collect();
    std::fs::write(
        directory.join("Cargo.toml"),
        format!(
            "[workspace]\nresolver = \"3\"\nmembers = [{}]\nexclude = [\"engine\"]\n",
            listed.join(", ")
        ),
    )
}

#[test]
fn a_game_its_workspace_does_not_list_is_made_with_a_warning() -> Outcome {
    let fixture = Fixture::new("unlisted")?;
    workspace_listing(fixture.directory.path(), &[])?;
    let (game, created) = fixture.create_game("stray", Some(&["scene"]))?;
    assert!(game.join("src/engine_modules.rs").is_file());
    let warning = created
        .warnings
        .iter()
        .find(|warning| warning.code == codes::LIST_NOT_REGENERATED)
        .ok_or("the list not made again on the game said")?;
    let workspace = fixture.directory.path().join("Cargo.toml");
    assert!(
        warning
            .to_string()
            .contains(&workspace.display().to_string()),
        "{warning}"
    );
    let mut hint = String::new();
    warning.message.write_hint(&t3dd_base::NoNames, &mut hint)?;
    assert!(hint.contains("`members`"), "{hint}");
    Ok(())
}

#[test]
fn a_failed_change_of_a_member_gives_back_the_lock_of_its_workspace() -> Outcome {
    let fixture = Fixture::new("member-lock")?;
    workspace_listing(fixture.directory.path(), &["member"])?;
    let (game, created) = fixture.create_game("member", Some(&["scene"]))?;
    assert!(created.warnings.is_empty(), "{:?}", created.warnings);
    let lock = fixture.directory.path().join("Cargo.lock");
    let before = std::fs::read(&lock)?;
    assert!(
        !game.join("Cargo.lock").exists(),
        "the lock is the workspace's"
    );
    refusing_a_second_build_mark(&fixture, &game)?;
    assert_eq!(std::fs::read(&lock)?, before);
    Ok(())
}

#[test]
fn a_dependency_the_workspace_renames_is_given_its_texts_by_generate() -> Outcome {
    let fixture = Fixture::new("member-renamed")?;
    workspace_listing(fixture.directory.path(), &["member"])?;
    let (game, _) = fixture.create_game("member", Some(&["scene"]))?;
    // Edited by hand: the facade taken from the workspace, which renames it, without the
    // line that turns its texts on.
    let workspace = fixture.directory.path().join("Cargo.toml");
    let mut listed = std::fs::read_to_string(&workspace)?;
    listed.push_str(
        "\n[workspace.dependencies]\neng = { package = \"t3dd_engine\", path = \"engine/crates/t3dd_engine\" }\n",
    );
    std::fs::write(&workspace, listed)?;
    let (manifest, text, facade) = facade_line(&game)?;
    let edited = text
        .replace(&facade, "eng = { workspace = true }")
        .replace("\"t3dd_engine/descriptions\",", "");
    std::fs::write(&manifest, edited)?;
    // The check, from Cargo's description of the game, names what is missing; the
    // generation writes it; both then agree.
    let project = fixture.project(&game)?;
    let refused = project
        .check()
        .err()
        .ok_or("the line of the texts is missing")?;
    assert!(
        refused.to_string().contains("lacks eng/descriptions"),
        "{refused}"
    );
    let generated = project.generate(&mut DiskWriter::default())?;
    assert!(generated.manifest_written);
    assert!(std::fs::read_to_string(&manifest)?.contains("\"eng/descriptions\","));
    project.check()?;
    let again = project.generate(&mut DiskWriter::default())?;
    assert!(!again.manifest_written && !again.written);
    Ok(())
}

#[test]
fn a_lock_file_that_cannot_be_written_is_a_warning() -> Outcome {
    let fixture = Fixture::new("lock-refused")?;
    let settings = t3dd_project::VcsSettings::default();
    let git = t3dd_project::GitProgram::new(&settings);
    // The manifest, the main file and the list are written; the lock file is refused.
    let mut writer = WritesThenFails {
        inner: DiskWriter::default(),
        left: 3,
    };
    let created = fixture
        .new_project("unlocked", Some(&["scene"]), Some(false))
        .create(&settings, &git, &mut writer)?;
    let game = fixture.game_path("unlocked");
    assert!(!created.files.contains(&game.join("Cargo.lock")));
    assert_eq!(
        created.warnings.first().map(|warning| warning.code),
        Some(codes::IO_FAILED)
    );
    Ok(())
}

#[test]
fn a_creation_of_the_same_game_running_is_refused() -> Outcome {
    let fixture = Fixture::new("running")?;
    let settings = t3dd_project::VcsSettings::default();
    let git = t3dd_project::GitProgram::new(&settings);
    // Another creation holds the place of the copy beside the game.
    let lock = fixture.directory.path().join(".busy.t3dd-creating.lock");
    let held = std::fs::File::create(&lock)?;
    held.try_lock()?;
    // On Unix, a child process started at any moment, by this creation or by any other
    // thread of the process, holds a copy of its open file, and of its lock, until the child
    // starts its own program: a while that a loaded machine stretches. One lives on here.
    // Windows gives no open file to the programs it starts.
    #[cfg(unix)]
    let child_copy = held.try_clone()?;
    let refused = fixture
        .new_project("busy", Some(&["scene"]), Some(false))
        .create(&settings, &git, &mut DiskWriter::default())
        .err()
        .ok_or("another creation is running")?;
    assert_eq!(refused.code, codes::CREATION_RUNNING);
    // The other creation ends as a creation ends on Unix: its lock file removed, then let go.
    // The copy still locks the file removed, never the place. On Windows the order does not
    // matter here: `held` shares its removal.
    std::fs::remove_file(&lock)?;
    drop(held);
    // A copy left by a creation that stopped short is removed; its lock file, which the
    // system let go when it stopped, is taken again.
    let left = fixture.directory.path().join(".busy.t3dd-creating");
    std::fs::create_dir_all(left.join("old"))?;
    std::fs::File::create(&lock)?;
    fixture
        .new_project("busy", Some(&["scene"]), Some(false))
        .create(&settings, &git, &mut DiskWriter::default())?;
    #[cfg(unix)]
    drop(child_copy);
    assert!(!left.exists());
    assert!(!lock.exists());
    Ok(())
}

/// Writes on the disk, and notes at each file whether a creation holds the lock file `lock`.
struct LooksAtTheLock {
    inner: DiskWriter,
    lock: std::path::PathBuf,
    held: Vec<bool>,
}

impl t3dd_project::ProjectWriter for LooksAtTheLock {
    fn replace_file(&mut self, path: &Path, bytes: &[u8]) -> Result<(), EngineError> {
        self.look();
        self.inner.replace_file(path, bytes)
    }

    fn create_file(&mut self, path: &Path, bytes: &[u8]) -> Result<bool, EngineError> {
        self.look();
        self.inner.create_file(path, bytes)
    }
}

impl LooksAtTheLock {
    /// Notes whether a creation holds the lock file.
    fn look(&mut self) {
        let held = std::fs::File::options()
            .write(true)
            .open(&self.lock)
            .is_ok_and(|lock| matches!(lock.try_lock(), Err(std::fs::TryLockError::WouldBlock)));
        self.held.push(held);
    }
}

/// A creation holds the place of its game until the files of the game are written: another one that
/// takes the place after it finds them.
#[test]
fn a_creation_holds_its_place_until_its_files_are_written() -> Outcome {
    let fixture = Fixture::new("held")?;
    let settings = t3dd_project::VcsSettings::default();
    let git = t3dd_project::GitProgram::new(&settings);
    let mut writer = LooksAtTheLock {
        inner: DiskWriter::default(),
        lock: fixture.directory.path().join(".kept.t3dd-creating.lock"),
        held: Vec::new(),
    };
    fixture
        .new_project("kept", Some(&["scene"]), Some(false))
        .create(&settings, &git, &mut writer)?;
    // The manifest, the main file and the list; then the lock file of the dependencies.
    assert_eq!(
        writer.held.get(..3),
        Some(&[true; 3][..]),
        "{:?}",
        writer.held
    );
    assert!(!writer.lock.exists());
    Ok(())
}

/// A game that appears while the list of a new one is generated — made by a creation that went apart
/// since the folder of the game was missing, or by hand — is never written over, whether the copy
/// is beside the game or apart (fault planted: no look at the game once the list is generated).
#[cfg(unix)]
#[test]
fn a_game_that_appears_during_a_creation_is_never_written_over() -> Outcome {
    use std::os::unix::fs::PermissionsExt;

    const OTHER: &str = "# The game of another.\n";
    let fixture = Fixture::new("appears")?;
    let settings = t3dd_project::VcsSettings::default();
    let git = t3dd_project::GitProgram::new(&settings);
    for (label, path) in [("beside", "seen"), ("apart", "missing/seen")] {
        let game = fixture.directory.path().join(path);
        let manifest = game.join("Cargo.toml");
        // Cargo, which writes the other game before it runs.
        let program = fixture.directory.path().join(format!("cargo-{label}"));
        std::fs::write(
            &program,
            format!(
                "#!/bin/sh\nmkdir -p '{}'\nprintf '{}' > '{}'\nexec '{}' \"$@\"\n",
                game.display(),
                OTHER.escape_default(),
                manifest.display(),
                fixture.tools.cargo.display()
            ),
        )?;
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755))?;
        let tools = t3dd_project::RustTools {
            cargo: program,
            ..fixture.tools.clone()
        };
        let mut request = fixture.new_project("seen", Some(&["scene"]), Some(false));
        request.path = game.clone();
        request.tools = &tools;
        let refused = request
            .create(&settings, &git, &mut DiskWriter::default())
            .err()
            .ok_or_else(|| format!("{label}: the game of another is written over"))?;
        assert_eq!(refused.code, codes::ALREADY_EXISTS, "{label}: {refused}");
        assert_eq!(std::fs::read_to_string(&manifest)?, OTHER, "{label}");
        assert!(!game.join("src").exists(), "{label}");
    }
    Ok(())
}

/// A file of the game that appears after the last look at it, just before the creation writes it, is
/// kept: the creation is refused and takes back what it wrote, and nothing else (fault planted: the
/// files replaced, as `replace_file` does). A lock file that appears so is a warning.
#[test]
fn a_file_that_appears_before_it_is_written_is_kept() -> Outcome {
    let fixture = Fixture::new("appears-last")?;
    let settings = t3dd_project::VcsSettings::default();
    let git = t3dd_project::GitProgram::new(&settings);
    for (name, file, code) in [
        ("first", "Cargo.toml", codes::ALREADY_EXISTS),
        ("second", "src/main.rs", codes::PROJECT_FILE_EXISTS),
        ("third", "src/engine_modules.rs", codes::PROJECT_FILE_EXISTS),
    ] {
        let game = fixture.game_path(name);
        let at = game.join(file);
        let refused = fixture
            .new_project(name, Some(&["scene"]), Some(false))
            .create(&settings, &git, &mut AnotherWritesFirst { at: at.clone() })
            .err()
            .ok_or_else(|| format!("{file} is written over"))?;
        assert_eq!(refused.code, code, "{file}: {refused}");
        assert_eq!(std::fs::read_to_string(&at)?, AnotherWritesFirst::OTHER);
        for written in ["Cargo.toml", "src/main.rs", "src/engine_modules.rs"] {
            assert_eq!(
                game.join(written).exists(),
                written == file,
                "{file}: {written}"
            );
        }
    }
    let at = fixture.game_path("fourth").join("Cargo.lock");
    let created = fixture
        .new_project("fourth", Some(&["scene"]), Some(false))
        .create(&settings, &git, &mut AnotherWritesFirst { at: at.clone() })?;
    assert_eq!(
        created.warnings.first().map(|warning| warning.code),
        Some(codes::PROJECT_FILE_EXISTS)
    );
    assert_eq!(std::fs::read_to_string(&at)?, AnotherWritesFirst::OTHER);
    Ok(())
}

/// A creation that fails while its files are written leaves none of them, nor the folders it made;
/// what was in the folder of the game stays, and the creation can be asked again.
#[test]
fn a_creation_that_fails_while_writing_takes_back_what_it_wrote() -> Outcome {
    let fixture = Fixture::new("taken-back")?;
    let settings = t3dd_project::VcsSettings::default();
    let git = t3dd_project::GitProgram::new(&settings);
    let kept = fixture.game_path("kept").join("src/notes.txt");
    std::fs::create_dir_all(kept.parent().ok_or("a folder")?)?;
    std::fs::write(&kept, "mine")?;
    for left in 0..3 {
        for name in ["none", "kept"] {
            let mut writer = WritesThenFails {
                inner: DiskWriter::default(),
                left,
            };
            let refused = fixture
                .new_project(name, Some(&["scene"]), Some(false))
                .create(&settings, &git, &mut writer)
                .err()
                .ok_or("the disk is full")?;
            assert_eq!(refused.code, codes::IO_FAILED, "{name}, {left}");
            assert!(
                refused.to_string().ends_with("the disk is full"),
                "{refused}"
            );
        }
        assert!(!fixture.game_path("none").exists(), "{left}");
        assert_eq!(std::fs::read_to_string(&kept)?, "mine", "{left}");
        for file in ["Cargo.toml", "src/main.rs", "src/engine_modules.rs"] {
            assert!(!fixture.game_path("kept").join(file).exists(), "{file}");
        }
    }
    fixture.create_game("kept", Some(&["scene"]))?;
    Ok(())
}

/// A writer that changes the manifest, once written, then refuses the next file.
struct ChangesTheManifest(std::path::PathBuf);

impl t3dd_project::ProjectWriter for ChangesTheManifest {
    fn replace_file(&mut self, path: &Path, bytes: &[u8]) -> Result<(), EngineError> {
        DiskWriter::default().replace_file(path, bytes)
    }

    fn create_file(&mut self, path: &Path, bytes: &[u8]) -> Result<bool, EngineError> {
        if path != self.0 {
            assert!(std::fs::write(&self.0, "# Edited.\n").is_ok());
            return Ok(false);
        }
        DiskWriter::default().create_file(path, bytes)
    }
}

/// A file the creation wrote that another program changed since is not taken back: the error names
/// it.
#[test]
fn a_file_changed_since_is_not_taken_back() -> Outcome {
    let fixture = Fixture::new("changed-since")?;
    let settings = t3dd_project::VcsSettings::default();
    let git = t3dd_project::GitProgram::new(&settings);
    let manifest = fixture.game_path("edited").join("Cargo.toml");
    let refused = fixture
        .new_project("edited", Some(&["scene"]), Some(false))
        .create(&settings, &git, &mut ChangesTheManifest(manifest.clone()))
        .err()
        .ok_or("the main file is refused")?;
    assert_eq!(refused.code, codes::IO_FAILED);
    let said = refused.to_string();
    assert!(said.contains(&manifest.display().to_string()), "{said}");
    // Why it stopped is said with it: the main file was there.
    assert!(said.contains("main.rs is already there"), "{said}");
    assert_eq!(std::fs::read_to_string(&manifest)?, "# Edited.\n");
    Ok(())
}

/// Anything that has the name of a file of the game refuses the creation before it writes: each
/// file the creation writes, a broken link, a name that cannot be read (fault planted: `exists`,
/// and the lock file not looked at).
#[test]
fn a_name_held_by_anything_refuses_the_creation() -> Outcome {
    let fixture = Fixture::new("names-held")?;
    let settings = t3dd_project::VcsSettings::default();
    let git = t3dd_project::GitProgram::new(&settings);
    let refused = |name: &str| -> Outcome<EngineError> {
        let mut writer = DiskWriter::default();
        let refused = fixture
            .new_project(name, Some(&["scene"]), Some(false))
            .create(&settings, &git, &mut writer)
            .err()
            .ok_or_else(|| format!("{name} is created"))?;
        assert!(writer.written.is_empty(), "{name}: {:?}", writer.written);
        Ok(refused)
    };
    for (name, file, code) in [
        ("manifest", "Cargo.toml", codes::ALREADY_EXISTS),
        ("main", "src/main.rs", codes::PROJECT_FILE_EXISTS),
        ("list", "src/engine_modules.rs", codes::PROJECT_FILE_EXISTS),
        ("lock", "Cargo.lock", codes::PROJECT_FILE_EXISTS),
    ] {
        let at = fixture.game_path(name).join(file);
        std::fs::create_dir_all(at.parent().ok_or("a folder")?)?;
        std::fs::write(&at, "mine")?;
        assert_eq!(refused(name)?.code, code, "{file}");
        assert_eq!(std::fs::read_to_string(&at)?, "mine", "{file}");
        #[cfg(unix)]
        {
            let broken = format!("{name}-broken");
            let at = fixture.game_path(&broken).join(file);
            std::fs::create_dir_all(at.parent().ok_or("a folder")?)?;
            std::os::unix::fs::symlink("nowhere", &at)?;
            assert_eq!(refused(&broken)?.code, code, "{file}, a broken link");
            assert_eq!(std::fs::read_link(&at)?, Path::new("nowhere"), "{file}");
        }
    }
    // The folder of the game is a file: its names cannot be read.
    #[cfg(unix)]
    {
        let at = fixture.game_path("unread");
        std::fs::write(&at, "mine")?;
        let error = refused("unread")?;
        assert_eq!(error.code, codes::IO_FAILED);
        assert!(error.to_string().contains("Cargo.toml"), "{error}");
        assert_eq!(std::fs::read_to_string(&at)?, "mine");
    }
    Ok(())
}

#[test]
fn a_copy_made_apart_reads_every_level_of_configuration() -> Outcome {
    let fixture = Fixture::new("levels")?;
    // A workspace that does not list the game sends its copy apart; a broken configuration
    // two levels above the game is still read, Cargo running from the game's place.
    let shelf = fixture.directory.path().join("shelf");
    std::fs::create_dir_all(shelf.join(".cargo"))?;
    std::fs::write(shelf.join(".cargo/config.toml"), "this is not = = toml\n")?;
    workspace_listing(fixture.directory.path(), &[])?;
    let settings = t3dd_project::VcsSettings::default();
    let git = t3dd_project::GitProgram::new(&settings);
    let mut request = fixture.new_project("far", Some(&["scene"]), Some(false));
    request.path = shelf.join("box").join("far");
    let refused = request
        .create(&settings, &git, &mut DiskWriter::default())
        .err()
        .ok_or("the configuration above the game is read")?;
    assert_eq!(refused.code, codes::PROGRAM_FAILED);
    assert!(!request.path.join("Cargo.toml").exists());
    Ok(())
}

#[test]
fn a_module_taken_narrower_than_what_brings_it_is_named_so() -> Outcome {
    let fixture = Fixture::new("narrower")?;
    let (game, _) = fixture.create_game("narrow", Some(&["sky"]))?;
    // The renderer, which the sky brings in every output, is taken for the tests only.
    let manifest = game.join("Cargo.toml");
    let text = std::fs::read_to_string(&manifest)?;
    let renderer = text
        .lines()
        .find(|line| line.starts_with("t3dd_renderer = {"))
        .ok_or("the dependency on the renderer")?;
    let optional = renderer.replace(" }", ", optional = true }");
    let text = text
        .replace(renderer, &optional)
        .replace("t3dd-test = []", "t3dd-test = [\"dep:t3dd_renderer\"]");
    std::fs::write(&manifest, text)?;
    let refused = fixture
        .project(&game)?
        .generated_list()
        .err()
        .ok_or("the renderer is named only in the tests")?;
    assert_eq!(refused.code, codes::MODULE_INDIRECT);
    assert!(refused.to_string().contains("narrower"), "{refused}");
    assert_eq!(
        refused.message.template().hint_command,
        Some("project.module.set")
    );
    Ok(())
}

/// The texts of the detail `name` of `error`.
fn detail_of(error: &EngineError, name: &str) -> String {
    match &error.message {
        t3dd_base::ErrorMessage::Built(built) => built
            .details
            .iter()
            .find(|(key, _)| *key == name)
            .map(|(_, detail)| detail.to_string())
            .unwrap_or_default(),
        t3dd_base::ErrorMessage::Encoded { .. } => String::new(),
    }
}

#[test]
fn check_says_every_gap_at_once() -> Outcome {
    let fixture = Fixture::new("all-gaps")?;
    let (game, _) = fixture.create_game("gaps", Some(&["renderer", "link"]))?;
    // A catalogue where the renderer, kept everywhere, requires the link, kept for the
    // tests, and where the scene owns the domain of the sky.
    let edited: Vec<String> = fixture
        .catalog
        .to_text()
        .split("[[module]]")
        .map(|part| {
            if part.contains("name = \"renderer\"") {
                part.replace("requires = []", "requires = [\"link\"]")
            } else if part.contains("name = \"scene\"") {
                part.replace("extra-domains = []", "extra-domains = [\"sky\"]")
            } else {
                part.to_owned()
            }
        })
        .collect();
    let catalog = t3dd_project::ModuleCatalog::parse(&edited.join("[[module]]"))?;
    // And a list that is stale.
    std::fs::remove_file(game.join("src/engine_modules.rs"))?;
    let project = t3dd_project::Project::new(
        game,
        fixture.engine.clone(),
        &catalog,
        &fixture.tools,
        &fixture.target,
        &fixture.settings,
    )?;
    let refused = project.check().err().ok_or("three gaps")?;
    assert_eq!(refused.code, codes::LIST_STALE, "the list first");
    assert!(
        detail_of(&refused, "pairs").contains("renderer requires link"),
        "{refused:?}"
    );
    assert!(
        detail_of(&refused, "domains").contains("sky"),
        "{refused:?}"
    );
    let said = refused.to_string();
    assert!(
        said.contains("is missing")
            && said.contains("renderer requires link")
            && said.contains("owned by several modules"),
        "{said}"
    );
    Ok(())
}
