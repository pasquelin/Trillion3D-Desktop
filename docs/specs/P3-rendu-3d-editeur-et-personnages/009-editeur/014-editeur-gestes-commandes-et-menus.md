# Éditeur : gestes, commandes et menus

## Les gestes sans commande, laissés par la finition de l'aperçu

**Point 1 — un geste abandonné au début de la fabrication d'un monde (M3, M1).** Quand un monde
commence à se faire (`editor.swarm.add`, par la fenêtre, une touche, un menu du système, le terminal), les
commandes qui modifient le monde sont refusées (`editor.making`) jusqu'à sa fin. Ce qui était en cours se
traite selon sa nature :

- (a) **un geste tiré** — la position tirée dans son champ, une poignée de la vue, la couleur tirée dans le
  sélecteur — est **abandonné et remis en place** : l'entité reprend la valeur qu'elle avait au début du
  geste, écrite directement sur le monde (`app.rs` `give_up_edits`, puis `GivenUp::put_back` par
  `swarm.place` et `swarm.paint`), **sans commande, sans pas d'annulation, sans ligne de journal**.
  Décision du conducteur (DEC-090 ; DEC-277, la logique d'usage : `[à vérifier]`). Pourquoi pas une commande : la fabrication refuse
  justement les commandes qui modifient le monde, et la remise d'un geste jamais validé n'est pas une
  action de la personne ; passer par une commande ferait soit refuser la remise, soit ouvrir une porte
  dans la règle de refus. C'est la **seule écriture sur le monde hors d'une commande** : elle entre à
  l'inventaire du §9 (« Les gestes encore sans commande »), avec ce que le pas 2 en fait (l'essai
  `every_gesture_of_the_self_test_is_a_command_in_the_calls_log` la nomme comme seule exception admise et
  rougit sur toute autre), et à l'écart du §13.1, levé au pas 6, où le geste est une transaction ouverte
  du moteur que le début de la fabrication annule par le moteur lui-même. Les autres remises en place
  (Échap, perte du focus pendant un geste) restent des commandes ;
- (b) **un texte en cours de frappe** — le nom dans les Détails, le renommage d'une ligne de l'arbre, la
  position tapée, la saisie hexadécimale ou par canal de la couleur — **n'est pas jeté** : il est validé au
  moment où la fenêtre appelle la demande du monde, comme quand on quitte le champ, chacun par
  sa commande ordinaire et pour l'entité pour laquelle il a été tapé, appliqué avant le monde par la même
  frontière ; aucun champ ne reste grisé en saisie. Un sélecteur de couleur où l'on tape se ferme en gardant
  sa couleur. Un texte commencé après cet appel, dans la même image, est abandonné comme un geste. Le
  terminal (pas 3) passera par le même point. Décision du conducteur (DEC-090), précisée le 2026-12-05
  après la relecture de la voie grise, qui perdait ou détournait le texte ; codée sur la branche de la
  finition (`Running::leave_typed_edits`, `Action::asks_world`) ;
- (c) **une touche qui modifie le monde ne fait rien pendant une fabrication** (décision du conducteur,
  DEC-090) : sa commande, refusée, laisse remonter la touche (EX-42) ; la ligne du menu qui la porte est grisée et dit pourquoi
  (« monde en fabrication »), comme les contrôles de la vue, la palette, l'Historique et les champs ;
  une seule règle les grise, `Editor::edits_refused`, qui vaut aussi pour un monde demandé plus tôt dans
  la même image.

**Point 2 — les touches du vol (M4, m2).**

- (a) **Une direction du vol ne prend qu'une touche seule** : une lettre qui a une majuscule, ou une
  touche nommée (flèche, Espace) ; sans modificateur. Les six directions (W/↑, S/↓, A/←, D/→, E, Q) sont
  des raccourcis déclarés, portée « vol » (`KeyContext::Flight`), qu'on change à la page des raccourcis,
  par `editor.shortcut.set` et dans le fichier ; une combinaison avec un modificateur, ou un signe que Maj
  change (`1` qui tape `!`), y est refusée et le refus est dit en quinze langues (`command.rs` `may_hold`,
  `BAD_KEYS` ; `config.rs`, la capture). **Pourquoi** : Maj (accélérer) et Option restent tenus pendant un
  vol, et l'aperçu lit la touche par le signe qu'elle tape (`logical_key`), que ces deux touches changent ;
  une direction donnée avec un modificateur ne serait plus reconnue, ou ferait aller dans un autre sens
  (V1, V2 de la relecture). Le vol n'est jamais pris avec ⌘ ou Contrôle. C'est une **restriction de la
  promesse validée** d'EX-32 (« toute touche » : une combinaison avec ou sans modificateurs est
  acceptée) : EX-32 passe à « en partie » (§2) et l'écart est suivi au §13.1. **Ce qui la lève, au pas 2**
  (la table des raccourcis en données de commandes) : une direction se lit par sa **touche physique**
  (`KeyEvent::physical_key` de winit, la place de la touche sur le clavier, que ni la disposition ni Maj ni
  Option ne changent ; documentation de winit 0.30.13, https://docs.rs/winit/latest/winit/event/struct.KeyEvent.html,
  lue le 2026-12-05) et par ses modificateurs autres que la touche d'accélération ; toute combinaison sans ⌘ ni Contrôle est alors acceptée, sauf une qui tient la touche
  d'accélération (elle serait la vitesse, pas une direction) ; ces deux refus restent, dits à la page et par
  `editor.bad_keys` : **une restriction durable d'EX-32, soumise au mainteneur à la validation de cette
  précision (DEC-264)** ; elle est posée en question au §13.4, à son retour (DEC-090), l'écart restant
  suivi au §13.1. L'éditeur web lit déjà ses directions par la touche physique, sans
  modificateur (`shared/domain/shortcut.ts`, `DEFAULT_MOTION`, commit `7a9fe9d0`) : le moteur fera plus ;
- (b) **Maj accélère, et reste une touche fixe d'ici le lot E2** (choix du conducteur au tour 1 de la
  relecture, tranché ici). L'éditeur web garde lui aussi Maj gauche, fixe (`shared/domain/shortcut.ts`, `DEFAULT_MOTION`, commit
  `7a9fe9d0` : les touches du vol n'y ont aucune surcharge), avec un facteur 3 réglable de 1 à 10.
  **Tranché : une touche en dur (règle 10), pas un raccourci du vol.** Raison : EX-32 fait valider une capture par la
  première touche qui n'est **pas** un modificateur ; un raccourci ne peut donc pas tenir Maj seule, et en
  faire un demanderait une capture à part pour une touche tenue, que la spec ne décrit pas. La touche qui
  accélère n'est pas une action jouée à l'appui mais un état tenu : elle devient **un réglage**,
  `editor.navigation.boost_key` (choix `shift`, `alt`, Option sous macOS ; défaut `shift`, l'une ou
  l'autre touche Maj ; ni Contrôle ni ⌘, qui ne prennent jamais le vol), avec son facteur `editor.navigation.boost_factor` (défaut 3, bornes 1 à 10, du web), tous
  deux au lot E2 (§9 « Réglages ») ; l'écart à la règle 10 se ferme alors ; le moteur fera plus que le web. Lu dans `navigation.rs` (`Flight::step`, la Maj lue sur les modificateurs de
  l'image) et `theme.rs` (`FLY_BOOST`).

**Point 3 — la surface de commande (M5).** Six commandes neuves de la finition entrent au tableau du §9,
sous leur nom d'après le pas 2 : `editor.camera.move_head`, `editor.camera.step` (erreur
`editor.no_way`), `editor.camera.move_across`, `editor.camera_speed.set`, `editor.visibility.set_chosen`
(erreurs `editor.none_chosen`, `editor.making`, `editor.gone`), `editor.history_step.set` (erreurs
`editor.no_history`, `editor.making`, `editor.unknown`, `editor.gone`), avec leurs arguments ; et
`editor.shortcut.set` (erreur `editor.bad_keys`), qui existait avant la finition et manquait au tableau.
Les bornes de leurs arguments viennent des réglages du point 4. **Marque destructive** (PIL-9 ; DEC-270, DEC-274) : `editor.history.clear`, qui ne se défait pas par
nature, prend la classe `destroy` (`007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §3.4, la marque de DEC-270), si bien qu'un appel par nom
(terminal et MCP au pas 3) demande l'accord comme l'alerte de la fenêtre ; sa réponse et le journal disent
« cette action ne peut pas être annulée ». `editor.entity.remove` reçoit `destructive` avec son retour
`way_back = step` dès que `t3dd_command` admet `destructive` hors de `external`, comme `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §3.3
l'écrit (décision intégrée 43, point 60 (a)) ; d'ici là, l'écart est au §13.1 et la demande au §13.5. (Décision du
conducteur, 2026-12-05 : `destroy` pour `editor.history.clear`, en cours de code sur la branche de la
finition ; `editor.entity.remove` reste sans marque dans ce lot.)

**Point 4 — les réglages (M6).** `editor.tooltip.delay_ms` passe à **1 000 ms** (DEC-287, sans nouvelle
mesure ; §3.3 et la ligne de la table). Dix réglages neufs entrent à la table « Réglages » du §9, chacun
avec son défaut et sa provenance (le web, `stores/bindings.ts`, `engine/navigationMath.ts`,
`engine/navigation.ts`, commit `7a9fe9d0` ; l'aperçu, `theme.rs:371-410`) : `editor.navigation.fly_speed`
(4 m/s, bornes 0,5 à 200), `editor.navigation.boost_factor` (3), `editor.navigation.boost_key` (`shift`),
`editor.navigation.orbit_turn_per_height` (2π), `editor.navigation.look_turn_per_point` (0,005 rad),
`editor.navigation.walk_seconds_per_point` (0,01 s), `editor.navigation.dolly_points_per_step` (60),
`editor.navigation.fly_step_most_ms` (100 ms), `editor.camera.travel_most_m` (10⁶ m) ; et, après la
conformité de la précision (m7), `editor.navigation.speed_choices` (les douze vitesses du web), la liste
« Vitesse » de l'aperçu n'en offrant que cinq (écart au §13.1, lot E2). Les bornes
marquées « choix de l'architecte » ne viennent d'aucune source : elles encadrent largement le défaut et se
changent dans le texte de ce design si un usage le demande. Aujourd'hui ce sont des constantes nommées de `theme.rs` :
c'est l'écart B déjà déclaré (« les valeurs sont des constantes ou des options de lancement »), qui se
ferme au lot E2 avec les autres réglages `editor.*` (§13.1, une ligne à part pour la navigation).

**Point 5 — le suivi (M7, M8).** Les quatre décisions prises en l'absence du mainteneur (point 1 (a), point
2 (a), point 2 (b), point 1 (c)) et la liste des écarts C restants, un par un avec ce qui les ferme, sont
écrites en tête de « Où on en est » de `docs/specs/A-FAIRE-DANS-L-ORDRE.md`, le 2026-12-05 (DEC-090, DEC-266).

