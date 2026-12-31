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
| `shader.status` | packages, recipes, pipelines by quality (`specialized`, `branching`, `neutral`) and by need (`for_load`, `ahead`, `reconfigure`, `on_demand`), the gate, whether creations wait for a place in the table of the pipelines of the layer (`awaits_room`) and the entries of the gate failed because nothing could free one (`failed_for_room`), the shapes of the render graph refused at their admission (`shapes_refused`) and the code of the last refusal (`last_shape_refusal`), the packages refused since the opening (`packages_refused`) and the last one that did not load since (`last_package_refusal`: its path, its code, why, what to do), the policies, the paths blocked |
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
| `shader.package.list` | the packages loaded, their API, the signature of their table and the bytes they hold; and the packages refused that did not load since (`refused`: the path, the code, why with the part refused, what to do), one entry per path, the last refused last, at most `shader.commands.list_limit` |
| `shader.package.load` | asks the reading of a package, or of every package of a folder (its regular files only), in the background, and answers at once: the end is said by `shader.package_loaded` or `shader.package_refused`, and a refusal is kept in `shader.package.list`; `refused_before` gives the refusal already known of that path, which comes again until its cause is mended |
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

### When a package is refused

A package refused gives no pipeline: what it draws stays empty. Each refusal is said in four places:

- the journal, channel `shader` (`journal.level.shader`): a warning with the file, the code and the
  part refused, once per cause: the same package refused again for the same reason adds no line;
- `shader.package.list`: its entry in `refused`, with the whole path and what to do;
- `shader.status`: the count and the last refusal;
- the event `shader.package_refused`, for who follows it already.

An entry of `refused` goes once its package loads, or once its folder, read again, holds it no more. A
package already loaded, read again unchanged from its own file, is only counted and said by the
event: nothing is to mend. A loaded package whose file could not be read again, when its bytes were
needed, is in `refused` too, until it has them or is unloaded: unload it, then load it again.

A package refused by its **seal** (`the package was refused: seal`) is signed by a key the program
does not trust. A program trusts one public key, given when it is built. Two ways mend it:

1. Read the public key of the machine with `shader_build.key.create`, then build the program with
   `T3DD_GPU_SHADER_TRUST_KEY` set to it.
2. Or prepare the package again (`shader_build.run`) with the key the program trusts.

The seal is never skipped, in development either.

## Settings

| Setting | Default | What it does |
|---------|---------|--------------|
| `shader.after_load.creations` | `none` | what may be created after the loading (not read yet: `none` is its one value) |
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
| `shader.commands.list_limit` | 100 | the entries of a page of `shader.pipeline.list` when the call names none, and the most packages refused kept for `shader.package.list` (1 to 1,000) |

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

## Building the shaders

`t3dd_shader_build` compiles the shaders of the engine and of a project, written in Slang, into one
sealed package per API. It is a part of the tools: no game holds it. The compilers run as separate
processes, off any image, and no thread waits for them.

- **A manifest beside the sources.** `shaders/manifest.toml`, at the root of a project or in the
  folder of a crate, declares its recipes and the structures it shares with Rust. A key it does not
  know is refused, so that a word misspelt never goes unseen.
- **Nothing is compiled twice.** The result of each job is kept under a key made of the text of the
  source and of all it includes, the compilers, their versions and their options.
- **Rust and the shader read one structure.** `shader_build.bindings.generate` writes the Rust text
  of the shared structures, `src/shaders/generated.rs`. `shader_build.check` fails when that text no
  longer follows its sources.
- **What costs is said.** An axis tells how many programs and pipelines it adds, and a recipe past
  its budget fails the build.
- **Sealed by a key.** A package of the profile `dev` is sealed by the key of the machine, made once
  by `shader_build.key.create`; a package of the profile `release`, by the key of delivery.

