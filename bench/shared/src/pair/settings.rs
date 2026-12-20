//! The settings every bench of two builds reads the same way: the head, which a run must name;
//! the reference, the merge base of the head and the mainline by default; the bench's commit, read
//! again under the machine's lock; the least lots and launches that let a 99th percentile be read.

use serde_json::{Value, json};
use std::path::Path;

use super::{Control, Frame};
use crate::{Stop, bench_folder, git, setting_text, whole_setting};

/// Setting default (bench.*.mainline): the mainline of every bench of two builds, the branch the
/// lots of the engine start from and merge into. The reference is the last commit of it the head
/// took (their merge base).
pub const DEFAULT_MAINLINE: &str = "develop";
/// Setting default (bench.*.executions): the launches of each build of every bench of two
/// builds, 10, the same number for both, in turn; the median of several runs (rule
/// of measure 5).
pub const DEFAULT_EXECUTIONS: u64 = 10;
/// Setting bound (bench.*.lots): the lots kept in a launch of every bench of two builds, 100 lots kept at least
/// in a launch of a measure, a bound of structure: the 99th percentile is read in each launch, and
/// a lot at least must lie past it.
pub(crate) const LEAST_LOTS: u64 = crate::LEAST_P99_SAMPLES;
/// Setting bound (bench.*.executions): the launches of each build of every bench of two builds, four launches at least
/// of each build in a measure, a bound of structure: the 99th percentiles of the launches are
/// compared by their median and their interquartile range, whose quartiles fall between distinct
/// values only from four of them.
pub(crate) const LEAST_EXECUTIONS: u64 = 4;
/// Setting bound (bench.*.warmup_lots): the lots of warm-up of every bench of two builds, one lot at least set aside in
/// a measure; none in a trial.
pub(crate) const LEAST_WARMUP_LOTS: u64 = 1;
/// Setting bound (bench.*.bands): the bands of an image of a bench of `t3dd_gpu`, one band at least.
pub const LEAST_BANDS: u64 = 1;
/// Setting bound (bench.*.parts): the parts an image of a bench of `t3dd_gpu` is encoded in, one part at least.
pub const LEAST_PARTS: u64 = 1;
/// Setting bound (bench.*.images): the images of a lot of a bench of `t3dd_gpu`, one image at least in a lot.
pub const LEAST_IMAGES: u64 = 1;
/// Setting bound (bench.*.wait_limit_ms): the most a wait of a bench of `t3dd_gpu` lasts, one millisecond at least.
pub const LEAST_WAIT_LIMIT_MS: u64 = 1;

/// The part of the name of the result file of a control « A against A » (the two builds hold the
/// same crates, every crate of the frame): never the published name, which its measure takes.
const CONTROL_PART: &str = "control";

/// What a run of a pair is built from: the bench's commit, the tree of both copies and the commit
/// a control must have run at; the head and the reference; the bench's own folder in the work
/// folder, resolved and outside the repository.
#[derive(Clone, Debug)]
pub struct Session {
    /// The bench's commit.
    pub bench_commit: String,
    /// The head.
    pub head: Revision,
    /// The reference.
    pub reference: Revision,
    /// The branch the reference is read from.
    pub mainline: String,
    /// The bench's own folder in the work folder.
    pub work: crate::Resolved,
}

impl Session {
    /// The session of a run of `frame`: the head, the reference and the mainline (`revisions`),
    /// the bench's own folder in the folder `frame.work` gives (`crate::bench_folder`), and the
    /// bench's commit, read in that order.
    pub fn open(frame: &Frame, root: &Path) -> Result<Self, Stop> {
        let (head, reference, mainline) = revisions(frame, root)?;
        let work = bench_folder(root, frame.work, frame.bench)?;
        let bench_commit = bench_commit(root)?;
        Ok(Self {
            bench_commit,
            head,
            reference,
            mainline,
            work,
        })
    }

    /// Whether the two builds hold the same crates: a control « A against A ».
    pub fn same_crate(&self) -> bool {
        self.head.tree == self.reference.tree
    }

    /// The settings of the session by their variable, as in force, first of every setting of the
    /// bench by its variable: the head, the reference, the mainline, the work folder and the
    /// control's file named (`control_named`); the bench adds its own after them.
    pub fn by_variable(&self, frame: &Frame, control_named: Option<&str>) -> Value {
        json!({
            frame.head: self.head.commit,
            frame.reference: self.reference.commit,
            frame.mainline: self.mainline,
            frame.work: self.work.folder.display().to_string(),
            frame.control: control_named,
        })
    }

