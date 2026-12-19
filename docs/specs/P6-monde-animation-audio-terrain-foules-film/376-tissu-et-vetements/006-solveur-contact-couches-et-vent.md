# Tissu et vêtements — 3.10 à 3.19 : simulation, pas fixe, solveur, énergies, corps, contact, couches, vent, inertie

Partie de la spec `003-tissu-et-vetements-sommaire-et-validation.md`.

### 3.10 Ce qui se simule, et en combien de lancements

Seuls les **sommets de simulation** des vêtements à l'état `simulated` ou `blending` (§3.20) se
simulent. Tous les vêtements de la scène partagent des tampons communs ; chaque vêtement y a une
**plage**. Chaque étape du solveur est **un lancement indirect pour tous les vêtements**, et le
solveur fait un lancement par couleur et par itération (`TIS-F2`). Le nombre de lancements dépend du
nombre de couleurs et d'itérations, jamais du nombre de vêtements (`cloth_dispatch_count_is_constant`).

| Passe | Ce qu'elle fait | Lancements par pas | Éteinte quand |
|---|---|---|---|
| `cloth_gather` | écrit les changements d'instance reçus (apparition, état, réglages, couche) ; lit les cibles animées dans la table de `019` | 1 | aucun vêtement actif |
| `cloth_predict` | inertie (§3.19), gravité, vent et champs (§3.18) ; position de départ du pas | 1 | idem |
| `cloth_contacts` | collisionneurs d'effets proches (§3.14), paires de surface (§3.15, §3.16), bornes de déplacement | 2 à 3 (hachage, paires, tri) | aucun contact demandé au niveau |
| `cloth_volume` | volume de chaque vêtement fermé à pression (§3.13), par réduction | 1 par itération | aucun vêtement à pression |
| `cloth_solve` | une itération = un lancement par couleur ; bloc de sommet (§3.12) | couleurs × itérations × sous-pas (§3.10.1) | idem |
| `cloth_finish` | vitesses, amortissement, compteurs de sommeil, normales de simulation | 1 | idem |
| `cloth_write` | sommets rendus par la liaison, mélange avec la peau, normale, tangente, position précédente (§3.27) | 1 par image (pas par pas) | aucun vêtement visible changé |

Ordre dans l'image : **après** `anim_deform` de `019` (cibles prêtes), **avant** la section
`Geometry` de `014` ; même place que les cheveux de `371`. Les passes se déclarent au graphe de `012`.

#### 3.10.1 Le nombre de lancements, borné

Le compte naïf (couleurs × itérations × rangs × sous-pas) est trop haut : 9 couleurs, 8 itérations,
4 rangs et 2 sous-pas donnent 576 lancements par pas. Cette spec le réduit ainsi :

1. **Une coloration commune à tous les rangs.** Le cuiseur colorie le graphe **uni** de la tenue :
   arêtes de chaque pièce plus attaches entre pièces (§3.13). Le contact entre couches lit la couche
   du dessous à sa position de l'**itération précédente** (décalage d'une itération) ; tous les rangs
   partagent donc les mêmes lancements par couleur. Lancements de `cloth_solve` par pas : couleurs ×
   itérations × sous-pas, **sans facteur de rang** (environ 9 × 8 × 1 = 72 au niveau `high`). L'ordre
   strict rang par rang reste une option (`cloth.layers.strict_order`, éteinte), pour comparer au banc.
2. **Le chemin `gpu_workgroup`** (§3.12) : un petit vêtement fait toutes ses couleurs dans un groupe
   de travail, séparées par des barrières de groupe : un seul lancement par itération pour ces vêtements.
3. **Un noyau persistant**, candidat **à mesurer** : un lancement par pas, les groupes se synchronisent
   par un compteur global. Il n'est permis que si l'API garantit la progression des groupes (capacité
   lue au démarrage, DEC-148) ; sinon, il est bloqué, et dit.
4. **Mesure** : `bench/tissu-solveur` mesure le coût d'un lancement vide et d'un lancement par couleur
   sur Metal, Vulkan, D3D12 et sur un appareil mobile (DEC-142 : conçu sans être mesuré là où la machine
   de mesure ne le porte pas). Le chemin par défaut de chaque famille de carte vient de ce banc.

