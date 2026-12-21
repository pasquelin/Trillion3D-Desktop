# Monde ouvert — 10. Stack ; 12. Tests et bancs ; 13. Écarts, risques, demandes, questions ; 14. Lots (partie 5)

Index : [003-monde-ouvert-sommaire-et-validation.md](003-monde-ouvert-sommaire-et-validation.md)

## 10. Stack et dépendances

| Crate | Dépend de | Tierce ? |
|---|---|---|
| `t3dd_world` | `t3dd_base`, `t3dd_math`, `t3dd_ecs`, `t3dd_tasks`, `t3dd_command`, `t3dd_settings`, `t3dd_asset`, `t3dd_streaming`, `t3dd_scene` (lecture des écarts), `t3dd_module` | aucune |
| `t3dd_world_build` | `t3dd_world`, `t3dd_scene`, `t3dd_cook`, `t3dd_geometry`, `t3dd_renderer` (rendu hors ligne) | aucune directe ; `meshopt` 0.7 (MIT) par `t3dd_geometry`, déjà présent |

**Licences** (DEC-061) : rien de neuf. **Frontières non Rust** : aucune. **Changement de bibliothèque** :
le constructeur `merge` passe par `t3dd_geometry` ; changer de simplificateur ne touche pas ce design.

**À faire par l'agent qui conduit** (hors de ce dossier) : la ligne `design =` de
`crates/t3dd_world/Cargo.toml` vise encore `docs/specs/P6-monde-animation-audio-terrain-foules-film/372-monde-ouvert/003-monde-ouvert-sommaire-et-validation.md` ; elle doit viser
`docs/specs/P6-monde-animation-audio-terrain-foules-film/372-monde-ouvert/003-monde-ouvert-sommaire-et-validation.md`.
`t3dd_world_build` s'inscrit dans `docs/regles/16-decoupage-en-crates.md` (couche des outils).

## 12. Plan de tests et de mesures

### 12.1 Critères

| Critère | Banc | Seuil |
|---|---|---|
| CMP-3 traversée de monde ouvert | `bench/cmp-traversee` | mesurée des deux côtés |
| C-10 avance sur Unreal | `bench/cmp-traversee` | plancher : plus d'images par seconde en moyenne et sur le 1 % le plus lent ; cible : le double |
| C-11 qualité | `bench/cmp-traversee` | écart au rendu de référence plus faible ; stabilité au passage du lointain |
| C-6 régularité | `bench/cmp-traversee` | définitions et seuils du §3.6.2 : zéro gel ; pas plus de saccades qu'en traversée sans streaming ; centile 99,9 ≤ 1,10 × la période visée |
| débit d'activation | `prep-monde-activation` | ≥ 140 morceaux et 7 × 10⁵ entités d'autorité par seconde dans le budget (§3.6.1) |
| éditeur d'un grand monde | `bench/cmp-editeur-monde` | seuils du §12.4 bis |
| C-S2 chargement | `bench/chargement-niveau` | < 2 s sur NVMe, monde partitionné |
| C-3 zéro compilation de pipeline | `bench/cmp-traversee` | sur toute la traversée |
| C-2 zéro allocation | essais ci-dessous | nœuds du monde |
| C-5 coût à vide | `idle_world_costs_nothing` | aucun nœud ne tourne |

### 12.2 Essais

