//! The build of a mesh: its checks, the grid of its positions, its meshlets part after part, then
//! for each meshlet its bounds, its header, its vertex records and its packed triangles.

use t3dd_math::half::{F16_MAX, from_half, to_half};
use t3dd_math::{Aabb, Sphere, Vec3};

use crate::bounds;
use crate::built::{BuildReport, BuiltMesh, MeshLevel, PrecisionLowered, UvRange};
use crate::cluster::{Builder, Meshlets, RawMeshlet};
use crate::error::GeometryError;
use crate::format::{
    self, AttributeSet, DIRECTION_CODE_BITS, MESHLET_FLAG_SPLIT, TRIANGLE_CORNERS,
    VERTEX_BIT_TANGENT_NEGATIVE, VertexLayout,
};
use crate::grid::{Grid, least_exponent_for, power_of_two};
use crate::input::{BuildParams, CheckedMesh, MeshData};
use crate::shaders::generated::MeshletHeader;
use t3dd_math::double::Double3 as Point64;
use t3dd_math::octahedral;

/// Fixed (format): the bytes of a word of the packed triangles.
const WORD_BYTES: usize = (u32::BITS / u8::BITS) as usize;

/// Fixed (standard): the whole numbers a float of 32 bits holds exactly, 2^24, past which a
/// coordinate on the grid of a set of texture coordinates would not come back the same from two
/// meshlets.
const SINGLE_EXACT_WHOLES: f64 = (1_u32 << f32::MANTISSA_DIGITS) as f64;

/// Fixed (standard): the exponent of the smallest normal float of 32 bits, the finest step of the
/// grid of a set of texture coordinates (a set whose values are all zero takes it).
const LEAST_UV_EXPONENT: i32 = f32::MIN_EXP - 1;

/// Builds the mesh `data` into meshlets under `params`: the finest level, the only one until the
/// chain of levels of detail is built. Nothing is shared between two calls: two threads build two
/// meshes, or the same one, with the same result.
pub fn build_mesh(data: &MeshData<'_>, params: &BuildParams) -> Result<BuiltMesh, GeometryError> {
    params.check()?;
    let checked = data.check()?;
    let grid = Grid::new(
        data.positions,
        &checked.referenced,
        &checked.triangles,
        params.position_precision_m,
    );
    let meshlets = cluster(data, params, &checked, &grid);
    let attributes = AttributeSet {
        normals: data.normals.is_some(),
        tangents: data.tangents.is_some(),
        uv_sets: data.uvs.len() as u8,
        ranged_uv_sets: 0,
        colors: data.colors.is_some(),
    };
    let mut writer = Writer::new(data, &grid, &meshlets, attributes)?;
    writer.choose_uv_storage(&checked.referenced);
    writer.write(params, &checked, &grid)
}

/// The meshlets of every part of the mesh.
fn cluster(
    data: &MeshData<'_>,
    params: &BuildParams,
    checked: &CheckedMesh,
    grid: &Grid,
) -> Meshlets {
    let mut builder = Builder::new(data.positions, &grid.coordinates, *params);
    let mut meshlets = Meshlets::default();
    for part in &checked.parts {
        let triangles = &checked.triangles[part.first..part.first + part.count];
        builder.build_part(triangles, part.material_slot, &mut meshlets);
    }
    meshlets
}

/// What writes the arrays of a built mesh from its meshlets.
struct Writer<'d, 'm> {
    data: &'d MeshData<'d>,
    meshlets: &'m Meshlets,
    attributes: AttributeSet,
    /// The step of the grid of the positions, in metres.
    step: f64,
    /// For each set of texture coordinates, the grid common to every meshlet: a set stored on the
    /// range of its meshlets is a count of its steps from the start of the range, the start
    /// itself on the grid, so that a vertex two meshlets share comes back to the same value from
    /// both.
    uv_grids: Vec<UvGrid>,
}

/// The grid of a set of texture coordinates: on each coordinate, a step that is a power of two,
/// and its inverse, exact too, so that a value goes on the grid by a product.
#[derive(Clone, Copy)]
struct UvGrid {
    step: [f64; t3dd_math::PAIR_PARTS],
    per_step: [f64; t3dd_math::PAIR_PARTS],
}

impl UvGrid {
    /// The value `value` of the coordinate `part` in steps of the grid, not rounded.
    fn in_steps(&self, value: f32, part: usize) -> f64 {
        f64::from(value) * self.per_step[part]
    }
}

