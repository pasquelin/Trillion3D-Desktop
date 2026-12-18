# interface-de-jeu — 3.15 Ce qu'il faut aux grands composants (partie 1/3)
Index : [interface-de-jeu.md](001-interface-de-jeu-sommaire-et-validation.md)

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

