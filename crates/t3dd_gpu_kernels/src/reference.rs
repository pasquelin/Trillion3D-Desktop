//! What each kernel computes, on the processor: the plain writing of its result, item after item,
//! against which the tests compare the card. Code of the tests alone.

use crate::format::{DRAW_WORDS, RECORD_WORDS};

/// The exclusive prefix sum of `items` into `sums`, wrapping at 32 bits: each sum the total of
/// the items before it; with `heads`, one word per item, the sum restarts at each item whose head
/// is not zero, whose sum is zero. `sums` as long as `items`; `heads`, when given, too.
///
/// # Panics
///
/// When the slices differ in length: a fault of the caller.
pub(crate) fn exclusive_scan(items: &[u32], heads: Option<&[u32]>, sums: &mut [u32]) {
    assert_eq!(items.len(), sums.len(), "one sum per item");
    if let Some(heads) = heads {
        assert_eq!(items.len(), heads.len(), "one head per item");
    }
    let mut running = 0_u32;
    for (at, (item, sum)) in items.iter().zip(sums.iter_mut()).enumerate() {
        if heads.is_some_and(|heads| heads[at] != 0) {
            running = 0;
        }
        *sum = running;
        running = running.wrapping_add(*item);
    }
}

/// The stable sort of `keys` by their low `key_bits` bits, ascending, `values` moved with them:
/// two keys equal in those bits keep their order. The plain writing: a stable sort of the pairs.
///
/// # Panics
///
/// When `values` differs from `keys` in length: a fault of the caller.
pub(crate) fn stable_sort_by_bits(keys: &mut [u32], values: Option<&mut [u32]>, key_bits: u32) {
    let mask = if key_bits >= u32::BITS {
        u32::MAX
    } else {
        (1_u32 << key_bits) - 1
    };
    let mut pairs: Vec<(u32, u32)> = match values.as_deref() {
        Some(values) => {
            assert_eq!(keys.len(), values.len(), "one value per key");
            keys.iter().copied().zip(values.iter().copied()).collect()
        }
        None => keys.iter().map(|key| (*key, 0)).collect(),
    };
    // `sort_by_key` is stable: equal keys keep their order.
    pairs.sort_by_key(|(key, _)| key & mask);
    for (key, (sorted, _)) in keys.iter_mut().zip(&pairs) {
        *key = *sorted;
    }
    if let Some(values) = values {
        for (value, (_, sorted)) in values.iter_mut().zip(&pairs) {
            *value = *sorted;
        }
    }
}

/// The compaction of `records` (one of [`RECORD_WORDS`] words each: the pipeline, then the four
/// words of a draw) into `draws` (one of [`DRAW_WORDS`] words each), in their order: a record is
/// kept when its pipeline is under `bound` and it draws vertices and instances. With `pipelines`,
/// the pipeline of each kept draw. With `zero_tail`, every slot of `draws` and of `pipelines` past
/// the kept ones is zero; without it, those slots are left as they are. The count kept.
///
/// # Panics
///
/// When `draws` holds fewer slots than `records` holds records, or `pipelines` fewer than
/// `draws`: a fault of the caller.
pub(crate) fn compact_args(
    records: &[u32],
    bound: u32,
    draws: &mut [u32],
    mut pipelines: Option<&mut [u32]>,
    zero_tail: bool,
) -> u32 {
    let record_words = RECORD_WORDS as usize;
    let draw_words = DRAW_WORDS as usize;
    let slots = draws.len() / draw_words;
    assert!(records.len() / record_words <= slots, "a slot per record");
    if let Some(pipelines) = pipelines.as_deref() {
        assert!(pipelines.len() >= slots, "a pipeline per slot");
    }
    let mut kept = 0_usize;
    for record in records.chunks_exact(record_words) {
        let (pipeline, draw) = (record[0], &record[1..]);
        if pipeline < bound && draw[0] != 0 && draw[1] != 0 {
            draws[kept * draw_words..(kept + 1) * draw_words].copy_from_slice(draw);
            if let Some(pipelines) = pipelines.as_deref_mut() {
                pipelines[kept] = pipeline;
            }
            kept += 1;
        }
    }
    if zero_tail {
        draws[kept * draw_words..slots * draw_words].fill(0);
        if let Some(pipelines) = pipelines {
            pipelines[kept..slots].fill(0);
        }
    }
    t3dd_base::saturated_u32(kept)
}

/// The encoding of `records` into `draws`, each at the place of its record: the words of one that is
/// drawn, its pipeline under `bound` and its vertices and instances not zero, zeros everywhere else.
///
/// # Panics
///
/// When `draws` holds fewer slots than `records` holds records: a fault of the caller.
pub(crate) fn encode_args(records: &[u32], bound: u32, draws: &mut [u32]) {
    let record_words = RECORD_WORDS as usize;
    let draw_words = DRAW_WORDS as usize;
    let slots = draws.len() / draw_words;
    assert!(records.len() / record_words <= slots, "a slot per record");
    draws.fill(0);
    let places = draws.chunks_exact_mut(draw_words);
    for (record, place) in records.chunks_exact(record_words).zip(places) {
        let (pipeline, draw) = (record[0], &record[1..]);
        if pipeline < bound && draw[0] != 0 && draw[1] != 0 {
            place.copy_from_slice(draw);
        }
    }
}

#[cfg(test)]
mod tests;
