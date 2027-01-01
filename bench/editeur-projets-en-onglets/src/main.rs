//! The bench `editeur-projets-en-onglets`: what projects open in tabs cost the editor
//! (`docs/specs/P3-rendu-3d-editeur-et-personnages/356-editeur-fenetre-principale/`). README.md of
//! the bench.
//!
//! Three launches of the editor, in the full screen of the system: the camera turned at every image
//! with one project open, then with others kept in tabs, which say whether those cost the images
//! anything; then the returns to the tabs, which say how long the engine of a project takes to serve
//! it again, how long its first image takes, and the memory counted with each project more.
//!
//! From the root of the repository:
//!
//! ```text
//! cargo run --locked --manifest-path bench/editeur-projets-en-onglets/Cargo.toml --target-dir target/bench/editeur-projets-en-onglets -- [--trial] [--output <file>]
//! ```

#[path = "../../editeur-au-repos/src/editor_run.rs"]
mod editor_run;
#[path = "../../editeur-interface-locale/src/journal.rs"]
mod journal;

use bench_runner::{Bench, Context, Stop, whole_setting};
use editor_run::{BuiltEditor, EDITOR, Launch, MILLI, build_editor, facts, launch, losses};
use journal::{
    Image, cadence, images, presented_and_replaced, screen_period_ms, shown_ms, skipped_share,
    summary,
};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

/// The result of a measure.
const OUTPUT: &str = bench_runner::result_file!("P3b");

/// Setting default (bench.editeur_projets_en_onglets.tabs): 3 tabs beside the project of the launch.
/// Read from `T3DD_EDITEUR_PROJETS_EN_ONGLETS_TABS`.
pub const TABS_DEFAULT: u64 = 3;

/// Setting bound (bench.editeur_projets_en_onglets.tabs): one tab at least, to go back from.
pub const TABS_LEAST: u64 = 1;

/// Setting default (bench.editeur_projets_en_onglets.returns): 20 returns measured. Read from
/// `T3DD_EDITEUR_PROJETS_EN_ONGLETS_RETURNS`.
pub const RETURNS_DEFAULT: u64 = 20;

/// Setting bound (bench.editeur_projets_en_onglets.returns): one return at least.
pub const RETURNS_LEAST: u64 = 1;

/// Setting default (bench.editeur_projets_en_onglets.returns_s): 60 s for the tabs to open and the
/// returns to be made; too short, the bench says so and fails. Read from
/// `T3DD_EDITEUR_PROJETS_EN_ONGLETS_RETURNS_S`.
pub const RETURNS_S_DEFAULT: u64 = 60;

/// Setting default (bench.editeur_projets_en_onglets.settle_s): 15 s left out of the figures of the
/// images: the opening, and that of the tabs. Read from
/// `T3DD_EDITEUR_PROJETS_EN_ONGLETS_SETTLE_S`.
pub const SETTLE_S_DEFAULT: u64 = 15;

/// Setting default (bench.editeur_projets_en_onglets.images_s): 10 s of images measured, one project
/// open then several. Read from `T3DD_EDITEUR_PROJETS_EN_ONGLETS_IMAGES_S`.
pub const IMAGES_S_DEFAULT: u64 = 10;

/// Setting bound (bench.editeur_projets_en_onglets): each of the times, one second at least.
pub const SECONDS_LEAST: u64 = 1;

/// Setting default (bench.editeur_projets_en_onglets.spin_milliradians): the turn of the camera at
/// every image, 10 milliradians, the one the other measures of the editor take. Read from
/// `T3DD_EDITEUR_PROJETS_EN_ONGLETS_SPIN_MILLIRADIANS`.
pub const SPIN_MILLIRADIANS_DEFAULT: u64 = 10;

/// Setting bound (bench.editeur_projets_en_onglets.spin_milliradians): the view turns.
pub const SPIN_MILLIRADIANS_LEAST: u64 = 1;

/// Fixed (structure): the project of example of the editor, copied for each tab, from the root.
const SAMPLE_PROJECT: &str = "crates/t3dd_editor/sample-project";

/// Fixed (format): what starts the fact of the journal that says a tab opened, or is back.
const TAB_FACT: &str = "tab: ";

/// Fixed (math): two times shown make a gap of the cadence.
const LEAST_SHOWN: usize = 2;

