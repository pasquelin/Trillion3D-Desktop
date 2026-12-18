# physique — 3.13 Personnages ; 3.14 Poupées ; 3.15 Véhicules ; 3.16 Destruction ; 3.17 Effets sur GPU ; 3.18 Terrain et eau
Index : [physique](009-physique-sommaire-et-validation.md)

### 3.13 Deux mouvements de personnage (DEC-296 (3), DEC-176, Q-17)

#### 3.13.1 Deux sortes, un seul modèle d'état

| Sorte | Pour qui | Ce qu'elle est | Ce qu'elle fait mieux |
|-------|----------|----------------|-----------------------|
| `Fast` | joueur, PNJ, foule (forme allégée) | une capsule à requêtes, hors des îlots : le personnage de la bibliothèque (`CharacterVirtual` de Jolt, le module du personnage), avec sa capsule intérieure cinématique pour être vue des capteurs et des requêtes | coût minime, état petit, rejeu presque gratuit |
| `Simulated` | cas très physiques : pousser et être poussé, monter sur des objets qui bougent sous les pieds | un corps dynamique de la bibliothèque en capsule, rotation bloquée, mené par une vitesse cible | réagit à tout ce que Jolt résout |

**Qui fait quoi.** DEC-296 (3) veut deux systèmes, un rapide à requêtes et un simulé ; DEC-176 veut
« un contrôleur à nous ». La bibliothèque est à nous et sert déjà le web : le contact avec le monde
(glisser, marches, pentes, tenue au sol, être porté, pousser avec une force bornée, s'accroupir) est
**le sien**, complété par la demande D-14 (N personnages, en tâches, état sauvé). Le moteur Rust garde
ce qu'elle n'a pas : l'état ECS, la **vitesse libre** et les **contraintes du jeu** (§3.13.2). Question
Q-1 au mainteneur (partie 018).

Les deux ont **le même état par pas, les mêmes contraintes, les mêmes réglages** : un jeu qui passe de
l'un à l'autre ne change pas de sensation sans changer un réglage (PHY-F32). Unreal a trois systèmes,
avec des défauts différents (PHY-F18, PHY-F32).

#### 3.13.2 Le besoin, et la forme choisie (EX-27, EX-28)

**Le besoin, sans emprunt.** Un personnage reste sur un sol qu'il peut gravir et glisse sur un sol trop
raide. Il tombe sous la gravité quand rien ne le retient, flotte dans l'eau, avance selon l'intention du
joueur, reçoit des forces du jeu (vent, explosion, courant) et peut être retenu par le jeu (échelle,
corde, rail, chemin). Tout cela se rejoue au pas fixe.

**La forme : des contraintes composées, pas une table d'états.** Le personnage n'a **aucun état
nommé** qui change ses lois. À chaque pas, un seul calcul :

1. une **vitesse libre** : vitesse du pas d'avant, plus les **accélérations** du pas (gravité, poussée
   d'Archimède et traînée selon la fraction immergée, forces du jeu), plus l'**intention** du joueur
   bornée par l'adhérence ;
2. un **ensemble de contraintes**, rassemblé à neuf à chaque pas : contraintes **unilatérales** (« ne
   pas entrer ») venues des contacts, contraintes **bilatérales** (« rester sur ») venues du jeu ;
3. une **projection** : le déplacement retenu est le plus proche du déplacement libre qui respecte
   toutes les contraintes du pas : les contraintes du jeu en Rust, les contacts dans la bibliothèque
   (§3.13.3, étapes 2 et 4).

Chaque comportement du besoin est une **quantité mesurée** ou une **contrainte**, jamais un état :

| Besoin | Ce qui le produit | Mesuré ou écrit par |
|--------|-------------------|---------------------|
| rester sur un sol praticable | plan du sol, unilatéral, avec le frottement de son matériau ; plus une contrainte de **tenue au sol** : en descente, le déplacement ne quitte pas le sol tant que la chute reste sous `physics.character.ground_hold_m` | la sonde de sol (étape 4) |
| glisser sur une pente trop raide | le plan d'une surface plus raide que `physics.character.max_slope_deg` devient un **mur** : sa normale est mise à l'horizontale, l'intention ne peut pas y monter, la gravité fait glisser | la sonde de sol |
| tomber | aucune contrainte ne retient le corps : la gravité agit seule | rien à écrire |
| flotter, nager | `immersion` ∈ [0, 1], fraction de la capsule dans un volume de fluide : poussée et traînée proportionnelles | une requête de volume dans l'eau de P6 |
| se déplacer sans gravité | `gravity_scale` = 0 dans les limites de capsule | le jeu, par action datée |
| échelle, rail, corde, chemin | une contrainte bilatérale du jeu : sur un **axe**, sur une **courbe**, ou à une **distance** au plus d'un point | le jeu ou la navigation de P6, par action datée |
| vent, explosion, courant | une **force** du jeu, en m/s², avec un pas de fin | le jeu, par action datée |
| être placé, être lancé | une écriture datée de la position ou de la vitesse, comme pour tout composant prédit | le jeu, par action datée |
| se baisser, ralentir | les **limites de capsule** : capsule, vitesse et accélération maximales, `gravity_scale` | le jeu, par action datée |

**Pourquoi cette forme fait mieux.** Une table d'états oblige à écrire chaque transition et chaque
mélange de cas (nager sur une pente, être sur un rail dans le vent). Ici, les cas se composent seuls :
plusieurs contraintes et plusieurs forces s'additionnent dans le même calcul. Un jeu ajoute un
comportement en ajoutant une force ou une contrainte, jamais un état. Le rejeu ne garde que des nombres.

**L'état par pas.** Un composant prédit, `CharacterState`, à taille fixe, **plafonnée à
`CHARACTER_STATE_MAX_BYTES` = 384 octets** (six lignes de cache). Compte : vitesse 12 o, contact au sol
24 o, porteur 36 o, immersion 4 o, forces 4 × 24 o, contraintes 4 × 40 o, limites 20 o, consigne 16 o,
soit ≈ 368 o. Test `character_state_size_capped` : `size_of::<CharacterState>()` ≤ 384, vérifié à la
compilation ; une hausse demande de changer la constante, donc la tête de ce design :

| Champ | Contenu |
|-------|---------|
| position | dans `Placement` (P1), `f64` |
| vitesse | `Vec3`, m/s |
| contact au sol | `GroundContact` : normale, corps (`BodyKey`), matériau, praticable ou non ; vide si rien |
| porteur | corps qui porte le personnage et pose relative, s'il y en a |
| immersion | fraction de la capsule dans un fluide, de 0 à 1 |
| forces du jeu | jusqu'à `CHARACTER_FORCES_MAX` `CharacterForce` : source, accélération, pas de fin |
| contraintes du jeu | jusqu'à `CHARACTER_CONSTRAINTS_MAX` `HoldConstraint` : axe, courbe ou distance |
| limites de capsule | `CapsuleLimits` : hauteur et rayon de la capsule, vitesse et accélération maximales, `gravity_scale` |
| intention du pas | `CharacterSteer` : direction voulue, impulsion verticale voulue ; **une seule action datée par pas** (EX-28) |

- **L'état ne change que par le pas et par des actions datées.** Aucune écriture directe : c'est ce qui
  rend la prédiction possible. Un jeu écrit en Rust un système prédit, déclaré par son module, qui
  ajoute forces et contraintes avant `physics.characters`.
- L'état est entier, copiable, dans la photo, rejoué par P1. Unreal dérive sa vitesse du déplacement
  obtenu et lie le mouvement au temps de frame du client (PHY-F17) ; ici, tout est au pas fixe.
- La spec relève une organisation de l'état (EX-28) ; ce design garde le besoin et la règle « une seule
  action datée par pas », pas l'organisation.

#### 3.13.3 Le personnage rapide, pas à pas

À chaque pas, système `physics.characters`, famille `physics_characters` (prédite, quota fixe) :

1. **Vitesse libre (Rust).** Accélérations du pas (gravité × `gravity_scale`, fluide × `immersion`,
   forces du jeu), puis intention : la vitesse tend vers la direction voulue × vitesse maximale, à
   l'accélération maximale × adhérence. Adhérence = la plus grande de trois valeurs : le frottement
   du matériau du sol s'il est praticable, `immersion`, `physics.character.free_grip`. Unités : m/s
   et m/s², sur `dt` fixe.
2. **Contraintes du jeu (Rust).** La vitesse est projetée sur chaque `HoldConstraint` : sur un axe, on
   garde la composante le long de l'axe, plus un rappel vers l'axe ; sur une courbe, la tangente ; sur
   une corde, on retire la composante qui éloigne du point au-delà de `max_m`. Fonction pure,
   `project_on_holds`.
3. **Mot `CHARACTER_MOVE` (Rust).** La vitesse résultante part dans le tampon de commande de la région.
4. **Contact avec le monde (bibliothèque, dans `jolt_step`).** `moveCharacter` déplace la capsule :
   glissement sur les murs, marches jusqu'à `physics.character.step_height_m`, pentes jusqu'à
   `physics.character.max_slope_deg` (au-delà, la surface est un mur et la gravité fait glisser),
   tenue au sol en descente jusqu'à `physics.character.ground_hold_m`, plate-forme qui le porte,
   poussée des corps dynamiques avec une force bornée par `physics.character.push_impulse_max_ns` / s,
   accroupi là où la place le permet (le module du personnage). Les plates-formes cinématiques ont bougé
   avant (§3.7.3) : le défaut d'un personnage qui flotte au-dessus d'un ascenseur qui descend (spec
   CL-22) est un test de contrat du pont.
5. **Lecture (Rust).** `physics.collect` lit l'état du personnage (`jolt_character` : présent, pieds,
   état du sol, vitesse du sol, accroupi) et écrit `CharacterState`, `GroundContact` et `Placement`.
   La normale, le corps et le matériau du sol sont la demande D-14.

