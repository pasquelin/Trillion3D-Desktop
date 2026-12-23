# Design — Terrain et végétation : un sol en tuiles de 16 bits à plage propre, des plantes sans coût par instance, une herbe née sur la carte, un seul vent

| | |
|---|---|
| **Chantier** | P6 |
| **Statut** | VALIDÉ (bloc « Validation ») |
| **Date** | 2026-12-18 (DEC-298, DEC-299, DEC-302, DEC-313, DEC-323 à DEC-351 appliquées ; DEC-351 : les six réponses du mainteneur à ce design ; DEC-350 : origine des grands mondes par région ; DEC-348 : cinq niveaux de rendu ; DEC-349 : `024` possède le soleil et la météo, `026` lit le champ météo, `014` rend à une taille de rendu et une taille de sortie) |
| **Specs d'entrée** | `001-etude-reference.md` de ce dossier (l'app de référence 5.8 lue dans son source, §1 à §16, relue en entier le 2026-12-18) ; études `002-` à `012-` (arbres, herbe, 2026-12-15) ; études de Trillion3D `013-` à `016-` (lues en entier) ; mises à jour du 2026-12-18 `017-` (terrain), `018-` (végétation), `019-` (réponses, brevets ; section 1 = choix prouvés pris par DEC-342) ; brief `../000-presentation-du-chantier/003-chantier-terrain-vegetation.md` |
| **Crates concernées** | neuves, couche 4 : `t3dd_terrain`, `t3dd_terrain_render`, `t3dd_vegetation`, `t3dd_vegetation_render`, `t3dd_grass` ; touchées par des lignes nommées (coutures, §14) : `t3dd_editor`, `tools/crates.tsv`, `docs/regles/16-decoupage-en-crates.md` |
| **Designs dont celui-ci dépend** | validés : `P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` (Philox `t3dd_math::draw`, `WorldPosition`, journal) ; `163-reglages-sommaire-et-validation.md` ; `002-boucle-d-image/` (pas fixe, horloge du monde, sommeil) ; `004-monde-entites-et-composants/` (`CellKey`, origine de lot `Cell`, `world.cell.base_size_m`) ; `005-ordonnanceur-de-taches/` ; `006-scenes-et-sauvegarde/` (`t3dd.cell_delta.v1`, `project_cell`, historique par tuiles) ; `007-commandes-et-pilotage/` (grammaire, domaines `terrain`, `vegetation`) ; `P3-…/012-graphe-de-rendu/`, `013-shaders-et-pipelines/`, `014-rendu-de-la-scene/` (VALIDÉ : sections, tampon de visibilité, deux phases, `surface.slang`, choix du niveau §3.12). Brouillons lus, sans recouvrement : `015-eclairage-et-matieres/` (`ShadingClassDecl`, programmes de matière), `024-ombres-ciel-et-image/` (`t3dd_weather`, `wind_at`, vues `Shadow`, tranche `far`), `032-image-temporelle-…`, `P4-…/017-…` (`ResidencyClient`, `RuntimeKind`), `018-…` (sortes de cuisson), `P5-physique/027-physique/` (`physics.heightfield.set`, `MATERIAL_HOLE`), `P6-…/026-particules/` (Philox sur la carte), `019-animation/` ; spec seule : `P10-rendu-avance/031-textures-virtuelles/` ; à écrire : `docs/specs/P6-monde-animation-audio-terrain-foules-film/372-monde-ouvert/003-monde-ouvert-sommaire-et-validation.md` (service de cellules, P6), `docs/specs/P3-rendu-3d-editeur-et-personnages/369-niveaux-de-rendu/004-niveaux-de-rendu-sommaire-et-validation.md` (P3) |

Sources de ce design, lues le 2026-12-18 : la spec et les études de ce dossier en entier ; les décisions
DEC-141, DEC-142, DEC-148, DEC-298, DEC-299, DEC-302, DEC-313, DEC-323 à DEC-351 (« Choix du mainteneur » des specs,
texte dans les specs) ; les règles `docs/regles/02` à `05`, `07` à `11` ; les
designs ci-dessus, aux sections citées ; le code de `crates/` cherché par nom (partie 021, §3.3). Chaque technique
cite sa source (lien et date) ou la spec d'entrée. Ce qui n'est pas prouvé porte « à mesurer » et son banc.

