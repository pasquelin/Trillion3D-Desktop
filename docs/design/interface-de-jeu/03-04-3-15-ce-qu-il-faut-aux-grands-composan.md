# interface-de-jeu — 3.15 Ce qu'il faut aux grands composants
Index : [interface-de-jeu.md](../interface-de-jeu.md)

### 3.15 Ce qu'il faut aux grands composants

Les grands composants de l'éditeur (inventaire du 2026-11-30, branche `apercu/texte` à `dfc3c7a9` :
G1 texte sur plusieurs lignes, G2 sélecteur de fichiers et de dossiers, G3 menu de valeurs en grille,
G4 éditeur de courbes, G5 ligne de temps, G6 graphe de nœuds, G7 éditeur de code) s'écrivent dans
`editeur.md`. Deux corrections à l'inventaire : **G3** est, d'après la charte (§4.6) et l'éditeur web,
un **menu** de valeurs numériques rangées en grille (pas d'aimantation, divisions, vitesses), pas une
table éditable ; la **table de données éditable** reste un composant à nommer par `editeur.md`. **G2**
ne choisit plus sur le disque : ce choix-là est la boîte de fichiers du système (§3.15.7) ; il reste un
**choix dans le projet** (un asset, un dossier du projet), dessiné par nous. Ils reposent sur **six
mécanismes communs** de `t3dd_ui`, écrits une fois ; aucun grand composant ne réécrit le sien.

| Mécanisme | Sert à |
|-----------|--------|
| rangées virtuelles (§3.15.1) | G2, G7, la table de données ; arbre de scène, navigateur, listes, tables, menus longs |
| surface libre (§3.15.2) | G4, G5, G6 ; page zoomable de l'éditeur d'interface (charte Q-23) |
| texte en plusieurs lignes (§3.15.3) | G1, G7 ; champs JSON, messages |
| glisser-déposer (§3.15.4) | arbre de scène, navigateur, champ de fichier, vue 3D, onglets, rail de panneaux, G5, G6 |
| ce qui s'ouvre par-dessus le contenu, une forme et deux hôtes (§3.15.5) ; menu de l'application déclaré au système et en-tête des fenêtres (§3.15.6) | menus, listes déroulantes, bulles, dialogues, alertes, notifications, sélecteurs, palette, G2 (le choix dans le projet), G3 (un menu dont les rangées sont posées en grille par la mise en page) |
| boîtes de fichiers du système (§3.15.7) | ouvrir et enregistrer un projet, importer, exporter, choisir un dossier sur le disque |

#### 3.15.1 Les rangées virtuelles : seules les lignes en vue coûtent

Un élément `RowWindow` (une dimension) ou `CellWindow` (deux dimensions) est un conteneur qui
défile, alimenté par une **source de rangées** (`RowSource`, trait objet fourni par le composant) :
le nombre de rangées, la clé stable de la rangée i, sa hauteur (fixe, ou mesurée), et le
**remplissage** d'une rangée recyclée par les données de la rangée i (un appel qui pose valeurs,
textes et états sur des éléments déjà créés). Ce qui en découle :

- **seules les rangées en vue, plus `ui.rows.overscan` de chaque côté, ont des éléments** ; ces
  éléments sont créés une fois (un réservoir à la taille de la vue) et **recyclés** par clé au
  défilement : aucune création, aucune destruction, aucune allocation en défilant (contre CL-15, qui
  régénère sur drapeau et taille) ;
- hauteurs fixes : position d'une rangée en O(1) ; hauteurs variables : un **arbre équilibré de
  blocs de hauteurs** (chaque feuille un bloc d'au plus `ui.rows.block` hauteurs en `f32`, chaque nœud
  la somme et le compte de ses enfants), qui trouve la rangée d'un décalage et met à jour une hauteur
  mesurée en O(log n), et qui insère, retire ou déplace k rangées en O(k + log n) (un bloc qui déborde se
  coupe en deux, deux blocs trop vides se fondent ; blocs et nœuds pris dans une réserve faite à la
  création de la liste, sa croissance comptée par `ui.cache_grow`). Un arbre de Fenwick, plus simple,
  ne convient pas : une insertion au milieu le reconstruit en O(n) ; une rangée pas encore mesurée prend une hauteur
  estimée (`ui.rows.estimate`), corrigée sans saut visible (l'ancre de défilement est la première
  rangée en vue, pas un nombre de pixels) ;
- la **sélection** se tient par clés (stable quand on trie ou filtre), avec ancre, plage, ajout
  (Maj, `Mod`), et clavier (flèches, page, début, fin, recherche en tapant les premières lettres) ;
  **« tout » et une plage ne parcourent rien** (M5 de la seconde conformité ciblée, GUI-F28, F33) :
  la sélection est un drapeau « tout » (ou « une plage de positions de la vue actuelle ») plus un
  ensemble d'exceptions par clés ; sélectionner tout ou une plage pose le drapeau et ses deux bouts,
  sans toucher une rangée ; un tri ou un filtre (`Reset`) garde « tout » tel quel et convertit une
  plage en clés une seule fois (un parcours de la plage, sur une tâche de fond, compté) ; la sélection
  dit l'ancre, la dernière choisie et l'ensemble (F32) ; essai `select_all_100k_touches_no_row` ;
  la ligne choisie est le jeton `accent_soft` quand la liste a le focus, gris sinon (charte, P3b
  « ligne choisie ») ; une ligne de liste n'a pas de survol (charte §4.7) ;
- un **arbre** est une source dont les rangées sont les nœuds dépliés, aplatis par la source à partir
  d'un ensemble de clés dépliées : déplier un nœud insère ses enfants sans toucher aux autres ;
- une **grille** (`CellWindow`) virtualise lignes et colonnes, avec largeurs de colonnes par sommes
  préfixes, en-têtes de lignes et de colonnes figés, cellule courante, et l'édition d'une cellule par
  un composant d'édition posé dessus pendant l'édition (la table de données éditable, que
  `editeur.md` nommera ; ce n'est pas G3, voir §3.15) ;
- le conteneur est une **couche** à tuiles dans l'espace de son contenu (§3.11) : défiler change un
  décalage, trace seulement les tuiles qui entrent ;
- le **défilement** : molette, barre (le composant de barre de défilement de l'aperçu ; elle est dans
  le contenu, pas par-dessus, donc hors des lignes 2 et 3 de DEC-275 ; le système ne prête pas sa barre
  à un dessin libre mais dit sa préférence, toujours visible ou seulement pendant le défilement : la
  suivre est la réponse du mainteneur à la question 15, DEC-276 (3), réglage `ui.scrollbar.visibility`), doigt avec
  inertie, glisser près d'un bord pendant un glisser-déposer, « amener en vue » une clé
  (`ui.element.scroll`), têtes collantes de sections.

**Comment la liste apprend que ses données changent, sans jamais les relire.** La source ne se
sonde pas : `RowWindow` ne relit `count()` ni aucune rangée à chaque image. Le composant qui tient la
source pose sur l'élément une **alimentation** (§3.4 : un sujet d'événements, un document, un réglage,
un champ publié) ; quand elle émet, le composant traduit l'événement en **changement de rangées**
(`RowChange`) qu'il remet à la liste, à la sous-étape 2 : `Count(n)` (le compte seul), `Changed(clés)`
(ces rangées seules sont à remplir de nouveau), `Inserted { at, n }`, `Removed { at, n }`, `Moved
{ from, to, n }`, `Reset` (tout, après un tri ou un filtre). La liste ne relit alors que ce que le
changement nomme et qui est en vue : une rangée changée hors de vue ne coûte rien (sa hauteur seule
est marquée à remesurer si elle est variable) ; une insertion de k rangées coûte O(k + log n) dans
l'arbre des blocs de hauteurs et garde l'ancre de défilement (essai `insert_in_middle_is_log_n`, sur
10⁵ rangées). Un tri ou un filtre long se fait dans un travail de fond de
la source, qui finit par un `Reset` et le nouveau compte. Essais
`row_source_change_reads_only_changed_rows` (une source de 10⁵ rangées dont 3 changent, dont une en
vue : un seul remplissage) et `row_window_reads_nothing_without_change`.

Mémoire : O(rangées en vue) éléments, plus environ 4 octets par rangée pour les hauteurs variables
(et les nœuds de l'arbre, un par bloc) ; cent mille lignes coûtent de l'ordre de 400 Kio de hauteurs et
le prix d'une vue.

#### 3.15.2 La surface libre : zoom, défilement, dessin libre

Un élément `FreeSurface` porte un **espace de contenu** et une **transformation de vue** (décalage en
`f64`, zoom borné par `ui.surface.zoom_min` et `ui.surface.zoom_max`, zoom séparé par axe pour une
ligne de temps), réglée par la molette, le pincement, le glisser du bouton du milieu ou de la barre
d'espace tenue, et les touches de zoom de la charte (⌘= ⌘- ⌘0 ⌘1, une barre de zoom commune, charte
§4.15 ; le pincement zoome la surface sous le pointeur, à la même vitesse partout, charte règle 10).
Son contenu est fait de deux sortes d'objets :

