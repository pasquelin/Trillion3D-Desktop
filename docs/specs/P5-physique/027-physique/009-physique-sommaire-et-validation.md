# Design — La physique : corps, pas, requêtes, événements, matériaux, rejeu par îlot, personnages et modules

| | |
|---|---|
| **Chantier** | P5 |
| **Statut** | BROUILLON |
| **Date** | 2026-12-18 |
| **Specs d'entrée** | `docs/specs/P5-physique/027-physique/001-etude-reference.md` (spec, relue le 2026-12-18) ; études `002-…` à `008-…` du même dossier (dont `007-…` et `008-…` du 2026-12-18) ; brief `docs/specs/P5-physique/000-presentation-du-chantier/001-chantier-physique.md` |
| **Crates concernées** | `t3dd_physics_solver`, `t3dd_physics_backend`, `t3dd_physics_rules`, `t3dd_physics_query`, `t3dd_physics_events`, `t3dd_physics_bodies`, `t3dd_physics_replay`, `t3dd_physics_character`, `t3dd_physics_ragdoll`, `t3dd_physics` (le module `physics`), `t3dd_physics_cook`, `t3dd_physics_vehicle` (module `vehicle`), `t3dd_physics_destruction` (module `destruction`) ; une partie de `t3dd_editor_tools` |
| **Designs dont celui-ci dépend** | validés : `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/` (pas fixe, familles à budget, publication, interpolation, présentation tardive, rejeu, rafales), `004-monde-entites-et-composants/` (composants, classes `predicted`, `cosmetic`, `derived`, photo, anneau d'événements, commutateurs), `005-ordonnanceur-de-taches/` (tâches, enfants d'un nœud, bandes, domaines), `001-socle-du-moteur-et-reglages/` (`t3dd_math`, modules, réglages), `007-commandes-et-pilotage/` (commandes datées, grammaire) ; en aval : terrain et eau (P6), animation (P6), foules (P6), réseau (P9), éditeur (P8) |

Sources lues pour ce design, le 2026-12-18 : la spec `001-etude-reference.md` en entier (sections 1 à 16) ;
les études `002-…` à `008-…` ; le brief de P5 ; `AGENTS.md`, `.claude/agents/architecte.md`,
`docs/regles/18-details-des-roles.md`, le gabarit `docs/regles/gabarits/design.md`, les règles `02` à
`05` et `07` à `11` ; les décisions DEC-116, DEC-136, DEC-154, DEC-173 à DEC-176, DEC-296, DEC-298,
DEC-313, DEC-323 à DEC-337 ; les designs validés de P1 nommés ci-dessus ; les crates `crates/t3dd_*`
(dont `t3dd_math` : `Aabb`, `Ray`, `Sphere`, `WorldPosition`, `draw`, option `deterministic`) ; les
études voisines `docs/specs/P6-monde-animation-audio-terrain-foules-film/019-animation/`,
`030-terrain-et-vegetation/` et `docs/specs/P9-reseau-serveurs-et-production-virtuelle/028-reseau/`.
Pages lues sur internet le 2026-12-18 : notes de version et changements d'interface de Jolt 5.7.0
(publiée le 2026-11-14), classe `ContactSettings` de Jolt, crates `oxijolt` et `oxijolt-sys` 2.0.1
(Jolt 5.7.0, 2026-12-15), `orrin-jolt` (2026-11), journal des changements de Rapier (0.32 à
0.35-beta du 2026-08-02), annonce de Box3D (2026-06-30) et sa page « Events », présentation GDC 2018
de Rocket League. Chaque section cite ses sources à l'endroit où elles servent.

**Ce que ce design décide, en cinq lignes.**
1. Le moteur de corps rigides est **derrière une interface à nous** (`SolverBackend`). Le banc `prep-physique-moteurs` choisit (DEC-175). Jolt est le candidat de DEC-298.
2. Tout ce que le jeu voit est **à nous** : index des requêtes à deux niveaux, événements triés par paire, table de matériaux, filtrage à trois réponses, rejeu par îlot (DEC-330, DEC-334).
3. Un corps a **deux copies légères** : cinq valeurs dans le monde, l'état complet dans le solveur, échangées par lots au début et à la fin du pas, lues sans verrou (DEC-330).
4. Les positions sont en **32 bits dans une région de simulation**, et la région se place en 64 bits (DEC-330, DEC-176).
5. Rien de ce que P1 fait déjà n'est refait ici : pas fixe, interpolation, présentation tardive, photo, rafales, anneau d'événements, commandes datées (§2, partie 010).

## Parties du document

Le texte de ce design est rangé en parties ; cette tête garde le titre, la table, les sections tenues par les contrôles (§7, §8, §9, §11, §16) et, pour chaque section déplacée, son titre avec le lien vers sa partie.

| Partie | Contenu |
|---|---|
| [010-physique-objectifs-exigences-et-existant.md](010-physique-objectifs-exigences-et-existant.md) | 1. Objectifs (détail) ; 2. Exigences reprises, réponses aux `EX-#` et `Q-#` ; ce qui existe déjà et que ce design réutilise ; qui possède quoi ; demandes aux autres designs |
| [011-physique-architecture-crates-et-plateformes.md](011-physique-architecture-crates-et-plateformes.md) | 3. Architecture : crates, modules, interface du solveur, deux copies légères, régions de simulation, table des chemins, petites et grosses machines |
| [012-physique-le-pas-de-simulation.md](012-physique-le-pas-de-simulation.md) | 3.7 et 5. Le pas : ordre des systèmes, échanges, sous-pas par îlot, budget, sommeil, détection continue, capacités, modèle d'exécution |
| [013-physique-requetes-et-index.md](013-physique-requetes-et-index.md) | 3.8. La porte des requêtes, l'index à deux niveaux, les lots, l'ordre canonique, les budgets |
| [014-physique-evenements-filtrage-et-materiaux.md](014-physique-evenements-filtrage-et-materiaux.md) | 3.9 à 3.11. Événements par paire triés, capteurs et test de balayage, filtrage à trois réponses, table de matériaux |
| [015-physique-determinisme-photo-et-rejeu-par-ilot.md](015-physique-determinisme-photo-et-rejeu-par-ilot.md) | 3.12. Déterminisme, photo sans état caché, empreinte d'état, rejeu par îlot, déclenchement des corrections |
| [016-physique-personnages-poupees-et-modules.md](016-physique-personnages-poupees-et-modules.md) | 3.13 à 3.18. Deux mouvements de personnage, poupées et raccord avec l'animation, véhicules, destruction, effets sur GPU, terrain et eau |
| [017-physique-donnees-cuites-grand-monde-memoire-et-api.md](017-physique-donnees-cuites-grand-monde-memoire-et-api.md) | 3.19, 4 et 6. Données de collision cuites, grand monde, API publique, mémoire |
| [018-physique-tests-ecarts-et-lots.md](018-physique-tests-ecarts-et-lots.md) | 12. Plan de tests et de mesures ; 13. Écarts, risques, brevets, questions ; 14. Découpage en lots ; 15. Précisions après validation |

## 1. Objectifs et non-objectifs

Détail : [010-physique-objectifs-exigences-et-existant.md](010-physique-objectifs-exigences-et-existant.md).

Ce design donne au moteur une physique de jeu sur le processeur, à pas fixe, rejouable et
pilotable, branchée sur l'ordonnanceur du moteur sans aucun fil à elle. Il fixe aussi le contrat de
la physique d'effets sur la carte graphique, sans retour vers le jeu (DEC-174).

**En quoi ce système fait mieux qu'Unreal.** Unreal est le concurrent à battre, jamais un modèle.
Chaque ligne dit ce qu'il fait (spec `001-etude-reference.md`), ce que nous faisons, le gain attendu
et le banc qui le montrera. Aucun chiffre n'est encore mesuré chez nous.

