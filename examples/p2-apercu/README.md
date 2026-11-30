# p2-apercu

A preview, provisional: a real window on macOS that shows a test card composed on the processor
and presented through the engine's bridge to Metal (`t3dd_metal_bridge`). It lives on a branch of
its own, is never merged, and gives way to the example of the window of P2 (`p2-fenetre`) once
that one exists.

```sh
cargo run --release -p p2-apercu
cargo run --release -p p2-apercu -- --seconds 5 --snapshot /path/to/image.bmp
```

`--help` lists the arguments. The keys:

| Key | What it does |
|---|---|
| Escape, Cmd+Q, the close button | closes the window |
| Space | the next pattern (the test card, or a field of colors under a grid of single-pixel lines) |
| `+` (or `=`), the `+` of the keypad, the up arrow | ten times the entities of the world, up to 4 000 000 |
| `-`, the `-` of the keypad, the down arrow | a tenth of the entities, down to 400 |
| P | stops the world, or starts it again |
| a click | leaves a mark where the mouse is |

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
back to its starting size. Every image presented is checked: the image composed, the images of
the surface and the window have one size; a size asked is reached in time and held for 30
images; the surface does not refuse more than three images in a row; nothing is presented while
the window is hidden, and the loop sleeps meanwhile; the images come back once it shows. Any
failure, or any refusal of the bridge, ends it with an exit code other than 0. A window hidden,
minimized or of size zero composes and presents nothing, and its loop sleeps until an event.

At the end it writes one line: the images presented, the mean and the worst time between two of
them, the period of the screen, the size of the image, the graphics adapter and the generation of
Metal.

What is of the engine: the window library the design chose (`winit`), the ECS whose world moves
the swarm (with the reflection its components carry and the memory facts of the machine its rules
read, from `t3dd_alloc`), and the bridge to Metal,
which opens the device (on Metal 3: under Metal 4 the bridge has a known fault being corrected
elsewhere), attaches the surface to the window, takes the upload of each image, copies it into the
image of the surface and presents it. What is not: the image itself, drawn on the processor, since
the bridge has no shader nor render pipeline yet.

Its values are named constants at the head of its files, or arguments of its command line: as a
preview, it does not go through the registry of settings of the engine.
