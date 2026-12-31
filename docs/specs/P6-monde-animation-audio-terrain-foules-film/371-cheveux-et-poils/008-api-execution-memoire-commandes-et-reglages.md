# Cheveux et poils — 4. API publique ; 5. Modèle d'exécution ; 6. Mémoire ; 9. Commandes, événements, réglages

Partie du design `003-cheveux-et-poils-sommaire-et-validation.md`.

## 4. API publique

Aucune générique publique ; types en données simples ; handles générationnels.

```rust
/// A groom on an entity. Plain data: handles only.
pub struct HairInstance {
    pub asset: AssetHandle,          // sort `hair`
    pub bound_to: Option<Entity>,    // entity carrying the skinned mesh or geometry cache
    pub group_overrides: GroupOverridesHandle,
    pub flags: HairInstanceFlags,    // visible, cast_shadow, simulate, use_cache
}

/// What the renderer reports for one instance, read by `hair.status`.
pub struct HairInstanceStatus {
    pub path: HairPath,              // Raster64, Raster32, HwLines, CardsOnly
    pub strands_drawn: u32,
    pub strands_total: u32,
    pub width_scale: f32,
    pub form_per_group: FormList,    // strands, cards, mesh, off
    pub sim_state: SimState,         // Active, Asleep, SkinOnly, Cache
    pub pages_resident: u32,
    pub pages_wanted: u32,
}

pub enum HairPath { Raster64, Raster32, HwLines, CardsOnly }
pub enum SimState { Active, Asleep, SkinOnly, Cache, Off }
```

### 4.1 Codes d'erreur

| Code | Quand |
|---|---|
| `hair.bind_target_not_cooked` | le maillage cible n'est pas dans la recette (§3.7) |
| `hair.bind_topology_changed` | le maillage a changé de topologie depuis la cuisson ; recuisson lancée |
| `hair.fur_module_absent` | recette `fur` sans le module `hair_fur` |
| `hair.form_unavailable` | forme demandée absente de l'asset (pas de cartes cuites, par exemple) ; la forme la plus proche s'affiche |
| `hair.cache_mismatch` | cache animé fait pour une autre chevelure |
| `hair.path_blocked` | chemin forcé que la carte ne porte pas ; le chemin choisi est dit |
| `cook.hair_invalid_curves` | courbes vides, points invalides, guides orphelins ; le rapport donne les indices |

## 5. Modèle d'exécution

| Où | Quoi | Quand |
|---|---|---|
| tâche parallèle du processeur, phase `publish` | écrit les changements d'instance (apparition, attache, réglages, forme) dans un tampon d'envoi | seulement s'il y a un changement |
| carte, graphe de `012` | passes du §3.10 | chaque image où quelque chose a changé |
| file de calcul asynchrone | simulation et volume de densité, si la carte la porte | idem |
| tâche de service | demandes de pages au flux de `017` (préfixe voulu par instance) | à un changement de préfixe |
| programme de cuisson | tout `t3dd_hair_cook` | à la cuisson, incrémentale |

Aucune lecture de la carte vers le processeur, sauf les compteurs de diagnostic, lus avec une image de
retard et seulement quand une commande les demande. Aucune I/O dans une image (D13).

## 6. Mémoire

| Bloc | Taille | Réservé |
|---|---|---|
| pages de brins | préfixes voulus, sous le budget unique de `017` | par le flux, à la demande |
| points interpolés de l'image | borne `hair.raster.segments_max` × 16 octets (position et vitesse) | au gel |
| guides simulés | borne `hair.sim.points_max` × 48 octets (positions, vitesses, orientations) | au gel |
| visibilité | 8 octets par pixel (un échantillon) ; ou trois couches de 8 octets dans les tuiles occupées, `hair.raster.tile_atlas_fraction` de l'écran | au gel et au changement de taille d'écran |
| volumes de densité | `hair.density.resolution`³ × 2 octets par chevelure active, borne `hair.density.volumes_max` | au gel |
| table de fibre | taille de la recette `hair_fiber_table` | au chargement du module |

