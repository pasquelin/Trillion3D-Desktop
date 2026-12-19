# interface en jeu — 3.9 à 3.21 Dessin, texte, localisation, panneaux du monde, table des chemins, entrées, focus, navigation, accessibilité, voix, sous-titres, brevets
Index : [039-interface-en-jeu-sommaire-et-validation.md](039-interface-en-jeu-sommaire-et-validation.md)

### 3.9 Le dessin : instances, tuiles, nuanceurs sans dérivée

**Des instances, jamais des sommets du processeur** (EX-6, Q-5, contre GUI-F2). Un composant peint en
écrivant des **enregistrements d'instance** (`Painter`, §4). Un enregistrement dit : le genre de
primitive, le rectangle, les quatre rayons, l'épaisseur du bord, la case de palette ou l'image, la
découpe, l'opacité, les drapeaux (« grisé », « sans calage »). Le nuanceur de sommets étend chaque
instance en un quadrilatère ; le nuanceur de pixels calcule la couverture.

**Les primitives** (EX-30) :

| Genre | Ce qu'il dessine | Coût par élément |
|---|---|---|
| `Box` | rectangle à quatre rayons, fond et bord, contour | une instance |
| `Frame` | les quatre bords seuls | une instance |
| `NineSlice` | image à neuf cases, répétition et miroir | une instance (les neuf cases calculées dans le nuanceur) |
| `Image` | une image d'un atlas d'images ou une texture liée | une instance |
| `Gradient` | dégradé linéaire ou radial, jusqu'à N arrêts (N lu du réglage `ui.draw.gradient_stops_max`) | une instance |
| `Line`, `Dashes` | segment lissé, pointillé | une instance par segment |
| `Curve` | courbe de Bézier cubique, découpée en segments quadratiques à l'écriture | une instance par segment |
| `Shadow` | ombre portée ou intérieure, en forme fermée (fonction d'erreur, code CC0, `038` § 3.5) | une instance (Q-18) |
| `Blur` | flou de l'arrière-plan : réduction puis agrandissement (`038` § 3.5) | une passe par zone floue, mise en cache tant que dessous rien ne change |
| `Glyph` | un glyphe, par atlas ou par courbes (§3.10) | une instance |
| `ViewImage` | l'image d'une vue 3D, comme une image | une instance |
| `Effect` | une forme (`Box`, `Image`, `Glyph` ou `NineSlice`) dont la couleur vient d'un **nuanceur fourni par le jeu** (§3.9 bis) | une instance ; un tirage par effet et par tuile, jamais par élément |
| `Custom` | dessin d'un module, hors des lots, déclaré avec sa passe | un tirage |

**Les tirages** se groupent par état de la carte (nuanceur, mélange, liaison), jamais par élément ni par
couche (contre GUI-F10). Avec la liaison unique de `010-carte-graphique`, une image ou une page d'atlas est un indice,
pas un état : deux images différentes vont dans le même tirage (contre CL-12).

**Les tuiles** (Q-1, EX-1). L'écran d'une racine est coupé en **grille fixe** de tuiles carrées
(`ui.tiles.size_px`, défaut à mesurer par `prep-ui-couche`). Chaque tuile a un bit sale. La peinture (g)
ne réécrit que les plages des tuiles sales ; la remise au dessin (i) n'envoie que ces plages. La
grille est fixe : **aucun ordre de cases à tenir, aucune case réordonnée**, aucune tuile par niveau
d'échelle (hors de US 8,922,575, US 10,114,865 et US 9,235,873, §3.20).

**Deux façons de garder une tuile propre** ; le banc `prep-ui-couche` choisit par plateforme
(T-UI-5) : (1) les instances restent sur la carte et se redessinent ; (2) la tuile est gardée en texture
et se recopie. Les deux sont écrites ; la seconde coûte de la mémoire et sert quand le remplissage
domine (beaucoup de flous). Le défaut, réglage `ui.tiles.keep`, vaut « à mesurer ».

**Le lissage des bords, sans dérivée** (contre US 10,628,995, §3.21). La couverture d'une forme se
calcule par sa distance signée. La largeur de la transition **n'est jamais** tirée des dérivées de la
distance entre pixels voisins : `fwidth`, `ddx`, `ddy`, `dpdx`, `dpdy` sont **interdits** sur toute valeur
issue d'une fonction de forme dans les nuanceurs d'interface. La largeur vient : pour une racine plane,
de l'échelle connue de la racine (un pixel de sortie) ; pour un panneau du monde ou en VR, du **jacobien
de la projection calculé au sommet** et passé en attribut, comme la dilatation de Slug (`038` § 4). Essai
de source `ui_shaders_take_no_shape_derivative` : il lit **tous** les nuanceurs de `t3dd_ui_draw`, ceux
des courbes de glyphes compris (`shaders/curves/**`), et refuse ces appels sur toute valeur.

**Taille et rayon dans l'instance** (contre US 10,719,912). Le rayon et le bord sont des champs de
l'instance fixés par la mise en page. Un panneau du monde se met en page **à sa taille cible** ; aucun
quadrilatère n'est mis à l'échelle en gardant l'épaisseur d'un trait.

**Le dessinateur de référence** (`t3dd_ui::paint::reference`, déplacé de `paint.rs`) exécute les mêmes
enregistrements sur le processeur, avec les mêmes formules (une écriture, deux exécutants, `009-editeur`
§ 3.11). Il sert les essais au pixel, les captures et l'hôte sans carte. Essai d'égalité
`gpu_and_reference_agree` : écart borné par `ui.draw.reference_tolerance` sur un jeu d'écrans.

### 3.9 bis Les effets écrits par le jeu (D6)

**Le besoin.** Un jeu veut une barre de vie qui ondule, un bouton qui brille, un fond qui se dissout.
Le genre `Effect` le permet sans ouvrir le dessin : le jeu écrit **la couleur**, le moteur garde **la
forme**, la découpe, la couverture et les tuiles.

**Ce que le jeu écrit.** Un module Slang qui réalise une interface fixe, `UiEffect` :
`float4 shade(UiEffectInput input)`. L'entrée donne la position dans l'élément (0 à 1), la taille en
pixels, la couleur de la case de palette, l'image ou la page d'atlas liée, l'heure de l'interface et
N paramètres réels de l'instance (N lu de `ui.draw.effect_params_max`). Le jeu ne voit ni la distance
de forme ni la couverture : notre nuanceur calcule la couverture (§3.9), appelle `shade`, puis multiplie.
L'effet est un **asset** de la sorte `ui_effect` ; un style le nomme comme un jeton (§3.7, partie 040).

**Compilé au chargement, jamais pendant l'image** (D6). L'effet passe par la chaîne des nuanceurs de
`013-shaders-et-pipelines` : le module du jeu est lié à notre nuanceur de forme par la spécialisation au
moment de l'édition des liens de Slang (« Link-time Specialization and Module Precompilation »,
<https://shader-slang.org/slang/user-guide/link-time-specialization.html>, lu le 2026-12-19). Un effet
donne **un** pipeline par genre de forme qu'il habille, inscrit à l'inventaire de la cuisson (`shader.inventory.get`).
Le jeu livré le trouve compilé dans son paquet ; en développement, la porte de chargement de `013`
le compile en fond. Tant qu'il n'est pas prêt, l'élément se dessine **avec sa couleur de palette**, sans
attente (repli visible dans `ui.stats.get`, champ `effects_pending`). Aucune permutation par style ni
par valeur : les valeurs passent par les paramètres de l'instance.

**Ce que l'effet ne peut pas faire.** La passe de vérification de `013` refuse dans un effet :
`fwidth`, `ddx`, `ddy` et leurs variantes explicites (code `ui.effect.derivative_refused`, §3.21 :
US 10,628,995) ; l'écriture en profondeur ; une lecture hors de l'image liée. L'échantillonnage d'une
image avec son niveau de détail implicite reste permis. L'essai `ui_shaders_take_no_shape_derivative`
lit aussi les effets du projet d'exemple.

**Le repos reste gratuit.** Un effet sans l'heure ne demande aucune image. Un effet qui lit l'heure
déclare `animated = true` dans son asset ; il prend alors un bail (§3.8, partie 040) tant que son élément
est visible, et salit seulement ses tuiles. `ui_access.reduce_motion` gèle l'heure des effets animés.

**Elle fait, nous faisons.** L'app de référence habille un élément d'une matière d'interface : chaque
matière casse le lot de tirages, et une matière jamais vue se compile à sa première apparition. Ici, un
tirage par effet et par tuile, et un inventaire connu à la cuisson : **aucun accroc** au premier
affichage. Banc : `prep-ui-shader-forme`, cas « 100 éléments, 10 effets » (tirages et ms de la carte).

### 3.10 Le texte : deux chemins, aucun accroc

**La pile** (DEC-192) : Fontique trouve les polices et leur repli, Parley met en lignes, HarfRust forme,
Skrifa lit les contours. Elle existe dans `t3dd_controls` et **se déplace** dans `t3dd_ui_text` (lot
`interface-texte-montee`). Dans le même lot, **Parley monte à 0.14.0 et Skrifa à 0.50.0 ensemble**
(DEC-358 ; Parley 0.14 dépend de Skrifa 0.50, HarfRust 0.16.1 et ICU4X 2.4, `038` § 2), avec un banc avant
et après (`prep-ui-ecritures`, `prep-ui-texte`).

**La formation est complète par défaut** (EX-35, Q-19, contre GUI-F53) ; la méthode est le réglage
`ui.text.shaping`, global et par texte (`TextBlock`). Aucun détecteur de plages écrit à
la main. Le cache de lignes existant (clé : style et octets) rend la formation rare. Un chemin rapide
« sans formation » n'entre que si `prep-ui-ecritures` prouve un gain **et** si un essai de parité passe
pour chaque écriture de la liste du banc.

**La formation est une tâche de fond** (EX-9, contre GUI-F9). Un texte sali part en tâche (bande
`Deferred`) ; la mise en page attend sa taille ; l'image part avec l'ancien texte. Un glyphe absent de
l'atlas s'écrit **d'abord en courbes exactes** : il paraît à l'image même, net, sans rastérisation sur
le chemin chaud ; l'atlas le reçoit en fond.

**Deux chemins de rendu** (DEC-191, T-UI-4) :

| Chemin | Quand | Comment |
|---|---|---|
| atlas calé sur la grille de pixels | texte courant, droit, en dessous de `ui.text.curves_from_px` | couverture tracée par `ab_glyph_rasterizer` (existant) au quart de pixel (existant), dans des **pages** d'atlas |
| courbes exactes (Slug) | grandes tailles, échelles fractionnaires, rotation, panneaux du monde, VR, et tout glyphe en attente d'atlas | courbes quadratiques et bandes, évaluées dans le nuanceur de pixels ; dilatation d'un demi-pixel au sommet (`038` § 3.3) |

La frontière `ui.text.curves_from_px` se fixe par `prep-ui-texte` (netteté à 12, 14, 16, 24, 48 px, à
100, 150 et 200 %, contre un rendu de référence ; ms de la carte pour 5 000 glyphes en 1080p et 4K).
Si les courbes seules suffisent partout, un seul chemin reste (T-UI-4).

**L'encodeur des courbes est écrit en Rust** (DEC-358) d'après l'algorithme publié (brevet US 10,373,352
versé au domaine public le 2026-03-17). Il lit les contours par Skrifa, les découpe en quadratiques,
range les bandes. Il tourne au chargement d'une police (ou à la cuisson, `018`), jamais pendant l'image.
`libharfbuzz-gpu` ne sert que d'**outil de test externe**, jamais lié (DEC-360 ; §10). Le crédit que le
README de Slug exige entre dans les mentions livrées du jeu (`023`).

