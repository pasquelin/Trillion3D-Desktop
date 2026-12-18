//! The generators of the crate map and of the index of the specs, on files made for them. While
//! the bash generators still lived, a test gave the same files from both, to the byte, on the
//! files of the repository.

mod common;

use std::fs;
use std::path::Path;

use bench_runner::test_support::TestFolder;
use common::{git, write};
use conformity_check::crate_map::{self, CRATE_MAP, CRATE_TABLE, MAP_LAYER_HEADING};
use conformity_check::spec_index::{self, SPEC_HEAD, SPEC_INDEX};

/// Writes a brief of the plan, `docs/specs/<work package>/000-chantier/<name>`, that git follows: `folder` is made a
/// repository of git the first time.
fn write_brief(folder: &Path, name: &str) -> Result<(), String> {
    let work_package = name.split_once('-').map_or(name, |(head, _)| head);
    let path = format!("docs/specs/{work_package}/000-chantier/001-chantier-{name}");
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
         t3dd_late\tP2\t0\tdocs/specs/P2/010-gpu/001-gpu-sommaire-et-validation.md\tlib\tLate.\n\
         t3dd_early\tP1\t0\tdocs/specs/P1/001-core/001-core-sommaire-et-validation.md\tlib\tEarly.\n\
         \n\
         t3dd_top\tP1\t5\t-\tlib\tTop.\n",
    )?;
    let map = crate_map::generate(&scratch).map_err(|error| error.to_string())?;
    let early = map.find("| `t3dd_early` | P1 | `core.md` | Early. |");
    let late = map.find("| `t3dd_late` | P2 | `gpu.md` | Late. |");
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
    assert_eq!(CRATE_MAP, "docs/regles/crates.md");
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
        "P3d-personnages.md",
        "P3-renderer.md",
        "P10-rendu.md",
        "P11-jumeaux.md",
        "P9c-production.md",
        "plan-action.md",
    ] {
        write_brief(&scratch, brief)?;
    }
    write(
        &scratch.join(CRATE_TABLE),
        "# name\tchantier\tcouche\tdesign\ttype\tdescription\n\
         t3dd_twin\tP11\t5\t-\tlib\tTwin.\n\
         t3dd_body\tP3d\t5\t-\tlib\tBody.\n\
         t3dd_core\tP1\t5\t-\tlib\tCore.\n\
         t3dd_late\tP10\t5\t-\tlib\tLate.\n\
         t3dd_film\tP9c\t5\t-\tlib\tFilm.\n",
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
        &scratch.join("docs/specs/P12/000-chantier/001-chantier-P12-brouillon.md"),
        "# Draft\n",
    )?;
    write(&scratch.join(CRATE_TABLE), "t3dd_x\tP12\t0\t-\tlib\tX.\n")?;
    assert_refused(crate_map::generate(&scratch), "unknown work package");
    // So is one whose brief git follows but that is gone from the disk, its removal not yet
    // given to git (third review of LT4, D-2).
    fs::remove_file(scratch.join("docs/specs/P11/000-chantier/001-chantier-P11-jumeaux.md"))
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

/// The files the generators write, as the repository holds them on the disk, are those they make
/// from it now: no generated file is out of date (review of LT4, zone C, T7).
#[test]
fn the_generated_files_of_the_repository_are_up_to_date() -> Result<(), String> {
    let root = bench_runner::test_support::repository_root();
    let map = crate_map::generate(root).map_err(|error| error.to_string())?;
    let files = spec_index::generate(root).map_err(|error| error.to_string())?;
    for (path, made) in std::iter::once((CRATE_MAP, map)).chain(files) {
        let kept = fs::read_to_string(root.join(path)).map_err(|error| error.to_string())?;
        assert!(
            kept == made,
            "{path} is not what its generator makes: generate it again"
        );
    }
    Ok(())
}

#[test]
fn the_index_counts_the_defects_and_the_head_gathers_the_serious_ones() -> Result<(), String> {
    let scratch = TestFolder::new("generators-index");
    let specs = spec_index::ordered_specs();
    for (number, (name, of_p1)) in specs.iter().enumerate() {
        let work_package = if *of_p1 { "P1" } else { "P5 (transverse)" };
        write(
            &scratch.join(format!(
                "docs/specs/000-etudes/{:03}-{name}/etude-reference.md",
                number + 1
            )),
            &format!(
                "# Spec\n\n| **Chantier** | {work_package} |\n\n\
                 | `ABC-F1` | A serious one | D1, D16 | haute |\n\
                 | ABC-F2 | vis-à-vis a mild one | hors liste | basse |\n\
                 EX-1 EX-1 EX-2 Q-3 [à vérifier] [à vérifier]\n"
            ),
        )?;
    }
    // Without its file the head is left out; the index is written all the same.
    let without_head = spec_index::generate(&scratch).map_err(|error| error.to_string())?;
    assert_eq!(without_head.len(), 1);
    write(&scratch.join(SPEC_HEAD), "# Head\n")?;
    let [(index_path, index), (head_path, head)] = spec_index::generate(&scratch)
        .map_err(|error| error.to_string())?
        .try_into()
        .map_err(|_| "the index and the head are not both generated".to_owned())?;
    assert_eq!((index_path, head_path), (SPEC_INDEX, SPEC_HEAD));
    let (first, _) = specs.first().ok_or("no spec in the order")?;
    // 2 defects, 1 serious, 2 requirements, 1 question, 2 to check; 42 words, `vis-à-vis`
    // counting as two, as the index always counted it (a spec of P1 has one word less in its
    // head).
    let words = 42;
    assert!(
        index.contains(&format!(
            "| [`{first}`](001-{first}/etude-reference.md) | P5 | `ABC-F#` | 2 | 1 | 2 | 1 | 2 | {words} |\n"
        )),
        "{index}"
    );
    let count = specs.len();
    let of_p1: Vec<&str> = specs
        .iter()
        .filter(|(_, p1)| *p1)
        .map(|(name, _)| *name)
        .collect();
    assert!(
        index.contains(&format!(
            "| **Total : {count} specs** | | | **{}** | **{count}** | | | | **{}** |\n",
            2 * count,
            words * count - of_p1.len()
        )),
        "{index}"
    );
    assert!(index.contains(&format!("| D1 | {count} | {count} |\n| D2 | 0 | 0 |\n")));
    assert!(index.contains(&format!(
        "| D16 | {count} | {count} |\n| hors liste | {count} | |\n"
    )));
    for name in &of_p1 {
        assert!(head.contains(&format!(
            "| `ABC-F1` | A serious one | D1, D16 | `{name}` |\n"
        )));
    }
    assert_eq!(head.matches("| `ABC-F1` |").count(), of_p1.len());
    assert!(!index.contains("@@") && !head.contains("@@"));
    // A study that is absent is skipped: it is no more in the index.
    let (absent, _) = specs.last().ok_or("no spec in the order")?;
    fs::remove_file(scratch.join(format!(
        "docs/specs/000-etudes/{:03}-{absent}/etude-reference.md",
        specs.len()
    )))
    .map_err(|error| error.to_string())?;
    let [(_, index), _] = spec_index::generate(&scratch)
        .map_err(|error| error.to_string())?
        .try_into()
        .map_err(|_| "the index and the head are not both generated".to_owned())?;
    assert!(index.contains(&format!("| **Total : {} specs**", specs.len() - 1)));
    assert!(!index.contains(&format!("`{absent}`")));
    Ok(())
}
