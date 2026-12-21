# Maths

The crate `t3dd_math` is the one place the engine takes its maths from: vectors, matrices,
quaternions, world positions, bounding volumes, rays, color curves and a random generator.
Every crate uses it. No public signature of the crate names the library it is built on, so
that library can change without touching any other crate.

## Two forms of each value

| Form | Types | Use |
|------|-------|-----|
| **Stored** | `Vec3`, `Vec4`, `Quat`, `Mat3`, `Mat4`, `Aabb`, `Sphere`, `Plane` | Plain `#[repr(C)]` structures with public fields. Components, documents and file formats hold these. |
| **Operation** | `Vec3A`, `Affine` | Aligned wrappers, their inside private. Use them inside a computation. Going from a stored form to an operation form is an inlined method. |

The sizes of the arrays that the public functions take or give are constants of the crate:
`AXES` (3), `VEC4_AXES` (4), `QUAT_PARTS` (4), `MAT3_TERMS` (9), `MAT4_TERMS` (16),
`AFFINE_TERMS` (12), `AFFINE_COLUMNS` (4), `PLANE_TERMS` (4), `SPHERE_TERMS` (4) and
`FRUSTUM_PLANES` (6). A crate that writes such an array reads the constant, never the number.

## The coordinate convention

One convention holds for every crate, document and command:

- The world and the view are right-handed, with y up. The camera looks along -z.
- Clip space has its depth in [0, 1], **reversed**: 1 at the near plane, 0 at infinity. This
  keeps the precision of a floating-point depth buffer far away, where it runs short.
- The vertical direction of the screen that each graphics interface expects is settled when
  presenting, never in the maths.

`projection::perspective_infinite_reverse(fov_y, aspect, near)` builds the matching
projection, with no far plane. `fov_y` is the full vertical field of view in radians; `aspect`
is width over height; `near` is the distance of the near plane. All three must be positive. A
point at distance `d` in front of the camera gets the depth `near / d`.

## Positions of the world

A position of the world is absolute and in double precision (`WorldPosition`). A transform on
the processor side is in double too (`WorldAffine`). This keeps a scene exact when it is far from
the origin.

The only way out to `f32` is **relative to a camera**:

- `WorldPosition::relative_to(origin)` gives a `Vec3` for one point.
- `camera_relative(&world_affine, camera)` gives an `Affine` for a transform.
- `lanes::relative_to_camera` does the same for a series of points.

Other methods: `WorldPosition::ORIGIN`, `from_array`, `to_array`, `lerp`, `distance_squared`,
`offset_rotated`, `offset_linear`; `WorldAffine::from_parts`, `linear`, `origin`, `then`,
`transform_point`.

## Volumes and rays

| Type | What it does |
|------|--------------|
| `Aabb` | Axis-aligned box: `new`, `from_center_half_extent`, `center`, `half_extent`, `contains_point`, `intersects`, `union`, `transformed`, `is_empty`. |
| `Sphere` | Center and radius. |
| `Plane` | Normal and offset; `signed_distance(point)`. |
| `Frustum` | Six planes; `contains_sphere`, `sphere_margin`. |
| `Ray` | Origin, direction and length; `hits_aabb`. |

## Series

The module `lanes` holds one function per hot loop. Each reads and writes slices of the stored
forms and runs several values at once.

- `transform_points`, `transform_world_points`, `rotate_vectors`, `offset_rotated`,
  `transform_boxes`, `ray_hits_boxes`, `spheres_in_frustum`, `normalize`, `normalize_f64`,
  `relative_to_camera`, `sum_f32`, `sum_f64`.
- No series allocates.
- Each series checks the lengths of its slices first. If they do not match, it writes nothing
  and returns `SeriesLengthError { expected, found }`: "a slice of the series has {found}
  elements where {expected} were expected".
- An element gives the same bits wherever it sits in its slice. The width of the packs (four
  `f32`, two or four `f64`) is fixed when the crate is compiled, the same on every target.
- The sums add in a written order, the same everywhere.

## Color curves

`color` gives the maths of the transfer curves (`TransferCurve` is named in the foundation
types). `TransferMath::encode(linear)` gives the signal; `decode(encoded)` gives the linear
value back.

| Curve | Meaning |
|-------|---------|
| `Linear` | the signal is the linear value |
| `Srgb` | IEC 61966-2-1: a straight segment near black, then a power of 1/2.4; mirrored for negative values |
| `Pq` | perceptual quantiser (SMPTE ST 2084), high dynamic range; linear light in units of 10 000 cd/m². Input is bound to [0, 1]: light above the peak encodes as the peak; NaN is taken as zero |
| `Hlg` | hybrid log-gamma (ITU-R BT.2100); scene light in [0, 1]; negative values are taken as zero |

`color_space::linear_matrix(from, to)` gives the matrix that takes a linear colour from one colour
space to another, the white adapted by the Bradford matrix. It gives `None` for a space a project
named, whose primaries only its configuration knows. Compute it once, off the image, and keep it.

## The random generator

`draw` is the one random generator of the engine. It is Philox 4x32 with ten rounds. It is a
pure function of a key and a counter, uses only integer operations, and gives the same bits
on every architecture, with or without the `deterministic` option. Two draws never depend on
each other, on the order they are made in, or on the number of threads that make them.

| Function | What it gives |
|----------|---------------|
| `block(key, counter)` | four 32-bit words (`BLOCK_WORDS` = 4) |
| `word(key, stream, index)` | a 64-bit draw on a stream at an index |
| `unit_f32(bits)` | a value in [0, 1) from the top 24 bits, exact |
| `unit_f64(bits)` | a value in [0, 1) from the top 53 bits, exact |
| `key_from_seed(seed)` | the key of a world from its 128-bit seed (all 128 bits count) |
| `child_key(parent, index)` | the key of a child drawn by a parent |

You build the counter from what identifies the draw: an entity, a step and a rank; an effect
and a birth index. The stream `CHILD_KEY_STREAM` (`u64::MAX`) is reserved for child keys. A
draw that takes it stops a build with debug assertions.

## The `deterministic` option

Off by default. It is a build option of the crate (`deterministic`), named `math.deterministic`
as a build setting. `t3dd_math::DETERMINISTIC_BUILT` tells whether a build has it. When it is
on, everything that goes through this crate gives the same bits on every architecture:

- The functions of `transcendental` (`sin`, `cos`, `sin_cos`, `tan`, `asin`, `acos`, `atan`,
  `atan2`, `exp`, `ln`, `pow`, and their `_f32` forms) come from a portable implementation,
  never the system's. Without the option they are the standard library's and may differ in the
  last bit from one system to the next. With it, the `f32` functions are within one unit in the
  last place.
- No fused multiply-add is used: a product is rounded, then the sum.
- The quaternion product, the spherical interpolation, the cross product of `Vec3A` and the
  inverse of `Affine` are computed by the crate's own scalar code, in a fixed order.
- The widths of the series are fixed, and their sums add in a fixed order.

It does not fix the order of a reduction that a caller writes, nor what a third-party library or
the graphics card computes.

## Guarantees and limits

- Series never allocate.
- The conversion from the world to `f32` is only relative to a camera.
- The generator is stateless: nothing to save to replay a draw, only the key and the counter.
- The stored forms are `f32`; positions and transforms of the world are `f64`.

## Code

`crates/t3dd_math/src/`: `stored.rs`, `aligned.rs`, `world.rs`, `volume.rs`, `lanes.rs`,
`color.rs`, `color_space.rs`, `projection.rs`, `draw.rs`, `transcendental.rs`, `fixed.rs`.
