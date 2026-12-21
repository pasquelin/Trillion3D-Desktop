# physique — 3. Architecture : la bibliothèque partagée, crates, deux copies, régions, plateformes
Index : [physique](009-physique-sommaire-et-validation.md)

## 3. Architecture

### 3.1 Vue d'ensemble : la bibliothèque fait la physique, le moteur Rust fait la couche ECS

**La règle (DEC-296, DEC-346, demande du mainteneur du 2026-12-18).** La physique du jeu est la
bibliothèque **Trillion3D-Physics** (dépôt `../Trillion3D-Physics`, MIT), le module Jolt partagé avec
le moteur web. Elle est lue ici sans être modifiée. Ce qui lui manque s'ajoute **dans son dépôt**
(demandes : §13.3 de la partie 018). Le moteur Rust garde seulement :

1. la **couche ECS** : composants, actions datées, ressources prédites, files d'événements ;
2. l'**ordre dans le pas** : quand écrire les mots de commande, quand appeler `jolt_step`, quand lire ;
3. les **commandes et réglages** (DEC-310 : tout pilotable, tout réglable) ;
4. ce qui est **prouvé meilleur** qu'elle, avec un chiffre et une source. À ce jour : rien ; chaque
   ligne « faire à côté » de la table ci-dessous attend sa preuve, sinon elle devient une demande.

**Ce qu'est la bibliothèque** (lue le 2026-12-18 : `README.md`, `AGENTS.md`, `CMakeLists.txt`,
`src/`, `cook/`). Jolt épinglé en sous-module et jamais modifié (règle 7 de son `AGENTS.md`), sous une
interface C plate et par lots. Un appel `jolt_step` par pas fixe lit un tampon de mots de commande,
écrit un tampon de poses et un tampon d'événements (le module du monde, le protocole de commandes,
le module des poses). Elle se construit en WebAssembly pour le web et en bibliothèque statique
`trillion3dPhysics` pour le natif ; `joltCook` sert la cuisson (la cuisson native).

#### 3.1.1 Fonction par fonction : bibliothèque, spec 027, décision

Les renvois « spec avant » visent le texte de cette spec avant l'alignement (version du 2026-12-18) ;
les renvois « spec après » visent ce texte.

