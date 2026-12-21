# Terrain et végétation — 3.13 à 3.20 La tuile, la quantification, la pyramide, les trous, les indices, le fichier, le chargement, les très grands mondes
Index : [Sommaire et validation](020-terrain-et-vegetation-sommaire-et-validation.md)

### 3.13 La tuile : une cellule du monde de niveau 0 (Q-1, Q-5, DEC-302 (2), DEC-342)

**Unreal fait** des composants de 7 à 510 mailles de côté, dans une liste figée, groupés en acteurs de 8 191 mailles
au plus, avec un découpage propre au terrain, un autre pour le feuillage (256 m) et un autre pour le placement
(`001` §3, CL-10). **Nous faisons** une seule grille : la tuile de sol **est** la cellule de niveau 0 du monde
(`CellKey`, `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.22.1), de côté `world.cell.base_size_m` (64 m par défaut, DEC-342). La cellule de plantes, la
cellule de chargement, la cellule de réseau et la cellule de sauvegarde sont la même (DEC-302 (2)). **Gain attendu** :
aucune table de correspondance, aucun bord de découpage qui ne coïncide pas ; une retouche touche les mêmes cellules
pour le sol, les plantes et la sauvegarde. **Banc** : `prep-monde-cle` (recherche par clé), `bench/terrain-streaming`.

| Champ | Valeur | Réglage |
|---|---|---|
| côté de la tuile | `world.cell.base_size_m` (64 m) | réglage du monde, existant ; rien en plus ici |
| échantillons par côté | 2ⁿ + 1, défaut 129 (pas de 0,5 m : FC5 et Call of Duty prennent 64 m et 129 échantillons, étude `017` §2.1) | `terrain.tile.samples_per_side` ∈ {33, 65, 129, 257, 513}, prise d'effet : recuisson |
| mailles par côté | échantillons − 1 (128 au défaut) | dérivé |
| repère | x vers l'est, z vers le nord, y vers le haut ; l'origine de la tuile est le coin (x, z) minimal de sa cellule ; l'échantillon (i, j) est à (i·pas, j·pas) | constante de format |
| ordre de rangement | lignes de z croissant, x croissant dans une ligne | constante de format |
| diagonale des mailles | alternée en damier (la maille (i, j) coupée de (i, j) à (i+1, j+1) si i + j est pair, sinon de (i+1, j) à (i, j+1)) | constante de format |

**Pourquoi le damier.** Une diagonale toujours dans le même sens donne des crêtes en dents de scie sur les pentes
orientées à 45° ; le damier les répartit (pratique courante des grilles de relief, **inférence**). La même règle sert au
rendu, à la collision (`027` reçoit le sens de chaque maille) et à la requête de sol : ce qui est dessiné est ce qui
est solide (contrat de `001` §5). Essai : `render_and_collision_share_diagonals`.

**Un terrain** est un composant `Terrain` posé sur une entité : il nomme sa source (§3.18), son étendue en cellules
(rectangle de clés de niveau 0), sa palette (§3.17) et ses réglages de scène. Deux terrains ne se recouvrent pas : la
commande `terrain.create` refuse un recouvrement (`terrain.overlap`), parce qu'une cellule n'a qu'un sol.

### 3.14 La quantification : 16 bits par tuile, bords identiques au bit (EX-8, EX-36, Q-2, DEC-342)

**Unreal fait** une hauteur 16 bits sur une plage fixe de ±256 m (pas de 0,78 cm) ou ±655 m (2 cm), rangée avec la
normale dans une texture RGBA8 (`001` §7, TVG-F11). **Nous faisons** une plage **par tuile** : pas en puissance de deux,
décalage multiple du pas. **Gain attendu** : 0,98 mm de pas pour 50 m de relief dans la tuile ; 1,56 cm pour 1 000 m
(calcul, étude `017` §2.2) ; le pas ne dépend plus de la taille du monde. **Banc** : `prep-monde-terrain` (plage par
tuile, raccords par paire de niveaux).

**Le codage.** Une tuile porte :

- `step_exp` (entier signé de 8 bits) : le pas vaut `step = 2^step_exp` mètres ;
- `offset_steps` (entier signé de 32 bits) : le décalage vaut `offset_steps × step` ;
- `q[i, j]` (entier non signé de 16 bits) par échantillon.

La hauteur décodée vaut `h = (offset_steps + q) × step`. Les trois sont entiers jusqu'au dernier produit : `h` est un
entier fois une puissance de deux.

**Le choix du pas, à la cuisson.** `step_exp` est le plus petit entier tel que `(h_max − h_min) / 2^step_exp ≤ 65 535`,
borné en bas par `terrain.height.min_step_exp` (−12 : 0,24 mm). `offset_steps = floor(h_min / step)`. La cuisson calcule
en `f64`, sans contraction (Rust ne fusionne pas les multiplications et additions de lui-même) : deux machines donnent
les mêmes octets (DEC-328 Q-8).

**L'exactitude en flottant 32 bits.** Si `|offset_steps + q| < 2²⁴`, la hauteur décodée est **représentable
exactement** en `f32` (une mantisse de 24 bits porte tout entier de moins de 2²⁴, fois une puissance de deux). La cuisson
le vérifie et monte `step_exp` si besoin (`terrain.height_out_of_exact_range` dans le rapport). Exemple : à 8 000 m
d'altitude avec un pas de 1,56 cm, `offset_steps + q` vaut ≈ 512 000 : très sous 2²⁴ (16,7 × 10⁶).

**La règle des bords (le cœur de EX-2).** Un échantillon de bord appartient à deux tuiles (quatre pour un coin). La
cuisson :

1. calcule le pas de chaque tuile sur ses échantillons propres ;
2. pour chaque échantillon de bord partagé par des tuiles A et B, l'arrondit au multiple du **plus grand** des pas
   des tuiles qui le partagent (le plus grand des quatre pour un coin) ;
3. élargit, si besoin, la plage de chaque tuile pour contenir ses bords arrondis, sans changer son pas (si la plage
   élargie dépasse 65 535 pas, le pas de la tuile monte d'un cran et la cuisson reprend au point 2 pour ses voisines) ;
4. écrit `q` de chaque tuile.

**Pourquoi c'est exact.** Les pas sont des puissances de deux et chaque décalage est un multiple de son pas. Une
valeur multiple du plus grand pas est donc multiple de chaque pas plus petit. Elle se code sans perte dans les deux
tuiles et se décode en la **même** valeur `f32` des deux côtés. Les deux tuiles dessinent le même sommet au bit près :
aucune fissure, sans lire la tuile voisine. Essais : `shared_edge_decodes_identically` (10⁴ paires de tuiles tirées,
pas différents) ; `corner_decodes_identically` ; `seams_bit_exact_all_level_pairs` (§3.24).

**Le coût de la règle.** Un bord perd au plus la moitié du plus grand pas de ses voisines (≤ 0,8 cm pour 1 000 m de
relief dans la tuile voisine). C'est plus fin que le pas fixe d'Unreal et ce n'est fait qu'aux bords. Banc :
`prep-monde-terrain` mesure l'écart maximal au relief source sur un relief de montagne et un relief de plaine.

### 3.15 La pyramide : le lointain du sol (EX-21, TVG-F14)

**Unreal fait** un HLOD de terrain par proxy, un maillage et une texture de 256 texels par proxy, non fusionnés
(TVG-F14). **Nous faisons** une **pyramide de tuiles** : le niveau k couvre 2^k × 2^k cellules de niveau 0 avec le même
nombre d'échantillons (129) ; une tuile de niveau k a pour clé la `CellKey` de niveau k. **Gain attendu** : un seul
mécanisme, de 0,5 m à des kilomètres ; aucune géométrie à cuire pour le lointain ; mémoire par niveau constante.
**Banc** : `bench/terrain` (vue de 20 km), `bench/terrain-streaming`.

- **Décimation.** L'échantillon (i, j) de la tuile de niveau k+1 est l'échantillon (2i, 2j) de ses enfants : aucune
  moyenne, aucun filtre. C'est ce qui permet au fondu des sommets d'atteindre exactement le sommet du parent (§3.24 ;
  CDLOD, Strugar 2009, « morph vers la grille parente »). La quantification de chaque niveau suit la règle du §3.14.
- **Nombre de niveaux.** De 0 jusqu'au niveau où une tuile couvre tout le terrain, borné par `terrain.pyramid.max_levels`
  (16 : une tuile de niveau 15 couvre 2 097 km). Un terrain de 100 km² a 9 niveaux ; un terrain de la taille d'un pays
  en a 14.
- **Bornes des nœuds.** À l'installation d'une tuile, une passe réduit ses hauteurs en minimum et maximum par nœud de
  `terrain.lod.node_quads` mailles (32 : 4 × 4 nœuds par tuile), en demi-flottants relatifs au décalage de la tuile
  (16 nœuds × 4 o = 64 o). Le choix des nœuds lit ces bornes (§3.21).
- **Le lointain sans géométrie à part.** Ce que Unreal fait par HLOD, la pyramide le fait par ses tuiles hautes :
  à 20 km, le sol est une tuile de niveau 8 ou 9, dessinée par les mêmes paquets.

### 3.16 Les trous : un bit par maille, lu partout (EX-12, EX-63, TVG-F23)

**Unreal fait** une couche de visibilité de 8 bits, un composant à trous passe en matière masquée (un jeu de shaders de
plus, un test d'opacité par pixel), seuil de 0,667 figé en collision et seuil de la matière à l'affichage (CL-3,
TVG-F23). **Nous faisons** un bit par maille. **Gain attendu** : un seul test (EX-63), aucun changement de chemin de
dessin, aucune lecture de texture par pixel pour le trou. **Banc** : essai `hole_is_one_bit_everywhere`, compte des
recettes (aucune de plus).

| Lecteur | Ce qu'il fait du bit |
|---|---|
| rendu | les deux triangles de la maille sont écartés par le sommet (position hors du cube de coupe), comme le chemin `instances` de `014` écarte un triangle au-delà du compte ; aucun test dans le fragment |
| collision | la maille reçoit `MATERIAL_HOLE` (0xFFFF, `027`) ; les corps la traversent ; règles des rayons, roues et formes de `027` |
| navigation | `nav_geometry(cell)` rend le bit tel quel |
| requête de sol | champ `hole` du `GroundSample` |
| herbe et plantes | aucun brin ni aucune plante générée dans une maille trouée ; une plante posée sur un trou est signalée (`vegetation.size.check`) |

**Dans la pyramide.** Une maille de niveau k+1 est trouée si et seulement si ses quatre mailles enfants le sont. Un trou
plus petit qu'une maille du niveau dessiné se ferme donc au loin ; jamais une terre n'est percée au loin. Le fondu des
sommets (§3.24) ne déplace aucun bit. Le trou ne retient pas le niveau le plus fin (leçon D-3 de Trillion3D) : le choix
des nœuds ne lit pas les trous. Essai `hole_does_not_pin_finest_level`.

### 3.17 La carte d'indices et la palette du sol (Q-3, EX-9, DEC-342)

**Unreal fait** une texture de poids de 8 bits par groupe de quatre couches, des couches sans borne de nombre, un coût
de pixel qui croît avec elles (CL-4). **Nous faisons** un **indice de matière de 16 bits par échantillon**, aligné sur
les hauteurs (même grille, même rangement), plus, en option par tuile, un second indice de 16 bits et un poids de
8 bits pour les transitions larges. **Gain attendu** : 65 535 matières, coût de pixel constant, mémoire qui ne suit pas
le nombre de couches. **Banc** : `prep-terrain-matiere` (indices 8 et 16 bits contre masques, 4, 16 et 64 couches : temps
par pixel, mémoire, scintillement aux transitions).

**La palette** (`TerrainPalette`, asset du projet, sorte `terrain_palette`) : une table d'entrées indexée par l'indice.
Une entrée (`PaletteEntry`) porte :

| Champ | Type | Rôle |
|---|---|---|
| `material` | identifiant de matière de `015` (32 bits) | la matière (couleur, normale, rugosité, textures BC7 et ASTC de DEC-334) |
| `physics_material` | identifiant de `027` (16 bits) | frottement, son des pas, effets |
| `height_blend` | demi-flottant, mètres | relief de mélange : la matière la plus haute gagne aux transitions (§3.25) |
| `blend_height_map` | canal de la texture de la matière (`015` : occlusion, rugosité ou une carte dédiée) | carte de hauteur pour le mélange |
| `triplanar` | booléen | projection sur trois plans pour les fortes pentes |
| `far_color` | sRGB 8 bits × 3 | couleur moyenne, pour les niveaux lointains sans texture virtuelle |
| `grass` | jusqu'à quatre couples (espèce d'herbe, poids 8 bits) | espèces d'herbe qui poussent là (§3.47) |
| `walkable` | booléen | lu par la navigation |
| `deformable` | profondeur maximale de trace (m), raideur | neige, boue, sable : champ de contact et opérations `imprint` |
| `tint_variation` | 8 bits | variation lente de teinte, par bruit du monde |

**Dans la pyramide** : l'indice de niveau k+1 est l'indice de l'échantillon (2i, 2j) de l'enfant (décimation, comme les
hauteurs). Les tuiles lointaines gardent ainsi les matières vraies ; leur couleur moyenne vient de `far_color` ou de la
texture virtuelle (§3.26).

**Valeurs réservées** : l'indice 0xFFFF est « aucune matière » (rendu en matière neutre de `015`, compté) ; aucune autre
valeur n'est réservée. La palette d'un terrain a au plus `terrain.palette.max_entries` entrées (défaut 4 096, borne
65 535 ; le plafond borne la table de la carte, 4 096 × 32 o = 128 Ko).

### 3.18 Le fichier : la source et le cache (Q-12, DEC-342)

**Unreal fait** un relief rangé dans les textures de ses composants, copié pour la collision, l'herbe, la géométrie
virtualisée et le HLOD (TVG-F13). **Nous faisons** : le projet garde la **source** ; la cuisson produit des **tuiles
cuites**, qui sont un cache reconstruit (DEC-342, T-MON-7). **Gain attendu** : une seule vérité ; un format cuit qui peut
changer sans toucher la source. **Banc** : `prep-monde-cook` (100 km², entier et incrémental).

**La source** (`<nom>.terrain/`, format `t3dd.terrain_source.v1`) :

| Fichier | Contenu |
|---|---|
| `terrain.toml` | version, cellule d'origine, étendue en cellules, échantillons par côté, palette, liste ordonnée des couches d'édition (nom, force, verrou, masque, visible), splines (points, tangentes, largeurs, matières, effets), règles de placement liées |
| `base/<x>_<z>.bin` | relief de base d'une tuile de niveau 0 : en-tête de 16 o (magie, version, côté, drapeaux) ; hauteurs `f32` (côté² × 4 o) ; indices `u16` ; bits de trou |
| `layers/<couche>/<x>_<z>.bin` | blocs de 16 × 16 échantillons touchés par la couche : liste de blocs (x, z du bloc sur 8 bits chacun), puis, par bloc, écart de hauteur `f32`, indice `u16` et poids d'indice `u8`, bit de trou à poser et à retirer |
| `grass/<espèce>/<x>_<z>.bin` | couches de densité et de facteur de hauteur de l'herbe, 8 bits à 1 m (module `grass`, §3.47) |
| `plants/<x>_<z>.bin` | plantes posées à la main dans la cellule : fiches de 16 o (§3.38) |

Les fichiers binaires sont rangés **par tuile** : un trait ne réécrit que les tuiles touchées ; un dépôt git ne voit
changer que ces fichiers. Les nombres sont en petit-boutiste. Un champ inconnu ou un bloc d'une version plus récente est
gardé tel quel et dit (règle de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`, OBJ-F28).