impl<'d, 'm> Writer<'d, 'm> {
    fn new(
        data: &'d MeshData<'d>,
        grid: &Grid,
        meshlets: &'m Meshlets,
        attributes: AttributeSet,
    ) -> Result<Self, GeometryError> {
        u32::try_from(meshlets.meshlets.len()).map_err(|_| GeometryError::TooLarge)?;
        u32::try_from(meshlets.vertices.len()).map_err(|_| GeometryError::TooLarge)?;
        u32::try_from(meshlets.triangles.len()).map_err(|_| GeometryError::TooLarge)?;
        let uv_grids = data
            .uvs
            .iter()
            .map(|values| uv_grid(values, meshlets))
            .collect();
        Ok(Self {
            data,
            meshlets,
            attributes,
            step: grid.step(),
            uv_grids,
        })
    }

    /// Stores each set of texture coordinates on the range of its meshlets, on the grid of the
    /// set, when that loses less than two floats of 16 bits, measured on every vertex of the mesh;
    /// as floats of 16 bits otherwise, which need no range.
    fn choose_uv_storage(&mut self, referenced: &[bool]) {
        for (set, values) in self.data.uvs.iter().enumerate() {
            let grid = self.uv_grids[set];
            let mut as_halves = 0.0_f64;
            let mut on_grid = 0.0_f64;
            for (value, _) in values.iter().zip(referenced).filter(|(_, kept)| **kept) {
                for part in 0..t3dd_math::PAIR_PARTS {
                    let given = f64::from(value[part]);
                    let half = f64::from(from_half(to_half(value[part])));
                    as_halves = as_halves.max((half - given).abs());
                    let placed = grid.in_steps(value[part], part).round() * grid.step[part];
                    on_grid = on_grid.max((placed - given).abs());
                }
            }
            if on_grid < as_halves {
                self.attributes.ranged_uv_sets |= 1 << set;
            }
        }
    }

    /// Writes the arrays of the mesh.
    fn write(
        self,
        params: &BuildParams,
        checked: &CheckedMesh,
        grid: &Grid,
    ) -> Result<BuiltMesh, GeometryError> {
        let layout = self.attributes.layout();
        let meshlet_count = self.meshlets.meshlets.len();
        let mut headers = Vec::with_capacity(meshlet_count);
        let record_words = self.meshlets.vertices.len() * layout.words as usize;
        u32::try_from(record_words).map_err(|_| GeometryError::TooLarge)?;
        let mut vertices = vec![0_u32; record_words];
        let ranged_sets: Vec<usize> = (0..self.data.uvs.len())
            .filter(|&set| self.attributes.ranged_uv_sets & (1 << set) != 0)
            .collect();
        let mut uv_ranges = Vec::with_capacity(meshlet_count * ranged_sets.len());
        // The start of the range of each set over the meshlet being written, in steps of its grid.
        let mut uv_starts = vec![[0_i64; t3dd_math::PAIR_PARTS]; self.data.uvs.len()];
        let mut points: Vec<Point64> = Vec::with_capacity(usize::from(params.limits.max_vertices));
        let mut normals: Vec<Point64> =
            Vec::with_capacity(usize::from(params.limits.max_triangles));
        let mut split = 0;
        for meshlet in &self.meshlets.meshlets {
            let meshlet_vertices = vertices_of(self.meshlets, meshlet);
            // The origin of the meshlet, in steps: the lowest corner of the box of its vertices.
            let mut origin = [i32::MAX; t3dd_math::AXES];
            for &vertex in meshlet_vertices {
                for (axis, low) in origin.iter_mut().enumerate() {
                    *low = (*low).min(grid.coordinates[vertex as usize][axis]);
                }
            }
            points.clear();
            points.extend(
                meshlet_vertices
                    .iter()
                    .map(|&vertex| self.point(grid, vertex as usize)),
            );
            let triangles = triangles_of(self.meshlets, meshlet);
            let sphere = bounds::sphere(&points, bounds::extent(&points));
            let cone = bounds::cone(&points, triangles, &mut normals);
            if meshlet.flags & MESHLET_FLAG_SPLIT != 0 {
                split += 1;
            }
            headers.push(MeshletHeader {
                sphere_center: sphere.center,
                sphere_radius: sphere.radius,
                cone_and_flags: format::cone_and_flags(cone.axis, cone.sine, meshlet.flags),
                first_vertex: meshlet.first_vertex,
                first_triangle: meshlet.first_triangle,
                counts_and_material: format::counts_and_material(
                    meshlet.vertex_count,
                    meshlet.triangle_count,
                    meshlet.material_slot,
                ),
                origin,
                self_error: 0.0,
                parent_error: f32::INFINITY,
                group: 0,
                page: 0,
                displacement_bound: 0,
            });
            for &set in &ranged_sets {
                let (start, range) = self.uv_range(set, meshlet_vertices);
                uv_starts[set] = start;
                uv_ranges.push(range);
            }
            for (slot, &vertex) in meshlet_vertices.iter().enumerate() {
                let at = (meshlet.first_vertex as usize + slot) * layout.words as usize;
                let record = &mut vertices[at..at + layout.words as usize];
                self.write_record(record, &layout, vertex, origin, grid, &uv_starts);
            }
        }
        let triangle_count =
            u32::try_from(self.meshlets.triangles.len()).map_err(|_| GeometryError::TooLarge)?;
        let meshlet_total = u32::try_from(meshlet_count).map_err(|_| GeometryError::TooLarge)?;
        let report = BuildReport {
            degenerate_triangles: checked.degenerate,
            mean_fill: triangle_count as f32
                / (meshlet_count as f32 * f32::from(params.limits.max_triangles)),
            split_meshlets: split,
            precision_lowered: grid.coarsened.map(|cause| PrecisionLowered {
                asked_step_m: power_of_two(grid.asked_exponent),
                obtained_step_m: self.step,
                cause,
            }),
        };
        // The bounds of the mesh, over each vertex once: a vertex two meshlets share counts once.
        points.clear();
        points.extend(
            checked
                .referenced
                .iter()
                .enumerate()
                .filter(|&(_, &kept)| kept)
                .map(|(vertex, _)| self.point(grid, vertex)),
        );
        let (all_low, all_high) = bounds::extent(&points);
        let whole = bounds::sphere(&points, (all_low, all_high));
        Ok(BuiltMesh {
            attributes: self.attributes,
            grid_exponent: grid.exponent,
            levels: vec![MeshLevel {
                first_meshlet: 0,
                meshlet_count: meshlet_total,
                triangle_count,
                error_m: 0.0,
            }],
            headers,
            vertices,
            triangles: pack_triangles(&self.meshlets.triangles),
            uv_ranges,
            bounding_box: Aabb::new(
                Vec3::from_array(all_low.map(bounds::rounded_down)),
                Vec3::from_array(all_high.map(bounds::rounded_up)),
            ),
            bounding_sphere: Sphere::new(Vec3::from_array(whole.center), whole.radius),
            report,
        })
    }