| Fonction | La bibliothèque fait (fichier) | La spec 027 faisait (avant) | Décision | Spec après |
|----------|--------------------------------|-----------------------------|----------|------------|
| entrée du pas | mots de commande par lots : ajout, retrait, téléportation, cible cinématique, vitesses, impulsions, réveil, gravité, drapeaux, matériau (le protocole de commandes, la disposition des mots) | lot d'entrée trié passé à `SolverBackend` (012:33-52, 011:73-112) | **réutiliser** : `physics.intake` écrit les mots, triés par `BodyKey` | §3.7.2 |
| sortie du pas | poses des seuls corps qui bougent, une dernière au sommeil (bit `ASLEEP_BIT`) (le module des poses) | lot de sortie des corps actifs (012:114-127) | **réutiliser** : `physics.collect` lit le tampon de poses | §3.7.6 |
| pas | `jolt_step` : commandes, personnage, véhicules, poupées, `PhysicsSystem::Update`, contacts, ruptures, écriture (le module du monde) | pas par région derrière le trait (012:62-93) | **réutiliser** ; **compléter** : plusieurs mondes, sous-pas réglables, tâches de notre ordonnanceur | §3.7.4 |
| interface du moteur | l'interface C elle-même | trait `SolverBackend` et moteur d'essai en Rust (011:73-112) | **retirer** le trait et le moteur d'essai : un second moteur doublerait la bibliothèque | §3.3 |
| index des requêtes | phase large de Jolt (arbre quaternaire de boîtes, `QuadTree`), deux couches : fixe et mobile (le module du monde, `BroadPhaseLayers`) | arbre mixte à nous par région, instantanés versionnés (013:53-153) | **réutiliser** l'arbre de Jolt ; **compléter** : une seule couche de phase large (brevet, §3.8.2) | §3.8 |
| requêtes | rayons et balayages par lots (`jolt_cast`, le module des formes restaurées et des lancers) ; recouvrements un par un (`jolt_overlap`, le module des recouvrements) ; listes d'ignorance | porte, tâches, phase fine par tests purs (013:154-175) | **réutiliser** ; **compléter** : recouvrements par lots, tous les contacts, réponses en parallèle sur nos tâches ; la porte Rust garde lots, budget, moment, tri | §3.8 |
| filtres | canaux (64), « ce qu'un corps arrête et ce qu'il sent », la plus faible des deux réponses, table de paires (le module des filtres, le module des filtres) | canaux, profils, trois réponses, table de 2 bits (014:135-151) | **réutiliser** : un profil = un filtre de la bibliothèque (`FILTER`) ; `block`, `report`, `ignore` = `Stop`, `Sense`, `Ignore` | §3.10.1 |
| événements | entrée et sortie par paire, rejouées après `Update` dans l'ordre des clés de paire, quel que soit le nombre de fils ; une sortie n'est jamais perdue (le module des contacts, l'index des paires) | tampons par tâche, tri par base, ensemble des paires dans la photo (014:33-55) | **réutiliser** ; le Rust traduit les identifiants et range les files ; **compléter** : champs du contact, contact continu et choc sur demande, ensemble des paires dans l'état sauvé | §3.9 |
| capteurs, corps rapides | capteurs par filtre `Sense`, drapeau `CCD` (balayage linéaire) (la disposition des mots) | test de balayage contre la catégorie capteur de l'index à nous (014:185-213) | **réutiliser** les balayages par lots, canal cherché = capteurs ; le système Rust ne garde que la règle | §3.10.4 |
| matériaux | frottement et rebond par corps et par couche de terrain, moyenne des deux (le module du monde, le module du terrain) | table à identifiants, moyenne pondérée, modes, exceptions par paire (014:227-307) | **compléter** dans la bibliothèque : table d'identifiants, modes et exceptions lus par sa fonction de combinaison ; le Rust tient la table comme réglage et l'envoie | §3.11 |
| personnage rapide | `CharacterVirtual` de Jolt : glisse, marches, pentes, porté, pousse avec une force bornée, s'accroupit ; **un seul** par monde (le module du personnage) | contrôleur à nous par lots de balayages et projection sur des contraintes (016:80-115) | **compléter** dans la bibliothèque : N personnages, en tâches, état sauvé ; le Rust garde l'état ECS, la vitesse libre et les contraintes du jeu (DEC-362) | §3.13 |
| personnage simulé | corps dynamique, vitesses et impulsions (le protocole de commandes) | capsule dynamique à rotation bloquée (016:117-124) | **réutiliser** ; **compléter** : axes de rotation bloqués à l'ajout | §3.13.4 |
| liaisons | contraintes de Jolt, limites, ressorts, moteurs, rupture par force, liaison de chemin (le module des liaisons, la liaison de chemin) | liaisons par le lot d'entrée, rupture « dans le dépôt partagé » (012:232-270) | **réutiliser** | §3.7.12 |
| poupées actives | poupée de Jolt, pilotage par partie (force du muscle, tenue), pose cible, réflexes : équilibre, appui, chute, relevé, saisie, visée, coups, cassure et arrachement des liaisons (les modules des poupées) | `RagdollTargets`, profils par partie, `RagdollBlendedPose`, formes de combat (016:157-246) | **réutiliser** ; le Rust garde l'asset, les profils nommés traduits en mots `RAGDOLL_DRIVE`, les composants ECS ; réflexes dans la bibliothèque (DEC-362) | §3.14 |
| véhicules | contrainte de véhicule de Jolt : roues, chenilles, moto, moteur, boîte, différentiels (le module des véhicules, le module des véhicules) | véhicules à nous par la porte des requêtes (016:248-270) | **réutiliser** ; le module `vehicle` Rust garde composants, commandes, réglages | §3.15 |
| flottaison | volume immergé exact par morceau, plans d'eau par morceau, boue (le module de flottaison, le module de flottaison, le module de flottaison) | flottaison par la sortie du moteur (016:324-337) | **réutiliser** ; l'eau de P6 donne la hauteur par le modèle de vagues | §3.18 |
| terrain | champs de hauteur réécrits par zone, matériau par carré, trous (le module du terrain) | champ de hauteur cuit, `physics.heightfield.set` (016:312-323) | **réutiliser** | §3.18 |
| corps mous | tissus, cordes, volumes bornés (le module des corps mous) | effets sur GPU seulement (016:296-311) | **réutiliser** pour les corps mous de jeu ; les effets cosmétiques restent sur GPU (DEC-174) | §3.17 |
| cuisson | maillages, enveloppes, corps mous cuits dans l'état binaire de Jolt, restaurés sans arbre ni enveloppe (la cuisson native, l'état binaire cuit, le module des formes restaurées et des lancers) | sorte `physics` : `shape`, `cell_leaves`, `ragdoll`, `support_graph` (017:18-58) | **réutiliser** `joltCook` pour `shape` ; retirer `cell_leaves` (plus d'index à nous) ; garder `ragdoll` et `support_graph` (données à nous) | §3.19 |
| sauvegarde d'état | `SaveState` et `RestoreState` de Jolt, corps et véhicules listés, état global, sans contacts (le module de passation d'état) | sauvegarde filtrée par îlot, `SolverState` (015:83-131, 015:242-253) | **compléter** : sauvegarde filtrée avec contacts et liaisons, îlots rendus, poupées, personnages, paires | §3.12 |
| déterminisme | non activé : `CROSS_PLATFORM_DETERMINISTIC` reste à `OFF` (`CMakeLists.txt`) | option de déterminisme dans les modules qui prédisent (015:11-38) | **compléter** : option de construction, calculs de la bibliothèque sans `std::cos` ni `std::asin` sur le chemin prédit | §3.12.1 |
| gel hors de vue | corps au-delà de la portée gelés, décoratifs simulés en vue seulement (le module des poses) | — | **compléter** : interrupteur par corps pour les corps prédits (le résultat ne doit pas dépendre de la vue d'une machine) | §3.12.1 |
| fils | réserve de fils de Jolt dans la bibliothèque (`BoundedPool`, le module du monde) | adaptateur de tâches, aucun fil (011:98-104) | **compléter** : un système de tâches fourni par l'appelant | §3.3 |
| destruction d'objets | aucune (seules les liaisons des poupées cassent) | graphe de soutien, cassure par plans (016:272-295) | **faire à côté**, en Rust : logique de jeu sur données cuites, qui crée et retire des corps par commandes ; ne double rien | §3.16 |
| rejeu par îlot | aucun | choix des îlots, corps suivis (015:83-131) | **faire à côté**, en Rust : c'est la couche ECS (photo, actions datées) ; les moyens viennent de la bibliothèque | §3.12.4 |

**Bilan.** Sur 25 fonctions : 16 réutilisées (dont 5 avec un complément), 6 complétées dans la
bibliothèque, 1 retirée (le trait et son moteur d'essai), 2 gardées en Rust parce qu'elles sont de la
couche ECS ou du jeu. Aucune n'est gardée en
Rust « parce que meilleure » : aucune preuve chiffrée ne le montre aujourd'hui.

#### 3.1.2 Les couches

```text
                  jeu, IA, son, caméra, animation, réseau, éditeur
                           │ actions datées │ lots de requêtes │ files d'événements
┌──────────────────────────▼────────────────▼──────────────────▼──────────────────┐
│ module physics (t3dd_physics) et ses crates Rust : composants, ordre dans le pas, │
│ commandes, réglages, porte des requêtes, rejeu par îlot, destruction             │
└──────────────────────────┬───────────────────────────────────────────────────────┘
                           │ mots de commande, poses, événements, lots de requêtes
┌──────────────────────────▼───────────────────────────────────────────────────────┐
│ t3dd_physics_backend : enveloppe sûre de l'interface C (seule crate-frontière)  │
├──────────────────────────────────────────────────────────────────────────────────┤
│ Trillion3D-Physics (trillion3dPhysics, joltCook) → Jolt épinglé                  │
└──────────────────────────────────────────────────────────────────────────────────┘
```

### 3.2 Crates, couches et dépendances

Toutes en couche 4 (« Simulation et monde »), sauf la cuisson, appelée par le cuiseur (couche 5),
qu'elle sert depuis la couche 4. Aucun cycle. Aucune API publique générique entre crates.

| Crate | Rôle | Dépend de (moteur) | Module | Lot |
|-------|------|--------------------|--------|-----|
| `t3dd_physics_backend` | enveloppe sûre de l'interface C de `trillion3dPhysics` et de `joltCook` : écriture des mots, lecture des poses et des événements, lots de requêtes, personnages, poupées, véhicules, sauvegarde d'état ; liaison de la bibliothèque statique ; la seule crate-frontière | `t3dd_base`, `t3dd_math`, `t3dd_alloc`, `t3dd_tasks` | — | `physique-pont-bibliotheque` |
| `t3dd_physics_rules` | canaux, profils traduits en filtres de la bibliothèque ; table de matériaux (données et réglages) envoyée à la bibliothèque | `t3dd_physics_backend`, `t3dd_base`, `t3dd_math`, `t3dd_reflect`, `t3dd_ecs` | — | `physique-filtrage-et-materiaux` |
| `t3dd_physics_query` | porte des requêtes : lots, budget, moment de lecture, découpe par région, tri canonique ; requêtes au pas passé | `t3dd_physics_backend`, `t3dd_physics_rules`, `t3dd_math`, `t3dd_tasks`, `t3dd_alloc` | — | `physique-requetes` |
| `t3dd_physics_events` | types d'événements de l'ECS, traduction des événements de la bibliothèque, règle des corps rapides et des capteurs | `t3dd_physics_backend`, `t3dd_physics_query`, `t3dd_ecs` | — | `physique-evenements-et-capteurs` |
| `t3dd_physics_bodies` | composants des corps, régions (une par monde de la bibliothèque), écriture des mots, lecture des poses, sommeil, capacités, terrain, flottaison, systèmes du pas | toutes les crates ci-dessus, `t3dd_ecs`, `t3dd_frame`, `t3dd_settings`, `t3dd_command` | — | `physique-corps-et-pas` |
| `t3dd_physics_replay` | choix des îlots rejoués, corps suivis, état de la bibliothèque rangé chaque pas dans une ressource prédite, empreinte | `t3dd_physics_backend`, `t3dd_physics_bodies`, `t3dd_ecs`, `t3dd_frame` | — | `physique-rejeu-par-ilot` |
| `t3dd_physics_character` | état ECS des personnages, vitesse libre, contraintes du jeu, mots `CHARACTER_*` ; le contact avec le monde est à la bibliothèque | `t3dd_physics_backend`, `t3dd_physics_bodies`, `t3dd_ecs`, `t3dd_math` | — | `physique-personnages` |
| `t3dd_physics_ragdoll` | asset de poupée, profils nommés traduits en mots `RAGDOLL_*`, composants ECS | `t3dd_physics_backend`, `t3dd_physics_bodies`, `t3dd_ecs` | — | `physique-poupees` |
| `t3dd_physics` | le module `physics` : déclaration, ordre des systèmes, commandes, réglages ; définit `CombatBones` (DEC-360) | toutes les crates `t3dd_physics_*` ci-dessus | `physics` | `physique-module` |
| `t3dd_physics_cook` | la sorte de cuisson `physics` (`CookKind` de la spec 018) : appelle `joltCook` par le pont ; cuit aussi les assets de poupée et les graphes de soutien | `t3dd_physics_backend`, `t3dd_physics_rules` | — | `physique-cuisson` |
| `t3dd_physics_vehicle` | module `vehicle` : composants, commandes, réglages ; mots `VEHICLE*` et `DRIVE` | `t3dd_physics` et ses crates | `vehicle` | `physique-vehicules` |
| `t3dd_physics_destruction` | module `destruction` : graphe de soutien, cassure limitée, éclats créés par commandes | `t3dd_physics` et ses crates | `destruction` | `physique-destruction` |

La crate `t3dd_physics` existe déjà, vide (`crates/t3dd_physics`). Sa description et son design
changent dans `tools/crates.tsv` : « The `physics` module: declaration, step order, commands and
settings of the engine physics » ; design : ce fichier. Les onze autres crates sont nouvelles. Le lot
`physique-squelettes` les inscrit et les crée vides ; chaque lot de crate les reprend ensuite, un
seul à la fois (§14). `t3dd_physics_solver` n'existe plus.

### 3.2.1 Pourquoi ces crates

- **D14 et C-1.** Une crate par lot garde les recompilations locales.
- **Lots disjoints.** Un fichier n'a qu'un lot propriétaire.
- **Le C et le C++** ne touchent que `t3dd_physics_backend`. Les crates du dessus ne voient que des
  types Rust sûrs.

### 3.3 Le pont vers la bibliothèque

**Ce qu'il est.** `t3dd_physics_backend` lie `trillion3dPhysics` (bibliothèque statique, construite
par CMake depuis le dépôt partagé, version épinglée) et, sous l'option `cook`, `joltCook`. Il expose
des types Rust sûrs, sans générique public :

| Groupe | Fonctions C de la bibliothèque | Ce que le pont offre |
|--------|--------------------------------|----------------------|
| monde | `jolt_init`, réglages vivants (`jolt_fixed_step`, `jolt_restitution`, `jolt_penetration_slop`, `jolt_concurrency`) | `World::create`, une par région (demande D-1) |
| pas | `jolt_buffer`, `jolt_step`, `jolt_event_count`, `jolt_update_error`, `jolt_refused*`, `jolt_diverged*` | `CommandWriter` (mots triés), `PoseReader`, `EventReader`, rapport du pas |
| requêtes | `jolt_cast_buffer`, `jolt_cast`, `jolt_ignore_set`, `jolt_overlap*` | `QueryBatch` en colonnes, réponses dans l'ordre des requêtes |
| personnages, poupées, véhicules, corps mous | `jolt_character`, `jolt_ragdolls`, `jolt_ragdoll_words`, `jolt_vehicles`, `jolt_vehicle_words`, `jolt_soft*` | lecteurs d'état par tranche |
| flottaison | `jolt_water_query`, `jolt_water_pieces`, `jolt_wave_buffer`, `jolt_water_planes` | lot de flottaison |
| état | `jolt_carry_*` aujourd'hui ; la sauvegarde filtrée demandée (D-5) | `save_bodies`, `restore_bodies`, empreinte |
| cuisson | fonctions de la cuisson native | octets cuits, erreur dite |
| contrôle | `jolt_layout_digest` | refus d'une bibliothèque dont la disposition des mots n'est pas la nôtre |

**La disposition des mots.** Elle est écrite par le moteur web (`layout.ts`, imprimée dans
la disposition des mots), jamais dans la bibliothèque. Le pont lit `jolt_layout_digest` au démarrage et refuse
une bibliothèque dont l'empreinte diffère de celle qu'il connaît (`physics.layout_mismatch`). Le
pont génère ses constantes de mots depuis la disposition des mots au moment de la construction (script Rust de
construction), jamais à la main.

**Les tâches.** Aujourd'hui la bibliothèque crée sa propre réserve de fils (`BoundedPool`). Le moteur
interdit à la physique de créer un fil (`physics_creates_no_thread`). Demande D-2 : `jolt_init` reçoit
un système de tâches de l'appelant (fonctions C de création, de barrière, d'attente). Le pont y branche
l'adaptateur vers notre ordonnanceur : chaque tâche de Jolt devient un **enfant du nœud** qui appelle
`jolt_step` (`ordonnanceur.md` §3.7). Jusqu'à la demande servie, le lot du pont ne fusionne pas.

