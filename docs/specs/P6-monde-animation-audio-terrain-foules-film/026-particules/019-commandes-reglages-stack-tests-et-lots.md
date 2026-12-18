# Particules — 9. Surface de commande et réglages ; 10. Stack, frontières, brevets ; 12. Tests et mesures ; 13. Écarts et questions ; 14. Lots (partie 8/8)
Index : [Sommaire et validation](011-particules-sommaire-et-validation.md)

## 9. Surface de commande (détail)

Règle : `09-tout-pilotable.md`. Domaine `effects` (réservé par `core` et `commandes`) ; les réglages de la
méthode de transparence sont dans le domaine `transparency` de `024`, sous la clé `transparency.extinction.*`.
Chaque commande a un nom stable, des arguments et un résultat décrits par schéma, des exemples, et passe
par les trois surfaces (PIL-1, PIL-2). Une commande qui crée ou détruit passe par les transactions de
l'éditeur quand elle est appelée en édition (PIL-9).

### 9.1 Commandes

| Commande | Arguments (schéma) | Résultat | Effet | Destructrice ? | Codes d'erreur |
|----------|--------------------|----------|-------|:---:|----------------|
| `effects.status` | — | `{ modules, instances: { declared, active, draining, frozen, asleep }, particles: { upper, exact, lag_images }, memory: { pool_mib, used_mib, fragmentation }, budget: { cpu_ms, gpu_ms, cpu_budget_ms, gpu_budget_ms }, levels: [count; 5], paths: [{capability, path, state}], counters }` | lecture | non | — |
| `effects.list` | `{ asset?, state?, level?, near?: { point, radius_m }, limit? }` | `[{ instance, asset, state, level, alive_upper }]` | lecture | non | — |
| `effects.get` | `{ instance }` | `InstanceStatus` (partie 018 §4.2) | lecture | non | `effects.unknown_instance` |
| `effects.spawn` | `{ asset, at: WorldPlacement, seed?: u64, params?: {name: value}, owner?: EntityRef, dry_run?: bool }` | `{ instance }` (ou, à blanc, la capacité, la mémoire et le chemin qui seraient pris) | crée l'entité d'effet au point de service | non | `effects.asset_not_effect`, `effects.param_unknown`, `effects.param_out_of_range`, `effects.pool_full` |
| `effects.stop` | `{ instance, mode: finish \| clear, dry_run? }` | — | `finish` : plus de naissance ; `clear` : efface et rend les pages | oui (`clear`) | `effects.unknown_instance` |
| `effects.pause`, `effects.resume` | `{ instance }` | — | horloge de l'instance | non | idem |
| `effects.restart` | `{ instance }` | — | repart du début (la poignée compte la remise à zéro, D-8) | non | idem |
| `effects.advance` | `{ instance, seconds: f64 }` | `{ steps_played, births_numbered }` | saut (§3.16) | non | idem |
| `effects.param.set` | `{ instance, name, value }` | — | paramètre, versionné | non | `effects.param_unknown`, `effects.param_out_of_range` |
| `effects.param.get` | `{ instance, name }` | `{ value, default, bounds }` | lecture | non | idem |
| `effects.burst` | `{ instance, emitter?, count: u32 }` | `{ accepted, dropped }` | rafale | non | idem |
| `effects.asset.compile` | `{ asset, target?: platform }` | travail, puis `CompileReport` | compile en fond | non | les codes de validation (§3.12) |
| `effects.asset.validate` | `{ asset, target? }` | `ValidationReport` | lecture | non | — |
| `effects.cost.read` | `{ instance? , asset?, exact?: bool }` | `{ cpu_us, gpu_us: {family: us}, bytes, estimate: bool }` | lecture ; `exact` isole l'instance une image (diagnostic seulement) | non | `effects.unknown_instance` |
| `effects.budget.status` | — | `{ usage, budget, recent_changes: [{instance, from, to, reason}] }` | lecture | non | — |
| `effects.lod.force` | `{ instance, level: full \| half_rate \| half_res \| flipbook \| auto }` | — | épingle un niveau | non | `effects.unknown_instance` |
| `effects.cache.capture` | `{ instance, from_s, to_s, rate_hz, path }` | travail | enregistre un cache (outil) | non | `effects.not_in_tool_host` |
| `effects.cache.play` | `{ cache, at, speed?, loop? }` | `{ instance }` | rejoue un cache | non | `effects.asset_not_effect` |
| `effects.cache.list` | — | caches du projet | lecture | non | — |
| `effects.bake.flipbook` | `{ asset, frames?, frame_px?, rate_hz?, six_way?: bool, motion?: bool, path }` | travail | cuit une planche (outil) | non | `effects.not_in_tool_host` |
| `effects.collision.status` | `{ instance? }` | `{ sources: [{name, state, reason, hits, unknown}] }` | lecture | non | — |
| `effects.debug.view` | `{ view, mode?: DebugView }` | — | vue de diagnostic, ou aucune | non | — |
| `effects.determinism.check` | `{ instance, steps: u32 }` | `[{ step, hash }]` | joue et lit (hors jeu livré) | non | — |
| `effects.export.report` | `{ asset? }` (sinon le projet) | `[{ asset, kept, reduced, lost, reasons }]` | lecture | non | — |
| `effects.offload.status` | — | `[{ group, side, pinned, last_move }]` | lecture | non | — |
| `effects.pool.status` | — | `{ blocks_free, largest_free, fragmentation }` | lecture | non | — |

Les commandes de l'éditeur sur le document d'effet (ajouter un émetteur, un module, changer un champ)
sont les commandes d'édition génériques d'un document réfléchi (`018`, `scene`) : aucune commande
`effects.*` de plus pour elles. La correspondance avec les actions de Trillion3D (`007` §7 : liste,
création, émetteurs, modules, paramètres, aperçu) appartient à l'export (T3D-7).

### 9.2 Événements (PIL-12)

| Événement | Charge | Fréquence |
|-----------|--------|-----------|
| `effects.instance_born` | instance, asset, place | à chaque naissance d'instance |
| `effects.instance_finished` | instance | à la fin |
| `effects.instance_restarted` | instance, raison (rechargement, réveil) | à chaque remise à zéro non demandée |
| `effects.event` | §3.23 | par élément retourné |
| `effects.capacity_reached`, `effects.pool_full`, `effects.profile_full`, `effects.events_dropped`, `effects.feedback_lost`, `effects.sounds_dropped`, `effects.lights_dropped`, `effects.grid_truncated` | instance, compte | au plus une fois par instance et par seconde |
| `effects.budget_degraded` | instance, de, vers, raison | à chaque changement |
| `effects.offload_moved` | groupe, vers | à chaque bascule |
| `effects.asset_compiled` | asset, rapport court | à chaque compilation |
| `effects.cache_written`, `effects.bake_done` | travail, chemin | à la fin du travail |
| `effects.renderer_not_ready` | émetteur | une fois par chargement |

## Réglages

