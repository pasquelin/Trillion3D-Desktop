# Tissu et vêtements — 4. API publique ; 5. Modèle d'exécution ; 6. Mémoire ; 9. Commandes, événements, réglages

Partie de la spec `003-tissu-et-vetements-sommaire-et-validation.md`.

## 4. API publique

Aucune générique publique ; types en données simples ; handles générationnels.

```rust
/// A garment worn by an entity, or a piece of set cloth. Plain data: handles only.
pub struct ClothInstance {
    pub asset: AssetHandle,            // sort `garment`
    pub bound_to: Option<Entity>,      // skinned character, bone carrier or any placed entity
    pub outfit_slot: Option<u8>,       // piece index when the garment belongs to an outfit
    pub overrides: ClothOverridesHandle, // per-instance blend, scales, priority
    pub flags: ClothInstanceFlags,     // visible, simulate, self_contact, use_cache
}

/// An outfit on a character: a list of garment pieces with their layer ranks.
pub struct OutfitInstance {
    pub outfit: AssetHandle,           // sort `outfit`
    pub size: ClothSize,               // Named(u8) or Continuous (driven by body shape weights)
}

/// What the cloth system reports for one instance, read by `cloth.status`.
pub struct ClothInstanceStatus {
    pub path: ClothPath,               // Gpu, GpuWorkgroup, GpuAsync, Hetero, Web, Cpu
    pub state: ClothState,
    pub sim_level: u8,
    pub sim_vertices: u32,
    pub contact: ContactMode,          // Capsules, Exact
    pub layer_rank: u8,
    pub resets: u32,
}

pub enum ClothPath { Gpu, GpuWorkgroup, GpuAsync, Hetero, Web, Cpu }
pub enum ClothState { Simulated, Blending, SkinOnly, Asleep, Cached, BakedBones, Off }
pub enum ContactMode { Capsules, Exact }
pub enum ClothSize { Named(u8), Continuous }
```

### 4.1 Codes d'erreur

| Code | Quand |
|---|---|
| `cloth.bind_target_not_cooked` | le maillage du porteur n'est pas celui de la recette (`bind_to`) |
| `cloth.bind_topology_changed` | le corps a changé de topologie depuis la cuisson ; recuisson lancée |
| `cloth.outfit_skeleton_mismatch` | tenue faite pour un autre squelette |
| `cloth.size_unknown` | taille nommée absente de l'asset ; la plus proche s'applique |
| `cloth.cache_mismatch` | cache fait pour un autre vêtement ou un autre niveau |
| `cloth.path_blocked` | chemin forcé que la carte ne porte pas ; le chemin choisi est dit |
| `cloth.module_absent` | commande `cloth.*` sans le module `cloth` (`163`) |
| `cook.cloth_invalid_mesh` | maillage non variété, triangles dégénérés ; le rapport donne les indices |
| `cook.cloth_free_island` | avertissement : îlot libre sans distance maximale ni attache (§3.5) |
| `cook.cloth_no_body` | avertissement : ni corps de collision ni arrière-butée (§3.5) |
| `cook.cloth_pressure_needs_closed` | pression demandée sur un vêtement ouvert (§3.13) |
| `cook.cloth_seam_open` | couture dont les longueurs diffèrent au-delà de la tolérance de la recette |

## 5. Modèle d'exécution

| Où | Quoi | Quand |
|---|---|---|
| tâche parallèle du processeur, phase `publish` | écrit les changements d'instance (apparition, état, tenue, réglages) dans un tampon d'envoi | seulement s'il y a un changement |
| tâche de service | importance, budget, choix de l'état et du niveau (§3.22) | chaque image où un vêtement est actif |
| carte, graphe de `012` | passes du §3.10, au pas fixe ; `cloth_write` à l'image | chaque image où un vêtement est actif |
| file de calcul asynchrone | simulation, si la carte la porte (chemin `gpu_async`) | idem |
| tâches du processeur | repli `cpu` : une tâche par couleur et par lot de sommets | idem, sous le répartiteur de DEC-173 |
| tâche de fond | relit le tampon d'enregistrement d'un cache, hors de l'image | pendant un enregistrement |
| programme de cuisson | tout `t3dd_cloth_cook`, drapé et cuisson de foule compris | à la cuisson, incrémentale |

