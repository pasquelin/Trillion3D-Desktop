# physique — 3. Architecture : crates, modules, interface du solveur, deux copies, régions, plateformes
Index : [physique](009-physique-sommaire-et-validation.md)

## 3. Architecture

### 3.1 Vue d'ensemble

La physique est un **module** du moteur (`physics`), fait de systèmes de l'ECS qui tournent dans le
graphe du pas de P1. Elle a trois couches :

1. **Ce que le jeu voit**, écrit par nous en Rust sûr : corps comme composants, porte des requêtes et
   son index, événements, filtrage, matériaux, rejeu par îlot, personnages, poupées, véhicules,
   destruction.
2. **L'interface du solveur** (`SolverBackend`), écrite par nous : ce que le module demande à un
   solveur de corps rigides, sans rien de plus.
3. **Le moteur physique** : le module Jolt du dépôt partagé avec le web (DEC-296, DEC-346), avec la
   rupture, la déformation et le mélange écrits dans ce dépôt. Une seule crate l'enveloppe,
   `t3dd_physics_backend`, la seule crate-frontière du sujet. Le banc `prep-physique-moteurs` en donne
   les chiffres.

```text
                  jeu, IA, son, caméra, animation, réseau, éditeur
                           │ actions datées │ lots de requêtes │ files d'événements
┌──────────────────────────▼────────────────▼──────────────────▼──────────────────┐
│ module physics (t3dd_physics) : déclaration, ordre des systèmes, commandes       │
│  bodies · query · events · rules · replay · character · ragdoll                  │
│  (ECS : copie « jeu » légère ; index à nous ; tables ; état du moteur au pas)   │
└──────────────────────────┬───────────────────────────────────────────────────────┘
                           │ SolverBackend (objet de trait, aucun générique)
┌──────────────────────────▼───────────────────────────────────────────────────────┐
│ t3dd_physics_backend : module Jolt partagé (copie « simulation » complète)       │
│  tâches → enfants du nœud ; arènes de t3dd_alloc ; aucun fil                     │
└──────────────────────────────────────────────────────────────────────────────────┘
modules au choix au-dessus : vehicle (t3dd_physics_vehicle), destruction (t3dd_physics_destruction)
cuisson hors du jeu : t3dd_physics_cook (sorte `physics` du cuiseur de P4)
```

### 3.2 Crates, couches et dépendances

Toutes en couche 4 (« Simulation et monde »), sauf la cuisson, appelée par le cuiseur (couche 5),
qu'elle sert depuis la couche 4. Aucun cycle. Aucune API publique générique entre crates.

