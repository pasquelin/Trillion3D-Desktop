# Export web — 4. API ; 5. Exécution ; 6. Mémoire ; 9. Commandes et réglages ; 10. Stack ; 12. Tests et bancs ; 13. Écarts et questions ; 14. Lots

Index : [003-export-web-sommaire-et-validation.md](003-export-web-sommaire-et-validation.md)

## 4. API publique

API de `t3dd_export_web` (aucune générique publique, D14) :

```rust
#[derive(Copy, Clone, Eq, PartialEq, Debug, SettingChoice, Reflect)]
pub enum WebPath { Trillion3d, Webgpu }

#[derive(Copy, Clone, Eq, PartialEq, Debug, Reflect)]
pub enum WebOutcome { Kept, Reduced(ReasonCode), Lost(ReasonCode), Blocked(ReasonCode) }

pub struct WebExportDecl {            // §3.3 ; écrit par le lot de chaque module dans src/map/
    pub feature: FeatureId,
    pub path1: WebOutcome,
    pub path2: WebOutcome,
    pub browsers: BrowserMask,
    pub gate: Option<CapabilityId>,
}

pub struct WebPlanLine {
    pub feature: FeatureId,
    pub object: ObjectRef,            // StableId, asset, réglage ou commande
    pub outcome: WebOutcome,
    pub browsers: BrowserMask,
    pub hint: HintCode,
}

pub struct WebPlan {
    pub path: WebPath,
    pub lines: Vec<WebPlanLine>,      // construit en tâche de service, jamais dans une image
    pub budgets: BudgetCheck,
    pub blocking: Vec<WebPlanLine>,   // ce qui bloque selon project.web.block_on
    pub kept_share_permille: u16,     // part des fonctions employées gardées
}

pub fn plan(project: &ProjectView, settings: &WebExportSettings) -> Result<WebPlan, WebExportError>;
pub fn run(project: &ProjectView, settings: &WebExportSettings, job: JobHandle)
    -> Result<WebExportReport, WebExportError>;
```

API de `t3dd_web_host` vue du moteur : le point d'entrée de `frame` (« une image, heure externe »), les
faits de plateforme (§3.25), `WebStorage` (`StorageBackend`), `BrowserFetch` (017). Interface du pont du
chemin 1 : `t3dd_game_abi` (version entière, enregistrements à taille fixe, §3.13).

### 4.1 Les codes

| Code | Sens |
|---|---|
| `undeclared_module` | un module pris n'a pas de déclaration (§3.3) |
| `blocked.browser` | navigateur sans WebGPU ou hors liste garantie |
| `blocked.host_tool` | compilateur de Trillion3D absent pour ce système (`EW-R11`) |
| `blocked.trillion3d_request` | une demande T3D-D1, D2 ou D7 manque au commit épinglé |
| `blocked.budget` | budget minimal au-dessus de la classe visée |
| `lost.custom_shader` | matière en shader sur mesure (chemin 1) |
| `lost.capability` | rayons, mesh, tessellation |
| `lost.xr`, `lost.windows`, `lost.power_layer` | §3.40 |
| `reduced.uv_sets`, `reduced.bone_influences`, `reduced.primitives` | réductions de géométrie (§3.7) |
| `reduced.light_shape` | disque ou tube approché par rectangle |
| `reduced.material_fallback` | repli déclaré d'une matière |
| `reduced.single_queue`, `reduced.sparse`, `reduced.memory_32`, `reduced.hdr` | §3.40 |
| `reduced.threads_in_frame` | jeu dans un cadre sous Safari ou Firefox : sans fils (§3.26) |
| `reduced.render_main_thread`, `reduced.offline` | replis rares du rendu et du service hors ligne (§3.21, §3.22) |
| `reduced.fullscreen_ios`, `reduced.pointer_lock`, `reduced.wake_lock`, `reduced.vibration` | premier geste et appareil (§3.41) |
| `blocked.physics_link` | la bibliothèque de physique ne se lie pas au module web, repli épuisé (§3.10) |
| `reduced.catchup` | ralenti au-delà du rattrapage de la présentation (`EW-R10`) |
| `reduced.rate` | cadence du web plus basse que celle du projet (§3.15) |
| `abi_mismatch` | version du pont inconnue du lecteur |
| `isolation_missing` | page non isolée : binaire sans fils pris (information) |
| `cancelled`, `io`, `tool_failed { tool, exit_code }` | erreurs de l'export |

## 5. Modèle d'exécution

- L'export tourne en **tâches de service** de l'ordonnanceur, hors de toute image ; l'éditeur reste
  fluide (D13). Les étapes indépendantes (assets, module, scène) tournent en parallèle (D2).
- Les programmes externes (compilateur de Trillion3D, `wasm-bindgen`, `wasm-opt`, Tint, cargo) se lancent
  par le lanceur de processus du socle ; leur sortie se lit en flux ; l'annulation les arrête.
