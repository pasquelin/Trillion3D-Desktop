//! Our meshlet builder: it grows a meshlet triangle by triangle, under its two bounds (vertices,
//! triangles) and the 16-bit span of its positions in the grid of the mesh.
//!
//! - **Adjacency first.** The next triangle is one that shares a vertex with the meshlet, the one
//!   that adds the fewest vertices to it, then the nearest to its centre: the vertices are reused,
//!   the meshlet stays compact, and its sphere and its cone stay tight. The triangles that touch
//!   the meshlet wait in four lists, by the count of the vertices they would add (zero to three),
//!   kept up to date as each vertex joins: a step reads the first list that is not empty, never
//!   the whole front.
//! - **Proximity when the surface ends.** When no triangle touches the meshlet any longer (an
//!   island ends, the part is cut), the nearest triangle not taken yet joins it, so that a meshlet
//!   is full whenever the limits allow; the next meshlet starts from the triangle nearest to the
//!   centre of the last one.
//! - **The span of 16 bits.** A triangle that would stretch the meshlet past 65 535 steps of the
//!   grid on an axis is refused; the meshlet then closes with the flag
//!   [`crate::MESHLET_FLAG_SPLIT`] when nothing else stopped it.
//!
//! Every choice is ordered totally (counts, distances, then ranks): the same meshlets on every
//! run and every thread.

use crate::format::{MESHLET_FLAG_SPLIT, TRIANGLE_CORNERS};
use crate::input::MeshletLimits;
use crate::proximity::{Point, Proximity, squared_distance};

/// The mark of a vertex outside the meshlet being grown or outside the part, and of a triangle in
/// no list.
const NONE: u32 = u32::MAX;

/// Fixed (math): the lists of the triangles that touch the meshlet, one per count of the vertices
/// a triangle may add, from none to all its corners.
const ADDED_COUNTS: usize = TRIANGLE_CORNERS + 1;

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
    /// A triangle that fitted the counts was refused for the span alone.
    span_refused: bool,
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
    limits: MeshletLimits,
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
}

impl<'a> Builder<'a> {
    /// A builder over the positions of a mesh and their coordinates in its grid.
    pub(crate) fn new(
        positions: &'a [[f32; t3dd_math::AXES]],
        coordinates: &'a [[i32; t3dd_math::AXES]],
        limits: MeshletLimits,
    ) -> Self {
        Self {
            positions,
            coordinates,
            limits,
            local_of: vec![NONE; positions.len()],
            slot_of: Vec::new(),
            part_vertices: Vec::new(),
            adjacency_start: Vec::new(),
            adjacent: Vec::new(),
            taken: Vec::new(),
            lists: Default::default(),
            added: Vec::new(),
            place: Vec::new(),
            touched_by: Vec::new(),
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
        let centres: Vec<Point> = triangles
            .iter()
            .map(|triangle| self.centre(triangle))
            .collect();
        let mut proximity = Proximity::new(&centres);
        let count = triangles.len();
        self.taken.clear();
        self.taken.resize(count, false);
        self.added.clear();
        self.added.resize(count, 0);
        self.place.clear();
        self.place.resize(count, NONE);
        self.touched_by.clear();
        self.touched_by.resize(count, 0);
        let mut left = count;
        // The first meshlet starts at the corner of the part: the lowest centre on every axis.
        let mut from = centres
            .iter()
            .fold([f32::INFINITY; t3dd_math::AXES], |low, centre| {
                core::array::from_fn(|axis| low[axis].min(centre[axis]))
            });
        let mut ordinal = 0;
        while let Some(seed) = proximity.nearest(&centres, &self.taken, from) {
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
                span_refused: false,
            };
            let mut next = Some(seed);
            while let Some(triangle) = next {
                self.add(triangle, triangles, &centres, &mut growing, out);
                proximity.take(triangle);
                left -= 1;
                if growing.triangles >= u32::from(self.limits.max_triangles) || left == 0 {
                    break;
                }
                next = self.best_candidate(triangles, &centres, &mut growing);
                if next.is_none() {
                    next = proximity
                        .nearest(&centres, &self.taken, growing.centre())
                        .filter(|&near| self.fits(&triangles[near as usize], &mut growing));
                }
            }
            self.close(out, first_vertex);
            let full = growing.triangles >= u32::from(self.limits.max_triangles)
                || growing.vertices >= u32::from(self.limits.max_vertices);
            let flags = if growing.span_refused && !full && left > 0 {
                MESHLET_FLAG_SPLIT
            } else {
                0
            };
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

    /// The centre of a triangle.
    fn centre(&self, triangle: &[u32; TRIANGLE_CORNERS]) -> Point {
        let mut sum = [0.0_f64; t3dd_math::AXES];
        for &vertex in triangle {
            for (axis, total) in sum.iter_mut().enumerate() {
                *total += f64::from(self.positions[vertex as usize][axis]);
            }
        }
        sum.map(|total| (total / TRIANGLE_CORNERS as f64) as f32)
    }

    /// The count of the corners of `triangle` outside the meshlet.
    fn outside(&self, triangle: &[u32; TRIANGLE_CORNERS]) -> u32 {
        triangle
            .iter()
            .filter(|&&vertex| self.slot_of[self.local_of[vertex as usize] as usize] == NONE)
            .count() as u32
    }

    /// Whether `triangle` fits the meshlet: its vertices under the bound, its positions within the
    /// span; when it fits the counts and not the span, the meshlet notes it.
    fn fits(&self, triangle: &[u32; TRIANGLE_CORNERS], growing: &mut Growing) -> bool {
        if growing.vertices + self.outside(triangle) > u32::from(self.limits.max_vertices) {
            return false;
        }
        let within = self.within_span(triangle, growing);
        growing.span_refused |= !within;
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

    /// The candidate that adds the fewest vertices, then whose centre is nearest to the
    /// meshlet's, then of the lowest rank; one refused for the span leaves its list.
    fn best_candidate(
        &mut self,
        triangles: &[[u32; TRIANGLE_CORNERS]],
        centres: &[Point],
        growing: &mut Growing,
    ) -> Option<u32> {
        let room = u32::from(self.limits.max_vertices) - growing.vertices;
        let centre = growing.centre();
        for added in 0..ADDED_COUNTS.min(room as usize + 1) {
            loop {
                let best = self.lists[added]
                    .iter()
                    .map(|&triangle| {
                        (
                            squared_distance(centres[triangle as usize], centre),
                            triangle,
                        )
                    })
                    .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
                let Some((_, triangle)) = best else {
                    break;
                };
                if self.within_span(&triangles[triangle as usize], growing) {
                    return Some(triangle);
                }
                growing.span_refused = true;
                self.unlist(triangle);
            }
        }
        None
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

    /// Adds `triangle` to the meshlet: its new vertices, its local triangle, its box and centre;
    /// each triangle that touches a new vertex enters its list, or moves to the list of one vertex
    /// fewer.
    fn add(
        &mut self,
        triangle: u32,
        triangles: &[[u32; TRIANGLE_CORNERS]],
        centres: &[Point],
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
        let centre = centres[triangle as usize];
        for (axis, total) in growing.centre_sum.iter_mut().enumerate() {
            *total += f64::from(centre[axis]);
        }
    }
}