| Crate | Rôle | Dépend de (moteur) | Module | Lot |
|-------|------|--------------------|--------|-----|
| `t3dd_physics_solver` | l'interface `SolverBackend`, ses types (corps, formes, entrées, sorties, filtres, états), et un **moteur d'essai** à nous (sphères et boîtes, sans rotation de contact) pour tester les couches du dessus sans le solveur retenu | `t3dd_base`, `t3dd_math`, `t3dd_alloc` | — | `physique-interface-solveur` |
| `t3dd_physics_backend` | le module Jolt du dépôt partagé derrière `SolverBackend`, avec sa rupture, sa déformation et son mélange ; adaptateur de tâches ; arènes ; la seule crate-frontière | `t3dd_physics_solver`, `t3dd_tasks`, `t3dd_alloc`, `t3dd_math` | — | `physique-pont-solveur` |
| `t3dd_physics_rules` | canaux, profils, réponses ; table de matériaux, combinaison, exceptions par paire, zones de surface ; implémente `ContactRules` de l'interface | `t3dd_physics_solver`, `t3dd_base`, `t3dd_math`, `t3dd_reflect`, `t3dd_ecs` (ressources prédites) | — | `physique-filtrage-et-materiaux` |
| `t3dd_physics_query` | index mixte par région, instantanés versionnés, porte des requêtes en lots, tri canonique | `t3dd_physics_solver`, `t3dd_physics_rules`, `t3dd_math`, `t3dd_tasks`, `t3dd_alloc`, `t3dd_collections` | — | `physique-index-et-requetes` |
| `t3dd_physics_events` | types d'événements, ensemble des paires, différence triée, test de balayage des capteurs | `t3dd_physics_solver`, `t3dd_physics_query`, `t3dd_ecs` | — | `physique-evenements-et-capteurs` |
| `t3dd_physics_bodies` | composants des corps, régions, échange par lots, sommeil, capacités, champ de hauteur, flottaison, liste des collisionneurs d'effets, systèmes du pas | toutes les crates ci-dessus, `t3dd_ecs`, `t3dd_frame`, `t3dd_settings`, `t3dd_command` | — | `physique-corps-et-pas` |
| `t3dd_physics_replay` | choix des îlots rejoués, corps suivis, état interne du moteur rangé chaque pas dans une ressource prédite du monde, empreinte du moteur dans un composant ; aucun historique à elle (DEC-345) | `t3dd_physics_solver`, `t3dd_physics_bodies`, `t3dd_ecs`, `t3dd_frame` | — | `physique-rejeu-par-ilot` |
| `t3dd_physics_character` | personnage rapide (requêtes, plans) et personnage simulé ; vitesse libre, contraintes composées, projection | `t3dd_physics_query`, `t3dd_physics_bodies`, `t3dd_ecs`, `t3dd_math` | — | `physique-personnages` |
| `t3dd_physics_ragdoll` | asset de ragdoll, création, pose cible, réglage des poids ; la rupture, la déformation et le mélange sont exécutés par le module Jolt partagé | `t3dd_physics_solver`, `t3dd_physics_bodies`, `t3dd_ecs` | — | `physique-poupees` |
| `t3dd_physics` | le module `physics` : déclaration, ordre des systèmes, démarrage et arrêt, table des commandes, réglages du module | toutes les crates `t3dd_physics_*` ci-dessus | `physics` | `physique-module` |
| `t3dd_physics_cook` | la sorte de cuisson `physics` (`CookKind` de la spec 018) : enveloppes, maillages, champs de hauteur, ragdolls, graphes de soutien, arbres de cellule | `t3dd_physics_solver`, `t3dd_physics_backend`, `t3dd_physics_rules` | — | `physique-cuisson` |
| `t3dd_physics_vehicle` | module `vehicle` : véhicules à lancers de formes | `t3dd_physics` et ses crates | `vehicle` | `physique-vehicules` |
| `t3dd_physics_destruction` | module `destruction` : graphe de soutien, cassure limitée, éclats | `t3dd_physics` et ses crates | `destruction` | `physique-destruction` |

La crate `t3dd_physics` existe déjà, vide (`crates/t3dd_physics`). Sa description et son design
changent dans `tools/crates.tsv` : « The `physics` module: declaration, step order, commands and
settings of the engine physics » ; design : ce fichier. Les autres crates sont nouvelles. Le lot
`physique-squelettes` les inscrit et les crée vides ; chaque lot de crate les reprend ensuite, un
seul à la fois (§14).

### 3.2.1 Pourquoi tant de crates

- **D14 et C-1.** Une crate par lot garde les recompilations locales : changer l'index ne recompile
  ni les poupées ni les véhicules.
- **Lots disjoints.** Un fichier n'a qu'un lot propriétaire ; une crate par lot évite qu'un `lib.rs`
  passe entre deux lots.
- **Le C++ du module partagé** ne touche que `t3dd_physics_backend` : nos couches se testent sans lui, sur le moteur d'essai.

### 3.3 L'interface du solveur

**Ce qu'elle est.** Un trait objet à nous, `SolverBackend`, dans `t3dd_physics_solver`. Le module ne
nomme jamais le solveur. Le trait ne porte que ce dont le module a besoin, en lots :

