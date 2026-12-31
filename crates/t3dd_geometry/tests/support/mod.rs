//! Aids of the tests of the crate: test meshes, and a reading of a built mesh written from the
//! format as `shaders/meshlet.slang` describes it, independent of the code that writes it.

use t3dd_geometry::{
    BuildParams, BuiltMesh, MeshData, MeshPart, MeshletHeader, MeshletLimits, VertexLayout,
};

/// Build parameters.
pub fn params(max_vertices: u16, max_triangles: u16, precision_m: f32) -> BuildParams {
    BuildParams {
        limits: MeshletLimits {
            max_vertices,
            max_triangles,
        },
        position_precision_m: precision_m,
        cone_weight: 0.5,
        max_shape_triangles: 1 << 24,
    }
}

/// The parameters of the renderer's defaults: 64 vertices, 124 triangles, 0.1 mm, a cone weight of
/// 0.5, shapes of 2^24 triangles at most.
pub fn default_params() -> BuildParams {
    params(64, 124, 1.0e-4)
}

/// An owned mesh, borrowed as a [`MeshData`] by [`OwnedMesh::data`].
#[derive(Clone, Default)]
pub struct OwnedMesh {
    pub positions: Vec<[f32; 3]>,
    pub normals: Option<Vec<[f32; 3]>>,
    pub tangents: Option<Vec<[f32; 4]>>,
    pub uvs: Vec<Vec<[f32; 2]>>,
    pub colors: Option<Vec<[f32; 4]>>,
    pub indices: Vec<u32>,
    pub parts: Vec<MeshPart>,
}

impl OwnedMesh {
    /// A mesh of `positions` and `indices` alone, in one part of material slot 0 over all its
    /// indices.
    pub fn in_one_part(positions: Vec<[f32; 3]>, indices: Vec<u32>) -> Self {
        let parts = vec![MeshPart {
            first_index: 0,
            index_count: indices.len() as u32,
            material_slot: 0,
        }];
        Self {
            positions,
            indices,
            parts,
            ..Self::default()
        }
    }

    /// Builds it, the sets of texture coordinates borrowed in `sets`.
    pub fn build(&self, params: &BuildParams) -> Result<BuiltMesh, t3dd_geometry::GeometryError> {
        let sets: Vec<&[[f32; 2]]> = self.uvs.iter().map(Vec::as_slice).collect();
        t3dd_geometry::build_mesh(&self.data(&sets), params)
    }

    /// The mesh as the build takes it.
    pub fn data<'a>(&'a self, sets: &'a [&'a [[f32; 2]]]) -> MeshData<'a> {
        MeshData {
            positions: &self.positions,
            normals: self.normals.as_deref(),
            tangents: self.tangents.as_deref(),
            uvs: sets,
            colors: self.colors.as_deref(),
            indices: &self.indices,
            parts: &self.parts,
        }
    }
}

/// The generator of the tests of t3dd_geometry, on `t3dd_base::test_support::Draws`, with values
/// in an interval (`unit`, `between`).
pub struct Draws(t3dd_base::test_support::Draws);

impl Draws {
    /// The generator of `seed`, spread over the 64 bits by the golden ratio.
    pub fn new(seed: u64) -> Self {
        Self(t3dd_base::test_support::Draws::new(
            seed.wrapping_mul(t3dd_base::mix::GAMMA),
        ))
    }

    /// A value in [0, 1).
    pub fn unit(&mut self) -> f64 {
        t3dd_math::draw::unit_f64(self.0.number())
    }

    /// A value in [low, high).
    pub fn between(&mut self, low: f64, high: f64) -> f64 {
        low + (high - low) * self.unit()
    }
}

