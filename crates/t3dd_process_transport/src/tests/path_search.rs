//! The search of a program in the path of the system
//! (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/023-core-transport-par-processus.md`
//! point 18).

use std::fs;

use super::{Outcome, TrialDir};
use crate::programs_on_path;

/// Fixed (test): the name of the program looked for.
const PROGRAM: &str = "trial-program";

/// Writes an empty program at `path`, with the right to run it under Unix.
fn program_at(path: &std::path::Path) -> Outcome {
    fs::write(path, b"")?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(RUN))?;
    }
    Ok(())
}

/// Fixed (test): the mode of a program under Unix: its owner reads, writes and runs it, the
/// others read and run it.
#[cfg(unix)]
const RUN: u32 = 0o755;

/// Fixed (test): the mode of a file one may read and write, not run.
#[cfg(unix)]
const NOT_RUN: u32 = 0o644;

/// Fixed (test): the mode of a file the others may run, not its owner.
#[cfg(unix)]
const RUN_BY_OTHERS: u32 = 0o611;

#[test]
fn programs_on_path_finds_the_first() -> Outcome {
    let dir = TrialDir::made()?;
    let folders = ["first", "empty", "second", "named"].map(|name| dir.0.join(name));
    for folder in &folders {
        fs::create_dir_all(folder)?;
    }
    let [first, empty, second, named] = &folders;
    program_at(&first.join(PROGRAM))?;
    program_at(&second.join(PROGRAM))?;
    // A folder of the same name is not a program.
    fs::create_dir_all(named.join(PROGRAM))?;
    let path = std::env::join_paths([named, empty, second, first])?;
    let found = programs_on_path(&path, PROGRAM);
    assert_eq!(found, vec![second.join(PROGRAM), first.join(PROGRAM)]);
    assert!(programs_on_path(&std::env::join_paths([empty])?, PROGRAM).is_empty());
    // An empty entry and a relative one are skipped, whatever the current folder holds.
    let relative = std::path::Path::new(PROGRAM);
    let path = std::env::join_paths([std::path::Path::new(""), relative, first.as_path()])?;
    assert_eq!(programs_on_path(&path, PROGRAM), vec![first.join(PROGRAM)]);
    Ok(())
}

/// Under Unix, a file of the name without the right to run it, earlier in the path, hides no
/// program after it: the shell's own search passes over it too.
#[cfg(unix)]
#[test]
fn a_file_without_the_right_to_run_it_hides_no_program() -> Outcome {
    use std::os::unix::fs::PermissionsExt;
    let dir = TrialDir::made()?;
    let folders = ["plain", "of_others", "program"].map(|name| dir.0.join(name));
    for folder in &folders {
        fs::create_dir_all(folder)?;
    }
    let [plain, of_others, program] = &folders;
    fs::write(plain.join(PROGRAM), b"")?;
    fs::set_permissions(plain.join(PROGRAM), fs::Permissions::from_mode(NOT_RUN))?;
    program_at(&program.join(PROGRAM))?;
    let path = std::env::join_paths([plain, program])?;
    assert_eq!(
        programs_on_path(&path, PROGRAM),
        vec![program.join(PROGRAM)]
    );
    // A right of the others is none of this process's, but for the administrator.
    if !rustix::process::geteuid().is_root() {
        fs::write(of_others.join(PROGRAM), b"")?;
        fs::set_permissions(
            of_others.join(PROGRAM),
            fs::Permissions::from_mode(RUN_BY_OTHERS),
        )?;
        let path = std::env::join_paths([of_others, program])?;
        assert_eq!(
            programs_on_path(&path, PROGRAM),
            vec![program.join(PROGRAM)]
        );
    }
    Ok(())
}
