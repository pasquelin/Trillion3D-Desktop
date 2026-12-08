//! A game with and without a module, in its three outputs (development, "test",
//! "production"), each built by Cargo and proved on its binary; the build mark and the
//! options of the multiplayer; the allocator per target; the load fingerprints; the bound
//! on the build marks; a renamed module; a project reached by a relative path.

use std::path::{Component, Path, PathBuf};
use std::process::Command;

use t3dd_alloc::AllocatorChoice;
use t3dd_base::ShippedOutput;
use t3dd_project::{
    BUILD_MARK_FORMAT, BuildMarkSettings, BuildMarkText, DEVELOPMENT_FEATURE, OnlyIn,
    ProjectSettings, TEST_FEATURE, allocator_for_target, allocator_line, codes,
};

use crate::support::{DiskWriter, Fixture, Outcome, TestDirectory};

/// Builds the game at `game` in `output`, with the game's `features` too, offline, and
/// gives its binary.
fn build_with(
    fixture: &Fixture,
    game: &Path,
    output: ShippedOutput,
    features: &[&str],
) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let target_directory = fixture.directory.path().join("target");
    let mut command = Command::new(&fixture.tools.cargo);
    command
        .args(["build", "--offline", "--quiet", "--manifest-path"])
        .arg(game.join("Cargo.toml"))
        .arg("--target-dir")
        .arg(&target_directory)
        .current_dir(game);
    let mut asked: Vec<&str> = features.to_vec();
    match output {
        ShippedOutput::Development => asked.push(DEVELOPMENT_FEATURE),
        ShippedOutput::Test => asked.push(TEST_FEATURE),
        ShippedOutput::Production => {}
    }
    if !asked.is_empty() {
        command.arg("--features").arg(asked.join(","));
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

/// Builds the game at `game` in `output`.
fn build(
    fixture: &Fixture,
    game: &Path,
    output: ShippedOutput,
) -> Result<PathBuf, Box<dyn std::error::Error>> {
    build_with(fixture, game, output, &[])
}

/// The modules of the mark of `output`.
fn modules_of(marks: &[BuildMarkText], output: ShippedOutput) -> Vec<String> {
    marks
        .iter()
        .find(|mark| mark.output == Some(output))
        .map(|mark| mark.modules.clone())
        .unwrap_or_default()
}

/// Where `needle` first is in `haystack`, from `from`.
fn find_bytes(haystack: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    memchr::memmem::find(haystack.get(from..)?, needle).map(|at| from + at)
}

#[test]
fn game_with_and_without_a_module_in_three_outputs() -> Outcome {
    let fixture = Fixture::new("outputs")?;
    let (game, created) = fixture.create_game("rally", None)?;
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
        modules_of(marks, ShippedOutput::Development),
        ["link", "net", "renderer", "scene"]
    );
    assert_eq!(
        modules_of(marks, ShippedOutput::Test),
        ["link", "net", "renderer", "scene"]
    );
    assert_eq!(
        modules_of(marks, ShippedOutput::Production),
        ["net", "renderer", "scene"]
    );
    let text = &created.list.list.text;
    assert!(
        text.contains("#[cfg(feature = \"t3dd-test\")]\n    &MODULE_LINK,"),
        "{text}"
    );
    // The game is a workspace of its own: the lock file Cargo wrote for the copy is its.
    assert!(created.files.contains(&game.join("Cargo.lock")));
    assert!(game.join("Cargo.lock").is_file());

    let project = fixture.project(&game)?;
    project.check()?;

    // Without the sky: absent from each output, proved on each binary.
    for output in ShippedOutput::ALL {
        let binary = build(&fixture, &game, output)?;
        let proved = project.check_presence(&binary)?;
        assert_eq!(proved.mark.output, Some(output));
        assert_eq!(proved.present, modules_of(marks, output));
        assert!(proved.absent.contains(&String::from("sky")));
        assert_eq!(
            proved.mark.command_texts,
            output != ShippedOutput::Production
        );
        assert_eq!(
            proved.present.contains(&String::from("link")),
            output != ShippedOutput::Production
        );
    }

    // With the sky, in every output, and the inspector, which requires it, in development.
    let mut writer = DiskWriter::default();
    project.add_module("sky", None, false, &mut writer)?;
    let added = project.add_module("inspector", None, false, &mut writer)?;
    assert_eq!(added.added.len(), 1);
    let marks = added.list.ok_or("the list generated again")?.list.marks;
    assert_eq!(
        modules_of(&marks, ShippedOutput::Development),
        ["inspector", "link", "net", "renderer", "scene", "sky"]
    );
    assert_eq!(
        modules_of(&marks, ShippedOutput::Test),
        ["link", "net", "renderer", "scene", "sky"]
    );
    assert_eq!(
        modules_of(&marks, ShippedOutput::Production),
        ["net", "renderer", "scene", "sky"]
    );
    for output in [ShippedOutput::Development, ShippedOutput::Production] {
        let binary = build(&fixture, &game, output)?;
        let proved = project.check_presence(&binary)?;
        assert!(proved.present.contains(&String::from("sky")));
        assert_eq!(
            proved.present.contains(&String::from("inspector")),
            output == ShippedOutput::Development
        );
    }

    // A binary whose mark no longer matches its graph is refused: the graph of the mark
    // itself is changed, not another text of the binary.
    let binary = build(&fixture, &game, ShippedOutput::Production)?;
    let mut bytes = std::fs::read(&binary)?;
    let mark = find_bytes(&bytes, format!("{BUILD_MARK_FORMAT};output=").as_bytes(), 0)
        .ok_or("the mark in the binary")?;
    let at = find_bytes(&bytes, b"graph=", mark).ok_or("the graph of the mark")? + b"graph=".len();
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

/// The mark of the output "production" among `marks`.
fn production(marks: &[BuildMarkText]) -> Result<BuildMarkText, &'static str> {
    marks
        .iter()
        .find(|mark| mark.output == Some(ShippedOutput::Production))
        .cloned()
        .ok_or("a production variant")
}

