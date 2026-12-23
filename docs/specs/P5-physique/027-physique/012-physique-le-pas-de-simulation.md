# physique — 3.7 Le pas de simulation ; 5. Modèle d'exécution
Index : [physique](009-physique-sommaire-et-validation.md)

### 3.7 Le pas de simulation

#### 3.7.1 Les systèmes de la physique dans le graphe du pas

La physique n'a pas de boucle. Elle est un ensemble de **systèmes** du module `physics`, placés dans
la phase de simulation du graphe du pas de P1 (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.7). L'ordre vient de leurs contraintes
`after` et `before` et de leurs accès ; le compilateur du graphe le vérifie.

| Ordre | Système | Classe (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.20) | Activation | Ce qu'il fait | Accès principaux |
|:---:|---------|-------------------------|------------|---------------|------------------|
| 1 | `physics.intake` | prédit, exclusif sur `PhysicsWorlds` | à chaque changement d'entrée (`OnChange`) | lit les lignes écrites de `BodyDesc` et `Placement` et les actions datées du pas ; trie ; écrit les **mots de commande** de chaque région dans le tampon 0 de sa bibliothèque (`jolt_buffer`) | lit `BodyDesc`, `Placement` (cinématiques, téléportations), files d'actions ; écrit `PhysicsWorlds`, `BodyLink` |
| 2 | `physics.regions` | prédit | `OnChange` | naissance, fusion, déplacement des régions (un monde de la bibliothèque chacune, D-1), datés | écrit `PhysicsWorlds`, `Regions` |
| 3 | `physics.kinematic_targets` | prédit | `OnChange` | cibles cinématiques venues de l'animation (dont les os de combat, `CombatBones`, §3.14.7) et des plates-formes : mots `MOVE_KINEMATIC` | lit poses cibles et `CombatBones` ; écrit des mots |
| 4 | `physics.characters` (famille `physics_characters`) | prédit | à chaque pas tant qu'un personnage existe | vitesse libre et contraintes du jeu de chaque personnage, écrites en mots `CHARACTER_MOVE` ; la bibliothèque les déplace dans `jolt_step` | lit `CharacterState` ; écrit des mots |
| 5 | `physics.ragdoll_drive` | prédit | tant qu'une poupée est pilotée | profils par partie et pose cible traduits en mots `RAGDOLL_DRIVE`, `RAGDOLL_POSE`, `RAGDOLL_ACT` ; la bibliothèque pilote dans `jolt_step` | lit `RagdollTargets` ; écrit des mots |
| 5 bis | `physics.fields` | prédit | tant qu'un champ vit (`PhysicsField`) | un mot `FIELD` par champ vivant, trié par identifiant de champ ; la bibliothèque l'applique dans `jolt_step` (D-16, §3.16.1) | lit `PhysicsField` ; écrit des mots |
| 6 | `physics.solve` (famille `physics_solve`) | prédit, exclusif sur `PhysicsWorlds` | tant qu'une région a un îlot éveillé ou une entrée | un `jolt_step` par région, en parallèle ; tâches de Jolt en enfants du nœud (D-2) | écrit `PhysicsWorlds` |
| 7 | `physics.sensor_sweep` | prédit | tant qu'un corps rapide existe et qu'un capteur est chargé | balayage des corps rapides contre les capteurs, fenêtre W2 (§3.10.4) | lit le tampon de poses ; écrit des événements de capteur |
| 8 | `physics.collect` | prédit | après `physics.solve`, s'il a tourné | lit le **tampon de poses** (seuls les corps qui ont bougé) et écrit `Placement`, `BodyMotion`, `BodyAwake`, en lots parallèles par bloc ; lit l'état des personnages, des poupées (`RagdollBlendedPose`) et des véhicules | lit les tampons ; écrit ces types |
| 9 | `physics.events` | prédit | après `physics.collect`, si le tampon d'événements n'est pas vide | traduit les événements de la bibliothèque, déjà triés, en événements de l'ECS | écrit les files `Event` |
| 10 | `physics.queries_late` | non prédit | s'il reste des requêtes non prédites | fenêtre W2 de la porte des requêtes (§3.8.3) | lit `PhysicsWorlds` |
| 11 | `physics.effects_colliders` | cosmétique | si un effet sur GPU lit la liste | écrit la liste des collisionneurs d'effets | lit `Placement`, `BodyDesc` |
| 12 | `physics.solver_state` | prédit, sous l'option `rollback` | après `physics.collect` | range l'état des îlots actifs, lu par la sauvegarde filtrée de la bibliothèque (D-5), dans la ressource prédite `SolverState` (la photo du monde la garde, DEC-345), et l'empreinte dans le composant `RegionDigest` | lit `PhysicsWorlds` ; écrit `SolverState`, `RegionDigest` |
| 13 | `physics.cache_record` | cosmétique | tant qu'un enregistrement est ouvert | copie les poses des corps suivis qui ont bougé dans le tampon brut du cache (§3.16.2) | lit le tampon de poses, `Placement` ; écrit le tampon du cache |