    /// The position of the vertex `vertex` as the card reads it: its coordinate on the grid in
    /// single precision (rounded past 2^24 steps), times the step, a power of two, exactly.
    fn point(&self, grid: &Grid, vertex: usize) -> Point64 {
        let coordinates = grid.coordinates[vertex];
        let step = self.step as f32;
        core::array::from_fn(|axis| f64::from(coordinates[axis] as f32 * step))
    }

    /// The range of the set `set` over the vertices `vertices` of a meshlet: its start in steps of
    /// the grid of the set, and the range as the card reads it.
    fn uv_range(&self, set: usize, vertices: &[u32]) -> ([i64; t3dd_math::PAIR_PARTS], UvRange) {
        let values = self.data.uvs[set];
        let grid = self.uv_grids[set];
        let mut low = [f32::INFINITY; t3dd_math::PAIR_PARTS];
        for &vertex in vertices {
            let value = values[vertex as usize];
            for part in 0..t3dd_math::PAIR_PARTS {
                low[part] = low[part].min(value[part]);
            }
        }
        // The step below the lowest value: the least of the steps below each, as the product and
        // the floor never reverse an order.
        let start: [i64; t3dd_math::PAIR_PARTS] =
            core::array::from_fn(|part| grid.in_steps(low[part], part).floor() as i64);
        // Exact: a whole number under 2^24 times a power of two.
        let range = UvRange {
            min: core::array::from_fn(|part| (start[part] as f64 * grid.step[part]) as f32),
            scale: grid.step.map(|step| step as f32),
        };
        (start, range)
    }

