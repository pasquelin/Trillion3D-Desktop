# physique — 3.13 Personnages ; 3.14 Poupées ; 3.15 Véhicules ; 3.16 Destruction ; 3.17 Effets sur GPU ; 3.18 Terrain et eau
Index : [physique](009-physique-sommaire-et-validation.md)

### 3.13 Deux mouvements de personnage (DEC-296 (3), DEC-176, Q-17)

#### 3.13.1 Deux sortes, un seul modèle d'état

| Sorte | Pour qui | Ce qu'elle est | Ce qu'elle fait mieux |
|-------|----------|----------------|-----------------------|
| `Fast` | joueur, PNJ, foule (forme allégée) | une capsule déplacée par des requêtes de la porte, hors du solveur, avec un corps cinématique intérieur pour être vue des capteurs et des requêtes | coût minime, en lots, état minuscule, rejeu presque gratuit |
| `Simulated` | cas très physiques : pousser et être poussé, monter sur des objets qui bougent sous les pieds | un corps dynamique en capsule, rotation bloquée, mené par une vitesse cible | réagit à tout ce que le solveur résout |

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
   toutes les contraintes du pas (§3.13.3, étape 2).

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

1. **Vitesse libre.** Accélérations du pas (gravité × `gravity_scale`, fluide × `immersion`, forces
   du jeu), puis intention : la vitesse tend vers la direction voulue × vitesse maximale, à
   l'accélération maximale × adhérence. Adhérence = la plus grande de trois valeurs : le frottement
   du matériau du sol s'il est praticable, `immersion` (on nage contre le fluide),
   `physics.character.free_grip`. Unités : m/s et m/s², sur `dt` fixe.
2. **Déplacement par plans, en lots.** Les itérations sont **synchrones entre personnages** : à
   l'itération i, **tous** les personnages qui n'ont pas fini font leur balayage de capsule dans **un
   seul lot** de la porte, sur l'instantané du pas. Puis chacun, en parallèle, rassemble ses plans de
   contact (un recouvrement, dans le lot suivant), y joint les contraintes du jeu et la tenue au sol, et
   calcule le déplacement le plus proche du voulu
   qui respecte tous les plans, puis retire de la vitesse la part qui entre dans les surfaces. C'est la
   résolution de plans que Box3D publie pour son contrôleur (`CastMover`, `CollideMover`,
   `SolvePlanes`, `ClipVector`, documentation de Box3D, étude `004-…` §2.9), écrite par nous en Rust. Au
   plus `physics.character.max_iterations` itérations, nombre **fixe** : un personnage qui a fini saute
   les suivantes, le résultat ne dépend pas de la machine.
3. **Marches.** Bloqué par un obstacle plus bas que `physics.character.step_height_m` : trois
   balayages (monter, avancer, redescendre) dans les lots suivants.
4. **Sol.** Une sonde vers le bas (rayon épais) mesure `GroundContact` : normale, corps, matériau,
   praticable si la pente est sous `physics.character.max_slope_deg`. La tenue au sol et le mur des pentes
   raides du pas suivant en découlent (§3.13.2) ; aucun état n'est posé.
5. **Plate-forme.** Les plates-formes cinématiques ont bougé avant (§3.7.3) : le personnage reçoit leur
   déplacement du pas. Le défaut de Jolt, un personnage qui flotte au-dessus d'un ascenseur qui
   descend (spec CL-22), n'arrive pas.
6. **Pousser.** Contre un corps dynamique, une impulsion bornée par
   `physics.character.push_impulse_max_ns` entre dans le lot d'entrée du solveur, au même pas.
7. **Sortie de pénétration.** Un départ en pénétration (drapeau de la requête) se résout par les plans,
   avec un déplacement de sortie borné par une distance réglée.
8. **Écriture.** `CharacterState` et `Placement` ; le corps cinématique intérieur prend la cible
   `target_pose` du pas (il pousse ce qu'il touche dans le solveur, et il est vu des capteurs).

**Forme allégée pour la foule** (T-IA-7, étude `004-…` §2.9) : un seul balayage par pas, ni marches ni
plates-formes. P6 le choisit par personnage.

#### 3.13.4 Le personnage simulé

Un corps `Dynamic` en capsule, rotation bloquée (axes bloqués), mené par une **vitesse cible** calculée
comme au §3.13.3 (étape 1), puis projetée sur les contraintes du jeu : la différence de vitesse devient une impulsion bornée,
datée, au lot d'entrée. L'appui se lit sur la sortie du solveur (contacts du pas) plus une sonde. Il
pousse et il est poussé. Jolt propose un personnage de même idée (un corps qui ne fait que de la
translation et reste droit, spec flux H) ; le nôtre est au-dessus de `SolverBackend`, identique quel que
soit le solveur.

#### 3.13.5 Un pas de retard, et la prédiction pour le joueur (DEC-330, Q-2)

- Tout corps s'affiche avec un pas de retard au plus : le temps de calculer un pas (`frame.md` §3.9,
  §3.12).
