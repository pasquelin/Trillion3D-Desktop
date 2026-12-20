//! The module a game declares in its own manifest (`001-socle-du-moteur-et-reglages/amendements/047-ce-que-la-facade-doit-aux-commandes-du-monde-le-module.md`,
//! point 4): listed in start order after the modules it requires, pointed to at the path its
//! manifest gives, counted by the build mark and proved on a binary built; refused when it
//! takes the name of a module of the engine or requires one that no build links; and seen by
//! the commands that list the modules, leave them and mark them.

use std::path::{Path, PathBuf};
use t3dd_base::test_support::Outcome;

use t3dd_base::ShippedOutput;
use t3dd_project::{ListFilter, OnlyIn, Project, Suggestion, codes};

use crate::outputs::build;
use crate::support::{DiskWriter, Fixture, FixtureCrate, MODULE_LIBRARY, TypeLines};

/// The file of the game that holds the definition of its module.
const DEFINITION_FILE: &str = "src/world_demo.rs";

/// The definition of the game's module, at the path `world_demo::MODULE`.
const DEFINITION_TEXT: &str = "//! The module of the game.\n\n/// Its definition.\npub struct Demo;\n\nimpl t3dd_module::ModuleDefinition for Demo {}\n\n/// What the generated list points to.\npub static MODULE: Demo = Demo;\n";

/// Makes the new game `name` declare its own module, named `module`, which requires
/// `requires`, at the path `world_demo::MODULE`; gives the game's directory.
fn game_with_module(
    fixture: &Fixture,
    name: &str,
    module: &str,
    requires: &str,
) -> Outcome<PathBuf> {
    game_declaring(
        fixture,
        name,
        None,
        &format!("name = \"{module}\"\nrequires = [{requires}]\n"),
    )
}

/// Makes the new game `name`, taking `modules` (those a new game takes when none), declare
/// its own module by the lines `table`, its hosts, its state at the launch and its path
/// `world_demo::MODULE` added; gives the game's directory. Its list is not generated again.
fn game_declaring(
    fixture: &Fixture,
    name: &str,
    modules: Option<&[&str]>,
    table: &str,
) -> Outcome<PathBuf> {
    let (game, _) = fixture.create_game(name, modules)?;
    let manifest = game.join("Cargo.toml");
    let mut written = std::fs::read_to_string(&manifest)?;
    written.push_str(&format!(
        "\n[package.metadata.t3dd.module]\n{table}hosts = [\"game\"]\ninitial-state = {{ development = \"on\", shipped = \"on\" }}\ndefinition = \"world_demo::MODULE\"\n"
    ));
    std::fs::write(&manifest, written)?;
    std::fs::write(game.join(DEFINITION_FILE), DEFINITION_TEXT)?;
    let main = game.join("src/main.rs");
    let code = std::fs::read_to_string(&main)?;
    std::fs::write(
        &main,
        code.replacen(
            "mod engine_modules;\n",
            "mod engine_modules;\nmod world_demo;\n",
            1,
        ),
    )?;
    Ok(game)
}

/// The project of the game at `game`, its list generated again.
fn generated<'f>(
    fixture: &'f Fixture,
    game: &Path,
) -> Outcome<(Project<'f>, t3dd_project::GeneratedList)> {
    let project = fixture.project(game)?;
    let report = project.generate(&mut DiskWriter::default())?;
    Ok((project, report.list))
}

/// Checks that leaving `module` from `project`, with `cascade`, as a dry run or not, is refused
/// as required by the game's module, the refusal saying `expected`.
#[track_caller]
fn refused_as_required(project: &Project<'_>, module: &str, dry_run: bool, expected: &str) {
    let refused = project
        .remove_module(module, true, dry_run, &mut DiskWriter::default())
        .err();
    assert_eq!(
        refused.as_ref().map(|error| error.code),
        Some(codes::MODULE_REQUIRED)
    );
    let said = refused.map(|error| error.to_string()).unwrap_or_default();
    assert!(said.contains(expected), "{said}");
}