    /// Writes the record of the vertex `vertex` of a meshlet of origin `origin`, the ranges of its
    /// sets of texture coordinates starting at `uv_starts`.
    fn write_record(
        &self,
        record: &mut [u32],
        layout: &VertexLayout,
        vertex: u32,
        origin: [i32; t3dd_math::AXES],
        grid: &Grid,
        uv_starts: &[[i64; t3dd_math::PAIR_PARTS]],
    ) {
        let vertex = vertex as usize;
        // The meshlet spans at most 65 535 steps (the builder refuses more): each offset fits.
        let offset: [u16; t3dd_math::AXES] = core::array::from_fn(|axis| {
            (i64::from(grid.coordinates[vertex][axis]) - i64::from(origin[axis])) as u16
        });
        let mut bits = 0;
        if let Some(tangents) = self.data.tangents
            && tangents[vertex][t3dd_math::AXES] < 0.0
        {
            bits |= VERTEX_BIT_TANGENT_NEGATIVE as u16;
        }
        record[0] = format::pair(offset[0], offset[1]);
        record[1] = format::pair(offset[2], bits);
        if let (Some(at), Some(normals)) = (layout.normal, self.data.normals) {
            record[at as usize] = direction_word(normals[vertex]);
        }
        if let (Some(at), Some(tangents)) = (layout.tangent, self.data.tangents) {
            let tangent = &tangents[vertex];
            record[at as usize] = direction_word([tangent[0], tangent[1], tangent[2]]);
        }
        for (set, values) in self.data.uvs.iter().enumerate() {
            let value = values[vertex];
            let word = if self.attributes.ranged_uv_sets & (1 << set) != 0 {
                let grid = self.uv_grids[set];
                let codes: [u16; t3dd_math::PAIR_PARTS] = core::array::from_fn(|part| {
                    let placed = grid.in_steps(value[part], part).round() as i64;
                    // The grid of the set keeps each meshlet within 65 535 steps: the code fits.
                    (placed - uv_starts[set][part]).clamp(0, i64::from(u16::MAX)) as u16
                });
                format::pair(codes[0], codes[1])
            } else {
                format::pair(to_half(value[0]), to_half(value[1]))
            };
            record[layout.first_uv as usize + set] = word;
        }
        if let (Some(at), Some(colors)) = (layout.color, self.data.colors) {
            let halves = colors[vertex].map(|value| to_half(value.clamp(-F16_MAX, F16_MAX)));
            let at = at as usize;
            record[at] = format::pair(halves[0], halves[1]);
            record[at + 1] = format::pair(halves[2], halves[3]);
        }
    }
}

/// The grid of a set of texture coordinates, on each coordinate: the finest power of two that puts
/// the widest range of a meshlet within the 16 bits of a code, and every value of the set within
/// the whole numbers a float of 32 bits holds exactly.
fn uv_grid(values: &[[f32; t3dd_math::PAIR_PARTS]], meshlets: &Meshlets) -> UvGrid {
    let mut widest = [0.0_f64; t3dd_math::PAIR_PARTS];
    let mut farthest = [0.0_f64; t3dd_math::PAIR_PARTS];
    for meshlet in &meshlets.meshlets {
        let mut low = [f64::INFINITY; t3dd_math::PAIR_PARTS];
        let mut high = [f64::NEG_INFINITY; t3dd_math::PAIR_PARTS];
        for &vertex in vertices_of(meshlets, meshlet) {
            let value = values[vertex as usize];
            for part in 0..t3dd_math::PAIR_PARTS {
                let value = f64::from(value[part]);
                low[part] = low[part].min(value);
                high[part] = high[part].max(value);
                farthest[part] = farthest[part].max(value.abs());
            }
        }
        for part in 0..t3dd_math::PAIR_PARTS {
            widest[part] = widest[part].max(high[part] - low[part]);
        }
    }
    let exponents: [i32; t3dd_math::PAIR_PARTS] = core::array::from_fn(|part| {
        least_exponent_for(widest[part], f64::from(u16::MAX))
            .max(least_exponent_for(farthest[part], SINGLE_EXACT_WHOLES))
            .max(LEAST_UV_EXPONENT)
    });
    UvGrid {
        step: exponents.map(power_of_two),
        per_step: exponents.map(|exponent| power_of_two(-exponent)),
    }
}

/// The vertices of a meshlet, as indices of the mesh.
fn vertices_of<'m>(meshlets: &'m Meshlets, meshlet: &RawMeshlet) -> &'m [u32] {
    let first = meshlet.first_vertex as usize;
    &meshlets.vertices[first..first + meshlet.vertex_count as usize]
}

/// The local triangles of a meshlet.
fn triangles_of<'m>(meshlets: &'m Meshlets, meshlet: &RawMeshlet) -> &'m [[u8; TRIANGLE_CORNERS]] {
    let first = meshlet.first_triangle as usize;
    &meshlets.triangles[first..first + meshlet.triangle_count as usize]
}

/// The octahedral code of a direction on 2 × 16 bits, in one word.
fn direction_word(direction: [f32; t3dd_math::AXES]) -> u32 {
    let code = octahedral::encode(direction.map(f64::from), DIRECTION_CODE_BITS);
    format::pair(code[0], code[1])
}

/// The local triangles, three bytes each, packed little-endian in words, the last one filled with
/// zeros.
fn pack_triangles(triangles: &[[u8; TRIANGLE_CORNERS]]) -> Vec<u32> {
    let bytes = triangles.len() * TRIANGLE_CORNERS;
    let mut words = vec![0_u32; bytes.div_ceil(WORD_BYTES)];
    for (at, &byte) in triangles.iter().flatten().enumerate() {
        words[at / WORD_BYTES] |= u32::from(byte) << ((at % WORD_BYTES) as u32 * u8::BITS);
    }
    words
}
