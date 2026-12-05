# p1-simulation

A game without a window. The facade starts the engine with the modules of its generated list
(`src/engine_modules.rs`), runs its conductor and its main track on the main thread until a stop
is asked, then stops it in order. Built for development, it takes the module `link`, through
which a terminal drives it by commands:

```sh
cargo run -p p1-simulation --features t3dd-development -- --project examples/p1-simulation
t3dd call engine.info
t3dd call engine.stop
```

Built without features, it is the output "production" of the game: no `link`, no door for the
commands. The option `multiplayer-test` builds it with the options of the multiplayer of the
crates of the foundation.

The generated list is written by `t3dd project.module.generate` and checked by
`t3dd project.module.check`: write it again after a change of the dependencies of the manifest.

Its tests start the engine on the project of the example, with a module of the tests served at
each image:

```sh
cargo test -p p1-simulation
```

- `tests/alloc_frame.rs`: once warmed up, an image allocates nothing, on any thread (C-2).
- `tests/alloc_per_task.rs`: once warmed up, no task of an image allocates; the probe of the
  scheduler names a task that would.
- `tests/frame_status.rs`: `frame.status` answers through the registry of the host.