### 3.11 Le pas fixe

- Le tissu avance à un **pas fixe** `cloth.sim.step_hz` (défaut 60 Hz, réglable). Au plus
  `cloth.sim.max_steps_per_frame` pas par image ; le temps en trop est **perdu** (le tissu ralentit un
  instant), jamais une téléportation (`001` §12, « une téléportation décidée par une durée d'image »).
- L'image rendue à l'instant τ **mélange** les deux derniers pas (positions courante et précédente) ;
  le drapé ne dépend donc pas de la cadence d'affichage (`TIS-F4`). Essai :
  `drape_is_independent_of_frame_rate` (même animation à 30, 60 et 144 images par seconde : écart sous
  `cloth.test.drape_tolerance_mm`).
- Les cibles animées d'un pas se lisent à l'instant de ce pas : `019` publie deux échantillons de pose
  datés (§3.31 de `019`) ; le tissu interpole les sommets cibles entre les deux.
- Sous-pas : `cloth.sim.substeps` (défaut 1 ; VBD supporte un grand pas, `002` §2.2), monté jusqu'à
  `cloth.sim.substeps_max` quand la vitesse de la racine dépasse `cloth.sim.substep_speed_mps`.
- Au film, le pas vient de `367` (`cloth.film.substeps` par échantillon d'obturateur, §3.26).

### 3.12 Le solveur : descente par bloc de sommet (VBD)

Méthode publiée (Chen, Liu, Yang, Yuksel, SIGGRAPH 2024 ; `002` §2.2), écrite par nous en Rust et en
Slang. Euler implicite, minimisé par **blocs d'un sommet** (trois inconnues), en Gauss-Seidel par
couleurs :

1. **départ** : position prédite par l'inertie (§3.19), ou départ adaptatif (mélange de la position
   prédite et de la position du pas précédent, méthode des auteurs) ;
2. **pour chaque itération, pour chaque couleur** : chaque sommet de la couleur somme la force et la
   matrice 3 × 3 de raideur de chaque énergie qui le touche (§3.13), y ajoute le terme d'inertie
   (masse sur pas au carré), puis fait **un pas de Newton** par une inversion 3 × 3 ; un bloc dont la
   matrice est mal conditionnée est sauté pour cette itération (méthode des auteurs) ;
3. **bornes** : le déplacement de chaque sommet est coupé par sa borne de contact (§3.15) ;
4. **accélération** : accélération de Chebyshev entre itérations, réglable
   (`cloth.sim.chebyshev_rho`, 0 l'éteint) ;
5. **fin** : vitesses par différence, amortissement (§3.13).

Itérations : `cloth.sim.iterations` (par niveau). Aucun multiplicateur de contrainte n'est accumulé :
c'est la frontière du brevet US 11,270,041 (§2.9).

**Un vêtement, plusieurs couleurs, un lancement.** Les plages de couleur de tous les vêtements sont
rangées par numéro de couleur ; le lancement de la couleur k sert la couleur k de tous les vêtements.
Un vêtement qui a moins de couleurs n'a rien à faire aux dernières.

**Le chemin `gpu_workgroup`** (R10 de `002`) : un petit vêtement (sous
`cloth.sim.workgroup_vertices_max`) tient dans un groupe de travail ; ses couleurs se séparent par des
barrières de groupe, sans lancement. Le banc `bench/tissu-solveur` tranche le seuil ; le chemin
`gpu` reste le défaut tant qu'il ne l'a pas mesuré.

**Pourquoi VBD et pas XPBD.** Publié : 0,031 s contre 0,32 s pour XPBD, même scène, même carte (`002`
§2.2) ; 8 couleurs de sommets au lieu de 76 couleurs d'éléments ; raideur en unités, sans dépendance
au nombre d'itérations. Brevet de la boucle XPBD (§2.9). Risque connu : convergence lente pour un
tissu quasi inextensible (rapport 1 pour 10 000, `002` §2.2) ; parades au §3.12.1 et au §3.13.

**Codes publics, pour vérifier nos résultats** (jamais repris : le code est écrit par nous) :

| Code | Ce qu'il contient | Licence lue (API GitHub, 2026-12-19) |
|---|---|---|
| Newton (`newton-physics/newton`) | solveur VBD sur la carte (`SolverVBD`, Warp, CUDA) ; cite VBD, OGC et « Divide and Truncate » (SIGGRAPH 2026) dans ses références | Apache-2.0 |
| Gaia (`AnkaChan/Gaia`) | moteur en C++ des auteurs de VBD : simulateurs VBD et XPBD ; seconde implémentation publiée d'OGC selon CGWORLD (2025-10, https://cgworld.jp/flashnews/01-202510-OffsetGeometricContact.html) | Apache-2.0 |
| `savant117/avbd-demo2d`, `savant117/avbd-demo3d` | implémentations de référence d'AVBD | MIT |
| `AnkaChan/TinyVBD` | VBD réduit, ressorts de brins | **aucune licence** : ni lu, ni cité comme oracle |

Ces codes servent d'**oracles de banc** : même scène, même pas, nos positions comparées aux leurs
(`bench/tissu-solveur`, `bench/tissu-contact`). Ils ne sont jamais liés ni copiés (AGENTS.md, DEC-061).

#### 3.12.1 Le départ multirésolution

Aux niveaux `high` et `unbounded` (`cloth.sim.multires`, par niveau ; **à mesurer**), le pas se fait
en deux temps :

1. le **niveau grossier** du même vêtement (§3.21) fait ses itérations ; il converge vite (peu de
   sommets, peu de couleurs) ;
2. ses positions passent au **niveau fin** par la liaison entre niveaux (§3.21) : c'est la **position
   de départ** du niveau fin, à la place de la prédiction inertielle ;
3. le niveau fin fait `cloth.sim.multires_fine_iterations` itérations.

Unreal laisse un niveau grossier piloter un niveau fin par un ressort de rappel (`001` §5.3, §6.6). Ici, le
grossier donne seulement le départ : le fin reste libre de ses plis. Gain attendu : moins d'itérations
fines pour un tissu raide. Mesure : `bench/tissu-solveur` (itérations pour une erreur donnée).

**Candidat du même banc : JGS2** (Lan, Lu, Yuan, Xu, Su, Wang, Jiang, Yang ; « JGS2: Near Second-order
Converging Jacobi/Gauss-Seidel for GPU Elastodynamics », SIGGRAPH 2025, arXiv 2506.06494, résumé lu le
2026-12-19). Il corrige le dépassement de chaque solveur local par une correction précalculée (par
échantillonnage de cubature) ; les auteurs annoncent une convergence presque quadratique et « 50 à 100
fois » meilleure que les méthodes GPU de l'époque, pour un coût à peine plus haut que Jacobi. Le banc le
compare à VBD sur le tissu quasi inextensible. Aucun code lu ; aucune licence lue.

### 3.13 Les énergies

| Énergie | Modèle | Réglée par |
|---|---|---|
| membrane (étirement et cisaillement) | élasticité de membrane par triangle, anisotrope (chaîne, trame, biais), modèle de Saint-Venant–Kirchhoff borné en compression | matière, `stiffness_scale` |
| flexion | énergie d'angle dièdre par paire de triangles, angle de repos cuit (plis cousus, col) | matière |
| flambage | au-delà d'un angle de flexion (`buckling_ratio` de la matière), la raideur de flexion passe à `buckling_stiffness` : le tissu plie franchement au lieu de s'arrondir (fonction vue chez Unreal, `001` §5.3) | matière |
| pression | énergie de volume d'un vêtement **fermé** (coussin, ballon, gilet gonflé) : `cloth_volume` calcule le volume V par réduction ; chaque triangle reçoit la force `p × aire × normale` répartie à ses trois sommets, avec `p = cloth.sim.pressure × masque` et un terme de rappel `k (V − V₀)` vers le volume de repos ; V est lu à l'itération précédente, ce qui garde des blocs par sommet (VBD) ; la matrice de bloc ne reçoit que la partie diagonale positive | asset (`pressure`), masque `pressure_scale`, réglage |
| attache entre pièces | ressort cuit entre un sommet d'une pièce et un sommet, ou un point de face (barycentres), d'une autre pièce de la même tenue : poche sur chemise, ceinture sur pantalon, cape sur armure | tenue (raideur, longueur de repos, rupture éteinte) |
| attache longue portée | énergie à sens unique : un sommet ne s'éloigne pas de son point fixe le plus proche au-delà de la distance géodésique cuite × `cloth.sim.tether_scale` | asset, réglage |
| distance maximale | énergie à sens unique vers la cible animée, au-delà de `max_distance` | masque |
| arrière-butée | énergie à sens unique : le sommet reste hors de la sphère d'arrière-butée | masques |
| rappel animé | ressort vers la cible animée, `anim_drive` | masque |
| contact | §3.14 à §3.17 | matière, réglages |
| amortissement | amortissement de Rayleigh sur la raideur, plus traînée de l'air (§3.18) | matière |

**La pression** : un vêtement ouvert qui demande une pression est refusé à la cuisson
(`cook.cloth_pressure_needs_closed`). Unreal exige aussi un maillage fermé (`001` CL-12). Essai :
`closed_garment_keeps_volume`.

**Les attaches entre pièces** : le cuiseur de la tenue les pose (outil de l'éditeur, ou paires
nommées dans la recette `outfit`). Elles entrent dans le **graphe uni** de la tenue : la coloration
commune (§3.10.1) met les deux sommets d'une attache dans deux couleurs différentes. Une attache est
**à double sens** si les deux pièces sont simulées, même entre deux rangs : c'est la seule exception
au sens unique des couches (§3.17). Si la pièce cible est en peau seule ou rigide (armure), l'attache
tire vers sa cible animée, à sens unique. Essai : `outfit_attachment_holds` (une poche reste à sa place
sur une chemise qui bouge, écart sous la tolérance de la recette).

**Contraintes dures** (coutures fermées, épinglage, inextensibilité) : une **pénalité raide dérive**
sur un tissu quasi inextensible. Le terme raide domine le bloc, l'itération s'arrête avant la
convergence, et le tissu s'allonge un peu à chaque pas (`002` §2.2 : convergence lente pour un
rapport de 1 pour 10 000). Parades d'ici l'avis : attaches longue portée, départ multirésolution
(§3.12.1), un sous-pas de plus quand `cloth.sim.max_stretch` est dépassé. **AVBD** (lagrangien
augmenté, `002` §2.3) corrige cette dérive ; il ajoute des variables duales, proches de la
revendication du brevet XPBD. Il reste lié à l'**avis du conseil**, demandé **avant le lot
`-solveur`** (demande R-TIS-14 ; question §13.5, D).

**Remise à zéro.** Un sommet non fini, ou une arête étirée au-delà de `cloth.sim.reset_stretch_ratio`
(`001` CL-4, CL-5), remet **ce vêtement** à son état animé, fondu sur `cloth.sim.reset_blend_frames`
images ; compté et dit (`cloth.reset`). La vérification se fait dans `cloth_finish`, sur la carte,
sans lecture.

### 3.14 Le corps et le décor : collisionneurs analytiques

**Entrée** : la liste des collisionneurs d'effets de `027` §3.17 (sphères, capsules, boîtes, enveloppes
convexes simplifiées, tuiles de hauteur du terrain), déjà sur la carte. Cette spec la **lit** ; il ne la
construit pas.