Toutes ces réserves déclarent leur catégorie à l'enveloppe de mémoire de `369` (`memory(category =
"hair", class = flexible)`). Une baisse du budget lu réduit d'abord les préfixes, puis les volumes,
puis passe aux cartes, jamais un refus du pilote. Essai : `hair_memory_follows_the_envelope`.

## 9. Surface de commande

### 9.1 Lectures

| Commande | Rend |
|---|---|
| `hair.status {entity?}` | chemin, brins dessinés et totaux, épaisseur, forme par groupe, état de simulation, pages résidentes et voulues ; raison d'un repli |
| `hair.asset.info {asset}` | groupes, brins, guides, points, cartes par niveau, octets par point, erreur de compression |
| `hair.asset.group.get {asset, group}` | réglages du groupe |
| `hair.cost {entity?}` | ms par passe (lu avec une image de retard), par instance si demandé |
| `hair.memory {entity?}` | octets par bloc du §6 |
| `hair.lod.status {entity}` | couverture, préfixe, forme, tuiles saturées |

### 9.2 Actions

| Commande | Effet |
|---|---|
| `hair.asset.group.set {asset, group, field, value}` | change un réglage de groupe (transaction de l'éditeur) |
| `hair.bind {entity, target}` | attache une chevelure à une entité porteuse d'un maillage cuit |
| `hair.unbind {entity}` | retire l'attache (la chevelure suit le repère de l'entité) |
| `hair.form.set {entity, group?, form}` | force `strands`, `cards`, `mesh` ou `off` |
| `hair.lod.force {entity, strands?}` | force un préfixe ; `null` rend la main |
| `hair.path.force {path}` | force un chemin du §3.9 (bancs) |
| `hair.sim.play`, `hair.sim.pause`, `hair.sim.step`, `hair.sim.reset {entity?}` | contrôle de la simulation |
| `hair.cache.seek {entity, time}` | place un cache animé (hors piste) |
| `hair.cook.cards {asset, settings?}` | relance la génération des cartes |
| `hair.cook.textures {asset, mesh, settings}` | cuit les textures projetées sur un maillage |
| `hair.cook.follicle_mask {asset, mesh, resolution}` | cuit le masque de follicules |
| `hair.fur.paint {entity, channel, stroke}` | une touche de peinture de densité, longueur ou direction |

### 9.3 Diagnostic

`hair.debug.view {mode}` : `clusters`, `prefix`, `tiles`, `guides`, `binding`, `density`,
`baked_visibility`, `coverage`, `path`, `off`. Les vues sont dessinées par l'éditeur ; dans le jeu
livré, elles sont absentes.

### 9.4 Événements

| Événement | Quand |
|---|---|
| `hair.path_chosen` | au démarrage, avec la raison |
| `hair.form_changed` | une forme change (niveau, mémoire, commande) |
| `hair.tiles_saturated` | des tuiles dépassent leur borne pendant `hair.events.saturation_frames` images |
| `hair.bind_failed` | attache impossible, avec le code |

### 9.5 Exemples d'appels

```
hair.status {entity: 42}
→ {path: "raster64", strands_drawn: 21400, strands_total: 98000, width_scale: 2.14,
   form: {scalp: "strands", beard: "cards"}, sim: "asleep", pages: {resident: 6, wanted: 6}}

