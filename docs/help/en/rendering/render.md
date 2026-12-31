# The rendering of the scene

The module `render` draws the entities of a world in 3D on the graphics card. The card keeps the
scene: an object that does not change costs the processor nothing at each image, and an object that
moves costs the sending of one record of 64 bytes. The card itself finds what a view sees and
writes how much there is to draw: the processor records the same few commands whatever the scene.

The module needs the modules `present`, `render_graph`, `screen_pass` and `shader`. Without a view
open, it holds nothing: no scene on the card, no pass, no mesh.

## Drawing an entity

Give the entity the component `render.rendered_mesh`. It needs a world transform, which the
position, the rotation and the scale of the entity give.

| Field | What it says |
|-------|--------------|
| `mesh` | what is drawn: a basic shape (`box`, `sphere`, `plane`, `cylinder`, `cone`, `capsule`, `torus`) with its sizes in metres, a mesh given by a name, or an asset |
| `materials` | the set of materials; none, the tint alone is seen |
| `tint` | a linear colour, from 0 to 1, multiplied with the surface |
| `layers` | the layers the entity is in; a view draws it when they have one in common |
| `flags` | visible, casts a shadow, drawn from both sides, hides what is behind, may be hidden |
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

## Seeing the world: a view

A view is a camera on an output, the image of a window. The final pass shows the `main` view of the
output, or its first `editor` view when it has no main one. Views of one output share one elimination
and one scene.

```rust
if let Some(views) = t3dd_renderer::render_views(world) {
    let view = views.open_view(ViewDesc { camera: CameraSource::Entity(eye), ..desc })?;
}
```

The camera is an entity: it looks along its `-z`, `y` upwards. Move the entity and the image follows;
nothing is compiled again. A view may be smaller than its output, never larger
(`render.view_over_capacity`).

A camera can also be held by hand, without an entity: `hold_camera(view)` gives a `HeldCamera`, and
`place` puts it somewhere. The next image is seen from there, without waiting for a step.

`PaneView` shows a view in a pane of an interface. Call `follow` at each image of the interface with the
output, the size in pixels and the camera of the pane, or with `None` while the pane is hidden. `image`
gives what to lay in the pane: the image, and the part of it to lay. In a window whose interface is
painted by the processor, each image draws the view at the size of the place given to `ViewPlace`: a pane
being resized shows no old strip.

`RenderViews::follow_images` asks a service when a view gets its first image, when the instances of a
scene or their meshes change on the card, and when the render can no longer draw. Then read
`RenderModule::holds_scene`, which says whether the entities are on the card, and
`RenderModule::undrawn`, which says why nothing is drawn.

| Command | What it does |
|---------|--------------|
| `render.view.open` | opens a view of the camera entity `camera`, on `output` or on the first output |
| `render.view.set` | changes its camera, its projection, its size, its layers or its rules |
| `render.view.close` | closes it |
| `render.view.get`, `render.view.list` | what a view is, its sections and their hooks, what it draws in (`resources`), its last image |

The answer gives `image_texture`, which `gpu.texture.export` writes to a file, and `image_index`, where
a shader reads it. The texture may be larger than the view: `drawn_px` is the part that shows it, the
`region` to export. A world other than the main one is refused for now (`render.capability_missing`).

Another module adds its passes to a section of every view with a `SectionHook`. A hook that fails is
left out and said (`render.view_section_failed`): the view is still drawn. The same goes for a hook
whose passes the graph cannot order: a section left unwritten that others read, an export never written,
a cycle, an anchor on a pass outside the render. A hook in the section
`lighting` takes the place of the plain light.

The program `examples/p3-premiere-scene` opens a window with a first scene. Started with
`--set module.window.initial_state=off`, it draws the same scene without a window, for a capture.

An output without a window belongs to the module that opened it. It says so with
`RenderViews::set_offscreen`, once the output is open, then again once its stage is added. Its views are
drawn as any other; no final pass is declared for it.

## Aids drawn over a view

An aid is a drawing over the image of a view that is not in the scene: a line, a box, a sphere of three
circles, an arrow, a handle, or the grid of the floor. Aids come in batches of one kind; a batch is one
draw. A view without aids has no pass for them. A batch that does not change costs an image nothing.

