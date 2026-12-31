# Géométrie à détail infini — 4. API, 5. exécution, 6. mémoire, 9. commandes et réglages
Index : [010-geometrie-a-detail-infini-sommaire-et-validation.md](010-geometrie-a-detail-infini-sommaire-et-validation.md)

## 4. API publique

Esquisses. Aucune générique publique entre crates (D14). Les tableaux partagés avec les shaders sont
`Pod`, générés d'une source Slang (D5).

```rust
// t3dd_geometry — construction, hors de l'image (lots ...-deformes-construction, ...-feuillage-*, ...-relief)
pub struct DeformParams { pub bones_per_meshlet: u8, pub bones_per_node: u8, pub max_edge_m: Option<f32>,
                          pub keep_source_representative: bool }
pub struct FoliageParams { pub mode: FoliageMode, pub coverage_tolerance: f32, pub parts_max: u32,
                           pub bricks_per_meshlet: u16 }
pub enum FoliageMode { Off, Area, AreaThenBricks }
pub struct DisplaceParams { pub amplitude_min_m: f32, pub amplitude_max_m: f32 }
#[repr(C)] pub struct BoneSpan { /* generated from shaders/deform.slang */ }
#[repr(C)] pub struct PartRef { /* generated from shaders/parts.slang */ }
#[repr(C)] pub struct BrickHeader { /* generated from shaders/bricks.slang */ }
#[repr(C)] pub struct DisplaceBound { /* generated from shaders/displace.slang */ }
pub fn build_deform(hierarchy: &MeshletHierarchy, skin: &SkinData<'_>, morphs: Option<&MorphSet<'_>>,
                    params: &DeformParams) -> Result<DeformData, GeometryError>;
pub fn build_foliage(hierarchy: &MeshletHierarchy, parts: &[PartPlacement], params: &FoliageParams)
    -> Result<FoliageData, GeometryError>;
/// Called by t3dd_world_build for the `bricks` layer of 372 (R-MO-13).
pub fn build_bricks(objects: &[BrickSource<'_>], params: &FoliageParams) -> Result<BrickSet, GeometryError>;
pub fn build_displace_bounds(hierarchy: &MeshletHierarchy, params: &DisplaceParams) -> Vec<DisplaceBound>;

// t3dd_virtual_geometry — module virtual_geometry
pub struct SubmoduleState { pub taken: bool, pub on: bool, pub path: PathState }
pub struct RayGeometryTable { /* top structure address, version, instances and their cuts; read by tracers */ }
pub fn ray_geometry(view: ViewId) -> Option<RayGeometryRef>; // a handle with a version, never a borrow across images
pub fn material_raster_class(material: MaterialId) -> RasterClass;
pub struct RasterClass(u8); // bits: masked, vertex_offset, depth_offset, two_sided
```

**Codes d'erreur neufs** : `virtual_geometry.needs_dense`, `geometry.bones_over_limit` (dit, le paquet
se découpe), `geometry.morph_error_raised`, `geometry.coverage_not_kept`, `geometry.parts_over_limit`,
`geometry.bricks_blocked` (sans avis du conseil), `render.dense.rays.no_tracer`,
`render.dense.sparse.unavailable`.

## 5. Modèle d'exécution

| Étape | Où | Quand | Dépend de |
|---|---|---|---|
| construction des os, des représentants, des pièces, des briques, des bornes de relief | tâches de fond (`t3dd_geometry`), parallèle, ordre fixé par le contenu | à la construction du maillage, avec celle de `014` | hiérarchie de `014` |
| liaison des pages éparses | point de service, file de commandes de `010` | quand une plage neuve touche une page sans mémoire | allocateur de `014` |
| poses, écarts de formes | carte, passes de 019 | quand une pose ou un poids change | 019 |
| bornes animées | carte, une passe par lot d'instances animées | quand la pose d'une instance change | poses |
| coupe | carte, `014` | inchangée | bornes animées, bornes de relief |
| tri par classe de raster | carte, compte et somme préfixe | après la coupe | coupe |
| découpe du relief | carte, file de travail, calcul indirect | après la coupe, pour les paquets à relief hors du cache | coupe |
| dessin | carte, `014`, recettes par classe | inchangé | tri, découpe |
| coupe de rayons et structures | carte, lancements indirects, sous budget de temps | après la coupe de la vue principale ; sur la carte des rayons si une seconde carte en a le rôle | coupe, résidence |
| lecture des comptes (débordements, temps, tailles compactées) | point de service, anneau de lecture de `010` | des images plus tard | — |