**L'allocateur temporaire.** Celui de `t3dd_alloc` (`crates/t3dd_alloc/src/arena.rs`) : `WorkerArena`
par fil, prêt `TaskScratch` par tâche. Demande D-2 aussi : la bibliothèque accepte un allocateur
temporaire de l'appelant au lieu de `TempAllocatorImplWithMallocFallback`.

**Le contrat d'`unsafe`.** Seul `t3dd_physics_backend` en contient, dans la liste des
crates-frontières (`tools/frontieres-autorisees.txt`), avec son dossier DEC-083 (§10 de la tête).

### 3.3.1 Ce que le banc mesure

Le moteur est fixé (DEC-296, DEC-346) ; le banc `prep-physique-moteurs` **donne les chiffres** de la
bibliothèque dans notre moteur, avec Rapier et PhysX en repère, sur nos scènes : empilements longs,
milliers de corps actifs, grand monde figé (10⁵ à 2·10⁶ fixes), poupées, rafales de requêtes,
détection continue ; montée de 1 à N cœurs **par notre ordonnanceur** ; coût d'une sauvegarde et d'une
restauration filtrées ; empreinte sur x86-64 et arm64 ; coût d'**une seule couche de phase large**
contre deux (§3.8.2). Une ligne « faire à côté » de §3.1.1 ne se gagne que par ce banc.