La publication des transformations (nœud 9 de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`) suit, comme pour toute entité. La physique
n'interpole rien.

**Les systèmes `vehicle.drive` et `destruction.fracture`** (modules au choix) se placent entre 3 et 6
et entre 9 et 10, par `after` et `before` sur le module `physics` (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.16).

#### 3.7.2 L'entrée du pas : un lot trié

1. Le nœud de frontière de P1 a déjà appliqué les actions datées du pas (`commandes.md` §3.16) : une
   action physique écrit dans des **files d'entrée par pas** de la ressource `PhysicsInputs` (forces,
   impulsions, téléportations, cibles, réveils, changements de type, créations, destructions).
2. `physics.intake` lit ces files et les lignes de `BodyDesc` et `Placement` marquées depuis le pas
   précédent (marques de ligne de `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`), pour les seuls corps cinématiques, fixes et téléportés.
   Une ligne de `Placement` d'un corps dynamique marquée **sans** action datée est défaite : comptée,
   puis réécrite au même pas par `physics.collect` avec la pose du moteur (§3.4.4).
3. Il écrit les **mots de commande** de la bibliothèque (`ADD`, `REMOVE`, `TELEPORT`,
   `MOVE_KINEMATIC`, `VELOCITY`, `IMPULSE`, `WAKE`, `FLAGS`, `MATERIAL`, `JOINT`…, la disposition des mots) dans
   le tampon de commande de la région, **triés par `BodyKey`**, puis par sorte dans un ordre fixe :
   retraits, ajouts, formes, types, poses, vitesses, forces, impulsions, réveils, liaisons. Ce tri rend
   l'ordre des appels à Jolt indépendant de l'ordre d'arrivée (déterminisme si les appels sont faits
   dans le même ordre, spec flux F point 11). La bibliothèque exécute les mots dans cet ordre
   (`runCommands`, le protocole de commandes).
4. Les créations de masse (une cellule qui entre) arrivent par `BatchOrigin::Cell` de P1 : un seul
   lot de mots `ADD`, trié par identité stable. Jolt conseille l'ajout par lots pour un bon arbre
   (étude `004-…` §2.3) : demande D-9 (la bibliothèque ajoute en un `AddBodiesPrepare`/`Finalize`
   les `ADD` contigus d'un même pas).
5. **Un corps refusé** (forme refusée, pose non finie) est rendu par `jolt_refused` et
   `jolt_diverged` ; le Rust le dit (`physics.body_refused`, `physics.body_diverged`) et retire l'entité
   de la simulation au même pas.
6. Les forces valent pour tout le pas, sous-pas compris ; une impulsion s'applique une fois, au
   premier sous-pas (INV-11 de la spec).

**Coût.** Proportionnel aux entrées du pas. Un pas sans entrée ne planifie pas `physics.intake`.

#### 3.7.3 Personnages et cinématiques avant le pas

Les mots des plates-formes cinématiques s'écrivent d'abord (système 3), puis ceux des personnages
(système 4) ; dans `jolt_step`, la bibliothèque exécute les commandes, puis déplace le personnage,
puis pilote véhicules et poupées, puis lance `Update` (le module du monde) : c'est l'ordre que l'étude recommande pour éviter le personnage qui
flotte au-dessus d'un ascenseur (étude `004-…` §2.9, défaut déclaré de Jolt, spec CL-22). Un
personnage pousse un corps dynamique avec une **force bornée** (la sienne dans la bibliothèque,
le module du personnage). Détail : §3.13 (partie 016).

#### 3.7.4 Le pas : régions en parallèle, sous-pas, îlots difficiles

- **Régions en parallèle.** `physics.solve` lance une tâche par région éveillée, enfants de son nœud ;
  chacune appelle `jolt_step` de **son monde** de la bibliothèque. Aujourd'hui la bibliothèque ne tient
  qu'un monde par processus (`World instance`, le module du monde) : demande D-1 (plusieurs mondes, un
  pointeur de monde dans chaque appel). Les régions ne partagent rien.
- **Sous-pas.** `physics.solver.substeps` est le `SubSteps(n)` de la famille `physics_solve`
  (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.16 point 9) : un sous-pas par défaut (DEC-176). La bibliothèque appelle aujourd'hui
  `Update(dt, 1, …)` (le module du monde) : demande D-10, le nombre de pas de collision de Jolt passé à
  `jolt_step`.
- **Sous-pas en plus pour un îlot difficile** (DEC-176 ; DEC-345 pour les poupées). Un îlot est
  « difficile » selon `physics.island.hard_rule` : rapport de masse au-dessus de
  `physics.island.mass_ratio_hard`, ou chaîne de liaisons. Il reçoit jusqu'à
  `physics.island.extra_substeps_max` sous-pas de plus, dans la limite du quota (§3.7.10). Raison :
  « un budget fixe vaut mieux dépensé en sous-pas qu'en itérations » (Catto, Solver2D, 2024-02 ;
  Macklin et autres, SCA 2019 ; étude `004-…` §2.2).
- **Comment.** Jolt n'offre pas de pas par îlot. Il s'écrit **dans la bibliothèque** (demande D-10) :
  sauver l'état des corps éveillés hors de l'îlot, les geler, avancer l'îlot seul `n` fois sur
  `dt / (1 + n)`, rendre l'état sauvé octet pour octet, dans l'ordre des identifiants moteur. La
  bibliothèque sait déjà geler un corps en gardant ses vitesses (`Slot::frozen`, le module des poses) et
  sauver un corps (`SaveBodyState`, le module de passation d'état). Un corps gelé touché pendant le sous-pas en plus
  se comporte comme un corps immobile ; ce contact est compté. Le moteur Rust choisit les îlots et
  le nombre de sous-pas, rien d'autre. La bibliothèque pilote ses poupées par des réglages de pas de
  vitesse et de position par muscle (`TUNE_MUSCLE_VELOCITY_STEPS`, `TUNE_MUSCLE_POSITION_STEPS`) :
  ce réglage reste le premier moyen ; le sous-pas par îlot s'y ajoute (DEC-345).
- **Un seul grand îlot (EX-35).** Unreal confie un îlot entier à un seul groupe de résolution
  (PHY-F31). Jolt découpe les grands îlots en lots parallèles (spec flux F point 8). La montée se
  mesure par `prep-physique-scaling` ; si elle plafonne, la limite est dite dans `physics.status`.

#### 3.7.5 Aucun rappel de jeu dans le pas (EX-14, EX-36)

Unreal laisse du code de jeu entrer dans le pas, et fait attendre la simulation par le fil du jeu
(PHY-F3). Ici :
- **la bibliothèque n'appelle aucun code de jeu**, ni aucun code Rust. Ses rappels (combinaison des
  matériaux, filtre des paires, contacts, véhicules) sont à elle, en C++, depuis les tâches de Jolt ;
- **un jeu qui veut agir avant le pas** écrit un système prédit placé avant `physics.solve`
  (`before = "physics.solve"`), avec ses entrées datées : il est rejoué comme tout système prédit ;
- **un jeu qui veut réagir à un contact** lit les files d'événements après `physics.events`, au même
  pas ou au suivant ;
- **modifier un contact** passe par la table : matériaux, exceptions par paire, échelles de masse
  par profil, troisième réponse. Il n'existe pas de rappel « avant résolution » ouvert au jeu.

Ce qui manque à cette règle (un rappel qui verrait chaque contact) est un écart voulu : il coûterait
le déterminisme et le parallélisme. Box3D garde trois rappels pour la même raison et les dit
coûteux (étude `007-…` §5.2, annonce de Box3D).

#### 3.7.6 La sortie du pas : seuls les corps actifs

1. La bibliothèque écrit, par région, le **tampon de poses** : les corps qui ont bougé, une fois par
   pas, et une dernière pose quand un corps s'endort (bit `ASLEEP_BIT`) (`writePoses`, le module des poses).
   Demande D-11 : poses écrites dans l'ordre des identifiants moteur (l'ordre des corps actifs de Jolt
   n'est pas déterministe, spec flux F point 11) ; sinon le pont les trie.
2. `physics.collect` découpe cette liste en lots par bloc de l'ECS et écrit, en parallèle,
   `Placement` (pose `f32` de la région, reconvertie en `f64` par l'origine de la région),
   `BodyMotion` et `BodyAwake`. Une écriture identique au bit près ne marque rien (`SameBits`,
   `ecs.md` 24.6).
3. Les corps endormis à ce pas reçoivent une dernière écriture (vitesses nulles, `BodyAwake` éteint) ;
   les corps réveillés, leur première.
4. La reconversion `f32` vers `f64` passe par `WorldPosition::offset_rotated` ou l'addition de
   `t3dd_math`, jamais par une fonction de la plateforme (DEC-154).

**Unreal fait** une relecture des résultats sous verrou en écriture, corps par corps, sur le fil du
jeu, avec déplacement des composants et recouvrements (PHY-F4). **Nous faisons** une écriture
parallèle par bloc, sans verrou, sans recouvrement. **Gain attendu** : coût divisé par le nombre de
cœurs, aucun blocage des requêtes. **Banc** : `collect_scales_with_cores`, CMP-1.

#### 3.7.7 Détection continue (EX-23)

- **Par corps.** `motion_quality` : `discrete` (défaut) ou `linear_cast` : le drapeau `CCD` de la
  bibliothèque (la disposition des mots), balayage linéaire de Jolt (spec flux F point 5).
- **Passage automatique.** Si `physics.ccd.auto_upgrade` est vrai, un corps dynamique dont le
  déplacement prévu dépasse `physics.ccd.auto_fraction` de son rayon intérieur passe en
  `linear_cast` pour ce pas, puis revient. Un corps lent ne paie rien. Le passage est décidé à
  l'entrée du pas, sur la vitesse du pas précédent : il est rejouable.
- **Limites dites** dans la documentation et dans `physics.body.get` : un objet long et fin qui tourne
  vite peut encore traverser (le balayage part de l'orientation finale chez Jolt) ; un corps peut
  avancer d'une fraction de son rayon pour ne pas rester coincé ; un contact « ajouté » peut ne pas
  avoir lieu. Remède proposé et réglable : sous-pas en plus pour l'îlot de ce corps.
- **Unreal fait** un seuil global par la console (40 %, spec flux K point 4) sans réglage par corps.
  **Nous faisons** un choix par corps plus une règle automatique par corps. **Banc** :
  `prep-physique-continu` (60 et 120 Hz, balles contre murs de 1 à 10 cm).

#### 3.7.8 Le sommeil, à coût nul à chaque étage (D16, EX-33, T-PHY-4)

**Les seuils.** Un seul jeu de défauts, en unités physiques : `physics.sleep.velocity_mps` et
`physics.sleep.time_s`, réglables par matériau et par corps (DEC-334). Un corps peut dormir quand
ses points de mesure restent sous la vitesse pendant la durée ; un îlot dort quand tous ses corps le
peuvent. La durée est en secondes : elle ne dépend pas du pas (PHY-F29).

**Le corps libre au sommet d'une trajectoire.** Un corps dynamique **sans aucun contact** ne dort pas
tant que la gravité de sa région n'est pas nulle (`physics.sleep.free_body_never`). Le sommet d'une
trajectoire ne peut donc pas le figer (EX-33).

**Comment.** Jolt n'a que des seuils globaux (spec flux F point 7). Demande D-12 : la bibliothèque
reçoit les seuils de sommeil en m/s et en s, et les seuils par corps ; elle garde déjà éveillé un
corps qui vient de recevoir une vitesse ou une impulsion (le protocole de commandes, ligne 117).
Coût mesuré par `prep-physique-sommeil`.

**Zéro à chaque étage.**

| Étage | Pourquoi un monde endormi n'y coûte rien | Preuve |
|-------|------------------------------------------|--------|
| boucle | aucun système de la physique n'est planifié : leurs entrées n'ont pas changé (activations `OnChange`) ; la piste peut dormir (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.10) | `sleeping_world_plans_no_physics_system` |
| bibliothèque | îlots endormis non intégrés par Jolt ; `physics.solve` non planifié si aucune région n'a d'îlot éveillé ni d'entrée | `jolt_active_count` |
| échange | le tampon de poses est vide | `collect_writes_nothing_at_rest` |
| index | l'arbre de Jolt ne change aucun nœud sans corps actif | `jolt_active_count` = 0 |
| événements | aucune paire changée ; contact continu éteint par défaut | `events_emit_nothing_at_rest` |
| photo | aucune ligne marquée ; l'ensemble des paires inchangé (version) | `photo_segment_empty_at_rest` (P1) |
| état du moteur rangé | aucun îlot actif, rien rangé | `solver_state_empty_at_rest` |

Test d'ensemble : `sleeping_world_costs_nothing` (10⁶ corps endormis, 100 pas : aucun système
planifié, aucune allocation, coût CPU de la piste sous le seuil de C-5). Banc :
`prep-physique-sommeil` étage par étage.

**Unreal fait** une évaluation du sommeil à chaque pas pour chaque corps éveillé, avec recherche de
matériau « très chère » (spec §10), et une copie d'accélérateur au repos (PHY-F7). **Nous faisons**
rien du tout au repos. **Banc** : C-5 `bench/scene-immobile-cpu`.

#### 3.7.9 Capacités : déduites du contenu, jamais de chute silencieuse (EX-22)

- **À la création d'une région** et à chaque entrée de cellule, les capacités `auto` se calculent :
  corps chargés × (1 + `physics.capacity.margin`) ; paires et contacts par un rapport mesuré au banc.
- **Le dépassement est une erreur dite.** Le pont lit `jolt_update_error` (bits de Jolt : cache de
  paires, paires de corps, contraintes de contact) et le transforme en événement `physics.capacity_exceeded` (région, sorte, valeur, besoin),
  journal et compteur de `physics.status`.
- **La croissance** a lieu au lot de service suivant (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.8) : nouvelle capacité, hors de la
  frame. Jolt fixe ses capacités à `Init` ; la bibliothèque les reçoit de `jolt_init`. Demande D-1 :
  recréer un monde plus grand et y restaurer l'état (sauvegarde de D-5), hors de la frame. Le pas qui a débordé est dit, jamais caché. Une création qui dépasse le plafond de corps est
  refusée par la commande avec `physics.capacity_exceeded`.
- **Unreal** n'a pas ce problème avec son solveur (spec), mais Jolt l'a : les corps « tombent à travers
  le monde » (spec CL-16). **Test** : `capacity_overflow_is_reported`.

#### 3.7.10 Budget et dégradation douce, rejouables

- **Le budget** est celui de la famille `physics_solve` : `frame.family.physics_solve.budget_permille`
  (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.16 point 9), défaut donné par ce module.
- **La famille est prédite** : elle ne mesure pas son quota chez le client ; elle prend celui que
  l'autorité a relevé, ou un compte fixe (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`). Le quota est donc **rejouable**.