#[test]
fn a_game_module_is_listed_after_what_it_requires() -> Outcome {
    let fixture = Fixture::new("game-module-order")?;
    // `demo` comes first by its name; it requires `scene`, the last of the others.
    let game = game_with_module(&fixture, "rally", "demo", "\"scene\"")?;
    let (project, list) = generated(&fixture, &game)?;
    let order: Vec<&str> = list
        .modules
        .iter()
        .map(|module| module.name.as_str())
        .collect();
    assert_eq!(order, ["link", "net", "renderer", "scene", "demo"]);
    let text = &list.text;
    let present = text
        .split("pub static PRESENT")
        .nth(1)
        .and_then(|rest| rest.split("];").next())
        .ok_or("no PRESENT in the list")?;
    let scene = present.find("&MODULE_SCENE").ok_or("no scene listed")?;
    let demo = present.find("&MODULE_DEMO").ok_or("no demo listed")?;
    assert!(scene < demo, "{present}");
    // At the path its manifest gives, in the game's crate; in the directory too.
    assert!(
        text.contains("module: &crate::world_demo::MODULE,"),
        "{text}"
    );
    assert!(
        text.contains("t3dd_base::KnownModule { name: t3dd_base::ModuleName(\"demo\"), extra_domains: &[], hosts: t3dd_base::HostSet::of(&[t3dd_base::HostKind::Game]) },"),
        "{text}"
    );
    // The list written is the one the game needs: the check sees the module as any module.
    project.check()?;
    Ok(())
}

#[test]
fn the_build_mark_counts_the_game_module() -> Outcome {
    let fixture = Fixture::new("game-module-mark")?;
    let game = game_with_module(&fixture, "rally", "demo", "")?;
    let (project, list) = generated(&fixture, &game)?;
    assert_eq!(list.marks.len(), 3, "one variant per output");
    for mark in &list.marks {
        assert!(
            mark.modules.iter().any(|module| module == "demo"),
            "{:?}",
            mark.modules
        );
        assert!(mark.to_text().contains("demo"), "{}", mark.to_text());
    }
    // Built, the game links its module at the path given, and its binary says so.
    let binary = build(&fixture, &game, ShippedOutput::Production)?;
    let proved = project.check_presence(&binary)?;
    assert_eq!(proved.present, ["demo", "net", "renderer", "scene"]);
    assert!(!proved.absent.iter().any(|module| module == "demo"));
    // Its module renamed in the manifest, the binary no longer matches: the manifest is
    // named, not the graph.
    let manifest = game.join("Cargo.toml");
    let written = std::fs::read_to_string(&manifest)?;
    std::fs::write(
        &manifest,
        written.replace("name = \"demo\"", "name = \"rally_demo\""),
    )?;
    let refused = project.check_presence(&binary).err();
    assert_eq!(
        refused.as_ref().map(|error| error.code),
        Some(codes::PRESENCE_MISMATCH)
    );
    let said = refused.map(|error| error.to_string()).unwrap_or_default();
    assert!(
        said.contains("the mark names demo, which neither the manifest")
            && said.contains("a module of the game taken out of its manifest"),
        "{said}"
    );
    // The module its manifest declares now is said apart from the graph, the manifest named.
    assert!(
        said.contains("of the game declares its module rally_demo, which the mark does not name")
            && !said.contains("the graph links rally_demo"),
        "{said}"
    );
    Ok(())
}

#[test]
fn a_game_module_requiring_a_module_a_build_lacks_is_refused() -> Outcome {
    let fixture = Fixture::new("game-module-unlinked")?;
    // A new game does not take the sky, and takes the link in the outputs of tests only.
    for (requires, missing, build) in [
        ("\"sky\"", "sky", "development"),
        ("\"link\"", "link", "production"),
    ] {
        let game = game_with_module(&fixture, &format!("rally_{missing}"), "demo", requires)?;
        let project = fixture.project(&game)?;
        let refused = project.generate(&mut DiskWriter::default()).err();
        assert_eq!(
            refused.as_ref().map(|error| error.code),
            Some(codes::MODULE_NOT_TAKEN)
        );
        let said = refused.map(|error| error.to_string()).unwrap_or_default();
        assert!(
            said.contains(&format!(
                "the module demo of the game, in every output, requires {missing}, which the build {build} of the game does not link"
            )),
            "{said}"
        );
        // The check says it with the same code.
        assert_eq!(
            project.check().err().map(|error| error.code),
            Some(codes::MODULE_NOT_TAKEN)
        );
    }
    Ok(())
}