**La tuile cuite** (sorte `terrain_tile`, format `t3dd.terrain_tile.v1`) : un asset par (terrain, niveau, cellule).

| Octets | Champ |
|---|---|
| 0 à 3 | magie `T3HT` |
| 4 à 5 | version du format (1) |
| 6 à 7 | drapeaux : second indice, trous présents, horizon présent, estampe présente, lignes prédites |
| 8 | niveau k |
| 9 | log₂(côté − 1) (7 pour 129) |
| 10 | `step_exp` (signé) |
| 11 | réservé, à zéro |
| 12 à 15 | `offset_steps` (signé) |
| 16 à 17, 18 à 19 | `q` minimal et maximal de la tuile |
| 20 à 27 | clé de cellule (`CellKey`, 64 bits) |
| 28 à 31 | somme de contrôle CRC-32 de la suite |
| puis | `q` (côté² × 2 o) ; indices (côté² × 2 o) ; bits de trou ((côté − 1)² bits, complétés à 4 o) ; second indice et poids (côté² × 3 o) si le drapeau ; horizon (§3.27) si le drapeau ; estampe (§3.42) si le drapeau |

**Lignes prédites** (drapeau) : avant la compression par blocs de `017`, chaque ligne de `q` est réécrite en écarts au
voisin de gauche, en zigzag (un écart signé devient un entier non signé). Un relief lisse donne des petits entiers, que
zstd range mieux. C'est une préparation à nous, au sens de DEC-331 (préparation avant zstd) ; le gain se mesure
(`prep-monde-cook`) et le drapeau reste éteint s'il ne gagne pas. LERC n'est pas employé (brevet d'Esri, étude `017`
§2.2).

