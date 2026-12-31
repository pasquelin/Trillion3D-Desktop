//! The preparation of a project for git (docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/010-core-le-temps-du-film-et-de-la-video-l.md §3.15, DEC-145). Each test
//! runs the system's `git` in its own test directory, never in the repository.

use std::path::{Path, PathBuf};
use t3dd_base::test_support::Outcome;

use t3dd_project::{
    ATTRIBUTES_FILE, GitProgram, IGNORE_FILE, LfsState, MERGE_DRIVER_COMMAND, MERGE_DRIVER_NAME,
    VcsSettings, VersionProvider, codes, vcs_generate, vcs_status,
};

use crate::support::{AnotherWritesFirst, DiskWriter, Fixture};

/// The modules of the games of these tests: the scene alone.
const SCENE_ALONE: Option<&[&str]> = Some(&["scene"]);

/// The lines of the file `name` of the project at `root`.
fn lines(root: &Path, name: &str) -> Result<Vec<String>, std::io::Error> {
    Ok(std::fs::read_to_string(root.join(name))?
        .lines()
        .map(str::to_owned)
        .collect())
}

#[test]
fn project_create_prepares_git() -> Outcome {
    let fixture = Fixture::new("git")?;
    let settings = VcsSettings::default();
    let git = GitProgram::new(&settings);
    let (game, created) =
        fixture.create_game_for_git("team", SCENE_ALONE, None, &settings, &git)?;
    let prepared = created.vcs.ok_or("prepared for git by default")?;
    assert_eq!(
        prepared.files,
        [game.join(IGNORE_FILE), game.join(ATTRIBUTES_FILE)]
    );
    assert!(prepared.repository.repository_created);

    let ignored = lines(&game, IGNORE_FILE)?;
    for wanted in [".t3dd/", "target/", "*.t3dd-writing"] {
        assert!(ignored.iter().any(|line| line == wanted), "{wanted}");
    }
    let attributes = lines(&game, ATTRIBUTES_FILE)?;
    for wanted in [
        "* text=auto eol=lf",
        "*.scene.toml merge=t3dd eol=lf",
        "**/*.scene/**/*.toml merge=t3dd eol=lf",
        "settings/**/*.toml merge=t3dd eol=lf",
        "*.png filter=lfs diff=lfs merge=lfs -text lockable",
        "*.blend filter=lfs diff=lfs merge=lfs -text lockable",
    ] {
        assert!(attributes.iter().any(|line| line == wanted), "{wanted}");
    }

    let status = git.status(&game)?;
    assert!(status.repository && game.join(".git").is_dir());
    assert!(status.merge_drivers.contains(&(
        MERGE_DRIVER_NAME.to_owned(),
        MERGE_DRIVER_COMMAND.to_owned()
    )));
    if status.lfs_available {
        assert_eq!(prepared.repository.lfs, LfsState::Installed);
        assert!(status.lfs_in_repository);
        assert!(prepared.repository.warnings.is_empty());
    } else {
        assert_eq!(prepared.repository.lfs, LfsState::Missing);
        assert_eq!(prepared.repository.warnings[0].code, codes::VCS_LFS_MISSING);
    }
    let report = vcs_status(&game, &settings, &git)?;
    assert!(report.merge_driver_registered && report.missing_lines.is_empty());
    assert_eq!(report.would_do.status, status);
    assert!(report.is_ready());
    assert_eq!(
        attributes.first().map(String::as_str),
        Some("# Written by `t3dd project.vcs.generate`: the lines it does not know are kept.")
    );
    assert_eq!(
        attributes.get(1).map(String::as_str),
        Some("* text=auto eol=lf")
    );

    // A scene kept as a directory of parts, anywhere in the project, goes to the driver.
    for part in [
        "levels/start.scene/props.toml",
        "start.scene/props.toml",
        "a/b/c.scene.toml",
    ] {
        let said = git_says(&game, &["check-attr", "merge", "--", part])?;
        assert!(said.trim_end().ends_with("merge: t3dd"), "{part}: {said}");
    }
    Ok(())
}