| Source | Portée | Usage |
|---|---|---|
| capsules, capsules effilées et sphères attachées aux os du porteur | toujours | contact sommet contre forme, analytique, frottement de la matière |
| décor proche (boîtes, enveloppes, terrain) | dans `cloth.collide.world_radius_m` autour du vêtement | idem ; actif dès `cloth.collide.world` (par niveau) |
| autres personnages | collisionneurs d'effets des autres porteurs dans la même portée | idem (`TIS-F7`) |

Le test est **analytique**, sommet contre forme, sans enveloppe unique du corps ni cellules de surface
(brevet US 12,387,432, §2.9). Une **épaisseur de peau** (`cloth.collide.skin_thickness_mm`) s'ajoute.
Le collisionneur porte l'os auquel il est attaché (demande R-CHV-5 de `371`, qui sert aussi ici) : le
contact se fait dans le repère de l'os, sans retard d'une image.

**La capsule effilée** : deux sphères de rayons différents reliées par leur enveloppe (un avant-bras,
une cuisse, un cou). Unity la propose pour le tissu (paires de sphères, `002` §4). Le test reste
analytique. La liste de `027` §3.17 ne la nomme pas aujourd'hui : demande R-TIS-13 à `027`. Sans elle,
le cuiseur l'approche par deux capsules.

