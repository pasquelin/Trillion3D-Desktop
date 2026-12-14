//! Part E: what reading the topology and the energy state costs, and what it reads.
//!
//! Each read is timed many times, after a few reads not kept; its allocations are those of the
//! whole process over the kept reads, divided by their number. A read whose tail a rule reads,
//! and a read the design makes once at start-up, is timed alone (one pair of reads of the clock
//! around one read); the others, shorter than a step of the clock, are timed in batches (one
//! pair around `batch` reads, the time divided by `batch`): their centiles are those of means.
//!
//! The reread of the keys of `sysctl` by the design's service task holds its keys opened: those
//! two reads open their keys before they are timed. The reading at start-up opens its keys
//! once: it is timed with the opening, as the detection of `gdt-cpus` is with its whole search.
//! Reading an opened key is not a bare read: `Ctl::value()` of `sysctl` 0.7.1 makes three
//! system calls (its type and format, the size of its value, the value) and about five
//! allocations per key. The values read are published too: E2 compares them with the low power
//! mode on. Nothing here changes the low power mode or any setting of the system: it is read.

use crate::fields;
use crate::platform;
use crate::stats::{allocations, summary};
use bench_runner::arguments::Args;
use serde_json::{Value, json};
use std::hint::black_box;
use std::time::Instant;
use sysctl::Sysctl;

/// The keys of one level of cores, read by the full reading of the topology.
const LEVEL_KEYS: [&str; 8] = [
    "name",
    "physicalcpu",
    "physicalcpu_max",
    "logicalcpu",
    "logicalcpu_max",
    "l1dcachesize",
    "l2cachesize",
    "cpusperl2",
];

fn read_key(name: &str) -> Result<String, String> {
    sysctl::Ctl::new(name)
        .and_then(|ctl| ctl.value_string())
        .map_err(|e| format!("{name}: {e}"))
}

/// A value read, or its error, as the result writes it.
fn shown(read: Result<String, String>) -> Value {
    match read {
        Ok(value) => json!(value),
        Err(error) => json!({ "error": error }),
    }
}

/// Keys of `sysctl`, opened before they are timed; those that do not open, counted.
struct Keys {
    opened: Vec<sysctl::Ctl>,
    missing: usize,
}

impl Keys {
    fn open(names: &[String]) -> Keys {
        let opened: Vec<sysctl::Ctl> = names
            .iter()
            .filter_map(|name| sysctl::Ctl::new(name).ok())
            .collect();
        let missing = names.len() - opened.len();
        Keys { opened, missing }
    }

    /// Reads every key (`value`, not turned to text); whether all were there and read.
    fn read(&self) -> bool {
        let mut ok = self.missing == 0;
        for ctl in &self.opened {
            ok &= ctl.value().is_ok();
        }
        ok
    }
}

fn levels() -> usize {
    read_key(bench_runner::CORE_LEVELS_KEY)
        .ok()
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(0)
}

/// The reading the design's service task does at its cadence: the cores available on each
/// level, the thermal state, the low power mode.
fn reread(available: &Keys) -> bool {
    let ok = available.read();
    black_box(platform::thermal_state_raw());
    black_box(platform::low_power_mode());
    ok
}

/// `reads` timings of `batch` reads each (`batch` at least 1), after `warmup` timings not kept:
/// each timing is the time of its batch divided by `batch`, and the allocations are per read.
fn time(reads: usize, warmup: usize, batch: usize, read: &mut dyn FnMut() -> bool) -> Value {
    for _ in 0..warmup * batch {
        black_box(read());
    }
    let mut took = Vec::with_capacity(reads);
    let mut failed = 0_usize;
    let before = allocations();
    for _ in 0..reads {
        let start = Instant::now();
        for _ in 0..batch {
            failed += usize::from(!read());
        }
        took.push(start.elapsed().as_nanos() as f64 / 1e3 / batch as f64);
    }
    let allocated = allocations() - before;
    json!({
        fields::READS: reads,
        "reads_per_timing": batch,
        "failed": failed,
        fields::MICROSECONDS: summary(&mut took),
        "allocations_per_read": allocated as f64 / (reads * batch).max(1) as f64,
    })
}

