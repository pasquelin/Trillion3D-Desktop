# Shaders and pipelines

The module `shader` gives every pass of the rendering the pipelines it draws with. It reads the
packages of shaders the preparation of a project writes, checks them once, prepares at the
loading every pipeline the game may draw, and never makes an image wait for one. It requires the
module `gpu`.

## What it does for you

- **Prepared at the loading, never during play.** Every variant the inventory of a package says
  the game may draw is created while the game loads; the gate of the loading stays closed until
  each creation ended. By default nothing is created after the loading
  (`shader.after_load.policy = never`).
- **Never a wait at a draw.** A combination the package does not hold is an *unforeseen case*:
  it is drawn at once with the variant with branches of its recipe (the same image, a little
  slower), captured, and prepared at the next loading. A pass whose pipeline is not ready yet is
  skipped with its group and counted; it is never waited for.
- **Checked once.** A package is read whole, its bytes checked once, then read in place without a
  copy. Its signature is verified once, by the layer. A shared structure whose layout in the
  package differs from the one compiled in the game refuses the package at its loading
  (`shader.layout_mismatch`), never at a draw.
- **The longest first.** The creations of the gate are handed longest first (the programs of the
  engine at the head), so that the gate ends as early as the machine allows; a creation an owner
  needs now passes to the head.
- **Reading off the image.** The packages are read and checked by a work of the background; the
  table the passes look their variants up in is built by another, and published whole. A lookup
  of the table allocates nothing and takes no lock.
- **One native object per key.** Two variants whose description the device folds to one key
  (the states it sets at each draw left out) share one pipeline, created once.
- **Declared once, in the code.** A recipe the code declares (generated from its manifest) is
  bound to the recipe of the same name a loaded package declares by `ShaderSystem::declare`,
  which checks its entry points, its shared structures, its axes, its fixed state and its
  targets once. A structure of another layout is named by its ranks in the package (its
  interface and its place there); one the package does not read refuses the declaration
  (`shader.package_refused`).
- **A failure is never missed by the gate, and counted once.** A creation of the loading that
  finds its pipeline made already (shared by its key, asked again, or admitted with a shape) is
  waited for while it is pending, and its failure is counted once per pipeline. After the loading, a request or a shape enters nothing, and a package loaded
  then only declares its recipes: it creates nothing (`shader.package.load` creates no pipeline);
  only `shader.prepare.run` queues an inventory then, outside the gate.

## The end of the loading

The module holds the window of loading of the engine (see *Holding the window of loading* in
`engine-core/modules.md`). While a window is open, it says it done only when every package it was
asked to read is read and its inventory asked, when the render graph said the window done before
it, and when its gate waits for no creation. `engine.loading.status` shows its count meanwhile:
the creations of the gate not ended, plus the packages still read. The window closed, the module
`gpu` tells its device the loading ended; the module `shader` follows it at its next service
point, and from then on creates nothing but what `shader.after_load.policy` allows.

The render graph hands the module the pipelines of each compiled shape through the depot
`render.shape_pipelines`: each shape becomes an owner of its pipelines (a pipeline still pending
during the loading enters the gate), and a shape let go releases them. A shape that names a
pipeline the module did not make (`shader.unknown_pipeline`), or a device the module does not
serve (`shader.no_device`), admits nothing and holds nothing of the window. `shader.status`
counts these refusals (`shapes_refused`) and gives the code of the last one
(`last_shape_refusal`, absent before the first).

## The words

- **Recipe**: a family of pipelines, declared by a package: its axes, its fixed state, the shape
  of its targets, its variants, and which variant has branches.
- **Axis**: a choice of a recipe (`program`, a separate program; `constant`, prepared as a
  program for now; `branch`, decided by the shader at run time). The values of the axes of a
  variant are bits of one word of 64 bits.
- **Inventory**: the variants the game may draw, each reachable by the shipped game or in
  development only, with what was measured of it.
- **Owner**: what holds a pipeline (a compiled shape of the render graph, a pass). A package
  whose pipelines have an owner cannot be unloaded.

## Commands