#[test]
fn a_dry_run_is_refused_as_the_change_itself() -> Outcome {
    let fixture = Fixture::new("game-module-dry")?;
    // The game's module requires the link, which only the outputs of tests take: leaving
    // another module, dry run or not, would write a list that leaves production without it.
    let game = game_with_module(&fixture, "rally", "demo", "\"link\"")?;
    let project = fixture.project(&game)?;
    let mut said = Vec::new();
    for dry_run in [true, false] {
        let refused = project
            .remove_module("net", false, dry_run, &mut DiskWriter::default())
            .err();
        assert_eq!(
            refused.as_ref().map(|error| error.code),
            Some(codes::MODULE_NOT_TAKEN)
        );
        said.push(refused.map(|error| error.to_string()).unwrap_or_default());
    }
    assert_eq!(said[0], said[1]);
    assert!(
        said[0].contains("which the build production of the game does not link"),
        "{}",
        said[0]
    );
    // Giving the link the mark `all`, the remedy the refusal names, takes nothing away.
    let widened = project.set_module_mark("link", OnlyIn::All, true, &mut DiskWriter::default())?;
    assert!(widened.builds_judged);
    Ok(())
}

/// A module of the engine that links another through a crate of the foundation, without
/// requiring it: `present` reaches `window` through `t3dd_platform`.
const REACHED_THROUGH_A_CRATE: [FixtureCrate; 3] = [
    FixtureCrate {
        name: "t3dd_window",
        manifest: "[package.metadata.t3dd]\nchantier = \"P2\"\nkind = \"module\"\n\n[package.metadata.t3dd.module]\ninitial-state = { development = \"on\", shipped = \"on\" }\nname = \"window\"\nhosts = [\"game\", \"editor\"]\n\n[dependencies]\nt3dd_module = { path = \"../t3dd_module\" }\n",
        library: MODULE_LIBRARY,
    },
    FixtureCrate {
        name: "t3dd_platform",
        manifest: "[package.metadata.t3dd]\nkind = \"socle\"\n\n[dependencies]\nt3dd_window = { path = \"../t3dd_window\" }\n",
        library: "//! A crate of the foundation that links the window.\n",
    },
    FixtureCrate {
        name: "t3dd_present",
        manifest: "[package.metadata.t3dd]\nchantier = \"P2\"\nkind = \"module\"\n\n[package.metadata.t3dd.module]\ninitial-state = { development = \"on\", shipped = \"on\" }\nname = \"present\"\nhosts = [\"game\", \"editor\"]\n\n[dependencies]\nt3dd_module = { path = \"../t3dd_module\" }\nt3dd_platform = { path = \"../t3dd_platform\" }\n",
        library: MODULE_LIBRARY,
    },
];

#[test]
fn a_dry_run_judges_what_each_build_links() -> Outcome {
    let fixture = Fixture::with_crates("game-module-reached", &REACHED_THROUGH_A_CRATE)?;
    let game = game_declaring(
        &fixture,
        "rally",
        Some(&["present", "scene", "window"]),
        "name = \"demo\"\nrequires = [\"window\"]\n",
    )?;
    // The game takes `window` in the outputs of tests only: production still links it,
    // through `present`, which no `requires` says.
    let manifest = game.join("Cargo.toml");
    let written = std::fs::read_to_string(&manifest)?;
    let line = written
        .lines()
        .find(|line| line.starts_with("t3dd_window = {"))
        .ok_or("no dependency on the window")?;
    let optional = line.replacen(" }", ", optional = true }", 1);
    std::fs::write(
        &manifest,
        written.replacen(line, &optional, 1).replacen(
            "t3dd-test = [",
            "t3dd-test = [\"dep:t3dd_window\", ",
            1,
        ),
    )?;
    let project = fixture.project(&game)?;
    // Leaving the scene leaves every build with `window`: judged on what Cargo links.
    let removed = project.remove_module("scene", false, true, &mut DiskWriter::default())?;
    assert!(removed.builds_judged);
    let left: Vec<&str> = removed
        .removed
        .iter()
        .map(|change| change.module.as_str())
        .collect();
    assert_eq!(left, ["scene"]);
    // Leaving `present` leaves production without it: refused, the build named.
    let refused = project
        .remove_module("present", false, true, &mut DiskWriter::default())
        .err()
        .map(|error| error.to_string())
        .unwrap_or_default();
    assert!(
        refused.contains("requires window, which the build production of the game does not link"),
        "{refused}"
    );
    // Marking `present` for the outputs of tests does too.
    let narrowed = project
        .set_module_mark("present", OnlyIn::Test, true, &mut DiskWriter::default())
        .err()
        .map(|error| error.to_string())
        .unwrap_or_default();
    assert!(
        narrowed.contains("requires window, which the build production of the game does not link"),
        "{narrowed}"
    );
    // Widening the mark of `window`, the remedy, takes nothing away: accepted.
    let widened =
        project.set_module_mark("window", OnlyIn::All, true, &mut DiskWriter::default())?;
    assert!(widened.builds_judged);
    Ok(())
}

