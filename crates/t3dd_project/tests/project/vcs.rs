//! The preparation of a project for git (docs/design/core.md §3.15, DEC-145). Each test
//! runs the system's `git` in its own test directory, never in the repository.

use std::path::{Path, PathBuf};

use t3dd_alloc::AllocatorChoice;
use t3dd_base::HostKind;
use t3dd_project::{
    ATTRIBUTES_FILE, CreateReport, GitProgram, IGNORE_FILE, LfsState, MERGE_DRIVER_COMMAND,
    MERGE_DRIVER_NAME, NewProject, VcsSettings, VersionProvider, codes, vcs_generate, vcs_status,
};

use crate::support::{DiskWriter, Fixture, Outcome};

/// Creates the game `name` with the scene alone, prepared for git as `vcs` and `settings`
/// say, through `git`.
fn create_game(
    fixture: &Fixture,
    name: &str,
    vcs: Option<bool>,
    settings: &VcsSettings,
    git: &GitProgram,
) -> Result<(PathBuf, CreateReport), Box<dyn std::error::Error>> {
    let path = fixture.game_path(name);
    let report = NewProject {
        path: path.clone(),
        host: HostKind::Game,
        platform: fixture.platform.clone(),
        modules: Some(vec![String::from("scene")]),
        vcs,
        engine_root: fixture.engine.clone(),
        catalog: &fixture.catalog,
        tools: &fixture.tools,
        target: fixture.target.clone(),
        allocator: AllocatorChoice::Auto,
    }
    .create(settings, git, &mut DiskWriter::default())?;
    Ok((path, report))
}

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
    let (game, created) = create_game(&fixture, "team", None, &settings, &git)?;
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
        "*.scene/**/*.toml merge=t3dd eol=lf",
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
    assert!(report.is_ready());
    Ok(())
}

#[test]
fn vcs_generate_is_idempotent() -> Outcome {
    let fixture = Fixture::new("idempotent")?;
    let settings = VcsSettings::default();
    let git = GitProgram::new(&settings);
    let (game, _) = create_game(&fixture, "again", Some(true), &settings, &git)?;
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

#[test]
fn vcs_prepare_off_writes_nothing() -> Outcome {
    let fixture = Fixture::new("off")?;
    let settings = VcsSettings {
        prepare: false,
        ..VcsSettings::default()
    };
    let git = GitProgram::new(&settings);
    let (game, created) = create_game(&fixture, "alone", None, &settings, &git)?;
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
fn git_on_search_path() -> Result<PathBuf, Box<dyn std::error::Error>> {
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
    let (game, _) = create_game(&fixture, "heavy", Some(false), &settings, &git)?;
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