| Groupe | Ce que le module demande | Pourquoi en lot |
|--------|--------------------------|-----------------|
| monde | créer et détruire une **région** (un monde du solveur), avec ses capacités | une région par origine (§3.5) |
| entrée | appliquer un **lot d'entrée** trié : créations, destructions, formes, types, poses, vitesses, forces, impulsions, cibles cinématiques, réveils, liaisons, matériaux de contact | un seul passage par pas, ordre canonique |
| pas | avancer la région de `dt`, avec ses sous-pas, et des sous-pas en plus pour des îlots nommés ; tâches remises à l'adaptateur | aucune attente hors des enfants du nœud |
| sortie | rendre le **lot de sortie** : corps actifs (pose, vitesses), corps endormis et réveillés de ce pas, îlots actifs, paires de contacts nouvelles et finies avec leurs données, impulsions des liaisons | seuls les corps actifs |
| contacts | une fonction de combinaison pure (la table de matériaux) et un filtre de paires pur (le filtrage), que le solveur appelle depuis ses tâches | aucun rappel de jeu |
| formes | créer une forme depuis des données cuites ; tests de forme **purs** (rayon, balayage, recouvrement, point) sur une forme et une pose | l'index à nous fait la phase large ; le solveur fait la phase fine |
| état | sauver et restaurer l'état d'un ensemble de corps (filtre par corps), et calculer une empreinte | rejeu par îlot |
| terrain | remplacer une zone d'un champ de hauteur en place | terrain modifiable (P6) |
| diagnostic | compteurs : paires, contacts, capacités, débordements, coût par étape | `physics.status` |

