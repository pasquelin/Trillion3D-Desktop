//! The repository itself conforms, every section of the check; and the check finds its root.

use std::path::Path;

#[test]
fn the_repository_conforms() -> Result<(), String> {
    let root = bench_runner::test_support::repository_root();
    let report = conformity_check::check(root, &[]).map_err(|error| error.to_string())?;
    let errors: Vec<String> = report.errors().map(ToString::to_string).collect();
    assert!(errors.is_empty(), "{}", errors.join("\n"));
    assert_eq!(report.sections, conformity_check::Section::ALL);
    assert!(report.files > 0);
    Ok(())
}

/// The root the check finds from a folder of the repository (`root_of`, git asked) is the one the
/// tests take (`repository_root`): the path where it is found stays covered.
#[test]
fn the_root_found_is_the_root_of_the_tests() -> Result<(), String> {
    let tests = bench_runner::test_support::repository_root();
    let found = conformity_check::root_of(&tests.join("tools/conformity"))
        .map_err(|error| error.to_string())?;
    let canonical = |path: &Path| path.canonicalize().map_err(|error| error.to_string());
    assert_eq!(canonical(&found)?, canonical(tests)?);
    Ok(())
}