Aucune lecture de la carte vers le processeur dans l'image : l'état de sommeil et les compteurs de
diagnostic se lisent avec une image de retard, sans attente. Aucune I/O dans une image (D13).

## 6. Mémoire

| Bloc | Taille | Réservé |
|---|---|---|
| données cuites par niveau (maillage, couleurs, masques, liaison : 12 octets par sommet de rendu en liaison simple, 28 en liaison à trois triangles) | niveaux voulus, sous le budget unique de `017` | par le flux, à la demande |
| état des sommets simulés | `cloth.sim.vertices_max` × 64 octets (position, position du pas précédent, vitesse, cible animée, prédiction, borne de contact, compteur) | au gel |
| paires de contact | `cloth.contact.pairs_max` × 8 octets (deux indices) | au gel |
| grille de hachage | `cloth.contact.hash_cells` × 4 octets | au gel |
| tampon d'enregistrement d'un cache | `cloth.cache.record_buffer_mb` | au départ d'un enregistrement |
| table du duvet | taille de la recette `fuzz_ltc_table` | au chargement du module `material_fuzz` |

Ces réserves déclarent leur catégorie à l'enveloppe de mémoire de `369` (`memory(category = "cloth",
class = flexible)`). Une baisse du budget lu réduit d'abord les niveaux de simulation, puis passe des
vêtements à la peau, jamais un refus du pilote. Essai : `cloth_memory_follows_the_envelope`.

## 9. Surface de commande

### 9.1 Lectures

| Commande | Rend |
|---|---|
| `cloth.status {entity?}` | chemin, état, niveau, sommets simulés, mode de contact, rang, remises à zéro ; raison d'un repli |
| `cloth.asset.info {asset}` | niveaux, sommets, couleurs par niveau, masques, matière, rang, épaisseur, tailles, octets de liaison |
| `cloth.fabric.get {asset, zone?}` | matière : curseurs et valeurs physiques |
| `cloth.pattern.get {asset}` | panneaux, coutures, placement |
| `cloth.outfit.get {entity}` | pièces, rangs, taille |
| `cloth.cost {entity?}` | ms par passe (une image de retard), par instance si demandé |
| `cloth.memory {entity?}` | octets par bloc du §6 |
| `cloth.lod.status {entity}` | couverture, niveau, état, raison (budget, distance, sommeil) |
| `cloth.budget` | sommets et paires utilisés, vêtements coupés par le budget |

### 9.2 Actions

| Commande | Effet |
|---|---|
| `cloth.attach {entity, asset, target}` | attache un vêtement à un porteur |
| `cloth.detach {entity}` | retire le vêtement |
| `cloth.instance.set {entity, field, value}` | change un champ d'instance : `blend`, `wind_scale`, `max_distance_scale`, `gravity_scale`, `priority`, `simulate`, `stiffness_scale` (étirement et flexion), `damping_scale`, `pressure_scale`, `collide` (`body`, `world`, `off`), `self_contact` ; la valeur multiplie celle de l'asset, sans recuisson |
| `cloth.outfit.set {entity, outfit, size?}` | pose une tenue ; taille nommée ou continue |
| `cloth.state.force {entity, state}` | force un état ; `null` rend la main |
| `cloth.lod.force {entity, level}` | force un niveau de simulation ; `null` rend la main |
| `cloth.path.force {path}` | force un chemin du §3.9 (bancs) |
| `cloth.sim.play`, `cloth.sim.pause`, `cloth.sim.step`, `cloth.sim.reset {entity?}` | contrôle de la simulation ; `reset` remet à l'état animé |
| `cloth.teleport {entity}` | téléportation explicite (§3.19) |
| `cloth.fabric.set {asset, zone?, field, value}` | change la matière (transaction de l'éditeur) |
| `cloth.paint.stroke {asset, channel, stroke}` | une touche de pinceau ou de dégradé sur un canal (§3.5) |
| `cloth.paint.fill {asset, channel, selection, value}` | remplit une sélection |
| `cloth.paint.smooth {asset, channel, selection, passes}` | lisse un canal |
| `cloth.pattern.seam.set {asset, seam, segments}` | change une couture |
| `cloth.cook.drape {asset, mode?}` | relance le drapé |
| `cloth.cook.crowd {asset, clips, export_training?}` | relance la cuisson de foule |
| `cloth.cache.record.start {entities, name}`, `cloth.cache.record.stop` | enregistre un cache |
| `cloth.cache.seek {entity, time}` | place un cache (hors piste) |

### 9.3 Diagnostic

`cloth.debug.view {mode}` : `max_distance`, `backstop`, `pressure`, `attachments`, `anim_drive`, `stiffness`, `colours`,
`contacts`, `layers`, `stretch`, `wind`, `binding`, `state`, `sim_mesh`, `off`. Les vues sont
dessinées par l'éditeur ; dans le jeu livré, elles sont absentes.

### 9.4 Événements

| Événement | Quand |
|---|---|
| `cloth.path_chosen` | au démarrage, avec la raison |
| `cloth.state_changed` | un état change (niveau, budget, sommeil, commande) |
| `cloth.reset` | remise à zéro d'un vêtement, avec la cause (`non_finite`, `stretch`, `teleport`, `command`) |
| `cloth.budget_reduced` | le répartiteur baisse le budget ; vêtements touchés |
| `cloth.contact_pairs_dropped` | des paires tombent pendant `cloth.events.pairs_frames` images |
| `cloth.bind_failed` | attache impossible, avec le code |

### 9.5 Exemples d'appels

```
cloth.status {entity: 42}
→ {path: "gpu", state: "simulated", sim_level: 0, sim_vertices: 6120,
   contact: "exact", layer_rank: 3, resets: 0}

