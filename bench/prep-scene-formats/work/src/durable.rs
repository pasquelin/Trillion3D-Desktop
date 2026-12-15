//! Q-SC6: a safe save on the machine's volume. N files written under a temporary name, made
//! durable, then renamed; the time of the whole, per way of making them durable.
//!
//! On an Apple platform, `File::sync_all` and `File::sync_data` both issue
//! `fcntl(F_FULLFSYNC)` (established in the design §3.13, not measured here); `rustix::fs::fsync`
//! issues a plain `fsync`.

use crate::data::Rng;
use crate::fields;
use bench_runner::io_failed_on;
use serde_json::{Value, json};
use std::fs::{self, File};
use std::io::Write as _;
use std::os::unix::fs::FileExt as _;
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
    (fields::FULL, Way::Full),
    (fields::ONCE, Way::Once),
    (fields::NONE, Way::None),
    (fields::FULL_FOLDER, Way::FullAndFolder),
    (fields::ONCE_FOLDER, Way::OnceAndFolder),
];

impl Way {
    fn folder(self) -> bool {
        matches!(self, Way::FullAndFolder | Way::OnceAndFolder)
    }
}

/// The extensions of a file of a save: written under the first, renamed to the second.
const TEMPORARY: &str = "tmp";
const SAVED: &str = fields::TOML;

fn slice(dir: &Path, k: usize, extension: &str) -> PathBuf {
    dir.join(format!("slice-{k}.{extension}"))
}

/// One save: the time from the first file created to the last rename (and the folder made
/// durable), in nanoseconds. Each file is closed as soon as it is written and made durable, so
/// that a save holds one file open at a time whatever its count.
fn save(dir: &Path, way: Way, count: usize, content: &[u8]) -> Result<f64, String> {
    let temporary: Vec<PathBuf> = (0..count).map(|k| slice(dir, k, TEMPORARY)).collect();
    let last: Vec<PathBuf> = (0..count).map(|k| slice(dir, k, SAVED)).collect();
    let start = Instant::now();
    for (k, path) in temporary.iter().enumerate() {
        let mut file = File::create(path).map_err(io_failed_on(path))?;
        file.write_all(content).map_err(io_failed_on(path))?;
        match way {
            Way::Full | Way::FullAndFolder => file.sync_all().map_err(io_failed_on(path))?,
            Way::Once | Way::OnceAndFolder => {
                rustix::fs::fsync(&file).map_err(|e| io_failed_on(path)(e.into()))?;
                // The last file is made durable in full: the barrier for the plain `fsync`s
                // before it.
                if k + 1 == count {
                    file.sync_all().map_err(io_failed_on(path))?;
                }
            }
            Way::None => {}
        }
    }
    for (from, to) in temporary.iter().zip(&last) {
        fs::rename(from, to).map_err(io_failed_on(from))?;
    }
    if way.folder() {
        sync_folder(dir).map_err(io_failed_on(dir))?;
    }
    let elapsed = start.elapsed().as_nanos() as f64;
    Ok(elapsed)
}

/// The folder made durable: `sync_all` on it, opened for reading.
fn sync_folder(dir: &Path) -> std::io::Result<()> {
    File::open(dir).and_then(|d| d.sync_all())
}

/// The small file of the folder whose `sync_all` waits for the disk after each save, the
/// folder made durable or not.
const WITNESS: &str = "witness";

/// The witness's content, written again before each of its `sync_all`.
const WITNESS_BYTE: &[u8] = b"\n";

/// After a save, untimed: its files removed, then the writes of everything the system still
/// holds started (`sync`, which does not wait for them: on an Apple platform it may return
/// before they end), the folder made durable when it can be, and last the witness's byte
/// written again and `sync_all` on it (`F_FULLFSYNC`, which empties the disk's queue and waits
/// for it): the one wait that always takes place, the witness having something to make durable
/// whatever the file system skips for a clean file. The next save so starts from a clean disk,
/// whatever this one left in the caches (a `none` save leaves all of its data there).
fn clean_up(dir: &Path, count: usize, folder_syncs: bool, witness: &File) -> Result<(), String> {
    for k in 0..count {
        let path = slice(dir, k, SAVED);
        fs::remove_file(&path).map_err(io_failed_on(&path))?;
    }
    rustix::fs::sync();
    if folder_syncs {
        sync_folder(dir).map_err(io_failed_on(dir))?;
    }
    witness
        .write_all_at(WITNESS_BYTE, 0)
        .and_then(|()| witness.sync_all())
        .map_err(io_failed_on(&dir.join(WITNESS)))
}

pub fn durable(
    dir: &Path,
    counts: &[usize],
    sizes: &[usize],
    warmup_rounds: usize,
    samples: usize,
    order_seed: u64,
) -> Result<Value, String> {
    fs::create_dir_all(dir).map_err(io_failed_on(dir))?;
    // Whether the folder can be made durable at all: when it cannot, the ways (iv) are left
    // out and the result says why.
    let folder = sync_folder(dir);
    let witness_path = dir.join(WITNESS);
    let witness = File::create(&witness_path).map_err(io_failed_on(&witness_path))?;
    let ways: Vec<(&str, Way)> = WAYS
        .iter()
        .copied()
        .filter(|(_, w)| folder.is_ok() || !w.folder())
        .collect();
    let largest = sizes.iter().copied().max().unwrap_or(0);
    let mut rng = Rng::new(order_seed, "durable content");
    let content: Vec<u8> = (0..largest).map(|_| (rng.next_u64() >> 56) as u8).collect();
    let mut configs: Vec<(&str, Way, usize, usize, Vec<f64>)> = Vec::new();
    for &(name, way) in &ways {
        for &count in counts {
            for &size in sizes {
                configs.push((name, way, count, size, Vec::with_capacity(samples)));
            }
        }
    }
    let mut order: Vec<usize> = (0..configs.len()).collect();
    let mut shuffle = Rng::new(order_seed, "order durable");
    for round in 0..warmup_rounds + samples {
        bench_runner::say!("durable round {round}");
        shuffle.shuffle(&mut order);
        for &k in &order {
            let (_, way, count, size, samples) = &mut configs[k];
            let ns = save(dir, *way, *count, &content[..*size])?;
            clean_up(dir, *count, folder.is_ok(), &witness)?;
            if round >= warmup_rounds {
                samples.push(ns);
            }
        }
    }
    drop(witness);
    fs::remove_file(&witness_path).map_err(io_failed_on(&witness_path))?;
    Ok(json!({
        fields::FOLDER: dir.display().to_string(),
        fields::FOLDER_SYNC: match &folder { Ok(()) => json!("ok"), Err(e) => json!(e.to_string()) },
        fields::SAMPLES: samples,
        fields::WARMUP_ROUNDS: warmup_rounds,
        "order_seed": order_seed,
        "content": "pseudo-random bytes, the same for every save",
        fields::AFTER_EACH_SAVE: "untimed: the files removed, then sync() (which starts the writes, it does not wait for them), the folder made durable (sync_all on it, when it can be), and a small witness file of the folder written again (one byte) and made durable (sync_all), the wait for the disk that always takes place, so that the next save starts from a clean disk",
        fields::TIMINGS: configs.iter().map(|(name, _, count, size, samples)| json!({
            fields::ID: format!("{name}/{count}/{size}"),
            fields::WAY: name,
            fields::FILES: count,
            fields::BYTES_PER_FILE: size,
            fields::SAMPLES_NS: samples,
        })).collect::<Vec<_>>(),
    }))
}
