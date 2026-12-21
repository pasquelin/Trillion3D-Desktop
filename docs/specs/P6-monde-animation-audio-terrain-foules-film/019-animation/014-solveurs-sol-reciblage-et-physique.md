# Animation — 3.19 Le modèle d'objectifs et les solveurs … 3.26 Les attaches (partie 4)
Index : [Sommaire et validation](009-animation-sommaire-et-validation.md)

Tout ce qui suit vit dans `t3dd_animation_solve` (sous-module `anim_solve`), sauf mention.

### 3.19 Le modèle d'objectifs et les solveurs sans état (EX-11, EX-23, EX-24, EX-25, Q-16, DEC-339)

Unreal a un ensemble d'objectifs en données partagé par graphe, reciblage et rig procédural (bien, spec
§13), mais il réinitialise au milieu d'une résolution quand le jeu d'objectifs change (ANI-F17) et
copie la sortie hors du solveur ; son rig procédural passe par une machine virtuelle sous verrou
(ANI-F30, ANI-F31).

**Un seul modèle d'objectifs, cuit** (`GoalModel`, dans le squelette) :

| Partie | Forme |
|--------|-------|
| objectifs | `GoalId` (`u16`, dense par squelette) : os porteur, genre (position, rotation, les deux), espace (modèle, monde, relatif à un autre os) |
| chaînes | os de début, os de fin, longueur au repos, étirement maximal, limites par os (cônes et torsion, en radians) |
| solveurs ordonnés | liste cuite : (`SolverKind`, chaîne, objectifs, enveloppe) |

**Colonnes du jeu** (EX-24) : `GoalSet` (`cosmetic`), par personnage, au plus `anim.goals.max_per_character`
(défaut 8) objectifs actifs : `GoalId`, cible (position `Vec3`, rotation `Quat`, dans l'espace déclaré),
alpha (`f32`), source de l'alpha (constante, paramètre, case de courbe). Écrites **avant** `anim_pose`
par les systèmes du jeu. Le solveur convertit les cibles en espace du modèle depuis le placement de la
racine **lu au même pas** ; aucune lecture du monde pendant la résolution.

**Changer la structure** (ajouter un objectif, activer une chaîne, changer de modèle) est un
**enregistrement différé** appliqué au point d'application du pas ; la réserve de travail du solveur
pour ce personnage est recalculée **là**, hors de toute résolution ; le pas suivant résout avec la
nouvelle structure. Essai `goal_set_change_applies_between_steps` (aucune allocation, aucune
réinitialisation pendant `anim_pose`).

**Chaque solveur est une fonction sans état sur un lot** (DEC-339 ; forme des tâches sans état
d'ozz-animation, étude 008 §17.2) : `fn solve(lots, chaînes, cibles, enveloppe, sortie)` ; un état utile
(départ à chaud, ressort) vit dans le magasin, à une place cuite, et le mode déterministe s'en passe.

| Solveur | Méthode | Itérations | Usage |
|---------|---------|------------|-------|
| `two_bone` | analytique, plan fixé par une cible de pôle ou par la pose d'entrée ; étirement facultatif (rapport de départ, échelle maximale) ; orientation du dernier os par un objectif de rotation | 0 | bras, jambe simple |
| `leg_hinge` | cible de talon calculée d'abord, puis `two_bone` ; charnière au genou (axe, refus du pli arrière, angle minimal) ; approche douce de l'extension complète (fonction de lissage de la longueur, réglable par chaîne) ; orteil verrouillé à part (§3.21) | 0 | pieds au sol (Holden, « Foot Locking IK », 2026-07-30) |
| `ccd_limited` | rotations successives depuis le bout, limites en cône et torsion à chaque os | jusqu'à la tolérance (§3.20) | queues, colonnes, chaînes avec limites ; le plus sûr des itératifs avec limites (thèse de Chalmers 2015 : CCD contraint 1,4 ms contre FABRIK contraint 22,0 ms en moyenne sur un corps entier, processeur de 2010, étude 008 §17.2) |
| `fabrik` | aller et retour des positions | idem | chaînes **sans** limites seulement (FABRIK devient le plus lent avec des limites, même source) |
| `spline` | os placés le long d'une courbe de contrôle, torsion répartie | 0 | colonne, cou, câbles |
| `look_at` | orientation d'une chaîne vers un point, limites, vitesse angulaire bornée (état : orientation précédente) | 0 | tête, yeux, visée |
| `aim` | comme `look_at` avec axe et décalage d'une arme | 0 | visée à une ou deux mains |
| `full_body` | contraintes de position sur toutes les chaînes à la fois (objectifs pondérés, masses par os, limites), itérations de Gauss-Seidel sur positions puis reconstruction des rotations ; la racine tirée vers la moyenne pondérée des effecteurs | jusqu'à la tolérance ou `anim.solve.full_body_max_iterations` | mains et pieds ensemble (grimper, porter) |

**Enveloppe commune** (`SolverEnvelope`, EX-11) : alpha, niveau maximal (au-delà, le solveur n'est pas
exécuté), tolérance en pixels (§3.20), plafond d'itérations par niveau, **coût déclaré** (µs par chaîne
et par voie, mesuré par `prep-ik-solveurs` puis écrit dans la table du solveur, lu par le budget), et
la source du sol (§3.21). **Le noyau du solveur est séparé du « mieux paraître »** (lissage, vitesse
angulaire bornée, torsion répartie) : suite d'opérations de §3.23 après le solveur (choix de Godot 4.6,
billet de son auteur du 2025-12-16, étude 008 §17.2).

