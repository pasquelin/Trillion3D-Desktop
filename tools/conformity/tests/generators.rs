//! The generators of the crate map and of the index of the specs, on files made for them. While
//! the bash generators still lived, a test gave the same files from both, to the byte, on the
//! files of the repository.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use conformity_check::crate_map::{self, CRATE_MAP, CRATE_TABLE, MAP_LAYER_HEADING};
use conformity_check::spec_index::{self, SPEC_HEAD, SPEC_INDEX};

/// A folder that lasts as long as the value.
struct Scratch(PathBuf);

impl Scratch {
    fn new(label: &str) -> Result<Self, String> {
        let path = std::env::temp_dir().join(format!(
            "t3dd-conformity-generators-{label}-{}",
            std::process::id()
        ));
        let _cleared = fs::remove_dir_all(&path).is_ok();
        fs::create_dir_all(&path).map_err(|error| error.to_string())?;
        Ok(Self(path))
    }

    fn write(&self, path: &str, text: &str) -> Result<(), String> {
        let file = self.0.join(path);
        if let Some(parent) = file.parent() {
            fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        fs::write(file, text).map_err(|error| error.to_string())
    }

    /// Writes a brief of the plan, `docs/plan/<name>`, that git follows: the folder is made a
    /// repository of git the first time.
    fn brief(&self, name: &str) -> Result<(), String> {
        let path = format!("docs/plan/{name}");
        self.write(&path, "# Brief\n")?;
        if !self.0.join(".git").is_dir() {
            self.git(&["init", "-q"])?;
        }
        self.git(&["add", &path])
    }

    /// Runs git in the folder, with none of the configuration or hooks of whoever runs the test.
    fn git(&self, arguments: &[&str]) -> Result<(), String> {
        let status = Command::new("git")
            .arg("-C")
            .arg(&self.0)
            .env(
                "GIT_CONFIG_GLOBAL",
                self.0.join(".git-absent-configuration"),
            )
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .args(["-c", "init.defaultBranch=main", "-c", "core.hooksPath="])
            .args(arguments)
            .status()
            .map_err(|error| error.to_string())?;
        if status.success() {
            Ok(())
        } else {
            Err(format!("git {} failed", arguments.join(" ")))
        }
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _removed = fs::remove_dir_all(&self.0).is_ok();
    }
}

#[test]
fn the_map_lists_the_crates_by_layer_then_by_work_package() -> Result<(), String> {
    let scratch = Scratch::new("map")?;
    for brief in ["P1-coeur.md", "P2-gpu.md"] {
        scratch.brief(brief)?;
    }
    scratch.write(
        CRATE_TABLE,
        "# name\tchantier\tcouche\tdesign\ttype\tdescription\n\
         t3dd_late\tP2\t0\tdocs/design/gpu.md\tlib\tLate.\n\
         t3dd_early\tP1\t0\tdocs/design/core.md\tlib\tEarly.\n\
         \n\
         t3dd_top\tP1\t5\t-\tlib\tTop.\n",
    )?;
    let map = crate_map::generate(&scratch.0).map_err(|error| error.to_string())?;
    let early = map.find("| `t3dd_early` | P1 | `core.md` | Early. |");
    let late = map.find("| `t3dd_late` | P2 | `gpu.md` | Late. |");
    assert!(early.is_some() && late.is_some() && early < late, "{map}");
    assert!(map.contains(&format!("{MAP_LAYER_HEADING}0 — Socle\n")));
    assert!(map.contains(&format!("{MAP_LAYER_HEADING}5 — Applications et outils\n")));
    assert!(map.contains("| `t3dd_top` | P1 | `-` | Top. |"));
    assert!(map.contains("\n3 crates.\n"));
    assert!(map.contains("| P1 | `t3dd_early`, `t3dd_top` |\n| P2 | `t3dd_late` |\n"));
    assert!(!map.contains("@@"), "{map}");
    // A work package outside the list, a layer out of the six, are refused.
    for row in [
        "t3dd_x\tP99\t0\t-\tlib\tX.\n",
        "t3dd_x\tP1\t6\t-\tlib\tX.\n",
    ] {
        scratch.write(CRATE_TABLE, row)?;
        assert!(crate_map::generate(&scratch.0).is_err(), "{row}");
    }
    assert_eq!(CRATE_MAP, "docs/architecture/crates.md");
    Ok(())
}

/// The work packages of the map are those of the briefs of the plan, in the order of the plan:
/// a work package added to the plan needs no change of the tool (review of LT4, zone B, F4).
#[test]
fn the_work_packages_are_those_of_the_plan() -> Result<(), String> {
    let scratch = Scratch::new("plan")?;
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
        scratch.brief(brief)?;
    }
    scratch.write(
        CRATE_TABLE,
        "# name\tchantier\tcouche\tdesign\ttype\tdescription\n\
         t3dd_twin\tP11\t5\t-\tlib\tTwin.\n\
         t3dd_body\tP3d\t5\t-\tlib\tBody.\n\
         t3dd_core\tP1\t5\t-\tlib\tCore.\n\
         t3dd_late\tP10\t5\t-\tlib\tLate.\n\
         t3dd_film\tP9c\t5\t-\tlib\tFilm.\n",
    )?;
    let map = crate_map::generate(&scratch.0).map_err(|error| error.to_string())?;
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
    scratch.write(CRATE_TABLE, "t3dd_x\tP6c\t0\t-\tlib\tX.\n")?;
    assert!(crate_map::generate(&scratch.0).is_err());
    // So is one whose brief git does not follow: a draft on one machine names no work package
    // (second review of LT4, F5).
    scratch.write("docs/plan/P12-brouillon.md", "# Draft\n")?;
    scratch.write(CRATE_TABLE, "t3dd_x\tP12\t0\t-\tlib\tX.\n")?;
    assert!(crate_map::generate(&scratch.0).is_err());
    Ok(())
}