**Option : volume de distance du corps** (`body_proxy = distance_volume`), cuit par personnage, en
repère d'os, pour un corps non convexe (aisselle, entrejambe). Mémoire réglée par la recette. À mesurer
par `bench/tissu-corps` contre les capsules (R4 de `002`).

### 3.15 Le contact sans interpénétration (décalage géométrique)

Aux niveaux `high` et `unbounded` (par défaut ; `cloth.contact.exact`), le contact entre surfaces suit
la méthode du **décalage géométrique** (OGC : Chen et coll., SIGGRAPH 2025 ; `002` §3.2), écrite depuis
le papier :

1. chaque face est décalée le long de sa normale de son rayon de contact (épaisseur de la matière, ou
   `cloth.contact.radius_mm`) : un volume de contact ;
2. `cloth_contacts` cherche les paires **sommet-face** et **arête-arête** proches par une grille de
   hachage sur la carte (taille de cellule tirée du rayon), une fois par pas ;
3. chaque sommet reçoit une **borne de déplacement** pour le pas : tant qu'il reste sous sa borne,
   aucune paire ne peut se croiser ; aucune détection continue ;
4. le solveur ajoute l'énergie de contact des paires et coupe chaque déplacement à la borne (§3.12,
   point 3).

**Surfaces concernées** : le vêtement contre la **surface du corps** (sommets déformés de `019`), les
couches entre elles (§3.17) et le vêtement contre lui-même (§3.16).