**Écartée pour le pas** : la cinématique inverse différentiable (Voß et Kopp, IVA 2025 : 43,55 ms pour
un haut du corps contraint) ; elle sert **au cuiseur** (nettoyage de clips, reciblage), jamais à 120 Hz.

### 3.20 La précision en pixels (EX-23, Q-17, DEC-339)

Unreal arrête ses solveurs à une distance absolue (une unité, dix itérations ; un centième et douze pour
la jambe) : un personnage lointain paie autant qu'un proche (ANI-F19).

**Tolérance d'un solveur**, par personnage et par pas :

```text
tolérance_m = max( k_px × d × 2 tan(fov / 2) / h_px ,  plancher_m )
    k_px     = anim.solve.tolerance_px (défaut 1, DEC-339)
    d        = distance du personnage à la vue la plus proche (AnimViewers, §3.7.5)
    fov, h_px = champ vertical et hauteur en pixels de cette vue
    plancher = anim.solve.planted_floor_m pour un pied posé (défaut 0,002 m, à mesurer), 0 sinon
```

Exemple (calcul de l'étude 008 §17.3) : à 1 080 pixels et 60°, un pixel vaut environ 3,2 mm à 3 m,
10,7 mm à 10 m, 32 mm à 30 m ; le seuil de glissement perçu de 21 mm (Pražák, Hoyet, O'Sullivan,
SCA 2011) tombe sous un pixel au-delà d'environ 20 m. Le plancher existe parce que, sur un sol à repères,
« tout glissement, si petit soit-il, est perçu » (même étude).

**Arrêt** : un itératif s'arrête dès que l'erreur de chaque effecteur est sous la tolérance, ou au
plafond d'itérations du niveau (`anim.solve.max_iterations.{0,1}`, défauts 12 et 4) ; **départ à
chaud** depuis la solution du pas précédent (classe B, état dans le magasin) ; **mode déterministe**
(`anim.solve.deterministic`, faux par défaut) : sans état, pour ce qui doit s'accorder entre machines
(jamais l'IK de pied, qui est de classe B). **Un résidu non résolu est compté** (`anim.stats` :
`solver_residuals`) et visible par personnage (`anim.character.trace`), jamais silencieux.

**Seuil de niveau déduit de la même tolérance** : un solveur dont la tolérance dépasse la portée de
sa chaîne (sa longueur fois `anim.solve.skip_ratio`, défaut 0,05) n'est pas exécuté : à 100 m, une
jambe de 0,9 m se résout à 0,1 m près, ce qui ne se voit plus. Le gain réel à 10, 30 et 100 m est
**à mesurer** (`prep-ik-solveurs`).

### 3.21 Le sol, lu avant le calcul (EX-46, Q-29, DEC-339)

Unreal lance un balayage de sphère par pied et par évaluation, depuis le worker, sous verrou de lecture
de la scène physique, et lit le composant de mouvement (ANI-F30).

**La colonne de sol** (`GroundColumns`, `cosmetic`), par personnage et par pied (au plus 4 pieds) :

| Champ | Type | Sens |
|-------|------|------|
| `height` | `f32` | hauteur du sol sous le pied, relative à la racine |
| `normal` | `[u16; 2]` | normale, code octaédrique de `t3dd_math` |
| `material` | `u16` | identifiant de matériau de la physique (table de DEC-334) : son des pas, glissement |
| `age_steps` | `u8` | âge du résultat en pas |
| `flags` | `u8` | valide, contact prévu, sol mouvant |
| `origin_offset` | `[i16; 2]` | décalage horizontal du point sondé (mm), pour la prédiction |

Elle est **remplie avant l'évaluation** par le système `anim_ground` (famille `anim_solve`) :

1. **Terrain** : la hauteur, la pente et la matière se lisent par la **requête de sol unique du
   terrain**, `GroundQuery` de `t3dd_terrain` (design `030`, §3.36, brouillon du 2026-12-18), **en lot**,
   avec un pas de retard ; c'est ce que ce design-là a écrit pour l'animation (sa ligne `R-TV-12`). La
   requête lit les hauteurs du champ, sans rayon (même idée que Soft Walks, arXiv 2104.10898, 2021 : sol
   en champ de hauteurs). Ce design n'écrit aucune lecture du terrain.
2. **Objets** (escaliers, rochers, véhicules) : des **sondes groupées** (rayons épais verticaux,
   `QueryKind::Ray { thickness }`, depuis la hauteur du genou, épaisseur `anim.ground.probe_radius_m`)
   posées dans un `QueryBatch` de la **porte de requêtes** de la physique (`QueryGate::run`,
   `027-physique` partie 017 ; DEC-330 : « requêtes des personnages en lots parallèles, avec un budget
   par image »), lues sur l'**instantané publié** (`lease_published`) ;
   le résultat sert **au pas suivant** : **un pas de retard** (8,33 ms à 120 Hz), celui que livre
   *Horizon Zero Dawn* à 30 Hz (Guerrilla, GDC 2017 : « sondes planifiées, résultats asynchrones de
   l'image précédente »).
3. **Où sonder** : l'origine est **prédite** de l'état du pas précédent et de la trajectoire de la
   racine (`RootTravel` et vitesse du mouvement) ; **quand** sonder vient des **contacts annotés** du
   clip (fin de la phase aérienne d'un pied, pose) : un pied en l'air loin du sol ne sonde pas (choix de
   *Assassin's Creed* et d'un article de 2017 qui trace le chemin une seule fois, étude 008 §17.4).
4. **Budget** : au plus `anim.ground.max_probes_per_step` sondes par pas (défaut 512, à mesurer), par
   importance ; au-delà, la **dernière valeur et son âge** servent ; jamais un blocage.
5. **Vitesse** : au-dessus de `anim.ground.fade_speed_mps` (défaut 4 m/s), la correction des pieds fond
   vers la pose animée (l'œil ne voit plus si le pied touche ; article MGV 2017, étude 008 §17.4).

**Aucune requête, aucun verrou, aucune lecture du mouvement pendant `anim_pose`** (essai
`solvers_issue_no_query` : la porte de requêtes compte zéro requête émise pendant le nœud). Le prix :
un pas de retard pour les objets ; il est mesuré par `prep-ik-sol` (erreur de hauteur du pied en mm sur
escalier, pente et terrain bruité, à trois vitesses, contre une requête immédiate écrite dans le banc).

**Le verrouillage d'orteil** (opération `foot_lock`, après `leg_hinge`) : pendant un contact annoté, la
cible d'orteil reste au point d'appui (dans le repère du sol, qui peut bouger) ; l'entrée et la sortie
du contact passent par une inertialisation de `anim.solve.foot_lock_blend_ms` (défaut 100 ms) ; une
correction qui demanderait de baisser le bassin de plus de `anim.solve.max_pelvis_drop_m` (défaut 0,05)
est abandonnée au profit d'un peu de glissement (Holden : « une correction trop forte est pire qu'un peu
de glissement », 2026-07-30).

### 3.22 La racine, et les retouches de foulée, d'orientation et de pente (EX-30)

**Déplacement de racine** (`RootTravel`, classe A, `predicted`) : déplacement et rotation de la racine
pour le pas, décodés de la **piste de racine cuite à part** dans chaque clip (§3.10), mélangés par
poids des lecteurs, en ticks entiers ; lus par le mouvement de personnage de `027` (DEC-296 : deux
systèmes de mouvement). Un personnage sans mouvement physique (une cinématique, un PNJ sur rail) a
`RootTravelMode::Direct` : `anim_authority` écrit lui-même son `Placement`.

**Déformation de la racine vers une cible** (`root_warp`, classe A) : pendant une **fenêtre** du clip
(événement `WindowBegin` à `WindowEnd`), le déplacement de racine restant est corrigé pour atteindre une
cible fournie par le jeu (`WarpTarget` : position, rotation, tick d'arrivée). Notre méthode : la
correction (cible moins fin prévue par le clip) est **répartie le long du chemin restant au prorata de
la longueur d'arc** du déplacement de chaque tick (un tick qui bouge beaucoup absorbe plus de
correction, un tick immobile n'en absorbe pas : aucun glissement à l'arrêt) ; la rotation est répartie
de même, plafonnée par `anim.warp.max_turn_rate_dps` ; un rapport maximal de vitesse
`anim.warp.max_speed_ratio` (défaut 1,5 ; 0 = sans borne) refuse une cible trop loin (événement
`anim.warp_refused`). En maths déterministes : identique entre machines.

**Retouches de pose** (classe B, opérations de §3.23, chacune avec niveau maximal et coût déclaré) :

| Retouche | Ce qu'elle fait | Entrées |
|----------|-----------------|---------|
| `stride` | met à l'échelle la foulée des pieds quand la vitesse du personnage diffère de celle du clip ; le bassin descend pour éviter l'extension, borné par la longueur de jambe | vitesse du mouvement, vitesse de racine du clip |
| `orientation` | tourne le bas du corps vers la direction de déplacement, garde le haut, avec un partage réglable entre corps et pieds et une vitesse bornée | direction du mouvement |
| `slope` | incline pieds et bassin selon la normale du sol | `GroundColumns` |
| `lean` | penche le corps dans les virages selon l'accélération latérale | accélération de la racine |

Les formules internes d'Unreal ne sont pas lues (spec §15) et ne servent pas : ce sont des opérations
écrites par nous, réglées par réglages déclarés, et jugées par `prep-ik-sol` (glissement en cm/s, erreur
de hauteur).

### 3.23 Le rig procédural : une suite d'opérations cuite (Q-14, Q-16, DEC-339)

Unreal : machine virtuelle à registres, environ 390 unités natives, verrou par instance, pose copiée vers
la hiérarchie du rig puis recopiée ; avec un poids partiel, le rig s'exécute en entier (spec §18.3).

**Nous** : un rig procédural est une **suite plate d'opérations**, cuite comme un programme (§3.15),
exécutée **par lots**, sur la pose du lot, **sans copie** ni verrou. Un poids partiel mélange la
**sortie** (une opération `Blend2` après la suite) : le coût est celui de la suite, une fois.

| Opération | Effet | État |
|-----------|-------|------|
| `copy_transform` | copie (avec décalage) d'un os vers un autre, composantes choisies | — |
| `aim_constraint`, `position_constraint`, `parent_constraint` | contraintes usuelles, poids | — |
| `twist_distribute` | sépare la torsion d'un os (décomposition torsion et balancement) et la répartit sur des os de torsion | — |
| `spring` | ressort critique ou sous-amorti de second ordre sur un os (secondaires : queue de cheval, sacoche) | position et vitesse, dans le magasin |
| `harmonic` | oscillation par case de courbe | phase |
| `solve` | appel d'un solveur de §3.19 | selon le solveur |
| `curve_drive` | une case de courbe pilote une composante d'os (et l'inverse) | — |
| `rust_op` | fonction Rust du jeu enregistrée (`RigOpId`), sur le lot | déclaré |

Pas de tirs ni de requêtes dans une opération : le sol vient des colonnes (§3.21). Les secondaires
(`spring`) sont de classe B et peuvent tourner à 30 ou 60 Hz, lissés à 120 Hz comme la pose (DEC-339).
Le coût d'un rig cuit contre une machine virtuelle **écrite par nous dans le banc** est mesuré par
`prep-ik-solveurs` ; ce n'est pas le code d'Unreal.

### 3.24 Le reciblage : un modèle, deux exécutions (EX-12, EX-26, EX-27, Q-9, Q-18, Q-21, DEC-335)

Unreal a deux reciblages disjoints (ANI-F15) ; son reciblage d'exécution évalue la source **puis** la
cible à chaque image, lit la pose d'un autre composant copiée sur le thread de jeu (retard d'une image
sans signal, CL-20), et son export hors ligne diffère de l'exécution dès que le pas diffère (ANI-F18).

**Le modèle unique** (`RetargetMap`, cuit pour une paire de squelettes) :

| Partie | Forme |
|--------|-------|
| appariement d'os | table `source → cible` par `bone_key`, plus la correction de pose de repos (deux quaternions par os) : cas des squelettes **compatibles** |
| chaînes | paires (chaîne source, chaîne cible), chacune avec un mode de rotation (aucune, interpolée par abscisse, un pour un, calquée sur la forme) et un mode de translation (aucune, à l'échelle, absolue, étirée) |
| poses de reciblage | une pose de départ par squelette (bras tendus, jambes écartées…) |
| pile d'opérations | racine, bassin, chaînes FK, buts IK, sol, plantage par vitesse, foulée ; chacune avec niveau maximal |

**Deux exécutions, le même code** :

- **à la cuisson** (défaut des PNJ et de la foule, DEC-335) : la pile tourne sur chaque échantillon du
  clip source et écrit un **clip cible** compressé par le codec ; une passe facultative d'optimisation
  sous contraintes de contact et d'auto-collision (`anim.cook.retarget_contact_opt`, ReConForM,
  Eurographics 2025, CGF 44(2) e70028 : 70 % de pénétration du sol en moins que l'état de l'art, F1 des
  contacts de pied mesuré) améliore le résultat sans coût d'exécution ;
- **à l'exécution** (héros, DEC-335, quand le clip source n'existe pas pour le squelette du héros) :
  l'opération `Retarget { map, player }` échantillonne le **clip source** (pas un autre personnage),
  puis la pile ; aucune dépendance d'ordre entre personnages (EX-27).

