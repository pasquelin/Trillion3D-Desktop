//! The nearest triangle not taken yet: an implicit k-d tree over the centres of the triangles of a
//! part, one triangle per node, the node of a range at its middle, split on the widest axis of the
//! range. Each node counts the triangles of its range not taken yet, so that a search skips an
//! emptied branch, and a triangle taken costs one walk from the root.
//!
//! The order is total (coordinate, then rank of the triangle): the same tree, and the same answer,
//! on every run and every thread.

use core::cmp::Ordering;

use t3dd_math::Vec3;

/// A point of space, in metres.
pub(crate) type Point = [f32; t3dd_math::AXES];

/// The tree over the centres of the triangles of a part.
#[derive(Default)]
pub(crate) struct Proximity {
    /// The triangles, in the order of the tree: the node of the range `[low, high)` is at its
    /// middle.
    order: Vec<u32>,
    /// The axis each node splits on.
    axis: Vec<u8>,
    /// The triangles of each node's range not taken yet.
    alive: Vec<u32>,
    /// Where each triangle sits in `order`.
    place: Vec<u32>,
    /// The ranges still to search, reused from one search to the next.
    pending: Vec<Pending>,
    /// The ranges still to split, reused from one build to the next.
    ranges: Vec<(usize, usize)>,
}

/// A range still to search, and the least squared distance its points may have.
#[derive(Clone, Copy)]
struct Pending {
    low: u32,
    high: u32,
    bound: f32,
}

impl Proximity {
    /// Makes the tree over `centres`, one per triangle of the part, in the tables of the last
    /// one.
    pub(crate) fn rebuild(&mut self, centres: &[Point]) {
        let count = centres.len();
        self.order.clear();
        self.order.extend(0..count as u32);
        self.axis.clear();
        self.axis.resize(count, 0);
        self.alive.clear();
        self.alive.resize(count, 0);
        self.place.clear();
        self.place.resize(count, 0);
        self.ranges.clear();
        self.ranges.push((0, count));
        while let Some((low, high)) = self.ranges.pop() {
            if low >= high {
                continue;
            }
            let axis = widest_axis(&self.order[low..high], centres);
            let middle = low + ((high - low) >> 1);
            self.order[low..high]
                .select_nth_unstable_by(middle - low, |&a, &b| compare(centres, axis, a, b));
            self.axis[middle] = axis as u8;
            self.alive[middle] = (high - low) as u32;
            self.ranges.push((low, middle));
            self.ranges.push((middle + 1, high));
        }
        for (at, &triangle) in self.order.iter().enumerate() {
            self.place[triangle as usize] = at as u32;
        }
    }

    /// Takes the triangle `triangle` out of the searches.
    pub(crate) fn take(&mut self, triangle: u32) {
        let at = self.place[triangle as usize] as usize;
        let (mut low, mut high) = (0, self.order.len());
        loop {
            let middle = low + ((high - low) >> 1);
            self.alive[middle] -= 1;
            match at.cmp(&middle) {
                Ordering::Equal => return,
                Ordering::Less => high = middle,
                Ordering::Greater => low = middle + 1,
            }
        }
    }

    /// The triangle not taken yet whose centre is nearest to `point`, the lowest rank at a tie, if
    /// one is left; `taken` says which are.
    pub(crate) fn nearest(
        &mut self,
        centres: &[Point],
        taken: &[bool],
        point: Point,
    ) -> Option<u32> {
        let mut best: Option<(f32, u32)> = None;
        self.pending.clear();
        self.pending.push(Pending {
            low: 0,
            high: self.order.len() as u32,
            bound: 0.0,
        });
        while let Some(range) = self.pending.pop() {
            let (low, high) = (range.low as usize, range.high as usize);
            if low >= high {
                continue;
            }
            let middle = low + ((high - low) >> 1);
            // A range whose points are all farther than the best is skipped; one at the same
            // distance is not, for a lower rank may lie in it.
            if self.alive[middle] == 0 || best.is_some_and(|(distance, _)| range.bound > distance) {
                continue;
            }
            let triangle = self.order[middle];
            let centre = centres[triangle as usize];
            if !taken[triangle as usize] {
                let distance = squared_distance(centre, point);
                let nearer = best.is_none_or(|(least, rank)| {
                    distance < least || (distance == least && triangle < rank)
                });
                if nearer {
                    best = Some((distance, triangle));
                }
            }
            let axis = self.axis[middle] as usize;
            let offset = point[axis] - centre[axis];
            let (near, far) = if offset < 0.0 {
                ((low, middle), (middle + 1, high))
            } else {
                ((middle + 1, high), (low, middle))
            };
            // The far side first on the stack, so that the near side is searched first.
            self.pending.push(Pending {
                low: far.0 as u32,
                high: far.1 as u32,
                bound: range.bound.max(offset * offset),
            });
            self.pending.push(Pending {
                low: near.0 as u32,
                high: near.1 as u32,
                bound: range.bound,
            });
        }
        best.map(|(_, triangle)| triangle)
    }
}

/// The squared distance between two points.
pub(crate) fn squared_distance(a: Point, b: Point) -> f32 {
    (Vec3::from_array(a) - Vec3::from_array(b)).length_squared()
}

/// The axis on which the centres of `triangles` spread the most.
fn widest_axis(triangles: &[u32], centres: &[Point]) -> usize {
    let mut low = [f32::INFINITY; t3dd_math::AXES];
    let mut high = [f32::NEG_INFINITY; t3dd_math::AXES];
    for &triangle in triangles {
        let centre = centres[triangle as usize];
        for axis in 0..t3dd_math::AXES {
            low[axis] = low[axis].min(centre[axis]);
            high[axis] = high[axis].max(centre[axis]);
        }
    }
    (0..t3dd_math::AXES)
        .max_by(|&a, &b| {
            (high[a] - low[a])
                .total_cmp(&(high[b] - low[b]))
                .then(b.cmp(&a))
        })
        .unwrap_or_default()
}

/// The total order of two triangles on an axis: their centres, then their ranks.
fn compare(centres: &[Point], axis: usize, a: u32, b: u32) -> Ordering {
    centres[a as usize][axis]
        .total_cmp(&centres[b as usize][axis])
        .then(a.cmp(&b))
}
