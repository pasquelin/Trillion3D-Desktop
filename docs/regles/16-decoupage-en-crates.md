# Découpage en crates

> **Provisoire** (DEC-015). Ce découpage a été posé avant les designs pour que le
> squelette existe. Chaque design peut le changer : ajouter, fusionner, scinder ou
> renommer une crate, dans sa section « Architecture ».
>
> Fichier produit par la commande `dev.crate_map.generate` à partir de `tools/crates.tsv` :
> ne pas le modifier à la main ; son texte vit dans `tools/conformity/templates/crate-map.md`.

## Principes

Ils répondent à D14 (temps de compilation) et à la spec `P1-coeur-du-moteur/008-modules-et-compilation/`.

- **Petites crates**, une responsabilité chacune, préfixe `t3dd_`.
- **En couches.** Une crate ne dépend que de crates de sa couche ou d'une couche
  inférieure. Aucun cycle, aucune exception tolérée.
- **Pas de générique dans une API publique entre crates**, sauf justification dans un
  design : c'est ce qui garde les recompilations locales.
- **Macros procédurales à part**, dans des crates `*_macros` légères.
- **Les crates vides ne déclarent aucune dépendance.** Les dépendances entre crates sont
  fixées par les designs, pas par le squelette.
- **La couche dit de qui on dépend, pas quand on est livré.** `t3dd_ui` est en couche 4
  et livrée en P3b, avant les assets de la couche 3 : elle ne dépend alors que de ce qui
  existe (DEC-063).
- **Chaque crate déclare son chantier, sa couche et son design** dans
  `[package.metadata.t3dd]`. Le contrôle de conformité refuse tout code dans une crate dont
  le design n'est pas validé.
- **Nos noms.** Une crate porte un nom à nous, qui dit ce qu'elle fait (DEC-018). La couche GPU
  s'appelle `gpu` (DEC-027).

## Les couches

| Couche | Nom | Contenu |
|:---:|-----|---------|
| 0 | Socle | mémoire, types de base, maths communes, profilage, topologie : ne dépend de rien d'autre dans le moteur |
| 1 | Cœur | tâches, ECS, réflexion, document de scène, frame, registre de commandes, registre de réglages |
| 2 | Plateforme et GPU | fenêtre, entrées, I/O, couche GPU et ses backends, shaders, render graph, présentation |
| 3 | Contenu et rendu | assets, streaming, géométrie, matériaux, renderer, niveaux de rendu, ombres, ciel, image finale, rendu avancé |
| 4 | Simulation et monde | physique, monde, animation, audio, interface des jeux et de l'éditeur, code de jeu, réseau |
| 5 | Applications et outils | façade du moteur, terminal, MCP, UTCP, cook, import, build d'application, premier éditeur et ses outils spécialisés, process de jeu, export web |

### Couche 0 — Socle

| Crate | Chantier | Design | Rôle |
|-------|:---:|--------|------|
| `t3dd_profiling` | P1 | `001-workspace-sommaire-et-validation.md` | Tracy CPU and GPU instrumentation wrappers. |
| `t3dd_base` | P1 | `001-core-sommaire-et-validation.md` | Foundation types: handles, ids, time, errors, module names and hosts. |
| `t3dd_math` | P1 | `001-core-sommaire-et-validation.md` | Common maths for every crate: vectors, matrices, quaternions, 64-bit world positions, bounding volumes, rays, colour curves and seeded sequences. |
| `t3dd_alloc` | P1 | `001-core-sommaire-et-validation.md` | Global allocator, per-task arenas, typed pools, allocation-counting test allocator. |
| `t3dd_apple_pressure_signal` | P1 | `001-core-sommaire-et-validation.md` | Boundary crate to the memory pressure signal of the Apple systems: the level the system posts, held in an atomic, without polling. |
| `t3dd_unix_signal_disposition` | P1 | `001-core-sommaire-et-validation.md` | Boundary crate to the disposition of a signal on the systems of the Unix family: whether the program that launched the engine ignores it. |
| `t3dd_apple_process_energy` | P1 | `001-frame-sommaire-et-validation.md` | Boundary crate to the energy macOS counts for the calling process: one reading of the resource usage of the process, without administrator rights. |
| `t3dd_collections` | P1 | `001-core-sommaire-et-validation.md` | Engine containers: hash maps, interned names, queues and rings, small containers and content hashes, sets of bits (some atomic, shared between threads), and the stable order of a graph of indices. |
| `t3dd_journal` | P1 | `001-core-sommaire-et-validation.md` | Engine log, written without allocation or contention. |
| `t3dd_topology` | P1 | `001-ordonnanceur-sommaire-et-validation.md` | CPU topology detection and placement of critical threads. |
| `t3dd_user_folders` | P1 | `001-core-sommaire-et-validation.md` | The four folders the system gives the person (configuration, data, cache, run), read once from the environment by the rule of each family of systems; absent where the system gives none, never guessed. |
| `t3dd_window_frame_probe` | P2 | `011-presentation-sommaire-et-validation.md` | Boundary crate to the frame of a window of Windows, for the bench of its caption buttons: how a flip swap chain of Direct3D 12 presents, with the buttons of the system or without. |

