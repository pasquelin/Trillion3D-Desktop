# Tissu et vêtements — 3.20 à 3.29 : états, niveaux, budget, sommeil, foule, patrons, tailles, cache et film, rendu, duvet, rayons

Partie de la spec `003-tissu-et-vetements-sommaire-et-validation.md`.

### 3.20 Les états d'un vêtement

| État | Ce qui tourne | Ce que voit la personne |
|---|---|---|
| `simulated` | toutes les passes | le tissu bouge |
| `blending` | toutes les passes ; `cloth_write` mélange simulé et peau, poids lissé dans le temps | passage doux |
| `skin_only` | aucune passe de simulation ; `019` dessine le maillage de rendu par sa peau | le vêtement suit le corps |
| `asleep` | aucune passe ; les sommets rendus restent dans la table | le tissu est posé |
| `cached` | `cloth_write` lit le cache (§3.26) ; aucune simulation | le tissu rejoue un enregistrement |
| `baked_bones` | aucune passe ; la peau de `019` joue les os cuits (§3.24) | figurant habillé |
| `off` | rien ; le vêtement n'est pas dessiné | — |

Le passage `simulated` → `skin_only` fond le poids de mélange sur `cloth.lod.blend_frames` images. Le
retour `skin_only` → `simulated` part de la **pose animée courante** et de l'état drapé de la liaison,
avec le même fondu : aucun saut (`TIS-F9`).

### 3.21 Les niveaux de simulation

Le cuiseur produit **plusieurs maillages de simulation** par vêtement (§3.6), du plus fin au plus
grossier, chacun avec ses couleurs, ses masques et sa liaison au rendu. Le niveau se choisit par la
**couverture à l'écran** du vêtement et par le niveau de rendu du groupe `characters` (`369`) :

- au-dessus de `cloth.lod.sim_fine_px` : niveau fin ;
- entre les seuils : niveaux intermédiaires ;
- sous `cloth.lod.skin_below_px` : état `skin_only`.

**Changer de niveau sans saut.** À la bascule, l'état (positions et vitesses) du niveau quitté se
**transfère** au niveau pris : chaque sommet du niveau pris lit sa position dans le triangle du niveau
quitté par une liaison cuite entre niveaux (même format que §3.7). Le rendu passe à la liaison du
nouveau niveau en fondu sur `cloth.lod.blend_frames` images. Aucune pose « calculée à l'avance » à la
Unreal (`001` §6.6). Le niveau du **rendu** et le niveau de **simulation** sont **indépendants** : un
vêtement proche peut se dessiner fin et se simuler grossier, ou l'inverse.

Essai : `lod_switch_keeps_shape` (écart de position au passage sous
`cloth.lod.transition_max_offset_mm`). Banc : `bench/tissu-niveaux`.

### 3.22 Le budget

- `cloth.sim.vertices_max` (par niveau, `369`) borne les sommets simulés par image ;
  `cloth.contact.pairs_max` borne les paires.
- Chaque image, la tâche de service range les vêtements par **importance** : couverture à l'écran,
  personnage suivi par la caméra, priorité de l'asset (`priority`, réglable par le jeu). Les vêtements
  au-delà du budget passent à `blending` puis `skin_only`.
- Le répartiteur de DEC-173 peut **baisser** le budget de l'image si la carte dépasse son temps ; la
  baisse se fait par petits pas (D15) et se dit (`cloth.budget_reduced`).
- Le choix est **fait sur le processeur** à partir de données déjà présentes (boîtes et couverture
  publiées par le rendu) : aucune lecture de la carte.

### 3.23 Le sommeil et la coupure

- **Sommeil** (D16) : si les cibles animées bougent de moins de `cloth.sim.sleep_motion_mm` pendant
  `cloth.sim.sleep_frames` pas, que la vitesse du tissu est sous `cloth.sim.sleep_speed_mps`, que le
  vent est calme (fait `weather_wind_calm` de `024`) et qu'aucun champ ne touche la boîte du vêtement,
  le vêtement dort : aucune passe, aucune écriture. Le compteur vit sur la carte ; l'état « endormi »
  revient au processeur par le **tampon d'état** lu avec une image de retard, sans attente (comme les
  compteurs de diagnostic).
- **Réveil** : cible animée qui bouge, vent qui se lève, champ, contact d'un collisionneur qui entre
  dans la boîte, commande.
- **Coupure hors de la vue** : un vêtement hors de toutes les vues (et de leurs ombres) pendant
  `cloth.sim.offscreen_frames` images passe à `skin_only` ; au retour dans la vue, il repart par le
  fondu de §3.20.
- **Une scène sans vêtement actif** : aucune passe n'est déclarée au graphe (`cloth_off_costs_nothing`).

### 3.24 La foule : le mouvement du tissu cuit en os

**Le besoin.** Mille figurants habillés. Unreal n'a pas de voie (`TIS-F15`). Simuler chaque vêtement
coûte trop ; la peau seule rend des robes raides.

