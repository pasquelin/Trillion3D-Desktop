//! The seven basic shapes, made from their dimensions and subdivisions, then built as any mesh.
//!
//! Each shape is centred on the origin of its space, `+y` up, in metres; its faces turn their
//! front outward (counter-clockwise seen from outside); its vertices carry a normal, a tangent
//! along the first texture coordinate (the bitangent the cross product of the normal and the
//! tangent), and one set of texture coordinates over [0, 1]². A seam repeats its vertices, a
//! pole has one vertex per column, and a triangle of no area is never made.

use core::f32::consts::{FRAC_PI_2, PI, TAU};

use t3dd_math::Vec3;
use t3dd_math::transcendental::sin_cos_f32;

use crate::build::build_mesh;
use crate::built::BuiltMesh;
use crate::error::GeometryError;
use crate::format::TRIANGLE_CORNERS;
use crate::input::{BuildParams, MeshData, MeshPart};

/// Fixed (math): the least segments of a ring: three corners make the first closed polygon.
const LEAST_RING_SEGMENTS: u16 = 3;
/// Fixed (math): a half turn holds half the segments of a full turn, so that the cells of a
/// sphere stay as tall as they are wide.
const SEGMENTS_PER_HALF_TURN_DIVISOR: u16 = 2;
/// Fixed (math): a quarter turn holds a quarter of the segments of a full turn (the half sphere at
/// each end of a capsule).
const SEGMENTS_PER_QUARTER_TURN_DIVISOR: u16 = 4;
/// Fixed (math): the least rows of a sphere from pole to pole: two, so that a ring lies between
/// its poles.
const LEAST_SPHERE_ROWS: u16 = 2;
/// Fixed (math): the sign of a direction against its axis.
const NEGATIVE: f32 = -1.0;
/// Fixed (math): the six faces of a box.
const BOX_FACES: usize = 6;
/// Fixed (math): the twelve triangles of a box, two per face, which no subdivision changes: the
/// least bound of the triangles of a shape, under which not even a box is made.
pub(crate) const BOX_TRIANGLES: u32 =
    t3dd_base::exact_u32_of_usize(BOX_FACES * QUAD_TRIANGLES.len() / TRIANGLE_CORNERS);
/// Fixed (math): a row of cells of a surface of revolution lies between two rings.
const RINGS_PER_ROW: usize = 2;
/// Fixed (math): the four corners of a face of a box.
const QUAD_CORNERS: usize = 4;
/// Fixed (structure): the two triangles of a face of a box, by the ranks of its four corners
/// (corner `k` at the first texture coordinate `k & 1` and the second `k >> 1`), counter-clockwise
/// seen from outside.
const QUAD_TRIANGLES: [u32; 6] = [0, 1, 3, 0, 3, 2];

/// A basic shape, by its dimensions in metres and its subdivisions.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ShapeDesc {
    /// A box, by its half extent on each axis.
    Box {
        /// The half extents.
        half: [f32; t3dd_math::AXES],
    },
    /// A sphere: `segments` around, half as many from pole to pole.
    Sphere {
        /// The radius.
        radius: f32,
        /// The segments around, three at least.
        segments: u16,
    },
    /// A plane in `x` and `z`, facing `+y`, cut in `cells` × `cells`.
    Plane {
        /// The half extents along `x` and `z`.
        half: [f32; t3dd_math::PAIR_PARTS],
        /// The cells along each side, one at least.
        cells: u16,
    },
    /// A cylinder along `y`, closed at both ends.
    Cylinder {
        /// The radius.
        radius: f32,
        /// The half height.
        half_height: f32,
        /// The segments around, three at least.
        segments: u16,
    },
    /// A cone along `y`, its base below, its apex above, closed at its base.
    Cone {
        /// The radius of the base.
        radius: f32,
        /// The height, from the base to the apex.
        height: f32,
        /// The segments around, three at least.
        segments: u16,
    },
    /// A capsule along `y`: a cylinder ended by two half spheres.
    Capsule {
        /// The radius.
        radius: f32,
        /// The half height of the cylinder between the half spheres.
        half_height: f32,
        /// The segments around, three at least; a quarter as many on each half sphere.
        segments: u16,
    },
    /// A torus around `y`.
    Torus {
        /// The radius of the circle of the centres of the tube.
        major: f32,
        /// The radius of the tube, below the major one.
        minor: f32,
        /// The segments around the axis and around the tube, three at least.
        segments: u16,
    },
}