/// What the system's git prints in `directory`, without the variables that would send it
/// to another repository.
fn git_says(directory: &Path, arguments: &[&str]) -> Outcome<String> {
    let mut command = std::process::Command::new("git");
    command.args(arguments).current_dir(directory);
    for variable in [
        "GIT_DIR",
        "GIT_WORK_TREE",
        "GIT_INDEX_FILE",
        "GIT_COMMON_DIR",
    ] {
        command.env_remove(variable);
    }
    let output = command.output()?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).into_owned().into());
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

#[test]
fn a_project_inside_a_repository_is_prepared_in_it() -> Outcome {
    let fixture = Fixture::new("nested")?;
    let outer = fixture.directory.path();
    git_says(outer, &["init", "--quiet"])?;
    let settings = VcsSettings::default();
    let git = GitProgram::new(&settings);
    let (game, created) =
        fixture.create_game_for_git("inner", SCENE_ALONE, Some(true), &settings, &git)?;
    let prepared = created.vcs.ok_or("prepared for git")?;
    // No repository of its own: its files are tracked by the one that holds it, where the
    // merge driver is registered, so that its attributes are followed.
    assert!(!prepared.repository.repository_created);
    assert!(!game.join(".git").exists());
    let outer_config = std::fs::read_to_string(outer.join(".git").join("config"))?;
    assert!(outer_config.contains("[merge \"t3dd\"]"), "{outer_config}");
    let status = vcs_status(&game, &settings, &git)?;
    assert!(status.would_do.status.repository && status.merge_driver_registered);
    assert!(status.is_ready());
    Ok(())
}

#[test]
fn vcs_generate_is_idempotent() -> Outcome {
    let fixture = Fixture::new("idempotent")?;
    let settings = VcsSettings::default();
    let git = GitProgram::new(&settings);
    let (game, _) =
        fixture.create_game_for_git("again", SCENE_ALONE, Some(true), &settings, &git)?;
    // A line of the project's own is kept.
    let ignore = game.join(IGNORE_FILE);
    let mut ignored = std::fs::read_to_string(&ignore)?;
    ignored.push_str("/notes/\n");
    std::fs::write(&ignore, &ignored)?;
    let attributes = std::fs::read(game.join(ATTRIBUTES_FILE))?;

    for dry_run in [false, true, false] {
        let mut writer = DiskWriter::default();
        let again = vcs_generate(&game, &settings, &git, dry_run, &mut writer)?;
        assert!(again.changed_nothing(), "{again:?}");
        assert!(writer.written.is_empty());
    }
    assert_eq!(std::fs::read_to_string(&ignore)?, ignored);
    assert_eq!(std::fs::read(game.join(ATTRIBUTES_FILE))?, attributes);
    Ok(())
}

/// A file of the preparation that appears after it was read is completed, its own lines kept (fault
/// planted: the file replaced by the one made for none).
#[test]
fn a_file_of_the_preparation_that_appears_is_completed() -> Outcome {
    let fixture = Fixture::new("ignore-appears")?;
    let settings = VcsSettings {
        prepare: false,
        ..VcsSettings::default()
    };
    let git = GitProgram::new(&settings);
    let (game, _) = fixture.create_game_for_git("late", SCENE_ALONE, None, &settings, &git)?;
    let at = game.join(IGNORE_FILE);
    let mut writer = AnotherWritesFirst { at: at.clone() };
    // Its own line is written again before the completed file replaces it: the same bytes.
    vcs_generate(&game, &settings, &git, false, &mut writer)?;
    let ignored = std::fs::read_to_string(&at)?;
    assert!(ignored.contains(AnotherWritesFirst::OTHER), "{ignored}");
    assert!(ignored.len() > AnotherWritesFirst::OTHER.len(), "{ignored}");
    Ok(())
}

