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
| `effects.channel.list` | — | `[{ channel, fields, capacity, readers }]` | lecture | non | — |
| `effects.channel.status` | `{ channel }` | `ChannelStatus` (partie 018 §4.2) : écrites, éliminées, perdues, naissances, lecteurs | lecture | non | `effects.channel_unknown` |
| `effects.channel.write` | `{ channel, records: [{ at: WorldPosition, time_in_step?: f32, fields?: {name: value} }] }` (au plus `effects.channel.default_capacity` par appel) | `{ accepted, dropped }` | écrit des fiches au point de service (§3.23 bis) | non | `effects.channel_unknown`, `effects.channel_field_unknown` |
| `effects.channel.clear` | `{ channel, dry_run? }` | `{ cleared }` | vide les fiches de l'image en cours | oui | `effects.channel_unknown` |
| `effects.channel.reader` | `{ channel, asset, seed? }` | `{ instance }` | crée l'instance lectrice d'un canal (une par canal et par effet) | non | `effects.channel_unknown`, `effects.asset_not_effect` |
| `effects.stages.status` | `{ instance }` | `[{ emitter, stage, domain, iterations, us, neighbors_capped, grid_bytes }]` | lecture | non | `effects.unknown_instance` |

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
| `effects.capacity_reached`, `effects.pool_full`, `effects.profile_full`, `effects.events_dropped`, `effects.feedback_lost`, `effects.sounds_dropped`, `effects.lights_dropped`, `effects.grid_truncated`, `effects.neighbors_capped` | instance, compte | au plus une fois par instance et par seconde |
| `effects.channel_overflow` | canal, fiches perdues | au plus une fois par canal et par seconde |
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
| `effects.expr.max_ops` | entier | 64 ; à mesurer | 8 à 1 024 | mots | P | R | — |
| `effects.kernels.hot_variants` | entier | 8 ; à mesurer (`prep-effets-pipelines`) | 0 à 64 | variantes | P, Pl | R | 0, 4, 8, 8, 16 |
| `effects.position.max_quantum_mm` | décimal | 2 ; à mesurer (`prep-particules-memoire`) | 0,01 à 50 | mm | P | R | — |
| `effects.position.requantize_permille` | entier | 125 ; à mesurer | 10 à 1 000 | ‰ | P | I | — |
| `effects.order` | choix `stable`, `fast` | `stable` ; DEC-349 : stable par défaut ; `fast` en jeu seulement si `prep-compactage-stable` le montre plus rapide au-delà du bruit ; toujours `stable` en film | — | — | P, Pl | R | — |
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
| `effects.collision.broadphase_cells` | entier | 8 ; à mesurer (`prep-collision-effets`) | 1 à 64 | cases par axe autour de la vue | P | I | — |
| `effects.sort.single_group_max` | entier ou `auto` | `auto` : mémoire de groupe lue de l'appareil (`010`) divisée par 8 octets par paire ; règle lue sur le matériel | 256 à 65 536 | paires | M, Pl | R | — |
| `effects.ribbon.max_subdiv` | entier | 8 ; à mesurer (mire de ruban) | 1 à 64 | morceaux | P | I | 2, 4, 8, 8, 16 |
| `effects.ribbon.subdiv_angle_deg` | décimal | 10 ; à mesurer | 0,5 à 90 | ° | P | I | — |
| `effects.render.tiny_px` | décimal | 2 ; à mesurer (`prep-rendu-adaptatif`) | 0 à 8 | pixels | P, Pl | I | — |
| `effects.render.half_res_screens` | décimal | 1 ; à mesurer | 0,05 à 100 | écrans | P, Pl | I | 0,5, 1, 1, 2, ∞ |
| `effects.render.quarter_res_screens` | décimal | 8 ; à mesurer | 0,1 à 1 000 | écrans | P, Pl | I | 4, 8, 8, 16, ∞ |
| `effects.lighting.thick_samples` | entier | 1 ; à mesurer | 1 à 4 | points | P | I | 1, 1, 1, 2, 3 |
| `effects.lighting.tree_samples` | entier | 4 ; à mesurer (`prep-lumiere-particules-grille`, erreur contre le mode exact) | 1 à 32 | descentes par particule | P, Pl | I | 1, 2, 4, 4, 8 |
| `effects.lighting.max_rate_divisor` | entier (puissance de deux) | 4 ; à mesurer | 1 à 16 | images | P, Pl | I | 4, 4, 4, 2, 1 |
| `effects.lighting.rate_half_px` | décimal | 32 ; à mesurer (`prep-lumiere-particules-grille`) | 0 à 4 096 | pixels de côté | P | I | — |
| `effects.lighting.rate_quarter_px` | décimal | 8 ; à mesurer | 0 à 4 096 | pixels de côté | P | I | — |
| `effects.selfshadow.levels` | entier | 3 ; à mesurer | 0 à 6 | niveaux | P, Pl | R | 0, 2, 3, 3, 4 |
| `effects.selfshadow.dim` | entier | 64 ; à mesurer | 16 à 256 | cellules par côté | P, Pl | R | 32, 48, 64, 64, 128 |
| `effects.lights.max_individual` | entier | 12 (DEC-354) ; compté dans le seuil du mode exact de `015` (16, DEC-350), tenu seulement quand un effet lumineux vit ; à mesurer (`prep-lumieres-effets`) | 0 à 4 096 | lumières par sortie | P, Pl | I | 4, 8, 12, 12, 64 |
| `effects.lights.max_fused` | entier | 4 (DEC-354) ; même règle ; à mesurer | 0 à 4 096 | lumières par sortie | P, Pl | I | 2, 4, 4, 4, 32 |
| `effects.lights.importance_bins` | entier | 256 ; règle : un rang sur un octet, assez pour séparer 12 lumières parmi des milliers ; à mesurer | 16 à 4 096 | classes | P | I | — |
| `effects.lights.max_radius_m` | décimal | 10 ; à mesurer | 0,01 à 1 000 | m | P | I | — |
| `effects.lights.fuse_cell_px` | décimal | 64 ; à mesurer | 4 à 1 024 | pixels | P | I | — |
| `effects.screen.max_active` | entier | 4 ; à mesurer | 0 à 32 | effets d'écran | P | I | — |
| `effects.decals.max_transient` | entier | 2 048 ; à mesurer (B9 de `015`) | 0 à 65 536 | décalcomanies | P, Pl | R | 256, 1 024, 2 048, 4 096, 8 192 |
| `transparency.extinction.tile_px` | entier | 8 ; à mesurer (`prep-oit-particules`) ; point de départ : la grille de 320 × 180 à 1440p des diapositives d'AVBOIT, soit 8 pixels | 4 à 32 | pixels | P, Pl | R | 16, 8, 8, 8, 4 |
| `transparency.extinction.slices` | entier | 32 ; à mesurer | 8 à 128 | tranches | P, Pl | R | 16, 24, 32, 32, 64 |
| `transparency.extinction.epsilon` | décimal | 1/255 ; règle : un pas de couleur 8 bits | 10⁻⁶ à 0,1 | — | P | I | — |
| `transparency.extinction.max_tiles_per_particle` | entier | 64 ; à mesurer (`prep-oit-particules`) | 1 à 4 096 | tuiles | P, Pl | I | — |
| `transparency.extinction.fixed_point_scale` | entier | 2²⁰ par unité d'épaisseur optique ; à mesurer (débordement contre précision) | 2¹² à 2²⁴ | — | P | R | — |
| `transparency.extinction.color` | booléen | faux ; à mesurer (FLIP-image) | — | — | P, Pl | R | faux, faux, vrai, vrai, vrai |
| `effects.grid.levels` | entier | 3 ; source Vaporwave | 1 à 6 | niveaux | P, Pl | R | 2, 3, 3, 3, 4 |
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
| `effects.fluid.substeps` | entier | 2 ; source WebGPU-Ocean | 1 à 32 | sous-pas | P, Pl | I | — |
| `effects.fluid.max_particles` | entier | 131 072 ; à mesurer (`prep-fluide-mpm`) | 1 024 à 10⁷ | particules | P, Pl | R | — |
| `effects.fluid.cpu_max_particles` | entier | 16 384 ; à mesurer | 0 à 10⁶ | particules | P, Pl | R | — |
| `effects.cache.keyframe_interval` | entier | 16 ; à mesurer (`prep-cache-volume`) | 1 à 1 024 | images | P | R (à la capture) | — |
| `effects.cache.ring_frames` | entier | 4 ; à mesurer | 2 à 64 | images | P | R | — |
| `effects.bake.frames` | entier | 64 ; à mesurer (`prep-flipbook-mouvement`) | 1 à 1 024 | images | P | I (à la cuisson) | — |
| `effects.bake.frame_px` | entier | 256 ; à mesurer | 16 à 4 096 | pixels | P | I | — |
| `effects.bake.rate_hz` | décimal | 30 ; à mesurer | 1 à 240 | images/s | P | I | — |
| `effects.channel.max_fields` | entier | 8 ; règle : 24 o d'en-tête + 32 o de champs tiennent dans 64 o | 0 à 16 | mots de 32 bits | P | R | — |
| `effects.channel.default_capacity` | entier | 4 096 ; à mesurer (`bench/particules`, série « canal ») | 16 à 1 048 576 | fiches par image | P, Pl | R | 1 024, 2 048, 4 096, 8 192, 32 768 |
| `effects.channel.ring_images` | entier | 3 ; règle : images en vol de `010` | 2 à 8 | images | P | R | — |
| `effects.channel.default_cull_m` | décimal | 150 ; à mesurer (`bench/particules`, série « canal ») | 1 à 10⁵ | m | P | I | 50, 80, 150, 200, 500 |
| `effects.stages.max_per_emitter` | entier | 8 ; à mesurer (`prep-etapes-voisinage`) | 0 à 32 | étapes | P | R | — |
| `effects.stages.max_iterations` | entier | 16 ; à mesurer | 1 à 128 | passes | P | R | — |
| `effects.stages.max_ops` | entier | 128 ; règle : deux fois `effects.expr.max_ops`, à mesurer | 8 à 2 048 | mots | P | R | — |
| `effects.stages.max_neighbors` | entier | 64 ; à mesurer (`prep-etapes-voisinage`) | 1 à 1 024 | voisins par particule | P, Pl | I | 16, 32, 64, 64, 128 |
| `effects.stages.grid_max_cells` | entier | 262 144 (64³) ; à mesurer | 64 à 16 777 216 | cellules | P, Pl | R | 32³, 48³, 64³, 96³, 128³ |
| `effects.stages.hash_cells` | entier ou `auto` | `auto` : deux fois la capacité de l'émetteur, arrondie à la puissance de deux ; règle | 64 à 16 777 216 | cellules | P | R | — |
| `effects.stages.fixed_point_scale` | entier | 2¹⁶ ; à mesurer (même banc que `prep-mpm-virgule-fixe`) | 2⁸ à 2²⁴ | — | P | R | — |
| `effects.stages.cpu_max_particles` | entier | 16 384 ; à mesurer (`prep-effets-cpu-gpu`) | 0 à 10⁶ | particules | P, Pl | I | — |
| `effects.test.cpu_gpu_ulps` | entier | 4 ; à mesurer (`cpu_gpu_same_within_ulps`) ; marque « développement seulement » | 0 à 1 024 | ulps par pas | M | I | — |