/// Whether [`build_shape`] can make `shape` under a bound of `max_shape_triangles` triangles: the
/// check it makes first, nothing of the mesh made.
///
/// # Errors
///
/// `geometry.shape_invalid` for a dimension that is not over zero, too few segments or more
/// triangles than the bound; `geometry.too_large` past 32 bits.
pub fn check_shape(shape: &ShapeDesc, max_shape_triangles: u32) -> Result<(), GeometryError> {
    plan(shape, max_shape_triangles).map(drop)
}

/// Makes the shape `shape` and builds it under `params`. The counts of its vertices and
/// triangles are known before anything is allocated: a shape of more than
/// `params.max_shape_triangles` triangles is refused (`geometry.shape_invalid`), one whose
/// vertices or indices would pass 32 bits too (`geometry.too_large`).
pub fn build_shape(shape: &ShapeDesc, params: &BuildParams) -> Result<BuiltMesh, GeometryError> {
    // The parameters first: nothing of the shape is counted or made under parameters refused.
    params.check()?;
    let mesh = plan(shape, params.max_shape_triangles)?.make();
    let uvs = [mesh.uvs.as_slice()];
    let parts = [MeshPart {
        first_index: 0,
        index_count: u32::try_from(mesh.indices.len()).map_err(|_| GeometryError::TooLarge)?,
        material_slot: 0,
    }];
    let data = MeshData {
        positions: &mesh.positions,
        normals: Some(&mesh.normals),
        tangents: Some(&mesh.tangents),
        uvs: &uvs,
        colors: None,
        indices: &mesh.indices,
        parts: &parts,
    };
    build_mesh(&data, params)
}

/// A shape made, before its build.
struct ShapeMesh {
    positions: Vec<[f32; t3dd_math::AXES]>,
    normals: Vec<[f32; t3dd_math::AXES]>,
    tangents: Vec<[f32; t3dd_math::VEC4_AXES]>,
    uvs: Vec<[f32; t3dd_math::PAIR_PARTS]>,
    indices: Vec<u32>,
}

/// The room of a shape, known before anything of it is allocated.
#[derive(Clone, Copy)]
struct ShapeRoom {
    vertices: usize,
    indices: usize,
}

impl ShapeRoom {
    /// That of `vertices` vertices and `triangles` triangles, if it is within `max_triangles` and
    /// its vertices and indices within 32 bits.
    fn of(vertices: u64, triangles: u64, max_triangles: u32) -> Result<Self, GeometryError> {
        if triangles > u64::from(max_triangles) {
            return Err(GeometryError::ShapeInvalid);
        }
        let held = |count: u64| {
            u32::try_from(count)
                .ok()
                .and_then(|count| usize::try_from(count).ok())
                .ok_or(GeometryError::TooLarge)
        };
        Ok(Self {
            vertices: held(vertices)?,
            indices: held(triangles * TRIANGLE_CORNERS as u64)?,
        })
    }

    /// An empty mesh, its tables reserved.
    fn reserved(self) -> ShapeMesh {
        ShapeMesh {
            positions: Vec::with_capacity(self.vertices),
            normals: Vec::with_capacity(self.vertices),
            tangents: Vec::with_capacity(self.vertices),
            uvs: Vec::with_capacity(self.vertices),
            indices: Vec::with_capacity(self.indices),
        }
    }
}

/// What a shape that can be made is made of.
enum ShapeParts {
    Box {
        half: [f32; t3dd_math::AXES],
    },
    Plane {
        half: [f32; t3dd_math::PAIR_PARTS],
        cells: u16,
    },
    /// The surface of revolution of `rings`, closed by the discs `caps`, each a radius and a height.
    Revolved {
        rings: Vec<Ring>,
        around: u16,
        caps: Vec<(f32, f32)>,
    },
}

/// A shape that can be made, and its room.
struct ShapePlan {
    room: ShapeRoom,
    parts: ShapeParts,
}

impl ShapePlan {
    /// Its vertices and triangles.
    fn make(self) -> ShapeMesh {
        let mut mesh = self.room.reserved();
        match self.parts {
            ShapeParts::Box { half } => make_box(&mut mesh, half),
            ShapeParts::Plane { half, cells } => make_plane(&mut mesh, half, cells),
            ShapeParts::Revolved {
                rings,
                around,
                caps,
            } => {
                revolve(&mut mesh, &rings, around);
                for (radius, height) in caps {
                    cap(&mut mesh, radius, height, around);
                }
            }
        }
        mesh
    }
}

