# editeur — 3. Architecture … 3.16 Table des chemins (DEC-142, DEC-148)
Index : [009-editeur-sommaire-et-validation.md](009-editeur-sommaire-et-validation.md)

## 3. Architecture

### 3.1 Ce qui existe, en chiffres (tête `41b918d7`)

| Partie | Fichiers | Lignes | Rôle |
|--------|----------|-------:|------|
| Composants | `widgets.rs`, `widgets/*` (hors essais) | 20 521 | la soixantaine de composants, leur dessin sur le processeur (`paint`), leurs aides communes |
| Essais des composants | `widgets/*tests*.rs`, `test_kit.rs` | 10 775 | valeurs de la charte, comportements, dessin au pixel, absence d'allocation |
| Texte | `text.rs`, `text/*` | 3 134 | Parley, Fontique, HarfRust, Skrifa ; cache des lignes et des glyphes ; ligne directe des chiffres |
| Vue 3D et image | `space.rs`, `bands.rs`, `swarm.rs`, `view_tools.rs`, `canvas.rs`, `presenter.rs` | 8 104 | le dessinateur provisoire de la vue, ses bandes sur plusieurs cœurs, le monde ECS de la scène, la présentation par le pont vers Metal |
| En-tête et cadre | `shell.rs`, `readout.rs`, `system_buttons.rs` (remplacé depuis par `own_header.rs`, spec 357), `sysmenu.rs` | 5 447 | l'en-tête, le compteur, les boutons du système, la table des menus et la barre du système |
| Panneaux et fenêtres | `panels.rs`, `panel_menu.rs`, `panes.rs`, `editor_windows.rs`, `layout.rs`, `surfaces.rs`, `scene_menu.rs`, `documents.rs` | 11 789 | les panneaux, leur place, les fenêtres du système, les surfaces flottantes, les documents et l'accueil |
| Réglages | `config.rs`, `engine_settings.rs`, `sample_data.rs` | 5 191 | la fenêtre Réglages sur le registre du moteur ; les données d'exemple |
| Commandes | `command.rs`, `session.rs`, `history.rs` | 4 050 | les commandes `preview.*`, la session, l'historique |
| Boucle et outils | `app.rs`, `input.rs`, `asks.rs`, `args.rs`, `main.rs`, `events_log.rs`, `bundle.rs`, `snapshot.rs`, `selftest.rs` | 13 304 | la boucle `winit`, les alertes, la ligne de commande, le journal des événements, l'image écrite en fichier, l'auto-essai |
| Apparence et reste | `labels.rs`, `icons.rs`, `theme.rs`, `ui.rs`, `font.rs`, `guard.rs`, `editor.rs`, `carry.rs`, `densities.rs`, `picker.rs` | 9 881 | les mots en quinze langues, les icônes tracées, les valeurs de la charte, la police à points de repli, la garde des composants |

Crates du moteur employées (14) : `t3dd_ecs`, `t3dd_reflect`, `t3dd_base`, `t3dd_alloc`, `t3dd_math`,
`t3dd_command`, `t3dd_settings`, `t3dd_metal_bridge`, `t3dd_platform` (le plan de la place des boutons
du système), et, pour inscrire leurs ensembles de réglages seulement, `t3dd_tasks`, `t3dd_frame`,
`t3dd_engine`, `t3dd_project`, `t3dd_scene`. **`t3dd_project` sort à l'entrée** : c'est un outil, qu'aucun
hôte ne lie (`001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.2) ; voir §3.14. Il ne tourne que sous macOS (le pont vers Metal ; §3.16), et
tout son code est sous `cfg(target_os = "macos")`, ses dépendances du texte comprises : levé pour les
composants au lot E1 (§3.2, « Sur toutes les plateformes »).

### 3.2 Où il vit une fois fusionné

| Crate | Couche | Contenu (déplacé, avec les retouches de l'entrée du §14.1) | Dépend de |
|-------|:---:|-----------------------------|-----------|
| `t3dd_controls` | 4 | les composants (`widgets/`), leur dessin sur le processeur (`paint`), l'image composée (`canvas`), l'image composée écrite en fichier (`snapshot`, que les essais des composants et `--snapshot` de l'éditeur emploient), le texte (`text/`), la police à points que le texte prend quand une police ne se lit pas (`font`), les icônes (`icons`), les valeurs de la charte (`theme`, la part que lisent les composants : `Look`) ; leurs essais | `parley`, `skrifa`, `ab_glyph_rasterizer` (sur toutes les cibles), `t3dd_settings` et `t3dd_reflect` (pour déclarer les réglages `controls.look.*`, E1) ; `t3dd_math` au pas 5 (le rectangle) ; aucune crate de l'éditeur |
| `t3dd_fonts` | 4 | les polices livrées, leur source, leur version, leur empreinte et leur licence (« Les polices livrées », plus bas) | aucune crate du moteur ; `sha2` pour son essai seulement |
| `t3dd_editor` | 5 | tout le reste : panneaux, disposition, fenêtres, en-tête, menus, réglages, commandes, session, vue 3D provisoire, boucle, mots, journal, auto-essai, la garde « une seule écriture » (`guard`, qui lit les sources de `t3dd_editor`, toutes hors des composants) ; le programme `t3dd-editor` (`src/main.rs`) ; le projet d'exemple (`sample-project/`) | `t3dd_controls` et les crates du moteur du §3.1, sans `t3dd_project` ; `winit`, `raw-window-handle`, `muda`, `objc2-foundation` |

**Pourquoi deux crates et pas une, ni sept.** Les composants n'emploient rien de l'éditeur (lu : leurs
seuls renvois hors d'eux sont `canvas`, `text`, `icons`, `theme`, `font` (la police à points que le texte
prend quand une police ne se lit pas), et, dans leurs seuls essais, `labels`, `sample_data`, `snapshot`) :
ils se séparent sans rien couper, et ce que l'on fabrique avec le moteur pourra les prendre sans
l'éditeur (question 5 de `docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/039-interface-en-jeu-sommaire-et-validation.md`, DEC-276). Le reste de l'éditeur est très lié (une session
lue par tous les panneaux) : le couper davantage maintenant ferait réécrire, contre la décision. Une
découpe plus fine (la vue provisoire à part, les mots à part) se fera quand un pas la rend utile, mesure
de C-1 à l'appui (§12).

**Aucun générique dans une API publique entre crates (D14).** Aujourd'hui les composants qui lisent des
données d'un panneau sont génériques sur sept familles : les traits `Catalog` (`Shelves`), `Lines`
(`menu.rs`, `menu_button.rs`, `select.rs`), `Branches` (`tree.rs`), `Cells` (`table.rs`), `Models`
(`model.rs`), `FolderTree` (`folders.rs`), et le tableau `[MenuEntry; N]` ; et quelques fonctions
publiques prennent ou rendent un `impl Trait` (`impl Iterator`, `impl Fn`, `impl Display` :
`browser_bar.rs`, `found.rs`, `widgets.rs`, `form.rs`, `empty.rs`). Le lot E1 les passe en `&dyn` (les
bornes sont déjà `?Sized`), en tranches et en types concrets ; la liste exacte est relevée au lot par la
lecture de la surface publique de la crate (`cargo public-api` s'il est dans le cache, sinon la relecture),
et l'essai de E1 la garde vide. C'est une des retouches de l'entrée (§14.1), pas un déplacement.

**Les noms du code** (DEC-018, DEC-081, règle « Nos noms, partout »). Le code porte des identifiants de
l'éditeur web. Ils prennent nos noms : ils
sont renommés **au lot E0, sur la branche de l'éditeur, avant tout déplacement**, sans rien changer à
l'écran :

| Aujourd'hui | Notre nom | Où |
|-------------|-----------|----|
| `ActorsSelected` | `EntitiesChosen` | `labels.rs`, `app.rs` |
| `MenuActor` | `MenuEntity` | `labels.rs` |
| `MenuPilot` | `MenuViewThrough` (la vue regarde par l'entité choisie) | `labels.rs`, `scene_menu.rs` |
| `FieldActors` | `FieldEntities` | `labels.rs` |
| `PanelDetails` | `PanelProperties` | `labels.rs` |
| `DETAILS_FOLDED` | `PROPERTIES_FOLDED` | `panels.rs` |
| `details_search` | `properties_search` | `panels.rs` |
| les noms de panneaux `outliner` et `details` de la ligne de commande et des commandes (`--open outliner.order`, `details.background`) | `scene_tree` et `properties` | `session.rs`, `app.rs`, `selftest.rs` |
| les essais `the_content_browser_painted_again_allocates_nothing`, `a_hidden_actor_offers_to_show_it_and_the_lock_carries_its_tick`, `the_details_of_the_scene_follow_the_web_editor_s_sections_to_the_image` | `the_file_browser_painted_again_allocates_nothing`, `a_hidden_entity_offers_to_show_it_and_the_lock_carries_its_tick`, `the_properties_of_the_scene_follow_the_web_editor_s_sections_to_the_image` | leurs fichiers |
| les commentaires qui disent « actor », « details », « outliner », « piloting », ou qui citent une clé de l'éditeur web à renommer (`details.hlod.*`, `details.settings.*`, `details.sequencePlayer.*`) | « entity », « properties », « scene tree », « viewing through » ; la clé du web citée par ce qu'elle décrit | `labels.rs`, `panels.rs`, `shell.rs`, `icons.rs` |

et tout autre que la relecture du lot trouve (recherche, sans distinguer les capitales, de `actor`,
`detail`, `outliner`, `pilot`, `content_browser`, `output_log`, `level`, et des noms du
contrôle de vocabulaire de `tools/conformity`). « Poignée » (`gizmo` dans `RowGizmoSize`) est un mot
générique du métier, permis ; il est renommé `RowHandleSize` quand même, pour dire ce que la ligne
règle comme son libellé le dit déjà (« Taille des poignées »). **Les libellés affichés** suivent l'éditeur
web et ne sont pas renommés d'office (DEC-081) : ceux qui sont à renommer sont
signalés à la porte (§13.4).

**Le sens des dépendances.** Voir §3.11 : `t3dd_controls` dépend de `t3dd_ui` et de `t3dd_ui_text` au
passage, jamais l'inverse.

**Ce que déclarent les crates** (`[package.metadata.t3dd]`, `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.6). `t3dd_controls` : `kind =
"module"`, module `controls`, hôtes « jeu » et « éditeur », `active-by-default = false` (un jeu neuf ne le
prend pas tant que `t3dd_ui` ne le sert pas, §3.14). `t3dd_editor` : `kind = "module"`, module `editor`,
hôte « éditeur » seul ; le contrôle du graphe d'un jeu le refuse (§3.14).