### Couche 1 — Cœur

| Crate | Chantier | Design | Rôle |
|-------|:---:|--------|------|
| `t3dd_tasks` | P1 | `001-ordonnanceur-sommaire-et-validation.md` | Work-stealing task scheduler and per-frame dependency graph. |
| `t3dd_ecs` | P1 | `001-ecs-sommaire-et-validation.md` | Archetype ECS with SoA storage, change detection and deferred structural commands. |
| `t3dd_ecs_macros` | P1 | `001-ecs-sommaire-et-validation.md` | Derive macros for t3dd_ecs. |
| `t3dd_reflect` | P1 | `001-ecs-sommaire-et-validation.md` | Compile-time type descriptors and the one value reader and writer, in every build, the shipped game included; editor texts only with the descriptions option. |
| `t3dd_reflect_macros` | P1 | `001-ecs-sommaire-et-validation.md` | Derive macros for t3dd_reflect. |
| `t3dd_frame` | P1 | `001-frame-sommaire-et-validation.md` | The frame loop: conductor, fixed-step simulation tracks, per-step publication and interpolation, sleep at rest. |
| `t3dd_command` | P1 | `001-commandes-sommaire-et-validation.md` | Command registry: one declaration feeds the terminal, MCP and UTCP surfaces. |
| `t3dd_command_macros` | P1 | `001-commandes-sommaire-et-validation.md` | Derive macros for t3dd_command. |
| `t3dd_settings` | P1 | `163-reglages-sommaire-et-validation.md` | Settings registry: every tunable value is declared once with a default, bounds and a scope. |
| `t3dd_settings_macros` | P1 | `163-reglages-sommaire-et-validation.md` | Derive macros for t3dd_settings. |
| `t3dd_macro_support` | P1 | `001-workspace-sommaire-et-validation.md` | Shared helpers of the procedural macro crates: keys set once, flags, word lists, doc comments, one message per fault, and the pieces every expansion writes alike. |
| `t3dd_scene` | P1 | `001-scene-sommaire-et-validation.md` | Scene document: the editable source of truth, serialized through reflection and projected into the ECS. |
| `t3dd_module` | P1 | `001-core-sommaire-et-validation.md` | Module contract: descriptors, directory and lifecycle of the engine's modules. |

### Couche 2 — Plateforme et GPU

