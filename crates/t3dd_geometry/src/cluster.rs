//! Our meshlet builder: it grows a meshlet triangle by triangle, under its two bounds (vertices,
//! triangles) and the 16-bit span of its positions in the grid of the mesh.
//!
//! - **Adjacency first.** The next triangle is one that shares a vertex with the meshlet, the one
//!   that adds the fewest vertices to it, then the one of least cost: its distance to the centre
//!   of the meshlet, against the spread of its normal from the meshlet's, weighed by
//!   [`crate::BuildParams::cone_weight`]. The vertices are reused, the meshlet stays compact, and
//!   its sphere and its cone stay tight. The triangles that touch the meshlet wait in three lists,
//!   by the count of the vertices they would add (zero to two: each shares one at least), kept up
//!   to date as each vertex joins: a step reads the first list that is not empty, never the whole
//!   front.
//! - **Proximity when the surface ends.** When no triangle touches the meshlet any longer (an
//!   island ends, the part is cut), the nearest triangle not taken yet joins it, so that a meshlet
//!   is full whenever the limits allow; the next meshlet starts from the triangle nearest to the
//!   centre of the last one.
//! - **The span of 16 bits.** A triangle that would stretch the meshlet past 65 535 steps of the
//!   grid on an axis is refused; a meshlet that closes, neither full nor the last of its part,
//!   while a triangle the span refused would still fit its counts, carries the flag
//!   [`crate::MESHLET_FLAG_SPLIT`].
//!
//! Every choice is ordered totally (counts, costs, then ranks): the same meshlets on every run and
//! every thread.

use core::f32::consts::PI;

use t3dd_math::Vec3;

use crate::format::{MESHLET_FLAG_SPLIT, TRIANGLE_CORNERS};
use crate::input::BuildParams;
use crate::proximity::{Point, Proximity, squared_distance};

/// The mark of a vertex outside the meshlet being grown or outside the part, and of a triangle in
/// no list.
const NONE: u32 = u32::MAX;

/// Fixed (math): the lists of the triangles that touch the meshlet, one per count of the vertices
/// a triangle may add: from none to two, as a triangle that touches shares one at least.
const ADDED_COUNTS: usize = TRIANGLE_CORNERS;

/// A meshlet, as the builder gives it.
pub(crate) struct RawMeshlet {
    /// Its first vertex in [`Meshlets::vertices`].
    pub first_vertex: u32,
    /// Its count of vertices.
    pub vertex_count: u32,
    /// Its first triangle in [`Meshlets::triangles`].
    pub first_triangle: u32,
    /// Its count of triangles.
    pub triangle_count: u32,
    /// The material slot of its part.
    pub material_slot: u16,
    /// Its flags ([`MESHLET_FLAG_SPLIT`]).
    pub flags: u8,
}

/// The meshlets of a mesh, part after part.
#[derive(Default)]
pub(crate) struct Meshlets {
    /// The meshlets.
    pub meshlets: Vec<RawMeshlet>,
    /// The vertices of each meshlet, as indices of the mesh, meshlet after meshlet.
    pub vertices: Vec<u32>,
    /// The triangles of each meshlet, as local indices into its vertices.
    pub triangles: Vec<[u8; TRIANGLE_CORNERS]>,
}

/// What the meshlet being grown holds.
struct Growing {
    /// Its ordinal in the part, from one.
    ordinal: u32,
    /// Its count of vertices.
    vertices: u32,
    /// Its count of triangles.
    triangles: u32,
    /// The lowest corner of the box of its positions, in steps.
    low: [i32; t3dd_math::AXES],
    /// The highest corner.
    high: [i32; t3dd_math::AXES],
    /// The sum of the centres of its triangles.
    centre_sum: [f64; t3dd_math::AXES],
    /// The sum of the unit normals of its triangles.
    normal_sum: Vec3,
}

impl Growing {
    /// The mean of the centres of its triangles.
    fn centre(&self) -> Point {
        let count = f64::from(self.triangles.max(1));
        self.centre_sum.map(|total| (total / count) as f32)
    }
}

