# Étude — la grille du sol de la vue 3D, sans bruit à toutes les distances

Date : 2026-12-15. Auteur : agent de recherche. Aucune ligne de code n'est écrite ici.
Marques : « source » (lu, avec lien ou chemin), « inférence » (raisonnement), « non vérifié ».

## 1. La demande et la question

Le mainteneur trouve la grille du sol « bruitée » au loin : moiré (motif de franges qui naît quand
deux trames fines se croisent), crénelage (escaliers), lignes qui fourmillent (elles scintillent
quand la caméra bouge). La question : qu'est-ce qui crée ce bruit chez nous, comment les autres
l'évitent, et que faut-il écrire dans `crates/t3dd_editor/src/space.rs` pour faire mieux sans coût
de plus par pixel (la règle d'or est le nombre d'images par seconde).

Ce que je n'ai pas pu faire : voir l'image. Je n'ai lancé ni build ni banc. Le diagnostic ci-dessous
vient de la lecture du code ; il dit ce qui est déjà bon, ce qui est suspect, et il demande un essai
de reproduction avant toute modification (étape 0 du § 5).

## 2. Ce que fait notre grille aujourd'hui (source : `space.rs`, lu le 2026-12-15)

La grille est calculée sur le processeur, ligne par ligne et non pixel par pixel en entier : pour
chaque rangée de l'image, on découpe en morceaux de 512 colonnes (`FLOOR_PIECE`), on lit l'état du
sol aux deux bords du morceau (`FloorSample` : empreinte d'un pixel sur le sol dans chaque sens,
part visible de chaque taille de cases, brume), puis chaque ligne qui croise le morceau est posée
sur les pixels qu'elle couvre (`FloorPiece::lay`). L'encre et l'opacité sont lues une fois par
groupe de 16 colonnes (`FLOOR_GROUP`), pas par pixel. Les chiffres de coût sont donc ceux des
lignes posées, pas ceux de tous les pixels du sol.

Les trois mécanismes que le mainteneur nomme existent déjà :

| Mécanisme | Où | Ce qu'il fait |
|-----------|----|---------------|
| Largeur d'au moins un pixel, pâlie d'autant | `floor_grid`, fermeture `width` : `(pixels.max(1.0), pixels.min(1.0))` ; `shares.0 = part d'encre × pixels.min(1)` | Une ligne plus fine qu'un pixel est élargie à un pixel et son opacité est multipliée par la largeur d'origine. |
| Estompe par espacement à l'écran | `FloorGrid::shows` : `fade_opacity((pas / empreinte − gone) / (whole − gone))`, `fade_opacity` = pas lissé (`3t²−2t³`) | Une taille de cases est entière au-dessus de `floor_fade_whole` (16 points par défaut), disparue sous `floor_fade_gone` (8 points). |
| Brouillard vers l'horizon | `FloorGrid::hazed` | Fondu par la distance devant l'œil, en hauteurs de caméra (20 puis 50 par défaut). |
| Couverture d'un pixel | `coverage(off, width) = clamp(width/2 + 1/2 − off, 0, 1)` | Rampe linéaire d'un pixel de large : un filtre « boîte ». |