**Niveaux de rendu.** Les cinq colonnes de la dernière colonne suivent l'ordre des niveaux de
`docs/specs/P3-rendu-3d-editeur-et-personnages/369-niveaux-de-rendu/004-niveaux-de-rendu-sommaire-et-validation.md`, du plus bas au plus haut ; leurs noms sont ceux de ce design-là. Toutes les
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
| `EVENT_BYTES`, `FEEDBACK_BYTES`, `SPAWN_RECORD_BYTES`, `INSTANCE_RECORD_BYTES`, `INSTANCE_STATE_BYTES`, `CHANNEL_HEADER_BYTES` | 16, 32, 48, 64, 32, 24 | invariants de format, générés depuis `effects_records.slang` |
| `K_THIN` | rang de tirage réservé | invariant de format du tirage (§3.47) |
| tables du corps noir | calculées au chargement | aucune valeur à la main ; les fonctions colorimétriques CIE 1931 sont une norme |

## 10. Stack et dépendances

### 10.1 Ce que ce design prend, et à qui

Aucune dépendance tierce neuve dans le moteur. Tout ce qui sert est déjà dans `[workspace.dependencies]`
ou chez un voisin.

| Besoin | Pris chez | Version lue dans `Cargo.toml` le 2026-12-18 | Licence |
|--------|-----------|---------------------------------------------|---------|
| maths, SIMD | `t3dd_math` (sur `glam`, `wide`) | `glam` 0.34.3, `wide` 1.7.1 | MIT OU Apache-2.0 ; Zlib OU Apache-2.0 OU MIT |
| conversions `f16` ↔ `f32` | `t3dd_math::half` : `to_half`, `from_half` (`crates/t3dd_math/src/half.rs`, lignes 26 et 66) | — | — |
| courbes à clés | `t3dd_scene::evaluate_curve` (DEC-349) | — | — |
| miroir Slang de Philox et des fonctions transcendantes | bibliothèque Slang du socle (R-TV-10 de `030`, R-PTC-13) | — | — |
| tirage Philox | `t3dd_math::draw` | — | — |
| formats lus sans désérialisation | `rkyv` (par `018`) | 0.8 | MIT |
| types de la carte générés | `bytemuck` | 1.24.0 | MIT OU Apache-2.0 OU Zlib |
| empreintes | `blake3` | 1.8.7 | CC0-1.0 OU Apache-2.0 OU Apache-2.0 avec exception LLVM |
| décompression des caches | décodeur zstd choisi par le banc de `017` (DEC-329, DEC-336) | celui de `017` | celui de `017` |
| shaders | Slang, par `013` | celui de `013` | celui de `013` |

**Lecteur de VDB** (importeur seulement, jamais lié au moteur ni au jeu). API de crates.io lue le 2026-12-18 : la crate `vdb` de crates.io (0.4.0, 2019) est une base de données
sans rapport avec les volumes ; `openvdb-rs` est sous MIT, pas Apache-2.0.

