# Design — Le monde : entités, composants, systèmes, réflexion

| | |
|---|---|
| **Chantier** | P1 |
| **Statut** | VALIDÉ |
| **Date** | 2026-11-17 (seconde passe : relecture de l'agent qui conduit le chantier, DEC-105, accord avec les brouillons de `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` et `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` ; puis tour d'accord final entre les sept designs de P1 ; puis corrections de la relecture de conformité (commandes des événements, part de stockage, lots, journal par segments, réglages sans valeur supposée, noms à nous). Les choix qui portaient `[à mesurer : banc préparatoire prep-ecs, Q-ECS…]` sont tranchés depuis la mesure du 2026-11-18 (`bench/resultats/P1/prep-ecs.json`, commit `4979a19`, Rust 1.100.0, **machine pas au repos** ; règles au §12 et dans `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md`, décisions et chiffres au §12, « Résultats de `prep-ecs` ») ; restent marqués le second tour de Q-ECS1 et les quatre points que le bruit n'a pas permis de trancher, que le mainteneur a fait remesurer (questions 6 et 7, réponses (a), DEC-128) : le design sera représenté après ce second tour (DEC-107) ; il ne reste aucun point à accorder avec un autre design ; puis les réponses du mainteneur du 2026-11-17 reportées, DEC-108, DEC-114 à DEC-116, §13 ; le 2026-11-18, DEC-136 (tout est multijoueur par défaut) et sa précision par le mainteneur : photo du monde et retour en arrière qui ne coûtent que ce qui a changé, sous l'option `rollback` ; drapeau `predicted` par composant ; empreintes par composant ; aléa dans le monde ; plusieurs mondes sans rien de global ; et, sans les options réseau, aucun coût pour un jeu solo ; §3.17 nouvelle, table en tête du §13 ; puis, le même jour, la relecture de conformité de DEC-136 reprise : refus hors de l'autorité au socle, ressources prédites copiables sans allocation, index gelés, empreintes rangées par nom, points d'accroche génériques et tout le code de l'option à L10 ; puis, le même jour, la deuxième relecture de conformité de DEC-136 reprise (écritures refusées hors de l'autorité, mode posé par l'API du monde, tests déplacés, plage des positions écrite juste) ; puis la troisième relecture de conformité de DEC-136 reprise (filtre des entités prédites restreint, marqueur de `replication`) ; puis la quatrième relecture de conformité de DEC-136 reprise (photo des seules entités `Predicted`) ; puis la cinquième relecture de conformité de DEC-136 reprise (portée du retour, commutateur basculé dans la fenêtre) ; puis la sixième relecture de conformité de DEC-136 reprise (écrivain structurel qui dit ce qu'il touche, règle de la portée `all`, banc dans les deux portées) ; puis la septième relecture de conformité de DEC-136 reprise (contrôle des enregistrements au nœud de plan, types spatiaux prédits, démonstration rembobinable) ; puis la huitième relecture de conformité de DEC-136 reprise (`GlobalPlacement` prédit, plancher au dernier lot de création, règle 1 et P5) ; puis la neuvième relecture de conformité de DEC-136 reprise (origine des lots, systèmes dérivés, limite pour P6) ; puis la dixième relecture de conformité de DEC-136 reprise (lot du jeu coupé par un compte, origine une fois par application, `ModuleName`) ; puis la onzième relecture de conformité de DEC-136 reprise (borne en octets, durée surveillée, entrée de journal sous l'option, limite de l'édition en direct) ; puis, le 2026-11-18, la **seconde passe d'amendement**, qui reporte ce qui a été tranché depuis la soumission (DEC-142 à DEC-184 ; études `etude-p1-ecs.md`, `docs/specs/P8-editeur-complet-export-web-et-ia/365-outils-de-debogage/001-etude-debug.md`, `docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/012-etudes-etude-usages-hors-jeu.md`, `docs/specs/P6-monde-animation-audio-terrain-foules-film/019-animation/002-etudes-etude-animation.md`, `docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/008-etudes-etude-pnj-navigation.md`, `docs/specs/P5-physique/027-physique/002-etudes-etude-physique.md`, `docs/specs/P4-assets-et-chargement/017-chargement-des-assets-en-continu/002-etudes-etude-assets-streaming.md`) : liens entre entités, opérations en masse, groupes par clé, passage d'un monde à l'autre (DEC-151), contention sur beaucoup de cœurs, photo par bloc et photo complète, contrat de la réflexion, identité et poignée d'asset, espace colorimétrique et unités photométriques, deux classes d'état d'animation, ce que P1 prévoit pour les PNJ, la physique et les très grandes maquettes, observateurs de débogage, table des chemins par plateforme, origine des lots par l'observateur de structure (remarque R-b) ; §3.18 à §3.21 nouvelles, table en tête du §13 ; puis l'alignement sur `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` et `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` finis : `AssetId(u128)` dans `t3dd_base`, systèmes d'une famille à cadence et à budget, contrat de vue tenu par `publish_reads_world_once_for_n_views` ; puis la relecture de conformité de la seconde passe reprise : format des codes temporels, nom unique du budget d'une famille, techniques de DEC-150 au §8, tables par plateforme à une colonne par plateforme, réponses aux questions des fiches de bancs au §12 ; puis, le 2026-11-18, la **troisième passe d'amendement** (DEC-185 à DEC-210 ; études de l'audio, de l'interface en jeu, des grands mondes, des effets visuels, du code de jeu et de l'éditeur ; familles T-AUD, T-UI, T-MON, T-EFX, T-JEU de la règle 03) : clé de cellule, origine de lot « cellule déterministe », interface retenue (lien ordonné, `changed_rows`), identité des objets générés par `t3dd_math::draw`, effets et événements de présentation, rechargement du code (regel par nom stable, photo complète sous `full-photo`), points d'accroche de l'éditeur ; §3.22 nouvelle ; table en tête du §13) ; 2026-11-19, quatrième passe d'amendement : écarts de la relecture de cohérence avec `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` et `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` corrigés (pas refermé par `abandon_step`, forme du nœud S5 et `trim_nodes`, installeurs des graphes, ordre complet d'un pas, essai `r1-essai` sans preuve d'allocation, nom du budget du lot) ; table en tête du §13 ; 2026-11-19, préparation de la validation sans les mesures (DEC-223) : chaque point qui attendait une mesure porte « à trancher par la mesure », avec son défaut, son banc et sa règle ; notre stockage est le défaut, derrière une porte interne qui borne une bascule vers `hecs` (§10) ; plus aucun lot n'attend un banc ; table en tête du §13 |
| **Specs d'entrée** | `docs/specs/000-etudes/004-core-modele-objet/etude-reference.md` ; pour D12 : `docs/specs/P9-reseau-serveurs-et-production-virtuelle/028-reseau/001-etude-reference.md` (flux 6, EX-21 à EX-28), `docs/specs/000-etudes/006-monde/etude-reference.md` (4.4, EX-19 à EX-26) ; à connaître : `core-boucle-de-frame.md`, `core-taches-threads.md` (6.9, machine de mesure) |
| **Crates concernées** | `t3dd_ecs`, `t3dd_ecs_macros`, `t3dd_reflect`, `t3dd_reflect_macros` |
| **Designs dont celui-ci dépend** | les six autres designs de P1, dans leur état aux commits : `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` `d740c20`, `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` `1773564`, `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` `d740c20`, `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` `d740c20`, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` `2b6b613`, `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` `d26ac42` (qui s'appuie sur celui-ci, §3.15) ; les sept designs de P1 sont soumis ensemble, leur accord conduit par l'agent du chantier (tour de clôture) et vérifié par les relectures de conformité |

Sources de ce design, lues le 2026-11-17 : les specs ci-dessus ; `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/001-chantier-coeur.md` en
entier ; les décisions DEC-083, DEC-086, DEC-091 à DEC-102 ; `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` et `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` ; le
source des candidates à la version citée (`bevy_ecs` 0.20.1, `hecs` 0.11.2, `secs` 0.1.0,
téléchargés depuis le registre public) ; des recherches sur le web citées là où elles servent ;
quatre essais compilés hors du dépôt (§10, « Frontières non Rust ») ; pour la seconde passe,
DEC-105 et les brouillons de `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` et `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` committés sur
`develop`. Rien ici ne vient du source
de l'app de référence : les constats sur l'app de référence sont ceux des specs. Ce qui y est marqué `[à vérifier]`
n'est pas établi, et aucun choix ne s'y appuie ; les tailles d'objets relevées par la spec
valent pour l'éditeur de l'app de référence, pas pour un jeu cuit, et ne servent ici que d'ordre de
grandeur.


## Parties du document

Le texte de ce design est rangé en parties ; cet index garde le titre, la table, les sections tenues par les contrôles (§7, §8, §16, Statut) et, pour chaque section déplacée, son titre avec le lien vers sa partie.

| Partie | Lignes | Contenu |
|---|---|---|
| [002-exigences-reprises-des-specs.md](002-exigences-reprises-des-specs.md) | 103 | 2. Exigences reprises des specs … Ce que `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` attend de ce design |
| [003-architecture-crates-identites-et-stockage.md](003-architecture-crates-identites-et-stockage.md) | 450 | 3. Architecture … 3.5 Le stockage |
| [004-detection-de-changement-et-requetes.md](004-detection-de-changement-et-requetes.md) | 306 | 3.6 La détection de changement … 3.7 Les requêtes |
| [005-changements-de-structure-differes.md](005-changements-de-structure-differes.md) | 407 | 3.8 Les changements de structure différés (T-CPU-8, EX-19) |
| [006-systemes-ressources-et-couts.md](006-systemes-ressources-et-couts.md) | 439 | 3.9 Les systèmes, leurs accès, et l'accès au monde depuis les tâches … 3.11 Ce que coûte chaque opération chaude |
| [007-placement-hierarchie-replication-et-reflexion.md](007-placement-hierarchie-replication-et-reflexion.md) | 689 | 3.12 Le placement et la hiérarchie (D12, EX-6, EX-10, Q-14) … 3.16 Les commandes et l'accès au monde |
| [008-multijoueur-par-defaut-et-liens-entre-entites.md](008-multijoueur-par-defaut-et-liens-entre-entites.md) | 460 | 3.17 Le multijoueur par défaut : ce que le monde porte dès P1 (DEC-136) … 3.18 Les liens entre entités (DEC-151, T-ECS-2) |
| [009-operations-en-masse-et-plateformes.md](009-operations-en-masse-et-plateformes.md) | 167 | 3.19 Opérations en masse, groupes par clé, passage d'un monde à l'autre (DEC-151) … 3.21 Par plateforme : capacité, chemin, repli, état (DEC-142, DEC-148) |
| [010-grands-mondes-interface-effets-et-son.md](010-grands-mondes-interface-effets-et-son.md) | 254 | 3.22 Troisième passe : grands mondes, interface, effets, son et code de jeu (DEC-185 à DEC-206) |
| [011-api-publique.md](011-api-publique.md) | 685 | 4. API publique |
| [012-memoire.md](012-memoire.md) | 156 | 6. Mémoire … 6.6 Ce qui borne le temps de compilation (D14, C-1) |
| [013-surface-de-commande.md](013-surface-de-commande.md) | 271 | 9. Surface de commande … Dans l'éditeur |
| [014-choix-de-pile-et-dependances.md](014-choix-de-pile-et-dependances.md) | 324 | Les trois critères de DEC-102 : notre ECS, ou une bibliothèque … Frontières non Rust |
| [015-plan-de-tests-et-de-mesures.md](015-plan-de-tests-et-de-mesures.md) | 157 | 12. Plan de tests et de mesures |
| [016-resultats-des-mesures-preparatoires.md](016-resultats-des-mesures-preparatoires.md) | 174 | Résultats de prep-ecs, et les décisions qu'ils donnent … Questions ouvertes de la fiche de prep-monde-cle : réponses (troisième passe) |
| [017-ecarts-risques-et-questions-ouvertes.md](017-ecarts-risques-et-questions-ouvertes.md) | 191 | 13. Écarts, risques, questions ouvertes … Demandes nées de prep-ecs aux autres designs |
| [018-seconde-passe-ce-qui-a-change.md](018-seconde-passe-ce-qui-a-change.md) | 301 | Seconde passe (2026-11-17) : ce qui a changé, et où … Ce que ce design fournit à scene.md, et ce qu'il lui laisse |
| [019-questions-pour-le-mainteneur.md](019-questions-pour-le-mainteneur.md) | 244 | Questions pour le mainteneur … Ce qui n'a pas pu être vérifié |
| [020-decoupage-en-lots.md](020-decoupage-en-lots.md) | 195 | 14. Découpage en lots |

## 1. Objectifs et non-objectifs

Ce design pose le **monde** : ce qui contient les données d'un jeu pendant qu'il tourne, et
ce qui décrit ces données pour tous les outils.

- **les entités et leur identité** : un handle générationnel par entité, créé sans verrou,
  jamais réutilisé à tort ; à côté, l'identité stable d'un objet de document et l'identité
  réseau, payées seulement par les entités qui en ont besoin ;
- **le stockage** : les entités rangées par archétype (l'ensemble exact de leurs types de
  composants), chaque type de composant dans son propre magasin, en colonnes faites de
  blocs, en Rust sûr ;
- **les requêtes** et leur parcours, séquentiel ou parallèle, par tranches ou ligne par
  ligne ;
- **la détection de changement** à trois niveaux (colonne, bloc, ligne), la même pour la
  scène immobile, l'éditeur, la scène et la réplication ;
- **les changements de structure différés** (créer, détruire, ajouter, retirer), dans un
  ordre fixé qui ne dépend ni des threads ni d'une clé à fournir, appliqués en parallèle
  par type de composant ;
- **les ressources** (données uniques du monde) et les **événements** entre systèmes ;
- **la déclaration des systèmes** et de leurs accès, d'où l'ordonnanceur déduit le
  parallélisme, et l'**accès au monde** depuis les tâches de l'ordonnanceur, par des
  emprunts contrôlés qui n'attendent jamais ;
- **la hiérarchie et le placement** (positions du monde en `f64`, sans déplacement
  d'origine), propagés seulement là où quelque chose a bougé ;
- **la préparation de la réplication** (D12) et, depuis DEC-136, **du multijoueur par défaut** :
  photo du monde par pas et retour en arrière, composants prédits, empreintes par composant,
  aléa rangé dans le monde, plusieurs mondes par processus (§3.17) ;
- **la réflexion** (`t3dd_reflect`) : une seule description statique de chaque type, d'où
  viennent les schémas des commandes et des réglages, la sérialisation de la scène,
  l'inspecteur de l'éditeur et la réplication ;
- depuis DEC-151, **quatre outils de plus** : les **liens entre entités** (une cible ou une
  liste, index inverse tenu par le monde, nettoyage déclaré, sans fragmenter les archétypes,
  §3.18), les **opérations en masse** par requête, au niveau du bloc (§3.19), le **regroupement
  par clé** et le parcours d'un seul groupe (§3.19), le **passage d'entités d'un monde à un
  autre** (`World::extract`, §3.19) ;
- ce que P1 **prévoit** pour les autres usages, sans le coder (§3.20) : deux classes d'état
  d'animation (DEC-180), les PNJ de foule, l'état prédit des corps de la physique, les très
  grandes maquettes et les vues multiples (DEC-181) ; et les **chemins par plateforme**
  (DEC-142, DEC-148, §3.21) ;
- les **commandes** `entity.*`, `component.*`, `world.*`, `system.*`.

Non-objectifs, et où ils sont traités :

| Ce que ce design ne fait pas | Où |
|------------------------------|-----|
| Workers, vol de travail, graphe de dépendances d'une frame, contexte de tâche | `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` ; ce design lui donne les accès déclarés, les systèmes sous forme de nœuds, les emprunts sans attente du monde et la fonction de conflit (§3.9) |
| Phases d'une frame, pas fixe, interpolation, frontière de commandes, pause | `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` ; ce design lui donne les points d'application des changements différés, la propagation du placement et les versions (§5) |
| Document de scène : format, versions, migration, compositions, identités d'un document, annulation | `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` ; ce design lui fournit ce que dit §3.15 |
| Registre de commandes, schémas JSON, surfaces | `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` ; ce design déclare ses commandes et fournit les descripteurs de la réflexion |
| Registre de réglages | `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` ; ce design déclare ses réglages (§9) |
| Transport réseau, pertinence, priorité, prédiction, envoi | P9, `docs/specs/P9-reseau-serveurs-et-production-virtuelle/028-reseau/010-reseau-sommaire-et-validation.md` ; ce design prépare le modèle de données (§3.13) |
| Monde partitionné, cellules | P6, `docs/specs/P6-monde-animation-audio-terrain-foules-film/372-monde-ouvert/003-monde-ouvert-sommaire-et-validation.md` ; ce design fixe la forme des positions (§3.12) |
| Extraction vers le rendu, matrices relatives à la caméra | P2 et P3 (`docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/001-renderer-sommaire-et-validation.md`) ; ce design fixe ce qu'ils lisent |
| Références aux assets et leur durée de vie | P4, `docs/specs/P4-assets-et-chargement/018-registre-et-preparation-des-assets/008-registre-et-cuisson-sommaire-et-validation.md` (Q-2, Q-9) |
| Rechargement à chaud des types | P7, `docs/specs/P7-code-de-jeu/029-script-et-code-de-jeu/006-code-de-jeu-sommaire-et-validation.md` ; ce design rend le registre des types gelable et regelable (§3.4) |
| Inspecteur de l'éditeur | P3b, `docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md` ; il lira la réflexion (§3.14) |

**En quoi ce système fait mieux que l'app de référence.** Le monde touche au temps de frame CPU (C-10, sur
la scène `cmp-1`, « scène dense en objets dynamiques », à partir de P3) ; il ne touche pas à
l'image : C-11 est sans objet. En P1, ses gains se montrent par les mesures ci-dessous.

| Ce que le système fait mieux | Par rapport à quel constat de spec | Mesure qui le montrera |
|------------------------------|-------------------------------------|------------------------|
| Créer des milliers d'entités par frame sans allocation individuelle, sans verrou et sans recherche de nom : une entité en attente, locale au tampon de la tâche, qui reçoit son handle à l'application, toujours dans le même ordre | `OBJ-F4`, `OBJ-F5`, `OBJ-F6` : verrou global de la table d'objets, ajout sous verrou à trois à cinq index, une allocation de tas par objet | `bench/ecs-structure` (banc annoncé) : 100 000 créations et destructions par pas, 0 allocation du tas en régime établi (C-2), temps publié ; test : création depuis 8 tâches en même temps, aucun verrou |
| Une population immobile ne coûte rien à ceux qui la lisent : un système dont aucune entrée n'a changé ne tourne pas, pour une lecture par type lu, quel que soit le nombre d'archétypes ; un système qui tourne saute les colonnes, puis les blocs, qui n'ont pas changé ; une boucle vectorisée ne marque que ce qu'elle change vraiment (la ligne pour les types suivis ligne par ligne, le bloc pour les autres, §3.6) | `OBJ-F19` : Mass reparcourt tous les blocs qui correspondent à chaque passage ; `OBJ-F2` : le ramasse-miettes refait tout | `bench/ecs-changement` (banc annoncé) : lecteur de 1 000 000 d'entités, 0 % modifiées, **moins d'1 µs** ; tenu par le témoin du banc préparatoire (Q-ECS4, §12) : **0,77 ns** par passe pour 1 000 000 d'entités (EIQ 0,49 ns), contre 617 µs pour les lecteurs `Changed<Health>` de `bevy_ecs` et `ChangeTracker` de `hecs`, machine pas au repos ; C-5 côté CPU (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`) |
| Les changements de structure différés s'appliquent dans un ordre fixé **sans clé fournie par l'auteur** ; le monde est le même quels que soient le nombre de workers, la taille des blocs et le découpage, trois valeurs qui suivent la machine (DEC-105) ; et leur application se fait **en parallèle par type de composant**, sans allocation | `OBJ-F22` : application en série sur le thread de jeu, une commande allouée par type, en fin de phase. Hors de l'app de référence, la référence la plus récente (Unity Entities) rend l'ordre déterministe seulement si l'auteur fournit une clé de tri, et rejoue sur un seul thread (§8, état de l'art) | test d'invariance : même empreinte avec deux tailles de bloc et à 1, 2, 3, 8, 64 participants ; `bench/ecs-structure` : application de 100 000 changements, temps de 1 à N workers |
| Aucune pause liée à la taille du monde : ni ramasse-miettes, ni compactage, ni passe périodique sur les marques de changement (`bevy_ecs`, qui marque par ligne, repasse sur toutes ses marques à intervalle, pour leur rebouclage) | `OBJ-F1`, `OBJ-F3` : marquage complet environ une fois par minute ; `OBJ-F21`, CL-19 : compactage budgété à chaque frame | test : sur 10⁷ versions simulées, aucune opération ne touche un bloc qui n'a pas été écrit ; C-6 à partir de P2 |
| Le parallélisme se déduit des accès déclarés : deux systèmes en conflit ne tournent jamais ensemble (refusé à la construction du graphe, avant toute frame), et un accès non déclaré est refusé à l'exécution sans attendre, au lieu de corrompre une donnée ; aucun contrôle par ligne pendant le parcours (§3.9) | `FRM` (`core-boucle-de-frame`) : frame séquentielle sur le thread de jeu, parallélisme optionnel par fonction ; Mass : graphe d'accès, mais exécution liée au modèle objet (`OBJ-F20`) | C-4 : `bench/ecs-scaling`, efficacité ≥ 80 % à 8 cœurs performance ; essais compilés A et B (§10) |
| Positions du monde en `f64` partout, sans déplacement d'origine : une position a le même sens sur toutes les machines, sans conversion | `WLD-F9` : déplacement d'origine sur 32 bits qui réécrit toutes les positions visibles, sur le thread de jeu ; flux 6 de `docs/specs/P9-reseau-serveurs-et-production-virtuelle/028-reseau/010-reseau-sommaire-et-validation.md` : conversion vers l'origine commune à chaque envoi | test d'exactitude à 2⁴² unités de l'origine ; `prep-maths` M9 pour la conversion relative à la caméra |
| Une réflexion **statique** : aucune inscription au démarrage, aucun appel virtuel par champ sur le chemin de copie, une seule description pour les commandes, les réglages, la scène, l'éditeur et le réseau | `OBJ-F9`, `OBJ-F10` : chaque propriété est un objet à une trentaine de méthodes virtuelles ; enregistrement de toutes les classes et création de tous les objets par défaut au démarrage | test : aucune allocation ni écriture d'état global avant `main` ; banc annoncé `bench/reflect` ; banc annoncé `bench/macros-expansion` (budget : celui de `serde`, mesuré par Q-ECS8, §12 : 11,1 ms par type en build incrémental, profil dev, machine chargée ; `bevy_reflect` en coûte 58,0) |

