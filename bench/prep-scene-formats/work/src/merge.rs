//! Q-SC5: merging by git. For each trial, a base scene and two authors who each add objects and
//! change one field of objects disjoint from the other's; the three files written in each
//! layout, then `git merge-file -p`; trials in conflict and conflict blocks counted. Then two
//! authors who change two neighbouring fields of the same block.

use crate::data::{self, Id, Ids, Object, Rng, Scene, Tree};
use crate::events::{self, Form};
use crate::fields;
use crate::floats::StdDebug;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::Command;

/// The order of the objects in the file.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Order {
    ById,
    Hierarchy,
    Creation,
}

const ORDERS: [(&str, Order); 3] = [
    ("a-by-id", Order::ById),
    ("b-hierarchy", Order::Hierarchy),
    ("c-creation", Order::Creation),
];
const SIBLINGS: [(&str, data::Siblings); 2] = [
    ("d-order-key", data::Siblings::Key),
    ("e-children-list", data::Siblings::List),
];
/// The fields an author changes, one per changed object, drawn among these.
const CHANGED_FIELDS: [&str; 4] = [fields::NAME, "position", "rotation", "scale"];
/// The z of a two-sided 95 % interval.
const Z95: f64 = 1.959_963_984_540_054;

pub struct Params {
    pub trials: usize,
    pub base_objects: usize,
    pub added: usize,
    pub changed: usize,
    pub seed: u64,
    pub scratch: PathBuf,
    pub git: String,
    pub threads: usize,
}

/// The room a scene file takes per object, about (the writer grows it past this).
const BYTES_PER_OBJECT: usize = 700;

/// A scene ready to be written in every layout: its tree and its three orders, made once.
struct Laid<'a> {
    scene: &'a Scene,
    tree: Tree,
    by_id: Vec<usize>,
    hierarchy: Vec<usize>,
    creation: Vec<usize>,
}

impl<'a> Laid<'a> {
    fn new(scene: &'a Scene) -> Self {
        let tree = Tree::of(scene);
        Laid {
            scene,
            by_id: scene.by_id(),
            hierarchy: tree.hierarchy_order(scene),
            creation: (0..scene.objects.len()).collect(),
            tree,
        }
    }

    fn text(&self, order: Order, siblings: data::Siblings) -> String {
        let indices = match order {
            Order::ById => &self.by_id,
            Order::Hierarchy => &self.hierarchy,
            Order::Creation => &self.creation,
        };
        let list = (siblings == data::Siblings::List).then_some(&self.tree);
        toml_text(self.scene, indices, list)
    }
}

/// The TOML file of `scene`, objects in `indices`, the children listed in their parent when a
/// tree is given.
fn toml_text(scene: &Scene, indices: &[usize], list: Option<&Tree>) -> String {
    let mut out = String::with_capacity(scene.objects.len() * BYTES_PER_OBJECT);
    data::write_toml(scene, indices, list, &mut StdDebug, &mut out);
    out
}

/// The configuration files git reads, set aside for every merge: the system's and the user's
/// (an option there, `merge.conflictStyle` for one, would change what is counted).
const GIT_NO_SYSTEM_CONFIG: (&str, &str) = ("GIT_CONFIG_NOSYSTEM", "1");
const GIT_NO_USER_CONFIG: (&str, &str) = ("GIT_CONFIG_GLOBAL", "/dev/null");
/// The variable of the folders above which git looks for no repository.
const GIT_CEILING: &str = "GIT_CEILING_DIRECTORIES";

fn change(object: &mut Object, field: &str, rng: &mut Rng) {
    let (position, rotation, scale) = data::placement(rng);
    match field {
        fields::NAME => object.name = data::name(rng),
        "position" => object.position = position,
        "rotation" => object.rotation = rotation,
        _ => object.scale = scale,
    }
}