| Besoin du moteur (et le chantier où il arrive) | `openvdb-rs` 0.1.0 | `vdb-rs` 0.6.0 (Traverse Research) | Si cela manque : ce que coûte de le compléter |
|-----------------------------------------------|--------------------|------------------------------------|-----------------------------------------------|
| lire des grilles flottantes (densité, température, vitesse) de fichiers d'outils de simulation courants (P6) | annoncé : « Rust port of OpenVDB » | annoncé : « OpenVDB manipulation library » | un lecteur des seules grilles flottantes : environ 2 000 lignes, **à estimer** au lot |
| Rust sans code C | oui : dépendances `half`, `num-traits`, `rayon`, `thiserror`, en option `flate2`, `lz4_flex` | non : tire `blosc-src` (bibliothèque C compilée) | — |
| licence de la chaîne | MIT (crate) ; chaîne **à lire** par `cargo deny` | MIT (crate) ; `blosc-src` **à lire** | — |
| maturité | publiée le 2026-10-24, 578 téléchargements : **jeune** | dernière version 2024-01-04, environ 70 000 téléchargements | — |

Choix : **`vdb-rs`**, celui que `018` inscrit dans `I/Cargo.toml` (R-PTC-8, accordée). Le lot
`particules-caches` le passe à l'essai de fidélité (fichiers d'outils de simulation courants) et lit la licence
de `blosc-src` par `cargo deny`. `openvdb-rs` est mesuré au même banc `prep-cache-volume` ; s'il lit juste
et plus vite, le lot demande à `018` de changer la ligne. Si aucun ne lit juste : notre propre lecteur des
grilles flottantes, en Rust. `nanovdb-rs` est refusé (MPL-2.0, DEC-061).

**Licences contrôlées sur toute la chaîne** (DEC-061) : seules les dépendances déjà admises du dépôt sont
tirées ; la chaîne du lecteur de VDB sera lue par `cargo deny` au lot qui l'ajoute.

| Dépendance | Version | Options activées | Licence | Licences tirées par sa chaîne | Verdict |
|------------|---------|------------------|---------|-------------------------------|---------|
| aucune neuve dans le moteur | — | — | — | — | — |
| lecteur de VDB (importeur) | `vdb-rs` 0.6.0 | lecture seule | MIT | **à lire** par `cargo deny` au lot `particules-caches` | admise si la chaîne passe ; sinon demande au mainteneur |

### 10.2 Frontières non Rust

**Aucune dans le moteur.** Les appels à la carte passent par `t3dd_gpu` et ses crates-frontière existantes (`010`). Les shaders sont en Slang (règle de la stack).

**Aucune dans l'importeur.** `018` exclut OpenVDB en C++ (`018/009` ligne 123) : aucun pont natif n'est
demandé. Recherche faite le 2026-12-18 (API de crates.io) : `vdb-rs` 0.6.0 (MIT, tire `blosc-src`),
`openvdb-rs` 0.1.0 (MIT, Rust sans C, 2026-10-24), `openvdb` 0.1.0 (BSD-3-Clause, vide), `vdb` 0.4.0
(hors sujet), `nanovdb-rs` (MPL-2.0, refusé). Repli sans `unsafe` : notre lecteur des grilles flottantes.

Les bibliothèques tierces à `unsafe` interne que ce design emploie sont celles du dépôt (`rkyv`,
`bytemuck`, `blake3`, `wide`), déjà citées par les designs qui les ont admises.

### 10.3 Brevets et autres voies

DEC-332 : jamais une technique brevetée ; une autre voie, dite par brevet. DEC-199 : le conseil lit ces
brevets avant P3. Revendications lues le 2026-12-18.

| Brevet | Ce qu'il revendique | Ce que ce design pourrait toucher | Notre voie | Section |
|--------|-----------------------------------|-----------------------------------|------------|---------|
| US 9,940,689  | processeur qui prédit les briques d'une image future ; table virtuelle de ressources en tuiles | grille creuse | briques décidées par la carte au pas courant, dans une table de hachage logicielle | §3.39 |
| US 10,580,198  | briques triées en seaux de profondeur, rendues seau par seau, écart au seuil de transmittance | rendu de volume, transparence | une seule marche ; arrêt par une profondeur calculée avant le dessin | §3.30, §3.41 |
| US 12,651,098 et US 2026/0397691  | particules sur arbre creux de briques ; sous-cellules taillées selon le processeur | fluides MPM | grille plate de blocs par hachage, aucun arbre, aucune sous-cellule taillée au matériel | §3.43 |
| US 12,064,688 | subdivision hiérarchique de la vue pour les décalques | décalques d'impact | grille à un niveau de `015` | §3.36 |
| US 9,646,412 | k fragments les plus proches par pixel, triés | transparence | aucune liste de fragments | §3.30 |
| US 2010/0188416 (demande) | pointillé selon l'opacité | transparence | aucun pointillé | §3.30 |
| US 7,692,647 | pluie construite d'images de vraie pluie | pluie | particules et couches | §3.27 |
| US 6,989,840 (expiré vers 2021, à vérifier) | pelage de profondeur | — | non employé | — |
| AVBOIT | aucun brevet trouvé (**pas une preuve**) | transparence | voie à nous, au conseil | §3.30 |
| US 11,534,688 (DEC-334) | traces hors de la vue | traces au sol | aucune trace écrite ici | §3.27 |
| grille uniforme de voisinage par tri par comptage | aucun brevet trouvé le 2026-12-19 (**pas une preuve**) ; méthode publiée depuis 2010 (Green, « Particle Simulation using CUDA ») et 2014 (Hoetzlein, GTC) | étapes de l'auteur | grille plate refaite à chaque pas, sans liste de voisins ; au conseil | §3.10 bis |
| canaux de données | aucun brevet trouvé le 2026-12-19 (**pas une preuve**) | canaux de données | voie à nous (lecteur unique, élimination par les vues, ordre stable) ; au conseil | §3.23 bis |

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
| C-10 | scène d'effets (fumée, étincelles, pluie, 10⁶ particules, 1 000 émetteurs) | `bench/scene-effets` | images par seconde, en moyenne et sur le 1 % le plus lent : budget à fixer par la mesure |
| C-11 | même scène, image de référence hors temps réel | `bench/scene-effets` (FLIP-image) | écart à l'image de référence : budget à fixer par la mesure |
| Coût par particule (brief) | temps carte et processeur, simulation et rendu séparés, de 10⁴ à 10⁷ particules et de 1 à 10⁴ émetteurs, par niveau de rendu | `bench/particules` | publié ; émetteur immobile ou invisible à coût nul |

### 12.2 Les bancs préparatoires et leurs questions

Cette table dit ce que chaque banc tranche. Un banc préparatoire ne touche que des appels de plateforme ou des bibliothèques tierces quand il
précède la porte (règle « Mesurer avant la porte ») ; les autres se jouent sur le code des lots.