**Identité des deux exécutions** (EX-26) : les opérations à état (plantage par vitesse, filtre de sol)
avancent **au pas du clip source** (ses ticks), jamais au pas du jeu ; à l'exécution, elles rattrapent
les ticks du clip écoulés depuis le pas précédent, une itération par tick. Le résultat est donc le même
au bit près (essai `retarget_runtime_equals_cooked`, sous l'option `deterministic` ; sans elle, à la
tolérance de coque près). **Source vivante** (capture en direct, autre personnage) : sa pose arrive par
un **message** du pas précédent (`LivePoseSource`), retard d'un pas déclaré, jamais lue pendant
l'évaluation.

**Appariement automatique vérifiable** (Q-21) : score par paire de chaînes = similarité des noms
(distance d'édition sans casse) × similarité de topologie (nombre d'os, profondeur) × similarité
géométrique (direction des os dans la pose de reciblage) ; une paire sous
`anim.retarget.confidence_threshold` (défaut 0,7) est **signalée** et montrée en orange dans le
panneau ; aucune paire n'est prise sans être montrée. Unreal prend le nom le plus proche même faux
(CL-21).

### 3.25 Le raccord avec la physique et la poupée active (EX-16, Q-4, DEC-133, DEC-134, DEC-296, DEC-335)