- **Unité de travail du quota** : le sous-pas d'îlot. Le régulateur de P1 donne, à chaque pas, un
  nombre de sous-pas d'îlot accordés ; la physique les distribue dans l'ordre de
  `physics.degrade.order` : d'abord les sous-pas en plus des îlots loin du joueur, puis la détection
  continue loin du joueur, puis les poupées loin du joueur, puis les itérations. Ce qui touche le
  joueur se dégrade en dernier.
- **Le pas ne ralentit jamais** (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`, DEC-171).
- **Les personnages ont leur famille**, `physics_characters`, prédite, avec son budget
  `frame.family.physics_characters.budget_permille` (défaut : 100 ‰, le défaut commun des familles de
  P1). Unité : une itération de personnage. **Règle de dépassement** : chaque personnage garde son
  itération de base (déplacement par plans, sol) ; les itérations en plus, les marches et les
  plates-formes se coupent d'abord pour les personnages loin du joueur, dans l'ordre trié des distances
  (bits de la distance, puis `BodyKey`) ; le personnage du joueur garde toutes les siennes. Le quota est
  fixe ou relevé par l'autorité : le rejeu coupe les mêmes. Test : `character_quota_cuts_far_first`.
- **Les requêtes non prédites ont leur famille**, `physics_queries` (§3.8.6), non prédite : son quota
  se mesure sur la machine (permis : rien de ce qui fait foi n'en dépend). Un îlot qui n'a pas eu ses sous-pas en plus a
  quand même son sous-pas de base.
- **Test** : `physics_budget_degrades_without_spike` (charge croissante : le temps du pas reste sous
  le budget, aucun pic) ; `physics_quota_is_replayed` (même quota au rejeu).

#### 3.7.11 Couper la physique sans arrêter le monde (EX-17)

- `module.disable physics` (P1, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`) retire tous les systèmes du module du graphe au lot de
  service ; `system.disable physics.solve` (P1, `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`) ne retire que le pas du moteur : les corps
  gardent leur pose et leur vitesse, aucune requête ne voit d'état nouveau. Aucune commande de la
  physique ne le redit.
