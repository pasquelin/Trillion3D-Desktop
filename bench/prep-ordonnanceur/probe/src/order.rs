//! The order in which a part runs its series: drawn from a seed that the bench's command gives
//! and writes in the result, so that no candidate always runs first and a run can be replayed.
//! The command includes this file too (`src/main.rs`, for the order of A5): one shuffle for both.
//! The sequence is the one of the generator every bench shares (`bench_runner::SplitMix64`).

use bench_runner::SplitMix64;

/// `items` shuffled in place (Fisher and Yates) by the sequence of `seed`.
pub fn shuffle<T>(items: &mut [T], seed: u64) {
    let mut rng = SplitMix64::new(seed);
    for last in (1..items.len()).rev() {
        // At most `last`, which is an index: the conversion drops nothing.
        let other = rng.below(last as u64 + 1) as usize;
        items.swap(last, other);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_seed_gives_one_order_of_the_same_items() {
        let shuffled = |seed| {
            let mut items: Vec<u32> = (0..20).collect();
            shuffle(&mut items, seed);
            items
        };
        assert_eq!(shuffled(7), shuffled(7));
        assert_ne!(shuffled(7), shuffled(8));
        let mut sorted = shuffled(7);
        sorted.sort_unstable();
        assert_eq!(sorted, (0..20).collect::<Vec<_>>());
    }
}
