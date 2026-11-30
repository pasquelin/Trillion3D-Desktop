//! The settings of the bench: each one a variable with a default, read and checked before the
//! lock and the build. The machine side's own settings are `bench-runner`'s.

use bench_runner::{Lookup, Stop, setting_text, whole_setting};
use serde_json::{Value, json};

/// The forms of the read, in the order of the demand
/// (`docs/plan/P1-bancs-preparatoires/reglages.md`, « Seconde passe », « Formes »): the control
/// first, the published copy second, then its rivals (`rules.rs` reads them by these places).
pub const FORMS: [&str; 6] = ["R0", "R1", "R2-relaxed", "R2-acquire", "R3", "R4"];
/// The writers, in the order of the demand: none first, then once per step, without a stop
/// (`rules.rs` reads them by these places).
pub const WRITERS: [&str; 3] = ["none", "rate", "continuous"];

/// The values of the column of a reader: the demand's 10⁶ (« proposé »).
const DEFAULT_COLUMN_LENGTH: u64 = 1_000_000;
/// The steps per second of a new game (DEC-116): the rate of the writer `rate`.
const DEFAULT_RATE_HZ: u64 = 120;
/// The kept passes of a series, per reader. A p99 over a hundred passes is their second
/// largest; pooled over the readers, more.
const DEFAULT_PASSES: u64 = 100;
/// The least kept passes of a series in a measure: the constraints of the second pass ask for a
/// median of ten samples at least (`docs/plan/P1-bancs-preparatoires/core.md`, « Contraintes
/// communes de la seconde passe », which take those of « Contraintes communes »).
const LEAST_PASSES: u64 = 10;
/// The passes run and not kept at the start of each run of a series: they bring the column into
/// the caches and give `arc-swap` its slot on each thread.
const DEFAULT_WARMUP_PASSES: u64 = 10;
/// The least warm-up passes of a measure: without one, the first read of `arc-swap` on a thread
/// allocates its slot in a kept pass, and R4 would carry it. A trial may run none.
const LEAST_WARMUP_PASSES: u64 = 1;
/// Past this time since the first warm-up pass of a run of a series, no other warm-up pass
/// starts (one runs at least): a pass of a rival read under contention may last seconds, and one
/// pass already brings the column into the caches and gives `arc-swap` its slot.
const DEFAULT_WARMUP_LIMIT_MS: u64 = 1_000;
/// The rounds over which the passes of every series are shared out, in turn.
const DEFAULT_ROUNDS: u64 = 5;
/// Past this time since its first kept pass, a series starts no other pass (shared out over
/// the rounds): the rivals under a writer without a stop may take far longer than the others,
/// and the result says when a series was cut.
const DEFAULT_SERIES_LIMIT_S: u64 = 60;
/// The seed of the values of the columns and of the order of the series in each round: the date
/// the demand was written (2026-11-18), a number with no meaning of its own; another seed gives
/// other values and another order, and names its result (`variant_parts`).
const DEFAULT_SEED: u64 = 20_261_118;
/// The variable of the changes of the clock whose mean step of one tick gives the step of the
/// clock, read once per launch: the noise rule needs it (bench/shared, `clock_step_ns`).
const CLOCK_CHANGES: &str = "T3DD_PREP_REGLAGES_LECTURE_CLOCK_CHANGES";

/// "auto": a count read on the machine (DEC-148).
const AUTO: &str = "auto";

/// Milliseconds in a second.
const MS_PER_SECOND: u64 = 1_000;

/// The cores of the machine, read at the start, never assumed (DEC-148).
pub struct Topology {
    /// Every logical processor.
    pub logical: u64,
    /// The logical processors of the fastest level: every one on a machine of one kind.
    pub fastest: u64,
    /// How they were read.
    pub read_with: String,
    /// Whether the levels were read: otherwise every logical processor counts as one level.
    pub levels_read: bool,
    /// The widest cache line read on the machine, over every cache of every kind of core, in
    /// bytes; or why none was read. The command refuses a line wider than what the timed program
    /// aligns its sources to, or none read.
    pub cache_line: Result<u64, String>,
    /// How the cache line was read ([`CACHE_LINE_ON_MACOS`] or [`CACHE_LINE_ELSEWHERE`]).
    pub cache_line_read_with: &'static str,
    /// The caches read, per kind of core (size and line of L1 data, L1 instructions, L2), and the
    /// size of each L3 domain, as the result writes them.
    pub caches: Value,
    /// The page of the memory, in bytes (`getconf PAGESIZE`), or why it was not read. Written,
    /// not read by a rule.
    pub page: Result<u64, String>,
}

