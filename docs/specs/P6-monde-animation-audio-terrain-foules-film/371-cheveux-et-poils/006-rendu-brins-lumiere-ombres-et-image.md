# Cheveux et poils — 3.10 à 3.19 : passes, élimination, rastériseur, replis, niveau continu, lumière, ombres, composition, rayons et film

Partie du design `003-cheveux-et-poils-sommaire-et-validation.md`.

### 3.10 Les passes de l'image

Toutes les passes se déclarent au graphe de `012`. Elles viennent après la passe de peau de `019`
(`019` §3.35.2) ; la visibilité vient après la profondeur de l'opaque de `014`.

| Passe | Ce qu'elle fait | Lancements | Sautée quand |
|---|---|---|---|
| `hair_roots` | place les racines depuis les sommets déformés (§3.7) | un, indirect | aucune instance attachée n'a bougé |
| `hair_sim_*` | solveur des guides (§3.21) | un par étape, toutes chevelures | simulation endormie (§3.24) |
| `hair_interpolate` | brins rendus depuis guides et racines | un, indirect | ni racine ni guide n'a bougé |
| `hair_select` | niveau continu, élimination par grappe, liste des segments à dessiner | un | vue et instances inchangées |
| `hair_bin` | classe les segments par tuile de l'écran, pour répartir le travail | un | idem |
| `hair_raster` | écrit profondeur et identité par atomique (§3.12) | un, indirect | idem |
| `hair_resolve` | filtre de reconstruction et couverture (§3.12) | un | idem |
| `hair_density` | volume de densité (§3.16) | un, file asynchrone si portée | aucune chevelure n'a bougé |
| `hair_shade` | éclaire les échantillons visibles (§3.15) | un | rien n'a changé, ni lumière |
| `hair_compose` | compose dans l'image des surfaces, écrit profondeur, vitesse, couverture (§3.18) | un | aucun pixel de cheveux |

**Le chemin « rien ne change »** (D16). Chaque instance porte des drapeaux de changement (racines,
guides, réglage, niveau). Quand la vue, les instances et les lumières n'ont pas changé, les passes
jusqu'à `hair_shade` se sautent et la composition reprend le résultat de l'image précédente. Essai :
`idle_hair_costs_nothing` (C-5).

### 3.11 L'élimination

Par grappe : boîte hors de la vue, boîte cachée par la pyramide de profondeur de l'opaque de `014`,
grappe plus petite qu'une fraction de pixel au-delà du préfixe. Les grappes vues seulement par une
ombre restent pour l'ombre, jusqu'à `hair.shadow.offscreen_distance_m`.

### 3.12 Le rastériseur différé

**Principe** (`002` §2.2, réécrit par nous). Chaque segment visible est découpé en fragments par le
noyau de calcul. Pour chaque pixel couvert, il écrit par **atomique min sur 64 bits** la profondeur
(24 bits) et l'identité du segment (40 bits). Aucune couleur n'est calculée pendant la rastérisation.

**Répartition.** `hair_bin` range les segments par tuile de l'écran (`hair.raster.tile_px`, défaut 32)
pour que chaque groupe de fils travaille sur une tuile. Un segment long se coupe. Une tuile trop
chargée (`hair.raster.segments_per_tile_max`) passe au **niveau de détail local** : la queue du préfixe
de cette tuile est sautée et les brins restants s'épaississent ; `hair.status` compte ces tuiles.

**Un échantillon et le filtre** (niveaux `minimal` à `moyen`). Un échantillon par pixel crénèle les
brins fins. `hair_resolve` lit les identités voisines, recalcule la distance du centre du pixel à
chaque segment voisin et en tire une **couverture** fractionnaire. Les brins isolés restent fins ; les
brins coupés se reconnectent.

