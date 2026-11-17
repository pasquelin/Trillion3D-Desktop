# Design — Le socle : mémoire, types de base, maths, modules et façade du moteur

| | |
|---|---|
| **Chantier** | P1 |
| **Statut** | BROUILLON |
| **Date** | 2026-11-17 (première passe ; les choix marqués `[à mesurer : banc préparatoire …]` attendent la seconde) |
| **Specs d'entrée** | `docs/specs/core.md` (chapeau), `docs/specs/core-memoire-conteneurs.md` ; pour ce que P0 lègue : `docs/specs/modules-et-build.md` ; à connaître : `core-taches-threads.md` (6.9, machine de référence), `core-modele-objet.md` (identités), `pilotage-et-automatisation.md` (journal, codes d'erreur) |
| **Crates concernées** | `t3dd_base`, `t3dd_math`, `t3dd_alloc`, `t3dd_engine` ; nouvelles, demandées ici (§3.1) : `t3dd_collections`, `t3dd_journal` (couche 0), `t3dd_module` (couche 1) |
| **Designs dont celui-ci dépend** | `docs/design/workspace.md` (P0, BROUILLON, livré et accepté : DEC-091). Les six autres designs de P1 dépendent de celui-ci (§3.9). |

Sources de ce design, lues le 2026-11-17 : les specs ci-dessus ; `docs/plan/P1-coeur.md` (y
compris « Reçu de P0 » et « Des modules que le projet choisit », DEC-101) ;
`docs/design/workspace.md` et `docs/rapports/RAPPORT-P0.md` ; les décisions DEC-091 à
DEC-101 ; le source des candidates (registre de Cargo, versions citées en §10) ; le source
de la bibliothèque de maths de Trillion3D (`packages/math/rust` du dépôt du moteur web,
commit `4daee7ff4c`, lecture seule) ; des recherches sur le web citées là où elles servent.
Rien ici ne vient du source d'Unreal : les constats sur Unreal sont ceux des specs.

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
  designs de P1 (§3.9).

Non-objectifs, et où ils sont traités :

| Ce que ce design ne fait pas | Où |
|------------------------------|-----|
| Topologie du processeur, placement des threads, workers, vol de travail, files de tâches | `ordonnanceur.md` (`t3dd_topology`, `t3dd_tasks`) |
| Stockage des composants, entités, détection de changement | `ecs.md` ; ce design fournit les handles et les pools |
| Boucle de frame, pas fixe, anneau des frames en vol | `frame.md` ; ce design fournit les tampons de frame et les types de temps |
| Registre de commandes, schémas, terminal, MCP, UTCP ; forme des codes d'erreur sur le fil | `commandes.md` ; ce design fournit `ErrorCode` et déclare ses commandes |
| Registre de réglages, portées, profils | `reglages.md` ; ce design déclare ses réglages |
| Format du document de scène, identités dans une scène | `scene.md` ; ce design fournit `StableId` et `ContentHash` |
| Taille d'un jeu livré avec et sans chaque module, publiée | P7, `application-native.md` (`bench/build-application`) ; P1 en fait la preuve sur l'exemple (§12) |
| Rechargement à chaud d'un module | P7, `code-de-jeu.md` (EX-8 et EX-9 de `modules-et-build`) ; le cycle de vie posé ici (§3.7) est celui qu'il reprendra |
| Allocateurs de mémoire GPU | P2, `gpu.md` |

**En quoi ce système fait mieux qu'Unreal.** Le socle ne touche pas à l'image : C-11 est
sans objet. Il touche au temps de frame (C-10) par trois voies : aucune allocation du tas
global dans une frame, des maths choisies boucle par boucle par la mesure, et un moteur
qui n'embarque ni ne démarre ce que le projet n'a pas choisi. Leur effet sur C-10 se lira
sur les bancs `cmp-*` à partir de P3 ; en P1 il se montre par les critères ci-dessous.

| Ce que le système fait mieux | Par rapport à quel constat de spec | Mesure qui le montrera |
|------------------------------|-------------------------------------|------------------------|
| Une durée de vie de frame a son allocateur **partout**, exprimée par le type ; aucune allocation du tas global sur le chemin d'une frame, dans tout le moteur et pas seulement dans le rendu | `MEM-F1` : allocateur général par défaut, allocateurs de frame concentrés dans le rendu | C-2, test bloquant (`bench/alloc-frame`), seuil 0 |
| Les compteurs mémoire par étiquette existent **dans le build livré**, sans aucune opération ajoutée sur une allocation du chemin chaud | `MEM-F5` : suivi par étiquette absent des versions finales, quatre points de synchronisation par allocation en développement | test « coût nul » : nombre d'opérations sur les compteurs pendant une frame chaude = 0 ; `bench/alloc-frame` publie le temps de frame avec et sans les compteurs (écart attendu : dans le bruit) |
| Le **vidage des caches** (la capacité que le moteur garde) se pilote et se lit par commande, et **réagit à la pression mémoire du système** ; la quantité rendue se lit. Ce n'est pas un retour plus précoce des blocs libres : chez Unreal aussi, un bloc entièrement libre et une grande allocation repartent au système tout de suite ; ce qui y manque, c'est le pilotage du vidage des caches et la réaction à la pression | `MEM-F14`, CL-1 : vidage des caches seulement en fin de purge du ramasse-miettes et aux changements de niveau ; pression lue mais jamais exploitée sur Mac ; aucune commande ne déclenche le vidage | test : `memory.trim` puis `memory.status` montre la capacité rendue par chaque cible ; pression simulée par commande → les caches inscrits sont vidés |
| Une grande donnée de frame ne coûte aucun appel au système, frame après frame | `MEM-F11`, CL-14 : couple d'appels système sans cache au-delà de 128 Kio | `bench/alloc-frame` : nombre d'allocations du tas global par frame en régime établi = 0, y compris pour des tampons de plusieurs Mio ; banc `prep-memoire` A3 |
| Un module non choisi n'est ni compilé ni lié ; l'ordre de démarrage vient du graphe des modules présents, les modules indépendants démarrent en parallèle, l'arrêt est l'inverse exact | `BLD-F10`, CL-10, CL-11 : listes de chargement écrites à la main, phases à gros grain, ordre de table de hachage dans une phase, démarrage séquentiel | contrôle `cargo xtask module-presence` sur `p1-simulation` ; test d'ordre de démarrage ; temps de démarrage des modules publié (§12) |

## 2. Exigences reprises des specs

### `core-memoire-conteneurs.md`

