# Animation — 3.15 Le programme compilé … 3.18 Le partage de pose (partie 3)
Index : [Sommaire et validation](009-animation-sommaire-et-validation.md)

### 3.15 Le programme compilé (EX-7, EX-22, Q-3)

Unreal évalue un arbre de nœuds-objets par récursion, avec des liens suivis à chaque parcours et une
pile qui peut déborder (ANI-F10, CL-8). Son cadre expérimental compile le graphe en programme pour une
machine à piles, mais « rien ne regroupe plusieurs personnages dans un même programme » (spec §18.3).

**Ce que nous faisons** : un programme d'animation (`AnimProgram`) est une **liste plate d'opérations**
sur des **registres de pose**, cuite une fois, exécutée **pour un lot de `L` personnages** à la fois.
Aucun script visuel (DEC-024, D9) : un programme s'écrit en **données** (fichier `.anim.toml` du projet,
éditable dans l'éditeur) ou en **Rust** (un constructeur typé, `ProgramBuilder`, appelé par le module
du jeu à son installation) ; les deux donnent le même programme compilé.

**Les opérations** (chacune une fonction sur des tranches de lots, sans état caché ; un état
nécessaire vit dans le magasin, à une place cuite) :

| Opération | Entrées | Sortie | Coût (ordre) |
|-----------|---------|--------|--------------|
| `Sample { player }` | lecteur de la classe A (clip, tick, vitesse) | registre | décodage du préfixe du niveau |
| `SampleField { field, player }` | champ de mélange 1D ou 2D, paramètres | registre | 2 ou 3 décodages, puis mélange |
| `Blend2 { a, b, weight }` | deux registres, poids (paramètre, courbe ou constante) | registre | 10 × os × L opérations |
| `BlendN { inputs, weights }` | jusqu'à `anim.program.max_blend_inputs` registres | registre | idem par entrée |
| `MaskBlend { base, layer, mask, space }` | masque de poids par os cuit, espace local ou modèle | registre | idem, plus la cinématique d'un préfixe en espace modèle |
| `AddLocal`, `AddModel` | base, additif, poids | registre | idem |
| `Mirror { input }` | table de miroir cuite | registre | une permutation et un changement de signe |
| `States { table }` | machine d'état (§3.16) | registre | les entrées actives seulement |
| `Action { layer }` | action jouée à la demande (§3.16) | registre | sautée si poids nul |
| `Inertial { input }` | transition en cours | registre | seulement pendant une transition |
| `Solve { solver, goals }` | appel au module `anim_solve` (§3.19) | registre | coût déclaré du solveur |
| `Rig { ops }` | suite d'opérations cuite (§3.23) | registre | idem |
| `Match { database }` | choix de saut du module `anim_match` (§3.28) | lecteur de la classe B | lecture du choix |
| `Learned { controller }` | contrôleur appris (§3.29) | registre | inférence par lots |
| `RagdollWeights { profile }` | poids par corps et profil par partie (`part_profile`) de la poupée | colonne `RagdollTargets` de `027` | par corps |
| `RagdollAct { act }` | acte demandé à la bibliothèque (`RAGDOLL_ACT`, DEC-362) | requête datée de `027` | un par changement |
| `Curve { op }` | opérations sur cases de courbes (copier, fixer, multiplier, seuil) | cases | par case |
| `Cache { name }`, `Use { name }` | pose partagée nommée dans le programme | registre | aucun recalcul |

**Le champ de mélange** (`BlendField`, besoin « espace de mélange » de la spec) : des échantillons
(clip, coordonnées 1D ou 2D) ; la cuisson calcule une triangulation de Delaunay et, pour chaque
triangle, l'inverse de sa matrice barycentrique. À l'exécution, une entrée **hors de l'enveloppe
convexe** est ramenée au **point le plus proche de l'enveloppe** (projection orthogonale sur l'arête la
plus proche), puis ses coordonnées barycentriques donnent les poids. Ce n'est pas la voie du brevet
NaturalMotion US 9,652,879 B2 (projection puis « fonction de déplacement » qui donne un second point,
étude 007 §15.1) : aucune fonction de déplacement. Lissage de l'entrée par un ressort critique de
demi-vie `anim.field.smoothing_halflife_s` par champ (défaut 0,1 s), état dans le magasin.

