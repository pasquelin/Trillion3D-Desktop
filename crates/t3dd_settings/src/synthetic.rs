//! The synthetic machines: the proof that no default supposes the machine (DEC-105,
//! `docs/design/reglages.md` §3.6). Every setting of every crate resolves on each, within its
//! bounds; the machine of measure is one example among them, never a target.
//!
//! The table is data, not code (amendment 19, points 28 and 36):
//! `data/synthetic_machines.facts`, included at compile time and read at each call of
//! `synthetic_machines`, by the one reader of a fact written as text (`--fact`). A design that
//! adds a fact adds a line there. Read by the tests and by `setting.machine.check`, never in
//! an image.

use crate::fact::{FactSet, FactValue};
use crate::file::read_fact;

/// A synthetic machine: its name and its facts.
#[derive(Clone, Debug, PartialEq)]
pub struct SyntheticMachine {
    /// What it stands for.
    pub name: &'static str,
    /// Its facts.
    pub facts: FactSet,
}

/// The table of the machines, as the crate ships it.
const TABLE: &str = include_str!("../data/synthetic_machines.facts");

/// What opens a comment, to the end of its line.
const COMMENT: char = '#';
/// What opens the name of a block.
const BLOCK_OPEN: char = '[';
/// What closes the name of a block.
const BLOCK_CLOSE: char = ']';
/// The block of the facts every machine starts from.
const EVERY_MACHINE: &str = "*";

/// A line of the table that does not read: its number, from 1, and why.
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
/// fails at the place of a line that does not read, and this gives no machine for such a
/// table, never a part of it.
pub fn synthetic_machines() -> Vec<SyntheticMachine> {
    read_machines(TABLE).unwrap_or_default()
}

/// The machines of `text`, in the order of their blocks: each starts from the facts of the
/// block `[*]`, then sets or replaces its own; `name=null` takes a fact out.
pub(crate) fn read_machines(text: &'static str) -> Result<Vec<SyntheticMachine>, TableError> {
    let mut common = FactSet::new();
    let mut machines: Vec<SyntheticMachine> = Vec::new();
    // The block being read: none before the first, `None` inside `[*]`.
    let mut current: Option<Option<SyntheticMachine>> = None;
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
            if name == EVERY_MACHINE {
                if !machines.is_empty() || !common.is_empty() {
                    return Err(refused(format!(
                        "the block [{EVERY_MACHINE}] comes once, before the machines"
                    )));
                }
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
        let argument = u32::try_from(line).unwrap_or(u32::MAX);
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
        // The name read is kept as it is: a new fact takes it, without a copy.
        match value {
            FactValue::Absent => facts.retain(|held, _| **held != *name),
            value => {
                facts.replace_owned(name, value);
            }
        }
    }
    if let Some(Some(machine)) = current {
        machines.push(machine);
    }
    Ok(machines)
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert_eq!(machines, synthetic_machines());
        let has = |name: &str, value: &dyn Fn(&FactValue) -> bool| {
            machines
                .iter()
                .any(|machine| value(machine.facts.get(name)))
        };
        for fact in [
            "memory.copy_saturation_threads",
            "cpu.throttled",
            "cpu.level_ratio",
            "device.class",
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
            let FactValue::Text(os) = machine.facts.get("os") else {
                panic!("{}: a system", machine.name);
            };
            let (arch, line, page) = match &**os {
                "windows" | "linux" | "console" | "web" => x86_64,
                "android" => arm,
                "macos" => arm_wide,
                _ => continue,
            };
            let triplet = (
                machine.facts.get("arch"),
                machine.facts.get("cpu.cache_line_bytes"),
                machine.facts.get("memory.page_bytes"),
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
            assert!(has("arch", &|value| *value == FactValue::Text(arch.into())));
            assert!(has("cpu.cache_line_bytes", &|value| *value
                == FactValue::Unsigned(line)));
            assert!(has("memory.page_bytes", &|value| *value
                == FactValue::Unsigned(page)));
        }
        assert!(has("cpu.throttled", &|value| *value == FactValue::Bool(true)));
        assert!(has("cpu.throttled", &|value| *value == FactValue::Bool(false)));
        for clock in [1, 100_000] {
            assert!(has("clock.resolution_ns", &|value| *value
                == FactValue::Unsigned(clock)));
        }
        assert!(has("host.caller_may_wait", &|value| *value
            == FactValue::Bool(false)));
        assert!(has("memory.returns_to_system", &|value| *value
            == FactValue::Bool(false)));
        for period in [32, 128, 480] {
            assert!(has("audio.device.min_period_frames", &|value| *value
                == FactValue::Unsigned(period)));
        }
        // Each level says the cores that share a cache of level 2, never more than it has.
        for machine in &machines {
            let FactValue::Levels(levels) = machine.facts.get("cpu.levels") else {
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
        for (text, line) in [
            ("[*]\nos=linux\n[a]\ncpu.levels=[{\"name\": \"p\"}]\n", 4),
            ("os=linux\n", 1),
            ("[a]\nos=linux\n# a comment\n[a]\n", 4),
            ("[a]\n[*]\n", 2),
            ("[a]\nno value\n", 2),
        ] {
            assert_eq!(
                read_machines(text).map_err(|error| error.line),
                Err(line),
                "{text}"
            );
        }
        // A machine starts from the facts of `[*]`, and a `null` takes one out.
        let Ok(machines) =
            read_machines("[*]\nos=linux\ncpu.quota=1.0\n[a]\ncpu.quota=null\n[b]\nos=web\n")
        else {
            panic!("the table reads");
        };
        assert_eq!(machines.len(), 2);
        assert_eq!(
            machines[0].facts.get("os"),
            &FactValue::Text("linux".into())
        );
        assert!(
            !machines[0]
                .facts
                .iter()
                .any(|(name, _)| name == "cpu.quota")
        );
        assert_eq!(machines[1].facts.get("os"), &FactValue::Text("web".into()));
        assert_eq!(machines[1].facts.get("cpu.quota"), &FactValue::Float(1.0));
    }
}