| Exigence | Prise en compte |
|----------|-----------------|
| `EX-1` aucune allocation sur le chemin chaud ; durée de vie exprimée par le type ou l'API | §6.1 : quatre durées de vie, quatre types ; C-2 (§12) |
| `EX-2` l'appelant déclare la durée de vie et le thread propriétaire | §6.1 : `FrameScratch` (étape de frame, worker qui l'exécute), `FrameBuffer<T>` (frame en vol), `Pool<T>` (objet), tas (durable, chargement seulement) |
| `EX-3` libération depuis un autre thread correcte, sans verrou global | allocateur global mimalloc (listes libres par page, libération distante sans verrou global) ; vérifié par `prep-memoire` A2 `[à mesurer : banc préparatoire prep-memoire]` ; les arènas ne se libèrent jamais objet par objet |
| `EX-4` grandes allocations sans verrou partagé avec les petites | mimalloc ne prend pas de verrou global pour les grandes allocations (segments et arènas par thread) ; mesuré par A2 et A3 |
| `EX-5` page réelle de 16 Kio, sans perte | §6.3 : tailles de blocs d'arène et de pool en multiples de la page lue au démarrage ; vérifié sur la machine (`hw.pagesize` = 16 384, relu le 2026-11-17) |
| `EX-6` rétrécissement explicite uniquement | §6.2 : `FrameBuffer<T>` et `RetainedVec<T>` n'offrent **aucune** opération qui libère, sauf `release_capacity`, appelée par le retour au système (§6.4) |
| `EX-7` suivi par étiquette en version finale, coût borné et mesuré | §6.5 : compteurs tenus par nos conteneurs, mis à jour sur les seuls événements de bloc (froids) ; coût sur le chemin chaud : nul, prouvé par test |
| `EX-8` statistiques lisibles par commande | §9 : `memory.status`, `memory.tags`, `memory.arenas`, `memory.pools`, `memory.allocator` |
| `EX-9` pression mémoire consommable par les caches | §6.4 : `PressureWatcher`, événement `memory.pressure_changed`, caches inscrits par `register_trim_target` |
| `EX-10` noms internés comparés par identifiant, sans verrou en lecture | §3.4 : `NameId` (32 bits) ; lecture du texte sans verrou (stockage en ajout seul) ; internement hors frame |
| `EX-11` conteneurs contigus, au plus un accès hors tableau par recherche | `FastMap` : table à adressage ouvert (hashbrown), éléments dans la table ; `Pool<T>` : un tableau |
| `EX-12` commit et decommit exposés sur la réservation d'adresses | **pas en P1** : aucune de nos structures ne réserve d'espace d'adressage ; l'allocateur global le fait pour nous. Le premier besoin (tas d'assets, P4) demandera une crate-frontière dans `io-et-streaming.md` (§13). Le compteur « résident » est documenté : §6.4 |
| `EX-13` grandes allocations de frame sans appel système chacune | §6.2 : arène de worker gardée à sa taille de régime ; tampons de frame à capacité gardée ; A3 mesure l'allocateur global |
| `EX-14` messages entre threads sans nœud par message | `BoundedQueue<T>` (`t3dd_collections`, sur `crossbeam-queue` `ArrayQueue`) : tableau circulaire fixé à la création ; le journal s'en sert |
| `EX-15` conteneur de recherche par défaut contigu, contrat d'indices documenté | `FastMap` : indices non stables ; `Pool<T>` : handles stables. Les deux contrats sont écrits dans leur rustdoc (§4) |
| `EX-16` réservation d'adresses documentée, échec défini | nous ne réservons rien ; ce que mimalloc 3 réserve se mesure (`prep-memoire` A6) et se lit par `memory.allocator` ; un échec d'allocation est fatal par défaut (comme `std`), la variante faillible est `try_reserve` |

| Question | Réponse |
|----------|---------|
| `Q-1` une stratégie d'allocateur général, ou plusieurs ? | Un allocateur général (mimalloc), et la durée de vie choisit l'allocateur **par le type** (§6.1), pas par une option de build. |
| `Q-2` durée de vie du cache par thread, qui possède ceux d'un worker ? | Les caches par thread sont ceux de mimalloc, liés au thread, rendus à sa fin. Les arènas de frame appartiennent à l'ordonnanceur, une par worker (§3.9, contrat avec `ordonnanceur.md`). |
| `Q-3` suivi par étiquette en finale : granularité, coût ? | Par étiquette déclarée par un module, au grain du bloc (arène, pool, tampon), pas de l'objet ; coût nul sur le chemin chaud (§6.5). |
| `Q-4` indépendance des conteneurs vis-à-vis de l'allocateur global ? | Les conteneurs durables utilisent l'allocateur global ; ceux de frame, une arène. Les collections de `t3dd_collections` acceptent une arène (`allocator-api2`, déjà pris par hashbrown et bumpalo). |
| `Q-5` format des noms internés, casse ? | `NameId` sur 32 bits ; une seule table, **sensible à la casse** ; aucun double exemplaire. Là où une insensibilité à la casse sert (saisie au terminal), la surface normalise avant d'interner (`commandes.md`). |
| `Q-6` decommit « réutilisable » ou ferme sur Apple ? | Décidé par la mesure de ce que rend mimalloc 3 dans son délai de purge, en empreinte et en résident `[à mesurer : banc préparatoire prep-memoire, A5]`. |
| `Q-7` plafond des index de conteneurs ? | `u32` pour un handle (4 milliards d'emplacements par pool) ; `usize` partout ailleurs, conversions vérifiées (`try_from`). |
| `Q-8` durée de vie des données de frame partagées entre threads ? | Ni marque LIFO à la main, ni comptage de références : **l'emprunt**. Une donnée de `FrameScratch` est une référence dont la durée de vie est celle de l'étape de frame ; le compilateur refuse qu'elle lui survive et refuse la remise à zéro tant qu'elle existe (§6.1). Ce qui traverse les étages de la frame en vol vit dans un `FrameBuffer<T>` porté par l'emplacement de la frame. |
| `Q-9` indices stables ou contiguïté pour la table par défaut ? | La contiguïté (`FastMap`) ; quand il faut des indices stables, `Pool<T>`. |
| `Q-10` exploiter la pression mémoire du système ? | Oui (§6.4). |

### `modules-et-build.md` (ce que P0 lègue, « Reçu de P0 »)

| Exigence | Prise en compte |
|----------|-----------------|
| `EX-1` petites crates acycliques vérifiées | déjà tenue par P0 (`crate-graph`) ; ce design ajoute la règle « aucune crate du socle ne dépend d'un module » (§3.6) |
| `EX-2` dépendances publiques et privées distinguées | §3.6 : `public-deps` déclarées dans `[package.metadata.t3dd]`, contrôlées par `crate-graph` ; l'option `public = true` de Cargo n'est pas stable (objectif du projet Rust pour 2026 : https://rust-lang.github.io/rust-project-goals/2026/pub-priv.html, lu le 2026-11-17) : on y passera quand elle le sera |
| `EX-3` hôte, phase, plateformes déclarés par données | §3.6 : `[package.metadata.t3dd.module]` de chaque crate de module : `hosts`, `platforms`, `requires`, `active-by-default`, `initial-state`. Pas de « phase » : l'ordre vient du graphe (EX-4) |
| `EX-4` ordre de démarrage tiré du graphe ; arrêt inverse | §3.7 : tri topologique des modules **présents**, départage par nom, niveaux démarrés en parallèle, arrêt dans l'ordre inverse exact des fins de démarrage |
| `EX-5` liaison dynamique en dev | renvoi : rapport de P1 (mesure avec du vrai code, « Reçu de P0 ») et P7 |
| `EX-6` modifier un module feuille ne recompile que lui | un module est une feuille pour le moteur : la façade n'en dépend pas (§3.6) ; seul le jeu qui le choisit se relie |
| `EX-7` pas de génération de code séparée et bloquante | la liste des modules d'un jeu est un fichier généré **et versionné** par `cargo xtask modules`, jamais par un script de build (§3.6) |
| `EX-8` itération à chaud | renvoi P7 |
| `EX-9` un rappel de cycle de vie identique dans tous les scénarios | §3.7 : trois étapes, `declare`, `start`, `stop`, les mêmes au démarrage, à l'allumage par commande, et (P7) au rechargement |
| `EX-10` froid, incrémental, socle, sans changement : mesurés, seuils fixés | §12 : seuils proposés, première mesure « socle » au rapport de P1 |
| `EX-11` cache partageable | renvoi : rapport de P1 (« Reçu de P0 ») |
| `EX-12` définitions déclaratives, analysables sans exécuter de code | §3.6 : tout ce que `xtask` lit vient de `cargo metadata` |

| Question | Réponse |
|----------|---------|
| `Q-1` granularité d'un module | Un module = une fonctionnalité qu'un projet peut ne pas prendre (DEC-101) ; une crate de module peut en avoir d'autres derrière elle (ses crates internes ne sont pas des modules). |
| `Q-2` propagation d'un changement du socle | `t3dd_base` sans dépendance du moteur, API stable, sans générique lourd ; mesure « socle » publiée (§12). |
| `Q-4` module ajouté ou retiré sans recompiler le moteur | Le moteur ne se recompile pas : seul le jeu se relie (§3.6). |
| `Q-5` ordre relatif des modules sans phases | Par `requires` (données) ; jamais par un nombre de priorité. |
| `Q-7` budget de démarrage dû aux modules | Proposé : 20 ms pour `p1-simulation`, toutes étapes `declare` et `start` comprises, hors chargement de la scène `[à mesurer : banc annoncé, §12]`. |
| `Q-8` binaire modulaire pour l'éditeur ? | Un seul modèle de liaison, statique (workspace.md). L'éditeur d'un projet se construit avec les modules du projet (P3b). |

### Le chapeau `core.md`

« La limite entre mémoire de frame, mémoire de pool et mémoire durable » : §6.1.

## 3. Architecture

### 3.1 Les crates du socle

```text
couche 0  t3dd_base         handles, identifiants, temps, erreurs        (std seul)
          t3dd_math         maths communes                                (glam, wide)
          t3dd_alloc        allocateur global, arènas, tampons, pools,    (base ; mimalloc, bumpalo,
                            étiquettes, pression, retour au système        memory-stats, sysctl sur macOS)
          t3dd_collections  tables, noms internés, files bornées,        (base, alloc ; hashbrown,
                            petits conteneurs, empreinte de contenu        crossbeam-queue, boxcar, arrayvec)
          t3dd_journal      journal sans allocation, lu par commande      (base, collections)
          t3dd_profiling    livré en P0
          t3dd_topology     ordonnanceur.md
couche 1  t3dd_module       descripteurs et cycle de vie des modules      (tasks, ecs, frame, command, settings)
          …                 tasks, ecs, reflect, frame, command, settings, scene : leurs designs
couche 5  t3dd_engine       façade : socle + modules que le jeu lui passe (socle seul)
```

Trois crates s'ajoutent au découpage provisoire (DEC-015), chacune pour une raison
chiffrable :

| Crate demandée | Couche | Pourquoi une crate à part |
|----------------|:---:|---------------------------|
| `t3dd_collections` | 0 | le brief demande de placer « hachage, adressage par contenu, noms internés, conteneurs propres au moteur » (§3.8) ; ils ont des dépendances (hashbrown, crossbeam-queue) que `t3dd_base` ne doit pas porter : `t3dd_base` reste sans dépendance tierce, donc sa recompilation, qui touche tout le moteur (mesure « socle », `BLD-F1`), reste la plus courte possible |
| `t3dd_journal` | 0 | le journal dépend de `t3dd_collections` (file bornée) ; le mettre dans `t3dd_base` créerait un cycle. Une crate à part permet aussi un lot à part (§14) |
| `t3dd_module` | 1 | les modules sont aux couches 2 à 4 et ne peuvent pas dépendre de la façade (couche 5) ; le contrat qu'ils implémentent doit vivre plus bas, là où il peut nommer le monde, l'ordonnanceur, les commandes et les réglages qu'un module reçoit au démarrage |

Graphe dans la couche 0, sans cycle : `t3dd_base` ← `t3dd_alloc` ← `t3dd_collections` ←
`t3dd_journal` ; `t3dd_math` ne dépend de rien du moteur. Aucune de ces crates n'a de
script de build (DEC-094) ; leurs dépendances tierces en ont (`libmimalloc-sys`, `blake3`,
`slotmap` : §10).

### 3.2 Module au choix ou socle (DEC-101)

**Le socle est toujours présent ; tout le reste est un module.** Le socle est ce dont tout
dépend et sans quoi aucun projet ne tourne, même un serveur sans fenêtre :

| Partie du socle | Crates | Pourquoi elle ne peut pas être un module |
|-----------------|--------|------------------------------------------|
| types de base, mémoire, maths, collections, journal, profilage, topologie | toute la couche 0 | chaque crate du moteur en dépend |
| tâches, ECS, réflexion, frame, commandes, réglages, document de scène | `t3dd_tasks`, `t3dd_ecs`, `t3dd_ecs_macros`, `t3dd_reflect`, `t3dd_reflect_macros`, `t3dd_frame`, `t3dd_command`, `t3dd_command_macros`, `t3dd_settings`, `t3dd_scene` | un projet sans eux n'a ni monde, ni boucle, ni pilotage (règles n°3 et n°4) |
| le contrat des modules et la façade | `t3dd_module`, `t3dd_engine` | ce sont eux qui assemblent les modules |

**Tout ce qui est au-dessus de la couche 1 est un module**, y compris la fenêtre et le GPU :
un serveur de jeu sans rendu ne les prend pas. Les outils (`t3dd_cook`, `t3dd_import`,
`t3dd_bundle`, `t3dd_export_web`, l'éditeur et ses outils) ne sont pas des modules d'un jeu :
ils déclarent l'hôte « outil » ou « éditeur » et n'entrent jamais dans un jeu livré. Les
surfaces `t3dd_cli`, `t3dd_mcp`, `t3dd_utcp` : **proposition** de ce design, à trancher par
`commandes.md` — le registre est du socle ; les surfaces sont des modules, actifs par
défaut dans les hôtes de développement, au choix du projet dans un jeu livré.

Le jeu de modules actifs par défaut d'un nouveau projet n'est **écrit nulle part à la main**
: c'est l'ensemble des crates de module dont les métadonnées portent
`active-by-default = true` pour l'hôte « jeu ». Chaque design dit si son module l'est, et
pourquoi (gabarit, §3). Proposition de départ, que chaque design confirme ou corrige :

| Actifs par défaut (un jeu 3D de bureau) | Pas actifs par défaut |
|-----------------------------------------|-----------------------|
| fenêtre, entrées, GPU et le backend de la plateforme, shaders, graphe de rendu, présentation, renderer, matériaux, éclairage, upscaling, niveaux de rendu, ombres, ciel, image finale, assets, I/O, streaming, physique, animation, audio, interface des jeux, code de jeu | lumière indirecte, géométrie virtualisée, ombres virtuelles, texturing virtuel, réseau et réplication, hôte WebAssembly, monde partitionné |

### 3.3 `t3dd_base` : handles, identifiants, temps, erreurs

- **Handle générationnel.** `RawHandle { index: u32, generation: NonZeroU32 }`, 8 octets,
  `Option<RawHandle>` aussi (niche). Un emplacement dont la génération atteindrait
  `u32::MAX` est **retiré** au lieu de reboucler : aucune référence périmée ne peut redevenir
  valide (pas d'ABA), au prix d'un emplacement perdu tous les 4 milliards de réutilisations.
  Les handles typés se déclarent par une macro déclarative, `define_handle!`, qui produit un
  type concret par usage (`EntityRef` dans `ecs.md`, par exemple) : aucune API publique
  générique sur le type pointé (D14).
- **Identifiant stable.** `StableId(u128)` : 64 bits tirés de l'entropie du système au
  démarrage du processus (`getrandom`), puis 64 bits de compteur. Unique sans coordination
  entre machines (probabilité de collision entre deux sessions : 2⁻⁶⁴), jamais réutilisé,
  ordonné dans une session. Ce qui l'emploie, et comment il survit à un enregistrement, à un
  renommage, à une fusion : `scene.md` (EX-28 et EX-29 de `core-modele-objet`).
- **Temps.** Tout temps est un entier de nanosecondes : `Nanos(u64)` (instant depuis le
  démarrage du moteur), `NanoDuration(u64)`, `FrameIndex(u64)`, `TickIndex(u64)`. Aucun
  temps n'est accumulé en flottant : un rejeu à pas fixe reste exact (EX-11 de
  `core-boucle-de-frame`). L'horloge monotone, `MonotonicClock::now()`, lit
  `std::time::Instant` `[à mesurer : banc préparatoire prep-memoire, partie D]`. Ce que ces
  types signifient dans une frame (pas fixe, interpolation, pause) : `frame.md`.
- **Erreurs.** `ErrorCode` : un identifiant stable, texte pointé en minuscules
  (`alloc.pool_full`), déclaré par une macro qui l'inscrit dans le catalogue du module à
  l'étape `declare` (§3.7) ; un doublon est refusé au démarrage et par un test. `EngineError
  { code, message, hint }` porte un message qui dit quoi corriger (PIL-6). Les fonctions
  chaudes rendent de petites énumérations sans allocation, converties en `EngineError` à la
  frontière d'une commande. La forme sur le fil (JSON, numéro de séquence) : `commandes.md`.

### 3.4 `t3dd_collections` : tables, noms, files, petits conteneurs

- **`FastMap<K, V>`, `FastSet<K>`** : hashbrown 0.17, hachage `foldhash` par défaut
  `[à mesurer : banc préparatoire prep-memoire, partie F]` ; acceptent une arène.
- **Noms internés.** `NameId(u32)`. Le texte d'un nom se lit **sans verrou** : un tableau en
  ajout seul (`boxcar`, sans `unsafe` de notre côté), dans une table de processus. L'internement
  (texte → identifiant) passe par une table fragmentée sous verrou lecteur-écrivain : il ne
  se fait qu'au chargement et au traitement d'une commande, jamais dans une frame (un test
  de C-2 le prouve : aucun internement dans la fenêtre). Un nom ne se libère jamais (INV-6
  de la spec) ; longueur bornée par réglage. Comparaison : égalité d'entiers.
- **`BoundedQueue<T>`** : file multi-producteurs bornée, sans nœud par message
  (`crossbeam-queue` `ArrayQueue`), capacité fixée à la création (EX-14).
- **Petits conteneurs** : `InlineVec<T, N>` (capacité fixe, jamais d'allocation,
  `arrayvec`) ; `BitSet` (mots de 64 bits, écrit chez nous en Rust sûr).
- **Empreinte de contenu.** `ContentHash([u8; 32])`, BLAKE3. La dépendance n'entre qu'avec
  son premier utilisateur (`scene.md` ou `assets.md`), contrôlée ici (§10).

### 3.5 `t3dd_journal` : un journal sans allocation, lu par commande

État de l'art retenu : le formatage différé, côté lecteur (`defmt` pour Rust embarqué :
https://defmt.ferrous-systems.com/print ; Quill en C++ :
https://quillcpp.readthedocs.io/en/latest/index.html ; lus le 2026-11-17). Le thread qui
écrit ne formate rien.

- Un **site** de journal est statique : niveau, canal, texte de format, fichier, ligne ;
  la macro `journal!` le crée une fois par endroit du code.
- Un **enregistrement** fait 128 octets, une ligne de cache de la machine de référence :
  instant (`Nanos`), site (référence statique), thread, puis les arguments encodés en
  binaire (entiers, flottants, booléens, handles, `NameId`, textes statiques ; un texte
  dynamique est copié jusqu'à la place restante et marqué tronqué).
- L'écriture pousse l'enregistrement dans une `BoundedQueue` : aucune allocation, aucun
  verrou. Pleine, la file **écrase le plus ancien** et compte ce qui est perdu, par niveau ;
  elle ne bloque jamais.
- Un **service** (tâche hors du graphe de frame, `ordonnanceur.md`) vide la file dans un
  historique borné et, si le réglage le demande, dans un fichier. Le formatage se fait à la
  lecture : `journal.read` (§9).
- Les canaux se déclarent par module à l'étape `declare`, avec leur niveau par défaut
  (réglage).
- Le journal des bibliothèques tierces (`log`) s'y raccorde quand une dépendance l'émet
  (P2 : fenêtrage) ; ce raccord est un chemin froid.

### 3.6 Les modules d'un projet : déclaration et assemblage

**Le point dur : la façade ne dépend d'aucun module.** Mécanisme retenu : **c'est le jeu qui
dépend des modules qu'il choisit, et qui les passe à la façade.**

1. **Ce qu'est un module, par des données (EX-3, EX-12).** Une crate de module porte, dans
   son manifeste :

   ```toml
   [package.metadata.t3dd]
   chantier = "P3c"
   couche = 3
   design = "docs/design/ciel-et-atmosphere.md"
   kind = "module"                     # "socle" pour le socle
   public-deps = ["t3dd_math"]         # EX-2, contrôlé par crate-graph

   [package.metadata.t3dd.module]
   name = "sky"                        # nom stable, celui des commandes et des scènes
   hosts = ["game", "editor"]          # où il peut exister
   platforms = ["macos", "linux", "windows"]
   requires = ["renderer"]             # modules dont il a besoin : sous-ensemble de ses dépendances Cargo
   active-by-default = true            # dans un nouveau projet (DEC-101)
   initial-state = "on"                # pris : allumé ou éteint au démarrage
   provides = ["SkyAtmosphere"]        # ce qu'une scène peut nommer de lui (§3.10)
   ```

2. **Ce que choisit un projet, par des données.** Le manifeste du jeu : ses
   dépendances Cargo vers les crates de module **sont** le choix, sans seconde liste.
   Ajouter ou retirer un module se fait par commande (`project.modules.add`,
   `project.modules.remove`), qui édite le manifeste et régénère la liste.
3. **La liste que la façade reçoit.** `cargo xtask modules generate` lit `cargo metadata`
   du jeu, trouve les crates `kind = "module"` de son graphe, les ordonne (§3.7) et écrit un
   fichier Rust **versionné** dans le jeu (`src/engine_modules.rs`) qui ne fait que nommer
   leurs descripteurs. `cargo xtask modules check` refuse un fichier qui ne correspond plus
   au manifeste. Aucun script de build (DEC-094), aucune inscription avant `main`.
4. **La façade** prend cette liste : `Engine::builder(host).modules(engine_modules::ALL)`. Elle
   ne dépend que du socle. Un module que le jeu ne nomme pas n'est dans aucun graphe de
   compilation du jeu : il n'est ni compilé, ni lié, ni chargé.
5. **Le nouveau projet.** `project.create` écrit un manifeste dont les dépendances sont les
   modules `active-by-default` pour son hôte et sa plateforme ; l'auteur retire.

Contrôles ajoutés à `cargo xtask crate-graph` (amendement de `docs/design/workspace.md`,
lot d'outillage de P1, §14) :

| Contrôle | Refuse |
|----------|--------|
| socle → module | une crate `kind = "socle"` qui dépend d'une crate `kind = "module"` (la façade comprise) |
| `requires` | un module dont `requires` n'est pas inclus dans ses dépendances Cargo, ou qui nomme un module inconnu |
| `public-deps` | une dépendance publique déclarée qui n'est pas une dépendance (EX-2) |
| script de build | une de nos crates qui a un script de build sans clé `build-script = "<design>#<section>"` qui le justifie (DEC-094, « Reçu de P0 ») |
| hôtes | un module d'hôte « outil » ou « éditeur » dans le graphe d'un jeu |

Alternatives pesées : §11 (une feature Cargo par module sur la façade, l'inscription au
moment de l'édition de liens, les bibliothèques dynamiques, tout compiler et éteindre).

### 3.7 Démarrage, allumage, arrêt (EX-4, EX-9)

Un module a **trois étapes**, les mêmes dans tous les scénarios :

| Étape | Ce qu'elle fait | Coût éteint |
|-------|-----------------|-------------|
| `declare` | inscrit, par données, ses commandes, ses réglages, ses étiquettes mémoire, ses canaux de journal, ses codes d'erreur, ses types de composants (réflexion). Aucun effet de bord, aucune ressource | ce qui est déclaré existe et se lit, même éteint |
| `start` | prend ses ressources : systèmes inscrits à l'ordonnanceur, mémoire, et (P2) ressources GPU | — |
| `stop` | rend tout ce que `start` a pris | après `stop`, ses étiquettes mémoire valent zéro et il n'a aucun système ordonnancé (test, §12) |

**L'ordre.** Le socle démarre dans l'ordre de ses couches, fixé par le graphe des crates.
Puis les modules présents : tri topologique sur `requires`, deux modules de même rang
départagés par leur nom (ordre total, déterministe, jamais celui d'une table de hachage).
Les modules d'un même rang démarrent **en parallèle** sur l'ordonnanceur. L'arrêt suit
l'ordre **inverse exact des fins de démarrage**, de sorte qu'un module peut se servir de
ceux dont il dépend jusqu'à son propre arrêt. Un module dont le démarrage échoue fait
arrêter, dans l'ordre inverse, ceux qui ont déjà démarré, et l'erreur nomme le module et
son code.

**Allumer et éteindre pendant le jeu.** `module.enable` lance `start` du module et de ceux
qu'il requiert et qui sont éteints ; `module.disable` refuse si un module allumé le requiert
(la réponse les nomme) ou, avec `cascade`, éteint aussi ceux-là, dans l'ordre inverse. Les
deux s'appliquent à une frontière de frame (`frame.md`). Ce que « sans redémarrer » permet
ou non pour un module donné : son design le dit (brief, DEC-101).

### 3.8 Le socle commun : chaque besoin a une place

| Besoin commun | Crate | Ce qui est établi ici |
|---------------|-------|------------------------|
| Maths : vecteurs, matrices, quaternions, positions du monde en `f64`, volumes englobants, rayons, courbes de couleur, suites à graine ; lots SIMD | `t3dd_math` | §3.11 ; dessous par la mesure |
| Handles générationnels, identifiants stables, temps, erreurs | `t3dd_base` | §3.3 |
| Journal | `t3dd_journal` | §3.5 (amende la ligne du brief qui le mettait dans `t3dd_base`) |
| Allocateur global, arènas de frame, tampons de frame, pools, étiquettes mémoire, pression, retour au système, allocateur de comptage | `t3dd_alloc` | §6 |
| Hachage des tables, empreinte de contenu, noms internés, files bornées, petits conteneurs, ensembles de bits | `t3dd_collections` | §3.4 — la ligne « à placer par `core.md` » du brief |
| Alignement sur la ligne de cache (128 octets ici) | `t3dd_alloc` (`CacheAligned<T>`) | §6.3 |
| Lecture d'une clé du système (taille de page, pression ; niveaux de cœurs pour la topologie) | `t3dd_alloc` pour la page et la pression ; `t3dd_topology` pour les cœurs | une seule dépendance pour les deux (`sysctl`, §10), ou la crate-frontière de `ordonnanceur.md` si elle existe (§13) |
| Descripteurs et cycle de vie des modules | `t3dd_module` | §3.6, §3.7 |
| Zones et compteurs de profilage | `t3dd_profiling` | livré en P0 |
| Topologie du processeur, placement des threads | `t3dd_topology` | `ordonnanceur.md` |

Un besoin commun qui apparaît plus tard s'ajoute à cette table par un amendement de ce
design ; il ne naît pas dans une crate de rendu ou de jeu.

### 3.9 Ce que ce design fournit aux six autres designs de P1, et ce qu'il leur laisse

| Design | Reçoit d'ici | Lui reste |
|--------|--------------|-----------|
| `ordonnanceur.md` | `CacheAligned<T>` ; `FrameScratch` (une arène par worker, prêtée à chaque tâche par son contexte d'exécution : **contrat**, §6.1) ; `BoundedQueue<T>` ; le contrat des **tâches de service** hors du graphe de frame (journal, pression, retour au système) ; les étapes `start` en parallèle (§3.7) ; la sonde d'allocation par tâche du mode diagnostic de C-2 (§12) | workers, vol de travail, classes de qualité de service, cœurs efficacité, crate-frontière éventuelle des appels au système |
| `ecs.md` | `RawHandle`, `define_handle!`, `Pool<T>` et sa règle de génération ; `FrameScratch` pour les données d'un système ; `FastMap` ; `WorldPosition` (f64) et les maths ; l'étiquette mémoire par module | disposition des entités, format de l'identifiant d'entité pour la réplication (D12), détection de changement ; un module éteint n'a aucun système (DEC-101) |
| `frame.md` | `Nanos`, `NanoDuration`, `FrameIndex`, `TickIndex`, `MonotonicClock` ; `FrameBuffer<T>` pour ce qui traverse les étages ; le **point de service** à la frontière de frame où passent `memory.trim` et l'allumage d'un module | anneau des frames en vol (profondeur réglable), pas fixe, interpolation, pause |
| `commandes.md` | `ErrorCode` et `EngineError` ; `journal.read` et les événements de ce design (§9) ; l'étape `declare` qui inscrit les commandes d'un module ; l'état d'un module (absent, éteint, allumé) | forme de la déclaration, transports, schémas, codes d'erreur sur le fil ; « module absent » et « module éteint » comme réponses (DEC-101) ; le classement des surfaces en modules (§3.2) |
| `reglages.md` | la table des réglages de ce design (§9) ; l'étape `declare` qui inscrit les réglages d'un module | registre, portées, profils ; un réglage d'un module absent n'existe pas, celui d'un module éteint se lit et dit qu'il est éteint |
| `scene.md` | `StableId`, `ContentHash`, `NameId` ; le **catalogue des modules** (§3.10) pour nommer un module manquant | format, versions, migration ; ce qui est gardé tel quel d'un composant dont le module est absent (rien n'est perdu en silence) |

Conventions communes que ces designs suivent sans les redéfinir : temps en entiers de
nanosecondes ; alignement des données partagées par `CacheAligned` ; aucune donnée de
frame hors de `FrameScratch` ou `FrameBuffer` ; aucune `HashMap` de la bibliothèque standard
dans le moteur (`FastMap`) ; une étiquette mémoire par module au moins.

### 3.10 Un moteur qui aide l'auteur (proposition, à confirmer par le mainteneur)

Lecture de « on doit être intelligent » (DEC-101) par l'agent qui conduit le chantier,
reprise ici comme **proposition** (§13, question 2) :

- **Un module pris qui ne sert à rien.** `project.modules.audit` croise ce que chaque
  module déclare fournir (`provides` : types de composants, sortes d'assets, familles de
  réglages) avec le contenu du projet (scènes et assets, lus sans les charger) et, si une
  session tourne, avec ses compteurs (systèmes qui n'ont jamais travaillé). Il répond par
  une liste : module, raison, gain attendu (taille mesurée en P7).
- **Un module qui manque.** Le **catalogue des modules** est un fichier de données généré
  par `cargo xtask modules catalog` à partir des métadonnées de **toutes** les crates de
  module du moteur (nom, `provides`, `requires`, hôtes). Il voyage avec les outils. Quand
  une scène nomme un type qu'aucun module présent ne fournit, le chargement le garde tel
  quel (`scene.md`), émet `scene.module_missing` avec le nom du module qui le fournit, et
  `project.modules.audit` le liste.

### 3.11 `t3dd_math` : l'interface commune, et ce qu'il y a dessous

**L'interface.** Les types de base de glam sont **réexportés** sous `t3dd_math` (`Vec3`,
`Vec3A`, `Vec4`, `Quat`, `Mat4`, `Affine3A` et leurs pendants `f64`) : aucune autre crate ne
dépend de glam (DEC-072), et réécrire leur API en types enveloppes coûterait du temps de
build pour rien. S'y ajoutent nos types : `WorldPosition` (position du monde en `f64`, avec
`relative_to(origin) -> Vec3` pour le rendu relatif à la caméra, D12), `Aabb`, `Sphere`,
`Ray`, `Plane`, `Frustum`, `ColorCurve` (courbes de transfert), `SeededSequence`
(générateurs à graine reproductibles), et les **lots** (`lanes`) : des opérations sur des
tranches, seule voie par laquelle un système applique une opération à beaucoup
d'éléments.

**Ce qu'il y a dessous, par famille de boucles.** Lu dans les sources le 2026-11-17 : glam
0.34.3 a une voie NEON pour ses types `f32` alignés sur `aarch64` (`src/f32/neon/`), sans
FMA dans le produit de matrices ; ses types `f64` sont scalaires. La bibliothèque de
Trillion3D calcule en scalaire, surtout en `f64`, à l'ordre des opérations du moteur web,
pour des résultats identiques au bit près. Le choix se fait par le banc préparatoire
`prep-maths` (demande déposée, §12) :

| Question | Règle de décision | État |
|----------|-------------------|------|
| glam ou Trillion3D sous chaque famille de boucles chaudes (M1 à M11 : transformation de points, produit de matrices, composition, quaternions, boîtes, rayons, culling, normalisation, positions relatives, interpolation, inversion) | glam si au moins 10 % plus rapide hors du bruit, Trillion3D si c'est lui ; dans le bruit, glam | `[à mesurer : banc préparatoire prep-maths, Q-M1]` |
| Trillion3D est-il indispensable là où l'identité avec le web compte (préparation des assets, export web) ? | non pour une boucle où glam `f64` donne 100 % de résultats identiques au bit près ; sinon la voie « exacte » de cette boucle passe par Trillion3D | `[à mesurer : banc préparatoire prep-maths, Q-M2]` |
| Une voie SoA vectorisée par `wide` dans les lots (T-CPU-2) ? | pour une boucle, si au moins 1,5 fois plus rapide que glam AoS à partir de 1 024 éléments | `[à mesurer : banc préparatoire prep-maths, Q-M3]` |
| `ultraviolet` plutôt que `wide` direct ? | seulement s'il est au moins 10 % plus rapide | `[à mesurer : banc préparatoire prep-maths, Q-M4]` |

**La voie exacte**, si la mesure la garde, est un module de `t3dd_math` (`exact`) qui
enveloppe la bibliothèque de Trillion3D derrière nos noms. Elle bute aujourd'hui sur deux
faits : la licence que déclare son manifeste (`PolyForm-Noncommercial-1.0.0`) n'est pas dans
la liste blanche, et la crate vit hors du dépôt, ce que `crate-graph` refuse (§13,
question 1).

`std::simd` n'est toujours pas stable en 2026 (suivi https://github.com/rust-lang/rust/issues/86656,
lu le 2026-11-17) : la voie SIMD portable reste `wide` sur le canal stable (DEC-097).

## 4. API publique

Esquisses. Les génériques des API publiques se limitent aux **conteneurs** (`Pool<T>`,
`FrameBuffer<T>`, `RetainedVec<T>`, `FastMap<K, V>`, `BoundedQueue<T>`, `InlineVec<T, N>`) et
à l'allocation typée dans une arène : un conteneur est générique par nature ; ils sont petits
et leur coût de compilation se lit dans la mesure « socle » (§12). C'est la justification que
demande D14.

```rust
// t3dd_base
pub struct RawHandle { /* index: u32, generation: NonZeroU32 */ }
#[macro_export] macro_rules! define_handle { ($vis:vis struct $name:ident;) => { /* newtype over RawHandle */ } }
pub struct StableId(u128);
impl StableId { pub fn new() -> Self; pub fn to_text(self) -> [u8; 32]; pub fn parse(text: &str) -> Result<Self, BaseError>; }
pub struct Nanos(pub u64);  pub struct NanoDuration(pub u64);
pub struct FrameIndex(pub u64);  pub struct TickIndex(pub u64);
pub struct MonotonicClock;  impl MonotonicClock { pub fn now(&self) -> Nanos; }
pub struct ErrorCode(&'static str);
#[macro_export] macro_rules! error_code { ($name:ident = $text:literal) => { /* static ErrorCode */ } }
pub struct EngineError { pub code: ErrorCode, pub message: Box<str>, pub hint: Option<Box<str>> }

// t3dd_alloc
#[macro_export] macro_rules! install_engine_allocator { () => { /* #[global_allocator] static …: mimalloc::MiMalloc */ } }
pub struct MemoryTag(u16);
pub struct FrameScratch { /* one bump arena, owned by a worker */ }
impl FrameScratch {
    pub fn alloc<T>(&self, value: T) -> &mut T;                       // lives as long as the borrow of the scratch
    pub fn alloc_slice_fill_copy<T: Copy>(&self, len: usize, value: T) -> &mut [T];
    pub fn vec<T>(&self) -> ScratchVec<'_, T>;                        // growable, in the arena
}
pub struct FrameBuffer<T> { /* Vec<T>, capacity kept */ }
impl<T> FrameBuffer<T> {
    pub fn new(tag: MemoryTag, reserved: usize) -> Self;
    pub fn push(&mut self, value: T);                                 // grows only past the high-water mark
    pub fn recycle(&mut self);                                        // len = 0, capacity kept: the only "empty"
}
pub type RetainedVec<T> = FrameBuffer<T>;                              // same contract, durable owner
pub struct Pool<T> { /* slots, generations, free list */ }
impl<T> Pool<T> {
    pub fn with_capacity(tag: MemoryTag, capacity: u32, overflow: PoolOverflow) -> Self;
    pub fn insert(&mut self, value: T) -> Result<RawHandle, PoolFull>;
    pub fn get(&self, handle: RawHandle) -> Option<&T>;
    pub fn get_mut(&mut self, handle: RawHandle) -> Option<&mut T>;
    pub fn remove(&mut self, handle: RawHandle) -> Option<T>;
    pub fn iter(&self) -> impl Iterator<Item = (RawHandle, &T)>;
}
pub enum PoolOverflow { Refuse, GrowAndReport }
pub struct CacheAligned<T>(pub T);                                     // #[repr(align(128))]
pub enum MemoryPressure { Normal, Warning, Critical }
pub trait TrimTarget: Send + Sync { fn trim(&self, scope: TrimScope) -> u64; fn name(&self) -> &'static str; }
pub fn register_trim_target(target: &'static dyn TrimTarget);
pub struct MemoryStatus { /* footprint, resident, per tag, arenas, pools, allocator */ }
#[cfg(feature = "counting")] pub mod counting { /* install_counting_allocator!, AllocationWindow */ }

// t3dd_collections
pub type FastMap<K, V> = hashbrown::HashMap<K, V, FastHash>;
pub struct NameId(u32);
pub fn intern(text: &str) -> Result<NameId, NameError>;                // never in a frame
pub fn name_text(id: NameId) -> &'static str;                         // lock-free read
pub struct BoundedQueue<T> { /* fixed ring */ }
pub struct ContentHash(pub [u8; 32]);

// t3dd_journal
#[macro_export] macro_rules! journal { ($level:ident, $channel:expr, $fmt:literal $(, $arg:expr)*) => { /* static site + binary args */ } }
pub fn read(query: &JournalQuery, out: &mut dyn JournalSink);          // formats on the reader side

// t3dd_module
pub struct ModuleDescriptor {
    pub name: &'static str, pub requires: &'static [&'static str],
    pub hosts: HostSet, pub module: &'static dyn EngineModule,
}
pub trait EngineModule: Send + Sync {
    fn declare(&self, declarations: &mut ModuleDeclarations) -> Result<(), EngineError>;
    fn start(&self, context: &mut StartContext<'_>) -> Result<Box<dyn RunningModule>, EngineError>;
}
pub trait RunningModule: Send { fn stop(self: Box<Self>, context: &mut StopContext<'_>); }
pub enum ModuleState { Absent, Off, On }

// t3dd_engine
pub enum HostKind { Game, Editor, Tool, Server }
pub struct EngineBuilder;
impl EngineBuilder {
    pub fn new(host: HostKind) -> Self;
    pub fn modules(self, chosen: &'static [&'static ModuleDescriptor]) -> Self;
    pub fn start(self) -> Result<Engine, EngineError>;
}
pub struct Engine;
impl Engine { pub fn run(&mut self) -> Result<ExitReport, EngineError>; pub fn shutdown(self) -> ExitReport; }
```

`ModuleDeclarations`, `StartContext` et `StopContext` donnent accès au registre de
commandes, au registre de réglages, au monde et à l'ordonnanceur : leurs types viennent des
designs concernés ; ce design ne fixe que leur existence et leur place.

## 5. Modèle d'exécution

| Travail | Où | Quand | Synchronisation |
|---------|----|-------|-----------------|
| Allocation et libération du tas global | tout thread | chargement, commandes, jamais dans une frame en régime établi | celles de mimalloc ; aucun verrou à nous |
| Allocation dans `FrameScratch` | le worker qui exécute la tâche, dans son arène | dans une étape de frame | aucune : l'arène n'est jamais partagée ; la remise à zéro exige l'emprunt exclusif, donc la fin de l'étape |
| `FrameBuffer::recycle` | le propriétaire de l'emplacement de frame (`frame.md`) | au recyclage de l'emplacement | emprunt exclusif |
| Compteurs d'étiquette | celui qui prend ou rend un bloc | événements de bloc seulement (froids) | une addition atomique relâchée par événement, sur un compteur aligné à 128 octets |
| Écriture du journal | tout thread | n'importe quand | une poussée dans la file bornée, sans verrou |
| Vidage du journal | tâche de service | hors du graphe de frame, à cadence réglable | lecture de la file |
| Lecture de la pression du système | tâche de service | toutes les `memory.pressure.poll_interval_ms` | une valeur atomique publiée ; événement si elle change |
| Retour au système (`memory.trim`) | point de service de la frontière de frame (`frame.md`) | sur commande, sur pression, sur réglage | emprunt exclusif des arènas et pools visés, entre deux frames |
| `declare`, `start`, `stop` des modules | ordonnanceur ; modules d'un même rang en parallèle | démarrage, allumage, extinction, arrêt | frontière de frame |
| Internement d'un nom | le thread qui charge ou traite une commande | jamais dans une frame | verrou lecteur-écrivain d'un fragment (hors du chemin d'une frame) |

Place dans le pipelining (D3) : rien de ce socle ne relie deux étages par une attente ; les
données qui passent d'un étage à l'autre voyagent dans les `FrameBuffer` de l'emplacement de
frame que `frame.md` fait avancer.

## 6. Mémoire

### 6.1 Une durée de vie, un type

| Durée de vie | Type | Allocateur dessous | Fin de vie | Sur le chemin chaud |
|--------------|------|--------------------|-----------|:---:|
| une étape d'une frame | `FrameScratch` : `&'étape T`, `&'étape [T]`, `ScratchVec<'étape, T>` | une arène bumpalo par worker | remise à zéro en bloc à la fin de l'étape ; le compilateur refuse qu'une référence survive à l'étape et refuse la remise à zéro tant qu'une référence vit | oui |
| une frame en vol, à travers les étages (simulation, préparation du rendu) | `FrameBuffer<T>`, porté par l'emplacement de frame | tas, capacité gardée | `recycle` quand `frame.md` réutilise l'emplacement : longueur à zéro, capacité gardée | oui |
| un objet du jeu | `Pool<T>` + handle typé | tas, blocs alloués au chargement | l'emplacement retourne à la liste libre, génération + 1 | oui (insertion et retrait sans allocation tant que la capacité réservée suffit) |
| durable, chargé | types de la bibliothèque standard, `RetainedVec<T>`, `FastMap` | tas | à la destruction | **non** : interdit dans une frame en régime établi, C-2 le prouve |

**Le contrat avec `ordonnanceur.md`.** Chaque worker possède une arène pour chaque étape de
frame. Au début de l'étape, l'orchestrateur de frame emprunte l'ensemble des arènas en
exclusivité et prête à chaque worker la sienne, en exclusivité, pour la durée de l'étape ;
la tâche qui s'exécute sur un worker reçoit, par son contexte d'exécution, un emprunt partagé
de cette arène qui vit toute l'étape. Une donnée allouée là peut donc être passée à une
autre tâche de la même étape. À la fin de l'étape, les emprunts se terminent et
l'orchestrateur remet les arènas à zéro. Tout est vérifié par le compilateur : aucun verrou,
aucune marque à défaire dans le bon ordre, aucun `unsafe` de notre côté. Les arènes
« partagées » des bibliothèques (`bumpalo-herd`, la réserve de `bump-scope`) prennent un
verrou de la bibliothèque standard pour donner une arène à un thread (lu dans leur source le
2026-11-17) : ce contrat s'en passe. Elles restent mesurées par `prep-memoire` (partie B)
comme témoins.

Ce qui fait défaut chez Unreal et ce qui le remplace : une pile mémoire dont une donnée
peut survivre à sa marque sans que rien ne le voie (`MEM-F6`, CL-12) ; ici c'est une erreur
de compilation.

### 6.2 Rien ne dépend de « la bonne opération »

Chez Unreal le sort d'un tableau réutilisé dépend de l'opération employée (`MEM-F2`, CL-4).
Ici, les conteneurs de frame et les conteneurs gardés **n'ont qu'une opération pour se
vider**, `recycle`, qui garde la capacité. Aucun seuil de rétrécissement, aucune opération
qui libère par effet de bord. La capacité ne baisse que par `release_capacity`, que seul le
retour au système appelle (§6.4), avec la politique écrite dans les réglages.

Une arène garde, après remise à zéro, la taille de son régime : bumpalo garde son dernier
bloc, le plus grand (lu dans `Bump::reset`, version 3.20.4) ; la taille initiale de chaque
arène est un réglage, arrondie au multiple de la page. Après échauffement, une frame ne
demande donc plus rien au tas global, quelle que soit la taille de ses données (EX-13).

Un `Pool` créé avec `PoolOverflow::Refuse` rend `PoolFull` quand sa capacité est atteinte ;
avec `GrowAndReport`, il grandit (une allocation, comptée par C-2 et donc visible),
journalise un avertissement et compte la croissance dans `memory.pools`. Le défaut est un
réglage par module.

Le pool s'écrit chez nous en Rust sûr, ou enveloppe `slotmap`, selon la mesure :
`[à mesurer : banc préparatoire prep-memoire, Q-C1]` — chez nous si le témoin sûr est à
10 % près de `slotmap` sur la lecture et le parcours.

### 6.3 La machine de référence : 128, 16 Kio, deux niveaux de cœurs

Faits relus sur la machine le 2026-11-17 (`sysctl`) : `hw.cachelinesize` = 128,
`hw.pagesize` = 16 384, `hw.perflevel0.l2cachesize` = 16 Mio ; spec
`core-taches-threads.md` 6.9.

| Fait | Ce qu'il change |
|------|-----------------|
| ligne de cache de 128 octets | `CacheAligned<T>` aligne sur 128 octets sur `aarch64` et `x86_64` (sur x86, deux lignes de 64 se chargent par paire). L'alignement est une constante de compilation par cible (un alignement ne peut pas être un réglage) ; au démarrage, le moteur lit la ligne réelle et journalise un avertissement si elle dépasse la constante (règle n°4 : « détectée quand c'est possible »). Tout compteur, tête de file ou état écrit par un thread et lu par un autre est un `CacheAligned`. Un enregistrement du journal fait une ligne. |
| pages de 16 Kio | tailles de blocs des arènas et des pools : multiples de la page lue au démarrage (`hw.pagesize`), jamais de 4 Kio supposés ; la plus petite arène coûte une page entière dès son premier octet (CL-2) : la taille initiale par défaut se mesure (§9) |
| grandes pages | aucune sur Apple Silicon pour un programme : les demandes de pages de 2 Mio y échouent (forum des développeurs Apple, https://developer.apple.com/forums/thread/713579, lu le 2026-11-17). T-CPU-7 est « spécifiée seulement » ici ; sur Linux et Windows, mimalloc sait demander de grandes pages, le design qui les visera (P4) le mesurera |
| deux niveaux de cœurs, L2 de 16 Mio par groupe de 4 cœurs performance ; le système n'annonce aucun cache de niveau 3 | les arènas sont par worker, donc par cœur quand l'ordonnanceur y place ses workers ; une donnée de frame écrite par un worker et lue par un autre du même groupe reste dans le même L2. Le placement : `ordonnanceur.md` |

### 6.4 Vider les caches du moteur, sur commande et sur pression

Ce qui se gagne sur Unreal n'est pas un retour plus précoce des blocs libres (chez lui aussi
un bloc entièrement libre et une grande allocation repartent au système tout de suite) ;
c'est le vidage de ce que le moteur garde, piloté et lu par commande, et déclenché par la
pression du système, qu'Unreal ne lit que pour l'afficher (`MEM-F14`).

- **Ce qui se rend.** Tout ce qui garde de la capacité s'inscrit comme `TrimTarget` : les
  arènas (au-delà de leur plus haut niveau sur une fenêtre de frames réglable), les pools
  (blocs entièrement libres), les `RetainedVec` (au-delà de leur longueur), puis les caches
  des designs suivants (P2 : mémoire GPU ; P4 : streaming). L'allocateur global rend ensuite
  au système ce qui est libre, après son délai de purge (1 s par défaut dans mimalloc 3,
  lu dans `options.c` de la version embarquée).
- **Qui le déclenche.** La commande `memory.trim` (portée : arènas, pools, conteneurs, tout) ;
  la pression du système quand elle atteint le niveau réglé ; jamais une opération de
  conteneur. Le retour se fait au point de service de la frontière de frame, jamais au milieu
  d'une frame.
- **La pression.** Sur macOS, une tâche de service lit `kern.memorystatus_vm_pressure_level`
  (lu sur la machine le 2026-11-17 : 1, normal ; niveaux de la source du noyau :
  https://cs.iossec.tech/xnu/latest/source/doc/vm/memorystatus_notify.md) et publie le
  niveau ; un changement émet `memory.pressure_changed`. C'est ce que font Chromium et
  Firefox en plus d'une source d'événements du système (leur observateur de mémoire pour
  macOS, dans `xpcom/base` sur https://searchfox.org/firefox-main/, lu le 2026-11-17). La
  source d'événements (`dispatch2`, `DispatchSource::new` marqué `unsafe` dans sa version
  0.3.1) appellerait un gestionnaire sur un thread du système, hors de l'ordonnanceur :
  écartée en P1 (§11). Linux (pression du noyau en fichier) et Windows (notification de
  ressource mémoire) : conçus, non mesurés.
- **Ce qui se lit.** `memory.status` rend l'empreinte et le résident du processus
  (`memory-stats` lit le résident ; l'empreinte, celle du Moniteur d'activité, diffère quand
  la mémoire est rendue en « réutilisable », CL-3 : la grandeur publiée se décide sur
  `prep-memoire` A5), les totaux par étiquette, les arènas, les pools, et les statistiques
  de mimalloc (`stats_json`, option `extended`, version 3). Ce qu'aucune étiquette ne couvre
  s'écrit « non étiqueté ».
- **Forcer l'allocateur global** à rendre tout de suite (`mi_collect`) demanderait un appel
  à une fonction C, donc une crate-frontière. Ce design n'en demande pas : la question ne se
  pose que si mimalloc 3 ne rend pas assez dans son délai de purge
  `[à mesurer : banc préparatoire prep-memoire, Q-A3]` (§13).

### 6.5 Des compteurs par étiquette, livrés, sans coût sur le chemin chaud

- Un module déclare ses étiquettes à l'étape `declare` (`ecs.tables`, `render.frame`…) ;
  chacune a un `MemoryTag` sur 16 bits.
- Les compteurs ne bougent que sur un **événement de bloc** : une arène prend ou rend un
  bloc, un pool grandit ou rend un bloc, un `FrameBuffer` ou un `RetainedVec` change de
  capacité. Une allocation dans une arène, une insertion dans un pool qui a la place, un
  `push` sous le plus haut niveau ne touchent à aucun compteur. En régime établi, le chemin
  chaud n'a donc **aucune** opération de comptage : c'est ce que le test du §12 vérifie.
- L'occupation d'une arène pendant une frame se relève une fois, à sa remise à zéro (une
  lecture), pour tenir son plus haut niveau.
- Les compteurs existent dans tous les builds, livré compris (EX-7). Le tas global non
  étiqueté se lit par différence avec l'empreinte.

Ce que ce suivi ne fait pas, et pourquoi : il ne compte pas chaque allocation du tas global
par étiquette. Il le faudrait pour attribuer une allocation isolée ; ce serait une
enveloppe de l'allocateur global (un `unsafe` à nous) et un coût sur chaque allocation,
exactement le défaut relevé chez Unreal (`MEM-F5`). Comme le chemin chaud n'alloue rien,
l'attribution par bloc suffit (§11).

### 6.6 Budget

| Chemin | Allocations du tas global par frame, régime établi | Opérations sur les compteurs par frame |
|--------|:---:|:---:|
| systèmes chauds, données de frame, journal, pools dans leur capacité | 0 | 0 |
| service : pression | 0 dans la frame (service hors du graphe) ; la lecture par `sysctl` alloue quelques octets par lecture, une fois par intervalle (§13) | 0 |
| service : vidage du journal | 0 (historique borné, alloué au démarrage) | 0 |
| commande `memory.trim` | hors frame, au point de service | quelques-unes par bloc rendu |

Quand rien ne change, ce socle ne fait rien : aucune remise à zéro d'une arène inutilisée
n'a de coût au-delà d'une comparaison, aucun compteur ne bouge, le journal vide ne réveille
pas son service (D16).

## 7. Défauts évités

| # | S'applique ? | Réponse du design | Vérification |
|---|:---:|---|---|
| D1 | oui | Handles générationnels sans réutilisation possible d'une génération (§3.3), pools sans `Rc` ni `Arc` (§6.1), aucun ramasse-miettes : rien n'attend de marquage, donc aucun pic de frame périodique. | tests de `Pool` : un handle périmé ne lit jamais l'objet suivant, y compris au bout du compteur de génération ; revue : aucun `Rc`/`Arc` dans `t3dd_alloc` et `t3dd_base` |
| D2 | oui | Aucun verrou sur le chemin d'une frame : arènas par worker sans partage, compteurs atomiques sur des lignes séparées, journal sans verrou. Les modules d'un même rang démarrent en parallèle. | test qui écrit le journal depuis 8 threads ; `bench/alloc-frame` à 1, 4 et 8 workers ; test d'ordre de démarrage |
| D3 | oui | Les données qui traversent les étages vivent dans les `FrameBuffer` de l'emplacement de frame ; aucune attente entre étages ne vient d'ici. | revue de `frame.md` contre §6.1 |
| D4 | oui | Quatre durées de vie, quatre types ; zéro allocation du tas global dans une frame en régime établi. | **C-2, test bloquant** (§12) |
| D5 | non | Sans objet ici : la réflexion est dans `ecs.md`. Ce design n'a ni réflexion à l'exécution ni génération de code avant compilation ; la liste des modules est un fichier versionné, produit hors du build. | `crate-graph` : aucun script de build dans nos crates |
| D6 | non | Sans objet : aucun pipeline. | — |
| D7 | non | Sans objet : aucun rendu. | — |
| D8 | non | Sans objet : aucune synchronisation GPU. | — |
| D9 | non | Sans objet : aucune logique de jeu interprétée. | — |
| D10 | oui | Ajouter ou retirer un module ne recompile pas le moteur ; seul le jeu se relie. | mesure « socle » et C-1 au rapport de P1 ; `cargo xtask build-time` sur `p1-simulation` avec et sans un module |
| D11 | non | Sans objet : pas d'éditeur en P1. | — |
| D12 | oui | `WorldPosition` en `f64` et `relative_to` pour le rendu relatif à la caméra ; `StableId` unique entre machines ; handles sur 64 bits prêts à être transposés par la réplication. | tests d'exactitude de `relative_to` loin de l'origine ; `prep-maths` M9 |
| D13 | oui | Aucune I/O dans une frame : le fichier du journal s'écrit dans une tâche de service ; la lecture de la pression aussi. | test : le service du journal n'est jamais une tâche du graphe de frame ; revue |
| D14 | oui | Trois petites crates de plus plutôt qu'un socle gros ; `t3dd_base` sans dépendance tierce ; génériques limités aux conteneurs ; la façade ne dépend d'aucun module. | mesure « socle » publiée ; `crate-graph` (socle → module refusé) |
| D15 | oui | Aucune attente bloquante ni appel au système dans une frame depuis ce socle ; le retour au système et l'allumage d'un module passent au point de service. | C-2 ; revue ; `bench/alloc-frame` publie la régularité des frames avec un `memory.trim` par seconde |
| D16 | oui | Rien ne bouge quand rien ne change (§6.6) ; un module éteint ne coûte rien : aucun système, aucune mémoire. | test « module éteint » (§12) ; C-5 (`frame.md`) |

Défauts locaux relevés par les specs :

| Défaut de spec | Réponse du design | Vérification |
|----------------|-------------------|--------------|
| `MEM-F1` allocateur général par défaut, frame hors rendu comprise | durée de vie exprimée par le type, partout (§6.1) | C-2 |
| `MEM-F2` le sort d'un tableau dépend de l'opération | une seule opération pour vider, qui garde la capacité (§6.2) | test : aucune opération publique des conteneurs gardés ne libère, sauf `release_capacity` |
| `MEM-F3` libération croisée en rafale sous verrou de classe | allocateur global mimalloc (libération distante par listes de page) ; les arènas ne libèrent pas objet par objet | `prep-memoire` A2 |
| `MEM-F4` plusieurs générations d'allocateur, choix par option de build | un seul allocateur global, version fixée par la mesure (Q-A2), aucun repli silencieux ; la version tourne se lit par `memory.allocator` | `prep-memoire` A1, A2 ; commande |
| `MEM-F5` suivi par étiquette hors finale, coûteux | §6.5 | test « zéro opération de comptage par frame » ; présent dans le build livré |
| `MEM-F6` pile mémoire sans protection hors portée | la durée de vie est vérifiée par le compilateur (§6.1) | un test de compilation qui doit échouer (référence qui survit à l'étape) |
| `MEM-F7` allocation en ligne massive sans budget | `InlineVec<T, N>` seulement là où N est une borne du domaine, jamais pour « éviter une allocation » ; revue | revue de conformité |
| `MEM-F8` ensemble par défaut à chaînage | `FastMap` : adressage ouvert | `prep-memoire` F |
| `MEM-F9` noms internés sous verrous, créés à la volée | internement hors frame, lecture sans verrou (§3.4) | test C-2 : aucun internement dans la fenêtre |
| `MEM-F10` index de 32 bits signés | `u32` pour les handles, `usize` ailleurs, conversions vérifiées | revue |
| `MEM-F11` grandes allocations sans cache sur Mac | les données de frame ne demandent plus rien au tas en régime établi (§6.2) ; l'allocateur global garde ses segments | `bench/alloc-frame`, `prep-memoire` A3 |
| `MEM-F12` un nœud par message dans les files | `BoundedQueue` à tableau fixe | test : 10⁶ messages, zéro allocation |
| `MEM-F13` table à chaînage, surcoût par élément | `FastMap` | `prep-memoire` F |
| `MEM-F14` pression lue mais inexploitée | §6.4 | test : pression simulée par `memory.pressure.simulate`, caches inscrits vidés |
| `BLD-F4` cycles tolérés | aucun, y compris entre modules (`requires` sans cycle) | `crate-graph` |
| `BLD-F9` règles de build en code | métadonnées de module en données, lues sans rien exécuter | `cargo xtask modules check` |
| `BLD-F10` chargement séquentiel, listes écrites à la main | §3.6, §3.7 | test d'ordre ; temps de démarrage publié |
| `BLD-F11` éditeur modulaire, comportement différent du jeu | une seule liaison, statique ; les mêmes modules dans l'éditeur du projet et dans son jeu | renvoi P3b |

## 8. Techniques appliquées

| Technique | Niveau | Appliquée ici ? | Comment | Statut sur la machine de référence |
|-----------|:---:|:---:|---------|------------------------------------|
| `T-CPU-1` SoA, alignement, pas de faux partage | MUST | oui (pour ce socle) | `CacheAligned` à 128 octets ; lots SoA dans `t3dd_math` si la mesure les garde. Le SoA de l'ECS : `ecs.md` | mesurable |
| `T-CPU-2` SIMD sur les boucles chaudes, repli scalaire | MUST | oui, par la mesure | NEON par glam en `f32` ; lots `wide` selon Q-M3 ; repli scalaire : `glam` `scalar-math` et `wide` hors SIMD | mesurable (NEON) ; spécifiée seulement (AVX2) |
| `T-CPU-3` mimalloc, arènas par frame (bumpalo), pools par type | MUST | oui | §6 | mesurable |
| `T-CPU-4` ordonnanceur conscient de la topologie | MUST | non ici | `ordonnanceur.md` ; ce design fournit l'arène par worker | adaptée |
| `T-CPU-5` files sans verrou, pas de mutex sur le chemin d'une frame | MUST | oui | journal, compteurs, arènas (§5) | mesurable |
| `T-CPU-6` pas fixe et interpolation | MUST | en partie | types de temps entiers, interpolation dans `t3dd_math` (M10) ; la boucle : `frame.md` | mesurable |
| `T-CPU-7` grandes pages | SHOULD | non | aucune grande page pour un programme sur Apple Silicon (§6.3) ; P4 pour Linux et Windows | spécifiée seulement |
| `T-CPU-8` changements d'état différés | SHOULD | non ici | `ecs.md` | mesurable |
| `T-LAT-6` aucune allocation système, I/O ni compilation dans une frame | MUST | oui | §6.6 ; services hors du graphe | mesurable |
| `T-PIL-1` registre de commandes unique | MUST | oui (ses commandes) | §9 ; registre : `commandes.md` | mesurable |
| `T-PIL-2` mode sans fenêtre | MUST | oui | la façade démarre sans aucun module de fenêtre (hôte « serveur » ou `p1-simulation`) | mesurable |
| `T-PIL-3` test de parité | MUST | oui (ses commandes) | ses commandes entrent dans le test de `commandes.md` | mesurable |
| `T-REG-1` registre de réglages unique | MUST | oui (ses réglages) | §9 ; registre : `reglages.md` | mesurable |
| `T-REG-3` test de couverture des réglages | MUST | oui (ses réglages) | ses réglages entrent dans le test de `reglages.md` | mesurable |
| `T-BUILD-2` niveaux de CPU | MUST (P0) | information | `prep-maths` Q-M6 mesure `apple-m1` face à `apple-m2` pour P7 (DEC-096) | mesurable |

Aucune technique MUST du chantier n'est en écart du fait de ce design ; T-CPU-4, T-CPU-6
et T-CPU-8 sont portées par leurs designs.

### État de l'art

Recherches du 2026-11-17.

| Technique récente | Source et date | Gain attendu ici | Retenue ? | Mesure qui le justifie ou banc qui le montrera |
|-------------------|----------------|------------------|:---:|---------------------------------------------------|
| mimalloc version 3 (défaut de la crate `mimalloc` 0.1.52 ; 3.3.2 embarquée ; amont en 3.5 et plus en 2026) | https://raw.githubusercontent.com/microsoft/mimalloc/main/readme.md ; version lue dans `libmimalloc-sys` 0.1.49 | moins de mémoire gardée, purge différée | oui, si la mesure ne préfère pas la 2 | `prep-memoire` Q-A2 |
| allocateur « xzone » du système (isolation par type, étiquettes mémoire matérielles sur les puces qui en ont) | https://cs.iossec.tech/libmalloc/latest/source/doc/xzone_malloc.md | sécurité ; vitesse inconnue ; pas d'étiquetage matériel sur le M2 | non comme défaut ; mesuré comme « allocateur du système » | `prep-memoire` Q-A1 |
| arènes à portées vérifiées par le compilateur (`bump-scope` 2.4) | https://docs.rs/bump-scope/latest/bump_scope/ | marques sûres | non : la portée vient déjà de l'emprunt de l'étape (§6.1) ; mesurée comme témoin | `prep-memoire` partie B |
| formatage différé du journal (`defmt`, Quill) | §3.5 | aucune mise en forme ni allocation chez l'écrivain | oui | test « journal sans allocation » ; `bench/alloc-frame` |
| glam 0.34 et sa voie NEON | source de glam 0.34.3, `src/f32/neon/` | SIMD sans code à nous | oui pour `f32`, par la mesure | `prep-maths` |
| SIMD portable de la bibliothèque standard | https://github.com/rust-lang/rust/issues/86656 | — | non : toujours instable en 2026 | — |
| intrinsèques sûres de `core::arch` dans une fonction à `target_feature` (Rust 1.87 et suivantes) | https://www.stanza.dev/courses/rust-performance/simd/rust-perf-safe-intrinsics | NEON à la main sans `unsafe` | plus tard : seulement si `wide` manque une opération, mesure à l'appui | `prep-maths` Q-M3 |
| dépendances publiques et privées dans Cargo | https://rust-lang.github.io/rust-project-goals/2026/pub-priv.html | contrôle d'EX-2 par le compilateur | plus tard : instable ; métadonnées d'ici là | — |
| pression mémoire exploitée par les navigateurs | Chromium et Firefox, §6.4 | caches vidés avant l'alerte du système | oui | test de pression simulée |

### Notions tirées de Trillion3D

`docs/regles/11-trillion3d.md` n'attache aucune étude à ce design ; deux notions servent
quand même, lues dans leurs sources :

| Leçon, difficulté ou réglage relevé dans Trillion3D | Ce que ce design en fait | Test ou banc qui couvre la difficulté |
|-----------------------------------------------------|--------------------------|---------------------------------------|
| Des modules qu'on éteint : un module éteint est gratuit, ne récupère aucun code, et une demande qui le vise est refusée avec un code (`docs/references/trillion3d-niveaux-de-rendu.md`, « Modules ») | **dépassé** : en natif, un module non choisi n'est même pas compilé ; un module éteint n'a aucun système ni mémoire ; la réponse « éteint » est un code stable (`commandes.md`) | test « module éteint » ; `cargo xtask module-presence` |
| Un module actif par défaut que l'hôte peut couper (le module de mesure du matériel, même étude) | **retenu** : `active-by-default` par module, que l'auteur retire | `project.create` : test du jeu par défaut |
| La bibliothèque de maths calcule au bit près comme le moteur web (source, `packages/math/rust`) | **retenu comme voie exacte**, si la mesure et la licence le permettent (§3.11, §13) | `prep-maths` Q-M2 |

### Export web

| Fonction du système | À l'export web | Ce que fait l'export |
|---------------------|:---:|----------------------|
| Modules choisis | gardée, réduite | chaque module choisi correspond à un module de Trillion3D ou à rien ; l'export dit, avant d'exporter, ceux qui sont perdus (T3D-8) |
| Maths | gardée | la voie exacte donne les résultats du moteur web au bit près ; sans elle, l'export convertit et vérifie (`export-web.md`) |
| Allocateur global, arènas, pools | réduite | la logique de jeu en WebAssembly (DEC-041) a l'allocateur de sa cible ; les arènas et pools restent du Rust |
| Pression mémoire, retour au système | perdue | le navigateur gère ; l'export coupe le service |
| Journal | réduite | vers la console du navigateur, formaté côté page |
| Compteurs par étiquette | gardée | lus par le SDK de Trillion3D si l'export les branche ; sinon perdus, signalés |

## 9. Surface de commande

Noms provisoires : leur convention définitive est celle de `commandes.md`. Toutes rendent du
JSON (PIL-6) ; toutes s'appliquent à une frontière de frame (PIL-10).

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Événements émis |
|---------------------|-----------|----------|-------|:---:|-----------------|
| `memory.status` | — | empreinte, résident, total par étiquette, non étiqueté, allocateur | aucun | non | — |
| `memory.tags` | `module` (option) | par étiquette : octets réservés, utilisés, plus haut niveau, blocs | aucun | non | — |
| `memory.arenas` | — | par worker et par étape : taille, plus haut niveau, remises à zéro | aucun | non | — |
| `memory.pools` | `tag` (option) | capacité, vivants, croissances, générations retirées | aucun | non | — |
| `memory.allocator` | — | nom et version de l'allocateur global, ses statistiques | aucun | non | — |
| `memory.trim` | `scope` (`arenas`, `pools`, `buffers`, `all`), `dry_run` | octets rendus par cible | rend la capacité gardée au-delà de la politique | non (aucune donnée perdue ; à blanc possible) | `memory.trimmed` |
| `memory.pressure` | — | niveau courant, historique récent | aucun | non | — |
| `memory.pressure.simulate` | `level` | niveau appliqué | fait comme si le système l'annonçait (tests, agents) | non | `memory.pressure_changed` |
| `journal.read` | `since` (séquence), `level`, `channel`, `limit` | enregistrements formatés, perdus par niveau | aucun | non | — |
| `journal.channels` | — | canaux, niveau effectif, module | aucun | non | — |
| `journal.clear` | `dry_run` | nombre d'enregistrements effacés | vide l'historique | **oui** | `journal.cleared` |
| `journal.subscribe` | `level`, `channel` | flux d'enregistrements (`commandes.md`) | aucun | non | `journal.record` |
| `errors.list` | `module` (option) | catalogue des codes d'erreur, description | aucun | non | — |
| `names.stats` | — | nombre de noms, octets | aucun | non | — |
| `engine.info` | — | version, hôte, plateforme, build (instrumenté ou non), allocateur, modules | aucun | non | — |
| `engine.shutdown` | `dry_run` | rapport d'arrêt | arrêt dans l'ordre inverse | **oui** | `engine.stopping`, `module.stopped` |
| `module.list` | — | chaque module : état (absent du catalogue, éteint, allumé), qui l'a allumé ou éteint, `requires`, étiquettes | aucun | non | — |
| `module.state` | `name` | état, raison, mémoire de ses étiquettes, systèmes | aucun | non | — |
| `module.enable` | `name`, `dry_run` | modules allumés, dans l'ordre | `start` à la frontière de frame | non | `module.started` |
| `module.disable` | `name`, `cascade`, `dry_run` | modules éteints, dans l'ordre | `stop` à la frontière de frame | **oui** (rend leurs données d'exécution) | `module.stopped` |
| `project.create` | `path`, `host`, `platform`, `modules` (option, sinon le jeu par défaut) | manifeste écrit | crée un projet | non (refuse un dossier non vide) | `project.created` |
| `project.modules.add` | `name`, `dry_run` | modules ajoutés (requis compris), fichier régénéré | édite le manifeste du jeu | non | `project.modules_changed` |
| `project.modules.remove` | `name`, `dry_run` | modules retirés, ce qui les nommait dans le projet | édite le manifeste du jeu | **oui** | `project.modules_changed` |
| `project.modules.audit` | — | modules inutiles, modules manquants, raisons (§3.10) | aucun | non | — |
| `cargo xtask modules generate \| check \| catalog` | jeu visé | fichier écrit ou écarts | génère ou vérifie | non | — |
| `cargo xtask module-presence` | binaire, modules attendus | présents, absents, intrus | aucun | non | — |

Ce qui ne peut pas être exposé : rien. L'installation de l'allocateur global est un choix du
binaire au moment de la compilation ; elle se **lit** par `memory.allocator`.

### Réglages

| Réglage | Type | Défaut, et d'où il vient | Bornes | Unité | Portée | Prise d'effet | Valeur par niveau de rendu |
|---------|------|--------------------------|--------|-------|--------|:---:|----------------------------|
| `memory.arena.initial_bytes` | entier | 1 Mio par worker et par étape, à mesurer sur `p1-simulation` (le plus haut niveau observé, arrondi à la page) | 1 page à 1 Gio | octets | moteur, projet | rechargement (nouvelle arène) | — |
| `memory.arena.retention` | choix : `keep`, `high_water` | `keep` : EX-6, rien ne rétrécit sans demande | — | — | projet | immédiat | — |
| `memory.arena.high_water_window` | entier | 600 frames (10 s à 60 Hz), à mesurer | 1 à 10⁶ | frames | projet | immédiat | — |
| `memory.pool.default_overflow` | choix : `refuse`, `grow_and_report` | `grow_and_report` : un dépassement se voit (C-2, journal) sans casser le jeu | — | — | moteur, projet, par module | immédiat | — |
| `memory.trim.on_pressure` | choix : `never`, `warning`, `critical` | `warning` : rendre avant l'alerte critique du système (MEM-F14) | — | — | projet, utilisateur | immédiat | — |
| `memory.trim.scope_on_pressure` | choix | `all` | — | — | projet | immédiat | — |
| `memory.pressure.poll_interval_ms` | entier | 1 000, à mesurer (coût d'une lecture) ; 0 coupe le service | 0 ; 50 à 60 000 | ms | moteur, projet | immédiat | — |
| `memory.cache_line_check` | booléen | vrai | — | — | moteur | démarrage | — |
| `journal.queue_records` | entier | 16 384 (2 Mio), à mesurer : pas de perte sur `p1-simulation` en régime établi | 256 à 2²⁰ | enregistrements | moteur, projet | démarrage | — |
| `journal.history_records` | entier | 65 536 | 1 024 à 2²² | enregistrements | moteur, projet | démarrage | — |
| `journal.drain_interval_ms` | entier | 100, à mesurer | 1 à 10 000 | ms | moteur | immédiat | — |
| `journal.level.<canal>` | choix : `trace` … `error` | `info` en développement, `warning` dans un jeu livré | — | — | moteur, projet, utilisateur, session | immédiat | — |
| `journal.file` | chemin ou vide | vide : pas de fichier | — | — | projet, utilisateur, session | immédiat | — |
| `names.max_bytes` | entier | 1 024 | 1 à 65 535 | octets | moteur | démarrage | — |
| `module.<nom>.initial_state` | choix : `on`, `off` | celui du module (`initial-state`) | — | — | projet, scène, session | démarrage | — |
| `engine.module_start_budget_ms` | entier | 20, à mesurer : au-delà, un avertissement nomme les plus lents | 1 à 60 000 | ms | moteur | démarrage | — |

Constantes gardées en dur :

| Constante | Valeur | Raison |
|-----------|--------|--------|
| alignement de `CacheAligned` | 128 sur `aarch64` et `x86_64` | un alignement se fixe à la compilation ; valeur imposée par le matériel, vérifiée au démarrage |
| découpage d'un handle | 32 bits d'index, 32 bits de génération | invariant de structure dont dépend la correction des pools |
| taille d'un enregistrement du journal | 128 octets | une ligne de cache ; invariant du format binaire |
| découpage d'un `StableId` | 64 bits de session, 64 bits de compteur | format d'identifiant |
| taille d'un `ContentHash` | 32 octets | sortie de BLAKE3 |
| version du format du catalogue des modules | `t3dd.modules.v1` | identifiant de format |

### Dans l'éditeur

Sans objet : P1 précède le premier éditeur (P3b, DEC-063). Le panneau « mémoire et
modules » viendra avec P3c ; il n'appellera que les commandes ci-dessus.

## 10. Stack et dépendances

Résolu le 2026-11-17 dans un projet d'essai hors du dépôt, toolchain 1.99.1, avec les
options ci-dessous ; contrôlé par `cargo-deny` 0.21.0 avec le `deny.toml` du dépôt
(`all-features = true`) : **licenses ok**, 59 paquets dans le fichier de verrouillage
(toutes cibles), 41 sur macOS.

| Dépendance | Version | Options activées | Licence | Licences tirées par sa chaîne | Verdict |
|------------|---------|------------------|---------|-------------------------------|---------|
| `glam` (imposée) | 0.34.3 | `default-features = false`, `std`, `f64`, `i32`, `u32` | MIT OR Apache-2.0 | aucune autre dépendance | admise |
| `wide` (imposée) | 1.7.1 | `default-features = false`, `std` | Zlib OR Apache-2.0 OR MIT | `safe_arch`, `bytemuck` : liste blanche | admise ; usage selon Q-M3 |
| `mimalloc` (imposée) | 0.1.52 (mimalloc 3.3.2) | `default-features = false`, `extended` | MIT | `libmimalloc-sys` (MIT, script de build : C compilé par `cc`), `cty` : liste blanche | admise ; version 2 ou 3 selon Q-A2 |
| `bumpalo` (imposée) | 3.20.4 | `default-features = false`, `collections`, `allocator-api2` | MIT OR Apache-2.0 | `allocator-api2` 0.2.21 | admise |
| `slotmap` | 1.1.1 | défaut | Zlib | `version_check` (script de build) | conditionnelle : seulement si Q-C1 la retient |
| `hashbrown` | 0.17.1 | `default-features = false`, `default-hasher`, `inline-more`, `allocator-api2`, `equivalent` | MIT OR Apache-2.0 | `foldhash` (Zlib), `equivalent` | admise |
| `crossbeam-queue` | 0.3.14 | défaut | MIT OR Apache-2.0 | `crossbeam-utils` | admise |
| `boxcar` | 0.2.14 | défaut | MIT | aucune | admise |
| `arrayvec` | 0.7.8 | défaut | MIT OR Apache-2.0 | aucune | admise |
| `sysctl` | 0.7.1 | défaut ; seulement sous `cfg(target_os = "macos")` | MIT | `libc`, `thiserror`, `bitflags`, `byteorder`, `enum-as-inner` (macro) : liste blanche | admise |
| `memory-stats` | 1.2.0 | défaut | MIT OR Apache-2.0 | `libc`, `windows-sys` : liste blanche | admise |
| `getrandom` | 0.4.3 | défaut | MIT OR Apache-2.0 | `libc`, `cfg-if`, `r-efi` (licence au choix, une branche admise) | admise |
| `blake3` | 1.8.7 | `default-features = false`, `std` | CC0-1.0 OR Apache-2.0 OR Apache-2.0 WITH LLVM-exception | `arrayvec`, `constant_time_eq`, `cfg-if` ; `cc` au build | admise ; entre avec son premier utilisateur |
| `stats_alloc` (tests seulement, option `counting`) | 0.1.10 | défaut | MIT | aucune | admise ; ou `cap`, selon Q-E1 |
| `cap` (tests seulement, option `counting`) | 0.1.2 | `stats` | MIT OR Apache-2.0 | aucune | admise ; ou `stats_alloc`, selon Q-E1 |

Écartées pendant le contrôle : `libproc` 0.15.0 (MIT, aurait lu l'empreinte) lance
`bindgen` et demande la bibliothèque de Clang au build : trop lourd pour C-1, gardée pour le
banc seulement ; `tracking-allocator` (MPL-2.0, refusée par DEC-061) ; `assert_no_alloc`
(BSD-1-Clause, absente de la liste blanche) ; `ustr` (BSD-2-Clause-Patent, absente) ;
`dispatch2` (sa source d'événements est `unsafe` à appeler, §6.4).

Aucun écart à la stack imposée : mimalloc, bumpalo, glam et wide sont retenus. Un écart ne
viendrait que des règles de §3.11 et de `prep-memoire` Q-A1, chiffres à l'appui.

### Frontières non Rust

**Aucune crate-frontière demandée par ce design.**

**L'allocateur de test (DEC-076, DEC-083).** Recherche faite le 2026-11-17 : une bibliothèque
éprouvée qui compte les allocations derrière une interface sûre.

| Piste | Source | Ce qu'elle fait | Verdict |
|-------|--------|-----------------|---------|
| `stats_alloc` 0.1.10 (MIT, 2022) | https://crates.io/crates/stats_alloc ; source lue | compte allocations, libérations, réallocations et octets, sur tous les threads ; constructeur `const` seulement autour de l'allocateur du système en stable | **convient** |
| `cap` 0.1.2 (MIT OR Apache-2.0, 2023) | https://crates.io/crates/cap ; source lue | enveloppe n'importe quel allocateur global, constructeur `const` ; avec `stats`, compte les octets alloués au total (donc toute allocation non vide) | **convient** ; enveloppe mimalloc |
| `allocation-counter` 0.8.1 (MIT/Apache-2.0) | https://docs.rs/crate/allocation-counter/latest | compte par thread, déclare lui-même l'allocateur global du programme | ne voit pas les workers ; écartée |
| `assert_no_alloc` 1.1.2 | https://crates.io/crates/assert_no_alloc | interdit l'allocation dans une portée, par thread | licence BSD-1-Clause absente de la liste blanche ; par thread |
| `tracking-allocator` 0.4.0 | https://crates.io/crates/tracking-allocator | groupes d'allocation | MPL-2.0, refusée |
| `dhat` 0.3.3 | https://crates.io/crates/dhat | profilage du tas, mode test | lourd ; outil de diagnostic, pas de garde |

**Où s'écrirait le mot `unsafe`, et par qui.** Installer un allocateur global se fait par le
trait `GlobalAlloc`, que Rust marque `unsafe` à implémenter. Le mot est écrit **par la
bibliothèque** : `mimalloc` (`unsafe impl GlobalAlloc for MiMalloc`), `stats_alloc` et `cap`
(même chose pour leurs enveloppes). Notre code n'écrit qu'une déclaration :
`#[global_allocator] static …: … = …;`, dans le binaire (par `install_engine_allocator!`)
ou dans le binaire de test (par `install_counting_allocator!`). **Vérifié le 2026-11-17**
dans un projet d'essai, édition 2024, toolchain 1.99.1, `unsafe_code = "forbid"` : la
déclaration se compile pour `mimalloc::MiMalloc`, `cap::Cap<System>` et
`&stats_alloc::StatsAlloc<System>`, et le test qui attend une allocation exacte passe. La
plus petite frontière possible est donc **aucune** : le `unsafe` reste chez des
bibliothèques citées ci-dessous.

Bibliothèques retenues qui contiennent du `unsafe` :

| Bibliothèque | Ce qui la rend digne de confiance |
|--------------|-----------------------------------|
| `mimalloc` / `libmimalloc-sys` | allocateur de Microsoft, en production dans de nombreux projets ; 27 millions de téléchargements récents de la crate |
| `bumpalo` | arène la plus utilisée de l'écosystème (206 millions de téléchargements récents), testée sous Miri par ses auteurs |
| `hashbrown` | la table de la bibliothèque standard |
| `crossbeam-queue`, `crossbeam-utils` | projet crossbeam, base de la concurrence de l'écosystème |
| `boxcar`, `arrayvec`, `slotmap`, `memory-stats`, `sysctl`, `getrandom`, `blake3` | crates largement employées, interfaces sûres ; leur `unsafe` enveloppe des appels au système ou de la mémoire non initialisée |
| `stats_alloc`, `cap` | tests seulement ; petites, lisibles en entier (lues le 2026-11-17) |

## 11. Alternatives rejetées

| Alternative | Pourquoi elle était envisageable | Pourquoi elle est rejetée |
|-------------|----------------------------------|---------------------------|
| **Une feature Cargo par module sur la façade** (`t3dd_engine/sky`…) | une seule dépendance pour le jeu ; Cargo l'outille | la façade dépend alors de **tous** les modules : sa liste de dépendances optionnelles est une liste écrite à la main que chaque nouveau module modifie (le défaut `BLD-F10`, CL-11) ; un changement du jeu de features recompile la façade ; les features s'unifient dans un graphe (l'éditeur et le jeu d'un même workspace se contaminent) ; 2ᴺ combinaisons, dont la CI ne construit que deux (`--all-features` et rien) : DEC-099 serait tenue sur le papier seulement |
| **Inscription au moment de l'édition de liens** (sections distribuées, constructeurs avant `main`) | aucune liste du tout | repose sur l'éditeur de liens et sur du code exécuté avant `main` : ordre non maîtrisé (contraire à EX-4), crate liée mais non référencée retirée par l'éditeur de liens selon la plateforme, `unsafe` dans les bibliothèques de ce genre ; rien de lisible par des données (EX-12) |
| **Bibliothèques dynamiques chargées par nom** | ajout sans relier le jeu | chargement d'une bibliothèque : `unsafe` ; comportement différent entre éditeur et jeu (`BLD-F11`) ; perte de l'optimisation à l'édition de liens. Le rechargement à chaud se conçoit en P7 |
| **Tout compiler, choisir à l'exécution** | le plus simple | contraire à DEC-101 : un module non choisi serait livré |
| **Un fichier de projet séparé qui liste les modules**, en plus de Cargo | lisible par l'auteur | deux listes à tenir d'accord ; les dépendances Cargo sont déjà des données, et les commandes `project.modules.*` les éditent |
| **Des phases de démarrage nommées** | éprouvées | c'est la forme qu'on dépasse (CL-10) : le graphe suffit et donne un ordre total |
| **Un allocateur de frame partagé avec verrou par arène** (`bumpalo-herd`, réserve de `bump-scope`) | durée de vie partagée toute faite | un verrou de la bibliothèque standard à chaque prise d'arène ; l'emprunt de l'étape donne la même garantie sans verrou (§6.1). Gardées comme témoins de mesure |
| **Une pile à marques** | familière | la libération dépend de l'ordre des marques ; en Rust, l'emprunt l'exprime mieux |
| **Comptage de références par bloc pour les données de frame** | durées qui se chevauchent entre threads | un atomique par allocation et par libération ; l'emplacement de frame (`FrameBuffer`) couvre le chevauchement entre étages sans compteur |
| **Suivi par étiquette dans l'allocateur global** | attribue chaque allocation | `unsafe` à nous (enveloppe de `GlobalAlloc`) et coût sur chaque allocation : le défaut `MEM-F5` ; inutile quand le chemin chaud n'alloue pas (§6.5) |
| **Types enveloppes autour de glam** | indépendance totale de l'API | des centaines de méthodes à réécrire, du temps de build ; la réexportation garde le choix réversible tant que les noms et méthodes employés existent dessous |
| **Une crate-frontière dédiée à l'allocateur de test** (DEC-076) | prévue par le brief | deux bibliothèques éprouvées le font sans `unsafe` de notre côté (§10) |
| **Source d'événements du système pour la pression** (`dispatch2`) | réaction immédiate | constructeur `unsafe` dans la version 0.3.1, gestionnaire sur un thread du système hors de l'ordonnanceur ; la lecture périodique, une fois par seconde, suffit à réagir avant l'alerte critique |
| **Forcer mimalloc à rendre (`mi_collect`) par une crate-frontière dès P1** | rendre tout de suite | appel C donc `unsafe` ; sa nécessité n'est pas établie (Q-A3) |
| **`tracing` comme journal du moteur** | standard de l'écosystème | formatage et allocations chez les abonnés courants, génériques lourds à la compilation ; un raccord froid suffit pour les bibliothèques tierces |
| **Noms internés insensibles à la casse, en double table** | comme chez Unreal | double mémoire et double recherche (`core-memoire-conteneurs.md` §12) ; normaliser à la surface suffit |

## 12. Plan de tests et de mesures

| Critère | Comment il est mesuré | Banc ou test | Seuil |
|---------|-----------------------|--------------|-------|
| `C-2` | allocateur de comptage installé dans le binaire de test (`counting`), fenêtre ouverte du début à la fin d'une frame de `p1-simulation` après échauffement (`AllocationWindow`), services de fond coupés par réglage ; mode diagnostic : un seul worker, l'ordonnanceur relève le compteur avant et après chaque tâche et nomme la tâche fautive | `bench/alloc-frame` (test bloquant + banc) | 0 allocation |
| coût nul des compteurs | le même test compte les opérations sur les compteurs d'étiquette pendant la frame | test | 0 |
| journal sans allocation | 10⁶ écritures depuis 8 threads dans la fenêtre | test | 0 allocation, aucune perte sous la capacité |
| `MEM-F6` à la compilation | une référence de `FrameScratch` qui survit à l'étape | test de compilation qui doit échouer | refusé |
| retour au système | allouer, libérer, `memory.trim`, puis `memory.status` | test | l'empreinte baisse de ce que les cibles disent avoir rendu, à la purge près |
| pression | `memory.pressure.simulate warning` | test | caches inscrits vidés ; événement émis |
| module éteint (DEC-101) | `module.disable` d'un module témoin, puis `memory.tags`, liste des systèmes | test | ses étiquettes à zéro, aucun système ordonnancé |
| module non choisi (DEC-101) | `p1-simulation` construit avec et sans un module ; `cargo xtask module-presence` lit la table des symboles du binaire en profil `profiling` (mêmes optimisations que `release`, symboles gardés) et cherche le nom de chaque crate de module | contrôle de `tools/check.sh` | aucun symbole d'un module non choisi ; au moins un de chaque module choisi |
| poids d'un module | taille de l'exécutable `release` de `p1-simulation` avec et sans le module | relevé du rapport de P1 ; la mesure officielle est en P7 (`bench/build-application`) | publié, pas de seuil |
| ordre de démarrage | modules témoins avec `requires` ; ordre relevé ; démarrage qui échoue au milieu | test | ordre topologique, départage par nom ; arrêt inverse exact ; échec : arrêt de ceux déjà démarrés |
| budget de démarrage (`modules-et-build` Q-7) | durée des étapes `declare` et `start` sur `p1-simulation` | banc annoncé `bench/demarrage` (une ligne JSON de l'exemple suffit en P1) | 20 ms proposés |
| EX-10 | `cargo xtask build-time` : froid, incrémental (`t3dd_engine`), socle (`--modified-crate t3dd_base --allow-dependents`), sans changement ; plus une charge qui relie `p1-simulation` | outillage de P0, rapport de P1 | proposés : C-1 < 5 s ; socle < 20 s ; sans changement < 0,5 s ; froid < 90 s (profil dev, machine au repos) — confirmés ou corrigés par la première mesure |
| maths | banc préparatoire | `bench/prep-maths` | règles de §3.11 |
| mémoire | banc préparatoire | `bench/prep-memoire` | règles de §6 et §10 |

**Bancs préparatoires demandés** (écrits par un agent de mesures, aucune logique du moteur,
aucun `unsafe`) : `bench/prep-maths/` et `bench/prep-memoire/`. La demande détaillée — boucles,
tailles, types, candidates avec versions et options, questions et règles de décision — est
remise à l'agent qui conduit le chantier avec ce design. Questions qui en attendent la
réponse : Q-M1 à Q-M6, Q-A1 à Q-A3, Q-B1 à Q-B3, Q-C1, Q-D1, Q-E1, Q-F1.

Tests unitaires : handles (génération retirée au bout du compteur), pools, `FrameBuffer`
(aucune opération ne libère), noms (concurrence, longueur), `StableId` (unicité sur 10⁷,
texte aller-retour), journal (perte comptée quand la file est pleine), tri des modules
(cycles refusés par `crate-graph`, départage déterministe).

Exemple : `examples/p1-simulation`, partagé par les designs de P1 ; ce design y apporte
l'installation de l'allocateur, la liste générée des modules, `memory.*`, `journal.*` et
`module.*`.

## 13. Écarts, risques, questions ouvertes

**Écarts au brief.**

- Trois crates de plus (`t3dd_collections`, `t3dd_journal`, `t3dd_module`) ; le journal
  quitte `t3dd_base` (§3.1). Coût : trois lignes de `tools/crates.tsv`, rien à l'exécution.
- Le brief admet une crate-frontière pour l'allocateur de test : ce design n'en demande pas
  (§10).
- `t3dd_engine` ne « rassemble » pas les crates du moteur : elle n'assemble que le socle et
  les modules que le jeu lui passe (DEC-101).

**Ce que P0 a confié à ce design (« Reçu de P0 »).**

| Reçu | Réponse |
|------|---------|
| ordre de démarrage tiré du graphe, arrêt inverse (EX-4) | §3.7 |
| hôte, phase, plateformes par données (EX-3) | §3.6 (pas de phase : le graphe) |
| dépendances publiques et privées (EX-2) | §3.6 (`public-deps`, contrôle de `crate-graph`) |
| mesure « socle » et seuils (EX-10) | §12 |
| contrôle « pas de script de build sans justification » (DEC-094) | §3.6 : clé `build-script` et contrôle de `crate-graph` ; aucune crate de ce design n'en a |
| option « enregistrer seulement quand un profileur est connecté » | **amendement de `docs/design/workspace.md`**, lot d'outillage : une feature `instrumentation-on-demand` de `t3dd_profiling`, qui implique `instrumentation` et active l'option `ondemand` du client Tracy ; elle compile sur les trois systèmes (DEC-099). Recommandation : la prendre pour les sessions longues (éditeur, jeu lancé à la main) ; garder l'enregistrement complet pour une capture qui part du démarrage (bancs instrumentés, exemple de P0) |

**Demandes à l'amendement de `docs/design/workspace.md`** (lot d'outillage de P1) : les
contrôles de §3.6 dans `crate-graph` ; `cargo xtask modules generate | check | catalog` ;
`cargo xtask module-presence` ; la feature `instrumentation-on-demand`.

**Risques.**

- Le contrat de §6.1 demande à `ordonnanceur.md` des tâches qui reçoivent un emprunt de
  l'arène de leur worker pour la durée d'une étape : si la bibliothèque de tâches retenue ne
  permet pas d'exprimer cette durée, l'arène de frame passe par une bibliothèque à verrou
  par prise d'arène (témoins de la partie B), avec un verrou par worker et par étape.
- La lecture de la pression par `sysctl` alloue quelques octets par lecture (lu dans la
  source de `sysctl` 0.7.1) : c'est un service hors de la frame, coupé pendant le test de
  C-2. Si `ordonnanceur.md` demande une crate-frontière pour les appels au système de macOS,
  une lecture sans allocation s'y ajoutera par amendement.
- La recherche par nom de crate dans les symboles dépend du schéma de décoration des noms
  du compilateur ; le contrôle vérifie d'abord qu'il trouve les modules **présents**, sinon
  il échoue au lieu de conclure à tort.
- Les chiffres par défaut marqués « à mesurer » (§9) se fixent sur `p1-simulation` ; ils
  changeront avec les vrais systèmes.

**Questions pour le mainteneur** (recommandation en premier) :

1. **La bibliothèque de maths de Trillion3D** : son manifeste déclare
   `PolyForm-Noncommercial-1.0.0`, absente de la liste blanche, et elle vit hors du dépôt.
   Si `prep-maths` la garde pour la voie exacte : (a) **recommandé** : vous la publiez sous
   MIT OR Apache-2.0, dans un dépôt git ou sur le registre, épinglée par version ou par
   commit, et seule `t3dd_math` en dépend ; (b) vous la versez dans ce dépôt comme une crate à
   nous, sous nos noms et nos règles de code ; (c) on s'en passe : glam `f64` là où la mesure
   le permet, et l'export vérifie ses conversions.
2. **« On doit être intelligent »** (DEC-101) : (a) **recommandé** : le moteur dit quels
   modules pris ne servent à rien et lequel manque quand une scène en a besoin
   (`project.modules.audit`, catalogue des modules, §3.10) ; (b) seulement le module
   manquant, au chargement d'une scène ; (c) rien de plus que le jeu par défaut.
3. **Le mécanisme des modules** (§3.6) : (a) **recommandé** : le jeu dépend des modules qu'il
   choisit et les passe à la façade, par une liste générée et versionnée ; (b) une feature
   Cargo par module sur la façade (§11).
4. **Trois crates de plus** dans le socle (§3.1) : (a) **recommandé** : les accepter ; (b) tout
   garder dans `t3dd_base`, au prix d'une recompilation « socle » plus longue et d'un lot
   unique.
5. **Les seuils d'EX-10** (§12) : (a) **recommandé** : les retenir comme proposés et les
   corriger au rapport de P1 sur la première mesure ; (b) n'en fixer qu'après la mesure.

À poser seulement selon les bancs : si mimalloc 3 ne rend pas 90 % de la mémoire libérée
dans son délai de purge (Q-A3), une crate-frontière pour forcer le retour ; si l'allocateur
du système égale mimalloc (Q-A1), garder ou non la dépendance imposée.

## 14. Découpage en lots

| Lot | Contenu | Fichiers possédés | Dépend de | Critère de fin |
|-----|---------|-------------------|-----------|----------------|
| L0 squelette | les trois crates nouvelles et les dépendances de ce design | `tools/crates.tsv`, `docs/architecture/crates.md` (généré), `crates/t3dd_collections/Cargo.toml`, `crates/t3dd_journal/Cargo.toml`, `crates/t3dd_module/Cargo.toml` et leurs `src/lib.rs` vides, la section « Foundation » de `[workspace.dependencies]` du `Cargo.toml` racine | design validé ; fait par l'agent qui conduit le chantier ou un implémenteur, avant les autres | `tools/check.sh` passe ; crates vides présentes |
| L1 base | handles, `StableId`, temps, erreurs | `crates/t3dd_base/**` | L0 | tests de §12 propres à la crate ; aucune dépendance tierce sauf `getrandom` |
| L2 maths | interface commune, nos types, lots | `crates/t3dd_math/**` | L0 ; réponses de `prep-maths` | règles de §3.11 appliquées ; tests d'exactitude |
| L3 mémoire | allocateur global, `FrameScratch`, `FrameBuffer`, `Pool`, étiquettes, pression, retour au système, option `counting` | `crates/t3dd_alloc/**` | L1 ; réponses de `prep-memoire` | tests de §12 propres à la crate ; C-2 de la crate seule |
| L4 collections | `FastMap`, noms internés, `BoundedQueue`, `InlineVec`, `BitSet`, `ContentHash` | `crates/t3dd_collections/**` | L1, L3 | tests ; zéro allocation de `BoundedQueue` |
| L5 journal | `journal!`, file, service, lecture | `crates/t3dd_journal/**` | L4 | test « journal sans allocation » |
| L6 modules | descripteurs, étapes, tri, allumage | `crates/t3dd_module/**` | L1 ; designs `ordonnanceur.md`, `ecs.md`, `frame.md`, `commandes.md`, `reglages.md` validés et leurs crates livrées | tests d'ordre, d'échec, de module éteint |
| L7 façade | `t3dd_engine`, commandes de ce design, branchement de `p1-simulation` sur l'allocateur et la liste des modules | `crates/t3dd_engine/**`, `examples/p1-simulation/src/engine_modules.rs` (généré) | L5, L6 ; l'exemple créé par le design qui le porte | C-2 sur `p1-simulation` ; `module-presence` |
| — outillage | contrôles de §3.6, `cargo xtask modules`, `module-presence`, feature `instrumentation-on-demand` | `xtask/**`, `crates/t3dd_profiling/**` | amendement validé de `docs/design/workspace.md` ; L0 | contrôles de §12 |

L1, L2 et (après L1) L3 partent en parallèle ; L4 attend L3, L5 attend L4. L6 et L7 attendent
les autres designs de P1. Aucun fichier n'appartient à deux lots ; le `Cargo.toml` racine et
`Cargo.lock` ne sont touchés que par L0, puis raccordés par l'agent qui conduit le chantier à
chaque fusion (DEC-082).

## 15. Amendements

Aucun : le design n'est pas validé.

## 16. Validation

> Réservé au mainteneur. Un agent ne remplit jamais ce bloc.

- Statut :
- Date :
- Décision et remarques :
