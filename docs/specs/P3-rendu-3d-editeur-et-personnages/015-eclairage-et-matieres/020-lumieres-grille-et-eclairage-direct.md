# Éclairage et matières — 3.22 à 3.32 Les lumières, la grille, l'éclairage direct, les décalcomanies, les profils et les fonctions de lumière
Index : [Sommaire et validation](016-eclairage-et-matieres-sommaire-et-validation.md)

### 3.22 La lumière dans le monde (EX-8 de Trillion3D, EX-16)

**Le composant** `LightSource` (module `lighting`, réfléchi par `t3dd_reflect`, chemin
`lighting.light_source`, documentaire au sens de `scene.md`). Une lumière est une entité qui porte ce
composant et un placement. Rien d'autre n'éclaire : ni ambiance fixe, ni ciel constant (leçon D-18 de
Trillion3D) ; la lumière du ciel vient de `024` (§3.29).

| Champ | Type | Défaut | Rôle |
|-------|------|--------|------|
| `shape` | `LightShape` | `Point { radius_m: 0.0 }` | `Sun { angular_diameter_deg }`, `Point { radius_m }`, `Spot { radius_m, inner_deg, outer_deg }`, `Rect { width_m, height_m, barn_door_m, barn_door_deg, two_sided }`, `Disk { radius_m, two_sided }`, `Tube { length_m, radius_m }` |
| `intensity` | `f32` | 800 (lumens d'une lampe domestique courante, à revoir sur les captures) | valeur dans l'unité ci-dessous |
| `unit` | `LightUnit` | `Lumen` | `Candela` (ponctuelle, projecteur), `Lumen` (toutes sauf le soleil), `Lux` (soleil seulement), `Nit` (formes à surface) |
| `color` | `LightColor` | `Temperature { kelvin: 6500.0 }` | `Linear([f32; 3])` ou `Temperature { kelvin }` (1 000 à 40 000 K) |
| `range` | `LightRange` | `Auto` | `Auto` (calculée, ci-dessous) ou `Meters(f32)` |
| `channels` | `u8` | `0b0000_0001` | masque ; une matière n'est éclairée que si son masque le partage (§3.16, mot 2) |
| `diffuse_scale`, `specular_scale` | `f32` | 1, 1 | réglage artistique, non physique, dit comme tel dans l'inspecteur |
| `profile` | `Option<AssetRef>` | aucun | profil de lumière photométrique (§3.31) |
| `cookie` | `Option<AssetRef>` | aucun | texture projetée (§3.32) |
| `function` | `Option<MaterialRef>` | aucune | fonction de lumière (§3.32) |
| `shadow` | `ShadowRequest` | `Auto` | lu par `024` seulement (son budget, EX-1 de sa spec) |
| `volumetric_scale` | `f32` | 1 | lu par le brouillard de `024` |
| `enabled` | `bool` | vrai | éteinte : retirée de la table à l'image suivante, sa place gardée |

**Les unités, toutes physiques.** La table de la carte porte l'intensité lumineuse en candela pour une
lumière ponctuelle ou un projecteur, la luminance en nits pour une forme à surface, l'éclairement en lux
pour le soleil. Les conversions se font **au point de service**, une fois par changement :

| Forme | De lumens vers l'unité de la table | Source |
|-------|-----------------------------------|--------|
| ponctuelle, sphère | I = Φ / 4π (cd) ; sphère de rayon r : L = Φ / (4π² r²) (nit) | définition du lumen et de la candela (SI) |
| projecteur | I = Φ / (2π (1 − cos θₑ)), θₑ le demi-angle extérieur (cd) | angle solide du cône |
| rectangle, disque (une face, émetteur lambertien) | L = Φ / (π A) (nit) | luminance d'un émetteur lambertien |
| tube (cylindre, deux calottes) | L = Φ / (π · (2π r ℓ + 4π r²)) (nit) | idem, surface du tube |
| soleil | E en lux, donné ; luminance du disque L = E / Ω, Ω l'angle solide du disque | définition de l'éclairement |

La température de couleur se convertit en `LinearSrgb` par le lieu de Planck et les fonctions colorimétriques
CIE 1931 à 2°, normalisée à une luminance de 1 (table de 391 valeurs de 1 000 à 40 000 K par pas de
100 K, faite par l'exemple `fit_tables`). Aucune unité « sans unité » : Unreal en a une par défaut
(5000, spec §18.2), qui ne se transpose pas d'un outil à l'autre. Essai `light_units_round_trip`
(chaque conversion aller et retour, erreur sous 10⁻⁵ en relatif).

**La portée calculée.** `Auto` donne R = √(I_max / E_seuil), E_seuil = `lighting.light.cutoff_lux`
(défaut 0,01 lux, à mesurer sur les captures et B4), I_max l'intensité dans la direction la plus forte
(profil compris). La portée est bornée par `lighting.light.max_range_m` (défaut 10 km) : une lumière plus
lointaine est dite (`lighting.light_units_clamped`). Unreal fixe une portée de 1 000 unités par défaut
(spec §18.2), sans lien avec l'intensité : une lampe forte s'y coupe net, une faible coûte loin.

### 3.23 La table des lumières (DEC-325 Q-5, EX-5, EX-12, SHG-F3)

**Une table par appareil, persistante**, mise à jour par différences, comme la scène de `014` §3.5.

- **Places.** Une lumière vivante a une place (`LightSlot`, `u32`, stable de l'ajout au retrait). Un
  retrait passe par une quarantaine jusqu'au compteur des images en vol (`gpu.md` §3.12).
- **Les soleils** (forme `Sun`) ont une petite table à part, `lighting.sun.capacity` places (défaut 4) :
  ils éclairent tous les pixels, sans grille.
- **L'enregistrement** (`LightRecord`, 64 octets, généré d'une source Slang) :

| Mots | Contenu |
|------|---------|
| 0–2 | position, partie haute (3 × `f32`) |
| 3–5 | position, partie basse (3 × `f32`) ; positions en deux flottants (D12, `014` §3.6) |
| 6 | forme (4 bits) ; drapeaux (12 : deux faces, profil, texture, fonction, éclaire le translucide, éclaire le brouillard, mobile, ombre demandée, réservés) ; canaux (8) ; réservé (8) |
| 7 | direction (octaédrique 2 × 16 bits) |
| 8–10 | intensité (cd), luminance (nit) ou éclairement (lux), par canal de couleur, déjà multipliée par la couleur (3 × `f32`) |
| 11 | portée en mètres (`f32`) |
| 12 | cosinus extérieur, cosinus intérieur (2 × f16 ; projecteur) |
| 13 | rayon de la source (f16) ; échelles diffuse et spéculaire (2 × 8 bits, unorm sur [0 ; 4]) |
| 14 | indice de la fiche de forme (`u32`, `u32::MAX` : aucune) |
| 15 | indice du profil (16 bits) ; indice de la texture ou de la fonction (16 bits) |

- **La fiche de forme** (`LightShapeRecord`, 32 octets) : demi-largeur et demi-hauteur ou rayon du
  disque, demi-longueur et rayon du tube (2 × `f32`) ; tangente (octaédrique) ; longueur et angle des
  volets (2 × f16) ; indice de texture (`u32`) ; réservé.
- **La prise des changements** (`LightIntake`) est un **consommateur des emplacements** (le mécanisme
  F-R3 de `frame.md`, déjà demandé par `014`) : il prend par échange le canal `LightDelta` du module
  (64 octets : entité, sorte `Add`, `Changed`, `Remove`, `Header` ; le composant entier ; règle « une
  valeur par ligne » de `014` R2.1) et les voies de placement des pas non appliqués. Il traduit l'entité
  par **sa** table entité → place de lumière (4 octets par entité de la capacité du monde), écrit les
  enregistrements changés dans la copie processeur (`RangeBuffer`), lève leurs bits sales, monte
  `light_version`. Une entité qui n'est pas une lumière est ignorée, par la même règle que `014` R2.4.
- **L'envoi** : la passe `light_upload` (section `Scene` de `014`, une fois par sortie, `splittable`),
  éteinte quand aucun bit n'est levé.
- **Les lumières qui bougent.** Une lumière dont un pas publie une position différente garde l'état
  d'avant et son pas dans une table creuse (`LightMotion`, 32 octets par lumière mobile) ; la passe
  `lights_view_cull` l'interpole à l'instant τ de la vue **par la fonction de `014`**
  (`R/shaders/placement.slang`, importée) : deux fenêtres à deux cadences voient chacune le bon
  instant. La lumière sort de la table creuse quand son état n'a pas bougé depuis
  `render.movers.states` pas (la règle de `014` §3.6).
- **Rien n'est trié.** Unreal trie chaque image une clé de 32 bits par lumière pour former des plages
  par chemin (spec §4.2) ; ici il n'y a qu'un chemin, donc rien à trier.

**Coût** : zéro quand rien ne change ; 64 octets par lumière changée ; 32 octets de plus pour une forme
changée.

### 3.24 La grille (T-RND-4, EX-2, EX-4, EX-12, EX-17, Q-4, SHG-F4)

**Une grille par vue, en grappes.** Colonnes : les tuiles de `lighting.tile_px` (§3.8). Profondeur :
`lighting.grid.slices` tranches (défaut 32), **exponentielles** entre z₀ = `lighting.grid.near_m` (défaut :
le plan proche de la vue) et z₁, la plus lointaine profondeur visible de la vue (réduction des
`TileRecord`, passe `grid_bounds`), bornée par `lighting.grid.far_m` (défaut 10 km). Tranche d'une
profondeur z : k = ⌊S · ln(z / z₀) / ln(z₁ / z₀)⌋. Source : grappes d'Olsson, Billeter, Assarsson,
HPG 2012 (étude `007` §2.4). Aucune constante d'échelle en dur ; aucune « dernière tranche jusqu'à
2,1 km » (CL-3).

**Une case utile** est une case dont la tranche est **devant** la profondeur la plus lointaine de sa
tuile : tout ce qui se voit (opaque, translucide, brouillard) est devant l'opaque. Les cases derrière ne
reçoivent rien. Aucun masque de profondeur par tuile n'est construit (voir « Brevets » ci-dessous).

**Les entrées.** Deux listes par case, dans la même passe : les lumières (sauf les soleils) et les
décalcomanies (§3.30). Une seule grille sert l'opaque, les décalcomanies, le translucide, le brouillard,
les particules et les lumières d'effets (T-RND-4, EX-12).

**La construction, exacte, sans plafond par case.**

1. `lights_view_cull` : chaque lumière de la table est testée contre le tronc de la vue (sphère de
   portée ; projecteur : sphère serrée autour du cône, forme publiée par Thomas, GDC 2015 « Advancements
   in Tile-Based Compute Rendering », lue le 2026-12-18 ; rectangle : boîte de la face émettrice et des
   volets). Les gardées écrivent une `ViewLight` (32 octets : position relative à la caméra en `f32`,
   portée, direction, cosinus extérieur, forme, place) et leur **boîte d'écran conservatrice** : tuiles
   et tranches couvertes (projection de la sphère bornée : Mara et McGuire, « 2D Polyhedral Bounds of a
   Clipped, Perspective-Projected 3D Sphere », JCGT 2013).
2. `grid_count` : un fil par (lumière, case de sa boîte), réparti par somme préfixe sur les tailles des
   boîtes (noyau de `gpu.md` §3.15) ; test exact de la case (sphère contre boîte de la case en espace de
   vue ; projecteur : cône contre sphère englobante de la case ; rectangle : demi-espace de la face
   émettrice, puis tronc des volets) ; compte atomique par case.
3. `grid_scan` : somme préfixe des comptes → début de chaque liste.
4. `grid_fill` : le même test, écriture de l'indice à la position prise par atomique.

**Les index.** Deux index de 16 bits par mot de 32 bits, empaquetés à la main, quand la vue a au plus
65 535 lumières gardées ; sinon un index par mot (la forme de la vue est refaite au point de service,
hors de l'image ; à l'image où le seuil est franchi, la vue prend le repli ci-dessous). Aucune
conversion de type à la lecture d'un tampon n'est demandée : la grille a **la même taille sur toutes les
plateformes**, la moitié de celle d'Unreal sur Metal (spec §17.2).

**La réserve et son débordement, sans perte (EX-4).** La réserve d'index a une capacité de
`lighting.grid.pool_entries` (règle : cases × `lighting.grid.mean_entries`, défaut 16, à mesurer).
`grid_scan` connaît le total. Les cases dont la liste dépasse la capacité sont marquées **pleines** : leur
liste n'est pas écrite, et leurs pixels **bouclent sur toute la liste des lumières de la vue**, avec le
test de portée par pixel : l'image est juste, plus lente. Le nombre de cases pleines est compté et lu au
point de service ; l'événement `lighting.grid_overflow` part **à chaque point de service** où il est non
nul (regroupé), et la réserve grandit pour l'image suivante (au plus jusqu'au budget de mémoire lu).
Unreal perd des lumières et le dit une fois par session (CL-4). Essais `grid_overflow_loses_no_light`
(réserve forcée à 64 entrées, image égale à celle d'une grande réserve) et
`grid_overflow_is_said_each_service_point`.

**Gardée d'une image à l'autre (DEC-325 Q-5).** En-têtes de case et réserve sont des historiques du
graphe à deux couches. Quand caméra, profondeur, `light_version`, `decal_version` et réglages de la
grille n'ont pas bougé, ses passes sont sautées et la couche d'avant sert (§3.13).

**Une forme mesurée de plus.** `lighting.policy` clé `grid_build` : `light_centric` (ci-dessus, défaut)
ou `cell_centric` (un groupe par colonne teste toutes les lumières de la vue et écrit directement dans
la réserve globale, jamais dans une liste à capacité fixe en mémoire partagée). B-lum-3 tranche. Une
option « deux niveaux » (macro-tuiles puis tuiles) ne sert qu'aux lumières, jamais aux décalcomanies
(§3.30).

**Brevets (DEC-332), et l'autre voie.** Trois familles sont évitées par construction :
(1) **US 12,361,633** (sous-ensemble de lumières « dont les données tiennent dans le cache ») : aucune
liste n'a de capacité fixée par une mémoire ; les listes sont exactes, en mémoire globale.
(2) **US 12,136,165 et US 10,803,655** (AMD ; culling 2,5D par masque de profondeur de tuile ; le second,
actif jusqu'au 2036-01-11 d'après Google Patents lu le 2026-12-18, revendique en tête le culling « par
tuile » d'une liste d'index de lumières dans un pipeline dit « forward ») : aucun masque de profondeur
par tuile ; des grappes en profondeur, indépendantes de la géométrie (Olsson 2012) ; un ombrage
différé en calcul depuis le tampon de visibilité, pas un pipeline de tramage « forward ». La revendication
de tête de US 10,803,655 est large : elle part au conseil, avec la question 2 du §13.4, et l'arbre de
lumières (§3.28), qui n'a aucune liste par tuile, est écrit comme autre voie complète.
(3) **US 12,064,688** (Activision ; décalcomanies) : §3.30.

### 3.25 L'éclairage d'un pixel (EX-2, EX-3, EX-17, SHG-F1, SHG-F2)

Dans la passe `shade` (ou `light_apply` en chemin `split`), pour chaque pixel :

1. **Surface** : reconstruction par `surface.slang` de `014`, matière (§3.20), décalcomanies (§3.30).
2. **Soleils** : boucle sur la table des soleils ; disque par LTC (§3.26).
3. **Case** : tuile du pixel, tranche de sa profondeur ; en-tête de la case.
4. **Mode exact** (la tuile n'est pas au-delà du seuil, §3.27) : boucle sur la liste. Pour chaque lumière :
   test de portée au pixel (d < R), test des canaux, test du côté (face émettrice d'une forme à une face,
   volets) ; puis évaluation des lobes de la classe :
   - ponctuelle et projecteur de rayon nul : lobes évalués en un point ;
   - forme à surface ou rayon non nul : LTC (§3.26) ;
   - atténuation : E = I / max(d², r²) · w(d), fenêtre w(d) = max(0, 1 − (d/R)ⁿ), n =
     `lighting.light.window_exponent` (défaut 8, à mesurer : énergie perdue contre la loi en 1/d² sans
     fenêtre, B4). Unreal multiplie par (1 − (d/R)⁴)² (spec §18.2) : notre fenêtre coupe moins
     d'énergie avant la portée (à R/2 : 0,4 % de moins contre 12 %), et la portée vient de l'intensité ;
   - cône du projecteur : transition d'Hermite entre cosinus extérieur et intérieur ;
   - profil, texture, fonction (§3.31, §3.32) : une lecture chacun ;
   - visibilité : un appel de `shadow_visibility` de `024` (§3.29).
5. **Terme indirect** : celui de `AmbientProvider` (`lumiere-indirecte`, qui lit la lumière du ciel de
   `024`), le spéculaire pondéré par nos tables d'énergie (découpage en deux sommes et terme de F82).
6. **Émission**, puis écriture de la couleur de scène, **pré-exposée** (§3.29).

Diffus et spéculaire sont gardés séparés jusqu'à la fin de la boucle : le taux d'ombrage (§3.12) et les
sous-tuiles (§3.27) partagent une lumière **démodulée** (divisée par les albédos), puis remodulée par
la matière de chaque pixel.

**La lecture uniforme par vague.** Quand l'appareil a les opérations de groupe (G-R1 de `014`), une vague
dont tous les fils lisent la même case lit chaque lumière une fois pour la vague ; sinon chaque fil lit
sa liste. Le choix est fait à l'exécution, par un vote.

**Coût (EX-2).** Par pixel : lumières de sa case. Par image, sur le processeur : rien de plus que les
lancements fixes du §3.9. **Aucune passe par lumière, aucune géométrie englobante, aucun test de
bornes de profondeur** : une lumière à surface n'élargit pas son empreinte, et le rejet hors portée se
fait par pixel dans le calcul (EX-17), sur toutes les plateformes.

### 3.26 Les lumières à surface (T-RND-20)

**Une seule intégration, sans bruit**, par cosinus à transformation linéaire (LTC : Heitz, Dupuy, Hill,
Neubelt, SIGGRAPH 2016, https://dl.acm.org/doi/10.1145/2897824.2925895). Le spéculaire GGX : la forme est
transformée par la matrice inverse lue dans `ltc_ggx` (64 × 64, rugosité et angle de vue), coupée à
l'horizon, intégrée par la formule des arêtes ; amplitude et Fresnel dans la seconde texture. Le diffus :
l'irradiance exacte du polygone coupé à l'horizon (matrice identité). Le vernis : la même table, à sa
rugosité.

| Forme | Méthode | Source |
|-------|---------|--------|
| rectangle | polygone de quatre sommets ; les volets réduisent le rectangle vu depuis le pixel (découpe du polygone par les plans des volets) | Heitz et al. 2016 |
| disque, sphère | disque par l'ellipse transformée ; une sphère est le disque qui fait face au pixel | Heitz, Hill, cours de SIGGRAPH 2017, « Real-Time Line- and Disk-Light Shading with Linearly Transformed Cosines », https://blog.selfshadow.com/publications/s2017-shading-course/heitz/s2017_pbs_ltc_lines_disks.pdf (lu le 2026-12-18) |
| tube | ligne par la même méthode, plus deux calottes en disque | même source |
| soleil | disque à l'infini, rayon angulaire du composant | même source |
| rectangle texturé | texture préfiltrée en niveaux de détail, lue au niveau donné par la forme transformée | Heitz et al. 2016 |

**Les tables sont refaites par nous** (T-RND-20) : l'exemple `fit_tables` ajuste les matrices sur notre
GGX (Smith corrélé en hauteur), par la méthode de l'article ; le code de référence de l'article (licence de
type BSD, mention de l'article obligatoire, étude `014` §2.4) sert d'étalon de l'erreur, jamais de source
copiée. Essai `ltc_table_reproduces_brdf_integrals` : intégrale du lobe sur des polygones tirés au
hasard, écart à la quadrature sous `lighting.ltc.max_error` (défaut 2 %).

**Brevets.** Deux recherches (étude `015` §3 ; ce design, le 2026-12-18) ne trouvent aucun brevet sur les
LTC ; « non tranché » au sens de l'étude : la liste du conseil la porte, comme le brief des personnages le
demande pour le sheen. **Ce qu'Unreal fait** : LTC aussi pour ses rectangles (spec §18.1), mais ses
rectangles sont dessinés par une sphère (CL-17) ; ici l'empreinte est la forme elle-même.

### 3.27 Au-delà du seuil : les sous-tuiles, sans réservoir (DEC-149, DEC-325, T-NON-1, T-NON-2)

**Quand.** `tile_light_mode` calcule, pour chaque tuile, le plus grand nombre de lumières d'une de ses
cases utiles. Au-dessus de `lighting.lights.exact_max_per_cell` (défaut par niveau de rendu, point de
départ 64, à mesurer par B-lum-2), la tuile passe en **sous-tuiles**, si `lighting.subtile.enabled`.

**Comment** (forme publiée par Rock, Giesa, Selgrad, STAG 2026, étude `013` §2.1 ; écrite à nous, sans
rayons). Facteur F = min(2^⌈log₂(n / seuil)⌉, `lighting.subtile.max_factor`), F ∈ {2, 4, 8, 16} ; une
sous-tuile est un bloc de F pixels (2 × 1, 2 × 2, 4 × 2, 4 × 4). Le pixel de rang r (0 ≤ r < F) dans sa
sous-tuile évalue les lumières d'indice i ≡ r (mod F) de sa liste et multiplie par F. Le rang r vient
d'un **brouillage réversible** de la position dans la sous-tuile, changé à chaque image par le numéro
d'image : le bruit est décorrélé d'une image à l'autre et d'une sous-tuile à sa voisine. **Rien n'est
gardé** d'une image à l'autre sur le choix d'une lumière ; aucune lumière n'est tirée selon sa
contribution ; aucun sous-ensemble n'est formé selon une mémoire.

**La reconstruction** (`subtile_resolve`). Chaque pixel en sous-tuiles écrit sa lumière démodulée
(diffus et spéculaire, 2 × RGBA16F) dans une réserve par tuile. La passe somme, pour chaque pixel, les F
valeurs de sa sous-tuile pondérées par la ressemblance (profondeur relative, angle des normales,
rugosité ; poids réglables), normalise, puis remodule par la matière du pixel. L'accumulation dans le
temps est celle de la **couleur** par l'agrandisseur de `032` : le filtre accumule la couleur, jamais
le choix (T-NON-2). Aucun débruiteur d'un fabricant n'est requis (DEC-146 (4)).

**Pourquoi c'est mieux.** Sous le seuil, **aucun bruit** (boucle exacte) : c'est le cas courant. Au-dessus,
le coût par pixel est divisé par F, réglable, lisible (vue `light_mode`). Unreal échantillonne par
rayons pour toutes ses lumières prises par son mode stochastique, et exige les rayons matériels (étude
`013` §2.1) ; sur la machine de mesure, ce mode d'Unreal ne tourne pas.

**Prudence brevets.** L'étude `015` §5 demande que le conseil lise US 12,299,801 sur la répartition par
sous-tuile. Jusqu'à son avis, `lighting.subtile.enabled` vaut **faux** : au-delà du seuil, la boucle
exacte continue (juste, plus lente), et le dépassement est dit (vue `light_mode`, `lighting.status`)
(DEC-303 (2) : un signal visible à la limite). Le mode est écrit, testé et mesuré ; le mainteneur
l'allume (question 4 du §13.4).

### 3.28 L'arbre de lumières (T-RND-4, DEC-303 (2), sous-module `lighting_tree`)

**Ce que c'est.** Un arbre englobant des lumières de la table (hors soleils), à deux enfants : chaque
nœud porte une sphère, un cône d'orientation et une puissance ; l'importance d'un nœud pour un point est
estimée par une gaussienne sphérique (Tokuyoshi, Ikeda, Kulkarni, Harada, SIGGRAPH Asia 2024 ; code MIT
`VSGL` en étalon seulement). Nœud : 32 octets (centre et rayon en f16 relatifs à l'origine de l'arbre,
gardée en deux flottants ; cône octaédrique et cosinus ; puissance ; deux enfants).

**Construction.** Au point de service, quand une lumière est ajoutée ou retirée (tri par code de Morton,
découpe par la médiane) ; quand des lumières bougent, la passe `tree_refit` recale les nœuds de leurs
branches sur la carte, dans l'image. Aucune reconstruction quand rien ne change (`light_version`).

**Usage.** Une tuile passe en mode **arbre** quand son plus grand nombre de lumières par case dépasse
`lighting.tree.min_per_cell` (point de départ 512, à mesurer). Chaque pixel tire
`lighting.tree.samples_per_pixel` lumières (défaut 1 par niveau ; bruit bleu stratifié) en descendant
l'arbre selon l'importance ; il évalue exactement chaque lumière tirée, divisée par sa probabilité. Aucun
état d'une image à l'autre, aucun réservoir (DEC-149) ; reconstruction par `subtile_resolve` et
accumulation de la couleur par `032`.

**Budget (DEC-303 (2)).** Le temps de la carte des passes de lumière est mesuré (temps de carte de
`gpu.md`) ; au-dessus de `lighting.budget_ms` (par niveau), le seuil de l'arbre baisse par pas, jusqu'à
`lighting.tree.min_threshold` ; sous le budget, il remonte avec une hystérésis. Le signal est visible
(`lighting.status`, vue `light_mode`).

**Partagé avec `P10/022`.** L'arbre est la structure que l'illumination globale réutilisera pour tirer les
lumières aux impacts de ses rayons (DEC-149) : une seule écriture.

**Défaut.** Le sous-module est éteint jusqu'au banc B-lum-2 (DEC-130).

### 3.29 Ombres, ciel, exposition et brouillard : les interfaces avec `024`

`024` écrit son design le même jour (brouillon) ; ce design reprend ses noms (`shadow_visibility`,
`wetness_at`, bits R-OCI-6) et fixe ce qu'il lit et ce qu'il donne (§13.6).

| Interface | Sens | Forme | Sans le module de `024` |
|-----------|------|-------|-------------------------|
| visibilité d'une lumière en un point | lue ici | la fonction unique de `024` (§3.10 de son design) : `shadow_visibility(query: ShadowQuery) -> float3`, transmittance RGB, `ShadowQuery { position_rel_camera, normal, light, pixel, flags }` avec `light` = notre place de lumière et le drapeau `SCREEN_PIXEL` ; l'interface et sa variante neutre sont réservées par `014` (R-OCI-1 de `024`), choisies au chargement (axe `constant` de `013`) | la variante neutre rend (1, 1, 1) ; dit (`lighting.status`, « ombres : module absent ») |
| ombre de contact | lue ici, dans la même fonction | `024` (EX-8 de sa spec) | aucune |
| terme indirect (diffus et spéculaire) | lu ici | `indirect_light(p, n, v, roughness) -> IndirectSample { diffuse, specular_prefiltered }`, donnée par `AmbientProvider` : `lumiere-indirecte.md` (qui lit la lumière du ciel de `024` §3.30 : neuf harmoniques et cube filtré), puis `P10/022` ; version `ambient_version` | zéro (aucune ambiance en dur, D-18) ; dit |
| état d'exposition | lu ici | 16 octets (pré-exposition courante, d'avant, exposition, version), la forme fixée par `032` §3.5 | constante (1, 1, 1, 0) |
| mouillé, flaque, ondes | lus ici | `wetness_at(position, normale, matière) -> Wetness { mouillé, flaque, normale_ondes }` du module météo de `024` (R-OCI-5, DEC-334) | sec |
| lumières d'un autre module (éclair, lumières d'effets) | données | une entité `LightSource`, ou `LightTable::add_transient` pour une lumière sans entité, de durée en images (R-OCI-8 de `024`, T-EFX des effets) | — |
| grille, tables des lumières et des décalcomanies | données | ressources de la vue (`LightingResources`, §4) | — |
| bibliothèque d'éclairage | donnée | `shaders/lighting_loop.slang` : `for_each_light(cell, p, …)` et l'évaluation d'une lumière, génériques sur l'évaluateur de lobes ; le translucide et le brouillard de `024` l'importent | — |
| bits d'ombre, de voile, de transparence de la matière | donnés | mot 2 de `MaterialRecord`, sens fixé par `024` (R-OCI-6) | — |

**La pré-exposition (leçon D-33 de Trillion3D).** Toute écriture de couleur de ce design est multipliée
par la pré-exposition courante, puis bornée à la plus grande valeur finie du format de la couleur de
scène (demi-flottant). Essai `exposure_jump_keeps_lighting_finite` : pré-exposition sautée de 2¹⁰, aucun
pixel infini.

### 3.30 Les décalcomanies dans la grille (DEC-325 Q-6, EX-10, T-RND-27, T-NON-33, SHG-F9)

**Ce que c'est.** Une décalcomanie projette une matière de surface (une tache, une affiche, une
fissure, de la boue) dans une boîte orientée du monde, sur les surfaces qui la traversent. Ici, elle ne
se **dessine** pas : elle est rangée dans la grille des lumières (même passe, même tuile, une seconde
liste par case) et **appliquée pendant l'évaluation de la matière** du pixel, avant la lumière.

**Le composant** `ProjectedDecal` (sous-module `lighting_decals`, chemin `lighting.projected_decal`) :

| Champ | Type | Défaut | Rôle |
|-------|------|--------|------|
| `material` | `MaterialRef` | aucune (rien n'est projeté) | une matière de décalcomanie : couleur de base et alpha, normale, rugosité-métal-occlusion, émission (§3.19) |
| `size_m` | `[f32; 3]` | (1 ; 1 ; 1) | la boîte, dans le repère de l'entité ; l'axe Z est la direction de projection |
| `order` | `i16` | 0 | ordre d'application ; à égalité, la place la plus ancienne d'abord |
| `channels` | `DecalChannels` | tous | couleur, normale, rugosité, métal, occlusion, émission : chacun allumé ou non |
| `angle_fade_deg` | `[f32; 2]` | (60 ; 80) | fondu selon l'angle entre la normale de la surface et l'axe de projection |
| `distance_fade_m` | `[f32; 2]` | (aucun) | fondu selon la distance à la caméra |
| `layers` | `u32` | tous | masque comparé aux calques de vue de l'instance (`014` §3.4) |
| `receivers` | `DecalReceivers` | toutes les matières qui l'acceptent | filtre par le drapeau « reçoit les décalcomanies » de la matière (§3.16, mot 1) |

**L'enregistrement** (`DecalRecord`, 96 octets, généré d'une source Slang) : centre de la boîte en deux
flottants (24 o) ; matrice 3 × 3 inverse de la boîte, échelle comprise (36 o) ; identifiant de la
matière de décalcomanie (4 o) ; ordre (2 o) et canaux (2 o) ; fondus d'angle et de distance (4 × f16,
8 o) ; calques (4 o) ; réservé (18 o). La table vit comme celle des lumières (§3.23) : places stables,
quarantaine, copie processeur, bits sales, un envoi par image (`decal_upload`, section `Scene`),
`decal_version`. Une décalcomanie posée sur une entité qui bouge suit son placement, par les mêmes voies
que les lumières.

**Les listes de la grille, sur un seul niveau (T-NON-33).** Dans `lights_view_cull`, chaque
décalcomanie est testée contre le tronc de la vue (sphère de la boîte) et donne sa boîte d'écran ; dans
`grid_count` et `grid_fill`, elle est testée **directement** contre chaque case fine qu'elle peut toucher
(boîte orientée contre boîte de la case, par axes séparateurs). **Aucune liste fine n'est jamais tirée
d'une liste plus grossière**, même quand l'option « deux niveaux » est prise pour les lumières (§3.24).
C'est l'autre voie face à US 12,064,688 (Activision) : sa revendication 1 lue décrit une division du
champ de vision en unités de plus en plus fines, chaque niveau ne testant que les décalques du niveau
grossier (étude `015`, B5) ; DEC-199 et DEC-332.

**L'ordre dans une case.** Les décalcomanies se composent dans l'ordre (`order`, puis place). Les
écritures atomiques de `grid_fill` ne gardent pas l'ordre : la passe `decal_sort` trie chaque liste de
case par sa clé (tri bitonique en mémoire partagée jusqu'à `lighting.decals.sort_shared_max` entrées,
défaut 64 ; au-delà, un tri par fusion en mémoire globale, compté). Le tri ne tourne que pour les cases
qui ont au moins deux décalcomanies, et seulement quand la grille est refaite.

**L'application** (bibliothèque `shaders/decals.slang`, appelée par la passe `shade` et par
`surface_write`). Pour un pixel de matière qui accepte les décalcomanies, et dont la tuile porte le bit
« décalcomanies » (§3.8) :