/// The builder, its tables reused from one part to the next.
pub(crate) struct Builder<'a> {
    positions: &'a [[f32; t3dd_math::AXES]],
    coordinates: &'a [[i32; t3dd_math::AXES]],
    params: BuildParams,
    /// The rank of each vertex of the mesh in the part being built, or [`NONE`].
    local_of: Vec<u32>,
    /// The slot of each vertex of the part in the meshlet being grown, or [`NONE`].
    slot_of: Vec<u32>,
    /// The vertices of the part, by rank.
    part_vertices: Vec<u32>,
    /// The first triangle of each vertex of the part in `adjacent`, and one past the last.
    adjacency_start: Vec<u32>,
    /// The triangles of each vertex of the part, vertex after vertex.
    adjacent: Vec<u32>,
    /// The centre of each triangle of the part.
    centres: Vec<Point>,
    /// The unit normal of each triangle of the part; zero for a triangle of no area.
    normals: Vec<Vec3>,
    /// The nearest triangle not taken yet.
    proximity: Proximity,
    /// The weight of a distance in the cost of a candidate, `(1 − cone_weight) / reach`: the
    /// reach, the distance that weighs as much as the whole spread of a normal, is the radius a
    /// full meshlet of the part's mean triangle would have.
    distance_scale: f32,
    /// Whether each triangle of the part is in a meshlet already.
    taken: Vec<bool>,
    /// The triangles that touch the meshlet being grown, by the count of the vertices they would
    /// add.
    lists: [Vec<u32>; ADDED_COUNTS],
    /// The count of the vertices each triangle in a list would add: the list it is in.
    added: Vec<u8>,
    /// Where each triangle sits in its list, or [`NONE`] when it is in none.
    place: Vec<u32>,
    /// The ordinal of the meshlet a triangle last touched; zero: none.
    touched_by: Vec<u32>,
    /// The triangles the span refused while the meshlet being grown grew.
    span_refused: Vec<u32>,
    /// The candidates of the list being searched, each with its cost and its squared distance,
    /// computed once per search.
    scored: Vec<(f32, f32, u32)>,
}

impl<'a> Builder<'a> {
    /// A builder over the positions of a mesh and their coordinates in its grid.
    pub(crate) fn new(
        positions: &'a [[f32; t3dd_math::AXES]],
        coordinates: &'a [[i32; t3dd_math::AXES]],
        params: BuildParams,
    ) -> Self {
        Self {
            positions,
            coordinates,
            params,
            local_of: vec![NONE; positions.len()],
            slot_of: Vec::new(),
            part_vertices: Vec::new(),
            adjacency_start: Vec::new(),
            adjacent: Vec::new(),
            centres: Vec::new(),
            normals: Vec::new(),
            proximity: Proximity::default(),
            distance_scale: 0.0,
            taken: Vec::new(),
            lists: Default::default(),
            added: Vec::new(),
            place: Vec::new(),
            touched_by: Vec::new(),
            span_refused: Vec::new(),
            scored: Vec::new(),
        }
    }