**Points de synchronisation.** Aucun neuf dans l'image. L'échange d'une structure de rayons se fait
au point de service, quand son lot est atteint. Les passes neuves se déclarent au graphe de rendu.

**Scène immobile.** Aucune passe de bornes animées (aucune pose ne change), aucune découpe (cache),
aucune construction de rayons (coupe dans la tolérance), aucune liaison éparse. La vue de `014` ne
soumet rien ; chaque sous-module se réveille une fois par version (pose, poids, matière, résidence).

## 6. Mémoire

Calculs, à mesurer. Tout en Mio. Budget d'allocation par image : **zéro**.

| Donnée | Où, forme | Vie | Coût estimé |
|---|---|---|---|
| influences de peau par sommet | flux du format compact, au format de 019 | celle du maillage | 8 à 16 octets par sommet propre, seulement pour un maillage à peau |
| listes d'os par paquet et par nœud | tableau `BoneSpan` | celle du maillage | ≤ 2 × `bones_per_meshlet` octets par paquet |
| sommet source représentant | 4 octets par sommet propre | celle du maillage | seulement pour un maillage à formes ; environ 2 octets par triangle de la hiérarchie |
| amplitude des formes par paquet | 4 octets par paquet | idem | négligeable |
| pièces | `PartRef` par pose de pièce | celle de l'arbre | 64 octets par pose ; un arbre de 10⁴ feuilles en pièces : environ 0,6 Mio contre 10⁴ feuilles à plat |
| briques | 8 octets d'occupation et environ 8 octets d'attributs par brique | celle du maillage | environ 16 octets par brique |
| bornes de relief | `DisplaceBound`, 8 octets par paquet | celle du maillage | négligeable |
| bornes animées | tampon transitoire de la vue | une image ; gardé si la pose ne change pas | 32 octets par paquet animé de la coupe |
| file de découpe | transitoire, grandit au point de service | une image | règle : `render.dense.displace.queue_capacity` |
| cache de relief | dans le budget de `014` | tant que l'instance est immobile | `render.dense.displace.cache_mib` |
| structures de rayons | tas de `010` | celle de la coupe de rayons | par paquet : de l'ordre de la moitié de la structure classique (chiffre publié sur une scène de démonstration : 527 Mio contre 723 en statique) ; mémoire de travail plus grande, sous `scratch_mib` |
| plage éparse | réservée une fois ; mémoire liée par pages | celle du moteur | mémoire liée = blocs résidents arrondis à la page ; rien de perdu à l'allocateur |

## 9. Surface de commande

### 9.1 Lectures d'état

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Événements émis |
|---------------------|-----------|----------|-------|:---:|-----------------|
| ⊕ `render.dense.status` | `device?` | chaque sous-module : pris, allumé, chemin et sa raison | lecture | non | — |
| ⊕ `render.dense.memory` | `device?` | mémoire par sous-module : os, représentants, pièces, briques, cache de relief, structures de rayons, plage éparse liée et réservée | lecture | non | — |
| ✎ `render.mesh.get` | `mesh` | **en plus** : peau (os, plafonds), formes (nombre, erreur ajoutée), feuillage (mode, couverture par niveau, pièces, briques), relief (amplitude), classes de raster de ses matières | lecture | non | — |
| ✎ `render.cull.read` | `view?`, `images?` | **en plus** : paquets par classe de raster, paquets animés, instances figées au loin, briques dessinées, morceaux et micro-triangles du relief | lecture | non | — |

### 9.2 Rayons

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Événements émis |
|---------------------|-----------|----------|-------|:---:|-----------------|
| ⊕ `render.dense.rays.status` | `view?` | chemin pris, coupes (par maillage, par instance), structures, temps de construction par image, mémoire de travail, erreur moyenne et maximale de la coupe | lecture | non | — |
| ⊕ `render.dense.rays.rebuild` | `mesh?` | numéro | reconstruit en fond les structures du maillage, ou toutes ; l'ancienne sert jusqu'à l'échange | non | `render.dense.rays_ready` |

