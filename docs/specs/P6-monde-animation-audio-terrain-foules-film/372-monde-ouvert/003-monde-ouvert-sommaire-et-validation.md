# Design — Monde ouvert : grilles et cellules, sources et prédiction, activation en lot sans saccade, lointain par grappes sans trou, couches de contenu, objets posés par règles et leurs écarts, grande précision, édition d'un monde plus grand que la mémoire

| | |
|---|---|
| **Chantier** | P6 |
| **Statut** | VALIDÉ (bloc « Validation ») |
| **Date** | 2026-12-19 |
| **Specs d'entrée** | `docs/specs/P6-monde-animation-audio-terrain-foules-film/372-monde-ouvert/001-etude-unreal-monde-ouvert.md` (en entier, §11 à §16 compris) ; étude `002-etude-recherche-monde-ouvert.md` (2026-12-19) ; brief `docs/specs/P6-monde-animation-audio-terrain-foules-film/000-presentation-du-chantier/001-chantier-monde.md` ; étude de Trillion3D sur le HLOD `docs/specs/P10-rendu-avance/021-geometrie-a-detail-infini/005-etudes-trillion3d-geometrie-et-lod-hlod.md` ; demande `R-TV-20` de 030 (`029-tests-bancs-risques-questions-et-lots.md` §13.3 bis) |
| **Crates concernées** | `t3dd_world` (existe, vide ; module `world`, couche 4) ; neuve : `t3dd_world_build` (outil, jamais dans le jeu livré) ; lignes partagées listées au §14.3 de la partie 008 |
| **Designs dont celui-ci dépend** | validés : `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` (`WorldPosition`, `relative_to`) ; `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` (§3.22 `CellKey`, `BatchOrigin::Cell`, lots de création) ; `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` (§3.20 projection partielle, §3.22.1 écarts de cellule, tranches) ; `docs/specs/P4-assets-et-chargement/017-chargement-des-assets-en-continu/007-chargement-sommaire-et-validation.md` (chargeur, classes de lecture, résidence) ; `docs/specs/P6-monde-animation-audio-terrain-foules-film/030-terrain-et-vegetation/020-terrain-et-vegetation-sommaire-et-validation.md` (§3.39) ; `docs/specs/P9-reseau-serveurs-et-production-virtuelle/028-reseau/010-reseau-sommaire-et-validation.md` (§3.12, §3.13) ; `docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/001-renderer-sommaire-et-validation.md` (§3.10 blocs d'instances immobiles) ; `docs/specs/P5-physique/027-physique/009-physique-sommaire-et-validation.md` (§3.8.2 formes cuites, régions) ; `docs/specs/P3-rendu-3d-editeur-et-personnages/369-niveaux-de-rendu/004-niveaux-de-rendu-sommaire-et-validation.md` (valeurs par niveau) ; à écrire : 021 géométrie à détail infini, `pnj-navigation-et-foules`, 366 travail en équipe |

Sources de ce design, lues le 2026-12-19 : l'étude d'Unreal `001` et l'étude de recherche `002` en
entier ; le brief du chantier ; les techniques T-MON-1 à T-MON-20 ; les décisions DEC-069, DEC-101,
DEC-169, DEC-195, DEC-196, DEC-198, DEC-205, DEC-208, DEC-217, DEC-264, DEC-313, DEC-322, DEC-323,
DEC-355, DEC-360, DEC-364 ; les designs ci-dessus aux sections citées ; le code de `t3dd_ecs`
(`identity/cell_key.rs` : `CellKey64`, `CellKey128`, `CellCoords`). Rien ne vient du code d'Unreal :
ses constats sont ceux de l'étude `001`. « Unreal » nomme l'app de référence, le concurrent à battre,
jamais un modèle (DEC-069).

## Parties du document

Le texte de ce design est rangé en parties. Cet index garde le titre, la table, les sections tenues
par les contrôles (§7, §8, §9, « Dans l'éditeur », §11, §16, Statut) et, pour chaque section
déplacée, son titre avec le lien vers sa partie.

| Partie | Contenu |
|---|---|
| [004-exigences-reponses-et-existant.md](004-exigences-reponses-et-existant.md) | 2. Exigences EX-1 à EX-18 et questions Q-1 à Q-6 de `001`, demande `R-TV-20`, décisions reprises, ce qui existe déjà, qui possède quoi, face à Unreal choix par choix, défauts locaux `MO-F1` à `MO-F13` |
| [005-architecture-cellules-sources-et-activation.md](005-architecture-cellules-sources-et-activation.md) | 3.1 à 3.8 : vue d'ensemble, grilles et rangement, index des cellules, sources et cellules voulues, file et chargement, activation et désactivation, retard, serveur |
| [006-objets-poses-lointain-couches-et-precision.md](006-objets-poses-lointain-couches-et-precision.md) | 3.9 à 3.15 : objets posés par règles et promotion (`R-TV-20`), écarts de cellule, lointain (construction, bascule, masquage), couches de contenu, sous-mondes placés, grande précision et origine mobile, édition d'un monde plus grand que la mémoire |
| [007-api-execution-memoire-commandes-et-reglages.md](007-api-execution-memoire-commandes-et-reglages.md) | 4. API publique ; 5. Modèle d'exécution ; 6. Mémoire ; 9. Commandes, événements, réglages |
| [008-tests-bancs-stack-ecarts-questions-et-lots.md](008-tests-bancs-stack-ecarts-questions-et-lots.md) | 10. Stack ; 12. Tests et bancs ; 13. Écarts, risques, demandes aux autres designs, questions ; 14. Lots |

## 1. Objectifs et non-objectifs

**Ce que ce design fait.** Il donne au moteur un monde plus grand que la mémoire. Le monde se découpe
en cellules à la cuisson. Les cellules arrivent autour des sources sans bloquer une image. Au loin,
un lointain léger les remplace. Il ajoute seulement ce qui manque : la clé de cellule (ECS), les
positions en `f64` (socle), le chargeur (017), le format des écarts de cellule (006), le placement
par règles (030), la pertinence par cellule (028) et les instances immobiles (014) existent déjà.

| Ce que ce design ajoute | Section |
|-------------------------|---------|
| les grilles de partition, le rangement des objets dans les cellules, l'index des cellules en mémoire projetée | §3.2, §3.3 |
| les sources de streaming, la prédiction `r + v × L`, les cellules voulues en fonction pure, l'hystérésis | §3.4 |
| la file à priorité et à budget, réglée par la latence mesurée du disque | §3.5 |
| l'activation et la désactivation en lots de colonnes, étalées sous budget, sans ramasse-miettes | §3.6 |
| le débit d'activation exigé, les définitions de saccade et de gel, la structure de rayons à l'entrée et à la sortie | §3.6.1 à §3.6.3 |
| la conduite en retard : lointain montré, jamais de gel | §3.7 |
| le streaming du serveur, actif par défaut | §3.8 |
| la naissance des objets posés par règles, la promotion d'instance à entité, leurs écarts (`R-TV-20`) | §3.9, §3.10 |
| le lointain : couches, constructeurs, bascule à l'erreur projetée, masquage par cellule fille, destruction | §3.11 |
| les couches de contenu et les couches injectées | §3.12 |
| les sous-mondes placés et leur édition en place | §3.13 |
| l'origine de rendu, la table des décalages de cellule, l'origine mobile en option | §3.14 |
| l'index des descripteurs, les régions chargées, les objets épinglés, la carte réduite ; où vivent les produits de cuisson ; la garantie de fusion entre deux auteurs | §3.15 |

**Non-objectifs, et où ils sont traités.**

| Sujet | Où |
|---|---|
| lecture des blocs, paquets, résidence des pages, contenu téléchargé | 017 |
| format de scène, tranches, projection partielle, format `t3dd.cell_delta.v1` | 006 |
| relief, végétation, graphe de placement, fiche `ObjectPlacement` | 030 |
| pertinence réseau, chargement daté chez le client | 028 |
| valeurs par niveau de rendu (portées, lointain) | 369 fixe les valeurs ; ce design déclare les réglages |
| hiérarchie de grappes, voxels, dessin du lointain | 014 (`t3dd_geometry`), 021 |
| régions de simulation de la physique | 027 |
| tuiles de navigation, foules | `pnj-navigation-et-foules` |
| édition à plusieurs, présence | 366 |
| serveurs par zones | P9b (T-MON-17) |
| lecteur 3D Tiles, module `geo` | P11 (T-MON-18) |
| module `planete` | P6c (T-MON-11), plus tard |
| météo et vent du monde | 030 et 026 (T-MON-13) |

**En quoi ce système fait mieux qu'Unreal.** Unreal est le minimum (DEC-069).

| Ce que le système fait mieux | Par rapport à quel constat de spec | Mesure qui le montrera |
|------------------------------|-------------------------------------|------------------------|
| **aucune saccade ni gel dus au streaming** : lot en colonnes, en parallèle, étalé sur plusieurs images, dans une part de l'image ; Unreal ajoute un niveau à la fois sur le thread de jeu et gèle en retard. Seuils : zéro gel (image > 100 ms ou temps arrêté) ; pas plus de saccades (image > 1,5 × la médiane) qu'en traversée sans streaming ; centile 99,9 ≤ 1,10 × la période visée ; débit ≥ 140 morceaux et 7 × 10⁵ entités par seconde (§3.6.1, §3.6.2) | `MO-F3`, `MO-F4`, CL-3 | `prep-monde-activation` (débit) ; `bench/cmp-traversee` (C-6, des deux côtés) |
| **aucun ramasse-miettes** au déchargement ; Unreal en force un après chaque déchargement | `MO-F2`, CL-2 | `prep-monde-activation` (temps de retrait) ; C-2 |
| **jamais de gel en retard** : lointain et sa collision grossière montrés ; Unreal vide ses chargements de façon synchrone | `MO-F1`, CL-1 | `bench/cmp-traversee --disque lent` : nombre et durée des gels, des deux côtés |
| **chargements en vol réglés par la mesure** du disque et du réseau ; Unreal : 4 cellules | `MO-F5`, CL-4 | `prep-monde-prediction` : taux de cellules en retard à 5, 55, 278 m/s |
| **hystérésis** en distance et en temps | `MO-F6`, CL-5 | `prep-monde-prediction` (chargements répétés au bord) |
| **serveur en streaming par défaut** | `MO-F7`, CL-6 | mémoire du serveur sur `bench/cmp-traversee` à 16 clients |
| **lointain sans trou ni recouvrement** : grappes masquées par cellule fille ; bascule à l'erreur projetée, prête quand les pages le sont | `MO-F8`, `MO-F9`, CL-7, CL-8 | `prep-monde-lointain` : pixels vides ou doubles pendant la traversée ; C-11 |
| **décor immobile sans objet de jeu**, promu à la demande ; Unreal : greffons expérimentaux | `MO-F12` | `prep-monde-activation` : cellule de 10⁴ rochers, temps d'entrée |
| **objets posés par règles sauvegardés** | `MO-F10`, CL-9 | `placed_object_change_survives_reload` |
| **un seul système d'origine** | `MO-F11`, CL-11, CL-12 | `prep-monde-precision` : erreur en pixels à 10, 100, 1 000, 6 400 km |
| **zéro travail à l'arrêt** | `MO-F13` | C-5 : `idle_world_costs_nothing` |
| **éditeur d'un grand monde plus rapide** : ouverture de 10⁶ objets ≤ 3 s, région de 1 km² ≤ 1 s, recherche ≤ 10 ms, chacun ≤ 0,5 × Unreal ; carte réduite à jour en ≤ 2 s en fond | étude `001` §4.5, CL-10 | `bench/cmp-editeur-monde` (§12.4 bis) |
| **lancer de rayons sans à-coup à l'entrée d'une cellule** : une partition reconstruite par morceau, sous budget ; repli écrit | aucun constat d'Unreal lu sur ce point | `prep-monde-rayons` |
| **image plus belle** (C-11) : moins de saut au passage du lointain | constat d'Unreal : bascule par cellule entière | `bench/cmp-traversee` : écart au rendu de référence pendant la traversée |

## 2. Exigences reprises des specs
[004-exigences-reponses-et-existant.md](004-exigences-reponses-et-existant.md)
### 2.6 Ce qui existe déjà et que ce design réutilise
[004-exigences-reponses-et-existant.md](004-exigences-reponses-et-existant.md)
### 2.7 Qui possède quoi
[004-exigences-reponses-et-existant.md](004-exigences-reponses-et-existant.md)
## 3. Architecture
[005-architecture-cellules-sources-et-activation.md](005-architecture-cellules-sources-et-activation.md)
### 3.1 à 3.8 Cellules, sources, file, activation, retard, serveur
[005-architecture-cellules-sources-et-activation.md](005-architecture-cellules-sources-et-activation.md)
### 3.9 à 3.15 Objets posés, écarts, lointain, couches, sous-mondes, précision, édition
[006-objets-poses-lointain-couches-et-precision.md](006-objets-poses-lointain-couches-et-precision.md)
## 4. API publique
[007-api-execution-memoire-commandes-et-reglages.md](007-api-execution-memoire-commandes-et-reglages.md)
## 5. Modèle d'exécution
[007-api-execution-memoire-commandes-et-reglages.md](007-api-execution-memoire-commandes-et-reglages.md)
## 6. Mémoire
[007-api-execution-memoire-commandes-et-reglages.md](007-api-execution-memoire-commandes-et-reglages.md)

## 7. Défauts évités

| # | S'applique ? | Réponse du design | Vérification |
|---|:---:|---|---|
| D1 | oui | Objets d'une cellule = entités en colonnes ; décor immobile = instances sans entité ; retrait par lot, handles générationnels ; aucun ramasse-miettes ; aucun `Rc` ni `Arc` | `cell_unload_touches_only_its_rows` ; revue |
| D2 | oui | Cellules voulues, préparation des lots, rangement des instances et des corps cuits : sur les workers ; insertion en colonnes par nœuds parallèles de la boucle d'image | `prep-monde-activation` (C-4) |
| D3 | oui | La cellule se prépare en fond (017 `prepare`) pendant que le pas N tourne ; elle entre au point de service, au pas N+k, datée | `cell_enters_at_dated_step` |
| D4 | oui | Tables des cellules, file, anneau d'événements réservés au départ ; lots de création réemployés (ECS 053) | **C-2** : `wanted_cells_allocate_nothing`, `activation_allocates_nothing` |
| D5 | oui | Descripteurs de cellule en format lisible sans désérialisation ; composants réfléchis par les macros de l'ECS | revue |
| D6 | oui | Aucun pipeline propre au monde ; la bascule du lointain attend que les pipelines de la cellule soient prêts (C-3 de 014) | `hlod_switch_waits_pipelines` ; C-3 |
| D7 | oui | Lointain dessiné par la géométrie virtualisée et les blocs d'instances de 014 ; masquage des grappes sur la carte | `prep-monde-lointain` |
| D8 | sans objet | aucune passe à nous ; le masquage est un tampon lu par la passe de tri de 014 | — |
| D9 | oui | Aucun script ; règles de placement en données (030) ; réactions à l'entrée par le journal de l'ECS, en Rust | revue |
| D10 | oui | Construction du lointain et de l'index incrémentale par clé de contenu ; une cellule changée se recuit seule ; le monde se recharge à chaud cellule par cellule | `hlod_rebuilds_only_touched_cells` ; `index_patch_is_local` |
| D11 | oui | Le mode Play garde le monde dans le processus enfant ; l'éditeur ne voit que les commandes | essai de plantage en mode Play |
| D12 | oui | Partition, `f64`, rendu relatif à la caméra, streaming du serveur, pertinence par cellule : dès la conception | `prep-monde-precision` ; `server_streams_by_default` |
| D13 | oui | Lecture par 017, en fond ; descripteurs en mémoire projetée ; aucun gel en retard | `late_cell_never_blocks_a_frame` |
| D14 | oui | Deux petites crates ; aucune générique publique ; l'outil `t3dd_world_build` hors du jeu | C-1 ; `dev.crate_graph.check` |
| D15 | oui | Activation étalée sous budget ; bascule du lointain sans saut ; aucune attente dans une image | **C-6** sur `bench/cmp-traversee` |
| D16 | oui | Sources dans le même quantum : aucun calcul ; aucune cellule en vol : aucun nœud ; module éteint : rien | **C-5** : `idle_world_costs_nothing`, `world_off_costs_nothing` |

Défauts locaux relevés par l'étude : `MO-F1` à `MO-F13`, chacun avec sa réponse et sa vérification, en
[004-exigences-reponses-et-existant.md](004-exigences-reponses-et-existant.md) (§2.9).

## 8. Techniques appliquées

| Technique | Niveau | Appliquée ici ? | Comment | Statut sur la machine de mesure |
|-----------|:---:|:---:|---------|------------------------------------|
| `T-MON-1` clé de cellule entière | MUST | oui (usage) | `CellKey` de l'ECS ; grilles en niveaux qui doublent (§3.2) | mesurable |
| `T-MON-2` matrices en double, une réduction | MUST | oui (usage) | `relative_to` du socle ; table des décalages de cellule pour la carte (§3.14) | mesurable |
| `T-MON-3` origine mobile en option | SHOULD | oui, éteinte | `world.origin.mode = rebased` déplace les régions, pas les positions (§3.14) | conçu sans être mesuré sur appareil modeste |
| `T-MON-4` sources, prédiction, budget, hystérésis | MUST | oui | §3.4, §3.5 | mesurable |
| `T-MON-5` autorité et présentation | MUST | oui | lot `BatchOrigin::Cell` daté pour l'autorité ; instances, corps cuits, tuiles hors photo (§3.6) | mesurable |
| `T-MON-6` activation par lots de colonnes | MUST | oui | §3.6 ; descripteurs en mémoire projetée (§3.3) | mesurable |
| `T-MON-7` identité d'un objet généré | MUST | oui (usage) | empreinte (graine, cellule, règle, rang) pour les objets posés (§3.9) | mesurable |
| `T-MON-15` sauvegarde par écarts de cellule | MUST | oui (usage) | format de 006 ; contenu et migration ici (§3.10) | mesurable |
| `T-MON-16` pertinence par cellule | MUST | oui (fourni à 028) | cellules accordées du serveur (§3.8) | mesurable |
| `T-MON-17` serveurs par zones | SHOULD | non | P9b | — |
| `T-MON-18` 3D Tiles | MUST (P11) | non | les tuiles passeront par la même file (§3.5) | — |
| `T-MON-20` outils de monde dans l'éditeur | SHOULD | oui | §3.15 ; panneau de monde | mesurable |
| `T-IO-2` streaming par distance et visibilité | MUST | oui | priorité par erreur projetée et cône (§3.5) | mesurable |
| `T-IO-9` producteur commun lointain et texture virtuelle | MUST | oui (usage) | la carte réduite et le lointain lisent le même rendu hors ligne (§3.11, §3.15) | mesurable |
| structure de rayons partitionnée | SHOULD | oui (demande à 014) | §3.6.3 ; repli écrit | partitionnée : conçue sans être mesurée (Metal n'a pas l'extension) ; repli : mesurable |
| `T-CPU-8` changements structurels en lot | MUST | oui | lots de création de l'ECS (§3.6) | mesurable |
| `T-IA-4` événements d'activation pour la navigation | MUST | oui | `world.cell_activated` (§9) | mesurable |
| `T-PHY-3` arbres fixes par cellule | MUST | oui (usage) | corps cuits de 027 (§3.6) | mesurable |
| `T-CAO-4`, `T-CAO-6` grandes maquettes | MUST | oui | une maquette est un monde à une grille ; projection partielle de 006 | mesurable |

### État de l'art

| Technique récente | Source (lue le 2026-12-19) | Ce que ce design en fait |
|---|---|---|
| géométrie statique extraite des objets, états physiques asynchrones | Unreal 5.6, Unreal Fest 2025 (étude `002` §2.1) | cas de base : décor sans entité, corps cuits |
| hiérarchie de grappes, construction rapide | meshoptimizer 1.0, exemple de hiérarchie de grappes (MIT, 2025) ; zeux 2025 | constructeur « fusion » par défaut, via `t3dd_geometry` |
| voxels en briques 4³ pour le feuillage lointain | Unreal 5.7 | constructeur « briques » quand 021 le fournit |
| imposteurs ré-éclairables à niveaux | RiLoD, EGSR 2025 | constructeur « image » en SHOULD |
| double émulée par deux simples, translation seule | Godot 4, Unreal 5 | rejeté sur la carte : table des décalages entiers (§3.14) |
| structure de rayons partitionnée | RTX Mega Geometry ; `VK_NV_partitioned_acceleration_structure` ; préversion DirectX du 2026-10-28 | une partition par morceau ; repli à deux structures (§3.6.3) |
| sections de scène en colonnes | Unity Entities 1.x | même idée ; chargements en vol mesurés, pas 4 |

### Notions tirées de Trillion3D

| Notion de Trillion3D | Sort | Raison |
|---|---|---|
| un lointain par cellule et par couche, construit depuis les objets d'origine | **retenu au niveau 0** ; niveaux hauts depuis les grappes du niveau inférieur | coût de construction (Q-4) |
| clés de contenu, construction incrémentale | **retenu** | D10 |
| admission des tâches par octets de travail, les plus longues d'abord | **retenu** dans `t3dd_world_build` | chemin critique |
| bascule par distance | **dépassé** : erreur projetée | leçon de Trillion3D (millions de triangles redessinés) |
| bascule après échauffement | **dépassé** : prête quand pages et pipelines le sont | `MO-F8` |
| atlas plafonné à 1 024 | **réglage** `world.hlod.atlas_max_px`, défaut par niveau de rendu (369) | aucune valeur en dur |
| 4 cellules en vol, rayon 100 m | **dépassé** : mesure du disque ; portée par grille | `MO-F5` |
| première image attendue jusqu'aux cellules visibles | **retenu** comme réglage `world.first_frame.wait` | écran de chargement net |

### Export web

| Fonction du système | Chemin 1 : par Trillion3D | Chemin 2 : notre moteur avec WebGPU | Ce que fait l'export |
|---------------------|:---:|:---:|----------------------|
| grilles, cellules, sources | réduite | gardée | chemin 1 : grilles converties au format de partition de la cible ; une grille hiérarchique devient sa grille et ses niveaux de lointain |
| lointain par grappes | réduite | gardée | chemin 1 : grappes aplaties au niveau de fusion le plus proche ; masquage par cellule fille perdu, dit |
| couches de contenu | réduite | gardée | chemin 1 : états chargé et actif fusionnés si la cible ne les sépare pas |
| objets posés et écarts | gardée | gardée | même format d'écart |
| serveur | sans objet | selon 028 | — |
| origine mobile | perdue | gardée | chemin 1 : avertissement nommé |
| outils de l'éditeur | sans objet | sans objet | outils hors jeu |

## 9. Surface de commande
[007-api-execution-memoire-commandes-et-reglages.md](007-api-execution-memoire-commandes-et-reglages.md) : lectures, sources, cellules, couches, lointain, objets posés, édition, événements (§9.1 à §9.7). Le brief demande au minimum : lire la grille, les cellules et leur état ; ajouter, déplacer, retirer une source ; forcer une cellule ; lire budgets et file ; lire et écrire une position en `f64` ; lire l'origine de rendu ; lister et commuter les couches ; événements de cellule et de retard. Tout y est.
### Réglages
[007-api-execution-memoire-commandes-et-reglages.md](007-api-execution-memoire-commandes-et-reglages.md) : table complète `world.*`, défauts et leur origine, constantes gardées et leur raison.
### Dans l'éditeur

Décision : DEC-063. Les panneaux sont faits des composants communs de l'interface (DEC-265) et
n'appellent que des commandes de §9.

| Ce que le système montre | Forme | Crate où ce code vit | Lot qui le livre | Commandes appelées |
|--------------------------|-------|----------------------|------------------|--------------------|
| carte réduite du monde entier, régions chargées, objets épinglés, sources, cellules colorées par état | panneau « Monde » | `t3dd_editor` | `monde-ouvert-editeur` | `world.minimap.get`, `world.region.*`, `world.pin.*`, `world.cells.list`, `world.source.list` |
| grille et état des cellules dans la vue 3D ; lointain montré ou non au-dessus des régions non chargées | outil de la vue 3D | `t3dd_editor` | `monde-ouvert-editeur` | `world.grid.list`, `world.cells.list`, réglage `world.editor.show_hlod` |
| inspecteur d'une cellule : contenu, octets, couches, dépendances, lointain, écart | lignes d'inspecteur | `t3dd_editor` | `monde-ouvert-editeur` | `world.cell.get`, `world.delta.get` |
| couches de contenu : liste, état dans l'éditeur, état initial en jeu | panneau | `t3dd_editor` | `monde-ouvert-couches` | `world.layer.list`, `world.layer.set_state`, `scene.*` |
| lointain : couches, construction en fond, progression, cellules périmées | panneau | `t3dd_editor` | `monde-ouvert-lointain-construction` | `world.hlod.status`, `world.hlod.build`, `job.*` |
| édition en place d'un sous-monde dans son contexte : placement choisi, cible (source ou surcharge), placements chargés sur le total | mode de la vue 3D, lignes d'inspecteur | `t3dd_editor` | `monde-ouvert-sous-mondes` | `world.subworld.edit_begin`, `world.subworld.edit_commit`, `world.subworld.edit_cancel`, `world.subworld.placements` |
| aperçu du streaming : une source simulée, file, retards, budgets | vue de diagnostic | `t3dd_editor` | `monde-ouvert-editeur` | `world.stream.status`, `world.source.add`, `world.stream.preview` |
| recherche d'un objet dans tout le monde, même non chargé | champ de recherche du panneau | `t3dd_editor` | `monde-ouvert-editeur` | `world.index.find` |

Rien n'est accessible uniquement par ces panneaux : ils n'appellent que des commandes de §9.

## 10. Stack et dépendances
[008-tests-bancs-stack-ecarts-questions-et-lots.md](008-tests-bancs-stack-ecarts-questions-et-lots.md) : aucune dépendance tierce neuve au jeu livré ; `meshopt` (MIT, déjà présent) dans l'outil seulement, par `t3dd_geometry`.

## 11. Alternatives rejetées

| Alternative | Pourquoi elle était envisageable | Pourquoi elle est rejetée |
|-------------|----------------------------------|---------------------------|
| un fichier par objet | aucun conflit entre deux auteurs | 006 §11 le rejette : un million de fichiers ; noms illisibles (étude `001`, CL-10) ; les tranches par identifiant ont les mêmes avantages |
| ajout au monde un niveau à la fois, sous budget, sur le thread de jeu | simple, sûr | `MO-F3` ; un lot en colonnes est plus rapide et parallèle |
| geler en retard | le joueur ne tombe pas sous le sol | `MO-F1` ; la collision grossière du lointain le tient |
| un nombre fixe de chargements en vol | simple | `MO-F5` ; le disque et le réseau se mesurent (017) |
| bascule du lointain par distance | simple, prévisible | leçon de Trillion3D ; l'erreur projetée suit l'écran et le niveau de rendu |
| lointain d'un niveau depuis les objets d'origine à chaque niveau | erreur minimale | coût O(n × niveaux) ; la hiérarchie de grappes borne déjà l'erreur |
| double émulée par deux simples sur la carte | précision partout | coût par sommet ; la table des décalages entiers suffit au repère du monde (T-MON-2) |
| origine mobile par défaut | simple sur petites machines | deux repères pour les positions stockées ; contraire à T-MON-1 ; reste une option |
| planificateur à part pour la génération autour des sources | séparation | deux files pour la même question (EX-18) |
| décor immobile en entités | un seul chemin | coût d'entrée et de mémoire par rocher ; `MO-F12` |
| serveur entièrement actif | aucune cellule à suivre | `MO-F7` ; mémoire = monde |
| construction du lointain dans le jeu livré | génération au premier lancement | D10 et règle « outils hors du livré » ; le jeu lit des cellules cuites |

## 12. Plan de tests et de mesures
[008-tests-bancs-stack-ecarts-questions-et-lots.md](008-tests-bancs-stack-ecarts-questions-et-lots.md) (§12.1 à §12.4)

## 13. Écarts, risques, questions ouvertes
[008-tests-bancs-stack-ecarts-questions-et-lots.md](008-tests-bancs-stack-ecarts-questions-et-lots.md) (§13.1 à §13.6)
### Questions pour le mainteneur
[008-tests-bancs-stack-ecarts-questions-et-lots.md](008-tests-bancs-stack-ecarts-questions-et-lots.md) (§13.5)
### Ce qui n'a pas pu être vérifié
[008-tests-bancs-stack-ecarts-questions-et-lots.md](008-tests-bancs-stack-ecarts-questions-et-lots.md) (§13.4)
## 14. Découpage en lots
[008-tests-bancs-stack-ecarts-questions-et-lots.md](008-tests-bancs-stack-ecarts-questions-et-lots.md) (§14 à §14.3)

## 15. Précisions après validation

Une précision s'écrit dans le texte du design, à sa place (DEC-322). Un changement de promesse repasse
par le mainteneur : statut `SOUMIS`, puis `VALIDÉ` (DEC-264). Aucune à ce jour.

## 16. Validation

> Réservé au mainteneur. Un agent ne remplit jamais ce bloc.

- Statut : VALIDÉ
- Date : 2026-12-19
- Décision et remarques : validé par délégation du mainteneur (« je te laisse les relire et confirmer qu'elles feront une app plus rapide et optimisée qu'Unreal avec les mêmes fonctionnalités », 2026-12-19). Relecture : fonctions face à Unreal, défauts D1 à D16, état de l'art vérifié sur internet. Manques comblés après relecture : bancs de l'éditeur face à Unreal, édition en place d'un sous-monde, structure de rayons par cellule, seuils chiffrés de l'absence de saccade, produits de cuisson hors du dépôt.