| Essai | Ce qu'il prouve | Lot |
|---|---|---|
| `assign_is_pure_and_stable` | même scène, mêmes réglages : mêmes octets | `monde-ouvert-index` |
| `object_moved_changes_two_chunks` | rangement local | `monde-ouvert-index` |
| `index_patch_is_local` | correctif d'index sans recuisson | `monde-ouvert-index` |
| `wanted_cells_are_a_pure_function` | ordre des fils sans effet | `monde-ouvert-sources` |
| `wanted_cells_allocate_nothing` | C-2 | `monde-ouvert-sources` |
| `edge_oscillation_loads_once` | hystérésis | `monde-ouvert-sources` |
| `idle_world_costs_nothing`, `world_off_costs_nothing` | C-5, D16, DEC-101 | `monde-ouvert-sources` |
| `inflight_follows_measured_latency` | aucune valeur fixe de cellules en vol | `monde-ouvert-file` |
| `activation_allocates_nothing` | C-2 | `monde-ouvert-activation` |
| `cell_enters_at_dated_step` | DEC-169, même pas sur deux machines | `monde-ouvert-activation` |
| `half_cell_is_never_visible` | tranches cachées jusqu'à la fin | `monde-ouvert-activation` |
| `cell_unload_touches_only_its_rows` | aucun parcours, aucun ramasse-miettes | `monde-ouvert-activation` |
| `activation_runs_no_per_object_code` | `MO-F4` | `monde-ouvert-activation` |
| `late_cell_never_blocks_a_frame` | `MO-F1` | `monde-ouvert-retard` |
| `late_cell_keeps_coarse_collision` | le joueur ne tombe pas | `monde-ouvert-retard` |
| `server_streams_by_default` | `MO-F7` | `monde-ouvert-serveur` |
| `granted_cells_feed_relevance` | raccord avec 028 | `monde-ouvert-serveur` |
| `placed_object_id_is_stable` | identité sur deux machines et deux ordres | `monde-ouvert-objets-poses` |
| `promotion_has_no_visible_jump` | image identique avant et après la promotion | `monde-ouvert-objets-poses` |
| `placed_object_change_survives_reload` | `R-TV-20`, `MO-F10` | `monde-ouvert-ecarts` |
| `delta_with_old_base_is_migrated_or_kept` | migration déclarée ; rien ne se perd | `monde-ouvert-ecarts` |
| `hlod_rebuilds_only_touched_cells` | D10 | `monde-ouvert-lointain-construction` |
| `hlod_key_ignores_budget_and_threads` | clé de contenu stable | `monde-ouvert-lointain-construction` |
| `hlod_switch_waits_pages_and_pipelines` | `MO-F8` | `monde-ouvert-lointain-bascule` |
| `hlod_mask_hides_ready_children_only` | `MO-F9` | `monde-ouvert-lointain-bascule` |
| `removed_object_is_masked_in_hlod` | destruction sans reconstruction | `monde-ouvert-lointain-bascule` |
| `layer_change_is_dated_and_replicated` | couches | `monde-ouvert-couches` |
| `injected_layer_leaves_base_untouched` | couches injectées | `monde-ouvert-couches` |
| `fused_subworld_ids_are_derived` | sous-mondes | `monde-ouvert-sous-mondes` |
| `cell_offsets_are_exact_far_away` | table des décalages à 6 400 km | `monde-ouvert-precision` |
| `rebased_mode_never_moves_stored_positions` | T-MON-3 | `monde-ouvert-precision` |
| `region_load_uses_partial_projection` | raccord avec 006 | `monde-ouvert-editeur` |
| `two_authors_two_cells_merge_cleanly` | deux objets de deux cellules dans la même tranche : fusion sans conflit (006 §3.19) | `monde-ouvert-editeur` |
| `build_outputs_never_in_repository` | index, lointain, carte réduite hors du dépôt (§3.15) | `monde-ouvert-index` |
| `subworld_edit_in_place_writes_the_subworld` | l'édition en place écrit le document du sous-monde, pas le monde | `monde-ouvert-sous-mondes` |
| `subworld_edit_updates_loaded_placements_only` | les placements chargés suivent en direct ; les autres ne se chargent pas | `monde-ouvert-sous-mondes` |
| `subworld_override_stays_on_its_placement` | une surcharge ne touche qu'un placement | `monde-ouvert-sous-mondes` |
| `cell_ready_waits_its_rt_partition` | le lointain reste tant que la partition n'est pas construite | `monde-ouvert-rayons` |
| `rt_fallback_swaps_within_max_frames` | repli sans extension : échange en ≤ `world.rt.fallback_max_frames` images | `monde-ouvert-rayons` |
| `world_build_absent_from_shipped_build` | outil hors du livré | `monde-ouvert-index` |