| Banc | Ce qu'il tranche | Mesures | Règle de décision |
|------|------------------|---------|-------------------|
| `prep-particules-gpu` | le coût du pas (6 à 7 lancements) de 10⁴ à 10⁷ particules, 1 et 1 000 émetteurs | ms par famille | publie ; sert de base à `bench/particules` |
| `prep-compactage-stable` | `effects.order` (DEC-349) | ms, identité d'une exécution à l'autre | DEC-130 : l'atomique ne devient défaut en jeu que s'il gagne au-delà du bruit |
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
| `prep-etapes-voisinage` | défauts de `effects.stages.*` ; grille de voisinage `stable` contre `fast` (§3.10 bis) | ms par pas, ms de la grille, voisins ignorés, de 10⁴ à 10⁶ particules (SPH et essaim) | `fast` en jeu seulement s'il gagne au-delà du bruit (DEC-130) ; jamais en film |

Tous les bancs publient la machine, la commande et le commit, et ne valent que pour leur plateforme
(DEC-148). Ce que la machine de mesure ne lance pas (Vulkan, D3D12, consoles) est écrit et marqué
« conçu sans être mesuré ».

### 12.3 Essais unitaires et d'intégration (au-delà de ceux des parties 014 à 018)

| Essai | Lot |
|-------|-----|
| `compile_same_bytes_anywhere` (arm64, x86-64) | `particules-langage` |
| `malformed_range_refused_by_name`, `curve_keys_unsorted_refused`, `expression_program_is_bounded` | `particules-langage` |
| `stateless_and_stateful_same_author_model` (un effet change de mode en ajoutant un module) | `particules-langage` |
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
| `channel_one_reader_many_records`, `channel_record_seen_same_image`, `channel_same_order_any_workers`, `channel_overflow_is_counted`, `channel_far_records_cost_nothing`, `channel_one_upload_per_image`, `empty_channel_submits_nothing` | `particules-canaux` |
| `stage_adds_no_pipeline`, `stage_iterations_are_bounded`, `neighbors_same_bits_stable_order`, `neighbors_capped_are_counted`, `grid_add_order_free`, `stage_cpu_gpu_same_within_ulps`, `boids_reference_image` | `particules-etapes` |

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
| Crates `t3dd_effects*` au lieu de `t3dd_particles` (brief, ligne `docs/specs/P6-monde-animation-audio-terrain-foules-film/026-particules/011-particules-sommaire-et-validation.md`) | sept crates au lieu d'une | DEC-349 : noms déjà réservés dans le socle (`core` §3.16 point 3) |
| Décalques sur personnages en espace UV (T-EFX-17) hors de ce design | — | DEC-349 : dans `019-animation` ; ce design envoie `DecalRequest` ou `anim.decal.add` (`019/016` §3.35.7) |
| T-EFX-9 « grille de lumières » | — | DEC-346, DEC-350 : `015` n'écrit pas de grille ; l'éclairage des particules passe par l'arbre et `sample_lights` (§3.34) |
| Exemple du chantier | — | le brief nomme un exemple commun au chantier ; ce design livre `examples/p6-effets` et donne ses effets à la scène de l'exemple commun |
| Temps perdu au-delà de `frame.effects.max_steps_per_image` (4 pas) | un effet avec état ralentit après une image de plus de 66 ms à 60 Hz | réglage de `frame`, dit par `frame.status` ; un effet sans état ne perd rien (§3.16) |
| Champ de distance de la scène attendu de P10 | la deuxième source de la collision reste bloquée jusqu'à P10 | DEC-349 : construit par l'éclairage global ; la profondeur le remplace d'ici là |
| Rayons sur les effets | la source 5 reste bloquée jusqu'à P10 | T-EFX-30 |

### 13.2 Risques

| Risque | Moyen de le lever |
|--------|-------------------|
| L'interprète par famille est plus lent qu'un noyau compilé par effet | variantes chaudes (§3.10), mesurées ; `prep-effets-pipelines` publie le rapport |
| La grille d'extinction rend mal les nappes très denses et fines (ordre perdu dans une tranche) | bornes par tuile ; tranches à 64 aux hauts niveaux ; erreur FLIP-image publiée ; repli WBOIT |
| La position en 16 bits laisse voir des marches | arrondi stochastique ; seuil de bascule en `Wide` (DEC-349) ; mire de précision |
| Le compilateur de Metal contracte des produits malgré `precise` | essai `cpu_gpu_same_within_ulps` sur la machine de mesure ; si l'écart dépasse la tolérance, la tolérance est publiée par plateforme et le film garde une seule cible |
| Les demi-flottants en calcul manquent sur un appareil Vulkan | disposition `Wide`, dite (§3.5) |
| La table de hachage des briques sature sous un grand panache | taille `2 × pool`, compte des sondes publié ; voie A par défaut |
| Le régulateur oscille | bande `recover_ratio`, délai `up_delay_ms`, essai `budget_never_oscillates` |
| Le retard des comptes est long sur une carte séparée | le majorant analytique tient la réserve ; la culture se fait sur la carte sans retard ; `L` publié |
| Les lumières d'effets font passer une scène au mode arbre de `015`, bruité | plafonds bas par défaut (12 et 4) ; places tenues seulement quand elles servent ; erreur publiée ; DEC-354 |
| La disposition des éclats n'est pas encore écrite par `027` | demande R-PTC-7 ; essai de contrat avec un producteur témoin |
| Le conseil en brevets juge autrement une voie | chaque voie a son repli (WBOIT, grilles emboîtées seules, grille dense) |
| Le lecteur de VDB en Rust n'est pas fidèle | essai de fidélité ; `openvdb-rs` au même banc ; sinon notre lecteur des grilles flottantes (§10.1) |

### 13.3 Demandes aux autres designs, et réponses déjà écrites

Chaque demande est une précision à écrire dans le texte du design visé, sur la branche de son lot
(DEC-322) ; aucune ne retire une promesse.