**Ce qui est déjà écrit par la physique** (`027-physique` §3.14, brouillon du 2026-12-18) et que ce
design **ne réécrit pas** : l'asset de poupée, la création, les modes `Animated`, `Driven`, `Limp`
(`RagdollMode`, `RagdollState` prédit), la colonne de cibles `RagdollTargets` (rotation locale visée de
chaque liaison, poids de chaque corps, capacité fixe, lue en tranche par `physics.ragdoll_drive`), les
moteurs, la rupture, la sortie de pénétration sans coupure de branche, les niveaux de détail et le
plafond de poupées, et **le contrat de retard** de DEC-335 : aucun retard sous
`physics.ragdoll.near_distance_m` du joueur, `physics.ragdoll.far_lag_steps` pas au-delà (réglages de
`027`, pas de ce design).

**Ce que fait l'animation** dans ce contrat :

| Système | Ce qu'il fait |
|---------|---------------|
| `anim_physics_targets` (avant la physique) | écrit `RagdollTargets` par lot : la pose locale du pas en rotations de liaison, et les poids par corps venus du programme (opération `RagdollWeights`) et de la poupée active (ci-dessous) |
| `anim_after_physics` (après la physique) | **lit** `RagdollBlendedPose` (pose déjà mélangée par corps, écrite par `physics.collect`), du même pas (proche) ou du pas précédent (lointain), selon la règle de `027` ; puis solveurs tardifs et attaches |