**Forme allégée pour la foule** (T-IA-7, étude `004-…` §2.9) : moins d'itérations de collision, ni
marches ni plates-formes ; réglage par personnage de la bibliothèque (demande D-14). P6 la choisit par
personnage.

#### 3.13.4 Le personnage simulé

Un corps dynamique de la bibliothèque en capsule, rotation bloquée (demande D-14 : axes permis à
l'ajout), mené par une **vitesse cible** calculée comme au §3.13.3 (étapes 1 et 2) : la différence de
vitesse devient une impulsion bornée, datée, en mot `IMPULSE`. L'appui se lit sur les contacts du pas
(événements) plus une sonde de sol en fenêtre W1. Il pousse et il est poussé.

#### 3.13.5 Un pas de retard, et la prédiction pour le joueur (DEC-330, Q-2)

- Tout corps s'affiche avec un pas de retard au plus : le temps de calculer un pas (`frame.md` §3.9,
  §3.12).
- **Le personnage du joueur** porte le commutateur `LatePresented` de P1 par défaut. La physique
  fournit sa **fonction de présentation tardive** : à l'heure de l'image, elle lit l'entrée la plus
  récente (P2) et l'état publié, et demande à la bibliothèque **un pas partiel** du personnage rapide,
  sans rien écrire dans le monde (demande D-14 : aperçu d'un déplacement). L'image montre ce résultat ; l'écart avec le pas suivant se résorbe par
  `frame.late.blend_ticks` (`frame.md` §3.12). La simulation seule décide.
- Unreal affiche ses corps deux pas fixes en retard (PHY-F2). Banc : C-7 (`bench/latence`, P2).

#### 3.13.6 Mesures et tests des personnages

| Mesure ou test | Ce qu'il montre | Seuil |
|----------------|-----------------|-------|
| `prep-physique-personnages` | capsules par ms : celui de la bibliothèque, celui de Rapier en repère ; 1 à N cœurs (D-14) ; 10, 10³, 10⁴ personnages | publié |
| `character_same_at_any_rate` | même trajectoire quelle que soit la cadence d'écran | identique |
| `character_iterations_fixed` | nombre d'itérations de collision du personnage indépendant de la machine | constant |
| `character_rides_descending_lift` | aucun écart vertical sur un ascenseur qui descend | ≤ peau de la capsule |
| `character_cases_compose` | nager sur une pente, tenir un rail dans le vent : aucune règle propre au cas, même résultat que la somme des contraintes et des forces | identique |
| `character_steep_slope_slides` | sur une pente plus raide que le seuil, l'intention ne fait pas monter ; la gravité fait glisser | — |
| `character_state_size_capped` | `size_of::<CharacterState>()` ne dépasse pas `CHARACTER_STATE_MAX_BYTES`, vérifié à la compilation | 384 o |
| `character_pushes_bounded` | la poussée ne dépasse pas la force de la bibliothèque | — |
| `character_resim_cheap` | rejouer 6 pas de 10³ personnages tient dans le budget de la rafale | mesuré |
| `late_presentation_writes_nothing` | la prédiction d'affichage n'écrit pas l'état | — |

**Unreal fait** un balayage de capsule en série sur le fil du jeu, jusqu'à 8 itérations par sous-pas de
0,05 s, vitesse déduite du déplacement (PHY-F8, PHY-F17). **Nous faisons** le personnage de la
bibliothèque, en tâches parallèles (D-14), au pas fixe, avec la vitesse et les contraintes du jeu en Rust. **Gain attendu** : coût par personnage divisé par le nombre de cœurs ;
rejeu exact. **Banc** : `prep-physique-personnages`.

### 3.14 Poupées et raccord avec l'animation

#### 3.14.1 L'asset de poupée (EX-25)

Cuit par P4 (§3.19) : une liste de corps (un par os, formes primitives : sphère, boîte, capsule,
capsule conique, enveloppe convexe) ; une liste de liaisons (`SwingTwist` le plus souvent) avec leur
repère dans chaque corps, limites, moteurs, seuils de rupture et de déformation ; une **table fixe de
paires sans collision** ; des **profils nommés** (de liaison, de pilotage) ; et sa **classe** :
`gameplay` (le résultat compte pour le jeu : composants prédits, simulé partout, serveur compris) ou
`presentation` (seulement vu : composants cosmétiques, jamais simulé sur un hôte sans sortie d'image,
donc ni sur un serveur, `ecs.md` §3.20). Les bornes d'affichage d'un personnage sont celles de
l'animation (bornes cuites par clip, DEC-335) : l'asset n'en porte aucune.

#### 3.14.2 Création, pilotage, mélange : la bibliothèque

La bibliothèque a des **poupées actives** complètes (le module des poupées, les modules des poupées) : la poupée de
Jolt sur des emplacements de corps, pilotée par partie, avec des réflexes (équilibre, appui, pas de
rattrapage, chute, protection de la tête, relevé, saisie, visée, réaction aux coups et aux balles,
marche, nage, port d'objets) et des **actes** demandés par le jeu (`RAGDOLL_ACT`). Le moteur Rust ne
refait rien de cela.

| Besoin | Mots de la bibliothèque (la disposition des mots) | Côté Rust |
|--------|-------------------------------------------|-----------|
| créer une poupée | `RAGDOLL` puis ses parties (`PART_WORDS`) | l'asset cuit (§3.14.1) traduit en mots, un seul lot |
| modes | `RAGDOLL_ANIMATED`, `RAGDOLL_ACTIVE`, `RAGDOLL_LIMP`, `RAGDOLL_ASLEEP` | `RagdollState.mode` ; nos `Animated`, `Driven`, `Limp` en sont les trois premiers ; `ASLEEP` sert le niveau de détail |
| pose cible | `RAGDOLL_POSE` par partie ; `RAGDOLL_JOINT_POSE` | `RagdollTargets` lu en tranche, sans copie (T-PHY-15) |
| profil par partie (demande de 019) | `RAGDOLL_DRIVE` : force du muscle, tenue (0 à 1), animé ou non, par partie | la table des **profils nommés** de l'asset donne ces valeurs ; la colonne `part_profile` de `RagdollTargets` choisit un profil par partie et par pas ; un indice hors de la table est refusé et compté ; test `ragdoll_part_profile_applies` |
| mélange animation-physique par corps (DEC-296) | la tenue par partie (`hold`) et le mode animé par partie | **propriétaire : la bibliothèque** ; `physics.collect` lit son état (`jolt_ragdolls`, `jolt_ragdoll_words`) et l'écrit dans `RagdollBlendedPose` ; l'animation (019) lit seulement |
| regard, visée, saisie | `RAGDOLL_TARGET` (`LOOK`, `AIM`, `GRAB`), `RAGDOLL_WEAPON` | commandes `physics.ragdoll.*` datées |
| coups et balles | `RAGDOLL_SHOT`, `RAGDOLL_COLLISION` (`STRUCK`), événement `EVENT_STRUCK` | `RagdollStruck` (§3.9.2) |
| réglages des réflexes | `RAGDOLL_TUNE` (près de 600 réglages, `RagdollTune`), `RAGDOLL_LIMITS` | réglages déclarés `physics.ragdoll.tune.*`, défaut = celui de la bibliothèque |
| rupture et arrachement des liaisons | le module de cassure des poupées, le module de cassure des poupées | statut `RAGDOLL_STATUS_BROKEN`, `TORN` lu et publié |
| état | statuts (`RAGDOLL_STATUS_*` : tombé, titube, appuyé, saisit, nage, porté…) | `RagdollState`, prédit |

- **Création** : un seul lot de mots. Si les capacités manquent : refus dit
  (`physics.capacity_exceeded`), jamais un « rien ».
- **Moteurs à ressort mou** (fréquence, amortissement : `TUNE_MUSCLE_FREQUENCY`,
  `TUNE_MUSCLE_DAMPING`), pas de vitesse et de position par muscle, priorités de liaison de la racine
  vers les feuilles (Jolt : `CalculateConstraintPriorities`, notes de 5.5.0).
- **Les réflexes de l'animation (019).** Le design de l'animation écrit des réflexes en Rust au-dessus
  de Jolt (DEC-133). La bibliothèque les a déjà : question Q-3 au mainteneur (partie 018).

#### 3.14.3 Aucune correction des liaisons après le calcul (Q-16)

Unreal corrige ses liaisons après la résolution (« projection »), active par défaut (spec flux G). Le
mainteneur l'a retirée (DEC-345, DEC-346, DEC-264) : des **sous-pas par îlot** pour l'îlot du ragdoll
(îlot difficile par chaîne, §3.7.4) et des priorités de liaison tiennent les chaînes, sans correction
« semi-physique ». Test : `ragdoll_chain_holds_without_projection` (chaîne de 20 os sous un choc, écart
de liaison sous un seuil mesuré).

#### 3.14.4 Sortir d'une pénétration sans couper une branche

Le brevet US 8,228,336 (Lucasfilm) couvre la coupure des collisions d'une branche interpénétrée puis
leur remise (étude d'animation `007-…`). **Notre voie** : la table de paires sans collision est
**fixe**, cuite avec l'asset ; une pénétration se résout par les limites des liaisons et des contacts
souples (sous-pas), jamais par une coupure temporaire de branche. Test :
`ragdoll_neighbours_never_collide`, `ragdoll_exits_penetration_without_toggling`.

#### 3.14.5 Latence avec l'animation (DEC-335, animation `EX-16`, `Q-4`)

| Poupée | Ordre dans le pas | Retard |
|--------|-------------------|--------|
| proche du joueur (distance < `physics.ragdoll.near_distance_m`) | animation avant la physique (cibles) → `physics.ragdoll_drive` → solveur → animation après la physique lit `RagdollBlendedPose` **du même pas** | aucun |
| lointaine | l'animation lit `RagdollBlendedPose` **du pas précédent** (`physics.ragdoll.far_lag_steps`) | un pas |

La distance au joueur se lit sur des positions prédites, et l'ordre des poupées par distance est trié
(bits de la distance, puis `BodyKey`) : le choix est rejouable.

#### 3.14.6 Niveaux de détail et plafond

- Au loin, la bibliothèque met la poupée en pause (`RAGDOLL_ASLEEP` : elle attend endormie, ses voisins
  ne la réveillent pas, `ragdollPaused`). Un **squelette réduit** (moins de corps) demande la
  correspondance de squelettes de Jolt (étude `005-…` §2.14) : demande D-15.
- Au-delà de `physics.ragdoll.max_active` poupées pilotées, les plus lointaines passent en `Limp`
  puis dorment. Choix trié, rejouable.

**Unreal fait** un second solveur dans le graphe d'animation, avec ses propres itérations, à côté du
solveur du monde (spec flux G constat d). **Nous faisons** un seul solveur, une pose cible en tranche,
aucun retard près du joueur. **Gain attendu** : un seul jeu de réglages ; pas de second solveur à
payer. **Banc** : `prep-physique-moteurs` (16 piles de 10 poupées à moteurs, la scène du banc de Jolt,
étude `004-…` §2.7) ; `prep-anim-ik` (P6).

#### 3.14.7 Formes de combat (demande de l'animation, §13.3)

- L'animation écrit `CombatBones` (classe A, prédit) : la pose des seuls os de combat, au pas.
- `physics.intake` crée, à l'arrivée de `CombatBones` sur un personnage, un **corps cinématique** par os
  de combat, dont la forme est cuite dans l'asset de ragdoll (classe `gameplay`).
- À chaque pas, `physics.kinematic_targets` (système 3, §3.7.1, avant `physics.solve`) donne la pose de
  l'os comme cible du corps cinématique (mot `MOVE_KINEMATIC`), sans lire la pose complète.
- `CombatBones` est **défini dans `t3dd_physics`** et écrit par l'animation (DEC-360) : plus de boucle
  entre crates.
- Profil `combat` : réponse `report` contre les profils de corps et de personnage ; le contact est
  signalé, rien n'est poussé. Les coups se lisent dans les événements triés (§3.9).
- Le système tourne aussi sur un serveur : `CombatBones` est calculé sans GPU.
- Test `combat_shapes_follow_bones_same_step` : la forme est à la pose de l'os du même pas, sur x86-64
  et arm64.

### 3.15 Véhicules (module `vehicle`, éteint par défaut, DEC-176)

- **La bibliothèque les fait** (le module des véhicules, le module des véhicules, le module des véhicules,
  le module des véhicules, le module des véhicules, le module des véhicules) : la contrainte de
  véhicule de Jolt sur un corps, à roues, à chenilles ou moto ; moteur, boîte, embrayage,
  différentiels, suspension, barres anti-roulis ; les roues lisent le frottement du sol, un pneu
  bloqué glisse. La contrainte est résolue par Jolt **dans chaque pas de collision** : les véhicules
  sont donc appelés à chaque sous-pas (DEC-345) sans crochet à nous.
- **Le module `vehicle` en Rust** garde : les composants (`Vehicle`, état lu), les commandes
  (`vehicle.*` → mots `VEHICLE`, `VEHICLE_TUNE`, `UNVEHICLE`, `DRIVE`), les réglages, la lecture de
  l'état (`jolt_vehicles`, `jolt_vehicle_words`) dans `physics.collect`. Aucune roue à nous, aucun
  balayage par la porte.
- **Gravats légers** : la caisse s'enfonce sur une pièce légère prise entre deux lourdes (en-tête de
  Jolt, spec flux F point 13). Demande D-15 : échelle de masse inverse de contact entre le profil
  « roue » et le profil « débris » (`ContactSettings::mInvMassScale1` et `2` de Jolt). Test :
  `vehicle_on_light_debris`.
- **État** : celui que la bibliothèque sauve déjà (`saveVehicle`, le module de passation d'état), rangé dans la photo
  avec `SolverState` ; commandes de conduite datées.
- **Unreal fait** des véhicules par rappel de simulation sur le fil physique (spec flux K point 7).
  **Nous faisons** les véhicules de la bibliothèque, les mêmes au web et en natif. **Banc** :
  `prep-physique-vehicules` (stabilité à haute vitesse, rapports de masse, temps par véhicule).

### 3.16 Destruction (module `destruction`, éteint par défaut)

- **Préfracturée** : P4 cuit les morceaux (enveloppes convexes) et un **graphe de soutien** (qui tient
  qui, ancrages au sol) (étude `004-…` §2.11, T-PHY-13).
- **Ce module reste en Rust** : la bibliothèque ne casse que des liaisons (§3.7.12) ; la destruction
  d'objets est une logique de jeu sur des données cuites, qui crée et retire des corps par mots `ADD`
  et `REMOVE`. Elle ne double rien.
- **Dégâts** : une action datée (`destruction.damage.add` : point, impulsion, graine) ou une impulsion de
  contact au-dessus d'un seuil, lue dans les événements (`EVENT_BEGIN`, impulsion). Le dégât va aux **liens du morceau touché**
  par le point d'impact, sans rayon qui retire ou divise des morceaux. Les liens accumulent les dégâts ;
  au-delà du seuil, ils cassent ; les morceaux qui ne tiennent plus à un ancrage (connexité du graphe,
  sans simulation de contraintes par nœud) deviennent des corps dynamiques, en un lot, au pas suivant.
  C'est la voie hors de US 8,152,613 (§8 « Brevets » de la tête).
- **Cassure limitée à l'exécution** : un objet simple **entier** se coupe par des plans tirés d'une graine
  (Philox de `t3dd_math::draw`). Le nombre de cassures d'un pas suit le quota de la famille
  `destruction_fracture` (budget `frame.family.destruction_fracture.budget_permille`, quota relevé par
  l'autorité) ; les suivantes attendent le pas d'après, dites.
- **Éclats** : au-delà de `destruction.debris_bodies_max` corps, les plus petits morceaux deviennent une
  **liste d'éclats** (forme, vitesse, matière) écrite **une fois** pour les effets sur GPU, sans retour
  (T-EFX-19, DEC-174).
- **Réseau** : seuls les dégâts et la graine voyagent ; chaque machine refait les mêmes morceaux.
- **Brevets** : US 8,152,613 (Sony) lu ; voie hors revendication ci-dessus. US 2017/0124225 (Microsoft) :
  abandonnée (§8 « Brevets » de la tête).
- **Unreal fait** des collections de géométries à niveaux de grappes, seuils de dégâts par niveau, cassures
  illimitées par défaut (spec flux K point 7). **Nous faisons** un graphe cuit, une cassure bornée par pas,
  des éclats en effets. **Banc** : `prep-physique-destruction` (morceaux par ms ; mur de 1 000 morceaux).

### 3.17 Effets sur GPU : le contrat (DEC-174, T-PHY-9)

- **Ce que la physique publie** : à chaque pas où un corps a bougé, la **liste des collisionneurs
  d'effets** (sphères, capsules, boîtes, enveloppes convexes simplifiées, références aux tuiles de hauteur
  du terrain), en `f32` relatifs à la caméra ou à la région, écrite par un système **cosmétique**
  (`physics.effects_colliders`). P2 la copie vers la carte graphique par son chemin ordinaire.
- **Ce que les effets font** : tissu, cheveux, fluides, petits éclats tournent sur GPU (P6), lisent cette
  liste, **n'écrivent jamais** la physique de jeu. Le vent vient du champ météo du ciel (DEC-334) ; une
  explosion est une impulsion datée pour les corps, plus un événement pour les effets.
- **Deux versions** par effet, choisies par le répartiteur de DEC-173 ; repli processeur à budget réduit,
  visible (`physics.status`, module bloqué de `core.md`).
- **Brevet US 10,614,541** : aucun pipeline rigide partagé. Un effet fait tout son calcul sur GPU ; le
  processeur ne génère pas ses îlots, ne filtre pas ses paires, ne gère pas ses déclencheurs. Les solveurs
  d'effets de P6 écartent aussi US 10,776,532 et US 11,256,835 (masses coupées par contact).
- **Aucun corps de jeu sur GPU** (T-NON-15) : un résultat d'effet n'entre jamais dans la simulation.
- **Corps mous de jeu** : ceux de la bibliothèque (le module des corps mous : tissus, cordes, volumes, solveurs
  bornés ; commande `SOFT`, état `jolt_soft`). Le moteur Rust en tient les composants et les commandes
  `physics.soft.*` ; il n'écrit aucun solveur de corps mou. Les effets cosmétiques restent sur GPU.

### 3.18 Terrain et eau

**Collision du terrain (terrain `EX-11`, `EX-25`, `Q-11`) : la bibliothèque.**
- Un **champ de hauteur** par tuile de terrain (`ADD` d'une forme `heightField`), un matériau par carré,
  des trous jamais touchés par un contact, un rayon, une roue ni le personnage (le module du terrain,
  le module du terrain).
- **Modification en jeu** : `physics.heightfield.set` (cellule, rectangle, hauteurs, matériaux, pas visé)
  écrit le mot `HEIGHT_FIELD_WRITE` : la bibliothèque réécrit la zone en place, relève le personnage et
  les poupées posés (le module du terrain) et réveille ce qui reposait dessus (`wakeAbout`).
- **Trou** : `HEIGHT_FIELD_HOLE` (255) dans la bibliothèque ; `MATERIAL_HOLE` du terrain (`EX-63`) est
  traduit en ce mot par le pont.

**Flottaison (T-PHY-14, T-MON-12) : la bibliothèque.**
- `jolt_water_query` liste les morceaux des corps éveillés qui touchent l'eau ; la bibliothèque ajuste
  à chaque morceau son plan d'eau tiré du modèle de vagues (le module de flottaison, le modèle de vagues) ;
  une commande `BUOYANCY` pousse chaque corps au centre de poussée de ses morceaux, volume immergé
  **exact** (le module de flottaison) ; la boue retient ce qui s'y enfonce (le module de flottaison).
- **Côté Rust** : `physics.buoyancy` lit la liste, écrit le modèle de vagues de l'eau de P6
  (`jolt_wave_buffer`) et la commande `BUOYANCY`, dans le pas.
- **Déterminisme** : le modèle de vagues est évalué par la bibliothèque, sur le processeur ; sous
  l'option de déterminisme (D-6), le même sur toute machine. L'eau de P6 donne ses paramètres, pas ses
  hauteurs (demande à P6, §2.7 de la partie 010).
- **Coût** : proportionnel aux corps dans l'eau ; un monde sans eau ne planifie rien.

### 3.18.1 Tests des poupées, des véhicules, de la destruction, du terrain et de l'eau

| Test | Ce qu'il prouve |
|------|-----------------|
| `ragdoll_created_in_one_lot` | une poupée de 20 os entre en un seul lot de mots `RAGDOLL` |
| `ragdoll_targets_no_copy` | la tranche des poses cibles est lue sans copie intermédiaire (aucune allocation, aucune recopie par os) |
| `ragdoll_near_has_no_lag` | près du joueur, l'animation lit la pose physique du même pas |
| `ragdoll_far_lags_one_step` | au loin, un pas de retard, réglable |
| `ragdoll_cap_is_replayed` | le choix des poupées pilotées au-delà du plafond est le même au rejeu |
| `ragdoll_exits_penetration_without_toggling` | une poupée née en pénétration en sort sans qu'aucune paire de la table ne change |
| `vehicle_on_light_debris` | un véhicule de 1 500 kg sur des gravats de 1 kg ne s'enfonce pas |
| `vehicle_same_web_and_native` | même trajectoire avec le module web et la bibliothèque native, sur sol plat, option de déterminisme (D-6) |
| `vehicle_sleeps_when_idle` | un véhicule arrêté dort après `vehicle.sleep_idle_s` |
| `fracture_same_from_seed` | mêmes dégâts et même graine : mêmes morceaux sur deux machines |
| `fracture_budget_holds` | jamais plus de cassures que le quota de la famille dans un pas ; le reste attend, compté ; même quota au rejeu |
| `debris_over_cap_become_shards` | au-delà du plafond, les éclats partent en liste pour les effets, sans retour |
| `heightfield_update_wakes_bodies` | une retouche (`HEIGHT_FIELD_WRITE`) réveille les corps posés dans le rectangle ; aucun ne traverse |
| `hole_test_is_unique` | collision et terrain décident un trou par la même valeur |
| `buoyancy_costs_nothing_without_water` | aucun système planifié sans corps dans l'eau |
| `buoyancy_is_replayed` | même flottaison au rejeu, vagues évaluées par la bibliothèque sur le processeur |
| `effects_never_write_game_physics` | aucun chemin d'écriture d'un effet vers la physique de jeu (contrôle de structure des dépendances) |

### 3.18.2 Ce que chaque module coûte quand il est pris mais éteint

| Module | Éteint pendant le jeu | Test |
|--------|-----------------------|------|
| `vehicle` | aucun système, aucun mot `VEHICLE` | `vehicle_off_costs_nothing` |
| `destruction` | aucun système ; les graphes cuits restent sur le disque | `destruction_off_costs_nothing` |
| `cloth`, `fluids` (P6) | aucune lecture de la liste des collisionneurs ; `physics.effects_colliders` non planifié | `effects_colliders_not_planned_without_reader` |

Un module éteint ne laisse aucune trace dans le graphe du pas : ses systèmes sont retirés par le lot de
service de P1 (`frame.md` §3.8).