- Dans la page : §3.22 (chemin 2) et §3.13 (chemin 1).

## 6. Mémoire

| Où | Règle |
|---|---|
| export (machine de l'auteur) | plan et rapport en tableaux ; assets traités en flux, un lot à la fois ; plafond `project.web.export.memory_mib` |
| pont du chemin 1 | deux files réservées au démarrage, taille `project.web.bridge.ring_kib` ; aucune allocation par pas (C-2) |
| moteur au chemin 2 | mémoire initiale réservée selon le budget de la classe ; arènes réutilisées ; rien n'est rendu (§3.28) |
| fil du son | aucune allocation (D4) |

## 9. Surface de commande

Règle : `docs/regles/09-tout-pilotable.md`. Domaine `project.web.*`, à côté de `project.bundle.*` (023).
Les commandes passent par l'outil `t3dd`, MCP, UTCP et le terminal, avec ou sans éditeur.

### 9.1 Lectures

| Commande | Arguments | Résultat | Effet | Destructrice ? | Événements |
|---|---|---|---|:---:|---|
| `project.web.check` | `path?`, `browser?`, `scene?` | `WebPlan` : lignes, budgets, ce qui bloque, part gardée | `observe` | non | — |
| `project.web.plan` | `path?` | étapes, empreintes, ce qui sera refait ; appelé par `project.bundle.run` | `observe` | non | — |
| `project.web.report` | `code?`, `page?` | rapport du dernier export | `observe` | non | — |
| `project.web.requests` | — | demandes à Trillion3D, état au commit épinglé | `observe` | non | — |
| `project.web.mapping` | `domain?`, `page?` | table de correspondance | `observe` | non | — |
| `project.web.declarations` | `module?` | déclarations par module | `observe` | non | — |
| `project.web.capabilities` | `browser?` | matrice navigateurs × capacités utilisée par le plan, avec la date de la source | `observe` | non | — |
| `project.web.progress` | `job` | étape, part faite, durée | `observe` | non | — |
| `project.web.serve.status` | — | adresse, en-têtes servis, isolation obtenue par la dernière page | `observe` | non | — |

### 9.2 Actions

| Commande | Arguments | Résultat | Effet | Destructrice ? | Événements |
|---|---|---|---|:---:|---|
| `project.web.run` | `path?`, `out?` | `job` ; à la fin, le rapport | `persist` (sortie par renommage, §3.20) | non (l'ancienne sortie est remplacée seulement en fin réussie) | `project.web.step_started`, `project.web.step_finished`, `project.web.finished`, `project.web.failed` |
| `project.web.cancel` | `job` | état | `control` | non | `project.web.failed { cancelled }` |
| `project.web.clean` | `path?` | octets rendus | `persist` | **oui** : sortie et caches de l'export ; confirmé par une personne si une IA le demande (commandes Q4) | — |
| `project.web.serve` | `path?`, `port?` | adresse sur la boucle locale | `control` | non | `project.web.serve.started` |
| `project.web.serve.stop` | — | — | `control` | non | `project.web.serve.stopped` |
| `project.web.open` | `browser?` | navigateur lancé | `control` | non | — |
| `project.web.host.check` | `url` | lignes : en-têtes, plages, types, politique de sécurité, isolation | `control` (réseau) | non | — |

### 9.3 Outils de développement

| Commande | Effet |
|---|---|
| `project.web.cadence.measure` | hôte de banc seulement : mesure la table de politique de la cadence (§3.15) sur la machine du banc ; jamais dans un jeu livré (DEC-363) |
| `project.web.abi.describe` | décrit les enregistrements du pont, leur taille, leur version |

### 9.4 Événements

`project.web.step_started { job, step }`, `project.web.step_finished { job, step, skipped, ms }`,
`project.web.finished { job, report }`, `project.web.failed { job, code }`,
`project.web.serve.started { url }`, `project.web.serve.stopped`.

### 9.5 Deux appels, tels qu'un agent les écrit

```
project.web.check {path: "trillion3d", browser: "safari"}
project.web.run {path: "webgpu"}
```

## Réglages

Règle : `docs/regles/10-tout-reglable.md`. Tous déclarés avec défaut ; aucun n'entre dans le jeu natif.

| Réglage | Défaut | Origine du défaut |
|---|---|---|
| `project.web.path` | `trillion3d` | DEC-215 : chemin principal |
| `project.web.block_on` | `["logic", "input"]` | ce qui casse les règles du jeu (§3.4) |
| `project.web.out_dir` | `<projet>/out/web` | comme `project.bundle.out_dir` (023) |
| `project.web.budget.memory_mib.<classe>` | tiré de `bench/web-memoire` ; la classe « inconnue » prend le budget le plus petit de la table | T-WEB-6 ; §3.25 |
| `project.web.memory_class.rules` | tirées de `bench/web-memoire` : limites de l'adaptateur WebGPU, fournisseur et architecture vers une classe | §3.25 ; Safari et Firefox n'ont pas `navigator.deviceMemory` |
| `project.web.isolation.coep` | `require_corp` | §3.26 : seule forme qui isole sous Safari ; `credentialless` en option |
| `project.web.pipelines.load_max` | tiré de `bench/web-capacites` (premier lancement sous Safari) | §3.31 |
| `project.web.input.pointer_lock_on_start` | `false` | §3.41 ; le jeu le demande |
| `project.web.fullscreen_on_start` | `false` | §3.41 ; jamais tenté sur iPhone |
| `project.web.wake_lock` | `true` | §3.41 ; écran allumé pendant une partie |
| `project.web.budget.first_download_mib` | 32 (alerte, ne bloque pas) | ordre de grandeur des jeux web publiés ; à remplacer par la mesure de `bench/web-premier-ecran` |
| `project.web.rate_candidates_hz` | `[120, 90, 60, 30]` | DEC-116 ; 120 est la cadence native par défaut |
| `project.web.rate_unknown_hz` | 60 | la physique de Trillion3D avance à 1/60 s ; prudent sur machine inconnue |
| `project.web.module.main_thread_slice_ms` | 4 | un quart d'une image à 60 Hz ; repli seulement |
| `project.web.bridge.ring_kib` | 1024 | 100 personnages × 70 os × 64 octets plus les positions ; mesuré par `bench/web-latence` |
| `project.web.origin_shift_m` | 8192 | précision `f32` sous le millimètre jusqu'à 8 km de l'origine |
| `project.web.trillion3d.commit` | vide : l'export refuse tant que l'auteur n'épingle pas | Q-19 |
| `project.web.trillion3d.cdn` | vide (lecteur copié) | hors ligne (`EW-R6`) |
| `project.web.workers_max` | 7 | une machine à 8 cœurs annoncés moins le Worker du moteur ; borné par les cœurs lus |
| `project.web.relaxed_simd` | `false` | §3.27 |
| `project.web.fetch.parallel_max` | 6 | ordre usuel des connexions par origine ; mesuré par `bench/web-chargement` |
| `project.web.patch_dictionary` | `true` | §3.34 |
| `project.web.audio.queue_blocks` | 8 (sans isolation) ; 3 (isolée) | 128 images par bloc ; ≈ 3 ms par bloc à 44,1 kHz |
| `project.web.prediction_max_steps_single` | tiré de `bench/web-fils` | §3.36 |
| `project.web.pause_when_hidden` | `true` | un onglet caché ne travaille pas (D16) |
| `project.web.texture.default_mode` | `uastc` | C-11 ; ETC1S par texture |
| `project.web.serve.port` | 0 (choisi par le système) | aucun port fixe |
| `project.web.export.memory_mib` | moitié de la mémoire lue de la machine de l'auteur | l'éditeur reste fluide |

**Constantes gardées en dur, et pourquoi.** 128 images par bloc de son (le navigateur l'impose) ; 4 Gio
(limite de `wasm32`) ; version de `t3dd_game_abi` (une version, pas une valeur de comportement).

## 10. Stack et dépendances

| Dépendance | Licence | Usage | Où |
|---|---|---|---|
| `wasm-bindgen`, `js-sys`, `web-sys` | MIT OR Apache-2.0 | liaison avec la page | déjà au verrou (0.2.130, 0.3.107) |
| `web-time` | MIT OR Apache-2.0 | origine des fils (socle §3.3) | déjà au verrou (1.1.0) |
| `wasmparser`, `wasm-encoder` | Apache-2.0 WITH LLVM-exception | réécrivain du carburant des mods (§3.39) | neuves ; version relue au lot |
| `brotli` (Rust) | BSD-3-Clause AND MIT | précompression à l'export | neuve |
| `ruzstd` | MIT | précompression `zstd` en Rust | neuve ; le compresseur doit suffire, sinon question au lot |
| `naga` | MIT OR Apache-2.0 | validation WGSL | par 013 |
| `wasm-opt` (Binaryen) | Apache-2.0 | outil externe, jamais lié | lancé comme programme |
| Tint (dans Dawn) | BSD-3-Clause, vérifié le 2026-12-19 au fichier `LICENSE` de Dawn (« The Dawn & Tint Authors ») ; dans la liste blanche | outil externe de validation, jamais lié | **retenu**, lancé comme programme |
| compilateur, lecteur et moteur de Trillion3D | du mainteneur (DEC-038) | lancés ou copiés, jamais liés (DEC-077) | — |
| bibliothèque partagée de physique | du mainteneur, Jolt MIT | compilée dans le module de jeu (DEC-296), chaîne du §3.10 | — |
| `wasi-sdk` 35 (clang, `wasi-libc`, `libc++`) | `wasi-sdk` Apache-2.0 ; `wasi-libc` Apache-2.0 WITH LLVM-exception, Apache-2.0 ou MIT, parties CC0, BSD-2-Clause, BSD-3-Clause ; `libc++` Apache-2.0 WITH LLVM-exception | compile la physique et lie `libc` et `libc++` en statique (§3.10) | outil externe ; version épinglée par L3 |

### Frontières non Rust

Le code de liaison généré par `wasm-bindgen` ; trois fichiers générés d'un gabarit (page, module de
l'`AudioWorklet`, chargeur du service hors ligne, sans logique : la logique du cache est en Rust,
§3.21) ; la bibliothèque de physique partagée avec `wasi-libc` et `libc++` (DEC-296, §3.10). Aucun `unsafe`
dans `t3dd_export_web` ni `t3dd_export_webgpu` ; `t3dd_web_host` n'en a pas besoin pour la mémoire
partagée (`wasm-bindgen` l'expose) : s'il en fallait, dossier DEC-083 d'abord.

## 12. Plan de tests et de mesures

### 12.1 Critères

C-1 (compilation), C-2 (zéro allocation), C-3 (aucune compilation en jeu), C-5 (repos sans coût), C-8,
C-9, C-10 (cadence), C-11 (image) : tous tenus, mesurés dans le navigateur pour le chemin 2.

### 12.2 Essais

| Essai | Lot |
|---|---|
| `undeclared_module_blocks_export`, `mapping_is_generated`, `every_validated_table_has_declarations` | L1 |
| `check_lists_every_loss_before_export`, `no_silent_loss`, `budget_over_class_blocks`, `block_on_is_respected` | L2 |
| `bridge_step_allocates_nothing`, `bridge_exchanges_handles_only`, `bridge_crossings_per_step_are_bounded`, `unchanged_actors_write_nothing`, `abi_version_mismatch_is_refused`, `game_module_runs_off_main_thread`, `web_target_rejects_std_fs_thread_clock`, `two_runs_draw_two_seeds`, `utc_is_none_before_host_source`, `deterministic_math_has_no_relaxed_simd`, `wasm32_matches_native_on_identity_set`, `physics_links_into_web_module` | L0, L3 |
| `level_passes_target_reader`, `stable_ids_are_stable`, `axes_round_trip_through_gltf`, `large_world_keeps_precision_on_export` | L4 |
| `reductions_are_reported`, `export_on_unsupported_host_is_blocked`, `material_fallback_is_used` | L5 |
| `requests_list_is_written`, `mapping_covers_sound_ui_particles` | L6 |
| `dev_server_serves_isolation_headers`, `isolation_by_either_header`, `safari_is_isolated`, `host_check_reports_safari_isolation`, `host_check_tests_range_requests`, `csp_without_wasm_eval_names_the_missing_source`, `failed_export_leaves_project_and_output_intact`, `same_inputs_same_bytes`, `reexport_skips_unchanged_steps`, `unchanged_reexport_does_nothing`, `export_is_cancellable_and_reports_progress`, `exported_folder_is_static` | L7 |
| `persist_promise_holds_on_every_backend` (avec `WebStorage`), `storage_never_blocks_a_frame_thread`, `jspi_absent_falls_back`, `exported_game_runs_offline_after_first_visit`, `offline_service_runs_rust` | L8, L15 |
| `rate_chosen_once_per_match`, `replay_at_other_rate_is_refused` | L10 |
| `nightly_is_confined_to_export_tool`, `no_wait_on_main_thread`, `main_thread_only_relays`, `web_host_frame_allocates_nothing`, `idle_web_game_costs_nothing`, `no_webgpu_is_refused_by_name`, `memory_class_without_device_memory`, `render_falls_back_to_main_thread` | L11 |
| `web_play_compiles_no_pipeline`, `pipeline_count_bounded_at_load`, profil simulé WebGPU de `010` | L12, L13 |
| `accessibility_tree_mirrors_ui`, `gamepad_polled_before_sim`, `first_gesture_unlocks_sound_pointer_fullscreen`, `report_lists_first_gesture_reductions` | L17 |
| `fuel_rewrite_stops_a_runaway_mod`, `mod_memory_cap_holds` | L18 |
| `example_game_starts_in_a_browser` (chaque navigateur garanti, `examples/p7-jeu` et trois scènes d'essai : un niveau, un personnage animé, une physique) | L7, L11 |

Les essais en navigateur réel tournent par un pilote de navigateur sans fenêtre, lancé par la CI aux
portes ; Safari et Chrome sur la machine de mesure ; le reste conçu sans être mesuré (DEC-148).

### 12.3 Bancs

| Banc | Question | Mesure | Lot |
|---|---|---|---|
| `bench/web-premier-ecran` | démarrage | octets avant la première image ; temps jusqu'à la première image de chargement et jouable ; froid et chaud | L19 |
| `bench/web-fils` | gain des fils | temps de simulation d'une scène fixe, 0, 1, 2, 4, 8 Workers ; avec et sans SIMD relâché ; par navigateur | L19 |
| `bench/web-latence` | entrée à l'image | délai mesuré par la capture de l'écran (comme `011`) ; chemin 1 avec le pont ; chemin 2 | L19 |
| `bench/web-fidelite` | écart d'image | FLIP de la même scène, native contre web, par chemin et par niveau | L19 |
| `bench/web-reexport` | itération | durée d'un export complet, d'un réexport après une retouche, d'un réexport sans changement | L19 |
| `bench/web-textures` | Basis contre encodage sur le GPU contre deux jeux natifs | octets, temps de transcodage, FLIP, mémoire de pic | L14 |
| `bench/web-memoire` | budgets par classe ; coût de la mémoire 64 bits | plus grande allocation tenue, après rechargements ; règles de classe sans `navigator.deviceMemory` ; partie « 64 bits » : même scène en `wasm32` et `wasm64`, durée d'une image et mémoire, par navigateur | L19 |
| `bench/web-capacites` | variantes et mode de compatibilité ; premier lancement | validation par navigateur, temps de création des pipelines ; premier lancement sous Safari macOS et iOS, cache vide : durée jusqu'à tous les pipelines prêts, d'où `project.web.pipelines.load_max` | L13 |
| `bench/web-commandes` | commandes par image | commandes, temps du processeur par image, 60 et 120 Hz | L12 |
| `bench/web-son` | ruptures, vidéo | ruptures sur 10 minutes, latence annoncée ; images vidéo perdues | L16 |
| `bench/web-chargement` | débit HTTP | octets utiles par seconde, HTTP/2 et HTTP/3, compressions, dictionnaire | L15 |
| `bench/web-taille` | taille des binaires | octets avant et après `wasm-opt`, compressés | L11 |
| `bench/web-cadence` | table de politique de la cadence | part des pas en retard par classe et par cadence candidate | L10 |
| `bench/scene-web` | coût d'une scène complète au web | scène de comparaison (fichiers glTF, lumières, caméra fixés) sous nos deux chemins : temps jusqu'à la première image jouable (froid et chaud), images par seconde, octets téléchargés, mémoire de pic ; Safari et Chrome sur la machine de mesure. **Budget** : à fixer par la mesure pour chaque valeur ; au chemin 2, avec et sans fils | L19 |

Chaque banc publie machine, navigateur et version, commande, commit. Aucun chiffre n'est publié sans
banc.

### 12.4 Ce qui reste conçu sans être mesuré

Windows (Chrome, Edge, Firefox), Android, iOS et iPadOS, Linux : conçus, non mesurés sur la machine de
mesure du moment (DEC-148).

## 13. Écarts, risques, questions ouvertes

### 13.1 Écarts au brief et aux règles

- **Un design au lieu de deux.** Le brief prévoyait `docs/specs/P8-editeur-complet-export-web-et-ia/374-export-web/003-export-web-sommaire-et-validation.md` puis `003-export-web-sommaire-et-validation.md`. Ce design
  couvre les deux chemins, en parties séparées et en lots séparés : une spec par sujet, rien promis deux
  fois. Le chemin 2 reste après le chemin 1 (DEC-215).
- **Chemin 1 : la simulation dans notre module.** Le brief disait « la physique de
  Trillion3D, réglages traduits ». Ce design garde la simulation chez nous (§3.1) ; il n'ôte aucune
  promesse et réduit les demandes à Trillion3D. Question E.
- **Métadonnée de la crate.** `crates/t3dd_export_web/Cargo.toml` pointe vers `docs/specs/P8-editeur-complet-export-web-et-ia/374-export-web/003-export-web-sommaire-et-validation.md`.
  Le conducteur la fait pointer vers ce fichier `003-…` à la validation (un sous-agent n'y écrit pas ici).

### 13.2 Risques

| Risque | Effet | Parade |
|---|---|---|
| Les demandes T3D-D1, D2, D7 tardent | le chemin 1 reste bloqué | l'export le dit ; le chemin 2 avance sans Trillion3D |
| Le compilateur de nuit change | la variante à fils casse | date épinglée ; essai de construction à chaque porte |
| Un navigateur sans WebGPU dans un Worker | rendu au fil principal | repli rare en tranches, dit (§3.22) ; aucun navigateur garanti en décembre 2026 |
| La physique C++ ne se lie pas au module `wasm32-unknown-unknown` (pas de `libc`, ABI C qui change) | chemin 1 sans physique | chaîne `wasi-sdk` du §3.10 ; interface C sans structure par valeur ; essai `physics_links_into_web_module` au lot L3 ; repli écrit en trois paliers (§3.10) |
| Une ressource tierce sans `Cross-Origin-Resource-Policy` | page non isolée sous `require-corp` | `project.web.host.check` nomme chaque fichier fautif ; option `credentialless`, sans fils sous Safari, dite |
| Taille du module avec la physique | démarrage plus lent | `bench/web-taille` ; chargement en flux ; cache du code |
| Mémoire des téléphones sous Safari | onglet tué | budgets par classe ; plan qui refuse |
| Sources de navigateurs en désaccord | capacité mal prévue | la matrice porte sa date ; un essai par navigateur garanti à chaque porte |

### 13.3 Demandes aux autres designs

| Id | Design | Demande | Lot qui l'écrit |
|---|---|---|---|
| R-EW-1 | `core` | avant toute source de date, `utc()` rend `None`, échantillon `pending` (décision 022 du socle, point 2 ; règle à écrire dans la partie « temps » de `core`) | `export-web-raccord-socle` |
| R-EW-2 | `workspace` | étape `web-declarations` ; étendre `web-target` au module de jeu et à `t3dd_web_host` | `export-web-declarations` |
| R-EW-3 | `commandes` | au chemin 1 aussi, le stockage est `WebStorage` dans le Worker du module | `export-web-stockage` |
| R-EW-4 | chaque spec qui a une table « Export web » | sa table devient `src/map/<module>.rs`, mot pour mot ; un module neuf écrit la sienne dans son lot | `export-web-declarations` puis chaque module |
| R-EW-5 | `ecs`, `027`, `028` | prédiction et rejeu gardés au chemin 1 (simulation à nous) | `export-web-declarations` (précision au texte de chaque table) |
| R-EW-6 | `016` | accessibilité du chemin 2 : arbre caché en éléments de page | `export-web-entrees-reseau-interface` |
| R-EW-7 | `011` | voie WebXR : hors de P8b (DEC-256) | `export-web-declarations` |
| R-EW-8 | `018` | le cuiseur du profil `web` produit UASTC LDR et HDR en KTX 2.0 | `export-web-textures` |
| R-EW-9 | `029` | carburant des mods au web par réécriture du module | `export-web-mods` |

### 13.4 Réponses aux questions

Toutes en partie `004` (§2.3) : Q-1 à Q-23.

### 13.5 Ce qui n'a pas pu être vérifié

- WebAssembly dans un Worker de service, navigateur par navigateur : la norme l'expose ; essai
  `offline_service_runs_rust`.
- Coût réel de la mémoire 64 bits sous Safari 27.3 : à mesurer par `bench/web-memoire`.
- Qualité du compresseur de `ruzstd`.
- Revendications de la demande US 2024/0335746 et du brevet US 10,987,579 : conseil en brevets.
- Chiffres de la diffusion d'image : tiers seulement.

### 13.6 Questions pour le mainteneur

| # | Question | Options | Recommandation | Tranché le 2026-12-19 (DEC-367) |
|---|---|---|---|---|
| A | Licence de Trillion3D (PolyForm Noncommercial) pour un jeu commercial exporté, qui emporte le lecteur | (1) une licence écrite du mainteneur pour tout jeu fait avec Trillion3D Desktop, mise dans `LICENSES/` ; (2) au cas par cas | **(1)** ; d'ici là, la vérification avertit « usage commercial : licence à obtenir » | licence écrite de Trillion3D, une fois, mise dans chaque jeu exporté ; termes écrits plus tard |
| B | Transcodeur des textures universelles | (1) le nôtre en Rust, UASTC seulement ; (2) celui de Basis, C++ compilé en WebAssembly | **(1)** : tout en Rust, format fait pour un transcodage simple ; (2) en repli mesuré | option 1, transcodeur en Rust |
| C | Fichiers non Rust du jeu web | (1) seulement le code généré et trois gabarits générés, aucune logique écrite à la main ; (2) aucun | **(1)** : le navigateur exige une page, un module pour l'`AudioWorklet` et un chargeur du service hors ligne ; toute la logique du cache est en Rust compilé en WebAssembly (§3.21) ; aucune exception de logique ; comme l'exception des shaders | option 1, seulement le code généré par le moteur et 3 petits fichiers de gabarit, aucune logique écrite à la main ; exception acceptée à « tout en Rust » |
| D | Bibliothèque de physique C++ dans notre module web | (1) oui, sous DEC-296, avec `wasi-libc` et `libc++` de `wasi-sdk` liés en statique, et les tâches de Jolt dans notre ordonnanceur (§3.10) ; (2) physique de Trillion3D au chemin 1 | **(1)** : mêmes règles du jeu, réponse immédiate, aucune table de réglages ; l'essai de construction du lot L3 le prouve, sinon repli écrit (§3.10) | option 1, oui |
| E | Partage du chemin 1 : notre simulation, sa présentation | (1) oui, demandes T3D-D1 à D9 ; (2) tout chez Trillion3D | **(1)** : moins de demandes, mêmes règles du jeu, réseau et prédiction gardés | option 1, oui |
| F | Un seul design pour les deux chemins | (1) oui, lots séparés ; (2) deux designs | **(1)** | option 1, oui, lots séparés |

## 14. Découpage en lots

Le nom de chaque lot commence par `export-web`. Les lots L0 à L10 font le chemin 1 et la partie commune ;
L11 à L19 font le chemin 2, après L7.

| Lot | Contenu | Fichiers possédés | Dépend de | Critère de fin |
|---|---|---|---|---|
| L0 `export-web-raccord-socle` | R-EW-1 ; entropie et source de date posées par l'hôte | précision au texte de `core` ; `crates/t3dd_web_host/src/{lib,seed,clock}.rs` (crate neuve) | — | essais L0 |
| L1 `export-web-declarations` | types, catalogue, étape `web-declarations`, fichiers `map/` des tables des specs validées, R-EW-2, R-EW-4, R-EW-5, R-EW-7 | `crates/t3dd_export_web/src/{lib,decl,catalog}.rs`, `src/map/*.rs` ; `tools/` : étape de CI nommée par le lot | — | essais L1 ; `tools/check.sh` |
| L2 `export-web-plan` | plan, vérification, budgets, rapport, codes, lectures de §9.1 | `src/{plan,budget,report,codes,commands_read}.rs` | L1 | essais L2 |
| L3 `export-web-module-de-jeu` | profil `web-release`, construction du module, pont côté module, `t3dd_game_abi`, identité d'architecture `wasm32` ; lien de la physique par `wasi-sdk` épinglé, tâches de Jolt dans l'ordonnanceur, **essai de construction** `physics_links_into_web_module` et repli écrit (§3.10) | `src/module/*.rs` ; `crates/t3dd_web_host/src/bridge.rs` ; `Cargo.toml` de la racine (profil, ligne partagée §14.3) | L0, L1 | essais L3 ; C-2 |
| L4 `export-web-scene` | scène vers niveau, identifiants, conversions, origines locales | `src/path1/{scene,ids,convert,origin}.rs` | L2 | essais L4 |
| L5 `export-web-assets` | cuisson `web`, compilateur de Trillion3D en programme, `extras`, cache, réductions, matières, lumières, tables 024, 032, 369, 370 | `src/path1/{assets,compiler,materials,lights}.rs` | L2 ; 018 | essais L5 |
| L6 `export-web-presentation` | son, interface, particules, poses par le pont ; table de correspondance générée ; `requests.json` | `src/path1/{sound,ui,effects,poses,requests}.rs`, `src/mapping.rs` | L3, L4 | essais L6 |
| L7 `export-web-hebergement` | en-têtes, serveur de développement, essai d'un hôte, licences, sortie par renommage, empreintes, `run`, `cancel`, `clean`, `serve`, `open` | `src/{host,serve,licenses,output,fingerprint,commands_act}.rs` | L2 | essais L7 ; `example_game_starts_in_a_browser` (chemin 1, si T3D-D1, D2, D7 livrées) |
| L8 `export-web-stockage` | `WebStorage` (OPFS en Worker, IndexedDB), `persist`, JSPI en option, R-EW-3 | `crates/t3dd_export_webgpu/src/storage/*.rs` (crate neuve) ; `crates/t3dd_web_host/src/storage.rs` | L0 | essais L8 |
| L9 `export-web-editeur` | panneau « Export web » | fichiers de `t3dd_editor` nommés par le lot (`export_web.rs`) | L2, L7 | panneaux n'appelant que §9 |
| L10 `export-web-cadence` | table de politique de la cadence, choix au lancement, outil de mesure | `src/cadence.rs` ; `crates/t3dd_web_host/src/cadence.rs` ; `assets/engine/web_cadence_policy.toml` (neuf) | L3 | essais L10 ; `bench/web-cadence` écrit |
| L11 `export-web-webgpu-binaires` | compilateur de nuit isolé, deux binaires, `wasm-bindgen`, `wasm-opt`, gabarits générés, Workers, boucle, faits de plateforme | `crates/t3dd_export_webgpu/src/{build,variants,templates}.rs` ; `crates/t3dd_export_web/toolchain/rust-toolchain.toml` ; `crates/t3dd_web_host/src/{boot,workers,frame,facts}.rs` | L7 | essais L11 ; `bench/web-taille` |
| L12 `export-web-webgpu-carte` | réalisation WebGPU du contrat de `010` §3.24, variantes par capacité, temps de la carte | `crates/t3dd_export_webgpu/src/gpu/*.rs` | L11 ; 010 | essais L12 ; `bench/web-commandes` |
| L13 `export-web-shaders` | cible WGSL dans la chaîne, deux validateurs, refus nommé | `crates/t3dd_export_webgpu/src/shaders.rs` | L12 ; 013 | essais L13 ; `bench/web-capacites` |
| L14 `export-web-textures` | KTX 2.0 UASTC, transcodeur (question B), essai d'encodage sur le GPU, R-EW-8 | `crates/t3dd_export_webgpu/src/textures/*.rs` | L11 ; 018 | `bench/web-textures` |
| L15 `export-web-chargement` | `BrowserFetch`, manifeste, précompression, dictionnaire, service hors ligne en Rust | `crates/t3dd_export_webgpu/src/fetch/*.rs` ; `crates/t3dd_web_host/src/offline.rs` | L11 ; 017 ; lecture des brevets (§2.9) | essais L15 ; `bench/web-chargement` |
| L16 `export-web-son` | mélangeur dans l'`AudioWorklet`, tampon circulaire, WebCodecs | `crates/t3dd_export_webgpu/src/audio/*.rs` | L11 ; 020 | `bench/web-son` |
| L17 `export-web-entrees-reseau-interface` | entrées, manette interrogée, premier geste du joueur et écran allumé (§3.41), arbre d'accessibilité, saisie de texte, branchement de `t3dd_net_browser`, R-EW-6 | `crates/t3dd_web_host/src/{input,gesture,a11y,text}.rs` | L11 ; 016, 028 | essais L17 |
| L18 `export-web-mods` | réécrivain du carburant, ABI réduite, plafonds, R-EW-9 | `crates/t3dd_export_web/src/mods/*.rs` | L3 ; 029 | essais L18 |
| L19 `export-web-bancs` | bancs de §12.3 non écrits par un autre lot | `bench/web-*/` | L7, L11 | fiches écrites ; première mesure sur la machine de mesure |

Deux lots ne possèdent jamais le même fichier. Chaque lot vit dans son arbre de travail git, sur sa branche
(DEC-062).

### 14.1 Ce que chaque lot lit avant de coder

Ce design en entier, la règle `docs/regles/11-trillion3d.md`, et les sections citées des designs
dont il dépend. Chaque consigne d'agent les nomme (DEC-260) et rappelle la recherche des techniques connues
sur internet (DEC-313). Le lot relit Trillion3D au commit épinglé avant d'écrire une correspondance
(T3D-11), en lecture seule.

### 14.2 Ce que la relecture complète vérifie en plus (DEC-078)

- aucune limite du web dans le moteur natif (T3D-3) ;
- aucune perte silencieuse : chaque issue employée a sa ligne de rapport ;
- aucun nom de Trillion3D dans le moteur, hors de `src/map/` et des écrits de l'export (T3D-7, T3D-10) ;
- rien n'attend sur le fil principal du navigateur ;
- aucun code de Trillion3D lié ni copié dans ce dépôt (DEC-077).

### 14.3 Toutes les lignes partagées, en un endroit

| Fichier partagé | Ligne | Lot |
|---|---|---|
| `Cargo.toml` (racine) | profil `web-release` (`panic = "abort"`, `opt-level`, `lto`) ; membres `t3dd_export_webgpu`, `t3dd_web_host` | L3, L8, L0 |
| `tools/check.sh` | étape `web-declarations` | L1 |
| `docs/regles/16-decoupage-en-crates.md` | deux crates neuves | L0, L8 (le conducteur l'inscrit) |
| texte de `core` | R-EW-1 | L0 |
| texte de `commandes` | R-EW-3 | L8 |
| textes de `ecs`, `027`, `028`, `011` | R-EW-5, R-EW-7 | L1 |
| texte de `016` | R-EW-6 | L17 |
| texte de `018` | R-EW-8 | L14 |
| texte de `029` | R-EW-9 | L18 |

## Réglages obligatoires

Le mainteneur a demandé ces réglages. Sa décision du 30 décembre 2026 : chaque réglage dont la fonction n'est pas finie entre dans la spec de sa fonction. Le lot qui code la fonction livre aussi ses réglages.

- Chaque ligne est une exigence. Le défaut écrit ici fait foi, même si le code en a un autre aujourd'hui.
- Chaque réglage suit la règle 10 : un nom stable, un type, une unité, des bornes, une aide, un essai. L'éditeur, le terminal et une IA le changent.
- « À chaud : oui » vient de REG-7. Un réglage qui ne peut pas l'être écrit sa raison dans cette ligne.
- Un nom de réglage dans la première colonne existe déjà, dans une spec ou dans le code. La ligne le complète : aucun second réglage ne se crée.
- « auto » veut dire que le moteur choisit et que la personne garde le dernier mot.

### Import et export

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Matières exportées** | choisir vernis, tissu, verre, sans lumière et variantes | toutes | personne | oui | tout | spec 374 (issue 360) |
| **Contenu d'un export pour le web** | choisir lumières, caméras, cachés, compression et mentions | tout sauf cachés | personne | oui | tout | spec 374 (issue 360) |
