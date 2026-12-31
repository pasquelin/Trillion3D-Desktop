# Profiling with Tracy

The engine can record what it does for the [Tracy](https://github.com/wolfpld/tracy)
profiler: timed zones on the CPU, values drawn over time, frame marks and thread names.
Recording is a build-time setting. When it is off, which is the default, it costs
nothing: the calls compile to nothing.

This page shows how to see a run in Tracy, with the example `p0-profilage`.

## What you need

The Tracy profiler, **version 0.14.1** exactly. An instrumented program and the profiler
only connect when they speak the same version of Tracy's network protocol (version 82
here). A profiler of another version is turned away at connection.

A package manager usually installs the latest Tracy, which may not be this one. Build
Tracy from its source at the tag `v0.14.1` to get the three programs used below:

| Program | What it does |
|---------|--------------|
| `tracy-profiler` | the window that shows a run, live or from a saved file |
| `tracy-capture` | records a run to a file, without a window |
| `tracy-csvexport` | prints the zones of a saved file as CSV |

## See the example in the profiler window

Two steps. The order matters: the program is started first, and the profiler is
connected while the program waits for it.

**1. Start the example**, told to wait for a profiler for up to 20 seconds:

```
cargo run -p p0-profilage --profile profiling --features instrumentation -- --wait-for-profiler-ms 20000
```

Its first line says where it listens:

```
p0-profilage: instrumentation on. Open the profiler of Tracy 0.14.1 (protocol 82) and connect it to 127.0.0.1, on the first free port of the 20 from 8086 up.
```

**2. Connect the profiler** within those 20 seconds: open `tracy-profiler`, enter the
client address `127.0.0.1` and connect. The program does not announce itself on the
network, so it does not appear in the profiler's list of discovered clients: the address
is entered by hand.

The run starts as soon as the profiler is connected. It lasts 300 frames, about five
seconds, then prints one line of JSON and ends. What the profiler received stays on
screen after the program has ended.

### What you should see

| In the profiler | Comes from |
|-----------------|------------|
| a thread named `main` with one `frame` zone per frame, and inside it `simulate`, `prepare render` and `wait for next frame` | the main loop |
| threads named `worker 0` and `worker 1`, each with `worker job` zones | the worker threads |
| a plot named `cpu: frame time (ms)` | one value per frame |
| frame marks along the timeline, one per frame | the end of each frame |

## Record a run without a window

Useful for an agent, a script or CI. Same order: the example first, the capture tool
shortly after the example has printed its first line.

Terminal 1:

```
TRACY_PORT=8086 cargo run -p p0-profilage --profile profiling --features instrumentation -- --wait-for-profiler-ms 20000
```

Terminal 2:

```
tracy-capture -o run.tracy -a 127.0.0.1 -p 8086 -f
```

The capture tool stops by itself when the example ends. If it gives up at once, the
example was not listening yet: start it again, the example keeps waiting until its 20
seconds are over.

Then open the file with `tracy-profiler run.tracy`, or list its zones:

```
tracy-csvexport run.tracy
```

A complete capture holds as many `frame` zones as the run had frames.

## Options of the example

```
cargo run -p p0-profilage -- --help
```

lists every option with its default: the number of frames, the duration of a frame, the
number of worker threads, the amount of work per zone, how long to wait for a profiler,
and the pause between two looks for it while the run waits. Without
`--wait-for-profiler-ms` the example does not wait: a profiler connected after the run has
started sees only what comes after its connection.

## Where the program listens

- On the loopback interface only, `127.0.0.1`: the profiler runs on the same machine.
  Tracy's protocol has no authentication, so the engine does not open it to the network.
- On the first free port of the 20 ports starting at 8086. A second instrumented program
  running at the same time listens one port higher. Set the environment variable
  `TRACY_PORT` to give a program a port of its own, and give the same port to the
  profiler (`127.0.0.1:8087` in the window, `-p 8087` for the capture tool).

## Instrument your own code

Add the engine's profiling crate, and forward its build-time setting with a feature of
your own:

```toml
[features]
instrumentation = ["t3dd_profiling/instrumentation"]
```

Then mark what you want to see:

```rust
use t3dd_profiling::{cpu_zone, mark_frame, name_current_thread, plot, start_client};

start_client(); // once, first thing in `main`
name_current_thread("main");
for frame in 0..3_u32 {
    let _frame_zone = cpu_zone!("frame"); // timed until the end of the scope
    plot!(Cpu, "frame index", f64::from(frame));
    mark_frame();
}
t3dd_profiling::let_last_events_leave(); // once, just before the program ends
```

Build with `--profile profiling --features instrumentation` to record. Build without the
feature and the same code records nothing and costs nothing.

