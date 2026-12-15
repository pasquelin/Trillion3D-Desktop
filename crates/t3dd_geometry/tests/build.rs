//! The tests of the lot `geometrie-L1` (renderer.md §12): the meshlets, the grid, the bounds, the
//! arrays ready to upload, the determinism, the seven basic shapes, the refusals and the layout of
//! the header against its Slang source.

mod support;

/// What a test gives: nothing, or why it failed.
type Outcome = Result<(), Box<dyn std::error::Error>>;

use std::collections::BTreeMap;

use support::{
    Draws, OwnedMesh, cross, default_params, dot, grid_coordinates, half, header, headers, length,
    nearest_sources, octahedral, params, position, record, step, sub, triangle, wavy_surface,
};
use t3dd_base::HasErrorCode;
use t3dd_geometry::{
    BuiltMesh, CoarseningCause, GeometryError, MESHLET_FLAG_SPLIT, MESHLET_HEADER_BYTES, MeshPart,
    MeshletHeader, ShapeDesc, build_shape, codes,
};

/// Every shape of each sort, at dimensions and subdivisions of a scene.
fn shapes() -> Vec<ShapeDesc> {
    vec![
        ShapeDesc::Box {
            half: [0.5, 1.0, 1.5],
        },
        ShapeDesc::Sphere {
            radius: 1.0,
            segments: 48,
        },
        ShapeDesc::Plane {
            half: [10.0, 5.0],
            cells: 16,
        },
        ShapeDesc::Cylinder {
            radius: 0.5,
            half_height: 1.0,
            segments: 32,
        },
        ShapeDesc::Cone {
            radius: 0.75,
            height: 2.0,
            segments: 32,
        },
        ShapeDesc::Capsule {
            radius: 0.4,
            half_height: 0.8,
            segments: 32,
        },
        ShapeDesc::Torus {
            major: 1.0,
            minor: 0.25,
            segments: 32,
        },
    ]
}

/// Every triangle of the mesh as the positions of its corners, back from the grid.
fn decoded_triangles(mesh: &BuiltMesh) -> Vec<[[f64; 3]; 3]> {
    let mut all = Vec::new();
    for meshlet in headers(mesh) {
        for t in 0..meshlet.triangle_count {
            let corners = triangle(mesh, &meshlet, t);
            all.push(corners.map(|corner| position(mesh, &meshlet, corner)));
        }
    }
    all
}

#[test]
fn meshlets_respect_their_limits() -> Outcome {
    let mesh = wavy_surface(60, 8.0);
    for (max_vertices, max_triangles) in [
        (64, 124),
        (64, 64),
        (128, 128),
        (256, 128),
        (3, 1),
        (32, 96),
    ] {
        let built = mesh.build(&params(max_vertices, max_triangles, 1.0e-4))?;
        let mut triangles = 0;
        for meshlet in headers(&built) {
            assert!(meshlet.vertex_count <= usize::from(max_vertices));
            assert!(meshlet.triangle_count <= usize::from(max_triangles));
            let mut used = vec![false; meshlet.vertex_count];
            for t in 0..meshlet.triangle_count {
                for corner in triangle(&built, &meshlet, t) {
                    assert!(corner < meshlet.vertex_count);
                    used[corner] = true;
                }
            }
            assert!(
                used.iter().all(|&u| u),
                "a vertex of a meshlet is in a triangle"
            );
            triangles += meshlet.triangle_count;
        }
        assert_eq!(triangles, mesh.indices.len() / 3);
        let fill = built.report().mean_fill;
        assert!(fill > 0.0 && fill <= 1.0, "{fill}");
    }
    Ok(())
}

#[test]
fn meshlets_are_well_filled_on_a_connected_surface() -> Outcome {
    let built = wavy_surface(80, 8.0).build(&default_params())?;
    // 64 vertices hold at most about 2 × 64 triangles of a regular grid, under the 124 asked: the
    // vertex bound fills first; the fill counts against the triangles.
    let fill = built.report().mean_fill;
    assert!(fill > 0.6, "mean fill {fill}");
    Ok(())
}

#[test]
fn quantized_positions_hold_the_requested_precision() -> Outcome {
    let mesh = wavy_surface(30, 6.0);
    for precision in [1.0e-4_f32, 1.0e-3, 0.01, 2.0e-5] {
        let built = mesh.build(&params(64, 124, precision))?;
        let step = step(&built);
        assert!(step <= f64::from(precision) && step > f64::from(precision) / 2.0);
        assert!(built.report().precision_lowered.is_none());
        for meshlet in nearest_sources(&built, &mesh.positions) {
            for (_, error) in meshlet {
                assert!(error <= step / 2.0, "{error} over half a step of {step}");
            }
        }
    }
    Ok(())
}