#[test]
fn vcs_prepare_off_writes_nothing() -> Outcome {
    let fixture = Fixture::new("off")?;
    let settings = VcsSettings {
        prepare: false,
        ..VcsSettings::default()
    };
    let git = GitProgram::new(&settings);
    let (game, created) =
        fixture.create_game_for_git("alone", SCENE_ALONE, None, &settings, &git)?;
    assert!(created.vcs.is_none());
    let untouched = |game: &Path| {
        !game.join(IGNORE_FILE).exists()
            && !game.join(ATTRIBUTES_FILE).exists()
            && !game.join(".git").exists()
    };
    assert!(untouched(&game));
    // A dry run says what it would do, and does nothing.
    let mut writer = DiskWriter::default();
    let preview = vcs_generate(&game, &settings, &git, true, &mut writer)?;
    assert_eq!(preview.files.len(), 2);
    assert!(preview.repository.repository_created);
    assert!(writer.written.is_empty() && untouched(&game));
    Ok(())
}

/// The program of git on the search path of the tests.
fn git_on_search_path() -> Outcome<PathBuf> {
    let search_path = std::env::var_os("PATH").ok_or("a search path")?;
    let program = format!("git{}", std::env::consts::EXE_SUFFIX);
    std::env::split_paths(&search_path)
        .map(|directory| directory.join(&program))
        .find(|candidate| candidate.is_file())
        .ok_or_else(|| "git on the search path".into())
}

#[test]
fn lfs_missing_is_reported() -> Outcome {
    let fixture = Fixture::new("lfs")?;
    let settings = VcsSettings::default();
    // Git itself, by its whole path, with a search path that holds no Git LFS.
    let empty = fixture.directory.path().join("empty-search-path");
    std::fs::create_dir_all(&empty)?;
    let git = GitProgram {
        program: git_on_search_path()?,
        search_path: Some(empty.into_os_string()),
    };
    let (game, _) =
        fixture.create_game_for_git("heavy", SCENE_ALONE, Some(false), &settings, &git)?;
    let prepared = vcs_generate(&game, &settings, &git, false, &mut DiskWriter::default())?;
    assert_eq!(prepared.repository.lfs, LfsState::Missing);
    let warning = prepared
        .repository
        .warnings
        .first()
        .ok_or("the missing Git LFS said")?;
    assert_eq!(warning.code, codes::VCS_LFS_MISSING);
    assert_eq!(
        warning.message.template().hint_command,
        Some("project.vcs.generate")
    );
    // The rest is done.
    assert_eq!(prepared.files.len(), 2);
    let status = git.status(&game)?;
    assert!(status.repository && !status.lfs_available);
    assert!(status.merge_drivers.contains(&(
        MERGE_DRIVER_NAME.to_owned(),
        MERGE_DRIVER_COMMAND.to_owned()
    )));
    Ok(())
}

#[cfg(unix)]
#[test]
fn lfs_that_cannot_install_itself_is_a_warning() -> Outcome {
    use std::os::unix::fs::PermissionsExt;

    let fixture = Fixture::new("lfs-hook")?;
    let settings = VcsSettings::default();
    // Git, with a Git LFS that is there but refuses to install over a hook of another tool.
    let program = fixture.directory.path().join("git-with-lfs");
    std::fs::write(
        &program,
        format!(
            "#!/bin/sh\nif [ \"$1\" = lfs ]; then\n  if [ \"$2\" = version ]; then echo git-lfs/3; exit 0; fi\n  echo 'Hook already exists: pre-push' >&2; exit 2\nfi\nexec '{}' \"$@\"\n",
            git_on_search_path()?.display()
        ),
    )?;
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755))?;
    let git = GitProgram {
        program,
        search_path: None,
    };
    let (game, _) =
        fixture.create_game_for_git("hooked", SCENE_ALONE, Some(false), &settings, &git)?;
    let prepared = vcs_generate(&game, &settings, &git, false, &mut DiskWriter::default())?;
    assert_eq!(prepared.repository.lfs, LfsState::NotInstalled);
    let warning = prepared
        .repository
        .warnings
        .first()
        .ok_or("the refusal of Git LFS said")?;
    assert_eq!(warning.code, codes::VCS_LFS_INSTALL_FAILED);
    assert!(
        warning.to_string().contains("Hook already exists"),
        "{warning}"
    );
    // The rest is done.
    assert_eq!(prepared.files.len(), 2);
    assert!(git.status(&game)?.repository);
    Ok(())
}