**Sur toutes les plateformes** (DEC-142, DEC-148). `t3dd_controls` n'a aucune condition de plateforme : ses
dépendances sont tirées sur toutes les cibles (Fontique cherche les polices du système par Core Text,
DirectWrite ou Fontconfig, §10), aucun chemin de police n'est écrit (la police sans empattement et la
police à chasse fixe du système sont demandées à Fontique par leur famille générique), et ses essais
passent sur macOS, Linux et Windows dans la CI dès E1 (`test_kit.rs` et `text/tests.rs` demandent la
police du système par sa famille, plus par `/System/Library/Fonts/SFNS.ttf`) ; seuls les essais qui
comparent une largeur ou des pixels à un relevé de l'éditeur web fait avec la police de macOS restent
liés à macOS, chacun marqué avec cette raison, et la liste en est publiée au lot. `t3dd_editor` reste sous macOS tant que sa présentation
passe par le pont (pas 9) ; ailleurs, le programme dit qu'il n'a pas encore d'affichage et s'arrête
(E2), puis propose le mode sans fenêtre (pas 4).

**Les polices livrées** (T-UI-3, demande 148). Un Linux sans police ajoutée peut n'avoir ni le hindi, ni le
japonais, ni le coréen, ni le chinois. La crate `t3dd_fonts`, module `fonts`, porte donc huit polices Noto
(licence OFL-1.1, 19,6 Mo) : latin, grec et cyrillique ; arabe ; dévanagari ; signes (deux fichiers, 0,8 Mo) ; chinois ;
japonais ; coréen. Les libellés emploient des signes (« ✕ ») que les polices de lettres n'ont pas.
Ces polices rendent les quinze langues lisibles sans aucune police du système. `crates/t3dd_fonts/src/lib.rs` donne
la source, la version et l'empreinte de chaque fichier ; sa licence et ses auteurs sont à côté de lui.

- **Trois fichiers régionaux** pour les idéogrammes, et non un fichier commun : chacun est plus léger, donne
  les formes justes de sa langue, et n'est lu que si sa langue le demande. Limite : leur graisse normale
  seule est livrée ; un titre en idéogrammes n'est donc pas gras avec elles.
- **La licence suit la police** : le paquet de l'application porte, pour chacune, son droit d'auteur puis le texte
  de sa licence (`Font::notice`).
- **Dans le programme**, comme les autres données livrées : aucun fichier à trouver à côté. Une page d'une
  police n'occupe la mémoire que quand une de ses lettres se dessine.
- **À la demande** : le texte lit une police livrée à la première lettre que les polices du système n'ont
  pas. Une machine qui a toutes les lettres n'en lit aucune.
