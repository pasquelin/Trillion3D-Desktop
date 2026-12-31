//! Part F: hash tables. `hashbrown` with its default hasher (`foldhash`), the standard
//! library's table (SipHash 1-3, random keys), and `hashbrown` with `rustc-hash`'s hasher.

use crate::Timing;
use crate::fields;
use crate::harness::{Job, Record, laid_out, split};
use bench_runner::ParamsReader;
use bench_runner::SplitMix64;
use serde_json::json;
use std::collections::HashSet;
use std::hash::{BuildHasher, Hash};
use std::hint::black_box;
use std::rc::Rc;
use std::time::{Duration, Instant};

const CANDIDATES: [&str; 3] = [
    fields::HASHBROWN_FOLDHASH,
    fields::STD_SIPHASH,
    fields::HASHBROWN_RUSTC_HASH,
];
const OPERATIONS: [&str; 3] = ["insert", "lookup_hit", "lookup_miss"];

/// What the bench asks of a table.
trait Table<K> {
    fn make() -> Self;
    fn put(&mut self, key: K, value: u64);
    fn find(&self, key: &K) -> Option<u64>;
}

impl<K: Hash + Eq, S: BuildHasher + Default> Table<K> for hashbrown::HashMap<K, u64, S> {
    fn make() -> Self {
        Self::default()
    }
    fn put(&mut self, key: K, value: u64) {
        self.insert(key, value);
    }
    fn find(&self, key: &K) -> Option<u64> {
        self.get(key).copied()
    }
}

impl<K: Hash + Eq> Table<K> for std::collections::HashMap<K, u64> {
    fn make() -> Self {
        Self::new()
    }
    fn put(&mut self, key: K, value: u64) {
        self.insert(key, value);
    }
    fn find(&self, key: &K) -> Option<u64> {
        self.get(key).copied()
    }
}

/// The keys of a size: present ones, in their order of insertion; the same in their shuffled
/// order of lookup, laid out once when drawn, so that the timed lookups read them in turn, like
/// the absent ones (no random read of a key in the lookups that hit alone); and absent ones.
struct Keys<K> {
    present: Vec<K>,
    hits: Vec<K>,
    absent: Vec<K>,
}

fn draw_keys<K: Hash + Eq + Copy>(
    n: usize,
    rng: &mut SplitMix64,
    make: impl Fn(&mut SplitMix64) -> K,
) -> Keys<K> {
    let mut seen = HashSet::with_capacity(2 * n);
    let mut all = Vec::with_capacity(2 * n);
    while all.len() < 2 * n {
        let key = make(rng);
        if seen.insert(key) {
            all.push(key);
        }
    }
    let absent = all.split_off(n);
    let mut hits = Vec::with_capacity(n);
    laid_out(&all, &rng.order(n), &mut hits);
    Keys {
        present: all,
        hits,
        absent,
    }
}

fn key32(rng: &mut SplitMix64) -> [u8; 32] {
    let mut key = [0u8; 32];
    for chunk in key.chunks_mut(8) {
        chunk.copy_from_slice(&rng.next_u64().to_le_bytes());
    }
    key
}

/// The cases of part F, as one group.
pub fn cases<'a>(p: &ParamsReader, timing: &'a Timing) -> Result<Vec<(Record, Job<'a>)>, String> {
    let seed = p.whole(fields::SEED)?;
    let mut out: Vec<(Record, Job<'a>)> = Vec::new();
    for &n in &p.counts(fields::F_COUNTS)? {
        let mut rng = SplitMix64::labelled(seed, &format!("part F u64 {n}"));
        let small = Rc::new(draw_keys(n, &mut rng, SplitMix64::next_u64));
        let mut rng = SplitMix64::labelled(seed, &format!("part F 32 bytes {n}"));
        let wide = Rc::new(draw_keys(n, &mut rng, key32));
        for candidate in CANDIDATES {
            let params = json!({ fields::COUNT: n, "key": "u64" });
            let case = candidate_job(candidate, small.clone(), timing);
            out.push((Record::new(fields::F, candidate, params), case));
            let params = json!({ fields::COUNT: n, "key": "32 bytes" });
            let case = candidate_job(candidate, wide.clone(), timing);
            out.push((Record::new(fields::F, candidate, params), case));
        }
    }
    Ok(out)
}

/// The job of `candidate` on keys of type `K`.
fn candidate_job<'a, K: Hash + Eq + Copy + 'a>(
    candidate: &str,
    keys: Rc<Keys<K>>,
    timing: &'a Timing,
) -> Job<'a> {
    match candidate {
        fields::HASHBROWN_FOLDHASH => job::<K, hashbrown::HashMap<K, u64>>(keys, timing),
        fields::STD_SIPHASH => job::<K, std::collections::HashMap<K, u64>>(keys, timing),
        _ => job::<K, hashbrown::HashMap<K, u64, rustc_hash::FxBuildHasher>>(keys, timing),
    }
}