**Le nuanceur des courbes ne prend aucune dérivée.** Le nuanceur de référence de Slug mesure l'échelle
d'un pixel dans l'espace du glyphe par `fwidth` sur les coordonnées de rendu (dépôt Slug, lu par `038`
§ 3.3). Le nôtre ne le fait pas : le nuanceur de sommets calcule cette échelle (le jacobien de la
transformation de l'espace du glyphe vers les pixels de sortie, projection comprise) et la passe en
attribut ; la dilatation d'un demi-pixel s'en sert déjà au sommet. L'essai
`ui_shaders_take_no_shape_derivative` couvre ce nuanceur. En perspective forte, l'échelle interpolée entre
sommets est une approximation : `prep-ui-texte` mesure l'écart contre un rendu de référence (cas
« perspective et VR ») ; au-delà de `ui.draw.reference_tolerance`, le glyphe se découpe en plus de
quadrilatères, jamais par une dérivée.

**L'atlas plein** (contre GUI-F9, CL-8). Les pages s'évincent une par une, la plus ancienne d'abord ;
les glyphes d'une page évincée repassent en courbes jusqu'à leur retour. **Aucune invalidation globale**,
aucun élément remesuré : la taille formée ne dépend pas de la page.

**La coupure des lignes** (EX-40, DEC-292 (8), contre GUI-F59) suit la **langue du contenu**, passée à
`icu_segmenter` 2.4 (`content_locale`, `038` § 3.3). Les écritures sans espaces se coupent par ses règles ;
la coupure à la grappe sert de repli pour un mot plus long que la ligne (réglage par texte). La
**justification aux deux bords** est offerte (`Alignment::Justify` de Parley) ; sa qualité se juge au banc
`prep-ui-ecritures`.