### 3.4 Deux copies légères (DEC-330)

**La copie « jeu ».** Ce que le reste du moteur lit d'un corps tient dans l'ECS :

| Composant | Contenu | Taille | Classe | Écrit par |
|-----------|---------|-------:|--------|-----------|
| `Placement` (P1) | position `f64`, rotation, échelle | 56 o | prédit (P1) | `physics.collect` pour un dynamique actif |
| `BodyMotion` | vitesse linéaire et angulaire (`Vec3`, `Vec3`) | 24 o | prédit | `physics.collect` |
| `BodyAwake` | commutateur : éveillé | 1 bit | prédit | `physics.collect` |
| `BodyDesc` | type, formes (identifiants d'assets cuits), matériau, profil, qualité de mouvement, masse donnée ou déduite, axes bloqués, échelle de gravité | ≈ 32 o | auteur | le jeu, par commande ou par la scène |
| `BodyLink` | `BodyKey` : région, index et génération dans la copie de simulation | 8 o | exécution (`runtime`, `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.5) | `physics.intake` |

Un corps actif écrit donc, par pas, `Placement` (56 octets) et `BodyMotion` (24 octets) : 80 octets
par corps actif et par pas. Un corps dynamique tient en tout environ 120 octets de données de jeu
(§6). Un corps endormi
n'écrit rien. Un corps fixe n'a ni `BodyMotion` ni `BodyAwake` : il n'a pas d'état de sommeil
(PHY-F16).

**La copie « simulation ».** L'état complet vit **une seule fois**, dans la bibliothèque : masses,
inerties, formes, contacts, démarrage à chaud, liaisons. Les formes cuites sont partagées par
comptage dans la bibliothèque ; l'ECS ne tient que leurs identifiants d'assets.

**L'échange, par lots, sans verrou.**
- **Entrée** (début du pas, système `physics.intake`) : les lignes de `BodyDesc` écrites depuis le pas
  précédent, les lignes de `Placement` des corps fixes et cinématiques (marques de ligne de l'ECS), et
  les actions datées du pas
  (forces, impulsions, téléportations, cibles cinématiques, réveils), forment **un lot trié** par
  `BodyKey`, appliqué en un appel.
- **Sortie** (après `jolt_step`, système `physics.collect`) : le tampon de poses de la bibliothèque
  (seuls les corps qui bougent, et une dernière pose au sommeil), trié par `BodyKey`, écrit `Placement`, `BodyMotion` et `BodyAwake` en lots parallèles par
  bloc de l'ECS.
- **Aucun verrou.** L'entrée et la sortie sont des nœuds du graphe ; l'ECS vérifie leurs emprunts sans
  attente ; la bibliothèque n'est touchée que par les nœuds de la physique, qui possèdent sa ressource
  (`PhysicsWorlds`) en écriture.

**Ce que gagne la copie légère.** Unreal copie, par corps et par propriété, formes, matériaux et
filtres dans ses deux copies (PHY-F6). Ici, une seule copie complète, et la copie de jeu ne porte que
ce que le jeu lit. Mesure : `bench/physique-memoire` (octets par corps, 10⁵ corps, actifs et
endormis, face à Unreal sur la même scène).

### 3.4.1 Les sortes de corps

| Sorte (`BodyKind`) | Bouge ? | Poussé ? | Sommeil | Écrit par |
|--------------------|---------|----------|---------|-----------|
| `Static` | non | non | aucun | commande datée (téléportation rare) ; la phase large de Jolt le replace |
| `Kinematic` | par cible | non | aucun | `target_pose` datée : vitesse déduite ; `pose` : téléportation, vitesses nulles (EX-10) |
| `Dynamic` | simulé | oui | oui, par îlot | la bibliothèque ; le jeu par forces, impulsions, vitesses, téléportation datées |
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
réemploi. Un `BodyKey` périmé est refusé (`physics.body_unknown`). La bibliothèque nomme un corps par un
**identifiant moteur** de 32 bits : emplacement sur 24 bits (`INDEX_MASK`), génération sur 8 bits
(la disposition des mots). L'index du `BodyKey` est cet emplacement ; la génération sur 8 bits de la
bibliothèque est la nôtre modulo 256. Le monde de la bibliothèque est celui de la région.

### 3.4.4 Qui peut déplacer un corps simulé (DEC-330, Q-11)

Seules trois sources écrivent la pose d'un corps dynamique : une **téléportation** du jeu, une
**correction réseau** (P9), un **outil de l'éditeur**. Les trois passent par une action datée
(`physics.body.set { pose, target_tick }`). La téléportation met les vitesses à zéro sauf si elles
sont données, et publie le drapeau de téléportation de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.9 (aucun glissé à l'écran).

**Une écriture de `Placement` sans action datée, sur un corps dynamique.** Un autre système peut
écrire `Placement` (le type appartient à P1). `physics.intake` voit la ligne marquée sans action datée
correspondante : il ne la transmet pas au moteur, la compte (`physics.write_not_dated`, journal,
`physics.status`), et demande la réécriture de la pose du moteur pour ce corps ; `physics.collect` la
réécrit au même pas, même si le corps dort. L'écriture est donc défaite au pas où elle a lieu, de
la même façon sur toute machine. Test : `undated_placement_write_is_undone`.

**L'exception du monde `view`.** Un monde `view` (éditeur à l'arrêt, aperçu) n'a ni actions de jeu
ni rejeu (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.15) : une datation n'y a pas de sens. Une édition y passe par le document de
scène, annulable par la scène (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`), et `physics.intake` l'applique comme une téléportation.

### 3.5 Régions de simulation : 32 bits dedans, 64 bits pour les placer (DEC-330)

**La règle.** La bibliothèque calcule en `f32` (`DOUBLE_PRECISION OFF`, `CMakeLists.txt`). Une **région** est un monde de la bibliothèque avec une origine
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
monde) font deux régions, simulées **en parallèle** comme deux enfants du nœud `physics.solve` (deux mondes de la bibliothèque, D-1). C'est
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
`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` (la donnée gardée, non projetée) et le dit à l'ouverture. Les modules `vehicle`,
`destruction`, `cloth` et `fluids` sont refusés à la prise sans `physics` (`requires`).

