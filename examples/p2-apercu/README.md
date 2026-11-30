# p2-apercu

A preview, provisional: a real window on macOS that shows a test card composed on the processor
and presented through the engine's bridge to Metal (`t3dd_metal_bridge`). It lives on a branch of
its own, is never merged, and gives way to the example of the window of P2 (`p2-fenetre`) once
that one exists.

```sh
cargo run --release -p p2-apercu
cargo run --release -p p2-apercu -- --seconds 5 --snapshot /path/to/image.bmp
```

`--help` lists the arguments. Escape, Cmd+Q or the close button closes the window; Space changes
the pattern (the test card, or a field of colors under a grid of single-pixel lines); a click
leaves a mark.

What it shows over the pattern, at every image: a swarm of 400 small squares, the entities of a
world of the engine's ECS (`t3dd_ecs`), each with a position and a velocity, moved by one step of
the world per image and bouncing on the edges (yellow going right, blue going left); a white square that moves by a fixed step per
image (it slides smoothly when every image is shown in time); the graph of the time of the last
240 images, one bar each, green when on time and red when late, with the line of the period of
the screen (cyan) and of two periods; a cross that follows the mouse, and the marks of the clicks.
The title of the window gives the graphics adapter, the size of the image, the images per second
and the mean time of an image, written twice a second.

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