#[test]
fn build_mark_reports_multiplayer_options() -> Outcome {
    let fixture = Fixture::new("multiplayer")?;
    let (solo, solo_report) = fixture.create_game("solo", Some(&["scene"]))?;
    let (network, network_report) = fixture.create_game("network", Some(&["scene", "net"]))?;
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
    let solo_binary = binary_with(
        &fixture,
        "solo-binary",
        &production(&solo_report.list.list.marks)?,
    )?;
    let proved = fixture.project(&solo)?.check_presence(&solo_binary)?;
    assert!(proved.mark.options.iter().all(|(_, on)| !on));
    assert_eq!(proved.present, ["scene"]);
    assert_eq!(
        fixture
            .project(&network)?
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
    let proved = fixture.project(&network)?.check_presence(&network_binary)?;
    assert!(proved.mark.options.iter().all(|(_, on)| *on));
    Ok(())
}

#[test]
fn options_turned_on_by_tests_only_stay_off_in_the_mark() -> Outcome {
    let fixture = Fixture::new("dev-options")?;
    let (game, _) = fixture.create_game("lonely", Some(&["scene"]))?;
    // The game links the crate of the options without them; its tests take the network,
    // which turns them on: Cargo's description unites the two, a build does not.
    let manifest = game.join("Cargo.toml");
    let frame = fixture.engine.join("crates/t3dd_frame");
    let net = fixture.engine.join("crates/t3dd_net");
    let mut text = std::fs::read_to_string(&manifest)?;
    text = text.replace(
        "[dependencies]\n",
        &format!(
            "[dependencies]\nt3dd_frame = {{ path = {:?} }}\n",
            frame.display().to_string()
        ),
    );
    text.push_str(&format!(
        "\n[dev-dependencies]\nt3dd_net = {{ path = {:?} }}\n",
        net.display().to_string()
    ));
    std::fs::write(&manifest, text)?;
    let project = fixture.project(&game)?;
    let list = project.generate(&mut DiskWriter::default())?.list;
    for mark in &list.marks {
        assert!(mark.options.iter().all(|(_, on)| !on), "{mark:?}");
        assert_eq!(mark.modules, ["scene"]);
    }
    let binary = binary_with(&fixture, "lonely-binary", &production(&list.marks)?)?;
    project.check_presence(&binary)?;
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
            allocator_line(allocator_for_target(AllocatorChoice::Auto, &facts)?),
            format!("t3dd_alloc::install_engine_allocator!({automatic});"),
            "{target}"
        );
        for forced in [
            AllocatorChoice::Mimalloc,
            AllocatorChoice::System,
            AllocatorChoice::MimallocV2,
        ] {
            assert_eq!(
                allocator_line(allocator_for_target(forced, &facts)?),
                format!(
                    "t3dd_alloc::install_engine_allocator!({});",
                    forced.as_str()
                ),
                "{target}"
            );
        }
    }
    // The generated list writes the line of its target, and its mark says it.
    let (game, _) = fixture.create_game("phone", Some(&["scene"]))?;
    let mut project = fixture.project(&game)?;
    for (target, automatic) in targets {
        project = project.with_target(target)?;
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
    project = project.with_target("aarch64-apple-ios")?;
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
    let (game, created) = fixture.create_game("puzzle", Some(&["scene", "sky"]))?;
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
    let first = list
        .modules
        .first()
        .and_then(|module| module.fingerprints.first())
        .ok_or("a module")?;
    for module in &list.modules {
        assert_eq!(module.fingerprints.len(), 1);
        let fingerprint = &module.fingerprints[0];
        assert_eq!(fingerprint.toolchain, first.toolchain, "one compiler");
        let bytes: Vec<String> = fingerprint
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
        list.modules[0].fingerprints[0].api_catalog,
        list.modules[1].fingerprints[0].api_catalog
    );
    // The same game gives the same list: nothing is written again.
    let project = fixture.project(&game)?;
    let again = project.generate(&mut DiskWriter::default())?;
    assert!(!again.written);
    assert_eq!(again.list, *list);
    Ok(())
}

