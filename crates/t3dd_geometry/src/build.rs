//! The build of a mesh: its checks, the grid of its positions, its meshlets part after part, then
//! for each meshlet its bounds, its header, its vertex records and its packed triangles.

use t3dd_math::half::{F16_MAX, from_half, to_half};
use t3dd_math::{Aabb, Sphere, Vec3};

use crate::bounds::{self, Point64};
use crate::built::{BuildReport, BuiltMesh, MeshLevel, PrecisionLowered, UvRange};
use crate::cluster::{Builder, Meshlets, RawMeshlet};
use crate::error::GeometryError;
use crate::format::{
    self, AttributeSet, DIRECTION_CODE_BITS, MESHLET_FLAG_SPLIT, TRIANGLE_CORNERS,
    VERTEX_BIT_TANGENT_NEGATIVE, VertexLayout,
};
use crate::grid::{Grid, power_of_two};
use crate::input::{BuildParams, CheckedMesh, MeshData};
use crate::octahedral;
use crate::shaders::generated::MeshletHeader;

/// Fixed (format): the bytes of a word of the packed triangles.
const WORD_BYTES: usize = (u32::BITS / u8::BITS) as usize;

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
    let mut builder = Builder::new(data.positions, &grid.coordinates, params.limits);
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
    /// The step of the grid, in metres.
    step: f64,
    /// The ranges of each set of texture coordinates over each meshlet, set after set.
    uv_ranges: Vec<Vec<UvRange>>,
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
        let uv_ranges = data
            .uvs
            .iter()
            .map(|set| {
                meshlets
                    .meshlets
                    .iter()
                    .map(|meshlet| uv_range(set, vertices_of(meshlets, meshlet)))
                    .collect()
            })
            .collect();
        Ok(Self {
            data,
            meshlets,
            attributes,
            step: grid.step(),
            uv_ranges,
        })
    }

    /// Stores each set of texture coordinates on the range of its meshlets when that loses less
    /// than two floats of 16 bits, measured on every vertex of the mesh; as floats of 16 bits
    /// otherwise, which need no range.
    fn choose_uv_storage(&mut self, referenced: &[bool]) {
        for (set, values) in self.data.uvs.iter().enumerate() {
            let as_halves = values
                .iter()
                .zip(referenced)
                .filter(|(_, kept)| **kept)
                .flat_map(|(value, _)| value.iter())
                .map(|&value| (f64::from(from_half(to_half(value))) - f64::from(value)).abs())
                .fold(0.0, f64::max);
            let mut on_range = 0.0_f64;
            for (meshlet, range) in self.meshlets.meshlets.iter().zip(&self.uv_ranges[set]) {
                for &vertex in vertices_of(self.meshlets, meshlet) {
                    let value = values[vertex as usize];
                    for part in 0..t3dd_math::PAIR_PARTS {
                        let code = ranged_code(value[part], range.min[part], range.scale[part]);
                        let back = f64::from(range.min[part])
                            + f64::from(code) * f64::from(range.scale[part]);
                        on_range = on_range.max((back - f64::from(value[part])).abs());
                    }
                }
            }
            if on_range < as_halves {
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
        let mut points: Vec<Point64> = Vec::with_capacity(usize::from(params.limits.max_vertices));
        let mut normals: Vec<Point64> =
            Vec::with_capacity(usize::from(params.limits.max_triangles));
        let mut split = 0;
        for (rank, meshlet) in self.meshlets.meshlets.iter().enumerate() {
            // The origin of the meshlet, in steps: the lowest corner of the box of its vertices.
            let mut origin = [i32::MAX; t3dd_math::AXES];
            for &vertex in vertices_of(self.meshlets, meshlet) {
                for (axis, low) in origin.iter_mut().enumerate() {
                    *low = (*low).min(grid.coordinates[vertex as usize][axis]);
                }
            }
            points.clear();
            points.extend(
                vertices_of(self.meshlets, meshlet)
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
                uv_ranges.push(self.uv_ranges[set][rank]);
            }
            for (slot, &vertex) in vertices_of(self.meshlets, meshlet).iter().enumerate() {
                let at = (meshlet.first_vertex as usize + slot) * layout.words as usize;
                let record = &mut vertices[at..at + layout.words as usize];
                self.write_record(record, &layout, vertex, origin, grid, rank);
            }
        }
        let triangle_count = self.meshlets.triangles.len() as u32;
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
                meshlet_count: meshlet_count as u32,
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

    /// The position of the vertex `vertex` as the card reads it, back from the grid, in metres.
    fn point(&self, grid: &Grid, vertex: usize) -> Point64 {
        let coordinates = grid.coordinates[vertex];
        core::array::from_fn(|axis| f64::from(coordinates[axis]) * self.step)
    }

    /// Writes the record of the vertex `vertex` of the meshlet of rank `meshlet`, of origin
    /// `origin`.
    fn write_record(
        &self,
        record: &mut [u32],
        layout: &VertexLayout,
        vertex: u32,
        origin: [i32; t3dd_math::AXES],
        grid: &Grid,
        meshlet: usize,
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
                let range = &self.uv_ranges[set][meshlet];
                let codes: [u16; t3dd_math::PAIR_PARTS] = core::array::from_fn(|part| {
                    ranged_code(value[part], range.min[part], range.scale[part])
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

/// The range of the texture coordinates `values` over the vertices `vertices`.
fn uv_range(values: &[[f32; t3dd_math::PAIR_PARTS]], vertices: &[u32]) -> UvRange {
    let mut low = [f32::INFINITY; t3dd_math::PAIR_PARTS];
    let mut high = [f32::NEG_INFINITY; t3dd_math::PAIR_PARTS];
    for &vertex in vertices {
        let value = values[vertex as usize];
        for part in 0..t3dd_math::PAIR_PARTS {
            low[part] = low[part].min(value[part]);
            high[part] = high[part].max(value[part]);
        }
    }
    let top = f64::from(u16::MAX);
    UvRange {
        min: low,
        scale: core::array::from_fn(|part| {
            ((f64::from(high[part]) - f64::from(low[part])) / top) as f32
        }),
    }
}

/// The code of the coordinate `value` on a range from `min`, of `scale` per code.
fn ranged_code(value: f32, min: f32, scale: f32) -> u16 {
    if scale <= 0.0 {
        return 0;
    }
    let code = ((f64::from(value) - f64::from(min)) / f64::from(scale)).round();
    code.clamp(0.0, f64::from(u16::MAX)) as u16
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