## 2. Exigences reprises des specs
[002-exigences-reprises-des-specs.md](002-exigences-reprises-des-specs.md)
### `core-modele-objet.md`
[002-exigences-reprises-des-specs.md](002-exigences-reprises-des-specs.md)
### `docs/specs/P9-reseau-serveurs-et-production-virtuelle/028-reseau/010-reseau-sommaire-et-validation.md` (D12, flux 6)
[002-exigences-reprises-des-specs.md](002-exigences-reprises-des-specs.md)
### `docs/specs/P6-monde-animation-audio-terrain-foules-film/372-monde-ouvert/003-monde-ouvert-sommaire-et-validation.md` (ce qui touche au stockage des positions)
[002-exigences-reprises-des-specs.md](002-exigences-reprises-des-specs.md)
### Ce que `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` attend de ce design
[002-exigences-reprises-des-specs.md](002-exigences-reprises-des-specs.md)
## 3. Architecture
[003-architecture-crates-identites-et-stockage.md](003-architecture-crates-identites-et-stockage.md)
### 3.1 Les crates et leur graphe
[003-architecture-crates-identites-et-stockage.md](003-architecture-crates-identites-et-stockage.md)
### 3.2 Module au choix ou socle (DEC-101)
[003-architecture-crates-identites-et-stockage.md](003-architecture-crates-identites-et-stockage.md)
### 3.3 Les entités et leurs identités
[003-architecture-crates-identites-et-stockage.md](003-architecture-crates-identites-et-stockage.md)
### 3.4 Le registre des types
[003-architecture-crates-identites-et-stockage.md](003-architecture-crates-identites-et-stockage.md)
### 3.5 Le stockage
[003-architecture-crates-identites-et-stockage.md](003-architecture-crates-identites-et-stockage.md)
### 3.6 La détection de changement
[003-architecture-crates-identites-et-stockage.md](003-architecture-crates-identites-et-stockage.md)
### 3.7 Les requêtes
[003-architecture-crates-identites-et-stockage.md](003-architecture-crates-identites-et-stockage.md)
### 3.8 Les changements de structure différés (T-CPU-8, EX-19)
[005-changements-de-structure-differes.md](005-changements-de-structure-differes.md)
### 3.9 Les systèmes, leurs accès, et l'accès au monde depuis les tâches
[005-changements-de-structure-differes.md](005-changements-de-structure-differes.md)
### 3.10 Les ressources et les événements
[005-changements-de-structure-differes.md](005-changements-de-structure-differes.md)
### 3.11 Ce que coûte chaque opération chaude
[005-changements-de-structure-differes.md](005-changements-de-structure-differes.md)
### 3.12 Le placement et la hiérarchie (D12, EX-6, EX-10, Q-14)
[007-placement-hierarchie-replication-et-reflexion.md](007-placement-hierarchie-replication-et-reflexion.md)
### 3.13 La réplication, prévue dès maintenant (D12)
[007-placement-hierarchie-replication-et-reflexion.md](007-placement-hierarchie-replication-et-reflexion.md)
### 3.14 La réflexion (`t3dd_reflect`)
[007-placement-hierarchie-replication-et-reflexion.md](007-placement-hierarchie-replication-et-reflexion.md)
### 3.15 Ce que le monde fournit à `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`, et ce qu'il lui laisse
[007-placement-hierarchie-replication-et-reflexion.md](007-placement-hierarchie-replication-et-reflexion.md)
### 3.16 Les commandes et l'accès au monde
[007-placement-hierarchie-replication-et-reflexion.md](007-placement-hierarchie-replication-et-reflexion.md)
### 3.17 Le multijoueur par défaut : ce que le monde porte dès P1 (DEC-136)
[008-multijoueur-par-defaut-et-liens-entre-entites.md](008-multijoueur-par-defaut-et-liens-entre-entites.md)
### 3.18 Les liens entre entités (DEC-151, T-ECS-2)
[008-multijoueur-par-defaut-et-liens-entre-entites.md](008-multijoueur-par-defaut-et-liens-entre-entites.md)
### 3.19 Opérations en masse, groupes par clé, passage d'un monde à l'autre (DEC-151)
[008-multijoueur-par-defaut-et-liens-entre-entites.md](008-multijoueur-par-defaut-et-liens-entre-entites.md)
### 3.20 Ce que P1 prévoit pour les autres usages, sans le coder
[008-multijoueur-par-defaut-et-liens-entre-entites.md](008-multijoueur-par-defaut-et-liens-entre-entites.md)
### 3.21 Par plateforme : capacité, chemin, repli, état (DEC-142, DEC-148)
[008-multijoueur-par-defaut-et-liens-entre-entites.md](008-multijoueur-par-defaut-et-liens-entre-entites.md)
### 3.22 Troisième passe : grands mondes, interface, effets, son et code de jeu (DEC-185 à DEC-206)
[010-grands-mondes-interface-effets-et-son.md](010-grands-mondes-interface-effets-et-son.md)
## 4. API publique
[011-api-publique.md](011-api-publique.md)
## 5. Modèle d'exécution