**La cuisson incrémentale (D10).** Une retouche marque ses tuiles de niveau 0. La cuisson refait : (1) ces tuiles ;
(2) leurs voisines dont un bord a changé de valeur arrondie (règle du §3.14) ; (3) la chaîne de leurs parents jusqu'au
sommet de la pyramide (un parent par niveau : 9 tuiles pour 100 km²). Chaque refaite est une action de `018`, clé
d'action par empreinte de la source de la tuile et de ses voisines de bord : une tuile dont rien n'a changé n'est pas
refaite. Essai `edit_recooks_only_touched_tiles` (une retouche de 10 m au centre : une tuile, ses parents, aucune voisine).

### 3.19 Le chargement : tuiles et cellules sont des unités de `017` (EX-1, EX-21, T-IO-9, T-MON-4)

**Unreal fait** des proxies chargés par la partition du monde, un gestionnaire de textures propre au terrain, des
niveaux de détail limités par le mip résident (`001` flux B). **Nous faisons** : le module `terrain_render` est un
`ResidencyClient` de `017`. Une **unité** est une tuile (niveau, cellule) ; elle n'a qu'un niveau de résidence (la tuile
est entière ou absente). **Gain attendu** : un seul budget de lecture pour tout le moteur, prédiction par la vitesse,
aucune image bloquée. **Banc** : `bench/terrain-streaming` (traversée à 30, 55 et 278 m/s : aucune image manquée,
mémoire bornée).