/// How the cache line is read on macOS: by the bench itself, `gdt-cpus` writing 64 for every
/// cache when that reading fails (`platform/macos/cpu.rs`, `unwrap_or(64)`), a guess this bench
/// does not take.
const CACHE_LINE_ON_MACOS: &str = "sysctl -n hw.cachelinesize, read by the bench (gdt-cpus \
     writes 64 when that reading fails: not taken)";
/// How the cache line is read elsewhere: by `gdt-cpus`, the widest line of its caches. On Linux,
/// `coherency_line_size` of each cache in sysfs, 0 when it cannot be read, taken here as no line
/// read; on Windows, the `LineSize` the system gives for each cache.
const CACHE_LINE_ELSEWHERE: &str = "gdt-cpus: the widest line of its caches (Linux: \
     coherency_line_size in sysfs, 0 when unreadable, taken as unread; Windows: LineSize of the \
     system)";

/// The cache line from the text of `sysctl -n hw.cachelinesize`, or why none: a reading that
/// failed, a text that is no whole number, or zero.
fn line_from_sysctl(text: Result<String, String>) -> Result<u64, String> {
    let text = text.map_err(|e| format!("sysctl hw.cachelinesize: {e}"))?;
    match text.trim().parse::<u64>() {
        Ok(line) if line > 0 => Ok(line),
        _ => Err(format!(
            "sysctl hw.cachelinesize gave '{text}', not a line in bytes"
        )),
    }
}

/// The topology of this machine: by `gdt-cpus` (the library `ordonnanceur.md` retains), which
/// reads the levels of the cores and their caches on macOS, Linux and Windows and counts every
/// core as of the fastest kind on a machine of one kind; if it cannot, every logical processor,
/// said, and no cache line. On macOS, the cache line is read by the bench itself
/// ([`CACHE_LINE_ON_MACOS`]). The page by `getconf`.
pub fn topology() -> Topology {
    let parallelism = std::thread::available_parallelism()
        .ok()
        .and_then(|n| u64::try_from(usize::from(n)).ok())
        .unwrap_or(1);
    let page = bench_runner::text("getconf", &["PAGESIZE"]).and_then(|text| {
        text.parse::<u64>()
            .map_err(|e| format!("getconf PAGESIZE gave '{text}': {e}"))
    });
    let on_macos = cfg!(target_os = "macos");
    let cache_line_read_with = if on_macos {
        CACHE_LINE_ON_MACOS
    } else {
        CACHE_LINE_ELSEWHERE
    };
    let read_line = |from_gdt: Result<u64, String>| {
        if on_macos {
            line_from_sysctl(bench_runner::text("sysctl", &["-n", "hw.cachelinesize"]))
        } else {
            from_gdt
        }
    };
    match gdt_cpus::CpuInfo::detect() {
        Ok(info) => {
            let (from_gdt, caches) = caches_of(&info);
            let cache_line = read_line(from_gdt);
            Topology {
                logical: u64::try_from(info.num_logical_cores()).unwrap_or(parallelism),
                fastest: u64::try_from(info.performance_core_mask().count())
                    .unwrap_or(1)
                    .max(1),
                read_with: "gdt-cpus CpuInfo::detect: the logical processors of the performance \
                            kind (every one on a machine of one kind)"
                    .to_owned(),
                levels_read: true,
                cache_line,
                cache_line_read_with,
                caches,
                page,
            }
        }
        Err(e) => Topology {
            logical: parallelism,
            fastest: parallelism,
            read_with: format!(
                "gdt-cpus could not read the levels ({e}): every logical processor, the \
                 available parallelism"
            ),
            levels_read: false,
            cache_line: read_line(Err(format!("gdt-cpus could not read the machine: {e}"))),
            cache_line_read_with,
            caches: Value::Null,
            page,
        },
    }
}

