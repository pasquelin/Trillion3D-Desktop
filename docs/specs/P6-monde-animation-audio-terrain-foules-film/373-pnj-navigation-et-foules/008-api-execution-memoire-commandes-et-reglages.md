# PNJ, navigation et foules — 4. API, 5. exécution, 6. mémoire, 9. commandes et réglages (partie 5/6)
Index : [Sommaire et validation](003-pnj-navigation-et-foules-sommaire-et-validation.md)

## 4. API publique

Aucun générique public entre crates (D14). Les types publics sont des structures à largeur fixe et
des poignées générationnelles. Noms à titre d'esquisse : le lot fixe les noms exacts, en anglais.

### 4.1 `t3dd_nav`

| Élément | Rôle |
|---------|------|
| `NavProfileSet`, `NavProfileId` | profils d'agent du projet (§3.9) |
| `NavTileKey`, `NavPolyRef` | clé de tuile alignée sur `CellKey` ; polygone avec sel (§3.10) |
| `NavAreaVolume`, `NavZoneVolume`, `NavObstacle`, `NavSurface` | composants posés par l'auteur ou le jeu (§3.11, §3.12, §3.16) |
| `NavLink`, `NavLinkState`, `NavLinkGenRule` | liens posés, état, règles de génération (§3.15) |
| `NavQuery` | requêtes immédiates en lots : `raycast`, `project`, `reachable`, `random_point`, `area_at` (§3.13) |
| `NavQueue` | file de `find_path` ; `submit` rend une poignée ; `poll` rend l'issue (§3.13, §3.17) |
| `NavPathOutcome` | issues `Complete`, `Partial`, `Unreachable`, `NodeLimit`, `OffMesh`, `TileNotLoaded`, `Stale` |
| `AreaGraph` | lecture publiée des zones, portails et ouvertures (§3.16) ; lu par 020 |
| événements | `NavTileRebuilt`, `NavLinkChanged`, `NavAreaGraphPublished` |

### 4.2 `t3dd_crowd`

| Élément | Rôle |
|---------|------|
| `NpcLevel`, `NpcRole`, `NpcLevelPin`, `NpcSeed` | niveau, rôle, plancher, graine (§3.6, §3.7) |
| `MoveGoal`, `PathCursor`, `MoveIntent` | but, couloir, intention (§3.19, §3.20) |
| `AvoidanceKind` | ORCA, positions, léger, aucun (§3.21) |
| `FlowGoal` | but partagé d'un champ de flux (§3.22) |
| `Lane`, `LanePosition`, `Crossing` | voies, position sur voie, carrefour (§3.23) |
| `CellPopulationTable` | table de population semée (§3.24) |
| événements | `MoveArrived`, `MoveStuck`, `NpcLevelChanged` |

### 4.3 `t3dd_ai`