/// The entry of the module `name` in the generated list `text`: from its name to the end of
/// its static.
fn entry_of<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    let start = text.find(&format!("name: t3dd_base::ModuleName(\"{name}\")"))?;
    let rest = &text[start..];
    rest.find("\n};").map(|end| &rest[..end])
}

/// The generated list says, for each module, the facts without which it is blocked and its
/// state at the launch in each profile, as its manifest gives them.
#[test]
fn generated_list_carries_needs_and_initial_state() -> Outcome {
    let fixture = Fixture::new("needs")?;
    let (_game, created) = fixture.create_game("blocked", Some(&["sky", "link"]))?;
    let text = &created.list.list.text;
    let sky = entry_of(text, "sky").ok_or("the sky is listed")?;
    assert!(sky.contains("needs: &[\"device.gpu\"],"), "{sky}");
    assert!(
        sky.contains(
            "initial_state: t3dd_module::InitialState { development: true, shipped: true },"
        ),
        "{sky}"
    );
    let link = entry_of(text, "link").ok_or("the link is listed")?;
    assert!(link.contains("needs: &[],"), "{link}");
    assert!(
        link.contains(
            "initial_state: t3dd_module::InitialState { development: true, shipped: false },"
        ),
        "{link}"
    );
    // Beside the directory, the modules whose switch needs the scope admin: `link`, whose
    // manifest says so, and not `sky`.
    let (_, admin) = text
        .split_once("pub static ADMIN_SWITCHED: &[t3dd_base::ModuleName] = &[\n")
        .ok_or("the modules whose switch needs admin are listed")?;
    let admin = admin.split_once("];").map_or(admin, |(listed, _)| listed);
    assert!(
        admin.contains("t3dd_base::ModuleName(\"link\"),"),
        "{admin}"
    );
    assert!(!admin.contains("\"sky\""), "{admin}");
    Ok(())
}

