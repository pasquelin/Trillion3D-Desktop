//! A game with and without a module, in its three outputs (development, "test",
//! "production"), each built by Cargo and proved on its binary; the build mark and the
//! options of the multiplayer; the allocator per target; the load fingerprints.

use std::path::{Path, PathBuf};
use std::process::Command;

use t3dd_alloc::AllocatorChoice;
use t3dd_base::HostKind;
use t3dd_project::{
    BuildMarkText, CreateReport, DEVELOPMENT_FEATURE, GitProgram, NewProject, OnlyIn, Output,
    TEST_FEATURE, VcsSettings, allocator_line, codes,
};

use crate::support::{DiskWriter, Fixture, Outcome};

/// Creates the game `name` with `modules` (the modules a new game takes when none), not
/// prepared for git.
fn create_game(
    fixture: &Fixture,
    name: &str,
    modules: Option<&[&str]>,
) -> Result<(PathBuf, CreateReport), Box<dyn std::error::Error>> {
    let path = fixture.game_path(name);
    let settings = VcsSettings::default();
    let report = NewProject {
        path: path.clone(),
        host: HostKind::Game,
        platform: fixture.platform.clone(),
        modules: modules.map(|names| names.iter().map(|name| (*name).to_owned()).collect()),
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
    Ok((path, report))
}

/// Builds the game at `game` in `output`, offline, and gives its binary.
fn build(
    fixture: &Fixture,
    game: &Path,
    output: Output,
) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let target_directory = fixture.directory.path().join("target");
    let mut command = Command::new(&fixture.tools.cargo);
    command
        .args(["build", "--offline", "--quiet", "--manifest-path"])
        .arg(game.join("Cargo.toml"))
        .arg("--target-dir")
        .arg(&target_directory)
        .current_dir(game);
    match output {
        Output::Development => {
            command.args(["--features", DEVELOPMENT_FEATURE]);
        }
        Output::Test => {
            command.args(["--features", TEST_FEATURE]);
        }
        Output::Production => {}
    }
    let built = command.output()?;
    if !built.status.success() {
        return Err(format!(
            "the build failed: {}",
            String::from_utf8_lossy(&built.stderr)
        )
        .into());
    }
    let name = game
        .file_name()
        .ok_or("a game without a name")?
        .to_string_lossy()
        .into_owned();
    Ok(target_directory
        .join("debug")
        .join(format!("{name}{}", std::env::consts::EXE_SUFFIX)))
}

/// The modules of the mark of `output`.
fn modules_of(marks: &[BuildMarkText], output: Output) -> Vec<String> {
    marks
        .iter()
        .find(|mark| mark.output == Some(output))
        .map(|mark| mark.modules.clone())
        .unwrap_or_default()
}