| Kind | Its two points |
|------|----------------|
| `lines` | the two ends |
| `boxes` | two opposite corners of a box along the axes of the world |
| `spheres` | the centre, and a point of the surface |
| `arrows` | the start, and the tip |
| `handles` | the two ends of a shaft or of a tip; its widths are in metres |
| `grid` | a point of the floor, and a point as far as the cells are wide |

A grid takes its ink and the opacity of its lines from the colour of its one aid; its axis x is red,
its axis z blue. Its other measures are the settings `render.helpers.grid_*`, read when it is added.

A coordinate is at most a million million metres from the origin of the world (`1e12`), and a width at
most `65504`. Past them the graphics card has no number to draw with: the command refuses the whole
batch (`render.helpers_invalid`), and says the aid, the field and its bound.

The objects of the scene hide a batch of depth `tested`. A batch of depth `on_top` is seen through them.
The batches are laid in the order they were given.

| Command | What it does |
|---------|--------------|
| `render.helpers.add` | draws a batch over `view`, for `duration_ms` or until it is cleared; gives its number |
| `render.helpers.clear` | takes away the batch `batch`, or every batch a command drew; gives what it took, which `render.helpers.add` draws again |

```
render.helpers.add {"view": "0v1", "kind": "boxes", "items": [{"from": [-1, 0, -1], "to": [1, 2, 1]}], "duration_ms": 2000}
render.helpers.clear {"view": "0v1"}
```

A module gives its own batches with `RenderViews::set_helpers`, which takes the place of those it gave
before. The commands never change them. The inks are mixed in linear light and go through the tone of
the final pass, as the scene does.

A view has room for `render.helpers.capacity` records: one per aid and one per batch, four for a grid.
A batch past them is refused (`render.helpers_full`), and those there stay. The batches of a module go
first: a batch of a command that has no room left is not drawn until it has. A view is drawn without its
aids while their shaders are missing.

## The plain light

A scene without lights of its own is lit by a sun and a sky: the colour of a surface is its tint
under the sun, plus the sky on what faces up and the ground on what faces down. An empty pixel
shows the sky, or the ground, of its direction.

## Reading what the card holds

`render.scene.get` gives, for each graphics card, the scene it holds: instances, instances waiting
for a slot, meshes, meshlets and triangles, the visible meshlets a view has room for, the bytes the last
image that left sent (`sent_bytes`), the version of the scene, the last step in which something
moved, and the memory on the card and on the processor.

`render.cull.read` gives, for each view, what the card kept and left out of the last image it is
done with: instances and meshlets tested, kept, left out by their distance or by the field of view,
triangles drawn. `meshlets_by_cone` counts those that show only their backs, `meshlets_by_size` those
too small to touch the centre of a pixel. `draws` counts the draws that drew something: two at most
for a view, the surfaces of one side and those of two sides, whatever the scene. `overflow` is not
zero when the list of the visible meshlets was too small: some were not drawn. When it is 4294967295, the
views of the world had more than four billion meshlets to test together: that image drew none of
them. Show fewer objects, or bound their `draw_distance`. With `images`, it
gives the last images of each view, the newest first, as many as `render.stats.history_ms` keeps.

```
render.scene.get {"device": 0}
render.cull.read {}
render.cull.read {"view": "0v1", "images": 8}
```

A view that never drew gives the error `render.unknown_view`.

Each view may have its own room for the visible meshlets: give `visible_capacity` in the `rules` of
`render.view.open` or of `render.view.set`, which takes the place of every rule of the view. Without
it, or with `null`, the view follows `render.cull.visible_capacity`. The change is taken at the next
point of service. The view of the editor follows `editor.view.visible_capacity`.

```
render.view.set {"view": "0v1", "rules": {"visible_capacity": 65536}}
render.view.get {"view": "0v1"}
```

The views of one world of an output share one list, bounded by `render.cull.visible_capacity_total`.
When they ask more together, those that ask the least keep all of it, and the others come down to one
same room. The event `render.cull_room_reduced` says the view, what it asks and what it has. It has
all of it again as soon as the views hold together: another view closed, a smaller room, a larger
bound. `render.view.get` gives what a view asks in `rules`, and what it has in `resources`
(`render_visible_meshlets`).

A view that has nothing new to show costs nothing: while its camera, its light, its size, its aids
and the scene stay the same, none of its passes is recorded, and its last image stays. Beside a view
of the same output that moves, the graphics card tests no object for it.