**Trois couches** (niveaux `haut` et `sans plafond`, `hair.raster.layers`). Le noyau garde les trois
fragments les plus proches par pixel, plus une couverture additive. L'ombrage lit les trois couches et
les mélange par leur couverture. Ce mode garde au pixel les trois plus proches par atomique ; il ne
range **jamais** les segments par tranches de profondeur, ni par tuile, ni par grappe (brevet EA,
`004` §2.9). Mémoire : trois mots de 64 bits par pixel, dans les seules tuiles
occupées (atlas de tuiles, `hair.raster.tile_atlas_fraction` de l'écran).

**Bornes dures, toutes réglables** : segments par image (`hair.raster.segments_max`), par tuile,
brins par instance. Aucune borne en dur.

**Brevet** (`004` §2.9). Pas de grappe par profondeur dans la tuile, pas de couleur accumulée pendant
la rastérisation, pas de couche posée : la tuile sert seulement à répartir le travail.

### 3.13 Les replis

| Repli | Quand | Ce qui change |
|---|---|---|
| 32 bits | pas d'atomique 64 bits | profondeur 16 bits relative à la boîte de la tuile, identité locale à la tuile (table par tuile) ; un échantillon et le filtre seulement |
| lignes matérielles | pas d'atomique utilisable | segments dessinés en lignes larges d'un pixel, profondeur testée, identité écrite ; même `hair_resolve` |
| cartes | aucun calcul, ou `hair.geometry = cards` | les cartes du niveau ; aucune passe de brins |

Chaque repli est choisi au démarrage (§3.9) et dit par `hair.status`. Le banc
`bench/cheveux-rasterisation` mesure les trois sur la machine, en forçant le chemin.

### 3.14 Le niveau de détail continu

**Le calcul.** Pour chaque instance et chaque groupe, `hair_select` estime la couverture à l'écran
(taille projetée des grappes) et tire *n*, le nombre de brins du préfixe :
*n* = min(N, ⌈N × (couverture / `hair.lod.full_coverage`)^`hair.lod.exponent`⌉), borné par
`hair.strands.max_per_view` réparti entre instances par couverture. Un décalage aléatoire par faisceau
de brins adoucit la limite (`002` §2.2).

**L'épaisseur compensée.** Les brins gardés s'épaississent de √(N/n) pour garder la surface projetée.
La densité d'ombre baisse dans le même rapport. Un brin épaissi représente N/n brins : il s'éclaire
par le **modèle de fibre agrégée** du §3.15, jamais comme un seul gros cheveu.

**L'ombre sous niveau réduit.** Les brins gardés se décalent vers la lumière selon la part supprimée
(correction de profondeur publiée, `002` §2.2), dans le volume de densité et dans l'ombre cuite.

**Points par brin.** La cuisson réduit les points par un seuil d'angle ; au loin, un point sur deux
est sauté par le noyau (`hair.lod.point_stride_far`).

**Passage aux cartes, puis au maillage.** Sous `hair.lod.cards_below_px` de hauteur à l'écran, le
groupe passe aux cartes ; sous `hair.lod.mesh_below_px`, au maillage lointain. Le passage se fond
sur `hair.lod.blend_frames` images par tramage de couverture : jamais de saut (`CHV-F13`).

**Option : brins épais elliptiques** (`002` §3). Éteinte (`hair.lod.thick_strands = off`). Le banc
`bench/cheveux-niveaux` dira si elle bat le préfixe au loin ; la décision revient alors au mainteneur.

### 3.15 La lumière de la fibre

**Modèle à nous**, construit depuis les articles d'origine (Marschner 2003, d'Eon 2011), jamais depuis
l'approximation d'Unreal (DEC-071) :
- trois lobes : reflet sur la cuticule, transmission, reflet interne ; décalage de la cuticule,
  rugosité longitudinale et azimutale, absorption tirée de la couleur (eumélanine, phéomélanine, ou
  couleur directe) ;
- **diffusion multiple** : une table cuite par `t3dd_hair_cook` (dimensions et nombre d'échantillons
  dans la recette moteur `hair_fiber_table`), indexée par angle, rugosité et absorption ; elle remplace
  la diffusion double quand la chevelure est claire (`002` §6) ;
- le terme « local » de la diffusion multiple vient du volume de densité (§3.16).

**Fibre agrégée pour les brins épaissis.** Un brin épaissi par le niveau continu porte un facteur
*k* = N/n de brins représentés. Le modèle passe alors à une **fibre agrégée** : reflet, transmission
et diffusion interne d'une mèche de *k* brins, d'après Huang et coll. (EGSR 2025, `002` §3) réécrit
par nous. Une seconde table cuite, indexée par *k* en plus, donne l'énergie des lobes et la diffusion
locale dans la mèche. Le même modèle sert à l'option des brins épais elliptiques (§3.14). À *k* = 1,
il rend la fibre seule, sans écart.

**Banc de teinte et d'éclat.** `bench/cheveux-teinte` compare, pour des chevelures claires et
foncées, un préfixe épaissi à la mèche pleine sous la même lumière : écart de teinte (ΔE), écart de
luminance moyenne, largeur et position des reflets, FLIP. Il compare aussi le modèle agrégé au modèle
de fibre seule appliqué aux brins épaissis. Cible : aucun écart visible de teinte ni d'éclat au
passage d'un préfixe à l'autre.