#[test]
fn game_with_and_without_a_module_in_three_outputs() -> Outcome {
    let fixture = Fixture::new("outputs")?;
    let (game, created) = create_game(&fixture, "rally", None)?;
    assert_eq!(
        created.modules,
        [
            (String::from("link"), OnlyIn::Test),
            (String::from("net"), OnlyIn::All),
            (String::from("renderer"), OnlyIn::All),
            (String::from("scene"), OnlyIn::All),
        ]
    );
    let marks = &created.list.list.marks;
    assert_eq!(marks.len(), 3, "one variant per output");
    assert_eq!(
        modules_of(marks, Output::Development),
        ["link", "net", "renderer", "scene"]
    );
    assert_eq!(
        modules_of(marks, Output::Test),
        ["link", "net", "renderer", "scene"]
    );
    assert_eq!(
        modules_of(marks, Output::Production),
        ["net", "renderer", "scene"]
    );
    let text = &created.list.list.text;
    assert!(
        text.contains("#[cfg(feature = \"t3dd-test\")]\n    &MODULE_LINK,"),
        "{text}"
    );

    let project = fixture.project(&game);
    project.check()?;

    // Without the sky: absent from each output, proved on each binary.
    for output in Output::ALL {
        let binary = build(&fixture, &game, output)?;
        let proved = project.check_presence(&binary)?;
        assert_eq!(proved.mark.output, Some(output));
        assert_eq!(proved.present, modules_of(marks, output));
        assert!(proved.absent.contains(&String::from("sky")));
        assert_eq!(proved.mark.command_texts, output != Output::Production);
        assert_eq!(
            proved.present.contains(&String::from("link")),
            output != Output::Production
        );
    }

    // With the sky, in every output, and the inspector, which requires it, in development.
    let mut writer = DiskWriter::default();
    project.add_module("sky", None, false, &mut writer)?;
    let added = project.add_module("inspector", None, false, &mut writer)?;
    assert_eq!(added.added.len(), 1);
    let marks = added.list.ok_or("the list generated again")?.list.marks;
    assert_eq!(
        modules_of(&marks, Output::Development),
        ["inspector", "link", "net", "renderer", "scene", "sky"]
    );
    assert_eq!(
        modules_of(&marks, Output::Test),
        ["link", "net", "renderer", "scene", "sky"]
    );
    assert_eq!(
        modules_of(&marks, Output::Production),
        ["net", "renderer", "scene", "sky"]
    );
    for output in [Output::Development, Output::Production] {
        let binary = build(&fixture, &game, output)?;
        let proved = project.check_presence(&binary)?;
        assert!(proved.present.contains(&String::from("sky")));
        assert_eq!(
            proved.present.contains(&String::from("inspector")),
            output == Output::Development
        );
    }

    // A binary whose mark no longer matches its graph is refused.
    let binary = build(&fixture, &game, Output::Production)?;
    let mut bytes = std::fs::read(&binary)?;
    let at = bytes
        .windows(b"graph=".len())
        .position(|window| window == b"graph=")
        .ok_or("a graph in the mark")?
        + b"graph=".len();
    bytes[at] = if bytes[at] == b'0' { b'1' } else { b'0' };
    let tampered = fixture.directory.path().join("tampered");
    std::fs::write(&tampered, bytes)?;
    assert_eq!(
        project
            .check_presence(&tampered)
            .map_err(|error| error.code)
            .err(),
        Some(codes::PRESENCE_MISMATCH)
    );
    Ok(())
}

/// A binary made of other bytes around `mark`, as a build leaves it.
fn binary_with(
    fixture: &Fixture,
    name: &str,
    mark: &BuildMarkText,
) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let mut bytes = b"\x7fELF\0\0\0code".to_vec();
    bytes.extend_from_slice(mark.to_text().as_bytes());
    bytes.extend_from_slice(b"\0engine.info\0");
    let path = fixture.directory.path().join(name);
    std::fs::write(&path, bytes)?;
    Ok(path)
}

#[test]
fn build_mark_reports_multiplayer_options() -> Outcome {
    let fixture = Fixture::new("multiplayer")?;
    let (solo, solo_report) = create_game(&fixture, "solo", Some(&["scene"]))?;
    let (network, network_report) = create_game(&fixture, "network", Some(&["scene", "net"]))?;
    for (marks, on) in [
        (&solo_report.list.list.marks, false),
        (&network_report.list.list.marks, true),
    ] {
        for mark in marks {
            assert_eq!(
                mark.options,
                [
                    (String::from("rollback"), on),
                    (String::from("paired-tracks"), on),
                    (String::from("replication"), on),
                ]
            );
            let text = mark.to_text();
            let state = if on { "on" } else { "off" };
            assert!(text.contains(&format!(
                ";rollback={state};paired-tracks={state};replication={state};"
            )));
        }
    }
    // The mark is proved against the graph of its own game, and refused on the other's.
    let production = |marks: &[BuildMarkText]| {
        marks
            .iter()
            .find(|mark| mark.output == Some(Output::Production))
            .cloned()
            .ok_or("a production variant")
    };
    let solo_binary = binary_with(
        &fixture,
        "solo-binary",
        &production(&solo_report.list.list.marks)?,
    )?;
    let proved = fixture.project(&solo).check_presence(&solo_binary)?;
    assert!(proved.mark.options.iter().all(|(_, on)| !on));
    assert_eq!(proved.present, ["scene"]);
    assert_eq!(
        fixture
            .project(&network)
            .check_presence(&solo_binary)
            .map_err(|error| error.code)
            .err(),
        Some(codes::PRESENCE_MISMATCH)
    );
    let network_binary = binary_with(
        &fixture,
        "network-binary",
        &production(&network_report.list.list.marks)?,
    )?;
    let proved = fixture.project(&network).check_presence(&network_binary)?;
    assert!(proved.mark.options.iter().all(|(_, on)| *on));
    Ok(())
}