#[test]
fn renamed_module_built_with_two_sets_of_options() -> Outcome {
    let fixture = Fixture::new("renamed")?;
    let (game, _) = fixture.create_game("quick", Some(&["scene"]))?;
    // The game calls the scene by another name, and builds it fast under one of its
    // options.
    let manifest = game.join("Cargo.toml");
    let text = std::fs::read_to_string(&manifest)?
        .replace("t3dd_scene = {", "stage = { package = \"t3dd_scene\",")
        .replace("[features]\n", "[features]\nquick = [\"stage/fast\"]\n");
    std::fs::write(&manifest, text)?;
    let project = fixture.project(&game)?;
    let list = project.generate(&mut DiskWriter::default())?.list;
    assert!(
        list.text.contains("module: &stage::MODULE,"),
        "{}",
        list.text
    );
    assert_eq!(
        list.marks.len(),
        6,
        "three outputs, with and without `quick`"
    );
    let scene = list
        .modules
        .iter()
        .find(|module| module.name == "scene")
        .ok_or("the scene")?;
    assert_eq!(scene.fingerprints.len(), 2, "built with and without `fast`");
    assert_ne!(
        scene.fingerprints[0].build_options,
        scene.fingerprints[1].build_options
    );
    assert!(
        list.text
            .contains("#[cfg(feature = \"quick\")]\n    &MODULE_SCENE__"),
        "{}",
        list.text
    );
    // Each entry compiles under its own `cfg`, and each build proves its mark.
    for features in [&[][..], &["quick"][..]] {
        let binary = build_with(&fixture, &game, ShippedOutput::Development, features)?;
        let proved = project.check_presence(&binary)?;
        assert_eq!(
            proved.mark.features.contains(&String::from("quick")),
            !features.is_empty()
        );
    }
    Ok(())
}

#[test]
fn too_many_build_variants_refused_with_their_options() -> Outcome {
    let fixture = Fixture::new("variants")?;
    let (game, _) = fixture.create_game("many", Some(&["scene"]))?;
    let manifest = game.join("Cargo.toml");
    let text = std::fs::read_to_string(&manifest)?.replace(
        "[features]\n",
        "[features]\nquick = [\"t3dd_scene/fast\"]\n",
    );
    std::fs::write(&manifest, text)?;
    let allowing = |max_variants: u32| ProjectSettings {
        build_mark: BuildMarkSettings { max_variants },
        ..ProjectSettings::default()
    };
    let refused = fixture
        .project_with(&game, &allowing(5))?
        .generated_list()
        .err()
        .ok_or("six sets of features, five allowed")?;
    assert_eq!(refused.code, codes::TOO_MANY_BUILD_VARIANTS);
    assert!(refused.to_string().contains("quick"), "{refused}");
    let project = fixture.project_with(&game, &allowing(6))?;
    assert_eq!(project.generated_list()?.marks.len(), 6);
    Ok(())
}

/// The path from the current directory to `to`, made of `..` and the parts of `to`.
fn relative_from_here(to: &Path) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let here = std::env::current_dir()?;
    let mut relative = PathBuf::new();
    for component in here.components() {
        if matches!(component, Component::Normal(_)) {
            relative.push("..");
        }
    }
    for component in to.components() {
        if let Component::Normal(part) = component {
            relative.push(part);
        }
    }
    Ok(relative)
}