Règle : `10-tout-reglable.md`. « à mesurer » nomme le banc qui fixera le défaut (DEC-223). Portées :
moteur (M), projet (P), plateforme (Pl), scène (S), utilisateur (U), session (Se). Prise d'effet :
immédiat (I, à la frontière d'image), rechargement (R), build (B).

| Réglage | Type | Défaut, et d'où il vient | Bornes | Unité | Portée | Prise d'effet | Valeur par niveau de rendu |
|---------|------|--------------------------|--------|-------|--------|:---:|----------------------------|
| `effects.gpu_budget_permille` | entier | 150 ; à mesurer (`prep-budget-effets`) | 10 à 1 000 | ‰ de la période | P, Pl, Se | I | 100, 120, 150, 200, 300 (du plus bas au plus haut) |
| `frame.family.effects_sim.budget_permille` (défaut donné par ce module) | entier | 80 ; à mesurer (`prep-budget-effets`) | 10 à 1 000 | ‰ | P, Pl, Se | I | — |
| `effects.budget.decay_ms` | entier | 500 ; à mesurer | 0 à 10 000 | ms | P | I | — |
| `effects.budget.max_changes_per_image` | entier | 8 ; à mesurer | 1 à 256 | instances | P | I | — |
| `effects.budget.recover_ratio` | décimal | 0,85 ; à mesurer | 0,5 à 1 | — | P | I | — |
| `effects.budget.owner_weight` | décimal | 4 ; à mesurer | 1 à 100 | — | P | I | — |
| `effects.lod.up_delay_ms` | entier | 500 ; à mesurer | 0 à 10 000 | ms | P | I | — |
| `effects.lod.l1_birth_ratio` | décimal | 0,5 ; DEC-202 (« demi-débit ») | 0,05 à 1 | — | P, Pl | I | — |
| `effects.lod.screen_hysteresis_permille` | entier | 200 ; à mesurer | 0 à 1 000 | ‰ | P | I | — |
| `effects.memory.pool_mib` | entier ou `auto` | `auto` : 2 % de la mémoire de la carte, entre 64 et 1 024 ; règle lue sur le matériel | 16 à 16 384 | Mio | P, Pl | R (`reload(module)`) | `auto` ; un projet peut fixer par niveau |
| `effects.memory.tables_mib` | entier | 8 ; règle : somme des tables d'un projet de démonstration × 2, à mesurer | 1 à 256 | Mio | P | R | — |
| `effects.instances.max` | entier | 16 384 ; à mesurer (`bench/particules`, série « impacts ») | 64 à 1 048 576 | instances | P, Pl | R | 4 096, 8 192, 16 384, 16 384, 65 536 |
| `effects.spawn.max_records_per_image` | entier | 4 096 ; règle : `effects.instances.max` / 4 | 64 à 1 048 576 | fiches | P | R | — |
| `effects.asset.max_emitters` | entier | 16 ; à mesurer | 1 à 256 | émetteurs | P | R | — |
| `effects.curve.max_keys` | entier | 32 ; à mesurer (`prep-effets-pipelines`) | 2 à 256 | clés | P | R | — |
| `effects.expr.max_ops` | entier | 64 ; à mesurer | 8 à 1 024 | mots | P | R | — |
| `effects.kernels.hot_variants` | entier | 8 ; à mesurer (`prep-effets-pipelines`) | 0 à 64 | variantes | P, Pl | R | 0, 4, 8, 8, 16 |
| `effects.position.max_quantum_mm` | décimal | 2 ; à mesurer (`prep-particules-memoire`) | 0,01 à 50 | mm | P | R | — |
| `effects.position.requantize_permille` | entier | 125 ; à mesurer | 10 à 1 000 | ‰ | P | I | — |
| `effects.order` | choix `stable`, `fast` | `stable` ; à trancher par `prep-compactage-stable` (question 1) | — | — | P, Pl | R | — |
| `effects.teleport_distance_m` | décimal | 50 ; à mesurer | 0,1 à 10⁶ | m | P | I | — |
| `effects.inherit.max_speed_mps` | décimal | 100 ; à mesurer | 0 à 10⁵ | m/s | P | I | — |
| `effects.warmup.max_steps_per_image` | entier | 16 ; à mesurer | 1 à 1 024 | pas | P | I | — |
| `effects.bounds.margin_permille` | entier | 50 ; à mesurer | 0 à 1 000 | ‰ | P | I | — |
| `effects.cpu.tranches_per_task` | entier | 16 ; à mesurer (`cpu_slices_scale`) | 1 à 1 024 | tranches | M, Pl | I | — |
| `effects.offload.cpu_max_particles` | entier | 32 768 ; à mesurer (`prep-effets-cpu-gpu`) | 0 à 10⁷ | particules | P, Pl | I | — |
| `effects.offload.confirm_images` | entier | 30 ; à mesurer | 1 à 10 000 | images | P | I | — |
| `effects.events.default_capacity` | entier | 1 024 ; à mesurer | 16 à 1 048 576 | événements par pas | P | R | — |
| `effects.events.max_depth` | entier | 4 ; à mesurer | 1 à 16 | niveaux | P | R | — |
| `effects.feedback.default_capacity` | entier | 256 ; à mesurer | 0 à 65 536 | éléments par pas | P | R | — |
| `effects.audio.max_per_image` | entier | 32 ; à mesurer à l'écoute avec `020` | 0 à 1 024 | demandes | P, Pl | I | — |
| `effects.collision.max_colliders` | entier | 64 ; à mesurer | 0 à 4 096 | formes par vue | P | R | — |
| `effects.collision.max_bounces_per_step` | entier | 1 ; à mesurer | 1 à 4 | rebonds | P | I | — |
| `effects.collision.top_map_max_angle_deg` | décimal | 45 ; à mesurer | 0 à 90 | ° | P | I | — |
| `effects.collision.depth_plane_tolerance` | décimal | 3 ; à mesurer (`prep-collision-effets`) | 1 à 100 | texels projetés | P | I | — |
| `effects.collision.depth_march_steps` | entier | 4 ; à mesurer | 1 à 32 | lectures | P | I | 2, 4, 4, 6, 8 |
| `effects.collision.sdf_steps` | entier | 8 ; à mesurer | 1 à 64 | pas | P | I | — |
| `effects.ribbon.max_subdiv` | entier | 8 ; à mesurer (mire de ruban) | 1 à 64 | morceaux | P | I | 2, 4, 8, 8, 16 |
| `effects.ribbon.subdiv_angle_deg` | décimal | 10 ; à mesurer | 0,5 à 90 | ° | P | I | — |
| `effects.render.tiny_px` | décimal | 2 ; à mesurer (`prep-rendu-adaptatif`) | 0 à 8 | pixels | P, Pl | I | — |
| `effects.render.half_res_screens` | décimal | 1 ; à mesurer | 0,05 à 100 | écrans | P, Pl | I | 0,5, 1, 1, 2, ∞ |
| `effects.render.quarter_res_screens` | décimal | 8 ; à mesurer | 0,1 à 1 000 | écrans | P, Pl | I | 4, 8, 8, 16, ∞ |
| `effects.lighting.thick_samples` | entier | 1 ; à mesurer | 1 à 4 | points | P | I | 1, 1, 1, 2, 3 |
| `effects.lighting.rate_half_px` | décimal | 32 ; à mesurer (`prep-lumiere-particules-grille`) | 0 à 4 096 | pixels de côté | P | I | — |
| `effects.lighting.rate_quarter_px` | décimal | 8 ; à mesurer | 0 à 4 096 | pixels de côté | P | I | — |
| `effects.selfshadow.levels` | entier | 3 ; à mesurer | 0 à 6 | niveaux | P, Pl | R | 0, 2, 3, 3, 4 |
| `effects.selfshadow.dim` | entier | 64 ; à mesurer | 16 à 256 | cellules par côté | P, Pl | R | 32, 48, 64, 64, 128 |
| `effects.lights.max_individual` | entier | 128 ; à mesurer (`prep-lumieres-effets`) | 0 à 4 096 | lumières | P, Pl | I | 16, 64, 128, 256, 512 |
| `effects.lights.max_fused` | entier | 64 ; à mesurer | 0 à 4 096 | lumières | P, Pl | I | 16, 32, 64, 128, 256 |
| `effects.lights.max_radius_m` | décimal | 10 ; à mesurer | 0,01 à 1 000 | m | P | I | — |
| `effects.lights.fuse_cell_px` | décimal | 64 ; à mesurer | 4 à 1 024 | pixels | P | I | — |
| `effects.decals.max_transient` | entier | 2 048 ; à mesurer (B9 de `015`) | 0 à 65 536 | décalcomanies | P, Pl | R | 256, 1 024, 2 048, 4 096, 8 192 |
| `transparency.extinction.tile_px` | entier | 8 ; à mesurer (`prep-oit-particules`) ; point de départ : la grille de 320 × 180 à 1440p des diapositives d'Activision (`010` §22.1), soit 8 pixels | 4 à 32 | pixels | P, Pl | R | 16, 8, 8, 8, 4 |
| `transparency.extinction.slices` | entier | 32 ; à mesurer | 8 à 128 | tranches | P, Pl | R | 16, 24, 32, 32, 64 |
| `transparency.extinction.epsilon` | décimal | 1/255 ; règle : un pas de couleur 8 bits | 10⁻⁶ à 0,1 | — | P | I | — |
| `transparency.extinction.max_tiles_per_particle` | entier | 64 ; à mesurer (`prep-oit-particules`) | 1 à 4 096 | tuiles | P, Pl | I | — |
| `transparency.extinction.fixed_point_scale` | entier | 2²⁰ par unité d'épaisseur optique ; à mesurer (débordement contre précision) | 2¹² à 2²⁴ | — | P | R | — |
| `transparency.extinction.color` | booléen | faux ; à mesurer (FLIP-image) | — | — | P, Pl | R | faux, faux, vrai, vrai, vrai |
| `effects.grid.levels` | entier | 3 ; source Vaporwave (`009` §18.1) | 1 à 6 | niveaux | P, Pl | R | 2, 3, 3, 3, 4 |
| `effects.grid.dim` | 3 entiers | 64, 64, 32 ; source Vaporwave | 16 à 512 | cellules | P, Pl | R | 32³, 48×48×24, 64×64×32, 96×96×48, 128×128×64 |
| `effects.grid.coarse_rate_halving` | booléen | vrai ; à mesurer | — | — | P | I | — |
| `effects.grid.blend_cells` | entier | 4 ; à mesurer | 0 à 16 | cellules | P | I | — |
| `effects.grid.pressure_cycles` | entier | 2 ; à mesurer | 1 à 16 | cycles | P, Pl | I | 1, 1, 2, 2, 4 |
| `effects.grid.virtual_cells` | entier | 1 024 ; règle : coordonnées de brique sur 10 bits × 8 cellules | 64 à 8 192 | cellules par axe | P | R | — |
| `effects.grid.brick_pool` | entier | 4 096 ; à mesurer (`prep-fumee-clipmap-briques`) | 64 à 1 048 576 | briques | P, Pl | R | 1 024, 2 048, 4 096, 8 192, 32 768 |
| `effects.grid.active_epsilon` | décimal | 10⁻³ ; à mesurer | 0 à 1 | densité | P | I | — |
| `effects.grid.march_step_cells` | décimal | 1 ; à mesurer | 0,25 à 4 | cellules | P, Pl | I | 2, 1,5, 1, 1, 0,5 |
| `effects.grid.march_epsilon` | décimal | 1/255 ; règle | 10⁻⁶ à 0,1 | — | P | I | — |
| `effects.grid.light_share_thresholds` | 2 décimaux | 0,5 ; 0,15 ; à mesurer (source Smolder) | 0 à 1 | transmittance | P | I | — |
| `effects.grid.cpu_dim` | entier | 32 ; à mesurer | 8 à 128 | cellules par côté | P, Pl | R | — |
| `effects.fluid.fixed_point_scale` | entier | 2¹⁶ ; à mesurer (`prep-mpm-virgule-fixe`) | 2⁸ à 2²⁴ | — | P | R | — |
| `effects.fluid.substeps` | entier | 2 ; source WebGPU-Ocean (`003` §3.7) | 1 à 32 | sous-pas | P, Pl | I | — |
| `effects.fluid.max_particles` | entier | 131 072 ; à mesurer (`prep-fluide-mpm`) | 1 024 à 10⁷ | particules | P, Pl | R | — |
| `effects.fluid.cpu_max_particles` | entier | 16 384 ; à mesurer | 0 à 10⁶ | particules | P, Pl | R | — |
| `effects.cache.keyframe_interval` | entier | 16 ; à mesurer (`prep-cache-volume`) | 1 à 1 024 | images | P | R (à la capture) | — |
| `effects.cache.ring_frames` | entier | 4 ; à mesurer | 2 à 64 | images | P | R | — |
| `effects.bake.frames` | entier | 64 ; à mesurer (`prep-flipbook-mouvement`) | 1 à 1 024 | images | P | I (à la cuisson) | — |
| `effects.bake.frame_px` | entier | 256 ; à mesurer | 16 à 4 096 | pixels | P | I | — |
| `effects.bake.rate_hz` | décimal | 30 ; à mesurer | 1 à 240 | images/s | P | I | — |
| `effects.test.cpu_gpu_ulps` | entier | 4 ; à mesurer (`cpu_gpu_same_within_ulps`) ; marque « développement seulement » | 0 à 1 024 | ulps par pas | M | I | — |

**Niveaux de rendu.** Les cinq colonnes de la dernière colonne suivent l'ordre des niveaux de
`niveaux-de-rendu.md`, du plus bas au plus haut ; leurs noms sont ceux de ce design-là. Toutes les
valeurs par niveau sont **à mesurer** par `bench/particules` à chaque niveau.

**Ce que ce design ne déclare pas**, parce qu'un autre le tient : `frame.effects.rate_hz`,
`frame.effects.max_steps_per_image`, `frame.effects.follow_game_pause`, `frame.effects.cancel_fade_ms`,
`frame.effects.late_max_ms` (`frame`) ; `offload.*` (`010`) ; `transparency.method` (`024`).

### Constantes gardées en dur

| Constante | Valeur | Raison |
|-----------|--------|--------|
| `PAGE_PLACES` (places par page, tranche) | 64 | invariant de structure : un masque de mort de 64 bits par tranche (§3.17) ; la largeur d'onde, elle, est lue |
| `EXPR_STACK_DEPTH` | 8 | invariant de structure : profondeur de pile du jeu d'instructions, dont dépendent les registres du noyau |
| `EFFECT_FORMAT_VERSION`, `EFFECT_CACHE_VERSION` | 1, 1 | identifiants de format |
| `QUANT16_MAX` | 65 535 | largeur d'un `unorm16` |
| pesanteur normale | 9,80665 m/s² | constante physique (CGPM, 1901), utilisée seulement sans module physique |
| `EVENT_BYTES`, `FEEDBACK_BYTES`, `SPAWN_RECORD_BYTES`, `INSTANCE_RECORD_BYTES`, `INSTANCE_STATE_BYTES` | 16, 32, 48, 64, 32 | invariants de format, générés depuis `effects_records.slang` |
| `K_THIN` | rang de tirage réservé | invariant de format du tirage (§3.47) |
| tables du corps noir | calculées au chargement | aucune valeur à la main ; les fonctions colorimétriques CIE 1931 sont une norme |

## 10. Stack et dépendances

### 10.1 Ce que ce design prend, et à qui

Aucune dépendance tierce neuve dans le moteur. Tout ce qui sert est déjà dans `[workspace.dependencies]`
ou chez un voisin.

| Besoin | Pris chez | Version lue dans `Cargo.toml` le 2026-12-18 | Licence |
|--------|-----------|---------------------------------------------|---------|
| maths, SIMD | `t3dd_math` (sur `glam`, `wide`) | `glam` 0.34.3, `wide` 1.7.1 | MIT OU Apache-2.0 ; Zlib OU Apache-2.0 OU MIT |
| conversions `f16` ↔ `f32` | `t3dd_math` (demande R-PTC-6 (b) : deux fonctions, arrondi au plus proche pair, écrites chez nous) | — | — |
| tirage Philox | `t3dd_math::draw` | — | — |
| formats lus sans désérialisation | `rkyv` (par `018`) | 0.8 | MIT |
| types de la carte générés | `bytemuck` | 1.24.0 | MIT OU Apache-2.0 OU Zlib |
| empreintes | `blake3` | 1.8.7 | CC0-1.0 OU Apache-2.0 OU Apache-2.0 avec exception LLVM |
| décompression des caches | décodeur zstd choisi par le banc de `017` (DEC-329, DEC-336) | celui de `017` | celui de `017` |
| shaders | Slang, par `013` | celui de `013` | celui de `013` |

**Lecteur de VDB** (importeur seulement, jamais lié au moteur ni au jeu) : à choisir au lot
`particules-caches` entre deux crates en Rust relevées par `009` §20 :

| Besoin du moteur (et le chantier où il arrive) | `vdb` 0.1.0 | `openvdb-rs` | Si cela manque : ce que coûte de le compléter |
|-----------------------------------------------|-------------|--------------|-----------------------------------------------|
| lire des grilles de densité, température, vitesse de fichiers d'EmberGen et de Houdini (P6) | annoncé (lecture et écriture, couche NanoVDB) | annoncé (octets identiques à la référence selon l'auteur) | écrire un lecteur des seules grilles flottantes : environ 2 000 lignes, **à estimer** au lot |
| licence de toute la chaîne | MIT (page) ; chaîne **à lire** | Apache-2.0 (page) ; chaîne **à lire** | — |
| maturité, maintenance | publié il y a environ deux mois au 2026-12-18 (`009` §20) ; **non vérifiée** | annoncée le 2026-11-23 ; **non vérifiée** | — |