**Sous-programmes et post-traitement** : un sous-programme réutilisable est **aplati** à la cuisson
(aucun appel à l'exécution) ; un second programme attaché au maillage (post-traitement) est une suite
d'opérations ajoutée après le premier, dans la même exécution.

**Niveaux du programme** : chaque opération porte un **niveau maximal** (`u8`) ; le niveau 1 d'un
programme est la liste filtrée à la cuisson (les opérations au-delà sont retirées, leurs registres
remplacés par leur entrée), donc **un programme compilé par niveau**, sans test à l'exécution.

**Exécution d'un lot** : les opérations s'exécutent dans l'ordre, chacune sur toutes les voies ; un
**masque de voies actives** saute le travail des voies dont le poids est nul (INV-10 : sous
`anim.program.zero_weight`, règle à nous ci-dessous) — le mélange SIMD se fait quand même sur le lot entier si une seule
voie est active, parce que c'est moins cher qu'un tri (`prep-anim-eval-lots` le vérifie ; sinon le
lot est trié par masque).
**Le seuil de poids nul** vient d'un calcul : une voie de poids `w` déplace un point de la coque d'au
plus `w × π × portée` (rotation extrême d'un os à la portée maximale du squelette depuis la racine,
cuite) ; ce déplacement doit rester sous l'erreur admise du codec (§3.10). D'où
`seuil = anim.codec.max_error_m / (π × portée)` : pour 0,0001 m et une portée de 2 m, 1,6 × 10⁻⁵.
`anim.program.zero_weight = auto` applique cette règle par squelette. Le nombre de registres est cuit (analyse de vie des registres) : la mémoire
de travail est connue avant le pas.

**Pourquoi pas un graphe à nœuds évalué en tirant la pose** : chaque nœud y est un appel par
personnage ; ici une opération est un appel par lot, et l'ordre est fixé une fois (aucune récursion,
aucun débordement de pile). **Pourquoi pas un interprète d'octets** : la liste plate appelle des
fonctions compilées ; il n'y a rien à interpréter (D9).

### 3.16 États, transitions, actions, synchronisation, miroir (EX-8, EX-9)

**La table d'états** (`StateTable`, cuite) :

| Partie | Forme |
|--------|-------|
| états | `u16` ; chaque état référence une sous-liste d'opérations du programme (sa pose) ou rien (un état de passage, l'équivalent d'un conduit) |
| transitions | rangées par état source ; chacune : cible, condition, genre, durée (ticks), priorité, interruptible |
| conditions | une conjonction de comparaisons `Compare { param, op, value }` sur `AnimParams` (16 `f32` et 64 drapeaux), ou une **règle Rust** enregistrée par le jeu (`TransitionRuleId`, une fonction `fn(&ParamsView) -> bool` compilée, appelée **par lot**) ; une disjonction s'écrit par deux transitions |
| requêtes nommées | une transition peut demander une requête (`RequestId`) : la file de requêtes de la classe A (au plus `anim.state.request_queue` = 8 par personnage), chacune expirée après `anim.state.request_expiry_ms` (défaut 200 ms, converti en ticks de la piste) |

**L'évaluation** a lieu dans `anim_authority` (classe A) : pour chaque personnage, les conditions de
l'état courant sont testées **par colonnes** (une condition pour toutes les voies d'un lot) ; la première
transition vraie par priorité part ; au plus `anim.state.max_chain_per_step` transitions par pas (défaut
2 ; à 120 pas par seconde, cela fait 240 changements par seconde, au-delà du besoin) ; un dépassement
est compté, jamais silencieux. Le résultat (état, transition, tick de début) est écrit dans
`AnimAuthority` : identique entre machines.