- des **sous-arbres d'interface** placés dans l'espace du contenu (un nœud de graphe est un composant
  composé, mis en page par Taffy dans son repère à lui, posé par la surface) : tout ce que sait faire
  l'interface (texte, champs, ports, survol) marche dans un nœud ;
- des **traits** (genre `Stroke` : câbles en courbes, courbes d'animation, grille, tête de lecture,
  rectangle de sélection en pointillé).

Un **index spatial** (grille de cellules de l'espace du contenu, `ui.surface.cell`) sert à ne
dessiner que ce qui est en vue, à choisir sous le pointeur et à sélectionner par rectangle : 10⁴
nœuds ne coûtent que ceux qu'on voit (étude éditeur, `prep-editeur-graphe`). Le texte d'une surface
zoomée passe par les **courbes exactes** (§3.8) ; sous `ui.surface.text_min_px`, un composant peut
dire de remplacer son texte par une barre (niveau de détail du composant). **Pendant un geste**
(défiler, zoomer), la surface est dans la couche vivante et la transformation est **une constante du
shader** : déplacer la vue coûte une écriture par image, aucun calcul par objet. **Au repos**, elle
est retracée dans ses tuiles à son zoom final. Une **mini-carte** est une seconde vue des mêmes
instances avec une autre transformation : aucune mémoire de plus. Une surface peut porter une
racine d'interface entière (la page zoomable de l'éditeur d'interface de jeu, charte Q-23), mise en
page par le même solveur que le jeu. L'évaluation d'une courbe affichée est la fonction du moteur
(étude éditeur §2.12) : c'est au composant de courbes de l'appeler ; la surface ne fait que tracer.

#### 3.15.3 Le texte en plusieurs lignes, la sélection, la saisie composée, la droite à gauche

**Un champ** (une ligne ou un petit texte en plusieurs lignes) tient un **brouillon** (`TextDraft`)
bâti sur l'éditeur de texte simple de Parley (`PlainEditor`, lu le 2026-11-30 sur `parley` 0.13.0) :
déplacements par grappe en ordre **visuel** (droite à gauche compris), par mot, par ligne visuelle et
par ligne dure, sélection au clic, double clic (mot), triple clic (ligne), Maj + clic, sélection
tout, suppression par grappe et par mot, **texte en composition** de la méthode de saisie (début,
mise à jour avec sa plage de curseur, validation, abandon), insertion qui remplace la sélection.
L'annulation des frappes reste **locale au champ** pendant l'édition ; la validation (Entrée, perte
du focus) émet **une** commande, donc un seul pas d'annulation (charte §5.6 : une frappe prolongée =
un pas). Le texte vit dans une mémoire réservée à la création du champ (`ui.edit.reserve_bytes`) ;
la dépasser double la réserve, compte (`ui.edit_grow`) et ne se produit qu'à une frappe, jamais à une
image sans frappe (C-2). Un champ secret dessine des points et refuse la copie.
**Annulation, validation, Échap, texte venu d'ailleurs** (spec `interface-en-jeu.md` §17.2, EX-20 ;
`editeur.md` §18, EX-29 ; M5 de la seconde conformité ciblée) : l'annulation locale tient des
**différences** (l'insertion ou la suppression d'une plage, pas une photo du texte), au plus
`ui.edit.undo_depth` pas (GUI-F20) ; la validation porte **sa cause** (`enter`, `focus_lost`,
`tab`, `command`), lue par l'événement `ui.value.committed` ; **Échap rend toujours la valeur d'avant**
et quitte la saisie (pas « en option » : EDT-F37) ; **dans un champ posé sur une surface** (une
palette, un dialogue), le premier Échap va au champ (il rend la valeur et quitte la saisie), le
suivant à la surface (`CloseRules`, §3.15.5) : d'abord le champ, puis la surface ; un texte venu
d'ailleurs (une commande, une liaison) pendant une saisie **n'écrase pas le brouillon** : il est gardé
et appliqué à la fin de la saisie si la personne abandonne, sinon remplacé par sa validation ; un
collage de plusieurs lignes dans un champ d'une ligne suit `ui.edit.multiline_paste` et le dit par
une marque de l'événement `ui.value.committed` et une ligne d'aide du champ (GUI-F23). Essais
`escape_in_field_then_surface`, `outside_text_waits_for_the_draft`, `multiline_paste_joins_and_says_so`.
**Un manque, dit** :
les services de texte du système (correction orthographique, dictionnaire, lecture à voix haute du
texte choisi) ne sont pas offerts par nos champs en P3b ; DEC-275 les met au système d'abord, et les
brancher demande l'interface de texte de chaque système, une suite notée au §13.1 (pas une question).