/// A ring of a surface of revolution around `y`: its radius, its height, and the normal of the
/// profile there, in (radius, height).
#[derive(Clone, Copy)]
struct Ring {
    radius: f32,
    height: f32,
    normal: [f32; t3dd_math::PAIR_PARTS],
}

/// What `shape` is made of, or why it cannot be made.
fn plan(shape: &ShapeDesc, max_triangles: u32) -> Result<ShapePlan, GeometryError> {
    let quad_triangles = (QUAD_TRIANGLES.len() / TRIANGLE_CORNERS) as u64;
    match *shape {
        ShapeDesc::Box { half } => {
            positive(&half)?;
            let faces = BOX_FACES as u64;
            let room = ShapeRoom::of(
                faces * QUAD_CORNERS as u64,
                u64::from(BOX_TRIANGLES),
                max_triangles,
            )?;
            Ok(ShapePlan {
                room,
                parts: ShapeParts::Box { half },
            })
        }
        ShapeDesc::Sphere { radius, segments } => {
            positive(&[radius])?;
            let around = ring_segments(segments)?;
            let rows = (segments / SEGMENTS_PER_HALF_TURN_DIVISOR).max(LEAST_SPHERE_ROWS);
            let rings = arc(radius, 0.0, -FRAC_PI_2, PI, rows);
            revolved_shape(rings, around, Vec::new(), max_triangles)
        }
        ShapeDesc::Plane { half, cells } => {
            positive(&half)?;
            if cells == 0 {
                return Err(GeometryError::ShapeInvalid);
            }
            let side = u64::from(cells);
            let room = ShapeRoom::of(
                (side + 1) * (side + 1),
                side * side * quad_triangles,
                max_triangles,
            )?;
            Ok(ShapePlan {
                room,
                parts: ShapeParts::Plane { half, cells },
            })
        }
        ShapeDesc::Cylinder {
            radius,
            half_height,
            segments,
        } => {
            positive(&[radius, half_height])?;
            let around = ring_segments(segments)?;
            let side_ring = |height| Ring {
                radius,
                height,
                normal: [1.0, 0.0],
            };
            let side = vec![side_ring(-half_height), side_ring(half_height)];
            let caps = vec![(radius, -half_height), (radius, half_height)];
            revolved_shape(side, around, caps, max_triangles)
        }
        ShapeDesc::Cone {
            radius,
            height,
            segments,
        } => {
            positive(&[radius, height])?;
            let around = ring_segments(segments)?;
            let slope = Vec3::new(height, radius, 0.0).length();
            let normal = [height / slope, radius / slope];
            let half_height = height * t3dd_math::HALF;
            let side = vec![
                Ring {
                    radius,
                    height: -half_height,
                    normal,
                },
                Ring {
                    radius: 0.0,
                    height: half_height,
                    normal,
                },
            ];
            revolved_shape(side, around, vec![(radius, -half_height)], max_triangles)
        }
        ShapeDesc::Capsule {
            radius,
            half_height,
            segments,
        } => {
            positive(&[radius, half_height])?;
            let around = ring_segments(segments)?;
            let rows = (segments / SEGMENTS_PER_QUARTER_TURN_DIVISOR).max(1);
            let mut rings = arc(radius, -half_height, -FRAC_PI_2, FRAC_PI_2, rows);
            rings.extend(arc(radius, half_height, 0.0, FRAC_PI_2, rows));
            revolved_shape(rings, around, Vec::new(), max_triangles)
        }
        ShapeDesc::Torus {
            major,
            minor,
            segments,
        } => {
            positive(&[major, minor])?;
            // The tube stays clear of the axis: a ring of radius zero or below would fold it.
            if minor >= major {
                return Err(GeometryError::ShapeInvalid);
            }
            let around = ring_segments(segments)?;
            let tube: Vec<Ring> = (0..=around)
                .map(|row| {
                    let (sin, cos) = sin_cos_f32(TAU * f32::from(row) / f32::from(around));
                    Ring {
                        radius: major + minor * cos,
                        height: minor * sin,
                        normal: [cos, sin],
                    }
                })
                .collect();
            revolved_shape(tube, around, Vec::new(), max_triangles)
        }
    }
}

