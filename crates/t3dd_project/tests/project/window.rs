//! Each action of the module window of the editor (docs/design/core.md §9, « Dans
//! l'éditeur ») played through the command behind it, and the check that asks to generate
//! the list again after a dependency added by hand.

use t3dd_alloc::AllocatorChoice;
use t3dd_base::{EngineError, HostKind};
use t3dd_project::{
    CommandClass, GitProgram, ListFilter, NewProject, OnlyIn, SceneTypeScanner, Suggestion,
    VcsSettings, codes, command,
};

use crate::support::{DiskWriter, Fixture, Outcome};

/// Reads the types of the scenes of the tests: one `type = <name>` per line.
struct TypeLines;

impl SceneTypeScanner for TypeLines {
    fn types_used(&self, bytes: &[u8]) -> Result<Vec<String>, EngineError> {
        Ok(String::from_utf8_lossy(bytes)
            .lines()
            .filter_map(|line| line.strip_prefix("type = "))
            .map(str::to_owned)
            .collect())
    }
}

/// Creates the game `name` with `modules`, not prepared for git.
fn create_game(
    fixture: &Fixture,
    name: &str,
    modules: &[&str],
) -> Result<std::path::PathBuf, EngineError> {
    let path = fixture.game_path(name);
    let settings = VcsSettings::default();
    NewProject {
        path: path.clone(),
        host: HostKind::Game,
        platform: fixture.platform.clone(),
        modules: Some(modules.iter().map(|name| (*name).to_owned()).collect()),
        vcs: Some(false),
        engine_root: fixture.engine.clone(),
        catalog: &fixture.catalog,
        tools: &fixture.tools,
        target: fixture.target.clone(),
        allocator: AllocatorChoice::Auto,
    }
    .create(
        &settings,
        &GitProgram::new(&settings),
        &mut DiskWriter::default(),
    )?;
    Ok(path)
}

/// The action of the window is played by the command `name`, of class `class`.
fn played_by(name: &str, class: CommandClass) {
    assert_eq!(
        command(name).map(|found| found.class),
        Some(class),
        "{name}"
    );
}

/// The names of the modules of `rows`.
fn names(rows: &[t3dd_project::ModuleRow]) -> Vec<&str> {
    rows.iter().map(|row| row.name.as_str()).collect()
}

#[test]
fn module_window_actions_played_by_their_commands() -> Outcome {
    let fixture = Fixture::new("window")?;
    let game = create_game(&fixture, "window", &["scene", "sky"])?;
    let project = fixture.project(&game);
    let mut writer = DiskWriter::default();

    // List the modules of the engine, with what the window shows, and filter them.
    played_by("project.module.list", CommandClass::Observe);
    let all = project.list_modules(ListFilter::All, None)?;
    assert_eq!(all.len(), fixture.catalog.modules.len());
    let taken = project.list_modules(ListFilter::Taken, None)?;
    assert_eq!(names(&taken), ["renderer", "scene", "sky"]);
    let renderer = taken.first().ok_or("the renderer")?;
    assert_eq!(renderer.required_by, ["sky"]);
    assert_eq!(renderer.only_in, Some(OnlyIn::All));
    assert_eq!(renderer.chantier, "P3");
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
    let game = create_game(&fixture, "edited", &["scene"])?;
    let project = fixture.project(&game);
    let report = project.check()?;
    assert!(report.is_clean());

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
    assert!(project.check()?.is_clean());
    Ok(())
}

#[test]
fn network_module_that_serves_nothing_is_suggested() -> Outcome {
    let fixture = Fixture::new("unused-net")?;
    // A new game takes the network by default; its one scene names none of its types.
    let game = create_game(&fixture, "lonely", &["scene", "net"])?;
    let parts = game.join("levels").join("start.scene");
    std::fs::create_dir_all(&parts)?;
    std::fs::write(parts.join("props.toml"), "type = Prop\n")?;
    let built = game.join("target").join("copy.scene");
    std::fs::create_dir_all(&built)?;
    std::fs::write(built.join("old.toml"), "type = Gone\n")?;
    let advice = fixture.project(&game).file_suggestions(Some(&TypeLines))?;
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
        .modules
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
    assert_eq!(inspector.chantier, "P3b");
    let crates: Vec<&str> = catalog
        .engine_crates
        .iter()
        .map(|known| known.name.as_str())
        .collect();
    assert_eq!(crates, t3dd_project::ENGINE_CRATES);
    // The written catalogue reads back the same.
    let written = std::fs::read_to_string(fixture.directory.path().join("modules.toml"))?;
    assert_eq!(&t3dd_project::ModuleCatalog::parse(&written)?, catalog);
    Ok(())
}
