# p2-apercu

A preview, provisional: a real window on macOS that shows the world of the engine in 3D, composed
on the processor and presented through the engine's bridge to Metal (`t3dd_metal_bridge`). It
lives on a branch of its own, is never merged, and gives way to the example of the window of P2
(`p2-fenetre`) once that one exists.

```sh
cargo run --release -p p2-apercu
cargo run --release -p p2-apercu -- --seconds 5 --snapshot /path/to/image.bmp
```

`--help` lists the arguments.

It opens as an **editor** (`src/editor.rs`), its zones placed from the size of the window:

- **at the top, a bar of tools** (`src/toolbar.rs`): PAUSE (PLAY while paused), NEW ENTITY, DELETE,
  UNDO, REDO, CAMERA BACK, LIST and ENTITY (show or hide each column; lit while shown). Every button
  plays its command; one that cannot play now (nothing chosen, nothing to undo) is written dim and,
  clicked, is refused with its reason in the band;
- **on the left, the list of the entities of the world** (`src/browser.rs`): one row each, its
  colour and its number, read from the ECS; the wheel scrolls it, a click chooses its entity, the
  row chosen is lit;
- **in the middle, the 3D view**, the largest part: a floor of lines, the axes at the origin, each
  entity a cube of its colour, the axes x y z in the bottom left corner turning with the camera,
  and **the entity chosen outlined in white, carrying its three axes**. A click in the view chooses
  the entity under the mouse (the nearest of those the ray through the mouse meets: `space::hit`
  and `space::ray_through`, pure functions with their tests), a click on nothing chooses none;
- **on the right, the fiche of the entity chosen**: its number and colour, then its components as
  the ECS names them (`apercu.position`, `apercu.velocity`, `apercu.tint`) and their values, read
  in the ECS by its handle twice a second; under it, the panel of the commands that were there
  before (its state and its buttons, each saying its key);
- **at the bottom, the band** of the last command, then **the status bar** (`src/status.rs`): images
  per second, mean and worst time of an image, entities, step and drawing of the world, the entity
  chosen, the tool, the graphics adapter, Metal, the size. The status bar and the panel write the
  same figures, made once.

The zones have their titles, are parted by rules of one pixel, and share one dark palette. The window
opens at 1440 by 900 points, room for all three columns. In a window too narrow, the columns hide by
themselves (the list first) rather than squeeze the view under 320 points; L shows and hides the
list, H the right column. The layout is a pure function of the size, the density and the columns
asked (`editor::arrange`), tried at several sizes by its tests.

**The view is drawn by the processor, not by a renderer of the engine, which is not written yet**:
faces filled one by one with a buffer of depth (the nearer hides the farther), each face lit by one
fixed light, what is behind the camera cut at its near plane, what falls out of the view cut at its
edges. Its maths are the engine's (`t3dd_math`): a quaternion turns the camera, a rigid transform
gives the view, the engine's perspective projection (without a far plane, its depth reversed) gives
the screen, a `Plane` cuts, a `Ray` and an `Aabb` find the entity under the mouse. Past 40 000
entities, each is drawn as a dot rather than a cube.

The camera turns around the world: **drag with the mouse** (or A and D to turn, W and S to raise and
lower it); **the wheel** over the view (or two fingers on a trackpad, or Z and X) brings it closer or
farther; **C** (or Home, or CAMERA BACK) puts it back where it started. On the machine of measure,
the view of 400 entities in a window of 1440 by 900 points (2880 by 1800 pixels) takes about 2 to
3 ms an image, under the period of the screen (8.3 ms): the preview keeps its 120 images a second.

A button under the mouse turns lighter, a button held down turns blue, and its command plays when
the mouse button is released over it; released off it, nothing plays (`src/press.rs`, for the bar
and the panel alike).

Every action is a **command with a name**, in one table (`src/command.rs`) that feeds the keys,
the buttons and the band. The band says the last command played, what played it (a key, a button of
the panel, a tool of the bar) and its answer: `ok`, or why it was refused.

| Command | Button | Keys |
|---|---|---|
| `preview.world.pause` | PAUSE (bar), PAUSE THE WORLD (panel) | P |
| `preview.world.grow` | 10× MORE ENTITIES, up to 4 000 000 | `+` (or `=`), the `+` of the keypad, the up arrow |
| `preview.world.shrink` | 10× FEWER ENTITIES, down to 400 | `-`, the `-` of the keypad, the down arrow |
| `preview.camera.reset` | CAMERA BACK (bar and panel) | C, Home |
| `preview.panel.toggle` | ENTITY (bar), HIDE THE COLUMN (panel): the right column | H |
| `preview.list.toggle` | LIST (bar): the left column | L |
| `preview.entity.create` | NEW ENTITY: an entity still, over the middle of the floor, chosen | N |
| `preview.entity.remove` | DELETE: the entity chosen | Delete, Backspace |
| `preview.tool.choose` | CHOOSE: a click in the view chooses, a drag turns the camera | V |
| `preview.tool.move` | MOVE: a drag on an axis of the entity chosen moves it along that axis | M |
| `preview.entity.move` | (no button, no key) played by that drag, when the mouse is released | drag |
| `preview.entity.recolour` | COLOUR: the next colour of the palette | K |
| `preview.value.next` | (no button) the value of the fiche the keys change: position x, y, z, colour | Tab |
| `preview.value.raise`, `.lower` | (no button) that value up or down: 0.5 m, or one colour along | `]`, `[` |
| `preview.edit.undo` | UNDO: the last edit (made, removed, moved, coloured) | Cmd+Z |
| `preview.edit.redo` | REDO | Cmd+Shift+Z |
| `preview.app.quit` | QUIT | Escape, Cmd+Q |
| `preview.camera.left`, `.right` | (no button) turn the camera around the world | A, D |
| `preview.camera.up`, `.down` | (no button) raise or lower the camera | W, S |
| `preview.camera.closer`, `.farther` | (no button) bring the camera closer or farther | Z, X |