| Id | Design | Demande | État au 2026-12-18 | Pourquoi |
|----|--------|---------|--------------------|----------|
| R-PTC-1 | `014-rendu-de-la-scene` | (a) une **source d'instances extérieures** pour le tramage de la visibilité : un tampon de fiches d'instance et un compte écrits par la carte, éliminés et tramés avec la scène (même forme que les « sources de paquets » que DEC-351 accorde au terrain) ; (b) dire que la section `Scene` accepte les crochets d'autres modules (déclarés une fois par sortie) ; (c) le fait `effects_version` entre dans l'interrupteur de vue comme les faits de `015` et `024` | à écrire au texte de `014` par le lot `particules-rendu` | maillages opaques de particules éclairés et ombrés comme toute surface ; simulation hors des vues ; coût nul à l'arrêt |
| R-PTC-2 | `024-ombres-ciel-et-image` | (a) place `extinction_grid` ; (b) densité des effets dans le volume ; (c) copie de la couleur de scène ; (d) `WeatherQueries` en Slang et en Rust ; (e) vitesse de la couche transparente ; (f) ancre des effets d'écran ; (g) relecture de `tile_exact` contre US 9,646,412 | **accordées** (`024/019` §13.2 bis : `TR/src/methods.rs`, ancre `fog_effects_input`, §3.56, §4.3, §3.54, ancre `screen_effects`, lecture de la revendication au lot L16) | une seule transparence, un seul volume, une seule copie |
| R-PTC-3 | `015-eclairage-et-matieres` | (a) places de lumières écrites par la carte ; (b) la même chose pour `DecalTable` | **accordée** (`015/023` ligne 99 : `reserve_gpu_written`, `release_gpu_written`, drapeau du mot 6, `light_tree_build` après `effects_lights_select` ; DEC-354 : comptées dans le seuil, 12 et 4) | aucune relecture, aucun retard entre une particule et sa lumière (DEC-173) |
| R-PTC-5 | `010-carte-graphique` | (a) dans `t3dd_gpu_kernels`, une somme préfixe **sans attente active** entre groupes (une passe à repli, SPAA 2025, ou « réduire puis sommer »), segmentée ; (b) dire que le tri par base stable se fait sans attente active | à écrire | portabilité sur Apple, Mali, Adreno, web |
| R-PTC-6 | `core` | réserver les sous-modules `effects_grid` et `effects_fluid` | à écrire | noms de modules du socle |
| R-PTC-7 | `027-physique` | écrire la liste d'éclats de `destruction.fracture` dans la disposition du §3.26 (32 octets) ; la liste `physics.effects_colliders` est prise telle que `027` §3.17 la décrit | **réponse en cours** chez `027` ; la liste des collisionneurs existe déjà (`027/012` nœud 11) | un seul format d'éclat |
| R-PTC-8 | `018-registre-et-preparation-des-assets` | enregistrer les sortes `effect`, `effect_scaling`, `effect_cache`, `effect_screen` et les métadonnées de planche ; **extension à écrire** : la sorte `effect_channel` (§3.23 bis) ; importer `.particles.json` de Trillion3D et VDB dans l'importeur | **accordée** (`018/009` ligne 123 ; `018/016` ligne 233) : `KindTable::register_cook` ; traducteurs `I/src/translators/particles_json.rs` et `vdb.rs` à notre lot `particules-caches` ; lecteur `vdb-rs` ; OpenVDB en C++ exclu | contrat par sorte |
| R-PTC-9 | `019-animation` | (a) décalques en espace UV par `DecalRequest`, `anim.decal.add` ; (b) sommets déformés et UV lus sur la carte ; (c) la version Slang de `evaluate_curve`, dans `t3dd_scene`, par le lot qui écrit l'évaluateur | (a), (b) **accordées** (`019/016` §3.35, §3.35.7 ; `019/020` ligne 141) ; (c) à écrire | DEC-349 ; un seul évaluateur de courbes, un seul propriétaire de sa version Slang |
| R-PTC-10 | `020-audio` | sons nommés par lot, dans l'ordre donné ; mesure d'écoute de `effects.audio.max_per_image` | **accordée** (`AudioPlay::play_batch`, `020/016` ligne 49 ; banc B-AUD-24, `020/017` ligne 37) | EX-26 |
| R-PTC-11 | `docs/specs/P3-rendu-3d-editeur-et-personnages/369-niveaux-de-rendu/004-niveaux-de-rendu-sommaire-et-validation.md` | reprendre les valeurs par niveau de la partie 019 (cinq niveaux, DEC-348) | à écrire | une table unique des niveaux |
| R-PTC-12 | `docs/specs/P8-editeur-complet-export-web-et-ia/374-export-web/003-export-web-sommaire-et-validation.md` (P8) | accueillir la correspondance des effets écrite par notre lot en fichiers neufs de `t3dd_export_web` | à écrire | T3D-7, T3D-8 |
| R-PTC-13 | `core` (bibliothèque Slang du socle) | tenir, à côté du miroir de `draw` (R-TV-10 de `030`), le miroir Slang des fonctions transcendantes de `t3dd_math`, mêmes coefficients, produits non fusionnés | **accordée** par DEC-360 : le lot neuf du socle « miroir Slang de Philox » (DEC-360) porte les deux, inscrit avant nos lots | un seul générateur et un seul chemin transcendant (DEC-154, DEC-351) des deux côtés |

**Ce que ce design accorde aux demandes des voisins.**

| Demande | Venue de | Réponse |
|---------|----------|---------|
| `R-TV-10` : le miroir Slang de Philox appartient à la bibliothèque Slang du socle ; `026` le lit ; l'essai `gpu_draw_matches_cpu_draw` vit au socle | `030/029` §13.3 bis | **accordée** : retiré du lot `particules-noyaux-simulation`, qui le lit (§14) |
| classes d'état du film : la classe de chaque système d'effet ; `FilmCheckpoint` pour l'état sur la carte | `367/012` ligne 113 ; DEC-358 | **accordée** : table de la partie 014 §3.21 bis ; `EffectsFilmCheckpoint`, `EffectsGridFilmCheckpoint`, `EffectsFluidFilmCheckpoint` (partie 018 §4.2) |
| `R-TV-11` : lire `terrain_height_at` et le champ de contact en Slang si un effet le veut | `030/021` ligne 312 | **accordée** : module `ground_contact` facultatif de la famille `collide` (lecture seulement) |
| `R-OCI-15` : lire champ météo, vent, carte du dessus ; injecter la fumée dans le volume ; ruban d'éclair sur `weather.lightning` ; passer par `transparency` | `024/019` ligne 37 | **accordée** (§3.25, §3.27, §3.30, §3.34) |

Il n'y a pas de R-PTC-4 : `032` ne demande rien de plus à ce design (la réactivité est tirée de la couche
transparente, `032` §3.24).

### 13.4 Questions pour le mainteneur

Aucune. DEC-349 a tranché les cinq questions de la première version ; DEC-354 a tranché le partage des
lumières d'effets avec le mode exact de `015` (comptées dans le seuil, 12 et 4, tenues seulement quand un
effet lumineux vit).

### 13.5 Ce qui n'a pas pu être vérifié

- Le respect de `precise` par le compilateur de Metal (produits non fusionnés) : essai au lot.
- La requête d'intersection en ligne de Metal (famille exigée) : notée « à vérifier » au §3.5.
- La page de Persson sur le découpage des sprites (2009) : citée de mémoire, à relire au lot.
- La référence MacCormack (Selle et al., 2008) : citée de mémoire, à relire au lot de la grille.
- Le statut de brevet d'AVBOIT et de l'occlusion volumétrique : recherches sans résultat.
- La fidélité de `openvdb-rs` et de `vdb-rs`, et la chaîne de licences de `blosc-src`.
- Tous les chiffres de coût de ce design sont des calculs ou des sources tierces ; aucun n'est une mesure
  du moteur.

## 14. Découpage en lots

Chaque lot vit dans son arbre de travail, sur sa branche (DEC-062). Deux lots ne possèdent jamais le même
fichier. `E/` abrège `crates/t3dd_effects/`, `R/` `crates/t3dd_effects_render/`, `L/`
`crates/t3dd_effects_lang/`, `G/` `crates/t3dd_effects_grid/`, `F/` `crates/t3dd_effects_fluid/`, `C/`
`crates/t3dd_effects_cache/`, `T/` `crates/t3dd_effects_tools/`. Chaque lot qui écrit un algorithme
refait sa recherche de l'état de l'art (DEC-313) et l'écrit dans son rapport.

