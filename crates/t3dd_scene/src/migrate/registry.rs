//! The registry of the steps the present modules declare, the chain of a type from an old
//! version to the current one, and the check of every example (EX-22): a step without its
//! example, or whose example does not give the result written, fails the check.

use core::sync::atomic::{AtomicU64, Ordering};

use crate::format::syntax::events::{DriveMode, Driver};
use crate::format::syntax::value::{NodeKind, ROOT, ValueTree, WalkFrame};
use crate::migrate::block::{BlockValue, ObjectValue};
use crate::migrate::step::{MigrationError, MigrationStep, StepAction};

/// The steps of the present modules, sorted by type then by version.
#[derive(Debug)]
pub struct MigrationRegistry {
    steps: Vec<&'static MigrationStep>,
    /// The number of its present steps.
    stamp: u64,
}

/// The number the next registry, or the next change of one, takes.
static NEXT_STAMP: AtomicU64 = AtomicU64::new(1);

impl Default for MigrationRegistry {
    fn default() -> Self {
        Self {
            steps: Vec::new(),
            stamp: NEXT_STAMP.fetch_add(1, Ordering::Relaxed),
        }
    }
}

impl MigrationRegistry {
    /// No step.
    pub fn new() -> Self {
        Self::default()
    }

    /// The number of its present steps, drawn from a counter at its creation and at each
    /// `declare` that succeeds: two registries, or one before and after a change, never share
    /// it. What a cache that depends on the steps knows them by (`006-scenes-et-sauvegarde` A16
    /// point 1).
    pub fn stamp(&self) -> u64 {
        self.stamp
    }

    /// Declares the steps of a module, at its step `declare`. A step that does not go up by
    /// one, or a second step for the same type and version, is refused, and none of `steps`
    /// is kept.
    pub fn declare(&mut self, steps: &'static [MigrationStep]) -> Result<(), MigrationError> {
        for (index, step) in steps.iter().enumerate() {
            if step.from.checked_add(1) != Some(step.to) {
                return Err(MigrationError::NotNextVersion);
            }
            let same = |other: &MigrationStep| {
                other.type_name == step.type_name && other.from == step.from
            };
            let earlier = steps.get(..index).unwrap_or_default();
            if self.steps.iter().any(|other| same(other)) || earlier.iter().any(same) {
                return Err(MigrationError::DeclaredTwice);
            }
        }
        self.stamp = NEXT_STAMP.fetch_add(1, Ordering::Relaxed);
        self.steps.extend(steps.iter());
        self.steps
            .sort_unstable_by(|a, b| a.type_name.cmp(b.type_name).then(a.from.cmp(&b.from)));
        Ok(())
    }

    /// Every step, sorted by type then by version.
    pub fn steps(&self) -> &[&'static MigrationStep] {
        &self.steps
    }

    /// The steps that bring `type_name` from `from` to `to`, in order; `None` when one is
    /// missing.
    pub fn chain(&self, type_name: &str, from: u32, to: u32) -> Option<&[&'static MigrationStep]> {
        let start = self
            .steps
            .partition_point(|step| (step.type_name, step.from) < (type_name, from));
        let count = usize::try_from(to.checked_sub(from)?).ok()?;
        let chain = self.steps.get(start..start.checked_add(count)?)?;
        let whole = chain
            .iter()
            .zip(from..)
            .all(|(step, version)| step.type_name == type_name && step.from == version);
        whole.then_some(chain)
    }

    /// Whether the chain of `type_name` from `from` to `to` holds a step of an object.
    pub fn chain_needs_object(&self, type_name: &str, from: u32, to: u32) -> bool {
        self.chain(type_name, from, to).is_some_and(|chain| {
            chain
                .iter()
                .any(|step| matches!(step.action, StepAction::Object(_)))
        })
    }

    /// Brings `block`, of `type_name`, from `from` to `to`, by steps of a block only; the
    /// count of steps applied.
    pub fn migrate_block(
        &self,
        block: &mut BlockValue<'_>,
        type_name: &str,
        from: u32,
        to: u32,
    ) -> Result<u32, MigrationError> {
        let chain = self
            .chain(type_name, from, to)
            .ok_or(MigrationError::ChainMissing)?;
        for step in chain {
            run_on_block(step, block)?;
        }
        Ok(t3dd_base::saturated_u32(chain.len()))
    }