**Le mélange animation-physique par corps appartient au module Jolt partagé** (DEC-296, DEC-346) :
l'animation **le lit seulement**, jamais ne le calcule. Sa sortie est `RagdollBlendedPose` (pose
mélangée par corps, espace du modèle, colonnes à capacité fixe, écrite par `physics.collect` seul,
`027` §3.14.2 et partie 017), lue en tranche par `anim_after_physics` (demande accordée par `027`,
partie 018). Aucun second solveur dans l'animation (Unreal en a un, spec
flux G).

**La poupée active** (DEC-133, précisée par DEC-362) : les **réflexes** (équilibre, appui, pas de
rattrapage, chute, protection de la tête, relevé, saisie, visée, réaction aux coups et aux balles) sont
ceux de la bibliothèque partagée `Trillion3D-Physics`, pilotée par `027` (§3.14.2). **L'animation n'a
aucun réflexe à elle** ; elle **choisit** :

| Ce que l'animation choisit | Mot de la bibliothèque | Par où |
|----------------------------|------------------------|--------|
| le **profil par partie** du corps (force du muscle, tenue, animé ou non) | `RAGDOLL_DRIVE` | colonne `part_profile` de `RagdollTargets`, un indice dans la table des profils nommés de l'asset ; traduite par `physics.ragdoll_drive` |
| l'**acte** demandé (se relever, s'accrocher, viser, porter…) | `RAGDOLL_ACT` | requête datée de `027` (commandes `physics.ragdoll.*`), posée par le programme d'animation (opération `RagdollAct`) ou par le jeu |
| la pose cible | `RAGDOLL_POSE` | `RagdollTargets` (§ ci-dessus) |