Règle de choix (DEC-102) : celle qui lit juste les fichiers d'essai, à licence admise sur toute la chaîne,
la plus rapide au banc `prep-cache-volume` (temps d'import). `nanovdb-rs` est refusé (MPL-2.0, DEC-061).

**Licences contrôlées sur toute la chaîne** (DEC-061) : seules les dépendances déjà admises du dépôt sont
tirées ; la chaîne du lecteur de VDB sera lue par `cargo deny` au lot qui l'ajoute.

| Dépendance | Version | Options activées | Licence | Licences tirées par sa chaîne | Verdict |
|------------|---------|------------------|---------|-------------------------------|---------|
| aucune neuve dans le moteur | — | — | — | — | — |
| lecteur de VDB (importeur) | à choisir | lecture seule | MIT ou Apache-2.0 | **à lire** par `cargo deny` au lot `particules-caches` | admise si la chaîne passe ; sinon demande au mainteneur |

### 10.2 Frontières non Rust

**Aucune dans le moteur.** Les appels à la carte passent par `t3dd_gpu` et ses crates-frontière
existantes (`010`). Les shaders sont en Slang (règle de la stack).

**Une seule demande conditionnelle, dans l'importeur** : si aucun lecteur de VDB en Rust ne lit juste
(§10.1), la bibliothèque OpenVDB (C++, Apache-2.0 depuis la version 12.0, `009` §20) entre par un pont
natif dans le processus d'import, comme DEC-332 l'admet pour les encodeurs.

| Crate-frontière demandée | Bibliothèque enveloppée | Recherche sur le web d'une solution sans `unsafe` (sources, date) | Pourquoi aucune piste trouvée ne convient | Appels enveloppés |
|--------------------------|-------------------------|---------------------------------------------------------------------|--------------------------------------------|-------------------|
| `t3dd_openvdb_bridge` (couche 5, liée par l'importeur seul) — **seulement si** les deux lecteurs en Rust échouent à l'essai de fidélité | OpenVDB 12 (C++) | crates.io et dépôts lus par l'étude le 2026-12-18 (`009` §20) : `vdb` 0.1.0 (MIT), `openvdb-rs` (Apache-2.0), `nanovdb-rs` (MPL-2.0, refusé) ; Smolder (SIGGRAPH 2026, lien en tête) confirme l'usage d'OpenVDB à l'import et d'un format propre à l'exécution | à établir au lot : la demande n'existe que si l'essai de fidélité échoue ; le dossier d'`unsafe` (DEC-083, DEC-086) sera alors écrit dans ce texte, à cette place | ouvrir un fichier, lister les grilles, lire les feuilles d'une grille flottante ; rien d'autre |

Les bibliothèques tierces à `unsafe` interne que ce design emploie sont celles du dépôt (`rkyv`,
`bytemuck`, `blake3`, `wide`), déjà citées par les designs qui les ont admises.

### 10.3 Brevets et autres voies

DEC-332 : jamais une technique brevetée ; une autre voie, dite par brevet. DEC-199 : le conseil lit ces
brevets avant P3. Revendications lues : `008` §14 (2026-12-18).

| Brevet | Ce qu'il revendique (`008` §14.1) | Ce que ce design pourrait toucher | Notre voie | Section |
|--------|-----------------------------------|-----------------------------------|------------|---------|
| US 9,940,689 (NVIDIA) | processeur qui prédit les briques d'une image future ; table virtuelle de ressources en tuiles | grille creuse | briques décidées par la carte au pas courant, dans une table de hachage logicielle | §3.39 |
| US 10,580,198 (NVIDIA) | briques triées en seaux de profondeur, rendues seau par seau, écart au seuil de transmittance | rendu de volume, transparence | une seule marche ; arrêt par une profondeur calculée avant le dessin | §3.30, §3.41 |
| US 12,651,098 et US 2026/0397691 (NVIDIA) | particules sur arbre creux de briques ; sous-cellules taillées selon le processeur | fluides MPM | grille plate de blocs par hachage, aucun arbre, aucune sous-cellule taillée au matériel | §3.43 |
| US 12,064,688 (Activision) | subdivision hiérarchique de la vue pour les décalques | décalques d'impact | grille à un niveau de `015` | §3.36 |
| US 9,646,412 (Dassault) | k fragments les plus proches par pixel, triés | transparence | aucune liste de fragments | §3.30 |
| US 2010/0188416 (demande) | pointillé selon l'opacité | transparence | aucun pointillé | §3.30 |
| US 7,692,647 (Microsoft) | pluie construite d'images de vraie pluie | pluie | particules et couches | §3.27 |
| US 6,989,840 (NVIDIA, expiré vers 2021 selon `008`) | pelage de profondeur | — | non employé | — |
| AVBOIT (Activision) | aucun brevet trouvé (**pas une preuve**) | transparence | voie à nous, au conseil | §3.30 |
| US 11,534,688 (Take-Two, DEC-334) | traces hors de la vue | traces au sol | aucune trace écrite ici | §3.27 |

Ce design demande que ces voies soient relues par le conseil avec la liste de DEC-199 (question à
l'agent qui conduit, §13.3).

## 12. Plan de tests et de mesures

### 12.1 Critères du chantier

| Critère | Comment il est mesuré | Banc ou test | Seuil |
|---------|-----------------------|--------------|-------|
| C-2 | allocateur qui compte, une image chaude d'effets (spawn, simulation carte et processeur, lecture des retours) | `effects_step_allocates_nothing`, `cpu_step_allocates_nothing`, `effects_spawn_allocates_nothing` | 0 |
| C-3 | compteur de compilations de pipeline après le chargement, en ouvrant 100 effets neufs pendant le jeu | `new_effect_adds_no_pipeline` | 0 |
| C-5 | scène de 1 000 instances en pause, caméra fixe, 600 images | `still_effect_submits_nothing` ; `bench/particules` série « repos » | aucune passe de ce design soumise ; temps processeur de la famille sous 5 µs par image |
| C-6 | régularité du temps d'image sous la scène d'effets chargée | `bench/particules` série « charge » | écart-type < 0,5 ms ; 1 % lent ≥ 90 % de la moyenne |
| C-8 | parité des commandes | essai de parité du dépôt | 100 % |
| C-9 | couverture des réglages | essai des réglages du dépôt | 100 % |
| C-10 | scène d'effets reproduite dans Unreal (fumée, étincelles, pluie, 10⁶ particules, 1 000 émetteurs) | `bench/cmp-effets` | plancher : plus d'images par seconde qu'Unreal ; cible : le double |
| C-11 | même scène, image de référence hors temps réel | `bench/cmp-effets` (FLIP-image) | écart plus faible qu'Unreal |
| Coût par particule (brief) | temps carte et processeur, simulation et rendu séparés, de 10⁴ à 10⁷ particules et de 1 à 10⁴ émetteurs, par niveau de rendu | `bench/particules` | publié ; émetteur immobile ou invisible à coût nul |

### 12.2 Les bancs préparatoires et leurs questions

Ils viennent des études (`002` §8, `009` §21, `010` §28) ; ce design les reprend et dit ce que chacun
tranche. Un banc préparatoire ne touche que des appels de plateforme ou des bibliothèques tierces quand il
précède la porte (règle « Mesurer avant la porte ») ; les autres se jouent sur le code des lots.

| Banc | Ce qu'il tranche | Mesures | Règle de décision |
|------|------------------|---------|-------------------|
| `prep-particules-gpu` | le coût du pas (6 à 7 lancements) de 10⁴ à 10⁷ particules, 1 et 1 000 émetteurs | ms par famille | publie ; sert de base à `bench/particules` |
| `prep-compactage-stable` | `effects.order` (question 1) | ms, identité d'une exécution à l'autre | DEC-130 : l'atomique ne devient défaut en jeu que s'il gagne au-delà du bruit |
| `prep-tri-gpu-apple` | forme du tri demandé (§3.31) | ms, clés par seconde, barrières | le plus rapide sans attente active |
| `prep-particules-memoire` | `effects.position.max_quantum_mm`, arrondi stochastique | octets par particule, ms, erreur de position, FLIP-image | le plus grand pas dont l'erreur FLIP-image reste sous le seuil publié de la mire |
| `prep-effets-pipelines` | `effects.kernels.hot_variants`, coût de l'interprète | pipelines, Mo, s de compilation, ms par image | cible ≤ 48 pipelines, ≤ 8 Mo, ≤ 2 s ; une variante chaude n'est gardée que si elle gagne |
| `prep-oit-particules` | défauts de `transparency.extinction.*` ; grille contre WBOIT contre tri exact | ms, Mo, FLIP-image sur une nappe de fumée | la méthode par défaut est celle qui donne la plus petite erreur à coût ≤ celui de WBOIT + 0,5 ms à 1440p ; sinon WBOIT |
| `prep-rendu-adaptatif` | seuils des chemins B et C | ms, surdessin, FLIP-image | seuils au coude de la courbe coût contre erreur |
| `prep-collision-effets` | défauts de `effects.collision.*` | ms, part `Unknown`, erreur de position | défauts au coude |
| `prep-lumiere-particules-grille` | cadence d'éclairage, auto-ombrage | ms, bruit, erreur contre une marche de rayon | idem |
| `prep-lumieres-effets` | `effects.lights.*` | ms, erreur contre toutes les lumières individuelles | idem |
| `prep-fumee-clipmap-briques` | voies A, B, C, défauts de `effects.grid.*` | ms par pas, octets par cellule active, qualité | A par défaut ; B gardée pour les panaches où elle gagne |
| `prep-flipbook-mouvement` | défauts de `effects.bake.*` | FLIP-image, mémoire, coût du mélange | idem |
| `prep-fluide-mpm`, `prep-mpm-virgule-fixe` | défauts de `effects.fluid.*` ; virgule fixe | particules par ms ; écart entre cartes | la virgule fixe est gardée si son erreur reste sous la tolérance publiée |
| `prep-cache-volume` | format, `effects.cache.keyframe_interval`, lecteur de VDB | taux, ms de décodage, FLIP-image | taux ≥ 12 (DEC-341) |
| `prep-meteo` | pluie proche en particules contre couches seules | ms, mémoire, qualité | — |
| `prep-effets-determinisme` | identité entre deux exécutions et deux cartes | écart FLIP-image, temps de saut | nul sur une machine ; borne publiée entre cartes |
| `prep-budget-effets` | budgets et constantes du régulateur | stabilité du temps d'image, bascules par seconde | C-6 tenu avec le moins de bascules |
| `prep-effets-cpu-gpu` | critère de bascule (§3.20) | ms des deux côtés, transfert | seuils au point d'égalité mesuré |

Tous les bancs publient la machine, la commande et le commit, et ne valent que pour leur plateforme
(DEC-148). Ce que la machine de mesure ne lance pas (Vulkan, D3D12, consoles) est écrit et marqué
« conçu sans être mesuré ».

### 12.3 Essais unitaires et d'intégration (au-delà de ceux des parties 014 à 018)

| Essai | Lot |
|-------|-----|
| `compile_same_bytes_anywhere` (arm64, x86-64) | `particules-langage` |
| `malformed_range_refused_by_name`, `curve_keys_unsorted_refused`, `expression_program_is_bounded` | `particules-langage` |
| `stateless_and_stateful_same_author_model` (un effet change de mode en ajoutant un module) | `particules-langage` |
| `gpu_draw_matches_cpu_draw` (Philox, 10⁴ clés) | `particules-noyaux-simulation` |
| `cpu_gpu_same_within_ulps` | `particules-processeur` |
| `hot_and_generic_same_bits` | `particules-noyaux-simulation` |
| `capacity_is_known_before_first_step` | `particules-instances-et-horloge` |
| `count_lag_is_bounded_and_shown` | `particules-instances-et-horloge` |
| `skip_leaves_no_stale_particle`, `skip_counts_births_as_steps`, `teleport_lends_no_speed`, `burst_spreads_along_path` | `particules-instances-et-horloge` |
| `particle_far_from_origin_moves_right` | `particules-noyaux-simulation` |
| `film_run_twice_same_bits`, `server_build_has_no_effects` | `particules-instances-et-horloge` |
| `effect_drawn_twice_reads_its_own_words`, `ribbon_reference_image`, `smoke_same_look_camera_moving_or_still` | `particules-rendu` |
| `extinction_order_independent`, `extinction_matches_sorted_reference` (tolérance FLIP-image publiée) | `particules-transparence-extinction` |
| `particle_lights_draw_nothing`, `particle_decals_draw_nothing` | `particules-lumiere` |
| `absent_module_costs_nothing`, `effects_off_holds_no_gpu_memory` | `particules-instances-et-horloge` |
| `export_report_lists_every_loss` | `particules-export-web` |

**Exemple exécutable** : `examples/p6-effets` (lot `particules-exemple`) : une scène avec feu, fumée,
étincelles d'impact, pluie proche et éclair, pilotée par les commandes `effects.*` depuis le terminal ;
une option ouvre la comparaison avec et sans le module `effects_grid`.

**Module au choix** (DEC-101) : `absent_module_costs_nothing` prouve qu'un projet sans `effects` ne
déclare ni système, ni passe, ni mémoire ; `bench/particules` publie la taille du jeu livré avec et sans
les modules `effects`, `effects_render`, `effects_grid`, `effects_fluid`.

## 13. Écarts, risques, questions ouvertes

### 13.1 Écarts au brief et aux règles

| Écart | Coût | Raison |
|-------|------|--------|
| Crates `t3dd_effects*` au lieu de `t3dd_particles` (brief, ligne `particules.md`) | sept crates au lieu d'une | le socle réserve déjà les modules `effects`, `effects_render`, `effects_tools` et le domaine `effects` (`core` §3.16 point 3) ; question 3 |
| Décalques sur personnages en espace UV (T-EFX-17) hors de ce design | un design de plus le porte | il demande les positions avant peau et un rendu-cible par personnage : c'est le travail de `019-animation` (R-PTC-9) ; question 5 |
| Effets d'écran (T-EFX-22) hors de ce design | — | ce sont des passes sur l'image finale ; `024` tient l'image finale (R-PTC-2 (f)) |
| Exemple du chantier | — | le brief nomme un exemple commun au chantier ; ce design livre `examples/p6-effets` et donne ses effets à la scène de l'exemple commun |
| Temps perdu au-delà de `frame.effects.max_steps_per_image` (4 pas) | un effet avec état ralentit après une image de plus de 66 ms à 60 Hz | réglage de `frame`, dit par `frame.status` ; un effet sans état ne perd rien (§3.16) |
| Champ de distance de la scène sans propriétaire | la source 2 de la collision reste bloquée | question 2 |
| Rayons sur les effets | la source 5 reste bloquée jusqu'à P10 | T-EFX-30 |

### 13.2 Risques

| Risque | Moyen de le lever |
|--------|-------------------|
| L'interprète par famille est plus lent qu'un noyau compilé par effet | variantes chaudes (§3.10), mesurées ; `prep-effets-pipelines` publie le rapport |
| La grille d'extinction rend mal les nappes très denses et fines (ordre perdu dans une tranche) | bornes par tuile ; tranches à 64 aux hauts niveaux ; erreur FLIP-image publiée ; repli WBOIT |
| La position en 16 bits laisse voir des marches | arrondi stochastique ; seuil de bascule en `Wide` ; mire de précision |
| Le compilateur de Metal contracte des produits malgré `precise` | essai `cpu_gpu_same_within_ulps` sur la machine de mesure ; si l'écart dépasse la tolérance, la tolérance est publiée par plateforme et le film garde une seule cible |
| Les demi-flottants en calcul manquent sur un appareil Vulkan | disposition `Wide`, dite (§3.5) |
| La table de hachage des briques sature sous un grand panache | taille `2 × pool`, compte des sondes publié ; voie A par défaut |
| Le régulateur oscille | bande `recover_ratio`, délai `up_delay_ms`, essai `budget_never_oscillates` |
| Le retard des comptes est long sur une carte séparée | le majorant analytique tient la réserve ; la culture se fait sur la carte sans retard ; `L` publié |
| `027` n'a pas encore de design : le format des éclats peut changer | le format est fixé ici (§3.26) ; un essai de contrat avec un producteur témoin le tient |
| Le conseil en brevets juge autrement une voie | chaque voie a son repli (WBOIT, grilles emboîtées seules, grille dense) |
| Le lecteur de VDB en Rust n'est pas fidèle | essai de fidélité, puis pont natif dans l'importeur seulement (§10.2) |

### 13.3 Demandes aux autres designs

Chaque demande est une précision à écrire dans le texte du design visé, sur la branche de son lot
(DEC-322) ; aucune ne retire une promesse.

| Id | Design | Demande | Pourquoi |
|----|--------|---------|----------|
| R-PTC-1 | `014-rendu-de-la-scene` | (a) une **source d'instances extérieures** pour le tramage de la visibilité : un tampon de fiches d'instance et un compte écrits par la carte, éliminés et tramés avec la scène ; (b) dire que la section `Scene` accepte les crochets d'autres modules (déclarés une fois par sortie) ; (c) le fait `effects_version` entre dans l'interrupteur de vue comme les faits de `015` et `024` | maillages opaques de particules éclairés et ombrés comme toute surface ; simulation hors des vues ; coût nul à l'arrêt |
| R-PTC-2 | `024-ombres-ciel-et-image` | (a) une place `extinction_grid` dans la liste des méthodes de `transparency` ; le code est écrit par notre lot en fichiers neufs ; (b) une entrée de densité des effets dans l'injection du volume de cases ; (c) la copie de la couleur de scène lisible par la distorsion des effets ; (d) `wind_at`, `wetness_at`, la carte du dessus et l'intensité de pluie lisibles en calcul (Slang) et en Rust ; (e) la vitesse de la couche transparente écrite par tout contributeur ; (f) les effets d'écran de T-EFX-22 à l'image finale ; (g) faire relire par le conseil le chemin « mémoire de tuile exacte » à couches au regard de US 9,646,412 (`010` §22.5) | une seule transparence, un seul volume, une seule copie ; aucune fonction écrite deux fois |
| R-PTC-3 | `015-eclairage-et-matieres` | (a) une plage passagère de la table des lumières, écrite par la carte, avec son compte ; (b) même chose pour la table des décalcomanies ; (c) une entrée de `lighting.slang` qui évalue la lumière en un point du monde depuis un calcul (sans pixel) | lumières et décalques d'effets sans objet de scène ; éclairage par particule |
| R-PTC-5 | `010-carte-graphique` | (a) dans `t3dd_gpu_kernels`, une somme préfixe **sans attente active** entre groupes (une passe à repli, SPAA 2025, ou « réduire puis sommer »), segmentée ; (b) dire que le tri par base stable se fait sans attente active | portabilité sur Apple, Mali, Adreno, web (`009` §16.2) |
| R-PTC-6 | `core` | (a) réserver les sous-modules `effects_grid` et `effects_fluid` ; (b) les conversions `f16` ↔ `f32` dans `t3dd_math` | noms de modules du socle ; une seule écriture des conversions |
| R-PTC-7 | `027-physique` (design à écrire) | produire l'événement `physics.fracture` au format du §3.26 ; donner la gravité du monde en lecture | éclats consommés sans autorité (DEC-174) |
| R-PTC-8 | `018-registre-et-preparation-des-assets` | enregistrer les types `effect`, `effect_scaling`, `effect_cache` et les métadonnées de planche ; importer `.particles.json` de Trillion3D et VDB dans l'importeur | contrat par type |
| R-PTC-9 | `019-animation` (design à écrire) | porter T-EFX-17 (décalques en espace UV) ; offrir l'échantillonnage d'un point de la peau (position, normale) en calcul | naissances sur maillage animé ; impacts sur personnages |
| R-PTC-10 | `020-audio` (design à écrire) | une demande de sons nommés **par lot**, dans l'ordre donné ; la mesure d'écoute de `effects.audio.max_per_image` | sons d'effets ordonnés (EX-26) |
| R-PTC-11 | `niveaux-de-rendu.md` | reprendre les valeurs par niveau de la partie 019 | une table unique des niveaux |
| R-PTC-12 | `export-web.md` (P8) | accueillir la correspondance des effets écrite par notre lot en fichiers neufs de `t3dd_export_web` | T3D-7, T3D-8 |

Il n'y a pas de R-PTC-4 : `032` ne demande rien de plus à ce design (la réactivité est tirée de la couche
transparente, `032` §3.24).

### 13.4 Questions pour le mainteneur

1. **Q — L'ordre des particules : stable partout, ou rapide en jeu si le banc le montre ?**
   A (recommandé) : stable par défaut ; l'ordre rapide (ajout atomique) seulement en jeu, et seulement s'il
   gagne au-delà du bruit (DEC-130) ; le film reste stable. B : stable toujours, même plus lent.
2. **Q — Qui construit le champ de distance de la scène que la collision des effets lit ?**
   A (recommandé) : le design de l'éclairage global (P10, `022`), qui en a besoin aussi ; d'ici là, formes,
   carte du dessus et profondeur. B : ce design écrit un petit champ local autour du joueur dès P6.
3. **Q — Les crates s'appellent `t3dd_effects*` (noms réservés du socle) au lieu de `t3dd_particles` ?**
   A (recommandé) : oui, un seul vocabulaire avec le socle. B : garder `t3dd_particles` et renommer les
   modules réservés.
4. **Q — Position quantifiée en 16 bits par défaut (36 octets), bascule en 32 bits au-delà de 2 mm de pas ?**
   A (recommandé) : oui, 3,5 à 5 fois moins de mémoire qu'Unreal, seuil mesuré. B : 32 bits partout
   (44 octets), plus simple.
5. **Q — Les décalques sur personnages en espace UV (T-EFX-17) vont-ils au design de l'animation ?**
   A (recommandé) : oui, il tient les positions avant peau. B : dans ce design.

### 13.5 Ce qui n'a pas pu être vérifié

- Le respect de `precise` par le compilateur de Metal (produits non fusionnés) : essai au lot.
- La requête d'intersection en ligne de Metal (famille exigée) : notée « à vérifier » au §3.5.
- La page de Persson sur le découpage des sprites (2009) : citée de mémoire, à relire au lot.
- La référence MacCormack (Selle et al., 2008) : citée de mémoire, à relire au lot de la grille.
- Le statut de brevet d'AVBOIT et de l'occlusion volumétrique de SEED : recherches sans résultat.
- La maturité et la chaîne de licences de `vdb` et `openvdb-rs`.
- Tous les chiffres de coût de ce design sont des calculs ou des sources tierces ; aucun n'est une mesure
  du moteur.

## 14. Découpage en lots

Chaque lot vit dans son arbre de travail, sur sa branche (DEC-062). Deux lots ne possèdent jamais le même
fichier. `E/` abrège `crates/t3dd_effects/`, `R/` `crates/t3dd_effects_render/`, `L/`
`crates/t3dd_effects_lang/`, `G/` `crates/t3dd_effects_grid/`, `F/` `crates/t3dd_effects_fluid/`, `C/`
`crates/t3dd_effects_cache/`, `T/` `crates/t3dd_effects_tools/`. Chaque lot qui écrit un algorithme
refait sa recherche de l'état de l'art (DEC-313) et l'écrit dans son rapport.

**Les coutures** : un lot n'écrit dans un fichier d'un autre lot que les **lignes nommées** ci-dessous.

| Couture | Fichier (possédé par) | Ce qu'un lot y ajoute |
|---------|-----------------------|-----------------------|
| modules des crates | `*/src/lib.rs` (`particules-crates`) | la ligne `mod` de ses modules |
| réglages, commandes | `E/src/settings/mod.rs`, `E/src/commands/mod.rs` (`particules-instances-et-horloge`) | la ligne `mod` ; ses réglages et commandes dans ses fichiers |
| formats de la carte | `E/shaders/effects_records.slang` (`particules-noyaux-simulation`) | ses champs nommés au §4.6 seulement |
| familles de modules | `L/src/modules/mod.rs` (`particules-langage`) | une ligne par genre de module ajouté |
| recettes de shaders | `E/shaders/manifest.toml`, `R/shaders/manifest.toml` | ses entrées |
| crochets de section | `R/src/hooks.rs` (`particules-rendu`) | une ligne d'appel par passe ajoutée à une section |
| manuel | `docs/help/en/effects/*.md` | sa page, sous son titre |

### 14.1 Les lots

| Lot | Contenu | Fichiers possédés | Lignes partagées (fichier d'un autre, lignes nommées) | Dépend de | Critère de fin |
|-----|---------|-------------------|--------------------------------------------------------|-----------|----------------|
| `particules-crates` | les sept coquilles ; manifestes (`[package.metadata.t3dd]` vers ce design) ; modules déclarés vides | `crates/t3dd_effects*/Cargo.toml`, `*/src/lib.rs` | `tools/crates.tsv` (sept lignes) ; `Cargo.toml` racine (membres) ; `docs/regles/16-decoupage-en-crates.md` régénéré par la commande | design validé ; R-PTC-6 (a) | `tools/check.sh` ; `dev.crate_graph.check` (couches sans cycle) |
| `particules-langage` | modèle d'auteur, validation, compilation en tables, jeu d'instructions, fonctions approchées, interprète de référence | `L/**` | — | `particules-crates` | essais de §12.3 du lot ; `compile_same_bytes_anywhere` |
| `particules-noyaux-simulation` | formats de la carte ; noyaux `effects_spawn`, `effects_update`, `effects_compact`, `effects_events`, `effects_requantize` ; Philox en Slang ; passes de `Scene` et d'`Atmosphere` | `E/shaders/**`, `E/src/gpu/**` | `E/shaders/manifest.toml` (le lot le crée) | `particules-langage` ; `noyaux-L1` (`010`) ; R-PTC-5 | `gpu_draw_matches_cpu_draw`, `hot_and_generic_same_bits`, `prep-particules-gpu` lancé |
| `particules-processeur` | tranches, tâches, version processeur, envoi des tranches écrites | `E/src/cpu/**` | — | `particules-langage` | `cpu_gpu_same_within_ulps`, `cpu_slices_scale`, `cpu_step_allocates_nothing` |
| `particules-instances-et-horloge` | module `effects` : instances, réserve et pages, naissances, horloge, comptes et bornes, registre des clés, commandes et réglages de base, événements de module | `E/src/{module,instances,pool,spawn,bounds,ledger,status}.rs`, `E/src/settings/**`, `E/src/commands/**`, `E/tests/**` | — | `particules-noyaux-simulation` | `capacity_is_known_before_first_step`, `count_lag_is_bounded_and_shown`, `film_run_twice_same_bits`, `absent_module_costs_nothing`, C-2 |
| `particules-collision` | contrat, cinq sources, `EffectCollider`, forces du monde (`wind`, `wetness_modulate`) | `E/src/collision/**`, `E/shaders/collision/**` | `E/shaders/manifest.toml` (ses entrées) | `particules-instances-et-horloge` ; R-PTC-2 (d) | essais du §3.27 ter (collision) ; `prep-collision-effets` |
| `particules-evenements-et-retours` | listes d'événements, gestionnaires, retours, sons, éclats | `E/src/events/**`, `E/src/feedback/**`, `E/shaders/events/**` | idem | `particules-instances-et-horloge` ; R-PTC-7, R-PTC-10 pour l'essai de contrat | essais du §3.27 ter (événements, retours, sons, éclats) |
| `particules-rendu` | module `effects_render` : rendeurs, rubans, culture, chemins A B C, mouvement, distorsion, vues de diagnostic, fait de vue | `R/**` sauf `R/src/lighting/**` | `R/shaders/manifest.toml` (le lot le crée) | `particules-instances-et-horloge` ; R-PTC-1 | `ribbon_reference_image`, `effect_drawn_twice_reads_its_own_words`, `smoke_same_look_camera_moving_or_still`, `prep-rendu-adaptatif` |
| `particules-transparence-extinction` | méthode `extinction_grid` et ses réglages | `crates/t3dd_transparency/src/extinction/**`, `crates/t3dd_transparency/shaders/extinction/**` | le fichier de la liste des méthodes de `024`, nommé à son départ (une ligne : la variante) ; son manifeste de recettes (ses entrées) | lot de `024` qui crée `t3dd_transparency` ; R-PTC-2 (a) | `extinction_order_independent`, `extinction_matches_sorted_reference`, `prep-oit-particules` |
| `particules-lumiere` | éclairage par particule, auto-ombrage, lumières et décalques passagers, fusion | `R/src/lighting/**`, `R/shaders/lighting/**` | `R/shaders/manifest.toml` (ses entrées) | `particules-rendu` ; R-PTC-3 | `particle_lights_draw_nothing`, `particle_decals_draw_nothing`, `prep-lumiere-particules-grille`, `prep-lumieres-effets` |
| `particules-budget` | budgets, régulateur, quatre niveaux, profils, visibilité, répartiteur | `E/src/budget/**`, `E/src/scaling/**`, `E/src/offload/**` | — | `particules-rendu` | essais du §3.51 bis, `prep-budget-effets`, `prep-effets-cpu-gpu` |
| `particules-grille-fumee` | sous-module `effects_grid` : grilles emboîtées, combustion, rendu des volumes, version processeur | `G/**` sauf `G/src/bricks/**` | — | `particules-rendu`, `particules-transparence-extinction` | essais du §3.44 ter (grille), mire « feu » |
| `particules-grille-briques` | voie B | `G/src/bricks/**`, `G/shaders/bricks/**` | `G/src/lib.rs` (sa ligne `mod`) | `particules-grille-fumee` ; résultat de `prep-fumee-clipmap-briques` | `bricks_decided_by_gpu_only`, `bricks_pool_full_is_said` |
| `particules-fluides` | sous-module `effects_fluid` | `F/**` | — | `particules-rendu` | `mpm_fixed_point_same_bits`, `prep-fluide-mpm` |
| `particules-caches` | formats, décodeur, écrivain d'outil, import de VDB | `C/**` ; l'importeur de VDB dans les fichiers neufs de l'importeur de `018` | une ligne dans la table des importeurs de `018` (fichier nommé à son départ) | `particules-instances-et-horloge` ; R-PTC-8 | essais du §3.44 ter (cache), `prep-cache-volume` |
| `particules-outils-et-editeur` | module `effects_tools` (aperçu, cuisson, capture) ; panneau « Effets » de l'éditeur | `T/**` ; `crates/t3dd_editor/src/effects/**` | `crates/t3dd_editor/src/session.rs` (une ligne `PanelId`) ; `crates/t3dd_editor/src/shell.rs` (les deux entrées grisées deviennent actives) | `particules-budget`, `particules-caches` | essais du panneau ; `bake_same_bytes_twice` |
| `particules-meteo-et-eclairs` | effets fournis (§3.27 bis), module `lightning_path` | `E/assets/**`, `L/src/modules/lightning.rs` | `L/src/modules/mod.rs` (sa ligne) | `particules-collision`, `particules-evenements-et-retours` | `lightning_same_shape_from_seed`, `prep-meteo` |
| `particules-export-web` | correspondance vers Trillion3D, `effects.export.report` | `crates/t3dd_export_web/src/effects/**` | `crates/t3dd_export_web/src/lib.rs` (sa ligne `mod`) | `particules-langage` ; R-PTC-12 | `export_report_lists_every_loss` |
| `particules-bancs` | bancs de §12.2 qui touchent le code du moteur ; `bench/particules`, `bench/cmp-effets` | `bench/particules/**`, `bench/cmp-effets/**`, `bench/prep-*` de ce design | — | les lots qu'ils mesurent | fiches et résultats publiés (machine, commande, commit) |
| `particules-exemple` | `examples/p6-effets` | `examples/p6-effets/**` | — | `particules-budget`, `particules-meteo-et-eclairs` | l'exemple se lance et se pilote depuis le terminal |

**Les bancs préparatoires** qui ne touchent que des appels de plateforme ou des bibliothèques tierces
(`prep-tri-gpu-apple`, `prep-compactage-stable` sur les noyaux de `010`) peuvent partir avant la porte
(« Mesurer avant la porte ») ; ils sont écrits par l'agent de mesures.

**La porte du code.** Aucun code avant que la tête de ce design porte `Statut : VALIDÉ` (contrôle de
`tools/check.sh conformity`). L'ordre de départ vient de `docs/specs/A-FAIRE-DANS-L-ORDRE.md`.
