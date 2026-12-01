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

## Reading it back

`t3dd_alloc::allocator_info` reads what the program runs on; it is the reading the command
`memory.info` is to give, a command the engine does not serve yet:

| Field | What it holds |
|-------|---------------|
| `installed` | the allocator that runs: `mimalloc`, `mimalloc_v2` or `system` |
| `version` | mimalloc's version, counted as major × 10000 + minor × 100 + patch (`30302` for 3.3.2) |
| `stats_json` | mimalloc's statistics as JSON, version 3 only |
| `readings_unavailable` | why the version and the statistics are missing while mimalloc runs |
| `purge_delay_ms` | the purge delay set before launch, if any |
| `large_pages` | on Windows, whether mimalloc serves large pages |

The reading allocates: it is for a command, never for a frame.

## Where the version and the statistics are unavailable

On iOS and iPadOS, tvOS and visionOS, the part of the `mimalloc` library that reads its
version and its statistics does not build. A program for those systems still runs on
mimalloc when the project chooses it, exactly the same allocator as elsewhere; only these
two readings are missing. `version` and `stats_json` are then empty, and
`readings_unavailable` says why:

> the version and the statistics of mimalloc are unavailable on this system: the interface
> of the library that reads them does not build for it

With `memory.allocator = auto`, iOS and iPadOS run on the system's allocator, which has
neither reading: `readings_unavailable` stays empty there. tvOS and visionOS run on mimalloc
and say the two readings are unavailable.

Windows, macOS, Linux and Android are not affected: the version and the statistics are read
there as before. When a version of the library builds the two readings on the other systems,
the engine is updated to read them there too.