**Les polices du jeu** viennent du chargeur (`AssetHandle`) ; un jeu minimal de polices est livré, le
repli va aux polices du système (T-UI-3). La licence de chaque police est validée par le mainteneur :
`deny.toml` ne voit que les crates.

### 3.10 bis Le texte riche : styles mêlés, icônes et images dans la ligne, emoji en couleur

**Le besoin** (spec `024` § 13 : « texte riche à décorateurs »). Une ligne mêle des styles (« Infligez
**30** dégâts de *feu* »), porte une icône (la touche à presser, une pièce) ou une petite image, et des
emoji en couleur.

**Le balisage est lu à la cuisson, jamais pendant l'image.** Le texte d'une langue porte un petit
balisage à nous : `<s:nom>…</s>` pour un style nommé, `<icon:nom/>` pour une icône, `<img:asset/>` pour
une image. Le cuiseur des traductions (`018` § 3.48) le lit une fois et écrit dans `T3TX` : le texte nu,
la table des segments (début, fin, indice de style), la table des objets en ligne (indice, sorte,
identité, clé de texte de remplacement). Un balisage faux arrête la cuisson (`ui.text.markup_invalid`,
avec la langue, la clé et la colonne). Un texte de données (`TextBlock` sans clé) n'est jamais balisé :
un nom de joueur ne peut pas injecter une image.

**Les arguments ne cassent pas les segments.** Le lecteur des messages (§3.11) rend en une passe le texte
final et ses segments décalés par les arguments, dans une réserve gardée : aucune allocation par frappe
ni par changement de valeur (`rich_text_formats_without_allocation`).

**Les segments de style passent à Parley par `StyleRunBuilder`** : une table de styles partagée et des
segments indexés sans recouvrement (docs.rs `parley` 0.14.0, lu le 2026-12-19). La table de styles est
celle des jetons (§3.7, partie 040), résolue **au chargement** : un nom absent est l'erreur nommée
`ui.style.unknown_token`. Un segment peut changer : famille, graisse, italique, taille, case de palette,
soulignement, barré, interlettrage, décalage de ligne de base. La clé du cache de lignes contient
l'empreinte des segments : un segment changé reforme sa seule ligne.

**Les icônes et les images sont des boîtes en ligne** (`InlineBox` de Parley, même source). La largeur
et la hauteur viennent de la taille du texte (`ui.text.inline_em`, défaut 1,0 em) ; l'alignement suit
`ui.text.inline_align` (défaut `baseline`). La mise en lignes coupe autour d'elles comme autour d'un mot.
La peinture dessine une instance `Icon` ou `Image` (§3.9) au rectangle rendu par Parley. Une icône de
touche suit la carte d'entrées : `<icon:action.jump/>` montre la touche **actuelle** du joueur, et un
remappage salit seulement les textes qui la nomment (index inverse action → éléments).

**Le curseur, la copie et la voix.** Une boîte en ligne compte pour **une** grappe : le curseur la saute
d'un coup, la sélection la prend entière (`inline_object_is_one_grapheme`). La copie et le lecteur d'écran
rendent sa clé de texte de remplacement. Un objet sans clé de remplacement est refusé à la cuisson
(`ui.text.inline_without_name`), comme un composant muet (§3.18).

**Les emoji en couleur : par quel chemin ils sont dessinés.** Fontique choisit la police d'emoji (celle
du jeu, sinon celle du système). Skrifa lit les glyphes en couleur des deux familles de tables
OpenType (docs.rs `skrifa` 0.50, modules `color` et `bitmap`, lu le 2026-12-19) :

| Table de la police | Exemples | Chemin aux tailles courantes | Chemin aux grandes tailles, en perspective, en VR |
|---|---|---|---|
| couleur vectorielle, `COLR` version 0 et 1 avec sa palette `CPAL` | Segoe UI Emoji, Noto Color Emoji en `COLRv1` | le graphe de peinture (couches, aplats, dégradés linéaires, radiaux et coniques, transformations, compositions) est parcouru par notre peintre de couleur sur une tâche de fond, rastérisé par le dessinateur de référence (§3.9) dans une **page d'atlas en couleur**, à part des pages de couverture | chaque couche passe en courbes exactes (Slug, §3.10), avec son aplat ou son dégradé évalué dans le nuanceur des courbes ; une composition autre que « par-dessus » reste à l'atlas, rastérisé à la taille demandée |
| image, `CBDT` ou `sbix` (PNG dans la police) | Apple Color Emoji, Noto Color Emoji en `CBDT` | le PNG du jeu de tailles juste au-dessus de la taille demandée est décodé en fond (`png`, clé existante) dans une page d'atlas en couleur, avec ses niveaux de réduction | même atlas : une image n'a pas de contour ; au-delà de la plus grande taille de la police, l'image est agrandie, et le banc publie l'écart |

- **L'encre.** Un emoji garde ses couleurs. Seule une couche qui nomme « la couleur du texte » (indice
  de palette 0xFFFF de `COLR`) prend la case de palette du segment (`foreground_layer_takes_run_ink`).
- **La palette** `CPAL` suit `ui.text.color_palette` : `auto` prend la palette claire ou sombre selon le
  thème, ou un numéro.
- **Aucun accroc.** Un emoji absent de l'atlas paraît d'abord en courbes, comme tout glyphe (§3.10) ;
  une image `CBDT` ou `sbix` absente laisse sa place vide une image au plus, jamais d'attente
  (`color_glyph_never_rasterized_on_image_path`).
- **La page en couleur** a sa taille, `ui.text.color_atlas_page_px` (à mesurer par `prep-ui-texte`), et
  s'évince page par page, comme les pages de couverture.
- **Grande plage de luminance.** Un emoji se compose au blanc de papier, comme le reste (§3.12 bis).

**Elle fait, nous faisons.** L'app de référence lit son balisage et cherche ses décorateurs pendant
l'exécution, et rastérise les emoji dans son atlas. Ici, le balisage est lu à la cuisson, les styles sont
résolus au chargement, les emoji vectoriels restent nets à toute taille. Bancs : `prep-ui-ecritures`
(cas « texte riche » : 1 000 lignes à 5 segments et 2 icônes, µs de formation) et `prep-ui-texte` (emoji
`COLRv1` et `CBDT` à 16, 48 et 200 px, première apparition).

### 3.11 La localisation, le sens du texte, le miroir