| Unreal fait (constat de spec) | Nous faisons | Gain attendu | Banc ou test |
|---|---|---|---|
| Pas variable par défaut, pas fixe en option « expérimentale » (PHY-F1) | Pas fixe de la boucle de P1, 120 pas par seconde (DEC-116), un sous-pas par défaut, sous-pas en plus par îlot difficile | même résultat à toute cadence d'écran ; piles stables | `replay_is_exact_across_rates` (P1) ; `prep-physique-solveur` |
| Affichage deux pas fixes en retard, 66 ms à 30 Hz (PHY-F2) | Un pas de retard (8,3 ms à 120 Hz), et présentation tardive avec prédiction pour le personnage du joueur (DEC-330, `frame.md` §3.12) | latence d'affichage des corps divisée par huit à cadence égale | C-7 (P2), `bench/latence` |
| Deux copies complètes par corps, formes et filtres compris (PHY-F6) | Deux copies légères : 52 octets par corps actif dans le monde, l'état complet une seule fois dans le solveur | moins de mémoire par corps | `bench/physique-memoire` |
| Accélérateur de requêtes recopié à chaque pas, même au repos (PHY-F7) ; verrou par requête (PHY-F5) | Index à nous : arbres fixes par cellule cuits, arbre des seuls corps actifs, instantané publié sans verrou (DEC-334) | coût au repos nul ; requêtes sans attente | `prep-physique-requetes` ; `sleeping_world_costs_nothing` |
| Requêtes du mouvement sur le fil du jeu, en série (PHY-F8) | Toutes les requêtes des personnages d'un pas en un lot parallèle (DEC-330) | coût des personnages divisé par le nombre de cœurs | `prep-physique-personnages` |
| Un îlot n'est jamais découpé (PHY-F31) | Grands îlots découpés par le solveur choisi, et régions de simulation en parallèle | montée en cœurs sur un tas d'un seul îlot | `prep-physique-scaling` |
| Rappels de jeu qui suspendent la simulation (PHY-F3) | Aucun rappel de jeu dans le pas : entrées et sorties datées | la simulation n'attend jamais le jeu | `solver_never_waits_game_code` |
| Déclencheurs par requêtes de jeu, manqués à grande vitesse (PHY-F11, CL-9) | Capteurs dans la simulation plus un test de balayage pour les corps rapides (DEC-330) | aucun déclencheur manqué par un corps rapide | `fast_body_never_crosses_sensor_silently` |
| Événements alloués par image, course sur objet détruit (PHY-F10) | Tableaux par pas triés par paire, sans rappel, ensemble des paires dans la photo (DEC-334) | zéro allocation ; même suite d'événements sur toute machine | `prep-physique-evenements` |
| Déterminisme non garanti entre plateformes, ordre lié à la création (PHY-F12) | Ordre canonique par identité stable ; déterminisme entre architectures dans les modules qui prédisent (DEC-298) | même empreinte d'état sur x86-64 et arm64 | `prep-physique-determinisme` |
| Rejeu greffé, « travail en cours », éteint (PHY-F13, PHY-F19) | Rejeu par îlot dès P5, actif dans les modules réseau (DEC-330, DEC-296) | coût du rejeu proportionnel aux îlots touchés | `prep-physique-retour` |
| Sommeil compté en pas, deux jeux de défauts (PHY-F29) | Sommeil en secondes et en m/s, un seul jeu de défauts, par matériau et par corps (DEC-334) | même durée à 30 et 120 Hz | `sleep_time_same_at_any_rate` |

**Ce qu'il apporte à C-10 et C-11.** La physique ne change pas l'image : C-11 se lit face au C-11
de P3 (`05-criteres-chiffres.md`). Pour C-10, elle retire du temps d'image : pas de copie au repos,
pas de verrou, requêtes en lots, îlots en parallèle. Le banc `bench/cmp-objets-dynamiques` (CMP-1)
le mesure contre Unreal, plancher « plus d'images par seconde », cible « le double ».

## 2. Exigences reprises des specs

[010-physique-objectifs-exigences-et-existant.md](010-physique-objectifs-exigences-et-existant.md)

## 3. Architecture

[011-physique-architecture-crates-et-plateformes.md](011-physique-architecture-crates-et-plateformes.md)

### 3.7 Le pas de simulation

[012-physique-le-pas-de-simulation.md](012-physique-le-pas-de-simulation.md)

### 3.8 Les requêtes et l'index

[013-physique-requetes-et-index.md](013-physique-requetes-et-index.md)

### 3.9 à 3.11 Événements, filtrage, matériaux

[014-physique-evenements-filtrage-et-materiaux.md](014-physique-evenements-filtrage-et-materiaux.md)

### 3.12 Déterminisme et rejeu par îlot

[015-physique-determinisme-photo-et-rejeu-par-ilot.md](015-physique-determinisme-photo-et-rejeu-par-ilot.md)

### 3.13 à 3.18 Personnages, poupées, véhicules, destruction, effets, terrain et eau

[016-physique-personnages-poupees-et-modules.md](016-physique-personnages-poupees-et-modules.md)

### 3.19 Données cuites et grand monde

[017-physique-donnees-cuites-grand-monde-memoire-et-api.md](017-physique-donnees-cuites-grand-monde-memoire-et-api.md)

## 4. API publique

[017-physique-donnees-cuites-grand-monde-memoire-et-api.md](017-physique-donnees-cuites-grand-monde-memoire-et-api.md)

## 5. Modèle d'exécution

[012-physique-le-pas-de-simulation.md](012-physique-le-pas-de-simulation.md)

## 6. Mémoire

[017-physique-donnees-cuites-grand-monde-memoire-et-api.md](017-physique-donnees-cuites-grand-monde-memoire-et-api.md)

## 7. Défauts évités

