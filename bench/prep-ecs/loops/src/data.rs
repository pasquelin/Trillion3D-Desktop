//! The inputs of the loads, drawn before any measure from a fixed seed: every candidate is
//! given the same values, in the same order.

use crate::components::{Health, Position, TAGS, Velocity};
use bench_runner::{SplitMix64, order_by, shuffle_by};
use serde_json::{Value, json};

/// SplitMix64: a small generator with a fixed sequence for a seed. Each load draws from its
/// own stream, the seed mixed with the load's name.
pub struct Rng(SplitMix64);

impl Rng {
    pub fn new(seed: u64, stream: &str) -> Rng {
        // FNV-1a of the name, mixed into the seed: a stream per load.
        let name = bench_runner::fnv1a(bench_runner::FNV_OFFSET_BASIS, stream.as_bytes());
        Rng(SplitMix64::new(seed ^ name))
    }

    pub fn next_u64(&mut self) -> u64 {
        self.0.next_u64()
    }

    /// A number in `[0, 1)`, from the 53 high bits.
    pub fn unit(&mut self) -> f64 {
        self.0.unit()
    }

    /// A whole number below `bound` (at least 1), by multiplication: no division in the loop.
    pub fn below(&mut self, bound: usize) -> usize {
        rank_of(self.next_u64(), bound)
    }

    /// A number in `[low, high]`, in single precision: `high` itself may come out, when the
    /// product rounds up.
    pub fn range(&mut self, low: f32, high: f32) -> f32 {
        low + (high - low) * self.unit() as f32
    }

    /// A magnitude in `[low, high]` with a random sign.
    pub fn signed(&mut self, low: f32, high: f32) -> f32 {
        let m = self.range(low, high);
        if self.next_u64() & 1 == 0 { m } else { -m }
    }

    /// `order` shuffled in place ([`shuffle_by`]), each place drawn by [`Rng::below`].
    pub fn shuffle(&mut self, order: &mut [usize]) {
        shuffle_by(order, |n| self.below(n));
    }

    /// The indices `0..n` in a shuffled order, each place drawn by [`Rng::below`].
    pub fn permutation(&mut self, n: usize) -> Vec<usize> {
        order_by(n, |bound| self.below(bound))
    }

    /// `count` distinct indices below `n`, in a shuffled order.
    pub fn pick(&mut self, n: usize, count: usize) -> Vec<usize> {
        let mut order = self.permutation(n);
        order.truncate(count.min(n));
        order
    }
}

/// The rank in `0..len` given by a drawn number (`len` at least 1), by multiplication: no
/// division, the same rank for the same draw.
#[inline(always)]
pub fn rank_of(draw: u64, len: usize) -> usize {
    ((u128::from(draw) * len as u128) >> 64) as usize
}

/// Ranges of the drawn values. Positions stay away from zero's sign (no `-0.0`, which an
/// addition of zero would turn into `+0.0`: a row that must keep its value would change).
const POSITION_RANGE: (f32, f32) = (1.0, 1000.0);
const VELOCITY_RANGE: (f32, f32) = (1.0, 10.0);
const HEALTH_RANGE: (f32, f32) = (1.0, 100.0);

/// The entities of a load, in the order every candidate creates them.
pub struct Population {
    pub positions: Vec<Position>,
    pub velocities: Vec<Velocity>,
    pub healths: Vec<Health>,
    /// The tag of each entity (below [`TAGS`]), for the loads on 64 archetypes.
    pub tags: Vec<usize>,
}

impl Population {
    pub fn draw(n: usize, seed: u64, stream: &str) -> Population {
        let mut rng = Rng::new(seed, stream);
        let mut positions = Vec::with_capacity(n);
        let mut velocities = Vec::with_capacity(n);
        let mut healths = Vec::with_capacity(n);
        let mut tags = Vec::with_capacity(n);
        let (pl, ph) = POSITION_RANGE;
        let (vl, vh) = VELOCITY_RANGE;
        for _ in 0..n {
            positions.push(Position {
                x: rng.signed(pl, ph),
                y: rng.signed(pl, ph),
                z: rng.signed(pl, ph),
            });
            velocities.push(Velocity {
                x: rng.signed(vl, vh),
                y: rng.signed(vl, vh),
                z: rng.signed(vl, vh),
            });
            healths.push(Health(rng.range(HEALTH_RANGE.0, HEALTH_RANGE.1)));
            tags.push(rng.below(TAGS));
        }
        Population {
            positions,
            velocities,
            healths,
            tags,
        }
    }

