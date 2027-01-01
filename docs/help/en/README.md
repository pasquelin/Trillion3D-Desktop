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
| [The panel of measures](tools/debug-panel.md) | the module `debug_panel`: the images per second, the times, the memory and the size of the image, drawn over the windows of a game in development; how to show, hide and read it |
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
| [Placing things: the placement and the hierarchy](world/placement.md) | the local placement, the place in the world the engine works out, the parent, how they are kept up to date |
| [Driving the world from a terminal](world/world-commands.md) | list and search the entities, read their links, the archetypes, the structure log and the fingerprints; destroy, give a parent at a place, link, switch, set the seed, reload the types; the world a game action writes |
| [Queries and changes](world/queries.md) | read and write the world by queries, write without marking what did not change, the rows changed since a version, the structure log |
| [Deferred changes, batches, resources and events](world/deferred-changes.md) | change the structure of the world from a system, load entities in bulk under a budget, move entities between worlds, resources, random draws, events, commands sent by systems |
| [Going back in time](world/rewind.md) | the photo of each step a world that predicts keeps, going back to an earlier step, what is followed and what is not, the floor and what raises it, the graveyard, the order of the siblings, `world.rollback.status`, the settings `ecs.rollback.*` |
| [Loading a scene into a world](world/scene-loading.md) | what an object becomes, how a scene arrives without stopping a frame, what you see meanwhile, errors, memory, objects loaded on demand, unloading, a server without a window, the settings `scene.load.*` and `scene.play.*` |
| [Saving a scene](world/scene-saving.md) | how a save goes without stopping a frame, what it refuses, a file changed by another tool, saving under another path, documents in shards, migrating old blocks (`touched` or `all`), reading a document again, the settings `scene.save.*`, `scene.inline_array.*` and `scene.file.*` |
| [Merging two versions of a scene](world/scene-merging.md) | what a merge by object, component and field keeps, the conflicts it lists in the document, how to merge documents, settle a conflict, and what git does |
| [Editing a scene: edits, undo and gestures](world/scene-editing.md) | what an edit does, all or nothing, undo and redo, a drag kept as one step, blocks kept read only, moving an object inside an instance (the `parent` override), coming back to the file, the settings `scene.edit.*` |

### Commands and automation (terminal, MCP, UTCP)

| Page | What it covers |
|------|----------------|
| [Driving the engine from a terminal](commands-and-automation/commands.md) | the tool `t3dd`: find a running host, call its commands, the same names and answers as MCP and UTCP |
| [The entry point of a host](commands-and-automation/link.md) | the module `link`: switch it on and off, what it costs, where it listens and who may connect |
| [Following the engine from an AI agent](commands-and-automation/mcp.md) | the topics of events as MCP resources: list, read, subscribe, be told when they change |
| [Recording a session and replaying it](commands-and-automation/session-scripts.md) | what the record of a session keeps, jobs and their ends included, export it as a script, replay it, the lines of a provider, the settings `session.*` |
| [The settings host](commands-and-automation/settings-host.md) | serve every setting of the engine to an MCP client from a program without a window |

### Settings

| Page | What it covers |
|------|----------------|
| [Settings](settings/settings.md) | where a value comes from, profiles and platforms, the settings files, the command line, user profiles, and the reference of every setting |

### GPU and display

