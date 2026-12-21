# The rendering of the scene

The module `render` draws the entities of a world in 3D on the graphics card. The card keeps the
scene: an object that does not change costs the processor nothing at each image, and an object that
moves costs the sending of one record of 64 bytes. The card itself finds what a view sees and
writes how much there is to draw: the processor records the same few commands whatever the scene.

This page describes what is written so far: the scene, the component, the two reads and the
settings. The passes are not yet installed in a window; the reads are empty until they are.

## Drawing an entity

Give the entity the component `render.rendered_mesh`. It needs a world transform, which the
position, the rotation and the scale of the entity give.

| Field | What it says |
|-------|--------------|
| `mesh` | what is drawn: a basic shape (`box`, `sphere`, `plane`, `cylinder`, `cone`, `capsule`, `torus`) with its sizes in metres, a mesh given by a name, or an asset |
| `materials` | the set of materials; none, the tint alone is seen |
| `tint` | a linear colour, from 0 to 1, multiplied with the surface |
| `layers` | the layers the entity is in; a view draws it when they have one in common |
| `flags` | visible, casts a shadow, drawn from both sides (drawn with one for now, and counted in `double_sided_as_one`), hides what is behind, may be hidden |
| `motion` | what you know of its motion: `observe` (the default, the engine watches it), `still` or `moving` |
| `lod` | the level of detail: chosen by the engine, biased, or fixed |
| `draw_distance` | the nearest and the farthest distance it is drawn at |

```rust
let ball = RenderedMesh {
    mesh: MeshSource::Shape(MeshShape::sphere(0.5)),
    tint: [0.9, 0.2, 0.1],
    ..RenderedMesh::default()
};
```

Two entities with the same shape share one mesh on the card. A mesh is built in the background: an
entity whose mesh is not there yet is not drawn, and is counted (`mesh_pending`). A basic shape
stands around its own centre, its height along `y`.

A name is matched by a fingerprint of 64 bits. The placement of an entity is kept to a millimetre
at ten thousand kilometres from the origin of the world.

## The plain light

A scene without lights of its own is lit by a sun and a sky: the colour of a surface is its tint
under the sun, plus the sky on what faces up and the ground on what faces down. An empty pixel
shows the sky, or the ground, of its direction.

## Reading what the card holds

`render.scene.get` gives, for each graphics card, the scene it holds: instances, instances waiting
for a slot, meshes and meshlets, the version of the scene, the last step in which something moved,
and the memory on the card and on the processor.

`render.cull.stats` gives, for each view, what the card kept and left out of the last image it is
done with: instances and meshlets tested, kept, left out by their distance or by the field of view,
triangles drawn. `overflow` is not zero when the list of the visible meshlets was too small: some
were not drawn.

```
render.scene.get {"device": 0}
render.cull.stats {}
```

A view that never drew gives the error `render.unknown_view`.

## Settings

| Setting | Default | What it does |
|---------|---------|--------------|
| `render.scene.block_slots` | 4096 | the slots of a block; the scene grows by whole blocks |
| `render.scene.headroom_permille` | 250 | the free slots kept over the instances alive, in thousandths |
| `render.scene.upload_unit_slots` | 4096 | the records one unit of the upload copies at most |
| `render.scene.waiting_capacity` | 4096 | the instances that may wait for a slot |
| `render.meshlet.max_triangles` | 124 | the most triangles of a meshlet |
| `render.meshlet.max_vertices` | 64 | the most vertices of a meshlet |
| `render.meshlet.cone_weight` | 0.5 | how much a meshlet prefers triangles that face the same way |
| `render.mesh.max_shape_triangles` | 16777216 | the most triangles of a basic shape |
| `render.mesh.position_precision_m` | 0.0001 | the largest step of the grid of the positions of a mesh |
| `render.view.near_m` | 0.05 | the near plane of a view that does not say its own |
| `render.plain_light.sun_direction` | 0.35, 1, 0.55 | towards the sun; its length does not count |
| `render.plain_light.sun_color` | 3, 3, 3 | the linear colour of the sun, its intensity in it |
| `render.plain_light.sky_color` | 0.22, 0.3, 0.5 | the linear colour of the sky |
| `render.plain_light.ground_color` | 0.14, 0.09, 0.06 | the linear colour of the ground |
| `render.plain_light.exposure_ev` | 0 | the exposure, in stops |

The settings of the blocks and of the meshlets take effect when the module is loaded again.
