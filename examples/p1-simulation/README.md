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
- `tests/no_frame_worker.rs`: set to run on the calling thread alone (`task.frame_workers` at
  0), the conductor plays its images itself, and the game stops on `engine.stop`.
- `tests/stop_on_signal.rs` (Unix): a process of the engine, without a window, sent `SIGTERM` by
  its process number, stops in order and ends in success; a stop that hangs ends the process with
  the code 143, `engine.stop.first_signal_exit_ms` after its one signal; a signal during a stop that hangs
  ends it with the code 143, `engine.stop.second_signal_exit_ms` after it, its standard error
  gone or not; under `nohup`, `SIGHUP` stays ignored and asks no stop.
- `tests/replay.rs`: the script `scripts/frame-replay.jsonl` replayed in real time and as fast
  as possible gives the same world; a pause posed by hand during a replay changes nothing of it;
  the mode « rest then resume » (`scripts/frame-rest-then-resume.jsonl`: the main track paused at
  step 120, held at rest by its host, then 120 steps played at once and resumed) plays every
  step, the mode the bench of the first step after a rest drives; the script image by image
  (`scripts/frame-lockstep.jsonl`: the main track passed to `lockstep` at step 120, once the
  stage of trial is there) played on one worker then on eight, the duration of each step drawn
  at random, shows the same fingerprint for each image, skips none and drops no time. The test
  plays the 10⁵ images of the design at each run.
- `tests/settings_integration.rs`: the settings of the example from end to end. On each synthetic
  machine, the value declared is the value that runs. Two tracks take a version of the settings
  each at a step of its own, and neither waits. An image keeps the settings it began with. A
  thousand steps without a write do no work of settings. A session exported then replayed applies
  each version at the step recorded, on both tracks. The script `scripts/reglages-demo.jsonl` saves
  a setting of the player, found again at the next launch.
- `tests/commands_end_to_end.rs` and `tests/shipped_outputs.rs`: empty until the lot
  `commandes-L8` writes them (the commands from end to end by the terminal, MCP and UTCP; what
  each output ships of the commands).

The module of the game, `demo`, deposits a stage of trial on the board of the outputs
(`src/output_stage.rs`): its image interpolates the movers on the processor and keeps a
fingerprint of the transforms it showed. Its reserve follows the swarm it shows: when the movers
near it, the service of the module makes a larger one, off the image, which takes on the steps
queued of the old one, so that no image is lost. `demo.output_records_most` (262 144 by default)
bounds the records of the steps queued it reserves. A change takes effect at the same step: the
module reads the new value in the change itself, before the world holds it.
`demo.output_growth` (2 by default) sets how many times the swarm seen a larger box reserves;
`demo.output_ask_at_percent` (75 by default) sets the share of the reserve at which the image
asks for it:

```sh
t3dd call setting.set --args '{"name": "demo.output_records_most", "value": 1048576}'
```