**Ce que cette précision touche** : §2 (EX-32), §3.3 (la bulle), §3.6 (le nombre de commandes), §9 (le tableau
des commandes, l'inventaire des gestes sans commande, la table « Réglages », les constantes gardées),
§13.1 (six lignes), §13.4 (une question au mainteneur), §13.5 (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`), §14.1 (E0, E2), §14.2
(pas 2, 5 et 6). Rien d'autre ne change ; le statut
et le bloc « Validation » ne changent pas.

## Le pas 2 : l'inventaire des gestes, les données gardées, les commandes neuves, les menus et raccourcis en données

**Point 1 — l'inventaire complet des gestes sans commande** (lu à `2448fe18f` : chaque `Hit` de `ui.rs` et sa suite dans `app.rs` `play`, chaque intention rendue par un composant et lue par `app.rs`, `panels.rs`, `documents.rs`, `view_tools.rs`, `editor_windows.rs`, `config.rs`, chaque ligne de `shell::MENUS` et de `sysmenu.rs`, chaque touche de `command.rs` `KEYS`, chaque événement de fenêtre de `app.rs` `window_event`, `settings_event`, `editor_window_event`, `panel_window_event`). Il **remplace** le tableau « Les gestes encore sans commande » du §9 et le complète ; chaque ligne d'avant y est. **Dix-neuf gestes ; douze commandes neuves ou étendues (dix neuves, deux étendues)** :

| # | Geste | Où dans le code (`2448fe18f`) | Commande au pas 2 |
|:-:|-------|-------------------------------|-------------------|
| 1 | ouvrir un document : la carte d'un récent (son bouton, sa tuile ouverte), `Fichier › Documents récents`, `--open document.N` | `app.rs` `play` (`Hit::RecentOpen`), `menu_event` (`sysmenu::recent_of`), `panels.rs` `library_tiles_event` (`TileIntent::Open`) → `Documents::open_document` | `editor.document.open {document}` (neuve) |
| 2 | choisir l'onglet d'un document (la bande, la liste du débordement) | `documents.rs` `event_band`, `event_surface` (`TabIntent::Choose`) | `editor.document.choose {tab}` (neuve) |
| 3 | fermer l'onglet d'un document | `documents.rs` `event_band` (`TabIntent::Close`) | `editor.document.close {tab}` (neuve) |
| 4 | tirer une poignée entre deux zones | `app.rs` `give_sash`, qui écrit `session.editor.layout.sizes` | `editor.layout.size.set {edge, size}` (neuve), un appel par image pendant le geste |
| 5 | replier ou rouvrir une section d'un panneau (propriétés, réglages du jeu, qualité, génération), toutes d'un coup (le bouton de la tête), la famille des récents de l'accueil, une catégorie de la palette | `app.rs` `play` (`Hit::Fold`, `Hit::FoldAll`, `Hit::RecentFold`), `panels.rs` `Folds::toggle`, `FoldPlaces::fold_all`, `Shelves::fold_all` | `editor.fold.set {panel, section, open}` (neuve) ; le bouton « tout » en joue une par section |
| 6 | un choix gardé par une liste d'une barre d'outils de la vue : le mode, le pas de la grille, de l'angle, de l'échelle | `view_tools.rs` `ViewTools::chose` (`self.chosen.mode`, `self.chosen.numbers`, `ToolAsk::None`) | `editor.view_tool.set {list, line}` (neuve) |
| 7 | montrer les fichiers en grille ou en liste ; la taille de leurs tuiles | `app.rs` `take_bar` (`BarIntent::View`, `BarIntent::Tile`) | `editor.files_view.set {grid, tile}` (neuve) |
| 8 | créer une collection (le « + » de la colonne des dossiers) | `app.rs` `give_folders` (`inputs.collections.push`) | `editor.collection.create {name}` (neuve), rend son rang |
| 9 | la valeur d'une liste d'un panneau qui ne porte pas de réglage du moteur (l'ordre de l'arbre, la famille et l'opération de la génération, la vue du jeu…) | `app.rs` `choose_in_list` (`inputs.list_chosen`) | `editor.field.choose {field: "list.<nom>", value}` (neuve) |
| 10 | le fichier choisi dans un champ de fichier (le ciel de la scène, les fichiers des réglages du jeu) | `app.rs` `take_asset` (`inputs.asset_chosen`) | `editor.field.choose {field: "asset.<rang>", value}` |
| 11 | le modèle de la génération | `app.rs` `give_focused` (`Hit::Model`, `inputs.model_chosen`) | `editor.field.choose {field: "model", value}` |
| 12 | la valeur validée d'un champ d'un formulaire d'exemple (génération, personnage, qualité, monde, effets, ciel, HLOD) | `panels.rs` `give_form` (l'intention de `Form::event_form` jetée) | `editor.field.choose {field: "form.<rang>.<champ>", value}` à `Committed` et `Cancelled` ; ce qui est tapé avant reste au champ |
| 13 | la sorte et le modèle choisis d'une bibliothèque (l'accueil, la bande), la catégorie de la palette | `panels.rs` `library_column_event`, `library_tiles_event` (`view.kind`, `view.template`) ; `Shelves` (sa catégorie) | `editor.field.choose {field: "library.<place>.kind"`, `"library.<place>.template"`, `"palette.category", value}` |
| 14 | tenir ou lâcher un axe d'un vecteur (le cadenas d'un axe, gardé par entité) | `app.rs` `give_vector` (`VectorIntent::Held`, `inputs.held_axes`) | `editor.field.choose {field: "axis_held.<axe>", value, entity}` : le champ `entity` est l'argument de l'entité, facultatif ailleurs |
| 15 | faire défiler un panneau autre que l'arbre de la scène (la palette, les propriétés, les réglages du jeu, la qualité, les dossiers et la liste des fichiers, les tuiles, le journal, l'historique, les formulaires) | `app.rs` `wheel`, `panels::Scroll::by`, les `ScrolledTree` et `Tiles` de chaque panneau | `editor.scroll.move {panel, lines}` étendu (le panneau en argument ; sans lui, l'arbre de la scène, comme avant) |
| 16 | ouvrir un dossier de projet | aucun geste ne le joue à `2448fe18f` : la ligne « Ouvrir un projet » du choix du projet et `Fichier › Ouvrir un projet…` sont grises (`shell.rs`) | `editor.project.open {folder}` (neuve) ; la ligne du choix du projet l'appelle avec le dossier que la boîte du système rend (`asks.rs`) ; la lecture du dossier se fait hors de l'image (le fil de lecture d'`editor_windows.rs`) ; le projet ouvert entre en tête des récents, qu'il garde |
| 17 | la page, la recherche et la ligne de la fenêtre Réglages : une page choisie dans sa liste, une recherche tapée, `Aide › Raccourcis` qui ouvre la page des raccourcis, `--settings <page>`, `--open <ligne>` | `config.rs` `Config::choose`, la recherche ; `app.rs` `menu_event` (`self.config_page = Some(PageId::Shortcuts)`), `follow_settings` (`config_page`, `config_press`) | `editor.settings.open {page?, search?, name?}` étendu (une seule extension, accordée avec `001-editeur-reglages-sommaire-et-validation.md` §9 et son décision intégrée 2, point 16) |
| 18 | les événements de fenêtre qui changent ce que l'éditeur garde : le plein écran pris ou quitté par le bouton vert du système ; la fenêtre Réglages, une fenêtre de l'éditeur fermées par leur bouton du système ; une fenêtre qui ne s'ouvre pas | `app.rs` `fullscreen_from_window` (`editor.fullscreen = filled`), `follow_settings` (`settings_open = false`), `follow_windows` (`windows[place] = false`), `close_*_by_system` | les commandes qui existent : `editor.fullscreen.set`, `editor.settings.close`, `editor.window.set {open: false}` |
| 19 | **la remise en place d'un geste abandonné au début de la fabrication d'un monde** | `app.rs` `give_up_edits`, `GivenUp::put_back` | **aucune** : la seule exception (décision intégrée 1, point 1 (a)), nommée par l'essai, levée au pas 6 |

**Ce qui n'est pas une action** (le §9 le dit ; le lot le précise sur ce qu'il a lu) : le survol, le focus et la zone qui a la main (`hand.rs`, `editor.focused`), une liste ou un menu ouvert, les touches tapées dans un champ avant sa validation, la poignée tenue ; **les champs d'une boîte de dialogue que l'éditeur oublie en la fermant** (la fenêtre « Nouveau document » : sa sorte, son modèle, son nom, son dossier, tant que sa création n'existe pas ; la recherche de la fenêtre Modules ; l'ordre du tableau des Licences) ; la tuile sous le pointeur et la carte d'un récent choisie avant d'être ouverte ; les volets de la barre d'état. Ce que l'éditeur garde au-delà du geste ou de la boîte est une donnée gardée, écrite par une commande.

**Point 2 — les données gardées ne s'écrivent que dans l'application d'une commande.** Elles passent dans une seule structure, `Kept` (`session.rs`), champ privé de `Editor` : la lecture par `Editor::kept()` (partout), l'écriture par `Editor::kept_mut(Writ)` seulement. `Writ` est un jeton vide dont le seul constructeur est privé à `command.rs` : seuls les gestionnaires des commandes en font un. **Le compilateur garde la règle** : une écriture hors d'une commande ne compile pas. `Kept` tient l'entité choisie, l'outil, les panneaux ouverts, la disposition et ses tailles, la vue agrandie, le défilement de chaque panneau, la racine de l'arbre, les branches des dossiers, le dossier et son ordre, la façon de compter du compteur, le plein écran, les recherches, la fenêtre Réglages et ce qu'elle montre, les fenêtres de l'éditeur, les modules, les parties de la scène, les filtres du journal ; et, neufs, les documents (ouverts, choisi, récents), les sections repliées, les choix des barres de la vue, la vue des fichiers, les collections, les valeurs des champs d'exemple, les axes tenus, le projet et ses récents. **Restent hors de `Kept`**, écrits par la boucle, parce qu'ils ne sont pas un choix de la personne : la caméra pour ce qui suit la fenêtre (son objectif, `set_lens`) et le réglage (sa vitesse au changement de `editor.navigation.fly_speed`), la profondeur de l'historique (son réglage) et le document devant (qu'il lit des documents gardés), le monde demandé et le monde en fabrication, le focus, les demandes à la boucle qu'elle consomme (ramener une fenêtre devant, vider le journal). **L'essai** `every_gesture_of_the_self_test_is_a_command_in_the_calls_log` (`selftest.rs`) : l'auto-essai compare, à chaque image, une copie de `Kept` et la version des éditions du monde à celles de l'image d'avant ; un changement sans aucun appel appliqué depuis fait échouer l'auto-essai en nommant le geste, sauf l'image où une remise en place a eu lieu (la seule exception, nommée) ; l'essai unitaire joue cette règle sur des images données, la faute posée (un changement sans appel) rouge, l'exception verte. L'auto-essai en fenêtre la joue sur chaque geste de son script, à la passe groupée.

**Point 3 — les commandes neuves.** Toutes de classe `control`, aucune destructrice, aucune ne s'annule (ce sont des données de l'éditeur, jamais d'un document : §2, Q-2 à Q-5) ; chacune a son plan d'essai à blanc, qui refuse comme l'application refuserait et dit en une ligne ce qui changerait ; chacune a son essai, vu rouge avec sa faute posée puis vert.

| Commande | Arguments | Refus | Effet |
|----------|-----------|-------|-------|
| `editor.document.open` | `document` (rang parmi les documents du projet) | `editor.unknown` | ouvre le document, ou choisit son onglet s'il l'est ; il passe en tête des récents |
| `editor.document.set_chosen` | `tab` | `editor.unknown` | choisit l'onglet |
| `editor.document.close` | `tab` | `editor.unknown` | ferme l'onglet ; le suivant est choisi à sa place, sinon le précédent ; aucun : l'accueil |
| `editor.layout.size.set` | `edge` (le rang de la poignée, `ui::Edge::ALL`), `size` (points pour une colonne et la bande basse ; part de 0 à 1 pour un partage de moitiés) | `editor.unknown`, `editor.bad_size` (hors des bornes de la charte : `column_least` à `column_most`, `split_range`) | règle la taille ; la disposition suit à l'image ; pendant le geste, la zone suit le pointeur à l'écran aussitôt (l'écho, hors de `Kept`, comme le texte tapé avant validation) et un seul appel part par image (le dernier point, comme la caméra, décision intégrée 11, point 4) |
| `editor.fold.set` | `panel` (rang ; `PANEL_COUNT` : l'accueil), `section` (0 à 31 : un bit d'un mot, une borne fixe de structure ; au-delà, refusé aussitôt par les bornes des arguments), `open` | `editor.unknown` | replie ou rouvre la section |
| `editor.view_tool.set` | `list` (le rang de la liste dans la barre du haut de la vue), `line` | `editor.unknown` | garde le choix de la liste (le mode, le pas de la grille, de l'angle, de l'échelle) |
| `editor.files_view.set` | `grid`, `tile` (côté des tuiles en points ; 0 : celui de la charte ; sinon de `controls.look.tile_least` à `tile_most`) | `editor.bad_size` | la façon dont le panneau des fichiers les montre |
| `editor.collection.create` | `name` | `editor.no_name`, `editor.full` (les collections gardées tiennent `editor.collections_most`) | une collection neuve, rendue par son rang (`{rank}`) |
| `editor.field.set` | `field` (le nom du champ, table du point 1, lignes 9 à 14 : `list.generation.family`, `form.0.1`…), `value` (en mots : un rang, un nombre, un texte, `true`), `entity_index` et `entity_generation` (pour un axe tenu ; zéro : aucune entité) | `editor.unknown_name` (aucun champ de ce nom), `editor.setting_refused` (une valeur qui ne lui va pas), `editor.gone` | la valeur du champ ; un champ qui porte un réglage du moteur n'est pas un des siens : il s'écrit par `setting.set` (refusé ici, son nom dit) |
| `editor.project.open` | `folder` ; `opened` (`false` par défaut : la fenêtre seule le dit `true`, une fois le dossier lu) ; `discard` (`false` par défaut : oublie les changements non enregistrés de la scène) | `editor.no_name` ; `editor.unsaved` (une scène non enregistrée, sans `discard`) ; `editor.making` ; `editor.changing_project` (un changement est en cours) ; `editor.not_read` (`opened` pour un dossier que la fenêtre n'a pas lu) ; un dossier illisible, dit au journal à la lecture, hors de l'image | sans `opened` : le dossier demandé, lu hors de l'image ; avec : le projet lu entre en tête des récents, le choix et le défilement du navigateur repartent ; l'hôte y redémarre sans fermer l'éditeur (spec 356) ; `editor.project.get_change` dit l'étape |
| `editor.recent_project.remove` | `folder` | `editor.no_name`, `editor.unknown_name` (aucun récent de ce dossier) | le projet quitte les récents ; la fenêtre l'appelle pour un récent dont le dossier n'existe plus, comme « Ouvrir récent » des systèmes |
| `editor.scroll.move` (étendue) | `panel?` (rang ; sans lui : l'arbre de la scène), `lines` | `editor.unknown`, `editor.bad_size` (un nombre de lignes qui n'en est pas un) | fait défiler la place de `lines` lignes de la molette, depuis la place montrée, bornée à sa fin (ou à `editor.scroll_unknown_most` tant qu'elle n'est pas connue) |
| `editor.settings.open` (étendue) | `page?` (le nom d'une page, `page_named`), `search?`, `name?` (le nom d'une ligne : sa page, défilée jusqu'à elle, le focus sur son contrôle), `in_place` (`false` par défaut ; `true` : la fenêtre ouverte reste où elle est, ce que la fenêtre demande pour elle-même) | `editor.unknown_name` (aucune page, aucune ligne de ce nom — pour une ligne du moteur avant le schéma, gardée puis jouée à sa venue, `docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/001-editeur-reglages-sommaire-et-validation.md` décision intégrée 2, point 16) | ouvre la fenêtre, ou la ramène devant, sur ce qu'elle nomme ; sans argument, comme aujourd'hui |

L'essai `open_by_name_scrolls_to_the_line_and_focuses_it` (`config.rs`) : la fenêtre ouverte par le nom d'une ligne, sans être montrée, est sur la page de la ligne, défilée de façon que la ligne soit entière dans la vue, et le focus est sur son contrôle ; faute posée : le défilement oublié, rouge. `--settings <page>` et `--open <ligne>` passent par cette commande ; `--open` d'une ligne du moteur avant le schéma est **gardée, puis pressée** : son nom attend la venue du schéma (décision intégrée 2, point 16, d'`docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/001-editeur-reglages-sommaire-et-validation.md`), puis la ligne est pressée comme celle d'une liste de l'éditeur (le geste de `--open`, le point de la ligne de commande de `play_as_a_person`).

**Point 4 — la table des menus et des raccourcis en données de commandes** (§3.3, Q-11 ; `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §3.10). Chaque `Action` dit sa commande par sa `CommandRef` (la constante `REF` que la macro des commandes engendre : une commande forcément inscrite), plus par un texte : `Action::command()` ; `Action::request` en prend le nom. La table des menus (`shell::MENUS`), les touches (`KEYS`), les actions qu'une touche joue (`BOUND`), les barres de la vue, les menus du clic droit et le choix du projet ne nomment que des actions, donc des commandes. **La parité interne** : l'essai `every_row_key_and_button_names_a_command_of_the_registry` parcourt toutes ces liaisons et résout chacune par le registre gelé (`Registry::resolve`) ; une liaison qui ne résout pas une commande inscrite le fait échouer (la faute posée : une `CommandRef` d'un nom absent). **Le raccourci par son nom** (PIL-1, la ligne d'`editor.shortcut.set` au §9) : chaque action qu'une touche joue a un nom stable, celui de sa commande, suivi de `:` et d'une variante quand deux actions jouent la même commande (`editor.camera.step:forward`, `editor.tool.set:move`, `editor.camera.move:turn_left`) ; `editor.shortcut.set {action}` prend ce nom (un nom inconnu : `editor.unknown`) ; le fichier des raccourcis s'écrit par noms (version 2) et lit encore la version 1 (par numéros, qui ne changent pas), pour que les raccourcis d'une personne ne se perdent pas.

**Point 5 — les directions du vol lues par la touche physique** (décision intégrée 1, point 2 (a), ce qui la lève ; codé, point 9). Une direction se lit par la place de la touche sur le clavier (`KeyEvent::physical_key`, documentation de winit 0.30.13, relue le 2026-12-12) et par ses modificateurs **moins la touche d'accélération** (`editor.navigation.boost_key`). La capture d'une direction garde la place de la touche pressée (son signe sur la disposition de référence, `place_sign`), non le signe qu'elle tape : sous une disposition AZERTY, la touche à la place de W reste « avant ». **Admise** : toute combinaison sans ⌘ ni Contrôle (une lettre, un chiffre, un signe, avec ou sans Option ou Maj, quand ni l'une ni l'autre n'est la touche d'accélération). **Refusée**, dits à la page et par `editor.bad_keys` comme aujourd'hui : une combinaison avec ⌘ ou Contrôle, et une qui tient la touche d'accélération — **les deux refus que la décision intégrée 1 soumet au mainteneur (§13.4), inchangés** ; l'écart du §13.1 se réduit à eux. EX-32 reste « en partie » jusqu'à sa réponse.

**Point 6 — la remise en place d'un geste abandonné** reste la seule écriture sur le monde hors d'une commande (décision intégrée 1, point 1 (a)) : la boucle note l'image où elle a lieu (`given_back`), que l'essai du point 2 nomme comme sa seule exception ; toute autre écriture le fait échouer.

**Point 7 — `preview` → `editor`.** Le module du registre, les noms des commandes, des types de leurs arguments (`editor.entity_args`…), des codes d'erreur (`editor.making`…), les essais, le journal des événements, les commentaires et les textes d'origine des réglages (« la valeur de l'aperçu » devient « la valeur de la première version de l'éditeur ») ; le module Rust des commandes s'appelle `commands` (`command::commands::SET`), pour ne pas prendre le nom du module `crate::editor`. Aucun alias : l'ancien nom part dans le lot. Critère : aucune occurrence du mot dans `crates/t3dd_editor`.

**Point 8 — les sources de la méthode (DEC-313)**, lues le 2026-12-12 :

- *Menus et raccourcis comme données qui nomment une commande.* Visual Studio Code, `contributes.keybindings` et `contributes.menus` (https://code.visualstudio.com/api/references/contribution-points) : « Contribute a key binding rule defining what command should be invoked when the user presses a key combination », et un élément de menu « contains the command that should be invoked when selected and the condition under which the item should show » ; Zed, *Key bindings* (https://zed.dev/docs/key-bindings) : « Almost all of Zed's functionality is exposed as actions », une touche liée à une action par son nom, ses arguments en tableau (`["workspace::ActivatePane", 0]`). Nous faisons de même : la liaison est une constante engendrée (elle ne peut pas nommer une commande absente), l'essai de parité la résout par le registre, et le nom d'un raccourci est celui de sa commande, que le terminal, MCP et UTCP appellent.
- *L'annulation des gestes continus et les journaux d'actions rejouables.* Qt, `QUndoCommand::mergeWith` et `id()` (https://doc.qt.io/qt-6/qundocommand.html) : la compression de commandes de même identité, l'annulation de la commande fondue valant celle des deux ; une fusion garde la première annulation et la dernière application. Ce lot en retient : un geste continu de l'éditeur (une poignée tirée) envoie **un appel par image, le dernier état**, et ne pose **aucun pas d'annulation** (une donnée de l'éditeur ne s'annule pas) ; chaque appel est au journal des appels, si bien que le rejeu redonne la même disposition (PIL-8). La fusion des pas d'un geste d'un document (la poignée d'une entité) reste au pas 6, sur les transactions de `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §3.8, qui la font par le moteur.

**Point 9 — ce que le code a fixé (2026-12-12), là où les points 1 à 8 disaient autrement.**

- *Deux noms changent, par la grammaire des commandes* (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`, `t3dd_command::grammar::VERBS` : « each verb has one meaning, and the list grows only by amendment ») : `choose` n'est pas un verbe. `editor.document.choose` s'appelle **`editor.document.set_chosen`** (la forme `verbe_objet`, comme `editor.camera_target.set_chosen`), et `editor.field.choose` s'appelle **`editor.field.set`**. Rien d'autre ne change : arguments, refus, effets du point 3.
- *Les codes.* Quatre codes neufs, chacun avec ses mots en quinze langues (`labels.rs`) : `editor.bad_size` (une taille qu'une poignée, une tuile ou un défilement ne prend pas ; `RefusedSize`), **`editor.unknown_name`** (aucun champ, aucune page, aucune ligne, aucune action qu'une touche joue de ce nom ; `editor.unknown` reste pour un numéro ; `RefusedUnknownName`), `editor.full` (une liste gardée à son maximum ; `RefusedFull`) et `editor.not_read` (un projet dit lu que la fenêtre n'a pas lu ; `RefusedNotRead`). Le tableau du point 3 les porte.
- *`editor.field.set`* porte `field`, `value` et, pour un axe tenu, `entity_index` et `entity_generation` (zéro : aucune entité), l'argument facultatif d'une entité n'existant pas dans la réflexion des arguments ; la valeur refusée répond `editor.setting_refused`, un axe tenu sans entité ou pour une entité partie `editor.gone`. Les valeurs d'un formulaire s'écrivent en mots : `true`, un nombre, un texte, `#rrggbb`, deux nombres séparés d'une espace pour une étendue.
- *`editor.scroll.move`* : `panel` est facultatif (sans lui, l'arbre de la scène, en rangées, comme avant) ; les autres places défilent en lignes de la molette (une ligne, un contrôle de haut), gardées par place ; après les panneaux viennent la colonne des dossiers du navigateur, puis la bibliothèque de l'accueil. **Toutes branchées** (la molette, et la barre de chacune qui en a une) : la palette, les propriétés, les réglages du jeu, la qualité, la génération, la liste et les tuiles du navigateur, sa colonne des dossiers, les tuiles de la bibliothèque de la bande et de l'accueil, le journal (vers ses lignes plus anciennes) et l'historique (en remontant depuis sa fin). Le journal, l'historique et la génération ne défilaient pas avant ce lot : ils montraient ce qui tenait ; ils défilent désormais, bornés à leur fin. Le panneau des problèmes est un état vide : rien à faire défiler. Une seule règle montre une place telle que gardée, après un geste et après une commande. Essais : `every_place_that_scrolls_keeps_its_own_scroll_by_the_command` et `the_history_and_the_generation_are_drawn_scrolled_as_kept`.
- *`editor.settings.open`* : `page`, `search` et `name` sont des `Option<String>` ; une page choisie dans la liste de la fenêtre, une recherche tapée y passent (la fenêtre les montre aussitôt, la commande les garde). `--settings <page>` l'appelle ; **`--open <ligne>` garde son geste** : après la commande qui ouvre la fenêtre, il presse la ligne (ouvrir sa liste est le geste d'une personne, pas une donnée gardée), comme avant ; aller à une ligne par son nom, sans rien ouvrir, est `name`.
- *Les menus et raccourcis* : chaque action nomme sa commande par la constante `REF` que la macro engendre (`commands::<Gestionnaire>Command::REF`), les gestionnaires étant `pub(crate)` pour que leur type se nomme hors du module ; le module Rust des commandes s'appelle `commands`. Les noms des actions qu'une touche joue sont écrits une fois, avec la liste (`BOUND_LIST`).
- *Les données gardées hors de `Kept`, écrites ailleurs qu'une commande, nommées* : ce que les fichiers de la personne rendent à l'ouverture (`Editor::restore_kept`, avant toute commande, contrôlé en débogage) ; l'entité choisie qui suit sa poignée neuve quand un monde fait par sa commande arrive de son fil (`Editor::carry_chosen`, la même entité) ; les raccourcis de la séance (`Session::shortcuts`), écrits par `editor.shortcut.set` et lus du fichier à l'ouverture. L'auto-essai admet l'image où arrive un monde fait par sa commande (la fin de cette commande), en plus de la seule exception du point 6.
- *Les fichiers hors de la ligne du pas 2*, pour une ou quelques lignes, dits ici faute d'avoir pu le demander avant : `editor.rs` (`Sizes::of`, `Sizes::with`, la règle unique d'une taille de poignée), `labels.rs` (deux refus), `guard.rs` (la première ligne du fichier des raccourcis, version 2), `engine_settings.rs` (un essai), et pour les seuls mots `preview` : `settings.rs` (le réglage `editor.chart.library_preview` devient `editor.chart.library_chosen`), `theme.rs`, `args.rs`, `sysmenu.rs`, `presenter.rs`, `ui.rs`, `navigation.rs`, `swarm.rs`, `history.rs`, `sample_data.rs` ; dans `t3dd_controls` : `widgets/category.rs` (`Shelves::categories`, `folded`, `set_folded`, `show`, `query` hors des essais, `set_query`, `offset`, `scroll_to` : ce que l'hôte garde de la palette, rendu) et l'export de `FormIntent` (`widgets.rs`) ; `docs/help/en/editor/editor.md`. Les tours de relecture ont touché aussi, pour une ou quelques fonctions chacun : `asks.rs` (la boîte du système d'un dossier), `shell.rs` et `sysmenu.rs` (Fichier › Ouvrir un projet, Fichier › Projets récents), `selftest.rs` (la barrière `self-test`), `Cargo.toml` de la crate (la feature `self-test`) ; dans `t3dd_controls` : `widgets/form.rs` (`Form::editing`), `widgets/number.rs` (`NumberField::is_pressed`, un clic lâché hors du champ abandonné), `widgets/scroll.rs` (`scroll::most`, `Rows::most`), `widgets/folders.rs` et `widgets/menu.rs` (`scroll::bounded`), `widgets/tree.rs` (la fin rendue par le dessin), `widgets/composed_tests.rs` (leurs essais).
- *Le point 5, codé.* Une direction se lit par la place de sa touche (`command::placed_key`, la table `PLACE_SIGNS` des lettres, des chiffres et de la virgule, sans allocation ; sinon une touche nommée). La capture d'une direction reçoit cette place (`Config::capture_takes_places`). `may_hold` lit `editor.navigation.boost_key`, comme la fenêtre, la commande et la lecture du fichier. Les mots de `ShortcutKeyAlone` disent la règle neuve dans les quinze langues. Les essais de l'ancienne règle sont mis à jour ; essais neufs : `a_way_of_the_flight_is_read_by_the_place_of_its_key`, `a_way_of_the_flight_is_given_any_keys_but_command_control_and_the_boost`, `a_way_of_the_flight_captures_no_key_held_with_the_boost_and_warns_of_it`, `a_file_giving_the_flight_keys_held_with_the_boost_leaves_them_out`.
- *`editor.project.open {folder}`, codé*, sur le redémarrage de l'hôte de L1 d'`docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/001-editeur-reglages-sommaire-et-validation.md` (décision intégrée 2, point 13). La commande garde le dossier demandé et les projets ouverts, le plus récent d'abord ; elle refuse un dossier non nommé (`editor.no_name`). Le dossier se lit hors de l'image, sur un fil à lui (`project-reader`, un à la fois, rejoint dès sa réponse ; à la fermeture, il est lâché sans être attendu : il ne fait que lire un dossier, n'écrit rien, et sa réponse ne trouve plus personne ; il s'ajoute aux fils du §5). Lu, le navigateur montre le projet et `editor.project.path` est écrit pour lui : l'hôte démarre dessus **à l'ouverture suivante** de l'éditeur, par le redémarrage du point 13. Un dossier illisible est refusé au journal avec le message du système. Essai sans fenêtre : `a_project_is_opened_by_its_command_and_a_folder_that_is_no_project_is_refused`. **Ce qui reste, au pas suivant** :
  - redémarrer l'hôte pendant que l'éditeur tourne. L'attente bornée du point 13 se fait avant la première image ; la faire pendant la marche demande de quitter l'hôte hors de l'image (la demande H à `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`) : **inscrit au pas 8 `editeur-fenetre`** (§14.2), le seul report qui reste.

  La ligne « Ouvrir un projet » du choix du projet et `Fichier › Ouvrir un projet…` (⌘O) ouvrent désormais la boîte du système d'un dossier (`asks::folder`, par `system_ui`, sans attente : la boucle lit sa réponse à chaque tour), qui appelle `editor.project.open` ; `Fichier › Projets récents` liste les projets ouverts, le plus récent d'abord (point 10).

  La commande sert dès maintenant au terminal (pas 3).

**Point 10 — ce que les deux relectures complètes ont fait corriger (2026-12-12).**

- *Les codes déclarés.* Chaque commande du pas 2 déclare les codes qu'elle rend (`errors(...)`), pour que le relevé d'un appel garde leur rang (essai `every_code_the_new_commands_refuse_with_is_declared`).
- *Les bornes hautes, par des réglages déclarés.* Une poignée ne règle aucune colonne plus large que `editor.chart.column_most` (réglage neuf, 8 192 points par défaut). Une tuile ne prend aucun côté au-delà de `controls.look.tile_most`, et un côté à 0 garde celui de la charte. Les projets récents sont gardés dans la limite de `editor.recent_projects_most` (16) : au-delà, le plus ancien est oublié. Les collections sont gardées dans la limite de `editor.collections_most` (256) : au-delà, une collection neuve est refusée par un code à elle, `editor.full`, et le plan refuse par la même règle que l'appel (`collection_room`). Le curseur des tuiles borne lui-même les points qu'il envoie à `[tile_least, tile_most]` : ses bouts en pixels arrondis passaient ces bornes d'une fraction de point à certaines densités (1,1 : 229 px font 208,18 points), et la commande les refusait. Un côté refusé n'écrit rien : la fenêtre remet alors les tuiles au côté gardé (essai `the_ends_of_the_slider_of_the_tiles_are_kept_at_any_density`).
- *La fin d'un défilement.* Chaque place qui défile dit, en lignes de la molette, jusqu'où elle descend, telle que son contenu a été posé. Toutes la disent, à chaque dessin : les tuiles, le journal, l'historique (sa fin est son haut quand ils sont vides), les panneaux de lignes, la palette (`Shelves::draw_listed` rend sa fin), la colonne des dossiers et la liste des fichiers (`ScrolledTree::draw` et `draw_columns` rendent la leur, sans refaire leurs rangs). La fin s'écrit à un seul endroit, `scroll::most` de `t3dd_controls` (`max(0, contenu − hauteur)`), qu'emploient `scroll::bounded`, `Rows::most`, la palette, l'arbre, les menus, la colonne des dossiers et les tuiles (DEC-265). Une position se borne de même par une seule fonction, `scroll::bounded` (les menus, la colonne des dossiers, les tuiles), jamais par un `clamp` écrit à la main. La liste dit la sienne sur la place qu'elle partage avec les tuiles (essai `every_place_that_scrolls_notes_its_end_as_drawn`). La session reçoit cette fin (`Editor::scroll_ends`, donnée de la boucle, jamais un choix de la personne). La commande et la fenêtre gardent chaque place entre son haut et sa fin par une seule règle (`session::scrolled`). Une molette tournée au-delà de la fin revient donc aussitôt (essai `a_place_scrolled_past_its_end_stops_there_and_comes_back_at_once`). Cette règle part, pour la commande comme pour la fenêtre, de la place montrée (`scroll_shown`) et non de la valeur gardée au-delà de la fin : gardée à 20 pour une fin à 10, un cran vers le haut donne 9 des deux côtés, sans saut de la vue ni cran perdu. C'est ce que fait `scrollBy` du CSSOM, qui part de la position courante, déjà bornée.
  - La fin d'un panneau de lignes posé entier est signée : `max(0, décalage + bas des lignes − pied de la zone)`, comme la position bornée du CSSOM. Quand les lignes finissent plus haut que le pied (une section repliée), la fin passe sous le décalage ; elle ne vaut plus le décalage de dessin.
  - Une place gardée au-delà de sa fin (son contenu a rétréci) se montre à sa fin (`session::scroll_shown`). Après les appels d'une frontière, la fenêtre montre chaque place depuis la valeur gardée, bornée à sa fin telle que dessinée (`places_to_show`), jamais depuis ce qu'elle montrait. Elle ne le fait que si le compte des écritures a bougé, si une fin a changé, ou si un appel de défilement a reçu sa réponse (refusé, il n'écrit rien). Une place dont le geste n'est pas encore envoyé, ou dont l'appel attend encore sa réponse, garde ce que son geste montre : une frontière peut laisser des appels à la suivante (`apply_surface_writes`, sa place comptée), et la fenêtre tient la file des places de ses appels de défilement dans leur ordre. L'accueil se montre par la même valeur, suivie une fois (`scroll_seen`). Un rétrécissement passager (une bibliothèque repliée puis rouverte, une recherche effacée) n'abaisse donc rien pour de bon : la place revient où elle est gardée (essai `a_place_shrunk_a_moment_comes_back_where_it_is_kept`). La comparaison porte sur cette valeur bornée, si bien qu'une place hors de sa fin ne redessine pas la couche à chaque écriture. L'accueil suit la même règle.
  - Une place dont la fin n'est pas connue (des lignes coupées, un panneau pas encore dessiné : un panneau de lignes la remet à « inconnue » avant de poser) ne descend pas plus bas que le réglage neuf `editor.scroll_unknown_most` (10 000 lignes). Un terminal qui envoie −10³⁰ lignes ne bloque donc plus une place en bas.
  - Un déplacement en pixels se convertit en lignes signées par une seule fonction (`session::pixels_moved_to_lines`), à côté de `pixels_to_lines`.
- *Le vol.* Une direction ne prend jamais un signe hors des places de la table (`.`, `;`, `/`, `-`, `[`) : elle ne volerait jamais. Les places, leurs noms et leurs signes forment une seule table (`PLACE_SIGNS`). Une direction qui a reçu la touche devenue touche d'accélération ne tient plus rien : ses touches par défaut volent à sa place. Un fichier de raccourcis de la version 1 est dit au journal seulement quand une direction du vol y a reçu une lettre, lue désormais par sa place : `Shortcuts::read` le rend.
- *Le plan et l'appel jugent par la même règle :* `shortcut_held` pour `editor.shortcut.set`. Le plan d'`editor.field.set` juge l'entité et le champ, contre les valeurs de l'ouverture quand aucun monde n'est prêté.
- *Les formulaires.* Un formulaire dit quel champ est encore en cours de saisie (`Form::editing`, `t3dd_controls`). Un nombre glissé l'est jusqu'au relâchement (`NumberField::is_pressed`) : rien ne part à chaque mouvement du pointeur, la valeur part une fois relâchée, comme un curseur Qt sans suivi (essai `a_number_dragged_is_given_until_it_is_let_go`). Relâché hors de la fenêtre, le contrôle qui a pris l'appui reçoit le relâchement en travers où le pointeur était en dernier, mais au-dessus de la fenêtre, là où aucun contrôle ne se trouve (`release_point`). Un glissement le long d'une ligne (un nombre, un curseur) garde donc ce qu'il a donné. Un clic, lui, est abandonné, comme une application de bureau l'abandonne : un onglet fermé, une rangée choisie, un nombre qui passerait en saisie (essai `a_tab_pressed_then_let_go_out_of_the_window_is_not_closed`). Un seul point de relâchement sert à tous, la poignée entre deux zones comprise. Le dernier point n'est tenu que pendant l'appui. C'est la capture du pointeur du web, où le relâchement revient au contrôle qui a pris l'appui. Un champ déjà envoyé, dont l'appel attend sa réponse, ne repart pas. Une saisie abandonnée (Échap) montre la valeur gardée, qu'un terminal a pu écrire pendant la saisie, au lieu de renvoyer l'ancienne par-dessus (`panels::form_show_kept`). Après chaque événement, chaque autre champ qui diffère de ce qui est gardé passe à `editor.field.set` (`panels::form_to_keep`), quoi qu'ait fini sa saisie : Tab, Entrée qui envoie, un clic sur un autre contrôle qui agit aussitôt. Ce qui suit les données gardées laisse le champ en cours de saisie et ne redemande une image que pour une valeur prise (essai `a_value_of_a_form_is_kept_once_final_whatever_ended_its_edit`). C'est la sémantique de l'événement `change` du web : il part quand la valeur est validée, pas à chaque frappe.
- *Le compteur de version.* Toute écriture des données gardées passe par un seul endroit qui la compte (`Editor::kept_version`), `toggle_maximized`, `reset_layout`, `set_open` et `carry_chosen` compris. La fenêtre ne suit les données gardées que quand ce compte a bougé : elle compare un compte, jamais tout ce qu'elles tiennent, à chaque image. Ce qui en dépend de l'écran (le côté des tuiles et les défilements, en pixels) se refait aussi à un changement de densité (écran, zoom), qui fait partie de ce qui est comparé, et à un changement du look ou du texte, qui oublie ce qui a été suivi (`follow_due`, essai `what_is_kept_is_shown_again_at_another_density_or_look`).
  - Ce qu'un contrôle a envoyé (la palette, les champs des formulaires) ne se mémorise que jusqu'à la frontière qui applique ses appels. Pour les champs, `SentSince` compte les appels d'`editor.field.set` que la fenêtre a envoyés et qui attendent leur réponse. Il n'est oublié qu'une fois tous ces appels répondus, gardés ou refusés, car une frontière peut en laisser à la suivante. Si un champ envoyé n'a rien écrit (refusé), les champs suivent de nouveau ce qui est gardé. Pour la palette, le compte des écritures est noté avec ce qu'elle montrait. Un clic sur A après un B venu d'un terminal part donc bien (essai `a_value_shown_again_after_a_write_from_elsewhere_is_sent`).
  - Le journal compte ses lignes gardées par le filtre et la recherche une fois par changement du journal, du filtre ou de la recherche (`Log::kept_count`), jamais à chaque dessin. Il garde un compte sans recherche (la barre d'état) et un avec (le panneau), pour que l'un ne fasse pas recompter l'autre à chaque image.
- *La fenêtre Réglages.*
  - Une ligne nommée avant le schéma de l'hôte est atteinte une fois que la fenêtre a fait ses lignes (règle `goes_to_later`), car la demande se suit après le schéma.
  - Une recherche se compare par ses mots (`settings_asked`).
  - Une réouverture rejoue la page et la recherche, jamais la ligne.
  - Ce que la fenêtre demande pour elle-même ne la ramène jamais devant : elle le dit par l'argument `in_place` d'`editor.settings.open`, qui ne lève pas la demande de passer devant, au lieu d'effacer cette demande après coup. La demande s'ajoute (`|=`) : celle d'un terminal à la même frontière n'est jamais reprise.
- *L'accueil laissé par le dernier onglet* garde ses replis et son défilement : `Documents::follow` les lui rend après l'avoir remis sur les scènes. `Documents` ne tient plus qu'une copie de `DocumentsKept`, sans doublon de champs ni de règles.
- *Le projet.* Un projet n'entre parmi les récents qu'une fois lu : la fenêtre l'annonce par `editor.project.open {folder, opened: true}`, qui ne redemande rien et a son propre texte de plan. Seule la fenêtre peut le dire : elle note chaque dossier qu'elle a lu dans une petite liste (`Editor::project_read`, donnée de la boucle, jamais écrite par une commande, bornée à part par une borne fixe de structure, `PROJECTS_READ_MOST` (8) : la fenêtre lit un dossier à la fois et envoie son appel aussitôt, si bien que deux attendent seulement quand une lecture finit avant la frontière ; la borne garde la mémoire contre un appel jamais appliqué). L'appel n'admet qu'un dossier de cette liste, et ne l'en retire qu'une fois appliqué ; refusé, le dossier n'y était pas. Deux projets demandés à la suite, dont le second est lu avant la frontière, entrent donc tous deux, sans fausse erreur au journal. Tout autre est refusé par un code déclaré, `editor.not_read`, au plan comme à l'appel. C'est seulement là, la lecture réussie, que le dossier choisi, les branches et le défilement du navigateur sont remis à zéro : une lecture qui échoue laisse le navigateur comme il était. Il est rangé sous le sujet « projet » du journal. L'appel que la fenêtre fait elle-même porte sa source à elle, « fenêtre » (`Source::Window`), non la souris.
- *Ouvrir un projet, les projets récents* (la promesse du point 1 ligne 16 et du §9, tenue ; DEC-090, décision du conducteur). La ligne « Ouvrir un projet » du choix du projet et `Fichier › Ouvrir un projet…` (⌘O) montrent la boîte du système d'un dossier (`asks::folder`, par `system_ui`, comme pour les fichiers) ; le dossier choisi part par `editor.project.open`. `Fichier › Projets récents` liste les projets ouverts, le plus récent d'abord, par le nom de leur dossier, comme `Fichier › Documents récents` liste les documents (le menu `File › Open Recent` des applications de bureau) ; un clic en rouvre un par la même commande. Ils se gardent d'une ouverture à l'autre dans un fichier des préférences de la personne, à côté de la disposition et des raccourcis (`recent-projects.txt`, sa première ligne `trillion3d-editor-recent-projects 1`, un dossier par ligne ; illisible, mis de côté et dit au journal comme les autres), lu à l'ouverture dans la limite d'`editor.recent_projects_most`, écrit à la fermeture. Essais : `the_recent_projects_of_the_file_menu_name_their_folders_and_none_says_so`, `the_recent_projects_read_back_as_they_were_written`.
- *Les projets récents, relus* (2026-12-12).
  - Un clic sur un récent ouvre le dossier que le menu montrait (`ProjectsMenu::shown`, `project_clicked`), jamais celui qui tient ce rang à l'instant : un projet ouvert entre-temps ne décale rien (essai `the_recent_projects_of_the_file_menu_name_their_folders_and_none_says_so`). Une seule fonction lit l'identité d'une ligne de la barre (`place_of`).
  - Deux récents du même nom se distinguent par le dossier qui les contient.
  - Le dossier est rendu absolu (`std::path::absolute`, qui ne lit aucun disque) avant d'être gardé, dans les récents comme dans `editor.project.path`.
  - Baisser `editor.recent_projects_most` coupe aussitôt ce que le menu montre et ce que le fichier garde (`Session::recent_projects_shown`) ; ce qui est gardé l'est au prochain projet ouvert.
  - Le fichier des récents s'écrit hors de l'image, sur le fil des préférences (`preferences-writer`, il s'ajoute aux fils du §5), dès que la liste change ; à la fermeture, ce fil écrit le dernier état et il est attendu.
  - Un dossier qui tient un signe de contrôle (un saut de ligne) n'est pas gardé dans le fichier ; une ligne vide ou mauvaise est sautée sans jeter tout le fichier.
  - Tout fichier des préférences (la disposition, les raccourcis, les récents) s'écrit par l'écriture sûre unique de l'éditeur :
    - Cette écriture est `kept_files::write_whole`. Elle emploie `scene_file::write_on`, comme les scènes, donc `replace_file_without_copy` du moteur.
    - Elle écrit un fichier voisin verrouillé, puis le renomme par-dessus l'ancien.
    - Le fichier voisin puis le dossier sont synchronisés selon le réglage neuf `editor.preferences.durable` (oui par défaut, page « general »). Les scènes suivent de même `editor.scene_file.durable`. Aucune valeur n'est fixée dans le code.
    - Un dossier qui manque est créé par cette écriture, jamais avant elle. Il est synchronisé seulement si `editor.preferences.durable` est allumé.
    - Le dossier des copies de secours suit la même règle, mais une copie est toujours synchronisée : un dossier de copies neuf l'est donc toujours.
    - Une fermeture coupée ne laisse jamais un demi-fichier. Synchronisé, un fichier n'est jamais laissé vide par une coupure de courant (demande 3).
    - Un fichier refusé par le disque se dit avec son chemin, une seule fois, puis sa cause : pendant la session comme à la fermeture (essais `each_file_given_is_written_or_told_at_the_close`, `the_journal_says_a_file_refused_with_its_path_once`). Un chemin qui ne nomme aucun fichier suit la même règle. Une copie de secours refusée suit la même règle (essai `a_rescue_copy_refused_is_said_with_its_path_once`). La cause nomme ce que le système refuse : un dossier, un fichier voisin, un lien.
    - Essais `a_file_of_the_preferences_is_synced_before_it_replaces_the_old_one`, `the_preferences_are_synced_as_their_setting_says` et `a_new_folder_of_the_preferences_is_made_by_the_safe_writing`.
  - **Choix du mainteneur (2026-12-21) :** sur un disque sans verrou (un partage réseau sans service de verrou, par exemple), les préférences s'écrivent quand même : fichier voisin, synchronisé, renommé par-dessus, dossier synchronisé, sans le verrou. Elles ne se perdent jamais. (demande 63).
  - Réalisation : les préférences passent `NoLockKept::WrittenUnlocked` à l'écriture sûre (`kept_files::write_alone`, l'écriture d'un fichier à un seul auteur) ; les scènes passent `NoLockKept::Refused` et gardent leur refus. Les copies de secours suivent les préférences (demande 70, choix écrit dans `018-editeur-calibreur-et-document-de-scene.md`, point 3 de la copie de secours). L'écriture dit si le fichier voisin s'est écrit sans verrou (`WrittenFiles::unlocked`). Le moteur reconnaît un disque sans verrou à la réponse du système (`t3dd_base::keeps_no_lock`, `StorageError::keeps_no_lock`), jamais à un autre échec (essai `a_file_of_the_preferences_is_written_on_a_disk_without_locks`).
  - **Le fichier voisin d'une ancienne écriture** (demande 64). Avant la demande 3, une préférence s'écrivait d'abord dans `<fichier>.writing`, sans verrou. Une fermeture coupée le laissait là pour toujours.
    - Au lancement, avant la lecture des préférences, l'éditeur retire ce fichier pour la disposition, les raccourcis et les récents (`kept_files::remove_former_leftover`).
    - Il ne retire jamais un fichier tenu par un verrou. Il ouvre le fichier en écriture, sans le créer ni le vider, et prend son verrou : tenu par un programme, le fichier reste. Un disque réseau peut verrouiller seulement un fichier ouvert en écriture.
    - Une seule fenêtre reste ouverte. Un éditeur d'une version ancienne peut réécrire ce fichier, sans verrou, entre la lecture de la date et le retrait. Cette fenêtre dure quelques microsecondes. Cette écriture-là échoue alors ; son fichier de préférence reste entier. Aucune correction complète n'existe, car l'ancienne écriture ne prend aucun verrou.
    - Cette ancienne écriture ne prenait pas de verrou. Elle remplissait son fichier en un appel et le renommait aussitôt. Un fichier inchangé depuis le temps calme n'est donc plus en cours d'écriture.
    - Ce temps calme est le réglage neuf `editor.preferences.leftover_quiet_ms` (60 000 ms par défaut, de 0 à 86 400 000, page « general »). La date est lue sur le fichier tenu, puis le chemin doit le nommer encore.
    - Sur un disque sans verrou, la date seule décide, comme pour l'écriture des préférences.
    - Le journal des événements dit chaque fichier retiré, gardé ou refusé par le système.
    - Le fichier voisin de l'écriture sûre actuelle (`.<fichier>.<lot>.t3dd-writing`) n'est pas concerné : l'écriture suivante du même fichier le retire, verrou vérifié.
    - L'éditeur écrit dans un fichier temporaire au nom unique, puis le déplace. Il retire un temporaire laissé par une coupure.
    - Essais `a_file_a_former_writing_left_is_removed_at_the_launch`, `a_file_a_writing_changed_lately_is_left` et `a_file_a_program_holds_is_left`, sur une horloge simulée.
  - **La prise d'un verrou est bornée** (demande 65). `child::take_lock` prend le verrou du dossier des images d'essai et celui de chaque copie de secours proposée.
    - Le système peut ne pas dire si le chemin nomme encore le fichier pris. Son erreur revient alors aussitôt à l'appelant.
    - Un nettoyage d'un autre éditeur peut retirer le verrou pendant sa prise. Le verrou est alors refait et repris, au plus `editor.lock_tries_most` fois en tout (réglage neuf : 16 par défaut, de 1 à 4 096, page « debug »).
    - Au-delà, la prise est refusée. Le refus nomme le chemin et le réglage. Rien ne boucle sans fin.
    - Un lancement d'image d'essai refusé ainsi le dit dans son panneau (« son dossier n'a pas pu être créé »). Une copie de secours refusée ainsi n'est pas proposée ; le journal la dit « non lue », avec la cause. Un nettoyage laisse ce verrou en place.
    - L'éditeur rend la borne réglable et ne fait aucune pause.
    - Une seule exception : la recherche d'une copie de secours, hors des images, attend `editor.lock_pause_ms` avant de redemander un verrou que le système dit ne pas avoir (« no locks available », demande 80, point 6 de la copie de secours dans `018-editeur-calibreur-et-document-de-scene.md`). La même borne la limite. Le dossier des images d'essai ne redemande pas.
    - Essais `a_lock_whose_path_the_system_cannot_read_is_refused_at_once`, `a_lock_removed_under_each_taking_is_refused_past_its_bound` et `a_lock_removed_under_a_few_takings_is_taken_after_them`.
  - Un récent dont le dossier n'existe plus (le fil de lecture le dit, hors de l'image) est retiré par une commande neuve, `editor.recent_project.remove {folder}` (`editor.no_name`, `editor.unknown_name`), comme le fait « Ouvrir récent » des systèmes ; le journal dit le refus de la lecture et la commande. La boîte du dossier attend qu'aucune autre boîte ni question du système ne soit ouverte.
  - Défaire la suppression d'une entité lui rend ses axes tenus : ils sont gardés dans le pas d'annulation (`Edit::Removed`, `Edit::Made`) et reposés sous la poignée neuve (essai `a_remove_undone_gives_back_the_axes_the_entity_held`). Oublier une entité n'écrit ce qui est gardé que si elle était choisie ou tenait un axe.
  - L'auto-essai construit sans la feature `self-test` le dit à son journal et à la sortie d'erreur ; sa commande documentée l'allume (`cargo run --release -p t3dd_editor --features self-test -- --self-test`, le manuel et le §12).
- *Chaque exemple des commandes est accepté* : l'essai `every_example_of_the_commands_of_the_editor_is_accepted` joue chaque exemple de `commands::SET`, en plan puis appliqué, sur une séance où ce qu'il touche existe ; les exemples faux sont corrigés (`list.generation.family`, un dossier sans chemin de machine, une ligne d'exemple `general.autosave`).
- *Les axes tenus* s'écrivent par une seule fonction (`panels::hold_axis`), pour ce qui est gardé comme pour ce que les propriétés montrent aussitôt ; ils suivent leurs entités quand un monde refait les reprend (`carry_chosen`) et s'oublient avec une entité retirée (`panels::carry_axes`).
- *L'auto-essai hors du livré, pour sa part neuve* : ce que l'essai du journal des appels compare à chaque image (`KeptSeen`, `kept_without_command`, la copie de ce qui est gardé et les comptes de la boucle) n'existe que dans une construction qui allume la feature neuve `self-test` de la crate ; le reste de l'auto-essai sort du livré au lot nommé `editeur-auto-essai-hors-livre` (pas 4b, §14.2).
- *Les gestes.* La palette n'envoie ce qu'elle montre qu'une fois. Le curseur du côté des tuiles envoie un appel par image, comme une poignée. Le pli de tout un panneau suit une seule règle, dans les essais comme dans le code.
- **Ce qui reste, sans risque à défaire ici :** les copies des choix dans `Inputs` (listes, fichiers, modèle, axes, collections, vue des fichiers). Le dessin les lit, et la peinture n'a pas la session ; elles suivent le compteur de version. Le pas 5 `editeur-disposition` les retire (§14.2).
- *Les sources, lues le 2026-12-12 (DEC-313) :*
  - MDN, *HTMLElement: change event* (https://developer.mozilla.org/en-US/docs/Web/API/HTMLElement/change_event) : « Unlike the input event, the change event is not necessarily fired for each alteration to an element's value ». La valeur se garde quand elle est validée, pas à chaque frappe.
  - Qt, `QAbstractSlider` (https://doc.qt.io/qt-6/qabstractslider.html) : « The slider forces the value to be within the legal range: minimum <= value <= maximum ». La valeur gardée est bornée à sa fin, pas seulement ce qui est dessiné.
  - *Détection de changement* : des compteurs (*ticks*) disent qu'une donnée a changé, sans la comparer. D'où un compteur de version des données gardées.
  - Qt, `QAbstractSlider`, propriété `tracking` (même page) : « If tracking is disabled, the slider emits the valueChanged() signal only when the user releases the slider ». Un glissement en cours est une saisie, gardée au relâchement.
  - W3C, *CSSOM View*, défilement d'une vue (https://drafts.csswg.org/cssom-view/) : « Let y be max(0, min(y, viewport scrolling area height − viewport height)) ». La fin est signée puis bornée à 0, et la position est bornée à cette fin.
  - winit, `WindowEvent::ScaleFactorChanged` (https://docs.rs/winit/latest/winit/event/enum.WindowEvent.html) : la densité change quand l'écran change de résolution ou d'échelle, ou quand la fenêtre passe sur un autre écran. Ce qui est posé en pixels se refait alors, sans écriture des données gardées.
  - W3C, *CSSOM View*, `scrollBy()` (https://drafts.csswg.org/cssom-view/) : « Add the value of scrollX to the left dictionary member », puis le défilement est borné. Un cran part de la position courante, déjà bornée.
  - MDN, *Element: setPointerCapture()* (https://developer.mozilla.org/en-US/docs/Web/API/Element/setPointerCapture) : « Subsequent events for the pointer will be targeted at the capture element until capture is released (via Element.releasePointerCapture() or the pointerup event is fired) ». Le relâchement revient au contrôle qui a pris l'appui, même hors de la fenêtre.
  - MDN, *Element: click event* (https://developer.mozilla.org/en-US/docs/Web/API/Element/click_event) : un clic part quand le bouton est « both pressed and released while the pointer is located inside the element ». Relâché hors de la fenêtre, un clic est abandonné.
  - Rust, `std::path::absolute` (https://doc.rust-lang.org/std/path/fn.absolute.html) : « Makes the path absolute without accessing the filesystem ». Le dossier d'un projet se garde absolu sans lire le disque dans une commande.
  - Rust, `std::fs::rename` (https://doc.rust-lang.org/std/fs/fn.rename.html) : « Renames a file or directory to a new name, replacing the original file if to already exists ». Un fichier des préférences s'écrit à côté, puis il remplace l'ancien d'un coup.
  - W3C, *ARIA Authoring Practices*, motif de grille (https://www.w3.org/WAI/ARIA/apg/patterns/grid/) : « Escape: restores grid navigation. If content was being edited, it may also undo edits. » Échap défait la saisie ; la valeur montrée est alors celle qui est gardée.

**Ce que cette précision touche** : §2 (EX-5, EX-32 : leurs lignes au pas 2 se lisent par ce qu'il livre), §9 (le tableau des commandes gagne celles du point 3, sous les noms du point 9 ; « Les gestes encore sans commande » est remplacé par le point 1 ; `editor.shortcut.set` prend le nom du point 4 ; les codes `editor.bad_size`, `editor.unknown_name`, `editor.full` et `editor.not_read`), §13.1 (la ligne de la direction du vol : seuls les deux refus restent, au point 5 codé), §9 « Réglages » (la table reçoit `editor.chart.column_most`, `editor.recent_projects_most`, `editor.collections_most`, `editor.scroll_unknown_most`), §9 (les arguments `opened` d'`editor.project.open` et `in_place` d'`editor.settings.open`), §14.2 (la ligne du pas 2 : `Kept`, `Writ` dans `session.rs` et `command.rs`, déjà possédés ; les fichiers du point 9 ; le pas 4b neuf `editeur-auto-essai-hors-livre` ; au pas 5, les copies des choix dans `Inputs` ; au pas 8, le redémarrage de l'hôte pendant la marche). Le statut et le bloc « Validation » ne changent pas.

## Le pas 1b : les arguments prêtés, l'enveloppe rendue, les fichiers du chemin d'un appel

Le pas 1b raccorde ce que `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` [`005-commandes-la-porte-unique-et-l-enveloppe.md` §3.5.1](../../P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md) a livré sans appelant : `CallRequest::lent`, `CallSource::give_back`, `CallSource::reserve_envelopes` et la réserve `command.local.envelope_reserve` (défaut 8). Il ne crée aucun réglage, aucune dépendance et aucun `unsafe`.

1. **La boîte gardée est celle de la source, pas celle de la fenêtre.** Un appel prêté (`CallRequest::lent`)
   voit ses arguments copiés par la porte dans la boîte que garde l'enveloppe réemployée (`t3dd_command`,
   `gate.rs`, `copied_args`, appelé par `finish_check`) : des arguments faits sur la pile de l'appelant
   suffisent donc à n'allouer rien. Une action donne le nom de sa commande et ses arguments, faits sur la pile,
   à un visiteur (`Action::with_args(paused, |name, args| …)`, qui remplace `Action::request`) ; aucune place
   n'est gardée côté fenêtre pour les arguments de l'interface, tous des nombres pour un geste continu (une page
   ou un raccourci, qui portent un texte, ne sont pas des gestes continus et le font). `Action::request` (une
   boîte neuve) et `Host::call` (un appel par une boîte) sont **retirés** (décision de l'agent qui conduit) :
   après la reprise de `develop`, où `lot/doublons-31-aides-essai-2` est fusionné, les appels d'essai de
   l'éditeur (une cinquantaine de sites, dans `command.rs`, `app.rs`, `config.rs`, `panels.rs` et `shell.rs`)
   passent par `Host::play` (une action) et `Host::lend` (des arguments que l'essai tient), ou par
   `Action::with_args` pour le seul nom de la commande ; aucun chemin d'appel ne reste aux essais seuls.
   L'hôte (`session::Host`) prête : `Host::play` (une action),
   `Host::lend` (des arguments que l'appelant tient, `App::send`), `Host::give_back`. À l'ouverture, la source
   appelle `reserve_envelopes` : la réserve et l'anneau du journal des arguments sont faits avant tout appel.
2. **L'enveloppe rendue sur chaque chemin de la fenêtre** : la réponse lue à la frontière (`read_answer`), un
   refus immédiat (`note_sent`), dans `app.rs` ; le chemin d'un appel est écrit une fois, en fonctions libres
   (`send_action`, `note_sent`, `read_answer`) que la boucle et l'essai appellent.
3. **La fenêtre Réglages** (L1 d'`docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/001-editeur-reglages-sommaire-et-validation.md` fusionné) : la valeur d'une ligne n'est plus écrite en
   JSON à l'envoi. La file des appels (`outbox`) porte soit du JSON, soit le pas d'une ligne (`Carried`) ; le
   pas est écrit à l'envoi dans des arguments gardés (`KeptSteps` : `SetArgs` pour la séance et le fichier du
   joueur, `ProjectSetArgs` pour les fichiers du projet et de tous les projets, `NamesArgs` pour un retrait),
   par une seule écriture des mots de la valeur (`write_words`, qui remplace `write_args` : un nombre tel qu'il
   s'écrit, un choix par le nom de sa variante et un texte, tous deux en JSON, en place, par
   `t3dd_settings::file::json_string`, le seul écrivain d'un texte en JSON des réglages), puis prêté
   (`EngineHostLink::lend`). Les réponses lues (`take_answers`, sorti de `serve`), une réponse prête tout de
   suite et une réponse `pending` sont rendues (`EngineHostLink::give_back`) ; la source du lien fait sa
   réserve à l'ouverture. Les lectures de la séance avant un enregistrement, lues après les événements, sont
   tenues par le lien (`EngineHostLink::hold`, `take_held`, `put_held`) dans un tableau gardé d'un regard à
   l'autre, vidé, jamais refait ; le lien vit hors de la séance, que des fils partagent, et leurs appels
   restent dans les appels en vol de la fenêtre jusqu'à leur lecture. Un pas dont la ligne a quitté le schéma
   entre sa demande et son envoi n'est pas envoyé (ses arguments s'écrivent depuis sa ligne ; sa réponse était
   déjà lâchée, `Asked::Dropped`). Rien de ce que voit la personne ne change : envoyé, ce pas aurait été refusé
   par l'hôte, qui refuse un nom qu'il ne connaît pas (`t3dd_settings`, `commands/project.rs`, la ligne inconnue
   refusée à la lecture de sa clé et à celle des noms d'un retrait), et sa réponse serait tombée sur
   `Asked::Dropped`.
4. **Les fichiers hors de la ligne du lot**, chacun pour ce chemin seul : `session.rs` (le `Host`, point 1),
   `engine_settings.rs` (point 3 : la ligne d'envoi de la fenêtre Réglages n'est pas dans `engine_host.rs`
   seul, elle part de `EngineSettings::send` et `flush`), et deux fichiers d'essais neufs,
   `app/gesture_tests.rs` et `engine_settings/drag_tests.rs`, déclarés d'une ligne chacun ; dans les modules d'essais
   existants, seuls les appels passés à `Host::play` et `Host::lend` (point 1), et ceux de `panels.rs` et
   `shell.rs` pour la même raison. Dans `engine_host.rs`, la note des appels que
   les essais rejouent est écrite une fois (`note_call`), pour le JSON et pour les arguments prêtés (relus en
   JSON, dans les essais seuls) ; un essai qui compte les allocations l'arrête après ses premiers appels
   (`note_no_lent_call`). **Surface ajoutée à `t3dd_settings`** : `json_string` (`file/text.rs`, jusque-là
   `pub(crate)`) devient public et se lit `t3dd_settings::file::json_string` ; son jumeau est `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`
   décision intégrée 53 (brouillon), qui l'écrit au §4.
5. **Les essais** (chacun vu rouge en remettant `drop` à la place de la remise) :
   - `a_camera_drag_allocates_nothing_per_image` : 1 200 images (une valeur d'essai : dix secondes d'un écran
     à 120 images par seconde), les cinq gestes de la caméra l'un après l'autre, **le journal des événements
     ouvert** (ligne C-2 du §12 : ni par le registre ni par le journal). À chaque image, trois mouvements du
     pointeur fondus en un (`GestureMoves`), le pas de la caméra fait de lui par la même fonction que la
     fenêtre (`camera_step`, sortie de `play_gesture_moves` : `Gesture::action` puis `within_travel`), joué
     comme la fenêtre le joue (`Action::now`), envoyé (`send_action`), la frontière jouée, la réponse lue
     (`read_answer`) ; le journal relu à la fin porte les appels. Aucune allocation après la première image de
     chaque geste. **Restent hors de l'essai**, parce qu'ils demandent une fenêtre (`Running`, que l'essai ne
     fait pas) : la validation d'un texte tapé avant un appel qui demande le monde (`leave_typed_edits`), qu'un
     pas de la caméra ne demande jamais (`asks_world`), et les appels tenus jusqu'à leur réponse
     (`note_waiting`, `answered`), qui ne tiennent qu'un champ écrit ou un défilement, jamais la caméra.
   - `a_settings_drag_allocates_nothing_per_value` : deux cents valeurs envoyées tout droit à la séance par
     `EngineSettings::set`, une en vol par ligne, chacune envoyée et sa réponse lue : aucune allocation après
     les quatre premières, et aucune relecture tenue. Le curseur de la fenêtre Réglages, lui, n'envoie qu'au
     lâcher et à Appliquer (`config.rs`), par le même chemin. **Seul le fil de la fenêtre est compté** : le
     compteur d'allocations des essais (`allocation-counter`) compte le fil qui mesure, et ne voit pas un
     autre fil. Il y voit la porte, la copie JSON des arguments dans le journal de la séance (faite par la
     porte, sur le fil qui appelle) et la lecture de la réponse. Le fil de l'hôte (la frontière qui applique
     `setting.set`, son gestionnaire, l'événement `setting.changed`) n'est compté par aucun essai de
     l'éditeur ; l'appel du registre seul, frontière et journal compris, l'est par
     `a_local_call_allocates_nothing_once_warm` (`t3dd_command`, `src/tests/local.rs`, la frontière jouée sur le
     fil qui mesure), et l'écriture en place dans l'anneau du journal par
     `the_ring_turns_and_every_kept_entry_reads_back` (même fichier).
6. **Ce qui alloue encore, dit** : la lecture des événements des sujets que suit la fenêtre Réglages, à un
   réveil, en une page à elle (`EventsRead`, `docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/001-editeur-reglages-sommaire-et-validation.md` décision intégrée 6, point 10) ; elle n'est pas
   sur le chemin d'un envoi, que promet `docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/001-editeur-reglages-sommaire-et-validation.md` §6, et l'essai la laisse hors du compte. Un geste
   qui n'est pas continu et dont les arguments portent un texte neuf (un nom tapé, un dossier, une recherche)
   garde l'allocation de ce texte chez l'appelant ; la boîte des arguments et l'enveloppe, elles, ne sont plus
   faites.
7. **La technique, vérifiée (DEC-313, le 2026-12-13)** : les textes de la fenêtre Réglages (`KeptSteps`, le
   nom et la valeur d'une ligne) gardent leur place, comme une collection de travail gardée dans une structure
   et vidée sans perdre sa capacité (*The Rust Performance Book*, « Heap Allocations », « Reusing
   Collections », https://nnethercote.github.io/perf-book/heap-allocations.html) ; une réserve d'objets
   réemployés plutôt que faits et rendus (*Game Programming Patterns*, « Object Pool »,
   https://gameprogrammingpatterns.com/object-pool.html). Une arène par image (`bumpalo`, l'allocation par
   phase, https://docs.rs/bumpalo) a été écartée : l'enveloppe traverse la file de la piste et revient une
   image plus tard au moins, hors de la phase d'une image, et sa forme (`Box<Envelope>`) est celle du registre.
8. **Ce que cette précision touche**, sans retirer de promesse :
   - `docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/001-editeur-reglages-sommaire-et-validation.md` §6, « les arguments s'écrivent dans un tampon gardé par la ligne » : un seul jeu
     d'arguments gardé pour toute la fenêtre (`KeptSteps`), réécrit à chaque envoi ; une ligne n'a qu'un appel
     en vol, et les envois se font l'un après l'autre sur le fil de la fenêtre.
   - Ce design, §6, « de même pour un curseur de la fenêtre Réglages » : l'essai couvre l'envoi direct d'une
     valeur à la séance (`EngineSettings::set`), le chemin de tout envoi de la fenêtre ; le curseur lui-même
     n'envoie qu'au lâcher et à Appliquer.
   - Le statut et le bloc « Validation » ne changent pas.

## Le pas 4b : l'auto-essai hors du livré, ce que `--open` garde, les fichiers qu'il touche

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | **Ce que la construction livrée ne tient plus.** Le module `selftest` (`cfg(all(target_os = "macos", feature = "self-test"))`) et un fichier neuf, `app/self_test_loop.rs` (son nom lève l'ambiguïté des deux `selftest`), module enfant de la boucle sous la même feature, qui reçoit d'`app.rs` tout ce qui n'y servait qu'à l'auto-essai : son tour (`self_test_turn`), les gestes qu'il joue (`play_as_a_person`, `point_at`, la saisie, le glissé d'un axe, la bibliothèque), ce qu'il lit à chaque image (`report_image`, la sonde `look_in`, `kept_seen`, l'empreinte de la vue, le calque peint deux fois `parts_paint_as_whole`), sa fin (`conclude_self_test`), ses dossiers de la personne (`SelfTestFolders`), ses ordres à la fenêtre (`apply`, `hidden_together`), ses réponses aux questions du système (`Open::Test`, `Picking::Test`, `asks_to_the_test`) et ce qu'il fait des gestes d'une personne (`ignores_a_person`). Dans `args.rs`, l'option `--self-test`, son aide (`USAGE_SELF_TEST`) et `Options::self_test`. L'éditeur livré refuse `--self-test` comme un argument inconnu, et son `--help` ne le nomme pas. Seule trace : `Options::self_testing()`, qui y répond `false`, une constante que le compilateur efface (la taille d'ouverture, les fichiers des préférences, une marche qui se ferme seule). Le geste « déplacer, appuyer, relâcher » s'écrit une fois (`App::click_at`). | `lib.rs`, `app.rs`, `app/self_test_loop.rs` (neuf), `args.rs`, `selftest.rs`, `Cargo.toml` |
| 2 | **`--open` garde ses gestes**, que la décision intégrée 16 (lignes 1 et 17 de son inventaire, « le point de la ligne de commande de `play_as_a_person` ») et `docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/001-editeur-reglages-sommaire-et-validation.md` (décision intégrée 2, point 16) promettent dans l'éditeur : les huit gestes qu'il joue (la boîte la plus proche choisie, la pastille d'une couleur, un outil de la barre de la vue, les catégories de la palette, l'ordre d'une barre de collection, une pièce de la fenêtre, la fermeture de l'onglet, un document récent ouvert) deviennent `OpenGesture` (`pub(crate)`) et `App::play_open`, dans `app.rs`, livrés. Le script de l'auto-essai les joue par une seule variante, `Gesture::Open(OpenGesture)`, sans seconde écriture ni table de traduction ; le choix de la boîte la plus proche y note l'entité choisie pour l'auto-essai, dans une construction de l'auto-essai seulement. | `app.rs`, `selftest.rs`, `app/self_test_loop.rs` |
| 3 | **Les aides que l'auto-essai lit hors de ses fichiers** : chacune sous `cfg(feature = "self-test")`, ou `cfg(any(test, feature = "self-test"))` quand un essai unitaire la lit aussi, et rien d'autre ne change dans ces fichiers : `config.rs` (`CaptureSeen`, `capture_seen`, `stage`, `press_shortcut_reset`), `documents.rs` (`count`), `editor.rs` (`Zones::check`), `editor_windows.rs` (`Part`, `reveal`, `middle_of`, `kind_chosen`, `folder_chosen`), `engine_host.rs` (`PERSON_FOLDER_FACTS`, `person_facts`), `panels.rs` (`form_control`), `picker.rs` (`PickerSeen`, `seen`), `presenter.rs` (`taken`), `space.rs` (`fingerprint`, son pas ; l'import de `Fnv` descend dans la fonction), `surfaces.rs` (`passes`), `swarm.rs` (`number`, `steps`), `sysmenu.rs` (`event_of`), `ui.rs` (`first_inert`), `view_tools.rs` (`CHOOSE`, `MOVE`, `speed_line`), `numbers.rs` (`HALF_WIDE`). Dans `labels.rs`, le libellé `SelfTestWithoutCallsLog` est retiré : l'auto-essai sans l'essai du journal des appels n'existe plus, et ce que le point 10 de la décision intégrée 16 promettait (jamais en silence) tient par le refus de l'argument inconnu. Ces fichiers sont hors de la ligne du lot ; ils ne sont touchés que pour ces lignes. | les fichiers nommés |
| 4 | **Le contrôle** (règle du mainteneur du 2026-12-12 : jamais d'essai ni d'aide d'essai dans le livré, prouvé par un contrôle) est l'étape `shipped-build` de `tools/check.sh` (`008-modules-et-compilation/001-workspace-sommaire-et-validation.md` amendement [`045-preuve-que-test-support-n-entre-jamais-dans-le-livre`](../../P1-coeur-du-moteur/008-modules-et-compilation/amendements/045-preuve-que-test-support-n-entre-jamais-dans-le-livre.md), branche `lot/doublons-33-preuve-livre`, pas encore dans `develop`), sans second contrôle : sa ligne `option t3dd_editor/self-test` refuse la feature dans le graphe de tout programme livré ; trois lignes s'ajoutent à `tools/hors-livre.tsv`, versées par l'agent qui conduit à la fusion du second des deux lots : `module	t3dd_editor/selftest	the self-test of the editor: its script, its orders, what it reads at each image` (refuse `selftest.rs`), `module	t3dd_editor/self_test_loop	the part of the loop of the editor the self-test plays` (refuse `app/self_test_loop.rs`) et `option	t3dd_controls/self-test	the aids of the controls the self-test of the editor reads` (point 7) ; il y change aussi la raison de la ligne `option t3dd_editor/self-test`, qui devient « the self-test of the editor ». Dans la crate, l'essai `the_self_test_is_known_only_in_a_build_of_it` (`args.rs`). Vu sur le build livré : aucune chaîne de l'auto-essai (son script, ses messages, son dossier `t3dd-editor-self-test-…`). Les textes de trois réglages qui le nommaient disent maintenant qu'il n'est que dans sa construction : la description de `MeasureSettings` (`editor.measure.*` : « `--spin`, `--sweep`, and the self-test in its build ») et la provenance d'`editor.present.late_busy_retries` et d'`editor.present.busy_wait_most_us` (« the counts of the busy queue a build of the self-test prints ») ; l'aide de `--least-presented` et de `--most-idle-wakes` nomme `--spin` et `--sweep`, et celle de `--self-test` dit qu'il y est tenu aussi. | `tools/hors-livre.tsv` (au lot `doublons-33-preuve-livre`), `args.rs`, `settings.rs` |
| 5 | **La technique, vérifiée sur internet le 2026-12-13 (DEC-313)** : une feature de la crate, que `cfg` retire de la source avant la compilation. Un programme à part (`[[bin]]` avec `required-features`) ne passe que si la feature est là, mais l'auto-essai pilote la boucle de l'éditeur de l'intérieur : la bibliothèque devrait l'exposer, sous la même feature, et la commande changerait. `cfg(test)` ou les essais d'intégration ne conviennent pas : le harnais lance ses essais sur des fils, alors que la fenêtre veut le fil principal, et l'auto-essai se joue en `--release`. `debug_assertions` le lierait au profil, et le livrerait dans une construction de mise au point. Le risque propre aux features, leur réunion (une crate qui l'allumerait l'allume pour toutes), est tenu par le point 4. | — |
| 6 | **Essais** : `cargo test -p t3dd_editor --lib`, sans la feature (732 passés) et avec (745 : les essais de l'auto-essai en plus, dont la sonde du point 1, qui passe d'`app.rs` à `app/self_test_loop.rs`) ; `cargo test -p t3dd_controls` avec et sans sa feature (474 passés) ; clippy des deux crates avec et sans la feature, `--all-targets`, sans avertissement. | — |
| 7 | **Les aides des composants** que lit l'auto-essai passent derrière une feature neuve `self-test` de `t3dd_controls`, que la feature `self-test` de l'éditeur allume (`self-test = ["t3dd_controls/self-test"]`) et rien d'autre, chacune selon ce qui l'appelle vraiment : `VectorField::axis_in_line` (`vector.rs`) et `MenuButton::line_rect` (`menu_button.rs`), l'auto-essai seul : `cfg(feature = "self-test")` ; `ModelChoice::line_rect` (`model.rs`), l'auto-essai et les essais des composants : `cfg(any(test, feature = "self-test"))` ; `Menu::line_rect` (`menu.rs`), l'auto-essai, `MenuButton::line_rect` et deux essais de l'éditeur : `cfg(any(test, all(feature = "test-support", debug_assertions), feature = "self-test"))`, les deux barrières des aides d'essai. **Exception à la règle 07 demandée** (« Les aides d'essai partagées entre crates » : deux barrières, l'option et les assertions de mise au point) : une aide ouverte par `feature = "self-test"` n'a que la barrière de la feature, parce que l'auto-essai se joue en `--release` et qu'il est seul à lire ses aides ; un commentaire au-dessus de chacune le dit. L'agent qui conduit la verse à la règle à la fusion. Ces deux essais de l'éditeur (`each_line_of_the_menu_of_the_project_lies_where_the_menu_finds_it` dans `shell.rs`, `a_click_on_a_line_of_a_menu_or_a_submenu_falls_on_that_line_past_the_margin_of_the_shadow` dans `surfaces.rs`) passent sous `cfg(debug_assertions)`, comme tout essai de l'éditeur qui lit une aide des composants. Fichiers hors de la ligne du lot : `crates/t3dd_controls/Cargo.toml`, `crates/t3dd_controls/src/widgets/{vector.rs, menu_button.rs, model.rs, menu.rs}`, `crates/t3dd_editor/src/shell.rs`. | `t3dd_controls`, `shell.rs`, `surfaces.rs` |

*Les sources, lues le 2026-12-13 (DEC-313) :*
- The Rust Reference, *Conditional compilation* (https://doc.rust-lang.org/reference/conditional-compilation.html) : « If any predicate is false, the form is removed from the source code ».
- The Cargo Book, *Cargo Targets* (https://doc.rust-lang.org/cargo/reference/cargo-targets.html) : « The required-features field specifies which features the target needs in order to be built. If any of the required features are not enabled, the target will be skipped ».
- The Cargo Book, *Features* (https://doc.rust-lang.org/cargo/reference/features.html) : « When a dependency is used by multiple packages, Cargo will use the union of all features enabled on that dependency when building it ».
- The Cargo Book, *Dependency Resolution* (https://doc.rust-lang.org/cargo/reference/resolver.html) : « dev-dependencies will not be unified when those same dependencies are used as a normal dependency, unless those dev-dependencies are currently being built ».

**Ce qui n'est pas à ce lot, signalé** : `--spin`, `--sweep`, `--snapshot`, `--seconds` et `--open` restent dans l'éditeur livré. Ce sont des aides de mesure et de prise d'images, hors de la ligne du pas 4b, et `--open` est une promesse du design. Les sortir du livré, ou les garder, se décide avec le mainteneur, au regard de sa règle du 2026-12-12.

## Le pas 3 (le lien) : un registre dans le processus, la piste principale tenue par la fenêtre

**1. Ce que le lot fait, comme le pas 3 le dit.** Les commandes `editor.*` entrent dans le registre
de l'hôte que porte l'éditeur (`HostLaunch` prend `ProgramCommands` : l'ensemble de l'éditeur et
ses codes, la piste principale laissée au programme) ; la session ouvre cette piste sur le fil de
la fenêtre et joue sa frontière à chaque image ; le registre propre de l'éditeur s'en va quand
l'hôte est là ; l'hôte ouvre le lien (`t3dd_link`), par lequel un terminal, MCP et UTCP atteignent
`editor.*` et `setting.*`. Lecture neuve du §9 : `editor.state.get` (le choix, l'outil, le document
devant, la lecture du coin, la fenêtre des réglages et sa page). La fenêtre et la fenêtre des
réglages appellent par une source locale du registre (`LocalSource`) : leurs réponses arrivent à
part de la file sortante que lit le lien.

**2. Un registre de secours sans hôte.** Quand l'hôte ne démarre pas (ou pas encore, au
redémarrage sur un autre projet), la fenêtre garde un registre à elle, avec l'ensemble du cœur et
celui de l'éditeur (`session::own_registry`), pour que l'éditeur reste utilisable. Le design dit
« le registre propre de l'éditeur s'en va » : il s'en va dès que l'hôte sert ; le secours ne sert
que sans hôte, et aucun lien ne l'expose. Il n'existe jamais en même temps que celui de l'hôte :
il est fait quand aucun hôte ne sert, et lâché dès qu'un hôte sert. Il y a donc un seul registre
dans le processus à tout moment ; l'aide (« one registry », `docs/help/en/editor/editor.md`)
couvre aussi le cas sans hôte, où ce registre unique est celui de la fenêtre.

**3. `link` reste un module déclaré de l'éditeur, avec son interrupteur.** Le module `link` est dans
`MODULES` de l'éditeur : ses réglages (`link.*`), ses codes, `journal.level.link` et
`module.link.initial_state` entrent par sa déclaration, comme `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` l'ancien texte `066-un-seul-registre-de-commandes-par-processus` (archive) point 7 le dit.
Le programme lit les valeurs résolues de `link.*` et suit leurs changements, et lit l'interrupteur du
module, par l'accès que `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` l'ancien texte `108-le-programme-lit-et-suit-les-reglages-d-un-module` (archive) ajoute (`ServedBy::resolved`, `ServedBy::follow`,
`ServedBy::module_initially_on`). Le point d'entrée s'ouvre une fois la piste tenue et seulement si
`module.link.initial_state` dit allumé ; éteint, rien n'est fait : ni fil, ni prise, ni fichier, ni
sonnette dans le registre (règle 10, DEC-101). Essai : `the_entry_point_opens_only_when_its_module_is_on`
(éteint, rien ne s'ouvre ; allumé, il s'ouvre, et sert). Les codes `link.*` entrent dans la table de
l'hôte avec la déclaration du module (`001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` l'ancien texte `108-le-programme-lit-et-suit-les-reglages-d-un-module` (archive), point 2b) : `error.list` les nomme,
ce que l'essai du lien vérifie. Les lignes de `link.*` et de `module.link.initial_state` ne se disent
pas sans effet dans la fenêtre des réglages : l'hôte de l'éditeur les met en œuvre (essai
`the_lines_of_link_and_its_switch_are_put_in_force`). Aucune demande à `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` ne reste ouverte.

**4. La piste ouverte par la session, pas par le pont.** Une `ProgramTrack` n'est pas `Send` : le
pont la remet sous forme d'ouvreur (`TrackOpener`), que la session ouvre sur le fil de la fenêtre ;
une fois la piste tenue, le pont ouvre le lien (ordre `TrackTaken`). Le lien n'ouvre donc jamais
avant que quelqu'un joue la piste. L'arrêt de l'hôte est un ordre à part (`Stop`) : un ouvreur
gardé sans être ouvert (un essai, un lancement arrêté tôt) ne retient pas l'arrêt. La fenêtre des
réglages ne lit les valeurs de l'hôte qu'une fois la piste ouverte ; une page refusée par la piste
(pas encore ouverte, ou fermée avant de la jouer) est redemandée une fois la piste ouverte, jamais
avant ; un refus de `setting.list` lui-même, la piste ouverte, n'est pas redemandé. Une page refusée
`busy` (la file de la piste pleine, une rafale d'appels d'un terminal ou d'un agent) est redemandée
une fois passé le délai que la piste conseille, compté depuis la première frontière jouée après le
refus (jamais depuis le refus lui-même : un délai nul ne fait pas tourner la boucle tant que la file
reste pleine) ; la boucle de la fenêtre se réveille à cette échéance, sans attente active ni nouvelle
demande avant.

**5. La piste jouée seule pendant une attente.** À la fermeture et au redémarrage, la fenêtre
attend l'arrêt de l'hôte ; l'hôte peut attendre, lui, qu'une commande de la piste principale soit
jouée. `stop_wait` reçoit donc un tour à jouer avant chaque lecture (`Host::play_alone`, sur un
monde vide qui refuse tout) : rien ne reste en suspens. À la fermeture, l'ordre est celui de
`001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` l'ancien texte `066-un-seul-registre-de-commandes-par-processus` (archive), point 6 (iv) : les dernières frontières jouées sur la session
(`Host::play_waiting`), avant d'écrire la disposition et les préférences, une puis de nouveau tant
que des appels attendent ou que des lectures restent (`reads_left`), au plus `editor.engine_host.close_boundaries` (réglage déclaré, 1 à 1 024,
défaut 64), chacune tenue par son budget : les appels `editor.*` d'un terminal encore en attente, une
rafale comprise, sont joués au lieu d'être refusés, et un panneau qu'ils ouvrent est gardé ; puis
(`Host::close_after`) l'attente des réglages de l'arrêt, la piste jouée seule ; puis la piste fermée pour de bon
(`ProgramTrack::close`), chaque appel qu'elle tient répondu ; puis
seulement l'arrêt de l'hôte. Ce qui attend encore au-delà de la borne est répondu par la fermeture de
la piste, et le journal le dit. Au redémarrage sur un autre projet, la piste tenue pour l'attente est
fermée de même avant l'arrêt, et une piste qui ne s'ouvre pas est dite au journal avec sa cause.
Essais, le budget d'une frontière mis au plus bas (une frontière joue un seul appel de la rafale) : `a_call_waiting_at_the_close_is_played_not_refused` (la rafale jouée en plusieurs frontières, aucun refus ; il échoue si une seule frontière est jouée) et `calls_past_the_bound_of_the_close_are_answered_by_the_closing` (avec une frontière, le premier appel joué, chacun des autres, lu par cette frontière et coupé par son budget, répondu par la fermeture que nulle piste n'est ouverte, `command.not_found`, comme la fermeture répond tout appel qu'une frontière tient ; un appel encore dans la file d'entrée serait répondu `command.unavailable` ; `Host::play_waiting` dit qu'il en restait, ce que la fermeture écrit au journal).

Sa ligne de la table « Réglages » (§9) :

Réglages ajoutés à la table « Réglages » du §9 (`011-editeur-surface-de-commande.md`) : `editor.engine_host.close_boundaries`.

**6. Les sources locales.** Une source locale ne patiente jamais (attente 0) : un appel refusé
`command.busy` quand la file de la piste est pleine se redonne à l'image suivante, comme une touche.
Les essais qui partagent un hôte ouvrent plus de sources et de places de réponse que par défaut
(`command.local.sources_max`, `command.local.answers_capacity`, par le fichier du projet d'essai,
ces réglages n'étant pas admis en ligne de commande).

**7. Fichiers touchés hors de la liste du lot.** `app.rs` (le lancement et le redémarrage),
`engine_settings.rs` (la lecture du schéma et l'attente par la source locale), `lib.rs`,
`test_kit.rs` et `settings_target/tests.rs` (la nouvelle signature) : sans eux le lot ne compile pas.
Et `shell.rs`, `labels.rs`, `app/self_test_loop.rs` : l'indicateur de la barre d'état (« IA : pont
coupé », jusqu'ici une étiquette fixe) suit l'état réel du point d'entrée de l'hôte. Il dit « IA :
pont ouvert », à l'encre de succès, pendant que le point d'entrée sert, et « IA : pont coupé »,
estompé, sinon (sans hôte, avant que la fenêtre tienne la piste, une fois sa boucle finie). Le pont
le lève à l'ouverture et sa boucle le baisse quand elle s'arrête, sur un booléen atomique du réveil
de la fenêtre, qui réveille la boucle ; la fenêtre repeint alors la seule barre d'état. Essais :
`the_bridge_says_whether_the_link_of_the_host_serves` (le libellé et l'encre) et l'essai du lien
(coupé avant la piste, ouvert pendant qu'il sert, coupé après l'arrêt). Et, par exception du lot
demandée par l'agent qui conduit, le code de `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` l'ancien texte `108-le-programme-lit-et-suit-les-reglages-d-un-module` (archive) dans `t3dd_engine`
(`host/mod.rs`, `host/serve.rs`, `boot/mod.rs`, `run/mod.rs`, `run/modules.rs`, `run/start.rs`,
`service_only/mod.rs`, `tests/l7a_declaring.rs`) ; `Cargo.toml` de l'éditeur (`t3dd_utcp` pour les
essais seulement, point 9) ; `settings.rs` (le réglage `editor.engine_host.close_boundaries`, point 5) ; `config.rs` (les lignes de `link.*` et de `module.link.initial_state`, mises en œuvre par l'hôte, ne sont plus grisées : point 3) ; `tests/fixtures/declared-names.txt` de l'éditeur (le nom du réglage neuf, épinglé avec les autres) ; `Cargo.lock` (la dépendance d'essai `t3dd_utcp`) ; l'aide `docs/help/en/editor/editor.md` (« From a terminal », et la fermeture au chapitre de l'hôte).

**8. Ce qui reste du pas 3 : le lot `editeur-lien-suite` (promis, pas encore fait).** Rien n'est
retiré (DEC-264) : ce que ce lot ne fait pas passe à un lot nommé, qui le porte.
- **Ce qu'il porte.** Les évènements `editor.selection.changed`, `editor.scene.changed`,
  `editor.layout.changed`, `editor.document.changed`, `editor.project.changed` ; les commandes
  `editor.window.list`, `editor.layout.get` / `editor.layout.apply`, `editor.history.list`,
  `editor.capture` et `editor.session.export` ; l'auteur de chaque appel écrit au journal (C-8) ; la
  parité (point 9) étendue à ses évènements et à ses commandes.
- **Ses fichiers.** `command.rs` (les commandes, les lectures et les sujets des évènements),
  `session.rs` (l'émission des évènements à la frontière), `app.rs` (ce que la fenêtre change hors
  d'une commande : un document, un projet), `layout.rs` (la lecture et l'application d'une
  disposition), `editor_windows.rs` (la liste des fenêtres), `link.rs` (ses essais par le lien),
  l'aide `docs/help/en/editor/editor.md` ; d'autres seulement par une précision écrite dans le texte de ce design.
- **Ses dépendances.** Ce lot (`editeur-lien`) fusionné. Pour l'auteur : un gestionnaire de contrôle
  ne voit pas l'auteur de l'appel ; **demande à `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`** : l'auteur exposé au contexte de
  contrôle (`ControlCtx`), sa précision validée et son lot fusionné. Les évènements et les commandes
  n'attendent pas cette demande : seule la ligne de l'auteur au journal l'attend.
- **Sa place.** Dans la file unique du §14.2, juste après ce lot : « pas 2 ; L1 `reglages-hote` ;
  pas 3 ; `editeur-lien-suite` ; pas 3b ; … ». Le pas 3b et le pas 4 n'en dépendent pas et peuvent
  partir à côté, selon les places.
- **La ligne du §13.1** (« les commandes ne s'ouvrent pas encore au terminal, à MCP, à UTCP ») dit
  désormais ce qui reste : elle se ferme au lot `editeur-lien-suite`.

**9. La parité sur les trois surfaces (T-PIL-3), ce qui est vérifié.** L'essai
`a_terminal_reaches_the_editor_and_the_host_by_one_link` attache un client au point d'entrée de
l'hôte, comme un terminal, et par ce seul lien : il liste les commandes du domaine `editor`
(`command.list`, page après page) et trouve exactement celles que l'éditeur déclare ; il lit le
catalogue entier (`command.get_catalog`, forme `full`) et en fait la liste des outils d'un serveur
MCP (`t3dd_mcp::McpServer`, `tools/list`, exposition `all`) et le manuel UTCP (`t3dd_utcp::utcp_manual`,
modèle `cli`), et y trouve chaque commande `editor.*` ; il fait décrire `setting.set`, appelle
`editor.state.get` et `editor.panel.set`, que la fenêtre joue. Ce qui n'est pas vérifié ici :
l'appel d'une commande par un serveur MCP ou par un modèle UTCP lancés à part (leurs propres
essais le font, sur le même catalogue), et les évènements, qui viennent au lot `editeur-lien-suite`.

**10. Les mesures.** La mesure « avant et après » de `bench/editeur-interface-locale`, entre
`5796b2f29` (le départ du lot) et la tête du lot, sera passée par l'agent qui conduit, dans la série
de mesures faites au calme, et non par l'implémenteur. La mesure « glisser » attend son banc (lot
L10). Aucun banc n'a été lancé par ce lot.

**La technique, vérifiée sur internet (DEC-313), le 2026-12-16.** Un seul point d'entrée pour
l'application et l'automatisation, la fenêtre restant le seul fil qui touche l'interface : c'est ce
que font les protocoles de pilotage d'éditeurs (le protocole MCP, `modelcontextprotocol.io/specification`,
un serveur par hôte et des outils listés et appelés ; le protocole du débogueur de Chrome,
`chromedevtools.github.io/devtools-protocol`, des domaines de commandes et d'évènements sur une
seule connexion) ; et une file d'appels jouée par le fil de la boucle d'évènements, réveillé par un
évènement propre (`winit`, `EventLoopProxy::send_event`, `docs.rs/winit`), plutôt qu'un verrou
partagé.

**L'arrêt propre avec un vidage borné (point 5), vérifié sur internet (DEC-313), le 2026-12-16.** Les serveurs et les exécuteurs ferment en trois temps : ne plus rien accepter, laisser finir ce qui est en cours, puis couper à une borne. Le serveur HTTP de Go (`net/http`, `Server.Shutdown`, `pkg.go.dev/net/http`) ferme ses écoutes, puis attend que les connexions redeviennent oisives, sans fin sauf si le contexte donné expire, auquel cas il rend l'erreur du contexte et laisse les connexions en l'état. Tokio (`tokio.rs/tokio/topics/shutdown`, et `Runtime::shutdown_timeout`, `docs.rs/tokio`) dit d'attendre que les autres parties du programme s'arrêtent ; passé le délai de `shutdown_timeout`, le travail qui n'a pas fini est abandonné et ses fils laissés à eux-mêmes, sans réponse. Le moteur précise deux points : la borne se compte en frontières, chacune tenue par son budget, et non en temps du mur, si bien qu'une machine lente joue autant d'appels qu'une rapide, et qu'une boucle sans appel en attente s'arrête dès la première frontière vide ; et rien n'est abandonné sans réponse : ce qui attend encore au-delà de la borne est répondu par la fermeture de la piste (`command.unavailable`), et le journal le dit, au lieu d'un travail laissé en l'état.

## Profils de navigation (demande 266, 2026-12-23)

Un profil est une donnée : ses gestes, son mode de vol et ses touches. Ce qu'il ne dit pas reste celui du studio. Une seule table les tient (`navigation_profile.rs`), lue par un seul chemin.

| Profil | Tourner autour | Glisser | Approcher | Bouton gauche seul | Les touches volent | Touches changées |
|---|---|---|---|---|---|---|
| `studio` | Alt + gauche | milieu ; Maj + Alt + gauche | Alt + droit | marche | gauche ou droit tenu | — |
| `walk_and_fly` | Alt + gauche | milieu | Alt + droit | marche | gauche ou droit tenu | Q choisir, W déplacer, E tourner, R échelle |
| `select_and_fly` | Alt + gauche | milieu ; Alt + Ctrl + gauche (macOS : Option + ⌘ + gauche) | Alt + droit (macOS : aussi Option + Ctrl + gauche) | rectangle | droit tenu | W déplacer, E tourner, R échelle |
| `middle_orbit` | milieu | Maj + milieu | Ctrl + milieu | rectangle | droit tenu | `.` et `.` du pavé : cadrer ; pavé 1, 3, 7 : face, droite, dessus ; ⌘ + 1, 3, 7 : arrière, gauche, dessous ; pavé 4, 6, 8, 2 : tourner d'un pas ; ⇧` : marcher ; G, R et S du studio : déplacer, tourner, échelle |
| `always_fly` | Alt + gauche (du studio) | milieu | Alt + droit (du studio) | rectangle | toujours | ⌘1 choisir, ⌘2 déplacer, ⌘3 échelle, ⌘4 tourner |
| `custom` | au choix | au choix | au choix | au choix | au choix | — |

- Le bouton droit seul regarde autour de soi, dans chaque profil.
- Dans `custom`, le bouton gauche réservé au rectangle ne fait pas voler. Avec `any_button`, seul le bouton droit vole alors, et l'éditeur le dit (demande 279).
- La règle qui départage deux gestes : celui qui nomme le plus de touches tenues gagne.
- **Rectangle de sélection** (demande 276). Il choisit ce qu'il touche, même derrière un autre objet. Avec `editor.navigation.rectangle_whole`, il choisit seulement ce qu'il tient en entier. Échap l'abandonne. Lâché hors de la fenêtre, il finit là où il l'a quittée. Un clic choisit toujours.
- **Plusieurs entités choisies** (demande 276). Maj ou ⌘ avec un clic ajoute l'objet, ou le retire. Les mêmes touches gardent le choix pendant un rectangle. ⌘A choisit tout ce qui se voit. Dans l'arbre, Maj choisit une suite de lignes. Échap pendant un déplacement remet chaque entité à sa place, sans pas d'annulation. Un déplacement garde les entités de son début, même si le choix change en route.
- **L'entité qui mène** est la dernière choisie. Elle porte les poignées, et les propriétés la montrent.
- **Un seul pas d'historique** : déplacer, tourner, mettre à l'échelle, supprimer et masquer agissent sur toute la sélection. Annuler rend tout et choisit de nouveau ces entités. Un axe bloqué d'une entité ne bouge pas. Cadrer montre toute la sélection.
- Ne change encore que l'entité qui mène : les champs des propriétés, la couleur et le nom.
- **Ordre des touches** : défaut du studio, puis profil, puis choix de la personne. Changer de profil n'efface aucun choix, éditeur fermé puis rouvert ou non. Une touche de profil donnée à une autre action manque dans ce profil seul : l'action garde ses touches des autres profils. Un menu n'écrit pas la touche d'un profil que la personne a donnée à une autre action. Un bouton de la page Raccourcis remet les touches du profil.
- **Écarts voulus avec le web** : dans le profil `walk_and_fly`, les touches volent sous le bouton gauche ou droit, pas sous le droit seul ; Q choisit. Dans `select_and_fly`, Alt + Ctrl + gauche fait glisser.
- **La lettre écrite est celle de la touche qui joue** (demande 280). Une lettre par défaut d'une commande se lit par la lettre tapée : sur un clavier AZERTY, ⌘Z annule et ⌘Q ferme, jamais ⌘W ni ⌘A. Sa place sert seulement sur un clavier d'un autre alphabet (russe, grec, hébreu), même si la touche y tape une ponctuation. Une lettre accentuée est latine : `à`, à la place du Z sur un clavier Bépo, n'annule pas. Dans un profil où les touches volent toujours, une touche du vol garde sa place : une lettre par défaut d'une commande y vole (S recule ; F, que Colemak met à la place du E, monte), sauf si la personne l'a donnée à une commande. Les touches du vol se lisent par leur place : Z, Q, S et D volent sur AZERTY. Les menus, les bulles et la page Raccourcis écrivent alors ces lettres. Ils les récrivent quand la disposition change. `editor.shortcut.list` donne les deux : `keys`, que reprend `editor.shortcut.set`, et `shown`, ce qui est écrit.
- **Vol sans bouton** (`always_fly`) : un clic choisit pendant le vol. Le vol s'arrête quand une autre fenêtre prend le clavier.
- **Molette pendant un vol au bouton droit** : elle change la vitesse de la caméra jusqu'à la fermeture. Le réglage ne change pas. Les crans d'une même image se jouent en une fois.
- **Pivot de l'orbite** (demande 278). Il se décide au début du geste, dans cet ordre. D'abord le milieu de la sélection, si `editor.navigation.orbit_selection` est vrai et si la vue le montre. Ensuite le point sous le pointeur, si `editor.navigation.orbit_pointer` est vrai : la face d'un objet, sinon le sol. Sinon, ce que la caméra regarde. Le pivot reste à sa place dans l'image.
- **Vues** (demande 278) : face, arrière, droite, gauche, dessus et dessous. La caméra garde ce qu'elle regarde et sa distance. Elles sont dans Fenêtre › Point de vue. Le pavé numérique les joue dans `middle_orbit`. Un chiffre du pavé (« Num1 ») et le même chiffre de la rangée du haut sont deux touches : chacune se donne à part, dans la page des raccourcis ou par `editor.shortcut.set`. Une vue sans perspective n'existe pas encore.
- **Marche au pointeur capturé** (demande 278) : Fenêtre › Marcher. La souris tourne la tête, les touches du vol avancent, la molette change la vitesse. Échap, un bouton de la souris, la même action ou une autre fenêtre l'arrête. L'appui qui l'arrête ne choisit rien.
- **Commandes** : `editor.selection.set`, `.add`, `.remove`, `.set_all`, `.set_to`, `.set_within`, `.clear` ; `editor.camera.move_around`, `editor.camera_view.set`, `editor.camera_walk.set` ; `editor.navigation.list`, `editor.shortcut.list` (lecture) ; `editor.shortcut.restore`, `editor.shortcut.set`, `setting.set` sur `editor.navigation.*` (changement).
- **Tourner et mettre à l'échelle** (demande 277). Studio : V choisir, G déplacer, R tourner, S échelle, M aimantation. Les flèches déplacent le long des axes du monde. Les anneaux tournent autour de ces axes. Les bras mettent à l'échelle le long des axes de l'objet ; Maj garde les proportions.
- **Avec plusieurs entités**, les autres tournent autour de celle qui mène, ou s'en éloignent selon l'échelle. Tout fait un seul pas d'annulation. Un axe bloqué garde la position de l'entité, pas sa rotation ni son échelle. Le cadenas est donc sur les lignes de la position seule. Une entité qui atteint une borne d'échelle s'arrête sur ses trois axes : elle garde ses proportions.
- **Aimantation** (Fenêtre › « Magnétisme ») : éteinte au départ, gardée pour la session. Les pas sont ceux de la barre de la vue. Une position et une échelle tombent sur un multiple du pas. Une rotation avance par pas entiers depuis son départ. Une commande va toujours à la valeur exacte.
- **Annuler sur une boîte qui bouge seule** : sa rotation ou son échelle revient ; elle reste là où son mouvement l'a menée.
- **Champs** : la position, la rotation et l'échelle se modifient dans les propriétés. Les angles sont en degrés, autour des axes x, puis y, puis z du monde. L'échelle va de 0,001 à 10 000 : une valeur au-delà est ramenée à la borne dans un champ, refusée dans une commande. Tirer un champ d'un point tourne de 1° (`editor.chart.rotation_drag_step`) ou change l'échelle de 0,01 (`editor.chart.scale_drag_step`). Maj fait dix pas ; Option fait un dixième de pas (`controls.look.fine_share`). Un angle et une échelle tapés sont gardés exactement ; une échelle s'écrit avec quatre décimales au plus.
- **Fichier de scène** : les composants `editor.rotation` et `editor.scale` s'ajoutent. Un fichier qui ne les a pas donne des entités droites, à leur taille. Une position infinie est lue 0 sur cet axe. Une position qui n'est pas un nombre est refusée à la lecture : le journal le dit, l'objet reste dans le fichier et la vue ne le montre pas.
- **Commandes** : `editor.rotation.set`, `editor.scale.set` (un axe absent garde sa valeur ; `ongoing` et `together` comme `editor.position.set`), `editor.tool.set {tool}`, `editor.snapping.set {on}`.
- **Pas encore fait** : des poignées dans l'espace de l'objet pour déplacer et tourner.