**Le vœu d'une tuile** (`evaluate`) : la tuile de niveau k est voulue si sa boîte (cellule × bornes de hauteur) est à
moins de `R_k × (1 + terrain.residency.margin)` d'une vue, `R_k` étant la portée du niveau k du choix des nœuds
(§3.21), et si la vue la regarde dans son cône élargi (`terrain.residency.cone_deg`) ou si elle est à moins de
`terrain.residency.near_m`. La distance se prend à la **position prédite** de la vue : `position + vitesse × L`, avec `L`
la latence de lecture mesurée par `017` (T-MON-4).

**La priorité** : les niveaux hauts d'abord (un parent est toujours plus prioritaire que ses enfants), puis la distance.
Le sommet de la pyramide est voulu dès le chargement du terrain : il n'y a jamais d'image sans sol. **Un nœud ne s'affine
que si la tuile de son niveau plus fin est résidente** ; sinon il garde son niveau, compté (`terrain.stats.read`,
`refine_waiting`). Leçon D-2 de Trillion3D : aucune image ne montre un trou pendant un chargement.

**L'éviction** : une tuile non voulue depuis `terrain.residency.keep_s` secondes est rendue (marge contre le va-et-vient ;
la règle de `017` décide sous pression mémoire). Une tuile rendue garde sa place d'atlas jusqu'au compteur des images en
vol (`gpu.md` §3.12).

