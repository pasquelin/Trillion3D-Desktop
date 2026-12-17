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
| `shader.status` | packages, recipes, pipelines by quality and need, the gate, the policies, the paths blocked |
| `shader.pipeline.list` | each pipeline as only this module knows it (recipe, values, quality, need, owners); its native state is at `gpu.pipeline.list` |
| `shader.pipeline.get` | one pipeline, with its state as last read from the layer |
| `shader.recipe.list`, `shader.recipe.get` | the recipes, their axes and variants |
| `shader.inventory.get` | the inventory per API, and the capture of the session |
| `shader.prepare.run` | queues the whole inventory not yet made (`{"scope":"build"}`) |
| `shader.prepare.status` | what the preparation has left, what is ready, what failed |
| `shader.prepare.pause`, `shader.prepare.resume` | suspends or resumes the creations of the queue |
| `shader.fallback.list` | the unforeseen cases captured, with their uses in fallback |
| `shader.package.list` | the packages loaded, their API and the bytes they hold |
| `shader.package.load` | reads a package, or every package of a folder (its regular files only), in the background |
| `shader.package.unload` | unloads a package, refused while one of its pipelines has an owner or while another package draws with a neutral matter it holds and no other loaded package holds one for the same slot |
| `shader.stats.read` | the counters of the module |
| `shader.trim` | counts the pipelines no content asks |

Events: `shader.package_loaded`, `shader.package_refused`, `shader.unforeseen` (new cases,
captured or not), `shader.pipeline_ready`, `shader.gate_late` (the gate closed past
`shader.prepare.warn_after_ms`, once per closing; the loading goes on).

## Settings

| Setting | Default | What it does |
|---------|---------|--------------|
| `shader.after_load.creations` | `none` | what may be created after the loading |
| `shader.after_load.policy` | `never` | what a creation asked after the loading does; `wait_offline` is refused under a clock of real time |
| `shader.unforeseen.fallback` | `branching` | what an unforeseen case is drawn with: `branching`, `neutral`, `skip` |
| `shader.unforeseen.queue_slots` | 256 | the places of the queue of the unforeseen cases of one image |
| `shader.unforeseen.distinct_slots` | 4,096 | the distinct cases captured |
| `shader.prepare.order` | `longest_first` | the order of the creations of the gate: `longest_first`, `first_use`, `declared` |
| `shader.prepare.in_flight` | empty: twice the allowed cores | the creations handed to the layer at once |
| `shader.prepare.warn_after_ms` | 10,000 | how long the gate may stay closed before it is said (`shader.gate_late`) |
| `shader.prepare.poll_ms` | 10 | how often the creations in flight are read, while one is |
| `shader.inventory.capture` | empty: on in development, off in a shipped game | whether the unforeseen cases are captured |
| `shader.package.dir` | empty | the folder the packages are read from at the opening |
| `shader.package.keep_bytes` | empty: given back only when nothing can create after the gate (a shipped game, the policy in force `never`, no reloading) | whether the bytes of the artifacts stay after the gate; a creation that finds them given back reads its package again in the background, once at a time |
| `shader.package.max_bytes` | 1 GiB | the most bytes a file of a package may hold; a longer file is refused unread |
| `shader.package.parallel_hash_bytes` | 4 MiB (not measured yet) | a package longer than it is hashed in parts of that size, or larger so that there are no more parts than allowed cores, one background work each, then joined: the same hash as one pass; at least 128 KiB, below which hashing in parts is slower than one pass |
| `shader.pieces.mode` | `auto` | whole pipelines or linked pieces (read by a later lot) |
| `shader.reload.enabled`, `shader.reload.vulkan_shader_objects` | empty, `auto` | the reloading of shaders (read by a later lot) |
| `shader.check.branching_tolerance`, `shader.check.branching_tolerance_relative` | 1, 2⁻¹⁰ | how far the variant with branches may differ (read by a later lot) |

## Error codes

`shader.unknown_recipe`, `shader.unknown_package`, `shader.unknown_pipeline`,
`shader.layout_mismatch`, `shader.package_in_use`, `shader.package_refused`,
`shader.wait_offline_refused`, `shader.no_device`, `shader.not_prepared`,
`shader.scope_blocked`; and those of the format: `shader.package_unreadable`,
`shader.package_malformed`, `shader.package_version`.

## Limits

- Only the scope `build` of `shader.prepare.run` is written.
- The layer destroys no pipeline yet: `shader.trim` counts, it gives nothing back.
- `fast_link` behaves as `never` until the pieces by API exist.
- The ends of the creations are read by the point of service while one is in flight, every
  `shader.prepare.poll_ms`.
- A file of a package starts with a fixed header (a mark, the version of the format, the BLAKE3
  hash of what follows): a package of another version is said so, a package changed since its
  writing is refused before it is read. The name of a recipe is one word, without a blank.

## For the developers of the engine

`crates/t3dd_shader_package/` (the format, its checked reading); `crates/t3dd_shader/src/`
(`system.rs`, `variants.rs`, `gate.rs`, `order.rs`, `known.rs`, `module.rs`, `commands.rs`,
`settings.rs`).