### 9.3 Déformés et feuillage

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Événements émis |
|---------------------|-----------|----------|-------|:---:|-----------------|
| ⊕ `render.dense.deform.instance` | `instance` | os, formes actives, figée ou non, taille à l'écran | lecture | non | — |
| ⊕ `render.dense.foliage.coverage` | `mesh`, `distance_m` | couverture attendue et mesurée à cette distance, écart | lecture (rendu hors ligne, en fond) | non | `render.dense.coverage_measured` |
| ⊕ `render.mesh.set_build` | `mesh`, `settings` | numéro | change les réglages de construction d'un maillage (feuillage, os, formes, relief) ; reconstruit en fond | non | `render.mesh_ready`, `render.mesh_failed` (de `014`) |

### 9.4 Relief et matières

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Événements émis |
|---------------------|-----------|----------|-------|:---:|-----------------|
| ⊕ `render.dense.displace.stats` | `view?`, `images?` | morceaux, micro-triangles, taux moyen, cache (instances, octets, réussites), débordements | lecture | non | — |
| ⊕ `render.dense.displace.clear_cache` | — | octets rendus | vide le cache de relief | non (il se refait) | — |
| ⊕ `render.dense.material.cost` | `material` | classe de raster, temps mesuré par paquet, rapport à la classe fixe, amplitude déclarée et dépassement | lecture | non | — |

### 9.5 Cartes et mémoire éparse

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Événements émis |
|---------------------|-----------|----------|-------|:---:|-----------------|
| ⊕ `render.dense.sparse.status` | `device?` | capacité, taille de page, plage réservée, pages liées, liaisons par image | lecture | non | — |
| ⊕ `render.dense.multi_gpu.status` | — | cartes, rôles, blocs envoyés à chacune | lecture | non | — |

### 9.5 bis Audit et conversion en lot

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Événements émis |
|---------------------|-----------|----------|-------|:---:|-----------------|
| ⊕ `render.dense.audit` | `filter?` (dossier, étiquette), `min_triangles?` | par maillage du projet : dense ou non ; s'il ne l'est pas, triangles, gain estimé (mémoire, dessin), **matières qui l'empêchent** et la raison (translucide, déformation par sommet, classe hors borne), **erreurs** de la dernière construction ; total par cause | lecture (parcours des métadonnées, en fond) | non | `render.dense.audit_done` |
| ⊕ `render.dense.convert` | `meshes` (liste), `settings?` | numéro de travail | passe les maillages en géométrie dense, en fond, par `render.mesh.set_build` ; un maillage qui échoue reste tel quel, son erreur dite ; annulable | non (l'ancien maillage reste jusqu'à la fin, défaire rend l'état d'avant) | `render.dense.convert_progress`, `render.mesh_ready`, `render.mesh_failed` |

### 9.6 Événements et diagnostic

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Événements émis |
|---------------------|-----------|----------|-------|:---:|-----------------|
| ✎ `render.debug.view` | `mode` | **en plus** : `dense_bones`, `dense_morphs`, `dense_bounds`, `dense_coverage`, `dense_bricks`, `dense_parts`, `dense_dicing`, `dense_raster_class`, `dense_ray_cut` | une passe de diagnostic | non | — |
| ✎ `render.policy.list`, `render.policy.set`, `render.policy.measure` | `key` | **en plus** : `sparse_backing`, `decode_on_gpu`, `rays_path`, `rays_parts`, `rays_metal_usage`, `displace_queue` | comme au §9 de `014` | non | `render.policy_measured` |

**Événements neufs** : `render.dense.rays_ready`, `render.dense.coverage_measured`,
`render.dense.audit_done`, `render.dense.convert_progress`,
`render.dense.overflow` (cause : `displace_queue`, `ray_scratch`, `bones`), `render.dense.instance_frozen`
(l'instance passe sous le seuil d'animation, et en sort). Rien n'est accessible seulement par
l'interface.

### Réglages

