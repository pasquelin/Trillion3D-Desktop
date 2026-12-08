//! The place of a rank in a table grown by segments that double: written once for every such
//! table of the engine (the tracks of the commands, the stages of a conductor, the graphs of the
//! scheduler), each keeping its own segments.

/// The segment of `rank` in a table whose first segment holds `first` places (at least one) and
/// each next segment twice the one before, and its place in that segment. Segment `s` holds
/// `first << s` places, from the rank `first × (2^s − 1)`. The count of the ranks saturates: the
/// largest rank, `usize::MAX`, out of reach of every table, gives the last segment, never a
/// panic.
#[inline]
#[must_use]
pub fn doubling_segment(rank: usize, first: usize) -> (usize, usize) {
    let first = first.max(1);
    let segment = (rank / first).saturating_add(1).ilog2();
    let start = first * ((1_usize << segment) - 1);
    (segment as usize, rank - start)
}

#[cfg(test)]
mod tests {
    use super::doubling_segment;

    #[test]
    fn each_rank_has_one_place_in_its_segment() {
        for first in [1, 2, 3, 8] {
            let mut expected = (0, 0);
            for rank in 0..1_000 {
                assert_eq!(doubling_segment(rank, first), expected, "{rank} of {first}");
                expected.1 += 1;
                if expected.1 == first << expected.0 {
                    expected = (expected.0 + 1, 0);
                }
            }
        }
        assert_eq!(doubling_segment(0, 0), (0, 0));
        let last = usize::BITS as usize - 1;
        assert_eq!(
            doubling_segment(usize::MAX, 1),
            (last, usize::MAX - ((1_usize << last) - 1))
        );
    }
}