### 12.3 Bancs préparatoires

| Banc | Mesure | Décide |
|---|---|---|
| `prep-monde-cle` | 64 et 128 bits ; Morton, Hilbert, table de hachage ; 10⁶ morceaux : requêtes par seconde, mémoire ; tailles de cellule 32, 64, 128 m | `world.grid.main.cell_m`, ordre de l'index, `fit_tolerance` |
| `prep-monde-prediction` | taux de cellules en retard à 5, 55, 278 m/s sur profils NVMe, SATA, disque dur, mobile, réseau ; chargements répétés au bord | hystérésis, horizon, quantum |
| `prep-monde-activation` | cellules de 10³, 10⁴, 10⁵, 10⁶ entités ; cellule de 10⁴ rochers en instances ; débit soutenu (morceaux et entités par seconde) ; part d'image nécessaire pour le débit du §3.6.1 ; centile 99,9 du temps d'image à 120 Hz | `world.activate.budget_fraction` |
| `prep-monde-rayons` | entrée et sortie de 70 morceaux par seconde : temps de carte de la reconstruction, structure partitionnée contre repli ; images de retard du repli | `world.rt.build_budget_fraction`, `world.rt.fallback_max_frames` |
| `prep-monde-lointain` | pixels vides ou doubles pendant une traversée ; triangles dessinés ; temps de construction entier et incrémental de 100 km² | constructeur par défaut, `fade_frames`, bornes |
| `prep-monde-precision` | erreur en pixels et en mètres à 10, 100, 1 000, 6 400 km ; avec la table des décalages ; mode `rebased` sur appareil modeste | `world.origin.mode` |
| `prep-monde-ecarts` | 10⁴ et 10⁶ objets changés : taille, écriture en fond, relecture, migration | `world.delta.region_cells` |

### 12.4 Fiches des bancs de comparaison

| Banc | Monde | Côté Unreal | Ce qui est publié |
|---|---|---|---|
| `bench/cmp-traversee` | 16 km × 16 km, 10⁶ objets, 30 % en instances immobiles, objets posés par règles ; caméra scriptée par commandes à 5, 55, 278 m/s ; variante disque lent ; variante serveur à 16 clients | même monde reproduit, partition du monde, HLOD construits ; réglages par défaut | images par seconde (moyenne, 1 %), C-6, gels (nombre, durée), mémoire du serveur, C-11 |
| `bench/chargement-niveau` | même monde, départ au centre | idem | temps jusqu'à la première image complète |

### 12.4 bis Banc de l'éditeur face à Unreal : `bench/cmp-editeur-monde`

Même monde que `bench/cmp-traversee` (10⁶ objets), ouvert dans notre éditeur et dans celui d'Unreal
(partition du monde, un fichier par objet). Cache système vidé entre les essais ; NVMe ; même machine.

| Mesure | Définition | Seuil absolu | Seuil face à Unreal |
|---|---|---|---|
| ouverture du monde | de la commande d'ouverture à la vue 3D éditable, carte réduite et lointain montrés, aucune région chargée | ≤ 3 s | ≤ 0,5 × Unreal |
| chargement d'une région | région de 1 km² (~4 × 10⁴ objets), de `world.region.load` au dernier objet sélectionnable | ≤ 1 s ; aucune image de l'éditeur > 100 ms | ≤ 0,5 × Unreal |
| recherche dans l'index | texte et sorte sur 10⁶ descripteurs, monde non chargé | centile 99 ≤ 10 ms | ≤ 0,5 × Unreal (recherche dans la liste des objets) |
| mise à jour de la carte réduite | après le déplacement d'un objet, jusqu'à la tuile à jour | ≤ 2 s, en fond ; aucune image de l'éditeur > 1,5 × la médiane | Unreal : reconstruction par ligne de commande ; publié tel quel |
| ouverture après clonage | dépôt neuf, caches vides, jusqu'à la vue éditable | ≤ 10 s ; lointain en fond | publié |

