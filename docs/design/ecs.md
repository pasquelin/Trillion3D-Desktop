# Design — Le monde : entités, composants, systèmes, réflexion

| | |
|---|---|
| **Chantier** | P1 |
| **Statut** | BROUILLON |
| **Date** | 2026-11-17 (première passe ; les choix marqués `[à mesurer : banc préparatoire prep-ecs, Q-ECS…]` attendent le banc demandé, ceux marqués `[à accorder avec …]` attendent l'accord avec les designs écrits en même temps) |
| **Specs d'entrée** | `docs/specs/core-modele-objet.md` ; pour D12 : `docs/specs/reseau.md` (flux 6, EX-21 à EX-28), `docs/specs/monde.md` (4.4, EX-19 à EX-26) ; à connaître : `core-boucle-de-frame.md`, `core-taches-threads.md` (6.9, machine de référence) |
| **Crates concernées** | `t3dd_ecs`, `t3dd_ecs_macros`, `t3dd_reflect`, `t3dd_reflect_macros` |
| **Designs dont celui-ci dépend** | `docs/design/core.md` (BROUILLON, seconde passe) et `docs/design/commandes.md` (BROUILLON, seconde passe), versions committées sur `develop` le 2026-11-17 ; écrits en même temps : `ordonnanceur.md`, `frame.md`, `reglages.md` (§13, « Attendu de… ») ; `scene.md` s'écrit après celui-ci et s'appuie sur lui (§3.15) |

Sources de ce design, lues le 2026-11-17 : les specs ci-dessus ; `docs/plan/P1-coeur.md` en
entier ; les décisions DEC-083, DEC-086, DEC-091 à DEC-102 ; `core.md` et `commandes.md` ; le
source des candidates à la version citée (`bevy_ecs` 0.20.1, `hecs` 0.11.2, `secs` 0.1.0,
téléchargés depuis le registre public) ; des recherches sur le web citées là où elles servent ;
deux essais compilés hors du dépôt (§10, « Frontières non Rust »). Rien ici ne vient du source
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
- **la préparation de la réplication** (D12) ;
- **la réflexion** (`t3dd_reflect`) : une seule description statique de chaque type, d'où
  viennent les schémas des commandes et des réglages, la sérialisation de la scène,
  l'inspecteur de l'éditeur et la réplication ;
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
| Créer des milliers d'entités par frame sans allocation individuelle, sans verrou et sans recherche de nom : une réservation atomique, puis une écriture dans le tampon de la tâche | `OBJ-F4`, `OBJ-F5`, `OBJ-F6` : verrou global de la table d'objets, ajout sous verrou à trois à cinq index, une allocation de tas par objet | `bench/ecs-structure` (banc annoncé) : 100 000 créations et destructions par pas, 0 allocation du tas en régime établi (C-2), temps publié ; test : création depuis 8 tâches en même temps, aucun verrou |
| Une population immobile ne coûte rien à ceux qui la lisent : un système dont aucune entrée n'a changé ne tourne pas ; un système qui tourne saute les colonnes, puis les blocs, qui n'ont pas changé | `OBJ-F19` : Mass reparcourt tous les blocs qui correspondent à chaque passage ; `OBJ-F2` : le ramasse-miettes refait tout | `bench/ecs-changement` (banc annoncé) : lecteur de 1 000 000 d'entités, 0 % modifiées, **moins d'1 µs** `[à mesurer : banc préparatoire prep-ecs, Q-ECS4]` ; C-5 côté CPU (`frame.md`) |
| Les changements de structure différés s'appliquent dans un ordre fixé **sans clé fournie par l'auteur**, identique à 1 et à 8 workers, et leur application se fait **en parallèle par type de composant**, sans allocation | `OBJ-F22` : application en série sur le thread de jeu, une commande allouée par type, en fin de phase. Hors Unreal, la référence la plus récente (Unity Entities) rend l'ordre déterministe seulement si l'auteur fournit une clé de tri, et rejoue sur un seul thread (§8, état de l'art) | test « même monde à 1 et à 8 workers » (empreinte identique) ; `bench/ecs-structure` : application de 100 000 changements, temps à 1 et 8 workers |
| Aucune pause liée à la taille du monde : ni ramasse-miettes, ni compactage, ni passe périodique sur les marques de changement (`bevy_ecs`, qui marque par ligne, repasse sur toutes ses marques à intervalle, pour leur rebouclage) | `OBJ-F1`, `OBJ-F3` : marquage complet environ une fois par minute ; `OBJ-F21`, CL-19 : compactage budgété à chaque frame | test : sur 10⁷ versions simulées, aucune opération ne touche un bloc qui n'a pas été écrit ; C-6 à partir de P2 |
| Le parallélisme se déduit des accès déclarés : deux systèmes en conflit ne tournent jamais ensemble (refusé à la construction du graphe, avant toute frame), et un accès non déclaré est refusé à l'exécution sans attendre, au lieu de corrompre une donnée ; aucun contrôle par ligne pendant le parcours (§3.9) | `FRM` (`core-boucle-de-frame`) : frame séquentielle sur le thread de jeu, parallélisme optionnel par fonction ; Mass : graphe d'accès, mais exécution liée au modèle objet (`OBJ-F20`) | C-4 : `bench/ecs-scaling`, efficacité ≥ 80 % à 8 cœurs performance ; essais compilés A et B (§10) |
| Positions du monde en `f64` partout, sans déplacement d'origine : une position a le même sens sur toutes les machines, sans conversion | `WLD-F9` : déplacement d'origine sur 32 bits qui réécrit toutes les positions visibles, sur le thread de jeu ; flux 6 de `reseau.md` : conversion vers l'origine commune à chaque envoi | test d'exactitude à 2⁴² unités de l'origine ; `prep-maths` M9 pour la conversion relative à la caméra |
| Une réflexion **statique** : aucune inscription au démarrage, aucun appel virtuel par champ sur le chemin de copie, une seule description pour les commandes, les réglages, la scène, l'éditeur et le réseau | `OBJ-F9`, `OBJ-F10` : chaque propriété est un objet à une trentaine de méthodes virtuelles ; enregistrement de toutes les classes et création de tous les objets par défaut au démarrage | test : aucune allocation ni écriture d'état global avant `main` ; banc annoncé `bench/reflect` ; banc annoncé `bench/macros-expansion` (budget : celui de `serde`, `[à mesurer : banc préparatoire prep-ecs, Q-ECS8]`) |

## 2. Exigences reprises des specs

### `core-modele-objet.md`

| Exigence | Prise en compte |
|----------|-----------------|
| `EX-1` identité d'entité stable, comparable, sans coût mémoire notable, qui détecte la réutilisation | §3.3 : `EntityRef`, handle de 8 octets (`define_handle!` de `core.md`), génération retirée au lieu de reboucler |
| `EX-2` pas de pause liée à la taille du monde ; libération différée bornée par frame | aucune libération différée : une entité détruite l'est au point d'application de sa frame (§3.8) ; aucune passe globale (§3.6) |
| `EX-3` monde immobile : aucun travail proportionnel à sa taille | §3.6 (systèmes sautés, colonnes et blocs sautés) ; §6.5 |
| `EX-4` milliers de créations par frame sans allocation individuelle, sans verrou global, sans recherche de nom | §3.3 (réservation atomique), §3.8 (tampons de tâche), §6 (blocs de réserve) |
| `EX-5` parcours linéaire des données chaudes | §3.4 : colonnes par type, blocs contigus ; boucle chaude compilée en instructions vectorielles, sans contrôle de bornes (essai, §10) |
| `EX-6` transformations hiérarchiques sans propagation récursive immédiate ; cohérence à un point défini | §3.12 : propagation au point de synchronisation qui suit la simulation, seulement des sous-arbres modifiés |
| `EX-7` description des types sans coût sur les chemins chauds ; métadonnées d'éditeur absentes du jeu final | §3.14 : deux niveaux de description ; le niveau « textes » ne se compile que sur demande |
| `EX-8` valeurs par défaut par type, instanciation depuis un modèle, instances qui ne copient que les différences | §3.14 (défaut décrit par la réflexion) ; la politique d'écart d'une instance à son modèle est à `scene.md` (§3.15) |
| `EX-9` références souples par chemin vers des ressources non chargées, état « non chargée » explicite | renvoi `assets.md` (P4) ; le monde stocke la poignée qu'il lui donnera, comme une donnée `Copy` (§3.15) |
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
| `Q-1` services nécessaires à une entité pure (projectile) | S1 (`EntityRef`), S2 (génération), S5 (requête par type), S11 (événements) : c'est tout ce qu'elle paie. S4, S7, S10, S14 (nom, défauts, hiérarchie, identité stable) ne coûtent qu'aux entités qui portent `Name`, `ChildOf`, `StableId` ; S6 (description) est statique, dans le binaire, pas dans l'entité |
| `Q-2` libération d'un asset partagé | pas la même règle qu'une entité : renvoi `assets.md` ; le journal des changements de structure (§3.6) lui dit quand un composant qui tient une poignée d'asset apparaît ou disparaît |
| `Q-3` ressources externes libérées par un autre thread | un composant de rôle « exécution » (§3.5) retiré ou une entité détruite laisse un enregistrement au journal de structure ; le système qui possède la ressource (rendu, physique) la rend après les frames en vol, dans sa propre file (`frame.md`, `gpu.md`). Le monde ne retarde rien |
| `Q-4` granularité de l'identité hiérarchique | par entité (`StableId`) ; le chemin se calcule à la demande (`scene.md`) |
| `Q-5` où s'arrête la réflexion | niveau « exécution » partout, jeu livré compris (sérialisation des sauvegardes, réseau, commandes) ; niveau « textes » (documentation, catégories, libellés) seulement si le build le demande (§3.14) |
| `Q-6` modèles de valeurs par défaut avec des types connus à la compilation | le défaut est une fonction du type, décrite par la réflexion (`TypeDesc::default_value`) ; aucun objet par défaut créé au démarrage |
| `Q-7` contrat d'un événement | différé seulement : visible à partir de l'étape suivante de la même frame, jusqu'à la fin de la frame suivante (§3.10). Aucun rappel synchrone : les réactions sont des systèmes |
| `Q-8` une référence entre la mort et le retrait | il n'y a pas d'entre-deux : une destruction demandée prend effet au point d'application ; avant, l'entité vit et se lit ; après, toute lecture rend `Stale` (§3.3) |
| `Q-9` référence à un asset sans possession | une poignée générationnelle d'asset, `Copy`, dans un champ de composant ; la vie de l'asset est à `assets.md` |
| `Q-10` données partagées par un groupe, données par bloc | pas de regroupement des blocs par valeur (il fragmente : CL-19). Une valeur partagée est une ressource (une table), désignée par un handle dans un composant. Les données par bloc ne sont pas retenues : ce qu'elles servent (bornes d'un bloc pour l'élimination) se calcule dans la structure du système qui en a besoin (P3) |
| `Q-11` données éparses ou archétypes plus nombreux | les deux mécanismes, au choix du composant : stockage dense par archétype (défaut) ou magasin par clé, hors archétype, pour ce qui s'ajoute et se retire souvent ou n'existe que sur quelques entités (§3.5) |
| `Q-12` taille de bloc | réglage `ecs.chunk.target_bytes` (somme des colonnes de l'archétype), défaut proposé 64 Kio, puissance de deux de lignes `[à mesurer : banc préparatoire prep-ecs, Q-ECS2]` |
| `Q-13` niveaux de détail et cadence variable | au-dessus du socle : `frame.md` (cadence par système) et P6 ; le socle fournit les commutateurs, qui retirent une entité d'un parcours sans la déplacer |
| `Q-14` hiérarchie de transformations pour des entités légères | dans le socle (§3.12), propagée par sous-arbres modifiés seulement |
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
| `EX-24` membres répliqués connus du moteur ; aucun changement perdu par oubli | §3.14 : drapeau `replicated` par champ dans la réflexion ; §3.6 : la marque de ligne est posée par l'accès en écriture lui-même, pas par le code de jeu |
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
| `Q-16` marquage produit par le stockage contre sondage membre par membre | marquage par le stockage : aucune ligne non marquée n'est comparée ; son coût d'écriture se mesure `[à mesurer : banc préparatoire prep-ecs, Q-ECS3]`, son gain sur le banc annoncé `bench/ecs-changement` |
| `Q-17` historique de versions par connexion ou un seul repère | un seul repère (la dernière version acquittée) suffit pour l'état courant ; l'historique des valeurs pour la compression par écart est à P9 |

Les autres questions de `reseau.md` (transport, pertinence, prédiction, temps, sécurité)
relèvent de P9.

### `monde.md` (ce qui touche au stockage des positions)

| Exigence | Prise en compte |
|----------|-----------------|
| `EX-19` positions de jeu et de physique en double précision sur toute la plage | §3.12 : `WorldPosition` de `t3dd_math` (trois `f64`) dans `Placement` et `GlobalPlacement` |
| `EX-22` aucune dépendance au recentrage d'origine | aucun recentrage dans le monde (§3.12) |
| `EX-24` erreur sous un seuil réglable sur toute la plage ; les copies en précision réduite se déduisent de la position canonique | la position canonique est `f64` ; les copies `f32` (rendu, audio, navigation) se calculent à l'extraction depuis elle et ne sont jamais écrites dans le monde (§3.12) |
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
| la réflexion porte la documentation des champs, les bornes, les unités, les motifs, et des noms identiques à ceux de `serde` | §3.14 : `FieldDesc` porte `doc` (niveau « textes »), `range`, `length`, `pattern`, `unit` ; noms en `snake_case` ; l'identité avec `serde` se garantit par une seule source (§3.14, à accorder) |
| le monde implémente `WorldAccess` : accès par type en lecture et en écriture, lectures parallèles à la frontière | §3.16 |
| l'empreinte du monde pour les tests (`effect_matches_reach`) | §3.16 : `World::fingerprint` |

## 3. Architecture

### 3.1 Les crates et leur graphe

```text
couche 0  t3dd_base, t3dd_alloc, t3dd_collections, t3dd_journal, t3dd_math   (core.md)
couche 1  t3dd_tasks                                                         (ordonnanceur.md)
          t3dd_reflect         description statique des types           ← base, collections, math ; aucune dépendance tierce
          t3dd_reflect_macros  #[derive(Reflect)]                         ← syn 3, quote, proc-macro2
          t3dd_command         (commandes.md)                             ← reflect, …
          t3dd_settings        (reglages.md)                              ← reflect, command
          t3dd_ecs             le monde                                   ← base, alloc, collections, journal, math,
                                                                             reflect, tasks, command, settings ; atomic_refcell
          t3dd_ecs_macros      #[derive(Component)], #[system], …         ← syn 3, quote, proc-macro2
          t3dd_frame, t3dd_scene, t3dd_module                             ← ecs
```

Sans cycle : `t3dd_reflect` ne connaît ni le monde ni les commandes ; `t3dd_command` lit la
réflexion pour ses schémas et définit le trait `WorldAccess` que le monde implémente
(§3.16) ; `t3dd_ecs` dépend de `t3dd_command` pour déclarer ses commandes, de
`t3dd_settings` pour ses réglages, de `t3dd_tasks` pour ses nœuds de graphe et le contexte
de tâche par lequel une tâche atteint le monde (§3.9). `t3dd_settings` ne doit pas dépendre de `t3dd_ecs` `[à accorder avec
reglages.md]`. Aucune de ces quatre crates n'a de script de build (DEC-094) ; les deux crates
de macros sont des crates `proc-macro` légères (`07-conventions-rust.md`).

**Le choix structurant : notre ECS, en Rust sûr, rangé par type de composant.** Il est pesé
sur les trois critères de DEC-102 au §10 (table des besoins, mesure demandée, réversibilité).
En bref : `bevy_ecs` ne laisse pas tourner deux systèmes sur le même monde en même temps
sur notre ordonnanceur sans `unsafe` de notre côté ; `hecs` le permet (emprunts vérifiés à
l'exécution, comme notre forme retenue, §3.9), mais n'a ni blocs, ni détection de
changement, ni ordre fixé des changements différés ; et aucune ne porte la réplication, les
versions de type et la description unique dont les commandes, les réglages, la scène et le
réseau ont besoin.
La vitesse du Rust sûr se mesure avant la porte (`prep-ecs`, Q-ECS1), avec une règle écrite.

### 3.2 Module au choix ou socle (DEC-101)

| Partie | Socle ou module | Ce qu'elle coûte quand rien ne l'utilise |
|--------|-----------------|-------------------------------------------|
| `t3dd_ecs`, `t3dd_ecs_macros`, `t3dd_reflect`, `t3dd_reflect_macros` | **socle**, toujours présent (`core.md` §3.2) : sans monde, aucun module n'a où ranger ses données ; sans réflexion, ni commande, ni réglage, ni scène | un monde vide : la table des entités réservée par blocs (aucun bloc tant qu'aucune entité n'existe), les magasins des types déclarés vides (aucune allocation avant la première ligne), les descripteurs statiques dans le binaire |
| hiérarchie et placement (`spatial`, dans `t3dd_ecs`) | **socle** : la scène, le rendu, la physique, l'audio et le réseau lisent tous le placement ; un module à part obligerait chacun à dépendre de lui | aucune entité qui a un parent : la propagation ne trouve aucune ligne marquée et ne fait rien (une comparaison de version de colonne) |
| préparation de la réplication (`Authority`, drapeaux de la réflexion) | **socle**, en données seulement : ce n'est pas un module, c'est la forme des données | aucun coût : des descripteurs statiques ; `NetIdentity` et l'envoi appartiennent au module réseau de P9 |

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

**Le handle.** `EntityRef` est déclaré par `define_handle!` de `t3dd_base` : `{ index: u32,
generation: NonZeroU32 }`, 8 octets, `Option<EntityRef>` aussi. Sa forme textuelle est celle de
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

**Créer sans verrou, en deux temps.** Pendant une étape, la liste des index libres est figée.
Une tâche qui crée une entité **réserve** un handle par une seule opération atomique
(décrément d'un curseur sur la liste libre ; quand elle est vide, incrément d'un compteur
d'index neufs). Le handle est utilisable tout de suite — on peut le mettre dans un autre
composant, l'envoyer dans un événement — mais l'entité n'existe qu'au point d'application de
son changement différé (§3.8). Lire une entité réservée rend `NotYetCreated`, distinct de
`Stale`. La table des entités ne grandit qu'au point d'application (un bloc de plus,
compté, jamais au milieu d'une étape). La création en deux temps existe chez Mass (spec,
4.6) ; ici la réservation est une seule opération atomique du processeur, en Rust sûr, sans
verrou.

**Détruire.** Au point d'application, la génération de l'index passe à la suivante : toute
lecture par un handle gardé rend `Stale` (EX-12, EX-13). Avant le point d'application,
l'entité vit et se lit (Q-8). Il n'y a pas d'état « détruite mais encore là ».

**Les autres identités, payées seulement par qui les porte.**

| Identité | Forme | Qui la porte | Où |
|----------|-------|--------------|-----|
| `EntityRef` | handle de session, 8 octets | toute entité | table des entités |
| `StableId` | 128 bits (`core.md` §3.3) | les objets d'un document (`scene.md`) | composant `StableIdentity` ; **index** `StableId → EntityRef` (table à adressage ouvert, `FastMap`) tenu par le monde, mis à jour au point d'application, pour les seules entités qui portent le composant |
| `NetIdentity` | 64 bits, jamais réutilisé dans une session (P9) | les entités répliquées | composant posé par le module réseau ; index tenu de la même façon |
| `Name` | nom interné (`NameId` de `core.md`) | les entités qui ont un nom lisible | composant ; aucune unicité imposée (le chemin et l'unicité dans un parent sont à `scene.md`) |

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
| `tracking` | `rows` (marque par ligne) ou `chunks` (marque par bloc seulement) ; défaut du réglage `ecs.change.default_tracking` |
| `toggle` | vrai si le composant a un commutateur (un bit par ligne, §3.5) |
| `role` | `authored`, `runtime` ou `derived` (§3.2) |
| `replicated` | voir §3.13 |

Au **gel** (avant la première frame, `commandes.md` le gèle au même moment), le monde donne
à chaque type une **clé** `ComponentKey(u16)` : rang dans l'ordre (ordre de démarrage du
module, puis nom stable). La clé est la même à chaque lancement et sur chaque machine qui a
les mêmes modules : elle peut servir dans une empreinte et sur le réseau. Un doublon de nom
stable fait échouer le démarrage en nommant les deux modules. Un type n'entre plus après le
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
Les deux se mesurent (`prep-ecs`, A3 à A5).

**Les blocs.** `rows_per_chunk` est la plus grande puissance de deux telle que la somme des
tailles des composants `dense` de l'archétype, fois le nombre de lignes, ne dépasse pas
`ecs.chunk.target_bytes` (défaut proposé : 64 Kio `[à mesurer : banc préparatoire prep-ecs,
Q-ECS2]`), bornée par `ecs.chunk.min_rows` et `ecs.chunk.max_rows`. Un bloc de colonne est un
`Vec<T>` de capacité fixe, alloué une fois : une colonne grandit d'**un bloc**, jamais par
réallocation de toute la colonne (`bevy_ecs` et `hecs` déplacent toute la colonne quand elle
grandit, lu dans leur source : un pic au milieu d'une frame, D15). Le dernier bloc est le
seul partiel. Un bloc vidé est gardé en réserve par colonne
(`ecs.chunk.spare_per_column`, défaut 1) pour qu'une population qui oscille autour d'une
frontière de bloc n'alloue rien ; le reste est rendu à l'étape `trim` (`core.md` §6.4).
Les types sans taille (étiquettes) n'ont aucune colonne : ils ne sont que dans l'archétype.

**Retirer une ligne : par échange.** La dernière ligne de l'archétype prend la place de la
ligne retirée, dans chaque colonne. Chaque archétype reste dense : seul son dernier bloc est
partiel. **Il n'y a donc rien à compacter**, jamais (Mass a besoin d'un compactage budgété à
chaque frame parce qu'il groupe ses blocs par valeur partagée : CL-19 ; ce design ne groupe
pas, Q-10). L'ordre des lignes n'est pas stable (CL-18), mais il est **déterministe** : il ne
dépend que de la suite des changements appliqués, qui l'est (§3.8).

**Commutateurs (EX-16).** Un composant déclaré `toggle` a, par bloc, un bit par ligne et le
nombre de bits allumés. L'éteindre ou l'allumer coûte un bit, sans déplacement ni changement
d'archétype ; une requête qui demande le composant **allumé** ignore les lignes éteintes et
saute en une comparaison les blocs où aucune ne l'est. C'est la forme d'un état qui change
souvent (« au repos », « visible », « actif »). Basculer un commutateur depuis un système est
une écriture déclarée sur ce composant (le bit appartient à son magasin) : elle se fait
pendant le parcours, sans changement différé.

**Magasin par clé (Q-11).** Un composant déclaré `keyed` ne fait pas partie de l'archétype :
son magasin est un ensemble épars — un tableau dense de `(EntityRef, T)` et une table de
pages d'index indexée par l'index d'entité (pages de 4 096 entrées de 4 octets, allouées
à la première entité de la page). Ajouter ou retirer coûte O(1) sans déplacer l'entité ;
parcourir est linéaire sur le tableau dense ; lire depuis une autre requête coûte une
lecture de page. C'est la forme de ce qui s'ajoute et se retire souvent (une marque de
dégât reçu, une cible courante) ou n'existe que sur peu d'entités. Le partage par étape et
la détection de changement sont les mêmes que pour un magasin dense.

**Disposition et machine de référence.**

- Les composants sont rangés **un tableau par type** (SoA au grain du composant, T-CPU-1) ;
  dans un composant, les champs restent ensemble (`Position { x, y, z }`). La boucle chaude
  sur les tranches d'un bloc se compile **sans contrôle de bornes et en instructions
  vectorielles NEON** (`fmul.4s`, `fadd.4s`, chargements par paires de registres de 128
  bits : constaté dans le code machine de l'essai, §10, toolchain 1.99.1, niveau `apple-m1`).
  Une disposition « champs séparés » pour les positions `f64` se décide par la mesure
  `[à mesurer : banc préparatoire prep-ecs, Q-ECS7]`.
- Un bloc de 64 Kio tient dans le cache de données de premier niveau d'un cœur performance
  (128 Kio) avec la colonne lue à côté de la colonne écrite ; le parcours parallèle donne à
  chaque worker des **plages contiguës de blocs**, la même plage d'une frame à l'autre quand
  la population ne change pas, pour que les données restent dans le L2 de 16 Mio de son
  groupe de quatre cœurs `[à mesurer : banc préparatoire prep-ecs, Q-ECS6]`.
- Aucun compteur partagé n'est écrit pendant un parcours : chaque tâche écrit ses propres
  blocs et son propre tampon (§3.8). Les seules données écrites par un thread et lues par
  un autre pendant une étape sont les curseurs de réservation d'entités, alignés sur 128
  octets (`CacheAligned` de `core.md`).

### 3.6 La détection de changement

**Les versions.** Une `WorldVersion(u64)` est donnée à chaque **exécution de système** et à
chaque **point d'application** : rang de l'exécution dans l'ordre topologique du graphe de
l'étape, à partir de la base de la frame. Elle ne vient ni d'une horloge ni d'un compteur
atomique : la même suite de frames donne les mêmes versions, à 1 comme à 8 workers. Deux
systèmes dont les accès se contredisent sont ordonnés par le graphe : celui qui passe
après a une version plus grande. Sur 64 bits, les versions ne rebouclent pas (2⁶⁴ à un
million par seconde : plus de 500 000 ans) `[à accorder avec ordonnanceur.md : il fournit
le rang ; avec frame.md : la base par frame]`.

**Trois niveaux, un seul mécanisme.**

| Niveau | Ce qui est gardé | Qui l'écrit | Qui le lit |
|--------|------------------|-------------|-----------|
| colonne | version du dernier changement d'une colonne (un archétype, un type) | l'écriture dans un de ses blocs | un système, pour savoir **s'il doit tourner** ; une requête, pour sauter la colonne |
| bloc | `changed` (dernier changement d'une ligne du bloc) et `bulk_changed` (toutes les lignes écrites d'un coup) | l'écriture par tranche (une fois) ou la première écriture d'une ligne | une requête filtrée par changement, pour sauter le bloc |
| ligne | décalage de 32 bits depuis l'**époque** du bloc (`u64`) | l'accès en écriture d'une ligne, **quand il écrit vraiment** | une requête filtrée par changement ; la réplication ; la scène ; l'extraction |

Une ligne a changé depuis `v` si `bulk_changed > v` ou si `époque + décalage > v`. Une
**ligne ajoutée** (création, ajout du composant, arrivée par déplacement) reçoit une marque
d'ajout dans la même colonne (une seconde colonne de décalages, seulement pour les types qui
déclarent qu'on peut filtrer leurs ajouts ; sinon l'ajout se lit au journal de structure).

**Deux façons d'écrire, deux coûts.**

- **Par tranche** (`&mut [T]` d'un bloc) : le bloc est marqué une fois, toutes ses lignes
  comptent comme changées (`bulk_changed`). Coût : une écriture par bloc. C'est la forme des
  boucles vectorisées. Elle est pessimiste comme celle d'Unity (qui marque tout bloc pris en
  écriture), mais seulement quand on la choisit.
- **Ligne par ligne** (`Mut<T>`) : la ligne n'est marquée que si l'accès en écriture est
  réellement pris (déréférencement mutable) ; un parcours qui ne fait que lire à travers un
  `Mut` ne marque rien. Coût : une écriture de 4 octets par ligne écrite, et une écriture
  par bloc touché. Une méthode `set_if_changed(value)` compare avant d'écrire.

Le marquage par ligne est le défaut `[à mesurer : banc préparatoire prep-ecs, Q-ECS3]` ;
un type déclaré `tracking = chunks` n'a pas de colonne de marques (4 octets de moins par
ligne), et ses lecteurs filtrés voient tout le bloc comme changé.

**Pas de passe périodique (D15, D16).** Quand une écriture tombe à plus de 2³² versions de
l'époque de son bloc, le bloc **se rebase**, une fois, au moment de cette écriture : la nouvelle
époque est `version − 2³¹` ; les décalages des lignes changées dans les 2³¹ dernières versions
sont recalculés exactement, les plus anciens sont ramenés à zéro (« changé à l'époque », donc
plus ancien que la dernière exécution de tout lecteur récent). Coût : une passe sur les
lignes **de ce bloc**, au plus une fois par 2³¹ versions et par bloc écrit ; un bloc jamais
écrit n'est jamais touché. Aucun changement n'est jamais perdu (pas de faux négatif) ; un
lecteur qui n'a pas tourné depuis plus de 2³¹ versions voit le bloc comme changé (faux
positif admis). `bevy_ecs` 0.20.1 garde des marques de 32 bits et repasse sur **toutes** à
intervalle (`check_change_ticks`, `CHECK_TICK_THRESHOLD` = 518 400 000, lu dans son
source) : ce coût proportionnel au monde n'existe pas ici. Essai à l'appui (§10).

**Les systèmes réactifs (D16).** Un système déclare ce qu'il **lit** (colonnes d'un type,
ressources, événements). Par défaut il est **réactif** : avant de le lancer, l'exécutant
compare la version de chaque colonne et ressource lue à la version de sa dernière exécution ;
rien n'a changé, il ne tourne pas, et c'est compté (`system.list` le montre). Un système
déclaré `always` tourne à chaque passage (un générateur sans entrée). La version de chaque
colonne est une valeur atomique de 64 bits, lisible par l'étape « plan » du nœud sans
emprunter le magasin ; elle n'est écrite que par un système qui écrit cette colonne, et le
graphe ordonne l'écrivain avant le lecteur. Un système qui
dépend du temps lit la ressource d'horloge du pas (`frame.md`) : elle change à chaque pas,
il tourne — sauf en pause, où rien ne change. Coût de la décision : une comparaison par
colonne lue (au plus quelques centaines pour un système qui lit beaucoup d'archétypes),
aucune lecture de donnée.

**Le journal de structure.** Chaque point d'application ajoute, pour chaque changement de
structure, un enregistrement de taille fixe `{ version, entity, kind }` où `kind` est
création, destruction, ajout de `K` ou retrait de `K`. C'est un anneau de capacité fixe
(`ecs.log.capacity_records`), gardé sur `ecs.log.retained_versions` ; un lecteur en retard
reçoit « trou » (première et dernière version perdues) au lieu d'un silence, et refait alors
un parcours complet (la réplication renvoie l'état entier à ce destinataire, la scène relit
le monde). Lecteurs : la scène (ce qui est apparu ou disparu), la réplication (ce que chaque
destinataire doit apprendre), les **réactions** (ci-dessous), l'extraction vers le rendu, les
commandes `world.change.list`.

**Les réactions** (ce qui remplace les observateurs de Mass et les rappels de création de
l'objet géré) sont des systèmes ordinaires qui lisent le journal de structure filtré par
type (`Added<K>`, `Removed<K>`, `Spawned`, `Despawned`). Elles tournent à l'étape qui suit
le point d'application, dans l'ordre du graphe, en parallèle si leurs accès le permettent.
Aucun rappel n'est appelé au milieu de l'application : rien ne peut y créer un état
partiel (CL-9, CL-17).

### 3.7 Les requêtes

Une requête déclare ce qu'elle lit (`&T`), écrit (`&mut T`), demande en option
(`Option<&T>`), exige (`With<T>`) ou exclut (`Without<T>`), filtre par changement
(`Changed<T>`, `Added<T>`) ou par commutateur (`Enabled<T>`). La macro `#[system]` en tire la
déclaration d'accès (§3.9) et un parcours concret, sans dispatch dynamique par ligne.

- **Correspondance.** La requête garde la liste des archétypes qui correspondent, mise à jour
  par le **numéro d'archétype** : à chaque parcours, seuls les archétypes créés depuis le
  dernier sont testés (une opération sur les ensembles de bits). Aucune recherche par nom.
- **Parcours séquentiel**, par bloc : la requête donne, pour chaque bloc, les tranches des
  colonnes demandées, de même longueur. Trois formes : `for_each_chunk` (tranches, marquage
  par bloc), `for_each` (ligne par ligne, `Mut<T>` pour l'écriture), `for_each_changed`
  (seulement les lignes marquées depuis la dernière exécution, en sautant colonnes et blocs).
- **Parcours parallèle**, `for_each_chunk_in_range(ctx, …)` : les blocs de tous les
  archétypes correspondants sont rangés dans l'ordre de la requête (archétype, puis bloc) et
  découpés en **plages contiguës**, de taille au moins `ecs.parallel.min_rows_per_task` lignes
  `[à mesurer : banc préparatoire prep-ecs, Q-ECS5]` ; le nœud du système annonce le nombre
  de plages, chaque tâche de l'ordonnanceur en traite une et emprunte ses blocs sans attente
  (forme B, §3.9) ; deux tâches n'ont jamais la même plage. Le **rang du premier bloc** de la plage est connu de la tâche : il
  sert de clé d'ordre à ses changements différés (§3.8).
- **Lecture par handle** (`get(entity)`, `get_mut(entity)`) : la table des entités, la table
  archétype → colonne du magasin, le bloc, la ligne (§3.11). Une écriture par handle exige
  un accès en écriture déclaré au type.
- **Ordre de parcours** : archétypes dans leur ordre de création, blocs dans l'ordre, lignes
  dans l'ordre. Déterministe pour une même suite de changements.

### 3.8 Les changements de structure différés (T-CPU-8, EX-19)

Pendant une étape, aucun système ne change la structure du monde : il **enregistre** ses
changements. Au **point d'application**, ils sont appliqués en lot.

**Enregistrer.** Une tâche reçoit un `DeferredWriter` qui écrit dans **son propre tampon** :

- une suite d'enregistrements de taille fixe, dans l'ordre où la tâche les a faits :
  `Spawn { entity, archetype_hint }`, `Despawn { entity }`, `Add { entity, key }`,
  `Remove { entity, key }` (basculer un commutateur n'en est pas un : c'est une écriture,
  §3.5) ;
- les **valeurs** à insérer, dans une file typée par type de composant, propre à la tâche,
  dans l'ordre d'enregistrement.

Les tampons appartiennent à l'état du système : un tampon par plage de parcours, gardé d'une
frame à l'autre, **vidé sans rendre sa capacité** au point d'application (`FrameBuffer` de
`core.md`). En régime établi, enregistrer n'alloue rien ; un tampon qui dépasse son plus
haut niveau grandit une fois, compté par C-2 et visible. Créer une entité réserve son
handle tout de suite (§3.3).

**L'ordre d'application, fixé sans clé fournie par l'auteur.** La clé d'un enregistrement
est `(rang du système dans le graphe de l'étape, rang du premier bloc de la plage de la
tâche, rang de l'enregistrement dans la tâche)`. Elle ne dépend pas du worker qui a exécuté
la tâche ni de l'ordre de fin des tâches : le point d'application fusionne les tampons dans
l'ordre de cette clé (fusion de k listes déjà triées, k = nombre de tâches). Le résultat est
le même à 1 et à 8 workers, et au rejeu (PIL-8). Unity Entities obtient le même résultat
seulement si l'auteur passe lui-même une clé de tri à chaque appel, et rejoue sur un seul
thread (§8, état de l'art). Mass trie par type d'opération (création, ajout, …, destruction),
ce qui change l'ordre que l'auteur a écrit ; ici, l'ordre est celui du programme.

**Appliquer, en trois phases.**

1. **Plan** (un thread, O(nombre d'enregistrements)) : dans l'ordre de la clé, pour chaque
   enregistrement, l'archétype de destination (par l'arête gardée, §3.5), la ligne de
   destination, et la suite des retraits par échange qu'il provoque dans l'archétype source.
   Le plan produit, **pour chaque magasin concerné**, sa liste de déplacements de lignes
   (`FrameBuffer`, capacité gardée), et, pour la table des entités, la liste des nouvelles
   positions. Une entité créée puis détruite dans la même étape ne touche aucun magasin.
2. **Données** (en parallèle, **un magasin par tâche**) : chaque magasin rejoue sa liste —
   déplacer une ligne d'une colonne à une autre (deux colonnes du même magasin, prises
   ensemble par `<[T]>::get_disjoint_mut`), retirer par échange, pousser une valeur prise
   dans les files typées de ce type et de lui seul. Comme chaque magasin rejoue la même suite
   d'échanges pour un archétype donné, les lignes restent alignées entre colonnes. Les
   valeurs d'un type ne vont qu'à son magasin : les magasins sont indépendants ; chaque
   tâche prend **un seul** magasin en exclusif (un emprunt sans attente, forme B du §3.9),
   puis atteint ses blocs sans opération atomique, avec ses propres files. Sous `ecs.apply.parallel_min_moves` déplacements, cette
   phase reste sur un thread.
3. **Entités et journal** (un thread) : nouvelles positions dans la table des entités,
   générations incrémentées pour les destructions, index des identités stables, journal de
   structure.

Mass applique ses commandes en série sur le thread de jeu (`OBJ-F22`) ; ici, seul le plan est
séquentiel, et il ne touche à aucune donnée de composant. Le coût de chaque phase se
mesure (`bench/ecs-structure`, banc annoncé).

**Visibilité (EX-19).** Un changement enregistré pendant l'étape `s` devient visible à toute
étape qui suit le point d'application de `s`. Où se trouvent ces points dans la frame — après
chaque étape, ou à des points de synchronisation choisis — est à `frame.md` `[à accorder avec
frame.md]` ; ce design fournit `World::apply_deferred` et son coût.

**Accès immédiat, seulement avec l'accès exclusif.** Hors d'une étape — à la frontière de
commandes, au chargement, dans un test — celui qui tient `&mut World` peut changer la
structure tout de suite (`World::spawn_now`, `insert_now`, `despawn_now`). Ce n'est pas un
mode : c'est l'accès exclusif du §3.9, qu'on n'obtient que quand aucun nœud ne tourne.

**Chargement en masse sous budget (EX-31, pour `scene.md`).** `SpawnBatch` crée d'un coup
N entités d'un même archétype en remplissant les colonnes par tranches, magasin par magasin,
en parallèle ; il s'applique à la frontière, en plusieurs fois si besoin, sous le budget
`ecs.apply.batch_budget_us` par frontière, sans jamais couper une entité (une entité est
entière ou absente). L'ordre de mise en place et ce qui se voit pendant le chargement sont
à `scene.md`.

### 3.9 Les systèmes, leurs accès, et l'accès au monde depuis les tâches

**Déclarer un système.** Un système est une fonction ; la macro `#[system]` lit ses
paramètres et produit une déclaration statique `SystemDecl` :

| Champ | Sens |
|-------|------|
| `name`, `module` | nom stable `module.system` (`physics.integrate`), module propriétaire |
| `accesses` | liste de `(AccessKey, Read \| Write)` : un type de composant, une ressource, un type d'événement ; plus `Structural` s'il enregistre des changements différés (il n'a alors aucun accès au monde pendant son exécution, seulement à son tampon) |
| `run` | `reactive` (défaut), `always` |
| `exclusive` | vrai s'il lui faut `&mut World` : il ne tourne alors qu'à une frontière, jamais dans une étape parallèle |
| `order` | contraintes d'ordre déclarées (`after`, `before`, par nom ou par ensemble nommé) |
| `phase` | la phase de frame où il tourne (fixe, variable, extraction…) — noms et sens fixés par `frame.md` |

La macro génère aussi un nœud concret, non générique, pour l'ordonnanceur : son étape
« plan » compare les versions de ses entrées et compte ses plages ; son étape « run » emprunte
ses magasins, les convertit de `dyn ErasedStore` vers le type concret (une comparaison
d'identifiant de type par magasin et par tâche, pas par ligne), et exécute le corps sur sa
plage. Aucune implémentation générique sur des n-uplets de paramètres : le coût de
compilation croît avec le nombre de systèmes et de paramètres, pas avec une combinatoire de
traits (§6.6).

**Qui fait quoi** `[à accorder avec ordonnanceur.md et frame.md]` — proposition :

| Rôle | Qui |
|------|-----|
| déclarer les accès d'un système, et dire si deux déclarations se contredisent (`Access::conflicts`) | ce design (`t3dd_ecs`) |
| ranger les systèmes dans les phases d'une frame et fixer les points d'application | `frame.md` |
| construire, dans une phase, le graphe de dépendances à partir des conflits et des contraintes d'ordre (à défaut de contrainte : l'ordre d'inscription, déterministe), en tirer les étapes et les rangs | `ordonnanceur.md` |
| donner à chaque tâche de système l'accès à ses magasins (forme B : emprunts sans attente ; forme A : vues découpées) | ce design (`WorldCells`, §3.9) |
| exécuter les systèmes d'une étape et les tâches de leurs parcours parallèles | `ordonnanceur.md` |
| appliquer les changements différés | ce design (`World::apply_deferred`), à l'endroit que fixe `frame.md` |

**Atteindre le monde depuis une tâche, en Rust sûr : deux formes, un même stockage.** Le
brouillon de `ordonnanceur.md` (committé le 2026-11-17, pendant la rédaction de ce design)
fixe une règle : ses tâches sont `'static` et il n'offre **pas de portée** de tâches qui
empruntent, parce qu'une portée sur des workers persistants ne s'écrit qu'avec `unsafe`, ou
avec une bibliothèque qu'il écarte (`rayon-core`). Ce design a été essayé dans les deux formes
(§10, essais A et B) ; le stockage, la détection de changement, l'ordre et l'application des
changements différés sont **les mêmes** dans les deux. Seul change le chemin par lequel une
tâche atteint un magasin :

| | **Forme B — emprunts vérifiés à l'exécution, sans attente (retenue, alignée sur `ordonnanceur.md`)** | Forme A — partage du monde par étape, vérifié par le compilateur |
|---|---|---|
| ce que la tâche reçoit | rien qu'un rang de plage ; elle atteint le monde par son contexte de tâche (`TaskContext`, `ordonnanceur.md`), qui prête `&WorldCells` : le monde est partagé **une fois**, par une seule possession partagée par monde (`Arc<WorldCells>`), tenue par la boucle des workers depuis l'installation du graphe — de l'infrastructure, pas une donnée de jeu (aucune entité, aucun composant ne tient un `Arc` : D1) | une vue `&mut` ou `&` de ses magasins, découpée au début de l'étape par un seul parcours des magasins (`iter_mut`), dans une portée de l'ordonnanceur |
| ce qui est vérifié, et quand | à la **construction du graphe** : deux systèmes dont les accès se contredisent ne tournent jamais ensemble ; à l'**exécution**, chaque emprunt est contrôlé (un compteur atomique par magasin, un par bloc) et **n'attend jamais** : un emprunt en conflit — qui ne peut venir que d'un défaut de déclaration — rend `task.access_conflict` avec les deux noms, au lieu de corrompre une donnée. C'est aussi la vérification des accès non déclarés que demande `core-boucle-de-frame.md` (EX-13), dans tous les builds | à la **compilation** : deux `&mut` sur un magasin, ou une colonne gardée au-delà de l'étape, ne se compilent pas (E0499, E0597) |
| granularité | magasin en lecture partagée pendant l'étape (les systèmes qui écrivent un type le prennent aussi en partagé), **bloc** en écriture exclusive ou en lecture partagée ; le point d'application prend chaque magasin en exclusif, puis atteint ses blocs sans aucune opération atomique (`get_mut`) | magasin |
| coût | deux opérations atomiques par magasin et par tâche, deux par bloc et par colonne touchés (prise et rendu) ; sur la ligne du bloc, que seule sa tâche touche ; sur la ligne du magasin, partagée par les tâches qui touchent ce type : un échange de ligne de cache par tâche, pas par ligne. Avec des blocs de 64 Kio, moins de 1 % du temps d'un système `[à mesurer : banc préparatoire prep-ecs, Q-ECS10]`, puis sur le banc « emprunts » de `ordonnanceur.md` | aucune opération atomique |
| ce qu'il faut à l'ordonnanceur | des tâches `'static` (son modèle) | une portée qui laisse emprunter, sans allocation par tâche |
| bibliothèque | `atomic_refcell` 0.1.14 (MIT OR Apache-2.0, aucune dépendance, dépôt de Mozilla), proposée par `ordonnanceur.md` | aucune |

**Retenue : la forme B**, parce qu'elle tient avec un ordonnanceur qui possède ses boucles,
ses bandes de priorité et ses classes de qualité de service, sans `unsafe` et sans
bibliothèque de portée ; son coût est borné et mesuré. **La forme A reste ouverte** : si
`ordonnanceur.md` offre un jour une portée sûre et sans allocation (une bibliothèque mesurée,
par exemple), le passage ne touche que le code généré par `#[system]` et l'intérieur de
`stage` ; rien dans les systèmes écrits par l'auteur `[à accorder avec ordonnanceur.md]`.

**L'accès exclusif** (frontière de commandes, point d'application, chargement, `trim`) : le
conducteur de frame possède la valeur `World`, qui tient la possession partagée de
`WorldCells` ; ses méthodes à `&mut self` prennent chaque magasin concerné en exclusif (une
opération atomique par magasin, quand aucun nœud ne tourne), puis travaillent sans aucune
opération atomique (`get_mut` sur les blocs). Si un nœud tournait encore, la prise échouerait
sans attendre et l'appel rendrait `EcsError::Busy` : c'est un défaut d'ordonnancement, jamais
une course.

Dans les deux formes, le magasin par type garde ses raisons : un type n'est emprunté que par
les systèmes qui le déclarent (la granularité d'emprunt suit celle des accès déclarés), et
l'application des changements différés se fait en parallèle par magasin (§3.8). Les blocs
servent d'unité d'emprunt et de parallélisme.

**Le parcours parallèle à l'intérieur d'un système.** Le système est un nœud du graphe
(`FrameTask` de `ordonnanceur.md`) : son étape « plan » dit combien de plages il a à traiter
(**zéro si aucune de ses entrées n'a changé**, D16 : il ne tourne pas), son étape « run »
traite une plage de blocs contigus. La requête range les blocs de tous les archétypes
correspondants dans l'ordre de la requête et les découpe en plages ; le rang du premier bloc
de la plage sert de clé d'ordre aux changements différés (§3.8). Aucun verrou, aucun compteur
partagé par ligne.

### 3.10 Les ressources et les événements

**Ressources.** Une donnée unique par type dans un monde (l'horloge du pas, la configuration
d'un module, une table de valeurs partagées), déclarée par `#[derive(Resource)]`, rangée
comme un magasin à une ligne : même partage par étape, même marque de version. Une ressource
appartient à un module : elle est créée par son `start` et rendue par son `stop`.

**Événements (EX-11, Q-7).** Un type d'événement (`#[derive(Event)]`, taille fixe conseillée)
a, par monde, deux files tournantes (`FrameBuffer`, capacité gardée). Un système qui émet
écrit dans le tampon de sa tâche (même clé d'ordre que les changements différés, §3.8) ; au
point d'application, les tampons sont fusionnés dans la file courante, dans l'ordre de la
clé. Un lecteur garde son curseur : il voit chaque événement une fois, à partir de l'étape
qui suit son émission, jusqu'à la fin de la frame suivante ; au-delà, il est perdu et le
lecteur le sait (compteur de pertes). Coût par émission : une écriture dans un tampon de la
tâche ; par diffusion : rien de plus, chaque lecteur lit la même file. Aucune allocation en
régime établi, aucun rappel synchrone. Les sujets d'événements externes (`commandes.md`) sont
autre chose : un type d'événement peut être relié à un sujet par déclaration, et la copie se
fait alors hors de la frame.

### 3.11 Ce que coûte chaque opération chaude

| Opération | Coût, en régime établi | Mémoire touchée | Allocations |
|-----------|------------------------|-----------------|:---:|
| parcourir N lignes d'une requête, par tranches | O(N) en séquence + une comparaison par bloc + un test par archétype créé depuis le dernier parcours | les seules colonnes demandées ; une écriture de version par bloc écrit | 0 |
| même chose, ligne par ligne avec marquage | + une écriture de 4 octets par ligne **réellement** écrite | + la colonne de marques des lignes écrites | 0 |
| ne parcourir que ce qui a changé | une comparaison par colonne, puis par bloc changé, puis par ligne dans les blocs changés | rien dans les blocs inchangés | 0 |
| décider qu'un système ne tourne pas | une comparaison par colonne ou ressource lue | les en-têtes de colonne | 0 |
| lire un composant par handle | table des entités (génération, archétype, ligne) → table archétype → colonne du magasin → bloc → ligne : quatre accès dépendants, dont deux dans des tables petites et chaudes `[à mesurer : banc préparatoire prep-ecs, A3]` | 12 + 4 octets d'en-têtes, puis la donnée | 0 |
| basculer un commutateur | un bit et un compteur du bloc | le bloc | 0 |
| ajouter ou retirer un composant `keyed` | O(1) : une entrée du tableau dense, une entrée de page | la page et la fin du tableau | 0 dans la capacité |
| enregistrer un changement de structure | un enregistrement de taille fixe (et la valeur dans sa file typée) dans le tampon de la tâche | le tampon de la tâche | 0 sous le plus haut niveau |
| créer une entité | une opération atomique (réservation) + l'enregistrement ; à l'application : une ligne poussée par colonne de l'archétype | une ligne par colonne | 0 tant qu'un bloc a de la place ou qu'un bloc de réserve existe |
| détruire, ajouter ou retirer un composant `dense` | à l'application : par magasin de l'archétype source, un déplacement ou un retrait par échange (k magasins, en parallèle) ; O(taille de la ligne) par magasin | deux lignes par colonne | 0 (blocs de réserve) |
| émettre un événement | une écriture dans le tampon de la tâche | le tampon | 0 sous le plus haut niveau |
| emprunts d'une tâche (forme B) | deux opérations atomiques par magasin emprunté, deux par bloc et par colonne touchés | le compteur du magasin (ligne partagée par les tâches de ce type), celui du bloc (à la tâche) | 0 |

### 3.12 Le placement et la hiérarchie (D12, EX-6, EX-10, Q-14)

**Les positions sont absolues, en `f64`, sans origine mobile** (`monde.md` Q-16). Trois
raisons, dans l'ordre de DEC-102 :

1. **Capable** : la double précision tient toute la plage d'un monde de 8,8·10¹² unités avec
   un pas inférieur au millième d'unité (`monde.md` 4.4, calcul sur le format) ; aucune
   origine à déplacer, donc aucune réécriture de toutes les positions visibles (`WLD-F9`),
   aucun repère à convertir pour le réseau (une position a le même sens sur toutes les
   machines, flux 6 de `reseau.md`), aucune dépendance du streaming de cellules (P6) à un
   recentrage (EX-22, EX-25).
2. **Rapide** : le coût est en mémoire et en bande passante (24 octets au lieu de 12 par
   position) ; il se publie `[à mesurer : banc préparatoire prep-ecs, Q-ECS7]`. Les boucles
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
| `GlobalPlacement` | les mêmes champs, dans le repère du monde | 56 octets | `derived` |
| `ChildOf` | `parent: EntityRef` | 8 octets | `authored` |
| `HierarchyLinks` | `first_child`, `next_sibling`, `previous_sibling` (`Option<EntityRef>`), `depth: u16` | 28 octets | `derived`, tenu par le monde au point d'application |

Les enfants sont **chaînés par handles**, dans les deux sens, pas rangés dans un `Vec` par
entité : aucune allocation par parent, aucun pointeur, détacher un enfant coûte O(1). L'ordre
des enfants est celui de leur rattachement, et se change par commande (`entity.set_parent`
avec une position). Le parent d'un enfant reste en `f64` aussi : un
enfant peut être loin de son parent (un vaisseau de plusieurs kilomètres) sans perte (EX-24).

**La propagation** est un système du socle, réactif, placé par `frame.md` après la
simulation et avant l'extraction `[à accorder avec frame.md]` :

1. Il ne voit que les lignes de `Placement` marquées depuis sa dernière exécution, et les
   `ChildOf` ajoutés ou retirés (journal de structure). Rien de marqué : il ne tourne pas.
2. Il en tire les **racines sales** (le plus haut ancêtre marqué de chaque ligne marquée)
   et parcourt leurs sous-arbres dans l'ordre parent avant enfants, en écrivant dans une
   table de travail de l'arène de tâche (`TaskScratch`) : chaque enfant y lit le résultat
   de son parent, rangé avant lui.
3. Les sous-arbres sont indépendants : chacun est une plage contiguë de la table de
   travail, donnée à une tâche avec son `&mut` (découpage de tranche) ; les petits
   sous-arbres sont regroupés jusqu'à `ecs.spatial.min_rows_per_task`.
4. Les résultats sont recopiés dans `GlobalPlacement`, en parallèle par bloc, ligne par
   ligne avec marquage : seules les lignes recalculées sont marquées.

Coût : proportionnel aux sous-arbres modifiés, pas au monde (OBJ-F8 et CL-10 : chez Unreal, chaque
déplacement relance tout le sous-arbre, ses abonnés et le rendu, plusieurs fois par frame si
l'objet bouge plusieurs fois). Une entité sans parent a son `GlobalPlacement` recopié de son
`Placement` quand il change. L'état est cohérent à un point unique de la frame (EX-6).

**L'interpolation** des placements entre deux pas fixes (T-CPU-6) appartient à `frame.md` et
à l'extraction : ce design ne garde pas de placement précédent dans le monde (56 octets de
plus par entité pour tout le monde) ; l'extraction, qui ne lit que les lignes marquées,
garde de son côté la valeur précédente des entités qui bougent `[à accorder avec
frame.md]`.

### 3.13 La réplication, prévue dès maintenant (D12)

Ce design ne réplique rien : il fixe la forme des données pour que P9 n'ait ni pont ni second
mécanisme (`NET-F1`).

| Besoin de P9 | Ce que le monde porte dès P1 |
|--------------|------------------------------|
| ce qui est répliqué (EX-24, Q-1) | `replicated` sur la déclaration du composant, dérogation par champ (`#[reflect(replicate = false)]`), et le **nom d'un réglage de quantification** par champ (`#[reflect(quantize = "net.position")]`) : la précision est un réglage, pas une constante (EX-27) |
| ce qui a changé, par destinataire (EX-25, Q-2, Q-16, Q-17) | marques de ligne (§3.6) comparées à la **dernière version acquittée** par chaque destinataire ; masque par champ calculé à l'envoi, sur les seules lignes marquées ; journal de structure gardé sur `ecs.log.retained_versions` ; un destinataire plus ancien que la fenêtre reçoit un état complet |
| identité réseau (EX-22) | `NetIdentity` (64 bits) posé par P9, et son index ; pour une entité venue d'un document, dérivée de son `StableId`, donc la même sur toutes les machines sans échange ; un handle de session ne circule jamais sur le réseau |
| autorité (EX-23) | `Authority { owner: MachineId }` sur l'entité, et une petite table de dérogations par type de composant, en données ; le monde ne l'impose pas (P9 refuse une écriture non autorisée à l'arrivée) |
| atomicité (EX-26) | ce qui arrive pour une entité s'applique au même point d'application ; un **groupe** déclaré d'entités (`ReplicationGroup`) s'applique au même point ; une référence pas encore résolue (handle d'une entité pas encore reçue) reste en attente dans le champ, le reste s'applique |
| déterminisme (rejeu, prédiction) | ordre de parcours et ordre d'application déterministes (§3.7, §3.8), versions sans horloge (§3.6), clés de type identiques sur toutes les machines (§3.4) |
| positions (EX-27, EX-28) | `f64` absolues, repère commun à toutes les machines (§3.12) |

Ce que P9 aura à concevoir : transport, pertinence, priorité, quantification, compression
par écart, prédiction et réconciliation.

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
| textes | documentation de chaque type et de chaque champ, titre, catégorie, indications d'éditeur | seulement si la feature `descriptions` de `t3dd_reflect` est active : éditeur, outils, hôtes de développement ; un jeu livré ne l'a que si son projet le demande (par exemple pour piloter le jeu livré par `link` avec des schémas documentés) `[à accorder avec commandes.md]` |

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

**Noms et versions (EX-25, pour `scene.md`).** Le nom stable d'un type est `module.nom` en
`snake_case` ; un renommage garde l'ancien nom en alias, consulté seulement quand un nom
lu est inconnu : une construction qui n'ouvre que des documents à jour ne paie rien. Chaque
type porte une **version** (entier, posée par l'auteur) et une **empreinte de forme**
calculée à la compilation à partir des noms et genres de ses champs : un test refuse une
empreinte qui change sans que la version change (la migration elle-même est à `scene.md`).

**Les types fournis** : entiers, flottants, booléen, `String`, `Option<T>`, `Vec<T>`,
tableaux, énumérations sans et avec données ; `NameId`, `StableId`, `Nanos` (`core.md`) ;
`Vec3`, `Quat`, `Mat4`, `WorldPosition` (`t3dd_math`, par leurs accesseurs publics) ;
`EntityRef` (implémenté dans `t3dd_ecs`, genre `entity_ref`).

**Les noms identiques à ceux de `serde`** (`commandes.md` §3.3.1). Deux voies, à accorder avec
`commandes.md` :

| Voie | Ce qu'elle donne | Ce qu'elle coûte |
|------|------------------|------------------|
| **(a) recommandée** — les arguments et résultats des commandes se lisent et s'écrivent **par la réflexion** (un lecteur et un écrivain JSON pilotés par les descripteurs, dans `t3dd_command`) : plus de dérivation `serde` sur nos types | une seule dérivation, donc des noms et des bornes qui ne peuvent pas diverger ; moins de code généré par type | écrire le lecteur JSON piloté par la réflexion (validation incluse), que `commandes.md` aurait fait par `serde` |
| (b) garder `serde` à côté | rien à écrire de plus | deux dérivations par type ; un test `reflect_names_match_serde` sur chaque type de commande garantit l'identité des noms ; le coût de compilation des deux se lit sur `bench/macros-expansion` |

`[à accorder avec commandes.md]`.

### 3.15 Ce que le monde fournit à `scene.md`, et ce qu'il lui laisse

| `scene.md` aura besoin de | Ce design le fournit | Où |
|---------------------------|----------------------|-----|
| retrouver un type de composant par le nom écrit dans un document, même ancien | registre par nom stable, alias, version et empreinte de forme de chaque type ; module propriétaire, pour nommer un module absent | §3.4, §3.14 |
| créer et lire un composant sans connaître son type à la compilation | `World::insert_reflected(entity, key, &dyn Reflect)` et `read_reflected(entity, key) -> &dyn Reflect`, avec l'accès exclusif ; valeurs construites depuis le défaut du type puis remplies champ par champ | §3.14, §4 |
| retrouver une entité par son identité de document | composant `StableIdentity` et son index | §3.3 |
| un nom lisible séparé de l'identité (Q-22) | composant `Name` | §3.3 |
| la hiérarchie et le placement | `ChildOf`, `HierarchyLinks`, `Placement`, `GlobalPlacement` | §3.12 |
| charger beaucoup d'entités sans bloquer la frame (EX-31) | `SpawnBatch`, appliqué sous budget à la frontière | §3.8 |
| savoir ce qui a changé dans le monde pour mettre le document à jour (jeu dans l'éditeur, enregistrement incrémental) | marques de ligne par composant et journal de structure, par version | §3.6 |
| savoir ce qui s'enregistre | le rôle de chaque type (`authored` seulement) et le drapeau `saved` de chaque champ | §3.2, §3.14 |
| remapper les références entre entités à l'enregistrement et au chargement | champs de genre `entity_ref` décrits par la réflexion | §3.14 |
| vérifier qu'un monde rechargé est le même | empreinte de **contenu** (§3.16) : entités rangées par `StableId`, références d'entité remplacées par l'identité stable de leur cible | §3.16 |
| le défaut d'un type (EX-8, EX-24, Q-17) | `TypeDesc::default_value` | §3.14 |

Ce que ce design **laisse** à `scene.md` : le format du document en source et sa forme
textuelle ; les versions du document et leur migration (EX-21, EX-22) ; les renommages
déclarés au-delà des alias de type et de champ ; ce qui est fait d'une donnée que le code ne
connaît plus (EX-23) et d'un type dont le module est absent (gardé dans le document, jamais
dans le monde) ; la politique des défauts, gravés ou hérités (EX-24, Q-17) ; les compositions,
variantes et surcharges (EX-26, EX-27) ; la source des identités stables d'un document et
leur politique de copie (EX-28) ; les liens entre documents (EX-29) ; l'annulation (EX-30,
`StepSink` de `commandes.md`) ; la projection document → monde et le lien vivant entre les
deux ; le calendrier de mise en place progressive (EX-31) au-delà de `SpawnBatch` ; le chemin
lisible d'une entité (EX-14) ; la fusion de deux versions (Q-20).

### 3.16 Les commandes et l'accès au monde

**`WorldAccess`.** Le trait est défini par `commandes.md` dans `t3dd_command` (la crate des
commandes ne dépend pas du monde, §3.1) ; `t3dd_ecs` l'implémente pour `World`. Ce que le
monde y met : une conversion vers `&World` et `&mut World` (par `Any`), pour que les
commandes `entity.*`, `component.*`, `world.*`, `system.*` de ce design reçoivent le vrai
type ; les lectures par la réflexion pour les commandes d'autres domaines. `&World` est
`Sync` (tous les magasins le sont) : plusieurs commandes de lecture peuvent tourner **en
parallèle** à la frontière, ce que `commandes.md` §5 prévoit ; les écritures prennent
`&mut World`, l'une après l'autre `[à accorder avec commandes.md : les méthodes du trait]`.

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
| `layout` | toutes les entités dans l'ordre de leur index, leurs handles, leurs composants par clé, chaque valeur par la réflexion (flottants par leurs bits) | rejeu : le même script donne le même monde, à 1 et à 8 workers |
| `content` | les entités qui ont un `StableId`, rangées par lui ; les références d'entité remplacées par le `StableId` de leur cible ; seulement les composants `authored` | enregistrer, recharger, comparer |

## 4. API publique

Esquisses. Les génériques des API publiques se limitent à trois familles, chacune justifiée
pour D14 : les **conteneurs typés** (`ComponentStore<T>`, `Column<T>`), petits et mis en
ligne, comme ceux de `core.md` ; les **accès typés** à un magasin ou à une ressource
(`store::<T>()`, `Mut<T>`), qui ne sont qu'une conversion vérifiée et une tranche ; les
**filtres de requête**, qui n'existent que comme syntaxe lue par `#[system]` : la macro génère
du code concret, il n'y a pas d'implémentation générique sur des n-uplets de paramètres.
Tout le reste (registre, archétypes, plan d'application, partage par étape, journal) est non
générique et passe par `dyn ErasedStore`.

```rust
// ---- t3dd_reflect (no third-party dependency) ----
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
    pub range: Option<NumericRange>, pub length: Option<LengthRange>, pub pattern: Option<&'static str>,
    pub unit: Option<Unit>, pub flags: FieldFlags,           // saved, replicated, read_only, entity_ref, world_position
    pub quantize: Option<&'static str>,                      // name of a setting (reglages.md)
    #[cfg(feature = "descriptions")] pub texts: &'static FieldTexts,
}
pub enum ValueKind { Bool, Int { bits: u8, signed: bool }, Float { bits: u8 }, Text, Name, StableId,
                     EntityRef, WorldPosition, Composite, List, Optional }
pub trait Reflect: std::any::Any + Send + Sync {
    fn type_desc(&self) -> &'static TypeDesc;
    fn field(&self, index: usize) -> Option<&dyn Reflect>;
    fn field_mut(&mut self, index: usize) -> Option<&mut dyn Reflect>;
    fn set_from(&mut self, other: &dyn Reflect) -> Result<(), ReflectError>;
    fn visit(&self, visitor: &mut dyn ValueVisitor);
}
pub trait ValueVisitor { /* begin/end composite, one method per scalar ValueKind, list items */ }
pub struct FieldPath { /* fixed-size inline path: field indices */ }
pub fn resolve_mut<'a>(root: &'a mut dyn Reflect, path: &FieldPath) -> Result<&'a mut dyn Reflect, ReflectError>;
pub fn check_bounds(field: &FieldDesc, value: &dyn Reflect) -> Result<(), ReflectError>;
pub enum ReflectError { TypeMismatch, NoSuchField, OutOfRange, TooLong, PatternMismatch, ReadOnly }
// t3dd_reflect_macros
// #[derive(Reflect)] with #[reflect(name, version, alias, rename, skip, default, range, length,
//                                   pattern, unit, replicate, quantize, read_only, editor(..))]

// ---- t3dd_ecs ----
t3dd_base::define_handle! { pub struct EntityRef; }
pub struct ComponentKey(u16);  pub struct ArchetypeId(u32);  pub struct WorldVersion(pub u64);
pub enum Storage { Dense, Keyed }  pub enum Tracking { Rows, Chunks }  pub enum Role { Authored, Runtime, Derived }
pub struct ComponentDecl { pub desc: &'static TypeDesc, pub storage: Storage, pub tracking: Tracking,
                           pub toggle: bool, pub role: Role, pub replicated: bool, pub erased: fn() -> Box<dyn ErasedStore> }
pub struct ComponentSet { pub module: &'static str, pub components: &'static [&'static ComponentDecl],
                          pub resources: &'static [&'static ResourceDecl], pub events: &'static [&'static EventDecl] }

pub struct World { /* entities, archetypes, stores, resources, events, structural log, indices */ }
impl World {
    pub fn new(registry: &FrozenTypes, settings: &EcsSettings) -> Result<Self, EcsError>;
    // exclusive access (boundary, loading, tests)
    pub fn spawn_now(&mut self, values: &mut dyn ComponentBundle) -> Result<EntityRef, EcsError>;
    pub fn despawn_now(&mut self, entity: EntityRef) -> Result<(), EcsError>;
    pub fn insert_reflected(&mut self, entity: EntityRef, key: ComponentKey, value: &dyn Reflect) -> Result<(), EcsError>;
    pub fn read_reflected(&self, entity: EntityRef, key: ComponentKey) -> Result<&dyn Reflect, EcsError>;
    pub fn spawn_batch(&mut self, batch: &mut SpawnBatch, budget: NanoDuration) -> BatchProgress;
    pub fn apply_deferred(&mut self, buffers: &mut DeferredSet, runner: &mut dyn ApplyRunner) -> ApplyReport; // phase 2 as graph nodes
    pub fn cells(&self) -> &WorldCells;                    // form B: what a task reaches through its context
    pub fn find_stable(&self, id: StableId) -> Option<EntityRef>;
    pub fn fingerprint(&self, form: FingerprintForm) -> ContentHash;
    pub fn status(&self) -> WorldStatus;     // counts, archetypes, chunks, bytes per tag
    pub fn trim(&mut self, scope: TrimScope, report: &mut TrimReport);   // core.md §6.4: spare chunks, empty columns
}
pub enum EcsError { Stale, NotYetCreated, NoComponent, UnknownType, ModuleAbsent, Reflect(ReflectError), Full, Busy, AccessConflict }

pub trait ErasedStore: std::any::Any + Send + Sync {
    fn replay(&mut self, moves: &StoreMoves, values: &mut DeferredValues);   // apply phase 2, one store per task
    fn column_len(&self, column: ColumnIndex) -> usize;
    fn read_reflected(&self, column: ColumnIndex, row: u32) -> &dyn Reflect;
    fn release_spare_chunks(&mut self, keep: usize) -> usize;
}
pub struct ComponentStore<T> { /* column_of_archetype, columns: Vec<Column<T>> */ }
pub struct Mut<'a, T> { /* &'a mut T, &'a mut u32 row mark, version offset, &'a Cell<bool> chunk touched */ }
impl<T> std::ops::DerefMut for Mut<'_, T> { /* marks the row only here */ }
impl<T: PartialEq> Mut<'_, T> { pub fn set_if_changed(&mut self, value: T) -> bool; }

// declared accesses, given to the scheduler (ordonnanceur.md) and to the frame (frame.md)
pub enum AccessKey { Component(ComponentKey), Resource(ResourceKey), Event(EventKey), Structural }
pub enum AccessMode { Read, Write }
pub struct SystemDecl {
    pub name: &'static str, pub module: &'static str,
    pub accesses: &'static [(AccessKey, AccessMode)],
    pub run: RunPolicy,                      // Reactive (default), Always
    pub exclusive: bool,
    pub order: &'static [OrderConstraint],
    pub phase: PhaseName,                    // names owned by frame.md
    pub node: fn(&SystemSetup) -> Box<dyn t3dd_tasks::FrameTask>,   // built once, outside frames
}
pub fn conflicts(a: &SystemDecl, b: &SystemDecl) -> bool;

/// Form B (§3.9): the world's storage, shared once per world; reached by a task through its
/// TaskContext (ordonnanceur.md, to be agreed). Every borrow is checked and never waits.
pub struct WorldCells { /* stores: [AtomicRefCell<Box<dyn ErasedStore>>], chunk cells, entities, archetypes */ }
impl WorldCells {
    pub fn read<T: Component>(&self, key: ComponentKey) -> Result<StoreRef<'_, T>, EcsError>;   // shared on the store
    pub fn chunk_mut<'s, T: Component>(store: &'s StoreRef<'_, T>, at: ChunkAt) -> Result<ChunkMut<'s, T>, EcsError>;
    pub fn chunk<'s, T: Component>(store: &'s StoreRef<'_, T>, at: ChunkAt) -> Result<ChunkRef<'s, T>, EcsError>;
}
/// What the code generated by #[system] implements: the scheduler's node (ordonnanceur.md §4).
// impl t3dd_tasks::FrameTask for GeneratedSystem {
//     fn plan(&self, frame: &FramePlanInput) -> WorkPlan;            // 0 ranges when no input changed (D16)
//     fn run(&self, ctx: &TaskContext<'_>, ranges: Range<u32>) -> Result<(), TaskFault>;
// }
pub struct RunContext<'r> { pub version: WorldVersion, pub last_run: WorldVersion,
                            pub range: RangeRank, pub deferred: DeferredWriter<'r>, pub cells: &'r WorldCells }

// deferred changes: one buffer per task, kept across frames
pub struct DeferredWriter<'t> { /* records + typed value queues of the task, order key */ }
impl DeferredWriter<'_> {
    pub fn reserve(&mut self) -> EntityRef;                       // one atomic op, usable at once
    pub fn spawn(&mut self, entity: EntityRef, values: &mut dyn ComponentBundle);
    pub fn despawn(&mut self, entity: EntityRef);
    pub fn insert<T: Component>(&mut self, entity: EntityRef, value: T);   // thin generic: pushes T, records the key
    pub fn remove(&mut self, entity: EntityRef, key: ComponentKey);
}

// spatial (socle)
pub struct Placement { pub position: WorldPosition, pub rotation: Quat, pub scale: Vec3 }
pub struct GlobalPlacement { pub position: WorldPosition, pub rotation: Quat, pub scale: Vec3 }
pub struct ChildOf { pub parent: EntityRef }
pub struct HierarchyLinks { /* first_child, next_sibling, previous_sibling, depth */ }
// identities and replication data (socle)
pub struct StableIdentity(pub StableId);  pub struct Name(pub NameId);
pub struct Authority { pub owner: MachineId }  pub struct ReplicationGroup(pub u32);

// t3dd_ecs_macros
// #[derive(Component)] #[component(storage = "keyed", tracking = "chunks", toggle, role = "runtime", replicated)]
// #[derive(Resource)], #[derive(Event)], component_set!(module: A, B, C)
// #[system(module = "physics", run = "reactive", after = "physics.collide")]
// fn integrate(q: Query<(&mut Placement, &Velocity), Enabled<Moving>>, clock: Res<StepClock>) { … }
```

Esquisse d'un système, pour fixer l'usage (signatures seulement) :

```rust
#[system(module = "physics")]
fn integrate(q: Query<(&mut Placement, &Velocity), Enabled<Moving>>, clock: Res<StepClock>, ctx: &mut RunContext) -> Result<(), EcsError> {
    let dt = clock.step_seconds();
    q.for_each_chunk_in_range(ctx, |mut chunk| {           // this task's contiguous range of chunks
        let (placements, velocities) = chunk.slices_mut(); // chunk borrowed (no wait), marked once (bulk)
        integrate_positions(placements, velocities, dt);   // plain loop over slices: NEON, no bounds check
    })                                                     // returns AccessConflict, never panics
}
```

## 5. Modèle d'exécution

| Travail | Où | Quand | Synchronisation |
|---------|----|-------|-----------------|
| exécuter un système | une tâche de l'ordonnanceur | à son étape, dans sa phase (`frame.md`) ; sauté si réactif et rien n'a changé | emprunts sans attente sur ses magasins (partagés) et ses blocs (exclusifs ou partagés), forme B (§3.9) ; aucun verrou, aucune attente |
| parcours parallèle d'une requête | tâches du nœud du système (`ordonnanceur.md`), une plage contiguë de blocs chacune | pendant le système | blocs empruntés sans attente, jamais deux fois (forme B) ; aucun compteur partagé par ligne |
| réserver une entité | la tâche qui crée | pendant le système | une opération atomique sur un curseur aligné sur 128 octets |
| enregistrer un changement, émettre un événement | la tâche | pendant le système | le tampon de la tâche, à elle seule |
| décider de sauter un système | l'exécutant de l'étape | avant de lancer le système | lectures des versions de colonne (aucune écriture ne peut avoir lieu en même temps sur ces colonnes : le graphe ordonne les écrivains) |
| décider des plages d'un système (« plan ») | l'ordonnanceur, au lancement du nœud | à son tour dans le graphe | lecture atomique des versions de colonne ; aucun emprunt |
| appliquer les changements différés : plan | un thread | au point d'application fixé par `frame.md` | `&mut World` |
| appliquer : données | tâches de l'ordonnanceur, un magasin chacune | juste après le plan | `&mut` disjoints sur les magasins |
| appliquer : entités et journal | un thread | juste après | `&mut World` |
| propagation du placement | tâches, un groupe de sous-arbres chacune | après la simulation, avant l'extraction (`frame.md`) | table de travail découpée en plages ; recopie par bloc |
| extraction vers le rendu | tâches (P2, P3) | fin du pas de simulation | lecture seule du monde ; copie dans l'emplacement de frame (`FrameBuffer` de `core.md`) |
| commandes `entity.*`, `component.*`, `world.*`, `system.*` | la frontière de commandes (`commandes.md`) | début du pas | lectures : `&World`, en parallèle ; écritures : `&mut World`, en série |
| chargement en masse (`SpawnBatch`) | la frontière | début du pas, sous budget | `&mut World` |
| `trim` du monde | point de service (`core.md` §6.4) | sur commande ou pression | `&mut World` |

**Place dans le pipelining (D3).** Le monde appartient à l'étage de simulation (N+1).
L'étage de préparation du rendu (N) ne lit jamais le monde : il lit ce que l'extraction a
copié à la fin du pas N dans l'emplacement de frame. Aucune attente entre étages ne vient du
monde ; le seul point où la simulation et l'extraction se suivent est la fin du pas, où
l'extraction lit pendant que rien n'écrit `[à accorder avec frame.md : extraction en fin de
pas, ou début de la préparation sur une copie]`.

**Points de synchronisation, et pourquoi** : (1) le point d'application (les changements
de structure exigent l'accès exclusif aux magasins concernés ; c'est la forme sûre et sans
attente, et elle ne coûte que le plan séquentiel) ; (2) la frontière de commandes
(`commandes.md`). Entre les systèmes d'une même phase, les seules attentes sont les
dépendances du graphe (`ordonnanceur.md`), qui viennent des accès déclarés. Aucun autre.

## 6. Mémoire

### 6.1 Disposition

| Donnée | Disposition | Taille |
|--------|-------------|--------|
| table des entités | blocs de `ecs.entity.block_entries` entrées ; table des blocs réservée au démarrage | 12 octets par entité |
| colonne d'un composant | blocs `Vec<T>` de `rows_per_chunk` lignes, contigus, un tableau par type (SoA au grain du composant) | `size_of::<T>()` par ligne |
| marques de ligne | une colonne de `u32` par composant `tracking = rows` (et une de plus pour les types dont on filtre les ajouts) | 4 octets par ligne et par composant |
| commutateurs | un bit par ligne et un compteur par bloc | 1 bit par ligne |
| en-tête de bloc | époque, `changed`, `bulk_changed`, longueur, compteur d'emprunt (forme B) | 40 octets par bloc et par colonne |
| table archétype → colonne d'un magasin | dense, indexée par archétype | 4 octets par paire (archétype, type) |
| magasin par clé | tableau dense de `(EntityRef, T)` ; pages d'index de 4 096 × 4 octets, allouées à la demande | 8 + `size_of::<T>()` par ligne ; 16 Kio par page utilisée |
| journal de structure | anneau fixe d'enregistrements de 16 octets | `ecs.log.capacity_records` × 16 octets |
| tampons différés | par tâche : enregistrements de 16 octets et files typées, capacité gardée | plus haut niveau observé |

**Ce que pèse une entité.** `Position`, `Velocity`, `Health` avec marques par ligne :
12 (table des entités) + 8 (colonne des handles de l'archétype) + 12 + 12 + 4 (données) +
3 × 4 (marques) = **60 octets**, plus les en-têtes de bloc divisés par le nombre de lignes
(moins d'un octet à 4 096 lignes par bloc). Sans marques par ligne : 48. La spec relève
qu'une entité du cadre orienté données d'Unreal pèse la somme de ses données plus 8 octets
d'identifiant, et qu'un objet de jeu (Actor) de l'éditeur pèse au moins 1 128 octets avant
ses composants (relevé en build d'éditeur ; un jeu cuit est plus petit d'une quantité non
relevée, `[à vérifier]` dans la spec : aucun choix n'en dépend). Mesure :
`[à mesurer : banc préparatoire prep-ecs, Q-ECS9]`.

### 6.2 Allocateurs et durées de vie

| Donnée | Allocateur (`core.md` §6.1) | Fin de vie |
|--------|-----------------------------|-----------|
| blocs de colonnes, pages du magasin par clé, blocs de la table des entités | tas, par bloc ; grandit d'un bloc, jamais par réallocation de l'ensemble | blocs de réserve gardés (`ecs.chunk.spare_per_column`) ; le reste rendu à l'étape `trim` |
| table de travail de la propagation, listes de plages d'une requête | arène de tâche (`TaskScratch`) | fin de la tâche |
| tampons différés, files d'événements, listes de déplacements du plan | `FrameBuffer` / `RetainedVec` : capacité gardée, `recycle` au point d'application | à l'étape `trim`, au-delà du plus haut niveau récent |
| journal de structure | alloué une fois à la création du monde | avec le monde |
| descripteurs de la réflexion, déclarations de composants et de systèmes | statiques (binaire) | — |
| valeur construite par `default_value` (réflexion) | tas | jamais dans une frame : chargement, commandes, outils |

Étiquettes mémoire déclarées par le monde (`core.md` §6.5) : `ecs.storage` (blocs de
colonnes et de magasins par clé), `ecs.entities`, `ecs.deferred` (tampons, files
d'événements, plan), `ecs.log`, `ecs.index` (index des identités stables et réseau). Les
données d'un module sont comptées sous `ecs.storage` (elles appartiennent au monde) ; ce
que le module garde à lui (ressources, caches) est sous ses propres étiquettes.

### 6.3 Budget d'allocation par frame

| Chemin | Allocations du tas en régime établi |
|--------|:---:|
| parcours, lecture par handle, écriture ligne par ligne ou par tranche, commutateurs | 0 |
| enregistrer des changements, émettre des événements, sous le plus haut niveau des tampons | 0 |
| appliquer des changements dont les blocs de destination existent ou sont en réserve | 0 |
| emprunts des tâches, découpage en plages, propagation | 0 (compteurs atomiques, arène de tâche) |
| première apparition d'un archétype, croissance d'une colonne au-delà de ses blocs de réserve, croissance d'un tampon au-delà de son plus haut niveau | quelques-unes, **comptées par C-2 et visibles** (journal, `world.status`) : pas un régime établi |
| commandes `entity.*` et `component.*` qui rendent une liste ou une valeur réfléchie | sur le thread du point d'entrée, hors de la frame (`commandes.md` §6) |

### 6.4 La machine de référence

Ligne de cache de 128 octets, pages de 16 Kio, deux groupes de quatre cœurs performance
qui partagent chacun un L2 de 16 Mio (spec `core-taches-threads.md` 6.9). Ce qu'ils
changent ici : la taille de bloc par défaut vise le L1 de données d'un cœur performance
(§3.5) ; les blocs de colonnes sont des allocations séparées d'au moins plusieurs pages,
donc deux tâches qui écrivent deux blocs n'écrivent jamais la même ligne de cache ; les
plages de parcours restent attachées au même worker d'une frame à l'autre quand c'est
possible, pour garder les données dans le L2 de son groupe (§3.5) ; les curseurs de
réservation sont alignés sur 128 octets. Aucune grande page (`core.md` §6.3, T-CPU-7).

### 6.5 Quand rien ne change

Scène chargée, aucune entrée, aucun mouvement : aucun changement différé (le point
d'application lit « vide » et repart) ; chaque système réactif compare quelques versions et
ne tourne pas ; la propagation ne trouve aucune ligne marquée ; l'extraction (P2) ne lit
aucune ligne ; le journal de structure n'est pas écrit ; aucune allocation. Un système qui
dépend du temps tourne (son horloge change) et ne parcourt que les blocs où un commutateur
est allumé. La part du monde dans le coût d'une frame immobile se mesure avec C-5
(`bench/scene-immobile-cpu`, seuil proposé par `frame.md`) ; ce design propose sa propre
part : **au plus 20 µs pour 1 000 000 d'entités et 200 systèmes**, à confirmer par le banc
`[à mesurer : banc annoncé bench/ecs-changement]`.

### 6.6 Ce qui borne le temps de compilation (D14, C-1)

1. Les deux crates de macros dépendent de `syn` 3, `quote` et `proc-macro2`, que
   `serde_derive` 1.0.229, `rkyv_derive` 0.8.18 et `clap_derive` 4.6.8 tirent déjà (vérifié
   sur le registre le 2026-11-17) : aucune bibliothèque d'analyse de plus dans l'arbre, et une
   seule version majeure de `syn` (`bevy_reflect_derive` 0.20.1 en ajouterait une seconde,
   `syn` 2).
2. Le code généré est **linéaire** : par type, un descripteur statique et trois `match` sur les
   champs ; par système, une fonction concrète proportionnelle à ses paramètres. Aucune
   implémentation sur des n-uplets de paramètres (`bevy_ecs` 0.20.1 en génère sur 18 sites,
   par `all_tuples!`, lu dans son source) : rien ne se monomorphise par combinaison.
3. Les macros vivent dans leurs crates `*_macros` ; `t3dd_reflect` n'a aucune dépendance
   tierce, `t3dd_ecs` une seule, sans dépendance (`atomic_refcell`).
4. Budget de la dérivation : celui de `serde` par type `[à mesurer : banc préparatoire prep-ecs,
   Q-ECS8]`, vérifié par le banc annoncé `bench/macros-expansion` ; une crate feuille de 200
   types doit rester sous C-1 (5 s en incrémental).

## 7. Défauts évités

| # | S'applique ? | Réponse du design | Vérification |
|---|:---:|---|---|
| D1 | oui | Monde par archétypes, entités par handles générationnels (génération retirée au bout du compteur), aucun `Rc`/`Arc`, aucun ramasse-miettes : une entité meurt au point d'application de sa destruction. Les références entre entités sont des handles vérifiés à chaque lecture. | tests : handle périmé → `Stale`, jamais l'entité suivante, y compris au bout du compteur ; revue : aucun `Rc`/`Arc` dans `t3dd_ecs` ; C-6 (P2) sans pic périodique |
| D2 | oui | Systèmes parallèles par défaut : le parallélisme se déduit des accès déclarés ; les conflits sont refusés à la construction du graphe ; chaque emprunt est contrôlé à l'exécution sans attente (forme B) ; parcours parallèle par plages de blocs ; application des changements différés en parallèle par magasin. | C-4, `bench/ecs-scaling` (≥ 80 % à 8 cœurs performance) ; essais A et B (§10) ; test : un système qui écrit un type non déclaré reçoit `task.access_conflict`, aucune donnée n'est touchée |
| D3 | oui | Le monde est à l'étage de simulation ; la préparation du rendu lit une copie extraite, jamais le monde ; aucune attente entre étages ne vient d'ici. | revue de `frame.md` contre §5 ; test : la préparation du rendu ne tient aucun emprunt du monde (type) |
| D4 | oui | Zéro allocation en régime établi : blocs de capacité fixe et blocs de réserve, tampons à capacité gardée, vues dans l'arène de tâche (§6.3). | C-2 (`bench/alloc-frame`, test bloquant) sur `p1-simulation` avec créations, destructions, ajouts et retraits à chaque pas |
| D5 | oui | Réflexion à la compilation, statique, sans inscription au démarrage ; niveau « textes » absent du jeu livré sauf demande ; une seule dérivation pour commandes, réglages, scène, éditeur et réseau. | test : aucun état global écrit avant `main` (les descripteurs sont des `static`) ; test : le binaire livré de `p1-simulation` ne contient aucun texte de documentation de champ ; `bench/macros-expansion` |
| D6 | non | Sans objet : aucun pipeline GPU. | — |
| D7 | non | Sans objet : aucun rendu ; le monde fournit les lignes changées à l'extraction (P3). | — |
| D8 | non | Sans objet : aucune synchronisation GPU. | — |
| D9 | non | Sans objet : les systèmes sont du Rust compilé ; rien n'est interprété (la réflexion décrit, elle n'exécute pas). | — |
| D10 | oui | Ajouter un composant ou un système ne recompile que sa crate et le jeu : les descripteurs sont produits dans la crate du type, aucun registre central à régénérer ; le gel du registre est recommençable pour le rechargement à chaud (P7). | C-1 au rapport de P1 (modifier un composant de `p1-simulation`) ; `bench/macros-expansion` |
| D11 | non | Sans objet : pas d'éditeur en P1 (P8 sépare le processus de jeu). | — |
| D12 | oui | Positions `f64` absolues sans origine mobile ; détection de changement unique, lisible par la réplication ; identité réseau dérivée de l'identité stable ; autorité en données ; ordre déterministe (§3.12, §3.13). | test d'exactitude à 2⁴² unités ; test « même monde à 1 et à 8 workers » ; revue de `reseau.md` (P9) contre §3.13 |
| D13 | oui | Aucune I/O dans le monde ; le chargement en masse s'applique sous budget à la frontière, sans couper une entité. | revue ; test de `SpawnBatch` : budget respecté par frontière, monde jamais à moitié rempli |
| D14 | oui | Quatre petites crates ; `t3dd_reflect` sans dépendance tierce, `t3dd_ecs` avec une seule (`atomic_refcell`, sans dépendance) ; macros linéaires, une seule version de `syn` ; génériques limités (§4). | mesure « socle » de `core.md` ; `bench/macros-expansion` ; C-1 |
| D15 | oui | Aucune réallocation de colonne entière (croissance par bloc), aucun compactage, aucune passe périodique sur les marques ; application en parallèle ; rien ne bloque. | `bench/ecs-structure` publie le pire temps d'une application qui fait grandir une colonne ; test du rebasage (aucune opération sur un bloc non écrit) |
| D16 | oui | Systèmes réactifs (ne tournent pas sans entrée changée), colonnes et blocs sautés, propagation des seuls sous-arbres modifiés, aucun travail quand rien ne change (§6.5) ; un module éteint n'a ni système ni donnée de travail (§3.2). | `bench/ecs-changement` (0 % modifié : < 1 µs pour 10⁶ entités) ; C-5 côté CPU ; test « module éteint » de `core.md` §12 |

Défauts locaux relevés par les specs :

| Défaut de spec | Réponse du design | Vérification |
|----------------|-------------------|--------------|
| `OBJ-F1` graphe de pointeurs et ramasse-miettes | handles, destruction déterministe au point d'application | D1 |
| `OBJ-F2` le ramasse-miettes refait tout | aucune passe sur le monde ; systèmes réactifs | D16 |
| `OBJ-F3` pause du thread de jeu pendant le marquage | aucun marquage | C-6 (P2) |
| `OBJ-F4` verrous globaux uniques | réservation atomique ; tampons par tâche ; aucun verrou | test : création depuis 8 tâches ; revue (aucun `Mutex` dans `t3dd_ecs`) |
| `OBJ-F5` création d'objet lourde | réservation + un enregistrement ; aucune recherche de nom, aucun index à tenir sauf pour les identités portées | `bench/ecs-structure` |
| `OBJ-F6` une allocation par objet | lignes dans des blocs partagés | C-2 |
| `OBJ-F7` hiérarchie de scène en pointeurs | liens par handles dans `HierarchyLinks`, données en colonnes | revue ; test de la propagation |
| `OBJ-F8` propagation immédiate et récursive | propagation en un point, des seuls sous-arbres modifiés, en parallèle | `bench/ecs-changement`, charge « hiérarchie » |
| `OBJ-F9` réflexion lourde au runtime | descripteurs statiques ; accès par `match` généré, sans appel virtuel par propriété sur un chemin chaud | `bench/reflect` |
| `OBJ-F10` génération de code avant compilation, coût de démarrage | macros dérivées dans le build normal ; aucun objet par défaut créé au démarrage | test « rien avant `main` » ; `bench/demarrage` de `core.md` |
| `OBJ-F11` références non déclarées invisibles | sans objet : aucune durée de vie ne dépend des références ; une référence périmée se voit à la lecture | test `Stale` |
| `OBJ-F12` destruction conditionnée aux ressources externes | le monde ne retarde rien ; le propriétaire d'une ressource la rend après les frames en vol (Q-3) | revue de `frame.md` et `gpu.md` |
| `OBJ-F13` tick par composant | systèmes par requête, réactifs | C-5 |
| `OBJ-F14` taille d'objet et d'entrée non maîtrisée | 12 octets de table plus les données ; tout le reste est payé par qui le porte | `prep-ecs` Q-ECS9 |
| `OBJ-F15` délégués à liste dynamique | événements en files, lecteurs par curseur, aucun appel indirect par abonné | test « événements sans allocation » |
| `OBJ-F16` parallélisme du marquage plafonné | sans objet : aucun marquage | — |
| `OBJ-F17` étapes séquentielles dans la pause | sans objet | — |
| `OBJ-F18` grappes inopérantes | sans objet | — |
| `OBJ-F19` Mass : aucune détection de changement | trois niveaux de marques, systèmes réactifs | `bench/ecs-changement` |
| `OBJ-F20` Mass dépend du modèle objet | aucun modèle objet : fonctions, valeurs, descripteurs statiques | revue |
| `OBJ-F21` changement de composition = recopie complète | commutateurs et magasin par clé pour les états fréquents ; déplacements regroupés et parallèles par magasin pour les autres | `bench/ecs-structure` : basculer 10 % des entités par commutateur, par clé, par archétype |
| `OBJ-F22` commandes différées sérialisées et allouées | ordre fixé sans clé fournie, plan séquentiel, données en parallèle, zéro allocation | test « même monde à 1 et à 8 workers » ; C-2 |
| `OBJ-F23` passerelle avec les objets de jeu | une seule représentation ; données dérivées à écrivain unique (EX-20) | revue |
| `OBJ-F24` Mass : pas de hiérarchie, de nom, de défauts | `ChildOf`, `HierarchyLinks`, `Name`, défauts par la réflexion, dans le socle | tests de §3.12 |
| `OBJ-F25` à `OBJ-F37` (document, compositions, identités, annulation, mise en place d'un niveau) | `scene.md` ; ce que le monde fournit pour y répondre : §3.15 | revue de `scene.md` |
| `NET-F1` réseau posé sur le modèle objet | modèle de données de la réplication dans le monde dès P1 (§3.13) | revue de P9 |
| `NET-F6` travail refait quand rien ne change | marques de ligne : une ligne non marquée n'est jamais comparée | `bench/ecs-changement` |
| `NET-F13` références d'objets dépendantes de noms | identité réseau dérivée du `StableId` ou attribuée ; aucun chemin de noms | revue de P9 |
| `NET-F15` deux identités à garder synchrones, marquage par propriété | une identité réseau par entité et son index, tenus au point d'application ; marquage par ligne posé par l'accès, pas par le code de jeu | revue de P9 |
| `WLD-F9` recentrage d'origine non intégré | aucune origine mobile | test d'exactitude à 2⁴² |

## 8. Techniques appliquées

| Technique | Niveau | Appliquée ici ? | Comment | Statut sur la machine de référence |
|-----------|:---:|:---:|---------|------------------------------------|
| `T-CPU-1` SoA, alignement, pas de faux partage | MUST | oui | un tableau par type de composant, en blocs ; blocs alloués séparément ; curseurs partagés en `CacheAligned` (128 octets) ; aucun compteur partagé pendant un parcours | mesurable |
| `T-CPU-2` SIMD sur les boucles chaudes | MUST | oui | les tranches d'un bloc se vectorisent sans contrôle de bornes (constaté sur l'essai, NEON) ; les lots de `t3dd_math` s'appliquent aux tranches ; disposition « champs séparés » selon Q-ECS7 | mesurable (NEON) ; spécifiée seulement (AVX2) |
| `T-CPU-3` mimalloc, arènas, pools | MUST | oui | blocs de colonnes sur le tas global (mimalloc), vues et tables de travail dans l'arène de tâche, tampons à capacité gardée (`core.md`) | mesurable |
| `T-CPU-4` ordonnanceur conscient de la topologie | MUST | non ici | `ordonnanceur.md` ; ce design lui donne des plages contiguës stables d'une frame à l'autre (§3.5) | adaptée |
| `T-CPU-5` pas de mutex sur le chemin d'une frame | MUST | oui | aucun verrou dans le monde ; partage par emprunts vérifiés ; une opération atomique par réservation d'entité | mesurable |
| `T-CPU-6` pas fixe et interpolation | MUST | en partie | placement en un point défini, lignes marquées pour l'extraction ; la boucle et l'interpolation : `frame.md` | mesurable |
| `T-CPU-7` grandes pages | SHOULD | non | aucune grande page pour un programme sur Apple Silicon (`core.md` §6.3) | spécifiée seulement |
| `T-CPU-8` changements d'état ECS différés | SHOULD | **oui, dès la première version** | §3.8 : jamais de changement d'archétype au milieu d'un système, ordre fixé, application parallèle | mesurable |
| `T-LAT-6` aucune allocation système, I/O ni compilation dans une frame | MUST | oui | §6.3, D13 | mesurable |
| `T-PIL-1` registre de commandes unique | MUST | oui (ses commandes) | §9, déclarées par `#[command_set]` | mesurable |
| `T-PIL-2` mode sans fenêtre | MUST | oui | le monde ne dépend d'aucune fenêtre ; `p1-simulation` tourne sans | mesurable |
| `T-PIL-3` test de parité | MUST | oui (ses commandes) | entrent dans le test de `commandes.md` | mesurable |
| `T-REG-1` registre de réglages unique | MUST | oui (ses réglages) | §9 ; lus sans coût : le monde copie ses réglages dans sa ressource de configuration à leur changement, et les systèmes qui en dépendent sont réveillés par sa version | mesurable |
| `T-REG-3` test de couverture des réglages | MUST | oui (ses réglages) | entrent dans le test de `reglages.md` | mesurable |

Aucune technique MUST du chantier n'est en écart du fait de ce design ; T-CPU-4 et T-CPU-6
sont portées par leurs designs.

### État de l'art

Recherches du 2026-11-17.

| Technique récente | Source et date | Gain attendu ici | Retenue ? | Mesure qui le justifie ou banc qui le montrera |
|-------------------|----------------|------------------|:---:|---------------------------------------------------|
| Marque de changement par colonne en plus de la marque par ligne (« summary tick », `bevy_ecs` 0.20, octobre 2026 : 132 fois plus rapide sur une extraction de maillages selon l'annonce) | https://bevy.org/news/bevy-0-20/ ; source `bevy_ecs` 0.20.1 (`change_detection/params.rs`) | sauter une colonne entière inchangée | **oui, et au-delà** : trois niveaux (colonne, bloc, ligne), sans passe périodique de rebouclage (`bevy_ecs` en garde une, `check_change_ticks`) | `prep-ecs` Q-ECS4 ; `bench/ecs-changement` |
| Composants qui ne fragmentent pas les archétypes, stockage épars au choix du composant, enfants ordonnés (Flecs 4.1 et 4.2, novembre 2026) | https://github.com/SanderMertens/flecs/releases/latest ; https://sourceforge.net/projects/flecs.mirror/files/v4.1.0 | ajouts et retraits fréquents sans déplacement | **oui** : magasin par clé au choix du composant (§3.5) ; ordre des enfants par liens chaînés | `bench/ecs-structure` |
| Composants activables (un bit par entité, pas de changement de structure ; Unity Entities 1.x) | https://docs.unity3d.com/Packages/com.unity.entities@1.3/manual/components-enableable-intro.html | EX-16 : un état fréquent coûte un bit | **oui** : commutateurs, avec en plus le saut des blocs où aucune ligne n'est allumée | `bench/ecs-structure` |
| Marque de changement par bloc posée à toute prise en écriture (Unity Entities : « la version change même si la donnée ne change pas ») | https://docs.unity3d.com/Packages/com.unity.entities@1.0/api/Unity.Entities.ArchetypeChunk.DidChange.html | — | **dépassée** : la marque par tranche ne se pose que si l'on choisit l'écriture par tranche ; l'écriture ligne par ligne ne marque que ce qui est écrit | test « lecture à travers `Mut` ne marque rien » |
| Ordre déterministe des commandes différées enregistrées en parallèle, par une clé de tri que l'auteur fournit (Unity, `ParallelWriter`, clé conseillée : rang du bloc dans la requête ; rejeu sur un seul thread) | https://docs.unity3d.com/Packages/com.unity.entities@1.3/manual/systems-entity-command-buffer-playback.html | rejeu, réseau | **dépassée** : la clé est posée par le monde (rang du système, rang du bloc, rang dans la tâche), l'auteur n'a rien à fournir ; application des données en parallèle par magasin | test « même monde à 1 et à 8 workers » |
| Ordre faible entre systèmes, mélange aléatoire de l'ordre des systèmes en conflit pour trouver les dépendances cachées (`bevy_ecs` 0.20) | https://bevy.org/news/bevy-0-20/ | trouver un ordre implicite | **plus tard**, proposé à `ordonnanceur.md` : un mode de test qui mélange l'ordre des systèmes non contraints, pour vérifier que le résultat ne dépend pas d'un ordre implicite `[à accorder avec ordonnanceur.md]` | — |
| Conversion d'un objet de trait vers `dyn Any` (« trait upcasting ») et emprunts mutables disjoints dans une tranche (`get_disjoint_mut`), stables depuis Rust 1.86 | https://blog.rust-lang.org/2025/04/03/Rust-1.86.0/ | stockage typé et déplacements entre colonnes **sans `unsafe`** | **oui** : c'est ce qui rend le magasin par type écrivable en Rust sûr | essai compilé (§10) |
| ECS sans `unsafe` publiés (`secs` 0.1.0 : ensembles épars et cellules à emprunt dynamique, un seul thread) | https://github.com/wick3dr0se/secs ; source `secs` 0.1.0 | — | **non** : ni archétypes, ni parallélisme ; ce design obtient les deux par le partage statique par étape | §10 |
| Réflexion par descripteurs constants (`facet` 0.46, dérivation sur `unsynn`) | https://github.com/facet-rs/facet | description statique, nombreux formats | **non** comme dépendance (accès par pointeurs typés effacés, version 0.x qui change souvent, « buyer beware » sur sa page) ; **retenue comme idée** : nos descripteurs sont statiques aussi | `prep-ecs` Q-ECS8 (coût de sa dérivation, pour référence) |
| `syn` 3 (2026), partagé par `serde_derive`, `rkyv_derive`, `clap_derive` | registre public, versions lues le 2026-11-17 | aucune bibliothèque d'analyse de plus | **oui** | §6.6 |

### Notions tirées de Trillion3D

Sans objet : `docs/regles/11-trillion3d.md` n'attache aucune étude à ce design, et aucune
étude ne décrit le stockage des entités du moteur web. La correspondance entre nos composants
et les objets du document de niveau de Trillion3D appartient à l'export web (P8b).

### Export web

| Fonction du système | À l'export web | Ce que fait l'export |
|---------------------|:---:|----------------------|
| le monde dans la logique de jeu compilée en WebAssembly (DEC-041) | gardée | le même code, en Rust sûr, se compile pour WebAssembly ; sans threads dans la page, l'ordonnanceur exécute les tâches l'une après l'autre ; l'ordre d'application ne dépend pas des threads (§3.8), donc le résultat est le même |
| positions `f64` | gardée dans la logique de jeu ; réduite au rendu | le rendu web reçoit des positions relatives, comme le natif ; ce que le document de niveau de Trillion3D sait porter est à `export-web.md` (avertissement si une position sort de sa plage) |
| réflexion, niveau « exécution » | gardée | — |
| réflexion, niveau « textes » | perdue dans le jeu exporté | l'éditeur web a ses propres libellés |
| parcours parallèle | réduite | un seul thread si la page n'en a pas |
| commandes `entity.*`, `component.*`, `world.*`, `system.*` | réduite | selon ce que `export-web.md` garde du pilotage dans la page |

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
| `world.status` | — | entités vivantes, réservées ; archétypes ; blocs ; octets par étiquette ; version courante ; plus haut niveau des tampons | `observe` | non | — |
| `world.archetype.list` | `cursor?` | archétypes : types, lignes, blocs, lignes par bloc | `observe` | non | — |
| `world.change.list` | `after` (version), `kinds?`, `types?`, `limit` | enregistrements du journal de structure, trous signalés | `observe` | non | — |
| `world.get_fingerprint` | `form` (`layout` ou `content`) | empreinte, nombre d'entités couvertes | `observe` | non | — |
| `world.resource.list` | `module?` | ressources : type, module, version | `observe` | non | — |
| `world.resource.get` | `type`, `field?` | valeur par la réflexion | `observe` | non | — |
| `world.resource.set` | `type`, `value` ou `field` + `value`, `dry_run` | valeur effective | `control` | non | — |
| `system.list` | `module?`, `phase?` | systèmes : module, phase, accès, politique, état (allumé, éteint), dernière version, exécutions, sauts, temps cumulé | `observe` | non | — |
| `system.describe` | `name` | déclaration complète, contraintes d'ordre, conflits avec les autres systèmes de sa phase | `observe` | non | — |
| `system.enable` / `system.disable` | `name`, `dry_run` | état effectif ; les systèmes qui dépendaient de son ordre | `control` | non | `system.enabled`, `system.disabled` |

Le graphe d'ordonnancement d'une frame se lit par `task.graph.get` (`ordonnanceur.md`) ;
les phases par les commandes de `frame.md`.

Sujets d'événements de ce design : `entity.created`, `entity.destroyed`, `entity.reparented`
(regroupés par point d'application : une liste par frontière, pas un événement par entité),
`component.changed` (sur abonnement explicite, par type : la tâche de service ne lit les
marques de ce type que s'il a un abonné), `system.enabled`, `system.disabled`. Sans abonné,
aucun ne coûte rien (`commandes.md` §3.7.3).

Ce qui ne peut pas être exposé : rien. Le stockage d'un type (dense ou par clé), son
marquage et son rôle sont des choix de compilation : ils se **lisent** par
`component.describe`.

### Réglages

Déclarés par le mécanisme de `reglages.md` une fois validé.

| Réglage | Type | Défaut, et d'où il vient | Bornes | Unité | Portée | Prise d'effet | Valeur par niveau de rendu |
|---------|------|--------------------------|--------|-------|--------|:---:|----------------------------|
| `ecs.chunk.target_bytes` | entier | 65 536, à mesurer (`prep-ecs` Q-ECS2) | 1 page à 1 Mio | octets | moteur, projet | rechargement (archétypes créés ensuite) | — |
| `ecs.chunk.min_rows` | entier | 64 : sous ce nombre, l'en-tête de bloc pèse plus de 1 % pour une ligne de 32 octets | 1 à 65 536 | lignes | moteur | rechargement | — |
| `ecs.chunk.max_rows` | entier | 16 384 : au-delà, la plus petite colonne (étiquette exclue) dépasse la page pour une ligne d'un octet, et la granularité du parallélisme se perd | 64 à 1 048 576 | lignes | moteur | rechargement | — |
| `ecs.chunk.spare_per_column` | entier | 1 : une population qui oscille autour d'une frontière de bloc n'alloue rien | 0 à 64 | blocs | moteur, projet | immédiat | — |
| `ecs.change.default_tracking` | choix : `rows`, `chunks` | `rows`, à mesurer (`prep-ecs` Q-ECS3) | — | — | projet | build (la déclaration d'un type) | — |
| `ecs.parallel.min_rows_per_task` | entier | 4 096, à mesurer (`prep-ecs` Q-ECS5) | 64 à 1 048 576 | lignes | moteur, projet | immédiat | — |
| `ecs.parallel.max_tasks_per_worker` | entier | 4 : assez pour équilibrer, peu pour le surcoût de lancement, à mesurer (`bench/ecs-scaling`) | 1 à 64 | tâches | moteur | immédiat | — |
| `ecs.apply.parallel_min_moves` | entier | 1 024, à mesurer (`bench/ecs-structure`) | 0 à 10⁷ | déplacements | moteur | immédiat | — |
| `ecs.apply.batch_budget_us` | entier | 2 000 : un huitième d'une frame à 60 Hz, à mesurer avec `scene.md` | 100 à 10⁶ | µs | projet, scène | immédiat | — |
| `ecs.log.capacity_records` | entier | 65 536 (1 Mio) | 1 024 à 2²⁴ | enregistrements | moteur, projet | rechargement | — |
| `ecs.log.retained_versions` | entier | la valeur qui couvre 2 s de jeu à 60 Hz, à fixer quand `frame.md` donne le nombre de versions par frame `[à accorder avec frame.md]` | 1 à 2³² | versions | projet | immédiat | — |
| `ecs.entity.max` | entier | 16 777 216 (2²⁴) : réserve la table des blocs (8 octets par bloc), pas les entités | 2¹⁰ à 2³² − 1 | entités | projet | rechargement | — |
| `ecs.entity.block_entries` | entier | 16 384 (192 Kio par bloc : douze pages) | 1 024 à 2²⁰ | entrées | moteur | rechargement | — |
| `ecs.archetype.warn_count` | entier | 4 096 : au-delà, un avertissement au journal nomme les types qui fragmentent | 16 à 2²⁰ | archétypes | projet | immédiat | — |
| `ecs.spatial.min_rows_per_task` | entier | 1 024, à mesurer (`bench/ecs-changement`, charge « hiérarchie ») | 64 à 2²⁰ | lignes | moteur | immédiat | — |
| `ecs.events.retention_frames` | entier | 2 : la frame de l'émission et la suivante (Q-7) | 1 à 16 | frames | moteur | rechargement | — |
| `reflect.descriptions` | booléen (feature `descriptions`) | vrai pour l'éditeur, les outils et les hôtes de développement ; faux pour un jeu livré, sauf choix du projet | — | — | projet | build | — |

Constantes gardées en dur :

| Constante | Valeur | Raison |
|-----------|--------|--------|
| découpage d'`EntityRef` | 32 bits d'index, 32 de génération | `core.md` (`define_handle!`) |
| largeur d'une clé de type | 16 bits (65 535 types) | format des clés dans les ensembles de bits et l'empreinte ; un jeu ne déclare pas autant de types, et le registre refuse au-delà en nommant le module |
| largeur d'une version | 64 bits ; marque de ligne : 32 bits depuis l'époque du bloc ; rebasage à 2³² avec époque à `version − 2³¹` | format des marques (§3.6) ; c'est ce qui exclut tout rebouclage et toute passe périodique |
| lignes par bloc | une puissance de deux | le bloc et la ligne se tirent d'une ligne d'archétype par décalage et masque |
| taille d'un enregistrement du journal de structure | 16 octets | format de l'anneau |
| taille d'une page d'index du magasin par clé | 4 096 entrées | une page de 16 Kio de la machine de référence ; la lire en est une constante de compilation |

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
| ordre de parcours et d'application déterministe, clés de type identiques sur toutes les machines (P8b, P9) | clés par ordre d'inscription à l'exécution | clés par `TypeId` (pas stable entre compilations) | non vérifié | offert (§3.4) | — |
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

**Rapide.** `[à mesurer : banc préparatoire prep-ecs, Q-ECS1]` : notre forme de stockage (un
témoin en Rust sûr, écrit dans le banc) face à `bevy_ecs` et `hecs`. Règle : retenue si elle
est à 10 % près de la meilleure sur chaque opération chaude (parcours, lecture par handle,
parcours parallèle) et à 25 % près sur les changements de structure ; au-delà, optimiser et
remesurer ; un écart qui reste au-delà de 10 % remonte au mainteneur (§13, question 4).

**Réversible.** Le jeu et les autres crates du moteur ne voient que nos types : `World`,
`EntityRef`, `Query` (syntaxe lue par la macro), `Mut`, `DeferredWriter`, `SystemDecl`, la
réflexion. Changer le stockage (le nôtre, ou une bibliothèque dessous si la mesure l'imposait)
toucherait l'intérieur de `t3dd_ecs` (`storage`, `deferred`, `stage`) et le code que génère
`t3dd_ecs_macros` ; pas le code des systèmes, ni les formats (les clés de type et les
empreintes ne dépendent pas du stockage). Ce qui le contrôle : aucune signature publique de
`t3dd_ecs` ne nomme un type d'une bibliothèque (test, comme `dev.math_api.check` de `core.md`).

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
| coût de compilation (D14, C-1) | `syn` 2 en plus de `syn` 3 ; à mesurer | dérivation légère annoncée ; à mesurer | à mesurer | linéaire ; budget = `serde` (§6.6) |
| stabilité (réversibilité) | suit les versions du moteur Bevy | 0.x, version candidate 0.50 en cours | stable | à nous |

**Lecture.** Aucune ne porte les versions de type, la réplication, ni les genres dont la scène
et le monde ont besoin ; `facet` est la plus proche par ses descripteurs constants, mais
change souvent et accède aux valeurs par pointeurs effacés. **Retenue : la nôtre.** Mesure :
le coût de compilation des trois, pour fixer le budget de la nôtre `[à mesurer : banc
préparatoire prep-ecs, Q-ECS8]`. Réversible : les descripteurs sont nos types ; aucune autre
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
| `syn` (macros seulement) | 3.0.10 | `default-features = false`, `derive`, `parsing`, `printing`, `proc-macro`, `clone-impls` | MIT OR Apache-2.0 | `proc-macro2` 1.0.107 (MIT OR Apache-2.0), `quote` 1.0.47 (idem), `unicode-ident` 1.0.27 ((MIT OR Apache-2.0) AND Unicode-3.0) : liste blanche | admise |
| `quote` | 1.0.47 | défaut | MIT OR Apache-2.0 | `proc-macro2` | admise |
| `proc-macro2` | 1.0.107 | défaut | MIT OR Apache-2.0 | `unicode-ident` | admise |
| `atomic_refcell` (`t3dd_ecs`, forme B) | 0.1.14 | défaut | Apache-2.0 OR MIT | aucune | admise ; proposée par `ordonnanceur.md`, qui la pèse sur les trois critères de DEC-102 (son §10) ; l'essai B l'a résolue et contrôlée seule : licenses ok |

`t3dd_reflect` n'a **aucune dépendance tierce** ; `t3dd_ecs` n'en a qu'une, `atomic_refcell`
(forme B du §3.9) : tout le reste vient du socle (`core.md`) et de la bibliothèque standard. Les candidates du banc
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
3. **Deux essais compilés**, hors du dépôt, le 2026-11-17 : toolchain 1.99.1, édition 2024,
   `unsafe_code = "forbid"` ; essai A sans dépendance, essai B avec `atomic_refcell` 0.1.14.
   Résultats :

| Essai | Résultat |
|-------|----------|
| magasins par type rangés derrière `Box<dyn ErasedStore>` (`Any` en super-trait), retrouvés par conversion vers `dyn Any` puis vers le type concret | **compile et tourne** |
| partage du monde pour une étape : un magasin écrit donné en `&mut` à son seul écrivain, un magasin lu donné en `&` à deux lecteurs ; les deux systèmes tournent en même temps (`std::thread::scope`) | **compile et tourne** ; deux écrivains d'un même magasin sont refusés par le partage (erreur rendue) |
| dans un système, blocs d'une colonne écrite (`&mut`) appariés aux blocs d'une colonne lue (`&`), répartis sur plusieurs threads | **compile et tourne** |
| déplacer une ligne d'une colonne à une autre du même magasin (`get_disjoint_mut`) ; retrait par échange à travers les blocs | **compile et tourne** ; les colonnes restent denses |
| marquage par ligne seulement sur écriture réelle (`Mut<T>` et `Cell<bool>` par bloc) ; rebasage d'un bloc qui ne perd aucun changement | **compile et tourne** |
| application de changements différés dans l'ordre du rang de bloc, indépendant de l'ordre des threads ; tampons qui gardent leur capacité | **compile et tourne** |
| réflexion : écriture d'un champ par son nom, bornes vérifiées, type faux refusé, par `match` généré et conversion vers `dyn Any` | **compile et tourne** |
| réservation d'entités depuis 8 threads par une opération atomique : 8 000 handles distincts | **compile et tourne** |
| découper le monde pour deux étapes en même temps | **refusé** (E0499) |
| garder une colonne obtenue d'une étape au-delà de la vie du monde | **refusé** (E0597) |
| une tâche qui garde son bloc au-delà de la portée | **refusé** (E0597) |
| code machine de la boucle `p += v * dt` sur les tranches d'un bloc (`--release`, `apple-m1`) | **vectorisée** (`fmul.4s`, `fadd.4s`, chargements `ldp q`), **aucun contrôle de bornes** ni appel de panique dans la boucle |
| **essai B** : le même stockage partagé par une seule possession partagée ; quatre workers **persistants** qui ne reçoivent que des tâches `'static` ; chaque tâche prend les magasins en partagé et ses blocs en exclusif (écrits) ou en partagé (lus) par `atomic_refcell`, conversion vers le type concret par `AtomicRef::filter_map` | **compile et tourne** ; résultat juste sur les 16 blocs |
| essai B : un bloc déjà emprunté en exclusif ; un changement de structure pendant qu'un magasin est lu | **refusés à l'exécution, sans attente** (erreur rendue) |
| essai B : changement de structure à la frontière, magasin pris en exclusif, blocs atteints par `get_mut` (sans opération atomique) | **compile et tourne** |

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
n'est qu'un filet. La mesure dira si (a) à (c) et (e) pèsent
`[à mesurer : banc préparatoire prep-ecs, Q-ECS1]` ; si oui, la seule issue admise est le
dossier de DEC-086 (§13, question 4), jamais un `unsafe` glissé dans `t3dd_ecs`.

Bibliothèques tierces à `unsafe` interne : à l'exécution, `atomic_refcell` 0.1.14 (15
occurrences du mot `unsafe` dans son source, une cellule à emprunt dynamique dont le compteur
est atomique ; dépôt de Mozilla, 16,7 millions de téléchargements selon `ordonnanceur.md` §10) :
c'est elle qui offre l'interface sûre de la forme B ; sans elle, il faudrait la forme A et une
portée. À la compilation seulement : `syn`, `quote` et
`proc-macro2` ne tournent qu'à la compilation ; ce sont les bibliothèques d'analyse de macros
les plus utilisées de l'écosystème (`syn` : plus de 900 millions de téléchargements sur les 90
derniers jours selon le registre, lu le 2026-11-17).

## 11. Alternatives rejetées

| Alternative | Pourquoi elle était envisageable | Pourquoi elle est rejetée |
|-------------|----------------------------------|---------------------------|
| `bevy_ecs` comme stockage, derrière nos types | la plus complète des bibliothèques Rust ; marques par ligne et par colonne | son parallélisme passe par ses propres threads ou par `UnsafeWorldCell` chez nous ; colonnes réallouées ; passe périodique de rebouclage ; interface qui change à chaque version 0.x ; implémentations sur n-uplets coûteuses à compiler (§10) |
| `hecs` comme stockage | petit, stable, requêtes concurrentes sur `&World` | conflits détectés à l'exécution (panique en jeu) ; pas de blocs, pas de détection de changement, pas d'ordre fixé des changements différés ; ce qui manque est le cœur de ce design (§10) |
| Flecs par sa liaison Rust | le plus riche (relations, stockage épars, enfants ordonnés) | bibliothèque C (script de build, chaîne C pour WebAssembly), liaison Rust jeune (0.2.2, dernière publication en 2025) ; écart à « tout en Rust » sans chiffre qui le justifie |
| Tables par archétype (une table, toutes ses colonnes) écrites chez nous | la forme la plus répandue ; un accès de moins par handle | deux systèmes qui écrivent deux colonnes d'une même table demandent des emprunts dynamiques par colonne : `unsafe` ou verrou (§3.5) |
| Emprunts dynamiques par colonne avec verrous de la bibliothèque standard (`RwLock` par colonne) | Rust sûr, forme connue | un verrou par colonne et par système sur le chemin d'une frame (interdit, `07-conventions-rust.md`) ; conflit découvert pendant le jeu au lieu de la construction du graphe |
| Ensembles épars seulement (pas d'archétypes) | ajouts et retraits en O(1) | parcours d'une requête à plusieurs types par recherche dans chaque ensemble : pas linéaire en mémoire (EX-5) ; gardés comme option par composant (§3.5) |
| Marques de changement par bloc seulement, posées à toute prise en écriture | une écriture par bloc | la réplication et la scène ont besoin de la ligne ; une lecture qui ne change rien ne doit rien marquer (§8, Unity) |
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
| les enfants en `Vec<EntityRef>` par parent | parcours direct des enfants | une allocation par parent ; liens chaînés par handles à la place |
| Réflexion `bevy_reflect` ou `facet` | existe, éprouvée pour la première | §10 : ni versions de type, ni réplication, ni genres ; registre au démarrage ou interface qui change souvent |
| `serde` comme seule description | universel | pas de documentation, de bornes ni d'unités des champs ; il faudrait une seconde dérivation (`schemars`) pour les schémas : deux sources (`commandes.md` §3.3.1) |
| Analyse des macros par `unsynn` ou `venial` | dérivations plus rapides à compiler annoncées | `syn` 3 est déjà dans l'arbre : une bibliothèque de plus au lieu d'une de moins (§10) |
| Macros déclaratives (`macro_rules!`) au lieu de macros procédurales | aucun coût de compilation de la macro | diagnostics pauvres, pas d'analyse des attributs complexes (bornes, motifs), expansion lente sur de gros types |
| Implémentations génériques sur des n-uplets de paramètres de système | ergonomie connue (fonction quelconque = système) | coût de compilation combinatoire (D14) ; la macro `#[system]` génère du code concret |

## 12. Plan de tests et de mesures

| Critère | Comment il est mesuré | Banc ou test | Seuil |
|---------|-----------------------|--------------|-------|
| `C-2` | `p1-simulation` en régime établi, avec à chaque pas : créations, destructions, ajouts et retraits de composants, commutateurs, événements, propagation, parcours parallèles ; fenêtre ouverte du début à la fin de la frame (allocateur de comptage de `core.md`) ; par tâche (sonde par thread de `core.md`) | `bench/alloc-frame` (test bloquant) | 0 allocation |
| `C-4` | 1 000 000 d'entités, une trentaine de systèmes aux accès mêlés (certains disjoints, certains en conflit), parcours parallèles, changements différés ; 1, 2, 4, 6, 8 workers sur les cœurs performance | **`bench/ecs-scaling`** (banc annoncé) | efficacité ≥ 80 % à 8 workers |
| `C-5` (part du monde) | scène de 1 000 000 d'entités chargée, aucune entrée, aucun mouvement, 200 systèmes | `bench/ecs-changement`, charge « immobile » ; `bench/scene-immobile-cpu` (`frame.md`) | ≤ 20 µs par frame pour le monde (proposé, §6.5) |
| détection de changement | lecteur de 1 000 000 d'entités, 0 %, 1 %, 10 %, 100 % modifiées, par tranche et ligne par ligne ; hiérarchie de 100 000 entités, 1 % des racines bougent | **`bench/ecs-changement`** (banc annoncé) | 0 % : < 1 µs ; coût proportionnel aux lignes modifiées |
| changements de structure | 100 000 créations et destructions par pas ; ajouts et retraits de 10 % des entités par archétype, par commutateur, par magasin par clé ; temps du plan, des données, du journal ; à 1 et 8 workers ; pire temps d'une application qui fait grandir une colonne | **`bench/ecs-structure`** (banc annoncé) | publié ; 0 allocation en régime établi |
| réflexion | lire et écrire un champ par chemin ; parcourir un composant de 20 champs avec un visiteur ; comparer à l'accès direct | **`bench/reflect`** (banc annoncé) | publié ; 0 allocation pour un champ scalaire |
| temps de compilation des dérivations | crate de 200 types dérivés (`Reflect`, `Component`) et de 50 systèmes ; froid et incrémental après modification d'un type | **`bench/macros-expansion`** (banc annoncé) | incrémental sous C-1 (5 s) ; par type, au plus le coût de `serde` (`prep-ecs` Q-ECS8) |
| déterminisme | le même script de commandes et les mêmes systèmes, à 1, 2, 8 workers, 100 frames | test | même empreinte `layout` à chaque frame |
| accès contrôlés | deux systèmes en conflit dans une même étape (refusé à la construction du graphe) ; un système qui emprunte un type non déclaré, ou un bloc déjà emprunté (refusé à l'exécution, sans attente, `task.access_conflict`) ; un changement de structure pendant une étape (refusé) | tests | refusés, aucune donnée touchée |
| handles | génération retirée au bout du compteur ; `Stale` après destruction ; `NotYetCreated` avant application | tests | — |
| rebasage | 10⁷ versions simulées sur quelques blocs écrits et des blocs jamais écrits | test | aucun faux négatif ; aucun bloc non écrit touché |
| marquage | une lecture à travers `Mut` ne marque rien ; `set_if_changed` d'une valeur égale ne marque rien | tests | — |
| positions | erreur de `relative_to` et d'aller-retour de la propagation à 2⁴² unités de l'origine | test | sous le seuil d'EX-24 (réglage du monde, `monde.md`) |
| module éteint | `module.disable` d'un module témoin : composants `runtime` retirés, `authored` gardés, systèmes retirés, étiquettes à zéro | test (avec `core.md` §12) | — |
| rien avant `main` | aucun état global écrit avant le démarrage du monde ; aucun texte de documentation dans le binaire livré de `p1-simulation` | test ; lecture du binaire (`strings` sur une chaîne témoin) | — |
| couverture | chaque commande de §9 dans le test de parité ; chaque réglage dans le test de couverture | tests de `commandes.md` et `reglages.md` | 100 % |
| stockage, taille de bloc, marquage, parallélisme, positions, coût des dérivations | banc préparatoire | `bench/prep-ecs` | règles du §10 et de la demande |

**Banc préparatoire demandé** : `bench/prep-ecs/` (aucune logique du moteur, aucun
`unsafe`) ; la demande détaillée — candidates, versions, options, charges, questions
Q-ECS1 à Q-ECS10 et règles de décision — est remise à l'agent qui conduit le chantier avec
ce design.

Tests unitaires : table des entités (réservation concurrente, blocs, générations),
archétypes et arêtes, colonnes par blocs (croissance sans déplacement, retrait par échange à
travers les blocs, blocs de réserve), magasin par clé, commutateurs (saut des blocs éteints),
versions et rebasage, requêtes (correspondance incrémentale), plan d'application (alignement
des lignes entre magasins après une suite aléatoire de changements, comparé à un modèle
naïf), journal de structure (trou signalé), propagation (comparée à un calcul récursif
naïf), réflexion (chaque attribut, chaque genre, empreinte de forme).

Exemple : `examples/p1-simulation`, partagé par les designs de P1 ; ce design y apporte le
monde, quelques composants et systèmes témoins (mouvement, hiérarchie, créations et
destructions), et les commandes `entity.*`, `component.*`, `world.*`, `system.*`.

## 13. Écarts, risques, questions ouvertes

### Écarts au brief et aux règles

| Écart | Coût | Raison |
|-------|------|--------|
| Le stockage n'est pas rangé « par archétype » au sens d'une table qui porte toutes ses colonnes : les entités sont bien groupées par archétype, mais chaque type de composant a son magasin (§3.5) | un accès de plus par lecture par handle ; une méthode par magasin pour déplacer une entité ; mesurés par `prep-ecs` | c'est ce qui rend le parallélisme exprimable en Rust sûr (DEC-042, DEC-083) |
| La hiérarchie et le placement vivent dans `t3dd_ecs` (module `spatial`), et non dans une crate à part | une crate du socle un peu plus grande | tout le moteur les lit ; une crate de plus ne servirait pas D14 (aucune dépendance de plus) |
| `t3dd_ecs` dépend de `t3dd_tasks`, `t3dd_command` et `t3dd_settings` (couche 1, même couche) | ordre de compilation : ces crates avant le monde | les nœuds de graphe et le contexte de tâche de l'ordonnanceur, la déclaration des commandes et des réglages ; aucun cycle (§3.1) |
| Une seule dépendance tierce à l'exécution, `atomic_refcell` (forme B), et à la compilation `syn` 3, `quote`, `proc-macro2` (déjà dans l'arbre) | une bibliothèque sans dépendance | tâches `'static` de `ordonnanceur.md` (§3.9) |

### Risques

- **Le Rust sûr trop lent** sur une opération chaude (Q-ECS1). Moyen de le lever : le banc
  avant la porte ; l'issue est écrite (§10, question 4).
- **Le coût des emprunts de la forme B** (§3.9) : la ligne du compteur d'un magasin est
  partagée par toutes les tâches qui touchent ce type ; avec des plages trop petites, elle
  passerait d'un cœur à l'autre à chaque tâche. Moyen de le lever : des plages d'au moins
  `ecs.parallel.min_rows_per_task` lignes, le banc « emprunts » de `ordonnanceur.md` et
  `bench/ecs-scaling` ; si le coût dépasse 1 % du temps d'un système, la prise du magasin
  passe au nœud (une fois par exécution) au lieu de la tâche, par amendement.
- **Le plan séquentiel du point d'application** devient le goulot quand des centaines de
  milliers de changements tombent dans le même pas. Moyen de le lever : `bench/ecs-structure`
  publie sa part ; si elle dépasse la moitié du temps d'application, un plan découpé par
  archétype source (indépendants entre eux) se conçoit par amendement.
- **L'explosion du nombre d'archétypes** (beaucoup de combinaisons d'étiquettes). Moyen :
  commutateurs et magasin par clé pour les états, avertissement au-delà de
  `ecs.archetype.warn_count`, `world.archetype.list` pour trouver le coupable.
- **Le niveau « textes » de la réflexion absent d'un jeu livré piloté par `link`** : un agent
  y verrait des schémas sans documentation. Le projet choisit (réglage de build) ; à accorder
  avec `commandes.md`.
- **Quatre designs écrits en même temps** : les points marqués `[à accorder avec …]` se
  règlent par l'agent qui conduit le chantier, avant la conformité.

### Attendu de `core.md`

1. `define_handle!` et `RawHandle` (déclarer `EntityRef`), et la règle de génération retirée
   au bout du compteur.
2. `FrameBuffer<T>` et `RetainedVec<T>` (tampons différés, files d'événements, listes du
   plan) ; `TaskScratch` (table de travail de la propagation, plages d'une requête) ;
   `CacheAligned` (curseurs de réservation) ; `BitSet` (ensembles de types d'un archétype,
   commutateurs) ; `FastMap` (index des identités) ; `ContentHash` (empreinte du monde) ;
   `NameId` (composant `Name`).
3. Dans `t3dd_math`, pour `WorldPosition`, `Vec3`, `Quat` : des constructeurs et des
   accesseurs publics (`from_array`, `to_array`, ou des champs), pour que la réflexion les
   décrive et que la scène les écrive sans connaître leur intérieur ; l'opération « position
   plus décalage local tourné » pour la propagation, en `f64`.
4. Dans `t3dd_module` : `ModuleDeclarations::components(&'static ComponentSet)` à l'étape
   `declare` ; `StartOutput` qui porte les systèmes à inscrire (`&'static SystemDecl`), les
   ressources à créer, des changements différés du monde ; `StopContext` qui permet de
   retirer ses systèmes, ses ressources et ses composants de rôle `runtime` ;
   `RunningModule::trim` qui atteint le monde (`World::trim`) au point de service.
5. Les étiquettes mémoire `ecs.storage`, `ecs.entities`, `ecs.deferred`, `ecs.log`,
   `ecs.index`, et le canal de journal `ecs`.
6. L'allocateur de comptage par thread (C-2 par tâche), déjà prévu.

### Ce que ce design fournit à `core.md`

Le monde que `StartOutput` et `StopContext` nomment ; le type `World` que la façade crée ;
les étapes `trim` du monde.

### Attendu de `commandes.md`

1. **`WorldAccess`** : le trait défini dans `t3dd_command`, avec une conversion vers `Any`
   (le monde y met `&World` et `&mut World`) ; les lectures en parallèle à la frontière sur
   `&World` (`Sync`), les écritures en série `[à accorder]`.
2. **Le rédacteur de schémas** lit `TypeDesc` et `FieldDesc` : noms, genres de valeur, bornes,
   longueurs, motifs, unités ; documentation au niveau « textes » seulement.
3. **Une seule source pour les noms** : lecture et écriture des arguments par la réflexion
   (voie (a) du §3.14, recommandée), ou `serde` à côté avec le test
   `reflect_names_match_serde` (voie (b)) `[à accorder]`.
4. **Le niveau « textes » dans un jeu livré** : si `link` est pris, le projet choisit d'avoir
   ou non la documentation des champs dans ses schémas ; le catalogue le dit `[à accorder]`.
5. Les classes d'effet de §9 (`control` pour le monde vivant), et `scene.*` en `edit` pour le
   document ; `ObjectRef` résolu par `World::find_stable` pour un identifiant stable, par
   `scene.md` pour un chemin.
6. Aucune commande de ce design n'est `alloc_free` sauf `system.enable`, `system.disable`,
   `component.enable`, `component.disable` sur une seule entité (résultat de taille fixe) ;
   les autres rendent des valeurs réfléchies ou des listes.

### Ce que ce design fournit à `commandes.md`

Les descripteurs statiques de la réflexion (§3.14) ; l'implémentation de `WorldAccess` ;
`World::fingerprint` pour `effect_matches_reach` ; les commandes de §9.

### Attendu de `ordonnanceur.md`

Lu dans son brouillon committé le 2026-11-17 (§3.7, §4, §13) ; ce design s'y aligne (forme B
du §3.9), et précise ce qu'il lui faut :

1. **Des systèmes en nœuds `'static`** (`FrameTask`) : « plan » rend le nombre de plages
   (zéro quand rien n'a changé), « run » traite une plage ; le **rang** de la plage est donné
   par le graphe, pas par le worker (clé d'ordre des changements différés, §3.8). Le contexte
   de tâche (`TaskContext`) prête `&WorldCells` du monde du graphe : la boucle des workers
   tient la possession partagée du monde depuis l'installation du graphe, pour qu'aucune
   tâche n'ait à la copier à chaque exécution `[à accorder]`.
2. **Le graphe d'une phase** construit à partir des `SystemDecl` (accès, contraintes
   d'ordre) ; `conflicts` est fourni par le monde ; à défaut de contrainte, l'ordre de
   déclaration (déterministe) ; les identifiants d'accès (`ResourceId` chez lui) sont les
   clés du monde (§3.4) ; les **rangs** des systèmes dans l'ordre topologique deviennent leurs
   versions (§3.6) `[à accorder]`.
3. L'erreur `task.access_conflict` avec les noms des deux systèmes, quand un emprunt est
   refusé (forme B) ; aucun nœud ne tourne pendant l'application des changements différés.
4. Des **plages stables** d'une frame à l'autre : une plage de blocs reste au même worker
   quand la population ne change pas, et les workers d'un même groupe de quatre cœurs
   performance prennent des plages voisines (L2 partagé) `[à accorder]`.
5. Si une **portée** sûre et sans allocation par tâche devient possible (bibliothèque
   mesurée), la forme A se rouvre (§3.9) ; rien ne l'exige en P1.
6. L'arène de tâche (`TaskScratch`) pour la table de travail de la propagation ; l'exécution
   des systèmes `exclusive` hors des étapes parallèles.
7. Proposé : un mode de test qui mélange l'ordre des systèmes non contraints, pour trouver
   les dépendances implicites (état de l'art, §8).

### Ce que ce design fournit à `ordonnanceur.md`

`SystemDecl` et ses accès ; `conflicts` ; les systèmes sous forme de nœuds (`FrameTask` :
« plan » rend zéro plage quand rien n'a changé) ; `WorldCells` et ses emprunts sans attente
(forme B), ou les vues découpées (forme A) si une portée existe ; la charge de
`bench/ecs-scaling` pour C-4.

### Attendu de `frame.md`

1. Les **phases** d'une frame (pas fixe de simulation, mise à jour variable, extraction) et
   leurs noms (`PhaseName`) ; où se placent les **points d'application** (après chaque étape,
   ou à des points choisis) `[à accorder]`.
2. La **base des versions** par frame et le nombre de versions qu'une frame consomme, pour
   fixer `ecs.log.retained_versions` en durée `[à accorder]`.
3. La place de la **propagation du placement** (après la simulation, avant l'extraction) et
   de l'**extraction** (en fin de pas sur l'étage de simulation, lecture seule) ; qui garde le
   placement précédent pour l'interpolation (proposition : l'extraction) `[à accorder]`.
4. La **ressource d'horloge** du pas (son type, le monde la range comme une ressource) : elle
   change à chaque pas et ne change pas en pause, ce qui rend les systèmes qui en dépendent
   réactifs sans rien de plus.
5. La **frontière de commandes** avec `&mut World` ; le chargement en masse sous budget à
   cette frontière ; l'allumage et l'extinction des modules au point de service.

### Ce que ce design fournit à `frame.md`

`World::apply_deferred` et son coût ; la propagation et ses lignes marquées ; les marques de
ligne lues par l'extraction ; la part du monde dans C-5 (§6.5).

### Attendu de `reglages.md`

1. Déclarer les réglages de §9 par son mécanisme ; `t3dd_settings` ne dépend pas de
   `t3dd_ecs` (graphe, §3.1) `[à accorder]`.
2. La **lecture sans coût** dans les systèmes : le monde copie les réglages d'un module dans
   une ressource de ce module à chaque changement (au point de service) ; la version de la
   ressource réveille les systèmes réactifs qui la lisent. `reglages.md` fournit l'événement
   de changement et la valeur typée `[à accorder]`.
3. Les bornes, unités et documentation des réglages viennent de `t3dd_reflect` (§3.14), sans
   seconde description.

### Ce que ce design fournit à `reglages.md`

La réflexion (bornes, unités, défauts, documentation) ; la forme « ressource » pour la
lecture dans les systèmes.

### Ce que ce design fournit à `scene.md`, et ce qu'il lui laisse

§3.15, ligne par ligne.

### Questions pour le mainteneur

Recommandation en premier ; pour chacune, ce que le choix change pour l'auteur d'un jeu.

1. **Écrire notre propre gestion des objets du jeu (l'ECS), plutôt que de prendre une
   bibliothèque existante.**
   (a) **recommandé** — l'écrire, en Rust sûr, si le banc confirme sa vitesse (§10) ;
   (b) partir de `hecs` et écrire autour ce qui lui manque ;
   (c) partir de `bevy_ecs`, avec une crate-frontière pour son accès concurrent.
   *Pour l'auteur d'un jeu :* avec (a), deux parties de son jeu qui touchent des données
   différentes tournent en même temps sur tous les cœurs ; deux parties qui se gêneraient
   sont mises l'une après l'autre avant même que le jeu tourne, et une partie qui toucherait
   une donnée qu'elle n'a pas annoncée est arrêtée sans rien abîmer ; le jeu se rejoue à
   l'identique, et ne recalcule rien de ce qui n'a pas changé. Avec (b), le moteur devrait
   réécrire autour de la bibliothèque presque tout ce qui fait gagner du temps (suivi des
   changements, ordre des modifications), en subissant ses choix. Avec (c), le moteur
   suivrait les changements d'un autre projet tous les quelques mois.
2. **Les positions du monde en double précision, partout, sans recentrage de l'origine.**
   (a) **recommandé** — oui ; (b) positions plus compactes, relatives à une origine qui se
   déplace avec la caméra.
   *Pour l'auteur d'un jeu :* avec (a), un monde aussi grand qu'il veut n'a ni tremblement
   des objets loin du centre, ni moment où toutes les positions sont réécrites, et une partie
   en réseau voit les mêmes coordonnées partout ; cela coûte un peu de mémoire par objet. Avec
   (b), un peu moins de mémoire, mais des recentrages à gérer.
3. **Garder, pour chaque objet, la trace de ce qui a changé, ligne par ligne, par défaut.**
   (a) **recommandé** — oui, si le banc montre que cela coûte moins de 10 % sur les écritures,
   et l'auteur peut la retirer pour un composant donné ; (b) seulement par paquets d'objets,
   l'auteur l'ajoutant là où il en a besoin.
   *Pour l'auteur d'un jeu :* avec (a), rien ne se recalcule pour rien, la sauvegarde et le
   réseau n'envoient que ce qui a bougé, sans qu'il ait à signaler quoi que ce soit ; cela
   coûte 4 octets par donnée suivie. Avec (b), le jeu est un peu plus léger, mais il doit
   penser à demander le suivi là où il compte.
4. **À ne poser que si le banc montre que le Rust sûr est plus lent de plus de 10 % sur une
   opération chaude, après optimisation** (DEC-086).
   (a) **recommandé** — accepter l'écart s'il reste sous 25 %, et le remesurer à chaque
   chantier ; (b) une petite crate-frontière, dédiée au seul rangement des données, avec du
   code `unsafe` vérifié et documenté ; (c) accepter l'écart quel qu'il soit.
   *Pour l'auteur d'un jeu :* l'écart se lit en images par seconde sur les scènes très
   peuplées ; (b) le réduit au prix d'un endroit du moteur où le compilateur ne vérifie plus
   tout.

### Ce qui n'a pas pu être vérifié

- **La vitesse** : aucune mesure n'est publiée ici ; l'essai a été compilé, testé, et son code
  machine lu, sans chronométrage. Tout chiffre de ce design est une proposition ou un seuil.
- **Flecs** n'a été lu que par sa page de publication (version 4.2.0) et par le registre
  (`flecs_ecs` 0.2.2) ; ses cases « non vérifié » du §10 le restent.
- **`bevy_ecs`** : la forme de son parallélisme a été lue dans son source (`par_iter.rs`,
  `executor/multi_threaded.rs`, `world/mod.rs`) ; le détail de l'ordre de ses files de
  commandes parallèles n'a pas été suivi ligne à ligne.
- **Le coût réel des emprunts de la forme B** sur la machine de référence : l'essai B l'a
  compilée et fait tourner, sans chronométrage ; le banc « emprunts » de `ordonnanceur.md` et
  `bench/ecs-scaling` le diront.
- **La taille d'un objet de jeu dans un jeu Unreal cuit** : la spec la marque `[à vérifier]` ;
  ce design ne s'en sert que comme ordre de grandeur (§6.1), et aucun choix n'en dépend.
- **L'adresse de départ des blocs** rendus par mimalloc (alignement sur la ligne de cache) n'a
  pas été relevée ; le design n'en dépend pas, parce que deux blocs sont deux allocations
  d'au moins plusieurs pages.

## 14. Découpage en lots

Avant le premier lot, l'agent qui conduit le chantier ajoute à `[workspace.dependencies]` du
`Cargo.toml` racine, section « ECS (P1) » : `syn` (3.0.10, options du §10), `quote`,
`proc-macro2`, et `atomic_refcell` (0.1.14) si le lot de `ordonnanceur.md` ne l'y a pas déjà
mise ; `Cargo.lock` se raccorde à la fusion (DEC-082).

| Lot | Contenu | Fichiers possédés | Dépend de | Critère de fin |
|-----|---------|-------------------|-----------|----------------|
| L1 réflexion | `TypeDesc`, `FieldDesc`, `Reflect`, visiteur, chemins, bornes, types fournis (std, socle, maths), niveau « textes » (feature) | `crates/t3dd_reflect/**` | lots L1 (base), L2 (maths), L4 (collections) de `core.md` fusionnés ; design validé | tests de §12 propres à la crate ; aucune dépendance tierce |
| L2 dérivation | `#[derive(Reflect)]`, attributs, empreinte de forme, diagnostics | `crates/t3dd_reflect_macros/**` | L1 | tests de compilation réussie et refusée ; un type de chaque genre |
| L3 monde : entités et stockage | `lib.rs` du monde (il déclare tous les modules de la crate, vides sauf les siens), table des entités, registre et gel, archétypes et arêtes, magasins par type en blocs, magasin par clé, commutateurs, `insert_reflected`, `read_reflected`, `trim` | `crates/t3dd_ecs/Cargo.toml`, `crates/t3dd_ecs/src/lib.rs`, `src/entity/**`, `src/registry/**`, `src/storage/**` | L1 ; lot L3 (mémoire) de `core.md` | tests de §12 (handles, blocs, échange, réserve) ; essai du §10 repris en tests |
| L4 changements | versions, marques par ligne, rebasage, systèmes réactifs, journal de structure, requêtes et leur correspondance incrémentale, parcours séquentiels et parallèles | `crates/t3dd_ecs/src/change/**`, `src/query/**` | L3 ; `t3dd_tasks` fusionnée (nœuds, contexte de tâche) | tests de rebasage, de marquage, de requêtes ; `bench/ecs-changement` écrit |
| L5 différé | `DeferredWriter`, tampons, ordre par clé, plan, application parallèle par magasin, `SpawnBatch`, ressources, événements | `crates/t3dd_ecs/src/deferred/**`, `src/resource/**`, `src/event/**` | L3 (L4 pour le journal) | test « même monde à 1 et à 8 workers » ; modèle naïf comparé sur une suite aléatoire ; C-2 sur les changements |
| L6 systèmes et macros | `SystemDecl`, accès, `conflicts`, `WorldCells` et les emprunts de la forme B, nœuds de graphe (`FrameTask`) des systèmes ; `#[derive(Component)]`, `#[derive(Resource)]`, `#[derive(Event)]`, `component_set!`, `#[system]` | `crates/t3dd_ecs/src/stage/**`, `crates/t3dd_ecs_macros/**` | L4, L5 ; L2 ; `t3dd_tasks` fusionnée | tests d'accès contrôlés (§12) ; un système de chaque forme |
| L7 placement | `Placement`, `GlobalPlacement`, `ChildOf`, `HierarchyLinks`, propagation par sous-arbres, `Name`, `StableIdentity` et son index, `Authority`, `ReplicationGroup` | `crates/t3dd_ecs/src/spatial/**`, `src/identity/**` | L6 | propagation comparée au calcul récursif ; exactitude à 2⁴² |
| L8 commandes et intégration | commandes de §9, `WorldAccess`, empreintes, déclaration des réglages, branchement dans `p1-simulation` (composants et systèmes témoins) | `crates/t3dd_ecs/src/commands/**`, `src/fingerprint/**`, `src/settings/**`, `examples/p1-simulation/src/world_demo/**` | L7 ; lots L1 et L2 de `commandes.md` ; `reglages.md` livré ; l'exemple créé par le design qui le porte | parité (C-8), couverture (C-9), C-2 sur `p1-simulation` |
| L9 bancs | `bench/ecs-scaling`, `bench/ecs-structure`, `bench/ecs-changement`, `bench/reflect`, `bench/macros-expansion` (fiches, commandes, résultats), par un agent de mesures | `bench/ecs-scaling/**`, `bench/ecs-structure/**`, `bench/ecs-changement/**`, `bench/reflect/**`, `bench/macros-expansion/**` | L8 | C-4 mesuré ; seuils de §12 publiés |

L1 et L3 peuvent partir l'un après l'autre seulement (L3 implémente `Reflect` pour
`EntityRef`) ; L2 part pendant la relecture de L1 (DEC-082) ; L4 et L5 partent en parallèle
après L3 ; L6 attend les deux. Aucun fichier n'appartient à deux lots : `lib.rs` de
`t3dd_ecs` est à L3, qui y déclare tous les modules de la crate et crée, pour ceux des lots
suivants, un `mod.rs` qui ne contient qu'un commentaire de module (comme le lot L0 de
`core.md` crée des `lib.rs` vides) ; chacun de ces fichiers appartient ensuite au lot qui
possède son dossier, et L3 n'y revient pas. Les lots L4 à L8 partent de `develop` après la
fusion de L3.

## 15. Amendements

Aucun.

## 16. Validation

> Réservé au mainteneur. Un agent ne remplit jamais ce bloc.

- Statut :
- Date :
- Décision et remarques :