| # | S'applique ? | Réponse du design | Vérification |
|---|:---:|---|---|
| D1 | oui | Aucun ramasse-miettes. Un corps est une entité de l'ECS ; le solveur le nomme par un identifiant à nous (`BodyKey`, index et génération). Aucun `Rc` ni `Arc` dans les données de jeu ; les formes partagées du solveur sont comptées dans la crate-frontière seulement, hors de l'ECS | revue : aucun `Rc`/`Arc` hors de `t3dd_physics_backend` ; `body_key_stale_refused` |
| D2 | oui | Aucun fil créé par la physique. Les tâches du solveur sont des **enfants du nœud** qui l'appelle (`ordonnanceur.md`, seconde passe, point 9). Les requêtes, les personnages, les îlots et les régions partent en lots parallèles | `physics_creates_no_thread` (exigé par le brief) ; `prep-physique-scaling` |
| D3 | oui | La physique est un ensemble de systèmes du graphe du pas ; la sortie n'attend jamais la simulation (`frame.md` §3.6). Aucun rappel ne demande le fil du jeu | `solver_never_waits_game_code` ; `bench/frame-pipeline` (P1) avec la physique |
| D4 | oui | Tampons à capacité gardée : lots d'entrée et de sortie, files d'événements, résultats de requêtes, historique. L'allocateur temporaire du solveur est une arène par pas de `t3dd_alloc`. Une croissance de capacité a lieu au lot de service, jamais dans le pas | C-2 : `physics_step_allocates_nothing`, `query_batch_allocates_nothing`, `events_allocate_nothing` |
| D5 | oui | Composants et réglages décrits par la réflexion à la compilation (`#[derive(Component)]`, `ecs.md`) ; aucune réflexion au pas | revue ; C-1 |
| D6 | non | Sans objet sur le processeur. Les effets sur GPU (§3.17) passent par les pipelines de P2 compilés au chargement | — |
| D7 | non | Sans objet : la physique ne dessine pas. L'affichage de débogage passe par le dessin commun de P3 | — |
| D8 | non | Sans objet : aucune barrière GPU écrite ici ; les effets passent par le graphe de rendu de P2 | — |
| D9 | oui | Aucun script : les rappels sont du Rust compilé, purs, datés (EX-14). Aucun graphe interprété | revue |
| D10 | oui | La cuisson des formes est en tâches parallèles, adressée par contenu, identique entre architectures (EX-29) ; une forme non cuite en jeu est refusée ou cuite en fond, jamais en silence sur le fil appelant (EX-37) | `cook_parallel_same_bytes` ; `uncooked_shape_refused_in_game` |
| D11 | non | Sans objet ici : la physique tourne dans le processus de jeu ; le mode Play hors processus est à P3 et P8 | — |
| D12 | oui | Positions du monde en `f64` (`WorldPosition`) ; simulation en `f32` dans une région placée en `f64` (DEC-330) ; état rejouable, photo sans état caché, rejeu par îlot, déterminisme entre architectures dans les modules qui prédisent (DEC-298) | `region_precision_at_10_000_km` ; `prep-physique-cellules` ; `physics_hash_same_on_x86_and_arm` |
| D13 | oui | Aucune entrée-sortie dans le pas. Les données cuites se chargent par le chargement de P4 ; les arbres fixes d'une cellule arrivent déjà construits, publiés d'un bloc | revue ; sonde du mode de test de C-2 |
| D14 | oui | Petites crates en couches, aucun générique dans une API publique entre crates (l'interface du solveur est un objet de trait) ; le C++ du solveur, s'il gagne le banc, est isolé dans une seule crate-frontière | C-1 ; `dev.crate_graph.check` |
| D15 | oui | Un pas de retard d'affichage, présentation tardive du personnage du joueur, requêtes de la caméra sur l'instantané du pas précédent ; aucun pic : budget du solveur tenu par une dégradation douce et datée | C-6, C-7 (P2) ; `physics_budget_degrades_without_spike` |
| D16 | oui | Un monde au repos ne coûte rien à aucun étage : solveur (îlots endormis), échange (seuls les corps actifs), index (aucune remise à jour), événements (aucun contact continu par défaut), photo (lignes inchangées), boucle (systèmes non planifiés, la piste s'endort) | **C-5** `bench/scene-immobile-cpu` ; `sleeping_world_costs_nothing` ; `prep-physique-sommeil` |

Défauts locaux relevés par la spec :

| Défaut de spec | Réponse du design | Vérification |
|----------------|-------------------|--------------|
| `PHY-F1` pas variable par défaut | Pas fixe de P1 seul ; aucun mode variable (Q-1, DEC-116, DEC-176) | `replay_is_exact_across_rates` |
| `PHY-F2` deux pas de retard | Un pas de retard, présentation tardive du joueur (§3.14, partie 016) | C-7 |
| `PHY-F3` rappels qui suspendent la simulation | Aucun rappel de jeu ; entrées et sorties datées (§3.7) | `solver_never_waits_game_code` |
| `PHY-F4` synchronisation de fin de frame monolithique | Sortie par lot parallèle sur les seuls corps actifs, écrite dans l'ECS par un système prédit (§3.7) | `collect_scales_with_cores` |
| `PHY-F5` verrou de scène unique non vérifié | Aucun verrou sur le chemin d'une frame ; emprunts vérifiés de l'ECS ; instantané d'index lu sans verrou | revue ; `query_reads_take_no_lock` |
| `PHY-F6` deux copies complètes | Deux copies légères (DEC-330, §3.4) | `bench/physique-memoire` |
| `PHY-F7` accélérateur recopié au repos | Index à nous, mis à jour par les seuls corps actifs (§3.8) | `sleeping_world_costs_nothing` |
| `PHY-F8` requêtes du mouvement en série | Lot parallèle des personnages (§3.13) | `prep-physique-personnages` |
| `PHY-F9` traces asynchrones tardives | Porte des requêtes ouverte à tout fil, résultat dans la tâche, aucune image de retard (§3.8) | `query_batch_same_step` |
| `PHY-F10` événements alloués, course sur objet détruit | Tableaux triés, identifiants générationnels, fin émise à la destruction (§3.9) | `destroy_emits_end_same_step` ; `events_allocate_nothing` |
| `PHY-F11` déclencheurs par requêtes | Capteurs plus test de balayage (§3.10) | `fast_body_never_crosses_sensor_silently` |
| `PHY-F12` déterminisme conditionnel | Ordre canonique toujours ; option entre architectures (§3.12) | `prep-physique-determinisme` |
| `PHY-F13` rejeu greffé | Rejeu par îlot conçu dès P5 (§3.12) | `prep-physique-retour` |
| `PHY-F14` mode de blocage qui borne le pipelining | La boucle de P1 : aucun étage n'attend ; aucun pas abandonné en silence (`frame.md` §3.6) | `bench/frame-pipeline` |
| `PHY-F15` matériaux recopiés sous verrou | Table de matériaux, ressource versionnée du monde, lue sans verrou (§3.11) | `material_table_no_copy_at_rest` |
| `PHY-F16` « endormi » pour un statique | État par type, sans réponse fausse (§3.4) | `static_body_has_no_sleep_state` |
| `PHY-F17` mouvement lié au temps de frame | Mouvement à pas fixe, état entier par pas (§3.13) | `character_same_at_any_rate` |
| `PHY-F18` trois mouvements de personnage | Deux, un rapide et un simulé, même modèle d'état (DEC-296) | revue |
| `PHY-F19` rejeu éteint, temps du joueur dilaté | Rejeu actif en réseau ; aucune dilatation du temps du joueur au-delà d'une borne (renvoi P9, EX-31) | P9 |
| `PHY-F20` vitesses ignorées par le déclenchement | Seuils de position, rotation, vitesses et sommeil, tous actifs (§3.12) | `resim_trigger_sees_velocity` |
| `PHY-F21` données cuites différentes entre architectures | Cuisson identique octet pour octet (EX-29, DEC-298) | `cook_same_bytes_x86_arm` |
| `PHY-F22` cuisson non sûre en parallèle | Cuisson en tâches parallèles (§3.19) | `cook_parallel_same_bytes` |
| `PHY-F23` rupture, plasticité, mélange absents de Jolt | Écrits au-dessus du solveur, dans `t3dd_physics_ragdoll` (DEC-296) | `joint_breaks_once`, `plastic_target_moves` |
| `PHY-F24` deux réponses seulement chez Jolt | Trois réponses par canal reconstruites (DEC-296) | `filter_three_responses` |
| `PHY-F25` capacités à perte silencieuse | Capacités déduites du contenu, dépassement signalé, croissance au service (§3.7) | `capacity_overflow_is_reported` |
| `PHY-F26` requêtes et rappels non déterministes | Résultats triés par clé canonique (§3.8, §3.9) | `query_order_same_any_threads` |
| `PHY-F27` rembobinage complet seulement | Rejeu par îlot au-dessus de la sauvegarde filtrée (§3.12) | `island_resim_touches_only_its_bodies` |
| `PHY-F28` vitesses et phase large en simple précision | Région de simulation proche de son origine ; pas de double précision du solveur (§3.5) | `prep-physique-cellules` |
| `PHY-F29` sommeil en pas, deux défauts | Secondes et m/s, un seul jeu (§3.7) | `sleep_time_same_at_any_rate` |
| `PHY-F30` balayage continu qui ignore les capteurs | Test de balayage ajouté (DEC-330, §3.10) | `fast_body_never_crosses_sensor_silently` |
| `PHY-F31` un îlot jamais découpé | Découpe par le solveur retenu, et régions parallèles (§3.7) | `prep-physique-scaling` |
| `PHY-F32` trois moteurs, trois sensations | Un seul jeu de défauts pour les deux personnages (§3.13) | revue des réglages |
| `PHY-F33` cuisson à la volée silencieuse | Refus en jeu, cuisson en fond dans l'éditeur, toujours dite (EX-37) | `uncooked_shape_refused_in_game` |

## 8. Techniques appliquées

Le chemin de chaque plateforme vient de la table des chemins (§3.6, partie 011).

| Technique | Niveau | Appliquée ici ? | Comment | Statut sur la machine de mesure |
|-----------|:---:|:---:|---------|------------------------------------|
| `T-CPU-4` topologie, domaines | MUST | oui (usage) | les enfants du nœud du solveur et les lots de requêtes suivent le vol « domaine d'abord » de l'ordonnanceur (§3.23 point 1) | mesuré ici |
| `T-CPU-5` files sans verrou | MUST | oui | instantanés d'index par échange de propriété ; files d'événements de l'ECS ; aucun mutex | mesuré ici |
| `T-CPU-6` pas fixe découplé du rendu, interpolation | MUST | oui (usage) | la physique écrit `Placement` ; la publication et l'interpolation sont celles de `frame.md` §3.9 | mesuré ici |
| `T-PHY-1` choix du moteur par banc | MUST | oui | `SolverBackend` ; `prep-physique-moteurs` (Jolt, Rapier, Box3D, PhysX en repère) avant le lot du pont (§10, partie 018) | à mesurer |
| `T-PHY-2` 120 Hz, sous-pas par îlot, budget qui dégrade doucement | MUST | oui | `SubSteps(n)` de P1 ; sous-pas en plus par îlot ; quota de la famille `physics_solve` (§3.7) | à mesurer |
| `T-PHY-3` arbres fixes par cellule, positions locales | MUST | oui | arbres cuits par cellule (§3.8) ; régions en `f32` placées en `f64` (§3.5) | à mesurer |
| `T-PHY-4` sommeil à coût nul à chaque étage | MUST | oui | §3.7 ; test étage par étage | à mesurer |
| `T-PHY-5` tâches de l'ordonnanceur seulement | MUST | oui | adaptateur de tâches du solveur (§3.3) ; régions en parallèle au-delà de 16 cœurs | à mesurer |
| `T-PHY-6` photo sans état caché, empreinte, resimulation par îlot | MUST | oui | §3.12 | à mesurer |
| `T-PHY-7` même binaire par défaut, identité entre architectures en option | SHOULD | oui | `physics.determinism` ; actif dans les modules qui prédisent (DEC-298) | à mesurer (arm64 ici, x86-64 en CI) |
| `T-PHY-8` physique de jeu sur le processeur | MUST | oui | aucun corps de jeu sur GPU (DEC-174) | mesuré ici |
| `T-PHY-9` physique d'effets sur GPU sans retour | MUST | oui (le contrat) | liste des collisionneurs d'effets publiée par pas ; solveurs d'effets en P6 (§3.17) | conçu sans être mesuré |
| `T-PHY-10` requêtes en lots sur instantané versionné | MUST | oui | porte unique (§3.8) | à mesurer |
| `T-PHY-11` contrôleur de personnage léger à nous | MUST | oui | §3.13 | à mesurer |
| `T-PHY-12` véhicules à lancers de formes, module éteint | SHOULD | oui | module `vehicle` (§3.15) | à mesurer |
| `T-PHY-13` destruction préfracturée et limitée | SHOULD | oui | module `destruction` (§3.16) | à mesurer |
| `T-PHY-14` flottaison par échantillons | SHOULD | oui | §3.18 | à mesurer |
| `T-PHY-15` poupée active, pose cible sans copie par os | SHOULD | oui | §3.14 | à mesurer |
| `T-PHY-16` enregistrement relisible, débogage par commande | SHOULD | oui (usage) | le rejeu de P1 (relevé et commandes datées) plus l'empreinte d'état par pas ; dessin de débogage commun | à mesurer |
| `T-NON-14` pas d'AVBD rigide ni de solveur à masses coupées ni de pipeline hybride breveté | interdit | respecté | §8 « Brevets » ci-dessous | — |
| `T-NON-15` pas de corps de jeu sur GPU, pas des ponts Rust anciens | interdit | respecté | `joltc-sys` et `rolt` exclus (§10) | — |
| `T-IA-7` requêtes en lots et contrôleur léger pour les PNJ | MUST | oui (la porte) | même porte et même contrôleur ; la grille de perception des foules est à P6 (DEC-334) | à mesurer |
| `T-ECS-5`, `T-ECS-6` photo par bloc, identité entre architectures | MUST | oui (usage) | corps actifs prédits par bloc ; empreinte comparée en CI | mesuré ici (arm64) |
| `T-ANI-6`, `T-ANI-7` requêtes de sol en lots, poupée par moteurs | MUST, SHOULD | oui (l'interface) | §3.13, §3.14 ; le reste à P6 | à mesurer |
| `T-AUD-8` rayons groupés pour l'audio | MUST | oui (la porte) | lot de requêtes non prédit (§3.8) | à mesurer |
| `T-MON-5` cellule datée | MUST | oui (usage) | les corps fixes d'une cellule entrent par `BatchOrigin::Cell` de P1 | à mesurer |
| `T-MON-12` eau : un champ de hauteur | MUST | oui (lecture) | §3.18 | à mesurer |
| `T-EFX-19`, `T-EFX-3` liste d'éclats écrite une fois, champ de vent lu | MUST | oui | §3.16, §3.17 | à mesurer |
| `T-JEU-14`, `T-JEU-16` caméra sur l'instantané du pas précédent, contrôleur cinématique piloté par le jeu | MUST | oui | §3.8, §3.13 | à mesurer |
| `T-WEB-3`, `T-WEB-6` export web | MUST | oui (le contrat) | « Export web » ci-dessous | conçu sans être mesuré |

Aucune technique MUST du chantier n'est en écart dans la première version, sauf ce que le banc
`prep-physique-moteurs` peut retirer (§13, partie 018).

### État de l'art

Recherches du 2026-11-18 (études `004-…`, `006-…`) et du 2026-12-18 (études `007-…`, `008-…`, et
les pages relues pour ce design, DEC-313).

| Technique récente | Source et date | Gain attendu ici | Retenue ? | Mesure qui le justifie ou banc qui le montrera |
|-------------------|----------------|------------------|:---:|---------------------------------------------------|
| Jolt « toujours déterministe », réglage retiré | notes de version de Jolt 5.7.0, https://github.com/jrouwe/JoltPhysics/releases/tag/v5.7.0 (2026-11-14) | déterminisme sans option d'exécution | oui, si Jolt gagne | `prep-physique-determinisme` |
| `JobSystem::CreateJobs` : un lot de tâches au lieu d'une | changements d'interface de Jolt, https://jrouwe.github.io/JoltPhysics/md__docs_2_a_p_i_changes.html (2026-10-24) | moins de coût par tâche dans l'adaptateur | oui, si Jolt gagne | `prep-physique-scaling` |
| Couches d'objets sur 64 bits | notes de 5.7.0 (2026-11-14) | filtre à 64 canaux sans table intermédiaire | oui, si Jolt gagne | `filter_three_responses` |
| Sauvegarde et restauration par parties, filtre des contacts | notes de Jolt 5.2.0, https://github.com/jrouwe/JoltPhysics/releases (2024-11-03) | rejeu par îlot sans tout sauver | oui | `prep-physique-retour` |
| Filtre de sous-formes pour la simulation ; collision corps contre corps remplaçable (capteur « premier contact ») | notes de Jolt 5.3.0 (2025-03-15) | capteurs moins chers ; forme de requête détaillée distincte | oui | `prep-physique-evenements` |
| Nouveau frottement, jusqu'à 40 % plus rapide, 70 % de mémoire en moins selon la scène | notes de Jolt 5.6.0 (2026-07-11) | coût par contact | oui, si Jolt gagne | `prep-physique-moteurs` |
| `ContactSettings` : frottement et rebond combinés, échelles de masse, contact « capteur », vitesse de surface | https://jrouwe.github.io/JoltPhysics/class_contact_settings.html (lue le 2026-12-18) | table de matériaux à nous, troisième réponse « traverser en le signalant », tapis roulant, garde contre les gravats légers | oui | `filter_three_responses` ; `vehicle_on_light_debris` |
| Rapier : parallélisme dans un seul îlot, déterminisme avec `parallel`, quarantaine des valeurs non finies | journal de Rapier, https://github.com/dimforge/rapier/blob/master/CHANGELOG.md (0.35.0-beta.0, 2026-08-02) | candidat en Rust sûr, sans crate-frontière | au banc | `prep-physique-moteurs` ; le parallélisme de Rapier passe par `rayon`, qui crée ses fils (D2) : point mesuré |
| Box3D : solveur « Soft Step », coloration de graphe, événements en tableaux après le pas, capteurs sans détection continue | https://box2d.org/posts/2026/06/announcing-box3d/ (2026-06-30) ; https://box2d.org/documentation3d/group__event.html (lue le 2026-12-18) | événements triés sans rappel ; grands îlots | idée retenue (événements) ; moteur au banc | `prep-physique-evenements` ; Box3D ne vise que les bureaux 64 bits (annonce) : écart pour consoles et mobiles |
| Ponts Rust de Jolt 5.7 : `oxijolt` 2.0.1 (MIT ou Apache-2.0), `orrin-jolt` | https://crates.io/crates/oxijolt (2026-12-15) ; https://github.com/Orrin-Team/jolt-rs (2026-11-07) | moins de code de pont | candidat B du pont (§10) | lot `physique-pont-solveur` |
| Pas fixe à 120 Hz pour la régularité des contacts | GDC 2018, J. Cone, « It IS Rocket Science! », https://www.youtube.com/watch?v=ueEmiDM94IE | contacts réguliers, rejeu client-serveur | oui (DEC-116) | `prep-physique-solveur` |
| Index séparé statique et dynamique, système de requêtes externe au solveur | documentation PhysX (2026-05-18), étude `007-…` §5.1 | index à nous | oui (DEC-334) | `prep-physique-requetes` |
| Îlots persistants, fusion en série pour le déterminisme | box2d.org (2023-10, 2024-08-27), étude `004-…` §2.5 | sommeil sans parcours, ordre stable | oui (le solveur retenu, ou nos îlots de rejeu) | `prep-physique-sommeil` |
| Contrôleur à résolution de plans, groupable | documentation de Box3D (contrôleur), étude `004-…` §2.9 | personnages par lots | oui | `prep-physique-personnages` |
| AVBD pour corps rigides | SIGGRAPH 2025, étude `004-…` §2.2 | — | **non** : brevet Roblox US 12,412,328 (T-NON-14) | — |
| Physique rigide de jeu sur GPU (PhysX CUDA) | étude `004-…` §2.8 | — | **non** : DEC-174, CUDA seul | — |

### Brevets : la voie prise, brevet par brevet

Règle : on n'emploie jamais une technique brevetée ; on prend une autre voie (DEC-332). Ce n'est pas un avis juridique.

| Brevet (source : étude `006-…` et `008-…`) | Ce qu'il couvre (revendication 1, résumée) | Notre voie |
|---|---|---|
| US 10,776,532 B2 (NVIDIA) | corps coupés en sous-corps, masse divisée par le nombre de contacts, pour un solveur parallèle | aucun solveur à nous de ce type ; le solveur retenu résout par îlots, lots ou coloration ; tout solveur d'effets sur GPU (P6) l'écarte nommément |
| US 11,256,835 B2 (NVIDIA, même famille) | revendication non lue | même voie ; lecture par le conseil avant P6 |
| US 10,614,541 B2 (NVIDIA) | pipeline rigide réparti : phase fine ou solveur d'un côté, îlots, filtres, déclencheurs ou contacts modifiables de l'autre | aucun pipeline rigide partagé entre processeur et GPU : la physique de jeu est entière sur le processeur ; un effet sur GPU fait tout son calcul sur GPU, sans îlots ni filtres sur le processeur (§3.17) |
| US 12,412,328 B2 et US 2026/0017863 A1 (Roblox) | solveur primal en deux étapes avec jacobiennes et hessiennes | aucun AVBD ni solveur primal ; impulsions ou « Soft Step » du solveur retenu |
| US 12,073,511 B2, US 11,769,297 B2 (Roblox) | revendications non lues | à lire par le conseil ; rien d'écrit d'ici là qui s'en inspire |
| US 8,228,336 B2 (Lucasfilm ; étude d'animation `007-…`) | couper puis remettre les collisions d'une branche d'un personnage interpénétré | table fixe de paires sans collision, cuite avec la poupée ; sortie de pénétration par limites et contacts souples, jamais par coupure temporaire de branche (§3.14) |
| index, événements, matériaux | aucune recherche faite (étude `008-…` §6.2) | non prouvé : demande au conseil de DEC-176 (§13) |

### Notions tirées de Trillion3D

| Leçon, difficulté ou réglage relevé dans Trillion3D | Ce que ce design en fait | Test ou banc qui couvre la difficulté |
|-----------------------------------------------------|--------------------------|---------------------------------------|
| Le moteur web fait tourner Jolt en WebAssembly dans un fil de travail (`11-trillion3d.md`) | **retenu comme cible d'export** : Jolt candidat du banc pour la même conduite avec les mêmes valeurs (DEC-296, DEC-298) | `prep-physique-moteurs` mesure ce que coûterait la perte de cette parité |
| La page lit la physique avec plusieurs pas de retard (`frame.md`, « Notions ») | **dépassé** : un pas de retard, présentation tardive du joueur | C-7 |
| Pas de 1/60 s et rattrapage de quatre pas (`frame.md`, « Notions ») | **dépassé** : 120 pas par seconde, rattrapage de la boucle de P1 | `bench/frame-pipeline` |
| Le module Jolt du moteur web devient un dépôt partagé avec rupture, déformation et mélange (DEC-296) | **retenu** si Jolt gagne : le pont lie ce dépôt, sans le modifier depuis ce dépôt (T3D-12) | lot `physique-pont-solveur` |

### Export web

| Fonction du système | Chemin 1 : par Trillion3D (principal, DEC-215) | Chemin 2 : notre moteur en WebGPU | Ce que fait l'export |
|---------------------|:---:|:---:|----------------------|
| corps, formes, contraintes | gardée | gardée | chemin 1 : correspondance vers le module Jolt du dépôt partagé ; limite de corps vérifiée et dite |
| pas fixe, cadence | réduite | gardée | chemin 1 : cadence choisie par l'export (DEC-116), écart de résultat dit |
| index à nous, porte des requêtes | réduite | gardée | chemin 1 : requêtes de la cible ; ordre canonique non garanti, signalé |
| événements triés par paire | réduite | gardée | chemin 1 : convertis vers les rappels de la cible, ordre signalé |
| table de matériaux à poids, zones de surface | réduite | gardée | chemin 1 : frottement et rebond par corps recalculés à l'export, avertissement |
| rejeu par îlot, prédiction | perdue | à décider (P8) | chemin 1 : pas d'option `rollback` dans la page (`frame.md`, « Export web ») |
| personnages rapide et simulé | réduite | gardée | chemin 1 : le personnage de la cible, réglages convertis, écart dit |
| poupées, véhicules, destruction | réduite | gardée | chemin 1 : ce que porte le dépôt partagé ; le reste perdu et dit |
| effets sur GPU | réduite | gardée si le GPU le porte | repli processeur visible (DEC-142) |
| régions de simulation multiples | réduite | gardée | chemin 1 : une région ; un monde qui en exige plusieurs est refusé à l'export, avec la raison |
| parallélisme | réduite | réduite | chemin 2 sans mémoire partagée : solveur sur un fil, budgets bas, état affiché (T-WEB-6) |

## 9. Surface de commande

Règle : `docs/regles/09-tout-pilotable.md`. Domaines : `physics` (module `physics`), `vehicle` et
`destruction` (modules du même nom, `core.md` §3.2). Les noms suivent la grammaire de `commandes.md`
§9.3. Ce que P1 offre déjà ne se redéclare pas : pause, pas à pas et ralenti d'un monde
(`frame.pause`, `frame.step`), réglages (`setting.*`), lecture des événements (`world.event.list`,
`world.event.read`), commutateurs (`component.enable`), rejeu (`replay`, module `debug`).

Toute écriture qui change un corps simulé est **datée** (DEC-330, Q-11) : elle porte un pas visé
(`target_tick`) et passe par la frontière du pas comme une action de jeu (`commandes.md` §3.16).
Une écriture non datée sur un corps dynamique est refusée (`physics.write_not_dated`), sauf dans un
monde `view` (éditeur à l'arrêt).

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Événements émis |
|---------------------|-----------|----------|-------|:---:|-----------------|
| `physics.status` | `world?` | solveur retenu et version, niveau de déterminisme, corps (fixes, cinématiques, dynamiques, actifs), îlots, contacts, régions, capacités et leur usage, coût du dernier pas par étage, quota de la famille | aucun | non | — |
| `physics.enable`, `physics.disable` | `world?` | état | coupe ou rend la simulation sans arrêter le monde (EX-17) ; datée | non | `physics.enabled`, `physics.disabled` |
| `physics.body.create` | `entity`, `kind` (`static`, `kinematic`, `dynamic`, `sensor`), `shapes`, `material?`, `profile?`, `motion_quality?`, `mass?`, `locked_axes?`, `target_tick?` | `BodyKey` | ajoute le corps au pas visé | non | `entity.*` de l'ECS |
| `physics.body.destroy` | `body` ou `entity`, `target_tick?` | — | retire le corps ; émet les fins de ses paires au même pas | **oui** (essai à blanc, annulable) | événements de fin |
| `physics.body.get` | `body` | type, pose `f64`, vitesses, état de sommeil (dynamiques seulement), île, région, matériau, profil, qualité de mouvement | aucun | non | — |
| `physics.body.list` | filtre : `kind`, `awake`, `region`, `cell`, `island`, `profile`, page | liste paginée | aucun | non | — |
| `physics.body.set` | `body`, au choix : `pose` (téléportation), `target_pose` (cinématique), `linear_velocity`, `angular_velocity`, `kind`, `sleep` (`awake`, `asleep`), `motion_quality`, `mass`, `damping`, `gravity_scale`, `locked_axes`, `target_tick` | — | écrit au pas visé ; l'ordre du jeu prime sur l'état décidé par la simulation au même pas (EX-9) | non | `physics.body_woken` le cas échéant |
| `physics.force.add` | `body`, `force`, `torque?`, `point?`, `target_tick` | — | force appliquée sur tout le pas visé | non | — |
| `physics.impulse.add` | `body`, `impulse`, `angular?`, `point?`, `target_tick` | — | impulsion appliquée une fois au pas visé | non | — |
| `physics.shape.list` | `body` | formes, sous-formes, matériaux, profils | aucun | non | — |
| `physics.shape.add`, `physics.shape.remove` | `body`, `shape` (asset cuit), `pose?`, `target_tick` | — | change les formes d'un corps | `remove` : **oui** | — |
| `physics.shape.set` | `body`, `shape`, `material?`, `profile?`, `events?` (`begin_end`, `persist`, `hit`) | — | change matériau, profil, événements d'une forme | non | — |
| `physics.material.list`, `physics.material.get` | `material?` | champs de chaque matériau, version de la table | aucun | non | — |
| `physics.material.create`, `physics.material.set`, `physics.material.destroy` | identifiant 16 bits, champs (§3.11), `target_tick` | — | écrit la table, datée, dans la photo | `destroy` : **oui** | `physics.material_table_changed` |
| `physics.material.get_combined` | `a`, `b` (matériaux, ou deux formes, ou un contact) | frottement et rebond combinés, règle appliquée, source de chaque valeur (« pourquoi ce frottement ? ») | aucun | non | — |
| `physics.material_pair.list`, `physics.material_pair.set`, `physics.material_pair.remove` | `a`, `b`, valeurs fixes | — | exceptions par paire, triées | `remove` : **oui** | `physics.material_table_changed` |
| `physics.channel.list`, `physics.channel.set` | rang 0 à 63, nom | — | nomme un canal | non | — |
| `physics.profile.list`, `physics.profile.get` | `profile?` | réponses par canal | aucun | non | — |
| `physics.profile.create`, `physics.profile.set`, `physics.profile.destroy` | nom, canal propre, réponse par canal (`block`, `report`, `ignore`) | — | écrit un profil nommé | `destroy` : **oui** | `physics.filter_changed` |
| `physics.filter.check` | `a`, `b` (formes ou profils), `for` (`simulation`, `query`) | réponse et raison | aucun | non | — |
| `physics.query.run` | `kind` (`ray`, `sweep`, `overlap`, `point`), forme, origine `f64`, direction, distance, filtre, `mode` (`closest`, `all`, `any`), `world?` | résultats triés : corps, sous-forme, point, normale, distance, matériau, indice de face si cuit | aucun | non | — |
| `physics.query.status` | — | requêtes servies, reportées, budget non prédit, version d'instantané | aucun | non | — |
| `physics.contact.list` | `body?`, `island?` | paires en contact (ensemble trié de la photo) | aucun | non | — |
| `physics.island.list` | `region?` | îlots : corps, éveillé, sous-pas accordés, coût | aucun | non | — |
| `physics.region.list` | — | régions : origine `f64`, rayon, corps, cellules | aucun | non | — |
| `physics.region.set` | `region`, `origin`, `target_tick` | — | replace l'origine d'une région au pas visé | non | `physics.region_rebased` |
| `physics.constraint.create` | type (fixe, point, charnière, glissière, distance, cône, rotule à limites, six axes), corps, repères, limites, moteurs, seuils de rupture, plasticité, `target_tick?` | identifiant | crée une liaison | non | — |
| `physics.constraint.get`, `physics.constraint.list`, `physics.constraint.set`, `physics.constraint.destroy` | identifiant, champs | — | lit ou change une liaison | `destroy` : **oui** | `physics.constraint_broken` (par le pas) |
| `physics.ragdoll.create`, `physics.ragdoll.destroy` | `entity`, asset de poupée, `target_tick?` | — | crée ou retire la poupée | `destroy` : **oui** | — |
| `physics.ragdoll.get`, `physics.ragdoll.list`, `physics.ragdoll.set` | `entity`, `mode` (`animated`, `driven`, `limp`), poids par corps ou sous un os, raideurs, `target_tick` | — | pilote la poupée | non | — |
| `physics.character.create`, `physics.character.destroy` | `entity`, `kind` (`fast`, `simulated`), réglages | — | crée ou retire un personnage | `destroy` : **oui** | — |
| `physics.character.get`, `physics.character.list`, `physics.character.set` | `entity`, mode, couches, effets instantanés (`teleport`, `launch`), `target_tick` | état par pas : position, vitesse, mode, appui, plate-forme | écrit l'intention ou un effet daté | non | — |
| `physics.heightfield.set` | `cell`, rectangle, hauteurs, matériaux, `target_tick` | — | met à jour la collision d'un terrain en place et réveille les corps posés (EX-11) | non | — |
| `physics.hash.get` | `world?`, `step?` | empreinte de l'état physique au pas | aucun | non | — |
| `physics.state.export` | `world?`, chemin | fichier d'état pour le débogage | écrit un fichier hors de la frame | non | — |
| `physics.resim.status` | — | rafales, îlots rejoués, corps suivis, contagions, coût | aucun | non | — |
| `physics.resim.simulate` | `from_step`, `bodies` | — | provoque localement un rejeu des îlots de ces corps (essai) | non | `frame.resimulated` (P1) |
| `physics.cook.check` | `asset?` | formes sans données cuites, clé de cuisson attendue | aucun | non | — |
| `physics.draw.set` | `channels` (`shapes`, `contacts`, `islands`, `sleep`, `bounds`, `index`, `ccd`, `sensors`, `regions`, `joints`) | — | allume le dessin de débogage | non | — |
| `vehicle.create`, `vehicle.destroy`, `vehicle.get`, `vehicle.list`, `vehicle.set` | `entity`, réglages, commande (`throttle`, `brake`, `steer`, `gear`), `target_tick` | état : régime, rapport, roues | module `vehicle` | `destroy` : **oui** | — |
| `destruction.damage.add`, `destruction.status` | `body`, point, impulsion, graine, `target_tick` | état du graphe de soutien, morceaux libres, budget | module `destruction` | non | `destruction.fractured` |

Codes d'erreur (domaine `physics`) : `physics.body_unknown`, `physics.write_not_dated`,
`physics.capacity_exceeded`, `physics.uncooked_shape`, `physics.profile_unknown`,
`physics.material_unknown`, `physics.region_out_of_range`, `physics.backend_refused`,
`physics.query_budget_exceeded` (non prédit seulement). Rien n'est accessible par la seule interface
graphique.

### Réglages

Règle : `docs/regles/10-tout-reglable.md`. Le budget de la physique n'est **pas** redéclaré : c'est
`frame.family.physics_solve.budget_permille` de `frame.md` §3.16 point 9, dont ce module donne le
défaut. La fenêtre de rejeu est celle de P1 (`ecs.rollback.*`, `frame.resim.*`). Les réglages
marqués `simulation` changent le résultat : au rejeu, leur valeur vient du relevé (`reglages.md`).

| Réglage | Type | Défaut, et d'où il vient | Bornes | Unité | Portée | Prise d'effet | Valeur par niveau de rendu |
|---------|------|--------------------------|--------|-------|--------|:---:|----------------------------|
| `frame.family.physics_solve.budget_permille` (déclaré par P1, défaut donné ici) | entier | 300 ‰ du pas (2,5 ms à 120 Hz) ; règle : « quelques millisecondes » de l'étude `004-…` §2.7, à mesurer `prep-physique-moteurs` | 10 à 1 000 | ‰ | projet, plateforme | immédiat | — |
| `physics.gravity_mps2` | `Vec3` | (0 ; −9,80665 ; 0) ; constante physique (gravité normale), axe haut +Y (`core.md`) | module ≤ 1 000 | m/s² | projet, scène | immédiat, `simulation` | — |
| `physics.solver.substeps` | entier | 1 (DEC-176, T-PHY-2) ; le `SubSteps(n)` de P1 | 1 à 16 | sous-pas | projet, scène | immédiat, `simulation` | — |
| `physics.island.extra_substeps_max` | entier | 3 (jusqu'à quatre sous-pas, étude `004-…` §2.2) ; à mesurer `prep-physique-solveur` | 0 à 15 | sous-pas | projet | immédiat, `simulation` | — |
| `physics.island.hard_rule` | énumération | `ratio_or_chain` : îlot difficile si rapport de masse > `physics.island.mass_ratio_hard` ou chaîne de liaisons ; règle de l'étude `004-…` §2.2 | `never`, `ratio_or_chain`, `always` | — | projet | immédiat, `simulation` | — |
| `physics.island.mass_ratio_hard` | réel | 10 ; à mesurer `prep-physique-solveur` | 1 à 10⁶ | rapport | projet | immédiat, `simulation` | — |
| `physics.solver.velocity_iterations` | entier | défaut du solveur retenu (Jolt : 10, en-tête des réglages, spec flux F point 8) ; à mesurer | 1 à 64 | itérations | projet, scène | immédiat, `simulation` | — |
| `physics.solver.position_iterations` | entier | défaut du solveur retenu (Jolt : 2) ; à mesurer | 0 à 64 | itérations | projet, scène | immédiat, `simulation` | — |
| `physics.degrade.order` | liste | `extra_substeps, ccd_far, ragdoll_far, iterations` ; règle : on retire d'abord ce qui ne touche pas le joueur | permutation de ces quatre | — | projet | immédiat, `simulation` | — |
| `physics.sleep.velocity_mps` | réel | 0,03 ; défaut du code de Jolt (spec flux F point 7) ; à mesurer `prep-physique-sommeil` | 0 à 10 | m/s | projet, matériau, corps | immédiat, `simulation` | — |
| `physics.sleep.time_s` | réel | 0,5 ; défaut du code de Jolt (spec flux F point 7) | 0,05 à 60 | s | projet, matériau, corps | immédiat, `simulation` | — |
| `physics.sleep.free_body_never` | booléen | vrai : un corps sans aucun contact ne dort pas sous gravité (EX-33) ; règle | — | — | projet | immédiat, `simulation` | — |
| `physics.ccd.auto_fraction` | réel | 0,75 du rayon intérieur par pas ; défaut du code de Jolt (spec flux F point 5) | 0,05 à 10 | fraction | projet, corps | immédiat, `simulation` | — |
| `physics.ccd.max_penetration_fraction` | réel | 0,25 ; défaut du code de Jolt | 0 à 1 | fraction | projet, corps | immédiat, `simulation` | — |
| `physics.ccd.auto_upgrade` | booléen | vrai : un corps dynamique qui dépasse `auto_fraction` passe en balayage linéaire pour le pas ; règle | — | — | projet, corps | immédiat, `simulation` | — |
| `physics.sensor_sweep.enable` | booléen | vrai (DEC-330) | — | — | projet | immédiat, `simulation` | — |
| `physics.sensor_sweep.min_m` | réel ou `auto` | `auto` : moitié de la plus petite épaisseur des capteurs chargés ; règle lue sur le contenu | 0 à 100 | m | projet | immédiat, `simulation` | — |
| `physics.region.max_ulp_m` | réel | 0,0005 ; règle : pas du `f32` au bord de la région ≤ 0,5 mm, d'où un rayon de 4 096 m (Jolt annonce 5 km, spec flux F point 12) ; à mesurer `prep-physique-cellules` | 10⁻⁶ à 0,01 | m | projet | rechargement | — |
| `physics.region.radius_m` | réel ou `auto` | `auto` : déduit de `max_ulp_m` | 64 à 65 536 | m | projet | rechargement | — |
| `physics.region.merge_margin_m` | réel | 64 ; règle : plus grand objet dynamique attendu (10 m, spec flux F point 14) fois une marge ; à mesurer | 0 à 4 096 | m | projet | immédiat, `simulation` | — |
| `physics.capacity.bodies` | entier ou `auto` | `auto` : corps du contenu chargé × (1 + `capacity.margin`) | 1 à 2²³ | corps | projet, plateforme | service (lot de service) | — |
| `physics.capacity.pairs`, `physics.capacity.contacts` | entier ou `auto` | `auto` : corps × rapport mesuré au banc ; à mesurer | 1 à 2³¹ | paires, contacts | projet, plateforme | service | — |
| `physics.capacity.margin` | réel | 0,25 ; règle écrite, à mesurer | 0 à 4 | fraction | projet | service | — |
| `physics.query.budget_per_step` | entier | 8 192 rayons non prédits par pas ; à mesurer `prep-physique-requetes` | 0 à 10⁷ | requêtes | projet, plateforme | immédiat | — |
| `physics.query.snapshots_kept` | entier | 3 : un écrit, un publié, un lu en retard ; règle | 2 à 8 | instantanés | moteur | rechargement | — |
| `physics.index.rebuild_cost_ratio` | réel | 1,3 : refaire l'arbre dynamique quand son coût de surface dépasse 1,3 fois celui d'un arbre neuf ; à mesurer | 1 à 10 | rapport | moteur | immédiat | — |
| `physics.index.backend_tree` | énumération | `ours` (DEC-334) ; `solver` si le banc le montre aussi bon | `ours`, `solver` | — | projet | rechargement | — |
| `physics.filter.profiles_max` | entier | 256 ; règle : la table des réponses fait 16 Kio et tient dans un cache de premier niveau | 16 à 4 096 | profils | projet | service | — |
| `physics.history.max_bytes` | entier | règle : un quart de `ecs.rollback.max_bytes` ; à mesurer `prep-physique-retour` | 0 à 2⁴⁰ | octets | projet, plateforme | rechargement | — |
| `physics.events.capacity_per_step` | entier ou `auto` | `auto` : `capacity.contacts` / 4 ; à mesurer `prep-physique-evenements` | 16 à 2²⁴ | événements | projet | service | — |
| `physics.events.persist_default` | booléen | faux (DEC-334) | — | — | projet, forme | immédiat | — |
| `physics.events.hit_speed_mps` | réel | 1 ; seuil de vitesse d'approche pour un événement de choc ; idée de Box3D (seuil existant, valeur non lue), à mesurer | 0 à 1 000 | m/s | projet, forme | immédiat | — |
| `physics.determinism` | énumération | `machine` sans module réseau ; `cross_platform` avec un module qui prédit ou rejoue (DEC-298, DEC-176) | `machine`, `cross_platform` | — | projet | build | — |
| `physics.resim.position_m` | réel | 0,01 ; valeur d'attente, à mesurer `prep-physique-retour` (pas une valeur d'Unreal) | 0 à 100 | m | projet, corps | immédiat | — |
| `physics.resim.rotation_rad` | réel | 0,02 ; valeur d'attente, à mesurer | 0 à π | rad | projet, corps | immédiat | — |
| `physics.resim.velocity_mps` | réel | 0,05 ; valeur d'attente, à mesurer ; **actif** (EX-30) | 0 à 100 | m/s | projet, corps | immédiat | — |
| `physics.resim.angular_velocity_rads` | réel | 0,05 ; valeur d'attente, à mesurer ; actif | 0 à 100 | rad/s | projet, corps | immédiat | — |
| `physics.resim.sleep_mismatch` | booléen | vrai | — | — | projet, corps | immédiat | — |
| `physics.resim.budget_permille` | entier | 500 ‰ du pas pour une rafale de rejeu par îlot ; règle : la rafale tient dans l'image (`frame.md` §3.15) ; à mesurer | 10 à 4 000 | ‰ | projet, plateforme | immédiat | — |
| `physics.character.max_slope_deg` | réel | 50 ; défaut de Jolt (spec flux H) ; à mesurer | 0 à 89 | ° | projet, personnage | immédiat, `simulation` | — |
| `physics.character.step_height_m` | réel | 0,4 ; défaut de Jolt (spec flux H) | 0 à 5 | m | projet, personnage | immédiat, `simulation` | — |
| `physics.character.skin_m` | réel | 0,02 ; défaut de Jolt (marge, spec flux H) | 0,001 à 0,2 | m | projet, personnage | immédiat, `simulation` | — |
| `physics.character.max_iterations` | entier | 5 ; défaut de Jolt (itérations de collision, spec flux H) ; nombre fixe : prédit | 1 à 16 | itérations | projet | immédiat, `simulation` | — |
| `physics.character.push_impulse_max_ns` | réel | 100 ; défaut de Jolt (force maximale 100 N, spec flux H) × 1 s, à mesurer | 0 à 10⁶ | N·s | projet, personnage | immédiat, `simulation` | — |
| `physics.ragdoll.max_active` | entier | 16 ; à mesurer `prep-physique-moteurs` (poupées) | 0 à 4 096 | poupées | projet, plateforme | immédiat | une valeur par niveau |
| `physics.ragdoll.near_distance_m` | réel | 20 ; règle de DEC-335 (aucun retard près du joueur), à mesurer | 0 à 10⁴ | m | projet | immédiat | une valeur par niveau |
| `physics.ragdoll.far_lag_steps` | entier | 1 (DEC-335 : une image au loin) | 0 à 4 | pas | projet | immédiat | — |
| `physics.cook.face_tables_default` | booléen | faux : tables de face d'origine sur demande seulement (Q-22) | — | — | projet | rechargement | — |
| `physics.draw.channels` | ensemble | vide | canaux de `physics.draw.set` | — | utilisateur | immédiat | — |
| `vehicle.substeps` | entier | 4 ; étude `004-…` §2.10, à mesurer `prep-physique-vehicules` | 1 à 32 | sous-pas | projet, véhicule | immédiat, `simulation` | — |
| `vehicle.sleep_idle_s` | réel | 2 ; à mesurer | 0 à 600 | s | projet | immédiat, `simulation` | — |
| `destruction.fracture_per_step_max` | entier | 4 ; à mesurer `prep-physique-destruction` | 0 à 1 024 | cassures | projet, plateforme | immédiat, `simulation` | une valeur par niveau |
| `destruction.debris_bodies_max` | entier | 512 ; au-delà, éclats en effets GPU (T-EFX-19) ; à mesurer | 0 à 10⁵ | corps | projet, plateforme | immédiat | une valeur par niveau |

Constantes gardées en dur, et pourquoi chacune ne peut pas être un réglage :

| Constante | Valeur | Raison |
|-----------|--------|--------|
| `CHANNELS` | 64 | largeur d'un masque de canaux (EX-8) : invariant de structure du mot de filtre |
| `MATERIAL_ID_BITS` | 16 | largeur de l'identifiant de matériau dans les données cuites (DEC-334) : format |
| `MATERIAL_HOLE` | 0xFFFF | identifiant réservé du trou de terrain, lu par le test unique de trou (spec terrain EX-63) : format |
| `PHYSICS_STATE_FORMAT` | version | version du format de l'empreinte et de l'état exporté : format |
| `GRAVITY_STANDARD` | 9,80665 m/s² | constante physique, défaut du réglage de gravité |

### Dans l'éditeur

| Ce que le système montre | Forme | Crate où ce code vit | Lot qui le livre | Commandes appelées |
|--------------------------|-------|----------------------|------------------|--------------------|
| corps d'une entité : type, masse, vitesses, sommeil, région, îlot | lignes d'inspecteur | `t3dd_editor_tools` (`src/physics/`) | `physique-editeur` | `physics.body.get`, `physics.body.set` |
| formes, matériau et profil de chaque forme | lignes d'inspecteur | idem | idem | `physics.shape.list`, `physics.shape.set` |
| dessin de débogage : formes, contacts, îlots, sommeil, bornes, index, régions, capteurs | outil de la vue 3D | idem, dessin commun de P3 | idem | `physics.draw.set` |
| table des matériaux, exceptions par paire, « pourquoi ce frottement ? » | panneau | idem | idem | `physics.material.*`, `physics.material_pair.*`, `physics.material.get_combined` |
| canaux et profils, « pourquoi ces deux formes se heurtent ? » | panneau | idem | idem | `physics.channel.*`, `physics.profile.*`, `physics.filter.check` |
| pause, pas à pas | boutons | éditeur (P3) | — (existe) | `frame.pause`, `frame.step` |
| outil de requête (rayon sous le pointeur, résultat structuré) | outil de la vue 3D | `t3dd_editor_tools` | `physique-editeur` | `physics.query.run` |
| état et coût par îlot, rafales de rejeu | vue de diagnostic | idem | idem | `physics.status`, `physics.island.list`, `physics.resim.status` |
| événements du pas | vue de diagnostic | idem | idem | `world.event.read` |

Les champs se dessinent par les composants communs de l'interface (DEC-265). Le panneau n'appelle que
des commandes de la table ci-dessus. L'éditeur d'asset de poupée (corps, liaisons, profils) est au
design de l'éditeur complet (P8), sur les mêmes commandes.

## 10. Stack et dépendances

**Le choix du solveur** (DEC-175, DEC-102). Trois critères : ce que chaque candidat offre face aux
besoins de ce design, sa vitesse au banc `prep-physique-moteurs`, et ce que changer coûterait.
L'interface `SolverBackend` (partie 011) borne ce coût à une seule crate.

| Besoin du moteur (et le chantier) | Jolt 5.7.0 (MIT) | Rapier 0.35+ (Apache-2.0) | Box3D 0.1 (MIT) | Si cela manque : ce que coûte de le compléter |
|-----------------------------------------------|---|---|---|---|
| tâches fournies par l'application (D2, P5) | offert : interface de système de tâches, lots (5.7) | absent : `rayon` crée ses fils ; monofil chez nous sans pont | offert : crochets de tâches | pour Rapier : un pont de `rayon` vers l'ordonnanceur, non prouvé |
| sauvegarde filtrée par corps, restauration par parties (P5, rejeu par îlot) | offert (5.2) | état sérialisable ; filtre non lu | enregistrement et rejeu ; filtre non lu | sinon : sauver tout l'état du solveur (coût du monde entier) |
| déterminisme entre architectures | offert (option de compilation, environ 8 % annoncés) | offert (`enhanced-determinism`) | annoncé, méthode décrite par un tiers | — |
| contacts modifiables : combinaison, capteur, échelles de masse | offert (`ContactSettings`) | offert (crochets) | crochets de pré-résolution, mélangeurs de matériaux | — |
| poupées, véhicules, corps mous | offert | liaisons, articulations réduites | liaisons ; pas de véhicules ni de poupées | nos poupées et véhicules sont au-dessus du solveur (§3.14, §3.15) : coût égal |
| consoles et mobiles (DEC-148) | offert (dépôt ; consoles sous accord) | Rust portable | bureaux 64 bits seulement (annonce) | Box3D : portage à faire |
| parité avec le moteur web (DEC-296) | offert : même bibliothèque | absent | absent | perte mesurée par le banc |
| langage | C++ : crate-frontière | Rust sûr | C : crate-frontière | — |

La licence se contrôle sur toute la chaîne au lot du pont, avec les options retenues (DEC-061) :

| Dépendance | Version | Options activées | Licence | Licences tirées par sa chaîne | Verdict |
|------------|---------|------------------|---------|-------------------------------|---------|
| Jolt Physics (par le dépôt partagé de DEC-296) | 5.7.0 ou la version épinglée par ce dépôt | déterminisme entre plateformes selon `physics.determinism` ; `f32` | MIT (dépôt) | aucune crate ; outils de construction C++ seulement | admise si Jolt gagne |
| `oxijolt-sys` (candidat B du pont) | 2.0.1+jolt-5.7.0 | `default-features = false` (pas de téléchargement), `cross-platform-deterministic` selon le réglage | MIT ou Apache-2.0 (crates.io, lu le 2026-12-18) | dépendances de construction `cmake`, `cc`, `bindgen` facultatif, `flate2`, `sha2`, `tar` : à résoudre par `cargo deny` au lot | à contrôler au lot ; jamais l'archive téléchargée |
| `rapier3d` | 0.35 ou la dernière au banc | sans `parallel`, avec `enhanced-determinism` | Apache-2.0 (crates.io) | `parry3d`, `nalgebra`, `glamx`, `wide`, `simba` : non vérifiées une à une | à contrôler au banc |
| Box3D | 0.1.x | — | MIT (dépôt) | aucune crate | admise si Box3D gagne |
| `joltc-sys`, `rolt` | 0.3.1 (Jolt 5.0) | — | — | — | **refusées** (T-NON-15) |

Aucune autre dépendance tierce : l'index, les événements, les matériaux, le filtrage, le rejeu, les
personnages, les poupées et les véhicules sont écrits en Rust sûr, sur `t3dd_math`.

### Frontières non Rust

| Crate-frontière demandée | Bibliothèque enveloppée | Recherche sur le web d'une solution sans `unsafe` (sources, date) | Pourquoi aucune piste trouvée ne convient | Appels enveloppés |
|--------------------------|-------------------------|---------------------------------------------------------------------|--------------------------------------------|-------------------|
| `t3dd_physics_backend`, **seulement si le banc retient un solveur écrit en C ou en C++** (Jolt ou Box3D) | Jolt, par le dépôt partagé (DEC-296), ou Box3D | recherche du 2026-12-18 : Rapier (Rust sûr, https://github.com/dimforge/rapier/blob/master/CHANGELOG.md) ; Avian (Rust, étude `004-…` §2.1) ; ponts Rust de Jolt (`oxijolt`, https://crates.io/crates/oxijolt ; `orrin-jolt`, https://github.com/Orrin-Team/jolt-rs ; tous deux ont un `-sys` à `unsafe`) | Rapier ne branche son parallélisme que sur `rayon` (D2) et n'a pas la parité web ; Avian n'a ni moteurs d'articulation ni articulations réduites (étude `004-…` §2.2) ; les ponts sûrs de Jolt reposent eux-mêmes sur un `-sys` : l'`unsafe` existe quelle que soit la voie, il reste dans une seule crate. Si Rapier gagne, **aucune crate-frontière** : `t3dd_physics_backend` est alors du Rust sûr | création et destruction d'un monde, lots de corps, pas avec tâches fournies, sauvegarde et restauration filtrées, requêtes de forme pures, contacts modifiés, liaisons, champ de hauteur |

Bibliothèques tierces à `unsafe` : le solveur retenu. Ce qui les rend dignes de confiance : jeux
livrés (Jolt : dépôt), tests continus sur quatorze configurations (spec flux F point 11), banc de
déterminisme chez nous. Cette ligne n'entre dans `tools/frontieres-autorisees.txt` que par l'agent qui
conduit, après le banc (DEC-086).

## 11. Alternatives rejetées

| Alternative | Pourquoi elle était envisageable | Pourquoi elle est rejetée |
|-------------|----------------------------------|---------------------------|
| Écrire directement contre Jolt, sans interface | Jolt est favori (DEC-298) ; moins de code | DEC-175 : le choix se fait par banc ; une interface borne le coût d'un changement à une crate |
| Pas variable pour l'éditeur | Unreal le fait par défaut | Q-1 tranchée (DEC-116, DEC-176) ; un seul pas, rejeu exact |
| Interpolation propre à la physique | Unreal la fait dans sa couche physique | doublon : `frame.md` §3.9 interpole tout `GlobalPlacement` |
| Une seule copie par corps, lue dans le solveur | moins de mémoire | DEC-330 : deux copies légères ; une seule copie mettrait l'ECS sous le verrou du solveur |
| Deux copies complètes, comme Unreal | modèle connu | PHY-F6 : mémoire doublée, coût par propriété |
| L'arbre du solveur seul pour les requêtes | aucune structure en double | DEC-334 : verrou par requête chez Jolt (500 µs contre 10 µs par fil, GDC 2022, étude `007-…`), ordre non canonique ; il reste le repli mesuré |
| Une grille pour toutes les requêtes | mise à jour en O(1) | perd sur les rayons et les tailles variées (étude `007-…` §5.1) ; la grille sert seulement la perception des foules, en P6 |
| Rappels de contact pendant le pas | interface de Jolt et de PhysX | DEC-334 : course, ordre variable, coût ; tableaux triés après le pas |
| Table N × N des paires de matériaux | précise | écartée par NVIDIA (étude `007-…` §5.3) ; exceptions creuses seulement |
| Frottement statique et dynamique séparés | PhysX le fait | DEC-334 : un seul coefficient, comme les solveurs candidats |
| Mode double précision du solveur partout | un seul monde | DEC-330 (DEC-176 prime sur DEC-298 (2)) ; vitesses et phase large restent en simple précision chez Jolt (spec flux F point 12) |
| Rejeu du monde entier | simple avec la sauvegarde de Jolt | DEC-330 : rejeu par îlot dès P5 |
| Mouvement de personnage par le contrôleur du solveur (`CharacterVirtual`) | prêt à l'emploi | DEC-176 : contrôleur à nous ; indépendant du solveur, groupable, état minuscule |
| Trois systèmes de mouvement, comme Unreal | couvrent tous les cas | PHY-F18, PHY-F32 ; DEC-296 : deux |
| Physique de jeu sur GPU | débit | DEC-174 : jeu identique pour tous, lecture GPU trop lente ; brevet US 10,614,541 |
| AVBD pour les corps rigides | stable à tout pas | brevet US 12,412,328 (T-NON-14) |
| Véhicule du solveur (contrainte de véhicule de Jolt) | complet | lié à un seul solveur ; nos véhicules passent par la porte des requêtes et restent identiques quel que soit le solveur (§3.15) |
| Un fil dédié à la physique | modèle ancien d'Unreal | D2 ; brief de P5 |
| Projection des liaisons des poupées, gardée telle qu'Unreal | promesse de la spec | non nommée par DEC-296 ; remplacée par sous-pas par îlot et priorités : question au mainteneur (§13) |

## 12. Plan de tests et de mesures

[018-physique-tests-ecarts-et-lots.md](018-physique-tests-ecarts-et-lots.md)

## 13. Écarts, risques, questions ouvertes

[018-physique-tests-ecarts-et-lots.md](018-physique-tests-ecarts-et-lots.md)

## 14. Découpage en lots

[018-physique-tests-ecarts-et-lots.md](018-physique-tests-ecarts-et-lots.md)

## 15. Précisions après validation

[018-physique-tests-ecarts-et-lots.md](018-physique-tests-ecarts-et-lots.md)

## 16. Validation

> Réservé au mainteneur. Un agent ne remplit jamais ce bloc.

- Statut :
- Date :
- Décision et remarques :