    /// The control of this run of `frame` (`of_the_run`): this run when its two
    /// builds hold the same crates, else the file `control_named` read and judged against the
    /// settings `by_variable`.
    pub fn control(
        &self,
        frame: &Frame,
        control_named: Option<&str>,
        by_variable: &Value,
    ) -> Result<Control, Stop> {
        super::control::of_the_run(
            frame,
            self.same_crate(),
            control_named,
            &self.bench_commit,
            by_variable,
        )
    }

    /// The settings of a run as its result writes them first: the head, the reference, the
    /// mainline, whether the two builds hold the same crates, the control, every setting by its
    /// variable (`by_variable`), the variable of the work folder and the launches of each build;
    /// the bench adds its own after them.
    pub fn written(
        &self,
        frame: &Frame,
        control: &Control,
        by_variable: &Value,
        executions: u64,
    ) -> Value {
        json!({
            "head": self.head.written(frame),
            "reference": self.reference.written(frame),
            "mainline": self.mainline,
            "same_crate_both_sides": self.same_crate(),
            "control": control.named(),
            "settings_by_variable": by_variable,
            "work_folder": frame.work,
            "executions_per_build": executions,
        })
    }
}

/// The counts of a run of a bench of two builds: the lots kept in a launch, the lots of warm-up
/// set aside and the launches of each build; with the bench's defaults of the first two, so that
/// the three are written by their variable, in the settings of the measured program, in the
/// defaults and in the name of a variant by these counts alone, the same way for every bench.
#[derive(Clone, Copy, Debug)]
pub struct Counts {
    /// The lots kept in a launch, for each path.
    pub lots: u64,
    /// The lots played first and set aside.
    pub warmup_lots: u64,
    /// The launches of each build.
    pub executions: u64,
    /// The bench's default of the lots kept in a launch.
    default_lots: u64,
    /// The bench's default of the lots of warm-up.
    default_warmup_lots: u64,
}

impl Counts {
    /// The counts of a run of `frame`, their defaults when unset (`default_lots`,
    /// `default_warmup_lots`, and [`DEFAULT_EXECUTIONS`], the launches of each build), read in that
    /// order: the lots and the launches bounded by `enough_for_a_tail` alone, with their true
    /// bound; a lot of warm-up at least in a measure, none needed in a trial.
    pub fn read(
        frame: &Frame,
        (default_lots, default_warmup_lots): (u64, u64),
        trial: bool,
    ) -> Result<Self, Stop> {
        let lots = whole_setting(frame.lots, default_lots, CHECKED_BY_THE_TAIL)?;
        let warmup_least = if trial { 0 } else { LEAST_WARMUP_LOTS };
        let warmup_lots = whole_setting(frame.warmup_lots, default_warmup_lots, warmup_least)?;
        let executions = whole_setting(frame.executions, DEFAULT_EXECUTIONS, CHECKED_BY_THE_TAIL)?;
        enough_for_a_tail(frame, (lots, executions), trial)?;
        Ok(Self {
            lots,
            warmup_lots,
            executions,
            default_lots,
            default_warmup_lots,
        })
    }

