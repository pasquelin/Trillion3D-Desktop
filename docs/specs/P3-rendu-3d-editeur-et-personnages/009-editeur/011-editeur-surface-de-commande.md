# editeur — 9. Surface de commande … Dans l'éditeur
Index : [009-editeur-sommaire-et-validation.md](009-editeur-sommaire-et-validation.md)

## 9. Surface de commande

**Les commandes d'aujourd'hui**, toutes dans le registre du moteur, module `preview` ; au pas 2, le module
devient `editor` et chaque nom perd `preview.` pour `editor.` (une seule écriture : l'ancien nom part dans
le même lot, aucun alias). Les noms ci-dessous sont ceux d'après le pas 2.

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Événements émis |
|---------------------|-----------|----------|-------|:---:|-----------------|
| `editor.selection.set`, `.clear` | entité | — | choisit, ou vide le choix | non | (pas 3) `editor.selection.changed` |
| `editor.selection.add`, `.remove` (demande 276) | entité | — | choisit une entité de plus, qui mène alors le choix ; ou la retire du choix | non | — |
| `editor.selection.set_all` (demande 276) | — | — | choisit tout ce que la scène montre ; refusée au-delà d'`editor.chosen_most` (`editor.too_many_chosen`), rien ne change alors | non | — |
| `editor.selection.set_to` (demande 276) | entité | — | choisit les lignes de l'arbre, de celle qui mène à celle-ci ; les lignes que la recherche cache restent dehors, et les entités masquées entre les deux | non | — |
| `editor.selection.set_within` (demande 276) | `left`, `top`, `right`, `bottom` (parts de la vue, 0 à 1, depuis son coin haut gauche), `add` | — | choisit ce qu'un rectangle de la vue touche ; `add` garde ce qui l'était | non | — |
| `editor.entity.create`, `.remove` | sorte, place et nom facultatifs ; entité ou nom, sinon l'objet choisi | `create` : l'objet fait et son entité ; `remove` : — | fait ou retire une entité, un pas d'annulation | `remove` : oui, annulable, essai à blanc | (pas 3) `editor.scene.changed` |
| `editor.entity.get` | entité ou nom ; rien : l'objet choisi | nom, forme, place, taille, couleur, visibilité | lit un objet de la scène de l'éditeur ; une boîte mobile se trouve par son nom, comme tout objet de l'arbre | non | — |
| `editor.mcp_config.copy` | — | la configuration, en JSON | met au presse-papiers ce qui relie une IA à l'éditeur, trouvé par son projet (« Connecter une IA (MCP)… ») ; l'outil `t3dd` nommé est celui posé à côté du programme : le paquet (`--app-bundle`) le contient à cette place, et ne se fait pas sans lui | non | — |
| `editor.position.set`, `editor.entity.move` | entité, position ; phase du geste (`ongoing` de `editor.position.set` : le geste continue ; absent : faux) | — | place, un pas par geste ; seuls les appels qui disent `ongoing` se réunissent ; un appel qui ne le dit pas est un pas entier, ou finit le geste (essai `a_call_that_says_no_gesture_is_a_whole_step`) ; `editor.entity.move` seule suffit à un programme (la place de départ, facultative, se lit dans le monde ; donnée fausse : `command.conflict`) ; un geste jamais fini reste un pas annulable et marque la scène modifiée ; un geste reste un seul pas quand un autre auteur, ou la même personne, modifie autre chose de la scène pendant ce temps ; limite acceptée : si cet auteur déplace l'objet même que la personne tire, deux pas restent (essai `a_gesture_cut_ends_is_given_up_or_is_left_behind`) | non | idem |
| `editor.rotation.set`, `editor.scale.set` (demande 277) | entité ; `x`, `y`, `z` (degrés, ou échelle ; absent : inchangé) ; `ongoing`, `together` comme `editor.position.set` | — | tourne ou met à l'échelle, un pas par geste ; un axe absent garde ce que le geste lui a donné | non | idem |
| `editor.colour.set`, `editor.colour_shown.set`, `editor.visibility.set`, `editor.entity_name.set` | entité, valeur ; `ongoing` pour `editor.colour_shown.set` | — | une propriété, un pas ; `editor.colour_shown.set` est un geste quand il dit `ongoing`, comme `editor.position.set` : jamais fini, il reste un pas annulable et marque la scène modifiée | non | idem |
| `editor.edit.undo`, `.redo`, `editor.history.clear` | — | le pas joué | annule, rétablit ; vide l'historique (grisée et dit pourquoi s'il est vide) | `clear` : oui, classe `destroy`, accord demandé, « ne peut pas être annulée » avant (dans son plan) et après | idem |
| `editor.camera.move`, `.restore`, `editor.camera_target.set`, `.set_chosen` | angles, distance ; entité | — | place la caméra, cadre une entité | non | — |
| `editor.tool.set` | `tool` : `choose`, `move`, `rotate` ou `scale` | — | prend un outil de la vue | non | — |
| `editor.snapping.set` (demande 277) | `on` | — | les poignées de la vue avancent par les pas de sa barre, ou librement | non | — |
| `editor.panel.set`, `.open`, `.move`, `editor.panel_rail.set`, `editor.layout.restore` | panneau, place, ouvert | — | ouvre, ferme, déplace, détache un panneau ; rend la disposition d'origine | `layout.restore` : perd la disposition, confirmée | (pas 3) `editor.layout.changed` |
| `editor.window.set`, `editor.settings.open`, `.close`, `editor.view_maximized.set`, `editor.fullscreen.set` | fenêtre, ouverte | — | ouvre, ferme une fenêtre de l'éditeur ; agrandit la vue ; plein écran du système | non | — |
| `editor.window.get` | nom de la fenêtre ; rien : toutes celles ouvertes | par fenêtre : titre, page, aide, parties (nom, sorte, mots, valeur, choix possibles, si elle se joue, si elle a le clavier) | lit ce que montre une fenêtre (`settings`, `modules`, `new_document`, `licences`, `about`, `picker`, `panel_<numéro>`), comme dessinée la dernière fois | non | — |
| `editor.window.part.run` | fenêtre, partie, nom, texte | — | presse une partie d'une fenêtre, ou lui donne `text` (un champ, une ligne d'une liste, un choix, une couleur `#rrggbb`) ; refusée (`editor.unknown_name`) si la fenêtre est fermée, la partie absente ou grisée, le texte hors des choix. La partie se joue avec les droits de la personne : l'appel d'un programme attend donc l'accord de cette personne à chaque fois, même sous l'accord de la séance et dans un appel groupé (`command.run_batch`). Un programme donne toujours `name`, les mots de la partie : la personne les lit, et une autre partie venue à cette place entre-temps ne se joue pas. Un programme ne joue jamais la ligne d'un réglage marqué `admin`, ni Appliquer et OK quand la valeur d'un tel réglage attend (`command.permission_denied`). Pour écrire un réglage, un programme emploie `setting.set`, qui suit ses propres droits | oui, pour un programme | — |
| `editor.scroll.move`, `editor.folder.set`, `editor.folder_branch.set`, `editor.sort.set`, `editor.filter.set`, `editor.scene_root.set`, `editor.scene_part.set` | panneau, valeur | — | ce que montrent les panneaux ; `editor.scene_part.set` est refusée (`editor.part_absent`) tant que le moteur ne dessine pas la partie, en disant de régler `render.plain_light.*` par `setting.set` | non | — |
| `editor.log.clear`, `editor.log_filter.set`, `editor.readout.set` | — ; filtre ; façon de compter | — | le journal, le compteur | `log.clear` : non (le journal n'est pas un document) | — |
| `editor.setting.set`, `.clear` | nom, valeur, cadre | — | écrit un réglage du moteur (aujourd'hui la séance) ; **retirées au lot L1 d'`docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/001-editeur-reglages-sommaire-et-validation.md`**, la fenêtre n'appelant plus que `setting.*` dans la cible choisie (demande E) | non | `setting.changed` (du registre) |
| `editor.module.set` | module, allumé | — | la fenêtre Modules ; refusée (`editor.module_absent`) tant que le moteur n'a pas le module, en disant d'appeler `module.list`, `module.enable` et `module.disable` | non | `module.*` (du moteur, quand branché) |
| `editor.swarm.add`, `.remove`, `editor.world.pause`, `.resume` | — | — | la nuée de la vue provisoire ; retirées au pas 10 avec elle. Le plan de `.add` et `.remove` dit le nombre de cubes et ce qui est perdu pour de bon : les changements des cubes de la nuée et le retour des objets retirés (demande 414) | non | — |
| `editor.unbuilt.list` | — | les lignes grisées et ce qu'elles attendent | lecture | non | — |
| `editor.app.close` | `discard`, `unwaited` (non par défaut) | — | quitte ; refusée quand la scène a des changements non enregistrés (`editor.unsaved`), sauf avec `discard`, qui oublie ceux faits avant l'appel ; attend les enregistrements en cours, sauf avec `unwaited` | oui quand du travail serait perdu | — |
| `editor.app.cancel_close` | — | — | annule une fermeture qui attend : l'éditeur reste ouvert, les enregistrements continuent | non | — |
| `editor.document.open`, `.choose`, `.close` (pas 2) | document ; onglet | — | ouvre un document (l'accueil, la carte d'un récent, `Fichier › Documents récents`), choisit ou ferme son onglet | `close` : non tant qu'aucun document ne s'enregistre ; ensuite oui, confirmée par l'alerte quand du travail serait perdu | (pas 3) `editor.document.changed` |
| `editor.layout.size.set` (pas 2) | poignée, position | — | règle une largeur de colonne ou un partage de moitiés, un appel par image pendant le geste | non | (pas 3) `editor.layout.changed` |
| `editor.fold.set` (pas 2) | panneau, section, ouverte | — | replie ou rouvre une section (propriétés, famille des récents de l'accueil, groupe de la bibliothèque) | non | — |
| `editor.view_tool.set` (pas 2) | liste de la barre de la vue, valeur | — | ce qu'une liste d'une barre d'outils de la vue garde (le pas de la grille, et les autres choix qu'elle tient) | non | — |
| `editor.files_view.set` (pas 2) | grille ou liste | — | la façon dont le panneau des fichiers montre ses fichiers | non | — |
| `editor.collection.create` (pas 2) | nom | la collection | une collection neuve dans la colonne des dossiers | non | — |
| `editor.field.choose` (pas 2) | champ, valeur | — | la valeur d'un champ d'asset ou d'une liste d'un formulaire qui ne porte pas de réglage du moteur (données d'exemple aujourd'hui) | non | — |
| `editor.project.open` (pas 2) | dossier ; `opened` (la fenêtre seule, une fois le dossier lu ; décision intégrée 16) ; `discard` (oublie les changements non enregistrés de la scène) | `pending`, qui nomme `editor.project.get_change` | ouvre un dossier de projet (la boîte du système, ou un récent), l'inscrit parmi les récents et y redémarre le moteur, sans fermer l'éditeur (spec 356) | non | (pas 3) `editor.project.changed` |
| `editor.project.get_change` | `invocation` (le numéro de l'appel qui a demandé le changement) | l'étape (`ready`, `reading`, `stopping`, `starting`, `failed`), le numéro de l'appel, le projet, celui d'avant, l'erreur (`error`), `waits_for`. Après un refus du moteur : `error_code` (le code), `file` (le chemin entier du fichier ou du dossier), `line` et `column` (la place de la faute, 0 sans place), `remedy` (quoi faire) | dit où en est le changement de projet demandé en dernier (spec 356) | non | — |
| `editor.recent_project.remove` (pas 2, décision intégrée 16) | dossier | — | retire un projet des récents ; la fenêtre l'appelle pour un récent dont le dossier n'existe plus | non | — |
| `editor.scroll.move` étendu (pas 2) | panneau, lignes | — | le défilement de **tout** panneau, plus seulement de l'arbre de la scène | non | — |
| `editor.settings.open` étendu (pas 2 ; une seule extension, `001-editeur-reglages-sommaire-et-validation.md` §9 la reprend sans la changer) | `page?`, `search?`, `name?`, `in_place` (la fenêtre reste où elle est : ce qu'elle demande pour elle-même ; décision intégrée 16) | — | ouvre la fenêtre Réglages sur une page, avec une recherche, ou sur la ligne d'un réglage nommé (sa page, défilée jusqu'à elle, le focus dessus ; EX-25) ; dès L4 d'`docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/001-editeur-reglages-sommaire-et-validation.md`, `page` nomme une page tirée du schéma | non | — |
| `editor.camera.move_head` (décision intégrée 1, point 3) | `across`, `up` (radians, ±2π au plus par appel), `forward` (mètres, ±`editor.camera.travel_most_m`) | — | tourne la tête de la caméra là où elle est, puis la fait marcher au ras du sol dans le sens où elle regarde (en arrière si négatif) ; ce qu'elle regarde suit ; refusée au-delà de la valeur courante d'`editor.camera.travel_most_m` (`editor.too_far`, la plage dite) | non | — |
| `editor.camera.step` (décision intégrée 1, point 3) | `forward`, `right`, `rise` (chacun de -1 à 1), `metres` (±`editor.camera.travel_most_m`) | — | un pas de vol : `metres` le long de la somme des directions données ; refusée sans direction (`editor.no_way`, les trois nulles) ; refusée au-delà de la valeur courante d'`editor.camera.travel_most_m` (`editor.too_far`, la plage dite) | non | — |
| `editor.camera.move_across` (décision intégrée 1, point 3) | `right`, `up` (mètres, ±`editor.camera.travel_most_m`) | — | fait glisser la caméra dans le plan de sa vue, sans la tourner ; refusée au-delà de la valeur courante d'`editor.camera.travel_most_m` (`editor.too_far`, la plage dite) | non | — |
| `editor.camera.move_around` (demande 278) | `across`, `up` (radians), `around` (x, y, z, mètres) | — | tourne la caméra autour d'un point, qui reste à sa place dans la vue | non | — |
| `editor.camera_view.set` (demande 278) | `side` : `front`, `back`, `right`, `left`, `top`, `bottom` | — | regarde le même point depuis ce côté, à la même distance | non | — |
| `editor.camera_walk.set` (demande 278) | `on` | — | commence ou arrête la marche au pointeur capturé ; elle finit aussitôt si une autre fenêtre a le clavier ou si un autre document est devant ; `editor.state.get` dit `walking` | non | — |
| `editor.camera_speed.set` (décision intégrée 1, point 3) | `speed` (mètres par seconde, dans les bornes d'`editor.navigation.fly_speed`) | — | la vitesse de vol et de marche de la caméra (la liste « Vitesse » de la barre de la vue l'appelle) | non | — |
| `editor.visibility.set_chosen` (décision intégrée 1, point 3) | `on` | — | montre ou masque les entités choisies en un pas, comme `editor.visibility.set` ; refusée sans entité choisie (`editor.none_chosen`), pendant une fabrication (`editor.making`), entité disparue (`editor.gone`) | non | (pas 3) `editor.scene.changed` |
| `editor.history_step.set` (décision intégrée 1, point 3) | `row` (0 : le plus ancien état que l'historique atteint ; puis une ligne par édition) | — | revient ou avance jusqu'à ce pas de l'historique du document devant, autant d'annulations ou de rétablissements, chacun joué comme `editor.edit.undo` ou `.redo` ; refusée quand le document devant ne tient pas d'historique (`editor.no_history`), pendant une fabrication (`editor.making`), pour une ligne qui n'existe pas (`editor.unknown`), entité disparue d'un pas rejoué (`editor.gone`) | non (chaque pas reste annulable) | (pas 3) `editor.scene.changed` |
| `editor.navigation.list` (demande 266) | — | `active`, `profiles` (nom, nom affiché, gestes, mode de vol, touches changées) | lit les profils de navigation ; ne change rien | non | — |
| `editor.shortcut.list` (demande 266) | — | `shortcuts` (action, touches de chaque place, `given` : changées par la personne) | lit le raccourci de chaque action ; ne change rien | non | — |
| `editor.shortcut.restore` (demande 266) | — | — | rend à chaque action les touches du profil de navigation ; les choix de la personne sont oubliés | non | — |
| `editor.shortcut.set` (manquait au tableau, déjà dans le code avant la finition ; décision intégrée 1, point 3) | `action` (son numéro à la page des raccourcis, stable : une action ajoutée vient à la fin, `command.rs` ; il devient un nom au pas 2, PIL-1), `slot` (0 ou 1), `keys` (écrites comme la page les écrit ; vide : aucune), `default`, `taken` | — | donne une combinaison à un emplacement d'un raccourci, le vide, ou lui rend son défaut ; avec `taken`, l'emplacement perd ces touches par défaut, données à une autre action, et garde celles d'un autre profil de navigation ; refusée (`editor.bad_keys`) pour des touches qu'une ligne des menus du système garde, pour une combinaison donnée avec `default`, et pour une direction du vol qui n'est pas une touche seule (point 2) | non | — |

**Les gestes encore sans commande** (B2 de la conformité ; lus dans le code à la tête `41b918d7`). Chacun
change ce que l'éditeur garde sans passer par le registre, et reçoit sa commande au pas 2. **L'inventaire
complet, relu au départ du pas 2, est au point 1 de la décision intégrée 16 ; il remplace ce tableau et fait foi.**

| Geste | Où dans le code | Commande au pas 2 |
|-------|-----------------|-------------------|
| ouvrir un document depuis l'accueil, la carte d'un récent, `Fichier › Documents récents` | `documents.rs` (`open_document`) appelé par `app.rs` (`menu_event`, `play` pour `RecentOpen`) | `editor.document.open` |
| choisir l'onglet d'un document, fermer un onglet | `documents.rs` (`event_band`, `close_place`), `app.rs` | `editor.document.choose`, `.close` |
| tirer une poignée entre deux zones (largeur des colonnes, partage des moitiés) | `app.rs` `give_sash`, qui écrit `session.editor.layout.sizes` | `editor.layout.size.set` |
| replier une section des propriétés, la famille des récents de l'accueil | `app.rs` `play` (`Fold`, `RecentFold`) | `editor.fold.set` |
| un choix gardé par une liste d'une barre d'outils de la vue (le pas de la grille…) | `view_tools.rs` (`ToolAsk::None`, « a choice the bar keeps ») | `editor.view_tool.set` |
| montrer les fichiers en grille ou en liste | `app.rs` `take_bar` (`BarIntent::View`) | `editor.files_view.set` |
| créer une collection | `app.rs` `give_folders` (`inputs.collections.push`) | `editor.collection.create` |
| choisir un asset dans un champ d'asset ; une liste d'un formulaire sans réglage du moteur | `app.rs` `take_asset`, `choose_in_list` | `editor.field.choose` |
| ouvrir un dossier de projet ; les projets récents | aucun geste à `2448fe18f` (l'inventaire du pas 2, décision intégrée 16, point 1, ligne 16, le dit : `take_files` et `take_project` n'existaient plus) | `editor.project.open` |
| faire défiler un panneau autre que l'arbre de la scène | les listes et tables de chaque panneau | `editor.scroll.move` (le panneau en argument) |
| la page et la recherche de la fenêtre Réglages | `config.rs` | `editor.settings.open` (`page`, `search` ; et `name`, EX-25), accordé avec `docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/001-editeur-reglages-sommaire-et-validation.md` |
| **la remise en place d'un geste abandonné au début de la fabrication d'un monde** : la position tirée dans son champ, l'entité tirée par une poignée de la vue, la couleur tirée dans le sélecteur ; écrite directement sur le monde, sans commande, sans pas d'annulation, sans ligne de journal (décision intégrée 1, point 1) | `app.rs` `give_up_edits`, `GivenUp::put_back` (`swarm.place`, `swarm.paint`) | **aucune au pas 2** : la seule écriture sur le monde hors d'une commande, gardée par décision du conducteur (DEC-090, DEC-277) ; l'essai `every_gesture_of_the_self_test_is_a_command_in_the_calls_log` la nomme comme seule exception admise et rougit sur toute autre ; levée au pas 6, où le geste est une transaction ouverte du moteur que le début de la fabrication annule |

**Ce qui n'est pas une action** (et ne reçoit pas de commande) : l'état d'un geste en cours — le survol,
le focus, une liste ouverte, les touches tapées dans un champ avant validation, la poignée tenue. Le
résultat du geste, lui, est une commande. **L'inventaire est complet au départ du pas 2** : le lot relit
chaque `Hit`, chaque intention rendue par un composant, chaque ligne de menu, chaque touche et chaque
événement de fenêtre, et l'écrit dans ce tableau, dans le texte de ce design, avant de coder ; ce qui manque ici y
entre. **Ce qui le garde ensuite** : (1) les données que l'éditeur garde (session, documents, disposition,
choix des panneaux) ne s'écrivent que dans l'application d'une commande (un module dont seuls les
gestionnaires de commandes ont l'accès en écriture) ; (2) l'essai
`every_gesture_of_the_self_test_is_a_command_in_the_calls_log` joue chaque geste de l'auto-essai et
rougit si une donnée gardée change sans qu'un appel figure au journal des appels ; (3) la parité du pas 3.

**Ce que le pas 3 ajoute** (EX-6, EX-25, règle 09), lectures sans effet : `editor.state.get` (sélection,
outil, document, mode du compteur, la fenêtre Réglages ouverte, sa page et sa ligne), `editor.window.list` (fenêtres, place, taille, écran, état),
`editor.layout.get` et `editor.layout.apply`, `editor.history.list` (titres, taille, ce qui n'est pas
annulable et pourquoi), `editor.capture` (l'image d'une fenêtre ou de la vue, sans fenêtre comprise ;
faite pour la vue et pour la fenêtre principale : une image composée après l'appel, en PNG, bornée par
`editor.capture_side_most`. Elle montre l'effet des commandes d'avant. Elle attend la fenêtre
`editor.capture_wait_ms` au plus (2 000 ms par défaut, de 100 à 60 000), un redimensionnement compris, puis dit quoi faire (demande 296) ; les autres fenêtres et le mode sans fenêtre restent à faire) et
`editor.session.export` (la session en script de commandes rejouable, PIL-8). Les commandes du calibreur
(`editor.calibrator.*`) sont celles de `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/001-mires-sommaire-et-validation.md` A1.6 sous ce préfixe. **Rien n'est accessible par la
seule interface après le pas 2** : la garde des données gardées, l'essai de l'auto-essai et la parité du
pas 3 le tiennent.

### Réglages

Aujourd'hui, les valeurs de l'éditeur sont des **constantes nommées** (`theme.rs` : 237 ; `app.rs`, les
composants), des nombres écrits dans les expressions et des **arguments de la ligne de commande**
(`args.rs`) : c'est un écart à la règle 10. **Il est levé à l'entrée, pas après** (DEC-236 : ni liste de
refus, ni avertissement provisoire) : sous `crates/`, l'étape `hardcoded` de `tools/check.sh` refuse toute
constante sans la phrase `Fixed (<sorte>):` ni `Setting default (<clé>):` et tout nombre dans une
expression, et `settings-coverage` (C-9) refuse un réglage non déclaré. Donc : **au lot E1**, chaque
constante et chaque nombre des composants reçoit sa phrase (`Fixed (<sorte>):` et sa raison pour une vraie
constante, `Setting default (<clé>):` pour une valeur de comportement), les réglages `controls.look.*` et
`controls.text.*` sont déclarés dans ce lot et `Look::chart` lit leurs valeurs (`LookValues`, dont le
défaut est la charte) ; **au lot E2**, de même pour l'éditeur et ses réglages `editor.*` (la ligne de
commande devient une source de ces réglages, plus une liste de valeurs à elle), l'éditeur lit les
valeurs du registre et refait son `Look` quand un réglage `controls.look.*` change ; **au pas 5**, il ne
reste que la disposition et la place des fenêtres, en réglages de l'éditeur écrits en Global, et ce que
E1 et E2 n'auraient pas pu déclarer, chacun nommé au lot. Chaque réglage déclaré à E1 et E2 porte aussi
son titre court et sa catégorie (`editor(title = …, category = …)`), la catégorie nommant la page
« Préférences » du web où la fenêtre Réglages le range (`001-editeur-reglages-sommaire-et-validation.md` §3.6). Chaque défaut est
gardé tel quel (il vient de la charte du web ou d'un choix du mainteneur) ; la table donne les principaux,
les autres suivent la même forme par famille.

**Leurs sources** (le choix du mainteneur du 2026-12-03 : les préférences de l'éditeur « En global »,
`001-editeur-reglages-sommaire-et-validation.md` §3.4) : la colonne « Portée » dit **utilisateur** (les préférences de la personne)
ou **poste** (ce qui dépend de la machine) ; leurs sources sont, pour toutes, **Global** (`all_projects`,
dès la demande A d'`docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/001-editeur-reglages-sommaire-et-validation.md` codée : la règle par défaut de la macro la donne à `editor.*` et
`controls.look.*`), **joueur** (le fichier du joueur de ce projet, hors du projet : un projet qui en
change un pour lui) et **séance** ; jamais le projet versionné (T-EDI-6). D'ici la demande A, joueur et
séance seulement.

| Réglage | Type | Défaut, et d'où il vient | Bornes | Unité | Portée | Prise d'effet | Valeur par niveau de rendu |
|---------|------|--------------------------|--------|-------|--------|:---:|----------------------------|
| `editor.history.depth` | entier | 64 (choix de l'éditeur, `--history`) ; remplacé au pas 6 par le budget de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` | 1 à 100 000 | pas | utilisateur | immédiat | — |
| `editor.readout.period_ms` | décimal | 200 (mainteneur, écart voulu 9) | 50 à 2 000 | ms | utilisateur | immédiat | — |
| `editor.readout.per_image` | booléen | vrai (mainteneur, écart voulu 9) | — | — | utilisateur | immédiat | — |
| `editor.tooltip.delay_ms` | entier | 1 000 (DEC-287, choix du mainteneur, qui suit la charte §4.14 ; `theme.rs` `TOOLTIP_DELAY` ; plus de mesure à refaire : décision intégrée 1, point 4) ; devient `ui.tooltip.delay_ms` au passage à `t3dd_ui` (un nom, jamais deux) ; sans effet avec la bulle du système (REG-14), sauf pour la bulle à courbes du compteur | 0 à 5 000 | ms | utilisateur | immédiat | — |
| `editor.tooltip.host` | choix : `system`, `own` | **`own` partout d'ici le temps des bulles du pas 8b** (réponse du mainteneur du 2026-12-03, « Les garder en attendant » : nos bulles gardées sous macOS et Windows en attendant celles du système) ; ce temps passe le défaut à `system` sous macOS et Windows, `own` restant sous Linux (DEC-276 (2) ; lu du système au démarrage) ; avec `system` choisi avant ce temps, aucune bulle n'est montrée (la capacité bloquée et dite), sauf la bulle à courbes du compteur, toujours la nôtre ; au pas 8b, `system` ouvre la bulle du système ; devient `ui.tooltip.host` au passage à `t3dd_ui` (un nom, jamais deux) | — | — | utilisateur | immédiat | — |
| `editor.click.slop_px` | décimal | 4 | 0 à 32 | pixel | utilisateur | immédiat | — |
| `editor.wheel.points_per_step` | décimal | 40 | 1 à 400 | point | utilisateur | immédiat | — |
| `editor.window.default_size_pt` | couple | 1440 × 900 (ouverture non agrandie) | 640 à 16 384 | point | utilisateur | rechargement | — |
| `editor.window.open_maximized` | booléen | vrai (mainteneur, suite 35) | — | — | utilisateur | rechargement | — |
| `editor.language` | texte | la langue du système | les quinze langues | — | utilisateur | immédiat | — |
| `editor.region` | texte | la région du système (EX-40) | régions connues | — | utilisateur | immédiat | — |
| `editor.layout.save_delay_ms` | entier | 0 : à chaque changement (EX-22) | 0 à 60 000 | ms | utilisateur | immédiat | — |
| `editor.project.path` | chemin | le projet d'exemple de la crate | — | — | utilisateur | rechargement | — |
| `editor.font.path` | chemin | vide : la police sans empattement du système, demandée à Fontique par sa famille générique (plus aucun chemin écrit, E2 ; aujourd'hui `/System/Library/Fonts/SFNS.ttf` dans `args.rs`) ; un chemin donné remplace la police du système | — | — | utilisateur | rechargement | — |
| `controls.text.mono_family` | texte | vide : la police à chasse fixe du système, demandée à Fontique (plus de liste de chemins de macOS, E1 ; aujourd'hui `SFNSMono.ttf`, `Menlo.ttc` dans `text.rs`) | — | — | utilisateur | rechargement | — |
| `editor.present.images_in_flight` | entier | 4 aujourd'hui (une de plus que les images d'une couche de Metal) ; 2 dès que la mesure du pas 1 le permet (T-LAT-2) ; retiré au pas 9, où `present.*` de `t3dd_present` le remplace (au plus 2, un nom, jamais deux) | 1 à 4 aujourd'hui ; 1 à 2 dès que le défaut passe à 2 | image | poste | rechargement | — |
| `editor.present.assumed_rate_hz` | entier | 60, seulement si l'écran n'en dit aucune | 24 à 1 000 | Hz | poste | immédiat | — |
| `editor.view.bands` | entier | lu des cœurs donnés à l'image (0 = la règle) | 0 à 1 024 | bande | poste | rechargement | — |
| `editor.measure.least_presented`, `editor.measure.most_idle_wakes` | décimal, entier | 0,5 ; 1 000 (mesure) | 0 à 1 ; 1 à 10⁶ | — | poste | immédiat | — |
| `editor.navigation.fly_speed` | décimal | 4 (le web, `stores/bindings.ts` `FLY_SPEED`, commit `7a9fe9d0` ; `theme.rs` `CAMERA_SPEED`) : la vitesse au lancement, que `editor.camera_speed.set` et la liste « Vitesse » changent pour la séance | 0,5 à 200 (le web, même source ; `theme.rs` `CAMERA_SPEED_BOUNDS`) ; les mêmes bornes pour l'argument de `editor.camera_speed.set`, une seule source | m/s | utilisateur | immédiat | — |
| `editor.navigation.speed_choices` | liste de décimaux | les douze vitesses du web, de 0,5 à 200 (`src/features/viewport/snapping.ts:42`, commit `7a9fe9d0`) : les lignes de la liste « Vitesse » de la barre de la vue ; l'aperçu passe de ses cinq (1 à 16, `theme.rs` `CAMERA_SPEEDS`) à ces douze au lot `apercu/ecarts-finition`, si bien qu'E2 garde le défaut tel quel | chacune dans les bornes d'`editor.navigation.fly_speed` ; 1 à 32 vitesses, croissantes, sans doublon | m/s | utilisateur | immédiat | — |
| `editor.navigation.boost_factor` | décimal | 3 (le web, `BOOST_FACTOR` ; `theme.rs` `FLY_BOOST`) | 1 à 10 (le web) | fois | utilisateur | immédiat | — |
| `editor.navigation.boost_key` | choix : `shift`, `alt` (Option sous macOS) | `shift`, l'une ou l'autre touche Maj (le web : Maj gauche seule ; ici les deux, la seconde n'ayant pas d'autre usage pendant un vol) ; `control` et la touche ⌘ / Windows sont exclues : le vol n'est jamais pris avec elles (point 2 (a)) ; décision intégrée 1, point 2 | — | — | utilisateur | immédiat | — |
| `editor.navigation.orbit_turn_per_height` | décimal | 2π : un tour pour un glissé de toute la hauteur de la vue (le web, `engine/navigationMath.ts` `ORBIT_TURN_PER_HEIGHT` ; `theme.rs`) | 0,1 à 8π (choix de l'architecte) | rad | utilisateur | immédiat | — |
| `editor.navigation.look_turn_per_point` | décimal | 0,005 (le web, `LOOK_SENSITIVITY` ; `theme.rs` `LOOK_TURN_PER_POINT`) | 0,0001 à 0,1 (choix de l'architecte) | rad par point | utilisateur | immédiat | — |
| `editor.navigation.walk_seconds_per_point` | décimal | 0,01 : cent points glissés marchent une seconde de vol (le web, `WALK_SECONDS_PER_PIXEL` ; `theme.rs`) | 0,001 à 1 (choix de l'architecte) | s par point | utilisateur | immédiat | — |
| `editor.navigation.dolly_points_per_step` | décimal | 60 (le web, `DRAG_PIXELS` ; `theme.rs` `DOLLY_POINTS_PER_STEP`) | 1 à 1 000 (choix de l'architecte) | point | utilisateur | immédiat | — |
| `editor.navigation.fly_step_most_ms` | entier | 100 : une image en retard ne jette pas la caméra au loin (le web, `engine/navigation.ts`, le pas borné à 0,1 s ; `theme.rs` `FLY_STEP_MOST`) | 1 à 1 000 (choix de l'architecte) | ms | utilisateur | immédiat | — |
| `editor.navigation.profile` | choix : `studio`, `walk_and_fly` (son nom affiché : « Marche et vol »), `select_and_fly`, `middle_orbit`, `always_fly`, `custom` | `studio` (le web, `shared/domain/navigationPreset.ts`) : les gestes de la souris, le vol et les touches (`014`, « Profils de navigation ») | — | — | utilisateur | immédiat | — |
| `editor.navigation.custom_orbit` | choix : `left_alt`, `left`, `middle` | `left_alt` : ce qui tourne autour, dans le profil `custom` seul (le web, `shared/domain/navigationPreset.ts`) | — | — | utilisateur | immédiat | — |
| `editor.navigation.custom_pan` | choix : `middle`, `middle_shift`, `left_alt_shift` | `middle` : ce qui fait glisser la vue, dans `custom` (le web, même source) | — | — | utilisateur | immédiat | — |
| `editor.navigation.custom_dolly` | choix : `right_alt`, `middle_control` | `right_alt` : ce qui approche, dans `custom` (le web, même source) | — | — | utilisateur | immédiat | — |
| `editor.navigation.custom_left_drag` | choix : `walk`, `select` | `walk` : ce que fait le bouton gauche seul, dans `custom` (le web, même source) | — | — | utilisateur | immédiat | — |
| `editor.navigation.custom_fly` | choix : `any_button`, `right_button`, `always` | `any_button` : quand les touches volent, dans `custom` (le web, même source) | — | — | utilisateur | immédiat | — |
| `editor.navigation.fly_speed_per_notch` | décimal | 1,15 : un cran de molette pendant un vol au bouton droit (le web, `engine/navigation.ts`) | 1 à 2 (choix de l'architecte) | fois | utilisateur | immédiat | — |
| `editor.navigation.wheel_to_pointer` | booléen | vrai : la molette approche vers le pointeur (le web, `engine/navigation.ts`) | — | — | utilisateur | immédiat | — |
| `editor.navigation.orbit_selection` | booléen | vrai : l'orbite tourne autour de la sélection, si la vue la montre (le web, `stores/bindings.ts`) | — | — | utilisateur | immédiat | — |
| `editor.navigation.orbit_pointer` | booléen | faux : l'orbite tourne autour de ce qui est sous le pointeur (le web, `stores/bindings.ts`) | — | — | utilisateur | immédiat | — |
| `editor.navigation.rectangle_whole` | booléen | faux : le rectangle choisit ce qu'il touche ; vrai : ce qu'il tient en entier | — | — | utilisateur | immédiat | — |
| `editor.chosen_most` | entier | 4 096 (à mesurer) : les entités d'une sélection, au plus | 1 à 1 000 000 | objet | utilisateur | immédiat | — |
| `editor.camera.travel_most_m` | décimal | 1 000 000 : plus loin que tout monde de l'aperçu n'est large (choix de l'aperçu, `theme.rs` `CAMERA_TRAVEL_MOST`) ; la borne de chaque argument de distance des commandes de caméra ; le schéma des arguments porte la borne haute du réglage (10⁹), et une distance au-delà de sa valeur courante est refusée à l'application (`editor.too_far`, la plage dite) ; un geste de la souris n'est jamais refusé : plus long, il se joue en plusieurs pas égaux, un par mouvement du pointeur au plus | 1 à 10⁹ | m | utilisateur | immédiat | — |
| `editor.chart.column_most` | décimal | 8 192 (décision intégrée 16 : deux fois l'écran le plus large lu, 4 096 points) ; lu jamais sous `editor.chart.column_least` | 0 à 65 536 | point | utilisateur | immédiat | — |
| `editor.recent_projects_most` | entier | 16 (décision intégrée 16 : plus que les cartes du choix du projet n'en montrent) ; au-delà, le plus ancien est oublié | 1 à 256 | projet | utilisateur | immédiat | — |
| `editor.collections_most` | entier | 256 (décision intégrée 16 : bien plus qu'une colonne de dossiers n'en montre) ; au-delà, `editor.collection.create` refuse (`editor.full`) | 1 à 4 096 | collection | utilisateur | immédiat | — |
| `editor.scroll_unknown_most` | décimal | 10 000 (décision intégrée 16 : bien au-delà du plus long panneau de lignes) : le plus bas qu'une place défile tant que sa fin n'est pas connue | 16 à 1 000 000 | ligne de la molette | utilisateur | immédiat | — |
| `editor.engine_host.close_boundaries` | entier (`u32`) | 64 (raisonnement, écrit au réglage : une rafale qui remplit la file de la piste principale se joue en quelques frontières ; soixante-quatre laissent de la marge à une machine lente et gardent la fermeture sous la seconde à la cadence supposée) | 1 à 1 024 | `count(boundaries)` | globale ; sources utilisateur et séance | lu une fois, à la fermeture | — |
| `controls.text.han_fallbacks` | liste de textes | les familles de repli pour les idéogrammes que le système donne (une qu'il n'a pas est passée) | celles de `crates/t3dd_controls/src/settings.rs` | — | utilisateur | immédiat | — |
| `controls.text.shipped_fonts` | choix : `after_system`, `before_system`, `off` | quand les polices livrées dessinent : après celles du système, avant elles, jamais | `after_system` | — | utilisateur | immédiat | — |
| `controls.text.japanese_fallbacks` | liste de textes | les familles demandées d'abord pour les idéogrammes d'un texte en japonais | celles de `crates/t3dd_controls/src/text.rs` | — | utilisateur | immédiat | — |
| `controls.text.korean_fallbacks` | liste de textes | les mêmes pour un texte en coréen | celles de `crates/t3dd_controls/src/text.rs` | — | utilisateur | immédiat | — |
| `controls.text.mono_fallbacks` | liste de textes | les familles de repli de la police à chasse fixe | celles de `crates/t3dd_controls/src/settings.rs` | — | utilisateur | immédiat | — |
| `controls.text.cache_*` (`cache_layouts`, `cache_direct`, `cache_hinters`, `cache_glyphs`, `cache_coverage_bytes`, `cache_growth`, `cache_regrets_share`, `cache_icons`, `cache_icon_bytes`) | entiers | les bornes que l'éditeur avait (`text.rs`, les constantes `CACHE_*`) | celles de `crates/t3dd_controls/src/settings.rs` | — | **poste** (voir ci-dessous) | immédiat | — |
| `controls.look.pane_least` | réel | 140, **par raisonnement** : aussi étroit que la plus petite colonne de l'éditeur (`editor.layout.column_least`), un volet n'est jamais plus étroit qu'un panneau | 1 à 4 096 | point | utilisateur | immédiat | — |
| `controls.look.pane_split` | réel | 0,5, **par raisonnement** : des parts égales, aucun volet d'une division neuve n'est favorisé | 0 à 1 | part | utilisateur | à la prochaine division faite (`reload(resource("split_in_panes"))` : une division garde ses parts) | — |
| `controls.look.curve_values` | entier | 2 048, **par raisonnement** : quelques milliers de places, autant que les colonnes d'un volet large, dans une mémoire de quelques dizaines de kibioctets ; au-delà, les places se réunissent deux à deux, si bien que toute la durée du volet tient dans cette mémoire quelle que soit la cadence des lectures (aucune cadence d'écran supposée, DEC-148) | 2 à 65 536 | place | utilisateur | à la prochaine courbe faite (`reload(resource("curve_of_a_count"))` : les places sont prises à sa création) | — |
| `controls.look.curve_line` | réel | 1, **par raisonnement** : l'épaisseur d'un filet de la charte (un pixel à un pixel par point) | 1 à 64 | point | utilisateur | immédiat | — |
| `controls.look.image_pixels_kept` | booléen | vrai, **par raisonnement** : un volet montre une image du moteur à juger, et les visionneuses d'images des outils graphiques montrent un pixel agrandi comme un carré | — | — | utilisateur | immédiat (l'image est remise à l'échelle) | — |
| `editor.present.late_busy_retries` | entier | 8, **par raisonnement, à mesurer** : la file n'est tenue que le temps de quelques appels qui n'attendent jamais, et quelques tours cédés laissent finir l'envoi de l'autre fenêtre, bien en deçà d'une période de l'écran ; aucune mesure ne le dit encore : les comptes de l'auto-essai (`busy.longest_run`, la plus longue suite de renvois pour une image) en donnent la matière, au banc des fenêtres de l'éditeur (pas 1) ; retiré au pas 9 (ci-dessus) | 0 à 1 000 | renvoi | poste | rechargement (les fils de présentation le prennent à leur démarrage) | — |
| `editor.present.busy_wait_most_us` | entier | 2 000, **par raisonnement, à mesurer** : le fil qui rend le jeton réveille celui qui attend, et la borne ne sert qu'à un réveil qui ne vient pas : elle borne ce que coûte ce réveil perdu, sans rien supposer de la cadence de l'écran (l'échéance de l'image la coupe quand elle vient avant) ; les comptes de l'auto-essai (`busy.retries`, `busy.longest_run`) en donnent la matière, au banc des fenêtres de l'éditeur (pas 1) ; retiré au pas 9 avec `late_busy_retries`, sauf si la mesure le garde (la demande en est alors faite à `011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md`, §13.5) | 50 à 100 000 | µs | poste | rechargement (l'appareil de l'éditeur le prend à son ouverture ; la borne reste une valeur simple de `TokenWait`, sans atomique : un atomique sans personne pour l'écrire serait du code mort, et il viendra avec l'application d'un réglage en jeu) | — |
| `editor.present.changed_rects_most` | entier | 16, **par raisonnement, sur une pratique connue** : un compositeur borne de même les rectangles de son anneau de dommages (wlroots, `WLR_DAMAGE_RING_MAX_RECTS` = 20) ; 16 tient les parties qu'une image d'interface change (un panneau, les deux bandes du compteur, la vue, les poignées), une copie chacune ; à fixer par `bench/editeur-interface-locale` | 1 à 64 | rectangle | poste | rechargement (chaque fenêtre le lit à la création de son présentateur) | — |
| `editor.number_step` | décimal | 0,01 : le pas d'un nombre dont le réglage ne dit rien (demande 370, comme les vingt lignes suivantes) | 0,0001 à 10 | — | utilisateur | à l'ouverture de la fenêtre des réglages | — |
| `editor.number_decimals` | entier | 3 | 0 à 9 | décimales | utilisateur | à l'ouverture de la fenêtre des réglages | — |
| `editor.slider_steps` | entier | 100 : la finesse d'un curseur | 10 à 10 000 | pas | utilisateur | à l'ouverture de la fenêtre des réglages | — |
| `editor.ask_args_shown` | entier | 600 : une demande d'un programme tient dans l'alerte | 200 à 4 096 | caractères | utilisateur | à la demande suivante | — |
| `editor.ask_text_ends_shown` | entier | 40 de chaque côté d'un texte long | 16 à 400 | caractères | utilisateur | à la demande suivante | — |
| `editor.ask_names_shown` | entier | 12 | 4 à 100 | noms | utilisateur | à la demande suivante | — |
| `editor.present.link_latency_images` | entier | 2 | 1 à 2 | images | poste | à la fenêtre suivante | — |
| `editor.present.rest_updates` | entier | 2 | 1 à 240 | rafraîchissements | poste | immédiat | — |
| `editor.measure.journal_images` | entier | 72 000 : dix minutes à 120 images par seconde | 600 à 1 000 000 | images | poste | rechargement | — |
| `editor.measure.journal_lines` | entier | 1 024 | 64 à 65 536 | lignes | poste | immédiat | — |
| `editor.measure.journal_rest_ms` | entier | 1 | 1 à 100 | ms | poste | immédiat | — |
| `editor.engine_host.step_look_ms` | entier | 4 | 1 à 100 | ms | poste | immédiat | — |
| `editor.scene_file.copies_kept` | entier | 10 (demande 370 ; 0 : aucune copie, comme avant) ; elles vont dans `.t3dd/backup`, à côté de la scène | 0 à 100 | copies | utilisateur | à l'enregistrement suivant | — |
| `editor.chart.handle_reach` | décimal | 1,2 (le web) | 0,5 à 4 | demi-diagonales de l'objet | utilisateur | immédiat | — |
| `editor.chart.handle_shaft_radius` | décimal | 0,022 (le web) | 0,005 à 0,1 | longueurs de poignée | utilisateur | immédiat | — |
| `editor.chart.file_tiles_most` | entier | 64 | 16 à 4 096 | fichiers | utilisateur | immédiat | — |
| `editor.chart.mode_share_quality`, `_balanced`, `_performance`, `_ultra` | entiers | 67, 59, 50, 33 (le web : 1/1,5, 1/1,7, 1/2, 1/3) ; le panneau de la qualité les dit ; le moteur ne dessine encore dans aucun de ces modes | 10 à 200 | % | utilisateur | immédiat | — |
| `controls.look.chart_headroom` | décimal | 0,12 | 0 à 0,5 | part de la hauteur | utilisateur | immédiat | — |
| `controls.look.chart_rate_over_limit` | décimal | 2 | 1 à 10 | limites | utilisateur | immédiat | — |
| `controls.look.chart_graduations_least` | entier | 2 | 1 à 3 | valeurs | utilisateur | immédiat | — |
| `controls.look.measure_curve` | entier | 2 | 1 à 8 | hauteurs de contrôle | utilisateur | immédiat | — |
| `controls.look.*` (couleurs, rayons, tailles, espacements, délais des composants) | selon | les valeurs de `theme.rs`, relevées de la charte du web à la valeur près | celles de la charte | selon | utilisateur | immédiat | — ; deviennent les jetons `ui.theme.*`, `ui.metric.*` au passage à `t3dd_ui` (un nom, jamais deux) |

Constantes gardées en dur, et pourquoi :

| Constante | Valeur | Raison |
|-----------|--------|--------|
| la version du fichier de la disposition | 2 | une identité de format, pas un comportement |
| un tour, la borne d'un angle par appel (`editor.camera.move_head`) | 2π | une constante mathématique |
| le poids d'une direction (`editor.camera.step`) | -1 à 1 | un invariant de la somme des directions |
| le nom du programme | « Trillion3D Editor » | une identité (le mainteneur la change par le code et le paquet) |
| les formes des icônes (carré de 24 unités) | — | des données de dessin, pas un comportement ; le jeu d'icônes devient une donnée au passage à `t3dd_ui` |

### Dans l'éditeur

L'éditeur est ce design : chaque panneau du §3.4 est la forme ; chaque action, une commande du tableau
ci-dessus.

| Ce que le système montre | Forme | Crate où ce code vit | Lot qui le livre | Commandes appelées |
|--------------------------|-------|----------------------|------------------|--------------------|
| palette, arbre de la scène, propriétés, fichiers, journal, historique | panneaux | `t3dd_editor` | entrée (E2) | `editor.selection.*`, `editor.entity.*`, `editor.panel.*`… |
| la vue 3D, ses barres, ses poignées | vue de la scène, outils de la vue | `t3dd_editor` | entrée (E2) ; rendu du moteur au pas 10 | `editor.camera.*`, `editor.tool.set`, `editor.position.set` |
| la fenêtre Réglages | fenêtre du système ; son design : `001-editeur-reglages-sommaire-et-validation.md` (§3.7) | `t3dd_editor` | entrée (E2) ; appliquer aussitôt au lot `calibreur`, temps 0 ; ensuite les lots d'`docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/001-editeur-reglages-sommaire-et-validation.md`, dans la file du §14.2 | `setting.*` (dès L1 d'`docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/001-editeur-reglages-sommaire-et-validation.md` ; d'ici là `editor.setting.*`), `editor.settings.*` |
| le calibreur de mires | onglet de document, volets, sous-menu `Outils › Débogage` | `t3dd_editor` | lot `calibreur` (temps 0 à 4) | `editor.calibrator.*`, `test_scenes.*`, `setting.*` |
| le panneau de chaque système à venir | panneau, lignes d'inspecteur, outil de la vue | `t3dd_editor` (ou la crate du système, par un point d'accroche) | le lot de ce système ; le point d'accroche au pas 11 | celles du système |