#[cfg(unix)]
#[test]
fn the_status_inspects_the_repository_once() -> Outcome {
    let fixture = Fixture::new("status-once")?;
    let counted = crate::support::CountedProgram::new(
        fixture.directory.path(),
        "git-counted",
        &git_on_search_path()?,
    )?;
    let settings = VcsSettings::default();
    let git = GitProgram {
        program: counted.program.clone(),
        search_path: None,
    };
    let (game, _) =
        fixture.create_game_for_git("watched", SCENE_ALONE, Some(true), &settings, &git)?;
    counted.forget()?;
    let report = vcs_status(&game, &settings, &git)?;
    assert!(report.is_ready());
    // Whether it is in a repository, whether Git LFS is there, what the configuration holds.
    assert_eq!(counted.runs_with("")?, 3);
    Ok(())
}

#[test]
fn the_status_says_git_lfs_without_heavy_files() -> Outcome {
    let fixture = Fixture::new("lfs-said")?;
    let settings = VcsSettings {
        lfs_patterns: t3dd_settings::SettingList::new(),
        ..VcsSettings::default()
    };
    let git = GitProgram::new(&settings);
    let (game, _) =
        fixture.create_game_for_git("light", SCENE_ALONE, Some(true), &settings, &git)?;
    let report = vcs_status(&game, &settings, &git)?;
    assert_eq!(
        report.would_do.status.lfs_available,
        git.status(&game)?.lfs_available
    );
    Ok(())
}

#[test]
fn a_creation_with_a_pattern_of_two_lines_writes_nothing() -> Outcome {
    let fixture = Fixture::new("two-lines")?;
    let settings = VcsSettings {
        ignore_patterns: t3dd_settings::SettingList::of(&[String::from("target/\n!secret")]),
        ..VcsSettings::default()
    };
    let git = GitProgram::new(&settings);
    let refused = fixture
        .create_game_for_git("split", SCENE_ALONE, Some(true), &settings, &git)
        .err();
    assert_eq!(
        refused.map(|error| error.code),
        Some(t3dd_settings::codes::INVALID_COMBINATION)
    );
    // Neither the game nor its files of git.
    assert!(!fixture.game_path("split").exists());
    Ok(())
}

#[test]
fn a_heavy_pattern_with_a_backslash_is_written_as_it_is_and_read_by_git() -> Outcome {
    let fixture = Fixture::new("unquoted")?;
    let settings = VcsSettings {
        lfs_patterns: t3dd_settings::SettingList::of(&[
            String::from("\\!important.txt"),
            String::from("x\"y.bin"),
        ]),
        ..VcsSettings::default()
    };
    let git = GitProgram::new(&settings);
    let (game, _) =
        fixture.create_game_for_git("unquoted", SCENE_ALONE, Some(true), &settings, &git)?;
    // Written as they are: git needs no quote for them.
    let attributes = lines(&game, ATTRIBUTES_FILE)?;
    for wanted in [
        "\\!important.txt filter=lfs diff=lfs merge=lfs -text lockable",
        "x\"y.bin filter=lfs diff=lfs merge=lfs -text lockable",
    ] {
        assert!(attributes.iter().any(|line| line == wanted), "{wanted}");
    }
    // And git reads each as the pattern of the file it names.
    let said = git_says(
        &game,
        &["check-attr", "filter", "--", "!important.txt", "x\"y.bin"],
    )?;
    let lines: Vec<&str> = said.lines().collect();
    assert_eq!(
        lines,
        ["!important.txt: filter: lfs", "\"x\\\"y.bin\": filter: lfs"]
    );
    Ok(())
}

