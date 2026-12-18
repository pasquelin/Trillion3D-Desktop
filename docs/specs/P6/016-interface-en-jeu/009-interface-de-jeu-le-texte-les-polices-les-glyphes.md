# interface-de-jeu — 3.8 Le texte, les polices, les glyphes, les icônes, les messages … 3.14 L'interface dans le monde et le multijoueur : les points d'accroche (P6b) (partie 2/2)
Index : [interface-de-jeu.md](001-interface-de-jeu-sommaire-et-validation.md)

### 3.8 Le texte, les polices, les glyphes, les icônes, les messages

**La pile** (T-UI-3, DEC-192) : Parley pour la mise en lignes, le bidirectionnel, la sélection et
l'édition ; Fontique pour les polices du système et le repli écriture par écriture ; HarfRust pour
la mise en forme (ligatures, arabe lié, signes de la dévanagari) ; Skrifa pour les contours, calés
sur la grille ; ICU4X pour la segmentation, le bidirectionnel et les pluriels. Tout cela vit dans
`t3dd_ui_text`, derrière nos types (`TextService`, `ShapeKey`, `ShapedText`, `GlyphKey`) : le reste du
moteur ne nomme aucun type de Parley (DEC-102, réversible).

**Les polices.** Chargées hors de l'image, à la préparation du module et à la demande d'un repli :
la lecture d'un fichier de police est une tâche de fond (D13). Deux sources : les polices du
**système** (Fontique les énumère par CoreText, DirectWrite, fontconfig, le dossier du système
d'Android ; l'éditeur ne livre aucune police, comme l'éditeur web, charte §2.6) et un **jeu minimal
livré** avec un jeu, pour les plateformes où le repli du système manque ou trompe (consoles,
Android ; étude §2.3) : son choix et ses licences sont la question 9. Une écriture qui n'a pas
encore sa police chargée se forme avec ce qui est là, puis se reforme quand la police arrive
(`ui.text_late`, compté) : jamais d'attente.

**Formé une fois, gardé par contenu** (EX-9, contre `GUI-F13`). La clé de forme (`ShapeKey`) est
l'empreinte du texte (comparé ensuite en entier, sans allocation, comme l'aperçu le fait déjà), du
style résolu (police, taille en pixels physiques, graisse, axes de variation, chasse, chiffres
tabulaires, casse), de la langue, et, pour un texte qui revient à la ligne, de la largeur offerte
arrondie au pixel. Un texte sur une ligne se forme **sans** largeur : sa coupe avec points de
suspension se fait à la peinture, entre deux grappes de caractères (au début pour un chemin, charte
§2.6). Le cache est borné en octets (`ui.text.cache_bytes`) ; une entrée tenue par un élément vivant
(un compte par entrée, tenu à la création et à la destruction des éléments, sans `Rc`) n'est jamais
rendue ; les autres partent par ancienneté.

**Le formage sur tâches de fond.** À chaque étape, un petit budget de formage immédiat
(`ui.text.sync_budget_us`) sert les textes neufs et courts, pour qu'un libellé qui apparaît soit lisible
à la même image ; le reste part en tâches de la bande `Deferred` (`ordonnanceur.md`), dont l'étape
suivante prend les résultats. Un changement de langue ou d'échelle de texte reforme **en étalant**
sur plusieurs images (étude §2.12, niveau 5) : l'ancien texte reste affiché jusque-là (contre CL-9).

**Les glyphes : deux chemins** (T-UI-4, DEC-191).

