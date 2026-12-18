//! The generators of the crate map and of the index of the specs, on files made for them. While
//! the bash generators still lived, a test gave the same files from both, to the byte, on the
//! files of the repository.

mod common;

use std::fs;
use std::path::Path;

use bench_runner::test_support::TestFolder;
use common::{git, write};
use conformity_check::crate_map::{self, CRATE_MAP, CRATE_TABLE, MAP_LAYER_HEADING};

/// Writes a brief of the plan, `docs/specs/<work package>-<name>/000-presentation-du-chantier/<name>`, that git follows: `folder` is made a
/// repository of git the first time.
fn write_brief(folder: &Path, name: &str) -> Result<(), String> {
    let work_package = name.split_once('-').map_or(name, |(head, _)| head);
    let path = format!(
        "docs/specs/{work_package}-chantier/000-presentation-du-chantier/001-chantier-{name}"
    );
    write(&folder.join(&path), "# Brief\n")?;
    if !folder.join(".git").is_dir() {
        git(folder, &["init", "-q"])?;
    }
    git(folder, &["add", &path])
}

#[test]
fn the_map_lists_the_crates_by_layer_then_by_work_package() -> Result<(), String> {
    let scratch = TestFolder::new("generators-map");
    for brief in ["P1-coeur.md", "P2-gpu.md"] {
        write_brief(&scratch, brief)?;
    }
    write(
        &scratch.join(CRATE_TABLE),
        "# name\tchantier\tcouche\tdesign\ttype\tdescription\n\
         t3dd_late\tP2\t0\tdocs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md\tlib\tLate.\n\
         t3dd_early\tP1\t0\tdocs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md\tlib\tEarly.\n\
         \n\
         t3dd_top\tP1\t5\t-\tlib\tTop.\n",
    )?;
    let map = crate_map::generate(&scratch).map_err(|error| error.to_string())?;
    let early = map.find("| `t3dd_early` | P1 | `001-core-sommaire-et-validation.md` | Early. |");
    let late = map.find("| `t3dd_late` | P2 | `001-gpu-sommaire-et-validation.md` | Late. |");
    assert!(early.is_some() && late.is_some() && early < late, "{map}");
    assert!(map.contains(&format!("{MAP_LAYER_HEADING}0 — Socle\n")));
    assert!(map.contains(&format!("{MAP_LAYER_HEADING}5 — Applications et outils\n")));
    assert!(map.contains("| `t3dd_top` | P1 | `-` | Top. |"));
    assert!(map.contains("\n3 crates.\n"));
    assert!(map.contains("| P1 | `t3dd_early`, `t3dd_top` |\n| P2 | `t3dd_late` |\n"));
    assert!(!map.contains("@@"), "{map}");
    // A work package outside the list, a layer out of the six, are refused, each for its
    // reason.
    for (row, reason) in [
        ("t3dd_x\tP99\t0\t-\tlib\tX.\n", "unknown work package"),
        ("t3dd_x\tP1\t6\t-\tlib\tX.\n", "invalid layer"),
    ] {
        write(&scratch.join(CRATE_TABLE), row)?;
        assert_refused(crate_map::generate(&scratch), reason);
    }
    assert_eq!(CRATE_MAP, "docs/regles/16-decoupage-en-crates.md");
    Ok(())
}

/// The work packages of the map are those of the briefs of the plan, in the order of the plan:
/// a work package added to the plan needs no change of the tool (review of LT4, zone B, F4).
#[test]
fn the_work_packages_are_those_of_the_plan() -> Result<(), String> {
    let scratch = TestFolder::new("generators-plan");
    for brief in [
        "P1-coeur.md",
        "P1-lots.md",
        "P3-personnages.md",
        "P3-rendu.md",
        "P10-rendu.md",
        "P11-jumeaux.md",
        "P9-production.md",
        "plan-action.md",
    ] {
        write_brief(&scratch, brief)?;
    }
    write(
        &scratch.join(CRATE_TABLE),
        "# name\tchantier\tcouche\tdesign\ttype\tdescription\n\
         t3dd_twin\tP11\t5\t-\tlib\tTwin.\n\
         t3dd_body\tP3\t5\t-\tlib\tBody.\n\
         t3dd_core\tP1\t5\t-\tlib\tCore.\n\
         t3dd_late\tP10\t5\t-\tlib\tLate.\n\
         t3dd_film\tP9\t5\t-\tlib\tFilm.\n",
    )?;
    let map = crate_map::generate(&scratch).map_err(|error| error.to_string())?;
    let at = |name: &str| map.find(&format!("| `{name}` |"));
    let order: Vec<Option<usize>> = [
        "t3dd_core",
        "t3dd_body",
        "t3dd_film",
        "t3dd_late",
        "t3dd_twin",
    ]
    .into_iter()
    .map(at)
    .collect();
    assert!(order.iter().all(Option::is_some), "{map}");
    assert!(order.is_sorted(), "{map}");
    // A work package without a brief in the plan is refused.
    write(&scratch.join(CRATE_TABLE), "t3dd_x\tP6c\t0\t-\tlib\tX.\n")?;
    assert_refused(crate_map::generate(&scratch), "unknown work package");
    // So is one whose brief git does not follow: a draft on one machine names no work package
    // (second review of LT4, F5).
    write(
        &scratch.join(
            "docs/specs/P12-chantier/000-presentation-du-chantier/001-chantier-P12-brouillon.md",
        ),
        "# Draft\n",
    )?;
    write(&scratch.join(CRATE_TABLE), "t3dd_x\tP12\t0\t-\tlib\tX.\n")?;
    assert_refused(crate_map::generate(&scratch), "unknown work package");
    // So is one whose brief git follows but that is gone from the disk, its removal not yet
    // given to git (third review of LT4, D-2).
    fs::remove_file(
        scratch.join(
            "docs/specs/P11-chantier/000-presentation-du-chantier/001-chantier-P11-jumeaux.md",
        ),
    )
    .map_err(|error| error.to_string())?;
    write(&scratch.join(CRATE_TABLE), "t3dd_x\tP11\t0\t-\tlib\tX.\n")?;
    assert_refused(crate_map::generate(&scratch), "unknown work package");
    Ok(())
}

/// Fails unless `generated` is refused with a message that says `reason` (review of LT4, zone
/// C, T4): a refusal for another reason (the plan unread, git missing) is no proof.
fn assert_refused<T>(generated: Result<T, crate_map::GenerateError>, reason: &str) {
    match generated {
        Ok(_) => panic!("generated, where `{reason}` was expected"),
        Err(error) => assert!(error.message.contains(reason), "{}", error.message),
    }
}

/// The map of the crates, as the repository holds it on the disk, is what the generator makes
/// from it now: no generated file is out of date (review of LT4, zone C, T7).
#[test]
fn the_generated_files_of_the_repository_are_up_to_date() -> Result<(), String> {
    let root = bench_runner::test_support::repository_root();
    let map = crate_map::generate(root).map_err(|error| error.to_string())?;
    let kept = fs::read_to_string(root.join(CRATE_MAP)).map_err(|error| error.to_string())?;
    assert!(
        kept == map,
        "{CRATE_MAP} is not what its generator makes: generate it again"
    );
    Ok(())
}
