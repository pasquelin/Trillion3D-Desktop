//! Counts of threads said by what the machine has, never by the machine of measure (DEC-148): a
//! whole number, `fast` (the cores of the fastest level, as `gdt-cpus` classes them: every
//! physical core on a machine of one level), or `all` (the logical processors given to the
//! process, `available_parallelism`). Read where the probe runs, published with what it read.

use serde_json::{Value, json};

/// The word of the cores of the fastest level.
pub const FAST: &str = "fast";
/// The word of every logical processor given to the process.
pub const ALL: &str = "all";

/// The logical processors given to the process (`available_parallelism`), `None` when it cannot
/// say: never assumed (DEC-148).
pub fn logical_processors() -> Option<usize> {
    std::thread::available_parallelism().ok().map(|n| n.get())
}

/// What the machine has, read once.
#[derive(Clone, Copy, Debug)]
pub struct Machine {
    /// The physical cores of the fastest level (`gdt-cpus`), or `None` when it could not read
    /// them.
    pub fastest_level_cores: Option<usize>,
    /// The logical processors given to the process, or `None` when they could not be read.
    pub logical_processors: Option<usize>,
}

impl Machine {
    pub fn read() -> Machine {
        Machine {
            fastest_level_cores: gdt_cpus::CpuInfo::detect()
                .ok()
                .map(|info| info.num_performance_cores())
                .filter(|cores| *cores > 0),
            logical_processors: logical_processors(),
        }
    }

    /// The count `word` says. `fast` is bounded by the processors given to the process: a quota or
    /// an affinity may give fewer than the cores of the level (DEC-148); the raw count is published.
    pub fn count(&self, word: &str) -> Result<usize, String> {
        match word.trim() {
            FAST => self
                .fastest_level_cores
                .map(|cores| self.logical_processors.map_or(cores, |n| cores.min(n)))
                .ok_or_else(|| "the cores of the fastest level could not be read".to_owned()),
            ALL => self
                .logical_processors
                .ok_or_else(|| "the logical processors could not be read".to_owned()),
            number => match number.parse::<usize>() {
                Ok(n) if n > 0 => Ok(n),
                _ => Err(format!(
                    "'{number}': a whole number from 1, '{FAST}' or '{ALL}' is expected"
                )),
            },
        }
    }

    /// The counts `words` say, from the smallest, each once (a machine of four cores says 4 for
    /// `4` and for `fast`).
    pub fn counts(&self, words: &[String]) -> Result<Vec<usize>, String> {
        let mut counts = words
            .iter()
            .map(|w| self.count(w))
            .collect::<Result<Vec<_>, _>>()?;
        counts.sort_unstable();
        counts.dedup();
        Ok(counts)
    }

    /// What was asked, what the machine has, and the counts, as a result writes them.
    pub fn described(&self, words: &[String], counts: &[usize]) -> Value {
        json!({
            "asked": words,
            "fastest_level_cores": self.count(FAST).ok(),
            "fastest_level_cores_read": self.fastest_level_cores,
            "logical_processors": self.logical_processors,
            "logical_processors_read": self.logical_processors.is_some(),
            "counts": counts,
            "reading": "fast: the physical cores of the fastest level (gdt-cpus, every physical core on a machine of one level), at most the logical processors given to the process (the raw count in fastest_level_cores_read); all: the logical processors given to the process (available_parallelism); the counts from the smallest, each once",
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(list: &[&str]) -> Vec<String> {
        list.iter().map(|w| (*w).to_owned()).collect()
    }

    #[test]
    fn words_say_counts_of_this_machine() {
        let machine = Machine {
            fastest_level_cores: Some(8),
            logical_processors: Some(12),
        };
        assert_eq!(
            machine.counts(&words(&["1", "2", "4", "fast", "all"])),
            Ok(vec![1, 2, 4, 8, 12])
        );
        // A machine of four cores of one level: 4, fast and all say the same count, once.
        let small = Machine {
            fastest_level_cores: Some(4),
            logical_processors: Some(4),
        };
        assert_eq!(
            small.counts(&words(&["1", "2", "4", "fast", "all"])),
            Ok(vec![1, 2, 4])
        );
        assert!(machine.counts(&words(&["0"])).is_err());
        assert!(machine.counts(&words(&["many"])).is_err());
        let unread = Machine {
            fastest_level_cores: None,
            logical_processors: Some(4),
        };
        assert!(unread.counts(&words(&["fast"])).is_err());
        assert_eq!(unread.counts(&words(&["all", "2"])), Ok(vec![2, 4]));
        // A quota or an affinity that gives fewer processors than the level has cores: `fast`
        // stays within them.
        let narrowed = Machine {
            fastest_level_cores: Some(8),
            logical_processors: Some(2),
        };
        assert_eq!(narrowed.count("fast"), Ok(2));
        assert_eq!(narrowed.described(&[], &[])["fastest_level_cores_read"], 8);
        // The logical processors not read: `all` refused, never assumed; `fast` unbounded.
        let blind = Machine {
            fastest_level_cores: Some(8),
            logical_processors: None,
        };
        assert!(blind.count("all").is_err());
        assert_eq!(blind.count("fast"), Ok(8));
        assert_eq!(blind.described(&[], &[])["logical_processors_read"], false);
    }

    #[test]
    fn this_machine_is_read() {
        let machine = Machine::read();
        let logical = machine.logical_processors.unwrap_or(0);
        assert!(logical >= 1);
        // Read: within the processors; not read (a machine gdt-cpus does not know): refused.
        match machine.fastest_level_cores {
            Some(_) => assert!(machine.count(FAST).is_ok_and(|f| f >= 1 && f <= logical)),
            None => assert!(machine.count(FAST).is_err()),
        }
    }
}