**L'installation** (`install`) : copie des sections de la tuile dans l'atlas (tranches de tableaux de textures R16 et
R16UI, tampon de bits de trou), écriture de l'en-tête dans la table des tuiles, lancement des passes de normales et de
bornes à l'image suivante. Coût par tuile : ≈ 70 Ko envoyés ; sous le budget en millisecondes de `017`.

**Les cellules de plantes** sont des unités du client `vegetation_render` (§3.39) ; les imposteurs, des unités du même
client, voulues tant qu'une instance de leur espèce est résidente.

### 3.20 Les très grands mondes (EX-8, D12, DEC-330, T-MON-1, T-MON-2)

**Unreal fait** des acteurs de 8 191 mailles au plus et une plage verticale fixe ; la précision lointaine passe par
l'origine du monde. **Nous faisons** : la tuile est rangée par sa clé de cellule de 64 bits (2²⁰ × 64 m = 67 000 km de
côté) ; les hauteurs sont codées par tuile (§3.14). **Gain attendu** : même erreur à 10 000 km de l'origine qu'à
10 m. **Banc** : `prep-monde-precision` (erreur en pixels et en mètres à 10, 100, 1 000 et 6 400 km).

**Comment la carte calcule une position sans double précision.** Les cartes d'Apple n'ont pas de flottants 64 bits
(table du §3.12) ; rien n'en dépend.