#[test]
fn a_dry_run_says_when_an_option_keeps_it_from_judging() -> Outcome {
    let fixture = Fixture::new("game-module-option")?;
    let game = game_with_module(&fixture, "rally", "demo", "\"renderer\"")?;
    let project = fixture.project(&game)?;
    // Without an option that names the scene, the builds are judged.
    let judged =
        project.set_module_mark("scene", OnlyIn::Test, true, &mut DiskWriter::default())?;
    assert!(judged.builds_judged);
    // An option of the game turns the scene on too: no output tells its builds apart.
    let manifest = game.join("Cargo.toml");
    let written = std::fs::read_to_string(&manifest)?;
    std::fs::write(
        &manifest,
        written.replacen(
            "[features]\n",
            "[features]\nfast = [\"t3dd_scene/fast\"]\n",
            1,
        ),
    )?;
    let marked =
        project.set_module_mark("scene", OnlyIn::Test, true, &mut DiskWriter::default())?;
    assert!(!marked.builds_judged);
    // A module that requires nothing has nothing to judge: the answer stands.
    let written = std::fs::read_to_string(&manifest)?;
    std::fs::write(
        &manifest,
        written.replacen("requires = [\"renderer\"]", "requires = []", 1),
    )?;
    let nothing =
        project.set_module_mark("scene", OnlyIn::Test, true, &mut DiskWriter::default())?;
    assert!(nothing.builds_judged);
    Ok(())
}

#[test]
fn the_remedy_names_what_the_game_module_lists() -> Outcome {
    let fixture = Fixture::new("game-module-chain")?;
    // The sky requires the renderer: leaving the renderer leaves the sky, which `demo` lists.
    let game = game_declaring(
        &fixture,
        "rally",
        Some(&["scene", "sky"]),
        "name = \"demo\"\nrequires = [\"sky\"]\n",
    )?;
    let (project, _) = generated(&fixture, &game)?;
    refused_as_required(
        &project,
        "renderer",
        true,
        "the module demo of the game requires renderer: its `requires` lists sky",
    );
    // Without `cascade`, the modules of the engine that require it are said first.
    let refused = project
        .remove_module("renderer", false, true, &mut DiskWriter::default())
        .err()
        .map(|error| error.to_string())
        .unwrap_or_default();
    assert!(
        refused.contains("the taken modules sky require renderer"),
        "{refused}"
    );
    Ok(())
}

#[test]
fn no_command_takes_leaves_or_marks_the_game_module() -> Outcome {
    let fixture = Fixture::new("game-module-own")?;
    let game = game_with_module(&fixture, "rally", "demo", "")?;
    let (project, _) = generated(&fixture, &game)?;
    let mut writer = DiskWriter::default();
    let refusals = [
        project.add_module("demo", None, true, &mut writer).err(),
        project
            .remove_module("demo", false, true, &mut writer)
            .err(),
        project
            .set_module_mark("demo", OnlyIn::Test, true, &mut writer)
            .err(),
    ];
    for refused in refusals {
        assert_eq!(
            refused.as_ref().map(|error| error.code),
            Some(codes::GAME_MODULE_FIXED)
        );
        let said = refused.map(|error| error.to_string()).unwrap_or_default();
        assert!(
            said.contains("the module demo is the game's own, which is in every output"),
            "{said}"
        );
    }
    Ok(())
}