Un pas est **un seul graphe**, celui de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.7 (forme R1, acceptée par
`ordonnanceur.md` §3.8, tranchée par le tour d'accord) ; le monde part dans le lot de simulation
comme entrée possédée, par `run_graph_owned`, et revient avec lui par le port de fin, même en cas
de faute. **Qui fournit quoi** : `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` le gabarit (phases `boundary`, `simulate`, `react`,
`publish`, et ses nœuds 1, 2, 9, 10) ; ce design les **nœuds de systèmes** de chaque phase, avec
leurs accès, et la **fabrique des nœuds d'application** (`apply_nodes(world_id, point)`, une suite
plan ▪ → un nœud par magasin → entités et journal ▪ par point d'application) ; `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`
compile et exécute. Un système déclare sa phase (`#[system(phase = "react")]`) ; à défaut,
`simulate`.

| # (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`) | Nœud | Exclusif ? | Ce que le monde y fait | Ce qu'il emprunte |
|:---:|------|:---:|-------------------|-------------------|
| 1 | **frontière et horloge** | oui | (a) commandes envoyées par les systèmes au pas précédent, lues par les cases rangées de leurs `DeferredWriter`, dans l'ordre de la clé (§3.8) ; (c) la version de réglages, appliquée par l'implémentation de `SettingsPublisher` (§3.10) ; (e) `CreationBatch` sous budget, avec des handles réservés en bloc (§3.8) ; (f) `SimClock` et la base de versions du pas ; rotation des files d'événements | `&mut World` |
| 2 | lectures de la frontière | non | lectures des commandes `entity.*`, `component.*`, `world.*` (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`) | tout le monde en lecture, par `WorldCells` |
| 3 | systèmes de `simulate` | non | « plan » (versions par type, puis par colonne), puis « run » par plages de blocs ; écritures suivies ; enregistrements différés dans les voies | magasins en partagé, blocs en exclusif ou partagé, sa voie en exclusif ; sans attente |
| 3 | systèmes `exclusive` | oui | ce qu'il leur faut avec `&mut World` | `&mut World` |
| 4 | **plan** (point d'application de `simulate`) | oui | enregistrements des systèmes de `simulate` dans l'ordre de la clé (systèmes par rang, puis cases rangées dans l'ordre des blocs : ni tri ni fusion), plan des déplacements, handles des entités en attente ; les files de commandes restent pour le nœud 1 du pas suivant | `&mut World` |
| 5 | un nœud par magasin | non | rejoue sa liste de déplacements, prend ses valeurs dans les voies | son magasin et les files de son type, en exclusif |
| 6 | **entités et journal** | oui | table des entités, générations, index des identités, journal de structure, table de hiérarchie des arbres touchés | `&mut World` |
| 7 | systèmes de `react` | non | réactions (lecteurs du journal de structure), **propagation du placement** par `set_if_changed` (§3.12) ; et tout système déclaré dans cette phase | comme 3 |
| 8 | **point d'application de `react`** | oui, puis non, puis oui | la même suite que 4 à 6 (8a plan, magasins, 8b entités et journal ; `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.7), pour les enregistrements des systèmes de `react` ; s'il n'y en a aucun, 8a rend `Continue` dès sa première lecture (un nœud exclusif n'a pas de plan), les nœuds des magasins ont un plan nul et finissent sur place, et 8b rend `Continue` de même | comme 4 à 6 |
| 9 | publication (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`) | non | ses tâches lisent les lignes de `GlobalPlacement` marquées pendant le pas, bloc par bloc (`Query` filtrée par changement), et écrivent dans le `BlockOutput` du nœud de publication ; le monde ne leur fournit que la lecture | magasins lus en partagé |
| 10 | **bilan** (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`) | oui | `World::written_in` (§3.6), plus proche échéance de la file des `WakeAt`, systèmes « à chaque pas » actifs | `&mut World` (lecture) |

**Au lot de service**, entre deux lots de pas (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.8) : création et destruction d'un
monde (S2), allumage et extinction d'un module (S3), `World::trim` (S5, ci-dessous), installation
d'un graphe : compilé hors de la frame sans le monde, **lié** (prise des `StorageShare`, S6 ou
S2 pour une piste qui naît), puis installé — par S6 pour le graphe de pas (et le graphe de
resimulation d'une piste `predicting`), par le conducteur, au retour du lot, pour le graphe de
service et pour tous les graphes d'une piste qui naît (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.8) —, §3.9.

**Ce que vide `World::trim`** (nœud S5 ; forme alignée le 2026-11-19 sur `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.8, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`
et `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` : **un nœud parallèle par magasin**, fabriqué par `trim_nodes(world)`, vide son
magasin — blocs de réserve, pages du magasin par clé — par sa part du stockage ; **puis un nœud
exclusif** de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`, qui a l'entrée du lot en `&mut`, appelle `World::trim` pour ce qui n'est
pas d'un magasin, puis vide les modules servis l'un après l'autre par `RunningModule::trim`, qui ne
reçoit plus le monde : `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` `ee9006c`). Le tout, magasins et reste du monde, vide ce que le
monde garde de capacité au-delà de son besoin : blocs de réserve au-delà de `ecs.chunk.spare_per_column`, pages vides du magasin par
clé, voies différées, files d'événements, listes du plan et segments du journal au-delà de leur
plus haut niveau récent ; et **ce qu'un module garde dans le monde** : une ressource peut
déclarer sa fonction de vidage (`ResourceDecl::trim`), que `World::trim` appelle avec la
ressource en `&mut` et le `RoomToFree` où laisser sa place — c'est ainsi qu'un module vide ses caches rangés dans le monde, puisque
son propre `trim` ne le voit plus. Sous ce qui reste du budget du lot de service
(`frame.service.budget_fraction` de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`, une fraction du pas nominal) : les nœuds des
magasins en parallèle, puis le nœud exclusif, qui s'arrête au budget ; ce qui reste continue au lot
de service suivant, magasin par magasin. **Aucun bloc ne se libère dans le lot** (issue 36), sauf
la fin d'une liste coupée sur place (A71.13) : les nœuds et
`World::trim_after_store_nodes` laissent les blocs rendus dans un `RoomToFree`, qu'un ouvrier du fond
libère (`002-boucle-d-image`, A71.13). `World::trim`, hors du lot, libère lui-même avant de rendre la main. Un nœud de coupe lancé seul
(`World::run_system_alone`) garde les blocs qu'il vide dans son magasin jusqu'au vidage suivant
(`World::trim`, `World::trim_after_store_nodes` ou `World::take_released`).

**Sans ordonnanceur** (tests, outils) : `World::run_system_alone` et `World::write_queued_now`
exécutent les mêmes nœuds l'un après l'autre sur le thread appelant ; par l'invariance (§3.8),
le monde obtenu est le même qu'avec le graphe.

**Place dans le pipelining (D3).** Le monde appartient à l'étage de simulation (N+1).
L'étage de préparation du rendu (N) ne lit jamais le monde : il lit ce que la publication a
copié à la fin du pas dans l'emplacement de frame. Aucune attente entre étages ne vient du
monde.

**Points de synchronisation, et pourquoi** : les barrières ci-dessus, et elles seules. La
frontière et le bilan sont ceux de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` ; le plan et « entités et journal » sont le prix
des changements de structure (un ordre total et une table des entités cohérente) et ne
touchent à aucune donnée de composant. Entre deux barrières, les seules attentes sont les
dépendances du graphe, qui viennent des accès déclarés.

## 6. Mémoire
[012-memoire.md](012-memoire.md)
### 6.1 Disposition
[012-memoire.md](012-memoire.md)
### 6.2 Allocateurs et durées de vie
[012-memoire.md](012-memoire.md)
### 6.3 Budget d'allocation par frame
[012-memoire.md](012-memoire.md)
### 6.4 Ce que la machine change, et ce qu'elle ne change pas (DEC-105)
[012-memoire.md](012-memoire.md)
### 6.5 Quand rien ne change
[012-memoire.md](012-memoire.md)
### 6.6 Ce qui borne le temps de compilation (D14, C-1)
[012-memoire.md](012-memoire.md)
## 7. Défauts évités

| # | S'applique ? | Réponse du design | Vérification |
|---|:---:|---|---|
| D1 | oui | Monde par archétypes, entités par handles générationnels (génération retirée au bout du compteur), aucun ramasse-miettes : une entité meurt au point d'application de sa destruction. Les références entre entités sont des handles vérifiés à chaque lecture. Aucun `Rc`/`Arc` dans les données de jeu (composants, ressources, événements). **Une seule** possession partagée par monde, son stockage (`WorldCells`), prise hors d'un pas par les nœuds à la liaison de leur graphe (`StorageBinding`, lot de service), jamais clonée pendant un pas, et qui ne sort de la crate que sous une part opaque sans `Clone` (§3.9) ; admise par DEC-115 (`07-conventions-rust.md`, « Données et mémoire ») | tests : handle périmé → `Stale`, jamais l'entité suivante, y compris au bout du compteur ; `storage_binding_refused_in_step`, `step_refused_while_binding_open`, `one_share_per_bound_node`, `storage_shares_released_with_graph`, `storage_share_is_not_clone`, `storage_binding_is_not_clone` ; revue : un seul `Arc` dans `t3dd_ecs`, celui de `WorldCells` ; C-6 (P2) sans pic périodique |
| D2 | oui | Systèmes parallèles par défaut : le parallélisme se déduit des accès déclarés ; les conflits sont refusés à la construction du graphe ; chaque emprunt est contrôlé à l'exécution sans attente (forme B) ; parcours parallèle par plages de blocs découpées par l'ordonnanceur ; application des changements différés en parallèle, un nœud par magasin. | C-4, `bench/ecs-scaling` (≥ 80 % pour les N workers de frame ; N = 8 sur la machine de mesure) ; essais A et B (§10) ; test : un système qui écrit un type non déclaré reçoit `task.access_conflict`, aucune donnée n'est touchée |
| D3 | oui | Le monde est à l'étage de simulation ; la préparation du rendu lit une copie extraite, jamais le monde ; aucune attente entre étages ne vient d'ici. | revue de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` contre §5 ; test : la préparation du rendu ne tient aucun emprunt du monde (type) |
| D4 | oui | Zéro allocation en régime établi : blocs de capacité fixe et blocs de réserve, voies à capacité gardée, tables de travail dans l'arène de tâche (§6.3). | C-2 (`bench/alloc-frame`, test bloquant) sur `p1-simulation` avec créations, destructions, ajouts et retraits à chaque pas |
| D5 | oui | Réflexion à la compilation, statique, sans inscription au démarrage ; niveau « textes » absent du jeu livré sauf demande ; une seule dérivation pour commandes, réglages, scène, éditeur et réseau. | test : aucun état global écrit avant `main` (les descripteurs sont des `static`) ; test : le binaire livré de `p1-simulation` ne contient aucun texte de documentation de champ ; `bench/macros-expansion` |
| D6 | non | Sans objet : aucun pipeline GPU. | — |
| D7 | non | Sans objet : aucun rendu ; le monde fournit les lignes changées à l'extraction (P3). | — |
| D8 | non | Sans objet : aucune synchronisation GPU. | — |
| D9 | non | Sans objet : les systèmes sont du Rust compilé ; rien n'est interprété (la réflexion décrit, elle n'exécute pas). | — |
| D10 | oui | Ajouter un composant ou un système ne recompile que sa crate et le jeu : les descripteurs sont produits dans la crate du type, aucun registre central à régénérer ; le gel du registre est recommençable pour le rechargement à chaud (P7). | C-1 au rapport de P1 (modifier un composant de `p1-simulation`) ; `bench/macros-expansion` |
| D11 | non | Sans objet : pas d'éditeur en P1 (P8 sépare le processus de jeu). | — |
| D12 | oui | Positions `f64` absolues sans origine mobile ; détection de changement unique, lisible par la réplication ; identité réseau dérivée de l'identité stable ; autorité en données ; ordre déterministe (§3.12, §3.13). | test d'exactitude à 2⁴² unités ; test d'invariance (même empreinte `layout` avec deux tailles de bloc et à 1, 2, 3, 8, 64 participants) ; depuis DEC-136 : `snapshot_restore_roundtrip`, `component_fingerprints_stable`, `world_random_order_independent`, `worlds_share_nothing`, `remote_world_runs_no_authority_only_system`, `remote_world_refuses_foreign_structure` (§12) ; seconde passe : `relation_cleanup_same_any_machine`, `extract_apply_roundtrip`, `cosmetic_never_reaches_predicted`, et le test de CI `prep-ecs-xarch` (arm64, x86-64, WebAssembly) ; revue de `docs/specs/P9-reseau-serveurs-et-production-virtuelle/028-reseau/010-reseau-sommaire-et-validation.md` (P9) contre §3.13 et §3.17 |
| D13 | oui | Aucune I/O dans le monde ; le chargement en masse s'applique sous budget à la frontière, sans couper une entité. | revue ; test de `CreationBatch` : budget respecté par frontière, monde jamais à moitié rempli |
| D14 | oui | Quatre petites crates ; `t3dd_reflect` sans dépendance tierce, `t3dd_ecs` avec une seule (`atomic_refcell`, sans dépendance), deux si la bascule de DEC-114 fait entrer `hecs` (sa chaîne au §10) ; macros linéaires, une seule version de `syn` ; génériques limités (§4). | mesure « socle » de `core.md` ; `bench/macros-expansion` ; C-1 |
| D15 | oui | Aucune réallocation de colonne entière (croissance par bloc), aucun compactage, aucune passe périodique sur les marques ; application en parallèle ; rien ne bloque. | `bench/ecs-structure` publie le pire temps d'une application qui fait grandir une colonne ; test du rebasage (aucune opération sur un bloc non écrit) |
| D16 | oui | Systèmes sur changement (une lecture par type lu, quel que soit le nombre d'archétypes), types, colonnes et blocs sautés, écritures suivies qui ne marquent que ce qui change (la ligne pour les types suivis par ligne, le bloc pour les autres), propagation des seuls arbres modifiés, aucun travail quand rien ne change (§6.5) ; un module éteint n'a ni système ni donnée de travail (§3.2). | `bench/ecs-changement` (0 % modifié : < 1 µs pour 10⁶ entités ; tenu par le témoin du banc préparatoire, 0,77 ns, Q-ECS4) ; C-5 côté CPU ; test « module éteint » de `core.md` §12 ; DEC-136 : un monde qui ne prédit pas ne photographie rien, et un jeu sans les options `rollback` et `replication` ne paie aucune marque pour `predicted` et `replicated` (`rollback_costs_nothing_when_off`, `solo_build_pays_no_net_marks`, §12) ; la photo d'un pas coûte en proportion des lignes prédites changées (`bench/ecs-instantane`) |

Défauts locaux relevés par les specs :

| Défaut de spec | Réponse du design | Vérification |
|----------------|-------------------|--------------|
| `OBJ-F1` graphe de pointeurs et ramasse-miettes | handles, destruction déterministe au point d'application | D1 |
| `OBJ-F2` le ramasse-miettes refait tout | aucune passe sur le monde ; systèmes réactifs | D16 |
| `OBJ-F3` pause du thread de jeu pendant le marquage | aucun marquage | C-6 (P2) |
| `OBJ-F4` verrous globaux uniques | entités en attente locales à chaque voie ; aucun verrou | test : création depuis 8 tâches, handles identiques à 1 et à 8 workers ; revue (aucun `Mutex` dans `t3dd_ecs`) |
| `OBJ-F5` création d'objet lourde | un enregistrement ; aucune recherche de nom, aucun index à tenir sauf pour les identités portées | `bench/ecs-structure` |
| `OBJ-F6` une allocation par objet | lignes dans des blocs partagés | C-2 |
| `OBJ-F7` hiérarchie de scène en pointeurs | liens par handles pour la structure ; table de hiérarchie en ordre de parcours pour la propagation ; données en colonnes | `bench/ecs-hierarchie` ; test de la propagation |
| `OBJ-F8` propagation immédiate et récursive | propagation en un point, par arbres sales ou par niveaux, en parallèle ; seules les lignes réellement changées sont marquées | `bench/ecs-hierarchie` |
| `OBJ-F9` réflexion lourde au runtime | descripteurs statiques ; accès par `match` généré, sans appel virtuel par propriété sur un chemin chaud | `bench/reflect` |
| `OBJ-F10` génération de code avant compilation, coût de démarrage | macros dérivées dans le build normal ; aucun objet par défaut créé au démarrage | test « rien avant `main` » ; `bench/demarrage` de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` |
| `OBJ-F11` références non déclarées invisibles | sans objet : aucune durée de vie ne dépend des références ; une référence périmée se voit à la lecture | test `Stale` |
| `OBJ-F12` destruction conditionnée aux ressources externes | le monde ne retarde rien ; le propriétaire d'une ressource la rend après les frames en vol (Q-3) | revue de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` et `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` |
| `OBJ-F13` tick par composant | systèmes par requête, réactifs | C-5 |
| `OBJ-F14` taille d'objet et d'entrée non maîtrisée | 12 octets de table plus les données ; tout le reste est payé par qui le porte | `prep-ecs` Q-ECS9 : 66,1 octets par entité de trois composants pour le témoin, liste des handles du banc comprise (§6.1) |
| `OBJ-F15` délégués à liste dynamique | événements en files, lecteurs par curseur, aucun appel indirect par abonné | test « événements sans allocation » |
| `OBJ-F16` parallélisme du marquage plafonné | sans objet : aucun marquage | — |
| `OBJ-F17` étapes séquentielles dans la pause | sans objet | — |
| `OBJ-F18` grappes inopérantes | sans objet | — |
| `OBJ-F19` Mass : aucune détection de changement | trois niveaux de marques, systèmes réactifs | `bench/ecs-changement` |
| `OBJ-F20` Mass dépend du modèle objet | aucun modèle objet : fonctions, valeurs, descripteurs statiques | revue |
| `OBJ-F21` changement de composition = recopie complète | commutateurs et magasin par clé pour les états fréquents ; déplacements regroupés et parallèles par magasin pour les autres | `bench/ecs-structure` : basculer 10 % des entités par commutateur, par clé, par archétype |
| `OBJ-F22` commandes différées sérialisées et allouées | ordre fixé sans clé fournie, plan séquentiel, données en parallèle, zéro allocation | test d'invariance (§12) ; C-2 |
| `OBJ-F23` passerelle avec les objets de jeu | une seule représentation ; données dérivées à écrivain unique (EX-20) | revue |
| `OBJ-F24` Mass : pas de hiérarchie, de nom, de défauts | `ParentLink`, `HierarchyLinks`, `Name`, défauts par la réflexion, dans le socle | tests de §3.12 |
| `OBJ-F25` à `OBJ-F37` (document, compositions, identités, annulation, mise en place d'un niveau) | `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` ; ce que le monde fournit pour y répondre : §3.15 | revue de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` |
| `NET-F1` réseau posé sur le modèle objet | modèle de données de la réplication dans le monde dès P1 (§3.13) | revue de P9 |
| `NET-F6` travail refait quand rien ne change | marques de ligne, d'office sur tout type répliqué dans un build qui a l'option `replication` : une ligne non marquée n'est jamais comparée | `bench/ecs-changement` |
| `NET-F13` références d'objets dépendantes de noms | identité réseau dérivée du `StableId` ou attribuée ; aucun chemin de noms | revue de P9 |
| `NET-F15` deux identités à garder synchrones, marquage par propriété | une identité réseau par entité et son index, tenus au point d'application ; marquage par ligne posé par l'accès, pas par le code de jeu | revue de P9 |
| `WLD-F9` recentrage d'origine non intégré | aucune origine mobile | test d'exactitude à 2⁴² |

## 8. Techniques appliquées

| Technique | Niveau | Appliquée ici ? | Comment | Statut sur la machine de mesure |
|-----------|:---:|:---:|---------|------------------------------------|
| `T-CPU-1` SoA, alignement, pas de faux partage | MUST | oui | un tableau par type de composant, en blocs ; blocs alloués séparément ; curseurs partagés en `CacheAligned` (128 octets) ; aucun compteur partagé pendant un parcours | mesurable |
| `T-CPU-2` SIMD sur les boucles chaudes | MUST | oui | les tranches d'un bloc se vectorisent sans contrôle de bornes (constaté sur l'essai et dans le code machine du banc préparatoire, NEON : tranche brute, tranche suivie, pose `f64`, somme par paires niveau par niveau ; relu sur `c07be57` en Rust 1.99.1, pas sur le commit mesuré) ; les lots de `t3dd_math` s'appliquent aux tranches ; positions `f64` en une colonne, les trois colonnes ne gagnant pas 1,3 fois (Q-ECS7) ; `ReduceInOrder` vectorisée, 7 fois plus rapide qu'une somme en suite (Q-ECS11) | mesurable (NEON) ; spécifiée seulement (AVX2) |
| `T-CPU-3` mimalloc, arènas, pools | MUST | oui | blocs de colonnes sur le tas global (mimalloc), vues et tables de travail dans l'arène de tâche, tampons à capacité gardée (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`) | mesurable |
| `T-CPU-4` ordonnanceur conscient de la topologie | MUST | non ici | `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` ; ce design lui donne des plages contiguës de blocs, stables tant que la population ne change pas ; qu'une plage revienne au même worker n'est pas promis sous macOS (§3.5) | adaptée |
| `T-CPU-5` pas de mutex sur le chemin d'une frame | MUST | oui | aucun verrou dans le monde ; emprunts vérifiés sans attente ; aucune opération partagée pour créer une entité | mesurable |
| `T-CPU-6` pas fixe et interpolation | MUST | en partie | placement en un point défini, lignes marquées pour l'extraction ; la boucle et l'interpolation : `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` | mesurable |
| `T-CPU-7` grandes pages | SHOULD | non | aucune grande page pour un programme sur Apple Silicon (`core.md` §6.3) | spécifiée seulement |
| `T-CPU-8` changements d'état ECS différés | SHOULD | **oui, dès la première version** | §3.8 : jamais de changement d'archétype au milieu d'un système, ordre fixé, application parallèle | mesurable |
| `T-LAT-6` aucune allocation système, I/O ni compilation dans une frame | MUST | oui | §6.3, D13 | mesurable |
| `T-PIL-1` registre de commandes unique | MUST | oui (ses commandes) | §9, déclarées par `#[command_set]` | mesurable |
| `T-PIL-2` mode sans fenêtre | MUST | oui | le monde ne dépend d'aucune fenêtre ; `p1-simulation` tourne sans | mesurable |
| `T-PIL-3` test de parité | MUST | oui (ses commandes) | entrent dans le test de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` | mesurable |
| `T-REG-1` registre de réglages unique | MUST | oui (ses réglages) | §9 ; lus sans coût : le monde copie ses réglages dans sa ressource de configuration à leur changement, et les systèmes qui en dépendent sont réveillés par sa version | mesurable |
| `T-REG-3` test de couverture des réglages | MUST | oui (ses réglages) | entrent dans le test de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` | mesurable |
| `T-NET-1` réseau : réplication par intérêt et en écart, prédiction et réconciliation, retour en arrière en option | SHOULD (P9) | préparé (DEC-136) | modèle de données de la réplication (§3.13) ; photo et retour en arrière, composants prédits, empreintes par composant, refus hors de l'autorité (§3.17) | mesurable en P1 pour la photo (`bench/ecs-instantane`) ; le reste en P9 |
| `T-ECS-1` pas de ligne de cache écrite par chaque tâche | SHOULD | **oui** (seconde passe) | version de type lue avant d'être écrite, écrite seulement si elle diffère (§3.6) ; emprunt du magasin pris une fois par nœud, la forme par tâche gardée en repli mesuré (§3.9, L6) | B1 `prep-ecs-contention` mesurable jusqu'à 12 fils ; 64 cœurs et plus conçus sans être mesurés |
| `T-ECS-2` liens entre entités de première classe | MUST | **oui** | magasin de paires hors archétype, index inverse, nettoyage déclaré dans l'ordre du nom stable (§3.18) | B7 `prep-ecs-relations` mesurable |
| `T-ECS-3` opérations en masse par requête | MUST | **oui** | un enregistrement, déplié dans l'ordre de la requête ; chemins par bloc (§3.19) | B2 `prep-ecs-masse` mesurable |
| `T-ECS-4` groupes par clé, parcours d'un seul groupe | MUST | **oui** | `group_key`, une suite de blocs par valeur de clé, `Query::group` (§3.19) | B4 `prep-ecs-groupes` mesurable |
| `T-ECS-5` photo par bloc ou par ligne, part étalonnée | SHOULD | **oui** (option `rollback`) | entrées de bloc au-delà d'une part étalonnée au démarrage ; photo complète (§3.17.2) | B3 `prep-ecs-photo-grain` et `bench/ecs-instantane` mesurables |
| `T-ECS-6` déterminisme d'une architecture à l'autre pour ce qui est prédit ou répliqué | MUST | **oui** | `f64` ordinaire, fonctions de `t3dd_math` seules dans les systèmes `predicted` et `replicated`, refus des appels de la plateforme par la dérivation (§3.21) | B5 `prep-ecs-xarch` : test de CI arm64, x86-64, WebAssembly ; bloquant |
| `T-ECS-7` SIMD par plateforme sans `unsafe` chez nous | SHOULD | **oui**, hors de ce design pour le build | niveau x86-64-v3 livré et choisi au lancement (`docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`) ; ce design n'a ni `target_feature` ni `unsafe` (§3.21) | B6 `prep-ecs-simd` : constat du code machine en CI ; vitesse sur PC « conçue sans être mesurée » |
| `T-ECS-8` passage d'entités d'un monde à un autre | MUST | **oui** | `World::extract` vers un `CreationBatch`, identités conservées, références remplacées ; `entity.move` (§3.19) | test `extract_apply_roundtrip` ; `bench/ecs-structure` |
| `T-ECS-9` pas de bascule vers une bibliothèque avant les trois astuces | SHOULD | **oui** | au second tour de `prep-ecs` : vue préparée par requête (table archétype → bloc résolue une fois par exécution), index d'archétype dense dans l'entrée de la table des entités, table archétype → colonne contiguë par type ; témoin « `hecs` + nos marques » à côté (§12) | B9 `prep-ecs-classique` : sept charges classiques, tableau publié sans seuil |
| `T-ECS-10` réflexion : contrat de forme indépendant de la dérivation | SHOULD | **oui** | seuls les descripteurs sont lus (§3.14) | test `handwritten_desc_passes_reader_tests` |
| `T-PIL-5` texte venu d'un document marqué « non fiable » | MUST | **oui** (ses commandes) | les valeurs lues dans le monde par la réflexion (`entity.get`, `component.get`, `world.resource.get`, `world.event.read`) sont des valeurs réfléchies : tout texte y est marqué `untrusted` par le rédacteur de schémas (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/006-commandes-securite.md` §3.9.4) | tests de schéma de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/006-commandes-securite.md` |
| `T-PIL-8` nombres de 64 bits sur toutes les surfaces | MUST | **oui** (ses commandes) | versions, identités réseau, graines, octets : la règle de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/004-commandes-la-declaration-d-une-commande.md` §3.3.1 (un entier dont la plage dépasse 2⁵³ circule en texte) | `u64_roundtrip_on_all_surfaces` (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`) |
| `T-IO-3` identité d'asset indépendante du chemin | MUST | **oui** (sa part) | `AssetId` (de `t3dd_base`, réexporté), `AssetRef`, `AssetHandle` (§3.3) ; le fichier d'accompagnement et l'index sont à P4 | test de collision et de reconstruction : P4 |
| `T-IA-8` l'IA des PNJ est un système d'autorité | MUST | **oui** (sa part en P1) | aléa par entité, colonnes de largeur fixe photographiables, foule ambiante non prédite déclarée telle (§3.20) | `bench/pnj-photo` (P6d) ; `bench/ecs-instantane` dès P1 |
| `T-CPU-11` handle compact de 32 bits pour les tables chaudes | SHOULD | **non en P1** (sa part) | `EntityHandle` reste de 64 bits ; un handle compact n'entre dans le monde que si `bench/pool` (B6, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`) le justifie, et alors par amendement de ce design | B6 `bench/pool` (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`) |
| `T-CPU-13` option `deterministic`, chemins de calcul figés | MUST | **oui** (sa part) | un système `predicted` ou `replicated` n'appelle que `t3dd_math` ; la dérivation refuse la liste fermée des maths de la plateforme (§3.21, T-ECS-6) | B5 `prep-ecs-xarch` ; test d'identité des maths de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` |
| `T-PHY-2` un pas de physique par image, sous-pas réglables | MUST | **sa part seulement** | une famille de systèmes à `FamilyCadence::SubSteps(n)` (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.16, point 9) : ses nœuds jouent n fois par pas, chacun sur `dt / n`, dans le même ordre ; n est un réglage du module, un sous-pas par défaut, lu à la frontière et relevé quand il change ; les changements de structure des passages s'appliquent une fois, dans l'ordre des passages (§3.9) ; le budget est `frame.family.<famille>.budget_permille` ; les sous-pas par îlot et le solveur sont à P5 | `family_substeps_run_n_times` (`frame-L3`), `substep_writes_seen_by_next_pass`, `substep_structural_changes_apply_in_pass_order` (L6) ; `prep-physique-solveur` (P5) |
| `T-PHY-5` parallélisme par les seules tâches de l'ordonnanceur | MUST | **oui** (sa part) | les systèmes de physique sont des nœuds du graphe comme les autres (§3.9) ; aucun thread à eux ; aucun nombre de cœurs supposé | `prep-physique-scaling` (P5) |
| `T-PHY-6` photo complète du monde physique, empreinte par pas | MUST | **oui** (sa part) | `capture_full` et `restore_full` (§3.17.2) ; empreintes par composant (§3.17.1) comparées en CI par B5 ; corps endormis gratuits par les marques de ligne | `full_photo_*` (L10) ; B5 ; `prep-physique-retour` (P5) |
| `T-ANI-14` deux classes d'état d'animation | MUST | **oui** (sa part) | classe A en colonne `predicted` compacte, temps en entiers, classe B `cosmetic` hors photo, refus au graphe (§3.20) | `cosmetic_never_reaches_predicted` (L6) ; B5 ; `prep-anim-identite` (P6b) |
| `T-ANI-15` budget d'animation lu par la boucle, dégradation par niveaux | MUST | **sa part seulement** | le budget est celui d'une famille, `frame.family.<famille>.budget_permille`, en fraction du pas (à 120 Hz, 1 ms vaut 120 ‰) ; le quota relevé est servi par le curseur de la famille (§3.9) ; les niveaux de dégradation sont à P6b | `family_*` (L6, `frame-L3`) ; `prep-anim-budget` (P6b) |
| `T-FILM-1` temps du cinéma dès P1 | MUST | **oui** (sa part) | genres `rate`, `timecode` et `timecode_format` de la réflexion ; un champ `timecode` dit d'où vient son format (§3.14) | tests du lecteur et de l'écrivain (L1) ; `timecode_field_without_format_refused` (L2) |
| `T-FILM-10` espace colorimétrique déclarable sur chaque couleur | MUST | **oui** (sa part) | `color_space` exigé sur tout champ de couleur, refus à la dérivation (§3.14) ; les opérateurs sont à P2, P3c et P6e | tests de compilation refusée (L2) |
| `T-CAO-4` grandes maquettes, projection partielle | MUST | **oui** (sa part) | le monde ne tient que ce qui est projeté ; positions `f64`, copies `f32` locales à la caméra (§3.20, EX-24) | `prep-grande-maquette` |
| `T-CAO-5` métadonnées libres non projetées | SHOULD | **oui** (sa part) | un composant `keyed` de clés et de valeurs, jamais en colonne dense, projeté à la demande (§3.20) ; le document l'écrit sous `[object.meta]` (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.20) | test de réimport (P4, P11) |
| `T-CAO-9` unités photométriques déclarables | SHOULD | **oui** (sa part) | la liste fermée des unités prend `PhotometricUnit` de `core.md` (§3.14) | la dérivation refuse une unité hors liste (L2) |
| `T-MON-1` clé de cellule entière hiérarchique | MUST | **oui** (le type) | `CellKey` (niveau, x, y, z), 64 bits ou 128 bits par l'option `cell-key-128`, sans conversion implicite, même type que la clé de groupe (§3.22.1) | `prep-monde-cle` ; `cell_key_no_implicit_conversion`, `cell_key_orders_same_any_machine` (L3) |
| `T-MON-5` contenu d'autorité d'une cellule par une origine de lot à lui | MUST | **oui** (l'origine) | `BatchOrigin::Cell { cell, version }` : fonction pure de l'empreinte et de l'écart, entrée datée, coupée par comptes, rejouée sans monter le plancher (§3.22.2) ; le service des cellules est à P6 | `cell_batch_rewound_and_replayed`, `cell_batch_does_not_raise_floor` (L10) ; `prep-monde-activation` (P6) |
| `T-MON-7` identité d'un objet généré | MUST | **oui** | `generated_id` : les quatre mots de `t3dd_math::draw` (graine, empreinte de la cellule, règle, index), défini ici ; le monde la range comme toute identité stable (§3.22.4) | `generated_id_same_any_machine` (L3) ; `prep-monde-genese` (P6) |
| `T-UI-1` arbre d'interface retenu dans le monde | MUST | **oui** (sa part) | lien parent-enfant ordonné (`ordered`), aspects en composants, `changed_rows` pour les abonnements, aucun type d'interface prédit (§3.22.3) ; l'interface est à P3b | `ordered_relation_keeps_sibling_order` (L5), `changed_rows_reads_nothing_when_unchanged` (L4) ; `prep-ui-reactivite` (P3b) |
| `T-EFX-2` une particule n'est pas une entité ; un effet en est une | MUST | **oui** (sa part) | composant d'effet (type, graine, pas de naissance), âge déduit, événement de présentation daté à clé stable (§3.22.5) ; les particules sont à P6b | `presentation_event_same_key_after_resim` (L10) |
| `T-EFX-25` effets déterministes par graine | MUST | **sa part** | la graine d'un effet et celle de ses enfants passent par la fonction du socle ; aucun tirage d'effet dans le monde (§3.22.5) | `prep-effets-determinisme` (P6b) |
| `T-JEU-3` frontière stable entre moteur et jeu | MUST | **sa part** | les types se désignent par nom stable, signature de réflexion et empreinte de forme (§3.4, §3.14) ; jamais de générique entre crates | test de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` (empreinte de chargement) |
| `T-JEU-4` un type qui traverse un rechargement est désigné par son nom stable | MUST | **oui** | regel par nom stable, colonnes changées de clé sans bouger (§3.22.6) | `reload_same_layout_loses_no_entity` (L6) |
| `T-JEU-5` disposition changée : champs `saved` en mémoire, même pas de migration ; photo de rechargement par blocs | MUST | **oui** (sa part) | sérialisation en mémoire des champs `saved`, migration de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`, photo complète sous l'option `full-photo` sans `rollback`, sa durée comparée à `frame.reload.snapshot_max_permille`, en millièmes du pas (§3.22.6) | `prep-etat-recharge` (P7) ; `bench/ecs-instantane` |
| `T-JEU-6` échange du code entre deux pas | MUST | **sa part** | le gel est recommençable ; l'échange et son plafond sont à `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` et P7 | tests de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` et P7 |
| `T-EDI-5` inspecteur par réflexion, édition de plusieurs objets | MUST | **sa part** | attributs `editor(multi_edit, order, group, category)`, `multi_edit = false` d'office pour les identités et les liens ; l'inspecteur est à P3b (§3.22.7) | `editor_attributes_in_descriptor` (L2) ; `prep-editeur-inspecteur-multi` (P3b) |
| `T-WEB-3` le fil d'exécution est un fournisseur ; zéro fil de travail (les deux chemins de DEC-215) | MUST | **sa part** | le monde est le même à zéro worker (§3.22.8) ; au chemin 1, le module de jeu de Trillion3D n'a jamais besoin d'un fil | `same_world_zero_workers` (L5) |
| `T-WEB-6` budget mémoire par classe d'appareil, arènes réutilisées, plafond de 4 Gio en wasm32 (les deux chemins) | MUST | **sa part** | réserves comptées dans `memory.budget_bytes`, `World::trim` qui lit `memory.returns_to_system` (§3.22.8) ; au chemin 1, la mémoire du module de jeu suit le même budget | `trim_keeps_reserve_when_memory_never_shrinks` (L3) ; `prep-web-memory` (P8b) |
| `T-NON-30` monde : origine mobile, tout générer à l'exécution, cellule qui monte le plancher, générateur de bibliothèque | NON (à ne pas faire) | **tenu** | positions `f64` absolues ; origine `Cell` qui ne monte pas le plancher (§3.22.2) ; `t3dd_math::draw` seul (§3.22.4) | `cell_batch_does_not_raise_floor` (L10), `generated_id_same_any_machine` (L3) |
| `T-NON-44` code de jeu : `TypeId` comme identité qui traverse un rechargement ; second chemin de migration | NON (à ne pas faire) | **tenu** | regel par nom stable ; un seul pas de migration, celui de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` (§3.22.6) | `reload_same_layout_loses_no_entity` (L6) |
| `T-NON-62` export web : un design fondé sur Memory64 | NON (à ne pas faire) | **tenu** | aucune structure du monde ne suppose plus de 4 Gio adressables en wasm32 ; les index de 32 bits (rangs de bloc, paires) tiennent (§3.22.8) | relecture |

Aucune technique MUST du chantier n'est en écart du fait de ce design ; T-CPU-4 et T-CPU-6
sont portées par leurs designs.

### État de l'art

Recherches du 2026-11-17.

| Technique récente | Source et date | Gain attendu ici | Retenue ? | Mesure qui le justifie ou banc qui le montrera |
|-------------------|----------------|------------------|:---:|---------------------------------------------------|
| Marque de changement par colonne en plus de la marque par ligne (« summary tick », `bevy_ecs` 0.20, octobre 2026 : 132 fois plus rapide sur une extraction de maillages selon l'annonce) | https://bevy.org/news/bevy-0-20/ ; source `bevy_ecs` 0.20.1 (`change_detection/params.rs`) | sauter une colonne entière inchangée | **oui, et au-delà** : trois niveaux (colonne, bloc, ligne), sans passe périodique de rebouclage (`bevy_ecs` en garde une, `check_change_ticks`) | `prep-ecs` Q-ECS4, mesuré : à 0 % de lignes changées, 0,77 ns par passe pour 10⁶ entités, net de l'écrivain vide (bloc chronométré, écrivain vide compris : 4,5 ns pour nous, 6,3 pour le résumé de `bevy_ecs`) ; à 1 %, 1,11 fois le résumé de `bevy_ecs`, dans le bruit ; `bench/ecs-changement` |
| Composants qui ne fragmentent pas les archétypes, stockage épars au choix du composant, enfants ordonnés (Flecs 4.1 et 4.2, novembre 2026) | https://github.com/SanderMertens/flecs/releases/latest ; https://sourceforge.net/projects/flecs.mirror/files/v4.1.0 | ajouts et retraits fréquents sans déplacement | **oui** : magasin par clé au choix du composant (§3.5) ; ordre des enfants par liens chaînés | `bench/ecs-structure` |
| Composants activables (un bit par entité, pas de changement de structure ; Unity Entities 1.x) | https://docs.unity3d.com/Packages/com.unity.entities@1.3/manual/components-enableable-intro.html | EX-16 : un état fréquent coûte un bit | **oui** : commutateurs, avec en plus le saut des blocs où aucune ligne n'est allumée | `bench/ecs-structure` |
| Marque de changement par bloc posée à toute prise en écriture (Unity Entities : « la version change même si la donnée ne change pas ») | https://docs.unity3d.com/Packages/com.unity.entities@1.0/api/Unity.Entities.ArchetypeChunk.DidChange.html | — | **dépassée** : la marque par tranche ne se pose que si l'on choisit l'écriture par tranche ; l'écriture ligne par ligne ne marque que ce qui est écrit | test « lecture à travers `TrackedMut` ne marque rien » |
| Ordre déterministe des commandes différées enregistrées en parallèle, par une clé de tri que l'auteur fournit (Unity, `ParallelWriter`, clé conseillée : rang du bloc dans la requête ; rejeu sur un seul thread) | https://docs.unity3d.com/Packages/com.unity.entities@1.3/manual/systems-entity-command-buffer-playback.html | rejeu, réseau | **dépassée** : la clé est posée par le monde (rang du système, rang de bloc, ligne dans le bloc, rang pour la ligne), lue dans l'ordre des blocs sans tri, et l'ordre qu'elle donne ne dépend ni de la taille des blocs ni du découpage ; l'auteur n'a rien à fournir ; application des données en parallèle par magasin | test d'invariance (§12) |
| Ordre faible entre systèmes, mélange aléatoire de l'ordre des systèmes en conflit pour trouver les dépendances cachées (`bevy_ecs` 0.20) | https://bevy.org/news/bevy-0-20/ | trouver un ordre implicite | **oui** : `task.test.shuffle_seed` de `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` mélange l'ordre des nœuds prêts et des lots ; le test d'invariance le joue sur dix graines (§12) | — |
| Conversion d'un objet de trait vers `dyn Any` (« trait upcasting ») et emprunts mutables disjoints dans une tranche (`get_disjoint_mut`), stables depuis Rust 1.86 | https://blog.rust-lang.org/2025/04/03/Rust-1.86.0/ | stockage typé et déplacements entre colonnes **sans `unsafe`** | **oui** : c'est ce qui rend le magasin par type écrivable en Rust sûr | essai compilé (§10) |
| ECS sans `unsafe` publiés (`secs` 0.1.0 : ensembles épars et cellules à emprunt dynamique, un seul thread) | https://github.com/wick3dr0se/secs ; source `secs` 0.1.0 | — | **non** : ni archétypes, ni parallélisme ; ce design obtient les deux par le partage statique par étape | §10 |
| Réflexion par descripteurs constants (`facet` 0.46, dérivation sur `unsynn`) | https://github.com/facet-rs/facet | description statique, nombreux formats | **non** comme dépendance (accès par pointeurs typés effacés, version 0.x qui change souvent, « buyer beware » sur sa page) ; **retenue comme idée** : nos descripteurs sont statiques aussi | `prep-ecs` Q-ECS8, mesuré : 12,2 ms par type en incrémental, 1,1 fois `serde`, sans `syn` (§6.6) |
| Entités créées par un tampon différé : provisoires, remplacées par leur vrai handle à l'application (Unity Entities) | https://docs.unity3d.com/Packages/com.unity.entities@1.3/manual/systems-entity-command-buffer-playback.html | handles indépendants des threads | **oui** : `PendingEntity`, remplacée dans l'ordre d'application, références remappées par la réflexion (§3.3) | test d'invariance |
| Propagation des transformations qui saute les arbres immobiles, désactivée au-delà d'une part d'entités en mouvement (30 %, `bevy_transform` 0.18 ; réglable, activée par défaut en 0.19) | https://docs.rs/crate/bevy_transform/latest/source/src/systems.rs | ne pas payer les arbres immobiles, ni le suivi quand tout bouge | **oui, en deux formes** : arbres sales en ordre de parcours, ou niveaux en parcours des lignes, au seuil mesuré (§3.12) | `bench/ecs-hierarchie` |
| Transformation globale affine (cisaillement gardé) : `GlobalTransform` sur `Affine3A` (Bevy 0.20.1) ; matrice 4 × 4 et `PostTransformMatrix` pour l'échelle non uniforme (Unity Entities) | https://docs.rs/bevy_transform/latest/bevy_transform/components/struct.GlobalTransform.html ; https://docs.unity3d.com/Packages/com.unity.entities@1.3/manual/transforms-concepts.html | une image juste sous un parent étiré | **oui** : `GlobalPlacement` affine, position en `f64` (§3.12) | test : enfant tourné sous un parent d'échelle (2, 1, 1), comparé au produit des matrices |
| Diagnostics de compilation personnalisés (`#[diagnostic::on_unimplemented]`, stable depuis Rust 1.78) | https://doc.rust-lang.org/reference/attributes/diagnostics.html | des erreurs lisibles pour l'auteur d'un jeu | **oui** (§3.9, essai C) | test de compilation qui doit échouer, message vérifié |
| Formats `serde` pilotés par une réflexion, sans dérivation (`DeserializeSeed`) | https://docs.rs/serde/latest/serde/de/trait.DeserializeSeed.html | une seule dérivation, lecteurs éprouvés | **oui**, proposé (§3.14, essai D) | `bench/reflect` |
| `syn` 3 (2026), partagé par `serde_derive`, `rkyv_derive`, `clap_derive` | registre public, versions lues le 2026-11-17 | aucune bibliothèque d'analyse de plus | **oui** | §6.6 |
| Retour en arrière par trois demandes du moteur au jeu : sauver l'état, charger l'état, avancer d'un pas ; le jeu choisit comment sauver (GGRS 0.13, successeur « Fortress Rollback ») | https://docs.rs/ggrs/0.13.0/ggrs/enum.GgrsRequest.html (lu le 2026-11-18) ; étude `docs/specs/P9-reseau-serveurs-et-production-virtuelle/028-reseau/002-etudes-etude-multijoueur.md` | sauver et revenir d'un pas | **dépassé** : le monde sait seul photographier ce qui a changé, par ses marques de ligne, sans que le jeu écrive de sauvegarde ; un pas est le graphe du pas, rejouable (§3.17, `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.15) | `bench/ecs-instantane` |
| Copie de la frame d'état entière, avec un mode « diff » qui ne copie que les blocs changés ; prédiction coupée : les entités hors d'une zone ne sont pas simulées dans les frames prédites (Photon Quantum 3) | https://doc-api.photonengine.com/en/quantum/current/class_photon_1_1_deterministic_1_1_deterministic_frame.html ; https://doc.photonengine.com/quantum/v3/video-tutorials/prediction-culling (lus le 2026-11-18) | ne payer que ce qui change ; ne rejouer que ce qui compte | **oui, et au-delà** : photo à la ligne, pas au bloc, seulement pour les types `predicted` ; resimulation limitée aux entités `Predicted` (§3.17) | `bench/ecs-instantane` ; `bench/resimulation` (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`) |
| Mode de prédiction choisi par objet, passage d'« interpolé » à « prédit » en marche, prédiction réservée à ce que le client touche (Unity Netcode for Entities 1.x, « prediction switching ») | https://docs.unity3d.com/Packages/com.unity.netcode@1.5/manual/prediction-switching.html (lu le 2026-11-18) | coût de resimulation borné | **oui** : drapeau `predicted` par type et commutateur `Predicted` par entité, basculé sans déplacement | `bench/resimulation` |
| Générateurs aléatoires à compteur (Philox) : sans état, parallèles, une valeur par (clé, compteur) | Salmon, Moraes, Dror, Shaw, « Parallel Random Numbers: As Easy as 1, 2, 3 », SC11 ; https://www.thesalmons.org/john/random123/ (lu le 2026-11-18) | un aléa qui ne dépend ni des workers ni de l'ordre, rejoué tel quel | **oui** : `Random` (§3.17) | `world_random_order_independent` |
| Relations de première classe : paires, `DontFragment`, enfants ordonnés (Flecs 4.1 et 4.2) ; `ChildOf` et `Children` en relations à liste inverse tenue par des crochets (Bevy depuis 0.16) | https://github.com/SanderMertens/flecs/releases/latest ; https://doc.qu1x.dev/bevy_trackball/src/bevy_ecs/relationship/mod.rs.html (lus par `etude-p1-ecs.md` §2.6, le 2026-11-18) | index inverse et nettoyage sans code par module | **oui, et au-delà** : nettoyage au point d'application dans un ordre qui ne dépend ni des threads ni des modules présents (§3.18) | B7 `prep-ecs-relations` |
| Opérations par requête au niveau du bloc (Unity Entities) ; `despawn_all` de Bevy 0.20 (1,3 à 1,7 fois sur un Ryzen 9 9950X3D, selon l'annonce) | https://bevy.org/news/bevy-0-20/ (lu par l'étude) | vagues de 10⁵ entités sans un coût par entité | **oui** (§3.19) | B2 `prep-ecs-masse` |
| Groupement de requêtes par clé et itération d'un groupe (Flecs `group_by`, `cascade`) | Flecs, `Queries.md` (lu par l'étude) | cellules, profondeur, classes de détail parcourues sans filtre | **oui** (§3.19) | B4 `prep-ecs-groupes` |
| Copie complète de la frame par défaut, mode « diff » par blocs (Photon Quantum, page « Frames ») | https://doc.photonengine.com/quantum/current/manual/frames (lu par l'étude) | quand presque tout change, copier le bloc est plus régulier | **oui, combiné** : ligne ou bloc par une part étalonnée, et photo complète en ancrage (§3.17.2) | B3 `prep-ecs-photo-grain` |
| Réflexion à la compilation du langage : objectif de projet « réflexion et `comptime` », accepté 2026 à 2028, expérimental | https://rust-lang.github.io/goals/2026/reflection-and-comptime.html ; https://blog.rust-lang.org/2026/05/18/project-goals-2026-04/ (lus par l'étude) | remplacer un jour la dérivation sans toucher aux cinq consommateurs | **préparé** : contrat de données (§3.14) | `handwritten_desc_passes_reader_tests` |
| Cellules entières plus décalage `f32` (`big_space` pour Bevy) | https://github.com/aevyrie/big_space (README, lu par l'étude ; version non vérifiée) | une autre forme des positions, à comparer en vitesse | **non** comme forme ; **comparée** : `prep-ecs-positions` (B8) mesure `f64` en une colonne, trois colonnes, et cellule `i64` plus décalage `f32` | B8 `prep-ecs-positions` |