- **Le personnage du joueur** porte le commutateur `LatePresented` de P1 par défaut. La physique
  fournit sa **fonction de présentation tardive** : à l'heure de l'image, elle lit l'entrée la plus
  récente (P2) et l'état publié, et refait **un pas partiel** du personnage rapide sur l'instantané
  publié, sans rien écrire. L'image montre ce résultat ; l'écart avec le pas suivant se résorbe par
  `frame.late.blend_ticks` (`frame.md` §3.12). La simulation seule décide.
- Unreal affiche ses corps deux pas fixes en retard (PHY-F2). Banc : C-7 (`bench/latence`, P2).

#### 3.13.6 Mesures et tests des personnages

| Mesure ou test | Ce qu'il montre | Seuil |
|----------------|-----------------|-------|
| `prep-physique-personnages` | capsules par ms : le nôtre, celui de Jolt, celui de Rapier ; 1 à N cœurs ; 10, 10³, 10⁴ personnages | le nôtre retenu s'il n'est pas battu au-delà du bruit ; sinon écart dit |
| `character_same_at_any_rate` | même trajectoire quelle que soit la cadence d'écran | identique |
| `character_queries_fixed_count` | nombre de requêtes indépendant de la machine | constant |
| `character_rides_descending_lift` | aucun écart vertical sur un ascenseur qui descend | ≤ peau de la capsule |
| `character_cases_compose` | nager sur une pente, tenir un rail dans le vent : aucune règle propre au cas, même résultat que la somme des contraintes et des forces | identique |
| `character_steep_slope_slides` | sur une pente plus raide que le seuil, l'intention ne fait pas monter ; la gravité fait glisser | — |
| `character_state_size_capped` | `size_of::<CharacterState>()` ne dépasse pas `CHARACTER_STATE_MAX_BYTES`, vérifié à la compilation | 384 o |
| `character_pushes_bounded` | l'impulsion de poussée ne dépasse pas son plafond | — |
| `character_resim_cheap` | rejouer 6 pas de 10³ personnages tient dans le budget de la rafale | mesuré |
| `late_presentation_writes_nothing` | la prédiction d'affichage n'écrit pas l'état | — |

**Unreal fait** un balayage de capsule en série sur le fil du jeu, jusqu'à 8 itérations par sous-pas de
0,05 s, vitesse déduite du déplacement (PHY-F8, PHY-F17). **Nous faisons** des itérations synchrones en
lots parallèles, au pas fixe. **Gain attendu** : coût par personnage divisé par le nombre de cœurs ;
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

#### 3.14.2 Création, pilotage, mélange

- **Création** : un seul lot d'entrée (corps et liaisons), groupe de filtre propre à la poupée
  (§3.10.2). Si les capacités manquent : refus dit (`physics.capacity_exceeded`), jamais un « rien ».
- **Modes** : `Animated` (corps cinématiques qui suivent l'animation), `Driven` (moteurs vers la pose
  cible), `Limp` (moteurs coupés). Ces trois modes sont ceux que Jolt offre pour mener un ragdoll
  (corps cinématiques ou moteurs, étude `005-…` §2.14).
- **Pose cible sans copie par os** (T-PHY-15) : le composant `RagdollTargets`, à capacité fixe, range en
  colonnes la rotation locale visée de chaque liaison et le poids de chaque corps. L'animation (P6)
  l'écrit une fois par pas ; `physics.ragdoll_drive` le lit en tranche, sans copie intermédiaire.