**Les textes** d'un écran sont des clés (`ValueKind::TextKey`) ; la valeur vient du fichier de la langue
(`T3TX`, `018` § 3.48 : un fichier par langue et par conteneur, DEC-329). `t3dd_ui_text` lit **la forme des
messages** (pluriels, choix, arguments nommés), celle de Fluent (T-UI-10). MessageFormat 2 attend une
version sûre (§8, État de l'art).

**Changer de langue** salit seulement les éléments dont le texte est une clé, par l'index inverse clé →
éléments ; puis leur mise en page si la taille change (contre CL-9). Pseudo-localisation : la culture
d'essai de `018` (`cook.text.pseudo`) ; l'essai `every_screen_survives_pseudo_locale` ouvre chaque écran
du projet d'exemple dans cette culture et refuse un texte coupé ou un débordement non déclaré.

**Le sens du texte** (par contenu, par paragraphe, réordonné par ligne) est l'affaire de Parley. **Le
sens de la mise en page** est une autre valeur, portée par la racine et par chaque élément, jamais par
une variable globale (contre GUI-F41). Les règles parlent de **début** et de **fin**, jamais de gauche et
de droite : le miroir suit la langue de la racine **par défaut** (contre GUI-F39), avec dérogation par
élément. En miroir : rangées, alignements, marges, translations, remplissage des barres, ouverture des
menus s'inversent. Une icône déclare si elle se retourne ; les icônes de direction (flèches, « suivant »)
le déclarent par défaut (contre GUI-F40). La navigation au clavier garde le sens **physique** des flèches
(XAG 112 : parcours constant) ; le défilement aussi.

### 3.12 Les panneaux dans le monde

**Trois modes** (T-UI-11, EX-41) :

| Mode (`PanelMode`) | Ce qu'il fait | Quand |
|---|---|---|
| `Texture` | la racine `WorldPanel` peint dans une texture ; la scène l'échantillonne sur un quad ou un cylindre | par défaut ; matières de la scène (éclairage, brouillard) |
| `DirectCurves` | les instances du panneau sont dessinées **dans la scène**, texte en courbes exactes, avec le jacobien de projection au sommet | texte qui doit rester net de près (C-11) |
| `CompositorLayer` | quad ou cylindre de la couche du compositeur (OpenXR `XrCompositionLayerQuad`, extension cylindre) : un échantillonnage de moins (`038` § 3.9) | VR, quand le casque l'offre ; sinon repli `Texture`, dit |

**DEC-358 à la lettre.** Le quad est **composé à chaque image** où le panneau est vu (DEC-292 (2)). La
texture est **repeinte seulement si une tuile du panneau est sale** (EX-12). Dix panneaux immobiles
coûtent dix compositions et zéro peinture (contre GUI-F60). Un panneau hors de la vue n'est ni peint ni
composé ; il garde ses tuiles sales jusqu'à son retour.

**La taille** se met en page à la taille cible du panneau, en pixels de texture, fixée par
`ui.panel.pixels_per_meter` et la taille du quad. Un changement de taille réalloue la texture **par
paliers** (puissances de deux, hors du chemin chaud) et **ne touche jamais la collision** : la forme du
panneau est celle de son entité, posée par le jeu (contre GUI-F61).

**La cadence** : peinture au plus à `ui.panel.max_repaint_hz` (défaut 0 : la cadence de l'image ; un
panneau sale se repeint à l'image suivante). Un panneau animé se repeint aux images où ses pistes
jouent. Le temps donné à ses pistes est celui de l'interface, pas celui du monde : un monde en pause ne
fige pas un panneau qui anime son curseur.

**Le scintillement sous la reconstruction temporelle** (`032`) : le panneau en mode `Texture` est écrit
avant la reconstruction et donne ses vecteurs de mouvement comme toute surface ; en mode
`DirectCurves`, il est dessiné **après** la reconstruction, à la résolution de sortie. `prep-ui-monde`
mesure le scintillement des deux.

**L'accessibilité d'un panneau** : sa racine est un **sous-arbre greffé** d'AccessKit (0.23.0 et
suivantes, `038` § 3.7) ; un lecteur le parcourt comme une fenêtre (contre GUI-F45).

### 3.12 bis La composition, le blanc de papier, la grande plage

L'interface d'une racine `Window` ou `PlayerView` est composée **après la mise à l'échelle** de `032`,
**à la résolution de l'écran**, dans la passe finale de `024-ombres-ciel-et-image` (T-UI-5). Sur un écran
à grande plage (EX-31, T-LAT-12) : luminance de base de l'interface = **blanc de papier** lu au
démarrage et à chaque changement d'écran (Windows : `DISPLAYCONFIG_SDR_WHITE_LEVEL`, `038` § 6 ;
macOS : marge EDR de l'écran, lue par `011-presentation` ; Linux : lu si le compositeur le donne,
sinon le réglage). Réglages : `ui.hdr.paper_white_nits` (`auto` = lu), `ui.hdr.level`, `ui.hdr.decode`
(courbe sRGB ou puissance), `ui.hdr.blend_space` (linéaire ou encodé). Ce qui n'est pas lu est dit par
`ui.stats.get` (`paper_white_source`).

### 3.13 Table des chemins (DEC-142, DEC-148)

| Capacité demandée | Windows et Xbox (D3D12) | Linux et Android (Vulkan) | macOS, iOS et iPadOS (Metal) | PlayStation | Autres | Chemin de repli | État |
|---|---|---|---|---|---|---|---|
| instances et liaison unique | D3D12 par `t3dd_gpu` | Vulkan par `t3dd_gpu` | Metal par `t3dd_gpu` | kit de la console, par `t3dd_gpu` | export web : éléments de page (T-UI-12) | dessinateur de référence (processeur) | mesuré ici (Metal) ; ailleurs conçu sans être mesuré |
| tuiles gardées en texture (mode 2) | oui | oui | oui | oui | — | instances redessinées (mode 1) | conçu ; choix par `prep-ui-couche` |
| texte en courbes (Slug) | nuanceur Slang | nuanceur Slang | nuanceur Slang | nuanceur Slang | navigateur : texte du navigateur | atlas calé | mesuré ici ; ailleurs conçu sans être mesuré |
| blanc de papier lu | `DISPLAYCONFIG_SDR_WHITE_LEVEL` ; Xbox : sortie HDR de la console | lu si le compositeur le donne | marge EDR (`011-presentation`) | kit | — | `ui.hdr.paper_white_nits` | mesuré ici (EDR) ; ailleurs conçu sans être mesuré |
| couche du compositeur VR | OpenXR | OpenXR | visionOS : à lire, bloquée et visible | kit VR de la console : bloquée et visible | — | mode `Texture`, dit | conçu sans être mesuré |
| polices du système | DirectWrite par Fontique | Fontconfig par Fontique ; Android : polices du système par Fontique | Core Text par Fontique | aucune : polices livrées | — | police à points (`font.rs`, existante) | macOS mesuré ici ; Linux et Windows essayés en CI |
| coupure par langue | ICU4X, données livrées | idem | idem | idem | — | coupure aux espaces, dite | conçu ; mesuré ici |