1. pour chaque décalcomanie de sa case, dans l'ordre : position du pixel dans la boîte (une
   multiplication par la matrice inverse, positions relatives à la caméra) ; rejet hors de la boîte ;
2. coordonnées de texture de la décalcomanie, et leurs **dérivées exactes** : les dérivées de la position
   données par `surface.slang` de `014`, transformées par la même matrice (la règle unique de `014`
   §3.14 ; aucune dérivée d'écran fausse aux bords des triangles, limite relevée par MJP, étude `007`
   §2.12) ;
3. fondus d'angle et de distance ; alpha de la couleur de base ;
4. mélange, canal par canal, dans les paramètres de la surface : couleur, rugosité, métal, occlusion
   par mélange linéaire ; normale par réorientation (la normale de la décalcomanie, exprimée dans le
   repère tangent de la surface, puis renormalisée) ; émission ajoutée.

**Le coût.** Processeur : **zéro par décalcomanie** (aucun dessin, aucune commande). Carte : les tuiles
sans décalcomanie n'exécutent rien de plus (bit de tuile, variante sans boucle) ; une tuile marquée paie,
par pixel, les décalcomanies de sa case. Unreal dessine un cube par décalcomanie et par étape, et son
DBuffer force la prépasse complète (SHG-F9, CL-1). Banc B9 (`bench/decalcomanies`) : 10, 100, 1 000
décalcomanies sur une rue ; temps de la carte, cases au maximum, image égale à celle d'une passe
d'application par décalcomanie écrite pour le banc seulement.