- **À l'horizontale** : chaque vue envoie sa caméra en **(cellule entière, position dans la cellule en `f32`)**, calculés
  sur le processeur en `f64` par `t3dd_math::world`. Un sommet de tuile se place par la différence **entière** des
  cellules (exacte), fois la taille de cellule, plus sa position dans la tuile. Tant que la différence de cellules est
  sous 2²⁴ / 64 (262 144 cellules, 16 700 km), le produit est exact en `f32` ; la portée de vue est bien plus courte.
- **À la verticale** : la hauteur décodée est exacte en `f32` (§3.14) ; on lui retire l'altitude de la caméra (en
  `f32`) : l'erreur vaut l'unité du dernier chiffre de l'altitude de la caméra, ≈ 0,5 mm à 8 000 m.
- **Ce que donne la chaîne** : une position relative à la caméra en `f32`, avec la règle unique de `t3dd_math` (T-MON-2).
  Aucune table par tuile et par vue n'est envoyée à chaque image : la caméra change, pas les tuiles.

**Ce qui reste en `f64`** : la requête de sol rend la hauteur en `f64` (`WorldPosition`) ; les opérations datées portent
leur centre en entiers dans le repère de leur cellule (§3.32) ; la collision reçoit des hauteurs `f32` dans le repère de
sa cellule (DEC-330 : 32 bits dans la cellule, 64 bits pour placer les cellules).

