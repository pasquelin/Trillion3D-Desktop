# p2-apercu

A preview, provisional: a real window on macOS that shows a test card composed on the processor
and presented through the engine's bridge to Metal (`t3dd_metal_bridge`). It lives on a branch of
its own, is never merged, and gives way to the example of the window of P2 (`p2-fenetre`) once
that one exists.

```sh
cargo run --release -p p2-apercu
cargo run --release -p p2-apercu -- --seconds 5 --snapshot /path/to/image.bmp
```

`--help` lists the arguments. Escape, Cmd+Q or the close button closes the window. At the end it
writes one line: the images presented, the mean and the worst time between two of them, the size
of the image, the graphics adapter and the generation of Metal.

What is of the engine: the window library the design chose (`winit`), and the bridge to Metal,
which opens the device (on Metal 3: under Metal 4 the bridge has a known fault being corrected
elsewhere), attaches the surface to the window, takes the upload of each image, copies it into the
image of the surface and presents it. What is not: the image itself, drawn on the processor, since
the bridge has no shader nor render pipeline yet.

Its values are named constants at the head of its files, or arguments of its command line: as a
preview, it does not go through the registry of settings of the engine.
