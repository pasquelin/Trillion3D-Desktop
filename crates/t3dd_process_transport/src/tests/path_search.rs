//! The search of a program in the path of the system (`007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md`,
//! point 11).

use std::fs;

use super::{Outcome, TrialDir};
use crate::programs_on_path;

/// Fixed (test): the name of the program looked for.
const PROGRAM: &str = "trial-program";

#[test]
fn programs_on_path_finds_the_first() -> Outcome {
    let dir = TrialDir::made()?;
    let folders = ["first", "empty", "second", "named"].map(|name| dir.0.join(name));
    for folder in &folders {
        fs::create_dir_all(folder)?;
    }
    let [first, empty, second, named] = &folders;
    fs::write(first.join(PROGRAM), b"")?;
    fs::write(second.join(PROGRAM), b"")?;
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