**Sans limite par case, sans perte.** Même réserve que les lumières, même repli sur la liste de la vue
pour une case pleine (§3.24). L'ordre est gardé dans le repli (la liste de la vue est rangée par clé).

**Les décalcomanies permanentes** (posées dans un niveau, immobiles) peuvent être **cuites** dans les
textures des surfaces par la préparation des assets (P4) ; à l'exécution, seules les dynamiques vivent
(étude `007` §2.12). Ce design n'en dépend pas : une permanente non cuite reste une décalcomanie comme
les autres.

**Essais.** `decal_count_draws_nothing` (aucun dessin ni lancement ajouté de 0 à 10³ décalcomanies) ;
`decals_compose_in_order` (trois décalcomanies superposées, l'ordre inversé change l'image comme
attendu) ; `fine_decal_list_never_reads_a_coarse_one` (essai de structure : la passe des décalcomanies ne
lit aucune ressource de l'option « deux niveaux ») ; `decal_gradients_are_exact` (texture rayée sur un
mur oblique, aucune frange au bord des triangles).

### 3.31 Les profils de lumière (EX-16)

**Ce que c'est.** Un profil photométrique donne l'intensité d'un luminaire selon la direction ; il vient
des fabricants de luminaires dans les formats de fichier IES LM-63 et EULUMDAT. L'import (P4, un seul
chemin d'import, `018`) lit le fichier et produit une **table normalisée** : intensité relative sur une
grille (angle vertical × angle horizontal), et l'intensité maximale en candela, qui peut remplacer
l'intensité du composant (`LightSource.unit = Candela`, valeur prise du profil).