`render.status` says the state of each pipeline, what each output draws or why it does not, and the
passes recorded at every image (`always_recorded`, empty unless a module that adds passes to a view
asks it). Each path says how it was decided (`policy`).

`render.stats.read` gives what the last images did: the changes applied, the bytes sent, the passes
recorded, taken again and left out, the images lost. An entry counts one image, or several when they
followed one another too fast (`images`).

`card` gives the times of the graphics card of the last image an entry counts:

| Field | What it says |
|-------|--------------|
| `image` | the number of the image, as `gpu.timing.get` and `frame.status` give it |
| `card_ns` | the nanoseconds of the whole image on the main queue |
| `passes` | each pass by its name in the graph, with its `card_ns`, else why it has none, `untimed`: the word [`gpu.timing.get`](../gpu-and-display/gpu-timing.md) says |
| `card_why` | why a time is absent; absent when each one is there |

The graphics card ends an image after the processor: the newest entries have no time yet. Ask again
after some images. Some cards date a whole submission, not each pass: `card_ns` is then the time of the
image, the passes have none, and `card_why` says it. The history of the card keeps the last images only
(`gpu.timing.history_images`): an image that has lost a part of its times gives none.

`render.view.get` gives in `card` the times of the last image of the view that was timed: its own
passes, and those the views of its world share. `card_ns` stays the time of the whole image. A pass
another module adds is given with every view.

Nothing is read from the card until a command asks. `gpu.timing.get` gives each range
(see [The time of the graphics card](../gpu-and-display/gpu-timing.md)).

`render.instance.list` gives the instances by pages: give `next_cursor` as `cursor` until it is 0. A
page may be empty before the last one. `mesh`, `layers`, `device` and `view` keep only some.
`render.instance.get` gives the one of an entity: its slot, its mesh, its layers, its flags, and the
views that may show it. When an image reads the scene at that instant, both give the error
`render.scene_busy`: ask again.

```
render.stats.read {"images": 8}
render.view.get {"view": "0v1"}
render.instance.list {"view": "0v1", "limit": 16}
render.instance.get {"entity": "3v1"}
```

`render.scene.trim` gives back the memory of the graphics card the scenes hold past their need, after
many objects left. The objects come back as they are sent again, over some images. The answer says the
bytes given back; with 0, nothing happens.

## Meshes registered by name

An entity draws the mesh of a name when its mesh is `named`. Register the mesh before or after the
entity: until it is there, the entity draws nothing.

| Command | What it does |
|---------|--------------|
| `render.mesh.create` | registers `name`: a basic `shape`, or a `generator` (`recipe`, `seed`, `size`); a name registered again takes its new shape, and the same shape is tried again if its build failed; a shape no build can make, such as a radius of zero, is refused at once; gives the `key` of the mesh |
| `render.mesh.destroy` | forgets `name`; what names it draws nothing any more; gives what it was |
| `render.mesh.list` | the meshes by pages, each with its state and, for one that failed, the cause |
| `render.mesh.get` | one mesh, by `mesh`, by `name` or by `key`; given together, they must name the same one: its levels, how full its meshlets are, its bytes on the card |

The recipe `varied` draws the kind, the proportions and the segments of a shape from the seed; the
recipe `ball` draws only its segments. The same seed gives the same mesh on every machine.
`least_segments` (12) and `more_segments` (84) bound the segments drawn, `least_part` (0.4) the
smallest proportion: they are arguments and not settings, so that the same call makes the same mesh.

```
render.mesh.create {"name": "rock", "generator": {"recipe": "varied", "seed": 7, "size": 0.5}}
render.mesh.get {"name": "rock"}
render.mesh.destroy {"name": "rock"}
```

A module does the same with `RenderModule::register_mesh` and `RenderModule::unregister_mesh`.
To register the same shape again changes nothing there; `RenderModule::ask_mesh` tries a failed one again.

## What depends on the graphics card

Some ways to draw are faster on a card and slower on another. `render.policy.list` gives, for each
card, the way chosen and how: `measured`, `forced`, or `unmeasured` while no time of that card was
compared. `drawn_with` says what this build draws with. `render.policy.set` forces a line to that way,
or gives it back to the measure with `auto`; another way is refused (`render.capability_missing`).