| Élément | Rôle |
|---------|------|
| `NpcProgram`, `NpcProgramBuilder` | programme en données ou construit en Rust (§3.28) |
| `NpcTask` (trait objet, pas un générique d'API) | tâche fournie par le moteur, `npc_basics` ou le jeu (§3.28) |
| `NpcBrain`, `NpcMemorySchema`, `NpcMemory` | état actif, schéma, mémoire (§3.28, §3.32) |
| `UtilityCurve`, `Consideration` | courbes et facteurs (§3.29) |
| `NpcSchedule` | emploi du temps (§3.30) |
| `PlanDomain` | domaine du planificateur (§3.31, module `npc_plan`) |
| `Percepts`, `NoiseEvent`, `TeamShare`, `GroupSignal` | perception (§3.33, §3.34) |
| `PlaceQuery` | requête de lieux (§3.35) |
| `SmartObject`, `SmartPlace`, `PlaceClaim` | objets intelligents (§3.36) |
| `NpcTraceRecord` | trace de décision (§3.29) |
| `LearnedPolicy`, `ObservationSpec` | politique apprise et liste d'observations (§3.39, module `npc_learned`) |
| sources de conditions | prédicats d'IA inscrits à 029 (`ConditionSourceDecl`) |

### 4.4 `t3dd_npc_language`

| Élément | Rôle |
|---------|------|
| `NpcLanguageRequest`, `NpcLanguageProposal` | entrée et proposition (§3.37) |
| `NpcLanguageBackend` | trait objet qu'une mise en œuvre fournit après P8 |

## 5. Modèle d'exécution

| Travail | Où | Parallélisme | Bloque le pas ? |
|---------|----|--------------|:---:|
| marché des niveaux | famille `npc_levels` | blocs de PNJ, tri par seaux | non |
| perception | famille `npc_perceive` | blocs ; rayons en lots par 027 | non |
| décision | famille `npc_decide` | blocs de PNJ éveillés | non |
| chemins | famille `nav_paths` | une demande par unité de quota, tous les workers | non |
| suivi, évitement | familles `crowd_follow`, `crowd_avoid` | blocs ; SIMD | non |
| simulation lointaine | famille `crowd_far` | blocs | non |
| correction de tuiles | tâches de fond | une tuile par tâche, `nav.rebuild.workers_max` | non (publiée à la frontière) |
| champs de flux | tâches de fond | une tuile par tâche | non |
| planificateur, requêtes de lieux | tâches de fond sous quota de `npc_decide` | une requête par tâche | non |
| foule sur la carte | passes de calcul du graphe de rendu | carte | non (lu au pas suivant) |
| modèle de langage | tâche de fond hors du pas | — | non |
| politique apprise | famille `npc_decide`, un appel en lot par politique | blocs de PNJ par politique | non |
| chemins en volume | famille `nav_paths` | comme au sol | non |

**Aucun verrou** sur le chemin du pas : les familles lisent les versions publiées (tuiles, zones,
voies) et écrivent leurs colonnes ; les tâches de fond publient à la frontière.

**Budget** : chaque famille a sa clé `frame.family.<famille>.budget_permille` (P1). Défauts déclarés
par le module : `npc_decide` et `npc_perceive` se partagent l'ordre d'une milliseconde par pas
(DEC-171) ; les autres sont « à mesurer » par `foule-120`. Ce qui ne tient pas passe au pas suivant ou
au niveau plus bas : le pas ne ralentit jamais.

**Ordre et déterminisme** : §3.38.

## 6. Mémoire

| Donnée | Taille | Bornée par |
|--------|--------|-----------|
| tuile cuite (polygones, détail, portails) | publiée par `nav-generation` (cible : sous 64 Kio pour une tuile de ville) | taille de tuile, profil |
| couche de voxels compacte | publiée par `nav-generation` | `nav.bake.keep_voxels` |
| PNJ niveau 0 ou 1 | composants fixes + mémoire du schéma + couloir ; cible sous 2 Kio hors corps et pose | `crowd.follow.corridor_max_polys`, schéma |
| PNJ niveau 2 | cible sous 128 octets | composants du niveau |
| PNJ niveau 3 | cible sous 32 octets (voie, abscisse, graine) | — |
| file de chemins | réserve fixe | `nav.paths.queue_max` |
| champs de flux | réserve fixe | `crowd.flow.max_fields` |
| traces | anneau par PNJ des niveaux 0 et 1 | `npc.trace.depth` |

Les réserves se dimensionnent au chargement du monde et grandissent seulement hors du pas, à la
frontière, si un réglage le permet (`crowd.pools.grow_at_boundary`). Zéro allocation dans les
familles chaudes (D4). Les cibles en octets sont vérifiées par `foule-120` (mémoire par PNJ et par
niveau, publiée).

## 9. Surface de commande

Toutes les commandes sont enregistrées (P1) et passent par le terminal, MCP et UTCP. Domaines :
`nav.*`, `crowd.*`, `npc.*`.

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Dév. | Événements émis |
|---------------------|-----------|----------|-------|:---:|:---:|-----------------|
| `nav.status` | profil facultatif | tuiles chargées, sales, en cours ; mémoire ; issues comptées | lecture | non | non | — |
| `nav.tile.rebuild` | tuile ou boîte, profil | tâches lancées | marque les tuiles sales | non | oui | `NavTileRebuilt` |
| `nav.bake` | cellules, profils | rapport de cuisson | cuit les tuiles dont l'empreinte change | non | oui | — |
| `nav.path.find` | départ, but, profil, filtre | chemin, coût, issue | lecture | non | non | — |
| `nav.raycast`, `nav.project`, `nav.reachable` | selon §3.13 | résultat de la requête | lecture | non | non | — |
| `nav.link.list` | boîte, sorte | liens et états | lecture | non | non | — |
| `nav.link.set_state` | lien, état | ancien état | change l'état du lien | non | non | `NavLinkChanged` |
| `nav.zones.read` | point ou zone | zone, portails, ouvertures | lecture | non | non | — |
| `crowd.status` | — | PNJ par niveau, densités, temps par famille | lecture | non | non | — |
| `crowd.lane.set_state` | voie ou carrefour, état | ancien état | ouvre ou ferme | non | non | — |
| `crowd.flow.create` | but, profil | poignée du champ | crée un champ de flux | non | oui | — |
| `crowd.population.set_density` | cellule ou zone, facteur | ancien facteur | change la densité voulue | non | non | — |
| `npc.budget.status` | — | quota, temps, coût par niveau, rétrogradations | lecture | non | non | — |
| `npc.list` | filtre (niveau, rôle, zone) | PNJ | lecture | non | non | — |
| `npc.inspect` | PNJ | niveau, programme et état, mémoire, perception, chemin | lecture | non | non | — |
| `npc.spawn` | modèle, point, programme | entité | crée un PNJ | non | non | — |
| `npc.despawn` | PNJ | — | retire un PNJ | oui | non | — |
| `npc.goal.set` | PNJ, but | — | pose un `MoveGoal` | non | non | — |
| `npc.level.pin` | PNJ, niveau plancher ou aucun | — | pose ou retire `NpcLevelPin` | non | oui | `NpcLevelChanged` |
| `npc.memory.set` | PNJ, case, valeur | ancienne valeur | écrit une case | non | oui | — |
| `npc.noise.emit` | point, intensité, étiquette | — | émet un `NoiseEvent` | non | oui | — |
| `npc.perception.read` | PNJ | cibles, souvenirs, niveau de bruit | lecture | non | non | — |
| `npc.trace.read` | PNJ, nombre | enregistrements | lecture | non | non | — |
| `npc.trace.why` | PNJ | phrase d'explication | lecture | non | non | — |
| `npc.trace.replay` | photo, PNJ, pas | trace rejouée, égalité | rejoue hors du monde vivant | non | oui | — |
| `npc.place_query.run` | requête de lieux (§3.35), centre, PNJ facultatif | points, scores, test échoué par point | lecture | non | non | — |
| `npc.smart_object.list` | boîte, étiquettes | objets, places, réservations | lecture | non | non | — |
| `npc.smart_object.release` | place | — | libère une réservation | oui | oui | — |
| `npc.learned.record` | PNJ ou joueur, fichier, durée | nombre de couples écrits | enregistre des démonstrations | non | oui | — |
| `npc.learned.status` | politique | PNJ servis, temps d'inférence par lot, sorties bornées | lecture | non | non | — |
| `npc.program.reload` | programme | rapport de compilation | recharge à chaud | non | oui | — |

Les commandes « Dév. » n'existent que dans les sorties de développement et d'essai. Un ordre de jeu à
un PNJ (« suis-moi ») est une **commande de jeu** de 029, qui appelle `npc.goal.set` ou une tâche.

### Réglages

Portée : m (machine), p (projet), f (fichier de monde), s (session), u (utilisateur). Prise d'effet :
i (immédiate), r (au rechargement du monde). « à mesurer » : le défaut est fixé par le banc nommé ; le
lot qui mesure l'écrit ici (§15 du sommaire). Aucun nombre n'est en dur : chaque valeur ci-dessous est
un réglage déclaré.

| Réglage | Type | Défaut, et d'où il vient | Bornes | Unité | Portée | Prise d'effet | Valeur par niveau de rendu |
|---------|------|--------------------------|--------|-------|:---:|:---:|----------------------------|
| `nav.profiles.max` | u8 | 4 (humain, enfant, grand, véhicule) | 1 à 32 | — | p | r | — |
| `nav.profiles.load_without_agents` | bool | faux (D16) | — | — | p | r | — |
| `nav.tile.size_m` | f32 | à mesurer (`nav-generation`) | 4 à 256 | m | p | r | — |
| `nav.tile.max_layers` | u8 | lu de la géométrie, plafond 32 | 1 à 64 | — | p | r | — |
| `nav.tile.resolutions` | liste de f32 (1 à 8) | trois précisions, valeurs à mesurer (`nav-generation`, `nav-mise-a-jour`) | 0,02 à 1 chacune | m | p | r | — |
| `nav.tile.fine_obstacle_density` | f32 | à mesurer (`nav-generation`) | 0 à 1 | part de surface | p | r | — |
| `nav.tile.border_cells` | u8 | à mesurer (`nav-generation`) | 0 à 16 | voxel | p | r | — |
| `nav.gen.cell_height_m` | f32 | à mesurer, d'après la marche du profil (la taille horizontale vient de `nav.tile.resolutions`) | 0,02 à 1 | m | p | r | — |
| `nav.gen.partition` | énum | `watershed` (qualité ; `monotone` pour la correction en jeu si plus rapide, `nav-mise-a-jour`) | — | — | p | r | — |
| `nav.bake.keep_voxels` | bool | vrai (DEC-357) | — | — | p | r | — |
| `nav.rebuild.enabled` | bool | vrai (DEC-357), sous réserve du conseil (§13.3) | — | — | p | i | — |
| `nav.rebuild.tiles_per_step` | u16 | à mesurer (`nav-mise-a-jour`) | 0 à 256 | tuile | p | i | — |
| `nav.rebuild.workers_max` | u16 | moitié des workers de fond, lue au démarrage (DEC-148) | 1 à 256 | — | m | i | — |
| `nav.obstacle.move_threshold_m` | f32 | à mesurer (`nav-mise-a-jour`) | 0 à 10 | m | p | i | — |
| `nav.obstacle.moving_speed_mps` | f32 | à mesurer (`nav-mise-a-jour`) | 0 à 100 | m/s | p | i | — |
| `nav.obstacle.rest_s` | f32 | à mesurer (`nav-mise-a-jour`) | 0 à 60 | s | p | i | — |
| `nav.query.project_m` | f32 | à mesurer (`nav-chemins`) | 0 à 100 | m | p | i | — |
| `nav.paths.queue_max` | u32 | à mesurer (`nav-chemins`) | 16 à 1 048 576 | demande | p | r | — |
| `nav.paths.max_nodes` | u32 | à mesurer (`nav-chemins`) | 64 à 16 777 216 | nœud | p | i | — |
| `nav.paths.max_wait_steps` | u16 | à mesurer (`nav-chemins`) | 1 à 1 200 | pas | p | i | — |
| `nav.paths.flat_below_m` | f32 | à mesurer (`nav-chemins`) | 0 à 10 000 | m | p | i | — |
| `nav.paths.detail_ahead_tiles` | u8 | à mesurer (`nav-chemins`) | 1 à 64 | tuile | p | i | — |
| `nav.paths.share_radius_m` | f32 | à mesurer (`nav-chemins`) | 0 à 100 | m | p | i | — |
| `nav.zones.merge_area_m2` | f32 | à mesurer (`perception`) | 1 à 100 000 | m² | p | r | — |
| `nav.zones.portal_max_width_m` | f32 | à mesurer (`perception`) | 0,5 à 50 | m | p | r | — |
| `nav.volume.max_depth` | u8 | à mesurer (`nav-generation`) | 1 à 24 | niveau | p | r | — |
| `nav.volume.leaf_m` | f32 | à mesurer (`nav-generation`) | 0,05 à 100 | m | p | r | — |
| `crowd.follow.corridor_max_polys` | u16 | à mesurer (`nav-chemins`) | 8 à 4 096 | polygone | p | r | — |
| `crowd.follow.goal_moved_m` | f32 | à mesurer (`evitement`) | 0 à 100 | m | p | i | — |
| `crowd.follow.arrive_slow_m` | f32 | à mesurer (`evitement`) | 0 à 20 | m | p | i | — |
| `crowd.follow.stuck_window_s`, `crowd.follow.stuck_progress_m` | f32 | à mesurer (`evitement`) | 0 à 60 ; 0 à 10 | s ; m | p | i | — |
| `crowd.move.max_accel_mps2`, `crowd.move.max_turn_dps` | f32 | lus du profil et de 019 (vitesses des clips) | 0 à 100 ; 0 à 3 600 | m/s² ; °/s | p | i | — |
| `crowd.avoid.max_neighbors` | u8 | à mesurer (`evitement`) | 1 à 64 | agent | p | i | par niveau de PNJ |
| `crowd.avoid.player_priority` | f32 | à mesurer (`evitement`, revue de jeu) | 0 à 1 | — | p | i | — |
| `crowd.avoid.horizon_s` | f32 | à mesurer (`evitement`) | 0,1 à 10 | s | p | i | — |
| `crowd.dense.density_per_m2` | f32 | à mesurer (`evitement`) | 0,1 à 10 | agent/m² | p | i | — |
| `crowd.flow.auto_min_agents` | u32 | à mesurer (`nav-champs`) | 2 à 1 000 000 | agent | p | i | — |
| `crowd.flow.cell_m` | f32 | à mesurer (`nav-champs`) | 0,1 à 10 | m | p | r | — |
| `crowd.flow.max_fields` | u16 | à mesurer (`nav-champs`) | 1 à 4 096 | champ | p | r | — |
| `crowd.gpu.enabled` | bool | faux (T-NON-13) | — | — | p | r | — |
| `crowd.gpu.patent_cleared` | bool | faux ; passe à vrai seulement après le conseil (DEC-172) | — | — | p | r | — |
| `crowd.pools.grow_at_boundary` | bool | vrai | — | — | p | i | — |
| `npc.levels.weight.*` (écran, rôle, menace, interaction, audibilité) | f32 | à mesurer (`foule-120`, revue visuelle) | 0 à 1 | — | p | i | — |
| `npc.levels.hysteresis_permille` | u16 | à mesurer (`foule-120`) | 0 à 1 000 | ‰ | p | i | — |
| `npc.levels.max_per_level` | u32 × 4 | aucun plafond (0 = budget seul, DEC-171) | 0 à 4 294 967 295 | PNJ | p | i | — |
| `npc.program.max_depth` | u8 | à mesurer (`pnj-decision`) | 1 à 64 | état | p | r | — |
| `npc.utility.commitment` | f32 | à mesurer (`pnj-decision`) | 0 à 1 | — | p | i | — |
| `npc.trace.depth` | u16 | 64 dans les sorties de développement, 0 dans le jeu livré | 0 à 4 096 | enregistrement | p | r | — |
| `npc.plan.max_expansions` | u32 | à mesurer (`pnj-decision`) | 1 à 1 000 000 | nœud | p | i | — |
| `npc.sight.range_m` | f32 par profil de sens | à mesurer (`perception`, revue de jeu) | 0 à 10 000 | m | p | i | — |
| `npc.sight.rays_per_step` | u32 | à mesurer (`perception`) | 0 à 1 000 000 | rayon | p | i | — |
| `npc.sight.reaction_s` | f32 | 0,3 (temps de réaction humain) | 0 à 5 | s | p | i | — |
| `npc.predict.max_s` | f32 | à mesurer (`perception`, revue de jeu) | 0 à 30 | s | p | i | — |
| `npc.memory.forget_s` | f32 | à mesurer (revue de jeu) | 0 à 3 600 | s | p | i | — |
| `npc.hearing.max_zone_hops` | u16 | à mesurer (`perception`) | 1 à 1 024 | portail | p | i | — |
| `npc.smart_object.claim_timeout_s` | f32 | à mesurer (`pnj-decision`) | 0 à 3 600 | s | p | i | — |
| `npc.learned.batch_max` | u32 | à mesurer (`pnj-politique`) | 1 à 1 000 000 | PNJ | p | i | — |
| `npc.learned.backend` | énum | `tract` (pur Rust) ; choix final par `pnj-politique` | — | — | p | r | — |
| `npc.language.timeout_s` | f32 | à mesurer (`pnj-langage`, après P8) | 0 à 60 | s | p | i | — |

Les cadences et budgets des familles ne sont **pas** ici : ils vivent sous
`frame.family.<famille>.*` (P1) ; ce design déclare les familles `npc_levels`, `npc_perceive`,
`npc_decide`, `nav_paths`, `nav_dirty`, `crowd_follow`, `crowd_avoid`, `crowd_far` avec leurs défauts
du §3.5.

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
| **Chemins refaits tout seuls** | refaire la carte des chemins après un changement de scène | oui | personne | oui | tout | spec 373 (issue 331) |

### Éditeur, filtres d'affichage de la vue

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Carte des chemins** | montrer la carte des chemins | cachée | personne | oui | tout | spec 373 (issue 332) |
| **Personnages non joueurs** | montrer décisions, sens et abris | cachés | personne | oui | tout | spec 373 (issue 332) |

### Projet, départ et fenêtre du jeu

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Systèmes allumés par scène** | allumer navigation, personnages et leur code dans une scène | allumés | scène | oui | tout | spec 373 (issue 338) |

### Options de lancement

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Personnages au lancement** | écrire leur journal, ou l'interdire | éteint | personne | non : lu au lancement | tout | spec 373 (issue 340) |
| **Apprentissage des personnages** | choisir l'entraîneur, son adresse et le hasard | aucun | personne | non : lu au lancement | tout | (issue 340) |

### Physique, collisions et tissu

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Objet cassé et chemins** | mettre à jour la carte des chemins quand un objet casse | non | projet | oui | tout | spec 373 (issue 344) |

### Clavier, souris, manettes et écran tactile

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Personnages sensibles au toucher** | choisir qui sent un contact : ami, ennemi ou neutre | tous | projet | oui | tout | spec 373 (issue 345) |

### Personnages non joueurs, chemins et foules

**But (issue 352), à prouver par un essai** : Les personnages trouvent leur chemin, voient et décident. Le coût reste borné, même pour une foule.

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Sortes d'agents** | déclarer taille, hauteur et carte de chaque sorte | un agent | projet | oui | tout | spec 373 (issue 352) |
| **Rayon et hauteur** | choisir la place d'un agent | 0,35 m et 1,8 m | projet, scène | oui | tout | spec 373 (issue 352) |
| **Pente et marche** | choisir la plus forte montée | 44° et 0,35 m | projet, scène | oui | tout | spec 373 (issue 352) |
| **Finesse de la carte des chemins** | choisir la taille des cellules | moyenne | projet, scène | oui | tout | spec 373 (issue 352) |
| **Taille des tuiles** | choisir taille, nombre et réserve | auto | projet, scène | oui | tout | spec 373 (issue 352) |
| **Petites zones retirées** | retirer les zones trop petites | oui | projet, scène | oui | tout | spec 373 (issue 352) |
| **Découpe de la carte** | choisir la méthode de découpe | par ligne d'eau | projet, scène | oui | tout | spec 373 (issue 352) |
| **Mise à jour de la carte** | choisir jamais, obstacles seuls ou tout | obstacles seuls | projet, scène | oui | tout | spec 373 (issue 352) |
| **Travail de la carte en fond** | choisir fils, temps par image et lecture de la scène | auto | projet | oui | tout | spec 373 (issue 352) |
| **Carte autour des personnages** | calculer seulement près d'eux | non | projet | oui | tout | spec 373 (issue 352) |
| **Carte chargée avec le monde** | découper et créer la carte avec la scène | auto | projet | oui | tout | spec 373 (issue 352) |
| **Contrôles de voxels** | choisir les filtres qui retirent les endroits trop bas | auto | projet | oui | tout | spec 373 (issue 352) |
| **Liens de saut** | créer des liens pour sauter et tomber, et choisir leur forme | non | projet, scène | oui | tout | spec 373 (issue 352) |
| **Coût d'une zone** | choisir coût, entrée, couleur et agents permis | 1 | projet | oui | tout | spec 373 (issue 352) |
| **Objet qui change la carte** | choisir si un objet compte, et sa forme | selon la collision | projet | oui | tout | spec 373 (issue 352) |
| **Longueur de la recherche** | borner le nombre de points cherchés | 2048 | projet | oui | tout | spec 373 (issue 352) |
| **Chemin incomplet accepté** | aller le plus près possible | oui | projet | oui | tout | spec 373 (issue 352) |
| **Distance d'arrivée** | choisir la distance qui compte comme arrivé | 0,05 m | projet | oui | tout | spec 373 (issue 352) |
| **Marche de côté et virages** | permettre pas de côté et accélération douce | oui | projet | oui | tout | spec 373 (issue 352) |
| **Évitement entre personnages** | choisir nombre, rayon et avance de calcul | 6 voisins | projet | oui | tout | spec 373 (issue 352) |
| **Vue d'un personnage** | choisir distance, perte, angle et camp | 30 m et 90° | projet | oui | tout | spec 373 (issue 352) |
| **Calcul de la vue** | borner rayons, temps par image et importance | auto | projet | oui | tout | spec 373 (issue 352) |
| **Ouïe, coups et contacts** | choisir distance, vitesse du son et camp | auto | projet | oui | tout | spec 373 (issue 352) |
| **Mémoire des sens** | choisir vieillissement, oubli et sources | auto | projet | oui | tout | spec 373 (issue 352) |
| **Recherche du meilleur endroit** | borner le temps et prévenir d'une recherche lente | 10 ms | projet | oui | tout | spec 373 (issue 352) |
| **Mémoire partagée des décisions** | choisir la mémoire par défaut et ses règles | aucune | projet | oui | tout | spec 373 (issue 352) |
| **Éditeur de décisions** | choisir enregistrement, lignes et valeurs montrées | à la réussite | personne | oui | tout | spec 373 (issue 352) |
| **Services des personnages** | choisir le code des services et leur présence chez le joueur | livrés | projet | oui | tout | spec 373 (issue 352) |
| **Calcul des réseaux appris** | choisir l'outil et ses fils, pour l'éditeur et le jeu | auto | projet, plateforme | oui | tout | (issue 352) |
| **Apprentissage par un programme extérieur** | choisir port et classes | éteint | personne | oui | tout | (issue 352) |
| **Carte de profondeur d'un personnage** | choisir taille, canal et dessin | petite | projet | oui | tout | (issue 352) |
| **Détail d'une foule** | choisir distances et nombre par niveau | quatre niveaux | projet, scène | oui | tout | spec 373 (issue 352) |
| **Aspect d'une foule** | choisir objet complet, simple, répétition ou rien, par niveau | auto | projet | oui | tout | spec 373 (issue 352) |
| **Cadence d'une foule** | calculer moins souvent ce qui est loin | par niveau | projet | oui | tout | spec 373 (issue 352) |
| **Vitesse et réactions d'une foule** | choisir accélération, réaction et styles de marche | moyens | projet | oui | tout | spec 373 (issue 352) |
| **Regard d'une foule** | choisir angle, durée, priorité et point regardé | auto | projet | oui | tout | spec 373 (issue 352) |
| **Temps donné à une foule** | borner créations, retraits et rangement par image | 1 ms | projet | oui | tout | spec 373 (issue 352) |
| **Files et places d'une foule** | choisir densité, attente et obstacles | moyens | projet | oui | tout | spec 373 (issue 352) |
| **Objets répétés qui deviennent réels** | choisir règles et distance | auto | projet | oui | tout | spec 373 (issue 352) |
| **Importance d'un objet** | choisir la règle qui note l'importance | aucune | projet | oui | tout | (issue 352) |
| **Objets utilisables** | choisir filtres, étiquettes, distance de recherche et attente | auto | projet | oui | tout | spec 373 (issue 352) |
| **Voies de circulation** | créer voies, largeurs et étiquettes, et les montrer | aucune | projet, scène | oui | tout | spec 373 (issue 352) |
| **Navigation, valeurs avancées** | choisir temps, tuiles, tâches et contrôle | auto | projet, scène | oui | tout | spec 373 (issue 352) |
| **Foules, valeurs avancées** | choisir lots, tâches, distances et débogage | auto | projet, scène | oui | tout | spec 373 (issue 352) |
| **Décisions, valeurs avancées** | choisir contrôle, cadence et débogage | auto | projet, personne | oui | tout | spec 373 (issue 352) |
| **Évitement, valeurs avancées** | choisir portée, essais et angles | livrées | projet, scène | oui | tout | spec 373 (issue 352) |
| **Objets de jeu lointains importants** | choisir cadence et tri de l'importance | auto | projet | oui | tout | spec 373 (issue 352) |

### Animation, personnages et capture

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Animations partagées dans une foule** | choisir le corps et ses animations partagées | aucune | projet | oui | tout | spec 373 (issue 355) |