**Sur la carte.** Un tableau de textures 2D (`lighting.profiles.resolution`, défaut 256 × 64, à mesurer
sur la galerie de profils du banc B4), une couche par profil, `lighting.profiles.capacity` couches (défaut
64, grandit au point de service jusqu'au plafond de l'appareil). Format R16F. Lecture : une par lumière
et par pixel, à la direction du pixel exprimée dans le repère de la lumière.

**Rien par image.** Le tableau ne change qu'à l'ajout ou au retrait d'un profil (`profile_version`). Un
profil de plus que la capacité attend le point de service suivant ; la lumière s'allume sans profil le
temps d'une image, comptée et dite. Unreal tient au plus 32 profils de 256 pixels (spec §18.2) ; ici les
deux sont des réglages.

**Dans la portée.** Le profil entre dans le calcul de la portée automatique (§3.22) : une lampe qui
n'éclaire que vers le bas ne coûte pas dans les cases au-dessus d'elle (son enveloppe de profil donne la
boîte d'écran de `lights_view_cull`).

### 3.32 Textures et fonctions de lumière (EX-3, EX-16, SHG-F16, CL-16)

Deux façons de moduler une lumière :

| Sorte | Ce que c'est | Où elle vit | Coût par image |
|-------|--------------|-------------|----------------|
| **texture projetée** | une texture (fixe, ou une vidéo de P6) projetée par un projecteur ou posée sur un rectangle | la table des textures sans emplacement (`gpu.md`) | une lecture par lumière et par pixel ; rien d'autre |
| **fonction de lumière** | un programme de matière (§3.20) évalué dans l'espace de la lumière (motif procédural, nuages qui défilent) | une case d'un atlas de `lighting.functions.tile_px` pixels (défaut 128), `lighting.functions.capacity` cases (défaut 64) | **rien tant qu'elle ne change pas** ; une case redessinée quand elle change |

**Quand une fonction change.** Une fonction déclare ses entrées : ses paramètres, et, si elle lit le
temps, sa **cadence** (`lighting.functions.max_rate_hz`, défaut 30, par fonction en dessous). La passe
`light_function_update` (section `Lighting`, avant `shade`) redessine **seulement** les cases dont la
version a bougé ou dont la cadence est échue ; une fonction partagée par plusieurs lumières (même
matière, mêmes paramètres) n'a qu'une case. Unreal redessine toutes les cases utilisées à chaque image,
16 cases par défaut, et renvoie au-delà vers un masque d'écran propre à la lumière (spec §4.8, CL-16,
SHG-F16).

**Atlas plein.** La lumière de trop garde sa fonction sous forme de **dernière image connue** si elle en
a une, sinon s'allume sans fonction ; dans les deux cas, compté, et l'événement
`lighting.function_atlas_full` part au point de service ; l'atlas grandit pour l'image suivante dans la
limite du budget. Jamais une passe de masque d'écran en plus.

**Essais.** `light_function_redraws_only_on_change` (300 images, fonction fixe : une seule case dessinée,
à la première image) ; `animated_function_follows_its_rate` ; `full_atlas_keeps_the_last_image`.

