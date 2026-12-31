# Design — La physique : corps, pas, requêtes, événements, matériaux, rejeu par îlot, personnages et modules

| | |
|---|---|
| **Chantier** | P5 |
| **Statut** | VALIDÉ (bloc « Validation ») |
| **Date** | 2026-12-18 |
| **Décisions du mainteneur appliquées** | DEC-116, DEC-136, DEC-154, DEC-173 à DEC-176, DEC-296, DEC-298, DEC-313, DEC-323 à DEC-337, **DEC-345** (ragdolls par sous-pas par îlot sans correction après le calcul ; lecture « au pas k » du monde avancée en P5, un seul historique ; véhicules appelés à chaque sous-pas ; contact entre corps rejoué et non rejoué compté et surveillé), **DEC-346** (seul un moteur qui tourne déjà sur PC, consoles, mobiles et web entre au choix ; DEC-296 reste : le module Jolt partagé avec le web, rupture, déformation et mélange dans ce dépôt partagé ; le banc donne les chiffres ; retrait de la projection accordé, DEC-264), **DEC-350** (origine des grands mondes par région, écart à la lettre de DEC-330 accordé), **DEC-355** (quatre modes réseau des corps, un par îlot), **DEC-360** (`CombatBones` défini dans `t3dd_physics`) , **DEC-362** (alignement sur la bibliothèque Trillion3D-Physics : son index en une seule couche, au web aussi ; son personnage complété ; ses réflexes de poupée) |
| **Entrées** | brief `docs/specs/P5-physique/000-presentation-du-chantier/001-chantier-physique.md` |
| **Crates concernées** | `t3dd_physics_backend` (seule crate-frontière, liée à la bibliothèque Trillion3D-Physics), `t3dd_physics_rules`, `t3dd_physics_query`, `t3dd_physics_events`, `t3dd_physics_bodies`, `t3dd_physics_replay`, `t3dd_physics_character`, `t3dd_physics_ragdoll`, `t3dd_physics` (le module `physics`), `t3dd_physics_cook`, `t3dd_physics_vehicle` (module `vehicle`), `t3dd_physics_destruction` (module `destruction`) ; une partie de `t3dd_editor_tools` |
| **Designs dont celui-ci dépend** | validés : `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/` (pas fixe, familles à budget, publication, interpolation, présentation tardive, rejeu, rafales), `004-monde-entites-et-composants/` (composants, classes `predicted`, `cosmetic`, `derived`, photo, anneau d'événements, commutateurs), `005-ordonnanceur-de-taches/` (tâches, enfants d'un nœud, bandes, domaines), `001-socle-du-moteur-et-reglages/` (`t3dd_math`, modules, réglages), `007-commandes-et-pilotage/` (commandes datées, grammaire) ; en aval : terrain et eau (P6), animation (P6), foules (P6), réseau (P9), éditeur (P8) |

Sources lues pour ce design, le 2026-12-18 : le brief de P5 ; `AGENTS.md`, `.claude/agents/architecte.md`,
`docs/regles/18-details-des-roles.md`, le gabarit `docs/regles/gabarits/design.md`, les règles `02` à
`05` et `07` à `11` ; les décisions DEC-116, DEC-136, DEC-154, DEC-173 à DEC-176, DEC-296, DEC-298,
DEC-313, DEC-323 à DEC-337, DEC-345 et DEC-346 ; les designs validés de P1 nommés ci-dessus ; les crates `crates/t3dd_*`
(dont `t3dd_math` : `Aabb`, `Ray`, `Sphere`, `WorldPosition`, `draw`, option `deterministic`) ; les
designs voisins `docs/specs/P6-monde-animation-audio-terrain-foules-film/019-animation/`,
`030-terrain-et-vegetation/` et `docs/specs/P9-reseau-serveurs-et-production-virtuelle/028-reseau/`.
Pages lues sur internet le 2026-12-18 : notes de version et changements d'interface de Jolt 5.7.0
(publiée le 2026-11-14), classe `ContactSettings` de Jolt, présentation publique de la GDC 2018 sur le pas fixe à 120 Hz ; revendications
1 (et indépendantes) des brevets du §8, lues sur Google Patents le 2026-12-18. Chaque section cite ses sources à l'endroit où elles servent.

**Ce que ce design décide, en cinq lignes.**
1. La physique est **la bibliothèque Trillion3D-Physics**, le module Jolt partagé avec le web (DEC-296, DEC-346) : pas, contacts, filtres, requêtes, personnage, liaisons, poupées actives, véhicules, terrain, flottaison, corps mous, cuisson. Ce qui lui manque s'ajoute dans son dépôt (demandes D-1 à D-17, §13.3 de la partie 018). Le banc `prep-physique-moteurs` donne les chiffres, il ne choisit pas.
2. Le moteur Rust garde **la couche ECS** : composants, ordre dans le pas, commandes, réglages, porte des requêtes (lots, budget, tri), rejeu par îlot, destruction d'objets. Il ne refait rien que la bibliothèque fait (table fonction par fonction, §3.1.1).
3. Un corps a **deux copies légères** : cinq valeurs dans le monde, l'état complet dans la bibliothèque, échangées par lots au début et à la fin du pas, lues sans verrou (DEC-330).
4. Les positions sont en **32 bits dans une région de simulation**, et la région se place en 64 bits (DEC-330, DEC-176).
5. Rien de ce que P1 fait déjà n'est refait ici : pas fixe, interpolation, présentation tardive, photo, rafales, anneau d'événements, commandes datées (§2, partie 010).

## Parties du document

Le texte de ce design est rangé en parties ; cette tête garde le titre, la table, les sections tenues par les contrôles (§7, §8, §9, §11, §16) et, pour chaque section déplacée, son titre avec le lien vers sa partie.

| Partie | Contenu |
|---|---|
| [010-physique-objectifs-exigences-et-existant.md](010-physique-objectifs-exigences-et-existant.md) | 1. Objectifs (détail) ; 2. Exigences reprises, réponses aux `EX-#` et `Q-#` ; ce qui existe déjà et que ce design réutilise ; qui possède quoi ; demandes aux autres designs |
| [011-physique-architecture-crates-et-plateformes.md](011-physique-architecture-crates-et-plateformes.md) | 3. Architecture : la bibliothèque et ce que garde le moteur Rust, crates, deux copies légères, régions de simulation, table des chemins, petites et grosses machines |
| [012-physique-le-pas-de-simulation.md](012-physique-le-pas-de-simulation.md) | 3.7 et 5. Le pas : ordre des systèmes, échanges, sous-pas par îlot, budget, sommeil, détection continue, capacités, modèle d'exécution |
| [013-physique-requetes-et-index.md](013-physique-requetes-et-index.md) | 3.8. La porte des requêtes, l'index de Jolt en une couche, les fenêtres, l'ordre canonique, les budgets |
| [014-physique-evenements-filtrage-et-materiaux.md](014-physique-evenements-filtrage-et-materiaux.md) | 3.9 à 3.11. Événements par paire triés, capteurs et test de balayage, filtrage à trois réponses, table de matériaux |
| [015-physique-determinisme-photo-et-rejeu-par-ilot.md](015-physique-determinisme-photo-et-rejeu-par-ilot.md) | 3.12. Déterminisme, photo sans état caché, empreinte d'état, rejeu par îlot, déclenchement des corrections |
| [016-physique-personnages-poupees-et-modules.md](016-physique-personnages-poupees-et-modules.md) | 3.13 à 3.18. Deux mouvements de personnage, poupées et raccord avec l'animation, véhicules, destruction, champs physiques (§3.16.1), cache de simulation (§3.16.2), effets sur GPU, corps mous, terrain et eau |
| [017-physique-donnees-cuites-grand-monde-memoire-et-api.md](017-physique-donnees-cuites-grand-monde-memoire-et-api.md) | 3.19, 4 et 6. Données de collision cuites, grand monde, API publique, mémoire |
| [018-physique-tests-ecarts-et-lots.md](018-physique-tests-ecarts-et-lots.md) | 12. Plan de tests et de mesures ; 13. Écarts, risques, brevets, questions ; 14. Découpage en lots ; 15. Précisions après validation |

## 1. Objectifs et non-objectifs

Détail : [010-physique-objectifs-exigences-et-existant.md](010-physique-objectifs-exigences-et-existant.md).

Ce design donne au moteur une physique de jeu sur le processeur, à pas fixe, rejouable et
pilotable, branchée sur l'ordonnanceur du moteur sans aucun fil à elle. Il fixe aussi le contrat de
la physique d'effets sur la carte graphique, sans retour vers le jeu (DEC-174).

**Ce que ce système garantit** (DEC-069, DEC-323).
Chaque ligne dit ce que nous faisons, le gain attendu
et le banc qui le montrera. Aucun chiffre n'est encore mesuré chez nous.

| Sujet | Nous faisons | Gain attendu | Banc ou test |
|---|---|---|---|
| Pas de temps (`PHY-R1`) | Pas fixe de la boucle de P1, 120 pas par seconde (DEC-116), un sous-pas par défaut, sous-pas en plus par îlot difficile | même résultat à toute cadence d'écran ; piles stables | `replay_is_exact_across_rates` (P1) ; `prep-physique-solveur` |
| Retard d'affichage (`PHY-R2`) | Un pas de retard (8,3 ms à 120 Hz), et présentation tardive avec prédiction pour le personnage du joueur (DEC-330, `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.12) | retard d'affichage des corps divisé par deux à cadence égale | C-7 (P2), `bench/latence` |
| Copies des corps (`PHY-R6`) | Deux copies légères : environ 120 octets de données de jeu par corps dynamique (§6), dont 80 octets écrits par pas pour un corps actif ; l'état complet une seule fois dans le moteur physique | moins de mémoire par corps | `bench/physique-memoire` |
| Requêtes et phase large (`PHY-R7`, `PHY-R5`) | La phase large de Jolt dans la bibliothèque, en une seule couche (D-3), sans copie ; requêtes en lots dans deux fenêtres du pas, sans verrou côté jeu ; aucun second index | coût au repos nul ; un seul index en mémoire | `prep-physique-requetes` ; `sleeping_world_costs_nothing` |
| Requêtes des personnages (`PHY-R8`) | Toutes les requêtes des personnages d'un pas en un lot parallèle (DEC-330) | coût des personnages divisé par le nombre de cœurs | `prep-physique-personnages` |
| Grands îlots (`PHY-R31`) | Grands îlots découpés par Jolt (lots parallèles), et régions de simulation en parallèle | montée en cœurs sur un tas d'un seul îlot | `prep-physique-scaling` |
| Appels de jeu (`PHY-R3`) | Aucun rappel de jeu dans le pas : entrées et sorties datées | la simulation n'attend jamais le jeu | `solver_never_waits_game_code` |
| Déclencheurs (`PHY-R11`, `CL-9`) | Capteurs dans la simulation plus un test de balayage pour les corps rapides (DEC-330) | aucun déclencheur manqué par un corps rapide | `fast_body_never_crosses_sensor_silently` |
| Événements (`PHY-R10`) | Tableaux par pas triés par paire, sans rappel, ensemble des paires dans la photo (DEC-334) | zéro allocation ; même suite d'événements sur toute machine | `prep-physique-evenements` |
| Déterminisme (`PHY-R12`) | Ordre canonique par identité stable ; déterminisme entre architectures dans les modules qui prédisent (DEC-298) | même empreinte d'état sur x86-64 et arm64 | `prep-physique-determinisme` |
| Rejeu (`PHY-R13`, `PHY-R19`) | Rejeu par îlot dès P5, actif dans les modules réseau (DEC-330, DEC-296) | coût du rejeu proportionnel aux îlots touchés | `prep-physique-retour` |
| Champs | Champs analytiques, un mot par champ, calculés dans le pas par lots dans la bibliothèque, datés et rejoués (§3.16.1) | coût nul sans champ ; proportionnel aux corps du volume | `prep-physique-champs` |
| Cache | Cache au codec de l'animation, accès direct, lecture sans physique (§3.16.2) | cache plus petit, saut instantané | `prep-physique-cache` |
| Sommeil (`PHY-R29`) | Sommeil en secondes et en m/s, un seul jeu de défauts, par matériau et par corps (DEC-334) | même durée à 30 et 120 Hz | `sleep_time_same_at_any_rate` |