**Notre voie** (sans apprentissage) :

1. La recette du vêtement nomme le **jeu de clips de foule** (`crowd_clips`) du squelette.
2. Le cuiseur **simule** le vêtement sur chaque clip, avec notre solveur, au niveau `unbounded`, après
   un pré-roulement ; il enregistre un cache de tissu par clip (§3.26).
3. Il passe ces caches à la **décomposition en os** du cuiseur de `019` (§3.30 de `019` : « caches de
   tissus et de muscles convertis en os rigides et poids creux, le jeu ne voit que de la peau »). Le
   nombre d'os ajoutés est borné par `cloth.crowd.bones_max` (recette).
4. Les os ajoutés deviennent des **pistes** des clips de foule ; la foule de `019` §3.33 les joue
   comme les autres os. Coût en jeu : la peau d'un figurant, **aucune passe de tissu**.
5. Un figurant qui **monte** au niveau 1 de `019` (`373` le décide) passe à l'état `blending` puis
   `simulated`, en partant de la pose cuite : aucun saut.

Limites : le mouvement cuit suit le clip, pas le vent ni les collisions du moment. Le vent fort se joue
par un clip de foule « vent » si le jeu en a un. **Le déformeur appris** reste à `019` (T-ANI-10, module
éteint après P8) ; cette spec peut lui fournir des données d'entraînement par la même cuisson
(`cloth.cook.crowd` avec `export_training`), sans rien promettre de plus (question au mainteneur §13.5,
A).

Banc : `bench/tissu-foule` (1 000 et 10 000 figurants : ms de la carte, mémoire des os ajoutés, temps
de cuisson, écart au tissu simulé).

### 3.25 Les patrons, le drapé, les tailles

**Patrons** (R9 de `002`). Un format à nous (`cloth_pattern`, donnée de la recette) :

- des **panneaux** plats : contour, trous, lignes de pli, matière, sens de la chaîne ;
- des **coutures** : paires de segments de contour, ordre, raideur de couture ;
- un **placement** initial de chaque panneau autour du corps (cylindre ou plan nommé du corps).

Entrées lues : notre format ; le format JSON de GarmentCode (MIT, `002` §9 ; lecteur écrit par nous,
aucun code lié) ; un maillage importé dont les UV donnent le patron plat (cas de Marvelous Designer,
qui exporte en USD, FBX, OBJ, Alembic). DXF-AAMA reste à étudier (non vérifié, §13.4).