    /// Brings the block of `type_name` of `object` from its version to `to`, steps of an
    /// object included; the count of steps applied.
    pub fn migrate_in_object(
        &self,
        object: &mut ObjectValue<'_>,
        type_name: &str,
        to: u32,
    ) -> Result<u32, MigrationError> {
        let from = object
            .version(type_name)
            .ok_or(MigrationError::BlockMissing)?;
        let chain = self
            .chain(type_name, from, to)
            .ok_or(MigrationError::ChainMissing)?;
        for step in chain {
            match step.action {
                StepAction::Object(run) => run_on_object(run, object)?,
                StepAction::Ops(_) | StepAction::Run(_) => {
                    let mut block = object
                        .block(type_name)
                        .ok_or(MigrationError::BlockMissing)?;
                    run_on_block(step, &mut block)?;
                }
            }
            object.set_version(type_name, step.to);
        }
        Ok(t3dd_base::saturated_u32(chain.len()))
    }

    /// Checks the example of every step, and replays the chain of its type from each example:
    /// up to the most recent version, or to the next step of an object, which may need a
    /// block the example does not hold and is replayed from its own example. The failures,
    /// into `out`.
    pub fn check_fixtures(&self, out: &mut Vec<FixtureFailure>) {
        let mut check = FixtureCheck::default();
        let ends = self.replay_ends();
        for (&step, &end) in self.steps.iter().zip(&ends) {
            if let Err(problem) = check.step(step) {
                out.push(FixtureFailure { step, problem });
                continue;
            }
            if let Err(problem) = check.chain(self, step, end) {
                out.push(FixtureFailure { step, problem });
            }
        }
    }

    /// Where the replay of the chain from the example of each step ends: the version of the
    /// next step of an object of its type, or the most recent version its steps reach. One
    /// walk from the last step: the steps of a type follow each other by version.
    fn replay_ends(&self) -> Vec<u32> {
        let mut ends = vec![0; self.steps.len()];
        let mut after: Option<(&MigrationStep, u32)> = None;
        for (step, end) in self.steps.iter().zip(ends.iter_mut()).rev() {
            *end = match after {
                Some((later, later_end)) if later.type_name == step.type_name => {
                    if matches!(later.action, StepAction::Object(_)) {
                        step.to
                    } else {
                        step.to.max(later_end)
                    }
                }
                _ => step.to,
            };
            after = Some((step, *end));
        }
        ends
    }
}

/// Runs a step of a block.
fn run_on_block(step: &MigrationStep, block: &mut BlockValue<'_>) -> Result<(), MigrationError> {
    let ran = match step.action {
        StepAction::Ops(ops) => ops.iter().try_for_each(|op| block.apply(op)),
        StepAction::Run(run) => run(block),
        StepAction::Object(_) => Err(MigrationError::BlockMissing),
    };
    no_aside_name_taken(block.tree, ran)
}

/// Runs a step of an object.
fn run_on_object(
    run: fn(&mut ObjectValue<'_>) -> Result<(), MigrationError>,
    object: &mut ObjectValue<'_>,
) -> Result<(), MigrationError> {
    let ran = run(object);
    no_aside_name_taken(object.tree, ran)
}

/// What a step gave, refused when it made or renamed a field to the name of a field set
/// aside.
fn no_aside_name_taken(
    tree: &mut ValueTree,
    ran: Result<(), MigrationError>,
) -> Result<(), MigrationError> {
    let taken = tree.take_aside_name_taken();
    ran?;
    if taken {
        return Err(MigrationError::NameSetAside);
    }
    Ok(())
}

/// A step whose example does not hold.
#[derive(Clone, Copy, Debug)]
pub struct FixtureFailure {
    /// The step.
    pub step: &'static MigrationStep,
    /// What is wrong.
    pub problem: FixtureProblem,
}

/// What is wrong with the example of a step.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FixtureProblem {
    /// The step has no example.
    Missing,
    /// The text before, or after, is not TOML.
    Unreadable,
    /// The step refused its own example.
    Failed(MigrationError),
    /// The step does not give the result written.
    Mismatch,
}

