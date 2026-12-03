# Design — L'éditeur du moteur, d'après celui qui existe

| | |
|---|---|
| **Chantier** | P3b (l'éditeur entre dans `develop` dès sa validation, avant la porte de P2, par la décision du 2026-12-03 ; ce qui grandit ensuite suit P3b) |
| **Statut** | BROUILLON — **à valider par le mainteneur** |
| **Date** | 2026-12-03 |
| **Specs d'entrée** | `docs/specs/editeur.md` (toute, §1 à §18) ; `docs/specs/interface-en-jeu.md` (ce que l'éditeur en emploie) ; à connaître : `docs/specs/pilotage-et-automatisation.md` |
| **Études et références** | `docs/references/trillion3d-interface.md` (la charte : ses valeurs sont des défauts) ; `docs/references/etude-editeur.md` (verrouillée, DEC-150) ; `docs/references/etude-interface-jeu.md` ; les écarts voulus au web (`.claude/worktrees/comptes-rendus/interface/ecarts-voulus-au-web.md`, hors de git, **font foi**) ; les défauts vus par le mainteneur (`.claude/worktrees/comptes-rendus/relecture-editeur/defauts-vus-par-le-mainteneur.md`) |
| **Décisions qui l'encadrent** | la décision du 2026-12-03 (ci-dessous) ; DEC-040, DEC-063, DEC-081, DEC-101, DEC-236, DEC-258, DEC-260, DEC-264, DEC-265, DEC-266, DEC-272, DEC-275, DEC-276, DEC-277, DEC-279 à DEC-285 |
| **Crates concernées** | `t3dd_controls` (neuve, couche 4 : les composants), `t3dd_editor` (couche 5 : l'éditeur, bibliothèque et programme `t3dd-editor`) |
| **Designs dont celui-ci dépend** | validés : `core.md`, `ecs.md`, `commandes.md`, `reglages.md`, `scene.md`, `frame.md`, `gpu.md`, `presentation.md` ; en brouillon : `interface-de-jeu.md` (`t3dd_ui`), `mires.md` (amendement 1, le calibreur) |
| **Code d'où il part** | `examples/p2-apercu`, branche `apercu/relecture`, tête `2e8aca9a` (2026-12-03 vers 1 h 30) : 106 fichiers, 91 461 lignes, 622 essais |

**La décision du mainteneur** (questionnaire du 2026-12-03, ses mots) : « on le jete pas on a travailler
dessus et il est en review logiquement on a remplacé l'etat apercu par l'editeur directement et sont
design, fini le moteur et place les mires apres (au plus vite) du moins la base du moteur, on fera les
modules ensuite step by step », puis « Oui, mets le plan à jour », puis « vire les spec de l'apercu vu
qu'on a remplacé l'apercu directement par l'interface editor ». Ce design décrit donc **l'éditeur tel
qu'il est**, dit section par section ce qui suit la spec et ce qui ne la suit pas encore, et ordonne ce
qui reste en petits pas. Il ne réécrit pas l'éditeur.

## Résumé pour le mainteneur (une page)

**Ce qu'est l'éditeur.** Le programme que vous essayez depuis le 2026-11-30 : une vraie fenêtre de Mac,
l'apparence de l'éditeur web, les menus, les fenêtres, les alertes et les boîtes de fichiers du système,
une soixantaine de composants (champs, listes, arbres, menus, onglets…), une fenêtre Réglages qui lit les
vrais réglages du moteur, chaque action jouée par le registre de commandes du moteur, rien de dessiné au
repos. Sa vue 3D est dessinée par le processeur en attendant que le moteur sache dessiner.

**Ce que ce design tranche.**

1. **Où il vit.** Deux paquets de code : `t3dd_controls` (les composants, écrits une fois, que l'éditeur
   et ce que l'on fabrique avec le moteur emploient) et `t3dd_editor` (tout le reste, et le programme
   qu'on lance). Le code y est **déplacé tel qu'il a été relu** : rien n'est réécrit en entrant.
2. **Les composants ne se refont pas.** Les composants relus de l'éditeur **sont** les composants du
   moteur. Le système d'interface du moteur (`t3dd_ui`, encore en brouillon) leur apportera plus tard la
   mise en page automatique et le dessin par la carte graphique, **composant par composant, en place** :
   jamais une seconde écriture à côté (DEC-265), rien de jeté (DEC-276).
3. **L'entrée dans `develop`, dans l'ordre de la relecture.** La relecture complète est en sept parties ;
   les composants entrent dès que leurs parties sont relues, l'éditeur entier dès que toutes le sont.
4. **Ensuite, un pas à la fois, dans votre ordre** : la vitesse en plein écran d'abord (votre « règle en
   or »), puis la base du moteur branchée pas à pas (le terminal et l'IA, les réglages, l'annulation du
   moteur, la fenêtre et l'affichage du moteur), puis les mires dans l'éditeur (le calibreur), puis les
   modules un par un ; la vue 3D passe au rendu du moteur quand il existe.

**Ce que vous verrez change le moins possible** : le même éditeur, sous le nom « Trillion3D Editor », lancé
par `cargo run -p t3dd_editor`. Les commandes perdent le mot `preview` (elles deviennent `editor.*`).

**Ce qui vous revient** : la validation de ce design ; trois questions (§13.4) : les bulles d'aide (le
système, comme vous l'avez choisi, ou les nôtres), le nom du paquet des composants, et si l'éditeur doit
attendre la relecture de ses sept parties avant d'entrer dans `develop`.

## 1. Objectifs et non-objectifs

**Objectifs.**

- Décrire l'éditeur qui existe : ses fenêtres, sa disposition, ses composants, ses commandes, ses
  réglages, le rendu de son interface, sa vue 3D ; et le comparer à la spec, section par section (§3.13).
- Le faire entrer dans `develop` par lots relus, sans réécriture, dans l'ordre de sa relecture (§14.1).
- Trancher le rapport entre ses composants et `t3dd_ui` (§3.11) et le branchement de sa vue 3D sur le
  rendu du moteur, sans copie (§3.10).
- Ordonner ce qui reste, un pas à la fois, en tenant l'ordre du mainteneur (§14.2).
- Nommer ce que les autres designs demandent à l'éditeur : le lot du service des boutons de fenêtre
  (`presentation.md` 16.16 (c), accord du 2026-12-03), la reprise de la part éditeur du calibreur
  (`mires.md` amendement 1, temps 0 à 4), l'ouverture de ses commandes au terminal, à MCP et à UTCP
  (règle 09), et le lot de sa mire `editor-cadence` (`mires.md` §3.5, §3.11).

**Non-objectifs.** Le mode Jouer et son processus enfant (P8, `mode-play.md`) ; les éditeurs spécialisés
et le navigateur d'assets complet (P4, P8, `editeur-complet.md`) ; le système d'interface lui-même
(`interface-de-jeu.md`) ; le rendu de la vue 3D (`renderer.md`, P3) ; la fenêtre et l'affichage du moteur
(`presentation.md`, `gpu.md`, déjà validés). Les manipulateurs, la sélection par la carte graphique,
l'inspecteur tiré de la réflexion et le document de scène sont les pas de P3b (§14.2, pas 9 à 12), qui
seront écrits en détail par amendement de ce design quand le rendu existera.

**En quoi l'éditeur fait mieux qu'Unreal.**

| Ce que l'éditeur fait mieux | Par rapport à quel constat de spec | Mesure qui le montrera |
|------------------------------|-------------------------------------|------------------------|
| Au repos, **aucune image et aucun réveil** : ni parcours d'interface, ni dessin, ni tick de monde | EDT-F5 (le tick d'éditeur travaille sans rien à faire), Flux C | essai `at_rest_no_image_is_asked` (existe) ; banc `bench/editeur-au-repos` (C-5) : temps processeur et réveils sur 60 s, seuil 0 image et au plus 1 réveil par période du compteur |
| Une vue 3D qui bouge **ne repeint aucun panneau** : seule la vue et les deux bandes du compteur changent dans l'image | EDT-F3 (une vue temps réel fait repeindre toute l'interface) | essai `hovers_and_clicks_in_the_panels_never_show_a_rate` et la mesure de la part « interface » d'une image de vue (§12) ; banc `bench/editeur-vue-3d` |
| **Toute action est une commande** nommée, avec arguments et réponse, jouée par le registre du moteur ; l'interface n'est qu'un client | EDT-F12 (plus de 240 commandes d'interface sans nom ni argument), EDT-F13 | test de parité (C-8, T-PIL-3) à l'ouverture du lien (§14.2, pas 3) |
| Une alerte **n'arrête ni la boucle ni les images** : elle est une feuille du système qui répond plus tard | EDT-F24 (la modale arrête le moteur) | essai : images présentées pendant une alerte ouverte (`asks.rs`, §12) |
| La fenêtre de l'éditeur **tient la cadence de l'écran en plein écran** (4112×2658 pixels ici), vue 3D en mouvement | règle d'or du mainteneur (DEC-285) ; C-10 pour la part de l'éditeur | mire `editor-cadence` (`mires.md` §3.5) : aucun écart d'image au-delà de 1,5 période sur 10 s de caméra tirée |

**C-10 et C-11.** L'éditeur ne rend pas lui-même l'image du monde (le rendu du moteur la rendra) ; sa part
de C-10 est de **ne rien coûter à la vue** : une fois la vue sur le rendu du moteur, la même scène rendue
seule puis dans l'éditeur ne diffère que dans le bruit de mesure (DEC-039, banc `bench/editeur-vue-3d`).
Sa part de C-11 : la vue montre l'image du rendu **à la définition de l'écran**, sans réduction propre à
l'éditeur, et l'interface est composée à la définition de l'écran, sans flou ; la grille du sol est lissée
et sans moiré (DEC-284), mieux que l'éditeur étudié et que l'éditeur web.

## 2. Exigences reprises des specs

Légende : **suivi** (le code le tient) · **en partie** · **pas encore** (le lot qui le livre).

