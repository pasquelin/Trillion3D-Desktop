# Trillion3D Desktop — user manual

This folder holds the **user documentation** of the engine: how to install it, create a
project, write a game in Rust, drive the engine from a terminal or from an AI agent, tune
its settings, build a native application and export a game to the web.

It is written in English. Translations will be produced later, in a dedicated pass.

Each work package adds the pages for what it ships.

## Pages

| Page | What it covers |
|------|----------------|
| [Profiling with Tracy](profiling.md) | see a run in the Tracy profiler, record one without a window, instrument your own code |
| [Workspace tools](workspace-tools.md) | time a build of the workspace, check the crate graph, run every check with `tools/check.sh` |
| [Describing your types](reflection.md) | `#[derive(Reflect)]`: names, versions, bounds, units, color spaces, editor attributes, the exported catalog |
| [Settings](settings.md) | where a value comes from, profiles and platforms, the settings files, the command line, user profiles, and the reference of every setting |
| [Systems](systems.md) | write a system and its parameters, the derivations of components, resources and events, when a system runs, running on every core, trying a system alone |
| [The scheduler](scheduler.md) | look at the workers, the graphs and the speed probe from a terminal, resume a system suspended after a panic, the settings of the scheduler |
| [Driving the world from a terminal](world-commands.md) | list and search the entities, read their links, the archetypes, the structure log and the fingerprints; destroy, give a parent at a place, link, switch, set the seed, reload the types; the world a game action writes |
| [Queries and changes](queries.md) | read and write the world by queries, write without marking what did not change, the rows changed since a version, the structure log |
| [Deferred changes, batches, resources and events](deferred-changes.md) | change the structure of the world from a system, load entities in bulk under a budget, move entities between worlds, resources, random draws, events, commands sent by systems |
| [Loading a scene into a world](scene-loading.md) | what an object becomes, how a scene arrives without stopping a frame, what you see meanwhile, errors, memory, objects loaded on demand, unloading, a server without a window, the settings `scene.load.*` and `scene.play.*` |
| [Modules](modules.md) | the contract a module implements, the handles its preparation gives it, what a stop closes, keeping a handle out of the world |
| [Input](input.md) | choose the module, read the devices from a terminal, the events of the devices and of the rings, inject keys, touches and texts, the focus of the process, the settings that matter |
| [Windows](window.md) | choose the module, open and change windows from a terminal, the focus and the keys, closing, the displays, the settings that matter |
| [Presentation](present.md) | the module present, what happens to the surface of a window, its commands, events and settings, the test of a real window |
| [The entry point of a host](link.md) | the module `link`: switch it on and off, what it costs, where it listens and who may connect, why it may refuse to start |
| [Following the engine from an AI agent](mcp.md) | the topics of events as MCP resources: list, read, subscribe at both revisions, be told when they change, the settings `mcp.*` of the subscriptions |
| [Recording a session and replaying it](session-scripts.md) | what the record of a session keeps, jobs and their ends included, export it as a script, replay it, the lines of a provider, the settings `session.*` |
| [The settings host](settings-host.md) | serve every setting of the engine to an MCP client from a program without a window: launch it, read and write a setting, what takes effect when |
| [Reading the graphics card back](gpu-readback.md) | wait for a point of the card's work, read the bytes of a buffer or a texture, write a texture into a PNG file, the refusals and the settings that bound them |
| [The tapes of an image and their waits](gpu-tapes.md) | the two ways a queue waits for another, the order of folded queues, the cycles refused and their counts |
| [The graphics card and the gate of the image](gpu.md) | reach the device of the module to build the graph of an image, the nodes of the card in their order, after a fault of a node, one image at a time per device, the end of a device, what `gpu.status` says of the gate, the settings of the closing |
| [Surfaces of presentation](gpu-surfaces.md) | what a surface does from its making to its drop, list the surfaces, write the last image a surface presented into a PNG file, the settings of the surfaces |
| [The editor](editor.md) | launch the editor, what it shows, every action and its command, its arguments, the self-test |
| [The engine's allocator](allocator.md) | choose the global allocator per target, the one line that installs it, read back which one runs, its version and statistics, and where these are unavailable |

## What belongs here

- How-to guides and tutorials for people who make games with the engine.
- The command reference and the settings reference. Both are generated from the engine's
  own registries, so they never drift from the code.
- Release notes.

## What does not belong here

Everything else under `docs/` is development documentation: rules, plan, studies, designs
and reports. It is written in French, it is temporary, and it will be removed once the
work it describes is done.

This manual describes the engine on its own terms. It never refers to other engines.