setting.set {name: "hair.raster.layers", value: 3}
hair.form.set {entity: 42, group: "beard", form: "strands"}
```

### 9.6 Réglages

Tous déclarés par la dérivation `Settings` de `163`, avec défaut et origine. Valeurs par niveau au
§9.7. Constantes gardées en dur : aucune.

| Réglage | Défaut | Origine | Sens |
|---|---|---|---|
| `hair.geometry` | `auto` | spec | `auto`, `strands`, `cards`, `mesh` pour tout le jeu |
| `hair.strands.max_per_view` | par niveau | à mesurer, `bench/cheveux-rasterisation` | brins dessinés par vue |
| `hair.raster.layers` | par niveau | à mesurer | 1 (filtre) ou 3 |
| `hair.raster.tile_px` | 32 | à mesurer | côté d'une tuile |
| `hair.raster.segments_max` | par niveau | à mesurer | segments par image |
| `hair.raster.segments_per_tile_max` | 2000 | publié (`015/007` §2.7), à mesurer | borne par tuile |
| `hair.raster.tile_atlas_fraction` | 0,25 | à mesurer | part de l'écran pour l'atlas des trois couches |
| `hair.lod.full_coverage` | à mesurer | `bench/cheveux-niveaux` | couverture du préfixe complet |
| `hair.lod.exponent` | 1,0 | à mesurer | pente du préfixe |
| `hair.lod.point_stride_far` | 2 | à mesurer | points sautés au loin |
| `hair.lod.cards_below_px` | par niveau | à mesurer | passage aux cartes |
| `hair.lod.mesh_below_px` | par niveau | à mesurer | passage au maillage |
| `hair.lod.blend_frames` | 8 | à mesurer | fondu de forme |
| `hair.lod.transition_max_offset_px` | 1,0 | à mesurer, `bench/cheveux-niveaux` | écart admis entre mèche en brins et sa carte pendant le fondu |
| `hair.lod.mesh_guide_weight` | 1,0 | à mesurer | part du mouvement des guides reprise par le maillage lointain |
| `hair.lod.thick_strands` | `off` | spec | brins épais elliptiques (option) |
| `hair.shade.per_point_below` | par niveau | à mesurer | ombrage par point sous ce niveau |
| `hair.density.resolution` | par niveau | à mesurer, B-om-8 | côté du volume |
| `hair.density.steps` | par niveau | à mesurer | pas de marche par lumière |
| `hair.density.volumes_max` | 32 | à mesurer | volumes actifs |
| `hair.shadow.baked_max_deviation` | à mesurer | `bench/cheveux-ombres` | écart au-delà duquel le volume remplace l'ombre cuite |
| `hair.shadow.deep_opacity` | par niveau | spec (T-RND-38) | opacité profonde |
| `hair.shadow.offscreen_distance_m` | 30 | à mesurer | ombre hors de la vue |
| `hair.shadow.strands_in_scene_shadow` | par niveau | spec | brins dans les ombres du décor |
| `hair.compose.velocity_coverage_min` | 0,5 | à mesurer, `ghost-resolve` de `032` | seuil d'écriture de la vitesse |
| `hair.sim.points_max` | par niveau | à mesurer, `bench/cheveux-simulation` | points simulés par image |
| `hair.sim.cpu_points_max` | 4096 | à mesurer | repli processeur |
| `hair.sim.substeps`, `hair.sim.substeps_max` | 2, 8 | à mesurer | sous-pas |
| `hair.sim.iterations` | 4 | à mesurer | itérations |
| `hair.sim.self_collision` | par niveau | spec | grille de vitesse |
| `hair.sim.interpolation` | par niveau | spec | `linear` ou `physical` |
| `hair.sim.min_screen_fraction` | par niveau | à mesurer | coupure par distance |
| `hair.sim.sleep_motion_mm`, `hair.sim.sleep_frames` | 0,5, 30 | à mesurer | sommeil |
| `hair.sim.wake_blend_frames` | 10 | à mesurer | fondu au réveil |
| `hair.sim.teleport_m` | 1,0 | à mesurer | remise au repos |
| `hair.sim.world_collision_radius_m` | 2,0 | à mesurer | portée des collisions du décor |
| `hair.sim.film_warmup_frames` | 60 | à mesurer | mise en route au film |
| `hair.fur.lod_exponent` | 1,5 | à mesurer, `bench/cheveux-fourrure` | pente du préfixe de fourrure |
| `hair.fur.shells_below_px` | par niveau | à mesurer | passage aux coques |
| `hair.fur.shell_count` | 16 | à mesurer | coques |
| `hair.fur.sway` | 1,0 | spec | oscillation de la fourrure |
| `hair.cache.prefetch_s` | 1,0 | à mesurer | avance de lecture du cache |
| `hair.rt.rebuild_policy` | `simulated_only` | spec | reconstruction de l'arbre des rayons |
| `hair.events.saturation_frames` | 30 | spec | seuil de l'événement |
| `hair.cook.position_error_um` | 5 | à mesurer, `bench/cheveux-memoire` | erreur de position admise |
| `hair.cook.page_bytes` | 65536 | à mesurer, `bench/cheveux-foule` | taille d'une page |
| `hair.cook.guide_points` | 16 | à mesurer | points par guide |

Réglages par groupe dans l'asset (inspecteur) : `rig_blend`, `local_bone`, `local_linear_scale`, `local_angular_scale` (§3.6), largeur, échelle racine et pointe, couleur ou
mélanines, rugosités, décalage de cuticule, densité d'ombre, `scatter_surface`, raideur, tenue,
amortissement, poids, frisure, collisions, forme par niveau.

Valeurs de recette (`018` §3.51) : `guides` (`imported`, `generated`, `bones`), `guides_ratio`, `bind_to`, `bind_rbf_points`, `cards`
(`generate`, `import`, `none`), bornes des cartes par niveau, `fur` (cartes peintes), erreur de
position.

### 9.7 Valeurs par niveau (groupe `characters` de `369`)

Points de départ, tous **à mesurer**.

| Réglage | minimal | bas | moyen | haut | sans plafond |
|---|---|---|---|---|---|
| `hair.strands.max_per_view` | 0 (cartes) | 32 000 | 65 000 | 130 000 | sans borne |
| `hair.raster.layers` | — | 1 | 1 | 3 | 3 |
| `hair.raster.segments_max` | — | 1 M | 2 M | 4 M | 16 M |
| `hair.lod.cards_below_px` | toujours | 160 | 96 | 48 | 0 |
| `hair.lod.mesh_below_px` | 64 | 32 | 24 | 16 | 0 |
| `hair.shade.per_point_below` | oui | oui | non | non | non |
| `hair.density.resolution` | — | 32 | 48 | 64 | 128 |
| `hair.density.steps` | — | 4 | 6 | 8 | 16 |
| `hair.shadow.deep_opacity` | non | non | non | non | oui |
| `hair.shadow.strands_in_scene_shadow` | non | non | non | non | oui |
| `hair.sim.points_max` | 0 | 64 k | 256 k | 1 M | sans borne |
| `hair.sim.self_collision` | non | non | non | oui | oui |
| `hair.sim.interpolation` | `linear` | `linear` | `linear` | `physical` | `physical` |
| `hair.sim.min_screen_fraction` | — | 0,05 | 0,02 | 0,01 | 0 |
| `hair.fur.shells_below_px` | toujours | 256 | 128 | 64 | 0 |

`hair.strands.max_per_view` et `hair.sim.points_max` sont `adapt(step = …)` : l'étage d'adaptation de
`369` les fait glisser par petits pas sous le niveau choisi.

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
| **Cheveux** | montrer mèches, amas et coûts | à la demande | personne | oui | tout | spec 371 (issue 331) |

### Éditeur, filtres d'affichage de la vue

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Cheveux et poils** | montrer ou cacher les mèches | montrés | personne | oui | tout | spec 371 (issue 332) |

### Rendu, lumière et image

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Cheveux et niveau de détail** | laisser le moteur choisir le nombre de mèches | oui | projet | oui | tout | spec 371 (issue 341) |
| **Cheveux, valeurs avancées** | choisir finesse, épaisseur, ombres et mémoire | selon le palier | projet, scène, plateforme | oui | tout | spec 371 (issue 341) |

### Paliers de qualité et appareils

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Cheveux par palier** | choisir essais, lumière du ciel et ombre | par palier | projet, personne | oui | tout | spec 371 (issue 342) |

### Animation, personnages et capture

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Niveau de détail des cheveux** | montrer un niveau ou l'automatique | automatique | personne | oui | tout | spec 371 (issue 355) |
| **Outils de cheveux** | créer niveaux, cartes ou forme | cartes | personne | oui | tout | spec 371 (issue 355) |
| **Import des cheveux** | choisir axes, échelle et groupes | auto | personne | oui | tout | spec 371 (issue 355) |
| **Cheveux animés lus d'avance** | choisir l'avance de lecture | 4 s | projet | oui | tout | spec 371 (issue 355) |
| **Nom des cartes de cheveux** | choisir nom et dossier | près de la source | projet | oui | tout | (issue 355) |