/// A wavy surface of `cells` × `cells` cells over `size` metres, with normals, tangents, two sets
/// of texture coordinates (one over [0, 1], one over [0, 40]) and colours, in two parts.
pub fn wavy_surface(cells: u32, size: f32) -> OwnedMesh {
    let columns = cells + 1;
    let mut mesh = OwnedMesh::default();
    let mut normals = Vec::new();
    let mut tangents = Vec::new();
    let mut colors = Vec::new();
    let mut first_set = Vec::new();
    let mut second_set = Vec::new();
    for row in 0..columns {
        for column in 0..columns {
            let (u, v) = (column as f32 / cells as f32, row as f32 / cells as f32);
            let (x, z) = ((u - 0.5) * size, (0.5 - v) * size);
            let y = 0.1 * size * (x * 7.0 / size).sin() * (z * 5.0 / size).cos();
            mesh.positions.push([x, y, z]);
            let dx = 0.1 * 7.0 * (x * 7.0 / size).cos() * (z * 5.0 / size).cos();
            let dz = -0.1 * 5.0 * (x * 7.0 / size).sin() * (z * 5.0 / size).sin();
            normals.push([-dx, 1.0, -dz]);
            tangents.push([1.0, dx, 0.0, if row % 2 == 0 { 1.0 } else { -1.0 }]);
            first_set.push([u, v]);
            second_set.push([u * 40.0, v * 40.0]);
            colors.push([u, v, 0.25, 1.0]);
        }
    }
    for row in 0..cells {
        for column in 0..cells {
            let a = row * columns + column;
            let (b, c, d) = (a + 1, a + columns + 1, a + columns);
            mesh.indices.extend_from_slice(&[a, b, c, a, c, d]);
        }
    }
    let half = (mesh.indices.len() / 6 / 2 * 6) as u32;
    mesh.parts = vec![
        MeshPart {
            first_index: 0,
            index_count: half,
            material_slot: 3,
        },
        MeshPart {
            first_index: half,
            index_count: mesh.indices.len() as u32 - half,
            material_slot: 7,
        },
    ];
    mesh.normals = Some(normals);
    mesh.tangents = Some(tangents);
    mesh.colors = Some(colors);
    mesh.uvs = vec![first_set, second_set];
    mesh
}

/// A strip of `segments` quads along x, each half a metre long and 0.3 m wide, two triangles each,
/// in one part.
pub fn strip(segments: u32) -> OwnedMesh {
    let mut positions = Vec::new();
    for at in 0..=segments {
        let x = at as f32 * 0.5;
        positions.push([x, 0.0, 0.0]);
        positions.push([x, 0.0, -0.3]);
    }
    let mut indices = Vec::new();
    for at in 0..segments {
        let (a, b, c, d) = (2 * at, 2 * at + 2, 2 * at + 3, 2 * at + 1);
        indices.extend_from_slice(&[a, b, c, a, c, d]);
    }
    OwnedMesh::in_one_part(positions, indices)
}

/// A header, read field by field from its packed words.
#[derive(Clone, Copy, Debug)]
pub struct Header {
    pub center: [f64; 3],
    pub radius: f64,
    pub axis_code: [u16; 2],
    pub sine_code: u8,
    pub flags: u8,
    pub first_vertex: usize,
    pub first_triangle: usize,
    pub vertex_count: usize,
    pub triangle_count: usize,
    pub material_slot: u16,
    pub origin: [i64; 3],
}

/// Reads a header.
pub fn header(header: &MeshletHeader) -> Header {
    let cone = header.cone_and_flags;
    let counts = header.counts_and_material;
    Header {
        center: header.sphere_center.map(f64::from),
        radius: f64::from(header.sphere_radius),
        axis_code: [(cone & 0xff) as u16, ((cone >> 8) & 0xff) as u16],
        sine_code: ((cone >> 16) & 0xff) as u8,
        flags: (cone >> 24) as u8,
        first_vertex: header.first_vertex as usize,
        first_triangle: header.first_triangle as usize,
        vertex_count: (counts & 0xff) as usize + 1,
        triangle_count: ((counts >> 8) & 0xff) as usize + 1,
        material_slot: (counts >> 16) as u16,
        origin: header.origin.map(i64::from),
    }
}

/// The step of the grid of a mesh, in metres.
pub fn step(mesh: &BuiltMesh) -> f64 {
    2.0_f64.powi(mesh.grid_exponent())
}

/// The record of the vertex `local` of the meshlet `meshlet`.
pub fn record<'m>(mesh: &'m BuiltMesh, meshlet: &Header, local: usize) -> &'m [u32] {
    let layout: VertexLayout = mesh.attributes().layout();
    let words = layout.words as usize;
    let at = (meshlet.first_vertex + local) * words;
    &mesh.vertices()[at..at + words]
}