| Chemin | Quand | Comment |
|--------|-------|---------|
| **atlas calé sur la grille** | un texte droit (ni tourné, ni en perspective, ni zoomé en continu) dont la taille en pixels physiques est au plus `ui.text.atlas_max_px` | contours de Skrifa calés sur la grille de pixels (léger : hauteurs et fûts verticaux sur la grille, chasse inchangée, le réglage que l'aperçu emploie déjà), tracés en couverture sur 8 bits **sur une tâche de fond**, à `ui.text.subpixel_steps` positions horizontales par pixel ; niveaux de gris par défaut, sous-pixels LCD en option (`ui.text.lcd`, brevets ClearType échus, étude §2.4) ; emoji en couleur dans une page RVBA |
| **courbes exactes** (méthode Slug : brevet US 10,373,352 versé au domaine public le 2026-03-17, shaders de référence publiés sous licence MIT ; nos shaders écrits d'après l'algorithme) | grandes tailles, texte tourné, en perspective, zoomé (surface libre, §3.15.2), panneaux du monde (P6b), animation d'échelle ; **et tout glyphe pas encore dans l'atlas** | contours en courbes du second degré (une cubique se coupe en quadratiques à la tolérance `ui.curves.cubic_tolerance_units`), rangés en **bandes** horizontales et verticales (au plus `ui.curves.max_bands`) dans un tampon de la carte ; le shader de fragments compte la couverture exacte par les courbes de sa bande ; **dilatation dynamique** d'un demi-pixel dans le shader de sommets (petites tailles, perspective) ; emoji en couleur par couches empilées (étude §2.4) |

La frontière entre les deux chemins (`ui.text.atlas_max_px`) et le gain réel de l'atlas sur les
courbes aux petites tailles se tranchent par `prep-ui-texte` (§13.2) ; si les courbes seules suffisent,
un seul chemin reste et l'atlas sort (DEC-191).

**L'atlas en pages, jamais vidé d'un coup** (contre `GUI-F9`, CL-8). L'atlas est un tableau de pages
(`ui.atlas.page_px`, règle lue sur la carte : la plus grande taille de texture admise, bornée ;
`ui.atlas.pages_max`) ; un glyphe y prend une place par un rangement en étagères. Chaque page note la
dernière image où l'un de ses glyphes a servi. Pleine, la page la **moins récemment servie** et non
servie depuis `ui.atlas.keep_ms` millisecondes est rendue et réemployée ; ses glyphes encore demandés
plus tard se retracent en tâche de fond et se dessinent en courbes d'ici là. Aucun élément n'est
invalidé : les tuiles déjà tracées gardent leurs pixels (§3.11). Une pression sur l'atlas
(`ui.atlas_pressure`) se compte et se dit.

**Les icônes sont des glyphes** (T-UI-5, charte §2.9, Q-9) : un jeu d'icônes est une table de
contours (tracés pleins à partir de données de chemin, ou faits de nos formes : traits, arcs,
anneaux, boîtes, comme les icônes de l'aperçu), rangés dans le même magasin de courbes que les
lettres ; une icône prend les deux mêmes chemins (atlas net aux cinq tailles de la charte à l'échelle
de l'écran, courbes exactes au-delà). Sa teinte (repos, survol, domaine, statut) est un jeton,
appliqué dans le shader : une icône n'est tracée qu'une fois quelle que soit sa couleur. Le jeu
d'icônes lui-même (ses dessins, leur licence) est à `editeur.md`. **Une icône peut être marquée
« directionnelle »** dans sa table (une flèche, un chevron, « suivant ») : dans une racine dont le sens
de mise en page est de droite à gauche, elle est **retournée par défaut**, dans le shader, sans autre
tracé (spec §17.6, GUI-F40 ; M5 de la seconde conformité ciblée) ; essai `rtl_flips_directional_icons`.

**Les messages** (T-UI-10, charte §6, Q-15). Aucun texte d'interface en dur : un élément porte une
clé (`text_key`, `scene.md` §3.22.2), résolue par le service de messages (Fluent derrière nos types,
pluriels et formats par ICU4X ; MessageFormat 2 plus tard sans toucher aux écrans) dans la langue de
la racine. Les quinze langues de la charte, l'arabe de droite à gauche, la langue de référence
française, un chargement par langue à la demande (hors de l'image). Une **pseudo-langue** (textes
allongés de `ui.locale.pseudo_growth_permille`, accents, droite à gauche forcée) sert le contrôle
automatique : chaque écran d'exemple passe sans texte coupé ni texte resté en dur (essai
`pseudo_locale_every_screen`). Un texte qui vient des données (un nom d'entité) n'est pas une clé : il
est marqué comme donnée, jamais traduit.

### 3.9 Les styles par jetons, les thèmes, les densités

**Un jeton est un réglage** (règle n°4, DEC-019, DEC-081). Chaque valeur de la charte devient un
réglage déclaré, dont le **défaut est la valeur de la charte** (sa provenance : Trillion3D, T3D-9) :
les couleurs de surface, de texte, d'accent et d'états, les teintes de domaine, les axes, par thème
(`ui.theme.dark.*`, `ui.theme.light.*`) ; les gabarits par densité (`ui.metric.comfortable.*`,
`ui.metric.compact.*`) ; les rayons, les bordures, les ombres ; les styles de texte (taille, graisse,
famille, casse, interlettrage, chiffres tabulaires) ; les durées de mouvement. Le thème actif, la
densité, l'accent personnel et l'échelle de texte sont de portée **utilisateur** (EX-35 de la
charte ; `reglages.md`), le reste de portée projet. Le détail est au §9, « Réglages ».

**Les éléments nomment des jetons, jamais des valeurs.** Un élément porte des numéros de jetons
(`TokenId`, 16 bits) ; les couleurs résolues vivent dans une **palette** (un petit tampon de la carte,
une entrée par jeton) que le shader lit. Changer de thème ou d'accent, c'est réécrire la palette
(quelques kilo-octets) et retracer les tuiles : **aucun élément n'est relu ni repeint sur le
processeur**. Un accent choisi par l'utilisateur recalcule ses dérivés (encre, contenu, survol) par
la règle de contraste de la charte §2.3 (blanc dessus au moins 4,5:1, trait au moins 3:1), écrite une
fois (`derive_accent`). Une densité change les gabarits, donc la mise en page des racines, étalée.

**Les états ne bougent rien.** Le style d'un état (repos, survol, appui, focus visible, choisi,
refusé) ne porte que des jetons de **peinture** (couleur, opacité, teinte d'icône) : le type
`StateStyle` n'a aucun champ de taille, de marge ni de police. Un survol ne peut donc salir que le
dessin (contre CL-2).

**Contrastes contrôlés.** Les paires que la charte mesure (texte sur panneau, `muted` sur châssis,
blanc sur accent, glyphe de domaine sur panneau…) se déclarent avec leur minimum ; l'essai
`theme_contrasts_meet_minimums` les vérifie pour chaque thème, et `ui.check.access` (§9) les revérifie
sur la palette effective, accent personnel compris (charte Q-26). Deux thèmes à fort contraste
(`contrast_dark`, `contrast_light`, au moins 7:1 pour le texte, XAG 102) existent comme mécanisme ;
leurs valeurs sont à `editeur.md` (la charte n'en a pas).

### 3.10 Le dessin : des instances calculées dans le shader

**Un enregistrement d'instance par primitive**, de 64 octets (`UI_INSTANCE_BYTES`, constante de
format), écrit par `paint` dans la plage de l'élément (`PaintRange`), sans sommet généré sur le
processeur (Q-5, contre spec §10 : 4 à 16 sommets par rectangle) :

| Champ | Octets | Contenu |
|-------|-------:|---------|
| rectangle | 16 | position et taille, en pixels de la couche |
| genre, drapeaux, découpe | 4 | le genre (8 bits), des drapeaux (8 bits), l'indice de découpe (16 bits) |
| peinture A, B | 8 | deux couleurs : numéro de jeton de la palette, ou couleur sRVBA directe (drapeau) |
| rayons | 8 | quatre rayons d'angle, en seizièmes de pixel |
| paramètres | 16 | propres au genre (ci-dessous) |
| animation | 4 | indice dans la table des animations de peinture, 0 sans animation |
| réserve | 8 | genre étendu, numéro d'image d'une vue |

| Genre | Ce que calcule le shader | Paramètres |
|-------|--------------------------|------------|
| `Box` | rectangle arrondi plein, bordure, dégradé, par distance signée, couverture analytique d'un pixel | épaisseur de bordure, indice de dégradé |
| `Shadow` | ombre d'un rectangle arrondi, flou gaussien approché sous forme close (pas de passe de flou) | rayon de flou, décalage |
| `AtlasGlyph` | un glyphe de l'atlas, teinté | page, coin et taille dans la page |
| `CurveGlyph` | un glyphe en courbes exactes (§3.8) | décalage de ses bandes dans le magasin de courbes, échelle |
| `Image` | une image, avec étirement en neuf parties, ajustement, teinte | **indice de liaison** de la texture (`gpu.md` §3.7 : liaison unique), coins de texture, encarts |
| `Stroke` | segment, courbe du second degré, arc, avec épaisseur, extrémités et pointillé (les « fourmis » de sélection, les câbles d'un graphe, une courbe d'animation) | points de contrôle (demi-flottants), épaisseur, motif du pointillé |
| `View` | l'image d'une vue 3D ou d'une surface partagée, **lue à la composition** (§3.11), jamais tracée dans une tuile | numéro de vue |
| `Backdrop` | le flou de ce qui est dessous (les barres posées sur la vue, charte §2.8), **à la composition** | rayon de flou |

**Aucun lot cassé par une texture ou une découpe** (contre `GUI-F10`, CL-11 à CL-13). Les images se
nomment par leur indice de liaison : deux images différentes voisines sont dans le même dessin. La
découpe est un **rectangle arrondi** évalué dans le shader de fragments (la table des découpes d'une
couche, l'indice dans l'instance ; deux découpes arrondies imbriquées au plus, `UI_CLIP_CHAIN_MAX`,
les autres réduites à leur intersection au placement) : ni ciseau qui casse le lot, ni pochoir, ni
passe de plus. Il n'y a pas de couches de dessin numérotées : l'ordre est celui de la plage, dans
l'ordre du lien ordonné.

**Les images de l'interface, et leur raccord en P4** (brief de P3b : « le socle charge ses polices et
ses images sans [le pipeline d'assets] ; le raccord se fait en P4, et le design dit où »). Un élément
nomme une image par un `ImageRef`, que résout le module `t3dd_ui::image`, et le genre `Image` reçoit
son indice de liaison :

| Source | En P3b | En P4 |
|--------|--------|-------|
| une texture du moteur déjà faite (l'image d'une vue, une texture de `gpu.md`) | `ImageRef::Bound(BindIndex)` | inchangé |
| des pixels donnés par le code ou par un outil (une vignette faite par l'éditeur, une capture, un dégradé d'un sélecteur de couleur) | `ImageRef::Pixels(UiImageId)` : `UiImages::register` reçoit des pixels déjà décodés (RVBA 8 bits, sa taille), les copie hors de l'image dans une texture par `t3dd_ui_draw` ; **aucun décodage de fichier dans ce design**, donc aucune bibliothèque d'images à télécharger | inchangé |
| un asset du projet (l'image d'un menu de jeu, la vignette d'un asset) | absent : un document d'écran qui nomme un asset est gardé, l'élément montre sa couleur de jeton de repli (`image_missing`) et `ui.status` le dit | **le raccord** : `ImageRef::Asset(AssetId)`, résolu par une demande de résidence au système d'assets (couche 3, sous `t3dd_ui` : une dépendance vers le bas), **sans attendre** : tant que l'image n'est pas là, l'élément montre son repli, puis l'arrivée salit son seul dessin ; le module d'assets de P4 n'a rien à connaître de l'interface |

**La durée de vie d'une image** (INV-10 de la spec). Une texture nommée par l'interface est tenue par
un compte : un par élément qui la nomme, tenu à la création et à la destruction (sans `Rc`). Une tuile
déjà tracée garde ses pixels et ne tient pas l'image ; la couche vivante, qui retrace à chaque image,
la tient par ses éléments. Quand le compte tombe à zéro, l'image est rendue **après le compteur** de
`gpu.md` §3.12 : la carte ne la libère qu'une fois finie la dernière image en vol qui la lisait. Essai
`image_freed_after_last_image_in_flight`.

**Les animations de peinture** (étude §2.6) : couleur, opacité, décalage, échelle, entre deux
valeurs, depuis une heure, sur une durée, selon une courbe à nous ; évaluées **dans le shader** à
partir de l'heure de l'image. Le processeur ne travaille qu'au début et à la fin ; pendant
l'animation, l'élément est dans la couche vivante et sa racine tient une activité de sortie (des
images, sans calcul). `ui_access.reduce_motion` ramène toute durée à zéro. Les animations de mise en
page sont rares, bornées, comptées au budget de l'étape. Une animation naît de trois façons, et
toutes passent par la même table : posée par la peinture d'un composant (`Painter::animate`, un
survol qui fond) ; **déclarée en données** sur l'élément, dans son document d'écran (`Animations` :
propriété, valeurs, durée, courbe, et son déclencheur, l'ouverture de l'écran, un état, ou une
commande) ; ou **jouée par commande** (`ui.animation.play`, `ui.animation.stop`). Toute animation en
cours se lit par `ui.animation.list` (§9).

**L'opacité d'un groupe.** Une opacité posée sur un élément multiplie celle de ses descendants (exact
quand ils ne se chevauchent pas) ; un élément marqué `opacity_group` se trace dans une couche à lui,
composée avec son opacité (exact toujours, une couche de plus).

**Le dessinateur de référence, sur le processeur** (EX-15). Les mêmes huit genres, tracés en pixels
par le processeur à partir des mêmes enregistrements : le code de dessin de l'aperçu (formes par
distance signée, couverture des glyphes, ombres) en devient la base (§3.16 ; proposé : le rapport entre le
code de l'éditeur, l'aperçu d'alors, et ce design se tranche dans `editeur.md`, accord du 2026-12-03, §15). Il sert : aux captures
sans carte graphique (`ui.capture`, CI, agents) ; aux essais d'or, qui comparent la carte au
dessinateur de référence à une tolérance près (`gpu_matches_reference_within_tolerance`) ; et, si le
mainteneur le choisit (question 4), à montrer l'éditeur avant que nos shaders se compilent. Il ne
trace, lui aussi, que les tuiles abîmées. Dans ce dernier cas, son image arrive à l'écran par le
chemin `copy` de `presentation.md` (le chemin `compose` attend `shaders-et-pipelines.md`), et aucune
vue 3D ne se compose d'ici là.

### 3.11 La couche gardée : tuiles, couche vivante, composition

C'est le point que l'étude laissait au banc `prep-ui-couche` (instances retracées chaque image contre
texture d'interface gardée). Ce design prend **les deux, chacun là où il gagne** (DEC-102), et fait
de la règle de choix un réglage (`ui.layer.mode`) que le banc fixera (§13.2).

**Des couches.** Chaque racine a une couche de base ; chaque conteneur qui défile et dont le contenu
dépasse sa vue a **sa couche**, dans l'espace de son contenu ; dans une racine de jeu, chaque
surcouche (menu, bulle, alerte, §3.15.5) a la sienne ; un élément marqué `opacity_group` aussi ; et
chaque racine a une **couche vivante**. Dans l'éditeur, ce qui s'ouvre est une racine à part, dans sa
fenêtre du système : ses couches sont les siennes, et la fenêtre qui l'a ouverte n'est pas retracée.

**Des tuiles gardées.** Une couche est découpée en tuiles carrées (`ui.tiles.px`), allouées à la
demande dans des pages de la carte (sRVBA sur 8 bits, alpha prémultiplié ; `ui.tiles.format` permet
un format flottant pour une interface qui montre des couleurs hors du sRVB). Une tuile vide n'a pas
de mémoire ; une tuile entièrement couverte d'une seule couleur opaque est une **tuile pleine** : une
couleur, sans pixels (l'idée des « tuiles claires » de WebRender, §8). Quand un élément change, sa
**région abîmée** (ancienne boîte ∪ nouvelle boîte) marque les tuiles touchées ; seules celles-là se
retracent, avec les instances qui les touchent (une grille de répartition des instances par tuile,
tenue au placement), **un dessin par page de tuiles touchée**. Un défilement change le décalage de la
couche à la composition et ne trace que les tuiles qui entrent en vue (les rangées liées au passage,
§3.15.1) : défiler une liste de cent mille lignes ne retrace pas la liste. Les tuiles hors de vue
au-delà de `ui.tiles.keep_margin` sont rendues ; la mémoire des tuiles a un plafond
(`ui.tiles.budget_bytes`, règle sur la taille des fenêtres), au-delà les moins récemment vues partent.

**La couche vivante.** Un élément qui change à `ui.live.promote_images` images de suite, qui est
animé, qui suit le pointeur (fantôme d'un glisser, caret, rectangle de sélection), ou qu'on fait
glisser et zoomer (surface libre pendant le geste, §3.15.2) passe dans la couche vivante : ses
instances sont tracées **directement à la composition**, à chaque image tant qu'il y est, sans passer
par une tuile. Immobile depuis `ui.live.demote_images` images, il retourne dans sa couche, tracé une
fois dans ses tuiles. Ce retour **ne demande aucune image** : il se fait dans une image qui a lieu
pour une autre raison ; au repos, rien n'a lieu, et l'élément attend dans la couche vivante sans rien
coûter. Ce qui bouge sans arrêt ne coûte donc jamais deux tracés, et ce qui ne bouge
plus ne coûte plus rien.

**La composition.** L'interface donne à la passe finale de la fenêtre une **liste de composition**
(`FinalComposeList`, un contrat que déclare `t3dd_present`, §3.21, et que `t3dd_ui_draw` remplit) :
dans l'ordre, les vues (genre `View` : l'image d'une vue 3D, dans son rectangle,
avec sa découpe), les couches (leurs tuiles non vides, avec décalage, découpe et opacité), la couche
vivante (ses plages d'instances), les flous de fond. La passe finale (`presentation.md` §3.13, chemin
`compose` de `gpu.md` §3.20) les compose **à la résolution de l'écran, après la mise à l'échelle de la
scène**, en convertissant le sRVB de l'interface en lumière linéaire et en le posant au **blanc de
papier** en HDR (T-UI-5, T-LAT-12 ; contre une interface rendue à la résolution interne). Ce que la
passe finale doit accepter pour cela est demandé à `presentation.md` et à `image-finale.md` (§13.5).

**La vue 3D ne fait rien redessiner** (DEC-039, `EDT-F3`). Les tuiles ont un trou transparent là où
est une vue ; quand seule la vue change, le moteur de rendu demande une image de la fenêtre,
l'**étape d'interface ne tourne pas** (aucun aspect sale), aucune tuile n'est retracée, et la
composition relit les tuiles et la nouvelle image de la vue, sans copie. Le coût de l'interface
pendant ce temps est la lecture de ses tuiles non vides par la passe finale, que celle-ci fait de
toute façon pour présenter.

**La règle par défaut** (`ui.layer.mode = auto`, hypothèse prise sans le banc) : tuiles pour tout ce
qui est immobile, couche vivante pour ce qui bouge, comme ci-dessus. `tiles` garde tout en tuiles,
même ce qui bouge ; `live` n'a aucune tuile et retrace toutes les instances à chaque image où quelque
chose change (rien au repos) : c'est le repli pour une machine à très peu de mémoire. Le banc
`prep-ui-couche` mesure les trois sur un HUD clairsemé, un menu plein, l'éditeur, en 1080p et en 4K,
temps de carte, écriture mémoire et énergie par image (T-CPU-22).

### 3.12 Le repos et le réveil

L'étape d'interface d'une racine ne tourne qu'à une image demandée, et seulement si elle a du
travail : un événement dans la boîte d'arrivée (le passage de routage a demandé l'image), une alimentation
dont la source a émis (un réglage, un document, une publication du monde où un type alimenté a
changé : un test de version par type alimenté, jamais une lecture de ligne), une minuterie échue
(demande datée), une animation ou une inertie en cours (activité tenue), une entrée de racine
changée (taille, échelle, écran, thème, langue), une forme de texte ou un glyphe arrivé d'une tâche.
Sans rien de cela : **aucun nœud de l'étape n'est lancé, aucune image n'est demandée** par
l'interface, et la sortie reste au repos (`frame.output.redraw = on_demand`, défaut de tout hôte,
`frame.md` amendement 22). Pour une racine qui a du travail, seuls les aspects marqués sont relus.
Essais : `ui_at_rest_runs_nothing` (dix secondes, aucune image, aucun passage de l'étape),
`pointer_over_dead_zone_requests_nothing`, `view_only_change_runs_no_ui_stage`.

### 3.13 Module au choix ou socle (DEC-101)

| Module | Crates | Pris par défaut dans un nouveau projet ? | Pris mais éteint | Non pris |
|--------|--------|:---:|-------------------|----------|
| `ui` | `t3dd_ui`, `t3dd_ui_draw`, `t3dd_ui_macros` (construction) | **oui** : presque tout jeu a un menu, et l'éditeur en est fait ; un jeu sans interface le retire (`project.module.suggest` le dit quand aucune scène n'ouvre d'écran) | aucun écran ouvert : aucun nœud lancé, aucune mémoire de carte (les pages, palettes et tampons naissent à la première racine), un test atomique par image | ses commandes `ui.*` et ses réglages n'existent pas (`module_absent`) ; un écran nommé par une scène est gardé et non projeté (`scene.md`) |
| `ui_text` | `t3dd_ui_text` | oui, avec `ui`, qui le demande | aucun formage, aucune police chargée tant qu'aucun texte n'est affiché | `ui` ne se prend pas sans lui |
| `ui_access` | `t3dd_ui_access` | **oui** (DEC-192 : accessibilité par défaut ; XAG ; la directive européenne pour les services d'achat et de discussion d'un jeu, étude §2.8) | aucun arbre accessible tant qu'aucune technologie d'assistance n'est branchée ; l'adaptateur du système existe (un objet par fenêtre) ; `prep-ui-a11y` mesure ce coût | aucun arbre ; les réglages `ui_access.*` gardent leur défaut |
| `ui_debug` | `t3dd_ui_debug` | non : marque `test` (`core.md`) | rien | absent du jeu livré en production |
| `ui_vector` | `t3dd_ui_vector` | non, P8 | — | — |

Les parties que surtout l'éditeur emploie (rangées virtuelles, surface libre, édition en plusieurs
lignes, glisser-déposer) sont dans `t3dd_ui` mais **sans système ordonnancé** tant qu'aucun élément ne
les emploie (EX-16, Q-13) ; leur poids dans un jeu livré se mesure par `bench/build-application`,
avec et sans (§12) ; s'il compte, elles passent derrière des options de la crate, sans toucher au
contrat.

### 3.14 L'interface dans le monde et le multijoueur : les points d'accroche (P6b)

Une racine peut avoir pour sortie un **panneau du monde** (T-UI-11) : même arbre, mêmes instances,
mêmes shaders ; trois modes au choix par panneau, que P6b écrit : texture rafraîchie seulement quand
une tuile de sa couche est abîmée (c'est le mécanisme du §3.11, la texture du panneau étant sa couche
de base), courbes exactes directes dans la scène (texte et icônes en perspective, dilatation
dynamique), couche du compositeur en réalité virtuelle. Coût nul tant que rien ne change (EX-12,
contre `GUI-F8` et CL-16). Les entrées d'un panneau du monde (visée, rayon, main) arrivent par la même
porte avec une position dans l'espace du panneau (P6b).

Le multijoueur (DEC-136) : l'interface lit des vues **en lecture seule** de l'état publié ou prédit
(§3.4) et n'agit que par des commandes datées et attribuées au joueur, comme toute entrée ; aucun
élément, focus ni minuterie n'entre dans la photo du monde ni dans le retour en arrière. Écran
partagé : une racine par joueur, un focus par joueur, des réglages `ui_access.*` par profil.

