//! The repository itself conforms, every section of the check.

use std::path::Path;

#[test]
fn the_repository_conforms() -> Result<(), String> {
    let root = conformity_check::root_of(Path::new(env!("CARGO_MANIFEST_DIR")))
        .map_err(|error| error.to_string())?;
    let report = conformity_check::check(&root, &[]).map_err(|error| error.to_string())?;
    let errors: Vec<String> = report.errors().map(ToString::to_string).collect();
    assert!(errors.is_empty(), "{}", errors.join("\n"));
    assert_eq!(report.sections, conformity_check::Section::ALL);
    assert!(report.files > 0);
    Ok(())
}