Le calcul de l'empreinte (`spread`, `moved_squared`) est exact : c'est la longueur du gradient de
la position sur le sol, en mètres par pixel, dans chaque sens. L'estompe prend `max(across_x,
across_z)` : une taille entière apparaît ou disparaît pour les deux sens à la fois, jamais l'un seul
(pas de hachure).

### Ce qui peut créer le bruit au loin

Verdict sur les pistes du mainteneur, d'après le code :

1. « Une ligne plus fine qu'un pixel est dessinée à pleine intensité » — **non** (inférence, code
   lu) : la largeur est bornée à un pixel et l'encre est pâlie d'autant. Au réglage par défaut
   (1 point), la ligne fait un point, donc un pixel ou deux selon l'écran, et aucune ligne n'est
   sous-pixel. Le défaut existerait seulement si `floor_line_points` descendait sous un pixel et
   que la pâleur n'était pas répercutée dans `shares`, ce qui est fait.
2. « L'estompe se fait sur `max(...)` et non par direction » — **vrai, mais ce n'est pas la
   source du bruit** (inférence). Le `max` est le choix prudent : il retire les deux familles de
   lignes ensemble, ce qui évite la hachure. Son coût est ailleurs : en vue rasante, la famille de
   lignes dont l'espacement à l'écran est large disparaît trop tôt, parce que l'autre sens est
   écrasé. Cela appauvrit la grille, cela ne la rend pas bruitée.
3. « Aucun retour vers la couverture moyenne » — **vrai, mais sans effet aux réglages par défaut**
   (inférence). Les lignes sont éteintes à 8 points d'espacement, bien avant que les cases passent
   sous un pixel ; le régime où la moyenne est nécessaire n'est donc pas atteint. Il le serait si
   le mainteneur baissait `floor_fade_gone` vers 1 à 2 pixels.

Ce que la lecture rend plus suspect (inférence ; à confirmer par l'essai de l'étape 0) :

- **Noyau de la ligne : une boîte d'un pixel.** `coverage` est un trapèze à bords linéaires d'un
  pixel. Une ligne d'un à deux pixels qui avance de 0,3 pixel par image change de valeur par
  sauts visibles d'une image à l'autre : c'est le « fourmillement » en mouvement, même quand chaque
  image fixe est correcte. Iñigo Quilez écrit que remplacer la boîte par un noyau triangulaire
  améliore la stabilité dans le temps pour presque le même coût (source : iquilezles.org, article
  « morecheckerfiltering » ; page sans date lisible ; non daté).
- **Opacité en marches de 16 colonnes, et interpolée linéairement sur 512 colonnes.** Près de
  l'horizon la mesure de l'empreinte varie vite (elle suit l'inverse de la distance) : lue aux deux
  bords et interpolée, elle s'écarte de la vraie valeur ; lue une fois par groupe de 16, elle fait
  des marches sur les lignes presque horizontales. Un essai du dépôt affirme « no jump and no
  dash » (`far_away_the_lines_of_the_floor_fade_into_the_ground_with_no_jump_and_no_dash`), mais je
  ne l'ai pas lancé et je ne sais pas à quel angle ni à quelle distance il regarde.
- **Coupure sèche à `floor_faintest`.** Une taille dont l'opacité reste sous 0,03 aux deux bords
  d'un morceau est sautée (`continue`), et un groupe sous le seuil n'est pas posé (`paint`
  renvoie `None`) : une marche de ± 0,03 d'opacité, petite mais qui bouge avec la caméra.
- **Le sol sans filtrage dans le temps.** Aucune accumulation d'une image à l'autre : la stabilité
  dépend entièrement du noyau et du fondu.
- **La profondeur.** Chaque pixel de ligne est refusé ou accepté contre la profondeur déjà écrite
  (`*depth <= floor`) ; la ligne est levée de 1 cm (`floor_lift`, 0,01 m). Loin et haut, l'écart
  relatif de profondeur est de l'ordre de `lift / hauteur` (inférence : 1e-4 pour 100 m de
  hauteur), contre la précision relative d'un `f32` (~6e-8, source : norme IEEE 754) : marge large
  aux hauteurs courantes ; **non vérifié** au-delà de quelques kilomètres de hauteur.

## 3. Comment fait Unreal (partie qui l'étudie)

Lu : `Engine/Source/Editor/UnrealEd/Private/EditorComponents.cpp`, fonction qui dessine la grille
du niveau (UE 5.8, lecture locale du 2026-12-15) ; les fichiers de matière
(`Engine/Content/EditorMaterials/LevelGridMaterial*.uasset`, `AntialiasedGridFloor`,
`TextureGridCascaded1D/2D`, `TilingAAGrid`) sont binaires : **non lus**, leur contenu est une
inférence d'après leurs noms.

- Il garde **deux voies**, choisies par une variable de console : « 1 : anticrénelage analytique »
  et « 2 : à base de texture (par défaut) » (source : le texte de la variable dans le fichier
  ci-dessus). Le choix par défaut est la voie texture : une texture de grille filtrée par le
  matériel (mipmaps, filtrage anisotrope) plutôt qu'un calcul exact. Inférence : c'est un filtrage
  « gratuit » de la carte, qui lisse au loin mais flou, et dont la qualité dépend du filtrage
  anisotrope, de l'anticrénelage multi-échantillon et, en son absence, d'un biais d'opacité (le
  code met un biais d'alpha de 0,05 sans MSAA « pour voir les lignes derrière la grille »).
- Il y a **trois niveaux de grille** à échelles étagées d'un facteur 10 (le code construit un
  triplet de largeurs : grosses, moyennes, fines lignes ; en perspective, des multiplicateurs
  par niveau).
- Le **fondu est un réglage d'opacité globale** (variables « 3DGridFade » et « 3DSnapFade »), pas
  une estompe calculée par la dérivée à l'écran dans ce code C++ ; la dérivée à l'écran, si elle
  existe, est dans la matière binaire : **non vérifié**.
- La surface suit la caméra (origine posée sous l'œil) : la grille est infinie sans effet de bord.
- Aucun anticrénelage temporel propre à la grille dans ce code : il dépend de celui de la vue
  (**non vérifié** pour la matière).

Ce qu'il faut dépasser (inférence) : Unreal compte sur le matériel et sur une opacité réglable ;
nous pouvons faire strictement mieux avec un filtre analytique par ligne, qui ne coûte presque rien
puisque nous connaissons l'empreinte exacte du pixel.

## 4. L'état de l'art sur le web (DEC-313)

| Technique | Source | Date | Ce qu'elle apporte |
|-----------|--------|------|--------------------|
| « Pristine grid » (Ben Golus) | article Medium « The Best Darn Grid Shader (Yet) », lien `bgolus.medium.com/the-best-darn-grid-shader-yet-727f9278b9d8` (page refusée en direct : 403 ; lue par un miroir et par le code publié en gist `gist.github.com/bgolus/d49651f52b1dcf82f70421ba922ed064`) | octobre 2023 (un fil Reddit du 20 oct. 2023 le reprend ; le gist affiche « dernière activité 24 juillet 2026 ») | Dérivée des coordonnées par axe ; largeur de ligne bornée de `dérivée` à `0,5` ; adoucissement de bord à 1,5 × dérivée ; intensité mise à l'échelle `largeur voulue / largeur tracée` ; **quand la dérivée grandit (cases plus petites qu'un pixel), fondu vers la couverture moyenne `largeur voulue`** ; les deux axes sont fusionnés par `lerp(g.x, 1, g.y)`. Le texte détaillé de l'article n'a pas pu être relu en direct : le résumé du gist est la source, le reste est **non vérifié**. |
| Filtre exact d'une grille (Iñigo Quilez) | iquilezles.org, article « filterableprocedurals » (lu) et « morecheckerfiltering » (vu en résumé) | sans date lisible | Largeur de noyau `w = max(|dpdx|, |dpdy|)` par axe, valeur filtrée en forme fermée sur la boîte `[p − w/2, p + w/2]` ; un noyau **triangulaire** améliore la stabilité temporelle pour presque le même coût (résumé : **non vérifié** dans le texte même). |
| Grille à dérivées de Evan Wallace | madebyevan.com/shaders/grid | sans date | `fwidth` donne une largeur de ligne constante à l'écran avec anticrénelage ; pas de niveaux ni de fondu moyen. |
| Grille de Blender | demande « Grid Fade » D6285 (2019) ; PR #148733 « infinite grid using line draw » (2025) (page refusée : 403, vue par résumé de recherche) | 2019 ; 2025 | Fondu par la distance à l'origine réglable ; niveaux choisis par `grid_res` ; l'ancien tracé divise par `fwidth` pour garder la largeur ; la réécriture de 2025 passe à des lignes géométriques avec fondu en plusieurs passes additives et motif pointillé à faible opacité, et annonce 40 µs au lieu de 300 µs pour la grille (matériel non connu : **non vérifié**). |
| Grille du moteur Godot | l'éditeur de Godot : source non atteint ; la grille de la communauté « Infinite Ground Grid » (xyz, CC0, godotshaders.com) | 10 oct. 2023 | `fwidth` pour la largeur constante ; fondu par la distance ; **pas** de fondu d'angle rasant ni de moyenne. Un greffon indique un fondu aux angles rasants pour couper les traînées (résumé de recherche : **non vérifié**). |
| Fondu quand l'empreinte dépasse une part de case | tutoriel SDL3 vu en résumé (`max(fwidth(x), fwidth(y))` et `smoothstep` quand le pixel couvre ~30 à 50 % d'une case) | non daté | Équivaut à notre `shows` ; confirme que notre règle `max` est courante. |

Rien de plus récent que l'« enveloppe » de Golus (2023) que j'aie trouvé comme technique de grille ;
la tendance 2025 chez Blender va vers moins de calcul par pixel (lignes géométriques), ce qui ne
nous concerne pas : notre grille est déjà par ligne.

Honnêteté : la technique de Golus est faite pour le matériel (dérivées par pixel, tracé de chaque
pixel). La nôtre connaît l'empreinte exacte sans différence finie, ce qui est un avantage : pas
d'erreur de dérivée aux discontinuités (Quilez signale que les dérivées matérielles cassent aux
discontinuités de profondeur ; source : iquilezles.org, « filtering » résumé).

## 5. Recommandation : ce que la grille doit faire

Principe : faire de chaque ligne un **filtre exact à noyau triangulaire** de largeur au moins égale
au pixel, avec intensité proportionnelle à la surface, et un fondu continu en **énergie conservée**
du premier espacement résolu jusqu'à la moyenne. Rien de cela ne coûte un calcul par pixel de plus
que le `coverage` actuel.

Étapes, dans l'ordre pour l'agent de l'éditeur (`space.rs`, `settings.rs`, `theme.rs`) :

0. **Reproduire avant de coder (essai, voir § 6).** Rendre la grille vue rasante à plusieurs
   hauteurs et angles ; mesurer l'énergie haute fréquence par bande de distance, et la variation
   d'un pixel quand la caméra avance d'une fraction de pixel. Ce résultat dit lesquelles des
   causes suspectes du § 2 comptent. Les étapes 1 à 4 se font dans cet ordre de gain attendu,
   chacune gardée seulement si l'essai s'améliore.
1. **Noyau triangulaire.** Remplacer `coverage` (boîte) par l'intégrale d'un noyau triangulaire de
   demi-largeur `softness` pixels : `coverage = 0` au-delà de `w/2 + softness`, rampe quadratique
   entre, `1` en dedans. Même nombre d'accès mémoire, deux multiplications de plus par pixel couvert
   (inférence ; à mesurer par un banc, les lignes ne couvrent que quelques pixels par rangée).
   Intensité réduite de `largeur voulue / largeur tracée` comme aujourd'hui.
2. **Fondu en énergie conservée.** Aujourd'hui l'opacité d'une taille tombe à zéro à 8 points.
   Ajouter, sous la limite `floor_fade_gone`, une opacité plancher égale à la couverture moyenne
   de la taille (`largeur / espacement × part d'encre`) tant qu'elle dépasse `floor_faintest`,
   et la poser comme teinte uniforme du sol, non comme lignes : une valeur par morceau, pas par
   pixel, déjà portée par `Look` (opacité) — la teinte moyenne est la même pour tout le morceau
   à ± l'interpolation existante. Intérêt : pas de saut d'énergie quand une taille disparaît ;
   effet nul tant que `floor_fade_gone` reste ≥ 3 pixels. Pari : à mesurer (la teinte moyenne
   peut se confondre avec le brouillard).
