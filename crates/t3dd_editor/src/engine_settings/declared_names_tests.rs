//! The public names of the engine, pinned once: every setting the host of the editor carries,
//! every setting of the tools of a project (`project.*`), and every fact the engine knows, each
//! compared with the reference kept in the repository (`tests/fixtures/declared-names.txt`).
//! A name is a key of the files of a project, of the command line, of MCP and of the terminal:
//! the constants of the declarations (`<FIELD>_NAME`, `fact_names`) follow a renamed field without
//! a word, and only this reference says that a public key moved (docs/design/reglages.md,
//! amendment 58 point 9). A renaming meant writes the reference again; one not meant fails here.

/// The reference: one line per name, `fact <name>` or `setting <name>` (a setting by key with its
/// `*`), sorted; the lines starting with `#` say what the file is.
const PINNED: &str = include_str!("../../tests/fixtures/declared-names.txt");

/// Every name the engine declares, as the reference writes it, sorted.
fn declared() -> Vec<String> {
    let carried = match super::linked_sets() {
        Ok(carried) => carried,
        Err(message) => panic!("{message}"),
    };
    let mut names: Vec<String> = carried
        .iter()
        .chain(t3dd_project_settings::SETTING_SETS)
        .flat_map(|set| set.settings)
        .map(|setting| format!("setting {}", setting.name))
        .chain(
            t3dd_settings::KNOWN_FACTS
                .iter()
                .map(|fact| format!("fact {}", fact.name)),
        )
        .collect();
    names.sort_unstable();
    names
}

/// Fault caught: a field of a set renamed, a set's domain changed, a fact renamed or dropped,
/// each changing a public key in silence while every constant follows it.
#[test]
fn every_declared_name_is_the_one_pinned() {
    let pinned: Vec<&str> = PINNED
        .lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .collect();
    assert!(
        pinned.is_sorted(),
        "the reference is kept sorted, one name per line"
    );
    let declared = declared();
    let gone: Vec<&&str> = pinned
        .iter()
        .filter(|name| !declared.iter().any(|now| now == **name))
        .collect();
    let new: Vec<&String> = declared
        .iter()
        .filter(|name| !pinned.contains(&name.as_str()))
        .collect();
    assert!(
        gone.is_empty() && new.is_empty(),
        "public names changed: renamed or removed {gone:?}, new {new:?}; a change meant writes \
         tests/fixtures/declared-names.txt of t3dd_editor again"
    );
    // Each name once: two sets, or two facts, never declare the same name.
    assert_eq!(
        declared.len(),
        pinned.len(),
        "a name declared twice: {declared:?}"
    );
}