```
render.policy.list {}
render.policy.set {"device": 0, "key": "raster_path", "value": "instances"}
```

## Settings

| Setting | Default | What it does |
|---------|---------|--------------|
| `render.scene.block_slots` | 4096 | the slots of a block; the scene grows by whole blocks |
| `render.scene.headroom_permille` | 250 | the free slots kept over the instances alive, in thousandths |
| `render.scene.upload_share_permille` | 750 | the part of a region of the upload ring an image fills at most with the scene; a larger load leaves over several images |
| `render.scene.upload_unit_slots` | 4096 | the records one unit of the upload copies at most |
| `render.scene.waiting_capacity` | 4096 | the instances that may wait for a slot |
| `render.scene.retry_least_ms` | 100 | the first wait before what the memory of the card refused is asked again, and before an image that is late is looked at again; each one lasts twice the one before |
| `render.scene.retry_most_ms` | 4000 | the longest of these waits |
| `render.scene.come_back_us` | 1000 | how soon the work left to the graphics card is looked at again, in microseconds (100 to 16000) |
| `render.cull.visible_capacity` | empty | the visible meshlets a view has room for, unless its rules say their own `visible_capacity`; empty, those of every instance of the scene |
| `render.cull.visible_capacity_total` | empty | the visible meshlets the views of a world of one output share; empty, as many as the largest buffer of the graphics card holds |
| `render.cull.backface_cone` | on | leaves out the meshlets that show only their backs; a surface of two sides is never left out so |
| `render.cull.small_meshlets` | on | leaves out the meshlets that touch the centre of no pixel |
| `render.stats.history_ms` | 2000 | how long the counts of the images of a view are kept |
| `render.meshlet.max_triangles` | 124 | the most triangles of a meshlet |
| `render.meshlet.max_vertices` | 64 | the most vertices of a meshlet |
| `render.meshlet.cone_weight` | 0.5 | how much a meshlet prefers triangles that face the same way |
| `render.mesh.max_shape_triangles` | 16777216 | the most triangles of a basic shape |
| `render.mesh.position_precision_m` | 0.0001 | the largest step of the grid of the positions of a mesh |
| `render.helpers.line_width_px` | 1.5 | the thickness of the line of an aid that does not say its own, in pixels |
| `render.helpers.capacity` | 4096 | the records of aids a view has room for, 32 bytes each |
| `render.helpers.circle_segments` | 32 | how many segments draw a circle of an aid (8 to 256) |
| `render.helpers.arrow_shaft` | 0.8 | the part of an arrow its shaft takes, its head the rest (0.1 to 0.95) |
| `render.helpers.arrow_head` | 4 | the width of the head of an arrow, in widths of its line (1 to 16) |
| `render.helpers.softness_px` | 1 | how far the edge of the line of an aid fades, in pixels (0.25 to 8) |
| `render.helpers.depth_slack` | 0.0005 | how much closer than a surface an aid laid on it is taken, so that the surface does not eat it (0 to 0.01) |
| `render.helpers.grid_sizes` | 5 | the sizes of cells of a grid a command adds |
| `render.helpers.grid_major` | 10 | how many cells span one of the next size |
| `render.helpers.grid_fade_whole_px` | 16 | how far apart two lines are when they show whole, in pixels |
| `render.helpers.grid_fade_gone_px` | 4 | how far apart two lines are when they are gone, in pixels |
| `render.helpers.grid_haze_start` | 20 | how far the grid begins to fade, in heights of the eye over it |
| `render.helpers.grid_haze_end` | 60 | how far the grid is gone, in heights of the eye over it |
| `render.views.max_per_image` | empty | the most views open at once; empty, as many as their state holds under a hundredth of the memory of the card |
| `render.view.near_m` | 0.05 | the near plane of a view that does not say its own |
| `render.plain_light.sun_direction` | 0.35, 1, 0.55 | towards the sun; its length does not count |
| `render.plain_light.sun_color` | 3, 3, 3 | the linear colour of the sun, its intensity in it |
| `render.plain_light.sky_color` | 0.22, 0.3, 0.5 | the linear colour of the sky |
| `render.plain_light.ground_color` | 0.14, 0.09, 0.06 | the linear colour of the ground |
| `render.plain_light.exposure_ev` | 0 | the exposure, in stops |

The settings of the blocks and of the meshlets take effect when the module is loaded again.
