//! The settings every bench of two builds reads the same way: the head, which a run must name;
//! the reference, the merge base of the head and the mainline by default; the bench's commit, read
//! again under the machine's lock; the least lots and launches that let a 99th percentile be read.

use serde_json::{Value, json};
use std::path::Path;

use super::Frame;
use crate::{Stop, git, setting_text};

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
    /// The bench's own folder in the work folder.
    pub work: crate::Resolved,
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
/// the mainline named, else `default_mainline`; the reference named, else the merge base of the
/// head and the mainline, the last commit of it the head took.
pub fn revisions(
    frame: &Frame,
    root: &Path,
    default_mainline: &str,
) -> Result<(Revision, Revision, String), Stop> {
    frame.check_crates()?;
    let head_named = setting_text(frame.head)?.ok_or_else(|| {
        Stop::Usage(format!(
            "{} must name the revision of the build under test (a branch or a commit)",
            frame.head
        ))
    })?;
    let head = revision(frame, root, frame.head, &head_named)?;
    let mainline = setting_text(frame.mainline)?.unwrap_or_else(|| default_mainline.to_owned());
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
pub fn bench_commit(root: &Path) -> Result<String, Stop> {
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
/// more busy threads — the parts and the thread of the measured program — than `units`, the units
/// the system lets this process run on: the plan shares equal bands in as many blocks as parts
/// only when they divide them, and a thread that waits for a core measures the system (DEC-148:
/// the units read, never assumed). Each count is given with the variable that sets it. The
/// measured program checks the units again on the topology it reads at each launch.
pub fn parts_fit(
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

/// Fixed (structure): the least a count of lots or of launches is read with before
/// [`enough_for_a_tail`], which checks it with its true bound, refusing a lesser one once.
pub const CHECKED_BY_THE_TAIL: u64 = 0;
/// Fixed (structure): the least lots and launches of a trial: one of each proves the bench runs.
const LEAST_IN_A_TRIAL: u64 = 1;

/// Refuses, in a measure of `frame`, fewer lots kept in a launch than `least_lots` or fewer
/// launches of each build than `least_executions`: under them, the 99th percentile of a launch,
/// or the spread of those percentiles from one launch to the next, is not read. A trial, which
/// decides nothing, is refused only under one lot or one launch. The one check of both counts,
/// with its true bound: never a first refusal at a lesser one.
pub fn enough_for_a_tail(
    frame: &Frame,
    (lots, executions): (u64, u64),
    (least_lots, least_executions): (u64, u64),
    trial: bool,
) -> Result<(), Stop> {
    // A trial lowers both to one lot and one launch: it proves the bench runs. The reason says
    // the measure's least, whatever the bound in force.
    let measure_executions = least_executions;
    let (least_lots, least_executions, what) = if trial {
        (LEAST_IN_A_TRIAL, LEAST_IN_A_TRIAL, "a trial")
    } else {
        (least_lots, least_executions, "a measure")
    };
    if lots < least_lots {
        return Err(Stop::Usage(format!(
            "{} must be at least {least_lots} in {what}, not {lots}: the 99th percentile of a \
             launch of a measure needs a lot past it",
            frame.lots
        )));
    }
    if executions < least_executions {
        return Err(Stop::Usage(format!(
            "{} must be at least {least_executions} in {what}, not {executions}: the quartiles \
             of the 99th percentiles of the launches of a measure need {measure_executions} of \
             them",
            frame.executions
        )));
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
        let fit = |bands, parts, units| parts_fit(("B", bands), ("P", parts), units);
        assert!(fit(64, 8, 12).is_ok());
        assert!(matches!(fit(64, 7, 12), Err(Stop::Usage(_))));
        assert!(matches!(fit(64, 0, 12), Err(Stop::Usage(_))));
        assert!(matches!(fit(64, 8, 8), Err(Stop::Usage(_))));
        assert!(fit(64, 8, 9).is_ok());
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