/// A shape made of the surface the rings sweep in `around` segments, closed by the discs `caps`,
/// each by its radius and its height.
fn revolved_shape(
    rings: Vec<Ring>,
    around: u16,
    caps: Vec<(f32, f32)>,
    max_triangles: u32,
) -> Result<ShapePlan, GeometryError> {
    let (vertices, triangles) = revolved(&rings, around);
    let (cap_vertices, cap_triangles) = capped(around);
    let discs = caps.len() as u64;
    let room = ShapeRoom::of(
        vertices + discs * cap_vertices,
        triangles + discs * cap_triangles,
        max_triangles,
    )?;
    Ok(ShapePlan {
        room,
        parts: ShapeParts::Revolved {
            rings,
            around,
            caps,
        },
    })
}

/// Every dimension is a finite number above zero.
fn positive(dimensions: &[f32]) -> Result<(), GeometryError> {
    if dimensions
        .iter()
        .all(|&value| value.is_finite() && value > 0.0)
    {
        Ok(())
    } else {
        Err(GeometryError::ShapeInvalid)
    }
}

/// The segments of a ring, if there are enough.
fn ring_segments(segments: u16) -> Result<u16, GeometryError> {
    if segments < LEAST_RING_SEGMENTS {
        return Err(GeometryError::ShapeInvalid);
    }
    Ok(segments)
}

/// The rings of an arc of a circle of radius `radius` centred at height `centre`, from the angle
/// `from` over `span` (radians, from the equator, up positive), in `rows` rows.
fn arc(radius: f32, centre: f32, from: f32, span: f32, rows: u16) -> Vec<Ring> {
    (0..=rows)
        .map(|row| {
            let angle = from + span * f32::from(row) / f32::from(rows);
            let (sin, cos) = sin_cos_f32(angle);
            // At a pole the radius is zero, exactly, whatever the rounding of the cosine.
            let at_pole = (angle.abs() - FRAC_PI_2).abs() <= f32::EPSILON;
            let cos = if at_pole { 0.0 } else { cos };
            Ring {
                radius: radius * cos,
                height: centre + radius * sin,
                normal: [cos, sin],
            }
        })
        .collect()
}

/// The counts of the vertices and of the triangles [`revolve`] makes of `rings` in `around`
/// segments.
fn revolved(rings: &[Ring], around: u16) -> (u64, u64) {
    let columns = u64::from(around) + 1;
    let vertices = rings.len() as u64 * columns;
    let triangles = rings
        .windows(RINGS_PER_ROW)
        .map(|pair| {
            let made = u64::from(pair[0].radius > 0.0) + u64::from(pair[1].radius > 0.0);
            made * u64::from(around)
        })
        .sum();
    (vertices, triangles)
}

/// The surface the rings sweep around `y`, in `around` segments: a column of vertices per segment
/// and one more for the seam; a ring of radius zero (a pole) makes no triangle of no area.
fn revolve(mesh: &mut ShapeMesh, rings: &[Ring], around: u16) {
    // Every index made is within 32 bits, checked when the mesh was reserved.
    let first = mesh.positions.len() as u32;
    let columns = u32::from(around) + 1;
    let last_row = rings.len() - 1;
    for (row, ring) in rings.iter().enumerate() {
        for column in 0..columns {
            let turn = column as f32 / f32::from(around);
            let (sin, cos) = sin_cos_f32(TAU * turn);
            mesh.positions
                .push([ring.radius * sin, ring.height, ring.radius * cos]);
            let [out, up] = ring.normal;
            let normal = [out * sin, up, out * cos];
            mesh.normals
                .push(Vec3::from_array(normal).normalize().to_array());
            mesh.tangents.push([cos, 0.0, -sin, 1.0]);
            mesh.uvs.push([turn, row as f32 / last_row as f32]);
        }
    }
    for row in 0..last_row {
        let low = first + row as u32 * columns;
        let high = low + columns;
        for column in 0..u32::from(around) {
            let (a, b) = (low + column, low + column + 1);
            let (c, d) = (high + column + 1, high + column);
            if rings[row].radius > 0.0 {
                mesh.indices.extend_from_slice(&[a, b, c]);
            }
            if rings[row + 1].radius > 0.0 {
                mesh.indices.extend_from_slice(&[a, c, d]);
            }
        }
    }
}