fn job<'a, K: Hash + Eq + Copy + 'a, T: Table<K> + 'a>(
    keys: Rc<Keys<K>>,
    t: &'a Timing,
) -> Job<'a> {
    Box::new(move |record, round| {
        let samples = split(t.samples, t.rounds, round);
        let start = Instant::now();
        while start.elapsed() < t.warmup {
            sequence::<K, T>(&keys)?;
        }
        let mut per_op: Vec<Vec<f64>> = vec![Vec::with_capacity(samples); OPERATIONS.len()];
        let n = keys.present.len().max(1) as f64;
        // The fewest sequences a sample held: the resolution of the coarsest sample.
        let mut fewest = u32::MAX;
        for _ in 0..samples {
            let mut total = [Duration::ZERO; OPERATIONS.len()];
            let mut reps = 0u32;
            let start = Instant::now();
            while reps == 0 || start.elapsed() < t.sample {
                for (sum, d) in total.iter_mut().zip(sequence::<K, T>(&keys)?) {
                    *sum += d;
                }
                reps += 1;
            }
            fewest = fewest.min(reps);
            for (list, d) in per_op.iter_mut().zip(total) {
                list.push(d.as_nanos() as f64 / (f64::from(reps) * n));
            }
        }
        for (name, list) in OPERATIONS.iter().zip(&per_op) {
            let metric = format!("{name}_ns_per_op");
            record.samples(&metric, "ns", list);
            record.resolution(&metric, t.clock_step_ns / (f64::from(fewest) * n));
        }
        Ok(())
    })
}

/// A fresh table filled with every present key (no reservation: its growth is part of the
/// insertion), then every present key looked up in a shuffled order, then every absent key.
fn sequence<K: Hash + Eq + Copy, T: Table<K>>(keys: &Keys<K>) -> Result<[Duration; 3], String> {
    let mut table = T::make();
    let start = Instant::now();
    for (i, key) in keys.present.iter().enumerate() {
        table.put(*key, i as u64);
    }
    let insert = start.elapsed();
    let start = Instant::now();
    let mut found = 0u64;
    for key in &keys.hits {
        found += table.find(key).map_or(0, |_| 1);
    }
    let hit = start.elapsed();
    let start = Instant::now();
    let mut missed = 0u64;
    for key in &keys.absent {
        missed += table.find(key).map_or(1, |_| 0);
    }
    let miss = start.elapsed();
    let n = keys.present.len() as u64;
    if black_box(found) != n || black_box(missed) != n {
        return Err(format!("part F: {found} found and {missed} missed of {n}"));
    }
    drop(table);
    Ok([insert, hit, miss])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hits_are_the_present_keys_laid_out_in_a_shuffled_order() {
        let mut rng = SplitMix64::labelled(7, "test");
        let keys = draw_keys(100, &mut rng, SplitMix64::next_u64);
        let sorted = |v: &[u64]| {
            let mut v = v.to_vec();
            v.sort_unstable();
            v
        };
        // The same keys, laid out in another order than their insertion's: the timed lookups
        // read them in turn, not through a random index.
        assert_eq!(sorted(&keys.hits), sorted(&keys.present));
        assert_ne!(keys.hits, keys.present);
        assert!(keys.absent.iter().all(|k| !keys.present.contains(k)));
        assert!(sequence::<u64, hashbrown::HashMap<u64, u64>>(&keys).is_ok());
    }
}