Une fonction que le matériel ne porte pas est **bloquée et visible** (DEC-142) : `ui.stats.get` liste
chaque capacité et son état (`ok`, `fallback`, `blocked`) avec sa raison.

### 3.14 Les entrées : une seule table, un seul destinataire

**Une seule table de raccourcis** (DEC-352, DEC-356). La carte d'entrées de `t3dd_input` (`InputMap`,
`011-presentation` § 3.10) est la seule table. Elle sert trois clients, sans copie :

| Client | Ce qu'il déclare dans la carte | Situation qui ouvre ses lignes |
|---|---|---|
| le jeu | ses commandes `play = input` (sauter, viser…) | celles du jeu (`aiming`, `underwater`…) ; ses lignes se taisent sous `ui_focus` |
| l'interface (module `ui`) | huit commandes `play = input` : `ui.nav.up`, `ui.nav.down`, `ui.nav.left`, `ui.nav.right`, `ui.nav.accept`, `ui.nav.back`, `ui.nav.next_group`, `ui.nav.previous_group` ; lignes par défaut : flèches, Entrée, Échap, Tab ; croix, manche gauche, boutons de face sud et est, gâchettes hautes | `menu` (une racine de jeu a le focus) ou `ui_focus` (un élément qui prend les touches a le focus) |
| l'éditeur | ses commandes `editor.*`, aujourd'hui dans `KEYS` (`command.rs`) | `editor.view`, `editor.scene_panel`, `editor.content_panel`, posées par `Hand` (`hand.rs`) |

**Le remappage** est celui de la carte (`input.row.*`, `input.shape.set`) : une personne remappe la
navigation des menus comme une action de jeu (XAG 107, Grounded cité par `038` § 3.13). Les lignes du
joueur sont des réglages `writer = player` (DEC-343).

**Ce que la carte doit savoir de plus** (demandes à `011-presentation`, partie 042, § 13.3) :
(a) un **masque de modificateurs** par ligne (Commande, Contrôle, Option, Majuscule), pour les
raccourcis de l'éditeur ; (b) une **situation datée** : posée par l'entrée qui l'a causée, appliquée par
la frontière aux enregistrements **postérieurs** à cette date. Sans (b), une touche qui suit un clic dans
un champ dans la même image irait encore au jeu.

**Un seul destinataire par entrée** (EX-17). En (a) de l'étape (§5), l'interface lit chaque
enregistrement, dans l'ordre d'arrivée, et applique chaque réponse avant le suivant (DEC-279) :

1. une capture en cours (un glisser) prend tout jusqu'au relâchement ; Échap l'annule ;
2. sinon, un pointeur va à la pile d'éléments sous lui (grille de choix tenue par la mise en page),
   du plus profond au plus haut, jusqu'à une intention ;
3. une touche va à l'élément qui a le focus du joueur, puis à ses parents ;
4. ce que personne ne prend reste à la carte : il devient une commande de jeu à la frontière, si une
   ligne sert. **Rien n'est jeté en silence** : une entrée que ni l'interface ni la carte ne prend se
   compte (`ui.stats.unrouted`).

**Trois modes par racine de joueur** (EX-19) : `game` (l'interface ne prend que les commandes
`ui.nav.*` sous `menu`), `ui` (le jeu ne reçoit rien ; `menu` est posée), `mixed` (l'interface d'abord, le
reste au jeu). `ui.input.mode` se change par commande ; la situation suit, datée.

**Le curseur et la capture** sont par **fenêtre** : le système n'a qu'un curseur. Quatre règles de
verrou (`never`, `while_captured`, `always`, `fullscreen_only`) et cinq règles de capture (`none`,
`permanent`, `permanent_with_first_click`, `while_pressed`, `while_secondary_pressed`) sont des réglages
de racine ; la dernière racine qui demande l'emporte, et `ui.cursor.get` dit laquelle. Le verrou passe
par `window.set` (`CursorGrabMode::Locked` de winit pour le relatif, `Confined` pour l'enfermement,
`038` § 6). **Le verrou tombe** sur l'événement « fenêtre sans focus » et revient avec le focus, sans
tâche de fond (EX-39, contre GUI-F58). À la perte d'activation, les captures sont relâchées, les couches
`Overlay` se ferment, les touches tenues sont oubliées par `t3dd_input` (`011-presentation`, décision
008-2).

**La souris d'une vue 3D** (EX-33) : deux curseurs, celui du système (forme par `CursorIcon`, `window.set`)
et un curseur logiciel, une instance d'une racine `Overlay` au-dessus de tout. Pendant un geste de
caméra, aucun des deux, mode relatif. Les mouvements gardent leur date (`EventTime`, `ring.rs`) **et**
leur somme par image (`board.rs`) : un geste rapide garde sa trajectoire (Q-20 : dans l'éditeur aussi).
La position est rendue au relâchement.

**La molette** (EX-34, DEC-291) porte sa valeur : `LineDelta` multipliée par
`window.scroll.pixels_per_line` (réglage existant de `011-presentation`), `PixelDelta` telle quelle.

**Les formes du curseur** (EX-36) : les quinze noms de `CursorIcon` (`011-presentation`, décision 022),
plus une forme d'image demandée à `011-presentation` (winit 0.30 offre un curseur personnalisé, non
vérifié ce jour). **La taille** du curseur logiciel se lit du système par densité (Windows :
`GetSystemMetricsForDpi`, `038` § 6 ; macOS, Linux : non vérifié, demande à `011-presentation`) ; aucun
16 × 16 (EX-43).

**La latence** (EX-18) : l'interface lit les anneaux au début de son étape, juste après la lecture
tardive ; une touche arrivée avant ce point agit dans l'image même. `bench/ui-latence` publie l'écart
entre la date d'une touche injectée et la première image qui la montre.

### 3.15 Le focus et la navigation, sans carte précalculée

**Le focus est par joueur local** (EX-13) : le composant `HasFocus { player }` d'un élément du monde
d'interface. Aucune base de focus à part du monde (hors de US 12,754,648, §3.21).

**Les portées.** Une racine et un dialogue sont des portées : dans un dialogue, le focus va au premier
contrôle et ne sort pas (XAG 113). Une portée ne transmet **aucune règle** à ses descendants : chaque
portée déclare les siennes (hors de US 10,983,695).

**L'ordre de Tab** suit la règle de `t3dd_controls::widgets::tab_walk` (`tab_way`), écrite une fois :
ordre du document dans la portée, Majuscule pour revenir.

**Les directions** (flèches, croix, manche ; DEC-358) :