    /// Builds the meshlets of one part, `triangles`, into `out`.
    pub(crate) fn build_part(
        &mut self,
        triangles: &[[u32; TRIANGLE_CORNERS]],
        material_slot: u16,
        out: &mut Meshlets,
    ) {
        self.gather_part(triangles);
        self.shape_part(triangles);
        self.proximity.rebuild(&self.centres);
        let count = triangles.len();
        self.taken.clear();
        self.taken.resize(count, false);
        self.added.clear();
        self.added.resize(count, 0);
        self.place.clear();
        self.place.resize(count, NONE);
        self.touched_by.clear();
        self.touched_by.resize(count, 0);
        let max_triangles = u32::from(self.params.limits.max_triangles);
        let max_vertices = u32::from(self.params.limits.max_vertices);
        let mut left = count;
        // The first meshlet starts at the corner of the part: the lowest centre on every axis.
        let mut from = self
            .centres
            .iter()
            .fold([f32::INFINITY; t3dd_math::AXES], |low, centre| {
                core::array::from_fn(|axis| low[axis].min(centre[axis]))
            });
        let mut ordinal = 0;
        while let Some(seed) = self.proximity.nearest(&self.centres, &self.taken, from) {
            ordinal += 1;
            let first_vertex = out.vertices.len() as u32;
            let first_triangle = out.triangles.len() as u32;
            let mut growing = Growing {
                ordinal,
                vertices: 0,
                triangles: 0,
                low: [i32::MAX; t3dd_math::AXES],
                high: [i32::MIN; t3dd_math::AXES],
                centre_sum: [0.0; t3dd_math::AXES],
                normal_sum: Vec3::default(),
            };
            self.span_refused.clear();
            let mut next = Some(seed);
            while let Some(triangle) = next {
                self.add(triangle, triangles, &mut growing, out);
                self.proximity.take(triangle);
                left -= 1;
                if growing.triangles >= max_triangles || left == 0 {
                    break;
                }
                next = self.best_candidate(triangles, &growing);
                if next.is_none() {
                    let near = self
                        .proximity
                        .nearest(&self.centres, &self.taken, growing.centre());
                    next = near.filter(|&near| self.fits(near, triangles, &growing));
                }
            }
            // Split: the meshlet closed, neither full nor last, while a triangle the span refused
            // would still fit its counts.
            let full = growing.triangles >= max_triangles || growing.vertices >= max_vertices;
            let split = !full
                && left > 0
                && self.span_refused.iter().any(|&refused| {
                    !self.taken[refused as usize]
                        && growing.vertices + self.outside(&triangles[refused as usize])
                            <= max_vertices
                });
            let flags = if split { MESHLET_FLAG_SPLIT } else { 0 };
            self.close(out, first_vertex);
            out.meshlets.push(RawMeshlet {
                first_vertex,
                vertex_count: growing.vertices,
                first_triangle,
                triangle_count: growing.triangles,
                material_slot,
                flags,
            });
            from = growing.centre();
        }
        for &vertex in &self.part_vertices {
            self.local_of[vertex as usize] = NONE;
        }
    }

    /// Empties the lists and the slots of the meshlet that ends, whose vertices start at
    /// `first_vertex` in `out`.
    fn close(&mut self, out: &Meshlets, first_vertex: u32) {
        for &vertex in &out.vertices[first_vertex as usize..] {
            let local = self.local_of[vertex as usize];
            self.slot_of[local as usize] = NONE;
        }
        for list in &mut self.lists {
            for &triangle in list.iter() {
                self.place[triangle as usize] = NONE;
            }
            list.clear();
        }
    }

    /// The vertices of the part and, for each, the triangles that hold it.
    fn gather_part(&mut self, triangles: &[[u32; TRIANGLE_CORNERS]]) {
        self.part_vertices.clear();
        for triangle in triangles {
            for &vertex in triangle {
                if self.local_of[vertex as usize] == NONE {
                    self.local_of[vertex as usize] = self.part_vertices.len() as u32;
                    self.part_vertices.push(vertex);
                }
            }
        }
        let count = self.part_vertices.len();
        self.slot_of.clear();
        self.slot_of.resize(count, NONE);
        self.adjacency_start.clear();
        self.adjacency_start.resize(count + 1, 0);
        // Each vertex counts its triangles at its own place, the sum then runs to the end of its
        // list; filled from the last triangle down, each place comes back to the start of its
        // list, and each list keeps the order of the triangles, with no second table.
        for triangle in triangles {
            for &vertex in triangle {
                self.adjacency_start[self.local_of[vertex as usize] as usize] += 1;
            }
        }
        for at in 1..=count {
            self.adjacency_start[at] += self.adjacency_start[at - 1];
        }
        self.adjacent.clear();
        self.adjacent.resize(triangles.len() * TRIANGLE_CORNERS, 0);
        for (rank, triangle) in triangles.iter().enumerate().rev() {
            for &vertex in triangle {
                let local = self.local_of[vertex as usize] as usize;
                self.adjacency_start[local] -= 1;
                self.adjacent[self.adjacency_start[local] as usize] = rank as u32;
            }
        }
    }