| Crate | Chantier | Design | Rôle |
|-------|:---:|--------|------|
| `t3dd_platform` | P2 | `011-presentation-sommaire-et-validation.md` | Windowing and OS event pump. |
| `t3dd_window_buttons_plan` | P2 | `011-presentation-sommaire-et-validation.md` | The readings, writings and plans of the three buttons of the system in the header of a window, shared by the boundary that reads and writes them and the platform that decides. |
| `t3dd_input` | P2 | `011-presentation-sommaire-et-validation.md` | Raw input, gamepads and late input sampling. |
| `t3dd_gpu_words` | P2 | `001-gpu-sommaire-et-validation.md` | The words of the GPU layer shared by the layer and its boundaries: kinds of memory, uses, formats, colour spaces, the metadata of a display, the fixed state of a pipeline, the form of the signed table of the shaders, and the codes of the refusals of the domain gpu. |
| `t3dd_gpu` | P2 | `001-gpu-sommaire-et-validation.md` | Thin bindless GPU abstraction: types and backend interface. |
| `t3dd_gpu_metal` | P2 | `001-gpu-sommaire-et-validation.md` | Metal backend of t3dd_gpu. |
| `t3dd_gpu_vulkan` | P2 | `001-gpu-sommaire-et-validation.md` | Vulkan backend of t3dd_gpu. |
| `t3dd_gpu_d3d12` | P2 | `001-gpu-sommaire-et-validation.md` | Direct3D 12 backend of t3dd_gpu. |
| `t3dd_metal_bridge` | P2 | `001-gpu-sommaire-et-validation.md` | Boundary crate to Metal and its presentation layer: safe calls over the native API, sole owner of the native objects. |
| `t3dd_win32_bridge` | P2 | `011-presentation-sommaire-et-validation.md` | Boundary crate to the windows of Windows: the three buttons of the system in a header of ours, and its menu of places over a button of ours; a menu, an alert or a box of files of the system opened over a window, and closed from another thread; the window of a surface put over another window, never activated, and the work area of a screen. |
| `t3dd_gpu_module` | P2 | `001-gpu-sommaire-et-validation.md` | The module gpu: the GPU layer with the realizations of its platform. |
| `t3dd_shader_package` | P2 | `001-shaders-et-pipelines-sommaire-et-validation.md` | The one format of a package of shaders: its archived types, the order of its writing, its version and its checked reading. |
| `t3dd_shader` | P2 | `001-shaders-et-pipelines-sommaire-et-validation.md` | The module shader: recipes, inventory, load gate, fallback chain and table of variants; pipelines prepared at load, never waited for. |
| `t3dd_render_graph` | P2 | `001-render-graph-sommaire-et-validation.md` | Render graph: passes declared once, compiled off the image, recorded only when they change; aliasing, tile fusion, cuts and async by measured policy. |
| `t3dd_present` | P2 | `011-presentation-sommaire-et-validation.md` | Presentation, frame pacing, FPS limiter and latency markers. |
| `t3dd_system_ui` | P2 | `011-presentation-sommaire-et-validation.md` | The module system_ui: the header of a window drawn by the interface, with the buttons of the system on it; the bar of menus and the menu of the right click of the system, its alerts, its notifications and its boxes of files; the windows of the lists and bubbles raised over a window. |
| `t3dd_debug_panel` | P2 | `001-mires-sommaire-et-validation.md` | The module debug_panel: a panel of measures drawn over the windows of a game in development. |
| `t3dd_gpu_kernels` | P3 | `001-gpu-sommaire-et-validation.md` | Shared compute kernels: prefix sum, stable radix sort, indirect argument compaction. |
| `t3dd_screen_pass` | P3 | `011-presentation-sommaire-et-validation.md` | The module screen_pass: the final pass that draws the linear image of the engine into the output of a window, in the colours of its screen. |
| `t3dd_io` | P4 | `007-chargement-sommaire-et-validation.md` | Native asynchronous I/O backends. |

### Couche 3 — Contenu et rendu

| Crate | Chantier | Design | Rôle |
|-------|:---:|--------|------|
| `t3dd_geometry` | P3 | `001-renderer-sommaire-et-validation.md` | Meshlet building, quantization, level-of-detail chains and offline cluster hierarchy, ours. |
| `t3dd_renderer` | P3 | `001-renderer-sommaire-et-validation.md` | GPU-driven renderer: GPU scene, two-pass culling, visibility buffer. |
| `t3dd_material` | P3 | `016-eclairage-et-matieres-sommaire-et-validation.md` | Materials and deferred material shading. |
| `t3dd_lighting` | P3 | `016-eclairage-et-matieres-sommaire-et-validation.md` | Clustered lighting. |
| `t3dd_upscale` | P3 | `007-image-temporelle-sommaire-et-validation.md` | Temporal upscaler and vendor upscaler integrations. |
| `t3dd_render_levels` | P3 | `004-niveaux-de-rendu-sommaire-et-validation.md` | Render levels: named sets of setting values, device detection and runtime adaptation. |
| `t3dd_shadows` | P3 | `008-ombres-ciel-et-image-sommaire-et-validation.md` | Shadow maps for directional, spot and point lights, with caching of unchanged regions. |
| `t3dd_sky` | P3 | `008-ombres-ciel-et-image-sommaire-et-validation.md` | Sky, atmosphere, fog and clouds. |
| `t3dd_final_image` | P3 | `008-ombres-ciel-et-image-sommaire-et-validation.md` | Transparency, exposure, tone mapping, bloom and final image composition. |
| `t3dd_asset` | P4 | `008-registre-et-cuisson-sommaire-et-validation.md` | Zero-deserialization runtime asset formats and content-addressed handles. |
| `t3dd_streaming` | P4 | `007-chargement-sommaire-et-validation.md` | Priority streaming by distance and visibility. |
| `t3dd_virtual_geometry` | P10 | `010-geometrie-a-detail-infini-sommaire-et-validation.md` | Virtualized geometry: cluster hierarchy, continuous LOD, software rasterization. |
| `t3dd_virtual_shadows` | P10 | `006-ombres-detaillees-sommaire-et-validation.md` | Virtual shadow maps with cached pages. |
| `t3dd_gi` | P10 | `004-eclairage-global-sommaire-et-validation.md` | Real-time global illumination and reflections. |
| `t3dd_virtual_texture` | P10 | `003-textures-virtuelles-sommaire-et-validation.md` | Virtual texturing and sparse texture streaming. |

