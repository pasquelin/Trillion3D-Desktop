# Design — PNJ, navigation et foules : maillage par tuiles, chemins, évitement, niveaux d'IA sous budget, décision, perception, objets intelligents

| | |
|---|---|
| **Chantier** | P6 |
| **Statut** | VALIDÉ (bloc « Validation ») |
| **Date** | 2026-12-19 (décisions DEC-101, DEC-136, DEC-142, DEC-148, DEC-170, DEC-171, DEC-172, DEC-173, DEC-190, DEC-334, DEC-335, DEC-357, DEC-360, DEC-362) |
| **Specs d'entrée** | `001-etude-unreal-pnj-navigation-et-foules.md` de ce dossier (lecture de l'app de référence, 5.8) ; `../367-sequenceur-et-navigation/004-etude-reference.md` (partie C, navigation) et `002-…`, `003-…` (Trillion3D, partie B) ; `002-etude-recherche-pnj-navigation-et-foules.md` (2026-12-19) ; étude de base `docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/008-…` à `011-etudes-etude-pnj-navigation-*.md` ; brief `../000-presentation-du-chantier/004-chantier-pnj-navigation-foules.md` |
| **Crates concernées** | neuves : `t3dd_nav` (module `nav` et sous-modules), `t3dd_crowd` (modules `crowd`, `crowd_lanes`, `crowd_flow`, `crowd_gpu`), `t3dd_ai` (modules `npc`, `npc_perception`, `npc_smart_objects`, `npc_plan`, `npc_basics`), `t3dd_npc_language` (interface seule, module `npc_language`), `t3dd_test_scenes_npc` (mires) ; touchée : `t3dd_editor` (panneau « IA ») |
| **Designs dont celui-ci dépend** | validés : P1 (socle, réglages, commandes, ECS, ordonnanceur, boucle d'image, scènes) ; `027-physique` ; `019-animation` ; `020-audio` ; `030-terrain-et-vegetation` ; `029-script-et-code-de-jeu` ; `028-reseau` ; brouillons voisins : `365-outils-de-debogage`, `372-monde-ouvert` (en écriture), `367-sequenceur-et-film` |

Sources de ce design, lues le 2026-12-19 : la lecture `001` en entier ; la partie C de `367/004` ; la
partie B de l'étude de Trillion3D de 367 ; l'étude de base de 023 (`008` à `011`) ; l'étude `002` ;
les parties de 027 (§3.8, §3.13), 019 (§3.7, §3.33, §3.35.6), 020 (§3.30, demandes), 030 (`R-TV-13`,
§3.32), 029 (§3.3, §3.13, §3.63), 028 (§3.12), 365 (§3.3.3, §3.5) et de P1 (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.16,
`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.19, réglages §3.18) citées ici. Rien ne vient du source de l'app de référence : les
constats sur elle sont ceux de la lecture `001`.

## Parties du document

| Partie | Contenu |
|---|---|
| [004-architecture-modules-et-place-dans-le-pas.md](004-architecture-modules-et-place-dans-le-pas.md) | 3.1 à 3.8 : vue d'ensemble, existant réutilisé, propriétaires, crates et modules, place dans le pas, niveaux d'IA et marché du budget, données en colonnes, table des chemins |
| [005-navigation-maillage-tuiles-chemins-et-liens.md](005-navigation-maillage-tuiles-chemins-et-liens.md) | 3.9 à 3.18 : profils d'agent, tuiles et cellules (précision par tuile), cuisson, correction en jeu, requêtes, chemins à deux niveaux, liens à état, zones et portails, issues d'une requête, « rien ne change » ; 3.40 : navigation en volume |
| [006-foules-suivi-evitement-voies-et-champs.md](006-foules-suivi-evitement-voies-et-champs.md) | 3.19 à 3.27 : suivi et couloir, intention de mouvement, évitement à trois réalisations, champs de flux, voies et carrefours, population semée et circulation, simulation lointaine, promotion sans saut, foule sur la carte graphique |
| [007-decision-perception-et-objets-intelligents.md](007-decision-perception-et-objets-intelligents.md) | 3.28 à 3.39 : programme de comportement, utilité, emplois du temps, planificateur, mémoire typée, perception (vue, ouïe, prédiction, autres sens), requêtes de lieux, objets intelligents, interface du modèle de langage, réseau et déterminisme, politique apprise |
| [008-api-execution-memoire-commandes-et-reglages.md](008-api-execution-memoire-commandes-et-reglages.md) | 4. API publique ; 5. Modèle d'exécution ; 6. Mémoire ; 9. Surface de commande ; Réglages |
| [009-tests-bancs-stack-ecarts-questions-et-lots.md](009-tests-bancs-stack-ecarts-questions-et-lots.md) | 10. Stack ; 12. Tests et bancs ; 13. Écarts, demandes, risques, questions ; 14. Lots |

## 1. Objectifs et non-objectifs

**Objectifs.** Faire vivre des PNJ, du héros unique à la foule de dizaines de milliers, sous un
**budget de temps d'IA par pas** qui ne ralentit jamais le pas (DEC-171). Ils trouvent leur chemin
sur un maillage **cuit avec le monde et corrigé par tuile en jeu, sous budget** (DEC-357). Ils
s'évitent, décident, perçoivent, utilisent des objets du monde. Le moteur fournit le système ; le
jeu écrit les comportements en Rust ou en données, **sans script visuel** (DEC-190, règle « Tout en
Rust »). Tout est module au choix (DEC-101), tout est pilotable et réglable.

Le moteur ne sert pas qu'au jeu : le même système peuple une simulation de ville, une visite
d'architecture, une étude d'évacuation. La foule et la navigation sont donc utiles sans décision de
jeu.

**Non-objectifs, et où ils sont traités.**

| Sujet | Où |
|-------|----|
| mouvement du personnage (capsule, pente, marche, plates-formes), poupées, requêtes de collision | `027-physique` (§3.8, §3.13) ; ce design écrit l'intention de mouvement, 027 bouge le corps |
| pose, clips, foule animée sur la carte, quatre niveaux d'animation | `019-animation` (§3.7, §3.33, §3.35.6) ; ce design donne le niveau d'IA et l'intention |
| son, propagation, mélange | `020-audio` ; ce design **fournit** le graphe de zones et de portails qu'il lit (§3.16) |
| hauteurs, trous, matières du sol | `030-terrain-et-vegetation` (`R-TV-13`, `nav_geometry`) ; ce design les lit |
| cellules, partition, chargement, index de cases, origine des coordonnées | `372-monde-ouvert` (en écriture) et P1 (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.19) ; ce design s'y abonne |
| inventaire, capacités, dialogues, quêtes, conditions de jeu, contrats | `029-script-et-code-de-jeu` (§3.13, partie 012) ; ce design les emploie |
| transport, réplication, pertinence | `028-reseau` (§3.12) ; ce design dit quoi répliquer |
| dessin de débogage, journal visuel, retour dans le temps, panneau des mesures | `365-outils-de-debogage` ; ce design y déclare ses vues et ses catégories |
| cinématiques qui prennent un PNJ | `367-sequenceur-et-film` ; une séquence écrit avant l'IA à son point déclaré (DEC-357) |
| mise en œuvre du PNJ à modèle de langage | après P8 (DEC-172) ; ce design fixe l'interface seulement (§3.37) |

**En quoi ce système fait mieux que l'app de référence.** Unreal est le chiffre à battre, jamais
un modèle (DEC-323). Ses PNJ décident et perçoivent sur le fil de jeu ; sa foule moderne demande
cinq greffons expérimentaux ; son maillage est statique par défaut ; aucun budget de temps ne règle
le nombre de PNJ (`001` §11).

| Ce que le système fait mieux | Constat de la lecture | Mesure qui le montrera |
|------------------------------|-----------------------|------------------------|
| **le pas ne ralentit jamais** : un budget de temps d'IA par pas répartit quatre niveaux par un marché d'importance ; Unreal choisit par distance puis plafond, sans budget | `PNJ-F2`, CL-9 | `foule-120` : 99,9e centile du pas sous le budget, avec 10 000 puis 50 000 PNJ |
| **décision, perception, évitement et chemins sur tous les cœurs** ; Unreal : fil de jeu et une seule tâche de chemins | `PNJ-F1`, `NAV-F2`, `NAV-F3`, `PNJ-F10` | `foule-120` (accélération de 1 à N cœurs) ; `nav-chemins` (requêtes par seconde) |
| **maillage corrigé par tuile en jeu, sous budget, sans collecte au fil de jeu** ; Unreal : statique par défaut, tuile revoxélisée entière, collecte au fil de jeu | `NAV-F1` | `nav-mise-a-jour` : temps d'une tuile, pire pas pendant 100 corrections |
| **chemins à deux niveaux par défaut** ; Unreal : la recherche « hiérarchique » est la recherche plate | `NAV-F5`, CL-11 | `nav-chemins` : temps d'un chemin de 2 km, longueur, mémoire |
| **ouïe qui tient compte des murs, en coût linéaire** ; Unreal : vol d'oiseau, auditeurs × bruits | `PNJ-F3`, CL-2, CL-3 | `perception` : tests par bruit ; mire « mur » |
| **vue à budget, rayons en lots, sans plafond fixe** ; Unreal : 6 rayons synchrones par tick | `PNJ-F4`, CL-4 | `perception` : retard de détection avec 200 gardes |
| **un seul programme de comportement typé**, en données ou en Rust ; Unreal : trois cadres, mémoire lue par nom | `PNJ-F5`, `PNJ-F8` | `pnj-decision` : décisions par seconde et par cœur, zéro allocation |
| **rien ne tourne quand rien ne change** | `PNJ-F9` | `foule-120` (scène immobile) ; essai `idle_npc_costs_no_work` |
| **foule répliquée par graine** ; Unreal : un état par agent répliqué, dans une bulle par client (lecture 5.8) | `PNJ-F12` | `pnj-photo` : octets par pas pour 10 000 et 100 000 PNJ |
| **une seule donnée de marche** (voies déduites du maillage et des routes) ; Unreal : graphe de voies à part, posé à la main | `PNJ-F13` | revue ; essai `lanes_follow_navmesh_changes` |
| **précision de voxel par tuile, posée par volume ou par la densité d'obstacles** ; Unreal : trois précisions posées par volume seulement | `001` | `nav-generation`, `nav-mise-a-jour` (temps par précision) |
| **politique apprise jouée en lot, sous budget, dans le programme** ; Unreal : greffon d'apprentissage à part | `001` | `pnj-politique` |
| **réserver un objet en une opération** | `PNJ-F11` | essai `claim_is_atomic_under_contention` |

**Ce que le design apporte à C-10 et C-11.** C-10 : l'IA ne prend jamais plus que son budget, donc
plus d'images par seconde à monde égal ; cible publiée sur `bench/cmp-pnj-foule` : la même place
peuplée (1 000 PNJ marcheurs, 20 gardes) coûte **au plus 50 %** du temps de processeur d'Unreal
(foule Mass et gardes à arbre de comportement), à même machine. C-11 : la foule plus nombreuse et
sans marche au pas rend l'image plus vivante ; ce design ne change pas le rendu lui-même.

## 2. Exigences reprises des specs

### `001-etude-unreal-pnj-navigation-et-foules.md`, §14

| Exigence | Prise en compte |
|----------|-----------------|
| EX-1 maillage cuit, corrigé par tuile sous budget | §3.11, §3.12 ; `nav-mise-a-jour` |
| EX-2 chemins sur plusieurs fils, jamais attendus, issue dite | §3.13, §3.17 |
| EX-3 recherche à longue distance par niveaux | §3.14 |
| EX-4 plusieurs profils d'agent, nombre réglable | §3.9 |
| EX-5 liens à état sans tuile refaite ; liens générés et vérifiés | §3.15 |
| EX-6 tuiles qui suivent les cellules, sans invocateur | §3.10 |
| EX-7 budget de temps d'IA, niveaux, pas jamais ralenti | §3.6 |
| EX-8 niveau par importance | §3.6 |
| EX-9 décision, perception, évitement en parallèle | §3.5, §5 |
| EX-10 une seule forme de décision, en données ou en Rust | §3.28 à §3.31 |
| EX-11 mémoire typée vérifiée au chargement | §3.32 |
| EX-12 ouïe avec obstacles, coût sous auditeurs × bruits | §3.34 |
| EX-13 vue à budget, rayons en lots | §3.33 |
| EX-14 rien ne tourne quand rien ne change | §3.18, §3.28, §3.33 |
| EX-15 réservation en une opération | §3.36 |
| EX-16 aucune requête synchrone dans la foule | §3.13, §3.19 |
| EX-17 foule répliquée par graine | §3.38 |
| EX-18 une seule donnée de marche | §3.23 |
| EX-19 une valeur, un réglage, un défaut | §9 (réglages) |
| EX-20 modules stables au choix | §3.4 |
| EX-21 tout pilotable | §9 |

### `../367-sequenceur-et-navigation/004-etude-reference.md`, §14 (navigation)

| Exigence | Prise en compte |
|----------|-----------------|
| EX-17 maillage mis à jour sans tuile entière, collecte sous budget | §3.12 (voxels gardés, boîte seule rastérisée) |
| EX-18 requêtes sur plusieurs fils | §3.13 |
| EX-19 agents non fixés à la création, évitement en parallèle et à budget | §3.21, §3.6 |
| EX-20 toute valeur de navigation réglable | §9 |
| EX-21 recherche par niveaux par défaut | §3.14 |
| EX-22 issue d'un chemin trop long ou d'un but hors maillage | §3.17 |
| EX-23 liens à état sans tuile refaite | §3.15 |
| EX-24 modules au choix, tout pilotable | §3.4, §9 |
| Q-10 un maillage par profil, combien | §3.9 : un par profil, nombre réglable (`nav.profiles.max`) |
| Q-11 cuit ou corrigé | DEC-357 : cuit avec le monde, corrigé par tuile en jeu sous budget (§3.11, §3.12) |

### Exigences de l'étude de Trillion3D (367, `003-…` §12)

| Exigence | Prise en compte |
|----------|-----------------|
| EX-24 navigation conçue, non reprise ; un PNJ contourne un mur | mire `mires-pnj-mur` ; essai `npc_walks_around_a_wall` |
| EX-25 plusieurs personnages physiques hors du joueur | 027 le permet ; ce design en conduit autant que le budget |
| EX-26 la marche d'un PNJ et celle du joueur, un seul mécanisme | §3.20 : `MoveIntent` est lu par le personnage de 027 comme l'entrée du joueur |
| EX-27 requêtes de collision existantes, sans second moteur | §3.33 (porte de requêtes de 027) |
| EX-28 bornes du chemin réglables, mesurées | §3.9 ; défauts « à mesurer » |
| EX-29 diffusion des colliders par tuile, cellules qui entrent et sortent, sol de modèle à peau | §3.10, §3.11 |
| EX-30 rien quand rien ne bouge, zéro allocation, rien ne bloque | §3.18, §5, §6 |
| EX-31 toute action de navigation est une commande | §9 |

### Ce que le brief, les décisions et les autres designs demandent ici

| Demande | Réponse |
|---------|---------|
| DEC-170, brief : quatre designs (navigation, foules et niveaux, décision et perception, interface du modèle de langage) | réunis dans ce design par DEC-357 et DEC-360 (une spec « PNJ, navigation et foules ») ; les quatre crates restent séparées (§3.4) |
| DEC-171 : budget de temps d'IA par pas, niveaux plus simples au-delà | §3.6 ; clé `frame.family.<famille>.budget_permille` (P1) |
| DEC-172 : modèle de langage éteint ; brevets relus avant le code ; déterminisme « même binaire, même machine » | §3.37, §13.3, §3.38 |
| DEC-190 : le moteur fournit le système, le jeu écrit les comportements ; comportements de base en module éteint | module `npc_basics` éteint (§3.4) ; exemples |
| DEC-357 (Q-11) : maillage cuit avec le monde, corrigé par tuile en jeu sous budget | §3.11, §3.12 |
| `019` §3.7, §3.35.6 : niveaux d'IA alignés ; intention vers `CrowdClipTable` | §3.6, §3.20 |
| `020` : graphe de zones et de portails publié, ouverture 0 à 1 | §3.16 |
| `030` `R-TV-13` : `nav_geometry(cell)` | §3.11 |
| `027` §3.8.8 : la grille de perception est l'index de cases du monde | §3.33 ; demande R-PNJ-1 à 372 |
| `029` : points d'accroche (ordres, source de répliques, objets intelligents) | §3.29, §3.36 ; ordres = commandes de jeu |
| `028` §3.12 : PNJ proches un par un, foule par graine | §3.38 |
| `365` : l'IA déclare ses vues et catégories | §9 « Dans l'éditeur » ; catégories `ai.*`, `nav.*`, `crowd.*` |
| T-MON-14 : graphe de routes et de trottoirs par cellule, quatre niveaux de circulation, population semée | §3.23, §3.24 |
| T-MON-6 : événements d'activation de cellule exposés à la navigation | §3.10 ; demande R-PNJ-2 à 372 |

## 3. Architecture

### 3.1 à 3.8 Vue d'ensemble, modules, place dans le pas, niveaux et budget, données, chemins
[004-architecture-modules-et-place-dans-le-pas.md](004-architecture-modules-et-place-dans-le-pas.md)

### 3.9 à 3.18 La navigation
[005-navigation-maillage-tuiles-chemins-et-liens.md](005-navigation-maillage-tuiles-chemins-et-liens.md)

### 3.19 à 3.27 La foule
[006-foules-suivi-evitement-voies-et-champs.md](006-foules-suivi-evitement-voies-et-champs.md)

### 3.40 La navigation en volume
[005-navigation-maillage-tuiles-chemins-et-liens.md](005-navigation-maillage-tuiles-chemins-et-liens.md)

### 3.28 à 3.39 La décision, la perception, les objets intelligents
[007-decision-perception-et-objets-intelligents.md](007-decision-perception-et-objets-intelligents.md)

## 4. API publique
[008-api-execution-memoire-commandes-et-reglages.md](008-api-execution-memoire-commandes-et-reglages.md)

## 5. Modèle d'exécution
[008-api-execution-memoire-commandes-et-reglages.md](008-api-execution-memoire-commandes-et-reglages.md)

## 6. Mémoire
[008-api-execution-memoire-commandes-et-reglages.md](008-api-execution-memoire-commandes-et-reglages.md)

## 7. Défauts évités

| # | S'applique ? | Réponse du design | Vérification |
|---|:---:|---|---|
| D1 | oui | PNJ, agents, liens, places d'objets : données de l'ECS ; tuiles et programmes dans des réserves à handles générationnels ; un PNJ de foule n'a pas d'entité attachée (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.12) | revue du lot L1 ; contrôle du graphe des crates |
| D2 | oui | chaque famille (`npc_decide`, `npc_perceive`, `crowd_avoid`, `nav_paths`) tourne par blocs sur tous les workers ; génération des tuiles et requêtes de chemin en tâches de fond, sans verrou sur le chemin du pas | `decide_runs_on_all_workers` ; `foule-120` (1 à N cœurs) |
| D3 | oui | le pas N+1 simule pendant la préparation du rendu N ; une tuile finie se publie à la frontière du pas ; aucune lecture de la carte attendue (foule sur la carte : résultat lu au pas suivant) | `crowd_gpu_never_read_in_same_step` |
| D4 | oui | réserves de requêtes, de chemins, de couloirs, de traces dimensionnées au chargement ; zéro allocation dans les familles chaudes | `npc_step_allocates_nothing`, `nav_query_allocates_nothing` |
| D5 | oui | programmes et mémoire de PNJ compilés au chargement en tables plates ; aucune lecture par nom au pas ; réflexion seulement pour l'éditeur | `memory_key_resolved_at_load` |
| D6 | oui | foule sur la carte : une recette par passe, préparée au chargement | `every_crowd_variant_is_prepared_at_load` |
| D7 | non | sans objet : ce design ne dessine pas ; les figurants se dessinent par 019 et 014 | — |
| D8 | oui | passes de calcul de la foule déclarées dans le graphe de rendu ; barrières décidées par le graphe | revue ; `crowd_passes_declare_their_reads` |
| D9 | oui | aucun script visuel ; programmes en données compilées ou en Rust | revue ; contrôle « Tout en Rust » |
| D10 | oui | tuile cuite par empreinte de contenu, refaite seule ; programmes et lieux rechargeables à chaud | `bake_rebuilds_only_changed_tiles` ; `program_reload_keeps_npc_state` |
| D11 | non | sans objet ici : le jeu tourne dans le processus enfant de P8 | — |
| D12 | oui | tuiles calées sur les cellules, coordonnées locales en `f32` par tuile, tuile placée en `f64` ; foule répliquée par graine | `far_from_origin_paths_are_exact` ; `pnj-photo` |
| D13 | oui | tuiles cuites lues sans désérialisation (rkyv), chargées avec leur cellule, en fond | `baked_tile_loads_without_copy` |
| D14 | oui | quatre crates, aucun générique public entre crates | carte des crates ; C-1 |
| D15 | oui | budget par famille, quota relevé ; au-delà, niveau plus bas ; le pas ne ralentit jamais | `foule-120` (99,9e centile) |
| D16 | oui | PNJ endormi jusqu'à un événement (`WakeAt`) ; tuile refaite seulement si son empreinte change ; aucun sens sans cible ni bruit | `idle_npc_costs_no_work` ; `still_world_rebuilds_no_tile` |

Défauts locaux relevés par la lecture :

| Défaut de spec | Réponse du design | Vérification |
|----------------|-------------------|--------------|
| `NAV-F1` maillage statique, tuile entière (haute) | cuit avec le monde, corrigé par tuile en jeu sous budget ; voxels de la tuile gardés, seule la boîte touchée se rastérise (§3.12) | `nav-mise-a-jour` |
| `NAV-F2` foule petite, en série (haute) | aucun plafond fixe, évitement par blocs, trois réalisations (§3.21) | `evitement`, `foule-120` |
| `NAV-F3` requêtes en une tâche (haute) | file de requêtes servie par tous les workers sous quota (§3.13) | `nav-chemins` |
| `NAV-F4` valeurs en double (moyenne) | une valeur, un réglage (§9) | contrôle `hardcoded` |
| `NAV-F5` recherche hiérarchique confondue (moyenne) | deux niveaux par défaut (§3.14) | `nav-chemins` |
| `NAV-F6` maillage partitionné expérimental (moyenne) | tuiles calées sur les cellules par défaut (§3.10) | mire `mires-pnj-monde-ouvert` |
| `PNJ-F1` décision et perception au fil de jeu (haute) | familles parallèles (§3.5) | `foule-120` |
| `PNJ-F2` pas de budget de temps (haute) | marché des niveaux (§3.6) | `foule-120` |
| `PNJ-F3` ouïe sans obstacles, quadratique (haute) | propagation par le graphe de zones, bruits rangés par case (§3.34) | `perception` |
| `PNJ-F4` vue plafonnée (moyenne) | budget et priorité, rayons en lots (§3.33) | `perception` |
| `PNJ-F5` trois cadres de décision (moyenne) | un programme de comportement, trois étages (§3.28 à §3.31) | revue |
| `PNJ-F6` greffons expérimentaux (moyenne) | modules stables au choix (§3.4) | revue |
| `PNJ-F7` valeurs contradictoires (moyenne) | une valeur, un réglage (§9) | contrôle `hardcoded` |
| `PNJ-F8` mémoire par nom, script visuel (moyenne) | mémoire typée, résolue au chargement (§3.32) | `memory_key_resolved_at_load` |
| `PNJ-F9` travail sans changement (moyenne) | réveil par événement (§3.28) | `idle_npc_costs_no_work` |
| `PNJ-F10` chemin synchrone dans la foule (moyenne) | aucune requête synchrone dans une famille ; chemin provisoire (§3.13) | `crowd_never_queries_synchronously` |
| `PNJ-F11` réservation en deux temps (basse) | « chercher et réserver » atomique (§3.36) | `claim_is_atomic_under_contention` |
| `PNJ-F12` foule répliquée par agent (moyenne) | par graine, exceptions seules (§3.38) | `pnj-photo` |
| `PNJ-F13` graphe de voies à part (moyenne) | voies déduites du maillage et des routes (§3.23) | `lanes_follow_navmesh_changes` |

## 8. Techniques appliquées

Le chemin de chaque plateforme et son état viennent de la table des chemins (§3.8).

| Technique | Niveau | Appliquée ici ? | Comment | Statut sur la machine de mesure |
|-----------|:---:|:---:|---------|------------------------------------|
| `T-IA-1` budget de temps d'IA, marché de quatre niveaux | MUST | oui | §3.6 | à mesurer (`foule-120`) |
| `T-IA-2` décision étalée à 5-20 Hz, mouvement à chaque pas | MUST | oui | cadences des familles (§3.5) | à mesurer |
| `T-IA-3` pile de décision à trois étages | SHOULD | oui | emplois du temps, programme à utilité, planificateur (module éteint) (§3.28 à §3.31) | à mesurer (`pnj-decision`) |
| `T-IA-4` navigation en tuiles du monde | MUST | oui | §3.9 à §3.18 | à mesurer (`nav-*`) |
| `T-IA-5` évitement à trois niveaux, chemin sur la carte écrit | SHOULD | oui | §3.21, §3.27 ; déclenchement de la carte éteint jusqu'aux brevets (T-NON-13) | à mesurer (`evitement`) |
| `T-IA-6` liens à état comme drapeaux de coût | SHOULD | oui | §3.15 | à mesurer (`nav-mise-a-jour`) |
| `T-IA-7` perception en lots, ouïe par graphe de zones partagé, délai de réaction | SHOULD | oui | §3.16, §3.33, §3.34 | à mesurer (`perception`) |
| `T-IA-8` IA système d'autorité, graine, foule par graine | MUST | oui | §3.38 | à mesurer (`pnj-photo`) |
| `T-IA-9` PNJ à modèle de langage, module éteint | NICE | interface seule | §3.37 ; code après P8 | — |
| `T-IA-10` outils de débogage de l'IA | SHOULD | oui | trace de décision, vues dans 365 (§3.29, §9) | essai de rejeu d'une trace |
| `T-MON-14` routes et trottoirs par cellule, niveaux de circulation, population semée | MUST | oui | §3.23, §3.24 | à mesurer (`foule-120`) |
| `T-PHY-11` personnage léger groupable | MUST | usage | forme allégée de 027 choisie par niveau (§3.20) | mesuré par 027 |
| `T-ANI-3`, `T-ANI-12` un format de clip, foule sur la carte | MUST | usage | niveau d'IA borne le niveau d'animation (§3.6) | mesuré par 019 |
| `T-NON-13` interdits du chantier | interdit | respecté | §13.3 | revue à chaque lot |

Aucune technique MUST du chantier n'est absente de la première version.

### État de l'art

Vérifié sur internet le 2026-12-19 (DEC-313) ; détail et sources : étude `002`.

| Technique récente | Source et date | Gain attendu ici | Retenue ? | Mesure qui le justifie ou banc qui le montrera |
|-------------------|----------------|------------------|:---:|---------------------------------------------------|
| génération par tuiles, voxels, régions, contours | Recast (Zlib), port Rust `rerecast` 1.0.0 (MIT OU Apache-2.0, 2026-11-15) | base de banc ; gardée, adaptée ou réécrite | oui (§3.11) | `nav-generation` |
| cache de voxels par tuile, boîte seule rastérisée | option d'Unreal (éteinte), pratique de Recast | correction en jeu bien moins chère qu'une tuile entière | oui (§3.12) | `nav-mise-a-jour` |
| chemins hiérarchiques sur maillage (HPA\*, HNA\*) | Botea 2004 ; Rahmani et Pelechano, MIG 2017 | longues distances en temps borné | oui, deux niveaux (§3.14) | `nav-chemins` |
| chemin optimal à angles libres (Polyanya) | Cui et coll., IJCAI 2017 ; crate `polyanya` 0.18.0 | chemins droits sans lissage | candidat, choisi par banc (§3.14) | `nav-chemins` |
| champs de flux par tuiles | Emerson, Game AI Pro 1 ch. 23 ; Planet Coaster | un but partagé par des milliers d'agents | oui (§3.22) | `nav-champs` |
| loi d'interaction par temps de collision | Karamouzas et coll., PRL 2014 | référence de réalisme (goulets, files) | oui, comme référence de banc (§3.21) | `evitement` |
| dynamique par positions pour la foule dense | Weiss et coll., MIG 2017, C&G 2019 | stabilité en foule dense, centaine de milliers d'agents | oui, réalisation « dense » (§3.21) | `evitement` |
| ORCA sur la carte graphique | Charlton et coll., CGI 2019 | plus de 100 000 agents à 60 images/s | écrit, éteint jusqu'aux brevets (§3.27) | `evitement` |
| marché des niveaux (« LOD Trader ») | Sunshine-Hill, Game AI Pro 1 ch. 14 | budget fixe, importance perçue | oui (§3.6) | `foule-120` |
| foule à part, promotion sans saut, simulation hors écran | Hitman 2 (Intel, 1 700 par niveau) ; AC Unity (10 000) ; KCD II (GDC 2026) | milliers de PNJ à 60 images/s | oui, et mieux : par budget (§3.25, §3.26) | `foule-120` |
| précision de voxel par tuile | option de l'app de référence (trois précisions, posées par volume) | tuiles fines là où c'est encombré, grossières ailleurs | oui (§3.10) | `nav-generation`, `nav-mise-a-jour` |
| étiquetage par concentrateurs euclidien | Du, Shen et Cheema, AAAI 2023 ; arXiv 2408.11341 (2024) | requêtes optimales très rapides sur tuiles non corrigées | candidat (§3.14) | `nav-chemins` |
| bases de chemins compressées | Shen et coll., Artificial Intelligence 2022 | idem, autre compromis mémoire | candidat (§3.14) | `nav-chemins` |
| dynamique projective multi-agents | Weiss, MIG 2025 | stabilité en foule dense | candidat (§3.21) | `evitement` |
| cas qui cassent les foules | Chen et Weiss, SIGGRAPH 2025 | banc plus exigeant | oui, au banc (§3.21) | `evitement` |
| politique apprise en lot (imitation puis renforcement) | arXiv 2501.00078 (2025) ; arXiv 2606.20210 (2026) ; EA SEED ; `tract-onnx` 0.23.12 | comportements montrés, pas écrits ; inférence sous budget | oui, module éteint (§3.39) | `pnj-politique` |
| octree de voxels creux pour le vol | pratique du marché | chemins en volume | oui, module éteint (§3.40) | `nav-chemins` |
| arbre d'états à sélection par utilité | pratique du marché (Unreal, Game AI Pro) | un cadre au lieu de trois | oui (§3.28) | `pnj-decision` |

### Notions tirées de Trillion3D

L'étude de Trillion3D est dans le dossier 367 (`002-…` partie B, `003-…` §10.2). Trillion3D n'a ni
maillage, ni chemin, ni foule. Il donne des besoins, pas des valeurs.

| Leçon, difficulté ou réglage relevé dans Trillion3D | Ce que ce design en fait | Test ou banc qui couvre la difficulté |
|-----------------------------------------------------|--------------------------|---------------------------------------|
| audit, étape D8 : cuisson depuis les colliders, requêtes, agents ; un PNJ contourne un mur | retenu (§3.11, §3.19) | `npc_walks_around_a_wall` ; mire `mires-pnj-mur` |
| un seul personnage par monde | dépassé : autant que le budget (§3.6) | `foule-120` |
| la foule « marche au pas » (exemple du site) | dépassé : phase par graine (019 §3.35.6, §3.24 ici) | mire `mires-pnj-place` |
| requêtes de collision asynchrones décalées de cinq pas (navigateur) | sans objet en natif : la porte de 027, fenêtre W2 (§3.33) | — |
| réglages du contrôleur venus d'un tiers | non repris : bornes du profil « à mesurer » (§3.9) | contrôle `hardcoded` |

### Export web

| Fonction du système | À l'export web | Ce que fait l'export |
|---------------------|:---:|----------------------|
| maillage cuit | gardé | tuiles cuites exportées au format de navigation de Trillion3D si sa cible en a un ; sinon perte dite (T-WEB-19) |
| correction en jeu | réduite | gardée si les fils le permettent, sinon éteinte et dite |
| chemins, suivi, évitement ORCA | gardés | sur le processeur ; plafond propre à l'export (DEC-060) |
| foule sur la carte, dynamique par positions | réduite | ramenée au niveau « proche » ou plafonnée, dite |
| décision, perception, objets intelligents | gardés | programmes exportés en données ; budget de l'export |
| modèle de langage | perdu | bloqué et visible |
| politique apprise | gardée | inférence sur le processeur, budget de l'export ; plafond dit |
| navigation en volume | gardée | octree cuit exporté ; correction en jeu selon les fils |
| commandes et réglages `nav.*`, `crowd.*`, `npc.*` | réduite | table de correspondance de l'export |

## 9. Surface de commande
[008-api-execution-memoire-commandes-et-reglages.md](008-api-execution-memoire-commandes-et-reglages.md)

### Réglages
[008-api-execution-memoire-commandes-et-reglages.md](008-api-execution-memoire-commandes-et-reglages.md)

### Dans l'éditeur

Décision : DEC-063. Les composants d'interface sont ceux de l'éditeur (DEC-265). Les vues de
débogage se déclarent au catalogue de 365 (§3.5) ; leurs catégories de dessin sont `nav.*`,
`crowd.*` et `ai.*`. Tout est livré par `pnj-navigation-et-foules-L16-editeur`.

| Ce que le système montre | Forme | Crate où ce code vit | Lot qui le livre | Commandes appelées |
|--------------------------|-------|----------------------|------------------|--------------------|
| budget d'IA : temps par famille, quota, nombre de PNJ par niveau, rétrogradations | panneau « IA », section « Budget » | `t3dd_editor` (`src/ai_panel.rs`) | L16 | `npc.budget.status`, `setting.set frame.family.npc_decide.budget_permille` |
| maillage : tuiles (cuites, corrigées, en attente), précision de chaque tuile (couleur), profils, liens et leur état | section « Navigation » ; vues `nav.tiles` (colorée par état ou par précision), `nav.links` | idem | L16 | `nav.status`, `nav.tile.rebuild`, `nav.link.set_state` |
| chemin d'essai entre deux points cliqués, avec issue et coût | outil de la vue 3D « Chemin d'essai » | idem | L16 | `nav.path.find` |
| PNJ choisi : niveau, programme et état actif, mémoire, perception, chemin, trace de décision | lignes d'inspecteur ; vue `ai.npc` | idem | L16 | `npc.inspect`, `npc.trace.read` |
| foule : densité, voies, champs de flux, carrefours | vues `crowd.density`, `crowd.lanes`, `crowd.flow` | idem | L16 | `crowd.status`, `crowd.lane.set_state` |
| requête de lieux : points, score, test qui a échoué | vue `ai.place_query` | idem | L16 | `npc.place_query.run` |
| objets intelligents : places, réservations | vue `ai.smart_objects` | idem | L16 | `npc.smart_object.list` |
| scénario d'essai : poser des PNJ, un but, rejouer | section « Scénarios » | idem | L16 | `npc.spawn`, `npc.goal.set`, `npc.trace.replay` |

Rien n'est accessible uniquement par ce panneau : il n'appelle que des commandes du §9.

## 10. Stack et dépendances
[009-tests-bancs-stack-ecarts-questions-et-lots.md](009-tests-bancs-stack-ecarts-questions-et-lots.md)

## 11. Alternatives rejetées

| Alternative | Pourquoi elle était envisageable | Pourquoi elle est rejetée |
|-------------|----------------------------------|---------------------------|
| maillage statique par défaut, comme Unreal | simple, coût nul en jeu | DEC-357 : corrigé par tuile en jeu ; un monde qui change reste faux sinon (`NAV-F1`) |
| tuile revoxélisée entière à chaque changement | simple | la collecte et la voxélisation dominent ; boîte seule rastérisée (§3.12) |
| invocateurs posés à la main | Unreal le fait | les tuiles suivent les cellules du monde (§3.10) |
| un seul maillage pour tous les profils | mémoire | un grand agent passe là où il ne tient pas ; un maillage par profil, nombre réglable (§3.9) |
| arbre de comportement en plus de l'arbre d'états | habitude des équipes | deux cadres, deux débogueurs (`PNJ-F5`) ; l'arbre d'états à sélection couvre l'arbre (§3.28) |
| planificateur à buts et actions simples (GOAP) | connu | même rôle que le planificateur hiérarchique avec moins de contrôle d'auteur (étude de base §3.1) |
| graphe de voies posé à la main, à part | Unreal le fait | deux données de marche (`PNJ-F13`) ; voies déduites (§3.23) |
| évitement par forces seules | Unreal (Mass) le fait | une trentaine de constantes, oscillations ; ORCA et positions sont plus stables (§3.21) |
| ouïe par rayons par auditeur | précise | coût ; le graphe de zones donne l'essentiel (§3.34) |
| bibliothèque Recast en C++ liée | éprouvée | « Tout en Rust » ; comparateur seulement |
| crate liée à un autre moteur (`oxidized_navigation`, `landmass`) | prêtes | liées à leur moteur, hors de nos colonnes et de nos `f64` ; comparateurs |

## 12. Plan de tests et de mesures
[009-tests-bancs-stack-ecarts-questions-et-lots.md](009-tests-bancs-stack-ecarts-questions-et-lots.md)

## 13. Écarts, risques, questions ouvertes
[009-tests-bancs-stack-ecarts-questions-et-lots.md](009-tests-bancs-stack-ecarts-questions-et-lots.md)

Questions au mainteneur (détail au §13.4 de la partie 6) :

| # | Question | Recommandation (en premier) | Autres choix | Tranché le 2026-12-19 (DEC-367) |
|---|----------|-----------------------------|--------------|---|
| Q-PNJ-1 | Le planificateur hiérarchique dans la première version ? | **Oui, en module éteint** (lot L13) | le reporter après P8 | oui, dans un module éteint |
| Q-PNJ-2 | Cible de foule des bancs sur la machine de mesure ? | **≥ 10 000 au niveau 2, ≥ 200 aux niveaux 0-1, à 120 Hz** | 50 000 au niveau 2 ; aucune cible, chiffres publiés seulement | 10 000 personnages en foule et 200 de près, à 120 images par seconde |
| Q-PNJ-3 | La circulation des véhicules : ici ou dans 372 ? | **Ici** (lot L12) : voies, carrefours, graines et marché partagés avec les piétons | dans 372 ; une spec « véhicules » à part | dans la spec 373 |

## 14. Découpage en lots
[009-tests-bancs-stack-ecarts-questions-et-lots.md](009-tests-bancs-stack-ecarts-questions-et-lots.md)

## 15. Précisions après validation

Une précision s'écrit dans le texte du design, à sa place (DEC-322). Un changement de promesse
repasse par le mainteneur : statut `SOUMIS`, puis `VALIDÉ` (DEC-264). Les défauts « à mesurer » fixés
par les bancs s'écrivent dans la table des réglages (§9) par le lot qui les mesure.

## 16. Validation

> Réservé au mainteneur. Un agent ne remplit jamais ce bloc.

- Statut : VALIDÉ
- Date : 2026-12-19
- Décision et remarques : validé par délégation du mainteneur (« je te laisse les relire et confirmer qu'elles feront une app plus rapide et optimisée qu'Unreal avec les mêmes fonctionnalités », 2026-12-19). Relecture : fonctions face à Unreal, défauts D1 à D16, état de l'art vérifié sur internet. Relue contre Unreal (fonctions), D1–D16 et l'état de l'art du web 2025-2026 ; manques comblés : précision par tuile, politique apprise en module éteint, vue des requêtes de lieux, sens de prédiction, navigation en volume en module éteint, candidats EHL et dynamique projective aux bancs. Plus rapide qu'Unreal par les bancs foule-120 et cmp-pnj-foule (au plus 50 % de son temps de processeur).