/// Fixed (structure): the returns of the launch whose images are measured with the tabs open: one,
/// to the project of the launch, the one shown by the launch it is compared with.
const BACK_TO_THE_FIRST: u64 = 1;

/// The settings of a run.
#[derive(Debug, Clone, Copy)]
struct Settings {
    tabs: u64,
    returns: u64,
    returns_s: u64,
    settle_s: u64,
    images_s: u64,
    spin_milliradians: u64,
}

#[derive(Default)]
struct Tabs {
    settings: Option<Settings>,
    editor: Option<BuiltEditor>,
}

fn main() -> ExitCode {
    bench_runner::main(&mut Tabs::default())
}

/// A tab the journal says opened, or back: when it was served, what it took from the command, the
/// projects open and the bytes counted then.
#[derive(Debug, Clone, Copy, PartialEq)]
struct TabServed {
    at_ms: f64,
    back: bool,
    took_ms: f64,
    open: u64,
    bytes: u64,
}

/// The tabs the journal tells, in their order (« tab: back in 12.345 ms, 4 open, 1234 bytes
/// counted »).
fn tabs_served(journal: &str) -> Vec<TabServed> {
    facts(journal)
        .filter_map(|(at_ms, fact)| {
            let (how, rest) = fact.strip_prefix(TAB_FACT)?.split_once(" in ")?;
            let (took, rest) = rest.split_once(" ms, ")?;
            let (open, rest) = rest.split_once(" open, ")?;
            Some(TabServed {
                at_ms,
                back: how == "back",
                took_ms: took.parse().ok()?,
                open: open.parse().ok()?,
                bytes: rest.strip_suffix(" bytes counted")?.parse().ok()?,
            })
        })
        .collect()
}

/// The time from the command that shows a tab to the first image handed over once it is served, in
/// milliseconds; none when no image came before the next tab, served at `next_ms`.
fn to_first_image_ms(tab: &TabServed, next_ms: f64, images: &[Image]) -> Option<f64> {
    images
        .iter()
        .find(|image| image.at_ms >= tab.at_ms && image.at_ms < next_ms)
        .map(|image| image.at_ms - tab.at_ms + tab.took_ms)
}

/// What the returns of `journal` took, `tabs` opened before and `returns` asked.
fn returns_figures(journal: &str, tabs: u64, returns: u64) -> Result<Value, String> {
    let served = tabs_served(journal);
    let (back, opened): (Vec<TabServed>, Vec<TabServed>) =
        served.into_iter().partition(|served| served.back);
    if opened.len() as u64 != tabs || back.len() as u64 != returns {
        return Err(format!(
            "{} tabs opened of {tabs} and {} returns of {returns} before the end: give more time \
             (T3DD_EDITEUR_PROJETS_EN_ONGLETS_RETURNS_S)",
            opened.len(),
            back.len()
        ));
    }
    let read = images(journal);
    let first_images: Vec<f64> = back
        .iter()
        .enumerate()
        .filter_map(|(rank, tab)| {
            let next_ms = back.get(rank + 1).map_or(f64::INFINITY, |next| next.at_ms);
            to_first_image_ms(tab, next_ms, &read)
        })
        .collect();
    let took: Vec<f64> = back.iter().map(|tab| tab.took_ms).collect();
    let bytes: Vec<Value> = opened
        .iter()
        .map(|tab| json!({ "projects_open": tab.open, "bytes_counted": tab.bytes }))
        .collect();
    Ok(json!({
        "return_ms": summary(&took),
        "return_to_first_image_ms": summary(&first_images),
        "memory_as_projects_open": bytes,
        "memory_after_the_returns": back.last().map(|tab| tab.bytes),
    }))
}

/// The images handed over and the times shown past the first `settle_ms`; refused when nothing is
/// left to measure, or when a tab was still on its way then.
fn settled(journal: &str, settle_ms: f64) -> Result<(Vec<Image>, Vec<f64>), String> {
    if let Some(late) = tabs_served(journal)
        .iter()
        .find(|tab| tab.at_ms >= settle_ms)
    {
        return Err(format!(
            "a tab was served at {} ms, past the {settle_ms} ms left out: give more time \
             (T3DD_EDITEUR_PROJETS_EN_ONGLETS_SETTLE_S)",
            late.at_ms
        ));
    }
    let images: Vec<Image> = images(journal)
        .into_iter()
        .filter(|image| image.at_ms >= settle_ms)
        .collect();
    let first = images
        .first()
        .ok_or_else(|| format!("no image handed over after the first {settle_ms} ms"))?;
    let shown: Vec<f64> = shown_ms(journal)
        .into_iter()
        .filter(|time| *time >= first.handed_ms)
        .collect();
    if shown.len() < LEAST_SHOWN {
        return Err(format!("{} times shown: no cadence", shown.len()));
    }
    Ok((images, shown))
}

