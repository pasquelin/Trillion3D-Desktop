# Trillion3D Desktop — help (English)

This folder holds the **technical documentation** of the engine: what each part does and
why, how to use it and drive it from a terminal, from an AI agent (MCP) or from a tool
(UTCP), every setting, every error code, what it guarantees about speed, and its limits.
The help space of the application shows these pages.

English is the reference language. Other languages live in their own folders,
`docs/help/<code>/`; see [the help folder](../README.md).

A page is written when the work behind it is finished, from the merged code. Each page ends
with the paths of the code it describes, for the developers of the engine.

## Sections

### Tools and measures

| Page | What it covers |
|------|----------------|
| [Profiling with Tracy](tools/profiling.md) | see a run in the Tracy profiler, record one without a window, instrument your own code |
| [Workspace tools](tools/workspace-tools.md) | time a build of the workspace, check the crate graph, run every check with `tools/check.sh` |

### Engine core

| Page | What it covers |
|------|----------------|
| [Foundation types](engine-core/foundation-types.md) | handles, stable ids, time and rates, errors, the argument and message types the whole engine shares |
| [Maths](engine-core/math.md) | stored and aligned types, world positions, colors, lanes, the counter-based random draw, the deterministic mode |
| [The journal](engine-core/journal.md) | write a record at a level, channels, the rings, reading the records back, the settings |
| [Describing your types](engine-core/reflection.md) | `#[derive(Reflect)]`: names, versions, bounds, units, color spaces, editor attributes, the exported catalog |
| [Modules](engine-core/modules.md) | the contract a module implements, the handles its preparation gives it, what a stop closes, keeping a handle out of the world |

### Memory

| Page | What it covers |
|------|----------------|
| [The engine's allocator](memory/allocator.md) | choose the global allocator per target, the one line that installs it, read back which one runs, its version and statistics |
| [Arenas, frame buffers and pools](memory/arenas-and-pools.md) | memory with a lifetime of its own: arenas, the frame buffer, pools, budgets, pressure, counting allocations |
| [Collections](memory/collections.md) | the containers the engine shares: seeded maps, interned names, queues, the single-producer ring, inline vectors, bit sets |

### Scheduler and frame

| Page | What it covers |
|------|----------------|
| [The scheduler](scheduler/scheduler.md) | look at the workers, the graphs and the speed probe from a terminal, resume a system suspended after a panic, the settings of the scheduler |
| [The frame](frame/frame.md) | how a frame is cut into steps and published |

### World and entities

| Page | What it covers |
|------|----------------|
| [Systems](world/systems.md) | write a system and its parameters, the derivations of components, resources and events, when a system runs, running on every core, trying a system alone |
| [Queries and changes](world/queries.md) | read and write the world by queries, write without marking what did not change, the rows changed since a version, the structure log |
| [Deferred changes, batches, resources and events](world/deferred-changes.md) | change the structure of the world from a system, load entities in bulk under a budget, move entities between worlds, resources, random draws, events, commands sent by systems |

### Commands and automation (terminal, MCP, UTCP)

| Page | What it covers |
|------|----------------|
| [The entry point of a host](commands-and-automation/link.md) | the module `link`: switch it on and off, what it costs, where it listens and who may connect |
| [Following the engine from an AI agent](commands-and-automation/mcp.md) | the topics of events as MCP resources: list, read, subscribe, be told when they change |
| [The settings host](commands-and-automation/settings-host.md) | serve every setting of the engine to an MCP client from a program without a window |

### Settings

| Page | What it covers |
|------|----------------|
| [Settings](settings/settings.md) | where a value comes from, profiles and platforms, the settings files, the command line, user profiles, and the reference of every setting |

### GPU and display

| Page | What it covers |
|------|----------------|
| [Reading the graphics card back](gpu-and-display/gpu-readback.md) | wait for a point of the card's work, read the bytes of a buffer or a texture, write a texture into a PNG file |
| [The tapes of an image and their waits](gpu-and-display/gpu-tapes.md) | the two ways a queue waits for another, the order of folded queues, the cycles refused |
| [Surfaces of presentation](gpu-and-display/gpu-surfaces.md) | what a surface does from its making to its drop, list the surfaces, write the last image into a PNG file |
| [Input](gpu-and-display/input.md) | choose the module, read the devices from a terminal, the events of the devices, inject keys, touches and texts |

### Editor

| Page | What it covers |
|------|----------------|
| [The editor](editor/editor.md) | launch the editor, what it shows, every action and its command, its arguments, the self-test |

### Sections still to come

Getting started, scenes and the project, rendering, physics, audio, networking. Each section
appears here when the work behind it is finished.

## What belongs here

- How-to guides and references for people who make things with the engine.
- The command reference and the settings reference. Both are generated from the engine's
  own registries, so they never drift from the code.
- Release notes.

## What does not belong here

Everything else under `docs/` is development documentation: rules, plan, studies, designs
and reports. It is written in French, it is temporary, and it will be removed once the
work it describes is done.

These pages describe the engine on their own terms. They never refer to other engines.
