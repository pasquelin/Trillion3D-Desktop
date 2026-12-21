# Étude de recherche : l'herbe en temps réel et en cinéma — partie 2/3
Index : [etude-herbe.md](007-etudes-etude-herbe.md)

## 3. Ce qui fera de nous les meilleurs : l'architecture recommandée

Tout ce qui suit est une **recommandation** (inférence appuyée sur les sources de la partie 2) ; le design `docs/specs/P6-monde-animation-audio-terrain-foules-film/030-terrain-et-vegetation/026-vegetation-arbres-placement-et-lointain.md` tranchera et les bancs de la partie 7 départageront. Les noms sont les nôtres : le module s'appelle **`sward`** (herbage), ses réglages `sward.*`.

### 3.1 Les étages

| Étage | Rôle | Où | Coût quand rien ne change |
|---|---|---|---|
| 0. Champs d'entrée | hauteur du sol (16 bits ou plus), poids de couche **par espèce**, couleur et normale du sol, champ de vent, champ de déformation, masque de coupe | GPU, streamés avec le terrain (P6, `terrain.md`) | 0 |
| 1. Tri par tuile | une tuile (par exemple 16×16 cellules) est rejetée si hors champ, vide (poids maximal nul, lu dans une mipmap de densité), cachée (pyramide de profondeur de l'image précédente ; **piège** : faux rejets en mouvement rapide, parade publiée = occlusion en deux passes, voir partie 4) ; répartition indirecte du travail restant | compute | **sauté** si la vue, le vent, les pousseurs et le soleil n'ont pas changé : la liste est réutilisée |
| 2. Semis et tri par brin | hachage **PCG 32 bits** de la cellule (+ espèce) (défaut GPU conseillé : JCGT 2020, blog 2021-05-21, voir partie 4) → brin accepté si `hash ≤ poids × amincissement` ; hauteur, largeur, courbure, touffe ; tests distance, champ, orientation, occlusion ; choix du niveau de détail et élargissement | compute | idem |
| 3. Compaction | une liste par niveau de détail, par atomique **par groupe de threads** (pas par brin) ; arguments de dessin écrits par le GPU | compute | idem |
| 4. Dessin | chemin A (maillage), B (indirect) ou C (réduit) : voir 3.2 | raster | un dessin indirect par niveau, sans calcul |
| 5. Écriture | dans le **tampon de surfaces du moteur** (tampon de visibilité ou G-buffer) : profondeur, albédo, normale, drapeau « feuille mince », couleur de transmission (en racine carrée), vecteur de mouvement exact ; **ni alpha-test, ni mélange** | raster | idem |
| 6. Éclairage | le même éclairage que le reste, plus un lobe de transmission vers le soleil et son ombre de transmission ; indirect pris sur le sol | éclairage | idem |
| 7. Ombres | deux couches + ombres de contact (3.4) | ombres | pages d'ombre intactes sans vent |
| 8. Image temporelle | TAA/upscaler avec masque « géométrie fine » | post | — |

**D16 (rien ne change = presque rien)** : (a) `sward` éteint (module non choisi, DEC-101) : aucun étage n'existe ; (b) module choisi mais caméra, vent, pousseurs, soleil immobiles : les étages 1 à 3 ne tournent pas, le dessin réutilise la liste ; (c) vent nul : aucune invalidation d'ombre ; (d) dans l'éditeur, redessin à la demande (**inférence**). Prouvé par le banc C-5 (partie 7).

### 3.2 Les replis par matériel (DEC-142 : écrit partout, bloqué seulement là où le matériel manque)

| Chemin | Condition lue au démarrage | Principe | Statut |
|---|---|---|---|
| **B. Compute + dessin indirect** (base) | calcul + dessin indirect (toutes les cibles) | étages 1 à 3 en compute, un dessin indirect par niveau (ou un « multi-dessin » là où l'API le porte) | **chemin de référence**, le seul qui doit tourner sur la machine de mesure (M2 Max, Metal) |
| **A. Mesh shaders** | maillage (D3D12, Vulkan avec l'extension de maillage ; Metal : dessin par maillage dès Apple7) ; **dessin de maillage indirect** (le GPU décide le nombre de groupes) : D3D12, Vulkan, Metal **Apple9 et plus seulement** (**vérifié** : le M2 est Apple8) ; sans lui, nombre de groupes fixé par le processeur (grille bornée, au plus 1 024 groupes en Apple7 et Apple8, sortie anticipée) | un groupe fabrique un patch de brins (AMD : jusqu'à 32), sans liste intermédiaire ; sur Metal, incompatible avec le lancer de rayons dans le pipeline de rendu | **option de banc** : adoptée sur un matériel seulement si un banc la montre plus rapide que B |
| **A'. Graphes de travail** | D3D12, niveau 1.1 avec nœuds de maillage (AMD Radeon RX 7000 et plus avec pilote ; Vulkan : expérimental) | tuile → brins → dessin sans retour au processeur | **suivi, jamais base** ; mesuré seulement si un matériel existe |
| **C. Réduit** | GPU intégrés, mobiles, consoles portables | moins de brins et de segments, touffes élargies, sol coloré, pas d'ombre de brin | niveau de qualité, pas un autre code (mêmes étages, autres réglages) |
| **D. Export web** | cible du moteur web | chemin B limité par WebGPU (ni maillage, ni graphes de travail) | l'export garde B ; on ne bride qu'à l'export (DEC-060) |

Tout est lu au démarrage, aucun trait supposé : taille de groupe, mémoire partagée, atomiques, mémoire unifiée ou non, nombre de cœurs (DEC-148).

**Pourquoi B est la base** (**inférence**) : (1) elle tourne partout ; (2) aucun banc publié ne prouve qu'un mesh shader bat compute + indirect sur de l'herbe, et NVIDIA dit « pas toujours » (2.4) ; (3) sur la machine de mesure actuelle (Apple8), un dessin de maillage décidé par le GPU n'existe pas (**vérifié** dans le tableau Apple du 2026-10-23). Le chemin A reste écrit : sur un matériel qui le porte, il évite l'écriture et la relecture de la liste (**pari à mesurer**).

### 3.3 La combinaison qui bat l'existant (inférence)

1. **Sans mémoire par brin** (Ghost of Tsushima, Yōtei, Horizon) mais **sans relecture par le processeur** (Yōtei et l'herbe de l'app de référence en font une).
2. **Tri en deux étages**, tuile puis brin, avec **occlusion** (Jahrmann ; absent de la démo étudiée ; l'herbe de l'app de référence a une occlusion, mais **par grappe** de brins et jamais par brin : lu dans son source, spec 001, flux D, correction du 2026-12-18).
3. **LOD continu emboîté**, couverture constante, élargissement sous le pixel : aucun saut ; l'app de référence crée et détruit des composants.
4. **Une seule écriture dans le tampon de surfaces du moteur** : l'herbe reçoit ombres, brouillard, ciel, indirect et TAA comme le reste, sans passe d'éclairage à part.
5. **Contre-jour réel avec ombre de transmission** (le minimum de l'app de référence), plus **couleur du sol à la racine** et **lumière indirecte prise au sol** (l'éclairage global de l'app de référence y échoue sur l'herbe, **rapporté**).
6. **Vent et interaction partagés, en temps réel, sans effet sur les ombres lointaines** (l'app de référence : pas de champ natif).
7. **Même générateur pour le jeu et le cinéma** : la différence est un jeu de réglages et un ou deux étages en plus (3.5).

**Ce qui reste un pari** : la part de brins écartée par l'occlusion sur nos scènes ; le coût de la compaction sur Apple ; le débit des petits triangles sur GPU à tuiles ; le semis emboîté ; le « garder avec une probabilité égale à la largeur » ; la couche d'ombre figée de 10 à 30 m ; mesh shaders contre indirect.

### 3.4 Les ombres de l'herbe, couche par couche (inférence)

| Distance | Ce qui projette | Vent dans l'ombre |
|---|---|---|
| 0 à `sward.shadow.dynamic_distance` (départ 10 m) | les brins eux-mêmes, dans les pages d'ombre du soleil | oui |
| jusqu'à `sward.shadow.static_distance` (départ 30 m) | les brins en **pose de repos** (sans vent), gardés en cache | non : jamais invalidé par le vent |
| au-delà | **ombres de contact** en espace écran + occlusion de base | — |

Raisons : Book of the Dead coupe la projection de la petite végétation vers 15 m (source) ; Ghost of Tsushima juge l'ombre complète trop chère (rapporté) ; RDR2 : réglage coûteux au maximum (guide tiers). Les seuils en mètres sont des **réglages**, pas des constantes. Au changement de vent ou de soleil, **seules** les pages touchées sont invalidées ; la décision « vent dans l'ombre » est quantifiée en puissances de 2 pour ne pas vaciller d'une image à l'autre (idée lue dans le source de l'app de référence, **source** : session de l'audit).

### 3.5 Le mode cinéma (inférence)

Mêmes étages 0 à 8, avec : LOD verrouillé sur le plus fin (ou fondu continu à seuil de pixel très bas), amincissement coupé, tous les brins en courbes explicites ; ombres de brins sur toute la portée ; lumière indirecte par rayons (courbes ou bandes de triangles, structures par clusters là où elles existent, 2.13 ; pistes de 2.20 : BVH partitionné, LOD par clusters avec micromaps d'opacité, ou **touffes en maillage fixe déformées par une cage de vent** pour ne pas reconstruire de BVH ; aucune n'est testée sur de l'herbe) ; **flou de mouvement** par évaluation du brin à plusieurs instants de l'obturateur ; accumulation de N images avec jitter ; aucun upscaler ; export optionnel des instances en `PointInstancer` USD pour un moteur hors ligne (pari). Le séquenceur et le rendu image par image sont ceux de `docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/012-etudes-etude-usages-hors-jeu.md`.

## 4. Budget de frame chiffré par niveau

**Ce sont des cibles de conception (inférence), pas des mesures.** Elles valent pour une machine de la **classe cible du niveau** (à définir au design ; la machine de mesure du moment n'est pas une référence, DEC-148). Les seuls ordres de grandeur sourcés : (a) ~~la végétation prend 10 à 20 % du budget de géométrie~~ : **non prouvé** (aucune source retrouvée à la troisième passe), retiré des repères ; (b) Ghost of Tsushima : ≈ 83 000 brins ≈ 2,5 ms (**rapporté**, **non confirmé** : repère à ne pas utiliser pour dimensionner) ; (c) les estimations de l'audit pour le web (0,15 à 0,25 ms de tri, 0,8 à 1,1 ms de dessin pour 300 000 à 350 000 brins, 1440p, puce M, **non mesuré**).

Exemple de calcul du nombre de brins (**inférence**) : densité proche d0 = 100 brins/m² jusqu'à r0 = 15 m, puis densité en (r0/r)² (couverture constante) jusqu'à R = 150 m. Disque : π·d0·r0² ≈ 70 700 ; anneau : 2π·d0·r0²·ln(R/r0) ≈ 325 500 ; total ≈ **396 000** avant tri ; un champ de 90° en garde environ le quart : **≈ 100 000 brins** à dessiner. C'est du même ordre que Ghost of Tsushima, sur un GPU de 2026 : une cible de l'ordre de la milliseconde est plausible (**pas démontrée**).

| Niveau | Frame | Tri + semis | Dessin | Ombres | Éclairage en plus | Vent + interaction | **Total herbe** | Part |
|---|---|---|---|---|---|---|---|---|
| `fast` (jeu, 120 images/s) | 8,3 ms | 0,15 | 0,40 | 0,10 | 0,10 | 0,05 | **0,80 ms** | ≈ 10 % |
| `game` (jeu, 60 images/s) | 16,7 ms | 0,25 | 0,70 | 0,25 | 0,20 | 0,10 | **1,50 ms** | ≈ 9 % |
| `high` (jeu haut de gamme, 60) | 16,7 ms | 0,40 | 1,10 | 0,60 | 0,30 | 0,15 | **2,55 ms** | ≈ 15 % |
| `cinema_live` (30 à 60 images/s, très haut de gamme) | 16,7 à 33 ms | 0,80 | 2,50 | 1,50 | 0,80 | 0,30 | **5,90 ms** | ≈ 18 à 35 % |
| `cinema_frame` (image par image) | sans limite | — | — | — | — | — | sans plafond ; **temps par image** publié | — |

Règles de garde (inférence) : (1) un **plafond dur** du nombre de brins par image (`sward.max_blades_per_frame`) dimensionne les listes (D4) et **borne** le coût ; (2) un **régulateur facultatif** (`sward.budget.adaptive`) : si le temps GPU mesuré de l'herbe dépasse le budget, la densité de départ baisse en douceur, avec une réaction de 2 à 3 images lue par requêtes de temps (aucune lecture bloquante, D13), par l'amincissement continu (pas de saut) ; (3) le panneau de mesure de l'éditeur affiche l'écart au budget (partie 6).

## 5. Profils et réglages

Un **profil** est un jeu nommé de valeurs (REG-11, comme les niveaux de rendu) : `fast`, `game`, `high`, `cinema_live`, `cinema_frame`, et `custom`. Un projet choisit un profil **par plateforme** (DEC-148) ; l'export web le plafonne (DEC-060). Tout se surcharge (REG-5).

**Les valeurs sont des points de départ (inférence), à fixer par banc (REG-3).** Repères sourcés : la démo étudiée donne 100 à 220 m de portée et 9 à 30 brins/m² près de la caméra (**source** : audit) ; Ghost of Tsushima 15 puis 7 sommets (**rapporté**) ; Codrops 15, 5 et 2 segments à 0–5 m, 5–20 m, au-delà (**source**) ; Book of the Dead : ombre coupée à 15 m (**source**).

### 5.1 Valeurs par profil

| Réglage | `fast` | `game` (défaut) | `high` | `cinema_live` | `cinema_frame` |
|---|---|---|---|---|---|
| `sward.blade.density_near` (brins/m²) | 40 | 80 | 150 | 400 | 1 500 |
| `sward.blade.full_density_radius` (m) | 8 | 12 | 15 | 25 | 40 |
| `sward.range.max_distance` (m) | 60 | 100 | 150 | 250 | 400 |
| `sward.blade.segments_near` | 3 | 5 | 7 | 9 | 12 |
| `sward.blade.segments_far` | 1 | 1 | 2 | 3 | 3 |
| `sward.lod.thin_floor` | oui | oui | oui | non | non |
| `sward.shadow.dynamic_distance` (m) | 0 | 10 | 15 | 40 | portée |
| `sward.shadow.static_distance` (m) | 0 | 30 | 50 | 100 | portée |
| `sward.light.indirect_mode` | `ground` | `ground` | `ground` | `rays_curves` | `rays_curves` |
| `sward.wind.quality` | `field` | `field` | `field_gust` | `field_gust_fluid` | `field_gust_fluid` |
| `sward.interact.texel_m` | 0,30 | 0,15 | 0,10 | 0,05 | 0,02 |
| `sward.interact.range_m` | 20 | 30 | 40 | 60 | 80 |
| `sward.motion_blur.shutter_samples` | 0 | 0 | 0 (par objet) | 4 | 16 |
| `sward.accumulate_frames` | 1 | 1 | 1 | 4 | 64 et plus |
| `sward.budget.target_ms` | 0,8 | 1,5 | 2,5 | 6,0 | aucun |
| `sward.max_blades_per_frame` | 150 000 | 300 000 | 600 000 | 2 000 000 | 20 000 000 |

La transmission, l'ombre de transmission, les ombres de contact et le vent de monde sont **actifs dans tous les profils** (ils coûtent peu et font le réalisme).

### 5.2 Catalogue des réglages (défaut = `game`)

| Réglage | Type, unité | Défaut | Bornes | Effet |
|---|---|---|---|---|
| `sward.enabled` | bool | oui si le module est choisi | — | éteint = aucun étage, coût nul (DEC-101) |
| `sward.profile` | choix | `game` | les six profils | charge un jeu de valeurs |
| `sward.path` | choix | `auto` | `auto`, `indirect`, `mesh`, `workgraph`, `reduced` | force un chemin ; `auto` lit le matériel ; un chemin non porté est refusé avec la raison |
| `sward.blade.density_near` | brins/m² | 80 | 1 à 5 000 | densité de départ |
| `sward.blade.full_density_radius` | m | 12 | 1 à 100 | rayon de densité pleine |
| `sward.range.max_distance` | m | 100 | 10 à 1 000 | portée des brins, puis le sol prend le relais |
| `sward.range.ground_fade` | m | 20 | 0 à 200 | largeur du fondu vers la couleur du sol |
| `sward.blade.segments_near` / `segments_far` | entier | 5 / 1 | 1 à 16 | sommets par brin selon le niveau |
| `sward.blade.clump_strength` | ratio | 0,3 | 0 à 1 | part commune de la touffe |
| `sward.lod.levels` | entier | 3 | 1 à 6 | niveaux emboîtés |
| `sward.lod.jitter` | ratio | 0,15 | 0 à 0,5 | bruit **stable par brin** sur la distance de bascule |
| `sward.lod.thin_floor` | bool | oui | — | brin sous le pixel : élargi et gardé avec probabilité égale à sa largeur |
| `sward.coverage.min_width_px` | px | 1,0 | 0,25 à 2 | largeur minimale à l'écran |
| `sward.cull.occlusion` | bool | oui | — | test avec la pyramide de profondeur |
| `sward.cull.orientation` | ratio | 0,1 | 0 à 1 | écarte un brin vu par la tranche |
| `sward.cull.edge_margin` | ratio d'écran | 0,05 | 0 à 0,3 | marge de tri contre les apparitions |
| `sward.max_blades_per_frame` | entier | 300 000 | 10 000 à 100 000 000 | plafond dur des listes (D4) |
| `sward.budget.target_ms` | ms | 1,5 | 0 à 100 (0 = aucun) | budget du régulateur |
| `sward.budget.adaptive` | bool | non | — | baisse douce de densité |
| `sward.light.transmission` | ratio | 0,5 | 0 à 1 | force du contre-jour |
| `sward.light.transmission_shadow` | bool | oui | — | ombre de transmission par l'épaisseur |
| `sward.light.root_darken` | ratio | 0,35 | 0 à 1 | assombrissement à la racine (réduit quand les ombres de contact existent) |
| `sward.light.ground_tint` | ratio | 0,6 | 0 à 1 | part de la couleur du sol à la racine |
| `sward.light.normal_blend_far` | m | 30 | 5 à 200 | distance où la normale rejoint celle de la touffe |
| `sward.light.indirect_mode` | choix | `ground` | `none`, `ground`, `rays_curves` | origine de la lumière indirecte |
| `sward.shadow.dynamic_distance` / `static_distance` | m | 10 / 30 | 0 à portée | couches d'ombre (3.4) |
| `sward.shadow.wind_quantize` | choix | `pow2` | `none`, `pow2` | quantification de la décision « vent dans l'ombre » |
| `sward.shadow.invalidate_budget` | pages/image | 64 | 1 à 4 096 | étale l'invalidation |
| `sward.wind.use_world_field` | bool | oui | — | lit le vent de monde partagé |
| `sward.wind.strength_scale` | ratio | 1,0 | 0 à 4 | échelle locale du vent |
| `sward.interact.enabled` | bool | oui | — | champ de déformation |
| `sward.interact.relax_tau` | s | 1,5 | 0,05 à 30 | constante de relevé, **en secondes réelles** |
| `sward.interact.persist` | bool | non | — | traces gardées au streaming |
| `sward.cut.enabled`, `sward.cut.regrow_s` | bool, s | oui, 120 | 0 à 3 600 | coupe et repousse |
| `sward.motion_blur.shutter_samples`, `sward.accumulate_frames` | entier | 0, 1 | 0 à 64, 1 à 4 096 | cinéma |
| `sward.species.*` | table | — | — | espèces (voir 6) |
| `sward.debug.view` | choix | `none` | `lod`, `density`, `culled`, `blade_count`, `overdraw`, `shadow_layer` | vues de diagnostic |

Tout réglage se lit et s'écrit par commande (terminal, MCP, UTCP : règle 9), apparaît dans l'éditeur par le schéma (REG-9) et est exporté avec chaque banc (REG-10). Les valeurs sont **à confirmer par banc** ; elles ne sont pas figées (règle 4).