**Planètes** (T-MON-11) : hors de ce design. Une tuile de face de cube aurait la même forme ; la clé de cellule porterait
la face. Rien ici ne l'empêche : aucune formule ne suppose un plan infini, sauf la diagonale et le repère local de la
tuile, qui restent vrais sur une face.

**Chiffres d'ordre de grandeur** (calcul ; mesurés par `prep-monde-cook`) :

| Monde | Tuiles de niveau 0 | Source (6 o par échantillon) | Cuit, brut (4 o + pyramide) |
|---|---|---|---|
| 16 km² (ville) | 3 907 | 0,4 Go | 0,34 Go |
| 100 km² (Far Cry 5) | 24 414 | 2,4 Go | 2,1 Go |
| 280 km² (Call of Duty, 16,8 km de côté) | 68 906 | 6,8 Go | 6,0 Go |
| 1 000 km² à 1 m (`samples_per_side` = 65) | 244 141 | 6,2 Go | 5,4 Go |

Ces tailles sont brutes. La compression par blocs de `017` et les lignes prédites les réduisent ; le banc donne le
facteur. À titre de repère, Ghost of Tsushima range ≈ 107 Mo par km² toutes cartes comprises (étude `017` §2.7) ; notre
sol cuit à 0,5 m pèse 21 Mo par km² brut, pyramide comprise.

**Qui lit quoi dans une tuile** (une seule donnée, plusieurs lecteurs : TVG-F13 disparaît)

| Section de la tuile | Rendu du sol | Collision (`027`) | Requête de sol | Herbe | Plantes | Navigation | Texture virtuelle (`031`) |
|---|:---:|:---:|:---:|:---:|:---:|:---:|:---:|
| hauteurs `q` + en-tête | oui | oui (décodées en `f32`) | oui | oui | oui (sol dessiné) | oui | non |
| indices de matière | oui | oui (matière de maille) | oui | oui (espèces) | oui (filtres des règles) | oui (`walkable`) | oui |
| second indice et poids | oui | non | oui | oui | non | non | oui |
| bits de trou | oui | oui (`MATERIAL_HOLE`) | oui | oui | oui | oui | non |
| écart (opérations) | oui | oui | oui | oui | oui | oui | oui (pages sales) |
| horizon | non (lu par `024`) | non | non | non | non | non | non |
| estampe | oui (matière du sol) | non | non | non | non | non | oui |
| couches d'herbe | non | non | non | oui | non | non | non |

Aucune copie de la hauteur n'est faite pour un lecteur : la collision décode les cellules actives en `f32` (DEC-330), la
requête de sol garde la forme compacte. Unreal garde au moins cinq copies (rendu, collision simple et complexe, herbe,
navigation, géométrie virtualisée : TVG-F13).

**Les essais de ce chapitre**

| Essai | Ce qu'il vérifie |
|---|---|
| `step_follows_tile_range` | le pas d'une tuile est la plus petite puissance de deux qui couvre sa plage |
| `shared_edge_decodes_identically`, `corner_decodes_identically` | règle des bords, 10⁴ paires et 10³ coins tirés |
| `decoded_height_is_exact_f32` | `offset_steps + q < 2²⁴`, décodage exact ; la cuisson refuse sinon |
| `cook_same_bytes_two_machines` | même source, mêmes octets, sur arm64 et x86-64 (CI) |
| `pyramid_is_decimation` | l'échantillon (i, j) du parent est l'échantillon (2i, 2j) de l'enfant, hauteur et indice |
| `hole_closes_only_if_all_children` | règle des trous dans la pyramide |
| `render_and_collision_share_diagonals` | même diagonale dans le rendu, la collision et la requête de sol |
| `edit_recooks_only_touched_tiles` | cuisson incrémentale |
| `refine_waits_resident_tile` | aucun affinement sans tuile résidente |
| `far_tile_has_same_error_at_10000_km` | position d'un sommet à 10 m et à 10 000 km de l'origine : même erreur |
| `unknown_tile_section_round_trips` | une section inconnue d'une source plus récente est gardée telle quelle |