```toml
[[structure]]
name = "CoverPush"
source = "cover.slang"
push = true                     # the block of pushed data of a recipe
indices = ["texture"]           # its fields that are indices of resources
samplers = ["sampler"]          # its fields that are indices of samplers

[[recipe]]
name = "screen.cover"
sort = "render"                 # render, mesh, compute or tile
push = "CoverPush"
entries = [
    { stage = "vertex", source = "cover.slang", name = "cover" },
    { stage = "fragment", source = "cover.slang", name = "paint", math = "precise" },
]
axes = [{ name = "profile", values = 4 }]
targets = { colors = ["bgra8_unorm"] }
```

`math` says how an entry point reckons its real numbers: `fast`, the default, lets the compiler
reorder them; `precise` keeps each operation as it is written.

`development_only` keeps out of the shipped game what it never draws. `development_only = true` in a
recipe keeps out all its variants; `development_only = [1, 2]` in an axis keeps out the variants of
these values. They are compiled and in the package, and a host of development prepares them; the
gate of a shipped game creates none of them. The variant with branches stays, because it serves the
other values too; the variant the others fall back on is the first a shipped game draws. Refused: a
neutral matter, an axis of the kind `branch`, an axis with no value left.

A source declares its block of pushed data, then includes the module of the engine, which holds every
binding: a source never writes one. It writes the structure of its block (its indices, then its
sizes), defines `T3DD_PUSH_BLOCK` as the name of that structure, then includes `t3dd_binding.slang`.

The module gives `push`, `read_element`, `write_element`, `sample_texture`, `read_texel`,
`read_uint_texel` (integers), `read_depth_texel` (a depth target), `write_texel` (from a
computation) and `texture_size`; each takes the index of its resource.

| Command | What it does |
|---------|--------------|
| `shader_build.run` | writes the packages, `target/t3dd-shaders/<profile>/<api>.t3dshaders`; `sources` are compiled first, `apis` empty takes each API of the setting `shader_build.apis` whose compilers are here and answer, and says the APIs whose compilers are missing or silent, and why (`blocked`); an API asked by name whose compiler does not answer refuses the build; `profile` is `dev` or `release` |
| `shader_build.check` | compiles and validates everything as for a delivery, for the APIs of the setting `shader_build.apis`, compares the generated texts, and writes no package |
| `shader_build.cancel` | stops the build and every compiler it launched |
| `shader_build.status` | the compilers found, their versions and what is wrong with them, the APIs blocked, the cache, the build that runs |
| `shader_build.source.list`, `shader_build.variants.list` | the sources; the recipes, their variants and what each axis costs |
| `shader_build.bindings.generate` | writes the Rust text of the shared structures and of the recipes |
| `shader_build.artifact.export` | writes the programs of one variant, one file per entry point; `values` are written `axis=value` |
| `shader_build.job_cache.status`, `shader_build.job_cache.trim`, `shader_build.job_cache.clear` | the results kept: their bytes, brought back under their limit, forgotten |
| `shader_build.key.create` | makes the key of the machine, once (a tool that signs only) |

Events: `shader_build.finished`, `shader_build.failed`, `shader_build.job_timed_out`. Only
`shader_build.run` emits them: `shader_build.failed` once for each run that ends without its packages,
refused before its start, failed or stopped, one cancelled before its first step included.