#[test]
fn project_reached_by_a_relative_path() -> Outcome {
    // Beside the build of the tests, on the drive of the current directory: a path from one
    // to the other exists on every system.
    let base = Path::new(env!("CARGO_TARGET_TMPDIR"));
    let fixture = Fixture::in_directory(TestDirectory::new_in(base, "relative")?)?;
    // The repository's workspace is above: the test directory is a workspace of its own,
    // which lists the game, so a copy beside the game is refused and made apart.
    std::fs::write(
        fixture.directory.path().join("Cargo.toml"),
        "[workspace]\nresolver = \"3\"\nmembers = [\"near\"]\nexclude = [\"engine\"]\n",
    )?;
    let (game, created) = fixture.create_game("near", Some(&["scene"]))?;
    // Apart, the copy's lock file is not the game's, which is the workspace's.
    assert!(!created.files.contains(&game.join("Cargo.lock")));
    let mut project = fixture.project(&game)?;
    project.root = relative_from_here(&game)?;
    project.engine_root = relative_from_here(&fixture.engine)?;
    assert!(project.root.is_relative());
    assert_eq!(project.generated_list()?.text, created.list.list.text);
    let exported = t3dd_project::export_catalog(
        &project.engine_root,
        &fixture.directory.path().join("again.toml"),
        &fixture.tools,
        &mut DiskWriter::default(),
    )?;
    assert_eq!(exported.catalog, fixture.catalog);
    Ok(())
}

#[test]
fn a_value_the_mark_cannot_write_is_refused_before_any_tree() -> Outcome {
    use std::os::unix::fs::PermissionsExt;

    let fixture = Fixture::new("unwritable")?;
    let (game, _) = fixture.create_game("spaced", Some(&["scene"]))?;
    // A compiler that names its system with a space, which the mark cannot write.
    let rustc = fixture.directory.path().join("rustc-spaced");
    std::fs::write(
        &rustc,
        "#!/bin/sh\nif [ \"$1\" = --print ]; then\n  echo 'target_os=\"my os\"'\n  echo 'target_arch=\"aarch64\"'\n  echo 'target_family=\"unix\"'\n  exit 0\nfi\nexec rustc \"$@\"\n",
    )?;
    std::fs::set_permissions(&rustc, std::fs::Permissions::from_mode(0o755))?;
    let cargo = crate::support::CountedProgram::new(
        fixture.directory.path(),
        "cargo-counted",
        &fixture.tools.cargo,
    )?;
    let tools = t3dd_project::RustTools {
        cargo: cargo.program.clone(),
        rustc,
    };
    let mut project = fixture.project(&game)?;
    project.tools = &tools;
    let refused = project
        .generated_list()
        .err()
        .ok_or("a system the mark cannot write")?;
    assert_eq!(refused.code, codes::MARK_VALUE_UNWRITABLE);
    assert!(refused.to_string().contains("my os"), "{refused}");
    // Given by the compiler, it is corrected in the file of the target, not renamed.
    assert!(
        refused
            .message
            .template()
            .hint
            .is_some_and(|hint| hint.contains("file of target specification"))
    );
    assert_eq!(cargo.runs_with("tree")?, 0, "refused before any tree");
    Ok(())
}

#[test]
fn a_mark_of_another_triple_is_proved_for_it() -> Outcome {
    let fixture = Fixture::new("triple")?;
    let (game, created) = fixture.create_game("roaming", Some(&["scene"]))?;
    let mark = production(&created.list.list.marks)?;
    let binary = binary_with(&fixture, "roaming-binary", &mark)?;
    // The project is built for another triple; the binary's mark names the machine's: the
    // graph is asked again for it.
    let other = if fixture.target == "aarch64-apple-ios" {
        "x86_64-unknown-linux-gnu"
    } else {
        "aarch64-apple-ios"
    };
    let proved = fixture
        .project(&game)?
        .with_target(other)?
        .check_presence(&binary)?;
    assert_eq!(proved.mark.target, fixture.target);
    // A target given by a file that is not the project's cannot be found from its name.
    let console = BuildMarkText {
        target: String::from("console"),
        ..mark
    };
    let console_binary = binary_with(&fixture, "console-binary", &console)?;
    let refused = fixture
        .project(&game)?
        .check_presence(&console_binary)
        .err();
    assert_eq!(
        refused.map(|error| error.code),
        Some(codes::MARK_OTHER_TARGET)
    );
    Ok(())
}

