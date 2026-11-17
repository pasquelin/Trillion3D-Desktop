//! Q-SC6: a safe save on the machine's volume. N files written under a temporary name, made
//! durable, then renamed; the time of the whole, per way of making them durable.
//!
//! On an Apple platform, `File::sync_all` and `File::sync_data` both issue
//! `fcntl(F_FULLFSYNC)` (established in the design §3.13, not measured here); `rustix::fs::fsync`
//! issues a plain `fsync`.

use crate::data::Rng;
use crate::timing::Protocol;
use serde_json::{Value, json};
use std::fs::{self, File};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::Instant;

/// The ways of the demand: (i) `full`, (ii) `once`, (iii) `none`, and (iv) the folder made
/// durable after the renames, added to (i) and (ii).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Way {
    Full,
    Once,
    None,
    FullAndFolder,
    OnceAndFolder,
}

const WAYS: [(&str, Way); 5] = [
    ("full", Way::Full),
    ("once", Way::Once),
    ("none", Way::None),
    ("full+folder", Way::FullAndFolder),
    ("once+folder", Way::OnceAndFolder),
];

impl Way {
    fn folder(self) -> bool {
        matches!(self, Way::FullAndFolder | Way::OnceAndFolder)
    }
}

fn io(path: &Path, e: std::io::Error) -> String {
    format!("{}: {e}", path.display())
}

/// One save: the time from the first file created to the last rename (and the folder made
/// durable), in nanoseconds.
fn save(dir: &Path, way: Way, count: usize, content: &[u8]) -> Result<f64, String> {
    let temporary: Vec<PathBuf> = (0..count)
        .map(|k| dir.join(format!("slice-{k}.tmp")))
        .collect();
    let last: Vec<PathBuf> = (0..count)
        .map(|k| dir.join(format!("slice-{k}.toml")))
        .collect();
    let start = Instant::now();
    let mut files = Vec::with_capacity(count);
    for path in &temporary {
        let mut file = File::create(path).map_err(|e| io(path, e))?;
        file.write_all(content).map_err(|e| io(path, e))?;
        match way {
            Way::Full | Way::FullAndFolder => file.sync_all().map_err(|e| io(path, e))?,
            Way::Once | Way::OnceAndFolder => {
                rustix::fs::fsync(&file).map_err(|e| io(path, e.into()))?
            }
            Way::None => {}
        }
        files.push(file);
    }
    if matches!(way, Way::Once | Way::OnceAndFolder)
        && let (Some(file), Some(path)) = (files.last(), temporary.last())
    {
        file.sync_all().map_err(|e| io(path, e))?;
    }
    drop(files);
    for (from, to) in temporary.iter().zip(&last) {
        fs::rename(from, to).map_err(|e| io(from, e))?;
    }
    if way.folder() {
        File::open(dir)
            .and_then(|d| d.sync_all())
            .map_err(|e| io(dir, e))?;
    }
    let elapsed = start.elapsed().as_nanos() as f64;
    for path in &last {
        fs::remove_file(path).map_err(|e| io(path, e))?;
    }
    Ok(elapsed)
}

pub fn durable(
    dir: &Path,
    counts: &[usize],
    sizes: &[usize],
    warmup_rounds: usize,
    p: Protocol,
) -> Result<Value, String> {
    fs::create_dir_all(dir).map_err(|e| io(dir, e))?;
    // Whether the folder can be made durable at all: when it cannot, the ways (iv) are left
    // out and the result says why.
    let folder = File::open(dir).and_then(|d| d.sync_all());
    let ways: Vec<(&str, Way)> = WAYS
        .iter()
        .copied()
        .filter(|(_, w)| folder.is_ok() || !w.folder())
        .collect();
    let largest = sizes.iter().copied().max().unwrap_or(0);
    let mut rng = Rng::new(p.order_seed, "durable content");
    let content: Vec<u8> = (0..largest).map(|_| (rng.next_u64() >> 56) as u8).collect();
    let mut configs: Vec<(&str, Way, usize, usize, Vec<f64>)> = Vec::new();
    for &(name, way) in &ways {
        for &count in counts {
            for &size in sizes {
                configs.push((name, way, count, size, Vec::with_capacity(p.samples)));
            }
        }
    }
    let mut order: Vec<usize> = (0..configs.len()).collect();
    let mut shuffle = Rng::new(p.order_seed, "order durable");
    for round in 0..warmup_rounds + p.samples {
        eprintln!("prep-scene-formats-work: durable round {round}");
        for k in (1..order.len()).rev() {
            order.swap(k, shuffle.below(k + 1));
        }
        for &k in &order {
            let (_, way, count, size, samples) = &mut configs[k];
            let ns = save(dir, *way, *count, &content[..*size])?;
            if round >= warmup_rounds {
                samples.push(ns);
            }
        }
    }
    Ok(json!({
        "folder": dir.display().to_string(),
        "folder_sync": match &folder { Ok(()) => json!("ok"), Err(e) => json!(e.to_string()) },
        "samples": p.samples,
        "warmup_rounds": warmup_rounds,
        "order_seed": p.order_seed,
        "content": "pseudo-random bytes, the same for every save",
        "after_each_save": "the files are removed, untimed",
        "timings": configs.iter().map(|(name, _, count, size, samples)| json!({
            "id": format!("{name}/{count}/{size}"),
            "way": name,
            "files": count,
            "bytes_per_file": size,
            "samples_ns": samples,
        })).collect::<Vec<_>>(),
    }))
}
