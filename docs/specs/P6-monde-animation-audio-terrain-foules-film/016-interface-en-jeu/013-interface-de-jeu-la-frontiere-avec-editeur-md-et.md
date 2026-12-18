# interface-de-jeu — 3.16 La frontière avec `editeur.md`, et le code de l'éditeur (l'aperçu d'alors) … 3.22 Ce qui se partage entre fils, sans verrou, sans `unsafe`, sans allocation (partie 1/2)
Index : [interface-de-jeu.md](001-interface-de-jeu-sommaire-et-validation.md)

### 3.16 La frontière avec `editeur.md`, et le code de l'éditeur (l'aperçu d'alors)

*(Accord du 2026-12-03, §15.)* Le code de l'aperçu (`examples/p2-apercu`) n'est plus jetable : il est devenu
l'éditeur du moteur, qui reçoit son design `editeur.md` et se fusionne par lots relus (décision du mainteneur,
questionnaire du 2026-12-03). **Le rapport entre les composants de l'éditeur et ceux de ce design se tranche
dans `editeur.md`**, pas ici. La table « Ce que devient le code de l'aperçu », plus bas, a été écrite quand
l'aperçu devait être remplacé : elle reste l'inventaire relu à `ef428199` et la proposition de ce design, que
`editeur.md` prend ou écarte.

**Ce que ce design fixe, ce qu'il laisse.**

| Ce design (`interface-de-jeu.md`, `t3dd_ui*`) | `editeur.md` (`t3dd_editor`, et la crate des composants : **un paquet à part**, employé par l'éditeur et offert à ce que l'on fabrique avec le moteur, module choisi par le projet, DEC-101 ; réglé par DEC-277, §13.11 ; son nom et son design sont à `editeur.md`) |
|-----------------------------------------------|------------------------------------------------------------------------|
| le contrat d'un composant, le registre des rôles, le contrôle « une seule écriture » | chaque composant : bouton, champ de texte, champ numérique, vecteur, couleur, fichier, curseur, choix, menu (dessiné pour un jeu et le repli de Linux), onglets, sections, ligne de propriété, ligne d'arbre, table, barre d'outils, état vide, avis d'un jeu, bulle, contenu d'un dialogue et d'une alerte à nous, en-tête de fenêtre (`window.header`) et bouton de fenêtre (`window.button`), contenu de la fenêtre de réglages ; et les grands G1 à G7 |
| les six mécanismes des grands (§3.15) | l'usage qu'en fait chaque grand ; la coloration du code, l'évaluation des courbes, le modèle du graphe |
| le modèle d'écran, la mise en page, le texte, les entrées et leur origine, le focus, les raccourcis (le mécanisme), le dessin, la couche gardée, ce qui s'ouvre par-dessus le contenu (la forme unique et ses deux hôtes), les zones de l'en-tête, l'accessibilité, les jetons (le mécanisme et les défauts de la charte) | les panneaux, la disposition ancrable et sa mémoire, les rails, les zones, les fenêtres détachées et les fenêtres que l'éditeur ouvre (réglages, dialogues : leur contenu, modales ou non), la ligne d'état qui garde le dernier avis, les raccourcis par défaut, le contenu des menus de l'application (en données ; le pont natif est à `presentation.md`), les menus de l'éditeur, le jeu d'icônes, les thèmes à fort contraste (valeurs), les formulaires tirés des schémas (réflexion, réglages) |
| les commandes `ui.*` et les réglages `ui.*` | les commandes de l'éditeur (`editor.*`) et ses réglages |

**Ce que devient le code de l'aperçu** (`examples/p2-apercu`, relu le 2026-11-30 sur la branche
`apercu/premiere-fenetre` à sa tête `ef428199`, celle dont le mainteneur a accepté la base (DEC-265,
au commit `6097f23a`), qui contient toute la branche des composants `apercu/texte` jusqu'à sa tête
`dfc3c7a9` ; les fichiers des composants sont sous `src/widgets/`, les autres sous `src/`). « Gardé » :
la logique passe telle quelle, sous nos types ; « adapté » : la logique reste, son branchement change ;
« réécrit » : la fonction reste, le code change ; « hors de ce design » : un autre design le reprend.
Pour chaque composant, **le dessin et la place sont réécrits** dans tous les cas : seuls son
comportement, son état et ses essais passent.