/// What the images of a launch cost, the camera turning.
fn images_figures(run: &Launch, settle_ms: f64) -> Result<Value, String> {
    let (read, shown) = settled(&run.journal, settle_ms)?;
    let period = screen_period_ms(&run.stdout)
        .ok_or_else(|| format!("{EDITOR} said no period of its screen: {}", run.stdout))?;
    let work: Vec<f64> = read.iter().map(|image| image.work_ms).collect();
    let bytes: Vec<f64> = read.iter().map(|image| image.bytes as f64).collect();
    Ok(json!({
        "screen_period_ms": period,
        "work_ms": summary(&work),
        "bytes_sent": summary(&bytes),
        "images_sent_whole": read.iter().filter(|image| image.whole).count(),
        "cadence": cadence(&shown, period),
        "share_skipped": presented_and_replaced(&run.stdout).and_then(skipped_share),
    }))
}

/// Copies the folder `from` to `to`, files and folders, made for a tab of its own.
fn copy_folder(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let (from, to) = (entry.path(), to.join(entry.file_name()));
        if entry.file_type()?.is_dir() {
            copy_folder(&from, &to)?;
        } else {
            std::fs::copy(&from, &to)?;
        }
    }
    Ok(())
}

/// The folders of the `tabs` projects opened in tabs, each a copy of the project of example, under
/// the raw folder.
fn projects(context: &Context, tabs: u64) -> Result<Vec<PathBuf>, Stop> {
    let sample = context.root.join(SAMPLE_PROJECT);
    (1..=tabs)
        .map(|rank| {
            let folder = context.raw.join(format!("project-{rank}"));
            copy_folder(&sample, &folder)
                .map_err(|error| Stop::Failed(format!("{}: {error}", folder.display())))?;
            Ok(folder)
        })
        .collect()
}

impl Bench for Tabs {
    bench_runner::bench_identity! {
        default_output: OUTPUT,
        programs: &[EDITOR],
    }

    fn settings(&mut self, _root: &Path, _trial: bool) -> Result<Value, Stop> {
        let settings = Settings {
            tabs: whole_setting(
                "T3DD_EDITEUR_PROJETS_EN_ONGLETS_TABS",
                TABS_DEFAULT,
                TABS_LEAST,
            )?,
            returns: whole_setting(
                "T3DD_EDITEUR_PROJETS_EN_ONGLETS_RETURNS",
                RETURNS_DEFAULT,
                RETURNS_LEAST,
            )?,
            returns_s: whole_setting(
                "T3DD_EDITEUR_PROJETS_EN_ONGLETS_RETURNS_S",
                RETURNS_S_DEFAULT,
                SECONDS_LEAST,
            )?,
            settle_s: whole_setting(
                "T3DD_EDITEUR_PROJETS_EN_ONGLETS_SETTLE_S",
                SETTLE_S_DEFAULT,
                SECONDS_LEAST,
            )?,
            images_s: whole_setting(
                "T3DD_EDITEUR_PROJETS_EN_ONGLETS_IMAGES_S",
                IMAGES_S_DEFAULT,
                SECONDS_LEAST,
            )?,
            spin_milliradians: whole_setting(
                "T3DD_EDITEUR_PROJETS_EN_ONGLETS_SPIN_MILLIRADIANS",
                SPIN_MILLIRADIANS_DEFAULT,
                SPIN_MILLIRADIANS_LEAST,
            )?,
        };
        self.settings = Some(settings);
        Ok(json!({
            "tabs": settings.tabs,
            "returns": settings.returns,
            "returns_s": settings.returns_s,
            "settle_s": settings.settle_s,
            "images_s": settings.images_s,
            "spin_milliradians": settings.spin_milliradians,
        }))
    }

    fn build(&mut self, context: &Context) -> Result<(), Stop> {
        self.editor = Some(build_editor(context)?);
        Ok(())
    }