/// One cache read: the kind of core, the name of the cache, its size and its line, in bytes.
type CacheRead = (String, &'static str, u64, u64);

/// The widest line of the caches read; `Err` when one cache whose size was read gives no line
/// (0, the word of `gdt-cpus` for a line not read: one line unread is a line unread, the widest
/// could be the one missing), or when no cache gives one.
fn widest_line(caches: &[CacheRead]) -> Result<u64, String> {
    if let Some((kind, name, size, _)) = caches.iter().find(|c| c.2 > 0 && c.3 == 0) {
        return Err(format!(
            "gdt-cpus read the size of the {name} cache of the {kind} cores ({size} bytes) but no \
             line"
        ));
    }
    match caches.iter().map(|c| c.3).max() {
        Some(line) if line > 0 => Ok(line),
        _ => Err("gdt-cpus read no cache line".to_owned()),
    }
}

/// The caches `gdt-cpus` read, per kind of core present, and the widest line among them
/// ([`widest_line`]).
fn caches_of(info: &gdt_cpus::CpuInfo) -> (Result<u64, String>, Value) {
    use gdt_cpus::CoreKind;
    let kinds = [
        CoreKind::Performance,
        CoreKind::Efficiency,
        CoreKind::LpEfficiency,
        CoreKind::Unknown,
    ];
    let cache =
        |c: &gdt_cpus::CacheInfo| json!({ "size_bytes": c.size_bytes, "line_bytes": c.line_bytes });
    let mut lines: Vec<CacheRead> = Vec::new();
    let mut per_kind = Vec::new();
    for kind in kinds {
        let k = kind.index();
        if info.kind_core_counts[k] == 0 {
            continue;
        }
        let read = [&info.l1d[k], &info.l1i[k], &info.l2[k]];
        for (name, c) in ["L1 data", "L1 instruction", "L2"].into_iter().zip(read) {
            lines.push((
                kind.to_string(),
                name,
                c.size_bytes,
                u64::from(c.line_bytes),
            ));
        }
        per_kind.push(json!({
            "kind": kind.to_string(),
            "l1d": cache(read[0]),
            "l1i": cache(read[1]),
            "l2": cache(read[2]),
        }));
    }
    let l3: Vec<u64> = info.l3_domains.iter().map(|d| d.size_bytes).collect();
    (
        widest_line(&lines),
        json!({ "per_kind": per_kind, "l3_domain_bytes": l3 }),
    )
}

/// The counts of readers by default: 1, half and all of the fastest level, each once (the
/// design's 1, 4 and 8 read on the machine, `reglages.md` §12, « Question ouverte de la fiche
/// de banc : réponse »). A level of one core gives 1 alone.
pub fn auto_readers(fastest: u64) -> Vec<u64> {
    let mut counts = vec![1, (fastest / 2).max(1), fastest.max(1)];
    counts.dedup();
    counts
}

/// The settings, as read.
pub struct Settings {
    pub forms: Vec<String>,
    pub writers: Vec<String>,
    pub readers: Vec<u64>,
    /// `auto` or `set`.
    pub readers_from: String,
    pub topology: Topology,
    pub column_length: u64,
    pub rate_hz: u64,
    pub passes: u64,
    pub warmup_passes: u64,
    pub warmup_limit_ms: u64,
    pub rounds: u64,
    pub series_limit_s: u64,
    pub seed: u64,
    pub clock_changes: u64,
}

/// The names of a list setting, each one of `known`, none twice, in the order of `known`; the
/// default when unset.
fn names(name: &str, default: &[&str], known: &[&str]) -> Result<Vec<String>, Stop> {
    let text = setting_text(name)?.unwrap_or_else(|| default.join(","));
    names_in(name, &text, known)
}

fn names_in(name: &str, text: &str, known: &[&str]) -> Result<Vec<String>, Stop> {
    let given: Vec<&str> = text.split(',').map(str::trim).collect();
    if let Some(unknown) = given.iter().find(|g| !known.contains(g)) {
        return Err(Stop::Usage(format!(
            "{name}: unknown '{unknown}'; known: {}",
            known.join(", ")
        )));
    }
    Ok(known
        .iter()
        .filter(|k| given.contains(k))
        .map(|k| (*k).to_owned())
        .collect())
}

/// The counts of readers: `auto` (by default) or whole numbers of one at least, sorted, each
/// once.
fn readers_in(text: Option<&str>, fastest: u64) -> Result<(Vec<u64>, String), Stop> {
    match text {
        None | Some(AUTO) => Ok((auto_readers(fastest), AUTO.to_owned())),
        Some(list) => {
            let mut counts = Vec::new();
            for item in list.split(',').map(str::trim) {
                match item.parse::<u64>() {
                    Ok(n) if n >= 1 => counts.push(n),
                    _ => {
                        return Err(Stop::Usage(format!(
                            "T3DD_PREP_REGLAGES_LECTURE_READERS must be '{AUTO}' or whole \
                             numbers of one at least separated by commas, not '{list}'"
                        )));
                    }
                }
            }
            counts.sort_unstable();
            counts.dedup();
            Ok((counts, "set".to_owned()))
        }
    }
}

/// The rounds must not outnumber the passes: a round without a pass would run nothing.
fn rounds_within_passes(rounds: u64, passes: u64) -> Result<(), Stop> {
    if rounds > passes {
        return Err(Stop::Usage(format!(
            "T3DD_PREP_REGLAGES_LECTURE_ROUNDS ({rounds}) must not exceed \
             T3DD_PREP_REGLAGES_LECTURE_PASSES ({passes})"
        )));
    }
    Ok(())
}

/// [`CLOCK_CHANGES`] as `lookup` gives it: by default the setting every bench takes,
/// `T3DD_BENCH_CLOCK_STEP_CHANGES`, so that the result publishes the count the bench read; within
/// the bounds of that setting, or refused by its own name.
fn clock_changes(lookup: Lookup) -> Result<u64, Stop> {
    bench_runner::own_clock_step_changes(CLOCK_CHANGES, lookup)
}

pub fn read(trial: bool) -> Result<Settings, Stop> {
    let forms = names("T3DD_PREP_REGLAGES_LECTURE_FORMS", &FORMS, &FORMS)?;
    let writers = names("T3DD_PREP_REGLAGES_LECTURE_WRITERS", &WRITERS, &WRITERS)?;
    let topology = topology();
    let (readers, readers_from) = readers_in(
        setting_text("T3DD_PREP_REGLAGES_LECTURE_READERS")?.as_deref(),
        topology.fastest,
    )?;
    let least_passes = if trial { 1 } else { LEAST_PASSES };
    let passes = whole_setting(
        "T3DD_PREP_REGLAGES_LECTURE_PASSES",
        DEFAULT_PASSES,
        least_passes,
    )?;
    let rounds = whole_setting("T3DD_PREP_REGLAGES_LECTURE_ROUNDS", DEFAULT_ROUNDS, 1)?;
    rounds_within_passes(rounds, passes)?;
    Ok(Settings {
        forms,
        writers,
        readers,
        readers_from,
        topology,
        column_length: whole_setting(
            "T3DD_PREP_REGLAGES_LECTURE_COLUMN_LENGTH",
            DEFAULT_COLUMN_LENGTH,
            1,
        )?,
        rate_hz: whole_setting("T3DD_PREP_REGLAGES_LECTURE_RATE_HZ", DEFAULT_RATE_HZ, 1)?,
        passes,
        warmup_passes: whole_setting(
            "T3DD_PREP_REGLAGES_LECTURE_WARMUP_PASSES",
            DEFAULT_WARMUP_PASSES,
            if trial { 0 } else { LEAST_WARMUP_PASSES },
        )?,
        warmup_limit_ms: whole_setting(
            "T3DD_PREP_REGLAGES_LECTURE_WARMUP_LIMIT_MS",
            DEFAULT_WARMUP_LIMIT_MS,
            0,
        )?,
        rounds,
        series_limit_s: whole_setting(
            "T3DD_PREP_REGLAGES_LECTURE_SERIES_LIMIT_S",
            DEFAULT_SERIES_LIMIT_S,
            1,
        )?,
        seed: whole_setting("T3DD_PREP_REGLAGES_LECTURE_SEED", DEFAULT_SEED, 0)?,
        clock_changes: clock_changes(&setting_text)?,
    })
}

/// What the result file of a measure adds to the published name: the forms, when not all
/// (`r0-r1`); the writers, when not all (`none`); the counts of readers, when set (`readers-1-8`);
/// then each setting of the measure that differs from its default, by its name and its value
/// (`column-100000`, `passes-40`…): every setting that changes what is measured or how many
/// times. The step of the clock (`…_CLOCK_CHANGES`) describes the clock, not the measure: it
/// keeps the published name.
fn variant_parts(
    forms: &[String],
    writers: &[String],
    readers: Option<&[u64]>,
    measure: &[(&str, u64, u64)],
) -> Vec<String> {
    let mut out = Vec::new();
    if forms != FORMS {
        out.push(forms.join("-").to_lowercase());
    }
    if writers != WRITERS {
        out.push(writers.join("-"));
    }
    if let Some(counts) = readers {
        let counts: Vec<String> = counts.iter().map(u64::to_string).collect();
        out.push(format!("readers-{}", counts.join("-")));
    }
    for (name, value, default) in measure {
        if value != default {
            out.push(format!("{name}-{value}"));
        }
    }
    out
}

impl Settings {
    /// What the result file adds to the published name ([`variant_parts`]).
    pub fn variant_parts(&self) -> Vec<String> {
        let set = (self.readers_from != AUTO).then_some(self.readers.as_slice());
        variant_parts(&self.forms, &self.writers, set, &self.measure_settings())
    }

    /// The settings of the measure that name a variant, each with its value and its default.
    fn measure_settings(&self) -> [(&'static str, u64, u64); 8] {
        [
            ("column", self.column_length, DEFAULT_COLUMN_LENGTH),
            ("rate", self.rate_hz, DEFAULT_RATE_HZ),
            ("seed", self.seed, DEFAULT_SEED),
            ("passes", self.passes, DEFAULT_PASSES),
            ("rounds", self.rounds, DEFAULT_ROUNDS),
            ("warmup", self.warmup_passes, DEFAULT_WARMUP_PASSES),
            (
                "warmup-limit",
                self.warmup_limit_ms,
                DEFAULT_WARMUP_LIMIT_MS,
            ),
            ("series-limit", self.series_limit_s, DEFAULT_SERIES_LIMIT_S),
        ]
    }

    /// The parameters of the launch of `readers` readers, as the timed program reads them.
    pub fn params(&self, readers: u64) -> Value {
        json!({
            "readers": readers,
            "forms": self.forms,
            "writers": self.writers,
            "column_length": self.column_length,
            "warmup_passes": self.warmup_passes,
            "warmup_limit_ms": self.warmup_limit_ms,
            "passes": self.passes,
            "rounds": self.rounds,
            "series_limit_ms": self.series_limit_s.saturating_mul(MS_PER_SECOND),
            "rate_hz": self.rate_hz,
            "seed": self.seed,
            "clock_changes": self.clock_changes,
        })
    }

    /// The settings as the result writes them.
    pub fn written(&self) -> Value {
        json!({
            "forms": self.forms,
            "writers": self.writers,
            "readers": self.readers,
            "readers_from": self.readers_from,
            "topology": {
                "logical_processors": self.topology.logical,
                "fastest_level_logical_processors": self.topology.fastest,
                "read_with": self.topology.read_with,
                "levels_read": self.topology.levels_read,
                "cache_line_bytes": self.topology.cache_line.as_ref().ok(),
                "cache_line_unread": self.topology.cache_line.as_ref().err(),
                "cache_line_read_with": self.topology.cache_line_read_with,
                "caches": self.topology.caches,
                "page_bytes": self.topology.page.as_ref().ok(),
                "page_unread": self.topology.page.as_ref().err(),
            },
            "column_length": self.column_length,
            "rate_hz": self.rate_hz,
            "passes": self.passes,
            "warmup_passes": self.warmup_passes,
            "warmup_limit_ms": self.warmup_limit_ms,
            "rounds": self.rounds,
            "series_limit_s": self.series_limit_s,
            "seed": self.seed,
            "clock_changes": self.clock_changes,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(list: &[&str]) -> Vec<String> {
        list.iter().map(|p| (*p).to_owned()).collect()
    }

    #[test]
    fn the_readers_are_one_half_and_all_of_the_fastest_level() {
        assert_eq!(auto_readers(8), [1, 4, 8]);
        assert_eq!(auto_readers(6), [1, 3, 6]);
        assert_eq!(auto_readers(3), [1, 3]);
        assert_eq!(auto_readers(2), [1, 2]);
        assert_eq!(auto_readers(1), [1]);
        assert_eq!(auto_readers(0), [1]);
    }

    #[test]
    fn the_readers_are_read_or_refused() {
        assert!(matches!(readers_in(None, 8), Ok((r, f)) if r == [1, 4, 8] && f == AUTO));
        assert!(matches!(readers_in(Some("8,1,8"), 8), Ok((r, _)) if r == [1, 8]));
        assert!(matches!(readers_in(Some("0"), 8), Err(Stop::Usage(_))));
        assert!(matches!(readers_in(Some("two"), 8), Err(Stop::Usage(_))));
    }

    #[test]
    fn names_are_kept_in_the_order_of_the_demand_or_refused() {
        assert!(matches!(names_in("X", "R4,R0,R4", &FORMS), Ok(n) if n == ["R0", "R4"]));
        assert!(matches!(names_in("X", "R5", &FORMS), Err(Stop::Usage(_))));
    }

    /// One cache of a kind present that gives no line while its size is read is a line unread,
    /// though the others give one; every size and line unread too; otherwise the widest line.
    #[test]
    fn one_cache_without_its_line_is_a_line_unread() {
        let read = |kind: &str, name: &'static str, size, line| (kind.to_owned(), name, size, line);
        let full = [
            read("Performance", "L1 data", 131_072, 128),
            read("Efficiency", "L2", 4_194_304, 64),
        ];
        assert_eq!(widest_line(&full), Ok(128));
        let one_missing = [
            read("Performance", "L1 data", 131_072, 128),
            read("Efficiency", "L2", 4_194_304, 0),
        ];
        assert!(widest_line(&one_missing).err().is_some_and(|why| {
            why.contains("the L2 cache of the Efficiency cores (4194304 bytes) but no line")
        }));
        // A cache whose size is not read either gives no line: it says nothing.
        let size_unread = [
            read("Performance", "L1 data", 131_072, 128),
            read("Performance", "L2", 0, 0),
        ];
        assert_eq!(widest_line(&size_unread), Ok(128));
        assert!(widest_line(&[read("Performance", "L2", 0, 0)]).is_err());
        assert!(widest_line(&[]).is_err());
    }

    /// The line read by `sysctl` on macOS: a whole number of bytes; a failed reading, a text
    /// that is no number, or zero is a line not read, never a guess.
    #[test]
    fn the_line_of_sysctl_is_read_or_said_unread() {
        assert_eq!(line_from_sysctl(Ok("128\n".to_owned())), Ok(128));
        assert!(
            line_from_sysctl(Err("no such control".to_owned()))
                .err()
                .is_some_and(|why| why.contains("no such control"))
        );
        assert!(line_from_sysctl(Ok("0".to_owned())).is_err());
        assert!(line_from_sysctl(Ok("lines".to_owned())).is_err());
    }

    /// On macOS the line is read by the bench, never taken from `gdt-cpus`, which guesses 64
    /// when it cannot read it; on this machine, a line is read.
    #[test]
    fn the_line_is_read_by_the_bench_on_macos() {
        let read = topology();
        if cfg!(target_os = "macos") {
            assert_eq!(read.cache_line_read_with, CACHE_LINE_ON_MACOS);
            assert!(read.cache_line.is_ok(), "{:?}", read.cache_line);
        } else {
            assert_eq!(read.cache_line_read_with, CACHE_LINE_ELSEWHERE);
        }
    }

    /// The bench's own count of the changes of the clock is bounded as the setting every bench
    /// takes, and a value past the bound is refused by the bench's own name.
    #[test]
    fn a_count_of_clock_changes_past_its_bound_is_refused_by_its_name() {
        let past = (bench_runner::MOST_CLOCK_STEP_CHANGES + 1).to_string();
        let table = |name: &str| Ok((name == CLOCK_CHANGES).then(|| past.clone()));
        let refused =
            clock_changes(&table).map_err(|stop| (stop.code(), stop.message().to_owned()));
        assert!(
            matches!(&refused, Err((bench_runner::EXIT_USAGE, m)) if m.starts_with(CLOCK_CHANGES)),
            "{refused:?}"
        );
    }

    #[test]
    fn rounds_past_the_passes_are_refused() {
        assert!(rounds_within_passes(5, 100).is_ok());
        assert!(rounds_within_passes(5, 5).is_ok());
        assert!(matches!(rounds_within_passes(6, 5), Err(Stop::Usage(_))));
    }

    #[test]
    fn a_variant_never_takes_the_published_name() {
        let named = |forms: &[&str], writers: &[&str], readers: Option<&[u64]>| {
            bench_runner::variant_name(
                "bench/resultats/P1/prep-reglages-lecture.json",
                &variant_parts(&texts(forms), &texts(writers), readers, &[]),
            )
        };
        assert_eq!(
            named(&FORMS, &WRITERS, None),
            "bench/resultats/P1/prep-reglages-lecture.json"
        );
        assert_eq!(
            named(&["R0", "R1"], &WRITERS, None),
            "bench/resultats/P1/prep-reglages-lecture-r0-r1.json"
        );
        assert_eq!(
            named(&FORMS, &["none"], Some(&[1, 8])),
            "bench/resultats/P1/prep-reglages-lecture-none-readers-1-8.json"
        );
        // A setting of the measure off its default names the result; at its default, not.
        let measure = [("column", 100_000, 1_000_000), ("passes", 100, 100)];
        assert_eq!(
            variant_parts(&texts(&FORMS), &texts(&WRITERS), None, &measure),
            ["column-100000"]
        );
    }
}
