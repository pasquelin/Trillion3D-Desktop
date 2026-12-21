# Design — Le socle : mémoire, types de base, maths, modules et façade du moteur

| | |
|---|---|
| **Chantier** | P1 |
| **Statut** | VALIDÉ |
| **Date** | 2026-11-17 (quatrième passe : relecture de conformité, alignement final avec les six autres designs ; cinquième passe, le même jour : les réponses du mainteneur aux questions du §13 sont reportées, DEC-108 à DEC-113, DEC-116 à DEC-118, table en tête du §13 ; les choix marqués `[à mesurer : banc préparatoire …]` attendent les résultats des bancs, dont la demande est versée à `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md` ; le design est représenté au mainteneur avec ses mesures, DEC-107 ; le 2026-11-18, ses réponses aux questions 10 à 12 (DEC-129) et la règle DEC-130 sont reportées, table en tête du §13 ; puis, le 2026-11-18, les résultats de `prep-memoire` sont reportés : chaque `[à mesurer : banc préparatoire prep-memoire …]` est tranché par la règle de la demande ou renvoyé à une question, décisions et chiffres au §12, « Résultats de `prep-memoire` », trois questions nées de la mesure au §13, questions 10 à 12 ; les résultats de `prep-maths` l'étaient déjà, §3.11.3 ; le 2026-11-18, DEC-136 (tout est multijoueur par défaut) et sa précision par le mainteneur : compositions solo, réseau et serveur dédié, rôles d'un même programme, place de `math.deterministic`, `PlayerId` au socle, options du multijoueur dans la marque de construction ; §3.12 nouvelle, question 13, table en tête du §13 ; puis, le même jour, la relecture de conformité de DEC-136 reprise : rôles renommés (`local_pair`, `host`, `join`, `server`, `scripted_player`), DEC-147 (`net` pris par défaut, question 13 close), preuve du calcul identique par valeurs figées, passe LT7 neuve ; puis, le même jour, la deuxième relecture de conformité de DEC-136 reprise (démarrage de `local_pair`, refus de l'hôte) ; puis la troisième relecture de conformité de DEC-136 reprise (DEC-168) ; puis la dixième relecture de conformité de DEC-136 reprise (`ModuleName` au socle) ; puis, le 2026-11-18, la **seconde passe d'amendement**, qui reporte ce qui a été tranché depuis la soumission : études du socle et de l'ordonnanceur (DEC-151 à DEC-154, T-CPU-9 à T-CPU-16, T-BUILD-4), toutes les plateformes et tous les matériels (DEC-142, DEC-148), débogage et travail en équipe (DEC-143 à DEC-145), usages hors jeu (DEC-177, DEC-181 à DEC-184), modules des études de P5, P6b et P6d ; §3.13 à §3.15 et §6.7 nouvelles, table en tête du §13) ; 2026-11-18, troisième passe d'amendement : un seul passage vers le repère de la caméra, un seul générateur à compteur, modules de l'interface, des effets, du monde et du code de jeu, contrat de module rechargeable (DEC-185 à DEC-206) ; §3.16 nouvelle, table en tête du §13 ; **2026-11-19, passe de cohérence** (relecture de cohérence des designs soumis) : `HostKind`, `HostProfile`, `HostSet` et `KnownModule` descendus dans `t3dd_base` (deux boucles de dépendances et une dépendance vers une couche plus haute retirées), un seul nom pour l'annuaire, pour les déclarations de réglages et pour l'envoi d'une commande par un système, hôte `server` du module `scene`, `t3dd_settings_macros` au socle, domaine `setting` au singulier, annuaire estimé sur environ 70 modules, « machine de mesure », correction de `tools/crates.tsv` par `core-L0` ; table en tête du §13 ; **2026-11-19, préparation de la validation (DEC-223)** : chaque point qui attend une mesure porte « à trancher par la mesure », avec son défaut, son banc et sa règle ; l'inverse `index_at` de §3.13 corrigé ; questions restantes au mainteneur ; §13, « Préparation de la validation » ; puis, le même jour, les questions 17 et 18 tranchées par DEC-224, toutes deux en (a) ; 2026-11-19, amendement validé par DEC-226 : chaque lot qui crée une crate inscrit sa ligne dans `tools/crates.tsv` (§14 : L0, L4, L5, L6, L8) ; **2026-11-20, amendement [`002-ce-que-la-compilation-de-core-l1-a-trouve`](amendements/002-ce-que-la-compilation-de-core-l1-a-trouve.md), validé avec DEC-228** : deux horloges, `MonotonicClock` sur `std::time::Instant` pour tout instant comparé ou trié entre fils, `ThreadStopwatch` sur `quanta` pour une durée mesurée sur un même fil ; Q-D1 revue ; le journal prend ses instants de `MonotonicClock` (§3.3, §3.5, §3.7, §3.14, §3.16, §4, §8, §10, §11, §12, §13, §14, §15) |
| **Specs d'entrée** | `docs/specs/000-etudes/001-core/etude-reference.md` (chapeau), `docs/specs/000-etudes/003-core-memoire-conteneurs/etude-reference.md` ; pour ce que P0 lègue : `docs/specs/000-etudes/008-modules-et-build/etude-reference.md` ; à connaître : `core-taches-threads.md` (6.9, machine de référence), `core-modele-objet.md` (identités), `pilotage-et-automatisation.md` (journal, codes d'erreur) |
| **Crates concernées** | `t3dd_base`, `t3dd_math`, `t3dd_alloc`, `t3dd_engine` ; nouvelles, demandées ici et acceptées par le mainteneur (§3.1, DEC-108) : `t3dd_collections`, `t3dd_journal` (couche 0), `t3dd_module` (couche 1), `t3dd_project` (outil, couche 5) |
| **Designs dont celui-ci dépend** | `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md` (P0, BROUILLON, livré et accepté : DEC-091) ; les six autres designs de P1, dans leur état aux commits : `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` `1773564`, `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` `d26ac42`, `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` `d740c20`, `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` `d740c20`, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` `2b6b613`, `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` `d26ac42` ; les sept designs de P1 sont soumis ensemble, leur accord conduit par l'agent du chantier (tour de clôture) et vérifié par les relectures de conformité. Ils dépendent aussi de celui-ci (§3.9). |

Sources de ce design, lues le 2026-11-17 : les specs ci-dessus ; `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/001-chantier-coeur.md` (y
compris « Reçu de P0 » et « Des modules que le projet choisit », DEC-101) ;
`docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md` et `docs/specs/000-suivi/RAPPORT-P0.md` ; les décisions DEC-091 à
DEC-101 ; le source des candidates (registre de Cargo, versions citées en §10) ; le source
de la bibliothèque de maths de Trillion3D (`packages/math/rust` du dépôt du moteur web,
commit `4daee7ff4c`, lecture seule) ; des recherches sur le web citées là où elles servent.
Rien ici ne vient du source de l'app de référence : les constats sur l'app de référence sont ceux des specs.


## Parties du document

Le texte de ce design est rangé en parties (texte intact, rien de retiré) ; cet index garde le titre, la table, les sections tenues par les contrôles (§7, §8, §16, Statut) et, pour chaque section déplacée, son titre avec le lien vers sa partie.

| Partie | Lignes | Contenu |
|---|---|---|
| [02-ix-2-exigences-reprises-des-specs.md](002-core-exigences-reprises-des-specs.md) | 70 | 2. Exigences reprises des specs |
| [03-01-p1-3-architecture.md](003-core-architecture.md) | 248 | 3. Architecture … 3.2 Module au choix ou socle (DEC-101) |
| [03-01-p2-3-3-t3dd-base-handles-identifiants-t.md](004-core-t3dd-base-handles-identifiants-t.md) | 302 | 3.3 t3dd_base : handles, identifiants, temps, erreurs … 3.4 t3dd_collections : tables, noms, files, anneaux, petits conteneurs |
| [03-02-p1-3-5-t3dd-journal-le-journal-du-moteu.md](005-core-t3dd-journal-le-journal-du-moteu.md) | 325 | 3.5 t3dd_journal : le journal du moteur, sans allocation ni dispute … 3.6 Les modules d'un projet : déclaration, annuaire, assemblage |
| [03-02-p2-3-7-demarrage-allumage-entretien-arr.md](006-core-demarrage-allumage-entretien-arr.md) | 342 | 3.7 Démarrage, allumage, entretien, arrêt (EX-4, EX-9) … 3.10 Un moteur qui aide l'auteur (décidé : DEC-108) |
| [03-03-p1-3-11-t3dd-math-ce-dont-le-moteur-a-b.md](007-core-t3dd-math-ce-dont-le-moteur-a-b.md) | 356 | 3.11 t3dd_math : ce dont le moteur a besoin, l'interface commune, ce qu'il y a dessous … 3.11.3 Rapide : ce que tranche la mesure |
| [03-03-p2-3-11-4-reversible-nos-types-la-bibli.md](008-core-reversible-nos-types-la-bibli.md) | 88 | 3.11.4 Réversible : nos types, la bibliothèque à l'intérieur |
| [03-03-p3-3-12-le-multijoueur-par-defaut-compo.md](009-core-le-multijoueur-par-defaut-compo.md) | 137 | 3.12 Le multijoueur par défaut : compositions, rôles d'un même programme, calcul identique (DEC-136) |
| [03-04-3-13-le-temps-du-film-et-de-la-video-l.md](010-core-le-temps-du-film-et-de-la-video-l.md) | 421 | 3.13 Le temps du film et de la vidéo, la couleur et la lumière, les fils de périphérique (DEC-181) … 3.16 Troisième passe : le repère de la caméra, le tirage à compteur, l'interface, les effets, le monde, le code de jeu (DEC-185 à DEC-206) |
| [04-01-4-api-publique.md](011-core-api-publique.md) | 354 | 4. API publique |
| [06-01-p1-6-memoire.md](012-core-memoire.md) | 214 | 6. Mémoire … 6.3 La machine : ce qui se lit, ce qui se fixe à la compilation (DEC-105) |
| [06-01-p2-6-4-vider-les-caches-du-moteur-sur-c.md](013-core-vider-les-caches-du-moteur-sur-c.md) | 280 | 6.4 Vider les caches du moteur, sur commande et sur pression … 6.7 Seconde passe : allocateur par cible, gros blocs directs, pré-chauffage, grandes pages (DEC-153, DEC-154) |
| [09-01-p1-9-surface-de-commande.md](014-core-surface-de-commande.md) | 93 | 9. Surface de commande |
| [09-01-p2-reglages.md](015-core-reglages.md) | 148 | Réglages … Dans l'éditeur |
| [10-01-frontieres-non-rust.md](016-core-frontieres-non-rust.md) | 73 | Frontières non Rust |
| [12-01-p1-12-plan-de-tests-et-de-mesures.md](017-core-plan-de-tests-et-de-mesures.md) | 150 | 12. Plan de tests et de mesures |
| [12-01-p2-resultats-de-prep-memoire.md](018-core-resultats-de-prep-memoire.md) | 118 | Résultats de prep-memoire |
| [13-01-p1-13-ecarts-risques-questions-ouvertes.md](019-core-ecarts-risques-questions-ouvertes.md) | 198 | 13. Écarts, risques, questions ouvertes … Multijoueur par défaut (DEC-136, 2026-11-18) : ce qui a changé, et où |
| [13-01-p2-reponses-du-mainteneur-2026-11-17-ce.md](020-core-reponses-du-mainteneur-2026-11-17-ce.md) | 193 | Réponses du mainteneur (2026-11-17) : ce qui a changé, et où |
| [13-01-p3-suite-questions-pour-le-mainteneur-r.md](021-core-suite-questions-pour-le-mainteneur-r.md) | 254 | suite : Questions pour le mainteneur (recommandation en premier ; pour chacune, ce que le choix |
| [14-01-14-decoupage-en-lots.md](022-core-decoupage-en-lots.md) | 102 | 14. Découpage en lots |

## 1. Objectifs et non-objectifs

Ce design pose ce sur quoi tout le moteur s'appuie, à un seul endroit (DEC-072) :

- **la mémoire** : l'allocateur global, une durée de vie de frame qui a son allocateur
  partout, les pools à handles générationnels, des conteneurs dont la capacité ne baisse
  jamais sans qu'on le demande, des compteurs par étiquette présents aussi dans un build
  livré, le vidage des caches du moteur (la capacité qu'il garde) piloté par commande et
  par la pression du système, et l'allocateur de comptage qui fait tenir C-2 ;
- **les types de base** : handles générationnels, identifiants stables, noms internés,
  temps, erreurs à code stable, journal interrogeable par commande et sans allocation sur
  un chemin chaud ;
- **les maths communes** (`t3dd_math`) et le choix mesuré de ce qu'il y a dessous ;
- **les modules (DEC-101)** : ce qui est le socle et ce qui est un module au choix ; la
  déclaration des modules d'un projet par des données ; le jeu de modules actifs par
  défaut ; la façade qui n'assemble que les modules choisis sans dépendre des autres ;
  l'ordre de démarrage tiré du graphe des modules présents et l'arrêt inverse ; le
  contrôle qui prouve qu'un module non choisi n'est pas dans l'exécutable ;
- **la façade du moteur** (`t3dd_engine`) ;
- la place de chaque besoin commun (§3.8) et ce que ce design fournit aux six autres
  designs de P1 (§3.9) ;
- **le multijoueur par défaut** (DEC-136) : les compositions de modules (solo, en réseau,
  serveur dédié), les rôles d'un même programme, la place de `math.deterministic` (§3.12).

Non-objectifs, et où ils sont traités :

| Ce que ce design ne fait pas | Où |
|------------------------------|-----|
| Topologie du processeur, placement des threads, workers, vol de travail, files de tâches | `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` (`t3dd_topology`, `t3dd_tasks`) |
| Stockage des composants, entités, détection de changement | `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` ; ce design fournit les handles et les pools |
| Boucle de frame, pas fixe, anneau des frames en vol | `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` ; ce design fournit les tampons de frame et les types de temps |
| Registre de commandes, schémas, terminal, MCP, UTCP ; forme des codes d'erreur sur le fil | `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` ; ce design fournit `ErrorCode` et déclare ses commandes |
| Registre de réglages, portées, profils | `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` ; ce design déclare ses réglages |
| Format du document de scène, identités dans une scène | `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` ; ce design fournit `StableId` et `ContentHash` |
| Taille d'un jeu livré avec et sans chaque module, publiée | P7, `docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/025-jeu-livre-sommaire-et-validation.md` (`bench/build-application`) ; P1 en fait la preuve sur l'exemple (§12) |
| Rechargement à chaud d'un module | P7, `docs/specs/P7-code-de-jeu/029-script-et-code-de-jeu/006-code-de-jeu-sommaire-et-validation.md` (EX-8 et EX-9 de `modules-et-build`) ; le cycle de vie posé ici (§3.7) est celui qu'il reprendra |
| Allocateurs de mémoire GPU | P2, `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` |

**En quoi ce système fait mieux que l'app de référence.** Le socle ne touche pas à l'image : C-11 est
sans objet. Il touche au temps de frame (C-10) par trois voies : aucune allocation du tas
global dans une frame, des maths choisies boucle par boucle par la mesure, et un moteur
qui n'embarque ni ne démarre ce que le projet n'a pas choisi. Leur effet sur C-10 se lira
sur les bancs `cmp-*` à partir de P3 ; en P1 il se montre par les critères ci-dessous.

| Ce que le système fait mieux | Par rapport à quel constat de spec | Mesure qui le montrera |
|------------------------------|-------------------------------------|------------------------|
| Une durée de vie de frame a son allocateur **partout**, exprimée par le type ; aucune allocation du tas global sur le chemin d'une frame, dans tout le moteur et pas seulement dans le rendu | `MEM-F1` : allocateur général par défaut, allocateurs de frame concentrés dans le rendu | C-2, test bloquant (`bench/alloc-frame`), seuil 0 |
| Les compteurs mémoire par étiquette existent **dans le build livré**, sans aucune opération ajoutée sur une allocation du chemin chaud | `MEM-F5` : suivi par étiquette absent des versions finales, quatre points de synchronisation par allocation en développement | test « coût nul » : nombre d'opérations sur les compteurs pendant une frame chaude = 0 ; `bench/alloc-frame` publie le temps de frame avec et sans les compteurs (écart attendu : dans le bruit) |
| Le **vidage des caches** (la capacité que le moteur garde) se pilote et se lit par commande, et **réagit à la pression mémoire du système** ; la quantité rendue se lit. Ce n'est pas un retour plus précoce des blocs libres : chez l'app de référence aussi, un bloc entièrement libre et une grande allocation repartent au système tout de suite ; ce qui y manque, c'est le pilotage du vidage des caches et la réaction à la pression | `MEM-F14`, CL-1 : vidage des caches seulement en fin de purge du ramasse-miettes et aux changements de niveau ; pression lue mais jamais exploitée sur Mac ; aucune commande ne déclenche le vidage | test : `memory.trim` puis `memory.status` montre la capacité rendue par chaque cible ; pression simulée par commande → les caches inscrits sont vidés |
| Une grande donnée de frame ne coûte aucun appel au système, frame après frame | `MEM-F11`, CL-14 : couple d'appels système sans cache au-delà de 128 Kio | `bench/alloc-frame` : nombre d'allocations du tas global par frame en régime établi = 0, y compris pour des tampons de plusieurs Mio ; banc `prep-memoire` A3 |
| Un module non choisi n'est ni compilé ni lié ; l'ordre de démarrage vient du graphe des modules présents, les modules indépendants démarrent en parallèle, l'arrêt suit l'inverse de l'ordre de démarrage, le même à chaque lancement | `BLD-F10`, CL-10, CL-11 : listes de chargement écrites à la main, phases à gros grain, ordre de table de hachage dans une phase, démarrage séquentiel | contrôle `project.module.check_presence` sur `p1-simulation` (graphe résolu pour les options inscrites dans le binaire, §3.6 et §12) ; test d'ordre de démarrage ; temps de démarrage des modules publié (§12) |

## 2. Exigences reprises des specs

[02-ix-2-exigences-reprises-des-specs.md](002-core-exigences-reprises-des-specs.md)

## 3. Architecture
[03-01-p1-3-architecture.md](003-core-architecture.md)
### 3.1 Les crates du socle
[03-01-p1-3-architecture.md](003-core-architecture.md)
### 3.2 Module au choix ou socle (DEC-101)
[03-01-p1-3-architecture.md](003-core-architecture.md)
### 3.3 `t3dd_base` : handles, identifiants, temps, erreurs
[03-01-p1-3-architecture.md](003-core-architecture.md)
### 3.4 `t3dd_collections` : tables, noms, files, anneaux, petits conteneurs
[03-01-p1-3-architecture.md](003-core-architecture.md)
### 3.5 `t3dd_journal` : le journal du moteur, sans allocation ni dispute
[03-02-p1-3-5-t3dd-journal-le-journal-du-moteu.md](005-core-t3dd-journal-le-journal-du-moteu.md)
### 3.6 Les modules d'un projet : déclaration, annuaire, assemblage
[03-02-p1-3-5-t3dd-journal-le-journal-du-moteu.md](005-core-t3dd-journal-le-journal-du-moteu.md)
### 3.7 Démarrage, allumage, entretien, arrêt (EX-4, EX-9)
[03-02-p1-3-5-t3dd-journal-le-journal-du-moteu.md](005-core-t3dd-journal-le-journal-du-moteu.md)
### 3.8 Le socle commun : chaque besoin a une place
[03-02-p1-3-5-t3dd-journal-le-journal-du-moteu.md](005-core-t3dd-journal-le-journal-du-moteu.md)
### 3.9 Ce que ce design fournit aux six autres designs de P1, et ce qu'il leur laisse
[03-02-p1-3-5-t3dd-journal-le-journal-du-moteu.md](005-core-t3dd-journal-le-journal-du-moteu.md)
### 3.10 Un moteur qui aide l'auteur (décidé : DEC-108)
[03-02-p1-3-5-t3dd-journal-le-journal-du-moteu.md](005-core-t3dd-journal-le-journal-du-moteu.md)
### 3.11 `t3dd_math` : ce dont le moteur a besoin, l'interface commune, ce qu'il y a dessous
[03-03-p1-3-11-t3dd-math-ce-dont-le-moteur-a-b.md](007-core-t3dd-math-ce-dont-le-moteur-a-b.md)
### 3.12 Le multijoueur par défaut : compositions, rôles d'un même programme, calcul identique (DEC-136)
[03-03-p1-3-11-t3dd-math-ce-dont-le-moteur-a-b.md](007-core-t3dd-math-ce-dont-le-moteur-a-b.md)
### 3.13 Le temps du film et de la vidéo, la couleur et la lumière, les fils de périphérique (DEC-181)
[03-04-3-13-le-temps-du-film-et-de-la-video-l.md](010-core-le-temps-du-film-et-de-la-video-l.md)
### 3.14 Toutes les plateformes, tous les matériels : les chemins du socle (DEC-142, DEC-148)
[03-04-3-13-le-temps-du-film-et-de-la-video-l.md](010-core-le-temps-du-film-et-de-la-video-l.md)
### 3.15 Débogage et travail en équipe : ce que le socle pose dès P1 (DEC-143 à DEC-145)
[03-04-3-13-le-temps-du-film-et-de-la-video-l.md](010-core-le-temps-du-film-et-de-la-video-l.md)
### 3.16 Troisième passe : le repère de la caméra, le tirage à compteur, l'interface, les effets, le monde, le code de jeu (DEC-185 à DEC-206)
[03-04-3-13-le-temps-du-film-et-de-la-video-l.md](010-core-le-temps-du-film-et-de-la-video-l.md)
## 4. API publique
[04-01-4-api-publique.md](011-core-api-publique.md)
## 5. Modèle d'exécution

| Travail | Où | Quand | Synchronisation |
|---------|----|-------|-----------------|
| Allocation et libération du tas global | tout thread | chargement, commandes, services ; jamais dans une frame en régime établi | celles de mimalloc ; aucun verrou à nous |
| Allocation dans une arène de tâche | la tâche, dans l'arène du worker qui l'exécute | pendant la tâche | aucune : l'arène appartient à la boucle du worker, qui la prête à la tâche pour sa durée |
| Remise à zéro d'une arène | la boucle du worker, entre deux tâches, au premier passage après la fin d'une étape | une fois par étape | accès exclusif du propriétaire ; une lecture atomique du numéro d'étape |
| `FrameBuffer::recycle` | le propriétaire de l'emplacement de frame (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`) | au recyclage de l'emplacement | accès exclusif |
| Compteurs d'étiquette | celui qui prend ou rend un bloc | événements de bloc seulement (froids) | une addition atomique relâchée par événement, sur un compteur aligné à 128 octets |
| Écriture du journal | tout thread inscrit | n'importe quand | l'anneau du thread : un producteur, un lecteur ; aucune donnée partagée entre écrivains |
| Vidage du journal | tâche à charge fixe de la bande `Service`, hors du lot de service, postée par le conducteur (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.8, `ordonnanceur.md` §3.12) | au point de service quand un anneau est non vide ; au repos, sur le réveil d'un écrivain (§3.5) | une lecture atomique par anneau ; rien si tout est vide ; aucun minuteur |
| Lecture de la pression du système et de la mémoire permise | tâche à charge fixe de la bande `Service`, hors du lot de service | toutes les `memory.pressure.poll_interval_ms` ; au repos, intervalle multiplié par `memory.pressure.idle_backoff_factor` jusqu'à `memory.pressure.idle_poll_max_ms` | une valeur atomique publiée ; événement si elle change ; la façade pousse les faits `memory.pressure` et `memory.allowed_bytes` au registre quand ils changent |
| Vidage des caches (`memory.trim`, pression) | **nœud S5 du lot de service** (`run_graph_owned`, `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.8) : l'étape `trim` de chaque module en marche, sur ce qu'il possède, dans le nœud exclusif, module après module, après `World::trim` (le reste du monde) ; les magasins du monde, avant, dans un nœud parallèle par magasin (`trim_nodes(world)`, `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`) ; les arènes, par leur worker, à sa prochaine fin d'étape | sur commande, sur pression, sur réglage | accès exclusif de chaque propriétaire ; pour les arènes, un numéro de demande atomique lu une fois par étape |
| `declare` des modules | le thread de la façade, dans l'ordre du tri, avant que l'ordonnanceur existe | démarrage | valeurs privées, fusionnées dans l'ordre du tri |
| `prepare` des modules | tâches de fond sur les workers, modules d'un même rang en parallèle, hors de tout lot de pas ; au démarrage, la façade attend de façon coopérative | démarrage ; allumage, à la passe de l'hôte qui applique la demande de `module.enable` (amendement [`024-la-facade-coupee-en-deux-lots-l7a-et-l7b`](amendements/024-la-facade-coupee-en-deux-lots-l7a-et-l7b.md) point 265) | lectures des registres gelés ; valeur préparée privée ; jamais le monde |
| `install` des modules | nœud exclusif S3 du lot de service, dans l'ordre du tri | démarrage ; au point de service qui suit la fin de `prepare` | `ServiceContext` (`&mut` de l'entrée possédée du lot) ; budget : une part du budget du lot (`module.install_budget_fraction`), lui-même une fraction du pas, sauf au premier passage, qui installe tout le lancement et sert les services demandés (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.8) |
| `stop`, `settings_changed` des modules | nœud exclusif S3 du lot de service ; jamais sur le thread du conducteur | sur demande, sur changement de réglage ; arrêt dans l'ordre inverse du tri | `ServiceContext` : `&mut` de l'entrée possédée du lot (mondes des pistes rentrées, modules prêtés) |
| `trim` des modules | nœud exclusif de S5, module après module | sur commande, sur pression | `&mut` de l'entrée du lot ; chaque `trim` ne touche que son module |
| Lecture de l'état d'un module | tout thread (porte des commandes) | à chaque appel | un octet atomique par module, écrit par l'hôte seul (amendement 25 point 265) |
| Lecture d'un nom (`name.get`) | le thread qui traite la commande | sur commande | lecture sans verrou du texte ; recherche d'un texte sous le verrou lecteur d'un fragment, sans internement |
| Internement d'un nom | le thread qui charge ou traite une commande | jamais dans une frame | verrou lecteur-écrivain d'un fragment (hors du chemin d'une frame) |

Place dans le pipelining (D3) : rien de ce socle ne relie deux étages par une attente ; les
données qui passent d'un étage à l'autre voyagent dans les `FrameBuffer` de l'emplacement de
frame que `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` fait avancer.

## 6. Mémoire
[06-01-p1-6-memoire.md](012-core-memoire.md)
### 6.1 Une durée de vie, un type
[06-01-p1-6-memoire.md](012-core-memoire.md)
### 6.2 Rien ne dépend de « la bonne opération »
[06-01-p1-6-memoire.md](012-core-memoire.md)
### 6.3 La machine : ce qui se lit, ce qui se fixe à la compilation (DEC-105)
[06-01-p1-6-memoire.md](012-core-memoire.md)
### 6.4 Vider les caches du moteur, sur commande et sur pression
[06-01-p1-6-memoire.md](012-core-memoire.md)
### 6.5 Des compteurs par étiquette, livrés, sans coût sur le chemin chaud
[06-01-p1-6-memoire.md](012-core-memoire.md)
### 6.6 Budget
[06-01-p1-6-memoire.md](012-core-memoire.md)
### 6.7 Seconde passe : allocateur par cible, gros blocs directs, pré-chauffage, grandes pages (DEC-153, DEC-154)
[06-01-p1-6-memoire.md](012-core-memoire.md)
## 7. Défauts évités

| # | S'applique ? | Réponse du design | Vérification |
|---|:---:|---|---|
| D1 | oui | Handles générationnels sans réutilisation possible d'une génération (§3.3), pools sans `Rc` ni `Arc` (§6.1), aucun ramasse-miettes : rien n'attend de marquage, donc aucun pic de frame périodique. | tests de `Pool` : un handle périmé ne lit jamais l'objet suivant, y compris au bout du compteur de génération ; revue : aucun `Rc`/`Arc` dans `t3dd_alloc` et `t3dd_base` |
| D2 | oui | Aucun verrou sur le chemin d'une frame : arène possédée par la boucle de chaque worker et prêtée à la tâche, compteurs atomiques sur des lignes séparées, journal à un anneau par thread écrivain (aucune ligne partagée entre écrivains). Les modules d'un même rang démarrent en parallèle, sur des sorties privées. | test qui écrit le journal depuis autant de threads que la machine a de cœurs, puis quatre fois plus ; banc annoncé `bench/journal` ; `bench/alloc-frame` de 1 worker à tous les cœurs ; test d'ordre de démarrage |
| D3 | oui | Les données qui traversent les étages vivent dans les `FrameBuffer` de l'emplacement de frame, jamais dans une arène de tâche ; aucune attente entre étages ne vient d'ici. | revue de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` contre §6.1 |
| D4 | oui | Quatre durées de vie, quatre types ; zéro allocation du tas global dans une frame en régime établi. | **C-2, test bloquant** (§12) |
| D5 | non | Sans objet ici : la réflexion est dans `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`. Ce design n'a ni réflexion à l'exécution ni génération de code avant compilation ; la liste des modules est un fichier versionné, produit hors du build. | `crate-graph` : aucun script de build dans nos crates |
| D6 | non | Sans objet : aucun pipeline. | — |
| D7 | non | Sans objet : aucun rendu. | — |
| D8 | non | Sans objet : aucune synchronisation GPU. | — |
| D9 | non | Sans objet : aucune logique de jeu interprétée. | — |
| D10 | oui | Ajouter ou retirer un module ne recompile pas le moteur ; seul le jeu se relie. | mesure « socle » et C-1 au rapport de P1 ; `dev.build_time.measure` sur `p1-simulation` avec et sans un module |
| D11 | non | Sans objet : pas d'éditeur en P1. | — |
| D12 | oui | `WorldPosition` en `f64` et `relative_to` pour le rendu relatif à la caméra ; `StableId` unique entre machines ; handles sur 64 bits prêts à être transposés par la réplication ; depuis DEC-136, `PlayerId` au socle, les compositions et les rôles d'un même programme, la place de `math.deterministic` (§3.12) | tests d'exactitude de `relative_to` loin de l'origine ; `prep-maths` M9 ; `engine_role_needs_what_it_needs`, `build_mark_reports_multiplayer_options` |
| D13 | oui | Aucune I/O dans une frame : le fichier du journal s'écrit dans une tâche de service ; la lecture de la pression aussi ; seconde passe : `WallClock::sample` n'est jamais lue dans une frame, git n'est appelé que par l'outil (§3.15), un appareil n'est attendu que par un fil « périphérique » (§3.13). | test : le service du journal n'est jamais une tâche du graphe de frame ; revue |
| D14 | oui | Quatre petites crates de plus (dont un outil) plutôt qu'un socle gros ; `t3dd_base` sans dépendance du moteur et avec une seule dépendance tierce (`quanta`, Q-D1) ; génériques limités aux conteneurs ; la façade ne dépend d'aucun module ; les maths enveloppées n'exposent que ce qui sert. | mesure « socle » publiée ; `crate-graph` (socle → module refusé) |
| D15 | oui | Aucune attente bloquante ni appel au système dans une frame depuis ce socle ; le vidage des caches et l'allumage d'un module passent au point de service ; un pool grandit d'un bloc, sans déplacer ses objets (§6.2). | C-2 ; revue ; `bench/alloc-frame` publie la régularité des frames avec un `memory.trim` par seconde |
| D16 | oui | Rien ne bouge quand rien ne change (§6.6) ; un module éteint ne coûte rien : aucun système, aucune mémoire ; un jeu solo qui ne prend pas le réseau n'embarque aucune des options du multijoueur, et la marque de construction le prouve (§3.12) ; seconde passe : un module bloqué faute de matériel n'a ni système ni mémoire, comme un module éteint, et dit pourquoi (§3.2) ; les types du temps rationnel ne coûtent rien à une cadence entière (§3.13) | test « module éteint » (§12) ; `blocked_module_says_why` ; `prep-temps-rationnel` ; C-5 (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`) ; `build_mark_reports_multiplayer_options` ; `bench/session-solo` (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`) |

Défauts locaux relevés par les specs :

| Défaut de spec | Réponse du design | Vérification |
|----------------|-------------------|--------------|
| `MEM-F1` allocateur général par défaut, frame hors rendu comprise | durée de vie exprimée par le type, partout (§6.1) | C-2 |
| `MEM-F2` le sort d'un tableau dépend de l'opération | une seule opération pour vider, qui garde la capacité (§6.2) | test : aucune opération publique des conteneurs gardés ne libère, sauf `release_capacity` |
| `MEM-F3` libération croisée en rafale sous verrou de classe | allocateur global mimalloc (libération distante par listes de page) ; les arènas ne libèrent pas objet par objet | `prep-memoire` A2 : correcte ; vitesse dans le bruit sur la machine chargée (§12), à relire sur machine calme |
| `MEM-F4` plusieurs générations d'allocateur, choix par option de build | un seul allocateur global, version fixée par le **repli** de la règle de Q-A2, A2 étant illisible sur la machine chargée : **la 3** (§12 ; question 10 du §13), aucun repli silencieux à l'exécution ; celle qui tourne se lit par `memory.status` | `prep-memoire` A1, A2 ; commande |
| `MEM-F5` suivi par étiquette hors finale, coûteux | §6.5 | test « zéro opération de comptage par frame » ; présent dans le build livré |
| `MEM-F6` pile mémoire sans protection hors portée | la durée de vie est vérifiée par le compilateur (§6.1, essai compilé) | un test de compilation qui doit échouer (référence qui survit à la tâche) |
| `MEM-F7` allocation en ligne massive sans budget | `InlineVec<T, N>` seulement là où N est une borne du domaine, jamais pour « éviter une allocation » ; revue | revue de conformité |
| `MEM-F8` ensemble par défaut à chaînage | `FastMap` : adressage ouvert, hachage `rustc-hash` (Q-F1) | `prep-memoire` F : 1,7 à 6,9 fois la table de la bibliothèque standard (§12) |
| `MEM-F9` noms internés sous verrous, créés à la volée | internement hors frame, lecture sans verrou (§3.4) | test C-2 : aucun internement dans la fenêtre |
| `MEM-F10` index de 32 bits signés | `u32` pour les handles, `usize` ailleurs, conversions vérifiées | revue |
| `MEM-F11` grandes allocations sans cache sur Mac | les données de frame ne demandent plus rien au tas en régime établi (§6.2) ; l'allocateur global garde ses segments | `bench/alloc-frame` ; `prep-memoire` A3 et B : bumpalo **0** allocation du tas global par frame une fois chaude, à toutes les charges de B (§12) ; A3 autour du seuil de 128 Kio, mimalloc 3 dans le bruit face au système (5,3 contre 7,6 µs par cycle à 8 threads) |
| `MEM-F12` un nœud par message dans les files | `BoundedQueue` à tableau fixe | test : 10⁶ messages, zéro allocation |
| `MEM-F13` table à chaînage, surcoût par élément | `FastMap` | `prep-memoire` F (§12) |
| `MEM-F14` pression lue mais inexploitée | §6.4 | test : pression simulée par `memory.pressure.simulate`, étape `trim` de chaque module en marche appelée |
| `BLD-F1` en-têtes publics larges : un changement du socle recompile presque tout | `t3dd_base` sans dépendance du moteur, une seule dépendance tierce (`quanta`, Q-D1), API stable et sans générique lourd ; dépendances publiques déclarées et contrôlées (`public-deps`) ; la mesure « socle » est léguée à ce design | mesure « socle » de `dev.build_time.measure` (§12), publiée au rapport de P1 ; aucun seuil promis avant cette mesure, le rapport en propose un au mainteneur (DEC-111) |
| `BLD-F2` génération de code de réflexion, étape séparée et bloquante | aucune étape avant compilation : la réflexion par macros dérivées (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`) ; la liste des modules générée par une commande, versionnée, jamais pendant le build (EX-7) | `crate-graph` : aucun script de build sans justification ; `project.module.check` |
| `BLD-F4` cycles tolérés | aucun, y compris entre modules (`requires` sans cycle) | `crate-graph` |
| `BLD-F9` règles de build en code | métadonnées de module en données, lues sans rien exécuter | `project.module.check` |
| `BLD-F10` chargement séquentiel, listes écrites à la main | §3.6, §3.7 | test d'ordre ; temps de démarrage publié |
| `BLD-F11` éditeur modulaire, comportement différent du jeu | une seule liaison, statique ; les mêmes modules dans l'éditeur du projet et dans son jeu | renvoi P3b |
| `BLD-F6` rechargement à chaud fragile, rappels incohérents selon le scénario | renvoi P7 (`docs/specs/P7-code-de-jeu/029-script-et-code-de-jeu/006-code-de-jeu-sommaire-et-validation.md`) ; ce design pose déjà la moitié qui en dépend : six étapes, les mêmes au démarrage, à l'allumage et au rechargement (§3.7) | test d'ordre et d'échec (§12) ; P7 |
| `BLD-F7` itération à chaud limitée à un système | renvoi P7 ; DEC-099 : tout ce que pose ce design compile et se teste sur les trois systèmes | CI sur les trois systèmes ; P7 |

## 8. Techniques appliquées

| Technique | Niveau | Appliquée ici ? | Comment | Statut sur la machine de mesure |
|-----------|:---:|:---:|---------|------------------------------------|
| `T-CPU-1` SoA, alignement, pas de faux partage | MUST | oui (pour ce socle) | `CacheAligned` à 128 octets ; un anneau de journal par thread ; lots SoA dans `t3dd_math` si la mesure les garde. Le SoA de l'ECS : `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` | mesurable |
| `T-CPU-2` SIMD sur les boucles chaudes, repli scalaire | MUST | oui, par la mesure | NEON par glam en `f32` ; lots `wide` selon Q-M3 ; repli scalaire : `glam` `scalar-math` et `wide` hors SIMD | mesurable (NEON) ; spécifiée seulement (AVX2) |
| `T-CPU-3` mimalloc, arènas par frame (bumpalo), pools par type (amendé, DEC-153, DEC-154) | MUST | oui | §6 ; dernière 3.x de mimalloc ; allocateur du système sous iOS, iPadOS et Android, choisi par cible et réglable (`memory.allocator`, §6.7) | mesurable (macOS) ; conçu sur téléphone |
| `T-CPU-4` ordonnanceur conscient de la topologie | MUST | non ici | `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` ; ce design fournit le contrat des arènes de tâche | adaptée |
| `T-CPU-5` files sans verrou, pas de mutex sur le chemin d'une frame | MUST | oui | journal, compteurs, arènas (§5) | mesurable |
| `T-CPU-6` pas fixe et interpolation | MUST | en partie | types de temps entiers, interpolation dans `t3dd_math` (M10) ; la boucle : `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` | mesurable |
| `T-CPU-7` grandes pages (amendé, DEC-154) | SHOULD | oui, éteint par défaut | `memory.huge_pages` ; conseil `HugePage` sous Linux, pages larges de mimalloc sous Windows, refus dit ailleurs ; tests de CI (§6.7) ; P4 pour les tas d'assets | spécifiée seulement ici (aucune grande page pour un programme sur Apple Silicon) ; testée en CI |
| `T-CPU-8` changements d'état différés | SHOULD | non ici | `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` | mesurable |
| `T-LAT-6` aucune allocation système, I/O ni compilation dans une frame | MUST | oui | §6.6 ; services hors du graphe | mesurable |
| `T-PIL-1` registre de commandes unique | MUST | oui (ses commandes) | §9 ; registre : `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` | mesurable |
| `T-PIL-2` mode sans fenêtre | MUST | oui | la façade démarre sans aucun module de fenêtre (hôte « serveur » ou `p1-simulation`) | mesurable |
| `T-PIL-3` test de parité | MUST | oui (ses commandes) | ses commandes entrent dans le test de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` | mesurable |
| `T-REG-1` registre de réglages unique | MUST | oui (ses réglages) | §9 ; registre : `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` | mesurable |
| `T-REG-3` test de couverture des réglages | MUST | oui (ses réglages) | ses réglages entrent dans le test de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` | mesurable |
| `T-NET-1` réseau : serveur dédié sans fenêtre, plusieurs programmes d'un même jeu | SHOULD (P9) | préparé (DEC-136) | compositions, hôte `Server`, rôles, `PlayerId`, marque de construction des options (§3.12) | spécifiée seulement en P1 ; mesurable avec P9 et P9b |
| `T-BUILD-2` niveaux de CPU | MUST (P0) | information | `prep-maths` Q-M6 mesure `apple-m1` face à `apple-m2` pour P7 (DEC-096) ; amendé (DEC-154) : le niveau x86-64-v3 livré à côté du niveau de base et choisi au lancement (§3.14) | mesurable (Apple) ; spécifiée (x86-64-v3) |
| `T-CPU-9` gros blocs rendus au système par une voie sûre (seconde passe) | MUST | oui | `DirectBuffer<T: Pod>` sur `memmap2`, rendu à la destruction et au `trim` ; limite écrite pour les pools (§6.7) | à mesurer : B3 |
| `T-CPU-10` pré-chauffage des arènes | SHOULD | oui | `memory.prefault`, pages touchées par le thread qui s'en sert (§6.7) | à mesurer : B2 (`bench/alloc-frame`) |
| `T-CPU-11` handle compact de 32 bits | SHOULD | réservé | n'entre que si `bench/pool` (B6) le justifie (§3.3, §6.7) | à mesurer : B6 |
| `T-CPU-12` `fearless_simd` au banc des maths | SHOULD | au banc seulement | complément de la rotation de `prep-maths` (B5) : séries M1, M5 à M9, `f32` et `f64`, quatre tailles ; adopté seulement s'il gagne (§3.14, §12). **NEON seul ne clôt pas la question** : son intérêt est le choix du jeu d'instructions à l'exécution sur x86-64 ; B5 décide pour ARM, la décision pour x86-64 attend une machine x86-64 (conçue, non mesurée), et `wide` avec les deux niveaux de build reste d'ici là | NEON mesurable ; x86-64 conçu |
| `T-CPU-13` `deterministic` fige les chemins de calcul | MUST | oui | même largeur de lot quelle que soit la machine, aucune multiplication-addition dont l'arrondi dépend du matériel, un seul chemin pour les fonctions transcendantes ; test de CI sur aarch64 et x86-64 (§12, ci-dessous) | test de CI |
| `T-CPU-14` latences du journal par centile | SHOULD | oui | `bench/journal` : p50, p99, p99,9, 1, 4 et 8 écrivains, un lecteur qui suit (§3.5) | à mesurer : B4 |
| `T-CPU-15` troisième puits de profilage | SHOULD | réservé | le puits de la plateforme (Instruments, Perfetto, PIX) derrière l'interface de `t3dd_profiling` ; place et test du puits éteint en P1, branchement en P2 (`docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/005-workspace-lot-outillage-p1.md` §15.17) | test de coût nul |
| `T-CPU-16` ce que la machine de mesure ne peut pas tester, en CI | SHOULD | oui | pages de 4, 16 et 64 Kio par faits fournis, grandes pages sous Linux, calcul identique entre architectures (§12) | tests de CI |
| `T-BUILD-4` temps de build | SHOULD | oui (par `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md`) | éditeur de liens du système sous macOS, `lld` sous Windows et Linux, `wild` en option documentée sous Linux ; frontal parallèle et Cranelift remesurés sur le vrai code de P1 ; unification des options lue par `cargo build --timings` (B7, `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/005-workspace-lot-outillage-p1.md` §15.10) | mesurable (macOS) ; Linux conçu |
| `T-IO-3` identité d'asset indépendante du chemin | MUST (P1, P4) | oui (le type) | `AssetId` de 128 bits dans `t3dd_base` (§3.3) ; création et rangement avec l'architecte de P4 (§3.15) | test de forme textuelle ; collision et index : P4 |
| `T-MON-1`, `T-MON-2` positions `f64` absolues, une seule réduction vers `f32` relative à la caméra, matrices en double sur le processeur (troisième passe) | MUST | oui | `WorldAffine`, `camera_relative` (§3.16, point 1) ; la clé de cellule : `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` ; le repère de cellule sur la carte graphique : P3, P6 | `camera_relative_error_bounded` |
| `T-MON-7`, `T-EFX-25`, `T-ECS-6` un seul générateur à compteur, identique sur toutes les architectures (troisième passe) | MUST | oui | `t3dd_math::draw`, Philox 4×32-10, sans état (§3.16, point 2) ; ses usages : `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`, P6, P6b | `counter_random_matches_fixture` (valeurs publiées), étape `xarch-identity` |
| `T-NON-37` aucun générateur à état partagé, ni dans un shader (troisième passe) | à ne pas faire | tenu | la fonction est sans état ; P6b écrit la même dans ses shaders | test de P6b contre ces valeurs |
| `T-AUD-2` file un-à-un sans attente, offerte par le socle, dans les deux sens (troisième passe) | MUST | oui | `SpscRing` sur `rtrb` (§3.4, §3.16 point 4) | `spsc_ring_never_waits_nor_allocates`, `spsc_round_trip_returns_ownership` |
| `T-JEU-3`, `T-JEU-6` contrat de module rechargeable : `stop` rend tout, `declare` rejouable, empreinte de chargement (troisième passe) | MUST | oui (le contrat) | §3.16, point 5 ; le rechargeur : P7 | `module_restart_leaves_nothing`, `declare_replays_identically`, `load_fingerprint_mismatch_refused_readably` |
| `T-JEU-8`, `T-BUILD-1` amendé : panique attrapée par système, jeu livré compilé avec le déroulement (troisième passe) | MUST ; statut M pour P0, S pour le code de jeu | ailleurs | `ordonnanceur.md` §3.24 ; profil `game-release` : `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/005-workspace-lot-outillage-p1.md` §15.18 | `prep-panne-systeme` |
| `T-EDI-20` niveaux d'accès par classe d'effet (DEC-209, DEC-210 ; troisième passe) | MUST | oui (le rattachement) | les droits d'une extension isolée (`ExtensionTrust::IsolatedWasm`) **sont** l'échelle de T-EDI-20 tenue par `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` ; `ExtensionApiRange`, `ExtensionTrust` (§3.16, point 6) ; l'assistant, l'historique et les captures : sans objet ici (P8, P8c) | `extension_types_text_stable` |
| autres lignes T-EDI de P1 (`T-EDI-3`, `T-EDI-4`, `T-EDI-5`, `T-EDI-12`, `T-EDI-14`) | MUST | sans objet ici | commandes, historique, inspecteur, session : `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` ; l'éditeur jamais dans un jeu livré (DEC-207, §3.16 point 6) | — |
| `T-WEB-1` cible du navigateur contrôlée par analyse statique ; `T-WEB-2` profil web à `panic = "abort"` ; `T-WEB-3` fils fournis, zéro fil de travail ; `T-WEB-6` budget par classe d'appareil, arènes réutilisées, plafond de 4 Gio ; `T-WEB-7` rien ne bloque le fil principal (troisième passe, chemins 1 et 2, DEC-211, DEC-212, DEC-215) | MUST | oui (le socle) | §3.16, point 8 ; `ordonnanceur.md` §3.24 point 6 ; `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/005-workspace-lot-outillage-p1.md` §15.18 | `memory_budget_follows_device_class`, `allocator_trim_refused_where_memory_never_shrinks` ; étape `web-target` |
| `T-NON-62` fonder un design sur Memory64 ; `T-NON-64` `std::fs`, `std::thread` ou l'horloge système dans une crate centrale ; `T-NON-68` un compilateur de nuit hors de l'outil d'export web (troisième passe) | à ne pas faire | tenu | §3.16 point 8 : aucune structure ne suppose plus de 4 Gio ; l'étape `web-target` refuse ces appels ; le compilateur de nuit n'est que dans l'outil d'export (`docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/005-workspace-lot-outillage-p1.md` §15.18) | étapes `web-target`, `toolchain-isolation` |
| `T-NON-30` origine du monde déplacée par défaut ; générateur de bibliothèque pour la génération ; chaque cellule qui monte le plancher (troisième passe) | à ne pas faire | tenu | positions `f64` absolues, une seule réduction (§3.16 point 1) ; un seul générateur à compteur (§3.16 point 2) ; l'origine `BatchOrigin::Cell` ne monte pas le plancher (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.17) | `counter_random_matches_fixture`, `camera_relative_error_bounded` |
| `T-UI-2`, `T-EFX-27` modules de l'interface et des effets au choix, serveur sans effets (troisième passe) | MUST | oui (les noms) | §3.2, §3.16 point 3 ; l'étape d'interface : `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.17 | contrôle des hôtes (`dev.crate_graph.check`) |
| `T-FILM-1` temps du cinéma posé dès P1 | MUST | oui (types) | `Rate`, `RationalTime`, `Timecode` avec images sautées, `WallTime` (§3.13) ; la source d'horloge extérieure : `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.16 | `prep-temps-rationnel` |
| `T-FILM-10` espace colorimétrique déclarable dès P1 | MUST | oui (étiquette) | `ColorSpace` (§3.13) ; opérateurs, OpenColorIO et ACES en P3c, dans `t3dd_math` | test de forme ; conformité des transformations en P3c |
| `T-CAO-9` unités photométriques déclarables dès P1 | SHOULD | oui (étiquette) | `PhotometricUnit` (§3.13) ; profils IES et ciel physique en P3c et P10 | test de forme |
| `T-PV-3` code temporel avec images sautées, sans bibliothèque LGPL | MUST | oui (le type) | `Timecode` et ses conversions exactes (§3.13) ; la lecture et l'écriture du code audio (LTC), en Rust sûr, en P9c | `timecode_drop_frame_roundtrip` (10⁶ valeurs) |
| `T-CAO-4` grandes maquettes : positions `f64`, rendu relatif à la caméra | MUST | fourni | `WorldPosition` et `relative_to` (§4) ; la projection partielle : `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` | `prep-grande-maquette` (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`) |
| `T-PHY-6`, `T-ANI-14` empreintes et état de classe A identiques entre x86-64 et arm64 | MUST | fourni | les maths sous `deterministic` (§3.12) ; leur usage : `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`, P5, P6b | `deterministic_values_match_fixture` (CI) |
| `T-CAO-5` métadonnées libres et `source_key` | SHOULD | sans objet ici | `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` | — |
| `T-IA-8` IA des PNJ système d'autorité | MUST | sans objet ici | `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.16, `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` ; ici, les modules `npc`, `nav`, `crowd`, `npc_behaviors` (§3.2) | — |
| `T-ECS-6`, `T-ECS-7` calcul identique pour ce qui est prédit ; niveau x86-64-v3 | MUST, SHOULD | fournis ici | les fonctions de `t3dd_math` sous `deterministic` ; les deux niveaux de build (§3.14) ; leur usage : `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` | test de CI |

Aucune technique MUST du chantier n'est en écart du fait de ce design ; T-CPU-4, T-CPU-6
et T-CPU-8 sont portées par leurs designs.

### État de l'art

Recherches du 2026-11-17.

| Technique récente | Source et date | Gain attendu ici | Retenue ? | Mesure qui le justifie ou banc qui le montrera |
|-------------------|----------------|------------------|:---:|---------------------------------------------------|
| mimalloc version 3 (défaut de la crate `mimalloc` 0.1.52 ; 3.3.2 embarquée ; amont en 3.5 et plus en 2026) | https://raw.githubusercontent.com/microsoft/mimalloc/main/readme.md ; version lue dans `libmimalloc-sys` 0.1.49 | moins de mémoire gardée, purge différée | **oui, par le repli de la règle de Q-A2** (A2 illisible) ; mesurée : plus rapide que la 2 sur les petits blocs (16 et 64 octets), de 22 à 25 % à 1 thread et de 19 à 24 % à 4 threads (dans le bruit à 64 octets libérés dans l'ordre à 4 threads), mais 1,3 fois plus lente à 1 Kio sur un thread et 5 fois à 8 threads ; ne rend rien en 5 s (questions 10 et 11 du §13) | `prep-memoire` Q-A2, Q-A3 (§12) |
| allocateur « xzone » du système (isolation par type, étiquettes mémoire matérielles sur les puces qui en ont) | https://cs.iossec.tech/libmalloc/latest/source/doc/xzone_malloc.md | sécurité ; vitesse inconnue ; pas d'étiquetage matériel sur le M2 | non : mesuré comme « allocateur du système » (la table des zones de `vmmap` ne montre que `DefaultMallocZone`, sans dire laquelle sert), 4,6 à 6,8 fois plus lent que mimalloc 3 de 64 octets à 1 Kio à 8 threads (hors du bruit, sauf à 256 octets libérés dans l'ordre), ne rend rien non plus | `prep-memoire` Q-A1 (§12) |
| snmalloc (Microsoft Research ; crate `snmalloc-rs` 0.7.6) | https://github.com/microsoft/snmalloc ; source lue dans `snmalloc-sys` 0.7.6, sa couche Apple (`pal_apple`) | rend la mémoire dès la libération ; libération distante par messages | **non retenu en P1** (hors de la stack imposée, bibliothèque C++ construite par `cmake`, temps de build non mesuré) ; mesuré comme référence : aussi rapide que mimalloc 3 sur les petits blocs, 6 fois plus rapide à 1 Kio à 8 threads, 99,4 % du Gio libéré rendu à l'empreinte dès la libération ; mais **2,3 à 2,8 fois plus lent** sur un tampon qui croît jusqu'à 64 Mio (A3, hors du bruit de 1 à 12 threads) : il rend à chaque libération et redemande ensuite (question 10 du §13) | `prep-memoire` A1 à A6 (§12) |
| lecture du compteur système du processeur (`quanta` 0.13) | https://docs.rs/quanta/0.13.0/quanta/ ; source lue, `src/clocks/counter.rs` | une lecture d'horloge 13 fois moins chère | **oui, pour le chronomètre d'un fil seulement** (Q-D1 revue, amendement [`002-ce-que-la-compilation-de-core-l1-a-trouve`](amendements/002-ce-que-la-compilation-de-core-l1-a-trouve.md), DEC-228) ; plus pour l'horloge des instants : lue sans barrière, elle recule entre fils (jusqu'à 959 ns) | `prep-memoire` D1 : 1,29 contre 17,28 ns (§12) ; essai de DEC-228 |
| lecture ordonnée du compteur (barrière `isb` avant `cntvct_el0`, registre auto-synchronisé `cntvctss_el0` d'Armv8.6 ; `lfence` avant `rdtsc`) | https://lkml.iu.edu/hypermail/linux/kernel/2108.1/01019.html ; https://www.felixcloutier.com/x86/rdtsc (lus le 2026-11-20) | le compteur rapide, ordonné entre fils | **non** : de l'assembleur en ligne, donc `unsafe` et une crate-frontière (DEC-083, DEC-228) ; la bibliothèque standard, par l'horloge du système, tient l'ordre sans `unsafe` chez nous | essai de DEC-228 (aucun recul avec `std`) |
| hachage rapide sans graine (`rustc-hash` 2, le hachage du compilateur Rust) | https://docs.rs/rustc-hash/2.1.3/rustc_hash/ | recherches 1,3 à 1,75 fois plus rapides que `foldhash` sur les clés de 32 octets | **oui** pour les clés choisies par le moteur (Q-F1) ; pour les clés venues de l'extérieur, `foldhash` à graine tirée de l'entropie, ou SipHash face à un attaquant du réseau (§3.4) | `prep-memoire` F (§12) |
| arènes à portées vérifiées par le compilateur (`bump-scope` 2.4) | https://docs.rs/bump-scope/latest/bump_scope/ | marques sûres | non : la portée vient déjà de l'emprunt de l'étape (§6.1) ; mesurée comme témoin : 14 à 17 % plus lente que bumpalo par objet de 16 octets, hors du bruit, dans le bruit ailleurs | `prep-memoire` partie B (§12) |
| formatage différé du journal (`defmt`, Quill) ; un anneau par thread écrivain (Quill aussi tient une file par thread) | §3.5 | aucune mise en forme, allocation ni dispute chez l'écrivain | oui ; Q-G1 mesuré **dans le bruit au sens de DEC-103**, repli de la règle : l'anneau ; ses quartiles ne recouvrent pas ceux de la file partagée, mais il perd 16 et 53 % des enregistrements à 8 et 12 écrivains à pleine vitesse (§3.5) | test « journal sans allocation » ; `prep-memoire` Q-G1 (§12) ; `bench/journal` |
| glam 0.34 et sa voie NEON | source de glam 0.34.3, `src/f32/neon/` | SIMD sans code à nous | oui pour `f32`, par la mesure | `prep-maths` |
| SIMD portable de la bibliothèque standard | https://github.com/rust-lang/rust/issues/86656 | — | non : toujours instable en 2026 | — |
| intrinsèques sûres de `core::arch` dans une fonction à `target_feature` (Rust 1.87 et suivantes) | notes de version de Rust 1.87, https://blog.rust-lang.org/2025/05/15/Rust-1.87.0/ (lues le 2026-11-17) | NEON à la main sans `unsafe` | plus tard : seulement si `wide` manque une opération, mesure à l'appui | `prep-maths` Q-M3 |
| dépendances publiques et privées dans Cargo | https://rust-lang.github.io/rust-project-goals/2026/pub-priv.html | contrôle d'EX-2 par le compilateur | plus tard : instable ; métadonnées d'ici là | — |
| pression mémoire exploitée par les navigateurs | Chromium et Firefox, §6.4 | caches vidés avant l'alerte du système | oui | test de pression simulée |
| Un même projet donne plusieurs programmes selon le rôle (client, serveur, les deux), le contenu choisi par rôle (Unity 6, « Multiplayer roles » du paquet Dedicated Server : rôles Client, Server, Client/Server, ce dernier par défaut) ; DEC-136 | https://docs.unity3d.com/Packages/com.unity.dedicated-server@1.0/manual/multiplayer-roles.html (lu le 2026-11-18) ; étude `docs/specs/P9-reseau-serveurs-et-production-virtuelle/028-reseau/002-etudes-etude-multijoueur.md`, « Le serveur : le créer » | un seul code de jeu, un serveur sans rendu | **oui, et au-delà** : le choix se fait par modules (DEC-101), vérifié sur le graphe du programme serveur (`server_graph_refuses_client_module`) et sur le binaire par la marque de construction ; un jeu solo n'a pas même le code des options du multijoueur, et le rôle est un réglage pilotable (`engine.role`) | `server_graph_refuses_client_module` ; `bench/session-solo`, partie « binaire » |
| Seconde passe (2026-11-18), étude `docs/specs/000-etudes/003-core-memoire-conteneurs/etudes/etude-p1-socle-memoire.md`, sources qu'elle cite : allocateur du système sur les téléphones à marquage matériel de la mémoire (Android : attribut `android:memtagMode` ; Apple : protections actives avec les allocateurs du système) | étude, §2.1 et §4.2 | la protection matérielle, au prix d'une vitesse non mesurée | **oui** sur iOS, iPadOS et Android (DEC-153, §6.7) | banc sur appareil, quand un appareil existe |
| mémoire anonyme sûre de `memmap2` 0.9.12 (`MmapMut::map_anon`, conseils `HugePage` et `PopulateWrite` sous Linux) | https://docs.rs/memmap2/latest/memmap2/struct.MmapMut.html et `enum.Advice.html`, lus le 2026-11-18 | rendre au système, au moment voulu, ce que l'allocateur garde | **oui**, pour les types `Pod` seulement (§6.7) | B3 |
| `fearless_simd` 1.0 (septembre 2026) : choix du jeu d'instructions à l'exécution | étude, §2.8 (dépôt de linebender ; licence de la 1.0 non vérifiée par l'étude) | un seul binaire qui prend AVX2 là où il existe | au banc seulement (DEC-154) | B5 |
| latences d'un journal publiées par centile avec un lecteur qui suit (méthode du README de Quill) | étude, §2.7 | dire le coût d'un appel normal, pas seulement à saturation | **oui** (§3.5) | B4 |
| temps rationnel et code temporel avec images sautées dans les outils de montage (OpenTimelineIO, Apache-2.0 : instant = valeur entière et cadence) | étude `etude-usages-hors-jeu.md`, §2.1 et §4.4 | aucune dérive face à une vidéo à 29,97 | **oui**, types à nous (§3.13) ; aucune dépendance | `prep-temps-rationnel` |
| éditeur de liens `lld` par défaut sous Linux depuis Rust 1.90 ; `wild` (Linux seulement) ; frontal parallèle en voie de stabilisation | étude, §2.12 | build incrémental plus court | `lld` et l'éditeur du système, déjà ; `wild` en option documentée ; frontal parallèle remesuré (DEC-154) | B7 (`docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/005-workspace-lot-outillage-p1.md` §15.10) |

### Notions tirées de Trillion3D

`docs/regles/11-trillion3d.md` n'attache aucune étude à ce design ; deux notions servent
quand même, lues dans leurs sources :

| Leçon, difficulté ou réglage relevé dans Trillion3D | Ce que ce design en fait | Test ou banc qui couvre la difficulté |
|-----------------------------------------------------|--------------------------|---------------------------------------|
| Des modules qu'on éteint : un module éteint est gratuit, ne récupère aucun code, et une demande qui le vise est refusée avec un code (`docs/specs/000-etudes/014-renderer-scene-et-culling/etudes/trillion3d-niveaux-de-rendu.md`, « Modules ») | **dépassé** : en natif, un module non choisi n'est même pas compilé ; un module éteint n'a aucun système ni mémoire ; la réponse « éteint » est un code stable (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`) | test « module éteint » ; `project.module.check_presence` |
| Un module actif par défaut que l'hôte peut couper (le module de mesure du matériel, même étude) | **retenu** : `active-by-default` par module, que l'auteur retire | `project.create` : test du jeu par défaut |
| La bibliothèque de maths calcule au bit près comme le moteur web (source, `packages/math/rust`) | **non retenu dans le cœur** (DEC-122) : l'égalité au bit près avec le web se traite à l'export (`docs/specs/P8-editeur-complet-export-web-et-ia/374-export-web/003-export-web-sommaire-et-validation.md`, P8b) ; du moteur web, le cœur ne prend que quatre **méthodes** plus rapides hors du bruit, réécrites sous nos noms (§3.11.4) | `prep-maths` Q-M1 (vitesse) ; Q-M2 gardée comme information pour l'export |

**Ce que la bibliothèque de maths de Trillion3D tiendrait de l'app de référence (DEC-071, T3D-10).** Vérifié
le 2026-11-17 au commit `4daee7ff4c` : aucune étude du dépôt ne la couvre ; une recherche dans
tout son source (code, manifeste, documentation) ne trouve ni le nom de l'app de référence ni aucun de ses
noms de types ou de modules ; les origines qu'elle déclare sont des algorithmes publics — les
fonctions transcendantes de fdlibm (Sun Microsystems), les générateurs xorshift, le hachage
Murmur3, la suite de Sobol brouillée d'Owen, la normale de Newell. Elle se range donc « du
mainteneur » au sens de DEC-073, ce que dit déjà DEC-077 (« la lecture n'a rien trouvé
de l'app de référence »). Aucun code n'en entre (DEC-122) : seules quatre méthodes, procédés publics du
métier, sont réécrites chez nous (§3.11.4, « Les méthodes réécrites »), et la relecture de
conformité de L2 vérifie, méthode par méthode, que rien de ce qu'elle tiendrait de l'app de référence
n'entre (DEC-071). Ses fonctions de fdlibm n'entrent pas.

### Export web

Deux chemins (DEC-215) : au **chemin 1**, le projet est converti vers Trillion3D et seule la logique de
jeu en Rust est compilée en WebAssembly (DEC-041) ; au **chemin 2**, notre moteur entier tourne dans le
navigateur (`export-web-webgpu.md`).

| Fonction du système | Chemin 1 : par Trillion3D (DEC-215, principal) | Chemin 2 : notre moteur avec WebGPU (DEC-215, P8b) | Ce que fait l'export |
|---------------------|:---:|:---:|----------------------|
| Modules choisis | gardée, réduite | gardée, bridée par le navigateur | chemin 1 : chaque module choisi correspond à un module de Trillion3D ou à rien, l'export dit d'avance ceux qui sont perdus (T3D-8) ; chemin 2 : un module bloqué là où le navigateur n'a pas la capacité (DEC-142) |
| Maths | gardée | gardée | chemin 1 : le cœur ne garantit pas l'égalité au bit près avec le moteur web (DEC-122), l'export la traite (`docs/specs/P8-editeur-complet-export-web-et-ia/374-export-web/003-export-web-sommaire-et-validation.md`), Q-M2 dit d'avance quels calculs diffèrent ; chemin 2 : nos maths, `simd128` |
| Tirage à compteur (`t3dd_math::draw`) | gardée | gardée | entier seulement : les mêmes bits qu'en natif (§3.16 point 2) ; joué sur `wasm32-wasip1` par `xarch-identity` |
| Allocateur global, arènes, pools | réduite | gardée, bridée | chemin 1 : le module de jeu a l'allocateur de sa cible, arènes et pools restent du Rust ; chemin 2 : arènes réutilisées, jamais rendues, budget par classe d'appareil, plafond de 4 Gio, rien sur Memory64 (§3.16 point 8) |
| Pression mémoire, retour au système | perdue | perdue | la mémoire WebAssembly ne diminue pas : `memory.returns_to_system` est faux, le service de rendu est coupé |
| Journal | réduite | réduite | vers la console du navigateur, formaté côté page |
| Compteurs par étiquette | gardée si branchée | gardée | chemin 1 : lus par le SDK de Trillion3D si l'export les branche, sinon perdus et signalés ; chemin 2 : lus par nos commandes |
| Rôles, compositions, `math.deterministic` (DEC-136) | réduite | réduite | la page joue le rôle `solo` ou rejoint une partie selon ce que le moteur de la page sait faire ; le programme serveur n'est pas une sortie web ; `math.deterministic` y est prouvé à P8b (§3.12) |

## 9. Surface de commande
[09-01-p1-9-surface-de-commande.md](014-core-surface-de-commande.md)
### Réglages
[09-01-p1-9-surface-de-commande.md](014-core-surface-de-commande.md)
### Dans l'éditeur
[09-01-p1-9-surface-de-commande.md](014-core-surface-de-commande.md)
## 10. Stack et dépendances

Résolu le 2026-11-17 dans un projet d'essai hors du dépôt, toolchain 1.99.1, avec les
options ci-dessous ; contrôlé par `cargo-deny` 0.21.0 avec le `deny.toml` du dépôt
(`all-features = true`) : **licenses ok**, 60 paquets dans le fichier de verrouillage
(toutes cibles) avec `rtrb`, ajouté à la seconde passe. À la quatrième passe, deux projets
d'essai de plus, contrôlés de la même façon le 2026-11-17 : les lectures de la machine sous
Linux et Windows (`page_size`, `sysinfo`, `raw-cpuid` : **licenses ok**, 31 paquets) et les
candidates conditionnelles des maths et des tests (`ultraviolet`, `half`, `loom` :
**licenses ok**, 48 paquets). Après la mesure de `prep-memoire` (2026-11-18), deux dépendances
entrent, `quanta` (Q-D1) et `rustc-hash` (Q-F1) : leurs licences et celles de leur chaîne
ont été contrôlées par `cargo deny` avec le `deny.toml` du dépôt dans le projet du banc,
toutes options comprises (fiche `bench/prep-memoire/README.md`, « Candidates » : licences,
interdits et sources ok) ; `foldhash` y est déjà, par hashbrown. `brk_alloc` n'est **pas** dans
la table : c'est l'option (c) de la question 11, que le mainteneur n'a pas retenue (DEC-129) ;
elle ne reviendrait qu'avec la question, et seulement vérifiée (licences de toute la chaîne, options
de `mimalloc` qu'elle active, `cargo deny`, ancienneté) avant d'être seulement proposée (§6.4).
Le lot L0 refait de toute façon la résolution et le contrôle de toute la table en Rust 1.100
(DEC-118).

| Dépendance | Version | Options activées | Licence | Licences tirées par sa chaîne | Verdict |
|------------|---------|------------------|---------|-------------------------------|---------|
| `glam` (imposée) | 0.34.3 | `default-features = false`, `std`, `f64`, `i32`, `u32` | MIT OR Apache-2.0 | aucune autre dépendance | admise ; **retenue par `prep-maths`** sous tous les calculs sauf les quatre méthodes réécrites et les séries `wide` (§3.11.2, §3.11.3, DEC-122, DEC-123) |
| `wide` (imposée) | 1.7.1 | `default-features = false`, `std` | Zlib OR Apache-2.0 OR MIT | `safe_arch`, `bytemuck` : liste blanche | admise ; **retenue par Q-M3 et DEC-123** pour les séries SoA de M1 (`f32`, `f64`), M5 `f32`, M6 `f32`, M7 `f32`, M8 (`f32`, `f64`), M9 et la rotation M4-rotate (`f32`, `f64`) |
| `mimalloc` (imposée) | 0.1.52 (mimalloc 3.3.2) ; **seconde passe (DEC-154)** : la version qui embarque la dernière 3.x, prise par L0 (§6.7) | `default-features = false` ; `extended` : en version 3, seulement sur les cibles où il compile ; en version 2 (`mimalloc-v2`), partout hors du web, comme avant (amendement [`024-la-facade-coupee-en-deux-lots-l7a-et-l7b`](amendements/024-la-facade-coupee-en-deux-lots-l7a-et-l7b.md) points 33 et 285) (accordé par le point 285) | MIT | `libmimalloc-sys` (MIT, script de build : C compilé par `cc`), `cty` : liste blanche | admise ; **version 3, par le repli de la règle de Q-A2** (§12) ; la version 2 (option `v2`) reste une ligne à changer si la question 10 le demande |
| `quanta` | 0.13.0 | `default-features = false` | MIT | `libc` ; `portable-atomic` ; `raw-cpuid` (x86), `windows-sys` (Windows), `wasip1`, `wasip2`, `web-sys` (WebAssembly) : liste blanche (contrôlé dans le banc) | admise ; **retenue par Q-D1** (§3.3), revue par le amendement [`002-ce-que-la-compilation-de-core-l1-a-trouve`](amendements/002-ce-que-la-compilation-de-core-l1-a-trouve.md) : source de `ThreadStopwatch`, et de `MonotonicClock` dans le navigateur seulement ; seule dépendance de `t3dd_base` ; version et options inchangées |
| `bumpalo` (imposée) | 3.20.4 | `default-features = false`, `collections`, `allocator-api2` | MIT OR Apache-2.0 | `allocator-api2` 0.2.21 | admise |
| `slotmap` | 1.1.1 | défaut | Zlib | `version_check` (script de build) | **n'entre pas dans le moteur** (question 12, DEC-129 : les deux formes du pool sont à nous, §6.2) ; seul le banc `bench/pool` (L9), hors du workspace, la lie pour comparer |
| `hashbrown` | 0.17.1 | `default-features = false`, `default-hasher`, `inline-more`, `allocator-api2`, `equivalent` | MIT OR Apache-2.0 | `foldhash` (Zlib), `equivalent` | admise |
| `foldhash` | 0.2.0 | `default-features = false` | Zlib | aucune | admise ; déjà tirée par hashbrown, nommée en direct par `t3dd_collections` pour la graine explicite de `SeededMap` (`fast::SeedableRandomState`, §3.4) : aucun paquet de plus |
| `rustc-hash` | 2.1.3 | défaut | Apache-2.0 OR MIT | aucune | admise ; **retenue par Q-F1** : le hachage de `FastMap` (§3.4) |
| `crossbeam-queue` | 0.3.14 | défaut | MIT OR Apache-2.0 | `crossbeam-utils` | admise |
| `rtrb` | 0.4.1 | défaut | MIT OR Apache-2.0 | aucune | admise ; **retenue par Q-G1** (§3.5) |
| `boxcar` | 0.2.14 | défaut | MIT | aucune | admise |
| `arrayvec` | 0.7.8 | défaut | MIT OR Apache-2.0 | aucune | admise |
| `sysctl` | 0.7.1 | défaut ; sous `cfg(any(target_os = "macos", target_os = "ios", target_os = "tvos", target_os = "visionos"))`, les systèmes d'Apple que la crate porte (amendement [`001-ce-que-core-l1-core-l2-et-core-l0b-ont-trouve-d-impossible`](amendements/001-ce-que-core-l1-core-l2-et-core-l0b-ont-trouve-d-impossible.md), DEC-148 ; pas `target_vendor = "apple"`, qui prendrait aussi watchOS, où la crate ne compile pas son interface) | MIT | `libc`, `thiserror`, `bitflags`, `byteorder`, `enum-as-inner` (macro) : liste blanche | admise |
| `page_size` | 0.6.0 | défaut ; sous `cfg(any(target_os = "linux", target_os = "android", target_os = "windows"))` (amendement [`001-ce-que-core-l1-core-l2-et-core-l0b-ont-trouve-d-impossible`](amendements/001-ce-que-core-l1-core-l2-et-core-l0b-ont-trouve-d-impossible.md), DEC-148) | MIT/Apache-2.0 | `libc` (Unix), `winapi` (Windows) : liste blanche | admise ; conçue, non mesurée |
| `sysinfo` | 0.40.4 | `default-features = false`, `system` ; sous `cfg(any(target_os = "linux", target_os = "android", target_os = "windows"))` (amendement [`001-ce-que-core-l1-core-l2-et-core-l0b-ont-trouve-d-impossible`](amendements/001-ce-que-core-l1-core-l2-et-core-l0b-ont-trouve-d-impossible.md), DEC-148) | MIT | `libc`, `memchr` ; sous Windows aussi `windows` 0.62.2 et `ntapi` 0.4.3 : liste blanche | admise ; conçue, non mesurée |
| `raw-cpuid` | 11.6.0 | défaut ; seulement sur x86 et x86-64 | MIT | `bitflags` | admise ; conçue, non mesurée |
| `libm` (`002-boucle-d-image` A2) | 0.2.16 | `default-features = false` (sans l'option `arch`) ; **optionnelle**, prise par l'option `deterministic` de `t3dd_math`, qui active aussi l'option `libm` de glam (glam 0.34.3 la tire sans options : `[dependencies.libm]`, `default-features = false`, lu dans son manifeste) | MIT (contributions sous MIT ou Apache-2.0 : `LICENSE.txt`) | aucune dépendance ; un script de build qui ne fait que poser des `cfg` (`configure.rs`) | admise (MIT est dans la liste blanche) ; `cargo deny` refait par le lot qui écrit la clé |
| `ultraviolet` | 0.10.0 | `f64`, `int` | MIT OR Apache-2.0 OR Zlib | `wide` 0.7.33 (Zlib OR Apache-2.0 OR MIT), `safe_arch` 0.7.4, `bytemuck` : liste blanche | **écartée par Q-M4** (`prep-maths` : jamais plus rapide que `wide` direct, §3.11.3) ; n'entre pas dans le workspace |
| `half` | 2.7.1 | `default-features = false`, `std` | MIT OR Apache-2.0 | `cfg-if`, `zerocopy` 0.8.63 (BSD-2-Clause OR Apache-2.0 OR MIT) : liste blanche | conditionnelle : `f16`, seulement si la bibliothèque standard ne l'offre pas en stable au lot qui en a besoin (P3, P4) |
| `loom` (tests seulement) | 0.7.3 | défaut ; dépendance de développement de `t3dd_collections` | MIT | `generator`, `scoped-tls`, `tracing`, `tracing-subscriber` : liste blanche | admise ; test des ordres mémoire de `SequencedRing` (§3.4) |
| `memory-stats` | 1.2.0 | défaut | MIT OR Apache-2.0 | `libc`, `windows-sys` : liste blanche | admise |
| `getrandom` (dans `t3dd_engine` seulement) | 0.4.3 | défaut | MIT OR Apache-2.0 | `libc`, `cfg-if`, `r-efi` (licence au choix, une branche admise) | admise |
| `blake3` | 1.8.7 | `default-features = false`, `std` | CC0-1.0 OR Apache-2.0 OR Apache-2.0 WITH LLVM-exception | `arrayvec`, `constant_time_eq`, `cfg-if`, `cpufeatures` (MIT OR Apache-2.0) ; `cc` au build | admise ; entre avec son premier utilisateur |
| `memmap2` (seconde passe, T-CPU-9) | 0.9.12 | défaut | MIT OR Apache-2.0 (docs.rs, lu le 2026-11-18) | `libc` (Unix) ; sous Windows, les liaisons du système que la crate tire : **à contrôler** par `cargo deny` au lot L0 | admise sous réserve du contrôle de L0 ; `DirectBuffer` seulement, `MmapMut::map_anon` et `advise` (sûres) ; jamais une projection de fichier (`unsafe`) |
| `bytemuck` (seconde passe) | celle que tire déjà `wide` | `derive` | Zlib OR Apache-2.0 OR MIT | `bytemuck_derive` (macro) : liste blanche | admise ; la vue typée d'un `DirectBuffer` (§6.7) |
| `fearless_simd` (seconde passe, T-CPU-12) | 1.0 | — | Apache-2.0 OR MIT d'après l'étude (lue sur 0.4.1 et le dépôt ; **la 1.0 n'est pas vérifiée**) | **à contrôler** dans le projet du banc | **n'entre pas dans le workspace** : banc `prep-maths` seulement (DEC-154) ; s'il gagne, son entrée se décide par amendement, licence et chaîne vérifiées |
| `allocation-counter` (tests seulement, binaire de test à part) | 0.8.1 | aucune option | MIT/Apache-2.0 | aucune | admise ; **retenue par Q-E2** : comptage par thread, juste quand 7 autres threads allouent (§12) |
| `signal-hook` (dans `t3dd_engine` seulement, amendement [`051-l-arret-sur-un-signal-du-systeme`](amendements/051-l-arret-sur-un-signal-du-systeme.md)) | 0.4.6 | `default-features = false`, `iterator` ; sous `cfg(unix)` | MIT OR Apache-2.0 | `libc`, `signal-hook-registry` 1.4 (MIT OR Apache-2.0) : liste blanche | admise ; l'écoute des signaux d'arrêt sous Unix |
| `ctrlc` (dans `t3dd_engine` seulement, amendement [`051-l-arret-sur-un-signal-du-systeme`](amendements/051-l-arret-sur-un-signal-du-systeme.md)) | 3.5.4 | défaut (sans `termination`) ; sous `cfg(windows)` | MIT OR Apache-2.0 | `windows-sys` 0.61 (MIT OR Apache-2.0) sous Windows ; `nix` et `dispatch2`, au fichier de verrouillage, ne se construisent pas : liste blanche | admise ; les événements de la console sous Windows ; conçue, non mesurée |
| `libc` (dans `t3dd_unix_signal_disposition`, et pour l'essai `stop_on_signal` de `p1-simulation`, `002-boucle-d-image` A53) | 0.2.191 | défaut ; sous `cfg(unix)` | MIT OR Apache-2.0 | aucune | admise ; l'appel `sigaction` de la crate-frontière ; le numéro de `SIGTERM` dans l'essai |
| `cap` (tests seulement, option `counting`) | 0.1.2 | `stats` | MIT OR Apache-2.0 | aucune | admise ; **retenue par Q-E1** : compte juste, et enveloppe mimalloc 3 (§12) |

Écartées par la mesure de `prep-memoire` (§12) : `stats_alloc` 0.1.10 (Q-E1 : aussi juste que
`cap`, mais seulement autour de l'allocateur du système en Rust stable, alors que `cap`
enveloppe mimalloc 3) ; `bumpalo-herd`, `bump-scope`, `blink-alloc` (Q-B1 : aucune plus rapide
que bumpalo) ; `thunderdome`, `slab` (références de vitesse de la partie C, aucune question ne
les retenait) ; `slotmap` (question 12, DEC-129 : notre pool reste ; la crate ne sert qu'à la
comparaison de `bench/pool`) ; `snmalloc-rs` et `tikv-jemallocator` (références de la partie A ; snmalloc
revient à la question 10). Écartées pendant le contrôle : `libproc` 0.15.0 (MIT, aurait lu l'empreinte) lance
`bindgen` et demande la bibliothèque de Clang au build : trop lourd pour C-1, gardée pour le
banc seulement ; `tracking-allocator` (MPL-2.0, refusée par DEC-061) ; `assert_no_alloc`
(BSD-1-Clause, absente de la liste blanche) ; `ustr` (BSD-2-Clause-Patent, absente) ;
`dispatch2` (sa source d'événements est `unsafe` à appeler, §6.4) ; `win32job` 2.1.0 (MIT OR
Apache-2.0, interface sûre, mais ne sait que créer un objet de tâche, pas lire celui du
processus, §6.3) ; `windows` et `windows-sys` pour la limite d'objet de tâche et la
notification de ressource mémoire (appels `unsafe`, §6.3 et §6.4).

Aucun écart à la stack imposée : mimalloc, bumpalo, glam et wide sont retenus ; pour les
maths, `prep-maths` le confirme (§3.11.3) : glam en général, `wide` pour les séries où il gagne hors du bruit (DEC-123), et
quatre méthodes réécrites chez nous, sans dépendance (DEC-122). Pour la mémoire,
`prep-memoire` le confirme aussi (§12) : mimalloc reste (Q-A1 : l'allocateur du système est
4,6 à 6,8 fois plus lent hors du bruit de 64 octets à 1 Kio à 8 threads), en version 3 (Q-A2),
et bumpalo reste (Q-B1). Un écart ne viendrait que d'une réponse du mainteneur à la question 10
(snmalloc), chiffres à l'appui.

**La bibliothèque de maths de Trillion3D n'est pas dans cette table** (DEC-122) : ce n'est ni
une dépendance ni une source de code. Seules quatre de ses méthodes, plus rapides hors du
bruit, sont réécrites dans `t3dd_math` sous nos noms (§3.11.4, « Les méthodes réécrites ») ;
cela n'ajoute aucun paquet au fichier de verrouillage, et `cargo-deny` n'a rien à en dire. Ses
fonctions de fdlibm (`scalar::acos`, `scalar::trig`) n'entrent pas. La crate `libm`, elle,
entre sous l'option `deterministic` (`002-boucle-d-image` A2, ligne de la table ci-dessus) : c'est une
dépendance publiée par l'équipe de Rust, pas un code tiré de Trillion3D. La crate
`trillion3d-math` n'est liée que par les projets de banc hors du workspace (`prep-maths`) ;
`crate-graph` refuse toute dépendance vers elle dans le workspace (garde-fou).

**Les features de ce design (DEC-117).** `counting` (`t3dd_alloc`), `deterministic`
(`t3dd_math`), `instrumentation-on-demand` (`t3dd_profiling`, lot LT), et, dans un jeu,
`t3dd-development` et `t3dd-test` (§3.2) : **aucune n'est propre à une plateforme**, toutes
compilent sur macOS, Linux et Windows. Les dépendances limitées à un système (`sysctl`,
`page_size`, `sysinfo`, `raw-cpuid`, `libm` sous son option) le sont par une cible
(`[target.'cfg(…)'.dependencies]`) ou par l'option `deterministic`, pas par une feature propre
à une plateforme : elles n'entrent pas dans la règle. Les cibles de ces tables
(`[target.'cfg(…)'.dependencies]` de `t3dd_alloc`) sont celles de la table ci-dessus, écrites
dans le manifeste par `core-L3` ; le commentaire de la section « Foundation » du `Cargo.toml`
racine qui disait « `sysctl` on macOS ; `page_size` and `sysinfo` on Linux and Windows » suit
(amendement [`001-ce-que-core-l1-core-l2-et-core-l0b-ont-trouve-d-impossible`](amendements/001-ce-que-core-l1-core-l2-et-core-l0b-ont-trouve-d-impossible.md)).

**La toolchain (DEC-118).** Les résolutions et les essais de ce design ont été faits avec
1.99.1. La toolchain passe à Rust 1.100 par le lot `lot/P1-toolchain-1-100`, avant tout lot
de ce design : le lot L0 refait la résolution et le contrôle `cargo-deny` des dépendances
ci-dessus avec 1.100, et corrige une version si la résolution change ; les essais compilés
(§6.1, §10) sont repris par les tests des lots L3 et L7 (le test de compilation qui doit
échouer, la déclaration de l'allocateur global sous `unsafe_code = "forbid"`), donc sous
1.100.

**Les trois critères de DEC-102, par choix.** Pour les maths, la table complète est en
§3.11.1. Pour les autres :

| Choix | Ce qu'il sait faire | Ce qui lui manque, et qui le complète | Ce que changer toucherait |
|-------|---------------------|----------------------------------------|---------------------------|
| allocateur global : mimalloc 3 | toutes tailles, libération depuis un autre thread sans verrou global, purge différée, statistiques (`stats_json`), grandes pages sur Linux et Windows | **rendre la mémoire de lui-même** : mesuré, rien en 5 s tant qu'aucune page ne se libère (§6.4) ; le forcer : son option `purge_delay` posée avant le lancement, ou un appel C (`mi_collect`) que la crate n'offre pas sans `unsafe` (question 11, §6.4) ; régler ses options à chaud : des appels C ; lire l'empreinte : rien chez lui | **une ligne** : le type que nomme `install_engine_allocator!` (et l'option `v2` pour la version 2) ; aucune autre crate ne voit l'allocateur |
| arène de tâche : bumpalo | allocation par avancée, remise à zéro qui garde le plus grand bloc, collections dans l'arène (`allocator-api2`) | partage entre threads : absent, voulu (§6.1) ; portées vérifiées : par notre emprunt de tâche | l'intérieur de `WorkerArena` et `TaskScratch` (`t3dd_alloc`) ; leurs signatures ne nomment pas bumpalo |
| pool : chez nous, par blocs et à plat (DEC-129) | notre témoin : parcours 1,2 à 7,7 fois plus rapide que `SlotMap` ; `slotmap` : lecture par handle plus rapide sur des gros objets et par handle périmé, grâce à sa génération qui dit aussi l'occupation | blocs sans déplacement et rendus par bloc : absents de `slotmap`, d'où notre pool ; ses retards de lecture face à `slotmap` se corrigent en reprenant cette idée (§6.2), vérifiés par `bench/pool` | l'intérieur de `Pool<T>` ; les handles sont les nôtres (`RawHandle`) |
| tables : hashbrown, hachage `rustc-hash` (Q-F1) ; `foldhash` à graine pour les clés venues de l'extérieur | adressage ouvert, recherche par groupes, allocateur au choix, hachage au choix | une graine contre les clés choisies pour se heurter : absente de `rustc-hash`, d'où `SeededMap` (§3.4) | les alias `FastMap`, `SeededMap` et ce qui appelle une méthode propre à hashbrown (son API est celle de la bibliothèque standard, presque à l'identique) ; changer de hachage est une ligne (`FastHash`) ; une enveloppe n'est pas retenue : les méthodes sont les mêmes que celles de la bibliothèque standard, le changement resterait local |
| file à plusieurs producteurs : `crossbeam-queue` | file bornée sans verrou, sans nœud par message | écraser le plus ancien sans boucle : absent (d'où les anneaux par thread du journal) | l'intérieur de `BoundedQueue<T>` |
| anneau à un producteur : `rtrb` | sans attente, sans verrou, sans allocation après création | — | l'intérieur de `SpscRing<T>` |
| anneau à lecteurs sans verrou : chez nous | — (aucune bibliothèque retenue) | écrit en Rust sûr (§3.4) | — |
| noms : `boxcar` | tableau en ajout seul, lecture sans verrou | l'internement : notre table fragmentée | l'intérieur de la table des noms ; `NameId` est à nous |
| petits conteneurs : `arrayvec` | capacité fixe, jamais d'allocation | — | l'intérieur de `InlineVec` |
| lecture du système : `sysctl` (systèmes d'Apple), `page_size`, `sysinfo` (Linux, Android, Windows), `raw-cpuid` (x86), `memory-stats` | clés du noyau, page, mémoire physique, disponible et limite de groupe de contrôle, ligne de cache sur x86, mémoire résidente | lecture sans allocation, empreinte, limite d'objet de tâche sous Windows, ligne de cache sous Windows sur ARM : absentes (§6.3, §6.4, §13) | les fonctions de lecture de `t3dd_alloc` (`read_machine_memory_facts`, `read_memory_allowance`, la lecture de la pression) |
| empreinte de contenu : `blake3` | empreinte de 256 bits, rapide, stable | — | l'intérieur de `ContentHash` ; **pas** la valeur des empreintes déjà écrites : un changement d'algorithme change le format (version de format) |
| allocateurs de comptage : `cap` (tout le processus, Q-E1) ; `allocation-counter` (par thread et par portée, Q-E2) | compter les allocations, globalement ou par thread | l'attribution par tâche : la sonde de l'ordonnanceur (§12) ; un coût bas à plusieurs threads (`cap` : 1,6 à 1,8 µs la paire à 8 threads, contre 6 à 78 ns pour mimalloc 3 seul : test seulement) | la macro `install_counting_allocator!` |
| chronomètre d'un fil : `quanta` (Q-D1, revue par le amendement [`002-ce-que-la-compilation-de-core-l1-a-trouve`](amendements/002-ce-que-la-compilation-de-core-l1-a-trouve.md)) | lecture du compteur du processeur, sans thread de fond ; retombe sur l'horloge du système sans compteur | un étalonnage au premier appel (au plus 200 ms) : fait au démarrage (§3.7) ; aucun ordre entre fils (lecture sans barrière) : d'où un type qui ne passe pas d'un fil à l'autre | l'intérieur de `ThreadStopwatch` (et de `MonotonicClock::now` dans le navigateur) ; `NanoDuration` et `Nanos` ne changent pas |

### Frontières non Rust
[10-01-frontieres-non-rust.md](016-core-frontieres-non-rust.md)

Lignes de tableau citant une dépendance, copiées ici pour les contrôles (le texte intact est dans la partie ci-dessus) :

| `crossbeam-queue`, `crossbeam-utils` | projet crossbeam, base de la concurrence de l'écosystème |
## 11. Alternatives rejetées

| Alternative | Pourquoi elle était envisageable | Pourquoi elle est rejetée |
|-------------|----------------------------------|---------------------------|
| **Une feature Cargo par module sur la façade** (`t3dd_engine/sky`…) | une seule dépendance pour le jeu ; Cargo l'outille | la façade dépend alors de **tous** les modules : sa liste de dépendances optionnelles est une liste écrite à la main que chaque nouveau module modifie (le défaut `BLD-F10`, CL-11) ; un changement du jeu de features recompile la façade ; les features s'unifient entre tous les paquets construits dans une même invocation (https://doc.rust-lang.org/cargo/reference/resolver.html, « Features », lu le 2026-11-17) : un build qui prend l'éditeur et le jeu ensemble (`--workspace`) donnerait au jeu les modules de l'éditeur ; 2ᴺ combinaisons, dont la CI ne construit que deux (`--all-features` et rien) : DEC-099 serait tenue sur le papier seulement |
| **Inscription au moment de l'édition de liens** (sections distribuées, constructeurs avant `main`) | aucune liste du tout | repose sur l'éditeur de liens et sur du code exécuté avant `main` : ordre non maîtrisé (contraire à EX-4), crate liée mais non référencée retirée par l'éditeur de liens selon la plateforme, `unsafe` dans les bibliothèques de ce genre ; rien de lisible par des données (EX-12) |
| **Bibliothèques dynamiques chargées par nom** | ajout sans relier le jeu | chargement d'une bibliothèque : `unsafe` ; comportement différent entre éditeur et jeu (`BLD-F11`) ; perte de l'optimisation à l'édition de liens. Le rechargement à chaud se conçoit en P7 |
| **Tout compiler, choisir à l'exécution** | le plus simple | contraire à DEC-101 : un module non choisi serait livré |
| **Un fichier de projet séparé qui liste les modules**, en plus de Cargo | lisible par l'auteur | deux listes à tenir d'accord ; les dépendances Cargo sont déjà des données, et les commandes `project.module.*` les éditent |
| **Des phases de démarrage nommées** | éprouvées | c'est la forme qu'on dépasse (CL-10) : le graphe suffit et donne un ordre total |
| **Un allocateur de frame partagé avec verrou par arène** (`bumpalo-herd`, réserve de `bump-scope`) | durée de vie partagée toute faite | un verrou de la bibliothèque standard à chaque prise d'arène, même non disputé ; l'arène possédée par la boucle du worker et prêtée à la tâche s'en passe (§6.1, essai A). Gardées comme témoins de mesure |
| **Prêter à un worker persistant l'arène pour toute une étape** | partage des données d'une étape entre tâches | refusé par le compilateur sans `unsafe` (essai du §6.1) ; le partage passe par un `FrameBuffer`, ou par une portée si l'ordonnanceur en offre une |
| **Une seule file partagée pour le journal** | une seule structure, ordre d'arrivée direct | une opération atomique sur la même ligne de cache à chaque écriture, par 8 à 12 workers ; écraser le plus ancien y est une boucle (§3.5) ; Q-G1 mesuré **dans le bruit au sens de DEC-103** (la file disperse : écarts interquartiles de 463 et 331 ns) : la règle prend son repli, l'anneau par thread. Pour information : 99e centile d'une écriture de 21 et 46 µs à 8 et 12 écrivains, mais des écrivains ralentis qui perdent moins (§3.5) |
| **Un minuteur de vidage du journal qui s'allonge au repos** (proposé par `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`) | ramène les réveils au repos de 10 à environ 2 par seconde | le réveil par l'écrivain qui remplit un anneau vide, seulement quand la boucle est au repos (« réveil armé »), en fait 0 et ne coûte qu'une lecture atomique pendant le jeu (§3.5) |
| **Un plafond fixe du nombre d'écrivains du journal** (seconde passe) | une table de taille fixe | contraire à DEC-105 : au-delà, un thread perdait tout ce qu'il écrivait ; liste en ajout seul, sans plafond (§3.5) |
| **Le filtre mémoire de `kqueue` pour être prévenu de la pression** | une interface sûre (`nix`), aucun réveil | essayé : refusé par le noyau pour un programme ordinaire (§6.4) |
| **Arrêt dans l'ordre inverse des fins de démarrage** (première passe) | un module s'arrête après ceux qui ont fini avant lui | dépend de l'horloge dès que des modules démarrent en parallèle : pas reproductible (EX-4, CL-10) ; remplacé par l'inverse du tri (§3.7) |
| **Un pool à plat par défaut** | une indirection de moins à la lecture : mesuré, 33 à 41 % de lecture en moins quand le pool tient dans le cache (Q-C2) | grandir déplace tous les objets au milieu d'une frame (D15) : mesuré, jusqu'à 3,24 ms pour une insertion à 1 048 576 emplacements de 256 octets ; rien ne se rend par bloc. **Gardé comme choix par pool**, capacité fixée au chargement (§6.2, `memory.pool.layout`) |
| **mimalloc 2 par défaut** | 5 fois plus rapide que la 3 à 1 Kio à 8 threads, hors du bruit (Q-A2) | pas encore : A2 est dans le bruit partout sur la machine chargée, et la 3 est 19 à 25 % plus rapide sur les petits blocs à 1 et 4 threads ; le mainteneur garde la 3 et fait remesurer au calme (question 10 (a), DEC-129) ; la 2 la remplacera si elle gagne au-delà du bruit en moyenne sur cette mesure (règle de combinaison, §12, lue avec DEC-130 : plus de seuil de 10 %) |
| **snmalloc comme allocateur global** | rend la mémoire dès la libération, aussi rapide que mimalloc 3 sur les petits blocs et 6 fois plus à 1 Kio à 8 threads (A1, A5) | 2,3 à 2,8 fois plus lent que mimalloc 3 sur les grands tampons qui croissent jusqu'à 64 Mio (A3, hors du bruit) : rendre à chaque libération se paie à chaque nouvelle demande ; hors de la stack imposée ; bibliothèque C++ construite par `cmake`, dont le temps de build (C-1) n'est pas mesuré. Proposé au mainteneur, question 10 (c), sans recommandation |
| **L'horloge de la bibliothèque standard pour tout** (`std::time::Instant`) | aucune dépendance dans `t3dd_base` | 13,4 fois plus chère que `quanta` par lecture, hors du bruit (Q-D1) : une durée mesurée sur un même fil n'a pas besoin de l'ordre entre fils et la paierait pour rien. **amendement [`002-ce-que-la-compilation-de-core-l1-a-trouve`](amendements/002-ce-que-la-compilation-de-core-l1-a-trouve.md) : retenue pour `MonotonicClock`**, l'horloge des instants comparés entre fils |
| **`quanta` pour tout** (première réponse de Q-D1, amendement [`002-ce-que-la-compilation-de-core-l1-a-trouve`](amendements/002-ce-que-la-compilation-de-core-l1-a-trouve.md)) | une seule horloge, la plus rapide | recule entre fils : 61 760 et 64 825 lectures sur deux essais de 8 fils × 100 000, plus petites qu'une lecture publiée avant elles, jusqu'à 959 ns (DEC-228) ; un journal ou des événements datés ainsi se trient dans le mauvais ordre |
| **Une seule horloge à deux lectures** (`now` exacte, `now_fast` rapide, rendant toutes deux un `Nanos`) (amendement [`002-ce-que-la-compilation-de-core-l1-a-trouve`](amendements/002-ce-que-la-compilation-de-core-l1-a-trouve.md)) | un seul type | rien n'empêche de comparer une lecture rapide d'un fil à celle d'un autre : la faute ne se voit qu'à l'exécution, rarement ; deux types, dont l'un ne passe pas d'un fil à l'autre et ne rend que des durées, la refusent à la compilation |
| **Un chronomètre qui rend des instants marqués de leur fil** (amendement [`002-ce-que-la-compilation-de-core-l1-a-trouve`](amendements/002-ce-que-la-compilation-de-core-l1-a-trouve.md)) | des instants rapides, plus souples qu'une durée | chaque comparaison vérifie le fil à l'exécution, donc coûte et peut échouer ; le type non `Send` qui ne rend que des durées dit la même règle sans rien vérifier en marche |
| **Le journal daté au chronomètre rapide, puis recalé ou trié** (amendement [`002-ce-que-la-compilation-de-core-l1-a-trouve`](amendements/002-ce-que-la-compilation-de-core-l1-a-trouve.md)) | 1,3 ns au lieu de 17 ns par écriture retenue | recaler chaque fil sur l'horloge du système à intervalle ne corrige pas un recul de quelques centaines de nanosecondes entre deux écritures proches ; l'ordre reste faux là où il compte (§3.5) |
| **`foldhash` pour toutes les tables** | le défaut de hashbrown, aucune dépendance de plus | plus lent que `rustc-hash` hors du bruit sur 5 des 8 recherches mesurées, jamais plus rapide (Q-F1) ; gardé là où sa graine sert (`SeededMap`, §3.4) |
| **`rustc-hash` pour toutes les tables** | une seule table, la plus rapide | sans graine : des clés venues de l'extérieur (requêtes, fichiers) peuvent être choisies pour se heurter ; `SeededMap` les protège, dans la limite que `foldhash` dit lui-même, et SipHash face au réseau (§3.4) |
| **Inscrire chaque conteneur gardé comme cible de vidage partagée** (première passe) | un vidage central | un conteneur possédé par un module n'est pas `'static` : il faudrait un verrou ou un compteur de références ; l'étape `trim` passe par son propriétaire (§6.4) |
| **Une pile à marques** | familière | la libération dépend de l'ordre des marques ; en Rust, l'emprunt l'exprime mieux |
| **Comptage de références par bloc pour les données de frame** | durées qui se chevauchent entre threads | un atomique par allocation et par libération ; l'emplacement de frame (`FrameBuffer`) couvre le chevauchement entre étages sans compteur |
| **Suivi par étiquette dans l'allocateur global** | attribue chaque allocation | `unsafe` à nous (enveloppe de `GlobalAlloc`) et coût sur chaque allocation : le défaut `MEM-F5` ; inutile quand le chemin chaud n'alloue pas (§6.5) |
| **Réexporter les types de glam** (première passe de ce design) | le build le plus court, l'API complète de glam | un changement de bibliothèque toucherait tout appel d'une méthode dans tout le moteur : contraire à DEC-102 (« ne pas être limité par un mauvais choix ») ; remplacée par nos types enveloppes (§3.11.4) |
| **Recopier toute l'API de glam dans nos enveloppes** | aucune méthode ne manquerait | des centaines de méthodes jamais appelées, du temps de build pour rien ; l'API grandit à la demande |
| **Une crate-frontière dédiée à l'allocateur de test** (DEC-076) | prévue par le brief | deux bibliothèques éprouvées le font sans `unsafe` de notre côté (§10) |
| **Source d'événements du système pour la pression** (`dispatch2`) | réaction immédiate | constructeur `unsafe` dans la version 0.3.1, gestionnaire sur un thread du système hors de l'ordonnanceur ; la lecture périodique, une fois par seconde, suffit à réagir avant l'alerte critique |
| **Forcer mimalloc à rendre (`mi_collect`) par une crate-frontière à nous** | rendre tout de suite | sa nécessité est **établie** par la mesure (Q-A3 : 0 % rendu en 5 s, §12) ; mais deux voies sans `unsafe` restent à mesurer (délai de purge à zéro, coup de pouce, §6.4) : DEC-083 les fait passer d'abord ; le mainteneur a retenu cet ordre (question 11 (a), DEC-129) : la crate-frontière n'est que l'option (b), si la question revient, pas une demande de ce design |
| **Prendre `brk_alloc` pour appeler `mi_collect`** (proposé à la première passe de cette mesure) | une fonction sûre, aucun `unsafe` chez nous | non vérifiée : licence lue sur docs.rs seulement, chaîne et options de `mimalloc` non contrôlées, `cargo deny` non passé ; publiée le 2026-10-30, petite, liée à un autre projet : pas une bibliothèque éprouvée au sens de la règle 07 ; option (c) de la question 11, non retenue (DEC-129) |
| **Rendre la mémoire « fermement »** (crate-frontière qui appellerait le système au lieu de « réutilisable ») | le résident baisserait aussi | lecture de l'architecte sur la mesure de snmalloc, à confirmer par Q-A3 bis (Q-A4, `Q-6`) : ce que « réutilisable » retire de l'empreinte, macOS l'a compté reprenable en entier (1 020 Mio sur 1 020 avec snmalloc, même appel du système) ; rendre « fermement » ne gagnerait rien |
| **`tracing` comme journal du moteur** | standard de l'écosystème | formatage et allocations chez les abonnés courants, génériques lourds à la compilation ; un raccord froid suffit pour les bibliothèques tierces |
| **Noms internés insensibles à la casse, en double table** | comme chez l'app de référence | double mémoire et double recherche (`core-memoire-conteneurs.md` §12) ; normaliser à la surface suffit |
| **Publier la bibliothèque de maths de Trillion3D sous une licence permissive et la prendre en dépendance** (conseil de la quatrième passe, question 1 du §13) | une version fixée, une seule crate qui en dépend | ni dépendance ni code repris (DEC-122) : seules quatre méthodes plus rapides hors du bruit sont réécrites sous nos noms (§3.11.4) |
| **Verser dans `t3dd_math` le code de la bibliothèque de maths de Trillion3D qui gagne ou qui seul égale le web** (DEC-109, sixième passe) | identité au bit près avec le web dans le cœur ; code déjà écrit | remplacé par DEC-122 : la performance avant tout ; l'égalité avec le web se traite à l'export ; du code repris aurait demandé une étude et une relecture emprunt par emprunt, et aurait fait entrer des fonctions d'origine Sun (fdlibm) |
| **Une voie exacte (`exact`) dans le cœur, tenue par un test de valeurs de référence du web** (cinquième et sixième passes) | un cook et un export identiques au web par construction | DEC-122 : pas un critère du cœur ; le cœur prend la forme la plus rapide, l'export (`docs/specs/P8-editeur-complet-export-web-et-ia/374-export-web/003-export-web-sommaire-et-validation.md`, P8b) convertit et vérifie |
| **Une seule option `t3dd-development` pour tout ce qui ne va pas dans le jeu livré** (quatrième passe) | une marque à deux valeurs, plus simple | ne distingue pas les deux sorties « test » et « production » de DEC-113 : le pilotage (`link`) doit rester dans un jeu de test et partir d'un jeu de production ; d'où la marque `test` et l'option `t3dd-test` (§3.2) |
| **Une option du jeu par module marqué** (`t3dd-dev-<module>`, envisagée à la cinquième passe) | ajuster chaque préparation module par module | écartée : le mainteneur a retenu la lecture des architectes de « ajuster module par module » (DEC-113 ; DEC-224, question 17 (a), §3.2). La marque, changée par `project.module.set` ou dans la fenêtre des modules, ajuste déjà module par module, et une option par module multiplie les combinaisons à construire et à prouver (DEC-099) (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/003-commandes-architecture.md` §3.2.3) |
| **Promettre des temps de compilation avant la mesure** (conseil de la quatrième passe, question 5 du §13) | un objectif écrit dès le design | sans mesure sur du vrai code, un chiffre n'est qu'une supposition ; le mainteneur veut le plus rapide possible, avec des seuils fixés au rapport de P1 après la première mesure (DEC-111) |
| **Laisser la lumière indirecte hors du jeu de modules par défaut** (conseil de la quatrième passe, question 6 du §13) | le module le plus coûteux pour la carte graphique | le mainteneur la prend par défaut (DEC-112) : l'image est plus belle sans réglage ; l'auteur la retire d'une commande ou d'un clic s'il n'en veut pas |
| **Une cadence en nombre flottant** (`f64` hertz) (seconde passe) | une seule valeur, lisible | 29,97 n'est pas 30000/1001 en binaire ; une somme d'intervalles flottants dérive ; deux cadences égales peuvent ne pas se comparer égales ; la fraction entière, réduite, est exacte et coûte une multiplication et une division en 128 bits (§3.13) |
| **Lire `29.97` comme 30000/1001** (seconde passe) | ce que tape un monteur | une correction silencieuse (REG-14) : 29,97 peut aussi vouloir dire 2997/100 ; le refus donne la forme exacte en indice, une fois |
| **Une bibliothèque de code temporel** (`libltc`) | décodage du code audio déjà écrit | LGPL, refusée (DEC-061) ; la règle des images sautées tient en quelques lignes (§3.13) |
| **Mettre les pools dans des blocs directs du système** (seconde passe) | ils rendraient leur mémoire au moment voulu | il faudrait implémenter le trait d'allocateur, marqué `unsafe` par Rust, ou réinterpréter des octets en objets quelconques ; `DirectBuffer` se limite aux types `Pod`, sans `unsafe` (§6.7) |
| **mimalloc partout, téléphones compris** (conseil de l'étude, option a) | un seul allocateur, mesurable avant de choisir | le mainteneur a choisi la protection matérielle d'abord (DEC-153) |
| **Grandes pages allumées par défaut sous Linux** (option c de l'étude) | un gain possible sur les gros tas | non mesuré, et une mémoire résidente plus grosse ; DEC-154 : éteintes par défaut (§6.7) |
| **Les noms de modules de l'étude, en français** (`pnj`, `foule`, `pnj-langage`) (seconde passe) | ceux de l'étude | un nom de module est un identifiant du code et un domaine de commandes : en anglais (`07-conventions-rust.md`) ; la correspondance est dans la table du §3.2 |
| **Les conversions de couleur dans `t3dd_base`** (seconde passe) | l'étiquette et le calcul ensemble | `t3dd_base` n'a pas de maths (DEC-072) : l'étiquette ici, les calculs dans `t3dd_math` (P3c) |
| **git par une bibliothèque liée** (`git2`, qui lie libgit2 ; `gix`) (seconde passe) | aucun programme externe à trouver | libgit2 est sous GPL avec exception de liaison, hors de la liste blanche (DEC-061) ; `gix` est admis par sa licence mais lourd pour le temps de build, pour quatre appels ; le programme du système est ce que DEC-145 retient, derrière une interface qui admettra d'autres fournisseurs |
| **Une crate de dessin de débogage dès P1** (seconde passe) | la place et le code ensemble | rien ne dessine en P1 (pas de rendu) ; la place, la règle de coût nul et la preuve d'absence sont posées ici, la crate naît avec son premier dessin (P3b, §3.15) |
| **Des textes statiques par numéro, dans une table inscrite au `declare`** (amendement [`001-ce-que-core-l1-core-l2-et-core-l0b-ont-trouve-d-impossible`](amendements/001-ce-que-core-l1-core-l2-et-core-l0b-ont-trouve-d-impossible.md)) | une place par texte au lieu d'une copie | le `declare` ne voit pas les endroits du code où la macro crée un site ou un message ; une inscription à l'édition de liens dépend de l'éditeur de chaque plateforme (ligne plus haut) ; un texte quelconque `&'static str` n'a pas de numéro sans une table de recherche par adresse sur le chemin de l'écrivain. Retenu : le texte est copié (quelques octets), le site prend son rang chez le service, seul écrivain de l'historique |
| **Les étiquettes de type prises dans le gabarit ou le site, 13 valeurs au lieu de 12** (amendement [`001-ce-que-core-l1-core-l2-et-core-l0b-ont-trouve-d-impossible`](amendements/001-ce-que-core-l1-core-l2-et-core-l0b-ont-trouve-d-impossible.md)) | une place de plus | il faudrait déduire à la compilation le type de chaque argument de la macro, dans un `static`, et un texte de longueur variable demande encore sa longueur ; un enregistrement qui se lit sans son site est plus sûr à relire (fichier du journal, rejeu) ; le coût est un mot écrit par enregistrement |
| **Les clés des détails rangées dans l'erreur** (couples clé, valeur ; amendement [`001-ce-que-core-l1-core-l2-et-core-l0b-ont-trouve-d-impossible`](amendements/001-ce-que-core-l1-core-l2-et-core-l0b-ont-trouve-d-impossible.md)) | des détails sans lien avec le texte | 16 octets par clé : l'erreur dépasse le seuil de 128 octets du lint `clippy::result_large_err` ; les noms du gabarit sont déjà ces clés, et les retrouver dans le texte aide qui le lit |
| **Un chemin de champ en rangs fixes de 32 bits** (`[u32; 8]`, amendement [`001-ce-que-core-l1-core-l2-et-core-l0b-ont-trouve-d-impossible`](amendements/001-ce-que-core-l1-core-l2-et-core-l0b-ont-trouve-d-impossible.md)) | le plus simple à lire | 8 pas pour 33 octets, quand l'écriture à longueur variable en donne jusqu'à 31 dans 32 octets, et au moins 6 de toute taille ; décoder un rang coûte quelques instructions, hors de la frame |
| **Le nom des courbes dans `t3dd_math`** (amendement [`001-ce-que-core-l1-core-l2-et-core-l0b-ont-trouve-d-impossible`](amendements/001-ce-que-core-l1-core-l2-et-core-l0b-ont-trouve-d-impossible.md)) | le nom et le calcul ensemble | `t3dd_base` porte la courbe d'un `ColorSpace` et ne peut pas dépendre des maths ; deux énumérations aux mêmes valeurs seraient à tenir d'accord |
| **Nos propres fonctions transcendantes sous `deterministic`** (sin, cos, exp, ln, atan, asin, acos, atan2, tan, pow, écrites par `core-L2` ; amendement [`001-ce-que-core-l1-core-l2-et-core-l0b-ont-trouve-d-impossible`](amendements/001-ce-que-core-l1-core-l2-et-core-l0b-ont-trouve-d-impossible.md)) | aucune dépendance de plus ; écrites et à 1 à 3 ulp | moins précises que `libm` (seuil de 1 ulp retenu, §3.12) ; une surface de calcul à prouver et à tenir seuls, pour chaque domaine et chaque argument extrême ; leur origine (formes et coefficients) devrait être établie pour écarter tout emprunt à fdlibm par Trillion3D (DEC-122) ; `libm` est petite, sans dépendance, sous MIT, tenue par l'équipe de Rust, et glam sait déjà la prendre. Leur vitesse face à `libm`, sous l'option, n'est pas mesurée : `bench/maths-enveloppe` (L9) mesure `libm` face aux fonctions du système, et une forme plus rapide au-delà du bruit, à précision égale, reviendrait par amendement (DEC-130) |

## 12. Plan de tests et de mesures
[12-01-p1-12-plan-de-tests-et-de-mesures.md](017-core-plan-de-tests-et-de-mesures.md)
### Résultats de `prep-memoire`
[12-01-p1-12-plan-de-tests-et-de-mesures.md](017-core-plan-de-tests-et-de-mesures.md)
## 13. Écarts, risques, questions ouvertes
[13-01-p1-13-ecarts-risques-questions-ouvertes.md](019-core-ecarts-risques-questions-ouvertes.md)
### Préparation de la validation (DEC-223, 2026-11-19)
[13-01-p1-13-ecarts-risques-questions-ouvertes.md](019-core-ecarts-risques-questions-ouvertes.md)
### Passe de cohérence (2026-11-19) : ce qui a changé, et où
[13-01-p1-13-ecarts-risques-questions-ouvertes.md](019-core-ecarts-risques-questions-ouvertes.md)
### Troisième passe d'amendement (2026-11-18) : ce qui a changé, et où
[13-01-p1-13-ecarts-risques-questions-ouvertes.md](019-core-ecarts-risques-questions-ouvertes.md)
### Seconde passe d'amendement (2026-11-18) : ce qui a changé, et où
[13-01-p1-13-ecarts-risques-questions-ouvertes.md](019-core-ecarts-risques-questions-ouvertes.md)
### Multijoueur par défaut (DEC-136, 2026-11-18) : ce qui a changé, et où
[13-01-p1-13-ecarts-risques-questions-ouvertes.md](019-core-ecarts-risques-questions-ouvertes.md)
### Réponses du mainteneur (2026-11-17) : ce qui a changé, et où
[13-01-p1-13-ecarts-risques-questions-ouvertes.md](019-core-ecarts-risques-questions-ouvertes.md)
## 14. Découpage en lots
[14-01-14-decoupage-en-lots.md](022-core-decoupage-en-lots.md)
## 15. Précisions apportées par les lots

Les précisions sont rangées en sections amendement [`001-ce-que-core-l1-core-l2-et-core-l0b-ont-trouve-d-impossible`](amendements/001-ce-que-core-l1-core-l2-et-core-l0b-ont-trouve-d-impossible.md) à amendement [`114-ce-que-facade-pour-le-monde-a-precise-plan-de-workers-refus`](amendements/114-ce-que-facade-pour-le-monde-a-precise-plan-de-workers-refus.md), une par ancien amendement, dans l'ordre où elles ont été écrites. Là où une section dit autre chose qu'une section plus ancienne ou que les §1 à §14, la plus récente fait foi. L'index dit en une ligne ce que porte chaque fichier :

| Fichier | Sections | Lignes |
|---|---|---|

## 16. Validation

> Réservé au mainteneur. Un agent ne remplit jamais ce bloc.

- Statut : VALIDÉ
- Date : 2026-11-19
- Décision et remarques : validé par le mainteneur, questionnaire du 2026-11-19 (DEC-225) ; lignes écrites à sa demande par l'agent qui conduit. Les points « à trancher par la mesure » gardent leur défaut jusqu'à leur mesure (DEC-223).

Précisions écrites par les lots (amendement [`001-ce-que-core-l1-core-l2-et-core-l0b-ont-trouve-d-impossible`](amendements/001-ce-que-core-l1-core-l2-et-core-l0b-ont-trouve-d-impossible.md) à amendement [`114-ce-que-facade-pour-le-monde-a-precise-plan-de-workers-refus`](amendements/114-ce-que-facade-pour-le-monde-a-precise-plan-de-workers-refus.md)). Une ligne par validation, recopiée de l'en-tête de l'ancien texte ; « ancien amendement » donne la correspondance avec les anciens renvois.

**Choix du mainteneur (2026-12-20) : chaque ligne de ce registre garde en clair ce qu'elle a validé.** Les anciennes précisions sont supprimées. Une ligne qui en nommait une dit son sujet en mots, sans lien ni numéro de précision.


- 2026-11-19 : amendement [`001-ce-que-core-l1-core-l2-et-core-l0b-ont-trouve-d-impossible`](amendements/001-ce-que-core-l1-core-l2-et-core-l0b-ont-trouve-d-impossible.md) (ancien amendement 2) : validé par DEC-227.
- 2026-11-20 : amendement [`002-ce-que-la-compilation-de-core-l1-a-trouve`](amendements/002-ce-que-la-compilation-de-core-l1-a-trouve.md) (ancien amendement 3) : validé avec DEC-228.
- 2026-11-20 : amendement [`003-ce-que-la-relecture-complete-de-core-l1-a-corrige`](amendements/003-ce-que-la-relecture-complete-de-core-l1-a-corrige.md) (ancien amendement 4) : validé par DEC-229.
- 2026-11-20 : amendement [`004-le-second-tour-de-la-relecture-de-core-l1`](amendements/004-le-second-tour-de-la-relecture-de-core-l1.md) (ancien amendement 5) : validé par DEC-230.
- 2026-11-20 : amendement [`005-le-premier-tour-de-la-relecture-complete-de-core-l2`](amendements/005-le-premier-tour-de-la-relecture-complete-de-core-l2.md) (ancien amendement 6) : validé par DEC-233.
- 2026-11-20 : amendement [`006-la-conformite-de-core-l2`](amendements/006-la-conformite-de-core-l2.md) (ancien amendement 7) : validé par DEC-233.
- 2026-11-20 : amendement [`007-ce-que-core-l3-et-son-premier-tour-de-relecture-ont-trouve`](amendements/007-ce-que-core-l3-et-son-premier-tour-de-relecture-ont-trouve.md) (ancien amendement 8) : validé par DEC-233.
- 2026-11-20 : amendement [`008-la-conformite-de-core-l3`](amendements/008-la-conformite-de-core-l3.md) (ancien amendement 9) : validé par DEC-233.
- 2026-11-20 : amendement [`009-ce-que-core-l4-et-son-premier-tour-de-relecture-ont-trouve`](amendements/009-ce-que-core-l4-et-son-premier-tour-de-relecture-ont-trouve.md) (ancien amendement 10) : validé par DEC-233.
- 2026-11-20 : amendement [`010-le-second-tour-de-relecture-de-core-l4`](amendements/010-le-second-tour-de-relecture-de-core-l4.md) (ancien amendement 11) : validé par DEC-233.
- 2026-11-20 : amendement [`011-la-conformite-de-core-l4`](amendements/011-la-conformite-de-core-l4.md) (ancien amendement 12) : validé par DEC-233.
- 2026-11-20 : amendement [`012-ce-que-core-l5-le-journal-a-precise`](amendements/012-ce-que-core-l5-le-journal-a-precise.md) (ancien amendement 13) : validé par DEC-233.
- 2026-11-20 : amendement [`013-ce-que-core-l8-le-projet-a-precise`](amendements/013-ce-que-core-l8-le-projet-a-precise.md) (ancien amendement 14) : validé par DEC-233.
- 2026-11-20 : amendement [`014-ce-que-ecs-l1-demande-au-socle`](amendements/014-ce-que-ecs-l1-demande-au-socle.md) (ancien amendement 15) : validé par DEC-233.
- 2026-11-20 : amendement [`015-la-conformite-de-core-l5`](amendements/015-la-conformite-de-core-l5.md) (ancien amendement 16) : validé par DEC-233.
- 2026-11-20 : amendement [`016-la-conformite-de-core-l8`](amendements/016-la-conformite-de-core-l8.md) (ancien amendement 17) : validé par DEC-233.
- 2026-11-20 : amendement [`017-ce-que-ordonnanceur-l1-demande-au-socle`](amendements/017-ce-que-ordonnanceur-l1-demande-au-socle.md) (ancien amendement 18) : validé par DEC-233.
- 2026-11-23 : amendement [`018-ce-que-ecs-l3-demande-au-socle`](amendements/018-ce-que-ecs-l3-demande-au-socle.md) (ancien amendement 19) : validé par DEC-233.
- 2026-11-23 : amendement [`019-la-relecture-d-ecs-l2`](amendements/019-la-relecture-d-ecs-l2.md) (ancien amendement 20) : validé par DEC-233.
- 2026-11-23 : amendement [`020-le-lot-web-target-des-crates-centrales`](amendements/020-le-lot-web-target-des-crates-centrales.md) (ancien amendement 21) : validé par DEC-233.
- 2026-11-23 : amendement [`021-la-conformite-de-reglages-l1`](amendements/021-la-conformite-de-reglages-l1.md) (ancien amendement 22) : validé par DEC-233.
- 2026-11-24 : amendement [`022-un-essai-instable-de-t3dd-project`](amendements/022-un-essai-instable-de-t3dd-project.md) (ancien amendement 23) : validé par DEC-233.
- 2026-11-26 : amendement [`023-l-audit-tout-est-reglable-du-socle-et-du-projet`](amendements/023-l-audit-tout-est-reglable-du-socle-et-du-projet.md) (ancien amendement 24) : validé par DEC-233 et DEC-236.
- 2026-11-26 : amendement [`024-la-facade-coupee-en-deux-lots-l7a-et-l7b`](amendements/024-la-facade-coupee-en-deux-lots-l7a-et-l7b.md) (ancien amendement 25) : validé par DEC-233 et DEC-237.
- 2026-11-27 : amendement [`025-ce-que-la-validation-de-gpu-md-demande-offload-actif`](amendements/025-ce-que-la-validation-de-gpu-md-demande-offload-actif.md) (ancien amendement 26) : validé par DEC-241.
- 2026-11-28 : amendement [`026-ce-que-l-ecriture-de-la-publication-frame-l4-demande`](amendements/026-ce-que-l-ecriture-de-la-publication-frame-l4-demande.md) (ancien amendement 27) : validé par DEC-233.
- 2026-12-04 : amendement [`027-les-arrets-de-l-auteur-de-core-l7b-le-reste-de-la-facade`](amendements/027-les-arrets-de-l-auteur-de-core-l7b-le-reste-de-la-facade.md) (ancien amendement 28) : validé par : DEC-233, par l'agent qui conduit, le 2026-12-04, après deux lectures de sa conformité, ses deux mineurs neufs versés.
- 2026-12-04 : amendement [`028-les-quatre-arrets-de-core-l7b-apres-les-coutures-a-et-b`](amendements/028-les-quatre-arrets-de-core-l7b-apres-les-coutures-a-et-b.md) (ancien amendement 29) : validé par : DEC-233, par l'agent qui conduit, le 2026-12-04, après deux lectures de sa conformité, l'écart N1 de la seconde versé mot pour mot.
- 2026-12-05 : amendement [`029-les-arrets-ouverts-de-core-l7b-apres-son-temps-4`](amendements/029-les-arrets-ouverts-de-core-l7b-apres-son-temps-4.md) (ancien amendement 30) : validé par : DEC-233, par l'agent qui conduit, le 2026-12-05, après deux lectures de sa conformité, le mineur de la seconde versé mot pour mot.
- 2026-12-05 : amendement [`030-defaut-grave-le-conducteur-tourne-a-vide-ou-ne-repond`](amendements/030-defaut-grave-le-conducteur-tourne-a-vide-ou-ne-repond.md) (ancien amendement 31) : validé par : DEC-233, par l'agent qui conduit, le 2026-12-05, avec les cinq autres amendements du défaut du service à vide, après trois lectures de leur conformité, les corrections de la troisième versées mot pour mot et relues par l'agent qui conduit.
- 2026-12-05 : amendement [`031-l-arret-2-de-core-l7b-le-role-juge-au-demarrage`](amendements/031-l-arret-2-de-core-l7b-le-role-juge-au-demarrage.md) (ancien amendement 32) : validé par : DEC-233, par l'agent qui conduit, le 2026-12-05, avec les cinq autres amendements du défaut du service à vide, après trois lectures de leur conformité, les corrections de la troisième versées mot pour mot et relues par l'agent qui conduit.
- 2026-12-05 : amendement [`032-deux-outils-communs-du-socle-demandes-par-gpu`](amendements/032-deux-outils-communs-du-socle-demandes-par-gpu.md) (ancien amendement 33) : validé par : DEC-233, par l'agent qui conduit, le 2026-12-05, après deux lectures de sa conformité, les écarts de la seconde (aucun grave) versés mot pour mot et relus par l'agent qui conduit.
- 2026-12-05 : amendement [`033-les-bornes-de-setting-project-set-dans-l-essai-d-une-attente`](amendements/033-les-bornes-de-setting-project-set-dans-l-essai-d-une-attente.md) (ancien amendement 34) : validé par : DEC-233, par l'agent qui conduit, le 2026-12-05, avec les trois autres amendements de la transcription du lot `service-sans-boucle-a-vide`, après deux lectures de leur conformité, les mineurs de la seconde versés mot pour mot et relus par l'agent qui conduit.
- 2026-12-06 : amendement [`034-les-cinq-arrets-de-core-l7b-defaut-et-precision`](amendements/034-les-cinq-arrets-de-core-l7b-defaut-et-precision.md) (ancien amendement 35) : validé par : DEC-233, par l'agent qui conduit, le 2026-12-06, avec `core.md` amendement [`034-les-cinq-arrets-de-core-l7b-defaut-et-precision`](amendements/034-les-cinq-arrets-de-core-l7b-defaut-et-precision.md), `002-boucle-d-image` A32 et `commandes.md` [`011-commandes-modele-d-execution.md` §5](../007-commandes-et-pilotage/011-commandes-modele-d-execution.md), après trois lectures de leur conformité, les écarts de la troisième versés et relus par l'agent qui conduit (le renommage de `engine.service_only.drain_retry_us` en `engine.post_retry_us` garde l'ancien nom lisible par `renamed_from`, essayé par la ligne de commande) ; se valide avec `002-boucle-d-image` A32 et `commandes.md` [`011-commandes-modele-d-execution.md` §5](../007-commandes-et-pilotage/011-commandes-modele-d-execution.md).
- 2026-12-06 : amendement [`035-l-audit-du-code-du-socle-defauts-et-fusions`](amendements/035-l-audit-du-code-du-socle-defauts-et-fusions.md) (ancien amendement 36) : validé par : DEC-233, par l'agent qui conduit, le 2026-12-06, après trois lectures de conformité (`.claude/worktrees/comptes-rendus/conformite/audit-amendements-groupe-1-conformite-2026-12-06.md`, `…-groupe-1-conformite-2-…`, `…-groupe-2-conformite-…`, `audit-amendements-conformite-3-2026-12-06.md`), tout versé, la dernière reprise relue par lui (DEC-243).
- 2026-12-07 : amendement [`036-les-chiffres-hexadecimaux-d-un-octet`](amendements/036-les-chiffres-hexadecimaux-d-un-octet.md) (ancien amendement 37) : validé par : DEC-233, par l'agent qui conduit, le 2026-12-07, en l'absence du mainteneur (DEC-090).
- 2026-12-07 : amendement [`037-ce-que-le-code-de-core-l7b-a-fait-sans-que-ce-design`](amendements/037-ce-que-le-code-de-core-l7b-a-fait-sans-que-ce-design.md) (ancien amendement 38) : validé par : DEC-233, par l'agent qui conduit, le 2026-12-07, après deux conformités finales du lot `core-L7b` (`.claude/worktrees/comptes-rendus/conformite/core-L7b-conformite-finale-2026-12-07.md` et `…-finale-2-2026-12-07.md`, tout versé) et sept tours de relecture complète, les dernières retouches faibles relues par lui (DEC-243).
- 2026-12-07 : amendement [`038-les-aides-d-essai-de-l-hote-des-modules-et-la-copie-d-un-jeu`](amendements/038-les-aides-d-essai-de-l-hote-des-modules-et-la-copie-d-un-jeu.md) (ancien amendement 39) : validé par : DEC-233, par l'agent qui conduit, le 2026-12-07, après la relecture complète des corrections, la conformité courte de la reprise (aucun écart grave ; ses quatre écarts corrigés à `25a1d3cb3`) et `tools/check.sh` complet passé.
- 2026-12-07 : amendement [`039-ce-que-le-code-de-p1-audit-socle-precise`](amendements/039-ce-que-le-code-de-p1-audit-socle-precise.md) (ancien amendement 40) : validé par : DEC-233, par l'agent qui conduit, le 2026-12-07, après deux tours de relecture complète (zones A et B) et la conformité du lot (`.claude/worktrees/comptes-rendus/conformite/p1-audit-socle-conformite-2026-12-07.md`, G1, M1 à M5 et les mineurs versés ; M6, `draw_system_bits` sans appelant, posé au mainteneur), les dernières retouches relues par lui (DEC-243).
- 2026-12-07 : amendement [`040-t3dd-collections-draw-system-bits-est-retiree`](amendements/040-t3dd-collections-draw-system-bits-est-retiree.md) (ancien amendement 41) : validé par : DEC-233, par l'agent qui conduit, le 2026-12-07 ; retrait décidé par le mainteneur, DEC-264.
- 2026-12-08 : amendement [`041-le-niveau-du-canal-d-un-module-d-une-seule-ecriture`](amendements/041-le-niveau-du-canal-d-un-module-d-une-seule-ecriture.md) (ancien amendement 43) : validé par : DEC-233, par l'agent qui conduit, le 2026-12-08, après trois tours de relecture complète (les dernières retouches lues par lui, DEC-243) et la conformité du lot (`.claude/worktrees/comptes-rendus/conformite/e2-reglages-suivis-conformite-2026-12-08.md`, tout versé à `5855f1c0a`).
- 2026-12-08 : amendement [`042-deux-lectures-publiques-neuves-du-socle`](amendements/042-deux-lectures-publiques-neuves-du-socle.md) (ancien amendement 44) : validé par le conducteur le 2026-12-08 (DEC-233).
- 2026-12-08 : amendement [`043-la-recherche-dans-le-journal-des-essais-et-une-erreur`](amendements/043-la-recherche-dans-le-journal-des-essais-et-une-erreur.md) (ancien amendement 45) : validé par l'agent qui conduit le 2026-12-08 (DEC-233), après la relecture complète des tours 13 et suivants, la conformité de la branche et `tools/check.sh`.
- 2026-12-08 : amendement [`044-la-remise-du-fil-principal-la-porte-le-fil-du-conducteur`](amendements/044-la-remise-du-fil-principal-la-porte-le-fil-du-conducteur.md) (ancien amendement 46) : validé par l'agent qui conduit le 2026-12-08 (DEC-233), après trois tours de relecture complète, la conformité finale et ses deux corrections.
- 2026-12-08 : amendement [`045-la-pression-des-systemes-d-apple-sans-allocation-le-signal`](amendements/045-la-pression-des-systemes-d-apple-sans-allocation-le-signal.md) (ancien amendement 47) : validé par l'agent qui conduit le 2026-12-08 (DEC-233), après trois tours de relecture complète et la conformité finale, sur la décision du mainteneur du 2026-12-08 (DEC-311) : « unsafe peut etre utiliser a condition de le justifier. je l'interdit pas je dis juste que si on peut l'eviter on le fais apres si c'est justifier on peut l'utiliser, je veux de la performance ! optimisation ! on doit etre les meilleurs ».
- 2026-12-08 : amendement [`046-l-attache-du-fil-principal-par-un-module`](amendements/046-l-attache-du-fil-principal-par-un-module.md) (ancien amendement 48) : validé par l'agent qui conduit le 2026-12-08 (DEC-233), après trois tours de relecture complète, la conformité finale, trois tours de relecture de ses ajouts et les dernières retouches lues par le conducteur.
- 2026-12-09 : amendement [`047-ce-que-la-facade-doit-aux-commandes-du-monde-le-module`](amendements/047-ce-que-la-facade-doit-aux-commandes-du-monde-le-module.md) (ancien amendement 49) : validé par l'agent qui conduit le 2026-12-09 (DEC-233), après deux tours de conformité et leurs corrections (`999ca249e`).
- 2026-12-09 : amendement [`048-ce-qu-on-attend-en-jeu-va-a-l-ouvrier-de-l-attente`](amendements/048-ce-qu-on-attend-en-jeu-va-a-l-ouvrier-de-l-attente.md) (ancien amendement 50) : validé par le mainteneur le 2026-12-09, par questionnaire.
- 2026-12-10 : amendement [`049-le-nud-s3-et-la-facade-pour-les-valeurs-qui-attendent`](amendements/049-le-nud-s3-et-la-facade-pour-les-valeurs-qui-attendent.md) (ancien amendement 51) : validé par l'agent qui conduit le 2026-12-10 (DEC-233), après trois tours de relecture complète et la conformité finale du lot, ses retouches relues.
- 2026-12-10 : amendement [`050-un-module-dit-qu-une-de-ses-ressources-est-rechargee`](amendements/050-un-module-dit-qu-une-de-ses-ressources-est-rechargee.md) (ancien amendement 52) : validé par l'agent qui conduit le 2026-12-10 (DEC-233), après deux tours de relecture complète, leurs retouches relues par lui, la conformité finale et ses retouches.
- 2026-12-10 : amendement [`051-l-arret-sur-un-signal-du-systeme`](amendements/051-l-arret-sur-un-signal-du-systeme.md) (ancien amendement 53) : validé par l'agent qui conduit le 2026-12-10 (DEC-233), après deux tours de relecture complète, leurs retouches relues par lui, la conformité finale et ses retouches.
- 2026-12-10 : amendement [`052-un-seul-circuit-de-recette-de-compilation-d-installation`](amendements/052-un-seul-circuit-de-recette-de-compilation-d-installation.md) (ancien amendement 54) : validé par l'agent qui conduit le 2026-12-10 (DEC-233), après trois tours de relecture complète et une refonte en un seul circuit, leurs retouches relues par lui, la conformité finale et ses retouches.
- 2026-12-10 : amendement [`053-la-panique-d-un-ouvrier-lue-par-le-conducteur-au-repos-comme`](amendements/053-la-panique-d-un-ouvrier-lue-par-le-conducteur-au-repos-comme.md) (ancien amendement 55) : aucune validation écrite dans l'en-tête de l'ancien texte.
- 2026-12-10 : amendement [`054-ce-que-fait-le-module-du-jeu-ecrit-en-entier`](amendements/054-ce-que-fait-le-module-du-jeu-ecrit-en-entier.md) (ancien amendement 56) : validé par l'agent qui conduit le 2026-12-10 (DEC-233), après quatre tours de relecture complète, la relecture par lui de la correction du dernier, la conformité finale et ses retouches.
- 2026-12-10 : amendement [`055-un-seul-ensemble-de-bits-partage-entre-fils-une-seule-place`](amendements/055-un-seul-ensemble-de-bits-partage-entre-fils-une-seule-place.md) (ancien amendement 57) : décision du mainteneur du 2026-12-11, par questionnaire : « Tout valider ».
- 2026-12-10 : amendement [`056-une-personne-attend-le-lancement-ses-preparations-vont`](amendements/056-une-personne-attend-le-lancement-ses-preparations-vont.md) (ancien amendement 58) : validé par l'agent qui conduit le 2026-12-10.
- 2026-12-10 : amendement [`057-la-facade-fait-naitre-le-monde-d-une-piste-et-le-lache`](amendements/057-la-facade-fait-naitre-le-monde-d-une-piste-et-le-lache.md) (ancien amendement 59) : validé par l'agent qui conduit le 2026-12-10 (DEC-233), après lecture du constat : aucun retrait de piste en marche, aucune commande de naissance ; points ajoutés par les tours 1 à 6 et la conformité finale : validé par l'agent qui conduit le 2026-12-11 (DEC-233), après sept tours de la relecture complète et la conformité finale.
- 2026-12-10 : amendement [`058-une-place-reservee-a-l-arret`](amendements/058-une-place-reservee-a-l-arret.md) (ancien amendement 60) : décision du mainteneur du 2026-12-11, par questionnaire : « Tout valider ».
- 2026-12-11 : amendement [`059-le-rectangle-du-plan-dans-la-crate-des-maths`](amendements/059-le-rectangle-du-plan-dans-la-crate-des-maths.md) (ancien amendement 61) : aucune validation écrite dans l'en-tête de l'ancien texte.
- 2026-12-11 : amendement [`060-ce-que-les-deux-premieres-relectures-completes-de-core-l6b`](amendements/060-ce-que-les-deux-premieres-relectures-completes-de-core-l6b.md) (ancien amendement 62) : validé par l'agent qui conduit le 2026-12-11 (DEC-233), après quatre tours de la relecture complète et la conformité finale.
- 2026-12-11 : amendement [`061-un-hote-sans-piste-recoit-les-declarations-des-modules`](amendements/061-un-hote-sans-piste-recoit-les-declarations-des-modules.md) (ancien amendement 63) : validé par l'agent qui conduit le 2026-12-11 (DEC-233), après la conformité de `002-boucle-d-image` A1 d'`editeur-reglages.md` et sa reprise.
- 2026-12-11 : amendement [`062-chaque-hote-range-ses-evenements`](amendements/062-chaque-hote-range-ses-evenements.md) (ancien amendement 64) : validé par l'agent qui conduit le 2026-12-11 (DEC-233), après la conformité de `002-boucle-d-image` A1 d'`editeur-reglages.md` et sa reprise.
- 2026-12-11 : amendement [`063-qui-range-les-evenements-quand-et-a-quel-prix-le-drapeau`](amendements/063-qui-range-les-evenements-quand-et-a-quel-prix-le-drapeau.md) (ancien amendement 65) : DEC-233.
- 2026-12-12 : amendement [`064-l-hote-a-conducteur-range-ses-evenements-a-chaque-point`](amendements/064-l-hote-a-conducteur-range-ses-evenements-a-chaque-point.md) (ancien amendement 66) : restreint `commandes.md` 74 (g) en jeu, restriction acceptée par le mainteneur (DEC-264, DEC-315) (point 6), aucun `unsafe`, aucune dépendance neuve.
- 2026-12-11 : amendement [`065-un-ensemble-de-drapeaux-ecrit-une-fois`](amendements/065-un-ensemble-de-drapeaux-ecrit-une-fois.md) (ancien amendement 67) : aucune validation écrite dans l'en-tête de l'ancien texte.
- 2026-12-12 : amendement [`066-un-seul-registre-de-commandes-par-processus`](amendements/066-un-seul-registre-de-commandes-par-processus.md) (ancien amendement 68) : validé par l'agent qui conduit le 2026-12-12 (DEC-233), après quatre lectures de sa conformité, la dernière reprise relue par lui (DEC-243) ; 66 est pris sur `lot/conducteur-rangeur` et dans trois arbres, 67 sur `lot/doublons-22-drapeaux`. Il précise le amendement [`027-les-arrets-de-l-auteur-de-core-l7b-le-reste-de-la-facade`](amendements/027-les-arrets-de-l-auteur-de-core-l7b-le-reste-de-la-facade.md) point 2 (a) (`HostLaunch`), le amendement [`061-un-hote-sans-piste-recoit-les-declarations-des-modules`](amendements/061-un-hote-sans-piste-recoit-les-declarations-des-modules.md) point 2 (`start_declaring`), le point 173 (la table des codes) et le §3.7. Jumeau de `commandes.md` [`005-commandes-la-porte-unique-et-l-enveloppe.md` §3.5.1](../007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md), partie B. Aucune promesse retirée (DEC-264), aucun `unsafe`, aucune dépendance neuve, aucun réglage neuf, deux codes d'erreur neufs.
- 2026-12-11 : amendement [`067-les-aides-d-essai-du-socle-de-la-facade-et-de-l-hote`](amendements/067-les-aides-d-essai-du-socle-de-la-facade-et-de-l-hote.md) (ancien amendement 69) : à valider par le mainteneur (questionnaire).
- 2026-12-12 : amendement [`068-l-empreinte-de-chargement-l-etat-au-lancement-et-la-tete`](amendements/068-l-empreinte-de-chargement-l-etat-au-lancement-et-la-tete.md) (ancien amendement 70) : à valider par le mainteneur (questionnaire).
- 2026-12-13 : amendement [`069-les-aides-d-essai-restantes-ecrites-une-fois-nom-de-la-piste`](amendements/069-les-aides-d-essai-restantes-ecrites-une-fois-nom-de-la-piste.md) (ancien amendement 71) : Validé par la session des doublons le 2026-12-13, pendant l'absence du mainteneur (DEC-090, DEC-233) : relecture complète en cinq tours, conformité ; à confirmer par le mainteneur à son retour.
- 2026-12-13 : amendement [`070-la-forme-ecrite-d-un-code-temporel-verifiee-sans-l-ecrire`](amendements/070-la-forme-ecrite-d-un-code-temporel-verifiee-sans-l-ecrire.md) (ancien amendement 72) : validé par l'agent qui conduit le 2026-12-13 (DEC-233), après cinq tours de la relecture complète, deux lectures de conformité et le contrôle complet du lot.
- 2026-12-13 : amendement [`071-les-reglages-project-declares-dans-une-crate-qu-un-hote-lie`](amendements/071-les-reglages-project-declares-dans-une-crate-qu-un-hote-lie.md) (ancien amendement 73) : validé par l'agent qui conduit le 2026-12-13 (DEC-233), après deux lectures de conformité et la relecture par le conducteur des trois dernières retouches.
- 2026-12-13 : amendement [`072-le-transport-d-un-fournisseur-de-commandes-par-processus`](amendements/072-le-transport-d-un-fournisseur-de-commandes-par-processus.md) (ancien amendement 74) : validé par l'agent qui conduit le 2026-12-13 (DEC-233), après deux lectures de conformité et la relecture par le conducteur des trois dernières retouches.
- 2026-12-13 : amendement [`073-la-vie-entiere-d-un-programme-du-moteur-ecrite-une-fois`](amendements/073-la-vie-entiere-d-un-programme-du-moteur-ecrite-une-fois.md) (ancien amendement 75) : Validé par la session des doublons le 2026-12-13, pendant l'absence du mainteneur (DEC-090, DEC-233) : relecture complète en trois tours, conformité ; à confirmer par le mainteneur à son retour.
- 2026-12-13 : amendement [`074-la-piste-du-programme-telle-que-son-lot-l-ecrit-reveil`](amendements/074-la-piste-du-programme-telle-que-son-lot-l-ecrit-reveil.md) (ancien amendement 76) : validé par l'agent qui conduit le 2026-12-13 (DEC-233), après trois tours de la relecture complète, une relecture des corrections de conformité et deux lectures de conformité.
- 2026-12-13 : amendement [`075-l-entree-d-un-module-dans-une-liste-ecrite-a-la-main-livree`](amendements/075-l-entree-d-un-module-dans-une-liste-ecrite-a-la-main-livree.md) (ancien amendement 77) : Validé par la session des doublons le 2026-12-13, pendant l'absence du mainteneur (DEC-090, DEC-233) : relecture complète en cinq tours, conformité ; à confirmer par le mainteneur à son retour.
- 2026-12-13 : amendement [`076-les-choix-fermes-d-une-crate-basse-tenus-par-leur-crate`](amendements/076-les-choix-fermes-d-une-crate-basse-tenus-par-leur-crate.md) (ancien amendement 78) : Validé par la session des doublons le 2026-12-13, pendant l'absence du mainteneur (DEC-090, DEC-233) : relecture complète en quatre tours, conformité ; à confirmer par le mainteneur à son retour.
- 2026-12-13 : amendement [`077-la-lecture-des-dossiers-de-la-personne-dans-une-petite-crate`](amendements/077-la-lecture-des-dossiers-de-la-personne-dans-une-petite-crate.md) (ancien amendement 79) : validé par l'agent qui conduit le 2026-12-13 (DEC-233), après une lecture de conformité et la relecture par le conducteur de ses retouches ; l'agent qui conduit barre cette note à la validation du amendement [`077-la-lecture-des-dossiers-de-la-personne-dans-une-petite-crate`](amendements/077-la-lecture-des-dossiers-de-la-personne-dans-une-petite-crate.md).
- 2026-12-13 : amendement [`078-les-etapes-d-un-module-qui-n-a-rien-a-y-faire-ecrites`](amendements/078-les-etapes-d-un-module-qui-n-a-rien-a-y-faire-ecrites.md) (ancien amendement 80) : Validé par la session des doublons le 2026-12-13, pendant l'absence du mainteneur (DEC-090, DEC-233) : relecture complète en un tour, conformité ; à confirmer par le mainteneur à son retour.
- 2026-12-13 : amendement [`079-les-noms-de-la-facade-et-du-contrat-de-module-tenus-par-leur`](amendements/079-les-noms-de-la-facade-et-du-contrat-de-module-tenus-par-leur.md) (ancien amendement 81) : Validé par la session des doublons le 2026-12-13, pendant l'absence du mainteneur (DEC-090, DEC-233) : relecture complète en cinq tours et deux relectures de conformité, conformité ; à confirmer par le mainteneur à son retour.
- 2026-12-13 : amendement [`080-une-declaration-une-offre-ou-un-module-donne-deux-fois`](amendements/080-une-declaration-une-offre-ou-un-module-donne-deux-fois.md) (ancien amendement 82) : validé par l'agent qui conduit le 2026-12-13 (DEC-233), après deux tours de la relecture complète, une lecture de conformité et la relecture par le conducteur des dernières retouches.
- 2026-12-13 : amendement [`081-une-seule-identite-du-dossier-d-un-projet-et-un-seul`](amendements/081-une-seule-identite-du-dossier-d-un-projet-et-un-seul.md) (ancien amendement 83) : validé par l'agent qui conduit le 2026-12-13 (DEC-233), après trois lectures de conformité et la relecture par l'agent qui conduit des corrections de la troisième.
- 2026-12-14 : amendement [`082-t3dd-math-gagne-demi-flottants-octaedrique-normale-aire`](amendements/082-t3dd-math-gagne-demi-flottants-octaedrique-normale-aire.md) (ancien amendement 84) : validé par l'agent qui conduit le 2026-12-14 (DEC-233), après la relecture complète du lot en deux tours, deux lectures de conformité et sa relecture des retouches de la seconde.
- 2026-12-14 : amendement [`083-une-seule-ecriture-de-la-verification-d-un-nom-tenu-sous`](amendements/083-une-seule-ecriture-de-la-verification-d-un-nom-tenu-sous.md) (ancien amendement 85) : Validé par la session des doublons le 2026-12-14, pendant l'absence du mainteneur (DEC-090, DEC-233) : relecture complète en deux tours et deux relectures de conformité, conformité ; à confirmer par le mainteneur à son retour.
- 2026-12-14 : amendement [`084-un-module-pose-un-travail-de-fond-en-boite-sa-fin-redemande`](amendements/084-un-module-pose-un-travail-de-fond-en-boite-sa-fin-redemande.md) (ancien amendement 86) : validé par l'agent qui conduit le 2026-12-14 (DEC-233), après deux lectures de conformité et sa relecture des retouches de la seconde (`ab116635c`).
- 2026-12-14 : amendement [`085-t3dd-base-gagne-le-melangeur-unique-du-moteur-mix`](amendements/085-t3dd-base-gagne-le-melangeur-unique-du-moteur-mix.md) (ancien amendement 87) : validé par l'agent qui conduit le 2026-12-14 (DEC-233), avec `002-boucle-d-image` A1 de `render-graph.md`.
- 2026-12-14 : amendement [`086-les-choix-du-lot-core-travail-de-fond-une-etagere-reservee`](amendements/086-les-choix-du-lot-core-travail-de-fond-une-etagere-reservee.md) (ancien amendement 88) : validé par l'agent qui conduit le 2026-12-14 (DEC-233), après deux tours de relecture complète, sa relecture des corrections et deux lectures de conformité (`96611de07`).
- 2026-12-14 : amendement [`087-journal-prend-le-code-d-une-ligne-code-code`](amendements/087-journal-prend-le-code-d-une-ligne-code-code.md) (ancien amendement 89) : Validé par la session des doublons le 2026-12-14, pendant l'absence du mainteneur (DEC-090, DEC-233) : relecture complète en 3 tours, conformité ; à confirmer par le mainteneur à son retour.
- 2026-12-14 : `005-commandes-la-porte-unique-et-l-enveloppe.md` §3.8.3 (ancien amendement 90) : validé par l'agent qui conduit le 2026-12-14 (DEC-233), après quatre lectures de conformité et sa relecture des reprises de la quatrième (`afe4c12bf`).
- 2026-12-14 : `005-commandes-la-porte-unique-et-l-enveloppe.md` §3.8.3 (ancien amendement 91) : Validé par la session des doublons le 2026-12-14, pendant l'absence du mainteneur (DEC-090, DEC-233) : relecture complète en 3 tours, conformité ; à confirmer par le mainteneur à son retour.
- 2026-12-14 : `010-commandes-api-publique.md` (« Les noms que d'autres crates lisent ») (ancien amendement 92) : validé par l'agent qui conduit le 2026-12-14 (DEC-233), après quatre tours de relecture complète, la conformité du lot et sa relecture des reprises (`937ca22a8`).
- 2026-12-14 : `005-commandes-la-porte-unique-et-l-enveloppe.md` §3.8.3 (« Promis, pas encore dans le code : la copie sur disque ») (ancien amendement 93) : validé par l'agent qui conduit le 2026-12-14 (DEC-233), après quatre tours de relecture complète, la conformité du lot, ses corrections relues (un tour de `code-review`, puis la relecture par le conducteur des cinq retouches faibles, `1a8c041c3`).
- 2026-12-14 : `010-commandes-api-publique.md` (« Les noms que d'autres crates lisent ») (ancien amendement 94) : Validé par la session des doublons le 2026-12-14, pendant l'absence du mainteneur (DEC-090, DEC-233) : relecture complète en 1 tour, conformité ; à confirmer par le mainteneur à son retour.
- 2026-12-14 : amendement [`093-microsecondes-d-une-milliseconde-plus-grand-commun-diviseur`](amendements/093-microsecondes-d-une-milliseconde-plus-grand-commun-diviseur.md) (ancien amendement 95) : Validé par la session des doublons le 2026-12-14, pendant l'absence du mainteneur (DEC-090, DEC-233) : relecture complète en 3 tours, conformité ; à confirmer par le mainteneur à son retour.
- 2026-12-15 : amendement [`094-ce-que-le-code-de-core-porte-de-chargement-precise`](amendements/094-ce-que-le-code-de-core-porte-de-chargement-precise.md) (ancien amendement 96) : validé par l'agent qui conduit le 2026-12-15 (DEC-233), après trois tours de relecture complète, la conformité du lot et ses corrections, relues par le conducteur.
- 2026-12-15 : amendement [`095-le-pas-de-xorshift-et-la-constante-du-nombre-d-or-ecrits`](amendements/095-le-pas-de-xorshift-et-la-constante-du-nombre-d-or-ecrits.md) (ancien amendement 97) : Validé par la session des doublons le 2026-12-15, pendant l'absence du mainteneur (DEC-090, DEC-233) : relecture complète en 2 tours, conformité ; à confirmer par le mainteneur à son retour.
- 2026-12-15 : amendement [`096-des-mots-simples-a-zero-zeroed-u64-a-cote-des-atomiques`](amendements/096-des-mots-simples-a-zero-zeroed-u64-a-cote-des-atomiques.md) (ancien amendement 98) : validé par l'agent qui conduit le 2026-12-15 (DEC-233), après un tour de relecture complète, la conformité du lot et sa reprise, les retouches relues par le conducteur.
- 2026-12-15 : amendement [`097-les-conversions-ecrites-a-la-main-une-seule-ecriture`](amendements/097-les-conversions-ecrites-a-la-main-une-seule-ecriture.md) (ancien amendement 99) : Validé par la session des doublons le 2026-12-15, pendant l'absence du mainteneur (DEC-090, DEC-233) : relecture complète en 3 tours, conformité ; à confirmer par le mainteneur à son retour.
- 2026-12-15 : amendement [`098-annuler-un-travail-de-fond-seulement-s-il-est-au-repos-lire`](amendements/098-annuler-un-travail-de-fond-seulement-s-il-est-au-repos-lire.md) (ancien amendement 100) : validé par l'agent qui conduit le 2026-12-15 (DEC-233), après une lecture de conformité, sa reprise et la relecture de la porte par l'agent qui conduit (`3c87193b8`).
- 2026-12-15 : amendement [`099-les-deux-moities-d-un-mot-de-64-bits-ecrites-une-fois`](amendements/099-les-deux-moities-d-un-mot-de-64-bits-ecrites-une-fois.md) (ancien amendement 101) : Validé par la session des doublons le 2026-12-15, pendant l'absence du mainteneur (DEC-090, DEC-233) : relecture complète en trois tours, conformité ; à confirmer par le mainteneur à son retour.
- 2026-12-15 : amendement [`100-le-canal-du-journal-de-la-facade-et-celui-de-l-hote`](amendements/100-le-canal-du-journal-de-la-facade-et-celui-de-l-hote.md) (ancien amendement 102) : Validé par la session des doublons le 2026-12-15, pendant l'absence du mainteneur (DEC-090, DEC-233) : relecture complète en un tour, conformité ; à confirmer par le mainteneur à son retour.
- 2026-12-15 : amendement [`101-les-saturations-vers-16-et-8-bits-ecrites-une-fois-au-socle`](amendements/101-les-saturations-vers-16-et-8-bits-ecrites-une-fois-au-socle.md) (ancien amendement 103) : Validé par la session des doublons le 2026-12-15, pendant l'absence du mainteneur (DEC-090, DEC-233) : relecture complète en deux tours, conformité ; à confirmer par le mainteneur à son retour.
- 2026-12-16 : amendement [`102-le-repertoire-vide-et-le-module-d-un-essai-ecrits-une-fois`](amendements/102-le-repertoire-vide-et-le-module-d-un-essai-ecrits-une-fois.md) (ancien amendement 104) : validé par le mainteneur le 2026-12-16 (questionnaire).
- 2026-12-16 : amendement [`103-la-date-d-un-temps-universel-la-regle-d-un-nom-de-module`](amendements/103-la-date-d-un-temps-universel-la-regle-d-un-nom-de-module.md) (ancien amendement 105) : validé par le mainteneur le 2026-12-16 (questionnaire).
- 2026-12-16 : amendement [`104-la-facade-et-les-modules-leurs-commandes-nommees-par-leur`](amendements/104-la-facade-et-les-modules-leurs-commandes-nommees-par-leur.md) (ancien amendement 106) : validé par le mainteneur le 2026-12-16 (questionnaire).
- 2026-12-16 : amendement [`105-le-retrait-de-l-etat-d-un-module-le-pas-d-un-rang`](amendements/105-le-retrait-de-l-etat-d-un-module-le-pas-d-un-rang.md) (ancien amendement 107) : validé par le mainteneur le 2026-12-16.
- 2026-12-16 : amendement [`106-une-seule-mesure-des-allocations-des-essais-et-la-poignee`](amendements/106-une-seule-mesure-des-allocations-des-essais-et-la-poignee.md) (ancien amendement 108) : validé par le mainteneur le 2026-12-16.
- 2026-12-16 : amendement [`107-le-dossier-d-un-essai-la-racine-du-depot-et-git-isole`](amendements/107-le-dossier-d-un-essai-la-racine-du-depot-et-git-isole.md) (ancien amendement 109) : validé par le mainteneur le 2026-12-16.
- 2026-12-16 : amendement [`108-le-programme-lit-et-suit-les-reglages-d-un-module`](amendements/108-le-programme-lit-et-suit-les-reglages-d-un-module.md) (ancien amendement 110) : validé par l'agent qui conduit le 2026-12-16 (DEC-233), après la relecture complète, sa conformité et `tools/check.sh` ; DEC-264.
- 2026-12-17 : amendement [`109-l-elargissement-d-un-compte-de-la-machine-en-64-bits-ecrit`](amendements/109-l-elargissement-d-un-compte-de-la-machine-en-64-bits-ecrit.md) (ancien amendement 111) : validé par l'agent qui conduit le 2026-12-17 (DEC-233), après la relecture complète, sa conformité et `tools/check.sh`.
- 2026-12-17 : amendement [`110-l-empreinte-d-un-contenu-en-parties-des-sous-arbres`](amendements/110-l-empreinte-d-un-contenu-en-parties-des-sous-arbres.md) (ancien amendement 112) : validé par l'agent qui conduit le 2026-12-17 (DEC-233), après la relecture complète, la conformité et `tools/check.sh` ; DEC-264.
- 2026-12-17 : amendement [`111-le-dossier-du-projet-donne-a-la-preparation-d-un-module`](amendements/111-le-dossier-du-projet-donne-a-la-preparation-d-un-module.md) (ancien amendement 114) : validé par l'agent qui conduit le 2026-12-17 (DEC-233), après la relecture complète, la conformité et `tools/check.sh` ; DEC-264.
- 2026-12-17 : amendement [`112-ce-que-la-facade-porte-pour-la-boucle-de-frame-reglages`](amendements/112-ce-que-la-facade-porte-pour-la-boucle-de-frame-reglages.md) (ancien amendement 115) : validé par l'agent qui conduit le 2026-12-17 , après la relecture complète, la conformité et `tools/check ; DEC-233 ; DEC-264.
- 2026-12-17 : amendement [`113-des-mots-de-32-bits-a-zero-zeroed-u32-a-cote-de-zeroed-u64`](amendements/113-des-mots-de-32-bits-a-zero-zeroed-u32-a-cote-de-zeroed-u64.md) (ancien amendement 116) : validé par l'agent qui conduit le 2026-12-17 (DEC-233), après la relecture complète, la conformité et `tools/check.sh`.
- 2026-12-18 : amendement [`114-ce-que-facade-pour-le-monde-a-precise-plan-de-workers-refus`](amendements/114-ce-que-facade-pour-le-monde-a-precise-plan-de-workers-refus.md) (ancien amendement 118) : brouillon, à valider par l'agent qui conduit (DEC-233) ; DEC-264.

## Amendements

Les anciens amendements de cette spec, un fichier par sujet, dans `amendements/` (DEC-365).

- [`001-ce-que-core-l1-core-l2-et-core-l0b-ont-trouve-d-impossible`](amendements/001-ce-que-core-l1-core-l2-et-core-l0b-ont-trouve-d-impossible.md)
- [`002-ce-que-la-compilation-de-core-l1-a-trouve`](amendements/002-ce-que-la-compilation-de-core-l1-a-trouve.md)
- [`003-ce-que-la-relecture-complete-de-core-l1-a-corrige`](amendements/003-ce-que-la-relecture-complete-de-core-l1-a-corrige.md)
- [`004-le-second-tour-de-la-relecture-de-core-l1`](amendements/004-le-second-tour-de-la-relecture-de-core-l1.md)
- [`005-le-premier-tour-de-la-relecture-complete-de-core-l2`](amendements/005-le-premier-tour-de-la-relecture-complete-de-core-l2.md)
- [`006-la-conformite-de-core-l2`](amendements/006-la-conformite-de-core-l2.md)
- [`007-ce-que-core-l3-et-son-premier-tour-de-relecture-ont-trouve`](amendements/007-ce-que-core-l3-et-son-premier-tour-de-relecture-ont-trouve.md)
- [`008-la-conformite-de-core-l3`](amendements/008-la-conformite-de-core-l3.md)
- [`009-ce-que-core-l4-et-son-premier-tour-de-relecture-ont-trouve`](amendements/009-ce-que-core-l4-et-son-premier-tour-de-relecture-ont-trouve.md)
- [`010-le-second-tour-de-relecture-de-core-l4`](amendements/010-le-second-tour-de-relecture-de-core-l4.md)
- [`011-la-conformite-de-core-l4`](amendements/011-la-conformite-de-core-l4.md)
- [`012-ce-que-core-l5-le-journal-a-precise`](amendements/012-ce-que-core-l5-le-journal-a-precise.md)
- [`013-ce-que-core-l8-le-projet-a-precise`](amendements/013-ce-que-core-l8-le-projet-a-precise.md)
- [`014-ce-que-ecs-l1-demande-au-socle`](amendements/014-ce-que-ecs-l1-demande-au-socle.md)
- [`015-la-conformite-de-core-l5`](amendements/015-la-conformite-de-core-l5.md)
- [`016-la-conformite-de-core-l8`](amendements/016-la-conformite-de-core-l8.md)
- [`017-ce-que-ordonnanceur-l1-demande-au-socle`](amendements/017-ce-que-ordonnanceur-l1-demande-au-socle.md)
- [`018-ce-que-ecs-l3-demande-au-socle`](amendements/018-ce-que-ecs-l3-demande-au-socle.md)
- [`019-la-relecture-d-ecs-l2`](amendements/019-la-relecture-d-ecs-l2.md)
- [`020-le-lot-web-target-des-crates-centrales`](amendements/020-le-lot-web-target-des-crates-centrales.md)
- [`021-la-conformite-de-reglages-l1`](amendements/021-la-conformite-de-reglages-l1.md)
- [`022-un-essai-instable-de-t3dd-project`](amendements/022-un-essai-instable-de-t3dd-project.md)
- [`023-l-audit-tout-est-reglable-du-socle-et-du-projet`](amendements/023-l-audit-tout-est-reglable-du-socle-et-du-projet.md)
- [`024-la-facade-coupee-en-deux-lots-l7a-et-l7b`](amendements/024-la-facade-coupee-en-deux-lots-l7a-et-l7b.md)
- [`025-ce-que-la-validation-de-gpu-md-demande-offload-actif`](amendements/025-ce-que-la-validation-de-gpu-md-demande-offload-actif.md)
- [`026-ce-que-l-ecriture-de-la-publication-frame-l4-demande`](amendements/026-ce-que-l-ecriture-de-la-publication-frame-l4-demande.md)
- [`027-les-arrets-de-l-auteur-de-core-l7b-le-reste-de-la-facade`](amendements/027-les-arrets-de-l-auteur-de-core-l7b-le-reste-de-la-facade.md)
- [`028-les-quatre-arrets-de-core-l7b-apres-les-coutures-a-et-b`](amendements/028-les-quatre-arrets-de-core-l7b-apres-les-coutures-a-et-b.md)
- [`029-les-arrets-ouverts-de-core-l7b-apres-son-temps-4`](amendements/029-les-arrets-ouverts-de-core-l7b-apres-son-temps-4.md)
- [`030-defaut-grave-le-conducteur-tourne-a-vide-ou-ne-repond`](amendements/030-defaut-grave-le-conducteur-tourne-a-vide-ou-ne-repond.md)
- [`031-l-arret-2-de-core-l7b-le-role-juge-au-demarrage`](amendements/031-l-arret-2-de-core-l7b-le-role-juge-au-demarrage.md)
- [`032-deux-outils-communs-du-socle-demandes-par-gpu`](amendements/032-deux-outils-communs-du-socle-demandes-par-gpu.md)
- [`033-les-bornes-de-setting-project-set-dans-l-essai-d-une-attente`](amendements/033-les-bornes-de-setting-project-set-dans-l-essai-d-une-attente.md)
- [`034-les-cinq-arrets-de-core-l7b-defaut-et-precision`](amendements/034-les-cinq-arrets-de-core-l7b-defaut-et-precision.md)
- [`035-l-audit-du-code-du-socle-defauts-et-fusions`](amendements/035-l-audit-du-code-du-socle-defauts-et-fusions.md)
- [`036-les-chiffres-hexadecimaux-d-un-octet`](amendements/036-les-chiffres-hexadecimaux-d-un-octet.md)
- [`037-ce-que-le-code-de-core-l7b-a-fait-sans-que-ce-design`](amendements/037-ce-que-le-code-de-core-l7b-a-fait-sans-que-ce-design.md)
- [`038-les-aides-d-essai-de-l-hote-des-modules-et-la-copie-d-un-jeu`](amendements/038-les-aides-d-essai-de-l-hote-des-modules-et-la-copie-d-un-jeu.md)
- [`039-ce-que-le-code-de-p1-audit-socle-precise`](amendements/039-ce-que-le-code-de-p1-audit-socle-precise.md)
- [`040-t3dd-collections-draw-system-bits-est-retiree`](amendements/040-t3dd-collections-draw-system-bits-est-retiree.md)
- [`041-le-niveau-du-canal-d-un-module-d-une-seule-ecriture`](amendements/041-le-niveau-du-canal-d-un-module-d-une-seule-ecriture.md)
- [`042-deux-lectures-publiques-neuves-du-socle`](amendements/042-deux-lectures-publiques-neuves-du-socle.md)
- [`043-la-recherche-dans-le-journal-des-essais-et-une-erreur`](amendements/043-la-recherche-dans-le-journal-des-essais-et-une-erreur.md)
- [`044-la-remise-du-fil-principal-la-porte-le-fil-du-conducteur`](amendements/044-la-remise-du-fil-principal-la-porte-le-fil-du-conducteur.md)
- [`045-la-pression-des-systemes-d-apple-sans-allocation-le-signal`](amendements/045-la-pression-des-systemes-d-apple-sans-allocation-le-signal.md)
- [`046-l-attache-du-fil-principal-par-un-module`](amendements/046-l-attache-du-fil-principal-par-un-module.md)
- [`047-ce-que-la-facade-doit-aux-commandes-du-monde-le-module`](amendements/047-ce-que-la-facade-doit-aux-commandes-du-monde-le-module.md)
- [`048-ce-qu-on-attend-en-jeu-va-a-l-ouvrier-de-l-attente`](amendements/048-ce-qu-on-attend-en-jeu-va-a-l-ouvrier-de-l-attente.md)
- [`049-le-nud-s3-et-la-facade-pour-les-valeurs-qui-attendent`](amendements/049-le-nud-s3-et-la-facade-pour-les-valeurs-qui-attendent.md)
- [`050-un-module-dit-qu-une-de-ses-ressources-est-rechargee`](amendements/050-un-module-dit-qu-une-de-ses-ressources-est-rechargee.md)
- [`051-l-arret-sur-un-signal-du-systeme`](amendements/051-l-arret-sur-un-signal-du-systeme.md)
- [`052-un-seul-circuit-de-recette-de-compilation-d-installation`](amendements/052-un-seul-circuit-de-recette-de-compilation-d-installation.md)
- [`053-la-panique-d-un-ouvrier-lue-par-le-conducteur-au-repos-comme`](amendements/053-la-panique-d-un-ouvrier-lue-par-le-conducteur-au-repos-comme.md)
- [`054-ce-que-fait-le-module-du-jeu-ecrit-en-entier`](amendements/054-ce-que-fait-le-module-du-jeu-ecrit-en-entier.md)
- [`055-un-seul-ensemble-de-bits-partage-entre-fils-une-seule-place`](amendements/055-un-seul-ensemble-de-bits-partage-entre-fils-une-seule-place.md)
- [`056-une-personne-attend-le-lancement-ses-preparations-vont`](amendements/056-une-personne-attend-le-lancement-ses-preparations-vont.md)
- [`057-la-facade-fait-naitre-le-monde-d-une-piste-et-le-lache`](amendements/057-la-facade-fait-naitre-le-monde-d-une-piste-et-le-lache.md)
- [`058-une-place-reservee-a-l-arret`](amendements/058-une-place-reservee-a-l-arret.md)
- [`059-le-rectangle-du-plan-dans-la-crate-des-maths`](amendements/059-le-rectangle-du-plan-dans-la-crate-des-maths.md)
- [`060-ce-que-les-deux-premieres-relectures-completes-de-core-l6b`](amendements/060-ce-que-les-deux-premieres-relectures-completes-de-core-l6b.md)
- [`061-un-hote-sans-piste-recoit-les-declarations-des-modules`](amendements/061-un-hote-sans-piste-recoit-les-declarations-des-modules.md)
- [`062-chaque-hote-range-ses-evenements`](amendements/062-chaque-hote-range-ses-evenements.md)
- [`063-qui-range-les-evenements-quand-et-a-quel-prix-le-drapeau`](amendements/063-qui-range-les-evenements-quand-et-a-quel-prix-le-drapeau.md)
- [`064-l-hote-a-conducteur-range-ses-evenements-a-chaque-point`](amendements/064-l-hote-a-conducteur-range-ses-evenements-a-chaque-point.md)
- [`065-un-ensemble-de-drapeaux-ecrit-une-fois`](amendements/065-un-ensemble-de-drapeaux-ecrit-une-fois.md)
- [`066-un-seul-registre-de-commandes-par-processus`](amendements/066-un-seul-registre-de-commandes-par-processus.md)
- [`067-les-aides-d-essai-du-socle-de-la-facade-et-de-l-hote`](amendements/067-les-aides-d-essai-du-socle-de-la-facade-et-de-l-hote.md)
- [`068-l-empreinte-de-chargement-l-etat-au-lancement-et-la-tete`](amendements/068-l-empreinte-de-chargement-l-etat-au-lancement-et-la-tete.md)
- [`069-les-aides-d-essai-restantes-ecrites-une-fois-nom-de-la-piste`](amendements/069-les-aides-d-essai-restantes-ecrites-une-fois-nom-de-la-piste.md)
- [`070-la-forme-ecrite-d-un-code-temporel-verifiee-sans-l-ecrire`](amendements/070-la-forme-ecrite-d-un-code-temporel-verifiee-sans-l-ecrire.md)
- [`071-les-reglages-project-declares-dans-une-crate-qu-un-hote-lie`](amendements/071-les-reglages-project-declares-dans-une-crate-qu-un-hote-lie.md)
- [`072-le-transport-d-un-fournisseur-de-commandes-par-processus`](amendements/072-le-transport-d-un-fournisseur-de-commandes-par-processus.md)
- [`073-la-vie-entiere-d-un-programme-du-moteur-ecrite-une-fois`](amendements/073-la-vie-entiere-d-un-programme-du-moteur-ecrite-une-fois.md)
- [`074-la-piste-du-programme-telle-que-son-lot-l-ecrit-reveil`](amendements/074-la-piste-du-programme-telle-que-son-lot-l-ecrit-reveil.md)
- [`075-l-entree-d-un-module-dans-une-liste-ecrite-a-la-main-livree`](amendements/075-l-entree-d-un-module-dans-une-liste-ecrite-a-la-main-livree.md)
- [`076-les-choix-fermes-d-une-crate-basse-tenus-par-leur-crate`](amendements/076-les-choix-fermes-d-une-crate-basse-tenus-par-leur-crate.md)
- [`077-la-lecture-des-dossiers-de-la-personne-dans-une-petite-crate`](amendements/077-la-lecture-des-dossiers-de-la-personne-dans-une-petite-crate.md)
- [`078-les-etapes-d-un-module-qui-n-a-rien-a-y-faire-ecrites`](amendements/078-les-etapes-d-un-module-qui-n-a-rien-a-y-faire-ecrites.md)
- [`079-les-noms-de-la-facade-et-du-contrat-de-module-tenus-par-leur`](amendements/079-les-noms-de-la-facade-et-du-contrat-de-module-tenus-par-leur.md)
- [`080-une-declaration-une-offre-ou-un-module-donne-deux-fois`](amendements/080-une-declaration-une-offre-ou-un-module-donne-deux-fois.md)
- [`081-une-seule-identite-du-dossier-d-un-projet-et-un-seul`](amendements/081-une-seule-identite-du-dossier-d-un-projet-et-un-seul.md)
- [`082-t3dd-math-gagne-demi-flottants-octaedrique-normale-aire`](amendements/082-t3dd-math-gagne-demi-flottants-octaedrique-normale-aire.md)
- [`083-une-seule-ecriture-de-la-verification-d-un-nom-tenu-sous`](amendements/083-une-seule-ecriture-de-la-verification-d-un-nom-tenu-sous.md)
- [`084-un-module-pose-un-travail-de-fond-en-boite-sa-fin-redemande`](amendements/084-un-module-pose-un-travail-de-fond-en-boite-sa-fin-redemande.md)
- [`085-t3dd-base-gagne-le-melangeur-unique-du-moteur-mix`](amendements/085-t3dd-base-gagne-le-melangeur-unique-du-moteur-mix.md)
- [`086-les-choix-du-lot-core-travail-de-fond-une-etagere-reservee`](amendements/086-les-choix-du-lot-core-travail-de-fond-une-etagere-reservee.md)
- [`087-journal-prend-le-code-d-une-ligne-code-code`](amendements/087-journal-prend-le-code-d-une-ligne-code-code.md)
- `005-commandes-la-porte-unique-et-l-enveloppe.md` §3.8.3
- `005-commandes-la-porte-unique-et-l-enveloppe.md` §3.8.3
- `010-commandes-api-publique.md` (« Les noms que d'autres crates lisent »)
- `005-commandes-la-porte-unique-et-l-enveloppe.md` §3.8.3 (« Promis, pas encore dans le code : la copie sur disque »)
- `010-commandes-api-publique.md` (« Les noms que d'autres crates lisent »)
- [`093-microsecondes-d-une-milliseconde-plus-grand-commun-diviseur`](amendements/093-microsecondes-d-une-milliseconde-plus-grand-commun-diviseur.md)
- [`094-ce-que-le-code-de-core-porte-de-chargement-precise`](amendements/094-ce-que-le-code-de-core-porte-de-chargement-precise.md)
- [`095-le-pas-de-xorshift-et-la-constante-du-nombre-d-or-ecrits`](amendements/095-le-pas-de-xorshift-et-la-constante-du-nombre-d-or-ecrits.md)
- [`096-des-mots-simples-a-zero-zeroed-u64-a-cote-des-atomiques`](amendements/096-des-mots-simples-a-zero-zeroed-u64-a-cote-des-atomiques.md)
- [`097-les-conversions-ecrites-a-la-main-une-seule-ecriture`](amendements/097-les-conversions-ecrites-a-la-main-une-seule-ecriture.md)
- [`098-annuler-un-travail-de-fond-seulement-s-il-est-au-repos-lire`](amendements/098-annuler-un-travail-de-fond-seulement-s-il-est-au-repos-lire.md)
- [`099-les-deux-moities-d-un-mot-de-64-bits-ecrites-une-fois`](amendements/099-les-deux-moities-d-un-mot-de-64-bits-ecrites-une-fois.md)
- [`100-le-canal-du-journal-de-la-facade-et-celui-de-l-hote`](amendements/100-le-canal-du-journal-de-la-facade-et-celui-de-l-hote.md)
- [`101-les-saturations-vers-16-et-8-bits-ecrites-une-fois-au-socle`](amendements/101-les-saturations-vers-16-et-8-bits-ecrites-une-fois-au-socle.md)
- [`102-le-repertoire-vide-et-le-module-d-un-essai-ecrits-une-fois`](amendements/102-le-repertoire-vide-et-le-module-d-un-essai-ecrits-une-fois.md)
- [`103-la-date-d-un-temps-universel-la-regle-d-un-nom-de-module`](amendements/103-la-date-d-un-temps-universel-la-regle-d-un-nom-de-module.md)
- [`104-la-facade-et-les-modules-leurs-commandes-nommees-par-leur`](amendements/104-la-facade-et-les-modules-leurs-commandes-nommees-par-leur.md)
- [`105-le-retrait-de-l-etat-d-un-module-le-pas-d-un-rang`](amendements/105-le-retrait-de-l-etat-d-un-module-le-pas-d-un-rang.md)
- [`106-une-seule-mesure-des-allocations-des-essais-et-la-poignee`](amendements/106-une-seule-mesure-des-allocations-des-essais-et-la-poignee.md)
- [`107-le-dossier-d-un-essai-la-racine-du-depot-et-git-isole`](amendements/107-le-dossier-d-un-essai-la-racine-du-depot-et-git-isole.md)
- [`108-le-programme-lit-et-suit-les-reglages-d-un-module`](amendements/108-le-programme-lit-et-suit-les-reglages-d-un-module.md)
- [`109-l-elargissement-d-un-compte-de-la-machine-en-64-bits-ecrit`](amendements/109-l-elargissement-d-un-compte-de-la-machine-en-64-bits-ecrit.md)
- [`110-l-empreinte-d-un-contenu-en-parties-des-sous-arbres`](amendements/110-l-empreinte-d-un-contenu-en-parties-des-sous-arbres.md)
- [`111-le-dossier-du-projet-donne-a-la-preparation-d-un-module`](amendements/111-le-dossier-du-projet-donne-a-la-preparation-d-un-module.md)
- [`112-ce-que-la-facade-porte-pour-la-boucle-de-frame-reglages`](amendements/112-ce-que-la-facade-porte-pour-la-boucle-de-frame-reglages.md)
- [`113-des-mots-de-32-bits-a-zero-zeroed-u32-a-cote-de-zeroed-u64`](amendements/113-des-mots-de-32-bits-a-zero-zeroed-u32-a-cote-de-zeroed-u64.md)
- [`114-ce-que-facade-pour-le-monde-a-precise-plan-de-workers-refus`](amendements/114-ce-que-facade-pour-le-monde-a-precise-plan-de-workers-refus.md)

## Choix du mainteneur

- Au lancement, tous les travaux de service que les modules demandent passent avant la première image. Cette image peut arriver un peu plus tard (DEC-369).
