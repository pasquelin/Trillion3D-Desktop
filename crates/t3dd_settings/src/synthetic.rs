//! The synthetic machines: the proof that no default supposes the machine (DEC-105,
//! `docs/design/reglages.md` §3.6). Every setting of every crate resolves on each, within its
//! bounds; the machine of measure is one example among them, never a target.
//!
//! The table is data, not code (amendment 19, points 28, 36 and 42):
//! `data/synthetic_machines.facts`, included at compile time and read once, by the one reader
//! of a fact written as text (`--fact`). A design that adds a fact adds a line there. Read by
//! the tests and by `setting.machine.check`, a check of the author: the table and its reading
//! are built with the option `author-files` only, never into a shipped game (DEC-101).

use crate::fact::FactSet;
#[cfg(any(test, feature = "author-files"))]
use crate::fact::known_fact;
#[cfg(any(test, feature = "author-files"))]
use crate::file::{ASSIGN, read_fact};

/// A synthetic machine: its name and its facts. Built in every build, by the preview of
/// `setting.get {facts}` too; given out of the crate only with the table, under the option
/// `author-files`.
#[derive(Clone, Debug, PartialEq)]
pub struct SyntheticMachine {
    /// What it stands for.
    pub name: &'static str,
    /// Its facts.
    pub facts: FactSet,
}

/// The table of the machines, as the crate ships it.
#[cfg(feature = "author-files")]
const TABLE: &str = include_str!("../data/synthetic_machines.facts");

/// The machines of the table, read once, at the first call; or the line that does not read,
/// kept to be said (`docs/design/reglages.md`, amendment 19, point 55 (d)).
#[cfg(feature = "author-files")]
static MACHINES: std::sync::LazyLock<Result<Vec<SyntheticMachine>, TableError>> =
    std::sync::LazyLock::new(|| read_machines(TABLE));

/// What opens a comment, to the end of its line.
#[cfg(any(test, feature = "author-files"))]
const COMMENT: char = '#';
/// What opens the name of a block.
#[cfg(any(test, feature = "author-files"))]
const BLOCK_OPEN: char = '[';
/// What closes the name of a block.
#[cfg(any(test, feature = "author-files"))]
const BLOCK_CLOSE: char = ']';
/// The block of the facts every machine starts from.
#[cfg(any(test, feature = "author-files"))]
const EVERY_MACHINE: &str = "*";
/// What joins the segments of the name of a fact.
#[cfg(any(test, feature = "author-files"))]
const SEGMENT: char = '.';

/// A line of the table that does not read: its number, from 1, and why.
#[cfg(any(test, feature = "author-files"))]
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct TableError {
    /// The line.
    pub(crate) line: usize,
    /// Why, for a person.
    pub(crate) message: String,
}

/// The table of synthetic machines of `docs/design/reglages.md` §3.6, with the sound devices
/// of §3.18 and the facts of the third pass: each fact present and absent, each choice in
/// two of its values. The table ships checked: `the_table_covers_each_fact_present_and_absent`
/// fails at the place of a line that does not read; for such a table this gives no machine,
/// never a part of it, and `setting.machine.check` says the line and the reason. Read once;
/// each call gives its own copy.
#[cfg(feature = "author-files")]
pub fn synthetic_machines() -> Vec<SyntheticMachine> {
    MACHINES.as_ref().map_or_else(|_| Vec::new(), Clone::clone)
}

/// The machines of the table, or why it does not read: its line and the reason, for
/// `setting.machine.check`; never no machine in silence.
#[cfg(feature = "author-files")]
pub(crate) fn machine_table() -> Result<Vec<SyntheticMachine>, String> {
    table_or_why(&MACHINES)
}

/// The machines `read` gives, or why the table does not read.
#[cfg(any(test, feature = "author-files"))]
fn table_or_why(
    read: &Result<Vec<SyntheticMachine>, TableError>,
) -> Result<Vec<SyntheticMachine>, String> {
    read.clone().map_err(|error| {
        format!(
            "the table of the synthetic machines, line {}: {}",
            error.line, error.message
        )
    })
}