- La pause et le pas à pas d'un monde entier sont ceux de P1 (`frame.pause`, `frame.step`).

#### 3.7.12 Les liaisons

Les liaisons (« contraintes ») vivent dans la bibliothèque (le module des liaisons, le module des liaisons,
le module des liaisons, la liaison de chemin) ; le moteur Rust en écrit les mots `JOINT`, `UNJOINT`,
`MOTOR` et tient leurs composants.

| Sorte (`JointKind`) | Ce qu'elle tient | Offerte si |
|---------------------|------------------|------------|
| `Fixed` | deux corps soudés | toujours |
| `Point` | un point commun, rotation libre | toujours |
| `Distance` | une distance bornée, ressort possible | toujours |
| `Hinge` | un axe de rotation, limites, moteur | toujours |
| `Slider` | un axe de translation, limites, moteur | toujours |
| `Cone` | un cône de balancement | toujours |
| `SwingTwist` | balancement et torsion bornés, moteurs : la liaison des poupées | toujours |
| `SixAxes` | chaque axe libre, borné ou bloqué, moteurs | toujours |
| `Path`, `Gear`, `RackPinion`, `Pulley` | chemin sur courbe (liaison de chemin de la bibliothèque, la liaison de chemin), engrenage, crémaillère, poulie | ceux que la bibliothèque écrit ; les autres : demande D-13 |