| Command | What it does |
|---------|--------------|
| `shader.status` | packages, recipes, pipelines by quality (`specialized`, `branching`, `neutral`) and by need (`for_load`, `ahead`, `reconfigure`, `on_demand`), the gate, whether creations wait for a place in the table of the pipelines of the layer (`awaits_room`) and the entries of the gate failed because nothing could free one (`failed_for_room`), the shapes of the render graph refused at their admission (`shapes_refused`) and the code of the last refusal (`last_shape_refusal`), the policies, the paths blocked |
| `shader.pipeline.list` | each pipeline as only this module knows it (recipe, values, quality, need, owners), in the order they were made, a page at a time (`cursor`, `limit`; `next_cursor` 0 at the end); the cursor is the number of a creation, so a package unloaded between two pages makes no entry skipped or repeated; its native state is at `gpu.pipeline.list` |
| `shader.pipeline.get` | one pipeline: the description the module filled (sort, stages and entry points, constants, pushed bytes, fixed state, the stencil and the blending of each target written included, each part said by a word of its own), and its state, targets (formats by name, at their ranks), reflection (the fields of the indices it reads, the layouts it reads by index) and fallbacks, read from the layer at the answer |
| `shader.recipe.list`, `shader.recipe.get` | the recipes, their axes; one recipe with its pipelines and each variant's statistics (its entry of the inventory and what was measured there, its pipeline, its state, how long its creation took here) |
| `shader.inventory.get` | the inventory per API (shipped, development, measured, their sum and the longest), and the capture of the session |
| `shader.inventory.export` | writes the unforeseen cases captured to a file, in the background; refused when the file exists unless `"replace": true` (`shader.file_exists`) |
| `shader.inventory.clear` | forgets the capture of the session; cannot be undone |
| `shader.prepare.run` | queues the whole inventory not yet made (`{"scope":"build"}`); after the loading, only a host that creates then (a host of development, or the policy `background` or `wait_offline`) prepares, outside the gate (it never closes again; the pause holds those creations, counted under the need `ahead`; a package whose bytes were given back is read again first); any other host refuses it (`shader.prepare_after_load`) |
| `shader.prepare.status` | what the preparation has left, what is ready, what failed, per need the pipelines asked, ready, failed, and the creations queued after the loading let go uncreated (`dropped`) |
| `shader.prepare.pause`, `shader.prepare.resume` | suspends or resumes the creations outside the gate of loading (asked after the loading, ahead, for a reconfiguration); those of the gate always go on |
| `shader.fallback.list` | the unforeseen cases captured, each with what it is drawn with now (`specialized`, `branching`, `neutral`, `skipped`, `gone`) and its uses in fallback |
| `shader.package.list` | the packages loaded, their API, the signature of their table and the bytes they hold |
| `shader.package.load` | reads a package, or every package of a folder (its regular files only), in the background |
| `shader.package.unload` | unloads a package, refused while one of its pipelines has an owner or while another package draws with a neutral matter it holds and no other loaded package holds one for the same slot; the refusal names those owners and recipes. Its pipelines go back to the layer once a table of the variants that no longer names them is published (one still being made, at its end; one another pipeline falls back on, once that one is given back) |
| `shader.stats.read` | the counters of the module: per need, pipelines asked of the layer, ready, failed (a variant that shares a pipeline by its key counts as deduplicated, not asked); created after the loading (read from the layer); unforeseen cases and uses in fallback; passes skipped; deposits lost; durations of creation (median, 99th centile, longest); progress of the gate |
| `shader.trim` | forgets the specialized pipelines no content asks: without an owner, and named by no entry of the inventory of a loaded package (the fallbacks of a loaded recipe stay); says how many (`forgotten`). Each is given back to the layer later, once a table of the variants that no longer names it is published, and the layer gives its native object back after the last submission that may bind it |

Events: `shader.package_loaded`, `shader.package_refused` (the number of its code, which never
changes: a new code takes the next free number), `shader.package_unloaded`,
`shader.layout_mismatch` (the ranks of the interface and the structure in the package), `shader.unforeseen`
(new cases, captured or not), `shader.pipeline_ready`, `shader.prepare.progress` (creations of
the gate entered, ended, pending, failed, when it moved), `shader.prepare.done` (once per opening
of the gate), `shader.fallback_used` (lookups answered by a fallback and passes skipped since it
was last said), `shader.gate_late` (the gate closed past `shader.prepare.warn_after_ms`, once per
closing; the loading goes on; its fourth word is 1 when the creations wait for a place in the
full table of the pipelines of the layer). Each is said at a point of service of the module.

## Settings

