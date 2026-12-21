# The engine's allocator

Every program built with the engine has one global allocator, the code that hands out and
takes back the memory of the whole process. The project chooses it per target platform; the
engine installs it and reads back what it is.

## Choosing it

The build setting `memory.allocator` takes one of four values:

| Value | What the program runs on |
|-------|--------------------------|
| `auto` (the default) | the system's allocator on iOS, iPadOS and Android, and in WebAssembly; mimalloc everywhere else |
| `mimalloc` | mimalloc, on every target but WebAssembly: version 3, or version 2 when the option `mimalloc-v2` of the crate `t3dd_alloc` is on (one allocator per process) |
| `mimalloc_v2` | mimalloc version 2; it needs the option `mimalloc-v2` of the crate `t3dd_alloc` |
| `system` | the system's allocator |

On phones and tablets, `auto` keeps the system's allocator because it uses the hardware
memory tagging of the devices that have it, which a replacement allocator would bypass.

The choice is a build setting: it takes effect at the next build. `project.module.generate`
writes it into the generated module list of the game, as one line:

```rust
t3dd_alloc::install_engine_allocator!(auto);
```

That line is the only place an allocator is installed. A choice that has no build on the
target (mimalloc in WebAssembly, `mimalloc_v2` without its option) is refused when the list
is generated, and does not compile.

The line also writes the constant `ENGINE_ALLOCATOR`, the choice it installs. The program gives
it to the engine when it starts, as the generated `main.rs` does:

```rust
EngineBuilder::new(HostKind::Game, LAUNCH_PROFILE)
    .modules(/* … */)
    .allocator(engine_modules::ENGINE_ALLOCATOR)
```

`memory.allocator` then shows the allocator installed, read only. A program without the line runs
on the system's allocator, and the setting shows `system`. The compiler warns about a program that
installs an allocator and never gives the constant.

## Reading it back

`t3dd_alloc::allocator_info` reads what the program runs on; it is the reading the command
`memory.info` serves (see [Arenas, frame buffers and pools](arenas-and-pools.md)):

| Field | What it holds |
|-------|---------------|
| `installed` | the allocator that runs: `mimalloc`, `mimalloc_v2` or `system` |
| `version` | mimalloc's version, counted as major × 10000 + minor × 100 + patch (`30302` for 3.3.2) |
| `stats_json` | mimalloc's statistics as JSON, version 3 only |
| `readings_unavailable` | set when mimalloc runs and its version and statistics are not read on this target: code `memory.allocator_readings_unavailable` |
| `purge_delay_ms` | the purge delay set before launch, if any |
| `large_pages` | on Windows, whether mimalloc serves large pages |

The reading allocates: it is for a command, never for a frame.

## Where the version and the statistics are unavailable

With mimalloc version 3 (the default), the part of the `mimalloc` library that reads its
version and its statistics builds only where two libraries under it agree on the sign of a
C `char`. That depends on the processor and on the system of the target, not on the system
alone. The engine takes that part only there:

| Target | Version and statistics, in version 3 |
|--------|---------------------------------------|
| every system on x86, x86-64, MIPS and SPARC64 (Windows, Linux, Android, consoles on x86-64) | read |
| every system but Windows, Apple's and the PlayStation Vita on ARM, PowerPC, RISC-V and s390x (Linux and Android on ARM among them) | read |
| macOS, on Apple silicon and on Intel | read |
| simulators of iPhone, Apple TV and Apple Watch, and Mac Catalyst, on Intel | read |
| iOS, iPadOS, tvOS, visionOS and watchOS on ARM (devices, simulators, Mac Catalyst) | unavailable |
| Windows on ARM, and the PlayStation Vita | unavailable |
| any other processor, one the engine does not list yet | unavailable |

The allocator itself is the same on every target: only these two readings differ. Where
they are unavailable, `version` and `stats_json` are empty and `readings_unavailable` is
set. Its code, `memory.allocator_readings_unavailable`, is what a command, a script or an
AI agent checks; its text says why:

> the engine does not take, on this target, the interface of mimalloc that reads its
> version and its statistics: with version 3 of the library it does not build here

With `memory.allocator = auto`, iOS and iPadOS run on the system's allocator, which has
neither reading: `readings_unavailable` stays empty there.

The targets marked "unavailable" did not build the engine at all in version 3 before this
rule. iOS and iPadOS build it now, without these two readings; tvOS and visionOS build
`t3dd_alloc`, checked once; the others are meant to, see below.

**Version 2** (`memory.allocator = mimalloc_v2`, option `mimalloc-v2`) keeps its own rule:
the version is read on every target but WebAssembly, and it has no statistics as JSON. With
it, the few processors where one of the libraries under mimalloc builds nothing (`arm64ec`,
`loongarch64`, ...) do not build the engine; version 3 is meant to build them.

Windows on ARM, the PlayStation Vita, watchOS, the simulators, Mac Catalyst and the other
processors follow this rule but have not been compiled yet, in either version. Two targets
are not meant to build the engine at all: `nvptx64`, where mimalloc does not link, and
`msp430`, a 16-bit processor without an operating system. When a version of the libraries
builds the two readings on more targets, the engine is updated to read them there too.