- **Hors des images** pour l'interface : le texte lit la police de sa langue et celles des signes quand il se
  prépare (fil de l'ouverture, densité neuve) ou change de langue. Les signes préparés sont ceux des touches et
  des libellés (`text::WARM_SHAPES`). Un signe vient d'une police de signes avant une police d'idéogrammes, plus lourde.
  Un nom chinois déjà affiché n'y change rien quand la langue n'écrit pas d'idéogrammes. Les polices des noms
  de langues se lisent à l'ouverture des réglages (`Text::prepare_words`), jamais au démarrage.
  Seul un nom écrit dans une autre écriture
  fait lire sa police pendant une image, une fois, comme pour une police du système.
- **Les touches** : aucune police livrée n'a « ↩ », « ⇥ », « ⇞ » ni « ⇟ ». Si le système ne l'a pas non plus, le texte dessine l'autre signe de la même
  touche (« ⮐ », « ⭾ », « ⎗ », « ⎘ »). Le raccourci enregistré ne change pas.
- **L'ordre se règle** (`controls.text.shipped_fonts`) : après celles du système par défaut, pour garder
  l'allure de la machine ; avant elles, pour un texte identique partout ; ou jamais.
- **La langue choisit les formes** du chinois, du japonais et du coréen (`Text::set_language`). Les familles
  du système demandées d'abord sont `han_fallbacks`, `japanese_fallbacks` et `korean_fallbacks`. Si le système
  n'en a aucune, la police livrée de la langue passe devant.
- **Un jeu ne reçoit que ce qu'il demande** : il ne dépend pas du module `fonts`, ou il en choisit les
  écritures par les options `latin`, `arabic`, `devanagari`, `symbols`, `chinese`, `japanese`, `korean`.

**Quand une police manque** (demande 138). Une lettre peut n'être dans aucune police : le nom thaï d'un
fichier, par exemple. Le texte dessine alors une case à sa place. Il le dit une fois par écriture sur la
sortie d'erreur : l'écriture, la lettre, et ce qu'il faut installer. L'éditeur le dit aussi par la carte de la
vue 3D (`Notice`), dans la langue de la fenêtre, jusqu'à un clic dans la vue quand la carte est à l'écran, et une fois par écriture dans son journal. `editor.state.get` le rend dans
`letters_lacking`. L'essai des quinze langues lit les libellés de l'éditeur et n'emploie que les polices
livrées. Les autres essais fabriquent leur propre police (`text/test_font.rs`). Aucun ne dépend des polices de
la machine.

**Le nom du programme** reste `Trillion3D Editor` (`labels::PROGRAM_NAME`, une seule écriture). La crate
`t3dd_editor` est un module de l'éditeur seulement : jamais dans un jeu livré (T-EDI-2, §3.14).

**Le nom du paquet des composants : `t3dd_controls`, tranché ici** (`016-interface-en-jeu/039-interface-en-jeu-sommaire-et-validation.md` §3.16 laisse
« son nom et son design » à ce design). « Contrôle » est le mot courant du métier pour un bouton, un
champ, une liste (les boîtes à outils des systèmes l'emploient) ; c'est un nom à nous ;
`t3dd_widgets` reprendrait le nom d'un dossier, pas ce que la crate offre ; `t3dd_ui_parts` se
confondrait avec les crates `t3dd_ui_*` du système d'interface, qui sont des mécanismes, pas des
composants. La validation du design arrête le nom.

### 3.3 Les fenêtres, telles qu'elles sont (DEC-275)

| Fenêtre | Ce qu'elle est | Spec |
|---------|----------------|------|
| La fenêtre principale | une fenêtre du système à barre de titre transparente, contenu sous la barre, titre caché ; nos rails et panneaux ; s'ouvre agrandie à l'écran ; plein écran du système (bouton vert), sans bouton à nous (écart voulu 1) | EX-15 |
| Les trois boutons du système | posés par le module `system_ui`, que l'éditeur sert sur sa boucle (`own_header.rs`, spec 357 ; F35, `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` 15) sur la ligne de notre en-tête, la marge gauche égale à celle du haut ; en plein écran, la tête tenue entière (F36, `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` 16) | EX-15, EX-16 |
| Les menus | la barre de menus du système (`muda`, `sysmenu.rs`), construite d'une seule table (`shell::MENUS`) ; chaque ligne joue une commande ; une ligne inerte se grise et dit pourquoi ; au pas 8b, la même table donnée au service `system_ui` (`fenetre-menu-natif`, `NativeMenuRows`) et `sysmenu.rs` réduit à cet appel | EX-17, DEC-272 |
| Réglages, Modules, Nouveau document, Licences, À propos, sélecteur de couleur | chacune une fenêtre du système à elle (`Pane::open`), barre du système de la couleur du corps, centrée sur la principale, une seule à la fois de chaque sorte, ramenée devant si redemandée | INV-11 |
| Un panneau détaché | « Détacher dans une fenêtre » : le panneau part dans une fenêtre du système, « Rattacher » le ramène | — |
| Menus du clic droit | aujourd'hui les nôtres (`panel_menu.rs`, `scene_menu.rs`), dans une fenêtre du système sans cadre ; **écart à DEC-275 (1)** (« menu contexte system ») : le menu du clic droit du système, servi par `system_ui` (lot `fenetre-menu-natif` de `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md`, `ContextMenuRequest`), au pas 8b, d'une seule table de lignes que l'éditeur donne ; sous Linux, où le système n'en sert pas, la nôtre dans une fenêtre de la réserve (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md`, demande 26 (c)). `muda` en offre un, mais par un appel `unsafe` (§10) : l'éditeur, sans `unsafe`, attend le service | EX-18, DEC-275 |
| Listes, sous-menus d'un contrôle, propositions | une fenêtre du système sans cadre, à fond transparent (couche non opaque, DEC-280), coins arrondis et ombre de la charte ; une par sorte, faite une fois et gardée, déplacée et redimensionnée à chaque ouverture (contre EDT-R21) ; placée dans l'écran de l'ancre, bascule de côté (DEC-275 (2) : le système n'en a pas à notre style) | EX-19, Q-18 |
| Bulles d'aide | aujourd'hui les nôtres, dans une fenêtre du système que le pointeur traverse, après un repos d'une seconde (DEC-287, décision intégrée 1, point 4) ; **décidé (DEC-276 (2))** : celles du système sous macOS et Windows, par le lot `fenetre-bulles-systeme` de `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md`, au pas 8b ; les nôtres sous Linux, qui n'en a pas ; **la bulle à courbes du compteur reste la nôtre** (écart voulu 9 (b), plus récent, qui fait foi ; le système ne dessine pas de courbes : DEC-275 (2), une fenêtre du système avec notre contenu). **D'ici le pas 8b : nos bulles gardées** (réponse du mainteneur du 2026-12-03, « Les garder en attendant », qui lève pour l'éditeur la conséquence écrite de DEC-276, « aucune bulle sur Mac tant que la pièce du moteur n'existe pas ») : sous macOS et Windows comme sous Linux, l'éditeur garde ses bulles, la bulle à courbes du compteur comprise (réglage `editor.tooltip.host`, défaut `own` d'ici le temps des bulles du pas 8b, §9) ; ce temps passe le défaut à `system` sous macOS et Windows. Une personne qui choisit `system` avant ce temps n'a plus aucune bulle, sauf celle du compteur : la capacité « bulle du système » est bloquée et dite (DEC-142), et la raison d'un contrôle grisé se lit alors par la commande d'état (`editor.unbuilt.list` aujourd'hui, `editor.state.get` au pas 3 ; `ui.status` et `ui.element.get` au passage à `t3dd_ui`, comme le dit `docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/039-interface-en-jeu-sommaire-et-validation.md`), la barre de menus du système gardant ses lignes grisées | DEC-276, DEC-275, réponse du mainteneur du 2026-12-03 |
| Alertes, ouvrir un dossier | l'alerte du système, en feuille attachée à la fenêtre ; la boîte du système ; les deux par `ProgramBoxes` de `t3dd_system_ui`, la seule écriture ; aucune n'attend : la boucle lit la réponse à son tour suivant ; Entrée n'approuve jamais ce qui perd du travail | EX-20, EX-21, EX-38 |
| Notifications | aucune aujourd'hui | au pas 8b, celles du système par `system_ui` (`fenetre-alertes-notifications`) ; jamais dessinées (DEC-275 (1)) |

**Un seul composant place et dessine ces fenêtres** : `WindowFrame`, dans `t3dd_controls`. Il sert aux
Réglages, à Modules, à Nouveau document, à Licences, à « À propos », à la fenêtre des projets, au sélecteur de
couleur et aux panneaux détachés. Le sélecteur dessine ses deux boutons lui-même, aux marges et au pied du
composant. Un panneau détaché prend sa tête au composant ; le panneau remplit le reste. Sa taille minimale laisse voir
son titre entier, dans chaque langue. Un essai compare chaque fenêtre ; une garde compte celles que l'éditeur ouvre.

| Partie | Contenu | Présence |
|---|---|---|
| La tête | le titre et les boutons de la fenêtre ; là où le système les dessine, elle en garde la hauteur | toujours |
| La colonne de gauche | une recherche ou un bouton, la liste des pages, une ligne en bas | au choix |
| La page | le titre, les choix en bout de ligne, le texte d'aide, le contenu | toujours |
| Le pied | une note ou un bouton à gauche ; à droite, dans cet ordre, « Annuler », « Appliquer », le bouton principal | au choix |

- Le composant décide seul des marges, des hauteurs, de la taille minimale et du clavier. Une fenêtre donne son
  contenu et ne calcule aucune place hors de sa page.
- Chaque fenêtre donne la liste de ses parties qui se jouent (`WindowStop`), dans l'ordre de Tab : le nom de la
  partie, sa sorte, sa place, si elle se joue.
- Tab atteint chaque partie qui se joue, à l'écran ou plus bas dans la page. Espace et Entrée pressent celle qui a
  le clavier. Échap ferme la chose la plus proche : la liste ouverte, la saisie d'un réglage, puis la fenêtre.
- Le contour du clavier se montre après Tab. Un clic le cache, et Tab repart de ce que le clic a pressé.
- Les commandes `editor.window.get` et `editor.window.part.run` lisent et jouent cette même liste.
- Une fenêtre au repos ne dessine rien : elle attend un événement ou une valeur changée.
- Deux gardes tiennent la règle. `guard` refuse une fenêtre ouverte sans `WindowFrame`. Un essai compare la tête, la
  colonne, les marges et le pied de chaque fenêtre, chaque panneau détaché compris, à deux échelles.

### 3.4 La disposition (`editor.rs`, `layout.rs`, charte §1.3, brief P3b « La gestion des panneaux »)

De haut en bas : l'en-tête (une ligne, autant d'air dessous que dessus, écart voulu 3), la zone du milieu,
la barre d'état. Dans la zone du milieu : un rail d'icônes à gauche et un à droite, toujours visibles ;
la colonne de gauche (palette), le document au centre (la vue 3D, ou l'accueil sans document), la colonne
de droite (l'arbre de la scène sur les propriétés, deux moitiés), la zone basse (fichiers, journal,
problèmes, historique). Une icône s'éclaire quand son panneau a le focus, se relève quand il est ouvert ;
un clic l'ouvre ou le ferme ; on la tire vers une autre place, qui est retenue ; le menu d'un panneau
offre « Déplacer vers », « Détacher dans une fenêtre », « Masquer », « Retirer du rail » ; les poignées
entre zones se tirent ; « Agrandir la vue » (⇧ Espace). La disposition, les panneaux ouverts et le choix du
compteur sont écrits dans un fichier de l'utilisateur (`layout.rs`, version 2) et relus au lancement ; un
fichier illisible est dit au journal et l'éditeur part de la disposition d'origine.

### 3.5 Les composants (`t3dd_controls`, DEC-265)

**Le contrat**, tel qu'il est : l'état vit dans le composant, fait une fois hors des images ; `event(event,
rect, …)` rend une **intention** (`Changed`, `Committed`, `Pressed`, `Chosen`…), que le panneau change en
commande ; `draw(canvas, …, rect)` dessine au même rectangle ; ce qui s'ouvre par-dessus le contenu est
décrit par `surface()` et dessiné par l'hôte des surfaces dans sa fenêtre du système ; le style vient de
`Look::chart(échelle)`. Dessiner un composant déjà vu n'alloue rien ; le texte d'un champ vit dans une
mémoire réservée à sa création.

**La liste** (une écriture chacun) : `TextField`, `FileNameField`, `FolderColumns`, `NumberField`,
`VectorField`, `Slider`, `Select`, `Menu`, `ColorField`, `AssetField`, `Button`, `ToolButton`, `Toggle`,
`RadioList`, `BrowserBar`, `ModelChoice`, `MenuButton`, `DialogWords`, `Shelves`, `Tiles`, `TileCard`,
`KeyCapture`, `Chip`, `Form`, `PropertyLine`, `SettingLine`, `AlertLine`, `SectionHead`, `TabStrip`,
`NavList`, `Table`, `ColumnHead`, `TreeRow`, `NameEdit`, `ScrolledTree`, `Crumbs`, `Toolbar`, `ScrollBar`,
`Sash`, `RailDrag`, `Tooltip`, `WindowHead`, `WindowFrame`, `AppMark`, `AboutCard`, `EmptyState`, `StatusFlyout`,
`AxisMark`, `ModuleLine`, et les pièces dessinées seulement (`Words`, `Glyph`, `Rule`, `Ground`, légendes,
titres de page). Le tableau de `widgets.rs` dit, pour chacun, comment il se place : il fait foi.

**La garde.** L'essai `no_file_outside_the_components_draws_anything_itself` (`guard.rs`) lit chaque
source hors des composants et refuse tout appel de dessin (remplir, mêler des pixels, écrire un glyphe) :
un panneau ne dessine jamais un champ à la main ; un composant qui manque se demande (écart voulu 6).

**Le fond d'une fenêtre repeinte entière** se pose avec sa taille (`Ground::window_sized`, sur `Canvas::resize_filled`), chaque pixel écrit une fois ; la réserve d'un `Canvas` garde ce qu'elle a écrit quand l'image rétrécit.

**Un doublon qui reste, à fondre** (DEC-265) : `ui.rs` garde des pièces que des composants doublent
(tête de section, interrupteur, recherche, notés par `016-interface-en-jeu/039-interface-en-jeu-sommaire-et-validation.md` §3.16) ; son second `Rect` est
fermé par la décision intégrée 13. Elles se fondent dans les composants au pas 5 (§14.2), sans changer ce qui se voit.

### 3.6 Les commandes et la session (`command.rs`, `session.rs`, `history.rs`)

Presque chaque action de la fenêtre est une commande déclarée une fois dans un registre du moteur
(`t3dd_command`, le registre propre à l'éditeur aujourd'hui), module `preview` (cinquante-quatre commandes à la tête `90e4c6d5e`, la
liste au §9). **Un seul registre par processus** (demande C d'`docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/001-editeur-reglages-sommaire-et-validation.md`, accordée) : dès L1
d'`docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/001-editeur-reglages-sommaire-et-validation.md`, l'éditeur porte l'hôte du moteur, dont le registre sert `setting.*` ; au pas 3,
les commandes `editor.*` entrent dans ce registre, la session de l'éditeur étant la piste dont il appelle
la frontière sur le fil de sa fenêtre, et le lien de l'hôte les ouvre toutes ; le registre propre à
l'éditeur part dans le même lot (demande C à `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, §13.5). Une touche, un bouton, une
ligne de menu ou un geste l'appelle par son nom (`Host::call`) ; elle s'applique à la frontière de l'image
suivante sur la session (`Host::boundary`), que le registre lit comme le monde de sa piste ; sa réponse
va au journal de l'éditeur. Un geste continu (tirer un axe, une couleur, la caméra) envoie ses états puis
un pas. **Pas encore** : quelques gestes changent l'éditeur sans commande (ouvrir, choisir, fermer un
document ; tirer une poignée entre deux zones ; l'inventaire complet du §9, « Les gestes encore sans
commande ») ; ils reçoivent la leur au pas 2. Et chaque appel alloue (la boîte de ses arguments ;
l'enveloppe du registre ; la copie JSON de ses arguments pour le journal de la séance ; la boîte de sa
réponse), à chaque mouvement pendant un geste continu : au pas 1, un seul appel par image ; au pas 1b,
aucune allocation (§6).
**L'historique** est encore celui de l'éditeur : une pile de 64 pas qui garde les valeurs de chaque
édition et que les commandes `edit.undo` et `edit.redo` rejouent ; il passera aux transactions de
`007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §3.8 (pas 6). **Ce qui n'est pas encore ouvert** : le terminal, MCP et UTCP (pas 3).

### 3.7 Les réglages (`config.rs`, `engine_settings.rs`, `sample_data.rs`)

**La fenêtre Réglages du moteur dans l'éditeur a son propre design, `docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/001-editeur-reglages-sommaire-et-validation.md`**
(brouillon, accordé avec celui-ci le 2026-12-03) : ce qu'elle montre, comment elle écrit, ses lots. Ce
paragraphe ne dit que l'état d'aujourd'hui et la place de ses fichiers ; ce que ce design-là décide fait
foi pour la fenêtre, et ce design-ci n'en reprend rien. Les fichiers `config.rs`, `engine_settings.rs`,
`sample_data.rs` entrent par E2 comme le reste ; leurs lots suivants sont ceux d'`docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/001-editeur-reglages-sommaire-et-validation.md`
(et du calibreur pour « appliquer aussitôt », `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/007-mires-calibreur-dans-l-editeur.md` §3.14.2 F), rangés dans la file unique du §14.2.

La fenêtre Réglages lit **le vrai registre** `t3dd_settings`, avec les ensembles que déclarent les crates
du moteur, inscrits comme le moteur les inscrit à son départ (registre, ordonnanceur, moteur, monde,
conducteur, projet, scène ; l'ensemble du projet sans lier l'outil `t3dd_project` dès E2, §3.14). Pages à gauche (recherche et liste à deux niveaux), page à droite (titre, à
quoi elle sert, lignes tirées du schéma), bouton de fin de ligne qui rend le défaut. Elle écrit par
`preview.setting.set` et `preview.setting.clear`, dans la source de la séance, en un lot du registre ; ces
deux commandes (nommées `editor.setting.*` au pas 2) sont retirées au lot L1 d'`docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/001-editeur-reglages-sommaire-et-validation.md`, la
fenêtre n'appelant plus que `setting.*` dans la cible choisie. Les
lignes dont le moteur ne déclare pas encore le réglage (langue, apparence, qualité, son…) lisent les
données d'exemple de `sample_data.rs`, en un seul endroit (DEC-266). **Aujourd'hui elle attend Appliquer ou
OK** ; `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/007-mires-calibreur-dans-l-editeur.md` §3.14.2 F la fait appliquer chaque valeur aussitôt (lot du
calibreur, temps 0, §3.12) : ce design le reprend sans le réécrire.

### 3.8 Le texte, les mots, les langues (`text/`, `labels.rs`, `densities.rs`)

La pile décidée (DEC-192) : Fontique trouve les polices du système et leur repli par écriture, Parley met
en lignes, HarfRust donne les formes, Skrifa les contours, calés sur la grille de pixels et tracés une
fois par couverture. Chaque ligne mise en forme est gardée (clé : son style et ses octets, comparés
entiers, sans allocation) ; les chiffres qui changent à chaque image passent par une ligne directe sans
nouvelle mise en lignes. Tous les mots sont dans une seule table en quinze langues (`labels.rs`), la langue
par `--language` ou celle du système. Une densité par écran : le texte de la fenêtre principale est fait pour sa densité pendant l'ouverture, hors du fil principal ; une fenêtre détachée sur un écran d'une
autre densité a son propre cache de texte, fait à la première image et oublié quand plus rien n'y dessine.

### 3.9 Le rendu de son interface (`app.rs`, `canvas.rs`, `presenter.rs`)

**Une image n'est composée que si quelque chose la demande** : une entrée, une commande, un monde fait,
un changement de fenêtre (EX-2, EX-3). Le chemin d'une image :

1. **la couche** (le cadre, les rails, les panneaux, les onglets) est repeinte **entière** seulement quand
   ce qu'elle montre a changé (`layer_stale`) ;
2. elle est prise dans l'image **autour du trou de la vue** : entière après une repeinte, sinon seulement
   sous les deux bandes du compteur dont les mots ont changé, sinon rien (`take_layer`) ;
3. la vue 3D est dessinée dans son trou **seulement si ce qu'elle montre a changé** (`ViewKept` : caméra,
   pas de la grille, rectangle, densité, entité choisie, lumière, éditions, poignées) ; sinon l'image gardée
   de la vue est reposée ;
4. le compteur écrit ses chiffres par-dessus (deux lignes de texte, jamais la couche) ; les barres d'outils
   de la vue par-dessus la vue ;
5. l'image entière est copiée dans l'anneau d'envoi du pont, copiée dans l'image de sortie, puis dans
   l'image de la surface, et présentée ; une région ou un lot encore lu par la carte fait **sauter**
   l'image, jamais attendre ; une image que l'écran n'a pas prise est représentée telle quelle un peu plus
   tard, jamais recomposée.

**Ce que cela coûte, mesuré** (fenêtre du mainteneur, 2026-12-02, machine chargée par d'autres travaux :
chiffres d'alerte, pas de référence) : à 4112×2450 pixels, la vue 5,88 ms et la copie de la couche 1,28 ms
par image ; 57 à 100 images par seconde pendant un mouvement, contre 120 visées. Depuis, la vue est
dessinée en bandes sur plusieurs cœurs (`bands.rs`) ; l'essai de mesure
`the_floor_of_a_full_screen_costs_a_few_milliseconds_on_one_thread` (ignoré par défaut) a donné 4,8 à
5,0 ms pour le sol sur un fil à 4112×2658 : une indication d'un essai, le meilleur de 100 sous une charge
de 43, **pas une mesure** (règle 05 : jamais le meilleur essai) ; la médiane au calme vient au pas 1. **Le défaut reste ouvert**
(`011-affichage-a-l-ecran-et-latence/001-mires-sommaire-et-validation.md` §3.11) ; deux causes sont connues et non corrigées : toute l'image (environ 44 Mo en plein
écran) est copiée par le processeur à chaque image, même quand seuls la vue et le compteur ont changé ; et
la couche est repeinte entière pour un seul panneau qui change. Le pas 1 (§14.2) les corrige.

**Le compteur** (`readout.rs`, écarts voulus 4, 9, 11) : « 120 FPS │ 7,1 ms │ RAM 375 Mio », la cadence de
la dernière image de vue par défaut, une moyenne sur 200 ms au clic ; seule une image qui redessine la vue
compte ; au repos, la mémoire seule. Il devient un menu de l'en-tête (défaut vu par le mainteneur du
2026-12-02, 23 h 30), dans la partie 3 de la relecture.

### 3.10 La vue 3D : aujourd'hui, et son branchement sur le rendu du moteur

**Aujourd'hui** (`space.rs`, `bands.rs`, `swarm.rs`) : un **dessinateur provisoire sur le processeur** —
un ciel en dégradé, la grille du sol (plusieurs tailles de cases dix fois l'une l'autre, partant du pas
choisi dans la barre, lignes lissées qui s'effacent en se serrant et vers l'horizon, DEC-284, écart voulu
8), les axes, chaque entité qui a une forme en boîte éclairée par le soleil de la scène, un tampon de
profondeur, les poignées de déplacement. Les rangées sont coupées en bandes données tour à tour aux fils,
chaque bande avec ses propres tampons, rendus par canal, sans verrou. La scène est un monde de l'ECS du
moteur (`swarm.rs` : cinq entités au départ, une nuée de boîtes en option), pas encore le document de
scène. Les maths sont celles de `t3dd_math`.

**La grille du sol, sans bruit** (décision intégrée 26, validé le 2026-12-15 ;
`docs/specs/P3-rendu-3d-editeur-et-personnages/363-editeur-grille-sans-bruit/001-editeur-grille-sans-bruit.md`) : chaque ligne est filtrée par un noyau doux (une boîte
d'un pixel élargie par une boîte de `editor.chart.floor_line_softness` pixels, le triangle de deux pixels
par défaut) calculé en forme fermée, au lieu de la boîte d'un pixel ; l'opacité `editor.chart.floor_faintest`
est ôtée de chaque ligne au lieu d'en être un seuil, pour qu'une ligne s'éteigne sans marche ; les lignes
d'une taille qui s'estompe laissent sur le sol leur teinte moyenne (`editor.chart.floor_average_tint`),
posée avec le fond de chaque rangée, sans pixel de plus visité. Deux essais du dépôt chiffrent le bruit
(dans l'espace contre une grille rendue quatre fois plus fine, dans le temps sur une marche de la caméra
d'un huitième de pixel) et le tiennent.

**Demain, sans copie** (Q-8, T-GPU-4, DEC-039). Quand le rendu du moteur sait dessiner une vue (P3), la
vue de l'éditeur devient **une cible du rendu** à la taille du trou, sur l'appareil unique, et la
composition se fait **sur la carte** :

1. le rendu dessine la vue dans son image, à la définition que règle la vue ;
2. l'interface (dessinée par le processeur tant que `t3dd_ui` ne dessine pas par la carte, DEC-276 (1))
   n'envoie à la carte que **les rectangles qui ont changé** (pas 1) dans son image gardée ;
3. la passe de présentation (`GpuSurface::present(output, image, compose, target)`, `010-carte-graphique/001-gpu-sommaire-et-validation.md` §4 ;
   `011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` §3.13) pose l'image de la vue dans le trou et l'interface autour : **aucun pixel de
   la vue ne passe par le processeur** ;
4. les barres d'outils et le repère des axes, posés par-dessus la vue, sont des rectangles de l'interface.

**Précision** (`editeur-affichage`) : la composition se fait dans le graphe de la fenêtre, avant la
présentation. Deux passes de copie posent la vue et l'interface autour. La passe finale du rendu mélange à la
vue ce que l'interface peint par-dessus, avec l'opacité de chaque pixel : ombres, coins ronds et texte lissé. La sortie de la fenêtre est l'image gardée de l'interface. La couture
est dans `docs/specs/P3-rendu-3d-editeur-et-personnages/359-editeur-affichage/001-editeur-affichage.md`.

Le trou de la vue, que la couche respecte déjà (`take_layer`), est la forme exacte de cette composition :
rien de l'interface ne change à ce branchement. Le dessinateur provisoire, la nuée et leurs essais **sont
retirés** dans le même lot (DEC-131), la grille passant au rendu du moteur avec ses règles (écart voulu 8).

**Précision de réalisation (`editeur-vue-rendu`).** `view.rs` tient la vue du rendu et porte la scène de
l'éditeur dans le monde que le rendu lit. Le module `editor_display` donne à la
fenêtre les vues du rendu, porte les objets dans le monde du moteur et lui fait jouer un pas, car la
piste principale est en pause. Le rendu dessine la vue par défaut. La vue provisoire se montre dans
ces cas : le rendu n'a pas encore d'image avec tous les objets, le rendu ne peut pas dessiner, le module
`render` est éteint, la machine n'a pas de carte, la scène dépasse `editor.chart.view_boxes_at_most` objets,
ou la personne éteint `editor.view.drawn_by_engine`. Quand un paquet de shaders manque ou qu'une étape est
refusée, le journal de l'éditeur le dit une fois : le paquet ou l'étape, la cause, et quoi faire. La vue le dit
aussi, par une carte posée sur elle tant que le moteur ne la dessine pas ; `editor.state.get` le rend dans
`view_undrawn`. Ce que le moteur refuse à l'éditeur (la source des pas de la vue, celle du débogage, celle de la
fenêtre principale) n'est jamais perdu : l'éditeur le redemande seul après `editor.engine_host.ask_again_ms`, et
dit la raison dans son journal (demande 288).
`editor_display` lit le fait `render.working_color_space` : il suit ainsi l'arrêt et le départ du rendu.

**Précision de réalisation (`rendu-aides`).** Le rendu dessine aussi la grille et les axes du sol, le contour
de l'objet choisi et les poignées. `space.rs` écrit la géométrie des poignées et des arêtes une seule fois :
les deux vues la dessinent, et la souris prend les poignées par elle. L'éditeur donne au rendu trois lots
d'aide à chaque image composée ; le rendu ne refait rien quand ils n'ont pas changé.

### 3.11 Le rapport entre ses composants et `t3dd_ui` : tranché

**Décision.** Les composants relus de l'éditeur **sont** les composants du moteur. Ils vivent dans
`t3dd_controls`, seule écriture de chacun. `t3dd_ui` n'écrit aucun composant : il apporte les
**mécanismes** (monde d'interface retenu dans l'ECS, mise en page, aspects sales, routage des entrées et
focus, dessin par la carte, couche gardée, accessibilité). Quand `docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/039-interface-en-jeu-sommaire-et-validation.md` est validé et ses
lots fusionnés, **chaque composant passe d'un contrat à l'autre en place**, famille par famille :

| Aujourd'hui (`t3dd_controls`) | Après le passage | Ce qui reste tel quel |
|-------------------------------|------------------|-----------------------|
| `draw(canvas, rect)` dessine des pixels | `paint(Painter)` écrit des enregistrements d'instance ; le dessin sur le processeur d'aujourd'hui (`paint`) **est déplacé** dans `t3dd_ui` comme son dessinateur de référence (essais, captures, hôte sans carte) | les formules de `paint`, une seule écriture pour deux exécutants |
| le rectangle donné à la main | `measure` et des règles de mise en page | les tailles de la charte, devenues des défauts de jetons |
| `event(event, rect)` → intention | le même, sur l'événement routé de `t3dd_ui` | les comportements et **leurs essais** |
| `Look::chart` | les jetons résolus de `t3dd_ui` | les valeurs |
| le texte (`text/`) | déplacé dans `t3dd_ui_text` (un déplacement, pas une copie) | la pile et ses caches |

Un composant qui a passé ne garde pas son ancienne forme (pas de doublon, DEC-265) ; un composant pas
encore passé est servi à travers une enveloppe écrite une fois, **dans `t3dd_controls`**, qui réalise
pour lui le contrat de `t3dd_ui` (elle lui prête un rectangle et une image), retirée quand le dernier a
passé.

**Le sens des dépendances.** `t3dd_controls` dépend de `t3dd_ui` et de `t3dd_ui_text`, jamais
l'inverse. `paint` est **déplacé** dans `t3dd_ui::paint::reference` (un déplacement, pas une copie) au
premier lot du passage ; l'enveloppe de l'ancien contrat vit dans `t3dd_controls`, qui réalise le contrat
de `t3dd_ui` pour un composant pas encore passé, et part avec le dernier ; `t3dd_ui` ne connaît pas
l'ancien contrat. `dev.crate_graph.check` le vérifie à chaque lot (aucun cycle, règle 07).

**Pourquoi.** (1) **DEC-265** : refaire les composants dans `t3dd_ui` puis retirer ceux de l'éditeur, c'est
deux écritures de chaque champ pendant toute la transition ; le passage en place n'en a jamais deux.
(2) **DEC-276 (1)** : « la carte graphique prend la suite sans rien jeter ». (3) Ils sont **relus et
essayés** (627 essais), réglés au détail par le mainteneur et comparés à l'éditeur web :
les refaire, c'est refaire ce travail et ses erreurs. (4) Le contrat de
`016-interface-en-jeu/039-interface-en-jeu-sommaire-et-validation.md` §3.5 a été **écrit d'après ces composants** (« `event` rend une intention, `draw`
dessine, l'état vit dans le composant ») : le passage est mécanique. (5) Le mainteneur voit l'éditeur
maintenant, et il ne change pas d'aspect au passage.

**Ce que cela demande à `docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/039-interface-en-jeu-sommaire-et-validation.md`** (à écrire dans le texte de ce design-là, §13.5) : que
son §3.16 lise « la crate des composants est `t3dd_controls`, ses composants passent en place » au lieu de
« dessin réécrit » ; que `t3dd_ui_text` soit faite par le déplacement de `text/` ; que `paint` soit
déplacé dans `t3dd_ui::paint::reference` ; que l'enveloppe de l'ancien contrat vive dans `t3dd_controls`,
`t3dd_ui` ne connaissant pas l'ancien contrat.

### 3.12 Les mires dans l'éditeur

**Le calibreur** est conçu par `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/001-mires-sommaire-et-validation.md`, **décision intégrée 1** (brouillon, à valider par le mainteneur) : le
sous-menu `Outils › Débogage`, l'onglet Calibreur et ses volets, un programme du moteur par mire, piloté
par le lien, aucun programme qui survive à l'éditeur, la fenêtre Réglages qui applique aussitôt et que les
mires suivent en direct. Ce design **ne le réécrit pas** : il en reprend la part éditeur, les temps 0 à 4
(A1.12), sous le nom de lot `calibreur` (l'ancien `calibreur-apercu`), dans les fichiers que `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/001-mires-sommaire-et-validation.md`
A1.12 lui donne, portés sous `crates/t3dd_editor/src/` : `calibrator.rs`, `child.rs` (neufs),
`config.rs`, `engine_settings.rs`, `documents.rs`, `panels.rs`, `sample_data.rs`, `labels.rs`,
`sysmenu.rs`, `command.rs`, la ligne du menu de `shell.rs`, et le `Cargo.toml` de la crate au temps 1 ;
ses commandes sous le préfixe `editor.calibrator.*` (il part après le pas 2, §14.2). Par la demande D
d'`docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/001-editeur-reglages-sommaire-et-validation.md` à `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/001-mires-sommaire-et-validation.md`, l'inscription des ensembles qui manquent (`007-mires-calibreur-dans-l-editeur.md` §3.14.4) et l'écriture des
fichiers passent aux lots L1 et L2 de la fenêtre Réglages : le temps 1 ne garde que l'enfant
`p2-image-d-essai`, sa relance et son image, et part après L1. Ses trois composants
demandés (volets, image reçue, courbe d'un compte) vont dans `t3dd_controls`, au lot `composants-calibreur`
(l'agent des composants, avant le temps 0, §14.2). Le temps 5 (mires d'image
dans des volets) attend la surface partagée de T-EDI-1 et la vue sur le rendu (P3b) : il est écrit dans
le texte de ce design avec le pas 11 (fichiers, commandes, essais), comme `011-affichage-a-l-ecran-et-latence/001-mires-sommaire-et-validation.md` §13.5 le demande.

**Sa mire propre**, `editor-cadence` (`011-affichage-a-l-ecran-et-latence/001-mires-sommaire-et-validation.md` §3.5) : l'éditeur en plein écran, la vue 3D qui tourne,
les panneaux ouverts, sous charge ; jugée par la règle de C-6. Une mire pilote son hôte par le lien : elle
ne peut jouer l'éditeur qu'une fois ses commandes ouvertes (pas 3), et elle est écrite au lot que
`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/001-mires-sommaire-et-validation.md` donne, après `mires-L6`. Son lot côté éditeur est donc **`editeur-cadence`, pas 3b** (§14.2),
sur la vue provisoire, dès `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/001-mires-sommaire-et-validation.md` validé, `mires-L6` fusionné et le pas 3 fusionné ; elle rejuge sur
le rendu du moteur au pas 10. **D'ici là, la cadence se mesure sans la mire** : au pas 1, en plein écran,
par la mesure continue existante (`--spin`) et le journal des images, machine au calme, chiffres publiés
(§12). `bench/editeur-au-repos` et `bench/editeur-vue-3d` jouent le monde d'`editor-cadence` dès qu'il
existe (demande de `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/001-mires-sommaire-et-validation.md` §15) ; d'ici là, la scène d'exemple de l'éditeur.

### 3.13 Sujet par sujet : suivi, pas encore

| Sujet | Suivi | Pas encore |
|------|-------|------------|
| Rôle, flux A (éditer puis annuler) | éditer par commande, valeur typée, un pas par geste, annuler et rétablir | notifications avant et après de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`, historique par document (pas 6) |
| Flux C (au repos) | aucune image, aucun réveil, aucun tick | — |
| Flux D (sélection) | clic résolu sur le processeur, sans attente | par la carte, en P3b |
| Modèle d'exécution | boucle sur le fil principal (exigé par macOS), vue sur plusieurs cœurs, aucun verrou, aucune attente de la carte | le conducteur d'images du moteur (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`) et la fenêtre du moteur (pas 8) |
| Mémoire | aucune allocation par image (essais du §12) | budget de l'historique (pas 6) |
| Risques EDT-R1 à R17 | §7 | — |
| Actions pilotables | presque toutes par commande | ouvrir, choisir et fermer un document, tirer une poignée, et le reste de l'inventaire du §9 : commandes neuves au pas 2 ; ouvertes au-dehors au pas 3 |
| Application de bureau | menus, fenêtres, alertes, boîtes, surfaces, boutons du système, densités par écran | le menu du clic droit et les bulles du système, les notifications (pas 8b) ; la place des fenêtres par écran (pas 5) ; Windows et Linux (pas 8, 9) |
| Outils de débogage, réglages appliqués aussitôt | — | lot `calibreur`, temps 0 |
| Pièces d'interface | les dix-sept comportements, dans les composants (tableau du §2) | la racine tapée (EX-28) |

### 3.14 Module au choix ou socle (DEC-101)

L'éditeur n'est **jamais dans un jeu livré** (T-EDI-2) : `t3dd_editor` déclare l'hôte « éditeur »
(`001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.2), et le contrôle du graphe d'un jeu refuse un module de ce seul hôte
(`dev.crate_graph.check`, « a module of the editor only »).

**L'éditeur ne lie pas `t3dd_project`**, un outil qu'aucun hôte ne lie (`001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.2). Il lie `t3dd_project_settings` (`001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` l'ancien texte `071-les-reglages-project-declares-dans-une-crate-qu-un-hote-lie` (archive), `kind = "tool"`, refusé dans le graphe d'un jeu), qui ne tient que les six ensembles `project.*` ; ses lignes entrent dans la fenêtre Réglages à L3c (jusque-là, les lignes du projet attendent, grisées, et disent pourquoi, comme une ligne que le moteur ne déclare pas encore). **E2 ne lie pas `t3dd_project`.** L'éditeur lie aussi `t3dd_process_transport` (`kind = "tool"`, de même), jamais un jeu.

`t3dd_controls` est un **module au choix** d'un projet (DEC-101, question 5 de `docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/039-interface-en-jeu-sommaire-et-validation.md`),
éteint par défaut dans un jeu neuf tant que `t3dd_ui` ne le sert pas : non pris, il n'est pas dans le jeu ;
pris, il ne coûte rien tant qu'aucun composant n'est affiché (aucun fil, aucune mémoire réservée hors des
composants créés). L'essai le prouve au lot d'entrée (§12). **Ce qu'elles pèsent** est mesuré au lot E1
et au lot E2 (taille du code compilé de chaque crate, temps de construction par `bench/temps-de-build`)
et publié.

### 3.15 Très petite et très grosse machine (DEC-105, DEC-141, DEC-148)

La vue provisoire coupe ses rangées en autant de bandes que la règle le dit, données aux fils lus au
démarrage : sur un cœur, une bande par le fil de la boucle ; sur beaucoup de cœurs, plus de bandes, chaque
bande gardant ses tampons. La définition de l'image est celle de la fenêtre, lue du système ; la cadence,
celle de l'écran, lue (`screen_period_ms`), 60 images par seconde supposées seulement quand l'écran n'en
dit aucune. Une densité par écran. Sur un écran à haute cadence, le compteur et la vue suivent sa période.
Rien n'est supposé de la machine, sauf deux points levés à l'entrée : les chemins des polices de macOS
écrits dans le code (`text.rs`, `test_kit.rs`, `text/tests.rs` au lot E1 ; `args.rs`, et les essais de
`config.rs` et `editor_windows.rs` au lot E2), remplacés par la recherche de Fontique ; et les
dépendances du texte tirées sous macOS seul (E1).

### 3.16 Table des chemins (DEC-142, DEC-148)

| Capacité demandée | Windows et Xbox (D3D12) | Linux et Android (Vulkan) | macOS, iOS et iPadOS (Metal) | PlayStation | Autres | Chemin de repli | État |
|-------------------|-------------------------|---------------------------|------------------------------|-------------|--------|-----------------|------|
| Fenêtre, boucle, entrées | `winit` (pas 8 : `t3dd_platform`) | `winit` (X11, Wayland) | `winit` | sans objet (pas d'éditeur sur console) | — | mode sans fenêtre (pas 4) | macOS mesuré ici ; ailleurs conçu sans être mesuré |
| Présenter l'image de l'éditeur | `t3dd_present` sur D3D12 (pas 9) | `t3dd_present` sur Vulkan (pas 9) | pont vers Metal aujourd'hui, `t3dd_present` au pas 9 | — | — | sans carte : mode sans fenêtre | macOS mesuré ici ; bloqué visible ailleurs jusqu'au pas 9 (l'éditeur le dit et propose le mode sans fenêtre) |
| N'envoyer que ce qui a changé | `Present1` et ses rectangles sales ; copie des seuls rectangles vers l'image gardée | `VK_KHR_incremental_present` ; même copie | copie des seuls rectangles dans l'image de sortie gardée (Metal n'a pas de présentation partielle) | — | — | image entière | conçu ; mesuré ici au pas 1 |
| Menus du système | barre native de la fenêtre (`muda`, puis `system_ui` au pas 8b) | menu du bureau (`muda` sous GTK ; `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` question 13 ; `system_ui` au pas 8b) | barre de menus du système (`muda`, puis `system_ui`) | — | — | menus dessinés dans une fenêtre sans cadre | macOS mesuré ici |
| Menu du clic droit | menu du système par `system_ui` (`fenetre-menu-natif`, pas 8b) | aucun du système : le nôtre dans une fenêtre de la réserve (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md`, demande 26 (c)) | menu du système par `system_ui` (pas 8b) | — | — | le nôtre dans une fenêtre sans cadre (aujourd'hui partout) | aujourd'hui le nôtre ; conçu, pas mesuré |
| Bulles d'aide | bulle du système (FW12, `fenetre-bulles-systeme`, pas 8b) | la nôtre (pas de bulle du système) | bulle du système (FA9, pas 8b) | — | — | la nôtre dans une fenêtre que le pointeur traverse ; la bulle à courbes du compteur, la nôtre partout | la nôtre, sous macOS et Windows aussi, d'ici le temps des bulles du pas 8b (`editor.tooltip.host = own` par défaut, réponse du mainteneur du 2026-12-03, §13.4), puis celle du système ; la bulle à courbes du compteur, la nôtre partout ; conçu, pas mesuré |
| Notifications | notification du système (`system_ui`, pas 8b) | idem (portail) | idem | — | — | aucune dessinée : le refus est dit au journal | conçu, pas mesuré |
| Alertes et boîtes de fichiers | `system_ui` | portail du bureau (`ashpd` par `system_ui`) | feuilles et panneaux du système (`system_ui`) | — | — | boîte à nous dans une fenêtre du système | macOS mesuré ici |
| Texte et polices | Fontique (DirectWrite), compilé et essayé en CI dès E1 | Fontique (Fontconfig), idem | Fontique (Core Text) | — | — | la police à points (`font.rs`) quand aucune police ne se lit | macOS mesuré ici ; Linux et Windows essayés en CI (E1), pas mesurés |
| Boutons du système sur notre en-tête | `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` 15 (zones répondues au système), par `system_ui` au pas 8a | idem | pont (F35, F36) par l'adaptateur de l'éditeur, puis par le service `system_ui` au pas 8a | — | — | barre de titre du système | macOS mesuré ici |

