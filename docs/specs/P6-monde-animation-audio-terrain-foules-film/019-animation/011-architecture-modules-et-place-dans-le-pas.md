# Animation — 3. Architecture … 3.7 Les quatre niveaux d'animation (partie 1)
Index : [Sommaire et validation](009-animation-sommaire-et-validation.md)

## 3. Architecture

### 3.1 Vue d'ensemble

L'animation transforme un état de jeu en une pose, puis en sommets déformés. Ce design la coupe en
**trois étages** qui ne se mélangent pas, et en **un seul format** de squelette, de clip et de pose
pour tous les personnages, du héros à la foule (DEC-335).

| Étage | Contenu | Où | Classe |
|-------|---------|----|--------|
| **autorité** | quel programme, quel état, quels clips, à quel tick, avec quels paramètres ; fenêtres de jeu ; déplacement de racine ; os des boîtes de combat | CPU, systèmes `predicted`, maths déterministes au besoin | A |
| **pose** | pose locale des niveaux 0 et 1 : échantillonnage, mélange, transitions, solveurs, visage, recherche de mouvement | CPU, lots SIMD, systèmes `cosmetic` | B |
| **affichage** | pose du niveau 2 (foule) sur la carte ; interpolation à l'instant affiché ; cinématique directe ; morphs ; peau | GPU, passes contribuées au graphe de rendu | B |