Chacun est déclaré par le lot nommé, dans le sous-module qui le possède. « À mesurer » : le défaut est
un point de départ, le banc nommé le fixe.

**Vue d'ombre (`R-OM-11`, §3.6 ter).** La vue d'ombre « profondeur seule » lit son seuil d'erreur dans
`shadows.pages.lod_bias`, réglage de 025. Ce design ne déclare aucune copie de ce réglage. Son état se
lit par `render.dense.status` (ligne « vue d'ombre ») et par `render.cull.read` avec `view` = la vue
d'ombre.

| Réglage | Type | Défaut, et d'où il vient | Bornes | Unité | Portée | Prise d'effet | Valeur par niveau de rendu |
|---------|------|--------------------------|--------|-------|--------|:---:|----------------------------|
| `render.dense.sparse.backing` | choix (`auto`, `suballocated`, `sparse`) | `auto` : `sparse` là où l'API l'accorde (point 5 de `014`) ; `suballocated` là où elle manque ; la table de `bench/rendu-dense` ne rend `suballocated` à une plateforme que sur une perte mesurée | — | — | appareil | point de service | — |
| `render.dense.sparse.virtual_mib` | entier | règle : min(4 × budget résident de `014`, plage accordée par la carte) | 64 à 2²⁰ | Mio | appareil | démarrage | — |
| `render.dense.sparse.unmap_delay_images` | entier | 120 : une page vide garde sa mémoire deux secondes à 60 images, contre les va-et-vient ; à mesurer | 0 à 10⁵ | images | appareil | immédiat | — |
| `render.dense.sparse.decode_on_gpu` | choix (`auto`, `on`, `off`) | `auto` : la carte partout où l'API porte le chemin (point 5 de `014`) ; le processeur là où elle ne le porte pas ; la table de `bench/rendu-dense` ne rend le processeur à une plateforme que sur une perte mesurée | — | — | appareil | immédiat | — |
| `render.dense.rays.path` | choix (`auto`, `clusters`, `dgf`, `instances`, `fallback`) | `auto` : capacité lue, puis table ; `clusters` jamais pris par `auto` tant que l'API Direct3D 12 est en aperçu ; `dgf` jamais pris par `auto` tant que `VK_AMDX_dense_geometry_format` est provisoire (DEC-142) | — | — | appareil | point de service | — |
| `render.dense.rays.parts` | choix (`auto`, `flatten`, `levels`) | `auto` : `flatten` ; `levels` (`VK_AMDX_multi_level_acceleration_structure`) jamais pris par `auto` tant que l'extension est provisoire ; la table de `bench/rayons-coupe` tranche ensuite | — | — | appareil | point de service | — |
| `render.dense.rays.metal_usage` | choix (`auto`, `fast_intersection`, `small`, `none`) | `auto` : `fast_intersection` pour la coupe proche, `small` pour la coupe lointaine ; la table de `bench/rayons-coupe` tranche | — | — | appareil | reconstruction en fond | — |
| `render.dense.rays.opacity_micromaps` | choix (`auto`, `off`) | `auto` : cuites et liées là où la capacité existe ; sinon test d'opacité au rayon | — | — | appareil | reconstruction en fond | — |
| `render.dense.rays.opacity_states` | choix (`two`, `four`) | `four` : les parties « inconnues » appellent le test d'opacité, l'image reste exacte ; à mesurer | — | — | projet | reconstruction en fond | — |
| `render.dense.rays.error_px` | flottant | 2 : un rayon secondaire voit flou ; à mesurer (écart FLIP des reflets et ombres) | 0,25 à 64 | pixels de sortie | projet | immédiat | 8 / 4 / 2 / 1 / 0,5 |
| `render.dense.rays.offscreen_scale` | flottant | 4 : hors du champ, quatre fois plus grossier ; à mesurer | 1 à 64 | — | projet | immédiat | — |
| `render.dense.rays.near_m` | flottant | 10 ; à mesurer | 0 à 1 000 | m | projet | immédiat | — |
| `render.dense.rays.near_instances` | entier | 64 ; à mesurer | 0 à 4 096 | instances | projet | immédiat | 0 / 16 / 32 / 64 / 256 |
| `render.dense.rays.tolerance` | flottant | 0,5 : la bande de réemploi ; à mesurer | 0 à 4 | fraction | projet | immédiat | — |
| `render.dense.rays.requests` | choix (`off`, `on`) | `off` ; `on` pour le film | — | — | projet | immédiat | `on` au niveau `unbounded` |
| `render.dense.rays.build_ms` | flottant | règle : 5 % de la période visée lue (`010`) ; à mesurer | 0,05 à 100 | ms de carte par image | appareil | immédiat | une valeur par niveau (fraction 2 / 3 / 5 / 8 / sans plafond) |
| `render.dense.rays.scratch_mib` | entier | règle : la plus grande demande lue des images passées, plus `render.scene.headroom_permille` ; grandit au point de service | 4 à 2¹⁶ | Mio | appareil | point de service | — |
| `render.dense.rays.fallback_error_m` | flottant | règle : 0,1 % du rayon de la sphère du maillage | 10⁻⁶ à 10³ | m | projet | reconstruction en fond | — |
| `render.dense.rays.displace_levels` | entier | 1 ; à mesurer | 0 à 6 | niveaux de découpe | projet | immédiat | 0 / 0 / 1 / 2 / 4 |
| `render.dense.deform.bones_per_meshlet` | entier | 32 : la largeur d'un groupe SIMD, pour lire les os d'un paquet d'un coup ; à mesurer | 1 à 255 (borne du format) | os | projet | reconstruction en fond | — |
| `render.dense.deform.bones_per_node` | entier | 64 ; au-delà, borne de l'instance ; à mesurer (part de nœuds à borne lâche) | 1 à 255 | os | projet | reconstruction en fond | — |
| `render.dense.deform.max_edge_m` | flottant facultatif | aucun ; le modèle de cuisson d'un personnage le donne | 10⁻⁴ à 10³ | m | maillage | reconstruction en fond | — |
| `render.dense.deform.min_screen_px` | flottant | 16 ; à mesurer (écart d'image et temps des bornes) | 0 à 4 096 | pixels | projet, instance | immédiat | 64 / 32 / 16 / 8 / 0 |
| `render.dense.deform.resume_ms` | entier | 100 ; à mesurer | 0 à 2 000 | ms | projet | immédiat | — |
| `render.dense.foliage.mode` | choix (`off`, `area`, `area_then_bricks`) | `area` pour un maillage marqué feuillage ; `off` ailleurs | — | — | maillage | reconstruction en fond | — |
| `render.dense.foliage.coverage_tolerance` | flottant | 0,02 : l'écart promis au §1 | 0 à 0,5 | fraction | projet | reconstruction en fond | — |
| `render.dense.foliage.parts_max` | entier | 2²⁰ ; à mesurer | 1 à 2³² − 1 | poses de pièces | projet | reconstruction en fond | — |
| `render.dense.foliage.bricks_per_meshlet` | entier | 128 ; un paquet de briques de la taille d'un paquet de triangles ; à mesurer | 1 à 256 | briques | projet | reconstruction en fond | — |
| `render.dense.foliage.wind_min_screen_px` | flottant | 4 ; à mesurer | 0 à 4 096 | pixels | projet | immédiat | 16 / 8 / 4 / 2 / 0 |
| `render.dense.displace.dice_px` | flottant | 2 ; à mesurer ; **par matière** (la matière peut le surcharger) et par vue | 0,5 à 64 | pixels | projet, matière, vue | immédiat | 8 / 4 / 2 / 1,5 / 1 |
| `render.dense.displace.shadow_dice_px` | flottant | 4 ; à mesurer | 0,5 à 64 | pixels | projet, matière | immédiat | — |
| `render.dense.displace.fade_px` | flottant | 1 : sous un pixel d'amplitude, le relief ne se voit plus ; par matière | 0 à 64 | pixels | matière | immédiat | — |
| `render.dense.displace.far_reduction` | flottant | 0,25 : point de départ ; par matière ; à mesurer | 0 à 1 | — | matière | immédiat | — |
| `render.dense.displace.queue_capacity` | entier | règle : la plus grande file lue des images passées, plus la marge de `014` ; grandit au point de service | 2¹⁰ à 2²⁸ | morceaux | appareil | point de service | — |
| `render.dense.displace.cache_mib` | entier | règle : 10 % du budget résident de `014` | 0 à 2¹⁶ | Mio | appareil | point de service | 0 / 5 / 10 / 15 / 25 (%) |
| `render.dense.displace.bake` | choix (`off`, `on`) | `off` : le relief se découpe à l'image ; `on` le cuit dans la hiérarchie (§3.10) | — | — | maillage | reconstruction en fond | — |
| `render.dense.displace.subdivision` | choix (`auto`, `queue`, `binary_tree`) | `auto` : la table ; sans mesure, `queue` | — | — | appareil | recompilation en fond | — |
| `render.dense.programmable.offset_fade_px` | flottant | 4 ; par matière ; à mesurer | 0 à 4 096 | pixels | matière | immédiat | — |
| `render.dense.programmable.mask_fade_px` | flottant | 2 : sous deux pixels, un trou du masque ne se voit plus ; par matière ; à mesurer (`bench/feuillage-couverture`) | 0 à 4 096 | pixels | matière | immédiat | 8 / 4 / 2 / 1 / 0 |
| `render.dense.programmable.depth_offset_fade_px` | flottant | 4 ; par matière ; à mesurer | 0 à 4 096 | pixels | matière | immédiat | — |
| `render.dense.programmable.warn_ratio` | flottant | 2 ; au-delà, l'auteur est averti | 1 à 100 | — | projet | immédiat | — |
| `render.dense.backface_cone` | choix (`off`, `on`) | `off` ; Trillion3D l'a retiré ; `bench/rendu-dense` tranche | — | — | projet | reconstruction en fond | — |
| `render.dense.multi_gpu.roles` | liste (`rays`, `shadows`, `decode`) | aucun | — | — | machine | démarrage | — |

**Constantes gardées en dur.**

| Constante | Valeur | Raison |
|---|---|---|
| côté d'une brique | 4 voxels | l'occupation tient dans un mot de 64 bits ; format versionné par `MESHLET_FORMAT_VERSION` |
| tailles de `BoneSpan`, `PartRef`, `BrickHeader`, `DisplaceBound` | fixées par la source Slang | formats versionnés |
| borne d'un indice d'os dans un paquet | 255 | un octet par influence ; le réglage reste en dessous |
| seize classes de raster au plus | quatre bits | la borne qui garde les recettes bornées (D6) |
| 65 recettes de dessin au plus | 16 classes × 2 chemins × 2 sortes de vue, plus les briques (§3.7) | la borne totale ; les déformations et le relief sont des lecteurs choisis par bits, pas des permutations |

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
| **Vue de la géométrie à détail infini** | montrer triangles, groupes et coûts de cette géométrie | à la demande | personne | oui | tout | spec 021, 014 (issue 331) |
| **Version simplifiée de l'aperçu** | montrer la version simplifiée d'une forme très détaillée | non | personne | oui | tout | spec 021 (issue 331) |

### Éditeur, filtres d'affichage de la vue

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Géométrie à détail infini montrée** | montrer ou cacher cette géométrie et ses données chargées | montrée | personne | oui | tout | spec 021 (issue 332) |

### Rendu, lumière et image

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Géométrie à détail infini permise** | allumer la technique dans le projet | allumée si la carte le permet | projet, plateforme | oui | tout | spec 021 (issue 341) |
| **Géométrie à détail infini, valeurs avancées** | choisir erreur en pixels, réserve, budget et chargement | selon le palier | projet, plateforme | oui | tout | spec 021 (issue 341) |
| **Géométrie infinie déformée ou découpée** | choisir finesse, distance et budget des matières mobiles | selon le palier | projet, plateforme | oui | tout | spec 021 (issue 341) |
| **Calculs de la géométrie infinie** | choisir seuil des petits triangles, files et chemin de la carte | auto | plateforme | oui | tout | spec 021 (issue 341) |

### Import et export

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Détail infini à l'import** | préparer cette géométrie au-delà d'un nombre de triangles | oui | personne | oui | tout | spec 021 (issue 360) |