- **Profil de pilotage par partie du corps** (demande de l'animation, §13.3) : l'asset cuit au plus
  `RAGDOLL_PARTS_MAX` parties (jambes, tronc, bras, tête : chacune une liste de corps). La colonne
  `part_profile` de `RagdollTargets` porte, par partie, l'indice d'un profil de pilotage nommé de
  l'asset, écrit par pas. `physics.ragdoll_drive` donne aux moteurs de la partie la raideur et
  l'amortissement de ce profil. Aucun gain libre ; un indice hors de la table est refusé et compté.
  Test `ragdoll_part_profile_applies`.
- **Mélange par corps : la physique en est le seul propriétaire** (DEC-296, DEC-346). Un poids de 0 à 1
  par corps, ou pour tous les corps sous un os, vient de `RagdollTargets`. Le module Jolt partagé
  calcule le mélange de la pose animée et de la pose simulée. `physics.collect` range le résultat dans
  `RagdollBlendedPose` (pose mélangée par corps, espace du modèle, colonnes à capacité fixe).
  L'animation (019) **lit** ce composant en tranche ; elle ne mélange rien (demande au §13.3).
- **Rupture et déformation** (DEC-296, DEC-346) : celles des liaisons, dans le dépôt partagé (§3.7.12).
- **Moteurs à ressort mou** (fréquence et amortissement), sous-pas par îlot pour la poupée (îlot
  difficile par chaîne), priorités de liaison de la racine vers les feuilles (Jolt :
  `CalculateConstraintPriorities`, notes de 5.5.0).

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

- Au loin, un **squelette réduit** (moins de corps, correspondance de squelettes cuite) ; Jolt fait la
  correspondance de squelettes de détail différent (étude `005-…` §2.14).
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
  l'os comme cible du corps cinématique, sans lire la pose complète.
- Profil `combat` : réponse `report` contre les profils de corps et de personnage ; le contact est
  signalé, rien n'est poussé. Les coups se lisent dans les événements triés (§3.9).
- Le système tourne aussi sur un serveur : `CombatBones` est calculé sans GPU.
- Test `combat_shapes_follow_bones_same_step` : la forme est à la pose de l'os du même pas, sur x86-64
  et arm64.

### 3.15 Véhicules (module `vehicle`, éteint par défaut, DEC-176)

- **Châssis** : un corps dynamique. **Roue** : un **balayage de forme** (sphère ou cylindre), pas un
  rayon, pour suivre bosses et bords (étude `004-…` §2.10).
- **Suspension** : ressort et amortisseur ; **pneu** : courbes de glissement longitudinale et latérale
  en données, frottement de la paire pneu-sol lu dans la table de matériaux (exception par paire
  possible : pneu sur glace) ; **transmission** : couple moteur en courbe, embrayage, boîte, différentiel,
  barres anti-roulis.
- **Sous-pas par véhicule** (`vehicle.substeps`) : le modèle de roue tourne à une cadence plus fine que
  le pas. Il s'exécute par un **crochet de sous-pas du moteur** que `SolverBackend` appelle à chaque
  sous-pas du moteur physique (DEC-345) : une fonction pure **du moteur**, jamais du jeu, déclarée, prédite, qui lit l'état de ses
  corps et écrit leurs forces. Les balayages des roues lisent l'instantané du début du pas (limite dite :
  un obstacle mobile est vu à sa pose de début de pas).
- **Gravats légers** : la caisse s'enfonce sur une pièce légère prise entre deux lourdes (en-tête de Jolt,
  spec flux F point 13). Parade : le profil « roue » contre le profil « débris » porte une **échelle de
  masse inverse** de contact (`ContactSettings::mInvMassScale1` et `2` de Jolt, documentation lue le
  2026-12-18). Test : `vehicle_on_light_debris`.
- **Sommeil** au repos (`vehicle.sleep_idle_s`) ; **état petit** (corps, régime, rapport, roues) dans la
  photo ; commandes de conduite datées.
- **Unreal fait** des véhicules par rappel de simulation sur le fil physique, traces de suspension depuis
  ce fil (spec flux K point 7). **Nous faisons** des roues en lots de balayages, un modèle à nous,
  identique avec Jolt et avec le moteur d'essai. **Banc** : `prep-physique-vehicules` (stabilité à haute vitesse, rapports
  de masse, temps par véhicule).

### 3.16 Destruction (module `destruction`, éteint par défaut)

- **Préfracturée** : P4 cuit les morceaux (enveloppes convexes) et un **graphe de soutien** (qui tient
  qui, ancrages au sol) (étude `004-…` §2.11, T-PHY-13).
- **Dégâts** : une action datée (`destruction.damage.add` : point, impulsion, graine) ou une impulsion de
  contact au-dessus d'un seuil, lue sur la sortie du moteur. Le dégât va aux **liens du morceau touché**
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

### 3.18 Terrain et eau

**Collision du terrain (terrain `EX-11`, `EX-25`, `Q-11`).**
- Un **champ de hauteur** par tuile de terrain, cuit (hauteurs, matériau par cellule, trous), une feuille
  de l'arbre mixte de sa région.
- **Modification en jeu** : `physics.heightfield.set` (cellule, rectangle, hauteurs, matériaux, pas visé)
  met à jour le champ **en place** par le solveur (Jolt : mise à jour des hauteurs en place ; deux défauts
  de cette mise à jour corrigés en 5.7.0, notes du 2026-11-14), refait la boîte de la feuille, et
  **réveille** les corps posés dans le rectangle (Jolt ne réveille pas seul : retirer ou changer ne
  réveille pas les voisins, spec flux F point 7). Un corps ne traverse pas le sol et ne reste pas suspendu.