/// The machines of `text`, in the order of their blocks: each starts from the facts of the
/// block `[*]`, then sets or replaces its own; `name=null` marks a fact absent, as `--fact`
/// does, so that a machine posed over other facts takes it away. Strict (amendment 19, point
/// 42 (b)): a name of a fact the engine does not know, a line of another form, a fact written
/// twice in a block, a second block `[*]` or one after a machine are refused, with the line
/// and the reason.
#[cfg(any(test, feature = "author-files"))]
pub(crate) fn read_machines(text: &'static str) -> Result<Vec<SyntheticMachine>, TableError> {
    let mut common = FactSet::new();
    let mut common_seen = false;
    let mut machines: Vec<SyntheticMachine> = Vec::new();
    // The block being read: none before the first, `None` inside `[*]`; and the facts it
    // wrote.
    let mut current: Option<Option<SyntheticMachine>> = None;
    let mut written_here: Vec<&'static str> = Vec::new();
    for (line, written) in (1..).zip(text.lines()) {
        let refused = |message: String| TableError { line, message };
        let written = written.trim();
        if written.is_empty() || written.starts_with(COMMENT) {
            continue;
        }
        if let Some(name) = written
            .strip_prefix(BLOCK_OPEN)
            .and_then(|rest| rest.strip_suffix(BLOCK_CLOSE))
        {
            let name = name.trim();
            if let Some(Some(machine)) = current.take() {
                machines.push(machine);
            }
            written_here.clear();
            if name == EVERY_MACHINE {
                if common_seen || !machines.is_empty() {
                    return Err(refused(format!(
                        "the block [{EVERY_MACHINE}] comes once, before the machines"
                    )));
                }
                common_seen = true;
                current = Some(None);
                continue;
            }
            if name.is_empty() || machines.iter().any(|machine| machine.name == name) {
                return Err(refused(format!(
                    "a machine is named once, and not empty: [{name}]"
                )));
            }
            current = Some(Some(SyntheticMachine {
                name,
                facts: common.clone(),
            }));
            continue;
        }
        let Some((fact, _)) = written.split_once(ASSIGN) else {
            return Err(refused(format!(
                "a line is a block `[name]`, a comment `{COMMENT}`, or a fact `name{ASSIGN}value`"
            )));
        };
        if !is_fact_name(fact) {
            return Err(refused(format!(
                "`{fact}`: the name of a fact is of segments of lowercase letters, digits and \
                 `_`, joined by `{SEGMENT}`, without a space"
            )));
        }
        if known_fact(fact).is_none() {
            return Err(refused(format!(
                "`{fact}`: a fact the engine does not know"
            )));
        }
        if written_here.contains(&fact) {
            return Err(refused(format!("`{fact}`: written twice in its block")));
        }
        written_here.push(fact);
        let argument = t3dd_base::noise::saturated_u32(line);
        let (name, value) =
            read_fact(written, argument).map_err(|error| refused(String::from(error.message)))?;
        let facts = match current.as_mut() {
            None => {
                return Err(refused(format!(
                    "a fact comes in a block: [{EVERY_MACHINE}] or [<machine>]"
                )));
            }
            Some(None) => &mut common,
            Some(Some(machine)) => &mut machine.facts,
        };
        // The name read is kept as it is: a new fact takes it, without a copy. An absent
        // value stays, marked absent.
        facts.replace_owned(name, value);
    }
    if let Some(Some(machine)) = current {
        machines.push(machine);
    }
    Ok(machines)
}