**Branchement.** `hair_shade` lit chaque échantillon visible (position, tangente, attributs) et
appelle l'échantillon de lumière de `015` (`lighting_sample.slang`) sur l'arbre des lumières.
L'ombre de chaque lumière vient de §3.16 et des cartes d'ombre de `024` pour le décor. La lumière
du ciel et l'occlusion viennent du volume de densité ; la lumière indirecte vient des sondes de `370`.

**Ombrage par point ou par pixel.** Au niveau `minimal` et `bas`, l'ombrage se fait par point de brin
(cache par point, réutilisé si la lumière n'a pas bougé) puis s'interpole ; au-dessus, par
échantillon de pixel. `hair.shade.per_point_below` règle le seuil.

**Poils courts éclairés par la peau.** Une option par groupe (`scatter_surface`) prend la lumière de
l'image des surfaces sous les poils (duvet, barbe courte).

**Calibration** (T-RND-28). `bench/cheveux-lumiere` compare des fibres seules et une chevelure au rendu
de référence (§3.19) : FLIP en HDR, four blanc (énergie conservée).

### 3.16 L'ombre propre et l'occlusion

| Part | Méthode | Quand |
|---|---|---|
| ombre des cheveux sur eux-mêmes, lumière directe | **visibilité cuite** : par point, l'occlusion par direction (base compacte de quelques coefficients), cuite par lancer de rayons dans le programme de cuisson ; relue pour toutes les lumières | tous niveaux ; se déforme avec les guides, reste juste pour une coiffure qui bouge peu |
| ombre des cheveux sur la peau, occlusion du ciel, terme local de diffusion | **volume de densité** par chevelure, dans le repère de la tête, rempli chaque image où la chevelure bouge depuis les segments du préfixe ; marche de rayon de `hair.density.steps` pas | tous niveaux sauf `minimal` |
| mouvements forts (vent violent, coiffure secouée) | le volume remplace la visibilité cuite au-delà d'un écart guide-repos (`hair.shadow.baked_max_deviation`) | automatique |
| ombre propre exacte en cinématique | opacité profonde à quelques couches, par lumière principale | niveau `sans plafond` seulement (T-RND-38) |

Résolution du volume : `hair.density.resolution` par niveau ; une chevelure ample la double par sa
recette. Le volume suit le repère d'un os choisi ; une fourrure d'animal a **plusieurs volumes**, un
par partie du corps (limite relevée chez MachineGames, `025/003` §2.8).

### 3.17 L'ombre portée sur le décor

Chaque matériau déclare son ombre (T-RND-38). Les cheveux déclarent `proxy` : les cartes du niveau le
plus bas (§3.3) se dessinent dans les pages d'ombre de `024`, avec leur couverture en test alpha
tramé. Au niveau `sans plafond`, les brins eux-mêmes peuvent se dessiner dans l'ombre
(`hair.shadow.strands_in_scene_shadow`).

### 3.18 La composition et l'image temporelle

- `hair_compose` écrit dans **l'image des surfaces** : couleur mélangée par la couverture, profondeur
  du fragment le plus proche, vitesse tirée des positions courante et précédente, là où la couverture
  dépasse `hair.compose.velocity_coverage_min`.
- **Transparents.** Les cheveux sont composés avant la couche transparente de `024`, qui les trie
  avec le verre au pixel (demande au §13.3). Plus d'ordre unique avant ou après tous (`CHV-F11`).
- **Masques de `032`.** `hair_compose` publie une **image de couverture** des cheveux. La passe
  `material_classify` de `015`, seul écrivain des masques, en tire la réactivité des pixels à
  couverture partielle (demande au §13.3). `032` lit aussi les cheveux comme « objets fins » (§3.25
  de `032`).
- **Changement de niveau.** La position précédente d'un brin qui apparaît dans le préfixe vient de son
  interpolation à l'image précédente : la vitesse reste juste.

### 3.19 Les rayons, le film et le rendu de référence

- **Rayons** (P10, `T-RND-23` étendu) : chemin 1 sphères balayées linéaires là où la carte les porte ;
  chemin 2 courbes de Metal ; chemin 3 boîtes par segment avec intersection écrite par nous. L'arbre
  se reconstruit pour les chevelures simulées, se réajuste sinon (`hair.rt.rebuild_policy`). Le
  préfixe sert aussi aux rayons : une chevelure lointaine entre dans l'arbre avec moins de brins.
- **Film** (`367`). Le monde du film prend le niveau `sans plafond` : trois couches, opacité
  profonde, tous les brins, simulation à pas fixe depuis le début du plan avec une mise en route de
  `hair.sim.film_warmup_frames` images.
- **Rendu de référence** pour C-11 : le film accumule les échantillons de `367` avec les rayons sur
  brins et le modèle de fibre complet (tous les ordres de reflet interne, sans table).