| Setting | Default | What it does |
|---------|---------|--------------|
| `shader_build.language.default`, `shader_build.language.per_source` | `slang`, empty | the language of the sources, and of one source |
| `shader_build.budget.programs_per_source`, `shader_build.budget.pipelines_per_recipe` | 256, 64 | the most programs and pipelines |
| `shader_build.compile.optimization` | `speed` | the level of the programs, in `dev` and in `release`: `none`, `size` or `speed`. Programs without optimization may cost the card many times more: ask `none` only to debug one |
| `shader_build.compile.debug_info` | empty: with in `dev`, without in `release` | what a debugger reads |
| `shader_build.job_cache.dir`, `shader_build.job_cache.shared_dir` | empty: the folder of caches of the person; none | where the results are kept; a folder read and never written |
| `shader_build.job_cache.max_bytes` | empty: four times the last packages, from 16 MiB to 256 GiB | the most bytes kept |
| `shader_build.job_cache.work_keep_s` | 86,400 | how long the folder of work of a build stopped by force is kept, in seconds, from 7,200 to 31,536,000 |
| `shader_build.job.deadline_ms` | 120,000 | how long a compiler may last before it is stopped with all it launched |
| `shader_build.job.message_characters` | 4,096 | the most characters kept of what a compiler says when it fails, from 256 to 65,536 |
| `shader_build.max_processes` | empty: the cores allowed | the compilers at once |
| `shader_build.apis` | `metal`, `vulkan`, `direct3d12` | the APIs a build writes a package for when its call names none; one at least |
| `shader_build.tools.slangc`, `spirv_cross`, `spirv_val`, `metal` | empty: looked for in the path of the system | the compilers |
| `shader_build.slang_version` | `2026.24` | the version of `slangc` taken; another is refused (it comes from the releases of `shader-slang/slang`, under Apache-2.0 with the LLVM exception, and is never part of a game) |
| `shader_build.key.release_seed` | empty | the file of the seed of the key of delivery |

A refusal names its source, and its line when the compiler says it. Its code starts with
`shader_build.`: `manifest_invalid`, `source_missing`, `budget_exceeded`, `push_block_shape`,
`structure_shape`, `binding_outside_convention`, `unknown_capability`, `compile_failed`,
`job_timed_out`, `tool_missing`, `api_blocked`, `language_blocked`, `release_key_missing`,
`key_unreadable`, `signing_absent`, `already_running`, `cancelled`, `unknown_variant`, `file_exists`,
`check_failed`, `cache_failed`, `not_serving`.

Limits: Metal is built on a Mac only; Vulkan asks `spirv-val`; Direct3D 12 waits for its compiler.
The capability `Int16` of SPIR-V is refused until a path of the engine names it.

## For the developers of the engine

`crates/t3dd_shader_package/` (the format, its checked reading); `crates/t3dd_shader/src/`
(`system.rs`, `variants.rs`, `gate.rs`, `order.rs`, `known.rs`, `durations.rs`, `module.rs`,
`commands/mod.rs`, `settings/mod.rs`). What leaves the crate: `ShaderSystem` (`request`,
`admit_shape`, `release`, `load_gate`, `unload_package`, `declare`; each names its device, a
`t3dd_gpu::DeviceId`, `request` by the device it creates on), `ShaderState` (its `system`, its
published `table` and `variant_table` of a device, `follow_packages`, which asks the service of a
module each time a package is loaded), `VariantTable` (`get`, `fill_list`) and
`ListFill`, `LoadGate`
(`pending`, `failed`), `RecipeDecl`, `ShaderError`, the handles and words of the recipes
(`RecipeId`, `PackageId`, `AxisValues`, `AxisKind`, `Need`, `PipelineQuality`,
`Resolved`), the module (`MODULE`, `MODULE_NAME`, `ShaderModule`) and its settings
(`settings::SETTING_SETS`); nothing else leaves the crate.

`t3dd_gpu::OwnerKey` says who holds pipelines. Make it with `OwnerKey::new(head, number)`: there is
no other way. The head names the module that owns the pipelines, and `t3dd_gpu::OwnerHead` is the one
table of the heads: a new module that owns pipelines adds its line there. Two lines of the same value
do not compile.

`crates/t3dd_shader_build/`: `shaders/t3dd_binding.slang` (the bindings), `src/manifest.rs`,
`src/job.rs` (`BuildJob`, moved by `advance` after a wake), `src/metal_chain.rs` (the ways to Metal,
the only file that knows them), `src/spirv.rs`, `src/bindings.rs`, `src/signing/` (the option
`signing`, never taken by the editor), `src/commands/`. The bench `bench/shaders-chaines-metal`
chooses the way to Metal.