**Les genres de transition** :

| Genre | Ce qu'il fait | État | Défaut |
|-------|---------------|------|--------|
| `Inertial` | une seule pose évaluée : la nouvelle ; à la bascule, on mesure le décalage entre la dernière pose affichée et la nouvelle, et sa vitesse (différence des deux dernières poses) ; ce décalage décroît jusqu'à zéro par un polynôme de degré 5 qui part de la bonne valeur et de la bonne vitesse et finit à valeur, vitesse et accélération nulles, avec les deux gardes publiées (vitesse qui s'éloigne de zéro ignorée ; durée raccourcie si l'arrivée dépasserait) | 48 o par os pendant la transition | **oui** |
| `DeadBlend` | on prolonge l'ancienne pose par sa vitesse, qui décroît exponentiellement, avec une demi-vie **par os et par axe** calculée à la bascule selon que l'os va vers la nouvelle pose ou s'en éloigne, et une vitesse plafonnée ; puis un fondu ordinaire vers la nouvelle | idem | option par transition |
| `Crossfade` | les deux poses évaluées, fondu | deux registres | seulement si demandé |
| `Custom { rule }` | règle Rust du jeu qui produit le poids | selon la règle | — |

Sources de l'inertialisation : D. Bollo, GDC 2018 (Gears of War), décrite par le guide d'AnimForge
(2026-11-10) avec le polynôme et ses deux gardes ; du « dead blending » : D. Holden, « Dead Blending »
(2023-02-25) et « Dead Blending Node in Unreal Engine » (2023-08-13), avec la demi-vie par axe. Unity
publie aussi une transition « dead blending » (`AnimationDeadBlendingPlayable`, documentation du
2026-10-25). **Le défaut se tranche au banc** `prep-anim-melange` (µs par transition, saut de position
des pieds en cm, écart à la pose de référence en degrés, sur des paires de poses très différentes et
sur des transitions rapprochées) ; jusqu'à la mesure, `Inertial` est le défaut. Un guide tiers mesure
sur des courbes synthétiques, avec sa propre implémentation, un écart de 3,03 % pour le polynôme et
de 0,05 % pour le « dead blending » à demi-vie adaptative et vitesse plafonnée (AnimForge,
2026-11-10) : ce chiffre n'est pas une mesure de notre moteur, il justifie de mesurer les deux.

**Pourquoi le polynôme et pas un ressort** : le polynôme finit à un instant connu (aucune queue infinie,
la case de transition se rend à l'heure), ce que le ressort critique n'offre pas (même guide). Le
calcul se fait en angle-axe par os, par les séries de `t3dd_math`.

**Les actions jouées à la demande** (besoin « montage et emplacement » de la spec ; nos noms :
`ActionClip`, `ActionLayer`) : un clip à **sections** cuites (début, fin, section suivante par défaut,
boucle), joué sur une couche avec masque, entrée et sortie par inertialisation (durées en ms).
Demandé par commande (`anim.action.play`) ou par le jeu (une écriture de requête) ; avance dans
`anim_authority` **avant** les machines d'état (INV-7) ; état dans `AnimAuthority` (clip, section, tick
de début) : identique entre machines et rejoué au retour en arrière. Sauter de section, changer la
vitesse, arrêter : des requêtes datées du pas.

**La synchronisation** (`PhaseLink`) : un groupe de lecteurs d'un même personnage (par exemple marche
et course dans un champ de mélange) a un **meneur** (le plus lourd au tick, ou fixé) ; les suiveurs
calent leur phase normalisée sur la sienne, ou sur ses **marques** cuites (pied gauche posé, pied
droit posé) : la marque `k` du suiveur est calée sur la marque `k` du meneur, interpolation linéaire
entre deux marques. Étirement du temps par courbe : une case de courbe du clip meneur multiplie la
vitesse.

**Le miroir** : table de miroir du squelette (os, plan) ; un lecteur en miroir échantillonne son clip
puis applique la permutation et les signes (aucun clip miroir stocké).