**Le drapé à la cuisson.** Le cuiseur triangule les panneaux (taille de triangle de la recette),
place, coud par des énergies de couture qui ferment les coutures en `cloth.cook.drape_steps` pas, puis
laisse retomber le vêtement sur le corps en pose de liaison, sous gravité, avec le contact exact
(§3.15). Le mode `drape = contact_exact` utilise le niveau `unbounded` et peut ajouter une passe IPC
hors ligne (`002` §3.1) pour un drapé de référence, lente mais exacte. Le drapé donne la **forme de
repos 3D** ; le patron donne les **longueurs de repos** (le tissu n'est pas étiré au repos).

**Les tailles.**

- **Nommées** : la recette donne plusieurs corps (tailles S, M, L…) ; le cuiseur drape la même tenue sur
  chacun. Le jeu choisit une taille nommée.
- **Continues** (`TIS-F16`) : si le corps a des **poids de morphologie** (formes de corps de `019`
  §3.32), le cuiseur drape le vêtement sur chaque forme extrême, et range l'écart comme une **forme
  du vêtement** pilotée par le même poids. En jeu, la morphologie du corps pilote les formes du vêtement
  par la passe `anim_morph` de `019` : aucune passe de plus. Le maillage de simulation reçoit les mêmes
  formes ; ses longueurs de repos se mélangent avec les poids (`cloth_gather`).

Bancs : `bench/tissu-cuisson` (durée du drapé, reproductibilité), `bench/tissu-tailles` (écart entre la
forme continue et un drapé direct sur une morphologie intermédiaire).

### 3.26 Le cache de tissu et le film

**Enregistrer** (`cloth.cache.record.start`, `cloth.cache.record.stop`) : la passe `cloth_finish`
copie, à chaque pas, les positions des sommets de simulation des vêtements choisis dans un tampon de la
carte ; une tâche de fond le relit **hors de l'image** et le cuit en sorte `cloth_cache`. Un vêtement
endormi n'écrit rien.

**Format** : **le codec de l'animation** de `019` (§3.10 de `019`), en pistes de position par sommet de
simulation (demande commune R-CHV-11 de `371`, avec `027` §3.16.2) ; aucun codec propre. Les positions
sont relatives au repère de la racine du porteur. Seuil d'erreur `cloth.cache.max_error_mm`.

**Lire** : état `cached` ; `cloth_write` décode les deux images voisines, les mélange et applique la
liaison. Accès direct à tout instant (§3.16.2 de `027`, même codec). Le séquenceur de `367` joue une
piste `cloth_cache` (demande R-TIS-4). Un **cache importé** (Alembic d'un outil de film) est un cache
de géométrie de `019` (R-CHV-10 de `371`) : il remplace les sommets rendus sans passer par cette spec.

**Paramètres animés** : la piste de propriétés de `367` anime `blend`, `state`, `wind_scale`,
`max_distance_scale`, `gravity_scale` d'une instance (mêmes champs que `cloth.instance.set`).

**Film** (`367` §3.11, partie 009) : le tissu vivant déclare le régime `checkpointed`, avec ses
composants et son état sur la carte par `ClothFilmCheckpoint` (positions, vitesses, état de sommeil) ;
le cache est `cached`. Préchauffage déclaré : `cloth.film.warmup_s`. Sous-pas du film :
`cloth.film.substeps` par échantillon d'obturateur, lu par le module ; le film ne parcourt aucun
acteur (`TIS-F12`). Essai : `film_frame_n_alone_equals_frame_n_in_order` (essai de `367`) avec un
vêtement.

### 3.27 L'écriture des sommets rendus

`cloth_write`, une fois par image, pour chaque vêtement visible dont l'état a changé :

1. position : point du triangle de simulation (interpolé entre les deux derniers pas à l'instant τ)
   par les barycentres, plus le décalage le long de la normale interpolée ; en liaison à trois
   triangles (§3.7), moyenne pondérée des trois points ;
2. mélange avec la position de peau du même sommet par `skin_blend` × poids d'état ;
3. normale : normales des sommets de simulation (calculées dans `cloth_finish`), interpolées, puis
   corrigées par la normale de détail du maillage de rendu, tournée de la rotation du triangle ;
4. tangente : tournée de la même rotation ;
5. position précédente : lue avant écriture (vecteurs de mouvement justes, `T-RND-43` de `019`).

Écriture dans les **plages du vêtement** de la table des sommets déformés de `019` §3.31 ; `019` ne
déforme pas ces sommets quand l'état n'est pas `skin_only` (demande R-TIS-2). Le reste du rendu
(profondeur, ombres, visibilité, rayons) lit la table comme pour toute peau : **aucune passe de rendu
propre au tissu**. La borne de déplacement de l'instance est celle de la pose, plus `max_distance`
maximal cuit.

### 3.28 Le duvet (classe `fuzz`, module `material_fuzz`)

**Le besoin.** Velours, laine, coton brossé, feutre : une lueur aux angles rasants (`T-RND-25`, brief
de P3d). `015` réserve la classe « duvet (tissu) » et son extension (§3.20 de `015`, table des classes
réservées) ; cette spec **l'écrit** par `ShadingClassDecl`.

| Élément | Choix |
|---|---|
| lobe | sheen volumique approché par un cosinus transformé linéairement (LTC), avec diffusion multiple, méthode publiée par Zeltner, Burley, Chiang (SIGGRAPH 2022, talk) |
| tables | **refaites par nous** (`T-RND-25`) : ajustement des LTC sur notre référence, cuit par `t3dd_material_fuzz` au build. Les auteurs publient leur code et leurs tables (`tizian/ltc-sheen`, licence Apache-2.0 lue par l'API GitHub le 2026-12-19, avec une implémentation de référence dans pbrt-v3) : ce dépôt sert d'**oracle** au banc `bench/tissu-duvet` (écart entre nos tables et les leurs) ; rien n'en est copié |
| énergie | l'albédo du duvet, lu dans une table, atténue la couche du dessous : aucune énergie créée (`fuzz_conserves_energy`) |
| extension (≤ 16 octets par pixel) | poids, couleur, rugosité du duvet (table de `015`) |
| import | champs `fuzz_*` d'OpenPBR, déjà gardés par `015` (`OpenPbrLoss::Fuzz` disparaît quand le module est pris) |
| lumières | évaluation d'une lumière ponctuelle, d'une lumière à surface (LTC, même famille que `015` pour ses rectangles), de la lumière ambiante |
| rang de coût | déclaré à `015` ; classe de tuile propre |
| brevets | aucun brevet trouvé sur le sheen LTC (`015`, deux recherches) ; liste du conseil, sans bloquer |

Banc : `bench/tissu-duvet` (B5 de l'étude des matières : ms par classe, FLIP face à la référence
volumique, stabilité).

### 3.29 Les rayons (P10)

Un vêtement simulé change sa géométrie : l'arbre des rayons de P10 se **réajuste** (sans
reconstruction) pour les seuls vêtements `simulated` ou `blending` réveillés
(`cloth.rt.refit = awake_only`) ; un vêtement endormi ou en peau ne coûte rien de plus que la peau. Le
chemin des rayons est celui de P10 : cette spec donne seulement la politique.