Un personnage est **une entité** avec son placement (racine), sa colonne d'autorité et, selon son
niveau, une **ligne dans un magasin de lots** de l'animation : ses os ne sont **jamais** des entités
(`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.12 : « un PNJ de foule n'a pas d'entités attachées »). Seules les choses qu'un jeu
attache à un os (une arme, un chapeau, une caméra) sont des entités enfants, et seulement aux
niveaux 0 et 1 (§3.26).

Flux d'un pas (120 par seconde par défaut, DEC-116), pour un héros :

```text
frontière ─► simulate : anim_authority (A) ─► mouvement (027) ─► anim_ground (sondes) ─► anim_pose (B)
           ─► physique (027 : cibles de poupée, os cinématiques) ─► anim_after_physics (B : pose mélangée, solveurs tardifs, attaches)
           ─► react : propagation du placement (ecs.md) ─► publish : canal PoseSampleChannel ─► bilan
image     ─► SceneIntake (014) ─► anim_pose_upload ─► anim_crowd_sample ─► anim_morph ─► anim_deform ─► Geometry …
```

### 3.2 Crates

Petites crates en couches (`07-conventions-rust.md`), aucune générique dans une API publique entre
crates (D14), aucun cycle. Toutes en couche 4 (« simulation et monde »,
`16-decoupage-en-crates.md`), sauf l'outil de cuisson, qui est une bibliothèque du cuiseur.

| Crate | Couche | Contenu | Dépend de (moteur) |
|-------|-------:|---------|--------------------|
| `t3dd_animation` (existe, vide) | 4 | module `anim` : formats d'exécution (squelette, clip, peau), décodeur, magasins de lots, programme compilé, transitions, courbes, événements, niveaux, budget, classes A et B, canal de pose, passes GPU de pose et de peau, commandes, réglages | `t3dd_base`, `t3dd_math`, `t3dd_collections`, `t3dd_alloc`, `t3dd_ecs`, `t3dd_tasks`, `t3dd_frame`, `t3dd_settings`, `t3dd_command`, `t3dd_module`, `t3dd_asset`, `t3dd_streaming`, `t3dd_gpu`, `t3dd_render_graph`, `t3dd_shader`, `t3dd_physics` (pour `CombatBones`, DEC-360 ; la physique ne dépend jamais de l'animation : aucune boucle) |
| `t3dd_animation_solve` (neuve) | 4 | sous-module `anim_solve` : modèle d'objectifs, solveurs, sol, retouches de pied, déformation de racine, rig procédural cuit, reciblage d'exécution, poupée active | `t3dd_animation`, `t3dd_physics` (interface de cibles et de requêtes, §13.3) |
| `t3dd_animation_face` (neuve) | 4 | sous-module `anim_face` : définition de visage, évaluation creuse, formes factorisées, visèmes | `t3dd_animation` |
| `t3dd_animation_match` (neuve) | 4 | sous-module `anim_match` : base de traits, recherche, sélection | `t3dd_animation` |
| `t3dd_animation_learned` (neuve) | 4 | sous-module `anim_learned` : interface d'inférence par lots, repli CPU, contrôleurs appris | `t3dd_animation` |
| `t3dd_animation_cook` (neuve) | 4 (outil) | moitié de cuisson de tous les types : encodeur du codec, archive, bornes, os virtuels, contacts, reciblage cuit, peau compacte, factorisation des formes, base de recherche, importeurs (dont OpenRigLogic, option) | `t3dd_animation`, `t3dd_animation_face`, `t3dd_animation_match`, `t3dd_cook` ; jamais liée au jeu livré |

Le manifeste de `t3dd_animation` pointe aujourd'hui vers `docs/specs/P6-monde-animation-audio-terrain-foules-film/019-animation/009-animation-sommaire-et-validation.md` : le lot
`animation-socle` le fait pointer vers la tête de ce design, et `tools/crates.tsv` de même (lignes
partagées, §14). Le mot « ragdoll » de la ligne `t3dd_animation` de `tools/crates.tsv` est retiré par le
lot `physique-squelettes` de `027` (sa partie 018, §13.3 et §14), qui possède ce fichier à ce moment : la
poupée vit dans `t3dd_physics_ragdoll` ; ce design n'y touche pas. Les cinq crates neuves entrent dans `tools/crates.tsv` par leurs lots.

**Pourquoi six crates et pas une.** Une seule crate à options compilerait les solveurs, le visage et la
recherche à chaque retouche du socle (C-1) ; un jeu sans visage ne doit pas lier son code (DEC-101).
Le cuiseur est un programme à part (DEC-332) : sa crate n'entre jamais dans un jeu livré.

### 3.3 Module au choix ou socle (DEC-101)

| Module | Crate | Pris par défaut ? | Pourquoi | Non pris | Pris mais éteint |
|--------|-------|-------------------|----------|----------|------------------|
| `anim` | `t3dd_animation` | **oui** dans les hôtes « jeu » et « éditeur » ; « serveur » : oui, **classe A seule** (aucune passe, aucune peau) | presque tout jeu a un personnage | aucun composant, commande, réglage ni passe `anim.*` ; une scène qui nomme un composant `anim` le garde, signalé (`scene.unknown_component`, `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`) | aucun système dans le graphe du pas, aucune passe : coût nul |
| `anim_solve` | `t3dd_animation_solve` | oui (jeu, éditeur) | pieds au sol et regard : le minimum d'un personnage crédible | les appels de solveurs d'un programme sont refusés à l'installation (`anim.module_missing`, avec le nom du module) | les appels sont sautés (alpha nul), dit par `anim.status` |
| `anim_face` | `t3dd_animation_face` | non | beaucoup de jeux n'ont pas de visage animé | les visages restent à la pose neutre, signalé | rien |
| `anim_match` | `t3dd_animation_match` | non | DEC-180 : module | une opération de recherche est refusée à l'installation | la recherche garde la pose en cours |
| `anim_learned` | `t3dd_animation_learned` | non | DEC-180, DEC-339 : éteint, modèles avec P8 | refusé à l'installation | le contrôleur appris repasse au programme de repli déclaré |
| `anim_crowd` | `t3dd_animation` (option de compilation `crowd`) | oui (jeu) ; non (serveur) | DEC-180 : la foule sur GPU | les personnages du niveau 2 restent au niveau 1 (CPU), signalé | rien sur la carte |

Le test `off_module_declares_nothing` (un par module) vérifie qu'un module non pris ne déclare ni
système, ni passe, ni réglage, ni commande ; `bench/animation-foule` publie le poids de chaque module
dans un jeu livré (octets du binaire, avec et sans).

### 3.4 Les deux classes d'état (DEC-180, `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.20)