/// The counts of the vertices and of the triangles [`cap`] makes in `around` segments: its centre
/// and a column per segment and one more for the seam; a triangle per segment.
fn capped(around: u16) -> (u64, u64) {
    (u64::from(around) + 1 + 1, u64::from(around))
}

/// A disc of radius `radius` at height `height`, facing up if it is above the origin and down
/// otherwise, a fan around its centre.
fn cap(mesh: &mut ShapeMesh, radius: f32, height: f32, around: u16) {
    let up = height > 0.0;
    let facing = if up { 1.0 } else { NEGATIVE };
    // Every index made is within 32 bits, checked when the mesh was reserved.
    let centre = mesh.positions.len() as u32;
    let mut push = |position: [f32; t3dd_math::AXES], uv: [f32; t3dd_math::PAIR_PARTS]| {
        mesh.positions.push(position);
        mesh.normals.push([0.0, facing, 0.0]);
        mesh.tangents.push([1.0, 0.0, 0.0, 1.0]);
        mesh.uvs.push(uv);
    };
    push([0.0, height, 0.0], [t3dd_math::HALF, t3dd_math::HALF]);
    for column in 0..=u32::from(around) {
        let (sin, cos) = sin_cos_f32(TAU * column as f32 / f32::from(around));
        push(
            [radius * sin, height, radius * cos],
            [
                t3dd_math::HALF * (1.0 + sin),
                t3dd_math::HALF * (1.0 - facing * cos),
            ],
        );
    }
    for column in 0..u32::from(around) {
        let p = centre + 1 + column;
        let q = p + 1;
        let triangle = if up { [centre, p, q] } else { [centre, q, p] };
        mesh.indices.extend_from_slice(&triangle);
    }
}

/// A box: four vertices and two triangles per face.
fn make_box(mesh: &mut ShapeMesh, half: [f32; t3dd_math::AXES]) {
    // Each face by its normal axis and sign; its first texture direction is the next axis turned
    // so that the face is seen counter-clockwise from outside.
    for face in 0..BOX_FACES {
        let axis = face % t3dd_math::AXES;
        let sign = if face < t3dd_math::AXES {
            1.0
        } else {
            NEGATIVE
        };
        let mut normal = [0.0; t3dd_math::AXES];
        normal[axis] = sign;
        let mut u_dir = [0.0; t3dd_math::AXES];
        u_dir[(axis + 1) % t3dd_math::AXES] = sign;
        let mut v_dir = [0.0; t3dd_math::AXES];
        v_dir[(axis + TRIANGLE_CORNERS - 1) % t3dd_math::AXES] = 1.0;
        let first = mesh.positions.len() as u32;
        for corner in 0..QUAD_CORNERS {
            let (u, v) = ((corner & 1) as f32, ((corner >> 1) & 1) as f32);
            let (su, sv) = (u + u - 1.0, v + v - 1.0);
            let position: [f32; t3dd_math::AXES] = core::array::from_fn(|at| {
                (normal[at] + su * u_dir[at] + sv * v_dir[at]) * half[at]
            });
            mesh.positions.push(position);
            mesh.normals.push(normal);
            mesh.tangents.push([u_dir[0], u_dir[1], u_dir[2], 1.0]);
            mesh.uvs.push([u, v]);
        }
        mesh.indices
            .extend(QUAD_TRIANGLES.iter().map(|corner| first + corner));
    }
}

/// A plane facing `+y`, in `cells` × `cells`.
fn make_plane(mesh: &mut ShapeMesh, half: [f32; t3dd_math::PAIR_PARTS], cells: u16) {
    let columns = u32::from(cells) + 1;
    for row in 0..columns {
        for column in 0..columns {
            let (u, v) = (
                column as f32 / f32::from(cells),
                row as f32 / f32::from(cells),
            );
            mesh.positions
                .push([(u + u - 1.0) * half[0], 0.0, (1.0 - v - v) * half[1]]);
            mesh.normals.push([0.0, 1.0, 0.0]);
            mesh.tangents.push([1.0, 0.0, 0.0, 1.0]);
            mesh.uvs.push([u, v]);
        }
    }
    for row in 0..u32::from(cells) {
        for column in 0..u32::from(cells) {
            let a = row * columns + column;
            let (b, c, d) = (a + 1, a + columns + 1, a + columns);
            mesh.indices.extend_from_slice(&[a, b, c, a, c, d]);
        }
    }
}