#[test]
fn mimalloc_v2_needs_its_option_turned_on() -> Outcome {
    let fixture = Fixture::new("mimalloc-v2")?;
    let (game, _) = fixture.create_game("second", Some(&["scene"]))?;
    let mut project = fixture.project(&game)?;
    project.allocator = AllocatorChoice::MimallocV2;
    let refused = project
        .generated_list()
        .err()
        .ok_or("the option of mimalloc version 2 is off")?;
    assert_eq!(refused.code, codes::ALLOCATOR_UNAVAILABLE);
    assert!(refused.to_string().contains("mimalloc-v2"), "{refused}");
    // Turned on in the game's dependency on the crate of the allocator, it is written.
    let manifest = game.join("Cargo.toml");
    let text = std::fs::read_to_string(&manifest)?;
    let line = text
        .lines()
        .find(|line| line.starts_with("t3dd_alloc = {"))
        .ok_or("the dependency on the allocator")?;
    let turned_on = line.replace(" }", ", features = [\"mimalloc-v2\"] }");
    std::fs::write(&manifest, text.replace(line, &turned_on))?;
    let list = project.generated_list()?;
    assert!(
        list.text
            .contains("t3dd_alloc::install_engine_allocator!(mimalloc_v2);")
    );
    Ok(())
}

#[test]
fn a_compiler_that_cannot_run_is_not_another_target() -> Outcome {
    let fixture = Fixture::new("no-rustc")?;
    let (game, created) = fixture.create_game("blind", Some(&["scene"]))?;
    let console = BuildMarkText {
        target: String::from("console"),
        ..production(&created.list.list.marks)?
    };
    let binary = binary_with(&fixture, "blind-binary", &console)?;
    let tools = t3dd_project::RustTools {
        rustc: fixture.directory.path().join("no-rustc-here"),
        ..fixture.tools.clone()
    };
    let mut project = fixture.project(&game)?;
    project.tools = &tools;
    let refused = project.check_presence(&binary).err();
    assert_eq!(refused.map(|error| error.code), Some(codes::PROGRAM_FAILED));
    Ok(())
}

/// Whether the mark of `output` among `marks` says the explanations of the commands are in.
fn texts_of(marks: &[BuildMarkText], output: ShippedOutput) -> Result<bool, &'static str> {
    marks
        .iter()
        .find(|mark| mark.output == Some(output))
        .map(|mark| mark.command_texts)
        .ok_or("a variant of each output")
}

#[test]
fn test_output_without_descriptions_reads_absent() -> Outcome {
    let fixture = Fixture::new("texts")?;
    let (game, created) = fixture.create_game("plain", Some(&["scene"]))?;
    // The facade of the engine of the tests offers the option: the test feature turns it on.
    let manifest = game.join("Cargo.toml");
    let text = std::fs::read_to_string(&manifest)?;
    let line = "\"t3dd_engine/descriptions\",";
    assert!(text.contains(line), "{text}");
    let marks = &created.list.list.marks;
    assert!(texts_of(marks, ShippedOutput::Development)?);
    assert!(texts_of(marks, ShippedOutput::Test)?);
    assert!(!texts_of(marks, ShippedOutput::Production)?);
    // Without it, the output "test" is said without its texts: the mark reads the option in
    // the graph, it does not suppose it from the output.
    std::fs::write(&manifest, text.replace(line, ""))?;
    let marks = fixture.project(&game)?.generated_list()?.marks;
    assert!(!texts_of(&marks, ShippedOutput::Test)?);
    assert!(!texts_of(&marks, ShippedOutput::Development)?);
    // Taking a module writes it again.
    let added =
        fixture
            .project(&game)?
            .add_module("sky", None, false, &mut DiskWriter::default())?;
    let marks = added.list.ok_or("the list generated again")?.list.marks;
    assert!(texts_of(&marks, ShippedOutput::Test)?);
    assert!(std::fs::read_to_string(&manifest)?.contains(line));
    Ok(())
}