/// The coordinates of a vertex in the grid of the mesh, in steps.
pub fn grid_coordinates(mesh: &BuiltMesh, meshlet: &Header, local: usize) -> [i64; 3] {
    let record = record(mesh, meshlet, local);
    let offsets = [
        i64::from(record[0] & 0xffff),
        i64::from(record[0] >> 16),
        i64::from(record[1] & 0xffff),
    ];
    [0, 1, 2].map(|axis| meshlet.origin[axis] + offsets[axis])
}

/// The position of a vertex as the card reads it, in metres: its coordinate on the grid in single
/// precision, times the step.
pub fn position(mesh: &BuiltMesh, meshlet: &Header, local: usize) -> [f64; 3] {
    let step = step(mesh) as f32;
    grid_coordinates(mesh, meshlet, local).map(|value| f64::from(value as f32 * step))
}

/// The local indices of the triangle `triangle` of the meshlet.
pub fn triangle(mesh: &BuiltMesh, meshlet: &Header, triangle: usize) -> [usize; 3] {
    let bytes: &[u8] = bytemuck::cast_slice(mesh.triangles());
    let at = (meshlet.first_triangle + triangle) * 3;
    [
        bytes[at] as usize,
        bytes[at + 1] as usize,
        bytes[at + 2] as usize,
    ]
}

/// Every header of a mesh, read.
pub fn headers(mesh: &BuiltMesh) -> Vec<Header> {
    mesh.headers().iter().map(header).collect()
}

/// The unit direction of an octahedral code on `bits` bits, in single precision as a shader reads
/// it.
pub fn octahedral(code: [u16; 2], bits: u32) -> [f64; 3] {
    let top = ((1_u32 << bits) - 1) as f32;
    let x = f32::from(code[0]) / top * 2.0 - 1.0;
    let y = f32::from(code[1]) / top * 2.0 - 1.0;
    let z = 1.0 - x.abs() - y.abs();
    let t = (-z).max(0.0);
    let x = if x >= 0.0 { x - t } else { x + t };
    let y = if y >= 0.0 { y - t } else { y + t };
    let length = (x * x + y * y + z * z).sqrt();
    [x / length, y / length, z / length].map(f64::from)
}

/// The value of a float of 16 bits.
pub fn half(bits: u16) -> f64 {
    let sign = if bits & 0x8000 != 0 { -1.0 } else { 1.0 };
    let exponent = i32::from((bits >> 10) & 0x1f);
    let mantissa = f64::from(bits & 0x3ff);
    if exponent == 0 {
        sign * mantissa * 2.0_f64.powi(-24)
    } else {
        sign * (1.0 + mantissa / 1024.0) * 2.0_f64.powi(exponent - 15)
    }
}

/// `a − b`.
pub fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

/// The dot product.
pub fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// The cross product.
pub fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// The angle between two directions, in radians, well conditioned near zero.
pub fn angle(a: [f64; 3], b: [f64; 3]) -> f64 {
    length(cross(a, b)).atan2(dot(a, b))
}

/// The length.
pub fn length(a: [f64; 3]) -> f64 {
    dot(a, a).sqrt()
}

/// For each vertex of each meshlet, the vertex of `positions` nearest to its position, and the
/// distance per axis.
pub fn nearest_sources(mesh: &BuiltMesh, positions: &[[f32; 3]]) -> Vec<Vec<(usize, f64)>> {
    headers(mesh)
        .iter()
        .map(|meshlet| {
            (0..meshlet.vertex_count)
                .map(|local| {
                    let at = position(mesh, meshlet, local);
                    positions
                        .iter()
                        .enumerate()
                        .map(|(source, p)| {
                            let error = (0..3)
                                .map(|axis| (at[axis] - f64::from(p[axis])).abs())
                                .fold(0.0, f64::max);
                            (source, error)
                        })
                        .min_by(|a, b| a.1.total_cmp(&b.1))
                        .unwrap_or((usize::MAX, f64::INFINITY))
                })
                .collect()
        })
        .collect()
}
