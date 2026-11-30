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

It opens on the **3D view** (`--pattern space`, the default): the entities of a world of the
engine's ECS (`t3dd_ecs`), each with a position in space (three coordinates, in metres), a velocity
and a colour, moving and bouncing in a box, each drawn as a cube of its colour over a floor of
lines, with the three axes at the origin (x red, y green, z blue). **The view is drawn by the
processor, not by a renderer of the engine, which is not written yet**: faces filled one by one
with a buffer of depth (the nearer hides the farther), each face lit by one fixed light, what is
behind the camera cut at its near plane, what falls out of the view cut at its edges. Its maths are
the engine's (`t3dd_math`): a quaternion turns the camera, a rigid transform gives the view, the
engine's perspective projection (without a far plane, its depth reversed) gives the screen, a
`Plane` cuts. Past 40 000 entities, each is drawn as a dot rather than a cube.

The camera turns around the world: **drag with the mouse** (or A and D to turn, W and S to raise and
lower it); **the wheel** (or two fingers on a trackpad, or Z and X) brings it closer or farther;
**C** (or Home, or the button CAMERA BACK) puts it back where it started. Each key is a command of
the table below; the drag and the wheel move the camera by the same code. On the machine of measure,
the view of 400 entities at 2560x1600 pixels takes about 2 to 3 ms an image, under the period of
the screen (8.3 ms): the preview keeps its 120 images a second.

On the right of the image, a **panel of commands**. Its section of state repeats the figures of
the banner, from the same values (the graphics adapter, the generation of Metal, the size, the
images per second, the mean and the worst time of an image, the entities, what the step of the
world and the drawing of its squares cost, and what the panel itself costs). Its buttons each say
what they do and the key that does the same. A button under the mouse turns lighter, a button held
down turns blue, and its command plays when the mouse button is released over it; released off
it, nothing plays. A click on the panel leaves no mark, and the cross of the mouse is not drawn
over it. The panel follows the size and the density of the image; in a window too small for it,
it hides by itself. The swarm, the graph and the cross keep to the part of the image it leaves.

Every action is a **command with a name**, in one table (`src/command.rs`) that feeds the keys,
the buttons and the band at the bottom of the image. The band says the last command played, what
played it (a key or a button) and its answer: `ok`, or why it was refused.

| Command | Button | Keys |
|---|---|---|
| `preview.world.pause` | pause the world (resume the world, when paused) | P |
| `preview.world.grow` | 10× more entities, up to 4 000 000 | `+` (or `=`), the `+` of the keypad, the up arrow |
| `preview.world.shrink` | 10× fewer entities, down to 400 | `-`, the `-` of the keypad, the down arrow |
| `preview.pattern.next` | next pattern (the 3D view, the test card, a field of colors under a grid of single-pixel lines) | Space |
| `preview.camera.reset` | camera back | C, Home |
| `preview.panel.toggle` | hide the panel (H shows it again) | H |
| `preview.app.quit` | quit | Escape, Cmd+Q |
| `preview.camera.left`, `.right` | (no button) turn the camera around the world | A, D |
| `preview.camera.up`, `.down` | (no button) raise or lower the camera | W, S |
| `preview.camera.closer`, `.farther` | (no button) bring the camera closer or farther | Z, X |

The close button of the window closes it too, and on the test card or the field a click on the
image leaves a mark where the mouse is (in the 3D view, it starts a drag). The table is the preview's own: the engine's registry of commands is not wired here.

The panel and the band are painted in the layer the image is copied from at each image (the layer
of the pattern), again only when something in them changes (their texts twice a second, a button
under the mouse or held): an image costs them almost nothing (about 0.01 to 0.02 ms on the
machine of measure).

A world of other entities is made on a thread of its own, while the images go on; it takes the
place of the one before once ready, and the one before ends on a thread of its own too. The banner
says the entities, the world being made, and what a step of the world and the drawing of its
squares cost. The step is one walk on one thread: the preview does not run the engine's scheduler.
The squares are drawn by the processor, one by one, and cost about three times the world at every
number of entities: that is a limit of the preview, not of the engine. `--entities <n>` opens with
another number.

At the top of the image, a status banner: the name, the graphics adapter, the generation of
Metal, the size of the image, the images per second, the mean and the worst time of an image over
the last half second, and the entities of the world, written again twice a second. Its text, and
the labels of the graph (one and two periods of the screen, and its top, in milliseconds), are
drawn with a small font of 5 by 7 dots (`src/font.rs`) on the processor: **the engine has no
rendering of text yet; this font is for the preview alone.**

What it shows over the pattern, at every image: a swarm of 400 small squares, the entities of a
world of the engine's ECS (`t3dd_ecs`), each with a position and a velocity, moved by one step of
the world per image and bouncing on the edges (yellow going right, blue going left); a white square that moves by a fixed step per
image (it slides smoothly when every image is shown in time); the graph of the time of the last
240 images, one bar each, green when on time and red when late, with the line of the period of
the screen (cyan) and of two periods; a cross that follows the mouse, and the marks of the clicks.
The title of the window gives the graphics adapter, the size of the image, the images per second
and the mean time of an image, written twice a second.

`--self-test` tries by itself what a person would do by hand, without any permission of the
system: through the window library, it resizes its own window (smaller, larger, odd in points, very
small, back to the start, three rounds), minimizes and restores it, hides and shows it, then comes
back to its starting size. Then, through the very functions the events of the mouse and the keys
call, with positions and clicks given, it points at a button (seen lighter, no cross over it),
holds it (seen blue), releases it (the world paused), and clicks every button in turn: the world
started again, ten times the entities and back, a refusal at the fewest, the next pattern and
back, the panel hidden then shown again by H; a button held and released off it does nothing; the
band says each command and its answer. In the 3D view, the world paused, it puts the camera back
and notes the view, turns the camera by a key and by a drag, brings it closer by the wheel, takes
it farther by a key, checks that the view changes each time, then puts the camera back and checks
that the view is the one noted. At last it clicks the button that quits. At every size
the panel stays inside the image, above the band, its buttons apart. Every image presented is checked: the image composed, the images of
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
processor, since the bridge has no shader nor render pipeline yet; the panel, its buttons and the band, the
preview's own (the engine has no interface nor rendering of text yet); and the table of commands,
local to the preview, in place of the engine's registry of commands.

Its values are named constants at the head of its files, or arguments of its command line: as a
preview, it does not go through the registry of settings of the engine.