- **Trou** : la collision lit la valeur de trou unique du terrain (`MATERIAL_HOLE`, terrain `EX-63`).

**Flottaison (T-PHY-14, T-MON-12).**
- Un corps marqué `Floats` a quelques **points d'échantillon** cuits depuis sa forme (avec la part de
  volume de chacun).
- À chaque pas, pour les seuls corps dont la boîte touche une zone d'eau, un **lot** lit la hauteur et la
  vitesse de l'eau sous leurs points (eau de P6). Chaque point immergé reçoit la poussée d'Archimède
  (densité de l'eau × volume immergé × g) et une traînée relative à l'eau ; les forces entrent au lot
  d'entrée du pas.
- **Coût** : proportionnel aux corps dans l'eau ; un monde sans eau ne planifie rien.
- **Déterminisme** : la hauteur lue par un système prédit doit venir d'une évaluation déterministe sur le
  processeur (demande à l'eau, P6, §2.7 de la partie 010 ; T-MON-12 prévoit un repli de Gerstner sur le
  processeur).
- Jolt calcule un volume immergé et une impulsion de flottaison par corps (notes de 5.3.0) ; nous gardons
  le calcul par points, identique pour tout solveur et lu par lot.

### 3.18.1 Tests des poupées, des véhicules, de la destruction, du terrain et de l'eau

| Test | Ce qu'il prouve |
|------|-----------------|
| `ragdoll_created_in_one_lot` | une poupée de 20 os entre en un seul lot d'entrée |
| `ragdoll_targets_no_copy` | la tranche des poses cibles est lue sans copie intermédiaire (aucune allocation, aucune recopie par os) |
| `ragdoll_near_has_no_lag` | près du joueur, l'animation lit la pose physique du même pas |
| `ragdoll_far_lags_one_step` | au loin, un pas de retard, réglable |
| `ragdoll_cap_is_replayed` | le choix des poupées pilotées au-delà du plafond est le même au rejeu |
| `ragdoll_exits_penetration_without_toggling` | une poupée née en pénétration en sort sans qu'aucune paire de la table ne change |
| `vehicle_substep_hook_is_pure` | le crochet de sous-pas ne reçoit aucun accès au monde (contrôle à la compilation) |
| `vehicle_on_light_debris` | un véhicule de 1 500 kg sur des gravats de 1 kg ne s'enfonce pas |
| `vehicle_same_on_both_engines` | même trajectoire avec le moteur d'essai et le module Jolt, sur sol plat (tolérance mesurée) |
| `vehicle_sleeps_when_idle` | un véhicule arrêté dort après `vehicle.sleep_idle_s` |
| `fracture_same_from_seed` | mêmes dégâts et même graine : mêmes morceaux sur deux machines |
| `fracture_budget_holds` | jamais plus de cassures que le quota de la famille dans un pas ; le reste attend, compté ; même quota au rejeu |
| `debris_over_cap_become_shards` | au-delà du plafond, les éclats partent en liste pour les effets, sans retour |
| `heightfield_update_wakes_bodies` | une retouche réveille les corps posés dans le rectangle ; aucun ne traverse |
| `hole_test_is_unique` | collision et terrain décident un trou par la même valeur |
| `buoyancy_costs_nothing_without_water` | aucun système planifié sans corps dans l'eau |
| `buoyancy_is_replayed` | même flottaison au rejeu, hauteur de l'eau évaluée sur le processeur |
| `effects_never_write_game_physics` | aucun chemin d'écriture d'un effet vers la physique de jeu (contrôle de structure des dépendances) |

### 3.18.2 Ce que chaque module coûte quand il est pris mais éteint

| Module | Éteint pendant le jeu | Test |
|--------|-----------------------|------|
| `vehicle` | aucun système, aucun crochet de sous-pas inscrit | `vehicle_off_costs_nothing` |
| `destruction` | aucun système ; les graphes cuits restent sur le disque | `destruction_off_costs_nothing` |
| `cloth`, `fluids` (P6) | aucune lecture de la liste des collisionneurs ; `physics.effects_colliders` non planifié | `effects_colliders_not_planned_without_reader` |

Un module éteint ne laisse aucune trace dans le graphe du pas : ses systèmes sont retirés par le lot de
service de P1 (`frame.md` §3.8), et son crochet de sous-pas n'est plus inscrit auprès du solveur.