### Notions tirées de Trillion3D

Sans objet : `docs/regles/11-trillion3d.md` n'attache aucune étude à ce design, et aucune
étude ne décrit le stockage des entités du moteur web. La correspondance entre nos composants
et les objets du document de niveau de Trillion3D appartient à l'export web (P8b).

### Export web

DEC-215 : deux chemins. **Chemin 1**, le principal : le projet passe par Trillion3D, et seule la
logique de jeu Rust, monde compris, est compilée en WebAssembly. **Chemin 2**, plus tard (P8b,
`export-web-webgpu.md`) : notre moteur entier tourne dans le navigateur avec WebGPU.

| Fonction du système | Chemin 1 : Trillion3D, logique de jeu en WebAssembly | Chemin 2 : notre moteur avec WebGPU (P8b) |
|---------------------|------------------------------------------------------|-------------------------------------------|
| le monde (DEC-041) | **gardé** dans le module de jeu : le même code, en Rust sûr ; sans fil de travail, l'ordonnanceur exécute les tâches l'une après l'autre ; l'ordre d'application ne dépend pas des fils (§3.8), donc le résultat est le même (`same_world_zero_workers`, §3.22.8) | **gardé** : zéro fil ou une réserve de Workers ; même invariance |
| mémoire (T-WEB-6) | la mémoire du module de jeu suit le budget par classe d'appareil (`memory.budget_bytes`) ; réserves gardées, la mémoire WebAssembly ne rétrécit pas (§3.22.8) ; aucune structure ne suppose Memory64 (T-NON-62) | idem |
| positions `f64` | gardées dans la logique de jeu ; le rendu de Trillion3D reçoit des positions relatives ; ce que son document de niveau sait porter est à `docs/specs/P8-editeur-complet-export-web-et-ia/374-export-web/003-export-web-sommaire-et-validation.md` (avertissement si une position sort de sa plage) | gardées ; la réduction vers `f32` relative à la caméra est celle de `t3dd_math`, comme en natif |
| réflexion, niveau « exécution » | gardée | gardée |
| réflexion, niveau « textes » | perdue dans le jeu exporté (l'éditeur web a ses libellés) | perdue dans un jeu livré, comme en natif |
| parcours parallèle | réduit : un seul fil | réduit à la réserve de Workers que la page permet |
| commandes `entity.*`, `component.*`, `world.*`, `system.*` | selon ce que `docs/specs/P8-editeur-complet-export-web-et-ia/374-export-web/003-export-web-sommaire-et-validation.md` garde du pilotage dans la page | par le pont de l'hôte (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/009-commandes-troisieme-passe-interface-grand.md` §3.18.8) |
| photo et retour en arrière, composants prédits (DEC-136) | perdus : ni l'option `rollback` ni piste qui prédit ; `predicted` reste une donnée sans effet ; le multijoueur du moteur web est à `docs/specs/P8-editeur-complet-export-web-et-ia/374-export-web/003-export-web-sommaire-et-validation.md` | à décider par `export-web-webgpu.md` (P8b) ; rien en P1 |

## 9. Surface de commande
[013-surface-de-commande.md](013-surface-de-commande.md)
### Réglages
[013-surface-de-commande.md](013-surface-de-commande.md)
### Dans l'éditeur
[013-surface-de-commande.md](013-surface-de-commande.md)
## 10. Stack et dépendances

### Les trois critères de DEC-102 : notre ECS, ou une bibliothèque
[014-choix-de-pile-et-dependances.md](014-choix-de-pile-et-dependances.md)
### Les trois critères pour la réflexion
[014-choix-de-pile-et-dependances.md](014-choix-de-pile-et-dependances.md)
### Les trois critères pour l'analyse des macros
[014-choix-de-pile-et-dependances.md](014-choix-de-pile-et-dependances.md)
### Licences, sur toute la chaîne
[014-choix-de-pile-et-dependances.md](014-choix-de-pile-et-dependances.md)

Lignes de tableau citant une dépendance, copiées ici pour les contrôles (le texte intact est dans la partie ci-dessus) :

| `syn` (macros seulement) | 3.0.10 | `default-features = false`, `derive`, `full` (nécessaire pour que `#[system]` analyse une fonction entière, `ItemFn`), `parsing`, `printing`, `proc-macro`, `clone-impls` ; `full` n'active aucune dépendance de plus (page des options de `syn` 3.0.10, https://docs.rs/crate/syn/latest/features, lue le 2026-11-17), la chaîne de licences est donc inchangée | MIT OR Apache-2.0 | `proc-macro2` 1.0.107 (MIT OR Apache-2.0), `quote` 1.0.47 (idem), `unicode-ident` 1.0.27 ((MIT OR Apache-2.0) AND Unicode-3.0) : liste blanche | admise |
| `quote` | 1.0.47 | défaut | MIT OR Apache-2.0 | `proc-macro2` | admise |
| `proc-macro2` | 1.0.107 | défaut | MIT OR Apache-2.0 | `unicode-ident` | admise |
| `atomic_refcell` (`t3dd_ecs`, forme B) | 0.1.14 | défaut | Apache-2.0 OR MIT | aucune | admise ; proposée par `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, qui la pèse sur les trois critères de DEC-102 (son §10) |
| `serde` (`t3dd_reflect`, feature `serde`, sans dérivation) | 1.0.229 | `default-features = false`, `std` | MIT OR Apache-2.0 | `serde_core` 1.0.229 (idem) | admise ; déjà dans la stack (`04-stack-imposee.md`) |

### Frontières non Rust
[014-choix-de-pile-et-dependances.md](014-choix-de-pile-et-dependances.md)

Lignes de tableau citant une dépendance, copiées ici pour les contrôles (le texte intact est dans la partie ci-dessus) :

| **essai D** : `Serialize` et `DeserializeSeed` écrits une fois pour une valeur réfléchie, sans dérivation `serde` ; aller-retour par `serde_json` | **compile et tourne** ; aller-retour exact ; valeur hors bornes et champ inconnu refusés avec le nom du champ |

## 11. Alternatives rejetées

| Alternative | Pourquoi elle était envisageable | Pourquoi elle est rejetée |
|-------------|----------------------------------|---------------------------|
| `bevy_ecs` comme stockage, derrière nos types | la plus complète des bibliothèques Rust ; marques par ligne et par colonne | son parallélisme passe par ses propres threads ou par `UnsafeWorldCell` chez nous ; colonnes réallouées ; passe périodique de rebouclage ; interface qui change à chaque version 0.x ; implémentations sur n-uplets coûteuses à compiler (§10) ; même pour le seul stockage (DEC-114), son accès concurrent demanderait `unsafe` chez nous |
| `hecs` comme stockage | petit, stable, requêtes concurrentes sur `&World` | conflits détectés à l'exécution (panique en jeu) ; pas de blocs, pas de détection de changement, pas d'ordre fixé des changements différés ; ce qui manque est le cœur de ce design (§10). **Rejetée comme ECS entier.** Pour le seul stockage, elle n'est plus rejetée : la mesure (Q-ECS1) met notre témoin hors du seuil de DEC-114, et `hecs` est la candidate que prend la bascule, si notre témoin reste hors du seuil après le tour d'optimisation et la seconde mesure décidés par le mainteneur (question 6, DEC-128 ; §10, §13) |
| Flecs par sa liaison Rust | le plus riche (relations, stockage épars, enfants ordonnés) | bibliothèque C (script de build, chaîne C pour WebAssembly), liaison Rust jeune (0.2.2, dernière publication en 2025) ; écart à « tout en Rust » sans chiffre qui le justifie |
| Tables par archétype (une table, toutes ses colonnes) écrites chez nous | la forme la plus répandue ; un accès de moins par handle | deux systèmes qui écrivent deux colonnes d'une même table demandent des emprunts dynamiques par colonne : `unsafe` ou verrou (§3.5) |
| Emprunts dynamiques par colonne avec verrous de la bibliothèque standard (`RwLock` par colonne) | Rust sûr, forme connue | un verrou par colonne et par système sur le chemin d'une frame (interdit, `07-conventions-rust.md`) ; conflit découvert pendant le jeu au lieu de la construction du graphe |
| Ensembles épars seulement (pas d'archétypes) | ajouts et retraits en O(1) | parcours d'une requête à plusieurs types par recherche dans chaque ensemble : pas linéaire en mémoire (EX-5) ; gardés comme option par composant (§3.5) |
| `shipyard` 0.11.5 (2026-07-10, MIT OR Apache-2.0 : https://docs.rs/crate/shipyard/latest), la bibliothèque publiée la plus proche de la forme retenue : stockage par type de composant, emprunts vérifiés à l'exécution, « workloads » parallèles (option `parallel`) | un stockage par type et un ordonnancement de systèmes déjà écrits | ses magasins sont des **ensembles épars** (la structure d'EnTT) et non des blocs d'archétypes : une requête à plusieurs types parcourt un ensemble et cherche dans les autres (ou demande des groupes déclarés d'avance), pas un parcours linéaire en mémoire (EX-5) ; son parallélisme passe par son propre ordonnanceur de « workloads », pas par celui de `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` ; et elle n'a ni versions de type, ni ordre fixé des changements différés indépendant de la machine, ni réflexion unique. Écartée sur le premier critère de DEC-102 (ce qu'elle sait faire), sans banc : l'écart de forme (ensembles épars contre blocs d'archétypes) se lit dans sa documentation |
| Marques de changement par bloc seulement, posées à toute prise en écriture | une écriture par bloc | la réplication et la scène ont besoin de la ligne : les types répliqués, spatiaux et `authored` la gardent d'office (§3.6) ; une lecture qui ne change rien ne doit rien marquer (§8, Unity). Le suivi par bloc **sans** cette dernière règle — marque posée seulement si une ligne change — est, lui, le défaut des autres types depuis Q-ECS3 |
| Marques de ligne pour tout type, par défaut (`ecs.change.default_tracking = rows`, le défaut des passes précédentes) | chaque lecteur aval voit la ligne, sans rien déclarer | mesuré (Q-ECS3, partie 2) : l'écriture ligne par ligne coûte 3,11 fois l'écriture sans marques à 10 % de lignes changées, au-delà du bruit, et la tranche suivie 1,20 à 1,25 fois ; la condition de la question 3 du mainteneur (sous 10 %) n'est pas tenue. Retenu : marques de bloc par défaut, marques de ligne d'office sur les types répliqués, spatiaux et `authored`, et sur déclaration (§3.6) |
| Positions `f64` en trois colonnes séparées (disposition « champs séparés ») | une boucle par coordonnée, vectorisée en entier | mesuré (Q-ECS7) : à 1 048 576 positions, 1,10, 1,16 et 0,98 fois la colonne unique sur les trois boucles, tout dans le bruit ; à 65 536, 1,31 fois sur la distance, au-delà du bruit. **Écartée pour l'instant, à remesurer** (DEC-130 : le seuil de 1,3 fois de la demande disparaît ; si chaque disposition gagne sur une boucle, la dérivation offrira les deux, §3.5) |
| Somme par paires écrite par moitiés récursives | l'écriture directe de l'arbre | mesuré (Q-ECS11) : 5,0 ns par ligne, 5,4 à 5,6 fois la somme en suite, quand l'écriture niveau par niveau, au même résultat au bit près, en coûte 0,13 à 0,15 fois |
| Blocs distribués un à un aux workers (tourniquet) | voisins du cache répartis | mesuré (Q-ECS6) : 0,87 à 1,15 fois les plages contiguës, dans le bruit partout ; les plages contiguës de `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` restent, option en place (DEC-130 : l'entrelacement serait pris dès qu'il gagne au-delà du bruit, sans le seuil de 5 % de la demande) |
| Marques de ligne sur 32 bits et passe périodique de rebouclage | forme simple | coût proportionnel au monde, à intervalle (D15, D16) ; le rebasage par bloc le supprime (§3.6) |
| Marques de ligne sur 64 bits | aucun rebouclage | 4 octets de plus par ligne et par composant marqué, pour un cas que le rebasage traite sans perte |
| Versions tirées d'un compteur atomique ou de l'horloge | aucune coordination avec le graphe | dépend de l'ordre des threads : rejeu et réseau non reproductibles |
| Ordre d'application par type d'opération (création, ajout, …, destruction) | une forme connue | change l'ordre que l'auteur a écrit (ajouter puis retirer devient retirer puis ajouter) |
| Clé de tri des changements différés fournie par l'auteur | la référence la plus récente le fait | une erreur de clé rend le monde non reproductible sans que rien le dise ; le monde connaît déjà le rang du bloc |
| Rappels synchrones à la création, à l'ajout, au retrait (« observateurs » appelés pendant l'application) | réaction immédiate | état partiel visible pendant l'application, ordre caché, application impossible à paralléliser ; les réactions sont des systèmes (§3.6) |
| Regroupement des blocs par valeur partagée | données communes sans copie | fragmentation et compactage (CL-19, `OBJ-F21`) ; une ressource et un handle suffisent (Q-10) |
| Compactage budgété à chaque frame | rend la mémoire des blocs à moitié vides | inutile : le retrait par échange garde chaque archétype dense (§3.5) |
| Positions relatives à une origine locale avec un décalage en `f64` | positions `f32` compactes, vectorisables | une origine à déplacer, donc une réécriture de toutes les positions (`WLD-F9`) et une conversion pour le réseau ; les boucles `f32` se font sur les copies relatives à la caméra (§3.12) |
| Placement précédent gardé dans le monde pour l'interpolation | interpolation sans état chez l'extraction | 56 octets par entité, pour toutes ; l'extraction, qui ne lit que ce qui bouge, le garde mieux (§3.12) |
| Réserver le handle d'une entité créée par une opération atomique | utilisable tout de suite, comme un vrai handle | l'index obtenu suit l'ordre des threads : le monde change avec le nombre de workers (§3.3, §3.8) ; remplacée par les entités en attente |
| Clé d'ordre des changements différés par rang de lot ou de worker | plus simple à poser | le découpage en lots et qui prend quel lot suivent la machine et le hasard du vol (§3.8). Le rang de **bloc**, lui, est retenu : l'ordre qu'il donne est celui des archétypes et des lignes, quelle que soit la taille des blocs |
| Une somme de flottants « bloc par bloc, puis les blocs dans l'ordre » | la forme directe de la sortie rangée par bloc | son résultat change avec la taille des blocs, qui suit la machine (DEC-105) ; l'arbre par paires alignées sur les rangs de ligne donne le même résultat à toute taille (§3.8). Mesuré (Q-ECS11) : la somme en suite change bien entre 16 et 256 Kio (écart relatif de 2,0·10⁻⁷ à 1 000 000 de lignes, 1,1·10⁻⁶ à 4 000 000), et elle est 7 fois plus lente que l'arbre écrit niveau par niveau, qu'aucun calcul ne gagne à garder |
| Des paquets de taille fixe pour les réductions (`REDUCTION_ROWS`, première écriture de la seconde passe) | indépendants du bloc | un paquet peut chevaucher deux blocs traités par deux lots ; il faudrait une passe de raccord, et une constante de format de plus ; l'arbre aligné n'a ni l'un ni l'autre |
| Écriture par tranche qui marque tout le bloc, par défaut | une écriture par bloc | rend « changé » tout bloc où une ligne bouge : la propagation, l'extraction et la réplication paieraient pour les immobiles (§3.6) |
| Décider qu'un système tourne en lisant une version par colonne | un niveau de moins | coût proportionnel au nombre d'archétypes à chaque pas, même immobile (§3.6) |
| Propagation qui suit les listes chaînées d'enfants | aucune table de plus | cinq à six accès dépendants par nœud ; une foule attachée paie au pire prix (§3.12) |
| Placement global en position, rotation, échelle | 16 octets de moins, interpolation directe | ne sait pas porter le cisaillement d'un enfant tourné sous un parent étiré : une image fausse (§3.12) |
| Refuser une échelle non uniforme sur un parent | garde la forme position, rotation, échelle | interdit à l'auteur un cas courant (un objet étiré qui porte des enfants) |
| Lire la signature d'un système comme du texte dans la macro | aucun trait générique | un alias de type, une fonction auxiliaire ou un regroupement de paramètres ne marchent plus ; erreurs illisibles (§3.9) |
| Tampons différés dans l'état du nœud du système | plus local | les nœuds d'application et la barrière de frontière ne peuvent pas les atteindre (un nœud ne voit pas l'état d'un autre, §3.9) |
| Faire découper les plages par le monde | le monde connaît ses blocs | deux découpages dans le moteur (celui de l'ordonnanceur, celui du monde), deux réglages pour la même chose (point A5, §3.7) |
| les enfants en `Vec<EntityHandle>` par parent | parcours direct des enfants | une allocation par parent ; liens chaînés par handles à la place |
| Réflexion `bevy_reflect` ou `facet` | existe, éprouvée pour la première | §10 : ni versions de type, ni réplication, ni genres ; registre au démarrage ou interface qui change souvent |
| `serde` comme seule description | universel | pas de documentation, de bornes ni d'unités des champs ; il faudrait une seconde dérivation (`schemars`) pour les schémas : deux sources (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/004-commandes-la-declaration-d-une-commande.md` §3.3.1) |
| Analyse des macros par `unsynn` ou `venial` | dérivations plus rapides à compiler annoncées | `syn` 3 est déjà dans l'arbre : une bibliothèque de plus au lieu d'une de moins (§10) |
| Macros déclaratives (`macro_rules!`) au lieu de macros procédurales | aucun coût de compilation de la macro | diagnostics pauvres, pas d'analyse des attributs complexes (bornes, motifs), expansion lente sur de gros types |
| Implémentations génériques sur des n-uplets de paramètres de système | ergonomie connue (fonction quelconque = système) | coût de compilation combinatoire (D14) ; la macro `#[system]` génère du code concret |
| Photo du monde par copie complète de toutes les colonnes à chaque pas (DEC-136) | la plus simple, sans marques | O(taille du monde) par pas : inacceptable à 120 pas par seconde sur un grand monde ; l'ombre ne paie que les lignes prédites changées (§3.17) |
| Journal d'annulation écrit par chaque écriture (ancienne valeur poussée à l'écriture) | O(modifications), exact | un coût sur le chemin chaud de tout système qui écrit un type prédit, même quand rien ne sera défait ; l'ombre lit les marques après coup, sans toucher aux écritures |
| Rendre transactionnelles toutes les écritures de tous les composants (un pas « tout ou rien » au sens complet) | une faute ne laisserait jamais un monde à moitié écrit | une ombre du monde entier, payée par le solo et par le serveur, contraire à « ne payer que ce qu'on utilise » (D16) ; la structure et les commandes sont déjà entières, et un monde qui prédit revient à un pas exact (§3.17) |
| Garder les handles des entités créées puis défaites, pour que la resimulation retrouve les mêmes | les mêmes handles avant et après une correction | un handle gardé hors du monde pourrait désigner, après la correction, une autre entité créée au même index : EX-13 serait perdu ; la génération qui avance est sûre, et P9 apparie par identité, pas par handle |
| Un générateur aléatoire à état, un par monde ou par système | familier | le résultat dépend de l'ordre des tirages, donc du nombre de workers et des lots ; rejoué en resimulation, il faudrait aussi le photographier ; la fonction à compteur n'a pas d'état (§3.17) |
| Prédire tous les composants d'un client, sans drapeau | rien à déclarer | une resimulation rejouerait le monde entier : 24 pas d'un monde de 2 ms coûtent 48 ms, hors d'une image ; l'étude et Unity limitent la prédiction à ce que le client touche |