**Ce qu'il apporte à C-10 et C-11.** La physique ne change pas l'image : C-11 se lit avec le C-11
de P3 (`05-criteres-chiffres.md`). Pour C-10, elle retire du temps d'image : pas de copie au repos,
pas de verrou, requêtes en lots, îlots en parallèle. Le banc `bench/scene-objets-dynamiques` (CMP-1)
le mesure ; budget à fixer par la mesure.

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
| D1 | oui | Aucun ramasse-miettes. Un corps est une entité de l'ECS ; la bibliothèque le nomme par un identifiant moteur donné par nous (`BodyKey`, index et génération). Aucun `Rc` ni `Arc` dans les données de jeu ; les formes partagées sont comptées dans la bibliothèque, hors de l'ECS | revue : aucun `Rc`/`Arc` hors de `t3dd_physics_backend` ; `body_key_stale_refused` |
| D2 | oui | Aucun fil créé par la physique : la bibliothèque reçoit notre système de tâches (demande D-2) ; les tâches de Jolt sont des **enfants du nœud** qui appelle `jolt_step` (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, seconde passe, point 9). Régions en parallèle | `physics_creates_no_thread` (exigé par le brief) ; `prep-physique-scaling` |
| D3 | oui | La physique est un ensemble de systèmes du graphe du pas ; la sortie n'attend jamais la simulation (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.6). Aucun rappel ne demande le fil du jeu | `library_never_waits_game_code` ; `bench/frame-pipeline` (P1) avec la physique |
| D4 | oui | Tampons à capacité gardée : tampons de la bibliothèque, files d'événements, résultats de requêtes. L'allocateur temporaire de Jolt est le prêt `TaskScratch` de `t3dd_alloc` (demande D-2). Une croissance de capacité a lieu au lot de service, jamais dans le pas | C-2 : `physics_step_allocates_nothing`, `query_batch_allocates_nothing`, `events_allocate_nothing` |
| D5 | oui | Composants et réglages décrits par la réflexion à la compilation (`#[derive(Component)]`, `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`) ; aucune réflexion au pas | revue ; C-1 |
| D6 | non | Sans objet sur le processeur. Les effets sur GPU (§3.17) passent par les pipelines de P2 compilés au chargement | — |
| D7 | non | Sans objet : la physique ne dessine pas. L'affichage de débogage passe par le dessin commun de P3 | — |
| D8 | non | Sans objet : aucune barrière GPU écrite ici ; les effets passent par le graphe de rendu de P2 | — |
| D9 | oui | Aucun script : aucun rappel de jeu ; les rappels de Jolt sont ceux de la bibliothèque (EX-14). Aucun graphe interprété | revue |
| D10 | oui | La cuisson des formes est en tâches parallèles, adressée par contenu, identique entre architectures (EX-29) ; une forme non cuite en jeu est refusée ou cuite en fond, jamais en silence sur le fil appelant (EX-37) | `cook_parallel_same_bytes` ; `uncooked_shape_refused_in_game` |
| D11 | non | Sans objet ici : la physique tourne dans le processus de jeu ; le mode Play hors processus est à P3 et P8 | — |
| D12 | oui | Positions du monde en `f64` (`WorldPosition`) ; simulation en `f32` dans une région placée en `f64` (DEC-330) ; état rejouable, photo sans état caché, rejeu par îlot, déterminisme entre architectures dans les modules qui prédisent (DEC-298) | `region_precision_at_10_000_km` ; `prep-physique-cellules` ; `fingerprint_same_on_x86_and_arm` |
| D13 | oui | Aucune entrée-sortie dans le pas. Les données cuites se chargent par le chargement de P4 ; les formes cuites d'une cellule sont restaurées par la bibliothèque sans construire d'arbre | revue ; sonde du mode de test de C-2 |
| D14 | oui | Petites crates en couches, aucun générique dans une API publique entre crates ; le C et le C++ de la bibliothèque sont isolés dans une seule crate-frontière | C-1 ; `dev.crate_graph.check` |
| D15 | oui | Un pas de retard d'affichage, présentation tardive du personnage du joueur, requêtes de la caméra en fenêtre W2 ; aucun pic : budget du pas tenu par une dégradation douce et datée | C-6, C-7 (P2) ; `physics_budget_degrades_without_spike` |
| D16 | oui | Un monde au repos ne coûte rien à aucun étage : bibliothèque (îlots endormis, tampon de poses vide, arbre de Jolt inchangé), événements (aucun contact continu par défaut), photo (lignes inchangées), boucle (systèmes non planifiés, la piste s'endort) | **C-5** `bench/scene-immobile-cpu` ; `sleeping_world_costs_nothing` ; `prep-physique-sommeil` |

Nos risques :

| Risque | Notre réponse | Vérification |
|----------------|-------------------|--------------|
| `PHY-R1` pas variable par défaut | Pas fixe de P1 seul ; aucun mode variable (Q-1, DEC-116, DEC-176) | `replay_is_exact_across_rates` |
| `PHY-R2` deux pas de retard | Un pas de retard, présentation tardive du joueur (§3.14, partie 016) | C-7 |
| `PHY-R3` rappels qui suspendent la simulation | Aucun rappel de jeu ; entrées et sorties datées (§3.7) | `solver_never_waits_game_code` |
| `PHY-R4` synchronisation de fin de frame monolithique | Sortie par lot parallèle sur les seuls corps actifs, écrite dans l'ECS par un système prédit (§3.7) | `collect_scales_with_cores` |
| `PHY-R5` verrou de scène unique non vérifié | Aucun verrou côté jeu sur le chemin d'une frame ; emprunts vérifiés de l'ECS ; requêtes en fenêtres, jamais pendant `jolt_step` | revue ; `query_never_during_step` |
| `PHY-R6` deux copies complètes | Deux copies légères (DEC-330, §3.4) | `bench/physique-memoire` |
| `PHY-R7` accélérateur recopié au repos | Aucun second index (DEC-362) : la phase large de Jolt dans la bibliothèque, en une seule couche (D-3), jamais recopiée ; seuls les corps qui bougent y mettent à jour leur boîte, un monde au repos n'y écrit rien (§3.8) | `sleeping_world_costs_nothing` |
| `PHY-R8` requêtes du mouvement en série | Lot parallèle des personnages (§3.13) | `prep-physique-personnages` |
| `PHY-R9` traces asynchrones tardives | Porte des requêtes ouverte à tout fil, résultat dans la tâche, aucune image de retard (§3.8) | `query_batch_same_step` |
| `PHY-R10` événements alloués, course sur objet détruit | Tableaux triés, identifiants générationnels, fin émise à la destruction (§3.9) | `destroy_emits_end_same_step` ; `events_allocate_nothing` |
| `PHY-R11` déclencheurs par requêtes | Capteurs plus test de balayage (§3.10) | `fast_body_never_crosses_sensor_silently` |
| `PHY-R12` déterminisme conditionnel | Ordre canonique toujours ; option entre architectures (§3.12) | `prep-physique-determinisme` |
| `PHY-R13` rejeu greffé | Rejeu par îlot conçu dès P5 (§3.12) | `prep-physique-retour` |
| `PHY-R14` mode de blocage qui borne le pipelining | La boucle de P1 : aucun étage n'attend ; aucun pas abandonné en silence (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.6) | `bench/frame-pipeline` |
| `PHY-R15` matériaux recopiés sous verrou | Table de matériaux, ressource versionnée du monde, lue sans verrou (§3.11) | `material_table_no_copy_at_rest` |
| `PHY-R16` « endormi » pour un statique | État par type, sans réponse fausse (§3.4) | `static_body_has_no_sleep_state` |
| `PHY-R17` mouvement lié au temps de frame | Mouvement à pas fixe, état entier par pas (§3.13) | `character_same_at_any_rate` |
| `PHY-R18` trois mouvements de personnage | Deux, un rapide et un simulé, même modèle d'état (DEC-296) | revue |
| `PHY-R19` rejeu éteint, temps du joueur dilaté | Rejeu actif en réseau ; aucune dilatation du temps du joueur au-delà d'une borne (renvoi P9, EX-31) | P9 |
| `PHY-R20` vitesses ignorées par le déclenchement | Seuils de position, rotation, vitesses et sommeil, tous actifs (§3.12) | `resim_trigger_sees_velocity` |
| `PHY-R21` données cuites différentes entre architectures | Cuisson identique octet pour octet (EX-29, DEC-298) | `cook_same_bytes_x86_arm` |
| `PHY-R22` cuisson non sûre en parallèle | Cuisson en tâches parallèles (§3.19) | `cook_parallel_same_bytes` |
| `PHY-R23` rupture, plasticité, mélange absents de Jolt | Rupture des liaisons et mélange par partie des poupées : déjà dans la bibliothèque ; plasticité : demande D-13 | `joint_breaks_once`, `plastic_target_moves` |
| `PHY-R24` deux réponses seulement chez Jolt | Trois réponses par canal reconstruites (DEC-296) | `filter_three_responses` |
| `PHY-R25` capacités à perte silencieuse | Capacités déduites du contenu, dépassement signalé, croissance au service (§3.7) | `capacity_overflow_is_reported` |
| `PHY-R26` requêtes et rappels non déterministes | Résultats triés par clé canonique (§3.8, §3.9) | `query_order_same_any_threads` |
| `PHY-R27` rembobinage complet seulement | Rejeu par îlot au-dessus de la sauvegarde filtrée (§3.12) | `island_resim_touches_only_its_bodies` |
| `PHY-R28` vitesses et phase large en simple précision | Région de simulation proche de son origine ; pas de double précision du solveur (§3.5) | `prep-physique-cellules` |
| `PHY-R29` sommeil en pas, deux défauts | Secondes et m/s, un seul jeu (§3.7) | `sleep_time_same_at_any_rate` |
| `PHY-R30` balayage continu qui ignore les capteurs | Test de balayage ajouté (DEC-330, §3.10) | `fast_body_never_crosses_sensor_silently` |
| `PHY-R31` un îlot jamais découpé | Découpe par Jolt, et régions parallèles (§3.7) | `prep-physique-scaling` |
| `PHY-R32` trois moteurs, trois sensations | Un seul jeu de défauts pour les deux personnages (§3.13) | revue des réglages |
| `PHY-R33` cuisson à la volée silencieuse | Refus en jeu, cuisson en fond dans l'éditeur, toujours dite (EX-37) | `uncooked_shape_refused_in_game` |

## 8. Techniques appliquées

Le chemin de chaque plateforme vient de la table des chemins (§3.6, partie 011).

| Technique | Niveau | Appliquée ici ? | Comment | Statut sur la machine de mesure |
|-----------|:---:|:---:|---------|------------------------------------|
| `T-CPU-4` topologie, domaines | MUST | oui (usage) | les enfants du nœud du solveur et les lots de requêtes suivent le vol « domaine d'abord » de l'ordonnanceur (§3.23 point 1) | mesuré ici |
| `T-CPU-5` files sans verrou | MUST | oui | fenêtres de requêtes ordonnées par le graphe ; files d'événements de l'ECS ; aucun mutex côté jeu | mesuré ici |
| `T-CPU-6` pas fixe découplé du rendu, interpolation | MUST | oui (usage) | la physique écrit `Placement` ; la publication et l'interpolation sont celles de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.9 | mesuré ici |
| `T-PHY-1` moteur et banc | MUST | oui, sous DEC-296 et DEC-346 | la bibliothèque Trillion3D-Physics ; `prep-physique-moteurs` donne ses chiffres ; il ne choisit pas (DEC-346) | à mesurer |
| `T-PHY-2` 120 Hz, sous-pas par îlot, budget qui dégrade doucement | MUST | oui | `SubSteps(n)` de P1 ; sous-pas en plus par îlot ; quota de la famille `physics_solve` (§3.7) | à mesurer |
| `T-PHY-3` arbres fixes par cellule, positions locales | MUST | oui, sous une autre forme | formes cuites restaurées sans arbre, rangées dans la phase large de Jolt en une couche (§3.8.2, US 7,940,265) ; régions en `f32` placées en `f64` (§3.5) | `prep-physique-statique` |
| `T-PHY-4` sommeil à coût nul à chaque étage | MUST | oui | §3.7 ; test étage par étage | à mesurer |
| `T-PHY-5` tâches de l'ordonnanceur seulement | MUST | oui, après D-2 | adaptateur de tâches donné à la bibliothèque (§3.3) ; régions en parallèle au-delà de 16 cœurs | à mesurer |
| `T-PHY-6` photo sans état caché, empreinte, resimulation par îlot | MUST | oui | §3.12 | à mesurer |
| `T-PHY-7` même binaire par défaut, identité entre architectures en option | SHOULD | oui | le niveau suit `math.deterministic` (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`) ; actif dans les modules qui prédisent (DEC-298) | à mesurer (arm64 ici, x86-64 en CI) |
| `T-PHY-8` physique de jeu sur le processeur | MUST | oui | aucun corps de jeu sur GPU (DEC-174) | mesuré ici |
| `T-PHY-9` physique d'effets sur GPU sans retour | MUST | oui (le contrat) | liste des collisionneurs d'effets publiée par pas ; solveurs d'effets en P6 (§3.17) | conçu sans être mesuré |
| `T-PHY-10` requêtes en lots sur instantané versionné | MUST | oui, sous une autre forme | porte unique en lots ; l'« instantané » est l'état de la bibliothèque entre deux pas (§3.8.3) | à mesurer |
| `T-PHY-11` contrôleur de personnage léger à nous | MUST | oui | §3.13 | à mesurer |
| `T-PHY-12` véhicules à lancers de formes, module éteint | SHOULD | oui | véhicules de la bibliothèque (contrainte de véhicule de Jolt, test de roue par lancer), module `vehicle` (§3.15) | à mesurer |
| `T-PHY-13` destruction préfracturée et limitée | SHOULD | oui | module `destruction` (§3.16) | à mesurer |
| `T-PHY-14` flottaison par échantillons | SHOULD | oui, mieux | volume immergé exact par morceau de la bibliothèque (§3.18) | à mesurer |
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
| `T-JEU-14`, `T-JEU-16` caméra sur l'état de la fin du pas (fenêtre W2), contrôleur cinématique piloté par le jeu | MUST | oui | §3.8, §3.13 | à mesurer |
| `T-WEB-3`, `T-WEB-6` export web | MUST | oui (le contrat) | « Export web » ci-dessous | conçu sans être mesuré |

Aucune technique MUST du chantier n'est en écart dans la première version (§13, partie 018).

### État de l'art

Recherches du 2026-11-18 et du 2026-12-18 (et
les pages relues pour ce design, DEC-313).

| Technique récente | Source et date | Gain attendu ici | Retenue ? | Mesure qui le justifie ou banc qui le montrera |
|-------------------|----------------|------------------|:---:|---------------------------------------------------|
| Jolt « toujours déterministe », réglage retiré | notes de version de Jolt 5.7.0, https://github.com/jrouwe/JoltPhysics/releases/tag/v5.7.0 (2026-11-14) | déterminisme sans option d'exécution | oui | `prep-physique-determinisme` |
| `JobSystem::CreateJobs` : un lot de tâches au lieu d'une | changements d'interface de Jolt, https://jrouwe.github.io/JoltPhysics/md__docs_2_a_p_i_changes.html (2026-10-24) | moins de coût par tâche dans l'adaptateur | oui | `prep-physique-scaling` |
| Couches d'objets sur 64 bits | notes de 5.7.0 (2026-11-14) | filtre à 64 canaux sans table intermédiaire | oui | `filter_three_responses` |
| Sauvegarde et restauration par parties, filtre des contacts | notes de Jolt 5.2.0, https://github.com/jrouwe/JoltPhysics/releases (2024-11-03) | rejeu par îlot sans tout sauver | oui | `prep-physique-retour` |
| Filtre de sous-formes pour la simulation ; collision corps contre corps remplaçable (capteur « premier contact ») | notes de Jolt 5.3.0 (2025-03-15) | capteurs moins chers ; forme de requête détaillée distincte | oui | `prep-physique-evenements` |
| Nouveau frottement, jusqu'à 40 % plus rapide, 70 % de mémoire en moins selon la scène | notes de Jolt 5.6.0 (2026-07-11) | coût par contact | oui | `prep-physique-moteurs` |
| `ContactSettings` : frottement et rebond combinés, échelles de masse, contact « capteur », vitesse de surface | https://jrouwe.github.io/JoltPhysics/class_contact_settings.html (lue le 2026-12-18) | table de matériaux à nous, troisième réponse « traverser en le signalant », tapis roulant, garde contre les gravats légers | oui | `filter_three_responses` ; `vehicle_on_light_debris` |
| Refus des valeurs non finies | technique publique | aucun état corrompu | oui (refus à l'entrée) | `prep-physique-moteurs` |
| Événements en tableaux après le pas, capteurs sans détection continue | technique publique | événements triés sans rappel | oui (événements) | `prep-physique-evenements` |
| Pas fixe à 120 Hz pour la régularité des contacts | présentation publique, GDC 2018 | contacts réguliers, rejeu client-serveur | oui (DEC-116) | `prep-physique-solveur` |
| Index séparé statique et dynamique, système de requêtes externe au solveur | technique publique | porte à nous, index de la bibliothèque en une couche (US 7,940,265) | en partie (DEC-334, écart §13.1) | `prep-physique-requetes` |
| Îlots persistants, fusion en série pour le déterminisme | technique publique | sommeil sans parcours, ordre stable | oui (îlots de Jolt ; nos îlots de rejeu) | `prep-physique-sommeil` |
| Contrôleur à résolution de plans, groupable | technique publique | personnages par lots | oui | `prep-physique-personnages` |
| Champs physiques : volumes, atténuations, actions par lot | §3.16.1 | une écriture par champ, au lieu d'une par corps | oui, sous forme analytique (D-16) | `prep-physique-champs` |
| Compression de pistes de transformation par segments, rotation « trois plus petits » | ACL 2.1, https://nfrechette.github.io/2023/12/16/acl_v2.1.0/ (2023-12-16) ; codec de l'animation (019 §3.10) | cache de simulation compact, accès direct | oui, par le codec de l'animation (§3.16.2) | `prep-physique-cache` |
| AVBD pour corps rigides | SIGGRAPH 2025 | — | **non** : brevet US 12,412,328 (T-NON-14) | — |
| Physique rigide de jeu sur GPU | — | — | **non** : DEC-174 | — |

### Brevets : la voie prise, brevet par brevet

Règle : on n'emploie jamais une technique brevetée ; on prend une autre voie, hors des revendications
(DEC-176, DEC-332). Chaque revendication indépendante ci-dessous a été lue par l'architecte sur Google
Patents le 2026-12-18 (statut et échéance tels que la page les affiche ; ce n'est pas un avis juridique).

**Solveurs et pipeline.**

| Brevet, titulaire, statut, échéance | Revendication 1 (résumée) | Notre voie, hors revendication |
|---|---|---|
| US 10,776,532 B2, actif | support de programme ; masses effectives modifiées par contact ; chaque corps coupé en sous-corps de même étendue, centre de masse et vitesse initiale, **masse divisée par le nombre de contacts** ; corrections d'impulsion à partir de ces masses | aucun solveur ne coupe un corps ni sa masse par contact : Jolt résout par îlots et lots à impulsions séquentielles ; les solveurs d'effets de P6 l'écartent nommément |
| US 11,256,835 B2, actif, échéance 2033-03-16 | nombre de « patches » de contact d'un objet ; objet coupé en autant de sous-corps ; un patch par sous-corps ; patches résolus en parallèle ; sous-corps tenus par une liaison fixe en leur donnant **leur vitesse moyenne** | même voie : ni sous-corps, ni moyenne des vitesses de sous-corps ; aucun solveur à nous en P5 |
| US 10,614,541 B2, actif | tâches d'un pipeline rigide réparties : phase fine ou solveur dans un sous-ensemble, génération d'îlots, filtrage de paires, déclencheurs ou contacts modifiables dans l'autre ; un sous-ensemble sur GPU, l'autre sur processeur | aucun pipeline rigide partagé entre processeur et GPU : le jeu est entier sur le processeur (DEC-174) ; un effet sur GPU fait tout son calcul sur GPU, sans îlots, filtres ni déclencheurs sur le processeur (§3.17) |
| US 12,412,328 B2, actif | jacobiennes **et hessiennes** par contrainte ; **solveur primal en deux étapes** (état du corps, puis positions des contraintes) | aucun solveur primal ni hessienne ; impulsions séquentielles de Jolt |
| US 2026/0017863 A1, demande (suite du précédent) | revendication 1 **annulée** dans la publication ; les suivantes non accordées | même voie que le précédent |
| US 12,073,511 B2, actif | corps rigide formé de « splinters » ; **graphe des corps et graphe des contraintes** ; **élimination sur ces graphes** pour l'état suivant | aucun découpage d'un corps en fragments solveurs ; aucune élimination de graphe |
| US 11,769,297 B2, actif | corps coupé en « splinters » reliés par liaisons rigides ; résolution itérative par un solveur **LDL-PGS** | aucun découpage ; aucun solveur LDL-PGS |
| US 8,228,336 B2 | couper puis remettre les collisions d'une branche d'un personnage interpénétré | table fixe de paires sans collision, cuite avec l'asset ; sortie de pénétration par limites et sous-pas (§3.14) |

**Index des requêtes.**

| Brevet, titulaire, statut, échéance | Revendication (résumée) | Notre voie, hors revendication |
|---|---|---|
| US 7,940,265 B2, actif, échéance 2028-06-18 | rev. 1 et 7 : un index statique et un index dynamique **séparé**, plans de coupe parallèles aux axes, un rayon descend l'un puis l'autre, le premier touché gagne. Rev. 12 : une mémoire qui tient les deux index. Rev. 16 et 18 : la même chose **sans** les plans de coupe | la bibliothèque tient aujourd'hui deux couches de phase large, fixe et mobile, et Jolt les parcourt l'une après l'autre en gardant le plus proche : tous les éléments des rev. 16 et 18. **Demande D-3** : une seule couche ; l'arbre de Jolt tient alors fixes et mobiles dans les mêmes nœuds, une seule descente, une seule suite. Analyse élément par élément au §3.8.2 |
| US 8,004,518 B2, actif, échéance 2028-08-26 | index statique ; index d'un objet dynamique ; la boîte de l'objet **tracée dans l'index statique** jusqu'à ses feuilles ; **branches depuis ces feuilles** vers l'index dynamique | il n'existe qu'un arbre : aucun traçage d'une boîte dans un index fixe, aucune branche depuis une feuille fixe vers un autre index |
| US 2025/0391095 A1, demande en cours | un BVH construit pour le lancer de rayons du rendu sert aussi à la détection de collision | l'index physique ne sert jamais au rendu, et la physique ne lit jamais l'arbre du rendu (le son passe par la scène de rayons du rendu, DEC-337 : autre structure, autre propriétaire) |
| US 2008/0079731 A1 | structure commune à la physique et au lancer de rayons | expirée (défaut de taxe) ; même voie de toute façon |

**Événements, matériaux, détection continue, cassure.**

| Brevet, titulaire, statut, échéance | Revendication (résumée) | Notre voie, hors revendication |
|---|---|---|
| US 12,145,066 B2, actif, échéance 2041-12-27 | rev. 11 : file de messages datés exécutés jusqu'à un **message d'avance du temps reçu d'un relais**, sans l'horloge locale, d'où des positions déterministes | la physique n'émet ni ne reçoit de message d'avance du temps ; ses pas suivent la piste de P1 ; les événements sont une différence d'ensembles triés. La porte des actions datées est à P1 et P9 : signalé à ces designs |
| matériaux : moyenne pondérée | aucun brevet trouvé (deux recherches du 2026-12-18) ; antériorité publique : documentations publiques de matériaux physiques ; article « Combining material friction and restitution values », gamedev.net (2015-11-12) | non prouvé que rien n'existe ; la formule est publiée depuis 2015 |
| US 7,788,071 B2 (choix continu ou discret par paire) | — | expiré (défaut de taxe) ; notre choix est par corps |
| US 8,152,613 B2, actif, échéance 2030-07-26 | rev. 1 : **rayon de dégâts** ; retirer les tuiles entièrement dedans ; **diviser les tuiles coupées** par ce rayon. Rev. 9 : un **nœud de contrainte par tuile**, accélération vers le bas et force de rappel, division au-delà d'un seuil | dégâts posés sur les **liens** du graphe cuit touchés par un point d'impact, sans rayon qui retire ni divise ; un morceau tombe quand il ne tient plus à un ancrage (connexité), sans nœud de contrainte ni accélération ; la cassure à l'exécution coupe **un objet entier** par des plans tirés d'une graine (§3.16) |
| US 2017/0124225 A1 (modes d'un grand ouvrage préfracturé) | — | abandonnée |

### Notions tirées de Trillion3D

| Leçon, difficulté ou réglage relevé dans Trillion3D | Ce que ce design en fait | Test ou banc qui couvre la difficulté |
|-----------------------------------------------------|--------------------------|---------------------------------------|
| Le moteur web fait tourner Jolt en WebAssembly dans un fil de travail (`11-trillion3d.md`) | **retenu** : le même module Jolt, partagé, en natif et au web : même conduite avec les mêmes valeurs (DEC-296, DEC-346) | `prep-physique-moteurs` publie les chiffres du natif |
| La page lit la physique avec plusieurs pas de retard (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`, « Notions ») | **dépassé** : un pas de retard, présentation tardive du joueur | C-7 |
| Pas de 1/60 s et rattrapage de quatre pas (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`, « Notions ») | **dépassé** : 120 pas par seconde, rattrapage de la boucle de P1 | `bench/frame-pipeline` |
| Le module Jolt du moteur web devient un dépôt partagé avec rupture, déformation et mélange (DEC-296) | **retenu** : le pont lie ce dépôt (Trillion3D-Physics), sans le modifier depuis ce dépôt (T3D-12) ; la rupture et le mélange y vivent déjà, la plasticité y est demandée (D-13) | lot `physique-pont-bibliotheque` |

### Export web

| Fonction du système | Chemin 1 : par Trillion3D (principal, DEC-215) | Chemin 2 : notre moteur en WebGPU | Ce que fait l'export |
|---------------------|:---:|:---:|----------------------|
| corps, formes, contraintes | gardée | gardée | chemin 1 : correspondance vers le module Jolt du dépôt partagé ; limite de corps vérifiée et dite |
| pas fixe, cadence | réduite | gardée | chemin 1 : cadence choisie par l'export (DEC-116), écart de résultat dit |
| porte des requêtes | gardée | gardée | chemin 1 : la même bibliothèque, les mêmes requêtes ; tri en Rust ou dans la page |
| événements triés par paire | réduite | gardée | chemin 1 : convertis vers les rappels de la cible, ordre signalé |
| table de matériaux à poids, zones de surface | réduite | gardée | chemin 1 : frottement et rebond par corps recalculés à l'export, avertissement |
| rejeu par îlot, prédiction | perdue | à décider (P8) | chemin 1 : pas d'option `rollback` dans la page (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`, « Export web ») |
| personnages rapide et simulé | réduite | gardée | chemin 1 : le personnage de la cible, réglages convertis, écart dit |
| poupées, véhicules | gardée | gardée | chemin 1 : la même bibliothèque |
| destruction | réduite | gardée | chemin 1 : à écrire côté web ; perdu et dit d'ici là |
| effets sur GPU | réduite | gardée si le GPU le porte | repli processeur visible (DEC-142) |
| régions de simulation multiples | réduite | gardée | chemin 1 : une région ; un monde qui en exige plusieurs est refusé à l'export, avec la raison |
| parallélisme | réduite | réduite | chemin 2 sans mémoire partagée : solveur sur un fil, budgets bas, état affiché (T-WEB-6) |

## 9. Surface de commande

Règle : `docs/regles/09-tout-pilotable.md`. Domaines : `physics` (module `physics`), `vehicle` et
`destruction` (modules du même nom, `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.2). Les noms suivent la grammaire de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`
§9.3. Ce que P1 offre déjà ne se redéclare pas : pause, pas à pas et ralenti d'un monde
(`frame.pause`, `frame.step`) ; couper un système ou un module (`system.disable`, `module.disable`) ;
réglages (`setting.*`) ; lecture des événements (`world.event.list`, `world.event.read`) ;
commutateurs (`component.enable`) ; empreinte de l'état (`world.get_fingerprint`) ; rejeu depuis un
pas (`frame.resim.run`) ; dessin de débogage (catégories `debug.draw.physics_*` du module `debug`) ;
rejeu d'une partie (`replay`, module `debug`) ; vérification de la cuisson (commandes `cook.*` de la
spec 018).

Toute écriture qui change un corps simulé est **datée** (DEC-330, Q-11) : elle porte un pas visé
(`target_tick`) et passe par la frontière du pas comme une action de jeu (`007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §3.16).
Une commande non datée sur un corps dynamique est refusée (`physics.write_not_dated`). Une écriture
de `Placement` par un autre système, sans action datée, est défaite : `physics.intake` la voit, la compte
(`physics.write_not_dated`, journal), et `physics.collect` réécrit au même pas la pose du moteur
physique (§3.4.4). **Exception : un monde `view`** (éditeur à l'arrêt, aperçu). Il n'a ni actions de jeu
ni rejeu (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.15) : une édition y est une édition du document de scène, annulable par la
scène (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`), et `physics.intake` l'applique comme une téléportation.

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Événements émis |
|---------------------|-----------|----------|-------|:---:|-----------------|
| `physics.status` | `world?` | moteur (Jolt) et version du dépôt partagé, niveau de déterminisme, corps (fixes, cinématiques, dynamiques, actifs), îlots, contacts, régions, capacités et leur usage, coût du dernier pas par étage, quota de la famille | aucun | non | — |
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
| `physics.query.status` | — | requêtes servies, reportées, budget non prédit, fenêtre | aucun | non | — |
| `physics.contact.list` | `body?`, `island?` | paires en contact (ensemble trié de la photo) | aucun | non | — |
| `physics.island.list` | `region?` | îlots : corps, éveillé, sous-pas accordés, coût | aucun | non | — |
| `physics.region.list` | — | régions : origine `f64`, rayon, corps, cellules | aucun | non | — |
| `physics.region.set` | `region`, `origin`, `target_tick` | — | replace l'origine d'une région au pas visé | non | `physics.region_rebased` |
| `physics.constraint.create` | type (fixe, point, charnière, glissière, distance, cône, rotule à limites, six axes), corps, repères, limites, moteurs, seuils de rupture, plasticité, `target_tick?` | identifiant | crée une liaison | non | — |
| `physics.constraint.get`, `physics.constraint.list`, `physics.constraint.set`, `physics.constraint.destroy` | identifiant, champs | — | lit ou change une liaison | `destroy` : **oui** | `physics.constraint_broken` (par le pas) |
| `physics.ragdoll.create`, `physics.ragdoll.destroy` | `entity`, asset de poupée, `target_tick?` | — | crée ou retire la poupée | `destroy` : **oui** | — |
| `physics.ragdoll.get`, `physics.ragdoll.list`, `physics.ragdoll.set` | `entity`, `mode` (`animated`, `driven`, `limp`), poids par corps ou sous un os, raideurs, `target_tick` | — | pilote la poupée | non | — |
| `physics.character.create`, `physics.character.destroy` | `entity`, `kind` (`fast`, `simulated`), réglages | — | crée ou retire un personnage | `destroy` : **oui** | — |
| `physics.character.get`, `physics.character.list`, `physics.character.set` | `entity` ; pour `set`, un au choix : `steer`, `force` (ajout ou retrait), `hold` (contrainte du jeu, ajout ou retrait), `limits`, `position`, `velocity` ; `target_tick` | état par pas : position, vitesse, contact au sol, porteur, immersion, forces, contraintes, limites de capsule | écrit une action datée | non | — |
| `physics.heightfield.set` | `cell`, rectangle, hauteurs, matériaux, `target_tick` | — | met à jour la collision d'un terrain en place et réveille les corps posés (EX-11) | non | — |
| `physics.state.export` | `world?`, chemin | fichier d'état pour le débogage | écrit un fichier hors de la frame | non | — |
| `physics.resim.status` | — | rafales, îlots rejoués, corps suivis, contacts entre rejoués et suivis, coût | aucun | non | — |
| `vehicle.create`, `vehicle.destroy`, `vehicle.get`, `vehicle.list`, `vehicle.set` | `entity`, réglages, commande (`throttle`, `brake`, `steer`, `gear`), `target_tick` | état : régime, rapport, roues | module `vehicle` | `destroy` : **oui** | — |
| `destruction.damage.add`, `destruction.status` | `body`, point, impulsion, graine, `target_tick` | état du graphe de soutien, morceaux libres, budget | module `destruction` | non | `destruction.fractured` |
| `physics.soft.create` | `entity`, asset de corps mou cuit (ou sommets, coins, masses ; masse nulle = sommet tenu), `scale?`, `friction?`, `restitution?`, `gravity_scale?`, `damping?`, `stretch?`, `bend?`, `pressure?`, `profile?`, `target_tick` | `BodyKey` | crée un tissu, une corde ou un volume de la bibliothèque (mot `SOFT`, §3.17) | non | `entity.*` de l'ECS |
| `physics.soft.destroy` | `body` ou `entity`, `target_tick` | — | retire le corps mou ; émet les fins de ses paires | **oui** (essai à blanc, annulable) | événements de fin |
| `physics.soft.get`, `physics.soft.list` | `body?` ; filtre : `region`, `awake`, page | sommets, coins, bornes, pression tenue, réglages, état de sommeil | aucun | non | — |
| `physics.soft.set` | `body`, au choix : `pins` (sommets tenus, ajout ou retrait), `stretch`, `bend`, `pressure`, `damping`, `friction`, `reset` (retour à la forme de repos), `target_tick` | — | change un corps mou au pas visé (D-17) | non | `physics.body_woken` le cas échéant |
| `physics.field.create` | `entity?`, `volume`, pose `f64`, atténuation et rayons, `direction`, `action`, grandeur, `filter?`, `duration` (`once`, `steps`, `persistent`), `seed?`, `target_tick` | identifiant de champ | crée un champ physique (§3.16.1) | non | — |
| `physics.field.destroy` | identifiant, `target_tick` | — | arrête le champ | **oui** (annulable) | — |
| `physics.field.get`, `physics.field.list`, `physics.field.set` | identifiant, champs | état : corps touchés au dernier pas, coût | lit ou change un champ, daté | non | — |
| `physics.field.sample` | point `f64`, `action?` | valeur de chaque champ vivant en ce point, et leur somme (« pourquoi ce corps a bougé ? ») | aucun | non | — |
| `physics.cache.record.start` | nom, choix des corps (`entities`, `region`, `volume`, `profile`), `soft_vertices?` | identifiant d'enregistrement | ouvre l'enregistrement (§3.16.2) | non | — |
| `physics.cache.record.stop` | identifiant | asset `physics_cache` (cuit en fond) | ferme et cuit | non | `physics.cache_cooked` |
| `physics.cache.list`, `physics.cache.get` | `asset?` | durée, corps, octets, erreur maximale, cadence | aucun | non | — |
| `physics.cache.play` | `entity`, asset, `mode` (`visual`, `kinematic`), `start?`, `speed?`, `target_tick` | — | lance la lecture | non | — |
| `physics.cache.seek`, `physics.cache.stop` | `entity`, instant (pour `seek`) | — | saute à un instant, ou arrête | non | — |
| `physics.cache.delete` | asset | — | efface un asset de cache | **oui** (essai à blanc) | — |

Couper la physique sans arrêter le monde (EX-17) : `module.disable physics` (le module entier) ou
`system.disable physics.solve` (le pas du moteur seul), commandes de P1. Rejouer depuis un pas :
`frame.resim.run`. Empreinte : `world.get_fingerprint { by_component }`, qui couvre l'empreinte du
moteur physique rangée dans le composant `RegionDigest` (§3.12.6).

Codes d'erreur (domaine `physics`) : `physics.disabled` (requête refusée, physique coupée),
`physics.body_unknown`, `physics.write_not_dated`,
`physics.capacity_exceeded`, `physics.uncooked_shape`, `physics.profile_unknown`,
`physics.material_unknown`, `physics.region_out_of_range`, `physics.backend_refused`,
`physics.layout_mismatch`, `physics.body_refused`, `physics.body_diverged`, `physics.query_invalid`,
`physics.query_too_old`, `physics.query_budget_exceeded` (non prédit seulement), `physics.field_needs_destruction`,
`physics.field_capacity_exceeded`, `physics.cache_unknown`, `physics.soft_invalid`. Aucun de ces codes n'est aussi un événement. Rien n'est accessible par la seule interface
graphique.

### Réglages

Règle : `docs/regles/10-tout-reglable.md`. Le budget de la physique n'est **pas** redéclaré : c'est
`frame.family.physics_solve.budget_permille` de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.16 point 9, dont ce module donne le
défaut. La fenêtre de rejeu est celle de P1 (`ecs.rollback.*`, `frame.resim.*`). Les réglages
marqués `simulation` changent le résultat : au rejeu, leur valeur vient du relevé (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`).

| Réglage | Type | Défaut, et d'où il vient | Bornes | Unité | Portée | Prise d'effet | Valeur par niveau de rendu |
|---------|------|--------------------------|--------|-------|--------|:---:|----------------------------|
| `frame.family.physics_solve.budget_permille` (déclaré par P1, défaut donné ici) | entier | 300 ‰ du pas (2,5 ms à 120 Hz) ; règle : quelques millisecondes, à mesurer `prep-physique-moteurs` | 10 à 1 000 | ‰ | projet, plateforme | immédiat | — |
| `physics.gravity_mps2` | `Vec3` | (0 ; −9,80665 ; 0) ; constante physique (gravité normale), axe haut +Y (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`) | module ≤ 1 000 | m/s² | projet, scène | immédiat, `simulation` | — |
| `physics.solver.substeps` | entier | 1 (DEC-176, T-PHY-2) ; le `SubSteps(n)` de P1 | 1 à 16 | sous-pas | projet, scène | immédiat, `simulation` | — |
| `physics.island.extra_substeps_max` | entier | 3 (jusqu'à quatre sous-pas) ; à mesurer `prep-physique-solveur` | 0 à 15 | sous-pas | projet | immédiat, `simulation` | — |
| `physics.island.hard_rule` | énumération | `ratio_or_chain` : îlot difficile si rapport de masse > `physics.island.mass_ratio_hard` ou chaîne de liaisons | `never`, `ratio_or_chain`, `always` | — | projet | immédiat, `simulation` | — |
| `physics.island.mass_ratio_hard` | réel | 10 ; à mesurer `prep-physique-solveur` | 1 à 10⁶ | rapport | projet | immédiat, `simulation` | — |
| `physics.solver.velocity_iterations` | entier | défaut de Jolt (10, en-tête des réglages) ; à mesurer | 1 à 64 | itérations | projet, scène | immédiat, `simulation` | — |
| `physics.solver.position_iterations` | entier | défaut de Jolt (2) ; à mesurer | 0 à 64 | itérations | projet, scène | immédiat, `simulation` | — |
| `physics.degrade.order` | liste | `extra_substeps, ccd_far, ragdoll_far, iterations` ; règle : on retire d'abord ce qui ne touche pas le joueur | permutation de ces quatre | — | projet | immédiat, `simulation` | — |
| `physics.sleep.velocity_mps` | réel | 0,03 ; défaut du code de Jolt ; à mesurer `prep-physique-sommeil` | 0 à 10 | m/s | projet, matériau, corps | immédiat, `simulation` | — |
| `physics.sleep.time_s` | réel | 0,5 ; défaut du code de Jolt | 0,05 à 60 | s | projet, matériau, corps | immédiat, `simulation` | — |
| `physics.sleep.free_body_never` | booléen | vrai : un corps sans aucun contact ne dort pas sous gravité (EX-33) ; règle | — | — | projet | immédiat, `simulation` | — |
| `physics.ccd.auto_fraction` | réel | 0,75 du rayon intérieur par pas ; défaut du code de Jolt | 0,05 à 10 | fraction | projet, corps | immédiat, `simulation` | — |
| `physics.ccd.max_penetration_fraction` | réel | 0,25 ; défaut du code de Jolt | 0 à 1 | fraction | projet, corps | immédiat, `simulation` | — |
| `physics.ccd.auto_upgrade` | booléen | vrai : un corps dynamique qui dépasse `auto_fraction` passe en balayage linéaire pour le pas ; règle | — | — | projet, corps | immédiat, `simulation` | — |
| `physics.sensor_sweep.enable` | booléen | vrai (DEC-330) | — | — | projet | immédiat, `simulation` | — |
| `physics.sensor_sweep.min_m` | réel ou `auto` | `auto` : moitié de la plus petite épaisseur des capteurs chargés ; règle lue sur le contenu | 0 à 100 | m | projet | immédiat, `simulation` | — |
| `physics.region.max_ulp_m` | réel | 0,0005 ; règle : pas du `f32` au bord de la région ≤ 0,5 mm, d'où un rayon de 4 096 m (Jolt annonce 5 km) ; à mesurer `prep-physique-cellules` | 10⁻⁶ à 0,01 | m | projet | rechargement | — |
| `physics.region.radius_m` | réel ou `auto` | `auto` : déduit de `max_ulp_m` | 64 à 65 536 | m | projet | rechargement | — |
| `physics.region.merge_margin_m` | réel | 64 ; règle : plus grand objet dynamique attendu (10 m) fois une marge ; à mesurer | 0 à 4 096 | m | projet | immédiat, `simulation` | — |
| `physics.capacity.bodies` | entier ou `auto` | `auto` : corps du contenu chargé × (1 + `capacity.margin`) | 1 à 2²³ | corps | projet, plateforme | service (lot de service) | — |
| `physics.capacity.pairs`, `physics.capacity.contacts` | entier ou `auto` | `auto` : corps × rapport mesuré au banc ; à mesurer | 1 à 2³¹ | paires, contacts | projet, plateforme | service | — |
| `physics.capacity.margin` | réel | 0,25 ; règle écrite, à mesurer | 0 à 4 | fraction | projet | service | — |
| `frame.family.physics_queries.budget_permille` (déclaré par P1, défaut donné ici) | entier | 100 ‰ du pas ; règle : le défaut commun d'une famille de P1 (`FAMILY_BUDGET_DEFAULT_PERMILLE`, `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/010-reglages.md` A20.197) ; traduit en requêtes par le régulateur de P1 (famille non prédite : quota mesuré sur la machine, permis) | 0 à 1 000 | ‰ | projet, plateforme | immédiat | — |
| `physics.filter.profiles_max` | entier | 256 ; règle : la table des réponses fait 16 Kio et tient dans un cache de premier niveau | 16 à 4 096 | profils | projet | service | — |
| `physics.solver_state.max_bytes` | entier | règle : l'état interne du moteur pour la capacité de corps actifs de la région, mesuré par `prep-physique-retour` ; il compte dans la borne de la photo du monde, `ecs.rollback.max_bytes` (DEC-345 : un seul historique, celui du monde) | 0 à 2⁴⁰ | octets | projet, plateforme | rechargement | — |
| `physics.events.capacity_per_step` | entier ou `auto` | `auto` : `capacity.contacts` / 4 ; à mesurer `prep-physique-evenements` | 16 à 2²⁴ | événements | projet | service | — |
| `physics.events.persist_default` | booléen | faux (DEC-334) | — | — | projet, forme | immédiat | — |
| `physics.events.hit_speed_mps` | réel | 1 ; seuil de vitesse d'approche pour un événement de choc. Règle : 1 m/s est la vitesse d'une chute de 5 cm (v²/2g) et plus de 12 fois ce que la gravité ajoute en un pas à 120 Hz (0,082 m/s) ; un corps posé n'en produit donc jamais. À mesurer | 0 à 1 000 | m/s | projet, forme | immédiat | — |
| `physics.resim.position_m` | réel | 0,01 ; valeur d'attente, à mesurer `prep-physique-retour` (à nous) | 0 à 100 | m | projet, corps | immédiat | — |
| `physics.resim.rotation_rad` | réel | 0,02 ; valeur d'attente, à mesurer | 0 à π | rad | projet, corps | immédiat | — |
| `physics.resim.velocity_mps` | réel | 0,05 ; valeur d'attente, à mesurer ; **actif** (EX-30) | 0 à 100 | m/s | projet, corps | immédiat | — |
| `physics.resim.angular_velocity_rads` | réel | 0,05 ; valeur d'attente, à mesurer ; actif | 0 à 100 | rad/s | projet, corps | immédiat | — |
| `physics.resim.sleep_mismatch` | booléen | vrai | — | — | projet, corps | immédiat | — |
| `physics.resim.budget_permille` | entier | 500 ‰ du pas pour une rafale de rejeu par îlot ; règle : la rafale tient dans l'image (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.15) ; à mesurer | 10 à 4 000 | ‰ | projet, plateforme | immédiat | — |
| `physics.character.max_slope_deg` | réel | 50 ; défaut de Jolt ; à mesurer | 0 à 89 | ° | projet, personnage | immédiat, `simulation` | — |
| `physics.character.step_height_m` | réel | 0,4 ; défaut de Jolt | 0 à 5 | m | projet, personnage | immédiat, `simulation` | — |
| `physics.character.skin_m` | réel | 0,02 ; défaut de Jolt (marge) | 0,001 à 0,2 | m | projet, personnage | immédiat, `simulation` | — |
| `physics.character.max_iterations` | entier | 5 ; défaut de Jolt (itérations de collision) ; nombre fixe : prédit | 1 à 16 | itérations | projet | immédiat, `simulation` | — |
| `physics.character.ground_hold_m` | réel | 0,4 ; règle : égal à `step_height_m`, une marche qui se monte se descend sans quitter le sol | 0 à 5 | m | projet, personnage | immédiat, `simulation` | — |
| `physics.character.free_grip` | réel | 0 ; règle : sans sol ni fluide, rien ne pousse le personnage, l'intention ne change pas la vitesse ; un jeu l'augmente pour diriger en l'air | 0 à 1 | rapport | projet, personnage | immédiat, `simulation` | — |
| `physics.character.push_impulse_max_ns` | réel | 100 ; défaut de Jolt (force maximale 100 N) × 1 s, à mesurer | 0 à 10⁶ | N·s | projet, personnage | immédiat, `simulation` | — |
| `frame.family.physics_characters.budget_permille` (déclaré par P1, défaut donné ici) | entier | 100 ‰ ; règle : défaut commun d'une famille de P1 (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/010-reglages.md` A20.197). Famille prédite : quota fixe ou relevé par l'autorité. Unité : une itération de personnage. **Dépassement** : chaque personnage garde son itération de base (déplacement, sol) ; les itérations en plus, les marches et les plates-formes se coupent d'abord loin du joueur, dans l'ordre trié des distances ; le personnage du joueur garde toujours toutes les siennes (§3.13.3) | 10 à 1 000 | ‰ | projet, plateforme | immédiat | — |
| `physics.ragdoll.max_active` | entier ou `auto` | `auto` : le nombre de ragdolls pilotés que tient la marge de capacité de la région, `physics.capacity.bodies` × `physics.capacity.margin` (règle : un ragdoll ne prend jamais la place du contenu chargé) | 0 à 4 096 | ragdolls | projet, plateforme | immédiat | une valeur par niveau |
| `physics.ragdoll.near_distance_m` | réel | 20 ; règle : au-delà, un pas de retard (1/120 s) d'un membre à 2 m/s (1,7 cm) couvre moins d'un pixel d'une image de 1 920 pixels de large à 90° de champ (1 pixel ≈ 0,8 mrad, soit 1,6 cm à 20 m) ; DEC-335 : aucun retard en deçà. À mesurer | 0 à 10⁴ | m | projet | immédiat | une valeur par niveau |
| `physics.ragdoll.far_lag_steps` | entier | 1 (DEC-335 : une image au loin) | 0 à 4 | pas | projet | immédiat | — |
| `physics.cook.face_tables_default` | booléen | faux : tables de face d'origine sur demande seulement (Q-22) | — | — | projet | rechargement | — |
| `physics.soft.substeps` | entier | 5 ; défaut de la bibliothèque (sous-pas d'un corps mou par pas) ; réglable après D-17 ; à mesurer `prep-physique-moteurs` | 1 à 32 | sous-pas | projet, scène | immédiat, `simulation` | — |
| `physics.soft.vertex_radius_m` | réel | 0,01 ; défaut de la bibliothèque : un centimètre d'épaisseur, un tissu posé reste sur la surface | 0,001 à 0,1 | m | projet, corps | immédiat, `simulation` | — |
| `physics.soft.max_swell` | réel | 0,1 ; défaut de la bibliothèque : la peau d'un volume ne gonfle pas au-delà d'un dixième de son volume de repos | 0,01 à 1 | fraction | projet, corps | immédiat, `simulation` | — |
| `physics.soft.reset_distance_m` | réel | 3 ; défaut de la bibliothèque : un corps mou déplacé plus loin d'un coup repart dans sa forme de repos | 0,1 à 1 000 | m | projet, corps | immédiat, `simulation` | — |
| `physics.capacity.soft_vertices` | entier ou `auto` | `auto` : sommets des corps mous du contenu chargé × (1 + `capacity.margin`) | 0 à 2²⁴ | sommets | projet, plateforme | service | — |
| `physics.field.max_active` | entier | 64 ; règle : 64 champs de 64 octets font 4 Kio, sous le bloc de constantes minimal garanti par Vulkan (16 Kio) ; un champ de plus est refusé (`physics.field_capacity_exceeded`) | 1 à 256 | champs | projet, plateforme | service | — |
| `physics.field.wake_delta_mps` | réel | règle : le seuil de sommeil, `physics.sleep.velocity_mps` (0,03) ; une action qui change la vitesse moins que ce seuil laisserait le corps se rendormir, elle ne le réveille pas | 0 à 10 | m/s | projet | immédiat, `simulation` | — |
| `physics.cache.max_error_m` | réel | règle : le seuil du codec de l'animation, `anim.codec.max_error_m` (même codec, même erreur visible) | 10⁻⁵ à 0,1 | m | projet, cache | rechargement (cuisson) | — |
| `physics.cache.raw_max_bytes` | entier ou `auto` | `auto` : un seizième de la mémoire lue au démarrage ; règle : l'enregistrement ne prend jamais la place du jeu ; au plafond, il se ferme et le dit | 2²⁰ à 2⁴⁰ | octets | projet, plateforme | immédiat | — |
| `physics.cache.play_mode_default` | énumération | `visual` ; règle : un cache se lit sans physique sauf demande | `visual`, `kinematic` | — | projet | immédiat | — |
| `debug.draw.physics_fields` (catégorie du module `debug`, même règle que la ligne suivante) | booléen | faux | — | — | utilisateur | immédiat | — |
| `debug.draw.physics_shapes`, `debug.draw.physics_contacts`, `debug.draw.physics_islands`, `debug.draw.physics_sleep`, `debug.draw.physics_bounds`, `debug.draw.physics_index`, `debug.draw.physics_ccd`, `debug.draw.physics_sensors`, `debug.draw.physics_regions`, `debug.draw.physics_joints` (catégories `debug.draw.<catégorie>.enabled` du module `debug`, règle de P1 : `001-socle-du-moteur-et-reglages/169-…`, famille `debug.*`) | booléen | faux (règle de P1 : catégories éteintes par défaut ; jamais `simulation`) | — | — | utilisateur | immédiat | — |
| `vehicle.sleep_idle_s` | réel | règle : la durée de sommeil du projet, `physics.sleep.time_s` (un véhicule arrêté dort comme tout corps) | 0 à 600 | s | projet | immédiat, `simulation` | — |
| `frame.family.destruction_fracture.budget_permille` (déclaré par P1, défaut donné ici) | entier | 100 ‰ ; règle : défaut commun d'une famille de P1 (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/010-reglages.md` A20.197) ; famille prédite : quota relevé par l'autorité, rejoué (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.16 point 9) ; une cassure de plus attend le pas suivant | 0 à 1 000 | ‰ | projet, plateforme | immédiat | — |
| `destruction.debris_bodies_max` | entier ou `auto` | `auto` : la marge de capacité de la région, `physics.capacity.bodies` × `physics.capacity.margin`, moins les ragdolls pilotés ; au-delà, éclats en effets GPU (T-EFX-19) ; règle | 0 à 10⁵ | corps | projet, plateforme | immédiat | une valeur par niveau |

Constantes gardées en dur, et pourquoi chacune ne peut pas être un réglage :

| Constante | Valeur | Raison |
|-----------|--------|--------|
| `CHANNELS` | 64 | largeur d'un masque de canaux (EX-8) : invariant de structure du mot de filtre |
| `MATERIAL_ID_BITS` | 16 | largeur de l'identifiant de matériau dans les données cuites (DEC-334) : format |
| `MATERIAL_HOLE` | 0xFFFF | identifiant réservé du trou de terrain, lu par le test unique de trou (spec terrain EX-63) : format |
| `PHYSICS_STATE_FORMAT` | version | version du format de l'état exporté par `physics.state.export` : format |
| `GRAVITY_STANDARD` | 9,80665 m/s² | constante physique, défaut du réglage de gravité |
| `QUERY_IGNORE_MAX` | 8 | corps d'une liste d'ignorance par requête : largeur d'une colonne du lot de requêtes (format) ; une liste plus longue passe par le post-filtre |
| `CHARACTER_FORCES_MAX`, `CHARACTER_CONSTRAINTS_MAX` | 4, 4 | forces et contraintes du jeu d'un personnage (§3.13.2) : taille fixe de `CharacterState`, composant prédit `Copy` (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` : un type prédit est `Copy`, dense). Règle : l'état tient alors sous `CHARACTER_STATE_MAX_BYTES` ; un jeu qui veut plus somme ses forces dans son propre système |
| `RAGDOLL_PARTS_MAX` | 8 | parties d'un ragdoll qui choisissent chacune un profil de pilotage (§3.14.2) : jambes, tronc, bras, tête font 6 ; 8 laisse deux parties au projet et tient en un mot de 64 bits d'indices `u8` |
| `CHARACTER_STATE_MAX_BYTES` | 384 | plafond de `size_of::<CharacterState>()` : six lignes de cache ; l'état de 10⁴ personnages tient en 3,8 Mio par copie de la photo ; vérifié à la compilation (`character_state_size_capped`, §3.13.2) |
| `BODY_KEY_REGION_BITS`, `BODY_KEY_INDEX_BITS`, `BODY_KEY_GENERATION_BITS` | 8, 24, 32 | découpage de `BodyKey` sur 64 bits : 256 régions, 2²⁴ corps par région (au-delà du plafond de Jolt, 2²³), génération qui retarde le réemploi ; invariant de format |

### Dans l'éditeur

| Ce que le système montre | Forme | Crate où ce code vit | Lot qui le livre | Commandes appelées |
|--------------------------|-------|----------------------|------------------|--------------------|
| corps d'une entité : type, masse, vitesses, sommeil, région, îlot | lignes d'inspecteur | `t3dd_editor_tools` (`src/physics/`) | `physique-editeur` | `physics.body.get`, `physics.body.set` |
| formes, matériau et profil de chaque forme | lignes d'inspecteur | idem | idem | `physics.shape.list`, `physics.shape.set` |
| dessin de débogage : formes, contacts, îlots, sommeil, bornes, index, régions, capteurs | outil de la vue 3D | idem, dessin commun de P3 | idem | `setting.set debug.draw.physics_*` |
| table des matériaux, exceptions par paire, « pourquoi ce frottement ? » | panneau | idem | idem | `physics.material.*`, `physics.material_pair.*`, `physics.material.get_combined` |
| canaux et profils, « pourquoi ces deux formes se heurtent ? » | panneau | idem | idem | `physics.channel.*`, `physics.profile.*`, `physics.filter.check` |
| pause, pas à pas | boutons | éditeur (P3) | — (existe) | `frame.pause`, `frame.step` |
| outil de requête (rayon sous le pointeur, résultat structuré) | outil de la vue 3D | `t3dd_editor_tools` | `physique-editeur` | `physics.query.run` |
| état et coût par îlot, rafales de rejeu | vue de diagnostic | idem | idem | `physics.status`, `physics.island.list`, `physics.resim.status` |
| événements du pas | vue de diagnostic | idem | idem | `world.event.read` |
| champs : volume, action, corps touchés ; valeur en un point | outil de la vue 3D, lignes d'inspecteur | idem | idem | `physics.field.*`, `setting.set debug.draw.physics_fields` |
| corps mous : sommets tenus, réglages | lignes d'inspecteur | idem | idem | `physics.soft.get`, `physics.soft.set` |
| caches : enregistrer, arrêter, lire, sauter | panneau | idem | idem | `physics.cache.*` |

Les champs se dessinent par les composants communs de l'interface (DEC-265). Le panneau n'appelle que
des commandes de la table ci-dessus. L'éditeur d'asset de ragdoll (corps, liaisons, profils) est au
design de l'éditeur complet (P8), sur les mêmes commandes.

## 10. Stack et dépendances

**La physique** est la **bibliothèque Trillion3D-Physics** (`../Trillion3D-Physics`, MIT), le module
Jolt partagé avec le moteur web (DEC-296, DEC-346). Seul un moteur qui tourne déjà sur PC, consoles,
mobiles et web entre au choix (DEC-346). Le banc
`prep-physique-moteurs` **donne les chiffres** de la bibliothèque dans notre moteur ; il ne choisit pas (DEC-175 lu sous DEC-296 et DEC-346).

| Besoin du moteur (et le chantier) | La bibliothèque aujourd'hui | Ce qui manque (demande, partie 018 §13.3) |
|-----------------------------------|-----------------------------|-------------------------------------------|
| plusieurs régions, chacune son origine (DEC-350) | un seul monde par processus | D-1 |
| tâches et allocateur fournis par l'application (D2, D4) | sa propre réserve de fils | D-2 |
| aucun index fixe séparé d'un index mobile (US 7,940,265) | deux couches de phase large | D-3 |
| requêtes en lots, en parallèle, tous les contacts, pas passé | rayons et balayages par lots en série ; recouvrements un par un | D-4 |
| sauvegarde filtrée par îlot, contacts compris | corps listés, sans contacts | D-5 |
| déterminisme entre architectures (DEC-298) | option de Jolt éteinte ; fonctions de la plateforme ; gel selon la vue | D-6 |
| champs complets des contacts, contact continu, choc | sorte, deux corps, impulsion, point | D-7 |
| table de matériaux (DEC-334) | moyenne des deux corps | D-8 |
| ajout par lots, sous-pas réglables, pas par îlot, ordre des poses | ajout un par un, un pas de collision | D-9, D-10, D-11 |
| sommeil en m/s et en s, par corps | réglages globaux de Jolt | D-12 |
| plasticité, liaisons manquantes | rupture seulement | D-13 |
| N personnages, aperçu, champs du sol, axes bloqués | un personnage | D-14 |
| gravats sous les roues, squelette réduit | — | D-15 |
| champs physiques appliqués par lot dans le pas (§3.16.1) | impulsions une par une | D-16 |
| corps mous changés en vie, sous-pas réglables (§3.17) | réglages fixés à la création, sous-pas constants | D-17 |
| parité avec le moteur web | même bibliothèque | — |
| langage | C et C++ : crate-frontière | — |

| Dépendance | Version | Options activées | Licence | Licences tirées par sa chaîne | Verdict |
|------------|---------|------------------|---------|-------------------------------|---------|
| Trillion3D-Physics, et Jolt Physics qu'elle épingle | la version qu'épingle ce dépôt (5.6.1 en développement à la lecture ; 5.7.0 publiée le 2026-11-14) | déterminisme entre plateformes quand `math.deterministic` est vrai (D-6) ; `f32` ; sans RTTI ni exceptions, comme le web | MIT (les deux dépôts ; l'avis de Jolt voyage avec toute construction) | aucune crate ; outils de construction C++ (`cc`, `cmake` côté Rust : licences à contrôler par `cargo deny` au lot du pont) | admise |
| `joltc-sys`, `rolt` | 0.3.1 (Jolt 5.0) | — | — | — | **refusées** (T-NON-15) |

Aucune autre dépendance tierce. Le moteur Rust n'écrit ni index, ni événements, ni solveur, ni
personnage, ni poupée, ni véhicule : seulement la couche ECS, sur `t3dd_math`.

### Frontières non Rust

| Crate-frontière demandée | Bibliothèque enveloppée | Recherche sur le web d'une solution sans `unsafe` (sources, date) | Pourquoi aucune piste trouvée ne convient | Appels enveloppés |
|--------------------------|-------------------------|---------------------------------------------------------------------|--------------------------------------------|-------------------|
| `t3dd_physics_backend` | la bibliothèque statique `trillion3dPhysics` et, sous l'option `cook`, `joltCook`, par leur interface C plate (DEC-296) | recherche du 2026-12-18 : moteurs de physique en Rust sûr ; ponts Rust de Jolt (crates.io : `oxijolt`, `orrin-jolt`, `joltc-sys`) | DEC-296 impose le module Jolt partagé avec le web ; un moteur en Rust sûr ne le remplace pas. Tout pont vers une bibliothèque C++ a un `-sys` à `unsafe` : l'`unsafe` reste dans cette seule crate. Les ponts publics ne lient pas le dépôt partagé ni ses ajouts : on écrit le nôtre | les fonctions `jolt_*` de l'interface C : monde, tampons, pas, requêtes, personnage, poupées, véhicules, corps mous, flottaison, passation d'état, réglages vivants, empreinte de la disposition des mots ; la cuisson native |

Ce qui rend Jolt digne de confiance : jeux livrés (dépôt de Jolt), tests continus sur quatorze
configurations, notre banc de déterminisme. Cette ligne n'entre dans
`tools/frontieres-autorisees.txt` que par l'agent qui conduit, après son dossier (DEC-086).

## 11. Alternatives rejetées

| Alternative | Pourquoi elle était envisageable | Pourquoi elle est rejetée |
|-------------|----------------------------------|---------------------------|
| Une interface à nous (`SolverBackend`) et un moteur d'essai en Rust | tester nos couches sans C++ | un second moteur doublerait la bibliothèque ; les tests tournent sur la bibliothèque, qui se construit en natif (§3.3) |
| Un autre moteur que Jolt | Rust sûr | DEC-296 et DEC-346 : le module Jolt partagé avec le web, sur toutes nos plateformes |
| Deux couches de phase large, fixe et mobile (ce que fait la bibliothèque aujourd'hui) | conseil de Jolt ; arbre fixe jamais reconstruit | revendications 16 et 18 de US 7,940,265 (actif jusqu'au 2028-06-18) : une seule couche (D-3, §3.8.2) |
| Un index à nous à côté de celui de Jolt (la lettre de DEC-334) | instantanés lus pendant le pas | deux index à payer en mémoire et en mise à jour ; demande du mainteneur du 2026-12-18 ; écart §13.1 |
| Pas variable pour l'éditeur | habituel | Q-1 tranchée (DEC-116, DEC-176) ; un seul pas, rejeu exact |
| Interpolation propre à la physique | simple à brancher | doublon : `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.9 interpole tout `GlobalPlacement` |
| Une seule copie par corps, lue dans la bibliothèque | moins de mémoire | DEC-330 : deux copies légères ; une seule copie mettrait l'ECS sous le pas de la bibliothèque |
| Deux copies complètes | modèle connu | PHY-R6 : mémoire doublée, coût par propriété |
| Une grille pour toutes les requêtes | mise à jour en O(1) | perd sur les rayons et les tailles variées ; la grille sert seulement la perception des foules, en P6 |
| Rappels de contact ouverts au jeu pendant le pas | interface de Jolt | DEC-334 : course, ordre variable, coût ; la bibliothèque rejoue ses relevés triés après le pas |
| Table N × N des paires de matériaux | précise | coût au carré du nombre de matériaux ; exceptions creuses seulement |
| Frottement statique et dynamique séparés | plus de réglages | DEC-334 : un seul coefficient, comme Jolt |
| Mode double précision du solveur partout | un seul monde | DEC-330 (DEC-176 prime sur DEC-298 (2)) ; vitesses et phase large restent en simple précision chez Jolt |
| Rejeu du monde entier | simple avec la sauvegarde de Jolt | DEC-330 : rejeu par îlot dès P5 |
| Un contrôleur de personnage écrit en Rust sur des lots de balayages | DEC-176 lu à la lettre | il doublerait celui de la bibliothèque, que le web emploie déjà ; DEC-362 |
| Trois systèmes de mouvement | couvrent tous les cas | PHY-R18, PHY-R32 ; DEC-296 : deux |
| Physique de jeu sur GPU | débit | DEC-174 : jeu identique pour tous, lecture GPU trop lente ; brevet US 10,614,541 |
| AVBD pour les corps rigides | stable à tout pas | brevet US 12,412,328 (T-NON-14) |
| Des véhicules à nous par la porte des requêtes | identiques sur tout moteur | doublerait ceux de la bibliothèque ; la contrainte de véhicule de Jolt est résolue à chaque pas de collision (DEC-345) |
| Un fil dédié à la physique | modèle ancien | D2 ; brief de P5 |
| Correction des liaisons des ragdolls après le calcul (« projection ») | promesse initiale | retirée par le mainteneur (DEC-345, DEC-346, DEC-264) : des sous-pas par îlot la remplacent |

## 12. Plan de tests et de mesures

[018-physique-tests-ecarts-et-lots.md](018-physique-tests-ecarts-et-lots.md)

## 13. Écarts, risques, questions ouvertes

[018-physique-tests-ecarts-et-lots.md](018-physique-tests-ecarts-et-lots.md)

## 14. Découpage en lots

[018-physique-tests-ecarts-et-lots.md](018-physique-tests-ecarts-et-lots.md)

## 15. Précisions après validation

[018-physique-tests-ecarts-et-lots.md](018-physique-tests-ecarts-et-lots.md)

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
| **Collision au clic** | montrer les formes que rencontre le regard ou le joueur | à la demande | personne | oui | tout | spec 027 (issue 331) |

### Projet, départ et fenêtre du jeu

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Gravité de la scène** `physics.gravity_mps2` | choisir la gravité, ou celle du projet | celle du projet | scène, projet | oui | tout | spec 027 (issue 338) |
| **Fluide par défaut** | choisir le frottement de l'air et la vitesse de chute | air | projet, scène | oui | tout | spec 027 (issue 338) |
| **Réaction aux chocs** | choisir le code appelé après un choc | aucun | scène | oui | tout | spec 027 (issue 338) |
| **Physique propre à une scène** | choisir le moteur physique d'une scène | celui du projet | projet, scène | oui | tout | spec 027 (issue 338) |

### Textures et matières

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Masque de matière physique** | montrer les zones de matière physique | non | personne | oui | tout | spec 027 (issue 343) |

### Physique, collisions et tissu

**But (issue 344), à prouver par un essai** : La personne règle le monde physique du projet et ses outils. Les mêmes entrées donnent les mêmes résultats quand elle le demande.

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Gravité du projet** `physics.gravity_mps2` | choisir la gravité | −9,81 m/s² | projet | oui | tout | spec 027 (issue 344) |
| **Pas de calcul** | choisir un pas fixe, ou lié à l'image | 120 par seconde | projet | oui | tout ; DEC-176 refuse le pas lié à l'image ; DEC-116 garde « 120 par seconde » ; l'issue 344 demandait « 60 par seconde » | spec 027 (issue 344) |
| **Pas coupé en plusieurs** | permettre plusieurs calculs par image, et leur nombre | un seul calcul, plus par îlot difficile | projet | oui | tout ; DEC-176 garde « un seul calcul, plus par îlot difficile » ; l'issue 344 demandait « oui, 6 » | spec 027 (issue 344) |
| **Même résultat à chaque fois** | garder un calcul identique entre deux parties | oui, avec le même programme | projet | oui | tout ; DEC-176 garde « oui, avec le même programme » ; l'issue 344 demandait « non » | spec 027 (issue 344) |
| **Objets rapides** | empêcher un objet rapide de traverser un mur | au choix de l'objet | projet | oui | tout | spec 027 (issue 344) |
| **Précision du calcul** | choisir le nombre de passes pour positions, vitesses et liens | auto | projet | oui | tout | spec 027 (issue 344) |
| **Mise en sommeil** | choisir quand un objet immobile n'est plus calculé | auto | projet | oui | tout | spec 027 (issue 344) |
| **Distance de contact** | choisir la marge autour des formes | auto | projet | oui | tout | spec 027 (issue 344) |
| **Rebond minimal** | choisir la vitesse sous laquelle rien ne rebondit | 2 m/s | projet | oui | tout | spec 027 (issue 344) |
| **Frottement et rebond de deux matières** | choisir moyenne, minimum, produit ou maximum | moyenne | projet | oui | tout | spec 027 (issue 344) |
| **Vitesses maximales** | borner la rotation et la sortie d'un objet coincé | auto | projet | oui | tout | spec 027 (issue 344) |
| **Choc signalé** `physics.events.hit_speed_mps` | choisir la force minimale d'un choc signalé au jeu | faible | projet | oui | tout | spec 027, 020 (issue 344) |
| **Mouvement dans un plan** | bloquer un axe pour un jeu à plat | non | projet | oui | tout | spec 027 (issue 344) |
| **Objets guidés entre eux** | signaler ou non leurs contacts | oui | projet | oui | tout | spec 027 (issue 344) |
| **Stabilité des piles** | calmer les objets empilés | non | projet | oui | tout | spec 027 (issue 344) |
| **Formes partagées** | partager une forme entre objets semblables | oui | projet | oui | tout | spec 027 (issue 344) |
| **Position du choc sur la texture** | donner la place du choc dans la texture | non | projet | oui | tout | spec 027 (issue 344) |
| **Noms des surfaces** | nommer les surfaces : pierre, bois, eau | aucune | projet | oui | tout | spec 027 (issue 344) |
| **Effets par surface** | choisir son, trace et particules de chaque surface | aucun | projet | oui | tout | (issue 344) |
| **Canaux de collision** | créer des canaux et leur réponse par défaut | livrés | projet | oui | tout | spec 027 (issue 344) |
| **Ensembles de collision nommés** | créer et corriger des ensembles | livrés | projet | oui | tout | spec 027 (issue 344) |
| **Corps articulé regroupé** | compter un corps comme un groupe au-delà d'un nombre d'os | 4 | projet | oui | tout | spec 027 (issue 344) |
| **Formes de collision dessinées** | choisir plein, arêtes ou rien, au repos et en essai | plein | personne | oui | tout | spec 027 (issue 344) |
| **Liens dessinés** | choisir limites, position ou rien, au repos et en essai | limites | personne | oui | tout | spec 027 (issue 344) |
| **Corps dessiné** | choisir plein, arêtes ou rien, au repos et en essai | plein | personne | oui | tout | spec 027 (issue 344) |
| **Centre de masse montré** | montrer pour tous, pour le choix, ou aucun | aucun | personne | oui | tout | spec 027 (issue 344) |
| **Corps et liens montrés** | montrer ou cacher chaque sorte de corps et de lien | tous | personne | oui | tout | spec 027 (issue 344) |
| **Sorte d'un corps** | choisir fixe, guidé ou libre, et ce qu'il touche | libre | projet | oui | tout | spec 027 (issue 344) |
| **Essai du corps** | choisir gravité, sol, vitesse et part essayée | tout le corps | personne | oui | tout | spec 027 (issue 344) |
| **Tirer sur un corps à la souris** | choisir raideur, amortissement, distance et force | moyens | personne | oui | tout | (issue 344) |
| **Outils de casse** | choisir l'outil : coupe en blocs, briques, plans, étoile ou forme | blocs | personne | oui | tout | (issue 344) |
| **Couleur des morceaux** | montrer les morceaux par couleur | oui | personne | oui | tout | (issue 344) |
| **Panneau de casse** | choisir couleurs, ordre et favoris des outils | livrés | personne | oui | tout | (issue 344) |
| **Voisins des morceaux** | choisir la règle et la distance qui disent que deux morceaux se touchent | auto | projet | oui | tout | (issue 344) |
| **Formes simples des morceaux** | choisir l'écart, le recouvrement et la part retirée | auto | projet | oui | tout | (issue 344) |
| **Dossier des objets cassables** | choisir où va un objet cassable neuf | près de la source | personne | oui | tout | (issue 344) |
| **Scène regroupée pour la casse** | créer un groupe unique pour toute la scène | non | scène | oui | tout | (issue 344) |
| **Résolution des chocs, valeurs avancées** | choisir nombre d'essais, écartement et frottement | livrées | projet, scène | oui | tout | spec 027 (issue 344) |
| **Liens physiques, valeurs avancées** | choisir raideur, amortissement et rupture | livrées | projet, scène | oui | tout | spec 027 (issue 344) |
| **Recherche des contacts, valeurs avancées** | choisir marge, tri et formes admises | auto | projet, scène | oui | tout | spec 027 (issue 344) |
| **Objets rapides, valeurs avancées** | choisir seuils et nombre de reprises | auto | projet, scène | oui | tout | spec 027 (issue 344) |
| **Calcul de la physique en parallèle** | choisir fils, lots et pas séparé | auto | projet, plateforme | oui | tout | spec 027 (issue 344) |
| **Tri des objets physiques** | choisir l'arbre, sa mise à jour et ses bornes | auto | projet | oui | tout | spec 027 (issue 344) |
| **Objets cassés, valeurs avancées** | choisir groupes, seuils, disparition et sommeil | livrées | projet, scène | oui | tout | spec 027 (issue 344) |
| **Véhicules** | choisir suspension, roues, traction et aides au débogage | livrés | projet, scène | oui | tout | spec 027 (issue 344) |
| **Flottaison, valeurs avancées** | choisir forces, courant et freins | livrées | projet, scène | oui | tout | spec 027 (issue 344) |
| **Physique des corps animés, valeurs avancées** | choisir nœud, vitesse et transfert du monde | livrées | projet, scène | oui | tout | spec 027 (issue 344) |
| **Chair et formes molles** | choisir pas, essais et mémoire | livrées | projet, scène | oui | tout | spec 027 (issue 344) |
| **Atelier de physique par graphe** | choisir calcul, cache et contrôle | livrés | personne | oui | tout | (issue 344) |
| **Physique lissée à l'image** | choisir retard, mélange et correction | auto | projet | oui | tout | spec 027 (issue 344) |
| **Champs de force** | choisir finesse, portée et cadence | livrés | projet, scène | oui | tout | spec 027 (issue 344) |

### Terrain, eau et végétation

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Collision de l'eau** | choisir le canal et l'ensemble de collision | livrés | projet | oui | tout | spec 027 (issue 350) |
| **Flottaison** | allumer et choisir densité, frottement et portance | allumée | projet | oui | tout | spec 027 (issue 350) |

### Import et export

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Collision à l'import et à l'export** | créer une forme, une par pièce, ou aucune | une simple | personne | oui | tout | spec 027 (issue 360) |

### Débogage et mesure

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Décor de la physique enregistrée** | choisir ciel, formes et matières | livré | personne | oui | tout | (issue 364) |
| **Forme de collision par défaut** | choisir forme simple, exacte ou les deux | simple et exacte | projet | oui | tout | spec 027 (issue 364) |

## 16. Validation

> Réservé au mainteneur. Un agent ne remplit jamais ce bloc.

- Statut : VALIDÉ
- Date : 2026-12-19
- Décision et remarques : validé par délégation du mainteneur (2026-12-19). Relecture : fonctions, défauts D1 à D16, techniques connues vérifiées sur internet. Manques vus à la relecture écrits avant validation.