    fn run(&mut self, context: &Context) -> Result<Value, Stop> {
        let settings = *bench_runner::read_before(&self.settings, bench_runner::THE_SETTINGS)?;
        let editor = bench_runner::read_before(&self.editor, editor_run::THE_EDITOR_BUILD)?;
        let settle_ms = settings.settle_s as f64 * MILLI;
        let mut tabs = Vec::new();
        for folder in projects(context, settings.tabs)? {
            tabs.extend(["--tab".to_owned(), folder.display().to_string()]);
        }
        let seconds = |seconds: u64| vec!["--seconds".to_owned(), seconds.to_string()];
        let returns = |returns: u64| vec!["--returns".to_owned(), returns.to_string()];
        let spin = vec![
            "--spin".to_owned(),
            (settings.spin_milliradians as f64 / MILLI).to_string(),
        ];
        let images_s = settings.settle_s + settings.images_s;
        // The same arguments but the tabs: what the person keeps is read by none of the three.
        let one = [seconds(images_s), spin.clone(), returns(0)].concat();
        let several = [
            seconds(images_s),
            spin,
            tabs.clone(),
            returns(BACK_TO_THE_FIRST),
        ]
        .concat();
        let back = [seconds(settings.returns_s), tabs, returns(settings.returns)].concat();
        let mut launches = serde_json::Map::new();
        for (name, args) in [
            ("one_project", one),
            ("projects_in_tabs", several),
            ("returns", back),
        ] {
            let journal = context.raw.join(format!("{name}.txt"));
            let before = context.machine.conditions();
            let run = launch(editor, &args, &journal, &mut |_| Ok(()))?;
            let after = context.machine.conditions();
            let failed = |why: String| Stop::Failed(format!("{name}: {why}"));
            if let Some(lost) = losses(&run.journal) {
                return Err(failed(format!(
                    "the journal lost what the figures are read from: {lost}"
                )));
            }
            let figures = if name == "returns" {
                returns_figures(&run.journal, settings.tabs, settings.returns)
            } else {
                images_figures(&run, settle_ms)
            }
            .map_err(failed)?;
            launches.insert(
                name.to_owned(),
                json!({
                    "figures": figures,
                    "end_lines": run.stdout,
                    "machine_not_at_rest": context.not_at_rest_around(bench_runner::THE_LAUNCH, &before, &after),
                }),
            );
        }
        Ok(json!({
            "build": { "replay": editor.replay, "cpu_level": editor.cpu.level },
            "launches": launches,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const JOURNAL: &str = "     100.0 tab: opened in 50.000 ms, 2 open, 1000 bytes counted
     110.0 main: image by asked, 3.2 ms, handed over at 0.110000 s, 400 bytes sent in 2 rectangles
     200.0 tab: back in 40.500 ms, 2 open, 1100 bytes counted
     300.0 tab: back in 60.000 ms, 2 open, 1100 bytes counted
     320.0 main: image by asked, 3.0 ms, handed over at 0.320000 s, 400 bytes sent in the whole image
";

    /// The returns are read from their facts, each to its own first image. Fault posed: the first image
    /// of the next tab taken for that of a tab without one, an opening counted as a return.
    #[test]
    fn the_returns_are_read_from_the_journal_each_with_its_first_image() {
        let figures = returns_figures(JOURNAL, 1, 2).unwrap_or_else(|why| panic!("{why}"));
        assert_eq!(figures["return_ms"]["count"], 2);
        assert_eq!(figures["return_ms"]["largest"], 60.0);
        let first = &figures["return_to_first_image_ms"];
        assert_eq!(
            (&first["count"], &first["median"]),
            (&json!(1), &json!(80.0))
        );
        assert_eq!(figures["memory_as_projects_open"][0]["bytes_counted"], 1000);
        assert!(
            returns_figures(JOURNAL, 1, 3).is_err_and(|why| why.contains("2 returns of 3")),
            "returns not made before the end are no figure"
        );
    }

    /// Images are not measured while the tabs still open. Fault posed: the last tab served after the
    /// time left out, its images counted.
    #[test]
    fn images_are_measured_once_every_tab_is_served() {
        assert!(settled(JOURNAL, 250.0).is_err_and(|why| why.contains("SETTLE_S")));
        assert!(settled(JOURNAL, 330.0).is_err_and(|why| why.contains("no image")));
    }
}