/// An author's additions to `base`: new objects of a fresh session, each under a parent drawn
/// among the base objects, its order key placed among the parent's children.
fn additions(base: &Scene, tree: &Tree, count: usize, rng: &mut Rng) -> Vec<Object> {
    let mut ids = Ids::new(rng, 1);
    let parents: Vec<Id> = base.objects.iter().map(|o| o.id).collect();
    let mut added: Vec<Object> = Vec::with_capacity(count);
    for _ in 0..count {
        let mut object = data::object(rng, &mut ids, 0, &parents);
        let siblings: Vec<&str> = match object.parent {
            Some(p) => tree.children.get(&p).map_or(Vec::new(), |list| {
                list.iter()
                    .map(|&i| base.objects[i].order.as_str())
                    .collect()
            }),
            None => tree
                .roots
                .iter()
                .map(|&i| base.objects[i].order.as_str())
                .collect(),
        };
        let at = rng.below(siblings.len() + 1);
        let low = if at == 0 { "" } else { siblings[at - 1] };
        object.order = data::key_between(low, siblings.get(at).copied());
        added.push(object);
    }
    added
}

struct Outcome {
    status: i32,
    conflicts: usize,
    merged: String,
}

/// A `git` command that merges in `dir` by what it is given alone: none of the variables that
/// point git elsewhere or add to its configuration, the configuration files of the system and of
/// the user set aside, and no repository looked for above `dir` (its own configuration would be
/// read).
fn git_alone(git: &str, dir: &Path) -> Result<Command, String> {
    // Canonical: git compares it with the folder the system gives it.
    let dir = dir
        .canonicalize()
        .map_err(bench_runner::io_failed_on(dir))?;
    let mut command = Command::new(git);
    for variable in bench_runner::GIT_REDIRECTING_VARIABLES {
        command.env_remove(variable);
    }
    command
        .env(GIT_NO_SYSTEM_CONFIG.0, GIT_NO_SYSTEM_CONFIG.1)
        .env(GIT_NO_USER_CONFIG.0, GIT_NO_USER_CONFIG.1)
        .env(GIT_CEILING, dir.parent().unwrap_or(&dir))
        .current_dir(&dir);
    Ok(command)
}