## 12. Plan de tests et de mesures
[015-plan-de-tests-et-de-mesures.md](015-plan-de-tests-et-de-mesures.md)
### Résultats de `prep-ecs`, et les décisions qu'ils donnent
[015-plan-de-tests-et-de-mesures.md](015-plan-de-tests-et-de-mesures.md)
### Tests et bancs de la troisième passe
[015-plan-de-tests-et-de-mesures.md](015-plan-de-tests-et-de-mesures.md)
### Questions ouvertes des fiches de bancs : réponses (seconde passe)
[015-plan-de-tests-et-de-mesures.md](015-plan-de-tests-et-de-mesures.md)
### Questions ouvertes de la fiche de `prep-monde-cle` : réponses (troisième passe)
[015-plan-de-tests-et-de-mesures.md](015-plan-de-tests-et-de-mesures.md)
## 13. Écarts, risques, questions ouvertes
[017-ecarts-risques-et-questions-ouvertes.md](017-ecarts-risques-et-questions-ouvertes.md)
### Préparation de la validation sans les mesures (DEC-223, 2026-11-19)
[017-ecarts-risques-et-questions-ouvertes.md](017-ecarts-risques-et-questions-ouvertes.md)
### Quatrième passe d'amendement (2026-11-19) : relecture de cohérence, ce qui a changé, et où
[017-ecarts-risques-et-questions-ouvertes.md](017-ecarts-risques-et-questions-ouvertes.md)
### Troisième passe d'amendement (2026-11-18) : ce qui a changé, où, et ce qui le tient
[017-ecarts-risques-et-questions-ouvertes.md](017-ecarts-risques-et-questions-ouvertes.md)
### Seconde passe d'amendement (2026-11-18) : ce qui a changé, où, et ce qui le tient
[017-ecarts-risques-et-questions-ouvertes.md](017-ecarts-risques-et-questions-ouvertes.md)
### Multijoueur par défaut (DEC-136, 2026-11-18) : ce qui a changé, et où
[017-ecarts-risques-et-questions-ouvertes.md](017-ecarts-risques-et-questions-ouvertes.md)
### Réponses du mainteneur (2026-11-17) : ce qui a changé, et où
[017-ecarts-risques-et-questions-ouvertes.md](017-ecarts-risques-et-questions-ouvertes.md)
### Demandes nées de `prep-ecs` aux autres designs
[017-ecarts-risques-et-questions-ouvertes.md](017-ecarts-risques-et-questions-ouvertes.md)
### Seconde passe (2026-11-17) : ce qui a changé, et où
[017-ecarts-risques-et-questions-ouvertes.md](017-ecarts-risques-et-questions-ouvertes.md)
### Écarts au brief et aux règles
[017-ecarts-risques-et-questions-ouvertes.md](017-ecarts-risques-et-questions-ouvertes.md)
### Risques
[017-ecarts-risques-et-questions-ouvertes.md](017-ecarts-risques-et-questions-ouvertes.md)
### Réponses aux attentes des autres designs
[017-ecarts-risques-et-questions-ouvertes.md](017-ecarts-risques-et-questions-ouvertes.md)
### Ce que ce design fournit à `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`, et ce qu'il lui laisse
[017-ecarts-risques-et-questions-ouvertes.md](017-ecarts-risques-et-questions-ouvertes.md)
### Questions pour le mainteneur
[017-ecarts-risques-et-questions-ouvertes.md](017-ecarts-risques-et-questions-ouvertes.md)
### Ce qui n'a pas pu être vérifié
[017-ecarts-risques-et-questions-ouvertes.md](017-ecarts-risques-et-questions-ouvertes.md)
## 14. Découpage en lots
[020-decoupage-en-lots.md](020-decoupage-en-lots.md)
## 15. Décisions intégrées