**Ce qu'elle n'est pas.** Elle ne porte ni la requête de scène complète (l'index est à nous), ni les
événements (la différence triée est à nous), ni les matériaux (la table est à nous), ni les
personnages, ni les poupées, ni les véhicules. Ce qui est au-dessus du trait se teste avec le moteur d'essai,
sans la crate-frontière. Le trait ne promet aucun autre moteur que Jolt (DEC-296).

**Les tâches du solveur.** Le solveur reçoit un **adaptateur de tâches** à nous. Chaque tâche qu'il
crée devient un **enfant du nœud** qui l'appelle, une tâche à charge fixe de l'ordonnanceur
(`ordonnanceur.md` §3.7, seconde passe point 9). Une attente de barrière du solveur exécute des tâches
en attendant, comme l'ordonnanceur le permet à un participant. Aucun fil n'est créé. Pour Jolt :
l'interface de système de tâches de la bibliothèque, avec la création par lots de 5.7
(`JobSystem::CreateJobs`, changements d'interface du 2026-10-24) ; la concurrence maximale annoncée
est le nombre de participants de frame que l'ordonnanceur donne.

**L'allocateur temporaire.** Celui de `t3dd_alloc` (`crates/t3dd_alloc/src/arena.rs`) : chaque fil a
son `WorkerArena`, chaque tâche du moteur reçoit un prêt `TaskScratch`, rendu à la fin de l'étape
(`end_stage`). Aucune arène à nous. Le pont donne à Jolt un allocateur temporaire qui puise dans ce
prêt ; un dépassement suit la politique de l'arène (`ArenaPolicy`), compté, jamais une allocation
sur le tas dans le pas.

**Le moteur d'essai.** `t3dd_physics_solver` porte, sous l'option `testing`, un moteur minimal à
nous : sphères et boîtes alignées, intégration explicite, contacts sans frottement de rotation,
déterministe par construction. Il sert aux tests des couches du dessus (index, événements, rejeu,
personnages) sans la crate-frontière. Il n'entre dans aucun jeu livré (option de test seulement).

### 3.3.1 Ce que le banc mesure

Le moteur est fixé par DEC-296 et DEC-346 ; le banc `prep-physique-moteurs` **donne les chiffres**,
il ne choisit pas. Il mesure Jolt dans notre moteur, avec Rapier et PhysX en repère (Box3D hors du
choix, DEC-346), sur nos scènes :

- empilements stables longs, milliers de corps actifs, grand monde figé (10⁵ à 2·10⁶ fixes),
  ragdolls à moteurs, rafales de requêtes, détection continue ;
- montée de 1 à N cœurs **par notre ordonnanceur** (interface de tâches de Jolt) ;
- coût d'une sauvegarde et d'une restauration filtrées à 100 et 10 000 corps ;
- empreinte identique sur x86-64 et arm64, avec l'option de déterminisme ;
- les défauts à poser (itérations, sous-pas, capacités).

Ses chiffres fixent des défauts et publient l'écart à Rapier et à PhysX ; ils ne changent pas le
moteur.

### 3.4 Deux copies légères (DEC-330)

**La copie « jeu ».** Ce que le reste du moteur lit d'un corps tient dans l'ECS :

| Composant | Contenu | Taille | Classe | Écrit par |
|-----------|---------|-------:|--------|-----------|
| `Placement` (P1) | position `f64`, rotation, échelle | 56 o | prédit (P1) | `physics.collect` pour un dynamique actif |
| `BodyMotion` | vitesse linéaire et angulaire (`Vec3`, `Vec3`) | 24 o | prédit | `physics.collect` |
| `BodyAwake` | commutateur : éveillé | 1 bit | prédit | `physics.collect` |
| `BodyDesc` | type, formes (identifiants d'assets cuits), matériau, profil, qualité de mouvement, masse donnée ou déduite, axes bloqués, échelle de gravité | ≈ 32 o | auteur | le jeu, par commande ou par la scène |
| `BodyLink` | `BodyKey` : région, index et génération dans la copie de simulation | 8 o | exécution (`runtime`, `ecs.md` §3.5) | `physics.intake` |

Un corps actif écrit donc, par pas, `Placement` (56 octets) et `BodyMotion` (24 octets) : 80 octets
par corps actif et par pas. Un corps dynamique tient en tout environ 120 octets de données de jeu
(§6). Un corps endormi
n'écrit rien. Un corps fixe n'a ni `BodyMotion` ni `BodyAwake` : il n'a pas d'état de sommeil
(PHY-F16).

**La copie « simulation ».** L'état complet vit **une seule fois**, dans le solveur : masses,
inerties, formes, contacts, démarrage à chaud, liaisons. Les formes cuites sont partagées par
comptage dans la crate-frontière ; l'ECS ne tient que leurs identifiants d'assets.

**L'échange, par lots, sans verrou.**
- **Entrée** (début du pas, système `physics.intake`) : les lignes de `BodyDesc` écrites depuis le pas
  précédent, les lignes de `Placement` des corps fixes et cinématiques (marques de ligne de l'ECS), et
  les actions datées du pas
  (forces, impulsions, téléportations, cibles cinématiques, réveils), forment **un lot trié** par
  `BodyKey`, appliqué en un appel.
- **Sortie** (après le pas du solveur, système `physics.collect`) : la liste des corps actifs du
  solveur, triée par `BodyKey`, écrit `Placement`, `BodyMotion` et `BodyAwake` en lots parallèles par
  bloc de l'ECS.
- **Aucun verrou.** L'entrée et la sortie sont des nœuds du graphe ; l'ECS vérifie leurs emprunts sans
  attente ; le solveur n'est touché que par les nœuds de la physique, qui possèdent sa ressource
  (`SolverWorlds`) en écriture.

**Ce que gagne la copie légère.** Unreal copie, par corps et par propriété, formes, matériaux et
filtres dans ses deux copies (PHY-F6). Ici, une seule copie complète, et la copie de jeu ne porte que
ce que le jeu lit. Mesure : `bench/physique-memoire` (octets par corps, 10⁵ corps, actifs et
endormis, face à Unreal sur la même scène).

### 3.4.1 Les sortes de corps

| Sorte (`BodyKind`) | Bouge ? | Poussé ? | Sommeil | Écrit par |
|--------------------|---------|----------|---------|-----------|
| `Static` | non | non | aucun | commande datée (téléportation rare) ; reconstruit sa feuille d'index fixe |
| `Kinematic` | par cible | non | aucun | `target_pose` datée : vitesse déduite ; `pose` : téléportation, vitesses nulles (EX-10) |
| `Dynamic` | simulé | oui | oui, par îlot | le solveur ; le jeu par forces, impulsions, vitesses, téléportation datées |
| `Sensor` | comme son support (fixe ou cinématique) | non | aucun (un capteur ne dort jamais) | comme son support |

### 3.4.2 L'ordre du jeu prime

Au même pas, une écriture datée du jeu (vitesse, réveil, sommeil forcé, type) est appliquée
**après** l'état que le solveur a laissé au pas précédent, et **avant** le pas. Le solveur ne peut
donc pas la défaire dans l'intervalle (EX-9). Une mise en sommeil forcée d'un corps que d'autres
touchent réveille ou endort tout l'îlot, selon la règle du solveur, et le résultat se lit au pas
suivant.

### 3.4.3 Identifiant d'un corps

`BodyKey` : région (8 bits), index (24 bits), génération (32 bits), sur 64 bits. L'index est un rang
dans la table de la région, donné dans l'ordre canonique (§3.12.2) ; la génération avance à chaque
réemploi. Un `BodyKey` périmé est refusé (`physics.body_unknown`). Le solveur reçoit l'index comme
identifiant imposé quand il le permet (Jolt : création avec identifiant imposé, spec flux F
point 11), sinon le pont tient une table de correspondance triée.

### 3.4.4 Qui peut déplacer un corps simulé (DEC-330, Q-11)

Seules trois sources écrivent la pose d'un corps dynamique : une **téléportation** du jeu, une
**correction réseau** (P9), un **outil de l'éditeur**. Les trois passent par une action datée
(`physics.body.set { pose, target_tick }`). La téléportation met les vitesses à zéro sauf si elles
sont données, et publie le drapeau de téléportation de `frame.md` §3.9 (aucun glissé à l'écran).

**Une écriture de `Placement` sans action datée, sur un corps dynamique.** Un autre système peut
écrire `Placement` (le type appartient à P1). `physics.intake` voit la ligne marquée sans action datée
correspondante : il ne la transmet pas au moteur, la compte (`physics.write_not_dated`, journal,
`physics.status`), et demande la réécriture de la pose du moteur pour ce corps ; `physics.collect` la
réécrit au même pas, même si le corps dort. L'écriture est donc défaite au pas où elle a lieu, de
la même façon sur toute machine. Test : `undated_placement_write_is_undone`.

**L'exception du monde `view`.** Un monde `view` (éditeur à l'arrêt, aperçu) n'a ni actions de jeu
ni rejeu (`frame.md` §3.15) : une datation n'y a pas de sens. Une édition y passe par le document de
scène, annulable par la scène (`scene.md`), et `physics.intake` l'applique comme une téléportation.

### 3.5 Régions de simulation : 32 bits dedans, 64 bits pour les placer (DEC-330)

**La règle.** Le solveur calcule en `f32`. Une **région** est un monde du solveur avec une origine
`f64`. Tout corps d'une région a sa pose en `f32` relative à cette origine. La position canonique
reste en `f64` dans l'ECS (`WorldPosition`). DEC-330 dit « nombres 32 bits dans chaque cellule,
64 bits pour placer les cellules » ; une région rassemble les cellules actives voisines sous une seule
origine, pour que deux corps de deux cellules voisines se heurtent dans le même repère.

**La taille d'une région.** Son rayon vient d'une règle de précision, jamais d'une valeur supposée :
le pas d'un `f32` au bord doit rester sous `physics.region.max_ulp_m` (0,5 mm par défaut), soit
4 096 m (2¹² m, où le pas d'un `f32` vaut 2¹²⁻²³ m ≈ 0,49 mm). Jolt annonce un comportement correct
jusqu'à environ 5 km en simple précision (spec flux F point 12). La portée réelle se mesure par
`prep-physique-cellules` (10, 100, 1 000 km).

**Plusieurs régions.** Deux groupes d'activité éloignés (deux joueurs à 100 km, un serveur de grand
monde) font deux régions, simulées **en parallèle** comme deux enfants du nœud du solveur. C'est
aussi la voie de montée au-delà de 16 cœurs que l'étude recommande (étude `004-…` §2.7 : le gain de
Jolt plafonne vers 16 cœurs sur un seul monde).

**Naissance, fusion, déplacement, toujours datés.**
- Une région naît quand une cellule active est à plus de `radius_m − merge_margin_m` de toute origine.
- Deux régions fusionnent quand leurs zones actives se rapprochent à moins de `merge_margin_m` : les
  corps de la plus petite passent dans la plus grande, au même pas, dans l'ordre canonique.
- Une région déplace son origine (`physics.region.set`, ou d'elle-même quand son centre d'activité
  s'écarte de plus d'un quart du rayon) : toutes ses poses sont réécrites au même pas.
- Chaque changement est une action datée produite par un système prédit : le rejeu le refait au même
  pas, sur toute machine.

**Unreal fait** un seul solveur par monde, en double précision pour les positions, et rien pour le
très grand monde (PHY-F28 vu chez Jolt). **Nous faisons** des régions `f32` placées en `f64`, en
parallèle. **Gain attendu** : précision bornée partout, montée en cœurs par régions. **Banc** :
`prep-physique-cellules`, `prep-physique-scaling`.

### 3.5.1 Ce que la région ne fait pas

- Elle ne partage aucun corps avec une autre (un corps appartient à une région).
- Une requête qui traverse deux régions est coupée par la porte en deux sous-requêtes, résultats
  fusionnés et triés (§3.8).
- Une liaison entre deux corps de deux régions est refusée ; les régions fusionnent d'abord.

### 3.6 Module au choix, machines, plateformes

#### 3.6.1 Module au choix ou socle (DEC-101)

| Module | Pris par défaut ? | Actif par défaut ? | Pourquoi | Ce qu'il requiert |
|--------|:---:|:---:|----------|-------------------|
| `physics` | oui | oui | un nouveau jeu en a presque toujours besoin (`core.md` §3.2) | — |
| `vehicle` | oui | **non** (DEC-176) | un choix de jeu | `physics` |
| `destruction` | oui | **non** | un choix de jeu | `physics` |
| `cloth`, `fluids` | oui | non | effets, P6 ; contrat ici | `physics` |

**Quand le projet ne prend pas `physics`** : ses composants, réglages et commandes n'existent pas
(`core.md` §3.2). Une scène qui nomme `physics.body_desc` se charge avec le composant « absent » de
`ecs.md` (la donnée gardée, non projetée) et le dit à l'ouverture. Les modules `vehicle`,
`destruction`, `cloth` et `fluids` sont refusés à la prise sans `physics` (`requires`).

**Pris mais éteint pendant le jeu** (`module.disable physics`) : ses systèmes ne sont plus dans le
graphe ; aucun pas du solveur, aucune requête servie (la porte rend `physics.disabled`). Coût : rien.
Test : `physics_off_costs_nothing`.

**Ce que pèse le module dans un jeu livré** : mesuré par `bench/session-solo` de P1 (taille du
binaire avec et sans `physics`) ; la crate-frontière éventuelle compte à part.

#### 3.6.2 Très petite et très grosse machine (DEC-105, DEC-141, DEC-148)

Aucun trait de machine n'est supposé : cœurs, caches, pages, mémoire et capacités vectorielles se
lisent au démarrage par `t3dd_topology` et `t3dd_alloc`.

| Ressource | Très petite machine (1 à 4 cœurs, un niveau, pages de 4 Kio, peu de mémoire) | Très grosse machine (beaucoup de cœurs, plusieurs nœuds, plusieurs GPU) | Comment la physique monte |
|-----------|-----------------------|------------------------|---------------------------|
| cœurs | un seul participant : le solveur tourne en série, les lots de requêtes aussi ; même résultat, au bit près | les enfants du nœud se répartissent par domaine de cache ; plusieurs régions en parallèle | nombre de tâches du solveur et de lots lu de l'ordonnanceur, jamais écrit |
| mémoire | capacités `auto` déduites du contenu ; budget de poupées et de débris plus bas par niveau | capacités plus hautes, mêmes règles | réglages `auto` et valeurs par niveau |
| caches | arbres d'index en nœuds de 64 octets alignés sur la ligne lue | idem ; les nœuds d'un arbre restent dans un domaine | taille de nœud de l'index lue sur la ligne de cache |
| vecteurs | les tests de l'index passent par les séries de `t3dd_math`, quelle que soit la largeur | idem | largeur fixée à la compilation sous `deterministic` (`core.md`) |
| GPU | aucun calcul libre : effets en repli processeur, visibles | un GPU de calcul : effets dessus ; plusieurs GPU : aucun usage physique (étude `006-…` §4) | répartiteur de DEC-173 |
| cadence d'écran | rien ne dépend de l'écran : le pas est celui de la piste | idem, jusqu'à 480 Hz d'affichage | interpolation de P1 |

Les chiffres de la machine de mesure (MacBook Pro M2 Max) ne paraissent que comme exemples de ce
que la règle donne.

#### 3.6.3 Table des chemins (DEC-142, DEC-148)

| Capacité demandée | Windows et Xbox (D3D12) | Linux et Android (Vulkan) | macOS, iOS et iPadOS (Metal) | PlayStation | Autres (Web) | Chemin de repli | État |
|-------------------|-------------------------|---------------------------|------------------------------|-------------|--------|-----------------|------|
| moteur physique sur le processeur | module Jolt partagé, x86-64 et arm64 | idem | idem, arm64 | module Jolt partagé (port de Jolt sous accord), kit non vérifié | chemin 1 : solveur du moteur web ; chemin 2 : notre module monofil | — | arm64 macOS mesuré ici ; le reste conçu sans être mesuré |
| tâches fournies par l'application | ordonnanceur | ordonnanceur | ordonnanceur | ordonnanceur | page sans mémoire partagée : monofil | exécution en série, même résultat | mesuré ici |
| déterminisme entre architectures | option de compilation | idem | idem | idem, kit non vérifié | WASM : vérifié par Jolt 5.1 (étude `004-…` §2.6) | « même binaire » | CI x86-64 et arm64 |
| largeur vectorielle de l'index | SSE2, AVX2 | NEON (Android arm64), SSE2 | NEON | kit non vérifié | WASM SIMD | scalaire | mesuré ici (NEON) |
| effets sur GPU (tissu, cheveux, fluides, débris) | calcul D3D12 | calcul Vulkan | calcul Metal | kit non vérifié | WebGPU (chemin 2) | processeur à budget réduit, visible | conçu sans être mesuré (P6) |
| corps de jeu sur GPU | exclu (DEC-174) | exclu | exclu | exclu | exclu | — | — |
| plusieurs GPU | aucun usage physique | idem | idem | idem | — | — | — |
| mémoire unifiée | non supposée : la liste des collisionneurs d'effets est copiée par le chemin de P2 | idem | idem | idem | idem | — | conçu |

Une fonction que le matériel ne porte pas est **bloquée et visible** (module bloqué de `core.md`),
jamais absente : un effet sur GPU sans calcul libre tourne en repli processeur, et `physics.status`
le dit.

#### 3.6.4 Ordre des couches dans le pas, vu de haut

Le détail est dans la partie 012. En une ligne : entrée datée → personnages et cinématiques →
solveur, région par région en parallèle → test de balayage des capteurs → sortie vers l'ECS →
événements triés → publication de l'index → état interne du moteur rangé dans le monde (sous l'option `rollback`). La
publication des transformations et l'interpolation suivent, par P1.

#### 3.6.5 Ce que ce découpage garantit

- **Le C++ du module Jolt partagé** est dans `t3dd_physics_backend` seul ; la sorte de cuisson l'appelle par cette crate.
- **Un jeu sans véhicules ni destruction** ne paie rien pour eux (modules éteints).
- **Un serveur** n'a ni dessin, ni effets sur GPU, ni éditeur : ces chemins sont dans des modules ou
  des crates que son hôte ne prend pas.
- **Un jeu solo sans réseau** n'a ni état du moteur rangé par pas ni rejeu : la crate `t3dd_physics_replay`
  n'agit que sous l'option `rollback` de P1, et son système n'est pas dans le graphe sans elle.