**Pris mais éteint pendant le jeu** (`module.disable physics`) : ses systèmes ne sont plus dans le
graphe ; aucun appel de `jolt_step`, aucune requête servie (la porte rend `physics.disabled`). Coût : rien.
Test : `physics_off_costs_nothing`.

**Ce que pèse le module dans un jeu livré** : mesuré par `bench/session-solo` de P1 (taille du
binaire avec et sans `physics`) ; la crate-frontière éventuelle compte à part.

#### 3.6.2 Très petite et très grosse machine (DEC-105, DEC-141, DEC-148)

Aucun trait de machine n'est supposé : cœurs, caches, pages, mémoire et capacités vectorielles se
lisent au démarrage par `t3dd_topology` et `t3dd_alloc`.

| Ressource | Très petite machine (1 à 4 cœurs, un niveau, pages de 4 Kio, peu de mémoire) | Très grosse machine (beaucoup de cœurs, plusieurs nœuds, plusieurs GPU) | Comment la physique monte |
|-----------|-----------------------|------------------------|---------------------------|
| cœurs | un seul participant : la bibliothèque tourne en série, les lots de requêtes aussi ; même résultat, au bit près | les tâches de Jolt, enfants du nœud, se répartissent par domaine de cache ; plusieurs régions en parallèle (D-1) | nombre de tâches lu de l'ordonnanceur et donné à la bibliothèque (`jolt_concurrency`, D-2), jamais écrit |
| mémoire | capacités `auto` déduites du contenu ; budget de poupées et de débris plus bas par niveau | capacités plus hautes, mêmes règles | réglages `auto` et valeurs par niveau |
| caches | colonnes Rust alignées sur la ligne lue au démarrage ; l'arbre de Jolt garde sa forme | idem | taille lue sur la ligne de cache |
| vecteurs | ceux de Jolt (SSE, NEON, WASM SIMD) ; les calculs Rust passent par `t3dd_math` | idem | largeur fixée à la compilation sous `deterministic` (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`) |
| GPU | aucun calcul libre : effets en repli processeur, visibles | un GPU de calcul : effets dessus ; plusieurs GPU : aucun usage physique (étude `006-…` §4) | répartiteur de DEC-173 |
| cadence d'écran | rien ne dépend de l'écran : le pas est celui de la piste | idem, jusqu'à 480 Hz d'affichage | interpolation de P1 |

Les chiffres de la machine de mesure (MacBook Pro M2 Max) ne paraissent que comme exemples de ce
que la règle donne.

#### 3.6.3 Table des chemins (DEC-142, DEC-148)

| Capacité demandée | Windows et Xbox (D3D12) | Linux et Android (Vulkan) | macOS, iOS et iPadOS (Metal) | PlayStation | Autres (Web) | Chemin de repli | État |
|-------------------|-------------------------|---------------------------|------------------------------|-------------|--------|-----------------|------|
| moteur physique sur le processeur | `trillion3dPhysics`, x86-64 et arm64 | idem | idem, arm64 | même bibliothèque (port de Jolt sous accord), kit non vérifié | le module WebAssembly de la même bibliothèque (`joltPhysics.wasm`, `joltPhysicsThreads.wasm`) | — | arm64 macOS mesuré ici ; le reste conçu sans être mesuré |
| tâches fournies par l'application | ordonnanceur | ordonnanceur | ordonnanceur | ordonnanceur | page sans mémoire partagée : monofil | exécution en série, même résultat | mesuré ici |
| déterminisme entre architectures | option de compilation | idem | idem | idem, kit non vérifié | WASM : vérifié par Jolt 5.1 (étude `004-…` §2.6), si la bibliothèque prend l'option (D-6) | « même binaire » | CI x86-64 et arm64 |
| largeur vectorielle de Jolt | SSE2, AVX2 | NEON (Android arm64), SSE2 | NEON | kit non vérifié | WASM SIMD (`USE_WASM_SIMD`) | scalaire | mesuré ici (NEON) |
| effets sur GPU (tissu, cheveux, fluides, débris) | calcul D3D12 | calcul Vulkan | calcul Metal | kit non vérifié | WebGPU (chemin 2) | processeur à budget réduit, visible | conçu sans être mesuré (P6) |
| corps de jeu sur GPU | exclu (DEC-174) | exclu | exclu | exclu | exclu | — | — |
| plusieurs GPU | aucun usage physique | idem | idem | idem | — | — | — |
| mémoire unifiée | non supposée : la liste des collisionneurs d'effets est copiée par le chemin de P2 | idem | idem | idem | idem | — | conçu |

Une fonction que le matériel ne porte pas est **bloquée et visible** (module bloqué de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`),
jamais absente : un effet sur GPU sans calcul libre tourne en repli processeur, et `physics.status`
le dit.

#### 3.6.4 Ordre des couches dans le pas, vu de haut

Le détail est dans la partie 012. En une ligne : entrée datée → personnages et cinématiques →
`jolt_step`, région par région en parallèle → test de balayage des capteurs → lecture des poses →
événements traduits → état de la bibliothèque rangé dans le monde (sous l'option `rollback`). La
publication des transformations et l'interpolation suivent, par P1.

#### 3.6.5 Ce que ce découpage garantit

- **Le C++ du module Jolt partagé** est dans `t3dd_physics_backend` seul ; la sorte de cuisson l'appelle par cette crate.
- **Un jeu sans véhicules ni destruction** ne paie rien pour eux (modules éteints).
- **Un serveur** n'a ni dessin, ni effets sur GPU, ni éditeur : ces chemins sont dans des modules ou
  des crates que son hôte ne prend pas.
- **Un jeu solo sans réseau** n'a ni état du moteur rangé par pas ni rejeu : la crate `t3dd_physics_replay`
  n'agit que sous l'option `rollback` de P1, et son système n'est pas dans le graphe sans elle.