### 3.17 Le budget et la dégradation (EX-17, Q-13, DEC-171, DEC-173)

Unreal : greffon de budget **éteint** par défaut, qui ne mesure que le thread de jeu et trie tous les
composants à chaque image (spec §6).

**Ce que nous faisons** : chaque famille (`anim_pose`, `anim_solve`, `anim_match`, `anim_crowd`) a son
budget sous la seule clé `frame.family.<famille>.budget_permille` (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.16 point 9), son défaut
posé par le module (tableau ci-dessous), traduit à chaque pas en **quota d'unités** (personnages
servis) par le régulateur de la boucle, qui lit la durée par unité des pas précédents **sur les
workers** (durée des nœuds, `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`) et, pour `anim_crowd`, le **temps GPU** de ses passes par
horodatage (`FrameLoad`, DEC-173). Le quota est relevé, donc rejoué.

| Famille | Budget par défaut (‰ du pas) | Justification | Unité de quota |
|---------|-----------------------------:|---------------|----------------|
| `anim_pose` | 120 (1 ms à 120 Hz) | de l'ordre de DEC-171 pour l'IA ; **à mesurer** par `prep-anim-budget` | un personnage des niveaux 0 et 1 |
| `anim_solve` | 60 | moitié du précédent | une chaîne de solveur |
| `anim_match` | 30 | recherche étalée | une requête de recherche |
| `anim_crowd` | 60 (temps GPU, 0,5 ms) | à mesurer par `bench/animation-foule` | un millier de figurants |

**L'ordre de service** dans le quota : par importance décroissante (§3.7.5), le joueur d'abord ; un
tri par seaux (importance quantifiée sur 256 seaux, comptage), linéaire, fait **une fois par pas** à
30 Hz dans `anim_levels`, pas à chaque nœud. **Ce qui dépasse le quota** n'est pas sauté : il **descend
d'un niveau** (niveau 0 → 1, cadence 60 → 30 Hz, niveau 1 → 2), décision écrite dans `AnimLevel` pour le
pas suivant, avec une hystérésis de `anim.budget.hysteresis_steps` pas (défaut 30). La classe A n'a
**jamais** de quota mesuré (§3.7.4). Le pas ne ralentit jamais (DEC-171).