**Règle des répertoires.** Chaque lot possède des répertoires ou des fichiers nommés ; aucun motif d'un
lot ne contient un fichier d'un autre lot. Les fichiers de tête de crate (`*/Cargo.toml`, `*/src/lib.rs`)
sont au lot `particules-crates` ; les essais d'un lot sont dans `*/tests/<nom court du lot>_*.rs`.

**Les coutures** : un lot n'écrit dans un fichier d'un autre lot que les **lignes nommées** ci-dessous.

| Couture | Fichier (possédé par) | Ce qu'un lot y ajoute |
|---------|-----------------------|-----------------------|
| modules des crates | `*/src/lib.rs` (`particules-crates`) | la ligne `mod` de ses modules |
| réglages, commandes | `E/src/settings/mod.rs`, `E/src/commands/mod.rs` (`particules-instances-et-horloge`) | la ligne `mod` ; ses réglages et commandes dans ses fichiers |
| formats de la carte | `E/shaders/core/effects_records.slang` (`particules-noyaux-simulation`) | ses champs nommés au §4.6 seulement |
| genres de modules | `L/src/modules/mod.rs` (`particules-langage`) | une ligne par genre de module ajouté |
| recettes de shaders | `E/shaders/manifest.toml` (`particules-noyaux-simulation`), `R/shaders/manifest.toml` (`particules-rendu`), `G/shaders/manifest.toml` (`particules-grille-fumee`) | ses entrées |
| crochets de section | `R/src/hooks.rs` (`particules-rendu`) | une ligne d'appel par passe ajoutée à une section |
| manuel | `docs/help/en/effects/<page>.md` | sa page, sous son titre ; une page par lot |

### 14.1 Les lots