fn merge_file(
    git: &str,
    dir: &Path,
    ours: &str,
    base: &str,
    theirs: &str,
) -> Result<Outcome, String> {
    for (name, text) in [
        ("ours.toml", ours),
        ("base.toml", base),
        ("theirs.toml", theirs),
    ] {
        std::fs::write(dir.join(name), text).map_err(|e| format!("{name}: {e}"))?;
    }
    let output = git_alone(git, dir)?
        .args([
            "merge-file",
            "-p",
            "-L",
            "ours",
            "-L",
            fields::BASE,
            "-L",
            "theirs",
        ])
        .args(["ours.toml", "base.toml", "theirs.toml"])
        .output()
        .map_err(|e| format!("{git}: {e}"))?;
    // The status is the number of conflicts (at most 127); negative, or a signal, is a failure.
    let status = output.status.code().unwrap_or(-1);
    if !(0..=127).contains(&status) {
        return Err(format!(
            "git merge-file failed ({}): {}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    let merged = String::from_utf8(output.stdout).map_err(|e| e.to_string())?;
    let conflicts = merged.lines().filter(|l| l.starts_with("<<<<<<<")).count();
    Ok(Outcome {
        status,
        conflicts,
        merged,
    })
}

/// Counts of one layout over the trials.
#[derive(Default)]
struct Tally {
    trials: u64,
    in_conflict: u64,
    conflict_blocks: u64,
    clean_and_exact: u64,
    clean_not_exact: u64,
    clean_not_valid: u64,
}

impl Tally {
    fn add(&mut self, outcome: &Outcome, expected: &[String], objects: u64) {
        self.trials += 1;
        if outcome.status > 0 || outcome.conflicts > 0 {
            self.in_conflict += 1;
            self.conflict_blocks += outcome.conflicts as u64;
            return;
        }
        let read = events::read_whole(&outcome.merged, Form::Direct);
        if read.errors > 0 || read.objects != objects {
            self.clean_not_valid += 1;
        } else if expected.contains(&outcome.merged) {
            self.clean_and_exact += 1;
        } else {
            self.clean_not_exact += 1;
        }
    }

    fn absorb(&mut self, other: &Tally) {
        self.trials += other.trials;
        self.in_conflict += other.in_conflict;
        self.conflict_blocks += other.conflict_blocks;
        self.clean_and_exact += other.clean_and_exact;
        self.clean_not_exact += other.clean_not_exact;
        self.clean_not_valid += other.clean_not_valid;
    }

    fn to_json(&self, name: &str) -> Value {
        let (low, high) = wilson(self.in_conflict, self.trials);
        json!({
            fields::LAYOUT: name,
            "trials": self.trials,
            fields::IN_CONFLICT: self.in_conflict,
            fields::SHARE_IN_CONFLICT: share(self.in_conflict, self.trials),
            fields::SHARE_IN_CONFLICT_95: [low, high],
            "conflict_blocks": self.conflict_blocks,
            "conflict_blocks_per_trial": share(self.conflict_blocks, self.trials),
            // A clean merge that equals the file written from the two authors' changes, as a
            // merge field by field would give it.
            "clean_and_exact": self.clean_and_exact,
            "clean_not_exact": self.clean_not_exact,
            "clean_not_valid": self.clean_not_valid,
        })
    }
}

fn share(part: u64, whole: u64) -> f64 {
    if whole == 0 {
        0.0
    } else {
        part as f64 / whole as f64
    }
}

/// The Wilson score interval at 95 % of `successes` among `trials`.
pub fn wilson(successes: u64, trials: u64) -> (f64, f64) {
    if trials == 0 {
        return (0.0, 1.0);
    }
    let n = trials as f64;
    let p = successes as f64 / n;
    let z2 = Z95 * Z95;
    let centre = (p + z2 / (2.0 * n)) / (1.0 + z2 / n);
    let half = Z95 * (p * (1.0 - p) / n + z2 / (4.0 * n * n)).sqrt() / (1.0 + z2 / n);
    ((centre - half).max(0.0), (centre + half).min(1.0))
}

/// The tallies of the layouts (in the order of [`layouts`]) and of the neighbouring fields.
struct Tallies {
    layouts: Vec<Tally>,
    neighbours: Tally,
}

impl Tallies {
    fn new(layouts: usize) -> Self {
        Tallies {
            layouts: (0..layouts).map(|_| Tally::default()).collect(),
            neighbours: Tally::default(),
        }
    }
}

fn layouts() -> Vec<(String, Order, data::Siblings)> {
    let mut out = Vec::new();
    for (order_name, order) in ORDERS {
        for (sibling_name, siblings) in SIBLINGS {
            out.push((format!("{order_name}+{sibling_name}"), order, siblings));
        }
    }
    out
}

/// One trial, its files written in `dir`.
fn trial(p: &Params, number: usize, dir: &Path, tallies: &mut Tallies) -> Result<(), String> {
    let base = data::generate(p.base_objects, p.seed.wrapping_add(number as u64));
    let base_laid = Laid::new(&base);
    let tree = &base_laid.tree;
    let mut rng = Rng::new(p.seed, &format!("merge trial {number}"));
    // 2 × changed distinct objects: the first half for one author, the rest for the other.
    let mut picked: Vec<usize> = (0..base.objects.len()).collect();
    let wanted = 2 * p.changed;
    if wanted >= picked.len() || p.changed == 0 {
        return Err("the base needs more than 2 × changed objects".into());
    }
    for k in 0..wanted {
        let j = k + rng.below(picked.len() - k);
        picked.swap(k, j);
    }
    let mut union = base.clone();
    let mut author = |half: &[usize], rng: &mut Rng| {
        let mut scene = base.clone();
        for &i in half {
            let field = CHANGED_FIELDS[rng.below(CHANGED_FIELDS.len())];
            change(&mut scene.objects[i], field, rng);
            union.objects[i] = scene.objects[i].clone();
        }
        let added = additions(&base, tree, p.added, rng);
        scene.objects.extend(added.iter().cloned());
        (scene, added)
    };
    let (ours, ours_added) = author(&picked[..p.changed], &mut rng);
    let (theirs, theirs_added) = author(&picked[p.changed..wanted], &mut rng);
    // The union in creation order: either author's additions first.
    let mut other_union = union.clone();
    union.objects.extend(ours_added.iter().cloned());
    union.objects.extend(theirs_added.iter().cloned());
    other_union.objects.extend(theirs_added);
    other_union.objects.extend(ours_added);
    let objects = union.objects.len() as u64;
    let (ours, theirs) = (Laid::new(&ours), Laid::new(&theirs));
    let union = Laid::new(&union);
    // The other union is only written in creation order: its tree, not its other orders.
    let other_tree = Tree::of(&other_union);
    let other_creation: Vec<usize> = (0..other_union.objects.len()).collect();
    // The base in layout (a)+(d), kept from the loop for the neighbouring fields.
    let mut base_by_id = None;
    for ((_, order, siblings), tally) in layouts().into_iter().zip(&mut tallies.layouts) {
        let mut expected = vec![union.text(order, siblings)];
        if order == Order::Creation {
            let list = (siblings == data::Siblings::List).then_some(&other_tree);
            expected.push(toml_text(&other_union, &other_creation, list));
        }
        let base_text = base_laid.text(order, siblings);
        let outcome = merge_file(
            &p.git,
            dir,
            &ours.text(order, siblings),
            &base_text,
            &theirs.text(order, siblings),
        )?;
        tally.add(&outcome, &expected, objects);
        if order == Order::ById && siblings == data::Siblings::Key {
            base_by_id = Some(base_text);
        }
    }
    let base_by_id = base_by_id.unwrap_or_else(|| base_laid.text(Order::ById, data::Siblings::Key));
    // Two neighbouring fields of the same block, layout (a), one object, nothing else.
    let target = picked[0];
    let (mut a, mut b, mut both) = (base.clone(), base.clone(), base.clone());
    change(&mut a.objects[target], "position", &mut rng);
    change(&mut b.objects[target], "rotation", &mut rng);
    both.objects[target].position = a.objects[target].position;
    both.objects[target].rotation = b.objects[target].rotation;
    // The same objects as the base, the same identifiers: the base's order by identifier is
    // theirs (test `the_base_order_by_id_writes_the_changed_scenes_as_their_own`).
    let by_id = |scene: &Scene| toml_text(scene, &base_laid.by_id, None);
    let outcome = merge_file(&p.git, dir, &by_id(&a), &base_by_id, &by_id(&b))?;
    let expected = [by_id(&both)];
    tallies
        .neighbours
        .add(&outcome, &expected, base.objects.len() as u64);
    Ok(())
}

/// The trials, spread over `p.threads` threads (nothing here is timed: the counts do not
/// depend on the threads), each thread writing its files in a folder of its own.
pub fn merge(p: &Params) -> Result<Value, String> {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let version = Command::new(&p.git)
        .arg("--version")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .map_err(|e| format!("{}: {e}", p.git))?;
    let names = layouts();
    let next = AtomicUsize::new(0);
    let results: Vec<Result<Tallies, String>> = std::thread::scope(|scope| {
        let handles: Vec<_> = (0..p.threads)
            .map(|worker| {
                let next = &next;
                let count = names.len();
                scope.spawn(move || {
                    let dir = p.scratch.join(format!("worker-{worker}"));
                    std::fs::create_dir_all(&dir).map_err(bench_runner::io_failed_on(&dir))?;
                    let mut tallies = Tallies::new(count);
                    loop {
                        let number = next.fetch_add(1, Ordering::Relaxed);
                        if number >= p.trials {
                            break;
                        }
                        if number.is_multiple_of(100) {
                            bench_runner::say!("merge trial {number}/{}", p.trials);
                        }
                        trial(p, number, &dir, &mut tallies)?;
                    }
                    let _ = std::fs::remove_dir_all(&dir);
                    Ok(tallies)
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|h| {
                h.join()
                    .unwrap_or_else(|_| Err("a merge thread panicked".into()))
            })
            .collect()
    });
    let mut total = Tallies::new(names.len());
    for result in results {
        let part = result?;
        for (sum, one) in total.layouts.iter_mut().zip(&part.layouts) {
            sum.absorb(one);
        }
        total.neighbours.absorb(&part.neighbours);
    }
    Ok(json!({
        fields::GIT: version,
        "command": "git merge-file -p -L ours -L base -L theirs ours.toml base.toml theirs.toml",
        "command_environment": format!(
            "{}={} {}={}: the system's and the user's git configuration set aside; no repository looked for above the folder of the merge, and the variables that point git elsewhere removed",
            GIT_NO_SYSTEM_CONFIG.0, GIT_NO_SYSTEM_CONFIG.1, GIT_NO_USER_CONFIG.0, GIT_NO_USER_CONFIG.1
        ),
        "trials": p.trials,
        fields::THREADS: p.threads,
        "base_objects": p.base_objects,
        "added_per_author": p.added,
        "changed_per_author": p.changed,
        "changed_fields": CHANGED_FIELDS,
        "floats_written_by": "std-debug ({:?})",
        "conflict_interval": "Wilson score interval at 95 %",
        fields::LAYOUTS: names
            .iter()
            .zip(&total.layouts)
            .map(|((name, _, _), t)| t.to_json(name))
            .collect::<Vec<_>>(),
        fields::NEIGHBOURING_FIELDS: total
            .neighbours
            .to_json("a-by-id+d-order-key, position and rotation of the same block"),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wilson_interval_holds_the_share() {
        let (low, high) = wilson(50, 100);
        assert!(low < 0.5 && high > 0.5 && low > 0.39 && high < 0.61);
        assert!(wilson(0, 1000).0 < 1e-12);
        assert!(wilson(1000, 1000).1 >= 0.999);
    }

    /// The repository above the folder of a merge asks for another style of conflict: the merge
    /// never reads it, nor a configuration given by the environment.
    #[test]
    fn a_merge_reads_no_configuration_but_its_own() {
        let folder = bench_runner::test_support::TestFolder::new("merge-alone");
        let repository: &Path = &folder;
        let made = |args: &[&str]| {
            bench_runner::test_support::isolated_git(repository)
                .args(args)
                .status()
                .is_ok_and(|status| status.success())
        };
        assert!(made(&["init", "--quiet"]));
        assert!(made(&["config", "merge.conflictStyle", "diff3"]));
        let dir = repository.join("merge");
        assert!(std::fs::create_dir(&dir).is_ok());
        let merged = merge_file("git", &dir, "a = 1\n", "a = 0\n", "a = 2\n")
            .map(|outcome| (outcome.conflicts, outcome.merged.contains("|||||||")));
        assert_eq!(merged, Ok((1, false)));
        let removed: Vec<_> = git_alone("git", &dir)
            .iter()
            .flat_map(Command::get_envs)
            .filter(|(_, value)| value.is_none())
            .map(|(name, _)| name.to_owned())
            .collect();
        for variable in ["GIT_CONFIG_COUNT", "GIT_CONFIG_PARAMETERS", "GIT_DIR"] {
            assert!(removed.iter().any(|name| name == variable), "{variable}");
        }
    }

    /// Fields changed, identifiers kept: the base's order by identifier writes the changed
    /// scene byte for byte as its own sort does.
    #[test]
    fn the_base_order_by_id_writes_the_changed_scenes_as_their_own() {
        let base = data::generate(500, 11);
        let base_laid = Laid::new(&base);
        let mut rng = Rng::new(11, "changed fields");
        let mut changed = base.clone();
        for i in (0..changed.objects.len()).step_by(7) {
            for field in CHANGED_FIELDS {
                change(&mut changed.objects[i], field, &mut rng);
            }
        }
        for scene in [&base, &changed] {
            assert_eq!(
                toml_text(scene, &base_laid.by_id, None),
                toml_text(scene, &scene.by_id(), None)
            );
        }
        assert_eq!(
            base_laid.text(Order::ById, data::Siblings::Key),
            toml_text(&base, &base.by_id(), None)
        );
    }
}
