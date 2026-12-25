# Building meshes into meshlets

The crate `t3dd_geometry` turns an indexed mesh into a **built mesh**: small batches of
triangles called meshlets, each with its own vertices, a bounding sphere and a back-facing cone,
in arrays the graphics card reads as they are. The renderer builds every mesh it draws this way,
in the background, the first time the mesh is registered; the cooking of assets will build them
the same way, with the same format.

The crate is a library, not a module: it has no command, no setting and no state of its own. Its
caller gives it its parameters, read from the caller's settings. From a terminal, by MCP or by
UTCP, you will reach it through the renderer (see "Not wired yet").

## Building a mesh from Rust

```rust
use t3dd_geometry::{build_mesh, BuildParams, MeshData, MeshPart, MeshletLimits};

let positions = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
let parts = [MeshPart { first_index: 0, index_count: 3, material_slot: 0 }];
let mesh = MeshData {
    positions: &positions,
    normals: None,
    tangents: None,
    uvs: &[],
    colors: None,
    indices: &[0, 1, 2],
    parts: &parts,
};
let params = BuildParams {
    limits: MeshletLimits { max_vertices: 64, max_triangles: 124 },
    position_precision_m: 0.0001,
    cone_weight: 0.5,
    max_shape_triangles: 1 << 24,
};
let built = build_mesh(&mesh, &params)?;
```

- **Positions** are in metres, in the space of the mesh. A triangle's front face is the side from
  which its three corners turn counter-clockwise.
- **Normals and tangents** may have any length above zero. The fourth value of a tangent is the
  sign of the bitangent.
- **Texture coordinates**: up to eight sets. **Colours** are linear.
- **Parts** are ranges of indices drawn with one material slot each; two parts never share an
  index, and no meshlet mixes two parts.

`build_shape` makes one of the seven basic shapes — box, sphere, plane, cylinder, cone, capsule,
torus — from its dimensions and subdivisions, and builds it the same way. Each shape is centred
on its origin, `+y` up, faces turned outward, with normals, tangents and one set of texture
coordinates over [0, 1]².

## The parameters

| Parameter | What it does | The renderer reads it from |
|-----------|--------------|----------------------------|
| `limits.max_vertices` | the most vertices of a meshlet: the crate takes 3 to 256, the setting 32 to 256 | `render.meshlet.max_vertices` |
| `limits.max_triangles` | the most triangles of a meshlet: the crate takes 1 to 128, the setting 32 to 128 | `render.meshlet.max_triangles` |
| `position_precision_m` | the largest step of the grid of the positions, in metres | `render.mesh.position_precision_m` |
| `cone_weight` | from 0 to 1, how much the growth of a meshlet weighs the spread of the normals of its triangles against their distance: above zero the cones are narrower, and more meshlets facing away are skipped; 0 takes the distance alone | `render.meshlet.cone_weight`, which arrives with the renderer |
| `max_shape_triangles` | the most triangles a basic shape may be made of, 12 (a box) at least: a shape cut finer is refused before anything is allocated | `render.mesh.max_shape_triangles`, which arrives with the renderer |

## What a built mesh holds

- **Meshlets.** The builder grows each meshlet from the triangles that share its vertices, first
  those that add the fewest vertices, then the nearest; when the surface ends it takes the
  nearest triangle left, so that meshlets are full whenever the limits allow. The report gives
  their mean fill.
- **Positions on one grid for the whole mesh.** The step is the largest power of two under the
  precision asked; each position comes back within half a step. A vertex that two meshlets share
  has the same value in both: no crack ever opens between meshlets.
- **A meshlet never spans more than 65 535 steps** on an axis. The builder closes a meshlet
  before it would, and marks it as split. If a single triangle is larger than that (a triangle
  over 4 m at 0.1 mm), or the mesh reaches further from its origin than 2³¹ steps, the grid of
  the whole mesh is made coarser, one power of two at a time, until everything fits: no
  coordinate is ever cut. The report then says `geometry.precision_lowered`, with the step asked,
  the step obtained and the cause.
- **Normals and tangents** are stored on 2 × 16 bits (an octahedral code chosen for the
  smallest error, within 0.003°).
- **Texture coordinates** are stored either as two 16-bit floats, or as two 16-bit values over
  the range of their meshlet, that range on a grid common to the whole mesh, so that a vertex
  two meshlets share reads the same coordinate from both: no seam opens in a texture. The
  build takes, set by set, whichever loses less on that mesh. **Colours** are four 16-bit floats.
- **Bounds.** Each meshlet has a sphere that holds all its positions and a cone that holds the
  normals of its triangles: the renderer skips a meshlet whose triangles all face away from the
  camera. The mesh has its own box and sphere.

## What the build refuses

Each refusal has a stable code.

| Code | Why |
|------|-----|
| `geometry.empty` | no vertex, no triangle or no part |
| `geometry.indices_not_triangles` | a count of indices, of the mesh or of a part, that is not a multiple of three |
| `geometry.index_out_of_range` | an index past the last vertex |
| `geometry.attribute_length_mismatch` | an attribute without exactly one value per vertex |
| `geometry.too_many_uv_sets` | more than eight sets of texture coordinates |
| `geometry.part_out_of_range` | a part past the indices, or two parts sharing indices |
| `geometry.not_finite` | a value that is not a finite number |
| `geometry.direction_zero` | a normal or a tangent of length zero |
| `geometry.limits_out_of_range` | meshlet limits outside 3 to 256 vertices and 1 to 128 triangles |
| `geometry.precision_out_of_range` | a precision that is not a finite number above zero |
| `geometry.shape_invalid` | a shape dimension that is not a finite number above zero, too few subdivisions, more triangles than `max_shape_triangles`, or a torus whose tube is as wide as its ring |
| `geometry.cone_weight_out_of_range` | a cone weight outside 0 to 1 |
| `geometry.max_shape_triangles_out_of_range` | a bound of the triangles of a shape under 12, the triangles of a box |
| `geometry.too_large` | more vertices, triangles or meshlets than 32 bits address |

A triangle whose corners repeat a vertex covers nothing: it is left out, and the report counts
it.

## By command

`render.mesh.create` builds a mesh under a name, from a shape or a generator. `render.mesh.get` describes
one: its meshlets, its triangles, how full its meshlets are, its bytes on the card. See
[Meshes registered by name](render.md#meshes-registered-by-name).

## Not wired yet

- **Levels of detail.** A built mesh has one level, the finest. The chain of coarser levels
  comes with the simplifier.
- **The hierarchy of meshlets** for very large meshes is built offline later, in the same format.