Les anciennes précisions de ce design sont écrites dans le texte des parties, sous le titre « Précisions de cette partie » de chacune ; une précision plus récente (numéro plus haut) l'emporte sur une plus ancienne. Cette liste dit, pour chaque ancien numéro, son sujet et la partie qui le porte.

| Précision | Sujet | Partie |
|:--:|---|---|
| 1 | Chemin de champ dans le socle ; clé hecs conditionnelle (DEC-227) | [007](007-placement-hierarchie-replication-et-reflexion.md) |
| 2 | Réflexion : précisions venues d'ecs-L1 | [007](007-placement-hierarchie-replication-et-reflexion.md) |
| 3 | Réflexion : défauts du premier tour de relecture d'ecs-L1 | [007](007-placement-hierarchie-replication-et-reflexion.md) |
| 4 | Réflexion : défauts du deuxième tour d'ecs-L1 | [007](007-placement-hierarchie-replication-et-reflexion.md) |
| 5 | Réflexion : écarts de conformité d'ecs-L1 | [007](007-placement-hierarchie-replication-et-reflexion.md) |
| 6 | Dérivation : ce que le lot ecs-L2 a trouvé | [011](011-api-publique.md) |
| 7 | Monde : ce que le lot ecs-L3 a précisé | [011](011-api-publique.md) |
| 8 | Demandes de commandes-L1 à la réflexion | [007](007-placement-hierarchie-replication-et-reflexion.md) |
| 9 | Dérivation : défauts de la relecture d'ecs-L2 | [007](007-placement-hierarchie-replication-et-reflexion.md) |
| 10 | Réflexion : défauts trouvés par les tests de commandes-L1 | [007](007-placement-hierarchie-replication-et-reflexion.md) |
| 11 | Monde : défauts de la relecture d'ecs-L3 | [011](011-api-publique.md) |
| 12 | Monde : défauts du deuxième tour d'ecs-L3 | [003](003-architecture-crates-identites-et-stockage.md) |
| 13 | ecs-L2 se fusionne avant commandes-L1 ; seconde passe ecs-L2b | [020](020-decoupage-en-lots.md) |
| 14 | Dérivation : écarts de conformité d'ecs-L2 | [020](020-decoupage-en-lots.md) |
| 15 | Monde : défauts du troisième tour d'ecs-L3 | [011](011-api-publique.md) |
| 16 | Monde : écarts de conformité d'ecs-L3 | [011](011-api-publique.md) |
| 17 | Demandes de scene-L1 à la réflexion | [004](004-detection-de-changement-et-requetes.md) |
| 18 | Dérivation : ce que l'écriture d'ecs-L2b a précisé | [020](020-decoupage-en-lots.md) |
| 19 | Demandes de la conformité de commandes-L2 à la réflexion | [020](020-decoupage-en-lots.md) |
| 20 | Requêtes et détection de changement : ce que l'écriture d'ecs-L4 a précisé | [011](011-api-publique.md) |
| 21 | Requêtes : décisions de la relecture complète d'ecs-L4 | [006](006-systemes-ressources-et-couts.md) |
| 22 | Changements différés : ce que l'écriture d'ecs-L5 a montré | [003](003-architecture-crates-identites-et-stockage.md) |
| 23 | Changements différés : décisions de la relecture d'ecs-L5 | [003](003-architecture-crates-identites-et-stockage.md) |
| 24 | Emprunt du magasin par tâche ; graphe de systèmes ; arrêt d'ecs-L6 | [006](006-systemes-ressources-et-couts.md), [011](011-api-publique.md) |
| 25 | Tout est réglable : valeurs en dur levées avant la fusion de `core-LT5` (DEC-236) | [003](003-architecture-crates-identites-et-stockage.md), [011](011-api-publique.md), [013](013-surface-de-commande.md) |
| 26 | Demandes de frame-L3 au monde | [011](011-api-publique.md) |
| 27 | Hiérarchie : propagation sur tous les cœurs ; découpe d'ecs-L7 | [007](007-placement-hierarchie-replication-et-reflexion.md) |
| 28 | Demandes de la relecture de frame-L3 | [006](006-systemes-ressources-et-couts.md) |
| 29 | Table de hiérarchie en pages à numéro stable | [007](007-placement-hierarchie-replication-et-reflexion.md) |
| 30 | Conformité finale d'ecs-L7b | [011](011-api-publique.md) |
| 31 | Seconde relecture d'ecs-L7 : résultat faux, à-coups, coûts | [004](004-detection-de-changement-et-requetes.md), [007](007-placement-hierarchie-replication-et-reflexion.md), [015](015-plan-de-tests-et-de-mesures.md) |
| 32 | Commandes destructrices : garder de quoi revenir (DEC-270) | [013](013-surface-de-commande.md) |
| 33 | Accord de défaut : aucune liste de choix non vide | [007](007-placement-hierarchie-replication-et-reflexion.md) |
| 34 | Précisions et défauts relevés par les branches du gardien du code | [005](005-changements-de-structure-differes.md) |
| 35 | Audit du code : défauts et précisions de l'ECS | [005](005-changements-de-structure-differes.md) |
| 36 | Aides d'essai de l'ECS écrites une fois | [015](015-plan-de-tests-et-de-mesures.md) |
| 37 | Coûts de la propagation remis à l'état de départ | [007](007-placement-hierarchie-replication-et-reflexion.md) |
| 38 | Liaison au stockage lue une fois ; monde des essais | [011](011-api-publique.md) |
| 39 | Précisions du code de l'audit : nœud coupé, liaison par nœud | [005](005-changements-de-structure-differes.md) |
| 40 | Marche des références en lecture | [005](005-changements-de-structure-differes.md) |
| 41 | Une seule FNV-1a, employée partout | [011](011-api-publique.md) |
| 42 | Table des références d'un gel ; marche bornée par un chemin | [005](005-changements-de-structure-differes.md) |
| 43 | Monde d'essai d'une liste de modules écrit une fois | [015](015-plan-de-tests-et-de-mesures.md) |
| 44 | Demandes d'ecs-L8 aux autres designs | [013](013-surface-de-commande.md) |
| 45 | Première lecture : tout voir à since égal 0 | [004](004-detection-de-changement-et-requetes.md) |
| 46 | Passes de profondeur et sortie en un déplacement (ecs-L7c) | [007](007-placement-hierarchie-replication-et-reflexion.md) |
| 47 | Sorties du journal de structure précisées | [004](004-detection-de-changement-et-requetes.md) |
| 48 | Budget d'un lot de service lisible | [011](011-api-publique.md) |
| 49 | Identité exacte d'un type dans sa description | [007](007-placement-hierarchie-replication-et-reflexion.md) |
| 50 | Verdicts et table des références rangés par identité | [005](005-changements-de-structure-differes.md) |
| 51 | Mémoire de l'ECS comptée juste | [012](012-memoire.md) |
| 52 | Réponses aux demandes d'ecs-L8 | [013](013-surface-de-commande.md) |
| 53 | Fichiers et précisions d'ecs-L7d | [006](006-systemes-ressources-et-couts.md) |
| 54 | Ajout de plusieurs types droit à l'archétype d'arrivée | [003](003-architecture-crates-identites-et-stockage.md) |
| 55 | Valeur neuve d'un réglage du graphe de pas : recompilation | [004](004-detection-de-changement-et-requetes.md) |
| 56 | Lot de création réemployé sans allouer | [005](005-changements-de-structure-differes.md) |
| 57 | Graphe de pas de chaque monde : un seul circuit | [006](006-systemes-ressources-et-couts.md) |
| 60 | Événement poussé et erreurs gardées en un appel | [011](011-api-publique.md) |
| 61 | Placement global de la racine : oracle d'essai | [015](015-plan-de-tests-et-de-mesures.md) |
| 62 | Ensembles de drapeaux écrits par la macro du socle | [011](011-api-publique.md) |
| 63 | Vérification d'une valeur donnée typée | [011](011-api-publique.md) |
| 64 | Réflexion des choix fermés des crates du socle | [007](007-placement-hierarchie-replication-et-reflexion.md) |
| 65 | L'ensemble ecs.spatial est sa propre valeur | [007](007-placement-hierarchie-replication-et-reflexion.md) |
| 66 | Champ aplati dans son propriétaire | [007](007-placement-hierarchie-replication-et-reflexion.md) |
| 67 | Module ecs en constante publique ; noms tenus par déclaration | [003](003-architecture-crates-identites-et-stockage.md) |
| 68 | Attribut `#[system(passes = …)]` : chemin de la constante du réglage | [012](012-memoire.md) |
| 69 | Ligne d'une valeur trop loin : code du refus | [005](005-changements-de-structure-differes.md) |
| 70 | Plan, parcours et construction d'un système : blocs et lignes | [011](011-api-publique.md) |
| 71 | Refus d'une autre crate : `EcsError::Refused` | [011](011-api-publique.md) |
| 72 | FNV-1a dans le socle ; noms des lignes du journal | [007](007-placement-hierarchie-replication-et-reflexion.md) |
| 73 | Champs, variante courante et enveloppe d'un champ réfléchis | [007](007-placement-hierarchie-replication-et-reflexion.md) |
| 74 | Commandes du monde nommées par leur déclaration | [013](013-surface-de-commande.md) |
| 75 | Départ d'ecs-L10 : prises de la photo, cimetière, trois temps | [020](020-decoupage-en-lots.md) |
| 76 | ecs-L8b coupé en deux temps | [020](020-decoupage-en-lots.md) |
| 77 | Échéance d'une porte de cadence : pas de réouverture | [004](004-detection-de-changement-et-requetes.md) |
| 78 | Monde vide d'un essai écrit une fois | [015](015-plan-de-tests-et-de-mesures.md) |
| 79 | Fin du premier temps d'ecs-L8b : liens, pause, world.status | [013](013-surface-de-commande.md) |
| 80 | Écriture en place d'une valeur réfléchie | [011](011-api-publique.md) |
| 81 | Ligne de colonne détachée déplacée sans être jetée | [005](005-changements-de-structure-differes.md) |
| 82 | État des nœuds de photo ; réserve ; réglages de la mémoire de retour | [008](008-multijoueur-par-defaut-et-liens-entre-entites.md) |
| 83 | Démonstration de l'exemple : ce que demande ecs-L8c | [008](008-multijoueur-par-defaut-et-liens-entre-entites.md) |
| 84 | Voies des écrivains différés égalisées à chaque application | [005](005-changements-de-structure-differes.md) |

## 16. Validation

> Réservé au mainteneur. Un agent ne remplit jamais ce bloc.

- Statut : VALIDÉ
- Date : 2026-11-19
- Décision et remarques : validé par le mainteneur, questionnaire du 2026-11-19 (DEC-225) ; lignes écrites à sa demande par l'agent qui conduit. Les points « à trancher par la mesure » gardent leur défaut jusqu'à leur mesure (DEC-223).
