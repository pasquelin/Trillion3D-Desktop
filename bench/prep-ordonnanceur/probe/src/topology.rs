//! Part E: what reading the topology and the energy state costs, and what it reads.
//!
//! Each read is timed alone, many times, after a few reads not kept; its allocations are
//! those of the whole process over the kept reads, divided by their number. The keys of
//! `sysctl` a timed read takes are named and opened before it (as the design's service task
//! would hold them): the time is that of reading them. The values read are published too: E2
//! compares them with the low power mode on.

use crate::args::Args;
use crate::platform;
use crate::stats::{allocations, summary};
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
    read_key("hw.nperflevels")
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

/// `reads` timings of `read`, after `warmup` not kept, and the allocations per read.
fn time(reads: usize, warmup: usize, read: &mut dyn FnMut() -> bool) -> Value {
    for _ in 0..warmup {
        black_box(read());
    }
    let mut took = Vec::with_capacity(reads);
    let mut failed = 0_usize;
    let before = allocations();
    for _ in 0..reads {
        let start = Instant::now();
        let ok = read();
        took.push(start.elapsed().as_nanos() as f64 / 1e3);
        failed += usize::from(!ok);
    }
    let allocated = allocations() - before;
    json!({
        "reads": reads,
        "failed": failed,
        "microseconds": summary(&mut took),
        "allocations_per_read": allocated as f64 / reads.max(1) as f64,
    })
}

pub fn run(args: &mut Args) -> Result<Value, String> {
    let reads: usize = args.value("reads")?;
    let warmup: usize = args.value("warmup-reads")?;
    let measure_costs = args.flag("costs")?;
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
        "hw.nperflevels",
        "hw.cachelinesize",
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
        json!(std::thread::available_parallelism().map_or(0, |n| n.get())),
    );
    values.insert("energy".to_owned(), platform::energy());

    let costs = if measure_costs {
        // What the start-up reads: the count of levels, the cache line, every key of every
        // level.
        let mut start_up_names = vec!["hw.nperflevels".to_owned(), "hw.cachelinesize".to_owned()];
        start_up_names.extend(every_level_key.iter().cloned());
        let start_up = Keys::open(&start_up_names);
        let level0 = Keys::open(&["hw.perflevel0.logicalcpu".to_owned()]);
        let available = Keys::open(&level_keys);
        json!({
            "gdt_cpus_detect": time(reads, warmup, &mut || gdt_cpus::CpuInfo::detect().is_ok()),
            "available_parallelism": time(reads, warmup, &mut || std::thread::available_parallelism().is_ok()),
            "sysctl_all_level_keys": time(reads, warmup, &mut || start_up.read()),
            "sysctl_perflevel0_logicalcpu": time(reads, warmup, &mut || level0.read()),
            "class_read_back": time(reads, warmup, &mut || black_box(platform::read_class_raw()) != i64::MIN as isize),
            "thermal_state": time(reads, warmup, &mut || black_box(platform::thermal_state_raw()) >= 0),
            "low_power_mode": time(reads, warmup, &mut || { black_box(platform::low_power_mode()); true }),
            "active_processor_count": time(reads, warmup, &mut || black_box(platform::active_processors()) > 0),
            "full_reread": time(reads, warmup, &mut || reread(&available)),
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
        "timed_keys": "named and opened before the timed reads (sysctl::Ctl::new), read by value",
        "values": values,
        "costs": costs,
    }))
}