/// The specs the index lists, in their order, and whether each is one of P1.
fn ordered_specs() -> Result<Vec<(String, bool)>, String> {
    let order = Path::new(env!("CARGO_MANIFEST_DIR")).join("templates/spec-order.txt");
    Ok(fs::read_to_string(order)
        .map_err(|error| error.to_string())?
        .lines()
        .filter(|line| !line.starts_with('#') && !line.is_empty())
        .map(|line| match line.strip_prefix('*') {
            Some(name) => (name.to_owned(), true),
            None => (line.to_owned(), false),
        })
        .collect())
}

#[test]
fn the_index_counts_the_defects_and_the_head_gathers_the_serious_ones() -> Result<(), String> {
    let scratch = Scratch::new("index")?;
    let specs = ordered_specs()?;
    for (name, of_p1) in &specs {
        let work_package = if *of_p1 { "P1" } else { "P5 (transverse)" };
        scratch.write(
            &format!("docs/specs/{name}.md"),
            &format!(
                "# Spec\n\n| **Chantier** | {work_package} |\n\n\
                 | `ABC-F1` | A serious one | D1, D16 | haute |\n\
                 | ABC-F2 | vis-à-vis a mild one | hors liste | basse |\n\
                 EX-1 EX-1 EX-2 Q-3 [à vérifier] [à vérifier]\n"
            ),
        )?;
    }
    let [(index_path, index), (head_path, head)] =
        spec_index::generate(&scratch.0).map_err(|error| error.to_string())?;
    assert_eq!((index_path, head_path), (SPEC_INDEX, SPEC_HEAD));
    let (first, _) = specs.first().ok_or("no spec in the order")?;
    // 2 defects, 1 serious, 2 requirements, 1 question, 2 to check; 42 words, `vis-à-vis`
    // counting as two, as the index always counted it (a spec of P1 has one word less in its
    // head).
    let words = 42;
    assert!(
        index.contains(&format!(
            "| [`{first}`]({first}.md) | P5 | `ABC-F#` | 2 | 1 | 2 | 1 | 2 | {words} |\n"
        )),
        "{index}"
    );
    let count = specs.len();
    let of_p1: Vec<&String> = specs
        .iter()
        .filter(|(_, p1)| *p1)
        .map(|(name, _)| name)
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
    // A spec of the order that is absent is refused.
    let (absent, _) = specs.last().ok_or("no spec in the order")?;
    fs::remove_file(scratch.0.join(format!("docs/specs/{absent}.md")))
        .map_err(|error| error.to_string())?;
    assert!(spec_index::generate(&scratch.0).is_err());
    Ok(())
}