cloth.outfit.set {entity: 42, outfit: "tenue/hiver", size: "continuous"}
setting.set {name: "cloth.contact.self", value: true}
cloth.paint.fill {asset: "veste", channel: "max_distance", selection: "col", value: 0.0}
```

### 9.6 Réglages

Tous déclarés par la dérivation `Settings` de `163`, avec défaut et origine. Groupe `characters` de
`369`. Valeurs par niveau au §9.7. Constantes gardées en dur : aucune.

| Réglage | Défaut | Origine | Sens |
|---|---|---|---|
| `cloth.sim.step_hz` | 60 | spec ; à mesurer, `bench/tissu-solveur` | pas fixe |
| `cloth.sim.max_steps_per_frame` | 4 | à mesurer | pas au plus par image |
| `cloth.sim.substeps`, `cloth.sim.substeps_max` | 1, 4 | à mesurer | sous-pas |
| `cloth.sim.substep_speed_mps` | 3,0 | à mesurer | vitesse de racine qui monte les sous-pas |
| `cloth.sim.iterations` | par niveau | à mesurer | itérations par pas |
| `cloth.sim.chebyshev_rho` | 0,9 | à mesurer | accélération ; 0 l'éteint |
| `cloth.sim.vertices_max` | par niveau | à mesurer, `bench/tissu-solveur` | sommets simulés par image |
| `cloth.sim.cpu_vertices_max` | 4096 | à mesurer | repli processeur |
| `cloth.sim.workgroup_vertices_max` | à mesurer | `bench/tissu-solveur` | seuil du chemin `gpu_workgroup` |
| `cloth.sim.tether_scale` | 1,0 | spec | échelle des attaches longue portée |
| `cloth.sim.pressure` | 0 (Pa) | spec : aucune pression sans demande de l'asset | pression d'un vêtement fermé ; multipliée par l'asset et le masque `pressure_scale` |
| `cloth.sim.multires` | par niveau | à mesurer, `bench/tissu-solveur` | départ du niveau fin par le niveau grossier (§3.12.1) |
| `cloth.sim.multires_fine_iterations` | 3 | à mesurer | itérations du niveau fin après le départ grossier |
| `cloth.sim.persistent_kernel` | `off` | à mesurer (§3.10.1) | noyau persistant, permis seulement si l'API garantit la progression des groupes |
| `cloth.layers.strict_order` | `false` | spec ; à mesurer, `bench/tissu-couches` | ordre strict rang par rang au lieu de la coloration commune |
| `cloth.render.binding` | par niveau | à mesurer, `bench/tissu-niveaux` (FLIP) | `single` (12 octets) ou `multi` (28 octets) |
| `cloth.sim.max_stretch` | 1,1 | à mesurer | étirement au-delà duquel un sous-pas s'ajoute |
| `cloth.sim.reset_stretch_ratio` | 5,0 | CL-4, à mesurer | remise à zéro |
| `cloth.sim.reset_blend_frames` | 8 | à mesurer | fondu après remise à zéro |
| `cloth.sim.inertia_linear_scale`, `cloth.sim.inertia_angular_scale` | 1,0, 1,0 | spec (physique entière) | part du mouvement de la racine |
| `cloth.sim.max_root_speed_mps`, `cloth.sim.max_root_accel_mps2` | éteint, éteint | spec | bornes |
| `cloth.sim.teleport_m`, `cloth.sim.teleport_deg` | 3,0, 90 | spec ; à mesurer | téléportation |
| `cloth.sim.sleep_motion_mm`, `cloth.sim.sleep_frames`, `cloth.sim.sleep_speed_mps` | 0,5, 30, 0,005 | à mesurer | sommeil |
| `cloth.sim.offscreen_frames` | 30 | à mesurer | coupure hors de la vue |
| `cloth.collide.skin_thickness_mm` | 2,0 | à mesurer | épaisseur de peau |
| `cloth.collide.world` | par niveau | spec | décor proche |
| `cloth.collide.world_radius_m` | 2,0 | à mesurer | portée du décor |
| `cloth.contact.exact` | par niveau | spec | contact par décalage géométrique |
| `cloth.contact.radius_mm` | 2,0 | à mesurer ; OGC publie 5 mm | rayon par défaut |
| `cloth.contact.self` | par niveau | spec | contact contre soi |
| `cloth.contact.self_ignore_ring` | 2 | à mesurer | voisins ignorés |
| `cloth.contact.pairs_max` | par niveau | à mesurer, `bench/tissu-contact` | paires par image |
| `cloth.contact.hash_cells` | par niveau | à mesurer | cellules de la grille |
| `cloth.contact.untangle_steps` | 20 | à mesurer | dégagement |
| `cloth.wind.air_density` | 1,225 | physique (kg/m³, air au niveau de la mer) | densité de l'air |
| `cloth.water.drag_scale` | 1,0 | à mesurer | traînée dans l'eau |
| `cloth.lod.sim_fine_px` | par niveau | à mesurer, `bench/tissu-niveaux` | seuil du niveau fin |
| `cloth.lod.skin_below_px` | par niveau | à mesurer | passage à la peau |
| `cloth.lod.blend_frames` | 10 | à mesurer | fondu d'état et de niveau |
| `cloth.lod.transition_max_offset_mm` | 1,0 | à mesurer | écart admis au passage |
| `cloth.cache.max_error_mm` | 0,5 | à mesurer | erreur du cache |
| `cloth.cache.record_buffer_mb` | 64 | à mesurer | tampon d'enregistrement |
| `cloth.cache.prefetch_s` | 1,0 | à mesurer | avance de lecture, par `017` |
| `cloth.film.substeps` | 4 | à mesurer | sous-pas par échantillon d'obturateur |
| `cloth.film.warmup_s` | 2,0 | à mesurer | préchauffage déclaré à `367` |
| `cloth.rt.refit` | `awake_only` | spec | réajustement de l'arbre des rayons |
| `cloth.events.pairs_frames` | 30 | spec | seuil de l'événement |
| `cloth.test.drape_tolerance_mm` | 1,0 | à mesurer | tolérance de l'essai de cadence |
| `cloth.test.volume_tolerance` | 0,02 | à mesurer | écart de volume admis par l'essai de pression (part du volume de repos) |
| `cloth.cook.drape_steps` | 240 | à mesurer, `bench/tissu-cuisson` | pas de couture du drapé |
| `cloth.crowd.bones_max` | 16 | à mesurer, `bench/tissu-foule` | os ajoutés par vêtement de foule |
| `material.fuzz.enabled` | par niveau | spec | classe du duvet servie ou remplacée par la base |

Réglages par vêtement dans l'asset (inspecteur) : matière par zone, rang, épaisseur, `self_contact`,
`priority`, coefficients du vent par côté, `body_proxy`, niveaux de simulation.

Valeurs de recette (`018` §3.51) : `sim_mesh`, `sim_vertices`, `fabric`, `zones`, `layer`,
`thickness_mm`, `bind_to`, `body_proxy`, `drape`, `size_shapes`, `crowd_clips`, `mask_attributes`.

### 9.7 Valeurs par niveau (`369`, groupe `characters`)

| Réglage | `minimal` | `low` | `medium` | `high` | `unbounded` |
|---|---|---|---|---|---|
| `cloth.sim.vertices_max` | 4 096 | 16 384 | 65 536 | 262 144 | 1 048 576 |
| `cloth.sim.iterations` | 2 | 4 | 6 | 8 | 20 |
| `cloth.contact.exact` | non | non | non | oui | oui |
| `cloth.contact.self` | non | non | non | oui | oui |
| `cloth.collide.world` | non | non | oui | oui | oui |
| `cloth.contact.pairs_max` | 0 | 0 | 0 | 131 072 | 1 048 576 |
| `cloth.contact.hash_cells` | 0 | 0 | 0 | 65 536 | 262 144 |
| `cloth.lod.sim_fine_px` | 600 | 400 | 250 | 150 | 0 |
| `cloth.lod.skin_below_px` | 200 | 120 | 60 | 30 | 0 |
| `material.fuzz.enabled` | non | oui | oui | oui | oui |
| `cloth.sim.multires` | non | non | non | oui | oui |
| `cloth.render.binding` | `single` | `single` | `single` | `multi` | `multi` |

Toutes les valeurs sont **à mesurer** (`bench/tissu-solveur`, `bench/tissu-contact`,
`bench/tissu-niveaux`) ; elles s'écrivent une fois dans la déclaration (`369` §3.5) et l'essai
`level_values_match_the_spec_table` compare les deux.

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
| **Tissu de l'aperçu** | simuler, mettre en pause, montrer seul ou cacher le tissu | simulé | personne | oui | tout | spec 376 (issue 331) |

### Éditeur, préférences

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Sommets visés pour un tissu** | choisir le nombre de sommets de chaque niveau | 3 niveaux | projet | oui | tout | spec 376 (issue 333) |

### Textures et matières

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Matière de peinture d'un tissu** | choisir la matière qui montre la peinture | livrée | projet | oui | tout | spec 376 (issue 343) |

### Physique, collisions et tissu

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Vue du tissu** | montrer patron plat, forme 3D, coutures, arêtes et mesures | forme 3D | personne | oui | tout | spec 376 (issue 344) |
| **Fenêtre du tissu** | choisir la souris et l'éditeur ouvert | livrés | personne | oui | tout | spec 376 (issue 344) |
| **Peinture du tissu** | choisir valeurs, opacité et faces cachées | 0 à 100 | personne | oui | tout | spec 376 (issue 344) |
| **Tissu contre le décor** | choisir le nombre de formes et la marge | 16 | projet | oui | tout | spec 376 (issue 344) |
| **Tissu remis au départ** | remettre le tissu au début d'un essai | oui | personne | oui | tout | spec 376 (issue 344) |
| **Tissu, valeurs avancées** | choisir pas, essais, vent et contacts | livrées | projet, scène | oui | tout | spec 376 (issue 344) |
| **Vue du tissu, valeurs avancées** | choisir points, vitesses, normales et couleurs | éteinte | personne | oui | tout | spec 376 (issue 344) |