**Un grand texte** (G7 éditeur de code, un JSON de plusieurs milliers de lignes) tient un **document
de texte** (`TextDocument`) : un tableau de paragraphes (lignes dures), chacun sa mise en lignes par
Parley, **virtualisé comme des rangées** (§3.15.1 : seuls les paragraphes en vue sont mis en lignes et
peints), avec des **plages de style** fournies du dehors (une coloration syntaxique écrite par
l'éditeur de code, jamais par ce socle), une gouttière (numéros de ligne) et une sélection qui
traverse les paragraphes (curseur de Parley dans un paragraphe, position de paragraphe au-dessus).
Une frappe ne remet en lignes que son paragraphe.

Le texte édité se lit et s'écrit par commande (`ui.element.get`, `ui.element.set`), et ses propriétés
d'accessibilité (valeur, sélection, plages) passent à l'arbre accessible quand il est construit
(§3.17).

#### 3.15.4 Le glisser-déposer : entre panneaux, entre fenêtres, depuis le système et vers lui

Une **session de glisser** (`DragSession`, une par pointeur) naît d'une intention `DragStarted` d'un
composant, après le seuil `ui.pointer.drag_threshold_px` :

- sa **charge** est typée : une sorte (`NameId` : `asset`, `entity`, `tree.rows`, `panel`, `os.files`…)
  et une petite liste de poignées, de clés ou de chemins, dans un tampon réservé ; les opérations
  permises (déplacer, copier, lier) ;
- son **image** (ce qui suit le pointeur) dépend de l'hôte (ci-dessous) : dans l'éditeur, une image
  remise au glisser-déposer **du système**, qui la dessine lui-même ; dans un jeu, un fantôme dans la
  couche vivante de la racine ; dans les deux cas, les instances de la source à 40 % (le réglage
  `ui.drag.ghost_opacity_permille`, charte §5.5), ou un composant fantôme que la source déclare ;
- une **zone de dépôt** est une donnée de l'élément (`Interaction.drop_zone` : sortes acceptées,
  zones « avant, dans, après » d'une rangée) ; au survol, l'élément reçoit l'intention de survol et
  montre l'acceptation (contour accent), le refus (contour danger) ou rien, et le filet d'insertion
  de 2 px dans un arbre (charte §5.5) ; un dossier replié survolé `ui.drag.open_delay_ms` s'ouvre
  (demande d'image datée) ; près du bord d'un conteneur qui défile, la liste défile
  (`ui.drag.edge`, `ui.drag.edge_speed`) ;
- le dépôt est une intention `Dropped` sur la cible, qui devient **une** commande, donc un pas
  d'annulation ; si la cible a disparu entre-temps, le dépôt est refusé et le journal le dit
  (charte §5.5).

**Dans l'éditeur : le glisser-déposer du système** (DEC-275 : le glisser-déposer n'y est pas cité,
donc la ligne 1 d'abord, « ce que le système sait faire vient du système »). Dès que le seuil est
passé, la session demande à la couche du système d'ouvrir **son** glisser-déposer
(`system_ui.os_drag.create`, `SystemDragRequest`, `presentation.md` 14.6), avec l'image de la source,
les opérations permises et la charge sous trois formes : un jeton de la session (pour nos propres
fenêtres, qui retrouvent la charge typée dans le monde d'interface, sans copie), notre type déclaré au
système, et, pour un asset ou un fichier, son chemin sur le disque (ce qui fait marcher le dépôt sur le
bureau ou dans un autre programme). **Le côté source** est écrit par la couche avec `drag` (sûr) sous
Windows et macOS, et par le protocole de glisser du bureau en `x11rb` sous X11. **Le côté cible**, pour
qu'une de nos fenêtres reçoive notre type et pas seulement des fichiers, est aussi écrit par la couche
(`presentation.md` 14.16, « La cible de dépôt de nos types »), **sous condition** (passe courte, MP2) :
par la cible de winit 0.31, en Rust sûr, si cette version est publiée au départ du lot et porte notre
type ; sinon, décidées à ce moment-là avec leur dossier, sous Windows sa propre cible à la place de
celle de winit (marque FW16 de `t3dd_win32_bridge`), sous macOS une vue fille transparente aux clics
qui accepte nos types (marque FA10). Ce que le système renvoie (entrée,
survol, sortie, dépôt, fin sans cible, avec la fenêtre et la position) arrive comme des enregistrements
de l'interface (`DragEvent`) ; le passage de routage les donne à la racine de la fenêtre survolée. Ce que cela
apporte, mesuré par essais sous Windows et macOS : le curseur et l'image du système pendant tout
glisser, le glisser **vers le bureau** et vers un autre programme, et le dépôt **depuis** le bureau par
le même chemin. **Sous X11 et Wayland**, le glisser **entre nos fenêtres** reste celui de l'interface
(le passage de routage suit le pointeur), comme la couche le dit : nos types ne passent pas par le protocole de dépôt
que winit sert ; sous Wayland, l'appareil de données est à winit, hors de portée, et le glisser entre
fenêtres y est donc bloqué et dit (l'affirmation des passes d'avant, « entre nos fenêtres sous Wayland »,
est retirée).
Les retours sur la cible (contour d'acceptation, filet d'insertion, dossier qui s'ouvre après
`ui.drag.open_delay_ms`, défilement près du bord) sont du contenu de la cible, dessinés dans sa racine :
rien ne flotte. Un dépôt hors de toute fenêtre de l'éditeur (le bureau, rien) rend « fin sans cible »
avec la position de l'écran : c'est ainsi qu'un onglet tiré hors de l'éditeur devient une fenêtre
(`editeur.md`). Ne sont **pas** des glisser-déposer, et restent des gestes de l'interface : tirer un
curseur, un nombre, un séparateur, déplacer un nœud dans un graphe ou une clé dans une courbe (rien ne
change de place entre deux éléments).

Le coût, dit exactement : commencer un glisser ne demande aucun code non vérifié par le compilateur
(`drag` est sûr) ; **recevoir** notre type dans nos fenêtres **sous condition** (accord avec
`presentation.md` 14.16, passe courte du 2026-11-30, MP2) : la version suivante de winit (0.31, encore
en préversion) le fait en Rust sûr ; si elle est publiée au départ du lot `fenetre-glisser-systeme` et
porte notre type, aucun code non vérifié ; sinon deux appels de ce genre, un sous Windows (FW16) et un
sous macOS (FA10), **décidés à ce moment-là avec leur dossier**, hors de ce que le mainteneur valide
aujourd'hui. C'est le **défaut retenu, sous condition** (question 11, sans question : DEC-275 dit le
système d'abord ; dit au mainteneur dans le résumé, qu'il peut renverser) : le glisser vers le bureau
et le dépôt de fichiers viennent du système sans condition ; le glisser de notre type **entre nos
fenêtres** reste celui de l'interface tant que la condition n'est pas levée. D'ici ce lot, et partout où la couche manque, la capacité `[os_drag]`
est bloquée et visible (DEC-142), et la session se rabat sur le **glisser simulé** de la passe
précédente, gardé tel quel : la session vit dans le monde d'interface, qui couvre toutes les fenêtres ; quand le pointeur
quitte une fenêtre, ses positions sont ramenées à l'espace de l'écran puis à la racine de la fenêtre
survolée, par les positions des fenêtres que `presentation.md` tient (demande 7) ; là où le système ne
donne pas de positions globales (Wayland), le glisser entre fenêtres est bloqué et visible
(`ui.drag.cross_window` dans `ui.status`). Dans ce repli, la cible et ses retours restent du contenu ;
seul le fantôme suit le pointeur, et dans l'éditeur il ne se dessine pas flottant dans la fenêtre : il
est remis à une fenêtre de la réserve qui laisse passer le pointeur (§3.15.5).

**Dans un jeu**, et pour l'essai sans fenêtre : la session est **simulée** dans la racine (un fantôme
dans la couche vivante, la cible sous le pointeur lue sur la grille de choix), comme un jeu le fait
toujours. Les fichiers déposés depuis le bureau dans un jeu en fenêtre arrivent par winit (demande 4)
et ouvrent une session de sorte `os.files`, déposée sur l'élément sous la dernière position connue du
pointeur.

`ui.drag.simulate` joue une session complète sans le système, par les mêmes enregistrements que le
pont écrirait, avec l'origine `Session` de son appelant (§3.7).

#### 3.15.5 Ce qui s'ouvre par-dessus le contenu : une forme, deux hôtes (DEC-275)

**La règle.** L'éditeur est une application de bureau qui utilise le système, pas une page web
(DEC-275). Trois lignes : **(1)** ce que le système sait faire vient du système (fenêtres, menu de
l'application, menu du clic droit, notifications, boîtes « ouvrir / enregistrer », alertes) ; **(2)** ce
que le système n'a pas mais qui s'ouvre par-dessus le contenu (une liste déroulante à notre style, un
sélecteur de couleur, une palette) s'ouvre dans **une fenêtre du système sans bordure**, avec notre
contenu, et peut dépasser de la fenêtre qui l'ouvre ; une fenêtre de l'éditeur (réglages, dialogue,
fenêtre flottante, panneau détaché) est **une fenêtre du système à notre en-tête**, sans barre de titre
du système ; **(3)** jamais rien de dessiné flottant dans la fenêtre qui l'ouvre, jamais de voile. Pour
un cas que la règle ne cite pas, la ligne 1 d'abord ; garder à nous ce que le système offre se dit et
se demande au mainteneur. La passe précédente de ce design dessinait tout cela dans une pile de
surcouches de chaque fenêtre, avec un voile derrière les dialogues : c'était transposer une limite du
navigateur. Cette pile n'est plus celle de l'éditeur : elle devient **l'hôte des jeux**, qui n'ont
qu'une surface.

**Chaque objet, sa ligne, ce qu'il devient.** La colonne « jeu » vaut pour une racine de jeu (plein
écran, console, téléphone, casque, et par défaut un jeu en fenêtre, question 18).

| Objet | Ligne de DEC-275 | Éditeur (hôte `system`) | Repli de l'éditeur, là où le système manque (DEC-142 : bloqué et dit) | Jeu (hôte `layer`) |
|-------|:---:|-------------------------|-------------------------------------------------------------------------|--------------------|
| menu du clic droit, menu sous un bouton (`choice.menu_button`), menu d'un panneau, et leurs sous-menus | 1 | **menu du système**, bâti sur le même `MenuModel` que le menu de l'application (une seule définition) ; ouvert en un point ou sous un rectangle | Linux, qui n'a pas de menu du système hors des boîtes à outils : `system_ui.context_menu.create` y rend `absent` (`presentation.md` 14.6, sa question 19), et l'interface ouvre son composant `menu` dans une fenêtre de la réserve (ligne 2) | couche |
| liste déroulante (`choice.list`), champ qui propose (`choice.combo`), menu de valeurs en grille (G3) | 2 | fenêtre sans bordure de la réserve de `presentation.md` (14.5), notre contenu ; **la liste** (spec `editeur.md` §18.6, EX-31 ; M6 de la seconde conformité ciblée), dans les deux hôtes : elle se ferme au clic sur son propre bouton et ne se rouvre pas au même appui ; le clic ailleurs qui la ferme **n'est pas mangé** (il va à ce qu'il vise) ; la molette au-dessus d'une liste fermée ne change pas la valeur ; Haut et Bas sur une liste fermée qui a le focus la changent ; un clic sur le bouton d'une liste ouverte la ferme sans rien choisir (EDT-F39) ; essais `list_outside_click_reaches_its_target`, `list_button_click_closes_without_choosing` | sous Wayland natif, selon la question 16 de `presentation.md` (winit 0.30.13 n'offre pas la surgissante du système) : posée au départ du lot de Linux, sinon capacité `[popup]` bloquée et dite, **jamais** remplacée par un dessin flottant ; sans fenêtre du tout : racine hors écran | couche |
| palette et recherche de commandes, choix d'un asset ou d'un dossier **du projet** (G2) | 2 | fenêtre sans bordure, notre contenu | — | couche |
| **sélecteur de couleur** (`field.color`) | 2 | **comme Unreal** (DEC-277 ; spec `editeur.md` §18.7, EX-33 ; M4 de la seconde conformité ciblée) : **une fenêtre de l'éditeur à notre en-tête** (rôle `Editor` de `presentation.md` 14.2), non modale, qui **reste ouverte quand on clique ailleurs** ; la valeur change en direct, sans pas d'annulation pendant le réglage, chaque changement étant la commande `ui.element.set` du sélecteur avec `live` (§9 : relevée et rejouée comme toute commande ; n5 de la seconde lecture) ; **un seul sélecteur est ouvert à la fois** : en ouvrir un second ferme le premier en gardant sa valeur, comme valider (spec `editeur.md` §18.7) ; **valider** garde la valeur en **un seul pas d'annulation** ; **annuler** et **Échap** remettent la valeur d'avant, **sans pas d'annulation** ; **fermer sa fenêtre** (sa croix, ou sa fenêtre parente fermée) garde la valeur, comme valider ; il **se ferme seul quand ce qu'il règle disparaît** (la sélection change ou l'objet est détruit), en gardant la valeur, comme valider. **EDT-F38 évité** : aucune transaction n'est ouverte pendant qu'il est ouvert ; il tient la valeur d'avant en mémoire et n'écrit le pas d'annulation qu'à la validation (la différence entre la valeur d'avant et celle validée), si bien que les autres modifications faites entre-temps restent chacune leur propre pas ; essais `color_picker_stays_open_on_outside_click`, `color_picker_cancel_leaves_no_undo_step`, `color_picker_ok_is_one_undo_step`, `color_picker_keeps_other_edits_separate`, au lot du composant, à `editeur.md` (demande 29). DEC-275 le range en ligne 2 alors que macOS et Windows en ont un : c'est dit ici, pas redemandé | — | couche |
| bulle d'aide | non citée, donc 1 d'abord | **celle du système** sous macOS et Windows (DEC-276 (2), question 14 tranchée) | Linux : la nôtre dans une fenêtre sans bordure | couche |
| notification | 1 | **notification du système** ; dans la fenêtre, seulement la ligne d'état de l'éditeur (du contenu, pas une surface) qui garde le dernier avis | notifications refusées par la personne ou absentes du bureau : la ligne d'état et le journal, la capacité `[notification]` dite bloquée | pile d'avis dans la couche |
| alerte, boîte de confirmation (`commandes.md` §3.9.2) | 1 | **alerte du système** (`presentation.md` 14.6) : une feuille de sa fenêtre sous macOS (aucune alerte modale de toute l'application) ; sous Windows, les libellés du système (Oui, Non, Annuler, dans la langue du système) tant que l'exécutable n'a pas son manifeste (P8), nos libellés ensuite | Linux (aucune alerte du système), et, sous Windows sans manifeste, toute confirmation qui fait perdre du travail (la boîte du système n'y sait pas choisir son bouton par défaut) : `system_ui.alert.create` rend `absent`, et l'interface ouvre son composant `alert` dans une fenêtre de rôle `Dialog` (notre en-tête, modale pour sa parente) | couche modale, voile au choix du jeu |
| dialogue, fenêtre de réglages, fenêtre flottante, panneau détaché | 1 (une fenêtre) | **fenêtre du système à notre en-tête** (`window.header`, §3.15.6), modale ou non ; son contenu est une racine | — | couche (un écran de jeu) |
| boîte « ouvrir / enregistrer », choix d'un dossier du disque | 1 | boîte du système (§3.15.7) | refus dit, chemin par commande | aucune : un jeu choisit dans ses propres écrans |
| fenêtre de candidats de la saisie, curseur, plein écran | 1 | ceux du système (§3.7) | — | ceux du système |
| glisser-déposer | non cité, donc 1 | glisser-déposer du système sous Windows et macOS (`presentation.md` 14.6 et 14.16 : la source et la cible de nos types), défaut retenu (question 11) | X11 et Wayland : le glisser de l'interface entre nos fenêtres (le passage de routage suit le pointeur ; sous Wayland, aucune position globale : bloqué entre fenêtres et dit), son fantôme dans une fenêtre de la réserve ; vers le bureau : X11 par XDND, Wayland hors de portée | simulé dans la racine |
| barre de défilement | non citée ; elle est dans le contenu | la nôtre, dans le contenu ; sa visibilité suit la préférence de l'ordinateur (DEC-276 (3), `platform.appearance.scrollbars`) | — | la nôtre |
| presse-papiers | 1 | celui du système ; les formats du moteur aussi, sous notre type et en texte : défaut retenu (question 16) | interne au processus là où le système n'accepte pas notre type | celui du système (texte), sur un bureau |
| choisir une police installée sur l'ordinateur | non cité, donc 1 | la fenêtre du système : défaut retenu (question 17), le jour où `editeur.md` en a besoin (`presentation.md` 14.6, ligne « choix d'une police ») | Linux, sans fenêtre du système pour cela : notre liste dans une fenêtre de la réserve | sans objet |
| services de texte du système (correction orthographique, dictionnaire, lecture à voix haute du texte choisi) | non cités, donc 1 | **un manque dit** : nos champs ne les offrent pas en P3b (ils demandent de brancher le champ sur l'interface de texte du système, au-delà de la saisie composée) ; ce n'est pas une question, c'est une suite, notée au §13.1 | — | sans objet |
| barres posées sur la vue 3D (genre `Backdrop`, réglages `ui.overlay_bar.*`) | **aucune** : ce ne sont pas des surfaces qui s'ouvrent, mais des barres **fixes** du panneau de la vue, du contenu de ce panneau, dessinées par-dessus l'image 3D du panneau comme le texte d'un panneau l'est sur son fond | dans le contenu du panneau de la vue | — | idem |
| voile | 3 | **aucun** | — | permis : jeton `scrim`, au choix du jeu |

**La forme unique : ce qu'un composant rend** (DEC-265). Aucun composant n'ouvre lui-même une
fenêtre, un menu du système ou une couche : il **déclare** ce qu'il ouvre, dans sa table
(`ControlSpec::raises` : une petite liste fixe de `RaisedSpec`), et le demande dans son `event` par
`ControlCtxMut::raise(slot, anchor)`. Une demande (`RaisedAsk`) porte, toujours les mêmes champs :

| Champ | Ce qu'il dit |
|-------|--------------|
| propriétaire | l'élément qui ouvre ; sa racine donne le thème, la langue, l'échelle, le joueur, l'hôte |
| **ancre** | un rectangle de l'élément (par défaut le sien), ou un point (le clic droit), ou « centré sur la fenêtre » (une alerte, la palette) ; **jamais une position absolue à l'écran** (EX-26) : la couche du système place à partir de l'ancre (`place_raised`, `presentation.md` 14.5) |
| côtés et alignement | côtés préférés (dessous, puis dessus ; à droite pour un sous-menu), alignement, permission de basculer et de glisser |
| **taille voulue** | celle que mesure le contenu, bornée par un minimum (la largeur de l'ancre, pour une liste), un maximum, et une part au plus de la zone de travail de l'écran de l'ancre (`ui.raised.max_work_share_permille`) ; au-delà, le contenu défile |
| **contenu** | `Menu` (un `MenuModel`), `Alert` (un `AlertModel`), `Notice` (un `NoticeModel`), `Tip` (un `TipModel`), ou `Screen` (un écran compilé de genres inscrits : la liste d'un champ à choix, le sélecteur de couleur, la palette, un dialogue) ; les quatre premiers sont des **modèles en données**, que le système sait montrer lui-même ; le dernier est notre contenu |
| **entrées** | `RaisedKeys::Takes` (la palette, une liste ouverte au clavier : le clavier va au contenu), `Shares` (un champ qui propose : **le texte tapé reste au champ**, qui filtre la liste ; les flèches, Page, Début, Fin, Entrée et Échap vont à la liste) ou `Leaves` (une bulle) ; `pointer_through` (une bulle laisse passer le pointeur) ; `modal` (un dialogue, une alerte) |
| **fermeture** | `CloseRules`, un champ de bits : Échap, appui hors de la **chaîne**, perte du focus vers une fenêtre hors de la chaîne, perte d'activation de l'application, défilement du propriétaire, ancre disparue ou sortie de la vue, ouverture d'une boîte du système ou d'une modale (EX-19, INV-15 de la spec éditeur) ; une liste se ferme aussi par son choix. **La règle de la chaîne** (celle de `presentation.md` 14.5) : la chaîne est la fenêtre propriétaire et tout ce qu'elle a ouvert (une liste, son sous-menu) ; un passage du focus ou un clic **dans** la chaîne n'est ni un appui dehors, ni une perte de focus, ni une perte d'activation : un clic dans une liste ne la ferme pas, même sous macOS où la fenêtre de winit devient fenêtre clé au clic (essai `click_in_list_keeps_it_open`) |

`RaisedSpec` (la part fixe : sorte de contenu, entrées, fermeture, côtés) est une constante de la
table du composant, lue par `ui.control.list` ; `RaisedAsk` ne porte en plus que l'ancre, le
propriétaire et les données du contenu, déjà tenues par l'élément : **aucune allocation à
l'ouverture**, aucun calcul tant que rien ne s'ouvre, et rien du tout au repos. Les composants qui
ouvrent (champ à choix, champ qui propose, bouton à menu, champ de couleur, champ de fichier, bouton de
la palette, toute cible à bulle) n'ont donc **qu'une** façon d'ouvrir, que l'hôte réalise.

**Les deux hôtes, et la règle par racine** (EX-18, Q-19 ; contre `EDT-F32`). Chaque racine a une
entrée `raised_host` (§3.2), posée à son ouverture d'après sa sorte, lisible par `ui.root.get` et
forçable par `ui.root.set` (pour un essai) :

- **`system`** (défaut de toute racine de l'éditeur et d'outil) : un modèle `Menu`, `Alert` ou `Notice`
  va à **la couche du système** de `presentation.md` (module `system_ui`, amendement 14), par ses
  commandes (`system_ui.context_menu.create`, `system_ui.alert.create`, `system_ui.notification.create`)
  et ses demandes (`ContextMenuRequest`, `AlertRequest`, `NotificationRequest`, déclarées dans
  `t3dd_platform`, 14.1) ; elle le montre avec les moyens du système et rend la réponse comme un
  enregistrement de l'interface (`SystemUiAnswer`, avec son origine, §3.7) ; un `Screen` (et un `Tip`,
  sous Linux seulement : DEC-276 (2) a pris les bulles du système sous macOS et Windows) s'ouvre dans **une racine à part** (`RootTarget::Raised`), posée dans une
  fenêtre sans bordure que la couche prend dans **sa** réserve (`system_ui.popup.create`,
  `RaisedWindowRequest`, 14.5), ou dans une fenêtre de rôle `Dialog` à notre en-tête pour un dialogue.
  **Les replis sont à l'interface** (accord, `presentation.md` 14.16 (6)) : quand la couche rend
  `absent` (menu et alerte sous Linux, confirmation qui fait perdre du travail sous Windows sans
  manifeste), l'interface ouvre son menu dans une fenêtre de la réserve et son dialogue dans une
  fenêtre de rôle `Dialog` ; la réponse de son dialogue rejoint la même demande. **Comment, dit
  exactement** (m2 de la conformité ciblée) : (1) la réponse part **par un appel en Rust de l'étape**
  au port que la couche offre (`FallbackAnswerPort::answer`, un trait de `t3dd_platform` réalisé par
  `t3dd_system_ui`, `presentation.md` 14.1 ; froid, hors de l'image), **jamais par une commande** ; (2) elle **reprend l'origine de l'événement** qui a activé le bouton (l'appui, la
  touche ou l'action d'assistance lus dans l'anneau, posés par leur producteur, §3.7) : l'étape ne la
  pose pas elle-même, elle la recopie, et un bouton `person_only` n'est activé que par une origine
  `Person` ; (3) elle rejoint l'accord de `commandes.md` §3.9.2 par **l'identifiant de la demande**
  que `system_ui.alert.create` a rendu avec `absent`, si bien que l'accord n'accepte que la réponse
  d'une alerte qu'il a lui-même créée. Essai `fallback_answer_copies_event_origin` (un clic simulé par
  commande sur le dialogue de repli ne répond rien ; un vrai appui répond, et la réponse porte
  l'origine de cet appui). **Une racine de l'éditeur ne se rabat jamais sur une couche dessinée**
  dans sa fenêtre. Sur un hôte sans fenêtre (essais, CI, agents), un `Screen` s'ouvre dans une racine
  hors écran, qu'on lit et capture par commandes ; les modèles s'y lisent par `ui.raised.list`.
- **`layer`** (défaut d'une racine de jeu) : la **pile de couches** de la racine (ci-dessous), dessinée
  dans son image ; c'est le seul moyen là où il n'y a qu'une surface (plein écran exclusif, console,
  téléphone, casque, export web), et une fenêtre du système posée sur un plein écran le casserait.
  Un jeu en fenêtre sur un bureau prend `layer` par défaut ; `system` en réglage du projet
  (`ui.raised.game_host`) est un défaut retenu sans question (question 18). **Un jeu qui choisit
  `system` sans avoir pris le module `system_ui`** (absent par défaut d'un jeu, `presentation.md`
  14.1) est refusé **à la configuration du projet** (`ui.raised_host_needs_system_ui`, dit par
  `project.module.check`), jamais à l'exécution. En réalité virtuelle, la couche d'un panneau du monde
  (P6b).

La règle est donc écrite, réglable et lisible, racine par racine ; elle ne dépend d'aucun composant
ancêtre (ce que fait Unreal, spec éditeur §17.4, `EDT-F32`), et un écran de jeu montré dans l'éditeur
(la vue d'un jeu, CL-24) garde la règle de **sa** racine. Essais `raised_host_follows_root_rule`,
`editor_root_never_falls_back_to_layer`, `same_component_two_hosts` (la même liste déroulante,
ouverte dans une racine d'éditeur puis dans une racine de jeu, donne la même intention et la même
commande).

**La réserve de fenêtres est celle de la couche du système** (Q-18 ; contre `EDT-F21` ; accord,
`presentation.md` 14.5 et 14.16 (5)). Une réserve unique par processus, `system_ui.popup.pool`
fenêtres sans bordure cachées, avec leur garde (`system_ui.popup.keep_ms` : cachée plus longtemps,
une fenêtre rend sa surface et son fil de présentation), leur borne en octets
(`system_ui.popup.pool_bytes`) et leur préparation d'avance (`system_ui.popup.prewarm`) ; au-delà de
la réserve, une fenêtre neuve se crée, comptée par la couche (`raised_created_beyond_pool`). Sous
Wayland, une fenêtre ne se cache pas : la réserve y vaut zéro (dit par la couche). L'interface ne
crée, ne cache et ne compte aucune fenêtre : elle demande (`system_ui.popup.create`, `.destroy`) et
pose sa racine dans la fenêtre rendue. **Ce qui est à l'interface, et le « zéro allocation à la
seconde ouverture » sur l'hôte `system`** (M3) :
- **la racine vit avec sa fenêtre de la réserve** : à la première prise d'une fenêtre, l'interface y
  ouvre une racine (`RootTarget::Raised`) et la garde tant que la couche garde la fenêtre (elle
  l'apprend par `RaisedClosed` avec la cause `CloseCause::Reclaimed`, que `presentation.md` 14.1
  déclare : la réserve a repris la fenêtre, cachée plus de `system_ui.popup.keep_ms` ou la borne
  `system_ui.popup.pool_bytes` atteinte ; ou `WindowLost`) ; ouvrir une liste n'y **projette que
  l'écran**, aux colonnes gardées par empreinte (§3.2), et la fermer détruit l'écran, **pas la
  racine** ; une racine de la réserve qui change d'ouvreuse reprend seulement ses entrées (thème,
  langue, échelle, joueur) ;
- **son instantané de choix est borné** à la plus grande surface qu'elle peut montrer
  (`ui.raised.max_work_share_permille` de la zone de travail du plus grand écran connu), pas au plus
  grand écran entier, et son tableau d'instances à `ui.raised.instances_initial` ;
- **les rangées résolues d'un menu du clic droit** (`NativeMenuRows`, libellés déjà dans la langue)
  sont écrites dans une **réserve de rangées** de taille fixe (`ui.menu.resolved_bytes`), faite à
  l'installation, réemployée à chaque ouverture ; un menu plus long que la réserve est refusé et dit
  (`ui.menu_too_long`), jamais coupé en silence ;
- **une ouverture à une autre taille** : la couche recrée alors la chaîne d'images de la fenêtre hors
  de l'image (`presentation.md` 14.5) ; l'interface n'alloue rien de plus (sa racine se remet en page
  dans le rectangle neuf), mais la première image de la liste peut venir une image plus tard : c'est
  dit, compté (`ui.raised_late_first_image`) et mesuré par le scénario « ouvrir des listes de tailles
  différentes » de `bench/interface-charge` et par B11 (`bench/surgissantes` de `presentation.md`) ;
- essais : `ui_stage_allocates_nothing` joué **aussi sur l'hôte `system`**, par le pont d'essai qui joue
  la couche (une liste ouverte, fermée, rouverte, à la même taille puis à une autre :
  zéro allocation de l'interface à la seconde ouverture) ; `raised_root_lives_with_its_pool_window`.

**La place à l'écran.** L'interface calcule la taille voulue (mesure du contenu, bornes ci-dessus) et
remet à la couche **l'ancre, les côtés, l'alignement et les permissions de basculer et de glisser**,
pas une position ; **la fonction de placement est une seule, `place_raised` de `t3dd_platform`**
(`presentation.md` 14.5 ; elle remplace le `place_floating` des passes d'avant), que la couche emploie
pour l'hôte `system` (dans la zone de travail de l'écran qui contient le centre de l'ancre, bascule,
glisse) et que l'hôte `layer` appelle aussi, avec la racine pour seule zone. **Sous Wayland**, winit
0.30.13 n'offre pas la surgissante du système et garde l'objet de surface : la voie suit la question
16 de `presentation.md` (sa recommandation : l'éditeur par XWayland, où tout ce qui précède vaut) ;
l'affirmation des passes d'avant (« sous Wayland, le compositeur place ») est retirée. Le rectangle
obtenu revient (`RaisedWindowPlaced` : rectangle, côté, écran, échelle), et la racine se met en page
dedans (une image). Elle prend l'échelle de **son** écran (EX-23).

**Le focus et le clavier** (EX-19). Une fenêtre de la ligne 2 est **montrée sans activation**, et les
touches arrivent à la fenêtre qui a le focus, l'ouvreuse : la portée du propriétaire prend les touches
que le contenu demande tant qu'il est ouvert (toutes pour `Takes` ; les touches de navigation et
Entrée et Échap pour `Shares`, le texte restant au champ qui propose), le passage de routage les donne à
l'interface, et l'étape les remet à la racine ouverte, à son focus. **Sous macOS, la fenêtre sans
bordure de winit devient pourtant fenêtre clé au clic** (winit 0.30.13 répond toujours « oui »,
relevé par la troisième conformité et par `presentation.md` 14.5 ; l'affirmation des passes d'avant,
« macOS refuse », est retirée) : la règle de la chaîne (ci-dessus, `CloseRules`) fait que ce passage
n'est pas une perte de focus, et les touches qui arrivent alors à la fenêtre de la liste sont routées
de même. Un menu du système tient le clavier lui-même. À la fermeture, le focus revient à l'élément
qui a ouvert (charte §4.12).

**La fermeture.** Les règles du `CloseRules`, avec la règle de la chaîne ; ce qui vient du système
(perte d'activation de l'application, ouverture d'une boîte du système, fenêtre propriétaire déplacée,
réduite ou fermée) arrive par les événements de la couche (`system_ui.app_activation_changed`,
`system_ui.os_box_opened`, `window.moved`, `window.visibility_changed`, `window.destroyed`,
`presentation.md` 14.6) ; un appui dans une autre de nos fenêtres hors de la chaîne arrive à sa racine,
qui ferme ce qui ne la contient pas. Échap ferme la plus haute ; un sous-menu se ferme avec son parent.

**La modalité** (EX-21, Q-20 ; contre `EDT-F24`). Une alerte ou un dialogue modal **ne fait tourner
aucune boucle imbriquée** et n'arrête ni l'étape d'interface, ni la simulation, ni le rendu des autres
fenêtres : la fenêtre bloquée l'est **par le système** là où il le fait (`presentation.md` 14.2 :
propriétaire désactivée sous Windows, feuille sous macOS, transitoire et modale sous X11 ; sous Wayland,
le compositeur ne le sait pas et seule notre porte la tient), et, dans le monde d'interface, sa racine
publie « bloquée » dans sa main : le passage de routage lui donne tout et l'étape le jette (compté), le jeu
n'en reçoit rien. Essai `modal_keeps_engine_and_other_windows_running`.

**Les notifications** (Q-23 ; contre `EDT-F22`). Un avis est un `NoticeModel` : niveau (information,
réussite, avertissement, erreur), titre et corps par clés de texte et arguments, une action
facultative (une `CommandRef` et son libellé), l'avis qu'il remplace, et **la session qui l'a posé**
(un mot). Dans l'éditeur, il va **au système** par `system_ui.notification.create` (le système gère
le « ne pas déranger », le regroupement, l'historique), pour les niveaux de `ui.notice.system_levels`
(défaut : tous, DEC-275), et la ligne d'état de l'éditeur (un panneau de `editeur.md`, lisant
`ui.notice.list`) garde le dernier : rien ne flotte dans la fenêtre. **Toucher la notification**
arrive comme `NotificationActivated`, d'origine `Person` pour le toucher, et **son action joue sous la
session qui a posé l'avis** (§3.7, règle 2) : une personne qui touche un avis posé par un agent ne lui
prête pas ses droits (essai `notice_action_keeps_poster_session`). Là où la personne a refusé les
notifications ou où le bureau n'en a pas, la couche le dit (`NotificationRefused`), la ligne d'état et
le journal restent, et `ui.status` le dit ; ce que fait l'éditeur pendant le développement (paquet,
inscription) est la question 15 de `presentation.md`. Dans un jeu, les avis s'empilent dans la couche
(`ui.notice.max`, `ui.notice.duration_ms`, demande datée).

**Les alertes.** Un `AlertModel` : message et détail (clés et arguments), boutons (libellé, rôle :
par défaut, annuler, destructeur), la marque « ne peut pas être annulée » et ce qui sera perdu pour
une confirmation de `commandes.md`, et `person_only` pour une confirmation qui fait perdre du travail.
Dans l'éditeur, l'alerte du système par `system_ui.alert.create` (`AlertRequest`) ; libellés : sous
macOS, nos messages dans la langue de l'éditeur (contre `EDT-F30`) ; sous Windows, ceux du système
tant que l'exécutable n'a pas son manifeste (P8, `presentation.md` 14.13). **Aucune commande ne
répond une alerte** (`presentation.md` 14.6 : un agent la lit par `system_ui.alert.list` et
`.wait`, et peut l'annuler par `system_ui.alert.destroy`, ce qui répond le choix qui ne perd rien, avec
l'origine `Session`) ; la réponse d'une personne arrive comme `AlertAnswered`, d'origine `Person`.
**Une confirmation qui fait perdre du travail** (DEC-270, DEC-274 ; M2) :
- **le bouton par défaut**, celui qu'Entrée choisit, est **toujours « Annuler »** (le choix qui ne perd
  rien) ; le bouton qui approuve porte le rôle destructeur ; la couche refuse une alerte `person_only`
  dont le défaut serait destructeur (`system_ui.alert_destructive_default`), et la rend `absent` là où
  le système ne sait pas choisir son défaut (Windows sans manifeste) ;
- **dans le dialogue de repli de l'interface** (Linux, Windows sans manifeste, consoles), le **focus
  s'ouvre sur « Annuler »**, et le bouton qui approuve, `person_only`, **ne s'arme qu'après
  `ui.alert.arm_delay_ms`** : pendant ce délai, aucun appui, aucune touche ne l'active (il se montre
  grisé, avec sa raison dans sa bulle) ; Échap, la croix, la fenêtre parente fermée répondent
  « Annuler » ;
- le délai d'armement n'existe pas dans l'alerte du système (macOS) : il y est remplacé par le défaut
  « Annuler », qu'une touche Entrée en route choisit sans rien perdre ; **pour un clic de souris déjà
  en route** (m1 de la conformité ciblée ; accord avec `presentation.md` 14.6) : un bouton d'AppKit
  n'agit que sur un appui et un relâché faits tous deux sur lui, donc un appui commencé avant la
  feuille ne la répond pas `[à vérifier au lot]`, et la couche n'ouvre pas une feuille `person_only`
  pendant qu'un bouton de la souris est tenu ; **limite dite** : un appui commencé dans les premiers
  instants où la feuille paraît n'est pas couvert ; si l'essai de la couche
  (`macos_sheet_ignores_a_press_begun_before_it`) le montre, l'alerte `person_only` prend sous macOS
  notre dialogue (`absent`), qui a son délai ;
- **une alerte `person_only` ne passe jamais par `zenity`** sous Linux (sa question met « OK » par
  défaut ; `presentation.md` 14.6, m-P1) : la couche rend `absent`, et notre dialogue s'ouvre ;
- essais `enter_never_approves_loses_work` (une confirmation s'ouvre à cause d'un agent pendant que la
  personne tape ; une rafale de touches avec Entrée : rien n'est perdu, la confirmation répond
  « Annuler » ou reste ouverte), `approve_button_arms_after_delay`, `person_only_dialog_opens_on_cancel`.
Jeu : le composant `alert` dans la couche, mêmes règles.

**Les bulles d'aide** (charte §4.14, Q-21). Le comportement ne change pas : une seule par fenêtre ;
elle s'ouvre après `ui.tooltip.delay_ms` (demande d'image datée, aucune image avant), laisse
`ui.tooltip.grace_ms` au pointeur pour la traverser, se ferme à Échap, au défilement et dès qu'une
autre cible à bulle est atteinte ; un élément **refusé** garde sa bulle (`Availability::Refused`, qui
dit quoi activer, charte règle 9) ; un élément **inerte** n'en a pas. Où elle s'ouvre : **tranché par
le mainteneur (DEC-276 (2), question 14), contre notre recommandation : la bulle du système sous macOS
et Windows**, réglage `ui.tooltip.host` à `system` (le texte du `TipModel` mis à plat : le nom,
l'explication, le raccourci écrit en texte, la raison d'un refus ; sous Windows un titre et quelques
lignes, sous macOS du texte seul ; servie par le lot `fenetre-bulles-systeme` de `presentation.md`,
ferme, avec le dossier de son `unsafe`, 14.18) ; **sous Linux, qui n'en a pas, la nôtre**
(`own_window` : notre `TipModel` dans une fenêtre de rôle `Tip` de la couche du système, qui ne prend
ni l'activation ni le pointeur, `presentation.md` 14.5 ; ou celle du bureau si sa question 19 prend la
boîte à outils). Le réglage garde ses deux valeurs (la personne peut prendre `own_window` partout) ;
son défaut suit la plateforme, par une règle lue au démarrage (le défaut d'un réglage de
`reglages.md` peut être une règle, comme `system_ui.popup.pool_bytes` ; DEC-105 ; m4). C'est le
**seul** réglage du choix des bulles (accord, 14.16). **Avec la bulle du système, nos réglages de
bulle ne s'appliquent pas tous** (M7 de la seconde conformité ciblée) : sous Windows, le délai
d'ouverture et la durée se posent sur le contrôle de bulles du système ; sous macOS, délai, grâce,
décalage et longueur sont ceux du système `[à vérifier au lot fenetre-bulles-systeme]` ; une écriture
d'un réglage sans effet le dit dans sa réponse (REG-14, « sans effet avec `ui.tooltip.host = system` »),
et l'essai `tooltip_opens_after_delay_without_images_before` ne vaut que pour `own_window`. **D'ici le
lot `fenetre-bulles-systeme`**, aucune bulle sous macOS et Windows dans l'éditeur du moteur, comme dans
l'aperçu (DEC-276) : la capacité `[tooltip]` est **bloquée et dite** dans `ui.status` (DEC-142), et la
raison d'un contrôle grisé, que la bulle porte d'habitude, se lit par `ui.element.get`.

**Le modèle de menu unique** (`MenuModel`). Des rangées en données (commande, coche, choix exclusif,
sous-menu, titre de groupe, séparateur), dont le libellé, l'aide, le raccourci (lu de la table des
raccourcis), la **grisure avec sa raison** (lue de la disponibilité de la commande, `commandes.md`
§3.10) et la **marque « ne peut pas être annulée »** de sa commande (§3.5) viennent du registre. Le
menu de l'application (§3.15.6), le menu du clic droit et les menus sous un bouton du système, et le
menu dessiné (jeu, repli de Linux) lisent le même modèle, résolu en rangées prêtes à montrer
(`NativeMenuRows`, §3.21) pour le système : **une seule définition** (charte EX-31). Le menu du système
ne montre pas la bulle d'une rangée grisée : sa raison se lit par `ui.menu.get`, et la rangée garde sa
marque dans son libellé.