pub fn run(args: &Args) -> Result<Value, String> {
    let reads: usize = args.value(fields::READS)?;
    let warmup: usize = args.value(fields::WARMUP_READS)?;
    let batch: usize = args.value(fields::BATCH_READS)?;
    if batch == 0 {
        return Err("--batch-reads must be positive".into());
    }
    let measure_costs = args.flag(fields::COSTS)?;
    let levels = levels();
    // The names, made once: the cores available on each level, and every key of every level.
    let level_keys: Vec<String> = (0..levels)
        .map(|l| format!("hw.perflevel{l}.logicalcpu"))
        .collect();
    let every_level_key: Vec<String> = (0..levels)
        .flat_map(|level| LEVEL_KEYS.map(|key| format!("hw.perflevel{level}.{key}")))
        .collect();

    let mut values = serde_json::Map::new();
    for key in [
        bench_runner::CORE_LEVELS_KEY,
        bench_runner::CACHE_LINE_KEY,
        "hw.ncpu",
        "hw.activecpu",
    ] {
        values.insert(key.to_owned(), shown(read_key(key)));
    }
    for name in &every_level_key {
        values.insert(name.clone(), shown(read_key(name)));
    }
    let detected = gdt_cpus::CpuInfo::detect();
    values.insert(
        "gdt_cpus".to_owned(),
        match &detected {
            Ok(info) => json!({
                "logical_cores": info.num_logical_cores(),
                "physical_cores": info.num_physical_cores(),
                "performance_cores": info.num_performance_cores(),
                "efficiency_cores": info.num_efficiency_cores(),
                "hybrid": info.is_hybrid(),
            }),
            Err(e) => json!({ "error": e.to_string() }),
        },
    );
    values.insert(
        "available_parallelism".to_owned(),
        json!(bench_runner::pair::units().unwrap_or(0)),
    );
    values.insert(fields::ENERGY.to_owned(), platform::energy());

    let costs = if measure_costs {
        // What the start-up reads: the count of levels, the cache line, every key of every
        // level, named before the timing; the keys are opened in it.
        let mut start_up_names = vec![
            bench_runner::CORE_LEVELS_KEY.to_owned(),
            bench_runner::CACHE_LINE_KEY.to_owned(),
        ];
        start_up_names.extend(every_level_key.iter().cloned());
        // The keys of the reread, opened before: the service task holds them.
        let level0 = Keys::open(&[bench_runner::PERFORMANCE_LOGICAL_CORES_KEY.to_owned()]);
        let available = Keys::open(&level_keys);
        // Alone: the reads made once at start-up, and those whose p99 the rule of E reads.
        json!({
            "gdt_cpus_detect": time(reads, warmup, 1, &mut || gdt_cpus::CpuInfo::detect().is_ok()),
            "available_parallelism": time(reads, warmup, 1, &mut || std::thread::available_parallelism().is_ok()),
            "sysctl_all_level_keys": time(reads, warmup, 1, &mut || Keys::open(&start_up_names).read()),
            fields::SYSCTL_PERFLEVEL0_LOGICALCPU: time(reads, warmup, 1, &mut || level0.read()),
            fields::FULL_REREAD: time(reads, warmup, 1, &mut || reread(&available)),
            "class_read_back": time(reads, warmup, batch, &mut || black_box(bench_runner::thread_class_raw()) != i64::MIN as isize),
            "thermal_state": time(reads, warmup, batch, &mut || black_box(platform::thermal_state_raw()) >= 0),
            fields::LOW_POWER_MODE: time(reads, warmup, batch, &mut || { black_box(platform::low_power_mode()); true }),
            "active_processor_count": time(reads, warmup, batch, &mut || black_box(platform::active_processors()) > 0),
        })
    } else {
        Value::Null
    };
    Ok(json!({
        "levels": levels,
        "full_reread_reads": {
            "keys": level_keys,
            "and": ["thermal state", "low power mode"],
        },
        "timed_keys": format!("the keys of the reread (full_reread, {}) named and opened before the timed reads, those of the start-up (sysctl_all_level_keys) named before and opened in them (sysctl::Ctl::new); each read by value, which in sysctl 0.7.1 makes three system calls and about five allocations per key", fields::SYSCTL_PERFLEVEL0_LOGICALCPU),
        "timed_in_batches": "class_read_back, thermal_state, low_power_mode and active_processor_count: one pair of reads of the clock around reads_per_timing reads, the time divided by it; their centiles are those of means",
        fields::VALUES: values,
        fields::COSTS: costs,
    }))
}