**Moteurs.** Arrêt, vitesse, position, position et vitesse ; réglage par fréquence et amortissement
(ressort mou, préféré pour la stabilité aux sous-pas : Catto, « Soft Constraints », GDC 2011, étude
`004-…` §2.2) ; force et couple maximaux en newtons.

**Rupture et déformation qui reste (DEC-296, DEC-346).** La **rupture** existe dans la bibliothèque :
une liaison tirée au-delà de sa force de rupture est retirée après le pas et rendue par `jolt_broken`
(`breakJoints`, le module des liaisons) ; `physics.events` émet `JointBroken` une fois. Les liaisons des
poupées cassent et s'arrachent aussi (le module de cassure des poupées, le module de cassure des poupées). La
**déformation qui reste** (plasticité : la cible d'un moteur suit la déformation au-delà d'un seuil)
n'y est pas : demande D-13. Tests de contrat : `joint_breaks_once`, `plastic_target_moves`.

**Priorité.** Chaque liaison a une priorité ; les liaisons proches de la racine d'un ragdoll passent
après les feuilles (Jolt : priorités des poupées, notes 5.5.0), ce qui rend
l'ordre d'ajout indifférent (spec flux F point 11).

**Unreal fait** des liaisons riches avec projection, propagation de choc et conditionnement des
masses dans son solveur (spec flux G). **Nous faisons** les liaisons de la bibliothèque, avec rupture,
et déformation demandée (D-13), sans projection (retirée, DEC-345, DEC-264). **Gain attendu** :
même comportement en natif et au web ; rejeu exact des ruptures. **Banc** :
`prep-physique-moteurs` (poupées), `joint_breaks_once`.