| Code de l'aperçu | Devient | Où | Pourquoi |
|------------------|---------|----|----------|
| la forme commune d'un composant (`widgets.rs` : état dans le composant, `event` → intention, `draw`) | **gardée**, c'est le contrat du §3.5 ; `draw(rect)` devient `paint(Painter)` et `measure` | `t3dd_ui::control` | la forme a été éprouvée par une cinquantaine de composants et 157 essais verts (inventaire, `dfc3c7a9`) |
| `Intent`, `Cursor`, `Mods`, `Key` | **gardés** (`Intent` gagne `Paste`, `DragStarted`, `Dropped`, les intentions propres) | `t3dd_ui::control`, `t3dd_ui::input` | mêmes notions |
| `Event` (pixels, clavier, texte, `Tick`) | **adapté** : `UiEvent` lu de la boîte d'arrivée, positions en points de la racine, joueur, appareil, heure ; `Tick` remplacé par les minuteries datées | `t3dd_ui::input` | l'heure vient des enregistrements ; aucune image pour le temps qui passe |
| `Rect` | **adapté** : le rectangle de `t3dd_math` (s'il manque, demandé à `core.md`, §13.5) | — | les maths viennent de `t3dd_math` (DEC-072) |
| `Look` (dans `widgets.rs` : une structure de valeurs de style passée à chaque dessin) | **réécrit** : les jetons du §3.9 (réglages), résolus en palette et en gabarits ; **ses valeurs restent les défauts** | `t3dd_ui::theme`, réglages `ui.theme.*`, `ui.metric.*` | rien en dur ; un thème change sans repeindre |
| `theme.rs`, et les constantes « Default (setting) » des composants | **réécrit en réglages**, valeurs gardées | idem | DEC-236 |
| `Small` (texte sur la pile pour un nombre) | **gardé** | `t3dd_ui_text` | aucune allocation pour un nombre affiché |
| comportements des petits et moyens composants, sous `widgets/` : `button`, `chip` (pastille et étiquette), `tick`, `choice`, `palette`, `crumbs`, `progress`, `empty`, `section`, `property`, `setting`, `select`, `menu_button`, `combo` (champ qui propose), `asset`, `color`, `number`, `vector`, `slider` (et sa plage à deux poignées), `tabs` (onglets, et la liste de pages à deux niveaux), `sash`, `toolbar`, `tile`, `tree` (la rangée), `field`, `capture` (capture d'un raccourci), `browser_bar` (barre d'une collection), `category` (panneau à catégories cherché), `form` (formulaire tiré d'un schéma), `model` (choix d'un modèle), `monitor` (cadre d'un moniteur), `name` (nom d'un document et sa marque « non enregistré »), `waiting` (groupe grisé avec sa raison) | **gardés** pour leur `event` et leur état ; **dessin réécrit** en appels au `Painter` (boîtes, texte, icônes, traits) ; **placement réécrit** : le rectangle donné à la main devient des `LayoutRules` et une `measure` ; deux gestes que la charte rapporte à l'app de référence sont **signalés à la porte** (question 6) : glisser la valeur sur le champ numérique lui-même (`number`) et le bouton « prendre le fichier choisi dans le navigateur » du champ de fichier (`asset`) | crate des composants (question 5), par `editeur.md` | la logique est juste et essayée ; le dessin par pixels et la place à la main ne le sont plus |
| `widgets/pointer.rs` (le pointeur sur une partie d'un contrôle : dessus, appuyé, relâché dessus) | **adapté** : devient l'aide de survol et d'appui que l'étape donne à `event` d'une feuille, écrite une fois | `t3dd_ui::input` | un seul calcul du survol, celui de la grille de choix |
| `widgets/drop.rs` (zone de dépôt : contour à l'accent ou au danger, relâché qui dépose, dossier replié qui s'ouvre après un repos, place d'un dépôt sur une rangée) | **adapté** : la zone devient une donnée de l'élément (`Interaction.drop_zone`) servie par la session de glisser (§3.15.4 : le glisser-déposer du système dans l'éditeur, simulé dans un jeu) ; ses retours (contour, filet, ouverture après `ui.drag.open_delay_ms`) restent ceux qu'il dessine, par le `Painter`, dans la cible | `t3dd_ui::drag` ; son dessin dans la crate des composants | une session commune à toute zone de dépôt, entre panneaux, entre fenêtres et avec le bureau |
| `widgets/menu.rs` (la liste flottante) | **adapté** : ses rangées, ses colonnes de coche et d'icône, son clavier gardés pour le menu **dessiné** (hôte `layer` d'un jeu, repli de Linux dans une fenêtre sans bordure) ; dans l'éditeur, le même `MenuModel` va au menu du système (§3.15.5) ; son ouverture passe par la forme unique (`RaisedAsk`) | `t3dd_ui::raised` + composant menu | une seule façon d'ouvrir, deux hôtes |
| `widgets/tooltip.rs`, `toast.rs` | **adaptés** : la bulle devient le contenu d'un `TipModel` (la bulle du système sous macOS et Windows, la nôtre dans une fenêtre sans bordure sous Linux, DEC-276 (2) ; dans la couche d'un jeu) ; l'avis devient un `NoticeModel` (notification du système dans l'éditeur, pile de couche dans un jeu) ; délais par demandes datées | `t3dd_ui::raised` ; composants `tooltip`, `notice` | DEC-275 : rien ne flotte dans une fenêtre de l'éditeur |
| `dialog.rs`, `window.rs` (dialogue et fenêtre flottante dessinés dans la fenêtre, avec un **voile** ; place de contrôles dans leur barre) | **leur dessin dans la fenêtre et leur voile ne passent pas** (DEC-275, ligne 3) ; leur contenu (boutons du pied, piège de focus) devient le composé `dialog` posé dans une **fenêtre du système à notre en-tête** ; leur barre devient l'en-tête commun `window.header` (§3.15.6) | composants `dialog`, `window.header` ; la fenêtre : `presentation.md` | une fenêtre de l'éditeur est une fenêtre du système |
| `widgets/scroll.rs` (`Rows` : lignes d'une hauteur, en vue ; `Scroller`, la découpe autour d'une liste qui défile), l'arbre virtualisé de `widgets/tree.rs` (`ScrolledTree`, `Branches`) et le calcul « lignes en vue » de `widgets/table.rs` | **réécrits** en rangées virtuelles (§3.15.1 : hauteurs variables, recyclage, sélection par clés, changements annoncés, couche à tuiles) ; **la barre de défilement gardée** comme composant, sa visibilité qui suit la préférence de l'ordinateur (DEC-276 (3)) ; la découpe devient la découpe arrondie du shader (§3.10) | `t3dd_ui::rows` | des hauteurs fixes et un tracé de toutes les lignes en vue à chaque image ne tiennent pas cent mille lignes au repos |
| `widgets/edit.rs` (une ligne éditée dans une mémoire réservée) | **réécrit** sur le brouillon de Parley (§3.15.3 : saisie composée, droite à gauche, plusieurs lignes) ; **ses essais gardés** comme essais d'acceptation | `t3dd_ui::edit` | la saisie composée et l'ordre visuel manquent |
| `widgets/paint.rs` (formes par distance signée, ombres, voile, gris, sur le processeur) | **gardé comme dessinateur de référence** (§3.10) ; ses formules **réécrites** en shader | `t3dd_ui::paint::reference` ; shaders de `t3dd_ui_draw` | un seul jeu de formules, deux exécutants |
| `icons.rs` (icônes en formes tracées par distance) | **données gardées** (les dessins des icônes deviennent un jeu d'icônes en contours) ; leur tracé passe par les deux chemins des glyphes | jeu d'icônes : `editeur.md` | « icônes comme glyphes » (T-UI-5) |
| `text.rs`, `text/layouts.rs` (Parley, styles de la charte, cache des lignes par contenu, comparaison entière sans allocation) | **adaptés** : la même pile et le même cache, derrière `TextService`, formage sur tâches de fond, clé de forme complète (§3.8) | `t3dd_ui_text` | c'est déjà la pile décidée (DEC-192, DEC-262) |
| `text/glyphs.rs` (tracé calé sur la grille au quart de pixel ; cache vidé d'un coup quand il est plein) | **adapté** : le tracé est gardé, sur tâche de fond, vers les pages de l'atlas ; le **vidage d'un coup est remplacé** par le rendu d'une page à la fois | `t3dd_ui_text`, `t3dd_ui_draw` | le vidage global est `GUI-F9` |
| `text/direct.rs` (ligne directe des lectures qui changent : chiffres tabulaires sans nouvelle mise en lignes) | **adapté** à l'intérieur du service de texte (un raccourci du cache pour les textes faits de caractères simples), invisible des composants | `t3dd_ui_text` | pas de second chemin de texte (contre `GUI-F14`) |
| `canvas.rs`, `presenter.rs`, `snapshot.rs` (image composée sur le processeur, recopiée chaque image) | **réécrits** : dessin par la carte, tuiles, composition ; la capture devient `ui.capture` | `t3dd_ui_draw` | composer toute la fenêtre sur le processeur à chaque image qui change est, selon toute vraisemblance, la plus grande part du temps par image que le journal de l'aperçu a relevé (§1) ; **aucun profil ne l'a montré** : hypothèse |
| `font.rs` (police de points) | **retiré** | — | la pile de texte la remplace |
| `sysmenu.rs` (les menus de l'éditeur donnés à la barre de menus du système par `muda` `=0.21.2`, sous macOS seulement ; identifiant d'une rangée fait de deux nombres écrits en texte ; accélérateurs écrits à la main pour quelques rangées) | **hors de ce design, repris par le pont du menu** de `presentation.md` (demande 23) : la façon de poser les rangées et de rendre l'identifiant d'une rangée choisie est la notion ; l'identifiant devient un nombre stable (aucun texte formé à chaque rangée) ; les accélérateurs sont lus de la table des raccourcis (§3.7), et une rangée d'édition se résout selon le focus (§13.5, demande 23) ; ce que l'aperçu sait de `muda` (sa version, sa pose `unsafe` sous Windows, l'impasse de GTK sous Linux) est repris au §10 | `presentation.md` (module `window`) | un seul pont, qui ne voit que des rangées résolues (§3.21) |
| `shell.rs` (l'en-tête, les deux rails d'icônes, la barre d'état, et la **table unique des menus** `MENUS`, lue par `sysmenu.rs`) | la table des menus devient le **contenu** des menus de l'application, en données, chez `editeur.md`, lue par le `MenuModel` (§3.15.5) : une seule définition pour le menu natif et les menus dessinés ; l'en-tête, les rails et la barre d'état sont des panneaux, **hors de ce design** ; l'en-tête devient le composé commun `window.header`, avec ses zones (§3.15.6), pour toutes les fenêtres | `editeur.md` | une seule table de menus, déjà le choix de l'aperçu |
| `labels.rs` (chaque mot de la fenêtre dans une seule table, en quinze langues : français, anglais, allemand, espagnol, hindi, indonésien, italien, japonais, coréen, portugais, russe, turc, vietnamien, chinois, arabe ; langue par `--language` ou celle du système) | **réécrit en messages** (§3.8) : chaque libellé devient une clé de texte, chaque langue un fichier de messages chargé à la demande ; **ses traductions sont gardées** comme contenu de départ des quinze fichiers (DEC-260) ; le choix de langue devient `ui.locale` | fichiers de messages de l'éditeur, chez `editeur.md` ; service de messages de `t3dd_ui_text` | aucun texte dans le code ; une langue ajoutée sans recompiler |
| `ui.rs` (les pièces dont les panneaux sont dessinés : carte de panneau et sa ligne de titre, bouton à icône, recherche et liste au repos, tête de section, interrupteur, filet ; et `Hit`, la liste de ce que la souris peut jouer, notée au dessin) | **réécrit** : chaque pièce devient un composant, ou une variante d'un composant qui existe déjà (`button.tool`, `section`, `toggle`, `field` en recherche, `rule`), dans la crate des composants ; plusieurs de ces pièces doublent aujourd'hui un composant de `widgets/` (tête de section, interrupteur, recherche), ce que DEC-265 interdit : elles se fondent dans le composant ; `Hit` devient la grille de choix (§3.7), tirée de la mise en page et non du dessin | crate des composants (question 5) ; `t3dd_ui::input` | une seule écriture par sorte, imposée (§3.5) |
| `panels.rs` (palette, arbre de la scène, propriétés, fichiers du projet, journal), `editor.rs` (la disposition), `viewbar.rs` (le document central et sa barre), `config.rs` (la fenêtre de réglages : recherche, liste des pages, page, Annuler, Appliquer, OK), `engine_settings.rs` (les réglages du moteur que montre cette fenêtre), `sample_data.rs` (données d'exemple) | **hors de ce design** : panneaux, disposition et fenêtre de réglages à `editeur.md` (la fenêtre de réglages, bâtie sur les composants `form`, `setting` et la liste de pages, lit le schéma des réglages de `reglages.md` §3.14 ; c'est une **fenêtre du système à notre en-tête**, DEC-275, jamais un panneau flottant dessiné dans la fenêtre principale comme dans l'aperçu au commit `dd2c79e3`) ; les données d'exemple sont retirées quand les registres les donnent | `editeur.md` | — |
| `app.rs` (fenêtre et boucle d'événements), `input.rs`, `args.rs`, `main.rs` | **hors de ce design** : boucle, fenêtre et entrées à `presentation.md` ; la ligne de commande à l'outil `t3dd` (`commandes.md`) | — | — |
| `session.rs`, `command.rs`, `history.rs` | **remplacés** par le registre de commandes et les transactions | `commandes.md`, `editeur.md` | une seule table d'actions |
| `space.rs`, `swarm.rs` | **remplacés** par le moteur de rendu (P3) et la scène | `renderer.md` | — |
| `selftest.rs` (l'aperçu se pilote lui-même) | **adapté** : essais sans fenêtre par `ui.input.simulate` et `ui.capture` | essais de `t3dd_ui` et de `examples/p3b-editeur` | même idée, par les commandes |
| essais : `widgets/chart_tests.rs` (valeurs de la charte), `widgets/tests.rs`, `widgets/composed_tests.rs` (comportements), `widgets/test_kit.rs` (outils d'essai communs), `text/tests.rs`, essais de dessin au pixel | **gardés** pour les valeurs (essais des jetons) et les comportements (rejoués sur `UiEvent`) ; **réécrits** pour le dessin (essais d'or par le dessinateur de référence) | idem | — |

### 3.17 L'accessibilité d'origine

**Dans le modèle de données dès le premier jour** (T-UI-7) : chaque élément a son `Semantics` (rôle,
nom par clé de texte, description, état, valeur, actions, relations « nommé par », « décrit par »),
que chaque composant remplit par sa partie `semantics`. **L'arbre accessible est une vue dérivée,
construite à la demande** : quand l'adaptateur du système dit qu'une technologie d'assistance s'est
branchée (`accesskit_winit` 0.34.2 : la demande de l'arbre initial), l'étape construit l'arbre entier
d'après les éléments, puis ne pousse que les mises à jour des éléments dont l'aspect « sens » est
sale ; aucun client : aucun arbre, aucune mémoire, aucun travail (`prep-ui-a11y`). Les identifiants des
nœuds sont ceux des entités d'interface (stables tant que l'élément vit).

**Une action d'assistance est une commande** (`commandes.md` §3.18.2) : activer, donner le focus,
poser une valeur, faire défiler, développer ; l'adaptateur la traduit en la même commande `ui.*`
qu'un clic ou qu'un agent, jamais en un second chemin (essai `ui_assistive_actions_are_commands`).
Elle arrive par l'interface d'accessibilité du système, donc avec l'origine `Person` (§3.7) : une
personne qui se sert d'un lecteur d'écran approuve comme une autre. Chaque fenêtre de l'éditeur, y
compris celles des listes et des dialogues (§3.15.5), a son adaptateur, créé par le crochet de
création de fenêtre (demande 5) ; un menu, une alerte et une notification du système sont rendus
accessibles par le système lui-même, sans rien de notre part : un gain de DEC-275.

**Le focus visible** : la charte n'a aucun anneau de focus (§2.8) ; XAG 112 et WCAG 2.4.7 demandent un
focus visible au clavier et à la manette. Le mécanisme : un état « focus visible » (`focus_visible`),
posé seulement quand le focus a bougé par le clavier ou la manette, retiré au premier appui du
pointeur ; ce qu'il dessine est un style d'état (§3.9). Le choix du dessin est la question 8.

**Réglages d'utilisateur lus de la plateforme** : la famille `ui_access.*` que réserve `reglages.md`
§3.18 (taille de texte, contraste, vision des couleurs, réduction du mouvement, sous-titres) est
**déclarée ici**, par le module `ui_access`, avec ses défauts et ses bornes (table « Réglages » du §9,
`scope = user`, `writer = player`, comme la famille le veut) ; chaque défaut est dérivé du fait
`platform.a11y.*` que `presentation.md` publie (§3.18) quand le système le donne, sinon la valeur
déclarée, avec son origine. Ce design les **applique** :

- l'**échelle de texte** (`ui_access.text_scale_permille`, 850 à 1 400 ‰ par pas de 50, la plage de la
  charte §2.6) est le troisième facteur de l'échelle d'une racine (§3.2) ;
- le **contraste** (`ui_access.contrast` : `standard` ou `high`) choisit le thème à fort contraste du
  thème courant (`contrast_dark` ou `contrast_light`, §3.9) ;
- la **vision des couleurs** (`ui_access.color_vision` : `typical`, `protan`, `deutan`, `tritan`,
  `achromat`) est appliquée **à la palette**, une fois, quand elle change : chaque couleur de jeton
  passe par une correction (une matrice 3 × 3 en lumière linéaire, d'après le modèle physiologique de
  G. M. Machado, M. M. Oliveira et L. A. F. Fernandes, « A Physiologically-based Model for Simulation
  of Color Vision Deficiency », IEEE TVCG 15(6), 2009, pour simuler la vision de la personne, puis
  la correction courante qui reporte l'écart perdu sur les canaux qu'elle distingue ; le résultat sur
  les teintes de domaine et de statut est à juger à l'écran, `[à vérifier]`) ; aucun coût par image, aucun élément relu (§3.9 : la palette seule est réécrite) ;
  les paires de contraste déclarées sont revérifiées après correction (`ui.check.access`). Un statut
  ne se dit jamais par la couleur seule : chaque jeton de statut a son glyphe (charte §2.5), règle
  vérifiée par `ui.check.access`. La correction de l'image du jeu elle-même est à `image-finale.md` ;
  ce design ne corrige que l'interface ;
- la **réduction du mouvement** (`ui_access.reduce_motion`) ramène toute durée d'animation à zéro,
  fixe le caret et coupe l'inertie du défilement ;
- les **sous-titres** (`ui_access.subtitles`, `ui_access.subtitle_scale_permille`) sont déclarés ici ;
  leur dessin est au lot `ui-sous-titres` de P6b. Minimums XAG et Game
Accessibility Guidelines par défaut (DEC-192) : taille de texte minimale par famille d'appareil
(`ui_access.min_text_px.*`), contraste minimal (`ui_access.min_contrast_permille`) ; la commande
`ui.check.access` contrôle une racine (texte sous le minimum, contraste insuffisant, élément
focalisable sans nom, ordre de focus rompu) et l'essai `access_check_every_example_screen` la joue sur
chaque écran d'exemple sans fenêtre.

**Consoles** : aucun adaptateur d'AccessKit ; le lecteur d'écran intégré (T-UI-8) est à P6b, écrit et
bloqué visible jusqu'aux kits (DEC-142).

### 3.18 Très petite et très grosse machine (DEC-105, DEC-141, DEC-148)

| Ressource | Très petite machine | Très grosse machine | Comment le système suit |
|-----------|---------------------|---------------------|-------------------------|
| cœurs | un ou deux workers : l'étape tourne sur le worker de l'image, les tâches de formage attendent leur tour dans la bande de fond, le budget de l'étape coupe et reporte | beaucoup de workers : murs, racines, formage et tracé des glyphes en parallèle ; les fenêtres de l'éditeur se mettent en page ensemble | le découpage suit le nombre de workers que l'ordonnanceur donne à l'image (`Scheduler::worker_counts`), jamais un nombre supposé |
| mémoire | `ui.layer.mode` en `live` (aucune tuile), atlas d'une page, cache de formes petit | tuiles pour toutes les fenêtres, atlas de plusieurs pages, caches larges | `ui.tiles.budget_bytes`, `ui.atlas.pages_max`, `ui.text.cache_bytes` : règles lues sur la mémoire et la carte au démarrage |
| carte graphique | intégrée, mémoire partagée, sans calcul (compute) : rien de ce design n'en exige ; tuiles à la composition (une lecture) | séparée, plusieurs : l'interface vit sur la carte principale (T-GPU-4) ; une fenêtre sur l'écran d'une autre carte compose sur la principale et présente par la sienne (`gpu.md` §3.19) | la taille des pages d'atlas et de tuiles se lit des limites de la carte |
| écran | 60 Hz, densité 1, SDR | 240 à 480 Hz, densité 2 à 3, HDR, plusieurs écrans d'échelles différentes | une racine par fenêtre avec son échelle et son rythme ; au repos aucune image quelle que soit la cadence ; en HDR, composition au blanc de papier |
| entrées | souris à 125 Hz | souris à 8 000 Hz | le passage de routage : un mouvement sur le même élément ne coûte qu'une lecture de cellule dans le passage, sans image ; l'interface ne voit qu'un changement d'élément ; au repos, les arrivées se regroupent en un passage par période de l'écran |

### 3.19 Table des chemins (DEC-142, DEC-148)

Une colonne par plateforme, à égalité ; aucune n'est le cas général. Xbox et PlayStation n'ont ni
winit ni les bibliothèques du bureau : leurs chemins passent par l'interface du kit que remplit le
backend de la console (`gpu.md` §3.23, `presentation.md` §3.20), écrits et bloqués jusqu'aux kits
(DEC-142). Le chemin 2 de l'export web (WebGPU, P8b) est à la table « Export web » (§8). Les noms de
capacité sont ceux de `presentation.md` quand la capacité est la sienne (`[text]`, `[accessibility]`,
`[pen]`).

| Capacité demandée | Windows | Xbox | Linux | Android | macOS | iOS, iPadOS | PlayStation | Chemin de repli | État |
|-------------------|---------|------|-------|---------|-------|-------------|-------------|-----------------|------|
| `[draw]` instances, liaison unique, tuiles, composition | D3D12, modèle de shader 6.6 (plancher de `gpu.md`) | D3D12 du kit (`gpu.md` §3.23) | Vulkan 1.3 | Vulkan 1.3 | Metal 4, chemin Metal 3 écrit | Metal 4, chemin Metal 3 écrit | interface graphique du kit (`gpu.md` §3.23) | dessinateur de référence sur le processeur (essais, sans carte) | Metal : à mesurer ici ; D3D12, Vulkan : conçus sans être mesurés (vérifiés en CI par pilotes logiciels, DEC-148) ; consoles : écrits, bloqués jusqu'aux kits |
| `[curves]` glyphes en courbes exactes | shader de fragments, aucune extension | idem | idem | idem | idem | idem | idem | atlas à la taille la plus proche (flou à l'échelle) | conçu ; Metal à mesurer (`prep-ui-texte`) |
| `[fonts]` polices du système | DirectWrite (Fontique) | jeu livré seulement | fontconfig (Fontique) | dossier du système (peu fiable) et jeu livré | CoreText (Fontique) | CoreText (Fontique) | jeu livré seulement | jeu de polices livré (question 9) | macOS : lu par l'aperçu ; ailleurs conçu sans être mesuré |
| `[text]` texte et méthode de saisie | winit | clavier virtuel du kit, par l'interface du kit | winit sous X11 et Wayland | lot `ui-plateforme-saisie-mobile` (connexion de saisie de la vue, par `t3dd_android_bridge`) | winit | même lot (protocole de saisie de texte d'UIKit, par `t3dd_apple_bridge`) | clavier virtuel du kit | touches seules, la capacité dite absente | macOS : à mesurer ; iOS et Android : écrits, bloqués jusqu'au lot ; consoles : bloqués jusqu'aux kits |
| `[clipboard]` presse-papiers texte | `arboard` (Win32) | aucun | `arboard` (X11, Wayland) | même lot mobile | `arboard` (AppKit) | même lot mobile | aucun | presse-papiers interne au processus | conçu sans être mesuré ; consoles : sans objet (aucun presse-papiers du système), dit |
| `[a11y]` adaptateur d'assistance | AccessKit (UI Automation) | lecteur intégré (T-UI-8, P6b) et voix du kit | AccessKit (AT-SPI) | AccessKit Android | AccessKit macOS | AccessKit iOS | lecteur intégré (T-UI-8, P6b) et voix du kit | aucun arbre, dit par `ui.status` | conçu ; macOS à mesurer (`prep-ui-a11y`) ; consoles : écrits, bloqués jusqu'aux kits |
| `[accessibility]` réglages d'accessibilité du système (faits `platform.a11y.*`) | `presentation.md` | interface du kit | lot `ui-plateforme-a11y-faits` (portail du bureau, D-Bus, Rust sûr) | même lot (`t3dd_android_bridge`) | `presentation.md` | `presentation.md` | interface du kit | défauts déclarés de `ui_access.*` | Linux, Android : écrits, bloqués jusqu'au lot |
| `[pen]` stylet (pression, inclinaison) | lot `ui-plateforme-stylet` (messages de pointeur, `t3dd_win32_bridge`) | — | evdev, même lot | genre d'outil, même lot | tablette d'AppKit, même lot | crayon d'UIKit, même lot | — | un stylet est un pointeur sans pression | écrit, bloqué jusqu'au lot |
| `[os_drag]` glisser-déposer du système : entre nos fenêtres, vers le bureau, depuis lui (§3.15.4) | couche du système (`presentation.md` 14.6, 14.16 : source par `drag`, cible par winit 0.31 ou, sous condition, FW16 et FA10) | — | X11 : vers le bureau par XDND (`x11rb`) ; entre nos fenêtres, le glisser de l'interface ; Wayland : hors de portée (l'appareil de données est à winit) | — | couche du système (source par `drag`, cible FA10) | P8 | — | glisser de l'interface entre nos fenêtres par les positions d'écran (bloqué et dit sous Wayland) ; dépôt de fichiers par winit (`[os_drop]`) | défaut retenu (question 11) ; conçu sans être mesuré |
| `[os_drop]` fichiers déposés depuis le système, sans le pont ci-dessus (un jeu en fenêtre ; le repli) | winit | — | winit sous X11 ; Wayland : `[à vérifier]` dans winit 0.30.13 | — | winit | — | — | aucun dépôt, dit | conçu sans être mesuré |
| `[popup]` fenêtre sans bordure de la réserve, par-dessus le contenu (§3.15.5, ligne 2) | couche du système (`presentation.md` 14.5) | sans objet (hôte `layer`) | X11 : fenêtre hors du gestionnaire ; Wayland natif : selon la question 16 de `presentation.md` (l'éditeur par XWayland, recommandé) | sans objet (hôte `layer`) | couche du système | P8 (iPadOS) | sans objet | sans fenêtre : racine hors écran ; capacité absente : bloquée et dite ; une racine de l'éditeur ne se rabat jamais sur une couche dessinée | conçu sans être mesuré ; B11 de `presentation.md` le mesure ici |
| `[context_menu]`, `[alert]`, `[notification]`, fenêtre modale (§3.15.5, ligne 1) | couche du système (`presentation.md` 14.2, 14.6) | — | menu du clic droit et alerte : `absent` hors boîte à outils (sa question 19) ; notifications par le service du bureau | — | couche du système | P8 | — | **les replis de l'interface** : menu dans une fenêtre de la réserve, dialogue dans une fenêtre `Dialog` ; avis dans la ligne d'état et le journal | conçu ; la table complète, plateforme par plateforme, est celle de `presentation.md` 14.6 |
| `[clipboard_formats]` formats du moteur et images au presse-papiers du système | couche du système (`presentation.md` 14.6) | — | idem | — | idem | — | — | interne au processus | défaut retenu (question 16) ; `arboard` à vérifier pour notre type |
| `[cursor]` forme du curseur | `presentation.md` (`window.set`) | curseur du kit s'il y a une souris | `window.set` | aucun curseur | `window.set` | aucun curseur (pointeur d'iPadOS : `[à vérifier]`) | aucun | — | — |
| `[file_dialog]` boîtes de fichiers du système (§3.15.7) | boîte commune par `rfd`, sur le fil `t3dd-os-dialog` de la couche (`presentation.md` 14.6, 14.7) | aucune | portail du bureau par `ashpd` (sans `libdbus-1`) ; sans portail, `zenity` lancé comme programme | sélecteur du système, P8 | panneaux d'AppKit en feuille, par `rfd` | sélecteur de documents, P8 | aucune | aucune boîte dessinée : refus dit, chemin par commande | conçu ; macOS à vérifier ici ; Windows, Linux conçus sans être mesurés |
| `[own_header]` notre en-tête sur chaque fenêtre de l'éditeur, carte des zones publiée par l'interface et servie au système (§3.15.6) | couche du système (`presentation.md` 14.3) ; boutons selon sa question 12 | sans objet (plein écran) | couche du système ; boutons selon ses questions 12 et 19 | sans objet | couche du système : contenu sous une barre de titre transparente, les trois boutons du système gardés | sans objet | sans objet | sans `system_ui` : la fenêtre garde le cadre du système (`window.header_needs_system_ui`) | conçu ; macOS à vérifier à l'écran ici |
| `[app_menu]` menu de l'application, natif | sous un en-tête à nous : selon la question 13 de `presentation.md` (où se fondent les questions 3 et 10 de ce design) | aucun | selon la même question (barre du haut de l'écran sous KDE ; ailleurs, sa question 19) | aucun | barre de menus du système | iPadOS : menu du système `[à vérifier]`, P8 ; iOS : aucun | aucun | **jamais une barre dessinée** ; sans menu natif : bloqué et visible, tout reste jouable par raccourcis et par commandes (`ui.menu.choose`) | conçu ; macOS à vérifier à l'écran ici ; Windows, Linux conçus sans être mesurés |

### 3.20 Ce qui dépend de designs pas encore écrits

| Design manquant | Ce que ce design en attend | Sur quoi il s'appuie d'ici là | Lots qui l'attendent |
|-----------------|----------------------------|-------------------------------|----------------------|
| `shaders-et-pipelines.md` (P2) | compiler nos shaders (Slang) en paquets signés pour les trois API, au chargement (C-3) : la pipeline des instances (une, avec ses variantes par format de cible), celle des courbes, leur part de la passe finale | `gpu.md` (`create_pipeline` sur des artefacts scellés) ; le dessinateur de référence | `ui-dessin-carte` |
| `render-graph.md` (P2) | placer les barrières entre le tracé des tuiles et leur lecture à la composition | les accès déclarés dans l'en-tête de chaque bande (`gpu.md` §3.10) ; une passe de tracé et une lecture, dans cet ordre, sur la file principale | `ui-dessin-carte` |
| `renderer.md` (P3) | l'image d'une vue 3D, lisible sans copie par la composition, avec son point de la chronologie, à une résolution à elle (DEC-039) | une texture de `gpu.md` nommée par son indice de liaison ; un essai avec une image de vue de test | `ui-dessin-carte` (le genre `View`) |
| `image-finale.md` (P3c) | la passe finale qui compose la liste de composition au blanc de papier | le contrat de `presentation.md` §3.13 ; en P2-P3b la passe `compose` minimale de `presentation.md` (SDR) | `ui-dessin-carte` |

### 3.21 Les contrats déclarés en bas : aucune dépendance vers le haut (D14)

Les crates de ce design sont en couche 4 ; les producteurs d'entrées, la passe finale et le pont des
menus sont en couche 2 (`docs/regles/16-decoupage-en-crates.md`). Chaque contrat que la couche 2 appelle ou lit est donc
**déclaré dans la crate de la couche 2**, en types qui ne nomment rien de l'interface ; la couche 4
le réalise ou le remplit, et le remet à un point froid (l'installation du module, un point de
service). Le graphe reste sans cycle, ce que vérifie `dev.crate_graph.check`.

| Contrat | Déclaré dans (couche) | Réalisé ou rempli par | Ce qu'il porte |
|---------|-----------------------|-----------------------|----------------|
| le routage des entrées (DEC-279) | `t3dd_input` (2) : `InputRouter`, `Routed`, le passage de routage et l'anneau routé, `RouteBounds`, et dans `InputStateBoard` les sommes et boutons tenus de l'application (un écrivain : le passage), les sommes capturées (par addition atomique), le mot du pointeur, le mot et le relevé de zone de chaque fenêtre, le relevé du passage (qui écrit quoi : §3.22) ; l'origine d'un enregistrement (`InputOrigin` : appareil, assistance, réponse du système, ou session qui l'a injecté) ; `frame.md` (couche 3) : le lot de routage (demande 30), qui appelle le passage de `t3dd_input` et pose la borne de l'image ; la table des accords qui suspendent la capture est publiée par `t3dd_ui` dans un type de `t3dd_input` (`CaptureBreakChords`) | `t3dd_ui` réalise `InputRouter` (`UiRouter`) et le remet au module `input` à son installation | une décision par enregistrement, dans le passage, lue sur l'instantané et la table de la main (§3.22) ; l'origine, posée par le producteur |
| la carte des zones de l'en-tête | `t3dd_platform` (2), **déclarée par `presentation.md` 14.1 et 14.3** : `WindowPart` (`Content`, `Drag`, `Minimize`, `Maximize`, `Close`, `SystemMenu`, `ResizeEdge`), `WindowPartMap` (liste bornée), `WindowPartCell` (un lecteur, jamais déchirée) et `WindowPartWriter` (le seul écrivain, ses cartes recyclées : aucune allocation en régime établi) | `t3dd_ui` **publie** la carte de chaque fenêtre (`publish`) à chaque mise en page qui change ses zones ; la couche du système la lit au test de zone | le système fait lui-même ce qu'il sait faire de l'en-tête (§3.15.6) ; aucune lecture de la grille de choix par le fil principal |
| ce qui s'ouvre, côté système | `t3dd_platform` (2), **déclaré par `presentation.md` 14.1** (l'interface n'en déclare aucun) : `WindowRole`, `RaisedWindowRequest`, `RaisedWindowPlaced`, `ContextMenuRequest`, `AlertRequest` (boutons à rôle, `person_only`), `NotificationRequest`, `FileDialogRequest`, `SystemDragRequest`, `SystemUiAnswer` (chaque réponse avec son origine), `DisplayIdentity`, et la fonction `place_raised` ; servi par `t3dd_system_ui` (module `system_ui`, absent par défaut d'un jeu) | `t3dd_ui` traduit `RaisedAsk` et ses modèles dans ces types et appelle les commandes `system_ui.*` | la couche ne voit ni clés de texte, ni commandes de l'interface, ni registre : des textes prêts, des rangées prêtes, des pixels prêts, et des identifiants à rendre ; un jeu sans `system_ui` nomme les demandes et reçoit « capacité absente » |
| la liste de composition | `t3dd_present` (2) : `FinalComposeList`, des entrées en termes de `gpu.md` seulement (image de vue par indice de liaison, rectangle et découpe ; couche de tuiles par ses pages, sa table de tuiles, son décalage, sa découpe, son opacité ; plage d'instances par tampon, plage et pipeline ; flou de fond) | `t3dd_ui_draw` la remplit à chaque image où quelque chose change et la **déplace** dans l'emplacement de l'image ; la passe finale la lit | la passe finale ne connaît ni éléments, ni jetons, ni tuiles au sens de l'interface : elle compose des images et trace des plages avec la pipeline qu'on lui nomme |
| le menu de l'application | `t3dd_platform` (2) : `NativeMenuRows` (rangées **résolues** : identifiant stable, libellé dans la langue, raccourci écrit, coche, grisure, sous-menu, séparateur, place réservée par le système) et leurs différences (demande 23, acceptée par `presentation.md` 14.4) | `t3dd_ui` traduit son `MenuModel` dans ces types, dans sa réserve de rangées (§3.15.5), et les remet à la couche | la couche ne voit que des rangées prêtes à montrer, et un identifiant à rendre |

Les demandes 1, 5, 8 et 23 du §13.5 sont écrites dans cette forme ; les demandes 24, 26 et 27 sont
réduites à ce que l'interface attend encore, la couche les ayant reprises (`presentation.md` 14.16).