| Partie | Ce qu'elle fait |
|--------|-----------------|
| modes | ceux de `027` : `Animated`, `Driven`, `Limp`, `Asleep` (`RAGDOLL_ANIMATED`, `ACTIVE`, `LIMP`, `ASLEEP`) ; changement par `physics.ragdoll.set` |
| choix des actes et des profils | données du programme (états qui demandent un acte, profil par partie selon l'état) ; lit l'état de la poupée (`RagdollState`, statuts tombé, titube, appuyé…) pour enchaîner, par exemple jouer un clip de relevé quand la bibliothèque rend « relevé » |
| réglages des réflexes | `physics.ragdoll.tune.*` de `027`, défaut = celui de la bibliothèque ; aucun réglage de réflexe ici |
| banc | `prep-poupee-trillion3d` rejoue les mêmes scènes (chute, choc, balle, se relever, s'accrocher) dans Trillion3D et chez nous ; même bibliothèque, il vérifie le choix des actes et des profils |

**Sortir d'une pénétration** est à `027` §3.14.4 (table fixe de paires sans collision, limites et
contacts souples) ; aucun choix de l'animation ne coupe les collisions d'une branche (voie du brevet
Lucasfilm US 8,228,336 B2, étude 007 §15.1). Le marcheur à oscillateurs couplés de NaturalMotion (EP 1 392 556 B1)
est expiré : libre, mais non requis. Le contrôle physique appris (politiques, étude 007 §15.4 T7) est un
**pari de recherche après P8**, jamais sur le chemin critique.

**Boîtes de combat** (classe A) : `CombatBones` est défini par `t3dd_physics` (DEC-360), écrit par l'animation (§3.4) ; la physique le lit pour ses formes cinématiques de
combat, au même pas.

### 3.26 Les attaches (Q-5)

Une entité attachée à un os (arme, chapeau, caméra) porte `BoneAttach { bone: u16, offset: Placement }`
(`cosmetic`) et un `ParentLink` vers le personnage (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.12). `anim_after_physics` écrit, **par
lot**, le `Placement` local de chaque attache = pose du modèle de l'os × décalage ; la propagation
d'`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` (phase `react`) calcule le global. Aucune finalisation par personnage. Seuls les niveaux 0 et
1 ont des attaches (règle d'`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` pour la foule) ; au niveau 2, un accessoire est un **maillage
attaché à la peau** (os rigide dans la peau compacte, §3.30), sans entité. Une attache d'un personnage
qui passe au niveau 2 est **cachée** (drapeau de rendu), pas détruite ; elle reprend au retour.

### 3.26.1 Essais de cette partie

| Essai | Ce qu'il vérifie |
|-------|------------------|
| `two_bone_reaches_reachable_target_exactly` | erreur nulle à l'arrondi près pour une cible atteignable, pôle respecté |
| `leg_hinge_never_bends_backwards` | aucun angle de genou hors de la charnière sur 10⁶ cibles tirées |
| `ccd_respects_limits` | aucun os hors de son cône ni de sa torsion |
| `solver_stops_at_pixel_tolerance` | l'itération s'arrête dès la tolérance ; à 100 m, une jambe n'est pas résolue |
| `residual_is_counted_never_silent` | une cible hors de portée monte `solver_residuals` |
| `deterministic_solver_has_no_state` | en mode déterministe, deux exécutions à partir d'états différents donnent la même pose |
| `solvers_issue_no_query` | zéro requête de la physique pendant `anim_pose` |
| `ground_probe_budget_keeps_last_value` | au-delà du budget, la valeur précédente et son âge servent |
| `foot_lock_holds_contact_point` | pendant un contact annoté, l'orteil ne bouge pas de plus que la tolérance dans le repère du sol |
| `root_warp_hits_target` | la fin de la fenêtre tombe sur la cible, à la tolérance près ; aucun glissement quand le clip est immobile |
| `rig_partial_weight_runs_once` | un rig à poids 0,5 s'exécute une fois |
| `retarget_runtime_equals_cooked` | même pose en ligne et hors ligne (bit à bit sous `deterministic`) |
| `retarget_has_no_order_coupling` | l'ordre des personnages dans les lots ne change pas une pose |
| `low_confidence_chain_is_flagged` | une paire sous le seuil est signalée et listée |
| `near_character_sees_same_step_physics` | sous `physics.ragdoll.near_distance_m`, la pose physique lue est celle du pas courant |
| `far_character_sees_previous_step_physics` | au-delà, celle du pas précédent |
| `attachments_written_in_batches` | les attaches s'écrivent par lot, sans tâche par personnage |
| `ragdoll_choices_never_toggle_collisions` | l'animation n'écrit aucun filtre de collision ; elle n'écrit que `part_profile`, la pose cible et des actes |
