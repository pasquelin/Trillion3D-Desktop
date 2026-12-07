# Design — Le monde : entités, composants, systèmes, réflexion

| | |
|---|---|
| **Chantier** | P1 |
| **Statut** | VALIDÉ |
| **Date** | 2026-11-17 (seconde passe : relecture de l'agent qui conduit le chantier, DEC-105, accord avec les brouillons de `ordonnanceur.md`, `frame.md` et `reglages.md` ; puis tour d'accord final entre les sept designs de P1 ; puis corrections de la relecture de conformité (commandes des événements, part de stockage, lots, journal par segments, réglages sans valeur supposée, noms à nous). Les choix qui portaient `[à mesurer : banc préparatoire prep-ecs, Q-ECS…]` sont tranchés depuis la mesure du 2026-11-18 (`bench/resultats/P1/prep-ecs.json`, commit `4979a19`, Rust 1.100.0, **machine pas au repos** ; règles au §12 et dans `docs/plan/P1-bancs-preparatoires/ecs.md`, décisions et chiffres au §12, « Résultats de `prep-ecs` ») ; restent marqués le second tour de Q-ECS1 et les quatre points que le bruit n'a pas permis de trancher, que le mainteneur a fait remesurer (questions 6 et 7, réponses (a), DEC-128) : le design sera représenté après ce second tour (DEC-107) ; il ne reste aucun point à accorder avec un autre design ; puis les réponses du mainteneur du 2026-11-17 reportées, DEC-108, DEC-114 à DEC-116, §13 ; le 2026-11-18, DEC-136 (tout est multijoueur par défaut) et sa précision par le mainteneur : photo du monde et retour en arrière qui ne coûtent que ce qui a changé, sous l'option `rollback` ; drapeau `predicted` par composant ; empreintes par composant ; aléa dans le monde ; plusieurs mondes sans rien de global ; et, sans les options réseau, aucun coût pour un jeu solo ; §3.17 nouvelle, table en tête du §13 ; puis, le même jour, la relecture de conformité de DEC-136 reprise : refus hors de l'autorité au socle, ressources prédites copiables sans allocation, index gelés, empreintes rangées par nom, points d'accroche génériques et tout le code de l'option à L10 ; puis, le même jour, la deuxième relecture de conformité de DEC-136 reprise (écritures refusées hors de l'autorité, mode posé par l'API du monde, tests déplacés, plage des positions écrite juste) ; puis la troisième relecture de conformité de DEC-136 reprise (filtre des entités prédites restreint, marqueur de `replication`) ; puis la quatrième relecture de conformité de DEC-136 reprise (photo des seules entités `Predicted`) ; puis la cinquième relecture de conformité de DEC-136 reprise (portée du retour, commutateur basculé dans la fenêtre) ; puis la sixième relecture de conformité de DEC-136 reprise (écrivain structurel qui dit ce qu'il touche, règle de la portée `all`, banc dans les deux portées) ; puis la septième relecture de conformité de DEC-136 reprise (contrôle des enregistrements au nœud de plan, types spatiaux prédits, démonstration rembobinable) ; puis la huitième relecture de conformité de DEC-136 reprise (`GlobalPlacement` prédit, plancher au dernier lot de création, règle 1 et P5) ; puis la neuvième relecture de conformité de DEC-136 reprise (origine des lots, systèmes dérivés, limite pour P6) ; puis la dixième relecture de conformité de DEC-136 reprise (lot du jeu coupé par un compte, origine une fois par application, `ModuleName`) ; puis la onzième relecture de conformité de DEC-136 reprise (borne en octets, durée surveillée, entrée de journal sous l'option, limite de l'édition en direct) ; puis, le 2026-11-18, la **seconde passe d'amendement**, qui reporte ce qui a été tranché depuis la soumission (DEC-142 à DEC-184 ; études `etude-p1-ecs.md`, `etude-debug.md`, `etude-usages-hors-jeu.md`, `etude-animation.md`, `etude-pnj-navigation.md`, `etude-physique.md`, `etude-assets-streaming.md`) : liens entre entités, opérations en masse, groupes par clé, passage d'un monde à l'autre (DEC-151), contention sur beaucoup de cœurs, photo par bloc et photo complète, contrat de la réflexion, identité et poignée d'asset, espace colorimétrique et unités photométriques, deux classes d'état d'animation, ce que P1 prévoit pour les PNJ, la physique et les très grandes maquettes, observateurs de débogage, table des chemins par plateforme, origine des lots par l'observateur de structure (remarque R-b) ; §3.18 à §3.21 nouvelles, table en tête du §13 ; puis l'alignement sur `core.md` et `frame.md` finis : `AssetId(u128)` dans `t3dd_base`, systèmes d'une famille à cadence et à budget, contrat de vue tenu par `publish_reads_world_once_for_n_views` ; puis la relecture de conformité de la seconde passe reprise : format des codes temporels, nom unique du budget d'une famille, techniques de DEC-150 au §8, tables par plateforme à une colonne par plateforme, réponses aux questions des fiches de bancs au §12 ; puis, le 2026-11-18, la **troisième passe d'amendement** (DEC-185 à DEC-210 ; études de l'audio, de l'interface en jeu, des grands mondes, des effets visuels, du code de jeu et de l'éditeur ; familles T-AUD, T-UI, T-MON, T-EFX, T-JEU de la règle 03) : clé de cellule, origine de lot « cellule déterministe », interface retenue (lien ordonné, `changed_rows`), identité des objets générés par `t3dd_math::draw`, effets et événements de présentation, rechargement du code (regel par nom stable, photo complète sous `full-photo`), points d'accroche de l'éditeur ; §3.22 nouvelle ; table en tête du §13) ; 2026-11-19, quatrième passe d'amendement : écarts de la relecture de cohérence avec `ordonnanceur.md` et `frame.md` corrigés (pas refermé par `abandon_step`, forme du nœud S5 et `trim_nodes`, installeurs des graphes, ordre complet d'un pas, essai `r1-essai` sans preuve d'allocation, nom du budget du lot) ; table en tête du §13 ; 2026-11-19, préparation de la validation sans les mesures (DEC-223) : chaque point qui attendait une mesure porte « à trancher par la mesure », avec son défaut, son banc et sa règle ; notre stockage est le défaut, derrière une porte interne qui borne une bascule vers `hecs` (§10) ; plus aucun lot n'attend un banc ; table en tête du §13 |
| **Specs d'entrée** | `docs/specs/core-modele-objet.md` ; pour D12 : `docs/specs/reseau.md` (flux 6, EX-21 à EX-28), `docs/specs/monde.md` (4.4, EX-19 à EX-26) ; à connaître : `core-boucle-de-frame.md`, `core-taches-threads.md` (6.9, machine de mesure) |
| **Crates concernées** | `t3dd_ecs`, `t3dd_ecs_macros`, `t3dd_reflect`, `t3dd_reflect_macros` |
| **Designs dont celui-ci dépend** | les six autres designs de P1, dans leur état aux commits : `core.md` `d740c20`, `commandes.md` `1773564`, `frame.md` `d740c20`, `ordonnanceur.md` `d740c20`, `reglages.md` `2b6b613`, `scene.md` `d26ac42` (qui s'appuie sur celui-ci, §3.15) ; les sept designs de P1 sont soumis ensemble, leur accord conduit par l'agent du chantier (tour de clôture) et vérifié par les relectures de conformité |

Sources de ce design, lues le 2026-11-17 : les specs ci-dessus ; `docs/plan/P1-coeur.md` en
entier ; les décisions DEC-083, DEC-086, DEC-091 à DEC-102 ; `core.md` et `commandes.md` ; le
source des candidates à la version citée (`bevy_ecs` 0.20.1, `hecs` 0.11.2, `secs` 0.1.0,
téléchargés depuis le registre public) ; des recherches sur le web citées là où elles servent ;
quatre essais compilés hors du dépôt (§10, « Frontières non Rust ») ; pour la seconde passe,
DEC-105 et les brouillons de `ordonnanceur.md`, `frame.md` et `reglages.md` committés sur
`develop`. Rien ici ne vient du source
d'Unreal : les constats sur Unreal sont ceux des specs. Ce qui y est marqué `[à vérifier]`
n'est pas établi, et aucun choix ne s'y appuie ; les tailles d'objets relevées par la spec
valent pour l'éditeur d'Unreal, pas pour un jeu cuit, et ne servent ici que d'ordre de
grandeur.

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
| Workers, vol de travail, graphe de dépendances d'une frame, contexte de tâche | `ordonnanceur.md` ; ce design lui donne les accès déclarés, les systèmes sous forme de nœuds, les emprunts sans attente du monde et la fonction de conflit (§3.9) |
| Phases d'une frame, pas fixe, interpolation, frontière de commandes, pause | `frame.md` ; ce design lui donne les points d'application des changements différés, la propagation du placement et les versions (§5) |
| Document de scène : format, versions, migration, compositions, identités d'un document, annulation | `scene.md` ; ce design lui fournit ce que dit §3.15 |
| Registre de commandes, schémas JSON, surfaces | `commandes.md` ; ce design déclare ses commandes et fournit les descripteurs de la réflexion |
| Registre de réglages | `reglages.md` ; ce design déclare ses réglages (§9) |
| Transport réseau, pertinence, priorité, prédiction, envoi | P9, `reseau.md` ; ce design prépare le modèle de données (§3.13) |
| Monde partitionné, cellules | P6, `monde.md` ; ce design fixe la forme des positions (§3.12) |
| Extraction vers le rendu, matrices relatives à la caméra | P2 et P3 (`renderer.md`) ; ce design fixe ce qu'ils lisent |
| Références aux assets et leur durée de vie | P4, `assets.md` (Q-2, Q-9) |
| Rechargement à chaud des types | P7, `code-de-jeu.md` ; ce design rend le registre des types gelable et regelable (§3.4) |
| Inspecteur de l'éditeur | P3b, `editeur.md` ; il lira la réflexion (§3.14) |

**En quoi ce système fait mieux qu'Unreal.** Le monde touche au temps de frame CPU (C-10, sur
la scène `cmp-1`, « scène dense en objets dynamiques », à partir de P3) ; il ne touche pas à
l'image : C-11 est sans objet. En P1, ses gains se montrent par les mesures ci-dessous.

| Ce que le système fait mieux | Par rapport à quel constat de spec | Mesure qui le montrera |
|------------------------------|-------------------------------------|------------------------|
| Créer des milliers d'entités par frame sans allocation individuelle, sans verrou et sans recherche de nom : une entité en attente, locale au tampon de la tâche, qui reçoit son handle à l'application, toujours dans le même ordre | `OBJ-F4`, `OBJ-F5`, `OBJ-F6` : verrou global de la table d'objets, ajout sous verrou à trois à cinq index, une allocation de tas par objet | `bench/ecs-structure` (banc annoncé) : 100 000 créations et destructions par pas, 0 allocation du tas en régime établi (C-2), temps publié ; test : création depuis 8 tâches en même temps, aucun verrou |
| Une population immobile ne coûte rien à ceux qui la lisent : un système dont aucune entrée n'a changé ne tourne pas, pour une lecture par type lu, quel que soit le nombre d'archétypes ; un système qui tourne saute les colonnes, puis les blocs, qui n'ont pas changé ; une boucle vectorisée ne marque que ce qu'elle change vraiment (la ligne pour les types suivis ligne par ligne, le bloc pour les autres, §3.6) | `OBJ-F19` : Mass reparcourt tous les blocs qui correspondent à chaque passage ; `OBJ-F2` : le ramasse-miettes refait tout | `bench/ecs-changement` (banc annoncé) : lecteur de 1 000 000 d'entités, 0 % modifiées, **moins d'1 µs** ; tenu par le témoin du banc préparatoire (Q-ECS4, §12) : **0,77 ns** par passe pour 1 000 000 d'entités (EIQ 0,49 ns), contre 617 µs pour les lecteurs `Changed<Health>` de `bevy_ecs` et `ChangeTracker` de `hecs`, machine pas au repos ; C-5 côté CPU (`frame.md`) |
| Les changements de structure différés s'appliquent dans un ordre fixé **sans clé fournie par l'auteur** ; le monde est le même quels que soient le nombre de workers, la taille des blocs et le découpage, trois valeurs qui suivent la machine (DEC-105) ; et leur application se fait **en parallèle par type de composant**, sans allocation | `OBJ-F22` : application en série sur le thread de jeu, une commande allouée par type, en fin de phase. Hors Unreal, la référence la plus récente (Unity Entities) rend l'ordre déterministe seulement si l'auteur fournit une clé de tri, et rejoue sur un seul thread (§8, état de l'art) | test d'invariance : même empreinte avec deux tailles de bloc et à 1, 2, 3, 8, 64 participants ; `bench/ecs-structure` : application de 100 000 changements, temps de 1 à N workers |
| Aucune pause liée à la taille du monde : ni ramasse-miettes, ni compactage, ni passe périodique sur les marques de changement (`bevy_ecs`, qui marque par ligne, repasse sur toutes ses marques à intervalle, pour leur rebouclage) | `OBJ-F1`, `OBJ-F3` : marquage complet environ une fois par minute ; `OBJ-F21`, CL-19 : compactage budgété à chaque frame | test : sur 10⁷ versions simulées, aucune opération ne touche un bloc qui n'a pas été écrit ; C-6 à partir de P2 |
| Le parallélisme se déduit des accès déclarés : deux systèmes en conflit ne tournent jamais ensemble (refusé à la construction du graphe, avant toute frame), et un accès non déclaré est refusé à l'exécution sans attendre, au lieu de corrompre une donnée ; aucun contrôle par ligne pendant le parcours (§3.9) | `FRM` (`core-boucle-de-frame`) : frame séquentielle sur le thread de jeu, parallélisme optionnel par fonction ; Mass : graphe d'accès, mais exécution liée au modèle objet (`OBJ-F20`) | C-4 : `bench/ecs-scaling`, efficacité ≥ 80 % à 8 cœurs performance ; essais compilés A et B (§10) |
| Positions du monde en `f64` partout, sans déplacement d'origine : une position a le même sens sur toutes les machines, sans conversion | `WLD-F9` : déplacement d'origine sur 32 bits qui réécrit toutes les positions visibles, sur le thread de jeu ; flux 6 de `reseau.md` : conversion vers l'origine commune à chaque envoi | test d'exactitude à 2⁴² unités de l'origine ; `prep-maths` M9 pour la conversion relative à la caméra |
| Une réflexion **statique** : aucune inscription au démarrage, aucun appel virtuel par champ sur le chemin de copie, une seule description pour les commandes, les réglages, la scène, l'éditeur et le réseau | `OBJ-F9`, `OBJ-F10` : chaque propriété est un objet à une trentaine de méthodes virtuelles ; enregistrement de toutes les classes et création de tous les objets par défaut au démarrage | test : aucune allocation ni écriture d'état global avant `main` ; banc annoncé `bench/reflect` ; banc annoncé `bench/macros-expansion` (budget : celui de `serde`, mesuré par Q-ECS8, §12 : 11,1 ms par type en build incrémental, profil dev, machine chargée ; `bevy_reflect` en coûte 58,0) |

## 2. Exigences reprises des specs

### `core-modele-objet.md`

| Exigence | Prise en compte |
|----------|-----------------|
| `EX-1` identité d'entité stable, comparable, sans coût mémoire notable, qui détecte la réutilisation | §3.3 : `EntityHandle`, handle de 8 octets (`define_handle!` de `core.md`), génération retirée au lieu de reboucler |
| `EX-2` pas de pause liée à la taille du monde ; libération différée bornée par frame | aucune libération différée : une entité détruite l'est au point d'application de sa frame (§3.8) ; aucune passe globale (§3.6) |
| `EX-3` monde immobile : aucun travail proportionnel à sa taille | §3.6 (systèmes sautés, colonnes et blocs sautés) ; §6.5 |
| `EX-4` milliers de créations par frame sans allocation individuelle, sans verrou global, sans recherche de nom | §3.3 (entités en attente), §3.8 (voies différées), §6 (blocs de réserve) |
| `EX-5` parcours linéaire des données chaudes | §3.4 : colonnes par type, blocs contigus ; boucle chaude compilée en instructions vectorielles, sans contrôle de bornes (essai, §10) |
| `EX-6` transformations hiérarchiques sans propagation récursive immédiate ; cohérence à un point défini | §3.12 : propagation en un point du pas, par arbres sales ou par niveaux, sans suivre de liste chaînée ; placement global affine (cisaillement compris) |
| `EX-7` description des types sans coût sur les chemins chauds ; métadonnées d'éditeur absentes du jeu final | §3.14 : deux niveaux de description ; le niveau « textes » ne se compile que sur demande |
| `EX-8` valeurs par défaut par type, instanciation depuis un modèle, instances qui ne copient que les différences | §3.14 (défaut décrit par la réflexion) ; la politique d'écart d'une instance à son modèle est à `scene.md` (§3.15) |
| `EX-9` références souples par chemin vers des ressources non chargées, état « non chargée » explicite | jamais par chemin (DEC-145, T-IO-3) : un champ de genre `asset_ref` porte l'**identité d'asset** de 128 bits (`AssetRef(AssetId)`, §3.3), écrite telle quelle dans le document ; la **poignée générationnelle** d'un asset chargé (`AssetHandle`, §3.3) est une donnée `Copy` de rôle `runtime`, posée par P4 ; « non chargée » est l'état d'un `AssetRef` sans poignée ; la vie de l'asset est à `assets.md` (P4) |
| `EX-10` hiérarchie de scène : parent, enfants, local, monde, état sale | §3.12 |
| `EX-11` événements entre systèmes, coût borné par diffusion, sans allocation | §3.10 |
| `EX-12` référence invalide détectée à l'accès, jamais suivie | §3.3 : chaque lecture par handle compare la génération ; une référence périmée rend `Stale` |
| `EX-13` une entité détruite n'est plus atteignable par un identifiant gardé | §3.3 : génération + 1 à la destruction, retirée au bout du compteur |
| `EX-14` chemin lisible calculé ou stocké à part, sans coût pour ceux qui n'en ont pas besoin | §3.3 : `Name` et `StableId` sont des composants ; l'index par identifiant stable ne couvre que les entités qui en portent un ; le chemin est calculé par `scene.md` |
| `EX-15` libération différée budgétable, indépendante du nombre de workers, sans travail quadratique | sans objet : aucune libération différée ni marquage |
| `EX-16` changement de composition pour un simple état : coût non proportionnel à la taille des données | §3.5 : commutateurs (un bit) et magasin par clé (aucun déplacement) |
| `EX-17` un système orienté données peut ne rien faire quand rien n'a changé | §3.6 |
| `EX-18` aucune dépendance à un modèle objet géré | les systèmes sont des fonctions, les types des valeurs simples, le monde une valeur ; aucune racine, aucun objet géré (§3) |
| `EX-19` ordre d'application défini, visibilité définie, sans allocation par commande | §3.8 |
| `EX-20` deux représentations d'une entité : propriété par donnée, pas de copie dans les deux sens | une seule représentation : le monde. Les données dérivées (placement global, état de rendu, corps de physique) ont un seul écrivain déclaré et se lisent ailleurs (§3.9) ; l'extraction vers le rendu copie dans un seul sens (§5) |
| `EX-21` à `EX-31` (document : versions, conversions, données inconnues, défauts, renommages, compositions, identités, liens entre documents, annulation, mise en place progressive) | `scene.md`. Ce que ce design lui fournit pour y répondre : §3.15, ligne par ligne |

| Question | Réponse |
|----------|---------|
| `Q-1` services nécessaires à une entité pure (projectile) | S1 (`EntityHandle`), S2 (génération), S5 (requête par type), S11 (événements) : c'est tout ce qu'elle paie. S4, S7, S10, S14 (nom, défauts, hiérarchie, identité stable) ne coûtent qu'aux entités qui portent `Name`, `ParentLink`, `StableId` ; S6 (description) est statique, dans le binaire, pas dans l'entité |
| `Q-2` libération d'un asset partagé | pas la même règle qu'une entité : renvoi `assets.md` ; le journal des changements de structure (§3.6) lui dit quand un composant qui tient une poignée d'asset apparaît ou disparaît |
| `Q-3` ressources externes libérées par un autre thread | un composant de rôle « exécution » (§3.5) retiré ou une entité détruite laisse un enregistrement au journal de structure ; le système qui possède la ressource (rendu, physique) la rend après les frames en vol, dans sa propre file (`frame.md`, `gpu.md`). Le monde ne retarde rien |
| `Q-4` granularité de l'identité hiérarchique | par entité (`StableId`) ; le chemin se calcule à la demande (`scene.md`) |
| `Q-5` où s'arrête la réflexion | niveau « exécution » partout, jeu livré compris (sérialisation des sauvegardes, réseau, commandes) ; niveau « textes » (documentation, catégories, libellés) seulement si le build le demande (§3.14) |
| `Q-6` modèles de valeurs par défaut avec des types connus à la compilation | le défaut est une fonction du type, décrite par la réflexion (`TypeDesc::default_value`) ; aucun objet par défaut créé au démarrage |
| `Q-7` contrat d'un événement | différé seulement : visible à partir de l'étape suivante de la même frame, jusqu'à la fin de la frame suivante (§3.10). Aucun rappel synchrone : les réactions sont des systèmes |
| `Q-8` une référence entre la mort et le retrait | il n'y a pas d'entre-deux : une destruction demandée prend effet au point d'application ; avant, l'entité vit et se lit ; après, toute lecture rend `Stale` (§3.3). Une entité créée n'est désignable avant l'application que par une entité en attente, que le type empêche de lire |
| `Q-9` référence à un asset sans possession | dans le document et dans les données `authored` : l'identité d'asset `AssetId` (128 bits, indépendante du chemin, DEC-145) ; dans les données `runtime` : une poignée générationnelle `AssetHandle`, `Copy`, 8 octets, qui ne sort jamais du processus (§3.3) ; la vie de l'asset est à `assets.md` |
| `Q-10` données partagées par un groupe, données par bloc | pas de regroupement des blocs par valeur (il fragmente : CL-19). Une valeur partagée est une ressource (une table), désignée par un handle dans un composant. Les données par bloc ne sont pas retenues : ce qu'elles servent (bornes d'un bloc pour l'élimination) se calcule dans la structure du système qui en a besoin (P3) |
| `Q-11` données éparses ou archétypes plus nombreux | les deux mécanismes, au choix du composant : stockage dense par archétype (défaut) ou magasin par clé, hors archétype, pour ce qui s'ajoute et se retire souvent ou n'existe que sur quelques entités (§3.5) |
| `Q-12` taille de bloc | une règle, pas un nombre (DEC-105) : `ecs.chunk.target_bytes` = `auto`, une fraction du cache de données de premier niveau des cœurs de frame, lu sur la machine (§3.5) ; 64 Kio sur la machine de mesure, 16 Kio sur une machine à cache de 32 Kio ; la fraction ½ reste, par repli : le banc préparatoire n'a lu aucun écart hors du bruit entre les fractions (Q-ECS2, §12 ; question 7), et la remesure avec le second tour de Q-ECS1 `[à mesurer : second tour de prep-ecs, B1]` |
| `Q-13` niveaux de détail et cadence variable | au-dessus du socle : `frame.md` (cadence par système) et P6 ; le socle fournit les commutateurs, qui retirent une entité d'un parcours sans la déplacer |
| `Q-14` hiérarchie de transformations pour des entités légères | dans le socle (§3.12) : table de hiérarchie en ordre de parcours, propagation par arbres sales ou par niveaux selon la part qui bouge |
| `Q-15` plus petit élément qui porte une identité stable | l'entité (`StableId`) ; un composant se désigne par (identité de l'entité, nom stable du type) ; un champ par (type, nom du champ). Le reste : `scene.md` |
| `Q-16`, `Q-17`, `Q-18`, `Q-19`, `Q-20`, `Q-21` | `scene.md` (versions, défauts gravés ou hérités, compositions, fusion, annulation) ; ce design fournit la version de chaque type et ses alias (§3.14) |
| `Q-22` le nom lisible est-il une donnée comme une autre | oui : un composant `Name`, séparé de l'identité et de tout fichier |

Défauts de Mass que la spec relève et qui pèsent ici : §7, défauts locaux.

### `reseau.md` (D12, flux 6)

| Exigence | Prise en compte |
|----------|-----------------|
| `EX-21` réseau dans l'ECS dès le départ ; détection de changement service du monde | §3.13 : la réplication lit les marques de ligne et le journal de structure du monde ; aucun second mécanisme |
| `EX-22` identité réseau jamais réutilisée dans une session, indépendante de l'emplacement en mémoire ; même identité des deux côtés pour une entité du niveau, sans échange | §3.13 : `NetIdentity` (composant, posé par P9) ; pour une entité venue d'un document, elle dérive de son `StableId`, donc identique sur toutes les machines sans échange |
| `EX-23` autorité connue par machine, entité et composant | §3.13 : composant `Authority` (propriétaire de l'entité) et dérogations par type de composant, en données |
| `EX-24` membres répliqués connus du moteur ; aucun changement perdu par oubli | §3.14 : drapeau `replicated` par champ dans la réflexion ; §3.6 : la marque de ligne est posée par l'accès en écriture lui-même, pas par le code de jeu ; un type `replicated` est suivi ligne par ligne d'office dans un build qui a l'option `replication` (le module réseau la prend, §3.17), quel que soit `ecs.change.default_tracking` |
| `EX-25` chaque destinataire reçoit ce qui a changé depuis ce qu'il a reçu | §3.13 : une version acquittée par destinataire, comparée aux marques de ligne ; le journal de structure garde les créations, destructions, ajouts et retraits sur une fenêtre réglable |
| `EX-26` ce qui s'applique d'un bloc chez le client | §3.13 : au minimum une entité (ses composants s'appliquent au même point d'application) ; un groupe déclaré d'entités s'applique au même point |
| `EX-27` précision d'une position répliquée indépendante de la distance à l'origine ; quantification réglable | §3.12 : positions `f64` sans origine mobile ; la quantification est un réglage nommé par champ (§3.14), appliqué par P9 |
| `EX-28` pertinence calculée sur les seules données du monde | les positions, zones et groupes sont des composants ; rien n'est hors du monde |

| Question | Réponse |
|----------|---------|
| `Q-1` état répliqué : sous-ensemble déclaré ou tout avec exclusions | sous-ensemble déclaré : `replicated` sur le type de composant, dérogation par champ ; l'éditeur lit ces drapeaux par la réflexion |
| `Q-2` partage avec la détection de changement de D16 | c'est la même (§3.6) |
| `Q-4` granularité d'envoi | le composant (une marque de ligne par composant) ; le masque par champ se calcule à l'envoi par P9, seulement sur les lignes marquées |
| `Q-13` rôles local et distant | données de connexion chez P9 ; le monde ne garde que `Authority` |
| `Q-16` marquage produit par le stockage contre sondage membre par membre | marquage par le stockage : aucune ligne non marquée n'est comparée ; son coût d'écriture est mesuré (Q-ECS3, §12) : la marque par ligne coûte plus de 10 % à l'écriture (au-delà du bruit à 10 % de lignes changées), elle n'est donc pas le défaut de tout type, mais elle l'est **d'office pour tout composant répliqué** (§3.6) ; son gain se mesure sur le banc annoncé `bench/ecs-changement` |
| `Q-17` historique de versions par connexion ou un seul repère | un seul repère (la dernière version acquittée) suffit pour l'état courant ; l'historique des valeurs pour la compression par écart est à P9 |

Les autres questions de `reseau.md` (transport, pertinence, prédiction, temps, sécurité)
relèvent de P9.

### `monde.md` (ce qui touche au stockage des positions)

| Exigence | Prise en compte |
|----------|-----------------|
| `EX-19` positions de jeu et de physique en double précision sur toute la plage | §3.12 : `WorldPosition` de `t3dd_math` (trois `f64`) dans `Placement` et `GlobalPlacement` |
| `EX-22` aucune dépendance au recentrage d'origine | aucun recentrage dans le monde (§3.12) |
| `EX-24` erreur sous un seuil réglable sur toute la plage ; les copies en précision réduite se déduisent de la position canonique | la position canonique est `f64` ; les copies `f32` se calculent depuis elle et ne sont jamais écrites dans le monde (§3.12). Chacune est **locale à un repère nommé**, jamais globale (seconde passe, études PNJ et physique) : relative à la caméra pour le rendu (une par vue, §3.20), à la **tuile** pour la navigation (P6d), à la **cellule** pour la physique (P5, DEC-176 : `f32` dans la cellule, `f64` pour le monde) ; la physique réécrit la position canonique par `origine de la cellule + position locale`, en `f64` (P5) |
| `EX-25` une position dit si elle est absolue ou relative | deux types : `WorldPosition` (absolue) et `Vec3` (relative à quelque chose de nommé : parent, caméra) ; aucune conversion implicite entre eux (`core.md` §3.11.4) |
| `EX-26` aucune position lue ou écrite sans repère connu | même réponse ; la réflexion marque le champ comme position du monde (`ValueKind::WorldPosition`) pour la scène, les commandes et le réseau |

| Question | Réponse |
|----------|---------|
| `Q-13` aucune étape `f32` ne retire le gain de la double précision | tout ce qui est `f32` se déduit de la position canonique à chaque extraction ; rien de `f32` n'est réécrit dans le monde |
| `Q-16` positions absolues en `f64` ou relatives à une origine locale | absolues en `f64` (§3.12, avec le coût) |
| `Q-17` qui recalcule les dérivés de rendu | la propagation recalcule le placement global des seules lignes changées ; l'extraction (P2, P3) ne lit que les lignes marquées depuis sa dernière lecture |

### Ce que `commandes.md` attend de ce design

| Attendu (`commandes.md` §3.3.1, §13) | Réponse |
|--------------------------------------|---------|
| la réflexion porte la documentation des champs, les bornes, les unités, les motifs, et des noms identiques à ceux de `serde` | §3.14 : `FieldDesc` porte `doc` (niveau « textes »), `range`, `length`, `pattern`, `unit` ; noms en `snake_case` ; une seule source des noms, la réflexion, lue par un seul lecteur (§3.14) |
| le monde implémente `WorldAccess` : accès par type en lecture et en écriture, lectures parallèles à la frontière | §3.16 |
| l'empreinte du monde pour les tests (`effect_matches_reach`) | §3.16 : `World::fingerprint` |

## 3. Architecture

### 3.1 Les crates et leur graphe

```text
couche 0  t3dd_base, t3dd_alloc, t3dd_collections, t3dd_journal, t3dd_math   (core.md)
couche 1  t3dd_tasks                                                         (ordonnanceur.md)
          t3dd_reflect         description, lecteur à événements, écrivain ← base, collections, math ; serde (option, sans dérivation)
          t3dd_reflect_macros  #[derive(Reflect)]                         ← syn 3, quote, proc-macro2 ; base (amendement 25 point 28)
          t3dd_command         (commandes.md)                             ← reflect, …
          t3dd_settings        (reglages.md)                              ← reflect, command
          t3dd_ecs             le monde                                   ← base, alloc, collections, journal, math,
                                                                             reflect, tasks, command, settings, profiling ;
                                                                             ecs_macros (réexportée) ; atomic_refcell (amendement 24)
          t3dd_ecs_macros      #[derive(Component)], #[system], …         ← syn 3, quote, proc-macro2 ; base (la règle des noms)
          t3dd_frame, t3dd_scene, t3dd_module                             ← ecs
```

Sans cycle : `t3dd_reflect` ne connaît ni le monde ni les commandes ; `t3dd_command` lit la
réflexion pour ses schémas et définit le trait `WorldAccess` que le monde implémente
(§3.16) ; `t3dd_ecs` dépend de `t3dd_command` pour déclarer ses commandes, de
`t3dd_settings` pour ses réglages, de `t3dd_tasks` pour ses nœuds de graphe et le contexte
de tâche par lequel une tâche atteint le monde (§3.9). `t3dd_settings` ne dépend pas de
`t3dd_ecs` (accepté par `reglages.md` §13) : il déclare le trait `SettingsPublisher`, que le
monde implémente (§3.10). Aucune de ces quatre crates n'a de script de build (DEC-094) ; les deux crates
de macros sont des crates `proc-macro` légères (`07-conventions-rust.md`).

**Le choix structurant : notre ECS, en Rust sûr, rangé par type de composant.** Il est pesé
sur les trois critères de DEC-102 au §10 (table des besoins, mesure demandée, réversibilité).
En bref : `bevy_ecs` ne laisse pas tourner deux systèmes sur le même monde en même temps
sur notre ordonnanceur sans `unsafe` de notre côté ; `hecs` le permet (emprunts vérifiés à
l'exécution, comme notre forme retenue, §3.9), mais n'a ni blocs, ni détection de
changement, ni ordre fixé des changements différés ; et aucune ne porte la réplication, les
versions de type et la description unique dont les commandes, les réglages, la scène et le
réseau ont besoin.
La vitesse du Rust sûr se mesure par `prep-ecs` (Q-ECS1), avec une règle écrite ; depuis DEC-223, ce
design est validé avant le second tour, et **notre stockage est le défaut** que le code prend en
attendant, derrière une porte interne qui borne une bascule éventuelle à l'intérieur du rangement
(§10, « La porte interne du stockage » ; point TM-E1 du §13).
Si notre stockage reste plus lent qu'une bibliothèque éprouvée **au-delà du bruit** sur une
opération courante, quelle que soit la taille de l'écart (DEC-130, qui lit ainsi DEC-114 et
DEC-128), le **seul rangement des données** est pris à cette bibliothèque, enfermée derrière nos
types, sauf si une combinaison garde les gains des deux ; tout le reste de `t3dd_ecs` reste le
nôtre (§10). **Mesuré** (§12) : notre témoin est plus lent que `hecs` au-delà du bruit sur 10 des
22 lignes courantes, et plus rapide sur aucune ; la bibliothèque serait `hecs`, si le témoin reste
derrière après un tour d'optimisation et une seconde mesure, comme le mainteneur l'a décidé
(question 6, DEC-128). Les crates et leur graphe ne changent pas : `hecs` n'entrerait
que dans `t3dd_ecs`.

### 3.2 Module au choix ou socle (DEC-101)

| Partie | Socle ou module | Ce qu'elle coûte quand rien ne l'utilise |
|--------|-----------------|-------------------------------------------|
| `t3dd_ecs`, `t3dd_ecs_macros`, `t3dd_reflect`, `t3dd_reflect_macros` | **socle**, toujours présent (`core.md` §3.2) : sans monde, aucun module n'a où ranger ses données ; sans réflexion, ni commande, ni réglage, ni scène | un monde vide : la table des entités réservée par blocs (aucun bloc tant qu'aucune entité n'existe), les magasins des types déclarés vides (aucune allocation avant la première ligne), les descripteurs statiques dans le binaire |
| hiérarchie et placement (`spatial`, dans `t3dd_ecs`) | **socle** : la scène, le rendu, la physique, l'audio et le réseau lisent tous le placement ; un module à part obligerait chacun à dépendre de lui | aucune entité qui a un parent : la propagation ne trouve aucune ligne marquée et ne fait rien (une comparaison de version de colonne) |
| préparation de la réplication (`Authority`, drapeaux de la réflexion) | **socle**, en données seulement : ce n'est pas un module, c'est la forme des données | aucun coût : des descripteurs statiques ; `NetIdentity` et l'envoi appartiennent au module réseau de P9. Les marques de ligne qu'un drapeau `replicated` impose ne sont posées que si `t3dd_ecs` est construit avec l'option `replication`, que le module réseau active (§3.17) : dans un jeu solo sans ce module, le drapeau ne coûte rien |
| forme du multijoueur (DEC-136) : drapeau `predicted`, commutateur `Predicted`, empreintes par composant, `WorldSeed` et `Random`, `PlayersResource` | **socle**, toujours là : un jeu s'écrit une fois contre elle (§3.17) | des descripteurs statiques ; une ressource de 16 octets (`WorldSeed`) et la table des joueurs par monde ; un drapeau `predicted` ne coûte rien sans l'option `rollback` |
| photo du monde et retour en arrière (§3.17) | **option `rollback`** de `t3dd_ecs`, que le module réseau active (P9) ; absente d'un jeu solo qui ne prend pas ce module | sans l'option : rien, pas même le code ; avec l'option, dans un monde qui ne prédit pas (le monde qui fait foi, `ecs.rollback.window_ticks = 0`) : aucune copie d'ombre, aucun segment, aucun nœud de photo ; le test `rollback_costs_nothing_when_off` le prouve |

**Ce que le monde fait d'un module éteint, et d'un module absent** (DEC-101, `core.md` §3.7).
Les types de composants, de ressources et d'événements d'un module sont déclarés à son étape
`declare`, qu'il soit allumé ou non : ils existent au registre (§3.4), leurs magasins sont
vides et ne prennent aucune mémoire. Chaque type de composant déclare son **rôle** (§3.5) :

| Rôle | Exemple | Module éteint (`stop`) | Module rallumé (`start`) |
|------|---------|------------------------|--------------------------|
| `authored` : donnée de l'auteur, enregistrée dans la scène | un corps rigide et sa masse | **gardée** : c'est la donnée du jeu, pas la mémoire de travail du module ; elle est comptée sous l'étiquette du monde, pas sous celle du module | relue telle quelle |
| `runtime` : état de travail du module, reconstruit au démarrage | la poignée du corps dans le moteur de physique | **retirée** de toutes les entités par des changements différés que le module pose dans son `StopContext` (`core.md` §4) ; ses lignes partent, ses blocs sont rendus à l'étape `trim` | recréée par le module |
| `derived` : calculé à partir d'autres composants | le placement global | retirée comme `runtime` si le module la possède | recalculée |

Ses systèmes sont retirés de l'ordonnanceur et ses ressources rendues par `stop` (`core.md`
§3.7) : après `stop`, l'étiquette mémoire du module vaut zéro et aucun de ses systèmes n'est
ordonnancé, ce que le test de `core.md` §12 vérifie. Rallumer sans redémarrer est toujours
possible pour le monde ; un module dont l'état ne se reconstruit pas le dit dans son design.

Un **module absent** n'a aucun type au registre : une scène qui nomme un de ses composants
reçoit `component.module_absent` avec le nom du module qui le fournit (l'annuaire de
`core.md` §3.6 et sa clé `provides`) ; la donnée elle-même reste dans le document
(`scene.md`, §3.15) : le monde ne la stocke pas.

### 3.3 Les entités et leurs identités

**Le handle.** `EntityHandle` est déclaré par `define_handle!` de `t3dd_base` : `{ index: u32,
generation: NonZeroU32 }`, 8 octets, `Option<EntityHandle>` aussi. Sa forme textuelle est celle de
`core.md` (`17v3`).

**La table des entités.** Une entrée par index, rangée par blocs (`ecs.entity.block_entries`,
défaut 16 384 entrées ; la table des blocs est réservée à la création pour
`ecs.entity.max`, elle ne se réalloue jamais, comme le pool de `core.md` §6.2) :

| Champ | Taille | Sens |
|-------|-------:|------|
| `generation` | 4 octets | génération courante ; `u32::MAX` atteinte : l'index est retiré, jamais réutilisé (règle de `core.md`) |
| `archetype` | 4 octets | archétype de l'entité vivante (ou marque « réservée », « libre ») |
| `row` | 4 octets | ligne dans l'archétype |

12 octets par entité. Une lecture par handle : un décalage pour le bloc, un masque pour
l'entrée, une comparaison de génération.

**Créer sans verrou, en deux temps, et toujours dans le même ordre.** Une tâche qui crée une
entité reçoit une **entité en attente** (`PendingEntity`) : un numéro local à son tampon
différé, sans aucune opération partagée. Elle peut s'en servir tout de suite dans ses autres
changements différés — y mettre des composants, la rattacher à un parent, ranger sa référence
dans le composant d'une autre entité par un changement différé — mais pas l'écrire directement
dans un composant : ce n'est pas un `EntityHandle`, le type le refuse. Au point d'application, les
entités en attente reçoivent leur vrai handle **dans l'ordre d'application** (§3.8) — index pris
dans la liste libre, puis au bout de la table — et toutes les références en attente sont
remplacées par la réflexion (genre `entity_ref`, §3.14). Le handle d'une entité créée ne dépend
donc ni des threads, ni du nombre de workers, ni du découpage : la même suite de changements
donne les mêmes handles (§3.8, invariance). Lire une entité en attente n'a pas de sens (le type
ne le permet pas). Unity Entities fait de même : ses entités créées par un tampon différé sont
des entités provisoires remplacées à l'application (§8). La première passe de ce design
réservait les index par une opération atomique ; elle est retirée : l'ordre des réservations
suivait celui des threads.

**Réserver d'un coup, dans un nœud exclusif** (`scene.md` §3.11). Ce que la seconde passe a
retiré, c'est la réservation **depuis des tâches parallèles**, dont l'ordre suivait les threads.
Dans un nœud exclusif — la frontière, un nœud du lot de service —, un seul thread touche la table :
`World::reserve_entities(out)` y prend autant d'index que la tranche `out` a de places (liste libre, puis bout de la table) et les y écrit, dans un
ordre qui ne dépend que de l'état de la table, donc le même d'une partie à l'autre. Les handles
rendus sont de vrais `EntityHandle`, utilisables tout de suite **comme valeurs** : la scène peut
remplir avec eux les champs `entity_ref` et `ParentLink` de n'importe quel objet, avant ou après
lui, puis remplir les colonnes d'un `CreationBatch` hors de la frame. Tant que l'entité n'est pas
créée, une lecture par ce handle rend `EcsError::Reserved` (ni `Stale`, ni une entité vide) ; une
requête ne la voit pas. Un lot de chargement annulé rend ses réservations restantes à la liste
libre, avec une génération avancée : un handle gardé par erreur devient périmé. Réserver coûte
une écriture de 12 octets par entité ; aucune allocation tant que la table a de la place
(`ecs.entity.max`). Deux formes, donc, chacune à sa place : `PendingEntity` pour un système
(parallèle, rangée à l'application), handles réservés pour un chargeur (exclusif, connus d'avance).

**La référence pendante** (`scene.md` §3.8, attente 3). `EntityHandle::DANGLING` est une constante :
index `u32::MAX`, que la table ne donne jamais (`ecs.entity.max` vaut au plus 2³² − 1 entités, donc le plus grand index donné est `u32::MAX − 1`),
génération 1. Toute lecture par lui rend `Stale`, comme un handle périmé, sans cas particulier
dans le chemin de lecture (l'index est hors de la table) ; l'empreinte de contenu l'écrit
« pendante » ; un champ `Option<EntityHandle>` garde, lui, `None`.

**Détruire.** Au point d'application, la génération de l'index passe à la suivante : toute
lecture par un handle gardé rend `Stale` (EX-12, EX-13). Avant le point d'application,
l'entité vit et se lit (Q-8). Il n'y a pas d'état « détruite mais encore là ».

**Les autres identités, payées seulement par qui les porte.**

| Identité | Forme | Qui la porte | Où |
|----------|-------|--------------|-----|
| `EntityHandle` | handle de session, 8 octets | toute entité | table des entités |
| `StableId` | 128 bits (`core.md` §3.3) | les objets d'un document (`scene.md`) | composant `StableIdentity` ; **index** `StableId → EntityHandle` (table à adressage ouvert, `FastMap`) tenu par le monde, mis à jour au point d'application, pour les seules entités qui portent le composant |
| `NetIdentity` | 64 bits, jamais réutilisé dans une session (P9) | les entités répliquées | composant posé par le module réseau ; index tenu de la même façon |
| `Name` | nom interné (`NameId` de `core.md`) | les entités qui ont un nom lisible | composant ; aucune unicité imposée (le chemin et l'unicité dans un parent sont à `scene.md`) |
| `ObjectLink` | `{ document: StableId, object: StableId }`, 32 octets | un champ de composant de jeu qui désigne un objet d'**un autre document** (une porte vers le point d'arrivée d'une autre scène) | type du socle, dans `t3dd_ecs` (module `identity`), décrit par la réflexion (genre `object_link`) : un jeu s'en sert sans dépendre du module `scene` ; il se résout par `World::find_stable(object)` quand le document visé est chargé ; « non chargé » est un état que `scene.md` nomme |
| `AssetId` et `AssetRef` (seconde passe, DEC-145, T-IO-3) | `AssetId(u128)` : 128 bits **aléatoires**, sans date ni rang, forme textuelle de 32 chiffres hexadécimaux minuscules ; **défini dans `t3dd_base`** (`core.md` §3.3, lot `core-L1`), parce que l'outil, la scène et les assets de P4 le nomment sans dépendre de l'ECS, et **réexporté** par `t3dd_ecs::identity` ; `AssetRef(AssetId)`, 16 octets, `Copy`, défini ici | un champ de composant `authored` qui désigne un asset (un maillage, une matière, un clip) | `AssetRef` et `AssetHandle` vivent dans le module `identity`, genre de réflexion `asset_ref` : la scène l'écrit tel quel, **jamais un chemin** (`scene.md` §3.9) ; l'identité vient du fichier d'accompagnement de l'asset, que P4 conçoit (`assets.md`) ; aucun index par le monde (P4 tient le sien) |
| `AssetHandle` (seconde passe) | poignée générationnelle de session, 8 octets (`define_handle!`), `Copy` | un champ de composant `runtime` qui tient un asset chargé (la poignée du maillage dans le rendu) | déclarée dans le module `identity` pour que tous les chantiers parlent de la même poignée ; donnée par le registre d'assets de P4, jamais écrite dans un document ni envoyée sur le réseau (l'`AssetId` l'est) ; une poignée périmée se voit à la lecture, comme un `EntityHandle` |

**L'index des identités stables ne remplace jamais** (`scene.md` §3.8, attente 6). Une identité
déjà présente dans le monde est refusée, jamais écrasée :

- dans un nœud exclusif (`insert_now`, `create_now`, `apply_creation_batch`, `insert_reflected`) :
  `EcsError::IdentityTaken { existing }`, rien n'est créé ni posé — la scène donne alors à la
  seconde entité son identité dérivée, comme son §3.8 le prévoit ;
- par un changement différé, qui ne peut pas rendre d'erreur à son auteur : le nœud de plan, qui
  tient l'index, retire l'ajout de `StableIdentity` (l'entité est créée, ou garde ses composants,
  sans cette identité), dans l'ordre de la clé, donc de la même façon à chaque partie ; il émet
  `world.identity_refused { entity, existing, system }` et le compte.

### 3.4 Le registre des types

Chaque module déclare ses types à son étape `declare` (`core.md` §3.7), par un ensemble
statique produit par les macros :

```rust
// produced by #[derive(Component)], #[derive(Resource)], #[derive(Event)] and gathered by a macro
pub static COMPONENTS: ComponentSet = component_set!(physics: RigidBody, BodyHandle, Velocity);
```

| Champ d'une déclaration de composant | Sens |
|--------------------------------------|------|
| `desc: &'static TypeDesc` | la réflexion du type (§3.14) : nom stable `module.type` (`physics.rigid_body`), version, alias, champs |
| `storage` | `dense` (défaut : colonne de l'archétype) ou `keyed` (magasin par clé, hors archétype) |
| `tracking` | `rows` (marque par ligne) ou `chunks` (marque par bloc seulement) ; défaut du réglage `ecs.change.default_tracking` (`chunks`, mesuré : Q-ECS3, §3.6) ; `rows` d'office pour un type `authored`, pour les types spatiaux du monde (§3.12), et, dans un build qui a leur option, pour un type `replicated` (`replication`) ou `predicted` (`rollback`) ; `tracking = "chunks"` est refusé par la dérivation sur un type `authored`, spatial, `replicated` ou `predicted`, dans tout build : ajouter le module réseau ne fait jamais échouer la compilation d'un jeu (§3.17) |
| `toggle` | vrai si le composant a un commutateur (un bit par ligne, §3.5) |
| `role` | `authored`, `runtime` ou `derived` (§3.2) |
| `replicated` | voir §3.13 |

Au **gel** (avant la première frame, `commandes.md` le gèle au même moment), le monde donne
à chaque type une **clé** `ComponentKey(u16)` : rang dans l'ordre (ordre de démarrage du
module, puis nom stable). **Une clé est locale à une construction** : elle dépend de
l'ensemble des modules présents (DEC-101), et un serveur sans fenêtre et un client n'ont pas les
mêmes modules, donc pas les mêmes clés. Elle ne sort donc jamais du processus : ni dans une
empreinte (§3.16 range par nom stable), ni dans un document (`scene.md` écrit le nom stable),
ni sur le réseau (P9 négociera une table de correspondance par noms stables et empreintes de
forme, §3.13). Un doublon de nom
stable fait échouer le démarrage en nommant les deux modules. **Le nom stable commence par le
nom du module qui le déclare** (`physics.rigid_body` appartient au module `physics`) : le gel
le vérifie contre le champ `module` de l'ensemble (`ComponentSet::module`) et refuse un type
dont le préfixe ne correspond pas, en nommant le type et le module. `scene.md` §3.6 s'en sert
pour nommer un module absent sans autre table (confirmation de son attente 8). Un type n'entre plus après le
gel ; le rechargement à chaud de P7 regèle à une frontière de frame (nouvelles clés, ancien
monde converti par la réflexion) — c'est à `code-de-jeu.md` de le concevoir, ce design rend
le gel recommençable.

### 3.5 Le stockage

**Archétype.** L'ensemble exact des types `dense` d'une entité, gardé comme un ensemble de
bits (`BitSet` de `core.md`) sur les clés, plus la liste triée des clés. Les archétypes sont
créés à la demande, au point d'application, et ne sont jamais détruits pendant une session
(un archétype vide ne garde ni bloc ni colonne remplie : quelques dizaines d'octets). Les
passages d'un archétype à un autre (« ajouter `T` », « retirer `T` ») sont gardés en
arêtes dans l'archétype source : le second passage identique ne cherche plus rien.

**Un magasin par type de composant.** C'est le point qui distingue ce design des tables par
archétype (`bevy_ecs`, `hecs`, Mass, Flecs) :

```text
World
 ├─ entities : table par blocs (generation, archetype, row)
 ├─ archetypes : [Archetype { keys, bits, rows_per_chunk, len, entity_column, edges }]
 └─ stores : [Box<dyn ErasedStore>], un par ComponentKey
      └─ ComponentStore<T>
           ├─ column_of_archetype : archétype → colonne (table dense, 4 octets par paire)
           └─ columns : [Column<T>]            une par archétype qui contient T
                └─ chunks : [Chunk<T>]         blocs de rows_per_chunk lignes
                     ├─ rows : Vec<T>          capacité fixe : jamais réallouée
                     ├─ row_versions : Vec<u32> (si tracking = rows) décalage depuis l'époque du bloc
                     ├─ toggles : BitSet       (si toggle) un bit par ligne + nombre de bits allumés
                     └─ epoch, changed, bulk_changed : versions du bloc
```

La ligne `i` d'un archétype est la ligne `i` de chacune de ses colonnes, dans chaque magasin :
toutes les colonnes d'un archétype ont le même nombre de lignes par bloc
(`rows_per_chunk`), choisi à la création de l'archétype.

Pourquoi un magasin par type plutôt qu'une table par archétype :

1. **L'emprunt suit l'accès déclaré.** Un système déclare des types ; il emprunte des
   magasins de ces types, et rien d'autre. Dans la forme retenue (B, §3.9), le magasin est
   pris en partagé et chaque bloc en exclusif ou en partagé, sans attente ; les tâches qui
   touchent des types différents ne partagent aucun compteur d'emprunt. Dans la forme A (si
   l'ordonnanceur offre un jour une portée), le monde se découpe par magasin en `&mut` et `&`
   vérifiés par le compilateur — ce que des tables par archétype ne permettent pas sans
   cellule à emprunt dynamique par colonne (`hecs` : emprunts atomiques ; `bevy_ecs` :
   `UnsafeWorldCell`, des fonctions `unsafe`). Le magasin par type garde donc les deux voies
   ouvertes.
2. **L'application parallèle des changements de structure** : chaque magasin rejoue les
   déplacements de lignes qui le concernent, indépendamment des autres, avec un seul emprunt
   exclusif par magasin (§3.8).
3. Un système ne touche que la mémoire des types qu'il déclare, comme avec des tables.

Ce qu'il coûte : une lecture par handle fait un accès de plus (la table archétype → colonne
du magasin) ; un déplacement d'entité appelle une méthode par magasin concerné (au lieu
d'une copie par colonne dans une même table), regroupée par lot au point d'application.
Mesuré (`prep-ecs`, A3 à A5, §12, machine pas au repos) : la lecture par handle du témoin coûte
**2,37 fois** celle de `hecs` à 1 000 000 d'entités (10,26 contre 4,33 ns), au-delà du bruit ; ses
créations et destructions une par une, 1,7 à 3,3 fois les meilleures des bibliothèques. C'est ce qui
fait jouer DEC-114 (§10, question 6 : un second tour d'abord, DEC-128).

**Les blocs.** `rows_per_chunk` est la plus grande puissance de deux telle que la somme des
tailles des composants `dense` de l'archétype, fois le nombre de lignes, ne dépasse pas la
taille visée d'un bloc, bornée par `ecs.chunk.min_rows` et `ecs.chunk.max_rows`. **La taille
visée n'est pas un nombre : c'est une règle** (DEC-105). Réglage `ecs.chunk.target_bytes`,
défaut `auto` :

> taille visée = la plus grande puissance de deux qui ne dépasse pas
> `ecs.chunk.l1_fraction` × (cache de données de premier niveau le plus petit parmi les niveaux
> de cœurs qui portent des workers de frame), bornée entre une page et 1 Mio.

Le cache de chaque niveau vient des faits de la topologie (`CpuTopology` de `ordonnanceur.md`,
`CoreLevel::l1d_bytes` ; fait `cpu.levels` de `reglages.md`), lus au démarrage ; si le fait
manque (un système qui ne le dit pas), la règle prend la constante nommée `L1D_UNKNOWN_BYTES`
(32 Kio, table des constantes du §9), le dit au journal et le montre dans `world.status`. Ce
repli ne change aucun résultat, seulement la vitesse : un cache réel plus petit donne des blocs
qui débordent un peu du cache, un cache réel plus grand des blocs plus petits que possible. Ce que la
mesure tranche, c'est la **fraction**, pas un nombre d'octets. Défaut : **un demi, par repli**. Le
banc préparatoire (Q-ECS2, §12) a mesuré les fractions 1/8 à 2 du cache lu (128 Kio, donc 16 à
256 Kio) sur 1 000 000 d'entités : **aucun écart n'y sort du bruit**, sur une machine qui n'était pas
au repos ; lue sur les médianes, la règle aurait pris 2 (256 Kio), et le parcours sur 64 archétypes
(A2) baisse à chaque fraction plus grande (0,935 ns par entité à 1/8, 0,696 à ½, 0,555 à 2). Le
défaut écrit reste donc, et la fraction se remesure avec le second tour de Q-ECS1
`[à mesurer : second tour de prep-ecs, B1 ; question 7, DEC-128]`. **À trancher par la mesure
(TM-E2, §13)** : *défaut* `ecs.chunk.l1_fraction` = 0,5 ; *banc* : le second tour de `prep-ecs`, B1
(série de nuit) ; *règle* : DEC-103, DEC-130, la fraction qu'aucune autre ne bat au-delà du bruit ;
dans le bruit, 0,5. Changer de fraction est un changement de valeur du réglage. Ce que la règle donne :

| Machine | Cache L1 de données (niveau des workers de frame) | Taille visée (fraction ½) |
|---------|--------------------------------------------------:|--------------------------:|
| très petite (un ou deux cœurs, un seul niveau, 32 Kio) | 32 Kio | 16 Kio |
| courante sur x86-64 (48 Kio) | 48 Kio | 16 Kio |
| M2 Max, cœurs performance (exemple de la machine de mesure) | 128 Kio | 64 Kio |
| très grosse (64 cœurs ou plus, 64 Kio par cœur) | 64 Kio | 32 Kio |

Quand le matériel disponible change en marche (cœurs retirés, mode basse consommation) et
que le niveau des workers de frame change, la règle se recalcule ; les **nouveaux** archétypes
la suivent, les anciens gardent leur taille (une taille de bloc n'est pas une donnée du monde :
le monde reste le même, §3.8, invariance). Un bloc de colonne est un `Vec<T>` de capacité
fixe, alloué une fois : une colonne grandit d'**un bloc**, jamais par réallocation de toute la
colonne (`bevy_ecs` et `hecs` déplacent toute la colonne quand elle grandit, lu dans leur
source : un pic au milieu d'une frame, D15). Le dernier bloc est le seul partiel. Un bloc vidé
est gardé en réserve par colonne (`ecs.chunk.spare_per_column`, défaut 1) pour qu'une
population qui oscille autour d'une frontière de bloc n'alloue rien ; le reste est rendu à
l'étape `trim` (`core.md` §6.4). Les types sans taille (étiquettes) n'ont aucune colonne : ils
ne sont que dans l'archétype.

**Retirer une ligne : par échange.** La dernière ligne de l'archétype prend la place de la
ligne retirée, dans chaque colonne. Chaque archétype reste dense : seul son dernier bloc est
partiel. **Il n'y a donc rien à compacter**, jamais (Mass a besoin d'un compactage budgété à
chaque frame parce qu'il groupe ses blocs par valeur partagée : CL-19 ; ce design ne groupe
pas, Q-10). L'ordre des lignes n'est pas stable (CL-18), mais il est **déterministe** : il ne
dépend que de la suite des changements appliqués, qui l'est (§3.8), et pas de la taille des
blocs : un retrait par échange porte sur la ligne de l'archétype, le bloc n'en est que le
rangement.

**Commutateurs (EX-16).** Un composant déclaré `toggle` a, par bloc, un bit par ligne et le
nombre de bits allumés. L'éteindre ou l'allumer coûte un bit, sans déplacement ni changement
d'archétype ; une requête qui demande le composant **allumé** ignore les lignes éteintes et
saute en une comparaison les blocs où aucune ne l'est. C'est la forme d'un état qui change
souvent (« au repos », « visible », « actif »). Basculer un commutateur depuis un système est
une écriture déclarée sur ce composant (le bit appartient à son magasin) : elle se fait
pendant le parcours, sans changement différé. **Basculer marque la ligne** pour un type suivi par
ligne, sinon le bloc (confirmé à `frame.md` §3.9, §3.12, pour la ligne) : la marque de ligne du
composant commutateur (ou, pour un type suivi par bloc, la marque du bloc) passe à la version du
nœud, avec les versions de son bloc, de sa colonne et de son type, comme toute écriture ; un
basculement qui ne change rien (allumer une ligne allumée) ne marque rien. Par commande
(`component.enable`, `component.disable`), c'est la version du nœud de frontière. Un lecteur qui
veut publier une entité quand son placement **ou** son appartenance à un ensemble change filtre
sur l'un **ou** l'autre : `AnyRowsChanged<(GlobalPlacement, LatePresented, CpuInterpolated)>`
(un filtre « une de ces marques a bougé », §3.7) ; c'est ce que fait l'extraction de
`frame.md` pour ses deux ensembles.

**Magasin par clé (Q-11).** Un composant déclaré `keyed` ne fait pas partie de l'archétype :
son magasin est un ensemble épars — un tableau dense de `(EntityHandle, T)` et une table de
pages d'index indexée par l'index d'entité (une page d'index occupe une page mémoire de la
machine, lue au démarrage : `page / 4` entrées de 4 octets, soit 4 096 entrées sur des pages
de 16 Kio comme celles de la machine de mesure, 1 024 sur des pages de 4 Kio ; allouée à la
première entité de la page). Ajouter ou retirer coûte O(1) sans déplacer l'entité ;
parcourir est linéaire sur le tableau dense ; lire depuis une autre requête coûte une
lecture de page. C'est la forme de ce qui s'ajoute et se retire souvent (une marque de
dégât reçu, une cible courante) ou n'existe que sur peu d'entités. Les emprunts et la
détection de changement sont les mêmes que pour un magasin dense.

**Disposition.**

- Les composants sont rangés **un tableau par type** (SoA au grain du composant, T-CPU-1) ;
  dans un composant, les champs restent ensemble (`Position { x, y, z }`). La boucle chaude
  sur les tranches d'un bloc se compile **sans contrôle de bornes et en instructions
  vectorielles NEON** (`fmul.4s`, `fadd.4s`, chargements par paires de registres de 128
  bits : constaté dans le code machine de l'essai, §10, toolchain 1.99.1, niveau `apple-m1` ; et
  dans celui du banc préparatoire, tranche brute et tranche suivie, relevé sur `c07be57` en Rust
  1.99.1 à `apple-m2`, pas refait sur le commit mesuré, `bench/prep-ecs/README.md`).
  **Les positions `f64` restent en une colonne** (`[f64; 3]` par ligne), décidé par la mesure
  (Q-ECS7, §12) : à 1 048 576 positions, trois colonnes séparées ne gagnent que 1,10 fois sur
  l'intégration, 1,16 fois sur la distance à un point et rien sur la copie (0,98), **tout dans le
  bruit**. Lue avec DEC-130 (le seuil de 1,3 fois de la demande disparaît : tout gain lisible
  compte), la règle garde l'option en place, la colonne unique, et la remesure au second tour
  `[à mesurer : second tour de prep-ecs, C ; DEC-130]`. À 65 536 positions, qui tiennent dans les
  caches, trois colonnes vont 1,47 fois plus vite sur l'intégration (dans le bruit) et **1,31 fois
  sur la distance, au-delà du bruit**. Si le second tour confirme un gain lisible des trois
  colonnes sur une boucle et de la colonne unique sur une autre, DEC-130 demande de combiner avant
  de choisir : la dérivation offrirait alors les deux dispositions, au choix du composant, avec
  un défaut écrit par la mesure ; d'ici là, aucune disposition « champs séparés ». **À trancher par
  la mesure (TM-E6, §13)** : *défaut* une colonne `[f64; 3]` ; *banc* : le second tour de `prep-ecs`,
  partie C ; *règle* : DEC-130, et la combinaison si chaque disposition gagne sur une boucle.
- Le parcours parallèle donne aux workers des **plages contiguës de blocs** : le nœud d'un
  système rend `k` blocs, l'ordonnanceur en fait une seule plage qu'il coupe en deux à la
  demande (`ordonnanceur.md` §3.7). **C'est lui seul qui découpe** ; ce design ne fixe ni
  taille de lot ni nombre de lots. Ce design ne promet **pas** qu'une plage revienne au même
  worker d'une frame à l'autre, ni que des plages voisines aillent à des cœurs qui partagent
  un cache : sous macOS, un worker n'est attaché à aucun cœur, donc à aucun cache
  (`ordonnanceur.md` §3.7, refus de l'attente 4). Ce qui est stable, ce sont les **blocs** ;
  sous Linux et Windows, où l'on peut épingler, l'ordonnanceur propose le réglage mesuré
  `task.range_affinity` (défaut `off`), conçu sans être mesuré ici.
- Aucun compteur partagé n'est écrit par ligne pendant un parcours : chaque tâche écrit ses
  propres blocs et son propre tampon (§3.8). Ce qui est écrit par un thread et lu par un autre
  pendant une étape (compteurs d'emprunt des magasins, versions de type et de colonne) est
  aligné par `CacheAligned` de `core.md` : une **constante de compilation** de 128 octets sur
  `aarch64` et `x86_64` (un alignement de type ne peut pas varier à l'exécution) ; si la ligne lue
  au démarrage la dépasse, `core.md` le signale (`memory.cache_line_larger`).

### 3.6 La détection de changement

**Les versions.** Une `WorldVersion(u64)` est donnée à chaque **nœud** du graphe d'un pas
(système, barrière, nœud d'application) : rang du nœud dans l'ordre du graphe, à partir de la
base du pas. Elle ne vient ni d'une horloge ni d'un compteur atomique : la même suite de pas
donne les mêmes versions, à 1 comme à 64 workers. Deux nœuds dont les accès se contredisent
sont ordonnés par le graphe : celui qui passe après a une version plus grande. Sur 64 bits,
les versions ne rebouclent pas (2⁶⁴ à un million par seconde : plus de 500 000 ans).
Le rang est le `NodeRank` que donne `TaskContext` (`ordonnanceur.md` §3.7, accepté) ; il change
avec la version du graphe, quand le graphe est recompilé ; comme la base de chaque pas avance
du nombre de nœuds du graphe qui vient de tourner, les versions restent croissantes même quand
le graphe change. La base par pas appartient à la piste, dans l'entrée du lot (`frame.md` §13, accepté).

**Quatre niveaux, un seul mécanisme.** Le premier niveau répond à la contestation B3 : une
décision ne doit pas coûter en proportion du nombre d'archétypes quand rien n'a changé.

| Niveau | Ce qui est gardé | Qui l'écrit | Qui le lit |
|--------|------------------|-------------|-----------|
| **type** | version du dernier changement d'un type de composant ou d'une ressource, dans tout le monde (une valeur atomique de 64 bits par magasin, **sur la ligne de cache de son compteur d'emprunt**, que toute tâche qui touche ce type prend déjà) | toute écriture d'une colonne de ce type **qui a vraiment changé au moins une ligne**, au rendu de l'emprunt du magasin (une écriture par tâche et par type, pas par ligne ; une tranche suivie qui n'a rien changé n'écrit rien) ; **seconde passe (T-ECS-1)** : la tâche **lit d'abord** la version et ne l'écrit que si elle diffère de celle du nœud — toutes les tâches d'un nœud écrivent la même valeur, si bien que la ligne de cache n'est invalidée qu'une fois par nœud et par type, et non une fois par tâche (192 fils sur une même ligne la feraient voyager 192 fois) | l'étape « plan » d'un système, **en premier** : si aucun type lu n'a bougé depuis sa dernière exécution, il ne tourne pas, sans lire une seule colonne |
| colonne | version du dernier changement d'une colonne (un archétype, un type) | idem | la même étape, **seulement** pour les types qui ont bougé ; une requête, pour sauter la colonne |
| bloc | `changed` (dernier changement d'une ligne du bloc), `bulk_changed` (toutes les lignes écrites d'un coup) | la première écriture d'une ligne dans le bloc ; l'écriture d'une tranche entière | une requête filtrée par changement, pour sauter le bloc ; l'extraction, pour sauter un bloc où rien n'a bougé |
| ligne (types suivis par ligne : répliqués, spatiaux, `authored`, déclarés `rows`, ci-dessous) | décalage de 32 bits depuis l'**époque** du bloc (`u64`) | l'écriture d'une ligne, **quand elle la change vraiment** (ci-dessous) | une requête filtrée par changement ; la réplication ; la scène ; l'extraction |

Une ligne a changé depuis `v` si `bulk_changed > v` ou si `époque + décalage > v`. Une **ligne
ajoutée** reçoit une marque d'ajout dans une seconde colonne de décalages, seulement pour les
types qui déclarent qu'on peut filtrer leurs ajouts ; sinon l'ajout se lit au journal de
structure.

**Ce que coûte un pas immobile, maintenant.** Un système réactif compare, à chaque pas, une
version par **type** qu'il lit — pas par colonne. Un pas où rien ne change coûte donc, pour le
monde, `Σ (types lus par chaque système)` lectures atomiques, plus l'appel de « plan » que
l'ordonnanceur fait de toute façon (budget **proposé** par `ordonnanceur.md` §3.8 : de l'ordre de
10 ns par nœud, non mesuré) :
200 systèmes qui lisent chacun trois types font 600 lectures, **indépendamment du nombre
d'archétypes, de blocs et d'entités** (D16). On ne descend aux colonnes que pour un type qui a
bougé, et aux blocs que pour une colonne qui a bougé.

**Écrire, sans rendre tout « changé » à ceux qui suivent** (contestation B2). La boucle par
tranches est la forme des systèmes les plus chauds ; si elle marquait tout le bloc, un bloc où
une ligne sur cent bouge paraîtrait entièrement changé à la propagation, à l'extraction, à la
réplication et à la scène. Trois formes d'écriture, et la règle qui choisit :

| Forme | Ce qu'elle marque | Coût à l'écriture | Quand |
|-------|-------------------|-------------------|-------|
| **tranche suivie** (`write_tracked`, la forme par défaut des tranches) | pour un type suivi ligne par ligne, chaque ligne **dont la valeur a changé** : la boucle compare l'ancienne et la nouvelle valeur et pose la marque par une sélection sans branche (`marque = si différent { version } sinon { marque }`), qui se vectorise (constaté dans le code machine du banc préparatoire pour `Position` et pour une pose `f64` avec quaternion, à condition de comparer les champs sans court-circuit et les motifs de bits) ; pour un type suivi par bloc, le bloc, et seulement si une ligne a changé | une comparaison et une sélection par ligne, 4 octets de marques lus et écrits (type suivi par ligne) ; une écriture du compteur du bloc. Mesuré (Q-ECS3, 1 000 000 de lignes, blocs de 64 Kio) : 0,89 à 0,93 ns par ligne, 1,16 à 1,27 fois la tranche brute, dans le bruit | toute boucle par tranches, sauf déclaration contraire |
| **suites allumées** (sous un filtre de commutateur, `Enabled<T>`) | seulement les lignes des suites allumées, chacune en tranche suivie | idem, sur les seules suites ; le parcours des bits saute les mots à zéro. Mesuré (Q-ECS3, dans son meilleur cas : bits allumés exactement sur les lignes mobiles) : à 1 % de lignes mobiles, 0,157 ns par ligne du monde, 0,17 fois la tranche suivie, au-delà du bruit | une population où mobiles et immobiles partagent un bloc (le cas ordinaire) |
| tranche brute (`write_all`, déclarée) | tout le bloc, en une écriture (`bulk_changed`) | une écriture par bloc | quand l'auteur sait que toutes les lignes changent (un compteur qui s'incrémente partout) ; jamais par défaut |

**Ce que rend `slices_mut` sous `Enabled<T>`.** Une tranche est contiguë ; des lignes éteintes ne
le sont pas. Sous un filtre de commutateur, la requête ne rend donc **pas** une tranche par
bloc, mais une tranche **par suite de lignes allumées consécutives** (`for_each_run`) : le mot
de bits du bloc est lu 64 lignes à la fois, une suite commence au premier bit allumé et finit
au premier bit éteint (deux instructions de comptage de zéros par suite). Un bloc entièrement
allumé est une seule suite ; un bloc éteint n'est pas lu. Ligne par ligne (`for_each`), les
lignes éteintes sont sautées.

**Ce que gagne celui qui lit ensuite.** Avec 1 % de lignes mobiles réparties dans tous les blocs,
la tranche suivie marque 1 % des lignes ; la propagation, l'extraction et la réplication ne
voient que celles-là (leur coût est en `O(blocs changés + lignes marquées)`). Un corps au repos
dont la boucle récrit la même valeur n'est pas marqué. Ce que coûte la comparaison à l'écriture
et ce qu'elle fait gagner en aval, à 1 %, 10 % et 100 % de lignes modifiées, est **mesuré**
(Q-ECS3, §12, machine pas au repos). La règle d'origine de la demande (écrite avant DEC-130, qui la
remplace : voir la fin de ce paragraphe) disait : la tranche suivie est la forme
par défaut si son écrivain coûte au plus 10 % de plus que la tranche brute, ou si écrivain et
lecteur aval coûtent moins ensemble à 1 % et à 10 % ; **« sinon, la tranche brute reste la forme
par défaut »**. Mesuré : son écrivain coûte 1,16 et 1,21 fois la tranche brute, la somme 1,21 et
1,66 fois ; les médianes manquent les deux conditions, mais **tout est dans le bruit**. Lue à la
lettre, sur les médianes, la règle donnerait donc la tranche brute par défaut. **Ce design la
renverse** et garde la tranche suivie par défaut, lecture de l'architecte soumise au mainteneur
(question 7 ; DEC-128 l'a retenu, et DEC-130 donne la même lecture : un écart dans le bruit garde
l'option en place et se remesure ; au second tour, la forme dont écrivain plus lecteur aval coûte
le moins au-delà du bruit sera le défaut, sans le seuil de 10 % : **c'est la règle qui décide** ;
**à trancher par la mesure, TM-E3 du §13** : défaut la tranche suivie, second tour de `prep-ecs`, B2) : DEC-103 interdit de trancher sur un écart dans le bruit, et la tranche brute par
défaut marquerait tout bloc touché comme changé, ce qui ferait payer les objets immobiles à tous
les lecteurs en aval (§11, alternative rejetée) ; or le lecteur aval du banc copiait les lignes
dans un tampon, ce qui coûte moins que de lire les marques (à 1 %, 0,38 ns par ligne pour la
tranche brute qui copie tout, 0,48 pour la tranche suivie) : le banc ne mesurait pas ce que la
tranche suivie fait gagner ; la propagation, l'extraction et la
réplication font bien plus par ligne qu'une copie, et c'est leur coût que la tranche suivie évite :
`bench/ecs-changement` le mesurera. À 100 % de lignes changées, la tranche suivie coûte 0,195 ns
de plus par ligne à l'écriture (1,27 fois, dans le bruit), et écrivain plus lecteur 2,69 fois la
tranche brute, au-delà du bruit : c'est le cas où l'auteur déclare `write_all`.

**Ce qui est suivi ligne par ligne, et ce qui l'est par bloc** (Q-ECS3, partie 2, et question 3
du mainteneur, DEC-108). La marque par ligne n'est le défaut que si elle coûte au plus 10 % de plus
que l'écriture sans marques (lue avec DEC-130 : que si l'écriture sans marques ne la bat pas
au-delà du bruit ; même conclusion ici). Mesuré : l'écriture ligne par ligne coûte 1,74, **3,11** et 2,04 fois
l'écriture sans marques à 1 %, 10 % et 100 % de lignes changées (au-delà du bruit à 10 % : une
branche par ligne, imprévisible quand une ligne sur dix change), et la tranche suivie, qui pose
aussi les marques de ligne, 1,20 à 1,25 fois (dans le bruit). La condition du mainteneur n'est pas
tenue : **`ecs.change.default_tracking` vaut `chunks`** (réponse (b) de sa question 3). Sont suivis
**ligne par ligne d'office** :

- tout type déclaré `replicated` (§3.13 : la réplication compare chaque ligne à la version
  acquittée), **dans un build qui a l'option `replication`** (que le module réseau active,
  §3.17) ; sans elle, un jeu solo ne paie pas ces marques, et le drapeau reste une donnée
  statique ;
- tout type déclaré `predicted`, dans un build qui a l'option `rollback` (§3.17 : la photo du
  pas ne copie que les lignes marquées) ;
- les types spatiaux du monde (`Placement`, `GlobalPlacement`, `ParentLink`, §3.12), que la
  propagation et l'extraction suivent ligne par ligne ;
- tout type de rôle `authored` (§3.2) : ce que la scène écrit dans ses documents (§3.15). Ainsi
  la sauvegarde et la mise à jour du document en jeu dans l'éditeur ne s'occupent toujours que de
  l'objet qui a changé, comme la question 3 l'a promis au mainteneur. Ce que cela coûte : 4 octets
  par ligne et par composant `authored` (pour 1 000 000 d'objets à quatre composants `authored`,
  16 Mo) ; à l'écriture, rien de plus pour une commande ou l'éditeur, qui écrivent ligne par ligne
  et peu ; pour un système qui écrit un type `authored` par tranche, le prix de la tranche suivie,
  1,20 à 1,25 fois l'écriture sans marques (Q-ECS3, dans le bruit). Les données que les systèmes
  récrivent à chaque pas sont d'ordinaire `runtime` ou `derived`, suivies par bloc ;
- tout type déclaré `tracking = rows` par son auteur ; c'est ce que `frame.md` doit déclarer pour
  les types qu'il filtre par `AnyRowsChanged` (§13, « Demandes nées de `prep-ecs` »).

La dérivation **refuse** `tracking = "chunks"` sur un type `replicated`, `predicted`, spatial ou `authored`,
avec un message qui dit pourquoi (test de compilation refusée, L6). Les autres types n'ont que des
marques de bloc : 4 octets de moins par ligne, et une écriture qui ne paie aucune marque de ligne ;
un lecteur filtré voit le bloc changé en entier, ce qui ne coûte qu'à un lecteur qui aurait voulu la
ligne, et celui-là la déclare.

**Ligne par ligne** (`TrackedMut<T>`), la marque n'est posée que si l'accès en écriture est
réellement pris (déréférencement mutable) ; `set_if_changed(value)` compare avant d'écrire. Un
type déclaré `tracking = chunks` (le défaut) n'a pas de colonne de marques (4 octets de moins par
ligne) : l'accès ligne par ligne ne pose que la marque du bloc, ses lecteurs filtrés voient tout
le bloc comme changé, ce qui ne convient qu'à des données que personne ne suit ligne par ligne en
aval.

**Pas de passe périodique (D15, D16).** Quand une écriture tombe à plus de 2³² versions de
l'époque de son bloc, le bloc **se rebase**, une fois, au moment de cette écriture : la nouvelle
époque est `version − 2³¹` ; les décalages des lignes changées dans les 2³¹ dernières versions
sont recalculés exactement, les plus anciens sont ramenés à zéro. Coût : une passe sur les
lignes **de ce bloc**, au plus une fois par 2³¹ versions et par bloc écrit ; un bloc jamais
écrit n'est jamais touché. Aucun changement n'est perdu (pas de faux négatif) ; un lecteur qui
n'a pas tourné depuis plus de 2³¹ versions voit le bloc comme changé (faux positif admis).
`bevy_ecs` 0.20.1 garde des marques de 32 bits et repasse sur **toutes** à intervalle
(`check_change_ticks`, `CHECK_TICK_THRESHOLD` = 518 400 000, lu dans son source) : ce coût
proportionnel au monde n'existe pas ici. Essai à l'appui (§10).

**L'activation des systèmes** (accord avec `frame.md` §3.10). Chaque système a une activation,
déduite de ce qu'il déclare :

| Activation | Comment elle est obtenue | Ce que fait « plan » |
|------------|--------------------------|----------------------|
| **sur changement** (défaut) | le système ne lit que des données dont le monde suit les versions | zéro plage si aucun type lu n'a bougé depuis sa dernière exécution |
| **à chaque pas** | le système lit une ressource déclarée `changes_every_step` — l'horloge du pas de `frame.md` (`SimClock`) l'est ; le monde ne connaît que la propriété, pas la crate qui la définit | ses plages, à chaque pas |
| **à une échéance** | le système reçoit le paramètre `WakeAt`, où il pose le pas où il veut être rappelé ; la plus proche échéance de tous les systèmes est réduite en fin de pas pour `frame.md` | zéro plage avant l'échéance, sauf si un type lu a bougé |
| `always` (déclaré) | un système sans entrée qui doit tourner à chaque passage | ses plages, toujours ; il garde la piste éveillée |

**« Le pas a-t-il écrit ? » sans compteur partagé** (`frame.md` §3.10). La première passe
proposait une version « dernière écriture » par monde, posée par toute tâche qui écrit : une
ligne de cache que toutes les tâches de tous les systèmes se seraient disputée. Elle est retirée.
À la place, `World::written_in(pas, nœuds exécutés) -> bool`, appelée par le nœud de bilan
(exclusif) :

- `pas` est la plage de versions du pas (de sa base à la base plus le nombre de nœuds du graphe) ;
  `nœuds exécutés` est l'ensemble de bits que rend le bilan de l'ordonnanceur (`RunReport`) ;
- pour chaque nœud exécuté, la liste de ses **types écrits** (tirée de ses accès à la compilation
  du graphe, rangée dans un tableau plat) ; pour chacun, une lecture de la version de type :
  est-elle dans la plage du pas ? Le premier « oui » arrête la recherche ;
- plus la tête du journal de structure (un point d'application a-t-il appliqué quelque chose ?)
  et les versions des ressources écrites par les nœuds exclusifs (horloge exclue : `SimClock`
  change à chaque pas et ne compte pas comme une écriture du jeu).

Coût : O(types écrits par les nœuds exécutés), au pire quelques centaines de lectures, à une
barrière ; **aucune écriture partagée de plus pendant les tâches** : la version de type est
écrite par une tâche qui a vraiment changé une ligne, sur la ligne de cache du compteur
d'emprunt de ce magasin qu'elle vient de prendre. Un système qui récrit les mêmes valeurs par
une tranche suivie n'écrit pas la version : le pas reste « sans écriture », et la piste peut
s'endormir. `World::change_counter` de la première passe disparaît.

**Le journal de structure.** Chaque point d'application ajoute, pour chaque changement de
structure, un enregistrement de 16 octets `{ entity: EntityHandle (8), key: u16 (type ajouté ou
retiré ; aucun pour une création ou une destruction), kind: u8, réserve: u8, node: u32 (rang du
nœud qui l'a appliqué) }` ; sa version est la base du pas plus `node`, sans la stocker.

**Un segment par pas, jamais coupé à l'intérieur d'un pas** (correction de la relecture de
conformité : un anneau fixe de 65 536 enregistrements débordait dans un seul pas du banc
`bench/ecs-structure`, qui en produit au moins 200 000). Le journal est une suite de segments,
un par pas, chacun un `FrameBuffer` à capacité gardée :

- **dans un pas**, le segment grandit autant qu'il faut ; il ne perd jamais rien. Les lecteurs
  du même pas — les réactions de la phase `react`, `RowsAdded`/`Created`, le nœud de bilan — lisent
  donc toujours tout, quel que soit le débit ; en régime établi, la capacité gardée suffit et
  rien n'est alloué (C-2 compte la croissance au-delà du plus haut niveau) ;
- **d'un pas à l'autre**, on garde les `ecs.log.retained_ticks` derniers segments, et au plus
  `ecs.log.max_bytes` octets en tout : au-delà, les segments **les plus anciens** sont rendus
  (le segment du pas en cours, jamais). Un lecteur hors du pas (la scène au lot de service, la
  réplication, `world.change.list`) qui demande une version plus ancienne que le plus vieux
  segment reçoit un **trou** (première et dernière version perdues), jamais un silence, refait
  un parcours complet, et le trou est compté (`log_gaps` dans `world.status`) ;
- un pas qui, à lui seul, dépasse `ecs.log.max_bytes` est gardé quand même jusqu'à la fin de
  ses lecteurs du pas, et compté ; il est rendu dès le pas suivant.

Test : `log_overflow_keeps_step_readers_exact` (100 000 créations et destructions par pas avec
une borne de mémoire minuscule : les réactions du pas voient chaque enregistrement ; un lecteur
d'un pas plus ancien reçoit un trou compté). Lecteurs : la scène, la réplication, les
réactions, l'extraction, les commandes `world.change.list`.

**Les réactions** (ce qui remplace les observateurs de Mass et les rappels de création de
l'objet géré) sont des systèmes ordinaires qui lisent le journal de structure filtré par
type (`RowsAdded<K>`, `RowsRemoved<K>`, `Created`, `Destroyed`). Elles tournent après le point
d'application, dans l'ordre du graphe, en parallèle si leurs accès le permettent. Aucun rappel
n'est appelé au milieu de l'application : rien ne peut y voir un état partiel (CL-9, CL-17).

**Les observateurs de débogage ne changent jamais la simulation** (seconde passe, DEC-144,
`etude-debug.md` §4, point 5). Un inspecteur, un abonnement `component.changed`, une vue de
débogage lisent les changements **sans devenir des lecteurs du jeu** : un observateur garde son
propre curseur (une version), lit les marques de ligne et le journal de structure au nœud de
lecture de la frontière (par la part du stockage, §3.16 et amendement 26 point 1), en partagé, et n'écrit **rien** — ni marque, ni
version de type, ni curseur d'un système. Il ne réveille aucun système, n'en endort aucun, et ne
change ni l'ordre ni le découpage ; il ne force pas non plus le suivi par ligne d'un type suivi par
bloc (il voit alors les blocs changés, ce que `component.describe` dit). Test
`observer_changes_nothing` (L4) : la même partie de 200 pas, avec et sans trois observateurs sur
tous les types, donne la même empreinte `layout` à chaque pas et les mêmes comptes d'exécution par
système ; ce qu'un outil de débogage **écrit** passe par une commande, donc par le relevé, et se
rejoue.

### 3.7 Les requêtes

Une requête déclare ce qu'elle lit (`&T`), écrit (`&mut T`), demande en option
(`Option<&T>`), exige (`With<T>`) ou exclut (`Without<T>`), filtre par changement
(`RowsChanged<T>`, `RowsAdded<T>`, et `AnyRowsChanged<(A, B, …)>` quand une seule des marques
suffit) ou par commutateur (`Enabled<T>`). C'est un vrai type,
`Query<'w, D, F>` (§3.9) : ses accès se lisent par un trait, au moment où le système est
construit.

- **Correspondance.** La requête garde la liste des archétypes qui correspondent, mise à jour
  par le **numéro d'archétype** : à chaque parcours, seuls les archétypes créés depuis le
  dernier sont testés (une opération sur les ensembles de bits). Aucune recherche par nom.
- **Parcours séquentiel**, par bloc : `for_each_chunk` rend, pour chaque bloc, les tranches des
  colonnes demandées, de même longueur, et une écriture **suivie** (§3.6) ; sous `Enabled<T>`,
  `for_each_run` rend une tranche par suite de lignes allumées ; `for_each` va ligne par ligne
  (`TrackedMut<T>`) ; `for_each_changed` ne voit que les lignes marquées depuis la dernière exécution,
  en sautant types, colonnes et blocs.
- **Parcours parallèle : c'est l'ordonnanceur qui découpe** (point A5). L'étape « plan » du
  système rend le nombre de **blocs** de la requête, dans l'ordre de la requête (archétype,
  puis bloc). L'ordonnanceur en fait une plage qu'il coupe à la demande selon ses propres
  réglages (`task.min_blocks_per_batch`, `task.batches_per_participant`, `ordonnanceur.md`
  §3.7), et l'étape « run » reçoit une plage de blocs. Le monde n'a plus de réglage de
  découpage : `ecs.parallel.min_rows_per_task` et `ecs.parallel.max_tasks_per_worker` de la
  première passe sont retirés. Un bloc de petit archétype compte comme un bloc même s'il est
  partiel ; le plan peut dire, en plus, le nombre de lignes occupées (§3.9). La partie E de
  `prep-ecs` (transmise à `ordonnanceur.md`, §12) n'a lu aucun écart hors du bruit entre lots
  de 1 à 16 blocs ni entre plages contiguës et blocs entrelacés : rien ne change ici.
- **Lecture par handle** (`get(entity)`, `get_mut(entity)`) : la table des entités, la table
  archétype → colonne du magasin, le bloc, la ligne (§3.11). Une écriture par handle exige
  un accès en écriture déclaré au type ; elle emprunte le bloc de la ligne, sans attente.
- **Ordre de parcours** : archétypes dans leur ordre de création, blocs dans l'ordre, lignes
  dans l'ordre. Il ne dépend que de la suite des changements appliqués (§3.8, invariance).

### 3.8 Les changements de structure différés (T-CPU-8, EX-19)

Pendant les systèmes, aucun ne change la structure du monde : il **enregistre** ses
changements. Ils sont appliqués en lot par les nœuds d'application du pas (ci-dessous).

**Enregistrer.** Un système qui crée, détruit, ajoute ou retire déclare le paramètre
`DeferredWriter` (accès `Structural`, §3.9). Depuis DEC-136, sa déclaration peut dire **ce qu'il
touche** : les types qu'il crée, ajoute ou retire, et un filtre des entités qu'il peut détruire
(attribut `#[system(touches(A, B), destroys_with(C))]`, porté par le descripteur du système comme ses autres accès, §3.9) ; sans
cette précision, il compte comme touchant tous les types. Seule la portée `all` d'un monde qui
prédit s'en sert (§3.17.2) : dans un tel monde, L10 branche au nœud de plan un contrôle des
enregistrements (`RecordCheck`, §3.17.1) qui vérifie qu'un enregistrement reste dans ce que son
système a déclaré ; ailleurs, rien n'est branché et rien n'est lu. Sa tâche y écrit, sans aucune opération partagée :

- une suite d'enregistrements de taille fixe : `Create { pending }`, `Destroy { entity }`,
  `Add { target, key }`, `Remove { entity, key }`, `SetRef { entity, key, field, pending }`
  (ranger une entité en attente dans le champ d'une autre) ; basculer un commutateur n'en est
  pas un : c'est une écriture (§3.5) ;
- les **valeurs** à insérer, dans une file typée par type de composant, dans l'ordre
  d'enregistrement ;
- et les **arguments des commandes** que le système envoie (`frame.md` §3.7, tour d'accord,
  point 5), dans une file typée par commande (`FrameBuffer<C::Args>`), avec la même clé d'ordre :
  c'est le même paramètre qui les porte ; `CommandSender` de la première écriture de
  `commandes.md` n'est pas un second paramètre, c'est `DeferredWriter::send`.

**Où vivent ces tampons.** Dans le monde, et non dans l'état du système : les nœuds
d'application et la barrière de frontière (qui vide les commandes) doivent les atteindre, et
un nœud ne peut pas atteindre l'état d'un autre nœud. Le monde tient, par système qui déclare
`DeferredWriter` :

- une **voie par participant** de l'ordonnanceur (une voie est un tampon : enregistrements,
  et une cellule par type de valeur ou de commande, créée au premier usage) ; c'est un
  **rangement**, pas une réduction : l'ordre ne se lit jamais dans les voies ;
- une **sortie rangée par bloc** (`BlockOutput` de `ordonnanceur.md` §3.18) : une case par
  bloc du plan, où le lot qui traite ce bloc écrit où sont ses enregistrements (participant,
  début, fin, dans chaque file de la voie). Elle est rangée **dans le monde** (`WorldCells`),
  pas dans l'état du nœud du système, pour la même raison que les voies : le nœud de plan et le
  nœud de frontière du pas suivant doivent la lire.

Le nombre de voies suit le nombre de participants lu au démarrage ; une voie de plus est créée
(et comptée par C-2) quand la règle des workers en ajoute un, puis gardée. Une tâche emprunte
la voie de son participant en exclusif, sans attente (un participant ne fait qu'une tâche à la
fois) ; chaque file garde sa capacité (`FrameBuffer`, `recycle` à l'application). En régime
établi, enregistrer n'alloue rien.

**L'ordre d'application, fixé sans clé fournie par l'auteur : rang de bloc, jamais rang de
lot.** La clé d'un enregistrement est `(rang du système dans le graphe, rang du bloc dans le
plan du système, ligne dans le bloc, rang de l'enregistrement pour cette ligne)` — la clé que
`ordonnanceur.md` §3.18 écrit « rang du nœud, rang du bloc, rang dans la tâche ». La ligne est
celle que la tâche traitait quand elle a enregistré : le paramètre `DeferredWriter` ne s'obtient que
par la vue d'un bloc ou d'une ligne, qui la connaît ; un système à un seul élément (sans
requête) a un seul bloc et la ligne zéro. Le nœud de plan lit les cases de la sortie rangée
**dans l'ordre des blocs**, et dans chaque case les enregistrements dans l'ordre où la tâche
les a écrits : il n'y a **rien à trier ni à fusionner**. Une tâche écrit les enregistrements
d'un bloc dans l'ordre de ses lignes ; si elle s'en écarte (une boucle à rebours), sa case le
note et ce bloc se trie avant l'application (tri par paquets sur la clé, dans l'arène de
tâche).

**Les commandes qu'un système envoie, et ce que lit la frontière du pas suivant.**
`DeferredWriter::send::<C>(args)` range `args` dans la file de `C` de la voie du participant, et
note sa place dans la case du bloc en cours, comme un enregistrement de structure ; la clé est
la même (rang du système, rang de bloc, ligne dans le bloc, rang de l'enregistrement), donc les
commandes et les changements d'un même système gardent leur ordre relatif. Le point
d'application qui suit le système **ne touche pas** aux files de commandes : il rejoue la
structure et laisse les commandes en place. Au **nœud 1 du pas suivant** (frontière, exclusif),
`World::drain_sent_commands(sink)` parcourt les systèmes par rang, puis leurs cases dans l'ordre
des blocs, et pour chaque commande appelle la fonction de vidage monomorphisée de `C`, inscrite à
la déclaration de la commande (`commandes.md`), avec `&C::Args` : elle exécute la commande sur
`&mut World`, sans sérialisation et sans effacement de type par valeur. Puis les files se
vident sans rendre leur capacité. Une commande qu'un système n'a pas le droit d'envoyer (par
exemple `setting.*`, tour d'accord, point 5) est refusée **à la compilation** : la déclaration de
la commande porte une constante « envoyable par un système », et `send` la vérifie par une
assertion évaluée à la compilation (bloc `const`, stable depuis Rust 1.79) ; l'erreur montre la
règle et l'appel fautif, avec le type de la commande.
Ainsi toutes les commandes envoyées au pas k sont appliquées au nœud 1 du pas k+1, avant les
commandes des surfaces, dans un ordre qui ne dépend ni des workers ni du découpage.

**Invariance : le monde est le même quelle que soit la machine** (point A2). La clé ne
contient ni le worker, ni le rang du lot : le regroupement des blocs en lots, et qui prend
quel lot, ne changent pas l'ordre de lecture. Et le **rang de bloc** ne fait pas dépendre
l'ordre de la taille des blocs : le plan range ses blocs archétype par archétype (dans l'ordre
des archétypes de la requête), et dans un archétype dans l'ordre des lignes ; l'ordre
« (rang de bloc, ligne dans le bloc) » est donc exactement l'ordre « (rang de l'archétype,
ligne dans l'archétype) », quelle que soit la taille des blocs — seules les valeurs de la clé
changent, pas l'ordre qu'elle donne. Or :

- le rang du système vient du graphe, qui ne dépend que des déclarations (`ordonnanceur.md`
  §3.7 : l'ordre des conflits est l'ordre de déclaration) ;
- le rang des archétypes est leur ordre de création, et les lignes leur ordre dans
  l'archétype ; les deux ne dépendent que de la suite des changements appliqués, pas de la
  taille des blocs (un bloc n'est qu'un rangement des lignes) ;
- les handles des entités créées sont donnés à l'application, dans cet ordre (§3.3).

Donc la taille des blocs, le nombre de workers et le découpage en lots — trois valeurs qui
suivent la machine (DEC-105) — **ne changent pas le monde**. Deux limites, écrites :

1. Une **réduction en flottants** dont le résultat entre dans le monde (une somme sur toutes les
   lignes) dépend de l'ordre des additions. La sortie rangée par bloc de `ordonnanceur.md`
   suffit pour qu'elle ne dépende ni des workers ni des lots ; mais une somme « bloc par bloc,
   puis les blocs dans l'ordre » dépendrait encore de la **taille des blocs**, qui suit la
   machine (§3.5, DEC-105). Le monde fournit donc `ReduceInOrder`, une somme **par paires
   alignées sur le rang de ligne** : l'arbre des additions est fixé par les seuls rangs de
   ligne dans l'archétype (la ligne 2i s'ajoute à la ligne 2i+1, puis les paires deux à deux,
   et ainsi de suite ; une ligne absente ou filtrée laisse passer l'autre branche sans
   addition). Comme un bloc a un nombre de lignes en puissance de deux et commence à un
   multiple de ce nombre (§3.5), **chaque bloc calcule exactement un nœud de cet arbre** ; il
   l'écrit dans sa case de la sortie rangée ; le nœud suivant lit les cases dans l'ordre des
   blocs et finit l'arbre au-dessus, puis additionne les archétypes dans leur ordre. Le résultat
   est le même au bit près pour toute taille de bloc, tout nombre de workers, tout découpage.
   Deux gains de plus : l'erreur d'arrondi croît comme log₂ n au lieu de n (somme par paires) ;
   et l'addition de voisins se vectorise. **Mesuré** (Q-ECS11, §12) : le résultat est le même au
   bit près aux deux tailles de bloc extrêmes (16 et 256 Kio), à 1 et à 8 threads, sur 1 000 000
   et 4 000 000 de lignes ; écrit **niveau par niveau** (l'addition des voisins de chaque niveau,
   que le compilateur vectorise par un chargement désentrelacé et une addition verticale, `ld2.4s`
   puis `fadd.4s` ; l'addition par paires `faddp` n'apparaît pas, pour le même résultat ; code
   machine relu sur `c07be57` en Rust 1.99.1, pas sur le commit mesuré), il coûte
   0,115 à 0,137 ns par ligne sur un thread, **0,13 à 0,15 fois** la somme en suite (0,90 à 0,94 ns,
   qui ne se vectorise pas), au-delà du bruit ; écrit par moitiés récursives, 5,0 ns par ligne, et
   cette écriture est écartée. Erreur relative à la somme exacte : à 1 000 000 de lignes,
   2,3·10⁻⁷ pour les paires, contre 2,9·10⁻⁸ et 1,7·10⁻⁷ pour la somme en suite (selon la taille
   des blocs) : les paires n'y sont **pas** plus justes ; à 4 000 000, 7,5·10⁻⁷ contre 9,0·10⁻⁶
   et 1,0·10⁻⁵, douze fois mieux, sur une seule série de données. La somme en suite, elle, change
   avec la taille des blocs. `ReduceInOrder` est donc la somme par paires niveau par niveau : la
   seule des trois qui ne dépende pas des blocs, et la plus rapide ; pour la justesse, la mesure
   ne permet de dire que « du même ordre ou mieux », selon la taille.
   Il n'y a plus de taille de paquet à fixer (l'ancienne constante `REDUCTION_ROWS` disparaît).
   Une réduction de flottants écrite à la main dans un `WorkerLocal` de `ordonnanceur.md`
   n'a pas cette garantie et ne doit pas écrire dans le monde : le test d'invariance la trouve.
2. Les **mathématiques** d'une machine à l'autre : une même suite d'opérations donne le même
   résultat sur la même cible ; d'une architecture à l'autre, seulement avec la voie
   déterministe de `t3dd_math` (`math.deterministic`, `core.md`).

Test : la même suite de pas, avec deux tailles de bloc (la plus petite et la plus grande
admises) et à 1, 2, 3, 8 et 64 participants, donne la **même empreinte `layout`** à chaque pas
(§3.16, §12). L'empreinte `layout` ne dépend de rien de la machine : elle range les entités par
index, les composants par nom stable et les lignes par leur rang dans l'archétype ; elle ne lit
ni la taille des blocs, ni les clés de type, ni les adresses.

**Appliquer : trois nœuds, dans le graphe du pas** (forme R1, accordée avec
`ordonnanceur.md` et `frame.md`) :

1. **Plan** — nœud **exclusif** (une barrière : aucun autre nœud du pas ne tourne) : dans
   l'ordre de la clé, pour chaque enregistrement, l'archétype de destination (par l'arête
   gardée, §3.5), la ligne de destination, la suite des retraits par échange qu'il provoque, et
   les handles des entités en attente. Il produit, **pour chaque magasin concerné**, sa liste de
   déplacements (`FrameBuffer` rangé dans le monde, une cellule par magasin), avec pour chaque
   valeur à pousser sa voie d'origine ; et, pour la table des entités, la liste des nouvelles
   positions. Une entité créée puis détruite dans le même pas ne touche aucun magasin.
2. **Données** — **un nœud par magasin concerné**, en parallèle : chacun prend **son** magasin en
   exclusif (un emprunt sans attente) et les files de **son** type dans les voies, puis rejoue
   sa liste — déplacer une ligne d'une colonne à une autre (`<[T]>::get_disjoint_mut`), retirer
   par échange, pousser une valeur prise, dans l'ordre, dans la file de sa voie. Les références
   d'entités en attente que portent les valeurs sont remplacées au passage (réflexion, genre
   `entity_ref`). Comme chaque magasin rejoue la même suite d'échanges pour un archétype donné,
   les lignes restent alignées. Un nœud de magasin sans déplacement a un plan nul et ne coûte
   que l'appel de son plan. Le plan d'un nœud de magasin rend un bloc et, comme estimation de son
   coût, le **nombre de déplacements** (`WorkPlan { blocks: 1, rows: Some(déplacements) }`,
   accepté par `ordonnanceur.md` `13a337d`) : c'est l'ordonnanceur, seul à découper (A5), qui
   décide de réveiller des workers ou d'enchaîner les petits nœuds sur le même worker. Sa règle
   (`ordonnanceur.md` `0430d6e`, §3.20) : un nœud d'un seul bloc **n'est jamais coupé** ; des
   nœuds prêts ensemble sont enchaînés sans réveil tant que leur coût estimé (déplacements ×
   coût par ligne qu'il apprend sur cette machine) reste sous `task.wake_worth_ratio` fois le
   coût d'un réveil étalonné, et répartis au-delà. La
   première écriture de ce design avait un seuil à lui (`ecs.apply.parallel_min_moves`, 1 024
   « à mesurer ») ; il est retiré : un nombre mesuré sur une seule machine n'aurait rien dit des
   autres (DEC-105).
3. **Entités et journal** — nœud **exclusif** : nouvelles positions dans la table des entités,
   générations des destructions, index des identités stables, journal de structure, compteur
   de changements du monde.

Mass applique ses commandes en série sur le thread de jeu (`OBJ-F22`) ; ici, seuls les deux
nœuds exclusifs sont séquentiels, et ni l'un ni l'autre ne touche une donnée de composant. Le
coût de chaque nœud se mesure (`bench/ecs-structure`, banc annoncé).

**Visibilité (EX-19).** Un changement enregistré au pas k devient visible à tout nœud qui suit
le nœud « entités et journal » du pas k. Par défaut, le graphe d'un pas (`frame.md`) n'a qu'un
point d'application, après tous les systèmes : un changement est visible au pas k+1 et aux
réactions de la fin du pas k. Un graphe qui veut un point de plus en ajoute un : c'est la même
suite de trois nœuds.

**L'accès exclusif et ce qui reste au conducteur.** Un nœud exclusif reçoit `&mut World` :
l'entrée possédée du lot (`frame.md`), en exclusif. Comme les nœuds de systèmes tiennent la
possession partagée de `WorldCells` (§3.9), `&mut World` ne donne pas `Arc::get_mut` ; ses
méthodes prennent en exclusif, sans attente, chaque cellule qu'elles touchent (un magasin, une
voie, la table des entités) — ce qui réussit toujours à une barrière, puisque aucun autre
nœud ne tourne ; sinon elles rendent `EcsError::Busy`, un défaut d'ordonnancement nommé, jamais
une course. **Restent au lot de service**, entre deux lots de pas, sur les workers et jamais
sur le conducteur (`frame.md` §3.8, nœuds S1 à S6) : la création et la destruction d'un monde
(S2), l'allumage et l'extinction d'un module (S3 ; ils changent le graphe), `World::trim` (S5),
la liaison d'un graphe compilé, où se prennent les `StorageShare` (temps 2 : S6 pour une piste
qui tourne, S2 pour une piste qui naît, §3.9), et son installation (S6), le regel du registre des
types (P7).

**Accès immédiat.** Dans un nœud exclusif — la barrière de frontière (commandes), un système
`exclusive`, le chargement — `World::create_now`, `insert_now`, `destroy_now` changent la structure
tout de suite, sans tampon : rien d'autre ne tourne.

**Chargement en masse sous budget (EX-31, pour `scene.md` §3.11, §3.12).** Un `CreationBatch` se
remplit **hors de la frame** (travail de fond du chargeur), puis s'applique dans un nœud
exclusif qui tient le monde — le nœud de frontière (`frame.md` §3.7, 1e) ou un nœud du lot de
service (`frame.md` §3.8) —, en plusieurs pas si besoin. Ce qu'il porte :

- des **sections**, une par archétype : l'ensemble trié des types, et une **colonne détachée**
  par type (ci-dessous), remplie par copie de lignes ;
- les **handles** des entités, réservés d'avance en bloc (§3.3, `reserve_entities`), une par
  ligne de section ; ou, à défaut, des handles pris à l'application (un lot sans références
  entre ses objets) ;
- une **table des groupes** : chaque groupe est une suite de plages (section, première ligne,
  nombre de lignes), dans l'ordre où elles s'appliquent (parents avant enfants). Un groupe — un
  objet et son sous-arbre, ou un ensemble que la scène déclare — **ne se coupe jamais**.

**L'origine d'un lot** (DEC-136). Celui qui applique un lot dit d'où il vient
(`BatchOrigin`) :

- `Service { owner }` pour un service dont l'état vit hors du monde, `owner` étant le nom du
  module tel que l'annuaire le connaît (`ModuleName`, `t3dd_base`, `core.md` §4). C'est le cas
  des lots de la scène, qu'ils soient appliqués au nœud S4 du lot de service (un chargement) ou
  à l'étape (e) du nœud 1 de la frontière (les paquets de projection et les éditions venus d'une
  autre piste, `frame.md` §3.7) : `owner = scene` ;
- `World` pour un lot du jeu (un préfabriqué, une vague d'ennemis), rempli dans le pas à partir
  du monde ;
- `Cell { cell, version }` (troisième passe, DEC-195, T-MON-5) pour le contenu d'autorité d'une
  cellule de monde : une fonction pure de l'empreinte de la cellule et de son écart, entrée par un
  événement daté comme une commande, coupée par des comptes comme un lot `World`, rejouée par le
  retour en arrière **sans faire monter le plancher** (§3.22.2).

**L'origine passe par l'observateur de structure, pas par le journal** (seconde passe, remarque
R-b de la dernière relecture : la première écriture rangeait une entrée de journal sous
`#[cfg(feature = "rollback")]` dans le lot L5, un lot du socle, où aucun code d'option ne doit
vivre). `apply_creation_batch` appelle déjà, à sa fin, les observateurs de structure inscrits à la
création du monde (point d'extension de L3, §14) ; il leur passe désormais **d'où vient
l'application** : `AppliedFrom::StepPoint` pour un point d'application du pas,
`AppliedFrom::Batch { origin, births }` pour un lot (son `BatchOrigin` et la plage des naissances
qu'il couvre, deux entiers). L5 ne range rien de plus et ne connaît aucune option : sans observateur
inscrit, l'appel parcourt une liste vide ; le journal de structure garde sa forme de 16 octets par
enregistrement, sans champ d'origine. C'est l'observateur du retour en arrière, inscrit par L10
sous l'option `rollback` (son seul code), qui garde **une entrée par application de lot** dans ses
segments et fait monter le plancher pour un lot `Service` (§3.17.2). Un jeu solo livré n'a donc ni
l'entrée ni son code ; l'argument `origin` reste dans la signature, pour la coupe ci-dessous. Tests
`batch_origin_reaches_observer` (L5 : un observateur de test reçoit l'origine et la plage de
chaque lot, et rien pour un point d'application ordinaire ; la crate compile et passe ses tests de
L5 sans l'option) et `rollback_never_crosses_a_service_batch` (L10, inchangé).

**Application, et où un lot se coupe.** `World::apply_creation_batch(&mut batch, origin)`
applique des groupes entiers jusqu'à sa borne, et rend où il s'est arrêté ; la borne dépend de
l'origine :

- un lot `World` se coupe **par des comptes, jamais par l'horloge, dans tout monde** : au plus
  `ecs.apply.world_batch_rows_per_step` lignes et au plus `ecs.apply.world_batch_bytes_per_step`
  octets copiés par pas (lignes × taille des types du lot, connue sans la machine), la plus petite
  des deux bornes s'appliquant (§9) : le compte de lignes borne le travail par entité, celui
  d'octets les lignes lourdes (une ligne de plusieurs centaines d'octets).
  **Ce qui le surveille, sans changer la coupe** : chaque application mesure sa durée ; si elle
  dépasse `ecs.apply.batch_budget_fraction` du pas, elle est comptée (`world_batch_over_budget`
  dans `world.status`) et un avertissement le dit (`ecs.world_batch_over_budget`, avec le lot,
  la durée et les deux bornes), pour que l'auteur règle ses bornes ; la coupe, elle, ne dépend
  jamais de cette mesure. Couper à l'horloge ferait couper
  au gré de la machine et du worker : deux mondes d'une paire couperaient à des pas différents,
  un rejeu sur une autre machine aussi (PIL-8, `same_world_any_machine`) ; ne pas couper du tout
  ferait déborder le pas d'une vague de 10⁵ entités (D4, D15). Le réglage est de famille
  `simulation` (donc par piste, imposé au miroir d'une paire, `reglages.md` §3.17) et **ne se
  calcule pas d'après la machine** : c'est une propriété du jeu, comme sa cadence, et la même
  valeur doit donner les mêmes coupes partout (DEC-148). Test `world_batch_cut_by_rows` (L5) ;
- un lot `Service` se coupe au **budget d'horloge** (une lecture d'horloge par groupe) : une
  **fraction de la durée nominale du pas** (`ecs.apply.batch_budget_fraction`, `frame.md` donne
  la durée), jamais une durée fixe. Ses coupes n'ont pas à être les mêmes partout : il n'est
  jamais rejoué, et le plancher du retour monte à lui (§3.17.2).

Un groupe plus gros que la borne s'applique entier, seul dans son pas, et se compte
(`ecs.apply.oversized_groups`, dans `world.status`) : la scène, ou le jeu, sait ainsi qu'il doit
couper ses groupes autrement. Pour chaque plage, les lignes
sont **déplacées** des colonnes détachées vers les blocs de l'archétype (une copie de tranche
par type, sans conversion par valeur) ; les entités reçoivent leur place dans la table, le
journal de structure et la table de hiérarchie sont tenus comme à un point d'application ; les
lignes sont marquées ajoutées. L'ordre de mise en place et ce qui se voit pendant le chargement
sont à `scene.md`.

**La colonne détachée** (`scene.md` attente 1). Une colonne typée d'un type de composant, **hors
de tout archétype**, créée depuis la déclaration du composant (`ComponentDecl::detached`, comme
`erased` crée un magasin), derrière le trait `DetachedColumn` : pousser une valeur depuis
`&dyn Reflect` (conversion vérifiée, bornes vérifiées), lire et écrire une ligne par la
réflexion, retirer par échange, **copier des lignes** vers une autre colonne détachée du même
type (dont celles d'un `CreationBatch`). Le document de la scène y range les valeurs de ses objets :
une allocation par colonne, pas par valeur, et aucune conversion par valeur à la projection. La
copie est monomorphisée par type (une copie de tranche pour un type `Copy`, `clone` ligne à ligne
sinon) ; c'est pourquoi la dérivation exige `Clone` pour un composant de rôle `authored`
(`scene.md` attente 7), avec un message lisible (`#[diagnostic::on_unimplemented]`). Un
composant `runtime` ou `derived` a aussi sa colonne détachée (un jeu peut charger en masse ses
propres composants), mais sans `Clone` exigé : on y pousse et on en déplace, et sa copie rend
`EcsError::NotCopyable`.

### 3.9 Les systèmes, leurs accès, et l'accès au monde depuis les tâches

**Déclarer un système.** Un système est une fonction annotée par `#[system]` ; ses paramètres
sont de vrais types du moteur : `Query<'w, D, F>`, `ResourceRead<T>`, `ResourceWrite<T>`, `DeferredWriter`,
`EventInbox<E>`, `EventOutbox<E>`, `WakeAt`, ou une structure qui dérive `SystemNeeds` (un
regroupement de paramètres). La macro ne lit pas la signature pour en deviner les accès :
elle génère un appel au trait `SystemNeed` de chaque paramètre, qui écrit ses accès dans la
déclaration quand le système est **construit** (au démarrage du module, hors frame). La
déclaration :

| Champ | Sens |
|-------|------|
| `name`, `module` | nom stable `module.system` (`physics.integrate`), module propriétaire |
| `accesses` | liste de `(AccessKey, Read \| Write)` : un type de composant, une ressource, un type d'événement ; plus `Structural` s'il enregistre des changements différés |
| `activation` | sur changement (défaut), à chaque pas, à une échéance, `always` (§3.6) |
| `exclusive` | vrai s'il lui faut `&mut World` : il devient un nœud exclusif, une barrière dans le graphe |
| `order` | contraintes d'ordre déclarées (`after`, `before`, par nom ou par ensemble nommé : un ensemble nommé est un module, `frame.md` amendement 13 point 88) |
| `phase` | la phase de frame où il tourne — noms et sens fixés par `frame.md` |
| `family` (seconde passe) | la famille à cadence et à budget dont il est membre (`#[system(family = "npc_decide")]`), ou aucune ; la famille, sa cadence et son budget sont déclarés par le module auprès de `frame.md` (`SystemFamily`, §3.16, point 9). Un nom de famille est un **`NameKey`** de `core.md` (`SystemFamily.name`, `frame.md` §4) : **un seul segment**, grammaire `[a-z][a-z0-9_]*`, de 1 à 31 octets, sans point (`npc_decide`, jamais `npc.decide`) ; il devient le segment `<famille>` de la seule clé de budget, `frame.family.<famille>.budget_permille` (`frame.md` §9). La dérivation vérifie le texte de l'attribut avec la même grammaire, dès la compilation, et son message cite le code du socle `base.name_key_invalid` ; un nom déjà pris par une autre famille est refusé par `frame.md` à la déclaration (`frame.family_duplicate`, `frame-L3`), pas ici |

**Un système d'une famille à cadence et à budget** (seconde passe, `frame.md` §3.16, point 9 ;
études des PNJ, de la physique et de l'animation). La décision des PNJ, la recherche du « motion
matching » ne tournent pas à chaque pas, ou pas en entier ; les sous-pas de physique tournent plusieurs
fois par pas. Ce que le monde
en porte, et rien de plus : le gabarit du pas (`frame-L3`) tient la porte de cadence, le régulateur
et le relevé du quota.

- **L'attribut** `#[system(family = "…")]` remplit le champ `family` de la déclaration. Un système
  `exclusive` ne peut pas en être (`ecs.family_on_exclusive`, refus à la construction : un nœud
  exclusif est une barrière, il ne se découpe pas en quota). Un système hors famille ne change pas :
  le champ vaut `None`, et rien n'est lu de plus.
- **La porte, au plan, en une comparaison.** Le trait `SystemNeed` reçoit une méthode `gate`, vraie
  par défaut ; le paramètre `StepQuota` de `frame.md` la donne : faux hors de la cadence de la
  famille, ou si le quota du pas vaut zéro. Le plan l'appelle **avant** de comparer les versions et
  rend alors zéro bloc ; le nœud ne coûte qu'une lecture par pas (test `family_gate_plans_zero`).
- **Le budget n'a qu'un nom** : `frame.family.<famille>.budget_permille`, déclaré par `frame.md`, avec son défaut posé par le module de la famille. Aucun réglage de ce design, ni d'un module (`anim.*`, `npc.*`…), ne redéclare un budget de famille (`reglages.md` §3.18).
- **Le quota, une donnée relevée.** `StepQuota` dit combien d'unités le système sert à ce pas ; il est
  posé par le gabarit avant les nœuds de la famille, à partir de la valeur **relevée** du pas (le rejeu
  la réimpose, `frame.md` §3.11), jamais d'une mesure faite pendant le pas. Le corps sert les
  lignes dans l'ordre du parcours de la requête, qui ne dépend ni des blocs ni de la machine (§3.8),
  à partir d'un **curseur** rangé dans une ressource du module ; la ressource est `predicted` quand
  les systèmes de la famille le sont, donc un retour en arrière la remet (§3.17.2). Le curseur est un
  rang dans cet ordre ; une création ou une destruction le décale de la même façon sur toute machine,
  si bien que le rejeu sert les mêmes lignes. Ce qui ne tient pas dans le quota attend le pas suivant.
- **La phase d'une entité** (étaler une cadence « un pas sur n » sur toutes les entités) est l'une des
  deux formes qu'offre déjà le monde, au choix du module : une **clé de groupe** (§3.19), si
  l'archétype n'en porte pas d'autre, pour que le parcours ne lise que le groupe dû ; sinon une
  colonne dense d'un octet, tirée à la naissance par `t3dd_math::draw` (paramètre `Random` : clé de
  l'entité, pas de naissance, rang de la famille ; §3.17.1), comparée ligne par ligne. Les deux donnent les mêmes lignes ; B4
  (`prep-ecs-groupes`) dit laquelle coûte le moins.
- **Plusieurs passages dans un pas** (`FamilyCadence::SubSteps(n)`, `frame.md` §3.16, point 9 ;
  T-PHY-2 ; `OneIn` et `SubSteps` prennent tous deux un `NonZeroU32`). L'exemple est la physique :
  `physics_solve`, à `SubSteps(4)` pour une pile instable, un sous-pas par défaut. Le gabarit du pas
  joue les nœuds de la famille **n fois de suite** dans le pas, chaque passage sur `dt / n`, dans le
  même ordre à chaque passage ; `n` est un réglage du module (sa valeur et sa borne), lu à la frontière
  du pas et relevé quand il change, donc rejoué tel quel. Ce que le monde en dit, sans rien de plus :
  la porte est vraie à chaque passage ; la durée qu'un système lit est celle que `frame.md` lui donne
  pour ce passage, il ne divise rien lui-même ; un passage voit les écritures de composants du passage
  précédent (elles sont immédiates, et la version de type avance, §3.6) ; les **changements de
  structure** enregistrés pendant les passages s'appliquent une seule fois, au point d'application qui
  suit le dernier passage, dans l'ordre (rang du passage, puis la clé habituelle, §3.8), donc dans un
  ordre total qui ne dépend pas de la machine ; une entité créée au passage k n'est visible qu'après
  ce point, comme pour tout système. Les sous-pas **par îlot** restent à la physique, à l'intérieur
  d'un passage (P5). Tests : `family_substeps_run_n_times` (`frame-L3`), et ici
  `substep_writes_seen_by_next_pass`, `substep_structural_changes_apply_in_pass_order` (L6).
- **Prédiction.** Une famille dont les systèmes sont `predicted` reçoit un quota fixe ou celui de
  l'autorité (`frame.md` §3.16) : le monde ne voit qu'un `StepQuota`, d'où qu'il vienne.

Tests (L6) : `family_gate_plans_zero`, `family_on_exclusive_refused`,
`family_cursor_rolls_back_with_world` (sous l'option `rollback`, à L10),
`family_rows_same_any_chunk_size`, `substep_writes_seen_by_next_pass`,
`substep_structural_changes_apply_in_pass_order`.

**Ce que donne l'accès `Structural`** (contestation B8). Il **s'ajoute** aux autres accès du
système, il ne les remplace pas : un système qui crée ou détruit lit et écrit, pendant son
exécution, les composants et ressources qu'il déclare, comme tout système. Ce qu'il donne en
plus : le droit d'écrire dans ses voies de changements différés (§3.8). Ce qu'il ne donne
pas : changer la structure pendant l'exécution, ni voir ses propres changements avant le point
d'application (une entité en attente n'a pas de composants lisibles). Deux systèmes
`Structural` ne sont pas en conflit entre eux (chacun a ses voies) ; tous passent avant le
nœud de plan qui les suit.

**Le nœud généré.** La macro génère un nœud concret pour l'ordonnanceur (`FrameTask`) : son
étape « plan » compare les versions de ses types lus (§3.6) et rend le nombre de blocs à traiter,
ou zéro ; son étape « run » emprunte ses magasins, les convertit de `dyn ErasedStore` vers le
type concret (une comparaison d'identifiant de type par magasin et par tâche, pas par ligne),
et exécute le corps sur sa plage de blocs. Le nœud **tient sa part du stockage**
(`Option<StorageShare>`), vide à la compilation et remplie **à la liaison** du graphe, dans le lot
de service, hors d'un pas (ci-dessous) : aucune tâche ne la copie, la boucle des workers ne
connaît pas le monde (`ordonnanceur.md` §3.7, §3.8).

**Qui découpe : l'ordonnanceur seul.** Le plan rend `k` blocs ; l'ordonnanceur en fait une
plage qu'il coupe à la demande (§3.5). Ce design n'a **aucun** réglage de taille ou de nombre de
lots (le réglage `ecs.parallel.*` de la première passe a disparu) et ne connaît pas de taille
minimale de lot : un bloc est déjà taillé pour le cache (§3.5), et rien dans le monde ne dit
combien de blocs valent la peine d'être volés. Ce qu'il sait et peut donner, sans l'exiger :
le **nombre de lignes occupées** du plan (les derniers blocs d'un archétype sont partiels), qui
estime le coût d'un bloc mieux que leur nombre seul ; l'ordonnanceur s'en sert ou non pour son
`task.min_blocks_per_batch` : `WorkPlan { blocks, rows: Option<u32> }`, accepté par
`ordonnanceur.md` (`13a337d`).

**Réduire en parallèle : ce que l'auteur peut utiliser, et ce que le socle utilise.** Le contrat
de `ordonnanceur.md` §3.18 entre dans la documentation de `Query` et de `ReduceInOrder` :
`WorkerLocal<T>` ne porte qu'une réduction **exacte** — somme, minimum, maximum d'entiers ;
et, ou, ou exclusif de bits ; compte ; minimum d'un couple (valeur, rang de bloc) — ; tout le
reste (somme de flottants, liste ordonnée, premier trouvé, tampon de sortie) passe par la
**sortie rangée par bloc** (`BlockOutput<T>`), lue dans l'ordre des blocs ; et une somme de
flottants qui entre dans le monde passe par `ReduceInOrder` (§3.8), qui s'appuie sur elle. Les
nœuds du socle :

| Nœud | Ce qu'il produit en parallèle | Par quoi |
|------|-------------------------------|----------|
| systèmes `Structural` | leurs enregistrements différés et arguments de commandes | voies par participant (rangement) + `BlockOutput` (où sont les enregistrements de chaque bloc) : l'ordre vient des cases (§3.8) |
| propagation du placement (§3.12) | le placement global, écrit en place dans les blocs ; la liste des arbres sales à reprendre au niveau suivant ; le nombre de lignes recalculées | la liste : `BlockOutput` (une case par bloc de la table de hiérarchie, lue dans l'ordre) ; le nombre : `WorkerLocal<u64>` (somme d'entiers) |
| extraction vers le rendu (`frame.md` §3.9, nœud 9 ; nœud de `frame.md`, pas de ce design) | les enregistrements des lignes marquées de chaque bloc | le `BlockOutput` du nœud de publication, une case par bloc ; le bilan échange chaque case contre une voie de l'emplacement de frame, dans l'ordre des blocs : rien à compter d'avance, rien à additionner (la somme préfixe de la passe précédente disparaît) |
| bilan du pas | « le pas a-t-il écrit ? », la plus proche échéance (`WakeAt`) | **ni l'un ni l'autre** : le bilan est un nœud exclusif qui appelle `World::written_in` (§3.6) et lit la file des échéances, ressource du monde ; s'il faut un jour un minimum calculé en parallèle, c'est un minimum d'entiers (numéro de pas) par `WorkerLocal` |
| statistiques de nœud (lignes vues, blocs sautés) | compteurs | `WorkerLocal<u64>` |

**Écrire un système, vu par l'auteur d'un jeu** (contestation B9). Parce que les paramètres sont
de vrais types et que les accès passent par un trait, et non par la lecture du texte :

| Situation | Ce qui arrive |
|-----------|---------------|
| un alias de type (`type Movers<'w> = Query<'w, (&'w mut Placement, &'w Velocity)>;`) | accepté : le compilateur résout l'alias, le trait donne les accès (essai C, §10) |
| une fonction auxiliaire qui reçoit une requête | elle prend `&mut Query<'_, (&mut Placement, &Velocity)>`, un type nommable (essai C) |
| un regroupement de paramètres réutilisé par plusieurs systèmes | `#[derive(SystemNeeds)] struct Steering<'w> { … }`, utilisable comme un paramètre |
| un paramètre qui n'en est pas un, ou un type qui n'est pas un composant | erreur de compilation lisible, écrite par `#[diagnostic::on_unimplemented]` (stable depuis Rust 1.78) sur `Component`, `RowAccess` et `SystemNeed` : « `u32` is not a system parameter », avec la liste de ce qui l'est (essai C) |
| deux accès contradictoires dans un même système (`&mut A` et `&A`) | refusé à la construction du système, avec les deux paramètres nommés |
| l'aide de l'éditeur de code | complétion et types normaux : les paramètres sont des types, la macro n'en invente aucun ; le corps du système est une fonction ordinaire |
| tester un système seul, sans ordonnanceur | `World::run_system_alone(&decl)` exécute « plan » puis « run » sur toutes les plages, l'une après l'autre, sur le thread du test, puis `World::write_queued_now()` applique les trois nœuds d'application en série ; le résultat est le même que dans le graphe (invariance, §3.8). `TestWorld` crée un monde avec les seuls types déclarés par le test |

Ce que cela coûte à la compilation : des implémentations de `RowAccess` pour les n-uplets
**jusqu'à 8 éléments**, et rien d'autre de générique sur des n-uplets (un trait, une macro
déclarative de quatre lignes) ; `SystemNeed` n'a pas d'implémentation sur des n-uplets.
`bevy_ecs` 0.20.1 en génère jusqu'à 16 éléments, sur 18 sites (§6.6). Le coût se lit sur le
banc annoncé `bench/macros-expansion`.

**Qui fait quoi** — direction R1 de l'agent qui conduit le chantier, acceptée par
`ordonnanceur.md` (§3.7, §3.8) ; la suite des barrières d'un pas est celle de `frame.md` §3.7
(tour d'accord, point 1 ; §5 ici) :

| Rôle | Qui |
|------|-----|
| déclarer les accès d'un système, et dire si deux déclarations se contredisent (`conflicts`) | ce design (`t3dd_ecs`) |
| fixer les étapes d'un pas et leur ordre (frontière ▪ → lectures de la frontière → systèmes de `simulate` → plan ▪ → nœuds de magasins → entités et journal ▪ → phase `react` → son point d'application : plan ▪, magasins, entités et journal ▪ → publication → bilan ▪ ; `frame.md` §3.7) et les phases | `frame.md` |
| construire le graphe à partir des conflits et des contraintes d'ordre (à défaut : l'ordre de déclaration), découper chaque nœud en lots, exécuter, offrir le **nœud exclusif** | `ordonnanceur.md` |
| fournir les nœuds : systèmes, plan, magasins, entités et journal ; l'accès au monde depuis les tâches | ce design |

**Atteindre le monde depuis une tâche, en Rust sûr : deux formes, un même stockage.**
`ordonnanceur.md` fixe une règle : ses tâches sont `'static` et il n'offre **pas de portée** de
tâches qui empruntent, parce qu'une portée sur des workers persistants ne s'écrit qu'avec
`unsafe`, ou avec une bibliothèque qu'il écarte (`rayon-core`). Ce design a été essayé dans les
deux formes (§10, essais A et B) ; le stockage, la détection de changement, l'ordre et
l'application des changements différés sont **les mêmes** dans les deux :

| | **Forme B — emprunts vérifiés à l'exécution, sans attente (retenue)** | Forme A — partage du monde par étape, vérifié par le compilateur |
|---|---|---|
| ce que la tâche reçoit | un rang de plage ; elle atteint le monde par la part de stockage (`StorageShare`, ci-dessous) que **son nœud** a prise une fois, à la liaison du graphe — de l'infrastructure, une par monde, pas une donnée de jeu : aucune entité, aucun composant, aucune ressource ne tient un `Arc` (D1) | une vue `&mut` ou `&` de ses magasins, découpée au début de l'étape, dans une portée |
| ce qui est vérifié, et quand | à la **construction du graphe** : deux systèmes en conflit ne tournent jamais ensemble ; à l'**exécution**, chaque emprunt est contrôlé (un compteur atomique par magasin, un par bloc) et **n'attend jamais** : un emprunt en conflit — qui ne peut venir que d'un défaut de déclaration — rend `task.access_conflict` avec les deux noms. C'est aussi la vérification des accès non déclarés que demande `core-boucle-de-frame.md` (EX-13), dans tous les builds | à la **compilation** (E0499, E0597) |
| granularité | magasin en lecture partagée pendant les systèmes ; **bloc** en écriture exclusive ou en lecture partagée ; les nœuds de magasin prennent leur magasin en exclusif, puis ses blocs par `get_mut`, sans opération atomique | magasin |
| coût | deux opérations atomiques par magasin et par tâche, deux par bloc et par colonne touchés ; la ligne du compteur d'un magasin est partagée par les tâches qui touchent ce type : un échange de ligne de cache par tâche, pas par ligne. Visé : aucun coût lisible (DEC-130 retire le seuil de 1 % de la demande : la prise du magasin passe au nœud dès que la forme B coûte quelque chose au-delà du bruit) ; mesuré par le banc préparatoire (Q-ECS10, §12), **dans le bruit partout**, sur une machine dont le bruit (10 à 50 % du temps de la boucle) dépasse de loin ce qu'on cherche à lire : à la taille de bloc retenue (64 Kio), la forme B coûte 1,025 fois le témoin sans cellules sur un thread ; sur 4 000 000 d'entités, les emprunts seuls pèsent au plus 0,6 % de la boucle, de 1 à 8 threads ; sur 1 000 000, de −2,3 à +2,1 %, dans le bruit ; à 16 Kio, 5 à 10 % (médianes). La forme B reste, option en place (question 7, DEC-130), remesurée au second tour puis sur le banc « emprunts » de `ordonnanceur.md` `[à mesurer : second tour de prep-ecs, Q-ECS10 ; bench/ordonnanceur, emprunts]` | aucune opération atomique |
| ce qu'il faut à l'ordonnanceur | des tâches `'static` (son modèle) et un nœud exclusif : **fournis** (`ordonnanceur.md` §3.7, §3.8) | une portée qui laisse emprunter, sans allocation par tâche : **non offerte en P1** |
| bibliothèque | `atomic_refcell` 0.1.14 (Apache-2.0 OR MIT, aucune dépendance, dépôt de Mozilla), dont la clé de `[workspace.dependencies]` est écrite par la passe `core-L0b`, une seule fois (`core.md` §14, `P1-lots.md`) | aucune |

**À trancher par la mesure (TM-E5, §13) : la forme B et la prise du magasin.** *Défaut pris en
attendant* : la forme B, l'emprunt du magasin pris une fois par nœud (`ecs.borrow.per_task` = faux),
la forme par tâche écrite en repli. *Bancs* : le second tour de `prep-ecs` (Q-ECS10, série de nuit),
`prep-ecs-contention` (fiche écrite, banc pas écrit), puis le banc « emprunts » de
`bench/ordonnanceur` (`ordonnanceur-L6`). *Règle* : DEC-103, DEC-130 : une autre forme n'est prise que
si elle gagne au-delà du bruit ; dans le bruit, la forme B par nœud reste. Changer de forme est un
changement de valeur du réglage de build `ecs.borrow.per_task` ; la forme A attend une portée de
l'ordonnanceur, que P1 n'offre pas.

**La part de stockage, et ce qui la tient en laisse** (D1, `07-conventions-rust.md`). Sous la
forme B, le stockage d'un monde (`WorldCells`) est tenu en possession partagée (`Arc`) : par le
monde, et par chaque nœud qui en a besoin. C'est de l'infrastructure, pas une donnée de jeu ; et
l'`Arc` n'est pas là pour faire taire le vérificateur d'emprunts : il est là parce que les tâches
de l'ordonnanceur sont `'static` et qu'en Rust sûr on ne peut pas leur **prêter** le monde (le
prêt demanderait une portée, que l'ordonnanceur n'offre pas sans `unsafe`, §3.9 ci-dessus). Les
emprunts eux-mêmes restent vérifiés, à chaque prise. Ce qui le borne :

- **une seule `WorldCells` par monde**, créée avec lui, rendue avec lui ;
- elle ne sort de `t3dd_ecs` que sous la forme d'une **`StorageShare`** : un type opaque, **sans
  `Clone`**, qui n'expose que les emprunts contrôlés (magasins, blocs, ressources) et jamais
  l'`Arc` ; `World::cells` de la passe précédente n'est plus public ;
- Une part se prend au temps 2 de la suite des graphes de `ordonnanceur.md` §3.7 — compilé,
  **lié**, installé : dans le lot de service, hors d'un pas, le nœud qui lie (S6 pour une piste
  qui tourne, S2 pour une piste qui naît) obtient une `StorageBinding` par
  `World::storage_binding()` et la passe à `CompiledGraph::bind` ; chaque nœud qui atteint le
  stockage la retrouve dans son `FrameTask::bind` et y prend sa part par
  `StorageBinding::share()`. C'est là, et seulement là, que les parts se prennent.
- **Les trois temps, vus du monde.** *Compilé* : hors de la frame, par un travail de fond, sans
  le monde ; chaque nœud de ce design tient sa part dans une `Option<StorageShare>`, **vide**
  jusqu'à la liaison. *Lié* : `World::storage_binding(&self) -> Result<StorageBinding,
  EcsError>` rend `EcsError::ShareInStep` dans un pas (le monde sait s'il est dans un pas : le
  nœud 1 l'ouvre en posant la base de versions à son étape (f), le bilan le ferme en appelant
  `written_in` ; une exécution qui finit avant son bilan ne le laisse jamais ouvert : une pause se
  décide au nœud 1 avant l'étape (f), et une faute (`RunOutcome::Failed`) fait appeler
  `World::abandon_step()` par le port de fin de `frame.md` (§3.7), sur le worker qui finit
  l'exécution, avant que le monde revienne au conducteur ; amendement du 2026-11-19) ;
  `ordonnanceur.md` passe la `StorageBinding` à chaque `bind` sous la forme `&mut dyn Any`, que
  le nœud reconvertit par `downcast_mut::<StorageBinding>()`, puis il appelle
  `StorageBinding::share(&mut self) -> StorageShare` et range la part dans sa place. *Installé* :
  un graphe non lié ne s'installe pas (`BoundGraph` de `t3dd_tasks`), donc un nœud qui tourne
  trouve **toujours** sa part : la lecture de l'`Option` est une comparaison toujours vraie, sur
  une donnée déjà dans la ligne du nœud ; si elle était fausse, la tâche ne fait rien et rend le
  défaut nommé `task.node_unbound` de `ordonnanceur.md`, jamais une attente ni un accès.
- **L'identité d'un monde se réserve avant lui.** Un graphe est compilé pour un monde précis,
  et une piste qui naît voit ses deux premiers graphes compilés **avant** que le nœud S2 crée son
  monde (`ordonnanceur.md` §3.7, `frame.md` §3.8). Donc :
  - `WorldId::reserve() -> ReservedWorldId` réserve une identité, **hors de tout monde, sans
    attente** : une seule opération atomique sur un compteur de 64 bits du processus
    (`fetch_add`, ordre relâché), qui commence à 1 sans code avant `main`. Le compteur n'est pas
    une donnée de jeu et n'est lu sur aucun chemin chaud ; étant celui du processus, deux moteurs
    d'un même processus ont aussi des identités distinctes, donc un graphe ne se lie jamais au
    monde d'un autre moteur ;
  - `ReservedWorldId` n'est ni `Clone` ni `Copy` ; `ReservedWorldId::id(&self) -> WorldId`
    donne l'identité (`Copy`, 8 octets) que la compilation passe à chaque nœud
    (`SystemSetup::world`, `apply_nodes(world: WorldId, point)`) ;
  - `World::with_reserved_id(id: ReservedWorldId, types, rules) -> Result<World, EcsError>`
    crée le monde avec cette identité en **consommant** la réservation : une identité ne sert
    qu'à un monde, et c'est le compilateur qui le garantit. `World::new(types, rules)` est
    `with_reserved_id(WorldId::reserve(), …)` ;
  - une identité réservée qui ne sert jamais (piste abandonnée avant S2) **n'a rien à rendre** :
    elle n'occupe rien, et le compteur de 64 bits ne revient jamais sur une valeur (2⁶⁴
    réservations) ; elle est simplement sautée ;
  - la suite pour une piste qui naît : le travail de fond qui la prépare réserve l'identité,
    compile ses deux graphes pour `id()`, puis remet la réservation au lot de service, où S2 crée
    le monde par `with_reserved_id` et lie les graphes ; la comparaison ci-dessous tient alors
    telle quelle, pour une piste qui naît comme pour une piste qui tourne.
- **Si la conversion échoue** (la valeur passée n'est pas une `StorageBinding`, ou une liaison
  d'un autre monde que celui du graphe — la `StorageBinding` porte le `WorldId` de son monde, que
  le nœud compare au `WorldId` qu'il a reçu à la compilation) : le nœud rend `BindError` avec le code
  `ecs.bind_wrong_value` ; `ordonnanceur.md` refuse le graphe entier (`BindRefused`, journal
  `task.bind_failed` avec le nom du nœud) et le rend pour un nouvel essai au service suivant ;
  aucun nœud du graphe ne garde de part (elles sont rendues avec le graphe refusé).
- **`StorageBinding`** est `'static`, **sans `Clone`**, et ne vit que le temps de la liaison :
  S6 ou S2 la crée, lie, puis la rend. Elle tient la possession privée du stockage sans
  l'exposer. Pour que les parts ne se prennent jamais dans un pas, le monde **refuse d'ouvrir un
  pas** tant qu'une `StorageBinding` vit encore : le nœud 1 rend alors une faute nommée
  (`ecs.binding_open`), le pas n'est pas joué ni ouvert (rien n'est à refermer), et le monde revient au conducteur avec la faute
  (une liaison oubliée est un défaut de construction, jamais une course).
- **`World::share_storage` disparaît de l'API publique** : la seule voie vers une part est
  `StorageBinding::share`, qui se sert d'une fonction interne à la crate.
- `world.status` compte les parts vivantes (`storage_shares`) et dit si une `StorageBinding` est
  ouverte (`storage_binding_open`, 0 ou 1) ; les parts retombent à zéro quand le graphe d'une
  piste est retiré.
- Tests nommés : `storage_binding_refused_in_step` (une `StorageBinding` demandée dans un nœud
  exclusif d'un pas rend `ShareInStep` ; lot L4, avec `written_in`, qui ouvre et ferme le pas) ;
  `step_refused_while_binding_open` (lot L4) ; `one_share_per_bound_node` (lier un graphe de
  nœuds qui atteignent le stockage et d'autres qui n'y touchent pas : exactement une part par
  nœud du premier genre, `storage_shares` le montre ; lot L6) ;
  `bind_wrong_value_refuses_graph` (lot L6) ; `storage_shares_released_with_graph` (retirer le
  graphe rend toutes les parts ; lot L6) ; `storage_share_is_not_clone` et
  `storage_binding_is_not_clone` (tests de compilation refusée ; lot L3).

Ce cas — un comptage de références d'infrastructure, imposé par des tâches `'static` — est
admis par la règle depuis DEC-115 (`07-conventions-rust.md`, « Données et mémoire ») : la
règle reste entière pour les données de jeu, et l'exception vaut pour l'infrastructure d'un
monde à trois conditions, que ce qui précède tient — **une par monde** (`WorldCells`),
**prise hors d'une image** (à la liaison, dans le lot de service ; refusée dans un pas),
**visible par commande** (`world.status` : `storage_shares`, `storage_binding_open`).

**Retenue : la forme B**, parce qu'elle tient avec un ordonnanceur qui possède ses boucles,
ses bandes de priorité et ses classes de qualité de service, sans `unsafe` et sans
bibliothèque de portée ; son coût est borné et mesuré. **La forme A reste ouverte** : si une
portée sûre et sans allocation devient possible, le passage ne touche que le code généré par
`#[system]` et l'intérieur de `stage` ; rien dans les systèmes écrits par l'auteur.

**L'emprunt du magasin, une fois par nœud** (seconde passe, T-ECS-1, `etude-p1-ecs.md` R1). Dans
la forme B telle qu'écrite, chaque tâche d'un nœud prend puis rend l'emprunt partagé de chaque
magasin qu'elle touche : deux écritures atomiques par tâche sur la ligne du compteur du magasin,
que toutes les tâches du nœud se disputent. Sur 12 fils, le banc préparatoire ne l'a pas lu
(Q-ECS10, dans le bruit) ; sur 96 ou 192 fils, c'est une ligne qui voyage sans cesse, et la machine
de mesure ne peut pas le montrer (DEC-148). D'où, **par défaut** : le nœud prend l'emprunt partagé
de ses magasins **une fois**, à son plan (étape « plan », exclusive pour lui), le tient pour toutes
ses tâches, et le rend à sa fin (`FrameTask::finish`, `ordonnanceur.md`) ; les tâches n'empruntent
plus que leurs **blocs**, sur des lignes qui sont à elles. Ce qui ne change pas : un accès non
déclaré reste refusé sans attente, la part reste unique et prise hors d'un pas. La forme par tâche
reste écrite, en repli, choisie par le réglage de build `ecs.borrow.per_task` (faux par défaut) ;
`prep-ecs-contention` (B1 de l'étude : de 1 au nombre de fils de la machine, tâches d'un bloc et de
64 blocs, trois formes) dit si la forme par nœud est battue quelque part au-delà du bruit, et le
rapport publie le nombre de fils atteint (12 ici : rien sur 96). Test `node_borrow_released_at_finish`
(L6).

**La direction R1 tient-elle avec ce stockage ?** Oui, à une condition, écrite plus haut : les
voies de changements différés et les listes du plan vivent **dans le monde**, une cellule par
voie et par type, et non dans l'état des nœuds ; sinon un nœud de magasin ne pourrait pas
atteindre les valeurs que les nœuds de systèmes ont écrites (un nœud ne voit pas l'état d'un
autre). Avec elles dans `WorldCells`, chaque nœud n'emprunte que ce qui est à lui : sa voie,
son magasin, ou, exclusif, le reste. Rien d'autre dans le stockage ne s'y oppose. L'essai B
(§10) a fait tourner des tâches `'static` sur des workers persistants avec une prise exclusive
à la frontière ; l'essai `r1-essai` de `ordonnanceur.md` (§3.8) a fait tourner la forme
entière — monde déplacé par `run_graph_owned`, nœuds exclusifs en `&mut World`, nœuds
parallèles par une possession partagée prise avant l'exécution, réarmement de n pas, retour
du monde même en cas de faute — sans défaut, à 1 et à 8 participants. L'essai ne prouve pas
l'absence d'allocation : c'est C-2 qui la prouve (`ordonnanceur.md` §3.8 et §12 ; corrigé le
2026-11-19). Le monde ne garde donc **aucune** autre voie d'accès : l'entrée d'une tâche
(`TaskContext::input()` de la première passe) n'existe plus.

Dans les deux formes, le magasin par type garde ses raisons : un type n'est emprunté que par
les systèmes qui le déclarent, et l'application se fait en parallèle par magasin (§3.8).

### 3.10 Les ressources et les événements

**Ressources.** Une donnée unique par type dans un monde (l'horloge du pas, la configuration
d'un module, une table de valeurs partagées), déclarée par `#[derive(Resource)]`, rangée
comme un magasin à une ligne : mêmes emprunts, même version de type. Une ressource
appartient à un module : elle est créée par son `start` et rendue par son `stop`. Une ressource
peut être déclarée `changes_every_step` (l'horloge du pas de `frame.md`) : la lire rend le
système « à chaque pas » (§3.6).

**Les réglages, vus du monde** (`reglages.md` §3.9, §4 ; tour d'accord, point 8). `t3dd_settings`
ne dépend pas de `t3dd_ecs` : il déclare le trait `SettingsPublisher` (`apply_delta(&mut self,
delta: &mut TrackDelta)`), que **le monde implémente**. Chaque ensemble de réglages qu'un
système du monde lit est une ressource du monde (sa **copie publiée**), insérée à
l'installation de son module (lot de service). Une version de réglages prête est appliquée à
l'**étape 1c** du pas, dans le nœud de frontière (exclusif) : `apply_delta` écrit les champs
changés de chaque copie par `field_mut` (réflexion), pose la version de type de la ressource à la
version du nœud de frontière — ce qui réveille, et seulement eux, les systèmes réactifs qui la
lisent —, et rend les anciens textes dans le delta pour qu'ils repartent hors de la frame. Aucune
résolution, aucune recherche par nom à cet endroit : le delta est déjà rangé par ressource et par
rang de champ. Un système qui veut écrire un réglage ne le peut pas par son `DeferredWriter` :
`setting.*` y est refusé, avec le nom de la commande (tour d'accord, point 5).

**Événements (EX-11, Q-7).** Un type d'événement (`#[derive(Event)]`, décrit par la réflexion,
taille fixe conseillée) a, par monde, un **anneau de files par pas** : une file par pas gardé,
`ecs.events.retention_steps` pas (défaut 2 : le pas de l'émission et le suivant), chaque file
un `FrameBuffer` à capacité gardée. Un système qui émet (`EventOutbox<E>`) écrit dans sa voie
(même clé d'ordre que les changements différés, §3.8) ; au nœud de plan, les voies sont
recopiées dans la file du pas, dans l'ordre de la clé (cases rangées dans l'ordre des blocs). Un
lecteur (`EventInbox<E>`) garde son curseur : il voit chaque événement une fois, à partir du
nœud qui suit le point d'application où il a été rangé, tant que sa file est gardée ; au-delà,
il est perdu et le lecteur le sait : un **compteur de pertes par lecteur** (système), lisible
par `world.event.list` (§9). Coût par émission : une écriture dans un tampon de la tâche ; par
diffusion : rien de plus, chaque lecteur lit la même file. Aucune allocation en régime établi,
aucun rappel synchrone. Les sujets d'événements externes (`commandes.md`) sont autre chose : un
type d'événement peut être relié à un sujet par déclaration, et la copie se fait alors hors de
la frame.

**Les événements se pilotent** (règle n°3). `world.event.list` énumère les types d'un module
(nom stable, module, taille, files gardées, longueur de chaque file, lecteurs et leurs pertes) ;
`world.event.read` lit une file par curseur, valeurs par la réflexion, sans rien consommer pour
les systèmes (le curseur de la commande est à elle) ; `world.event.add` ajoute un événement à la
file du pas, au nœud 1 (frontière) : il est rangé avant ceux des systèmes de ce pas, dans
l'ordre d'arrivée des commandes, donc vu par les lecteurs de ce pas, et le rejeu le reproduit
(la commande est datée par son pas). `dry_run` vérifie le type, les bornes et la valeur sans
rien ajouter.

### 3.11 Ce que coûte chaque opération chaude

| Opération | Coût, en régime établi | Mémoire touchée | Allocations |
|-----------|------------------------|-----------------|:---:|
| parcourir N lignes d'une requête, par tranches suivies | O(N) en séquence + une comparaison et une sélection sans branche par ligne écrite + une comparaison par bloc + un test par archétype créé depuis le dernier parcours | les colonnes demandées et, pour un type suivi par ligne, la colonne de marques des colonnes écrites | 0 |
| même chose sous `Enabled<T>` | + la lecture des bits du bloc, 64 lignes à la fois ; les blocs éteints ne sont pas lus | + un mot de bits par 64 lignes | 0 |
| ligne par ligne | une écriture de 4 octets par ligne **réellement** écrite (type suivi par ligne), sinon la seule marque du bloc ; une branche par ligne (mesuré, Q-ECS3 : 1,3 à 2,3 ns par ligne, scalaire) | + la colonne de marques des lignes écrites | 0 |
| ne parcourir que ce qui a changé | une comparaison par type lu, puis par colonne d'un type qui a bougé, puis par bloc changé, puis par ligne dans les blocs changés | rien dans les blocs inchangés | 0 |
| décider qu'un système ne tourne pas | **une lecture atomique par type lu**, indépendante du nombre d'archétypes | la ligne de version de chaque type | 0 |
| lire un composant par handle | table des entités (génération, archétype, ligne) → table archétype → colonne du magasin → bloc → ligne : quatre accès dépendants, dont deux dans des tables petites et chaudes. Mesuré sur le témoin (A3, §12, ordre mélangé, 64 archétypes, machine pas au repos) : 3,0 ns à 100 000 entités, 10,3 à 1 000 000, 29,8 à 4 000 000, **1,85 à 2,37 fois `hecs`**, au-delà du bruit ; à reprendre au second tour de Q-ECS1 `[à mesurer : second tour de prep-ecs, A3 ; question 6]` | 12 + 4 octets d'en-têtes, puis la donnée | 0 |
| basculer un commutateur | un bit, le compteur du bloc et, pour un type suivi par ligne, la marque de ligne (4 octets), sinon la seule marque du bloc ; seulement si l'état change | le bloc | 0 |
| ajouter ou retirer un composant `keyed` | O(1) : une entrée du tableau dense, une entrée de page | la page et la fin du tableau | 0 dans la capacité |
| enregistrer un changement de structure | un enregistrement de taille fixe (et la valeur dans sa file typée) dans la voie de la tâche | la voie | 0 sous le plus haut niveau |
| créer une entité | un numéro d'entité en attente, local à la voie + l'enregistrement ; à l'application : un handle pris dans l'ordre, une ligne poussée par colonne de l'archétype | une ligne par colonne | 0 tant qu'un bloc a de la place ou qu'un bloc de réserve existe |
| détruire, ajouter ou retirer un composant `dense` | à l'application : par magasin de l'archétype source, un déplacement ou un retrait par échange (k magasins, en parallèle) ; O(taille de la ligne) par magasin | deux lignes par colonne | 0 (blocs de réserve) |
| émettre un événement | une écriture dans la voie de la tâche | la voie | 0 sous le plus haut niveau |
| emprunts d'une tâche (forme B) | deux opérations atomiques par magasin emprunté, deux par bloc et par colonne touchés | le compteur du magasin (ligne partagée par les tâches de ce type), celui du bloc (à la tâche) | 0 |

### 3.12 Le placement et la hiérarchie (D12, EX-6, EX-10, Q-14)

**Les positions sont absolues, en `f64`, sans origine mobile** (`monde.md` Q-16). Trois
raisons, dans l'ordre de DEC-102 :

1. **Capable** : la double précision tient un monde de ±2⁴² unités (4,4·10¹² de part et
   d'autre de l'origine, 8,8·10¹² d'un bord à l'autre) avec un pas d'au plus 2⁻¹⁰ ≈ 0,00098
   unité, sous le millième (calcul sur le format : entre 2⁴² et 2⁴³, 52 bits de mantisse donnent
   un pas de 2⁴²⁻⁵² ; au-delà de 2⁴³ ≈ 8,8·10¹² unités de l'origine, le pas passe à 2⁻⁹ ≈ 0,002,
   ce que ce design ne promet pas ; `monde.md` 4.4) ; aucune
   origine à déplacer, donc aucune réécriture de toutes les positions visibles (`WLD-F9`),
   aucun repère à convertir pour le réseau (une position a le même sens sur toutes les
   machines, flux 6 de `reseau.md`), aucune dépendance du streaming de cellules (P6) à un
   recentrage (EX-22, EX-25).
2. **Rapide** : le coût est en mémoire et en bande passante (24 octets au lieu de 12 par
   position) ; mesuré (Q-ECS7, §12, un thread, 1 048 576 positions en une colonne, machine pas
   au repos) : 1,67 fois le `f32` pour l'intégration `p += v * dt`, 1,53 fois pour la distance à
   un point, 1,30 fois pour la copie vers un tampon contigu (à 65 536 positions : 2,38, 1,42 et
   1,15 fois). Les boucles
   qui veulent du `f32` vectorisé (élimination, rendu) travaillent sur des copies **relatives
   à la caméra**, calculées à l'extraction (`WorldPosition::relative_to` de `core.md`,
   `prep-maths` M9), jamais écrites dans le monde (EX-24).
3. **Réversible** : le type est `WorldPosition` de `t3dd_math` ; un changement de forme
   (par exemple une cellule entière et un décalage) ne toucherait que `t3dd_math` et la
   réflexion de ce type.

**Les composants spatiaux** (socle, module `spatial` de `t3dd_ecs`) :

| Composant | Champs | Taille | Rôle |
|-----------|--------|-------:|------|
| `Placement` | `position: WorldPosition` (3 × `f64`), `rotation: Quat` (`f32`), `scale: Vec3` (`f32`) — relatif au parent, ou au monde pour une racine | 56 octets avec l'alignement | `authored` |
| `GlobalPlacement` | `position: WorldPosition` (3 × `f64`), `linear: Mat3` (`f32`, rotation, échelle **et cisaillement**) dans le repère du monde | 64 octets avec l'alignement | `derived` |
| `ParentLink` | `parent: EntityHandle` | 8 octets | `authored` |
| `HierarchyLinks` | `first_child`, `next_sibling`, `previous_sibling` (`Option<EntityHandle>`), `depth: u16` | 28 octets | `derived`, tenu par le monde au point d'application |

Les enfants sont **chaînés par handles**, dans les deux sens, pas rangés dans un `Vec` par
entité : aucune allocation par parent, aucun pointeur, détacher un enfant coûte O(1). L'ordre
des enfants est celui de leur rattachement, et se change par commande (`entity.set_parent`
avec une position). Ces liens servent la structure (rattacher, détacher, énumérer) ; la
propagation, elle, ne les suit pas (ci-dessous). La position d'un enfant reste en `f64` : un
enfant peut être loin de son parent (un vaisseau de plusieurs kilomètres) sans perte (EX-24).

**Ce que le placement global sait porter** (contestation B5). Un enfant tourné sous un parent
d'échelle non uniforme a, dans le monde, un **cisaillement** : la position, une rotation et une
échelle par axe ne savent pas l'écrire. Le placement **local** reste position, rotation,
échelle (c'est ce que l'auteur édite) ; le placement **global** est une transformation affine :
la position en `f64` et une matrice 3 × 3 en `f32`. Composition :
`global.linear = parent.linear × (R_local × S_local)` ;
`global.position = parent.position + parent.linear × local.position` (le produit est fait en
`f64`, la matrice convertie pour l'occasion : neuf multiplications ; `WorldPosition::offset_linear`
de `t3dd_math`). Rien n'est perdu, rien
n'est refusé : un parent d'échelle non uniforme est permis, et l'enfant se dessine
cisaillé, comme la géométrie le veut. Ce que font les autres : la transformation globale de
Bevy est une affine (`GlobalTransform`, construite sur `Affine3A`, dont la documentation
dit que la décomposer suppose l'absence de cisaillement :
https://docs.rs/bevy_transform/latest/bevy_transform/components/struct.GlobalTransform.html,
version 0.20.1) ; Unity Entities calcule une matrice 4 × 4 par entité et range l'échelle non
uniforme dans une matrice à part (`PostTransformMatrix`, composée avec celle du parent :
https://docs.unity3d.com/Packages/com.unity.entities@1.3/manual/transforms-concepts.html). Ce
que cela change pour l'image : un objet attaché à un parent étiré se dessine comme sa
géométrie l'exige, au lieu d'un objet faussement tourné ou étiré dans le mauvais axe. Pour
l'interpolation et la publication (`frame.md` §3.9), une matrice sans cisaillement (colonnes
orthogonales, à la tolérance du réglage `ecs.spatial.shear_tolerance`) se publie en position,
rotation et échelle, exactes ; une matrice cisaillée se publie telle quelle, avec un drapeau,
et s'interpole colonne par colonne. `frame.md` §3.9 publie, lui, position, rotation et échelle
(64 octets) : une matrice cisaillée publiée telle quelle demande une forme d'enregistrement de
plus, qui ne tient pas dans ses 64 octets. Tranché ici pour P1, sans rien changer à sa taille :
une ligne cisaillée se publie par la décomposition la plus proche (rotation et échelle tirées de la
décomposition polaire de la matrice), avec un bit « cisaillé » dans le champ de drapeaux de
l'enregistrement, et se compte (`ecs.spatial.sheared_rows`, dans `world.status`) ; la forme
matrice exacte de l'enregistrement est au design du rendu (P3), qui lira ce bit.

**Téléportation** (`frame.md` §3.9). Un saut voulu (réapparition, chargement) se marque par un
bit de commutateur du magasin de `Placement`, posé par `TrackedMut<Placement>::mark_jump()` ou par la
commande qui pose une position ; l'extraction le lit avec la ligne et l'efface après la
publication. Rien de plus par ligne que ce bit.

**La propagation** (contestations B4 et EX-6, EX-10) est un système du socle, sur changement,
de la phase **`react`** de `frame.md` §3.7 (nœud 7) : après le point d'application de
`simulate`, donc elle voit les rattachements, créations et destructions du pas, et avant la
publication. Elle écrit `GlobalPlacement` par **`set_if_changed`** (ou la tranche suivie, qui
compare de même) : une ligne n'est marquée que si sa valeur change vraiment, quelle que soit la
façon dont le jeu a écrit `Placement` (tranche entière ou ligne à ligne). L'extraction, qui lit
les marques de `GlobalPlacement`, ne copie donc que ce qui a bougé (`frame.md` §3.9) ; le coût
est une comparaison de 64 octets par ligne recalculée, sans branche dans la tranche suivie.
Elle ne parcourt **pas** les listes chaînées : par nœud, un lien suivi coûte une lecture par
handle (quatre accès dépendants) plus une lecture de `Placement` au hasard ; une foule de
10 000 personnages qui portent chacun 20 entités attachées, tous en mouvement, ferait 200 000
nœuds à ce prix. **Règle écrite pour P6b et P6d** (seconde passe, `etude-pnj-navigation.md` §8) :
**un PNJ de foule n'a pas d'entités attachées**. Ses accessoires et ses os vivent dans des
colonnes de largeur fixe de sa propre ligne (une famille d'IA, une pose de foule), évaluées par
lots ; seuls les personnages proches ou principaux portent une hiérarchie, et c'est là que la
table en ordre de parcours sert.

Elle s'appuie sur une **table de hiérarchie en ordre de parcours**, tenue par le monde :

- par arbre (une racine et ses descendants), un segment contigu de lignes
  `{ entité, rang du parent dans le segment, archétype, ligne }`, parents avant enfants ;
- tenue au point d'application de `simulate` (à la fin du nœud « entités et journal », par
  l'observateur de structure qu'inscrit le module `spatial`, §14) : un rattachement
  ou un détachement reconstruit les segments des arbres touchés (coût proportionnel à leur taille, une fois, pas à chaque pas) ; les
  segments vivent dans des blocs, comme les colonnes ;
- l'archétype et la ligne y sont tenus à jour par le nœud « entités et journal » quand une
  entité change de place (déplacement ou échange).

Deux façons de propager, chacune là où elle est la meilleure (DEC-102, pas de compromis) :

| Forme | Ce qu'elle fait | Accès par nœud | Gagne quand |
|-------|-----------------|----------------|-------------|
| **par arbres sales** | les racines dont un nœud a une ligne de `Placement` marquée (lu dans les marques, §3.6), puis leurs segments, dans l'ordre : le parent est toujours plus haut dans le même segment, déjà calculé | une lecture linéaire de la table, une lecture de `Placement` par l'archétype et la ligne (au hasard), une écriture de `GlobalPlacement` (au hasard), le parent lu dans la table de travail (linéaire) : **deux accès au hasard**, aucun accès dépendant d'un autre | peu d'arbres modifiés (scène surtout immobile) |
| **par niveaux, en parcours des lignes** | pour chaque profondeur, de la racine vers les feuilles : un parcours linéaire des colonnes `GlobalPlacement` et `Placement` des lignes de cette profondeur (archétype par archétype, bloc par bloc), le parent lu par sa ligne dans `GlobalPlacement` | lecture et écriture **linéaires** ; un accès au hasard (le parent), dont une grande part est déjà en cache quand les enfants d'un parent sont voisins | presque tout bouge (la foule) |

La forme est choisie à chaque pas par **son coût prévu sur la machine où l'on tourne**, pas
par un seuil fixe : `bevy_transform` cesse de suivre les arbres immobiles au-delà de 30 %
d'entités en mouvement (https://docs.rs/crate/bevy_transform/latest/source/src/systems.rs),
mais ce point de croisement dépend du rapport entre le coût d'un accès au hasard et celui d'un
parcours linéaire, qui change d'une machine à l'autre ; un seul banc, sur une seule machine,
ne peut pas dire qu'il vaut ailleurs (DEC-105). Donc :

- **étalonnage au démarrage**, hors frame, **à côté** de celui de l'ordonnanceur (lui mesure un
  réveil, celui-ci un coût de calcul par nœud) : sur une hiérarchie synthétique de quelques
  milliers de nœuds, le monde mesure le coût par nœud des deux formes, `c_sales` et `c_niveaux`.
  La mesure est une tâche de fond posée avec `TaskTraits { family: Some(Family::Frame) }`
  (`ordonnanceur.md` `0430d6e`, §13 point 16) : seuls les workers de frame la prennent, entre
  deux exécutions, donc elle mesure **là où la propagation tourne** — sur une machine à deux
  niveaux de cœurs, un cœur lent donnerait un choix faux. Elle se fait avant le premier lot, et
  à chaque `task.topology.changed`. Coût : de l'ordre d'une milliseconde, une fois ;
- **à chaque pas**, avec `d` nœuds à recalculer et `n` nœuds attachés en tout : par niveaux si
  `n × c_niveaux < ecs.spatial.level_pass_margin × d × c_sales`, sinon par arbres sales ;
- les deux formes font **les mêmes opérations sur chaque nœud** : le choix ne change pas le
  résultat au bit près (test `propagation_forms_agree`), donc il n'entre pas dans l'invariance
  du monde.

`ecs.spatial.level_pass_margin` (défaut 1) est un multiple de coûts étalonnés sur la machine
même : sa bonne valeur ne dépend pas de la machine. Le banc annoncé `bench/ecs-hierarchie`
(deux charges : 10 000 racines × 20 attachés ; 1 % puis 100 % des racines qui bougent ;
profondeur 1 à 6 ; trois formes : listes chaînées comme témoin, arbres sales, niveaux) vérifie
que le choix étalonné n'est battu par aucune forme mesurée **au-delà du bruit** (DEC-103), à
chaque charge (DEC-130 : tout gain lisible compte, sans marge) ; si une forme gagne aux deux
charges au-delà du bruit, elle seule reste, par amendement ; si chacune gagne sur une charge, les
deux restent, choisies par l'étalonnage.

Coût attendu par nœud, avant mesure : listes chaînées, cinq à six accès dépendants ; arbres
sales, deux accès indépendants ; niveaux, une lecture et une écriture linéaires et un accès
au parent. En parallèle : les arbres sales sont des segments indépendants, donnés aux tâches
en plages ; les niveaux sont des parcours de blocs, découpés par l'ordonnanceur. Ce que les
tâches produisent en plus du placement suit le contrat de `ordonnanceur.md` §3.18 (§3.9) : la
liste des segments à reprendre passe par une sortie rangée par bloc, lue dans l'ordre ; le
nombre de lignes recalculées, par un compteur entier par participant. Les résultats
s'écrivent dans `GlobalPlacement` par ligne, en tranche suivie : seules les lignes
**réellement** changées sont marquées (§3.6). Une entité sans parent a son `GlobalPlacement`
calculé de son `Placement` quand il change. L'état est cohérent à un point unique du pas
(EX-6).

**L'interpolation** des placements entre deux pas fixes (T-CPU-6) appartient à `frame.md` :
son interpolateur garde lui-même l'état précédent des seules entités en mouvement (`frame.md`
§3.9) ; le monde ne garde pas de placement précédent. Accepté tel que `frame.md` l'écrit.

### 3.13 La réplication, prévue dès maintenant (D12)

Ce design ne réplique rien : il fixe la forme des données pour que P9 n'ait ni pont ni second
mécanisme (`NET-F1`).

| Besoin de P9 | Ce que le monde porte dès P1 |
|--------------|------------------------------|
| ce qui est répliqué (EX-24, Q-1) | `replicated` sur la déclaration du composant, dérogation par champ (`#[reflect(replicate = false)]`), et le **nom d'un réglage de quantification** par champ (`#[reflect(quantize = "net.position")]`) : la précision est un réglage, pas une constante (EX-27) |
| ce qui a changé, par destinataire (EX-25, Q-2, Q-16, Q-17) | marques de ligne (§3.6) comparées à la **dernière version acquittée** par chaque destinataire ; masque par champ calculé à l'envoi, sur les seules lignes marquées ; journal de structure gardé sur `ecs.log.retained_ticks` pas ; un destinataire plus ancien que la fenêtre reçoit un état complet |
| identité réseau (EX-22) | `NetIdentity` (64 bits) posé par P9, et son index ; pour une entité venue d'un document, dérivée de son `StableId`, donc la même sur toutes les machines sans échange ; un handle de session ne circule jamais sur le réseau |
| autorité (EX-23) | `Authority { owner: MachineId }` sur l'entité, et une petite table de dérogations par type de composant, en données ; depuis DEC-136, le monde l'impose quand il ne fait pas foi (`ecs.authority.check = remote`, §3.17.1) : systèmes d'autorité hors du graphe, structure et valeurs des entités d'une autre machine refusées ; P9 refuse en plus, à l'arrivée, une action d'un client sur ce qui ne lui appartient pas |
| atomicité (EX-26) | ce qui arrive pour une entité s'applique au même point d'application ; un **groupe** déclaré d'entités (`ReplicationGroup`) s'applique au même point ; une référence pas encore résolue (handle d'une entité pas encore reçue) reste en attente dans le champ, le reste s'applique |
| déterminisme (rejeu, prédiction) | ordre de parcours et ordre d'application déterministes, indépendants de la machine (§3.7, §3.8, invariance), versions sans horloge (§3.6) ; aléa rangé dans le monde, sans état partagé (§3.17) |
| prédiction et retour en arrière (DEC-136) | drapeau `predicted` par type, commutateur `Predicted` par entité, systèmes `predicted`, photo du pas et retour en arrière sous l'option `rollback` (§3.17) |
| détecter une désynchronisation | empreintes par composant, rangées par identité, stables d'une machine à l'autre (§3.17) |
| désigner un type sur le fil | jamais par sa clé, qui dépend des modules présents (§3.4) : P9 négocie à la connexion une table nom stable → empreinte de forme → clé locale, et refuse un type dont l'empreinte diffère |
| positions (EX-27, EX-28) | `f64` absolues, repère commun à toutes les machines (§3.12) |

Ce que P9 aura à concevoir : transport, pertinence, priorité, quantification, compression
par écart, prédiction et réconciliation. Ce que P1 lui donne de plus depuis DEC-136 : §3.17.

### 3.14 La réflexion (`t3dd_reflect`)

**Le contrat.** Une seule description statique par type, produite à la compilation par
`#[derive(Reflect)]`, rangée dans le binaire, **jamais inscrite au démarrage** : un module la
donne à son étape `declare` (`core.md` §3.7) en nommant des `&'static TypeDesc`. Elle sert
cinq consommateurs, sans seconde dérivation :

| Consommateur | Ce qu'il lit |
|--------------|--------------|
| `commandes.md` : schémas JSON, validation, catalogue | noms, types, bornes, longueurs, motifs, unités, documentation des champs |
| `reglages.md` : déclaration et formulaires des réglages | les mêmes, plus le défaut |
| `scene.md` : texte de la scène, versions, migration, remappage des références | nom stable, version, alias, champs, défaut, champs qui sont des références d'entité, rôle (ce qui s'enregistre) |
| l'inspecteur de l'éditeur (P3b) | champs, lecture et écriture par chemin, catégories et libellés (niveau « textes ») |
| le réseau (P9) | drapeaux `replicated`, nom du réglage de quantification |

**Deux niveaux, dont un optionnel (EX-7, Q-5).**

| Niveau | Contenu | Présent |
|--------|---------|---------|
| exécution | nom stable, version, alias, genre (structure, énumération, n-uplet, valeur opaque), champs : nom, genre de valeur, bornes, longueur, motif, unité, drapeaux (`saved`, `replicated`, `read_only`, `entity_ref`, `world_position`), défaut, empreinte de forme | partout, jeu livré compris (sauvegarde, réseau, commandes) |
| textes | documentation de chaque type et de chaque champ, titre, catégorie, indications d'éditeur | seulement si la feature `descriptions` de `t3dd_reflect` est active : éditeur, outils, hôtes de développement ; un jeu livré ne l'a que si son projet le demande (par exemple pour piloter le jeu livré par `link` avec des schémas documentés) ; accepté par `commandes.md` (son catalogue dit `texts: "absent"`) |

**L'accès aux valeurs, en Rust sûr.** Le trait `Reflect` (objet de trait, `Any` comme
super-trait) offre : la description, la lecture et l'écriture d'un champ par rang
(`field`, `field_mut`, générées par la dérivation comme un `match` sur le rang qui rend
`&self.champ`), l'affectation depuis une autre valeur réfléchie (conversion `dyn Reflect` →
`dyn Any` → type concret, contrôlée), et le parcours par un visiteur (`visit`). Aucun
décalage d'octets, aucun pointeur : la dérivation écrit le code qu'un humain écrirait, et le
compilateur le vérifie. L'essai (§10) l'a compilé et testé (écriture d'un champ par nom,
bornes vérifiées, type faux refusé). Les écritures par la réflexion passent par la porte des
commandes ou par la scène, jamais par un chemin chaud : elles coûtent un `match` et une
conversion vérifiée par champ, sans allocation pour un champ scalaire.

**Les attributs** (`#[reflect(…)]`) : `rename`, `alias("ancien_nom")`, `skip`,
`default = expr`, `range(a..=b)`, `length(a..=b)`, `pattern = "…"`, `unit = "m/s"` (liste
fermée d'unités, vérifiée par la dérivation), `replicate = bool`, `quantize = "réglage"`,
`read_only`, `editor(category = "…", hidden)` (niveau « textes »). Au niveau du type :
`name = "module.nom"`, `version = N`, `alias("module.ancien")`. La documentation vient des
commentaires `///`, gardés seulement au niveau « textes ».

**Ajouts de la seconde passe aux attributs et aux genres.**

| Ajout | Sens | Pourquoi | Vérifié par |
|-------|------|----------|-------------|
| `editor(display = "color" \| "angle" \| "length" \| "slider" \| "hidden")` (niveau « textes ») | la forme sous laquelle l'inspecteur montre le champ ; `hidden` existait | DEC-144 (`etude-debug.md` §4, point 4) : l'inspecteur de P3b lit la réflexion, il ne devine pas qu'un `[f32; 4]` est une couleur | test de dérivation ; absent du jeu livré (niveau « textes ») |
| `unit` : la liste fermée d'unités prend les **unités photométriques** de `PhotometricUnit` (`core.md`, `core-L1` : lumen, candela, lux, nit…), et celles de l'audio : décibels (`dB`, `dBTP`), sonie (`LKFS`), échantillons (`samples`) | une lumière, un niveau sonore, une taille de bloc audio se déclarent dans leur unité réelle | DEC-181 (`etude-usages-hors-jeu.md` §3.5, §9.1) ; `etude-audio.md` §4 (demande à `reglages.md`) | la dérivation refuse une unité hors de la liste ; le contrôle de forme traite un changement d'unité comme aujourd'hui (version exigée) |
| `color_space = "…"` sur tout champ d'un type de couleur, valeur prise dans `ColorSpace` (`core.md`) | l'espace dans lequel la valeur est écrite et lue | DEC-181 (`etude-usages-hors-jeu.md` §2.4) : une couleur d'un document dit dans quel espace elle est ; les transformations sont à P3c et P2 | la dérivation **refuse** un champ de couleur sans espace (message qui nomme le champ) ; changer l'espace d'un champ existant exige une version, comme une unité |
| genres `relation` (§3.18), `asset_ref` (§3.3), `rate` (`Rate` de `core.md`), `timecode` (`Timecode` de `core.md`) et `timecode_format` (`TimecodeFormat { rate, drop_frame }` de `core.md`) | la scène, les commandes et le réseau savent ce que le champ désigne. Un `Timecode` seul ne désigne aucun instant : `core.md` en sépare le format. Un champ de genre `timecode` **dit donc d'où vient son format**, par l'un de deux attributs, et la dérivation refuse un champ qui n'en porte aucun (`ecs.timecode_without_format`, avec le nom du champ) : `timecode(format = "24000/1001", drop_frame = false)`, un format fixe, ou `timecode(format_field = "…")`, le nom d'un champ voisin de genre `timecode_format` (le format change avec la donnée, par exemple celui d'une source) | DEC-151, DEC-145, DEC-181 | tests du lecteur et de l'écrivain pour chaque genre (L1) ; `timecode_field_without_format_refused` (L2) |
| genres `cell_key` (`CellKey`, §3.22.1) et `text_key` (troisième passe) : un champ `text_key` porte une **clé de texte** que la localisation résout, jamais un texte montré tel quel ; un écran de `scene.md` refuse une chaîne littérale dans un tel champ (`scene.md` §3.22.2, T-UI-9) | le texte d'un jeu se traduit sans toucher aux données ; la clé d'une cellule se lit partout de la même façon | T-MON-1, T-UI-9, T-UI-10 | tests du lecteur et de l'écrivain (L1) |
| `#[component(group_key)]`, `#[component(relation(…))]`, `#[component(cosmetic)]`, `#[system(cosmetic)]` (dérivation de L6) | §3.19, §3.18, §3.20 | — | tests de compilation réussie et refusée (L6) |

**Le contrat de la réflexion est une donnée, pas la dérivation** (T-ECS-10, `etude-p1-ecs.md`
R10). `TypeDesc`, `FieldDesc` et `VariantDesc` sont un **contrat de données** (nom stable, version,
alias, genres, bornes, drapeaux, empreinte de forme) ; leur source est aujourd'hui
`#[derive(Reflect)]`, demain peut-être la réflexion à la compilation du langage (objectif de projet
de Rust « réflexion et `comptime` », accepté pour 2026 à 2028, expérimental :
https://rust-lang.github.io/goals/2026/reflection-and-comptime.html, lu par l'étude). Règle :
`ReflectReader`, l'écrivain, le rédacteur de schémas de `commandes.md`, la scène et le réseau ne
lisent **que** ces descripteurs et le trait `Reflect`, jamais un attribut ni un détail de la
dérivation. Test `handwritten_desc_passes_reader_tests` (L1) : un `TypeDesc` écrit à la main, sans
dérivation, passe les mêmes tests du lecteur, de l'écrivain et de l'empreinte de forme que son jumeau
dérivé (L2 : `derived_desc_equals_handwritten`). Le suivi de l'objectif de Rust se fait à chaque fin
de chantier, au rapport.

**Noms et versions (EX-25, pour `scene.md`).** Le nom stable d'un type est `module.nom` en
`snake_case` ; un renommage garde l'ancien nom en alias, consulté seulement quand un nom
lu est inconnu : une construction qui n'ouvre que des documents à jour ne paie rien. Chaque
type porte une **version** (entier, posée par l'auteur) et une **forme** calculée à la
compilation : pour chaque champ, son nom, ses alias et son genre, plus une empreinte du tout. Le
contrôle (un test qui compare à la forme enregistrée dans le dépôt) refuse ce qui est
dangereux, et seulement cela (accord avec `scene.md` §3.5) : un champ **existant** — retrouvé par
son nom ou un alias — dont le **genre** ou l'**unité** change sans que la version change (le sens, lui, ne se voit pas : c'est à l'auteur). Ajouter ou retirer un
champ, ajouter une variante, renommer avec un alias passent sans version : la scène remplit un
champ ajouté par le défaut actuel et garde un champ retiré comme inconnu. La migration elle-même
est à `scene.md`.

**Les types fournis** : entiers, flottants, booléen, `String`, `Option<T>`, `Vec<T>`,
tableaux, énumérations sans et avec données ; `NameId`, `StableId`, `Nanos` (`core.md`) ;
`Vec3`, `Quat`, `Mat4`, `WorldPosition` (`t3dd_math`, par leurs accesseurs publics) ;
`EntityHandle` (implémenté dans `t3dd_ecs`, genre `entity_ref`).

**Le chemin d'un champ** (amendement 1, avec l'amendement 2 de `core.md`). `FieldPath` n'est plus
défini ici : il vit dans `t3dd_base` (`core.md` §3.3), parce que l'erreur du moteur le porte et que
`t3dd_base` ne peut pas nommer `t3dd_reflect` ; `t3dd_reflect` le **réexporte**, et ses signatures
ne changent pas. `t3dd_base` n'y voit que des rangs ; **la réflexion en donne le sens**, par le
`TypeDesc` de chaque niveau : dans une structure ou un n-uplet, le rang du champ ; dans une liste
ou un tableau, l'indice de l'élément ; dans une énumération à données, **deux pas**, le rang de la
variante puis celui du champ (le chemin se lit alors depuis la seule description, et un chemin
vers une variante qui n'est pas la variante courante est refusé, `ReflectError::NoSuchField`) ;
`Option` ne prend pas de pas. La réflexion écrit la forme en noms (`/spawn/count`,
`/items/3/count`, `/shape/sphere/radius`) depuis le type de départ (`write_path_names`). La
capacité est celle de `core.md` : 31 octets de rangs, au moins 6 pas de toute taille et jusqu'à 31
pas de rang sous 128. Ce qu'elle laisse dehors est vérifié : le test
`declared_types_fit_field_paths` (L1) parcourt chaque type déclaré, sans entrer deux fois dans un
type récursif, et refuse celui dont le chemin le plus long vers un champ, en comptant 5 octets par
indice de liste, dépasse la capacité, en nommant le type et le chemin ; dans un type récursif, un
chemin trop long est refusé là où il faudrait le construire (`ReflectError::PathTooLong` : une
liaison d'interface, un pas d'édition de la scène), et le lecteur de valeurs continue sa lecture
et écrit dans ses erreurs un chemin marqué tronqué.

**Une seule dérivation, et des lecteurs éprouvés** (`commandes.md` §3.3.1, contestation B7).
Trois voies :

| Voie | Ce qu'elle donne | Ce qu'elle coûte |
|------|------------------|------------------|
| **(c) retenue** — garder des analyseurs éprouvés pour la syntaxe (`serde_json` pour les commandes, `toml_edit` pour les réglages, `toml_parser` pour la scène), et **un seul lecteur et un seul écrivain du sens**, pilotés par la réflexion, **écrits une fois** dans `t3dd_reflect` (ci-dessous : lecteur à événements, adaptateurs `serde` en option), sans aucune dérivation `serde` sur nos types | une seule source des noms, des bornes et des champs inconnus (refusés pour une commande ; pour la scène, la graine peut les garder dans un réceptacle, au choix de `scene.md`) ; des lecteurs éprouvés ; rien à écrire par format ni par type | un appel indirect par champ (lecture hors des frames : commandes, fichiers) ; `serde` sans dérivation dans `t3dd_reflect` (`serde` 1.0.229 tire seulement `serde_core`, licences contrôlées : ok) ; les messages d'erreur sont écrits une fois, avec le chemin du champ et la plage admise. Essai D (§10) : aller-retour JSON exact, valeur hors bornes et champ inconnu refusés, sans dérivation |
| (a) un lecteur et un écrivain JSON à nous, pilotés par la réflexion | une seule dérivation | réécrire un lecteur JSON, puis un par format (réglages, scène) |
| (b) garder la dérivation `serde` à côté | rien à écrire | deux dérivations par type qui peuvent diverger ; un test `reflect_names_match_serde` ; deux coûts de compilation |

**Retenue** (tour d'accord, point 6) : aucune dérivation `serde` sur nos types ; **un seul
lecteur de valeurs et un seul écrivain, pilotés par la réflexion, dans `t3dd_reflect`** ;
`t3dd_command` (JSON par `serde_json`), `t3dd_settings` (TOML par `toml_edit`) et `t3dd_scene`
(TOML en flux par `toml_parser`) l'emploient.

**Un lecteur à événements, deux entrées.** Les trois formats n'arrivent pas sous la même forme :
`serde_json` pilote un visiteur `serde` ; `toml_parser` 1.1.5 est un analyseur « qui pousse » des
événements avec leur empan, sans arbre ni `serde` (sa documentation :
https://docs.rs/toml_parser/latest/toml_parser/) ; `toml_edit` 0.25.19 rend un arbre dont chaque
valeur garde sa position (et n'offre `serde` que par une option, qui tire `serde_core` et
`serde_spanned` : https://docs.rs/crate/toml_edit/latest/features). Le cœur est donc un **lecteur à
événements**, sans `serde` :

| Pièce | Où | Ce qu'elle fait | Qui l'emploie |
|-------|----|-----------------|---------------|
| `ReflectReader` | `t3dd_reflect`, toujours | remplit une `&mut dyn Reflect` (partie de sa valeur de départ) à partir d'**événements de valeur** : début et fin de table, clé, début et fin de liste, scalaire avec son genre (entier, flottant, booléen, texte) et son **empan** dans le texte. Typage strict (un texte n'est jamais un nombre, un flottant jamais un entier), bornes, longueurs et motifs vérifiés pendant la lecture, une seule passe ; noms de champ et de variante, puis leurs **alias** seulement si le nom est inconnu ; champs inconnus refusés, ou gardés selon l'appelant : le lecteur saute alors la valeur et rend au réceptacle de l'appelant le chemin du champ et l'**empan de toute la valeur**, dont l'appelant tire le **texte d'origine** (`scene.md` §3.4 : l'écrivain le remet à l'identique). Ni nom de structure réservé ni `serde_spanned` : les événements portent déjà les empans. Chaque erreur donne le chemin du champ (`/spawn/count`), la plage admise et l'empan | `t3dd_scene` (événements de `toml_parser`, en flux, sans arbre) ; `t3dd_settings` (parcours de l'arbre de `toml_edit`, positions comprises) |
| `ReflectSeed` | `t3dd_reflect`, option `serde` | adaptateur : un `serde::de::DeserializeSeed` qui traduit les appels du visiteur `serde` en événements pour `ReflectReader` ; les erreurs sont les mêmes, plus la ligne et la colonne de `serde_json` | `t3dd_command` (JSON) |
| écrivain : `Reflect::visit` et `ValueVisitor` | `t3dd_reflect`, toujours | parcourt une valeur, champ par champ, dans l'ordre de déclaration, avec les noms stables | `t3dd_scene` et `t3dd_settings` écrivent leur TOML par ce parcours (`toml_writer`, `toml_edit`) |
| `ValueToSerde` | `t3dd_reflect`, option `serde` | adaptateur : `serde::Serialize` pour une `&dyn Reflect`, au-dessus du même parcours | `t3dd_command` (résultats JSON) |

L'option `serde` n'expose que ces deux adaptateurs et la conversion de `ReflectError` en erreur
`serde` ; elle tire `serde` 1.0.229 sans dérivation (qui ne tire que `serde_core`). `t3dd_settings`
et `t3dd_scene` n'ont pas besoin de `serde` du tout. Deux couches de syntaxe TOML coexistent
(`toml_edit` pour les réglages, qui réécrit un fichier en gardant sa forme ; `toml_parser` seul
pour la scène, en flux) et partagent le même analyseur de base (`toml_edit` lit par
`toml_parser`) : le point 6 du tour d'accord l'admet ; chacun dit pourquoi dans son design.

**Les alias sur les variantes d'énumération** (`scene.md` attente 4) : `#[reflect(alias("ancien"))]`
se pose aussi sur une variante ; `VariantDesc` porte ses alias ; le lecteur ne les consulte que si
le nom lu est inconnu, comme pour les champs et les types (EX-25).

**Ce que `commandes.md` demande en plus, et ce que ce design donne :**

- **une valeur de départ pour tout type d'argument** : `TypeDesc::default_value` (§4). Elle
  est facultative en général (un handle d'entité n'a pas de défaut qui ait un sens) ; la
  dérivation la remplit quand le type implémente `Default` ou quand chaque champ a un
  `#[reflect(default = …)]` ou un type qui en a une. Un type sans valeur de départ ne peut
  pas servir d'argument : c'est l'enregistrement de la commande qui le refuse, en nommant le
  champ fautif, avant tout démarrage ;
- **`field_mut` par rang pour tout type d'argument** : déjà dans le trait `Reflect`, pour
  tout type dérivé ; les types fournis (`Option`, `Vec`, tableaux, énumérations) l'ont aussi,
  par rang d'élément ou de variante ;
- **un seul endroit pour la graine et l'écrivain** : `t3dd_reflect`, tranché par le tour
  d'accord ; `t3dd_command` n'écrit pas les siens.

### 3.15 Ce que le monde fournit à `scene.md`, et ce qu'il lui laisse

| `scene.md` aura besoin de | Ce design le fournit | Où |
|---------------------------|----------------------|-----|
| retrouver un type de composant par le nom écrit dans un document, même ancien | registre par nom stable, alias, version et empreinte de forme de chaque type ; module propriétaire, pour nommer un module absent | §3.4, §3.14 |
| créer et lire un composant sans connaître son type à la compilation | `World::insert_reflected(entity, key, &dyn Reflect)` — qui **marque la ligne changée** à la version du nœud qui l'appelle, comme toute écriture (attente 8) — et `read_reflected(entity, key)` (une valeur réfléchie empruntée), avec l'accès exclusif ; `World::type_by_name` (nom stable, alias, module absent nommé par le préfixe du nom) ; valeurs construites depuis le défaut du type puis remplies champ par champ | §3.4, §3.14, §4 |
| ranger les valeurs du document sans une allocation par valeur, et les projeter sans conversion par valeur (attente 1) | colonne détachée par type (`DetachedColumn`), hors archétype, qui copie des lignes vers une autre colonne détachée, dont celles d'un `CreationBatch` ; `Clone` exigé des composants `authored` (attente 7) | §3.8 |
| réserver les handles de tous les objets avant la création, pour remplir les références (`scene.md` §3.11) | `World::reserve_entities`, dans un nœud exclusif (frontière ou lot de service) : de vrais `EntityHandle`, connus d'avance, dans un ordre déterministe ; `EcsError::Reserved` tant que l'entité n'est pas créée | §3.3 |
| une référence pendante (attente 3) | `EntityHandle::DANGLING`, toujours `Stale` | §3.3 |
| un lien vers un objet d'un autre document (attente 5) | `ObjectLink { document, object }`, type du socle | §3.3 |
| des identités qui ne s'écrasent pas (attente 6) | l'index des identités stables refuse une identité présente (`IdentityTaken`, ou ajout retiré et signalé pour un changement différé) | §3.3 |
| retrouver une entité par son identité de document | composant `StableIdentity` et son index | §3.3 |
| un nom lisible séparé de l'identité (Q-22) | composant `Name` | §3.3 |
| la hiérarchie et le placement | `ParentLink`, `HierarchyLinks`, `Placement`, `GlobalPlacement` | §3.12 |
| charger beaucoup d'entités sans bloquer la frame (EX-31 ; attente 2) | `CreationBatch` : sections par archétype en colonnes détachées, handles réservés en bloc, **groupes jamais coupés** ; appliqué dans un nœud exclusif (frontière ou lot de service) sous un budget en fraction du pas ; un groupe trop gros est appliqué entier et compté | §3.8 |
| savoir ce qui a changé dans le monde pour mettre le document à jour (jeu dans l'éditeur, enregistrement incrémental) | marques de ligne par composant et journal de structure, par version ; un composant de rôle `authored` — tout ce que la scène écrit — est suivi par ligne d'office, quel que soit `ecs.change.default_tracking` (§3.6, Q-ECS3) | §3.6 |
| savoir ce qui s'enregistre | le rôle de chaque type (`authored` seulement) et le drapeau `saved` de chaque champ | §3.2, §3.14 |
| remapper les références entre entités à l'enregistrement et au chargement | champs de genre `entity_ref` décrits par la réflexion | §3.14 |
| vérifier qu'un monde rechargé est le même | empreinte de **contenu** (§3.16) : entités rangées par `StableIdentity`, composants par nom stable, références d'entité remplacées par l'identité stable de leur cible ; la même d'une construction et d'une machine à l'autre | §3.16 |
| le défaut d'un type (EX-8, EX-24, Q-17) | `TypeDesc::default_value` | §3.14 |
| relire un ancien nom de variante (EX-25 ; attente 4) | alias sur les variantes d'énumération | §3.14 |
| lire et écrire le texte de la scène en flux | `ReflectReader` (événements de `toml_parser`, sans `serde`) et le parcours `visit` pour écrire | §3.14 |

Ce que ce design **laisse** à `scene.md` : le format du document en source et sa forme
textuelle ; les versions du document et leur migration (EX-21, EX-22) ; les renommages
déclarés au-delà des alias de type et de champ ; ce qui est fait d'une donnée que le code ne
connaît plus (EX-23) et d'un type dont le module est absent (gardé dans le document, jamais
dans le monde) ; la politique des défauts, gravés ou hérités (EX-24, Q-17) ; les compositions,
variantes et surcharges (EX-26, EX-27) ; la source des identités stables d'un document et
leur politique de copie (EX-28) ; les liens entre documents (EX-29) ; l'annulation (EX-30,
`StepSink` de `commandes.md`) ; la projection document → monde et le lien vivant entre les
deux ; le calendrier de mise en place progressive (EX-31) au-delà de `CreationBatch` ; le chemin
lisible d'une entité (EX-14) ; la fusion de deux versions (Q-20).

### 3.16 Les commandes et l'accès au monde

**`WorldRead` et `WorldAccess`** (`commandes.md` `1a9ad54`, §4). Les deux traits sont définis
par `commandes.md` dans `t3dd_command` (la crate des commandes ne dépend pas du monde, §3.1) :
`WorldRead` (`with_resource`, `as_any`) pour lire, `WorldAccess: WorldRead`
(`with_resource_mut`, `as_any_mut`) pour écrire. Ce design les implémente ainsi :

- **`World` implémente les deux.** `as_any` rend `&World`, `as_any_mut` `&mut World` : les
  commandes `entity.*`, `component.*`, `world.*`, `system.*` de ce design reçoivent le vrai
  type ; les autres domaines lisent par la réflexion. Les écritures prennent `&mut World` dans
  le nœud 1 de la frontière, l'une après l'autre ;
- **la vue du nœud de lecture implémente `WorldRead`.** Le nœud 2 de la frontière (« lectures
  de la frontière », construit par `t3dd_frame`) tient une `StorageShare`, prise à la liaison
  de son graphe (§3.9) ; dans chaque tâche, il lit par elle (amendement 26 point 1 : la part implémente
  `WorldRead`, sans type de vue entre les deux), qui emprunte
  en partagé, à la demande et sans attente, les magasins et ressources que la lecture touche, et
  les rend à sa fin. Son `as_any` rend la part elle-même, dont les méthodes de lecture
  (`entity.get`, `component.get`, `world.*` en lecture) sont celles de `World` en lecture.
  Plusieurs lectures tournent ainsi **en parallèle**, sans `&World` partagé entre tâches ;
- **l'accès à une ressource passe par une fermeture** (`with_resource`, `with_resource_mut`), et
  non par une référence rendue : une ressource vit dans une cellule à emprunt contrôlé que les
  nœuds tiennent aussi, et la garde d'emprunt doit vivre le temps de l'accès ;
- **la table des lectures de la frontière est une ressource du monde de chaque piste.** Son type,
  `BoundaryReads`, est à `t3dd_command`, qui ne connaît pas l'ECS ; ce design l'enveloppe dans
  une ressource du socle (`BoundaryReadsResource`), créée avec chaque monde, que `with_resource`
  trouve par le `TypeId` de `BoundaryReads`. Le nœud 1 y range les lectures du pas (`&mut`) ; le
  nœud 2 la lit en partagé, et l'état de chaque lecture y est un mot atomique que les tâches de
  lecture posent sans prise exclusive. Ce n'est pas une donnée de jeu : aucun système ne la
  déclare, et ses changements ne réveillent personne (sa version de type n'avance que par le
  nœud 1).

**Classes d'effet.** Les commandes de ce design agissent sur le **monde vivant** : leur
classe est `control` (`commandes.md` §3.4 : « monde vivant en jeu ») ou `observe`. Modifier
le **document** passe par les commandes `scene.*` (classe `edit`, un pas d'annulation), qui
projettent leur effet dans le monde. Un agent qui veut un changement enregistré et annulable
appelle `scene.*` ; celui qui veut agir sur une partie en cours appelle `entity.*`.

**L'empreinte du monde** (`commandes.md`, test `effect_matches_reach` ; `scene.md`). Deux
formes, calculées par un parcours en lecture avec l'empreinte de contenu BLAKE3 de `core.md`
(`ContentHash`), sans allocation :

| Forme | Ce qu'elle couvre | Sert à |
|-------|-------------------|--------|
| `layout` | toutes les entités dans l'ordre de leur index, leur génération, leur archétype désigné par l'ensemble trié des **noms stables** de ses types, leur rang de ligne, leurs composants **rangés par nom stable**, chaque valeur par la réflexion (flottants par leurs bits) | rejeu et invariance (§3.8) : le même script donne le même monde avec deux tailles de bloc et à 1, 2, 3, 8, 64 participants. Elle ne lit ni clé de type, ni taille de bloc, ni adresse : rien de la machine. Elle dépend de l'ensemble des modules présents (un module absent n'a pas de composants), ce qui est voulu : c'est un autre monde |
| `content` | les entités qui ont un `StableIdentity`, rangées par elle ; leurs composants `authored` **rangés par nom stable** ; les références d'entité remplacées par l'identité stable de leur cible | enregistrer, recharger, comparer : deux constructions du même jeu, deux machines, rendent la même empreinte pour le même contenu |

### 3.17 Le multijoueur par défaut : ce que le monde porte dès P1 (DEC-136)

**La règle.** Le mainteneur veut que tout soit pensé pour le multijoueur dès P1, et qu'un jeu
solo puisse retirer les modules du réseau et du serveur sans rien payer pour eux (DEC-136 et sa
précision du 2026-11-18). D'où deux étages, que ce design tient séparés :

| Étage | Ce qu'il contient | Ce qu'il coûte à un jeu solo sans module réseau |
|-------|-------------------|-------------------------------------------------|
| **la forme**, toujours là (socle) | drapeau `predicted` par type, commutateur `Predicted` par entité, systèmes et ressources `predicted`, empreintes par composant, `WorldSeed` et `Random`, `PlayersResource`, refus des écritures hors de l'autorité, plusieurs mondes sans rien de global, et trois points d'accroche génériques (fenêtre minimale du journal de structure, puits des lignes retirées, contrôle des enregistrements) | des descripteurs statiques, une ressource de 16 octets, la table des joueurs par monde ; aucune marque de plus, aucun nœud, aucune copie ; le refus de l'autorité, éteint, coûte une lecture de booléen par point d'application |
| **la mécanique**, sous l'option `rollback` (photo du pas, retour en arrière, cimetière) et l'option `replication` (marques imposées par `replicated`), toutes deux dans le seul lot `ecs-L10` pour la première, et réduites à une constante lue à l'inscription des types pour la seconde | §3.17.2 | **rien** : un jeu qui ne prend pas le module réseau n'active pas ces options, leur code n'est pas compilé (DEC-101) ; preuve par la marque de construction de `core.md` §3.6 |

Un jeu solo est donc **un seul monde qui fait foi** : ni seconde piste, ni copie, ni
sérialisation, ni prédiction, ni anneau de retour en arrière (`frame.md` §3.15). Sa logique
est la même que celle d'un serveur : les mêmes systèmes, les mêmes commandes estampillées
(`commandes.md` §3.16).

#### 3.17.1 La forme, toujours là

**Ce qui se prédit, déclaré par type.** `#[component(predicted)]` dit qu'un client garde de ce
composant une copie qu'il fait avancer seul puis corrige. La dérivation exige `Copy` (une
photo est une copie de lignes) et le stockage dense (le magasin par clé n'a pas de colonnes à
ombrer en P1 : un amendement l'ouvrira si un besoin le montre), et refuse `tracking = "chunks"`.
`#[resource(predicted)]` fait de même pour une ressource, qui est soit `Copy`, soit d'une
**capacité fixée à sa création** et copiable sans allocation (trait `RollbackCopy` :
`copy_into(&self, dst: &mut Self)`, la réserve de la photo étant prise à la création, de même
capacité) : c'est le cas de `PlayersResource`, dont la table a la capacité
`command.play.max_players` (`commandes.md` §3.16), et de `WorldSeed`, qui est `Copy`. Un
composant non prédit n'est jamais photographié : ce qui fait foi est reçu du serveur (P9), ce
qui est local (rendu, interface) ne se rejoue pas — la règle que l'étude dégage
(`docs/references/etude-multijoueur.md`, « Ce qui doit être exclu du retour en arrière ») ; son,
effets, interface, caméra restent hors de la photo, et leurs effets sortent datés par pas
(`frame.md` §3.15).

**Ce qui se prédit, choisi par entité.** Le commutateur `Predicted` (un bit par ligne, §3.5)
marque les entités qu'un client prédit — son personnage, ce qu'il tient, ce qu'il touche ; P9
le pose et le retire selon la distance ou l'intérêt (la « prédiction coupée » de Photon
Quantum 3, §8). Les autres entités suivent l'état reçu. Basculer le bit ne déplace rien.

**Ce qui tourne dans un monde qui prédit.** `#[system(predicted)]` inscrit un système dans le
**graphe de resimulation** d'une piste qui prédit (`frame.md` §3.15). En portée `marked` (un
client de P9, §3.17.2), ses requêtes y reçoivent le filtre `Enabled<Predicted>` en plus du leur :
une resimulation ne rejoue que l'ensemble prédit,
ce qui est la condition pour qu'elle tienne dans une image à 120 pas par seconde (12 pas à
rejouer pour 100 ms d'aller-retour, 24 pour 200 ms ; même étude, « Coût d'une mauvaise
prédiction »).

**Les systèmes dérivés** (`#[system(predicted, derived)]`). Un système qui n'écrit que des types
**déduits** d'autres types (`#[component(predicted, derived)]`) et qui donne le même résultat
quand il tourne deux fois (la propagation des placements, qui ne calcule `GlobalPlacement` qu'à
partir de `Placement` et de la hiérarchie) garde le comportement `predicted` — il est dans le
graphe de resimulation, ses types sont photographiés — mais **ne reçoit jamais le filtre
d'entités** : ni dans le graphe de resimulation, ni dans le graphe du pas d'un monde en `remote`.
Chez un client de P9, il recalcule donc la position monde des entités reçues du serveur comme de
celles qu'il prédit (test `derived_system_ignores_entity_filter`). La dérivation refuse
`derived` sur un système qui écrit un type non déduit.

**Dans le graphe du pas**, le filtre ne s'ajoute que dans un monde en `remote`
(ci-dessous), dont l'autorité est sur une autre machine et qui reçoit l'état des autres
entités ; ailleurs — un monde qui fait foi, ou une piste solo rendue `predicting` pour pouvoir
rembobiner (`frame.md` §3.15) — le graphe du pas est celui d'aujourd'hui, et rendre une piste
`predicting` ne change rien à ce que fait le jeu (test `resim_enable_changes_nothing`,
`frame.md` §12).

**Ce qui s'écrit hors de l'autorité est refusé** (DEC-136, point 4). Le monde a un mode
d'autorité, `ecs.authority.check` (§9), par monde : `off` (le monde qui fait foi, et la piste
miroir de P1, qui rejoue tout en marche liée, `frame.md` §3.15) ou `remote` (un monde qui prédit
et dont l'autorité est ailleurs, P9). En `remote`, trois règles, sans coût par ligne :

- **un système d'autorité ne tourne pas** : un système qui n'est pas `predicted` et qui écrit un
  type `replicated` est un système du monde qui fait foi ; à la compilation du graphe d'une piste
  en `remote`, il n'y est pas placé, et la liste de ces systèmes se lit (`system.list`, champ
  `authority_only`). Ce qu'il aurait écrit arrive par la réplication (P9). Un système non prédit
  qui n'écrit que des types locaux (un effet, une interface) tourne ;
- **la structure d'une entité dont on n'a pas l'autorité ne change pas** : au nœud de plan, qui
  lit déjà chaque enregistrement (§3.8), une destruction, un ajout ou un retrait visant une
  entité dont `Authority.owner` n'est pas la machine du monde (`World::local_machine`) et qui ne
  porte pas `Predicted` est retiré, compté (`authority_refused` dans `world.status`) et signalé
  (`world.authority_refused`) ;
- **ses valeurs non plus**, par les deux chemins qui restent hors des systèmes : une écriture
  différée (`DeferredWriter` qui vise un handle) est refusée au même nœud de plan ; une écriture
  d'un gestionnaire de commande de jeu (`PlayCtx`, au nœud 1, hors du chemin chaud des systèmes)
  passe par un accès au monde qui, dans un monde en `remote`, lit `Authority` et `Predicted`
  de l'entité visée avant d'écrire et refuse de même. Un système prédit n'écrit que des entités
  `Predicted` (son filtre), un système d'autorité n'est pas dans le graphe : il ne reste aucun
  chemin d'écriture non contrôlé, hors des commandes d'outil (ci-dessous).

En `off`, le nœud de plan et l'accès du nœud 1 lisent un booléen et passent : rien n'est payé
quand il n'y a qu'une machine. Le mode se pose par `World::set_authority_check` (lot L5, l'API du
monde : les tests de L5 et L6 s'en servent) ; le réglage `ecs.authority.check` (lot L8) ne fait
qu'appeler cette fonction à son application. Une commande d'outil (`component.set`) sur un monde qui prédit reste permise (elle
sert au débogage), et l'état reçu l'écrasera.

**Empreintes par composant** (détecter une désynchronisation, P9 ; prouver l'accord du solo et
du multijoueur, `frame.md` §12). `World::fingerprint_components(filter, keys, out)` rend, pour
chaque type du filtre, `(nom stable, ContentHash)`, **rangés par nom stable**, jamais par clé de
type (une clé est locale à une construction, §3.4) ; les entités rangées par **identité** —
`NetIdentity` si elle existe, sinon `StableIdentity`, sinon (forme `layout`) l'index —, les
flottants par leurs bits, **chaque NaN ramené à un seul motif** et `-0.0` gardé : deux machines
qui ont le même état rendent la même empreinte, même si leurs mondes n'ont pas les mêmes modules
ni le même nombre de workers. Calculée à la demande (une commande, un test, une tâche de P9 dans
le nœud de lecture de la frontière) : rien quand personne ne la demande.

**L'aléa est dans le monde.** Le monde porte `WorldSeed` (128 bits, ressource `predicted`),
posée à sa création à partir de la graine de session (`id.session_seed`) et de son rang de
création, donc la même au rejeu, et imposée par le monde qui fait foi à ses clients
(`frame.md` §3.15, P9). Le paramètre `Random` ne tient **aucun état** et n'a pas de générateur à
lui : `random.draw(key, tick, index)` appelle **`t3dd_math::draw`**, le seul générateur du moteur
(Philox 4×32 à 10 tours, sans état, entiers seulement, `core.md` §3.16 point 2), avec pour clé
`t3dd_math::draw::key_from_seed(WorldSeed)` (la moitié haute de la graine en clé de Philox, la moitié
basse en compteur : les 128 bits comptent), **calculée une fois par monde, à sa création, et jamais
enregistrée** (elle se recalcule de `WorldSeed`, qui seule est gardée et photographiée), et pour
compteur (clé de l'entité, pas, rang) — la clé de l'entité
étant l'identité réseau ou stable d'une entité, ou une clé du jeu. Aucune écriture, donc aucun conflit entre systèmes, aucune dépendance au nombre de
workers, au découpage ou à l'ordre des tâches, et la même valeur en resimulation. Un générateur
à état partagé dépendrait de l'ordre des tirages : rejeté (§11).

**Plusieurs mondes par processus, rien de global.** Un serveur tient plusieurs canaux, donc
plusieurs mondes (P9b) ; un hôte apparié en tient deux (`frame.md` §3.15). Le monde est déjà une
valeur sans état global (§4 : aucune `static` mutable dans `t3dd_ecs`) ; le seul compteur du
processus est celui qui donne les `WorldId`, un identifiant, pas un état de jeu. Ce que ce design
ajoute : un test (`worlds_share_nothing`, §12) et une revue qui refuse toute `static` mutable
dans la crate.

**L'ordre ne dépend pas des workers.** C'est déjà le contrat (§3.7, §3.8,
`same_world_any_machine`) ; il vaut aussi dans le graphe de resimulation, qui est un graphe du
pas comme un autre.

**Les joueurs** (`commandes.md` §3.16). `PlayersResource` enveloppe la `PlayerTable` de
`t3dd_command`, comme `BoundaryReadsResource` (§3.16) : créée avec chaque monde (lot L5, avec les
autres ressources du socle), à la capacité `command.play.max_players`, déclarée `predicted`
(`RollbackCopy`), lue et écrite au seul nœud 1.

**Trois points d'accroche génériques**, posés par les lots du socle et dont la mécanique se sert
sans que le socle la connaisse :

- `World::require_log_window(reader, ticks)` (lot L4) : un lecteur du journal de structure
  demande une fenêtre minimale ; la fenêtre gardée est le plus grand de
  `ecs.log.retained_ticks` et des demandes, toujours sous `ecs.log.max_bytes`. La réplication
  (P9) et le retour en arrière s'en servent ;
- un **puits des lignes retirées** par magasin (lot L5) : au nœud de magasin, une ligne qu'un
  retrait ou une destruction jetterait est d'abord remise au puits inscrit, s'il y en a un
  (une lecture d'un `Option` par magasin et par application ; aucun sinon) ; pour une
  destruction, le puits dit aussi au nœud « entités et journal » si l'index part dans la liste
  libre ou s'il est **retenu**, jusqu'à ce que le puits le rende (`World::release_index`). Le
  cimetière de L10 en est un ;
- un **contrôle des enregistrements** au nœud de plan (lot L5, `RecordCheck`) : facultatif, lu
  **une fois par application** (un `Option`) ; sans rien de branché, le nœud de plan fait
  exactement ce qu'il faisait, aucun test par enregistrement (test
  `plan_node_without_check_costs_the_same`, L5). Branché, il reçoit chaque voie de changements
  différés avec **le système qui l'a écrite** — les voies sont déjà une par système `Structural`
  et par participant (§3.8), donc l'origine d'un enregistrement est celle de sa voie, sans champ
  de plus — et peut refuser un enregistrement (compté). L10 y branche, en portée `all`, la
  vérification qu'un enregistrement reste dans ce que son système a déclaré (`touches`,
  `destroys_with`, §3.8).

#### 3.17.2 La mécanique, sous l'option `rollback` (lot `ecs-L10`)

Elle n'existe que dans un build qui a l'option, et ne travaille que dans un monde dont la
fenêtre (`ecs.rollback.window_ticks`) n'est pas nulle — un monde qui prédit. Le monde qui fait
foi, en solo comme sur un serveur, a une fenêtre nulle : il ne paie rien.

**La portée du retour** (`RollbackScope`, posée par `World::set_rollback_scope`, que
`frame.resim.enable` appelle, `frame.md` §3.15) dit quelles entités sont suivies :

- **`all`** (la portée d'un monde dont l'autorité est locale : rembobiner une partie, DEC-132) :
  toute entité qui porte au moins un type `predicted` est suivie, celles qui naîtront comprises,
  sans aucun bit par entité (c'est son archétype qui le dit, une fois par bloc), et toute entité
  née d'un système `predicted`, même sans type `predicted` (le journal de structure garde le
  système qui l'a fait naître). Elle tient sous une règle sur les descripteurs, vérifiée par
  `frame.resim.enable` et à chaque compilation d'un graphe du monde (`frame.md` §3.15) : un
  système non `predicted` n'écrit aucun type `predicted`, ni en valeur ni en structure ; un
  système `predicted` n'écrit que des types et ressources `predicted`, ou des sorties datées et
  dédoublonnées (effets, sujets, commandes envoyées). La fonction qui la lit,
  `check_rollback_all_scope`, est à L10 ;
- **`marked`** (la portée d'un client de P9) : seules les entités qui portent `Predicted`.

Dans la suite, « entité suivie » veut dire l'une ou l'autre selon la portée. Le filtre
`Enabled<Predicted>` du graphe de resimulation (§3.17.1) ne s'ajoute qu'en portée `marked`.

**La photo d'un pas ne coûte que ce qui a changé** (et réutilise les marques de ligne, §3.6 :
un seul mécanisme, D12). Trois formes ont été pesées (§11) ; retenue, l'**ombre** :

- pour chaque type `predicted`, une **colonne d'ombre** par colonne de magasin, qui garde la
  valeur de chaque ligne à la fin du pas précédent ;
- à la fin de chaque pas, un **nœud de photo par magasin prédit** (parallèle, à côté de la
  publication, dans le gabarit que L10 remet à `frame.md` §3.15) : si la version du type n'a pas
  bougé pendant le pas (une lecture), rien ; sinon, pour chaque bloc changé, pour chaque ligne
  marquée pendant le pas, il met l'ombre à jour et, **si l'entité est suivie** (en portée `all`,
  toujours ; en portée `marked`, un bit du même bloc, §3.5), range d'abord `(entité, ancienne
  valeur prise dans l'ombre)` dans le **segment du pas** de ce magasin. Aucune écriture de plus sur le chemin chaud des systèmes.
  **Ce qui se photographie est donc exactement ce qu'une resimulation rejoue** : les lignes
  prédites des entités suivies, celles que voient les systèmes du graphe de resimulation. En
  portée `marked`, une entité sans `Predicted` n'est ni remise ni rejouée : un retour suivi d'une
  rafale la laisse telle qu'elle est (test `resim_on_unmarked_world_is_identity`) ;
- **le commutateur basculé dans la fenêtre** (portée `marked` ; P9 le fait sans cesse). Poser
  `Predicted` au pas k : le nœud de photo du pas k range aussi, pour cette entité, ses lignes
  prédites telles qu'elles étaient à la fin du pas k − 1 (l'ombre), et note le basculement ; un
  retour à N ≥ k − 1 est exact ; un retour plus ancien ramène l'entité à son état de la fin du
  pas k − 1 et retire le bit (son état d'avant n'était pas suivi : chez un client, c'est l'état
  reçu, que P9 réécrit), et le compte (`unmarked_before_floor` dans `world.rollback.status`).
  Retirer `Predicted` au pas k : l'entité **reste suivie jusqu'à ce que k passe sous le
  plancher**, si bien qu'un retour à N < k la remet exactement et repose le bit ; la rafale, elle,
  suit le bit courant ;
- les ressources `predicted` : leur ancienne valeur entière, copiée dans la réserve prise à leur
  création (`RollbackCopy`), si leur version a bougé ;
- la **structure** : le journal de structure garde déjà, par pas, créations, destructions, ajouts
  et retraits ; L10 demande une fenêtre au moins égale à celle du retour
  (`require_log_window`), et ne défait que ce qui touche une entité suivie. Une entité suivie
  détruite, ou dont un composant est retiré, pendant la fenêtre, n'est pas jetée : le puits du cimetière reçoit sa
  ligne (tous ses composants), rangée par pas, une colonne détachée par type (§3.8). **Son index
  est gelé** jusqu'à ce que son pas passe sous le plancher : la table des entités ne le remet pas
  dans la liste libre avant, si bien qu'aucune autre entité ne peut le prendre et que l'entité
  peut revenir avec son handle (test `destroyed_predicted_index_frozen_until_floor`).

Segments par pas, à capacité gardée (`FrameBuffer`) : zéro allocation en régime établi ; au plus
la part de `ecs.rollback.max_bytes` de ce monde (la borne est globale au processus et se partage
entre les mondes qui prédisent), les plus anciens rendus d'abord ; le pas le plus ancien qu'on
peut encore rejoindre est le **plancher**, lu par `world.rollback.status`.

**Revenir au pas N** (`World::rollback_to(N)`, nœud exclusif : le premier nœud d'un lot de
resimulation, ou `frame.rollback.restore`, `frame.md` §3.15). Du pas le plus récent jusqu'à
N + 1 : remettre les anciennes valeurs de chaque segment ; défaire la structure des entités
suivies dans l'ordre inverse — une entité suivie créée dans la fenêtre (en portée `all`, toute
entité née avec un type `predicted`) est retirée et **sa génération avance** (son handle ne
redevient jamais valable, EX-13 : un handle gardé hors du monde voit `Stale`, jamais une autre
entité ; la resimulation qui la recrée lui donne un handle neuf) ; une entité détruite revient du
cimetière **avec son handle** (c'est la même entité, et son index était gelé) ; un composant
retiré revient, un composant ajouté repart. **Une ligne remise est une écriture** : elle est
marquée à la version du nœud qui la remet, comme toute écriture (§3.6), et la base de versions
continue de croître (`ordonnanceur.md` §3.22) ; la propagation, la publication et la réplication
voient donc ce que le retour a changé, sans cas à part. Coût : O(changements des pas défaits),
sans allocation sous la capacité gardée. Un pas plus ancien que le plancher rend
`EcsError::RollbackTooOld { floor }` : P9 demande alors un état complet (le « saut direct » de
l'étude). L'horloge et la file datée de la piste ne sont pas au monde : c'est `frame.md` §3.15
qui les ramène avec lui.

**Entités créées par la prédiction.** Elles n'ont pas d'identité réseau du serveur ; P9 leur
donne une identité **provisoire** et la remplace à la confirmation. La clé qui permet de les
apparier, `(pas, rang dans l'application du pas)`, est déjà dans le journal de structure : rien
n'est ajouté ici, et la réservation d'un bit « provisoire » dans `NetIdentity` est à P9.

**On ne revient jamais avant un lot d'un service.** Un lot d'origine `Service` (§3.8 : le nœud S4
d'un chargement de scène) est appliqué par un service dont l'état n'est pas dans le monde (la
scène garde ses documents et les handles qu'elle a projetés) : un retour qui le défairait
laisserait la scène pointer vers des handles morts et un demi-niveau. À son application, **le
plancher monte à ce pas**, et `rollback_to` plus ancien rend `EcsError::RollbackBeforeLoad { at,
owner }` (code `ecs.rollback_before_load`, avec le service nommé). Test
`rollback_never_crosses_a_service_batch` (L10). **Un lot `World`** ne fait rien monter : c'est
une suite de naissances suivies, défaites par un retour et refaites par la rafale qui rejoue le
système qui l'a appliqué ; ce système, exclusif, tombe sous les règles de la portée `all`
(`predicted`, et `touches` pour les types qu'il fait naître ; dans un monde en portée `all`, les
types du lot sont comparés à cette déclaration à l'application, une comparaison par section).
Test `world_batch_rewound_and_replayed` (L10, avec `frame-L9` pour la rafale) : une vague de 1 000
entités appliquée au pas 50 par un système exclusif prédit, un retour au pas 40 accepté, la vague
disparue, puis refaite à l'identique par `frame.resim.run`. Le chargement daté de P9 (DEC-169)
pourra revoir la règle des lots de service. **Limite connue, en P1 : une partie éditée en
direct ne se rembobine jamais avant sa dernière édition.** Les paquets de projection et les
éditions de la scène qu'applique l'étape (e) du nœud 1 (`frame.md` §3.7) sont des lots
d'origine `Service { owner: scene }` : chacun fait monter le plancher, et un retour plus ancien
rend `ecs.rollback_before_load` en nommant `scene`. C'est accepté en P1 (l'édition en direct et
le rembobinage servent des moments différents) et écrit dans `docs/manual/rewind.md`. **Limite
connue, pour P6, levée par la troisième passe** : un monde ouvert qui chargerait ses cellules par le
nœud S4 ferait monter le plancher à chaque cellule chargée ; il les charge donc par l'origine
`BatchOrigin::Cell` (§3.22.2, DEC-195), le chargement daté de DEC-169, qui ne fait rien monter et
se rejoue ; la limite ne reste que pour un chargement par S4.

**Ce que la règle 1 demande aux autres modules.** `Placement` étant `predicted`, tout système non
prédit qui l'écrit — la physique de P5, un outil qui déplace des objets en jeu — viole la règle 1
de la portée `all`, et `frame.resim.enable` le refuse (`frame.resim_unpredicted_writer`). Un tel
système se déclare donc `predicted` : P5 le fera pour ses systèmes qui écrivent les placements, et
la page `docs/manual/rewind.md` le dit à l'auteur d'un jeu.

**Ce qui est photographié, et ce qui ne l'est pas.** Les types `predicted` des entités suivies,
leur structure, et les ressources `predicted`, rien d'autre : en portée `marked`, une entité sans
`Predicted` n'est pas remise (et la rafale ne la rejoue pas) ; un composant non prédit d'une
entité prédite n'est pas remis
(il fait foi, ou il est local). Le **pas entier ou rien** (DEC-136, point 4) se lit ainsi : la
structure d'un pas s'applique toute à son point d'application (§3.8), une commande s'applique
entière ou pas du tout (nœud exclusif), ce qui s'écrit hors de l'autorité est refusé (§3.17.1),
et, dans un monde qui prédit, tout ce qui est prédit revient à l'état d'un pas donné. Un pas qui
fait foi ne se « défait » pas ; une faute dans un système y est un défaut, qui arrête la piste
(`frame.md`), pas une règle de jeu. Rendre transactionnelles toutes les écritures de tous les
composants demanderait une ombre du monde entier : rejeté (§11).

**Le même mécanisme sert la compensation de latence** (P9, côté serveur : revenir à l'instant
que voyait un tireur pour valider son tir). Ce n'est pas fait ici, mais P9 n'aura pas de second
historique : un monde qui fait foi peut déclarer une fenêtre sur ses seuls types spatiaux et de
collision, que les mêmes nœuds de photo tiennent ; ce que P9 ajoute est une **vue en lecture « à
l'instant T »**, bâtie sur l'ombre et les segments sans toucher à l'état courant, et la fenêtre
maximale de rembobinage (son réglage).

**La ligne ou le bloc, choisi par une part étalonnée** (seconde passe, T-ECS-5, `etude-p1-ecs.md`
R5). Ranger ligne par ligne coûte une comparaison et une poussée par ligne marquée ; quand presque
tout un bloc a changé, copier le bloc entier dans le segment (une copie de tranche, linéaire) est
plus simple et plus régulier — c'est ce que Photon Quantum garde par défaut (copie `Full`, page
« Frames » de sa documentation, lue par l'étude). Le nœud de photo choisit **par bloc** : si la
part des lignes suivies marquées dans le bloc dépasse `p*`, il range une **entrée de bloc** (le
bloc entier, pris dans l'ombre avant mise à jour) ; sinon les lignes. `p*` ne s'écrit pas en dur :
il vient d'un **étalonnage au démarrage**, à côté de celui de la propagation (§3.12), qui mesure
sur la machine même le coût par ligne des deux formes (`c_ligne`, `c_bloc`) sur un bloc
synthétique, sur les workers de frame ; la forme est prise si
`part × c_ligne > ecs.rollback.block_copy_margin × c_bloc`. Le retour lit les deux sortes
d'entrées de la même façon (une entrée de bloc remet toutes ses lignes). Le choix ne change pas le
résultat au bit près (test `photo_forms_agree`, L10) : il n'entre pas dans l'invariance. Le banc
`prep-ecs-photo-grain` (B3, de 0,1 à 100 % de lignes changées, blocs de 16, 64 et 256 Kio, formes
ligne, bloc, hybride, copie complète) dit si l'hybride n'est battu nulle part au-delà du bruit ;
sinon la forme qui gagne partout reste seule, par amendement (DEC-130). Il tient aussi **le cas à
100 % de lignes changées** que la physique demande (`etude-physique.md` §6) : toutes les entrées
sont alors des entrées de bloc, et rien ne casse.

**La photo complète** (seconde passe ; `etude-physique.md` §6 « photo qui supporte la restauration
complète », `etude-debug.md` §3.4 « des photos espacées pour le retour dans le temps »). La photo
par pas ne garde que la fenêtre ; aller à un pas plus ancien demande un **point d'ancrage** : une
copie entière de ce que le retour remet — toutes les lignes des types `predicted` des entités
suivies, leur structure (table des entités suivies, archétypes de leurs lignes), les ressources
`predicted` — prise **bloc par bloc**, sans comparaison, dans une réserve à capacité gardée.
`World::capture_full(&self, out: &mut FullPhoto)` (nœud exclusif ou nœud de lecture de la frontière :
il ne fait que lire) et `World::restore_full(&mut self, &FullPhoto)` (nœud exclusif) ; une
restauration remet **les mêmes handles** (les index des entités suivies sont ceux de la photo ; une
entité née depuis et absente de la photo voit sa génération avancer, comme au retour) et marque
toutes les lignes remises. Le nombre de photos complètes gardées et leur cadence ne sont pas au
monde : c'est le module qui s'en sert qui les demande (le retour dans le temps de `frame.md`, P8,
P9 pour l'arrivée d'un joueur), dans la borne `ecs.rollback.max_bytes`. Depuis la troisième passe, la
photo complète vit sous l'option `full-photo` (que `rollback` active) : elle sert aussi de photo de
rechargement du code de jeu sans l'option `rollback` ; elle copie alors **tous** les types qui ont des
champs `saved`, pas seulement les types `predicted` (§3.22.6). Tests
`full_photo_restores_same_handles`, `full_photo_after_full_change` (100 % des lignes changées pendant
dix pas, retour exact) et `full_photo_allocates_nothing` (L10).

**Coûts visés, à mesurer** (cibles, pas des mesures), **pour chacune des deux portées** — en
`all`, toute ligne changée d'un type `predicted` est rangée ; en `marked`, celles des seules
entités `Predicted` : photo d'un pas où aucune ligne prédite
n'a changé, une lecture par type prédit ; photo par ligne changée, au plus 5 ns ; retour de 24
pas pour 2 000 entités prédites de 64 octets, au plus 100 µs ; mémoire : l'ombre (une fois la
taille des colonnes prédites) plus les segments, de l'ordre de 8 Mio pour 64 pas de 2 000
entités changées à chaque pas (estimation de l'étude, « Coût par pas à 120 Hz ») ;
0 allocation en régime établi `[à mesurer : bench/ecs-instantane]`.

**Ce qui reste à P9 et P9b**, et pourquoi : décider quand revenir en arrière (comparer l'état
reçu à la prédiction), écrire l'état reçu au pas N, poser et retirer `Predicted`, passer un monde
en `remote`, les identités provisoires, la vue « à l'instant T » de la compensation de latence,
l'envoi d'un état complet à un client qui arrive (P9b : arrivée en cours de partie,
reconnexion) — tous demandent l'état venu d'un serveur, qui n'existe qu'avec le transport.

### 3.18 Les liens entre entités (DEC-151, T-ECS-2)

**Le besoin.** « Ce personnage tient cette épée », « ce joint relie ces deux corps », « ce PNJ
vise ce joueur », « ce joueur est dans ce canal » : des liens d'une entité vers une autre. Écrits à
la main dans chaque module (un champ `entity_ref`), ils n'ont ni **index inverse** (qui me vise ?)
ni **règle de nettoyage** (que devient le lien quand la cible meurt ?) ; chaque module en invente
un, dans un ordre qui peut suivre les threads. Flecs (paires, `DontFragment`) et Bevy (relations
depuis la 0.16, liste inverse tenue par des crochets) en ont fait une donnée de première classe
(`etude-p1-ecs.md` §2.6). Ici, la même chose, dans l'ordre fixé du monde.

**Déclarer un lien.** Un type de lien est un composant déclaré
`#[component(relation(targets = "one" | "many", on_target_destroyed = "remove" | "destroy_source" | "keep_dangling"))]`,
sans taille ou avec une petite charge `Copy` par paire (la raideur d'un joint, par exemple). Sa
réflexion porte le genre `relation` (§3.14) : la scène, les commandes et le réseau savent qu'il
relie deux entités.

**Le stockage : un magasin de paires, hors archétype** — donc **sans fragmenter** les
archétypes : poser ou retirer un lien ne déplace aucune entité. Un tableau dense de paires
`{ source, cible, charge, suivante et précédente de la même source, suivante et précédente de la
même cible }` (rangs de 32 bits), et deux tables de pages indexées par l'index d'entité — la tête
de la liste des liens d'une **source**, la tête de la liste des liens vers une **cible** (l'index
inverse) —, une page mémoire lue au démarrage chacune, allouée au premier lien de la page, comme le
magasin par clé (§3.5). Poser ou retirer une paire coûte O(1) ; énumérer les cibles d'une source
ou les sources d'une cible coûte le nombre de paires. `targets = "one"` : une seconde paire pour la
même source remplace la première, dans l'ordre de la clé. Une paire pèse 32 octets plus sa charge.

**Lire et changer.** Un système lit ou écrit un type de lien comme un composant : l'accès est
déclaré, les conflits sont ceux de l'ordonnanceur (§3.9). Le paramètre `Related<R>` rend
`targets_of(source)` et `sources_of(target)` (deux itérateurs sans allocation). Poser et retirer se
font par le `DeferredWriter` (`relate::<R>(source, target, charge)`, `unrelate::<R>(source,
target)`), donc dans l'ordre de la clé, au point d'application, par le nœud de magasin du type de
lien (en parallèle avec les autres magasins) ; dans un nœud exclusif, `World::relate_now` et
`unrelate_now`. Le journal de structure garde chaque pose et chaque retrait en **deux
enregistrements consécutifs** de 16 octets (la source et le type, puis la cible) : sa forme ne
change pas.

**Le nettoyage, au même point d'application, dans un ordre qui ne dépend de rien d'autre que du
monde.** Au nœud de plan (exclusif), pour chaque destruction d'une entité E, dans l'ordre de la
clé : les paires dont E est la **source** sont retirées ; puis, pour chaque type de lien **dans
l'ordre de son nom stable** (jamais de sa clé, locale à une construction, §3.4 : un serveur et un
client qui n'ont pas les mêmes modules nettoient dans le même ordre), pour chaque paire qui vise E
dans l'ordre de la liste inverse (l'ordre où les paires ont été posées, lui-même fixé), la règle
du type s'applique : `remove` retire la paire ; `destroy_source` détruit la source, ajoutée à la
liste de travail du même nœud (une destruction en cascade, sans rappel, chaque entité au plus une
fois : un ensemble de bits dans l'arène du nœud) ; `keep_dangling` garde la paire, sa cible
devenue `EntityHandle::DANGLING` (une lecture rend `Stale`). Les enregistrements ainsi produits ont
pour clé celle de la destruction qui les cause, suivie de leur rang : l'ordre d'application reste
total et le même à 1 comme à 64 workers. La règle déclarée est le défaut du réglage à clé
`ecs.relation.on_target_destroyed` (un par type de lien, `simulation`, §9) : un jeu peut la changer
sans toucher au code.

**La hiérarchie reste à part.** `ParentLink` est un lien du socle, mais la propagation a besoin de
sa table en ordre de parcours (§3.12), que des listes chaînées ne donnent pas : elle garde sa forme.
`entity.relation.list` la montre en lecture comme le lien `spatial.parent` (L7), pour qu'un outil
n'ait qu'une façon de lire les liens.

**Avec le retour en arrière et la réplication.** Un type de lien peut être `predicted` (entre
entités suivies) : ses poses et retraits sont des changements de structure, que L10 défait comme
un ajout ou un retrait ; le cimetière garde les paires d'une entité suivie détruite. `replicated` :
P9 envoie les paires par identité réseau, comme les références d'entité.

**Ce que cela coûte quand rien ne s'en sert** : un type de lien déclaré mais sans paire n'a aucune
page ; un jeu sans type de lien ne paie rien au nœud de plan (une liste vide de types de lien).
Banc `prep-ecs-relations` (B7 de l'étude) : 10⁵ entités qui visent la même cible, puis la cible
détruite ; magasin de paires contre lien qui fragmente (une paire, un archétype) ; le magasin de
paires est gardé s'il gagne au-delà du bruit, sinon on combine (DEC-130). Tests
`relation_inverse_index_exact`, `relation_cleanup_same_any_machine` (1, 2, 3, 8, 64 participants,
deux jeux de modules : même empreinte), `relation_cascade_destroys_once` (A détruit B, B détruit
A), `relation_does_not_fragment_archetypes`, `relation_rollback_exact` (L10).

### 3.19 Opérations en masse, groupes par clé, passage d'un monde à l'autre (DEC-151)

**Opérations en masse, au niveau du bloc** (T-ECS-3, `etude-p1-ecs.md` R3). Le `DeferredWriter`
gagne `destroy_matching(filtre)`, `insert_matching::<T>(filtre, valeur)` (la même valeur pour
toutes), `remove_matching(filtre, type)` et `create_n(modèle, n)`. Chacune est **un seul
enregistrement** ; le filtre est une requête déclarée par le système à sa construction (statique :
aucune allocation à l'enregistrement). Au nœud de plan, l'enregistrement se déplie dans l'ordre où
la requête parcourrait ses lignes (archétypes dans leur ordre de création, lignes dans l'ordre) :
le monde obtenu est **le même** qu'avec les opérations une par une (test `bulk_matches_per_entity`,
qui compare les empreintes `layout`). Ce que la masse fait gagner :

| Opération | Chemin rapide | Sinon |
|-----------|---------------|-------|
| détruire tout un archétype | ses blocs vont à la réserve (ou à `trim`), **sans échange ligne par ligne** ; la table des entités avance les générations | échanges par magasin, comme aujourd'hui |
| ajouter ou retirer un **marqueur** (type sans taille) à tout un archétype | si l'archétype d'arrivée est vide, la colonne de chaque magasin **change d'archétype** (une entrée de `column_of_archetype`), sans copier une ligne | lignes ajoutées par tranches de bloc |
| créer N depuis un modèle | lignes posées par tranches de bloc (le modèle recopié par tranche, une fois par type) ; handles pris dans l'ordre | — |

Un pas porte ce qu'on lui donne : une masse n'est pas coupée en plusieurs pas (son monde doit être
le même que par entité) ; celui qui veut étaler une vague passe par un `CreationBatch` d'origine
`World` (§3.8). Banc `prep-ecs-masse` (B2 de l'étude : 10⁵ et 10⁶ entités, trois formes
d'archétype, marqueur et composant de 16 octets ; temps du pire pas publié). Les commandes prennent
la même forme par filtre (§9) : `entity.destroy {with, without}`, `component.add {with, without}`,
`component.remove {with, without}`. Tests `bulk_matches_per_entity`,
`bulk_destroy_whole_archetype_moves_no_row`, `bulk_marker_relabels_columns`, `bulk_allocates_nothing`
(L5).

**Regrouper par clé, parcourir un seul groupe** (T-ECS-4, `etude-p1-ecs.md` R4 ; Flecs `group_by`).
Un composant déclaré `#[component(group_key)]` (un entier non signé de 32 bits au plus, ou une
`CellKey` depuis la troisième passe, §3.22.1 ; dense, `Copy`) range les lignes de chaque archétype qui le porte en **une suite de blocs par valeur de la
clé** (un groupe : toutes les colonnes de l'archétype découpées pareil). `Query::groups()` rend
les groupes dans l'ordre croissant des clés, `Query::group(k)` ne parcourt **que** les blocs du
groupe `k` (une recherche dans une petite table triée par archétype, puis des blocs contigus) ; un
groupe se parcourt donc linéairement, comme un archétype. La clé ne s'écrit pas pendant un
parcours : changer de groupe déplace la ligne, c'est un changement de structure
(`DeferredWriter::regroup::<K>(entité, valeur)`), appliqué par les nœuds de magasin comme un
déplacement entre deux colonnes du même archétype. **L'ordre reste indépendant de la machine** :
le rang d'une ligne dans son archétype devient (clé du groupe, rang dans le groupe), le plan range
ses blocs par (archétype, groupe, bloc), et chaque groupe commence à un bloc entier — la somme par
paires de `ReduceInOrder` reste alignée, et la taille des blocs ne change toujours rien (§3.8).
Ce qu'il coûte : le dernier bloc de chaque groupe est partiel (la place perdue compte dans
`ecs.archetype.warn_tail_fraction`, qui nomme le type de clé) ; un jeu sans composant `group_key`
ne paie rien (test `groups_cost_nothing_when_unused`). Qui s'en sert : la propagation par niveaux
(la profondeur comme clé, §3.12), seulement si le banc le justifie ; les cellules du monde (P6) ;
les classes de détail (P3). Banc `prep-ecs-groupes` (B4 : 10⁶ entités en 1 000 cellules ;
profondeur 1 à 6) : le parcours d'un groupe contre le parcours filtré ; `group_by` est gardé s'il
gagne au-delà du bruit, sinon retiré par amendement (DEC-130). Tests
`group_iteration_matches_filter`, `regroup_same_any_machine` (L4, L5).

**Un seul index de cases dans le monde** (seconde passe, `etude-pnj-navigation.md` §8). La
perception et l'évitement des PNJ (P6d), la pertinence du réseau (P9), la recherche de voisins de la
physique (P5) ont besoin de savoir « qui est dans cette case ». Ils lisent **le même** index : les
groupes d'un composant de case que P6 (`monde.md`) déclare `group_key` et tient à jour à partir du
placement global ; aucun ne bâtit sa grille. P1 fournit le mécanisme ; le type de case, sa taille
et sa mise à jour sont à P6. Le document de scène, lui, n'a pas d'index de cases (`scene.md`
§3.10) : les tranches de ses fichiers suivent les identités, pas les positions.

**Passer des entités d'un monde à un autre** (T-ECS-8, `etude-p1-ecs.md` R8 : canaux d'un serveur,
P9b ; hôte apparié ; zones). `World::extract(sélection, mode, sortie: &mut CreationBatch)`, dans un
nœud exclusif, sort des lignes sous la **forme d'entrée** du chargement : des sections par
archétype en colonnes détachées (§3.8), et la table des handles d'origine. La sélection est une
liste d'entités ou un filtre, **fermée par la hiérarchie** (une entité part avec son sous-arbre,
groupe jamais coupé) et, sur demande, par des types de lien (`follow`). Mode `Move` (les lignes
quittent le monde : destruction au même point, avec son nettoyage et ses générations avancées) ou
`Copy`. Les références d'entité (`entity_ref`, `ParentLink`, liens) **vers une entité de la
sélection** deviennent des références locales au lot, remplacées à l'application dans le monde
d'arrivée par les handles qu'il réserve ; une référence **vers l'extérieur** devient
`EntityHandle::DANGLING`, comptée (`dangling_refs`). `StableIdentity` et `NetIdentity` partent avec
la ligne : **les identités sont conservées** (le monde d'arrivée refuse une identité déjà présente,
§3.3, et le compte). Un type que le monde d'arrivée n'a pas (son module y est absent) est retiré du
lot et nommé dans le rapport (`types_absent`), jamais en silence. Le monde d'arrivée applique le
lot par `apply_creation_batch` avec l'origine `Service { owner }` du module qui déplace : une
arrivée d'ailleurs fait monter le plancher du retour (§3.17.2), on ne rembobine pas avant elle.
Coût : une copie de tranche par type et par section, O(lignes choisies). Commande `entity.move`
(§9 ; verbe `move` ajouté à `commandes.md` §9.3), de portée `global`, exécutée au nœud S2 du lot
de service, les deux mondes prêtés ; refusée vers ou depuis une piste d'un groupe apparié en marche
(`world.pair_running`). Tests `extract_apply_roundtrip` (deux mondes : mêmes empreintes `content`
pour les entités déplacées, identités gardées, références remplacées), `extract_dangling_counted`,
`extract_absent_type_reported` (L5) ; `bench/ecs-structure` y ajoute l'extraction de 10⁵ entités.

### 3.20 Ce que P1 prévoit pour les autres usages, sans le coder

Chaque ligne est une **place réservée** ou une **règle**, prise maintenant parce que la changer plus
tard coûterait une migration de données ou une réécriture de l'API ; le code vient avec son
chantier.

**Deux classes d'état d'animation** (DEC-180, `etude-animation.md` §3.12). Dans un jeu de tir ou de
combat, l'animation décide (où est le bras quand le coup part, quelle fenêtre d'attaque est
ouverte) : deux machines doivent voir la même chose.

| Classe | Contenu (détail à `animation.md`, P6b) | Forme dans le monde | Photo, réseau |
|--------|-----------------------------------------|---------------------|---------------|
| **A, autorité** | clip, temps de lecture, état de la machine d'état, paramètres qui la pilotent, événements de jeu, mouvement venu de l'animation, os des boîtes de combat | une **colonne d'état compacte** : un composant `predicted` (et `replicated`), dense, `Copy`, de largeur fixe ; le temps en **entiers** (pas ou ticks à une `Rate`, jamais un flottant qui dérive) ; le clip par `AssetRef` ; les boîtes de combat échantillonnées sur le CPU avec les maths de `t3dd_math` (T-ECS-6) | dans la photo du pas et le retour ; répliquée ; **aucune pose complète dans la photo** |
| **B, cosmétique** | cinématique inverse des pieds et du regard, visage, cheveux, vêtements, foule sur GPU, ragdoll visuel, réseaux appris | composants `#[component(cosmetic)]` (rôle `runtime`, jamais `predicted`, `replicated` ni `authored`), écrits par des systèmes `#[system(cosmetic)]` | locale à chaque machine, hors de la photo, recalculée |

Ce que le monde vérifie, à la compilation du graphe (L6), sans coût par ligne : un système
`predicted` ne lit **aucun** type `cosmetic`, ni un événement émis par un système `cosmetic`
(`ecs.cosmetic_read_by_predicted`, avec les deux noms) ; un système `cosmetic` n'écrit que des types
`cosmetic` ; la classe B lit la classe A, jamais l'inverse, sinon par les événements de classe A.
Tests `cosmetic_never_reaches_predicted` (L6) et, en CI, l'identité de la classe A entre x86-64 et
arm64 par le test de B5 (`prep-ecs-xarch`, T-ECS-6). Le domaine `anim` et ses réglages sont
réservés au module d'animation (`commandes.md` §9.3, `reglages.md` §3.3) ; P1 n'en déclare aucun.

**Les PNJ** (DEC-172, T-IA-8, `etude-pnj-navigation.md` §3.11, §8). L'IA des PNJ est un **système
d'autorité** : elle écrit l'état directement ; les **ordres** (donner un ordre à un groupe, un
scénario, un test d'IA de DEC-132) sont des commandes. Son aléa vient de `t3dd_math::draw` (par `Random` : clé de
l'entité, pas, rang ; §3.17.1), jamais d'un tirage partagé. Son état est fait de **colonnes de
largeur fixe par famille d'IA**, `Copy`, donc photographiables par bloc (§3.17.2) ; la foule
ambiante des niveaux 2 et 3 n'est **pas** `predicted` (elle se refait par graine et par zone) : ce
qui n'est pas prédit est déclaré tel. Un PNJ de foule n'a pas d'entités attachées (§3.12). Banc
`bench/pnj-photo` (P6d : 10 000 et 100 000 PNJ, avec et sans niveaux 2 et 3), dont
`bench/ecs-instantane` mesure dès P1 la mécanique.

**La physique** (DEC-174, DEC-176, `etude-physique.md` §6). L'état d'un corps **actif** est un
composant `predicted` ; un corps endormi ne change pas, donc ne coûte rien à la photo (marques de
ligne) ; un pas où tout bouge passe par les entrées de bloc (§3.17.2) ; un retour plus loin que la
fenêtre passe par la photo complète. La physique calcule en `f32` dans l'origine de sa cellule et
réécrit la position canonique en `f64` (`monde.md` EX-24, §2). Ses systèmes qui écrivent les
placements sont `predicted` (règle 1 de la portée `all`, §3.17.2).

**Un monde ne contient pas tout un document** (DEC-181, `etude-usages-hors-jeu.md` §3.2, §9.2). Une
maquette de bâtiment ou d'usine passe 10⁷ pièces ; une entité placée pèse au moins 120 octets
(`Placement` 56, `GlobalPlacement` 64, §3.12), soit 1,2 Go **rien que pour les positions**. Règle :
le monde ne tient que ce qui est **projeté** ; un sous-arbre non projeté n'a pas d'entité, et
`find_stable` ou `ObjectLink` disent « non chargé » ; la projection partielle est une propriété du
document (`scene.md` §3.11, charge différée), pas une astuce d'un chantier. Banc
`prep-grande-maquette` (B3 de l'étude : 10⁶ et 10⁷ entités en projection partielle ; mémoire, temps
de propagation, erreur d'une position `f32` relative à la caméra à 10 km, 100 km et 6 400 km de
l'origine, contre `f64`). Un levier reste derrière ce banc, décidé par amendement s'il le faut : ne
pas garder de `GlobalPlacement` à part pour une racine immobile.

**Plusieurs vues à la fois** (DEC-181, `etude-usages-hors-jeu.md` §9.2). Le contrat de
l'extraction : le monde est lu **une fois par pas** pour la publication, quel que soit le nombre de
vues (deux yeux, les tuiles d'un mur d'écrans, des aperçus) ; les positions `f32` relatives à
chaque caméra se calculent **sur la copie publiée**, par vue (`frame.md` §3.9, P2, P3), jamais en
relisant le monde par vue ; le monde ne garde rien par vue. Ce contrat tient le test
`publish_reads_world_once_for_n_views` de `frame.md` (`frame-L4`, §3.16, point 4) : la
publication lit les lignes de placement marquées (`publish_copies_only_moved`) par les requêtes de
`frame.md`, une fois par pas ; aucune API du monde ne prend une vue en argument, si bien qu'une vue
de plus ne peut pas ajouter de lecture du monde. Ce que le test compte vient du monde : les blocs
que rend le plan des nœuds de publication d'un pas (§3.9) et le nombre de ces nœuds, égaux pour
1, 2 et 8 vues ; aucun compteur nouveau n'est demandé au monde.

**Les métadonnées libres** (BIM, `etude-usages-hors-jeu.md` §3.3) : rien n'interdit un composant
`keyed` dont la valeur est une table de clés et de valeurs ; il ne vit jamais dans une colonne dense
et n'est projeté qu'à la demande (`scene.md` §3.20).

### 3.21 Par plateforme : capacité, chemin, repli, état (DEC-142, DEC-148)

Rien ici ne suppose la machine de mesure du moment : chaque ligne dit ce qui se lit au démarrage, le
chemin pris, le repli écrit, et si le chemin est mesuré ou conçu sans être mesuré.

| Capacité | Windows | Xbox | Linux | Android | macOS | iOS | PlayStation | Web | Repli | État |
|----------|---------|------|-------|---------|-------|-----|-------------|-----|-------|------|
| ligne de cache (fait `memory.cache_line_bytes`) ; chemin commun : alignement `CacheAligned`, une constante de 128 octets sur `aarch64` et `x86_64` (le préchargeur des x86 récents tire les lignes par paires, documentation de `crossbeam-utils`), lue seulement pour signaler un écart (`memory.cache_line_larger`) | 128, lue | 128, non vérifié | 128, lue | 128, lue | 128, lue | 128, lue | 128, non vérifié | 128, rien à lire | — | lue sur le M2 Max (128) ; le reste conçu sans être mesuré |
| cache L1 de données des workers de frame (`cpu.levels`) ; taille de bloc par la règle de §3.5 | lu | non vérifié | lu | lu | lu | lu | non vérifié | non lu | `L1D_UNKNOWN_BYTES` (32 Kio), dit au journal | mesuré sur le M2 Max seulement ; **le banc des blocs est à refaire sur un PC** (48 Kio sur Zen 5 ou Golden Cove : des blocs de 16 Kio, que le M2 Max ne dit pas) |
| taille de page (`memory.page_bytes`) : pages du magasin par clé, du magasin de paires et de l'index inverse | lue (4 Kio) | lue | lue (4, 16 ou 64 Kio sur ARM) | lue (4 ou 16 Kio) | lue (16 Kio) | lue (16 Kio) | lue | 64 Kio, la page de la mémoire de WebAssembly | — (le fait est toujours lu) | 16 Kio mesurés ; 4 et 64 Kio testés en CI (T-CPU-16) |
| largeur des instructions vectorielles, sans `unsafe` ni `target_feature` dans ce design | x86-64 : SSE2 au niveau de base, **x86-64-v3 (AVX2)** par un niveau de build livré à côté et choisi au lancement (T-ECS-7, T-BUILD-2 : `workspace.md`, `core.md`) ; ARM : NEON | x86-64-v3, non vérifié | comme Windows | NEON | NEON | NEON | x86-64-v3, non vérifié | SIMD de 128 bits de WebAssembly, à l'export (P8b) | le niveau de base | NEON constaté dans le code machine ; x86-64-v3 : constat du code machine en CI (`prep-ecs-simd`, B6), vitesse « conçue sans être mesurée » faute de PC |
| nombre de cœurs, et de nœuds mémoire : participants de l'ordonnanceur (`ordonnanceur.md`) ; version de type lue avant d'être écrite, emprunt du magasin une fois par nœud (T-ECS-1, §3.6, §3.9) | lus | lus par le kit | lus | lus | lus | lus | lus par le kit | un seul participant (dernière ligne) | — | 12 fils mesurés ; **64 cœurs et plus conçus sans être mesurés** (DEC-154 : `prep-ecs-contention`, B1, publié avec le nombre de fils atteint) ; NUMA : `ordonnanceur.md` (T-CPU-19) |
| opérations atomiques en une instruction ; le même code partout | `lock` (x86-64), LSE (ARM) | `lock` | `lock`, LSE, ou une boucle LL/SC sur ARMv8.0 | LSE, ou LL/SC sur ARMv8.0 | LSE | LSE | `lock` | atomiques de WebAssembly, avec les fils du navigateur | la boucle LL/SC d'ARMv8.0 : plus chère sous contention, que T-ECS-1 réduit | LSE mesuré sur le M2 Max ; le reste conçu |
| ordre de la mémoire ; aucun ordre supposé au-delà de ce que les emprunts et les barrières donnent | fort (x86-64), faible (ARM) | fort | fort ou faible | faible | faible | faible | fort | séquentiel | — | les tests de concurrence tournent en CI sur arm64 **et** x86-64 : l'ordre faible révèle ce que x86-64 cache |
| flottants IEEE 754 : positions `f64` ordinaires ; dans les systèmes `predicted` et `replicated`, seules les fonctions de `t3dd_math` (pas de multiplication-addition fusionnée choisie par la machine, un seul chemin pour `sin`, `cos`, `exp`…, T-CPU-13, T-ECS-6) ; la dérivation de `#[system(predicted)]` refuse les appels de la liste fermée (`sin`, `cos`, `tan`, `exp`, `ln`, `powf`, `mul_add`…), avec le nom de la fonction de `t3dd_math` à prendre | mêmes chemins | mêmes chemins | mêmes chemins | mêmes chemins | mêmes chemins | mêmes chemins | mêmes chemins | mêmes chemins | — | test de CI B5 `prep-ecs-xarch` : empreintes par composant égales sur arm64, x86-64 et WebAssembly après 100 pas ; un bit d'écart bloque |
| un seul fil : les tâches tournent l'une après l'autre ; le monde est le même (invariance, §3.8) | possible (un cœur) | — | possible | possible | possible | possible | — | le cas de l'export web sans fils | — | test d'invariance à 1 participant |

### 3.22 Troisième passe : grands mondes, interface, effets, son et code de jeu (DEC-185 à DEC-206)

Les études de l'audio, de l'interface en jeu, des grands mondes, des effets visuels et du code de
jeu (`docs/references/etude-audio.md`, `etude-interface-jeu.md`, `etude-monde-ouvert.md`,
`etude-effets-visuels.md`, `etude-code-de-jeu.md`) demandent au monde des **places** : un type, une
origine de lot, un attribut, une forme de photo. P1 les pose pour que P6, P6b, P6c, P3b, P7 et P9
n'aient rien à casser ; le reste est nommé avec son chantier. Chaque ligne dit ce qu'elle coûte à
un jeu solo livré qui n'a pas le module (DEC-101).

#### 3.22.1 La clé de cellule (T-MON-1)

Un type à nous, **`CellKey`**, module `identity` (L3), désigne une cellule d'un monde découpé en
cases emboîtées : **(niveau, x, y, z)**, entiers signés, rangés dans un seul mot. Deux largeurs,
**choisies à la compilation du jeu** par une option de la crate, jamais à l'exécution ; la forme de
64 bits découpée 6/20/18/20 et l'option de 128 bits sont **décidées par DEC-217**, que le banc
`prep-monde-cle` confirme ou fait changer par amendement :

| Forme | Bits (niveau, x, y, z) | Pour quoi | Option |
|-------|------------------------|-----------|--------|
| 64 bits (défaut) | 6, 20, 18, 20 | un monde de la taille de la Terre : à la plus petite cellule de `world.cell.base_size_m` (`reglages.md` §3.18) de 64 m, 2²⁰ × 64 m = 67 000 km de côté, 2¹⁸ × 64 m = 16 800 km de haut | — |
| 128 bits | 8, 40, 40, 40 | toute la plage des positions du monde (±2⁴² m, §3.12) à toute taille de cellule | `cell-key-128` |

- **Sans conversion implicite** : ni `From<u64>`, ni `From<CellKey64> for CellKey128`, ni
  opérateur ; on construit par `CellKey::new(niveau, x, y, z) -> Result<CellKey, EcsError>`
  (une coordonnée hors des bits rend `ecs.cell_key_out_of_range`), on lit par des accesseurs. Le
  passage d'une largeur à l'autre est une fonction nommée (`widen`, `try_narrow`), jamais un cast.
  Test de compilation refusée `cell_key_no_implicit_conversion` (L3).
- **La même clé que les groupes** (T-ECS-4, §3.19) : une clé de groupe est désormais un entier non
  signé de 32 bits au plus **ou une `CellKey`** ; l'index de cases unique du monde (§3.19) est donc
  rangé par `CellKey`, sans traduction. Les groupes se rangent dans l'ordre total de la clé : le mot
  rangé, niveau d'abord, puis x, y, z ; un ordre en courbe de Morton n'entre que par amendement, si
  `prep-monde-cle` le justifie.
- **Les coordonnées signées sont rangées décalées** (réponse à la question 1 de la fiche de
  `prep-monde-cle`) : chaque champ range sa valeur plus la moitié de sa plage (pour x sur 20 bits,
  x + 2¹⁹ ; x va de −2¹⁹ à 2¹⁹ − 1), jamais en complément à deux. L'ordre du mot est alors **celui des
  coordonnées**, champ par champ (niveau, puis x, y, z) : x = −1 et x = 0 sont voisins dans la table,
  comme dans le monde, et un parcours par plage de voisins reste une suite. Le niveau, non signé, se
  range tel quel. Test `cell_key_orders_same_any_machine` (L3) : l'ordre des clés est celui des
  quadruplets comparés champ par champ, coordonnées négatives comprises.
- **Ce que l'index range avec la clé** (question 2 de la fiche) : pour chaque groupe d'un archétype,
  la **plage de ses blocs**, deux `u32` (premier bloc, nombre de blocs), soit 8 octets, dans la petite
  table triée par archétype de §3.19 ; un groupe commence toujours à un bloc entier, donc la plage
  suffit pour le parcourir sans autre lecture.
- **Genre de réflexion `cell_key`** (L1) et forme textuelle `L<niveau>:<x>,<y>,<z>` (`L3:12,-4,0`),
  la même dans un document, une commande et un journal ; tests `cell_key_text_roundtrip`,
  `cell_key_orders_same_any_machine` (L3).
- **Ce que la clé n'est pas** : une origine qui bouge. Les positions restent en `f64` absolues
  (§3.12) ; la seule réduction vers `f32` relative à la caméra est celle de `t3dd_math` (`core.md`,
  T-MON-2) ; la clé ne sert qu'à ranger, chercher et nommer.
- **Coût éteint** : un type de 8 octets ; sans composant de case, aucun groupe, aucun index (test
  `groups_cost_nothing_when_unused`, inchangé). Banc `prep-monde-cle` (64 contre 128 bits, table
  triée de §3.19 contre table de hachage, 10⁶ cellules : recherches par seconde, mémoire, tri) : banc neuf de la troisième passe, dont la
  fiche est dans `docs/plan/P1-bancs-preparatoires/ecs.md`, section `bench/prep-monde-cle/`.

#### 3.22.2 L'origine de lot « cellule déterministe » (T-MON-5, DEC-195, DEC-169)

`BatchOrigin` (§3.8) gagne une troisième origine, **à côté de `Service` et de `World`** :

```text
BatchOrigin::Cell { cell: CellKey, version: ContentHash }
```

- **Ce qu'elle promet.** Le contenu du lot est une **fonction pure** de `(empreinte de la cellule,
  écart)` : `version` est l'empreinte du contenu cuit de la cellule et de son écart sauvegardé
  (`scene.md` §3.22) ; deux machines qui ont la même `version` bâtissent le même lot, octet pour
  octet, mêmes groupes et même ordre (le lot est bâti par le service de cellules de P6, hors du pas,
  à partir de la fonction de projection pure de `scene.md` §3.22).
- **Comment il entre.** Par l'événement daté de `frame.md` (« la cellule X, version H, entre au pas
  N », DEC-169) : une entrée de simulation **comme une commande**, relevée et rejouée. Le lot
  s'applique au nœud 1 du pas N, à l'étape des entrées datées, par `apply_creation_batch(batch,
  BatchOrigin::Cell { … })`. Le déchargement est de même un événement daté, appliqué comme une
  destruction en masse par la clé de groupe de la cellule (§3.19), dans l'ordre de la requête.
- **Comment il se coupe** : **par des comptes, comme un lot `World`** (mêmes bornes,
  `ecs.apply.world_batch_rows_per_step` et `ecs.apply.world_batch_bytes_per_step`), jamais par
  l'horloge : le rejeu, sur une autre machine, coupe aux mêmes pas. La suite d'un lot coupé est la
  suite de la même entrée datée.
- **Ce que fait le retour en arrière** (L10) : **le plancher ne monte pas**. L'observateur du retour
  garde l'entrée d'application (cellule, version, plage des naissances) comme pour un lot `World` ;
  un retour avant N défait les naissances (le cimetière et les index gelés de §3.17.2 s'appliquent) ;
  la rafale rejoue l'événement daté au pas N, le service redonne le **même** lot (même `version`), et
  l'application refait les mêmes entités. Si le service ne peut plus donner le lot (cellule
  déchargée de la mémoire, version changée), le retour est refusé avec la cellule nommée
  (`ecs.rollback_cell_unavailable`), jamais deviné.
- **Ce qui ne change pas.** Un lot `Service { owner: scene }` (le nœud S4, un chargement de scène,
  une édition en direct) fait toujours monter le plancher (§3.17.2, test
  `rollback_never_crosses_a_service_batch`, inchangé) : la limite écrite pour l'édition en direct
  reste. **La limite « pour P6 » de §3.17.2 tombe** pour un monde qui charge ses cellules par cette
  origine ; elle reste pour un monde qui les chargerait encore par le nœud S4.
- **Coût éteint** : une variante de plus dans une énumération ; sans option `rollback`, l'observateur
  n'existe pas ; sans monde ouvert (P6), aucun lot de cette origine.

Tests : `cell_batch_origin_reaches_observer` et `cell_batch_cut_by_counts_same_any_machine` (L5) ;
`cell_batch_does_not_raise_floor`, `cell_batch_rewound_and_replayed` (un faux service de cellules :
un lot de 1 000 entités au pas 50, un retour au pas 40, la cellule disparue, puis refaite à
l'identique par la rafale, même empreinte par composant), `rollback_refused_when_cell_unavailable`
(L10, avec `frame-L9` pour la rafale).

#### 3.22.3 L'interface dans le monde (T-UI-1, T-ECS-2, T-ECS-3)

L'arbre d'interface est **retenu** dans un monde (DEC-192) ; P3b le conçoit, P1 offre :

- **Un lien parent-enfant de première classe, ordonné.** La relation de §3.18 prend un attribut
  `ordered` : `#[component(relation(targets = "one", on_target_destroyed = "destroy_source",
  ordered))]`, dont la charge porte une clé d'ordre (`u32`) ; la liste des sources d'une cible
  (`sources_of`) est alors tenue **dans l'ordre de cette clé**, puis de la clé de pose, à
  l'application (une insertion dans une liste chaînée, O(nombre d'enfants)). C'est l'ordre des
  frères d'un écran ; l'index inverse donne les enfants sans parcours. La hiérarchie de placement
  (§3.12) n'est pas celle de l'interface : un élément d'interface n'a pas de `Placement`.
  Test `ordered_relation_keeps_sibling_order` (L5).
- **Des drapeaux sales par aspect, gratuits** : un aspect (style, mise en page, texte, dessin,
  accessibilité) est **un composant à lui** ; la version par type et les marques de ligne de §3.6
  sont alors les drapeaux sales par aspect, sans rien de plus.
- **L'abonnement à un champ, jamais un sondage.** `World::changed_rows(key, since)` rend, sans
  allocation, les lignes d'un type marquées changées depuis une version (les blocs non marqués sont
  sautés par leur marque de bloc, §3.6) ; la réflexion lit un champ par son chemin (`FieldPath`,
  §3.14), sans connaître le type à la compilation et sans `unsafe`. Une liaison de l'interface (P3b)
  s'abonne à (type, entité, champ) dans un index à elle ; à son étape, elle ne lit que les lignes
  changées qui ont une liaison, et compare la valeur du champ à sa dernière copie. Coût : proportionnel aux
  lignes changées liées ; **zéro lecture** quand rien n'a changé. Test
  `changed_rows_reads_nothing_when_unchanged` (L4) ; banc `prep-ui-reactivite` (P3b : 10 000
  liaisons dont 1 % changent).
- **Hors de la photo du monde** : aucun type d'interface n'est `predicted` (la dérivation refuse
  `predicted` sur un type déclaré par le module `ui`, `ecs.ui_type_predicted`) ; l'interface vit dans
  le monde de sa piste de présentation (`frame.md`, étape « interface » après la simulation), si
  bien que le retour en arrière ne la voit pas.
- **Créer ou détruire un écran entier, en masse** : un écran est un document (`scene.md` §3.22) dont
  la projection est un `CreationBatch` (§3.8) ; le fermer est **une** destruction de sa racine, que
  le nettoyage `destroy_source` du lien ordonné propage à tout l'arbre au même point d'application,
  dans l'ordre fixé (§3.18). Le banc `prep-ecs-masse` (B2) prend un cas de plus : un arbre de 10 000
  éléments ouvert puis fermé par sa racine.
- **Coût éteint** : sans module `ui`, aucun type d'interface, aucun index de liaisons ; `ordered`
  ne coûte qu'aux liens qui le déclarent.

#### 3.22.4 Les objets générés (T-MON-7, DEC-196)

L'**identité stable** d'un objet généré (un arbre placé par une règle, une maison d'une ville
générée) est **une empreinte des mêmes valeurs que le tirage de la génération** (`core.md` §3.16
point 2 : clé = `key_from_seed(WorldSeed)`, compteur = empreinte de la clé de cellule, règle, index), et ce design
la définit, `core.md` y renvoyant :

```text
generated_id(seed, cell, rule, index) = StableId(les quatre mots de 32 bits de
    t3dd_math::draw(clé = key_from_seed(seed), compteur = (empreinte de la cellule, rule, index)))
```

- `rule` est un `RuleId(u32)`, l'empreinte du **nom stable** de la règle (la clé de contenu des règles
  de T-MON-7), jamais un rang d'inscription ; `index` est le rang de l'objet dans la sortie de la
  règle pour cette cellule ; l'empreinte de la cellule est le mot de la `CellKey` (64 bits) ou son
  repli sur 64 bits (option `cell-key-128`), le même que celui du tirage.
- **Aucun second générateur** : la fonction est `t3dd_math::draw`, sans état ; deux machines, deux
  architectures, deux ordres de génération donnent la même identité. Une collision avec une identité
  tirée au hasard (128 bits de part et d'autre) a la même probabilité que deux identités tirées ; elle
  est refusée comme tout doublon d'identité (§3.3 : `EcsError::IdentityTaken` à l'application d'un lot,
  `world.identity_refused` pour un changement différé).
- Le monde la range comme tout `StableIdentity` (§3.3) ; `find_stable` retrouve un objet généré comme
  un objet écrit à la main, et l'écart d'une cellule (`scene.md` §3.22.1) le désigne par elle.
- Test `generated_id_same_any_machine` (L3 : valeurs publiées comparées sur arm64, x86-64 et
  WebAssembly, avec `counter_random_matches_fixture` de `core.md`). Coût éteint : une fonction.

#### 3.22.5 Les effets visuels (T-EFX-2, T-EFX-25, T-NON-37)

- **Une particule n'est jamais une entité** : aucune particule dans le monde ni dans sa photo ; elles
  vivent dans des tampons de la carte graphique (P6b).
- **Un effet est une entité** qui porte un composant `effects.instance` (déclaré par le module
  `effects`, P6b) : **type** (un `AssetRef` vers l'effet), **graine** (`u64`), **pas de naissance**
  (`TickIndex`) et ses paramètres, en composants à lui. L'âge n'est **pas** rangé : il se déduit de
  l'horloge d'effet de `frame.md` et du pas de naissance, donc aucune écriture par pas. La graine
  d'un enfant est celle du parent plus un indice stable (fonction du socle). Le composant n'est ni
  `predicted` ni `replicated` : un effet n'a aucune autorité (T-EFX-27).
- **La naissance est un événement de présentation daté**, l'attribut neuf
  `#[event(presentation)]` : un tel événement porte une **clé stable** (identité stable de l'entité
  source, type d'événement, pas, rang dans le pas) ; un système `predicted` peut l'émettre (c'est un
  fait de présentation, pas un état) ; la rafale d'un retour l'émet de nouveau **avec la même clé**,
  et le module qui le consomme (les effets, le son : T-AUD-14) ne rejoue pas une clé déjà jouée et
  fond une clé disparue. Le registre de clés jouées est au consommateur (P6b) ; le monde garantit la
  clé et sa stabilité. Test `presentation_event_same_key_after_resim` (L10).
- **Coût éteint** : sans module `effects`, aucun type ; un événement qui n'est pas déclaré
  `presentation` ne porte pas de clé.

#### 3.22.6 Le code de jeu rechargé (T-JEU-3, T-JEU-4, T-JEU-5, T-JEU-6)

Le rechargement du code de jeu est à P7 (`code-de-jeu.md`), sur le poste de développement seulement :
le jeu livré est statique (DEC-203). P1 rend le monde **regelable** (§3.4) sans rien perdre :

- **Un type se désigne par son nom stable, jamais par `TypeId`** : c'est déjà la règle des clés (§3.4,
  §3.16) ; un rechargement regèle les types, donne de nouvelles clés et fait correspondre l'ancien et
  le nouveau registre **par nom stable**. Les seuls `TypeId` du design servent dans un même binaire
  (les ressources du lot de service, §4) et sont relus après l'échange.
- **Disposition inchangée** (même empreinte de forme pour un type) : les colonnes changent de clé,
  pas de place ; aucune entité ne bouge ; les requêtes et les liaisons de graphe sont recompilées
  hors du pas. Test obligatoire `reload_same_layout_loses_no_entity` (L6 : un regel avec les mêmes
  types sous de nouvelles clés, 10⁵ entités ; même empreinte `content` et `layout` avant et après,
  aucune requête vide).
- **Disposition changée** : les seuls champs `saved` des types changés sont sérialisés **en mémoire**
  par la réflexion, le code est remplacé, puis relus par **le pas de migration de `scene.md`** (le
  même qui sert au fichier, `scene.md` §3.22 : aucun second chemin) ; les autres types restent en
  place.
- **La photo de rechargement** : la photo complète (`capture_full`, `restore_full`, §3.17.2), qui
  copie les blocs entiers, sert aussi de photo de rechargement **sans l'option `rollback`** : elle
  vit sous l'option **`full-photo`**, que `rollback` active et que le rechargeur de P7 active sur le
  poste de développement ; un jeu livré n'a ni l'une ni l'autre. Sa durée se mesure **par rapport au pas** (T-JEU-5) et se compare à
  `frame.reload.snapshot_max_permille` de `frame.md` (la durée maximale de la photo de rechargement, en
  millièmes d'un pas nominal ; défaut 1 000 ‰, un pas) : la photo du monde **est** cette photo, ce
  design n'ajoute aucun réglage ; la pause entière, photo comprise, a son plafond
  `frame.reload.max_pause_steps`. Au-delà, un avertissement le dit, la photo est faite quand même (un
  rechargement est une pause de développement, pas une image du jeu). Banc
  `prep-etat-recharge` (P7 ; dès P1, `bench/ecs-instantane` mesure la photo complète à 10³, 10⁵ et 10⁶
  entités).
- **Coût éteint** : sans `full-photo`, aucun code ; le regel existe déjà (le gel est
  recommençable).

#### 3.22.7 Ce que l'éditeur demande au monde (`etude-editeur.md` §5, DEC-207, DEC-209)

Seuls les points qui servent d'accroche dès P1 sont pris ; l'éditeur est à P3b et P8.

| Point d'accroche | Ce que P1 offre | Coût éteint | Test (lot) |
|------------------|-----------------|-------------|------------|
| l'inspecteur : édition de plusieurs objets, ordre, sections, catégories | quatre attributs de réflexion, au niveau « textes » (absents d'un jeu livré sans textes) : `editor(multi_edit = false)` sur un champ dont une valeur commune à N objets n'a pas de sens (une identité, un lien, une clé de groupe ; vrai par défaut pour les autres), `editor(order = n)` (rang d'affichage, sinon l'ordre des champs), `editor(group = "…")` (une section repliable) sur un champ, et `editor(category = "…")` sur un type de composant (le classement du menu « ajouter un composant ») ; **les genres `entity_ref`, `relation`, `group_key` et `StableIdentity` sont `multi_edit = false` d'office** | rien sans le niveau « textes » | `editor_attributes_in_descriptor` (L2) |
| des descripteurs de type **hors du processus** (extensions isolées de DEC-209, processus de jeu enfant de DEC-207) | `t3dd_reflect::export_catalog(&FrozenTypes, out)` écrit les descripteurs du registre gelé (nom stable, version, alias, genres, bornes, unités, drapeaux, empreinte de forme, attributs de l'éditeur) en JSON par notre écrivain, avec l'empreinte du tout ; c'est **la donnée** dont l'interface d'extension de `core.md` (`ExtensionApiRange`) et la liaison WIT de P8 se tirent, et que le processus enfant compare à la sienne avant d'ouvrir l'instantané de la scène ; aucune clé de type n'y entre (§3.4) | une fonction | `exported_catalog_round_trips`, `exported_catalog_ignores_keys` (L2) |
| plusieurs mondes d'aperçu à côté du monde de la scène | rien de neuf : un processus tient plusieurs mondes sans rien de global (§3.17.1, « plusieurs mondes par processus ») ; l'éditeur en crée autant qu'il lui faut (aperçu de matière, d'effet, de personnage, vignettes), chacun sur sa piste, **sans partage d'identités** avec le monde de la scène (un `StableId` n'est unique que dans un monde) ; un monde d'aperçu n'est ni `predicted` ni photographié | rien | `preview_worlds_share_nothing` (L3 : trois mondes, mêmes `StableId` dans chacun, aucune collision ni lecture croisée) |

Les structures persistantes `rpds` et `imbl` (MPL-2.0) sont refusées (DEC-061) ; le monde n'en a pas
besoin (les photos copient des blocs).

#### 3.22.8 Pour les deux chemins de l'export web (DEC-215 ; T-WEB-3, T-WEB-6 ; `etude-export-web.md` §6, P1-6)

Le chemin principal de l'export web (**chemin 1**) passe par Trillion3D et ne compile en WebAssembly
que la logique du jeu, **monde compris** ; le second (**chemin 2**, plus tard, P8b) fait tourner notre
moteur entier dans le navigateur. Dans les deux, le monde vit dans une mémoire WebAssembly et peut
n'avoir aucun fil de travail ; P1 tient ces deux traits sans rien coûter à un jeu natif :

- **La mémoire de WebAssembly ne rétrécit jamais.** Les blocs de colonnes, les pages du magasin par
  clé, les voies et les segments sont déjà **réutilisés** : un bloc vidé retourne à la réserve de sa
  colonne (§3.5), jamais au système sur le chemin d'une image. Les réserves suivent **le budget mémoire
  par classe d'appareil** de `core.md` : leurs défauts ne supposent aucune machine
  (`ecs.chunk.spare_per_column` garde un bloc par colonne), et leurs octets comptent sous les étiquettes
  mémoire du socle, donc dans **`memory.budget_bytes`** (tiré de `memory.allowed_bytes` et du plafond de
  la classe `device.class`, `core.md`). Là où la mémoire ne se rend pas (le fait
  **`memory.returns_to_system`**, publié par `t3dd_alloc`, faux), `World::trim` garde ce qu'il viderait ailleurs dans la réserve, puisque rien ne
  reviendrait au système, et ne vide que ce qui dépasse le budget ; il le dit dans `world.status`.
  Test `trim_keeps_reserve_when_memory_never_shrinks` (L3, avec le fait synthétique).
- **Zéro fil de travail.** Sans en-têtes d'isolation, une page n'a qu'un fil : l'ordonnanceur de
  l'autre architecte sait tourner avec zéro worker, tout sur le fil appelant, en tranches. Le monde est
  le même quel que soit le nombre de participants (§3.8, invariance) ; le test d'invariance prend ce
  cas : `same_world_any_machine` est joué aussi à **zéro worker** (le seul fil appelant fait tout, plan
  coupé en tranches), et doit donner la même empreinte qu'à 1, 2, 8 et 64 participants. Test
  `same_world_zero_workers` (L5), qui dépend de `ordonnanceur-L2`, le lot du cas « zéro fil ».
- **Coût pour un jeu natif : rien** (DEC-101) : la réutilisation est la règle d'aujourd'hui ; le cas à
  zéro worker n'est qu'un test.

## 4. API publique

Esquisses. Les génériques des API publiques se limitent à trois familles, chacune justifiée
pour D14 : les **conteneurs typés** (`ComponentStore<T>`, `Column<T>`), petits et mis en
ligne, comme ceux de `core.md` ; les **accès typés** à un magasin ou à une ressource
(`TrackedMut<T>`, tranches), qui ne sont qu'une conversion vérifiée et une tranche ; les **paramètres
de système** (`Query<'w, D, F>`, `ResourceRead<T>`…), de vrais types dont les accès passent par deux
traits, avec des implémentations sur des n-uplets limitées à `RowAccess` et à 8 éléments
(§6.6). Tout le reste (registre, archétypes, plan d'application, journal, table de hiérarchie)
est non générique et passe par `dyn ErasedStore`.

```rust
// ---- t3dd_reflect (no third-party dependency; `serde` without derive under feature "serde") ----
pub struct TypeDesc {
    pub stable_name: &'static str,            // "physics.rigid_body"
    pub version: u32,
    pub aliases: &'static [&'static str],
    pub kind: TypeKind,                       // Struct, Enum, Tuple, Opaque
    pub fields: &'static [FieldDesc],
    pub variants: &'static [VariantDesc],
    pub shape_hash: u64,                      // from field names and kinds, at compile time
    pub default_value: Option<fn() -> Box<dyn Reflect>>,   // tools and loading only, never in a frame
    #[cfg(feature = "descriptions")] pub texts: &'static TypeTexts,
}
pub struct FieldDesc {
    pub name: &'static str, pub kind: fn() -> &'static TypeDesc, pub value_kind: ValueKind,
    pub range: Option<NumericRange>, pub length: Option<LengthRange>,
    pub pattern: Option<&'static TextPattern>,  // accordé par l'amendement 31 point 36 : un &'static str avant
    pub unit: Option<Unit>, pub flags: FieldFlags,           // saved, replicated, read_only, entity_ref, world_position
    pub quantize: Option<&'static str>,                      // name of a setting (reglages.md)
    #[cfg(feature = "descriptions")] pub texts: &'static FieldTexts,
}
pub enum ValueKind { Bool, Int { bits: u8, signed: bool }, Float { bits: u8 }, Text, Name, StableId,
                     EntityHandle, WorldPosition, Composite, List, Optional }
pub trait Reflect: std::any::Any + Send + Sync {
    fn type_desc(&self) -> &'static TypeDesc;
    fn field(&self, index: usize) -> Option<&dyn Reflect>;
    fn field_mut(&mut self, index: usize) -> Option<&mut dyn Reflect>;
    fn set_from(&mut self, other: &dyn Reflect) -> Result<(), ReflectError>;
    fn visit(&self, visitor: &mut dyn ValueVisitor);
}
pub trait ValueVisitor { /* begin/end composite, one method per scalar ValueKind, list items */ }
pub use t3dd_base::FieldPath;              // amendment 1: defined in t3dd_base (core.md §3.3), meaning of each rank here (§3.14)
pub fn write_path_names(root: &'static TypeDesc, path: &FieldPath, out: &mut dyn core::fmt::Write) -> core::fmt::Result;  // `/spawn/count`
pub fn resolve_mut<'a>(root: &'a mut dyn Reflect, path: &FieldPath) -> Result<&'a mut dyn Reflect, ReflectError>;
pub fn check_bounds(field: &FieldDesc, value: &dyn Reflect) -> Result<(), ReflectError>;
pub enum ReflectError { TypeMismatch, NoSuchField, OutOfRange, TooLong, PatternMismatch, ReadOnly, PathTooLong }   // PathTooLong: amendment 1
pub struct VariantDesc { pub name: &'static str, pub aliases: &'static [&'static str], pub fields: &'static [FieldDesc] }
/// One reader of meaning for every format: fed value events, no serde needed (toml_parser, toml_edit).
pub struct ReflectReader<'a> { /* target: &'a mut dyn Reflect, path stack, unknown-field policy */ }
impl<'a> ReflectReader<'a> {
    pub fn new(target: &'a mut dyn Reflect, unknown: UnknownFields<'a>) -> Self;  // Refuse | Keep(&mut dyn UnknownSink)
    pub fn push(&mut self, event: ValueEvent<'_>, span: TextSpan) -> Result<(), ReadError>;  // path, range, span
    pub fn finish(self) -> Result<(), ReadError>;
}
pub trait UnknownSink { fn keep(&mut self, path: &FieldPath, name: &str, value_span: TextSpan); }  // caller slices its text
pub enum ValueEvent<'t> { TableStart, TableEnd, Key(&'t str), ListStart, ListEnd,
                          Int(i64), Float(f64), Bool(bool), Text(&'t str) }
#[cfg(feature = "serde")] pub struct ValueToSerde<'a>(pub &'a dyn Reflect);              // impl serde::Serialize, over visit
#[cfg(feature = "serde")] pub struct ReflectSeed<'a> { pub target: &'a mut dyn Reflect,   // impl serde::de::DeserializeSeed,
                                                       pub unknown: UnknownFields }       // translates to ReflectReader events
// t3dd_reflect_macros
// #[derive(Reflect)] with #[reflect(name, version, alias, rename, skip, default, range, length,
//                                   pattern, unit, replicate, quantize, read_only, editor(..))]
// alias(..) is accepted on types, fields and enum variants

// ---- t3dd_ecs ----
t3dd_base::define_handle! { pub struct EntityHandle; }
impl EntityHandle { pub const DANGLING: EntityHandle; }   // index u32::MAX, never handed out: always Stale
pub struct PendingEntity(/* rank in the writer's lane: no EntityHandle until applied */);
pub struct ObjectLink { pub document: StableId, pub object: StableId }   // reflected, kind object_link
pub struct ComponentKey(u16);  pub struct ArchetypeId(u32);  pub struct WorldVersion(pub u64);
pub enum Storage { Dense, Keyed }  pub enum Tracking { Rows, Chunks }  pub enum Role { Authored, Runtime, Derived }
#[diagnostic::on_unimplemented(message = "`{Self}` is not a component", note = "derive `Component` on it")]
pub trait Component: Reflect + Sized { const DECL: &'static ComponentDecl; }
pub struct ComponentDecl { pub desc: &'static TypeDesc, pub storage: Storage, pub tracking: Tracking,
                           pub toggle: bool, pub role: Role, pub replicated: bool, pub erased: fn() -> Box<dyn ErasedStore>,
                           pub detached: fn() -> Box<dyn DetachedColumn> }
/// A typed column outside any archetype (scene documents, creation batches).
pub trait DetachedColumn: std::any::Any + Send + Sync {
    fn push_reflected(&mut self, value: &dyn Reflect) -> Result<u32, EcsError>;
    fn row(&self, row: u32) -> &dyn Reflect;
    fn row_mut(&mut self, row: u32) -> &mut dyn Reflect;
    fn swap_remove(&mut self, row: u32);
    fn copy_rows_to(&self, rows: &[u32], dest: &mut dyn DetachedColumn) -> Result<(), EcsError>;  // NotCopyable unless Clone
    fn len(&self) -> u32;
}
pub struct CreationBatch { /* sections (archetype, one DetachedColumn per type), handles, group table */ }
pub enum BatchOrigin { World, Service { owner: ModuleName }, Cell { cell: CellKey, version: ContentHash } }
// one log entry per batch application; Service raises the rollback floor; Cell is cut by counts and replayed, never raises it
impl CreationBatch {
    pub fn section(&mut self, types: &[ComponentKey]) -> SectionId;
    pub fn column(&mut self, section: SectionId, key: ComponentKey) -> &mut dyn DetachedColumn;
    pub fn use_reserved(&mut self, section: SectionId, handles: &[EntityHandle]);
    pub fn group(&mut self, spans: &[(SectionId, u32, u32)]);   // never cut; applied in this order
}
pub struct ResourceDecl { pub desc: &'static TypeDesc, pub changes_every_step: bool,
                          pub trim: Option<fn(&mut dyn std::any::Any, &mut TrimReport)>, /* … */ }
pub struct ComponentSet { pub module: &'static str, pub components: &'static [&'static ComponentDecl],
                          pub resources: &'static [&'static ResourceDecl], pub events: &'static [&'static EventDecl] }

/// The world: an owned value (Send, movable into a batch, frame.md), no global state.
pub struct World { /* the one Arc<WorldCells> (never public) + what only the owner touches */ }
impl World {
    pub fn new(types: &FrozenTypes, rules: &EcsRules) -> Result<Self, EcsError>;   // = with_reserved_id(WorldId::reserve(), ..)
    pub fn with_reserved_id(id: ReservedWorldId, types: &FrozenTypes, rules: &EcsRules) -> Result<Self, EcsError>; // consumes it
    pub fn id(&self) -> WorldId;
    pub fn storage_binding(&self) -> Result<StorageBinding, EcsError>;   // time 2 (bound), out of a step only: ShareInStep otherwise
    // exclusive access: an exclusive node of a step or of the service batch, or a test
    pub fn create_now(&mut self, values: &mut dyn ComponentBundle) -> Result<EntityHandle, EcsError>;
    pub fn destroy_now(&mut self, entity: EntityHandle) -> Result<(), EcsError>;
    pub fn insert_reflected(&mut self, entity: EntityHandle, key: ComponentKey, value: &dyn Reflect) -> Result<(), EcsError>;
    pub fn read_reflected(&self, entity: EntityHandle, key: ComponentKey) -> Result<BorrowedValue<'_>, EcsError>;
    pub fn reserve_entities(&mut self, out: &mut [EntityHandle]) -> Result<(), EcsError>;  // exclusive, deterministic; caller's slice, no allocation
    pub fn apply_creation_batch(&mut self, batch: &mut CreationBatch, origin: BatchOrigin) -> BatchProgress;  // whole groups; World and Cell: rows bound, Service: clock budget
    pub fn find_stable(&self, id: StableId) -> Option<EntityHandle>;
    pub fn type_by_name(&self, stable_name: &str) -> Result<ComponentKey, EcsError>;   // aliases, then ModuleAbsent
    pub fn fingerprint(&self, form: FingerprintForm) -> ContentHash;   // Layout | Content; by stable names
    pub fn written_in(&self, step: VersionRange, executed: &NodeSet) -> bool;   // bilan: O(types written), no shared counter
    pub fn abandon_step(&mut self);   // leaves an open step without a bilan (Failed run): deferred records and sent commands of the step dropped, lanes keep their capacity; no-op out of a step
    pub fn drain_sent_commands(&mut self, sink: &mut dyn SentCommandSink);       // boundary of step k+1, key order
    pub fn status(&self) -> WorldStatus;
    pub fn trim(&mut self, scope: TrimScope, report: &mut TrimReport); // service batch, exclusive node of S5: what is not a store (lanes, queues, plan lists, journal, resources by ResourceDecl::trim)
    // without a scheduler (tests, tools): the same nodes, one after the other, on this thread
    pub fn run_system_alone(&mut self, system: &SystemDecl) -> Result<RunReport, EcsError>;
    pub fn write_queued_now(&mut self) -> Result<ApplyReport, EcsError>;
}
/// The nodes this design gives to the step graph (ordonnanceur.md: FrameTask; exclusive nodes per R1).
pub fn apply_nodes(world: WorldId, point: ApplyPoint) -> ApplyNodes;   // compiled without the world   // AfterSimulate | AfterReact: plan ▪, stores, entities ▪
/// S5 of the service batch: one parallel node per store (spare blocks, key-store pages), by its StorageShare; bound like any node.
pub fn trim_nodes(world: WorldId) -> TrimNodes;   // compiled without the world (amendment of 2026-11-19)
impl t3dd_settings::SettingsPublisher for World { /* step 1c: field_mut writes, type version, old texts moved out */ }
impl t3dd_command::WorldRead for World { /* with_resource, as_any (&World) */ }
impl t3dd_command::WorldAccess for World { /* with_resource_mut, as_any_mut (&mut World) */ }
/// What the boundary read node reads through, inside its tasks: shared, checked borrows, never waits
/// (amendment 26 point 1: the share itself, no view type between).
impl t3dd_command::WorldRead for StorageShare { /* with_resource, as_any (the share) */ }
/// The table of boundary reads of a track (commandes.md), kept as a resource of its world.
pub struct BoundaryReadsResource(pub t3dd_command::BoundaryReads);
pub enum EcsError { Stale, Reserved, ShareInStep, BindingOpen, NoComponent, UnknownType, ModuleAbsent { module: &'static str }, Reflect(ReflectError),
                    IdentityTaken { existing: EntityHandle }, NotCopyable, Full, Busy,
                    AccessConflict { system: &'static str, other: &'static str } }

/// Form B (§3.9): one per world, crate-private; nodes reach it through a StorageShare.
pub(crate) struct WorldCells { /* stores: [AtomicRefCell<Box<dyn ErasedStore>>], type versions, chunk cells,
                           deferred lanes, plan lists, entities, archetypes, hierarchy table */ }
/// What other crates' nodes hold (frame.md publication, commandes.md boundary reads): no Clone, no Arc exposed.
pub struct StorageShare { /* Arc<WorldCells>, private */ }
/// Lives only while a graph is bound (service batch, node S6 or S2): 'static, no Clone; a step will not open while one lives.
#[derive(Clone, Copy, PartialEq, Eq)] pub struct WorldId(/* u64, private */);
impl WorldId { pub fn reserve() -> ReservedWorldId; }   // no world needed, never waits: one relaxed fetch_add on a process counter
pub struct ReservedWorldId(/* WorldId; neither Clone nor Copy: one world per reservation */);
impl ReservedWorldId { pub fn id(&self) -> WorldId; }   // what graph compilation gives each node; nothing to return if unused
pub struct StorageBinding { /* Arc<WorldCells> and its WorldId, private */ }
impl StorageBinding { pub fn share(&mut self) -> StorageShare; }   // one per node that reaches the storage
// a node of this design: `share: Option<StorageShare>`, empty from compile to bind; its FrameTask::bind does
// `binding.downcast_mut::<StorageBinding>()`, compares its WorldId to the one given at compile time, else BindError { code: ecs.bind_wrong_value }
impl StorageShare {
    pub fn read_store(&self, key: ComponentKey) -> Result<StoreRead<'_>, EcsError>;   // checked, never waits
    // a resource is read through `WorldRead` (above): no second method of the same signature
}
pub trait ErasedStore: std::any::Any + Send + Sync {
    fn replay(&mut self, moves: &StoreMoves, lanes: &DeferredLanes);   // a store node, exclusive on this store
    fn column_len(&self, column: ColumnIndex) -> usize;
    fn read_reflected(&self, column: ColumnIndex, row: u32) -> &dyn Reflect;
    fn release_spare_chunks(&mut self, keep: usize) -> usize;
}
pub struct ComponentStore<T> { /* column_of_archetype, columns: Vec<Column<T>> */ }
pub struct TrackedMut<'a, T> { /* &'a mut T, &'a mut u32 row mark, version offset, &'a mut bool "store changed" for the task */ }
impl<T> std::ops::DerefMut for TrackedMut<'_, T> { /* marks the row only here */ }
impl<T: PartialEq> TrackedMut<'_, T> { pub fn set_if_changed(&mut self, value: T) -> bool; }
impl TrackedMut<'_, Placement> { pub fn mark_jump(&mut self); }                // teleport bit (frame.md §3.9)
pub struct ChunkWrite<'a, T> { /* rows, marks, offset */ }
impl<T: PartialEq + Copy> ChunkWrite<'_, T> {
    pub fn write_tracked(&mut self, f: impl Fn(&T) -> T);               // compare-and-select, branch-free
    pub fn write_all(&mut self) -> &mut [T];                            // bulk: marks the whole chunk, declared
}

// system parameters: real types, accesses through traits (essai C)
#[diagnostic::on_unimplemented(message = "`{Self}` cannot be read by a query")]
pub trait RowAccess { fn accesses(out: &mut AccessList); /* fetch for a chunk */ }   // &T, &mut T, Option<&T>, tuples up to 8
#[diagnostic::on_unimplemented(message = "`{Self}` is not a system parameter")]
pub trait SystemNeed { fn accesses(out: &mut AccessList); /* fetch for a task */ }
pub struct Query<'w, D: RowAccess, F: RowFilter = ()> { /* matched archetypes, this task's chunk range */ }
impl<'w, D: RowAccess, F: RowFilter> Query<'w, D, F> {
    pub fn for_each_chunk(&mut self, f: impl FnMut(ChunkView<'_, D>));   // tracked writes
    pub fn for_each_run(&mut self, f: impl FnMut(ChunkView<'_, D>));     // under Enabled<T>: one view per run
    pub fn for_each(&mut self, f: impl FnMut(D::Item<'_>));
    pub fn for_each_changed(&mut self, since: WorldVersion, f: impl FnMut(D::Item<'_>));
    pub fn get(&self, entity: EntityHandle) -> Result<D::ReadItem<'_>, EcsError>;
}
pub struct ResourceRead<'w, T>;  pub struct ResourceWrite<'w, T>;  pub struct EventInbox<'w, E>;  pub struct EventOutbox<'w, E>;
pub struct WakeAt<'w>;                                         // pose the step at which to be called back
pub struct ReduceInOrder<'w, V>;                               // float sums, pairwise tree aligned on row rank (§3.8)
pub struct DeferredWriter<'w> { /* this participant's lane and this chunk's cell; obtained through a chunk or row view */ }
impl DeferredWriter<'_> {
    pub fn create(&mut self, values: &mut dyn ComponentBundle) -> PendingEntity;
    pub fn destroy(&mut self, entity: EntityHandle);
    pub fn insert<T: Component>(&mut self, target: EntityTarget, value: T);   // EntityHandle or PendingEntity
    pub fn remove(&mut self, entity: EntityHandle, key: ComponentKey);
    pub fn set_ref(&mut self, entity: EntityHandle, field: FieldPath, pending: PendingEntity);
    pub fn send<C: TypedCommand>(&mut self, args: C::Args);   // same lane, same key; const-checked: C sendable by systems
}
pub enum AccessKey { Component(ComponentKey), Resource(ResourceKey), Event(EventKey), Structural }
pub enum AccessMode { Read, Write }
pub enum Activation { OnChange, EveryStep, AtDeadline, Always }
pub struct SystemDecl {
    pub name: &'static str, pub module: &'static str,
    pub build: fn(&SystemSetup) -> Result<BuiltSystem, EcsError>,   // gathers accesses, makes the node
    pub exclusive: bool, pub order: &'static [OrderConstraint], pub phase: PhaseName,   // names owned by frame.md
}
pub struct SystemSetup<'a> { pub world: WorldId, pub types: &'a FrozenTypes, /* phase, rules */ }   // compile time, no world
pub struct BuiltSystem { pub accesses: AccessList, pub activation: Activation, pub node: Box<dyn t3dd_tasks::FrameTask> }
pub fn conflicts(a: &AccessList, b: &AccessList) -> bool;

// spatial (socle)
pub struct Placement { pub position: WorldPosition, pub rotation: Quat, pub scale: Vec3 }
pub struct GlobalPlacement { pub position: WorldPosition, pub linear: Mat3 }   // affine: carries shear
pub struct ParentLink { pub parent: EntityHandle }
pub struct HierarchyLinks { /* first_child, next_sibling, previous_sibling, depth */ }
// identities and replication data (socle)
pub struct StableIdentity(pub StableId);  pub struct Name(pub NameId);
pub struct Authority { pub owner: MachineId }  pub struct ReplicationGroup(pub u32);

// t3dd_ecs_macros
// #[derive(Component)] #[component(storage = "keyed", tracking = "chunks", toggle, role = "runtime")]
// #[derive(Component)] #[component(role = "authored", replicated)]  // tracked by row; tracking = "chunks" here is refused
// #[derive(Resource)] #[resource(changes_every_step)], #[derive(Event)], #[derive(SystemNeeds)],
// component_set!(module: A, B, C), #[system(module = "physics", after = "physics.collide")]
```

Esquisse d'un système, pour fixer l'usage (signatures seulement) :

```rust
type Movers<'w> = Query<'w, (&'w mut Placement, &'w Velocity), Enabled<Moving>>;   // an alias works

#[system(module = "physics")]
fn integrate(mut movers: Movers<'_>, step: ResourceRead<'_, SimStep>, _clock: ResourceRead<'_, SimClock>) {   // reads SimClock: every step
    let dt = step.seconds;
    movers.for_each_run(|mut run| {                        // one contiguous run of enabled rows at a time
        let (placements, velocities) = run.split();
        placements.write_tracked_with(velocities, |p, v| p.advanced(v, dt));   // marks only changed rows
    });
}

#[test]
fn integrate_moves_only_moving_bodies() {
    let mut world = TestWorld::with(&[Placement::DECL, Velocity::DECL, Moving::DECL]);
    /* create_now a few entities */
    world.run_system_alone(&INTEGRATE).unwrap();             // plan + run on this thread, no scheduler
    /* assert placements; assert world.change list */
}
```

Ajouts de DEC-136 (§3.17), esquisses :

```rust
// shape, always present (socle)
// ComponentDecl and ResourceDecl gain: pub predicted: bool
pub const ROLLBACK_BUILT: bool = cfg!(feature = "rollback");        // read once, when types are registered
pub const REPLICATION_BUILT: bool = cfg!(feature = "replication");  // forced row marks only when true
pub struct Predicted;                                   // toggle component: this entity is predicted here
pub struct WorldSeed(pub [u64; 2]);                     // resource, predicted, Copy; set at world creation
pub struct Random<'w> { /* &WorldSeed only: no state written */ }
// third pass (§3.22.4): the identity of a generated object, the same values as the generation draw
pub struct RuleId(pub u32);   // fingerprint of the rule's stable name
pub fn generated_id(seed: &WorldSeed, cell: CellKey, rule: RuleId, index: u32) -> StableId;   // t3dd_math::draw with key_from_seed(seed), four words
impl Random<'_> { pub fn draw(&self, key: u64, tick: TickIndex, index: u32) -> [u32; 4]; }   // t3dd_math::draw, key = key_from_seed(WorldSeed), once per world, never stored
/// A predicted resource that is not Copy: fixed capacity, copied into a reserve taken at creation.
pub trait RollbackCopy { fn copy_into(&self, dst: &mut Self); }   // must not allocate
pub struct PlayersResource(pub t3dd_command::PlayerTable);  // created with each world; RollbackCopy
pub enum AuthorityCheck { Off, Remote }                  // ecs.authority.check, per world
pub enum IdentityKeys { Layout, Identity }              // index, or NetIdentity then StableIdentity
impl World {
    pub fn local_machine(&self) -> MachineId;
    /// Refused while a graph is bound to the world (amendment 25 points 31 (c), 32 (b)).
    pub fn set_authority_check(&mut self, mode: AuthorityCheck) -> Result<(), EcsError>; // L5; the setting (L8) only calls it
    /// Ordered by stable type name, never by ComponentKey (local to a build).
    pub fn fingerprint_components(&self, filter: &ComponentFilter, keys: IdentityKeys,
                                  out: &mut [(&'static str, ContentHash)]) -> usize;  // NaN canonical
    pub fn require_log_window(&mut self, reader: LogReaderId, ticks: u32) -> Result<(), EcsError>; // generic: replication, rollback; past the bound of ecs.log.retained_ticks: refused (amendment 25 point 33 (c))
    pub fn set_removed_row_sink(&mut self, store: ComponentKey, sink: Box<dyn RemovedRowSink>);  // service batch
    pub fn release_index(&mut self, index: u32);                             // an index the sink held
    pub fn set_record_check(&mut self, check: Option<Box<dyn RecordCheck>>);  // read once per application
}
pub trait RecordCheck: Send {                            // plan node; one lane = one system, one participant
    fn check(&mut self, system: SystemId, record: &DeferredRecord) -> RecordVerdict;   // Keep | Refuse
}
pub trait RemovedRowSink: Send {                         // called by a store node before a row is dropped
    fn take_row(&mut self, entity: EntityHandle, row: &mut dyn DetachedColumn, at: u32);
    fn on_destroy(&mut self, entity: EntityHandle) -> IndexFate;              // Free | Hold
}
// #[component(predicted)] (Copy, dense, rows), #[resource(predicted)], #[system(predicted)]
// SystemSetup gains: pub resim: bool, pub authority: AuthorityCheck — Remote leaves authority-only systems out

// mechanism, feature "rollback" (lot L10 only)
#[cfg(feature = "rollback")]
impl World {
    pub fn rollback_window(&self) -> u32;                                   // 0: this world captures nothing
    pub fn set_rollback_scope(&mut self, scope: RollbackScope);             // All | Marked; called by frame.resim.enable
    pub fn rollback_to(&mut self, tick: TickIndex) -> Result<RollbackReport, EcsError>;  // exclusive
    pub fn rollback_status(&self) -> RollbackStatus;                        // floor, newest, bytes, restores
}
#[cfg(feature = "rollback")]
pub fn capture_nodes(world: WorldId) -> CaptureNodes;   // one parallel node per predicted store, next to publish
// EcsError gains: RollbackTooOld { floor: TickIndex }, RollbackBeforeLoad { at: TickIndex, owner: ModuleName }, RollbackOff
```

Ajouts de la seconde passe (§3.3, §3.8, §3.14, §3.17.2, §3.18 à §3.20), esquisses :

```rust
// t3dd_reflect: ValueKind gains Relation, AssetRef, Rate, Timecode, TimecodeFormat (Rate, Timecode, TimecodeFormat, ColorSpace,
// PhotometricUnit are core.md types, t3dd_base); FieldDesc gains `color_space: Option<ColorSpace>`;
// Unit's closed list takes the PhotometricUnit values; TypeTexts gains `display: Option<Display>`.

// identity (socle)
pub use t3dd_base::AssetId;                               // AssetId(u128), defined in core.md (core-L1); 32 lowercase hex digits
pub struct AssetRef(pub AssetId);                         // reflected, kind asset_ref; what a document stores
t3dd_base::define_handle! { pub struct AssetHandle; }     // runtime only, given by P4's registry

// structure observer (L3 point, crate-private), now told where an application comes from
pub(crate) enum AppliedFrom { StepPoint, Batch { origin: BatchOrigin, births: (u32, u32) } }

// relations (§3.18)
pub enum RelationTargets { One, Many }
pub enum OnTargetDestroyed { Remove, DestroySource, KeepDangling }   // default of ecs.relation.on_target_destroyed
pub struct Related<'w, R> { /* the pair store of R, borrowed like a component store */ }
impl<R: Relation> Related<'_, R> {
    pub fn targets_of(&self, source: EntityHandle) -> PairIter<'_, R>;   // no allocation
    pub fn sources_of(&self, target: EntityHandle) -> PairIter<'_, R>;   // the inverse index
}
impl DeferredWriter<'_> {
    pub fn relate<R: Relation>(&mut self, source: EntityTarget, target: EntityTarget, payload: R::Payload);
    pub fn unrelate<R: Relation>(&mut self, source: EntityHandle, target: EntityHandle);
    // bulk (§3.19): one record each, unfolded at the plan node in query order
    pub fn destroy_matching(&mut self, filter: &'static QueryFilter);
    pub fn insert_matching<T: Component + Copy>(&mut self, filter: &'static QueryFilter, value: T);
    pub fn remove_matching(&mut self, filter: &'static QueryFilter, key: ComponentKey);
    pub fn create_n(&mut self, template: &mut dyn ComponentBundle, n: u32) -> PendingRange;
    pub fn regroup<K: GroupKey>(&mut self, entity: EntityHandle, key: K);   // moves the row to another group
}
impl<'w, D: RowAccess, F: RowFilter> Query<'w, D, F> {
    pub fn groups(&self) -> GroupIter<'_>;                                   // ascending keys
    pub fn group(&mut self, key: u32) -> Option<GroupView<'_, D>>;           // only this group's chunks
}
// passage between worlds (§3.19)
pub enum ExtractMode { Move, Copy }
pub struct ExtractSelection<'a> { /* entities or a filter; closed by hierarchy; follow: &'a [ComponentKey] */ }
impl World {
    pub fn relate_now(&mut self, relation: ComponentKey, source: EntityHandle, target: EntityHandle,
                      payload: &dyn Reflect) -> Result<(), EcsError>;
    pub fn unrelate_now(&mut self, relation: ComponentKey, source: EntityHandle, target: EntityHandle) -> Result<(), EcsError>;
    pub fn extract(&mut self, selection: &ExtractSelection<'_>, mode: ExtractMode,
                   out: &mut CreationBatch) -> Result<ExtractReport, EcsError>;   // exclusive; dangling_refs, types_absent
}
// #[component(relation(targets = "many", on_target_destroyed = "remove"))], #[component(group_key)],
// #[component(cosmetic)], #[system(cosmetic)]; #[system(predicted)] refuses the closed list of
// platform math calls in its body (sin, cos, tan, exp, ln, powf, mul_add…)

// families with a cadence and a budget (§3.9; the family, gate state and recorded quota are frame.md's)
// SystemDecl gains `pub family: Option<&'static str>`, filled by #[system(family = "npc_decide")]; the text follows the
// NameKey grammar [a-z][a-z0-9_]*, 1..=31 bytes (checked by the derivation; frame.md's SystemFamily.name is a NameKey);
// refused on an exclusive system (ecs.family_on_exclusive).
pub trait SystemNeed {
    fn accesses(out: &mut AccessList);
    fn gate(&self) -> bool { true }   // read once by the plan, before version checks; frame's StepQuota overrides it
    /* fetch for a task */
}

// mechanism, feature "full-photo" (lot L10 only; "rollback" turns it on; third pass: also the reload photo of P7)
#[cfg(feature = "full-photo")]
impl World {
    pub fn capture_full(&self, out: &mut FullPhoto) -> Result<(), EcsError>;    // block copies, reserve kept
    pub fn restore_full(&mut self, photo: &FullPhoto) -> Result<RollbackReport, EcsError>;  // same handles
}
// EcsError gains: CosmeticReadByPredicted { system: &'static str, ty: &'static str }, PairRunning
```

Ajouts de la troisième passe (§3.22), esquisses :

```rust
// identity (L3): hierarchical cell key, one word; width chosen when the game is built
#[cfg(not(feature = "cell-key-128"))] pub struct CellKey(u64);   // level 6, x 20, y 18, z 20 bits, signed
#[cfg(feature = "cell-key-128")]      pub struct CellKey(u128);  // level 8, x 40, y 40, z 40 bits, signed
impl CellKey {
    pub fn new(level: u8, x: i64, y: i64, z: i64) -> Result<CellKey, EcsError>;   // ecs.cell_key_out_of_range
    pub fn level(self) -> u8;  pub fn x(self) -> i64;  pub fn y(self) -> i64;  pub fn z(self) -> i64;
    pub fn write_text(self, out: &mut CellKeyText);  pub fn parse(text: &str) -> Result<CellKey, EcsError>;  // "L3:12,-4,0"
}   // no From, no Into, no arithmetic; Ord is the packed word (level, then x, y, z)
// t3dd_reflect (L1): ValueKind gains CellKey and TextKey (a localisation key, never shown as is)

// changes, for subscriptions (L4): rows of one type marked since a version, unmarked chunks skipped
impl World { pub fn changed_rows(&self, key: ComponentKey, since: WorldVersion) -> ChangedRows<'_>; }  // no allocation

// #[component(relation(targets = "one", on_target_destroyed = "destroy_source", ordered))]: payload carries an
// order key (u32); sources_of() yields children in that order, then in pose order
// #[event(presentation)]: the event carries PresentationKey { source: StableIdentity, kind: EventKey, tick: TickIndex, rank: u32 },
// emitted again with the same key by a resimulation; consumers (effects, audio) skip keys already played
// EcsError gains: CellKeyOutOfRange, RollbackCellUnavailable { cell: CellKey }, UiTypePredicted { ty: &'static str }
```

## 5. Modèle d'exécution

Un pas est **un seul graphe**, celui de `frame.md` §3.7 (forme R1, acceptée par
`ordonnanceur.md` §3.8, tranchée par le tour d'accord) ; le monde part dans le lot de simulation
comme entrée possédée, par `run_graph_owned`, et revient avec lui par le port de fin, même en cas
de faute. **Qui fournit quoi** : `frame.md` le gabarit (phases `boundary`, `simulate`, `react`,
`publish`, et ses nœuds 1, 2, 9, 10) ; ce design les **nœuds de systèmes** de chaque phase, avec
leurs accès, et la **fabrique des nœuds d'application** (`apply_nodes(world_id, point)`, une suite
plan ▪ → un nœud par magasin → entités et journal ▪ par point d'application) ; `ordonnanceur.md`
compile et exécute. Un système déclare sa phase (`#[system(phase = "react")]`) ; à défaut,
`simulate`.

| # (`frame.md`) | Nœud | Exclusif ? | Ce que le monde y fait | Ce qu'il emprunte |
|:---:|------|:---:|-------------------|-------------------|
| 1 | **frontière et horloge** | oui | (a) commandes envoyées par les systèmes au pas précédent, lues par les cases rangées de leurs `DeferredWriter`, dans l'ordre de la clé (§3.8) ; (c) la version de réglages, appliquée par l'implémentation de `SettingsPublisher` (§3.10) ; (e) `CreationBatch` sous budget, avec des handles réservés en bloc (§3.8) ; (f) `SimClock` et la base de versions du pas ; rotation des files d'événements | `&mut World` |
| 2 | lectures de la frontière | non | lectures des commandes `entity.*`, `component.*`, `world.*` (`commandes.md`) | tout le monde en lecture, par `WorldCells` |
| 3 | systèmes de `simulate` | non | « plan » (versions par type, puis par colonne), puis « run » par plages de blocs ; écritures suivies ; enregistrements différés dans les voies | magasins en partagé, blocs en exclusif ou partagé, sa voie en exclusif ; sans attente |
| 3 | systèmes `exclusive` | oui | ce qu'il leur faut avec `&mut World` | `&mut World` |
| 4 | **plan** (point d'application de `simulate`) | oui | enregistrements des systèmes de `simulate` dans l'ordre de la clé (systèmes par rang, puis cases rangées dans l'ordre des blocs : ni tri ni fusion), plan des déplacements, handles des entités en attente ; les files de commandes restent pour le nœud 1 du pas suivant | `&mut World` |
| 5 | un nœud par magasin | non | rejoue sa liste de déplacements, prend ses valeurs dans les voies | son magasin et les files de son type, en exclusif |
| 6 | **entités et journal** | oui | table des entités, générations, index des identités, journal de structure, table de hiérarchie des arbres touchés | `&mut World` |
| 7 | systèmes de `react` | non | réactions (lecteurs du journal de structure), **propagation du placement** par `set_if_changed` (§3.12) ; et tout système déclaré dans cette phase | comme 3 |
| 8 | **point d'application de `react`** | oui, puis non, puis oui | la même suite que 4 à 6 (8a plan, magasins, 8b entités et journal ; `frame.md` §3.7), pour les enregistrements des systèmes de `react` ; s'il n'y en a aucun, 8a rend `Continue` dès sa première lecture (un nœud exclusif n'a pas de plan), les nœuds des magasins ont un plan nul et finissent sur place, et 8b rend `Continue` de même | comme 4 à 6 |
| 9 | publication (`frame.md`) | non | ses tâches lisent les lignes de `GlobalPlacement` marquées pendant le pas, bloc par bloc (`Query` filtrée par changement), et écrivent dans le `BlockOutput` du nœud de publication ; le monde ne leur fournit que la lecture | magasins lus en partagé |
| 10 | **bilan** (`frame.md`) | oui | `World::written_in` (§3.6), plus proche échéance de la file des `WakeAt`, systèmes « à chaque pas » actifs | `&mut World` (lecture) |

**Au lot de service**, entre deux lots de pas (`frame.md` §3.8) : création et destruction d'un
monde (S2), allumage et extinction d'un module (S3), `World::trim` (S5, ci-dessous), installation
d'un graphe : compilé hors de la frame sans le monde, **lié** (prise des `StorageShare`, S6 ou
S2 pour une piste qui naît), puis installé — par S6 pour le graphe de pas (et le graphe de
resimulation d'une piste `predicting`), par le conducteur, au retour du lot, pour le graphe de
service et pour tous les graphes d'une piste qui naît (`frame.md` §3.8) —, §3.9.

**Ce que vide `World::trim`** (nœud S5 ; forme alignée le 2026-11-19 sur `frame.md` §3.8, `core.md`
et `ordonnanceur.md` : **un nœud parallèle par magasin**, fabriqué par `trim_nodes(world)`, vide son
magasin — blocs de réserve, pages du magasin par clé — par sa part du stockage ; **puis un nœud
exclusif** de `frame.md`, qui a l'entrée du lot en `&mut`, appelle `World::trim` pour ce qui n'est
pas d'un magasin, puis vide les modules servis l'un après l'autre par `RunningModule::trim`, qui ne
reçoit plus le monde : `core.md` `ee9006c`). Le tout, magasins et reste du monde, vide ce que le
monde garde de capacité au-delà de son besoin : blocs de réserve au-delà de `ecs.chunk.spare_per_column`, pages vides du magasin par
clé, voies différées, files d'événements, listes du plan et segments du journal au-delà de leur
plus haut niveau récent ; et **ce qu'un module garde dans le monde** : une ressource peut
déclarer sa fonction de vidage (`ResourceDecl::trim`), que `World::trim` appelle avec la
ressource en `&mut` — c'est ainsi qu'un module vide ses caches rangés dans le monde, puisque
son propre `trim` ne le voit plus. Sous ce qui reste du budget du lot de service
(`frame.service.budget_fraction` de `frame.md`, une fraction du pas nominal) : les nœuds des
magasins en parallèle, puis le nœud exclusif, qui s'arrête au budget ; ce qui reste continue au lot
de service suivant, magasin par magasin.

**Sans ordonnanceur** (tests, outils) : `World::run_system_alone` et `World::write_queued_now`
exécutent les mêmes nœuds l'un après l'autre sur le thread appelant ; par l'invariance (§3.8),
le monde obtenu est le même qu'avec le graphe.

**Place dans le pipelining (D3).** Le monde appartient à l'étage de simulation (N+1).
L'étage de préparation du rendu (N) ne lit jamais le monde : il lit ce que la publication a
copié à la fin du pas dans l'emplacement de frame. Aucune attente entre étages ne vient du
monde.

**Points de synchronisation, et pourquoi** : les barrières ci-dessus, et elles seules. La
frontière et le bilan sont ceux de `frame.md` ; le plan et « entités et journal » sont le prix
des changements de structure (un ordre total et une table des entités cohérente) et ne
touchent à aucune donnée de composant. Entre deux barrières, les seules attentes sont les
dépendances du graphe, qui viennent des accès déclarés.

## 6. Mémoire

### 6.1 Disposition

| Donnée | Disposition | Taille |
|--------|-------------|--------|
| table des entités | blocs de `ecs.entity.block_entries` entrées ; table des blocs réservée au démarrage | 12 octets par entité |
| colonne d'un composant | blocs `Vec<T>` de `rows_per_chunk` lignes, contigus, un tableau par type (SoA au grain du composant) | `size_of::<T>()` par ligne |
| marques de ligne | une colonne de `u32` par composant `tracking = rows` — répliqué, spatial ou déclaré tel ; le défaut est `chunks` (Q-ECS3, §3.6) — (et une de plus pour les types dont on filtre les ajouts) | 4 octets par ligne et par composant suivi par ligne |
| commutateurs | un bit par ligne et un compteur par bloc | 1 bit par ligne |
| en-tête de bloc | époque (8), `changed` (8), `bulk_changed` (8), compteur d'emprunt (8, forme B), longueur (4) | 36 octets, 40 avec l'alignement, par bloc et par colonne |
| versions de type | une valeur atomique de 64 bits par magasin, sur sa ligne de cache | une ligne de cache par type |
| table archétype → colonne d'un magasin | dense, indexée par archétype | 4 octets par paire (archétype, type) |
| magasin par clé | tableau dense de `(EntityHandle, T)` ; pages d'index d'une page mémoire chacune (`page / 4` entrées), allouées à la demande | 8 + `size_of::<T>()` par ligne ; une page par page d'index utilisée |
| table de hiérarchie | segments en ordre de parcours, par arbre, dans des blocs : `{ entité (8), rang du parent dans le segment (4), archétype (4), ligne (4) }` | 20 octets par entité attachée ou racine d'un arbre (24 avec l'alignement de l'entité sur 8) |
| journal de structure | un segment par pas, enregistrements de 16 octets (§3.6) | au plus `ecs.log.max_bytes`, plus le pas en cours |
| voies différées | par système `Structural` et par participant : enregistrements de 24 octets, files typées, capacité gardée ; plus une case par bloc du plan (sortie rangée, §3.8) | plus haut niveau observé |

**Ce que pèse une entité.** `Position`, `Velocity`, `Health` avec marques par ligne :
12 (table des entités) + 8 (colonne des handles de l'archétype) + 12 + 12 + 4 (données) +
3 × 4 (marques) = **60 octets**, plus les en-têtes de bloc divisés par le nombre de lignes.
Sans marques par ligne : 48 — c'est désormais le cas par défaut de ces trois types, qui ne sont
ni répliqués ni spatiaux (§3.6). La spec relève qu'une entité du cadre orienté données d'Unreal
pèse la somme de ses données plus 8 octets d'identifiant, et qu'un objet de jeu de
l'éditeur pèse au moins 1 128 octets avant ses composants (relevé en build d'éditeur ; un jeu
cuit est plus petit d'une quantité non relevée, `[à vérifier]` dans la spec : aucun choix n'en
dépend). **Mesuré** (Q-ECS9, A8, 1 000 000 d'entités `Position`, `Velocity`, `Health`, mémoire
résidente avant et après, dix processus neufs par forme, EIQ sous 0,05 octet ; ces comptes ne
dépendent pas de la charge de la machine) : témoin T1, avec marques par ligne, **66,1 octets**
par entité, dont 8 pour la liste des handles que garde le banc, soit environ 58 pour le monde ;
le témoin ne suit par ligne que `Position` et `Health` (`Velocity` lue seulement,
`bench/prep-ecs/loops/src/worlds.rs`), donc la prévision comparable est 56 octets (60 moins une
colonne de marques), plus les en-têtes de bloc et la réserve ; T1-B 66,3 ; `hecs` 52,2 ; `bevy_ecs` 111,3 ; un simple `Vec` par type (T0,
sans handles) 28,1, la donnée seule.

### 6.2 Allocateurs et durées de vie

| Donnée | Allocateur (`core.md` §6.1) | Fin de vie |
|--------|-----------------------------|-----------|
| blocs de colonnes, pages du magasin par clé, blocs de la table des entités et de la table de hiérarchie | tas, par bloc ; grandit d'un bloc, jamais par réallocation de l'ensemble | blocs de réserve gardés (`ecs.chunk.spare_per_column`) ; le reste rendu à l'étape `trim` |
| table de travail de la propagation | arène de tâche (`TaskScratch`) | fin de la tâche |
| voies différées, files d'événements, listes de déplacements du plan | `FrameBuffer` / `RetainedVec` : capacité gardée, `recycle` à l'application | à l'étape `trim`, au-delà du plus haut niveau récent |
| journal de structure | segments `FrameBuffer` à capacité gardée, un par pas gardé | rendus quand ils sortent de la fenêtre ; capacité rendue à l'étape `trim` |
| descripteurs de la réflexion, déclarations de composants et de systèmes | statiques (binaire) | — |
| accès d'un système (liste) | tas, à la construction du système | avec le module |
| valeur construite par `default_value` (réflexion) | tas | jamais dans une frame : chargement, commandes, outils |

Étiquettes mémoire déclarées par le monde (`core.md` §6.5) : `ecs.storage`, `ecs.entities`,
`ecs.deferred`, `ecs.log`, `ecs.index`, `ecs.hierarchy`. Les données d'un module sont comptées
sous `ecs.storage` (elles appartiennent au monde) ; ce que le module garde à lui (ressources,
caches) est sous ses propres étiquettes.

### 6.3 Budget d'allocation par frame

| Chemin | Allocations du tas en régime établi |
|--------|:---:|
| parcours, lecture par handle, écritures suivies, ligne par ligne ou par suites, commutateurs | 0 |
| enregistrer des changements, émettre des événements, envoyer des commandes, sous le plus haut niveau des voies | 0 |
| appliquer des changements dont les blocs de destination existent ou sont en réserve | 0 |
| emprunts des tâches, propagation | 0 (compteurs atomiques, arène de tâche) |
| première apparition d'un archétype, croissance d'une colonne au-delà de ses blocs de réserve, croissance d'une voie au-delà de son plus haut niveau, voie de plus quand la règle des workers ajoute un participant (une voie par participant, §3.8), segment du journal de structure plus grand que son plus haut niveau, segments d'un arbre reconstruit plus grands qu'avant | quelques-unes, **comptées par C-2 et visibles** (journal, `world.status`) : pas un régime établi |
| commandes `entity.*` et `component.*` qui rendent une liste ou une valeur réfléchie | sur le thread du point d'entrée, hors de la frame (`commandes.md` §6) |

### 6.4 Ce que la machine change, et ce qu'elle ne change pas (DEC-105)

Le monde ne suppose aucune machine : ce qui dépend du matériel est une règle, lue au
démarrage, recalculée quand le matériel disponible change en marche.

| Ce qui dépend du matériel | Règle | Très petite machine (un ou deux cœurs, un niveau, cache L1 de 32 Kio, pages de 4 Kio) | M2 Max (exemple de la machine de mesure) | Très grosse machine (64 cœurs ou plus) |
|---------------------------|-------|------|------|------|
| taille visée d'un bloc | fraction du cache L1 de données des cœurs de frame (§3.5) | 16 Kio | 64 Kio | 32 Kio (L1 de 64 Kio) |
| page d'index du magasin par clé | une page mémoire, `page / 4` entrées | 1 024 entrées | 4 096 entrées | selon la page |
| alignement des compteurs partagés | `CacheAligned` de `core.md` : constante de compilation, 128 octets sur `aarch64` et `x86_64`, signalée si la ligne lue la dépasse | 128 octets | 128 octets | 128 octets (signalé si la machine a plus) |
| découpage en lots | celui de l'ordonnanceur seul : une plage de blocs coupée en deux à la demande, sur le nombre de participants lu (`ordonnanceur.md` §3.7) ; le monde n'en sait rien | un ou deux lots par système ; le monde tourne en série sans rien changer d'autre | 8 workers de frame | des centaines de lots : la ligne du compteur d'emprunt d'un magasin est partagée par plus de tâches (risque, §13) |
| voies de changements différés | une par participant et par système `Structural` (§3.8) | une ou deux | 8 à 12 | une par participant, créée quand la règle des workers en ajoute |
| plages au même worker, plages voisines sur un cache partagé | **non promis** : sous macOS un worker n'est attaché à aucun cœur ; conçu pour Linux et Windows seulement, par le réglage mesuré `task.range_affinity` de `ordonnanceur.md` (défaut `off`) | sans objet | sans objet (macOS) | sous Linux et Windows, selon les groupes de cache lus, si la mesure le retient |

Ce que la machine **ne change pas** : le monde lui-même (invariance, §3.8). Ce qui ne se
mesure que sur la machine de mesure — la fraction du cache, le coût des emprunts — est
conçu pour les autres par la règle ci-dessus, et le dit ; les bancs publient la machine avec
leurs chiffres. Les blocs de colonnes sont des allocations séparées d'au moins une page :
deux tâches qui écrivent deux blocs n'écrivent jamais la même ligne de cache. Aucune grande
page (`core.md` §6.3, T-CPU-7).

**C-4 pour N workers.** Le critère se lit pour les N workers de frame que l'ordonnanceur place
sur le niveau de cœurs le plus rapide de la machine : efficacité = accélération à N ÷ N. Sur la
machine de mesure, N = 8 (les huit cœurs performance) : c'est le seuil du critère. Le banc
`bench/ecs-scaling` relève la courbe de 1 à N, et le niveau de chaque participant
(`task.thread.list`) ; sur une machine à un seul niveau, N est le nombre de cœurs moins ce que
l'ordonnanceur réserve.

### 6.5 Quand rien ne change

Scène chargée, aucune entrée, aucun mouvement : aucun changement différé (le nœud de plan lit
« vide » et repart) ; chaque système sur changement lit une version par type lu et ne tourne
pas ; la propagation ne trouve aucune ligne marquée ; la publication ne lit aucune ligne ; le
journal de structure n'est pas écrit ; aucune allocation. Coût, pour le monde, d'un pas
immobile : **une lecture atomique par type lu par chaque système, plus les barrières vides**,
indépendant du nombre d'archétypes, de blocs et d'entités (§3.6). Budget proposé pour la part
du monde : **au plus 5 µs pour 200 systèmes qui lisent chacun trois types**, quel que soit le
monde `[à mesurer : banc annoncé bench/ecs-changement]` ; le coût d'un nœud vide de
l'ordonnanceur est dans son propre budget. Un pas immobile n'est d'ailleurs souvent pas joué :
`frame.md` §3.10 endort la piste quand le bilan dit que rien n'a changé.

### 6.6 Ce qui borne le temps de compilation (D14, C-1)

1. Les deux crates de macros dépendent de `syn` 3, `quote` et `proc-macro2`, que
   `serde_derive` 1.0.229, `rkyv_derive` 0.8.18 et `clap_derive` 4.6.8 tirent déjà (vérifié
   sur le registre le 2026-11-17) : aucune bibliothèque d'analyse de plus dans l'arbre, et une
   seule version majeure de `syn` (`bevy_reflect_derive` 0.20.1 en ajouterait une seconde,
   `syn` 2).
2. Le code généré est **linéaire** : par type, un descripteur statique et trois `match` sur les
   champs ; par système, un nœud concret proportionnel à ses paramètres.
3. Les seules implémentations sur des n-uplets sont celles de `RowAccess`, jusqu'à 8 éléments,
   écrites par une macro déclarative de quatre lignes (essai C) ; `SystemNeed` n'en a aucune
   (un regroupement passe par `#[derive(SystemNeeds)]`). `bevy_ecs` 0.20.1 en génère jusqu'à
   16 éléments, sur 18 sites (`all_tuples!`, lu dans son source).
4. Les macros vivent dans leurs crates `*_macros` ; `t3dd_reflect` n'a qu'une dépendance
   optionnelle (`serde`, sans dérivation), `t3dd_ecs` une seule (`atomic_refcell`), deux si la
   bascule de DEC-114 fait entrer `hecs` (question 6), avec la seule option `std`, donc sans son
   option `macros` (sa dérivation, `hecs-macros`) ni macro procédurale.
5. Budget : celui de `serde` par type, **mesuré** (Q-ECS8, §12 ; crate de 200 types, profil dev
   du moteur, médiane de 5 builds) : **11,1 ms par type en build incrémental** (2,31 s, EIQ
   0,22 s, contre 0,093 s sans dérivation) et 41,6 ms par type à froid, dépendances comprises.
   Pour comparaison : `facet` 12,2 ms par type en incrémental, `bevy_reflect` 58,0 (5,2 fois
   `serde`, et une seconde version de `syn`, la 2, plus `unsynn`, dans l'arbre). La machine était
   très chargée juste avant la partie D (882 %, 166 % juste après) : un temps de compilation y est
   très sensible, et **le budget se lit donc en rapport à `serde` mesuré dans le même lancement**,
   pas en millisecondes. Il est vérifié par le banc annoncé `bench/macros-expansion` ; une crate
   feuille de 200 types et 50 systèmes doit rester sous C-1 (5 s en incrémental).

## 7. Défauts évités

| # | S'applique ? | Réponse du design | Vérification |
|---|:---:|---|---|
| D1 | oui | Monde par archétypes, entités par handles générationnels (génération retirée au bout du compteur), aucun ramasse-miettes : une entité meurt au point d'application de sa destruction. Les références entre entités sont des handles vérifiés à chaque lecture. Aucun `Rc`/`Arc` dans les données de jeu (composants, ressources, événements). **Une seule** possession partagée par monde, son stockage (`WorldCells`), prise hors d'un pas par les nœuds à la liaison de leur graphe (`StorageBinding`, lot de service), jamais clonée pendant un pas, et qui ne sort de la crate que sous une part opaque sans `Clone` (§3.9) ; admise par DEC-115 (`07-conventions-rust.md`, « Données et mémoire ») | tests : handle périmé → `Stale`, jamais l'entité suivante, y compris au bout du compteur ; `storage_binding_refused_in_step`, `step_refused_while_binding_open`, `one_share_per_bound_node`, `storage_shares_released_with_graph`, `storage_share_is_not_clone`, `storage_binding_is_not_clone` ; revue : un seul `Arc` dans `t3dd_ecs`, celui de `WorldCells` ; C-6 (P2) sans pic périodique |
| D2 | oui | Systèmes parallèles par défaut : le parallélisme se déduit des accès déclarés ; les conflits sont refusés à la construction du graphe ; chaque emprunt est contrôlé à l'exécution sans attente (forme B) ; parcours parallèle par plages de blocs découpées par l'ordonnanceur ; application des changements différés en parallèle, un nœud par magasin. | C-4, `bench/ecs-scaling` (≥ 80 % pour les N workers de frame ; N = 8 sur la machine de mesure) ; essais A et B (§10) ; test : un système qui écrit un type non déclaré reçoit `task.access_conflict`, aucune donnée n'est touchée |
| D3 | oui | Le monde est à l'étage de simulation ; la préparation du rendu lit une copie extraite, jamais le monde ; aucune attente entre étages ne vient d'ici. | revue de `frame.md` contre §5 ; test : la préparation du rendu ne tient aucun emprunt du monde (type) |
| D4 | oui | Zéro allocation en régime établi : blocs de capacité fixe et blocs de réserve, voies à capacité gardée, tables de travail dans l'arène de tâche (§6.3). | C-2 (`bench/alloc-frame`, test bloquant) sur `p1-simulation` avec créations, destructions, ajouts et retraits à chaque pas |
| D5 | oui | Réflexion à la compilation, statique, sans inscription au démarrage ; niveau « textes » absent du jeu livré sauf demande ; une seule dérivation pour commandes, réglages, scène, éditeur et réseau. | test : aucun état global écrit avant `main` (les descripteurs sont des `static`) ; test : le binaire livré de `p1-simulation` ne contient aucun texte de documentation de champ ; `bench/macros-expansion` |
| D6 | non | Sans objet : aucun pipeline GPU. | — |
| D7 | non | Sans objet : aucun rendu ; le monde fournit les lignes changées à l'extraction (P3). | — |
| D8 | non | Sans objet : aucune synchronisation GPU. | — |
| D9 | non | Sans objet : les systèmes sont du Rust compilé ; rien n'est interprété (la réflexion décrit, elle n'exécute pas). | — |
| D10 | oui | Ajouter un composant ou un système ne recompile que sa crate et le jeu : les descripteurs sont produits dans la crate du type, aucun registre central à régénérer ; le gel du registre est recommençable pour le rechargement à chaud (P7). | C-1 au rapport de P1 (modifier un composant de `p1-simulation`) ; `bench/macros-expansion` |
| D11 | non | Sans objet : pas d'éditeur en P1 (P8 sépare le processus de jeu). | — |
| D12 | oui | Positions `f64` absolues sans origine mobile ; détection de changement unique, lisible par la réplication ; identité réseau dérivée de l'identité stable ; autorité en données ; ordre déterministe (§3.12, §3.13). | test d'exactitude à 2⁴² unités ; test d'invariance (même empreinte `layout` avec deux tailles de bloc et à 1, 2, 3, 8, 64 participants) ; depuis DEC-136 : `snapshot_restore_roundtrip`, `component_fingerprints_stable`, `world_random_order_independent`, `worlds_share_nothing`, `remote_world_runs_no_authority_only_system`, `remote_world_refuses_foreign_structure` (§12) ; seconde passe : `relation_cleanup_same_any_machine`, `extract_apply_roundtrip`, `cosmetic_never_reaches_predicted`, et le test de CI `prep-ecs-xarch` (arm64, x86-64, WebAssembly) ; revue de `reseau.md` (P9) contre §3.13 et §3.17 |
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
| `OBJ-F10` génération de code avant compilation, coût de démarrage | macros dérivées dans le build normal ; aucun objet par défaut créé au démarrage | test « rien avant `main` » ; `bench/demarrage` de `core.md` |
| `OBJ-F11` références non déclarées invisibles | sans objet : aucune durée de vie ne dépend des références ; une référence périmée se voit à la lecture | test `Stale` |
| `OBJ-F12` destruction conditionnée aux ressources externes | le monde ne retarde rien ; le propriétaire d'une ressource la rend après les frames en vol (Q-3) | revue de `frame.md` et `gpu.md` |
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
| `OBJ-F25` à `OBJ-F37` (document, compositions, identités, annulation, mise en place d'un niveau) | `scene.md` ; ce que le monde fournit pour y répondre : §3.15 | revue de `scene.md` |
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
| `T-CPU-3` mimalloc, arènas, pools | MUST | oui | blocs de colonnes sur le tas global (mimalloc), vues et tables de travail dans l'arène de tâche, tampons à capacité gardée (`core.md`) | mesurable |
| `T-CPU-4` ordonnanceur conscient de la topologie | MUST | non ici | `ordonnanceur.md` ; ce design lui donne des plages contiguës de blocs, stables tant que la population ne change pas ; qu'une plage revienne au même worker n'est pas promis sous macOS (§3.5) | adaptée |
| `T-CPU-5` pas de mutex sur le chemin d'une frame | MUST | oui | aucun verrou dans le monde ; emprunts vérifiés sans attente ; aucune opération partagée pour créer une entité | mesurable |
| `T-CPU-6` pas fixe et interpolation | MUST | en partie | placement en un point défini, lignes marquées pour l'extraction ; la boucle et l'interpolation : `frame.md` | mesurable |
| `T-CPU-7` grandes pages | SHOULD | non | aucune grande page pour un programme sur Apple Silicon (`core.md` §6.3) | spécifiée seulement |
| `T-CPU-8` changements d'état ECS différés | SHOULD | **oui, dès la première version** | §3.8 : jamais de changement d'archétype au milieu d'un système, ordre fixé, application parallèle | mesurable |
| `T-LAT-6` aucune allocation système, I/O ni compilation dans une frame | MUST | oui | §6.3, D13 | mesurable |
| `T-PIL-1` registre de commandes unique | MUST | oui (ses commandes) | §9, déclarées par `#[command_set]` | mesurable |
| `T-PIL-2` mode sans fenêtre | MUST | oui | le monde ne dépend d'aucune fenêtre ; `p1-simulation` tourne sans | mesurable |
| `T-PIL-3` test de parité | MUST | oui (ses commandes) | entrent dans le test de `commandes.md` | mesurable |
| `T-REG-1` registre de réglages unique | MUST | oui (ses réglages) | §9 ; lus sans coût : le monde copie ses réglages dans sa ressource de configuration à leur changement, et les systèmes qui en dépendent sont réveillés par sa version | mesurable |
| `T-REG-3` test de couverture des réglages | MUST | oui (ses réglages) | entrent dans le test de `reglages.md` | mesurable |
| `T-NET-1` réseau : réplication par intérêt et en écart, prédiction et réconciliation, retour en arrière en option | SHOULD (P9) | préparé (DEC-136) | modèle de données de la réplication (§3.13) ; photo et retour en arrière, composants prédits, empreintes par composant, refus hors de l'autorité (§3.17) | mesurable en P1 pour la photo (`bench/ecs-instantane`) ; le reste en P9 |
| `T-ECS-1` pas de ligne de cache écrite par chaque tâche | SHOULD | **oui** (seconde passe) | version de type lue avant d'être écrite, écrite seulement si elle diffère (§3.6) ; emprunt du magasin pris une fois par nœud, la forme par tâche gardée en repli mesuré (§3.9, L6) | B1 `prep-ecs-contention` mesurable jusqu'à 12 fils ; 64 cœurs et plus conçus sans être mesurés |
| `T-ECS-2` liens entre entités de première classe | MUST | **oui** | magasin de paires hors archétype, index inverse, nettoyage déclaré dans l'ordre du nom stable (§3.18) | B7 `prep-ecs-relations` mesurable |
| `T-ECS-3` opérations en masse par requête | MUST | **oui** | un enregistrement, déplié dans l'ordre de la requête ; chemins par bloc (§3.19) | B2 `prep-ecs-masse` mesurable |
| `T-ECS-4` groupes par clé, parcours d'un seul groupe | MUST | **oui** | `group_key`, une suite de blocs par valeur de clé, `Query::group` (§3.19) | B4 `prep-ecs-groupes` mesurable |
| `T-ECS-5` photo par bloc ou par ligne, part étalonnée | SHOULD | **oui** (option `rollback`) | entrées de bloc au-delà d'une part étalonnée au démarrage ; photo complète (§3.17.2) | B3 `prep-ecs-photo-grain` et `bench/ecs-instantane` mesurables |
| `T-ECS-6` déterminisme d'une architecture à l'autre pour ce qui est prédit ou répliqué | MUST | **oui** | `f64` ordinaire, fonctions de `t3dd_math` seules dans les systèmes `predicted` et `replicated`, refus des appels de la plateforme par la dérivation (§3.21) | B5 `prep-ecs-xarch` : test de CI arm64, x86-64, WebAssembly ; bloquant |
| `T-ECS-7` SIMD par plateforme sans `unsafe` chez nous | SHOULD | **oui**, hors de ce design pour le build | niveau x86-64-v3 livré et choisi au lancement (`workspace.md`, `core.md`) ; ce design n'a ni `target_feature` ni `unsafe` (§3.21) | B6 `prep-ecs-simd` : constat du code machine en CI ; vitesse sur PC « conçue sans être mesurée » |
| `T-ECS-8` passage d'entités d'un monde à un autre | MUST | **oui** | `World::extract` vers un `CreationBatch`, identités conservées, références remplacées ; `entity.move` (§3.19) | test `extract_apply_roundtrip` ; `bench/ecs-structure` |
| `T-ECS-9` pas de bascule vers une bibliothèque avant les trois astuces | SHOULD | **oui** | au second tour de `prep-ecs` : vue préparée par requête (table archétype → bloc résolue une fois par exécution), index d'archétype dense dans l'entrée de la table des entités, table archétype → colonne contiguë par type ; témoin « `hecs` + nos marques » à côté (§12) | B9 `prep-ecs-classique` : sept charges classiques, tableau publié sans seuil |
| `T-ECS-10` réflexion : contrat de forme indépendant de la dérivation | SHOULD | **oui** | seuls les descripteurs sont lus (§3.14) | test `handwritten_desc_passes_reader_tests` |
| `T-PIL-5` texte venu d'un document marqué « non fiable » | MUST | **oui** (ses commandes) | les valeurs lues dans le monde par la réflexion (`entity.get`, `component.get`, `world.resource.get`, `world.event.read`) sont des valeurs réfléchies : tout texte y est marqué `untrusted` par le rédacteur de schémas (`commandes.md` §3.9.4) | tests de schéma de `commandes.md` |
| `T-PIL-8` nombres de 64 bits sur toutes les surfaces | MUST | **oui** (ses commandes) | versions, identités réseau, graines, octets : la règle de `commandes.md` §3.3.1 (un entier dont la plage dépasse 2⁵³ circule en texte) | `u64_roundtrip_on_all_surfaces` (`commandes.md`) |
| `T-IO-3` identité d'asset indépendante du chemin | MUST | **oui** (sa part) | `AssetId` (de `t3dd_base`, réexporté), `AssetRef`, `AssetHandle` (§3.3) ; le fichier d'accompagnement et l'index sont à P4 | test de collision et de reconstruction : P4 |
| `T-IA-8` l'IA des PNJ est un système d'autorité | MUST | **oui** (sa part en P1) | aléa par entité, colonnes de largeur fixe photographiables, foule ambiante non prédite déclarée telle (§3.20) | `bench/pnj-photo` (P6d) ; `bench/ecs-instantane` dès P1 |
| `T-CPU-11` handle compact de 32 bits pour les tables chaudes | SHOULD | **non en P1** (sa part) | `EntityHandle` reste de 64 bits ; un handle compact n'entre dans le monde que si `bench/pool` (B6, `core.md`) le justifie, et alors par amendement de ce design | B6 `bench/pool` (`core.md`) |
| `T-CPU-13` option `deterministic`, chemins de calcul figés | MUST | **oui** (sa part) | un système `predicted` ou `replicated` n'appelle que `t3dd_math` ; la dérivation refuse la liste fermée des maths de la plateforme (§3.21, T-ECS-6) | B5 `prep-ecs-xarch` ; test d'identité des maths de `core.md` |
| `T-PHY-2` un pas de physique par image, sous-pas réglables | MUST | **sa part seulement** | une famille de systèmes à `FamilyCadence::SubSteps(n)` (`frame.md` §3.16, point 9) : ses nœuds jouent n fois par pas, chacun sur `dt / n`, dans le même ordre ; n est un réglage du module, un sous-pas par défaut, lu à la frontière et relevé quand il change ; les changements de structure des passages s'appliquent une fois, dans l'ordre des passages (§3.9) ; le budget est `frame.family.<famille>.budget_permille` ; les sous-pas par îlot et le solveur sont à P5 | `family_substeps_run_n_times` (`frame-L3`), `substep_writes_seen_by_next_pass`, `substep_structural_changes_apply_in_pass_order` (L6) ; `prep-physique-solveur` (P5) |
| `T-PHY-5` parallélisme par les seules tâches de l'ordonnanceur | MUST | **oui** (sa part) | les systèmes de physique sont des nœuds du graphe comme les autres (§3.9) ; aucun thread à eux ; aucun nombre de cœurs supposé | `prep-physique-scaling` (P5) |
| `T-PHY-6` photo complète du monde physique, empreinte par pas | MUST | **oui** (sa part) | `capture_full` et `restore_full` (§3.17.2) ; empreintes par composant (§3.17.1) comparées en CI par B5 ; corps endormis gratuits par les marques de ligne | `full_photo_*` (L10) ; B5 ; `prep-physique-retour` (P5) |
| `T-ANI-14` deux classes d'état d'animation | MUST | **oui** (sa part) | classe A en colonne `predicted` compacte, temps en entiers, classe B `cosmetic` hors photo, refus au graphe (§3.20) | `cosmetic_never_reaches_predicted` (L6) ; B5 ; `prep-anim-identite` (P6b) |
| `T-ANI-15` budget d'animation lu par la boucle, dégradation par niveaux | MUST | **sa part seulement** | le budget est celui d'une famille, `frame.family.<famille>.budget_permille`, en fraction du pas (à 120 Hz, 1 ms vaut 120 ‰) ; le quota relevé est servi par le curseur de la famille (§3.9) ; les niveaux de dégradation sont à P6b | `family_*` (L6, `frame-L3`) ; `prep-anim-budget` (P6b) |
| `T-FILM-1` temps du cinéma dès P1 | MUST | **oui** (sa part) | genres `rate`, `timecode` et `timecode_format` de la réflexion ; un champ `timecode` dit d'où vient son format (§3.14) | tests du lecteur et de l'écrivain (L1) ; `timecode_field_without_format_refused` (L2) |
| `T-FILM-10` espace colorimétrique déclarable sur chaque couleur | MUST | **oui** (sa part) | `color_space` exigé sur tout champ de couleur, refus à la dérivation (§3.14) ; les opérateurs sont à P2, P3c et P6e | tests de compilation refusée (L2) |
| `T-CAO-4` grandes maquettes, projection partielle | MUST | **oui** (sa part) | le monde ne tient que ce qui est projeté ; positions `f64`, copies `f32` locales à la caméra (§3.20, EX-24) | `prep-grande-maquette` |
| `T-CAO-5` métadonnées libres non projetées | SHOULD | **oui** (sa part) | un composant `keyed` de clés et de valeurs, jamais en colonne dense, projeté à la demande (§3.20) ; le document l'écrit sous `[object.meta]` (`scene.md` §3.20) | test de réimport (P4, P11) |
| `T-CAO-9` unités photométriques déclarables | SHOULD | **oui** (sa part) | la liste fermée des unités prend `PhotometricUnit` de `core.md` (§3.14) | la dérivation refuse une unité hors liste (L2) |
| `T-MON-1` clé de cellule entière hiérarchique | MUST | **oui** (le type) | `CellKey` (niveau, x, y, z), 64 bits ou 128 bits par l'option `cell-key-128`, sans conversion implicite, même type que la clé de groupe (§3.22.1) | `prep-monde-cle` ; `cell_key_no_implicit_conversion`, `cell_key_orders_same_any_machine` (L3) |
| `T-MON-5` contenu d'autorité d'une cellule par une origine de lot à lui | MUST | **oui** (l'origine) | `BatchOrigin::Cell { cell, version }` : fonction pure de l'empreinte et de l'écart, entrée datée, coupée par comptes, rejouée sans monter le plancher (§3.22.2) ; le service des cellules est à P6 | `cell_batch_rewound_and_replayed`, `cell_batch_does_not_raise_floor` (L10) ; `prep-monde-activation` (P6) |
| `T-MON-7` identité d'un objet généré | MUST | **oui** | `generated_id` : les quatre mots de `t3dd_math::draw` (graine, empreinte de la cellule, règle, index), défini ici ; le monde la range comme toute identité stable (§3.22.4) | `generated_id_same_any_machine` (L3) ; `prep-monde-genese` (P6) |
| `T-UI-1` arbre d'interface retenu dans le monde | MUST | **oui** (sa part) | lien parent-enfant ordonné (`ordered`), aspects en composants, `changed_rows` pour les abonnements, aucun type d'interface prédit (§3.22.3) ; l'interface est à P3b | `ordered_relation_keeps_sibling_order` (L5), `changed_rows_reads_nothing_when_unchanged` (L4) ; `prep-ui-reactivite` (P3b) |
| `T-EFX-2` une particule n'est pas une entité ; un effet en est une | MUST | **oui** (sa part) | composant d'effet (type, graine, pas de naissance), âge déduit, événement de présentation daté à clé stable (§3.22.5) ; les particules sont à P6b | `presentation_event_same_key_after_resim` (L10) |
| `T-EFX-25` effets déterministes par graine | MUST | **sa part** | la graine d'un effet et celle de ses enfants passent par la fonction du socle ; aucun tirage d'effet dans le monde (§3.22.5) | `prep-effets-determinisme` (P6b) |
| `T-JEU-3` frontière stable entre moteur et jeu | MUST | **sa part** | les types se désignent par nom stable, signature de réflexion et empreinte de forme (§3.4, §3.14) ; jamais de générique entre crates | test de `core.md` (empreinte de chargement) |
| `T-JEU-4` un type qui traverse un rechargement est désigné par son nom stable | MUST | **oui** | regel par nom stable, colonnes changées de clé sans bouger (§3.22.6) | `reload_same_layout_loses_no_entity` (L6) |
| `T-JEU-5` disposition changée : champs `saved` en mémoire, même pas de migration ; photo de rechargement par blocs | MUST | **oui** (sa part) | sérialisation en mémoire des champs `saved`, migration de `scene.md`, photo complète sous l'option `full-photo` sans `rollback`, sa durée comparée à `frame.reload.snapshot_max_permille`, en millièmes du pas (§3.22.6) | `prep-etat-recharge` (P7) ; `bench/ecs-instantane` |
| `T-JEU-6` échange du code entre deux pas | MUST | **sa part** | le gel est recommençable ; l'échange et son plafond sont à `frame.md` et P7 | tests de `frame.md` et P7 |
| `T-EDI-5` inspecteur par réflexion, édition de plusieurs objets | MUST | **sa part** | attributs `editor(multi_edit, order, group, category)`, `multi_edit = false` d'office pour les identités et les liens ; l'inspecteur est à P3b (§3.22.7) | `editor_attributes_in_descriptor` (L2) ; `prep-editeur-inspecteur-multi` (P3b) |
| `T-WEB-3` le fil d'exécution est un fournisseur ; zéro fil de travail (les deux chemins de DEC-215) | MUST | **sa part** | le monde est le même à zéro worker (§3.22.8) ; au chemin 1, le module de jeu de Trillion3D n'a jamais besoin d'un fil | `same_world_zero_workers` (L5) |
| `T-WEB-6` budget mémoire par classe d'appareil, arènes réutilisées, plafond de 4 Gio en wasm32 (les deux chemins) | MUST | **sa part** | réserves comptées dans `memory.budget_bytes`, `World::trim` qui lit `memory.returns_to_system` (§3.22.8) ; au chemin 1, la mémoire du module de jeu suit le même budget | `trim_keeps_reserve_when_memory_never_shrinks` (L3) ; `prep-web-memory` (P8b) |
| `T-NON-30` monde : origine mobile, tout générer à l'exécution, cellule qui monte le plancher, générateur de bibliothèque | NON (à ne pas faire) | **tenu** | positions `f64` absolues ; origine `Cell` qui ne monte pas le plancher (§3.22.2) ; `t3dd_math::draw` seul (§3.22.4) | `cell_batch_does_not_raise_floor` (L10), `generated_id_same_any_machine` (L3) |
| `T-NON-44` code de jeu : `TypeId` comme identité qui traverse un rechargement ; second chemin de migration | NON (à ne pas faire) | **tenu** | regel par nom stable ; un seul pas de migration, celui de `scene.md` (§3.22.6) | `reload_same_layout_loses_no_entity` (L6) |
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
| Ordre faible entre systèmes, mélange aléatoire de l'ordre des systèmes en conflit pour trouver les dépendances cachées (`bevy_ecs` 0.20) | https://bevy.org/news/bevy-0-20/ | trouver un ordre implicite | **oui** : `task.test.shuffle_seed` de `ordonnanceur.md` mélange l'ordre des nœuds prêts et des lots ; le test d'invariance le joue sur dix graines (§12) | — |
| Conversion d'un objet de trait vers `dyn Any` (« trait upcasting ») et emprunts mutables disjoints dans une tranche (`get_disjoint_mut`), stables depuis Rust 1.86 | https://blog.rust-lang.org/2025/04/03/Rust-1.86.0/ | stockage typé et déplacements entre colonnes **sans `unsafe`** | **oui** : c'est ce qui rend le magasin par type écrivable en Rust sûr | essai compilé (§10) |
| ECS sans `unsafe` publiés (`secs` 0.1.0 : ensembles épars et cellules à emprunt dynamique, un seul thread) | https://github.com/wick3dr0se/secs ; source `secs` 0.1.0 | — | **non** : ni archétypes, ni parallélisme ; ce design obtient les deux par le partage statique par étape | §10 |
| Réflexion par descripteurs constants (`facet` 0.46, dérivation sur `unsynn`) | https://github.com/facet-rs/facet | description statique, nombreux formats | **non** comme dépendance (accès par pointeurs typés effacés, version 0.x qui change souvent, « buyer beware » sur sa page) ; **retenue comme idée** : nos descripteurs sont statiques aussi | `prep-ecs` Q-ECS8, mesuré : 12,2 ms par type en incrémental, 1,1 fois `serde`, sans `syn` (§6.6) |
| Entités créées par un tampon différé : provisoires, remplacées par leur vrai handle à l'application (Unity Entities) | https://docs.unity3d.com/Packages/com.unity.entities@1.3/manual/systems-entity-command-buffer-playback.html | handles indépendants des threads | **oui** : `PendingEntity`, remplacée dans l'ordre d'application, références remappées par la réflexion (§3.3) | test d'invariance |
| Propagation des transformations qui saute les arbres immobiles, désactivée au-delà d'une part d'entités en mouvement (30 %, `bevy_transform` 0.18 ; réglable, activée par défaut en 0.19) | https://docs.rs/crate/bevy_transform/latest/source/src/systems.rs | ne pas payer les arbres immobiles, ni le suivi quand tout bouge | **oui, en deux formes** : arbres sales en ordre de parcours, ou niveaux en parcours des lignes, au seuil mesuré (§3.12) | `bench/ecs-hierarchie` |
| Transformation globale affine (cisaillement gardé) : `GlobalTransform` sur `Affine3A` (Bevy 0.20.1) ; matrice 4 × 4 et `PostTransformMatrix` pour l'échelle non uniforme (Unity Entities) | https://docs.rs/bevy_transform/latest/bevy_transform/components/struct.GlobalTransform.html ; https://docs.unity3d.com/Packages/com.unity.entities@1.3/manual/transforms-concepts.html | une image juste sous un parent étiré | **oui** : `GlobalPlacement` affine, position en `f64` (§3.12) | test : enfant tourné sous un parent d'échelle (2, 1, 1), comparé au produit des matrices |
| Diagnostics de compilation personnalisés (`#[diagnostic::on_unimplemented]`, stable depuis Rust 1.78) | https://doc.rust-lang.org/reference/attributes/diagnostics.html | des erreurs lisibles pour l'auteur d'un jeu | **oui** (§3.9, essai C) | test de compilation qui doit échouer, message vérifié |
| Formats `serde` pilotés par une réflexion, sans dérivation (`DeserializeSeed`) | https://docs.rs/serde/latest/serde/de/trait.DeserializeSeed.html | une seule dérivation, lecteurs éprouvés | **oui**, proposé (§3.14, essai D) | `bench/reflect` |
| `syn` 3 (2026), partagé par `serde_derive`, `rkyv_derive`, `clap_derive` | registre public, versions lues le 2026-11-17 | aucune bibliothèque d'analyse de plus | **oui** | §6.6 |
| Retour en arrière par trois demandes du moteur au jeu : sauver l'état, charger l'état, avancer d'un pas ; le jeu choisit comment sauver (GGRS 0.13, successeur « Fortress Rollback ») | https://docs.rs/ggrs/0.13.0/ggrs/enum.GgrsRequest.html (lu le 2026-11-18) ; étude `docs/references/etude-multijoueur.md` | sauver et revenir d'un pas | **dépassé** : le monde sait seul photographier ce qui a changé, par ses marques de ligne, sans que le jeu écrive de sauvegarde ; un pas est le graphe du pas, rejouable (§3.17, `frame.md` §3.15) | `bench/ecs-instantane` |
| Copie de la frame d'état entière, avec un mode « diff » qui ne copie que les blocs changés ; prédiction coupée : les entités hors d'une zone ne sont pas simulées dans les frames prédites (Photon Quantum 3) | https://doc-api.photonengine.com/en/quantum/current/class_photon_1_1_deterministic_1_1_deterministic_frame.html ; https://doc.photonengine.com/quantum/v3/video-tutorials/prediction-culling (lus le 2026-11-18) | ne payer que ce qui change ; ne rejouer que ce qui compte | **oui, et au-delà** : photo à la ligne, pas au bloc, seulement pour les types `predicted` ; resimulation limitée aux entités `Predicted` (§3.17) | `bench/ecs-instantane` ; `bench/resimulation` (`frame.md`) |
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
| positions `f64` | gardées dans la logique de jeu ; le rendu de Trillion3D reçoit des positions relatives ; ce que son document de niveau sait porter est à `export-web.md` (avertissement si une position sort de sa plage) | gardées ; la réduction vers `f32` relative à la caméra est celle de `t3dd_math`, comme en natif |
| réflexion, niveau « exécution » | gardée | gardée |
| réflexion, niveau « textes » | perdue dans le jeu exporté (l'éditeur web a ses libellés) | perdue dans un jeu livré, comme en natif |
| parcours parallèle | réduit : un seul fil | réduit à la réserve de Workers que la page permet |
| commandes `entity.*`, `component.*`, `world.*`, `system.*` | selon ce que `export-web.md` garde du pilotage dans la page | par le pont de l'hôte (`commandes.md` §3.18.8) |
| photo et retour en arrière, composants prédits (DEC-136) | perdus : ni l'option `rollback` ni piste qui prédit ; `predicted` reste une donnée sans effet ; le multijoueur du moteur web est à `export-web.md` | à décider par `export-web-webgpu.md` (P8b) ; rien en P1 |

## 9. Surface de commande

Noms selon la grammaire de `commandes.md` §9.3 ; domaines du socle `entity`, `component`,
`world`, `system`. Classe d'effet selon `commandes.md` §3.4 : ces commandes agissent sur le
**monde vivant** (`control`) ou le lisent (`observe`) ; modifier le document passe par
`scene.*` (§3.16). Toutes s'appliquent à la frontière de commandes et rendent l'enveloppe
`t3dd.result.v1`. Une référence d'entité s'écrit comme `commandes.md` le prévoit
(`ObjectRef` : identifiant stable, chemin de document résolu par `scene.md`, ou handle de
session `17v3`) ; un handle périmé rend `stale_reference`, jamais une autre entité.

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Événements émis |
|---------------------|-----------|----------|-------|:---:|-----------------|
| `entity.create` | `components` (liste `{type, value?}`, valeur par défaut du type si absente), `parent?`, `count?` (1 par défaut), `dry_run` | handles créés (et identité stable si demandée), archétype | `control` : crée au point d'application de la frontière | non | `entity.created` |
| `entity.destroy` | `entities`, `recursive?` (enfants compris), `dry_run` | entités détruites, enfants détachés ou détruits | `control` | non (monde vivant : la scène, elle, n'est pas touchée) | `entity.destroyed` |
| `entity.get` | `entity`, `types?` | tous les composants (ou ceux demandés), chacun par la réflexion ; archétype ; identités ; commutateurs | `observe` | non | — |
| `entity.list` | `with?`, `without?`, `changed_since?` (version), `enabled?`, `limit`, `cursor` | page d'entités qui correspondent, avec le nombre total | `observe` | non | — |
| `entity.search` | `stable_id?`, `name?`, `net_id?` | entités trouvées | `observe` | non | — |
| `entity.set_parent` | `entity`, `parent` (ou rien pour détacher), `position?` (rang parmi les enfants), `keep_global?` | lien posé, placement local recalculé si `keep_global` | `control` | non | `entity.reparented` |
| `component.get` | `entity`, `type`, `field?` (chemin) | valeur, ou valeur du champ | `observe` | non | — |
| `component.set` | `entity`, `type`, `value` ou `field` + `value`, `dry_run` | valeur effective relue après application ; bornes de la réflexion vérifiées (`invalid_arguments` avec le champ et la plage) | `control` | non | — |
| `component.add` | `entity`, `type`, `value?`, `dry_run` | archétype de destination | `control` | non | — |
| `component.remove` | `entity`, `type`, `dry_run` | archétype de destination ; valeur retirée | `control` | non | — |
| `component.enable` / `component.disable` | `entity` ou `with` (filtre), `type` (commutateur), `dry_run` | nombre de lignes basculées | `control` | non | — |
| `component.list` | `module?` | types déclarés : nom stable, module, stockage, marquage, rôle, commutateur, réplication, version | `observe` | non | — |
| `component.describe` | `type` | descripteur complet de la réflexion (champs, genres, bornes, unités, défaut, version, alias ; textes si le build les a) | `observe` | non | — |
| `world.status` | — | entités vivantes, réservées ; archétypes ; blocs ; octets par étiquette ; version courante ; plus haut niveau des tampons ; **compteurs** : groupes de chargement trop gros (`oversized_groups`), lignes cisaillées publiées par décomposition (`sheared_rows`), identités refusées (`identities_refused`), trous du journal de structure vus par un lecteur (`log_gaps`), pertes d'événements (somme, le détail par `world.event.list`) ; possessions partagées du stockage tenues par des nœuds (`storage_shares`, §3.9) et liaison ouverte (`storage_binding_open`) | `observe` | non | — |
| `world.event.list` | `module?`, `cursor?` | types d'événements : nom stable, module, taille, pas gardés, longueur de chaque file, lecteurs (systèmes) et leurs pertes | `observe` | non | — |
| `world.event.read` | `type`, `cursor?` (rendu par l'appel précédent), `limit` | événements gardés après le curseur, chacun par la réflexion, avec son pas et son rang ; curseur suivant ; nombre perdus depuis le curseur | `observe` | non | — |
| `world.event.add` | `type`, `value`, `dry_run` | rang de l'événement dans la file du pas ; valeur effective, bornes vérifiées | `control` | non | — |
| `world.archetype.list` | `cursor?` | archétypes : types, lignes, blocs, lignes par bloc | `observe` | non | — |
| `world.change.list` | `after` (version), `kinds?`, `types?`, `limit` | enregistrements du journal de structure, trous signalés | `observe` | non | — |
| `world.get_fingerprint` | `form` (`layout` ou `content`) ; depuis DEC-136 : `by_component?` et `components?` (filtre), `keys?` (`layout` ou `identity`, §3.17) | empreinte, nombre d'entités couvertes ; par composant : `(nom stable, empreinte)` | `observe` | non | — |
| `world.rollback.status` (option `rollback`) | — | fenêtre, plancher et sa raison (fenêtre, borne de mémoire, dernier lot de création : codes `ecs.rollback_too_old`, `ecs.rollback_before_load`), pas le plus récent, octets de l'ombre et des segments, retours faits, profondeur et durée du dernier, segments rendus par la borne | `observe` | non | — |
| `world.resource.list` | `module?` | ressources : type, module, version | `observe` | non | — |
| `world.resource.get` | `type`, `field?` | valeur par la réflexion | `observe` | non | — |
| `world.resource.set` | `type`, `value` ou `field` + `value`, `dry_run` | valeur effective | `control` | non | — |
| `system.list` | `module?`, `phase?` | systèmes : module, phase, accès, politique, état (allumé, éteint), dernière version, exécutions, sauts, temps cumulé ; depuis DEC-136 : `predicted`, `authority_only` (absent du graphe d'un monde en `remote`, §3.17) | `observe` | non | — |
| `system.describe` | `name` | déclaration complète, contraintes d'ordre, conflits avec les autres systèmes de sa phase | `observe` | non | — |
| `system.enable` / `system.disable` | `name`, `dry_run` | état effectif ; les systèmes qui dépendaient de son ordre | `control` | non | `system.enabled`, `system.disabled` |
| `entity.destroy`, `component.add`, `component.remove` : **forme par filtre** (seconde passe, §3.19) | en plus de `entities` ou `entity` : `with`, `without` (et pour `component.add`, la même `value` pour toutes) ; `limit?` pour l'essai à blanc | nombre d'entités touchées ; par archétype, le chemin pris (blocs entiers ou lignes) | `control` ; une opération en masse, appliquée au point de la frontière | non | `entity.destroyed` (une liste par frontière) |
| `entity.relation.add` / `entity.relation.remove` (§3.18) | `type` (un type de lien), `source`, `target`, `payload?`, `dry_run` | paire posée ou retirée ; pour `targets = "one"`, la paire remplacée | `control` | non | `entity.related`, `entity.unrelated` (une liste par frontière) |
| `entity.relation.list` | `entity`, `side` (`source` ou `target`), `type?`, `cursor?`, `limit` | paires : type, autre entité, charge par la réflexion ; la hiérarchie comprise, en lecture, comme `spatial.parent` | `observe` | non | — |
| `entity.move` (§3.19) | `entities` ou `with` + `without`, `from_track`, `to_track`, `mode` (`move`, `copy`), `follow?` (types de lien), `dry_run` | entités arrivées et leurs nouveaux handles, identités gardées, références pendantes et types absents comptés | `control`, portée `global` (nœud S2 du lot de service, les deux mondes prêtés) ; refusée vers ou depuis une paire en marche (`world.pair_running`) | non | `entity.moved {from, to, count}` |
| `world.rollback.photo.create` / `world.rollback.photo.list` / `world.rollback.photo.remove` (option `rollback`, §3.17.2) | `track?` ; `photo` pour `remove` | photo complète prise (pas, octets) ; photos gardées ; place rendue | `control` / `observe` / `control` | non | — |
| `world.rollback.photo.restore` (option `rollback`) | `photo`, `track?`, `dry_run` | pas remis, lignes remises, handles gardés ; refusée sur un monde qui fait foi d'une paire en marche | `control` | non | `world.rolled_back` |
| (réservé, troisième passe) `world.cell.*`, `world.source.*`, `world.layer.*`, `world.seed.*`, `world.delta.*` | — | sous-domaines du domaine `world` cédés au module `world` de P6 (`commandes.md` §3.18.1) ; P1 n'en déclare aucune | — | — | — |

Le graphe d'ordonnancement d'une frame se lit par `task.graph.get` (`ordonnanceur.md`) ;
les phases par les commandes de `frame.md`.

Sujets d'événements de ce design : `entity.created`, `entity.destroyed`, `entity.reparented`
(regroupés par point d'application : une liste par frontière, pas un événement par entité),
`component.changed` (sur abonnement explicite, par type : la tâche de service ne lit les
marques de ce type que s'il a un abonné), `system.enabled`, `system.disabled`,
`world.identity_refused` (entité, entité qui tient déjà l'identité, système auteur ; §3.3) ;
sous l'option `rollback`, `world.rolled_back {from, to, changes}` (§3.17).
Les verbes `list`, `read`, `add` sont dans la liste fermée de `commandes.md` §9.3 (`add` :
« appartenance à une collection », ici la file du pas) ; aucun verbe n'est demandé en plus. Sans abonné,
aucun ne coûte rien (`commandes.md` §3.7.3).

Ce qui ne peut pas être exposé : rien. Le stockage d'un type (dense ou par clé), son
marquage et son rôle sont des choix de compilation : ils se **lisent** par
`component.describe`.

**Texte non fiable, nombres de 64 bits** (seconde passe, DEC-152, T-PIL-5, T-PIL-8). Les valeurs
que rendent `entity.get`, `component.get`, `world.resource.get` et `world.event.read` sont lues
dans le monde par la réflexion : tout texte qui s'y trouve (un `Name`, un champ de texte d'un
composant) vient de données d'auteur, d'un document ou d'un joueur, et le rédacteur de schémas le
marque `untrusted` (`commandes.md` §3.9.4) ; aucune description de ces commandes n'en contient. Les
entiers de 64 bits dont la plage dépasse 2⁵³ (versions du monde, identités réseau, graines, octets)
circulent en texte décimal selon la règle de `commandes.md` §3.3.1. Le verbe `move` est ajouté à
la liste de `commandes.md` §9.3 pour `entity.move` ; les autres verbes ci-dessus y sont déjà.

**Codes d'erreur ajoutés par la troisième passe** (domaine `ecs`, forme de `commandes.md` §3.5.3) :
`ecs.cell_key_out_of_range` (une coordonnée ou un niveau hors des bits de la `CellKey`, §3.22.1 ; avec
la coordonnée et sa borne), `ecs.rollback_cell_unavailable` (un retour en arrière qui demanderait une
cellule que le service ne peut plus redonner, §3.22.2 ; avec la cellule et sa version),
`ecs.ui_type_predicted` (compilation refusée d'un type d'interface déclaré `predicted`, §3.22.3).

### Réglages

Déclarés par le mécanisme de `reglages.md` (§3.3) : chaque réglage dit s'il dépend du matériel
(tour d'accord, point 8). **Machine** : `none` — la bonne valeur ne dépend pas de la machine, avec
la raison — ou `derived(fonction, reads = [faits])`, une règle sur les faits lus (DEC-105), qui
accepte `auto` dans toute source. Aucun budget n'est une durée fixe : il est en fraction du pas.
Les réglages `none` dont le défaut sort d'une mesure sur la machine de mesure sont marqués
« à mesurer » : C-9 les liste à part, et la raison écrite ici dit pourquoi le résultat vaut sur
une autre machine.

**Les marques `to_measure`, « à mesurer » et `[à mesurer : …]` se lisent « à trancher par la
mesure »** (préparation de la validation, DEC-223) : la valeur écrite est le défaut que le code prend
en attendant ; le banc nommé tranche après la validation ; la règle est DEC-103 et DEC-130 (l'option
plus rapide au-delà du bruit l'emporte, sans seuil relatif ; dans le bruit, le défaut reste), sauf là
où la ligne nomme un budget absolu ; changer d'option est un changement de valeur, par amendement.
Les points qui pèsent plus qu'une valeur sont repris au §13 (« Points à trancher par la mesure »).

| Réglage | Type | Défaut, et d'où il vient | Machine | Bornes | Unité | Portée | Prise d'effet | Valeur par niveau de rendu |
|---------|------|--------------------------|---------|--------|-------|--------|:---:|----------------------------|
| `ecs.chunk.target_bytes` | entier | la règle de §3.5 : plus grande puissance de deux sous `l1_fraction` × le plus petit cache L1 de données des niveaux qui portent des workers de frame, bornée entre une page et 1 Mio ; 64 Kio sur la machine de mesure, 16 Kio avec un cache de 32 Kio | `derived(chunk_target_bytes, reads = ["cpu.levels", "memory.page_bytes"])` | 1 page à 1 Mio | octets | moteur, projet | archétypes créés ensuite | — |
| `ecs.chunk.l1_fraction` | réel | 0,5, par repli : `prep-ecs` Q-ECS2 (`bench/resultats/P1/prep-ecs.json`, B1) n'a lu aucun écart hors du bruit entre 1/8 et 2, machine pas au repos ; `to_measure` (second tour de `prep-ecs`, B1 ; question 7) | `none` : une part du cache, pas une taille ; elle laisse la place aux autres colonnes et à la pile du système dans **ce** cache, quelle que soit sa taille | 0,125 à 4 | fraction du cache L1 | moteur | archétypes créés ensuite | — |
| `ecs.chunk.min_rows` | entier | 64 : un bloc contient au moins un mot entier de 64 bits de commutateurs, que le parcours des suites allumées lit d'un coup (§3.6) ; et l'en-tête de 40 octets y pèse environ 2 % pour des lignes de 32 octets (40 / 2 048), moins de 1 % dès 128 lignes | `none` : un rapport de tailles de format | 1 à 65 536 | lignes | moteur | archétypes créés ensuite | — |
| `ecs.chunk.max_rows` | entier | 16 384 : au-delà, un bloc d'un archétype aux composants minuscules devient une unité de travail trop grosse pour se partager | `none` : une borne en lignes, que la règle d'octets ci-dessus atteint rarement | 64 à 1 048 576 | lignes | moteur | archétypes créés ensuite | — |
| `ecs.chunk.spare_per_column` | entier | 1 : une population qui oscille autour d'une frontière de bloc n'alloue rien ; les blocs vidés au-delà ne sont rendus qu'à l'étape `trim` (§3.5, §6.2). Le témoin du banc préparatoire, qui les rendait tout de suite, allouait en régime établi (A5 : 235 à 240 allocations par passe de 100 000 créations et destructions ; A4 : 0 à 2 340 par passe selon la taille ; comptes exacts, indépendants de la charge) : c'est ce que la règle de `trim` évite, et ce que vérifie C-2 | `none` : un compte de blocs | 0 à 64 | blocs | moteur, projet | immédiat | — |
| `ecs.change.default_tracking` | choix : `rows`, `chunks` | `chunks`, `measure: bench/resultats/P1/prep-ecs.json` (Q-ECS3, partie 2 : l'écriture ligne par ligne coûte 3,11 fois l'écriture sans marques à 10 % de lignes changées, au-delà du bruit, pour un seuil de 1,10 ; réponse (b) de la question 3, DEC-108) ; sans effet sur un type `replicated` ou `authored` ni sur les types spatiaux, suivis par ligne d'office (§3.6) | `none` : ce que voient les lecteurs en aval ne dépend pas de la machine | — | — | projet | build (la déclaration d'un type) | — |
| `ecs.apply.batch_budget_fraction` | réel | pour les lots d'origine `Service` seulement (§3.8) : 0,125 de la durée nominale du pas que donne `frame.md` (à 120 pas par seconde, le défaut d'un nouveau jeu (DEC-116), environ 1 ms ; à 60, environ 2 ms ; à 240, environ 0,5 ms), à mesurer avec `scene.md` | `none` : une fraction du pas | 0,01 à 1 | fraction du pas | projet, scène | immédiat | — |
| `ecs.apply.world_batch_rows_per_step` | entier | 16 384 lignes ; `reasoning:` une borne qui ne dépend que du monde, avec sa voisine en octets (la plus petite s'applique), pour qu'un lot du jeu se coupe aux mêmes pas sur toute machine, dans une paire et dans une rafale (§3.8) ; hypothèse, non mesurée : à quelques nanosecondes par ligne déplacée par tranches, 16 384 lignes tiendraient sous le huitième d'un pas à 120 pas par seconde, avec de la marge ; ce n'est **pas** une valeur de la machine (DEC-148) : une machine plus lente garde la même valeur, un jeu qui crée de grosses vagues la règle ; `to_measure: bench/ecs-structure` ; **`simulation`** | `none` : une propriété du jeu | 1 à 1 048 576 | lignes par pas | piste (`track`) ; projet, scène | `next_boundary` | — |
| `ecs.apply.world_batch_bytes_per_step` | entier | 2 Mio ; `reasoning:` le compte de lignes ne borne pas un pas quand les lignes sont lourdes (à 200 ns par ligne, 16 384 lignes font 3,3 ms, 40 % d'un pas à 120 pas par seconde) ; une borne en octets copiés (lignes × taille des types du lot, connue sans la machine) les borne aussi ; hypothèse, non mesurée : 2 Mio déplacés par tranches tiennent sous le huitième d'un pas à 120 pas par seconde ; ce n'est pas une valeur de la machine (DEC-148) ; `to_measure: bench/ecs-structure` (lignes de 16 octets à plusieurs centaines) ; **`simulation`** | `none` : une propriété du jeu | 4 Kio à 1 Gio | octets par pas | piste (`track`) ; projet, scène | `next_boundary` | — |
| `ecs.log.max_bytes` | entier | règle : 1/1 024 de la mémoire permise au processus, bornée entre 1 Mio et 256 Mio (16 Mio pour 16 Gio permis, soit un million d'enregistrements) ; la part qu'un historique peut prendre sans peser sur le jeu, et assez pour garder cinq pas du banc `bench/ecs-structure` (200 000 enregistrements, 3,2 Mio par pas) sur une machine de 16 Gio ; le pas en cours n'est jamais coupé (§3.6) | `derived(log_max_bytes, reads = ["memory.allowed_bytes"])` | 1 Mio à 4 Gio | octets | moteur, projet | immédiat | — |
| `ecs.log.retained_ticks` | entier ou `auto` | `auto` = 2 × `frame.sim.max_backlog_ticks` : un lecteur hors du pas (la scène au lot de service, `world.change.list`) passe au moins une fois par lot, un lot ne joue jamais plus de `max_backlog_ticks` pas, et la marge double couvre un lot en retard ; P9 y ajoutera sa fenêtre d'acquittement. Borné par `ecs.log.max_bytes`. **À 120 pas par seconde** (défaut d'un nouveau jeu, DEC-116), `max_backlog_ticks` = `auto` vaut 16 pas (`frame.md` §9), donc **32 pas retenus** (16 à 60) : la même durée qu'avant, environ 267 ms, en deux fois plus de segments. Effet sur le plafond `ecs.log.max_bytes` : pour un jeu dont les changements de structure suivent le temps (tant de créations par seconde), chaque pas en porte deux fois moins, les octets retenus ne changent pas, et le plafond n'est **pas** atteint plus souvent ; pour un jeu qui en fait autant à chaque pas, les octets retenus doublent et le plafond est atteint **deux fois plus tôt** — c'est le cas de `bench/ecs-structure` (3,2 Mio par pas : 102 Mio pour 32 pas, 51 Mio pour 16, au-dessus des 16 Mio d'une machine de 16 Gio dans les deux cas) ; le plafond retire alors les plus vieux segments, jamais celui du pas en cours (§3.6) | `none` : un nombre de pas, tiré d'un réglage de `frame.md`, pas de la machine | 2 à 65 536 | pas | projet | immédiat | — |
| `ecs.entity.max` | entier | 16 777 216 (2²⁴) : réserve la table des blocs (8 octets par bloc), pas les entités | `none` : un choix du projet | 2¹⁰ à 2³² − 1 − 2¹⁶ (amendement 23 point 13) | entités | projet | rechargement | — |
| `ecs.entity.block_entries` | entier | 16 384 (192 Kio par bloc de 12 octets par entrée) : à `ecs.entity.max` = 2²⁴, la table des blocs fait 1 024 entrées (8 Kio, réservée d'un coup) ; et un bloc de 192 Kio reste petit devant les composants des 16 384 entités qu'il sert (au moins 16 octets chacune, donc au moins 256 Kio) | `none` : une granularité d'allocation, sans lien avec un cache | 1 024 à 2²⁰ | entrées | moteur | rechargement | — |
| `ecs.archetype.warn_tail_fraction` | réel | 0,25 : un avertissement au journal, en une ligne (amendement 25 point 31 (h) ; le détail par archétype se lit par `world.archetype.list`), quand les lignes **vides** des derniers blocs d'archétypes dépassent un quart de la mémoire des blocs : la fragmentation coûte alors autant qu'un quart de mémoire en plus à parcourir. Remplace le nombre fixe d'archétypes de la passe précédente, qui ne disait rien de ce qu'ils coûtent | `none` : un rapport de mémoires | 0,05 à 1 | part de la mémoire des blocs | projet | immédiat | — |
| `ecs.archetype.warn_tail_min_bytes` (amendement 25 point 31 (g)) | entier | 1 Mio ; `reasoning:` sous un mébioctet de lignes vides, le monde tient dans les caches d'un cœur des machines visées : sa fragmentation ne coûte ni mémoire qui compte ni défaut de cache, et la part seule ferait avertir tout monde de quelques entités | `none` : une quantité de mémoire que le monde compte lui-même | 0 à 1 Gio ; 0 : la part seule juge | octets | projet | immédiat | — |
| `ecs.spatial.level_pass_margin` | réel | 1 : prendre la forme la moins chère prévue, sans biais ; vérifié par `bench/ecs-hierarchie` (le choix n'est battu par aucune forme au-delà du bruit, DEC-130) | `none` : un multiple de deux coûts **étalonnés au démarrage sur la machine où l'on tourne** (§3.12), sans unité de machine | 0,25 à 4 | multiple du coût prévu | moteur | immédiat | — |
| `ecs.spatial.shear_tolerance` | réel | 1e-5 sur le produit scalaire des colonnes normées, à mesurer contre l'image | `none` : une tolérance numérique | 0 à 1e-2 | — | moteur | immédiat | — |
| `ecs.events.retention_steps` | entier | 2 : le pas de l'émission et le suivant (Q-7) | `none` | 1 à 16 | pas | moteur | rechargement | — |
| `reflect.descriptions` | booléen (feature `descriptions`) | vrai pour l'éditeur, les outils et les hôtes de développement ; faux pour un jeu livré, sauf choix du projet | `none` | — | — | projet | build | — |
| `ecs.rollback.window_ticks` (option `rollback`) | entier ou `auto` | `auto` = 0 pour un monde qui ne prédit pas (le monde qui fait foi : solo, serveur, autorité d'une paire ; et la piste miroir de P1, qui rejoue tout en marche liée) ; pour un monde qui prédit, ⌈`command.play.max_lead_ms` × `frame.sim.rate_hz` ÷ 1 000⌉ : 30 pas à 120 pas par seconde pour 250 ms ; un seul réglage donne l'avance permise d'une action et la profondeur de retour (`commandes.md` §9.4) ; `reasoning:` couvrir l'aller-retour le plus long qu'on corrige, d'après l'étude (`docs/references/etude-multijoueur.md`, « Coût d'une mauvaise prédiction » : 24 pas à 200 ms) ; le plus grand `auto` possible (2 000 ms à 1 000 pas par seconde) vaut 2 000, sous la borne | `none` : dérivé de deux réglages | 0 à 4 096 | pas | piste (`track`) ; projet, session | `reload(resource("rollback_ring"), reason = "shadow columns and segments are reserved for the window")` | — |
| `ecs.rollback.max_bytes` (option `rollback`) | entier | règle : 1/256 de la mémoire permise au processus, bornée entre 1 Mio et 1 Gio (64 Mio pour 16 Gio permis : huit fois l'estimation de l'étude pour 64 pas de 2 000 entités) ; **pour tout le processus**, partagée à parts égales entre les mondes qui prédisent (un processus qui en tient huit — des joueurs sans fenêtre de P9b, ou des tests — donne 8 Mio à chacun) ; quand un monde se met à prédire ou cesse de le faire, les parts sont recalculées au lot de service de chaque piste qui prédit, jamais dans un pas ; un monde dont la part baisse rend ses segments les plus anciens à son nœud de photo suivant, et son plancher monte ; au-delà de sa part, de même ; `to_measure: bench/ecs-instantane` | `derived(rollback_max_bytes, reads = ["memory.allowed_bytes"])` | 1 Mio à 4 Gio | octets | moteur (`global`) ; projet, session | immédiat | — |
| `ecs.authority.check` | choix : `off`, `remote` | `off` ; `reasoning:` un monde qui fait foi n'a rien à refuser ; P9 passe en `remote` un monde dont l'autorité est sur une autre machine (§3.17) | `none` | — | — | piste (`track`) ; session (posé par P9 ou par un test) | `reload(resource("step_graph"), reason = "authority-only systems leave or enter the graph")` | — |
| `ecs.relation.on_target_destroyed` (seconde passe, §3.18) | réglage à clé (un par type de lien, `keys = "relation_types"`), choix : `remove`, `destroy_source`, `keep_dangling` | la règle que le type déclare (`reasoning:` c'est l'auteur du type qui sait ce que veut dire la mort de la cible ; le réglage la rend changeable sans toucher au code) ; **`simulation`** : elle change le monde | `none` : une règle du jeu | — | — | piste (`track`) ; projet, scène, session | `next_boundary` | — |
| `ecs.rollback.block_copy_margin` (option `rollback`, seconde passe, §3.17.2) | réel | 1 : prendre la forme la moins chère prévue, sans biais ; vérifié par `prep-ecs-photo-grain` et `bench/ecs-instantane` (l'hybride n'est battu par aucune forme au-delà du bruit, DEC-130) | `none` : un multiple de deux coûts **étalonnés au démarrage sur la machine où l'on tourne** | 0,25 à 4 | multiple du coût prévu | moteur | immédiat | — |
| `ecs.borrow.per_task` (seconde passe, §3.9) | booléen (réglage de build : option Cargo `borrow-per-task` de `t3dd_ecs`) | faux : l'emprunt du magasin se prend une fois par nœud (T-ECS-1) ; `reasoning:` moins d'écritures partagées, ce qui compte d'autant plus que la machine a de cœurs ; la forme par tâche reste en repli ; `to_measure: prep-ecs-contention` | `none` : un choix de forme, que le banc tranche | — | — | build | build (`reason = "the borrow form is compiled into the generated system code"`) | — |

Retirés depuis la première passe : `ecs.parallel.min_rows_per_task` et
`ecs.parallel.max_tasks_per_worker` (le découpage est à l'ordonnanceur : `task.min_blocks_per_batch`,
`task.batches_per_participant`, §3.7) ; `ecs.apply.batch_budget_us` et
`ecs.log.retained_versions`, qui supposaient une cadence de 60 Hz (`ecs.log.retained_sim_ms`, de
la première écriture de la seconde passe, devient `ecs.log.retained_ticks`, en pas, comme
`frame.md` le demande) ; `ecs.spatial.min_rows_per_task`
(découpage de l'ordonnanceur aussi). Aucun réglage de ce design ne suppose plus une cadence :
le défaut d'un nouveau jeu est passé de 60 à 120 pas par seconde (DEC-116) sans qu'aucune
règle ici ne change ; ce que la règle `auto` de `ecs.log.retained_ticks` donne, lui, passe de
16 à 32 pas (même durée), avec l'effet sur `ecs.log.max_bytes` écrit dans sa ligne. Retirés à
la relecture de conformité :
`ecs.log.capacity_records` (un anneau fixe qui débordait dans un seul pas ; remplacé par des
segments par pas et `ecs.log.max_bytes`), `ecs.apply.parallel_min_moves` (l'ordonnanceur décide,
sur l'estimation du plan), `ecs.spatial.level_pass_ratio` (remplacé par un choix étalonné et
`ecs.spatial.level_pass_margin`), `ecs.archetype.warn_count` (remplacé par
`ecs.archetype.warn_tail_fraction`).

Constantes gardées en dur :

| Constante | Valeur | Raison |
|-----------|--------|--------|
| découpage d'`EntityHandle` | 32 bits d'index, 32 de génération | `core.md` (`define_handle!`) |
| largeur d'une clé de type | 16 bits (65 535 types) | format des clés dans les ensembles de bits ; locale au processus (§3.4) ; le registre refuse au-delà en nommant le module |
| largeur d'une version | 64 bits ; marque de ligne : 32 bits depuis l'époque du bloc ; rebasage à 2³² avec époque à `version − 2³¹` | format des marques (§3.6) ; c'est ce qui exclut tout rebouclage et toute passe périodique |
| lignes par bloc | une puissance de deux | le bloc et la ligne se tirent d'une ligne d'archétype par décalage et masque |
| arbre des réductions en flottants | par paires alignées sur le rang de ligne dans l'archétype, puis archétypes dans leur ordre (§3.8) | il fixe l'ordre des additions, donc le résultat au bit près ; le changer changerait le résultat de toute réduction, comme un changement de format. Il ne dépend d'aucune taille (ni bloc, ni lot), d'où l'absence de constante de paquet |
| taille d'un enregistrement du journal de structure | 16 octets : entité 8, type 2, sorte 1, réserve 1, rang du nœud 4 (la version se déduit de la base du pas) | format des segments |
| n-uplets de `RowAccess` | jusqu'à 8 éléments | borne du code généré (§6.6) ; au-delà, un regroupement (`#[derive(SystemNeeds)]`) |

La page d'index du magasin par clé n'est plus une constante : elle suit la page mémoire lue au
démarrage (§3.5).

Le repli de la règle des blocs quand le cache L1 de données n'est pas lu n'est plus une constante
non plus : c'est le réglage `ecs.chunk.unread_l1d_bytes` (amendement 25, points 4 et 11).

### Dans l'éditeur

Sans objet : P1 précède le premier éditeur (P3b, DEC-063). L'inspecteur de P3b lira la
réflexion (champs, bornes, unités, catégories) et n'appellera que les commandes ci-dessus
et `scene.*`.

## 10. Stack et dépendances

### Les trois critères de DEC-102 : notre ECS, ou une bibliothèque

**Capable.** Les besoins, chantiers à venir compris, et ce que chaque candidate offre **sans
`unsafe` de notre côté** (lu dans leur source et leur documentation aux versions citées, le
2026-11-17 ; Flecs seulement par sa page de publication).

| Besoin du moteur (et le chantier où il arrive) | `bevy_ecs` 0.20.1 | `hecs` 0.11.2 | `flecs_ecs` 0.2.2 (Flecs, C) | Le nôtre | Si cela manque : ce que coûte de le compléter |
|-----------------------------------------------|-------------------|---------------|------------------------------|----------|-----------------------------------------------|
| archétypes, colonnes contiguës par type (P1, T-CPU-1) | offert | offert | offert | offert | — |
| colonnes qui grandissent sans déplacer toutes leurs lignes (P1, D15) | absent : réallocation (`blob_array.rs`) | absent : copie de toute la colonne (`grow_exact`) | non vérifié | offert (blocs) | réécrire le stockage de la bibliothèque : autant écrire le nôtre |
| deux systèmes sur le même monde en même temps, **sur notre ordonnanceur** (P1, D2, C-4) | absent sans `unsafe` : son exécutant utilise son propre réservoir de threads ; l'accès concurrent passe par `UnsafeWorldCell` (fonctions `unsafe`) | offert, avec vérification à l'exécution (emprunts atomiques : un conflit fait paniquer, pendant le jeu) | non vérifié | offert : conflits refusés à la construction du graphe, emprunts contrôlés sans attente (forme B) ; vérifiés à la compilation si l'ordonnanceur offre une portée (forme A) | `bevy_ecs` : une crate-frontière qui envelopperait `UnsafeWorldCell` (DEC-083 : on peut faire autrement, donc refusée) |
| parcours parallèle d'une requête sur nos workers (P1, C-4) | absent : `par_iter` exige son `ComputeTaskPool` | offert (`iter_batched`) | non vérifié | offert | — |
| détection de changement par ligne et par colonne, sans passe sur tout le monde (P1, D16 ; P9) | offert par ligne et par colonne (0.20), **avec** une passe périodique de rebouclage | absent : `ChangeTracker` compare des copies et exige `&mut World` | non vérifié | offert (trois niveaux, rebasage par bloc) | `hecs` : un suivi à écrire au-dessus, qui ne verrait pas les écritures par tranche |
| changements différés dans un ordre fixé sans clé fournie, appliqués sans allocation et en parallèle (P1, PIL-8, P9) | partiel : files par système ; ordre des files de threads non fixé (`ParallelCommands`) ; application en série | partiel : `CommandBuffer` appliqué en série | non vérifié | offert | à écrire au-dessus de la bibliothèque, sans accès à ses colonnes |
| description unique pour commandes, réglages, scène, éditeur, réseau ; bornes, unités ; versions de type (P1 à P9) | `bevy_reflect` : registre rempli au démarrage, pas de versions de type ni de réplication ; `syn` 2 en plus dans l'arbre | absent | `meta` de Flecs (C) | offert (`t3dd_reflect`) | voir la table de la réflexion ci-dessous |
| modèle de données de la réplication : drapeaux, autorité, identité réseau, groupes (P9) | absent | absent | absent | offert (§3.13) | à écrire dans tous les cas |
| positions `f64` et propagation des seuls sous-arbres modifiés (P1, P6) | hiérarchie offerte ; placement en `f32` seulement | absent | hiérarchie offerte ; placement à écrire | offert | `bevy_ecs` : refaire le placement |
| ordre de parcours et d'application déterministe et indépendant de la machine ; types désignés par des noms stables hors du processus (P8b, P9) | clés par ordre d'inscription à l'exécution | clés par `TypeId` (pas stable entre compilations) | non vérifié | offert (§3.4) | — |
| WebAssembly sans threads (DEC-041, P8b) | offert | offert | à construire par une chaîne C pour le web | offert (Rust sûr) | Flecs : chaîne de compilation C pour WebAssembly |
| un module éteint ne coûte rien ; types déclarés par module (DEC-101) | à construire au-dessus | à construire | à construire | offert (§3.2) | — |
| pas de C à compiler, pas de script de build (DEC-094, D14) | offert | offert | absent (C par `cc`) | offert | — |
| stabilité de l'interface (réversibilité, ci-dessous) | chaque version 0.x a son guide de migration (0.20 publiée le 2026-10-08 ; https://bevy.org/learn/migration-guides/0-19-to-0-20/) | stable, petite | 0.2.2, dernière publication le 2025-11-17 | à nous | — |

**Lecture.** `hecs` couvre le parallélisme sur nos workers, avec une vérification à
l'exécution au lieu de la compilation ; il lui manque les blocs, la détection de changement,
l'ordre fixé des changements différés, la réflexion et la réplication : ce qui manque est
l'essentiel de ce design, et ne s'écrit pas au-dessus de lui sans accéder à ses colonnes.
`bevy_ecs` couvre le plus, mais ses deux formes de parallélisme passent par ses propres
threads ou par `unsafe` chez nous. Flecs est le plus riche, mais c'est une bibliothèque C,
lue ici seulement par sa page de publication.
**Aucune ne gagne sur la capacité** : la règle de DEC-102 retient la nôtre, sous réserve de
la vitesse.

**Rapide.** Notre forme de stockage (le témoin T1, en Rust sûr, écrit dans le banc) face à
`bevy_ecs` et `hecs` : **mesuré** (Q-ECS1, `bench/resultats/P1/prep-ecs.json`, commit `4979a19`,
machine pas au repos ; table complète au §12). **T1 est plus lent que `hecs` au-delà du bruit
sur 10 des 22 lignes courantes, et plus rapide sur aucune** : le parcours d'un archétype (A1) aux
quatre tailles (1,10, 1,16, 1,42 et 1,64 fois), celui de 64 archétypes (A2) à 4 000 000 (1,78
fois), la lecture par handle (A3) à 100 000, 1 000 000 et 4 000 000 d'entités (1,85, 2,37 et 2,30
fois), et le parcours de A7 sur un thread à 1 000 000 et 4 000 000 (1,31 et 1,65 fois) ; les 12
autres lignes sont dans le bruit. Sous l'ancienne lecture à 10 % près (avant DEC-130), 6 de ces
lignes comptaient. Sur les changements de structure, l'ajout et le retrait (A4) sont dans le bruit
face aux bibliothèques aux quatre tailles ; la création et la destruction (A5) sont 1,7 à 3,3 fois
plus lentes que les meilleures, au-delà du bruit sur 2 des 8 lignes. Ce que
le banc dit de la cause, sans le prouver : un simple `Vec` par type (T0) parcourt aussi vite que
`hecs` à 4 000 000 (0,503 contre 0,490 ns par entité), donc l'écart des parcours tient aux blocs
du témoin ; la lecture par handle du témoin fait plus d'accès dépendants que la vue préparée de
`hecs` ; et ses créations et destructions ne suivent pas le design (une par une, blocs vidés rendus
tout de suite, §12).

- **Décidé (DEC-114, lu avec DEC-130)** : DEC-114 retenait notre stockage à 10 % près de la
  meilleure sur chaque opération chaude ; **DEC-130 retire ce seuil** : une bibliothèque plus
  rapide au-delà du bruit (DEC-103) sur une opération courante (parcours, lecture par handle,
  parcours parallèle), quelle que soit la taille du gain, fait prendre **le seul stockage** à
  cette bibliothèque (ci-dessous), **sauf si une combinaison garde les gains des deux** (notre
  stockage reprenant l'idée qui gagne chez elle, ou la bibliothèque sous nos couches qui gagnent).
  Aucun `unsafe` chez nous pour combler l'écart (DEC-086). **C'est le cas mesuré** : la candidate
  admissible est `hecs` (ci-dessous). **Décidé ensuite (DEC-128, question 6 (a))** : un tour
  d'optimisation du témoin — qui reprend justement les idées de `hecs`, une combinaison — et une
  seconde mesure d'abord ; si `hecs` reste plus rapide au-delà du bruit sur une opération
  courante, sans combinaison qui garde les deux gains, le stockage est pris à `hecs` sans revenir
  au mainteneur ; sinon le nôtre reste `[à mesurer : second tour de prep-ecs, Q-ECS1, DEC-128, DEC-130]`.
  **À trancher par la mesure (TM-E1, §13)** : *défaut pris en attendant* : **notre stockage**, codé
  par L3 ; *banc* : le second tour de `prep-ecs` (fusionné, `cf32d12`, dans la série de nuit) ;
  *règle* : DEC-128 lue avec DEC-130, ci-dessus. Le premier tour penchait vers `hecs` (dix lignes au-delà
  du bruit) : la bascule est donc possible, et la porte interne décrite plus bas borne ce qu'elle
  toucherait.
- **Lectures de l'architecte, confirmées par le mainteneur (DEC-128), relues avec DEC-130** :
  (a) les changements de structure **n'ont plus de seuil de 25 %** : un gain lisible de la
  bibliothèque sur une création, une destruction, un ajout ou un retrait se traite d'abord par
  combinaison (reprendre son idée dans notre application des changements, ou appliquer nos
  changements par ses `insert` et `remove`), puisque DEC-130 fait trancher le stockage par les
  opérations courantes ; (c) avant la bascule, le témoin est optimisé et remesuré une fois. La
  règle de choix de la candidate (lecture (c) aussi) et le cas où aucune ne fait mieux (lecture
  (b)) sont ci-dessous.

**Si le seul stockage bascule (DEC-114).** Ce qui change de main, c'est le rangement des
données : archétypes, colonnes, place d'une entité, déplacement d'une ligne d'un archétype à
un autre. L'interface, les noms, la détection de changement, les changements différés et leur
ordre, les systèmes et leurs accès, la réflexion, les identités, les empreintes, la hiérarchie,
la réplication et les commandes restent les nôtres, écrits au-dessus de nos types.

| Candidate pour le seul stockage | Ce qu'elle offre ici | Ce qui la borne |
|---------------------------------|----------------------|-----------------|
| `hecs` 0.11.2 (MIT OR Apache-2.0, chaîne déjà contrôlée pour le banc) | archétypes et colonnes contiguës ; accès concurrent par `&World` avec emprunts vérifiés à l'exécution, sans `unsafe` chez nous ; parcours par paquets (`iter_batched`) sur nos workers | pas de blocs : une colonne qui grandit est recopiée entière (`grow_exact`), donc D15 n'est tenu que par une capacité réservée au chargement ; marques de changement tenues par nous dans des colonnes parallèles, rangées comme les siennes ; ordre des changements différés gardé par nos voies (§3.8), appliqué par ses insertions et retraits |
| le stockage de `bevy_ecs` 0.20.1 | colonnes et tables les plus complètes ; marques par ligne et par colonne | son accès concurrent sur nos workers passe par `UnsafeWorldCell`, donc par `unsafe` chez nous (table ci-dessus) : **non admissible** tant que cela tient ; par sa seule interface sûre, les systèmes d'un monde tourneraient l'un après l'autre (C-4 perdu) |
| `shipyard` 0.11.5 | stockage par type, emprunts vérifiés | ensembles épars, pas de parcours linéaire en mémoire (EX-5, §11) : **écartée** |

**Lecture de l'architecte, confirmée par DEC-128** (c) : la bascule prend la candidate
admissible la plus rapide sur l'opération en cause, d'après `prep-ecs` ; lue avec DEC-130, elle
ne doit être plus lente que notre témoin **au-delà du bruit** sur aucune autre opération courante
(le « plus de 10 % » de la lecture d'origine disparaît) ; si elle l'est, on cherche d'abord la
combinaison qui garde les deux gains. **Appliquée à la mesure** : `hecs` est la plus rapide des
bibliothèques sur chacune des dix lignes où T1 est derrière au-delà du bruit, dans
la forme de la bascule (`&World` partagé : `rows-shared`, `view-shared`, `iter-batched-pool`) ou
sur `&mut World` (`rows`, `view`) ; dans sa seule forme partagée, ses médianes gardent l'avance sur
chacune, mais pas toujours hors du bruit (A1 à 4 000 000 : 0,518 ns par entité en tranches
partagées, EIQ 0,311, et 0,573 par lignes partagées, EIQ 0,296, contre 0,805 pour T1, **dans le
bruit** ; A3 à 1 000 000 : 4,49 contre 10,26, au-delà) ; sur les autres lignes chaudes, sa forme
partagée est au plus 5 % plus lente que T1 (A2 à 10 000 : 0,516 contre 0,492 ; A2 à 100 000 :
3 %), **jamais au-delà du bruit** : aucune combinaison n'est à chercher sur ces chiffres. La
conclusion ne change pas : c'est elle que prendrait la bascule, et DEC-128 la nomme. **Lecture de l'architecte, confirmée par DEC-128** (b) : si aucune
candidate admissible ne fait mieux que notre témoin optimisé, notre stockage reste ; l'écart est
publié au rapport de P1 et remesuré à chaque chantier. Mesuré : `hecs` fait mieux que le témoin
tel qu'il est ; (b) ne se lira qu'après le second tour.
Depuis DEC-223, ce design est validé **avant** le second tour : une bascule, si la mesure la
demande, est un **amendement après validation** (§10, §12, §14 et la table des réglages :
`ecs.chunk.*` ne réglerait plus que les blocs logiques et nos marques), limité aux modules nommés
ci-dessous. En pratique, L3 ne part qu'après L1, `core-L3`, `core-L5` et `core-L0b` : si la série de
nuit a tourné d'ici là, L3 code le stockage que le second tour a tranché, et l'amendement précède le
code.

**Réversible.** Le jeu et les autres crates du moteur ne voient que nos types : `World`,
`EntityHandle`, `Query`, `TrackedMut`, `DeferredWriter`, `SystemDecl`, la réflexion. Dans
`t3dd_ecs`, **tout le code hors de `src/storage/**` est écrit contre la porte interne décrite
ci-dessous**, dont aucune signature ne nomme un type d'une bibliothèque : la table des entités, le
graphe des archétypes, les marques et les versions (`change`), les requêtes (`query`), les
changements différés (`deferred`), les systèmes et leurs emprunts (`stage`), le placement
(`spatial`) et le code que génère `t3dd_ecs_macros`. **Changer le stockage (le nôtre, ou `hecs`
dessous si DEC-114 et DEC-128 l'imposent) ne touche que `src/storage/**`** et ses tests ; ni le code
des systèmes, ni les formats (les clés de type et les empreintes ne dépendent pas du stockage), ni
les autres crates. Ce qui le contrôle : `public_api_names_no_storage_type` (aucune signature
publique de `t3dd_ecs` ne nomme un type du rangement) ; la visibilité de Rust pour la porte (les
types du rangement sont privés à `src/storage/**`, seule la porte est `pub(crate)`) ; et les tests
d'invariance et d'empreinte (§12), qui passent à l'identique avant et après le changement.

**La porte interne du stockage, pour que le code parte avant le second tour (DEC-223).** L3 écrit
notre stockage derrière elle ; la relecture de chaque lot de L3 à L8 vérifie que rien ne la
contourne.

**De quel côté vit chaque chose.**

| Au-dessus de la porte : à nous, quel que soit le rangement | Sous la porte : `src/storage/**`, seul à changer |
|-------------------------------------------------------------|-------------------------------------------------|
| la **table des entités** (`src/entity/**`) : handle → génération, `ArchetypeId`, `Row` ; entités en attente, réserve en bloc. Elle est la seule vérité de la place d'une entité pour le reste de la crate | la mémoire des colonnes de chaque couple (archétype, type dense), rangée en blocs chez nous ; les blocs de réserve ; ce qui se rend à `trim` |
| le **graphe des archétypes et ses arêtes** (`src/registry/**`) : signature (l'ensemble des types denses) → `ArchetypeId`, arête « ajouter ou retirer tel type » → archétype d'arrivée, tous créés hors d'un pas | les compteurs d'emprunt des magasins et des blocs (forme B, `atomic_refcell`) |
| les clés de type, les magasins par clé, les commutateurs, les liens (hors archétype, §3.18), les marques et les versions (`src/change/**`), l'ordre des changements différés (`src/deferred/**`) | **sous `hecs`** : son monde, ses entités et ses archétypes, **privés et doublés par les nôtres** : une table privée `ArchetypeId` → son archétype (un pour un, puisque les deux suivent le même ensemble de types denses) et une colonne privée de ses `Entity` par ligne, qui sert à ses insertions et retraits. Coût : 8 octets par entité et une seconde tenue des lignes, comptés par A8 au second tour |

**Les opérations de la porte** (esquisses `pub(crate)` ; `ArchetypeId`, `Row`, `BlockIndex`,
`TypeKey`, `RowMove`, `MoveLog`, `AccessConflict` et les vues sont nos types). Les opérations
génériques en `T` sont appelées par les pointeurs de fonction par type que le registre crée à
l'inscription (`src/registry/**`) ; aucune n'expose de mémoire du rangement autrement que par des
tranches.

```text
create_archetype(&mut self, ArchetypeId, &[TypeKey])          // hors d'un pas
rows(&self, ArchetypeId) -> u32
column_runs<T>(&self, ArchetypeId) -> ColumnRuns<'_, T>        // suite de &[T], une par bloc logique
borrow_store(&self, TypeKey, Mode) -> Result<StoreGuard<'_>, AccessConflict>
borrow_block<T>(&self, ArchetypeId, BlockIndex, Mode) -> Result<BlockView<'_, T>, AccessConflict>
push<T>(&mut self, ArchetypeId, T) -> Row
move_row(&mut self, ArchetypeId, Row, ArchetypeId, &mut MoveLog) -> Row   // vers l'archétype d'arrivée
swap_remove(&mut self, ArchetypeId, Row, &mut MoveLog)
reserve(&mut self, ArchetypeId, rows: u32)
trim(&mut self, spare_blocks_per_column: u32)
resident_bytes(&self) -> u64
```

`MoveLog` reçoit chaque ligne déplacée (de, vers) ; la table des entités, les marques et le plan
d'application le relisent, si bien qu'aucun d'eux ne suppose la façon dont le rangement déplace
ses lignes.

**Le bloc est logique.** Le bloc qui porte les marques (L4), qui découpe le travail des tâches
(`BlockOutput`, plages de l'ordonnanceur) et qui fait la clé des changements différés (L5) est une
**plage de lignes** dont la taille vient de la règle `ecs.chunk.*`. Notre rangement aligne ses
allocations sur elle (un bloc logique, un bloc alloué) ; `hecs` aurait une colonne contiguë, coupée
en blocs logiques de la même taille. Les marques, l'invariance au découpage et les tests de L4 à L7
ne dépendent donc pas du rangement.

**Ce qui changerait sous `hecs`, sans changer aucune signature :**
- `move_row` et `swap_remove` passent par ses insertions et retraits sur l'`Entity` privée de la
  ligne ; `MoveLog` est rempli en relisant l'`Entity` posée à la place libérée ;
- une colonne qui grandit est recopiée entière : D15 n'est tenu que par `reserve` au chargement ;
- **`borrow_block` en écriture perd sa granularité** : `hecs` ne connaît que des emprunts par colonne
  entière, et nos tâches sont `'static` (§3.9) ; sans `unsafe`, deux tâches ne peuvent pas écrire
  deux blocs d'une même colonne en même temps. Sous `hecs`, `borrow_block` rend donc
  `AccessConflict` à une seconde écrivaine de la même colonne, et le plan d'un nœud donne une colonne
  écrite à une seule tâche à la fois. **La règle de TM-E1 compare `hecs` dans cette forme**, celle
  qu'aurait la bascule ; si le second tour ne la mesure pas ainsi, la perte de parallélisme des
  écritures s'ajoute à la décision, par amendement.

Une bascule touche donc `src/storage/**` (L3) seul, et ses tests de croissance des colonnes, qui
deviennent ceux de la capacité réservée. Test à L3, écrit dès maintenant sur notre rangement :
`public_api_names_no_storage_type`.

### Les trois critères pour la réflexion

| Besoin (et le chantier) | `bevy_reflect` 0.20.1 | `facet` 0.46.5 | `serde` + `schemars` | La nôtre |
|-------------------------|-----------------------|----------------|----------------------|----------|
| descripteurs statiques, aucune inscription au démarrage (P1, D5) | absent : registre de types rempli au démarrage (ou inscription automatique, par l'éditeur de liens) | offert (constante par type) | sans objet (pas de descripteur) | offert |
| documentation, bornes, unités, motifs des champs (P1 : commandes, réglages) | documentation (option) et attributs personnalisés | documentation et attributs | `schemars` : schéma JSON seulement | offert, au niveau « exécution » sauf les textes |
| lecture et écriture par chemin (P3b inspecteur) | offert | offert (« peek », « poke ») | absent | offert |
| sérialisation vers nos formats (P1 scène, P4) | offert par `serde` | offert, beaucoup de formats | offert | par visiteur ; nos formats écrits chez nous (scène : `scene.md`) |
| versions de type, alias, empreinte de forme (P1 scène) | absent | absent | absent | offert |
| drapeaux de réplication, réglage de quantification (P9) | attributs libres possibles, non lus par rien | idem | absent | offert |
| genres « référence d'entité », « position du monde » pour remapper et vérifier les repères (P1, P6) | absent | absent | absent | offert |
| aucun `unsafe` chez nous | offert | offert | offert | offert, et aucun chez elle : accès par `match` généré |
| coût de compilation (D14, C-1), mesuré (Q-ECS8 : 200 types, profil dev, incrémental par type ; machine chargée) | 58,0 ms ; `syn` 2 en plus de `syn` 3, et `unsynn` ; 39 crates | 12,2 ms ; `unsynn`, aucun `syn` ; 16 crates | `serde` : 11,1 ms ; `syn` 3 ; 8 crates | linéaire ; budget = `serde`, en rapport dans le même lancement (§6.6) |
| stabilité (réversibilité) | suit les versions du moteur Bevy | 0.x, version candidate 0.50 en cours | stable | à nous |

**Lecture.** Aucune ne porte les versions de type, la réplication, ni les genres dont la scène
et le monde ont besoin ; `facet` est la plus proche par ses descripteurs constants, mais
change souvent et accède aux valeurs par pointeurs effacés. **Retenue : la nôtre.** Mesure :
le coût de compilation des trois, qui fixe le budget de la nôtre (Q-ECS8, §6.6 et §12) : celui de
`serde`, 11,1 ms par type en incrémental. Réversible : les descripteurs sont nos types ; aucune autre
crate ne dépend d'une bibliothèque de réflexion.

### Les trois critères pour l'analyse des macros

`syn` 3.0.10 est **déjà** dans l'arbre de compilation du moteur par `serde_derive` 1.0.229,
`rkyv_derive` 0.8.18 et `clap_derive` 4.6.8 (dépendances lues sur le registre le
2026-11-17) : il couvre tout (attributs, génériques, diagnostics situés), et son coût à froid
est déjà payé. `unsynn` 0.3.0 et `venial` 0.6.1, plus légers, ajouteraient une seconde
bibliothèque d'analyse au lieu d'en retirer une. **Retenu : `syn` 3**, options minimales
(ci-dessous). Réversible : l'analyse vit dans les deux crates de macros, rien d'autre ne la voit.

### Licences, sur toute la chaîne

Résolu le 2026-11-17 dans un projet d'essai hors du dépôt (toolchain 1.99.1), contrôlé par
`cargo-deny` 0.21.0 avec le `deny.toml` du dépôt (`--all-features`) : **licenses ok**.

| Dépendance | Version | Options activées | Licence | Licences tirées par sa chaîne | Verdict |
|------------|---------|------------------|---------|-------------------------------|---------|
| `syn` (macros seulement) | 3.0.10 | `default-features = false`, `derive`, `full` (nécessaire pour que `#[system]` analyse une fonction entière, `ItemFn`), `parsing`, `printing`, `proc-macro`, `clone-impls` ; `full` n'active aucune dépendance de plus (page des options de `syn` 3.0.10, https://docs.rs/crate/syn/latest/features, lue le 2026-11-17), la chaîne de licences est donc inchangée | MIT OR Apache-2.0 | `proc-macro2` 1.0.107 (MIT OR Apache-2.0), `quote` 1.0.47 (idem), `unicode-ident` 1.0.27 ((MIT OR Apache-2.0) AND Unicode-3.0) : liste blanche | admise |
| `quote` | 1.0.47 | défaut | MIT OR Apache-2.0 | `proc-macro2` | admise |
| `proc-macro2` | 1.0.107 | défaut | MIT OR Apache-2.0 | `unicode-ident` | admise |
| `atomic_refcell` (`t3dd_ecs`, forme B) | 0.1.14 | défaut | Apache-2.0 OR MIT | aucune | admise ; proposée par `ordonnanceur.md`, qui la pèse sur les trois critères de DEC-102 (son §10) |
| `hecs` (`t3dd_ecs`, `src/storage/**` seulement, **si la bascule de DEC-114 a lieu**, question 6) | 0.11.2 | `default-features = false`, `std` | MIT OR Apache-2.0 | `hashbrown` 0.17.1 (MIT OR Apache-2.0), `foldhash` 0.2.0 (Zlib), `spin` 0.12.3 (MIT), lus dans le `Cargo.lock` du banc et leurs manifestes ; chaîne contrôlée avec ces options par le banc `prep-ecs` (`cargo-deny` 0.21.0, `deny.toml` du dépôt, `--all-features`, 2026-11-18) : `bans ok, licenses ok, sources ok` | admise ; `unsafe` interne (237 occurrences dans son source, §10, « Frontières non Rust ») : bibliothèque éprouvée, aucun `unsafe` chez nous |
| `serde` (`t3dd_reflect`, feature `serde`, sans dérivation) | 1.0.229 | `default-features = false`, `std` | MIT OR Apache-2.0 | `serde_core` 1.0.229 (idem) | admise ; déjà dans la stack (`04-stack-imposee.md`) |

Ces dépendances, résolues ensemble le 2026-11-17 (`syn`, `quote`, `proc-macro2`, `serde` sans
dérivation, `atomic_refcell`) : **licenses ok**. `t3dd_reflect` n'a qu'une dépendance tierce,
optionnelle (`serde`) ; `t3dd_ecs` n'en a qu'une, `atomic_refcell` (forme B du §3.9), et deux si la bascule de DEC-114 a lieu (`hecs`, ligne ci-dessus) : tout le reste vient du socle (`core.md`) et de la bibliothèque standard. Les candidates du banc
(`bevy_ecs` 0.20.1 avec `std` et `multi_threaded`, `hecs` 0.11.2, `glam` 0.34) ont été résolues
ensemble et contrôlées de même : licenses ok ; elles n'entrent que dans le projet du banc,
exclu du workspace.

Aucun écart à la stack imposée.

### Frontières non Rust

**Aucune crate-frontière demandée par ce design.**

Le stockage des composants est l'endroit où un ECS écrit d'ordinaire du `unsafe` (colonnes
sans type, mémoire non initialisée, emprunts concurrents de colonnes d'une même table). Le
dossier de DEC-083 est fait, pour montrer qu'on peut s'en passer :

1. **Recherche sur le web**, le 2026-11-17 : des ECS sans `unsafe` publiés (recherche « Rust
   ECS forbid unsafe archetype ») — `secs` 0.1.0 (https://github.com/wick3dr0se/secs, source lu :
   ensembles épars, `RefCell`, un seul thread), `stecs`, `safe_ecs`, `toucan_ecs` (essais
   sans parallélisme documenté) ; les fonctions du langage qui retirent le besoin d'`unsafe`
   (https://blog.rust-lang.org/2025/04/03/Rust-1.86.0/ : conversion d'un objet de trait vers
   `dyn Any`, `get_disjoint_mut` sur les tranches) ; ce que font les bibliothèques établies
   (source de `bevy_ecs` 0.20.1 : 2 604 occurrences du mot `unsafe` ; `hecs` 0.11.2 : 237,
   dont `unsafe impl Sync for World`).
2. **Pourquoi aucune n'est reprise, et pourquoi le Rust sûr suffit** : les ECS sûrs trouvés
   renoncent au parallélisme ; les établis le paient en `unsafe` chez eux, ce qui est admis
   pour une bibliothèque éprouvée, mais leurs capacités ne couvrent pas les besoins (table
   ci-dessus). Le magasin par type (§3.5), avec des emprunts sans attente (forme B) ou un
   partage statique par étape (forme A, §3.9), rend le parallélisme exprimable sans `unsafe`
   chez nous.
3. **Quatre essais compilés**, hors du dépôt, le 2026-11-17 : toolchain 1.99.1, édition 2024,
   `unsafe_code = "forbid"` ; essai A sans dépendance, essai B avec `atomic_refcell` 0.1.14,
   essai C sans dépendance (paramètres de système), essai D avec `serde` et `serde_json`
   (formats pilotés par la réflexion). Résultats :

| Essai | Résultat |
|-------|----------|
| magasins par type rangés derrière `Box<dyn ErasedStore>` (`Any` en super-trait), retrouvés par conversion vers `dyn Any` puis vers le type concret | **compile et tourne** |
| partage du monde pour une étape : un magasin écrit donné en `&mut` à son seul écrivain, un magasin lu donné en `&` à deux lecteurs ; les deux systèmes tournent en même temps (`std::thread::scope`) | **compile et tourne** ; deux écrivains d'un même magasin sont refusés par le partage (erreur rendue) |
| dans un système, blocs d'une colonne écrite (`&mut`) appariés aux blocs d'une colonne lue (`&`), répartis sur plusieurs threads | **compile et tourne** |
| déplacer une ligne d'une colonne à une autre du même magasin (`get_disjoint_mut`) ; retrait par échange à travers les blocs | **compile et tourne** ; les colonnes restent denses |
| marquage par ligne seulement sur écriture réelle (`TrackedMut<T>` et `Cell<bool>` par bloc) ; rebasage d'un bloc qui ne perd aucun changement | **compile et tourne** |
| application de changements différés dans l'ordre du rang de bloc, indépendant de l'ordre des threads ; tampons qui gardent leur capacité | **compile et tourne** |
| réflexion : écriture d'un champ par son nom, bornes vérifiées, type faux refusé, par `match` généré et conversion vers `dyn Any` | **compile et tourne** |
| réservation d'entités depuis 8 threads par une opération atomique : 8 000 handles distincts | **compile et tourne** — forme retirée à la seconde passe : l'ordre des réservations suivait celui des threads (§3.3) |
| découper le monde pour deux étapes en même temps | **refusé** (E0499) |
| garder une colonne obtenue d'une étape au-delà de la vie du monde | **refusé** (E0597) |
| une tâche qui garde son bloc au-delà de la portée | **refusé** (E0597) |
| code machine de la boucle `p += v * dt` sur les tranches d'un bloc (`--release`, `apple-m1`) | **vectorisée** (`fmul.4s`, `fadd.4s`, chargements `ldp q`), **aucun contrôle de bornes** ni appel de panique dans la boucle |
| **essai B** : le même stockage partagé par une seule possession partagée ; quatre workers **persistants** qui ne reçoivent que des tâches `'static` ; chaque tâche prend les magasins en partagé et ses blocs en exclusif (écrits) ou en partagé (lus) par `atomic_refcell`, conversion vers le type concret par `AtomicRef::filter_map` | **compile et tourne** ; résultat juste sur les 16 blocs |
| essai B : un bloc déjà emprunté en exclusif ; un changement de structure pendant qu'un magasin est lu | **refusés à l'exécution, sans attente** (erreur rendue) |
| essai B : changement de structure à la frontière, magasin pris en exclusif, blocs atteints par `get_mut` (sans opération atomique) | **compile et tourne** |
| **essai C** : paramètres de système en vrais types ; accès rassemblés par les traits `RowAccess` et `SystemNeed` (n-uplets jusqu'à 4 dans l'essai) ; un alias de type et une fonction auxiliaire qui reçoit une requête | **compile et tourne** ; les accès sont ceux attendus, dans l'ordre |
| essai C : un paramètre qui n'en est pas un (`u32`), un type qui n'est pas un composant | **refusés** (E0277) ; le premier avec le message et la note écrits par `#[diagnostic::on_unimplemented]` ; le second par le trait `Component` (le message propre à `Component` est à ajouter : constaté) |
| **essai D** : `Serialize` et `DeserializeSeed` écrits une fois pour une valeur réfléchie, sans dérivation `serde` ; aller-retour par `serde_json` | **compile et tourne** ; aller-retour exact ; valeur hors bornes et champ inconnu refusés avec le nom du champ |

Ce que le Rust sûr **coûte**, dit franchement : (a) une conversion de type vérifiée par
magasin et par exécution de système (pas par ligne) ; (b) un accès de plus pour une lecture
par handle (la table archétype → colonne du magasin) ; (c) un appel de méthode par magasin
pour déplacer une entité, au lieu d'une copie d'octets par colonne dans une même table —
regroupé par lot au point d'application ; (d) aucune mémoire non initialisée : une colonne ne
contient que des lignes vivantes, ce qui ne coûte rien ici ; (e) dans la forme retenue (B),
deux opérations atomiques par magasin et par tâche, et deux par bloc et par colonne touchés,
et un monde partagé par une possession partagée — le prix de tâches `'static` sur des
workers persistants ; dans la forme A, aucune, mais il faudrait une portée que l'ordonnanceur
n'offre pas ; (f) un conflit d'accès se règle par le graphe avant l'étape, ce qui est de
toute façon la règle (`07-conventions-rust.md`, « Concurrence ») ; le contrôle à l'exécution
n'est qu'un filet. La mesure (Q-ECS1, Q-ECS10, §12) dit ce qui pèse : (e), les emprunts de la
forme B, ne se distinguent pas du bruit (1,025 fois le témoin sans cellules, à 64 Kio) ; (b), la
lecture par handle, pèse (2,37 fois `hecs` à 1 000 000 d'entités) ; (c), le déplacement par
magasin, ne pèse pas sur l'ajout et le retrait (A4 dans le bruit face aux bibliothèques) mais la
création et la destruction du témoin sont lentes ; et le parcours de très grands archétypes pèse
aussi, par les blocs. L'issue est celle de DEC-114 : le seul stockage pris à une bibliothèque
éprouvée, enfermée derrière nos types (ci-dessus, « Rapide »), après le tour d'optimisation si la
question 6 l'a décidé (DEC-128) ; jamais un `unsafe` glissé dans `t3dd_ecs`.

Bibliothèques tierces à `unsafe` interne : à l'exécution, `atomic_refcell` 0.1.14 (15
occurrences du mot `unsafe` dans son source, une cellule à emprunt dynamique dont le compteur
est atomique ; dépôt de Mozilla, 16,7 millions de téléchargements selon `ordonnanceur.md` §10) :
c'est elle qui offre l'interface sûre de la forme B ; sans elle, il faudrait la forme A et une
portée. À l'exécution aussi, **sous l'option `serde` de `t3dd_reflect` seulement** (les
adaptateurs JSON de `t3dd_command`) : `serde` 1.0.229 et `serde_core`, dont le code de
désérialisation contient de l'`unsafe` interne ; ils tournent sur le thread du point d'entrée,
jamais dans une frame ; c'est la bibliothèque de sérialisation de référence de l'écosystème, et
`serde_json` la tire de toute façon. À la compilation seulement : `syn`, `quote` et
`proc-macro2` ne tournent qu'à la compilation ; ce sont les bibliothèques d'analyse de macros
les plus utilisées de l'écosystème (`syn` : plus de 900 millions de téléchargements sur les 90
derniers jours selon le registre, lu le 2026-11-17).

## 11. Alternatives rejetées

| Alternative | Pourquoi elle était envisageable | Pourquoi elle est rejetée |
|-------------|----------------------------------|---------------------------|
| `bevy_ecs` comme stockage, derrière nos types | la plus complète des bibliothèques Rust ; marques par ligne et par colonne | son parallélisme passe par ses propres threads ou par `UnsafeWorldCell` chez nous ; colonnes réallouées ; passe périodique de rebouclage ; interface qui change à chaque version 0.x ; implémentations sur n-uplets coûteuses à compiler (§10) ; même pour le seul stockage (DEC-114), son accès concurrent demanderait `unsafe` chez nous |
| `hecs` comme stockage | petit, stable, requêtes concurrentes sur `&World` | conflits détectés à l'exécution (panique en jeu) ; pas de blocs, pas de détection de changement, pas d'ordre fixé des changements différés ; ce qui manque est le cœur de ce design (§10). **Rejetée comme ECS entier.** Pour le seul stockage, elle n'est plus rejetée : la mesure (Q-ECS1) met notre témoin hors du seuil de DEC-114, et `hecs` est la candidate que prend la bascule, si notre témoin reste hors du seuil après le tour d'optimisation et la seconde mesure décidés par le mainteneur (question 6, DEC-128 ; §10, §13) |
| Flecs par sa liaison Rust | le plus riche (relations, stockage épars, enfants ordonnés) | bibliothèque C (script de build, chaîne C pour WebAssembly), liaison Rust jeune (0.2.2, dernière publication en 2025) ; écart à « tout en Rust » sans chiffre qui le justifie |
| Tables par archétype (une table, toutes ses colonnes) écrites chez nous | la forme la plus répandue ; un accès de moins par handle | deux systèmes qui écrivent deux colonnes d'une même table demandent des emprunts dynamiques par colonne : `unsafe` ou verrou (§3.5) |
| Emprunts dynamiques par colonne avec verrous de la bibliothèque standard (`RwLock` par colonne) | Rust sûr, forme connue | un verrou par colonne et par système sur le chemin d'une frame (interdit, `07-conventions-rust.md`) ; conflit découvert pendant le jeu au lieu de la construction du graphe |
| Ensembles épars seulement (pas d'archétypes) | ajouts et retraits en O(1) | parcours d'une requête à plusieurs types par recherche dans chaque ensemble : pas linéaire en mémoire (EX-5) ; gardés comme option par composant (§3.5) |
| `shipyard` 0.11.5 (2026-07-10, MIT OR Apache-2.0 : https://docs.rs/crate/shipyard/latest), la bibliothèque publiée la plus proche de la forme retenue : stockage par type de composant, emprunts vérifiés à l'exécution, « workloads » parallèles (option `parallel`) | un stockage par type et un ordonnancement de systèmes déjà écrits | ses magasins sont des **ensembles épars** (la structure d'EnTT) et non des blocs d'archétypes : une requête à plusieurs types parcourt un ensemble et cherche dans les autres (ou demande des groupes déclarés d'avance), pas un parcours linéaire en mémoire (EX-5) ; son parallélisme passe par son propre ordonnanceur de « workloads », pas par celui de `ordonnanceur.md` ; et elle n'a ni versions de type, ni ordre fixé des changements différés indépendant de la machine, ni réflexion unique. Écartée sur le premier critère de DEC-102 (ce qu'elle sait faire), sans banc : l'écart de forme (ensembles épars contre blocs d'archétypes) se lit dans sa documentation |
| Marques de changement par bloc seulement, posées à toute prise en écriture | une écriture par bloc | la réplication et la scène ont besoin de la ligne : les types répliqués, spatiaux et `authored` la gardent d'office (§3.6) ; une lecture qui ne change rien ne doit rien marquer (§8, Unity). Le suivi par bloc **sans** cette dernière règle — marque posée seulement si une ligne change — est, lui, le défaut des autres types depuis Q-ECS3 |
| Marques de ligne pour tout type, par défaut (`ecs.change.default_tracking = rows`, le défaut des passes précédentes) | chaque lecteur aval voit la ligne, sans rien déclarer | mesuré (Q-ECS3, partie 2) : l'écriture ligne par ligne coûte 3,11 fois l'écriture sans marques à 10 % de lignes changées, au-delà du bruit, et la tranche suivie 1,20 à 1,25 fois ; la condition de la question 3 du mainteneur (sous 10 %) n'est pas tenue. Retenu : marques de bloc par défaut, marques de ligne d'office sur les types répliqués, spatiaux et `authored`, et sur déclaration (§3.6) |
| Positions `f64` en trois colonnes séparées (disposition « champs séparés ») | une boucle par coordonnée, vectorisée en entier | mesuré (Q-ECS7) : à 1 048 576 positions, 1,10, 1,16 et 0,98 fois la colonne unique sur les trois boucles, tout dans le bruit ; à 65 536, 1,31 fois sur la distance, au-delà du bruit. **Écartée pour l'instant, à remesurer** (DEC-130 : le seuil de 1,3 fois de la demande disparaît ; si chaque disposition gagne sur une boucle, la dérivation offrira les deux, §3.5) |
| Somme par paires écrite par moitiés récursives | l'écriture directe de l'arbre | mesuré (Q-ECS11) : 5,0 ns par ligne, 5,4 à 5,6 fois la somme en suite, quand l'écriture niveau par niveau, au même résultat au bit près, en coûte 0,13 à 0,15 fois |
| Blocs distribués un à un aux workers (tourniquet) | voisins du cache répartis | mesuré (Q-ECS6) : 0,87 à 1,15 fois les plages contiguës, dans le bruit partout ; les plages contiguës de `ordonnanceur.md` restent, option en place (DEC-130 : l'entrelacement serait pris dès qu'il gagne au-delà du bruit, sans le seuil de 5 % de la demande) |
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
| `serde` comme seule description | universel | pas de documentation, de bornes ni d'unités des champs ; il faudrait une seconde dérivation (`schemars`) pour les schémas : deux sources (`commandes.md` §3.3.1) |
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

| Critère | Comment il est mesuré | Banc ou test | Seuil |
|---------|-----------------------|--------------|-------|
| `C-2` | `p1-simulation` en régime établi, avec à chaque pas : créations, destructions, ajouts et retraits de composants, commutateurs, événements, propagation, parcours parallèles ; fenêtre ouverte du début à la fin de la frame (allocateur de comptage de `core.md`) ; par tâche (sonde par thread de `core.md`) | `bench/alloc-frame` (test bloquant) | 0 allocation |
| `C-10` (part du monde) | à partir de P3, sur la scène `cmp-1` (« scène dense en objets dynamiques ») : temps CPU par image de la simulation et de la publication, face au moteur de référence sur la même machine ; en P1, rien à comparer (pas d'image) | `bench/cmp-1` (P3, porté par le design du rendu) ; en P1, ses composantes : `bench/ecs-scaling`, `bench/ecs-structure`, `bench/ecs-changement` | P3 : moins de temps CPU par image que le moteur de référence sur `cmp-1` (C-10) ; P1 : les seuils de ces trois bancs |
| `C-4` | 1 000 000 d'entités, une trentaine de systèmes aux accès mêlés (certains disjoints, certains en conflit), parcours parallèles, changements différés ; de 1 à N workers de frame (N lu sur la machine ; 8 cœurs performance sur la machine de mesure), niveau de chaque participant relevé (`task.thread.list`) | **`bench/ecs-scaling`** (banc annoncé) | efficacité ≥ 80 % à N workers |
| `C-5` (part du monde) | scène de 1 000 000 d'entités chargée, aucune entrée, aucun mouvement, 200 systèmes | `bench/ecs-changement`, charge « immobile », avec 16 et 4 096 archétypes ; `bench/scene-immobile-cpu` (`frame.md`) | ≤ 5 µs par pas pour le monde, **le même** à 16 et à 4 096 archétypes (proposé, §6.5) |
| détection de changement | écrivain : tranche suivie, suites allumées, tranche brute, ligne par ligne ; lignes modifiées réparties dans tous les blocs à 1 %, 10 %, 100 % ; lecteurs aval (un système `for_each_changed`, la publication) sur 1 000 000 d'entités | **`bench/ecs-changement`** (banc annoncé) | 0 % : < 1 µs ; coût aval proportionnel aux lignes réellement modifiées, pas aux blocs touchés |
| hiérarchie | 10 000 racines × 20 attachés, profondeur 1 à 6 ; 1 % puis 100 % des racines bougent ; listes chaînées (témoin), arbres sales, niveaux | **`bench/ecs-hierarchie`** (banc annoncé) | le choix étalonné battu par aucune forme mesurée au-delà du bruit (DEC-103, DEC-130), aux deux charges ; coût par nœud publié |
| changements de structure | 100 000 créations et destructions par pas ; ajouts et retraits de 10 % des entités par archétype, par commutateur, par magasin par clé ; temps du plan, des données, du journal ; à 1 et 8 workers ; pire temps d'une application qui fait grandir une colonne | **`bench/ecs-structure`** (banc annoncé) | publié ; 0 allocation en régime établi |
| réflexion | lire et écrire un champ par chemin ; parcourir un composant de 20 champs avec un visiteur ; comparer à l'accès direct | **`bench/reflect`** (banc annoncé) | publié ; 0 allocation pour un champ scalaire |
| temps de compilation des dérivations | crate de 200 types dérivés (`Reflect`, `Component`) et de 50 systèmes ; froid et incrémental après modification d'un type | **`bench/macros-expansion`** (banc annoncé) | incrémental sous C-1 (5 s) ; par type, au plus le coût de `serde` (`prep-ecs` Q-ECS8) |
| invariance (DEC-105, §3.8) | le même script de commandes et les mêmes systèmes (créations, destructions, ajouts, références d'entités en attente, une somme de flottants par `ReduceInOrder`, un compte entier par `WorkerLocal`), 100 pas, avec la plus petite et la plus grande taille de bloc admises, à 1, 2, 3, 8 et 64 participants, et à 8 participants avec `task.test.shuffle_seed` sur dix graines | test | même empreinte `layout` à chaque pas, dans les vingt configurations ; un exemple fautif gardé (somme de flottants dans un `WorkerLocal`) doit échouer |
| empreinte `content` | le même contenu construit par deux jeux qui n'ont pas les mêmes modules optionnels (donc pas les mêmes clés de type) | test | même empreinte |
| placement affine | enfant tourné de 45° sous un parent d'échelle (2, 1, 1) ; comparé au produit des matrices ; publication d'une matrice cisaillée | test | écart sous la tolérance ; drapeau de cisaillement posé |
| accès contrôlés | deux systèmes en conflit dans une même étape (refusé à la construction du graphe) ; un système qui emprunte un type non déclaré, ou un bloc déjà emprunté (refusé à l'exécution, sans attente, `task.access_conflict`) ; un changement de structure pendant une étape (refusé) | tests | refusés, aucune donnée touchée |
| handles | génération retirée au bout du compteur ; `Stale` après destruction ; une entité en attente ne se lit pas (test de compilation qui doit échouer) ; ses références remplacées à l'application | tests | — |
| rebasage | 10⁷ versions simulées sur quelques blocs écrits et des blocs jamais écrits | test | aucun faux négatif ; aucun bloc non écrit touché |
| marquage | une lecture à travers `TrackedMut` ne marque rien ; `set_if_changed` d'une valeur égale ne marque rien ; une tranche suivie qui récrit les mêmes valeurs ne marque rien ; sous `Enabled<T>`, les lignes éteintes ne sont ni lues ni marquées | tests | — |
| système seul | un système exécuté par `run_system_alone` sans ordonnanceur, et le même dans le graphe : même monde | test | — |
| pas sans écriture | `written_in` sur des pas où : rien ne tourne ; un système récrit les mêmes valeurs par tranche suivie ; un seul système écrit une ligne ; seul un point d'application change la structure ; seule `SimClock` avance | test | « non », « non », « oui », « oui », « non » ; aucune écriture partagée pendant les tâches hors des lignes d'emprunt (relecture du code généré) |
| commandes envoyées par des systèmes | trois systèmes envoient des commandes et des changements mêlés, à 1, 2, 3, 8, 64 participants et dix graines de mélange ; une commande `setting.*` envoyée par un système | test ; test de compilation refusée | même suite de commandes appliquées au nœud 1 du pas suivant, dans le même ordre, dans toutes les configurations ; la commande interdite ne compile pas |
| chargement en masse | `reserve_entities` dans un nœud exclusif, deux parties identiques ; `CreationBatch` avec handles réservés, références croisées avant et après, groupes de tailles mêlées sous un petit budget ; lecture d'un handle réservé non encore créé ; annulation | test | mêmes handles aux deux parties ; aucun groupe coupé ; un groupe plus gros que le budget appliqué seul et compté ; références justes ; `Reserved` ; réservations rendues, handles gardés périmés |
| colonne détachée | pousser, lire, écrire par la réflexion, retirer par échange, copier vers une autre colonne et vers un `CreationBatch` ; copie d'un type `runtime` sans `Clone` | test ; test de compilation refusée (`authored` sans `Clone`) | valeurs identiques ; `NotCopyable` ; message lisible |
| identités | identité déjà présente par `insert_now` et par un changement différé ; `EntityHandle::DANGLING` | test | `IdentityTaken` ; ajout retiré, `world.identity_refused` émis, même résultat à 1 et 8 participants ; `Stale` |
| lecteur de valeurs | `ReflectReader` nourri par `toml_parser` et par l'arbre de `toml_edit`, `ReflectSeed` par `serde_json`, sur les mêmes valeurs ; ancien nom de type, de champ et de variante ; texte à la place d'un nombre, flottant à la place d'un entier, valeur hors bornes | test | même valeur par les trois entrées ; alias résolus ; erreurs avec chemin du champ, plage et position |
| paramètres | alias, fonction auxiliaire, regroupement ; paramètre faux (message vérifié) | tests de compilation réussie et refusée | — |
| formats pilotés par la réflexion | aller-retour JSON de chaque type de commande et de réglage ; champ inconnu, valeur hors bornes refusés avec le chemin du champ | tests | — |
| positions | erreur de `relative_to` et d'aller-retour de la propagation à 2⁴² unités de l'origine | test | sous le seuil d'EX-24 (réglage du monde, `monde.md`) |
| module éteint | `module.disable` d'un module témoin : composants `runtime` retirés, `authored` gardés, systèmes retirés, étiquettes à zéro | test (avec `core.md` §12) | — |
| rien avant `main` | aucun état global écrit avant le démarrage du monde ; aucun texte de documentation dans le binaire livré de `p1-simulation` | test ; lecture du binaire (`strings` sur une chaîne témoin) | — |
| couverture | chaque commande de §9 dans le test de parité ; chaque réglage dans le test de couverture | tests de `commandes.md` et `reglages.md` | 100 % |
| stockage, taille de bloc, marquage, parallélisme, positions, coût des dérivations, somme de flottants indépendante des blocs | banc préparatoire | `bench/prep-ecs` | règles du §10 et de la demande |
| photo et retour (DEC-136, §3.17) | 1 000 pas aléatoires sur des types prédits et non prédits, avec créations, destructions, ajouts et retraits ; à chaque pas, empreinte par composant relevée ; retour à un pas tiré dans la fenêtre, puis comparaison ; un retour plus vieux que le plancher | `snapshot_restore_roundtrip` (lot L10) | empreintes des types prédits identiques à celles du pas visé ; composants non prédits inchangés ; entités recréées avec une génération neuve, entités détruites revenues avec leur handle ; `RollbackTooOld` au-delà ; 0 allocation en régime établi |
| coût nul hors usage | (1) monde construit avec l'option `rollback`, fenêtre 0 ; (2) build sans les options `rollback` et `replication` | `rollback_costs_nothing_when_off`, `solo_build_pays_no_net_marks` | (1) aucune colonne d'ombre, aucun segment, aucun nœud de photo, aucune allocation ; (2) un type `predicted` ou `replicated` non `authored` n'a pas de colonne de marques |
| photo et retour, mesurés | 2 000 et 20 000 entités prédites parmi 100 000 ; 0 %, 1 %, 10 % et 100 % de lignes prédites changées par pas ; retour de 1, 12, 24 pas ; mémoire de l'ombre et des segments | **`bench/ecs-instantane`** (banc annoncé, lot L11) | cibles de §3.17 publiées, `[à mesurer]` ; 0 allocation |
| empreintes par composant | le même contenu dans deux mondes aux modules différents (donc aux clés de type différentes) et à 1 et 8 workers ; un NaN de motif différent ; `-0.0` | `component_fingerprints_stable` (lot L3) | mêmes empreintes, rangées par nom stable ; NaN ramenés à un motif ; `-0.0` distingué de `0.0` |
| aléa | trois systèmes qui tirent par `Random`, à 1, 2, 8, 64 participants et dix graines de mélange | `world_random_order_independent` (lot L5) | mêmes tirages, même monde |
| aléa après un retour | les mêmes systèmes, un retour de 10 pas (`rollback_to`) puis les mêmes pas rejoués | `random_same_after_rollback` (lot L10) | mêmes tirages qu'au premier passage, même monde |
| retour sans entité prédite | un monde dont aucune entité ne porte `Predicted`, des systèmes prédits qui écrivent des types prédits à chaque pas ; un retour de 10 pas puis une rafale jusqu'au pas courant ; puis la même chose avec la moitié des entités marquées | `resim_on_unmarked_world_is_identity` (lot L10 pour le retour ; la rafale par `frame-L9`, test `resim_on_unmarked_track_is_identity`) | monde égal à celui d'avant le retour, dans les deux cas : les entités non marquées ne sont ni remises ni rejouées, les marquées reviennent au même état |
| système dérivé | un monde en `remote`, une entité non marquée dont le parent bouge (état reçu) ; puis une rafale en portée `marked` | `derived_system_ignores_entity_filter` (lot L7) | la position monde de l'entité recalculée au pas, et dans la rafale |
| lots de création | une vague de 1 000 entités par un lot `World` d'un système exclusif prédit au pas 50, retour au pas 40 ; puis un lot `Service { owner: "scene" }` au pas 60, retour au pas 55 | `world_batch_rewound_and_replayed`, `rollback_never_crosses_a_service_batch` (lot L10) | le premier retour accepté, vague disparue, refaite à l'identique par la rafale ; le second : `ecs.rollback_before_load` avec le service `scene` |
| coupe d'un lot `World` | un lot `World` de 10⁵ lignes de 16 octets à `ecs.apply.world_batch_rows_per_step = 16 384`, puis un de 10⁴ lignes de 512 octets à `ecs.apply.world_batch_bytes_per_step = 2 Mio`, à 1, 8 et 64 participants ; puis un lot dont l'application dépasse le budget d'horloge | `world_batch_cut_by_rows` (lot L5) ; `world_batch_same_cuts_solo_pair_burst` (`frame-L9`) | coupé aux mêmes pas quel que soit le nombre de participants, par la plus petite des deux bornes ; dépassement compté et averti, coupe inchangée ; en solo, dans une paire et par une rafale : mêmes coupes, mêmes empreintes |
| portée `all`, naissances et morts | un monde en portée `all`, aucun `Predicted` ; 200 pas où des systèmes `predicted` font naître et détruire des entités porteuses de types `predicted` ; `rollback_to(100)` | `rollback_all_scope_exact` (lot L10) | empreinte des types `predicted` égale à celle du pas 100 ; nées après : retirées, génération avancée ; détruites : revenues avec leur handle |
| commutateur basculé dans la fenêtre | portée `marked` : `Predicted` posé au pas 50, retiré au pas 80 ; retours à 90, 60, 49, 30 | `predicted_toggle_in_window` (lot L10) | 90 et 60 exacts (bit et lignes) ; 49 exact ; 30 : l'entité à son état de la fin du pas 49, bit retiré, compté `unmarked_before_floor` |
| plusieurs mondes | deux mondes du même processus, peuplés en même temps par la même suite d'appels de l'API du monde (créations, ajouts, écritures, destructions : L3 n'a ni commande ni système), puis l'un détruit pendant que l'autre continue | `worlds_share_nothing` (lot L3) | mêmes empreintes ; aucune `static` mutable dans `t3dd_ecs` (revue, et recherche dans le code par la relecture complète) |
| autorité (DEC-136, §3.17) | un monde mis en `remote` par `World::set_authority_check` : un système non prédit qui écrit un type `replicated`, un autre qui n'écrit que des types locaux ; puis des destructions, ajouts, retraits et écritures différées visant une entité d'une autre machine, avec et sans `Predicted` ; puis un gestionnaire de commande de jeu qui écrit la même entité par `PlayCtx` ; le même monde en `off` | `remote_world_runs_no_authority_only_system`, `remote_world_refuses_foreign_structure` (lots L6 et L5), `remote_world_refuses_foreign_value_writes` (lot L8, l'accès au monde de `PlayCtx`) | le premier système absent du graphe et listé `authority_only`, le second présent ; changements et écritures refusés et comptés sauf sur une entité `Predicted` ; en `off`, rien de refusé, aucune allocation, une seule lecture par point d'application |
| index gelé | une entité prédite détruite au pas k, puis 10 000 créations dans la fenêtre, puis un retour à k − 1 | `destroyed_predicted_index_frozen_until_floor` (lot L10) | l'index n'est pris par aucune création avant que k passe sous le plancher ; l'entité revient avec son handle |
| ressource prédite non `Copy` | `PlayersResource` à 64 joueurs photographiée à chaque pas, puis un retour | `players_rollback_allocates_nothing` (lot L10) | table remise à l'identique ; 0 allocation |
| **Seconde passe** — liens (§3.18) | 10⁵ paires vers une même cible, puis sa destruction, sous les trois règles ; un cycle A→B→A en `destroy_source` ; à 1, 2, 3, 8, 64 participants et avec deux jeux de modules ; un retour en arrière par-dessus | `relation_inverse_index_exact`, `relation_cleanup_same_any_machine`, `relation_cascade_destroys_once`, `relation_does_not_fragment_archetypes` (L3, L5), `relation_rollback_exact` (L10) | index inverse exact ; même empreinte partout ; chaque entité détruite une fois ; nombre d'archétypes inchangé ; paires remises au pas visé |
| masse (§3.19) | les mêmes destructions, ajouts, retraits et créations une par une et en masse, sur 10⁵ entités | `bulk_matches_per_entity`, `bulk_destroy_whole_archetype_moves_no_row`, `bulk_marker_relabels_columns`, `bulk_allocates_nothing` (L5) | même empreinte `layout` ; aucun échange pour un archétype entier ; colonnes rebaptisées sans copie ; 0 allocation |
| groupes (§3.19) | 10⁶ entités en 1 000 groupes ; changements de groupe à 1 et 8 participants, deux tailles de bloc ; un jeu sans `group_key` | `group_iteration_matches_filter`, `regroup_same_any_machine`, `groups_cost_nothing_when_unused` (L4, L5) | mêmes lignes vues par le groupe et par le filtre ; même empreinte ; aucun coût sans clé |
| familles à cadence et à budget (§3.9) | un système de famille « un pas sur 4 », quota de 100 sur 10⁴ lignes, deux tailles de bloc ; un système exclusif déclaré dans une famille ; un retour en arrière de 3 pas ; une famille à `SubSteps(4)` qui écrit un composant et crée une entité à chaque passage | `family_gate_plans_zero`, `family_on_exclusive_refused`, `family_rows_same_any_chunk_size`, `substep_writes_seen_by_next_pass`, `substep_structural_changes_apply_in_pass_order` (L6), `family_cursor_rolls_back_with_world` (L10) | plan nul hors cadence, une lecture ; refus à la construction ; mêmes lignes servies quelle que soit la taille des blocs ; chaque passage voit l'écriture du précédent ; les quatre créations appliquées une fois, dans l'ordre des passages, même empreinte à 1 et à N participants ; curseur remis par le retour |
| passage d'un monde à l'autre (§3.19) | 10⁴ entités avec hiérarchie, liens et références croisées, plus une référence vers l'extérieur et un type absent de l'arrivée, en `Move` puis en `Copy` | `extract_apply_roundtrip`, `extract_dangling_counted`, `extract_absent_type_reported` (L5) | empreintes `content` égales pour ce qui passe ; identités gardées ; références remplacées ; pendante et type absent comptés et nommés |
| origine d'un lot (R-b, §3.8) | trois lots (`World`, `Service`) et un point d'application, un observateur de test, la crate sans l'option `rollback` | `batch_origin_reaches_observer` (L5) | origine et plage reçues pour chaque lot, rien pour le point ; compile et passe sans l'option |
| photo par bloc et photo complète (§3.17.2) | lignes changées à 0,1, 1, 10, 50 et 100 % ; dix pas à 100 % ; une photo complète puis 1 000 pas et un retour à elle | `photo_forms_agree`, `full_photo_after_full_change`, `full_photo_restores_same_handles`, `full_photo_allocates_nothing` (L10) ; `prep-ecs-photo-grain`, `bench/ecs-instantane` (L11) | même résultat au bit près quelle que soit la forme ; retour exact ; mêmes handles ; 0 allocation |
| contention (§3.6, §3.9) | un nœud de 64 tâches qui écrivent un même type, tâches d'un bloc et de 64 blocs | `node_borrow_released_at_finish` (L6) ; `prep-ecs-contention` (B1) | emprunt rendu à la fin du nœud ; une écriture de version par nœud et par type (compteur de test) ; banc publié avec le nombre de fils atteint |
| observateurs (§3.6) | 200 pas avec et sans trois observateurs sur tous les types | `observer_changes_nothing` (L4) | même empreinte `layout` à chaque pas ; mêmes comptes d'exécution par système |
| classes d'animation (§3.20) | un système `predicted` qui lit un type `cosmetic` ; un système `cosmetic` qui écrit un type `predicted` ; un système `predicted` qui lit un événement d'un système `cosmetic` | `cosmetic_never_reaches_predicted` (L6) | les trois graphes refusés à la compilation, avec les noms |
| contrat de la réflexion (§3.14) | un `TypeDesc` écrit à la main et son jumeau dérivé | `handwritten_desc_passes_reader_tests` (L1), `derived_desc_equals_handwritten` (L2) | mêmes lectures, écritures et empreintes de forme |
| espace colorimétrique (§3.14) | un champ de couleur sans `color_space` ; un espace changé sans version | tests de compilation refusée (L2) ; contrôle de forme | refusés, avec le champ nommé |
| maths de la plateforme dans un système prédit (§3.21) | un `#[system(predicted)]` qui appelle `f64::sin` ou `mul_add` | test de compilation refusée (L6) | refusé ; le message nomme la fonction de `t3dd_math` |
| identité entre architectures (T-ECS-6) | le script d'invariance, 100 pas, avec les maths de `t3dd_math`, sur arm64, x86-64 et WebAssembly | `prep-ecs-xarch` (B5), en CI | empreintes par composant égales ; un bit d'écart bloque |
| très grandes maquettes (§3.20) | 10⁶ et 10⁷ entités placées, projection partielle | `prep-grande-maquette` (B3 de `etude-usages-hors-jeu.md`) | mémoire et temps de propagation publiés ; erreur relative à la caméra à 10 km, 100 km et 6 400 km |
| bancs de l'étude (B1 à B9) | les charges de `etude-p1-ecs.md` §7 | `prep-ecs-contention`, `prep-ecs-masse`, `prep-ecs-photo-grain`, `prep-ecs-groupes`, `prep-ecs-xarch`, `prep-ecs-simd`, `prep-ecs-relations`, `prep-ecs-positions`, `prep-ecs-classique` | règles de l'étude, lues avec DEC-130 ; machine au repos ; matériel, commande et commit au rapport |

**Banc préparatoire demandé** : `bench/prep-ecs/` (aucune logique du moteur, aucun
`unsafe`) ; la demande détaillée — candidates, versions, options, charges, questions
Q-ECS1 à Q-ECS11 et règles de décision — est dans `docs/plan/P1-bancs-preparatoires/ecs.md`.

**Choix décidés par un banc préparatoire** (chaque `[à mesurer : banc préparatoire prep-ecs,
Q-ECS…]` du design renvoyait ici ; la règle complète, avec ses charges, est dans la demande ; ce
que la mesure a donné est sous la table, « Résultats de `prep-ecs` ») :

| Question | Choix | Règle d'origine, en une phrase (écrite avant DEC-130 ; **la règle qui décide aujourd'hui est celle de la table suivante**, « Ces règles, lues avec DEC-130 ») | Où |
|----------|-------|----------------------------------|----|
| Q-ECS1 | écrire notre stockage en Rust sûr, ou partir d'une bibliothèque | notre forme est retenue si elle est à 10 % près de la meilleure de `bevy_ecs` et `hecs` sur chaque opération chaude ; au-delà, le seul stockage est pris à une bibliothèque éprouvée, derrière nos types (DEC-114). Lectures de l'architecte, à confirmer par le mainteneur : la même bascule au-delà de 25 % sur les changements de structure ; un tour d'optimisation et une seconde mesure avant elle ; la candidate admissible la plus rapide ; aucune ne fait mieux, notre stockage reste (§10) | §3.1, §10 |
| Q-ECS2 | la fraction du cache L1 que vise un bloc (`ecs.chunk.l1_fraction`) | la plus petite fraction dont le parcours (un et 64 archétypes) est à 5 % du meilleur temps, si l'ajout et le retrait n'y sont pas plus de 10 % au-dessus du meilleur | §3.5, §9 |
| Q-ECS3 | la tranche suivie par défaut, et le marquage par ligne par défaut (`ecs.change.default_tracking`) | tranche suivie par défaut si son écrivain coûte au plus 10 % de plus que la tranche brute, ou si écrivain plus lecteur aval coûtent moins à 1 % et 10 % de lignes changées ; marquage par ligne par défaut s'il coûte au plus 10 % de plus que sans marques | §3.6, §9 |
| Q-ECS4 | la forme des marques à quatre niveaux | à 0 % de lignes changées, le lecteur coûte moins d'1 µs pour un million d'entités, et à 1 % au moins aussi peu que `bevy_ecs` avec son résumé par colonne ; sinon la forme est revue avant la porte | §3.6 |
| Q-ECS5 | combien de blocs au moins par lot (information pour `ordonnanceur.md`) | le plus petit nombre qui atteint 90 % de l'efficacité du plus grand, aux deux tailles de bloc | §3.7 |
| Q-ECS6 | plages contiguës ou blocs entrelacés (information pour `ordonnanceur.md`) | plages contiguës, sauf si l'entrelacement est plus rapide de 5 % hors du bruit | §3.5, §3.7 |
| Q-ECS7 | positions `f64` en une colonne ou en trois | une colonne, sauf si trois colonnes sont au moins 1,3 fois plus rapides sur deux des trois boucles | §3.5, §3.12 |
| Q-ECS8 | le budget de compilation de notre dérivation de réflexion | le temps par type de la dérivation `serde` devient le budget, vérifié ensuite par `bench/macros-expansion` | §6.6, §10 |
| Q-ECS9 | la mémoire par entité | information : publiée pour les quatre formes, sans seuil | §6.1 |
| Q-ECS10 | le coût des emprunts vérifiés (forme B) | la forme B reste si elle coûte au plus 1 % du temps de la boucle ; sinon la prise du magasin passe au nœud, une fois par exécution (`FrameTask::finish` de `ordonnanceur.md` rend la part), par amendement | §3.9 |
| Q-ECS11 | la somme de flottants par paires alignées (`ReduceInOrder`) | elle doit être identique au bit près à toute taille de bloc et à 1 et 8 threads, et reste la forme de `ReduceInOrder` si elle coûte au plus 1,5 fois une somme en suite | §3.8 |

**Ces règles, lues avec DEC-130** (2026-11-18). Elles ont été écrites avant DEC-130 ; leurs seuils
relatifs, qui protégeaient l'option en place, disparaissent : l'option plus rapide au-delà du bruit
de DEC-103 est prise, quelle que soit la taille du gain ; un écart dans le bruit garde l'option en
place et se remesure ; quand chaque option gagne sur un point différent, on cherche à les combiner
avant de choisir. Les budgets absolus restent.

| Question | Seuil relatif retiré | Règle lue avec DEC-130 |
|----------|----------------------|------------------------|
| Q-ECS1 | 10 % (opérations courantes, DEC-114), 25 % (structure, lecture (a)) | `hecs` est pris si elle est plus rapide que notre témoin au-delà du bruit sur une opération courante (A1, A2, A3, A7), sauf si une combinaison garde les gains des deux ; un gain lisible de la bibliothèque sur la structure (A4, A5) se traite par combinaison (§10) ; un tour d'optimisation et une seconde mesure d'abord (DEC-128) |
| Q-ECS2 | 5 % (parcours), 10 % (ajout et retrait) | la fraction qu'aucune autre ne bat au-delà du bruit sur A1, A2, A3 et A4 ; entre des fractions dans le bruit, la fraction en place (½) ; si une fraction gagne le parcours et une autre l'ajout et le retrait, on cherche une combinaison (une taille par sorte d'archétype, par exemple) avant de choisir, et sans combinaison le parcours, qui tourne à chaque pas, l'emporte (lecture de l'architecte) |
| Q-ECS3 (1) | 10 % (écrivain de la tranche suivie) | la forme par défaut est celle dont **écrivain plus lecteur aval** coûte le moins au-delà du bruit à 1 % et à 10 % de lignes changées ; dans le bruit, la forme en place (la tranche suivie, DEC-128) ; à 100 %, la tranche brute reste offerte et déclarée (`write_all`) : les deux formes coexistent déjà |
| Q-ECS3 (2) | 10 % (écriture ligne par ligne contre sans marques) | inchangé dans les faits : l'écriture sans marques gagne au-delà du bruit à 10 % de lignes changées ; le suivi par bloc est le défaut, et la combinaison est déjà faite (suivi par ligne d'office pour les types répliqués, spatiaux et `authored`) |
| Q-ECS4 | aucun (« au moins aussi bien ») ; le seuil de 1 µs à 0 % est un budget absolu, gardé | à 1 %, si le résumé par colonne de `bevy_ecs` est plus rapide au-delà du bruit, son idée est reprise dans nos marques (combinaison) ; dans le bruit, la forme en place |
| Q-ECS5 | 90 % de l'efficacité du plus grand lot | le plus petit lot minimal qu'aucun autre ne bat au-delà du bruit ; dans le bruit, la valeur en place de `ordonnanceur.md` (1) |
| Q-ECS6 | 5 % | l'entrelacement est pris s'il est plus rapide au-delà du bruit, quel que soit le gain |
| Q-ECS7 | 1,3 fois sur deux des trois boucles | trois colonnes si elles gagnent au-delà du bruit ; si chaque disposition gagne sur une boucle différente, la dérivation offre les deux, au choix du composant, avec un défaut mesuré ; dans le bruit, la colonne en place |
| Q-ECS8 | aucun : le budget est celui de `serde`, mesuré | inchangé |
| Q-ECS10 | 1 % du temps de la boucle | la forme B reste si son coût n'est pas lisible au-delà du bruit ; dès qu'il l'est, la prise du magasin passe au nœud (l'option qui retire ce coût), par amendement |
| Q-ECS11 | 1,5 fois une somme en suite | (b) reste la forme de `ReduceInOrder` : elle est la seule qui ne dépende pas des blocs, et elle est aussi la plus rapide au-delà du bruit ; une somme en suite plus rapide au-delà du bruit resterait offerte pour ce qui n'entre pas dans le monde |

### Résultats de `prep-ecs`, et les décisions qu'ils donnent

**La mesure.** `bench/resultats/P1/prep-ecs.json` (fiche : `bench/prep-ecs/README.md`), partie le
2026-11-18 à 01 h 56 UTC, commit mesuré `4979a19`, Rust 1.100.0 (DEC-118 ; `rustc` du 2026-11-09,
LLVM 23.1.5), MacBook Pro M2 Max (8 cœurs performance, 4 efficacité, 96 Gio), macOS 27.0, sur
secteur, sans alerte thermique (pression thermique nulle à chaque relevé). Profil `release` redit,
niveau `apple-m2`. 21 échantillons par cas sur trois tours (dix processus neufs par forme en A8,
cinq builds par option en D) ; médiane et écart interquartile (EIQ) ; le verdict de bruit de
chaque comparaison est celui que publie le banc (DEC-103 : un écart ne compte que s'il dépasse
deux fois le plus grand EIQ des deux séries). 18 min 12 s de mesure, plus 3 min 23 s de builds et
de pause. Cache L1 de données lu : 128 Kio ; page : 16 Kio ; 8 cœurs rapides.

**La machine n'était pas au repos** (`machine_at_rest: false`), et de beaucoup : la charge des
autres programmes était de 629 % à la lecture qui a lancé la mesure (la raison publiée,
`not_at_rest_because` ; limite du banc : 400 %) et de 549 % au relevé des conditions d'avant
(`conditions.before`), entre 376 % et 1 127 % aux relevés faits après chacun des 69 premiers
lancements, de 882 % juste avant la partie D, de 166 % juste après elle (le 70ᵉ relevé), de 167 % à
la fin ; la moyenne de charge sur une minute est montée à 41,8 pour 12 cœurs (après le lancement A7
à 4 threads du deuxième tour). La mesure a été lancée avec
`T3DD_BENCH_ALLOW_COMPILERS=1 T3DD_BENCH_WAIT_LIMIT_SECONDS=0`, comme DEC-103 le permet ; selon
l'agent qui l'a lancée, la compilation d'un autre projet tournait au départ (le relevé du banc n'y
nomme aucun compilateur Rust, mais trois processus `node` et un `tar` entre 95 et 130 % chacun).
Ce que cela change, dit à côté de chaque chiffre de ce design : les EIQ sont grands (souvent 10 à
50 % de la médiane dès 1 000 000 d'entités), beaucoup de comparaisons sont « dans le bruit », et ce
qui se lit sur plusieurs cœurs (A7, E, F à 8 threads) est le plus touché : **l'efficacité à
8 threads ne dépasse 0,39 pour aucune candidate** (T1 : 0,17 à 1 000 000 d'entités, 0,32 à
4 000 000), ce qui ne dit rien de C-4. Ne dépendent pas de la charge : les comptes d'allocations,
la mémoire résidente, l'égalité au bit près, et le code machine.

| Question | Chiffres lus (médiane, EIQ entre parenthèses ; ns par entité sauf mention) | Décision |
|----------|-----------------------------------------------------------------------------|----------|
| Q-ECS1, opérations chaudes | 22 lignes (A1, A2, A3 à quatre tailles, A7 à deux tailles et cinq nombres de threads) ; la meilleure bibliothèque est `hecs` sur chacune. **Hors des 10 % au-delà du bruit, 6 lignes** : A3 à 100 000, T1 3,04 (0,28) contre `hecs` 1,65 (0,22), 1,85 fois ; A3 à 1 000 000, 10,26 (2,05) contre 4,33 (1,54), 2,37 fois ; A3 à 4 000 000, 29,8 (6,0) contre 12,9 (3,9), 2,30 fois ; A1 à 4 000 000, 0,805 (0,094) contre 0,490 (0,080), 1,64 fois ; A2 à 4 000 000, 0,893 (0,067) contre 0,503 (0,105), 1,78 fois ; A7 à 4 000 000 sur un thread, 0,811 (0,025) contre 0,491 (0,021), 1,65 fois. Hors des 10 % dans le bruit, 8 lignes (A1 à 100 000 et 1 000 000, A2 à 1 000 000, A3 à 10 000, A7 à 1 000 000 sur 1, 4 et 8 threads, à 4 000 000 sur 2) ; à 10 % près, 8 lignes (A1 et A2 à 10 000, A2 à 100 000, A7 à 1 000 000 sur 2 et 6, à 4 000 000 sur 4, 6 et 8). Pour comparaison : T0, un simple `Vec` par type, 0,503 (0,125) sur A1 à 4 000 000 ; la forme B du design (T1-B, workers persistants) 0,448 (0,372) contre 0,384 (0,108) pour `hecs` à 1 000 000 sur 8 threads, 0,297 contre 0,296 à 4 000 000 | **DEC-114 s'applique** : T1, tel qu'il est, est plus lent de plus de 10 % sur une opération chaude. **Lu avec DEC-130** (sans seuil) : T1 est derrière `hecs` au-delà du bruit sur **10 lignes** (les 6 ci-contre, plus A1 à 10 000, 100 000 et 1 000 000, ×1,10, ×1,16, ×1,42, et A7 à 1 000 000 sur un thread, ×1,31), devant sur aucune : aucune combinaison n'est à chercher sur ces chiffres. La candidate admissible est `hecs` (§10, lecture (c) appliquée). Décidé (question 6 (a), DEC-128) : un tour d'optimisation du témoin et une seconde mesure d'abord, lus avec DEC-130 |
| Q-ECS1, changements de structure (lecture (a), 25 %) | A4, ajouter puis retirer `Mass` à 10 % des entités : à 25 % près aux quatre tailles (57,3 (4,9) ns par changement contre 48,5 (24,2) pour la meilleure, `bevy_ecs` par lot, à 10 000 ; T1 plus rapide à 1 000 000, 83,5 (35,9) contre 130,1 (29,5), au-delà du bruit). A5, créer puis détruire 100 000 entités : hors des 25 % aux quatre tailles ; au-delà du bruit pour la création à 4 000 000 (33,6 (3,6) contre 20,0 (1,7) pour la création par lot de `bevy_ecs`, 1,68 fois) et la destruction à 10 000 (64,2 (13,3) contre 24,5 (2,6) pour `hecs`, 2,62 fois). Le témoin crée une entité à la fois (le design crée par lots, §3.8) et rend tout bloc vidé au-delà du premier (le design les garde jusqu'à `trim`, §3.5) : 235 à 240 allocations par passe en A5, 0 à 2 340 en A4, contre 0 pour `hecs` en A5. En A4, à l'inverse, le tampon de commandes de `hecs` alloue en régime établi : 4 000, 40 000, 400 000 et 1 600 000 allocations par passe aux quatre tailles, plus 1 000 à 400 000 réallocations, soit **4 allocations et 1 réallocation par entité changée** ; `bevy_ecs`, aucune allocation et une réallocation tous les trois passages | lu avec DEC-130 (le seuil de 25 % disparaît) : sur la structure, les bibliothèques gagnent au-delà du bruit sur 2 lignes de A5, T1 sur aucune ; ces gains se traitent d'abord par combinaison (création par lots et blocs gardés, déjà au second tour ; application de nos changements par les `insert` et `remove` de `hecs` en cas de bascule) ; le second tour mesure un témoin qui suit le design sur ces deux points |
| Q-ECS1, A7 : la pose de la classe dans les threads de scope (question de la fiche à l'auteur de la demande) | les formes `scope` créent k − 1 threads et y posent la classe « interactive » à chaque passe ; les formes à réservoir, une fois. La pose seule (`scope-empty` moins `scope-empty-unposed`) est **dans le bruit aux dix points** : aux huit où des threads sont créés (k de 2 à 8), −1,5 à +15 µs par passe, pour des EIQ de 19 à 81 µs ; à k = 1, aucun thread n'est créé. La création des k − 1 threads, elle, coûte 31 à 115 µs par passe | **le verdict garde la pose**, comme le veut la demande (« chaque thread qui calcule ») ; tranché par l'auteur de la demande : la retirer ne change aucune ligne, puisque les lignes A7 où T1 est derrière au-delà du bruit (hors des 10 % comme sans seuil, DEC-130) sont à un thread, où aucun thread n'est créé ni posé, et que les autres restent dans le bruit. Le coût de création, que l'ordonnanceur du design ne paie pas (workers créés une fois), est publié à côté (`scope_threads_per_pass`) ; la forme B mesurée sur workers persistants l'est aussi (ligne ci-dessus) |
| Q-ECS2 | B1, 1 000 000 d'entités, blocs de 1/8, 1/4, 1/2, 1 et 2 fois le cache lu (16 à 256 Kio), puis sans blocs. A1 : 0,495 ; 0,585 ; 0,647 ; 0,570 ; 0,501 ; 0,488. A2 : 0,935 ; 0,841 ; 0,696 ; 0,623 ; 0,555 ; 0,527. A3 : 9,7 ; 10,1 ; 9,8 ; 8,2 ; 8,1 ; 8,6. A4 (ns par changement) : 71,0 ; 70,6 ; 71,1 ; 69,1 ; 73,2 ; 91,5. Lue sur les médianes, la règle donnerait la fraction 2 ; **toutes ses comparaisons sont dans le bruit** | **repli : 0,5** (64 Kio sur la machine de mesure), le défaut écrit (lecture de l'architecte, question 7) ; à remesurer avec le second tour de Q-ECS1 (DEC-128), lu avec DEC-130 : la fraction qu'aucune autre ne bat au-delà du bruit. B2 a été mesuré à cette taille |
| Q-ECS3 | B2, 1 000 000 de lignes, blocs de 64 Kio, à 1 %, 10 % et 100 % de lignes réellement changées, écrivain en ns par ligne : sans marques 0,736 ; 0,742 ; 0,753 ; tranche brute 0,798 ; 0,733 ; 0,733 ; tranche suivie 0,922 ; 0,889 ; 0,928 ; ligne par ligne 1,285 ; 2,306 ; 1,535. (1) tranche suivie ÷ tranche brute, écrivain : 1,16 ; 1,21 (dans le bruit) ; écrivain + lecteur : 1,21 ; 1,66 (dans le bruit). (2) ligne par ligne ÷ sans marques : 1,74 (bruit) ; **3,11 (au-delà du bruit)** ; 2,04 (bruit). (3) à 100 % : la tranche suivie coûte 0,195 ns de plus par ligne (1,27 fois, bruit) ; écrivain + lecteur 2,69 fois la tranche brute, au-delà du bruit. Pose `f64` avec quaternion : tranche suivie 1,04 à 1,12 fois la tranche brute (bruit) ; suites allumées à 1 % : 0,157 ns, 0,17 fois la tranche suivie | (1) la lettre de la règle (« sinon, la tranche brute reste la forme par défaut ») donnerait, sur les médianes, la tranche brute ; tout étant dans le bruit, **le design la renverse et garde la tranche suivie par défaut** (question 7, raison au §3.6) ; (2) **`ecs.change.default_tracking = chunks`**, au-delà du bruit, comme la question 3 du mainteneur le prévoyait (DEC-108) ; marques de ligne d'office pour les composants répliqués, spatiaux et `authored` (§3.6 ; 4 octets par ligne et par composant `authored`) ; (3) publié ici et au §3.6 |
| Q-ECS4 | A6, 1 000 000 d'entités. À 0 % : lecteur de T1 net de l'écrivain vide **0,77 ns par passe** (EIQ 0,49), au-delà du bruit sous 1 µs (bloc avec l'écrivain vide : 4,5 ns ; résumé par colonne de `bevy_ecs` : 6,3 ns ; `Changed<Health>` et `ChangeTracker` : 617 µs). À 1 % : T1 0,525 (0,282) contre le résumé de `bevy_ecs` 0,472 (0,055), 1,11 fois, **dans le bruit** ; `Changed<Health>` 0,733, `ChangeTracker` 0,754 | 0 % : tenu. 1 % : « au moins aussi bien » n'est pas démenti hors du bruit : **repli, la forme des marques reste** (question 7) |
| Q-ECS5 (information pour `ordonnanceur.md`) | E, 1 000 000 d'entités, 8 workers persistants, plages contiguës, référence commune (le même ordonnanceur sur un worker au plus grand lot minimal) : à 16 Kio, 8 blocs atteignent 95 % de l'efficacité de 16 blocs (1 : 84 %, 2 : 81 %, 4 : 86 %) ; à 256 Kio, 1 bloc dépasse déjà le plus grand (122 %) ; **tout dans le bruit** | la règle donne 8 blocs à 16 Kio et 1 bloc à 256 Kio, sans écart lisible : `task.min_blocks_per_batch` garde son défaut (1). **Référence commune** (question de la fiche à l'auteur de la demande) : retenue, c'est la lecture voulue (le coût propre des petits lots doit compter) ; l'autre lecture, une référence par lot, donne les mêmes nombres (8 et 1) |
| Q-ECS6 (information pour `ordonnanceur.md`) | blocs entrelacés ÷ plages contiguës : 0,87 à 1,15 selon le lot et la taille de bloc, dans le bruit partout | **plages contiguës** (la règle : sauf entrelacement plus rapide de 5 % hors du bruit ; lue avec DEC-130, sauf entrelacement plus rapide au-delà du bruit, quel que soit le gain : même réponse ici, tout est dans le bruit) |
| Q-ECS7 | C, un thread, à 1 048 576 positions, trois colonnes ÷ une colonne `DVec3` : intégration 1,10 fois plus rapide, distance 1,16, copie 0,98 ; aucune boucle à 1,3 fois. Surcoût `f64` ÷ `f32` (une colonne) : 1,67 ; 1,53 ; 1,30 (à 65 536 : 2,38 ; 1,42 ; 1,15) | **une colonne** (`[f64; 3]` par ligne), pas de disposition « champs séparés » (§3.5) ; surcoût publié (§3.12). **Lu avec DEC-130** : à 1 048 576, tout est dans le bruit, la colonne reste en place ; mais à 65 536, trois colonnes gagnent la distance au-delà du bruit (1,31 fois) : C est **remesuré au second tour**, et si chaque disposition gagne sur une boucle, la dérivation offrira les deux |
| Q-ECS8 | D, 200 types, profil dev, médiane de 5 builds. Incrémental : sans dérivation 0,093 s ; `serde` 2,31 s (0,22) ; `facet` 2,54 s (0,19) ; `bevy_reflect` 11,68 s (2,43). À froid : 0,218 ; 8,54 ; 9,53 ; 30,2 s. Par type au-dessus du témoin, incrémental : **11,1 ms** (`serde`), 12,2 (`facet`), 58,0 (`bevy_reflect`). `syn` : une version (3) avec `serde`, deux (2 et 3) et `unsynn` avec `bevy_reflect`, aucune et `unsynn` avec `facet`. Charge : 882 % juste avant la partie D, 166 % juste après | **budget : celui de `serde`**, 11,1 ms par type en incrémental sur cette machine ce jour-là ; vérifié par `bench/macros-expansion` en rapport à `serde` mesuré dans le même lancement (§6.6) |
| Q-ECS9 | A8, octets résidents par entité de `Position`, `Velocity`, `Health`, 1 000 000 d'entités, liste des handles du banc comprise (8 octets) sauf T0 : T0 28,1 ; T1 66,1 ; T1-B 66,3 ; `hecs` 52,2 ; `bevy_ecs` 111,3 (EIQ sous 0,05) | publié (§6.1) |
| Q-ECS10 | forme B ÷ T1 sans cellules, A1 sur un thread : 1,04 ; 1,02 ; 0,97 ; 1,03 (10 000 à 4 000 000) ; B1 à 64 Kio : 1,025 ; emprunts seuls ÷ boucle, nets de l'envoi, A7 : au plus 0,6 % à 4 000 000 (1 à 8 threads), −2,3 à +2,1 % à 1 000 000 ; E, nets de l'ordonnancement : 5,0 à 9,8 % à 16 Kio, −7,1 à +3,3 % à 256 Kio. **Tout dans le bruit**, et le bruit dépasse de loin le seuil de 1 % | **repli : la forme B reste** (question 7, DEC-128) ; lu avec DEC-130, le seuil de 1 % disparaît : la prise du magasin passe au nœud dès que le coût de la forme B est lisible au-delà du bruit, au second tour ou sur le banc « emprunts » de `ordonnanceur.md`, sur une machine calme |
| Q-ECS11 | F, 1 000 000 et 4 000 000 de lignes : (b) **identique au bit près** dans les quatre configurations et les deux écritures ; un thread, ns par ligne : (a) en suite 0,90 à 0,94 ; (b) niveau par niveau 0,115 à 0,137, **0,13 à 0,15 fois (a)**, au-delà du bruit ; (b) par moitiés récursives 5,0, 5,4 à 5,6 fois (a). Erreur relative à la somme exacte : (a) 2,9·10⁻⁸ et 1,7·10⁻⁷ (1 000 000, deux tailles de bloc), 9,0·10⁻⁶ et 1,0·10⁻⁵ (4 000 000) ; (b) 2,3·10⁻⁷ et 7,5·10⁻⁷. `faddp` n'apparaît pas : `ld2.4s` puis `fadd.4s` (code machine relevé sur `c07be57` en Rust 1.99.1) | **`ReduceInOrder` = (b) niveau par niveau** ; l'écriture par moitiés récursives est écartée (§11) ; erreurs publiées |

**Où une règle ne s'applique pas proprement** (lectures de l'architecte, écrites, au mainteneur
de les confirmer ; §13, questions 6 et 7, confirmées par le mainteneur, DEC-128) :

- **« Dans le bruit ».** Les règles de Q-ECS2, Q-ECS4 (à 1 %) et Q-ECS10 n'ont pas de repli écrit
  pour des comparaisons toutes dans le bruit ; celle de Q-ECS3 (1) en a un, « sinon, la tranche
  brute reste la forme par défaut », qui, appliqué aux médianes, donnerait la tranche brute. DEC-103
  demande d'appliquer une règle de repli au lieu de trancher sur le chiffre ; ce design lit : **le
  défaut qu'il écrit déjà reste**, faute d'écart lisible (½ du cache, tranche suivie par défaut,
  forme des marques, forme B), et chacun de ces points se remesure au second tour. Pour Q-ECS3 (1),
  c'est **prendre le contre-pied de la lettre** de la règle : le design le fait parce que la tranche
  brute par défaut ferait payer les objets immobiles en aval (§3.6), et le soumet tel quel au
  mainteneur (question 7 ; réponse (a), DEC-128 : défauts gardés, remesurés au second tour). Lus sur les seules médianes, les quatre basculeraient (fraction 2,
  tranche brute par défaut, forme des marques revue, prise du magasin au nœud).
- **Q-ECS1, lecture (c).** DEC-114 ne dit pas si le témoin s'optimise avant la bascule ; ce design
  le proposait, une fois (question 6) ; le mainteneur l'a retenu (DEC-128). Le banc donne une raison de le faire : trois des causes
  probables tiennent au témoin plutôt qu'au design (ci-dessous).
- **Q-ECS3 (2)** compare l'écriture ligne par ligne, scalaire, avec une branche par ligne, à
  l'écriture sans marques, vectorisée : une part de l'écart tient à la branche, pas à la marque.
  La conclusion ne change pas si on la lit sur la tranche suivie, qui pose aussi les marques de
  ligne et se vectorise : 1,20 à 1,25 fois l'écriture sans marques (dans le bruit). Elle est donc
  appliquée ; lue avec DEC-130, elle tient sur la seule ligne au-delà du bruit (3,11 fois à 10 %),
  sans seuil.
- **Q-ECS10, « à la taille retenue »** : E n'a mesuré que 16 et 256 Kio ; la règle se lit sur B1 à
  64 Kio et sur A7, à la taille par défaut.

**Le second tour de `prep-ecs` (DEC-128).** Consigne détaillée pour l'agent de mesures : `docs/plan/P1-bancs-preparatoires/ecs.md`, « Second tour (DEC-128) ». Un agent de mesures optimise le témoin
T1 dans `bench/prep-ecs/` (code du banc, aucun `unsafe`), sur les pistes que la mesure désigne, qui
sont des hypothèses : (1) **lecture par handle** : préparer une fois par exécution, pour la requête,
la table archétype → blocs de la colonne, comme la vue préparée de `hecs`, pour retirer des accès
dépendants ; (2) **parcours de très grands archétypes** : des blocs plus grands (B1 le suggère, dans
le bruit), ou les blocs d'une colonne rangés côte à côte dans des allocations de plusieurs blocs,
découpées en tranches par la bibliothèque standard, pour que la lecture anticipée du processeur ne
reparte pas à chaque bloc ; (3) **création et destruction** : créer par lots comme le design
(`CreationBatch`, application groupée par magasin, §3.8) et garder les blocs vidés jusqu'à `trim`
(§3.5). Puis il remesure A1 à A5, A7 et B1 (et B2, E, Q-ECS10 si la fraction change), et compte
les allocations de `hecs` appliqué par ses `insert` et `remove` directs, la forme qu'aurait la
bascule (A4, A5), sur une
machine aussi calme que possible ; il remesure aussi Q-ECS2, Q-ECS3 (1), Q-ECS4 à 1 % et Q-ECS10
(question 7, DEC-128), et C (Q-ECS7, rouvert par DEC-130). Ce qui en sort s'applique sans revenir
au mainteneur (DEC-128, lu avec DEC-130) : si `hecs` est plus rapide que notre témoin au-delà du
bruit (DEC-103) sur une opération courante (A1, A2, A3, A7), quelle que soit la taille du gain, le
seul stockage est `hecs`, **sauf si une combinaison garde les gains des deux** (si notre témoin
gagne lui aussi, au-delà du bruit, sur d'autres lignes) : l'architecte la conçoit alors dans ce
design, et elle est représentée avec lui ; si rien n'est lisible au-delà du bruit en faveur de
`hecs`, le nôtre reste. Les gains de `hecs` sur la seule structure (A4, A5) se traitent par
combinaison. Le banc publie, pour chaque ligne, le rapport, les deux écarts interquartiles et le
verdict « au-delà du bruit » ou non. **Depuis DEC-223, ce design n'attend plus ce second tour** :
il est validé avec les défauts écrits au §13 (« Points à trancher par la mesure », TM-E1 à TM-E6) ;
les résultats du second tour s'y reportent par amendement, et le code part dès la validation.

Tests unitaires : table des entités (entités en attente, blocs, générations),
archétypes et arêtes, colonnes par blocs (croissance sans déplacement, retrait par échange à
travers les blocs, blocs de réserve), magasin par clé, commutateurs (saut des blocs éteints),
versions et rebasage, requêtes (correspondance incrémentale), plan d'application (alignement
des lignes entre magasins après une suite aléatoire de changements, comparé à un modèle
naïf), journal de structure (trou signalé), table de hiérarchie (segments reconstruits après
rattachement et détachement), propagation (comparée à un calcul récursif naïf), réflexion (chaque attribut, chaque genre, empreinte de forme).

**Les tests nommés, et leur lot** (fichiers `crates/t3dd_ecs/tests/l<n>_*.rs` ; les tests de
compilation refusée sont des exemples de documentation `compile_fail` du module du lot) :

| Test | Ce qu'il tient | Lot |
|------|----------------|:---:|
| `storage_share_is_not_clone`, `storage_binding_is_not_clone` | la part de stockage et la liaison ne se copient pas (§3.9, D1) | L3 |
| `storage_binding_refused_in_step`, `step_refused_while_binding_open` | une `StorageBinding` demandée dans un pas est refusée (`ShareInStep`) ; un pas ne s'ouvre pas tant qu'une liaison vit : le monde sait qu'il est dans un pas avec `written_in` | L4 |
| `abandoned_step_leaves_step_state` | après `abandon_step` sur un pas ouvert, `storage_binding()` réussit, les enregistrements différés et les commandes envoyées du pas sont jetés, les voies gardent leur capacité ; hors d'un pas, l'appel ne change rien (amendement du 2026-11-19) | L4 |
| `one_share_per_bound_node`, `bind_wrong_value_refuses_graph`, `storage_shares_released_with_graph` | une part par nœud lié qui atteint le stockage ; une valeur de liaison fausse refuse le graphe entier ; retirer le graphe rend toutes les parts : il faut des nœuds et un graphe | L6 |
| `newborn_track_graphs_bind_to_reserved_world`, `graph_for_other_world_refused` | les deux graphes d'une piste qui naît, compilés pour une identité réservée avant le monde, se lient au monde créé par `with_reserved_id` ; un graphe compilé pour une autre identité est refusé (`ecs.bind_wrong_value`) | L6 |
| `identity_taken_refused`, `dangling_is_always_stale`, `reserve_is_deterministic` | identités, sentinelle, réservation en bloc (§3.3) | L3 |
| `layout_fingerprint_ignores_machine`, `content_fingerprint_ignores_modules` | empreintes (§3.16) | L3 |
| `written_in_cases`, `written_in_allocates_nothing` | « le pas a-t-il écrit ? » (§3.6) | L4 |
| `rebase_loses_nothing`, `tracked_write_marks_only_changes` | rebasage, marquage | L4 |
| `same_world_any_machine` | invariance : deux tailles de bloc, 1, 2, 3, 8, 64 participants, dix graines de mélange (§3.8) | L5 |
| `same_world_one_and_eight` | la version courte de la précédente, lancée par `tools/check.sh` à chaque lot (1 et 8 participants, une taille de bloc) | L5 |
| `apply_plan_allocates_nothing`, `store_replay_allocates_nothing`, `drain_sent_commands_allocates_nothing` | zéro allocation des nœuds chauds d'application, en régime établi | L5 |
| `sent_commands_keep_key_order`, `log_overflow_keeps_step_readers_exact`, `creation_batch_never_cuts_groups` | commandes des systèmes, journal, chargement en masse | L5 |
| `event_commands_round_trip` | `world.event.list`, `read`, `add` (B1 de la relecture) | L8 |
| `run_system_alone_matches_graph` | un système seul, sans ordonnanceur (§3.9) | L6 |
| `propagation_forms_agree`, `propagation_allocates_nothing` | les deux formes de propagation, au bit près ; zéro allocation | L7 |

Exemple : `examples/p1-simulation`, partagé par les designs de P1 ; ce design y apporte le
monde, quelques composants et systèmes témoins (mouvement, hiérarchie, créations et
destructions), et les commandes `entity.*`, `component.*`, `world.*`, `system.*`.

### Tests et bancs de la troisième passe

| Point | Cas | Test ou banc (lot) | Attendu |
|-------|-----|--------------------|---------|
| éditeur (§3.22.7) | un champ `entity_ref` sans attribut ; un type avec `category` et trois champs ordonnés ; le catalogue exporté relu ; trois mondes d'aperçu | `editor_attributes_in_descriptor`, `exported_catalog_round_trips`, `exported_catalog_ignores_keys` (L2), `preview_worlds_share_nothing` (L3) | `multi_edit = false` d'office ; ordre et sections relus ; même empreinte, aucune clé ; aucune lecture croisée |
| export web, les deux chemins (§3.22.8) | le script d'invariance à 0 worker ; un fait synthétique « la mémoire ne se rend pas » et un `World::trim` | `same_world_zero_workers` (L5), `trim_keeps_reserve_when_memory_never_shrinks` (L3) | même empreinte qu'à 1 à 64 participants ; réserve gardée, dépassement du budget seul vidé |
| objets générés (§3.22.4) | 10⁴ identités tirées à valeurs publiées, sur arm64, x86-64 et WebAssembly | `generated_id_same_any_machine` (L3) | mêmes 128 bits partout |
| clé de cellule (§3.22.1) | conversions entre largeurs et depuis un entier ; texte de 10⁶ clés tirées ; tri sur arm64 et x86-64 | `cell_key_no_implicit_conversion` (compilation refusée), `cell_key_text_roundtrip`, `cell_key_orders_same_any_machine` (L3) ; `prep-monde-cle` | aucune conversion implicite ; aller-retour exact ; même ordre partout |
| origine « cellule » (§3.22.2) | un faux service de cellules ; un lot de 1 000 entités coupé à 100 lignes par pas ; un retour avant son entrée ; la cellule retirée du service | `cell_batch_origin_reaches_observer`, `cell_batch_cut_by_counts_same_any_machine` (L5) ; `cell_batch_does_not_raise_floor`, `cell_batch_rewound_and_replayed`, `rollback_refused_when_cell_unavailable` (L10, avec `frame-L9`) | l'observateur reçoit la cellule et la version ; mêmes coupes à 1 et N participants ; plancher inchangé ; même empreinte après la rafale ; refus nommé |
| interface (§3.22.3) | 1 000 enfants posés dans le désordre ; 10 000 lignes dont aucune puis 1 % changées ; un type d'interface déclaré `predicted` ; un arbre de 10 000 éléments fermé par sa racine | `ordered_relation_keeps_sibling_order` (L5), `changed_rows_reads_nothing_when_unchanged` (L4), compilation refusée `ecs.ui_type_predicted` (L6) ; cas « arbre » de `prep-ecs-masse` | frères dans l'ordre de la clé ; zéro ligne lue sans changement, 100 lues à 1 % ; refus nommé ; une destruction, tout l'arbre parti au même point |
| effets (§3.22.5) | un système prédit émet une naissance d'effet au pas 50 ; retour au pas 45 et rafale | `presentation_event_same_key_after_resim` (L10) | la même clé est émise de nouveau ; aucune particule dans le monde ni dans la photo |
| code de jeu (§3.22.6) | regel avec les mêmes types sous de nouvelles clés, 10⁵ entités ; photo complète sans l'option `rollback` | `reload_same_layout_loses_no_entity` (L6) ; `full_photo_without_rollback_option` (L10, crate construite avec `full-photo` seul) ; `bench/ecs-instantane` à 10³, 10⁵, 10⁶ entités | mêmes empreintes `content` et `layout`, aucune requête vide ; la photo complète compile et remet sans le code du retour |

### Questions ouvertes des fiches de bancs : réponses (seconde passe)

Les fiches de `docs/plan/P1-bancs-preparatoires/ecs.md` (commit `5ba746a`) posent six questions à ce
design. Les réponses, à reporter dans les fiches par l'agent qui conduit le chantier :

| Question de la fiche | Réponse | Pourquoi |
|----------------------|---------|----------|
| 1. B2 `prep-ecs-masse` : les « trois formes d'archétype » | **la lecture de la fiche est retenue** : (a) un archétype entier visé par le filtre ; (b) une part d'un archétype (la moitié des lignes, par un composant de filtre) ; (c) plusieurs archétypes (quatre, chacun en partie) | ce sont les trois chemins de §3.19 : le chemin par bloc d'un archétype entier, le chemin ligne par ligne, et le dépliage sur plusieurs archétypes dans l'ordre de la requête |
| 2. B3 `prep-ecs-photo-grain` : blocs fixes ou fractions du cache ; nombre de lignes | **fractions du cache L1 de données lu** : ⅛, ½ et 2 fois (sur la machine de mesure du moment : 16, 64 et 256 Kio) ; **10⁶ lignes**, comme A6 (proposition de la fiche retenue) | la taille de bloc suit la règle de §3.5, lue au démarrage (DEC-105, DEC-148) : un nombre fixe ne dirait rien d'une machine à 48 Kio de cache |
| 3. B4 `prep-ecs-groupes` : n de la phase ; forme de la hiérarchie | **n = 4 et n = 16** : 4 est le cas du test `family_cadence_spreads_by_phase` de `frame.md` (une décision à 30 Hz pour un pas à 120), 16 une perception lente (7,5 Hz) ; hiérarchie : des arbres complets à **quatre enfants par nœud**, de profondeur d = 1 à 6, autant d'arbres qu'il faut pour 10⁶ entités | deux cadences que les études des PNJ et de l'animation citent ; une forme régulière rend la mesure par niveau lisible |
| 4. B5 `prep-ecs-xarch` : test de CI et maquette ; qui ajoute le travail de CI ; quel moteur WebAssembly | **les deux, comme recommandé** : la maquette en bibliothèque standard part avant la porte ; le test réel est un test de CI, écrit à `ecs-L5` (maths de `t3dd_math`, `core-L2`) et complété à `ecs-L10` (empreintes après retour). Le travail de CI (arm64, x86-64, `wasm32-wasip1`) est ajouté par le lot qui tient la CI, `core-LT` (demande à l'autre architecte) ; moteur d'exécution **`wasmtime`**, lancé comme exécuteur de la cible par Cargo (`CARGO_TARGET_WASM32_WASIP1_RUNNER`), outil de CI, jamais lié au moteur | le test demande `t3dd_math` et le monde ; `wasmtime` est le moteur de référence de la Bytecode Alliance, sous Apache-2.0 avec l'exception LLVM, dans la liste blanche |
| 5. B8 `prep-ecs-positions` : si la cellule entière plus décalage gagne | **rouverte par amendement, jamais d'office** (recommandation retenue) : le gain au-delà du bruit (DEC-130) ouvre un amendement de ce design, qui pèse aussi l'exactitude et la forme du document | changer la forme canonique des positions touche la scène, le réseau et la physique : une décision, pas un effet de banc |
| 6. `prep-grande-maquette` : règle, part projetée, hiérarchie, distances | **la lecture de la fiche est retenue** : part projetée 1, 10 et 100 % ; des racines et trois niveaux ; caméra à 1 m, 100 m et 10 km de l'objet ; règle : G1 publié, le levier (« pas de `GlobalPlacement` à part pour une racine immobile ») proposé à l'amendement s'il réduit la mémoire par entité sans ralentir la propagation au-delà du bruit ; G2 : la forme (a), différence en `f64` puis `f32`, sous une ULP de la distance relative, sinon défaut revu avant la porte ; garde-fou : une taille dont l'estimation passe le quart de la mémoire physique lue est refusée et dite | la règle compte des octets, pas une durée ; aucune mémoire de machine supposée (DEC-148) |

### Questions ouvertes de la fiche de `prep-monde-cle` : réponses (troisième passe)

La fiche (`docs/plan/P1-bancs-preparatoires/ecs.md`, section `bench/prep-monde-cle/`) pose six
questions à ce design :

| Question de la fiche | Réponse | Pourquoi |
|----------------------|---------|----------|
| 1. Rangement des coordonnées signées | **décalé**, comme la maquette (§3.22.1) : chaque champ range sa valeur plus la moitié de sa plage ; jamais le complément à deux | l'ordre du mot devient celui des coordonnées, si bien que des cellules voisines dans le monde le sont dans la table ; le parcours par plage de voisins en dépend |
| 2. La valeur rangée avec la clé | **une plage de blocs, deux `u32` (premier bloc, nombre de blocs), 8 octets**, pas un seul `u32` (§3.22.1) | l'index de §3.19 sert à parcourir un groupe : une plage suffit, sans seconde lecture ; la fiche mesure K1 et K2 avec cette case de 8 octets |
| 3. Jeux de clés et forme d'accès | **la proposition de la fiche est retenue** : jeux S (surface), V (volume), H (hiérarchie), rayon r = 8 cellules, vitesses 0,1 et 2 cellules par pas | à 64 m de côté, r = 8 couvre environ 500 m autour du joueur, la portée de la simulation d'un monde ouvert ; les deux vitesses encadrent la marche et un véhicule rapide |
| 4. K5, les cellules qui entrent et qui sortent | **mesurée et publiée**, comme la fiche le propose ; si la table de hachage gagne sur K5 seul, ce design cherche une combinaison (par exemple une fusion par lot de pas), il ne change pas de structure pour K5 seul | la mise à jour se fait hors du pas (le service des cellules de P6), et l'index se lit bien plus souvent qu'il ne change |
| 5. La mémoire décide-t-elle de Q-MC2 ? | **non** : K2 est publiée ; DEC-130 tranche sur la vitesse ; si la table de hachage gagne la vitesse au prix de plusieurs fois la mémoire, l'amendement le dit et la question va au mainteneur | l'index n'a pas de budget à lui ; ses octets comptent dans `memory.budget_bytes` comme toute réserve du monde (§3.22.8) |
| 6. « Tableau » | **la table triée de §3.19** ; la grille dense reste un **témoin pour information**, pas une candidate | l'index sert tout le monde chargé, creux et sur plusieurs niveaux ; une fenêtre dense qui suit le joueur est une affaire du streaming de P6, qui la bâtira au-dessus de l'index si son propre banc le justifie |

## 13. Écarts, risques, questions ouvertes

### Préparation de la validation sans les mesures (DEC-223, 2026-11-19)

Le mainteneur valide ce design sans attendre ses mesures préparatoires (DEC-223, qui remplace l'ordre
de DEC-107 ; DEC-128, lue avec DEC-130, reste la règle du second tour). Chaque point qui attendait une
mesure porte ici **le défaut que le code prend en attendant**, **le banc qui tranchera** et **la règle
qui choisira** : sauf mention, DEC-103 et DEC-130, l'option plus rapide au-delà du bruit de la règle
commune l'emporte, sans seuil relatif, et dans le bruit le défaut reste. Chaque défaut est un réglage
déclaré, ou une forme cachée derrière une interface interne de la crate (DEC-105) : changer d'option
plus tard est un amendement qui change une valeur ou l'intérieur d'un module, jamais l'API ni le code
du jeu. Aucun nouveau banc n'est lancé avant la validation ; le second tour de `prep-ecs` est fusionné
(`cf32d12`) et attend la série de nuit.

**Points à trancher par la mesure**

| # | Point | Défaut pris en attendant | Banc qui tranche | Règle |
|---|-------|--------------------------|------------------|-------|
| TM-E1 | le rangement des données : le nôtre ou `hecs` (Q-ECS1) | **notre stockage**, codé par L3, derrière la porte interne de §10 (« La porte interne du stockage ») | second tour de `prep-ecs` (A1 à A5, A7, allocations de `hecs` en A4 et A5) | DEC-128 lue avec DEC-130 : `hecs` pris s'il est plus rapide au-delà du bruit sur une opération courante (A1, A2, A3, A7), quelle que soit la taille du gain, sauf combinaison qui garde les gains des deux ; ses gains sur la seule structure (A4, A5) par combinaison ; sinon le nôtre. Une bascule ne touche que `src/storage/**` (§10, porte interne) ; sous `hecs`, l'écriture d'une colonne passe à une tâche à la fois, ce que la règle compte |
| TM-E2 | taille des paquets (Q-ECS2) | `ecs.chunk.l1_fraction` = 0,5 | second tour, B1 | la fraction qu'aucune autre ne bat au-delà du bruit ; dans le bruit, 0,5 |
| TM-E3 | écriture par tranche suivie par défaut (Q-ECS3 (1)) | la tranche suivie (`write_tracked`) est la forme que donne une tranche sans déclaration ; la tranche brute (`write_all`) reste écrite et déclarée par l'auteur | second tour, B2 ; puis `bench/ecs-changement` (L9), qui mesure ce que la tranche suivie fait gagner en aval | la forme dont écrivain plus lecteur aval coûte le moins au-delà du bruit à 1 % et à 10 % ; dans le bruit, la tranche suivie ; en changer est une ligne de `src/query/**` (L4) |
| TM-E4 | forme des marques à quatre niveaux (Q-ECS4 à 1 %) | nos marques (type, colonne, bloc, ligne), dans `src/change/**` (L4) | second tour, A6 à 1 % | si le résumé par colonne d'une bibliothèque gagne au-delà du bruit, combinaison (un résumé de plus) avant tout changement ; dans le bruit, nos marques |
| TM-E5 | forme B et prise du magasin (Q-ECS10, T-ECS-1) | forme B, emprunt du magasin une fois par nœud (`ecs.borrow.per_task` = faux), forme par tâche en repli | second tour (Q-ECS10) ; `prep-ecs-contention` (banc pas écrit) ; banc « emprunts » de `bench/ordonnanceur` | une autre forme seulement si elle gagne au-delà du bruit ; valeur d'un réglage de build |
| TM-E6 | positions : une colonne `[f64; 3]` ou trois (Q-ECS7) | une colonne | second tour, partie C | DEC-130 ; si chacune gagne sur une boucle, la dérivation offre les deux, avec un défaut mesuré |
| TM-E7 | clé de cellule et son index (DEC-217, T-MON-1) | `CellKey` sur 64 bits (6/20/18/20), option `cell-key-128` ; index en table triée (§3.19, §3.22.1) | `prep-monde-cle` (fiche écrite, banc pas écrit) | DEC-217 : confirmée ou changée par amendement ; la table de hachage seulement si elle gagne la vitesse au-delà du bruit ; si elle la gagne au prix de plusieurs fois la mémoire, la question va au mainteneur |
| TM-E8 | les bancs de l'étude, B1 à B9, et `prep-grande-maquette` (fiches écrites, bancs pas écrits) | B1 : TM-E5 ; B2 : chemins par bloc des opérations en masse ; B3 : photo hybride, `ecs.rollback.block_copy_margin` = 1 ; B4 : `group_by` gardé, la phase par clé de groupe ou par colonne d'un octet au choix du module ; B5 : identité entre architectures (une vérification en CI) ; B6 : constat du code machine ; B7 : magasin de paires ; B8 : positions `f64` absolues ; B9 : témoin « `hecs` + nos marques », lu avec TM-E1 ; grande maquette : `GlobalPlacement` gardé pour toute racine | chaque banc nommé | les règles de `etude-p1-ecs.md` §7 lues avec DEC-130 : la forme en place reste, sauf gain au-delà du bruit ; B5 bloque sur un bit d'écart ; B8 et la grande maquette ne rouvrent la forme que par amendement |
| TM-E9 | les autres valeurs marquées `to_measure` ou « à mesurer » de §9, et les bancs annoncés (`bench/ecs-scaling`, `ecs-structure`, `ecs-changement`, `ecs-hierarchie`, `reflect`, `macros-expansion`, L9 ; `bench/ecs-instantane`, L11) | les valeurs écrites | les bancs nommés, après les lots | DEC-130 entre deux valeurs ; un budget absolu manqué est un défaut corrigé avant de rendre (DEC-080) |

**Défauts corrigés le même jour** :

| Défaut | Où | Correction |
|--------|----|------------|
| « aucun lot de code ne part avant » le second tour ; L3 « ne part qu'avec un stockage tranché » ; L3 attend « les réponses de `prep-monde-cle` » ; les bancs de l'étude « avant la porte » | §10, §12, §13, §14 | depuis DEC-223, chaque point a son défaut (ci-dessus) ; plus aucun lot n'attend un banc |
| aucune règle écrite ne bornait ce qu'une bascule vers `hecs` toucherait dans le code déjà écrit | §10 | la porte interne de `src/storage/**`, le bloc logique, les marques à nous, le code généré au-dessus de la porte ; test `public_api_names_no_storage_type` à L3 |

**Ce que les lots en attendent** : L3 écrit la porte interne (ses opérations, §10), la table des
entités et le graphe des archétypes au-dessus d'elle (`src/entity/**`, `src/registry/**`), le bloc
logique et le test
`public_api_names_no_storage_type` ; L4 à L8 n'atteignent le rangement que par la porte ; aucun lot
n'attend plus un banc. Si TM-E1 fait basculer le stockage après L3, l'amendement ne reprend que
`src/storage/**` et ses tests, et la clé `hecs` est écrite par
`core-L0b` (ou par un correctif de la même main, si `core-L0b` est déjà fusionné).

### Quatrième passe d'amendement (2026-11-19) : relecture de cohérence, ce qui a changé, et où

Source : la relecture de cohérence des designs soumis de P1, vérifiée dans le texte. Le design reste
`SOUMIS`.

| Écart | Où | Ce qui change | Test |
|-------|----|---------------|------|
| un pas jamais refermé sur une fin anticipée ou une faute (le monde resterait « dans un pas » et refuserait toute liaison) | §3.9, §4 | `World::abandon_step()` : appelé par le port de fin de `frame.md` sur une faute, sur le worker ; une pause se décide avant que le nœud 1 ouvre le pas | `abandoned_step_leaves_step_state` (L4) |
| forme du nœud S5 (« en parallèle avec `RunningModule::trim` ») | §4, §5, §13 ; L5 | un nœud parallèle par magasin (`trim_nodes`), puis le nœud exclusif de `frame.md` : `World::trim` pour le reste du monde, puis les modules l'un après l'autre | ceux de L5 et de `frame-L3` |
| qui installe quels graphes | §5 | S6 pour le graphe de pas (et de resimulation) ; le conducteur pour le graphe de service et pour les graphes d'une piste qui naît | — |
| ordre d'un pas sans lectures de la frontière ni phase `react` | §3.9 | l'ordre complet de `frame.md` §3.7, deux exclusifs au point d'application de `react` | — |
| `r1-essai` « sans allocation » | §3.9 | c'est C-2 qui prouve l'absence d'allocation, pas l'essai | — |
| `frame.service.budget` | §5 | `frame.service.budget_fraction` | — |
| contre-relecture : nœud 8 « son plan est nul et sauté » | §5, §13 | 8a et 8b rendent `Continue` sans rien à appliquer, les nœuds des magasins ont un plan nul (`frame.md` §3.7) | — |

### Troisième passe d'amendement (2026-11-18) : ce qui a changé, où, et ce qui le tient

Ce qui a été tranché depuis la seconde passe : DEC-185 à DEC-206 ; les familles T-AUD, T-UI, T-MON,
T-EFX et T-JEU de `docs/regles/03-techniques-de-pointe.md` ; les études `etude-audio.md`,
`etude-interface-jeu.md`, `etude-monde-ouvert.md`, `etude-effets-visuels.md`, `etude-code-de-jeu.md`.
P1 prévoit, il ne code pas les chantiers suivants.

| Écart ou décision | Où | Ce qui change | Test ou banc qui le tient |
|-------------------|----|---------------|---------------------------|
| T-MON-1 : clé de cellule | §3.19, §3.22.1, §4, §8, §14 (L1, L3) | `CellKey` (niveau, x, y, z) sur 64 bits, 128 par l'option `cell-key-128`, sans conversion implicite ; genre `cell_key` ; une clé de groupe peut être une `CellKey` | `cell_key_*` (L3) ; `prep-monde-cle` |
| DEC-195, DEC-169, T-MON-5 : origine « cellule déterministe » | §3.8, §3.17.2, §3.22.2, §4, §8, §14 (L5, L10) | `BatchOrigin::Cell { cell, version }` à côté de `Service` et `World` : fonction pure de (empreinte, écart), entrée datée, coupée par comptes, rejouée sans monter le plancher ; la limite « pour P6 » tombe pour ce cas, celle de l'édition en direct reste | `cell_batch_*` (L5, L10), `rollback_refused_when_cell_unavailable` (L10) ; `rollback_never_crosses_a_service_batch` inchangé |
| DEC-192, T-UI-1, T-ECS-2, T-ECS-3 : interface retenue | §3.22.3, §4, §8, §12 | lien ordonné (`ordered`), aspects en composants, `World::changed_rows`, aucun type d'interface prédit, écrans en masse | `ordered_relation_keeps_sibling_order`, `changed_rows_reads_nothing_when_unchanged`, refus `ecs.ui_type_predicted` ; cas « arbre » de `prep-ecs-masse` |
| DEC-196, T-MON-7 : objets générés ; un seul générateur | §3.17.1, §3.20, §3.22.4, §4, §8 | identité = `generated_id(seed, cell, rule, index)`, les quatre mots de `t3dd_math::draw` sur les mêmes valeurs que le tirage de la génération, définie ici (`core.md` y renvoie) ; `Random` appelle `t3dd_math::draw`, aucun second générateur | `generated_id_same_any_machine` (L3) ; `counter_random_matches_fixture` (`core.md`) |
| T-EFX-2, T-EFX-25, T-NON-37, T-AUD-14 : effets et événements de présentation | §3.22.5, §4, §8 | effet = entité (type, graine, pas de naissance), aucune particule ; `#[event(presentation)]` à clé stable rejouée à l'identique | `presentation_event_same_key_after_resim` (L10) |
| DEC-203, T-JEU-3 à T-JEU-6 : code de jeu rechargé | §3.4, §3.17.2, §3.22.6, §4, §8, §9 | regel par nom stable ; champs `saved` en mémoire et migration de `scene.md` ; photo complète sous l'option `full-photo`, sans `rollback`, sa durée comparée à `frame.reload.snapshot_max_permille` (relative au pas) | `reload_same_layout_loses_no_entity` (L6), `full_photo_without_rollback_option` (L10) ; `prep-etat-recharge` (P7) |
| T-UI-9, T-UI-10 : clés de texte | §3.14, §4, §14 (L1) | genre `text_key` : une clé que la localisation résout ; `scene.md` refuse une chaîne littérale dans un tel champ | tests du lecteur (L1) ; `ui_screen_literal_text_refused` (`scene-L2`) |
| DEC-207, DEC-209, `etude-editeur.md` §5 : éditeur | §3.22.7, §14 (L2, L3) | attributs `editor(multi_edit, order, group, category)` ; `export_catalog` hors processus ; plusieurs mondes d'aperçu sans partage d'identités ; `rpds` et `imbl` refusés | `editor_attributes_in_descriptor`, `exported_catalog_*` (L2), `preview_worlds_share_nothing` (L3) |
| DEC-215, T-WEB-3, T-WEB-6 : les deux chemins de l'export web | §3.22.8, §14 (L3, L5), Export web | colonnes et arènes réutilisées sous le budget mémoire par classe d'appareil de `core.md` ; `World::trim` garde la réserve là où la mémoire ne se rend pas ; invariance à zéro worker ; rien pour un jeu natif | `trim_keeps_reserve_when_memory_never_shrinks` (L3), `same_world_zero_workers` (L5) |
| commandes réservées du monde ouvert | §9 | sous-domaines `world.cell`, `world.source`, `world.layer`, `world.seed`, `world.delta` cédés au module `world` de P6 (`commandes.md` §3.18.1) | `reserved_subdomain_refused` (`commandes-L1`) |

**Coût éteint, en un mot.** Un jeu solo livré sans monde ouvert, sans interface retenue, sans effets
et sans rechargeur : un type `CellKey` de 8 octets, une variante d'énumération, un attribut de lien
non pris, aucune option compilée (`cell-key-128`, `full-photo`, `rollback` éteintes).

### Seconde passe d'amendement (2026-11-18) : ce qui a changé, où, et ce qui le tient

Ce qui a été tranché depuis la soumission : DEC-142, DEC-144, DEC-145, DEC-148, DEC-150 à DEC-152,
DEC-154, DEC-172, DEC-174, DEC-176, DEC-180, DEC-181 ; les lignes T-ECS-1 à T-ECS-10, T-PIL-5,
T-PIL-8, T-IO-3, T-IA-8 de `docs/regles/03-techniques-de-pointe.md` ; les parties « P1 » des
études `etude-p1-ecs.md`, `etude-debug.md`, `etude-usages-hors-jeu.md`, `etude-animation.md`,
`etude-pnj-navigation.md`, `etude-physique.md`, `etude-assets-streaming.md` ; la remarque R-b de
la dernière relecture. Le design reste `SOUMIS`.

| Écart ou décision | Où | Ce qui change | Test ou banc qui le tient |
|-------------------|----|---------------|---------------------------|
| DEC-151, T-ECS-2 : liens entre entités | §1, §3.14, §3.18 (nouvelle), §4, §9, §12 | magasin de paires hors archétype, index inverse, nettoyage au point d'application dans l'ordre du nom stable, règle déclarée et réglable ; commandes `entity.relation.*` | `relation_*` ; B7 `prep-ecs-relations` |
| DEC-151, T-ECS-3 : opérations en masse | §3.19, §4, §9, §12 | un enregistrement déplié dans l'ordre de la requête, chemins par bloc ; forme par filtre de `entity.destroy`, `component.add`, `component.remove` | `bulk_*` ; B2 `prep-ecs-masse` |
| DEC-151, T-ECS-4 : groupes par clé | §3.19, §4, §12 | `group_key`, une suite de blocs par clé, `Query::groups` et `Query::group`, `regroup` différé ; l'ordre reste indépendant des blocs | `group_*`, `regroup_same_any_machine` ; B4 `prep-ecs-groupes` |
| DEC-151, T-ECS-8 : `World::extract` | §3.19, §4, §9, §12 | sortie en `CreationBatch`, identités gardées, références remplacées, pendantes et types absents comptés ; `entity.move` (verbe `move` ajouté à `commandes.md` §9.3) | `extract_*` ; `bench/ecs-structure` |
| T-ECS-1 : contention | §3.6, §3.9, §3.21, §9 | version de type lue avant d'être écrite ; emprunt du magasin une fois par nœud par défaut, la forme par tâche en repli (`ecs.borrow.per_task`) | `node_borrow_released_at_finish` ; B1 `prep-ecs-contention` |
| T-ECS-5 : photo par bloc ou par ligne ; photo complète (`etude-physique.md`, `etude-debug.md`) | §3.17.2, §4, §9, §12 | entrées de bloc au-delà d'une part étalonnée ; `capture_full` et `restore_full`, mêmes handles ; commandes `world.rollback.photo.*` | `photo_forms_agree`, `full_photo_*` ; B3 `prep-ecs-photo-grain`, `bench/ecs-instantane` |
| T-ECS-6, DEC-154 : déterminisme entre architectures | §3.20, §3.21, §8, §12 | maths de `t3dd_math` seules dans les systèmes prédits et répliqués, appels de la plateforme refusés par la dérivation ; test de CI sur trois cibles | test de compilation refusée ; B5 `prep-ecs-xarch` (bloquant) |
| T-ECS-7, DEC-154 : SIMD par plateforme | §3.21, §8 | niveau x86-64-v3 livré par le build (`workspace.md`, `core.md`), sans `unsafe` ici | B6 `prep-ecs-simd` (constat du code machine) |
| T-ECS-9 : trois astuces avant `hecs` | §8, §12 | inscrites au second tour de `prep-ecs`, avec le témoin « `hecs` + nos marques » | B9 `prep-ecs-classique` ; second tour de `prep-ecs` |
| T-ECS-10 : contrat de la réflexion | §3.14, §12 | les consommateurs ne lisent que les descripteurs | `handwritten_desc_passes_reader_tests`, `derived_desc_equals_handwritten` |
| R-b : entrée de journal sous l'option dans un lot du socle | §3.8, §4 | l'origine d'un lot passe par l'observateur de structure (`AppliedFrom`) ; L5 n'a plus de code d'option ; L10 inscrit l'observateur qui garde l'entrée | `batch_origin_reaches_observer` (L5), `rollback_never_crosses_a_service_batch` (L10) |
| DEC-145, T-IO-3 : identité d'asset indépendante du chemin | §2 (EX-9, Q-9), §3.3, §3.14, §4 | `AssetId(u128)` (128 bits aléatoires, défini dans `t3dd_base` par `core.md`, réexporté par `identity`), `AssetRef` (genre `asset_ref`, ce que le document écrit), `AssetHandle` (poignée de session, P4) | tests de la réflexion (L1) ; collision et index : P4 |
| DEC-181 : couleurs, unités, temps | §3.14, §4 | `color_space` exigé sur un champ de couleur ; unités photométriques ; genres `rate` et `timecode` (types de `core.md`) | tests de compilation refusée (L2) ; tests du lecteur (L1) |
| DEC-181 : un monde ne tient pas tout un document ; vues multiples | §3.20, §12 | règle de la projection partielle ; contrat d'extraction par vue ; un levier derrière le banc | B3 `prep-grande-maquette` |
| DEC-180 : deux classes d'état d'animation | §3.14, §3.20, §4, §12 | classe A : colonne compacte `predicted`, temps en entiers ; classe B : `cosmetic`, hors photo ; refus à la compilation du graphe | `cosmetic_never_reaches_predicted` ; B5 pour la classe A |
| DEC-172, T-IA-8 : PNJ | §3.12, §3.19, §3.20 | pas d'entités attachées à un PNJ de foule ; colonnes de largeur fixe ; foule ambiante non prédite ; un seul index de cases (les groupes d'un composant de case de P6) | `bench/pnj-photo` (P6d) ; `bench/ecs-instantane` |
| DEC-174, DEC-176 : physique | §2 (EX-24), §3.20 | corps actifs prédits, cas à 100 % par blocs, photo complète ; copies `f32` locales à la cellule | `full_photo_after_full_change` |
| DEC-144 : débogage | §3.6, §3.14 | observateurs qui ne changent rien ; attribut d'affichage de l'inspecteur | `observer_changes_nothing` |
| DEC-152, T-PIL-5, T-PIL-8 | §9 | textes des valeurs réfléchies marqués `untrusted` ; entiers de 64 bits en texte au-delà de 2⁵³ | tests de `commandes.md` |
| DEC-142, DEC-148 : chemins par plateforme | §3.21 (nouvelle) | table capacité, chemin, repli, état | — (chaque ligne nomme le sien) |
| techniques et état de l'art | §8 | lignes T-ECS-1 à T-ECS-10, T-PIL-5, T-PIL-8, T-IO-3, T-IA-8 ; sept lignes d'état de l'art | — |
| plage des positions | §3.12 | **vérifiée, rien à changer** : ±2⁴² unités (4,4·10¹² de part et d'autre de l'origine), pas d'au plus 2⁻¹⁰ ; au-delà de 2⁴³ le pas passe à 2⁻⁹, ce que le design ne promet pas | test d'exactitude à 2⁴² |
| accord avec `frame.md` (seconde passe), §3.16 point 9 : familles de systèmes à cadence et à budget | §3.9, §4, §14 (L6, L10) | champ `family` de la déclaration, attribut `#[system(family = …)]`, refusé sur un système exclusif ; méthode `gate` de `SystemNeed`, lue une fois par le plan ; quota relevé posé par `frame.md` (`StepQuota`) ; curseur dans une ressource du module, prédite si la famille l'est ; phase par clé de groupe ou par colonne d'un octet | `family_gate_plans_zero`, `family_on_exclusive_refused`, `family_rows_same_any_chunk_size` (L6), `family_cursor_rolls_back_with_world` (L10) ; côté `frame.md` : `family_quota_is_recorded_and_replayed` |
| accord avec `frame.md` fini : `FamilyCadence::SubSteps(n)`, `SystemFamily.name` en `NameKey` | §3.9, §4, §8 (T-PHY-2), §12, §14 (L6) | l'exemple de physique gardé et aligné : n passages par pas, chacun sur `dt / n`, n réglage du module relevé quand il change, changements de structure appliqués une fois dans l'ordre des passages ; le nom de famille suit la grammaire de `NameKey` (1 à 31 octets, `base.name_key_invalid`), le doublon est refusé par `frame.md` (`frame.family_duplicate`) ; `ecs.family_name_invalid` retiré | `family_substeps_run_n_times` (`frame-L3`) ; `substep_writes_seen_by_next_pass`, `substep_structural_changes_apply_in_pass_order` (L6) |
| accord avec `frame.md` : contrat de vue | §3.20 | une lecture du monde par pas pour N vues, aucune API du monde ne prend une vue ; ce que compte le test vient du plan des nœuds de publication | `publish_reads_world_once_for_n_views` (`frame-L4`) |
| accord avec `core.md` (seconde passe) : `AssetId(u128)` dans `t3dd_base` | §3.3, §4, §8, §14 (L3) | `AssetId` n'est plus défini ici : `t3dd_ecs::identity` le réexporte ; forme textuelle de 32 chiffres hexadécimaux minuscules ; `AssetRef` et `AssetHandle` restent ici | `asset_id_text_roundtrip` (`core-L1`) ; tests de la réflexion (L1) |

**Ce qui n'est pas repris, et pourquoi.** L'« ordre faible » entre systèmes que l'étude propose
pour L6 (`before_weak`, Bevy 0.20) n'est inscrit dans aucune ligne retenue de
`03-techniques-de-pointe.md` : il n'entre pas, et l'ordonnancement selon les conflits reste
celui de `ordonnanceur.md`. Le témoin « bit sale qui remonte » de Bevy dans `bench/ecs-hierarchie`
(étude, L7) est ajouté aux charges du banc par L9, sans changer la règle de §3.12.

### Multijoueur par défaut (DEC-136, 2026-11-18) : ce qui a changé, et où

Décision du mainteneur (DEC-136, DEC-137) et sa précision du 2026-11-18 : tout est pensé pour
le multijoueur dès P1 ; un jeu solo peut retirer les modules du réseau et du serveur et ne
paie rien pour eux. Sources : `docs/plan/P9-reseau.md`, `docs/plan/P9b-serveurs.md`, l'étude
`docs/references/etude-multijoueur.md`. Le design reste `SOUMIS`.

| Point | Ce qui a changé | Sections touchées |
|-------|-----------------|-------------------|
| deux étages | la **forme** (socle, toujours là, sans coût) et la **mécanique** (option `rollback`, tout son code au seul lot L10 ; option `replication`, une constante lue à l'inscription des types) | §1, §3.2, §3.17 (nouvelle) |
| marques imposées | `replicated` n'impose les marques de ligne qu'avec l'option `replication` ; `predicted` les impose avec l'option `rollback` ; un jeu solo ne les paie pas | §3.2, §3.6, §3.17, §14 (L4) |
| prédiction déclarée | `#[component(predicted)]` (`Copy`, dense, par ligne), `#[resource(predicted)]` (`Copy` ou `RollbackCopy` : capacité fixe, copie sans allocation), `#[system(predicted)]`, commutateur `Predicted` | §3.13, §3.17, §4 |
| photo des seules entités suivies (quatrième et cinquième relectures) | la photo, le cimetière et le retour ne touchent que les entités suivies selon la portée, exactement ce que la rafale rejoue ; test `resim_on_unmarked_world_is_identity` ; marqueur de `replication` lu sous son option | §3.17.2, §12, §14 (L3, L10) |
| bornes des lots du jeu (onzième relecture) | seconde borne en octets (`ecs.apply.world_batch_bytes_per_step`, la plus petite s'applique) ; durée surveillée sans changer la coupe ; entrée de journal sous l'option `rollback` ; limite écrite : une partie éditée en direct ne se rembobine pas avant sa dernière édition | §3.8, §3.17.2, §9, §12, §14 (L5, L9) |
| coupe des lots du jeu (dixième relecture) | un lot `World` se coupe par un compte (`ecs.apply.world_batch_rows_per_step`, `simulation`, jamais d'après la machine), un lot `Service` au budget d'horloge ; origine écrite une fois par application ; `owner` est un `ModuleName` de l'annuaire ; l'étape (e) du nœud 1 applique des lots `Service` | §3.8, §4, §9, §12, §14 (L5) |
| origine des lots et systèmes dérivés (neuvième relecture) | `BatchOrigin` (`World`, `Service { owner }`) marqué par qui applique, gardé par le journal ; seul `Service` fait monter le plancher ; un lot `World` s'applique entier dans un monde qui prédit et se rejoue ; `#[system(predicted, derived)]`, jamais de filtre d'entités (la propagation) ; **limite pour P6** : un monde ouvert qui charge ses cellules par S4 fait monter le plancher à chaque cellule, et le rembobiner demande le chargement daté (DEC-169), à concevoir avec P6 et P9 | §3.8, §3.17.1, §3.17.2, §4, §12, §14 (L5, L6, L7, L10) |
| position monde et chargements (huitième relecture) | `GlobalPlacement` `predicted`, propagation prédite (L7) ; jamais de retour avant un lot de création (`ecs.rollback_before_load`) ; ce que la règle 1 demande à P5 | §3.17.2, §4, §14 (L7, L10, L11) |
| contrôle des enregistrements (septième relecture) | troisième point d'accroche générique à L5 (`RecordCheck`), lu une fois par application, origine donnée par la voie ; branché par L10 en portée `all` ; `Placement` et `ParentLink` `predicted` (L7) ; démonstration rembobinable (L8) | §3.8, §3.17.1, §4, §14 |
| portée du retour | `all` (toute entité qui porte un type `predicted` ou née d'un système `predicted`, sans bit, défaut d'une autorité locale ; règle sur les descripteurs, vérifiée à l'activation et à chaque compilation ; écrivain structurel qui dit ce qu'il touche) ou `marked` (P9) ; coûts et banc pour chaque portée ; commutateur basculé dans la fenêtre : posé, l'état de la veille est rangé ; retiré, l'entité reste suivie jusqu'au plancher | §3.17.2, §4, §12, §14 (L10) |
| filtre des entités prédites | dans le graphe de resimulation en portée `marked`, dans le graphe du pas seulement d'un monde en `remote` : rendre une piste `predicting` ne change pas le jeu | §3.17.1, §14 (L6) |
| autorité (DEC-136, point 4) | `ecs.authority.check` par monde, posé par `World::set_authority_check` (L5) : en `remote`, un système d'autorité n'est pas dans le graphe, la structure et les écritures différées visant une entité d'une autre machine sont refusées au nœud de plan, et les écritures d'un gestionnaire de commande de jeu par l'accès au monde de `PlayCtx` (L8) ; en `off`, une lecture de booléen ; la ligne EX-23 du §3.13 corrigée | §3.13, §3.17, §4, §9, §12 |
| photo et retour | ombre par colonne prédite, nœud de photo par magasin prédit, segments par pas, cimetière, index gelés jusqu'au plancher, `World::rollback_to` ; une entité défaite ne réutilise jamais son handle ; une ligne remise est une écriture ; l'horloge et la file datée sont ramenées par `frame.md` | §3.17, §4, §9, §11 |
| points d'accroche génériques | `require_log_window` (L4), puits des lignes retirées et retenue d'un index (L5), contrôle des enregistrements au nœud de plan (`RecordCheck`, L5, origine d'un enregistrement donnée par sa voie) : la mécanique s'y branche sans que le socle la connaisse, sans boucle entre les lots | §3.17, §4, §14 |
| empreintes par composant | rangées par nom stable et par identité, NaN ramenés à un motif | §3.17, §4, §9 |
| aléa dans le monde | `WorldSeed` (ressource prédite) et `Random`, fonction à compteur sans état | §3.17, §4, §8, §11 |
| plusieurs mondes | contrat écrit et testé, aucune `static` mutable | §3.17, §12 |
| joueurs | `PlayersResource` (table de `commandes.md` §3.16), par monde, au lot L5 | §3.17, §4 |
| compensation de latence | P9 réutilisera les nœuds de photo sur les types spatiaux d'un monde qui fait foi, plus une vue « à l'instant T » | §3.17 |
| réglages | `ecs.rollback.window_ticks` dérivé de `command.play.max_lead_ms` (un seul réglage, borne 4 096) ; `ecs.rollback.max_bytes` global, partagé ; `ecs.authority.check` | §9 |
| preuves | neuf tests et le banc annoncé `bench/ecs-instantane` | §7 (D12, D16), §12 |
| état de l'art, techniques, export | GGRS, Photon Quantum 3, Unity Netcode for Entities, générateurs à compteur ; `T-NET-1` ; export web | §8 |
| lots | `ecs-L3`, `L4`, `L5`, `L6`, `L8` complétés (sans code d'option) ; **deux lots neufs** : `ecs-L10` (la mécanique sous l'option `rollback`) et `ecs-L11` (banc `bench/ecs-instantane`) | §14 ; `docs/plan/P1-lots.md` |

### Réponses du mainteneur (2026-11-17) : ce qui a changé, et où

Réponses aux cinq questions ci-dessous (« Questions pour le mainteneur »), et DEC-116 (cadence
d'un nouveau jeu). Les résultats de `prep-ecs`, mesurés ensuite (2026-11-18), sont la dernière
ligne de la table.

| Réponse | Ce qui a changé | Sections touchées |
|---------|-----------------|-------------------|
| Q1 (DEC-108) : notre ECS en Rust sûr, si le banc confirme sa vitesse | rien : c'était le conseil | — |
| Q2 (DEC-108) : positions en double précision partout | rien : c'était le conseil | — |
| Q3 (DEC-108) : suivi objet par objet par défaut, si son coût reste sous 10 % à l'écriture | rien : c'était le conseil (Q-ECS3) | — |
| Q4 (DEC-114) : au-delà de 10 % sur une opération chaude, le seul stockage est pris à une bibliothèque éprouvée | règle de décision du banc ; candidates pour le seul stockage, ce que la bascule toucherait ; alternatives ; risques ; lots | §3.1, §10 (« Rapide », « Si le seul stockage bascule », « Réversible », « Frontières non Rust »), §11, §12 (Q-ECS1), §13 (risques), §14 |
| Q4, **lectures de l'architecte, confirmées par le mainteneur le 2026-11-18 (DEC-128)** (DEC-114 ne les disait pas) | (a) la même bascule au-delà de 25 % sur un changement de structure ; (b) si aucune candidate admissible ne fait mieux que notre témoin optimisé, notre stockage reste et l'écart est publié ; (c) un tour d'optimisation et une seconde mesure avant la bascule, puis la candidate admissible la plus rapide sur l'opération en cause, si elle n'est pas plus lente de plus de 10 % sur les autres | §10 (« Rapide », « Si le seul stockage bascule »), §12 (Q-ECS1), §13 (risques) ; `docs/plan/P1-bancs-preparatoires/ecs.md` (Q-ECS1) |
| Q5 (DEC-115) : possession partagée d'infrastructure admise à trois conditions ; règle amendée | plus d'écart à la règle ; la part de stockage cite la règle | §3.9 (« La part de stockage »), §7 (D1) |
| `docs/plan/P1-lots.md` §4 (points 2, 7, 9, 13, 18, 19), décisions de l'agent qui conduit le chantier | dépendances nommées par lot (`core-L*`, `ordonnanceur-L3`, `reglages-L1`, `reglages-L4`, `commandes-L1`, `L2`, `core-L7`) ; `ecs-L5` dépend de `commandes-L1` ; `ecs-L8` de `reglages-L4` et de `core-L7`, propriétaire de l'exemple, qui crée la coquille `world_demo/` ; `ecs-L3` déclare dans le manifeste toutes les dépendances de L4 à L8 et dépend de `core-L5` ; clés de `[workspace.dependencies]` écrites par `core-L0` et `core-L0b` seulement (l'inscription I1 par l'agent qui conduit tombe), L2 et L3 attendent `core-L0b` ; renvoi faux aux « `lib.rs` vides du lot L0 de `core.md` » retiré | §14, §3.9 (forme B, bibliothèque), §13 (réponses à `ordonnanceur.md`, point 8) |
| Lecture de conformité courte, point 9 (crates neuves de P1) | la ligne d'`ecs-L3` dit que les six crates neuves de P1 sont attendues par leur lot ; vérifié : le manifeste n'en nomme que deux, `t3dd_collections` (`core-L4`, par L1) et `t3dd_journal` (`core-L5`, déjà dépendance de L3) | §14 (L3) |
| DEC-116 : un nouveau jeu avance 120 fois par seconde | exemple du budget de chargement recalculé à 120 ; `ecs.log.retained_ticks` (`auto`) vaut 32 pas à 120 au lieu de 16 à 60, la même durée (environ 267 ms) ; le plafond `ecs.log.max_bytes` n'est pas atteint plus souvent si les changements suivent le temps, deux fois plus tôt s'ils sont les mêmes à chaque pas (`bench/ecs-structure` le dépassait déjà à 60) ; aucune règle ne change (budgets en fraction du pas, rétention en pas) | §9 (`ecs.apply.batch_budget_fraction`, `ecs.log.retained_ticks`, réglages retirés) |
| **Résultats de `prep-ecs`** (`bench/resultats/P1/prep-ecs.json`, commit `4979a19`, Rust 1.100.0, 2026-11-18, machine pas au repos ; règles de la demande appliquées) | **Q-ECS1** : notre témoin est hors du seuil de DEC-114, au-delà du bruit (lecture par handle 1,85 à 2,37 fois `hecs`, parcours à 4 000 000 d'entités 1,6 à 1,8 fois) : DEC-114 s'applique, `hecs` est la candidate ; le tour d'optimisation et la seconde mesure avant la bascule, décidés ensuite (question 6 (a), DEC-128) ; la pose de la classe en A7 est gardée dans le verdict (dans le bruit, sans effet) ; **Q-ECS3** : `ecs.change.default_tracking = chunks`, marques de ligne d'office pour les types répliqués, spatiaux et `authored` ; **Q-ECS7** : positions `f64` en une colonne ; **Q-ECS8** : budget de dérivation = `serde`, 11,1 ms par type ; **Q-ECS11** : `ReduceInOrder` par paires, niveau par niveau, identique au bit près et 7 fois plus rapide qu'une somme en suite ; **Q-ECS5, Q-ECS6** : rien ne change pour `ordonnanceur.md` ; **Q-ECS4** à 0 % : 0,77 ns pour 10⁶ entités ; **Q-ECS9** publié ; **dans le bruit, défaut écrit gardé** (question 7) : fraction ½ (Q-ECS2), tranche suivie (Q-ECS3 (1)), forme des marques à 1 % (Q-ECS4), forme B (Q-ECS10) ; deux questions nouvelles au mainteneur (6 et 7), répondues (a) le 2026-11-18 (DEC-128, ligne suivante) ; demandes à `frame.md` et `ordonnanceur.md` ci-dessous | en-tête, §1, §2 (Q-12, EX-24, Q-16), §3.4, §3.5, §3.6, §3.8, §3.9, §3.11, §3.12, §6.1, §6.6, §7, §8, §9, §10, §11, §12 (« Résultats »), §13, §14 ; `docs/plan/P1-bancs-preparatoires/ecs.md` |
| **Réponses du mainteneur aux questions 6 et 7 (2026-11-18, DEC-128)** | conseil suivi, (a) et (a) : un second tour de `prep-ecs` après correction de la maquette, puis `hecs` si l'écart reste au-delà de 10 % sur une opération courante ou de 25 % sur un changement de structure, sinon le nôtre ; les quatre points dans le bruit gardés et remesurés ; lectures (a), (b), (c) de Q-ECS1 confirmées ; consigne du second tour écrite dans la demande ; le design attend ce second tour pour être représenté (DEC-107) | en-tête, §3.1, §3.5, §10 (« Rapide »), §11, §12 (« Résultats », second tour), §13 (questions 6 et 7, risques, ce qui attend), §14 ; `docs/plan/P1-bancs-preparatoires/ecs.md` (« Second tour (DEC-128) ») |
| **DEC-130 (2026-11-18) : tout gain lisible compte, plus de seuil de 10 % ni de 25 %** | DEC-114 et DEC-128 relus : `hecs` est pris s'il est plus rapide au-delà du bruit sur une opération courante, quelle que soit la taille du gain, sauf si une combinaison garde les gains des deux ; la lecture (a) perd son seuil de 25 %, les gains sur la structure se traitent par combinaison ; au premier tour, T1 est derrière au-delà du bruit sur 10 lignes courantes (6 sous l'ancienne lecture), devant sur aucune ; les seuils relatifs des autres règles (5 %, 10 %, 90 %, 1,3 fois, 1 %, 1,5 fois) retirés et chaque règle relue (§12, « Ces règles, lues avec DEC-130 ») ; Q-ECS7 rouvert (trois colonnes gagnent la distance à 65 536, au-delà du bruit) et remesuré au second tour ; la vérification de `bench/ecs-hierarchie` lue sans marge ; budgets absolus gardés (1 µs à 0 %, budget de `serde`, C-1, C-2, C-4) ; deux risques (§13) | §3.1, §3.5, §3.9, §3.12, §9, §10 (« Rapide », lectures (a), (b), (c)), §11, §12 (règles, résultats, second tour), §13 (réponses, risques, question 6), §14 ; `docs/plan/P1-bancs-preparatoires/ecs.md` (« Second tour (DEC-128) ») |

### Demandes nées de `prep-ecs` aux autres designs

| À | Demande | Pourquoi |
|---|---------|----------|
| `frame.md` (§3.9, extraction) | déclarer `tracking = rows` sur les types qu'il filtre ligne par ligne par `AnyRowsChanged` et qui ne sont ni répliqués, ni spatiaux, ni `authored` au sens du §3.6 (`LatePresented`, `CpuInterpolated`) ; `GlobalPlacement` est suivi par ligne d'office | `ecs.change.default_tracking` vaut `chunks` (Q-ECS3, partie 2) : sans déclaration, son filtre verrait tout le bloc changé |
| `ordonnanceur.md` (§3.7, §9, §12) | information, rien à changer : `task.min_blocks_per_batch` garde 1 (Q-ECS5 : 8 blocs à 16 Kio, 1 à 256 Kio, dans le bruit) ; plages contiguës (Q-ECS6 : entrelacement 0,87 à 1,15 fois, dans le bruit) ; emprunts de la forme B dans le bruit, seuil de 1 % à vérifier sur son banc « emprunts » sur une machine calme (Q-ECS10) | les questions Q-ECS5, Q-ECS6 et Q-ECS10 sont des informations pour lui |

### Seconde passe (2026-11-17) : ce qui a changé, et où

Après la relecture de l'agent qui conduit le chantier, DEC-105 et la lecture des brouillons
de `ordonnanceur.md`, `frame.md` et `reglages.md`.

| Point | Ce qui a changé | Où |
|-------|-----------------|-----|
| A1 taille de bloc | `auto` : une fraction du cache L1 de données des cœurs de frame, lu sur la machine ; la mesure tranche la fraction | §3.5, §9 |
| A2 invariance | la clé d'ordre porte sur le rang de bloc et la ligne dans le bloc, jamais sur le lot ni le worker, et l'ordre qu'elle donne ne dépend pas de la taille des blocs ; les handles des entités créées sont donnés à l'application ; somme de flottants par paires alignées sur les rangs de ligne ; test à deux tailles de bloc, 1, 2, 3, 8, 64 participants et dix graines de mélange | §3.3, §3.8, §3.16, §12 |
| A3 cadence supposée | budget de chargement en fraction du pas ; rétention du journal en pas | §3.8, §3.6, §9 |
| A4 machine de mesure | règles pour N workers et une très petite ou très grosse machine ; page d'index qui suit la page mémoire | §6.4, §3.5, §9 |
| A5 un seul découpage | l'ordonnanceur découpe ; deux réglages du monde retirés | §3.7, §9 |
| B1 sections exclusives | nœuds exclusifs dans le graphe du pas (R1) ; tampons dans le monde ; ce qui reste au conducteur ; sans ordonnanceur | §3.8, §3.9, §5, §4 |
| B2 boucle vectorisée | tranches suivies (comparaison et sélection sans branche), suites allumées sous `Enabled<T>` ; tranche brute seulement déclarée | §3.6, §3.7, §12, Q-ECS3 |
| B3 coût d'un pas immobile | une version par type, lue d'abord ; budget revu | §3.6, §6.5 |
| B4 propagation | table de hiérarchie en ordre de parcours ; deux formes au seuil mesuré ; banc annoncé | §3.12, §12 |
| B5 cisaillement | placement global affine | §3.12, §4 |
| B6 clés de type | locales au processus ; empreintes par noms stables | §3.4, §3.13, §3.16 |
| B7 une seule dérivation | formats `serde` pilotés par la réflexion, proposés aux trois designs | §3.14 |
| B8 `Structural` | précisé | §3.9 |
| B9 l'auteur d'un jeu | paramètres en vrais types ; alias, fonctions auxiliaires, regroupements, erreurs, test d'un système seul | §3.9, §4, §6.6 |
| Accord avec `ordonnanceur.md` (`7a8bf74`) : possession partagée | tenue par le nœud, prise à la liaison du graphe (temps 2 de `ordonnanceur.md` §3.7) ; `TaskContext::input()` disparaît ; nœud exclusif et `run_graph_owned` fournis | §3.8, §3.9, §13 |
| … : découpage | l'ordonnanceur seul ; aucune taille minimale de lot connue du monde ; le plan peut donner le nombre de lignes occupées | §3.7, §3.9 |
| … : ordre des changements différés | rang de bloc, jamais rang de lot ; voies par participant, sortie rangée par bloc lue dans l'ordre, sans tri ni fusion | §3.8, §6.1, §11 |
| … : `WorkerLocal` et `BlockOutput` | le contrat entre dans la documentation ; ce que chaque nœud du socle utilise ; somme de flottants par arbre aligné sur les rangs de ligne, `REDUCTION_ROWS` retirée | §3.8, §3.9, §3.12, §9, §11 |
| … : même worker, groupes de cache | promesse retirée ; conçue pour Linux et Windows seulement, par `task.range_affinity` | §3.5, §6.4 |
| … : `NodeRank`, `shuffle_seed`, `atomic_refcell` par son L0 | acceptés | §3.6, §12, §14 |
| `commandes.md` (`1125d30`) et `core.md` (`428e254`) | valeur de départ d'un type d'argument et `field_mut` par rang donnés ; graine réfléchie unique dans `t3dd_reflect` ; acceptations de `core.md` notées, `Mat3` encore attendu | §3.14, §13 |
| Tour d'accord final : graphe du pas | phases `boundary`, `simulate`, `react`, `publish` ; propagation en `react` ; fabrique des nœuds d'application par point | §5, §3.12 |
| … : « le pas a-t-il écrit ? » | `World::written_in`, en O(types écrits), sans compteur partagé ; version de type écrite seulement si une ligne a changé ; `change_counter` et le compte de lignes marquées par bloc retirés | §3.6, §4, §5 |
| … : commandes des systèmes | `DeferredWriter::send` (le paramètre `Deferred` est renommé), même clé ; `drain_sent_commands` au nœud 1 du pas suivant ; commande interdite refusée à la compilation | §3.8, §4 |
| … : un seul lecteur de valeurs | `ReflectReader` à événements dans `t3dd_reflect`, adaptateurs `serde` en option ; alias de variantes | §3.14, §4 |
| … : `scene.md` | colonne détachée, `CreationBatch` à sections, handles réservés et groupes, `EntityHandle::DANGLING`, `ObjectLink`, index qui refuse, préfixe de module vérifié ; réservation en bloc dans un nœud exclusif | §3.3, §3.4, §3.8, §3.15, §13 |
| … : réglages | `SettingsPublisher` implémenté par le monde, étape 1c ; colonne « Machine » dans la table ; `ecs.log.retained_ticks` en pas | §3.1, §3.10, §9 |
| … : `WorldAccess` | accès aux ressources par fermeture, pas par référence nue (raison écrite) | §3.16, §13 |
| … : cisaillement publié | décomposition la plus proche et bit « cisaillé » en P1 ; forme matrice au rendu (P3) | §3.12 |
| Relecture de conformité : événements pilotables (B1) | `world.event.list`, `world.event.read`, `world.event.add` ; compteurs dans `world.status` ; sujet `world.identity_refused` | §3.10, §9 |
| … : possession partagée (M1) | `StorageShare` opaque sans `Clone`, prise hors d'un pas seulement, comptée ; `World::cells` retiré ; ligne D1 corrigée ; question 5 | §3.9, §4, §7, §13 |
| … : lots (M2) | identités et empreintes à L3 ; observateur de structure pour la table de hiérarchie ; lots en suite ; tests et coquilles attribués | §14 |
| … : journal (M3) | un segment par pas, jamais coupé dans un pas ; `ecs.log.max_bytes` dérivé de la mémoire permise ; `retained_ticks` = 2 × `max_backlog_ticks` ; provenances | §3.6, §6, §9 |
| … : valeurs supposées (M4) | `parallel_min_moves` retiré (l'ordonnanceur décide sur `WorkPlan`) ; propagation choisie par coûts étalonnés au démarrage ; repli de cache en constante nommée | §3.5, §3.8, §3.12, §9 |
| … : noms | identifiants repris d'une autre bibliothèque renommés (table ci-dessous) ; « (Actor) » retiré | partout |
| … : mineurs | tests nommés ; C-10 au plan de mesures ; question 4 selon DEC-083 et DEC-086 ; `serde` à l'exécution ; `syn` avec `full` ; alignement par `CacheAligned` ; tailles recalculées ; contradictions levées ; `reserve_entities` sur une tranche fournie ; `shipyard` aux alternatives ; commutateur qui marque la ligne | §3.3, §3.5, §3.6, §3.10, §10, §11, §12, §13 |
| Tour de clôture | `WorldRead` et `WorldAccess` par `World`, `StorageReadView`, `BoundaryReadsResource` ; règle d'étalement de l'ordonnanceur pour les nœuds de magasin ; étalonnage de la propagation sur des workers de frame ; `World::trim` au nœud S5 avec `ResourceDecl::trim` ; lot de service au lieu du « point de service du conducteur » | §3.8, §3.12, §3.16, §4, §5, §13 |

**Noms à nous** (relecture de conformité, tranché par l'agent qui conduit le chantier : un terme
générique du métier reste permis — `World`, `Entity`, `Component`, `Resource`, `Query`,
`System`, `With`, `Without`, `Reflect` au sens de « réflexion » ; une tournure propre à une
autre bibliothèque ne l'est pas). Les autres designs qui citent l'ancien nom s'alignent :

| Ancien nom | Nouveau nom | Pourquoi |
|------------|-------------|----------|
| `EntityRef` | `EntityHandle` | `EntityRef` est un type de `bevy_ecs` (une vue en lecture d'une entité), autre chose que notre handle |
| `ChildOf` | `ParentLink` | composant de hiérarchie de `bevy_ecs` |
| `Res<T>`, `ResMut<T>` | `ResourceRead<T>`, `ResourceWrite<T>` | paramètres de `bevy_ecs` |
| `QueryData`, `QueryFilter` | `RowAccess`, `RowFilter` | traits de `bevy_ecs` |
| `SystemParam`, `#[derive(SystemParams)]` | `SystemNeed`, `#[derive(SystemNeeds)]` | trait et dérivation de `bevy_ecs` |
| `run_system_once` | `run_system_alone` | méthode de `bevy_ecs` |
| `Changed<T>`, `Added<T>`, `Removed<K>` | `RowsChanged<T>`, `RowsAdded<T>`, `RowsRemoved<K>` | filtres de `bevy_ecs` |
| `Spawned`, `Despawned` (filtres du journal) | `Created`, `Destroyed` | vocabulaire « spawn » de `bevy_ecs` |
| `Mut<T>` | `TrackedMut<T>` | type de `bevy_ecs` |
| `EventReader<E>`, `EventWriter<E>` | `EventInbox<E>`, `EventOutbox<E>` | paramètres de `bevy_ecs` |
| `SpawnBatch`, `World::spawn_batch` | `CreationBatch`, `World::apply_creation_batch` | méthode de `bevy_ecs` |
| `spawn_now`, `despawn_now` ; `DeferredWriter::spawn`, `despawn` ; enregistrements `Spawn`, `Despawn` | `create_now`, `destroy_now` ; `create`, `destroy` ; `Create`, `Destroy` | vocabulaire « spawn » |
| `ReflectRef` | `BorrowedValue` | type de `bevy_reflect` |
| `Deferred` (paramètre) | `DeferredWriter` | déjà au tour d'accord : `Deferred` est aussi une bande de `ordonnanceur.md` |
| `SystemInput`, `#[derive(SystemInputs)]` (nom de la relecture précédente) | `SystemNeed`, `#[derive(SystemNeeds)]` | seconde lecture de conformité : `SystemInput` est un trait de `bevy_ecs` |
| `apply_deferred_now` | `write_queued_now` | `apply_deferred` est un nom de `bevy_ecs` |
| `ReflectSer` | `ValueToSerde` | `ReflectSerializer` de `bevy_reflect` en est trop proche |
| `AttachedTo` (nom de la relecture précédente) | `ParentLink` | trop proche du vocabulaire d'attache du moteur de référence |

**Seconde lecture de conformité (`d2e5430`).** B1, M1, M3 et M4 confirmés corrigés. Restaient :
deux tests de la part de stockage rattachés à tort à L3 — `storage_share_not_in_step` passe à L4
(le monde ne sait qu'il est dans un pas qu'avec `written_in`), `storage_shares_released_with_graph`
à L6 (il lui faut un graphe et des nœuds) ; trois restes de texte (« empreintes » au contenu de L8,
« références locales » à celui de L5, « seul `ecs.chunk.target_bytes` est dérivé » alors que
`ecs.log.max_bytes` l'est aussi, `Added` pour `RowsAdded`) ; et quatre noms, tranchés par l'agent
qui conduit le chantier (table ci-dessus, quatre dernières lignes) : `SystemNeed`,
`write_queued_now`, `ValueToSerde`, `ParentLink`.

**Alignement sur la suite des graphes (`ordonnanceur.md` §3.7, troisième lecture de conformité).**
La prise des parts suit les trois temps compilé, **lié**, installé : `World::storage_binding()`
remplace `World::share_storage()` (retirée de l'API publique) ; `StorageBinding::share()` est la
seule voie vers une part ; un pas ne s'ouvre pas tant qu'une liaison vit ; les tests suivent
(§3.9, §4, §12, §14).

**Identité réservée avant le monde (dernière lecture de conformité, `1773564`).** La comparaison
d'identité à la liaison empêchait une piste de naître : ses graphes sont compilés avant que S2
crée son monde. L'identité se réserve donc avant lui (`WorldId::reserve`, `ReservedWorldId`,
`World::with_reserved_id`), §3.9, §4, §12, §14.

### Écarts au brief et aux règles

| Écart | Coût | Raison |
|-------|------|--------|
| Le stockage n'est pas une table par archétype qui porte toutes ses colonnes : les entités sont groupées par archétype, chaque type de composant a son magasin (§3.5) | un accès de plus par lecture par handle ; une méthode par magasin pour déplacer une entité ; mesurés par `prep-ecs` (§12) : la lecture par handle du témoin coûte 1,85 à 2,37 fois celle de `hecs`, ce qui fait jouer DEC-114 (question 6) ; l'ajout et le retrait restent à 25 % près | emprunts au grain du type déclaré, application parallèle par magasin, et la forme A laissée ouverte |
| La hiérarchie et le placement vivent dans `t3dd_ecs` (module `spatial`) | une crate du socle un peu plus grande | tout le moteur les lit ; une crate de plus ne servirait pas D14 |
| `t3dd_ecs` dépend de `t3dd_tasks`, `t3dd_command` et `t3dd_settings` (couche 1) | ordre de compilation | nœuds et contexte de tâche, commandes, réglages ; aucun cycle (§3.1) |
| Dépendances tierces : `atomic_refcell` (exécution), `serde` sans dérivation (optionnelle, `t3dd_reflect`), `syn` 3, `quote`, `proc-macro2` (compilation, déjà dans l'arbre) | deux bibliothèques sans dépendance propre | tâches `'static` de l'ordonnanceur ; formats éprouvés sans seconde dérivation |
| Des implémentations sur des n-uplets jusqu'à 8 (`RowAccess`) | du code généré à la compilation, borné | les paramètres de système sont de vrais types (B9) ; mesuré par `bench/macros-expansion` |

### Risques

- **Le Rust sûr trop lent** sur une opération chaude (Q-ECS1) : **le risque s'est réalisé** pour
  le témoin tel qu'il est (§12) : lecture par handle 1,85 à 2,37 fois `hecs`, parcours de très
  grands archétypes 1,6 à 1,8 fois, au-delà du bruit, sur une machine chargée. L'issue est
  tranchée (DEC-114, lue avec DEC-130) : le seul stockage serait pris à `hecs` (§10) ; le tour
  d'optimisation qui la précède est décidé par le mainteneur (question 6 (a), DEC-128). Ce qui
  reste à craindre : que le second tour, sur une machine aussi chargée, ne sorte pas mieux du
  bruit que le premier ; le moyen est de le lancer à un moment calme. Et, depuis DEC-130, qu'il
  ne reste plus de marge : un gain de `hecs` de quelques pour cent au-delà du bruit, sur une
  seule ligne courante, fait basculer ; un bruit plus petit sur une machine calme rend lisibles
  des écarts plus petits, dans les deux sens. Moyen : la combinaison (reprendre l'idée qui gagne)
  avant la bascule, que le second tour essaie déjà.
- **Des résultats partagés** (DEC-130) : si, au second tour, chacun gagne au-delà du bruit sur des
  lignes différentes, la règle ne choisit pas seule ; il faut concevoir une combinaison qui garde
  les deux gains, ce qui prend un amendement de plus, présenté au mainteneur (DEC-128 ; depuis
DEC-223, après la validation, le code partant sur notre stockage, TM-E1).
- **La bascule du stockage elle-même**, désormais probable. Avec `hecs`, une colonne qui grandit
  est recopiée entière : un pic au moment où un archétype dépasse sa capacité (D15). Moyen :
  capacité réservée au chargement, pire temps publié par `bench/ecs-structure`. Et les marques
  de changement, tenues par nous à côté de colonnes qui ne sont pas à nous, doivent suivre
  chaque déplacement de ligne : le modèle naïf de L5 et `same_world_any_machine` le vérifient ;
  avec le suivi par bloc par défaut (Q-ECS3), ces colonnes parallèles sont plus rares (types
  répliqués, spatiaux, `authored`, déclarés `rows`), mais les blocs de marques n'ont plus de blocs de données
  en face : ils se rangent par plages de lignes de la colonne de `hecs`, de la taille de la règle
  du §3.5. **Zéro allocation non prouvé** : le banc a compté le tampon de commandes de `hecs`
  (4 allocations et 1 réallocation par entité changée en A4, en régime établi), que la bascule
  n'emploierait pas, mais pas ses `insert` et `remove` directs, par lesquels nos voies
  appliqueraient les changements ; s'ils allouent (un ensemble de colonnes ou une arête
  d'archétype construits à chaque déplacement), C-2 tombe. Moyen : ce compte est demandé au second
  tour (`insert`/`remove` directs de `hecs`, compteur d'allocations, A4 et A5), et, si la bascule a
  lieu sans second tour, un test d'allocation à L5 (`apply_plan_allocates_nothing` sur le stockage
  de `hecs`) avant tout autre lot. Si aucune candidate admissible ne comble l'écart, notre stockage
  reste et l'écart est publié (lecture de l'architecte, confirmée par DEC-128, §10).
- **Le suivi par bloc par défaut** (Q-ECS3) : un lecteur aval qui voulait la ligne et ne l'a pas
  déclarée voit tout le bloc changé et travaille plus, sans faute de résultat. Moyen : marques de
  ligne d'office pour les types répliqués, spatiaux et `authored` ; demande à `frame.md` pour ses deux
  ensembles (§13) ; `component.list` montre le marquage de chaque type.
- **Le nœud exclusif** est maintenant fourni par `ordonnanceur.md` (§3.7, §3.8) et essayé
  (`r1-essai`) ; le risque qui reste est son coût par pas (quatre barrières au moins), mesuré
  par le banc « un pas » de `ordonnanceur.md` et par `bench/ecs-structure`.
- **La ligne du compteur d'emprunt d'un magasin** est partagée par toutes les tâches qui
  touchent ce type ; sur une très grosse machine, des centaines de lots la font passer d'un
  cœur à l'autre. Moyen : `task.min_blocks_per_batch` assez grand, et le banc « emprunts » de
  `ordonnanceur.md` ; `prep-ecs` Q-ECS10 n'a rien pu lire hors du bruit (§12 : au plus 0,6 % à
  4 000 000 d'entités, 5 à 10 % en médiane à 16 Kio par bloc) ; dès que ce coût est lisible
  au-delà du bruit (DEC-130, plus de seuil de 1 %), la prise du magasin passe au nœud (une fois par exécution, comptée par un compteur que
  le dernier lot rend), par amendement.
- **Le nombre de voies différées** suit le nombre de participants, donc la machine : une voie
  de plus quand la règle des workers en ajoute un (une allocation, comptée, une fois, au point
  de service). La sortie rangée par bloc grandit avec le nombre de blocs d'un plan, sans
  allocation sous sa capacité gardée (`ordonnanceur.md` §3.18).
- **Le plan séquentiel** devient le goulot quand des centaines de milliers de changements
  tombent dans le même pas. Moyen : `bench/ecs-structure` publie sa part ; au-delà de la moitié
  du temps d'application, un plan découpé par archétype source se conçoit par amendement.
- **L'explosion du nombre d'archétypes** : commutateurs et magasin par clé pour les états,
  avertissement au-delà de `ecs.archetype.warn_tail_fraction` de mémoire vide, `world.archetype.list`.
- **La table de hiérarchie** se reconstruit, pour un arbre, à chaque rattachement ou
  détachement dans cet arbre : un jeu qui rattache sans cesse dans un très grand arbre paie la
  taille de l'arbre. Moyen : le banc `bench/ecs-hierarchie` ajoute cette charge ; si elle
  pèse, la reconstruction se limite au sous-arbre déplacé, par amendement.
- **Le niveau « textes » absent d'un jeu livré piloté par `link`** : le projet choisit (réglage
  de build) ; `commandes.md` l'a accepté, son catalogue le dit (`texts: "absent"`).

### Réponses aux attentes des autres designs

Lues sur `develop` le 2026-11-17, puis au tour d'accord final (page de l'agent qui conduit le
chantier, treize points) : `frame.md` (`55080b6`) §3.7, §3.9, §3.10 et §13 ; `ordonnanceur.md`
(`7a8bf74`) §13 ; `reglages.md` (`89b2829`) §13 ; `commandes.md` (`1125d30`) §13 ; `core.md`
(`428e254`) ; `scene.md` (`26b08a8`) §13.

**`frame.md`** (seconde passe et tour d'accord)

| Attente | Réponse |
|---------|---------|
| 1. Le monde est une valeur possédée, `Send`, déplaçable, sans état global ; plusieurs mondes | **acceptée** : `World` (§4) ; les nœuds tiennent une part du stockage, prise à la liaison de leur graphe (§3.9) ; le monde se déplace dans le lot avec elle |
| Graphe du pas : phases `boundary`, `simulate`, `react`, `publish` ; la fabrique des nœuds d'application | **acceptée** (§5) : les systèmes déclarent leur phase (défaut `simulate`) ; la propagation et les réactions sont en `react` ; `apply_nodes(world, point)` fabrique la suite plan ▪ → magasins → entités et journal ▪ pour chacun des deux points d'application (après `simulate`, après `react`) ; sans rien à appliquer au second, ses deux nœuds exclusifs rendent `Continue` aussitôt et ses nœuds de magasins ont un plan nul |
| (a) `World::written_in(versions du pas, nœuds exécutés)`, en O(colonnes écrites), sans compteur partagé pendant les tâches | **acceptée, mieux** : en O(**types** écrits par les nœuds exécutés), à partir des versions de type (§3.6) ; une version de type n'est écrite que par une tâche qui a vraiment changé une ligne, sur la ligne de cache du compteur d'emprunt qu'elle a déjà prise ; `change_counter` disparaît |
| (b) rien pour l'extraction : les voies remplacent le compte par tranche | **acceptée** : le compte de lignes marquées par bloc est retiré (§3.6) ; les tâches d'extraction lisent les marques de `GlobalPlacement` et écrivent dans le `BlockOutput` du nœud de publication ; le bilan échange les cases contre les voies (§3.9, tableau « Réduire en parallèle ») |
| (c) `DeferredWriter` porte aussi les commandes des systèmes | **acceptée** (tour d'accord, point 5) : `DeferredWriter::send`, même clé ; lues au nœud 1 du pas suivant par `World::drain_sent_commands`, dans l'ordre de la clé (§3.8). Le nom du paramètre devient `DeferredWriter` (il s'appelait `Deferred`, qui est aussi le nom d'une bande de `ordonnanceur.md`). **À aligner chez `frame.md`** : son §3.7 écrit encore « un tampon par plage de parcours, possédé par l'état du système, fusion des k listes triées » ; la forme retenue est celle de §3.8 ici (voies par participant et cases par bloc, dans le monde ; ni tri ni fusion) |
| (d) la fabrique des nœuds d'application | **acceptée** : ci-dessus |
| (e) la propagation écrit `GlobalPlacement` avec `set_if_changed` | **acceptée** (§3.12) |
| `ecs.log.retained_versions` exprimé en pas | **acceptée** : `ecs.log.retained_ticks`, `machine = none` (§9). **Changé depuis le tour d'accord** (relecture de conformité, M3) : le défaut n'est plus 128 pas sans provenance, mais `auto` = 2 × `frame.sim.max_backlog_ticks` (un lecteur hors du pas passe au moins une fois par lot), borné par une mémoire `ecs.log.max_bytes` dérivée de `memory.allowed_bytes` ; et le pas en cours n'est jamais coupé. Avec les défauts de `frame.md` (`max_pending_ticks` = `max_backlog_ticks`), c'est la valeur que `frame.md` proposait (2 × `max_pending_ticks`) |
| Personne ne garde le placement précédent | **acceptée** : la règle « dernier publié » de son interpolateur suffit (son §3.9) ; le monde ne garde rien |
| 3. Activation des systèmes : `SimClock` « à chaque pas », `WakeAt`, sinon « sur changement » | **acceptée** (§3.6) ; `SimClock` n'est pas comptée par `written_in` |
| 4. Type de la transformation, téléportation | **acceptée avec un changement** : placement global affine ; une ligne cisaillée est publiée par sa décomposition la plus proche, avec un bit « cisaillé » dans ses drapeaux, et comptée ; la forme matrice exacte est au rendu (P3) (§3.12). Téléportation : un bit par ligne de `Placement`, effacé après publication |
| 5. Tampons différés appliqués au point d'application ; même ordre | **acceptée** (§3.8) |
| 6. Aucun système de simulation ne reçoit le temps réel | **acceptée** |
| 7. L'étape `trim` du monde | **acceptée** : dans le lot de service (`frame.md` §3.8), un nœud parallèle par magasin (`trim_nodes`), puis le nœud exclusif qui appelle `World::trim` pour le reste et vide les modules l'un après l'autre (forme alignée le 2026-11-19) |
| §3.4 : qui crée un monde et sa piste | **tranché chez lui** (`scene.open {into: new_track}`, piste créée au lot de service) ; ce design fournit `World::new` et ne déclare pas de `world.create` |

**`ordonnanceur.md`**

| Attente | Réponse |
|---------|---------|
| 1. Systèmes en `FrameTask` `'static` : « plan » = nombre de morceaux (0 si rien n'a changé), « run » = une plage | **acceptée** : un élément est un bloc de la requête (§3.7, §3.9) ; la part du stockage est tenue par le nœud, prise à la liaison du graphe (son §3.7 ; aligné en §3.9) |
| 2. Emprunts vérifiés à l'exécution, sans attente, `atomic_refcell`, granularité choisie par le monde | **acceptée** : magasin en partagé, bloc en exclusif ou partagé (forme B, §3.9) |
| 3. `AccessSet` sur des identifiants attribués par l'ECS ; changements structurels hors de toute exécution de graphe | **acceptée pour les accès** (les clés de type, §3.4) ; **remplacée pour l'application** par la direction R1 : l'application se fait **dans** le graphe du pas, par des nœuds exclusifs et un nœud par magasin (§3.8) ; le **nœud exclusif** est fourni (son §3.7, §3.8) |
| 4. `bench/ecs-scaling` relève la classe de chaque participant | **acceptée** (§12) |
| 5. Un module éteint ne fournit aucun nœud | **acceptée** (§3.2) |
| Réglages de découpage | **un seul découpe : l'ordonnanceur** (`task.min_blocks_per_batch`, `task.batches_per_participant`) ; les réglages de découpage du monde sont retirés (point A5) ; le monde ne connaît pas de taille minimale de lot, il peut donner le nombre de lignes occupées du plan (§3.9) |

Ses réponses de seconde passe (son §13, « Attendu de `ecs.md` », neuf points), et ce que ce
design en fait :

| Sa réponse | Ici |
|------------|-----|
| 1. Possession partagée de `WorldCells` tenue par le nœud, prise à sa construction | **alignée, puis précisée** (suite des graphes, troisième lecture de conformité de `ordonnanceur.md`) : prise à la **liaison** du graphe, dans le lot de service, par `StorageBinding` ; §3.9 (« Le nœud généré », tableau de la forme B) ; plus rien n'y passe par la boucle des workers |
| 2. Graphe depuis `SystemDecl`, rangs comme versions (`NodeRank`) | **accepté** : §3.6 ; la base du pas avance du nombre de nœuds du graphe joué, donc les versions restent croissantes quand le graphe est recompilé |
| 3. `task.access_conflict` ; rien ne tourne pendant l'application, encadrée par les barrières « plan » et « entités et journal » | **accepté** : §3.8 |
| 4. Même worker pour la même plage, groupes de cache : refusés sous macOS ; `task.range_affinity` sous Linux et Windows | **accepté** : la promesse est retirée de §3.5 et de §6.4, qui l'écrivent comme conçue pour Linux et Windows seulement, par son réglage |
| 5. Portée sûre sans allocation : non offerte en P1 | **accepté** : la forme A reste ouverte, rien n'en dépend (§3.9) |
| 6. Systèmes `exclusive` en nœuds exclusifs, `&mut World` par l'entrée | **accepté** : §3.9 ; `TaskContext::input()` disparaît de ce design |
| 7. `task.test.shuffle_seed` | **accepté** : le test d'invariance (§12) le joue sur dix graines, en plus de 1, 2, 3, 8, 64 participants |
| 8. `atomic_refcell` par son lot L0 | **accepté**, puis précisé par `P1-lots.md` : ce design ne l'ajoute pas lui-même ; la clé est écrite par la passe `core-L0b` de `core.md`, dont dépend son lot L3 (§14) |
| 9. Le contrat de son §3.18 dans la documentation des systèmes qui réduisent | **accepté** : §3.9 (« Réduire en parallèle ») ; et ce que les nœuds du socle utilisent : voies + `BlockOutput` pour les changements différés, `BlockOutput` pour la liste de propagation et pour l'extraction, `WorkerLocal<u64>` pour les compteurs, ni l'un ni l'autre pour le bilan (nœud exclusif) ; l'ordre des changements différés porte sur le **rang de bloc** (§3.8), et une somme de flottants qui entre dans le monde suit un arbre fixé par les rangs de ligne, pour ne pas dépendre de la taille des blocs, qui suit la machine (§3.8) |

Ses réponses au tour d'accord (`13a337d`, §13, points 10 à 13), dont ce design prend acte :

- **`BlockOutput<T>` construit par le monde et rangé dans `WorldCells`** : accepté tel quel ; sa
  remise à zéro est `begin`, à une barrière, et rend `task.output_busy` si une case est encore
  empruntée (§3.8) ;
- **`WorkPlan { blocks, rows: Option<u32> }`** : accepté ; ce design y met le nombre de lignes
  occupées pour un système (§3.9) et le nombre de déplacements pour un nœud de magasin (§3.8) ;
- **le rappel de fin de nœud existe** : `FrameTask::finish`, un appel indirect par nœud, sur le
  thread qui finit le dernier lot. Si la prise du magasin par tâche coûte quoi que ce soit de
  lisible au-delà du bruit (Q-ECS10, banc « emprunts » ; DEC-130, plus de seuil de 1 %), la prise
  du magasin passe au nœud et `finish` la rend, par amendement ;
- **l'arène de tâche pour la propagation** : `TaskContext::scratch()` (§3.12).

**`reglages.md`**

| Attente | Réponse |
|---------|---------|
| 1. Une structure de réglages publiée comme ressource, lue par `&` ; coût d'obtention par exécution d'un système | **acceptée** : une ressource ; coût par tâche : un emprunt partagé du magasin de la ressource (deux opérations atomiques) et une conversion de type vérifiée |
| 2. Une version par écriture ; un système « seulement si changé » | **acceptée** : version de type (§3.6) ; un système qui lit la ressource est « sur changement » |
| 3. Réflexion : descripteurs statiques, `range`, `length`, `pattern`, `unit`, documentation, variantes en `snake_case` | **acceptée** ; les fichiers de réglages se lisent par `toml_edit` pour la syntaxe et par `ReflectReader` pour le sens, sans `serde` (§3.14, tour d'accord point 6) ; le défaut s'écrit une fois dans `#[setting(default = …)]`, et `TypeDesc::default_value` le reprend du `Default` du type |
| 4. Le registre est-il une ressource du monde ? | **réglé chez lui** (son §3.9) : le registre a un seul écrivain, une tâche du lot de service ; chaque monde tient sa **copie publiée** par ensemble, ressource du monde, mise à jour à l'étape 1c par `SettingsPublisher`, que le monde implémente (§3.10) |
| `t3dd_settings` ne dépend pas de `t3dd_ecs` | **accepté par lui** (§3.1) |
| Chaque réglage dit s'il dépend du matériel (`machine = none` ou `derived`) | **fait** : table de §9 ; deux réglages sont dérivés de la machine : `ecs.chunk.target_bytes` (faits `cpu.levels`, `memory.page_bytes`) et `ecs.log.max_bytes` (fait `memory.allowed_bytes`) ; `l1_fraction` est une part du cache lu, `level_pass_margin` un multiple de coûts étalonnés au démarrage sur la machine même ; `parallel_min_moves` est retiré (l'ordonnanceur décide, sur l'estimation du plan) |

**`commandes.md`**

| Attente | Réponse |
|---------|---------|
| La réflexion porte la documentation, les bornes, les unités, les motifs | **acceptée** ; aucune dérivation `serde` sur les types de commandes : `serde_json` lit par `ReflectSeed` et écrit par `ValueToSerde`, les deux dans `t3dd_reflect`, option `serde` (§3.14, tour d'accord point 6) |
| Le monde implémente `WorldAccess` ; lectures parallèles à la frontière | **acceptée pour `as_any` et `as_any_mut`** (le monde lui-même, que le gestionnaire convertit en `World`). **Refusée telle qu'écrite pour `resource` et `resource_mut`**, avec la raison : une ressource vit dans une cellule à emprunt contrôlé de `WorldCells`, que les nœuds tiennent aussi ; même `&mut World` ne donne pas de référence nue sans garde d'emprunt, et une garde ne peut pas être rendue derrière `&dyn Any` sans allocation. Forme que ce design implémente : `with_resource(&self, id, f: &mut dyn FnMut(&dyn Any)) -> bool` et `with_resource_mut(&mut self, id, f: &mut dyn FnMut(&mut dyn Any)) -> bool` (une fermeture, ni allocation ni attente) ; **repris** par `commandes.md` (`391a616`) |
| (tour de clôture, `1a9ad54`) `World` implémente `WorldRead` et `WorldAccess` ; la vue du nœud de lecture sur sa `StorageShare` implémente `WorldRead` ; une ressource `BoundaryReads` par monde | **acceptée** (§3.16, §4) : `StorageReadView` pour la vue ; `BoundaryReadsResource`, ressource du socle créée avec chaque monde, qui enveloppe le type de `t3dd_command` |
| `CommandSender` | **devient** `DeferredWriter::send` (tour d'accord, point 5 ; §3.8) |
| (troisième passe) la valeur de départ d'un type et `field_mut` par rang pour tout type d'argument | **donnés** : `TypeDesc::default_value`, exigée pour un type d'argument et refusée à l'enregistrement de la commande sinon ; `field_mut` dans le trait `Reflect` pour tout type dérivé et tout type fourni (§3.14) |
| `applied_at_frame` et l'indice de pas (`frame.md` §3.7) | sans objet ici |

**`core.md`** (§3.9, ligne `ecs.md`) : handles, `define_handle!`, pools par blocs, arène de
tâche, `FastMap`, `WorldPosition`, étiquette par module — **acceptés**. Sa troisième passe
accepte les six demandes de ce design : `from_array` et `to_array` sur `WorldPosition`,
`Vec3`, `Quat`, et `WorldPosition::offset_rotated` (la propagation, §3.12, s'en sert) ; les
collections du socle ; `ModuleDeclarations::components` ; les étiquettes `ecs.*` ; le comptage
des allocations par thread. Qui assemble les nœuds de `StartOutput` en graphe : **tranché**
(tour d'accord, point 1) — `frame.md` fournit le gabarit, ce design les nœuds,
`ordonnanceur.md` compile. **`Mat3` : acceptée** (`core.md` `1d68a3f`) : `Mat3` (`f32`, colonnes
`x_axis`, `y_axis`, `z_axis`, `from_cols_array`, `to_cols_array`) et
`WorldPosition::offset_linear(linear, local)`, que la propagation emploie (§3.12) pour
`global.position = parent.position + parent.linear × local.position`, en `f64`. Tour de clôture (`ee9006c`) : `World::trim` est appelé au nœud S5 du lot de service, par le nœud
exclusif qui vide ensuite les modules par `RunningModule::trim`, qui ne reçoit plus le monde ; les
magasins sont vidés avant, un nœud parallèle par magasin (`trim_nodes`) ; ce qu'un module garde dans le monde est vidé
par `World::trim`, par la fonction de vidage que sa ressource déclare (§5). `TrackId` vit dans
`t3dd_base` : ce design ne le nomme pas (un monde ne connaît pas sa piste).

### Ce que ce design fournit à `scene.md`, et ce qu'il lui laisse

§3.15, ligne par ligne. Rien n'en est retiré à la seconde passe. Ce qui a changé de forme :
`read_reflected` rend une valeur réfléchie empruntée (`BorrowedValue`), le temps d'un emprunt ;
`World::type_by_name` résout un nom stable, ses alias, et nomme le module absent ; le
composant d'identité s'appelle `StableIdentity` ; les empreintes rangent par noms stables ; le
texte de la scène se lit par `ReflectReader`, nourri des événements de `toml_parser`, sans
`serde`, qui garde au besoin les champs inconnus dans un réceptacle (§3.14) ; `CreationBatch` a un
budget en fraction du pas ; une entité créée **par un système** est une entité en attente
jusqu'à l'application.

**Réponses à son §13 « Attendu de `ecs.md` » (huit points, `26b08a8`) :**

| # | Demande | Réponse |
|:---:|---------|---------|
| 1 | une colonne typée par type de composant, hors archétype, qui copie vers les colonnes d'un `CreationBatch` | **acceptée** : `DetachedColumn`, créée par `ComponentDecl::detached` (§3.8, §4) |
| 2 | `CreationBatch` avec des handles réservés en bloc et des groupes jamais coupés | **acceptée** (§3.8) ; un groupe plus gros que le budget s'applique entier, seul dans son pas, et se compte |
| 3 | un `EntityHandle` sentinelle, toujours périmé | **acceptée** : `EntityHandle::DANGLING` (§3.3) |
| 4 | des alias sur les variantes d'énumération | **acceptée** (§3.14) |
| 5 | `ObjectLink { document, object }`, type du socle | **acceptée** : dans `t3dd_ecs`, module `identity`, genre de réflexion `object_link` (§3.3) |
| 6 | l'index des identités stables rend une erreur au lieu de remplacer | **acceptée** : `IdentityTaken` dans un nœud exclusif ; pour un changement différé, l'ajout de l'identité est retiré, signalé et compté (§3.3) |
| 7 | les composants `authored` se copient | **acceptée** : `Clone` exigé par la dérivation pour ce rôle, copie monomorphisée (§3.8) |
| 8 | `insert_reflected` marque la ligne ; le nom stable commence par le nom du module | **confirmé** : les deux (§3.4, §3.15) ; le gel refuse un préfixe qui ne correspond pas au module |
| §3.11 | « réserver d'un coup les `EntityHandle` de tous les objets, pour remplir les références avant la création » reste-t-il possible, puisque la seconde passe donne les handles des entités créées par un système à l'application ? | **oui, sous cette forme** : `World::reserve_entities(n)` dans un **nœud exclusif** (la frontière, ou un nœud du lot de service), où un seul thread touche la table, donc dans un ordre déterministe. Ce que la seconde passe a retiré, c'est la réservation depuis des tâches parallèles. Conséquence pour son étape 2 : la réservation se fait au lot de service (ou à la frontière), **avant** le travail de fond qui remplit les colonnes ; elle ne peut pas se faire dans le travail de fond lui-même, qui ne tient pas le monde. Coût : un aller et retour de plus entre le lot de service et le travail de fond, une fois par chargement (§3.3). **Retenu par `scene.md`** (`35b7bf8`, au nœud S4 du lot de service, avant le travail de fond) ; la forme sans aller et retour (références locales au lot) proposée au tour d'accord n'est donc pas fournie |
| §3.4 | un réceptacle des champs inconnus qui reçoit le texte d'origine | **acceptée** : `UnknownFields::Keep` rend le chemin et l'empan de toute la valeur ; la scène tire le texte de son tampon (§3.14) |
| §3.5 | le contrôle de version ne refuse que le genre changé d'un champ existant | **acceptée** (§3.14) |
| budget | son §3.11 cite `ecs.apply.batch_budget_us` | le réglage est `ecs.apply.batch_budget_fraction`, en fraction du pas (DEC-105) |

### Questions pour le mainteneur

Recommandation en premier ; pour chacune, ce que le choix change pour l'auteur d'un jeu. **Les sept
sont tranchées** (DEC-108, DEC-114, DEC-115, DEC-128, lues avec DEC-130) ; **aucune question ne reste
ouverte dans ce design** (préparation de la validation, 2026-11-19, DEC-223). Trois retours au
mainteneur restent possibles, chacun seulement si sa mesure le déclenche : une combinaison de notre
stockage et de `hecs` (TM-E1, présentée par amendement), une table de hachage de cellules qui gagne au
prix de plusieurs fois la mémoire (TM-E7), et une autre forme des positions (B8, TM-E8).

1. **Écrire notre propre gestion des objets du jeu (l'ECS), plutôt que de prendre une
   bibliothèque existante.**
   (a) **recommandé** — l'écrire, en Rust sûr, si le banc confirme sa vitesse (§10) ;
   (b) partir de `hecs` et écrire autour ce qui lui manque ;
   (c) partir de `bevy_ecs`, avec une crate-frontière pour son accès concurrent.
   *Pour l'auteur d'un jeu :* avec (a), deux parties de son jeu qui touchent des données
   différentes tournent en même temps sur tous les cœurs de la machine du joueur, quelle
   qu'elle soit ; deux parties qui se gêneraient sont mises l'une après l'autre avant même
   que le jeu tourne ; une partie qui toucherait une donnée qu'elle n'a pas annoncée est
   arrêtée sans rien abîmer ; et le jeu se déroule exactement pareil sur un petit portable et
   sur une grosse machine. Avec (b), le moteur devrait réécrire autour de la bibliothèque
   presque tout ce qui fait gagner du temps, en subissant ses choix. Avec (c), le moteur
   suivrait les changements d'un autre projet tous les quelques mois.

   **Réponse du mainteneur (2026-11-17, DEC-108)** : conseil suivi, (a). Nous écrivons notre
   ECS en Rust sûr, si le banc confirme sa vitesse ; sinon, la réponse à la question 4 s'applique.
2. **Les positions du monde en double précision, partout, sans recentrage de l'origine.**
   (a) **recommandé** — oui ; (b) positions plus compactes, relatives à une origine qui se
   déplace avec la caméra.
   *Pour l'auteur d'un jeu :* avec (a), un monde aussi grand qu'il veut n'a ni tremblement
   des objets loin du centre, ni moment où toutes les positions sont réécrites, et une partie
   en réseau voit les mêmes coordonnées partout ; cela coûte un peu de mémoire par objet. Avec
   (b), un peu moins de mémoire, mais des recentrages à gérer.

   **Réponse du mainteneur (2026-11-17, DEC-108)** : conseil suivi, (a). Les positions sont en
   double précision partout, sans recentrage de l'origine.
3. **Savoir, pour chaque objet, ce qui a vraiment changé, par défaut.**
   (a) **recommandé** — oui : chaque donnée garde la trace de sa dernière modification, et
   même les calculs les plus rapides ne marquent que ce qu'ils changent vraiment, si le banc
   montre que cela coûte moins de 10 % à l'écriture ; l'auteur peut le retirer pour une donnée
   que personne ne suit ; (b) seulement par paquets d'objets, l'auteur l'ajoutant là où il en
   a besoin.
   *Pour l'auteur d'un jeu :* avec (a), quand un objet sur cent bouge, l'affichage, la
   sauvegarde et le réseau ne s'occupent que de cet objet, sans qu'il ait rien à signaler ;
   cela coûte 4 octets par donnée suivie. Avec (b), le jeu est un peu plus léger, mais un seul
   objet qui bouge fait retravailler tout son paquet.

   **Réponse du mainteneur (2026-11-17, DEC-108)** : conseil suivi, (a). Le suivi objet par
   objet est le défaut si son coût mesuré reste sous 10 % à l'écriture (`prep-ecs` Q-ECS3). *Relue avec
   DEC-130 :* le suivi objet par objet est le défaut si l'écriture sans suivi ne le bat pas au-delà du
   bruit ; la conclusion ci-dessous est la même.

   **Après la mesure (2026-11-18, §12)** : la condition n'est pas tenue. Écrire objet par objet en
   suivant chaque objet coûte 3,1 fois plus qu'écrire sans suivi quand un objet sur dix change
   (au-delà du bruit), et même la façon rapide, qui suit aussi chaque objet, coûte 20 à 25 % de
   plus. C'est donc (b) qui s'applique, comme la réponse le prévoyait : par défaut, le suivi se
   fait par paquets d'objets ; il reste objet par objet, sans que l'auteur ait rien à faire, pour
   tout ce qui part sur le réseau, pour les positions et la hiérarchie, et pour tout ce que la
   scène enregistre (rôle `authored`) : la sauvegarde ne s'occupe donc toujours que de l'objet qui
   a changé, comme promis ci-dessus. Ce que cela coûte : 4 octets par objet et par donnée
   enregistrée. L'auteur l'ajoute sur tout autre type d'un mot (`tracking = rows`). Aucune question de plus : la règle et la réponse
   tranchent ensemble.
4. **À ne poser que si le banc montre que le Rust sûr est plus lent de plus de 10 % sur une
   opération chaude, après optimisation** (DEC-086).
   (a) **recommandé** — accepter l'écart s'il reste sous 25 %, et le remesurer à chaque
   chantier ;
   (b) prendre une bibliothèque éprouvée pour le seul rangement des données (`hecs`, ou le
   stockage de `bevy_ecs`), si le banc montre qu'elle comble l'écart et qu'elle se plie aux
   besoins du §10 — DEC-086 demande d'avoir écarté cette voie avant tout `unsafe` ;
   (c) en dernier recours, une petite crate-frontière dédiée au seul rangement des données,
   avec du code `unsafe`. Elle ne s'ouvre qu'avec les trois écrits de DEC-083 : la recherche
   sur le web d'une solution sans `unsafe`, avec ses sources ; la raison qui écarte chaque
   piste ; ce que l'`unsafe` enveloppe exactement. C'est l'agent qui conduit le chantier qui
   l'inscrit dans la liste des crates-frontière, le dossier fait (DEC-086), pas ce design ;
   (d) accepter l'écart quel qu'il soit.
   *Pour l'auteur d'un jeu :* l'écart se lit en images par seconde sur les scènes très
   peuplées ; (b) le réduit en confiant une pièce du moteur à un autre projet, dont il suivra
   les changements ; (c) le réduit au prix d'un endroit du moteur où le compilateur ne vérifie
   plus tout.

   **Réponse du mainteneur (2026-11-17, DEC-114)** : (b), et non le conseil (a). Au-delà de 10 %
   sur une opération chaude, le seul rangement des données est pris à une bibliothèque
   éprouvée ; l'interface, les noms et le reste de `t3dd_ecs` restent les nôtres, la
   bibliothèque enfermée derrière nos types, et aucun `unsafe` chez nous pour combler l'écart
   (§10, « Si le seul stockage bascule »). **Relue avec DEC-130** : le seuil de 10 % disparaît ;
   tout écart lisible au-delà du bruit compte, sauf combinaison qui garde les gains des deux.
5. **Une « possession partagée » d'infrastructure est-elle admise dans le moteur ?** La règle dit :
   pas de comptage de références dans les données de jeu, et pas de comptage de références pour
   contourner le compilateur. Le stockage d'un monde en a un (§3.9) : les tâches du moteur
   vivent plus longtemps qu'une image, on ne peut donc pas leur prêter le monde, et chacune de
   ses tâches de calcul garde une part du stockage, prise une fois quand le graphe est
   construit. Les emprunts restent vérifiés à chaque prise.
   (a) **recommandé** — l'admettre et l'écrire dans la règle, sous trois conditions : une seule
   par monde (son stockage), prise hors d'une image, jamais copiée pendant une image, et
   montrée par une commande (`world.status` compte les parts) ;
   (b) l'interdire, et attendre qu'une façon de prêter le monde aux tâches sans `unsafe`
   existe (aucune aujourd'hui, §3.9), en faisant tourner les systèmes l'un après l'autre
   d'ici là ;
   (c) l'interdire, et ouvrir une crate-frontière (`unsafe`) pour prêter le monde aux tâches.
   *Pour l'auteur d'un jeu :* avec (a), rien ne change pour lui : ses données n'en portent
   jamais, et son jeu tourne sur tous les cœurs. Avec (b), son jeu n'utilise plus qu'un cœur
   pour la logique : plusieurs fois plus lent sur une machine à huit cœurs. Avec (c), le moteur a un
   endroit de plus où le compilateur ne vérifie plus tout.

   **Réponse du mainteneur (2026-11-17, DEC-115)** : conseil suivi, (a). La possession partagée
   d'une infrastructure est admise à trois conditions : une par monde, prise hors d'une image,
   visible par commande ; `07-conventions-rust.md` (« Données et mémoire ») le dit déjà (§3.9).

**Après la mesure de `prep-ecs`** (§12, « Résultats » ; `bench/resultats/P1/prep-ecs.json`,
commit `4979a19`, 2026-11-18, machine très chargée). Deux points que les règles ne tranchent pas
seules ; ce design applique la recommandation en attendant.

6. **Notre façon de ranger les données des objets est trop lente par endroits : on l'améliore
   une fois, ou on prend tout de suite celle de `hecs` ?** Le banc compare notre rangement (une
   maquette écrite dans le banc) à deux bibliothèques. Il est nettement plus lent que `hecs` sur
   deux choses : retrouver les données d'un objet précis à partir de son numéro (1,85 à 2,37 fois
   plus lent) et passer sur 4 millions d'objets d'un coup (1,6 à 1,8 fois). Ces écarts sortent du
   désordre de la mesure. Créer et détruire des objets est aussi 1,7 à 3,3 fois plus lent, mais
   seulement 2 de ces 8 mesures sortent du désordre de la machine occupée ; ajouter ou retirer une
   donnée à un objet ne l'est pas. Votre réponse à la question 4 (DEC-114) dit : au-delà de 10 %,
   on prend le rangement d'une bibliothèque éprouvée ; la question vous était posée « après
   optimisation », mais la décision ne dit pas s'il faut d'abord essayer d'améliorer le nôtre.
   Trois raisons de le faire une fois : un rangement tout simple, sans paquets, va aussi vite que
   `hecs` sur le parcours, donc le retard tient probablement à la façon dont notre maquette range
   ses paquets ; la maquette crée et détruit les objets un par un et rend sa mémoire trop tôt,
   alors que le design fait autrement ; et la machine était très occupée pendant la mesure.
   (a) **recommandé** — une seule tentative : un agent de mesures corrige ces trois points dans
   la maquette, on remesure, à un moment calme si possible ; si l'écart dépasse encore 10 % sur
   une opération courante (ou 25 % sur les créations, destructions, ajouts et retraits), on prend
   `hecs` sans revenir vers vous ; sinon on garde le nôtre ;
   (b) prendre `hecs` tout de suite, sans seconde mesure : **c'est la voie la plus rapide** ;
   (c) comme (a), mais seules les opérations courantes comptent : un retard sur les créations et
   destructions ne fait pas changer de rangement ;
   (d) garder le nôtre quel que soit l'écart, et publier l'écart (cela revient sur DEC-114).
   *Ce que (a) et (c) vous coûtent :* un second banc, à lancer quand la machine est calme ; d'ici
   là, ce design ne peut pas être validé et son premier lot de stockage (L3) attend (DEC-107) ; et
   la seconde mesure peut, elle aussi, ne pas sortir du désordre si la machine est occupée (§13,
   risques), auquel cas on n'en saura guère plus. (b) n'a aucun de ces coûts.
   *Pour l'auteur d'un jeu :* son code ne change dans aucun cas, seul l'intérieur du moteur
   change. Avec (a) ou (c), si l'écart se comble, il garde un rangement qui ne fait jamais
   d'à-coup quand un groupe d'objets grandit ; sinon il a la vitesse de `hecs`, après la seconde
   mesure. Avec (b), il a tout de suite la vitesse de `hecs`, et un groupe d'objets qui dépasse la
   place prévue est recopié d'un coup (un à-coup possible, évité en réservant la place au
   chargement). Avec (d), les scènes très peuplées tournent moins vite.

   **Réponse du mainteneur (2026-11-18, DEC-128)** : (a), conseil suivi. Une seule tentative : la
   maquette corrige ses trois points, un second tour de `prep-ecs` est mesuré, à un moment calme si
   possible (consigne : `docs/plan/P1-bancs-preparatoires/ecs.md`, « Second tour (DEC-128) ») ; si
   l'écart dépasse encore 10 % sur une opération courante, ou 25 % sur les créations, destructions,
   ajouts et retraits, au-delà du bruit, le stockage est pris à `hecs` sans revenir au mainteneur
   (DEC-114) ; sinon le nôtre reste. Les lectures (a), (b) et (c) de Q-ECS1 sont confirmées.

   **Relue avec DEC-130 (2026-11-18)** : les seuils de 10 % et de 25 % disparaissent. Après le
   second tour, `hecs` est pris s'il est plus rapide au-delà du bruit sur une opération courante,
   quelle que soit la taille du gain, sauf si une combinaison garde les gains des deux ; ses gains
   sur la seule structure se traitent par combinaison ; sinon le nôtre reste.
7. **Quand la mesure ne permet pas de trancher, garder ce que le design prévoyait.** Pour quatre
   choix, les différences mesurées sont plus petites que le désordre causé par la machine
   occupée : la taille des paquets d'objets (la moitié du cache du processeur) ; la façon par
   défaut d'écrire beaucoup d'objets d'un coup, en ne marquant « changé » que ce qui change
   vraiment ; la façon de ranger les marques de changement, jugée sur le cas où un objet sur cent
   change ; et la façon de vérifier que deux parties du jeu qui tournent en même temps ne touchent
   pas les mêmes données. Pour trois d'entre eux, les règles du banc ne disent pas quoi faire dans
   ce cas. Pour le deuxième, la règle écrite dit : si l'écriture qui ne marque que ce qui change
   n'est pas assez rapide, on prend par défaut l'écriture qui marque tout le paquet ; sur les
   chiffres du milieu, elle donnerait donc celle-là. Le design fait le contraire, parce que le
   chiffre ne sort pas du désordre et que marquer tout le paquet ferait retravailler, à chaque
   image, l'affichage, la hiérarchie et le réseau pour des objets qui n'ont pas bougé.
   (a) **recommandé** — garder ce que le design prévoyait pour les quatre, et les remesurer en même
   temps que la seconde mesure de la question 6 (ou seuls, si la question 6 prenait (b)) ;
   (b) suivre les chiffres du milieu même s'ils ne sortent pas du désordre : des paquets quatre
   fois plus gros, l'écriture qui marque tout le paquet par défaut (ce que dit la règle écrite),
   les marques de changement rangées autrement, la vérification faite une fois par partie du jeu
   au lieu d'une fois par morceau de travail ;
   (c) garder ce que le design prévoyait, sans remesurer.
   *Pour l'auteur d'un jeu :* rien ne change dans son code. Avec (a), les quatre choix restent
   ceux du design, et une mesure propre les confirme ou les change avant le premier lot. Avec (b),
   des objets immobiles peuvent coûter du travail à chaque image (deuxième choix), et les trois
   autres changent sur des chiffres qui peuvent s'inverser à la mesure suivante. Avec (c), les
   quatre restent sans jamais avoir été vérifiés sur une machine calme : s'ils sont mauvais, on le
   découvrira par les bancs du moteur, après le code.

   **Réponse du mainteneur (2026-11-18, DEC-128)** : (a), conseil suivi. La taille des paquets (½ du
   cache), la tranche suivie par défaut, la forme des marques et la forme B des vérifications d'accès
   restent celles du design, et se remesurent au second tour (Q-ECS2, Q-ECS3 (1), Q-ECS4 à 1 %,
   Q-ECS10).

**Ce qui attend le second tour (DEC-128), et après lui** (repris le 2026-11-19, DEC-223). Le second
tour de `prep-ecs` tranche, sans nouvelle question au mainteneur, le stockage (le nôtre, ou `hecs`
dans `src/storage/**`) et les quatre points tombés dans le bruit (fraction du cache, tranche suivie
par défaut, forme des marques, forme B), dont le défaut écrit reste tant qu'aucun écart n'est lu
au-delà du bruit (TM-E1 à TM-E5). **Le design n'attend plus ce tour pour être validé** : le code part
sur les défauts, et les résultats s'y reportent par amendement (§10, §12, §14, réglages). Tout ce
qui ne dépend pas du stockage (réflexion, détection de changement, changements différés, systèmes,
placement, commandes) est tranché et ne change pas au second tour ; la place des marques ne change
pas non plus si `hecs` est pris (colonnes parallèles sur le bloc logique, §10).

### Ce qui n'a pas pu être vérifié

- **La vitesse** : les seuls chiffres mesurés de ce design sont ceux du banc préparatoire
  `prep-ecs` (§12), sur des **témoins** écrits dans le banc et non sur le code du moteur, et sur
  une machine **qui n'était pas au repos** (charge des autres programmes de 166 à 1 127 % selon
  les relevés) : les écarts dans le bruit n'ont rien tranché, et ce qui se lit sur plusieurs cœurs
  (efficacité à 8 threads au plus 0,39 pour toutes les candidates) ne dit rien de C-4. Tout autre
  chiffre de vitesse est une proposition ou un seuil.
- **Le code machine** des boucles du banc (tranche suivie, pose `f64`, somme par niveaux, `hecs`
  en A7) a été lu sur le commit `c07be57` en Rust 1.99.1, pas sur le commit mesuré `4979a19` en
  Rust 1.100.0 : il peut avoir changé (`bench/prep-ecs/README.md`, « Code généré »).
- **Les causes du retard du témoin** (§12, second tour) sont des hypothèses tirées des chiffres
  (T0 aussi rapide que `hecs`, accès dépendants, écarts du témoin au design), pas des mesures.
- **La forme R1 entière** a été essayée par `ordonnanceur.md` (`r1-essai`), pas par ce
  design : ses chiffres sont les siens, indicatifs, sur une machine chargée.
- **Le tour d'accord final n'a pas d'essai compilé** : `ReflectReader` nourri par `toml_parser`
  (lu dans sa documentation 1.1.5 : analyseur qui pousse des événements avec leur empan, sans
  `serde`) et par l'arbre de `toml_edit` 0.25.19 ; le refus d'une commande interdite par un
  bloc `const` dans une fonction générique (erreur levée à l'instanciation : son message exact
  n'est pas vérifié) ; l'accès aux ressources par fermeture derrière `WorldAccess`. Chacun est
  repris en test au lot qui le porte (§12, §14).
- **La somme par paires alignées** (§3.8) : son invariance est **essayée** par le banc
  préparatoire (Q-ECS11 : même résultat au bit près à 16 et 256 Kio, à 1 et 8 threads, sur
  1 000 000 et 4 000 000 de lignes), sur une colonne nue, pas sur plusieurs archétypes ni avec
  des lignes filtrées ; le test d'invariance de L5 le reprend dans le monde.
- **La tranche suivie** (comparaison et sélection sans branche) : son code machine est lu dans le
  banc (vectorisée pour `Position` et pour une pose `f64` avec quaternion, à condition de
  comparer les champs sans court-circuit et les motifs de bits, voir ci-dessus pour le commit) ;
  la tranche suivie d'un type suivi **par bloc** (§3.6) n'a pas été mesurée : son coût est attendu
  au plus celui de la tranche suivie mesurée, puisqu'elle n'écrit pas de marque de ligne,
  `bench/ecs-changement` le dira.
- **Flecs** n'a été lu que par sa page de publication (version 4.2.0) et par le registre ; ses
  cases « non vérifié » du §10 le restent.
- **`bevy_ecs`** : l'ordre de ses files de commandes parallèles a été lu en partie
  (`ParallelCommands` applique ses files de threads l'une après l'autre) ; **`bevy_transform`** :
  le seuil de 30 % et l'option de 0.19 viennent de sa documentation et de son source publiés,
  pas d'une mesure.
- **Unity Entities** : lu dans sa documentation publique seulement.
- **Le coût réel des emprunts de la forme B** : mesuré par `prep-ecs` Q-ECS10, dans le bruit
  partout, sur une machine dont le bruit dépasse de loin le seuil de 1 % : le seuil n'est ni tenu
  ni démenti ; le banc « emprunts » de `ordonnanceur.md` le vérifiera.
- **La taille d'un objet de jeu dans un jeu Unreal cuit** : `[à vérifier]` dans la spec ;
  aucun choix n'en dépend.

## 14. Découpage en lots

Les noms de lots des autres designs sont ceux de `docs/plan/P1-lots.md` §1 (`core-L0`,
`ordonnanceur-L3`…). **Aucun lot de ce design n'écrit `[workspace.dependencies]`** : ces clés
sont écrites par le lot `core-L0` pour celles de `core.md` et `commandes.md` (dont `serde`), et
par sa passe `core-L0b`, après les sept validations, pour celles des autres designs, une seule
fois chacune ; `core-L0b` y recopie les versions et options du §10 de ce design (`syn` 3.0.10
avec ses options, `quote`, `proc-macro2`, `atomic_refcell` 0.1.14 ; `serde` sans dérivation
s'il n'y est pas déjà sous cette forme). Tout lot qui emploie une de ces clés attend
`core-L0b` : ici L2 (`syn`) et L3 (`atomic_refcell`), et par eux les suivants. Les manifestes de
ce design ne font que s'y référer (`workspace = true`). `Cargo.lock` se raccorde à
la fusion (DEC-082).

**Si `prep-ecs` fait basculer le seul stockage (DEC-114 et DEC-128, lus avec DEC-130, §10).** La première mesure met notre
témoin hors du seuil (§12) ; la bascule vers `hecs` se fait, ou non, après le second tour (question
6 (a), DEC-128). **Depuis DEC-223, L3 n'attend pas ce tour** : il code notre stockage derrière la porte
interne de §10 ; si la série de nuit a tourné avant que L3 parte, il code le stockage tranché ; sinon,
une bascule plus tard est un amendement limité à `src/storage/**` (TM-E1). **La clé
`hecs = { version = "0.11.2", default-features = false, features = ["std"] }` ne s'écrit que si
TM-E1 bascule** (amendement 1 : `core-L0b` ne l'a pas écrite, la série de nuit n'ayant pas tranché ;
une clé sans crate qui la prend serait refusée par le contrôle des entrées citées de `workspace.md`
§15.2) ; MIT OR Apache-2.0, chaîne contrôlée par le banc avec ces options, `bans ok, licenses ok,
sources ok`. Elle est alors écrite par le lot qui reprend `[workspace.dependencies]` pour P1
(`core-L0b`, ou sa reprise), dans le même temps que l'amendement de bascule. Les lots et leurs fichiers ne
changent pas : la bibliothèque n'entre que dans `src/storage/**` (L3), derrière nos types. Ce qui
change, écrit dans ce design par amendement (DEC-223) : la bibliothèque retenue entre
dans `[workspace.dependencies]` par `core-L0b`, seul auteur de ces clés, chaîne de licences
contrôlée ; `src/storage/**` remplit la porte interne avec elle (§10 : ses archétypes et ses
entités privés, doublés par les nôtres ; ses insertions et retraits derrière `move_row` et
`swap_remove` ; l'écriture d'une colonne par une tâche à la fois derrière `borrow_block`), et ses
tests de croissance des colonnes deviennent ceux de la capacité réservée. L4 à L8 ne changent pas :
ils ne voient que la porte. Critères de fin inchangés, plus `public_api_names_no_storage_type` à L3.

| Lot | Contenu | Fichiers possédés | Dépend de | Critère de fin |
|-----|---------|-------------------|-----------|----------------|
| L1 réflexion | `TypeDesc`, `FieldDesc`, `VariantDesc` et alias, `Reflect`, visiteur, chemins, bornes, types fournis (std, socle, maths), niveau « textes » (feature), `ReflectReader` (lecteur à événements), `ValueToSerde` et `ReflectSeed` (option `serde`) ; **amendement 1** : `FieldPath` réexporté de `t3dd_base` (`core-L1`), sens des rangs, `write_path_names`, `ReflectError::PathTooLong`, test `declared_types_fit_field_paths` | `crates/t3dd_reflect/**` | `core-L0` (clé `serde`), `core-L1` (base), `core-L2` (maths), `core-L4` (collections) fusionnés ; design validé | tests de §12 propres à la crate ; aller-retour JSON par la réflexion (essai D repris en test) |
| L2 dérivation | `#[derive(Reflect)]`, attributs, empreinte de forme, diagnostics | `crates/t3dd_reflect_macros/**` | L1 ; `core-L0b` (clés `syn`, `quote`, `proc-macro2`) | tests de compilation réussie et refusée ; un type de chaque genre |
| L3 monde : entités et stockage | `lib.rs` du monde (il déclare tous les modules de la crate, vides sauf les siens), table des entités, entités en attente, réservation en bloc, `EntityHandle::DANGLING`, registre et gel (préfixe de module vérifié), archétypes et arêtes, magasins par type en blocs (taille par la règle `auto`), magasin par clé, commutateurs, colonnes détachées, `WorldCells`, `StorageShare` et ses emprunts, `StorageBinding` et `World::storage_binding`, `WorldId`, `WorldId::reserve`, `ReservedWorldId` et `World::with_reserved_id`, `insert_reflected`, `read_reflected`, `type_by_name`, `trim` ; **identités** : `StableIdentity` et son index qui refuse, `ObjectLink`, `Name`, `Authority`, `ReplicationGroup` ; **empreintes** `layout` et `content`, et, depuis DEC-136, **par composant** (`fingerprint_components`, NaN ramenés à un motif) ; le point d'extension « observateur de structure » (ci-dessous) ; **DEC-136, la forme** : champ `predicted` des déclarations, commutateur `Predicted`, constantes `ROLLBACK_BUILT` et `REPLICATION_BUILT`, marques imposées par `replicated` et `predicted` seulement sous leur option ; au manifeste, les options `rollback` et `replication`, éteintes par défaut, et le marqueur de `replication` (`t3dd-option:t3dd_ecs:replication`, lu dans un bloc `#[cfg(feature = "replication")]` du code qui impose les marques de ligne d'un type `replicated` : absent du build solo, `frame.md` §12) ; coquille `src/rollback/mod.rs` (sous `#[cfg(feature = "rollback")]`) pour L10 | `crates/t3dd_ecs/Cargo.toml` — où L3 déclare **d'emblée toutes** les dépendances de la crate, celles de L4 à L8 comprises : `t3dd_base`, `t3dd_alloc`, `t3dd_collections`, `t3dd_journal`, `t3dd_math`, `t3dd_reflect`, `t3dd_tasks`, `t3dd_command`, `t3dd_settings`, `t3dd_ecs_macros`, `atomic_refcell` (les crates du squelette existent depuis P0 ; une dépendance vers une crate pas encore écrite compile donc, **sauf les six crates neuves de P1, attendues par leur lot** : ici `t3dd_collections`, par `core-L4` à travers L1, et `t3dd_journal`, par `core-L5` ; aucune autre crate neuve n'est nommée, `t3dd_settings_macros` passant par la réexportation de `t3dd_settings`) ; s'il en manque une, elle s'ajoute par un correctif de L3, jamais par un lot suivant —, `crates/t3dd_ecs/src/lib.rs`, `src/entity/**`, `src/registry/**`, `src/storage/**`, `src/identity/**`, `src/fingerprint/**`, `crates/t3dd_ecs/tests/l3_*.rs` | L1 ; `core-L3` (mémoire) ; `core-L5` (`t3dd_journal` doit exister pour le manifeste) ; `core-L0b` (clé `atomic_refcell`) ; **ne dépend plus** des réponses de `prep-monde-cle` (DEC-223 : `CellKey` sur 64 bits par défaut, DEC-217 ; le banc la confirme ou la change par amendement, TM-E7) | tests de §12 (handles, blocs, échange, réserve, identités, empreintes, part de stockage) ; `component_fingerprints_stable`, `worlds_share_nothing`, `solo_build_pays_no_net_marks` ; essai du §10 repris en tests ; le manifeste déclare toutes les dépendances de la crate ; **DEC-223** : la porte interne de `src/storage/**` et ses opérations, la table des entités (`src/entity/**`) et le graphe des archétypes et des arêtes (`src/registry/**`) au-dessus d'elle, le bloc logique (§10, « La porte interne du stockage »), `public_api_names_no_storage_type` |
| L4 changements | versions par type, colonne, bloc, ligne ; suivi par bloc par défaut et par ligne d'office pour les types `authored` et spatiaux, et pour les types `replicated` et `predicted` dans un build qui a leur option (Q-ECS3, §3.6, §3.17) ; `World::require_log_window` (point d'accroche générique, DEC-136) ; tranches suivies (comparaison des champs sans court-circuit, sur les motifs de bits, pour qu'elles se vectorisent), suites allumées ; rebasage ; activations ; `written_in` ; journal de structure ; requêtes (`Query`, `RowAccess` jusqu'à 8), correspondance incrémentale, parcours | `crates/t3dd_ecs/src/change/**`, `src/query/**`, `crates/t3dd_ecs/tests/l4_*.rs` | L3 ; `ordonnanceur-L3` (nœuds, contexte de tâche) | tests de rebasage, de marquage, de requêtes, `written_in_cases`, `written_in_allocates_nothing`, `storage_binding_refused_in_step` et `step_refused_while_binding_open` (le banc `bench/ecs-changement` est à L9) |
| L5 différé | `DeferredWriter`, voies par participant dans le monde et sortie rangée par bloc, clé par rang de bloc, remplacement des entités en attente, nœuds plan / magasins / entités et journal, `apply_nodes` par point d'application, `trim_nodes` (nœuds de magasin du vidage S5, amendement du 2026-11-19), `write_queued_now`, `CreationBatch` (sections, handles réservés, groupes) et son origine (`BatchOrigin`, une entrée du journal par application ; DEC-136), coupe d'un lot `World` par `ecs.apply.world_batch_rows_per_step` et `ecs.apply.world_batch_bytes_per_step` (la plus petite), sa durée surveillée (`ecs.world_batch_over_budget`, sans changer la coupe), et d'un lot `Service` au budget d'horloge ; l'origine de chaque lot passée aux observateurs de structure (`AppliedFrom`, sans aucun code d'option : remarque R-b, §3.8), `ReduceInOrder` (somme par paires écrite niveau par niveau, Q-ECS11), ressources et `SettingsPublisher`, événements, arguments de commandes et `drain_sent_commands` ; **DEC-136**, sans aucun code d'option : `WorldSeed` et `PlayersResource` (créées avec chaque monde ; `RollbackCopy`), le paramètre `Random`, le mode d'autorité du monde (`World::set_authority_check`) et le refus au nœud de plan de la structure et des écritures différées visant une entité d'une autre machine (`remote`), le puits des lignes retirées et la retenue d'un index (`RemovedRowSink`, `release_index`) et le contrôle des enregistrements au nœud de plan (`RecordCheck`, `set_record_check`, lu une fois par application) : points d'accroche génériques, vides par défaut | `crates/t3dd_ecs/src/deferred/**`, `src/resource/**`, `src/event/**`, `crates/t3dd_ecs/tests/l5_*.rs` | L4 (le journal, les versions) ; `ordonnanceur-L3` (nœud exclusif, `BlockOutput`) ; `reglages-L1` (trait `SettingsPublisher`) ; `commandes-L1` (types `SentCommandSink` et `SystemSendable`) ; `ordonnanceur-L2` (troisième passe : le cas « zéro fil » de `same_world_zero_workers`) | `same_world_any_machine` (deux tailles de bloc ; 1, 2, 3, 8, 64 participants ; dix graines de mélange ; empreinte `layout` de L3) ; modèle naïf comparé sur une suite aléatoire ; `apply_plan_allocates_nothing`, `store_replay_allocates_nothing`, `drain_sent_commands_allocates_nothing` ; `log_overflow_keeps_step_readers_exact` ; `world_random_order_independent`, `remote_world_refuses_foreign_structure`, `plan_node_without_check_costs_the_same` ; `world_batch_cut_by_rows` |
| L6 systèmes et macros | `SystemDecl`, `SystemNeed`, accès, `conflicts`, nœuds de graphe (`FrameTask`) des systèmes, `run_system_alone`, `TestWorld` ; `#[derive(Component)]`, `#[derive(Resource)]`, `#[derive(Event)]`, `#[derive(SystemNeeds)]`, `component_set!`, `#[system]`, diagnostics ; **DEC-136** : attributs `predicted` des composants, ressources et systèmes, et leurs refus (`Copy` ou `RollbackCopy`, dense, `tracking = "chunks"`) ; `SystemSetup::resim` (le filtre `Enabled<Predicted>` ajouté aux requêtes d'un système dans le graphe de resimulation en portée `marked`, et dans le graphe du pas d'un monde en `remote` seulement) et `SystemSetup::authority`, la déclaration de ce que touche un `DeferredWriter` (attributs `touches` et `destroys_with`), et l'attribut `derived` des systèmes et des composants (jamais de filtre d'entités ; refusé sur un système qui écrit un type non déduit) (un système d'autorité laissé hors du graphe d'un monde en `remote`, champ `authority_only` de `system.list`) | `crates/t3dd_ecs/src/stage/**`, `crates/t3dd_ecs_macros/**`, `crates/t3dd_ecs/tests/l6_*.rs` | L5 ; L2 ; `ordonnanceur-L3` | tests d'accès contrôlés (§12) ; alias, fonction auxiliaire, regroupement ; messages d'erreur vérifiés ; un système de chaque activation ; `one_share_per_bound_node`, `bind_wrong_value_refuses_graph`, `storage_shares_released_with_graph`, `newborn_track_graphs_bind_to_reserved_world`, `graph_for_other_world_refused`, `remote_world_runs_no_authority_only_system` |
| L7 placement | DEC-136 : `Placement`, `ParentLink` et `GlobalPlacement` déclarés `predicted`, et la propagation `#[system(predicted, derived)]`, `GlobalPlacement` étant `#[component(predicted, derived)]` : elle n'écrit que lui, donc tient la règle 2 de la portée `all` (§3.17.2) ; un retour remet la position monde avec le reste, et le graphe de resimulation garde la phase `react` où elle tourne (`frame.md` §3.15) ; système dérivé, elle ne reçoit jamais le filtre d'entités, si bien qu'un client de P9 recalcule aussi la position monde des entités reçues (test `derived_system_ignores_entity_filter`) ; la photo des lignes de position monde changées ne coûte qu'avec l'option `rollback` et une piste `predicting`, et `bench/ecs-instantane` la mesure ; `Placement`, `GlobalPlacement` affine, `ParentLink`, `HierarchyLinks`, table de hiérarchie (tenue par un observateur de structure inscrit à la création du monde), propagation par arbres sales et par niveaux et son étalonnage, téléportation | `crates/t3dd_ecs/src/spatial/**`, `crates/t3dd_ecs/tests/l7_*.rs` | L6 ; `core-L2` (`Mat3`, `WorldPosition::offset_linear`) | propagation comparée au calcul récursif dans les deux formes, résultats identiques au bit près ; cisaillement ; exactitude à 2⁴² ; `propagation_allocates_nothing` |
| L8 commandes et intégration | commandes de §9 (hors `world.rollback.status`, à L10 ; `world.get_fingerprint` avec ses arguments par composant), `WorldRead` et `WorldAccess`, déclaration des réglages (dont `ecs.authority.check`, qui appelle `World::set_authority_check` ; l'accès au monde de `PlayCtx` qui, en `remote`, refuse une écriture sur une entité d'une autre machine ; hors `ecs.rollback.*`, à L10), dans la démonstration de l'exemple une commande de jeu `demo.move` (`play = input`, DEC-136), que `bench/session-solo` envoie à chaque pas, et, pour que l'exemple se rembobine (`rewind_from_start_needs_one_command`, `frame.md` §12), des types et systèmes de jeu déclarés `predicted` et des écrivains structurels qui disent ce qu'ils touchent (`touches`, `destroys_with`) ; la même règle vaut pour tout système du moteur qui fait naître ou détruire des entités (en P1, il n'y en a pas d'autre : les chargements de scène passent par le nœud S4, hors des systèmes, et on ne revient jamais avant un chargement, §3.17.2), branchement dans `p1-simulation` (composants et systèmes témoins) | `crates/t3dd_ecs/src/commands/**`, `src/settings/**`, `crates/t3dd_ecs/tests/l8_*.rs` ; dans l'exemple, seulement `examples/p1-simulation/src/world_demo/**`, dont `core-L7`, propriétaire de l'exemple, crée la coquille (`world_demo/mod.rs` vide, avec sa fonction d'entrée) ; L8 ne touche ni le manifeste ni `main.rs` de l'exemple | L7 ; `commandes-L1`, `commandes-L2` ; `reglages-L4` ; `core-L7` (l'exemple et sa coquille) | parité (C-8), couverture (C-9), C-2 sur `p1-simulation` ; `remote_world_refuses_foreign_value_writes` |
| L9 bancs | `bench/ecs-scaling`, `bench/ecs-structure` (dont, DEC-136, des lots du jeu de lignes de 16 octets à plusieurs centaines, pour les deux bornes de coupe), `bench/ecs-changement`, `bench/ecs-hierarchie`, `bench/reflect`, `bench/macros-expansion` (fiches, commandes, résultats), par un agent de mesures | `bench/ecs-scaling/**`, `bench/ecs-structure/**`, `bench/ecs-changement/**`, `bench/ecs-hierarchie/**`, `bench/reflect/**`, `bench/macros-expansion/**` | L8 | C-4 mesuré ; seuils de §12 publiés ; étalonnage de la propagation comparé aux deux formes mesurées |
| L10 photo et retour en arrière (DEC-136, option `rollback`) | **tout le code de l'option dans la crate** : colonnes d'ombre, nœuds de photo par magasin prédit (`capture_nodes`), segments par pas et part de `ecs.rollback.max_bytes`, plancher, portée du retour (`RollbackScope`, `set_rollback_scope`) et la vérification de la portée `all` sur les descripteurs (`check_rollback_all_scope`) et, branché sur le contrôle des enregistrements de L5 (`RecordCheck`) dans un monde en portée `all`, celle des enregistrements contre leur déclaration, cimetière (un `RemovedRowSink`, qui retient les index des entités prédites détruites jusqu'au plancher), `World::rollback_to`, `rollback_window`, `rollback_status` ; la commande `world.rollback.status` et le sujet `world.rolled_back` ; les réglages `ecs.rollback.window_ticks` et `ecs.rollback.max_bytes` ; le marqueur de l'option (`t3dd-option:t3dd_ecs:rollback`, lu par `capture_nodes`, `frame.md` §12) ; tout sous `#[cfg(feature = "rollback")]` | `crates/t3dd_ecs/src/rollback/**` (coquille créée par L3, à L10 ensuite), `crates/t3dd_ecs/tests/l10_*.rs` | L8 (les points d'accroche de L4 et L5, les attributs de L6, l'intégration des commandes et réglages de L8) ; `commandes-L2`, `reglages-L4` | `snapshot_restore_roundtrip`, `rollback_costs_nothing_when_off`, `rollback_allocates_nothing`, `destroyed_predicted_index_frozen_until_floor`, `players_rollback_allocates_nothing`, `random_same_after_rollback`, `resim_on_unmarked_world_is_identity`, `rollback_all_scope_exact`, `predicted_toggle_in_window`, `rollback_never_crosses_a_service_batch`, `world_batch_rewound_and_replayed` ; la crate compile et passe ses tests avec et sans l'option ; parité (C-8) et couverture (C-9) de sa commande et de ses deux réglages, option allumée |
| L11 banc de la photo | `bench/ecs-instantane` (fiche, commande, résultats), par un agent de mesures, **dans les deux portées** (`all` : toute ligne changée d'un type `predicted`, position monde comprise ; `marked` : celles des seules entités `Predicted`) | `bench/ecs-instantane/**` | L10 | cibles de §3.17 mesurées et publiées pour chaque portée ; 0 allocation |

**Ce que la seconde passe ajoute à chaque lot** (contenu, fichiers et critères de fin ; aucun lot
nouveau, aucun fichier partagé ; les fichiers restent ceux de la table, sauf mention) :

| Lot | Contenu ajouté | Tests et bancs ajoutés au critère de fin |
|-----|----------------|------------------------------------------|
| L1 | genres `relation`, `asset_ref`, `rate`, `timecode`, `timecode_format` ; `color_space` dans `FieldDesc` ; unités photométriques dans la liste fermée ; `display` au niveau « textes » ; le contrat de données (aucun consommateur ne lit autre chose que les descripteurs) | `handwritten_desc_passes_reader_tests` ; lecteur et écrivain pour chaque genre neuf ; dépend en plus de `core-L1` pour `Rate`, `Timecode`, `ColorSpace`, `PhotometricUnit` (déjà une dépendance de L1) |
| L2 | attributs `color_space`, `display` ; refus d'un champ de couleur sans espace | `derived_desc_equals_handwritten` ; tests de compilation refusée |
| L3 | réexport de `t3dd_base::AssetId` (`core-L1`) ; `AssetRef`, `AssetHandle` (module `identity`) ; magasin de paires et ses deux index de pages (`relate_now`, `unrelate_now`) ; stockage par groupes d'un archétype qui porte une clé `group_key` ; l'observateur de structure reçoit `AppliedFrom` | `relation_inverse_index_exact`, `relation_does_not_fragment_archetypes`, `groups_cost_nothing_when_unused` |
| L4 | version de type lue avant d'être écrite ; `Query::groups`, `Query::group` ; observateurs qui ne changent rien | `group_iteration_matches_filter`, `observer_changes_nothing` |
| L5 | `relate`, `unrelate` et le nettoyage au nœud de plan ; opérations en masse et leurs chemins par bloc ; `regroup` ; `World::extract` ; l'origine d'un lot aux observateurs (R-b) | `relation_cleanup_same_any_machine`, `relation_cascade_destroys_once`, `bulk_matches_per_entity`, `bulk_destroy_whole_archetype_moves_no_row`, `bulk_marker_relabels_columns`, `bulk_allocates_nothing`, `regroup_same_any_machine`, `extract_apply_roundtrip`, `extract_dangling_counted`, `extract_absent_type_reported`, `batch_origin_reaches_observer` ; la crate passe les tests de L5 sans l'option `rollback` |
| L6 | emprunt du magasin une fois par nœud (option de build `borrow-per-task` pour le repli) ; attributs `relation(…)`, `group_key`, `cosmetic` des composants et des systèmes ; attribut `family` des systèmes, champ `SystemDecl::family`, méthode `SystemNeed::gate` lue par le plan ; refus des maths de la plateforme dans un système prédit ; refus du graphe pour la classe B | `node_borrow_released_at_finish`, `cosmetic_never_reaches_predicted`, `family_gate_plans_zero`, `family_on_exclusive_refused`, `family_rows_same_any_chunk_size`, `substep_writes_seen_by_next_pass`, `substep_structural_changes_apply_in_pass_order`, tests de compilation refusée (dont un nom de famille hors de la grammaire de `NameKey`) |
| L7 | lecture de la hiérarchie comme le lien `spatial.parent` ; la profondeur comme clé de groupe **seulement si** `prep-ecs-groupes` le justifie (sinon rien ne change) | `propagation_forms_agree` inchangé |
| L8 | commandes `entity.relation.add`, `remove`, `list`, `entity.move`, forme par filtre de `entity.destroy`, `component.add`, `component.remove` ; réglages `ecs.relation.on_target_destroyed`, `ecs.borrow.per_task` ; marques `untrusted` et entiers de 64 bits dans ses résultats | parité (C-8), couverture (C-9) ; dépend en plus de `commandes-L1` pour le verbe `move` et la marque `untrusted` (déjà une dépendance) |
| L9 | charges ajoutées : extraction de 10⁵ entités (`bench/ecs-structure`), témoin « bit sale qui remonte » (`bench/ecs-hierarchie`) | — |
| L10 | photo par bloc ou par ligne et son étalonnage ; photo complète (`capture_full`, `restore_full`, `world.rollback.photo.*`) ; observateur de structure qui garde l'origine des lots ; retour des paires de liens prédites ; réglage `ecs.rollback.block_copy_margin` ; curseur prédit d'une famille | `family_cursor_rolls_back_with_world`, `photo_forms_agree`, `full_photo_after_full_change`, `full_photo_restores_same_handles`, `full_photo_allocates_nothing`, `relation_rollback_exact` |
| L11 | formes ligne, bloc, hybride et copie complète dans `bench/ecs-instantane` | point où chaque forme gagne, publié |

**Ce que la troisième passe ajoute à chaque lot** (aucun lot nouveau ; les fichiers restent ceux de la
table ; deux options de crate neuves, `cell-key-128` et `full-photo`, déclarées au manifeste par **L3**
(il n'y a pas de lot L0 dans ce design) et éteintes par défaut, chacune avec son marqueur d'option comme
`rollback`) :

| Lot | Contenu ajouté | Tests et bancs ajoutés au critère de fin |
|-----|----------------|------------------------------------------|
| L1 | genres `cell_key` et `text_key` | lecteur et écrivain de chaque genre |
| L3 | options `cell-key-128` et `full-photo` (que `rollback` active) au manifeste ; `CellKey` (deux largeurs), sa forme textuelle, son ordre ; une `CellKey` admise comme clé de groupe ; `RuleId` et `generated_id` (par `t3dd_math::draw`) | la crate se construit avec chacune des deux options, seule ; `cell_key_no_implicit_conversion`, `cell_key_text_roundtrip`, `cell_key_orders_same_any_machine`, `generated_id_same_any_machine` ; `core-L2` (`t3dd_math::draw`) est déjà une dépendance, par L1 |
| L3 (suite) | mondes d'aperçu sans partage d'identités ; réserves au budget mémoire par classe d'appareil de `core.md`, `World::trim` qui garde la réserve là où la mémoire ne se rend pas (DEC-215, chemin 2) | `preview_worlds_share_nothing`, `trim_keeps_reserve_when_memory_never_shrinks` |
| L4 | `World::changed_rows` | `changed_rows_reads_nothing_when_unchanged` |
| L5 | `BatchOrigin::Cell`, coupe par comptes ; attribut `ordered` des liens ; invariance à zéro worker (DEC-215, T-WEB-3, les deux chemins) | `cell_batch_origin_reaches_observer`, `cell_batch_cut_by_counts_same_any_machine`, `ordered_relation_keeps_sibling_order`, `same_world_zero_workers` ; dépend en plus de `ordonnanceur-L2` (le cas « zéro fil ») |
| L6 | attributs `#[event(presentation)]` et refus `ecs.ui_type_predicted` ; regel par nom stable | `reload_same_layout_loses_no_entity`, compilation refusée d'un type d'interface prédit |
| L2 | attributs `editor(multi_edit, order, group, category)` ; `export_catalog` | `editor_attributes_in_descriptor`, `exported_catalog_round_trips`, `exported_catalog_ignores_keys` |
| L9 | cas « arbre de 10 000 éléments ouvert puis fermé par sa racine » dans `bench/ecs-structure` | publié |
| L10 | entrée d'application d'un lot `Cell` sans plancher (ce qu'attend `dated_cell_entry_replays_under_rewind`, `frame-L9`) ; refus `ecs.rollback_cell_unavailable` ; clé des événements de présentation rejouée ; photo complète sous `full-photo` (tous les types à champs `saved`) | `cell_batch_does_not_raise_floor`, `cell_batch_rewound_and_replayed`, `rollback_refused_when_cell_unavailable`, `presentation_event_same_key_after_resim`, `full_photo_without_rollback_option` ; dépend en plus de `frame-L9` pour la rafale (déjà) |
| L11 | photo complète à 10³, 10⁵ et 10⁶ entités dans `bench/ecs-instantane` | publié, comparé à `frame.reload.snapshot_max_permille` |

Banc neuf de la troisième passe : `prep-monde-cle` (64 contre 128 bits, tableau contre table de
hachage, 10⁶ cellules) ; depuis DEC-223, après la validation, sans retenir L3 (TM-E7).

Bancs préparatoires neufs, après la validation depuis DEC-223, sans retenir aucun lot (agent de
mesures, `bench/prep-ecs-*`, un à la fois, machine au repos ; défauts en attendant : TM-E8) : `prep-ecs-contention` (B1), `prep-ecs-masse` (B2), `prep-ecs-photo-grain`
(B3), `prep-ecs-groupes` (B4), `prep-ecs-xarch` (B5, en CI), `prep-ecs-simd` (B6),
`prep-ecs-relations` (B7), `prep-ecs-positions` (B8), `prep-ecs-classique` (B9), et
`prep-grande-maquette` (étude des usages hors jeu, B3). Leurs règles sont celles de
`etude-p1-ecs.md` §7, lues avec DEC-130 ; leurs fiches sont dans
`docs/plan/P1-bancs-preparatoires/ecs.md` (commit `5ba746a`), et les réponses de ce design à leurs
questions ouvertes sont au §12.

Ordre : L1, puis L2 (pendant la relecture de L1, DEC-082) et L3 (L3 implémente `Reflect` pour
`EntityHandle`) ; puis L4, L5, L6, L7, L8 l'un après l'autre ; L9 et L10 ensuite, en parallèle
(aucun fichier commun) ; L11 après L10. Aucun lot ne dépend
d'un lot postérieur :

- l'index des identités stables et les empreintes sont à L3, où `insert_reflected`,
  `create_now`, `apply_creation_batch` et le nœud « entités et journal » (L5) les trouvent ; le
  test d'invariance de L5 compare des empreintes de L3 ;
- la table de hiérarchie est à L7, mais ni L5 ni `CreationBatch` ne l'appellent par son nom : L3
  pose un **point d'extension**, l'observateur de structure (`StructureObserver`, interne à la
  crate), une liste de fonctions inscrites à la création du monde et appelées, dans l'ordre
  d'inscription, à la fin du nœud « entités et journal » et de `apply_creation_batch`, avec les
  enregistrements de structure de cette application. L7 y inscrit la tenue de la table. Sans
  L7, la liste est vide et rien ne change.

**Fichiers.** Chaque fichier a un seul propriétaire. `lib.rs` est à L3, qui y déclare tous les
modules de la crate ; pour ceux des lots suivants, L3 crée une **coquille** (un `mod.rs` qui ne
contient qu'un commentaire de module), qui appartient dès sa création au lot de son dossier, et
que L3 ne touche plus. Les tests
d'intégration vivent dans `crates/t3dd_ecs/tests/l<n>_*.rs`, au lot `n` ; les tests de
compilation qui doivent échouer sont des **exemples de documentation `compile_fail`**, dans la
documentation du module du lot qui porte le code (aucune dépendance de plus). Les lots L4 à L8
partent de `develop` après la fusion du lot qui les précède.

## 15. Amendements

Aucun depuis la validation du 2026-11-19 (DEC-225). Les reprises du design soumis sont listées au §13, la dernière
datée du 2026-11-19 (« Préparation de la validation sans les mesures »).

**Amendement 1 (2026-11-19, validé par DEC-227)**, en accord avec l'amendement 2 de
`core.md` :

- **`FieldPath` descend dans `t3dd_base`** (le lot `core-L1` ne pouvait pas le nommer depuis
  l'erreur du moteur) ; `t3dd_reflect` le réexporte et en garde le sens : rang de champ, indice
  d'élément, rang de variante puis de champ pour une énumération à données, aucun pas pour
  `Option` ; forme en noms par `write_path_names` ; capacité fixe (31 octets de rangs), vérifiée
  sur chaque type déclaré par `declared_types_fit_field_paths`, et `ReflectError::PathTooLong` pour
  un chemin trop long dans un type récursif (§3.14, §4, §14 L1) ;
- **la clé `hecs`** (`version = "0.11.2"`, `default-features = false`, `features = ["std"]`) ne
  s'écrit dans `[workspace.dependencies]` que si TM-E1 bascule vers `hecs`, avec l'amendement de
  bascule ; `core-L0b` ne l'a pas écrite (§14).

**Amendement 2 (2026-11-20, validé par DEC-233)** : ce que le lot `ecs-L1` (la réflexion) a précisé
là où l'esquisse du §4 laissait des points ouverts. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | `TypeDesc` porte `value_kind` (le genre d'un type seul, pour un réglage qui est un nombre) ; `TypeKind` garde ses quatre valeurs, et l'élément d'une liste ou d'une option est décrit par `fields[0]` ; `ValueKind::List` porte `fixed` (taille d'un tableau) ; `ValueKind::Timecode` porte la source de son format (`TimecodeFormatSource` : `Unset`, `Fixed`, `Field`) | §3.14, §4 |
| 2 | `FieldDesc` porte `aliases` (anciens noms, §3.14) ; `VariantDesc` porte `kind` (champs nommés ou par rang) et `texts` | §4 |
| 3 | le trait `Reflect` gagne, avec un comportement par défaut, `variant_rank`, `select_variant`, `item_count`, `resize_items`, `push_item` ; le trait `Reflected` (`VALUE_KIND`, `TYPE_DESC`, `from_reflected`), `desc_of::<T>` et `FieldDesc::of::<T>` sont ce que la dérivation (L2) implémente. Ce sont les seuls génériques publics de la crate, nécessaires aux types fournis `Option<T>`, `Vec<T>` et `[T; N]` | §4 |
| 4 | le champ `texts` est toujours présent ; son contenu, construit par des fonctions constantes, n'est gardé qu'avec l'option `descriptions`. Cargo réunit les options d'une crate pour tout le workspace : un descripteur écrit à la main ailleurs ne compilerait pas avec un champ conditionnel. `display` est rangé dans `TypeTexts` et `FieldTexts`, qui portent aussi `multi_edit`, `order`, `group`, `category` pour L2 | §3.14, §4 |
| 5 | `ReflectError` gagne `TooShort`, `TextInvalid`, `NoDefault`, `DuplicateField`, `UnexpectedEvent` (codes `ecs.reflect_*`) ; `ReadError` porte l'erreur, le chemin, la position dans le texte et ce que le champ admet (`Admitted`) ; `ValueEvent::Null` (le `null` de JSON) ; `ReflectSeed` porte `error` et `key` et s'emploie par `&mut seed` | §4 |
| 6 | les motifs de texte : un sous-ensemble documenté de la syntaxe de JSON Schema, écrit en Rust sûr, en temps linéaire et sans allocation (`pattern_matches`, `pattern_is_supported` ; retirés par l'amendement 31 point 36, la vérification passe par `TextPattern::matches`) ; aucune bibliothèque d'expressions régulières. L2 refuse à la compilation un motif hors du sous-ensemble | §3.14, §10 |
| 7 | la liste fermée des unités : celles de la lumière (`PhotometricUnit`), dB, dBTP, LKFS, échantillons, `none` explicite, et `Count(nom)` pour un compte (workers, cascades) | §3.14 |
| 8 | la clé de texte : des segments `[a-z][a-z0-9_]*` reliés par des points (`menu.start`) | §3.14 |
| 9 | la clé de cellule : le type porteur `CellCoords` et sa forme texte (`L3:12,-4,0`) vivent ici ; le `CellKey` de L3 s'y convertit, une seule forme texte | §3.14, §4 |
| 10 | un champ `read_only` se charge comme les autres (un champ `saved` et `read_only` doit se relire de la scène) ; seule l'écriture par chemin (`resolve_mut`) le refuse. Une commande qui écrit une valeur entière vérifie elle-même ces champs (`commandes-L1`) | §3.14 |
| 11 | un élément sans valeur de départ (référence d'entité, nom, identité) se crée à partir de la valeur lue dans une liste ou une option ; un composé sans valeur de départ est refusé (`NoDefault`) ; `[T; N]` exige une valeur par défaut de `T` | §3.14 |
| 12 | l'empreinte de forme (FNV-1a sur 64 bits) couvre noms, alias, genres, unités et espace couleur ; un espace couleur nommé par le projet compte par son nom dès que `NameKey::as_str` est constante (`core.md` amendement 15) | §3.14 |
| 13 | un champ requis : le lecteur part de la valeur de départ et accepte un champ absent ; un drapeau de champ requis, s'il faut, est tranché par `commandes-L1` | §3.14 |
| 14 | ajouts publics : `resolve` (lecture par chemin), `check_field_paths_fit`, `FieldPathOverflow` ; un indice de liste compte 5 octets ; pour un tableau fixe, le dernier indice réel | §4 |
| 15 | types fournis en plus : `Mat3`, `Vec4` (vecteurs et matrices écrits comme des listes de nombres, les matrices colonne par colonne), `WorldPosition` (liste de 3 nombres) ; et, ajoutés par L1 parce que seule cette crate peut les fournir : `ColorSpace`, `PhotometricUnit`, `TickIndex`, `NanoDuration`, que `reglages.md` emploie | §4 |

**Amendement 3 (2026-11-20, validé par DEC-233)** : ce que le premier tour de relecture d'`ecs-L1` a
trouvé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | `serde_json` prend l'option `float_roundtrip` dans `[workspace.dependencies]` : sans elle, la lecture d'un `f64` peut se tromper au dernier chiffre, et l'aller-retour exact (essai D) ne tient pas. `ecs-L1` écrit ce changement, seule exception à ses fichiers | §3.14, §10 |
| 2 | un flottant non fini (NaN, ±inf) est refusé à la lecture et à l'écriture par chemin (`OutOfRange`) : JSON ne sait pas l'écrire, il ne reviendrait pas | §3.14 |
| 3 | un nom lu passe par une règle que choisit l'appelant : `Intern` pour les scènes et les réglages ; `LookupOnly` pour les arguments des commandes, qui cherche le nom (`find_name`) et refuse un nom inconnu. Un client ne remplit donc pas la table des noms du moteur. Un nom n'est interné qu'après la lecture de la valeur entière | §3.14 ; `commandes.md` |
| 4 | après un refus, le champ refusé garde sa valeur d'avant la lecture (variante, option, élément de liste, coordonnée, code temporel) : l'appelant peut garder les entrées justes d'un document qui en contient de fausses | §3.14 |
| 5 | `check_bounds` descend dans les champs d'un composé imbriqué, sans allocation, et vérifie la forme d'une clé de texte : une commande qui écrit un composé entier voit un champ intérieur hors plage | §3.14 |
| 6 | les génériques publics de la crate sont ceux de l'amendement 2, point 3, plus `boxed_default<T>`, `value_as<T>`, `value_as_mut<T>`, s'ils restent utiles à la dérivation | §4 |
| 7 | le sous-ensemble des motifs n'admet l'échappement que des caractères de syntaxe (plus `-` dans une classe), et refuse un `]` ou un `}` seul, comme JSON Schema en mode unicode ; un motif est compilé une fois, sa classe en table d'intervalles | §3.14 |
| 8 | une plage posée sur une enveloppe se fusionne avec celle du champ intérieur, pour la lecture comme pour la règle des entiers de 64 bits | §3.14 |
| 9 | l'empreinte de forme mélange aussi le genre de l'élément d'une liste ou d'une option, et la source du format d'un code temporel | §3.14 |
| 10 | `t3dd_base` rend publiques une fonction des décimaux (`text.rs`) et `is_name_segment` (`label.rs`), que `label.rs`, `error.rs` et `t3dd_reflect` appellent : la règle `[a-z][a-z0-9_]*` et l'écriture des décimaux en un seul endroit. `ecs-L1` l'écrit, dans ces fichiers seulement | §4 ; `core.md` §4 |

**Amendement 4 (2026-11-20, validé par DEC-233)** : ce que le deuxième tour de relecture d'`ecs-L1` a
trouvé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | quand un document change le format d'un code temporel (champ voisin) et que le code temporel déjà en place ne va plus, c'est le champ du format qui est refusé et garde son ancienne valeur ; l'erreur porte sur lui | §3.14 |
| 2 | à la fin d'un composé, seuls les codes temporels dont le champ ou le champ de format a été donné par le document sont contrôlés : un document qui ne touche ni l'un ni l'autre ne coûte rien | §3.14 |
| 3 | `Reflected::starting()` donne la valeur de départ sans boîte ; la dérivation (`ecs-L2`) l'écrit depuis `Default` quand le type l'a, pour qu'une liste qui grandit n'alloue pas une boîte par élément | §3.14, §14 |
| 4 | l'empreinte de forme est figée à la fusion d'`ecs-L1` : un test garde les empreintes des types fournis, et tout changement de l'empreinte change ce test, exprès | §3.14, §12 |
| 5 | les fonctions publiques des décimaux de `t3dd_base` (amendement 3, point 10) écrivent dans un `&mut [u8]` assez grand, pour qu'un lecteur ou une cellule écrive sans copie intermédiaire | §4 ; `core.md` |

**Amendement 5 (2026-11-20, validé par DEC-233)** : ce que la conformité d'`ecs-L1` a trouvé. Le
statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | entrent au §4 : `NameRule` (`Intern`, `LookupOnly`), troisième paramètre de `ReflectReader::new` et de `ReflectSeed::new`, `ReflectSeed::names` ; `Reflected::ITEM_KIND`, `FieldDesc::item_kind`, `FieldDesc::without_flags` ; `Reflect::adopt_variant` et `Reflect::select_variant_with` (avec un comportement par défaut) ; `ValueEvent::Unsigned(u64)` ; `Unit::{count, is_valid, noun, FIXED, as_str, from_text}` (`Count` porte son texte entier, `count(<nom>)`) ; `copy_value`, `visit_composite`, `shape_hash`, `is_text_key`, `EXACT_JSON_INTEGER`, `CELL_COORDS_TEXT_BYTES`, `CellCoords::{write_text, parse}` ; `PatternError`, les variantes d'`Admitted`, le module `codes` et `codes::ALL`, `ReflectError::reason`, `ReadError::write_with_names`, `ReflectReader::root_desc`, `ReflectReader::next_error` (les erreurs qui suivent la première d'un même `push`, à lire après chaque erreur), `TextSpan::{NONE, through}` ; les constructeurs des descripteurs écrits à la main (`TypeDesc::{structure, tuple, enumeration, opaque, container, with_aliases, with_value_kind, with_texts}`, `FieldDesc::with_*`, `VariantDesc::{unit, with_named, with_ranked, with_aliases, with_texts}`) et leurs lectures (`TypeDesc::{is_wrapper, item, field_rank, variant_rank, same_type}`, `VariantDesc::{is_wrapper, field_rank}`, `FieldDesc::type_desc`) ; les méthodes de `NumericRange` (`contains_*`, `intersect`, `narrowed_to_f32`, `of_int`, `within_exact_json_integers`), de `ValueKind` (`is_scalar`, `label`, `refined_by`), les constantes et méthodes de `FieldFlags`, `EditorDisplay` et les méthodes des trois types de textes. Types fournis ajoutés à la liste du §3.14 : `RawHandle`, `AssetId`, `Rate`, `Timecode`, `TimecodeFormat`, `NameKey`, `CellCoords` | §3.14, §4 |
| 2 | deux codes d'erreur : `ecs.reflect_pattern_unsupported` (`ReflectError::PatternUnsupported`, un motif hors du sous-ensemble dans un descripteur écrit à la main) et `ecs.reflect_pattern_too_complex` (`ReflectError::PatternTooComplex`, un motif plus grand que le vérificateur) (retirés par l'amendement 31 point 36 (f)) | §4 |
| 3 | dans `t3dd_base` (amendement 3, point 10, et amendement 4, point 5) : les fonctions publiques des décimaux sont `write_signed_decimal`, `write_unsigned_decimal`, `read_signed_decimal`, `read_unsigned_decimal` et la constante `DECIMAL_64_BYTES` ; `ecs-L1` touche aussi `lib.rs` (réexports), `extension.rs`, `handle.rs` et `rate.rs` (appelants de l'écrivain) | §4 ; `core.md` |
| 4 | un document refusé quand un composé se ferme sur un événement mal placé rend aussi les erreurs des codes temporels et des formats de ce composé, après celle de l'événement | §3.14 |
| 5 | un tableau de taille fixe ou une liste refusés en entier (trop court, longueur hors bornes) gardent leur valeur d'avant la lecture, comme un champ (amendement 3, point 4) | §3.14 |
| 6 | entrent au tableau des constantes gardées en dur du §9 : `PROGRAM_CAPACITY` (256, taille du programme d'un motif ; au-delà, `pattern_too_complex`), `INTERVAL_CAPACITY` (256, intervalles d'une classe), `KEPT_PATTERNS` (4, motifs gardés sur la pile par `check_bounds`), et la version 1 des types fournis, nommée (`INTERVAL_CAPACITY` et `KEPT_PATTERNS` retirés par l'amendement 31 point 36) | §9 |
| 7 | une unité de compte s'écrit `count(<nom>)` en texte (`count(workers)`) ; un mot seul qui n'est pas une unité connue est refusé (`metre` n'est pas un compte). La dérivation (`ecs-L2`) suit cette forme | §3.14 |

**Amendement 6 (2026-11-23, validé par DEC-233)** : ce que le lot `ecs-L2` (la dérivation) a trouvé. Le
statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | `export_catalog(&[&'static TypeDesc], &mut dyn fmt::Write)`, `catalog_fingerprint`, `CatalogFingerprint` et `CATALOG_FORMAT` vivent dans `t3dd_reflect` (`src/catalog.rs`), sans `FrozenTypes`, que `t3dd_reflect` ne peut pas nommer : `ecs-L3` ou `ecs-L8` le branche sur `FrozenTypes`. Les types sont rangés par nom stable, aucune clé n'y entre ; l'empreinte couvre le format, puis le nom, la version et l'empreinte de forme de chaque type. `ecs-L2` écrit ces fichiers de `t3dd_reflect`, avec `src/derive_support.rs` | §3.22.7, §4, §14 |
| 2 | `t3dd_reflect::derive_support`, module caché, donne à la dérivation ce qu'elle ne voit pas dans le texte du type (un `Default`, une unité, un espace couleur, une plage qui tient dans le champ, la grammaire des noms), par des constantes vérifiées à la compilation. Son générique public `DefaultProbe<T>` est une exception écrite à la règle « pas de générique public » : il ne sert qu'à la dérivation | §4 |
| 3 | la syntaxe des motifs (lecture et compilation du sous-ensemble) est dans un fichier à part de `t3dd_reflect`, que la crate de macros compile aussi par `#[path]` pour refuser un motif à la compilation : une seule définition du sous-ensemble, sans code mort ni `expect(dead_code)` ; la recherche reste dans `pattern.rs` (ce fichier de syntaxe retiré par l'amendement 31 point 36 : la lecture et la compilation des motifs vivent seulement dans `t3dd_reflect_macros`, sous `src/pattern/`, et le fichier partagé par `#[path]` est `pattern_tables.rs`, la forme des tables et le réglage) | §3.14, §10 |
| 4 | un champ affiché comme couleur (`editor(display = "color")`) exige un `color_space` ; un espace nommé par le projet (`named:<clé>`) est accepté, sa clé vérifiée à la compilation par `NameKey::new`, constante (`core.md` amendement 18) | §3.14 |
| 5 | attributs : `name` obligatoire, `version` à 1 par défaut, variantes nommées en `snake_case`, type à paramètre refusé, `saved = bool` en plus de la liste du §3.14. `replicate = false` ôte le drapeau ; le sens d'un champ non répliqué se tranche en P9 | §3.14 |
| 6 | `t3dd_reflect` dépend de `t3dd_reflect_macros` et réexporte `#[derive(Reflect)]` : qui dérive ne dépend que de `t3dd_reflect` | §3.1, §4, §10 |
| 7 | les exemples de `reglages.md` s'écrivent `unit = "count(workers)"` ; une borne sur un champ `Rate` passe par la forme qu'en donne `reglages-L2` (le §3.14 n'a pas de plage de cadences) | `reglages.md` |

**Amendement 7 (2026-11-23, validé par DEC-233)** : ce que le lot `ecs-L3` (le monde) a précisé. Le
statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | fichiers : `EcsError` dans `src/registry/error.rs`, `EcsRules` et `EcsFacts` dans `src/registry/rules.rs`, `World` dans `src/entity/world.rs` ; les lots suivants ajoutent leurs champs à `World` et `WorldCells` et leurs variantes à `EcsError` par des correctifs de L3 (§14) | §14 |
| 2 | variantes d'`EcsError` : `WrongType`, `NoSuchRow`, `DuplicateComponent`, `DuplicateType`, `DeclarationRefused`, `TooManyTypes`, `CellKeyOutOfRange`, `NotToggle`, `NotRelation` ; `ModuleAbsent` porte un `NameKey` ; `AccessConflict` vient avec L6 (son code appartient à `t3dd_tasks`). Le gel refuse un commutateur ou un type `predicted` sur un magasin par clé, et une seconde clé de groupe dans un archétype | §4, §9 |
| 3 | `read_reflected` prend le magasin en exclusif le temps de la lecture (`atomic_refcell` n'imbrique pas deux emprunts dans une valeur rendue) ; `fingerprint`, `fingerprint_components`, `status` et `trim` rendent un `Result` (`Busy` si une cellule est empruntée) | §4 |
| 4 | `AppliedFrom::Immediate` pour un changement fait tout de suite (`create_now`…) ; `add_structure_observer` est public ; `BatchOrigin` est défini dès L3 | §3.19, §4 |
| 5 | un groupe par clé garde la liste de ses blocs, non une plage : un groupe qui grandit ne déplace aucune ligne, et l'ordre ne dépend pas de la taille des blocs | §3.18 |
| 6 | les commutateurs vivent dans le bloc, sous la porte interne du stockage : le bit appartient au bloc qu'on emprunte | §10 |
| 7 | `CellKey64` et `CellKey128` sont deux types publics, toujours compilés, avec `widen` et `try_narrow` ; `CellKey` est l'alias que l'option `cell-key-128` choisit | §3.22 |
| 8 | types définis par L3 : `MachineId(u32)` ; `WorldSeed([low, high])`, valeur simple que L5 fait ressource ; `ObjectLink` décrit comme une structure de deux `StableId` ; `AssetHandle` décrit comme un entier opaque de 64 bits, jamais enregistré | §3.20, §4 |
| 9 | la version d'un type, à côté de son compteur d'emprunt (§3.6), est une case `AtomicU64` de la cellule de chaque magasin, ajoutée par L4 par un correctif de L3 | §3.6 |
| 10 | API publique de L3 en plus : `create_reserved_now`, `cancel_reserved`, `remove_now`, `place` et `EntityPlace`, `has`, `contains`, `is_enabled` et `set_enabled_now`, `for_each_target` et `for_each_source`, `reserve_rows`, `StorageShare::{blocks, groups, rows, entity_at}`, `StoreRead::{block, block_mut}`, `ReflectedValues`, `BundleValue` et `BundleVisitor` | §4 |
| 11 | les blocs du monde sont comptés dans leurs comptes mémoire (`ecs.storage`…) dès L3 : par le chemin compté de `t3dd_alloc` s'il en a un pour des blocs, sinon par les fonctions de comptage que `t3dd_alloc` rend publiques (`core.md` amendement 19) | §3.22.8, §9 |

**Amendement 8 (2026-11-23, validé par DEC-233)** : ce que `commandes-L1` demande à la réflexion.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | trois drapeaux de champ : `FieldFlags::UNTRUSTED` (texte venu d'un client, jamais recopié dans une description), `TRUSTED` (texte du moteur, sûr) et `PATH` (un chemin de fichier : la porte le refuse dans une commande de jeu) ; attributs de dérivation `untrusted`, `trusted`, `path`. `commandes-L1` écrit les drapeaux dans `crates/t3dd_reflect/src/desc.rs` ; `ecs-L2` écrit les attributs | §3.14, §4 |

**Amendement 9 (2026-11-23, validé par DEC-233)** : ce que la relecture d'`ecs-L2` a trouvé.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | nom d'une variante en `snake_case` : une suite de capitales forme un seul mot (`RGB` → `rgb`, `HDRPq` → `hdr_pq`, `Foo_Bar` → `foo_bar`) ; un nom ainsi produit est stable, il s'écrit dans les fichiers | §3.14 |
| 2 | la dérivation refuse à la compilation, à l'endroit du nom ou de l'attribut : deux champs, deux variantes ou un alias de même nom ; `range` sur un champ qui n'est pas un nombre, `length` ou `pattern` sur un champ qui n'est ni un texte ni une liste, ou sur une enveloppe ; une clé autre que `default` à côté de `skip` ; un format de code temporel invalide (cadence nulle, images sautées hors de 30000/1001 et 60000/1001) | §3.14 |
| 3 | la plage posée sur un champ enveloppe s'écrit dans le genre du champ enveloppé (lu à la compilation dans le descripteur de l'enveloppe), puis se croise avec la plage intérieure (amendement 3, point 8) | §3.14 |
| 4 | la valeur de départ d'une structure suit la règle du §3.14 : chaque champ a un `default` ou un type qui a une valeur de départ (`starting()`, lu à l'exécution) ; le descripteur ne montre un défaut que pour un champ qui porte `default` | §3.14 |

**Amendement 10 (2026-11-23, validé par DEC-233)** : ce que les tests de `commandes-L1` ont trouvé.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | le lecteur de la réflexion applique en entrée la règle des entiers de 64 bits (`commandes.md` §3.3.1), sous une seule forme, celle du schéma : un entier dont la plage dépasse 2⁵³ se lit seulement en texte décimal, un entier dont la plage tient dans 2⁵³ seulement en nombre JSON ; l'autre forme est refusée avec le code de genre faux. Le lecteur et le schéma disent ainsi la même chose. La règle vaut pour l'entrée JSON des commandes (`ReflectSeed` pose `with_one_integer_form()`), pas pour le format texte des fichiers, qui lit un entier en nombre ; un compteur passé en argument reçoit une plage sous 2⁵³ et reste un nombre. Écrit par `commandes-L1` (le lecteur de `t3dd_reflect`, permis à ce lot pour cela), avec les deux entrées rendues à `validator_agrees_with_schema` | §3.14, `commandes.md` §3.3.1 |

**Amendement 11 (2026-11-23, validé par DEC-233)** : ce que la relecture d'`ecs-L3` a trouvé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | `EcsRules::chunk_target_bytes` est un `Option<u32>` : `None` (le défaut) la dérive de `chunk_l1_fraction` × le cache L1 lu, dans `bounded()` ; `bounded()` borne chaque champ par ses constantes MIN et MAX, fractions comprises | §3.3, §9 |
| 2 | empreinte d'identité : une référence vers une entité détruite s'écrit avec une étiquette à elle, distincte de celle d'une entité vivante sans identité ; les cibles d'un lien non ordonné s'écrivent dans l'ordre de leur identité (un ensemble, le même quel que soit l'ordre de pose) ; un lien ordonné (L5) garde son ordre | §3.20 |
| 3 | `fingerprint_components` rend aussi le nombre total de types couverts, pour qu'un appelant sache que sa place était trop courte | §4 |
| 4 | au gel, une table nom ou alias → clé refuse deux types de même nom, de même alias, ou un alias égal au nom d'un autre ; `type_by_name` la lit, sans parcours | §3.13 |
| 5 | `StoreRead::block_mut` refuse un type tenu par un index (`StableIdentity`) : une identité ne change que par le monde, qui tient l'index | §3.19 |
| 6 | option `cell-key-128` : le repli sur 64 bits mélange les 128 bits par un vrai hachage (un tour de `draw::block`), au lieu d'un XOR qui fait se croiser les champs ; les valeurs publiées du test changent | §3.22 |
| 7 | des variantes d'`EcsError` justes pour un numéro d'archétype inconnu, l'échec d'ouverture d'un compte mémoire et le débordement d'une colonne, au lieu de `UnknownType` et `Full` | §4 |

**Amendement 12 (2026-11-23, validé par DEC-233)** : ce que la relecture d'`ecs-L3` (tour 2) a trouvé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | un changement de structure du monde se signale par un drapeau « changement en cours », seul sur sa ligne de cache, par exclusion croisée : le changement pose le drapeau, barrière, puis vérifie que les magasins visés sont libres ; une part emprunte sa propre cellule, barrière, lit le drapeau et rend `Busy` s'il est posé. Côté part, une seule lecture d'une ligne que personne n'écrit pendant une frame ; les deux opérations atomiques par magasin et par tâche du §3 restent les seules écritures | §3, T-ECS-1 |
| 2 | `reserve_rows(archetype, rows, group: Option<u128>)` réserve les lignes et la liste de blocs du groupe nommé par la valeur de sa clé (`GroupKey::group_value()` ; le groupe sans clé si `None`) ; aucune allocation ensuite pour ce groupe. La valeur et non la clé : `GroupKey` est `Copy`, donc pas un objet dynamique, et un paramètre générique obligerait à nommer le type à chaque `None` | §4 |

**Amendement 13 (2026-11-23, validé par DEC-233)** : `ecs-L2` se fusionne sans attendre `commandes-L1`. Les attributs de dérivation `untrusted`, `trusted` et `path` (amendement 8) sont écrits par une seconde passe, `ecs-L2b`, dès la fusion de `commandes-L1` : `crates/t3dd_reflect_macros/**` et ses tests de refus dans `crates/t3dd_reflect/src/derive_refusals.rs`, avec `derived_flags_equal_handwritten` (un champ marqué donne le même drapeau que `FieldFlags` posé à la main). Elle passe la relecture complète et la conformité comme un lot. | §14 |

**Amendement 14 (2026-11-23, validé par DEC-233)** : ce que la conformité d'`ecs-L2` a trouvé.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | entrent dans les fichiers d'`ecs-L2`, en plus des exceptions des amendements 6 et 13 : `crates/t3dd_reflect/src/shape.rs` (`Fnv` visible dans la crate), `unit.rs` (`from_text` constant), `crates/t3dd_reflect/tests/derive/**`, et, dans `tests/reflection/`, `main.rs`, `contract.rs`, `recorder.rs` (la partie commune des tests) | §14 |
| 2 | l'exception à « pas de générique dans une API publique » (amendement 6, point 2) couvre aussi `derive_support::made_from<T>` et `WithoutDefault<T>`, appelés par le seul code généré ; `number_range` est privé | §4 |
| 3 | `ecs-L2b` possède aussi `crates/t3dd_reflect/src/catalog.rs` : le mot de chaque drapeau de champ vit à un seul endroit, à côté du drapeau dans `desc.rs`, et un test vérifie que chaque drapeau en a un ; le catalogue porte alors `untrusted`, `trusted`, `path` | §14, amendement 13 |
| 4 | une seule grammaire des noms à points (`is_stable_name` appelle `is_text_key`, ou l'inverse) et une seule comparaison d'octets constante, `t3dd_base::same_text` (`label.rs`, réexportée par une ligne de `lib.rs`) | §3.14 |

**Amendement 15 (2026-11-23, validé par DEC-233)** : ce que la relecture d'`ecs-L3` (tour 3) a trouvé.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | un changement de structure prend en exclusif, au moment de sa vérification, les magasins et dispositions qu'il touchera, et les garde jusqu'à sa fin : une part qui arrive ensuite, même pour un instant, rend `Busy` sans jamais faire échouer le changement à moitié. Le drapeau de l'amendement 12 reste ce qu'une part lit ; les gardes sont ce que le changement tient | §3, amendement 12 |
| 2 | une part emprunte les dispositions une fois par tâche : `StorageShare::layouts()` rend une lecture (`LayoutsRead`) qui porte `blocks`, `groups`, `rows`, `entity_at`, sans nouvel emprunt ni barrière par appel | §4 |
| 3 | `reserve_rows` refuse un groupe qui ne correspond pas à l'archétype (`None` sur un archétype groupé, `Some` sur un archétype sans groupe) ; plusieurs groupes nouveaux réservés à la suite ont chacun leur liste et leur place | §4, amendement 12 point 2 |
| 4 | `trim` vérifie toutes les colonnes de tous les archétypes visés avant de rendre quoi que ce soit ; le rapport compte tout ce qui a été rendu | §3.10 |

**Amendement 16 (2026-11-23, validé par DEC-233)** : ce que la conformité d'`ecs-L3` a trouvé.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | entrent au §4 : `StructureKind`, `StructureRecord`, `BlockRead`, `BlockWrite`, `FingerprintsWritten`, `RelationDecl`, `RelationOrder`, `CellKeyPart`, `LayoutsRead` ; `TypeRegistry` (`freeze`, `key_of`, `key_of_decl`, `keys_by_name`, `name_of`) ; `IDENTITY_MODULE`, `IDENTITY_TYPES`, `STORAGE_ACCOUNT`, `ENTITIES_ACCOUNT` ; `ComponentDecl::{of_cloneable, with_*, toggled}` ; `CellKey128::folded` ; `unrelate_now` rend `Result<bool, EcsError>` (vrai si un lien existait). Les constantes de défauts et de bornes de `registry/rules.rs` sont `pub(crate)` (lues par `src/settings` à L8) | §4 |
| 2 | entre dans les fichiers d'`ecs-L3` : `crates/t3dd_ecs/tests/l3_world/**` | §14 |
| 3 | une seule fonction FNV-1a constante : `t3dd_reflect::shape::Fnv` (`start`, `bytes`, `value`), rendue publique avec le module `shape` (`pub mod shape;` dans `lib.rs`, les autres éléments restant `pub(crate)`) ; `RuleId::of_name` l'appelle | §3.19 |
| 4 | une destruction en cascade vérifie et prend tous les magasins de toute la cascade une fois au départ : elle va au bout ou refuse avant de commencer | §3.18 |
| 5 | les compteurs d'emprunt des blocs d'une colonne sont chacun sur leur ligne de cache (`CacheAligned`), comme les magasins (§6.4) | §6.4 |
| 6 | l'empreinte des composants parcourt les entités une seule fois, avec un hacheur par type couvert, gardés d'un appel à l'autre (zéro allocation en régime établi) | §3.20 |

**Amendement 17 (2026-11-23, validé par DEC-233)** : ce que `scene-L1` a demandé à la réflexion. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | le lecteur de valeurs de la réflexion accepte `inf` et `-inf` pour un champ flottant (`nan` reste refusé) : une scène garde et relit un infini (`scene.md` amendement 5 point 4) | §3.7 |
| 2 | le lecteur de valeurs est réutilisable : ses piles se gardent d'une valeur à l'autre (`clear` sans rendre la mémoire) ; un chargement n'alloue plus par composant (DEC-080) | §3.7, §4 |
| 3 | les deux points sont écrits par `ecs-L2b`, qui part dès la fusion de `commandes-L1` | §14 |

**Amendement 18 (2026-11-23, validé par DEC-233)** : ce que l'écriture d'`ecs-L2b` a précisé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | entrent dans les fichiers d'`ecs-L2b` : `crates/t3dd_reflect/src/desc.rs` (la table `FieldFlags::WORDS`), une ligne de `lib.rs` (l'export de `ReaderStacks`), `crates/t3dd_reflect/tests/derive/catalog.rs` (les huit mots attendus) et `docs/manual/reflection.md` (les clés `untrusted`, `trusted`, `path` et la lecture des infinis) | §14 |
| 2 | `ReaderStacks` et `ReflectReader::reusing(cible, inconnus, noms, &mut piles)` entrent au §4 ; `ReflectReader::new` reste | §4 |
| 3 | `untrusted`, `trusted` et `path` ne contrôlent pas le genre du champ (la marque passe à l'élément d'une liste, d'une option, d'une enveloppe) ; seuls `untrusted` avec `trusted`, une marque donnée deux fois et une marque à côté de `skip` sont refusés | §3.14 |
| 4 | une plage posée sur un champ flottant refuse un infini qu'elle ne contient pas ; une position dans le monde reste finie ; l'écriture par chemin et la sortie JSON refusent un infini (amendement 3) | §3.7 |
| 5 | une valeur venue d'une scène garde ses infinis jusque dans le monde : `insert_reflected` vérifie les bornes en mode « infini gardé » (la plage s'applique, un infini hors plage est refusé) ; l'écriture par chemin et la sortie JSON gardent leur refus. La règle d'un infini face à une plage vit à un seul endroit, `Ranges::check_infinity` de `bounds.rs`, que le lecteur appelle ; `bounds.rs` et `crates/t3dd_ecs/src/registry/frozen.rs` (l'appel de l'insertion) entrent dans les fichiers d'`ecs-L2b` | §3.7, §14 |
| 6 | `#[derive(Reflect)]` accepte `#[reflect(crate = "chemin")]` : le code produit nomme ce chemin au lieu de `::t3dd_reflect` ; les macros des commandes le passent (`t3dd_command::__macro_support`), et une crate qui déclare ses types d'arguments ne dépend que de `t3dd_command` (`commandes.md` amendement 20 point 2). Écrit par `ecs-L2b` | §3.14, §14 |
| 7 | entrent au §4 `check_bounds_keeping_infinities(field, value)` (la vérification des bornes de l'insertion venue d'une scène) et son export dans `lib.rs` ; entrent dans les fichiers d'`ecs-L2b` `crates/t3dd_reflect/src/reader.rs`, `tests/reflection/allocation.rs`, `tests/reflection/refusals.rs` et `TypeDesc::same_type` de `desc.rs` (l'adresse et la forme comparées avant le nom) | §4, §14 |


**Amendement 19 (2026-11-24, validé par DEC-233)** : ce que la conformité de `commandes-L2` demande à la réflexion. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | les bornes de `#[reflect(range(…))]` et de `length(…)` acceptent, en plus d'un nombre écrit, le chemin d'une constante (`range(0..=COUNTER_MAX)`) : une borne partagée par plusieurs champs s'écrit une fois ; la vérification qu'une borne est finie et que `min <= max` se fait alors à la compilation par une constante (`const _`) ; écrit par `commandes-L2` dans `t3dd_reflect_macros` et `t3dd_reflect::derive_support` (exception à la propriété d'`ecs-L2b`, déjà fusionné) ; le code produit passe par `derive_support::NamedBound<T>`, réservé au code des macros (implémenté seulement pour les entiers de largeur fixe et les flottants), seule exception à « pas de générique dans une API publique entre crates », comme le reste de `derive_support` | §3, §14 |
| 2 | `DetachedColumn` gagne `clear()` (vider sans un appel dynamique par ligne), écrit par `scene-L2` dans `t3dd_ecs` (exception à la propriété des lots de l'ECS, déjà fusionnés) | §4, §14 |
| 3 | `FrozenTypes` gagne `stamp() -> u64`, un numéro tiré d'un compteur global à chaque `freeze` (une copie le partage, deux gels ne l'ont jamais) : un cache qui dépend des types les reconnaît par lui, jamais par leur adresse ; écrit par `scene-L3` dans `t3dd_ecs` (exception à la propriété des lots de l'ECS, déjà fusionnés ; `scene.md` amendement 16 point 1) | §4, §14 |

**Amendement 20 (2026-11-24, validé par DEC-233)** : ce que l'écriture d'`ecs-L4` a précisé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | le pas du monde : `World::open_step(VersionRange)` l'ouvre (refusé tant qu'une liaison de stockage vit, `ecs.step_open` quand un pas est déjà ouvert) ; `World::enter_node(WorldVersion)` pose la version d'écriture du nœud qui commence (sans lui, un nœud exclusif marquerait trop bas et un système passé avant lui raterait le changement ; une version hors du pas rend `ecs.version_out_of_step`) ; `written_in(&mut self, …)` répond et **ferme** le pas, d'où `&mut` ; `abandon_step` le quitte après une faute ; lectures `version()`, `step()`, `type_version()`. Le conducteur (`frame-L3`) appelle `open_step` à l'ouverture du pas et `enter_node` à l'entrée de chaque nœud ; `frame-L5` lit `written_in` | §3.9, §4 |
| 2 | `NodeSet` (l'ensemble des nœuds exécutés que lit `written_in`) est défini dans `t3dd_ecs` ; c'est le conducteur qui le remplit, des nœuds qu'il a lancés (`frame-L3`, lu par `frame-L5`) : `t3dd_tasks` est sous `t3dd_ecs` et ne connaît pas ce type, son `RunReport` ne change pas | §3.9, §4 |
| 3 | `World::declare_node_writes(NodeRank, &[ComponentKey])` et `clear_node_writes`, appelés hors d'un pas, remplissent la table des types écrits par nœud que lit `written_in` ; `ecs-L6` les appelle à la liaison d'un graphe | §3.9, §4, §14 |
| 4 | trois codes neufs : `ecs.step_open`, `ecs.version_out_of_step`, `ecs.query_refused { ty, reason }` (requête sur un type rangé par clé, ou emprunt refusé) | §9 |
| 5 | un changement immédiat (`create_now`, `destroy_now`, etc.) écrit le journal de structure même hors d'un pas (les commandes de la frontière passent avant l'étape (f)) ; hors pas, la borne `ecs.log.max_bytes` s'applique enregistrement par enregistrement ; `World::reserve_log` fait la place avant un gros lot | §3.6, §4 |
| 6 | le journal de structure est un anneau unique avec une marque de segment par pas, au lieu d'un `FrameBuffer` par segment (`FrameBuffer` n'a pas de `reserve`) ; le contrat ne change pas (borne en pas et en octets, trou compté pour un lecteur trop ancien) ; nouveau compte mémoire `ecs.log` ; les segments se lisent en avançant seulement | §3.6, §6 |
| 7 | la version d'un type monte aussi avec la structure (création, destruction, ajout, retrait, liens) ; une ligne neuve compte comme changée, une ligne déplacée garde sa marque | §3.6 |
| 8 | où vivent les marques : celles d'un bloc dans la cellule du bloc (`ChunkMeta`, sous la porte du stockage), la version de colonne dans la colonne, la version de type dans la case du magasin, pour toutes les clés | §3.6, §6 |
| 9 | `StoreRead::block_mut` prend une version et marque tout le bloc à la première écriture (correctif de L3 : sans lui, une écriture par cette voie n'était vue par personne) ; `ecs-L4` corrige les fichiers de L3 qui l'appellent (`src/entity/**`, `src/registry/decl.rs`, `error.rs`, `src/storage/**`, `tests/l3_world/shares.rs`, `storage.rs`) | §4, §14 |
| 10 | API des requêtes : `QueryState<D, F>` (`new`, `plan`, `plan_world`, `accesses`, `matched_archetypes`), `QueryRun { version, since, blocks }`, `World::query`, `StorageShare::query` ; les parcours rendent un `Result` (un emprunt refusé rend `Busy`) ; `AccessMode` est défini à L4, `AccessList` reste à `ecs-L6` | §3.7, §3.9, §4 |
| 11 | groupes : `group(key: u128)` (la clé de l'amendement 12), `GroupView`, `GroupIter`, `GroupInfo` | §3.7, §4 |
| 12 | `for_each_chunk` et `for_each_run` rendent les mêmes suites de lignes ; `ChunkView`, `ChunkWrite` et `RowRef` (pour `get`) entrent au §4 | §3.7, §4 |
| 13 | la tranche suivie compare par `PartialEq` jusqu'à `ecs-L6`, qui écrit par `#[derive(Component)]` un trait `SameBits` (comparaison des champs sans court-circuit, sur les motifs de bits) que la tranche suivie prend alors : c'est lui qui la fait se vectoriser (§3.6). D'ici là un NaN, jamais égal à lui-même, marque sa ligne à chaque écriture : effet bénin (une marque de trop) | §3.6, §14 |
| 14 | `require_log_window` rend un `Result` ; lectures du journal : `LogReaderId`, `LogRead`, `log_since` (sur le monde et sur une part), `ChangedRows::for_each` qui rend un `ChangedRowsReport` ; `WorldStatus` gagne `version`, `log_gaps`, `log_oversized_steps` | §4, §9 |
| 15 | trois constantes entrent au §9 : `DATA_TYPES_MAX` = 64 (types d'un n-uplet de requête, filtres compris), `FILTER_STORES_MAX` = 8, `WORD_ROWS` = 64 (lignes par mot de marques) | §9 |
| 16 | fichiers d'`ecs-L4` : `tests/l4_world.rs` et `tests/l4_world/**` (comme l'amendement 16 pour L3), `docs/manual/queries.md` et sa ligne dans `docs/manual/README.md` ; au manifeste, `t3dd_tasks` (DEC-234) | §14 |
| 17 | `Query::get` vérifie l'archétype du handle mais n'applique pas les filtres de lignes (`RowsChanged`, `Enabled`) : ce qu'elle rend est la ligne, pas un verdict de filtre ; le §4 le dit | §3.7, §4 |
| 18 | `RowsAdded<T>` ne se lit pas aux marques : c'est un paramètre de système qui lit les ajouts au journal de structure, comme les réactions (§3.6), écrit par `ecs-L6` ; d'ici là, `RowsChanged<T>` voit les lignes neuves (point 7) | §3.7, §14 |
| 19 | vont à `ecs-L5` : les ressources dans `written_in` (le cas « seule `SimClock` avance ») et le vidage des voies différées par `abandon_step` ; vont à `ecs-L6` : les activations, `get_mut` par handle, les requêtes sur les types rangés par clé (refusées jusque-là par `ecs.query_refused`), les zones Tracy des parcours, un test sur de vrais workers de l'ordonnanceur | §14 |

**Amendement 21 (2026-11-24, validé par DEC-233)** : ce que la relecture complète d'`ecs-L4` a tranché. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | la frontière entre deux pas a sa propre version : hors d'un pas, `version()` vaut la fin `E` du dernier pas, les changements immédiats (commandes de la frontière, chargements) portent `E` et vont dans un segment du journal à cette version, à eux ; `open_step` refuse une plage qui ne commence pas après `E` (`ecs.version_out_of_step`) ; le conducteur laisse donc une version entre deux pas (`frame-L3`) ; un lecteur hors du jeu lit après les commandes de la frontière (le nœud de lecture du §3.16) et garde `version()` comme curseur : il ne rate ni ne relit rien. Aucun changement ne disparaît du journal sans trou compté | §3.6, §3.9 |
| 2 | `written_in` compte le pas comme écrit quand un enregistrement du journal n'a pas pu s'écrire pendant le pas (`log_unwritten_until` au-delà du début du pas) : jamais de « rien d'écrit » sur un vrai changement ; il s'arrête au premier enregistrement plus ancien que le pas (coût constant, DEC-080) | §3.9 |
| 3 | la fenêtre de lecture compte les pas finis (`require_window(r, k)` garde k pas finis) ; elle est bornée comme `ecs.log.retained_ticks` (65 536 pas au plus) ; la table des segments compte dans `ecs.log.max_bytes` ; un pas seul qui dépasse `ecs.log.max_bytes` est gardé jusqu'à sa fin et compté (`log_oversized_steps`) | §3.6, §9 |
| 4 | `reserve_rows` réserve aussi la place du journal de structure des lignes réservées : un chargeur appelle une seule réserve | §3.10, §4 |
| 5 | `enter_node` hors d'un pas, et `StorageShare::query` (ou `QueryRun`) avec une version hors du pas ouvert ou un `since` après `version`, rendent `ecs.version_out_of_step` : la plage du pas ouvert est tenue dans `WorldCells`, lue par une part | §3.9, §4 |
| 6 | les accès d'une requête déclarent ce qu'elle emprunte : `With<T>` et `Without<T>` ne lisent pas le magasin de `T` et ne déclarent pas de lecture (`AccessMode::Present`, qui n'entre en conflit avec rien, si `ecs-L6` en a besoin pour l'activation) ; un type déclaré deux fois l'est une fois | §3.7, §3.9 |
| 7 | le nombre de blocs utilisés d'un archétype est tenu à jour (compteur et sommes partielles par groupe), jamais recompté à chaque appel ; `Query::get` emprunte la table des entités et les dispositions une fois, à l'ouverture de la requête, pas à chaque appel (DEC-080) | §3.7, §6 |
| 8 | un bloc vidé puis repris remet ses marques à zéro ; une version n'est montée qu'après la dernière opération qui peut échouer (`Busy` ne marque rien) ; ce que `trim` rend du journal est compté dans `ecs.log` | §3.6, §3.10 |
| 9 | les tests portent les noms du §12 (`rebase_loses_nothing`, `tracked_write_marks_only_changes`) ; le mot « bilan » ne reste ni dans le code ni dans un message : `written_in` dit « the step's write summary » | §12 |
| 10 | ce que les corrections d'`ecs-L4` ont précisé : hors d'un pas, une exécution (`QueryRun`, `block_mut`) ne marque qu'à la version de la frontière (plage `[E, E+1)`) ; un pas vide est refusé par `open_step` ; `World::query` refuse un `since` après la version courante ; les faits et règles de la machine de test sont communs aux tests de L3 et de L4 (`tests/common/machine.rs`, exception aux fichiers de L3) | §3.9, §4, §14 |
| 11 | ce que le tour 2 de la relecture d'`ecs-L4` a tranché : une requête monte la version des types qu'elle a écrits à la fin de chaque parcours (pas à sa destruction), pour qu'un second parcours ou une autre requête du même nœud voie l'écriture ; un pas qui dépasse seul `ecs.log.max_bytes` est compté à sa fermeture (`close_step`), et son segment n'est pas jeté d'un bloc par le premier changement de la frontière qui suit ; la réserve du journal est plafonnée à `ecs.log.max_bytes` et rend `Full` si la mémoire manque (jamais d'arrêt du programme) ; le compteur d'emprunt de la table des entités est seul sur sa ligne de cache ; une requête n'emprunte la table des entités qu'au premier `get` | §3.6, §3.7, §6 |
**Amendement 22 (2026-11-25, validé par DEC-233)** : ce que l'écriture d'`ecs-L5` a montré. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | les ressources et les événements se déclarent par un `ResourceSet` à part (`TypeRegistry::declare_resources`), pas par deux champs neufs de `ComponentSet` : les déclarations existantes (`t3dd_scene`, lots en cours) ne changent pas | §4 |
| 2 | `World` implémente `WorldRead` et `WorldAccess` dès L5 (`drain_sent_commands` en a besoin) ; `StorageReadView` reste à L8 | §14 |
| 3 | `extract` ferme la sélection par les liens `follow` seuls jusqu'à L7 (la hiérarchie), exige un lot vide, et **déplace** les valeurs en mode `Move` (jamais une copie suivie d'une destruction : à corriger à la relecture complète, DEC-080) | §3 (extraction) |
| 4 | `EcsFacts.step_nanos` : la durée nominale du pas, base du budget d'horloge d'un lot `Service` | §9 |
| 5 | le nœud de plan applique lui-même la table des entités, les magasins par clé, les liens et les identités (et, en `remote`, l'autorité et `Predicted`), qu'il relit pour les enregistrements suivants ; le nœud 3 n'écrit que le journal et les observateurs ; `on_destroy` se consulte à la destruction | §3 (application) |
| 6 | `World::set_local_machine` ; `WorldSeed([0,0])` naît avec le monde et `set_world_seed` pose la vraie graine ; `PlayersResource` et `BoundaryReadsResource` sont déclarées par le socle et insérées par le conducteur (`frame-L3`) | §3.16 |
| 7 | `ReduceInOrder` : un arbre par groupe, puis la somme des groupes et des archétypes dans l'ordre | §3 |
| 8 | `RemovedRowSink`, `RecordCheck` et `StructureObserver` exigent `Sync` (`WorldRead: Sync`) | §3.16 |
| 9 | `apply_nodes` et `trim_nodes` prennent `&FrozenTypes` ; le monde est l'entrée possédée d'un lot (`impl RunInput for World`) : `frame-L3` s'y accorde | §3, `frame.md` |
| 10 | `set_ref` prend une `ComponentKey` en plus du chemin du champ | §4 |
| 11 | l'API du différé reste interne (`add_writer(SystemId)`, `set_lanes`, `begin_writes`, `write_deferred`) jusqu'au paramètre de système de `ecs-L6`, qui la rend publique et traite les sous-passes | §14 |
| 12 | `create_n` et `insert_matching` copient côté file de valeurs ; un type qui ne se copie pas est refusé (`NotCopyable`) | §4 |
| 13 | la copie de retour en arrière de `PlayersResource` passe par `PlayerTable::copy_into` (`t3dd_command`), sans allocation (à corriger à la relecture complète : `clone_from` alloue) | §3.16 |
| 14 | les commandes envoyées par les systèmes sont drainées au nœud 1 même si leur voie est encore à l'état `WRITTEN` | §3 |
| 15 | fichiers hors de la liste d'`ecs-L5`, permis : les correctifs de L3 et L4 (`storage/**`, `registry/**`, `entity/**` dont `entity/pairs.rs` pour les liens ordonnés, `change/step.rs`, `lib.rs`, `Cargo.toml`, `tests/common/machine.rs`), le dossier `tests/l5_world/`, la dépendance de test `t3dd_topology`, la page `docs/manual/deferred-changes.md` | §14 |
| 16 | `world_batch_cut_by_rows` tourne sans ordonnanceur (`apply_creation_batch` est exclusif) ; son invariance se prouve par la taille de bloc et la vitesse de la machine | §14 |
| 17 | (DEC-080, demande de `scene-L8`) lecture typée publique de l'identité stable d'une entité : `World::stable_id_of(&self, EntityHandle) -> Result<Option<StableId>, EcsError>` (place de l'entité, puis la colonne d'identités en lecture partagée ; ni emprunt exclusif, ni réflexion, ni allocation), dans `entity/world.rs` (permis par le point 15) ; écrite par `ecs-L5` pendant sa relecture complète, avec un test (identité posée, entité sans identité, entité détruite) | §3, §4 |

**Amendement 23 (2026-11-25, validé par DEC-233)** : ce que la première relecture complète d'`ecs-L5` a tranché. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | **un plan d'application ne laisse jamais le monde à moitié changé** : une réserve d'entité refusée (`ecs.entity.max` atteint) rend la création refusée et comptée, le plan continue ; si le plan rend quand même une erreur, les pas déjà planifiés vont aux magasins (`finish`) avant l'erreur, et l'abandon du pas les rejoue ; tout ce qui peut échouer au rejeu d'un magasin (valeur copiable, valeur présente) se vérifie au plan, et un rejeu qui échoue au milieu reprend au premier pas non fait, les magasins suivants rejoués quand même, la fin de l'application faite | §3 (application) |
| 2 | en `remote`, les opérations en masse (`destroy_matching`, `insert_matching`, `remove_matching`) et la cascade `DestroySource` contrôlent l'autorité entité par entité : un changement d'une entité étrangère est retiré et compté, comme les changements d'une seule entité (§3.17.1) | §3.17.1 |
| 3 | `create_n` d'un type dont la file de valeurs ne copie pas est refusé au rédacteur (création multiple entière, comptée), jamais au magasin | §4 |
| 4 | **`CreationBatch`** : un handle local porte sa section et sa ligne (jamais un rang global qui dépend du remplissage) ; chaque section tient son nombre de lignes, fixé à la préparation et figé ensuite (une entité sans colonne compte une ligne) ; `extract` prend ses références locales au lot (une seule numérotation) ; un lot fait pour d'autres types que ceux du monde (`FrozenTypes::stamp`), ou aux colonnes inégales, est refusé avant toute ligne (`WrongType`) ; `World::cancel_creation_batch` rend les handles réservés non appliqués (chargement annulé) ; une ligne hors de tout groupe est refusée au premier appel ; un lien dont une extrémité est refusée est compté et retiré ; les liens faits sortent de la liste | §3 (lots) |
| 5 | `extract` en `Move` **déplace** (point 22.3, `take_detached`) et ferme d'office la sélection par les liens `DestroySource` vers une entité choisie (ces entités partiraient de toute façon), comptées dans le rapport ; les liens entrants d'une entité hors sélection, perdus, sont comptés (`incoming_links_dropped`) ; une seule application signalée aux observateurs pour toute l'extraction | §3 (extraction) |
| 6 | le drainage d'une voie encore `WRITTEN` (point 22.14) joue les commandes dans l'ordre de la clé (ligne, rang) : le bloc est trié une fois, à sa fermeture, pour ses deux lecteurs | §3 |
| 7 | **une version par copie de réglages** (§3.10 tel qu'écrit) : changer un jeu de réglages ne réveille que les systèmes qui le lisent, et `written_in` ne compte que lui | §3.10 |
| 8 | la clé du générateur suit `WorldSeed` à chaque écriture (insertion, retrait, restauration du retour en arrière), pas seulement `set_world_seed` ; `resources_written_in` voit aussi une ressource écrite hors des nœuds (commande au nœud 1, table des joueurs) | §3.16 |
| 9 | le vidage S5 d'un magasin garde au moins les morceaux promis par une réserve (`promised`) ; le compte de mémoire tenue (`held`) de l'application compte toutes ses listes, et `trim` rend `doomed`, `touched`, et rien tant qu'un plan est en attente | §3, §9 |
| 10 | `PlayerTable` et `BoundaryReads` sont des ressources du monde par eux-mêmes : les types d'enveloppe `PlayersResource` et `BoundaryReadsResource` et le mécanisme `Wrapped` disparaissent (un seul chemin pour une ressource) ; `RollbackCopy` s'implémente sur `PlayerTable` (copie par `copy_into`, sans allocation) ; ces noms se lisent ainsi partout où `ecs.md` et `commandes.md` citent les anciens ; écrit par `ecs-L5` avec l'exception de `t3dd_command` qu'il demande | §3.16, `commandes.md` |
| 11 | les copies de réglages du monde passent par `PublishedCopies`, ce qui demande à `t3dd_settings` de dire, jeu par jeu, s'il a été appliqué ou refusé, et de garder les champs changés (`into_sets` ne les jette plus) : écrit par `frame-L3`, qui dépose les copies dans le monde (`SettingsFanout::deposited`), avec l'exception dans `t3dd_settings` | §3.10, `reglages.md` |
| 12 | ce que le tour 3 de la relecture d'`ecs-L5` a tranché : un plan arrêté au milieu d'un bloc rend les numéros d'entité réservés par ses créations non planifiées ; un `set_ref` vers un champ en lecture seule est refusé, et un champ que la valeur n'a pas à l'écriture (autre variante) est compté refusé sans monter la version de son type ; ce qu'un appel de `write_queued_now` a appliqué reste lisible après son erreur par `World::last_apply_report(&self) -> &ApplyReport` (la signature de `write_queued_now` ne change pas) ; `extract` en `Move` trouve les marqueurs de chaque section une fois | §4, §3 |
| 13 | ce que la conformité d'`ecs-L5` a tranché : **borne de `ecs.entity.max`** : 2³² − 1 − 2¹⁶ (4 294 901 759) au lieu de 2³² − 1, parce que les 2¹⁶ index juste sous `u32::MAX` sont les références locales d'un `CreationBatch`, une par section (`MOST_SECTIONS` = 2¹⁶, point 4) ; le §9 et le §3 se lisent ainsi ; constantes du §9 : `MOST_SECTIONS`, `REFERENCE_DEPTH`, `PENDING_GENERATION_BASE`, `LOCAL_TOP` (constantes de format, pas des réglages : elles fixent la forme des index) ; **un lien `ordered` déclaré à la main** (`RelationDecl::ordered` par `with_relation`) sans clé d'ordre est refusé au gel, avec sa raison ; **l'API du différé est publique dès `ecs-L5`** (`add_writer`, `set_lanes`, `begin_writes`, `write_deferred`) : les tests d'intégration et les outils s'en servent ; le manuel la présente comme l'API de bas niveau, et dit que le paramètre de système d'`ecs-L6` (qui traite les sous-passes) est la façon ordinaire d'écrire (le point 22.11 se lit ainsi) ; tests d'allocation demandés en plus : l'émission et la lecture des événements, et la copie des réglages au pas 1c, n'allouent rien (`*_allocates_nothing`) ; **le test d'identité entre architectures** (§13 question 4, B5 `prep-ecs-xarch`) est écrit à `ecs-L5` : 100 pas d'un monde dont les systèmes n'emploient que les maths de `t3dd_math`, empreintes par composant comparées à des empreintes de référence versionnées (un bit d'écart échoue) ; joué ici sur la machine du moment, puis par l'étape de CI `xarch-identity` (`core-LT7`) sur arm64, x86-64 et `wasm32-wasip1` ; exceptions de fichiers d'`ecs-L5` : `crates/t3dd_scene/tests/diff.rs` (suite mécanique d'un changement d'API) et la ligne du sommaire de `docs/manual/README.md` ; demande à `ecs-L8` : `WorldSeed` est opaque aux commandes génériques de ressources, donc une commande dédiée la pose (rejouer une partie demande de poser la graine) | §3, §4, §9, §13, §14 |
| 14 | ce que les corrections de la conformité d'`ecs-L5` ont montré : le test d'identité entre architectures (cible `l5_architectures`, empreintes de référence dans `tests/l5_architectures/reference.txt`) se joue **avec `t3dd_math/deterministic`** (`required-features`), seule voie dont le §3.16 point 2 promet l'identité d'une architecture à l'autre ; l'étape `test-all-features` le joue, et l'étape de CI `xarch-identity` de `core-LT7` passe cette option (demande à `core-LT7`) ; le total rendu par les nœuds du vidage S5 vit dans le monde et se lit par `World::take_trimmed_by_nodes()` (plus de compteur partagé) ; demande à `ecs-L8` : déclarer `ecs.entity.max` avec `ENTITY_MAX_MAX` pour maximum (une valeur hors plage est refusée par le registre, jamais ramenée en silence) | §3.16, §9, §14, `workspace.md` |
| 15 | ce que le tour 6 de la relecture d'`ecs-L5` a tranché : le gel refuse une clé d'ordre dont le type n'est pas celui du composant (`order_type`, gardé par `with_ordered_relation::<T>`, comparé comme la clé de groupe), et une clé d'ordre posée sur un lien qui ne se dit pas ordonné ; le manuel dit les trois refus d'un lien ordonné ; exception de fichier à `ecs-L5` : `crates/t3dd_frame/tests/l2_common/mod.rs`, une ligne `step_nanos` (le champ d'`EcsFacts` ajouté par L5), suite mécanique de la fusion de `frame-L2` ; demande au lot qui branche le vidage S5 dans l'image : lire `World::take_trimmed_by_nodes()` après les nœuds et l'ajouter au compte du stockage | §3, §14 |

**Amendement 24 (2026-11-26, validé par DEC-233)** : ce que l'arrêt d'`ecs-L6` avant le code a montré (rapport de l'implémenteur : fichiers hors du lot, emprunt par nœud impossible en Rust sûr tel qu'écrit, trois trous). Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | **L'emprunt du magasin se prend par tâche, et seulement ainsi.** Le paragraphe « L'emprunt du magasin, une fois par nœud » du §3.9 ne s'écrit pas avec ce que le monde a : une part (`StorageShare`) tient l'`Arc` du stockage, et l'emprunt partagé d'un magasin est une garde d'`atomic_refcell` liée par une durée de vie à la cellule (`AtomicRef<'b, T>` : `clone`, `map`, `filter_map`, aucune garde qui possède sa cellule ; `atomic_refcell` 0.1.14, docs.rs, lu le 2026-11-26). Garder cette garde du plan jusqu'à `finish` dans un nœud `'static` qui possède lui-même l'`Arc` ferait une structure qui se référence elle-même : il faudrait de l'`unsafe` à nous, ou une macro qui en écrit dans notre crate (`ouroboros`), refusés par DEC-083. Une garde qui possède son verrou existe ailleurs (`lock_api`, option `arc_lock` : `RwLock::try_read_arc`, sans attente, rend `ArcRwLockReadGuard` ; MIT OR Apache-2.0 ; docs.rs, `lock_api` 0.5.0, lu le 2026-11-26) : elle demanderait un verrou par magasin dans son propre `Arc` au lieu des cellules de L3, et une dépendance de plus à peser par les trois critères de DEC-102, pour un gain que rien n'a mesuré (Q-ECS10 : la forme par tâche dans le bruit à 12 fils). Donc : **la forme par tâche est la seule écrite, et le défaut** ; l'option de build `borrow-per-task` et le réglage `ecs.borrow.per_task` disparaissent (ni L6, ni L8 ne les écrivent) ; les dispositions s'empruntent de même une fois par tâche (amendement 15 point 2 ; la note « à `ecs-L6` : compteur des dispositions une fois par nœud » de `ETAT.md` tombe). Ce qui tient T-ECS-1 en P1 : la version de type lue avant d'être écrite (§3.6), donc **une seule écriture de version par nœud et par type**. Le test `node_borrow_released_at_finish` vérifie désormais deux choses sur un nœud de 64 tâches qui écrivent un même type (tâches d'un bloc, puis de 64 blocs) : aucun emprunt ne reste après la fin du nœud (un emprunt exclusif du magasin réussit juste après) ; la version du type est écrite une fois (compte tenu sous `cfg(test)` là où la version monte, `src/storage/column.rs`). `prep-ecs-contention` (B1) mesure la forme par tâche de 1 fil au nombre de fils de la machine, et la garde possédante ci-dessus comme forme de plus ; si une forme sûre gagne au-delà du bruit (DEC-130), elle revient par un nouvel amendement, avec son dossier de dépendance | §3.9, §10, §13 (TM-E5), T-ECS-1 |
| 2 | **Comment se lisent les passages qui citaient l'emprunt par nœud.** §3.9, « À trancher par la mesure (TM-E5) » : défaut, la forme B, l'emprunt du magasin pris par chaque tâche ; changer de forme est un amendement, plus une valeur de réglage. §3.9, « L'emprunt du magasin, une fois par nœud » : remplacé par le point 1. §3.21 (table des plateformes) : « emprunt du magasin par tâche ». §8, T-ECS-1 : statut **en partie** (version lue avant d'être écrite : oui ; emprunt une fois par nœud : non, écart dit au point 1). §9, « Réglages » : la ligne `ecs.borrow.per_task` disparaît. §12, « contention » : le résultat attendu est celui du point 1. §13, TM-E5 et la table de la seconde passe (T-ECS-1) : défaut, la forme par tâche ; règle, une autre forme sûre seulement si elle gagne au-delà du bruit, par amendement. §13, « le rappel de fin de nœud existe » : reste la voie d'une prise par nœud (`FrameTask::finish` rendrait la garde), si le banc la justifie. §14, ligne L6 de la seconde passe : sans l'emprunt par nœud ni l'option ; ligne L8 de la seconde passe : sans `ecs.borrow.per_task` | §3.9, §3.21, §8, §9, §12, §13, §14 |
| 3 | **Le rédacteur et les types écrits d'un nœud s'inscrivent par le monde, avant la liaison.** `SystemSetup` gagne `rank: NodeRank`, la place que le nœud prendra dans le `GraphSpec`, que le compilateur du graphe connaît avant de le pousser ; le rédacteur d'un système `Structural` est `SystemId(rank)` (L5). À la compilation, sans le monde, le compilateur du graphe remplit un **`GraphSystems`** : `add(rank, decl, &built)` pour chaque système (types et ressources écrits, `Structural`, classes de la seconde passe), `add_node_writes(rank, composants, ressources)` pour ses nœuds exclusifs qui écrivent ; il le garde avec le graphe compilé. Au temps « lié », le lieur (S6, ou S2 pour une piste qui naît) appelle `World::prepare_systems(graph, &systems)` **puis** `World::storage_binding()`. `prepare_systems` inscrit un rédacteur par nœud `Structural`, retire les rédacteurs qu'aucun graphe du monde ne nomme plus (leurs voies sont vides hors d'un pas), et remplace les tables de types et de ressources écrits **du seul graphe `graph`**. Un monde joue plusieurs graphes (le pas, le service, la resimulation d'une piste `predicting`, `frame.md` §3.15) dont les rangs se recouvrent : les tables de `written_in` sont tenues **par graphe** (`GraphSlot`, choisi par qui lie), et `NodeSet` dit pour quel graphe il a été rempli (`NodeSet::for_graph`). `NodeSet::with_capacity`, `declare_node_writes`, `clear_node_writes` et `declare_node_resource_writes` restent, l'API de bas niveau du graphe 0, comme l'API du différé (amendement 23 point 13) ; `prepare_systems` est la voie ordinaire. Refus : `StepOpen` dans un pas, `BindingOpen` si une liaison vit (l'ordre « préparer, puis lier » est ainsi tenu), `Busy`, `Full`, `ecs.bind_wrong_value` pour un `GraphSystems` fait pour un autre monde. Hors de la frame, une allocation par graphe préparé (hors régime). Le nœud retrouve son `WriterId` par son rang dans sa `bind`. Tests (L6a) : `prepared_systems_match_graph` (rédacteurs et types écrits égaux à ceux du graphe ; une seconde préparation remplace ; un rédacteur qui n'est plus nommé est retiré), `two_graphs_keep_their_writes` (deux graphes d'un monde aux mêmes rangs, `written_in` juste pour chacun), `prepare_refused_while_binding_open` | §3.9, §4, §14 |
| 4 | **Les sous-passes : un nœud par passage.** Pour une famille à `SubSteps(n)`, `SystemDecl::build` est appelé une fois par passage, avec `SystemSetup { rank, pass: k, … }` (`pass` : rang du passage dans le pas, 0 hors sous-pas ; L6b) : chaque passage a son nœud, son rang, sa version d'écriture (posée par `enter_node`), son rédacteur et sa part. Le gabarit du pas (`frame-L3`) range les rangs passage par passage (tous les nœuds du passage k avant ceux du passage k + 1) et pose l'arête d'ordre d'un passage au suivant. L'ordre « rang du passage, puis la clé habituelle » des changements de structure (§3.9) vient alors des rangs, puisque la clé de L5 commence par le rang du rédacteur : **rien ne change dans `deferred/**`** (pas de second tour d'un même rédacteur, pas de `BlockOutput` remis à zéro au milieu d'un pas). La porte d'un passage k est fausse si k ≥ n (n lu à la frontière) : un passage compilé mais pas dû coûte un plan nul. Un passage voit les écritures du précédent (sa version de type a monté, §3.6). Coût : n nœuds, n rédacteurs et n parts par système de la famille, au lieu d'un. Demande à `frame-L3` : `frame.md` amendement 10 | §3.9, `frame.md` §3.16 point 9 |
| 5 | **Regel à nouvelles clés, API.** `World::rekey(&mut self, types: &FrozenTypes) -> Result<RekeyReport, EcsError>`, exclusif, dans le lot de service. *Conditions* : hors d'un pas (`StepOpen`), aucune liaison ouverte (`BindingOpen`), **aucune part vivante** (les graphes du monde retirés : `RekeyRefused { reason: SharesAlive }`), aucun changement différé en attente ni plan d'application commencé (`DeferredPending`). *Correspondance* : chaque type de l'ancien gel (composants, ressources, événements, types du socle compris) se retrouve dans le nouveau **par son nom stable ou un alias** ; même empreinte de forme et même version (sinon `LayoutChanged` : la migration de `scene.md` s'en charge, §3.22.6), même déclaration (`storage`, `tracking`, `toggle`, `role`, `replicated`, `predicted`, `group_key`, `relation`, `cosmetic` ; sinon `DeclarationChanged`) ; un type absent du nouveau gel est refusé (`TypeGone`) si un archétype, même vide, un magasin, une ressource ou une file d'événements le nomme encore, oublié sinon ; un type neuf reçoit un magasin vide. *Ce qui est renuméroté* : la table des magasins (chaque magasin garde ses blocs, ses marques et sa version de type : aucun système ne se réveille pour rien), les ensembles de bits et les listes triées de clés des archétypes, leurs arêtes et la table qui retrouve un archétype par ses types ; les magasins par clé et de paires et leurs index ; les files de valeurs des voies (vides, capacité gardée), les ressources et leur table par `TypeId`, les files d'événements (gardées, elles ont des lecteurs) ; les enregistrements gardés du journal de structure, **réécrits** aux nouvelles clés (aucun lecteur ne voit de trou) ; les hacheurs gardés des empreintes par composant ; les tables de types écrits par graphe et les rédacteurs (vidées : les graphes sont recompilés et repréparés). *Ce qui ne bouge pas* : la table des entités, les places (archétype, ligne), les numéros d'archétype et leur ordre (l'ordre de parcours reste le même), l'index des identités stables. *Ce qui garantit qu'aucune entité n'est perdue* : deux temps ; le premier vérifie tout et construit toutes les tables neuves à côté, sans toucher au monde (une erreur le laisse identique) ; le second ne fait qu'échanger ces tables, sans opération qui puisse échouer. Le coût ne dépend pas du nombre d'entités (types, archétypes, journal). *Après* : le monde tient le nouveau `FrozenTypes` (son `stamp` change) ; un lot de création fait pour l'ancien est refusé (`WrongType`, amendement 23 point 4) ; une `StorageBinding` porte le `stamp`, et un nœud compilé pour un autre rend `BindError` avec `ecs.types_changed`, comme `prepare_systems` pour un `GraphSystems` d'un autre gel ; un `QueryState` de l'ancien gel passé à `World::query` rend `ecs.types_changed` (le contrôle n'est que sur ce chemin exclusif : une part ne peut plus servir un ancien nœud) ; un observateur de structure qui garde une clé la reçoit par `StructureObserver::rekeyed(&mut self, map: &KeyMap)`, vide par défaut. Le rechargement du code lui-même (le code d'un magasin vient d'un binaire remplacé) reste à `code-de-jeu.md` (P7) : `rekey` sert la correspondance par nom dans un même binaire, et le chemin « disposition changée » | §3.4, §3.22.6, §4 |
| 6 | **`SameBits`.** Le trait vit dans `t3dd_ecs` (`src/query/same_bits.rs`, réexporté à la racine) : `fn same_bits(&self, other: &Self) -> bool`, tous les champs comparés sans court-circuit (`&`, jamais `&&`), les flottants par `to_bits` (un NaN réécrit avec ses bits ne marque rien ; `-0.0` et `+0.0` diffèrent, donc marquent). Il **remplace `PartialEq`** dans `ChunkWrite::write_tracked`, `write_tracked_with` et `TrackedMut::set_if_changed` ; il n'est pas une condition de `Component` : un type qui ne passe jamais par ces trois méthodes n'en a pas besoin. Implémentations fournies, au même endroit : booléens, entiers, flottants, `char`, tableaux `[T; N]`, n-uplets jusqu'à 8, `Option<T>`, `String`, `Vec<T>`, `Box<str>`, `Box<[T]>`, les types de `t3dd_math` et de `t3dd_base` que la réflexion fournit (amendement 2 point 15), par leurs champs publics ou leurs accesseurs (un type qui n'en expose aucun le demande à `core.md` par amendement), et `EntityHandle`. `#[derive(Component)]` l'implémente d'office (`#[component(no_same_bits)]` l'en dispense) ; `#[derive(SameBits)]` sert aux types imbriqués d'un composant ; un champ sans `SameBits` donne une erreur lisible (`#[diagnostic::on_unimplemented]` : dériver `SameBits` sur le type, ou `no_same_bits`). *Composants écrits à la main* : les types du socle (`src/identity/mod.rs` : `StableIdentity`, `Name`, `Authority`, `ReplicationGroup`, `Predicted`) gardent leur `Component` écrit à la main et reçoivent un `SameBits` écrit de même ; les types de `tests/l4_world/support.rs` qui passent par une tranche suivie ou `set_if_changed` prennent `#[derive(SameBits)]` ; les types de test de L3 et L5, et ceux de `t3dd_scene`, ne changent pas (aucun n'appelle ces méthodes). Test (L6a) : `tracked_slice_compares_bits` (NaN de mêmes bits, zéros de signes opposés, une dérivation égale à l'écriture à la main) ; la vectorisation se lit sur `bench/ecs-changement` (L9) | §3.6, §4, amendement 20 point 13 |
| 7 | **Codes d'erreur.** Dans `src/registry/error.rs`, liste fermée `ALL` et test des codes distincts : à L6a, `AccessConflict { system, other }`, code **`task.access_conflict`** : un emprunt refusé à l'exécution, sans attente (`other` : le nom stable du type dont l'emprunt a été refusé ; qui le tient n'est pas su sans un coût par emprunt) ; la constante vit dans `t3dd_ecs::codes`, comme `component.module_absent` : le domaine dit ce que voit l'utilisateur (une tâche refusée), la déclaration est au lot qui le fait naître (`ordonnanceur.md` amendement 25 point 13), `t3dd_tasks` ne le déclare pas, et la page `systems.md` le dit ; `AccessContradiction { system, ty }`, **`ecs.access_contradiction`** : deux accès contradictoires dans un même système (`&mut A` et `&A`), refusés à sa construction. À L6b : `FamilyOnExclusive { system }`, **`ecs.family_on_exclusive`** ; `CosmeticReadByPredicted { system, ty }`, **`ecs.cosmetic_read_by_predicted`** (un type `cosmetic` ou un événement d'un système `cosmetic`, lu par un système `predicted`) ; `CosmeticWrite { system, ty }`, **`ecs.cosmetic_write_refused`** (un système `cosmetic` qui écrit un type qui ne l'est pas) ; `DerivedWrite { system, ty }`, **`ecs.derived_write_refused`** (un système `derived` qui écrit un type qui n'est pas déduit) ; `UiTypePredicted { ty }`, **`ecs.ui_type_predicted`** : refusé par la dérivation à la compilation, et **au gel** pour une déclaration écrite à la main (constante `UI_MODULE`, le nom du module d'interface, à côté d'`IDENTITY_MODULE`). À L6c : `RekeyRefused { ty: Option<&'static str>, reason: RekeyRefusal }`, **`ecs.rekey_refused`** ; `TypesChanged`, **`ecs.types_changed`**. Un code n'entre qu'avec le lot qui le fait naître : aucun code sans chemin qui le rende | §4, §9 |
| 8 | **Dépendances et fichiers.** `crates/t3dd_ecs/Cargo.toml` gagne `t3dd_ecs_macros` (la dérivation réexportée ; dans `public-deps`, comme `t3dd_reflect_macros` pour `t3dd_reflect`) et `t3dd_profiling` (zones Tracy des systèmes et des parcours, compilées à rien sans son option `instrumentation`) ; le §3.1 se lit `t3dd_ecs ← base, alloc, collections, journal, math, reflect, tasks, command, settings, profiling ; ecs_macros (réexportée) ; atomic_refcell`. `src/lib.rs` réexporte à la racine `Component`, `Resource`, `Event`, `SystemNeeds`, `SameBits` (dérivations, à côté des traits de même nom), `system`, `component_set!`, et les types publics de `stage`. **Exceptions de fichiers d'`ecs-L6a`**, en plus de `src/stage/**`, `crates/t3dd_ecs_macros/**`, `tests/l6a_*.rs` et `tests/l6a_world/**` : le manifeste et `lib.rs` (ci-dessus : L3 devait déclarer `t3dd_ecs_macros`, §14, et ne l'a pas fait ; `t3dd_profiling` est neuf) ; `src/registry/error.rs` (point 7) ; `src/query/**`, ce que l'amendement 20 point 19 lui donne : `get_mut` par handle, requêtes sur les types rangés par clé (refusées jusque-là par `ecs.query_refused`), zones Tracy des parcours, et `SameBits` (`same_bits.rs`, bornes de `write.rs`) ; `src/change/step.rs` et `src/resource/mod.rs` (tables de types et de ressources écrits par graphe, `NodeSet::for_graph`, point 3) ; `src/deferred/lanes.rs` (retrait des rédacteurs qu'aucun graphe ne nomme, interne à la crate, point 3) ; `src/identity/mod.rs` (`SameBits` des types du socle) ; `src/storage/column.rs` (le compte des écritures de version, sous `cfg(test)` seulement, point 1) ; `tests/l4_world/support.rs` (`#[derive(SameBits)]`) ; `docs/manual/queries.md` (`get_mut`, types par clé, tranche suivie par les bits) ; `docs/manual/systems.md`, neuve, et sa ligne dans `docs/manual/README.md`. **Exceptions d'`ecs-L6b`**, en plus de `src/stage/**`, `crates/t3dd_ecs_macros/**` et `docs/manual/systems.md` (qu'il reprend après la fusion d'`ecs-L6a`), `tests/l6b_*.rs` et `tests/l6b_world/**` : `src/registry/decl.rs` (`ComponentDecl.cosmetic` et son constructeur `cosmetic()` ; la classe se lit dans la déclaration, le graphe ne voit que des clés) ; `src/registry/error.rs` et `src/registry/frozen.rs` (codes, refus `ecs.ui_type_predicted` au gel) ; `src/event/**` (`EventDecl.presentation` et la clé de présentation posée à l'émission) ; `src/query/state.rs` et `src/query/filter.rs` (le filtre `Enabled<Predicted>` ajouté à la construction d'une requête par `SystemSetup::resim`) ; `docs/manual/deferred-changes.md` (événements de présentation). **Exceptions d'`ecs-L6c`**, en plus de `tests/l6c_*.rs` et `tests/l6c_world/**` : `src/entity/world.rs`, `keyed.rs`, `pairs.rs`, `observer.rs` (`rekey`, `rekeyed`) ; `src/registry/frozen.rs`, `archetype.rs`, `mod.rs`, `error.rs` ; `src/storage/mod.rs`, `layout.rs` ; `src/change/log.rs`, `step.rs`, `rows.rs` ; `src/deferred/lanes.rs`, `values.rs` ; `src/resource/**`, `src/event/**` ; `src/fingerprint/mod.rs` (hacheurs gardés par clé) ; `src/query/state.rs` (`World::query` et le `stamp`) ; `src/stage/**` (le `stamp` à la liaison et dans `prepare_systems`, après `ecs-L6b`) ; une section de `docs/manual/systems.md`. Ces fichiers changent de main d'un lot au suivant, jamais deux lots à la fois (les trois se suivent, point 9) | §3.1, §14 |
| 9 | **Découpage : `ecs-L6` devient trois lots qui se suivent.** **`ecs-L6a`, la base** : `SystemDecl`, `SystemNeed`, `AccessList`, `conflicts`, `SystemSetup` (avec `rank`), `BuiltSystem`, nœuds de systèmes, plan et activations (`OnChange`, `EveryStep`, `AtDeadline`, `Always`), `RowsAdded<T>` lu au journal (amendement 20 point 18), paramètre `DeferredWriter` des systèmes, `GraphSystems`, `GraphSlot`, `World::prepare_systems`, liaison, `run_system_alone`, `TestWorld` ; `#[derive(Component)]` (`storage`, `tracking`, `toggle`, `role`, `replicated`, `SameBits` d'office), `#[derive(Resource)]`, `#[derive(Event)]`, `#[derive(SystemNeeds)]`, `#[derive(SameBits)]`, `component_set!`, `#[system]` (`module`, ordre, phase, `exclusive`, activation), diagnostics ; `SameBits` dans la tranche suivie ; `get_mut` par handle, types par clé, zones Tracy ; *tests* : accès contrôlés (§12), alias, fonction auxiliaire, regroupement, messages d'erreur vérifiés, un système de chaque activation, `run_system_alone_matches_graph`, `one_share_per_bound_node`, `bind_wrong_value_refuses_graph`, `storage_shares_released_with_graph`, `newborn_track_graphs_bind_to_reserved_world`, `graph_for_other_world_refused`, `node_borrow_released_at_finish` (point 1), les trois tests du point 3, `tracked_slice_compares_bits`, `systems_on_real_workers_match_alone` (de vrais workers de l'ordonnanceur, même monde que `run_system_alone`), `system_node_allocates_nothing` (plan et exécution d'un nœud en régime établi), compilation refusée (un paramètre qui n'en est pas un, un type qui n'est pas un composant, `tracking = "chunks"` sur un type `authored` ou `replicated`, un champ sans `SameBits`) ; *dépend de* `ecs-L5`, `ecs-L2`, `ordonnanceur-L3`. **`ecs-L6b`, les attributs** : DEC-136 (`predicted` des composants, ressources et systèmes et leurs refus : `Copy` ou `RollbackCopy`, dense, `tracking = "chunks"` ; `SystemSetup::resim` ; `SystemSetup::authority` et `authority_only` ; `touches`, `destroys_with` ; `derived` des systèmes et des composants), seconde passe (`relation(…)`, `group_key`, `cosmetic` et les règles de classe, `GraphSystems::check` ; `family`, `SystemDecl::family`, `SystemNeed::gate` lue par le plan ; sous-passes, `SystemSetup::pass` ; refus des maths de la plateforme dans un système prédit), troisième passe (`#[event(presentation)]` ; `ecs.ui_type_predicted`) ; *tests* : `remote_world_runs_no_authority_only_system`, `cosmetic_never_reaches_predicted`, `family_gate_plans_zero`, `family_on_exclusive_refused`, `family_rows_same_any_chunk_size`, `substep_writes_seen_by_next_pass`, `substep_structural_changes_apply_in_pass_order` (une porte et un quota de test : `StepQuota` est à `t3dd_frame`, au-dessus), `resim_setup_filters_predicted`, `presentation_event_key_is_stable` (même clé à 1 et 8 participants), compilation réussie et refusée de chaque attribut, compilation refusée d'un nom de famille hors grammaire (message qui cite `base.name_key_invalid`), d'un type d'interface prédit, des maths de la plateforme dans un système prédit ; *dépend de* `ecs-L6a`. **`ecs-L6c`, le regel** : point 5 ; *tests* : `reload_same_layout_loses_no_entity` (10⁵ entités, mêmes types sous de nouvelles clés, mêmes empreintes `content` et `layout`, aucune requête vide après), `rekey_refused_leaves_world_unchanged`, `rekey_refused_while_shares_live`, `rekey_layout_change_refused`, `rekey_keeps_log_readers_exact`, `old_types_refused_after_rekey` ; *dépend de* `ecs-L6b` (fichiers communs : `registry/**`, `event/**`, `stage/**`). **Ce qui se débloque** : `ecs-L6a` débloque `ecs-L6b` et `core-L6` (qui attend aussi `frame-L3`) ; **`ecs-L6b` débloque `frame-L3`** (nœuds de systèmes, familles, porte, sous-passes) et `ecs-L7` (`predicted`, `derived`, `relation`) ; `ecs-L6c` peut tourner en même temps qu'`ecs-L7` et `frame-L3` (aucun fichier commun) ; `ecs-L8` attend `ecs-L7` **et** `ecs-L6c`, si bien que `ecs-L9`, `ecs-L10` et la suite voient le regel | §14, `P1-lots.md` |
| 10 | **Demandes.** À `frame-L3` : `frame.md` amendement 10 (sous-pas, `GraphSystems`, `prepare_systems` avant `storage_binding`, `NodeSet::for_graph`, dépendance à `ecs-L6b`). À `ecs-L7` : l'observateur de la table de hiérarchie ne garde aucune `ComponentKey` d'un appel à l'autre, ou implémente `rekeyed` (point 5). À l'agent qui conduit : la ligne `ecs-L6` d'`ETAT.md` devient les trois lots, et la note de l'amendement 15 sur les dispositions tombe (point 1) | `frame.md`, §14 |
| 11 | ce que l'écriture d'`ecs-L6a` a montré : **un système dont un paramètre se prend entier** (écriture d'une ressource, boîte d'événements, `RowsAdded`) **tourne en une seule tâche** sur tous ses blocs (deux tâches se refuseraient l'accès ou liraient deux fois les mêmes lignes ; §3.9 se lit ainsi) ; `TestWorld` garde ses systèmes d'un passage à l'autre (« seul » donne le même monde que « dans le graphe »), `World::run_system_alone` reconstruit le système à chaque appel et le dit ; **les lecteurs d'événements d'une boîte sont tenus par (graphe, rang) et retirés par `prepare_systems` comme les rédacteurs** : un graphe recompilé ne laisse aucun lecteur mort (à `ecs-L6a`, exception `src/event/**`) ; exceptions de fichiers à `ecs-L6a` en plus : `src/storage/mod.rs` (le compte d'écritures de version, sous `cfg(test)` seulement, là où la version monte) et `tests/l4_world/queries.rs` (une assertion : c'est l'écriture d'un type par clé qui est refusée) | §3.9, §4, §14 |
| 12 | ce que la relecture de la zone A d'`ecs-L6a` a tranché : **une requête qui écrit, autre que la première d'un système, met ce système en une seule tâche** (sinon chaque tâche la parcourrait en entier) ; `RowsAdded<T>` a son propre accès : il réveille le système sans déclarer de lecture de T, donc `RowsAdded<T>` avec `Query<&mut T>` est admis ; **le rédacteur des changements différés d'un nœud se choisit par (graphe, rang)**, jamais par le rang seul (deux graphes liés en même temps ne partagent jamais un rédacteur) ; un passage seul (`run_system_alone`) ajoute ses lecteurs et son rédacteur sans retirer ceux des autres, et un échec d'un passage seul ne jette que ses propres changements différés ; `TestWorld` a son propre emplacement ; les systèmes joués seuls n'élargissent pas les tables par graphe au-delà des graphes déclarés (pas d'emplacement 255 dans les tables) ; `prepare_systems` contrôle tout avant de rien changer ; remplacer un rang dans `GraphSystems` remplace aussi ses lecteurs, son échéance et son drapeau `structural` | §3.9, §4 |
| 13 | ce que la relecture de la zone C d'`ecs-L6a` a tranché : **l'identifiant d'un rédacteur de changements différés porte une génération**, vérifiée à chaque écriture comme pour les lecteurs d'événements (y compris par l'API de bas niveau `World::begin_writes` et `write_deferred` : exception à `ecs-L6a` dans `src/deferred/writer.rs`) (un ancien nœud dont la place a été reprise reçoit `ecs.stale`, jamais le rédacteur d'un autre) ; `WakeAt` lit le numéro du pas du monde, que les systèmes joués seuls ne font pas avancer ; `for_each_changed` sur un type rangé par clé lu en `Option<&K>` est refusé à la construction avec un message (pas de changement perdu en silence) ; deux boîtes d'événements du même type dans un système sont refusées à la construction ; le total des événements perdus des statistiques du monde ne baisse jamais (les pertes d'un lecteur retiré y restent) ; `SameBits` est implémenté pour les types du socle qu'un composant peut contenir (`ObjectLink`, `MachineId`, `AssetRef`, `AssetHandle`, `CellKey64`, `CellKey128`), dans `src/query/same_bits.rs` ; un lien déclaré à la main comme rangé par clé est refusé à la construction de la requête | §3.6, §3.9, §4 |
| 14 | ce que la seconde relecture des corrections d'`ecs-L6a` a tranché : `for_each_changed` sur un type rangé par clé lu en `Option<&K>` est refusé **à l'appel, avant tout parcours** (`ecs.query_refused`, avec un message), et non à la construction de la requête, qui refuserait aussi `for_each`, légitime (le point 13 se lit ainsi) ; **un passage seul ou un pas en échec rend à chacun de ses nœuds l'état d'avant son plan** (version lue, dernier passage, compte des pas, échéance de `WakeAt`) : `abandon_writes` le fait pour le passage seul, `World::abandon_step` pour les nœuds d'un graphe, sans allocation (quelques entiers gardés dans l'état du nœud) ; un système rejoué après un échec revoit donc les changements jetés ; la lecture d'un `&T` dans un parcours garde la tranche du magasin, sans choix par ligne ni par morceau : la valeur d'un type rangé par clé servie par `get_mut` passe par un chemin à part ; `#[system]` ne recopie ni `cfg` ni `cfg_attr` (le compilateur les traite avant d'appeler la macro) et sa documentation le dit | §3.6, §3.9, §4 |
| 15 | ce que la troisième relecture des corrections d'`ecs-L6a` a tranché : l'état d'avant le plan, que reprend un passage ou un pas en échec, comprend aussi **le curseur de chaque boîte d'événements** du système (un entier par boîte, sans allocation) : un système rejoué relit les événements qu'il avait lus ; l'état gardé est effacé à chaque plan (un plan refusé ou pas dû ne garde jamais l'état d'un passage d'avant, qui a réussi) ; `World::abandon_step` reprend l'échéance tout de suite (`GraphSystems::next_deadline` la voit sans attendre le plan suivant) ; aucune écriture par plan pour la reprise : à l'abandon, le monde pose la marque et l'étendue du pas, et un nœud compare son dernier passage à cette étendue au plan suivant (une seule lecture par plan) ; l'inscription d'un nœud auprès du monde se fait une fois (drapeau dans le nœud), les inscriptions mortes ne se retirent que quand la liste est pleine ; **demandé à `frame-L3`** : `abandon_step` n'est appelé qu'après la fin de tous les plans du pas (la porte de fin du passage le garantit), les types ne le garantissant pas ; les écritures directes faites avant l'erreur restent, et le manuel le dit | §3.9, §4 |
| 16 | ce que la quatrième relecture des corrections d'`ecs-L6a` a tranché : **un pas abandonné (ou un passage seul en échec) se ferme sans faire tourner les files d'événements** : les événements émis au pas d'avant restent lisibles au pas suivant et ne sont jamais comptés comme perdus ; les curseurs des boîtes d'événements et le compte des pertes de chaque lecteur sont remis **à l'abandon**, comme l'échéance (un graphe préparé de nouveau entre l'abandon et le plan suivant reprend des lecteurs déjà remis) ; le curseur d'avant se lit dans `fetch`, qui tient déjà l'emprunt de la file (aucun emprunt de plus par plan) ; **demandé à `ecs-L6b` et à `frame-L3`** : un nœud planifié plusieurs fois dans un même pas (sous-passes, sous-pas) garde l'état d'avant son premier plan du pas, et un abandon le ramène à cet état | §3.9, §4 |
| 17 | ce que la cinquième relecture des corrections d'`ecs-L6a` a tranché : **un abandon ne remet que les nœuds planifiés après le dernier point d'application déjà appliqué dans le pas** (étendue `[ce point, fin du pas)`) : un nœud dont les changements ont déjà été appliqués, et les événements déjà rangés, garde son état (sinon il les referait ou les relirait en double) ; **au-delà de `retention_steps` abandons de suite, les files d'événements tournent quand même** et la perte des plus anciens est comptée (une file ne grandit jamais sans limite, même quand un système échoue à chaque pas) ; le compte des pertes d'un lecteur n'est jamais remis (le total ne baisse jamais, point 13) : à l'abandon, le curseur revient à `max(curseur d'avant, plus ancien événement encore gardé)`, et la case de chaque boîte ne garde que le curseur (ce point remplace, pour le compte des pertes, la lettre du point 16) | §3.9, §4 |
| 18 | ce que la sixième relecture des corrections d'`ecs-L6a` a tranché : à l'abandon, le curseur d'un lecteur revient à `min(curseur courant, max(curseur d'avant, plus ancien événement gardé))` (il ne dépasse jamais sa position courante : un lecteur en retard dont le système échoue avant de lire garde ses pertes à compter) ; un plan d'application qui s'arrête en route (une valeur qui ne se copie pas) compte comme **refusés** les enregistrements des rédacteurs qu'il n'a pas atteints, et le dit dans le bilan du pas, au lieu de les jeter en silence | §3.8, §3.9 |
| 19 | **le journal des changements du monde réserve sa file de segments à la taille de sa fenêtre (`log_retained_ticks`) à la création du monde** : ouvrir un pas (`World::open_step`) n'alloue jamais, même pendant les premiers pas (avant, la file doublait jusqu'à sa fenêtre) ; exception de fichier à `ecs-L6a` dans `src/change/log.rs` pour cette réservation et son test (ce fichier repasse ensuite à `ecs-L6c`) | §3.7, §4 |
| 20 | ce que la septième relecture des corrections d'`ecs-L6a` a tranché : la place réservée du journal suit **la fenêtre courante** (la règle du monde et les lecteurs vivants), dans les deux sens : elle redescend quand un lecteur qui l'avait élargie se retire, et elle ne dépasse jamais ce que permet `ecs.log.max_bytes` (au plus `max_bytes / taille d'un segment + 1` segments) ; **un plan d'application qui s'arrête en route arrête le point d'application au premier rédacteur non atteint** : les systèmes non atteints sont remis et rejouent leurs changements au pas suivant, rien n'est perdu (ce point remplace, pour les rédacteurs non atteints, le « comptés comme refusés » du point 18) ; `write_queued_now`, hors du chemin d'un pas, ne refuse jamais les rédacteurs restants : ils attendent l'application suivante | §3.7, §3.8, §3.9 |
| 21 | ce que la conformité finale d'`ecs-L6a` a relevé (2026-11-26) : (a) **fichiers** : `ecs-L6a` tient aussi, en exception, `src/deferred/plan.rs` (points 18 et 20) et `docs/manual/deferred-changes.md` (la section du plan arrêté ; `ecs-L6b` reprend la page après la fusion), et les exceptions des points 11, 13 et 19 ; (b) **parts partagées d'un nœud** (DEC-115) : `NodeRewind`, `KeptReader`, la cellule du rédacteur (`WriterCell`) et le mot de l'échéance d'un système sont l'infrastructure du monde, une par nœud de son graphe (bornée par le nombre de nœuds, jamais par une donnée de jeu), prises à la construction ou à la liaison du nœud, hors d'une image ; le monde n'en garde que des références faibles, retirées quand la liste est pleine (point 15) ; les commandes `system.*` d'`ecs-L8` les montrent par nœud (« visible par commande ») ; c'est la lecture de DEC-115 pour un graphe : l'`Arc` reste interdit dans les données de jeu ; (c) **le §4 suit le code fusionné** : `SystemDecl.order: &[SystemOrder]` (contraintes par nom stable ou par ensemble), `phase: Option<PhaseName>` (aucune phase : le système tourne seul, `run_alone_at`), le champ `always` et la méthode `build_for` ; `BuiltSystem` ne montre plus son nœud (`into_node_kind`, `into_node_spec`) ; `TestWorld::new` et `run_alone_at` remplacent `TestWorld::with`. `frame-L3` s'appuie sur ces types | §3.9, §4, §14 |
| 22 | ce que le dixième tour de relecture d'`ecs-L6a` a relevé (2026-11-26, sur les corrections de la conformité finale) : `SameBits` d'une `NameKey` compare son bloc d'octets de taille fixe (`NameKey::padded_bytes`, `core.md` amendement 24 point 25), pas son texte ; exception de fichier : `crates/t3dd_base/src/label.rs`, pour cet accesseur et son test. La règle « un nom stable a au moins deux segments » est écrite dans `t3dd_reflect` (`derive_support.rs`) et dans `t3dd_ecs_macros` (`names.rs`) : le prochain lot qui tient `crates/t3dd_ecs_macros/**` la tire d'une seule constante publique | §3.6, §14 |
| 23 | ce que l'écriture d'`ecs-L6b` et sa conformité courte ont tranché (2026-11-27). **La porte.** `SystemNeed::gate` s'écrit `fn gate(state: &Self::State, plan: &NeedPlan<'_>) -> bool { true }` (l'esquisse `fn gate(&self)` du §4 ne s'écrit pas : le trait n'a pas d'instance au moment du plan) : la porte se lit sur l'état du paramètre, posé à sa construction (le passage par `NeedBuild::pass`, la famille par `NeedBuild::family`, la clé de ce qu'il lit), et sur la part du nœud (`NeedPlan::share`, une lecture sans attente ni allocation) ; elle ne peut pas échouer et ne lit que ce que sa construction a déclaré. `NeedBuild::family() -> Option<&'static str>` rend `SystemDecl::family` : `frame-L3` en a besoin pour son quota | §3.9, §4 |
| 24 | (même conformité) **deux classes qui ne vont pas ensemble.** La dérivation refuse un système à la fois `cosmetic` et `predicted` (la classe cosmétique ne se rejoue jamais), et à la fois `cosmetic` et `derived` (un type `cosmetic` est de rôle `runtime`, un système `derived` n'écrit que le rôle `derived`) | §3.20 |
| 25 | (même conformité) **les maths de la plateforme dans un système prédit.** La liste fermée est celle de la dérivation : les fonctions transcendantes des flottants de la bibliothèque standard (`sin`, `cos`, `sin_cos`, `tan`, `asin`, `acos`, `atan`, `atan2`, les six hyperboliques, `exp`, `exp2`, `exp_m1`, `ln`, `ln_1p`, `log`, `log2`, `log10`, `powf`, `powi`, `cbrt`, `hypot`) et `mul_add` ; `sqrt` n'y est pas (son arrondi exact est imposé par IEEE 754). La dérivation lit le corps du système et les macros qu'il appelle, en appel de méthode ou par le chemin de `f32` et `f64`. En appel de méthode, elle ne voit pas le type du receveur : elle refuse le nom quel que soit le receveur (aucun trou pour `x.log(2.0)`), et son message dit les deux cas sans rien affirmer de faux (« si le receveur n'est pas un flottant, écris l'appel par le chemin de son type », par exemple `Journal::log(&journal, …)`) ; un appel écrit par le chemin d'un type qui n'est ni `f32` ni `f64` passe. Une fonction appelée, un appel par un trait et les systèmes non prédits qui écrivent un type `replicated` ne sont pas vus par la dérivation : c'est le test des empreintes entre architectures (`prep-ecs-xarch`, B5) qui les tient et qui est la garantie ; la dérivation attrape l'erreur courante, et le manuel le dit | §3.21 |
| 26 | (même conformité, DEC-136 : un système du serveur écrivait encore chez un client par deux chemins) **ce qui fait un système d'autorité.** Un système est d'autorité, donc laissé de côté dans un monde `Remote`, s'il n'est pas `predicted` et : (a) écrit par requête un type `replicated` ; ou (b) enregistre des changements de structure sans `touches(…)`, ou avec un `touches(…)` qui nomme un type `replicated` (qui ne dit pas ce qu'il touche compte comme touchant tout : un système qui **crée** des entités à types répliqués ne tourne pas chez un client, qui fabriquerait des doubles) ; ou (c) est exclusif (il ne déclare pas ses écritures, aucune ne se vérifie). Un système exclusif ne prend ni `cosmetic` ni `derived` (refus à la dérivation, pour la même raison). Choix pris pour (c) : le plus sûr et sans coût ; s'il faut un jour un système exclusif purement local chez un client, la voie est de faire passer ses écritures directes par le contrôle d'autorité du monde en `Remote` (un coût payé là seulement), par amendement. Les systèmes exclusifs ne sont pas filtrés : un exclusif `predicted` lit tout le monde | §3.17.1 |
| 27 | (même conformité) **un graphe ne se prépare pas sans avoir passé les règles de classe** : `World::prepare_systems` appelle `GraphSystems::check` avant de rien changer ; `check` reste public pour que le compilateur du graphe (`frame-L3`) rende l'erreur plus tôt. Les règles de classe couvrent aussi les ressources (le §3.20 ne nommait que les types et les événements) : un système `cosmetic` n'écrit aucune ressource `predicted` ; un système `predicted` ne lit aucune ressource qu'un système `cosmetic` du graphe écrit (`ecs.cosmetic_read_by_predicted`) | §3.20, §4 |
| 28 | (arrêt justifié de l'auteur d'`ecs-L6b` : le design ne disait ni la source, ni le pas, ni le rang, ni où la clé se range, ni comment on la lit) **la clé d'un événement de présentation.** (a) La **source** est donnée par l'émetteur, en identité stable, jamais en handle : `EventOutbox::send_from(source, value)` et `DeferredWriter::emit_from(source, value)`. (b) Le **pas** est le pas simulé, que le monde reçoit à `World::open_step` (la piste le tient ; une rafale de resimulation ouvre le pas rejoué avec le sien) : jamais de l'émetteur, et jamais le compteur de pas ouverts du monde, qui continue pendant une resimulation. (c) Le **rang** est l'ordre d'émission parmi les événements de même source et de même type du pas, dans l'ordre de la clé du différé (rédacteur, bloc, séquence), posé au rangement par le nœud de plan, sans allocation en régime (un tableau d'indices réservé à la capacité de l'anneau) : le même à 1 et 8 participants, et un événement disparu ne décale que les rangs de sa source. (d) L'anneau d'un type de présentation garde la clé à côté de la valeur ; `EventInbox::for_each_keyed(|key, value|)` la rend ; les autres types ne paient rien. (e) La clé n'est gardée que sous l'option `rollback` (un jeu solo ne paie aucune clé) ; sans elle, la source est ignorée sans coût. (f) Un seul mécanisme : le registre des effets de `frame` reçoit la clé des événements de présentation (`frame.md` amendement 11 point 48). (g) Lots : la clé et ses tests (`presentation_event_key_is_stable`, la même clé à 1 et 8 participants ; `presentation_event_same_key_after_resim`) vont à **`ecs-L10`**, le lot de l'option `rollback`, avec les exceptions `src/event/**`, `src/deferred/writer.rs`, `src/deferred/plan.rs` et `src/change/step.rs` ; le lot qui change `open_step` change aussi son appel dans `frame` ; `ecs-L6b` garde la déclaration (`#[event(presentation)]`, `EventDecl.presentation`) et le test qu'un système prédit en émet | §3.22.5, §4 |
| 29 | (même conformité, précision de l'amendement 25 point 6 ; **le lot est `levee-ecs-b`, amendement 25 point 21 (d)**) **`row-tracking-default`** : tout revient à un lot de levée, après la fusion d'`ecs-L6b`, avec deux exceptions : `crates/t3dd_ecs/Cargo.toml` (la ligne `row-tracking-default = []`) et `src/registry/decl.rs` (la lecture `cfg!` dans le constructeur) ; la déclaration du réglage de build naît ainsi avec son lecteur (`reglages.md` amendement 19 point 13) | §3.6, §9 |
| 30 | (même conformité, suite du point 22) **la règle « au moins deux segments » vit dans le socle** : `t3dd_base::DOTTED_NAME_MIN_SEGMENTS` et `is_dotted_name`, rendues publiques (`core.md` amendement 24 point 30 : exception de fichiers à `levee-reflect`) ; `t3dd_reflect` (`derive_support`) la lit ; `t3dd_ecs_macros` ne compte plus les segments : son analyse garde la grammaire de chaque segment, et le compte est tenu par l'assertion constante que le code produit écrit déjà (`ecs-L6b`) | §3.2 |
| 31 | (même conformité) **exceptions de fichiers d'`ecs-L6b`** : `src/lib.rs`, pour réexporter à la racine `SystemClasses` (type public de `stage`) et `UI_MODULE` (à côté d'`IDENTITY_MODULE`), comme le veut le §4 ; `src/query/walk.rs`, pour le point 32 (b) | §4, §14 |
| 32 | (même conformité) **ce qui suit des attributs.** (a) Un passage est un nœud : il lit ses boîtes d'événements et `RowsAdded<T>` comme un système à lui ; un système qui lit des événements dans n passages les voit n fois ; celui qui ne doit les traiter qu'une fois les lit au passage 0 (le passage se lit par `NeedBuild::pass`). (b) `Query::get_mut` d'une requête qui ne garde que les entités prédites lit le commutateur `Predicted` de la ligne visée et refuse une entité non prédite (`ecs.query_refused`, avec un message) : un système prédit n'écrit pas une entité qui ne l'est pas par son handle ; `get` reste une lecture sans verdict de filtre (amendement 20 point 17) ; une requête sans ce filtre ne paie rien. (c) En P1, un type de lien `predicted` est refusé au gel (un type prédit est dense) ; `ecs-L10`, qui défait les poses et retraits de paires, ouvre ce cas (le §3.18 se lit ainsi). (d) `SystemSetup::resim` vaut vrai pour le graphe de resimulation d'une piste en portée `marked`, faux en portée `all` (le filtre ne s'ajoute qu'en `marked`). (e) Une ressource prédite ni `Copy` ni `RollbackCopy` est refusée avec le message prévu (`PredictedResourceCopy`), pas par l'erreur brute du compilateur ; `destroys_with` a son refus de compilation propre | §3.9, §3.17, §3.18, §4 |
| 33 | (corrections de la conformité courte d'`ecs-L6b`, deux précisions) (a) **« changer la structure »**, au point 26 (b), veut dire prendre le rédacteur des changements différés (`&mut DeferredWriter`) : un système qui n'envoie que des événements par `EventOutbox` ne change pas la structure et n'est pas d'autorité pour cela (un système `cosmetic` qui émet tourne chez un client) ; un système qui prend le rédacteur sans rien créer ni détruire de répliqué le dit par `touches(…)`, et **`touches()` vide est admis** : il veut dire « aucun type touché ». (b) **Le refus d'une requête trop large porte sa borne** : deux variantes de l'erreur, de code `ecs.query_refused` (trop de types de données, trop de types filtrés), dont le message écrit la borne depuis la constante, si bien que le nombre ne s'écrit qu'une fois. Exception de fichier d'`ecs-L6b` : `crates/t3dd_ecs/tests/l4_world/queries.rs`, pour que son aide `refused` reconnaisse ces deux variantes, et rien d'autre | §3.7, §3.17.1, §12 |
| 34 | (premier tour de relecture d'`ecs-L6b`, zone du monde ; **corrige le §3.17.1**, « ses requêtes y reçoivent le filtre ») **le filtre des entités prédites ne s'ajoute qu'aux requêtes qui écrivent.** Dans le graphe de resimulation d'une piste en portée `marked` et dans le graphe du pas d'un monde `remote`, une requête d'un système prédit reçoit `Enabled<Predicted>` seulement si elle déclare une écriture de composant (`&mut T`) ; **une requête qui ne fait que lire voit tout le monde** : les entités prédites dans leur état rejoué, les autres dans le dernier état reçu (le décor, les autres joueurs). Raison : avec le filtre partout, un personnage prédit ne voyait plus les murs non prédits chez un client, les traversait, et chaque rejeu s'écartait du serveur. Ce qui reste vrai : un système prédit n'écrit que des entités `Predicted` (le parcours filtré ; `get_mut` refuse, point 32 (b)) ; une resimulation ne rejoue que l'ensemble prédit pour tout ce qui écrit ; ce qu'un système lit du reste du monde est le coût de son auteur, que l'index spatial d'`ecs-L7` sert. Le parcours et `get` d'une requête qui lit s'accordent. Tests : `resim_setup_filters_predicted` (les écritures sont filtrées) ; `a_predicted_system_reads_the_unpredicted_world` (une requête qui lit trouve les lignes non prédites, en resimulation `marked` et en `remote`). Lots : `ecs-L6b` ; `frame-L3` et `ecs-L7` s'appuient dessus | §3.17.1, §3.17.2 |
| 35 | (même tour) **les règles de classe, sans trou.** (a) Un système `cosmetic` qui prend le rédacteur des changements différés déclare `touches(…)`, et chaque type nommé est `cosmetic` (`ecs.cosmetic_write_refused`) ; un système `derived` de même, avec des types `derived` (`ecs.derived_write_refused`) ; le refus sort à la construction du système (ce qu'il touche est posé avant le contrôle des classes). (b) **Un système qui déclare `touches(…)` n'émet aucun événement par son rédacteur** : il émet par `EventOutbox<E>`, qui déclare ce qu'il émet, si bien que `GraphSystems::check` voit toute émission d'un système `cosmetic` ; le contrôle des enregistrements le vérifie là où il est branché (point 36). (c) **La forme d'une requête compte comme une lecture** : un système prédit dont une requête filtre par `With<T>` ou `Without<T>` sur un type `cosmetic` est refusé (`ecs.cosmetic_read_by_predicted`), les lignes qu'il parcourt dépendant sinon d'un type propre à chaque machine ; `QueryState` rend ses types exigés et exclus à la construction seulement (aucun conflit d'accès créé, rien sur le chemin d'un parcours). (d) Le filtre que le moteur ajoute a sa place à lui : il ne compte pas parmi les huit magasins de filtre de l'auteur (`FILTER_STORES_MAX`), dont la raison se récrit (la taille d'un tableau fixe d'emprunts sur la pile) ; une requête admise sur le serveur l'est aussi en resimulation et chez un client. (e) Chaque refus de classe dit quoi faire, pas seulement la règle. Lot : `ecs-L6b` | §3.7, §3.20, §12 |
| 36 | (même tour ; **corrige le §3.8**, « seule la portée `all` d'un monde qui prédit s'en sert ») **ce que déclarent `touches` et `destroys_with` est vérifié là où l'autorité s'y fie** : `ecs-L10` branche le contrôle des enregistrements (`RecordCheck`, §3.8) en portée `all` **et dans tout monde `remote`** : un enregistrement hors de ce que son système a déclaré (un type créé, ajouté ou retiré hors de `touches` ; un événement émis par le rédacteur d'un système qui déclare `touches` ; une destruction hors de `destroys_with`) est refusé, compté (`authority_refused`) et signalé. Raison : le point 26 (b) laisse tourner chez un client un système qui déclare ne rien toucher de répliqué ; sans vérification, une déclaration fausse y fabriquait des doubles. Jusqu'à `ecs-L10`, un monde `remote` se fie à la déclaration ; il n'existe que dans les tests. Lot : `ecs-L10` | §3.8, §3.17.1 |
| 37 | (même tour, précisions) (a) le mode d'autorité d'un monde ne se lit pas qu'une fois : `GraphSystems` garde le mode pour lequel ses systèmes ont été construits, et `World::prepare_systems` refuse un désaccord avec le monde (`ecs.bind_wrong_value`) ; `TestWorld` reconstruit ses systèmes quand le mode change. (b) Une porte fermée ne laisse pas en place une échéance déjà passée (`WakeAt`) : le plan l'efface, ou `next_deadline` l'ignore, si bien que la fin du pas ne réveille pas le graphe à chaque pas pour un système hors cadence ; la cadence d'une famille qui lit des événements face à `ecs.events.retention_steps` se règle avec le quota de `frame-L3`. (c) `get_mut` d'une requête qui écrit lit le commutateur `Predicted` dans le magasin que la requête tient déjà, sans second emprunt (DEC-080) | §3.9, §3.17.1 |
| 38 | (même tour, zones des macros et des tests) (a) **ce que la dérivation tient, elle le refuse à la compilation, sur la clé en cause** : `exclusive` avec `family` ; `predicted` avec `relation(…)` (un lien n'est pas prédit avant `ecs-L10`, point 32 (c)) ; `tracking` sur un lien ; `toggle` avec `storage = "keyed"` ; un type de `touches(…)` qui n'est pas `cosmetic` dans un système `cosmetic`, ou pas `derived` dans un système `derived` (une assertion constante sur la déclaration du type, placée sur son nom) ; le refus du moteur reste pour une déclaration écrite à la main. **Une règle, une source** : les règles que la dérivation et le gel tiennent toutes deux se lisent d'une même fonction constante du moteur quand la forme le permet ; sinon un test passe chaque combinaison refusée par les deux chemins et compare les verdicts. (b) `<f64>::sin(x)`, l'appel par le chemin du type flottant écrit entre chevrons, est refusé comme `f64::sin(x)` (ce n'est pas un appel par un trait) ; les conseils de remplacement ne disent rien de faux (`cbrt` d'un nombre négatif, `hypot` de grandes valeurs). (c) Une valeur du mauvais genre dans un attribut sort avec un message qui dit la clé et la forme attendue, pas le message brut de l'analyseur. (d) `SystemBody` ne porte plus que `decl()` : le nom, le module et `always` se lisent de la déclaration (une seule source). (e) **Exception de fichiers d'`ecs-L6b`** : `crates/t3dd_ecs/tests/common/**` et `crates/t3dd_ecs/tests/l6a_world/**`, pour que le banc d'essai du pas (300 lignes recopiées de `l6a_world`) n'existe qu'une fois ; ce banc pose les arêtes d'un passage au suivant comme le gabarit du pas (`frame.md` amendement 10 point 36), au lieu de tenir l'ordre par les seuls conflits d'accès | §3.7, §3.9, §3.21, §12 |
| 39 | (second tour de relecture d'`ecs-L6b`, zone du moteur et des macros, 2026-11-27 ; complète le point 35) (a) **Un système `cosmetic` ou `derived` ne détruit que du sien** : celui qui prend le rédacteur déclare aussi `destroys_with(…)`, de types de sa classe (`destroys_with()` vide s'il ne détruit rien), refusé sinon à la construction et, dans la dérivation, par la même assertion que `touches` ; sans cela il pouvait détruire une entité répliquée (un système qui nettoie des particules et reçoit le mauvais handle), sur chaque machine, client compris. Ce que la déclaration promet (l'entité détruite ne porte que des types de la classe du système, hors ceux que le moteur pose lui-même) est vérifié par le contrôle des enregistrements qu'`ecs-L10` branche (point 36), par un drapeau de l'archétype calculé une fois, jamais par entité. (b) **Une règle, une source pour `touches`** (point 38 (a)) : la classe des types de `touches(…)` est jugée par une même fonction constante du moteur dès que `touches` est déclaré, que le système prenne le rédacteur ou non ; la dérivation et la construction rendent le même verdict. (c) `get_mut` n'écarte de son jugement que le filtre que le moteur a ajouté, jamais un `With<Predicted>` écrit par l'auteur : une entité que la requête de l'auteur ne garde pas rend `NoComponent`. (d) **Un conseil ne propose que ce qui se peut** (point 35 (e)) : une ressource `predicted` n'a pas d'attribut `cosmetic` à poser ; pour un événement, la cause est son émetteur. (e) Seul un appel par le chemin du type flottant lui-même est refusé (`f64::sin`, `<f64>::sin`) : un type générique dont le paramètre est un flottant (`Angle::<f64>::sin(x)`) passe. (f) `relation = "…"` sort avec le message de la clé (point 38 (c)), et un refus qui tient à deux clés les souligne toutes deux. (g) Le test d'un bit de commutateur se lit de `ChunkMeta::switch`, pas d'une copie : exception de fichier d'`ecs-L6b` pour la seule visibilité de cette fonction dans son fichier. (h) **Changer le mode d'autorité d'un monde impose de préparer à nouveau ses graphes** : un graphe déjà préparé tournerait dans l'ancien mode ; `frame-L3`, qui change le mode, prépare à nouveau, et `prepare_systems` refuse déjà un désaccord (point 37 (a)). Lot : `ecs-L6b` ; (a), pour la vérification, `ecs-L10` ; (h) `frame-L3` | §3.8, §3.9, §3.21 |
| 40 | (même tour, zone des tests et du manuel ; complète les points 37 (a) et 39 (h)) (a) **Le mode d'autorité se compare à la liaison** : un graphe préparé dans un mode est refusé quand il est lié à un monde passé dans un autre mode (`ecs.bind_wrong_value`, le refus dit le mode du graphe, celui du monde, et de préparer à nouveau), là où la liaison compare déjà ses valeurs : une comparaison d'entiers par liaison, rien de plus. Sans cela un graphe déjà lié continuait de tourner dans l'ancien mode après le changement, un système d'autorité compris : la règle ne tient pas à la discipline de l'appelant. (b) **Le banc d'essai du pas laisse de côté un système d'autorité** dans un monde `Remote` comme `TestWorld` le fait (la même règle, lue de la même fonction), au lieu de le refuser : le pas d'un client s'écrit avec le banc ; `install` ne remplace plus en silence le mode demandé, il lit celui du monde. (c) Le manuel dit ce que fait le code : `get` rend la ligne d'une entité au commutateur `Predicted` éteint que le parcours saute ; le refus d'un graphe d'un autre mode a lieu à sa préparation et à sa liaison. (d) Tests : une requête de huit filtres **parcourue** avec le filtre du moteur ; le `get` d'une requête qui écrit, sur une entité éteinte et sur une entité reçue ; `touches(…)` qui mêle un type admis et un type refusé, et `touches()` vide avec le rédacteur ; le mode changé après la liaison ; les versions vues d'un passage au suivant sur deux pas ; les lignes d'une famille comparées entité par entité. (e) La copie du banc qui reste dans `tests/l5_world/graph.rs` rejoint le banc commun avec `ecs-L6c`. Lot : `ecs-L6b` ; (e) `ecs-L6c` | §3.9, §3.21, §12 |
| 41 | (corrections du second tour d'`ecs-L6b` ; précise le point 40) (a) **Le mode d'autorité arrive à la liaison par `StorageBinding`** : un champ `authority`, rempli par `World::storage_binding()` du mode du monde, et son accesseur (exception de fichier : `src/entity/world.rs`, pour ce champ, son remplissage et son accesseur seulement) ; `SystemNode` garde le mode pour lequel il a été construit et le compare à la liaison ; un système exclusif fait de même par sa propre liaison, puisqu'un exclusif de l'autorité construit sans contrôle tournerait sinon chez un client ; le refus est une variante de code `ecs.bind_wrong_value` qui porte les deux modes, et son texte dit de préparer à nouveau ; le planificateur ne transmet que le code, le texte se lit au refus de la préparation. Coût : une comparaison d'entiers par nœud à chaque liaison, rien sur le chemin d'un pas. (b) **`GraphSystems` liste par leur nom les systèmes laissés de côté** : un système laissé de côté ne prend pas de place, le suivant est construit au même rang, et une liste par rang perdait sa trace ; `remove(rank)` ne retire que l'entrée placée. Tout compilateur de graphe (le banc aujourd'hui, `frame-L3` demain) laisse ainsi un système de côté sans le perdre. Lot : `ecs-L6b` | §3.9, §3.21 |
| 42 | (troisième tour de relecture d'`ecs-L6b` ; précise les points 38, 39 (e) et (h), 40 (a) et 41) (a) **Seule la forme `Type::<f64>::nom` est celle d'un type générique** (deux deux-points, le paramètre entre chevrons, deux deux-points) : `<f64>::sin(x)` reste refusé où qu'il soit écrit, après les deux-points d'un champ, après un mot-clé (`return`, `match`, `mut`, `break`) comme en tête d'expression ; la forme entre chevrons est refusée aussi quand elle nomme le flottant par un chemin (`<core::primitive::f64>`). Le correctif du point 39 (e) prenait pour un générique tout ce qui précédait les chevrons, et une fonction de la plateforme pouvait tourner dans un système rejoué. (b) **Un graphe garde le mode pour lequel il a été préparé et le compare lui-même à la liaison** : un graphe dont tous les systèmes sont laissés de côté n'a aucun nœud qui compare, et se liait à un monde d'un autre mode ; la liaison d'un système exclusif refuse d'abord un autre monde que le sien, comme les autres nœuds. (c) **Un monde refuse de changer de mode d'autorité tant qu'un graphe lui est lié** : qui change le mode délie d'abord, puis prépare à nouveau (point 39 (h)) ; la règle ne tient plus à la discipline de l'appelant, un graphe déjà lié ne pouvant plus tourner dans l'ancien mode. Ce refus vit avec le réglage `ecs.authority.check`. (d) Le manuel ne promet pas la vérification des entités détruites avant qu'elle existe ; la documentation des codes de refus d'une classe dit `destroys_with`. (e) Deux systèmes différents de même nom stable dans un graphe sont refusés, avec la vérification des enregistrements, qui les lit par leur nom. Lot : `ecs-L6b` pour (a), (b) et (d) ; (c) `levee-ecs-b` ; (e) `ecs-L10` | §3.9, §3.17, §3.21 |
| 43 | (corrections du troisième tour d'`ecs-L6b` ; précise le point 42 (b)) **le point où un graphe se lie au monde** vit dans `src/deferred/nodes.rs` (`apply_nodes`), hors des fichiers d'`ecs-L6b` : c'est là que le graphe compare le mode pour lequel il a été préparé, d'une comparaison d'entiers par graphe et par liaison. Il se fait avec le point 42 (c), dans `levee-ecs-b`, qui tient ces fichiers et le réglage du mode : les deux ferment ensemble le cas d'un mode changé entre la préparation et la liaison. `ecs-L6b` garde de 42 (b) la liaison d'un système exclusif, qui refuse un autre monde que le sien. Lot : `levee-ecs-b` | §3.9 |

Esquisses qui entrent au §4 (signatures seulement) :

```rust
// ---- ecs-L6a: a graph of systems, prepared before it is bound ----
pub struct GraphSlot(pub u8);   // which graph of the world (step, service, resimulation…), chosen by who binds
pub struct SystemSetup<'a> { pub world: WorldId, pub types: &'a FrozenTypes, pub rank: NodeRank, /* phase, rules;
                             ecs-L6b: pub pass: u32, pub resim: bool, pub authority: AuthorityCheck */ }
pub struct GraphSystems { /* by rank: components and resources written, Structural, classes; WorldId; types stamp */ }
impl GraphSystems {                                              // compile time, without the world
    pub fn new(world: WorldId, types: &FrozenTypes) -> Self;
    pub fn add(&mut self, rank: NodeRank, decl: &'static SystemDecl, built: &BuiltSystem) -> Result<(), EcsError>;
    pub fn add_node_writes(&mut self, rank: NodeRank, components: &[ComponentKey], resources: &[ResourceKey])
        -> Result<(), EcsError>;                                 // the exclusive nodes of frame.md that write
    pub fn check(&self) -> Result<(), EcsError>;                 // ecs-L6b: the cosmetic rules over the whole graph
}
impl World {
    /// Out of a step, before storage_binding(): writers SystemId(rank) for Structural nodes, writers no graph names
    /// removed, the written tables of `graph` replaced. StepOpen, BindingOpen, Busy, Full, ecs.bind_wrong_value.
    pub fn prepare_systems(&mut self, graph: GraphSlot, systems: &GraphSystems) -> Result<(), EcsError>;
}
impl NodeSet { pub fn for_graph(graph: GraphSlot, nodes: u32) -> Self; }   // with_capacity(nodes) is GraphSlot(0)
#[diagnostic::on_unimplemented(message = "`{Self}` cannot be compared bit by bit",
                               note = "derive `SameBits` on it, or mark the component `no_same_bits`")]
pub trait SameBits { fn same_bits(&self, other: &Self) -> bool; }       // every field, no short-circuit; floats by to_bits
impl<T: SameBits> TrackedMut<'_, T> { pub fn set_if_changed(&mut self, value: T) -> bool; }       // was T: PartialEq
impl<T: SameBits + Copy> ChunkWrite<'_, T> { /* write_tracked, write_tracked_with: compared by same_bits */ }
// EcsError gains: AccessConflict { system, other } (task.access_conflict), AccessContradiction { system, ty }

// ---- ecs-L6c: new keys for the same types ----
impl World {
    /// Service batch, exclusive; out of a step, no binding, no live share, nothing deferred waiting.
    /// Checks everything and builds the new tables first (an error leaves the world as it was), then only swaps.
    pub fn rekey(&mut self, types: &FrozenTypes) -> Result<RekeyReport, EcsError>;
}
pub enum RekeyRefusal { SharesAlive { shares: u32 }, DeferredPending, LayoutChanged, DeclarationChanged, TypeGone }
pub struct RekeyReport { pub types_kept: u32, pub types_added: u32, pub types_forgotten: u32,
                         pub archetypes: u32, pub log_records: u64 }
pub struct KeyMap { /* old ComponentKey, ResourceKey, EventKey → new; read only */ }
// StructureObserver gains: fn rekeyed(&mut self, map: &KeyMap) {}   (default: nothing)
// EcsError gains: RekeyRefused { ty: Option<&'static str>, reason: RekeyRefusal } (ecs.rekey_refused), TypesChanged
```

**Amendement 25 (2026-11-26, validé par DEC-233 et DEC-236)** : ce que l'audit « tout est réglable » du code fusionné (`t3dd_ecs`, `t3dd_reflect`, 2026-11-26) et `reglages.md` amendement 19 demandent à ce design. Le mainteneur : « je veux pas de valeurs en dur » ; tout est levé avant la fusion de `core-LT5` (DEC-236). Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | **les réglages `ecs.*` que le monde fusionné tient sont déclarés tout de suite** (`reglages.md` amendement 19 points 2 et 13) : l'ensemble `EcsSettings` (`#[derive(Settings)]`, `src/settings/world.rs`) porte les défauts et bornes de `chunk.*`, `entity.*`, `apply.*`, `log.*`, `archetype.warn_tail_fraction`, `events.retention_steps`, `authority.check` et des réglages neufs ci-dessous ; `EcsRules::with_rules(facts)` devient `EcsRules::from_settings(&EcsSettings, facts)` (le `Default` de l'ensemble pour un monde sans registre) ; les `DEFAULT_*` et les bornes de `registry/rules.rs` disparaissent, et `EcsRules::bounded` aussi : un monde créé avec des règles écrites à la main les contrôle par la déclaration et refuse avec la plage (`ecs.rules_out_of_range`, code neuf). `ecs.spatial.*` sort d'`EcsRules` jusqu'à `ecs-L7`, qui le déclare avec son lecteur dans `src/settings/spatial.rs` (fichier créé vide). `ecs-L8` garde l'inscription de l'ensemble, les commandes et la page du manuel. Lot : `levee-ecs-a` | §3.5, §9 |
| 2 | **un monde reçoit ses réglages en marche** (le §4 n'avait que `World::new`) : le monde tient l'ensemble `ecs` comme une copie publiée parmi les autres (§3.10) ; quand une version de réglages le change, `apply_delta`, à l'étape 1c, écrit la copie puis appelle `World::apply_rules` ; `World::apply_step_facts` reçoit la durée du pas et le retard toléré quand la cadence de la piste change (au lot de service, `frame.md` amendement 11). Aucune allocation (les règles sont des valeurs simples, recopiées en place à la frontière, aucun nœud en cours). Ce qui prend effet quand : **tout de suite**, au pas qui suit l'étape 1c : `chunk.spare_per_column`, `apply.batch_budget_fraction`, `log.*` (y compris la fenêtre `auto` recalculée sur les faits neufs), `archetype.warn_tail_fraction` ; **au pas suivant** (`next_boundary`) : `apply.world_batch_rows_per_step`, `apply.world_batch_bytes_per_step`, `relation.on_target_destroyed` (une table par type de lien, taillée à la création du monde, remplie en place) ; **pour les archétypes créés ensuite** : `chunk.target_bytes`, `chunk.l1_fraction`, `chunk.min_rows`, `chunk.max_rows`, `chunk.unread_l1d_bytes` ; **au rechargement** (un monde neuf), gardés et dits en attente dans `RulesApplied` et dans `world.status` : `entity.max`, `entity.block_entries`, `events.retention_steps`. Tests `world_rules_change_while_running` (chaque réglage, effet au moment promis), `rules_applied_allocate_nothing`, `step_rate_change_moves_service_budget`. Lots : `levee-ecs-a` (`src/resource/settings.rs`, `src/registry/rules.rs`) ; `levee-ecs-b` (`src/entity/world.rs`, `src/change/log.rs`, point 12) ; `frame-L3` appelle `apply_step_facts` | §3.5, §3.10, §4, §9 |
| 3 | **`ecs.archetype.warn_tail_fraction` est lu** : chaque archétype tient, sans parcours, les octets vides de ses derniers blocs (et de ceux de chaque groupe par clé, §3.18), mis à jour quand son compte de blocs change (amendement 21 point 7) ; le monde en tient la somme ; à la fermeture du pas, au-delà de la fraction de la mémoire des blocs, l'avertissement `ecs.archetype_tail_fragmented` (code neuf) nomme les archétypes, leurs types et le type de clé d'un groupe, **une fois par franchissement** vers le haut ; `world.status` le montre (`ecs-L8`). Test `fragmented_world_warns_once`. Raison : la parade du §13 au risque « explosion du nombre d'archétypes » n'existait pas. Lots : `levee-ecs-a` (`src/registry/archetype.rs`, `src/storage/**` sauf `mod.rs`) ; `levee-ecs-b` (`src/storage/mod.rs`, la somme tenue par le monde, point 12) | §3.5, §3.18, §9 |
| 4 | (`reglages.md` amendement 19 point 12) `L1D_UNKNOWN_BYTES` devient `ecs.chunk.unread_l1d_bytes` ; sa ligne sort du tableau « Constantes gardées en dur ». Lot : `levee-ecs-a` | §3.5, §9 |
| 5 | (`reglages.md` amendement 19 point 3) les facteurs des règles de `ecs.log.max_bytes` (1/1 024 de la mémoire permise, entre 1 Mio et 256 Mio) et de `ecs.log.retained_ticks` (2 × `frame.sim.max_backlog_ticks`) deviennent des réglages (table ci-dessous) que les règles lisent. Lot : `levee-ecs-a` | §9 |
| 6 | (audit, mineur 6) **la voie de `ecs.change.default_tracking`** : une option Cargo de `t3dd_ecs`, `row-tracking-default` (§3.13 de `reglages.md`, un choix au build), éteinte par défaut (`chunks`) ; le constructeur de la déclaration d'un type (`registry/decl.rs`) lit `cfg!(feature = "row-tracking-default")`, si bien que `#[derive(Component)]` en hérite ; le réglage de build est déclaré dans `EcsSettings`. Lots : `ecs-L6b` (qui tient `registry/decl.rs` et les attributs de suivi) ; `levee-ecs-a` (la déclaration) | §3.6, §9 |
| 7 | (`reglages.md` amendement 19 point 11) `REFERENCE_DEPTH` (16, `deferred/values.rs`, amendement 23 point 13 : au-delà, un parcours de plus, jamais un mauvais résultat) ne change que le coût : réglage de build `ecs.deferred.reference_depth` (table ci-dessous). Lot : `levee-ecs-a` | §3.8, §9 |
| 8 | les constantes de la crate reçoivent leur phrase `Fixed (<sorte>):` (sortes de l'audit : 51) ; `ENTRY_BYTES` devient `size_of::<u32>()` ; `WorldSeed([u64; 2])` et `[u32; 4]` du tirage passent par une constante de structure nommée ; les corps de `data_types_max!` et `filter_stores_max!` (`query/state.rs`) prennent une constante `Fixed (structure)` (la forme du code généré, amendement 20 point 15) que le contrôle lit (`reglages.md` amendement 19 point 5) ; `RING_GROWTH` reste (l'anneau qui croît hors d'un pas, sous la borne, amendement 24 point 20) : `Fixed (structure)`, la croissance par doublement (`reglages.md` amendement 19 point 11), et `RECORD_BYTES` `Fixed (format)` (§9, la forme des segments), étiquetés par `ecs-L6a`. Lots : `levee-ecs-a` ; `levee-ecs-b` (fichiers d'`ecs-L6a`, après sa fusion : `deferred/lanes.rs`, `identity/mod.rs`, `resource/mod.rs`, `query/access.rs`) ; `ecs-L6b` (`query/state.rs`, son exception) | §9 |
| 9 | (`reglages.md` amendement 19 point 9) `ENTITY_MAX_MAX` (2³² − 1 − 2¹⁶, amendement 23 point 13) et `MOST_SECTIONS` restent des constantes `Fixed (format)` que la déclaration de `ecs.entity.max` nomme pour sa borne haute | §9 |
| 10 | **la réflexion** (`t3dd_reflect`, sous `t3dd_settings`) : `PROGRAM_CAPACITY`, `INTERVAL_CAPACITY` (256) et `KEPT_PATTERNS` (4) (amendement 5 point 6) sont des limites et des réserves : réglages de build `reflect.pattern.program_capacity`, `reflect.pattern.interval_capacity`, `reflect.pattern.kept_on_stack`, une seule valeur à la compilation de la dérivation et de l'exécution (le `option_env!` est lu par les deux crates sous le même nom), défauts en constantes `Setting default` (`reglages.md` amendement 19 points 7 et 10) ; les autres constantes (48) reçoivent leur phrase. `reflect.descriptions` est déclaré par la façade (`core.md` amendement 24 point 18). (`INTERVAL_CAPACITY`, `KEPT_PATTERNS`, `reflect.pattern.interval_capacity` et `reflect.pattern.kept_on_stack` retirés par l'amendement 31 point 36.) Lots : `levee-reflect` ; `core-L7` (déclaration) | §3.2, §9 |
| 11 | le tableau « Constantes gardées en dur » du §9 : sortent `L1D_UNKNOWN_BYTES` (point 4) ; entrent `ENTITY_MAX_MAX`, `MOST_SECTIONS`, `PENDING_GENERATION_BASE`, `RECORD_BYTES`, `REBASE_SPAN`, `REBASE_KEEP`, `TREE_NODES`, les largeurs de `CellKey64` et `CellKey128`, le motif du NaN de l'empreinte et ses étiquettes, chacune avec sa sorte | §9 |
| 12 | exceptions de fichiers : `levee-ecs-a` possède, pendant qu'`ecs-L6a` tourne, les fichiers de `t3dd_ecs` qu'aucun des lots `ecs-L6a`, `L6b` ne tient (`src/registry/rules.rs`, `archetype.rs`, `src/entity/**` sauf `world.rs`, `src/storage/**` sauf `mod.rs` et `column.rs`, `src/change/marks.rs`, `src/deferred/**` sauf `lanes.rs`, `plan.rs` et `writer.rs`, `src/resource/settings.rs`, `src/fingerprint/**`, `src/identity/**` sauf `mod.rs`, `src/settings/**` repris d'`ecs-L8`) ; les fichiers qu'`ecs-L6a` change (`src/entity/world.rs`, `src/storage/mod.rs`, `src/change/log.rs`, `src/deferred/plan.rs`, `src/deferred/writer.rs`, plus ceux du lot `levee-ecs-b` ci-dessous) passent à `levee-ecs-b`, après la fusion d'`ecs-L6a` ; la part des points 2, 3 et 5 qui les touche (`World::apply_rules`, `apply_step_facts`, la fenêtre du journal recalculée, la somme des octets vides tenue par le monde) va donc à `levee-ecs-b`, et `levee-ecs-a` écrit le reste (l'ensemble, `EcsRules::from_settings`, `RulesApplied`, le lecteur dans l'archétype) ; il est fusionné avant le départ d'`ecs-L6c`, qui tient plusieurs de ces fichiers ; `levee-ecs-b` suit `ecs-L6a` et finit avant `ecs-L6c` ; chacun lance `dev.hardcoded.check` sur ses fichiers ; `levee-reflect` possède `crates/t3dd_reflect/**` et `crates/t3dd_reflect_macros/**` | §14 |
| 13 | (précisions du point 10, relevées par `levee-reflect`) la valeur compilée de chaque réglage de build des motifs est une constante publique de `t3dd_reflect` (`PATTERN_PROGRAM_CAPACITY`, `PATTERN_INTERVAL_CAPACITY`, `PATTERN_KEPT_ON_STACK` ; les deux dernières et leurs réglages retirés par l'amendement 31 point 36, seule `PATTERN_PROGRAM_CAPACITY` reste) : c'est elle que `setting.get` rend, par la façade (`core.md` amendement 24 point 18) ; une valeur hors bornes ou qui n'est pas un entier arrête la compilation, avec la variable et la plage dans le message. La borne haute 65 536 des deux capacités est une limite de structure (une instruction et un intervalle se repèrent sur 16 bits) : elle s'écrit depuis `u16::BITS` (`reglages.md` amendement 19 point 9) (la capacité des intervalles retirée par l'amendement 31 point 36). Pour `reflect.pattern.program_capacity`, la borne haute est 4 096, un choix et non plus une limite de structure, portée par `PATTERN_PROGRAM_CAPACITY_MAX` (accordé par l'amendement 31 point 46). Une position dans le monde s'écrit `[f64; t3dd_math::AXES]`, et les octets d'un pas de chemin viennent de `FieldPath::step_bytes` (`core.md` amendement 24 points 21 et 22) : la réflexion ne recopie ni le 3 ni le 7. Lot : `levee-reflect` | §3.2, §4 |
| 14 | (conformité de `levee-reflect` : aux bornes hautes du point 10, la vérification d'un motif tient environ 66 Mio sur la pile, 55 720 octets aux défauts (valeur calculée par le code une fois les copies du point 16 comptées ; 30 952 avant elles ; l'estimation de la conformité disait 26 Kio) ; une pile de thread fait de 16 Kio à 8 Mio, et un débordement arrête le programme) **une valeur permise ne fait jamais déborder la pile** : `t3dd_reflect` publie `PATTERN_STACK_BYTES`, les octets qu'une vérification tient au plus sur la pile (l'état du parcours et les motifs gardés), calculés par `size_of` ; un quatrième réglage de build, `reflect.pattern.stack_room_bytes` (table ci-dessous), est la place qu'un thread laisse à une vérification ; la compilation s'arrête quand `PATTERN_STACK_BYTES` la dépasse, et le message nomme les trois capacités, les octets calculés et la place. Les bornes hautes des deux capacités lisent une constante `Fixed (structure)` (une instruction et un intervalle se repèrent sur 16 bits), dont la phrase dit aussi ce qui est vrai des sauts : relatifs, sur 16 bits signés, donc une boucle plus longue que 32 767 instructions est refusée comme trop complexe. La façade refuse au gel une pile de thread trop petite pour cette place (`core.md` amendement 25 point 12). (`PATTERN_STACK_BYTES`, `reflect.pattern.stack_room_bytes`, la capacité des intervalles et le contrôle croisé de la pile retirés par l'amendement 31 point 36 ; le refus d'une boucle trop longue, par le point 46.) Lot : `levee-reflect` ; `core-L7a` (déclaration et contrôle croisé) | §3.2, §9 |
| 15 | (conformité de `levee-reflect`, suite) `STARTING_TIMECODE_FORMAT` (24 images par seconde, ce que lit un format écrit sans sa cadence) est `Fixed (format)` : changer la valeur changerait le sens de documents déjà écrits ; un test fige cette lecture. Le nom de la variable d'un réglage de build s'écrit une fois (une macro donne la chaîne à `option_env!` et au message), et une vérification à la compilation le compare au nom tiré de la clé. `check_bounds` ne prépare l'état des motifs qu'au premier motif rencontré (DEC-080 : environ 4 Kio préparés à chaque appel, même sans motif). Lot : `levee-reflect` | §3.2 |
| 16 | (premier tour de relecture de `levee-reflect`) `PATTERN_STACK_BYTES` compte aussi ce qu'une vérification copie en route dans un build sans optimisation (un `KeptPatterns` et un `CompiledPattern` de plus) ; sa phrase dit ce qui n'est pas compté : les cadres de la descente du compilateur de motifs, dont la profondeur suit les groupes imbriqués d'un motif écrit dans le code source. La borne haute de `reflect.pattern.interval_capacity` est 65 535 : le nombre d'intervalles d'une classe est rangé sur 16 bits (la borne lit `u16::MAX`). Le refus « trop complexe » de la dérivation nomme les deux réglages à relever. Les étiquettes d'empreinte (`shape.rs`) sont deux énumérations aux numéros écrits sous `Fixed (format)` (`reglages.md` amendement 19 point 31), ce qui les garantit distinctes. (`PATTERN_STACK_BYTES` et `reflect.pattern.interval_capacity` retirés par l'amendement 31 point 36.) Lot : `levee-reflect` | §3.2, §9 |
| 17 | **retiré le 2026-11-26** : ce point disait qu'une plage sur un champ `Rate` était acceptée sans effet. C'était faux, vérifié par `levee-reflect` sur un essai compilé : la dérivation refuse déjà une plage sur un `Rate`, à la compilation, comme le veut `reglages.md` amendement 11 point 5 (« un `Rate` n'a pas de `range` vérifié à la compilation ») et l'amendement 6 point 7 d'ici. Les bornes d'une cadence restent tenues par le contrôle de son ensemble de réglages, avec des constantes `Setting bound` de type `Rate` ; aucun code à écrire dans `levee-reflect`. Une plage de cadences déclarée dans les descripteurs (pour que `setting.describe` la rende comme celle d'un nombre) changerait les descripteurs publics, le schéma et le format du catalogue : à trancher au lot qui déclare le premier réglage de cadence borné (`frame.sim.rate_hz`), pas ici | §3.2 |
| 18 | (corrections du premier tour de `levee-reflect`) la préparation des motifs gardés ne recopie plus rien : le code machine optimisé montrait qu'au premier motif d'une vérification, environ 33 Kio étaient recopiés et que le cadre de pile en prenait autant ; les cases se font maintenant une à une, sur place (`core::array::from_fn`, sans `unsafe`) : quatre écritures d'étiquette, environ 4 Kio mis à zéro, un cadre de 64 octets. `PATTERN_STACK_BYTES` garde le compte des copies d'un build sans optimisation (point 16) : 55 720 octets aux défauts. Les cinq `[f64; 3]` lisent `t3dd_math::AXES`. (La préparation des motifs gardés et `PATTERN_STACK_BYTES` retirés par l'amendement 31 point 36.) Lot : `levee-reflect` | §3.2, §9 |
| 19 | (deuxième tour de relecture de `levee-reflect`) **la promesse du point 14 est prouvée par un test, et sa portée est dite.** `a_check_at_its_worst_fits_the_stack_room_of_its_build` fait une vérification au pire cas (autant de motifs gardés que la capacité, chacun au plus long, plus un de trop) sur un fil dont la pile vaut exactement la place réservée compilée ; il passe aux profils que le dépôt construit (dev à `opt-level = 1`, release), aux défauts (55 720 octets comptés) comme à la limite de la place (63 976). **Sans aucune optimisation (`opt-level = 0`), la promesse ne tient pas** : le code machine montre environ 200 Ko de cadres à la première préparation (chaque valeur y passe par un temporaire), ce qu'une constante ne peut ni compter (elle ne connaît pas le niveau d'optimisation) ni éviter sans `unsafe`. Ce profil n'est donc pas pris en charge pour les motifs tant que la suite ci-dessous n'est pas faite ; la phrase de `PATTERN_STACK_BYTES` le dit, et le contrôle croisé de `core-L7a` (pile d'un fil ≥ borne basse + place d'un motif, `core.md` amendement 25 point 12) vaut pour les mêmes profils. Le refus à l'exécution `PatternTooComplex` nomme lui aussi les deux réglages à relever, par la même phrase que la dérivation ; `PATTERN_LOOP_MOST` (`Fixed (structure)`) est écrit une fois, dans le fichier commun aux deux crates. **Suite à décider avec le mainteneur (aucun lot ne la porte encore)** : compiler les motifs à la dérivation et ranger le programme en donnée statique ; la vérification n'aurait plus ni compilation, ni réserve sur la pile, ni les réglages `reflect.pattern.kept_on_stack` et `reflect.pattern.stack_room_bytes`, et tiendrait à tout niveau d'optimisation. (Cette suite est décidée par l'amendement 31 point 36, qui retire `PATTERN_STACK_BYTES`, `PatternTooComplex`, le contrôle croisé de la pile et ces deux réglages ; `PATTERN_LOOP_MOST`, par le point 46.) Lot : `levee-reflect` | §3.2, §9 |
| 20 | (questions de l'auteur de `levee-ecs-a`, 2026-11-27 ; corrige l'esquisse du point 1) **une règle ou une valeur d'auteur.** (a) `ecs.chunk.target_bytes` et `ecs.log.max_bytes` ont un défaut dérivé que **le registre** calcule sur les faits de la machine (`derived(…)`, §9) : `EcsRules::from_settings(&EcsSettings)` prend la valeur résolue, règle ou valeur d'auteur, sans avoir à les distinguer. (b) `ecs.log.retained_ticks` (« entier ou `auto` », §9) se déclare dans la forme facultative (`Option<u32>`, `reglages.md` §3.3), vide par défaut : vide veut dire « la règle `auto` », que **le monde** applique sur les faits de son pas (`World::apply_step_facts` : le retard toléré de sa piste, que le registre ne connaît pas), comme les réglages « entier ou `auto` » du conducteur (`frame.md` amendement 11 point 49 (b)) ; `world.status` dit la fenêtre appliquée (`ecs-L8`). (c) **Un monde sans registre** garde `EcsRules::with_rules(facts)` : les défauts déclarés, et les deux règles de la machine calculées sur `facts` par les mêmes fonctions que nomme la déclaration (une seule copie de chaque règle) ; le `Default` seul de l'ensemble donnerait les valeurs d'une machine qui ne dit rien (des blocs de 16 Kio au lieu de 64 Kio sur la machine de mesure). Lot : `levee-ecs-a` | §3.5, §4, §9 |
| 21 | (mêmes questions : ce que `levee-ecs-a` ne peut pas écrire sans les fichiers des autres) **passent à `levee-ecs-b`**, avec leurs exceptions de fichiers : (a) le refus d'un monde créé avec des règles hors plage (`ecs.rules_out_of_range`, sa variante dans `src/registry/error.rs`) et le retrait d'`EcsRules::bounded` (`src/registry/rules.rs`), les tests qui écrivaient exprès une valeur hors bornes passant au refus (`tests/l5_world/hooks.rs`, `src/stage/tests.rs`, `tests/l3_world/gate.rs`) ; (b) **le point 3 en entier** (le lecteur des octets vides dans l'archétype, la somme tenue par le monde, l'avertissement à la fermeture du pas dans `src/change/step.rs`, le code `ecs.archetype_tail_fragmented`) : la déclaration de `ecs.archetype.warn_tail_fraction` reste dans `EcsSettings` (le champ existait déjà, non lu, dans le code fusionné), et sa description ne promet l'avertissement qu'une fois le lecteur écrit ; (c) les alias que `levee-ecs-a` garde pour les fichiers des autres (`L1D_UNKNOWN_BYTES`, `LOG_RETAINED_TICKS_MIN`, `LOG_RETAINED_TICKS_MAX`) sont retirés, leurs lecteurs lisant la déclaration ; (d) **`row-tracking-default` en entier** (corrige l'amendement 24 point 29, pour ne pas retenir la fusion de `levee-ecs-a` derrière celle d'`ecs-L6b`) : la ligne de `crates/t3dd_ecs/Cargo.toml`, la lecture `cfg!` de `src/registry/decl.rs`, la déclaration du réglage de build dans `src/settings/world.rs` | §3.5, §3.6, §9, §14 |
| 22 | (même auteur) **la règle de `ecs.log.max_bytes` ne peut pas sortir de ses bornes** : `ecs.log.derived_floor_bytes` et `ecs.log.derived_cap_bytes` ont pour bornes celles de `ecs.log.max_bytes` (1 Mio à 4 Gio), lues des mêmes constantes ; la table de l'amendement se lit ainsi (le plancher admettait 64 Kio, sous la borne basse de ce qu'il règle) | §9 |
| 23 | (même auteur) **la borne haute de `ecs.deferred.reference_depth` est 32**, pas 256 : le parcours ne retient pas les types déjà vus. Un type qui se contient lui-même ne coûte qu'une description par niveau (33 à la profondeur 32 ; un test tient ce compte : l'estimation d'abord écrite ici, 2^(profondeur/2), était fausse) ; le pire cas est une chaîne de types distincts sans référence d'entité dont chacun contient le suivant deux fois : de l'ordre de 2^k visites pour k types enchaînés, à la création du monde, soit 65 536 au défaut (16) et jamais fini à 256. **Le parcours retient donc les types vus** (point 27). Un parcours qui retient les types vus lèverait cette limite : à écrire le jour où un jeu demande plus profond | §3.8, §9 |
| 24 | (même auteur) ce que `setting.get` rend pour un réglage de build déclaré dans un ensemble est sa valeur compilée, que la façade lit dans la constante publique du réglage (`core.md` amendement 24 points 27 et 28) : `core-L7a`, rien dans `levee-ecs-a` | §9 |
| 25 | (conformité courte de `levee-ecs-a`, 2026-11-27) **comment se lit la colonne « Portée » du §9** : « moteur » et « moteur, projet » donnent la source `project` (le défaut déclaré est la part du moteur) ; les réglages dérivés des faits de la machine (`ecs.chunk.target_bytes`, `ecs.chunk.unread_l1d_bytes`, `ecs.log.max_bytes`) ont aussi la source `platform` ; « projet, scène » donne `scope = track`, sources `project, scene` ; « immédiat », « au pas suivant » et « archétypes créés ensuite » se déclarent `next_boundary`, le moment fin étant celui de `RulesApplied` (point 2), et la description d'un réglage pris pour les archétypes créés ensuite le dit ; « rechargement » se déclare `reload(resource("world"))`. **Chaque réglage que seule une règle lit a un test où sa valeur, posée dans une source, change ce que le registre calcule** (`ecs.chunk.l1_fraction`, `ecs.chunk.unread_l1d_bytes`, `ecs.log.memory_fraction`, `ecs.log.derived_floor_bytes`, `ecs.log.derived_cap_bytes`), et le nom d'un réglage lu par une règle ne s'écrit qu'une fois, ou un test tient que la liste `reads` et les constantes s'accordent : une faute de frappe ramenait sinon la règle à son défaut sans bruit. Lot : `levee-ecs-a` | §9 |
| 26 | (même conformité ; précise les points 2, 20 et 21) **ce qui reste à `levee-ecs-b`**, en plus du point 21 : (a) tant que `World::apply_rules` n'existe pas, le monde ne lit ses règles qu'à sa création : aucun hôte n'applique `ecs.*` à un monde qui tourne avant la fusion de `levee-ecs-b` (`core-L7a` inscrit l'ensemble) ; `levee-ecs-b` reçoit l'exception `src/resource/settings.rs` : `apply_delta` relit les copies des ensembles `ecs.*` et appelle `World::apply_rules`. (b) `EcsRules` ne garde de `ecs.log.retained_ticks` que la valeur écrite (`Option<u32>`, vide : la règle `auto`) ; la fenêtre appliquée est un état du monde, calculé à sa création, par `apply_rules` et par `apply_step_facts` ; les deux champs que `levee-ecs-a` laisse (la fenêtre appliquée et la valeur écrite), qui peuvent se contredire, se réduisent à celui-là. (c) `ecs.authority.check` est lu par `EcsRules::from_settings` et appliqué par `World::new` et `World::apply_rules`, pris au rechargement du graphe des pas ; jusque-là sa description dit ce qu'il règle sans promettre l'effet. (d) **La borne d'une page est celle de la règle** de `ecs.chunk.target_bytes`, sur la page lue ; la borne déclarée du réglage est la plus petite page des systèmes visés (`t3dd_alloc::FALLBACK_PAGE_BYTES`) ; une valeur d'auteur sous la page lue est prise telle quelle (un bloc plus petit qu'une page ne coûte que de la place), ni relevée en silence par le monde ni refusée, et `world.status` montre la page et la taille prise (`ecs-L8`). (e) **Les niveaux qui portent des workers de frame** : le fait `cpu.levels` ne le dit pas, et la règle des blocs prend le cache du premier niveau en usage, ce qui est juste tant que l'ordonnanceur place ses workers de frame sur un seul niveau ; quand il les place sur plusieurs, le fait gagne par niveau la marque de ces workers, et la règle prend le plus petit cache des niveaux marqués (`core-L7a` pour le fait, `levee-ecs-b` pour la règle) | §3.5, §3.10, §9 |
| 27 | (même conformité ; complète le point 23) **le parcours des références retient les types vus** : un type déjà parcouru jusqu'au bout rend sa réponse sans être reparcouru, un type déjà sur le chemin en cours n'ajoute rien ; le coût est linéaire dans le nombre de types distincts, pour une petite table allouée à la création du monde, jamais dans une image ; `ecs.deferred.reference_depth` (1 à 32) ne borne plus que la pile du parcours (au-delà : « peut en tenir une », un parcours de valeurs de plus, jamais un mauvais résultat). Test : une chaîne de 32 types distincts dont chacun contient deux fois le suivant rencontre au plus 33 types. Aucun compteur qui ne sert qu'aux tests ne tourne dans le code livré. Lot : `levee-ecs-a` | §3.8, §9 |
| 28 | (troisième tour de relecture de `levee-reflect`, 2026-11-27) (a) **La place de pile d'une vérification est ce que la vérification peut prendre, pas la pile entière d'un fil** (précise le point 19) : le test `a_check_at_its_worst_fits_the_stack_room_of_its_build` donne à son fil la place réservée compilée **plus ce que la bibliothèque standard garde d'une pile de fil sur la plateforme** (sous Windows, la garantie de pile qu'elle pose à chaque fil pour traiter un débordement, 0x5000 octets : `reserve_stack` de `library/std/src/sys/pal/windows/stack_overflow.rs`, appelée au départ de chaque fil par `library/std/src/sys/thread/windows.rs`, lu à l'étiquette 1.100.0 ; plus la page de garde d'une pile, que Windows ne rend jamais, « Thread Stack Size » de la documentation de Microsoft ; rien ailleurs), dans une constante du test qui dit sa source ; avec la place seule, le test pouvait déborder sous Windows alors que la vérification tient dans sa place. La CI le fait tourner sous Windows à la porte. (La place de pile et ce test retirés par l'amendement 31 point 36 ; la petite pile se prouve par `a_check_fits_a_small_stack`.) (b) **`t3dd_reflect_macros` dépend de `t3dd_base`** (la ligne du §3.1 suit) : la dérivation et l'exécution lisent les mêmes réglages de build `reflect.pattern.*`, par le même fichier et la même aide (`build_setting!`), une seule source ; le prix est une compilation de `t3dd_base` et de ses dépendances pour l'hôte quand la cible diffère de l'hôte, un coût de build seulement. (c) La règle « un nom du moteur a au moins deux segments » est encore recopiée dans `crates/t3dd_ecs_macros/src/names.rs` : elle lit `t3dd_base::is_dotted_name` à son tour (lot : `levee-ecs-b`, exception sur ce fichier et sur le manifeste de `t3dd_ecs_macros`, une fois `levee-reflect` fusionné) | §3.1, §3.21 |
| 29 | (premier tour de relecture complète de `levee-ecs-a`, 2026-11-27 ; précise les points 22, 24 et 27, et `reglages.md` amendement 19 points 14 et 46) (a) **Une seule table des types vus par création de monde** : le parcours des références la refaisait pour chaque type de composant, et une partie commune à plusieurs composants était reparcourue autant de fois ; un seul parcours sert tous les types, et la table ne garde pas un « oui » qui ne vient que de la profondeur la plus grande atteinte (exception de fichier : `src/entity/world.rs`, pour le seul appel de ce parcours). (b) **`ecs.chunk.min_rows` au-dessus de `ecs.chunk.max_rows` est refusé** par un contrôle de l'ensemble qui nomme les deux clés : le calcul des blocs gardait `min_rows` sans rien dire. (c) Une constante `Setting bound` partagée (`LOG_BYTES_LEAST`, `LOG_BYTES_MOST`) est `pub` dans un module privé, sans être exportée de la crate ; seule `REFERENCE_DEPTH` est publique (point 24). (d) L'avertissement « cache inconnu » dit la taille que la règle a prise (`ecs.chunk.unread_l1d_bytes`), et ne dit « repli » que pour un repli (même exception de fichier, pour ce texte). (e) Une conversion qui arrondit ou sature le dit par son nom : aucun `as` qui tronque dans la règle du journal. (f) Tests : l'empreinte connue d'un petit monde donné est figée ; la liste de tous les champs des règles tient chaque variante, dans l'ordre, et dans le masque de 32 bits ; la liste des champs pris « au rechargement » s'accorde avec les déclarations ; le contrôle de `tests/l3_world/gate.rs` qui veillait sur deux constantes que ce lot retire part avec elles (exception de fichier). Lot : `levee-ecs-a` | §3.4, §3.17, §9 |
| 30 | (corrections du premier tour de `levee-ecs-a` ; précise le point 29 (d)) (a) L'exception sur `src/entity/world.rs` couvre aussi la phrase du champ qui dit si la règle des blocs a lu le cache : elle se corrige avec le message. (b) **Sur le chemin du registre, le message « cache inconnu » ne sait pas dire « repli »** : les règles du monde ne savent pas si une taille de bloc vient d'un auteur ou d'un calcul, et un vrai repli y est annoncé comme la taille du réglage ; le registre transmet l'origine de la valeur avec `levee-ecs-b`, qui reprend ce fichier. (c) (conformité finale de `levee-ecs-a`) L'exception sur `tests/l3_world/gate.rs` couvre aussi les quatre noms de plus que son contrôle surveille, et son commentaire. (d) **La part du pas donnée à l'application des lots** (`ecs.apply.batch_budget_fraction`, `src/deferred/batch.rs`) lit ses bornes de la plage déclarée et convertit par la conversion du socle ; un test fait varier le réglage et voit le budget bouger ; le ramenage lui-même disparaît quand un monde refuse des règles hors plage (point 21 (a)), dans `levee-ecs-b`, qui reçoit ce fichier pour cette seule fonction. (e) Les constantes de format du point 11 portent leur phrase d'étiquette, même là où l'outil ne les refuse pas. Lot : `levee-ecs-a` ; (b) et la fin de (d) `levee-ecs-b` | §3.4, §9 |
| 31 | (arrêts et questions de l'auteur de `levee-ecs-b`, 2026-11-27 ; précise les points 2, 3, 21, 26 et l'amendement 24 points 42 (c) et 43) (a) **Où vivent les règles d'un monde qui les reçoit en marche** : les règles vivantes sont un champ du monde, hors du stockage qu'il partage avec les nœuds liés ; `apply_rules` les réécrit en place à la frontière, sans mutabilité intérieure, et tout lecteur côté monde les lit du monde (le nœud de plan, les lots de création). Les deux seules valeurs qu'une part lit en parallèle (la réserve par colonne, et le fait qui dit si la mémoire rendue revient au système) vivent dans le stockage partagé comme deux atomiques, écrits à la frontière, lus en mode relâché une fois par part : le prix d'une lecture ordinaire. Exceptions de fichiers : `src/deferred/batch.rs` (les lots lisent les règles du monde) et le nœud de rangement de `src/deferred/nodes.rs` (ces deux lectures). (b) **`World::apply_rules` peut refuser** : il rend `Result<RulesApplied, EcsError>` ; des règles hors plage sont refusées par la fonction qui juge celles de `World::new` (`ecs.rules_out_of_range`), et le monde reste entier ; `apply_delta`, qui passe une copie déjà jugée par le registre, rend ce refus à son appelant sans rien appliquer à moitié. (c) **Un mode d'autorité changé en marche ne fait pas refuser les autres règles** : tant qu'un graphe est lié, `apply_rules` garde le mode neuf en attente, le dit dans `RulesApplied` par un moment à lui (au rechargement du graphe) et dans `world.status`, et applique le reste ; le monde prend le mode en attente dès qu'aucun graphe ne lui est lié : à la liaison suivante, avant la comparaison du point 43 (un graphe préparé pour l'ancien mode y est donc refusé, il se prépare à nouveau), ou à l'appel suivant d'`apply_rules` ; sans graphe lié, tout de suite. L'appel direct `World::set_authority_check` refuse, lui, tant qu'un graphe est lié (amendement 24 point 42 (c)) : il rend un `Result`. Exceptions : `src/deferred/hooks.rs` (cette seule fonction), `tests/l6b_world/authority.rs`, `prediction.rs` et `classes.rs` (la seule forme de l'appel). (d) **Le monde sait qu'un graphe lui est lié par ses parts** : le nœud de plan, qui compare déjà le mode à la liaison, prend une part comme les autres nœuds, si bien qu'un graphe sans nœud de stockage ni système parallèle compte aussi ; le prix est à la liaison seulement. (e) **Le refus d'un monde aux règles hors plage, et les bancs d'essai qui écrivaient sous la borne** : exceptions `tests/common/machine.rs` et `src/stage/attribute_tests.rs` : le banc donne lui-même la taille que le ramenage donnait, pour que chaque test garde la taille de bloc qu'il avait ; aucun contrôle affaibli. `tests/l4_world/step.rs` : la seule ligne qui écrit la fenêtre du journal (point 26 (b)). (f) **`row-tracking-default`** (point 21 (d)) : les tests qui supposaient un marquage par bloc le déclarent sur leurs types, pour tenir sous les deux constructions : exceptions `tests/l3_accounts.rs`, `tests/l3_world/identity.rs`, `tests/l4_world/marks.rs` (ces seules déclarations) ; l'ensemble du réglage de build s'exporte à côté d'`EcsSettings` (une ligne de `src/settings/mod.rs`), sans autre export tant qu'aucun lecteur hors de la crate n'existe. (g) **Un petit monde n'avertit pas pour rien** : réglage neuf **`ecs.archetype.warn_tail_min_bytes`** (entier, octets ; défaut 1 Mio, `machine = none` ; `reasoning:` sous un mébioctet de lignes vides, le monde tient dans les caches d'un cœur des machines visées, et sa fragmentation ne coûte ni mémoire qui compte ni défaut de cache : la part seule ferait avertir tout monde de quelques entités dès son premier pas ; 0 à 1 Gio, 0 : la part seule juge ; portée, sources, écrivain et prise d'effet de `ecs.archetype.warn_tail_fraction`) : l'avertissement part quand les octets vides atteignent ce plancher **et** dépassent la part, une fois par franchissement vers le haut. (h) **L'avertissement est une seule ligne, sans parcours dans un pas** (corrige le point 3, qui lui faisait nommer chaque archétype) : dans un monde très fragmenté, une ligne par archétype et par type en écrirait des milliers à la fermeture d'un pas ; la ligne dit les deux sommes, la part et le plancher, et où lire le détail : `world.archetype.list` (`ecs-L8`), qui rend par archétype ses octets vides, ses octets utilisés et le type de clé de ses groupes, calculés à la demande depuis les compteurs qu'il tient déjà. (i) **Ce que tient le monde** (corrige « une addition quand le compte de blocs change », qui ne donnait pas une somme juste) : deux sommes, les octets des blocs utilisés (colonnes seulement, sans les blocs gardés en réserve ; elle bouge quand un compte de blocs change) et les octets des lignes vivantes (une addition de la taille d'une ligne de l'archétype par ligne prise ou rendue, une seule pour un lot de N lignes) ; les octets vides sont leur différence, faite à la fermeture du pas. Rien d'autre par ligne : ni état recalculé avant et après, ni multiplication. (j) **Le monde n'inscrit aucun fil au journal** : c'est l'ordonnanceur qui inscrit ses fils, hors d'une frame ; le fil qui crée un monde n'est pas celui qui ferme ses pas dans un jeu. Un test ou un outil qui fait tourner un monde sur son propre fil l'inscrit comme le fait un hôte ; le test « zéro allocation » d'un franchissement le fait, dans un monde qui passe le plancher. (k) **L'origine d'une taille de bloc se lit dans la forme du champ** (point 30 (b)) : vide veut dire « la règle », une valeur « une taille donnée » ; l'hôte qui lit dans la provenance du registre que la valeur est celle de la règle passe le vide ; aucune interface de plus. (l) §3.1 : `t3dd_ecs_macros` dépend de `t3dd_base` pour la règle des noms (point 28 (c)). Lot : `levee-ecs-b` ; `ecs-L8` pour `world.archetype.list` | §3.1, §3.5, §3.9, §3.10, §4, §9 |
| 32 | (seconds arrêts de l'auteur de `levee-ecs-b`, 2026-11-27 ; corrige et précise le point 31) (a) **Le mode d'autorité en attente n'est pris qu'à l'appel suivant d'`apply_rules` fait sans graphe lié** (corrige 31 (c), qui le prenait aussi à la liaison suivante) : la liaison ne peut pas écrire le monde, et rendre le mode atomique pour cela ne se justifie pas ; l'hôte délie, rappelle `apply_rules`, prépare à nouveau ; un graphe préparé pour le mode neuf et lié avant cet appel est refusé par la comparaison de l'amendement 24 point 43, qui le dit ; `world.status` montre ce qui attend. (b) **Le banc d'essai d'un système seul fait lui-même ce que la règle demande à un hôte** : quand on change son mode, il lâche d'abord les nœuds qu'il garde liés, puis prépare à nouveau ; le refus de `World::set_authority_check` tant qu'un graphe est lié (31 (c)) tient alors sans que les tests du banc changent de sens. Exception : `src/stage/alone.rs` (ce seul point) ; `tests/l6b_world/authority.rs` passe par lui. (c) **Fichiers** : `tests/l6a_world/binding.rs` (le compte des parts, que le nœud de plan porte d'une de plus, et son commentaire : 31 (d)) ; `tests/l3_world/support.rs` et `tests/l4_world/support.rs` (les types de ces bancs déclarent leur marquage : 31 (f)) ; `src/lib.rs` (une ligne : le type des bornes du refus `ecs.rules_out_of_range` s'exporte avec l'erreur qui le porte). (d) **Un type du socle suit le marquage par défaut de la construction** : un test qui en dépend calcule ce qu'il attend depuis la constante du réglage de build, pour tenir sous les deux constructions ; il ne déclare rien sur ce type. (e) **Le refus d'`apply_rules` par la voie du registre** (précise 31 (b)) : le trait par lequel le registre applique une copie ne rend rien ; le monde rend donc le refus par sa propre fonction, et la mise en œuvre du trait l'écrit au journal en une ligne, avec son code, les règles restant celles d'avant. Le registre ayant déjà jugé les plages, ce refus ne vient que d'un jugement entre champs. (f) **Un lot de N lignes** (précise 31 (i)) fait N additions, une par ligne, et une seule écriture des sommes partagées, à la fin du changement ; une seule addition par lot demanderait de prendre N lignes d'un coup dans la disposition, ce que ce lot ne fait pas. Lot : `levee-ecs-b` | §3.5, §3.9, §3.10, §4 |
| 33 | (conformité courte de `levee-ecs-b`, 2026-11-27 ; précise les points 2, 21 (a), 26 (e) et 31, l'amendement 24 points 19 et 20) (a) **Une fenêtre du journal qui grandit en marche réserve sa place à la frontière où la règle est prise** : quand `apply_rules` ou `apply_step_facts` change la fenêtre du journal ou `ecs.log.max_bytes`, le monde redonne au journal la place de sa fenêtre courante (la règle neuve et les lecteurs vivants), par la fonction qui le fait déjà à la création du monde : elle grandit tout de suite, hors d'un pas ; elle rapetisse au rognage suivant. Le « aucune allocation » du point 2 vaut pour toute application qui n'agrandit pas cette fenêtre ; celle qui l'agrandit alloue une fois, à la frontière, jamais dans un pas : ouvrir un pas n'alloue toujours pas (amendement 24 point 19). Tests : après une fenêtre doublée par `apply_rules`, puis par `apply_step_facts`, deux fenêtres entières de pas s'ouvrent sans une allocation. (b) **Le refus d'une règle hors plage dit aussi la valeur reçue** (`RulesOutOfRange` gagne `value`, de la forme de ses bornes) : le réglage, la valeur, la plage, comme les refus des autres crates. (c) **Un lecteur du journal qui demande une fenêtre plus longue que la borne haute d'`ecs.log.retained_ticks` est refusé** (`World::require_log_window` rend ce refus, avec le réglage, la valeur et la plage) : une demande ramenée en silence laisserait un lecteur croire qu'il a des pas que le journal ne garde pas ; qui veut la plus longue lit la borne de la déclaration. (d) Le défaut d'`ecs.change.default_tracking` s'écrit une fois : la constante du réglage de build lit celle que la déclaration engendre. (e) Les textes disent vrai : le code `ecs.archetype_tail_fragmented` (une ligne, point 31 (h)), le renvoi à `bounded` retiré, et le manuel des systèmes (délier le graphe avant de changer de mode d'autorité ; un mode reçu par les réglages attend l'application suivante faite sans graphe lié). (f) Exception de fichier : `src/stage/tests.rs`, pour le test du point 43 de l'amendement 24 (le graphe refusé à la liaison). (g) **Ce que le lot laisse, inscrit** : la règle des blocs sur les niveaux marqués (point 26 (e)) attend le fait : la marque des workers de frame par niveau dans `cpu.levels` est à `core-L7a`, la règle qui prend le plus petit cache des niveaux marqués à `ecs-L8` ; un vrai changement d'un ensemble `ecs.*` venu du registre, de bout en bout jusqu'au monde, est tenu par un test de `core-L7b`, qui appelle `apply_rules` sur les mondes. Les esquisses du §4 et la ligne du §9 suivent. Lot : `levee-ecs-b` ; (g) `core-L7a`, `core-L7b`, `ecs-L8` | §3.7, §3.10, §4, §9 |
| 34 | (premier tour de relecture complète de `levee-ecs-b`, 2026-11-27 ; précise les points 2, 30 (b), 31 (c), 32 (a) et 33 (a)) (a) **`apply_rules` et `apply_step_facts` se refusent dans un pas ouvert** (l'erreur `StepOpen` qui existe) : ce sont des appels de frontière ; la place du journal ne grandit jamais dans un pas, même appelée par un système exclusif. De même `require_log_window` et `reserve_log` (second tour) : refusés dans un pas ouvert. (b) **Une place du journal que la mémoire refuse est un refus rendu** (`Full`) : le monde garde alors ses règles d'avant, entières ; rien n'est avalé pour allouer plus tard dans un pas. (c) **Le mode d'autorité : le dernier appel l'emporte.** Un appel direct à `set_authority_check`, fait sans graphe lié, remplace aussi le mode reçu par les réglages qui attendait : plus rien n'attend, et l'état du monde le montre. Le mode en attente se lit de l'état du monde par un champ, pas par un texte, et directement par `World::authority_check_waiting()`, qui lit ce seul champ sans construire l'état du monde (l'état le montre par cette même fonction) : le lot de service s'en sert pour le prendre (il délie, appelle `set_authority_check` avec ce mode, prépare à nouveau ses graphes : amendement 24 point 39 (h), `frame-L3`) ; aucun hôte ne refait les règles pour cela. Le registre reste la source du mode (second tour) : un mode posé par un appel direct qui contredit le registre vaut jusqu'au prochain delta `ecs.*`, qui remet celui du registre ; la documentation de `set_authority_check` le dit. (d) **Une taille de bloc laissée à la règle reste à la règle** quand un ensemble `ecs.*` change : les règles tirées des copies gardent l'origine que le registre transmet (point 30 (b)) ; `RulesApplied` ne dit changé que ce qui change. (e) **La taille de bloc résolue se calcule une fois**, à la création du monde et quand ses règles sont prises ; la création d'un archétype et l'état du monde la lisent : rien n'est recalculé quand rien ne change. (f) Le banc d'un système seul qui se voit refuser un changement de mode d'autorité retrouve ses systèmes préparés avant de rendre le refus : aucun système « laissé de côté » sans erreur. (g) Les textes disent vrai : « rien n'est alloué » devient « rien, sauf la place du journal quand sa fenêtre grandit, à la frontière » ; le refus d'une demande de lecteur dit la plage réellement admise ; la ligne de journal d'un refus de règles dit le réglage, la valeur et la plage. (h) Tests : chaque champ des règles a son refus hors plage ; chaque réglage `ecs.*` a son effet en marche, un archétype neuf prenant la taille neuve ; la demande d'avant d'un lecteur reste après un refus. (i) (conformité finale) **Un refus par la voie des réglages, par manque de mémoire** (`Full`, la place du journal) : les copies `ecs.*` du monde portent déjà la valeur neuve, le monde garde ses règles d'avant, entières ; l'écart est dit au journal, et le delta `ecs.*` suivant refait les règles depuis les copies ; ce cas ne naît que d'une pénurie de mémoire, et le monde lui-même n'est jamais à moitié changé (l'emprunt du graphe des archétypes se prend avant la réservation de la place). La règle des lignes d'un bloc ne garde aucun `max` qui recopie une borne. Une insertion à l'unité lit la déclaration du composant une seule fois. (j) (troisième et quatrième tours de relecture) **Le refus de la fenêtre qu'un lecteur du journal demande a sa variante**, `EcsError::WindowOutOfRange`, sous le même code `ecs.rules_out_of_range` : son texte dit que la plage est celle d'une demande, pas celle du réglage ; le texte d'un refus de règle dit « la plage admise ici », vraie aussi quand un champ est borné par un autre (`ecs.chunk.min_rows` au-dessus de `ecs.chunk.max_rows`) ; aucun texte formé hors d'un refus. Un changement de groupe et un ajout de composant prennent la fonction de groupe de la déclaration que l'appelant tient. Lot : `levee-ecs-b` ; (c) `frame-L3b` pour la prise du mode au lot de service (`frame.md` amendement 12 point 69) | §3.5, §3.7, §3.10, §4 |

Esquisse de l'ajout au §4 (point 2) :

```rust
impl World {
    /// A new version of the world's own settings, at the boundary (step 1c, no node running).
    pub fn apply_rules(&mut self, rules: &EcsRules) -> Result<RulesApplied, EcsError>; // amendment 25 point 31 (b)
    /// The step period and backlog the track now runs at (its rate changed at the service lot).
    pub fn apply_step_facts(&mut self, step: NanoDuration, max_backlog_ticks: u32)
        -> Result<RulesApplied, EcsError>; // point 33 (a): the room of the log, grown at the boundary, may be refused
    /// The mode of authority received by the settings that waits for no graph to be bound: one
    /// field read, the status of the world never built (point 34 (c)).
    pub fn authority_check_waiting(&self) -> Option<AuthorityCheck>;
}
pub struct RulesApplied { pub now: RuleFields, pub next_step: RuleFields,
                          pub new_archetypes: RuleFields, pub at_reload: RuleFields,
                          pub at_graph_reload: RuleFields /* point 31 (c): the mode of authority that waits */ }
pub struct RuleFields(/* one bit per field of EcsRules */);
impl EcsRules { pub fn from_settings(values: &EcsSettings, facts: EcsFacts) -> Self; }
// EcsError gains: RulesOutOfRange { setting: &'static str, value: f64, min: f64, max: f64 } (ecs.rules_out_of_range; point 33 (b))
//                  WindowOutOfRange { setting: &'static str, value: BoundValue, min: BoundValue, max: BoundValue }, the same code: the window a
//                  reader of the log asks, out of the range of a request; it names the setting as point 33 (c) asks (point 34 (j))
```

Réglages ajoutés au §9 (`machine = none`, portée moteur, projet) :

| Réglage | Type | Défaut et origine | Bornes | Unité | Prise d'effet |
|---------|------|-------------------|--------|-------|---------------|
| `ecs.chunk.unread_l1d_bytes` | entier | 32 Kio (l'ancien `L1D_UNKNOWN_BYTES`, sa raison au §9) | 4 Kio à 1 Mio | octets | archétypes créés ensuite |
| `ecs.log.memory_fraction` | réel | 1/1 024 (règle de `ecs.log.max_bytes`) | 1/65 536 à 1/16 | part de la mémoire permise | immédiat |
| `ecs.log.derived_floor_bytes` | entier | 1 Mio | 1 Mio à 4 Gio (point 22 : les bornes de `ecs.log.max_bytes`) | octets | immédiat |
| `ecs.log.derived_cap_bytes` | entier | 256 Mio | 1 Mio à 4 Gio ; refusé sous le plancher (REG-6) | octets | immédiat |
| `ecs.log.retained_backlog_factor` | entier | 2 (règle `auto` de `ecs.log.retained_ticks`) | 1 à 16 | fois `frame.sim.max_backlog_ticks` | immédiat |
| `ecs.deferred.reference_depth` | entier, build | 16 (amendement 23 point 13, constante `Setting default`) | 1 à 32 (point 23) | niveaux | build (`T3DD_ECS_DEFERRED_REFERENCE_DEPTH`) |
| `reflect.pattern.program_capacity` | entier, build | 256 (amendement 5 point 6) ; lu par la dérivation seulement : il borne la compilation d'un motif, rien à l'exécution n'en dépend | 16 à 4 096 (accordé par l'amendement 31 point 46) | instructions | build (`T3DD_REFLECT_PATTERN_PROGRAM_CAPACITY`) ; amendement 31 point 36 : `interval_capacity`, `kept_on_stack` et `stack_room_bytes` sont retirés |

**Amendement 26 (2026-11-27, validé par DEC-233)** : ce que l'arrêt de l'auteur de `frame-L3` demande à ce design (`frame.md` amendement 12). Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | (arrêt de l'auteur de `frame-L3`, point 2) **la part du stockage implémente `WorldRead`** : `impl t3dd_command::WorldRead for StorageShare` (`with_resource` par les cellules de la part, emprunt partagé contrôlé, rendu à la fin de la fermeture ; `as_any` rend la part), à côté de l'implémentation de `World` (`src/resource/access.rs`). `StorageReadView` n'est plus écrite : pendant le nœud 2 de la frontière rien n'écrit (le nœud 1 le précède, les systèmes le suivent), une vue qui garderait ses emprunts n'a rien à protéger et demanderait un rangement de gardes. `ecs-L8` écrit sur la part les lectures que ses commandes appellent (`entity.get`, `component.get`, `world.*` en lecture), par `as_any` vers `World` ou vers `StorageShare`. Lot : `ecs-L8a` (neuf), avant `frame-L3b` ; il ne dépend que d'`ecs-L6a` (fusionné) **Précision (relecture complète d'`ecs-L8a`, 2026-11-27)** : la méthode propre `StorageShare::with_resource`, de même signature et que personne n'appelle, part : une ressource se lit par `WorldRead`, écrit une seule fois (exception de fichier : `src/resource/mod.rs`, ce seul retrait) ; un test tient qu'une lecture par la part qui tombe sur une écriture en cours répond « non » sans attendre. | §3.16, §4, §14 |
| 2 | (arrêt de l'auteur de `frame-L3`, point 7) **l'ensemble que lit `written_in` est celui des nœuds qui peuvent écrire, pas celui des nœuds lancés** : le compilateur du graphe le fait une fois, à l'assemblage ; le résultat est le même (une version de type ne monte que sur une vraie écriture), et aucun nœud n'écrit d'état partagé pendant le pas. « Rempli des nœuds lancés » se lit ainsi | §3.9, §4 |
| 3 | (précise l'amendement 25 point 34 (c)) le mode d'autorité en attente se lit par `World::authority_check_waiting(&self) -> Option<AuthorityCheck>`, un champ, sans construire l'état du monde ; `world.status` le montre par cette même fonction. Écrit par `levee-ecs-b` avant sa fusion | §4 |

**Amendement 27 (2026-11-27, validé par DEC-233)** : ce que l'arrêt de l'auteur d'`ecs-L7` sur dix points et la conformité courte de son lot ont fait trancher (étude de l'architecte du 2026-11-27, relue par l'agent qui conduit). Le plus lourd : **la propagation du placement tourne sur tous les cœurs**, profondeur par profondeur, sur des blocs d'une seule profondeur ; la forme (en série, ou par profondeurs) reste choisie à chaque pas sur des coûts mesurés au démarrage sur la machine. Les coûts cités sont des estimations de lecture : `bench/ecs-hierarchie` (`ecs-L9`) les tranchera. Découpage : **`ecs-L7`** reprend sur ses fichiers (points 1, 3, 4, 5, 9, 13, 19, et sa part des points 6, 7, 11, 15), la forme par profondeurs jouée en une tâche tant que les passes n'existent pas ; **`ecs-L7b`** (neuf, après la fusion de `levee-ecs-b`, avant `ecs-L6c`) écrit les points d'accroche dans le monde (points 2, 6, 7, 8, 11, 12, 15) ; **`ecs-L7c`** (neuf, en dernier) allume les passes, tient les places par la liste des déplacements et écrit la page du manuel (points 12, 14). Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | (point d'arrêt 1 d'`ecs-L7` ; **corrige** le §3.12, « en parallèle : les arbres sales sont des segments indépendants… », et le §3.9, ligne de la propagation dans la table des nœuds du socle) **la propagation se partage par profondeurs, sur des blocs d'une seule profondeur.** Deux tâches qui écrivent des arbres différents se refusent un bloc (forme B : aucune attente), et un bloc qui mêle deux profondeurs serait écrit et lu à la fois. Donc : (a) la profondeur est la clé de groupe d'un composant du socle, `HierarchyDepth(u16)`, `derived`, `group_key` (§3.19, qui la prévoyait sous condition de banc : elle devient la condition de l'écriture sans conflit ; `prep-ecs-groupes` mesure toujours son coût) ; le champ `depth` sort de `HierarchyLinks` ; un changement de profondeur change le groupe ; (b) `spatial.propagate` est compilé en `ecs.spatial.depth_passes` passes (attribut `passes`, point 2) : la passe 0 rend les blocs changés des entités seules, puis soit un bloc pour la forme en série (point 3), soit les blocs du groupe 0 ; la passe d (1 ≤ d ≤ P − 2) les blocs du groupe d ; la dernière passe, une tâche qui fait les profondeurs restantes l'une après l'autre ; une passe sans travail a un plan nul ; (c) une passe écrit les blocs de sa profondeur et lit le parent dans ceux de la profondeur d − 1, finis : aucun bloc n'est pris par deux tâches en conflit ; (d) une ligne est recalculée si sa ligne de `Placement` ou de `HierarchyLinks`, ou la ligne `GlobalPlacement` de son parent, a bougé depuis la dernière propagation, toutes formes confondues ; le parent se trouve par `ParentLink` (même bloc) et une lecture de la table des entités, son bloc gardé tant que la ligne suivante y a son parent ; (e) la décision du pas (forme, version de comparaison, nœuds sales) vit dans un état de travail de la `HierarchyTable` (`AtomicRefCell`), écrit au plan de la passe 0, lu par les suivantes ; ni empreinte, ni photo ; (f) au bit près quel que soit le nombre de cœurs et la forme : chaque ligne passe par la même composition, et une ligne non recalculée a des entrées inchangées. Tests : `propagation_same_on_any_count_of_workers` (1, 2, 3, 8 et 64 participants, forme par profondeurs forcée, un grand arbre unique et une foule), `propagation_forms_agree` (y compris après rattachements, détachements et destructions par le rédacteur différé), `depth_rows_share_no_chunk`, `a_parent_unchanged_wakes_no_child`, `a_tree_deeper_than_the_passes_is_exact`, `propagation_allocates_nothing` (les trois sortes de travail, plan compris, nœud lié comme `system_node_allocates_nothing`) | §3.9, §3.12, §3.19, §4, §12, §14 |
| 2 | (point 1, suite ; demande à `frame.md`) **un système hors famille peut être compilé en n passes** : `#[system(passes = "<clé de réglage>")]`, champ `SystemDecl::passes: Option<&'static str>` ; le gabarit le compile comme un sous-pas (un nœud par passe, `SystemSetup::pass`, rangs passe par passe, arête de k à k + 1, amendement 24 point 4), sans durée divisée, sans budget, sans quota ; n est lu à la compilation du graphe, et le changer recompile le graphe. Refus : `passes` sur un système `exclusive` ou membre d'une famille (`ecs.passes_refused`). Lots : `ecs-L7b` (attribut, champ, refus) ; `frame-L3b` (`frame.md` amendement 12 point 71) | §3.9, §4 ; `frame.md` §3.16 point 9 |
| 3 | (point 1, suite ; **corrige l'écart** entre le §3.12, « les racines dont un nœud a une ligne marquée, puis leurs segments », et le §10, ligne « propagation des seuls sous-arbres modifiés ») **la forme en série calcule les seuls sous-arbres touchés.** `TreeNode` gagne `end` (le rang qui suit son sous-arbre) ; le plan pose un bit par nœud dont la ligne de `Placement` ou de `HierarchyLinks` a bougé (trouvé par `(tree, rank)` de sa ligne `HierarchyLinks`, sans table de hachage) ; la tâche calcule `[i, end_i)` pour chaque bit, le parent de i lu une fois dans la colonne, et saute les sous-arbres déjà faits. Tests : `a_moved_leaf_computes_its_subtree_only` (arbre de 10, une feuille : 1 calculée, 1 écrite), `nested_dirty_subtrees_computed_once` | §3.12, §10 |
| 4 | (point 1, suite) **le choix de forme compte le parallélisme et la profondeur.** Par profondeurs si `n × c_niveaux / W + passes × c_réveil < ecs.spatial.level_pass_margin × d × c_sales`, en série sinon et tant que les coûts ne sont pas donnés ; `W` (workers de frame) et `c_réveil` (le réveil étalonné de `ordonnanceur.md` §3.9) sont donnés au monde avec `c_sales` et `c_niveaux` (`PropagationCosts` gagne `workers` et `wake_ns`) ; `n` et le nombre de passes utiles se lisent dans la table, qui tient le compte de nœuds par profondeur ; le plan arrête de marquer dès que la forme en série ne peut plus gagner. Chaque ligne est visitée une fois par la forme par profondeurs (groupes), donc son coût par nœud ne dépend pas de la profondeur. Test : `the_form_follows_the_calibrated_costs` (coûts donnés, trois cas dont « beaucoup de cœurs, peu de nœuds sales »), `the_plan_stops_marking_past_the_threshold` (un compte de lignes lues, pas une durée) | §3.12, §4 |
| 5 | (point 1, suite ; **conformité courte, écarts 2, 3 et 6**) **la table est rangée par blocs, et rien par nœud ne passe par une table de hachage.** Un bloc tient des segments entiers ; un arbre plus grand qu'un bloc a son bloc ; la table grandit d'un bloc ; un bloc se tasse quand ses nœuds morts dépassent ses vivants (`Fixed (structure)`, coût amorti) ; nœuds par bloc : `ecs.chunk.target_bytes` / taille d'un `TreeNode`. `HierarchyLinks` gagne `tree` et `rank` (32 octets), ses champs deviennent privés avec des lecteurs. La mémoire de travail (nœuds sales, table du segment, liste des blocs du plan) est réservée par le gardien quand la table grandit. Tests : `the_table_grows_by_blocks`, `hierarchy_links_size_is_32` (assertion constante, et 56, 64, 8 pour les trois autres) | §3.12, §6 |
| 6 | (point d'arrêt 2 ; précise le §3.2 et le §14) **le placement est inscrit dans tout monde, comme `identity`** : `TypeRegistry::new` déclare `SPATIAL_TYPES` et `SPATIAL_RESOURCES` après les types du socle ; `World::with_reserved_id` place la table et inscrit le gardien quand ses types tiennent le module (une construction de types à la main sans lui n'a ni table ni propagation, qui refuse alors d'être construite, `UnknownType`). Le gardien sort en O(1) d'une application quand la table est vide et que `ParentLink` n'a aucune ligne. Les clés de tous les mondes changent une fois (locales au processus, sans effet enregistré). Tests : `every_world_keeps_its_hierarchy`, `a_world_without_parents_pays_nothing_at_application` (compte de recherches à zéro sur 10⁴ créations). Lots : `ecs-L7b` (`registry/frozen.rs`, `entity/world.rs`, après `levee-ecs-b`) ; `ecs-L7` (la sortie rapide, dans `keeper.rs`) | §3.2, §14 |
| 7 | (point d'arrêt 3) **`TrackedMut<T>` bascule le commutateur de sa ligne** pour un type `toggle` : `set_toggle(on)`, qui marque la ligne comme le §3.5 (seulement si l'état change) ; rien de plus n'est porté pour un type sans commutateur (choix à la compilation). `TrackedMut<'_, Placement>::mark_jump()` s'écrit dans `spatial`. **La naissance n'allume pas le bit de saut** : l'apparition est un drapeau de la publication (`frame.md` §3.9). L'effacement par la publication coûte au pas suivant un recalcul du seul sous-arbre de l'entité, sans écriture. Tests : `a_system_marks_a_jump` (un système de `simulate`, la publication le lit), `a_birth_is_no_jump`, `toggle_through_tracked_mut_marks_once`. **Précision (2026-11-27, arrêt de l'auteur d'`ecs-L7` à sa reprise)** : le stockage allume le commutateur d'une ligne à sa naissance pour tout type à commutateur ; une déclaration peut maintenant demander **le commutateur éteint à la naissance** (une option de la déclaration du composant et de son attribut, lue une fois à la création de la colonne, jamais à chaque naissance : une naissance ne paie rien de plus), et `Placement` la demande : allumé = « a sauté », comme le §3.12 l'écrit, si bien qu'un parcours des seules lignes allumées trouve les rares entités qui ont sauté et saute les blocs tout éteints. D'ici là, `ecs-L7` tient le sens inverse dans ses trois fonctions (allumé = pas de saut), sans rien changer à ce que voit un appelant de `mark_jump_now`, `clear_jump_now` et `jumped` ; `ecs-L7c` remet le sens du design. Lots : `ecs-L7b` (`query/write.rs`, `query/fetch.rs` ; l'option : `registry/decl.rs`, `crates/t3dd_ecs_macros/**`, `storage/column.rs` la seule valeur de naissance du commutateur) ; `ecs-L7` (`mark_jump`, naissance) ; `ecs-L7c` (le sens remis, `Placement` déclaré éteint à la naissance) | §3.5, §3.12, §4 |
| 8 | (point d'arrêt 4 ; précise l'amendement 25 points 1, 2 et 26 (a)) **`apply_delta` applique aussi `ecs.spatial`** : quand une version de réglages change cet ensemble, il appelle `World::apply_spatial_rules` après avoir écrit la copie ; la création du monde les applique une fois. Prise d'effet : au pas qui suit l'étape 1c (immédiat). Test : `spatial_rules_follow_a_settings_version` (la marge changée par une version publiée change la forme au pas suivant). Lot : `ecs-L7b` (`src/resource/settings.rs`, cet appel seulement, après `levee-ecs-b`) | §9 |
| 9 | (point d'arrêt 5 ; **conformité, majeur 1 et mineur 8**) **la mesure au démarrage** : l'arbre d'essai en un seul lot de création (coût linéaire) ; chaque passe chronométrée déplace la racine, si bien que toutes les lignes s'écrivent ; elle rend `c_sales` et `c_niveaux` par nœud ; sa forme vient de `ecs.spatial.calibration_nodes`, `calibration_children`, `calibration_rounds` (table ci-dessous), et `ecs.spatial.depth_passes` règle le nombre de passes (point 1). Une fois par processus et à chaque `task.topology.changed`, posée par `core-L7b` sur les workers de frame ; donnée aux mondes par `frame-L3b` (S2, puis au lot de service quand elle change ; `frame.md` amendement 12 point 71), avec `W` et le réveil étalonné de l'ordonnanceur. Tests : `the_calibration_is_linear_in_its_nodes` (un compte d'applications du gardien : 1), `the_calibration_times_rows_written` (`Ran.nodes` et `Ran.written` de chaque passe égaux au nombre de nœuds), `calibration_settings_shape_the_tree`. Lots : `ecs-L7` ; `core-L7b` (la tâche, `core.md` amendement 25 point 15) ; `frame-L3b` (la remise) | §3.12, §9 |
| 10 | (point d'arrêt 6 ; texte seul) au §3.12, « `WorldPosition::offset_linear` de `t3dd_math` » devient « `WorldAffine::transform_point` de `t3dd_math` » ; au §14, ligne L7, la dépendance `core-L2` cite `Mat3` et `WorldAffine::transform_point`. Aucun code ne change | §3.12, §14 |
| 11 | (point d'arrêt 7 ; **conformité** : le retour en arrière) **un type déclaré `replace_recorded` ne change que par une application** : (a) attribut `#[component(replace_recorded)]`, champ de la déclaration ; `ParentLink` le porte ; (b) un remplacement de sa valeur (insertion différée ou immédiate sur une ligne qui l'a déjà, écriture par la réflexion) écrit l'enregistrement `Replace` (sorte neuve de `StructureKind`, même format de 16 octets), seulement si la valeur change ; (c) une requête, `get_mut` ou `TrackedMut` qui l'écrit est refusée à la construction du système (`ecs.write_in_place_refused`, avec le type et le chemin à prendre) ; son champ est `read_only` pour la réflexion ; (d) un retour en arrière (L10) qui remet une ligne d'un tel type écrit `Replace` pour elle, à l'application du retour ; (e) le gardien lit `Replace` sur `ParentLink` comme un rattachement. Les autres types ne paient qu'un test de drapeau au remplacement. Le compteur `links_written_in_place` disparaît (plus rien à compter). Tests : `parent_replaced_by_the_writer_moves_the_subtree`, `parent_replaced_now_moves_the_subtree`, `a_query_writing_parent_link_is_refused`, `component_set_refuses_parent`, et à L10 `rollback_restores_the_hierarchy_table`. Lots : `ecs-L7b` (déclaration, dérivation, enregistrement, refus) ; `ecs-L7` (le gardien, la déclaration de `ParentLink`, le compteur retiré) ; `ecs-L10` (d) | §3.6, §3.8, §3.12, §3.17.2, §4 |
| 12 | (point d'arrêt 8 ; précise le §3.12 et le §14) **les places de la table suivent les déplacements** : un observateur de structure peut demander, à son inscription, la liste des entités qui ont changé de place pendant l'application (déplacement d'archétype, échange au retrait, changement de groupe) ; le nœud « entités et journal » et les changements immédiats la remplissent, dans une liste réservée, seulement si un observateur l'a demandée (sinon rien) ; elle arrive avec les enregistrements. Le gardien met à jour l'archétype et la ligne des seuls nœuds de la liste. Le contrôle de place à la lecture disparaît alors de la propagation. Tests : `a_swapped_row_keeps_its_place_in_the_table` (une autre ligne de l'archétype détruite, puis un composant ajouté au nœud : la table suit, la propagation ne repasse pas par la table des entités : un compte), `no_observer_asks_no_moves` (aucune entrée écrite). Lots : `ecs-L7b` (`entity/observer.rs`, `entity/world.rs`, `deferred/nodes.rs` : la liste) ; `ecs-L7c` (le gardien la lit, le contrôle retiré) | §3.12, §14 |
| 13 | (point d'arrêt 9) `lib.rs` déclare `extern crate self as t3dd_ecs;` sans condition, pour que les systèmes du socle s'écrivent par `#[system]` dans la crate ; sans effet à l'exécution. Lot : `ecs-L7` (fait) | §14 |
| 14 | (point d'arrêt 10) la page `docs/manual/placement.md` est à `ecs-L7c` (fichier neuf) ; `ecs-L8` y renvoie | §14 |
| 15 | (conformité courte, question 1) **un type compagnon** : `#[component(companion = U)]` ; quand une entité reçoit `T` sans `U`, l'application ajoute `U` (sa valeur par défaut) dans le même passage d'archétype, par l'arête gardée ; `Placement` a pour compagnon `GlobalPlacement`. Aucun coût par pas. Tests : `a_placed_birth_gets_its_global_placement`, `companion_costs_no_second_move`. Lots : `ecs-L7b` ; `ecs-L7` (la déclaration) | §3.5, §3.8, §3.12, §4 |
| 16 | (conformité courte, question 2 ; **corrige** le §3.12, « se compte (`ecs.spatial.sheared_rows`, dans `world.status`) ») les lignes cisaillées publiées sont comptées par la publication, dans son état (`frame-L4`) ; `world.status` ne porte pas ce compte. `frame.md` amendement 12 point 72 | §3.12, §9 |
| 17 | (texte seul) l'amendement 24 point 34 dit « l'index de cases de P6 (§3.19) » au lieu de « l'index spatial d'`ecs-L7` » | amendement 24 |
| 18 | les changements qu'un observateur de structure fait pendant une application ne portent que sur des types dérivés ; un retour en arrière ne les défait pas : il fait refaire ce qui en dépend par ses enregistrements `Replace` (point 11) | §3.17.2, §14 |
| 19 | (« à savoir aussi » de l'étude ; précise le §3.12, « l'ordre des enfants est celui de leur rattachement, et se change par commande ») **un enfant se rattache à une place parmi ses frères** : `World::set_parent_now(entity, parent, place)`, `place` valant premier, dernier, avant ou après un frère ; le gardien range le sous-arbre de l'enfant à cette place dans le segment de son arbre ; la commande `entity.set_parent` d'`ecs-L8` passe par elle. Une clé d'ordre gardée dans `ParentLink` (pour qu'un arbre refait par un retour en arrière ait le même ordre sur toutes les machines) **n'est pas retenue ici** : elle doublerait la taille du lien pour le seul retour en arrière ; `ecs-L10` tranche, avec `scene.md` (le document tient déjà sa clé d'ordre par enfant). Test : `a_child_set_at_a_place_among_its_siblings`. Lots : `ecs-L7` (la fonction, le gardien) ; `ecs-L8` (la commande) ; `ecs-L10` (l'ordre après un retour en arrière) | §3.12, §4 |
| 20 | (conformité courte de la reprise d'`ecs-L7`, 2026-11-27 ; précise les points 1, 4 et 5) (a) **Les entrées d'une ligne comptent aussi son lien de parent** : une ligne est recalculée si sa ligne de `Placement`, de `HierarchyLinks` **ou de `ParentLink`** a bougé, ou si le `GlobalPlacement` de son parent a bougé (un enfant rattaché ailleurs peut garder des liens identiques bit pour bit) ; un arbre reconstruit n'est plus recalculé en entier, et la forme par profondeurs ne relit plus l'arbre de chaque ligne. (b) **La version de comparaison n'avance que pour un passage fini** : un pas abandonné après le plan de la propagation, ou dont une tâche de la propagation n'a pas fini, ne fait perdre aucune ligne : le passage suivant compare encore à la version d'avant (un compte de blocs finis, une addition par tâche). (c) **Le choix de forme compte les cœurs qui tournent vraiment** : tant que le système n'est pas compilé en passes, la forme par profondeurs se compte sur un seul cœur et sans réveil ; `ecs-L7c`, qui allume les passes, rend à la règle son `W`. (d) **Le plan s'écrit par passe dès `ecs-L7`** : le rang de la passe est connu du plan ; seule la passe 0 décide et avance la version ; le plan de la passe k rend les blocs du groupe de profondeur k ; avec une seule passe compilée, la passe 0 garde un seul bloc pour tout : `ecs-L7c` n'a plus qu'à déclarer `passes`. (e) **La forme en série n'emprunte qu'en changeant vraiment de bloc** : la liste des archétypes est empruntée une fois par tâche, un bloc reste tenu par profondeur, et une tâche n'emprunte que ce qu'elle lit. (f) **Toute la mémoire de travail du plan est réservée par le gardien**, les listes de blocs d'entités seules et d'archétypes comprises : un monde qui grandit entre deux pas n'alloue pas au plan. (g) La sortie rapide du gardien se décide sur le nombre de lignes de `ParentLink` (zéro), pas sur « aucun archétype n'en a jamais tenu ». Tests : `a_child_moved_under_another_parent_is_recomputed`, `an_abandoned_step_loses_no_row`, `the_plans_of_the_passes_share_one_decision`, `a_growing_world_allocates_nothing_at_the_plan`. Lot : `ecs-L7` ; `ecs-L7c` pour le `W` rendu à la règle, `set_parent_now` en une seule application (par `Replace`) et le test d'allocation sur le nœud lié ; `ecs-L7b` pour une insertion immédiate de plusieurs types en un seul déplacement (liens et profondeur ensemble) | §3.12, §6 |
| 21 | (quatrième tour de relecture complète de `levee-ecs-b`, 2026-11-27 : un défaut de performance plus ancien que ce lot, sur le chemin que `ecs-L7b` reprend) **un déplacement d'entité ne reprend pas ce que son appelant tient** : `move_entity` relit l'archétype de départ et reprend ses colonnes, que ses appelants (`place_dense`, `remove_dense`) viennent de prendre ; quand seul le groupe change, les mêmes colonnes sont prises trois fois, chacune par une recherche. `move_entity` tient pour acquis que l'appelant tient les colonnes de départ (sa doc le dit), et ne prend celles d'arrivée que si l'archétype change. Ce que paie un déplacement se dit avant et après. De même à la création d'une entité qui porte une clé de groupe (`StageValues::stage`) : la fonction de groupe se prend de la déclaration tenue, **si** le registre garantit que la déclaration du paquet est la sienne ; sinon le lot dit pourquoi elle reste relue (dernier regard de conformité de `levee-ecs-b`). Test : `a_move_takes_its_columns_once` (un compte des prises de colonnes sur un changement de groupe, un ajout et un retrait). Lot : `ecs-L7b` | §3.4, §6 |
| 22 | (arrêt de l'auteur d'`ecs-L7b` sur des fichiers hors de sa ligne, 2026-11-27 ; précise les points 2, 7, 11, 15 et 21) (a) **Le commutateur éteint à la naissance et `set_toggle`** (point 7) : la colonne garde ce que sa déclaration dit de la naissance, lu une fois à sa création (une naissance ne paie rien de plus) ; `TrackedMut` et l'écriture d'un bloc tiennent les marques **et** les commutateurs du bloc, sans rien porter de plus ; `set_toggle(on)` ne marque la ligne que si le bit change, et il est refusé **à la compilation** pour un type sans commutateur. (b) **`passes`** (point 2) : le refus d'une déclaration qui ne tient pas (un système exclusif, un membre d'une famille, une clé mal formée) se fait à la compilation de l'attribut ou à la construction du système, par le code neuf `ecs.passes_refused` ; « le réglage n'existe pas ou n'est pas un entier borné » ne se sait qu'avec l'index des réglages : une fonction de `t3dd_ecs` le juge, avec le même code, et c'est celui qui compile le graphe du pas qui l'appelle (`frame-L3b`, `frame.md` point 71) : `SystemDecl::passes_setting(&self, index: &t3dd_settings::DeclIndex) -> Result<Option<t3dd_settings::SettingKey>, EcsError>` (`None` sans passes, la clé du réglage sinon). (c) **Écrire sur place un type `replace_recorded`** (point 11 (c)) est refusé **à la compilation** là où le type est connu (une requête, `get_mut`, `TrackedMut`) : aucun coût à l'exécution ; un accès qui ne connaît le type qu'à l'exécution (une déclaration de système écrite à la main, une écriture par clé) est refusé par le code neuf `ecs.write_in_place_refused`, qui dit le type et le chemin à prendre (le rédacteur différé, une insertion immédiate, ou `set_parent` pour un parent) ; le refus à l'exécution ne s'écrit que là où celui de la compilation ne passe pas. **Constaté à l'écriture (2026-11-27)** : aucun chemin ne le demande (tout ce qui écrit sur place connaît le type : une requête, `get_mut`, `TrackedMut`, l'écriture brute d'un bloc), donc le code `ecs.write_in_place_refused` n'est pas écrit (pas de garde morte) ; l'écriture d'une référence par clé passe par une application et écrit `Replace`. (d) **Le type compagnon dans un lot de création** (point 15) : un lot de création ajoute le compagnon comme une création seule le fait, et `World::reserve_rows` réserve l'archétype avec lui ; le choix se fait une fois par lot, jamais par ligne, et un lot dont aucun type n'a de compagnon ne paie rien de plus ; sans cela une scène chargée par un lot n'aurait pas sa place dans le monde. (e) **Un changement de groupe ne prend ses colonnes qu'une fois** (point 21, suite) : la réserve de la ligne d'arrivée et le déplacement ne reprennent pas chacun les colonnes que l'appelant tient. (f) **Après la conformité courte (2026-11-27)** : `TrackedMut::toggle()` lit le bit du commutateur (sans coût) ; le registre refuse au gel deux déclarations différentes d'un même type ; **précisé après les retouches (2026-11-27)** : la recherche d'un type rend d'un coup sa clé et sa déclaration du registre, et une création lit celle-là, jamais celle de son paquet : un paquet écrit à la main ne peut pas en glisser une autre, et une naissance ne paie qu'une recherche par type (une lecture de moins qu'avant le lot) ; un type gardé hors de l'archétype qui déclare un compagnon est refusé à la création du monde ; une référence écrite par clé n'écrit `Replace` que si elle change (point 11 (b)). (g) **Premier tour de relecture complète (2026-11-27)** : la liste des déplacements (point 12) peut nommer une entité plus d'une fois, et une entité morte à la fin de l'application : celui qui la lit prend la place finale et saute les morts (la dédoublonner coûterait à chaque déplacement, pour un cas rare) ; plusieurs composants donnés en un déplacement gardent le commutateur et les marques des types que l'entité tenait déjà ; les octets d'un lot de création comptent ses compagnons ; un type `replace_recorded` se reconnaît par un ensemble de bits rangé par clé, bâti une fois à la création du monde (rien de plus par étape du plan pour un type qui ne demande rien) ; une destruction, comme un déplacement, ne prend ses colonnes qu'une fois ; le refus au gel de deux déclarations d'un même type nomme les deux noms et leurs modules ; une référence écrite par clé dans un type `replace_recorded` ne parcourt le chemin du champ qu'une fois (l'écriture rend l'ancienne valeur). Tests : ceux de la ligne du plan ; `a_batch_birth_gets_its_companion`, `a_group_change_takes_its_columns_once`. Lot : `ecs-L7b`, exceptions `src/storage/mod.rs` et `src/storage/column.rs` ((a) et (e)), `src/registry/error.rs` (les deux codes), `src/query/access.rs` (le refus à la compilation), `src/deferred/batch.rs` ((d)), `tests/l6b_world/support.rs` (la seule ligne du champ neuf, dans chacune de ses deux déclarations écrites à la main) | §3.4, §3.5, §3.7, §3.12, §4 |

Réglages ajoutés au §9 (`ecs.spatial.*`, point 9) :

| Réglage | Type | Défaut, et d'où il vient | Machine | Bornes | Unité | Portée | Prise d'effet |
|---|---|---|---|---|---|---|---|
| `ecs.spatial.calibration_nodes` | entier | 4 096 ; `reasoning:` « quelques milliers de nœuds » du §3.12 ; à 4 enfants par parent, il remplit les profondeurs 0 à 6, celles des charges de `bench/ecs-hierarchie` ; `to_measure: bench/ecs-hierarchie` (le choix étalonné n'est battu par aucune forme au-delà du bruit) | `none` : une taille d'essai, pas une valeur de la machine | 64 à 262 144 | nœuds | moteur | à la mesure suivante |
| `ecs.spatial.calibration_children` | entier | 4 ; `reasoning:` la profondeur de l'arbre d'essai (log₄ 4 096 = 6) couvre celles du banc | `none` | 1 à 256 | enfants par parent | moteur | à la mesure suivante |
| `ecs.spatial.calibration_rounds` | entier | 3 ; `reasoning:` la plus rapide de trois passes écarte une préemption, pour trois fois le coût d'une passe | `none` | 1 à 64 | passes | moteur | à la mesure suivante |
| `ecs.spatial.calibration_tick_reads` (amendement 31 point 13 (e)) | entier | 3 ; `reasoning:` le plus petit de trois écarts de l'horloge écarte une pause du fil | `none` | 2 à 64 | écarts | moteur | à la mesure suivante |
| `ecs.spatial.depth_passes` | entier | 8 ; `reasoning:` les charges du banc vont jusqu'à la profondeur 6 : 8 passes les font toutes en parallèle, avec une de marge ; plus profond reste juste (la dernière passe, en série) ; une passe sans travail coûte un plan ; `to_measure: bench/ecs-hierarchie` (un monde plus profond que les passes) | `none` : une forme du graphe | 2 à 64 | passes (nœuds du graphe) | moteur, projet | `reload(resource("step_graph"), reason = "the passes are nodes of the compiled step graph")` |

**Amendement 28 (2026-11-27, validé par DEC-233)** : ce que le premier tour de relecture complète de `frame-L3` demande à ce design (`frame.md` amendement 13). Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | (`frame.md` amendement 13 point 73) **une fenêtre de rangs pour la première requête d'un nœud** : un paramètre peut, à son plan, restreindre la première requête du nœud à `len` lignes à partir du rang `start` dans l'ordre de la requête (archétypes, puis groupes, puis lignes ; le même pour toute taille de bloc), `start` réduit modulo les lignes de la requête, un seul tour. Le nœud l'applique après les plans de tous ses paramètres : il ne planifie que les blocs touchés, et chaque tâche reçoit sa plage de blocs avec les lignes coupées du premier et du dernier. Coût par nœud et par pas : une recherche proportionnelle aux archétypes de la requête et aux blocs de l'archétype de départ ; rien par entité, et les lignes hors de la fenêtre ne sont plus visitées. Les signatures se fixent par amendement au départ du lot. Test `narrowed_rows_same_any_chunk_size_and_cut` (deux tailles de bloc, 1 et 4 participants, mêmes lignes). Lot : `ecs-L12` (neuf) | §3.7, §3.9 |
| 2 | (`frame.md` amendement 13 point 80) **lire et écrire une ressource par sa clé** : `World::resource_at::<T>(key)`, `World::resource_mut_at::<T>(key)` et `StorageShare::resource_read_at::<T>(key)` prennent la `ResourceKey` trouvée une fois (`FrozenResources::key_of`) ; elles vérifient la place, le type, la graine et le drapeau « à chaque pas » sans aucune recherche par hachage ; une clé d'un autre type est refusée comme une ressource d'un autre type l'est aujourd'hui. Elles rendent les mêmes gardes, notent les mêmes versions et font les mêmes refus que les fonctions par type, qui restent et passent par elles (le corps écrit une fois). Test `resource_by_key_matches_by_type` (mêmes valeurs, mêmes refus, mêmes versions notées). **Précision (second tour de relecture d'`ecs-L8a`, 2026-11-27)** : s'y ajoute `StorageShare::resource_write_at::<T>(key, version)`, par laquelle `resource_write` passe ; **les paramètres de ressource d'un système lisent et écrivent par la clé trouvée à leur plan** (`ResourceRead<T>`, `ResourceWrite<T>` : la clé était trouvée une fois, puis ignorée, et chaque tâche de chaque nœud refaisait une recherche par hachage à chaque pas) ; l'ordre des refus par clé est dit dans la doc (occupé avant un autre type ; une clé hors de la table est refusée comme un type inconnu, sans panique) ; `resources_written_in` lit `settings_changed_at()` (point 3), la lecture écrite une fois. Tests `resource_by_key_matches_by_type` (avec une clé hors de la table), `system_resource_parameters_read_by_key` (aucune allocation, mêmes valeurs et mêmes versions notées qu'avant). Lot : `ecs-L8a`, exceptions `src/resource/mod.rs` (ces fonctions) et `src/stage/need.rs` (les deux seules lectures des paramètres de ressource) | §3.10, §4 |
| 3 | (`frame.md` amendement 13 point 76) **la version des réglages du monde se lit** : `World::settings_changed_at() -> WorldVersion` rend la plus haute version à laquelle une copie de réglages du monde a changé (une version appliquée, ou des copies posées) : la valeur que `written_in` lit déjà, une seule lecture atomique. Le nœud 1 d'un pas la compare une fois par pas pour savoir s'il doit relire les copies qu'il suit. Test `settings_changed_at_follows_applied_and_installed_copies`. Lot : `ecs-L8a`, exception `src/resource/settings.rs` (cette fonction) | §3.10, §4 |

**Amendement 29 (2026-11-27, validé par DEC-233)** : ce que le premier tour de relecture complète d'`ecs-L7`, en quatre zones, a fait trancher (étude de l'architecte du 2026-11-27, relue par l'agent qui conduit). Le plus lourd : **la table de hiérarchie change de forme** (point 1). Telle qu'écrite, toute application qui touchait un nœud refaisait son arbre entier : sous une racine commune de 100 000 objets, chaque objet créé ou détruit refaisait les 100 000 nœuds (de l'ordre de 20 à 40 ms, estimation), et le pas suivant en recalculait la moitié. La table tient désormais l'ordre de parcours de toute la forêt dans des pages, avec un numéro de nœud stable : une feuille ajoutée, retirée ou rattachée ne déplace qu'une page au plus, et rien n'est recalculé hors du sous-arbre touché ; la propagation de chaque pas garde son coût. Voies écartées : un tableau à trous renuméroté par morceaux (des pics de coût d'un coup), un ordre tenu par profondeurs seulement (chaque pas paie l'éparpillement), un segment par sous-arbre touché (des fusions d'un coup). **La réécriture se fait dans `ecs-L7`, avant sa fusion** (DEC-080 : un défaut de performance relevé se corrige avant de livrer) : d'abord ce qui tient dans le lot tel qu'il est écrit (points 1 (f), 4, 6 (a) et (b), 7, 9, 13, 14), puis la table et le gardien refaits (points 1, 2, 3, 5, 6 (c), 8, 11), puis un tour de relecture complète sur le tout. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | (premier tour de relecture complète d'`ecs-L7`, zone B M4, F1, F6 ; **remplace** l'amendement 27 point 5 pour la forme de la table, et **corrige** le §3.12, « un rattachement ou un détachement reconstruit les segments des arbres touchés ») **la table tient l'ordre de parcours de toute la forêt dans des pages, et un changement de structure ne paie que ce qui bouge.** (a) **Pages** : la suite des nœuds de tous les arbres, parents avant enfants, chaque arbre d'un seul tenant, vit dans des pages de même place (`ecs.chunk.target_bytes` / taille d'une case, lu à la création de la table), rangées dans un ordre ; une page tient ses cases au début, sa place libre à la fin ; une case : `{ numéro de nœud, profondeur, entité, archétype, ligne }` (24 octets) ; le sous-arbre d'un nœud est la suite des cases qui le suivent tant que leur profondeur dépasse la sienne : ni rang ni fin écrits. (b) **Numéro de nœud** : stable du rattachement au départ de l'arbre (le plus petit numéro libre), écrit une fois dans `HierarchyLinks` (`node` remplace `tree` et `rank` ; 32 octets) ; la table tient par numéro la case, le parent et le dernier enfant ; un déplacement de case ne réécrit que la table, jamais une ligne du monde. (c) **Bits** : `rang de la page × place d'une page + position` ; l'ordre des bits est l'ordre de parcours ; les rangs des pages se refont une fois en fin d'application quand leur ordre a changé (4 octets par page). (d) **Coûts** : un nœud neuf prend la case qui suit celle de son parent (le premier dans la table, le dernier de ses frères dans `HierarchyLinks`), la fin de la page se décale ; une page pleine se coupe en deux moitiés (`Fixed (structure)` : deux moitiés de même place) ; une case retirée se ferme dans sa page ; une page sous `ecs.spatial.page_merge_fill` de sa place donne ses cases à une voisine qui a la place ; un sous-arbre qui change de parent est sorti et reposé après son nouveau parent (sa taille et les pages de ses deux bords) ; un arbre neuf va à la fin de l'ordre ; ni arbre entier parcouru, ni table de hachage parcourue. (e) **Gardien, par application** : les liens dans l'ordre des enregistrements (un nœud sans enfant ne ferme aucun cycle : O(1) ; sinon une remontée des parents de la table), puis chaque sous-arbre qui bouge placé une fois (sa suite gardée, les nœuds neufs insérés après leur parent, en un parcours linéaire du lot) ; la profondeur trop grande se refuse à ce moment (le plus haut nœud qui la passe est détaché, compté) ; il n'écrit que les nœuds touchés : `HierarchyLinks` du nœud, de ses frères d'avant et d'après (anciens et nouveaux) et de son ancien et de son nouveau parent quand leur premier enfant change, `HierarchyDepth` des seuls nœuds dont la profondeur change, `GlobalPlacement` d'un nœud neuf qui n'en a pas. (f) **Entrées d'une ligne** (**précise** le point 20 (a)) : `Placement`, `ParentLink`, **`HierarchyDepth`**, et le `GlobalPlacement` du parent ; `HierarchyLinks` n'en est plus une. (g) **Forme en série** : les pages dans l'ordre ; le parent d'une case est la dernière case vue à la profondeur au-dessus (une pile par profondeur, réservée à la profondeur la plus grande + 1, qui remplace la table du sous-arbre) ; le parent de la racine d'un sous-arbre sale se lit par la table. La forme par profondeurs ne change pas. **Au retour en arrière** : le numéro de nœud et l'ordre des pages ne viennent que de la suite des changements ; comment la table se refait ou se rend après un retour en arrière, et ce qui en entre dans les empreintes du contenu, se tranche à `ecs-L10`, avec l'ordre des enfants (amendement 27 point 19). `HierarchyStatus` gagne `slots_moved` (cases déplacées par le gardien) et `keeper_rows_written` (lignes du monde écrites par le gardien). Tests (des comptes, jamais une durée) : `a_leaf_added_under_a_wide_root_moves_one_page` (10⁵ enfants : cases déplacées ≤ place d'une page, lignes écrites ≤ 6 + celles de la feuille, 1 nœud calculé au pas suivant), `a_leaf_removed_under_a_wide_root_moves_one_page`, `a_moved_subtree_costs_its_size`, `a_chain_made_in_one_application_is_linear` (10⁴, enregistrements dans les deux ordres), `a_leaf_attached_mid_tree_recomputes_one_node`, `edits_rewrite_only_the_touched_links`, `pages_split_and_merge_agree_with_the_recursive_placement` (changements tirés d'une graine, deux formes, au bit près), `the_walk_order_is_the_same_on_two_runs`, `the_table_grows_by_pages` (remplace `the_table_grows_by_blocks`), `an_application_in_steady_state_allocates_nothing`. Lot : `ecs-L7` | §3.12, §4, §6, §9 (`world.status`), §12 ; amendement 27 points 5 et 20 |
| 2 | (zone B M2) **aucune recherche de place dans la table** : un arbre neuf (ou un sous-arbre devenu racine) va à la fin de l'ordre des pages, dans la dernière page si elle a la place, sinon dans une page prise à la réserve ou neuve ; un nœud neuf, dans la page de son parent (point 1 (d)). Test : `a_new_tree_looks_at_one_page` (des arbres de taille première avec la place d'une page : pages regardées par arbre ajouté ≤ 2, un compte). Lot : `ecs-L7` | §3.12 |
| 3 | (zone B M3) **la table se rend et se compte toute** : `HierarchyTable` déclare son rendu (`with_trim`) ; les listes de travail du gardien vivent dans la ressource ; à `World::trim`, portée des blocs, les pages vides au-delà de `ecs.spatial.spare_pages` ; portée des tampons (mémoire qui retourne au système), les listes du gardien à zéro, l'ensemble des nœuds sales à la place des pages vivantes, la pile des profondeurs et les blocs tenus à la profondeur la plus grande + 1, les tableaux par numéro au plus grand numéro vivant + 1 (le plus petit numéro libre est pris d'abord), les listes du plan à leur besoin ; jamais au point d'application ni dans un pas, sauf une page vidée qui retourne à la réserve ; tout est compté dans `ecs.hierarchy`. Réglage neuf ci-dessous. Tests : `trim_gives_back_the_empty_pages` (au-delà de la réserve), `the_hierarchy_account_counts_the_keeper_work`, `the_work_room_follows_the_depth_down` (le plus profond arbre parti, puis un rendu : la place de travail redescend). Lot : `ecs-L7` | §6, §9, §12 |
| 4 | (zone A G1, zone B M1, zone C T1 et S3) **un nœud sans `Placement` a la place neutre, partout** : dans un arbre, le placement global d'un nœud est toujours calculé, et un nœud sans `Placement` y compte pour `Placement::default()` par la même composition (une racine sans `Placement` est à l'origine du monde) ; le plan lit sur chaque archétype de nœuds, une fois, s'il a `Placement` et `ParentLink`, et le marquage ne lit les repères d'une colonne que si l'archétype l'a ; un nœud qui sort de tout arbre prend `of_root` de sa place, ou de la place neutre ; un `GlobalPlacement` retiré d'un nœud est redonné avec sa valeur calculée (le parent composé avec la place locale), un `HierarchyDepth` retiré est redonné ; une entité seule sans `Placement` n'est pas calculée ; la doc de `Placement` et de `GlobalPlacement` le dit (« écrit par la propagation et le gardien »). Rien de plus par ligne pour un nœud ordinaire. Tests : `a_parent_without_placement_is_the_origin_of_its_children` (deux pas, l'enfant déplacé au second, deux formes), `a_child_without_placement_takes_its_parent_place`, `a_node_without_placement_leaving_its_tree_goes_to_the_origin`, `a_node_born_without_global_placement_is_computed`, `a_removed_global_placement_comes_back_exact`. Lot : `ecs-L7` | §3.12, §4 |
| 5 | (zone A M1 ; **précise** l'amendement 27 point 4, « le plan arrête de marquer dès que la forme en série ne peut plus gagner ») **le nombre de nœuds à recalculer est l'union exacte des sous-arbres sales** : le marquage s'arrête quand le nombre de nœuds distincts marqués passe la limite (une borne basse) ; sinon, l'union se compte en parcourant les bits posés dans l'ordre, la fin de chaque sous-arbre lue dans la table (la profondeur des cases qui suivent), les sous-arbres imbriqués sautés, et le compte s'arrête dès qu'il passe la limite ; la forme se choisit sur ce compte. Le cas d'une feuille ne paie rien de plus. Tests : `nested_dirty_subtrees_counted_once` (un squelette dont tous les nœuds bougent, des coûts donnés où la série gagne : forme en série, `nodes_computed` = l'union), `the_plan_stops_on_distinct_marked_nodes`. Lot : `ecs-L7` | §3.12, §4 |
| 6 | (zone A F1, F2 ; zone B F3 ; **précise** l'amendement 27 point 20 (b)) **un échec ne perd rien et ne dit rien de faux** : (a) le plan de la passe 0 pose la décision (`pending`, le nombre de plans et de blocs) en **dernier**, une fois réussi ; une passe suivante compte son plan en dernier ; un plan qui échoue ne laisse aucune décision à promouvoir ; (b) une tâche qui échoue monte la version du type `GlobalPlacement` si elle a écrit, ajoute ses compteurs, puis rend l'erreur ; ses blocs ne comptent pas parmi les finis ; (c) le gardien met la table à jour d'abord, puis écrit le monde depuis une liste tenue dans la table ; une écriture qui échoue laisse le reste à l'application suivante, qui le reprend en premier ; tant que la liste n'est pas vide, la propagation ne planifie aucun arbre et n'avance pas sa version de comparaison ; le journal dit le nombre d'écritures remises (`spatial.hierarchy_writes_postponed`). Rien de plus sur le chemin sans erreur. Tests : `a_failed_plan_loses_no_row` (un plan forcé en échec au premier pas, puis un pas sans mouvement : tout exact), `a_failed_task_raises_the_type_version`, `keeper_writes_resume_after_a_failure` (une faute d'essai sur la n-ième écriture du gardien, sous `cfg(test)`). Lot : `ecs-L7` | §3.12, §9 (journal) |
| 7 | (zone B F4, F5 ; **précise** l'amendement 27 point 19) **un lien refusé ne change rien, et un parent détruit n'est pas un refus** : `World::set_parent_now` contrôle avant de toucher au lien (parent vivant, pas l'enfant, pas un de ses descendants, profondeur), et rend `EcsError::ParentRefused(ParentRefusal)` (exception `src/registry/error.rs`) (`NotLive`, `Itself`, `Descendant`, `TooDeep` ; code `ecs.parent_refused`) sans rien changer ; un frère nommé par la place qui n'est pas un enfant vivant du parent rend `NoSuchRow` ; une erreur du stockage entre ses deux applications est dite par sa doc (une seule application à `ecs-L7c`) ; au gardien, un lien vers un parent détruit dans la même application est un détachement : ni compté dans `links_refused`, ni dit au journal. Tests : `set_parent_to_a_descendant_is_refused_and_keeps_the_old_parent`, `set_parent_to_a_dead_parent_is_refused`, `set_parent_beside_a_dead_sibling_is_no_such_row`, `a_child_of_a_parent_destroyed_in_the_same_application_is_not_refused`. Lot : `ecs-L7` | §3.12, §4, §9 (codes) |
| 8 | (zone B F2, F7 ; **précise** l'amendement 27 points 6 et 20 (f), (g)) **le gardien sort en O(1), et n'écrit un nœud que pour ce qui change** : le stockage tient le nombre de blocs ouverts (une addition par bloc ouvert, lu en O(1) ; exceptions `src/storage/layout.rs` et `src/storage/mod.rs`, ce seul compte) ; le gardien ne refait la réserve des listes du plan que si ce nombre ou celui des archétypes a changé depuis son dernier passage ; il sort quand la table est vide et qu'aucun des archétypes qui ont tenu `ParentLink` n'a de ligne ; une écriture de nœud paie une recherche de place, les bits de l'archétype, une écriture sur place des liens s'ils changent, un changement de groupe si la profondeur change ; aucun contrôle de vie. Tests : `a_world_without_parents_pays_nothing_at_application` (zéro recherche d'entité et zéro parcours des archétypes sur 10⁴ créations dans des blocs déjà ouverts), `a_new_chunk_makes_the_plan_room_once`, `an_attachment_writes_only_the_touched_nodes`. Lot : `ecs-L7` | §3.12, §6 |
| 9 | (zone A F4, zone C F2 ; **précise** l'amendement 27 point 1 (d) et le §3.12, « la matrice convertie pour l'occasion ») **le parent se lit et s'élargit une fois par parent** : la forme par profondeurs garde le dernier parent (son handle, sa place, son bloc) tant que la ligne suivante a le même ; la composition prend le parent déjà élargi en `f64`, calculé une fois par parent (sur la pile des profondeurs en série, avec le dernier parent par profondeurs) ; même fonction, mêmes bits. Test : `siblings_read_their_parent_once` (un compte de lectures de la table des entités dans un bloc de frères), et `propagation_forms_agree` inchangé. Lot : `ecs-L7` | §3.12 |
| 10 | (zone A N1 ; §13, risques) le réemploi de la liste des blocs tenus par un `collect` en place n'est pas garanti par la bibliothèque standard : `propagation_allocates_nothing` le garde ; `Vec::recycle` (instable, suivi #148227) le remplacera, sans autre changement, quand il sera stable. Lot : `ecs-L7` (rien à changer) | §13 |
| 11 | (zone B N7 ; **corrige** l'amendement 27 point 5, « `Fixed (structure)`, coût amorti ») **le seuil de fusion des pages de la table est un réglage**, `ecs.spatial.page_merge_fill` (table ci-dessous) : il règle un échange entre mémoire et cases déplacées, et le coût reste amorti pour toute valeur des bornes ; la coupe d'une page pleine en deux moitiés reste `Fixed (structure)`. Lu par le gardien depuis les règles de la table (`apply_spatial_rules`), jamais dans un pas. Test : `page_merge_fill_shapes_the_table` (deux valeurs, même suite de retraits : pages vivantes différentes, mêmes bits). Lot : `ecs-L7` | §9, amendement 27 point 5 |
| 12 | (zone A N2 ; **précise** l'amendement 27 point 20 (b), pour `ecs-L7c`) **la fin d'un passage compte les passes qui ont du travail** : la décision de la passe 0 dit combien de passes en ont ; la version de comparaison avance quand chacune d'elles a fait son plan et que tous les blocs sont finis ; une passe sans travail que le graphe ne lance pas ne compte pas. Lot : `ecs-L7c` (tests ci-dessus) | §3.12 |
| 13 | (zone C M1 ; **précise** l'amendement 27 point 9) **la mesure au démarrage ne suppose aucune finesse d'horloge** : elle lit d'abord le cran de l'horloge (l'écart entre deux changements successifs de sa lecture), puis répète chaque passage chronométré jusqu'à couvrir `ecs.spatial.calibration_min_ticks` crans et divise par le nombre de répétitions ; aucun passage d'échauffement : le plus rapide des `calibration_rounds` ; la remise des coûts refuse un coût qui n'est pas fini et strictement positif (`OutOfRange`), et la propagation reste alors en série. Réglage ci-dessous. Tests : `costs_not_finite_or_not_positive_are_refused`, `a_coarse_clock_never_gives_a_zero_cost` (une horloge d'essai à cran de 1 ms, un arbre de 64 nœuds). Lot : `ecs-L7` | §3.12, §9 |
| 14 | (zone C S1 ; **corrige** l'amendement 27 point 5, test `hierarchy_links_size_is_32`) les tailles des quatre composants se vérifient à la compilation (`PLACEMENT_BYTES`, `GLOBAL_PLACEMENT_BYTES`, `PARENT_LINK_BYTES`, `HIERARCHY_LINKS_BYTES`, qui ne s'écrivent qu'une fois) ; le test nommé lit ces constantes, ou disparaît si l'assertion à la compilation existe. Lot : `ecs-L7` | amendement 27 point 5 |
| 15 | (l'écriture des corrections, 2026-11-27 ; précise les points 1, 3 et 8) **ce que la réécriture a montré** : (a) par numéro de nœud, la table tient la case (page, position), le parent, le premier et le dernier enfant, les deux frères et les marques d'une application (36 octets) : le gardien met la table à jour avant d'écrire le monde (point 6 (c)), et les enfants d'un parent détruit ne se lisent plus dans le monde ; le gardien ne lit donc jamais les liens dans le monde ; (b) le numéro d'une entité détruite se retrouve par une table directe rangée par index d'entité (`number_of`), jamais parcourue, vérifiée par la génération de la poignée : `slots` a bien disparu, et ce n'est pas une table de hachage ; (c) `HierarchyLinks` fait 28 octets (trois poignées et le numéro) : « 32 » du point 1 se lit « au plus 32 » ; (d) la profondeur se suit ligne par ligne, plus par bloc (une insertion ne recalcule plus son bloc) ; (e) les listes du plan gardent la place des blocs que le stockage tient après son propre rendu (un monde qui regrandit n'alloue pas au plan) ; (f) **le rendu par portée** : le crochet de rendu d'une ressource n'est appelé par `World::trim` que dans la portée des tampons ; le point 3 veut les pages vides rendues aussi dans la portée des blocs : `World::trim` passe la portée au crochet, à `ecs-L7c` (`src/entity/world.rs`) ; d'ici là tout se rend dans la portée des tampons ; (g) la conversion d'un `u32` en index écrite deux fois (`spatial::table::index`, `storage::as_index`) se réunit à `ecs-L7c` ; (h) le refus « trop profond » n'a pas de test à lui dans `ecs-L7` s'il demande une chaîne de 65 536 nœuds : le relecteur du second tour dit si un test à cette taille tient sous la borne de temps des tests | §3.18, §4 (`HierarchyLinks`, `HierarchyStatus`), §13 |

Réglages ajoutés au §9 (`ecs.spatial.*`, points 3, 11 et 13) :

| Réglage | Type | Défaut, et d'où il vient | Machine | Bornes | Unité | Portée | Prise d'effet |
|---|---|---|---|---|---|---|---|
| `ecs.spatial.spare_pages` | entier | 1 ; `reasoning:` le même mécanisme qu'`ecs.chunk.spare_per_column` (`measure: prep-ecs A4 et A5` : rendre chaque bloc vidé d'un coup allouait à chaque passage), appliqué aux pages de la table | `none` | 0 à 64 | pages | moteur, projet | au rendu suivant |
| `ecs.spatial.page_merge_fill` | nombre (fraction) | 0,25 ; `reasoning:` une page coupée en deux moitiés (1/2) ne se refond qu'après avoir perdu un quart de sa place : coupes et fusions ne se suivent jamais de près, et les cases déplacées restent amorties constantes ; la mémoire tient au plus 4 fois les vivants au pire, environ 1,3 fois en régime d'édition (estimation) ; `to_measure: bench/ecs-hierarchie` (charge d'édition) | `none` | 0 (jamais de fusion, la mémoire ne revient qu'au rendu) à 0,45 (sous la moitié, sinon une page coupée se refondrait aussitôt) | fraction de la place d'une page | moteur, projet | immédiate (lue par le gardien à l'application, dans les règles de la table ; jamais dans un pas) |
| `ecs.spatial.calibration_min_ticks` | entier | 100 ; `reasoning:` un passage qui couvre 100 crans lit sa durée à 1 % près au plus, pour au plus 100 crans de mesure par passage (de l'ordre de 0,1 s sur une horloge à cran de 1 ms, rien sur une horloge fine, qu'un seul passage couvre déjà) | `none` : un nombre de crans, l'horloge est mesurée | 1 à 100 000 | crans d'horloge | moteur | à la mesure suivante |

**Amendement 30 (2026-11-27, validé par DEC-233)** : ce que la conformité finale d'`ecs-L7b` demande à ce design. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | (conformité finale d'`ecs-L7b`, majeur 1 ; **complète** l'amendement 24 point 5) **le regel à nouvelles clés connaît ce qu'`ecs-L7b` a ajouté.** « Même déclaration » compare aussi `replace_recorded`, `companion` (par le nom stable du type compagnon) et `switched_off_at_birth` : une différence rend `DeclarationChanged`. Les trois tables rangées par clé de type que le monde bâtit à sa création (`replayed`, `replayed_remote`, `companions`) sont rebâties aux nouvelles clés dans la première phase, avec les autres tables : rien n'en reste aux anciennes clés. Test `rekey_keeps_replace_and_companions` : un type `replace_recorded` et un type à compagnon gardent leur comportement après un regel qui change leurs clés (un remplacement enregistre `Replace` pour le bon type ; une naissance reçoit le bon compagnon). Lot `ecs-L6c`. | §3.4, §3.22.6, amendement 24 point 5 |
| 2 | (même conformité, mineur 5 ; **précise** l'amendement 27 points 7, 12, 20 et 22 (f)) **les noms publics de ce que ces points décrivent** : `World::insert_all_now` (plusieurs composants donnés en un déplacement), `StructureObserver::asks_moves` et `StructureObserver::moved` (la demande et la remise de la liste des entités déplacées), `ComponentDecl::switched_off_at_birth` (le champ et sa fonction), et l'erreur `EcsError::TypeUnderTwoNames` (un même type déclaré sous deux noms, refusé au gel avec les deux noms et leurs modules). | §4 |
| 3 | (même conformité, mineur 2) **un refus que la dérivation et la construction disent tous les deux a un seul texte.** Les trois textes du refus de `passes` (`ecs.passes_refused`) sont écrits dans la crate de dérivation et dans `stage/decl.rs`, comme celui d'`ecs.family_on_exclusive`, et ils ont déjà divergé. Chacun vit une fois, lu par les deux côtés ; la voie se fixe au lot (une macro de la crate de dérivation qui rend le texte, ce qui ne sort rien de l'ECS ; à défaut une constante de `t3dd_base` que les deux lisent). Aucun coût à l'exécution : un texte de refus ne se bâtit que dans le cas refusé. Lot `ecs-L6c`. | §3.9, §4 |
| 4 | (même conformité, majeur 2) **le manuel suit les attributs dès qu'ils marchent** : les clés `replace_recorded`, `companion = Type` et `switched_off_at_birth` de `#[component(…)]` et `passes = "…"` de `#[system(…)]`, avec leurs refus, `TrackedMut::set_toggle` et `toggle`, `World::insert_all_now`, et la liste des entités déplacées qu'un observateur de structure peut demander, entrent dans `docs/manual/systems.md` et `docs/manual/queries.md` avec `ecs-L7b`, avant sa fusion. | `docs/manual/` |

**Amendement 31 (2026-11-27, validé par DEC-233)** : ce que le second tour de relecture complète d'`ecs-L7`, en quatre zones, a fait trancher. Aucune zone n'est propre : un résultat faux (point 1), des à-coups sur des charges courantes (des objets composés qui naissent un par un, un niveau détruit feuilles d'abord, des objets qui bougent sous un parent immobile : points 2 à 5), et des coûts de trop (points 6 et 7). Le statut et le bloc « Validation » ne changent pas. **Points 43 à 46 versés les 2026-11-29 et 30** (43 à 45 demandés par `frame.md` amendement 21 : un saut marque toujours le placement global ; une lecture qui n'a jamais lu voit toutes les lignes ; 46 écrit par l'architecte et validé par DEC-233 après sa conformité : la borne haute des motifs accordée, le refus d'une boucle trop longue retiré).

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | (zone A M2 ; **précise** l'amendement 29 point 4) **le `Placement` retiré d'un nœud est suivi** : le gardien lit aussi le retrait de `Placement` sur une entité qui est un nœud, et rend ce nœud sale à la version de l'application ; le pas suivant recalcule le nœud et son sous-arbre avec la place neutre, dans les deux formes (sans cela, le nœud et son sous-arbre gardaient l'ancienne place jusqu'à ce qu'autre chose bouge). Un monde sans arbre ne paie rien de plus (le gardien est déjà sorti, amendement 29 point 8) ; ailleurs, une comparaison de clé par enregistrement de retrait. Test : `a_placement_removed_from_a_node_is_seen` (un nœud et son enfant, deux pas, le retrait, un pas : les deux exacts, dans les deux formes). Lot : `ecs-L7` | §3.12 |
| 2 | (zone B M1 ; **précise** l'amendement 29 points 1 (d) et 2) **poser à la fin d'une page ne la coupe pas** : un passage qui se pose après la dernière case d'une page et n'y tient pas remplit la place libre, puis des pages prises à la réserve ou neuves, sans déplacer aucune case ; la coupe en deux moitiés ne vaut que pour une insertion qui a des cases derrière elle dans sa page. Les pages d'une forêt qui grandit arbre par arbre restent pleines (elles finissaient à moitié vides : deux fois plus de pages, de bits et de liens à suivre). Test : `appending_past_a_full_page_moves_no_slot` (des arbres dont la taille ne divise pas la place d'une page, un par application : aucune case déplacée à l'ajout, pages vivantes ≤ ⌈cases / place⌉ + 1). Lot : `ecs-L7` | §3.12 |
| 3 | (zone C M1 ; **précise** l'amendement 29 point 1) **des retraits en masse ne paient que ce qui part** : (a) les nœuds détruits d'une application sortent du plus haut au plus profond (triés par la profondeur de leur case, puis par numéro : le même ordre sur toute machine) : un ancêtre détruit emporte d'un coup le passage de ses descendants détruits, au lieu d'une demi-page déplacée par nœud ; (b) une page qui perd plusieurs cases dans une application se referme une seule fois : ses cases restantes ne sont déplacées et renumérotées qu'une fois, et elle n'est pesée qu'une fois pour la fusion. Tests : `a_tree_destroyed_leaves_first_moves_no_more_than_its_size` et `leaves_destroyed_together_close_each_page_once` (des comptes de cases déplacées, bornés par les cases parties plus les pages touchées). Lot : `ecs-L7` | §3.12 |
| 4 | (zone A M1 ; **précise** l'amendement 29 point 9) **en série aussi, le parent se lit et s'élargit une fois par parent** : la série garde le numéro du parent dont le cadre élargi est sur la pile des profondeurs, et ne le relit pas quand la racine du sous-arbre sale suivant a le même parent ; elle l'oublie dès qu'elle parcourt un sous-arbre dont la racine est à cette profondeur ou plus haut. Test : `moving_siblings_read_their_parent_once_in_series` (un compte des parents relus par la série : 1 pour des feuilles qui bougent sous une racine immobile). Lot : `ecs-L7` | §3.12 |
| 5 | (zone A F1, zone B F2 ; **précise** l'amendement 29 point 3) **l'ensemble des nœuds sales ne coûte que ce qui est sale** : il tient un second niveau (un bit par mot non nul) ; le parcours et la remise à zéro ne lisent que les mots posés, quelle que soit la taille de la forêt ; il grandit par doublement, jamais refait à la taille exacte à chaque page ajoutée, et le rendu le ramène aux pages vivantes. Test : `the_dirty_set_reads_only_set_words` (un compte de mots lus par un parcours : deux nœuds sales aux deux bouts de l'ordre, le même compte dans une forêt bien plus grande). Lot : `ecs-L7` | §3.12, §6 |
| 6 | (zone A F2 à F5 ; zone B F1, F3 ; zone C F2 à F5 ; **précise** l'amendement 29 points 4, 5 et 8) **rien n'est payé pour ce qui n'a pas bougé** : le marquage n'emprunte par bloc que les repères des colonnes dont la version a passé la comparaison ; l'union ne se compte pas quand aucune limite n'est finie (aucun coût remis) ; le parcours des blocs d'un archétype s'arrête dès que la limite est passée ; la série ne cherche plus l'archétype dans le graphe à chaque changement de bloc (`GlobalPlacement` y est toujours, et `Placement` se lit de l'archétype gardé avec le bloc tenu) ; le gardien emprunte les archétypes une fois par application et ne cherche la ligne d'une entité créée que si son archétype tient `ParentLink` ; un lien retiré ne demande un détachement que pour un nœud ; `set_parent_now` ne remonte les parents que si l'enfant est un nœud qui a des enfants ; une sortie de passage ne touche pas une page où elle ne prend rien, et pèse la première page avant la suivante ; le compte `ecs.hierarchy` est refait une fois par application, après que le gardien a rendu ses listes, jamais pendant : il dit vrai à la fin de toute application, sortie anticipée comprise. Lot : `ecs-L7` | §3.12 |
| 7 | (zone C F1, S5, N5 ; **précise** l'amendement 27 point 20 (f) et l'amendement 29 point 8) **la réserve des listes du plan suit ce que le gardien vient d'écrire** : le gardien refait sa comparaison des deux comptes (archétypes, blocs ouverts) après ses écritures, quand il a écrit ; le compte des blocs ouverts se tient là où un emplacement naît (`ArchetypeLayout::new_slot`), pour tout chemin qui en ouvre, avant toute étape qui peut échouer (même exception que l'amendement 29 point 8). Test : `a_block_opened_by_the_keeper_allocates_nothing_at_the_next_plan`. Lot : `ecs-L7` | §3.12 |
| 8 | (zone B F4, zone D T1 ; **précise** l'amendement 29 point 3) **le rendu garde `ecs.spatial.spare_pages` pages qui tiennent leur place**, où qu'elles soient dans la liste des pages (un rendu plus ancien a pu vider les premières). Test : `spare_pages_rules_what_a_trim_keeps` (le même rendu avec deux valeurs du réglage ; un rendu en deux temps). Lot : `ecs-L7` | §6 |
| 9 | (zones B N1, C N1, D T3 ; **corrige** l'amendement 29 point 15 (h)) **le refus « trop profond » se teste par une borne d'essai** : une chaîne de 65 536 nœuds ne tient pas dans un test (chaque profondeur est un groupe et un bloc : plus de 256 Mio, et un travail au carré du nombre de groupes dans la disposition) ; la profondeur la plus grande que la table admet est une valeur de la table, `u16::MAX` dans le code livré (`Fixed (format)`), abaissée dans les seuls tests de la crate, comme les fautes d'essai qui existent déjà ; le gardien et `set_parent_now` comparent à cette valeur ; **le gardien lit l'entité refusée avant de sortir son passage** (lue après, c'est la case qui avait pris sa place qu'il détachait, et la table restait incohérente). Test : `a_subtree_too_deep_is_refused_by_both_ways` (une borne basse ; un sous-arbre déjà posé, rattaché sous un nœud à la profondeur la plus grande moins un par `insert_now(ParentLink)`, puis par `set_parent_now` : le lien refusé et compté, aucun frère touché, la table cohérente). Lot : `ecs-L7` | §3.12 |
| 10 | (zone D F1, F2, F4, F5 ; **précise** l'amendement 29 point 13) **la mesure au démarrage, sur une machine chargée et sur une horloge grossière** : (a) le cran de l'horloge est le plus petit de plusieurs écarts successifs (un seul écart peut être une pause du fil : la mesure durerait alors des secondes) ; (b) seul le calcul est chronométré : le plan de l'arbre d'essai se fait une fois par tour, hors du chronomètre ; (c) l'arbre d'essai du moteur ne bâtit pas les listes d'ordre qui ne servent qu'aux tests ; (d) **ce que la mesure coûte est dit en entier** dans l'origine de ses réglages : au moins 2 formes × `calibration_rounds` × `calibration_min_ticks` crans d'horloge, sur un fil de travail, hors de toute image, pendant lesquels la propagation reste en série (aux défauts : rien de sensible sur une horloge fine, de l'ordre de 0,6 s sur une horloge à cran de 1 ms, de 10 s à cran de 16,7 ms) ; `calibration_rounds` compte des tours (son texte et son unité le disent) ; `calibration_min_ticks` reçoit `to_measure: bench/ecs-hierarchie` (le plus petit nombre de crans qui donne le même choix de forme) ; le texte sur la précision d'un passage dit vrai (la mesure part d'un changement de l'horloge, ou le texte dit l'erreur réelle). Lot : `ecs-L7` | §9, table de l'amendement 29 |
| 11 | (zones A S1, B S3, C S1, D S1, S2, S4) **une règle, écrite une fois** : la marche « pour chaque bit posé, son sous-arbre, les imbriqués sautés » sert à l'union et à la série ; la remontée des parents est une méthode de la table, lue par le gardien et par `set_parent_now` ; dans les tests, une seule aide donne les clés du placement, un seul type dit l'issue d'un essai, et deux tests ne comptent pas la même chose sur la même scène. `World::spatial_keys` et `World::placement_key` restent deux fonctions : la seconde ne lit qu'une clé, sur le chemin d'un saut. Lot : `ecs-L7` | — |
| 12 | (zone A N4, zone B N4, zone C ; pour `ecs-L7c`) **ce que les passes séparées devront tenir** : une passe k > 0 ne planifie que si la passe 0 de ce pas a posé sa décision (un drapeau posé en dernier par la passe 0) ; l'ensemble des nœuds sales n'est ni remplacé ni renuméroté entre le plan d'un pas et ses tâches ; les trois écritures par nœud neuf et les deux par sortie deviennent un déplacement (`World::insert_all_now`) ; `set_parent_now` tient en une application ; le canal `placing` disparaît avec `Replace`. Lot : `ecs-L7c` | §3.12 |
| 13 | (troisième tour d'`ecs-L7`, en deux zones, 2026-11-27 : ni résultat faux ni plantage ; trois coûts pendant le jeu, petits) **(a) Aucun groupe mis en file pour rien à la création d'un arbre** : quand un arbre naît en une application, un nœud interne n'entre dans la file des groupes à placer que si son groupe contient un nœud déjà placé, ou un enfant trop profond ; sans cela chaque nœud interne demandait un placement de groupe qui ne faisait rien, soit à peu près le double du travail de groupes du gardien pour tout objet composé. (b) **Une page se referme à partir de sa première case morte** : les cases d'avant ne sont ni relues ni déplacées. (c) Le compte `ecs.hierarchy` suit aussi la place de la liste des archétypes liés quand un archétype neuf paraît dans une application qui ne demande rien d'autre au gardien (point 6). (d) **En série, un parent immobile est lu une fois par pas, quel que soit l'ordre des racines sales** (précise le point 4) : la série ne retenait qu'un seul parent connu, remplacé dès qu'une racine sale avait un autre parent ; sous une racine de niveau où des objets qui bougent alternent avec des objets dont une partie bouge, cette racine était relue à chaque alternance. Chaque cadre de la pile des profondeurs garde le numéro de son propriétaire ; une racine sale lit d'abord le numéro de son parent, et ne cherche sa case que si ce parent n'est pas déjà le propriétaire du cadre de sa profondeur. Rien de plus pour un pas où rien n'alterne. (e) **Les lectures du cran de l'horloge ont leur réglage** (précise le point 10 (a)) : `ecs.spatial.calibration_tick_reads`, entier, défaut 3 (`reasoning:` le plus petit de trois écarts écarte une pause du fil), bornes 2 à 64 (un seul écart peut être une pause : le défaut que le point 10 (a) écarte reviendrait), unité : écarts, portée et prise d'effet de `ecs.spatial.calibration_rounds` ; ce dernier ne règle plus que les passes chronométrées. (f) Textes et tests : la doc de la mesure dit que le déplacement de la racine est chronométré avec le calcul ; la doc de `mark_dirty` dit ce qu'il rend sans limite finie ; `a_subtree_too_deep_is_refused_by_both_ways` rattache ensuite ailleurs le nœud refusé ; le test de mémoire garde sa borne basse quand `spare_pages` vaut 0. Tests : `a_new_tree_queues_no_group_for_nothing`, `alternating_dirty_roots_read_their_parent_once`. Lot : `ecs-L7` | §3.12, §9 |
| 14 | (conformité finale d'`ecs-L7`, 2026-11-28 : conforme après retouches) **(a) Deux tests portent le nom de ce qu'ils gardent aujourd'hui** : `the_calibration_is_linear_in_its_nodes` (amendement 27 point 9) s'appelle `the_calibration_makes_its_tree_in_one_application` (il compte une application du gardien) ; `an_attachment_writes_only_the_touched_nodes` (amendement 29 point 8) s'appelle `an_attachment_looks_up_only_its_entities` (suite du point 11 : deux tests ne comptent pas la même chose sur la même scène). **(b) Ce que les points 11 et 15 de l'amendement 27 donnaient à `ecs-L7` et que `ecs-L7c` tient** : la déclaration `replace_recorded` de `ParentLink`, le branchement de la table et de son gardien à la création du monde, et la déclaration du compagnon : la ligne `ecs-L7c` du plan fait foi. **(c) D'ici `ecs-L7c`, le lien de parent ne s'écrit que par `World::set_parent_now`** : sans `replace_recorded`, un `ParentLink` remplacé par une insertion sur une entité qui a déjà un parent, ou écrit sur place (une requête `&mut ParentLink`, `get_mut`), n'est pas vu par le gardien ; la table garderait l'ancien parent, et les deux formes de la propagation pourraient ne pas donner la même place. Aucun lot n'écrit `ParentLink` autrement avant `ecs-L7c`, qui lève cette limite et a le test des deux autres voies. **(d) Les défauts à mesurer disent `to_measure` en premier** : `ecs.spatial.page_merge_fill` et `ecs.spatial.calibration_min_ticks` commencent leur origine par `to_measure: bench/ecs-hierarchie`, puis donnent leur raison (`reglages.md` amendement 20 point 7) ; un test vérifie que la couverture des réglages liste tous les `ecs.spatial.*` que ce design dit à mesurer. **(e) La clé de la table de hiérarchie est trouvée une fois** : le plan de la propagation ne refait pas une recherche par hachage à chaque pas (le motif retiré ailleurs par l'amendement 28 point 2). (f) À reprendre à la prochaine passe de cohérence de ce design, sans effet sur le code : le croquis du §4 et le §3.12 décrivent encore `HierarchyLinks` avec sa profondeur et la reconstruction des segments, que les amendements 27 et 29 ont remplacés. Test : `the_coverage_lists_the_spatial_settings_to_measure`. Lot : `ecs-L7` | §3.12, §4, §9 |
| 15 | (conformité courte du premier temps de `frame-L3b`, 2026-11-28 ; **précise** l'amendement 27 points 2 et 22 (b)) **Le réglage que nomme `passes` prend effet à un rechargement** : n est lu à la compilation du graphe du pas, et c'est un rechargement qui recompile ce graphe ; un réglage qui prendrait effet à la frontière suivante changerait de valeur sans que rien ne change, sans le dire. `SystemDecl::passes_setting` refuse donc (`ecs.passes_refused`, avec sa raison) un réglage dont la prise d'effet n'est pas un rechargement (`TakesEffect::Reload`, la cible qui recompile le graphe) ; `ecs.spatial.depth_passes` est déclaré ainsi. Test : `a_passes_setting_takes_effect_at_a_reload`. Lot : `ecs-L7c` (exception : `src/stage/decl.rs`, pour ce seul refus) | §3.9, §9 |
| 16 | (conformité courte de `frame-L5`, 2026-11-28 ; **avance et précise** l'amendement 24 points 13 et 28 (b), le §3.6 et le §4) **Le pas d'un monde est celui de sa piste.** Le `WakeAt` de l'ECS comparait son échéance au compte des pas que le monde a ouverts : ce compte n'avance pas quand une piste endormie saute des pas, part de 1 quand la piste part de 0, et se désaccorde au retour en arrière. **(a)** `World::open_step(step: VersionRange, time: StepTime)`, avec `StepTime { tick: TickIndex, anchor: RateAnchor }` : le monde reçoit de la piste le numéro du pas, dont elle est la seule source, et l'ancre de cadence en cours ; il les garde sans ressource lue, donc sans effet sur l'activation. `WakeAt::now()` rend ce pas ; `WakeAt::at(TickIndex)` et `after(u32)` comme au §4 de `frame.md` ; le plan compare l'échéance à ce pas. Le saut d'une piste endormie n'a rien à dire au monde : le pas suivant ouvert porte son numéro ; un pas rouvert par une resimulation porte le sien (ce que l'amendement 24 point 28 (b) donnait à `ecs-L10`, qui garde la clé des événements de présentation, lue de ce même pas). Le compte des pas ouverts ne sert plus à aucune décision. Un système joué seul reçoit le pas que lui donne l'appelant. **(b)** `WakeAt::after_duration(ns)` vaut `at` du premier pas dont l'instant est au moins l'instant du pas en cours, tel que `SimClock` le donne à ce pas, plus `ns` ; jamais avant le pas suivant ; à cadence fixe, la durée de n pas vaut `after(n)`. `RateAnchor`, `tick_start`, `tick_at` et cette conversion vivent dans `t3dd_base`, sous l'ECS et sous la boucle, écrits une fois ; `t3dd_frame::clock` les réexporte. **(c)** `World::next_deadline(graph: GraphSlot) -> Option<TickIndex>` : `prepare_systems` garde, par emplacement de graphe, les cellules d'échéance de ses systèmes (la « file des échéances, ressource du monde » du §3.8, qui n'existait pas) ; autant de lectures que de systèmes à échéance, sans allocation ; lue par le nœud de bilan au dernier pas d'un lot. **(d)** `World::writers_in(step, executed, out: &mut NodeSet)` : le parcours de `written_in` sans arrêt au premier ; appelée seulement sous `frame.idle.verify`, `out` réservé à l'assemblage. **Coût** : `open_step` range deux mots de plus ; rien d'autre sur un pas ordinaire. Tests : `wake_at_counts_track_ticks` (une piste saute de k à d ; un système rappelé à d + m tourne à d + m), `after_duration_of_n_steps_equals_after_n`, `after_duration_is_the_same_instant_at_every_rate` (60, 120 et 144 pas par seconde), `next_deadline_is_the_least_of_its_graph`, `writers_in_names_every_writer`, `open_step_allocates_nothing`. Lot : `ecs-pas-de-piste` (neuf ; après la fusion d'`ecs-L6c`, qui tient les mêmes fichiers ; exceptions : dans `t3dd_base` l'ancre et les conversions, dans `t3dd_frame` le réexport de `src/clock/anchor.rs` et chaque appel d'`open_step`) | §3.6, §3.8, §4 |
| 17 | (arrêt de l'auteur de `frame-L3b`, second temps, 2026-11-28 ; ce que `frame.md` amendement 12 point 71 attendait : « les systèmes du socle de `t3dd_ecs` entrent dans le graphe du pas par la liste que le monde donne ») **L'ECS donne la liste de ses systèmes du socle** : `foundation_systems(types: &FrozenTypes) -> &'static [&'static SystemDecl]`, les systèmes que l'ECS apporte lui-même pour les types gelés du monde (aujourd'hui la propagation des placements, quand ses types sont là ; vide sinon), dans un ordre fixe. Le gabarit du pas les ajoute en tête, comme des systèmes sans condition de présence ; un système du socle ajouté plus tard entre dans tous les graphes par cette seule liste. Hors d'une frame, sans allocation. Tests : `the_foundation_lists_the_propagation_when_its_types_are_there`, `the_foundation_is_empty_without_them`. Lot : `frame-L3b` (exception : un fichier neuf de `crates/t3dd_ecs/src/`, sa ligne dans `src/lib.rs`, son test : aucun fichier que `ecs-L6c` tient) | §3.9, §4 |
| 18 | (conformité courte de `ecs-L6c`, 2026-11-28 : « conforme après retouches », deux majeurs, sept mineurs ; **précise** l'amendement 24 points 5, 8 et 43 et l'amendement 30 point 3) **(a) Les nœuds du différé refusent aussi d'autres types à leur liaison.** `apply_nodes` et `trim_nodes` gardent dans chaque nœud qu'ils font le numéro de version des types (`stamp`) ; à sa liaison, un nœud compilé pour d'autres types est refusé `ecs.types_changed`, sans prendre de part : un graphe fait des seuls nœuds d'application ou de rangement, lié après un rechargement, rejouerait sinon les magasins des anciens numéros (un résultat faux, sans plantage). Une comparaison d'entiers par nœud, à la liaison ; rien par pas. Dans la seconde phase de `World::rekey`, la file interne du plan d'application suit les nouvelles clés (des échanges seulement) : la première application après un rechargement n'alloue pas. Tests : `old_types_refused_after_rekey` lie aussi un graphe des seuls nœuds d'application et un graphe des seuls nœuds de rangement ; `first_apply_after_rekey_allocates_nothing`. **(b) Le texte unique des refus** `ecs.passes_refused` et `ecs.family_on_exclusive` (amendement 30 point 3) passe par une macro de la crate de dérivation, `refusal_text!(<nom>)`, déclarée à sa racine et cachée de la documentation, qui rend en littéral le texte écrit une fois ; la dérivation le lit directement, la déclaration écrite à la main en fait ses constantes ; aucune autre copie. Écartée : une constante dans le socle (des textes de l'ECS n'y ont pas leur place). Test : le refus d'une déclaration écrite à la main porte le texte de la macro. **(c) La correspondance par un ancien nom** (un alias) a son test : `rekey_finds_a_type_by_its_former_name` (un composant, une ressource et un événement renommés, retrouvés avec leurs valeurs ; l'empreinte d'identité de l'archétype suit l'ordre des nouveaux noms ; un alias qui vise un type déjà trouvé par son nom n'est pas pris). **(d) Un lecteur d'événements ajouté à la main** est gardé par le rechargement, dans l'anneau de son type ; son ancien identifiant est refusé, jamais lu comme celui d'un autre type ; il se retrouve par `World::event_reader::<E>(name) -> Option<EventReaderId>` (le lecteur tenu à la main de ce nom pour ce type ; hors d'un pas). Test : `a_hand_held_reader_is_found_again_after_rekey` (même curseur). **(e) Ce que « même déclaration » compare** : pour une ressource, `changes_every_step` et `predicted` ; pour un événement, `presentation` ; un type de valeur Rust différent compte comme un changement de forme (les colonnes relisent leurs valeurs par ce type ; le rechargement d'un binaire remplacé, P7, reverra ce point). **(f) Les rédacteurs de changements différés sont gardés**, leurs files renumérotées et vides ; les nœuds liés avant le rechargement sont oubliés par le monde. **(g) Un enregistrement du journal qui porte sur un type oublié** est gardé, sans trou, et ne nomme plus aucun type (jamais celui qui a pris son ancien numéro) ; `RekeyReport` dit combien d'enregistrements ont perdu leur type ; un lecteur du journal par nom stable (la réplication, l'historique de l'éditeur) devra lire ce cas. **(h)** La première phase ne bâtit rien pour un type gardé (ni magasin, ni file d'événements, ni place de ressource jetés aussitôt). **(i)** `KeyMap`, `RekeyReport` et `RekeyRefusal` sont réexportés à la racine de `t3dd_ecs`, à côté d'`EcsError` et de `StructureObserver` qui les nomment, et plus par `stage` : par `ecs-pas-de-piste` (un autre lot écrit `src/lib.rs` en ce moment). Lot : `ecs-L6c` (exceptions : `crates/t3dd_ecs/src/deferred/nodes.rs`, `src/deferred/plan.rs` pour la seule fonction qui suit les nouvelles clés, `crates/t3dd_ecs_macros/src/lib.rs` pour la seule entrée de la macro) | §3.9, §4 |
| 19 | (conformité courte de `frame-L3b`, 2026-11-28 ; précise l'amendement 27 point 32 (a) et le point 18 (a)) **l'entretien du stockage ne tient pas le monde lié** : une part prise pour le seul entretien du stockage (`StorageBinding::upkeep_share`, que seuls les nœuds de `trim_nodes` prennent) ne compte pas comme un graphe lié pour `World::set_authority_check` : vider un magasin ne lit ni n'écrit aucune valeur d'un composant, le mode d'autorité ne le concerne pas. Le plan d'un nœud de vidage lit d'abord un drapeau « vidage demandé » du stockage partagé (un atomique, posé par le nœud exclusif qui le précède, baissé par celui qui le suit) : sans lui, plan nul, aucun parcours des archétypes ; un lot de service sans vidage ne paie qu'une lecture par nœud, jamais dans un pas. Tests `an_upkeep_share_leaves_the_authority_free`, `a_trim_node_plans_nothing_without_the_request`. Lot : **`ecs-entretien`** (neuf), après `ecs-L6c` (mêmes fichiers : `src/storage/mod.rs`, `src/deferred/nodes.rs`) ; `frame-vidage` s'en sert (`frame.md` amendement 13 point 98 (d)) | §3.9, §4 |
| 20 | (premier tour de relecture complète d'`ecs-L6c`, zone du code, 2026-11-28 : un grave, un moyen, trois faibles ; précise l'amendement 24 point 5 et le point 18) (a) **un lot de création coupé sur plusieurs pas compare les types à chaque application**, pas seulement à la première : après un regel, la suite du lot est refusée par `ecs.types_changed`, comme tout ce qui a été bâti pour un autre gel ; ce qui a déjà été créé reste, compté par le rapport du lot ; l'appelant rebâtit le reste pour les nouveaux types. Une comparaison d'entiers par application du lot, rien par ligne. La documentation de `World::rekey` et le manuel le disent ainsi. Test `a_split_batch_is_refused_after_rekey`. Fichier : `src/deferred/batch.rs`, cette seule comparaison. (b) **le nom d'un lecteur d'événements tenu à la main est tenu une fois par type** : `World::add_event_reader` refuse un nom déjà tenu par un lecteur direct du même type (`ecs.event_reader_name_taken`) : le nom est ce qui retrouve le lecteur après un regel (point 18 (d)), deux lecteurs du même nom partageraient un seul curseur sans le savoir. Test `a_reader_name_is_held_once_per_type`. La documentation de `World::event_reader` dit vrai : l'ancien identifiant n'est refusé que si la clé de son type a changé. (c) **un regel vers le même gel ne change rien** : quand la marque des types est la même, `World::rekey` rend un rapport vide sans rien toucher (les tables des graphes préparés restent). Test `a_rekey_to_the_same_freeze_changes_nothing`. (d) **rien n'est bâti pour un monde jamais appliqué** : la première phase ne bâtit les tables du plan d'application que si le monde a déjà appliqué des changements différés (précise le point 18 (h)) ; dans `src/deferred/plan.rs`, la seule lecture qu'il y faut. (e) **le contrôle de la marque des types vit dans les aides de liaison** (`bind_exclusive`, `refuse_other`), qui la reçoivent : un nœud ne peut plus l'oublier ; les quatre copies partent ; les lignes des tests de `src/settings/world.rs` qui appellent ces aides suivent. (f) **le monde d'essai suit un regel** : `TestWorld` rebâtit ses systèmes gardés quand la marque des types a changé, comme il le fait pour le mode d'autorité. (g) **laissé à `ecs-L10`** : un `RecordCheck` qui garde des clés de type est prévenu d'un regel (un `rekeyed`, comme `StructureObserver`), ou relit ses clés à chaque application ; aucun n'existe aujourd'hui. Lot : `ecs-L6c` | §3.9, §4 |
| 21 | (arrêt du second auteur de `frame-L4` sur le nœud 9, 2026-11-28 ; **précise** le §3.7 et le §3.12, « l'extraction le lit avec la ligne et l'efface après la publication ») **deux accès de requête lisent le commutateur d'un type `toggle` avec la ligne** : `Switch<T>` (lecture) et `SwitchMut<T>` (lecture et bascule), même forme que `Enabled<T>` et `Option<&T>`, aucune fonction générique neuve entre crates. Facultatifs comme `Option<&T>` : un archétype sans `T` correspond quand même ; ses lignes sont « absentes », éteintes, jamais marquées, et `set` n'y écrit rien. Signatures (`src/query/switch.rs`, réexportées par `query`) : `pub struct Switch<T>(PhantomData<fn() -> T>)` et `pub struct SwitchMut<T>(PhantomData<fn() -> T>)`, chacun `impl<T: Component> RowAccess` ; pour `Switch<T>`, `Run<'r> = SwitchRun<'r>`, `Item<'r> = SwitchRow<'r>`, `ReadItem<'q> = SwitchRow<'q>` ; pour `SwitchMut<T>`, `Run<'r> = SwitchRunMut<'r>`, `Item<'r> = SwitchRowMut<'r>`, `ReadItem<'q> = SwitchRow<'q>` ; `SwitchRun` : `present(&self) -> bool`, `any_on(&self) -> bool` (le compte du bloc, une lecture : faux, aucune ligne de la suite n'est allumée), `any_marked_since(&self, since: WorldVersion) -> bool` (la marque du bloc, une lecture), `is_on(&self, at: usize) -> bool`, `marked_since(&self, at: usize, since: WorldVersion) -> bool`, `at` comptant depuis la première ligne de la suite ; `SwitchRunMut` : les mêmes, et `set(&mut self, at: usize, on: bool) -> bool` ; `SwitchRow` : `present`, `is_on`, `marked_since(since)` ; `SwitchRowMut` : les mêmes, et `set(&mut self, on: bool) -> bool`. `marked_since` dit que la ligne de `T` est marquée après `since` : une bascule, une écriture de `T` ou son arrivée (pour un marqueur `toggle`, une bascule ou une arrivée seulement) ; `since` vient de l'appelant (celui de son `QueryRun`), si bien que le trait `RowAccess` ne change pas. `set` bascule le bit et ne marque la ligne de `T`, à la version de la suite, que si le bit change (comme `TrackedMut::set_toggle`) ; les versions de la colonne et du type montent une fois à la fin du bloc (comme `&mut T`). Refusés à la compilation pour un type sans commutateur (un `const`, comme `set_toggle`) ; `SwitchMut<T>` aussi pour un type qui ne change que par une application (`refuse_write_in_place`). **Coût** : par bloc, un emprunt du bloc de `T` quand l'archétype l'a (partagé pour `Switch`, exclusif pour `SwitchMut`), rien d'autre ; par ligne, un mot lu et un décalage pour `is_on`, un décalage de 4 octets lu pour `marked_since` ; aucune allocation. **Plan** : rien ne change ; facultatif, l'accès ne décide ni des archétypes qui correspondent ni du nombre de blocs ; à `Query::open`, un magasin de plus emprunté en partagé ; un test du filtre sur le même type (`AnyRowsChanged`, `Enabled`) lit le bloc que l'accès a emprunté (`MetaSource::Data`) : ni magasin à part, ni second emprunt. **Conflits** : par `QueryState::accesses`, inchangé : `Switch<T>` est une lecture de `T` (qui s'ordonne après tout écrivain de `T`, dont un système qui bascule son commutateur), `SwitchMut<T>` une écriture. `ChunkView` et `QueryState` ne changent pas : le rang du bloc n'est pas demandé (`frame.md` amendement 13 point 100 (b) range la sortie par part). **Le sens du bit de saut** se lit dans la déclaration de `Placement` : « a sauté » quand le bit vaut `switched_off_at_birth` ; `ecs-L7c`, qui pose cette option, garde le lien par le test `the_jump_reads_as_the_declaration_says`. Tests : `switch_reads_with_the_row` (`is_on` et `marked_since` égaux à l'état et aux marques du monde, ligne par ligne, par suites et par handle, après une bascule par un système, par le monde, par une arrivée), `switch_of_an_absent_type_is_off`, `switch_shares_the_block_of_its_filter` (aucun magasin à part), `switch_mut_marks_once` (une bascule marque une fois, un `set` au même état ne marque rien, les versions montent une fois par bloc), `switch_accesses_are_read_and_write`, `switch_walk_allocates_nothing`, et les refus à la compilation (tests de documentation). Écartés : `Option<&T>` (une tranche d'un type sans taille, pas le bit) ; sept parcours par filtres (un coût de plus sur chaque pas qui bouge) ; les mots de bits du bloc ouverts dans `ChunkView` (le format du stockage donné à tout appelant) ; une lecture des copies de réglages par la part du stockage (`frame.md` amendement 13 point 100 (d)). Lot : **`ecs-commutateurs`** (neuf), qui part de `develop` tout de suite : `crates/t3dd_ecs/src/query/switch.rs` (neuf), deux lignes de `src/query/mod.rs` (`mod`, `pub use`), `tests/commutateurs_*.rs`, une section de `docs/manual/queries.md` ; aucun fichier tenu par `ecs-L6c` (qui tient `src/query/state.rs`, non touché) ni par `ecs-entretien` ; avant le nœud 9 de `frame-L4` | §3.7, §3.12, §4 |
| 22 | (corrections du premier tour d'`ecs-L6c`, 2026-11-28 ; **précise** le point 20 (e) et (f)) **(a) `TestWorld::rekey(&mut self, types: &FrozenTypes) -> Result<RekeyReport, EcsError>`** : un `TestWorld` garde les nœuds de ses systèmes liés au stockage, si bien qu'un regel passé directement au monde serait refusé (des parts vivantes) ; cette entrée lâche d'abord ces nœuds, regèle, puis rebâtit les systèmes, comme `set_authority_check` le fait déjà ; un refus laisse le monde et ses systèmes tels quels. Le manuel la nomme. Test du point 20 (f). **(b) L'aide de liaison d'un nœud de magasin ou de rangement** (`bind_share`, sans mode d'autorité) garde sa propre comparaison de la marque des types : les deux autres aides (`bind_exclusive`, `refuse_other`) la reçoivent, comme le point 20 (e) le dit. **(c) Le cas « une application commencée »** de `DeferredPending` s'éprouve par un test interne de la crate : c'est la seule façon de commencer une application sans rien d'autre en attente. Lot : `ecs-L6c` | §3.13, §12 |
| 23 | (conformité courte d'`ecs-commutateurs`, 2026-11-28 ; **précise** le point 21) **(a) Une ligne hors de la suite se lit « éteinte, non marquée », et `set` n'y écrit rien** (`at` au-delà de la longueur de la suite) : c'est la forme des autres accès de la crate ; pour `set`, la vérification est nécessaire (sans elle, une écriture atteindrait une ligne écartée par le filtre, ou un bit au-delà du bloc qui fausserait le compte des lignes allumées) ; coût : une comparaison par appel. **À trancher par la mesure** : une forme qui ne parcourt que les lignes allumées d'une suite (les mots de bits lus une fois) ; *défaut* : la forme par ligne ; *banc* : `bench/frame-pipeline`, le nœud qui publie, 10⁵ et 10⁶ fiches ; *règle* : DEC-130 ; lot `frame-L8`. **(b) `SwitchRow` tient lui-même le bloc emprunté** pour la lecture par handle (un choix privé à trois cas) ; le parcours par suites ne le paie pas. **(c) La déclaration passe par l'aide des accès** : `declare_one` et `first` de `src/query/access.rs` s'ouvrent au module (`pub(crate)`), et `Switch` et `SwitchMut` les appellent ; aucune copie ; le traitement d'un archétype sans le type se lit aussi d'une seule source. La doc de `RowAccess` et la note de son message d'erreur nomment les deux accès. Exception : ces lignes de `src/query/access.rs`. **(d) `is_on` lit le mot de bits du bloc comme le filtre `Enabled` le lit** (une lecture, un décalage) ; le test `switch_reads_with_the_row` garde l'accord avec l'état du monde. **(e)** Le manuel (la table de ce qu'une requête nomme) liste les deux accès. Lot : `ecs-commutateurs` | §3.7, §3.12 |
| 24 | (second tour de la relecture complète d'`ecs-L6c`, 2026-11-28 ; **précise** les points 20 (a), (c) et 22 (a)) **(a) `TestWorld::rekey`** : vers le gel que le monde a déjà, il rend un rapport vide **sans rien toucher** (ses systèmes ne sont ni lâchés ni rebâtis, comme `set_authority_check` pour le même mode) ; il refuse un pas ouvert **avant** de lâcher un nœud ; **un regel refusé laisse le monde tel quel et rebâtit ses systèmes à neuf** (leur état local repart, comme après `set_authority_check`) : le point 22 (a) disait « tels quels », ce que cette entrée ne peut pas tenir sans une façon de lâcher puis de reprendre les parts d'un nœud ; sa documentation le dit ; si le regel réussit et que le rebâtissage échoue, l'erreur est celle du rebâtissage, le monde tient les nouveaux types, et la documentation le dit (les codes d'un refus de regel et d'un rebâtissage ne se confondent pas). Tests : un regel vers le même gel ne refait tourner aucun système « comme à son premier passage » ; un pas ouvert refusé sans rien lâcher. **(b) Un lot de création refusé par `ecs.types_changed` s'abandonne comme tout autre lot** : ce qu'il a créé reste ; les identifiants réservés pour sa suite se rendent par `cancel_creation_batch`, et la suite se rebâtit pour les nouveaux types ; le manuel et la documentation de `World::rekey` le disent. **Un lot fini ou annulé rend un progrès vide, regel ou non** : la comparaison des types ne se fait que s'il reste du travail. La documentation d'`apply_creation_batch` dit la comparaison à chaque application (exception du point 20 (a) : cette phrase aussi). Tests : la valeur créée par le lot coupé est lue à sa nouvelle clé ; un lot fini rappelé après un regel. **(c) Noté** : un regel vers le même gel rend son rapport vide même dans un pas ou avec une liaison vivante (rien n'est touché). Lot : `ecs-L6c` | §3.13, §12 |
| 25 | (premier tour de la relecture complète d'`ecs-commutateurs`, 2026-11-28 ; **précise** les points 19, 21 et 23) **(a) Un accès facultatif ne restreint pas la requête** : une requête qui ne nomme que `Switch<T>` parcourt chaque archétype du monde ; l'exemple de la documentation et le manuel nomment donc aussi le type (`With<T>`), et disent pourquoi. **(b) Une seule règle pour une bascule** : `set` de `SwitchRunMut` et de `SwitchRowMut` passe par la règle que `TrackedMut::set_toggle` emploie (ne marquer que si le bit change, tenir le compte des lignes allumées), écrite une fois ; le cas « archétype sans le type » du parcours (`src/query/walk.rs`) lit la même aide que les accès (`absent_as_none`). Exception : ces lignes de `src/query/walk.rs` et de l'endroit où vit la règle de bascule. **(c) Les fichiers de test portent un nom en anglais**, comme tout le code : `tests/switch_*.rs` pour ce lot (à la place de `tests/commutateurs_*.rs` du point 21) ; `tests/upkeep_*.rs` pour `ecs-entretien` (à la place de `tests/entretien_*.rs` du point 19). **(d)** Les mondes d'essai font plusieurs blocs d'un même archétype (la taille d'un bloc ramenée par les règles d'essai), et le test d'allocation compte chaque accès à part. Lot : `ecs-commutateurs` | §3.7, §3.12, §12 |
| 26 | (second tour de la relecture complète d'`ecs-commutateurs`, propre, 2026-11-28 ; **précise** le point 25 (b) et (c)) **(a) Deux copies d'avant le lot, hors de ses fichiers, vont à `ecs-entretien`** : la règle « basculer, puis marquer si le bit change » est encore écrite dans le magasin de colonnes (`World::set_enabled_now`, `src/storage/column.rs`) : elle devient **une méthode du stockage** (la couche du dessous), que le magasin et `set_row_switch` (`src/query/write.rs`) appellent, sans rien de plus par ligne ; le cas « archétype sans le type » de `src/spatial/propagate.rs` lit `absent_as_none`, au même coût. Exception pour `ecs-entretien` : ces seules lignes de `src/storage/column.rs`, de `src/query/write.rs` et de `src/spatial/propagate.rs`, et l'endroit du stockage où vit la règle. **(b) Une requête qui ne nomme qu'un accès facultatif** parcourt chaque entité que le reste de la requête garde, avec ou sans le type (le filtre des entités prédites que le moteur ajoute peut en écarter) : la documentation et le manuel le disent ainsi. **(c) Les fichiers de test d'`ecs-pas-de-piste`** portent un nom en anglais : `tests/trackless_step_*.rs` (à la place de `tests/pas_de_piste_*.rs` du point 18). Lots : `ecs-commutateurs`, `ecs-entretien`, `ecs-pas-de-piste` | §3.7, §3.12, §12 |
| 27 | (conformité finale d'`ecs-commutateurs`, conforme après retouches, 2026-11-28 ; **précise** les points 23 et 26) **(a) Le coût d'une lecture par ligne** (point 23 (d)) : `is_on` paie la borne de la suite, le test de présence, un mot lu et un décalage ; `marked_since` lit la marque de la ligne par `row_version` (la marque de 4 octets et celle du bloc entier). **(b) La tête du module des requêtes** (`src/query/mod.rs`) nomme les deux accès : « A query declares what it reads (`&T`), writes (`&mut T`), asks if present (`Option<&T>`), reads or sets the switch of (`Switch<T>`, `SwitchMut<T>`), and its filters ». Exception pour ce lot : ces lignes ; la tête du module d'`access.rs` et `ONE_TYPE` ouverte au module sont admises. **(c) Deux aides de test recopiées** (`key` et `changed`, dans `tests/l7b_world.rs` et `tests/switch_walk.rs`) vont dans `tests/common/`, par `ecs-entretien`, qui part après `ecs-L6c` et `ecs-commutateurs` (mêmes fichiers). **(d)** Les commentaires renvoient aux sections du design, sans numéro de point ni d'amendement. Lots : `ecs-commutateurs`, `ecs-entretien` | §3.5, §3.7, §12 |
| 28 | (conformité finale d'`ecs-L6c`, conforme après retouches, 2026-11-28 ; **précise** le point 24 (b)) **(a) Un lot de création annulé est fini** : `cancel_creation_batch` le marque préparé, même avant sa première application ; rappelé, il rend un progrès vide et ne réserve rien, rechargement ou non ; il refuse d'être rempli de nouveau (`Busy`), comme un lot appliqué. Exception : cette ligne de `src/deferred/batch.rs`. **(b) `StorageBinding::types_stamp`** reste dans la crate (`pub(crate)`). **(c) Pour `ecs-entretien`** : quand les nœuds de rangement prendront leur part par `upkeep_share`, la comparaison des types reste avant, dans `bind_share` (`src/deferred/nodes.rs`). **(d)** Les exports à la racine vont à `ecs-pas-de-piste` (point 18 (i)) ; la commande qui pilote `World::rekey` va à `ecs-L8`. Lots : `ecs-L6c`, `ecs-entretien` | §3.9, §4, §12 |
| 29 | (conformité courte d'`ecs-pas-de-piste`, 2026-11-29 : « conforme après retouches », trois majeurs, huit mineurs ; **précise** le point 16 et l'amendement 24 points 13 et 15) **(a) Un système joué seul ne reçoit pas de pas de son appelant** (remplace la phrase du point 16 (a)) : `run_system_alone`, `run_system_alone_at` et `TestWorld` lisent le pas du dernier pas que la piste a ouvert (`open_step`), 0 avant le premier, et ne le font jamais avancer (la règle de l'amendement 24 point 13, portée au pas de la piste) ; un test qui fait passer le temps ouvre et ferme un pas avec le `StepTime` voulu. Écarté : un pas passé par l'appelant, seconde source du pas qui pourrait contredire celui de la piste. **(b) Un monde qu'aucune piste n'a encore fait avancer n'a pas d'ancre** : `after_duration` y rappelle au pas suivant (un rappel en avance est déjà permis par l'activation, un rappel manqué ne l'est jamais) ; une piste donne son ancre dès son premier pas : seuls un monde de test et un système joué seul sur un monde neuf rencontrent ce cas. **(c) Le compte des pas ouverts est retiré** : le champ, `World::steps_opened`, le paramètre `counted` et son écriture atomique à chaque pas ; plus rien du moteur ne le lisait (point 16 (a)) ; les tests numérotent eux-mêmes leurs pas. **(d) Le coût, tel qu'il est écrit** (précise le point 16) : `open_step` range un mot (le pas de la piste) ; l'ancre, trois mots, est comparée par trois lectures et réécrite seulement quand elle change (un changement de cadence ou de mode ; en pas variable à chaque pas, l'ancre suivant la fin de chaque pas) ; aucune allocation. **(e) En pas variable, une échéance en durée est tenue par son instant.** La durée d'un pas variable n'est connue qu'à son arrivée (`frame.md` §3.3) : compter les pas suivants à la cadence nominale ferait tomber le rappel trop tôt, ou **trop tard** quand les pas durent plus que le nominal (à 30 images par seconde pour 60 nominales, un rappel « dans une demi-seconde » tomberait après une seconde). La règle du point 16 (b) vaut dans tous les modes : le système tourne au premier pas dont l'instant atteint l'instant demandé, ni avant, ni plus tard. En pas fixe rien ne change : la conversion en numéro de pas, faite une fois, y est exacte, et le plan compare des numéros. En pas variable, `after_duration` garde l'instant demandé dans la case d'échéance du système, et le plan du nœud compare l'instant du pas ouvert à cet instant : une comparaison par pas et par système qui attend une durée, sans jouer le système ; `World::next_deadline` rend alors le pas suivant tant qu'une telle échéance attend (une piste à pas variable ne dort pas, `frame.md` amendement 13 point 94 (a)). Le monde sait que le pas est variable par ce que la piste lui passe à l'ouverture (`StepTime`, ou un trait de l'ancre) : le moyen le moins cher, choisi par l'auteur et consigné ici à la fusion ; **rien de plus sur un pas fixe**. Une échéance déjà posée garde son numéro de pas si la cadence change ensuite (pas fixe). Test `after_duration_is_exact_in_variable_step` (des pas plus courts et plus longs que le nominal : le système tourne au premier pas dont l'instant atteint l'instant demandé, ni celui d'avant, ni un suivant). **(f) Les noms** : `SimInstant`, que porte `RateAnchor`, descend avec elle dans `t3dd_base` ; la conversion s'appelle `tick_after_duration(anchor: RateAnchor, tick: TickIndex, duration_ns: u64) -> TickIndex` ; `GraphSystems::next_deadline` est retiré (un doublon que seuls des tests appelaient) : à l'amendement 24 point 15, lire `World::next_deadline`. **(g) Une seule source** : la lecture « une ressource de ce nœud a-t-elle été écrite dans le pas » s'écrit une fois, par rang, dans `src/resource/mod.rs`, que `resources_written_in` et `writers_in` appellent ; `set_deadline` ne recopie la file qu'à l'ajout à un graphe, pas à son remplacement ; les aides de test `at` et `track_step` et la cadence d'essai vivent une fois dans `tests/common/track.rs`. **(h) Fichiers en plus, pour ces seules lignes** : `src/resource/mod.rs` (le point (g)) ; la ligne de `crates/t3dd_frame/tests/l3_cases/swap.rs` qui lisait le compte ; `crates/t3dd_frame/tests/l5_sleep.rs` (le type de `WakeAt` ; la condition du premier passage dit `TickIndex(0)`) ; `src/spatial/calibrate.rs`, `src/stage/decl.rs`, `src/settings/world.rs` (ses appels d'`open_step` en test), `tests/common/track.rs` et sa ligne `mod track;` ; **`docs/manual/systems.md`** (le pas de la piste, `after_duration`, un système joué seul, un monde sans ancre, le pas variable). **(i) Les croisements** : le second d'`ecs-pas-de-piste` et d'`ecs-entretien` à fusionner accorde `tests/l7b_world.rs` et `tests/switch_walk.rs` ; le second d'`ecs-pas-de-piste` et de `frame-L3b` accorde les appels d'`open_step` de `crates/t3dd_frame` (dont ceux que l'autre a ajoutés), et `frame-L4` le sien. Lot : `ecs-pas-de-piste` | §3.6, §3.9, §4, §12 |
| 30 | (arrêts de l'auteur d'`ecs-entretien`, 2026-11-29 ; **précise** les points 19, 26 (a) et 28 (c)) **(a) Les signatures** : `StorageBinding::upkeep_share(&mut self) -> StorageShare` : une part ordinaire qui sait qu'elle est d'entretien (un booléen), comptée dans un second compteur des cellules partagées du monde ; `World::graph_bound` ne lit que le compte des parts de graphe et les liaisons : une part d'entretien ne retient pas `World::set_authority_check` ; `World::rekey` refuse sur la somme des deux comptes (`SharesAlive`) ; `world.status` montre la somme dans `storage_shares` (aucun champ public neuf). Écarté : un type public `UpkeepShare`, un type de plus pour un booléen. **(b) La demande de vidage** : `World::set_trim_requested(&mut self, requested: bool)` pose et baisse un atomique des cellules partagées du monde ; le nœud exclusif qui précède les nœuds de vidage le pose, celui qui les suit le baisse (lot `frame-vidage`) ; le plan d'un nœud de vidage le lit d'abord (`Relaxed` : la barrière du graphe entre le nœud exclusif et les nœuds parallèles ordonne déjà l'écriture et la lecture) : sans lui, plan nul, aucun parcours. **(c) `bind_share`** compare le monde, puis les types, puis prend la part : par `upkeep_share` pour un nœud de vidage, par `share` pour un nœud de magasin. **(d) Coût** : un nœud de vidage sans demande paie une lecture atomique dans son plan ; un pas ne paie rien de plus (aucun des deux comptes n'est lu dans un pas) ; rendre une part paie le test d'un booléen, au déliement seulement. **(e) Fichiers** (remplace la liste du point 19) : `src/storage/mod.rs`, `src/deferred/nodes.rs` ; les lignes de `src/entity/world.rs` qui portent la part d'entretien, son compte, la fin d'une part, `World::graph_bound`, le refus de `World::rekey` et `World::status` ; une ligne de `src/query/mod.rs` (`pub(crate) use access::absent_as_none;`, pour le point 26 (a)) ; `src/spatial/propagate.rs` ; dans `tests/l5_world/graph.rs`, les essais de vidage, qui posent la demande ; `src/settings/world.rs` sort du lot (il ne porte aucun contrôle du mode). Lot : `ecs-entretien` | §3.9, §4 |
| 31 | (premier tour de la relecture complète d'`ecs-entretien`, 2026-11-29 : aucun défaut grave ni moyen ; **précise** les points 26 (a), 27 (c) et 30) **(a) La règle « marquer la ligne une seule fois »** vit dans une méthode du stockage, que la bascule d'un commutateur et l'écriture d'une requête appellent ; la fonction libre de `src/query/write.rs` est retirée (ces deux lignes sont au lot). **(b) Les aides de test `key` et `changed`** n'ont qu'une source pour toute la crate : les copies de `tests/l4_world/support.rs`, `tests/l5_world/support.rs` et `tests/l6c_world/support.rs` sont retirées elles aussi (ces seules lignes sont au lot), comme l'aide `emptied_world` écrite deux fois. **(c) À `frame-vidage`** : la demande de vidage est baissée sur tous les chemins, y compris quand un lot échoue avant le nœud qui la baisse (sinon les nœuds de vidage parcourraient au lot suivant sans qu'on l'ait demandé). Lots : `ecs-entretien`, `frame-vidage` | §3.9, §12 |
| 32 | (premier tour de la relecture complète d'`ecs-pas-de-piste`, 2026-11-29 : un défaut moyen, deux faibles ; **précise** les points 16, 26 (c) et 29 (e)) **(a) En pas variable, un système qui demande un pas et une durée est rappelé au premier des deux** : la case d'échéance garde le numéro de pas et l'instant, chacun dans son mot ; le système tourne dès que l'un des deux est atteint, puis la case est vidée. Écarté : garder le pas quand les deux sont demandés (une durée de deux secondes demandée avec six cents pas tombait après dix secondes) ; et rappeler au pas suivant (le système tournerait à chaque pas). En pas fixe rien ne change : la durée est convertie une fois, et le plus petit des deux numéros est gardé. **(b) Une échéance en durée posée en pas variable se convertit quand la piste repasse en pas fixe** : à l'ouverture du premier pas fixe, par l'ancre de ce pas ; `World::next_deadline` rend alors le pas exact, et la piste peut dormir jusqu'à lui. **(c) L'ancre se relit sans rien refaire** : la cadence rangée, déjà réduite et contrôlée, se relit telle quelle, sans passer de nouveau par la construction contrôlée. **(d) Les noms** : `StepTime { tick, anchor, variable_step: bool }` (le moyen du point 29 (e) : un booléen passé par la piste à l'ouverture du pas) ; les fichiers de test s'appellent `tests/track_step_*.rs` (« le pas de la piste » ; `trackless` disait le contraire) ; `BuiltSystem::deadline` ne rend que l'échéance en pas. Tests : `a_step_and_a_duration_wake_at_the_first_of_the_two`, `a_duration_set_under_a_variable_step_turns_into_a_step_when_the_step_is_fixed`, `next_deadline_allocates_nothing`. Lot : `ecs-pas-de-piste` | §3.9, §4, §12 |
| 33 | (second tour de la relecture complète d'`ecs-entretien`, 2026-11-29 : rien dans le code du lot ; **précise** le point 31 (b)) les deux copies des aides de test qui restaient dans des fichiers d'avant le lot prennent la source commune : le compte des lignes marquées de `tests/l4_world/step.rs`, la clé de `Gauge` de `tests/l3_world/shares.rs`, et les lectures de clé de `tests/l3_world/entities.rs` et `tests/l3_world/support.rs` (ces seules lignes sont au lot) ; l'aide commune est en deux fichiers, `tests/common/type_key.rs` et `tests/common/changed_rows.rs`, pour qu'aucun programme de tests n'inclue une fonction qu'il n'appelle pas. Correction relue par l'agent qui conduit (un défaut faible, hors du diff du lot). Lot : `ecs-entretien` | §12 |
| 34 | (conformité finale d'`ecs-entretien`, 2026-11-29 : « conforme après retouches », un majeur, trois mineurs ; **précise** les points 30 et 31) **(a) Le manuel dit comment le vidage se demande** : `docs/manual/deferred-changes.md` est au lot pour son passage sur les nœuds de vidage : ils ne rendent rien tant que le vidage n'est pas demandé (`World::set_trim_requested(true)`), l'exemple le montre, et le texte dit ce qu'un nœud d'entretien lié laisse libre (le changement du mode d'autorité) et ce qu'il retient (le changement des clés). **(b) Les fichiers, tels qu'ils sont** : le drapeau « vidage demandé » vit dans `src/entity/world.rs` (deux lignes de plus que le point 30 (e) ne nommait) ; la règle de bascule et « marquer une fois » vivent dans `src/storage/column.rs` (le plan nommait `src/storage/mod.rs`, que le lot ne touche pas) ; les imports de `tests/l7b_world.rs` écrits d'une seule façon sont au lot. **(c) À `essais-communs`** : l'aide de test qui lit la valeur d'un composant d'une entité existe en trois copies d'avant ce lot (`tests/l7b_world.rs`, `tests/l3_world/entities.rs`, `tests/l5_architectures.rs`) : une seule source. Lots : `ecs-entretien`, `essais-communs` | §3.9, §12 |
| 35 | (second tour de la relecture complète d'`ecs-pas-de-piste`, 2026-11-29 : aucun défaut grave ni moyen, quatre faibles ; **précise** les points 29 et 32, et **remplace** la phrase du point 29 « une échéance déjà posée garde son numéro de pas si la cadence change ensuite ») **(a) Une échéance en durée garde son instant jusqu'à ce qu'elle soit servie**, en pas fixe comme en pas variable ; le mode et l'ancre du moment disent comment on l'atteint : en pas fixe par le numéro du pas où cet instant tombe, calculé à la pose et **recalculé à chaque changement d'ancre ou de mode** (un changement de cadence, le retour du pas variable) ; en pas variable par l'instant du pas. Elle n'est donc jamais tardive à travers un changement de mode ou de cadence (écarté : garder le numéro de pas calculé à l'ancienne cadence : une demi-seconde demandée juste avant de passer du pas fixe au pas variable, à trente images par seconde pour soixante nominales, tombait après une seconde ; une durée posée à 120 pas par seconde tombait deux fois trop tard à 60). Une échéance en pas (`at`, `after`) reste un numéro de pas, quoi qu'il arrive. **En pas fixe, le plan d'un nœud à échéance et `World::next_deadline` ne lisent que le mot du pas** (une lecture, comme avant ce lot) ; en pas variable ils lisent les deux. **(b) Le changement de mode compte toujours comme un changement d'ancre** : le mode entre dans les mots comparés à l'ouverture d'un pas ; un pas variable qui échoue suivi d'un pas fixe à la même ancre convertit bien. **(c) Un abandon ne laisse aucune case en retard d'une conversion** : après un abandon, les cases rendues sont recalculées d'après le mode et l'ancre du monde ; ce coût n'est payé que sur le chemin de l'abandon. **(d) La conversion ne touche que les cases qui gardent un instant** : elle lit d'abord, et n'écrit que là. **(e) Le mot d'une cadence reste privé** : un type de `t3dd_base`, `AtomicRate` (`store(Rate)`, `load() -> Option<Rate>`, la comparaison au mot), garde le mot ; `Rate::to_bits` et `Rate::from_bits` ne sont plus publiques ; seule une vraie cadence, réduite et dans ses bornes, peut y entrer ; rien n'est recontrôlé sur le chemin de l'ancre. **(f) Une seule place lit les deux mots d'une case** (une méthode qui rend le premier pas où tourner ; deux méthodes pour demander un pas et un instant) ; la valeur « aucune échéance » est privée au module. Tests : `a_duration_set_under_a_fixed_step_is_kept_by_its_instant_when_the_step_turns_variable`, `a_duration_follows_a_change_of_rate`, `a_fixed_step_after_a_failed_variable_step_turns_the_instants_into_steps`, `an_abandoned_step_leaves_no_instant_behind_a_conversion`, `a_plan_under_a_fixed_step_reads_the_step_alone` (ou la preuve écrite, si un test ne peut pas le voir), `a_rate_of_zero_never_comes_out_of_its_word`. Lot : `ecs-pas-de-piste` | §3.9, §4, §12 |
| 36 | (décision du mainteneur, questionnaire du 2026-11-29 ; **remplace** l'amendement 5 point 6 pour les motifs, l'amendement 25 points 10, 14, 16, 18, 19 et 28 (a), et la suite que le point 19 laissait à décider ; **précise** l'amendement 2 point 6, l'amendement 3 point 7, l'amendement 5 point 2, l'amendement 6 point 3 et l'amendement 25 point 13) **les motifs de texte sont préparés à la compilation, par la dérivation ; la vérification d'un texte ne compile plus rien, ne garde rien d'une vérification à l'autre et ne réserve rien sur la pile.** **(a) La forme** : chaque motif devient, quand la crate qui l'écrit se compile, un automate déterministe sur les octets du texte, minimal, rangé en donnée statique : `TextPattern` (`t3dd_reflect`, `src/pattern.rs`), un type concret aux champs privés, qui tient le texte du motif tel qu'il est écrit ; la table des 256 valeurs d'un octet vers leur classe (`&'static [u8; 256]` : les octets que le motif ne distingue pas partagent une classe) ; la table des suivants (`&'static [u16]`, une ligne par état, une colonne par classe plus une dernière colonne « fin du texte », chaque rang déjà multiplié par la largeur d'une ligne, si bien que l'état suivant se lit à « état + classe », sans multiplication) ; l'état de départ ; la largeur d'une ligne. Deux états viennent toujours en tête : l'état mort (rang 0 : plus aucun chemin ne peut trouver le motif, il boucle sur lui-même) et l'état trouvé (rang égal à la largeur d'une ligne : le motif est trouvé, il le reste) ; tout autre état les suit. Le sens est celui d'aujourd'hui, mot pour mot : le motif est **cherché** dans le texte, ancré seulement par `^` et `$` ; la recherche peut partir de chaque position (l'automate reprend le départ à chaque octet tant que rien n'est trouvé) ; `^` ne passe qu'au tout début du texte, ce qui fait de l'état de départ un état à part ; `$` ne passe que par la colonne « fin du texte » ; une classe ou `.` sur des caractères au-delà de l'ASCII devient les suites d'octets UTF-8 qui codent exactement ces caractères (la technique des suites UTF-8 d'un intervalle de caractères), si bien qu'une recherche partie au milieu d'un caractère ne trouve jamais rien. **(b) Ce que paie la vérification** : par octet lu, une lecture de sa classe (qui ne dépend pas de l'état, donc hors de la chaîne de dépendance d'un octet à l'autre), une lecture dans la table des suivants, une addition et **une seule comparaison** (l'état est-il mort ou trouvé : ce sont les deux plus petits rangs) ; à la fin du texte, une lecture de la colonne « fin du texte ». Ni allocation, ni préparation, ni mémoire tenue entre deux textes, ni pile au-delà de son propre cadre (trois entiers) : la promesse tient à tout niveau d'optimisation, `opt-level = 0` compris (la limite du point 19 de l'amendement 25 tombe). Le temps est linéaire dans la longueur du texte en octets, quel que soit le motif ; aujourd'hui, chaque caractère décodé parcourait tous les chemins vivants du programme, après une compilation au premier motif rencontré et environ 4 Kio mis à zéro par parcours. Aucune panique possible à l'exécution, aucun `unsafe` : l'indexation vérifiée reste, une comparaison prévisible par octet. **(c) Les signatures** : `pub struct TextPattern` (`Clone`, `Copy`, `PartialEq`, `Eq` ; `Debug` n'écrit que le texte) ; `TextPattern::text(&self) -> &'static str` ; `TextPattern::matches(&self, text: &str) -> bool` (le motif est-il trouvé dans `text`) ; caché, pour l'expansion seulement : `TextPattern::from_tables(text: &'static str, classes: &'static [u8; 256], next: &'static [u16], start: u16, stride: u16) -> Option<TextPattern>`, fonction `const` qui contrôle les tables (une table de suivants non vide, multiple de la largeur, d'au plus `PATTERN_TABLE_ENTRIES_MOST` rangs ; chaque rang et le départ multiples de la largeur et dans la table ; chaque classe sous la colonne de fin ; les lignes des deux états de tête bouclant sur eux-mêmes) et rend `None` sinon ; `FieldDesc::pattern: Option<&'static TextPattern>` ; `FieldDesc::with_pattern(self, pattern: &'static TextPattern) -> Self` ; la macro `t3dd_reflect::text_pattern!("…")`, déclarative, qui passe `$crate` à une macro procédurale cachée de `t3dd_reflect_macros` (réexportée par `derive_support`) et rend un `&'static TextPattern` utilisable dans une constante. `#[reflect(pattern = "…")]` ne change pas d'écriture. `Admitted::Pattern` garde le texte (`&'static str`, par `TextPattern::text`). **(d) Une seule voie pour un motif, un seul vérificateur** : la dérivation et `text_pattern!` appellent la même fonction de `t3dd_reflect_macros`, qui lit le motif, le refuse s'il est hors du sous-ensemble ou trop grand, construit l'automate et écrit l'expression qui pose le `TextPattern` dans une donnée `static` (sa référence est prise dans la constante du descripteur ; le refus de `from_tables`, impossible pour une table qu'elle a écrite, arrêterait la compilation). Un descripteur écrit à la main prend son motif par `text_pattern!` ; aucun code du dépôt n'en écrit un hors des tests (cherché sur `develop` et sur les huit branches de lot ouvertes : `crates/t3dd_reflect/tests/reflection/types.rs`, `contract.rs`, `refusals.rs` et les tests de `src/bounds.rs`, rien d'autre) : la vérification en marche n'est gardée pour personne. **(e) Le refus, à la compilation** : un motif hors du sous-ensemble, ou trop grand, arrête la compilation sur le texte du motif, dans l'attribut du champ (le message nomme le champ) ou dans l'appel de `text_pattern!`. « Trop grand » veut dire : plus d'instructions, une fois les répétitions déroulées, que `reflect.pattern.program_capacity` (le message nomme le réglage, sa valeur compilée et sa variable) ; plus de 65 535 intervalles en tout dans ses classes (un rang d'intervalle tient sur 16 bits) ; ou un automate dont la table dépasse 65 536 rangs (`PATTERN_TABLE_ENTRIES_MOST`, `Fixed (structure)` : un rang tient sur 16 bits), quelle que soit la valeur du réglage ; la construction de l'automate s'arrête dès que cette limite est passée (le refus d'une boucle plus longue qu'un saut relatif est retiré, hors d'atteinte : accordé par l'amendement 31 point 46). **(f) Ce qui disparaît** : la compilation en marche et sa mémoire (`CompiledPattern` et son programme à l'exécution, `Search`, `Threads`, le trait `PatternCache`, `KeptPatterns`, `LazyKeptPatterns`, `PatternTable` et la table de motifs gardée en boîte par `ReaderStacks`, `check_bounds_with`, le paramètre de mémoire des motifs de `check_text` et des parcours de `bounds.rs`) ; la place de pile (`PATTERN_STACK_BYTES`, son contrôle à la compilation, son refus et ses textes) ; le constructeur de textes à la compilation, qui ne servait qu'à ces refus (`Refusal`, `PATTERN_ROOM_TEXT`, `PATTERN_TOO_BIG_TEXT`, le texte `TOO_COMPLEX` d'`error.rs`) ; les fonctions publiques `pattern_matches` et `pattern_is_supported`, et l'énumération publique `PatternError`, qui devient privée à `t3dd_reflect_macros` ; **trois des quatre réglages de build** : `reflect.pattern.kept_on_stack` et `reflect.pattern.stack_room_bytes` (ils ne réglaient que la pile d'une vérification), `reflect.pattern.interval_capacity` (il ne taillait qu'un tableau de la vérification ; dans la dérivation, les intervalles d'une classe ne coûtent rien à l'exécution et sont bornés par la longueur du motif et par leur rang sur 16 bits, la borne haute d'aujourd'hui), avec leurs constantes publiques (défaut, bornes, valeur compilée) et leurs trois lignes du tableau des réglages de l'amendement 25 ; **les deux codes d'erreur** `ecs.reflect_pattern_unsupported` et `ecs.reflect_pattern_too_complex` et leurs variantes de `ReflectError` (amendement 5 point 2), qui n'ont plus de chemin : un motif refusé ne compile pas ; dans la façade, les trois réglages de l'ensemble `reflect.pattern` et le contrôle croisé « pile d'un fil et place d'un motif » (`core.md` amendement 25 points 12 et 16 (g) ; `ordonnanceur.md` amendement 27 points 2 et 9 (a)) : chaque pile reprend son défaut déclaré, qu'elle valait déjà aux valeurs par défaut (2 Mio, 1 Mio, 256 Kio, contre 128 Kio pour « borne basse plus place »). **(g) Ce qui reste** : `reflect.pattern.program_capacity`, même clé, même variable, même défaut (256), même borne basse (16), borne haute 4 096 portée par `PATTERN_PROGRAM_CAPACITY_MAX` (accordé par l'amendement 31 points 41 et 46) ; lu par la dérivation seulement, il borne le travail de la compilation d'un motif et la taille qu'un motif peut avoir ; rien à l'exécution n'en dépend. Sa déclaration (clé, variable, défaut, bornes, par `build_setting!`) et les constantes de la forme des tables (les deux états de tête, la colonne de fin, la largeur d'un octet, `PATTERN_TABLE_ENTRIES_MOST`) vivent dans un seul petit fichier de `t3dd_reflect`, `src/pattern_tables.rs`, que `t3dd_reflect_macros` compile par `#[path]` à la place de `pattern_syntax.rs` : la dérivation écrit les tables et la vérification les lit selon une seule définition, sans code mort dans aucune des deux crates. `t3dd_reflect` publie toujours `PATTERN_PROGRAM_CAPACITY` et ses constantes de défaut et de bornes, que la façade lit. Un seul réglage restant et rien à l'exécution qui en dépende : « tout à `least` » et « tout à `most` » compilent (`workspace.md` amendement 22 point 1, réglé pour `t3dd_reflect`). **(h) Ce qui ne change pas** : le sous-ensemble des motifs (sa syntaxe, ses échappements, ses refus, la liste d'`unsupported_patterns_are_refused`) et le verdict de chaque vérification sur chaque texte, mot pour mot ; l'ordre des contrôles d'un texte (sa forme de clé, sa longueur, puis son motif) ; les descripteurs publiés : le catalogue et le schéma d'une commande écrivent toujours le motif en texte, l'empreinte de forme n'en dépend pas. Seule la mesure de « trop grand » change (point (e)) : la limite des intervalles monte à la borne haute d'aujourd'hui, et un automate de plus de 65 536 rangs est refusé ; aucun motif du dépôt n'en approche (le plus grand tient en une dizaine d'états). **(i) Le compilateur n'a qu'une source**, dans `t3dd_reflect_macros`, sous `src/pattern/` : la lecture du motif et son programme d'instructions (repris de `pattern_syntax.rs` tel quel, ses tableaux devenus des vecteurs bornés par le réglage) ; les suites UTF-8 d'une classe ; la construction de l'automate par ensembles d'états, sa minimisation par raffinement de partition, la fusion des octets en classes et le classement des états (morts et trouvés en tête) ; l'écriture de l'expression. `t3dd_reflect` ne garde que la recherche. Aucune dépendance neuve, aucune bibliothèque d'expressions régulières (amendement 2 point 6). **Le coût à la compilation**, par champ à motif : la lecture, le déroulement (au plus `program_capacity` instructions), la construction de l'automate (au plus 65 536 rangs, chacun calculé sur un ensemble d'au plus `program_capacity` instructions : au plus de l'ordre de 16 millions d'opérations au défaut, pour un motif pathologique), la minimisation, et l'écriture d'une chaîne d'octets (les 256 classes, un seul jeton) et d'une liste de rangs ; pour les motifs du dépôt, quelques états et bien moins d'une milliseconde par motif (estimé, non mesuré). Le programme livré perd le compilateur et la recherche d'aujourd'hui, et gagne par motif 256 octets plus deux octets par rang (quelques centaines d'octets pour un motif du dépôt). **(j) Écarté** : garder la compilation en marche pour les seuls descripteurs écrits à la main (deux vérificateurs, et la place de pile resterait) ; ranger le programme d'instructions et le simuler comme aujourd'hui (l'état des chemins revient sur la pile ou dans une allocation, et le coût par caractère grandit avec le motif) ; une table à 256 colonnes sans classes d'octets (elle économise une lecture par octet, mais cette lecture est hors de la chaîne de dépendance, contre une table des dizaines de fois plus grande qui chasse les autres du cache) ; un automate sur les caractères (un décodage UTF-8 et une recherche de classe par caractère) ; deux largeurs de rang, 8 et 16 bits, selon la taille de l'automate (un choix de plus à chaque appel pour des tables déjà de quelques centaines d'octets) ; une bibliothèque d'expressions régulières, `regex-automata` en tête (sa syntaxe et son sens ne sont pas ceux des motifs de JSON Schema, sa recherche entrerait dans chaque jeu livré, ses rangs font 32 bits) ou une crate qui écrit une table à la compilation (même écart de sens, dépendance de plus) ; un compilateur en fonction `const`, évalué dans la crate qui écrit le motif (la taille du résultat devrait être connue avant, donc un type générique ou deux passes, l'évaluation à la compilation est lente, et le refus ne montrerait pas le champ) ; un automate déroulé sur tous ses états à la fois par instructions vectorielles (gagnant sur de longs textes, perdant sur les noms courts qu'on vérifie, et propre à chaque jeu d'instructions, contre l'égalité des plateformes). **(k) Tests**, chacun garde une règle. Dans `t3dd_reflect_macros` : `the_automaton_gives_every_verdict_of_the_search` (le verdict d'aujourd'hui, mot pour mot : la recherche actuelle, gardée dans le seul module de test comme référence, et l'automate rendent le même verdict pour chaque motif d'un corpus, celui des tests d'aujourd'hui plus `$^`, `^$`, le motif vide, une alternative dont une branche finit par `$`, `.`, une classe niée, `\s`, `\S`, et pour chaque texte jusqu'à une longueur fixée par le test, sur un alphabet qui mêle ASCII, caractères de deux, trois et quatre octets, les quatre fins de ligne et des espaces de `\s` hors ASCII) ; `unsupported_patterns_are_refused` (le sous-ensemble : la liste d'aujourd'hui, inchangée) ; `a_pattern_fills_its_program_capacity` (la limite du réglage à sa valeur compilée, par un motif dont l'automate reste petit, une répétition de zéro à n d'un caractère sans ancre) ; `an_automaton_past_its_table_is_refused` (la limite de 65 536 rangs, sur la construction de l'automate directement, quelle que soit la capacité compilée) ; `special_states_come_first_and_the_automaton_is_minimal` (la forme des tables ; un motif connu a son nombre d'états minimal) ; `the_same_pattern_gives_the_same_tables` (deux expansions du même texte donnent des tables égales) ; `a_refusal_names_the_field_and_the_setting_to_raise` ; `the_program_capacity_keeps_its_key_default_and_bounds` et `a_refused_build_setting_says_its_variable_and_bounds` (repris pour le seul réglage restant). Dans `t3dd_reflect` : `patterns_search_like_json_schema`, `classes_and_repetitions` et `no_exponential_search` (mêmes assertions, mêmes textes, motifs écrits par `text_pattern!`) ; `walks_checks_and_names_allocate_nothing` (inchangé) ; `a_check_fits_a_small_stack` (une vérification au pire du corpus sur un fil de 32 Kio, constante du test : la moitié de la plus petite pile que l'ordonnanceur admet, 64 Kio, borne basse de `task.stack_bytes.*`) ; `tables_out_of_their_bounds_are_refused` (`from_tables` rend `None` pour chaque contrôle du point (c)) ; `a_hand_written_descriptor_takes_a_compiled_pattern` ; `a_catalog_writes_the_pattern_as_its_text` ; deux refus à la compilation dans `src/derive_refusals.rs`, `text_pattern_outside_the_subset_refused` et `text_pattern_too_big_refused`. **Tombent** : `a_compiled_pattern_checks_many_texts`, `kept_patterns_and_the_stack_room_keep_their_keys_defaults_and_bounds`, `stack_bytes_are_those_of_the_types`, `patterns_that_outgrow_their_room_are_refused`, `patterns_that_outgrow_their_room_stop`, `more_patterns_than_kept_keep_their_verdict`, `build_settings_refuse_a_value_outside_their_bounds` pour sa part des intervalles, `a_check_prepares_its_patterns_only_at_the_first_one`, `a_check_at_its_worst_fits_the_stack_room_of_its_build`, `a_pattern_too_big_says_so`, `a_pattern_too_big_names_the_settings_to_raise` (le test d'`error.rs`, et celui de l'expansion devient `a_refusal_names_the_field_and_the_setting_to_raise`), la part « motif hors du sous-ensemble » de `refusals.rs` et du test de `check_text` ; le test qui comptait les recherches d'un texte trop long garde sa règle (la longueur est refusée avant le motif) par le refus rendu ; dans la façade et l'ordonnanceur, `a_stack_under_its_bound_plus_the_pattern_room_is_refused_at_the_write`, `the_default_stacks_hold_the_pattern_room` et `the_default_stacks_hold_the_pattern_room_at_every_build_value`. **(l) Fichiers** : `crates/t3dd_reflect/**`, `crates/t3dd_reflect_macros/**`, `docs/manual/reflection.md` (un descripteur écrit à la main prend son motif par `text_pattern!` ; le refus d'un automate trop grand) ; exceptions, ces seules lignes : dans `crates/t3dd_settings/src/registry/engine.rs` et `src/commands/search.rs`, les deux variantes retirées et le texte du motif ; dans `crates/t3dd_command/src/schema.rs`, le texte du motif écrit au schéma ; après la fusion de `core-L7a` : `crates/t3dd_engine/src/settings/build.rs` (l'ensemble `reflect.pattern` réduit à `program_capacity`, sa raison de prise d'effet : « la dérivation compile chaque motif quand sa crate se compile »), `crates/t3dd_engine/tests/l7a_host.rs` (les trois réglages retirés de la liste des réglages de build, et le test de la pile), `crates/t3dd_tasks/src/commands/settings.rs` (la place d'un motif, `stack_default`, les deux contrôles d'ensemble et leurs deux tests ; les défauts des piles redeviennent leurs constantes `Setting default`, et leurs descriptions ne parlent plus de la place). Le §3.14, le §4 (`FieldDesc::pattern`, `ReflectError`), le §9 (le tableau des réglages ; au tableau des constantes gardées en dur, `PATTERN_TABLE_ENTRIES_MOST`, la largeur d'un octet, les deux états de tête, chacune avec sa sorte ; `PATTERN_LOOP_MOST` et `PATTERN_INDEX_LIMIT` retirées, accordé par l'amendement 31 points 41 et 46) suivent. C-10 et C-11 : sans objet (aucune image ; une vérification de texte a lieu dans une commande ou à la lecture d'un document, pas à chaque image). Toutes les plateformes à égalité : des tables d'octets et une boucle scalaire, rien de propre à un processeur ni à un système, la même chose sur une cible de 32 bits et sur le web. Lot : `reflect-motifs-a-la-compilation` | §3.2, §3.14, §4, §9, §14 |
| 37 | (corrections du second tour d'`ecs-pas-de-piste`, 2026-11-29 : ce que l'auteur a dû choisir ; **précise** le point 35) **(a) La case d'échéance garde trois mots** : le pas demandé (`at`, `after`), l'instant demandé (`after_duration`, dans les deux modes) et **le pas dû**, dérivé des deux autres, seul mot que lisent en pas fixe le plan d'un nœud et `World::next_deadline` ; avec deux mots, le pas d'une durée plus proche effaçait le pas demandé, qui devenait tardif au changement de cadence suivant. En pas fixe, le pas dû est le plus petit du pas demandé et du pas où tombe l'instant ; en pas variable, il vaut la marque « comparer l'instant » tant qu'un instant attend, et un pas demandé à zéro prend le même chemin et reste juste. La case passe de 16 à 24 octets, sur une même ligne de cache ; `at` et `after` écrivent deux mots au lieu d'un ; l'ouverture d'un pas variable fait une lecture au lieu de trois lectures et trois écritures. **(b) `AtomicRate`** offre `empty`, `store`, `clear`, `load`, `holds` et `is_empty` ; le mot est vidé sous un pas variable, si bien que le premier pas fixe compte toujours comme un changement (point 35 (b)). **(c) `tick_after_duration` part** : plus rien dans le moteur ne l'appelle depuis que la case garde l'instant et que `first_tick_from` convertit ; la fonction, son réexport par `t3dd_frame` et ses essais sont retirés par ce lot (rien de mort, DEC-131), et la signature que cet amendement citait tombe. **(d) Le recalcul après un abandon (point 35 (c)) est une garantie** : l'auteur n'a trouvé aucun chemin où un abandon rend une case prise dans un autre mode, hors la retenue d'une porte fermée, déjà couverte ; le recalcul reste, payé sur le seul chemin de l'abandon, le mode du monde lu une fois par abandon, et son essai le garde. Lot : `ecs-pas-de-piste` | §3.9, §4, §12 |
| 38 | (troisième tour de la relecture complète d'`ecs-pas-de-piste`, 2026-11-29 : aucun défaut grave ni moyen, deux faibles, un essai ; **précise** les points 35 et 37) **(a) Une case qui revient dans un graphe préparé de nouveau est recalculée** : la préparation d'un graphe recalcule chaque case d'échéance qu'elle déclare, d'après le mode et l'ancre du monde, lus une fois ; un système retiré d'un graphe puis remis après un changement de cadence ne garde pas un pas dû calculé à l'ancienne cadence (écarté : un minuteur en retard une fois, d'une demi-seconde, après un module éteint puis rallumé pendant un passage de 120 à 60 pas par seconde). Le coût n'est payé qu'à la préparation. **(b) La case tient sur une ligne de cache** : son type est aligné pour que ses trois mots ne soient jamais à cheval sur deux lignes (24 octets de plus par système qui demande un rappel) ; le point 37 (a) le disait sans que rien le tienne. **(c) Essais** : `a_fixed_step_after_a_failed_variable_step_turns_the_instants_into_steps` gagne le cas « un pas fixe, un pas variable qui échoue, de nouveau un pas fixe à la même ancre », qui seul voit un mot de cadence jamais vidé ; un essai garde le point (a). **(d) Retouches** : un seul décodeur du pas dû ; l'ouverture d'un pas des essais par une aide commune ; une constante d'essai nommée pour ce qu'elle fait. Lot : `ecs-pas-de-piste` | §3.9, §12 |
| 39 | (conformité courte de `reflect-motifs-a-la-compilation`, 2026-11-29 : conforme après retouches, un majeur, huit mineurs ; **précise** le point 36) **(a) La limite des cases de table se compte pendant la construction, avant la réduction** : un motif dont l'automate dépasse 65 536 cases avant d'être réduit est refusé à la compilation, même si sa table réduite serait petite (remplace, au point 36 (h), l'idée que la limite porte sur la table livrée) ; compter après la réduction demanderait de bâtir d'abord une table sans borne ; le message et le manuel le disent, avec un exemple juste ; aucun motif du dépôt n'en approche. **(b) Le motif vit dans un `static` posé dans un bloc `const`** : c'est la forme que la dérivation produit ; une seule donnée par motif, un refus arrête la compilation. **(c) Les essais tiennent à toute valeur de `reflect.pattern.program_capacity`** (`workspace.md` amendement 22 point 2) : le corpus qui compare les deux vérificateurs prépare ses motifs à une capacité fixe, pas à celle du réglage ; `tools/check.sh build-settings` passe pour les deux crates, au plus bas puis au plus haut. **(d) Une seule boucle de recherche** : la lecture d'un texte dans les tables est une fonction du fichier que les deux crates partagent ; `TextPattern::matches` l'appelle, et le corpus de la crate des macros appelle la même, si bien que l'essai garde la recherche livrée. **(e) Retouches** : un essai du texte de chaque refus (la table, les intervalles ; la boucle retirée, accordé par l'amendement 31 point 46) ; un renvoi de documentation juste ; aucun numéro de point ni histoire du lot dans les commentaires ; les lignes à la largeur de la page. Lot : `reflect-motifs-a-la-compilation` | §3.4, §4, §12 |
| 40 | (premier tour de la relecture complète de `reflect-motifs-a-la-compilation`, deux zones, 2026-11-29 : aucun grave ni moyen, neuf faibles, un essai ; **précise** le point 36) **(a) La borne haute de `reflect.pattern.program_capacity` est un choix, pas une limite de structure** : la dérivation range ses instructions dans une liste ordinaire, plus rien ne les désigne sur 16 bits. `PATTERN_PROGRAM_CAPACITY_MAX` (4 096 ; accordé par l'amendement 31 points 41 et 46) porte donc la phrase d'une borne de réglage, avec sa vraie raison : elle borne le travail et la mémoire de la compilation d'un motif. La dérivation lit le réglage pour borner un motif ; la crate de la réflexion le lit aussi, pour publier la valeur compilée : les commentaires le disent ainsi. **(b) Aucun motif ne fait planter la compilation** : le motif se lit sans récursion, avec la liste des groupes ouverts ; un motif imbriqué de milliers de groupes reçoit le refus ordinaire, qui montre le champ. Un compte de répétition plus grand que ce que le type sait compter reçoit le refus du compte, pas un autre. **(c) Les refus disent vrai** : le refus « hors du sous-ensemble » liste tout ce qui est admis, dont les échappements `\n`, `\r`, `\t`, `\f`, `\v` et, dans une classe, `\-` ; le refus « trop d'instructions » ne conseille de monter le réglage que s'il est sous sa borne haute, sinon il dit de simplifier le motif. **(d) Le coût de la compilation** (DEC-080) : la construction de l'automate n'alloue pas à chaque pas (ses tampons sont pris une fois et réemployés) et garde ses états sur le plus petit entier qui suffit ; à la borne haute du réglage, un motif refusé l'est sans prendre des secondes ni des gigaoctets. **(e) Essais et textes** : `a_walk_checks_nothing_past_its_first_refusal` prouve de nouveau l'arrêt au premier refus (un compte réservé aux essais), ou prend le nom de ce qu'il prouve ; `a_catalog_writes_the_pattern_as_its_text`, qui refait ce qu'un autre essai tient, part ; la taille d'essai d'une petite pile ne recopie plus à la main la borne d'un réglage d'une autre crate ; le manuel dit « au réglage par défaut » là où un exemple en dépend ; un essai tient une table à sa plus grande taille dans une constante. Lot : `reflect-motifs-a-la-compilation` | §3.13, §12 |
| 41 | (arrêt de l'auteur de `reflect-motifs-a-la-compilation` sur le point 40 (d), 2026-11-29 ; **remplace** la borne haute de `reflect.pattern.program_capacity` partout où ce design l'écrit, et **corrige** le point 40 (a)) **(a) La borne haute de `reflect.pattern.program_capacity` descend de 65 536 à 4 096.** Constat de l'auteur (pas une mesure publiée) : les moyens du point 40 (d) faits (tampons réutilisés, plus petit entier), un motif écrit pour grossir prend encore environ 2 Go et des secondes à 65 536, parce que le travail et la mémoire de la construction croissent comme le produit que le point 36 (i) compte, et qu'aucun choix d'entier ne change ce produit ; à 4 096 le pire tombe vers 0,2 Go et le travail est divisé par seize. Le défaut (256) et la borne basse (16) ne changent pas ; aucun motif du moteur n'approche 4 096 instructions ; un projet qui en veut plus simplifie son motif, et le refus le dit. L'étape `build-settings` de `tools/check.sh` essaie le réglage à 16 et à 4 096. Écartés : un budget de construction avec un refus de plus (un second réglage pour la même chose) ; des états compressés (quatre fois moins de mémoire, le même temps). **(b) Une seule constante porte la borne** : `PATTERN_PROGRAM_CAPACITY_MAX` a la valeur et la phrase d'une borne de réglage (`Setting bound`) ; `PATTERN_INDEX_LIMIT` disparaît (son seul lecteur était un essai de la dérivation, qui lit la borne) : `dev.settings_coverage.check` n'a plus de constante non rattachée. **(c)** À la borne haute, un motif de milliers d'alternatives décale le programme à chaque `|` : avec (a), ce travail reste borné (de l'ordre de 4 096 au carré) ; rien d'autre à faire. Le manuel, les messages de refus et les essais aux deux bornes suivent. Lot : `reflect-motifs-a-la-compilation` | §3.13, §9, §12 |
| 42 | (demandé par `core.md` amendement 25 point 75) `World::insert_settings_copy(&mut self, copy: Box<dyn SettingSetValue>) -> Result<(), EcsError>` (refuse un ensemble déjà là) et `World::remove_settings_copy(&mut self, set: &'static SettingSetDecl) -> bool`, hors d'un pas (le lot de service) ; la lecture d'une copie absente rend `None`, comme aujourd'hui pour un ensemble inconnu. Coût : rien sur un pas. Essai : `a_settings_copy_is_inserted_and_removed_out_of_a_step`. Lot : `copies-modules` | §3.10 |
| 43 | (demandé par `frame.md` amendement 21 point 3 : l'arrêt 4 du troisième auteur de `frame-L4`, 2026-11-29 ; **précise** le §3.12, « Téléportation » et « La propagation ») **Un saut marque toujours le placement global.** La propagation marque `GlobalPlacement` d'une ligne dont le bit de saut dit « a sauté » (la valeur `Placement::DECL.switched_off_at_birth`), même quand la valeur ne change pas : la marque est posée par la même sélection sans branche que la comparaison (la marque prend la version si la valeur diffère ou si la ligne a sauté). L'extraction voit ainsi chaque saut, même sur place, et l'efface ; un bit resté posé ne fait plus prendre pour un saut le mouvement suivant. Le bit se lit dans le bloc de `Placement` que la propagation emprunte déjà : aucun accès de plus. Une suite de lignes sans saut ne paie rien par ligne (un mot de bits comparé par 64 lignes). Essai : `a_jump_in_place_marks_the_global_placement` (un saut sans déplacement marque la ligne une fois, valeur inchangée ; sans saut, rien n'est marqué). Lot : `ecs-L7c`, qui remet le sens du bit, dans ses fichiers de la propagation | §3.12 |
| 44 | (signalé par l'arrêt 2 du troisième auteur de `frame-L4`, 2026-11-29 ; **précise** le §3.6 et le §3.7) **Une lecture qui n'a jamais lu voit toutes les lignes.** Un monde qui n'a jamais joué de pas marque tout à la version 0 (`World::version`) ; un lecteur filtré par changement dont la version vue est 0 (la première passe d'un système : `since` vaut 0 quand `seen.last` est vide) ne gardait que les marques après 0, et ne voyait jamais une entité née avant le premier pas et jamais changée. Règle : un passage de requête dont `since` vaut 0 ne filtre pas par changement ; le filtre est sauté une fois pour le passage, jamais testé par bloc ni par ligne ; les accès à commutateur gardent leur `marked_since`. C'est ce qu'attend une première passe : tout lui est neuf. Coût : une comparaison par passage ; rien sur un passage ordinaire. La publication de `frame.md` n'en dépend pas (`frame.md` amendement 21 point 1). Essai : `a_first_pass_sees_rows_born_at_version_zero`. Lot neuf **`ecs-premiere-lecture`** : `crates/t3dd_ecs/src/query/walk.rs` (et `filter.rs` si le saut du filtre s'y pose), son essai ; hors du chemin de la première fenêtre | §3.6, §3.7 |
| 45 | (demandé par `frame.md` amendement 21 point 13 : conformité de l'amendement 21, majeur B ; **précise** le §3.6, « Le journal de structure ») **Le journal range aussi ses sorties à part.** Chaque enregistrement d'une destruction ou du retrait d'un composant s'écrit en plus dans une seconde suite du journal. Elle a le même format de 16 octets, se segmente par pas comme la première et se garde sur la même fenêtre (`ecs.log.retained_ticks` ; `ecs.log.max_bytes` compte les deux suites), avec la même règle du trou. Le nœud d'application qui écrit une sortie pose aussi, dans un atomique du stockage, la version de la dernière sortie. `StorageShare::removals_since(since, f) -> Result<LogRead, EcsError>` (et `World::removals_since`) lit d'abord cet atomique. Sans sortie après `since`, il rend tout de suite, sans emprunter le journal ; sinon, il n'appelle `f` que pour les sorties. Un emprunt refusé rend `Busy`, comme `log_since`. Coût : à l'application, 16 octets de plus par sortie, rien pour une création, un ajout ou un lien ; à la lecture, une lecture atomique, puis une passe sur les seules sorties. Une naissance de masse ne coûte rien à un lecteur des sorties. Lecteurs : la publication de `frame.md`, et les modules qui rendent une ressource liée à une entité détruite (Q-3). Essais : `removals_since_skips_births`, `removals_since_reads_one_word_without_removal`, `removals_since_reports_a_gap`, `removals_allocate_nothing_once_warm`. Lot neuf **`ecs-journal-sorties`** : `crates/t3dd_ecs/src/change/log.rs`, `crates/t3dd_ecs/src/change/step.rs` (les deux fonctions), `tests/journal_sorties_*.rs`, une ligne de `docs/manual/` sur les sorties ; aucun lot en vol connu sur ces fichiers, à vérifier au lancement | §3.6, §4, §6 |
| 46 | (2026-11-30 ; écrit par l'architecte, validé par DEC-233 après sa conformité ; accord de défaut, relecture complète du lot `reflect-motifs-a-la-compilation` ; **précise** les points 36 et 41) **(a) La borne haute 4 096 est un accord de défaut, pas un retrait.** Le point 41 l'a décidée pour le travail et la mémoire de compiler un motif (un motif écrit pour grossir : environ 2 Go et des secondes à 65 536, vers 0,2 Go à 4 096). 65 536 venait d'un rang d'instruction sur 16 bits, qui n'existe plus. Le défaut reste 256 ; le plus long motif du dépôt fait 42 instructions ; seul un build qui posait le réglage entre 4 097 et 65 536 s'arrête, sur le message qui dit les bornes. Accordés en place : le tableau des réglages (§9), l'amendement 25 point 13, les points 36 (e), (g) et (l), 39 (e) et 40 (a). **(b) Le refus d'une boucle trop longue est retiré** : un saut va d'une instruction à une autre du même programme, sa portée ne dépasse donc jamais la taille du programme, au plus 4 096, sous les 32 767 qu'atteint un saut relatif sur 16 bits ; aucun build ne l'atteint. Une assertion à la compilation de `t3dd_reflect_macros` tient `PATTERN_PROGRAM_CAPACITY_MAX <= i16::MAX` : monter la borne au-delà arrête la compilation de la dérivation au lieu de rouvrir un refus caché. La conversion du saut reste faillible (aucune panique) et rend le refus de la place du programme (`Program`). Retirés : la variante `PatternError::Span`, son texte de refus, la constante `PATTERN_LOOP_MOST`, la part « boucle » de `each_refusal_says_what_to_write`, qui prend la capacité à la borne haute au lieu de `usize::MAX`. **(c) Un seul refus pour un rang de 32 bits** : le passage d'un rang à un index et le rang d'un nouveau nœud d'un arbre d'octets ne peuvent échouer sur aucun hôte de macro ; si l'un échouait, ce serait par la taille des classes (les nœuds suivent les intervalles ; un rang d'instruction, au plus 4 096, tient dans tout `usize`) : les deux rendent `Intervals`, et le commentaire du passage le dit. Coût : rien à l'exécution, rien de mesurable à la compilation. Lot : `reflect-motifs-a-la-compilation` | §3.14, §9 |

**Amendement 32 (2026-11-30, validé par DEC-233 et DEC-270 après sa conformité)** : ce que la réponse du mainteneur à la question 11 de `commandes.md` (DEC-270 : une action qui ne peut pas s'annuler est permise, avec un avertissement et un accord ; **là où garder de quoi revenir coûte peu, le moteur le garde**) et la règle de `commandes.md` amendement 43 (points 60, 62, 67, 69, 73 : toute commande qui retire ou remplace quelque chose qui existe est marquée destructrice et déclare son retour, `way_back`, ou la marque « ne peut pas être annulée ») demandent à ce design ; avec la troisième conformité de ces amendements (M2, M3). Il balaie la colonne « Destructrice ? » du §9 ; **ce point fait foi pour la colonne**, que le lot qui déclare chaque commande écrit dans sa déclaration. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | **Les retours qui coûtent peu sont la règle** (DEC-270 ; M2 de la troisième conformité). Une commande qui remplace **une valeur ou une paire** rend dans son résultat **ce qu'elle a remplacé**, et se déclare `undone_by` elle-même, avec ces arguments : (a) `component.set` : la valeur d'avant (du champ ou du composant visé), `undone_by = "component.set"` ; (b) `world.resource.set` : la valeur d'avant, `undone_by = "world.resource.set"` ; (c) `entity.relation.remove` : la paire retirée et sa charge, `undone_by = "entity.relation.add"` ; (d) `entity.relation.add` sur un type `targets = "one"` qui remplace une paire : la paire remplacée et sa charge, `undone_by = "entity.relation.add"` (sans paire remplacée, la commande n'ajoute que : pas destructrice pour cet appel, et son résultat le dit) ; (e) `entity.set_parent` : le parent et le rang d'avant, `undone_by = "entity.set_parent"` ; (f) `component.remove` **sur une entité** : sa ligne rend déjà la valeur retirée ; `undone_by = "component.add"` avec cette valeur ; (g) `component.add` sur un composant déjà présent, s'il remplace sa valeur `[à vérifier au départ du lot : remplace ou refuse]` : la valeur d'avant, `undone_by = "component.set"`. **Le coût** : la valeur d'avant est lue au moment où la commande la remplace (elle est déjà sous la main : l'écriture la touche), et écrite dans le résultat de la commande, qui part au point d'entrée hors de la frame, par la réflexion, comme la valeur effective relue que ces commandes rendent déjà ; **ce qu'elle coûte vraiment** (point 4, m1 de la quatrième conformité) : ces commandes ne sont pas `alloc_free` ; elles rendent déjà la valeur effective relue après application ; la valeur d'avant coûte au plus autant (une seconde valeur du même type, copiée par la réflexion dans le résultat), comptée comme `commandes.md` §6 compte les allocations d'une commande qui n'est pas `alloc_free` à la frontière ; aucune n'est sur le chemin chaud d'un pas (les systèmes du jeu n'appellent pas ces commandes avec un résultat rendu : rien pour eux). **Essais** : `set_way_back_round_trips` (pour (a), (b), (e) : appliquer, rappeler l'appel que rend `way_back`, les empreintes du monde reviennent), `relation_way_back_round_trips` ((c), (d)), `component_remove_way_back_round_trips` ((f)), `way_back_values_allocate_no_more_than_the_effective_value` (les allocations comptées d'un appel avec la valeur d'avant sont au plus le double de celles de la valeur effective seule) | §9 |
| 2 | **Les marques** (`no_way_back`, sans `loses_work` : le monde vivant d'une piste, une partie en cours ou de test ; ce qu'une personne a fait vit dans le document de scène, qui a ses pas) : `entity.destroy` (une entité détruite ne revient pas avec son handle, ses références tombent), `entity.destroy`, `component.add` et `component.remove` **en forme par filtre** (des milliers de lignes : garder leurs valeurs n'est pas un retour qui coûte peu), `entity.move {mode: "move"}` (les handles changent de monde), `world.rollback.photo.restore` (le monde d'après la photo ; une photo complète du monde courant, prise avant, coûterait un monde : `world.rollback.photo.create` est le chemin pour qui veut revenir, à la demande), `world.rollback.photo.remove` (la photo gardée). `world.rollback.photo.create` : n'ajoute que ; si la borne des photos est atteinte et qu'elle retire la plus ancienne `[à vérifier au départ du lot]`, la marque aussi. **Ne sont pas destructrices** : `entity.create`, `world.event.add`, `entity.move {mode: "copy"}` (elles ajoutent), `component.enable` et `component.disable`, `system.enable` et `system.disable` (des jumelles qui remettent exactement), les `observe` | §9 |
| 3 | **Le lot** : **`ecs-L8`** (commandes ; pas fusionné au commit `89f5f747` : seul `ecs-L8a` l'est), qui déclare ces commandes, les déclare avec leur `way_back` et leurs marques, et remplit les valeurs d'avant ; **dépendance en plus** : `commandes-destruction-annulable` (le champ `way_back`, `commandes.md` amendement 43 point 74) ; **critère de fin complété** : les essais du point 1, et `destroy_with_way_back_round_trips` de `commandes.md` joué sur ses exemples | §14 |
| 4 | (**quatrième conformité du 2026-11-30, mineur 1, juste** : le « tampon de résultat de la frontière » que le point 1 citait n'existe pas dans `commandes.md` ; une commande qui n'est pas `alloc_free` peut allouer à la frontière, et ses allocations sont comptées, §6) Le coût du point 1 est accordé en place : la valeur d'avant coûte au plus ce que coûte déjà la valeur effective rendue, comptée comme le dit `commandes.md` §6 ; l'essai devient `way_back_values_allocate_no_more_than_the_effective_value` | §9 |

**Amendement 33 (2026-12-02, écrit par l'architecte, validé par DEC-233 après deux lectures de sa conformité)** : accord de défaut. Relevé par l'auteur du lot `commandes-L3-second-temps` en écrivant les essais de `commandes.md` amendement 43 point 88 (g) (compte rendu `.claude/worktrees/comptes-rendus/relectures/commandes-L3-second-temps-points-87-88-auteur-2026-12-02.md`) : **aucune liste de choix non vide ne s'écrit dans un réglage**, ni par une commande, ni par un fichier, ni par `--set`. Le défaut est du **contrat de la réflexion** (quel élément d'une liste le lecteur fait de la valeur lue), d'où cet amendement ici ; son pendant côté réglages est `reglages.md` amendement 25. Il **précise et étend** l'amendement 2 point 11 ; **aucune promesse n'est retirée** (DEC-264) : un composé donné par une table sans valeur de départ reste refusé, une liste qui prête ses éléments les écrit en place comme avant pour tout ce qui n'est pas un texte, et `SettingList` garde sa forme (`reglages.md` amendement 3 point 10 ; se lit, depuis le point 3 (a) remplacé en place en brouillon : la version publiée garde la sienne, `SettingValue::List(Box<[SettingValue]>)`, et le champ tient ses éléments dans un `Vec` exact hors de la lecture). **Retouché le 2026-12-02 après sa conformité** (`.claude/worktrees/comptes-rendus/conformite/reglages-listes-de-choix-conformite-2026-12-02.md` : à retoucher, trois majeurs, neuf mineurs, rien pour le mainteneur ; en brouillon de même) : le coût de `SettingList` corrigé au premier temps (point 3, M1), les fautes des essais (point 5, M3, m4, m5), l'option vide (points 1 et 5, m1), le défaut du trait (point 2 (d), m2), le porteur (point 2 (c), m3), l'ordre et la sécurité (point 6, m7, m8), un renvoi de ligne (point 1, m9). Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | **La cause** (lue dans le code au commit `7fa33c5d`). **(a)** Le lecteur (`crates/t3dd_reflect/src/reader.rs`, `push_items`, l. 2011 à 2020) fait d'un élément de liste lu entier (un scalaire, une position du monde : `Slot::reads_whole`, l. 321) une valeur faite de la valeur lue, ajoutée par `push_item` une fois acceptée ; tout autre élément, il le crée par `resize_items(written + 1)`, puis l'écrit en place par le chemin, donc par le `field_mut(written)` de la liste. Une énumération n'est jamais lue entière : même donnée par le seul texte d'une variante sans champ (`"observe"`), elle passe par la croissance en place (branche `TypeKind::Enum`, l. 1315 à 1322 : `select_variant` sur la cible du chemin). **(b)** `SettingList` (`crates/t3dd_settings/src/containers.rs`) tient ses éléments sous la forme d'une version (`Box<[SettingValue]>`, pour que l'étape 1c échange deux boîtes) : elle ne prête aucun élément (`field_mut` rend `None`, l. 177), ne grandit que par `push_item` (l. 211), et son `resize_items` ne fait que raccourcir (`NoDefault` pour grandir, l. 200 à 209). Ce contrat est juste : la liste ne peut ni fabriquer ni prêter un élément typé qu'elle ne garde pas. **(c)** Les deux se rencontrent : le premier élément d'une liste de choix demande une croissance que la liste refuse ; `ecs.reflect_no_default: /grants/0`, rendu `setting.file_invalid` (`crates/t3dd_settings/src/file/meaning.rs`, l. 390). Une liste vide passe (aucun élément), une liste de textes aussi (élément scalaire, lu entier). Ajouter `Default` aux énumérations ne change rien : la croissance est refusée avant, et l'élément ne serait pas atteignable. **(d)** Le lecteur des valeurs de réglages (`ValueReader`, `meaning.rs`, l. 59 ; sa lecture, l. 197) sert à toutes les voies : `setting.set` et les autres commandes, le fichier du joueur, les fichiers de l'auteur, `--set`, `setting.import`. **Aucune** voie n'écrit donc une liste de choix non vide ; une entrée de fichier qui en porte une est refusée et la valeur reste à son défaut (contrairement à ce que pensait l'auteur, un fichier lu au démarrage ne passe pas). Réglages touchés au commit `7fa33c5d` : `link.grants`, `link.terminal_grants`, `link.confirm_classes`, `mcp.grants`, `mcp.confirm_classes` ; tout réglage futur `SettingList` d'un choix ou de `ColorSpace`. Ce que cela casse : REG-4 (modifiable par tous les chemins) et REG-10 (un export de ces réglages ne se réapplique pas) de `docs/regles/10-tout-reglable.md`, EX-16 de `docs/specs/pilotage-et-automatisation.md` (une écriture valide passe par tous les canaux), et une réduction de portées qu'une personne écrit dans son fichier, qui retombe au défaut. Le même défaut touche une forme facultative vide d'un choix sans valeur de départ (`Option<E>`) : `resize_items(1)` y demande la valeur de départ (`crates/t3dd_reflect/src/provided/container.rs`, l. 80), refusée ; aucun réglage déclaré au commit `7fa33c5d` n'en a une ; le point 2 (b) la ferme. **(e)** Pourquoi ici : la règle qui dit quel élément se fait de la valeur lue est celle du lecteur (amendement 2 point 11), et `SettingList` en suit la lettre ; la corriger côté réglages demanderait à la liste de prêter un élément typé, donc de garder ses éléments sous une autre forme que celle d'une version : la promesse de `reglages.md` amendement 3 point 10 tomberait | §3.14 |
| 2 | **La règle.** **(a)** **Un élément d'énumération donné par un texte se lit entier**, dans toute liste dont la taille n'est pas fixe, comme un scalaire : le lecteur cherche la variante par son nom, puis par ses alias ; une variante sans champ est faite de la valeur lue et ajoutée par `push_item` une fois acceptée ; un nom inconnu (`NoSuchField`) ou une variante qui a des champs (`TypeMismatch`) est refusé sans qu'aucun élément ne soit créé, donc sans rien à défaire. **(b)** **De même pour une option vide** : une énumération donnée par le texte d'une variante sans champ y est faite de la valeur lue, par le `set_from` de l'option, comme un scalaire (l. 1267). Une option pleine, un champ seul, un tableau de taille fixe et toute énumération donnée par une table s'écrivent en place, comme avant. **(c)** **Le porteur** : un type fourni neuf de `t3dd_reflect`, concret, `pub struct ChosenVariant { pub rank: usize }` (« une variante sans champ choisie par son nom, portée par son rang »), qui implémente `Reflect` ; jamais lu d'un texte ni écrit dans un texte, il ne vit que le temps d'un appel. Le rang est celui que le lecteur a déjà trouvé dans le descripteur : les alias ne sont lus qu'une fois. Son descripteur est opaque, sous un nom stable à lui, de la sorte d'un entier non signé ; sa marche donne son rang ; il n'entre dans aucun registre ni catalogue ; la documentation du trait qui liste les types porteurs (`reflect.rs`, l. 20 à 24 et 127 à 130) le nomme. **(d)** **Qui en fait une valeur** : `Reflected::from_reflected` d'une énumération dérivée (`t3dd_reflect_macros`) fait de ce porteur la variante sans champ de ce rang, **sans valeur de départ** ; un rang hors des variantes ou une variante qui a des champs rend `None` ; toute autre valeur, comme avant (la valeur de départ, puis `set_from`). Le comportement par défaut du trait, pour une énumération écrite à la main : un rang hors des variantes ou une variante qui a des champs (lus dans `TYPE_DESC`) rend `None`, comme pour une énumération dérivée ; sinon sa valeur de départ, puis `select_variant` ; `ColorSpace` (un espace connu) et `PhotometricUnit`, qui ont leur propre `from_reflected`, prennent le porteur de la même façon. **(e)** **Rien ne change côté réglages** : `SettingList::push_item` fait déjà `T::from_reflected(item)` puis `to_value()` ; un choix y devient `SettingValue::Choice(rang)`, la forme de toujours ; son `resize_items` reste « ne fait que raccourcir ». **(f)** L'amendement 2 point 11 se lit : « un élément sans valeur de départ (référence d'entité, nom, identité, **variante sans champ nommée par un texte**) se crée à partir de la valeur lue dans une liste ou une option ; un composé **donné par une table** sans valeur de départ est refusé (`NoDefault`) » ; la documentation de `Reflect::push_item` dit aussi qu'elle est la seule voie d'une liste qui ne prête pas ses éléments | §3.14, §4 |
| 3 | **Le coût** (DEC-080). Jamais sur le chemin d'une image : une valeur se lit au service des commandes, au travail de fond des fichiers, au démarrage. Par élément : la recherche du nom, déjà faite aujourd'hui, une conversion vérifiée (`value_as`) et un `match` ; le porteur vit sur la pile, aucune allocation de plus ; pour une liste qui prête ses éléments (`Vec<E>`), un `push` au lieu d'un `resize` suivi d'une écriture ; un élément refusé ne crée rien, donc ne défait rien. Aucun générique neuf dans une API publique entre crates (le porteur est un type concret), aucun `unsafe`, aucune valeur en dur (le rang vient du descripteur). **Le coût de `SettingList`**, relevé à la conformité : chaque élément ajouté par `push_item` refait la boîte de la liste (`crates/t3dd_settings/src/containers.rs`, l. 211 à 217 : une réallocation pour grandir, une pour rétrécir, et la copie de la liste ; de même `KeyedSetting::push_item`, l. 329 à 335), et la lecture n'est pas bornée par `setting.max_list_items`, qui ne se contrôle que sur la valeur lue (`registry/engine.rs`, l. 1835 à 1849) : une liste sans `length` lue d'un fichier coûte le carré de son nombre d'éléments, jusqu'à `setting.file_max_bytes`, avant d'être refusée. Ce lot le corrige (DEC-080) : **(a)** (remplacé en place le 2026-12-02 ; **écrit par l'architecte, validé par DEC-233 après trois lectures de sa conformité** ; pendant de `reglages.md` amendement 25 point 5 ; l'ancienne lettre, « une seule place réservée avant chaque ajout, `reserve_exact(1)` », laissait la lecture en carré) le champ `SettingList<T>` tient un `Vec<SettingValue>` exact hors de la lecture, et les deux `push_item` (`SettingList`, `KeyedSetting`) font croître leur `Vec` par doublement : la lecture d'une liste est linéaire ; la version publiée garde sa forme (`SettingValue::List(Box<[SettingValue]>)`) ; **(b)** la lecture d'une valeur de réglage refuse une liste à son premier élément au-delà de `setting.max_list_items`, pendant la lecture, comme au-delà de la `length` du champ, avec le code d'aujourd'hui (`setting.list_too_long`) rendu plus tôt, à la place de cet élément, et un message qui nomme le plafond et `setting.max_list_items`, comme la réponse de `setting.set` aujourd'hui (`src/commands/answer.rs`, l. 165) ; c'est `value_error` (`src/file/meaning.rs`) qui l'ajoute ; le lecteur de la réflexion reçoit ce plafond, un entier, sans générique. (Remplacé en place le 2026-12-02, en brouillon avec (a) : la lecture est linéaire par la forme de `reglages.md` amendement 25 point 5, le champ dans un `Vec` exact hors de la lecture, la version dans sa boîte, l'échange sans conversion ni allocation.) Essai : `a_long_setting_list_is_refused_at_its_cap_while_read` (une liste de textes sans `length`, de `setting.max_list_items` + 1 éléments, lue d'un fichier de l'auteur : refusée à la ligne et à la colonne de l'élément de trop, le message nomme `setting.max_list_items` ; faute : le plafond retiré de la lecture, la liste lue jusqu'au bout puis refusée par le registre, à la place de la valeur) | §5, §6 |
| 4 | **Ce qui reste hors de la règle du point 2 : écart suivi, second temps du lot.** Deux sortes d'éléments qu'un réglage de liste admet (`reglages.md` §3.3) ne sont pas non plus faites de la valeur lue : un petit vecteur de `t3dd_math` (`Vec3`, `Vec4`, donné par une liste de nombres) et un espace colorimétrique nommé par le projet (`{ named = "…" }`, une table). Aucun réglage déclaré au commit `7fa33c5d` n'en a une liste : rien n'attend. Règle : **un petit vecteur se lit entier comme une position du monde** (ses nombres lus, puis le vecteur fait d'un coup) ; **un espace nommé se lit entier** (sa clé lue, puis l'espace fait d'un coup) ; tous deux ajoutés par `push_item` dans une liste, ou posés par le `set_from` d'une option vide ; `[à vérifier au départ du second temps : la forme exacte de ces deux lectures dans le lecteur, une seule écriture pour les deux]`. Échéance : avant la porte de P1 ; sinon le rapport de P1 le dit, et l'écart reste dans `docs/plan/ETAT.md` | §3.14 |
| 5 | **Les essais**, chacun vu tomber sur sa faute posée seule. **Premier temps**, dans `t3dd_reflect` : `a_variant_named_in_a_list_is_made_from_its_name` (une liste d'essai qui ne prête rien et ne grandit que par `push_item`, comme `SettingList`, et un `Vec` d'une énumération sans valeur de départ, lisent `["b", "c"]` ; un `Vec` d'une énumération qui a `Default` donne le même résultat qu'avant ; faute : la branche qui lit entier un élément d'énumération retirée, l'élément repart par la croissance en place : `NoDefault` à `/0`) ; `an_empty_optional_takes_a_variant_named_without_a_starting_value` (une option vide reçoit `"c"`, une option pleine change de variante en place ; fautes, chacune posée seule : le cas du porteur retiré du `from_reflected` dérivé (`TypeMismatch`, par `Option::set_from`) ; la branche de l'option vide retirée du lecteur (`NoDefault`, par `resize_items(1)`)) ; `a_refused_variant_name_adds_no_item` (`["b", "nope", "c"]` : une erreur `NoSuchField` au chemin `/1`, la liste tient `[b, c]` ; le nom d'une variante qui a des champs : `TypeMismatch`, rien d'ajouté ; faute, chacune posée seule : (1) le refus d'un nom inconnu perdu dans la branche de l'énumération (elle rend `Ok` sans erreur) : aucune erreur à `/1` ; (2) le contrôle des champs retiré du `from_reflected` dérivé, la variante qui a des champs faite alors comme toute autre valeur (sa valeur de départ, puis `select_variant`) : `from_reflected(&ChosenVariant { rank })` de cette variante, appelé directement par l'essai sur une énumération d'essai qui a `Default`, rend une valeur au lieu de `None` ; (3) le même contrôle retiré du comportement par défaut du trait : le même appel sur `Shape` (`tests/reflection/types.rs`, écrite à la main), pour sa variante `Sphere`, rend une valeur au lieu de `None`) ; `known_color_spaces_and_units_are_read_by_name_in_a_list` (`Vec<ColorSpace>` de `["srgb", "acescg"]`, `Vec<PhotometricUnit>` ; fautes, chacune posée seule : le cas du porteur retiré de `ColorSpace::from_reflected`, puis de `PhotometricUnit::from_reflected`). Dans `t3dd_settings` (`reglages.md` amendement 25) : `a_list_of_choices_is_written_by_setting_set_and_read_back`, `an_unknown_choice_in_a_list_is_refused_by_its_name`, `an_empty_optional_choice_takes_a_name_by_setting_set`, `a_list_of_choices_is_read_from_every_file`, `a_list_of_choices_exports_and_imports_back`, `a_long_setting_list_is_refused_at_its_cap_while_read` (point 3). Les suites de `t3dd_scene`, `t3dd_ecs` et `t3dd_command` passent sans changement. **Second temps** : `a_list_of_vectors_is_made_from_its_numbers` et `a_list_of_named_color_spaces_is_made_from_their_tables` (dans `t3dd_reflect`, une liste qui ne prête rien), `a_list_of_vectors_and_spaces_setting_is_written_and_read_back` (dans `t3dd_settings`) ; faute de chacun : sa lecture entière retirée, `NoDefault` | §12 |
| 6 | **Le lot : `reflect-variantes-par-nom`** (neuf, P1, section 1.11 de `docs/plan/P1-lots.md`), **en deux temps** relus et fusionnés l'un après l'autre. **Premier temps** : `crates/t3dd_reflect/src/reader.rs` (la branche de `push_items`, le cas de l'option vide, la branche `TypeKind::Enum`, le plafond d'éléments d'une liste reçu du lecteur des réglages, point 3 (b)), `src/reflect.rs` (le comportement par défaut de `from_reflected`, la documentation des types porteurs, de `push_item` et de `resize_items`), `src/provided/base.rs` (`ColorSpace`, `PhotometricUnit`), `src/provided/variant.rs` (neuf : `ChosenVariant`) et sa ligne de `src/provided/mod.rs`, la ligne de réexportation de `src/lib.rs` ; `crates/t3dd_reflect_macros/src/expand.rs` (le `from_reflected` d'une énumération) et, s'il compare le texte de l'expansion, `src/expand/tests.rs` ; `crates/t3dd_reflect/tests/reflection/variants.rs` (neuf) et sa ligne `mod` de `tests/reflection/main.rs` ; dans `t3dd_settings`, les essais de `reglages.md` amendement 25, et les fichiers de son point 3. **Second temps** : `crates/t3dd_reflect/src/reader.rs`, ses essais, et les essais de `t3dd_settings` qui le prouvent. **Dépendances** : aucune ; aucune branche ouverte ne tient ces fichiers au commit `7fa33c5d` (vérifié sur les neuf arbres de travail ouverts). **Ordre** : le premier temps part de `develop` tout de suite ; `commandes-L3-second-temps` reprend `develop` après sa fusion, remet dans ses deux essais du point 88 (g) le jeton de `link.grants` (`tokens[0]`) et la valeur `["observe","control","persist"]`, puis passe à sa relecture complète. Fusionné avant `commandes-L3-second-temps`, le premier temps rend aussi possibles dans `develop` les listes non vides qui élèvent des portées : celles de `mcp.*` demandent déjà `admin` (`reglages-ecriture-admin`) ; celles de `link.*` ne le demandent qu'avec la marque qu'apporte `commandes-L3-second-temps`, et d'ici là aucun programme ne sert le lien (aucune crate ne dépend de `t3dd_link`) : l'écart de sécurité du 2026-12-01 n'est pas rouvert. Le second temps n'est pas sur le chemin de la première fenêtre : il part après la fusion du premier et après les lots de ce chemin qui attendent une place (DEC-258, DEC-266), avant la porte de P1. **Critère de fin** : `tools/check.sh` à chaque temps ; relecture complète et conformité de chaque temps. Estimation : une centaine de lignes de code au premier temps, autant pour le second, les essais en plus. **Écarté** : que `commandes-L3-second-temps` porte la correction par exception de fichiers. Elle est dans `t3dd_reflect` et sa dérivation, que lisent la scène, le monde, les commandes et les réglages : elle demande sa propre relecture et ses essais de la réflexion, et ferait d'une relecture du lien celle du lecteur ; le lot neuf est court et part tout de suite | §14 |
| 7 | **Alternatives rejetées.** **(a)** `SettingList` grandit avec la valeur par défaut de son élément, comme `KeyedSetting` avec la sienne (`containers.rs`, l. 322) : un élément de liste n'a pas de défaut déclaré, et le lecteur écrirait ensuite l'élément par `field_mut`, que `SettingList` ne peut prêter sans garder des éléments typés, ce qui retire `reglages.md` amendement 3 point 10 (l'échange sans conversion ni allocation). **(b)** `SettingList` garde, à côté de ses valeurs, un élément typé en cours de lecture : le lecteur ne dit jamais à une liste qu'un élément est fini ; un état caché, faux pour `Clone` et `PartialEq`. **(c)** Le lecteur lit chaque élément d'une liste qui ne prête rien dans une valeur à part, puis l'ajoute : toutes les sortes d'élément d'un coup, mais chaque écriture par chemin (les copies qui défont, les noms et codes temporels gardés pour la fin de la valeur, écrits quand l'élément n'existe plus) devrait viser cette valeur à part : une refonte du ciblage du lecteur, pour deux sortes qu'aucun réglage ne déclare ; gardée comme voie si le second temps montre que ses deux lectures ciblées coûtent plus. **(d)** Donner à toute énumération une valeur de départ, sa première variante (ou exiger `Default` de tout choix) : la valeur de départ sert aussi aux arguments des commandes, où un champ requis absent la prendrait en silence (amendement 2 point 13) ; et elle ne suffit pas à `SettingList`, qui ne prête pas ses éléments. **(e)** Passer à `push_item` le nom de la variante comme un texte : une allocation par élément, et chaque `set_from` d'énumération devrait relire les noms et les alias, que le lecteur a déjà lus ; le rang trouvé une fois suffit | §11 |

**Amendement 34 (2026-12-05, écrit par l'architecte ; validé par : DEC-233, par l'agent qui conduit, le 2026-12-05, après sa lecture de conformité, ses corrections versées et relues par l'agent qui conduit)** : **précision et défaut**, ce que trois branches de correction du gardien du code, relues en entier et conformes à un écart près, demandent à ce design pour être fusionnées : `garde/spatial-petits-defauts` (G-77, tête `aa8546e30`), `garde/ecs-ecritures-sans-partage` (G-84, tête `21cc00162`) et `garde/ecs-valeurs-sans-allocation` (G-87, tête `968b77d60`). Demandes dans `.claude/worktrees/comptes-rendus/garde/a-fusionner.md` (entrées G-77 de 02 h 48, 02 h 52 et 02 h 58 ; G-84 de 05 h 43 et 06 h 32 ; G-87 de 08 h 09), fiches dans `garde/constats.md`, déroulé des relectures et des conformités dans `garde/suivi.md` ; chaque point lu dans le code de sa branche (`git diff develop...<branche>`). Le mainteneur ne répond pas : choix faits par l'architecte (DEC-090), en cas de doute la même logique, pour ce que voit la personne, que l'éditeur de référence (DEC-277) ; là où le code fait mieux ou aussi bien, le design le suit (DEC-080) ; aucune promesse retirée (DEC-264) : un chiffre faux depuis le premier code est corrigé (point 7), une précision dit ce qu'une promesse couvre (point 9). Repris après sa conformité du 2026-12-05 (`.claude/worktrees/comptes-rendus/conformite/ecs-amendement-34-conformite-2026-12-05.md`) : M1 à M6 et m1 à m9 versés, mot pour mot là où elle les donne. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | (G-77 ; **remplace les mots** de l'amendement 31 point 11, phrase « `World::spatial_keys` et `World::placement_key` restent deux fonctions ») **une lecture du placement cherche la seule clé qu'elle lit, une fois par appel** : `World::spatial_key::<T>()` (`pub(super)`, `src/spatial/links.rs`) rend la clé du type `T` du module `spatial`, par une seule recherche dans les types figés, `UnknownType` s'il n'est pas déclaré ; elle remplace `spatial_keys`, qui faisait cinq recherches pour n'en employer qu'une, à chaque `parent_of` et `for_each_child`, et une fois de plus par frère vérifié dans `set_parent_now`. `set_parent_now` prend la clé de `ParentLink` une fois et vérifie le frère nommé par sa place avec elle (`parent_under`, privée), sans nouvelle recherche. Le refus ne change pas pour la personne : le module `spatial` déclare ses cinq types d'un seul ensemble (`SPATIAL_TYPES`), donc l'un manque si et seulement si tous manquent. Le sens du point 11 est tenu : la clé se cherche à un seul endroit, les lectures ne sont pas fondues en une. `SpatialKeys` reste pour le gardien, la propagation et la calibration, qui lisent les cinq clés. Rien à changer sur la branche pour ce point. Lot : `garde/spatial-petits-defauts` | §3.12, §4 |
| 2 | (G-77, conformité de la branche, écart majeur ; **tranche** le sort de `placement_key`) **`World::placement_key` est retirée** : depuis le point 1, toute lecture ne cherche qu'une clé, et la raison qui la gardait à part (« elle ne lit qu'une clé ») vaut pour toutes ; garder une fonction qui ne fait qu'appeler `spatial_key::<Placement>()` donnerait deux noms à la même chose. `mark_jump_now`, `clear_jump_now` et `jumped` appellent `self.spatial_key::<Placement>()?` directement. Coût identique (une recherche, la fonction est en ligne). Alternative rejetée : (a) garder `placement_key` comme appel de `spatial_key::<Placement>()` (l'état de la branche) : un second nom, sans gain. **Ce que la branche doit encore changer** : dans `crates/t3dd_ecs/src/spatial/placement.rs`, lignes 317, 324 et 330, `self.placement_key()?` devient `self.spatial_key::<Placement>()?` ; les lignes 333 à 338 (la doc et la fonction `placement_key`) partent. Lot : `garde/spatial-petits-defauts` | §3.12 |
| 3 | (G-77, demande de 02 h 52 ; **change** l'amendement 27 point 19 et l'amendement 29 point 7 ; **suite, ne retient pas la fusion de G-77**, dont le comportement est celui de `develop`) **rattacher un enfant à son parent actuel, à sa place actuelle, ne change rien** : `set_parent_now(child, Some(parent), place)` fait d'abord ses contrôles (amendement 29 point 7 : un refus reste le même refus), puis, si la table de hiérarchie dit que `child` a déjà `parent` pour parent et se tient déjà à `place` (`First` : il est le premier enfant ; `Last` : le dernier ; `Before(s)` : son suivant est `s` ; `After(s)` : son précédent est `s`), rend `Ok(())` sans retirer ni remettre le lien : ni changement de structure, ni version avancée, ni marque, ni propagation du sous-arbre. Aujourd'hui, le même appel fait deux changements de structure et repropage tout le sous-arbre pour rien (un glisser-déposer lâché à son point de départ). **La décision se lit dans la table** (`HierarchyTable`, `parent`, `previous` et `next` du nœud de l'enfant), **jamais dans les lignes** `ParentLink` ou `HierarchyLinks`, qui peuvent être en retard sur elle (écritures reportées, `spatial.hierarchy_writes_postponed`). Ce que voit la personne suit DEC-277 : un rattachement au parent et à la place qu'on a déjà rend tout de suite, sans rien changer. Ce que la commande `entity.set_parent` (lot `ecs-L8`) inscrit pour une action sans effet suit `commandes.md`, que ce point ne change pas. **Après `ecs-L7c`** : avant lui, un `ParentLink` réécrit hors de `set_parent_now` n'est pas vu par le gardien (amendement 31 point 14 (c)), la ligne pourrait dire un autre parent que la table, et le raccourci laisserait cet écart là où le retrait puis l'ajout le réparent. Tests : `setting_a_child_at_its_own_place_changes_nothing` (pour chacune des quatre places : versions, marques, journal de structure et placements globaux inchangés, aucune propagation) ; `the_own_place_is_read_in_the_table` (une ligne `HierarchyLinks` en retard sur la table, par `fail_at` ou par une écriture reportée : la table décide). Lot : **`ecs-rattacher-sur-place`** (neuf), après `ecs-L7c` ; fichiers `crates/t3dd_ecs/src/spatial/links.rs` et `crates/t3dd_ecs/tests/l7_spatial/hierarchy.rs` (les deux essais) | §3.12, §4 |
| 4 | (G-77, sans amendement) la doc de `GlobalPlacement::then_local` dit enfin ce que fait le code (la partie linéaire en `f32`, la seule position en `f64`, comme le veut le §3.12), et l'attente d'un tic d'horloge de la calibration signale au processeur qu'elle attend (`core::hint::spin_loop`). Rien ne change dans le design. Lot : `garde/spatial-petits-defauts` | — |
| 5 | (G-84 ; **précise** le §3.8, « une tâche emprunte la voie de son participant en exclusif », et T-ECS-1) **une tâche emprunte une fois pour tous ses blocs** : la table des écrivains, les cases de la sortie rangée de son écrivain et la voie de son participant (`WorldCells::write_deferred_blocks`, interne à la crate, que le nœud d'un système `Structural` appelle une fois par tâche avec la liste de ses blocs) ; avant, deux emprunts partagés par bloc. Le tour de l'écrivain est lu une fois, après l'emprunt des cases, que `begin_writes` refuse : il vaut pour tous les blocs de la tâche. Chaque bloc garde sa case et son écrivain à lui, donc la clé d'un enregistrement (rang, bloc, rang dans le bloc) ne dépend pas du découpage. La tâche s'arrête au premier bloc refusé (`NoSuchRow`, `Busy`) ou dont le corps échoue ; un bloc refusé n'est pas touché ; un bloc dont le corps échoue a sa case fermée avec ce qu'il a écrit, et l'échec est rendu. **La marque « commandes envoyées » de l'écrivain** (une ligne que toutes les tâches du nœud lisent) **est levée une fois par tâche**, lue avant d'être écrite : une tâche qui l'a déjà vue levée ne la touche plus. `StorageShare::write_deferred` reste, pour un bloc. Tests de la branche : `a_task_writes_its_blocks_each_in_its_case`, `a_task_stops_at_the_first_block_that_fails`, `a_task_raises_the_sent_mark_once`. Rien à changer sur la branche pour ce point. Lot : `garde/ecs-ecritures-sans-partage` | §3.8, §8 (T-ECS-1) |
| 6 | (G-84, conformité de la branche, écart majeur ; **tranche**) **l'écrivain différé garde sous la main les types de valeur qu'il enregistre** : les clés des premiers types rencontrés, pour toute la tâche (`KeyCache`), et leurs files de la voie, empruntées en exclusif pour le bloc (`ValueCache`, rendues à la fermeture du bloc) ; un paquet de types mélangés, créé encore et encore, ne refait ni la recherche hachée de chaque type ni l'emprunt de sa file à chaque enregistrement. **Politique** : le cache plein, chaque type neuf prend la dernière entrée ; les premiers types restent. Remplacer le plus ancien ferait, pour un paquet d'un type de plus que le cache, enregistré dans le même ordre, chasser à chaque fois le type dont le suivant a besoin. Un emprunt refusé ne prend aucune entrée. **La taille du cache est un réglage** (règle 4 : elle ne change aucun résultat, seulement un coût) : réglage de build `ecs.deferred.cached_types` (table ci-dessous), défaut 8, à mesurer ; pas une constante `Fixed (structure)`. **Mesure** : `bench/ecs-structure` (banc annoncé) reçoit un cas « paquet mélangé » : créations répétées d'un paquet de 3, 8, 9 et 17 types, cache de 4, 8 et 16 entrées comparé à la recherche hachée seule, en ns par enregistrement ; le défaut suit le résultat (DEC-130 : tout gain compte). **Ce que la branche doit encore changer** : (a) `crates/t3dd_ecs/src/settings/world.rs` déclare le réglage de build comme `ecs.deferred.reference_depth` (constantes `Setting default` et `Setting bound`, `build_setting!` avec `T3DD_ECS_DEFERRED_CACHED_TYPES`, valeur lue à la compilation) et un champ `cached_types` dans `EcsDeferredSettings` (`takes_effect = build` (reason = la phrase de la table), `machine = none`, origine `to_measure: bench/ecs-structure`, puis la raison donnée ci-dessus) ; (b) `crates/t3dd_ecs/src/deferred/writer.rs`, lignes 119 à 128 : `CACHED_TYPES` prend la valeur de ce réglage, sa doc dit « Setting » et non « Fixed (structure) », et ses mots suivent la constante (« the first `CACHED_TYPES` − 1 types »), jamais « eight » ni « seven » ; de même la doc de `a_full_cache_keeps_its_first_types` ; (c) les essais du cache (`a_mixed_bundle_searches_each_type_once`, `a_full_cache_keeps_its_first_types`, `a_refused_borrow_takes_no_entry`, `records_of_types_in_turn_each_find_their_queue`) prennent les `CACHED_TYPES` + 1 premiers d'une liste de types d'essai aussi longue que la borne haute plus un (33), jamais une liste écrite à la taille du défaut ; essai de plus : chacun passe avec `T3DD_ECS_DEFERRED_CACHED_TYPES` à 1, 8 et 32 ; (d) `settings/world.rs` : la liste des défauts de l'ensemble (l. 787) connaît le champ neuf ; le contrôle que la clé du build est le nom dérivé (l. 829 à 834) aussi ; un essai `the_cache_size_is_the_build_setting`, sur le modèle de `the_depth_of_the_walk_is_the_build_setting` (l. 1071), lit la clé, la variable, le défaut et les bornes ; `registry/rules.rs` l. 885 vérifie le défaut. Lot : `garde/ecs-ecritures-sans-partage` | §3.8, §6, §9 |
| 7 | (G-84, demande de 05 h 43 ; **corrige** le §6.1, ligne « voies différées ») **un enregistrement différé fait 32 octets, et non 24** : `Op` en fait 24 (sa plus grande variante, un lien entre deux entités, tient deux handles, une clé et un rang, 22 octets, plus son discriminant), et `Record` ajoute la ligne et le rang dans le bloc (2 × 4). Le 24 du §6.1 était la taille d'`Op` seul ; aucun code n'a jamais eu un enregistrement de 24 octets : rien de promis ne se retire, un chiffre faux se corrige. 32 octets, une puissance de deux : un enregistrement ne chevauche jamais deux lignes de cache dès que le début de la voie est aligné sur sa taille, quelle que soit la ligne de la machine (64 ou 128 octets), lue au démarrage. L'essai `a_record_keeps_its_size` de la branche fige les deux tailles (`Op` 24, `Record` 32) : toute croissance se voit. Alternative rejetée : revenir à 24 octets en sortant de l'enregistrement la cible d'un lien (une file de plus, lue par un détour à l'application) : un enregistrement plus petit contre une lecture de plus sur le chemin d'application, pour un gain que rien n'a mesuré ; à rouvrir seulement si `bench/ecs-structure` montre la bande passante des enregistrements en tête du coût. Lot : `garde/ecs-ecritures-sans-partage` | §6.1 |
| 8 | (G-84, conformité, point (b) ; **ajoute** une ligne au §6.1) **la place du cache de l'écrivain** : sur la pile de la tâche, rien sur le tas ; pour 8 entrées sur une cible de 64 bits, environ 0,26 Kio de clés pour la tâche (une entrée : l'identité du type, 16 octets, et la clé, 2, soit 32 avec l'alignement et l'option) et 0,45 Kio pour le bloc (les mêmes clés, plus une file empruntée par entrée, 24 octets), soit environ 0,7 Kio de pile pendant l'écriture d'un bloc ; linéaire dans `ecs.deferred.cached_types` (environ 2,8 Kio à 32 entrées). Chiffres calculés sur les types, pas mesurés. Chaque enregistrement compare au plus `ecs.deferred.cached_types` identités de type, puis autant de clés de files tenues, avant une recherche hachée. Lot : `garde/ecs-ecritures-sans-partage` | §6.1 |
| 9 | (G-87 point 1 ; **précise** le §3.19, « créer N depuis un modèle », et la ligne du §1 « sans allocation individuelle ») **une copie d'une valeur alloue ce que la valeur possède, et rien d'autre** : la case de réserve de la file (`spare`) ne coûte aucune allocation ; mais une entité créée d'après un modèle possède sa valeur, donc un `String` ou un `Vec` du modèle est recopié dans une mémoire à lui, une fois par entité, comme toute copie en Rust. Une valeur sans mémoire possédée (un type `Copy`, une structure de nombres) n'alloue rien. La promesse « sans allocation individuelle » porte sur ce que le moteur tient pour une entité (handle, ligne, entrée de table), jamais sur les données que l'auteur a choisi de posséder ; elle reste entière. Le banc `bench/ecs-structure` mesure ce zéro avec des composants qui ne possèdent pas de mémoire ; un composant qui en possède y est compté à part, une allocation par copie. Alternative rejetée : copier par `clone_from` dans la réserve pour réutiliser sa mémoire : la valeur de la réserve part dans la colonne à chaque copie, il ne reste aucune mémoire à réutiliser. Test de la branche : `a_copy_allocates_only_what_the_value_owns`. Rien à changer sur la branche. Lot : `garde/ecs-valeurs-sans-allocation` | §3.19, §1 |
| 10 | (G-87, conformité, point 1 ; **précise** l'amendement 25 point 27 et l'amendement 23 point 13) **le remplacement des entités en attente juge les descriptions pendant le pas, borné et sans allocation** : `replace_references` ne parcourt d'une valeur que les parties dont la description peut mener à une référence à une entité ; une liste de nombres, ou de structures de nombres, coûte un regard sur sa description et non un appel par élément. Les éléments d'une liste ou d'une option sont jugés une fois, en tête ; chaque description est jugée une fois pour la valeur. Un jugement entre dans au plus D composites (D = `ecs.deferred.reference_depth`, qui borne aussi la profondeur de sa récursion) et suit une chaîne de conteneurs d'au plus D maillons ; au-delà, il dit « peut en tenir une » (un parcours de plus, jamais un « non » faux). Les verdicts déjà rendus vivent sur la pile, dans une place fixe de R entrées de 16 octets (R = `ecs.deferred.judged_room`, point 11). Coût borné, sans allocation : au plus (1 + D × F) × (2D + R + V + 2) + D × (F + V + 3R) regards par jugement, F les champs du composite le plus large, V ses variantes (formule de la doc de `judge`). **`ecs.deferred.reference_depth` ne « borne plus seulement la pile du parcours »** (amendement 25 point 27) : il borne aussi, pendant le pas, le nombre de composites d'un jugement et la longueur d'une chaîne de conteneurs suivie. Test de la branche : `replacing_references_allocates_nothing` (vu rouge : 244 allocations). **Ce que la branche doit encore changer** : `crates/t3dd_ecs/src/settings/world.rs`, lignes 39 à 41 (la doc de `REFERENCE_DEPTH_MOST`, « bounds its stack only ») et 443 et 444 (la description du champ `reference_depth`) disent ces trois usages : la profondeur du parcours des types à la création du monde, et, pendant le pas, les composites qu'un jugement entre et la chaîne de conteneurs qu'il suit ; au-delà, « peut en tenir une », un parcours de plus, jamais un mauvais résultat. La ligne du §9 de `ecs.deferred.reference_depth` se lit : unité « niveaux, composites, maillons » ; même défaut, mêmes bornes. Lot : `garde/ecs-valeurs-sans-allocation` | §3.8, §9 |
| 11 | (G-87, conformité, point 2 ; **tranche**) **la place des verdicts gardés est son propre réglage** : elle dépend du nombre de descriptions qu'un élément demande (ses champs), pas de la profondeur ; la lier à `ecs.deferred.reference_depth` (`JUDGED_ROOM = REFERENCE_DEPTH`, `values.rs:546` (la constante ; sa doc l. 545)) donne, dans un build de profondeur 1, une place d'un verdict et un jugement de plus par champ et par élément. Réglage de build `ecs.deferred.judged_room` (table ci-dessous), défaut 16 : c'est la place d'aujourd'hui au défaut de la profondeur, donc rien ne change au défaut ; les essais `Wide` (10 places) et `Headed` (11) y tiennent quelle que soit la profondeur. Trop petite, la place coûte un jugement de plus, jamais un mauvais résultat. Pile : R × 16 octets (256 au défaut, 1 Kio à la borne haute). **Si la suite du point 12 retire le jugement pendant le pas, ce réglage part avec lui** : c'est écrit dès ici, ce n'est pas une promesse retirée ; s'il part, un build qui donne encore `T3DD_ECS_DEFERRED_JUDGED_ROOM` le voit dire (REG-14), et l'amendement qui le retire le consigne dans `docs/plan/ETAT.md`. **Ce que la branche doit encore changer** : (a) `settings/world.rs` déclare le réglage de build comme au point 6 (a) (`T3DD_ECS_DEFERRED_JUDGED_ROOM`, champ `judged_room` d'`EcsDeferredSettings`, `takes_effect = build` (reason = la phrase de la table), origine `to_measure: bench/ecs-structure` en premier, puis la raison : la place d'aujourd'hui au défaut de la profondeur) ; (b) `crates/t3dd_ecs/src/deferred/values.rs`, lignes 545 et 546 : `JUDGED_ROOM` prend la valeur de ce réglage, et sa doc dit « Setting (`ecs.deferred.judged_room`): the verdicts `Judged` keeps; too small, a judgment more, never a wrong answer » ; les doc de `Judged` et de `judge` (lignes 563 à 574 et 697 à 712) restent justes ; (c) `settings/world.rs` : la liste des défauts de l'ensemble (l. 787) connaît le champ neuf ; le contrôle que la clé du build est le nom dérivé (l. 829 à 834) aussi ; un essai `the_judged_room_is_the_build_setting`, sur le modèle de `the_depth_of_the_walk_is_the_build_setting` (l. 1071), lit la clé, la variable, le défaut et les bornes ; `registry/rules.rs` l. 885 vérifie le défaut. **Mesure** : `bench/ecs-structure` reçoit un cas « champs larges » : 10⁵ créations par pas d'un type de 10, 20 et 40 champs dont un handle, R = 4, 16 et 64, en ns par valeur placée ; le défaut suit le résultat (DEC-130) ; le cas part avec le réglage si le point 12 retire le jugement. Lot : `garde/ecs-valeurs-sans-allocation` | §3.8, §9 |
| 12 | (G-87, conformité, point 3, D16 ; **suite à faire après la fusion, ne retient pas G-87**) **une table des verdicts par type et par champ, faite à la création du monde** : le parcours qui donne déjà `references_by_key` donne aussi, pour chaque description qu'il rencontre, le verdict de chacun de ses champs et de ses éléments ; le remplacement pendant le pas lit ce verdict (une lecture par composite entré) au lieu de rejuger les mêmes descriptions à chaque valeur et à chaque pas. La table est allouée à la création du monde, jamais dans un pas, et dite au §6 avec sa taille. La forme de la clé (rang dense donné par le parcours, ou adresse de la description) se choisit au lot, mesure à l'appui. Mesure avant et après : `bench/ecs-structure`, 10⁵ créations par pas d'un type qui tient une liste de 1 000 nombres et un handle, et d'un type à dix champs dont un handle, en ns par valeur placée. Lot : **`ecs-verdicts-par-type`** (neuf), après la fusion de G-87 et de `garde/ecs-extraction-sans-copie` (G-92), qui touche aussi `extract.rs` ; fichiers `crates/t3dd_ecs/src/deferred/values.rs`, `plan.rs`, `batch.rs`, `extract.rs`, et `src/entity/world.rs` pour la seule construction de la table | §3.8, §6 |
| 13 | (G-87, conformité, point 4 ; défaut déjà présent sur `develop` ; **tranche** ; même suite et même lot que le point 12, ne retient pas G-87) **la récursion de `walk_references` est bornée par la profondeur que peut dire un chemin** : elle suit la profondeur des données, et un type récursif qui tient un handle (un arbre de `Vec<Self>`) peut creuser la pile du fil sans limite, jusqu'à l'arrêt du processus. Borne : la longueur du chemin qui mènerait à la référence, comptée comme `FieldPath` la compte : un champ, un pas ; un élément, un pas (son rang) ; une variante puis son champ, deux pas ; une option, aucun ; chaque pas en octets (`FieldPath::step_bytes`). Au-delà de `FIELD_PATH_BYTES` octets (31, `Fixed (structure)` de `t3dd_base`), aucun chemin ne pourrait écrire la référence (`SetRef`, sauvegarde, réplication). La pile est bornée à part : une suite d'options sans pas ne dépasse pas la chaîne de conteneurs d'un type, que `ecs.deferred.reference_depth` borne déjà (point 10) ; au plus `FIELD_PATH_BYTES` × (1 + `ecs.deferred.reference_depth`) cadres, chiffrés par le lot. Au-delà, la valeur est **refusée au plan**, la création ou l'insertion refusée en entier, par le chemin de refus de valeur que chaque appelant a déjà et avec le compte qui va avec (le lot vérifie, appelant par appelant, que ce chemin existe, et le dit) ; jamais un handle en attente laissé dans le monde, jamais une pile crevée. Seules les parties jugées « peut en tenir une » descendent : un arbre profond de nombres n'est ni parcouru ni refusé. Pile bornée : au plus `FIELD_PATH_BYTES` × (1 + `ecs.deferred.reference_depth`) cadres de `walk_references`, chiffrés par le lot et tenus sous la place de pile des fils de travail (`core.md`) par un essai. `replace_references` rend donc un refus, que `plan.rs`, `batch.rs` et `extract.rs` traitent chacun comme leur refus de valeur actuel. Alternatives rejetées : (a) une pile explicite sans allocation : en Rust sûr, descendre sans tenir les emprunts des parents oblige à repartir de la racine pour chaque niveau (un coût au carré de la profondeur), et la pile fixe a une borne quand même ; (b) une pile dans l'arène de la tâche, sans borne : même coût au carré, pour des références qu'aucun chemin ne peut nommer. Tests : `a_value_deeper_than_a_path_is_refused` (une référence au bout d'un chemin de 32 octets : refusée, comptée, monde inchangé ; à 31 octets : remplacée ; et un arbre d'options dont la référence est à 20 pas : remplacée) ; `a_deep_tree_of_numbers_is_not_walked`. Lot : `ecs-verdicts-par-type` | §3.8, §4 |
| 14 | (G-87, points 3 et 4 de la fiche, sans amendement) `trim` vide aussi la case de réserve ; `held` compte la capacité des lignes, la réserve vivant dans la file elle-même comme ses autres champs ; `Values<T>` a ses essais (`pushed_values_are_ranked_and_taken_once`, `a_copy_replaces_the_one_left_in_the_spare_slot`, `clear_keeps_the_capacity_of_the_rows`, `trim_gives_back_what_held_counts_and_empties_the_spare_slot`). Le design (§3.8 « chaque file garde sa capacité », §6.2) le disait déjà. Lot : `garde/ecs-valeurs-sans-allocation` | — |
| 15 | **Ordre des fusions** : les trois branches ne partagent aucun fichier aujourd'hui ; les points 6 et 11 font écrire G-84 et G-87 dans `settings/world.rs` (deux réglages voisins, deux champs d'`EcsDeferredSettings`) : la seconde fusionnée reprend `develop` d'abord, conflit attendu à cet endroit seulement. Ce que chaque branche doit encore changer, fichier et ligne : **G-77** (point 2) : `crates/t3dd_ecs/src/spatial/placement.rs` l. 317, 324 et 330, `self.placement_key()?` devient `self.spatial_key::<Placement>()?` ; l. 333 à 338 (doc et fonction `placement_key`) partent. **G-84** (point 6) : (a) `crates/t3dd_ecs/src/settings/world.rs`, réglage de build `ecs.deferred.cached_types` et champ `cached_types` d'`EcsDeferredSettings`, avec la raison du build de la table ; (b) `crates/t3dd_ecs/src/deferred/writer.rs` l. 119 à 128 : `CACHED_TYPES` lu du réglage, doc « Setting », sans « eight » ni « seven » (doc l. 121 à 127 et celle de `a_full_cache_keeps_its_first_types`) ; (c) `writer_tests.rs` : les quatre essais du cache prennent les `CACHED_TYPES` + 1 premiers d'une liste de 33 types, et passent à 1, 8 et 32 ; (d) `settings/world.rs` l. 787 (défauts de l'ensemble), l. 829 à 834 (clé du build), essai `the_cache_size_is_the_build_setting` près de l. 1071, `registry/rules.rs` l. 885. **G-87** (points 10 et 11) : `crates/t3dd_ecs/src/settings/world.rs` l. 39 à 41 et 443 et 444 (les trois usages de `reference_depth`) ; le réglage de build `ecs.deferred.judged_room` et le champ `judged_room`, avec la raison du build de la table ; `crates/t3dd_ecs/src/deferred/values.rs` l. 545 et 546 (`JUDGED_ROOM` lu du réglage, sa doc neuve) ; `settings/world.rs` l. 787, l. 829 à 834, essai `the_judged_room_is_the_build_setting` près de l. 1071, `registry/rules.rs` l. 885. Les numéros de ligne sont ceux des têtes nommées en tête de l'amendement ; la seconde fusionnée dans `settings/world.rs` les relit après sa reprise de `develop`. Puis chacune passe son contrôle complet (`tools/check.sh`), et ses changements, petits, sont relus comme des corrections faibles (DEC-243). Les lots neufs `ecs-rattacher-sur-place` et `ecs-verdicts-par-type`, et les cas neufs de `bench/ecs-structure` (points 6, 9, 11 et 12), sont à porter dans `docs/plan/P1-lots.md` par l'agent qui conduit | §14 |

Réglages ajoutés au §9 (`machine = none`, portée moteur, écrits par l'auteur du projet) :

| Réglage | Type | Défaut et origine | Bornes | Unité | Prise d'effet |
|---------|------|-------------------|--------|-------|---------------|
| `ecs.deferred.cached_types` | entier, build | 8 ; `to_measure: bench/ecs-structure` (cas « paquet mélangé », point 6), puis la raison : huit types tiennent un paquet de création courant (un placement, une forme, quelques valeurs à soi) ; au-delà, un enregistrement compare plus d'identités qu'une recherche hachée n'en coûte | 1 à 32 | types | build (`T3DD_ECS_DEFERRED_CACHED_TYPES`) : les entrées sont deux tableaux de taille fixe sur la pile de la tâche ; une taille lue à l'exécution les mettrait sur le tas ou à la borne haute, un coût à chaque enregistrement |
| `ecs.deferred.judged_room` | entier, build | 16 ; `to_measure: bench/ecs-structure` (cas « champs larges », point 11), puis la raison : la place d'aujourd'hui au défaut de `ecs.deferred.reference_depth`, donc aucun changement au défaut ; elle tient les essais à 10 et 11 champs ; part avec le jugement pendant le pas si la suite du point 12 le retire | 1 à 64 | verdicts | build (`T3DD_ECS_DEFERRED_JUDGED_ROOM`) : la place est un tableau de taille fixe sur la pile du remplacement ; même raison |

**Amendement 35 (2026-12-06 ; écrit par l'architecte d'après l'audit OpenCode du 2026-12-05 ; validé par : DEC-233, par l'agent qui conduit, le 2026-12-06, après trois lectures de conformité (`.claude/worktrees/comptes-rendus/conformite/audit-amendements-groupe-1-conformite-2026-12-06.md`, `…-groupe-1-conformite-2-…`, `…-groupe-2-conformite-…`, `audit-amendements-conformite-3-2026-12-06.md`), tout versé, la dernière reprise relue par lui (DEC-243) ; repris le 2026-12-05 après sa première conformité, `.claude/worktrees/comptes-rendus/conformite/audit-amendements-ecs-scene-frame-reglages-conformite-2026-12-05.md`, G1 selon la décision du conducteur (aucune promesse retirée), M1 à M4 et m1, m5 versés ; relu le 2026-12-06 dans `develop` à `940b963e6`, après la fusion de `lot/P1-audit-ecs` (`668159faf`) ; se valide avec `scene.md` amendement 23, `frame.md` amendement 33 et `reglages.md` amendement 29)** : **défauts et précisions**, ce que l'audit du code du 2026-12-05 (`.claude/worktrees/comptes-rendus/audit-code-2026-12-05/SYNTHESE.md` ; `moteur-ecs.md` C2, `moteur-frame.md` D1, `moteur-scene.md` C1, C2, C3, C8 et C13, `moteur-reglages.md` C2) demande à ce design ; le mainteneur a demandé de tout corriger. Chaque constat relu dans le code de `develop` à `996af51d2` avant d'être écrit (le compte rendu n'est pas cru sur parole) ; choix faits par l'architecte en l'absence du mainteneur (DEC-090), en cas de doute ce que voit la personne suit la logique de l'éditeur de référence (DEC-277). **Aucune promesse retirée (DEC-264)** : l'invariance du point A2 et l'ordre « sans clé fournie par l'auteur » du §1 sont tenus par le code là où ils ne l'étaient que par le texte, dans toutes les formes d'accès, avant, pendant et après un parcours (point 1, repris après G1 de la conformité du groupe 2) ; la règle de l'amendement 31 point 20 (e) vaut hors de la crate (point 2) ; un fait calculé deux fois par monde l'est une fois par gel (point 3) ; un défaut de résultat est corrigé (point 4 (b)). Les constats C1 (`EventOutbox` garde sa clé) et C3 (`CreationBatch::new`) de `moteur-ecs.md` ne sont pas ici : C1 est **codé et fusionné sans amendement** par `lot/P1-audit-ecs` (`668159faf` ; `DeferredWriter::emit_held`, `HeldEvents`, la clé et la file gardées par la boîte du bloc) ; C3 reste ouvert, sans amendement (`ETAT.md`). **Relu le 2026-12-06** : aucun des points ci-dessous n'est réglé par `lot/P1-audit-ecs`, qui a touché `writer.rs`, `world.rs`, `walk.rs` et `frozen.rs` sans changer ce qu'ils disent ; les numéros de ligne qui ont bougé sont ceux de ce relevé. Aucun réglage, aucun code d'erreur, aucune commande neuve ; deux compteurs de `world.status` (point 1) ; aucun `unsafe`. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | (`moteur-ecs.md` C2, **défaut de résultat, latent** ; **tient** le §1 (l. 89, « un ordre fixé sans clé fournie par l'auteur »), le §3.8 (« le paramètre `DeferredWriter` ne s'obtient que par la vue d'un bloc ou d'une ligne, qui la connaît », « si elle s'en écarte (une boucle à rebours), sa case le note et ce bloc se trie ») et le point A2 ; **repris après sa conformité**, G1 : la première écriture laissait la ligne à l'auteur dans la forme par suites, une promesse retirée ; décision du conducteur, aucune promesse retirée) **Ce que le code fait** (lu) : la ligne de la clé d'un enregistrement n'est posée que par `DeferredWriter::at_row` (`src/deferred/writer.rs` l. 249), qu'aucun code du moteur n'appelle (seuls des essais) ; le nœud d'un système `Structural` coupé (`src/stage/node.rs` l. 420 à 441) appelle le corps une fois par bloc, et chaque enregistrement porte la ligne 0 (`writer.rs` l. 853) ; le tri de `writer.rs` l. 919 n'est atteint que par les essais. La clé réelle est donc (rang, bloc, rang d'écriture dans le bloc). **Le défaut est réel** : un système coupé qui écrit les lignes de son bloc hors de leur ordre (une boucle à rebours sur une suite, des `get_mut` dans l'ordre d'une liste de handles) applique ses enregistrements dans l'ordre (bloc, ordre d'écriture), donc suivant les frontières des blocs, que la taille des blocs fixe, lue du cache L1 au démarrage (§3.5, A1) : une boucle à rebours sur les lignes 0 à 7 rend 7…0 dans un bloc de huit, 3…0 puis 7…4 dans deux blocs de quatre ; sur deux machines, deux mondes (des handles neufs donnés dans un autre ordre, la dernière de deux écritures d'une même valeur qui change), ce que A2 interdit. Un système **non coupé** (`single`, décidé par ses déclarations, jamais par la machine : `need.single_task()`, `src/stage/need.rs` l. 290) n'a qu'une case : l'ordre d'écriture y est le même partout ; il n'est pas touché. **La règle, sans clé fournie par l'auteur** : (a) **le curseur de ligne vit dans le cadre de la tâche** : un `Cell<u32>` local de `WorldCells::write_deferred_blocks` (un seul fil, aucune atomique), **remis à l'état « non dite » à chaque appel du corps, donc à chaque bloc**, là où le `RunCtx` du bloc est bâti (`crates/t3dd_ecs/src/stage/node.rs`, la fermeture passée à `write_deferred_blocks` ; G-1 de la troisième lecture : une tâche couvre plusieurs blocs, et une remise faite une fois par tâche laissait la ligne d'un bloc à l'enregistrement du bloc suivant, si bien que le monde dépendait du partage des blocs entre tâches, donc du nombre de participants lu sur la machine), prêté par référence à l'écrivain de chaque bloc (qui le lit à chaque enregistrement au lieu de son champ `row`) et, par un champ de `RunCtx` posé seulement dans un nœud coupé qui change la structure, à la seule requête qui donne les blocs (`claim_blocks`), qui le reçoit à son ouverture (`QueryNeed::fetch`, l'état d'exécution de la requête dans `src/query/walk.rs`) ; l'écrivain garde la plus haute ligne lue dans le bloc, et une ligne plus basse marque la case « à trier » (la comparaison que fait `at_row` aujourd'hui, déplacée à l'enregistrement). Dans un nœud non coupé, aucune requête ne reçoit le curseur : l'ordre d'écriture fait foi. (b) **La vue d'une ligne pose sa ligne** : `for_each`, `for_each_changed` et le `for_each` d'un groupe la posent avant chaque appel ; `get` et `get_mut` posent celle de l'entité quand elle est dans le bloc de la tâche (le bloc résolu une fois par appel du corps, une comparaison par appel), sans rien toucher sinon. (c) **La vue d'une suite donne ses lignes, et rien d'autre ne les dit** : à l'entrée d'une suite (`for_each_chunk`, `for_each_run`), la requête met le curseur à l'état « ligne non dite » (une valeur réservée, `u32::MAX`, qu'aucune ligne d'un bloc n'atteint) ; `ChunkView::rows(&self) -> RunRows<'r>` (lecture neuve, `src/query/walk.rs`) rend `(i, entité)` pour chaque ligne de la suite et pose `first + i` à chaque `next` **et** `next_back` : `rows().rev()` est la boucle à rebours que le moteur note et trie ; `RunRows` ne tient que la tranche des entités et le curseur, pour la durée de la suite, pas la vue, si bien qu'il vit à côté de `ChunkView::split` ; `RunRows::say(&self, i: usize) -> Result<(), EcsError>` pose la ligne `i` de la suite, comptée par la vue, et refuse `i ≥ len` (`EcsError::NoSuchRow`, code existant, `ecs.no_such_row`), le curseur laissé tel quel : le rang vient toujours de la vue, jamais d'un calcul de l'auteur. **Hors d'un parcours, la ligne n'est pas dite** (G1 de la conformité du groupe 2, 2026-12-06 : la première reprise laissait le curseur à la dernière ligne d'une suite, si bien qu'un corps qui relevait ses handles puis enregistrait des créations à rebours après le parcours, sans `get`/`get_mut`, les rangeait par l'ordre d'écriture, donc par la taille des blocs, contre A2) : le curseur est à l'état « non dite » **au début du corps de chaque bloc**, avant le premier parcours de ce corps, et **y revient à la sortie de chaque parcours** : une suite (`for_each_chunk`, `for_each_run`), `for_each`, `for_each_changed` et le `for_each` d'un groupe. `get` et `get_mut` redisent la ligne d'une entité du bloc de la tâche, `say` et `rows()` celle d'une suite, comme dit en (b) et ci-dessus. (d) **Une ligne non dite est refusée, dans tous les builds** : dans un nœud coupé, un enregistrement fait pendant que le curseur est à l'état « non dite » (dans une suite avant `rows()` ou `say`, avant le premier parcours du corps d'un bloc, ou après un parcours sans `get`/`get_mut` qui redise une ligne) (une création, une écriture, un retrait, un événement, une commande) est **refusé à l'écriture**, par le chemin des refus à l'écriture d'aujourd'hui (`DeferredWriter::refuse`, et pour une création l'enregistrement marqué refusé comme une création dont une valeur est refusée : le handle en attente rendu n'est jamais né, et ce qui le nomme est refusé à l'application) ; compté dans `deferred_refused` comme tout refus à l'écriture, et à part : la voie de la tâche compte ses refus de ligne dans son journal (`src/deferred/lanes.rs`, à côté de `refused`, emprunté en exclusif par sa tâche), que le nœud de plan, exclusif, ajoute aux compteurs d'application (`ApplyCounters`, `src/deferred/plan.rs`) avec le rang du premier système compté (`SystemId` de l'écrivain) : `WorldStatus::rows_unsaid` (cumul du monde) et `rows_unsaid_first` (`Option<SystemId>`), aucune atomique ni verrou. Une écriture en avant dans une suite doit donc dire sa ligne elle aussi (par `rows()` ou `say`), et un enregistrement fait après un parcours passe par `get`/`get_mut` de l'entité qu'il traite : une contrainte d'usage, pas une promesse retirée ; la doc de `ChunkView`, celle de `RunRows` et `docs/manual/deferred-changes.md` le disent, exemple à l'appui. **Aucun code d'erreur neuf** : le refus d'un enregistrement est compté comme les autres refus à l'écriture, sans variante d'`EcsError`, et `say` rend `NoSuchRow`, qui existe ; `src/registry/error.rs`, tenu par `lot/P1-core-L7b`, n'est pas touché. (e) **`at_row` n'est plus offert à l'auteur d'un système** : il devient `DeferredWriter::at_row(&mut self, row: u32) -> Result<(), EcsError>`, permis sur l'écrivain d'un bloc pris par `StorageShare::write_deferred` (l'appelant est la vue de son bloc : un nœud du moteur ou un essai, amendement 34 point 5) et refusé `NoSuchRow` sur l'écrivain prêté à un système, le curseur laissé tel quel. (f) **`ecs.deferred.verify_rows` disparaît** (la table de réglage de la première écriture est retirée) : une ligne dite par la vue est une ligne vraie de la suite par construction (`rows` la donne, `say` la borne) ; qu'un corps écrive, à la ligne `i`, une autre entité que celle de la ligne (son parent, un voisin) est permis, la clé étant « la ligne que la tâche traitait », si bien qu'une vérification de la cible signalerait du code juste. **La ligne `world.status` du §9** gagne `rows_unsaid` et `rows_unsaid_first` (M1). **Coût** : dans un nœud coupé qui change la structure, une écriture d'un mot par ligne donnée par une vue de ligne ou par `RunRows`, deux à l'entrée et à la sortie d'une suite, une par `get` ou `get_mut` ; à chaque enregistrement, une lecture du curseur et deux comparaisons (la plus haute ligne, l'état « non dite ») à la place d'une lecture ; ailleurs rien ; aucune allocation. **Non mesuré** : c'est un coût pendant le jeu, sur le chemin des systèmes coupés qui changent la structure ; banc : `bench/ecs-structure` (lot `ecs-L9`, à écrire), auquel ce point ajoute le cas « système coupé qui crée et écrit une valeur par ligne, par vue de ligne et par suite, avant et après », en ns par enregistrement ; le point corrige un résultat faux (A2), si bien qu'il se code sans attendre ce chiffre, qui va au rapport de `ecs-L9`. Aucun code du moteur n'écrit aujourd'hui dans une suite d'un système coupé (relu : aucun fichier hors des essais ne joint `DeferredWriter` ou `EventOutbox` à `for_each_chunk`, `for_each_run` ou `split`). **Essais** (`crates/t3dd_ecs/tests/row_order.rs`, neuf ; deux tailles de bloc, 1 et 3 blocs, les mêmes graines) : `a_cut_system_writing_by_handle_backwards_applies_one_order_at_two_block_sizes` (le corps relève d'abord les handles de sa suite dans un tampon de taille fixe, sans allocation, la requête étant prise en `&mut` par `for_each_chunk`, puis, après le parcours, appelle `get_mut` sur chacun à rebours et enregistre une création et une écriture : mêmes handles neufs, même monde ; faute posée : `get_mut` sans poser le curseur, vu rouge) ; `a_run_walked_backwards_by_its_rows_applies_one_order_at_two_block_sizes` (`rows().rev()`, une création et une écriture par ligne ; faute posée : `next_back` ne pose pas le curseur) ; `a_record_in_a_run_without_a_row_said_is_refused` (une écriture dans une suite sans `rows` ni `say` : refusée, comptée dans `deferred_refused` et `rows_unsaid`, `rows_unsaid_first` nomme le système, le monde sans elle ; faute posée : l'état « non dite » ignoré) ; `a_row_said_past_its_run_is_refused` (`say(len)` rend `NoSuchRow`, le curseur inchangé ; et `at_row` sur l'écrivain d'un système rend `NoSuchRow` ; faute posée : la borne non lue) ; `a_record_after_a_walk_without_a_row_said_is_refused` (G1 : un corps coupé relève les handles de sa suite dans un tampon fixe, sort du parcours, puis enregistre une création par handle, à rebours, sans `get`/`get_mut` : chaque enregistrement refusé, compté dans `deferred_refused` et `rows_unsaid`, et les deux tailles de bloc donnent le même monde ; le même corps avec un `get_mut` par handle avant la création : rien de refusé, un seul monde aux deux tailles ; **faute posée** : le curseur gardé à la dernière ligne à la sortie du parcours, rien de refusé et deux mondes selon la taille des blocs, vu rouge) ; `a_record_before_any_walk_is_refused` (deux cas : un enregistrement fait au début du corps, avant tout parcours, refusé ; et **deux blocs dans une même tâche**, le corps du premier finissant par un `get_mut` d'une de ses entités, le corps du second enregistrant une création avant tout parcours : refusée, comptée, et le même monde qu'avec un bloc par tâche ; fautes posées, chacune vue rouge seule : le curseur à 0 au début de la tâche, le premier cas accepté ; la remise faite seulement au début de la tâche et non à chaque bloc, le second cas accepté avec la ligne du premier bloc) ; `an_uncut_system_keeps_its_order_of_writing` (aucun tri, aucun refus) ; `saying_the_row_allocates_nothing`. Les essais qui appellent `at_row` sur l'écrivain d'un bloc (`tests/l5_architectures.rs`, `tests/l5_world/` : `apply.rs`, `commands.rs`, `failures.rs`, `graph.rs`, `resources.rs` ; `tests/l6a_world/support.rs`) prennent son `Result` et restent verts. **Alternatives rejetées** : (i) la ligne à la charge de l'auteur, A2 ne valant que pour une écriture dans l'ordre des lignes (une promesse retirée, DEC-264 ; c'était la première écriture de ce point) ; (ii) déduire la ligne de la cible de chaque enregistrement (une lecture de la table des entités par enregistrement, et rien pour une création, un événement ou une commande) ; (iii) une clé fournie par l'auteur (ce que fait la référence du §11 que ce design dépasse) ; (iv) une suite sans ligne dite qui prendrait sa première ligne (une écriture à rebours dans une suite resterait triée par l'ordre d'écriture, donc par la taille des blocs). Lot : **`lot/P1-audit-ecs-suite`** : `crates/t3dd_ecs/src/deferred/writer.rs`, `src/deferred/lanes.rs` (le compte de la voie), `src/deferred/plan.rs` (la somme, le premier système), `src/stage/need.rs`, `src/stage/node.rs`, `src/query/walk.rs` (le curseur dans les vues, `RunRows`), `src/query/mod.rs` (le réexport de `RunRows`), `src/entity/world.rs` (les deux champs de `WorldStatus`), `tests/row_order.rs`, les essais qui appellent `at_row` (le `Result`), `docs/manual/deferred-changes.md`. `src/stage/alone.rs` n'y entre pas : `TestWorld` et un système joué seul passent par `run_blocks` (`alone.rs` l. 124), donc par le même cadre de tâche, et plus aucun réglage ne s'y allume | §1, §3.8, §9, §12 |
| 2 | (`moteur-frame.md` D1, **défaut de résultat, latent** ; **précise** l'amendement 31 points 20 (e) et 22 (b), et le §4) **Une seule aide de liaison d'un nœud parallèle, publique, qui contrôle le monde et les types.** Lu : `BoundaryReadsNode::bind` (`crates/t3dd_frame/src/step/reads.rs` l. 106) et `PublishNode::bind` (`crates/t3dd_frame/src/publish/node.rs` l. 789) recopient le même corps (refus d'une valeur qui n'est pas une liaison, comparaison du monde, `share()`) sans comparer la marque des types, qu'ils ne peuvent pas lire (`StorageBinding::refuse_other_types` est interne à la crate) ; les deux nœuds gardent pourtant des clés tirées du gel où ils sont nés (`ReadsKeys`, les requêtes de publication). **Par le seul chemin qui lie aujourd'hui un graphe de pas** (`CompiledStep::bind`, `crates/t3dd_frame/src/step/template.rs` l. 1283), le cas est gardé en amont : `World::prepare_systems` (l. 1287) refuse `ecs.types_changed` des systèmes d'un autre gel (`src/stage/graph.rs` l. 302) avant que les nœuds ne soient liés, et le gabarit bâtit systèmes et nœuds d'un même gel (M2 de la conformité). Mais un nœud lié par un autre chemin (un graphe sans système, un nœud relié seul par le rechargement du code, `frame.md` §3.17) lirait après un regel les magasins des anciens numéros : un résultat faux, sans plantage, le cas que l'amendement 31 point 18 (a) ferme pour les nœuds de la crate ; la règle rend chaque nœud sûr seul (amendement 31 point 20 (e)), sans dépendre d'une garde voisine. **La règle** : `StorageBinding::for_node(binding: &mut dyn Any, world: WorldId, stamp: u64) -> Result<&mut StorageBinding, BindError>` (publique, `src/entity/world.rs`) : refuse une valeur qui n'est pas une liaison (`ecs.bind_wrong_value`), puis un autre monde (le même code), puis les types d'un autre gel que `stamp` (`ecs.types_changed`), avant toute part prise ; l'appelant prend ensuite sa part (`share`, ou `upkeep_share` pour un nœud de vidage). L'aide privée `bind_share` (`src/deferred/nodes.rs` l. 216) l'appelle et ne garde que le choix de la part ; `bind_exclusive` et `refuse_other` (qui comparent aussi le mode d'autorité) ne changent pas ; `types_stamp` et `refuse_other_types` restent internes (amendement 31 point 28 (b)). Un nœud hors de la crate qui prend une part l'emploie : `frame.md` amendement 33. La troisième copie, dans les essais (`tests/l5_world/graph.rs` l. 103), l'emploie aussi. **Coût** : une comparaison d'entiers de plus par nœud, à la liaison ; rien par pas. **Essai** : `a_node_bound_by_for_node_refuses_other_types` (dans `src/entity/world.rs` ou ses essais : `for_node` appelé directement sur la liaison d'un monde regelé, avec la marque de l'ancien gel : refusé `ecs.types_changed`, aucune part comptée ; avec la marque du gel du monde : accepté ; faute posée : l'aide sans la comparaison des types, vue rouge). L'essai de la frame lie ses nœuds directement, sans `prepare_systems` (`frame.md` amendement 33). Lot : **`lot/P1-audit-ecs-suite`** : `src/entity/world.rs` (ces lignes), `src/deferred/nodes.rs`, `tests/l5_world/graph.rs` (cette aide), et les fichiers de `t3dd_frame` de `frame.md` amendement 33 | §3.9, §4 |
| 3 | (`moteur-scene.md` C2, **un fait, une source** ; **précise** l'amendement 25 points 27 et 29 (a) et le §3.4) **« Une valeur de ce type peut tenir une référence à une entité » est un fait du gel des types.** Lu : la crate le calcule par `references_by_key` (`src/deferred/values.rs` l. 175) **à chaque création de monde** (`src/entity/world.rs` l. 530) **et à chaque regel** (`src/deferred/lanes.rs` l. 747, `RekeyedDeferred`), pour des types qu'un gel a déjà fixés ; `t3dd_scene` le recalcule par trois parcours et le garde dans quatre caches (`scene.md` amendement 23 point 2). **La règle** : `FrozenTypes::may_hold_references(key: ComponentKey) -> bool` (publique, `src/registry/frozen.rs`), lue d'une table d'un booléen par type faite à la fin du gel, par la marche qui donne aujourd'hui `references_by_key` (la même : chaque description répondue une fois, bornée par `ecs.deferred.reference_depth`, « peut en tenir une » en trop permis, **jamais un « non » faux**) ; une clé hors de la table rend `false` (aucun type de ce gel n'a ce rang). **Une clé d'un autre gel est une faute de l'appelant, non vue** (M3 de la conformité) : `ComponentKey` enveloppe un `u16` sans marque du gel (`pub struct ComponentKey(pub(crate) u16)`, `src/registry/mod.rs` l. 32), et une telle clé qui tombe dans la table rend la réponse du type de ce gel au même rang, comme `FrozenTypes::decl` rend sa déclaration ; la doc le dit. Les appelants de la scène tiennent la clé du même gel : le lecteur et la résolution comparent la marque du gel, et la colonne du document garde le fait de son propre type, posé à sa naissance (`scene.md` amendement 23 points 1 et 2). Le monde et ses voies lisent cette table (la voie a déjà une lecture interne du même nom, `may_hold_references`, `src/deferred/lanes.rs` l. 611, sur sa copie : elle lit désormais le gel) ; `references_by_key` n'a plus d'appelant hors du gel et devient la fonction privée qui la remplit. Une copie de `FrozenTypes` la copie avec elle (un octet par type). **Le lot `ecs-verdicts-par-type`** (amendement 34 point 12), qui n'est pas commencé, tire sa table des verdicts par champ de la même marche, faite une fois, au gel ou à la création du monde selon sa mesure ; ce point ne change rien à ce qu'il doit tenir. **Coût** : la marche une fois par gel au lieu d'une par monde créé et par regel ; une lecture par question ; jamais dans un pas. **Essais** : `may_hold_references_is_read_from_the_freeze` (un type qui tient un handle sous trois niveaux : vrai ; une liste de nombres : faux ; un type récursif qui tient un handle : vrai ; une clé hors de la table : faux) ; `a_world_walks_no_type_at_its_creation_nor_at_a_rekey` (le compte d'essai de la marche : un par gel, zéro à la création d'un monde et à son regel vers un autre gel ; faute posée : la création qui rappelle `references_by_key`, compte 1 de plus). Lot : **`lot/P1-audit-ecs-suite`** : `src/registry/frozen.rs`, `src/deferred/values.rs`, `src/deferred/lanes.rs`, `src/entity/world.rs` (la construction) | §3.4, §3.8, §4, §6 |
| 4 | (`moteur-scene.md` C3 et C8 ; **précise** l'amendement 34 point 10 et le §3.15) **(a) Le parcours jugé des références est public** : `map_entity_references(value: &mut dyn Reflect, map: &mut dyn FnMut(EntityHandle) -> EntityHandle)` (`src/deferred/values.rs`, réexportée à la racine), le parcours de `replace_references` (qui l'appelle, une seule écriture) : une partie dont la description ne peut mener à aucune référence n'est pas parcourue, une liste de nombres coûte un regard sur sa description et non un appel par élément. L'appelant a lu `may_hold_references` (point 3) avant ; sinon, le parcours juge la racine et rend sans descendre. `t3dd_scene` remplace `map_handles` par elle (`scene.md` amendement 23 point 3), qui parcourait chaque champ et chaque élément par un appel dynamique. **(b) Défaut de résultat corrigé en passant** : deux types ont la sorte « référence à une entité » (`EntityHandle`, `identity.entity_ref`, et `RawHandle`, `base.entity_ref`, `t3dd_reflect/src/provided/base.rs` l. 39) ; le jugement dit « oui » pour les deux, mais `replaced_handle` (`values.rs` l. 483) ne remplace qu'`EntityHandle` : un champ `RawHandle` qui tient une entité en attente la garde, sans le dire. Les deux sont remplacés (une comparaison de type de plus, sur une valeur de sorte référence seulement : un coût pendant le jeu, à l'application des changements différés, **non mesuré** ; banc : `bench/ecs-structure` (lot `ecs-L9`, à écrire), cas « création dont les valeurs tiennent des références en attente », en ns par référence remplacée, avant et après ; le point corrige un résultat faux et n'attend pas ce chiffre ; m-2 de la conformité du groupe 2). **Le même défaut est dans le rejeu par chemin** (M4 de la conformité, relu) : `leads_to_entity` (`values.rs` l. 183) compare le nom stable de la fin du chemin à celui d'`EntityHandle` seul, et `set_entity` (`src/storage/replay.rs` l. 303) n'écrit qu'un `EntityHandle` : une référence posée par chemin (`DeferredWriter::set_ref`, `Op::SetRef`, le refus de `plan.rs` l. 2197) sur un champ `RawHandle` est refusée et comptée. `leads_to_entity` juge désormais par la sorte (`ValueKind::EntityHandle`), comme le jugement et le parcours, et une seule aide de la crate, qui trouve la place d'une référence dans une valeur de l'un ou l'autre type et y écrit un `EntityHandle` (converti en `RawHandle` au besoin, le même mot), sert `replaced_handle` et `set_entity` ; celle-ci rend l'ancienne référence comme un `EntityHandle` dans les deux cas. **(c)** Le parcours ne rend pas d'erreur aujourd'hui ; quand `ecs-verdicts-par-type` code le refus d'une valeur trop profonde (amendement 34 point 13), cette fonction rend ce refus, et ce lot reprend ses appelants de `t3dd_scene` (exception nommée ici : ces lignes). **Coût** : celui de `replace_references`, borné et sans allocation (amendement 34 point 10). **Essais** : `map_entity_references_walks_no_item_of_a_list_of_numbers` (une valeur qui tient un handle et une liste de 1 000 `f32` : le compte d'essai `VISITED` reste sous le nombre de champs ; faute posée : un parcours qui descend dans chaque élément, plus de 1 000) ; `a_raw_handle_field_takes_its_entity` (une création dont un champ `RawHandle` nomme une entité en attente : le handle réel y est ; faute posée : `replaced_handle` limité à `EntityHandle`) ; `a_reference_set_by_path_on_a_raw_handle_field_is_written` (`set_ref` sur un chemin qui finit sur un champ `RawHandle` : écrit, aucun refus compté ; faute posée : `leads_to_entity` qui compare le nom stable, refusé et compté, vu rouge). Lot : **`lot/P1-audit-ecs-suite`** : `src/deferred/values.rs`, `src/storage/replay.rs` (`set_entity`), `src/lib.rs` (le réexport) | §3.8, §3.15, §4 |
| 5 | (`moteur-scene.md` C13 ; **tranche**, rien ne change) **`ValueVisitor` garde des méthodes sans corps par défaut.** Le constat propose des corps vides par défaut, pour les dix-sept méthodes vides du visiteur des chemins de références de la scène (`PathHandles`). **Écarté** : `ValueVisitor` est ce sur quoi tout écrivain est bâti (§3.14 : le TOML de la scène et des réglages, l'empreinte, les commandes, le réseau) ; sans défaut, une sorte de valeur ajoutée à `ValueKind` ne compile plus dans aucun écrivain qui l'oublie ; avec un défaut vide, elle y serait jetée en silence (un champ perdu à l'enregistrement, une empreinte qui ne le voit pas : un résultat faux). Dix-sept lignes vides dans un seul visiteur coûtent moins. Après le point 4, `PathHandles` ne sert plus qu'à `each_handle_at` (les chemins des références). Aucun lot | §3.14, §11 |
| 6 | (`moteur-reglages.md` C2 ; **précise** l'amendement 27 point 8) **Le monde distingue deux ensembles de réglages par `SettingSetDecl::address`** (`reglages.md` amendement 29), la fonction unique de `t3dd_settings` ; la copie privée `declaration_address` de `src/resource/settings.rs` (l. 34 à 40), qui devait « rester la même règle » par un commentaire, est retirée, et son commentaire avec. Aucun coût (la fonction est en ligne). Lot : **`lot/P1-audit-reglages`**, exception : ces lignes de `crates/t3dd_ecs/src/resource/settings.rs` | §3.10 |
| 7 | **Ordre des lots** (aucun n'est lancé par cet amendement) : celui du tableau « Ordre des lots de l'audit du 2026-12-05 » de `core.md` amendement 36, le seul texte de cet ordre (M-1 et m-4 de la conformité du groupe 2). Pour ce design : `lot/P1-audit-ecs-suite` (ligne 8 ; points 1 à 4, et `frame.md` amendement 33) attend `lot/P1-audit-socle` (`crates/t3dd_frame/src/step/template.rs`) ; `lot/P1-audit-test-support` l'attend (`crates/t3dd_ecs/tests/l5_world/commands.rs`, qui prend `HostFacts` et appelle `at_row`) ; `lot/P1-audit-scene` (ligne 9) l'attend (points 2 et 3 de `scene.md` amendement 23) ; `ecs-verdicts-par-type` (ligne 10) attend lui et `lot/P1-audit-scene` (`src/deferred/values.rs`, `src/entity/world.rs`, et les appelants de `t3dd_scene`) ; `lot/P1-audit-reglages` (ligne 2) tient seul `src/resource/settings.rs`. `lot/P1-audit-ecs`, qu'il attendait, est fusionné (`668159faf`) ; `lot/P1-core-L7b` ne tient dans `t3dd_ecs` que `src/registry/error.rs`, que ce lot ne touche pas | §14 |

**Amendement 36, « Les aides d'essai de l'ECS, écrites une fois » (2026-12-07 ; écrit par l'agent qui conduit d'après la relecture complète de la seconde partie de la chasse aux doublons ordonnée par le mainteneur le 2026-12-07, branche `lot/doublons-2` ; validé par : DEC-233, par l'agent qui conduit, le 2026-12-07, en l'absence du mainteneur (DEC-090) ; amendement de précision : il écrit les aides d'essai que la réunion des copies a rendues communes ; aucune promesse retirée (DEC-264), aucun réglage, aucun `unsafe`, rien qui entre dans un build livré (les deux barrières de `docs/regles/07-conventions-rust.md`) ; précise l'amendement 33 et l'amendement 35)** : les aides d'essai partagées de `t3dd_ecs` vivent dans `src/test_support.rs`, sous les deux barrières : `types_of`, `type_key`, `close_step`, `step_versions`, `never_built`, `system_by_hand`, `give` ; `tests/common/type_key.rs`, que l'amendement 33 nommait, est retiré, son aide reprise par `test_support::type_key` ; les compteurs d'essai par fil (`thread_counts`) sont sous `cfg(test)` et comptent aussi les colonnes cherchées (`RESOLUTIONS`). `type_key` et `give` sont génériques : ce sont des aides d'essai, jamais une interface entre crates livrées. Le statut et le bloc « Validation » ne changent pas.

**Amendement 37, « Les coûts de la propagation se retirent » (2026-12-07 ; écrit par l'agent qui conduit d'après la relecture des corrections de la seconde conformité finale du lot `core-L7b` ; validé par : DEC-233, par l'agent qui conduit, le 2026-12-07, après deux conformités finales du lot `core-L7b` (`.claude/worktrees/comptes-rendus/conformite/core-L7b-conformite-finale-2026-12-07.md` et `…-finale-2-2026-12-07.md`, tout versé) et sept tours de relecture complète, les dernières retouches faibles relues par lui (DEC-243) ; amendement de précision : il ajoute un retour à l'état de départ, aucune promesse retirée (DEC-264), aucun réglage, aucun code d'erreur, aucun `unsafe` ; précise l'amendement 27 point 4 ; se valide avec `frame.md` amendement 35 point 9)** : `World::clear_propagation_costs(&mut self) -> Result<(), EcsError>` (`src/spatial/calibrate.rs`) remet les coûts de la propagation d'un monde à l'état d'avant toute mesure (`HierarchyTable::costs` à `None`) : le choix de forme revient à la série, comme un monde qui n'a jamais reçu de coûts. Le conducteur l'appelle, par le nœud S6 du lot de service, quand les workers de frame passent sous deux (`frame.md` amendement 35 point 9) ; repasser à deux ou plus redonne des coûts par `set_propagation_costs`. Un monde sans hiérarchie n'a rien à reprendre. **Essai** `costs_cleared_go_back_to_the_series` (`src/spatial/tests.rs`). **Fichiers de `core-L7b`** dans cette crate : `src/spatial/calibrate.rs`, `src/spatial/tests.rs`, cela seulement. Le statut et le bloc « Validation » ne changent pas.

**Amendement 38, « La liaison au stockage lue une fois ; la machine et le monde des essais » (2026-12-07 ; écrit par la session de la chasse aux doublons, branche `lot/doublons-3`, repris après sa conformité du 2026-12-07 (`.claude/worktrees/comptes-rendus/conformite/doublons-3-conformite-2026-12-07.md`) ; validé par : DEC-233, par l'agent qui conduit, le 2026-12-07, après la relecture complète des corrections, la conformité courte de la reprise (aucun écart grave ; ses quatre écarts corrigés à `25a1d3cb3`) et `tools/check.sh` complet passé ; amendement de précision : il écrit une fois ce que plusieurs crates écrivaient chacune ; aucune promesse retirée (DEC-264), aucun réglage nouveau, aucun `unsafe`) : (1) **Au §4 s'ajoute** `StorageBinding::of_world(binding, world)`, publique : la liaison du stockage du monde `world` que porte `binding`, refusée (`ecs.bind_wrong_value`) pour une valeur qui n'est pas une liaison du stockage ou pour un autre monde ; la seule lecture d'une liaison par un nœud qui prend une part du stockage, dans cette crate (`bind_share`) et dans les crates qui font des nœuds d'un pas (`t3dd_frame` : nœuds des lectures de la frontière et de la publication) ; rien ne change de ce que voit un nœud ni de son coût (même lecture, même comparaison). (2) Internes, chacune écrite une fois dans `registry/detached.rs`, à côté du magasin détaché qui les a vues naître : `stage_from_source` (la mise en attente d'une valeur par une colonne, pour le magasin à clé et le magasin dense) et `push_ranked` (l'ajout d'une ligne à une table, refusé quand son rang ne tient plus sur 32 bits ; employé par `deferred/`, `event/` et `registry/`). (3) `test_support::test_facts` (la machine de la plupart des essais, déplacée de `registry/rules.rs`, qui la réexporte aux essais internes) et `test_support::test_world` (un monde des types donnés sur cette machine), sous les deux barrières ; les copies des essais de `t3dd_gpu`, `t3dd_input`, `t3dd_link` et de `tests/l5_architectures.rs` sont retirées. (4) (tour 4) **Les copies des réglages d'un monde** (`resource/settings.rs`, §3.10) tiennent un `PublishedCopies` de `t3dd_settings` et la version de chaque copie, au lieu de refaire sa table, ses champs changés, ses rangs et sa liste des ensembles touchés (`reglages.md` amendement 32) ; leurs champs changés sont effacés à l'installation, comme avant, et les refus de leur naissance oubliés (`forget_refused`), que le monde ne gardait pas avant ; deux essais (`resource/settings.rs`) éprouvent la naissance (toutes les copies à la version donnée, rien de marqué, aucun refus gardé) et l'écriture (seule la version de l'ensemble écrit avance, son champ marqué) ; l'essai de l'effacement passe à `t3dd_settings`. (5) (tour 4, repris après `lot/P1-audit-socle`) La clé qui range les poignées d'une extraction (`deferred/extract.rs`) est `RawHandle::to_word` (`core.md` amendement 40 point 7), au lieu d'une écriture à elle ; seul compte qu'elle soit la même au tri et à la recherche. Le statut et le bloc « Validation » ne changent pas.

**Amendement 39, « Ce que le code de l'amendement 35 a précisé » (2026-12-07 ; écrit par l'implémenteur de `lot/P1-audit-ecs-suite` ; validé par : DEC-233, par l'agent qui conduit, le 2026-12-07, après trois tours de relecture complète et la conformité du lot (`.claude/worktrees/comptes-rendus/conformite/p1-audit-ecs-suite-conformite-2026-12-07.md`, les remplacements des points 2, 7, 8 et 9 jugés remplacements et non retraits, ses textes faux corrigés à `191823fa4`) ; le point 11, retrait décidé par le mainteneur (DEC-307), d'après le code des points 1 à 4 de l'amendement 35 ; amendement de précision, **sauf le point 11, une promesse retirée sur décision du mainteneur** (questionnaire du 2026-12-07, « Même résultat partout », DEC-307, selon DEC-264) ; aucun réglage, aucun code d'erreur neuf, aucune commande, aucun `unsafe`)** : (1) **Ce qu'est un nœud « coupé »** (précise l'amendement 35 point 1 (a) et (d), qui disent « un nœud coupé » sans le définir hors de `single`) : un nœud qui change la structure est coupé quand une requête lui donne ses blocs (`claim_blocks`, `NeedBuild::driven`) **et** qu'il n'est pas `single` ; le champ `cut` de `SystemNode` le garde, décidé par les déclarations, jamais par la machine. Un système sans requête (seulement un écrivain, une boîte d'envoi, un `WakeAt`) a toujours un seul bloc, le même sur toutes les machines : son ordre d'écriture fait foi comme celui d'un nœud `single`, et rien n'y est refusé. Sans cette précision, chaque enregistrement d'un tel système (un événement envoyé seul, une création à chaque passe) aurait été refusé, aucune requête ne pouvant dire sa ligne. (2) **`StorageBinding::of_world` (amendement 38 point 1) est remplacée par `StorageBinding::for_node`, plus stricte (un refus de plus)** : un remplacement, pas une promesse retirée. `for_node` fait la même lecture et les mêmes refus que `of_world` (`ecs.bind_wrong_value` pour une autre valeur ou un autre monde), plus celui des types d'un autre gel (`ecs.types_changed`), que l'amendement 35 point 2 demande ; elle reste la seule lecture d'une liaison par un nœud qui prend une part du stockage, ce que l'amendement 38 promettait. Tous les appelants de `of_world` (`bind_share`, les nœuds 2 et 9 de `t3dd_frame`, le nœud d'essai de `tests/l5_world/graph.rs`) passent la marque de leur gel ; garder `of_world` sans appelant serait du code mort. (3) **`DeferredCells` ne garde plus de copie de la table des références** (amendement 35 point 3) : il ne garde que `any_references`, lu du gel à la création du monde et au regel ; `DeferredCells::may_hold_references` est retiré et ses trois appelants lisent `FrozenTypes::may_hold_references` (`deferred/plan.rs`, et une ligne chacun de `deferred/batch.rs` et `deferred/extract.rs`, hors de la liste du lot). (4) **Une création refusée pour sa ligne** (amendement 35 point 1 (d)) garde son enregistrement, à la ligne du dernier enregistrement du bloc (aucun tri provoqué), marqué refusé, ses valeurs non prises ; le plan la compte refusée comme toute création refusée, et `rows_unsaid` la compte une fois ; les autres enregistrements refusés pour leur ligne sont comptés au journal de la voie (`refused` et `rows_unsaid`). Un écrivain d'un bloc pris par `StorageShare::write_deferred` repart de la ligne que sa case a gardée (zéro pour un bloc neuf) et ne refuse rien : son appelant dit ses lignes par `at_row`. (5) **`RunRows`** est aussi `ExactSizeIterator` (sa longueur restante, lue par `zip`) ; `ChunkView::rows` se prend autant de fois que voulu avant `split`. (6) **Les systèmes d'essai qui enregistraient sans ligne dite la disent désormais par leurs vues** (une contrainte d'usage de l'amendement 35 point 1 (d), non une promesse) : `src/spatial/table_tests.rs` (`destroy_ranked` détruit dans l'ordre des lignes, que l'essai rend celui des rangs en donnant `Doomed` dans cet ordre ; il triait ses handles, l'ordre que le point 1 refuse), `src/stage/tests.rs` (`spawner`), `tests/l6a_world/support.rs` (`wrap`, `falter`, `sprout`, `bloom`), `tests/l6b_world/support.rs` (`settle`, et `wave`, bâti seulement, qui crée dans son parcours au premier rang de chaque bloc), `tests/l7_spatial/deferred.rs` (`rearrange`) et `crates/t3dd_frame/tests/l3b_cases/tally.rs` (`send_by_blocks`) ; tous hors de la liste du lot sauf `l6a_world/support.rs`. (7) **`replace_references` est remplacée par `map_entity_references`** (amendement 35 point 4 (a), qui nommait `replace_references` « qui l'appelle ») : la fonction interne n'était plus qu'une enveloppe d'une fermeture dans une autre, un appel dynamique de plus par référence remplacée ; ses trois appelants (le plan, `deferred/plan.rs` ; la résolution d'un lot de création, `deferred/batch.rs` ; l'extraction, `deferred/extract.rs`) et ses essais appellent `map_entity_references` directement. Ce que le point promet tient : une seule écriture de la marche jugée des références, publique, que le moteur et `t3dd_scene` emploient. (8) **`at_row` sur l'écrivain prêté à un système rend `EcsError::RowSaidBySystem`** (amendement 35 point 1 (e), qui disait `NoSuchRow`) : une variante neuve qui garde le code existant `ecs.no_such_row` (aucun code neuf) et dont le texte dit « `at_row` is forbidden in a system » et nomme ce qui dit la ligne (`for_each`, `ChunkView::rows`, `RunRows::say`) ; `src/registry/error.rs`, que l'amendement 35 point 1 (d) disait non touché (il était alors tenu par `lot/P1-core-L7b`, fusionné depuis), gagne donc cette variante. (9) **`WorldStatus::rows_unsaid_first` garde le nom stable du système** (`Option<&'static str>`, vide pour un écrivain qui n'a jamais été qu'ajouté à la main par `World::add_writer` ; un `add_writer` sur un rang déjà préparé garde le nom que la préparation a posé) et non son rang (`Option<SystemId>`, ce que disait l'amendement 35 point 1 (d)) : un rang de nœud change de sens quand le graphe est rebâti, le nom non ; l'écrivain le tient (`Writer::name`, `src/deferred/lanes.rs`), posé par `add_graph_writer` à chaque préparation qui le nomme (`src/stage/graph.rs`, hors de la liste du lot, qui lui passe le nom du système) ; aucune allocation pendant le jeu. (10) Une marche refusée dès son entrée (un type à clé lu par suites, ou lu en `&T` ligne à ligne, ou suivi par `for_each_changed`) laisse la ligne « non dite » sans rien écrire : avec le point 11, seules les marches disent une ligne et toutes la remettent à « non dite » en sortant, et deux marches d'une même requête ne s'emboîtent pas (`&mut`), si bien qu'à l'entrée d'une marche la ligne n'est jamais dite ; la remise ajoutée au premier tour de relecture sur ces chemins de refus est retirée, faute de cas qui l'atteigne. (11) **Retiré sur décision du mainteneur, questionnaire du 2026-12-07 (« Même résultat partout »), DEC-307, selon DEC-264 : `get` et `get_mut` ne disent plus la ligne** (amendement 35 point 1 (b), « `get` et `get_mut` posent celle de l'entité quand elle est dans le bloc de la tâche »). Raison : qu'une entité lue par son identifiant soit ou non dans le bloc de la tâche dépend du découpage, donc de la machine ; un enregistrement fait après la lecture d'un voisin était gardé sur un cœur et refusé sur douze, contre A2. Seules les vues d'une ligne ou d'une suite disent la ligne (`for_each`, `for_each_changed`, le `for_each` d'un groupe, `ChunkView::rows` et `RunRows::say`) ; dans un nœud coupé, un enregistrement fait après un `get` ou un `get_mut`, hors d'un parcours, est refusé sur toutes les machines et compté dans `rows_unsaid`. Le bloc de la tâche résolu une fois par appel du corps (`Query::task_chunk`) n'a plus de lecteur et est retiré. Essai : `a_record_after_get_mut_is_refused_at_every_block_size` (`tests/row_order.rs`, le même compte de refus et le même monde en un et en trois blocs ; faute posée : `get_mut` qui dit la ligne, vu rouge) ; les essais qui disaient la ligne par `get_mut` prennent `rows().rev()`. **Conséquence sur l'essai `a_record_before_any_walk_is_refused`** (amendement 35 point 1, son second cas, « deux blocs dans une même tâche, le corps du premier finissant par un `get_mut` ») : aucun corps ne finit plus sur une ligne dite (toute marche se termine sans ligne dite, et une lecture par identifiant n'en dit aucune), si bien que le bloc suivant d'une tâche ne reçoit jamais de ligne du bloc d'avant ; la remise du curseur au début de chaque corps (`DeferredWriter::lend_to_system`) reste nécessaire, la case du bloc donnant sa ligne gardée (zéro pour un bloc neuf), et l'essai l'éprouve à chaque bloc (faute posée : pas de remise, vu rouge) ; le cas « remise faite seulement au début de la tâche » n'a plus de chemin et l'essai ne le prétend plus. Le statut et le bloc « Validation » ne changent pas.

## 16. Validation

> Réservé au mainteneur. Un agent ne remplit jamais ce bloc.

- Statut : VALIDÉ
- Date : 2026-11-19
- Décision et remarques : validé par le mainteneur, questionnaire du 2026-11-19 (DEC-225) ; lignes écrites à sa demande par l'agent qui conduit. Les points « à trancher par la mesure » gardent leur défaut jusqu'à leur mesure (DEC-223).