| Setting | Default | What it does |
|---------|---------|--------------|
| `shader.after_load.creations` | `none` | what may be created after the loading |
| `shader.after_load.policy` | `never` | what a creation asked after the loading does; `wait_offline` is refused under a clock of real time |
| `shader.unforeseen.fallback` | `branching` | what an unforeseen case is drawn with: `branching`, `neutral`, `skip` |
| `shader.unforeseen.queue_slots` | 256 | the places of the queue of the unforeseen cases of one image |
| `shader.unforeseen.distinct_slots` | 4,096 | the distinct cases captured |
| `shader.prepare.order` | `longest_first` | the order of the creations of the gate: `longest_first`, `first_use`, `declared` |
| `shader.prepare.in_flight` | empty: `shader.prepare.in_flight_per_core` times the allowed cores | the creations handed to the layer at once; an entry waits until its fallbacks still to create fit with it |
| `shader.prepare.in_flight_per_core` | 2 (not measured yet) | the creations in flight per allowed core when `shader.prepare.in_flight` is empty: one running and one waiting (1 to 16) |
| `shader.prepare.warn_after_ms` | 10,000 | how long the gate may stay closed before it is said (`shader.gate_late`) |
| `shader.prepare.retry_ms` | 100 | how long before a step refused with nothing else to ask the service is tried again: a building of the table the scheduler did not take (not when it stops), pipelines the layer had no place to take back; a fallback still held and a full table of pipelines wait for the layer to give a pipeline back instead; never a period |
| `shader.inventory.capture` | empty: on in development, off in a shipped game | whether the unforeseen cases are captured |
| `shader.package.dir` | empty: the output of the preparation of the project, once a module is given the folder of its project; until then empty reads nothing at the opening | the folder the packages are read from at the opening |
| `shader.package.keep_bytes` | empty: given back only when nothing can create after the gate (a shipped game, the policy in force `never`, no reloading) | whether the bytes of the artifacts stay after the gate; a creation that finds them given back reads its package again in the background, once at a time |
| `shader.package.max_bytes` | 1 GiB | the most bytes a file of a package may hold; a longer file is refused unread |
| `shader.package.parallel_hash_bytes` | 4 MiB (not measured yet) | a package longer than it is hashed in parts of that size, or larger so that there are no more parts than allowed cores, one background work each, then joined: the same hash as one pass; at least 128 KiB, below which hashing in parts is slower than one pass |
| `shader.pieces.mode` | `auto` | whole pipelines or linked pieces (read by a later lot) |
| `shader.reload.enabled`, `shader.reload.vulkan_shader_objects` | empty: on in the editor, off elsewhere; `auto` | the reloading of shaders (read by a later lot); `enabled` already keeps the bytes of the artifacts (`shader.package.keep_bytes`) |
| `shader.check.branching_tolerance`, `shader.check.branching_tolerance_relative` | 1, 2⁻¹⁰ | how far the variant with branches may differ (read by a later lot) |
| `shader.commands.list_limit` | 100 | the entries of a page of `shader.pipeline.list` when the call names none (1 to 1,000) |

## Error codes

`shader.unknown_recipe`, `shader.unknown_package`, `shader.unknown_pipeline`,
`shader.layout_mismatch`, `shader.package_in_use`, `shader.package_refused`,
`shader.wait_offline_refused`, `shader.no_device`, `shader.not_prepared`,
`shader.scope_blocked`, `shader.file_exists`, `shader.unknown_entry`, `shader.prepare_after_load`, `shader.pipelines_full` (the table of the pipelines of the layer full and nothing of the chain of fallback made: the creation waits, parked or in its queue, and is asked again once the layer gives a pipeline back; when nothing can give a place back, the entries left in the gate fail with it and the loading ends on their fallbacks, said by `awaits_room` and `failed_for_room` of `shader.status` and the fourth word of `shader.gate_late`); and those of the format: `shader.package_unreadable`,
`shader.package_malformed`, `shader.package_version`.

## Limits

- Only the scope `build` of `shader.prepare.run` is written; `reconfigure` comes with the
  creations ahead and of reconfiguration.
- `fast_link` behaves as `never` until the pieces by API exist.
- One device served at a time, until several GPUs: the argument `device?` of the commands (the
  number of the device in the module `gpu`, as `gpu.status` says it) names that device, any other
  is refused (`shader.no_device`); the gate and the table of another device wait for nothing and
  hold nothing.
- `shader.package.dir` empty reads nothing at the opening, and `shader.package.load` takes a path
  of the system, until a module is given the folder of its project.
- `shader.prepare.in_flight` empty is `shader.prepare.in_flight_per_core` (2) times the allowed
  cores (the rule of Metal); the rule of Vulkan and Direct3D 12 comes with their realizations.
- No shared structure is compiled in the game yet: every layout of a package is taken until the
  generated declarations of the structures exist.
- A file of a package starts with a fixed header (a mark, the version of the format, the BLAKE3
  hash of what follows): a package of another version is said so, a package changed since its
  writing is refused before it is read. The name of a recipe is one word, without a blank, and
  appears once in a package.

## For the developers of the engine

`crates/t3dd_shader_package/` (the format, its checked reading); `crates/t3dd_shader/src/`
(`system.rs`, `variants.rs`, `gate.rs`, `order.rs`, `known.rs`, `durations.rs`, `module.rs`,
`commands/mod.rs`, `settings/mod.rs`). What leaves the crate: `ShaderSystem` (`request`,
`admit_shape`, `release`, `load_gate`, `unload_package`, `declare`; each names its device, a
`t3dd_gpu::DeviceId`, `request` by the device it creates on), `ShaderState` (its `system`, its
published `table` and `variant_table` of a device), `VariantTable` (`get`, `fill_list`) and
`ListFill`, `LoadGate`
(`pending`, `failed`), `RecipeDecl`, `ShaderError`, the handles and words of the recipes
(`RecipeId`, `PackageId`, `OwnerKey`, `AxisValues`, `AxisKind`, `Need`, `PipelineQuality`,
`Resolved`), the module (`MODULE`, `MODULE_NAME`, `ShaderModule`) and its settings
(`settings::SETTING_SETS`); nothing else leaves the crate.

An `OwnerKey` is made with `OwnerKey::new(head, number)`. The head names the module that owns the
pipelines, and `t3dd_gpu::OwnerHead` is the one table of the heads: a new module that owns pipelines
adds its line there. Two lines of the same value do not compile.