1. **un lien déclaré** sur l'élément dans cette direction, s'il existe : une surcharge rare de l'auteur
   (`Interaction.nav_links`) ;
2. sinon, **un score calculé à l'entrée**, jamais à l'avance : parmi les éléments focalisables, visibles
   et non coupés de la portée, ceux dont le centre est du côté de la direction ; score = distance entre
   les **centres** + `ui.nav.angle_weight` × |angle entre la direction et le segment des centres| ; le
   plus petit gagne ; une égalité se tranche par l'ordre du document. Aucun point de bord, aucun test
   d'alignement (hors de US 8,281,258). La recherche lit la grille de choix de la mise en page, déjà
   tenue.

Aucune table « élément → cible par direction » n'est gardée ; aucun drapeau de défilement n'est
précalculé (hors de US 10,592,070, DEC-358).

**Le défilement suit le focus** : si la cible est hors de la vue d'un conteneur qui défile, le conteneur
défile **au moment du déplacement** jusqu'à la montrer. Le focus ne va **jamais** sur une poignée de
défilement (hors de US 10,983,695).

**Le test par propriétés** (`prep-ui-navigation`) : sur 10 000 dispositions tirées au hasard, (a) tout
élément focalisable visible est atteint depuis tout autre, (b) aucun saut ne va hors de l'écran ni sur un
élément invisible, (c) dans une grille régulière, haut puis bas revient au départ. Gain : les bogues
corrigés par Unreal en 5.8 (`038` § 3.6) ne peuvent pas naître.

**La marque de focus** (DEC-292 (1), XAG 113) : une pièce de `t3dd_controls` écrite une fois
(`widgets/focus_mark.rs`, neuve), faite de plusieurs signes (contour, fond contrasté ; jamais la couleur
seule, `038` § 3.13), montrée seulement quand le focus vient du clavier ou de la manette. La ligne de
`widgets.rs` qui dit « pas d'anneau de focus » se met à jour dans le même lot.

**Fermer un menu** (Q-14, EX-17, contre GUI-F16, GUI-F19). Une racine `Overlay` garde l'élément qui l'a
ouverte. Échap (ou `ui.nav.back`) ferme la couche du dessus **et** rend le focus à cet élément **dans le
même traitement**. La touche suivante trouve donc un destinataire. Sans élément (il a disparu), le focus
va à la racine propriétaire ; la racine sans focus laisse la touche à la carte (le jeu). Essai
`key_after_menu_close_reaches_previous_owner`.

### 3.16 Le pointeur du monde

**Le pointeur de visée** (EX-41, EX-42) est un composant d'entité (`AimPointer`) avec une source :

| Source | Rayon |
|---|---|
| `World` | depuis l'entité, sur `ui.aim.range_m` |
| `Mouse` | le rayon du pointeur à l'écran |
| `ScreenCenter` | le centre de la vue (viseur) |
| `Given` | un rayon donné par le code (manette VR) |

Il retient le premier panneau **visible** touché ; un autre objet qui bloque le rayon arrête la
recherche (requête de rayons de la physique si le module est pris, sinon les seuls plans des panneaux).
Il change le point touché en point de la racine du panneau, puis le route comme un pointeur. Chaque
pointeur a son **utilisateur virtuel** : son focus, ses appuis, ses touches. Après chaque image, il dit
le panneau et l'élément survolés, le point touché, et trois drapeaux : interactif, focalisable, répond
au clic (pour que le jeu change son viseur). Le pointeur tourne même quand le monde est en pause.

**Le double-clic** est généré quand deux appuis tombent dans le délai et la distance du système
(Windows : `GetDoubleClickTime`, `038` § 6 ; macOS et Linux : demandés à `011-presentation`, non
vérifié) ; repli : `ui.pointer.double_click_ms`.

### 3.17 Les champs, les listes, les tableaux, le presse-papiers

Ce sont des **extensions** de composants existants de `t3dd_controls`, sans composant neuf.

**Le champ de texte** (`widgets/edit.rs`, EX-20, contre GUI-F20 à F24) :

- **annulation propre au champ, par opérations** (insertion, retrait, avec curseur et sélection), dans
  un anneau réservé à la création du champ : `ui.edit.undo_levels` (défaut 99, le minimum de la spec) et
  `ui.edit.undo_bytes` ; aucune photo du texte entier ; vidée à la validation ;