Le côté Unreal se lance par un script de banc rangé dans `bench/`, avec machine, commande et commit.

Exemple : `examples/p6-monde`, un monde partitionné traversé par une caméra scriptée par commandes.

**Conçu sans être mesuré** : disques des consoles, Android, iOS ; mode `rebased` tant que l'appareil
modeste n'est pas sur le banc ; serveur Linux (machine de mesure : macOS).

## 13. Écarts, risques, questions ouvertes

### 13.1 Écarts au brief et aux règles

| Écart | Raison |
|---|---|
| le brief nomme `docs/specs/P6-monde-animation-audio-terrain-foules-film/372-monde-ouvert/003-monde-ouvert-sommaire-et-validation.md` ; ce design vit dans le dossier 372 | règle actuelle des specs (un dossier par spec) |
| une crate neuve `t3dd_world_build` | outil hors du livré ; à inscrire dans `16-decoupage-en-crates.md` |
| `bricks` et `image` en SHOULD | dépendent de 021 et d'une mesure de mémoire |

### 13.2 Risques

| Risque | Effet | Parade |
|---|---|---|
| le masque par cellule fille coûte trop dans la passe de tri | temps de carte | un bit lu par grappe ; mesuré par `prep-monde-lointain` ; repli : masque par cellule entière |
| le débit du §3.6.1 n'est pas tenu dans 0,08 de l'image | retard | le banc donne la part nécessaire ; `degrade` ; prédiction |
| pas de structure partitionnée hors des cartes NVIDIA récentes | lancer de rayons en retard d'échange | repli du §3.6.3, borné en images ; lointain tracé entre-temps |
| collision grossière trop grossière | le joueur flotte ou s'enfonce pendant un retard | borne réglable ; retard rare par prédiction |
| migrations d'écarts oubliées | écarts gardés non appliqués | signalé par `scene.cell_delta_base_changed` et `world.delta.list` ; rien ne se perd |
| 021 tarde | pas de `bricks` | lointain de végétation de 030 en attendant |
| brevets sur la bascule ou la prédiction | inconnu | recherche non faite ; au conseil avant les lots du lointain (étude `002` §5) |

### 13.3 Demandes aux autres designs

| Id | À qui | Demande | Pourquoi |
|---|---|---|---|
| `R-MO-1` | ECS (004) | des lignes insérées en tranches restent cachées aux requêtes du jeu jusqu'à la fin de leur lot d'origine | §3.6 : jamais une cellule à moitié |
| `R-MO-2` | 014 | un bit de masque par grappe lu dans la passe de tri ; un bit de masque par instance de bloc | §3.9, §3.11 |
| `R-MO-3` | 014 et 024 | lire la table des décalages de cellule pour les calculs en repère du monde | §3.14, T-RND-39 |
| `R-MO-4` | 017 | lire le centile 95 de latence par classe et le débit dans `IoStatus` sans verrou | §3.4, §3.5 |
| `R-MO-5` | 018 | tâches de cuisson `world_index`, `world_hlod`, `world_minimap`, réparties, avec clés de contenu | §3.11 |
| `R-MO-6` | 028 | lire les morceaux accordés par client ; répliquer l'état des couches | §3.8, §3.12 |
| `R-MO-7` | 027 | régions de simulation recentrées sur l'origine publiée en mode `rebased` ; corps fixes d'un morceau en un lot | §3.6, §3.14 |
| `R-MO-8` | `pnj-navigation-et-foules` | ranger les tuiles de navigation par `CellKey` ; s'abonner à `world.cell_activated` | T-IA-4 |
| `R-MO-9` | 030 | rien de neuf : `R-TV-20` est servi ici (§3.9, §3.10) ; 030 peut fermer sa demande | `R-TV-20` |
| `R-MO-10` | 029 | ranger les écarts de cellule dans la sauvegarde de partie ; écran de chargement pour `block` | §3.7, §3.10 |
| `R-MO-11` | 369 | valeurs par niveau : portées, `activate.budget_fraction`, `rt.build_budget_fraction`, bornes du lointain, `fade_frames` | §9 réglages |
| `R-MO-12` | 366 | la présence des auteurs se montre aussi sur la carte réduite | §3.15 |
| `R-MO-13` | 021 | constructeur en briques de voxels appelable par `t3dd_world_build` | §3.11 |
| `R-MO-14` | 006 | éditer un document composé à travers la transformation d'un placement (`WorldAffine`), écrire en source ou en surcharge, projeter en direct les seuls placements chargés | §3.13 |
| `R-MO-15` | 014 | structure de rayons partitionnée, une partition par morceau actif et par cellule de lointain, reconstruite sur la file asynchrone sous `world.rt.build_budget_fraction` ; repli à deux structures avec échange en fond ; « partition construite » lisible pour l'état « prête » | §3.6.3 |
| `R-MO-16` | 030 et 366 (le conducteur règle) | 030 : fermer `R-TV-20` ; 366 : savoir que les produits de cuisson du monde sont hors du dépôt et que la garantie de fusion vient de 006 §3.19 | §3.9, §3.15 |