/// Whether `name` has the form of the name of a fact: segments of a name, joined by `.`.
#[cfg(any(test, feature = "author-files"))]
fn is_fact_name(name: &str) -> bool {
    name.split(SEGMENT).all(t3dd_base::is_name_segment)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fact::FactValue;

    #[test]
    fn a_table_that_does_not_read_is_said_with_its_line() {
        // Never no machine in silence: the line and the reason (point 55 (d)).
        let read = read_machines("[*]\nos=macos\n[a machine]\nnot a fact\n");
        match table_or_why(&read) {
            Err(why) => assert!(why.contains("line 4"), "{why}"),
            Ok(machines) => panic!("refused: {machines:?}"),
        }
    }

    #[cfg(feature = "author-files")]
    #[test]
    fn the_table_covers_each_fact_present_and_absent() {
        // The table reads whole, each line; a line that does not read says where.
        let machines = match read_machines(TABLE) {
            Ok(machines) => machines,
            Err(error) => panic!(
                "data/synthetic_machines.facts, line {}: {}",
                error.line, error.message
            ),
        };
        // The machines and their facts as the table in code gave them before it became data,
        // written out: one machine, every fact of its own.
        let Some(low_power) = machines.iter().find(|machine| machine.name == "low power") else {
            panic!("the machine low power");
        };
        let facts = &low_power.facts;
        for (fact, value) in [
            (crate::fact_names::OS, FactValue::Text("macos".into())),
            (crate::fact_names::ARCH, FactValue::Text("aarch64".into())),
            (
                crate::fact_names::CPU_CACHE_LINE_BYTES,
                FactValue::Unsigned(128),
            ),
            (
                crate::fact_names::MEMORY_PAGE_BYTES,
                FactValue::Unsigned(16_384),
            ),
            (
                crate::fact_names::CPU_ALLOWED_UNITS,
                FactValue::Unsigned(12),
            ),
            (
                crate::fact_names::CPU_AVAILABLE_TOTAL,
                FactValue::Unsigned(6),
            ),
            (
                crate::fact_names::MEMORY_TOTAL_BYTES,
                FactValue::Unsigned(103_079_215_104),
            ),
            (
                crate::fact_names::DEVICE_CLASS,
                FactValue::Text("laptop".into()),
            ),
            (
                crate::fact_names::POWER_LOW_POWER_MODE,
                FactValue::Bool(true),
            ),
            (crate::fact_names::CPU_THROTTLED, FactValue::Bool(true)),
            (crate::fact_names::CPU_QUOTA, FactValue::Float(1.0)),
        ] {
            assert_eq!(facts.get(fact), &value, "low power: {fact}");
        }
        let FactValue::Levels(levels) = facts.get(crate::fact_names::CPU_LEVELS) else {
            panic!("low power: its levels");
        };
        let levels: Vec<(&str, u32, u32, u64, u64, u32)> = levels
            .iter()
            .map(|level| {
                (
                    level.name.as_str(),
                    level.available,
                    level.max,
                    level.l1d_bytes,
                    level.l2_bytes,
                    level.cores_per_l2,
                )
            })
            .collect();
        assert_eq!(
            levels,
            [
                ("performance", 2, 8, 131_072, 16_777_216, 4),
                ("efficiency", 4, 4, 65_536, 4_194_304, 4)
            ]
        );
        // Each machine that says its levels and its units allowed has as many available as
        // its levels give, never more than it allows: the rule the table in code computed.
        for machine in &machines {
            let (FactValue::Levels(levels), FactValue::Unsigned(allowed)) = (
                machine.facts.get(crate::fact_names::CPU_LEVELS),
                machine.facts.get(crate::fact_names::CPU_ALLOWED_UNITS),
            ) else {
                continue;
            };
            let given: u64 = levels.iter().map(|level| u64::from(level.available)).sum();
            assert_eq!(
                machine.facts.get(crate::fact_names::CPU_AVAILABLE_TOTAL),
                &FactValue::Unsigned(given.min(*allowed)),
                "{}",
                machine.name
            );
        }
        let has = |name: &str, value: &dyn Fn(&FactValue) -> bool| {
            machines
                .iter()
                .any(|machine| value(machine.facts.get(name)))
        };
        for fact in [
            crate::fact_names::MEMORY_COPY_SATURATION_THREADS,
            crate::fact_names::CPU_THROTTLED,
            crate::fact_names::CPU_LEVEL_RATIO,
            crate::fact_names::DEVICE_CLASS,
        ] {
            assert!(
                has(fact, &FactValue::is_present),
                "{fact} present somewhere"
            );
            assert!(
                has(fact, &|value| !value.is_present()),
                "{fact} absent somewhere"
            );
        }
        // Machine by machine, the processor and the memory hold together, as the system
        // has them: x86-64 with lines of 64 bytes and pages of 4 KiB for Windows, Linux, a
        // console and a browser; ARM for a phone and a laptop of the kind measures run on.
        let x86_64 = ("x86_64", 64, 4_096);
        let arm = ("aarch64", 64, 4_096);
        let arm_wide = ("aarch64", 128, 16_384);
        for machine in &machines {
            let FactValue::Text(os) = machine.facts.get(crate::fact_names::OS) else {
                panic!("{}: a system", machine.name);
            };
            let (arch, line, page) = match &**os {
                "windows" | "linux" | "console" | "web" => x86_64,
                "android" => arm,
                "macos" => arm_wide,
                _ => continue,
            };
            let triplet = (
                machine.facts.get(crate::fact_names::ARCH),
                machine.facts.get(crate::fact_names::CPU_CACHE_LINE_BYTES),
                machine.facts.get(crate::fact_names::MEMORY_PAGE_BYTES),
            );
            assert_eq!(
                triplet,
                (
                    &FactValue::Text(arch.into()),
                    &FactValue::Unsigned(line),
                    &FactValue::Unsigned(page),
                ),
                "{}",
                machine.name
            );
        }
        for (arch, line, page) in [arm_wide, arm, x86_64] {
            assert!(has(crate::fact_names::ARCH, &|value| *value
                == FactValue::Text(arch.into())));
            assert!(has(
                crate::fact_names::CPU_CACHE_LINE_BYTES,
                &|value| *value == FactValue::Unsigned(line)
            ));
            assert!(has(crate::fact_names::MEMORY_PAGE_BYTES, &|value| *value
                == FactValue::Unsigned(page)));
        }
        assert!(has(crate::fact_names::CPU_THROTTLED, &|value| *value
            == FactValue::Bool(true)));
        assert!(has(crate::fact_names::CPU_THROTTLED, &|value| *value
            == FactValue::Bool(false)));
        for clock in [1, 100_000] {
            assert!(has(crate::fact_names::CLOCK_RESOLUTION_NS, &|value| *value
                == FactValue::Unsigned(clock)));
        }
        assert!(has(
            crate::fact_names::HOST_CALLER_MAY_WAIT,
            &|value| *value == FactValue::Bool(false)
        ));
        assert!(has(
            crate::fact_names::MEMORY_RETURNS_TO_SYSTEM,
            &|value| *value == FactValue::Bool(false)
        ));
        for period in [32, 128, 480] {
            assert!(has("audio.device.min_period_frames", &|value| *value
                == FactValue::Unsigned(period)));
        }
        // Each level says the cores that share a cache of level 2, never more than it has.
        for machine in &machines {
            let FactValue::Levels(levels) = machine.facts.get(crate::fact_names::CPU_LEVELS) else {
                panic!("{}: levels of cores", machine.name);
            };
            for level in levels {
                assert!(
                    (1..=level.max.max(1)).contains(&level.cores_per_l2),
                    "{}",
                    machine.name
                );
            }
        }
        let names: Vec<_> = machines.iter().map(|machine| machine.name).collect();
        let mut sorted = names.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), names.len(), "each machine named once");
        assert_eq!(machines.len(), 17, "the machines of §3.6");
    }

    #[test]
    fn a_wrong_line_of_the_table_says_where() {
        for (text, line, said) in [
            (
                "[*]\nos=linux\n[a]\ncpu.levels=[{\"name\": \"p\"}]\n",
                4,
                "`available`",
            ),
            ("os=linux\n", 1, "in a block"),
            ("[a]\nos=linux\n# a comment\n[a]\n", 4, "named once"),
            ("[a]\n[*]\n", 2, "comes once"),
            ("[*]\n[*]\n", 2, "comes once"),
            ("[a]\nno value\n", 2, "a fact `name=value`"),
            ("[a]\nos =linux\n", 2, "`os `"),
            ("[a]\ncpu.alowed_units=4\n", 2, "does not know"),
            ("[a]\nos=linux\nos=web\n", 3, "written twice"),
        ] {
            let error = read_machines(text).err();
            assert_eq!(error.as_ref().map(|error| error.line), Some(line), "{text}");
            assert!(
                error.is_some_and(|error| error.message.contains(said)),
                "{text}: {said}"
            );
        }
        // A machine starts from the facts of `[*]`, and a `null` marks one absent.
        let Ok(machines) =
            read_machines("[*]\nos=linux\ncpu.quota=1.0\n[a]\ncpu.quota=null\n[b]\nos=web\n")
        else {
            panic!("the table reads");
        };
        assert_eq!(machines.len(), 2);
        assert_eq!(
            machines[0].facts.get(crate::fact_names::OS),
            &FactValue::Text("linux".into())
        );
        assert!(machines[0].facts.iter().any(
            |(name, value)| name == crate::fact_names::CPU_QUOTA && *value == FactValue::Absent
        ));
        assert_eq!(
            machines[1].facts.get(crate::fact_names::OS),
            &FactValue::Text("web".into())
        );
        assert_eq!(
            machines[1].facts.get(crate::fact_names::CPU_QUOTA),
            &FactValue::Float(1.0)
        );
    }
}