**Paires bornées** : au plus `cloth.contact.pairs_max` par image ; au-delà, les paires des vêtements les
moins visibles tombent, comptées (`cloth.contact.pairs_dropped`). Les paires sont **triées** par indice
avant usage : même ordre, même résultat (`TIS-F13`).

**Code public d'OGC.** OGC est publié en code ouvert, sous Apache-2.0, dans Newton (`SolverVBD`, dont
les références citent OGC) et dans Gaia (CGWORLD, 2025-10). Cette spec **écrit son propre code** depuis
le papier ; ces deux codes servent d'oracles au banc `bench/tissu-contact` (même scène tordue, même
rayon de contact, pénétrations et positions comparées). Rien n'est lié ni copié.

**Brevets et licence de brevet.** Apache-2.0 (§3, https://www.apache.org/licenses/LICENSE-2.0) donne
une licence de brevet sur **l'œuvre** du contributeur, telle qu'elle est publiée. Notre code n'est pas
cette œuvre : la licence ne nous couvre peut-être pas. Le conseil le dit avant le lot `-contact`
(demande R-TIS-14), avec la recherche d'un brevet sur OGC.

**Limite publiée.** Un relevé de 2026 (arXiv 2610.09822, vu par son résumé de recherche, non lu en entier) note qu'OGC peut demander beaucoup de
sous-pas et d'itérations pour un résultat plausible. Le banc `bench/tissu-contact` le mesure ; s'il le
confirme, le contact exact reste au seul niveau `unbounded`.

Aux niveaux `minimal` à `medium` : capsules, arrière-butée et épaisseur seulement.

### 3.16 Le contact contre soi

- **Éteint par défaut** (premier poste de coût, `002` §3.3) ; s'allume **par vêtement** dans l'asset
  (`self_contact = on`) et par niveau (`cloth.contact.self`). Le masque `self_contact` exclut des zones.
- Paires **prédites** : la passe garde les paires qui vont se rapprocher pendant le pas, en indices
  seulement (méthode publiée par Frostbite, GDC 2018) ; anneau de voisins topologiques ignorés
  (`cloth.contact.self_ignore_ring`, cuit).
- Même borne de déplacement que §3.15 : aucun croisement de soi aux niveaux hauts.
- **Dégagement** : à l'apparition ou après une remise à zéro, si des faces se croisent déjà (import
  fautif), une passe de dégagement de `cloth.contact.untangle_steps` pas pousse les sommets le long
  du contour d'intersection, sans réseau (idée de contour de ContourCraft, `002` §5, sans son modèle).

### 3.17 Les couches et la tenue