### 13.4 Ce qui n'a pas pu être vérifié

- Le comportement d'Unreal sur disque lent (non lancé).
- Le contenu détaillé de la présentation de The Witcher 4.
- Le gain du masque par cellule fille : aucune source publique.
- Les brevets sur la bascule du lointain et la prédiction de streaming.
- Le coût de la collision grossière dans 027.

### 13.5 Questions pour le mainteneur (la recommandation en premier, DEC-088)

| Question | Recommandation | Autres choix | Tranché le 2026-12-19 (DEC-367) |
|---|---|---|---|
| Q-MO-1 Taille de cellule par défaut | **64 m**, alignée sur le terrain ; le banc confirme | 128 m (comme Trillion3D) ; 32 m | 64 m |
| Q-MO-2 Que voit le joueur quand une cellule est en retard sous lui ? | **Le lointain et sa collision grossière, jamais de gel** ; `slow` et `block` en options du jeu | geler comme Unreal ; ralentir par défaut | le lointain et sa collision grossière, jamais de gel |
| Q-MO-3 Le module `world` actif dans un nouveau projet ? | **Non** : un petit monde n'en a pas besoin ; un modèle de projet « monde ouvert » l'active | actif partout | non, module non actif par défaut |
| Q-MO-4 Imposteurs ré-éclairables (`image`) | **SHOULD, après mesure de mémoire** | MUST tout de suite ; abandon | imposteurs en option (SHOULD, après mesure de mémoire) |

### 13.6 Ce qui se tranche par la mesure

| Choix | Défaut | Banc |
|---|---|---|
| ordre de l'index | Morton | `prep-monde-cle` |
| hystérésis, temps de présence | 0,15 ; 2 s | `prep-monde-prediction` |
| part d'image de l'activation | 0,08 | `prep-monde-activation` |
| part de carte de la structure de rayons | 0,05 | `prep-monde-rayons` |
| constructeur par défaut | `merge` | `prep-monde-lointain` |
| fondu | 4 images | `prep-monde-lointain` |
| origine mobile | éteinte | `prep-monde-precision` |

## 14. Découpage en lots

Chaque lot commence par le nom court de la spec, `monde-ouvert`. Ordre conseillé ; un lot ne
commence qu'après la validation de ce design.