#[test]
fn a_wrong_table_never_hides_the_modules_of_the_engine() -> Outcome {
    let fixture = Fixture::new("game-module-wrong")?;
    let game = game_declaring(
        &fixture,
        "rally",
        None,
        "name = \"demo\"\nreloadble = true\n",
    )?;
    let project = fixture.project(&game)?;
    let list = project.list_modules(ListFilter::All, None)?;
    assert_eq!(list.rows.len(), fixture.catalog.modules().len());
    assert_eq!(
        list.game_refused.map(|error| error.code),
        Some(codes::MANIFEST_INVALID)
    );
    let scene = project.describe_module("scene", None)?;
    assert_eq!(scene.row.name, "scene");
    assert_eq!(
        scene.game_refused.map(|error| error.code),
        Some(codes::MANIFEST_INVALID)
    );
    // The module of the game itself cannot be described: the refusal of its table says why.
    assert_eq!(
        project
            .describe_module("demo", None)
            .err()
            .map(|error| error.code),
        Some(codes::MANIFEST_INVALID)
    );
    // Another name is unknown, whatever the table says.
    assert_eq!(
        project
            .describe_module("weather", None)
            .err()
            .map(|error| error.code),
        Some(codes::MODULE_UNKNOWN)
    );
    // The advice is drawn from the engine's modules, the refusal beside it.
    let advice = project.file_suggestions(None)?;
    assert_eq!(
        advice.game_refused.map(|error| error.code),
        Some(codes::MANIFEST_INVALID)
    );
    Ok(())
}

#[test]
fn the_advice_reads_the_types_of_the_game_module() -> Outcome {
    let fixture = Fixture::new("game-module-advice")?;
    // The scene module provides `Prop`, which the game takes no longer: its own module does.
    let game = game_declaring(
        &fixture,
        "rally",
        Some(&["renderer"]),
        "name = \"demo\"\nprovides = [\"Prop\"]\n",
    )?;
    let levels = game.join("levels");
    std::fs::create_dir_all(&levels)?;
    std::fs::write(levels.join("start.scene.toml"), "type = Prop\n")?;
    let project = fixture.project(&game)?;
    let advice = project.file_suggestions(Some(&TypeLines))?;
    // The scene module is still advised as a module a new game takes, never as missing.
    assert!(
        !advice
            .suggestions
            .iter()
            .any(|suggestion| matches!(suggestion, Suggestion::Missing { .. })),
        "{:?}",
        advice.suggestions
    );
    Ok(())
}

#[test]
fn the_commands_of_the_modules_see_the_game_module() -> Outcome {
    let fixture = Fixture::new("game-module-commands")?;
    let game = game_with_module(&fixture, "rally", "demo", "\"scene\"")?;
    let (project, _) = generated(&fixture, &game)?;
    // The list shows it, taken in every output.
    let rows = project.list_modules(ListFilter::Taken, None)?.rows;
    let demo = rows
        .iter()
        .find(|row| row.name == "demo")
        .ok_or("the list does not show the module of the game")?;
    assert_eq!(demo.only_in, Some(OnlyIn::All));
    let scene = rows
        .iter()
        .find(|row| row.name == "scene")
        .ok_or("no scene")?;
    assert_eq!(scene.required_by, ["demo"]);
    // What it requires is not left, even with `cascade`, dry run or not.
    for dry_run in [true, false] {
        refused_as_required(
            &project,
            "scene",
            dry_run,
            "the module demo of the game requires scene: its `requires` lists scene",
        );
    }
    // Nor given a mark narrower than every output.
    assert_eq!(
        project
            .set_module_mark("scene", OnlyIn::Test, true, &mut DiskWriter::default())
            .err()
            .map(|error| error.code),
        Some(codes::ONLY_IN_WIDENS)
    );
    project.check()?;
    Ok(())
}

#[test]
fn a_game_module_named_as_an_engine_module_is_refused() -> Outcome {
    let fixture = Fixture::new("game-module-taken")?;
    let game = game_with_module(&fixture, "rally", "scene", "")?;
    let list_file = game.join(t3dd_project::ENGINE_MODULES_FILE);
    let before = std::fs::read(&list_file)?;
    let project = fixture.project(&game)?;
    let refused = project.generate(&mut DiskWriter::default()).err();
    assert_eq!(
        refused.as_ref().map(|error| error.code),
        Some(codes::MODULE_NAME_TAKEN)
    );
    let said = refused.map(|error| error.to_string()).unwrap_or_default();
    assert!(
        said.contains("the module scene of the game takes the name of a module of the engine"),
        "{said}"
    );
    assert_eq!(std::fs::read(&list_file)?, before, "nothing written");
    // The check says it with the same code.
    assert_eq!(
        project.check().err().map(|error| error.code),
        Some(codes::MODULE_NAME_TAKEN)
    );
    Ok(())
}