    pub fn len(&self) -> usize {
        self.positions.len()
    }

    /// The same entities, `fraction` of them (spread over the whole population) moving and
    /// the others with a zero velocity: they write back the same value (B2).
    pub fn with_moving_fraction(mut self, fraction: f64, seed: u64, stream: &str) -> Population {
        let n = self.len();
        // Rounded to the nearest whole entity: the count the load announces.
        let moving = (n as f64 * fraction).round() as usize;
        let mut rng = Rng::new(seed, stream);
        let mut keep = vec![false; n];
        for i in rng.pick(n, moving) {
            keep[i] = true;
        }
        for (v, k) in self.velocities.iter_mut().zip(keep) {
            if !k {
                *v = Velocity::default();
            }
        }
        self
    }
}

/// Values of a column of `f32` with mixed signs and magnitudes (part F): a sign, and a
/// magnitude whose decimal exponent is drawn in `[-exponent, exponent)`.
pub fn mixed_floats(n: usize, seed: u64, exponent: f64) -> Vec<f32> {
    let mut rng = Rng::new(seed, "F mixed floats");
    (0..n)
        .map(|_| {
            let e = (rng.unit() * 2.0 - 1.0) * exponent;
            // Narrowed on purpose: the column is in single precision.
            let m = (10f64.powf(e) * (1.0 + rng.unit())) as f32;
            if rng.next_u64() & 1 == 0 { m } else { -m }
        })
        .collect()
}

/// A range of coordinates as the protocol writes it: each a magnitude in `range`, its sign drawn.
fn signed_range(range: (f32, f32)) -> String {
    format!(
        "each coordinate a magnitude in [{}, {}] with a random sign",
        range.0, range.1
    )
}

/// The protocol of the inputs, for the result.
pub fn protocol() -> Value {
    json!({
        "generator": "SplitMix64, one stream per load (the seed mixed with the load's name by FNV-1a)",
        "position_range": signed_range(POSITION_RANGE),
        "velocity_range": signed_range(VELOCITY_RANGE),
        "health_range": format!("[{}, {}]", HEALTH_RANGE.0, HEALTH_RANGE.1),
        "tags": format!("one of {TAGS} tags per entity, uniform"),
        "step": "1/60, its sign alternating from one pass to the next",
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stream_is_the_same_for_a_seed_and_differs_by_name() {
        let (mut first, mut second) = (Rng::new(7, "x"), Rng::new(7, "x"));
        let a: Vec<u64> = (0..4).map(|_| first.next_u64()).collect();
        let b: Vec<u64> = (0..4).map(|_| second.next_u64()).collect();
        assert_eq!(a, b);
        assert!(a.windows(2).all(|w| w[0] != w[1]));
        assert_ne!(Rng::new(7, "x").next_u64(), Rng::new(7, "y").next_u64());
    }

    #[test]
    fn a_permutation_holds_every_index_once() {
        let mut p = Rng::new(1, "p").permutation(1000);
        p.sort_unstable();
        assert_eq!(p, (0..1000).collect::<Vec<_>>());
    }

    #[test]
    fn a_smaller_population_is_the_start_of_a_larger_one() {
        let small = Population::draw(10, 3, "s");
        let large = Population::draw(20, 3, "s");
        assert_eq!(small.positions[..], large.positions[..10]);
        assert_eq!(small.tags[..], large.tags[..10]);
    }

    #[test]
    fn the_moving_fraction_is_kept() {
        let p = Population::draw(1000, 3, "m").with_moving_fraction(0.01, 3, "m");
        let moving = p
            .velocities
            .iter()
            .filter(|v| **v != Velocity::default())
            .count();
        assert_eq!(moving, 10);
        assert!(p.positions.iter().all(|q| q.x.abs() >= POSITION_RANGE.0));
    }
}