With the tool MOVE, the entity chosen carries its three axes (x red, y green, z blue): pressed
within 6 points of one, the mouse drags the entity along it, through the point of the axis nearest
the ray under the mouse (`space::axis_under`, `space::along_axis`: pure functions with their
tests); released, the move is one command and one step of undo. Pressed elsewhere, the tool does
what CHOOSE does. While the world plays, an entity that has a velocity keeps moving: pause it (P) to
place one. The fiche says which value the keys change (KEYS CHANGE), and the keys that do it; the values
are not typed in (the preview has no field to type in).

Undo and redo keep at most 64 edits (`history::DEPTH`); an entity removed and made again by an undo
keeps its edits under its new handle; a world made anew by `+` or `-` forgets them, and the entity
chosen. The close button of the window closes it too. The middle of the window
is always the 3D view: the preview has no other picture. The table is the preview's own: the engine's registry of commands is
not wired here.

The bar, the list, the fiche, the panel, the band and the status bar are painted in the layer the
image is copied from at each image, again only when what they show changes (their texts twice a
second, a button under the mouse or held, a row chosen, an entity made or removed): an image costs
them almost nothing (about 0.01 to 0.02 ms on the machine of measure).

A world of other entities is made on a thread of its own, while the images go on; it takes the
place of the one before once ready, and the one before ends on a thread of its own too. The step is
one walk on one thread: the preview does not run the engine's scheduler. `--entities <n>` opens with
another number.

The text is drawn on the processor from a TrueType font of the system (`--font`, by default
`/System/Library/Fonts/SFNS.ttf`), smoothed, each glyph rasterized once per density of the screen
by `ab_glyph` (`src/text.rs`); a font that cannot be read leaves a small font of 5 by 7 dots
(`src/font.rs`). **The engine has no rendering of text yet; this is the preview's own.** The
colours, measures, roundings and edges follow the style of the editor (dark theme), all in
`src/theme.rs`: a mid-grey frame, darker rounded panels parted by gutters, a lighter view, titles
of 13 points, rows of 28 points, the chosen row in the soft accent.

`--self-test` tries by itself what a person would do by hand, without any permission of the
system: through the window library, it resizes its own window (smaller, larger, odd in points, very
small, back to the start, three rounds), minimizes and restores it, hides and shows it, then comes
back to its starting size. Then, through the very functions the events of the mouse and the keys
call, with positions and clicks given, it points at a button (seen lighter), holds it (seen
blue), releases it (the world paused), and clicks buttons in turn: the world started again, ten
times the entities and back, a refusal at the fewest, the right column hidden then shown again by H, the list hidden by its tool then shown by L, an
entity made, the edit undone, redone, the entity removed; a button held and released off it does
nothing; the band says each command and its answer. In the 3D view, the world paused, it clicks a row
of the list and then, in the view, the entity nearest the eye, and checks each time that the entity
clicked is chosen and that the fiche shows it; it puts the camera back
and notes the view, turns the camera by a key and by a drag, brings it closer by the wheel, takes
it farther by a key, checks that the view changes each time, then puts the camera back and checks
that the view is the one noted. At last it clicks the button that quits. At every size the zones
stay inside the image without overlapping, the view keeps its least width beside a column, and the
panel's buttons stay apart. While it runs, the mouse and the keys of a person at the machine are
ignored (the test plays them itself), and a turn of the loop woken by the mouse of the machine
(macOS tells a hidden window of it) is not counted as a spin. Every image presented is checked: the image composed, the images of
the surface and the window have one size; a size asked is reached in time and held for 30
images; the surface does not refuse more than three images in a row; nothing is presented while
the window is hidden, and the loop sleeps meanwhile; the images come back once it shows. Any
failure, or any refusal of the bridge, ends it with an exit code other than 0. A window hidden,
minimized or of size zero composes and presents nothing, and its loop sleeps until an event.

At the end it writes one line: the images presented, the mean and the worst time between two of
them, the period of the screen, the size of the image, the graphics adapter and the generation of
Metal.

What is of the engine: the window library the design chose (`winit`), the maths of the 3D view
(`t3dd_math`), the ECS whose world moves the swarm (with the reflection its components carry and the memory facts of the machine its rules
read, from `t3dd_alloc`), and the bridge to Metal,
which opens the device (on Metal 3: under Metal 4 the bridge has a known fault being corrected
elsewhere), attaches the surface to the window, takes the upload of each image, copies it into the
image of the surface and presents it. What is not: the image itself, the 3D view included, drawn on the
processor, since the bridge has no shader nor render pipeline yet; the bar of tools, the list, the fiche, the panel, the band and the status bar, the
preview's own (the engine has no interface nor rendering of text yet); and the table of commands,
local to the preview, in place of the engine's registry of commands.

Its values are named constants at the head of its files, or arguments of its command line: as a
preview, it does not go through the registry of settings of the engine.