### Plots by domain

Every plot belongs to a domain, which the profiler shows before its name: `memory: heap
bytes`. Name the domain first, written bare:

| Domain | For |
|--------|-----|
| `Cpu` | the processor: frame times, tasks, queues |
| `Gpu` | the graphics card: passes, memory of the card |
| `Memory` | the memory of the process: heaps, pools, caches |
| `Network` | the network: messages, bytes, delays |
| `Loading` | loading: files read, assets prepared |

```rust
t3dd_profiling::plot!(Memory, "heap bytes", 1_048_576.0);
t3dd_profiling::plot!("frame time (ms)", 16.6); // no domain: the processor's
```

A plot written without a domain belongs to `Cpu`. `t3dd_profiling::ProfileDomain::ALL`
lists the domains, and `ProfileDomain::label` gives the label the profiler shows.

### Record only while a profiler is connected

The feature `instrumentation-on-demand` turns `instrumentation` on, and has the client
record only while a profiler is connected:

```toml
[features]
instrumentation-on-demand = ["t3dd_profiling/instrumentation-on-demand"]
```

- **Take it for a long session**, an editor or a game started by hand: with no profiler
  connected, nothing is kept, and the memory of the process no longer grows.
- **Keep the full recording**, `instrumentation`, for a capture that starts with the
  program: recording on demand loses everything before the connection, start-up included.
- **Features add up.** If one crate of a build turns `instrumentation-on-demand` on, the
  whole process records on demand.

`t3dd_profiling::INSTRUMENTATION_MODE` says how a build records: `Off`, `Full` or
`OnDemand`; its `label` gives `off`, `full` or `on_demand`, as a command reports it.

### Take a call stack, cut a text: two build settings

Two settings of the profiler are fixed when the program is built, by a variable of the
build's environment. They are read only with `instrumentation`: without it, the variable
is not read and any value builds. With it, a value outside the bounds stops the build,
with a message that gives the range; changing the variable rebuilds the crate.

| Setting | Variable | Default | Bounds | What it does |
|---------|----------|---------|--------|--------------|
| `profiling.zone_call_stack_depth` | `T3DD_PROFILING_ZONE_CALL_STACK_DEPTH` | `0`: no call stack | `0` to `62` frames | the frames of the call stack taken when a zone opens |
| `profiling.zone_text_max_bytes` | `T3DD_PROFILING_ZONE_TEXT_MAX_BYTES` | `1024` bytes | `1` to `65534` bytes | the longest text `CpuZone::attach_text` attaches to a zone; a longer one is cut at the last character boundary before it |

To see where each zone was opened from, build with a depth:

```sh
T3DD_PROFILING_ZONE_CALL_STACK_DEPTH=16 cargo build --profile profiling --features instrumentation
```

- **At its default, the call stack costs nothing**: a zone opens exactly as it does
  without the setting, and nothing is read when it opens. Above `0`, taking the stack
  costs far more than the zone itself, at every zone: take it for a capture that looks
  for where a zone comes from, not for timing.
- **`62` is the deepest stack the profiler's client keeps on every system.**
- **A stack shows only where the client can walk one**: Windows on the desktop, Linux,
  Android, Apple's systems and the BSDs. Elsewhere no stack is taken.
- **The frames are named from the symbols the `profiling` profile keeps**, in the fast
  mode of the client: a function inlined into another shows as the one it was inlined
  into, and the names are decoded by the client's own demangler, made for C++.

`t3dd_profiling::ZONE_CALL_STACK_DEPTH_BUILT` and `ZONE_TEXT_MAX_BYTES_BUILT` give the
values a build was made with, or `None` without `instrumentation`.

## Good to know

- **An instrumented build is a profiling build, not one to ship.** It keeps what it
  records in memory until a profiler reads it: left running with no profiler connected,
  its memory keeps growing, unless it records on demand.
- **The start of an instrumented program is slower.** Tracy calibrates its clock before
  `main` runs. On Apple systems it does so in `start_client()`, which every host of the
  engine and the editor call at launch. In a program of your own, call it first thing in
  `main`: without it, the first zone starts the client and pays for it.
- **On macOS, call `let_last_events_leave()` before the program ends.** Tracy cannot
  flush what it still holds when a program exits on Apple systems; without that call,
  the end of the last frame may be missing from the capture. The example does it.
- **The first pass through a zone allocates once**, a few dozen bytes: the name of its
  function. The scheduler builds its own zones when it starts, so no task pays for them while
  the program plays. To do the same for a zone of yours, write its `zone_site!` in a function,
  call that function at the start, and open the zone with `CpuZone::enter`.
- **A profiler started before the program may give up.** Start the program first, as
  shown above.
