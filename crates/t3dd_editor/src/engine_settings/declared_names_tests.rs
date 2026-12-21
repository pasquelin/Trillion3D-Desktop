//! The public names of the engine, pinned once: every setting the host of the editor carries,
//! every setting of the tools of a project (`project.*`), and every fact the engine knows, each
//! compared with the reference kept in the repository (`tests/fixtures/declared-names.txt`).
//! A name is a key of the files of a project, of the command line, of MCP and of the terminal:
//! the constants of the declarations (`<FIELD>_NAME`, `fact_names`) follow a renamed field without
//! a word, and only this reference says that a public key moved (docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/236-reglages-decision-058-le-nom-de-chaque-reglage-une-constante-une-le.md,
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
    // A set the editor leaves out for the option `federation` of the facade, or `rollback` of
    // the world, is carried only when a build of several crates lights that option for all
    // (every option at once): it is not the editor's, and its names are held by the checks of
    // the crate that declares it.
    let mut names: Vec<String> = carried
        .iter()
        .filter(|set| {
            !super::LEFT_OUT.iter().any(|(left, why)| {
                (*why == super::FEDERATION_LEFT_OUT || *why == super::ROLLBACK_LEFT_OUT)
                    && *left == set.type_name
            })
        })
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
        pinned.windows(2).all(|pair| pair[0] < pair[1]),
        "the reference is kept sorted, one name per line, each once"
    );
    let declared = declared();
    // Each name once: two sets, or two facts, never declare the same name.
    let twice: Vec<&String> = declared
        .windows(2)
        .filter(|pair| pair[0] == pair[1])
        .map(|pair| &pair[0])
        .collect();
    assert!(twice.is_empty(), "names declared twice: {twice:?}");
    let gone: Vec<&&str> = pinned
        .iter()
        .filter(|name| {
            declared
                .binary_search_by(|now| now.as_str().cmp(**name))
                .is_err()
        })
        .collect();
    let new: Vec<&String> = declared
        .iter()
        .filter(|name| pinned.binary_search(&name.as_str()).is_err())
        .collect();
    assert!(
        gone.is_empty() && new.is_empty(),
        "public names changed: renamed or removed {gone:?}, new {new:?}; a change meant writes \
         tests/fixtures/declared-names.txt of t3dd_editor again"
    );
}