### Couche 4 — Simulation et monde

| Crate | Chantier | Design | Rôle |
|-------|:---:|--------|------|
| `t3dd_ui` | P3 | `039-interface-en-jeu-sommaire-et-validation.md` | Retained user interface for games and for the editor, stored in the ECS and redrawn only when it changes. |
| `t3dd_controls` | P3 | `009-editeur-sommaire-et-validation.md` | The controls of the interface, each written once: fields, lists, trees, menus, tabs, their drawing on the processor, their text and icons. |
| `t3dd_fonts` | P3 | `009-editeur-sommaire-et-validation.md` | The fonts shipped with the engine: the letters of the fifteen languages of the interface, for a machine whose system lacks them. |
| `t3dd_physics` | P5 | `009-physique-sommaire-et-validation.md` | Jolt physics driven by the engine task scheduler. |
| `t3dd_world` | P6 | `003-monde-ouvert-sommaire-et-validation.md` | Spatial cells, cell streaming and 64-bit world positions. |
| `t3dd_animation` | P6 | `009-animation-sommaire-et-validation.md` | Skeletal animation, GPU skinning, blending, state machines, IK, retargeting and ragdoll. |
| `t3dd_audio` | P6 | `010-audio-sommaire-et-validation.md` | Audio playback, bus mixing, 3D spatialization and streaming on a dedicated low-latency thread. |
| `t3dd_game` | P7 | `006-code-de-jeu-sommaire-et-validation.md` | Game-facing API: what a game written in Rust links against. |
| `t3dd_hot_reload` | P7 | `006-code-de-jeu-sommaire-et-validation.md` | Hot reload of Rust game code during development. |
| `t3dd_wasm_host` | P7 | `006-code-de-jeu-sommaire-et-validation.md` | Sandboxed host for Rust game code compiled to WebAssembly. |
| `t3dd_net` | P9 | `010-reseau-sommaire-et-validation.md` | Network transport. |
| `t3dd_replication` | P9 | `010-reseau-sommaire-et-validation.md` | ECS state replication, interest management, prediction and reconciliation. |

### Couche 5 — Applications et outils

| Crate | Chantier | Design | Rôle |
|-------|:---:|--------|------|
| `t3dd_cli` | P1 | `001-commandes-sommaire-et-validation.md` | Terminal front end generated from the command registry. |
| `t3dd_mcp` | P1 | `001-commandes-sommaire-et-validation.md` | MCP server generated from the command registry. |
| `t3dd_utcp` | P1 | `001-commandes-sommaire-et-validation.md` | UTCP manual generated from the command registry. |
| `t3dd_link` | P1 | `001-commandes-sommaire-et-validation.md` | External entry point of a host: the module through which a tool drives it. |
| `t3dd_engine` | P1 | `001-core-sommaire-et-validation.md` | Engine facade assembling the runtime crates. |
| `t3dd_project` | P1 | `001-core-sommaire-et-validation.md` | Tooling for a game project: module list, catalogue and presence proofs; never linked into a host. |
| `t3dd_project_settings` | P1 | `001-core-sommaire-et-validation.md` | The settings project.* of the tools of a game project, each declared once: the build marks, the proof of presence, the creation, the programs of the toolchain and of git; and the making of the folder of a new project; linked by the tool and by the editor, never by a game. |
| `t3dd_process_transport` | P1 | `001-core-sommaire-et-validation.md` | The transport of a command provider by a child process: its launch, its whole process tree stopped, its end awaited without polling, its event lines read as they come; and the wait without reaping that the tooling shares. |
| `t3dd_shader_build` | P2 | `001-shaders-et-pipelines-sommaire-et-validation.md` | Shader build chain: Slang compiled by separate processes, reflection, generated structures, budgets, job cache, sealed packages; the machine key and the signature the tooling shares. |
| `t3dd_editor` | P3 | `009-editeur-sommaire-et-validation.md` | First editor: panels, windows, settings window, commands; built on t3dd_controls. |
| `t3dd_import` | P4 | `008-registre-et-cuisson-sommaire-et-validation.md` | Source asset import. |
| `t3dd_cook` | P4 | `008-registre-et-cuisson-sommaire-et-validation.md` | Incremental content-addressed cook and hot asset reload. |
| `t3dd_bundle` | P7 | `025-jeu-livre-sommaire-et-validation.md` | Builds, bundles and signs a native game application. |
| `t3dd_editor_protocol` | P8 | `001-chantier-editeur.md` | Protocol between the editor and the game process. |
| `t3dd_player` | P8 | `001-chantier-editeur.md` | Game process launched by the editor in Play mode. |
| `t3dd_editor_tools` | P8 | `001-chantier-editeur.md` | Specialised editing tools built on the first editor: material graph, asset editors, multi-view layouts. |
| `t3dd_export_web` | P8 | `003-export-web-sommaire-et-validation.md` | Exports a project to the Trillion3D web runtime. |