**Le répartiteur CPU et GPU** (DEC-173) : `anim_pose` pour le niveau 1 et l'échantillonnage du niveau 2
sont la **même tâche** en deux versions (le même décodeur, CPU et Slang) ; le nœud de la famille déclare
`gpu_variant` (`ordonnanceur.md` §3.23) : quand le CPU est la limite (`FrameLoad`), le répartiteur peut
faire passer des personnages du niveau 1 au niveau 2 (le seuil d'importance du niveau 1 monte) ; quand
le GPU est la limite, l'inverse. Jamais de relecture GPU dans l'image.

### 3.18 Le partage de pose (EX-18)

| Forme | Ce qu'elle fait | Coût |
|-------|-----------------|------|
| **un squelette, plusieurs maillages** (corps, tête, vêtements) | une pose, plusieurs peaux : chaque maillage a sa table « os du maillage → os du squelette » cuite | une évaluation |
| **meneur et suiveurs** (`PoseLeader { leader }`) | un suiveur n'évalue pas ; il lit la pose du meneur par une table d'os cuite (paire de squelettes, appariée par `bone_key`), suit son niveau et peut reprendre ses courbes ; aucune chaîne (un meneur ne suit personne : refus à l'écriture, `anim.leader_chain`) | une permutation |
| **clones de la foule** (`anim.crowd.phase_buckets`) | les figurants qui jouent le même clip à la même phase quantifiée (sur `phase_buckets` seaux) partagent un échantillonnage sur la carte | un échantillonnage par seau occupé |

Le partage par seaux est **éteint** (`phase_buckets = 0`, DEC-349), allumé seulement si le banc montre qu'il ne se voit pas : il réduit le coût de la carte au
prix d'une foule plus synchrone (défaut connu, « une foule qui marche au pas », étude 004 §3.10) ; le banc
`bench/animation-foule` dit à partir de combien de figurants il gagne sans se voir (seaux ≥ 32 : écart de
phase ≤ 1/32 de cycle), et le défaut se règle par la mesure.

Une pose meneuse évaluée **après** le suiveur dans le même pas : impossible, le suiveur lit la pose
publiée du pas précédent par construction, retard d'un pas **déclaré** (`PoseLeader::delay_steps = 1`) ;
pour un personnage modulaire (même entité), aucun retard (une pose, plusieurs peaux).

### 3.18.1 Le déroulé d'un pas de `anim_pose`, pour un lot

1. Lire l'empreinte des entrées de chaque voie ; masque des voies à évaluer (cadence, niveau,
   changement) ; lot vide : fin.
2. Prendre les registres dans l'arène.
3. Pour chaque opération du programme du niveau : exécuter sur le masque.
4. Appliquer la transition en cours (`Inertial` ou `DeadBlend`) sur les voies concernées.
5. Écrire la pose locale du lot dans le magasin ; marquer les voies changées (comparaison au bit avec
   l'échantillon publié).
6. Écrire les cases de courbes, les sorties de jeu (`AnimCurveOut`) et les événements de classe B.
7. Rendre les registres.

Tout est en ticks entiers et en `f32` ; aucune allocation (essai `anim_pose_allocates_nothing`, sous
l'allocateur qui compte de C-2) ; aucune lecture du monde hors des colonnes nommées dans les accès du
système (vérifié par `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` à la compilation du graphe).

### 3.18.2 Ce qui est mesuré par lot

Chaque nœud de famille publie, par pas : personnages servis, descendus de niveau, durée totale et
durée par unité (le régulateur la lit), voies sautées parce qu'inchangées, transitions actives, cases
de transition pleines. `anim.stats` les rend (§9) ; l'historique des pas de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` les garde
(`frame.history`). Le coût d'un personnage précis se lit par `anim.character.trace` (§3.38).

### 3.18.3 Un programme écrit en données (exemple de format)

Le fichier source d'un programme est un document TOML du projet (même lecteur et même écrivain que
`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`, aucune seconde syntaxe) ; ses noms sont ceux de l'auteur, ses temps en millisecondes ou en
ticks d'une `Rate` écrite à côté ; la cuisson le compile. Exemple d'une locomotion simple :

```toml
[program]
name = "hero_locomotion"
skeleton = "assets/characters/hero.skeleton"
params = [ { name = "speed", default = 0.0 }, { name = "direction", default = 0.0 },
           { name = "grounded", kind = "flag", default = true } ]

[[program.field]]
name = "move"
axes = ["speed", "direction"]
samples = [ { clip = "idle",       at = [0.0,   0.0] },
            { clip = "walk_fwd",   at = [1.5,   0.0] },
            { clip = "walk_left",  at = [1.5, -90.0] },
            { clip = "walk_right", at = [1.5,  90.0] },
            { clip = "run_fwd",    at = [5.0,   0.0] } ]
smoothing_halflife_ms = 100
phase_link = { markers = ["foot_l_down", "foot_r_down"] }

[[program.state]]
name = "ground"
pose = [ { op = "sample_field", field = "move" } ]

[[program.state]]
name = "air"
pose = [ { op = "sample", clip = "fall_loop" } ]

[[program.transition]]
from = "ground"
to = "air"
when = [ { param = "grounded", is = false } ]
kind = "inertial"
duration_ms = 150

[[program.transition]]
from = "air"
to = "ground"
when = [ { param = "grounded", is = true } ]
kind = "inertial"
duration_ms = 120
event = "land"

[[program.layer]]
name = "upper_body_actions"
mask = { from_bone = "spine_02", weight = 1.0 }
kind = "action"

[[program.solve]]
solver = "leg_hinge"
goals = ["foot_l", "foot_r"]
max_level = 1
```

Le même programme en Rust passe par `ProgramBuilder` (§4) ; les deux cuisent les mêmes octets (essai
`toml_and_rust_programs_cook_alike`). Une erreur de programme (clip absent, paramètre inconnu, état sans
transition sortante voulue, masque sur un os absent) est une **erreur de cuisson** avec le chemin dans
le fichier, jamais une erreur au pas.

### 3.18.4 Le déroulé d'un pas de `anim_authority`, pour un lot

1. Appliquer les requêtes du pas (jouer, arrêter, action, transition demandée), dans l'ordre de leur
   estampille (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.15) ; une requête expirée est rendue comme refusée (`anim.request_expired`).
2. Avancer les actions (INV-7), puis les machines d'état : conditions par colonnes, transitions.
3. Avancer les lecteurs : `tick += vitesse × ticks_du_pas` (entier, vitesse en 1/256), boucle ou fin.
4. Émettre les événements de classe A de l'intervalle, et mettre à jour l'ensemble des fenêtres
   actives (`windows_at`).
5. Décoder la piste de racine de chaque lecteur pour l'intervalle et la mélanger par poids :
   `RootTravel` (déplacement et rotation du pas, §3.22).
6. Écrire `AnimAuthority` par `set_if_changed` : un personnage dont rien ne change ne marque rien.

Sous l'option `deterministic` du projet, les étapes 3 à 5 n'emploient que les séries déterministes de
`t3dd_math` et des entiers ; l'essai `class_a_identical_across_architectures` rejoue 10 000 pas sur
x86-64 et arm64 et compare les empreintes des colonnes.

### 3.18.5 Essais de cette partie

| Essai | Ce qu'il vérifie |
|-------|------------------|
| `program_has_no_recursion` | la compilation donne une liste plate ; profondeur d'appel constante |
| `program_level_is_a_filtered_list` | le programme de niveau 1 est le niveau 0 sans ses opérations de niveau 0 |
| `zero_weight_lane_does_no_work` | une voie de poids nul ne décode rien |
| `field_input_outside_hull_is_clamped` | une entrée hors de l'enveloppe donne les poids du point le plus proche |
| `inertial_transition_evaluates_one_pose` | pendant une transition `Inertial`, un seul registre de pose est décodé |
| `inertial_offset_ends_at_zero` | valeur, vitesse et accélération nulles à la fin |
| `state_chain_limit_counted` | au-delà de la limite, la transition attend le pas suivant et le compteur monte |
| `request_expires_in_ticks` | une requête non servie expire au tick prévu, même au ralenti |
| `action_advances_before_states` | l'action est avancée avant les machines (INV-7) |
| `phase_link_aligns_markers` | les marques du suiveur tombent sur celles du meneur, à un tick près |
| `mirror_is_an_involution` | deux miroirs rendent la pose |
| `budget_lowers_levels_never_slows` | à charge croissante, les niveaux baissent et la durée du pas reste sous le budget |
| `leader_chain_refused` | un meneur qui suit un autre est refusé |

### 3.18.6 Ce que le jeu écrit, et quand

| Le jeu écrit | Où | Quand | Effet |
|--------------|----|-------|-------|
| paramètres (vitesse, direction, drapeaux) | `AnimParams` (16 `f32`, 64 drapeaux ; noms cuits par programme) | n'importe quel système `simulate` placé avant `anim_authority` par ses accès | lus au même pas |
| demandes (jouer, action, transition) | requête datée (`AnimRequest`) par l'écrivain différé d'`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` ou par commande | au pas k | appliquées au pas k+1, à la frontière, en ordre d'estampille |
| objectifs de solveurs | `GoalSet` (§3.19) | avant `anim_pose` | lus au même pas |
| rôle | `AnimRole` | rarement | niveau et budget |
| vues | ressource `AnimViewers` (système de caméra) | à chaque pas | niveaux et tolérances (§3.7.5, §3.20) |

Rien d'autre : le jeu ne touche jamais un magasin de lots, une pose ou une transition directement.