**Rang et épaisseur.** Chaque vêtement porte un **rang** (0 = peau, 1 = sous-vêtement, 2 = chemise,
3 = veste, 4 = manteau…) et une **épaisseur**. Un panneau peut changer de rang (une doublure). Le
cuiseur calcule l'**épaisseur cumulée** des rangs du dessous pour chaque vêtement d'une tenue.

**Règles** (R6 de `002`, inférence à mesurer) :

1. contre le corps, un vêtement de rang r prend une épaisseur de peau égale à l'épaisseur cumulée
   des rangs sous r ;
2. les paires de contact ne se forment qu'entre **couches voisines** (r et r − 1) et en **sens
   unique** : la couche du dessous pousse celle du dessus, jamais l'inverse ; seule exception, les
   attaches entre pièces (§3.13) ;
3. **ordre de résolution** : tous les rangs partagent les lancements par couleur (coloration
   commune, §3.10.1) ; la couche du dessous est lue à sa position de l'itération précédente ; l'ordre
   strict rang par rang reste une option mesurée (`cloth.layers.strict_order`) ;
4. aux niveaux sans contact exact, la couche du dessous sert d'**arrière-butée** à celle du dessus ;
5. un vêtement **non simulé** (peau seule) de rang r reste un collisionneur de surface pour le rang
   r + 1.

**La tenue.** Une tenue est simulée ensemble : mêmes pas, même ordre des rangs. Changer de tenue en
jeu (`cloth.outfit.set`) passe par l'état de départ cuit de chaque pièce : aucune mise en route
(`bench/tissu-apparition`).

**Tenues de plusieurs personnages proches** : chaque personnage est un collisionneur d'effets pour
l'autre (§3.14) ; aucun contact de surface entre deux personnages (coût).

### 3.18 Le vent et les champs

- **Vent** : la fenêtre météo de `024` (DEC-334, T-MON-13), lue **par sommet** de simulation par
  interpolation trilinéaire dans le pas `cloth_predict` (`TIS-F8`). Un tissu abrité (intérieur)
  lit la fenêtre comme les autres lecteurs : `024` décide de l'abri.
- **Force par triangle** : traînée et portance selon la vitesse relative de l'air et la normale du
  triangle (modèle publié par Disney, `002` §8), coefficients de la matière, densité de l'air
  `cloth.wind.air_density` ; force répartie aux trois sommets. Côté extérieur et côté intérieur
  peuvent avoir leurs coefficients (`001` §5.3).
- **Rafales** : bruit à nous par entité, graine de l'entité (`cloth_sim_is_seeded_per_entity`) ; amplitude
  lue dans la fenêtre météo, jamais une valeur propre au tissu.
- **Champs** : les champs vivants de `027` §3.16.1 (souffle, explosion), même formule que la
  physique, publiés avec la liste des collisionneurs ; impulsion datée appliquée au pas.
- **Eau** : un vêtement sous une surface d'eau publiée pour les effets (l'eau de P6, dont `027` §3.18
  lit les paramètres) prend une traînée de l'eau `cloth.water.drag_scale` et une flottaison par masse
  surfacique ; sans eau publiée, rien n'est lu. La forme de cette publication est une demande (R-TIS-8).

### 3.19 L'inertie, la téléportation, les bornes

- **Repère local.** Le vêtement d'un personnage se simule dans le repère de la racine du porteur. Une
  part du mouvement de la racine passe au tissu : `cloth.sim.inertia_linear_scale` et
  `cloth.sim.inertia_angular_scale` (par vêtement, réglables) ; le reste devient une force fictive
  (centrifuge, Coriolis), bornée.
- **Bornes** : vitesse et accélération de la racine transmises, bornées par
  `cloth.sim.max_root_speed_mps` et `cloth.sim.max_root_accel_mps2` (éteintes par défaut, `001` §5.4).
- **Téléportation** : marquée par `mark_jump` de l'ECS (`019` CL-10), ou au-delà de
  `cloth.sim.teleport_m` ou `cloth.sim.teleport_deg` (rotation, active par défaut, contrairement à
  Unreal, `001` CL-2). Le vêtement reprend sa pose animée et son état drapé ; la position précédente
  reçoit la courante (aucun flou de mouvement faux).
- **Image longue** : voir §3.11 ; jamais une téléportation.