#### 3.7.13 Tests du pas

| Test | Ce qu'il prouve |
|------|-----------------|
| `physics_creates_no_thread` | le nombre de fils du processus ne change pas en créant un monde, des régions, en simulant 1 000 pas (exigé par le brief ; suppose D-2) |
| `physics_step_allocates_nothing` | aucune allocation dans un pas après échauffement (C-2), côté Rust ; côté bibliothèque, demande D-2 (allocateur de l'appelant) |
| `intake_order_is_canonical` | deux ordres d'arrivée des mêmes actions donnent les mêmes mots de commande et la même empreinte |
| `library_never_waits_game_code` | aucun appel de la bibliothèque ne remonte vers un système de jeu ; un système de jeu lent ne retarde pas `physics.solve` |
| `regions_run_in_parallel` | deux régions éloignées avancent en même temps, avec le même résultat qu'en série |
| `region_merge_is_dated` | une fusion de régions arrive au même pas au rejeu et donne la même empreinte |
| `region_precision_at_10_000_km` | un empilement à 10 000 km de l'origine se comporte comme à l'origine (même empreinte relative) |
| `extra_substeps_only_for_hard_islands` | un îlot calme ne reçoit aucun sous-pas en plus |
| `ccd_auto_upgrade_is_replayed` | le passage automatique en balayage linéaire donne la même empreinte au rejeu |
| `sleep_time_same_at_any_rate` | un corps posé dort après la même durée simulée à 30, 60 et 120 pas par seconde |
| `free_body_never_sleeps_at_apex` | un corps lancé à la verticale ne dort pas au sommet |
| `capacity_overflow_is_reported` | un tas qui dépasse les capacités émet l'événement, le compteur, et grandit au service |
| `physics_off_costs_nothing` | `module.disable physics` : aucun nœud dans le graphe, aucune allocation |

## 5. Modèle d'exécution

| Travail | Où | Quand | Synchronisation |
|---------|----|-------|-----------------|
| `physics.intake`, `physics.regions` | un worker de frame (nœud exclusif sur `PhysicsWorlds`) | début de la phase de simulation, si des entrées existent | accès déclarés ; aucune attente |
| `physics.kinematic_targets`, `physics.characters`, `physics.ragdoll_drive` | workers, par bloc ; écrivent des mots dans des tampons par bloc, concaténés dans l'ordre des blocs | avant `physics.solve` | accès déclarés |
| requêtes prédites (fenêtre W1) | workers ; un appel de la bibliothèque par région | avant `physics.solve` | ordre du graphe |
| `physics.solve` | un nœud ; un `jolt_step` par région, les tâches de Jolt sont ses **enfants** sur tous les workers de frame (D-2) | après les entrées | l'ordonnanceur ; aucune barrière hors du nœud |
| `physics.sensor_sweep`, requêtes non prédites (fenêtre W2) | workers ; un appel de la bibliothèque par région | après `physics.solve` | ordre du graphe |
| `physics.collect` | workers, par bloc de l'ECS | après `physics.solve` | accès déclarés en écriture sur trois types |
| `physics.events` | un worker par région | après `collect` | lecture du tampon, déjà trié |
| `physics.solver_state` | un worker par région | sous l'option `rollback` | écrit `SolverState` et `RegionDigest`, à capacité gardée |
| rafale de rejeu par îlot | le graphe de resimulation de P1 | sur correction (P9) | `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.15 |
| croissance des capacités | lot de service (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.8) | après un débordement | hors de la frame |

**La frise d'un pas** (120 pas par seconde ; un pas vaut 8,3 ms ; budget de la famille 2,5 ms par
défaut) :

```text
pas k   [F] intake regions kin chars ragdoll W1 ─[solve: jolt_step R1 ‖ R2 … enfants]─ W2 sweep collect events state [pub P1]
               ▲ actions datées du pas k             ▲ tâches de Jolt sur tous les workers              ▲ fin du pas k lisible
lecteurs non prédits (IA, son, caméra) : posent leurs requêtes à tout moment ; servies en W2
```

**Points de synchronisation, et pourquoi chacun existe.**
- Le nœud `physics.solve` est exclusif sur `PhysicsWorlds` : la bibliothèque ne se partage pas
  pendant son pas (INV-13 de la spec). Ce n'est pas un verrou : c'est l'ordre du graphe.
- Les fenêtres W1 et W2 (§3.8.3) sont les seuls moments où la porte appelle la bibliothèque.

**Ce qui ne bloque jamais** : aucune entrée-sortie dans le pas ; aucune compilation ; aucune lecture
GPU ; aucun appel qui attend un autre fil que les enfants du nœud.

**Les rafales de rejeu** jouent le même graphe, limité aux îlots rejoués (§3.12) : la physique n'a
pas de second chemin d'exécution.

**Le pas d'un serveur** est le même, sans `physics.effects_colliders` ni dessin (modules et hôtes).