- Échap en cascade (recherche, sélection, valeur d'origine si le champ le demande, puis le parent) ;
  validation avec sa cause (Entrée, navigation, clic, effacement du focus) ;
- **composition** (méthode de saisie) sur Windows, macOS et Linux par les événements de méthode de
  saisie que `011-presentation` reçoit de winit ; le champ donne le rectangle du curseur pour placer la
  fenêtre des candidats (demande à `011-presentation` si le rectangle n'est pas encore une commande) ;
  composition annulée à la perte du focus ; annuler pendant une composition est refusé ; **Android et
  iOS** : le clavier virtuel du système compose lui-même ; le champ reçoit le texte validé et, si winit
  livre les événements de composition sur ces cibles (non vérifié ce jour), le texte provisoire souligné ;
  sinon la composition dans le champ y est bloquée et visible (`ui.status`), le texte validé arrivant
  quand même ; consoles : le clavier du système, même règle ;
- **coller plusieurs lignes dans un champ d'une ligne** : les retours deviennent des espaces, et
  l'intention `Intent::PasteTrimmed(usize)` le dit, la bulle aussi (contre GUI-F23) ; c'est une variante
  ajoutée à l'enum existant `Intent`, nourrie par la variante `Edited::Trimmed(usize)` ajoutée à `Edited`
  (partie 040, §3.5) ;
- un texte venu d'une veille **n'écrase jamais** une saisie en cours : il attend la validation ;
- un champ au repos ne tique pas ; le curseur clignote par une piste (§3.8), et seulement focalisé ;
- le clavier virtuel (consoles, mobiles) est demandé à la plateforme à la prise du focus ; le texte
  revient par événement, jamais par sondage (contre GUI-F24) ; là où la plateforme ne l'offre pas, il
  est bloqué et visible.

**Les listes et les arbres** (`widgets/scroll.rs`, `tree.rs`, EX-22, contre GUI-F28 à F33) :

- seules les lignes visibles existent, **réutilisées** (`Rows`, existant) ;
- la sélection est un ensemble d'**intervalles triés** : une plage ou « tout » est un intervalle ; la
  recherche est en O(log n) ; le défilement ne lit pas la sélection ;
- le propriétaire reçoit **tous** les intervalles changés, dans l'ordre, et la dernière entrée active ;
- un arbre s'aplatit **par branche** : ouvrir ou fermer un nœud insère ou retire sa seule branche ;
- quatre modes de sélection et les gestes de la spec (§ 17.4) ;
- la position de défilement est en pixels, ancrée sur la première ligne visible : une grande ligne qui
  entre ne fait pas sauter la barre (contre GUI-F31).

**Le tableau à colonnes** (`widgets/table.rs`, EX-44) : tri secondaire (Majuscule et clic), quatre modes
de largeur (remplir, fixe, manuelle, remplir depuis une largeur), menu des colonnes (afficher, cacher,
une colonne obligatoire), largeurs et ordre gardés dans les réglages de la personne.

**Le presse-papiers** (EX-21) : `SystemClipboard` existant (`arboard` par `011-presentation`). Une
lecture ou une écriture ratée rend une erreur nommée, jamais un arrêt (contre GUI-F26). « Coller
possible ? » demande les formats présents quand le système les donne, sans lire le contenu (contre
GUI-F27) ; sinon il répond « peut-être » et lit seulement au collage.

### 3.18 L'accessibilité

**AccessKit** sur toutes les plateformes qui ont un lecteur d'écran (T-UI-7, EX-25, contre GUI-F42) :
Windows (UI Automation), macOS, Linux (AT-SPI), Android, iOS (`038` § 1 : `accesskit_winit` 0.34.3,
Android 0.10.0, iOS 0.3.0). Consoles : §3.19.

**Coût nul sans client.** L'arbre n'existe pas tant qu'aucun client ne le demande. À la première demande
de l'adaptateur, `t3dd_ui_access` pousse l'arbre complet **une fois**, puis seulement des mises à jour
par morceaux : les nœuds neufs ou changés, issus de l'aspect « sens » sali (`038` § 3.7 ; contre GUI-F47).
Un défilement pousse les lignes qui entrent et sortent, pas la liste. Le coût dépend des lignes
visibles. `prep-ui-a11y` reproduit le cas d'egui (20 000 lignes, client attaché) et publie le nôtre.

**Chaque nœud** dit son rôle, son nom (la clé résolue dans la langue), son état, sa valeur et son
**rang** (« Gamma, curseur, 38 %, 6 sur 9 », XAG 106 ; le rang peut se couper,
`ui_access.announce_rank`). Le nom vient du composant (§3.5) : un composant muet ne se construit pas
(contre GUI-F44). Les lignes de liste prennent le vrai focus : focus du lecteur et focus du clavier
coïncident (contre GUI-F46).

**Les réponses** au lecteur viennent de l'adaptateur, sans attendre l'image ; une action devient une
commande `ui.*` jouée à l'image suivante (§5 ; contre GUI-F43).

**Plusieurs joueurs** : seul le joueur désigné par `ui_access.player` est annoncé.

**Les réglages de la plateforme** (haut contraste, réduction des mouvements, réduction de la
transparence, lecteur actif, narration demandée) viennent des faits `platform.a11y.*` (`163-reglages`
§ 3.19) et donnent les **défauts** des réglages `ui_access.*` du joueur (`writer = player`, DEC-343).

**Les contrôles automatiques** (`ui_access.check`, lancés sur chaque écran du projet d'exemple en CI) :
taille de texte au moins `ui_access.check.min_text_px_desktop` sur PC et
`ui_access.check.min_text_px_console` sur console (défauts 18 et 26 px à 1080p, XAG 101, `038` § 3.8) ;
contraste au moins `ui_access.check.min_text_contrast` (défaut 4,5 : 1, WCAG 2.2, critère 1.4.3) ; aucun
composant muet ; focus visible ; tout élément atteignable (§3.15) ; sous-titres conformes à
`ui.captions.size_px_1080`, `ui.captions.max_chars` et `ui.captions.max_lines` (§3.20). Les seuils sont des
réglages du projet (partie 042) : un projet peut les monter, jamais les baisser sous les normes sans le
dire au rapport du contrôle. Un échec est un problème nommé, listé dans le panneau Problèmes de l'éditeur.

**Le premier écran** : le projet peut déclarer un écran d'accessibilité (`ui_access.first_screen`) ;
il s'ouvre au premier lancement (XAG 112). Le contrôle avertit si le projet n'en a pas.

### 3.19 La voix (`Speech`)

**Un trait, des voix de plateforme** (DEC-358). `Speech` dit : parler un texte (priorité, interrompre ou
non), arrêter, lister les voix, régler débit et volume. Il vit dans `t3dd_ui_access`.

| Plateforme | Voix | Comment | `unsafe` |
|---|---|---|:---:|
| Windows | WinRT `Windows.Media.SpeechSynthesis.SpeechSynthesizer` | crate `windows` : méthodes sûres (`SynthesizeTextToStreamAsync`, microsoft.github.io/windows-docs-rs, lu le 2026-12-18) ; le flux WAV est décodé en PCM puis joué sur le bus `narration` (ci-dessous) | non |
| Xbox | GDK `XSpeechSynthesizer` (Windows, Xbox One, Xbox Series ; `XSpeechSynthesizerCreateStreamFromText` rend un flux WAV, hors des fils sensibles au temps ; learn.microsoft.com, page du 2026-12-02) | crate-frontière `t3dd_speech_bridge` ; flux WAV décodé en PCM puis joué sur le bus `narration` | oui (frontière) |
| macOS, iOS, iPadOS | `AVSpeechSynthesizer` | `objc2-avf-audio` (méthodes `unsafe`), dans `t3dd_speech_bridge`, **sur le fil principal** (ci-dessous) ; le système joue la voix | oui (frontière) |
| Linux | speech-dispatcher | protocole texte SSIP sur la socket Unix `$XDG_RUNTIME_DIR/speech-dispatcher/speechd.sock` (dépôt brailcom/speechd, `doc/ssip.texi`) ; écrit en Rust sûr, sans lier `libspeechd` ; le démon joue la voix | non |
| Android | `TextToSpeech` du système | JNI, dans `t3dd_speech_bridge` ; le système joue la voix | oui (frontière) |
| PlayStation | aucune API publique lue (`038` § 3.7) | **bloquée et visible** : `ui_access.status` le dit | — |
| export web | Web Speech API | par l'export (P8) | — |

**Le flux de Windows et de Xbox, du WAV au haut-parleur.** `020-audio` a accordé la demande (sa partie
011, « Demandes reçues ») : `AudioPlay::open_stream(bus, rate, channels)` rend un `PcmStreamWriter` sur le
bus `narration` du mixage par défaut, qui ne suit pas le temps du jeu et baisse les autres bus. Le flux
de la voix est un conteneur WAV (`audio/wav`). Une tâche de fond, jamais l'étape de l'image, lit son
en-tête (format, taux, canaux, taille des échantillons) et ses trames PCM par le **lecteur WAV de
l'import de `020`** (sa partie 015, étape « Import » : PCM entier ou flottant), puis pousse les trames
dans le `PcmStreamWriter` au taux lu ; l'audio rééchantillonne au taux du périphérique. Un en-tête
illisible est une erreur nommée (`ui_access.speech_bad_stream`), jamais un arrêt. Demande à `020` : que ce
lecteur soit une fonction de `t3dd_audio` appelable en jeu, pas seulement à la cuisson (partie 042,
§13.3).

**`AVSpeechSynthesizer` n'est ni `Send` ni `Sync`.** Le pont le crée et le garde **sur le fil
principal**, preuve de fil à l'appui (`MainThreadMarker` d'`objc2`). L'objet `Speech` que
`t3dd_ui_access` tient est `Send + Sync` : il ne porte qu'une file bornée de demandes (parler, arrêter,
lister) et un jeton. Chaque demande est postée à la file principale du système (`dispatch2`, déjà
employé par `t3dd_metal_bridge`) ; le bloc posté lit la file et appelle le synthétiseur. Aucun appel ne
part d'un autre fil, et aucun fil n'attend la réponse : la liste des voix revient par la même file, lue
à l'image suivante. Android suit la même règle pour son fil d'interface (`TextToSpeech` appelé depuis le
fil que JNI lui attache).

**La narration** lit le focus qui change (nom, rôle, état, rang), les invites avec **le nom de la touche
réellement liée** dans la carte (« Appuie sur A pour démarrer », XAG 106, Forza Horizon 4 cité par `038`
§ 3.13), et le texte d'un écran sur demande. Elle se tait quand un lecteur d'écran du système est actif,
sauf si la personne la force (`ui_access.narration`). Sur console, la narration **est** le lecteur intégré
(T-UI-8) : elle lit l'arbre accessible par `Speech`. Le réglage de plateforme « lire pour moi » (Xbox,
XAG 106) donne son défaut ; non lu, la narration est active sur Xbox.