/// The buffers of the check.
#[derive(Default)]
struct FixtureCheck {
    driver: Driver,
    before: ValueTree,
    after: ValueTree,
    walk: Vec<WalkFrame>,
    got: String,
    wanted: String,
}

impl FixtureCheck {
    /// Reads a text of an example into `tree`: for a step of an object, its blocks as tables
    /// keyed `<type>@<version>`; for a step of a block, its fields, put into a table that
    /// stands for the block.
    fn read(
        driver: &mut Driver,
        tree: &mut ValueTree,
        text: &str,
        step: &MigrationStep,
        version: u32,
    ) -> Result<u32, FixtureProblem> {
        tree.clear();
        let block = match step.action {
            StepAction::Object(_) => ROOT,
            StepAction::Ops(_) | StepAction::Run(_) => {
                let key = tree.store_block_key(step.type_name, version);
                let block = tree.add(ROOT, key, NodeKind::Table);
                tree.build_into(block);
                block
            }
        };
        if driver.run(text, 0, DriveMode::Full, tree).is_some() || tree.error().is_some() {
            return Err(FixtureProblem::Unreadable);
        }
        Ok(block)
    }

    /// Checks the example of `step`.
    fn step(&mut self, step: &MigrationStep) -> Result<(), FixtureProblem> {
        let (before, after) = step.fixture;
        if before.trim().is_empty() && after.trim().is_empty() {
            return Err(FixtureProblem::Missing);
        }
        let block = Self::read(&mut self.driver, &mut self.before, before, step, step.from)?;
        let expected = Self::read(&mut self.driver, &mut self.after, after, step, step.to)?;
        match step.action {
            StepAction::Object(run) => {
                run_on_object(run, &mut ObjectValue::new(&mut self.before, ROOT))
            }
            StepAction::Ops(_) | StepAction::Run(_) => {
                run_on_block(step, &mut BlockValue::new(&mut self.before, block))
            }
        }
        .map_err(FixtureProblem::Failed)?;
        if let StepAction::Object(_) = step.action {
            ObjectValue::new(&mut self.before, ROOT).set_version(step.type_name, step.to);
        }
        // `read` gave the root for a step of an object, the table of the block otherwise.
        canonical_fields(&self.before, block, &mut self.walk, &mut self.got);
        canonical_fields(&self.after, expected, &mut self.walk, &mut self.wanted);
        if self.got == self.wanted {
            Ok(())
        } else {
            Err(FixtureProblem::Mismatch)
        }
    }

    /// Replays the chain of the type of `step` from its example up to `latest`.
    fn chain(
        &mut self,
        registry: &MigrationRegistry,
        step: &MigrationStep,
        latest: u32,
    ) -> Result<(), FixtureProblem> {
        // The block of a step of a block lies under the root as under an object, keyed with
        // its type and version: the root stands for the object a later step would see.
        Self::read(
            &mut self.driver,
            &mut self.before,
            step.fixture.0,
            step,
            step.from,
        )?;
        registry
            .migrate_in_object(
                &mut ObjectValue::new(&mut self.before, ROOT),
                step.type_name,
                latest,
            )
            .map(drop)
            .map_err(FixtureProblem::Failed)
    }
}

/// Writes the fields of the table `node`, each `key = value` on its line, sorted by key: the
/// order of the fields of a block carries no meaning, the writer puts them in the order of the
/// type.
fn canonical_fields(tree: &ValueTree, node: u32, walk: &mut Vec<WalkFrame>, out: &mut String) {
    out.clear();
    let mut lines: Vec<(String, String)> = Vec::new();
    for child in tree.children(node) {
        if tree.is_set_aside(child) {
            continue;
        }
        let mut value = String::new();
        if tree.kind(child) == NodeKind::Table && node == ROOT {
            canonical_fields(tree, child, walk, &mut value);
        } else {
            tree.write_value_with(child, true, true, walk, &mut value);
        }
        lines.push((tree.key(child).to_owned(), value));
    }
    lines.sort();
    for (key, value) in lines {
        out.push_str(&key);
        out.push_str(" = ");
        out.push_str(&value);
        out.push('\n');
    }
}