| Lot | Contenu | Fichiers possédés | Lignes partagées (fichier d'un autre, lignes nommées) | Dépend de | Critère de fin |
|-----|---------|-------------------|--------------------------------------------------------|-----------|----------------|
| `particules-crates` | les sept coquilles ; manifestes (`[package.metadata.t3dd]` vers ce design) ; modules déclarés vides | `crates/t3dd_effects*/Cargo.toml`, `crates/t3dd_effects*/src/lib.rs` | `tools/crates.tsv` (sept lignes) ; `Cargo.toml` racine (membres) ; `docs/regles/16-decoupage-en-crates.md` régénéré par la commande | design validé ; R-PTC-6 | `tools/check.sh` ; `dev.crate_graph.check` (couches sans cycle) |
| `particules-langage` | modèle d'auteur, validation, compilation en tables, jeu d'instructions, interprète de référence ; courbes par `t3dd_scene::evaluate_curve` | `L/src/**` sauf `L/src/lib.rs`, `L/src/modules/lightning.rs`, `L/src/modules/channel.rs` et `L/src/stages/**` ; `L/tests/langage_*.rs` | — | `particules-crates` ; le lot de `019` qui écrit `evaluate_curve` | essais de §12.3 du lot ; `compile_same_bytes_anywhere` |
| `particules-noyaux-simulation` | formats de la carte ; noyaux `effects_spawn`, `effects_update`, `effects_compact`, `effects_events`, `effects_requantize` ; passes de `Scene` et d'`Atmosphere` ; **lit** le miroir Slang de Philox et des fonctions transcendantes du socle (R-TV-10, R-PTC-13), ne l'écrit pas | `E/shaders/core/**`, `E/shaders/manifest.toml`, `E/src/gpu/**`, `E/tests/noyaux_*.rs` | — | `particules-langage` ; `noyaux-L1` (`010`) ; R-PTC-5 ; le lot neuf du socle « miroir Slang de Philox » (DEC-360) (R-TV-10, R-PTC-13) | `hot_and_generic_same_bits`, `cpu_gpu_same_within_ulps` (côté carte), `prep-particules-gpu` lancé ; `gpu_draw_matches_cpu_draw` reste au socle |
| `particules-processeur` | tranches, tâches, version processeur, envoi des tranches écrites | `E/src/cpu/**`, `E/tests/processeur_*.rs` | — | `particules-langage` | `cpu_gpu_same_within_ulps`, `cpu_slices_scale`, `cpu_step_allocates_nothing` |
| `particules-instances-et-horloge` | module `effects` : instances, réserve et pages, naissances, horloge, comptes et bornes, registre des clés, commandes et réglages de base, événements de module | `E/src/{module,instances,pool,spawn,bounds,ledger,status}.rs`, `E/src/settings/**`, `E/src/commands/**`, `E/tests/instances_*.rs` | — | `particules-noyaux-simulation` | `capacity_is_known_before_first_step`, `count_lag_is_bounded_and_shown`, `film_run_twice_same_bits`, `absent_module_costs_nothing`, C-2 |
| `particules-collision` | contrat, cinq sources (lecture de `physics.effects_colliders`, formes de l'asset, champ de distance bloqué, carte du dessus, profondeur, rayons bloqués), module `ground_contact` (R-TV-11), forces du monde (`wind`, `wetness_modulate`) | `E/src/collision/**`, `E/shaders/collision/**`, `E/tests/collision_*.rs` | `E/shaders/manifest.toml` (ses entrées) | `particules-instances-et-horloge` ; `027` (nœud `physics.effects_colliders`) | essais du §3.27 ter (collision) ; `prep-collision-effets` |
| `particules-evenements-et-retours` | listes d'événements, gestionnaires, retours, sons par `play_batch`, éclats de `destruction.fracture` | `E/src/events/**`, `E/src/feedback/**`, `E/shaders/events/**`, `E/tests/evenements_*.rs` | `E/shaders/manifest.toml` (ses entrées) | `particules-instances-et-horloge` ; R-PTC-7 pour l'essai de contrat | essais du §3.27 ter (événements, retours, sons, éclats) |
| `particules-rendu` | module `effects_render` : rendeurs, rubans, culture, chemins A B C, mouvement, distorsion, décalques sur personnages par `DecalRequest`, vues de diagnostic, fait de vue | `R/src/**` sauf `R/src/lib.rs`, `R/src/lighting/**`, `R/src/screen/**` ; `R/shaders/**` sauf `R/shaders/lighting/**`, `R/shaders/screen/**` ; `R/tests/rendu_*.rs` | précisions R-PTC-1 au texte de `014` | `particules-instances-et-horloge` ; R-PTC-1 | `ribbon_reference_image`, `effect_drawn_twice_reads_its_own_words`, `smoke_same_look_camera_moving_or_still`, `prep-rendu-adaptatif` |
| `particules-transparence-extinction` | méthode `extinction_grid` et ses réglages | `crates/t3dd_transparency/src/extinction/**`, `crates/t3dd_transparency/shaders/extinction/**` (cédés par `024`, lot L16) | `crates/t3dd_transparency/src/methods.rs` de `024` (une ligne : la variante `ExtinctionGrid`) ; une ligne `mod` dans `crates/t3dd_transparency/src/lib.rs` | lot L0 de `024` (crate `t3dd_transparency`) ; R-PTC-2 (accordée) | `extinction_order_independent`, `extinction_matches_sorted_reference`, `prep-oit-particules` |
| `particules-lumiere` | éclairage par particule (`sample_lights`), auto-ombrage, lumières et décalcomanies passagères (`add_transient`), choix et fusion | `R/src/lighting/**`, `R/shaders/lighting/**`, `R/tests/lumiere_*.rs` | `R/shaders/manifest.toml` (ses entrées) | `particules-rendu` ; `eclairage-matieres-L3-lumieres-et-arbre` de `015` ; R-PTC-3 (accordée) ; le lot neuf du socle « miroir Slang de Philox » (DEC-360) | `particle_lights_draw_nothing`, `particle_decals_draw_nothing`, `prep-lumiere-particules-grille`, `prep-lumieres-effets` |
| `particules-effets-d-ecran` | passes à l'ancre `screen_effects`, commandes `effects.screen.*` | `R/src/screen/**`, `R/shaders/screen/**`, `R/tests/ecran_*.rs` | `R/shaders/manifest.toml` (ses entrées) | `particules-rendu` ; lot L18 de `024` (ancre) | `screen_effect_costs_nothing_when_idle`, coût publié |
| `particules-budget` | budgets, régulateur, quatre niveaux, profils, visibilité, répartiteur | `E/src/budget/**`, `E/src/scaling/**`, `E/src/offload/**`, `E/tests/budget_*.rs` | — | `particules-rendu` | essais du §3.51 bis, `prep-budget-effets`, `prep-effets-cpu-gpu` |
| `particules-grille-fumee` | sous-module `effects_grid` : grilles emboîtées, combustion, rendu des volumes, version processeur | `G/src/**` sauf `G/src/lib.rs` et `G/src/bricks/**` ; `G/shaders/**` sauf `G/shaders/bricks/**` ; `G/tests/grille_*.rs` | — | `particules-rendu`, `particules-transparence-extinction` ; le lot neuf du socle « miroir Slang de Philox » (DEC-360) | essais du §3.44 ter (grille), mire « feu » |
| `particules-grille-briques` | voie B | `G/src/bricks/**`, `G/shaders/bricks/**`, `G/tests/briques_*.rs` | `G/src/lib.rs` (sa ligne `mod`) ; `G/shaders/manifest.toml` (ses entrées) | `particules-grille-fumee` ; résultat de `prep-fumee-clipmap-briques` | `bricks_decided_by_gpu_only`, `bricks_pool_full_is_said` |
| `particules-fluides` | sous-module `effects_fluid` | `F/src/**` sauf `F/src/lib.rs` ; `F/shaders/**` ; `F/tests/**` | — | `particules-rendu` ; le lot neuf du socle « miroir Slang de Philox » (DEC-360) | `mpm_fixed_point_same_bits`, `prep-fluide-mpm` |
| `particules-caches` | formats, décodeur, écrivain d'outil, import de `.particles.json` et de VDB | `C/src/**` sauf `C/src/lib.rs` ; `C/tests/**` ; `I/src/translators/particles_json.rs`, `I/src/translators/vdb.rs` (dans `t3dd-import` de `018`) | `I/Cargo.toml` (la ligne `vdb-rs`) et `I/src/translators/mod.rs` (`mod particles_json;`, `mod vdb;` et leur enregistrement), lignes partagées nommées par `018/016` ligne 233 | `particules-instances-et-horloge` ; R-PTC-8 (accordée) ; lot `registre-cuisson-import` de `018` | essais du §3.44 ter (cache), `prep-cache-volume` |
| `particules-outils-et-editeur` | module `effects_tools` (aperçu, cuisson, capture) ; panneau « Effets » de l'éditeur | `T/src/**` sauf `T/src/lib.rs` ; `T/tests/**` ; `crates/t3dd_editor/src/effects/**` | `crates/t3dd_editor/src/session.rs` (une ligne `PanelId`) ; `crates/t3dd_editor/src/shell.rs` (les deux entrées grisées deviennent actives) | `particules-budget`, `particules-caches` | essais du panneau ; `bake_same_bytes_twice` |
| `particules-meteo-et-eclairs` | effets fournis (§3.27 bis), module `lightning_path` | `E/assets/**` sauf `E/assets/stages/**`, `L/src/modules/lightning.rs`, `E/tests/meteo_*.rs` | `L/src/modules/mod.rs` (sa ligne) | `particules-collision`, `particules-evenements-et-retours` ; le lot neuf du socle « miroir Slang de Philox » (DEC-360) | `lightning_same_shape_from_seed`, `prep-meteo` |
| `particules-export-web` | correspondance vers Trillion3D, `effects.export.report` | `crates/t3dd_export_web/src/effects/**` | `crates/t3dd_export_web/src/lib.rs` (sa ligne `mod`) | `particules-langage` ; R-PTC-12 | `export_report_lists_every_loss` |
| `particules-canaux` | canaux de données (§3.23 bis) : sorte `effect_channel`, écrivains par worker, fusion stable, envoi, élimination par les vues, modules `channel_spawn` et `to_channel`, opération `chan k`, commandes `effects.channel.*` | `E/src/channels/**`, `E/shaders/channels/**`, `L/src/modules/channel.rs`, `E/tests/canaux_*.rs` | `L/src/modules/mod.rs` (sa ligne) ; `E/shaders/manifest.toml` (ses entrées) ; `E/src/commands/mod.rs`, `E/src/settings/mod.rs` (sa ligne `mod`) | `particules-evenements-et-retours` ; R-PTC-8 (extension) | essais de §12.3 du lot ; `bench/particules` série « canal » lancée une fois |
| `particules-etapes` | étapes de l'auteur (§3.10 bis) : `StageDoc`, compilation, grilles de l'auteur, grille de voisinage, noyaux `effects_stage` et `effects_neighbor_build`, version processeur des étapes, `effects.stages.status`, trois effets d'exemple | `L/src/stages/**`, `E/src/stages/**`, `E/shaders/stages/**`, `E/tests/etapes_*.rs`, `E/assets/stages/**` | `E/shaders/manifest.toml` (ses entrées) ; `E/src/commands/mod.rs`, `E/src/settings/mod.rs` (sa ligne `mod`) | `particules-noyaux-simulation`, `particules-processeur` ; R-PTC-5 (somme préfixe et tri par base sans attente active) | essais de §12.3 du lot ; `prep-etapes-voisinage` lancé |
| `particules-bancs` | bancs de §12.2 qui touchent le code du moteur ; `bench/particules`, `bench/scene-effets` | `bench/particules/**`, `bench/scene-effets/**`, `bench/prep-*` de ce design | — | les lots qu'ils mesurent | fiches et résultats publiés (machine, commande, commit) |
| `particules-exemple` | `examples/p6-effets` | `examples/p6-effets/**` | — | `particules-budget`, `particules-meteo-et-eclairs` | l'exemple se lance et se pilote depuis le terminal |

**Contrôle de disjonction** (fait sur ce tableau) : `E/shaders/core/**`, `E/shaders/collision/**`,
`E/shaders/events/**` sont trois répertoires distincts ; `R/src/lighting/**` et `R/src/screen/**` sont
exclus de `particules-rendu` ; `G/src/bricks/**` et `G/shaders/bricks/**` sont exclus de
`particules-grille-fumee` ; `L/src/modules/lightning.rs`, `L/src/modules/channel.rs` et `L/src/stages/**` sont exclus de
`particules-langage` ; `E/assets/stages/**` est exclu de `particules-meteo-et-eclairs` ; `E/src/channels/**`
et `E/src/stages/**` sont deux répertoires distincts, et leurs commandes y vivent ; les têtes de
crate sont à `particules-crates` seul.

**Les bancs préparatoires** qui ne touchent que des appels de plateforme ou des bibliothèques tierces
(`prep-tri-gpu-apple`, `prep-compactage-stable` sur les noyaux de `010`) peuvent partir avant la porte
(« Mesurer avant la porte ») ; ils sont écrits par l'agent de mesures.

**La porte du code.** Aucun code avant que la tête de ce design porte `Statut : VALIDÉ` (contrôle de
`tools/check.sh conformity`). L'ordre de départ vient de `docs/specs/A-FAIRE-DANS-L-ORDRE.md`.

## Réglages obligatoires

Le mainteneur a demandé ces réglages. Sa décision du 30 décembre 2026 : chaque réglage dont la fonction n'est pas finie entre dans la spec de sa fonction. Le lot qui code la fonction livre aussi ses réglages.

- Chaque ligne est une exigence. Le défaut écrit ici fait foi, même si le code en a un autre aujourd'hui.
- Chaque réglage suit la règle 10 : un nom stable, un type, une unité, des bornes, une aide, un essai. L'éditeur, le terminal et une IA le changent.
- « À chaud : oui » vient de REG-7. Un réglage qui ne peut pas l'être écrit sa raison dans cette ligne.
- Un nom de réglage dans la première colonne existe déjà, dans une spec ou dans le code. La ligne le complète : aucun second réglage ne se crée.
- « auto » veut dire que le moteur choisit et que la personne garde le dernier mot.

### Éditeur, vue 3D

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Recul de la caméra sur un effet** | choisir la distance de caméra devant un effet choisi | auto | personne | oui | tout | (issue 331) |
| **Effets figés** | arrêter les effets, montrer leurs aides et leur niveau de détail | non | personne | oui | tout | spec 026 (issue 331) |

### Éditeur, filtres d'affichage de la vue

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Effets et particules** | montrer ou cacher les effets et leurs champs de force | montrés | personne | oui | tout | spec 026 (issue 332) |

### Éditeur, contenus du projet

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Recherche des effets liés** | borner le nombre d'effets cherchés autour d'un changement | 50 | personne | oui | tout | spec 026 (issue 334) |

### Rendu, lumière et image

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Fumée et feu en volume** | permettre volumes, leur ombre et leur mélange | non | projet | oui | tout | spec 026 (issue 341) |
| **Découpe des particules** | choisir la forme des découpes de particules | auto | projet | oui | tout | spec 026 (issue 341) |
| **Fumée et feu, valeurs avancées** | choisir pas, ombres, finesse et mémoire | selon le palier | projet, scène, plateforme | oui | tout | spec 026 (issue 341) |

### Paliers de qualité et appareils

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Particules par palier** | choisir niveau, quantité créée, tri et lumière des particules | par palier | projet, personne, plateforme | oui | tout | spec 026 (issue 342) |
| **Fumées par palier** | choisir pas, ombres et finesse des fumées | par palier | projet, personne | oui | tout | spec 026 (issue 342) |

### Particules, effets et images plates

**But (issue 349), à prouver par un essai** : La personne règle l'atelier d'effets et le coût permis. Les images plates servent aux jeux en deux dimensions.

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Lecture automatique** | jouer l'effet dès l'ouverture | oui | personne | oui | tout | spec 026 (issue 349) |
| **Compilation automatique d'un effet** | compiler à chaque changement | oui | personne | oui | tout | spec 026 (issue 349) |
| **Effet remis au début** | recommencer après un changement, aussi en pause, et avec les effets liés | oui | personne | oui | tout | spec 026 (issue 349) |
| **Vitesses de lecture proposées** | choisir la liste des vitesses | 1, 1/2, 1/4, 1/10 | projet | oui | tout | (issue 349) |
| **Vue tournante de l'effet** | faire tourner la vue et déplacer l'effet | non | personne | oui | tout | (issue 349) |
| **Aides de la vue d'un effet** | montrer boîte, axes, grille et fond | grille | personne | oui | tout | spec 026 (issue 349) |
| **Parties éteintes cachées** | cacher les parties éteintes d'un effet | non | personne | oui | tout | (issue 349) |
| **Affichage de la pile d'un effet** | choisir notes, catégories, aide et noms au loin | livré | personne | oui | tout | (issue 349) |
| **Couleurs et raccourcis du graphe d'effets** | choisir couleurs, mots et raccourcis | livrés | personne | oui | tout | (issue 349) |
| **Modèles d'effets** | choisir effet vide, module, courbe et guide de départ | livrés | projet | oui | tout | spec 026 (issue 349) |
| **Matières de départ des effets** | choisir matière d'image, de ruban, de forme et de marque | livrées | projet | oui | tout | spec 026 (issue 349) |
| **Règles de contrôle des effets** | choisir les règles et leur gravité | livrées | projet | oui | tout | spec 026 (issue 349) |
| **Effet cuit en images** | choisir la qualité de l'effet transformé en images | haute | personne | oui | tout | (issue 349) |
| **Courbes d'un effet** | accrocher les clés et choisir les pistes ajoutées | oui | personne | oui | tout | (issue 349) |
| **Paliers des effets** | nommer les paliers de quantité | cinq | projet | oui | tout ; DEC-348 garde « cinq » ; l'issue 349 demandait « quatre » | spec 026 (issue 349) |
| **Budget par famille d'effets** | choisir famille, distance et nombre permis | aucun | projet | oui | tout | spec 026 (issue 349) |
| **Retard de calcul permis** | accepter une image de retard pour aller plus vite | auto | projet | oui | tout | spec 026 (issue 349) |
| **Pas de temps borné d'un effet** | empêcher un grand saut après une image lente | oui | projet | oui | tout | spec 026 (issue 349) |
| **Précision et tri des effets** | choisir précision, tri, mouvement et couverture | auto | projet | oui | tout | spec 026 (issue 349) |
| **Effets loin de l'origine** | garder la précision dans un très grand monde | oui | projet | oui | tout | spec 026 (issue 349) |
| **Effets qui lisent une forme** | choisir nombre d'os, précision et formes déformées | auto | projet | oui | tout | spec 026 (issue 349) |
| **Effets et chocs** | choisir la façon de chercher un choc | image, puis monde | projet | oui | tout | spec 026 (issue 349) |
| **Types de données ajoutés aux effets** | déclarer des types du projet | aucun | projet | oui | tout | (issue 349) |
| **Particules les plus nombreuses** | borner le nombre et prévenir | auto | projet | oui | tout | spec 026 (issue 349) |
| **Particules, valeurs avancées** | choisir nombre, réserve, tri et calcul en parallèle | auto | projet, plateforme | oui | tout | spec 026 (issue 349) |
| **Particules sur la carte, valeurs avancées** | choisir réserves, lots et lecture en retour | auto | projet, plateforme | oui | tout | spec 026 (issue 349) |
| **Traînées, lumières et formes des particules** | choisir finesse et distance | selon le palier | projet, plateforme | oui | tout | spec 026 (issue 349) |