| Page | What it covers |
|------|----------------|
| [The graphics card and the gate of the image](gpu-and-display/gpu.md) | reach the device of the module to build the graph of an image, the nodes of the card in their order, after a fault of a node, one image at a time per device, the end of a device, what `gpu.status` says of the gate |
| [Reading the graphics card back](gpu-and-display/gpu-readback.md) | wait for a point of the card's work, read the bytes of a buffer or a texture, write a texture into a PNG file |
| [Checking the order of the work of the graphics card](gpu-and-display/gpu-validation.md) | the check of the declared accesses, the strict verifier, what it refuses and what it reports, its codes, `gpu.validate.status` and `gpu.validate.clear`, the validation of the API under Metal |
| [The time of the graphics card](gpu-and-display/gpu-timing.md) | time a pass on the card, read the ranges by image, the calibration of the card's clock, the settings that matter |
| [The tapes of an image and their waits](gpu-and-display/gpu-tapes.md) | the two ways a queue waits for another, the order of folded queues, the cycles refused |
| [Drawing and compute under Metal](gpu-and-display/gpu-drawing.md) | the making of pipelines, render passes, passes of compute, pushed data, the indirect draw of one draw, the check of the declared accesses, what is not wired yet |
| [Surfaces of presentation](gpu-and-display/gpu-surfaces.md) | what a surface does from its making to its drop, list the surfaces, write the last image into a PNG file |
| [Input](gpu-and-display/input.md) | choose the module, read the devices from a terminal, the events of the devices, inject keys, touches and texts |
| [Windows](gpu-and-display/window.md) | choose the module, open and change windows from a terminal, the focus and the keys, closing, the displays, the settings that matter |
| [The header of a window](gpu-and-display/window-header.md) | the module `system_ui`: draw the header of a window yourself, with the buttons of the system on it (macOS, Windows) or buttons the interface draws (Linux), the zones that drag the window, the double click, the full screen, the settings `system_ui.*` |
| [The menus of the system](gpu-and-display/system-menus.md) | the module `system_ui`: the menus of the application, in the bar of macOS or behind an icon of the header under Windows, and the menu of the right click of the system, made of one table, driven by commands, the settings `system_ui.menu.*` and `system_ui.app_menu.*` |
| [The alerts and the notifications of the system](gpu-and-display/system-alerts.md) | the module `system_ui`: ask a person a question in an alert of the system (macOS, Windows), who may answer, the notifications (macOS, Windows, Linux), why one is refused and how to see them in development, the settings `system_ui.os_dialog.*` and `system_ui.notification.*` |
| [The boxes of files of the system](gpu-and-display/system-file-dialogs.md) | the module `system_ui`: ask a person for files to open, a file to save to or a folder, in the box of the system (macOS, Windows, Linux); what an AI may do with it |
| [Lists, bubbles and choosers over a window](gpu-and-display/system-popups.md) | the module `system_ui`: raise a small window over a window (macOS, Windows, X11; under Wayland your interface has to draw it inside the window), what closes it, the pool of its windows, the settings `system_ui.popup.*`, the fact `platform.appearance.scrollbars` |
| [The bubbles of help of the system](gpu-and-display/system-tooltips.md) | the module `system_ui`: a text the system shows over a part of a window (macOS), when it goes, who draws it elsewhere, its commands |
| [Presentation](gpu-and-display/present.md) | the module present, what happens to the surface of a window, its commands, events and settings, the test of a real window |

### Rendering

| Page | What it covers |
|------|----------------|
| [The rendering of the scene](rendering/render.md) | the module `render`: the component that says how an entity is drawn, the views and their commands, the plain light, what the graphics card holds and what it left out, the settings |
| [The render graph](rendering/render-graph.md) | how each pass says what it reads and writes, the order, synchronizations and working images the graph deduces, compiled once and kept |
| [Shaders and pipelines](rendering/shaders.md) | the module `shader`: packages read and checked once, every pipeline prepared at the loading, an unforeseen variant drawn with branches and never waited for |
| [The final pass](rendering/final-pass.md) | the module `screen_pass`: the image of the engine drawn into a window in the colours of its screen, its tone curve, its dither, how to declare it |
| [Building meshes into meshlets](rendering/geometry.md) | the crate `t3dd_geometry`: turn an indexed mesh into meshlets with their bounds, the parameters its caller gives |
| [Shared compute kernels](rendering/gpu-kernels.md) | the crate `t3dd_gpu_kernels`: the prefix sum, the stable radix sort and the compaction of indirect draw arguments on the graphics card, what they guarantee, their plans, buffers and errors |

### Editor

| Page | What it covers |
|------|----------------|
| [The editor](editor/editor.md) | launch the editor, what it shows, every action and its command, its arguments, the self-test |

### Sections still to come

Getting started, scenes and the project, the rest of rendering, physics, audio, networking. Each section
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