Les rôles sont les descriptions des manifestes, en anglais comme le code.

## Par chantier

89 crates.

| Chantier | Crates |
|:---:|--------|
| P1 | `t3dd_profiling`, `t3dd_base`, `t3dd_math`, `t3dd_alloc`, `t3dd_apple_pressure_signal`, `t3dd_unix_signal_disposition`, `t3dd_apple_process_energy`, `t3dd_collections`, `t3dd_journal`, `t3dd_topology`, `t3dd_user_folders`, `t3dd_tasks`, `t3dd_ecs`, `t3dd_ecs_macros`, `t3dd_reflect`, `t3dd_reflect_macros`, `t3dd_frame`, `t3dd_command`, `t3dd_command_macros`, `t3dd_settings`, `t3dd_settings_macros`, `t3dd_macro_support`, `t3dd_scene`, `t3dd_module`, `t3dd_cli`, `t3dd_mcp`, `t3dd_utcp`, `t3dd_link`, `t3dd_engine`, `t3dd_project`, `t3dd_project_settings`, `t3dd_process_transport` |
| P2 | `t3dd_platform`, `t3dd_window_buttons_plan`, `t3dd_input`, `t3dd_gpu_words`, `t3dd_gpu`, `t3dd_gpu_metal`, `t3dd_gpu_vulkan`, `t3dd_gpu_d3d12`, `t3dd_window_frame_probe`, `t3dd_metal_bridge`, `t3dd_win32_bridge`, `t3dd_gpu_module`, `t3dd_shader_package`, `t3dd_shader`, `t3dd_render_graph`, `t3dd_present`, `t3dd_system_ui`, `t3dd_debug_panel`, `t3dd_shader_build` |
| P3 | `t3dd_gpu_kernels`, `t3dd_screen_pass`, `t3dd_geometry`, `t3dd_renderer`, `t3dd_material`, `t3dd_lighting`, `t3dd_upscale`, `t3dd_render_levels`, `t3dd_shadows`, `t3dd_sky`, `t3dd_final_image`, `t3dd_ui`, `t3dd_controls`, `t3dd_fonts`, `t3dd_editor` |
| P4 | `t3dd_io`, `t3dd_asset`, `t3dd_streaming`, `t3dd_import`, `t3dd_cook` |
| P5 | `t3dd_physics` |
| P6 | `t3dd_world`, `t3dd_animation`, `t3dd_audio` |
| P7 | `t3dd_game`, `t3dd_hot_reload`, `t3dd_wasm_host`, `t3dd_bundle` |
| P8 | `t3dd_editor_protocol`, `t3dd_player`, `t3dd_editor_tools`, `t3dd_export_web` |
| P9 | `t3dd_net`, `t3dd_replication` |
| P10 | `t3dd_virtual_geometry`, `t3dd_virtual_shadows`, `t3dd_gi`, `t3dd_virtual_texture` |

P0 crée en plus une crate d'outillage `xtask` (mesure du temps de build), hors de
`crates/`.

## Ce qui n'est pas dans le squelette

- **Bancs** : `bench/`, un dossier par banc, créés par les chantiers.
- **Exemples** : `examples/`, un par chantier.
- **Jeux** : un jeu créé avec le moteur est un projet Rust séparé qui dépend de
  `t3dd_game` (DEC-053).

## Ajouter ou modifier une crate

1. Le besoin est écrit dans un design, section « Architecture », avec la couche visée.
2. Après validation du design : ajouter la ligne dans `tools/crates.tsv`, puis lancer
   `cargo xtask call dev.crate_skeleton.create`, qui crée la crate sans toucher aux existantes, et
   `cargo xtask call dev.crate_map.generate`, qui régénère ce fichier.

Renommer ou supprimer une crate se fait à la main, dans le même commit que la mise à jour
de `tools/crates.tsv`.

## Vérification

P0 livre un test qui échoue si une crate dépend d'une couche supérieure ou si un cycle
apparaît (le test des couches, livré avec P0, déjà fini).