    /// The centre and the unit normal of each triangle of the part, and the weight of a distance
    /// against a spread, through the reach: the radius of a disc of `max_triangles` triangles of
    /// the mean area of the part.
    fn shape_part(&mut self, triangles: &[[u32; TRIANGLE_CORNERS]]) {
        self.centres.clear();
        self.normals.clear();
        let mut area = 0.0_f64;
        for triangle in triangles {
            let [a, b, c] =
                triangle.map(|vertex| Vec3::from_array(self.positions[vertex as usize]));
            let sum = a + b + c;
            self.centres
                .push((sum / TRIANGLE_CORNERS as f32).to_array());
            let normal = (b - a).cross(c - a);
            let length = normal.length();
            area += f64::from(length) * t3dd_math::HALF_WIDE;
            // As a normalisation that refuses a length of zero or past the floats, its root once.
            let inverse = length.recip();
            let unit = if inverse.is_finite() && inverse > 0.0 {
                normal * inverse
            } else {
                Vec3::default()
            };
            self.normals.push(unit);
        }
        let mean = area / triangles.len().max(1) as f64;
        let disc = mean * f64::from(self.params.limits.max_triangles) / f64::from(PI);
        let reach = (disc.sqrt() as f32).max(f32::MIN_POSITIVE);
        self.distance_scale = (1.0 - self.params.cone_weight) / reach;
    }

    /// The count of the corners of `triangle` outside the meshlet.
    fn outside(&self, triangle: &[u32; TRIANGLE_CORNERS]) -> u32 {
        triangle
            .iter()
            .filter(|&&vertex| self.slot_of[self.local_of[vertex as usize] as usize] == NONE)
            .count() as u32
    }

    /// Whether the triangle `triangle` fits the meshlet: its vertices under the bound, its
    /// positions within the span; one that fits the counts and not the span is noted.
    fn fits(
        &mut self,
        triangle: u32,
        triangles: &[[u32; TRIANGLE_CORNERS]],
        growing: &Growing,
    ) -> bool {
        let corners = &triangles[triangle as usize];
        let max_vertices = u32::from(self.params.limits.max_vertices);
        if growing.vertices + self.outside(corners) > max_vertices {
            return false;
        }
        let within = self.within_span(corners, growing);
        if !within {
            self.span_refused.push(triangle);
        }
        within
    }

    /// Whether the box of the meshlet, `triangle` added, spans 65 535 steps at most on each axis.
    fn within_span(&self, triangle: &[u32; TRIANGLE_CORNERS], growing: &Growing) -> bool {
        (0..t3dd_math::AXES).all(|axis| {
            let mut low = i64::from(growing.low[axis]);
            let mut high = i64::from(growing.high[axis]);
            for &vertex in triangle {
                let value = i64::from(self.coordinates[vertex as usize][axis]);
                low = low.min(value);
                high = high.max(value);
            }
            high - low <= i64::from(u16::MAX)
        })
    }

    /// The cost of `triangle` for the meshlet of centre `centre` and mean normal `axis`: its
    /// distance over the reach, against the spread of its normal, the chord `|n − axis|` between
    /// the two unit directions (from 0 to 2, about the angle between them while it is small, so
    /// that both terms grow alike across a curved surface), weighed by the cone weight. At a
    /// weight of zero, the distance alone orders them. Also gives the squared distance, which
    /// breaks the ties of the cost: two distances that round to the same cost still come in their
    /// order, so that a weight of zero orders exactly as the distance does.
    fn cost(&self, triangle: u32, centre: Point, axis: Vec3) -> (f32, f32) {
        let squared = squared_distance(self.centres[triangle as usize], centre);
        let spread = (self.normals[triangle as usize] - axis).length();
        let cost = self.distance_scale * squared.sqrt() + self.params.cone_weight * spread;
        (cost, squared)
    }