| Lot | Contenu | Dépend de |
|---|---|---|
| `monde-ouvert-index` | grilles, rangement, index et correctif, `t3dd_world_build` (sans lointain), essai hors du livré | ECS §3.22, 006, 018 |
| `monde-ouvert-sources` | `StreamingSource`, quantum, prédiction, hystérésis, cellules voulues ; C-5 | index |
| `monde-ouvert-file` | file, budget de lecture mesuré, demandes à 017, annulation | sources, 017 |
| `monde-ouvert-activation` | préparation, entrée et sortie en tranches, événements, datation | file, `R-MO-1` |
| `monde-ouvert-retard` | politiques `degrade`, `slow`, `block` ; collision grossière | activation, 027 |
| `monde-ouvert-serveur` | streaming du serveur, morceaux accordés | activation, 028 |
| `monde-ouvert-objets-poses` | naissance, identité, promotion (`R-TV-20`) | activation, 030, `R-MO-2` |
| `monde-ouvert-ecarts` | contenu des écarts, écriture en fond, migration déclarée | objets posés, 006 |
| `monde-ouvert-couches` | couches de contenu, couches injectées, panneau | activation, 028 |
| `monde-ouvert-sous-mondes` | modes `fused` et `whole` ; édition en place et son panneau | index, 006, `R-MO-14` |
| `monde-ouvert-rayons` | publication des partitions, état « prête » lié à la partition, repli | activation, 014, `R-MO-15` |
| `monde-ouvert-lointain-construction` | couches de lointain, `instances`, `merge`, `shell`, `custom`, clés, cuisson répartie | index, `t3dd_geometry`, `R-MO-5` |
| `monde-ouvert-lointain-bascule` | « prête », masque par fille, fondu, destruction | construction, `R-MO-2` |
| `monde-ouvert-precision` | origine publiée, table des décalages, mode `rebased` | activation, `R-MO-3`, `R-MO-7` |
| `monde-ouvert-editeur` | index des descripteurs, régions, épingles, carte réduite, aperçu, panneau « Monde » | index, lointain |
| `monde-ouvert-bancs` | `prep-monde-*`, `bench/cmp-traversee`, `bench/chargement-niveau`, `bench/cmp-editeur-monde`, `examples/p6-monde` | tous |
| `monde-ouvert-briques` (SHOULD) | constructeur `bricks` | 021 |
| `monde-ouvert-image` (SHOULD) | constructeur `image` | mesure de mémoire |

### 14.1 Ce que chaque lot lit avant de coder

Cette spec en entier ; l'étude `001` (§9, §11, §14) ; l'étude `002` ; les sections citées des designs
dont ce design dépend ; la règle `07-conventions-rust.md` ; pour les lots du lointain, l'étude de
Trillion3D sur le HLOD ; pour `monde-ouvert-objets-poses`, 030 §3.39 et `R-TV-20`. Chaque lot qui écrit un
algorithme vérifie sur internet la meilleure technique connue (DEC-313).

### 14.2 Ce que la relecture complète vérifie en plus (DEC-078)

- Aucun nœud du monde ne tourne à vide ; aucune allocation dans les nœuds chauds.
- Aucun verrou sur le chemin d'une image.
- `t3dd_world_build` absent du jeu livré.
- Aucune valeur en dur hors des constantes de format du §9.
- Aucun nom ni structure venant d'Unreal.

### 14.3 Toutes les lignes partagées, en un endroit

| Fichier hors des crates du monde | Ligne | Lot |
|---|---|---|
| `crates/t3dd_world/Cargo.toml` | `design =` vers ce sommaire | conducteur, avant le premier lot |
| `docs/regles/16-decoupage-en-crates.md` | `t3dd_world_build` (outil) | conducteur |
| `tools/check.sh` (`shipped-build`) | `t3dd_world_build` dans la liste des outils | `monde-ouvert-index` |
| registre des modules | module `world`, éteint dans un nouveau projet | `monde-ouvert-sources` |
| registre des sortes d'assets (018) | `world_index`, `world_hlod`, `world_minimap`, `hlod_layer` | `monde-ouvert-index`, `monde-ouvert-lointain-construction` |