**Précision de lecture de la spec d'entrée, écrite dans son texte le même jour** (`001-etude-reference.md`,
EX-27, EX-31, EX-60) : EX-60 était faux (les saisons de l'herbe existent dans Microsoft Flight Simulator 2024,
entretien du 2024-11-29, et dans Assassin's Creed Shadows, SIGGRAPH 2025 : étude `018` §1) ; EX-31 est prouvé
(Ghost of Tsushima, GDC 2021 ; Ghost of Yōtei, GDC 2026 : étude `018` §2.2) ; EX-27 gagne l'art antérieur de Spore
(Willmott 2007) et prend le générateur unique du socle (partie 027, §3.40).

## Parties du document

Le texte de ce design est rangé en parties. Cette tête garde le titre, la table, les sections que les contrôles
lisent (§7, §8, §9, §11, §16) et, pour chaque autre section, son titre et le lien vers sa partie.

| Partie | Contenu |
|---|---|
| [021-exigences-reponses-existant-et-frontieres.md](021-exigences-reponses-existant-et-frontieres.md) | 1. Objectifs détaillés ; 2. Exigences EX-1 à EX-65, questions Q-1 à Q-18, décisions du mainteneur ; 3.1 à 3.4 Ce qui existe et que ce design réutilise, qui possède quoi, demandes aux autres designs |
| [022-architecture-modules-execution-memoire-et-chemins.md](022-architecture-modules-execution-memoire-et-chemins.md) | 3.5 à 3.12 Modules et crates (DEC-101), flux d'une image, petite et grosse machine, table des chemins ; 5. Modèle d'exécution ; 6. Mémoire |
| [023-terrain-tuiles-stockage-et-tres-grands-mondes.md](023-terrain-tuiles-stockage-et-tres-grands-mondes.md) | 3.13 à 3.20 La tuile de hauteur, la règle de quantification, la pyramide, les trous, la carte d'indices, le fichier source et la cuisson, le chargement, les très grands mondes |
| [024-terrain-rendu-matieres-et-ombres.md](024-terrain-rendu-matieres-et-ombres.md) | 3.21 à 3.28 Le choix des nœuds sur la carte, les paquets de 8 × 8 mailles, le fondu des sommets, la source de géométrie, la matière du sol, le relief fin (déplacement de la surface, §3.25 bis), la texture virtuelle, l'horizon pour l'ombre lointaine, rien quand rien ne change |
| [025-terrain-edition-modification-en-jeu-splines-et-sol.md](025-terrain-edition-modification-en-jeu-splines-et-sol.md) | 3.29 à 3.36 Les couches d'édition, les pinceaux, l'annulation, la modification en jeu par opérations datées, la collision, le champ de contact, les splines, la requête de sol |
| [026-vegetation-arbres-placement-et-lointain.md](026-vegetation-arbres-placement-et-lointain.md) | 3.37 à 3.45 Les espèces, le registre de 16 octets, le placement par règles (plantes et objets quelconques), le tri sur la carte, les représentations, l'imposteur, l'estampe, le vent des plantes, la collision, l'arbre sur sol creusé |
| [027-herbe-generee-sur-la-carte.md](027-herbe-generee-sur-la-carte.md) | 3.46 à 3.55 L'herbe : semis par Philox, deux passes, couverture constante, le brin, la lumière, les ombres, l'interaction, la coupe, les niveaux de rendu, le régulateur |
| [028-api-publique-et-reglages.md](028-api-publique-et-reglages.md) | 4. API publique ; 9 (suite). Réglages et constantes |
| [029-tests-bancs-risques-questions-et-lots.md](029-tests-bancs-risques-questions-et-lots.md) | 10. Stack et frontières ; 12. Plan de tests et de mesures ; 13. Écarts, risques, questions ; 14. Découpage en lots ; 15. Précisions après validation |

## 1. Objectifs et non-objectifs

Résumé ; le détail est dans la partie 021, §1.

**Ce que ce design livre.** Un sol de la taille d'un monde ouvert : relief, matières, trous, collision,
édition dans l'éditeur, modification pendant le jeu, routes et rivières par splines. Des plantes par
millions : arbres, buissons, rochers, posés à la main ou par règles. Une herbe générée sur la carte
graphique, sans mémoire par brin. Un seul vent (celui du ciel, `024`) pour tout ce qui bouge.

**Ce qu'il ne livre pas.** L'eau (module `water`, domaine réservé, P6) ; le champ de vent lui-même (`t3dd_weather`,
`024` §3.41) ; le service de cellules et les écarts sauvegardés (`docs/specs/P6-monde-animation-audio-terrain-foules-film/372-monde-ouvert/003-monde-ouvert-sommaire-et-validation.md`, P6 ; format de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.22) ; la
texture virtuelle (`031`, P10 ; le terrain s'y branche) ; les ombres à pages et la tranche lointaine (`024`, `025`) ;
la lumière indirecte (`022`) ; le corps de collision (`027`) ; les grottes en volumes (T-MON-10, après banc).

**Unreal est le concurrent à battre, jamais un modèle** (DEC-323, DEC-069). Les gains visés, chacun avec son banc :

| Unreal fait (spec `001`) | Nous faisons | Gain attendu | Banc |
|---|---|---|---|
| niveaux de détail du terrain recalculés et envoyés à chaque image, même immobile (TVG-F1) | nœuds choisis sur la carte, passes éteintes si rien ne bouge | scène immobile : 0 passe, 0 octet envoyé | `bench/scene-immobile-gpu`, essai `still_terrain_submits_nothing` |
| élimination du terrain par le seul champ de vision, coupée avec ses ombres virtuelles (TVG-F22) | deux phases d'occlusion de `014` sur des paquets de 8 × 8 mailles | ≥ 30 % de triangles du terrain écartés derrière les collines (à mesurer) | `bench/terrain` (scénario « vallée ») |
| hauteur 16 bits sur une plage fixe : 0,78 à 2 cm de pas (TVG-F11) | 16 bits **par tuile**, pas en puissance de deux | 0,98 mm de pas pour 50 m de relief dans la tuile ; 1,56 cm pour 1 000 m | essai `step_follows_tile_range` |
| 4 octets de hauteur et normale + 1 octet par couche peinte, par échantillon | 2 octets de hauteur + 2 octets d'indice de matière | à 8 couches : 12 → 4 octets par échantillon, 3 fois moins (calcul, à mesurer) | `bench/terrain-streaming` (mémoire) |
| herbe placée par le processeur, un composant par image (TVG-F3) | semis sur la carte, aucune relecture | aucune herbe en retard à 30 m/s ; 300 000 brins en 1,5 ms au niveau `moyen` (cible) | `bench/herbe`, régime « très vite » |
| ~128 octets d'édition par instance de feuillage (TVG-F6) | 16 octets par instance posée, 0 octet par instance générée | 8 fois moins pour les posées | `bench/vegetation` (mémoire) |
| un composant par type et par cellule, arbre de grappes parcouru par le processeur (TVG-F4, TVG-F5) | un registre par monde, tri à étages sur la carte | coût processeur de la végétation : 0 µs par image à 10⁷ instances (cible) | `bench/vegetation` |
| vent réservé à un format d'arbre (TVG-F7) | `wind_at` de `024`, lu par herbe, arbres, buissons | un seul champ ; 0 invalidation d'ombre au vent nul | `bench/herbe` B-herbe-5, `bench/vegetation` |
| aucune modification du sol en jeu (TVG-F18) | opérations datées, collision au même pas | cratère visible et solide au pas suivant | essai `crater_is_solid_next_step` |
| fusion GPU puis relecture de quelques images (TVG-F10) | pinceau sur le processeur, envoi de la seule tuile | collision à jour à l'image du trait | `bench/terrain-edition` |

C-10 (plus d'images par seconde, cible le double) et C-11 (image plus proche de la référence, plus stable) se
mesurent sur `bench/cmp-terrain-vegetation` (étude `019` §6, point 8) et `bench/cmp-traversee` (CMP-3), avec les
trois configurations d'Unreal de la spec (§14, bancs proposés).

## 2. Exigences reprises des specs

Partie [021](021-exigences-reponses-existant-et-frontieres.md), §2 : les soixante-cinq exigences, les dix-huit
questions, les exigences et questions des études de Trillion3D et des arbres, chacune avec sa réponse.

## 3. Architecture

- §3.1 à §3.4 (existant réutilisé, qui possède quoi, demandes aux autres designs) : partie [021](021-exigences-reponses-existant-et-frontieres.md).
- §3.5 à §3.12 (modules, flux, machines, chemins) : partie [022](022-architecture-modules-execution-memoire-et-chemins.md).
- §3.13 à §3.20 (tuiles, stockage, très grands mondes) : partie [023](023-terrain-tuiles-stockage-et-tres-grands-mondes.md).
- §3.21 à §3.28 (rendu du terrain) : partie [024](024-terrain-rendu-matieres-et-ombres.md).
- §3.29 à §3.36 (édition, modification en jeu, sol) : partie [025](025-terrain-edition-modification-en-jeu-splines-et-sol.md).
- §3.37 à §3.45 (végétation) : partie [026](026-vegetation-arbres-placement-et-lointain.md).
- §3.46 à §3.55 (herbe) : partie [027](027-herbe-generee-sur-la-carte.md).

**Les trois décisions qui portent tout le reste.**

1. **Une seule image des surfaces.** Le terrain, les arbres et l'herbe écrivent dans le tampon de visibilité de
   `014` par des **sources de paquets** déclarées (`GeometrySourceDecl`, demande `R-TV-1`), dans ses deux phases
   d'occlusion, ses groupes de tramage et sa reconstruction `surface.slang`. Aucun G-buffer à part, aucune passe
   d'éclairage à part : l'herbe et les feuilles reçoivent ombres, brouillard, lumière indirecte et agrandisseur comme
   le reste (étude `010` §3.3 point 4).
2. **Une tuile de sol = une cellule du monde de niveau 0** (`world.cell.base_size_m`, 64 m, DEC-342), stockée en
   16 bits à plage propre, avec une règle de quantification qui rend les bords de deux tuiles identiques au bit
   (§3.14). Le relief de base n'est jamais réécrit en jeu : les modifications sont des **opérations datées**
   rastérisées en une couche d'écart (§3.32), lues de la même façon par le rendu, la collision et la navigation.
3. **Aucune donnée par plante qu'on peut recalculer.** L'herbe naît d'un tirage Philox du socle (`t3dd_math::draw`)
   à chaque image où elle doit changer ; un arbre généré naît de la règle de sa cellule à l'arrivée de la cellule ;
   seul un arbre posé à la main coûte 16 octets. Le lointain est un imposteur ou une estampe dans le sol, choisis par
   erreur d'écran (DEC-298 (4), DEC-342).

## 4. API publique

Partie [028](028-api-publique-et-reglages.md), §4.

## 5. Modèle d'exécution

Partie [022](022-architecture-modules-execution-memoire-et-chemins.md), §5.

## 6. Mémoire

Partie [022](022-architecture-modules-execution-memoire-et-chemins.md), §6.

## 7. Défauts évités

| # | S'applique ? | Réponse du design | Vérification |
|---|:---:|---|---|
| D1 | oui | Aucune plante ni tuile n'est une entité tant qu'elle n'a pas d'autorité : registre de 16 octets par instance (§3.38), tuiles en tableaux de la carte. Un arbre abattu devient une entité à handle générationnel. Aucun `Rc`/`Arc` dans les données de jeu | revue : aucun `Rc`/`Arc` hors des tables de module ; `vegetation_instances_are_not_entities` |
| D2 | oui | Rastérisation des opérations, pinceaux, placement par règles, cuisson : tâches de l'ordonnanceur, par tuile ou par cellule, en parallèle ; aucun fil créé | `terrain_creates_no_thread` ; `brush_scales_with_workers` (1 à N workers) |
| D3 | oui | Les passes du sol, des plantes et de l'herbe sont dans la contribution de rendu de `014` ; la simulation (opérations, collision) est au pas du monde ; la carte lit l'état publié | essai `ops_applied_at_step_not_at_image` |
| D4 | oui | Listes de la carte dimensionnées par des plafonds (brins, paquets, instances) ; atlas de tuiles et anneaux réservés au chargement ; zéro allocation par image | `terrain_image_allocates_nothing`, `grass_image_allocates_nothing`, `vegetation_image_allocates_nothing` (allocateur qui compte, C-2) |
| D5 | oui | Composants et réglages par `#[derive(Reflect)]`, `#[derive(Settings)]` ; aucune réflexion à l'exécution sur le chemin chaud | revue de la crate ; C-9 |
| D6 | oui | Matière du sol = un seul programme (`terrain_ground`) quelle que soit la palette ; une classe `thin_foliage` ; recettes déclarées au chargement ; aucune variante par couche | `terrain_creates_no_pipeline_after_load` (C-3) ; `palette_size_changes_no_recipe` |
| D7 | oui | Tri du terrain (nœuds, paquets), des plantes (cellules, instances, niveaux) et de l'herbe (tuiles, brins) sur la carte ; quatre groupes de tramage de `014`, jamais un dessin par instance | `draw_count_does_not_grow_with_instances` (10³ à 10⁷) |
| D8 | oui | Toutes les passes déclarées au graphe de `012` dans les sections de `014` ; barrières automatiques ; historiques du graphe pour les bits de visibilité | revue des déclarations ; validation du graphe en essai |
| D9 | sans objet | aucun script : règles de placement en données, évaluées par du Rust compilé | — |
| D10 | oui | Une retouche recuit la seule tuile touchée, ses voisines de bord et sa chaîne de pyramide (§3.18) ; aperçu immédiat sans cuisson | `bench/terrain-edition` ; `edit_recooks_only_touched_tiles` |
| D11 | oui | La modification en jeu et la génération tournent dans le processus du jeu ; l'éditeur ne fait que des commandes | essai de `docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md` (« Jouer » en processus enfant) |
| D12 | oui | Tuiles et cellules sur `CellKey` ; positions `f64` ; une seule réduction vers `f32` relative à la caméra ; hauteurs dans le repère de la cellule (DEC-330) ; opérations datées rejouables | `far_tile_has_same_error_at_10000_km` ; `ops_replay_same_heights` |
| D13 | oui | Tuiles, cellules de plantes, imposteurs : chargés par `017` (`ResidencyClient`), installés hors de l'image ; aucune lecture de la carte attendue | `terrain_never_waits_a_read` ; `bench/terrain-streaming` (aucune image manquée) |
| D14 | oui | Cinq petites crates ; aucun générique public entre crates ; types concrets | `dev.crate_graph.check` |
| D15 | oui | Aucun travail long dans l'image : installation de tuile et de cellule sous budget en millisecondes ; régulateur de l'herbe sans lecture bloquante | C-6 sur `bench/terrain-streaming` et `bench/herbe` |
| D16 | oui | Faits du processeur ajoutés à l'interrupteur de vue de `014` §3.17 : version des tuiles, version des plantes, vent animé dans la fenêtre ; vent nul et caméra fixe = 0 passe | `still_terrain_submits_nothing`, B-herbe-9, B-arbres-9 |

Défauts locaux relevés par la spec (`001` §11) :

| Défaut de spec | Réponse du design | Vérification |
|----------------|-------------------|--------------|
| `TVG-F1` niveaux refaits à chaque image | nœuds choisis sur la carte, passe éteinte sans mouvement (§3.28) | `still_terrain_submits_nothing` |
| `TVG-F2` herbe mise à jour à chaque image | herbe sans état ; étages sautés si vue, vent et pousseurs immobiles (§3.55) | B-herbe-9 |
| `TVG-F3` herbe en retard derrière un véhicule | semis sur la carte dans l'image, aucune création étalée (§3.47) | `bench/herbe` régime « très vite » : brins manquants comptés = 0 |
| `TVG-F4` feuillage parcouru par le processeur | tri à étages sur la carte (§3.40) | `bench/vegetation` : temps processeur |
| `TVG-F5` un composant par type et par cellule | un registre par monde (§3.38) | essai de compte : 1 table quel que soit le nombre d'espèces |
| `TVG-F6` 128 octets par instance | 16 octets (§3.38) | `instance_record_is_16_bytes` |
| `TVG-F7` vent réservé à un format d'arbre | `wind_at` pour tout (§3.43) | essai : herbe et arbre lisent la même valeur en un point |
| `TVG-F8` vent qui invalide les ombres | pose de repos au-delà d'une distance, vent nul = rien (§3.44, §3.52) | B-herbe-5, B-arbres-7 |
| `TVG-F9` maillage cuit périmé après retouche | aucun maillage cuit : le maillage est déduit des tuiles sur la carte (§3.22) | essai : retouche visible à l'image suivante |
| `TVG-F10` édition par fusion GPU et relecture | pinceau processeur, tuile envoyée la même image (§3.30) | `bench/terrain-edition` |
| `TVG-F11` 16 bits sur plage fixe, poids 8 bits | plage par tuile ; indice de matière 16 bits (§3.14, §3.17) | `step_follows_tile_range` |
| `TVG-F12` permutations de shaders du terrain | un programme, une source de géométrie (§3.25) | C-3 |
| `TVG-F13` plusieurs copies du relief | une tuile cuite ; copie 32 bits de la physique seulement pour les cellules actives (§3.33) | mémoire relevée par `bench/terrain-streaming` |
| `TVG-F14` HLOD du terrain par proxy | la pyramide est le lointain ; aucun HLOD de terrain (§3.15) | `bench/terrain` à 20 km de vue |
| `TVG-F15` arbres non recollés | hauteur relative au sol dessiné, lue par le tri (§3.45) | `tree_follows_sculpted_ground` |
| `TVG-F16` tuiles de placement répétées | hachage par cellule, aucune tuile répétée (§3.39) | `placement_has_no_period` |
| `TVG-F17` terrain dessiné jusqu'à cinq fois | une représentation pour l'image, les ombres, les rayons (§3.25) | revue ; compte des passes |
| `TVG-F18` aucune modification en jeu | opérations datées (§3.32) | `crater_is_solid_next_step` |
| `TVG-F19` herbe sans tri par brin | tri par brin sur la carte avec occlusion (§3.47) | B-herbe-1 (taux de rejet) |
| `TVG-F20` aucune interaction de l'herbe | champ de contact (§3.34) | B-herbe-7 |
| `TVG-F21` taille des brins en une loi uniforme | lois par espèce, touffe, pente, altitude (§3.49) | `blade_height_matches_law` |
| `TVG-F22` élimination faible et souvent éteinte | deux phases, toujours actives, indépendantes des ombres (§3.23) | `bench/terrain` |
| `TVG-F23` trous par matière masquée, deux seuils | un bit par maille, lu partout ; aucun changement de chemin (§3.16) | `hole_is_one_bit_everywhere` |
| `TVG-F24` semis de Halton cumulé | semis par position, indépendant des autres espèces (§3.47) | `species_change_moves_no_other_blade` |

## 8. Techniques appliquées

Le chemin de chaque plateforme et son état viennent de la table des chemins (partie 022, §3.12).

| Technique | Niveau | Appliquée ici ? | Comment | Statut sur la machine de mesure |
|-----------|:---:|:---:|---------|------------------------------------|
| `T-RND-1` élimination sur la carte, deux passes | MUST | oui | sources de paquets dans les deux phases de `014` (§3.23, §3.40, §3.47) | à mesurer ici |
| `T-RND-2` paquets, chemins `instances`, `indices`, `mesh` | MUST | oui | paquets de 8 × 8 mailles (§3.22) ; brins groupés en paquets (§3.48) ; le chemin est celui de `RenderPolicy` | à mesurer ici ; `mesh` indirect conçu sans être mesuré (Apple8) |
| `T-RND-3` tampon de visibilité | MUST | oui | une seule image des surfaces (décision 1) | à mesurer ici |
| `T-REG-2` une valeur par niveau de rendu | MUST | oui | tous les réglages de coût ont une valeur par niveau (partie 028) | mesuré ici après banc |
| `T-IO-1` chargement sans blocage | MUST | oui | `ResidencyClient` de `017` (§3.19) | à mesurer ici (Metal IO) |
| `T-IO-9` gestionnaire de résidence unique | MUST | oui | tuiles et cellules sont des unités de `017` | à mesurer ici |
| `T-RND-8` texture virtuelle du terrain | SHOULD | oui, chemin écrit, actif quand `031` existe | §3.26 ; chemin direct par défaut | conçu sans être mesuré |
| `T-RND-6` géométrie virtualisée pour le feuillage | SHOULD | plus tard (P10) | les modèles d'arbres passent par la géométrie dense de `014` quand elle est prise | conçu |
| `T-MON-1` clé de cellule | MUST | oui | tuile = cellule de niveau 0 (§3.13) | mesuré par `prep-monde-cle` |
| `T-MON-2` double précision, une réduction | MUST | oui | hauteurs dans le repère de cellule ; `t3dd_math::world` | `far_tile_has_same_error_at_10000_km` |
| `T-MON-4` chargement par sources, prédiction | MUST | oui | vitesse des vues de `017` dans le vœu de niveau (§3.19) | `bench/terrain-streaming` |
| `T-MON-5` autorité et présentation d'une cellule | MUST | oui | collision des troncs et écarts = autorité ; tuiles, herbe, imposteurs = présentation (§3.33, §3.44) | `cell_projection_is_pure` |
| `T-MON-6` activation par lots | MUST | sa part | collision d'une cellule de plantes en une forme composée (§3.44) | `prep-monde-activation` |
| `T-MON-7` génération en deux étages, déterministe | MUST | oui | règle lourde à la cuisson, légère à l'arrivée ; Philox (§3.39) | `placement_same_bits_x86_arm` |
| `T-MON-8` détail sur la carte | SHOULD | oui | herbe (§3.47) | à mesurer ici |
| `T-MON-10` carte de hauteurs par tuile, maillage par la carte, trous | MUST | oui | §3.13 à §3.22 | à mesurer ici |
| `T-MON-11` module `planete` | SHOULD | non dans ce design | la clé de cellule porte la face plus tard ; rien ici ne l'empêche (§3.20) | — |
| `T-MON-13` vent unique déterministe | MUST | sa part | lecture de `wind_at` (`024` §3.41) ; réponse des plantes ici | essai deux machines |
| `T-MON-15` sauvegarde par écarts | MUST | sa part | opérations dans `t3dd.cell_delta.v1` (§3.32) | `ops_round_trip_in_cell_delta` |
| `T-EDI-23` pinceaux, annulation par tuiles, couches | SHOULD | oui, adapté | pinceau sur le processeur, envoi de la tuile ; érosion sur la carte (§3.30) | `bench/terrain-edition` |
| `T-RND-29` rien ne bouge, rien ne coûte (ombres) | MUST | oui | version des tuiles et des plantes dans le journal de scène (§3.28) | B-arbres-9 |
| `T-RND-38` ombre par matière, feuillage à transmission mince | SHOULD | oui | classe `thin_foliage` (§3.50) | B-herbe-6 |
| `T-RND-39` ombre lointaine par champ de hauteur | SHOULD | oui | horizon cuit par tuile (§3.27), lu par `024` | `B-terrain-horizon` |
| `T-RND-43` vitesse universelle | MUST | oui | positions d'avant fournies par chaque source (§3.24) | essai de vitesse au vent |
| `T-GPU-8` passes fusionnées sur carte à tuiles | MUST (tuiles) | sa part | aucune écriture de profondeur dans le fragment ; aucun test d'alpha par défaut | mesuré par `bench/rendu-chemins` |

### État de l'art

Recherche refaite le 2026-12-18 (DEC-313) : les études `017` à `019` du même jour, plus deux vérifications de ce
design (CBT 2024, CDLOD 2009).

| Technique récente | Source et date | Gain attendu ici (images par seconde, qualité d'image) | Retenue ? | Mesure qui le justifie ou banc qui le montrera |
|-------------------|----------------|----------------------------------------------------------|:---:|---------------------------------------------------|
| Quadtree de terrain choisi sur la carte, occlusion | Far Cry 5, GDC 2018, https://media.gdcvault.com/gdc2018/presentations/TerrainRenderingFarCry5.pdf (≈ 0,1 ms de choix) | coût processeur nul ; triangles cachés écartés | oui | `bench/terrain` |
| Fondu des sommets continu par la distance, sans bande de couture | Strugar, CDLOD, JGT 14(4), 2009, https://doi.org/10.1080/2151237X.2009.10129287 ; code https://github.com/fstrugar/CDLOD | aucune fissure, aucune bande ; une seule grille | oui, adapté au tampon de visibilité (§3.24) | `seams_bit_exact_all_level_pairs` |
| Arbres binaires concurrents (bissection) sur la carte | Benyoub et Dupuy, HPG 2024, https://arxiv.org/abs/2407.02215 (résumé : triangulation évaluée en moins de 0,2 ms sur un matériel de niveau console ; tableau 3 de l'article : mise à jour de 0,084 à 0,1 ms sur AMD 6800 XT ; double précision sur la carte, §4.2) | maillage adaptatif du sol à l'espace | non pour la première version : demande la double précision sur la carte (absente des cartes Apple) et ne forme pas des paquets à cône ; au banc | `prep-monde-terrain` |
| Clipmaps de géométrie | Losasso et Hoppe 2004 ; brevet US 7,436,405 donné expiré (page, 2024-09-27, supposition) | moins de nœuds | non : dépend de l'altitude (Benyoub 2024, §1) ; au banc seulement | `prep-monde-terrain` |
| 16 bits par tuile, copie 32 bits pour la physique | FC5 (R16 par tuile) ; Tsushima GDC 2021 ; Jolt (plage par bloc) ; étude `017` §2.2 | précision indépendante de la taille du monde | oui (DEC-342) | `step_follows_tile_range` |
| Carte d'indices de matière + texture virtuelle | FC5 ; Call of Duty, Advances 2023 ; Tsushima ; étude `017` §2.3 | coût de pixel constant, sans permutation | oui (DEC-342) | `prep-terrain-matiere` |
| Ombre de relief par horizon compressé en Fourier | DLR, HPG 2025, https://elib.dlr.de/216096/1/hpg20251171.pdf | ombres lointaines douces en une passe | oui, à mesurer | `B-terrain-horizon` |
| Cratères comme quelques variables, appliqués par tuile | SBGames 2024, https://sol.sbc.org.br/index.php/sbgames/article/view/32332 | aucune grande carte de déformation | oui (opérations, §3.32) | `prep-terrain-deltas` |
| Édition qui ne touche jamais la source | Asobo, GDC 2022, https://media.gdcvault.com/GDC+2022/Speaker+Slides/Designing_Terrain_System_Fuentes_Lionel.pdf | mises à jour du relief compatibles | oui (couches, §3.29) | essai `base_never_rewritten` |
| Splines rastérisées par tuile | Bruneton et Neyret 2008, https://maverick.inria.fr/Publications/2008/BN08/article.pdf | une route se déplace sans s'empiler | oui (§3.35) | `spline_move_replaces_not_stacks` |
| Herbe en deux passes de calcul, dessin indirect | Ghost of Tsushima, GDC 2021, https://archive.thedatadungeon.com/ghost_of_tsushima_2020/documents/gdc_2021/gdc_2021_procedural_grass_in_got.pdf | aucune mémoire par brin | oui, sans relecture processeur (Yōtei en garde une, étude `018` §2.1) | B-herbe-1 |
| Brin en Bézier quadratique, largeur élargie au loin | AMD GPUOpen, 2024-03-20, http://gpuopen.com/learn/mesh_shaders/mesh_shaders-procedural_grass_rendering | couverture sans saut | oui (§3.49) | B-herbe-3, B-herbe-4 |
| Densité par rejet ordonné, espèces emboîtées | Willmott, Spore 2007, https://www.cs.cmu.edu/~ajw/s2007/0312-ObjectDistribution.pdf | sous-ensembles stables | oui, par seuil tiré par brin (§3.47) | `prep-herbe-seuil` |
| Bruit bleu à toute densité | Stealthy Blue Noise, 2026-11-09, https://doi.org/10.1145/3842562 | semis plus régulier | non pour la première version ; au banc | `prep-herbe-seuil` |
| Vent : vecteur, bruit, tourbillons | Tsushima, GDC 2021, https://media.gdcvault.com/GDC+2021/Rockenbeck-Bill-Blowing+from+the+West.pdf | un champ pour tout | oui (fourni par `024`) | essai deux machines |
| Distance d'arrêt d'animation bornée par l'erreur | NVIDIA, PACMCGIT 9(4), 2026-06-29, https://dl.acm.org/doi/full/10.1145/3820021 | aucune pose au loin | oui (DEC-342, §3.43) | `prep-vent-arret` |
| Végétation basse estampée dans le sol | même article, §8 ; Yōtei GDC 2026 | lointain sans instance | oui (DEC-342, §3.42) | `prep-vegetation-estampe` |
| Imposteurs 3D, un sommet par arbre | MSFS, GDC 2022 (lien ci-dessus) ; imposteurs ré-éclairables, EGSR 2025, https://doi.org/10.1111/cgf.70183 (résumé) | 10⁶ arbres lointains | oui, ré-éclairable (§3.41) | `prep-arbre-lointain` |
| Briques de voxels pour le lointain | l'app de référence 5.7 (expérimental) | pas de silhouette perdue | non : brevet de l'éditeur non cherché ; au banc après le conseil | `prep-arbre-lointain` |
| Saisons de l'herbe et des feuilles | MSFS 2024, https://gamerant.com/microsoft-flight-simulator-2024-interview-details-2020-improvements ; AC Shadows, SIGGRAPH 2025, https://advances.realtimerendering.com/s2025/content/Advances%202025%20-%20Raytracing%20the%20world%20of%20Assassin%27s%20Creed%20Shadows.pdf | couleur par saison | oui (§3.43, §3.49) | essai de couleur |
| Ombre de l'herbe lointaine portée par le sol | Yōtei GDC 2026, https://media.gdcvault.com/gdc2026/Slides/Wohllaib_Eric_Ambient_Diffuse_Lighting_in_Ghost_of_Yotei.pdf | ombre sans coût par brin | oui, ombre de couvert (§3.52), à accorder avec `024` | B-herbe-5 |
| Graphes de travail, nœuds de maillage | AMD GPUOpen, 2024-03-15 (1,64 × contre l'indirect, démo sans herbe) | moins de listes | suivi, jamais base (DEC-142) | B-herbe-2 où le matériel existe |

### Notions tirées de Trillion3D

Études `013` à `016`, lues en entier. Ce que l'étude classe « venu de l'app de référence » (`015` §8.2 et la
constatation de `001` §15) ne se reprend pas : bandes de garde 1,3 et 1,4, défauts du feuillage, tuile de 100 m et
graine 42, fondu tramé, grille de 256 m, branchement 16, mot « landscape », mode « feuillage ».

| Leçon, difficulté ou réglage relevé dans Trillion3D | Ce que ce design en fait | Test ou banc qui couvre la difficulté |
|-----------------------------------------------------|--------------------------|---------------------------------------|
| D-1 fissures entre niveaux, couture d'ombrage | dépassé : fondu de sommets avec cible lue dans la tuile parente ; bords identiques au bit par la règle de quantification (§3.14, §3.24) | `seams_bit_exact_all_level_pairs` (chaque paire de niveaux) |
| D-2 sauts de niveau, niveau différé jusqu'à la résidence | retenu : un nœud ne s'affine que si sa tuile est résidente ; parent toujours résident d'abord (§3.19) | `refine_waits_resident_tile` |
| D-3 niveau fin gardé à cause d'un trou | dépassé : le trou est un bit par maille, sans effet sur le choix du nœud (§3.16) | `hole_does_not_pin_finest_level` |
| D-5 bloc réécrit pendant sa coupe | sans objet en natif (navigateur) ; la tuile porte sa version, l'envoi part avec elle | `tile_version_travels_with_upload` |
| D-6 géométrie restée dynamique | dépassé : le terrain n'est pas une instance de `014` ; aucun état « mobile » | — |
| D-7 écriture hors de la plage de collision | retenu : décider avant d'écrire ; ici le corps est à `027`, la plage vient de la tuile et de l'écart (§3.33) | `write_beyond_range_rebuilds_field` |
| D-8 erreur de la bibliothèque à 2ⁿ + 1 échantillons | retenu comme essai de `027` ; nos tuiles ont 2ⁿ + 1 échantillons | essai de `027` cité (§3.33) |
| D-9 corps au repos qui tombe quand le sol monte | retenu : `physics.heightfield.set` réveille et remonte les corps (`027`) ; essai sur pente de 0,3 ici | `raised_ground_lifts_resting_body` |
| D-10 trous : rayons, roues, friction du quad | retenu : `MATERIAL_HOLE` et matière par maille (§3.16, §3.33) | `hole_lets_wheel_through` |
| D-11 herbe qui disparaît, jamais une image vide | dépassé : l'herbe n'a pas d'état ; aucune image sans herbe par construction (§3.47) | B-herbe-1 |
| D-12 point de mesure unique d'une copie | retenu : centre de la boîte de l'instance pour la coupe, le niveau et les ombres (§3.40) | `trunk_and_crown_switch_together` |
| D-13 dents d'ombre le long des arêtes | retenu : biais de réception sur le plan du triangle (demande à `024`) | mire `terrain-ombre-aretes` |
| D-14 mémoire des placements dans le navigateur | sans objet en natif ; plafond de 5 000 à l'export seulement | — |
| D-15 plancher d'espacement, points indépendants | retenu : hachage par cellule ; plancher d'espacement réglable (§3.39) | `placement_spacing_floor` |
| D-16 éclaircissement en bandes | dépassé : seuil par instance tiré de Philox (§3.39) | `thinning_has_no_bands` |
| D-17 cycle de vie des modules | retenu : éteindre pendant un chargement en vol ne laisse rien (§3.6) | `module_off_during_load_leaves_nothing` |
| D-18 végétation lointaine qui disparaît | dépassé : imposteur, puis estampe ; jamais un trou (§3.41, §3.42) | `far_forest_never_empty` |
| D-19 terrain sans lumière indirecte | dépassé : une seule représentation pour l'image et les rayons (§3.25) | revue avec `022` |
| erreur en pixels, marge de 10 % (origine à établir) | indice mesuré : seuil et marge de `014` §3.12 réutilisés pour les plantes | `prep-arbre-lointain` |
| herbe sur le processeur, « manque » nommé par le mainteneur | dépassé : herbe sur la carte (DEC-299 (2)) | B-herbe-1 |
| hauteurs en 32 bits flottants | dépassé : 16 bits par tuile, 32 bits pour la physique active | `bench/terrain-streaming` |
| 44 octets par instance du document | dépassé : 16 octets | `instance_record_is_16_bytes` |
| groupe de qualité sans végétation au niveau le plus bas de Trillion3D | dépassé : jamais zéro plante ; le niveau `minimal` garde imposteurs et estampe | `minimal_level_keeps_far_forest` |
| audit de l'herbe : semis répété, contre-jour par la caméra, relevé lié à la cadence, hauteurs 8 bits | dépassé : chaque défaut a son essai (EX-27 à EX-40, partie 021) | B-herbe-3, B-herbe-6, B-herbe-7 |

### Export web

| Fonction du système | À l'export web | Ce que fait l'export |
|---------------------|:---:|----------------------|
| tuiles 16 bits, pyramide, fondu de sommets | gardée | même format ; dessin par instances de grille (WebGPU sans maillage) |
| deux phases d'occlusion | réduite | une phase si le moteur web n'a pas la pyramide de l'image courante ; dit dans le rapport |
| indice de matière 16 bits, palette | réduite | palette ramenée au plafond de textures du moteur web ; avertissement nommé |
| texture virtuelle du sol | réduite | chemin direct |
| trous, opérations datées, collision | gardée | opérations transmises au moteur web |
| herbe sur la carte | gardée | calcul et dessin indirect par niveau (étude `016` §12.5) ; densité plafonnée |
| maillage par brin en shaders de maillage | perdue | chemin indirect |
| imposteurs, estampe | gardée | atlas convertis |
| registre de 16 octets | réduite | plafond de placements vivants du moteur web (D-14) ; le reste au lointain |
| horizon de l'ombre lointaine | perdue | ombre lointaine absente, dite |
| champ de contact | gardée | même texture torique |
| règles de placement lourdes | gardée | cuites avant l'export ; rien ne tourne dans la page |
| commande `terrain.export_web.check` | gardée | dit, avant l'export, ce qui est gardé, réduit ou perdu (T3D-8) |

## 9. Surface de commande

Règle : `docs/regles/09-tout-pilotable.md`. Domaines `terrain`, `vegetation`, `grass` (un par module, règle de
`commandes.md` §9.3). Les commandes destructrices passent par les transactions (annuler, rétablir) et acceptent un
essai à blanc. Les arguments complets sont dans la partie 028.

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Événements émis |
|---------------------|-----------|----------|-------|:---:|-----------------|
| `terrain.status` | — | module, terrains, tuiles résidentes par niveau, mémoire, budget, passes de la dernière image | aucun | non | — |
| `terrain.create` | `entity?`, `origin`, `extent_cells`, `samples_per_side`, `source` (chemin) | identifiant | crée le composant `Terrain` et sa source | non | `terrain.created` |
| `terrain.get` | `terrain` | étendue, niveaux, pas, palette, couches, splines | aucun | non | — |
| `terrain.list` | `page` | terrains | aucun | non | — |
| `terrain.destroy` | `terrain` | — | retire le terrain de la scène (source gardée sur le disque) | **oui** | `terrain.destroyed` |
| `terrain.import` | `terrain`, `file`, `format` (`exr`, `png16`, `raw16`), `region`, `vertical` (min, max m), `layer` | couche créée | lit un relief dans une couche d'édition neuve | non (une couche neuve) | `terrain.modified` |
| `terrain.export` | `terrain`, `region`, `level`, `what` (`composite`, `base`, `layer`), `format`, `file` | fichier | écrit hors de l'image | non | — |
| `terrain.ground.get` | `points` (≤ 4 096), `fields` | par point : hauteur, normale, pente, matière du sol, matière physique, trou, `loaded`, `level` | aucun | non | — |
| `terrain.sample.set` | `terrain`, `layer`, `points`, `height?`, `material?` | — | écrit dans une couche d'édition | non | `terrain.modified` |
| `terrain.layer.create`, `terrain.layer.destroy` | `terrain`, nom, place | identifiant | ajoute ou retire une couche d'édition | `destroy` : **oui** | `terrain.modified` |
| `terrain.layer.list`, `terrain.layer.get`, `terrain.layer.set` | `terrain`, `layer`, champs (ordre, force, verrou, masque, visible) | — | lit ou règle une couche | non | `terrain.modified` |
| `terrain.sculpt` | `terrain`, `layer`, `tool` (`raise`, `lower`, `smooth`, `flatten`, `ramp`, `noise`, `terrace`, `mirror`, `erode_thermal`, `erode_water`), `path` (points, pression), paramètres | rapport (tuiles touchées, ms) | un trait = un pas d'annulation | non | `terrain.modified` |
| `terrain.paint` | `terrain`, `layer`, `material`, `path`, `strength`, `mode` (`paint`, `erase`, `smooth`, `fill_rule`) | rapport | peint l'indice de matière | non | `terrain.modified` |
| `terrain.hole.set` | `terrain`, `layer`, `region` ou `path`, `on` | — | perce ou bouche | non | `terrain.modified` |
| `terrain.region.set` | `terrain`, `from` (terrain, région), `to` (origine, rotation de quart, miroir), `layer` | — | recopie une région (copier-coller, miroir) | non | `terrain.modified` |
| `terrain.palette.list`, `terrain.palette.get`, `terrain.palette.set`, `terrain.palette.add`, `terrain.palette.remove` | `terrain`, `index`, entrée (matière, matière physique, espèces d'herbe, hauteur de mélange, teinte lointaine, déformable, amplitude et niveau neutre du déplacement) | — | lit ou règle la palette du sol | `remove` : **oui** | `terrain.palette_changed` |
| `terrain.spline.create`, `terrain.spline.destroy` | `terrain`, sorte (`road`, `river`, `path`), points | identifiant | ajoute ou retire une spline | `destroy` : **oui** | `terrain.modified` |
| `terrain.spline.list`, `terrain.spline.get`, `terrain.spline.set` | `spline`, champs (largeur, pente latérale, matière, creuser, élever, eau) | — | règle une spline | non | `terrain.modified` |
| `terrain.spline.point.add`, `terrain.spline.point.remove`, `terrain.spline.point.set` | `spline`, rang, position, tangentes | — | édite un point | `remove` : **oui** | `terrain.modified` |
| `terrain.op.add` | `terrain`, `kind` (`crater`, `raise`, `flatten`, `imprint`, `paint`, `hole`), géométrie, valeurs, `target_tick` | rang de l'opération | modification en jeu, datée, rejouable | non | `terrain.modified` (au pas appliqué) |
| `terrain.op.list` | `cell`, `page` | opérations de la cellule | aucun | non | — |
| `terrain.op.clear` | `cell`, `before_tick?` | — | retire des opérations (outil, essai) | **oui** | `terrain.modified` |
| `terrain.cook.run` | `terrain`, `region?` | rapport (tuiles cuites, octets, ms) | recuit hors de l'image | non | `terrain.cooked` |
| `terrain.cook.status` | `terrain` | tuiles sales, en cours | aucun | non | — |
| `terrain.residency.list` | `terrain`, `level?` | tuiles résidentes, octets, âge | aucun | non | — |
| `terrain.stats.read` | `view?` | par passe : nœuds, paquets testés et gardés, triangles, ms de la carte | lecture différée | non | — |
| `terrain.lod.set` | `view?`, `forced_level?`, `frozen?` | — | diagnostic | non | — |
| `terrain.debug.view` | `view`, `mode` (`none`, `level`, `morph`, `tiles`, `residency`, `holes`, `material`, `delta`, `contact`, `horizon`, `occlusion`, `displacement`) | — | vue de diagnostic | non | — |
| `terrain.contact.status` | — | fenêtre, pousseurs actifs, texels écrits | aucun | non | — |
| `terrain.contact.pusher.add`, `terrain.contact.pusher.remove` | `entity?`, `at`, rayon, hauteur, force | entité | pose un pousseur d'essai | `remove` : **oui** | — |
| `terrain.contact.clear` | — | — | vide le champ de contact | **oui** | — |
| `terrain.export_web.check` | `terrain` | gardé, réduit, perdu | aucun | non | — |
| `vegetation.status` | — | module, cellules, instances résidentes, mémoire, plafonds atteints | aucun | non | — |
| `vegetation.species.list`, `vegetation.species.get` | `page`, `species` | espèces, champs, source des tailles | aucun | non | — |
| `vegetation.species.create`, `vegetation.species.set`, `vegetation.species.destroy` | `species`, champs | identifiant | règle la table d'espèces | `destroy` : **oui** | `vegetation.species_changed` |
| `vegetation.species.import` | `file` (table CSV), colonnes, licence, mention | rapport | importe des tailles réelles | non | — |
| `vegetation.instance.add` | `species`, `points` (position, rotation, échelle, drapeaux) | rangs | pose des instances | non | `vegetation.instances_changed` |
| `vegetation.instance.remove` | `region` ou `instances`, `mode` (`erase`, `fell`) | — | efface ; `fell` abat (entité qui tombe) | **oui** | `vegetation.instances_changed`, `vegetation.felled` |
| `vegetation.instance.list`, `vegetation.instance.get`, `vegetation.instance.set` | `region`, `page`, `instance`, champs | instances | lit ou règle | non | `vegetation.instances_changed` |
| `vegetation.paint` | `path`, `species` (mélange), `density_per_ha`, règles de pinceau, `mode` (`paint`, `erase`, `reapply`, `fill_rule`) | rapport | peint des instances | non | `vegetation.instances_changed` |
| `vegetation.rule.create`, `vegetation.rule.destroy` | `rule`, graphe | identifiant | règle de placement | `destroy` : **oui** | — |
| `vegetation.rule.list`, `vegetation.rule.get`, `vegetation.rule.set`, `vegetation.rule.check` | `rule`, champs | erreurs nommées | lit, règle, vérifie | non | — |
| `vegetation.rule.run` | `rule`, `region`, `executor` (`heavy`, `light`), `seed?` | rapport (points, fiches d'objets, ms) | lance une règle (hors de l'image) | non (résultat dans une couche) | `vegetation.instances_changed` |
| `vegetation.cell.list`, `vegetation.cell.status` | `region`, `cell` | cellules, instances, état | aucun | non | — |
| `vegetation.impostor.generate` | `species` | rapport | cuit l'imposteur | non | `vegetation.impostor_ready` |
| `vegetation.size.check` | `species?`, `region?` | hors enveloppe : liste | aucun | non | — |
| `vegetation.stats.read` | `view?` | par étage : cellules, instances, paquets, imposteurs, ms | lecture différée | non | — |
| `vegetation.debug.view` | `view`, `mode` (`none`, `representation`, `culled`, `wind`, `size`, `shadow_band`, `stamp`) | — | vue de diagnostic | non | — |
| `grass.status` | — | module, chemin, plafond, régulateur, dernière image | aucun | non | — |
| `grass.species.list`, `grass.species.get`, `grass.species.create`, `grass.species.set`, `grass.species.destroy` | `species`, lois de taille, couleurs, raideur, réponses | identifiant | règle une espèce | `destroy` : **oui** | `grass.species_changed` |
| `grass.histogram.read` | `species`, `sample` (`view`, `region`) | histogrammes de hauteur et de largeur, brin type | aucun | non | — |
| `grass.density.paint`, `grass.height.paint` | `species`, `path`, `mode` (`paint`, `erase`, `smooth`, `fill_rule`), force | rapport | peint la densité ou le facteur de hauteur | non | `grass.layer_changed` |
| `grass.cut.set`, `grass.cut.clear` | `region`, `height_m`, `regrow_s` | — | coupe ou relève l'herbe | `clear` : **oui** | — |
| `grass.exclusion.add`, `grass.exclusion.remove`, `grass.exclusion.list` | volume | identifiant | zone sans herbe | `remove` : **oui** | `grass.layer_changed` |
| `grass.stats.read` | `view?` | par étage : ms, brins générés, gardés, dessinés, rejets par test, paquets, mémoire | lecture différée | non | `grass.cap_reached`, `grass.regulating` |
| `grass.debug.view` | `view`, `mode` (`none`, `lod`, `density`, `culled`, `blade_count`, `overdraw`, `shadow_layer`) | — | vue de diagnostic | non | — |

Les réglages se lisent et s'écrivent par `setting.get` et `setting.set` (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`). Le choix du chemin de dessin,
du niveau de rendu, du régulateur et du profil d'un appareil sont des réglages, pas des commandes. Le vent se lit par
`weather.*` (`024`). L'image de référence passe par le mode de référence de `014` §3.19. Rien n'est accessible
uniquement par l'interface.

### Réglages

La table complète (nom, type, défaut et provenance, bornes, unité, portée, prise d'effet, valeur par niveau) et les
constantes gardées sont dans la partie [028](028-api-publique-et-reglages.md), §9.1 et §9.2.

### Dans l'éditeur

Décision : DEC-063. Les panneaux suivent la charte de Trillion3D (T3D-6) et n'emploient que les composants communs
(DEC-265). Les identifiants existants qui portent le mot « Foliage », venu de l'app de référence par Trillion3D (`015` §8.2) :
`ModuleFoliage`, `QualityFoliage`, `QualityFoliageHelp`, `KindFoliageType`, `NewFoliageTypeTitle`, `GroupFoliage`
(`crates/t3dd_editor/src/labels.rs`) et la teinte `Foliage` / `tint_foliage` (`crates/t3dd_editor/src/theme.rs`, ligne 500) sont
**renommés** vers le module `vegetation` par le lot `terrain-editeur-plantes` (partie 029, §14) ; `ModuleTerrain` se relie au
module `terrain`. Le texte affiché suit la charte de Trillion3D (T3D-6) et est montré à la porte.

| Ce que le système montre | Forme | Crate où ce code vit | Lot qui le livre | Commandes appelées |
|--------------------------|-------|----------------------|------------------|--------------------|
| couches d'édition du sol, ordre, verrou, masque | panneau « Sol » | `t3dd_editor` | `terrain-editeur-sol` | `terrain.layer.*` |
| outils de sculpture et pinceau (rayon, dureté, force, pression) | outil de la vue 3D | `t3dd_editor` | `terrain-editeur-sol` | `terrain.sculpt`, `terrain.paint`, `terrain.hole.set` |
| palette du sol (matière, matière physique, espèces d'herbe) | lignes d'inspecteur | `t3dd_editor` | `terrain-editeur-sol` | `terrain.palette.*` |
| splines (points, tangentes, largeur) | outil de la vue 3D | `t3dd_editor` | `terrain-editeur-sol` | `terrain.spline.*` |
| import et export du relief | dialogue du système | `t3dd_editor` | `terrain-editeur-sol` | `terrain.import`, `terrain.export` |
| niveaux, fondu, tuiles, résidence, trous, écarts, horizon | vue de diagnostic | `t3dd_editor` | `terrain-editeur-sol` | `terrain.debug.view`, `terrain.lod.set` |
| coût du sol par passe, barre de budget | panneau de mesure | `t3dd_editor` | `terrain-editeur-sol` | `terrain.stats.read` |
| palette d'espèces, tailles réelles, source des valeurs | panneau « Plantes » | `t3dd_editor` | `terrain-editeur-plantes` | `vegetation.species.*` |
| pinceau de plantes (densité en arbres par hectare en direct) | outil de la vue 3D | `t3dd_editor` | `terrain-editeur-plantes` | `vegetation.paint`, `vegetation.instance.*` |
| règles de placement (graphe en données), graine affichée | panneau | `t3dd_editor` | `terrain-editeur-plantes` | `vegetation.rule.*` |
| contrôle de taille réelle, mosaïque de seize instances, personnage de 1,8 m | vue de diagnostic | `t3dd_editor` | `terrain-editeur-plantes` | `vegetation.size.check`, `vegetation.debug.view` |
| représentations, bandes d'ombre, squelette de vent d'un arbre | vue de diagnostic | `t3dd_editor` | `terrain-editeur-plantes` | `vegetation.debug.view` |
| espèces d'herbe, lois de taille, histogramme, brin type à l'échelle | panneau « Herbe » | `t3dd_editor` | `terrain-editeur-herbe` | `grass.species.*`, `grass.histogram.read` |
| pinceaux de densité et de hauteur, zones sans herbe | outil de la vue 3D | `t3dd_editor` | `terrain-editeur-herbe` | `grass.density.paint`, `grass.height.paint`, `grass.exclusion.*` |
| pousseur d'essai, coupe, repousse | outil de la vue 3D | `t3dd_editor` | `terrain-editeur-herbe` | `terrain.contact.pusher.*`, `grass.cut.*` |
| coût de l'herbe par étage, plafond, régulateur | panneau de mesure | `t3dd_editor` | `terrain-editeur-herbe` | `grass.stats.read` |
| flèches du champ de vent | vue de diagnostic | `t3dd_editor` | `terrain-editeur-plantes` | `vegetation.debug.view` (mode `wind`), `weather.*` |
| valeurs par niveau de rendu (sol, plantes, herbe) | section du panneau « Qualité » (`QUALITY_SECTIONS`) | `t3dd_editor` | `terrain-editeur-herbe` | `setting.*` |

Rien n'est accessible uniquement par ces panneaux : ils n'appellent que des commandes de la table ci-dessus. Les
comparaisons avant/après (EX-49) passent par deux vues et une couche de réglages par vue (demande `R-TV-9`).

## 10. Stack et dépendances

Partie [029](029-tests-bancs-risques-questions-et-lots.md), §10 : aucune dépendance neuve.

## 11. Alternatives rejetées

| Alternative | Pourquoi elle était envisageable | Pourquoi elle est rejetée |
|-------------|----------------------------------|---------------------------|
| Terrain en maillage de paquets cuit (comme le terrain virtualisé d'Unreal) | réutilise la géométrie dense | périmé après chaque retouche (TVG-F9) ; reconstruction ; aucun jeu livré ne le fait (étude `019`, Q-1) |
| Clipmaps de géométrie | peu de nœuds, simple | niveau qui dépend de l'altitude (Benyoub 2024) ; gardé au banc |
| Arbres binaires concurrents (CBT) | moins de 0,2 ms sur matériel de console (résumé ; tableau 3 : 0,084 à 0,1 ms sur AMD 6800 XT), du sol à l'espace | double précision sur la carte, absente des cartes Apple ; triangles hors du format de paquets de `014` ; gardé au banc |
| Quantification de la hauteur sur une plage fixe pour tout le monde | plus simple | pas qui grandit avec le dénivelé (TVG-F11) ; DEC-342 tranche |
| Raccord des niveaux par effondrement d'arête sur le voisin | Trillion3D le fait | établi comme venu de l'app de référence (`015` §8.2) ; le fondu de sommets fait aussi bien sans lire le voisin |
| Masques de poids par couche (4 par texture) | liberté du mélange | mémoire et coût par couche ; 32 couches au plus chez Activision (étude `017` §2.3) |
| Herbe en copies d'un maillage, placées par le processeur | simple, déjà dans Trillion3D | retard derrière un véhicule (TVG-F3) ; mémoire par touffe |
| Herbe en G-buffer à part | l'audit web le proposait | double chemin d'éclairage ; le natif a un tampon de visibilité commun |
| Herbe stockée dans une carte relue par le processeur | coût stable | relecture, retard (TVG-F10) ; DEC-299 (2) l'écarte |
| Second générateur (PCG 32 bits) pour l'herbe | plus léger que Philox | deux générateurs : contraire à T-MON-7 et à `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` ; le coût de Philox se mesure (`prep-herbe-seuil`) |
| Profils d'herbe à part des niveaux de rendu | proposés par l'étude `010` | doublon des niveaux de rendu (REG-11) ; les profils deviennent des valeurs par niveau (partie 027, §3.54) |
| Fondu tramé entre représentations | caché à l'œil | établi comme venu de l'app de référence ; bascule sous le pixel à la place (§3.41) |
| Vent coupé par niveau de cascade d'ombre, quantifié en puissances de deux | parade d'Unreal (`001` CL-6) | ce serait pareil ; nous figeons la pose de repos par anneau de cellules (§3.44) |
| Voxels de feuillage au loin | Unreal 5.7 (expérimental) | brevet de l'éditeur non cherché ; au banc après le conseil |
| Élagage stochastique des feuilles | Pixar 2007 | brevet non cherché ; option après lecture du conseil (§13) |
| Enregistrer les traces hors de la vue et les rejouer près de la caméra | habitude de certains jeux | brevet US 11,534,688 ; nos écarts sont un état, un seul chemin de déformation (§3.32) |
| Lumière rebondie du sol par une carte vue du dessus | bon marché | brevet US 12,263,404 ; la lumière indirecte reste à `022` |
| Compression LERC des hauteurs | facteur 3 à 8 | brevet d'Esri hors de notre champ ; quantification par tuile et zstd de `017` |
| Relief fin par la tessellation d'un terrain virtualisé, ombres tirées d'un maillage de repli (Unreal) | relief en vrai volume | ombres qui scintillent, fissures aux mélanges de couches, fantômes en 5.7.3 (UE-214889, UE-363206, UE-370671) ; nos niveaux sous le niveau 0 gardent une seule surface pour l'image et les ombres (§3.25 bis) |
| Un second système pour poser bâtiments et accessoires | séparer plantes et objets | deux exécuteurs, deux déterminismes ; un seul graphe a une sortie « objets » (§3.39) ; leur naissance est au service de cellules (`R-TV-20`) |
| Règles de placement par graphe compilé en shader | un exécuteur sur la carte | deux codes pour une règle ; l'exécuteur unique sur processeur suffit (≈ 120 arbres par cellule de 64 m) |
| Pinceaux de sculpture sur la carte, relus ensuite | T-EDI-23 | relecture, collision en retard ; sur le processeur, la collision suit au même trait ; l'érosion reste sur la carte |

## 12. Plan de tests et de mesures

Partie [029](029-tests-bancs-risques-questions-et-lots.md), §12.

## 13. Écarts, risques, questions ouvertes

Partie [029](029-tests-bancs-risques-questions-et-lots.md), §13.

## 14. Découpage en lots

Partie [029](029-tests-bancs-risques-questions-et-lots.md), §14.

## 15. Précisions après validation

Une précision s'écrit dans le texte du design, à sa place (DEC-322). Un changement de promesse repasse par le
mainteneur : statut `SOUMIS`, puis `VALIDÉ` (DEC-264).

## 16. Validation

> Réservé au mainteneur. Un agent ne remplit jamais ce bloc.

- Statut : VALIDÉ
- Date : 2026-12-19
- Décision et remarques : validé par délégation du mainteneur (« je te laisse les relire et confirmer qu'elles feront une app plus rapide et optimisée qu'Unreal avec les mêmes fonctionnalités », 2026-12-19). Relecture : fonctions face à Unreal, défauts D1 à D16, état de l'art vérifié sur internet. Manques vus à la relecture écrits avant validation.