#[test]
fn a_game_made_before_the_texts_is_told_and_given_them() -> Outcome {
    let fixture = Fixture::new("texts-later")?;
    let (game, _) = fixture.create_game("older", Some(&["scene"]))?;
    // A game made before the facade offered the option: its feature `t3dd-test` lacks the
    // line, and its list was generated so.
    let manifest = game.join("Cargo.toml");
    let line = "\"t3dd_engine/descriptions\",";
    std::fs::write(
        &manifest,
        std::fs::read_to_string(&manifest)?.replace(line, ""),
    )?;
    let project = fixture.project(&game)?;
    let before = project.generated_list()?;
    assert_eq!(before.descriptions_missing(), ["t3dd_engine/descriptions"]);
    std::fs::write(game.join("src/engine_modules.rs"), &before.text)?;
    // The check says what is missing, and that generating mends it.
    let refused = project
        .check()
        .err()
        .ok_or("the line of the texts is missing")?;
    assert_eq!(refused.code, codes::LIST_STALE);
    assert!(
        refused.to_string().contains("t3dd_engine/descriptions"),
        "{refused}"
    );
    // Generating writes it, then the list for it.
    let generated = project.generate(&mut DiskWriter::default())?;
    assert!(generated.manifest_written && generated.written);
    assert!(generated.list.descriptions_missing().is_empty());
    assert!(texts_of(&generated.list.marks, ShippedOutput::Test)?);
    assert!(std::fs::read_to_string(&manifest)?.contains(line));
    project.check()?;
    // Once there, generating again writes nothing.
    let again = project.generate(&mut DiskWriter::default())?;
    assert!(!again.manifest_written && !again.written);
    Ok(())
}

#[test]
fn a_mark_that_says_texts_its_graph_lacks_is_refused() -> Outcome {
    let fixture = Fixture::new("texts-said")?;
    let (game, created) = fixture.create_game("claimed", Some(&["scene"]))?;
    let mark = production(&created.list.list.marks)?;
    let project = fixture.project(&game)?;
    let proved = project.check_presence(&binary_with(&fixture, "honest", &mark)?)?;
    assert!(!proved.mark.command_texts);
    // The same mark, saying the texts are in: the graph of its features says otherwise.
    let claimed = BuildMarkText {
        command_texts: true,
        ..mark
    };
    let refused = project
        .check_presence(&binary_with(&fixture, "claiming", &claimed)?)
        .err()
        .ok_or("a mark that lies about its texts")?;
    assert_eq!(refused.code, codes::PRESENCE_MISMATCH);
    assert!(refused.to_string().contains("explanations"), "{refused}");
    Ok(())
}

#[test]
fn a_failed_repair_gives_back_the_manifest_and_the_lock_file() -> Outcome {
    let fixture = Fixture::new("repair-fails")?;
    let (game, _) = fixture.create_game("stale", Some(&["scene"]))?;
    // A catalogue exported before a crate lost its option: it says the base offers it.
    let stale_text = fixture.catalog.to_text().replacen(
        "name = \"t3dd_base\"\n",
        "name = \"t3dd_base\"\ndescriptions-option = true\n",
        1,
    );
    let stale = t3dd_project::ModuleCatalog::parse(&stale_text)?;
    assert!(stale.offers_descriptions("t3dd_base"));
    let manifest = game.join("Cargo.toml");
    let lock = game.join("Cargo.lock");
    let (manifest_before, lock_before) = (std::fs::read(&manifest)?, std::fs::read(&lock)?);
    let project = t3dd_project::Project::new(
        game.clone(),
        fixture.engine.clone(),
        &stale,
        &fixture.tools,
        &fixture.target,
        &fixture.settings,
    )?;
    // The repair writes `t3dd_base/descriptions`, which Cargo refuses: the command fails,
    // and gives back what it wrote.
    assert!(project.generate(&mut DiskWriter::default()).is_err());
    assert_eq!(std::fs::read(&manifest)?, manifest_before);
    assert_eq!(std::fs::read(&lock)?, lock_before);
    // The next command works.
    fixture.project(&game)?.check()?;
    Ok(())
}