**L'hôte des jeux : la pile de couches.** Dans une racine `layer`, ce qui s'ouvre est une sous-racine
avec sa couche, au-dessus de l'arbre principal, dans l'ordre d'une pile (`LayerStack`, au plus
`ui.raised.max_depth`) :

- **placement** (`place_raised` de `t3dd_platform`, la seule fonction de placement, avec la racine
  pour zone) : l'ancre, les côtés préférés et l'alignement ; elle retourne la couche de l'autre côté
  quand la place manque, la glisse pour qu'elle reste dans la racine, borne sa hauteur et la fait
  défiler dedans ; appelée à la mise en page, sans allocation ;
- **fermeture légère** : un appui hors des couches non modales les ferme (de la plus haute à celle qui
  contient l'appui) ; Échap ferme la plus haute ; un défilement ferme les bulles ; une couche modale
  garde le focus en boucle (piège de focus, charte §4.12) et pose un voile si le jeu le demande
  (jeton `scrim`) ;
- **focus** : une couche prend le focus du joueur qui l'a ouverte et le rend à l'ouvrant ;
- **les avis** s'empilent (`ui.notice.max`), chacun avec sa durée et son statut (jetons de statut,
  l'encre seule).

Essais : `overlay_flips_when_no_room`, `overlay_scrolls_when_too_tall`, `escape_closes_topmost_overlay`,
`modal_traps_focus_and_returns_it` (hôte `layer`) ; `system_context_menu_from_menu_model`,
`list_opens_in_borderless_window_beyond_owner`, `notice_goes_to_system`, `alert_answer_is_a_person_record`,
`no_scrim_in_editor`, `raised_closes_on_app_deactivation`, `click_in_list_keeps_it_open`,
`combo_text_stays_in_field`, `notice_action_keeps_poster_session`, `command_written_answer_is_session`,
`enter_never_approves_loses_work`, `raised_root_lives_with_its_pool_window` (hôte `system`, par un pont
d'essai qui joue la couche du système) ; `game_system_host_refused_without_system_ui`.

#### 3.15.6 Le menu de l'application est celui du système ; l'en-tête des fenêtres de l'éditeur

**La règle** (consigne du mainteneur, dite deux fois le 2026-11-30 : « attention on a un menu de
l'OS », « attention au header de l'app le menu doit etre native ») : le menu de l'application est
**le menu natif du système**, et **ce système d'interface ne dessine jamais de barre de menus** ;
« sur chaque système » est la **lecture de l'agent qui conduit, consignée en DEC-272, à confirmer par
le mainteneur** (DEC-272 : « que le mainteneur corrigera s'il voulait moins »), et elle remplace la
phrase de `P3b-premier-editeur.md` qui laissait les menus « dans la ligne haute de la fenêtre » sous
Windows et Linux. Le registre des rôles n'a pas de rôle « barre de menus » : aucun composant ne peut en
dessiner une. Le menu du clic droit et les menus sous un bouton sont aussi ceux du système (DEC-275,
§3.15.5), sur le même modèle.

**Ce que fait ce design : il déclare.** Le menu de l'application est un `MenuModel` de portée
« application » : des titres (Fichier, Édition…, par clés de texte), leurs rangées (commande, coche,
choix exclusif, un niveau de sous-menu, séparateur, titre de groupe), le raccourci de chaque rangée
(lu de la table des raccourcis, §3.7), et son état (coché, grisé avec sa raison, caché quand son
module est éteint). Chaque rangée a un **identifiant stable** et est liée à une **commande** (parité :
`app_menu_rows_resolve_commands`). Quand l'état change (une commande devient disponible, une coche
bascule, la langue change, un module s'éteint), l'étape calcule une **différence** (rangées changées
seulement) et la remet au pont par une file sans attente ; aucune reconstruction du menu entier, aucune
écriture quand rien ne change. Quand la personne choisit une rangée, le pont écrit un enregistrement
« rangée de menu choisie » (identifiant) dans l'anneau du fil principal, que le passage de routage donne toujours à l'interface ; l'étape le résout en **la même
commande** qu'un raccourci, un bouton ou un agent : un seul chemin.

**Où vit le pont : `presentation.md`** (module `window`, qui possède le fil principal, les fenêtres
natives et les crates-frontière de chaque système). Ce n'est ni ce design (qui ne nomme aucun type
natif) ni `editeur.md` (qui écrit seulement **le contenu** des menus de l'éditeur, en données). Un jeu
peut déclarer un menu d'application de la même façon (rare : un jeu en plein écran n'en a pas). La
demande exacte est la 23 du §13.5, acceptée par `presentation.md` 14.4, qui **possède** ce pont, plateforme
par plateforme (la table ci-dessous est l'état de la passe précédente, gardé pour ce que l'interface en
attend ; ce qui y est dit des bibliothèques et des appels natifs relève de `presentation.md` 14.4 et
14.10, et l'emporte) :

| Système | Menu natif | Ce que le pont fait | Ce qui reste à vérifier ou à mesurer |
|---------|------------|---------------------|--------------------------------------|
| macOS | la barre de menus du système (`NSMenu` de l'application) | crée et met à jour les menus et rangées sur le fil principal ; le **menu de l'application** (À propos, Réglages, Masquer, Quitter) et les menus Fenêtre et Aide aux places que le système attend ; chaque rangée porte son équivalent clavier, et **l'accord d'une rangée du menu est servi par le menu** (la table des raccourcis le marque « servi par le système » pour qu'il ne parte pas deux fois) ; l'aide d'une rangée devient sa bulle du système | `[à vérifier]` : l'ordre dans lequel AppKit sert un équivalent clavier avant que la vue de winit reçoive la touche |
| Windows | **sous un en-tête à nous, la barre de menus de la fenêtre n'a plus de place native** (`presentation.md` 14.4) : la forme retenue suit sa question 13 (où se fondent les questions 3 et 10 de ce design) | celui de `presentation.md` 14.4 | la barre de menus de Win32, si la réponse la garde, ne suit pas le thème sombre par une interface documentée : le défaut est de la laisser claire (question 3, fondue) ; les menus de Win32 n'ont pas de bulle pour une rangée grisée : sa raison se lit par `ui.menu.get` ; les touches d'accès (Alt + lettre soulignée) sont à décider par `editeur.md` |
| Linux | le menu global du bureau là où il existe (KDE Plasma), selon la question 13 de `presentation.md` | celui de `presentation.md` 14.4 | **GNOME n'a pas de menu global** : sa question 13 (et 19) traite ce cas ; la capacité `[app_menu]` est dite bloquée tant qu'aucune voie n'est prise |
| iOS, iPadOS | menu du système d'iPadOS (barre de menus avec clavier, `UIMenuBuilder`) | même modèle | `[à vérifier]` ; P8 au plus tôt |
| Android, consoles | aucun menu d'application | — | sans objet |
| sans fenêtre | aucun | le modèle se lit et se joue par commandes (`ui.menu.get`, `ui.menu.choose`) | — |

**La bibliothèque des menus** (`muda`, et ses appels marqués `unsafe` pour un menu ouvert en un point)
est choisie et justifiée par `presentation.md` (14.6, 14.10, 14.11) ; ce design n'en dit rien de plus.

**L'en-tête des fenêtres de l'éditeur** (DEC-275 : « pour les window on gere nous meme le header je
veux pas la barre de header native idem que l'app principal »). **Chaque** fenêtre de l'éditeur, la
principale comprise (réglages, dialogue, fenêtre flottante, panneau détaché), est une fenêtre du
système **sans bande de titre du système**, dont l'en-tête est dessiné par nous avec l'apparence de
l'éditeur web, et qu'on déplace en tirant cet en-tête. La passe précédente gardait la barre de titre
du système sous Windows et Linux : c'était contraire à DEC-275, c'est retiré. Ce que fait ce socle :

- **une seule écriture de l'en-tête** : le genre `window.header` (un composé de `editeur.md`), le même
  pour toutes les fenêtres d'une plateforme (EX-15) ; sa hauteur est le jeton `ui.metric.<densité>.title_bar`
  (40 points en densité confortable, charte §2.7), qui sert donc à toutes les fenêtres de l'éditeur ;
- **des zones déclarées, une carte publiée** (accord, `presentation.md` 14.3 et 14.16 (4)) :
  `Interaction.window_part` dit qu'un élément est une zone que l'on tire (`Drag` : le titre, les vides
  de l'en-tête, la bande d'onglets d'un panneau détaché), un bouton réduire, agrandir ou fermer
  (`Minimize`, `Maximize`, `Close`), ou la zone qui ouvre le menu de la fenêtre (`SystemMenu`) ; un
  bouton, un onglet, un champ posés dans l'en-tête restent `Content`. **À chaque mise en page qui
  change ces zones** (et seulement alors : rien au repos), l'interface **publie** la carte de la
  fenêtre (`WindowPartMap`, une liste bornée de rectangles en pixels et de leur genre) dans sa case
  (`WindowPartWriter::publish`, qui remplit en place une des `system_ui.header.map_slots` cartes
  réservées à la création de la fenêtre : aucune allocation en régime établi, redimensionnement
  compris, `presentation.md` 14.3) ; elle en est **le seul écrivain**, le fil principal le seul lecteur,
  et c'est la couche du système qui la sert au système, au moment où il la demande (`presentation.md`
  14.3 : déplacer, agrandir au double clic selon la préférence de la personne, ouvrir le menu de la
  fenêtre, ancrer aux bords, et sous Windows 11 montrer les dispositions au survol du bouton agrandir,
  EX-16). Aucune commande n'écrit la carte (`system_ui.header.get` la lit) ; aucun état n'est réglé à
  chaque mouvement de souris (contre `EDT-F19`). Le trait `WindowPartSource` et sa fonction `part_at`
  des passes d'avant sont retirés : la carte découple le fil principal de la grille de choix. Une carte
  plus longue que `system_ui.header.zones_max` est refusée à la publication (la précédente reste) et
  l'interface le dit (`ui.header_map_too_long`) ;
- **les boutons de fenêtre** : sous macOS, ce sont ceux du système, posés par lui dans notre en-tête ;
  leur rectangle se lit par `window.get` (`system_buttons_px`) pour que notre mise en page les évite.
  **Sous Windows et sous Linux, qui les dessine dépend de la question 12 de `presentation.md`** (les
  vrais boutons de Windows à travers une zone transparente de notre image ; nos boutons à l'image de
  ceux du système ; nos boutons à l'image de l'éditeur web ; sous Linux, la boîte à outils du bureau,
  sa question 19) : là où nous les dessinons, c'est le genre `window.button`, dans l'ordre et avec la
  présence que règle le bureau, et sa zone est déclarée dans la carte, ce qui garde au système le sens
  de chaque bouton. Où va la barre de menus de Windows et de Linux sous un en-tête à nous est la
  question 13 de `presentation.md` (où les questions 3 et 10 de ce design se fondent) : ce design la
  suit, et si la réponse pose des mots de menu dans l'en-tête, il lui faut un rôle de plus, par
  amendement (la conformité l'a relevé).

Ce que l'en-tête place à côté du titre (projet, scène, lecture du moteur) est à `editeur.md`. Un jeu
en fenêtre garde le cadre du système par défaut ; un jeu en plein écran n'a pas d'en-tête. Essais
`header_map_published_only_on_change` (au repos, aucune publication ; un redimensionnement, au plus
une par image de l'interface), `window_header_drags_and_keeps_system_buttons` (une fois par plateforme
de bureau, avec la couche de `presentation.md`, qui tient aussi `window_part_map_never_reads_torn`).

#### 3.15.7 Les boîtes de fichiers du système : ouvrir, enregistrer, choisir un dossier

**La règle** (le mainteneur, le 2026-11-30 : ce que le système offre déjà ne se redessine pas ; la
même veine que DEC-272) : ouvrir un projet ou un fichier, enregistrer sous un nom, importer, exporter,
choisir un dossier **sur le disque**, c'est la **boîte de fichiers du système**, jamais une boîte
dessinée par nous. Le sélecteur de dossiers en colonnes de l'éditeur web existe parce qu'un navigateur
n'en offre pas (une limite du web, T3D-3) : il ne se transpose pas.

**Ce qui reste dessiné par nous**, parce que ce n'est pas une boîte du système : choisir **dans le
projet** (un asset pour un champ de fichier, un dossier du projet pour y ranger), c'est le navigateur
de contenu et le champ de fichier, qui montrent les assets du projet avec leurs vignettes, leurs
sortes et leurs filtres, ce que la boîte du système ne sait pas faire ; c'est ce que G2 devient (§3.15).
Quand ce choix s'ouvre par-dessus le contenu (depuis un champ de fichier), il s'ouvre dans une
fenêtre du système sans bordure (§3.15.5, ligne 2), jamais dessiné flottant dans la fenêtre.
Un jeu n'ouvre pas de boîte de fichiers : ses parties enregistrées se choisissent dans ses propres
écrans.

**Ce que fait ce design : il demande, et garde l'action à jouer.** La boîte est à la couche du système
(`presentation.md` 14.6 et 14.7, demande 24 acceptée) : sa demande `FileDialogRequest`, ses commandes
`system_ui.file_dialog.create`, `.wait`, `.destroy`. **`ui.file_dialog.open` est retirée** (accord,
14.16 (2)). Quand un élément de l'interface ouvre une boîte (la rangée « Ouvrir… » d'un menu, un
bouton « Importer »), l'interface appelle `system_ui.file_dialog.create` (genre, fenêtre parente, titre
déjà dans la langue, filtres, dossier de départ, nom proposé) et garde, **par l'identifiant de la
demande**, l'action à jouer à la réponse (par exemple `project.open` avec le chemin) et **la session
qui l'a ouverte** (un mot) ; la boîte s'ouvre ; **l'image continue** (aucune attente sur le fil de
l'image, D13) ; la réponse revient comme un enregistrement de l'interface (`FilesChosen`, les chemins
dans son anneau de texte ; `FileDialogCancelled`), et l'étape joue l'action **sous la session qui a
ouvert la boîte** : son auteur, ses portées (§3.7, règle 2). Si la personne l'a ouverte (un menu, un
bouton), l'action joue sous la session de l'interface ; si une session l'a ouverte (un agent qui a
cliqué « Importer » par `ui.element.activate`), sous ses droits à elle, même si c'est une personne qui
a choisi le fichier : un agent ne gagne aucun droit par ce chemin. Essai
`file_dialog_reply_keeps_caller_author`. Un agent qui veut seulement un chemin appelle
`system_ui.file_dialog.create` et `.wait` lui-même ; aucune action de l'interface n'est alors jouée. Un
agent n'a pas besoin de la boîte pour ouvrir un projet : il appelle `project.open` avec un chemin.

**Comment la couche l'ouvre** (`presentation.md` 14.6, 14.7 ; ce design n'en décide rien) : sous macOS,
le panneau d'AppKit en feuille de la fenêtre, par `rfd` ; sous Windows, la boîte commune du système par
`rfd`, **sur le fil `t3dd-os-dialog` de la couche** (créé par l'ordonnanceur, une boîte à la fois par
parente) ; sous Linux, **le portail du bureau par `ashpd`, sans `libdbus-1`**, et `zenity` lancé comme
programme en repli. Les affirmations des passes d'avant (le fil propre de `rfd` sous Windows, `rfd` et
la bibliothèque D-Bus du système sous Linux « rangée » par analogie avec `libudev`) sont **retirées** :
étendre l'exception de licence de DEC-251 n'appartient pas à un agent, et la voie en Rust pur existe.
iPadOS, iOS et Android : le sélecteur de documents du système, plus tard (P8). Consoles et hôte sans
fenêtre : la capacité `[file_dialog]` est absente et dite ; un chemin se donne par commande.

**Aucune question au mainteneur sur ce point** : il a déjà tranché (ce que le système offre ne se
redessine pas) ; ce qui reste est technique et appartient à `presentation.md`.