### 3.20 Les sous-titres et les légendes de sons

**Une file et un composant.** La file des sous-titres (`CaptionQueue`) vit dans `t3dd_ui` ; la ligne
affichée est un composant neuf de `t3dd_controls` (`widgets/caption.rs`, `CaptionLine`) : aucune forme
n'existe pour lui. Avec la marque de focus (§3.15), ce sont les deux seuls composants que ce design ajoute.

**La source**, accordée par `020-audio` (sa partie 011, « Demandes reçues » ; partie 015) : un événement
sonore dont la définition porte `line { text_key, speaker_key, channel }` émet `audio.line_started` et
`audio.line_ended`, avec le `SoundHandle`, la clé du texte, la clé du locuteur, l'entité émettrice, le
canal (« radio »), la durée exacte en trames et l'échantillon de départ. `audio.line_started` part au
cycle qui date la voix, donc avant le premier échantillon audible. Une légende de son non parlé vient du
champ `caption_key` de `SoundEventDef`, portée par l'événement `audio.caption`. L'interface s'abonne à ces
trois événements (§3.4) ; elle ne lit jamais l'audio par sondage.

**Les défauts** (DEC-358, XAG 104, Game Accessibility Guidelines par `038` § 3.8) : **actifs**, avant le
premier son ; texte d'au moins 46 px à 1080p ; fond semi-opaque ; **nom du locuteur** à chaque
changement ; au plus 40 caractères par ligne et 2 lignes (`ui.captions.max_chars`,
`ui.captions.max_lines`) ; flèche `<` ou `>` quand l'émetteur est hors de la vue, calculée par sa
position dans la vue ; « (radio) » pour ce canal ; la couleur ne porte jamais seule le sens ; légendes de
sons activables **à part**. Tous sont des réglages `writer = player`.

### 3.21 Brevets : une voie hors revendication par brevet

Lecture de `038` § 4 (Google Patents et USPTO, 2026-12-18 ; aucune étude d'antériorité ; état « actif »
sans analyse juridique). DEC-332 : on n'emploie jamais la technique brevetée ; on prend une autre voie.

| Brevet | Titulaire ; état | Élément clé de la revendication 1 | Notre voie, et où |
|---|---|---|---|
| US 10,592,070 B2 | Microsoft ; actif jusqu'au 2038-05-05 | carte de focus précalculée (une cible par direction) et drapeau de défilement précalculé | liens rares déclarés, score calculé à l'entrée, défilement décidé au déplacement (§3.15) |
| US 10,983,695 B2 | Sony / Kinoma ; actif jusqu'au 2033-03-19 | sans frère dans la direction, focus à la poignée de défilement du parent ; règles héritées par les descendants | jamais de focus sur une poignée ; aucune règle héritée (§3.15) |
| US 8,281,258 B1 | Amazon ; actif jusqu'au 2031-01-22 | point de bord, test d'alignement orthogonal, distance depuis ce point | score centre à centre, sans point de bord ni alignement (§3.15) |
| US 12,754,648 B1 | FuboTV ; actif (délivré 2026-10-06) | base de focus interne indépendante du document, synchronisée | le focus est un composant du monde d'interface ; aucune base à part (§3.15) |
| US 10,628,995 B2 | Microsoft ; actif jusqu'au 2037-06-15 | dérivées partielles de la fonction de forme entre pixels voisins pour le bord | aucune dérivée de la forme ; largeur par l'échelle connue ou le jacobien au sommet ; essai de source (§3.9) |
| US 10,719,912 B2 | Microsoft ; actif jusqu'au 2037-09-22 | primitive 3D mise à l'échelle en gardant l'épaisseur d'un trait | rayon et taille dans l'instance ; panneau mis en page à sa taille (§3.9, §3.12) |
| US 8,922,575 B2 ; US 10,114,865 B2 | Microsoft ; actifs (2033, 2032) | cache de tuiles dont l'ordre suit l'ordre visuel, réordonné | grille fixe, bit sale, aucun ordre (§3.9) |
| US 9,235,873 B2 | Adobe ; actif jusqu'au 2034-03-19 | cache de tuiles par niveau d'échelle | aucun niveau d'échelle en cache (§3.9) |
| US 10,373,352 | Lengyel ; domaine public depuis le 2026-03-17 | courbes de glyphes dans le nuanceur | employé ; crédit livré (§3.10) |
| US 7,564,459 B2 | Microsoft ; expiré le 2026-03-25 | courbes cubiques par projection (Loop-Blinn) | non employé (Slug : quadratiques) |

Ces voies sont tranchées par DEC-332 : la spec écarte elle-même chaque revendication, et aucun lot
n'attend l'avis d'un juriste. Un essai garde chaque voie : `ui_shaders_take_no_shape_derivative` (aucune
dérivée), `prep-ui-navigation` (aucune table de cibles gardée entre deux entrées), revue des tuiles
(aucun ordre, aucun niveau d'échelle).