**Classe A** (autorité, `predicted`, `replicated`, dans la photo) : un composant compact de largeur fixe,
`AnimAuthority` (128 octets, §4), et `AnimParams` (paramètres du programme, 80 octets). Le temps est en
**ticks entiers** d'une `Rate` (le pas de la piste) : jamais un flottant qui dérive. Ce que la classe A
contient :

| Champ | Forme | Sens |
|-------|-------|------|
| programme | `AnimProgramRef` (index dans la table des assets d'animation de la piste, `u32`) | le programme compilé (§3.15) |
| état de la machine | `u16` par machine, deux machines au plus dans la colonne (au-delà : un composant de plus) | état courant |
| transition en cours | `u16` cible, `u32` tick de début | pour l'inertialisation, rejouée exactement |
| lecteurs | quatre lecteurs : clip (`u16` dans la table du programme), tick de début (`i64` en ticks de la piste), vitesse (`i16` en 1/256), poids cible (`u16` en 1/65 535) | ce qui joue |
| action en cours | clip, section, tick de début | action jouée à la demande (§3.16) |
| graine | `u32` | phase et variations (tirées par `t3dd_math::draw`) |

**Classe B** (cosmétique, `cosmetic`) : pose locale, solveurs, visage, recherche de mouvement, foule
GPU, poupée visuelle, réseaux appris. Elle **lit** la classe A, jamais l'inverse. `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` refuse à la
compilation du graphe un système `predicted` qui lirait un type `cosmetic` : le refus couvre tout ce
design sans code de plus.

**Ce que la classe A sait calculer seule, sur un serveur sans GPU** : les fenêtres de jeu (table par
tick, §3.14), le déplacement de racine (piste cuite, §3.22) et les **os des boîtes de combat** : la
cuisson marque une liste d'os (`combat_bones`) ; le système `anim_combat_bones` (`predicted`) échantillonne
ces seuls os et leurs ancêtres, avec les maths de `t3dd_math` (option `deterministic` quand le projet
la prend), et écrit leurs placements dans la colonne `CombatBones` (composant **défini par `t3dd_physics`**,
`027` §3.14.7, DEC-360 ; l'animation l'écrit seulement ; au plus `anim.combat.max_bones`
os) que la physique lit pour ses formes cinématiques de combat. La pose complète n'entre jamais dans la
photo. Test `class_a_identical_across_architectures` (x86-64 et arm64, en CI, B5 d'`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`).

### 3.5 Lots de personnages (Q-1, EX-2)

**Le lot** est l'unité de calcul : `L` personnages qui partagent **le même squelette au même niveau**
et **le même programme compilé**. `L` est la largeur des séries de `t3dd_math` lue au démarrage (4 sur
NEON et SSE, 8 sur AVX2, 16 sur AVX-512 ; `anim.batch.lanes = auto`) ; un lot incomplet garde des
voies inertes (masque), jamais une branche par voie dans les mélanges.

**Le magasin** : pour chaque clé (squelette, niveau, programme), un **magasin de lots** possédé par le
module (`BatchStore`), hors des entités : la pose de `L` personnages en tableaux par composante et par
voie (§3.9), les registres de travail, l'état des transitions, les cases de courbes. Une entité porte
`AnimRow { store: u32, batch: u32, lane: u8 }` (`cosmetic`, 12 octets) ; le magasin porte, par voie,
l'entité (pour les messages). Ajout et retrait sont des enregistrements différés appliqués au point
d'application du pas (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.8) : un trou se comble par le dernier personnage du dernier lot
(déplacement d'une voie), sans allocation tant que la capacité tient ; la capacité croît par blocs de
lots au point de service.

**Le nœud** : une famille par phase (§3.6) ; son plan découpe **par lots**, `anim.batch.lots_per_task`
lots par tâche (défaut `auto` : la règle de l'ordonnanceur pour viser une tâche de l'ordre de
`task.target_task_us`, lue dans `ordonnanceur.md` §3.18). Aucune tâche par personnage, aucune
complétion épinglée : la fin du nœud est la fin du lot de tâches, comme tout nœud du pas.

**Très petite machine** (un, deux, quatre cœurs ; un niveau de cœurs ; pages de 4 Kio) : la même
règle donne une ou deux tâches par nœud ; le budget de famille fait baisser les niveaux d'animation
avant tout ralentissement (§3.17) ; la largeur `L` reste celle du jeu d'instructions. **Très grosse
machine** (beaucoup de cœurs, plusieurs nœuds mémoire, plusieurs GPU) : plus de tâches par nœud ; le
vol par domaine de cache de l'ordonnanceur garde un lot sur son domaine ; un second GPU (T-GPU-15,
module éteint) prend la foule de son appareil, chaque appareil ayant sa scène (`014-rendu-de-la-scene`
§3.5). Rien n'est supposé : largeur SIMD, nombre de cœurs, mémoire unifiée ou non, présence du calcul
sur la carte sont lus au démarrage (DEC-148).

### 3.6 Place dans le pas et dans l'image (§5 du gabarit)

Les systèmes de l'animation sont des systèmes ordinaires d'`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`, placés par leurs accès dans les
phases du pas (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.7). Les familles portent cadence et budget (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.16 point 9).

| Ordre | Système | Phase | Classe | Famille (cadence par défaut) | Lit | Écrit |
|------:|---------|-------|:------:|------------------------------|-----|-------|
| 1 | `anim_requests` | `simulate` | A | — (à chaque pas) | commandes et requêtes de jeu (jouer, transition, action) | file bornée de requêtes de la classe A |
| 2 | `anim_authority` | `simulate` | A | `anim_authority` (`EveryStep`) | `AnimParams`, requêtes, `AnimAuthority` | `AnimAuthority` (état, lecteurs, ticks), `RootTravel` (déplacement de racine du pas), fenêtres actives |
| 3 | `anim_combat_bones` | `simulate` | A | `anim_authority` | `AnimAuthority`, clips | `CombatBones` (composant de `t3dd_physics`, DEC-360) |
| 4 | mouvement de personnage | `simulate` | A | (027) | `RootTravel`, intentions | `Placement` de la racine, état de sol du mouvement |
| 5 | `anim_levels` | `simulate` | B | `anim_levels` (`OneIn(4)` : 30 Hz, phase par graine) | placement, bornes cuites, vues (`AnimViewers`), importance | `AnimLevel` (niveau voulu), demandes de passage de niveau |
| 6 | `anim_ground` | `simulate` | B | `anim_solve` | résultats des sondes du pas précédent (`QueryGate` de 027, `GroundQuery` de 030), prédiction | `GroundColumns`, demandes de sondes groupées (027) |
| 7 | `anim_pose` | `simulate` | B | `anim_pose` (cadence par niveau, §3.7) | classe A, `GroundColumns`, `GoalSet`, magasins | pose locale, courbes, événements de classe B |
| 8 | `anim_match` | `simulate` | B | `anim_match` (`Rate` 10 Hz, phase par graine) | traits du pas, trajectoire voulue | choix de saut, lu par `anim_pose` **au pas suivant** |
| 9 | `anim_physics_targets` | `simulate` | B | `anim_pose` | pose locale (niveaux 0 et 1 avec poupée) | `RagdollTargets` (composant de 027) |
| 10 | physique | `simulate` | A et B | (027 : `physics.ragdoll_drive`, solveur) | `RagdollTargets`, os cinématiques | corps de la poupée |
| 11 | `anim_after_physics` | `simulate` | B | `anim_pose` | pose physique **du même pas** (poupées proches) ou du pas précédent (lointaines), règle de `027` §3.14.5 | lecture du mélange par corps (`RagdollBlendedPose` de `027`, seul propriétaire) ; pose finale ; solveurs tardifs (mains sur objets simulés) ; placements locaux des attaches |
| 12 | propagation | `react` | — | (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`) | `Placement` des attaches | `GlobalPlacement` |
| 13 | `anim_publish` | `publish` | B | — | échantillons de pose changés au pas | canal `PoseSampleChannel` (§3.31) |

Les flèches de dépendance sont **tirées des accès** par l'ordonnanceur (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`) :
`anim_pose` écrit ce que lit `anim_physics_targets`, la physique écrit ce que lit `anim_after_physics`.
Ce design ne pose aucune barrière à la main. Le nœud 8 tourne **en parallèle** de 7 (il ne lit que les
traits publiés au pas précédent) : son résultat sert au pas suivant, ce que DEC-339 permet pour une
recherche étalée de 5 à 20 Hz.

**Ce qui n'est pas dans le pas.** Toute écriture sur la carte (envoi des poses, échantillonnage de la
foule, morphs, peau) est faite **dans l'image**, par les passes de §3.31 et §3.33, à partir des
échantillons publiés : la simulation n'attend jamais la carte, la carte ne rend jamais rien à la
simulation dans l'image (DEC-173).

**Pipelining** (D3) : le pas N+1 simule pendant que l'image N prépare le rendu des échantillons du pas
N et que la carte exécute l'image N−1. Les échantillons voyagent dans les emplacements de frame
(`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.6) ; aucun verrou entre étages.

### 3.7 Les quatre niveaux d'animation (EX-17, Q-10, DEC-339)

Alignés sur les niveaux de l'IA des PNJ (T-IA-1, chantier P6 des PNJ et foules) : le niveau d'IA
borne le niveau d'animation (un PNJ au niveau d'IA 2 n'est pas animé plus finement que le niveau 2).

| Niveau | Contenu | Où | Cadence de pose par défaut | Cible de coût (à mesurer) |
|-------:|---------|----|----------------------------|---------------------------|
| 0 héros | programme complet, solveurs, visage, recherche de mouvement, poupée sans retard | CPU en lots | 120 Hz (chaque pas) | ≤ 50 µs de CPU par personnage, tous systèmes (`prep-anim-eval-lots`) |
| 1 proche | programme léger (le niveau 1 du programme, §3.15), pieds et regard, poupée avec un pas de retard | CPU en lots | 60 Hz (`OneIn(2)`), lissé à 120 Hz | ≤ 10 µs de CPU par personnage |
| 2 foule | un à quatre lecteurs, couches et masques, transitions par fondu court | GPU | 30 Hz (`OneIn(4)`) pour la classe A qui pilote ; pose échantillonnée **à chaque image** sur la carte | 0 µs de CPU par personnage hors classe A ; µs GPU **à mesurer** |
| 3 lointain ou caché | rien d'animé ; la classe A seule avance | — | — | classe A seule |

**Le choix du niveau** (`anim_levels`, 30 Hz) : par personnage, un **score d'importance** = taille à
l'écran de la sphère de bornes dans la vue la plus proche (`AnimViewers`, écrit par le système de
caméra du jeu), multipliée par un poids de rôle (`AnimRole` : joueur, compagnon, PNJ, figurant ;
défauts en réglages), avec hystérésis (`anim.levels.hysteresis_permille`). Un personnage hors de toute
vue (test `t3dd_math::lanes::spheres_in_frustum` sur les volumes des vues, sans relecture de la carte)
passe au niveau 3, sauf si `AnimRole::always_animated`. Le joueur est au niveau 0 tant que
`anim.levels.player_floor = 0`.

**Le passage d'un niveau à l'autre** ne saute jamais (`lod_switch_has_no_pop`) : vers un niveau plus
fin, la nouvelle pose démarre par une **inertialisation** depuis la dernière pose affichée (la pose du
niveau 2 est connue sur la carte : la carte garde ses deux derniers échantillons, et le passage au
niveau 1 part de la pose **échantillonnée par le CPU au même tick** sur le même clip, que le même
décodeur donne à l'arrondi près ; l'écart restant, borné par l'essai `cpu_gpu_decode_agree`, est
absorbé par l'inertialisation) ; vers un niveau plus grossier, la carte reprend le clip au tick courant.
La foule n'a pas de transition coûteuse : un fondu court de deux échantillons (§3.33).

**Cadence plus lente que le pas et lissage à 120 Hz** (DEC-339). Un personnage du niveau 1 évalue sa
pose un pas sur deux, avec un pas d'animation fixe de deux pas (temps entier) : machines d'état et
événements voient des pas **réguliers**, jamais un temps accumulé rejoué d'un coup (ANI-F9). La carte
garde les **deux derniers échantillons** de pose de chaque personnage, datés par leur numéro de pas, et
interpole la pose locale à l'instant affiché τ de chaque vue (rotation par interpolation normalisée,
translation et échelle linéaires), puis fait la cinématique directe (§3.31). L'erreur d'interpolation
des rotations rapides est mesurée par `prep-anim-interp-rendu` (erreur sur la coque virtuelle, en cm,
par os) ; si elle dépasse `anim.levels.max_interp_error_m` pour un clip (marqué à la cuisson : un clip
de combat rapide), ce clip force la cadence de 120 Hz pour son personnage tant qu'il joue.

**Le budget** (§3.17) fait descendre les niveaux quand la famille dépasse son quota : un niveau 0 qui
n'est pas le joueur passe au niveau 1, un niveau 1 passe à la cadence de 30 Hz, puis au niveau 2. Le
pas ne ralentit jamais (DEC-171).

### 3.7.1 Table des chemins (DEC-142, DEC-148)

| Capacité demandée | Windows et Xbox (D3D12) | Linux et Android (Vulkan) | macOS, iOS et iPadOS (Metal) | PlayStation | Autres (web) | Chemin de repli | État |
|-------------------|-------------------------|---------------------------|------------------------------|-------------|--------------|-----------------|------|
| SIMD des lots | SSE4.2, AVX2, AVX-512 (lus) | NEON (ARM64), SSE et AVX (x86-64) | NEON | AVX2 (kit, non vérifié) | SIMD128 de WebAssembly | voies scalaires de `t3dd_math`, signalées | NEON mesuré ici ; le reste conçu sans être mesuré |
| calcul sur la carte (échantillonnage de foule, morphs, peau) | calcul D3D12 | calcul Vulkan | calcul Metal | calcul (kit) | calcul WebGPU (export par notre moteur, chemin 2) | peau et foule sur le CPU (serveurs, essais) ; textures d'animation cuites (matériel sans calcul suffisant) | Metal mesuré ici ; le reste conçu |
| mémoire unifiée | non (cartes séparées), oui (intégrées) : lue | lue | oui (lue, jamais supposée) | non (kit) | non | copie des plages par la file de copie | les deux chemins écrits |
| entiers de 64 bits dans les shaders | lu | lu | lu | kit | non garanti | ticks ramenés à un décalage de 32 bits depuis le début du clip, par le CPU (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.20) | conçu |
| file de calcul asynchrone | lue | lue | lue (files Metal) | kit | non | passes de l'animation dans la file graphique | conçu |
| matrices coopératives (inférence) | D3D12, modèle de shader à matrices (aperçu) | `VK_KHR_cooperative_matrix` | Metal 4, tenseurs | kit | non | chemin `vector` puis CPU SIMD (§3.29) | bloqué et visible sur la machine de mesure (M2 Max, étude 006 §14.6) |
| plusieurs GPU | lus | lus | un seul en général | — | — | un seul GPU | conçu, module éteint |
| serveur sans GPU | — | — | — | — | — | classe A seule sur CPU | conçu |

### 3.7.2 Mémoire (§6 du gabarit)

| Donnée | Forme | Taille | Allocateur | Durée de vie | Chemin d'un pas ? |
|--------|-------|-------:|------------|--------------|-------------------|
| `AnimAuthority` | colonne `predicted`, `Copy` | 128 o par personnage animé | stockage d'`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` | entité | écrite par lots, aucune allocation |
| `AnimParams` | colonne `predicted` : 16 `f32` et 64 bits de drapeaux | 80 o | idem | entité | idem |
| `AnimRow`, `AnimLevel` | colonnes `cosmetic` | 12 o et 4 o | idem | entité | idem |
| pose locale d'un lot | `PoseBatch` : 10 `f32` par os et par voie | 40 o × os × `L` | blocs du `BatchStore`, réservés par capacité | magasin | jamais réallouée en régime |
| registres de travail | `PoseBatch` du nombre de registres du programme (cuit) | idem par registre | arène du worker (`t3dd_alloc`), rendue en bloc à la fin de la tâche | tâche | zéro allocation du tas |
| cases de courbes | `f32` par case et par voie, plus un mot de présence par 64 cases | 4 o × cases × `L` | `BatchStore` | magasin | idem |
| état d'inertialisation | décalage et vitesse par os (rotation en angle-axe 3 `f32` + 3, translation 3 + 3) | 48 o par os, **seulement pendant une transition** | réserve du magasin, une case par transition active (`anim.transition.pool_lanes`) | transition | prise et rendue sans allocation ; réserve pleine : fondu sans inertialisation, compté |
| colonnes de sol | 4 pieds au plus par personnage, 16 o par pied | 64 o | `BatchStore` | magasin | idem |
| événements émis | `AnimEventRecord` de 48 o (événement de présentation d'`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`) | 48 o par événement | sortie rangée par bloc du canal d'événements (`t3dd_ecs::event`) | pas | idem |
| échantillons publiés | pose locale changée : 40 o par os ; en-tête de 32 o par personnage | selon les changements | voies du canal de module (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`, A57) | emplacement de frame | idem |
| pose sur la carte | deux échantillons par personnage visible (40 o par os chacun), plus matrices 3 × 4 courantes et précédentes (48 o par os chacune) | 176 o par os | `RangeBuffer` par blocs (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`) | personnage | croissance au point de service |
| sommets déformés | position `f32` × 3 et normale et tangente octaédriques : 20 o ; position précédente 12 o | 32 o par sommet déformé | `RangeBuffer`, plages de la table réservée par `014-rendu-de-la-scene` | instance | idem |
| clips en mémoire | format d'exécution (§3.10) | parité visée avec ACL 2.2 (25,74 pour 1 sur 6 558 clips de jeu, chiffre de l'auteur d'ACL) | résidence de `017` | asset | — |

**Exemple de ce que donne la règle** (calcul sur les formats, pas une mesure) : un héros de 150 os
tient 6 000 octets de pose locale par copie ; sur la carte, 26 400 octets de pose et de matrices.
Unreal tient, pour le même héros, 14 400 octets par copie de pose en `f64` (96 octets par os, spec §7),
avec jusqu'à cinq copies.

**Budget en régime établi** : 0 allocation du tas (C-2) dans tous les systèmes et passes de
l'animation ; 0 verrou ; aucune I/O. Une croissance (nouveaux personnages au-delà de la capacité) se fait
au point de service, comptée.

### 3.7.3 Quand rien ne change (D16, C-5)

- **Personnage immobile** (aucune entrée de classe A ne change, programme en pose de repos ou clip
  figé, aucun solveur actif) : `anim_pose` constate au début du lot que l'empreinte de ses entrées
  (64 bits : ticks, poids, paramètres, sol) est celle du pas précédent pour chaque voie ; les voies
  inchangées sont sautées, un lot entier inchangé coûte une comparaison par voie. Aucun échantillon
  n'est publié ; la carte ne reçoit rien ; la peau garde ses sommets déformés et la passe ne lance
  aucun groupe pour lui (`still_character_costs_nothing_on_gpu`).
- **Scène sans personnage animé** : les familles ont un plan nul (une comparaison) ; les passes de
  l'animation sont éteintes (fait du processeur de l'image, comme les passes de la scène de
  `014-rendu-de-la-scene` §3.17) ; C-5 tient.
- **Foule immobile** (tous arrêtés) : la passe d'échantillonnage de la foule ne traite que les
  personnages dont le tick change ; un figurant en pose figée n'est pas relancé.
- **Monde en pause** : aucun pas, donc aucune pose ; l'image interpole à τ constant et ne relance rien
  (`014-rendu-de-la-scene` §3.6).

### 3.7.4 Le multijoueur par défaut (DEC-136)

- **Ce qui est rejoué au retour en arrière** : la classe A seule (colonnes `predicted`). Les systèmes
  `anim_authority` et `anim_combat_bones` font partie du graphe de resimulation pour les entités
  `Predicted` ; `anim_pose` et tout ce qui est `cosmetic` ne rejouent pas : après une correction, la
  pose de classe B reprend depuis la classe A corrigée par une inertialisation (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.15).
- **Effets** : les événements de classe B sont des **événements de présentation** d'`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`
  (`#[event(presentation)]`, §3.22.5, partie 011 de `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`) : chacun porte la clé
  `PresentationKey { source: StableIdentity, kind: EventKey, tick: TickIndex, rank }`, réémise à
  l'identique par une resimulation ; le son et les effets sautent une clé déjà jouée. Ce design n'écrit
  aucune clé à lui.
- **Réseau** : la classe A se réplique comme toute colonne `replicated` (P9) ; le client ne reçoit
  jamais de pose.
- **Rejeu** : le relevé contient les commandes et les quotas de famille (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.16 point 10) ;
  la pose se recalcule. Les familles de classe B ne prennent pas de quota mesuré à l'horloge pour la
  classe A : `anim_authority` est à chaque pas, sans quota.

### 3.7.5 Le score d'importance, écrit

Pour un personnage `c` et une vue `v` de `AnimViewers` (au plus `anim.levels.max_viewers` vues, défaut
4 : l'écran du joueur, l'écran partagé, la vue de l'éditeur, une caméra de cinéma) :

```text
rayon_px(c, v) = r_c × h_v / (2 × d(c, v) × tan(fov_v / 2))      r_c : rayon de la sphère des bornes cuites (§3.12)
importance(c)  = poids_rôle(c) × max_v rayon_px(c, v)             0 si c n'est dans aucun volume de vue
niveau voulu   = 0 si importance ≥ seuil_0 ; 1 si ≥ seuil_1 ; 2 si ≥ seuil_2 ; sinon 3
```

Les seuils sont des réglages en pixels (`anim.levels.threshold_px.{0,1,2}`, défauts 200, 60 et 4 px,
**à mesurer** par `bench/animation-foule` : la règle retenue est celle qui garde l'erreur de pose vue
sous un pixel au passage de niveau, mesurée sur la coque virtuelle projetée). Une descente de niveau
n'a lieu que si l'importance passe sous le seuil moins l'hystérésis pendant
`anim.levels.down_delay_steps` pas (défaut 30, un quart de seconde à 120 Hz) ; une montée est
immédiate. Le calcul est une série par lot (`t3dd_math` : produit, division, maximum) sur les sphères
cuites ; aucune requête.

### 3.7.6 Frise d'un pas et d'une image (120 pas et 120 images par seconde)

```text
pas k     : [F]─[A: authority, combat]─[mouvement]─[sol]─[pose 0 et 1 | match]─[cibles]─[physique]─[après physique]─[react]─[publish]─[B]
image n   :                                                    SceneIntake ─ upload des échantillons changés ─ foule (niveau 2) ─ morphs ─ peau ─ Geometry …
GPU n−1   :                                                                                                     (pose interpolée à τ, FK, peau, passes de rendu)
```

Un héros (niveau 0) a sa pose du pas k dans l'image n ; un proche (niveau 1) a un échantillon un pas
sur deux, la carte interpole entre ses deux derniers ; un figurant (niveau 2) a sa pose échantillonnée
par la carte au tick affiché, depuis sa seule classe A publiée.