    /// The three counts as [`differing`] reads them, each `(name, value, default)`: `lots`,
    /// `warmup`, `executions`, in that order.
    pub fn differing(&self) -> [(&'static str, u64, u64); COUNTS] {
        [
            (LOTS_KEY, self.lots, self.default_lots),
            ("warmup", self.warmup_lots, self.default_warmup_lots),
            (EXECUTIONS_KEY, self.executions, DEFAULT_EXECUTIONS),
        ]
    }

    /// Adds the three counts to `by_variable`, each under its variable of `frame`, after what it
    /// holds.
    pub fn write_by_variable(&self, frame: &Frame, by_variable: &mut Value) {
        by_variable[frame.lots] = json!(self.lots);
        by_variable[frame.warmup_lots] = json!(self.warmup_lots);
        by_variable[frame.executions] = json!(self.executions);
    }

    /// Adds the lots and the lots of warm-up to `params`, the settings of the measured program,
    /// after what it holds: `lots`, `warmup_lots`, which the program reads back by [`read_lots`].
    pub fn write_params(&self, params: &mut Value) {
        params[LOTS_KEY] = json!(self.lots);
        params[WARMUP_LOTS_KEY] = json!(self.warmup_lots);
    }

    /// Adds the defaults of the three counts to `defaults`, after what it holds: `lots`,
    /// `warmup_lots`, `executions`.
    pub fn write_defaults(&self, defaults: &mut Value) {
        defaults[LOTS_KEY] = json!(self.default_lots);
        defaults[WARMUP_LOTS_KEY] = json!(self.default_warmup_lots);
        defaults[EXECUTIONS_KEY] = json!(DEFAULT_EXECUTIONS);
    }
}

/// Fixed (structure): the counts of a run: the lots kept, the lots of warm-up, the launches.
const COUNTS: usize = 3;
/// Fixed (format): the key of the lots kept in the settings of a measured program and in the
/// defaults of a result.
const LOTS_KEY: &str = "lots";
/// Fixed (format): the key of the lots of warm-up, the same way.
const WARMUP_LOTS_KEY: &str = "warmup_lots";
/// Fixed (format): the name of the launches in the defaults of a result and among the counts
/// that differ from them.
const EXECUTIONS_KEY: &str = "executions";

/// The lots kept and the lots of warm-up a measured program reads from its settings `params`, in
/// that order, as [`Counts::write_params`] writes them: the one reading of them for every measured
/// program of a bench of two builds.
///
/// # Errors
///
/// A count absent from `params`, or not a whole number.
pub fn read_lots(params: &crate::ParamsReader) -> Result<(u64, u64), String> {
    Ok((params.whole(LOTS_KEY)?, params.whole(WARMUP_LOTS_KEY)?))
}

/// A revision named, and the commit it is.
#[derive(Clone, Debug)]
pub struct Revision {
    /// As given, or as the default rule found it.
    pub named: String,
    /// The commit.
    pub commit: String,
    /// The tree of each crate measured at that commit, in the order of the frame.
    pub tree: Vec<String>,
}

impl Revision {
    /// As the settings of a result write it: each tree under the name of its crate of `frame`
    /// (`t3dd_tasks_tree`).
    pub fn written(&self, frame: &Frame) -> Value {
        let mut written = json!({ "named": self.named, "commit": self.commit });
        for (name, tree) in frame.crate_names().zip(&self.tree) {
            written[format!("{name}_tree")] = json!(tree);
        }
        written
    }
}

/// The reading of a revision for the setting `name`: the commit, and the tree of each crate of
/// `frame` there; refused when one is not in this repository.
fn revision(frame: &Frame, root: &Path, name: &str, named: &str) -> Result<Revision, Stop> {
    let commit = git(
        root,
        &["rev-parse", "--verify", &format!("{named}^{{commit}}")],
    )
    .map_err(|e| Stop::Usage(format!("{name}: '{named}' is not a commit here: {e}")))?;
    let tree = frame
        .crates
        .iter()
        .map(|dir| {
            git(root, &["rev-parse", "--verify", &format!("{commit}:{dir}")])
                .map_err(|e| Stop::Usage(format!("{name}: '{named}' has no {dir}: {e}")))
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Revision {
        named: named.to_owned(),
        commit,
        tree,
    })
}

/// The head, the reference and the mainline of a run of `frame`: the head named (no default);
/// the mainline named, else [`DEFAULT_MAINLINE`]; the reference named, else the merge base of the
/// head and the mainline, the last commit of it the head took.
fn revisions(frame: &Frame, root: &Path) -> Result<(Revision, Revision, String), Stop> {
    frame.check_crates()?;
    let head_named = setting_text(frame.head)?.ok_or_else(|| {
        Stop::Usage(format!(
            "{} must name the revision of the build under test (a branch or a commit)",
            frame.head
        ))
    })?;
    let head = revision(frame, root, frame.head, &head_named)?;
    let mainline = setting_text(frame.mainline)?.unwrap_or_else(|| DEFAULT_MAINLINE.to_owned());
    let reference = match setting_text(frame.reference)? {
        Some(named) => revision(frame, root, frame.reference, &named)?,
        None => {
            let base = git(root, &["merge-base", &head.commit, &mainline]).map_err(|e| {
                Stop::Usage(format!(
                    "{} unset, and no merge base of {head_named} and {} '{mainline}': {e}",
                    frame.reference, frame.mainline
                ))
            })?;
            let mut found = revision(frame, root, frame.reference, &base)?;
            found.named = format!("the merge base of {head_named} and {mainline}");
            found
        }
    };
    Ok((head, reference, mainline))
}

/// What the result file of a run adds to the published name of its bench (or of its part): the
/// paths played (`chosen`, joined by `+`), when not all of them (`all`); then each setting that
/// differs from its default, as [`differing`] names it (`differing`: those that change the figures
/// and the counts of a run); then `CONTROL_PART` for a control (`same_crate`), so that neither
/// another measure nor the control of a session takes the published name.
pub fn variant_parts(
    all: bool,
    chosen: &[String],
    differing: &[String],
    same_crate: bool,
) -> Vec<String> {
    let mut out = Vec::new();
    if !all {
        out.push(chosen.join("+"));
    }
    out.extend(differing.iter().cloned());
    if same_crate {
        out.push(CONTROL_PART.to_owned());
    }
    out
}

/// The settings of a run that differ from their defaults, each `(name, value, default)`, as the
/// name of a result writes them (`lots100`): those that change what the figures measure, and the
/// counts of a run (the lots kept in a launch, the lots of warm-up, the launches of each build),
/// which change their precision only, but a measure at other counts never takes the published name
/// all the same.
pub fn differing(settings: &[(&str, u64, u64)]) -> Vec<String> {
    settings
        .iter()
        .filter(|(_, value, default)| value != default)
        .map(|(name, value, _)| format!("{name}{value}"))
        .collect()
}

/// The commit of the repository at `root` now: the bench's commit.
pub(crate) fn bench_commit(root: &Path) -> Result<String, Stop> {
    git(root, &["rev-parse", "--verify", "HEAD^{commit}"])
        .map_err(|e| Stop::Failed(format!("the bench's commit: {e}")))
}

/// Stops the bench when its commit read again after the machine's lock, `now`, is not the one
/// read with the settings, `at_start`: the copies are made of `at_start`, the result's envelope
/// writes the commit of the lock, and a control is judged on it; the two must be one.
pub(crate) fn still_the_bench_commit(at_start: &str, now: &str) -> Result<(), Stop> {
    if at_start == now {
        return Ok(());
    }
    Err(Stop::Failed(format!(
        "the bench's commit changed between its settings ({at_start}) and the machine's lock \
         ({now}): no commit in the measured tree during a session; run it again"
    )))
}

/// Fixed (structure): the thread of a measured program, attached to its scheduler beside the
/// parts of an image, busy while they run: the one count of it, read by the command
/// ([`parts_fit`]) and by the measured programs of `t3dd_gpu` (`bench/timed-gpu`).
pub const PROGRAM_THREADS: u64 = 1;

/// Refuses, for a bench whose image is shared in parts, parts that do not divide the bands, or
/// more busy threads — the parts and the thread of the measured program — than the units the
/// system lets this process run on ([`units`], read here; the check of the units passed over when
/// the system does not say them): the plan shares equal bands in as many blocks as parts only when
/// they divide them, and a thread that waits for a core measures the system (DEC-148: the units
/// read, never assumed). Each count is given with the variable that sets it. The measured program
/// checks the units again on the topology it reads at each launch.
pub fn parts_fit(bands: (&str, u64), parts: (&str, u64)) -> Result<(), Stop> {
    parts_fit_in(bands, parts, units().unwrap_or(u64::MAX))
}

/// [`parts_fit`] on `units` units.
fn parts_fit_in(
    (bands_name, bands): (&str, u64),
    (parts_name, parts): (&str, u64),
    units: u64,
) -> Result<(), Stop> {
    if parts == 0 || !bands.is_multiple_of(parts) {
        return Err(Stop::Usage(format!(
            "{parts_name} ({parts}) must divide {bands_name} ({bands}): the plan shares equal \
             bands in as many blocks as parts only then, which each image of the bench checks"
        )));
    }
    let busy = parts.saturating_add(PROGRAM_THREADS);
    if busy > units {
        return Err(Stop::Usage(format!(
            "{parts_name} ({parts}): {busy} busy threads (the parts and the thread of the \
             measured program) on a machine that lets this process run on {units} units; lower it"
        )));
    }
    Ok(())
}

/// The units the system lets this process run on, when it says them; `None` otherwise, the
/// check at the start then passed over.
pub fn units() -> Option<u64> {
    std::thread::available_parallelism()
        .ok()
        .map(|n| u64::try_from(n.get()).unwrap_or(u64::MAX))
}

/// [`units`], one when the system does not say them: the threads a bench takes when it is asked to
/// read them on the machine.
pub fn units_or_one() -> u64 {
    units().unwrap_or(1)
}

/// Fixed (structure): the least a count of lots or of launches is read with before
/// [`enough_for_a_tail`], which checks it with its true bound, refusing a lesser one once.
const CHECKED_BY_THE_TAIL: u64 = 0;

/// Refuses, in a measure of `frame`, fewer lots kept in a launch than [`LEAST_LOTS`] or fewer
/// launches of each build than [`LEAST_EXECUTIONS`]: under them, the 99th percentile of a launch,
/// or the spread of those percentiles from one launch to the next, is not read. A trial, which
/// decides nothing, is refused only under one lot or one launch. The one check of both counts,
/// with its true bound: never a first refusal at a lesser one.
fn enough_for_a_tail(
    frame: &Frame,
    (lots, executions): (u64, u64),
    trial: bool,
) -> Result<(), Stop> {
    // A trial lowers both to one lot and one launch: it proves the bench runs.
    let least_lots = crate::least_in(trial, LEAST_LOTS);
    let least_executions = crate::least_in(trial, LEAST_EXECUTIONS);
    // Each refused for its own reason: a trial reads no tail, it plays something.
    let refused = |name: &str, count: u64, least: u64, why: &str| {
        let (what, why) = if trial {
            ("a trial", "a trial plays one at least")
        } else {
            ("a measure", why)
        };
        Err(Stop::Usage(format!(
            "{name} must be at least {least} in {what}, not {count}: {why}"
        )))
    };
    if lots < least_lots {
        let why = "the 99th percentile of a launch needs a lot past it";
        return refused(frame.lots, lots, least_lots, why);
    }
    if executions < least_executions {
        let why = format!(
            "the quartiles of the 99th percentiles of the launches need {LEAST_EXECUTIONS} of them"
        );
        return refused(frame.executions, executions, least_executions, &why);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_setting_off_its_default_names_the_variant() {
        assert_eq!(
            differing(&[("parts", 4, 8), ("lots", 500, 500)]),
            vec!["parts4".to_owned()]
        );
    }

    #[test]
    fn a_variant_never_takes_the_published_name() {
        let all = vec!["a".to_owned(), "b".to_owned()];
        assert!(variant_parts(true, &all, &[], false).is_empty());
        assert_eq!(
            variant_parts(false, &["a".to_owned()], &["parts4".to_owned()], false),
            vec!["a".to_owned(), "parts4".to_owned()]
        );
        assert_eq!(
            variant_parts(true, &all, &[], true),
            vec![CONTROL_PART.to_owned()]
        );
    }

    /// Parts that do not divide the bands, none, or more busy threads than units are refused.
    #[test]
    fn parts_that_do_not_fit_are_refused() {
        let fit = |bands, parts, units| parts_fit_in(("B", bands), ("P", parts), units);
        assert!(fit(64, 8, 12).is_ok());
        assert!(matches!(fit(64, 7, 12), Err(Stop::Usage(_))));
        assert!(matches!(fit(64, 0, 12), Err(Stop::Usage(_))));
        assert!(matches!(fit(64, 8, 8), Err(Stop::Usage(_))));
        assert!(fit(64, 8, 9).is_ok());
    }

    /// Under 100 lots kept in a launch or 4 launches of each build, a measure is refused at the
    /// start: its tail would not be read; a trial is not. Zero is refused once, by the true bound.
    #[test]
    fn too_few_lots_or_launches_for_a_tail_are_refused() {
        let frame = &super::super::tests::FRAME;
        let tail = |lots, executions, trial| enough_for_a_tail(frame, (lots, executions), trial);
        assert!(tail(100, 4, false).is_ok());
        assert!(matches!(tail(99, 4, false), Err(Stop::Usage(_))));
        assert!(matches!(tail(100, 3, false), Err(Stop::Usage(_))));
        assert!(tail(1, 1, true).is_ok());
        let said = |lots, executions, trial| match tail(lots, executions, trial) {
            Err(Stop::Usage(message)) => message,
            _ => String::new(),
        };
        assert!(said(0, 4, false).contains("at least 100 in a measure, not 0"));
        assert!(said(100, 0, false).contains("at least 4 in a measure, not 0"));
        assert!(said(0, 1, true).contains("at least 1 in a trial, not 0"));
        assert!(said(1, 0, true).contains("at least 1 in a trial, not 0"));
        // A trial reads no percentile: its refusal does not give the reason of a measure.
        assert!(said(0, 4, false).contains("99th percentile"));
        for trial in [said(0, 1, true), said(1, 0, true)] {
            assert!(!trial.contains("percentile"), "{trial}");
        }
    }

    /// A commit in the measured tree between the settings and the lock stops the bench.
    #[test]
    fn a_bench_commit_that_moved_before_the_lock_stops_the_bench() {
        assert!(still_the_bench_commit("a", "a").is_ok());
        assert!(matches!(
            still_the_bench_commit("a", "b"),
            Err(Stop::Failed(_))
        ));
    }
}