#[test]
fn every_triangle_comes_back_once_with_its_winding() -> Outcome {
    let mesh = wavy_surface(24, 4.0);
    let built = mesh.build(&default_params())?;
    let sources = nearest_sources(&built, &mesh.positions);
    let mut seen = BTreeMap::new();
    for (meshlet, sources) in headers(&built).iter().zip(&sources) {
        assert!([3, 7].contains(&meshlet.material_slot));
        for t in 0..meshlet.triangle_count {
            let [a, b, c] = triangle(&built, meshlet, t).map(|corner| sources[corner].0 as u32);
            // The rotation that starts at the lowest index keeps the winding.
            let rotated = if a <= b && a <= c {
                [a, b, c]
            } else if b <= c {
                [b, c, a]
            } else {
                [c, a, b]
            };
            *seen.entry(rotated).or_insert(0) += 1;
        }
    }
    for source in mesh.indices.chunks(3) {
        let [a, b, c] = [source[0], source[1], source[2]];
        let rotated = if a <= b && a <= c {
            [a, b, c]
        } else if b <= c {
            [b, c, a]
        } else {
            [c, a, b]
        };
        assert_eq!(seen.remove(&rotated), Some(1), "{rotated:?}");
    }
    assert!(seen.is_empty());
    Ok(())
}

#[test]
fn shared_vertices_quantize_identically() -> Outcome {
    let mesh = wavy_surface(40, 7.3);
    let built = mesh.build(&params(64, 64, 2.5e-4))?;
    let sources = nearest_sources(&built, &mesh.positions);
    let mut placed: BTreeMap<usize, Vec<[i64; 3]>> = BTreeMap::new();
    for (meshlet, sources) in headers(&built).iter().zip(&sources) {
        for (local, (source, _)) in sources.iter().enumerate() {
            placed
                .entry(*source)
                .or_default()
                .push(grid_coordinates(&built, meshlet, local));
        }
    }
    let shared = placed.values().filter(|copies| copies.len() > 1).count();
    assert!(
        shared > 100,
        "the surface has vertices shared by meshlets: {shared}"
    );
    for copies in placed.values() {
        assert!(
            copies.windows(2).all(|pair| pair[0] == pair[1]),
            "a crack: {copies:?}"
        );
    }
    Ok(())
}