#[test]
fn allocator_line_follows_target() -> Outcome {
    let fixture = Fixture::new("allocator")?;
    let directory = fixture.directory.path();
    let targets = [
        ("aarch64-apple-ios", "system"),
        ("aarch64-linux-android", "system"),
        ("aarch64-apple-darwin", "mimalloc"),
        ("x86_64-pc-windows-msvc", "mimalloc"),
        ("x86_64-unknown-linux-gnu", "mimalloc"),
    ];
    for (target, automatic) in targets {
        let facts = fixture.tools.target_facts(target, directory)?;
        assert_eq!(
            allocator_line(AllocatorChoice::Auto, &facts),
            format!("t3dd_alloc::install_engine_allocator!({automatic});"),
            "{target}"
        );
        for forced in [
            AllocatorChoice::Mimalloc,
            AllocatorChoice::System,
            AllocatorChoice::MimallocV2,
        ] {
            assert_eq!(
                allocator_line(forced, &facts),
                format!(
                    "t3dd_alloc::install_engine_allocator!({});",
                    forced.as_str()
                ),
                "{target}"
            );
        }
    }
    // The generated list writes the line of its target, and its mark says it.
    let (game, _) = create_game(&fixture, "phone", Some(&["scene"]))?;
    let mut project = fixture.project(&game);
    for (target, automatic) in targets {
        project.target = target.to_owned();
        let list = project.generated_list()?;
        assert!(
            list.text.contains(&format!(
                "t3dd_alloc::install_engine_allocator!({automatic});"
            )),
            "{target}"
        );
        assert!(
            list.marks
                .iter()
                .all(|mark| mark.allocator == automatic && mark.target == target)
        );
    }
    project.allocator = AllocatorChoice::Mimalloc;
    project.target = String::from("aarch64-apple-ios");
    let forced = project.generated_list()?;
    assert!(
        forced
            .text
            .contains("t3dd_alloc::install_engine_allocator!(mimalloc);")
    );
    assert!(forced.marks.iter().all(|mark| mark.allocator == "mimalloc"));
    Ok(())
}

#[test]
fn generated_list_carries_load_fingerprints() -> Outcome {
    let fixture = Fixture::new("fingerprints")?;
    let (game, created) = create_game(&fixture, "puzzle", Some(&["scene", "sky"]))?;
    let list = &created.list.list;
    let names: Vec<&str> = list
        .modules
        .iter()
        .map(|module| module.name.as_str())
        .collect();
    assert_eq!(
        names,
        ["renderer", "scene", "sky"],
        "start order: rank, then name"
    );
    let first = list.modules.first().ok_or("a module")?.fingerprint;
    for module in &list.modules {
        assert_eq!(
            module.fingerprint.toolchain, first.toolchain,
            "one compiler"
        );
        let bytes: Vec<String> = module
            .fingerprint
            .api_catalog
            .iter()
            .map(|byte| format!("0x{byte:02x}"))
            .collect();
        assert!(
            list.text
                .contains(&format!("api_catalog: [{}]", bytes.join(", ")))
        );
    }
    assert_ne!(
        list.modules[0].fingerprint.api_catalog,
        list.modules[1].fingerprint.api_catalog
    );
    // The same game gives the same list: nothing is written again.
    let project = fixture.project(&game);
    let again = project.generate(&mut DiskWriter::default())?;
    assert!(!again.written);
    assert_eq!(again.list, *list);
    Ok(())
}