#[test]
fn a_heavy_pattern_with_a_space_is_read_by_git_as_written() -> Outcome {
    let fixture = Fixture::new("quoted")?;
    let settings = VcsSettings {
        lfs_patterns: t3dd_settings::SettingList::of(&[
            String::from("my sketch.psd"),
            String::from("*.png"),
        ]),
        ..VcsSettings::default()
    };
    let git = GitProgram::new(&settings);
    let (game, _) =
        fixture.create_game_for_git("quoted", SCENE_ALONE, Some(true), &settings, &git)?;
    // What git itself gives each path: the pattern with a space is one pattern, and its
    // second word never becomes an attribute of its first.
    let said = git_says(
        &game,
        &[
            "check-attr",
            "filter",
            "sketch.psd",
            "--",
            "my sketch.psd",
            "my",
            "a.png",
        ],
    )?;
    let lines: Vec<&str> = said.lines().collect();
    assert_eq!(
        lines,
        [
            "my sketch.psd: filter: lfs",
            "my sketch.psd: sketch.psd: unspecified",
            "my: filter: unspecified",
            "my: sketch.psd: unspecified",
            "a.png: filter: lfs",
            "a.png: sketch.psd: unspecified",
        ]
    );
    Ok(())
}

#[test]
fn a_heavy_pattern_that_starts_as_a_comment_is_read_by_git_as_a_pattern() -> Outcome {
    let fixture = Fixture::new("comment")?;
    let settings = VcsSettings {
        lfs_patterns: t3dd_settings::SettingList::of(&[String::from("#notes.bin")]),
        ..VcsSettings::default()
    };
    let git = GitProgram::new(&settings);
    let (game, _) =
        fixture.create_game_for_git("commented", SCENE_ALONE, Some(true), &settings, &git)?;
    assert_eq!(
        git_says(&game, &["check-attr", "filter", "--", "#notes.bin"])?,
        "#notes.bin: filter: lfs\n"
    );
    Ok(())
}

#[test]
fn a_missing_folder_is_not_said_a_missing_git() -> Outcome {
    let fixture = Fixture::new("no-folder")?;
    let settings = VcsSettings::default();
    let git = GitProgram::new(&settings);
    let refused = git
        .status(&fixture.directory.path().join("nowhere"))
        .err()
        .ok_or("no folder")?;
    assert_eq!(refused.code, codes::IO_FAILED);
    assert!(refused.to_string().contains("does not exist"), "{refused}");
    Ok(())
}

#[test]
fn a_project_its_repository_ignores_gets_its_own() -> Outcome {
    let fixture = Fixture::new("ignored")?;
    let outer = fixture.directory.path();
    git_says(outer, &["init", "--quiet"])?;
    std::fs::write(outer.join(".gitignore"), "games/\n")?;
    let settings = VcsSettings::default();
    let git = GitProgram::new(&settings);
    let mut request = fixture.new_project("hidden", Some(&["scene"]), Some(true));
    request.path = outer.join("games").join("hidden");
    let created = request.create(&settings, &git, &mut DiskWriter::default())?;
    let prepared = created.vcs.ok_or("prepared for git")?;
    assert!(prepared.repository.repository_created);
    assert!(request.path.join(".git").is_dir());
    let outer_config = std::fs::read_to_string(outer.join(".git").join("config"))?;
    assert!(!outer_config.contains("t3dd"), "{outer_config}");
    Ok(())
}

/// The program `project.vcs.program` names is the one run: a name nothing answers to is refused by
/// that name. Fault to see failing: `git` run whatever the setting says.
#[test]
fn the_program_of_the_setting_is_the_one_run() -> Outcome {
    let fixture = Fixture::new("program")?;
    let root = fixture.directory.path();
    let named = VcsSettings {
        program: "t3dd-no-such-git".into(),
        ..VcsSettings::default()
    };
    let refused = GitProgram::new(&named).status(root).err().ok_or("run")?;
    assert_eq!(refused.code, codes::VCS_PROGRAM_MISSING);
    assert!(
        refused.to_string().contains("t3dd-no-such-git"),
        "{refused}"
    );
    GitProgram::new(&VcsSettings::default()).status(root)?;
    Ok(())
}