#[test]
fn oversized_meshlet_is_split_or_its_grid_coarsened() -> Outcome {
    // A strip of triangles half a metre long, 40 m in all: at 0.1 mm a meshlet spans 4 m at most.
    let mut strip = OwnedMesh::default();
    let segments = 80;
    for at in 0..=segments {
        let x = at as f32 * 0.5;
        strip.positions.push([x, 0.0, 0.0]);
        strip.positions.push([x, 0.0, -0.3]);
    }
    for at in 0..segments {
        let (a, b, c, d) = (2 * at, 2 * at + 2, 2 * at + 3, 2 * at + 1);
        strip.indices.extend_from_slice(&[a, b, c, a, c, d]);
    }
    strip.parts = vec![MeshPart {
        first_index: 0,
        index_count: strip.indices.len() as u32,
        material_slot: 0,
    }];
    let built = strip.build(&default_params())?;
    assert!(built.report().precision_lowered.is_none());
    let meshlets = headers(&built);
    assert!(meshlets.len() > 1);
    assert!(
        meshlets
            .iter()
            .any(|meshlet| meshlet.flags & MESHLET_FLAG_SPLIT != 0)
    );
    assert_eq!(
        built.report().split_meshlets as usize,
        meshlets
            .iter()
            .filter(|m| m.flags & MESHLET_FLAG_SPLIT != 0)
            .count()
    );
    for meshlet in &meshlets {
        for local in 0..meshlet.vertex_count {
            let coordinates = grid_coordinates(&built, meshlet, local);
            for axis in 0..3 {
                assert!(
                    (0..=i64::from(u16::MAX)).contains(&(coordinates[axis] - meshlet.origin[axis]))
                );
            }
        }
    }

    // One triangle of 10 m: the grid of the whole mesh is made coarser, and said.
    let mut large = OwnedMesh {
        positions: vec![[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [0.0, 0.0, -0.01]],
        indices: vec![0, 1, 2],
        ..OwnedMesh::default()
    };
    large.parts = vec![MeshPart {
        first_index: 0,
        index_count: 3,
        material_slot: 0,
    }];
    let built = large.build(&default_params())?;
    let lowered = built
        .report()
        .precision_lowered
        .ok_or("the grid is coarser")?;
    assert_eq!(lowered.cause, CoarseningCause::TriangleTooLarge);
    assert_eq!(lowered.code(), codes::PRECISION_LOWERED);
    assert!(lowered.obtained_step_m > lowered.asked_step_m);
    assert!(lowered.obtained_step_m * f64::from(u16::MAX) >= 10.0);
    assert!(lowered.obtained_step_m * f64::from(u16::MAX) < 20.0 + lowered.obtained_step_m * 2.0);
    assert_eq!(lowered.obtained_step_m, step(&built));
    for meshlet in nearest_sources(&built, &large.positions) {
        for (_, error) in meshlet {
            assert!(error <= lowered.obtained_step_m / 2.0);
        }
    }

    // A mesh 10⁶ m from its origin at a micrometre: the origins would not hold on 32 bits.
    let mut far = large.clone();
    far.positions = vec![
        [1.0e6, 0.0, 0.0],
        [1.0e6 + 0.01, 0.0, 0.0],
        [1.0e6, 0.0, -0.01],
    ];
    let built = far.build(&params(64, 124, 1.0e-6))?;
    let lowered = built
        .report()
        .precision_lowered
        .ok_or("the grid is coarser")?;
    assert_eq!(lowered.cause, CoarseningCause::MeshTooFar);
    assert!(1.0e6 / lowered.obtained_step_m <= f64::from(i32::MAX));
    Ok(())
}

#[test]
fn bounds_and_cones_are_conservative() -> Outcome {
    let mut meshes: Vec<BuiltMesh> = shapes()
        .iter()
        .map(|shape| build_shape(shape, &default_params()))
        .collect::<Result<_, _>>()?;
    meshes.push(wavy_surface(50, 5.0).build(&default_params())?);
    let mut draws = Draws::new(7);
    let cameras: Vec<[f64; 3]> = (0..300)
        .map(|_| {
            let distance = draws.between(0.2, 12.0);
            let (a, b) = (
                draws.between(0.0, std::f64::consts::TAU),
                draws.between(-1.0, 1.0),
            );
            let r = (1.0 - b * b).sqrt();
            [distance * r * a.cos(), distance * b, distance * r * a.sin()]
        })
        .collect();
    let mut culled = 0;
    for mesh in &meshes {
        for meshlet in headers(mesh) {
            let corners: Vec<[f64; 3]> = (0..meshlet.vertex_count)
                .map(|local| position(mesh, &meshlet, local))
                .collect();
            for corner in &corners {
                assert!(
                    length(sub(*corner, meshlet.center)) <= meshlet.radius,
                    "outside its sphere"
                );
            }
            let axis = octahedral(meshlet.axis_code, 8);
            let sine = f64::from(meshlet.sine_code) / 255.0;
            for camera in &cameras {
                let d = sub(meshlet.center, *camera);
                let back_facing = dot(d, axis) > length(d) * sine + meshlet.radius * (1.0 + sine);
                if !back_facing {
                    continue;
                }
                culled += 1;
                for t in 0..meshlet.triangle_count {
                    let [a, b, c] = triangle(mesh, &meshlet, t).map(|corner| corners[corner]);
                    let normal = cross(sub(b, a), sub(c, a));
                    if length(normal) == 0.0 {
                        continue;
                    }
                    assert!(
                        dot(sub(a, *camera), normal) > 0.0,
                        "a triangle seen from the front was culled"
                    );
                }
            }
        }
    }
    assert!(culled > 1_000, "the cones cull: {culled}");
    Ok(())
}

#[test]
fn built_mesh_bytes_are_upload_ready() -> Outcome {
    let mesh = wavy_surface(40, 5.0);
    let built = mesh.build(&default_params())?;
    let layout = built.attributes().layout();
    let meshlets = headers(&built);
    let header_bytes: &[u8] = bytemuck::cast_slice(built.headers());
    assert_eq!(header_bytes.len(), meshlets.len() * MESHLET_HEADER_BYTES);
    assert_eq!(core::mem::size_of::<MeshletHeader>(), MESHLET_HEADER_BYTES);
    let mut next_vertex = 0;
    let mut next_triangle = 0;
    for meshlet in &meshlets {
        assert_eq!(meshlet.first_vertex, next_vertex);
        assert_eq!(meshlet.first_triangle, next_triangle);
        next_vertex += meshlet.vertex_count;
        next_triangle += meshlet.triangle_count;
    }
    assert_eq!(built.vertices().len(), next_vertex * layout.words as usize);
    assert_eq!(built.triangles().len(), (next_triangle * 3).div_ceil(4));
    let ranged = built.attributes().ranged_uv_sets.count_ones() as usize;
    assert_eq!(built.uv_ranges().len(), meshlets.len() * ranged);
    let _: &[u8] = bytemuck::cast_slice(built.uv_ranges());
    let level = built.levels()[0];
    assert_eq!(built.levels().len(), 1);
    assert_eq!(
        (level.first_meshlet, level.meshlet_count as usize),
        (0, meshlets.len())
    );
    assert_eq!(level.triangle_count as usize, next_triangle);
    for raw in built.headers() {
        assert_eq!(raw.self_error, 0.0);
        assert_eq!(raw.parent_error, f32::INFINITY);
        assert_eq!((raw.group, raw.page, raw.displacement_bound), (0, 0, 0));
    }
    // The box and the sphere of the mesh hold every position.
    let bounds = built.bounding_box();
    let sphere = built.bounding_sphere();
    for meshlet in &meshlets {
        for local in 0..meshlet.vertex_count {
            let p = position(&built, meshlet, local);
            let (low, high) = (bounds.min.to_array(), bounds.max.to_array());
            for axis in 0..3 {
                assert!(f64::from(low[axis]) <= p[axis] && p[axis] <= f64::from(high[axis]));
            }
            let center = sphere.center.to_array().map(f64::from);
            assert!(length(sub(p, center)) <= f64::from(sphere.radius));
        }
    }
    Ok(())
}

#[test]
fn attributes_come_back_within_their_codes() -> Outcome {
    let mesh = wavy_surface(20, 3.0);
    let built = mesh.build(&default_params())?;
    let attributes = built.attributes();
    assert!(attributes.normals && attributes.tangents && attributes.colors);
    assert_eq!(attributes.uv_sets, 2);
    let layout = attributes.layout();
    let ranged_sets: Vec<usize> = (0..2)
        .filter(|set| attributes.ranged_uv_sets & (1 << set) != 0)
        .collect();
    let sources = nearest_sources(&built, &mesh.positions);
    let normals = mesh.normals.as_ref().ok_or("normals")?;
    let tangents = mesh.tangents.as_ref().ok_or("tangents")?;
    let colors = mesh.colors.as_ref().ok_or("colors")?;
    for (rank, (meshlet, sources)) in headers(&built).iter().zip(&sources).enumerate() {
        for (local, (source, _)) in sources.iter().enumerate() {
            let record = record(&built, meshlet, local);
            let angle = |word: u32, given: [f32; 3]| {
                let decoded = octahedral([(word & 0xffff) as u16, (word >> 16) as u16], 16);
                support::angle(decoded, given.map(f64::from))
            };
            let at = layout.normal.ok_or("normal")? as usize;
            assert!(angle(record[at], normals[*source]) < 1.0e-4);
            let t = tangents[*source];
            let at = layout.tangent.ok_or("tangent")? as usize;
            assert!(angle(record[at], [t[0], t[1], t[2]]) < 1.0e-4);
            assert_eq!(record[1] >> 16 & 1 == 1, t[3] < 0.0);
            for set in 0..2 {
                let word = record[layout.first_uv as usize + set];
                let codes = [word & 0xffff, word >> 16];
                let given = mesh.uvs[set][*source];
                let (decoded, bound) =
                    if let Some(rank_of_set) = ranged_sets.iter().position(|&s| s == set) {
                        let range = built.uv_ranges()[rank * ranged_sets.len() + rank_of_set];
                        let decoded = [0, 1].map(|part| {
                            f64::from(range.min[part])
                                + f64::from(codes[part]) * f64::from(range.scale[part])
                        });
                        (
                            decoded,
                            f64::from(range.scale[0].max(range.scale[1])) * 0.51 + 1.0e-6,
                        )
                    } else {
                        (codes.map(|code| half(code as u16)), 40.0 / 2048.0)
                    };
                for part in 0..2 {
                    assert!(
                        (decoded[part] - f64::from(given[part])).abs() <= bound,
                        "set {set}"
                    );
                }
            }
            let at = layout.color.ok_or("color")? as usize;
            let colour = [
                record[at] & 0xffff,
                record[at] >> 16,
                record[at + 1] & 0xffff,
                record[at + 1] >> 16,
            ]
            .map(|bits| half(bits as u16));
            for part in 0..4 {
                assert!((colour[part] - f64::from(colors[*source][part])).abs() <= 1.0 / 1024.0);
            }
        }
    }
    Ok(())
}

#[test]
fn texture_coordinates_take_the_storage_that_loses_least() -> Outcome {
    // Coordinates in thirtieths lose more as floats of 16 bits than on the range of a meshlet.
    let built = wavy_surface(30, 3.0).build(&default_params())?;
    assert_eq!(built.attributes().ranged_uv_sets, 0b11);
    // Coordinates that floats of 16 bits hold exactly stay so, with no range.
    let mut exact = wavy_surface(8, 1.0);
    exact.uvs = vec![
        exact.uvs[0]
            .iter()
            .map(|uv| uv.map(|v| (v * 8.0).round() / 8.0))
            .collect(),
    ];
    let built = exact.build(&default_params())?;
    assert_eq!(built.attributes().ranged_uv_sets, 0);
    assert!(built.uv_ranges().is_empty());
    Ok(())
}

#[test]
fn build_is_deterministic_across_threads() -> Outcome {
    let mesh = wavy_surface(50, 6.0);
    let reference = mesh.build(&default_params())?;
    let built: Vec<Result<BuiltMesh, GeometryError>> = std::thread::scope(|scope| {
        let handles: Vec<_> = (0..4)
            .map(|_| scope.spawn(|| mesh.build(&default_params())))
            .collect();
        handles
            .into_iter()
            .map(|handle| handle.join().unwrap_or(Err(GeometryError::TooLarge)))
            .collect()
    });
    for other in &built {
        let other = other.as_ref().map_err(|error| error.to_string())?;
        assert_eq!(other, &reference);
        let (a, b): (&[u8], &[u8]) = (
            bytemuck::cast_slice(other.headers()),
            bytemuck::cast_slice(reference.headers()),
        );
        assert_eq!(a, b);
    }
    Ok(())
}

#[test]
fn each_basic_shape_builds_outward() -> Outcome {
    for shape in shapes() {
        let built = build_shape(&shape, &default_params())?;
        assert!(!built.headers().is_empty(), "{shape:?}");
        let bounds = built.bounding_box();
        let (low, high) = (bounds.min.to_array(), bounds.max.to_array());
        let expected: [f32; 3] = match shape {
            ShapeDesc::Box { half } => half,
            ShapeDesc::Sphere { radius, .. } => [radius; 3],
            ShapeDesc::Plane { half, .. } => [half[0], 0.0, half[1]],
            ShapeDesc::Cylinder {
                radius,
                half_height,
                ..
            } => [radius, half_height, radius],
            ShapeDesc::Cone { radius, height, .. } => [radius, height / 2.0, radius],
            ShapeDesc::Capsule {
                radius,
                half_height,
                ..
            } => [radius, half_height + radius, radius],
            ShapeDesc::Torus { major, minor, .. } => [major + minor, minor, major + minor],
        };
        for axis in 0..3 {
            assert!(
                (f64::from(high[axis]) - f64::from(expected[axis])).abs() < 1.0e-3,
                "{shape:?}"
            );
            assert!(
                (f64::from(low[axis]) + f64::from(expected[axis])).abs() < 1.0e-3,
                "{shape:?}"
            );
        }
        let mut triangles = 0;
        for [a, b, c] in decoded_triangles(&built) {
            let normal = cross(sub(b, a), sub(c, a));
            assert!(length(normal) > 0.0, "no triangle of no area: {shape:?}");
            let centre = [0, 1, 2].map(|axis| (a[axis] + b[axis] + c[axis]) / 3.0);
            let outward = match shape {
                ShapeDesc::Plane { .. } => [0.0, 1.0, 0.0],
                ShapeDesc::Torus { major, .. } => {
                    let ring = length([centre[0], 0.0, centre[2]]);
                    let on_ring = [
                        centre[0] / ring * f64::from(major),
                        0.0,
                        centre[2] / ring * f64::from(major),
                    ];
                    sub(centre, on_ring)
                }
                _ => centre,
            };
            assert!(dot(normal, outward) > 0.0, "{shape:?} faces inward");
            triangles += 1;
        }
        assert_eq!(triangles, built.levels()[0].triangle_count);
    }
    Ok(())
}

#[test]
fn refusals_give_their_codes() -> Outcome {
    let good = wavy_surface(2, 1.0);
    let code = |mesh: &OwnedMesh, p: &t3dd_geometry::BuildParams| {
        mesh.build(p)
            .map(|_| ())
            .map_err(|error: GeometryError| error.code())
    };
    let p = default_params();
    assert_eq!(code(&good, &p), Ok(()));
    let mut mesh = good.clone();
    mesh.indices.clear();
    assert_eq!(code(&mesh, &p), Err(codes::EMPTY));
    let mut mesh = good.clone();
    mesh.indices.pop();
    assert_eq!(code(&mesh, &p), Err(codes::INDICES_NOT_TRIANGLES));
    let mut mesh = good.clone();
    mesh.indices[4] = 1_000;
    assert_eq!(code(&mesh, &p), Err(codes::INDEX_OUT_OF_RANGE));
    let mut mesh = good.clone();
    mesh.colors.as_mut().ok_or("colors")?.pop();
    assert_eq!(code(&mesh, &p), Err(codes::ATTRIBUTE_LENGTH_MISMATCH));
    let mut mesh = good.clone();
    mesh.uvs = vec![mesh.uvs[0].clone(); 9];
    assert_eq!(code(&mesh, &p), Err(codes::TOO_MANY_UV_SETS));
    let mut mesh = good.clone();
    mesh.parts[1].first_index = 0;
    assert_eq!(code(&mesh, &p), Err(codes::PART_OUT_OF_RANGE));
    let mut mesh = good.clone();
    mesh.parts[1].index_count += 3;
    assert_eq!(code(&mesh, &p), Err(codes::PART_OUT_OF_RANGE));
    let mut mesh = good.clone();
    mesh.positions[0][1] = f32::NAN;
    assert_eq!(code(&mesh, &p), Err(codes::NOT_FINITE));
    let mut mesh = good.clone();
    mesh.normals.as_mut().ok_or("normals")?[0] = [0.0; 3];
    assert_eq!(code(&mesh, &p), Err(codes::DIRECTION_ZERO));
    for (vertices, triangles) in [(2, 10), (257, 10), (64, 0), (64, 129)] {
        assert_eq!(
            code(&good, &params(vertices, triangles, 1.0e-4)),
            Err(codes::LIMITS_OUT_OF_RANGE)
        );
    }
    for bound in [0, 11] {
        let p = t3dd_geometry::BuildParams {
            max_shape_triangles: bound,
            ..default_params()
        };
        assert_eq!(
            code(&good, &p),
            Err(codes::MAX_SHAPE_TRIANGLES_OUT_OF_RANGE)
        );
    }
    for weight in [-0.1, 1.5, f32::NAN] {
        let p = t3dd_geometry::BuildParams {
            cone_weight: weight,
            ..default_params()
        };
        assert_eq!(code(&good, &p), Err(codes::CONE_WEIGHT_OUT_OF_RANGE));
    }
    for precision in [0.0, -1.0, f32::NAN, f32::INFINITY] {
        assert_eq!(
            code(&good, &params(64, 124, precision)),
            Err(codes::PRECISION_OUT_OF_RANGE)
        );
    }
    // A triangle whose corners repeat a vertex is left out, and counted.
    let mut mesh = good.clone();
    mesh.indices[0..3].copy_from_slice(&[0, 0, 1]);
    let built = mesh.build(&p)?;
    assert_eq!(built.report().degenerate_triangles, 1);
    let invalid = [
        ShapeDesc::Sphere {
            radius: 1.0,
            segments: 2,
        },
        ShapeDesc::Sphere {
            radius: -1.0,
            segments: 8,
        },
        ShapeDesc::Box {
            half: [1.0, 0.0, 1.0],
        },
        ShapeDesc::Plane {
            half: [1.0, 1.0],
            cells: 0,
        },
        ShapeDesc::Cylinder {
            radius: f32::NAN,
            half_height: 1.0,
            segments: 8,
        },
        ShapeDesc::Torus {
            major: 1.0,
            minor: 1.0,
            segments: 8,
        },
    ];
    for shape in invalid {
        assert_eq!(
            build_shape(&shape, &p).map(|_| ()).map_err(|e| e.code()),
            Err(codes::SHAPE_INVALID)
        );
    }
    let error = GeometryError::IndexOutOfRange {
        index: 9,
        vertices: 3,
    };
    let mut head = String::new();
    t3dd_base::write_code_head(&mut head, t3dd_geometry::codes::INDEX_OUT_OF_RANGE)?;
    assert!(error.to_string().starts_with(&head));
    Ok(())
}

#[test]
fn smallest_rings_make_closed_shapes() -> Outcome {
    let smallest = [
        ShapeDesc::Sphere {
            radius: 1.0,
            segments: 3,
        },
        ShapeDesc::Cylinder {
            radius: 1.0,
            half_height: 1.0,
            segments: 3,
        },
        ShapeDesc::Cone {
            radius: 1.0,
            height: 1.0,
            segments: 3,
        },
        ShapeDesc::Capsule {
            radius: 1.0,
            half_height: 1.0,
            segments: 3,
        },
        ShapeDesc::Torus {
            major: 1.0,
            minor: 0.5,
            segments: 3,
        },
        ShapeDesc::Plane {
            half: [1.0, 1.0],
            cells: 1,
        },
    ];
    for shape in smallest {
        let built = build_shape(&shape, &default_params())?;
        assert!(built.levels()[0].triangle_count >= 2, "{shape:?}");
    }
    Ok(())
}

/// The header of a meshlet follows its Slang source: the same fields, in the same order, at the
/// offsets their sizes give in scalar alignment. The comparison with the structure generated by
/// the preparation of the shaders (`shared_structs_match_their_slang_source`) waits for the lot
/// `shader-build-L1`.
#[test]
fn meshlet_header_follows_its_slang_source() -> Outcome {
    let source = include_str!("../shaders/meshlet.slang");
    let body = source
        .split_once("struct MeshletHeader")
        .and_then(|(_, rest)| rest.split_once('{'))
        .and_then(|(_, rest)| rest.split_once("};"))
        .map(|(body, _)| body)
        .ok_or("the structure is in its source")?;
    let fields: Vec<(&str, &str)> = body
        .lines()
        .map(|line| t3dd_base::test_support::without_line_comment(line).trim())
        .filter(|line| !line.is_empty())
        .map(|line| {
            line.trim_end_matches(';')
                .split_once(' ')
                .map(|(kind, name)| (kind.trim(), name.trim()))
                .ok_or("a type and a name")
        })
        .collect::<Result<_, _>>()?;
    let rust = [
        (
            "sphere_center",
            core::mem::offset_of!(MeshletHeader, sphere_center),
        ),
        (
            "sphere_radius",
            core::mem::offset_of!(MeshletHeader, sphere_radius),
        ),
        (
            "cone_and_flags",
            core::mem::offset_of!(MeshletHeader, cone_and_flags),
        ),
        (
            "first_vertex",
            core::mem::offset_of!(MeshletHeader, first_vertex),
        ),
        (
            "first_triangle",
            core::mem::offset_of!(MeshletHeader, first_triangle),
        ),
        (
            "counts_and_material",
            core::mem::offset_of!(MeshletHeader, counts_and_material),
        ),
        ("origin", core::mem::offset_of!(MeshletHeader, origin)),
        (
            "self_error",
            core::mem::offset_of!(MeshletHeader, self_error),
        ),
        (
            "parent_error",
            core::mem::offset_of!(MeshletHeader, parent_error),
        ),
        ("group", core::mem::offset_of!(MeshletHeader, group)),
        ("page", core::mem::offset_of!(MeshletHeader, page)),
        (
            "displacement_bound",
            core::mem::offset_of!(MeshletHeader, displacement_bound),
        ),
    ];
    assert_eq!(fields.len(), rust.len());
    let mut offset = 0;
    for ((kind, name), (rust_name, rust_offset)) in fields.iter().zip(rust) {
        assert_eq!(*name, rust_name);
        assert_eq!(offset, rust_offset, "{name}");
        offset += match *kind {
            "float" | "uint" | "int" => 4,
            "float3" | "uint3" | "int3" => 12,
            other => panic!("a type the test does not size: {other}"),
        };
    }
    assert_eq!(offset, MESHLET_HEADER_BYTES);
    // A header read field by field from a known value.
    let packed = MeshletHeader {
        cone_and_flags: 0x01_7f_20_10,
        counts_and_material: 0x0005_7b3f,
        ..MeshletHeader::default()
    };
    let read = header(&packed);
    assert_eq!(
        (read.axis_code, read.sine_code, read.flags),
        ([0x10, 0x20], 0x7f, MESHLET_FLAG_SPLIT)
    );
    assert_eq!(
        (read.vertex_count, read.triangle_count, read.material_slot),
        (64, 124, 5)
    );
    Ok(())
}

#[test]
fn shared_vertices_decode_the_same_texture_coordinates() -> Outcome {
    // Coordinates up to 40: a texture repeated forty times, where a crack of one code shows.
    let mesh = wavy_surface(30, 3.0);
    let built = mesh.build(&default_params())?;
    let attributes = built.attributes();
    assert_eq!(attributes.ranged_uv_sets, 0b11);
    let layout = attributes.layout();
    let sources = nearest_sources(&built, &mesh.positions);
    let mut decoded: BTreeMap<(usize, usize), Vec<[u32; 2]>> = BTreeMap::new();
    for (rank, (meshlet, sources)) in headers(&built).iter().zip(&sources).enumerate() {
        for (local, (source, _)) in sources.iter().enumerate() {
            let record = record(&built, meshlet, local);
            for set in 0..2 {
                let word = record[layout.first_uv as usize + set];
                let codes = [word & 0xffff, word >> 16];
                let range = built.uv_ranges()[rank * 2 + set];
                // As the card reads it, in single precision.
                let value =
                    [0, 1].map(|part| range.min[part] + codes[part] as f32 * range.scale[part]);
                let given = mesh.uvs[set][*source];
                for part in 0..2 {
                    let error = f64::from((value[part] - given[part]).abs());
                    assert!(error <= f64::from(range.scale[part]) * 0.5 + 1.0e-7);
                }
                decoded
                    .entry((*source, set))
                    .or_default()
                    .push(value.map(f32::to_bits));
            }
        }
    }
    let shared = decoded.values().filter(|copies| copies.len() > 1).count();
    assert!(shared > 100, "vertices shared by meshlets: {shared}");
    for copies in decoded.values() {
        assert!(
            copies.windows(2).all(|pair| pair[0] == pair[1]),
            "a crack of texture: {copies:?}"
        );
    }
    Ok(())
}

#[test]
fn shapes_too_finely_cut_are_refused_before_anything_is_allocated() -> Outcome {
    let code = |shape: ShapeDesc, max_shape_triangles: u32| {
        let params = t3dd_geometry::BuildParams {
            max_shape_triangles,
            ..default_params()
        };
        build_shape(&shape, &params)
            .map(|_| ())
            .map_err(|error| error.code())
    };
    let sphere = ShapeDesc::Sphere {
        radius: 1.0,
        segments: u16::MAX,
    };
    assert_eq!(code(sphere, 1 << 24), Err(codes::SHAPE_INVALID));
    assert_eq!(code(sphere, u32::MAX), Err(codes::TOO_LARGE));
    let plane = ShapeDesc::Plane {
        half: [1.0, 1.0],
        cells: u16::MAX,
    };
    assert_eq!(code(plane, u32::MAX), Err(codes::SHAPE_INVALID));
    let torus = ShapeDesc::Torus {
        major: 1.0,
        minor: 0.5,
        segments: u16::MAX,
    };
    assert_eq!(code(torus, 1 << 24), Err(codes::SHAPE_INVALID));
    let cube = ShapeDesc::Box { half: [1.0; 3] };
    assert_eq!(code(cube, 11), Err(codes::MAX_SHAPE_TRIANGLES_OUT_OF_RANGE));
    assert_eq!(code(cube, 12), Ok(()));
    // Exactly the count made: a cylinder of 8 segments, 2 × 8 on its side and 8 per cap.
    let cylinder = ShapeDesc::Cylinder {
        radius: 1.0,
        half_height: 1.0,
        segments: 8,
    };
    assert_eq!(code(cylinder, 31), Err(codes::SHAPE_INVALID));
    assert_eq!(code(cylinder, 32), Ok(()));
    let built = build_shape(&cylinder, &default_params())?;
    assert_eq!(built.levels()[0].triangle_count, 32);
    Ok(())
}

#[test]
fn split_flag_says_the_span_closed_the_meshlet() -> Outcome {
    // The flag says: the meshlet closed, neither full nor the last, while a triangle the span
    // refused would still have fitted its counts.
    //
    // Set. T0 at the corner; B shares an edge with it but would stretch the meshlet past 4 m at
    // 0.1 mm; G1 shares one vertex with T0, G2 one with G1. At six vertices, the first meshlet takes
    // T0 and G1 (five vertices) and stops: G2 needs two vertices, one is left; but B, refused for
    // the span, needed one: the span closed it.
    let mut mesh = OwnedMesh {
        positions: vec![
            [-0.5, 0.0, 0.0],
            [0.1, 0.0, 0.0],
            [0.1, 0.0, 0.1],
            [4.0, 0.0, 0.05],
            [0.3, 0.0, 0.4],
            [0.1, 0.0, 0.5],
            [0.5, 0.0, 0.6],
            [0.3, 0.0, 0.7],
        ],
        indices: vec![0, 1, 2, 1, 3, 2, 0, 4, 5, 4, 6, 7],
        ..OwnedMesh::default()
    };
    mesh.parts = vec![MeshPart {
        first_index: 0,
        index_count: 12,
        material_slot: 0,
    }];
    let built = mesh.build(&params(6, 124, 1.0e-4))?;
    assert!(built.report().precision_lowered.is_none());
    let meshlets = headers(&built);
    assert_eq!(
        (meshlets[0].vertex_count, meshlets[0].triangle_count),
        (5, 2)
    );
    assert_ne!(meshlets[0].flags & MESHLET_FLAG_SPLIT, 0);
    let flagged = meshlets
        .iter()
        .filter(|m| m.flags & MESHLET_FLAG_SPLIT != 0)
        .count();
    assert_eq!(built.report().split_meshlets as usize, flagged);
    // Not set. G1 at the corner, T0 sharing an edge with it, B sharing one vertex with T0 and
    // refused for the span; then H, apart, joins by proximity (three vertices), and J, apart too,
    // no longer fits: the meshlet closes at seven vertices of eight, and B, which needs two, would
    // not have fitted either.
    let mut mesh = OwnedMesh {
        positions: vec![
            [-0.5, 0.0, 0.0],
            [0.1, 0.0, 0.0],
            [0.1, 0.0, 0.1],
            [-0.5, 0.0, 0.15],
            [4.0, 0.0, 0.0],
            [4.0, 0.0, -0.05],
            [0.0, 0.0, 0.3],
            [0.1, 0.0, 0.3],
            [0.0, 0.0, 0.4],
            [0.5, 0.0, 0.8],
            [0.6, 0.0, 0.8],
            [0.5, 0.0, 0.9],
        ],
        indices: vec![0, 1, 2, 0, 2, 3, 1, 4, 5, 6, 7, 8, 9, 10, 11],
        ..OwnedMesh::default()
    };
    mesh.parts = vec![MeshPart {
        first_index: 0,
        index_count: 15,
        material_slot: 0,
    }];
    let built = mesh.build(&params(8, 124, 1.0e-4))?;
    assert!(built.report().precision_lowered.is_none());
    let meshlets = headers(&built);
    assert_eq!(
        (meshlets[0].vertex_count, meshlets[0].triangle_count),
        (7, 3)
    );
    assert_eq!(meshlets[0].flags & MESHLET_FLAG_SPLIT, 0);
    // A strip of triangles half a metre long, 40 m in all: its meshlets close for the span, and
    // say it.
    let mut strip = OwnedMesh::default();
    for at in 0..=80 {
        let x = at as f32 * 0.5;
        strip.positions.push([x, 0.0, 0.0]);
        strip.positions.push([x, 0.0, -0.3]);
    }
    for at in 0..80 {
        let (a, b, c, d) = (2 * at, 2 * at + 2, 2 * at + 3, 2 * at + 1);
        strip.indices.extend_from_slice(&[a, b, c, a, c, d]);
    }
    strip.parts = vec![MeshPart {
        first_index: 0,
        index_count: strip.indices.len() as u32,
        material_slot: 0,
    }];
    let built = strip.build(&default_params())?;
    let meshlets = headers(&built);
    for meshlet in &meshlets[..meshlets.len() - 1] {
        assert_ne!(
            meshlet.flags & MESHLET_FLAG_SPLIT,
            0,
            "a meshlet of the strip closed for the span"
        );
    }
    Ok(())
}

#[test]
fn bounds_hold_past_2_to_the_24_steps() -> Outcome {
    // 30 km from the origin at 0.1 mm: 4.9 × 10⁸ steps, past 2^24. The card reads a coordinate in
    // single precision; the bounds are taken on that reading, and hold every vertex as it reads
    // it.
    let mut mesh = wavy_surface(12, 2.0);
    for position in &mut mesh.positions {
        position[0] += 30_000.0;
    }
    let built = mesh.build(&default_params())?;
    assert!(built.report().precision_lowered.is_none());
    let bounds = built.bounding_box();
    let sphere = built.bounding_sphere();
    let (low, high) = (bounds.min.to_array(), bounds.max.to_array());
    let centre = sphere.center.to_array().map(f64::from);
    for meshlet in headers(&built) {
        for local in 0..meshlet.vertex_count {
            let p = position(&built, &meshlet, local);
            assert!(
                length(sub(p, meshlet.center)) <= meshlet.radius,
                "outside its sphere"
            );
            assert!(length(sub(p, centre)) <= f64::from(sphere.radius));
            for axis in 0..3 {
                assert!(f64::from(low[axis]) <= p[axis] && p[axis] <= f64::from(high[axis]));
            }
        }
    }
    Ok(())
}

#[test]
fn cone_weight_narrows_the_cones() -> Outcome {
    /// The mean code of the sine bound of the cones of a mesh.
    fn mean_sine(built: &BuiltMesh) -> f64 {
        let meshlets = headers(built);
        let sum: f64 = meshlets.iter().map(|m| f64::from(m.sine_code)).sum();
        sum / meshlets.len() as f64
    }
    let torus = ShapeDesc::Torus {
        major: 1.0,
        minor: 0.3,
        segments: 96,
    };
    let wavy = wavy_surface(60, 4.0);
    let at = |cone_weight: f32| t3dd_geometry::BuildParams {
        cone_weight,
        ..default_params()
    };
    for weight in [0.5, 0.75] {
        let (alone, weighed) = (
            mean_sine(&build_shape(&torus, &at(0.0))?),
            mean_sine(&build_shape(&torus, &at(weight))?),
        );
        assert!(
            weighed < alone,
            "torus at {weight}: {weighed} against {alone}"
        );
        let (alone, weighed) = (
            mean_sine(&wavy.build(&at(0.0))?),
            mean_sine(&wavy.build(&at(weight))?),
        );
        assert!(
            weighed < alone,
            "surface at {weight}: {weighed} against {alone}"
        );
    }
    Ok(())
}

#[test]
fn shape_parameters_are_checked_before_the_shape_is_made() -> Outcome {
    // 5 000 segments make 2.5 × 10⁷ triangles, past the bound of 2^24: were the shape counted or
    // made first, the refusal would be the shape's. The weight is refused first, nothing made.
    let params = t3dd_geometry::BuildParams {
        cone_weight: f32::NAN,
        ..default_params()
    };
    let sphere = ShapeDesc::Sphere {
        radius: 1.0,
        segments: 5_000,
    };
    let refused = build_shape(&sphere, &params)
        .map(|_| ())
        .map_err(|e| e.code());
    assert_eq!(refused, Err(codes::CONE_WEIGHT_OUT_OF_RANGE));
    Ok(())
}