3. **Seuil sans marche.** Remplacer la coupure à `floor_faintest` par une soustraction continue
   `o' = max(0, (o − faintest) / (1 − faintest))`, pour qu'une ligne s'éteigne sans marche.
4. **Opacité continue le long de la rangée.** Si l'étape 0 montre des tirets sur les lignes
   proches de l'horizon, interpoler l'opacité linéairement entre les centres de groupes de 16
   colonnes (un ajout par pixel) plutôt que de la tenir constante ; sinon ne rien changer
   (code déjà plus léger).
5. **Fondu des angles rasants.** Multiplier `shows` par un facteur
   `smoothstep(max/min de l'empreinte)` pour les très grandes anisotropies, afin que les lignes
   écrasées d'une famille ne laissent pas de traînées ; seulement si l'étape 0 en montre.
6. **Vérifier la profondeur** (`floor_lift`) aux grandes hauteurs : si la marge devient inférieure
   à quelques ulp de profondeur, faire croître la levée avec la hauteur (une ligne de calcul à
   l'image, hors de la boucle pixel).

### Réglages qui changent (déclarés, avec défaut, visibles dans l'éditeur)

Ils suivent la forme des réglages existants (`editor.chart.floor_*`, catégorie « view », entrée
dans `tests/fixtures/declared-names.txt`, ligne `origin` dite) :

| Réglage | Défaut proposé | Plage | Rôle |
|---------|----------------|-------|------|
| `editor.chart.floor_line_softness` | 1,0 pixel (à fixer par l'essai) | 0,5 à 3 | demi-largeur du noyau triangulaire (étape 1) |
| `editor.chart.floor_average_floor` | oui | oui / non | étape 2 : garder la couverture moyenne sous `floor_fade_gone` |
| `editor.chart.floor_grazing_fade` | 0 (éteint) tant que l'étape 0 ne l'exige pas | 0 à 1 | étape 5 |
| `floor_faintest` (existant) | 0,03 | 0 à 1 | sens changé : soustraction continue (étape 3) |

Origine à écrire : « reasoning » + cette étude ; le défaut de `floor_line_softness` est
`to_measure` jusqu'à l'essai. Les valeurs `floor_fade_whole` (16) et `floor_fade_gone` (8) du
dépôt ne changent pas sans mesure.

### Pourquoi cela bat la référence du § 3, et sans coût de plus

- La référence du § 3, par défaut, s'appuie sur une texture filtrée par le matériel et un biais d'opacité
  (§ 3) ; nous filtrons par ligne avec l'empreinte exacte (aucune dérivée finie) : pas de flou
  anisotrope, pas de dépendance au multi-échantillon.
- Aucun pixel de plus n'est visité : les étapes 1, 2, 3, 5 modifient des nombres déjà lus ; seule
  l'étape 1 ajoute deux multiplications aux pixels déjà couverts par une ligne ; l'étape 4 un ajout.
  Coût **non mesuré** : un banc doit le chiffrer (§ 7) avant de fermer.

## 6. L'essai qui prouvera l'absence de bruit

Deux essais, sur la grille seule (pas d'entités), sur le processeur donc déterministes (inférence :
rendu sans hasard, reproductible bit à bit) :

1. **Spatial, contre une référence suréchantillonnée.** Rendre la grille à l'échelle ×4 en
   largeur et en hauteur (deux fois plus de lignes, la même scène), réduire par moyenne de 4×4 en
   pixels ; comparer à la grille normale par bande de distance (rangées proches, moyennes,
   proches de l'horizon). Mesures : l'erreur moyenne et l'**énergie haute fréquence** de la
   différence (la somme des carrés d'un filtre passe-haut de Laplace sur l'écart, par rangée
   de distance) ; seuil : fixé après la première mesure pour que la grille actuelle échoue au loin
   et que la version corrigée passe, puis **gardé**. La référence ne vaut que si le suréchantillonnage
   utilise le même noyau idéal (boîte exacte d'un pixel) : sinon l'écart mesure la différence de
   noyau et non le bruit.
2. **Temporel, un balayage sous-pixel.** Avancer la caméra de 1/8 de pixel, 32 fois ; pour une
   zone lointaine, calculer pour chaque pixel l'écart-type de sa valeur sur le balayage, et
   l'énergie moyenne de la zone. Deux conditions : (a) l'écart-type moyen sous un seuil (pas de
   fourmillement) ; (b) l'énergie moyenne de la zone varie de moins de quelques millièmes d'une
   position à l'autre (la grille ne « respire » pas quand une taille apparaît ou disparaît).

Les deux essais restent des essais du crate, jamais du livré (règle « essais jamais dans le livré »
du dépôt).

## 7. Bancs de préparation

- Un banc du coût de `coverage` : boîte actuelle contre noyau triangulaire, sur une vue plein écran
  de la machine de mesure (M2 Max), mesurée en plein écran sur l'écran du mainteneur, nombre
  d'images par seconde avec et sans la grille. Aucun chiffre n'est donné ici : il n'y a pas de
  mesure.
- Un banc de la part du temps de la grille dans une image, avant et après les étapes.

## 8. Ce qui n'est pas vérifié

- L'article de Golus : lu par son code en gist et un miroir partiel ; le texte complet n'a pas pu
  être rouvert (403) ; la date « octobre 2023 » vient d'un résumé et du fil Reddit.
- Blender : le code courant du fragment-shader et le contenu des pull requests (accès refusé, 403) ;
  seul un résumé de recherche a été lu.
- Godot : le code de la grille de l'éditeur lui-même n'a pas été atteint ; seule la grille de
  la communauté a été lue.
- La matière de grille de la référence du § 3 : fichiers binaires, non lus ; le fondu par dérivées à l'écran, s'il
  existe, n'est donc pas confirmé.
- La cause exacte du bruit dans notre grille : je n'ai pas vu d'image ; les causes du § 2 sont des
  inférences de lecture, à classer par l'essai de l'étape 0.
- L'écart de profondeur aux grandes hauteurs.
- Le coût des étapes 1 à 5 : aucune mesure.

## 9. Où cela se range

- Design concerné : `docs/design/editeur.md` § 3.10 (vue provisoire dessinée sur le processeur,
  remplacée plus tard par le moteur de rendu). Les étapes sont un amendement de ce paragraphe, à
  faire valider (aucune promesse retirée : elles ajoutent des réglages).
- La grille du moteur de rendu définitif (sur carte graphique) doit reprendre le principe :
  largeur bornée à un pixel avec intensité réduite d'autant, noyau triangulaire, fondu en énergie
  conservée par axe, selon Golus et Quilez ; la décision de ne plus passer par le processeur
  appartient au chantier de rendu.
