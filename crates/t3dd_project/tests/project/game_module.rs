//! The module a game declares in its own manifest (docs/design/core.md, amendment 49,
//! point 4): listed in start order after the modules it requires, pointed to at the path its
//! manifest gives, counted by the build mark and proved on a binary built, and refused when
//! it takes the name of a module of the engine.

use std::path::{Path, PathBuf};

use t3dd_base::ShippedOutput;
use t3dd_project::{Project, codes};

use crate::outputs::build;
use crate::support::{DiskWriter, Fixture, Outcome};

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
) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let (game, _) = fixture.create_game(name, None)?;
    let manifest = game.join("Cargo.toml");
    let mut written = std::fs::read_to_string(&manifest)?;
    written.push_str(&format!(
        "\n[package.metadata.t3dd.module]\nname = \"{module}\"\nhosts = [\"game\"]\nrequires = [{requires}]\ninitial-state = {{ development = \"on\", shipped = \"on\" }}\ndefinition = \"world_demo::MODULE\"\n"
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
) -> Result<(Project<'f>, t3dd_project::GeneratedList), Box<dyn std::error::Error>> {
    let project = fixture.project(game)?;
    let report = project.generate(&mut DiskWriter::default())?;
    Ok((project, report.list))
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