    /// The candidate that adds the fewest vertices, then of the least cost, then the nearest, then
    /// of the lowest rank; one refused for the span leaves its list, and is noted. The costs of a
    /// list are computed once per search: after a refusal, the next is taken among them.
    fn best_candidate(
        &mut self,
        triangles: &[[u32; TRIANGLE_CORNERS]],
        growing: &Growing,
    ) -> Option<u32> {
        let room = u32::from(self.params.limits.max_vertices) - growing.vertices;
        let centre = growing.centre();
        let axis = growing.normal_sum.try_normalize().unwrap_or_default();
        let mut scored = core::mem::take(&mut self.scored);
        let mut chosen = None;
        for added in 0..ADDED_COUNTS.min(room as usize + 1) {
            scored.clear();
            scored.extend(self.lists[added].iter().map(|&triangle| {
                let (cost, squared) = self.cost(triangle, centre, axis);
                (cost, squared, triangle)
            }));
            while let Some(at) = least(&scored) {
                let triangle = scored.swap_remove(at).2;
                if self.within_span(&triangles[triangle as usize], growing) {
                    chosen = Some(triangle);
                    break;
                }
                self.span_refused.push(triangle);
                self.unlist(triangle);
            }
            if chosen.is_some() {
                break;
            }
        }
        self.scored = scored;
        chosen
    }

    /// Puts `triangle` in the list of `added` vertices.
    fn list(&mut self, triangle: u32, added: u32) {
        let list = &mut self.lists[added as usize];
        self.place[triangle as usize] = list.len() as u32;
        self.added[triangle as usize] = added as u8;
        list.push(triangle);
    }

    /// Takes `triangle` out of its list, if it is in one.
    fn unlist(&mut self, triangle: u32) {
        let at = self.place[triangle as usize];
        if at == NONE {
            return;
        }
        let list = &mut self.lists[usize::from(self.added[triangle as usize])];
        list.swap_remove(at as usize);
        if let Some(&moved) = list.get(at as usize) {
            self.place[moved as usize] = at;
        }
        self.place[triangle as usize] = NONE;
    }

    /// Adds `triangle` to the meshlet: its new vertices, its local triangle, its box, centre and
    /// normal; each triangle that touches a new vertex enters its list, or moves to the list of
    /// one vertex fewer.
    fn add(
        &mut self,
        triangle: u32,
        triangles: &[[u32; TRIANGLE_CORNERS]],
        growing: &mut Growing,
        out: &mut Meshlets,
    ) {
        self.taken[triangle as usize] = true;
        self.unlist(triangle);
        let corners = triangles[triangle as usize];
        let mut local = [0_u8; TRIANGLE_CORNERS];
        for (slot, &vertex) in local.iter_mut().zip(&corners) {
            let rank = self.local_of[vertex as usize] as usize;
            if self.slot_of[rank] == NONE {
                self.slot_of[rank] = growing.vertices;
                growing.vertices += 1;
                out.vertices.push(vertex);
                for axis in 0..t3dd_math::AXES {
                    let value = self.coordinates[vertex as usize][axis];
                    growing.low[axis] = growing.low[axis].min(value);
                    growing.high[axis] = growing.high[axis].max(value);
                }
                let start = self.adjacency_start[rank] as usize;
                let end = self.adjacency_start[rank + 1] as usize;
                for at in start..end {
                    let neighbour = self.adjacent[at];
                    if self.taken[neighbour as usize] {
                        continue;
                    }
                    if self.touched_by[neighbour as usize] != growing.ordinal {
                        self.touched_by[neighbour as usize] = growing.ordinal;
                        let outside = self.outside(&triangles[neighbour as usize]);
                        self.list(neighbour, outside);
                    } else if self.place[neighbour as usize] != NONE {
                        let fewer = u32::from(self.added[neighbour as usize]) - 1;
                        self.unlist(neighbour);
                        self.list(neighbour, fewer);
                    }
                }
            }
            // A slot is below the most vertices of a meshlet, 256: it fits 8 bits.
            *slot = self.slot_of[rank] as u8;
        }
        out.triangles.push(local);
        growing.triangles += 1;
        let centre = self.centres[triangle as usize];
        for (axis, total) in growing.centre_sum.iter_mut().enumerate() {
            *total += f64::from(centre[axis]);
        }
        growing.normal_sum += self.normals[triangle as usize];
    }
}

/// Where the least of the scored candidates sits: the least cost, then the nearest, then the
/// lowest rank.
fn least(scored: &[(f32, f32, u32)]) -> Option<usize> {
    scored
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| {
            a.0.total_cmp(&b.0)
                .then(a.1.total_cmp(&b.1))
                .then(a.2.cmp(&b.2))
        })
        .map(|(at, _)| at)
}