| Exigence | Ce que fait l'éditeur aujourd'hui | État | Section ou lot |
|----------|-----------------------------------|:---:|----------------|
| EX-1 Jouer dans un processus séparé | rien ne se joue encore | pas encore | P8, `mode-play.md` ; le calibreur lance déjà ses mires dans un programme à part (§3.12) |
| EX-2 repos sans dépense | aucune image ni réveil au repos | suivi | §3.9, §5 |
| EX-3 vues à la demande, temps réel avec raison | la vue ne se redessine que si ce qu'elle montre change ; une demande continue a sa raison (`live_reason`) | suivi | §3.10 |
| EX-4 tout changement annonce avant et après, et son inverse | chaque édition passe par une commande ; l'inverse est gardé par l'historique propre de l'éditeur | en partie | pas 6 (transactions du moteur) |
| EX-5 toute action est une commande | registre `t3dd_command`, module `preview` | suivi | §3.6 ; pas 2 (les noms) |
| EX-6 l'état se lit par commande | la sélection, la disposition, les panneaux se lisent dans la session ; pas de commande de lecture | pas encore | pas 3 |
| EX-7 sans fenêtre | l'éditeur ouvre toujours sa fenêtre | pas encore | pas 4 |
| EX-8 annuler couvre les commandes, lots, essai à blanc | annuler et rétablir sont des commandes ; pas de lot ; essai à blanc par le registre | en partie | pas 6 |
| EX-9 propriétés à leur type, sans texte | les champs rendent des valeurs typées (nombre, vecteur, couleur), aucune conversion par texte | suivi | §3.5 |
| EX-10 historique par document, budget strict | une pile de 64 pas (`--history`) pour le seul monde ouvert | en partie | pas 6 |
| EX-11, EX-12 rechargement et réimport | sans objet : aucun asset | pas encore | P4 |
| EX-13 sélection sans bloquer | le clic se résout sur le processeur, sans lecture de la carte | suivi | §3.10 ; P3b la refait par la carte, sans attente (T-EDI-7) |
| EX-14 aucune boîte de son propre chef | les alertes viennent seulement d'une demande de la personne (`asks.rs`) | suivi | §3.3 |
| EX-15, EX-16 en-tête et boutons du système | barre de titre du système, ses trois boutons placés sur la ligne de notre en-tête par le pont (F35) | suivi sous macOS | §3.3 ; pas 8 (service `system_ui`) |
| EX-17 menus du système | barre de menus du système (`muda`), une seule table | suivi | §3.3 |
| EX-18, EX-19 ce qui s'ouvre par-dessus | toujours une fenêtre du système sans cadre, faite une fois et gardée ; fermée par Échap, clic ailleurs, perte d'activation | suivi | §3.3 |
| EX-20 alertes, fichiers, notifications du système | alertes et boîtes de fichiers du système (`rfd`) ; pas encore de notification | en partie | pas 5 (notifications) |
| EX-21 une modale n'arrête rien | les alertes répondent plus tard, les images continuent | suivi | §3.3 |
| EX-22 position, taille, écran retenus | la disposition des panneaux est retenue ; pas la place des fenêtres ni leur écran | en partie | pas 5 |
| EX-23 l'échelle suit l'écran | une densité par écran, fenêtres détachées comprises (`densities.rs`) | suivi | §3.8 |
| EX-24 rien en dur | valeurs en constantes nommées et en arguments | pas encore | pas 5 (réglages) |
| EX-25 fenêtres par commande | ouvrir, fermer, placer (`preview.window.set`, `preview.panel.*`) ; pas de liste | en partie | pas 3 |
| EX-26 Wayland | sans objet ici (macOS seul aujourd'hui) | pas encore | pas 8 (Linux) |
| EX-27 point et virgule décimaux | le signe des formats régionaux du système, et le point toujours | suivi | `widgets/number.rs` |
| EX-28 expressions et affectations | `2*3`, `+=5` ; lettres et espaces refusés à la frappe, donc pas de racine | en partie | pas 5 (la racine tapée) |
| EX-29 quitter valide, Échap abandonne partout | suivi dans tous les champs | suivi | `widgets/edit.rs` |
| EX-30 grille de vignettes au clavier | grille de tuiles des modèles et du navigateur | suivi | `widgets/tile.rs` |
| EX-31 liste déroulante | se ferme au clic sur son bouton sans changer la valeur ; molette sans effet fermée | suivi | `widgets/select.rs` |
| EX-32 capture d'un raccourci | toute touche, Échap compris ; conflit signalé avec remplacement accordé | suivi | `widgets/capture.rs` |
| EX-33 sélecteur de couleur | fenêtre du système non modale, valeur en direct, un pas d'annulation | suivi | `picker.rs` |
| EX-34 onglets trop nombreux | règle écrite dans le composant des onglets | suivi | `widgets/tabs.rs` |
| EX-35 à EX-37 document principal, onglets, documents d'un autre genre | onglets de documents, accueil sans document (DEC-283) ; aucun document réel | en partie | P3b (document de scène), P4 |
| EX-38, EX-39 alertes et focus | l'alerte du système (Entrée ne valide jamais ce qui perd du travail) ; le focus revient | suivi | `asks.rs` |
| EX-40 région de l'éditeur | la région du système lue au lancement ; pas encore un réglage | en partie | pas 5 |
| EX-41 remplacement d'un raccourci | par emplacement | suivi | `widgets/capture.rs` |

**Les questions de la spec.** Q-1, Q-13 : le jeu enfant et son protocole sont à `mode-play.md` (P8) ; le
calibreur en donne le premier usage (un programme à part piloté par le lien, `mires.md` A1.2 D). Q-2 à
Q-5, Q-10 : à `commandes.md` (§3.8, la classe d'effet et l'inverse déclarés par commande, l'historique
par document) ; l'éditeur y passe au pas 6 ; la sélection et la disposition sont des données d'éditeur,
jamais de document, et ne s'annulent pas. Q-6, Q-7 : aujourd'hui une couche repeinte entière quand un
panneau change, la vue à part (§3.9) ; au pas 1, par panneau ; avec `t3dd_ui`, par élément (§3.11). Q-8 :
§3.10. Q-9 : sur le processeur aujourd'hui ; par la carte, lu sans attente, en P3b (T-EDI-7). Q-11 : une
seule table (`shell::MENUS`) nourrit les menus du système, les raccourcis et la bulle ; elle devient une
donnée de commandes au pas 2. Q-12 : la disposition dans un fichier de l'utilisateur aujourd'hui ;
réglages de portée `user` au pas 5 (T-EDI-6). Q-14, Q-15 : P4, P8. Q-16, Q-17 : `presentation.md` 15 et
16 (le pont place les boutons ; les menus du système partout). Q-18 : une fenêtre par sorte de surface,
faite une fois et gardée (§3.3). Q-19 : sans objet dans l'éditeur (pas de plein écran exclusif) ; à
`interface-de-jeu.md` pour un jeu. Q-20 : §3.3. Q-21, Q-22, Q-25 : pas 5 et 8 (place des fenêtres par
identité d'écran, `presentation.md`). Q-23 : pas 5. Q-24 : pas de glisser vers l'extérieur avant P4. Q-26 :
refus à la frappe, sans message, la valeur d'avant revient (logique de la spec §18.1). Q-28 à Q-36 :
tranchées par la logique de l'éditeur étudié (DEC-277), dans les composants cités au tableau ci-dessus.

**Le brief de P3b** (« Surface de commande minimale », « Terminé quand ») : ce qui est là (les vues
s'ouvrent, la caméra se place, l'image se capture : `--snapshot`) et ce qui manque (scènes, entités,
propriétés par réflexion, transactions, session rejouable) est réparti dans les pas du §14.2.

## 3. Architecture

### 3.1 Ce qui existe, en chiffres (tête `2e8aca9a`)

| Partie | Fichiers | Lignes | Rôle |
|--------|----------|-------:|------|
| Composants | `widgets.rs`, `widgets/*` (hors essais) | 20 549 | la soixantaine de composants, leur dessin sur le processeur (`paint`), leurs aides communes |
| Essais des composants | `widgets/*tests*.rs`, `test_kit.rs` | 10 702 | valeurs de la charte, comportements, dessin au pixel, absence d'allocation |
| Texte | `text.rs`, `text/*` | 3 144 | Parley, Fontique, HarfRust, Skrifa ; cache des lignes et des glyphes ; ligne directe des chiffres |
| Vue 3D et image | `space.rs`, `bands.rs`, `swarm.rs`, `view_tools.rs`, `canvas.rs`, `presenter.rs` | 8 104 | le dessinateur provisoire de la vue, ses bandes sur plusieurs cœurs, le monde ECS de la scène, la présentation par le pont vers Metal |
| En-tête et cadre | `shell.rs`, `readout.rs`, `system_buttons.rs`, `sysmenu.rs` | 5 241 | l'en-tête, le compteur, les boutons du système, la table des menus et la barre du système |
| Panneaux et fenêtres | `panels.rs`, `panel_menu.rs`, `panes.rs`, `editor_windows.rs`, `layout.rs`, `surfaces.rs`, `scene_menu.rs`, `documents.rs` | 11 450 | les panneaux, leur place, les fenêtres du système, les surfaces flottantes, les documents et l'accueil |
| Réglages | `config.rs`, `engine_settings.rs`, `sample_data.rs` | 5 191 | la fenêtre Réglages sur le registre du moteur ; les données d'exemple |
| Commandes | `command.rs`, `session.rs`, `history.rs` | 4 050 | les commandes `preview.*`, la session, l'historique |
| Boucle et outils | `app.rs`, `input.rs`, `asks.rs`, `args.rs`, `main.rs`, `events_log.rs`, `bundle.rs`, `snapshot.rs`, `selftest.rs` | 13 235 | la boucle `winit`, les alertes, la ligne de commande, le journal des événements, l'auto-essai |
| Apparence et reste | `labels.rs`, `icons.rs`, `theme.rs`, `ui.rs`, `font.rs`, `guard.rs`, `editor.rs`, `carry.rs`, `densities.rs`, `picker.rs` | 9 861 | les mots en quinze langues, les icônes tracées, les valeurs de la charte, la garde des composants |

Crates du moteur employées (14) : `t3dd_ecs`, `t3dd_reflect`, `t3dd_base`, `t3dd_alloc`, `t3dd_math`,
`t3dd_command`, `t3dd_settings`, `t3dd_metal_bridge`, et, pour inscrire leurs ensembles de réglages
seulement, `t3dd_tasks`, `t3dd_frame`, `t3dd_engine`, `t3dd_project`, `t3dd_scene`. Il ne tourne que
sous macOS (le pont vers Metal ; §3.16).

### 3.2 Où il vit une fois fusionné

| Crate | Couche | Contenu (déplacé tel quel) | Dépend de |
|-------|:---:|-----------------------------|-----------|
| `t3dd_controls` | 4 | les composants (`widgets/`), leur dessin sur le processeur (`paint`), l'image composée (`canvas`), le texte (`text/`), les icônes (`icons`), les valeurs de la charte (`theme`, la part que lisent les composants : `Look`), la garde « une seule écriture » ; leurs essais | `t3dd_math`, `t3dd_alloc`, `parley`, `skrifa`, `ab_glyph_rasterizer` ; aucune crate de l'éditeur |
| `t3dd_editor` | 5 | tout le reste : panneaux, disposition, fenêtres, en-tête, menus, réglages, commandes, session, vue 3D provisoire, boucle, mots, journal, auto-essai ; le programme `t3dd-editor` (`src/main.rs`) ; le projet d'exemple (`sample-project/`) | `t3dd_controls` et les crates du moteur du §3.1 ; `winit`, `raw-window-handle`, `muda`, `rfd`, `objc2-foundation` |

**Pourquoi deux crates et pas une, ni sept.** Les composants n'emploient rien de l'éditeur (lu : leurs
seuls renvois hors d'eux sont `canvas`, `text`, `icons`, `theme`, et `labels`, `sample_data` dans leurs
seuls essais) : ils se séparent sans rien couper, et ce que l'on fabrique avec le moteur pourra les
prendre sans l'éditeur (question 5 de `interface-de-jeu.md`, DEC-276). Le reste de l'éditeur est très lié
(une session lue par tous les panneaux) : le couper davantage maintenant ferait réécrire, contre la
décision. Une découpe plus fine (la vue provisoire à part, les mots à part) se fera quand un pas la rend
utile, mesure de C-1 à l'appui (§12).

**Aucun générique dans une API publique entre crates (D14).** Deux formes de l'API des composants en ont
aujourd'hui : `Shelves` (le panneau à catégories) prend `C: Catalog` et le menu prend `[MenuEntry; N]`.
Le lot d'entrée les passe en `&dyn Catalog` et en tranche (`&[MenuEntry]`) : c'est le seul changement de
code de l'entrée qui ne soit pas un déplacement (§14.1).

**Le nom du programme** reste `Trillion3D Editor` (`labels::PROGRAM_NAME`, une seule écriture). La crate
`t3dd_editor` est un module de l'éditeur seulement : jamais dans un jeu livré (T-EDI-2, §3.14).

### 3.3 Les fenêtres, telles qu'elles sont (spec §17, DEC-275)

| Fenêtre | Ce qu'elle est | Spec |
|---------|----------------|------|
| La fenêtre principale | une fenêtre du système à barre de titre transparente, contenu sous la barre, titre caché ; nos rails et panneaux ; s'ouvre agrandie à l'écran ; plein écran du système (bouton vert), sans bouton à nous (écart voulu 1) | §17.1 |
| Les trois boutons du système | posés par le pont (`place_system_buttons`, F35, `presentation.md` 15) sur la ligne de notre en-tête, la marge gauche égale à celle du haut ; en plein écran, la tête tenue entière (F36, `presentation.md` 16) | EX-15, EX-16 |
| Les menus | la barre de menus du système (`muda`), construite d'une seule table (`shell::MENUS`) ; chaque ligne joue une commande ; une ligne inerte se grise et dit pourquoi | EX-17, DEC-272 |
| Réglages, Modules, Nouveau document, Licences, À propos, sélecteur de couleur | chacune une fenêtre du système à elle (`Pane::open`), barre du système de la couleur du corps, centrée sur la principale, une seule à la fois de chaque sorte, ramenée devant si redemandée | §17.2, INV-11 |
| Un panneau détaché | « Détacher dans une fenêtre » : le panneau part dans une fenêtre du système, « Rattacher » le ramène | §17.2 |
| Menus du clic droit, listes, sous-menus, propositions | une fenêtre du système sans cadre, à fond transparent (couche non opaque, DEC-280), coins arrondis et ombre de la charte ; une par sorte, faite une fois et gardée, déplacée et redimensionnée à chaque ouverture (contre EDT-F21) ; placée dans l'écran de l'ancre, bascule de côté | EX-18, EX-19, Q-18 |
| Bulles d'aide | les nôtres, dans une fenêtre du système sans cadre que le pointeur traverse, après un repos de 0,5 s | **écart à DEC-276 (2)** : question 1 (§13.4) |
| Alertes, ouvrir un dossier | l'alerte du système, en feuille attachée à la fenêtre ; la boîte du système ; aucune n'attend : la boucle lit la réponse à son tour suivant ; Entrée n'approuve jamais ce qui perd du travail | EX-20, EX-21, EX-38 |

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
`Sash`, `RailDrag`, `Tooltip`, `WindowHead`, `AppMark`, `AboutCard`, `EmptyState`, `StatusFlyout`,
`AxisMark`, `ModuleLine`, et les pièces dessinées seulement (`Words`, `Glyph`, `Rule`, `Ground`, légendes,
titres de page). Le tableau de `widgets.rs` dit, pour chacun, comment il se place : il fait foi.

**La garde.** L'essai `no_file_outside_the_components_draws_anything_itself` (`guard.rs`) lit chaque
source hors des composants et refuse tout appel de dessin (remplir, mêler des pixels, écrire un glyphe) :
un panneau ne dessine jamais un champ à la main ; un composant qui manque se demande (écart voulu 6).

**Deux doublons qui restent, à fondre** (DEC-265) : `ui.rs` garde des pièces que des composants doublent
(tête de section, interrupteur, recherche, notés par `interface-de-jeu.md` §3.16) et un second `Rect`.
Ils se fondent dans les composants au pas 5 (§14.2), sans changer ce qui se voit.

### 3.6 Les commandes et la session (`command.rs`, `session.rs`, `history.rs`)

Chaque action de la fenêtre est une commande déclarée une fois dans le registre du moteur
(`t3dd_command`), module `preview` (quarante-cinq commandes environ, la liste au §9). Une touche, un
bouton, une ligne de menu ou un geste l'appelle par son nom (`Host::call`) ; elle s'applique à la frontière
de l'image suivante sur la session (`Host::boundary`), que le registre lit comme le monde de sa piste ; sa
réponse va au Journal de sortie. Un geste continu (tirer un axe, une couleur) envoie ses états puis un pas.
**L'historique** est encore celui de l'éditeur : une pile de 64 pas qui garde les valeurs de chaque
édition et que les commandes `edit.undo` et `edit.redo` rejouent ; il passera aux transactions de
`commandes.md` §3.8 (pas 6). **Ce qui n'est pas encore ouvert** : le terminal, MCP et UTCP (pas 3).

### 3.7 Les réglages (`config.rs`, `engine_settings.rs`, `sample_data.rs`)

La fenêtre Réglages lit **le vrai registre** `t3dd_settings`, avec les ensembles que déclarent les crates
du moteur, inscrits comme le moteur les inscrit à son départ (registre, ordonnanceur, moteur, monde,
conducteur, projet, scène). Pages à gauche (recherche et liste à deux niveaux), page à droite (titre, à
quoi elle sert, lignes tirées du schéma), bouton de fin de ligne qui rend le défaut. Elle écrit par
`preview.setting.set` et `preview.setting.clear`, dans la source de la séance, en un lot du registre. Les
lignes dont le moteur ne déclare pas encore le réglage (langue, apparence, qualité, son…) lisent les
données d'exemple de `sample_data.rs`, en un seul endroit (DEC-266). **Aujourd'hui elle attend Appliquer ou
OK** ; `mires.md` A1.2 F la fait appliquer chaque valeur aussitôt, comme l'éditeur étudié (lot du
calibreur, temps 0, §3.12) : ce design le reprend sans le réécrire.

### 3.8 Le texte, les mots, les langues (`text/`, `labels.rs`, `densities.rs`)

La pile décidée (DEC-192) : Fontique trouve les polices du système et leur repli par écriture, Parley met
en lignes, HarfRust donne les formes, Skrifa les contours, calés sur la grille de pixels et tracés une
fois par couverture. Chaque ligne mise en forme est gardée (clé : son style et ses octets, comparés
entiers, sans allocation) ; les chiffres qui changent à chaque image passent par une ligne directe sans
nouvelle mise en lignes. Tous les mots sont dans une seule table en quinze langues (`labels.rs`), la langue
par `--language` ou celle du système. Une densité par écran : une fenêtre détachée sur un écran d'une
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
dessinée en bandes sur plusieurs cœurs (`bands.rs`) et le sol coûte 4,8 à 5,0 ms sur un fil à 4112×2658
(essai `floor_of_a_full_screen`, meilleur de 100, machine à une charge de 43). **Le défaut reste ouvert**
(`mires.md` §3.11) ; deux causes sont connues et non corrigées : toute l'image (environ 44 Mo en plein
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

**Demain, sans copie** (Q-8, T-GPU-4, DEC-039). Quand le rendu du moteur sait dessiner une vue (P3), la
vue de l'éditeur devient **une cible du rendu** à la taille du trou, sur l'appareil unique, et la
composition se fait **sur la carte** :

1. le rendu dessine la vue dans son image, à la définition que règle la vue ;
2. l'interface (dessinée par le processeur tant que `t3dd_ui` ne dessine pas par la carte, DEC-276 (1))
   n'envoie à la carte que **les rectangles qui ont changé** (pas 1) dans son image gardée ;
3. la passe de présentation (`GpuSurface::present(output, image, compose, target)`, `gpu.md` §4 ;
   `presentation.md` §3.13) pose l'image de la vue dans le trou et l'interface autour : **aucun pixel de
   la vue ne passe par le processeur** ;
4. les barres d'outils et le repère des axes, posés par-dessus la vue, sont des rectangles de l'interface.

Le trou de la vue, que la couche respecte déjà (`take_layer`), est la forme exacte de cette composition :
rien de l'interface ne change à ce branchement. Le dessinateur provisoire, la nuée et leurs essais **sont
retirés** dans le même lot (DEC-131), la grille passant au rendu du moteur avec ses règles (écart voulu 8).

### 3.11 Le rapport entre ses composants et `t3dd_ui` : tranché

**Décision.** Les composants relus de l'éditeur **sont** les composants du moteur. Ils vivent dans
`t3dd_controls`, seule écriture de chacun. `t3dd_ui` n'écrit aucun composant : il apporte les
**mécanismes** (monde d'interface retenu dans l'ECS, mise en page, aspects sales, routage des entrées et
focus, dessin par la carte, couche gardée, accessibilité). Quand `interface-de-jeu.md` est validé et ses
lots fusionnés, **chaque composant passe d'un contrat à l'autre en place**, famille par famille :

| Aujourd'hui (`t3dd_controls`) | Après le passage | Ce qui reste tel quel |
|-------------------------------|------------------|-----------------------|
| `draw(canvas, rect)` dessine des pixels | `paint(Painter)` écrit des enregistrements d'instance ; le dessin sur le processeur d'aujourd'hui (`paint`) **devient le dessinateur de référence** de `t3dd_ui` (essais, captures, hôte sans carte) | les formules de `paint`, une seule écriture pour deux exécutants |
| le rectangle donné à la main | `measure` et des règles de mise en page | les tailles de la charte, devenues des défauts de jetons |
| `event(event, rect)` → intention | le même, sur l'événement routé de `t3dd_ui` | les comportements et **leurs essais** |
| `Look::chart` | les jetons résolus de `t3dd_ui` | les valeurs |
| le texte (`text/`) | déplacé dans `t3dd_ui_text` (un déplacement, pas une copie) | la pile et ses caches |

Un composant qui a passé ne garde pas son ancienne forme (pas de doublon, DEC-265) ; un composant pas
encore passé est servi par `t3dd_ui` à travers une enveloppe écrite une fois (un élément « feuille de
l'ancien contrat » qui lui prête un rectangle et une image), retirée quand le dernier a passé.

**Pourquoi.** (1) **DEC-265** : refaire les composants dans `t3dd_ui` puis retirer ceux de l'éditeur, c'est
deux écritures de chaque champ pendant toute la transition ; le passage en place n'en a jamais deux.
(2) **DEC-276 (1)** : « la carte graphique prend la suite sans rien jeter ». (3) Ils sont **relus et
essayés** (622 essais), réglés au détail par le mainteneur et comparés à l'éditeur web et à l'éditeur
étudié (spec §18) : les refaire, c'est refaire ce travail et ses erreurs. (4) Le contrat de
`interface-de-jeu.md` §3.5 a été **écrit d'après ces composants** (« `event` rend une intention, `draw`
dessine, l'état vit dans le composant ») : le passage est mécanique. (5) Le mainteneur voit l'éditeur
maintenant, et il ne change pas d'aspect au passage.

**Ce que cela demande à `interface-de-jeu.md`** (à verser par amendement de ce design-là, §13.5) : que
son §3.16 lise « la crate des composants est `t3dd_controls`, ses composants passent en place » au lieu de
« dessin réécrit » ; que `t3dd_ui_text` soit faite par le déplacement de `text/` ; que l'enveloppe de
l'ancien contrat soit une feuille de `t3dd_ui` le temps du passage.

### 3.12 Les mires dans l'éditeur

**Le calibreur** est conçu par `mires.md`, **amendement 1** (brouillon, à valider par le mainteneur) : le
sous-menu `Outils › Débogage`, l'onglet Calibreur et ses volets, un programme du moteur par mire, piloté
par le lien, aucun programme qui survive à l'éditeur, la fenêtre Réglages qui applique aussitôt et que les
mires suivent en direct. Ce design **ne le réécrit pas** : il en reprend la part éditeur, les temps 0 à 4
(A1.12), sous le nom de lot `calibreur` (l'ancien `calibreur-apercu`), dans les fichiers de `t3dd_editor`
(`src/calibrator.rs`, `src/child.rs`, `src/config.rs`, `src/engine_settings.rs`, `src/shell.rs` pour la
ligne du menu) et ses commandes sous le préfixe `editor.calibrator.*` après le pas 2. Ses trois composants
demandés (volets, image reçue, courbe d'un compte) vont dans `t3dd_controls`. Le temps 5 (mires d'image
dans des volets) attend la surface partagée de T-EDI-1 et la vue sur le rendu (P3b).

**Sa mire propre**, `editor-cadence` (`mires.md` §3.5) : l'éditeur en plein écran, la vue 3D qui tourne,
les panneaux ouverts, sous charge. Son lot est `editeur-cadence` (§14.2, pas 1), **avec la vue
provisoire** : la mire juge la cadence de l'éditeur dès maintenant, sans attendre P3b, parce que le défaut
est ouvert aujourd'hui ; elle rejuge sur le rendu du moteur au pas 10. `bench/editeur-au-repos` et
`bench/editeur-vue-3d` jouent le monde d'`editor-cadence` (demande de `mires.md` §15).

### 3.13 Section par section face à la spec

| Spec | Suivi | Pas encore |
|------|-------|------------|
| §2 rôle, §4 flux A (éditer puis annuler) | éditer par commande, valeur typée, un pas par geste, annuler et rétablir | notifications avant et après de `commandes.md`, historique par document (pas 6) |
| §4 flux C (au repos) | aucune image, aucun réveil, aucun tick | — |
| §4 flux D (sélection) | clic résolu sur le processeur, sans attente | par la carte, en P3b |
| §6 modèle d'exécution | boucle sur le fil principal (exigé par macOS), vue sur plusieurs cœurs, aucun verrou, aucune attente de la carte | le conducteur d'images du moteur (`frame.md`) et la fenêtre du moteur (pas 8) |
| §7 mémoire | aucune allocation par image (essais du §12) | budget de l'historique (pas 6) |
| §11 défauts EDT-F1 à F17 | §7 | — |
| §16 actions pilotables | toutes par commande | ouvertes au-dehors au pas 3 |
| §17 application de bureau | menus, fenêtres, alertes, boîtes, surfaces, boutons du système, densités par écran | notifications du système, place des fenêtres par écran, Windows et Linux (pas 5, 8) |
| §17.11 outils de débogage, réglages appliqués aussitôt | — | lot `calibreur`, temps 0 |
| §18 pièces d'interface | les dix-sept comportements, dans les composants (tableau du §2) | la racine tapée (EX-28) |

### 3.14 Module au choix ou socle (DEC-101)

L'éditeur n'est **jamais dans un jeu livré** (T-EDI-2) : `t3dd_editor` est un outil, comme `t3dd_project`,
et le contrôle du graphe d'un jeu le refuse (`dev.crate_graph.check`, « no module of the editor only »).
`t3dd_controls` est un **module au choix** d'un projet (DEC-101, question 5 de `interface-de-jeu.md`),
éteint par défaut dans un jeu neuf tant que `t3dd_ui` ne le sert pas : non pris, il n'est pas dans le jeu ;
pris, il ne coûte rien tant qu'aucun composant n'est affiché (aucun fil, aucune mémoire réservée hors des
composants créés). L'essai le prouve au lot d'entrée (§12).

### 3.15 Très petite et très grosse machine (DEC-105, DEC-141, DEC-148)

La vue provisoire coupe ses rangées en autant de bandes que la règle le dit, données aux fils lus au
démarrage : sur un cœur, une bande par le fil de la boucle ; sur beaucoup de cœurs, plus de bandes, chaque
bande gardant ses tampons. La définition de l'image est celle de la fenêtre, lue du système ; la cadence,
celle de l'écran, lue (`screen_period_ms`), 60 images par seconde supposées seulement quand l'écran n'en
dit aucune. Une densité par écran. Sur un écran à haute cadence, le compteur et la vue suivent sa période.
Rien n'est supposé de la machine.

### 3.16 Table des chemins (DEC-142, DEC-148)

| Capacité demandée | Windows et Xbox (D3D12) | Linux et Android (Vulkan) | macOS, iOS et iPadOS (Metal) | PlayStation | Autres | Chemin de repli | État |
|-------------------|-------------------------|---------------------------|------------------------------|-------------|--------|-----------------|------|
| Fenêtre, boucle, entrées | `winit` (pas 8 : `t3dd_platform`) | `winit` (X11, Wayland) | `winit` | sans objet (pas d'éditeur sur console) | — | mode sans fenêtre (pas 4) | macOS mesuré ici ; ailleurs conçu sans être mesuré |
| Présenter l'image de l'éditeur | `t3dd_present` sur D3D12 (pas 9) | `t3dd_present` sur Vulkan (pas 9) | pont vers Metal aujourd'hui, `t3dd_present` au pas 9 | — | — | sans carte : mode sans fenêtre | macOS mesuré ici ; bloqué visible ailleurs jusqu'au pas 9 (l'éditeur le dit et propose le mode sans fenêtre) |
| N'envoyer que ce qui a changé | `Present1` et ses rectangles sales ; copie des seuls rectangles vers l'image gardée | `VK_KHR_incremental_present` ; même copie | copie des seuls rectangles dans l'image de sortie gardée (Metal n'a pas de présentation partielle) | — | — | image entière | conçu ; mesuré ici au pas 1 |
| Menus du système | barre native de la fenêtre (`muda`) | menu du bureau (`muda` sous GTK ; `presentation.md` question 13) | barre de menus du système | — | — | menus dessinés dans une fenêtre sans cadre | macOS mesuré ici |
| Alertes et boîtes de fichiers | `rfd` (boîtes communes) | portail du bureau (`rfd`) | feuilles et panneaux du système (`rfd`) | — | — | boîte à nous dans une fenêtre du système | macOS mesuré ici |
| Boutons du système sur notre en-tête | `presentation.md` 15 (zones répondues au système) | idem | pont (F35, F36) | — | — | barre de titre du système | macOS mesuré ici |
| Polices du système | Fontique (DirectWrite) | Fontique (Fontconfig) | Fontique (Core Text) | — | — | police livrée | macOS mesuré ici |

## 4. API publique

Esquisses. Le contrat des composants reste celui d'aujourd'hui ; seuls les points d'entrée entre crates
sont montrés.

```rust
// t3dd_controls — chaque composant suit cette forme ; aucun générique dans l'API publique.
pub struct Rect { pub x: i64, pub y: i64, pub w: i64, pub h: i64 } // devient le rectangle de t3dd_math au pas 5
pub struct Look { /* valeurs de la charte à une densité */ }
impl Look { pub fn chart(scale: f64) -> Look; }
pub enum Intent { None, Changed(f64), Committed(f64), Pressed, Toggled(bool), Chosen(usize), /* … */ }
pub struct Canvas { /* image BGRA composée sur le processeur */ }
pub struct Text { /* polices, caches des lignes et des glyphes, à une densité */ }

impl NumberField {
    pub fn new(value: f64) -> NumberField;
    pub fn event(&mut self, event: &Event, rect: Rect, spec: &NumberSpec, look: &Look, text: &Text) -> Intent;
    pub fn draw(&self, canvas: &mut Canvas, text: &Text, look: &Look, spec: &NumberSpec, rect: Rect);
}
pub trait Catalog { /* ce que le panneau à catégories lit */ }      // pris par &dyn Catalog
impl Shelves {
    pub fn event_listed(&mut self, event: &Event, rect: Rect, catalog: &dyn Catalog, look: &Look, text: &Text) -> ShelfIntent;
}
pub struct Surface { /* ce qui s'ouvre par-dessus le contenu : taille, ancre, sorte */ }

// t3dd_editor — le programme et le mode sans fenêtre (pas 4).
pub struct EditorOptions { /* tirées des réglages editor.* et de la ligne de commande */ }
pub fn run_windowed(options: EditorOptions) -> std::process::ExitCode;
pub fn run_headless(options: EditorOptions) -> std::process::ExitCode; // pas 4 : registre, session, lien, sans fenêtre
```

## 5. Modèle d'exécution

- **Le fil principal** porte la boucle `winit` (macOS l'exige), les entrées, la frontière des commandes,
  la couche, le compteur et l'appel au pont. Aucune attente de la carte : une région encore lue fait
  sauter l'image.
- **Les fils des bandes** dessinent la vue provisoire : lancés une fois avec la vue, réveillés à chaque
  image de vue, chacun avec ses tampons, rendus par canal ; aucun verrou ; le fil principal dessine la
  première bande.
- **Un fil fait un monde** (la nuée) hors des images ; la boucle le prend à son tour.
- **Le fil du journal des événements** (`--events-log`) écrit et vide chaque ligne : la boucle n'attend
  jamais le disque.
- **Ce qui ne tourne pas encore sur le moteur** : le conducteur d'images (`frame.md`), les tâches de
  l'ordonnanceur (`t3dd_tasks`) pour les bandes, la fenêtre et la présentation du moteur
  (`presentation.md`). Les bandes passent sur l'ordonnanceur au pas 8 ; la boucle, au conducteur et au fil
  de présentation de `presentation.md` §3.13 au pas 8 et 9 (c'est là qu'une image n'attend plus le système
  sur le fil de la fenêtre, l'écart du 2026-12-01 vers 9 h 30 dans `docs/plan/ETAT.md`).

## 6. Mémoire

- **Aucune allocation par image** dans le chemin d'une image déjà vue : texte, icônes, composants, vue,
  compteur, bandes ; prouvé par vingt-cinq essais (liste au §12).
- **Mémoire réservée une fois** : la couche et l'image composée (4 octets par pixel, retaillées au
  changement de taille), l'anneau d'envoi (quatre régions d'image), les tampons de chaque bande, les caches
  de texte (deux générations bornées), la mémoire de chaque champ.
- **Au repos** : rien ne bouge, rien n'est alloué, aucun réveil.
- **Ce qui coûte trop** : l'image entière copiée à chaque image (≈ 44 Mo en plein écran sur la machine de
  mesure) ; corrigé au pas 1 en n'envoyant que les rectangles changés.
- **L'historique** : 64 pas de valeurs, sans budget en octets ; le budget strict vient au pas 6.

## 7. Défauts évités

| # | S'applique ? | Réponse du design | Vérification |
|---|:---:|---|---|
| D1 | oui | aucune donnée de scène en `Rc` ou `Arc` : les entités sont des poignées de l'ECS ; l'historique garde des valeurs, pas des objets ; les composants gardent leur état par valeur | revue ; essais de l'historique (`history.rs`) ; le seul compte partagé (les marques de la vue lues par les bandes) est lâché avant de rendre la bande |
| D2 | oui | la vue sur plusieurs cœurs ; la boucle reste sur le fil principal parce que macOS l'exige ; les bandes passent sur l'ordonnanceur au pas 8 | essai d'égalité de la vue dessinée en bandes et entière |
| D3 | en partie | la vue provisoire est dessinée dans l'image ; le pipelining vient avec le conducteur et le rendu (pas 8 à 10) | mire `editor-cadence` |
| D4 | oui | aucune allocation par image (§6) | les essais d'allocation du §12 |
| D5 | oui | réglages lus par le registre et la réflexion à la compilation ; aucune édition par texte | essais des champs typés ; inspecteur par réflexion en P3b |
| D6 | sans objet | aucun pipeline de la carte aujourd'hui | au pas 9 et 10 : `shaders-et-pipelines.md` |
| D7 | oui | l'interface ne fait aucun appel de dessin par élément : une image entière par fenêtre, une copie | au passage à `t3dd_ui` : instances en peu de lots |
| D8 | sans objet | aucune ressource de la carte gérée ici hors du pont | au pas 9 : `render-graph.md` |
| D9 | sans objet | aucun script | — |
| D10 | oui | deux crates, la seconde seule recompilée quand un panneau change | C-1 mesuré au lot d'entrée (§12) |
| D11 | oui | les mires tournent dans leur propre programme (calibreur) ; le jeu, en P8 | `no_child_outlives_the_editor` (`mires.md` A1.12) |
| D12 | sans objet | — | — |
| D13 | oui | aucun chargement bloquant pendant une image : la disposition est lue avant la première image, le monde fait sur un fil | essai : `at_rest_no_image_is_asked` et le journal des images |
| D14 | oui | petites API sans générique (§3.2) ; composants à part | `dev.crate_graph.check` ; C-1 |
| D15 | oui | rien n'attend la carte ; une image non prise est représentée, jamais recomposée ; l'image de l'écran est la mesure | mire `editor-cadence` (pas 1) |
| D16 | oui | au repos rien ; une vue qui bouge ne repeint aucun panneau ; un survol ne redessine pas la vue | `at_rest_no_image_is_asked`, `a_click_on_the_interface_composes_an_image_with_no_rate_and_draws_no_view`, `bench/editeur-au-repos` |

**Défauts de la spec.**

| Défaut | Réponse | Vérification |
|--------|---------|--------------|
| EDT-F1, F2, F10 | le jeu en processus enfant (P8) ; les mires déjà ainsi | `mires.md` A1.12 |
| EDT-F3 | la vue ne réveille pas les panneaux (§3.9) | §12, part « interface » d'une image de vue |
| EDT-F4, F5 | aucun sondage, aucun tick au repos | `at_rest_no_image_is_asked` |
| EDT-F6 | valeurs typées, jamais du texte | essais des champs |
| EDT-F7, F8, F9 | pas 6 (transactions par différences de `commandes.md`) | essais de `commandes.md` §3.8 |
| EDT-F11 | pas d'attente de la carte au clic | essai de sélection |
| EDT-F12, F13 | toute action est une commande | parité (pas 3) |
| EDT-F14, F17 | aucune boîte de son propre chef | revue de `asks.rs` |
| EDT-F15, F16 | aucun monde courant global : la session est passée à chaque commande | revue |
| EDT-F18, F19 | boutons et barre du système ; une seule façon de déplacer (le système) | `presentation.md` 15, 16 |
| EDT-F20 | aucune attente dans le redimensionnement | journal des événements |
| EDT-F21 | une fenêtre par sorte de surface, gardée | `a_list_opened_again_allocates_nothing` et ses pareils |
| EDT-F22, F23 | alertes et boîtes du système ; notifications au pas 5 | — |
| EDT-F24 | l'alerte n'arrête rien | essai du §12 |
| EDT-F25 | disposition écrite à chaque changement ; place des fenêtres au pas 5 | — |
| EDT-F26, F27 | Linux et Wayland au pas 8 | — |
| EDT-F28 | toutes ces valeurs deviennent des réglages au pas 5 | C-9 |
| EDT-F29 | une densité par écran, sans arrondi | `densities.rs` |
| EDT-F30 | mots de nos alertes dans les quinze langues | `labels.rs` |
| EDT-F31, F32 | P4 (glisser vers l'extérieur) ; sans objet (pas de couche dans l'éditeur) | — |
| EDT-F33 à F40 | la logique de la spec §18, en mieux, dans les composants (tableau du §2) | essais des composants |

## 8. Techniques appliquées

| Technique | Niveau | Appliquée ici ? | Comment | Statut sur la machine de mesure |
|-----------|:---:|:---:|---------|------------------------------------|
| T-GPU-4 | MUST | oui | un seul appareil ouvert pour toutes les fenêtres (`Gpu`) ; la vue sur ce même appareil (§3.10) | mesuré ici |
| T-PIL-1 | MUST | oui | registre unique `t3dd_command` | mesuré ici |
| T-PIL-2 | MUST | plus tard (pas 4) | mode sans fenêtre | conçu |
| T-PIL-3 | MUST | plus tard (pas 3) | parité à l'ouverture du lien | conçu |
| T-REG-1 | MUST | oui pour les réglages du moteur ; les valeurs propres de l'éditeur au pas 5 | la fenêtre Réglages lit le registre | mesuré ici |
| T-EDI-2 | MUST | oui | l'éditeur jamais dans un jeu (§3.14) | contrôle du graphe |
| T-EDI-3 | MUST | oui (le contexte d'auteur au pas 3) | §3.6 | mesuré ici |
| T-EDI-4 | MUST | plus tard (pas 6) | §3.6 | conçu |
| T-EDI-5 | MUST | plus tard (P3b, pas 11) | inspecteur par réflexion | conçu |
| T-EDI-6 | MUST | en partie | fenêtres natives détachables, redessin à la demande, rien au repos ; disposition en réglages au pas 5 | mesuré ici |
| T-EDI-7 | MUST | plus tard (P3b, pas 11) | manipulateurs, sélection par la carte | conçu |
| T-EDI-1, T-EDI-11 | MUST | plus tard (P3b, P8) | surface partagée, shaders en fond | conçu |
| T-UI-1, T-UI-2, T-UI-5, T-UI-7, T-UI-9 | MUST | plus tard (passage à `t3dd_ui`, pas 12) | §3.11 | conçu |
| T-UI-3 | MUST | oui | pile Parley, cache par contenu | mesuré ici |
| T-UI-4 | MUST | en partie | glyphes calés sur la grille ; les courbes exactes avec `t3dd_ui_draw` | mesuré ici |
| T-UI-10 | SHOULD | en partie | quinze langues, droite à gauche simulée ; Fluent avec `t3dd_ui_text` | mesuré ici |

### État de l'art

Recherche faite le 2026-12-03.

| Technique récente | Source et date | Gain attendu ici | Retenue ? | Mesure qui le justifie ou banc qui le montrera |
|-------------------|----------------|------------------|:---:|---------------------------------------------------|
| Présenter seulement les rectangles changés : `Present1` et ses rectangles sales (DXGI 1.2) | [DXGI_PRESENT_PARAMETERS](https://learn.microsoft.com/en-us/windows/desktop/api/dxgi1_2/ns-dxgi1_2-dxgi_present_parameters), [Present1](https://learn.microsoft.com/en-us/windows/desktop/api/DXGI1_2/nf-dxgi1_2-idxgiswapchain1-present1), [Flip model, dirty rectangles](https://learn.microsoft.com/en-ie/Windows/Win32/direct3ddxgi/dxgi-1-2-presentation-improvements) (lus le 2026-12-03) | moins de bande passante et d'énergie par image d'interface (Microsoft le conseille pour cela) | oui (pas 1 et 9, Windows) | banc `bench/editeur-interface-locale` (§12), conçu sans être mesuré ici |
| `VK_KHR_incremental_present` (régions changées, venues de `EGL_KHR_swap_buffers_with_damage`) ; GTK l'emploie | [registre Khronos](https://registry.khronos.org/vulkan/specs/1.3-extensions/man/html/VK_KHR_incremental_present.html), [GTK](https://gitlab.gnome.org/GNOME/gtk/merge_requests/1116) | idem sous Vulkan | oui (pas 9, Linux et Android) | idem |
| Sous Metal, pas de présentation partielle : garder l'image de l'interface sur la carte et n'y copier que les rectangles changés, puis une copie sur la carte vers l'image de l'écran | lecture du pont (`presenter.rs`) ; aucune API de Metal pour une présentation partielle trouvée | la copie par le processeur de ≈ 44 Mo par image tombe à la taille de ce qui change | oui (pas 1) | mire `editor-cadence`, banc `bench/editeur-interface-locale` |
| Interface entièrement sur la carte à 120 images par seconde, primitives faites pour l'interface (GPUI de Zed) ; la cadence de l'écran de macOS ne tient que si une image est présentée à chaque période | [zed.dev/blog/videogame](https://zed.dev/blog/videogame), [zed.dev/blog/120fps](https://zed.dev/blog/120fps) (2023) | confirme la direction de `t3dd_ui_draw` ; **nous ne redessinons pas au repos**, contrairement à leur besoin de tenir la cadence : à vérifier sur notre machine que l'écran ne baisse pas sa cadence entre deux images demandées | oui (passage à `t3dd_ui`) ; la vérification au pas 1 | journal des images du pas 1 |
| Une couche gardée réduit fortement un écran immobile redessiné (une branche de GPUI annonce 3,31 ms → 0,19 ms pour 60 panneaux) | [gpui-fast](https://raw.githubusercontent.com/longbridge/gpui-fast/main/README.md) (chiffres de l'auteur, non vérifiés) | confirme la couche gardée et la repeinte par panneau | oui (pas 1 : par panneau) | `bench/editeur-interface-locale` |
| Éditeur redessiné seulement quand quelque chose change, mode continu en réglage (Godot) | [docs Godot](https://docs.godotengine.org/en/stable/tutorials/troubleshooting.html) | déjà fait ; Godot garde un réglage « mise à jour continue », que nous gardons en mode de mesure seulement (`--spin`) | déjà fait | `at_rest_no_image_is_asked` |
| Dessin 2D sur le processeur par bandes creuses, SIMD et plusieurs fils (`vello_cpu`, `vello_hybrid`) | [vello, sparse strips](https://skia.googlesource.com/external/github.com/linebender/vello/+/refs/heads/main/sparse_strips) (encore en développement) | pourrait remplacer `paint` comme dessinateur de référence | non pour l'instant : API instable ; `interface-de-jeu.md` le garde en option (T-UI-6) | — |

### Notions tirées de Trillion3D

| Leçon, difficulté ou réglage relevé dans Trillion3D | Ce que ce design en fait | Test ou banc |
|-----------------------------------------------------|--------------------------|--------------|
| l'apparence de l'éditeur web (charte, composants, disposition, mots) | retenu : la marque, à la valeur près (écarts voulus, règle 1) | `chart_tests.rs`, `web_tests.rs` |
| ce que le web fait parce qu'il est un navigateur (calque dessiné, voile, bouton de plein écran) | dépassé : le système le fait (DEC-275, écarts voulus 1, 2, 5) | `the_header_carries_no_button_of_the_full_screen` |
| la grille du sol du web finit en moiré et s'arrête à 50 m | dépassé (DEC-284) | `the_floor_draws_no_line_finer_than_the_step_of_the_grid` |
| le compteur du web : une moyenne sur 500 ms, « – FPS » au repos | dépassé (écarts voulus 4, 9, 11) | essais de `readout.rs` |
| documents récents absents du web | ajoutés (DEC-283), le web prévenu | essais de `documents.rs` |

### Export web

| Fonction du système | À l'export web | Ce que fait l'export |
|---------------------|:---:|----------------------|
| l'éditeur | perdu | l'éditeur ne s'exporte pas : l'export produit un jeu, et l'éditeur web est celui de Trillion3D |
| les composants (`t3dd_controls`) dans un jeu | réduits | ce que `interface-de-jeu.md` dit de l'export (T-UI-12) |

## 9. Surface de commande

**Les commandes d'aujourd'hui**, toutes dans le registre du moteur, module `preview` ; au pas 2, le module
devient `editor` et chaque nom perd `preview.` pour `editor.` (une seule écriture : l'ancien nom part dans
le même lot, aucun alias). Les noms ci-dessous sont ceux d'après le pas 2.

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Événements émis |
|---------------------|-----------|----------|-------|:---:|-----------------|
| `editor.selection.set`, `.clear` | entité | — | choisit, ou vide le choix | non | (pas 3) `editor.selection.changed` |
| `editor.entity.create`, `.remove` | sorte ; entité | l'entité | fait ou retire une entité, un pas d'annulation | `remove` : oui, annulable, essai à blanc | (pas 3) `editor.scene.changed` |
| `editor.position.set`, `editor.entity.move` | entité, position ; phase du geste | — | place, un pas par geste | non | idem |
| `editor.colour.set`, `editor.colour_shown.set`, `editor.visibility.set`, `editor.entity_name.set` | entité, valeur | — | une propriété, un pas | non | idem |
| `editor.edit.undo`, `.redo`, `editor.history.clear` | — | le pas joué | annule, rétablit ; vide l'historique (grisée et dit pourquoi s'il est vide) | `clear` : oui, perd l'historique, confirmée par l'alerte | idem |
| `editor.camera.move`, `.restore`, `editor.camera_target.set`, `.set_chosen` | angles, distance ; entité | — | place la caméra, cadre une entité | non | — |
| `editor.tool.set` | outil | — | prend un outil de la vue | non | — |
| `editor.panel.set`, `.open`, `.move`, `editor.panel_rail.set`, `editor.layout.restore` | panneau, place, ouvert | — | ouvre, ferme, déplace, détache un panneau ; rend la disposition d'origine | `layout.restore` : perd la disposition, confirmée | (pas 3) `editor.layout.changed` |
| `editor.window.set`, `editor.settings.open`, `.close`, `editor.view_maximized.set`, `editor.fullscreen.set` | fenêtre, ouverte | — | ouvre, ferme une fenêtre de l'éditeur ; agrandit la vue ; plein écran du système | non | — |
| `editor.scroll.move`, `editor.folder.set`, `editor.folder_branch.set`, `editor.sort.set`, `editor.filter.set`, `editor.scene_root.set`, `editor.scene_part.set` | panneau, valeur | — | ce que montrent les panneaux | non | — |
| `editor.log.clear`, `editor.log_filter.set`, `editor.readout.set` | — ; filtre ; façon de compter | — | le journal, le compteur | `log.clear` : non (le journal n'est pas un document) | — |
| `editor.setting.set`, `.clear` | nom, valeur, cadre | — | écrit un réglage du moteur (séance aujourd'hui ; la source la plus forte qu'il admet au lot `calibreur`, `mires.md` A1.2 E) | non | `setting.changed` (du registre) |
| `editor.module.set` | module, allumé | — | la fenêtre Modules | non | `module.*` (du moteur, quand branché) |
| `editor.swarm.add`, `.remove`, `editor.world.pause`, `.resume` | — | — | la nuée de la vue provisoire ; retirées au pas 10 avec elle | non | — |
| `editor.unbuilt.list` | — | les lignes grisées et ce qu'elles attendent | lecture | non | — |
| `editor.app.close` | — | — | quitte (demande d'enregistrer quand un document le demandera) | oui quand du travail serait perdu | — |

**Ce que le pas 3 ajoute** (EX-6, EX-25, règle 09), lectures sans effet : `editor.state.get` (sélection,
outil, document, mode du compteur), `editor.window.list` (fenêtres, place, taille, écran, état),
`editor.layout.get` et `editor.layout.apply`, `editor.history.list` (titres, taille, ce qui n'est pas
annulable et pourquoi), `editor.capture` (l'image d'une fenêtre ou de la vue, sans fenêtre comprise) et
`editor.session.export` (la session en script de commandes rejouable, PIL-8). Les commandes du calibreur
(`editor.calibrator.*`) sont celles de `mires.md` A1.6 sous ce préfixe. **Rien n'est accessible par la
seule interface** : la garde des composants et la parité du pas 3 le tiennent.

### Réglages

Aujourd'hui, les valeurs de l'éditeur sont des **constantes nommées** (`theme.rs` : 236 ; `app.rs`, les
composants) et des **arguments de la ligne de commande** (`args.rs`) : c'est un écart à la règle 10, levé
au pas 5. Chaque valeur devient un réglage déclaré, son défaut gardé tel quel (il vient de la charte du
web ou d'un choix du mainteneur) ; la table donne les principaux, les autres suivent la même forme par
famille.

| Réglage | Type | Défaut, et d'où il vient | Bornes | Unité | Portée | Prise d'effet | Valeur par niveau de rendu |
|---------|------|--------------------------|--------|-------|--------|:---:|----------------------------|
| `editor.history.depth` | entier | 64 (choix de l'éditeur, `--history`) ; remplacé au pas 6 par le budget de `commandes.md` | 1 à 100 000 | pas | utilisateur | immédiat | — |
| `editor.readout.period_ms` | décimal | 200 (mainteneur, écart voulu 9) | 50 à 2 000 | ms | utilisateur | immédiat | — |
| `editor.readout.per_image` | booléen | vrai (mainteneur, écart voulu 9) | — | — | utilisateur | immédiat | — |
| `editor.tooltip.delay_ms` | entier | 500 (choix de l'éditeur) | 0 à 5 000 | ms | utilisateur | immédiat | — |
| `editor.click.slop_px` | décimal | 4 | 0 à 32 | pixel | utilisateur | immédiat | — |
| `editor.wheel.points_per_step` | décimal | 40 | 1 à 400 | point | utilisateur | immédiat | — |
| `editor.window.default_size_pt` | couple | 1440 × 900 (ouverture non agrandie) | 640 à 16 384 | point | utilisateur | rechargement | — |
| `editor.window.open_maximized` | booléen | vrai (mainteneur, suite 35) | — | — | utilisateur | rechargement | — |
| `editor.language` | texte | la langue du système | les quinze langues | — | utilisateur | immédiat | — |
| `editor.region` | texte | la région du système (EX-40, spec §18.16) | régions connues | — | utilisateur | immédiat | — |
| `editor.layout.save_delay_ms` | entier | 0 : à chaque changement (EX-22) | 0 à 60 000 | ms | utilisateur | immédiat | — |
| `editor.project.path` | chemin | le projet d'exemple de la crate | — | — | utilisateur | rechargement | — |
| `editor.font.path` | chemin | la police sans empattement du système, lue par Fontique (plus aucun chemin écrit) | — | — | utilisateur | rechargement | — |
| `editor.present.images_in_flight` | entier | 4 (une de plus que les images d'une couche de Metal) | 2 à 8 | image | poste | rechargement | — |
| `editor.present.assumed_rate_hz` | entier | 60, seulement si l'écran n'en dit aucune | 24 à 1 000 | Hz | poste | immédiat | — |
| `editor.view.bands` | entier | lu des cœurs donnés à l'image (0 = la règle) | 0 à 1 024 | bande | poste | rechargement | — |
| `editor.measure.least_presented`, `editor.measure.most_idle_wakes` | décimal, entier | 0,5 ; 1 000 (mesure) | 0 à 1 ; 1 à 10⁶ | — | poste | immédiat | — |
| `controls.look.*` (couleurs, rayons, tailles, espacements, délais des composants) | selon | les valeurs de `theme.rs`, relevées de la charte du web à la valeur près | celles de la charte | selon | utilisateur | immédiat | — ; deviennent les jetons `ui.theme.*`, `ui.metric.*` au passage à `t3dd_ui` (un nom, jamais deux) |

Constantes gardées en dur, et pourquoi :

| Constante | Valeur | Raison |
|-----------|--------|--------|
| la version du fichier de la disposition | 2 | une identité de format, pas un comportement |
| le nom du programme | « Trillion3D Editor » | une identité (le mainteneur la change par le code et le paquet) |
| les formes des icônes (carré de 24 unités) | — | des données de dessin, pas un comportement ; le jeu d'icônes devient une donnée au passage à `t3dd_ui` |

### Dans l'éditeur

L'éditeur est ce design : chaque panneau du §3.4 est la forme ; chaque action, une commande du tableau
ci-dessus.

| Ce que le système montre | Forme | Crate où ce code vit | Lot qui le livre | Commandes appelées |
|--------------------------|-------|----------------------|------------------|--------------------|
| palette, arbre de la scène, propriétés, fichiers, journal, historique | panneaux | `t3dd_editor` | entrée (E2) | `editor.selection.*`, `editor.entity.*`, `editor.panel.*`… |
| la vue 3D, ses barres, ses poignées | vue de la scène, outils de la vue | `t3dd_editor` | entrée (E2) ; rendu du moteur au pas 10 | `editor.camera.*`, `editor.tool.set`, `editor.position.set` |
| la fenêtre Réglages | fenêtre du système | `t3dd_editor` | entrée (E2) ; appliquer aussitôt au lot `calibreur`, temps 0 | `editor.setting.*` |
| le calibreur de mires | onglet de document, volets, sous-menu `Outils › Débogage` | `t3dd_editor` | lot `calibreur` (temps 0 à 4) | `editor.calibrator.*`, `test_scenes.*`, `setting.*` |
| le panneau de chaque système à venir | panneau, lignes d'inspecteur, outil de la vue | `t3dd_editor` (ou la crate du système, par un point d'accroche) | le lot de ce système ; le point d'accroche au pas 11 | celles du système |

## 10. Stack et dépendances

Aucune dépendance neuve : toutes sont celles que l'éditeur emploie déjà, déplacées dans
`[workspace.dependencies]` au lot d'entrée, avec les mêmes options.

| Besoin du moteur (et le chantier où il arrive) | Candidate retenue | Autre candidate | Si cela manque : ce que coûte de le compléter |
|-----------------------------------------------|-------------------|-----------------|-----------------------------------------------|
| menus du système sur les trois systèmes (P3b) | `muda` : offert sous macOS et Windows, GTK sous Linux | écrire le pont nous-mêmes (`presentation.md`, demande 23) : absent aujourd'hui | le pont du menu de `presentation.md` remplace `muda` quand il est écrit, sans changer la table des menus |
| alertes et boîtes de fichiers du système (P3b) | `rfd` : offert sur les trois, portail sous Linux | écrire chaque appel : absent | une boîte à nous dans une fenêtre du système là où le système manque |
| texte de toutes les écritures (P3b) | Parley, Skrifa, `ab_glyph_rasterizer` (DEC-192) | — (décidé) | — |
| formats régionaux et préférences du système sous macOS | `objc2-foundation` (déjà tiré par `winit`) | — | — |

La licence se contrôle sur toute la chaîne, options retenues (résolu le 2026-12-03 par `cargo metadata
--locked` sur l'arbre de la relecture, graphe normal et de construction, cible `aarch64-apple-darwin` :
157 paquets tiers ; chacun sous MIT, Apache-2.0, Zlib, Unicode-3.0, BSL-1.0, CC0-1.0, ou une licence
double dont une branche est l'une d'elles).

| Dépendance | Version | Options activées | Licence | Licences tirées par sa chaîne | Verdict |
|------------|---------|------------------|---------|-------------------------------|---------|
| `winit` | 0.30.13 | celles de l'espace de travail | Apache-2.0 | toutes dans la liste blanche | admise |
| `raw-window-handle` | 0.6.2 | défaut | MIT OR Apache-2.0 OR Zlib | — | admise |
| `muda` | =0.21.2 | aucune par défaut | Apache-2.0 OR MIT | toutes dans la liste blanche | admise |
| `rfd` | =0.18.0 | aucune par défaut | MIT | toutes dans la liste blanche | admise |
| `objc2-foundation` | =0.3.2 | `std`, `NSLocale`, `NSString`, `NSUserDefaults` | MIT | toutes dans la liste blanche | admise |
| `parley` | =0.13.0 | défaut (Fontique, HarfRust, Skrifa, ICU4X) | Apache-2.0 OR MIT | Unicode-3.0 pour les données ICU4X ; le reste dans la liste blanche | admise |
| `skrifa` | =0.49.0 | défaut | MIT OR Apache-2.0 | dans la liste blanche | admise |
| `ab_glyph_rasterizer` | =0.1.10 | défaut | Apache-2.0 | — | admise |
| `allocation-counter` (essais seulement) | celle de l'espace de travail | — | dans la liste blanche (déjà admise) | — | admise |

### Frontières non Rust

Aucune. L'éditeur n'a aucun `unsafe` (`#![forbid(unsafe_code)]` hérité des lints de l'espace de travail) :
tout ce qui touche au système passe par `t3dd_metal_bridge` (crate-frontière déjà inscrite) et par des
bibliothèques à interface sûre. Bibliothèques tierces qui contiennent du `unsafe` : `winit`, `muda`,
`rfd`, `objc2-foundation` (appels au système, très employées, la première déjà choisie par
`presentation.md`) ; Parley, Skrifa (lecture de polices, projets de Linebender et de Google Fonts,
essayés à grande échelle).

## 11. Alternatives rejetées

| Alternative | Pourquoi elle était envisageable | Pourquoi elle est rejetée |
|-------------|----------------------------------|---------------------------|
| Refaire les composants dans `t3dd_ui` puis retirer ceux de l'éditeur | c'était le plan d'`interface-de-jeu.md` §3.16 quand l'éditeur devait être jeté | deux écritures de chaque champ pendant toute la transition (DEC-265) ; jette du code relu (DEC-276 (1), décision du 2026-12-03) ; le contrat de `t3dd_ui` vient de ces composants |
| Garder l'éditeur sur son interface pour toujours, `t3dd_ui` pour les jeux seulement | aucun passage à faire | DEC-040 (l'éditeur sur notre système d'interface) ; deux systèmes d'interface à tenir ; l'éditeur resterait dessiné par le processeur |
| Laisser l'éditeur dans `examples/` | aucun déplacement | un exemple n'a pas de design ni de porte ; l'éditeur est une application de la couche 5 ; il ne serait pas employé par le reste du moteur |
| Une seule crate `t3dd_editor` | plus simple | les composants ne pourraient servir à un jeu sans l'éditeur ; toute retouche d'un panneau recompilerait les composants (D14) |
| Une crate par partie (vue, en-tête, panneaux, réglages…) | plus petites | il faudrait couper la session lue par tous les panneaux, donc réécrire avant d'entrer, contre la décision |
| Faire entrer tout l'éditeur d'un bloc, après les sept parties | une seule fusion | les composants attendraient sans raison ; une fusion plus petite d'abord se relit et se contrôle mieux |
| Faire entrer chaque partie relue dès sa relecture | au plus près de la relecture | la vue, l'en-tête ou les panneaux seuls ne compilent pas sans le reste : il faudrait du code de raccord, écrit pour être jeté |
| Garder la copie de l'image entière, la vue sur la carte réglant la cadence | plus rien à faire au pas 1 | la cadence en plein écran est un défaut ouvert aujourd'hui (DEC-285) ; la copie entière est une cause connue ; P3 est loin |

## 12. Plan de tests et de mesures

| Critère | Comment il est mesuré | Banc ou test | Seuil |
|---------|-----------------------|--------------|-------|
| C-5 éditeur au repos | 60 s sans entrée, scène ouverte : images, réveils, temps processeur | `at_rest_no_image_is_asked` ; `bench/editeur-au-repos` (pas 1) | 0 image ; au plus un réveil par période du compteur après la dernière image, puis aucun ; temps processeur dans le bruit d'un programme endormi |
| cadence en plein écran (règle d'or, DEC-285) | 10 s de caméra tirée, à la définition lue de l'écran (4112×2658 ici), panneaux ouverts, sous la charge de la mire | mire `editor-cadence`, lot `editeur-cadence` (pas 1) | aucun écart entre deux images présentées au-delà de 1,5 période ; médiane à une période |
| coût d'un changement local d'interface | un survol, un champ tapé, en plein écran : temps de l'image et octets envoyés à la carte | `bench/editeur-interface-locale` (pas 1) | octets envoyés proportionnels aux rectangles changés, jamais l'image entière ; image d'interface seule sous 2 ms ici (proposé, à confirmer par la mesure) |
| une vue qui bouge ne repeint aucun panneau | part « interface » de chaque image de vue | journal des images (`--events-log`) ; essai `hovers_and_clicks_in_the_panels_never_show_a_rate` | aucune repeinte de la couche pendant 10 s de caméra |
| coût de l'éditeur sur la vue (DEC-039) | la même scène, rendue seule puis dans l'éditeur | `bench/editeur-vue-3d` (pas 10) | écart dans le bruit |
| C-2 zéro allocation | les essais d'allocation existants : `the_view_is_drawn_again_with_no_allocation`, `text_icons_and_controls_already_drawn_draw_again_without_allocating`, `the_composed_components_draw_again_without_allocating`, `a_thousand_readouts_that_change_draw_without_allocating`, `rows_taken_around_a_hole_leave_it_and_allocate_nothing` et les vingt autres | essais de `t3dd_controls` et `t3dd_editor` | 0 |
| C-8 couverture de commande | chaque bouton, menu, raccourci relié à une commande ; chaque commande atteinte par le terminal, MCP et UTCP | garde des composants ; parité (pas 3) | 100 % |
| C-9 couverture des réglages | chaque valeur de l'éditeur déclarée | `settings-coverage` (pas 5) | 100 %, les constantes du tableau du §9 seules exceptées |
| C-1 build incrémental | une ligne changée dans un panneau, puis dans un composant | `bench/temps-de-build` étendu (lot d'entrée) | publié ; le panneau ne recompile pas `t3dd_controls` |
| alerte sans arrêt | images présentées pendant qu'une alerte est ouverte | essai neuf `images_go_on_while_an_alert_is_open` (lot d'entrée E2) | au moins une image par période demandée |
| module au choix (DEC-101) | `t3dd_controls` pris, aucun composant affiché | essai neuf `controls_taken_and_unused_cost_nothing` (lot E1) | aucun fil, aucune allocation |

**Ce qui est gardé** : les 622 essais de l'éditeur passent tels quels dans leurs crates (ceux des
composants qui lisent les mots de `labels.rs` ou les données d'exemple prennent des mots d'essai à eux,
au lot E1). L'auto-essai (`--self-test`) reste l'essai en fenêtre ; il passe aux commandes
`ui.input.simulate` et `editor.capture` au pas 4. Toute mesure de cadence se fait **en plein écran, à la
définition de l'écran**, machine au calme, sa charge écrite avec le chiffre (mémoire du mainteneur, « la
règle c'est de mesurer en full screen »).

## 13. Écarts, risques, questions ouvertes

### 13.1 Écarts au brief et aux règles, et quand ils se ferment

| Écart | Règle | Se ferme au |
|-------|-------|-------------|
| les valeurs de l'éditeur sont des constantes et des arguments | règle 10, DEC-236 | pas 5 |
| les commandes ne s'ouvrent pas encore au terminal, à MCP, à UTCP | règle 09, T-PIL-3 | pas 3 |
| pas de mode sans fenêtre | EX-7, T-PIL-2 | pas 4 |
| l'historique est celui de l'éditeur, sans budget en octets ni historique par document | EX-4, EX-8, EX-10, T-EDI-4 | pas 6 |
| la disposition dans un fichier propre, pas en réglages ; la place des fenêtres non retenue | T-EDI-6, EX-22 | pas 5 |
| les bulles sont les nôtres alors que DEC-276 (2) choisit celles du système | DEC-276 | question 1 |
| la boucle, la fenêtre et la présentation sont celles de l'éditeur, pas celles de `presentation.md` ; l'image est prise sur le fil de la fenêtre | `presentation.md` §3.13 (écart suivi du 2026-12-01, 9 h 30) | pas 8 et 9 |
| les boutons du système passent par l'adaptateur de l'éditeur, pas par le service `system_ui` | `presentation.md` 16.16 (c), accord du 2026-12-03 | pas 8, lot `editeur-boutons-systeme` |
| macOS seul | DEC-148, DEC-142 | pas 8 et 9 (bloqué visible d'ici là : un lancement sous Windows ou Linux dit qu'il n'a pas encore d'affichage et propose le mode sans fenêtre, dès le pas 4) |
| deux doublons (`ui.rs`, le second `Rect`) | DEC-265 | pas 5 |
| la racine ne se tape pas dans un champ de nombre | EX-28 | pas 5 |
| la cadence en plein écran n'est pas tenue | DEC-285 | pas 1 |

### 13.2 Ce qui n'est pas mesuré

La cadence de l'éditeur sur une machine au calme, à 4112×2658 : les chiffres du §3.9 sont pris sous charge.
Rien sous Windows ni Linux. Le coût de la couche repeinte entière, isolé.

### 13.3 Risques, et ce qui les lève

| Risque | Ce qui le lève |
|--------|----------------|
| la relecture des parties 4 à 7 trouve des défauts qui retardent l'entrée | les composants entrent seuls dès les parties 4 et 5 (lot E1) ; l'entrée de l'éditeur n'attend que ses propres parties |
| `t3dd_ui` change son contrat de composant et le passage cesse d'être mécanique | la demande à `interface-de-jeu.md` (§13.5) fixe le passage en place avant sa validation ; l'enveloppe de l'ancien contrat sert de filet |
| la branche de l'éditeur est loin de `develop` (la reprise butait sur le pont) | lot E0, après la fusion du plein écran (`metal-pont-plein-ecran`) |
| un composant de 37 000 lignes ralentit la compilation (D14) | C-1 mesuré au lot E1 ; si la mesure le montre, une découpe de `t3dd_controls` (texte à part) par amendement |

### 13.4 Questions pour le mainteneur

Chaque question dit ce qu'elle change, puis les options, la recommandation en premier.

**Question 1. Les bulles d'aide.** Vous avez choisi le 2026-11-30 les bulles du système sur Mac et sous
Windows (DEC-276) ; l'éditeur dessine aujourd'hui les siennes, dans une petite fenêtre du système, et vous
avez demandé depuis une bulle à courbes sur le compteur (que le système ne sait pas dessiner).
1. **(recommandé)** Les bulles du système pour les phrases simples, comme vous l'avez choisi ; la bulle à
   courbes du compteur reste la nôtre, parce que le système ne dessine pas de courbes. Coût : deux allures
   de bulle.
2. Les nôtres partout, comme aujourd'hui (même allure que le web). Coût : on revient sur DEC-276.
3. Celles du système partout, la bulle du compteur réduite à du texte. Coût : plus de courbes au survol du
   compteur.

**Question 2. Le nom du paquet des composants.** Ce que ça change : le nom qu'on lit dans le code et dans
le manuel.
1. **(recommandé)** `t3dd_controls` (« les contrôles », mot courant du métier pour un bouton ou un champ).
2. `t3dd_widgets`. 3. `t3dd_ui_parts`.

**Question 3. L'entrée dans `develop`.** Ce que ça change : quand l'éditeur est dans le code commun.
1. **(recommandé)** En deux fois : les composants dès que leurs deux parties sont relues, puis l'éditeur
   entier quand ses sept parties le sont. Coût : aucun.
2. En une fois, après les sept parties. Coût : les composants attendent.
3. Tout de suite, avant la fin de la relecture. Coût : contre DEC-078 (rien n'entre sans sa relecture
   complète) ; non recommandé.

### 13.5 Ce que ce design demande aux autres designs

| Design | Demande |
|--------|---------|
| `interface-de-jeu.md` | §3.16 : la crate des composants est `t3dd_controls` ; ses composants passent au contrat de §3.5 **en place**, famille par famille (§3.11 de ce design) ; `t3dd_ui_text` est faite en déplaçant `text/` de `t3dd_controls` ; l'enveloppe de l'ancien contrat, une feuille de `t3dd_ui` le temps du passage ; les jetons `ui.theme.*`, `ui.metric.*` prennent les défauts des réglages `controls.look.*`, qui partent dans le même lot |
| `mires.md` | amendement 1 : le lot `calibreur-apercu` s'appelle `calibreur`, ses fichiers sont ceux de `t3dd_editor` (§3.12) et ses commandes `editor.calibrator.*` ; le lot de `editor-cadence` est `editeur-cadence` (§14.2, pas 1), avec la vue provisoire |
| `presentation.md` | 16.16 (c) : le lot nommé est `editeur-boutons-systeme` (pas 8), après `fenetre-en-tete` ; il retire `system_buttons.rs` de l'éditeur |
| `commandes.md` | aucune demande neuve : l'éditeur emploie le lien (`t3dd_link`) et les transactions (§3.8) tels qu'ils sont |
| `docs/architecture/crates.md` (`tools/crates.tsv`) | ajouter `t3dd_controls` (P3b, couche 4, `docs/design/editeur.md`) ; la ligne de `t3dd_editor` dit « First editor: panels, windows, settings window, commands; built on t3dd_controls » ; écrit par l'agent qui conduit au lot E1, après la validation |

## 14. Découpage en lots

### 14.1 L'entrée du code existant, dans l'ordre de sa relecture

La relecture complète (DEC-078) se fait en **sept parties** ; les trois premières sont celles déjà
faites, les quatre suivantes sont fixées ici, de façon que chaque lot d'entrée ne reprenne que du code
relu :

| Partie | Fichiers (sous `examples/p2-apercu/src/`) | Lignes | État le 2026-12-03 |
|--------|--------------------------------------------|-------:|--------------------|
| 1 | la vue 3D et l'image : `space`, `bands`, `swarm`, `view_tools`, `canvas`, `presenter` | 8 104 | relue (trois tours) |
| 2 | l'en-tête, le compteur, les boutons, les menus, le texte : `shell`, `readout`, `system_buttons`, `sysmenu`, `text/` | 8 385 | relue (trois tours) |
| 3 | les panneaux et les fenêtres : `panels`, `panel_menu`, `panes`, `editor_windows`, `layout`, `surfaces`, `scene_menu`, `documents` | 11 450 | premier tour corrigé ; les documents récents de la nouvelle forme en cours ; second tour à venir |
| 4 | les composants, première moitié : les champs et leur édition, les listes, les arbres, les tables, le défilement, les onglets (`widgets.rs`, `edit`, `field`, `number`, `vector`, `slider`, `select`, `choice`, `color`, `asset`, `file_name`, `folders`, `tree`, `table`, `scroll`, `tabs`, `found`, `pointer`, `name`, `rename`) et `paint`, `icons`, `theme` | ≈ 13 000 | à faire |
| 5 | les composants, seconde moitié : ce qui s'ouvre par-dessus et les assemblages (`menu`, `menu_button`, `surface`, `tooltip`, `toolbar`, `form`, `category`, `tile`, `browser_bar`, `model`, `capture`, `window`, `dialog`, `status`, `section`, `property`, `setting`, et le reste de `widgets/`) et les essais des composants | ≈ 18 000 | à faire |
| 6 | les réglages et les commandes : `config`, `engine_settings`, `sample_data`, `command`, `session`, `history` | 9 241 | à faire |
| 7 | la boucle et le reste : `app`, `input`, `asks`, `args`, `main`, `events_log`, `bundle`, `snapshot`, `selftest`, `labels`, `ui`, `font`, `guard`, `editor`, `carry`, `densities`, `picker` | ≈ 23 000 | à faire |

Chaque lot d'entrée **déplace** le code relu (`git mv`, l'historique gardé) et ne change que ce que le
déplacement exige ; son diff se relit donc comme un déplacement, plus une liste courte de retouches.

| Lot | Contenu | Fichiers possédés | Dépend de | Critère de fin |
|-----|---------|-------------------|-----------|----------------|
| E0 `editeur-reprise` | la branche de l'éditeur reprend `develop` (le pont du plein écran fusionné) ; essais et contrôles verts | la branche `apercu/relecture` entière | la fusion de `metal-pont-plein-ecran` ; la partie 3 relue | 622 essais verts sur `develop` repris ; `tools/check.sh` vert |
| E1 `editeur-composants` | `crates/t3dd_controls` : `widgets/`, `paint`, `canvas`, `text/`, `icons`, la part de `theme` que lisent les composants, `guard` (la garde voit désormais `t3dd_editor` entier) ; `&dyn Catalog` et les tranches au lieu des génériques (§3.2) ; les essais qui lisaient `labels` et `sample_data` prennent leurs mots d'essai ; l'essai `controls_taken_and_unused_cost_nothing` ; la ligne de `tools/crates.tsv` (écrite par l'agent qui conduit) ; `[workspace.dependencies]` | `crates/t3dd_controls/**`, ces lignes de `Cargo.toml` et `Cargo.lock` ; dans la branche de l'éditeur, les seules lignes `use` qui nomment les composants | E0 ; **la validation de ce design** ; les parties 4 et 5 relues (et 1, 2 pour `canvas` et `text/`) | `t3dd_controls` compile seul, ses essais verts ; l'éditeur compile contre lui ; C-1 publié ; relecture du déplacement, conformité, contrôle complet ; fusionné |
| E2 `editeur-entree` | `crates/t3dd_editor` : tout le reste, `src/main.rs` (programme `t3dd-editor`), `sample-project/` ; la crate change de description et de métadonnées (`design = "docs/design/editeur.md"`) ; `examples/p2-apercu` retiré ; son `README` devient `docs/manual/editor.md` (en anglais) ; l'essai `images_go_on_while_an_alert_is_open` | `crates/t3dd_editor/**`, `docs/manual/editor.md`, les lignes de l'espace de travail | E1 fusionné ; les parties 3, 6 et 7 relues | même programme, mêmes images (l'auto-essai et les images du mainteneur comparées avant et après) ; relecture du déplacement, conformité, contrôle complet ; fusionné |

### 14.2 Ensuite, un pas à la fois

L'ordre du mainteneur : la base du moteur d'abord, puis les mires dans l'éditeur au plus vite, puis les
modules un par un ; la vitesse en plein écran, « règle en or », avant tout. Un pas part quand celui d'avant
est fusionné (DEC-266), sauf ce que la colonne « Dépend de » permet.

| Pas | Lot | Contenu | Fichiers possédés (sous `crates/t3dd_editor/src/` sauf dit) | Dépend de | Critère de fin |
|:---:|-----|---------|-------------------------------------------------------------|-----------|----------------|
| 1 | `editeur-cadence` | n'envoyer à la carte que les rectangles changés (l'image de sortie gardée, les rectangles copiés dans l'anneau) ; la couche repeinte par panneau, plus jamais entière pour un seul ; la mire `editor-cadence` sur la vue provisoire ; `bench/editeur-au-repos`, `bench/editeur-interface-locale` ; vérifier que l'écran tient sa cadence entre deux images demandées (§8, Zed) | `app.rs`, `presenter.rs`, `canvas` (dans `t3dd_controls`, ses seules fonctions de copie), `bench/editeur-*`, la mire dans `t3dd_test_scenes` (au lot que `mires.md` donne) | E2 | les seuils du §12 en plein écran, machine au calme, chiffres publiés |
| 2 | `editeur-noms` | `preview.*` → `editor.*` (module, commandes, erreurs, essais, journal) ; la table des menus et des raccourcis en données de commandes | `command.rs`, `session.rs`, `shell.rs`, les essais qui nomment des commandes | pas 1 | aucun nom `preview` dans le code ; parité interne verte |
| 3 | `editeur-lien` | **ses commandes s'ouvrent au terminal, à MCP et à UTCP** : l'éditeur prend le module `link` du moteur (`t3dd_link`) ; les lectures du §9 ; les événements ; l'auteur de chaque appel inscrit ; la parité (T-PIL-3, C-8) | `session.rs`, `command.rs`, `link.rs` (neuf) | pas 2 ; le second temps de `commandes-L3` fusionné | `t3dd editor.state.get` répond depuis un terminal ; parité verte |
| 4 | `editeur-sans-fenetre` | `run_headless` : registre, session, lien, sans fenêtre (EX-7, T-PIL-2) ; l'auto-essai par `ui.input.simulate` et `editor.capture` ; sous Windows et Linux, le lancement dit l'affichage absent et propose ce mode | `main.rs`, `app.rs`, `headless.rs` (neuf), `selftest.rs` | pas 3 | une session jouée par script sans fenêtre, ses captures égales à celles de la fenêtre |
| 5 | `editeur-reglages` | les valeurs du §9 en réglages (`editor.*`, `controls.look.*`) ; la disposition et la place des fenêtres en réglages `user`, par identité d'écran ; la région de l'éditeur ; les deux doublons fondus ; la racine tapée ; les notifications du système | `args.rs`, `theme` (des deux crates), `layout.rs`, `ui.rs`, les composants touchés (`number`) | pas 4 | C-9 à 100 % ; les écarts voulus inchangés à l'œil |
| 6 | `editeur-transactions` | l'historique de l'éditeur remplacé par les transactions de `commandes.md` §3.8 : par document, budget en octets, gestes fusionnés, lots ; `history.rs` retiré | `history.rs` (retiré), `session.rs`, `command.rs` | pas 5 | les essais d'annulation existants verts sur le moteur ; `editor.history.list` |
| 7 | `calibreur` (temps 0 à 4) | **la part éditeur du calibreur**, `mires.md` amendement 1, A1.12, reprise sous ce nom et ces fichiers (§3.12) ; chaque temps part dès que ses propres dépendances sont fusionnées (A1.3) | `calibrator.rs`, `child.rs` (neufs), `config.rs`, `engine_settings.rs`, `documents.rs`, la ligne du menu de `shell.rs` ; les trois composants dans `t3dd_controls` | temps 0 : E2 et l'accord du mainteneur sur l'amendement 1 (peut partir avant les pas 1 à 6, l'ordre « les mires au plus vite ») ; temps 1 : `gpu-L3` ; temps 2 : `metal-L1` ; temps 3 : `mires-L3`, le second temps de `commandes-L3` ; temps 4 : `mires-L5` à `mires-L7` | les critères de fin d'A1.12 |
| 8 | `editeur-fenetre` et `editeur-boutons-systeme` | la boucle, les fenêtres et les entrées par `t3dd_platform` (module `window`) et `t3dd_input` ; les bandes sur l'ordonnanceur ; **l'éditeur passe au service `system_ui` des boutons de fenêtre et retire `system_buttons.rs`** (aucun doublon ne reste, `presentation.md` 16.16 (c)) ; Windows et Linux ouverts | `app.rs`, `input.rs`, `system_buttons.rs` (retiré), `densities.rs`, `bands.rs` | `fenetre-L1`, `fenetre-en-tete`, `frame-accroche-entrees` fusionnés | aucun appel direct à `winit` hors de `t3dd_platform` ; plein écran et boutons inchangés à l'œil |
| 9 | `editeur-affichage` | la présentation par `t3dd_present` et `t3dd_gpu` (Metal, Vulkan, D3D12) : plus d'appel direct au pont ; les rectangles changés par `Present1` et `VK_KHR_incremental_present` là où ils existent | `presenter.rs` (retiré), `panes.rs`, `app.rs` | `metal-L1`, `exemple-L1`, `presentation-L3` fusionnés | `editor-cadence` tenue sur le nouveau chemin |
| 10 | `editeur-vue-rendu` | la vue 3D sur le rendu du moteur, composée sur la carte sans copie (§3.10) ; la vue provisoire, la nuée et leurs commandes retirées ; `bench/editeur-vue-3d` | `space.rs`, `swarm.rs`, `bands.rs` (retirés), `view.rs` (neuf) | `renderer.md` (P3) et ses lots | DEC-039 tenu ; `editor-cadence` tenue |
| 11 | P3b : scène, sélection, manipulateurs, inspecteur, points d'accroche | le document de scène (ouvrir, enregistrer, état modifié), la sélection par la carte, les manipulateurs, l'inspecteur tiré de la réflexion, le point d'accroche des panneaux des autres chantiers | écrits par amendement de ce design au départ de P3b | pas 10 | le « Terminé quand » de P3b |
| 12 | passage à `t3dd_ui`, famille par famille | §3.11 | `t3dd_controls` | `interface-de-jeu.md` validé et ses lots | plus aucun dessin par pixels dans les composants, hors du dessinateur de référence |
| ensuite | les modules, un par un | chaque système arrive avec son panneau (DEC-063) | celles du système | son chantier | son design |

Aucun fichier n'est possédé par deux lots en même temps : les lots qui touchent `app.rs` (1, 4, 8, 9) se
suivent ; le lot `calibreur` ne touche pas `app.rs` (son onglet passe par `documents.rs`, que lui seul
possède pendant son temps). `shell.rs` est tenu par le pas 2 et par le lot `calibreur` (la ligne du menu) :
si les deux tournent en même temps, le second fusionné reprend `develop` avant sa relecture finale.

## 15. Amendements

Aucun : ce design est un brouillon.

## 16. Validation

> Réservé au mainteneur. Un agent ne remplit jamais ce bloc.

- Statut :
- Date :
- Décision et remarques :