#[test]
fn a_dependency_for_a_platform_and_renamed_is_told_and_given_its_texts() -> Outcome {
    let fixture = Fixture::new("texts-platform")?;
    let (game, _) = fixture.create_game("edited", Some(&["scene"]))?;
    // Edited by hand: the facade, renamed, depended on for a platform only, without the
    // line that turns its texts on.
    let manifest = game.join("Cargo.toml");
    let text = std::fs::read_to_string(&manifest)?;
    let facade = text
        .lines()
        .find(|line| line.starts_with("t3dd_engine = "))
        .ok_or("the dependency on the facade")?
        .to_owned();
    let path = facade
        .strip_prefix("t3dd_engine = { path = ")
        .and_then(|rest| rest.strip_suffix(" }"))
        .ok_or("the path of the facade")?;
    let edited = format!(
        "{}\n[target.'cfg(all())'.dependencies]\nengine = {{ package = \"t3dd_engine\", path = {path} }}\n",
        text.replace(&format!("{facade}\n"), "")
            .replace("\"t3dd_engine/descriptions\",", "")
    );
    std::fs::write(&manifest, edited)?;
    let project = fixture.project(&game)?;
    let refused = project
        .check()
        .err()
        .ok_or("the line of the texts is missing")?;
    assert!(
        refused.to_string().contains("engine/descriptions"),
        "{refused}"
    );
    // The repair writes what the check says, and both then agree.
    let generated = project.generate(&mut DiskWriter::default())?;
    assert!(generated.manifest_written);
    assert!(std::fs::read_to_string(&manifest)?.contains("\"engine/descriptions\","));
    assert!(generated.list.descriptions_missing().is_empty());
    project.check()?;
    // A second generation writes nothing.
    let again = project.generate(&mut DiskWriter::default())?;
    assert!(!again.manifest_written && !again.written);
    Ok(())
}

#[test]
fn an_engine_whose_named_crates_differ_in_edition_is_not_exported() -> Outcome {
    let directory = TestDirectory::new("two-editions")?;
    let engine = directory.path().join("engine");
    crate::support::write_engine(&engine, crate::support::ENGINE_EDITION)?;
    // One crate every game names sets its own edition.
    let base = engine.join("crates/t3dd_base/Cargo.toml");
    let own =
        std::fs::read_to_string(&base)?.replace("edition.workspace = true", "edition = \"2021\"");
    std::fs::write(&base, own)?;
    let refused = t3dd_project::export_catalog(
        &engine,
        &directory.path().join("modules.toml"),
        &crate::support::tools(),
        &mut DiskWriter::default(),
    )
    .err()
    .ok_or("two editions among the crates a game names")?;
    assert_eq!(refused.code, codes::CATALOG_INVALID);
    let said = refused.to_string();
    assert!(
        said.contains("t3dd_base")
            && said.contains("2021")
            && said.contains(crate::support::ENGINE_EDITION),
        "{said}"
    );
    Ok(())
}

#[test]
fn game_edition_read_from_engine_manifest() -> Outcome {
    let fixture = Fixture::of_edition(TestDirectory::new("edition")?, "2021")?;
    let engine_manifest: toml_edit::DocumentMut =
        std::fs::read_to_string(fixture.engine.join("Cargo.toml"))?.parse()?;
    let edition = engine_manifest["workspace"]["package"]["edition"]
        .as_str()
        .ok_or("the engine's manifest says its edition")?;
    assert_eq!(fixture.catalog.edition(), edition);
    let (game, _) = fixture.create_game("older", Some(&["scene"]))?;
    let game_manifest: toml_edit::DocumentMut =
        std::fs::read_to_string(game.join("Cargo.toml"))?.parse()?;
    assert_eq!(game_manifest["package"]["edition"].as_str(), Some(edition));
    Ok(())
}
