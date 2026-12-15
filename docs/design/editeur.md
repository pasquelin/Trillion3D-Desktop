# Design — L'éditeur du moteur, d'après celui qui existe

| | |
|---|---|
| **Chantier** | P3b (l'éditeur entre dans `develop` dès sa validation, avant la porte de P2, par la décision du 2026-12-03 ; ce qui grandit ensuite suit P3b) |
| **Statut** | **VALIDÉ** le 2026-12-05 par le mainteneur (DEC-289) |
| **Validation par le mainteneur** | **Réponse du mainteneur au questionnaire du 2026-12-03** : « Je valide (Recommandé) » ; et pour les bulles d'aide sous Mac : « Les garder en attendant (Recommandé) » (versé au §13.4 et au lot E2 le 2026-12-03). Le bloc « Validation » du §16 reste à remplir par lui (règle : un agent ne l'écrit jamais). |
| **Date** | 2026-12-03 ; repris le même jour après sa conformité (`.claude/worktrees/comptes-rendus/conformite/editeur-design-conformite-2026-12-03.md` : 2 bloquants, 20 majeurs, 10 mineurs, tous versés) ; accordé le même jour avec `editeur-reglages.md` après sa seconde conformité (`.claude/worktrees/comptes-rendus/conformite/editeur-design-conformite-2-2026-12-03.md` : 4 majeurs, 3 mineurs, tous versés) |
| **Specs d'entrée** | `docs/specs/editeur.md` (toute, §1 à §18) ; `docs/specs/interface-en-jeu.md` (ce que l'éditeur en emploie) ; à connaître : `docs/specs/pilotage-et-automatisation.md` |
| **Études et références** | `docs/references/trillion3d-interface.md` (la charte : ses valeurs sont des défauts) ; `docs/references/etude-editeur.md` (verrouillée, DEC-150) ; `docs/references/etude-interface-jeu.md` ; les écarts voulus au web (`.claude/worktrees/comptes-rendus/interface/ecarts-voulus-au-web.md`, hors de git, **font foi**) ; les défauts vus par le mainteneur (`.claude/worktrees/comptes-rendus/relecture-editeur/defauts-vus-par-le-mainteneur.md`) |
| **Décisions qui l'encadrent** | la décision du 2026-12-03 (ci-dessous) ; DEC-040, DEC-063, DEC-081, DEC-101, DEC-236, DEC-258, DEC-260, DEC-264, DEC-265, DEC-266, DEC-272, DEC-275, DEC-276, DEC-277, DEC-279 à DEC-285 |
| **Crates concernées** | `t3dd_controls` (neuve, couche 4 : les composants), `t3dd_editor` (couche 5 : l'éditeur, bibliothèque et programme `t3dd-editor`) |
| **Designs dont celui-ci dépend** | validés : `core.md`, `ecs.md`, `commandes.md`, `reglages.md`, `scene.md`, `frame.md`, `gpu.md`, `presentation.md` ; en brouillon : `interface-de-jeu.md` (`t3dd_ui`), `mires.md` (amendement 1, le calibreur), `editeur-reglages.md` (la fenêtre Réglages du moteur dans l'éditeur, §3.7 ; ses lots dans la file du §14.2) |
| **Code d'où il part** | `examples/p2-apercu`, branche `apercu/relecture`, tête `41b918d7` (2026-12-03) : 106 fichiers, 92 196 lignes, 627 essais (`#[test]`) ; la branche avance (la partie 3 de la relecture, la reprise du plein écran) : les chiffres sont ceux de cette tête |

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
vrais réglages du moteur, presque chaque action jouée par le registre de commandes du moteur, rien de
dessiné au repos. Sa vue 3D est dessinée par le processeur en attendant que le moteur sache dessiner.

**Ce que ce design tranche.**

1. **Où il vit.** Deux paquets de code : `t3dd_controls` (les composants, écrits une fois, que l'éditeur
   et ce que l'on fabrique avec le moteur emploient) et `t3dd_editor` (tout le reste, et le programme
   qu'on lance). Le code y est **déplacé tel qu'il a été relu**, avec une courte liste de retouches que
   les règles du dépôt exigent à l'entrée et qui ne changent rien à l'écran : les noms du code qui
   venaient de l'éditeur étudié remplacés par les nôtres, aucune valeur laissée en dur, les composants
   compilés et essayés sur Windows et Linux aussi (§14.1).
2. **Les composants ne se refont pas.** Les composants relus de l'éditeur **sont** les composants du
   moteur. Le système d'interface du moteur (`t3dd_ui`, encore en brouillon) leur apportera plus tard la
   mise en page automatique et le dessin par la carte graphique, **composant par composant, en place** :
   jamais une seconde écriture à côté (DEC-265), rien de jeté (DEC-276).
3. **L'entrée dans `develop`, dans l'ordre de la relecture.** La relecture complète est en sept parties ;
   les composants entrent dès que leurs parties sont relues, la partie 3 et la reprise de `develop` faites
   (lot E0), l'éditeur entier dès que toutes le sont.
4. **Ensuite, un pas à la fois, dans votre ordre** : la vitesse en plein écran d'abord (votre « règle en
   or ») ; puis la base du moteur branchée pas à pas (le terminal et l'IA, les réglages, l'annulation du
   moteur) ; les mires dans l'éditeur (le calibreur) **au plus vite**, chaque étape dès que la partie du
   moteur qu'elle emploie est là ; la fenêtre, les menus, les alertes, les bulles et l'affichage du
   moteur quand leurs lots du moteur sont fusionnés ; puis les modules un par un ; la vue 3D passe au
   rendu du moteur quand il existe. Les lots de la fenêtre Réglages (`editeur-reglages.md`) et ceux du
   calibreur sont dans **la même file**, une seule, un lot à la fois (§14.2, « La file unique »).
5. **Toute action passe par une commande.** Aujourd'hui, quelques gestes de la fenêtre changent
   l'éditeur sans commande (ouvrir, choisir ou fermer un document, tirer une poignée entre deux zones,
   et d'autres listés au §9) : ils reçoivent leur commande au pas 2, avant que le terminal et l'IA ne
   s'ouvrent.

**Ce que vous verrez change le moins possible** : le même éditeur, sous le nom « Trillion3D Editor », lancé
par `cargo run -p t3dd_editor`. Les commandes perdent le mot `preview` (elles deviennent `editor.*`).

**Ce qui vous revient** : la validation. Les bulles d'aide suivent votre choix du 2026-11-30 : celles du
système sur Mac et sous Windows, dès que le moteur sait les ouvrir ; d'ici là, **vous avez répondu le
2026-12-03 « Les garder en attendant »** : l'éditeur garde les nôtres sur Mac et sous Windows, la bulle à
courbes du compteur comprise, jusqu'à ce que le moteur sache ouvrir celles du système (§13.4). Le reste est tranché par les règles et par vos
décisions (§13.4) : l'éditeur entre dans `develop` en deux fois, chaque fois après sa relecture complète ;
le paquet des composants s'appelle `t3dd_controls`. Le §13.4 vous signale aussi des mots affichés qui
viennent de l'éditeur étudié (« Acteur », « Journal de sortie »…) : ils restent ceux de l'éditeur web tant
que vous ne les renommez pas.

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
| Une vue 3D qui bouge **ne repeint aucun panneau** : seule la vue et les deux bandes du compteur changent dans l'image | EDT-F3 (une vue temps réel fait repeindre toute l'interface) | essai `hovers_of_the_interface_alone_never_show_a_rate_and_a_rest_before_an_image_is_not_its_time` (`readout.rs`) et la mesure de la part « interface » d'une image de vue (§12) ; banc `bench/editeur-vue-3d` |
| **Toute action est une commande** nommée, avec arguments et réponse, jouée par le registre du moteur ; l'interface n'est qu'un client (tenu au pas 2 : les gestes encore sans commande sont listés au §9) | EDT-F12 (plus de 240 commandes d'interface sans nom ni argument), EDT-F13 | essai `every_gesture_of_the_self_test_is_a_command_in_the_calls_log` (pas 2) ; test de parité (C-8, T-PIL-3) à l'ouverture du lien (§14.2, pas 3) |
| Une alerte **n'arrête ni la boucle ni les images** : elle est une feuille du système qui répond plus tard | EDT-F24 (la modale arrête le moteur) | essai : images présentées pendant une alerte ouverte (`asks.rs`, §12) |
| La fenêtre de l'éditeur **tient la cadence de l'écran en plein écran** (4112×2658 pixels ici), vue 3D en mouvement | règle d'or du mainteneur (DEC-285) ; C-10 pour la part de l'éditeur | la règle de C-6 sur 10 s de caméra tirée, en plein écran : écart-type du temps entre deux images présentées < 0,5 ms ; 1 % les plus lents ≥ 90 % de la moyenne ; et aucun écart au-delà de 1,5 période ; mesurée au pas 1 par `--spin` et le journal des images, puis jugée par la mire `editor-cadence` (`mires.md` §3.5) au pas 3b |

**C-10 et C-11.** L'éditeur ne rend pas lui-même l'image du monde (le rendu du moteur la rendra) ; sa part
de C-10 est de **ne rien coûter à la vue** : une fois la vue sur le rendu du moteur, la même scène rendue
seule puis dans l'éditeur ne diffère que dans le bruit de mesure (DEC-039, banc `bench/editeur-vue-3d`).
Sa part de C-11 : la vue montre l'image du rendu **à la définition de l'écran**, sans réduction propre à
l'éditeur, et l'interface est composée à la définition de l'écran, sans flou ; la grille du sol est lissée
et sans moiré (DEC-284), mieux que l'éditeur web (essai `the_floor_draws_no_line_finer_than_the_step_of_the_grid`) ;
la comparaison à l'éditeur étudié se fait au pas 10, captures côte à côte.

## 2. Exigences reprises des specs

Légende : **suivi** (le code le tient) · **en partie** · **pas encore** (le lot qui le livre).

| Exigence | Ce que fait l'éditeur aujourd'hui | État | Section ou lot |
|----------|-----------------------------------|:---:|----------------|
| EX-1 Jouer dans un processus séparé | rien ne se joue encore | pas encore | P8, `mode-play.md` ; le calibreur lance déjà ses mires dans un programme à part (§3.12) |
| EX-2 repos sans dépense | aucune image ni réveil au repos | suivi | §3.9, §5 |
| EX-3 vues à la demande, temps réel avec raison | la vue ne se redessine que si ce qu'elle montre change ; une demande continue a sa raison (`live_reason`) | suivi | §3.10 |
| EX-4 tout changement annonce avant et après, et son inverse | chaque édition passe par une commande ; l'inverse est gardé par l'historique propre de l'éditeur | en partie | pas 6 (transactions du moteur) |
| EX-5 toute action est une commande | registre `t3dd_command`, module `preview` ; quelques gestes changent l'éditeur sans commande (ouvrir, choisir, fermer un document ; tirer une poignée ; l'inventaire du §9) | en partie | §3.6 ; pas 2 (les documents, les poignées, tout l'inventaire du §9, et les noms) |
| EX-6 l'état se lit par commande | la sélection, la disposition, les panneaux se lisent dans la session ; pas de commande de lecture | pas encore | pas 3 |
| EX-7 sans fenêtre | l'éditeur ouvre toujours sa fenêtre | pas encore | pas 4 |
| EX-8 annuler couvre les commandes, lots, essai à blanc | annuler et rétablir sont des commandes ; pas de lot ; essai à blanc par le registre | en partie | pas 6 |
| EX-9 propriétés à leur type, sans texte | les champs rendent des valeurs typées (nombre, vecteur, couleur), aucune conversion par texte | suivi | §3.5 |
| EX-10 historique par document, budget strict | une pile de 64 pas (`--history`) pour le seul monde ouvert | en partie | pas 6 |
| EX-11, EX-12 rechargement et réimport | sans objet : aucun asset | pas encore | P4 |
| EX-13 sélection sans bloquer | le clic se résout sur le processeur, sans lecture de la carte | en partie : sans lecture de la carte, mais le clic passe toutes les entités en revue, sans grille d'espace (relevé du 2026-12-04, finition de l'aperçu) | §3.10 ; P3b la refait par la carte, sans attente (T-EDI-7) |
| EX-14 aucune boîte de son propre chef | les alertes viennent seulement d'une demande de la personne (`asks.rs`) | suivi | §3.3 |
| EX-15, EX-16 en-tête et boutons du système | barre de titre du système, ses trois boutons placés sur la ligne de notre en-tête par le pont (F35) | suivi sous macOS | §3.3 ; pas 8a (service `system_ui`, dès la fusion de `fenetre-en-tete`) |
| EX-17 menus du système | barre de menus du système (`muda`), une seule table | suivi | §3.3 |
| EX-18, EX-19 ce qui s'ouvre par-dessus | toujours une fenêtre du système sans cadre, faite une fois et gardée ; fermée par Échap, clic ailleurs, perte d'activation ; mais le menu du clic droit est le nôtre, pas celui du système (DEC-275 (1)) | en partie | §3.3 ; pas 8b (le menu du clic droit du système) |
| EX-20 alertes, fichiers, notifications du système | alertes et boîtes de fichiers du système (`rfd`) ; pas encore de notification | en partie | pas 8b (notifications, et les alertes et boîtes par le service `system_ui`) |
| EX-21 une modale n'arrête rien | les alertes répondent plus tard, les images continuent | suivi | §3.3 |
| EX-22 position, taille, écran retenus | la disposition des panneaux est retenue ; pas la place des fenêtres ni leur écran | en partie | pas 5 |
| EX-23 l'échelle suit l'écran | une densité par écran, fenêtres détachées comprises (`densities.rs`) | suivi | §3.8 |
| EX-24 rien en dur | valeurs en constantes nommées, en nombres dans les expressions et en arguments | pas encore | lots E1 et E2 (déclarées à l'entrée, §9 « Réglages ») ; la disposition au pas 5 |
| EX-25 fenêtres par commande | ouvrir, fermer, placer (`preview.window.set`, `preview.panel.*`) ; pas de liste | en partie | pas 3 |
| EX-26 Wayland | sans objet ici (macOS seul aujourd'hui) | pas encore | pas 8 et 9 (Linux) |
| EX-27 point et virgule décimaux | le signe des formats régionaux du système, et le point toujours | suivi | `widgets/number.rs` |
| EX-28 expressions et affectations | `2*3`, `+=5` ; lettres et espaces refusés à la frappe, donc pas de racine | en partie | pas 5 (la racine tapée) |
| EX-29 quitter valide, Échap abandonne partout | suivi dans tous les champs | suivi | `widgets/edit.rs` |
| EX-30 grille de vignettes au clavier | grille de tuiles des modèles et du navigateur | suivi | `widgets/tile.rs` |
| EX-31 liste déroulante | se ferme au clic sur son bouton sans changer la valeur ; molette sans effet fermée | suivi | `widgets/select.rs` |
| EX-32 capture d'un raccourci | toute touche, Échap compris ; conflit signalé avec remplacement accordé ; **sauf une direction du vol, qui ne prend qu'une touche seule** (une lettre qui a une majuscule, ou une touche nommée : flèche, Espace), refusée à la page, par `editor.shortcut.set` et à la lecture du fichier (amendement 1, point 2) | en partie | `widgets/capture.rs` ; la touche seule levée au pas 2 ; le refus de ⌘, Contrôle et de la touche d'accélération reste, au mainteneur (§13.4) |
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
jamais de document, et ne s'annulent pas (elles passent pourtant par des commandes, pas 2). Q-6, Q-7 : aujourd'hui une couche repeinte entière quand un
panneau change, la vue à part (§3.9) ; au pas 1, par panneau ; avec `t3dd_ui`, par élément (§3.11). Q-8 :
§3.10. Q-9 : sur le processeur aujourd'hui ; par la carte, lu sans attente, en P3b (T-EDI-7). Q-11 : une
seule table (`shell::MENUS`) nourrit les menus du système, les raccourcis et la bulle ; elle devient une
donnée de commandes au pas 2. Q-12 : la disposition dans un fichier de l'utilisateur aujourd'hui ; au
pas 5, des réglages de l'éditeur écrits **en Global** par défaut (choix du mainteneur du 2026-12-03,
`editeur-reglages.md` §3.4 ; la source `all_projects`), un projet pouvant en changer un pour lui dans le
fichier du joueur de ce projet (T-EDI-6). Q-14, Q-15 : P4, P8. Q-16, Q-17 : `presentation.md` 15 et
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

### 3.1 Ce qui existe, en chiffres (tête `41b918d7`)

| Partie | Fichiers | Lignes | Rôle |
|--------|----------|-------:|------|
| Composants | `widgets.rs`, `widgets/*` (hors essais) | 20 521 | la soixantaine de composants, leur dessin sur le processeur (`paint`), leurs aides communes |
| Essais des composants | `widgets/*tests*.rs`, `test_kit.rs` | 10 775 | valeurs de la charte, comportements, dessin au pixel, absence d'allocation |
| Texte | `text.rs`, `text/*` | 3 134 | Parley, Fontique, HarfRust, Skrifa ; cache des lignes et des glyphes ; ligne directe des chiffres |
| Vue 3D et image | `space.rs`, `bands.rs`, `swarm.rs`, `view_tools.rs`, `canvas.rs`, `presenter.rs` | 8 104 | le dessinateur provisoire de la vue, ses bandes sur plusieurs cœurs, le monde ECS de la scène, la présentation par le pont vers Metal |
| En-tête et cadre | `shell.rs`, `readout.rs`, `system_buttons.rs`, `sysmenu.rs` | 5 447 | l'en-tête, le compteur, les boutons du système, la table des menus et la barre du système |
| Panneaux et fenêtres | `panels.rs`, `panel_menu.rs`, `panes.rs`, `editor_windows.rs`, `layout.rs`, `surfaces.rs`, `scene_menu.rs`, `documents.rs` | 11 789 | les panneaux, leur place, les fenêtres du système, les surfaces flottantes, les documents et l'accueil |
| Réglages | `config.rs`, `engine_settings.rs`, `sample_data.rs` | 5 191 | la fenêtre Réglages sur le registre du moteur ; les données d'exemple |
| Commandes | `command.rs`, `session.rs`, `history.rs` | 4 050 | les commandes `preview.*`, la session, l'historique |
| Boucle et outils | `app.rs`, `input.rs`, `asks.rs`, `args.rs`, `main.rs`, `events_log.rs`, `bundle.rs`, `snapshot.rs`, `selftest.rs` | 13 304 | la boucle `winit`, les alertes, la ligne de commande, le journal des événements, l'image écrite en fichier, l'auto-essai |
| Apparence et reste | `labels.rs`, `icons.rs`, `theme.rs`, `ui.rs`, `font.rs`, `guard.rs`, `editor.rs`, `carry.rs`, `densities.rs`, `picker.rs` | 9 881 | les mots en quinze langues, les icônes tracées, les valeurs de la charte, la police à points de repli, la garde des composants |

Crates du moteur employées (14) : `t3dd_ecs`, `t3dd_reflect`, `t3dd_base`, `t3dd_alloc`, `t3dd_math`,
`t3dd_command`, `t3dd_settings`, `t3dd_metal_bridge`, `t3dd_platform` (le plan de la place des boutons
du système), et, pour inscrire leurs ensembles de réglages seulement, `t3dd_tasks`, `t3dd_frame`,
`t3dd_engine`, `t3dd_project`, `t3dd_scene`. **`t3dd_project` sort à l'entrée** : c'est un outil, qu'aucun
hôte ne lie (`core.md` §3.2) ; voir §3.14. Il ne tourne que sous macOS (le pont vers Metal ; §3.16), et
tout son code est sous `cfg(target_os = "macos")`, ses dépendances du texte comprises : levé pour les
composants au lot E1 (§3.2, « Sur toutes les plateformes »).

### 3.2 Où il vit une fois fusionné

| Crate | Couche | Contenu (déplacé, avec les retouches de l'entrée du §14.1) | Dépend de |
|-------|:---:|-----------------------------|-----------|
| `t3dd_controls` | 4 | les composants (`widgets/`), leur dessin sur le processeur (`paint`), l'image composée (`canvas`), l'image composée écrite en fichier (`snapshot`, que les essais des composants et `--snapshot` de l'éditeur emploient), le texte (`text/`), la police à points que le texte prend quand une police ne se lit pas (`font`), les icônes (`icons`), les valeurs de la charte (`theme`, la part que lisent les composants : `Look`) ; leurs essais | `parley`, `skrifa`, `ab_glyph_rasterizer` (sur toutes les cibles), `t3dd_settings` et `t3dd_reflect` (pour déclarer les réglages `controls.look.*`, E1) ; `t3dd_math` au pas 5 (le rectangle) ; aucune crate de l'éditeur |
| `t3dd_editor` | 5 | tout le reste : panneaux, disposition, fenêtres, en-tête, menus, réglages, commandes, session, vue 3D provisoire, boucle, mots, journal, auto-essai, la garde « une seule écriture » (`guard`, qui lit les sources de `t3dd_editor`, toutes hors des composants) ; le programme `t3dd-editor` (`src/main.rs`) ; le projet d'exemple (`sample-project/`) | `t3dd_controls` et les crates du moteur du §3.1, sans `t3dd_project` ; `winit`, `raw-window-handle`, `muda`, `rfd`, `objc2-foundation` |

**Pourquoi deux crates et pas une, ni sept.** Les composants n'emploient rien de l'éditeur (lu : leurs
seuls renvois hors d'eux sont `canvas`, `text`, `icons`, `theme`, `font` (la police à points que le texte
prend quand une police ne se lit pas), et, dans leurs seuls essais, `labels`, `sample_data`, `snapshot`) :
ils se séparent sans rien couper, et ce que l'on fabrique avec le moteur pourra les prendre sans
l'éditeur (question 5 de `interface-de-jeu.md`, DEC-276). Le reste de l'éditeur est très lié (une session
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

**Les noms du code** (DEC-018, DEC-081, règle « Nos noms, partout »). Le code porte des identifiants que
l'éditeur web tient de l'éditeur étudié (`trillion3d-interface.md` §9.3) et qui ne se reprennent pas. Ils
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
| les commentaires qui disent « actor », « details », « outliner », « piloting », ou qui citent une clé de l'éditeur web tenue de l'éditeur étudié (`details.hlod.*`, `details.settings.*`, `details.sequencePlayer.*`) | « entity », « properties », « scene tree », « viewing through » ; la clé du web citée par ce qu'elle décrit | `labels.rs`, `panels.rs`, `shell.rs`, `icons.rs` |

et tout autre que la relecture du lot trouve (recherche, sans distinguer les capitales, de `actor`,
`detail`, `outliner`, `pilot`, `content_browser`, `output_log`, `level`, `blueprint`, `slate`, et des noms du
contrôle de vocabulaire de `tools/conformity`). « Poignée » (`gizmo` dans `RowGizmoSize`) est un mot
générique du métier, permis ; il est renommé `RowHandleSize` quand même, pour dire ce que la ligne
règle comme son libellé le dit déjà (« Taille des poignées »). **Les libellés affichés** suivent l'éditeur
web et ne sont pas renommés d'office (DEC-081) : ceux qui viennent encore de l'éditeur étudié sont
signalés à la porte (§13.4).

**Le sens des dépendances.** Voir §3.11 : `t3dd_controls` dépend de `t3dd_ui` et de `t3dd_ui_text` au
passage, jamais l'inverse.

**Ce que déclarent les crates** (`[package.metadata.t3dd]`, `core.md` §3.6). `t3dd_controls` : `kind =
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

**Le nom du programme** reste `Trillion3D Editor` (`labels::PROGRAM_NAME`, une seule écriture). La crate
`t3dd_editor` est un module de l'éditeur seulement : jamais dans un jeu livré (T-EDI-2, §3.14).

**Le nom du paquet des composants : `t3dd_controls`, tranché ici** (`interface-de-jeu.md` §3.16 laisse
« son nom et son design » à ce design). « Contrôle » est le mot courant du métier pour un bouton, un
champ, une liste (les boîtes à outils des systèmes l'emploient) ; il ne vient pas de l'éditeur étudié ;
`t3dd_widgets` reprendrait le nom d'un dossier, pas ce que la crate offre ; `t3dd_ui_parts` se
confondrait avec les crates `t3dd_ui_*` du système d'interface, qui sont des mécanismes, pas des
composants. La validation du design arrête le nom.

### 3.3 Les fenêtres, telles qu'elles sont (spec §17, DEC-275)

| Fenêtre | Ce qu'elle est | Spec |
|---------|----------------|------|
| La fenêtre principale | une fenêtre du système à barre de titre transparente, contenu sous la barre, titre caché ; nos rails et panneaux ; s'ouvre agrandie à l'écran ; plein écran du système (bouton vert), sans bouton à nous (écart voulu 1) | §17.1 |
| Les trois boutons du système | posés par le pont (`place_system_buttons`, F35, `presentation.md` 15) sur la ligne de notre en-tête, la marge gauche égale à celle du haut ; en plein écran, la tête tenue entière (F36, `presentation.md` 16) | EX-15, EX-16 |
| Les menus | la barre de menus du système (`muda`, `sysmenu.rs`), construite d'une seule table (`shell::MENUS`) ; chaque ligne joue une commande ; une ligne inerte se grise et dit pourquoi ; au pas 8b, la même table donnée au service `system_ui` (`fenetre-menu-natif`, `NativeMenuRows`) et `sysmenu.rs` réduit à cet appel | EX-17, DEC-272 |
| Réglages, Modules, Nouveau document, Licences, À propos, sélecteur de couleur | chacune une fenêtre du système à elle (`Pane::open`), barre du système de la couleur du corps, centrée sur la principale, une seule à la fois de chaque sorte, ramenée devant si redemandée | §17.2, INV-11 |
| Un panneau détaché | « Détacher dans une fenêtre » : le panneau part dans une fenêtre du système, « Rattacher » le ramène | §17.2 |
| Menus du clic droit | aujourd'hui les nôtres (`panel_menu.rs`, `scene_menu.rs`), dans une fenêtre du système sans cadre ; **écart à DEC-275 (1)** (« menu contexte system ») : le menu du clic droit du système, servi par `system_ui` (lot `fenetre-menu-natif` de `presentation.md`, `ContextMenuRequest`), au pas 8b, d'une seule table de lignes que l'éditeur donne ; sous Linux, où le système n'en sert pas, la nôtre dans une fenêtre de la réserve (`presentation.md`, demande 26 (c)). `muda` en offre un, mais par un appel `unsafe` (§10) : l'éditeur, sans `unsafe`, attend le service | EX-18, DEC-275 |
| Listes, sous-menus d'un contrôle, propositions | une fenêtre du système sans cadre, à fond transparent (couche non opaque, DEC-280), coins arrondis et ombre de la charte ; une par sorte, faite une fois et gardée, déplacée et redimensionnée à chaque ouverture (contre EDT-F21) ; placée dans l'écran de l'ancre, bascule de côté (DEC-275 (2) : le système n'en a pas à notre style) | EX-19, Q-18 |
| Bulles d'aide | aujourd'hui les nôtres, dans une fenêtre du système que le pointeur traverse, après un repos d'une seconde (DEC-287, amendement 1 point 4) ; **décidé (DEC-276 (2))** : celles du système sous macOS et Windows, par le lot `fenetre-bulles-systeme` de `presentation.md`, au pas 8b ; les nôtres sous Linux, qui n'en a pas ; **la bulle à courbes du compteur reste la nôtre** (écart voulu 9 (b), plus récent, qui fait foi ; le système ne dessine pas de courbes : DEC-275 (2), une fenêtre du système avec notre contenu). **D'ici le pas 8b : nos bulles gardées** (réponse du mainteneur du 2026-12-03, « Les garder en attendant », qui lève pour l'éditeur la conséquence écrite de DEC-276, « aucune bulle sur Mac tant que la pièce du moteur n'existe pas ») : sous macOS et Windows comme sous Linux, l'éditeur garde ses bulles, la bulle à courbes du compteur comprise (réglage `editor.tooltip.host`, défaut `own` d'ici le temps des bulles du pas 8b, §9) ; ce temps passe le défaut à `system` sous macOS et Windows. Une personne qui choisit `system` avant ce temps n'a plus aucune bulle, sauf celle du compteur : la capacité « bulle du système » est bloquée et dite (DEC-142), et la raison d'un contrôle grisé se lit alors par la commande d'état (`editor.unbuilt.list` aujourd'hui, `editor.state.get` au pas 3 ; `ui.status` et `ui.element.get` au passage à `t3dd_ui`, comme le dit `interface-de-jeu.md`), la barre de menus du système gardant ses lignes grisées | DEC-276, DEC-275, réponse du mainteneur du 2026-12-03 |
| Alertes, ouvrir un dossier | l'alerte du système, en feuille attachée à la fenêtre ; la boîte du système (`rfd`, écrites par l'éditeur) ; aucune n'attend : la boucle lit la réponse à son tour suivant ; Entrée n'approuve jamais ce qui perd du travail ; au pas 8b, servies par `system_ui` (`fenetre-alertes-notifications`, `fenetre-boites-fichiers`), l'écriture de l'éditeur retirée | EX-20, EX-21, EX-38 |
| Notifications | aucune aujourd'hui | au pas 8b, celles du système par `system_ui` (`fenetre-alertes-notifications`) ; jamais dessinées (DEC-275 (1)) |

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

**Un doublon qui reste, à fondre** (DEC-265) : `ui.rs` garde des pièces que des composants doublent
(tête de section, interrupteur, recherche, notés par `interface-de-jeu.md` §3.16) ; son second `Rect` est
fermé par l'amendement 13. Elles se fondent dans les composants au pas 5 (§14.2), sans changer ce qui se voit.

### 3.6 Les commandes et la session (`command.rs`, `session.rs`, `history.rs`)

Presque chaque action de la fenêtre est une commande déclarée une fois dans un registre du moteur
(`t3dd_command`, le registre propre à l'éditeur aujourd'hui), module `preview` (cinquante-quatre commandes à la tête `90e4c6d5e`, la
liste au §9). **Un seul registre par processus** (demande C d'`editeur-reglages.md`, accordée) : dès L1
d'`editeur-reglages.md`, l'éditeur porte l'hôte du moteur, dont le registre sert `setting.*` ; au pas 3,
les commandes `editor.*` entrent dans ce registre, la session de l'éditeur étant la piste dont il appelle
la frontière sur le fil de sa fenêtre, et le lien de l'hôte les ouvre toutes ; le registre propre à
l'éditeur part dans le même lot (demande C à `core.md`, §13.5). Une touche, un bouton, une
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
`commandes.md` §3.8 (pas 6). **Ce qui n'est pas encore ouvert** : le terminal, MCP et UTCP (pas 3).

### 3.7 Les réglages (`config.rs`, `engine_settings.rs`, `sample_data.rs`)

**La fenêtre Réglages du moteur dans l'éditeur a son propre design, `docs/design/editeur-reglages.md`**
(brouillon, accordé avec celui-ci le 2026-12-03) : ce qu'elle montre, comment elle écrit, ses lots. Ce
paragraphe ne dit que l'état d'aujourd'hui et la place de ses fichiers ; ce que ce design-là décide fait
foi pour la fenêtre, et ce design-ci n'en reprend rien. Les fichiers `config.rs`, `engine_settings.rs`,
`sample_data.rs` entrent par E2 comme le reste ; leurs lots suivants sont ceux d'`editeur-reglages.md`
(et du calibreur pour « appliquer aussitôt », `mires.md` A1.2 F), rangés dans la file unique du §14.2.

La fenêtre Réglages lit **le vrai registre** `t3dd_settings`, avec les ensembles que déclarent les crates
du moteur, inscrits comme le moteur les inscrit à son départ (registre, ordonnanceur, moteur, monde,
conducteur, projet, scène ; l'ensemble du projet sans lier l'outil `t3dd_project` dès E2, §3.14). Pages à gauche (recherche et liste à deux niveaux), page à droite (titre, à
quoi elle sert, lignes tirées du schéma), bouton de fin de ligne qui rend le défaut. Elle écrit par
`preview.setting.set` et `preview.setting.clear`, dans la source de la séance, en un lot du registre ; ces
deux commandes (nommées `editor.setting.*` au pas 2) sont retirées au lot L1 d'`editeur-reglages.md`, la
fenêtre n'appelant plus que `setting.*` dans la cible choisie. Les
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
dessinée en bandes sur plusieurs cœurs (`bands.rs`) ; l'essai de mesure
`the_floor_of_a_full_screen_costs_a_few_milliseconds_on_one_thread` (ignoré par défaut) a donné 4,8 à
5,0 ms pour le sol sur un fil à 4112×2658 : une indication d'un essai, le meilleur de 100 sous une charge
de 43, **pas une mesure** (règle 05 : jamais le meilleur essai) ; la médiane au calme vient au pas 1. **Le défaut reste ouvert**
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
essayés** (627 essais), réglés au détail par le mainteneur et comparés à l'éditeur web et à l'éditeur
étudié (spec §18) : les refaire, c'est refaire ce travail et ses erreurs. (4) Le contrat de
`interface-de-jeu.md` §3.5 a été **écrit d'après ces composants** (« `event` rend une intention, `draw`
dessine, l'état vit dans le composant ») : le passage est mécanique. (5) Le mainteneur voit l'éditeur
maintenant, et il ne change pas d'aspect au passage.

**Ce que cela demande à `interface-de-jeu.md`** (à verser par amendement de ce design-là, §13.5) : que
son §3.16 lise « la crate des composants est `t3dd_controls`, ses composants passent en place » au lieu de
« dessin réécrit » ; que `t3dd_ui_text` soit faite par le déplacement de `text/` ; que `paint` soit
déplacé dans `t3dd_ui::paint::reference` ; que l'enveloppe de l'ancien contrat vive dans `t3dd_controls`,
`t3dd_ui` ne connaissant pas l'ancien contrat.

### 3.12 Les mires dans l'éditeur

**Le calibreur** est conçu par `mires.md`, **amendement 1** (brouillon, à valider par le mainteneur) : le
sous-menu `Outils › Débogage`, l'onglet Calibreur et ses volets, un programme du moteur par mire, piloté
par le lien, aucun programme qui survive à l'éditeur, la fenêtre Réglages qui applique aussitôt et que les
mires suivent en direct. Ce design **ne le réécrit pas** : il en reprend la part éditeur, les temps 0 à 4
(A1.12), sous le nom de lot `calibreur` (l'ancien `calibreur-apercu`), dans les fichiers que `mires.md`
A1.12 lui donne, portés sous `crates/t3dd_editor/src/` : `calibrator.rs`, `child.rs` (neufs),
`config.rs`, `engine_settings.rs`, `documents.rs`, `panels.rs`, `sample_data.rs`, `labels.rs`,
`sysmenu.rs`, `command.rs`, la ligne du menu de `shell.rs`, et le `Cargo.toml` de la crate au temps 1 ;
ses commandes sous le préfixe `editor.calibrator.*` (il part après le pas 2, §14.2). Par la demande D
d'`editeur-reglages.md` à `mires.md`, l'inscription des ensembles qui manquent (A1.4) et l'écriture des
fichiers passent aux lots L1 et L2 de la fenêtre Réglages : le temps 1 ne garde que l'enfant
`p2-image-d-essai`, sa relance et son image, et part après L1. Ses trois composants
demandés (volets, image reçue, courbe d'un compte) vont dans `t3dd_controls`, au lot `composants-calibreur`
(l'agent des composants, avant le temps 0, §14.2). Le temps 5 (mires d'image
dans des volets) attend la surface partagée de T-EDI-1 et la vue sur le rendu (P3b) : il est écrit par
amendement de ce design avec le pas 11 (fichiers, commandes, essais), comme `mires.md` §13.5 le demande.

**Sa mire propre**, `editor-cadence` (`mires.md` §3.5) : l'éditeur en plein écran, la vue 3D qui tourne,
les panneaux ouverts, sous charge ; jugée par la règle de C-6. Une mire pilote son hôte par le lien : elle
ne peut jouer l'éditeur qu'une fois ses commandes ouvertes (pas 3), et elle est écrite au lot que
`mires.md` donne, après `mires-L6`. Son lot côté éditeur est donc **`editeur-cadence`, pas 3b** (§14.2),
sur la vue provisoire, dès `mires.md` validé, `mires-L6` fusionné et le pas 3 fusionné ; elle rejuge sur
le rendu du moteur au pas 10. **D'ici là, la cadence se mesure sans la mire** : au pas 1, en plein écran,
par la mesure continue existante (`--spin`) et le journal des images, machine au calme, chiffres publiés
(§12). `bench/editeur-au-repos` et `bench/editeur-vue-3d` jouent le monde d'`editor-cadence` dès qu'il
existe (demande de `mires.md` §15) ; d'ici là, la scène d'exemple de l'éditeur.

### 3.13 Section par section face à la spec

| Spec | Suivi | Pas encore |
|------|-------|------------|
| §2 rôle, §4 flux A (éditer puis annuler) | éditer par commande, valeur typée, un pas par geste, annuler et rétablir | notifications avant et après de `commandes.md`, historique par document (pas 6) |
| §4 flux C (au repos) | aucune image, aucun réveil, aucun tick | — |
| §4 flux D (sélection) | clic résolu sur le processeur, sans attente | par la carte, en P3b |
| §6 modèle d'exécution | boucle sur le fil principal (exigé par macOS), vue sur plusieurs cœurs, aucun verrou, aucune attente de la carte | le conducteur d'images du moteur (`frame.md`) et la fenêtre du moteur (pas 8) |
| §7 mémoire | aucune allocation par image (essais du §12) | budget de l'historique (pas 6) |
| §11 défauts EDT-F1 à F17 | §7 | — |
| §16 actions pilotables | presque toutes par commande | ouvrir, choisir et fermer un document, tirer une poignée, et le reste de l'inventaire du §9 : commandes neuves au pas 2 ; ouvertes au-dehors au pas 3 |
| §17 application de bureau | menus, fenêtres, alertes, boîtes, surfaces, boutons du système, densités par écran | le menu du clic droit et les bulles du système, les notifications (pas 8b) ; la place des fenêtres par écran (pas 5) ; Windows et Linux (pas 8, 9) |
| §17.11 outils de débogage, réglages appliqués aussitôt | — | lot `calibreur`, temps 0 |
| §18 pièces d'interface | les dix-sept comportements, dans les composants (tableau du §2) | la racine tapée (EX-28) |

### 3.14 Module au choix ou socle (DEC-101)

L'éditeur n'est **jamais dans un jeu livré** (T-EDI-2) : `t3dd_editor` déclare l'hôte « éditeur »
(`core.md` §3.2), et le contrôle du graphe d'un jeu refuse un module de ce seul hôte
(`dev.crate_graph.check`, « a module of the editor only »).

**L'éditeur ne lie pas `t3dd_project`.** C'est un outil (`kind = "tool"`), qu'aucun hôte ne lie
(`core.md` §3.2) ; le code d'aujourd'hui le lie pour lire ses réglages `project.*`
(`t3dd_project::SETTING_SETS`, `engine_settings.rs`). L'ensemble de réglages du projet est lu sans lier
l'outil : sa déclaration passe dans une crate que l'hôte peut lier, par une demande à `core.md` (§13.5) ;
tant qu'elle n'est pas versée, les lignes du projet de la fenêtre Réglages attendent (grisées, et disent
pourquoi, comme une ligne que le moteur ne déclare pas encore). **E2 ne lie pas `t3dd_project`.**

`t3dd_controls` est un **module au choix** d'un projet (DEC-101, question 5 de `interface-de-jeu.md`),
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
| Menus du système | barre native de la fenêtre (`muda`, puis `system_ui` au pas 8b) | menu du bureau (`muda` sous GTK ; `presentation.md` question 13 ; `system_ui` au pas 8b) | barre de menus du système (`muda`, puis `system_ui`) | — | — | menus dessinés dans une fenêtre sans cadre | macOS mesuré ici |
| Menu du clic droit | menu du système par `system_ui` (`fenetre-menu-natif`, pas 8b) | aucun du système : le nôtre dans une fenêtre de la réserve (`presentation.md`, demande 26 (c)) | menu du système par `system_ui` (pas 8b) | — | — | le nôtre dans une fenêtre sans cadre (aujourd'hui partout) | aujourd'hui le nôtre ; conçu, pas mesuré |
| Bulles d'aide | bulle du système (FW12, `fenetre-bulles-systeme`, pas 8b) | la nôtre (pas de bulle du système) | bulle du système (FA9, pas 8b) | — | — | la nôtre dans une fenêtre que le pointeur traverse ; la bulle à courbes du compteur, la nôtre partout | la nôtre, sous macOS et Windows aussi, d'ici le temps des bulles du pas 8b (`editor.tooltip.host = own` par défaut, réponse du mainteneur du 2026-12-03, §13.4), puis celle du système ; la bulle à courbes du compteur, la nôtre partout ; conçu, pas mesuré |
| Notifications | notification du système (`system_ui`, pas 8b) | idem (portail) | idem | — | — | aucune dessinée : le refus est dit au journal | conçu, pas mesuré |
| Alertes et boîtes de fichiers | `rfd` (boîtes communes), puis `system_ui` au pas 8b | portail du bureau (`rfd`, puis `ashpd` par `system_ui`) | feuilles et panneaux du système (`rfd`, puis `system_ui`) | — | — | boîte à nous dans une fenêtre du système | macOS mesuré ici |
| Texte et polices | Fontique (DirectWrite), compilé et essayé en CI dès E1 | Fontique (Fontconfig), idem | Fontique (Core Text) | — | — | la police à points (`font.rs`) quand aucune police ne se lit | macOS mesuré ici ; Linux et Windows essayés en CI (E1), pas mesurés |
| Boutons du système sur notre en-tête | `presentation.md` 15 (zones répondues au système), par `system_ui` au pas 8a | idem | pont (F35, F36) par l'adaptateur de l'éditeur, puis par le service `system_ui` au pas 8a | — | — | barre de titre du système | macOS mesuré ici |

## 4. API publique

Esquisses. Le contrat des composants reste celui d'aujourd'hui ; seuls les points d'entrée entre crates
sont montrés.

```rust
// t3dd_controls — chaque composant suit cette forme ; aucun générique dans l'API publique.
pub struct Rect { pub x: i64, pub y: i64, pub w: i64, pub h: i64 } // devient le rectangle de t3dd_math au pas 5
pub struct Look { /* valeurs de la charte à une densité */ }
pub struct LookValues { /* les réglages controls.look.* lus ; Default = la charte (E1) */ }
impl Look { pub fn chart(values: &LookValues, scale: f64) -> Look; }
pub enum Intent { None, Changed(f64), Committed(f64), Pressed, Toggled(bool), Chosen(usize), /* … */ }
pub struct Canvas { /* image BGRA composée sur le processeur */ }
pub struct Text { /* polices, caches des lignes et des glyphes, à une densité */ }

impl NumberField {
    pub fn new(value: f64) -> NumberField;
    pub fn event(&mut self, event: &Event, rect: Rect, spec: &NumberSpec, look: &Look, text: &Text) -> Intent;
    pub fn draw(&self, canvas: &mut Canvas, text: &Text, look: &Look, spec: &NumberSpec, rect: Rect);
}
pub trait Catalog { /* ce que le panneau à catégories lit */ }      // pris par &dyn Catalog
// De même Lines, Branches, Cells, Models, FolderTree : pris par &dyn ; [MenuEntry; N] devient &[MenuEntry] ;
// aucun `impl Trait` dans une signature publique (§3.2).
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
- **Un fil par lecture de dossier** (la boîte de choix d'un dossier, `editor_windows.rs`, fil nommé
  `READER_THREAD`) lit le disque hors de la boucle, un seul à la fois.
- **Un fil lâche l'ancien monde** de la nuée (`world-ender`, `app.rs`) hors des images, pour que sa
  libération ne tombe jamais dans une image.
- **Le fil de l'hôte du moteur** (dès L1 d'`editeur-reglages.md`, §3.2 de ce design-là) : l'éditeur
  porte l'hôte du moteur, dont la boucle de service tourne sur le fil qui l'appelle
  (`serve_without_track`) ; l'éditeur crée donc ce fil, nommé, avant que l'ordonnanceur de l'hôte
  n'existe. Il part quand la façade sait ouvrir sa boucle de service sur un fil dédié de son propre
  ordonnanceur et rendre la main (demande H d'`editeur-reglages.md` à `core.md`, §13.5).
- **Ces fils sont des fils dédiés, listés ici** (règle 07, « Concurrence ») : celui qui fait un monde,
  celui qui lâche l'ancien, ceux des lectures de dossier et les fils des bandes passent aux tâches de
  l'ordonnanceur au pas 8 ; les deux fils de la nuée partent avec elle au pas 10 ; le fil du journal
  reste un fil dédié (une écriture sur le disque qui peut attendre, jamais une tâche de l'ordonnanceur) ;
  le fil de l'hôte reste jusqu'à la demande H tenue.
- **Ce qui ne tourne pas encore sur le moteur** : le conducteur d'images (`frame.md`), les tâches de
  l'ordonnanceur (`t3dd_tasks`) pour les bandes, la fenêtre et la présentation du moteur
  (`presentation.md`). Les bandes passent sur l'ordonnanceur au pas 8 ; la boucle, au conducteur et au fil
  de présentation de `presentation.md` §3.13 au pas 8 et 9 (c'est là qu'une image n'attend plus le système
  sur le fil de la fenêtre, l'écart du 2026-12-01 vers 9 h 30 dans `docs/plan/ETAT.md`).
- **Zones de profilage** (règle 07, « Instrumentation ») : aucune aujourd'hui ; au pas 1, la couche, la
  vue, chaque bande, la copie et la présentation ouvrent chacune une zone de `t3dd_profiling` (éteintes,
  elles ne coûtent rien).

## 6. Mémoire

- **Aucune allocation par image** dans le chemin d'une image déjà vue : texte, icônes, composants, vue,
  compteur, bandes ; prouvé par vingt-cinq essais (liste au §12). **Pas encore** : un geste continu
  (caméra, axe, couleur) appelle une commande par mouvement, et chaque appel alloue (la boîte de ses
  arguments, `Box<dyn Reflect>`, `command.rs` ; l'enveloppe du registre, `t3dd_command`, `gate.rs`
  l. 660 ; la copie JSON de ses arguments pour le journal de la séance, `serde_json::to_vec` pour toute
  commande qui n'est pas une action de jeu, `gate.rs` l. 883 à 899 ; la boîte de sa réponse,
  `default_value()`, l. 902) ; quand le journal des événements est ouvert, chaque appel y écrit aussi une
  ligne allouée. **Au pas 1**, un geste continu n'envoie plus qu'un appel par image (les mouvements d'une
  même image fondus en un état, le dernier) et le journal écrit dans un anneau réservé à son ouverture :
  de plusieurs allocations par mouvement à quelques-unes par image. **Au pas 1b**, aucune : les arguments
  d'un geste continu sont posés dans une boîte gardée d'un appel à l'autre, l'enveloppe et la boîte de la
  réponse sont réemployées, et la copie JSON des arguments est écrite dans la réserve du journal de la
  séance, par une demande à `commandes.md` (§13.5) ; l'essai `a_camera_drag_allocates_nothing_per_image`
  le prouve (dix secondes de caméra tirée, zéro allocation après la première image du geste), et
  `a_settings_drag_allocates_nothing_per_value` (`editeur-reglages.md` §6) de même pour un curseur de la
  fenêtre Réglages, quand L1 y est fusionné.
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
| D2 | en partie | la vue sur plusieurs cœurs ; la couche de l'interface est repeinte sur le fil principal (macOS y tient la boucle) ; les bandes passent sur l'ordonnanceur au pas 8 ; la mise en page et la préparation du dessin de l'interface passent sur les workers au passage à `t3dd_ui` (pas 12, brief de P3b) | essai d'égalité de la vue dessinée en bandes et entière ; au pas 12, les essais de `t3dd_ui` |
| D3 | en partie | la vue provisoire est dessinée dans l'image ; le pipelining vient avec le conducteur et le rendu (pas 8 à 10) | mire `editor-cadence` |
| D4 | en partie | aucune allocation par image dans le chemin d'une image déjà vue (§6) ; un geste continu alloue à chaque appel : un appel par image au pas 1, aucune allocation au pas 1b | les essais d'allocation du §12 ; `a_camera_drag_allocates_nothing_per_image` (pas 1b) |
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
| D15 | oui | rien n'attend la carte ; une image non prise est représentée, jamais recomposée ; l'image de l'écran est la mesure | la mesure de cadence du pas 1 (`--spin`, journal des images) ; la mire `editor-cadence` (pas 3b) |
| D16 | oui | au repos rien ; une vue qui bouge ne repeint aucun panneau ; un survol ne redessine pas la vue | `at_rest_no_image_is_asked`, `a_click_on_the_interface_draws_no_view_and_a_turn_of_the_camera_draws_it`, `bench/editeur-au-repos` |

**Défauts de la spec.**

| Défaut | Réponse | Vérification |
|--------|---------|--------------|
| EDT-F1, F2, F10 | le jeu en processus enfant (P8) ; les mires déjà ainsi | `mires.md` A1.12 |
| EDT-F3 | la vue ne réveille pas les panneaux (§3.9) | §12, part « interface » d'une image de vue |
| EDT-F4, F5 | aucun sondage, aucun tick au repos | `at_rest_no_image_is_asked` |
| EDT-F6 | valeurs typées, jamais du texte | essais des champs |
| EDT-F7, F8, F9 | pas 6 (transactions par différences de `commandes.md`) | essais de `commandes.md` §3.8 |
| EDT-F11 | pas d'attente de la carte au clic | essai de sélection |
| EDT-F12, F13 | toute action est une commande (les gestes encore sans commande en reçoivent une au pas 2) | `every_gesture_of_the_self_test_is_a_command_in_the_calls_log` (pas 2) ; parité (pas 3) |
| EDT-F14, F17 | aucune boîte de son propre chef | revue de `asks.rs` |
| EDT-F15, F16 | aucun monde courant global : la session est passée à chaque commande | revue |
| EDT-F18, F19 | boutons et barre du système ; une seule façon de déplacer (le système) | `presentation.md` 15, 16 |
| EDT-F20 | aucune attente dans le redimensionnement | journal des événements |
| EDT-F21 | une fenêtre par sorte de surface, gardée | `a_list_opened_again_allocates_nothing` et ses pareils |
| EDT-F22, F23 | alertes et boîtes du système ; notifications du système au pas 8b | essais de `presentation.md` 14.6 et 14.7 au pas 8b |
| EDT-F24 | l'alerte n'arrête rien | essai du §12 |
| EDT-F25 | disposition écrite à chaque changement ; place des fenêtres au pas 5 | — |
| EDT-F26, F27 | Linux et Wayland aux pas 8 et 9 | — |
| EDT-F28 | toutes ces valeurs deviennent des réglages déclarés à l'entrée (E1, E2) ; la disposition et la place des fenêtres au pas 5 | `hardcoded`, `settings-coverage` (C-9) |
| EDT-F29 | une densité par écran, sans arrondi | `densities.rs` |
| EDT-F30 | mots de nos alertes dans les quinze langues | `labels.rs` |
| EDT-F31, F32 | P4 (glisser vers l'extérieur) ; sans objet (pas de couche dans l'éditeur) | — |
| EDT-F33 à F40 | la logique de la spec §18, en mieux, dans les composants (tableau du §2) | essais des composants |

## 8. Techniques appliquées

| Technique | Niveau | Appliquée ici ? | Comment | Statut sur la machine de mesure |
|-----------|:---:|:---:|---------|------------------------------------|
| T-GPU-4 | MUST | oui | un seul appareil ouvert pour toutes les fenêtres (`Gpu`) ; la vue sur ce même appareil (§3.10) | mesuré ici |
| T-GPU-2 | MUST | plus tard (pas 9) — **écart déclaré** | aujourd'hui le chemin Metal 3 forcé par l'éditeur (`presenter.rs` : une faute connue du pont sous Metal 4, corrigée ailleurs) ; au pas 9, le chemin de `gpu.md` (Metal 4 en voie principale, Metal 3 en plancher ; Vulkan 1.3 ; D3D12) | mesuré ici (Metal 3) ; le reste conçu |
| T-LAT-2 | MUST | plus tard (pas 1 si sa mesure le permet, au plus tard pas 9) — **écart déclaré** | aujourd'hui quatre régions d'envoi et quatre réserves de commandes (`IMAGES_IN_FLIGHT = 4`, une de plus que les images d'une couche de Metal) : la règle « au plus deux images en vol, réglable » n'est pas tenue ; raison : une région encore lue par la carte fait sauter l'image (§3.9), et tant que l'image entière (≈ 44 Mo) est copiée à chaque image, deux régions en feraient sauter davantage ; le pas 1 réduit la copie, puis le réglage descend à 2 dès que la mesure du pas 1 montre qu'aucune image n'est sautée de plus, lu par la règle du bruit de DEC-103 : deux images en vol sont prises quand leur part d'images sautées est dans le bruit de celle de quatre, ou plus petite ; seul un écart au-delà du bruit en faveur de quatre les garde (`bench/editeur-interface-locale`, champ `take_the_few`) ; au pas 9, les images en vol de `t3dd_present` (au plus 2, 1 ou 2 choisi à chaud, T-LAT-9) | conçu |
| T-PIL-1 | MUST | oui | registre unique `t3dd_command` | mesuré ici |
| T-PIL-2 | MUST | plus tard (pas 4) | mode sans fenêtre | conçu |
| T-PIL-3 | MUST | plus tard (pas 3) | parité à l'ouverture du lien | conçu |
| T-REG-1 | MUST | oui pour les réglages du moteur ; les valeurs propres de l'éditeur à l'entrée (E1, E2), la disposition au pas 5 | la fenêtre Réglages lit le registre | mesuré ici |
| T-EDI-2 | MUST | oui | l'éditeur jamais dans un jeu (§3.14) | contrôle du graphe |
| T-EDI-3 | MUST | oui (le contexte d'auteur au pas 3) | §3.6 | mesuré ici |
| T-EDI-4 | MUST | plus tard (pas 6) | §3.6 | conçu |
| T-EDI-5 | MUST | plus tard (P3b, pas 11) | inspecteur par réflexion | conçu |
| T-EDI-6 | MUST | en partie | fenêtres natives détachables, redessin à la demande, rien au repos ; disposition en réglages de l'éditeur au pas 5, écrits en Global par défaut (sur ce poste, pour tous les projets ; jamais dans le projet versionné) | mesuré ici |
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
| Une région de changements bornée en rectangles, la paire réunie qui ajoute le moins de pixels au-delà de la borne | [Slint, `partial_renderer.rs`, `DirtyRegion::add_box`](https://docs.rs/crate/i-slint-core/latest/source/partial_renderer.rs) (lu le 2026-12-11) ; [wlroots, `wlr_damage_ring.c`](https://gitlab.freedesktop.org/wlroots/wlroots) (lu le 2026-12-11) | deux changements éloignés envoient deux rectangles, jamais presque tout l'écran | oui (pas 1, amendement 11) | `bench/editeur-interface-locale` |
| L'âge d'un tampon : réparer une image gardée par les régions changées depuis qu'elle l'a été | [Khronos, `EGL_EXT_buffer_age`](https://registry.khronos.org/EGL/extensions/EXT/EGL_EXT_buffer_age.txt) (lu le 2026-12-11) | n'envoyer que ce que l'image de sortie ne tient pas encore | oui (pas 1, le registre des images) | `bench/editeur-interface-locale` |
| Rendu partiel sous Metal : le rectangle changé rendu à part, copié par la carte dans l'image de l'écran | [Flutter Impeller, `surface_mtl.mm`](https://github.com/flutter/flutter) (lu le 2026-12-11) | confirme la copie par la carte des seuls rectangles | oui (pas 1) | `bench/editeur-interface-locale` |
| Une couche gardée réduit fortement un écran immobile redessiné (une branche de GPUI annonce 3,31 ms → 0,19 ms pour 60 panneaux) | [gpui-fast](https://raw.githubusercontent.com/longbridge/gpui-fast/main/README.md) (chiffres de l'auteur, non vérifiés) | confirme la couche gardée et la repeinte par panneau | oui (pas 1 : par panneau) | `bench/editeur-interface-locale` |
| Éditeur redessiné seulement quand quelque chose change, mode continu en réglage (Godot) | [docs Godot](https://docs.godotengine.org/en/stable/tutorials/troubleshooting.html) | déjà fait ; Godot garde un réglage « mise à jour continue », que nous gardons en mode de mesure seulement (`--spin`) | déjà fait | `at_rest_no_image_is_asked` |
| Le menu du clic droit du système depuis Rust : `muda` l'offre sous macOS et Windows, mais par `ContextMenu::show_context_menu_for_nsview` et `show_context_menu_for_hwnd`, des fonctions `unsafe` qui prennent un pointeur brut vers la vue | [docs.rs, `muda` 0.17.1, trait `ContextMenu` (cible `aarch64-apple-darwin`)](https://docs.rs/muda/0.17.1/aarch64-apple-darwin/muda/trait.ContextMenu.html) (lu le 2026-12-03) ; le source de la version employée, `muda` 0.21.2, `src/context_menu.rs` l. 30 et 121 (lu dans le cache local le 2026-12-03 ; la dernière version publiée est 0.22.0) | le menu du système, comme DEC-275 (1) le veut | non dans l'éditeur (aucun `unsafe` hors d'une crate-frontière, DEC-083) : le menu passe par `system_ui` (`fenetre-menu-natif`, sa frontière et son dossier), pas 8b | essai de `fenetre-menu-natif` |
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
| `editor.edit.undo`, `.redo`, `editor.history.clear` | — | le pas joué | annule, rétablit ; vide l'historique (grisée et dit pourquoi s'il est vide) | `clear` : oui, classe `destroy`, accord demandé, « ne peut pas être annulée » avant et après | idem |
| `editor.camera.move`, `.restore`, `editor.camera_target.set`, `.set_chosen` | angles, distance ; entité | — | place la caméra, cadre une entité | non | — |
| `editor.tool.set` | outil | — | prend un outil de la vue | non | — |
| `editor.panel.set`, `.open`, `.move`, `editor.panel_rail.set`, `editor.layout.restore` | panneau, place, ouvert | — | ouvre, ferme, déplace, détache un panneau ; rend la disposition d'origine | `layout.restore` : perd la disposition, confirmée | (pas 3) `editor.layout.changed` |
| `editor.window.set`, `editor.settings.open`, `.close`, `editor.view_maximized.set`, `editor.fullscreen.set` | fenêtre, ouverte | — | ouvre, ferme une fenêtre de l'éditeur ; agrandit la vue ; plein écran du système | non | — |
| `editor.scroll.move`, `editor.folder.set`, `editor.folder_branch.set`, `editor.sort.set`, `editor.filter.set`, `editor.scene_root.set`, `editor.scene_part.set` | panneau, valeur | — | ce que montrent les panneaux | non | — |
| `editor.log.clear`, `editor.log_filter.set`, `editor.readout.set` | — ; filtre ; façon de compter | — | le journal, le compteur | `log.clear` : non (le journal n'est pas un document) | — |
| `editor.setting.set`, `.clear` | nom, valeur, cadre | — | écrit un réglage du moteur (aujourd'hui la séance) ; **retirées au lot L1 d'`editeur-reglages.md`**, la fenêtre n'appelant plus que `setting.*` dans la cible choisie (demande E) | non | `setting.changed` (du registre) |
| `editor.module.set` | module, allumé | — | la fenêtre Modules | non | `module.*` (du moteur, quand branché) |
| `editor.swarm.add`, `.remove`, `editor.world.pause`, `.resume` | — | — | la nuée de la vue provisoire ; retirées au pas 10 avec elle | non | — |
| `editor.unbuilt.list` | — | les lignes grisées et ce qu'elles attendent | lecture | non | — |
| `editor.app.close` | — | — | quitte (demande d'enregistrer quand un document le demandera) | oui quand du travail serait perdu | — |
| `editor.document.open`, `.choose`, `.close` (pas 2) | document ; onglet | — | ouvre un document (l'accueil, la carte d'un récent, `Fichier › Documents récents`), choisit ou ferme son onglet | `close` : non tant qu'aucun document ne s'enregistre ; ensuite oui, confirmée par l'alerte quand du travail serait perdu | (pas 3) `editor.document.changed` |
| `editor.layout.size.set` (pas 2) | poignée, position | — | règle une largeur de colonne ou un partage de moitiés, un appel par image pendant le geste | non | (pas 3) `editor.layout.changed` |
| `editor.fold.set` (pas 2) | panneau, section, ouverte | — | replie ou rouvre une section (propriétés, famille des récents de l'accueil, groupe de la bibliothèque) | non | — |
| `editor.view_tool.set` (pas 2) | liste de la barre de la vue, valeur | — | ce qu'une liste d'une barre d'outils de la vue garde (le pas de la grille, et les autres choix qu'elle tient) | non | — |
| `editor.files_view.set` (pas 2) | grille ou liste | — | la façon dont le panneau des fichiers montre ses fichiers | non | — |
| `editor.collection.create` (pas 2) | nom | la collection | une collection neuve dans la colonne des dossiers | non | — |
| `editor.field.choose` (pas 2) | champ, valeur | — | la valeur d'un champ d'asset ou d'une liste d'un formulaire qui ne porte pas de réglage du moteur (données d'exemple aujourd'hui) | non | — |
| `editor.project.open` (pas 2) | dossier ; `opened` (la fenêtre seule, une fois le dossier lu ; amendement 16) | — | ouvre un dossier de projet (la boîte du système, ou un récent) et l'inscrit parmi les récents | non | (pas 3) `editor.project.changed` |
| `editor.recent_project.remove` (pas 2, amendement 16) | dossier | — | retire un projet des récents ; la fenêtre l'appelle pour un récent dont le dossier n'existe plus | non | — |
| `editor.scroll.move` étendu (pas 2) | panneau, lignes | — | le défilement de **tout** panneau, plus seulement de l'arbre de la scène | non | — |
| `editor.settings.open` étendu (pas 2 ; une seule extension, `editeur-reglages.md` §9 la reprend sans la changer) | `page?`, `search?`, `name?`, `in_place` (la fenêtre reste où elle est : ce qu'elle demande pour elle-même ; amendement 16) | — | ouvre la fenêtre Réglages sur une page, avec une recherche, ou sur la ligne d'un réglage nommé (sa page, défilée jusqu'à elle, le focus dessus ; EX-25) ; dès L4 d'`editeur-reglages.md`, `page` nomme une page tirée du schéma | non | — |
| `editor.camera.move_head` (amendement 1, point 3) | `across`, `up` (radians, ±2π au plus par appel), `forward` (mètres, ±`editor.camera.travel_most_m`) | — | tourne la tête de la caméra là où elle est, puis la fait marcher au ras du sol dans le sens où elle regarde (en arrière si négatif) ; ce qu'elle regarde suit ; refusée au-delà de la valeur courante d'`editor.camera.travel_most_m` (`editor.too_far`, la plage dite) | non | — |
| `editor.camera.step` (amendement 1, point 3) | `forward`, `right`, `rise` (chacun de -1 à 1), `metres` (±`editor.camera.travel_most_m`) | — | un pas de vol : `metres` le long de la somme des directions données ; refusée sans direction (`editor.no_way`, les trois nulles) ; refusée au-delà de la valeur courante d'`editor.camera.travel_most_m` (`editor.too_far`, la plage dite) | non | — |
| `editor.camera.move_across` (amendement 1, point 3) | `right`, `up` (mètres, ±`editor.camera.travel_most_m`) | — | fait glisser la caméra dans le plan de sa vue, sans la tourner ; refusée au-delà de la valeur courante d'`editor.camera.travel_most_m` (`editor.too_far`, la plage dite) | non | — |
| `editor.camera_speed.set` (amendement 1, point 3) | `speed` (mètres par seconde, dans les bornes d'`editor.navigation.fly_speed`) | — | la vitesse de vol et de marche de la caméra (la liste « Vitesse » de la barre de la vue l'appelle) | non | — |
| `editor.visibility.set_chosen` (amendement 1, point 3) | `on` | — | montre ou masque l'entité choisie, comme `editor.visibility.set` ; refusée sans entité choisie (`editor.none_chosen`), pendant une fabrication (`editor.making`), entité disparue (`editor.gone`) | non | (pas 3) `editor.scene.changed` |
| `editor.history_step.set` (amendement 1, point 3) | `row` (0 : le plus ancien état que l'historique atteint ; puis une ligne par édition) | — | revient ou avance jusqu'à ce pas de l'historique du document devant, autant d'annulations ou de rétablissements, chacun joué comme `editor.edit.undo` ou `.redo` ; refusée quand le document devant ne tient pas d'historique (`editor.no_history`), pendant une fabrication (`editor.making`), pour une ligne qui n'existe pas (`editor.unknown`), entité disparue d'un pas rejoué (`editor.gone`) | non (chaque pas reste annulable) | (pas 3) `editor.scene.changed` |
| `editor.shortcut.set` (manquait au tableau, déjà dans le code avant la finition ; amendement 1, point 3) | `action` (son numéro à la page des raccourcis, stable : une action ajoutée vient à la fin, `command.rs` ; il devient un nom au pas 2, PIL-1), `slot` (0 ou 1), `keys` (écrites comme la page les écrit ; vide : aucune), `default` | — | donne une combinaison à un emplacement d'un raccourci, le vide, ou lui rend son défaut ; refusée (`editor.bad_keys`) pour des touches qu'une ligne des menus du système garde, pour une combinaison donnée avec `default`, et pour une direction du vol qui n'est pas une touche seule (point 2) | non | — |

**Les gestes encore sans commande** (B2 de la conformité ; lus dans le code à la tête `41b918d7`). Chacun
change ce que l'éditeur garde sans passer par le registre, et reçoit sa commande au pas 2. **L'inventaire
complet, relu au départ du pas 2, est au point 1 de l'amendement 16 ; il remplace ce tableau et fait foi.**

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
| ouvrir un dossier de projet ; les projets récents | aucun geste à `2448fe18f` (l'inventaire du pas 2, amendement 16, point 1, ligne 16, le dit : `take_files` et `take_project` n'existaient plus) | `editor.project.open` |
| faire défiler un panneau autre que l'arbre de la scène | les listes et tables de chaque panneau | `editor.scroll.move` (le panneau en argument) |
| la page et la recherche de la fenêtre Réglages | `config.rs` | `editor.settings.open` (`page`, `search` ; et `name`, EX-25), accordé avec `editeur-reglages.md` |
| **la remise en place d'un geste abandonné au début de la fabrication d'un monde** : la position tirée dans son champ, l'entité tirée par une poignée de la vue, la couleur tirée dans le sélecteur ; écrite directement sur le monde, sans commande, sans pas d'annulation, sans ligne de journal (amendement 1, point 1) | `app.rs` `give_up_edits`, `GivenUp::put_back` (`swarm.place`, `swarm.paint`) | **aucune au pas 2** : la seule écriture sur le monde hors d'une commande, gardée par décision du conducteur (DEC-090, DEC-277) ; l'essai `every_gesture_of_the_self_test_is_a_command_in_the_calls_log` la nomme comme seule exception admise et rougit sur toute autre ; levée au pas 6, où le geste est une transaction ouverte du moteur que le début de la fabrication annule |

**Ce qui n'est pas une action** (et ne reçoit pas de commande) : l'état d'un geste en cours — le survol,
le focus, une liste ouverte, les touches tapées dans un champ avant validation, la poignée tenue. Le
résultat du geste, lui, est une commande. **L'inventaire est complet au départ du pas 2** : le lot relit
chaque `Hit`, chaque intention rendue par un composant, chaque ligne de menu, chaque touche et chaque
événement de fenêtre, et l'écrit dans ce tableau par amendement avant de coder ; ce qui manque ici y
entre. **Ce qui le garde ensuite** : (1) les données que l'éditeur garde (session, documents, disposition,
choix des panneaux) ne s'écrivent que dans l'application d'une commande (un module dont seuls les
gestionnaires de commandes ont l'accès en écriture) ; (2) l'essai
`every_gesture_of_the_self_test_is_a_command_in_the_calls_log` joue chaque geste de l'auto-essai et
rougit si une donnée gardée change sans qu'un appel figure au journal des appels ; (3) la parité du pas 3.

**Ce que le pas 3 ajoute** (EX-6, EX-25, règle 09), lectures sans effet : `editor.state.get` (sélection,
outil, document, mode du compteur, la fenêtre Réglages ouverte, sa page et sa ligne), `editor.window.list` (fenêtres, place, taille, écran, état),
`editor.layout.get` et `editor.layout.apply`, `editor.history.list` (titres, taille, ce qui n'est pas
annulable et pourquoi), `editor.capture` (l'image d'une fenêtre ou de la vue, sans fenêtre comprise) et
`editor.session.export` (la session en script de commandes rejouable, PIL-8). Les commandes du calibreur
(`editor.calibrator.*`) sont celles de `mires.md` A1.6 sous ce préfixe. **Rien n'est accessible par la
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
« Préférences » du web où la fenêtre Réglages le range (`editeur-reglages.md` §3.6). Chaque défaut est
gardé tel quel (il vient de la charte du web ou d'un choix du mainteneur) ; la table donne les principaux,
les autres suivent la même forme par famille.

**Leurs sources** (le choix du mainteneur du 2026-12-03 : les préférences de l'éditeur « En global »,
`editeur-reglages.md` §3.4) : la colonne « Portée » dit **utilisateur** (les préférences de la personne)
ou **poste** (ce qui dépend de la machine) ; leurs sources sont, pour toutes, **Global** (`all_projects`,
dès la demande A d'`editeur-reglages.md` codée : la règle par défaut de la macro la donne à `editor.*` et
`controls.look.*`), **joueur** (le fichier du joueur de ce projet, hors du projet : un projet qui en
change un pour lui) et **séance** ; jamais le projet versionné (T-EDI-6). D'ici la demande A, joueur et
séance seulement.

| Réglage | Type | Défaut, et d'où il vient | Bornes | Unité | Portée | Prise d'effet | Valeur par niveau de rendu |
|---------|------|--------------------------|--------|-------|--------|:---:|----------------------------|
| `editor.history.depth` | entier | 64 (choix de l'éditeur, `--history`) ; remplacé au pas 6 par le budget de `commandes.md` | 1 à 100 000 | pas | utilisateur | immédiat | — |
| `editor.readout.period_ms` | décimal | 200 (mainteneur, écart voulu 9) | 50 à 2 000 | ms | utilisateur | immédiat | — |
| `editor.readout.per_image` | booléen | vrai (mainteneur, écart voulu 9) | — | — | utilisateur | immédiat | — |
| `editor.tooltip.delay_ms` | entier | 1 000 (DEC-287, choix du mainteneur, qui suit la charte §4.14 ; `theme.rs` `TOOLTIP_DELAY` ; plus de mesure à refaire : amendement 1 point 4) ; devient `ui.tooltip.delay_ms` au passage à `t3dd_ui` (un nom, jamais deux) ; sans effet avec la bulle du système (REG-14), sauf pour la bulle à courbes du compteur | 0 à 5 000 | ms | utilisateur | immédiat | — |
| `editor.tooltip.host` | choix : `system`, `own` | **`own` partout d'ici le temps des bulles du pas 8b** (réponse du mainteneur du 2026-12-03, « Les garder en attendant » : nos bulles gardées sous macOS et Windows en attendant celles du système) ; ce temps passe le défaut à `system` sous macOS et Windows, `own` restant sous Linux (DEC-276 (2) ; lu du système au démarrage) ; avec `system` choisi avant ce temps, aucune bulle n'est montrée (la capacité bloquée et dite), sauf la bulle à courbes du compteur, toujours la nôtre ; au pas 8b, `system` ouvre la bulle du système ; devient `ui.tooltip.host` au passage à `t3dd_ui` (un nom, jamais deux) | — | — | utilisateur | immédiat | — |
| `editor.click.slop_px` | décimal | 4 | 0 à 32 | pixel | utilisateur | immédiat | — |
| `editor.wheel.points_per_step` | décimal | 40 | 1 à 400 | point | utilisateur | immédiat | — |
| `editor.window.default_size_pt` | couple | 1440 × 900 (ouverture non agrandie) | 640 à 16 384 | point | utilisateur | rechargement | — |
| `editor.window.open_maximized` | booléen | vrai (mainteneur, suite 35) | — | — | utilisateur | rechargement | — |
| `editor.language` | texte | la langue du système | les quinze langues | — | utilisateur | immédiat | — |
| `editor.region` | texte | la région du système (EX-40, spec §18.16) | régions connues | — | utilisateur | immédiat | — |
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
| `editor.navigation.boost_key` | choix : `shift`, `alt` (Option sous macOS) | `shift`, l'une ou l'autre touche Maj (le web : Maj gauche seule ; ici les deux, la seconde n'ayant pas d'autre usage pendant un vol) ; `control` et la touche ⌘ / Windows sont exclues : le vol n'est jamais pris avec elles (point 2 (a)) ; amendement 1, point 2 | — | — | utilisateur | immédiat | — |
| `editor.navigation.orbit_turn_per_height` | décimal | 2π : un tour pour un glissé de toute la hauteur de la vue (le web, `engine/navigationMath.ts` `ORBIT_TURN_PER_HEIGHT` ; `theme.rs`) | 0,1 à 8π (choix de l'architecte) | rad | utilisateur | immédiat | — |
| `editor.navigation.look_turn_per_point` | décimal | 0,005 (le web, `LOOK_SENSITIVITY` ; `theme.rs` `LOOK_TURN_PER_POINT`) | 0,0001 à 0,1 (choix de l'architecte) | rad par point | utilisateur | immédiat | — |
| `editor.navigation.walk_seconds_per_point` | décimal | 0,01 : cent points glissés marchent une seconde de vol (le web, `WALK_SECONDS_PER_PIXEL` ; `theme.rs`) | 0,001 à 1 (choix de l'architecte) | s par point | utilisateur | immédiat | — |
| `editor.navigation.dolly_points_per_step` | décimal | 60 (le web, `DRAG_PIXELS` ; `theme.rs` `DOLLY_POINTS_PER_STEP`) | 1 à 1 000 (choix de l'architecte) | point | utilisateur | immédiat | — |
| `editor.navigation.fly_step_most_ms` | entier | 100 : une image en retard ne jette pas la caméra au loin (le web, `engine/navigation.ts`, le pas borné à 0,1 s ; `theme.rs` `FLY_STEP_MOST`) | 1 à 1 000 (choix de l'architecte) | ms | utilisateur | immédiat | — |
| `editor.camera.travel_most_m` | décimal | 1 000 000 : plus loin que tout monde de l'aperçu n'est large (choix de l'aperçu, `theme.rs` `CAMERA_TRAVEL_MOST`) ; la borne de chaque argument de distance des commandes de caméra ; le schéma des arguments porte la borne haute du réglage (10⁹), et une distance au-delà de sa valeur courante est refusée à l'application (`editor.too_far`, la plage dite) | 1 à 10⁹ | m | utilisateur | immédiat | — |
| `editor.chart.column_most` | décimal | 8 192 (amendement 16 : deux fois l'écran le plus large lu, 4 096 points) ; lu jamais sous `editor.chart.column_least` | 0 à 65 536 | point | utilisateur | immédiat | — |
| `editor.recent_projects_most` | entier | 16 (amendement 16 : plus que les cartes du choix du projet n'en montrent) ; au-delà, le plus ancien est oublié | 1 à 256 | projet | utilisateur | immédiat | — |
| `editor.collections_most` | entier | 256 (amendement 16 : bien plus qu'une colonne de dossiers n'en montre) ; au-delà, `editor.collection.create` refuse (`editor.full`) | 1 à 4 096 | collection | utilisateur | immédiat | — |
| `editor.scroll_unknown_most` | décimal | 10 000 (amendement 16 : bien au-delà du plus long panneau de lignes) : le plus bas qu'une place défile tant que sa fin n'est pas connue | 16 à 1 000 000 | ligne de la molette | utilisateur | immédiat | — |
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
| la fenêtre Réglages | fenêtre du système ; son design : `editeur-reglages.md` (§3.7) | `t3dd_editor` | entrée (E2) ; appliquer aussitôt au lot `calibreur`, temps 0 ; ensuite les lots d'`editeur-reglages.md`, dans la file du §14.2 | `setting.*` (dès L1 d'`editeur-reglages.md` ; d'ici là `editor.setting.*`), `editor.settings.*` |
| le calibreur de mires | onglet de document, volets, sous-menu `Outils › Débogage` | `t3dd_editor` | lot `calibreur` (temps 0 à 4) | `editor.calibrator.*`, `test_scenes.*`, `setting.*` |
| le panneau de chaque système à venir | panneau, lignes d'inspecteur, outil de la vue | `t3dd_editor` (ou la crate du système, par un point d'accroche) | le lot de ce système ; le point d'accroche au pas 11 | celles du système |

## 10. Stack et dépendances

Aucune dépendance neuve dans ce que l'éditeur livre : toutes sont celles que l'éditeur emploie déjà,
déplacées dans `[workspace.dependencies]` au lot d'entrée, avec les mêmes options. Ses essais en
prennent une de plus, déjà clé de l'espace de travail : `rustix`, sous macOS seulement (amendement 10,
brouillon). Une seule chose change : le texte
(Parley, donc Fontique) est tiré **sur toutes les cibles** dès E1 (§3.2), et Fontique tire alors, sous
Linux, `yeslogic-fontconfig-sys` 6.0.2 (MIT ; la bibliothèque Fontconfig du système, liée), sous Windows
`windows` et `windows-core` 0.62.2 (MIT OR Apache-2.0), sous Android `roxmltree` 0.21.2 (MIT OR
Apache-2.0) : tous déjà dans le cache de la machine (lu le 2026-12-03), aucun téléchargement ; `cargo
deny` (qui lit toutes les cibles, `deny.toml`) les contrôle au lot. L'option `fontconfig-dlopen` de
Fontique (charger Fontconfig au lancement plutôt qu'à la construction) est essayée en CI au lot E1 et
retenue si la construction sous Linux le demande.

| Besoin du moteur (et le chantier où il arrive) | Candidate retenue | Autre candidate | Si cela manque : ce que coûte de le compléter |
|-----------------------------------------------|-------------------|-----------------|-----------------------------------------------|
| menus du système sur les trois systèmes (P3b) | `muda` : offert sous macOS et Windows, GTK sous Linux, pour la barre de menus | écrire le pont nous-mêmes (`presentation.md`, demande 23) : `fenetre-menu-natif` | le service `system_ui` remplace `muda` au pas 8b, sans changer la table des menus ; `muda` sort alors de l'éditeur |
| menu du clic droit du système | le service `system_ui` (`fenetre-menu-natif`, `ContextMenuRequest`), pas 8b | `muda` : son menu du clic droit demande un appel `unsafe` (§8, « État de l'art »), interdit dans l'éditeur | le nôtre dans une fenêtre sans cadre d'ici le pas 8b (écart à DEC-275 (1), §13.1) |
| alertes et boîtes de fichiers du système (P3b) | `rfd` : offert sur les trois, portail sous Linux ; puis le service `system_ui` (`fenetre-alertes-notifications`, `fenetre-boites-fichiers`) au pas 8b | écrire chaque appel : absent | une boîte à nous dans une fenêtre du système là où le système manque |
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
| `yeslogic-fontconfig-sys` (tiré par Fontique sous Linux, dès E1) | 6.0.2 | celles de Fontique (`fontconfig-dlopen` selon l'essai de E1) | MIT | lie la bibliothèque Fontconfig du système (licence permissive de type MIT), comme `libudev` admise par DEC-251 pour une bibliothèque du système | admise ; contrôlée par `cargo deny` au lot |
| `windows`, `windows-core` (tirés par Fontique sous Windows, dès E1) | 0.62.2 | `Win32_Graphics_DirectWrite` | MIT OR Apache-2.0 | dans la liste blanche | admise ; contrôlée par `cargo deny` au lot |
| `roxmltree` (tiré par Fontique sous Android) | 0.21.2 | celles de Fontique | MIT OR Apache-2.0 | — | admise |
| `allocation-counter` (essais seulement) | celle de l'espace de travail | — | dans la liste blanche (déjà admise) | — | admise |
| `rustix` (essais seulement, sous macOS ; amendement 10) | 1.1.6 | celles de l'espace de travail, sans défaut : `thread`, `std`, `time` | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | sous macOS, `errno` 0.3.15 et `libc` 0.2.191 (MIT OR Apache-2.0), `bitflags` 2.13.2 (MIT OR Apache-2.0) ; tous déjà dans le graphe (`t3dd_frame`, `t3dd_tasks`, `t3dd_topology`) | admise |

### Frontières non Rust

Aucune. L'éditeur n'a aucun `unsafe` (`#![forbid(unsafe_code)]` hérité des lints de l'espace de travail) :
tout ce qui touche au système passe par `t3dd_metal_bridge` (crate-frontière déjà inscrite) et par des
bibliothèques à interface sûre. Bibliothèques tierces qui contiennent du `unsafe` : `winit`, `muda`,
`rfd`, `objc2-foundation` (appels au système, très employées, la première déjà choisie par
`presentation.md`) ; Parley, Skrifa (lecture de polices, projets de Linebender et de Google Fonts,
essayés à grande échelle) ; pour les essais seulement, `rustix` (appels au système, sa lecture de
l'horloge d'un fil derrière une interface sûre ; amendement 10).

## 11. Alternatives rejetées

| Alternative | Pourquoi elle était envisageable | Pourquoi elle est rejetée |
|-------------|----------------------------------|---------------------------|
| Refaire les composants dans `t3dd_ui` puis retirer ceux de l'éditeur | c'était le plan d'`interface-de-jeu.md` §3.16 quand l'éditeur devait être jeté | deux écritures de chaque champ pendant toute la transition (DEC-265) ; jette du code relu (DEC-276 (1), décision du 2026-12-03) ; le contrat de `t3dd_ui` vient de ces composants |
| Garder l'éditeur sur son interface pour toujours, `t3dd_ui` pour les jeux seulement | aucun passage à faire | DEC-040 (l'éditeur sur notre système d'interface) ; deux systèmes d'interface à tenir ; l'éditeur resterait dessiné par le processeur |
| Faire entrer E1 par `git mv` sur la branche de l'éditeur, puis fusionner cette branche | l'historique des composants garde ses commits | la branche porte tout `examples/p2-apercu`, parties 3, 6 et 7 non relues comprises : la fusionner pour E1 ferait entrer du code non relu (DEC-078) ; E1 entre par un commit qui ajoute la crate, son message cite le commit d'origine, et l'historique entre avec E2 (§14.1) |
| Garder nos menus du clic droit et nos bulles pour toujours | même allure que le web, rien à attendre | DEC-275 (1) et DEC-276 (2) choisissent ceux du système ; seuls la bulle à courbes du compteur (que le système ne dessine pas) et Linux (qui n'en a pas) gardent les nôtres |
| Éteindre nos bulles sous macOS et Windows d'ici le pas 8b (la conséquence écrite de DEC-276, « aucune bulle sur Mac tant que la pièce du moteur n'existe pas ») | la règle écrite telle quelle ; aucune bulle qui ne soit pas celle du système | le mainteneur l'a levée le 2026-12-03 (« Les garder en attendant ») : il lit nos bulles et les fait corriger depuis le 2026-12-01, l'attente du pas 8b est longue (après le premier chantier, DEC-276 (6)), et un bouton qui n'a qu'une icône ne dirait plus son nom au survol |
| Ouvrir le menu du clic droit du système dès maintenant par `muda` | `muda` est déjà une dépendance | l'appel est `unsafe` (pointeur brut vers la vue) : interdit hors d'une crate-frontière (DEC-083) ; le service `system_ui` a sa frontière et son dossier |
| Repousser les valeurs en dur au pas 5 | l'entrée ne serait qu'un déplacement | sous `crates/`, `hardcoded` et `settings-coverage` refusent le lot d'entrée, et DEC-236 exclut toute liste de refus ou tout avertissement provisoire |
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
| cadence en plein écran (règle d'or, DEC-285) et C-6 | 10 s de caméra tirée, à la définition lue de l'écran (4112×2658 ici), panneaux ouverts | pas 1 : `--spin` et le journal des images, machine au calme ; pas 3b : mire `editor-cadence` (lot `editeur-cadence`), sous la charge de la mire | C-6 : écart-type du temps entre deux images présentées < 0,5 ms ; 1 % les plus lents ≥ 90 % de la moyenne ; et aucun écart au-delà de 1,5 période |
| coût d'un changement local d'interface | un survol, un champ tapé, en plein écran : temps de l'image et octets envoyés à la carte | `bench/editeur-interface-locale` (pas 1) | octets envoyés proportionnels aux rectangles changés, jamais l'image entière ; image d'interface seule sous 2 ms ici (proposé, à confirmer par la mesure) |
| une vue qui bouge ne repeint aucun panneau | part « interface » de chaque image de vue | journal des images (`--events-log`) ; essai `hovers_of_the_interface_alone_never_show_a_rate_and_a_rest_before_an_image_is_not_its_time` | aucune repeinte de la couche pendant 10 s de caméra |
| zones de profilage (règle 07) | la couche, la vue, chaque bande, la copie, la présentation | `t3dd_profiling` (pas 1) ; une capture du profileur publiée avec la mesure de cadence | chaque zone présente ; éteintes, aucun coût (essai d'allocation inchangé) |
| coût de l'éditeur sur la vue (DEC-039) | la même scène, rendue seule puis dans l'éditeur | `bench/editeur-vue-3d` (pas 10) | écart dans le bruit |
| C-2 zéro allocation | les essais d'allocation existants : `the_view_is_drawn_again_with_no_allocation`, `text_icons_and_controls_already_drawn_draw_again_without_allocating`, `the_composed_components_draw_again_without_allocating`, `a_thousand_readouts_that_change_draw_without_allocating`, `rows_taken_around_a_hole_leave_it_and_allocate_nothing` et les vingt autres ; au pas 1b, l'essai neuf `a_camera_drag_allocates_nothing_per_image` (un geste continu ne rend plus d'allocation par image, ni par le registre ni par le journal) | essais de `t3dd_controls` et `t3dd_editor` | 0 |
| C-8 couverture de commande | chaque bouton, menu, raccourci, geste relié à une commande ; chaque commande atteinte par le terminal, MCP et UTCP | essai neuf `every_gesture_of_the_self_test_is_a_command_in_the_calls_log` et la garde des données gardées (pas 2) ; parité (pas 3) | 100 % |
| C-9 couverture des réglages | chaque valeur de l'éditeur déclarée | `hardcoded` et `settings-coverage`, verts dès E1 (composants) et E2 (éditeur) ; la disposition au pas 5 | 100 %, les constantes du tableau du §9 seules exceptées |
| C-1 build incrémental | une ligne changée dans un panneau, puis dans un composant | `bench/temps-de-build` étendu (lot d'entrée) | publié ; le panneau ne recompile pas `t3dd_controls` |
| ce que pèsent les crates (DEC-101) | taille du code compilé de `t3dd_controls` et de `t3dd_editor`, en version de sortie | `bench/temps-de-build` (lots E1, E2) | publié |
| composants sur toutes les plateformes (DEC-142) | `cargo test -p t3dd_controls` | CI sur macOS, Linux et Windows (lot E1) | vert sur les trois ; les seuls essais liés à macOS listés avec leur raison |
| aucun générique public | la surface publique de `t3dd_controls` | relecture du lot E1, ou `cargo public-api` s'il est dans le cache | aucun paramètre générique ni `impl Trait` dans une signature publique |
| bulles sous macOS d'ici le pas 8b (réponse du mainteneur du 2026-12-03) | survol de chaque contrôle qui porte une bulle, sous macOS, avec le défaut ; puis la bulle à courbes du compteur ; puis les mêmes survols avec `editor.tooltip.host = system` | essais neufs `own_tooltips_under_macos_by_default_until_the_system_ones` (faute posée : le défaut `system` avant le temps des bulles du pas 8b, aucune bulle ne s'ouvre) et `the_system_host_before_its_service_shows_only_the_readout_curves` (faute posée : avec `system` choisi, une de nos bulles s'ouvre, ou la capacité n'est pas dite bloquée) (lot E2) | avec le défaut, nos bulles ouvertes, celle du compteur comprise ; avec `system`, aucune de nos bulles, sauf celle du compteur, et la capacité dite bloquée |
| alerte sans arrêt | images présentées pendant qu'une alerte est ouverte | essai neuf `images_go_on_while_an_alert_is_open` (lot d'entrée E2) | au moins une image par période demandée |
| module au choix (DEC-101) | `t3dd_controls` pris, aucun composant affiché | essai neuf `controls_taken_and_unused_cost_nothing` (lot E1) | aucun fil, aucune allocation |
| services du système (pas 8a, 8b) | les boutons, menus, menu du clic droit, alertes, boîtes, bulles et notifications par `system_ui` | l'essai en fenêtre de `presentation.md` 15.9 (boutons), les essais de 14.4 à 14.7 ; l'essai neuf `no_second_writing_of_a_service_of_the_system` (aucun appel de `muda`, `rfd`, ni d'adaptateur des boutons dans l'éditeur après le temps qui le remplace) | verts ; une passe à la main ne remplace aucun essai |

**Ce qui est gardé** : les 627 essais de l'éditeur passent tels quels dans leurs crates (ceux des
composants qui lisent les mots de `labels.rs` ou les données d'exemple prennent des mots d'essai à eux,
au lot E1). L'auto-essai (`cargo run --release -p t3dd_editor --features self-test -- --self-test`, amendement 16 point 10) reste l'essai en fenêtre ; il passe aux commandes
`ui.input.simulate` et `editor.capture` au pas 4. Toute mesure de cadence se fait **en plein écran, à la
définition de l'écran**, machine au calme, sa charge écrite avec le chiffre (mémoire du mainteneur, « la
règle c'est de mesurer en full screen »).

## 13. Écarts, risques, questions ouvertes

### 13.1 Écarts au brief et aux règles, et quand ils se ferment

| Écart | Règle | Se ferme au |
|-------|-------|-------------|
| des identifiants du code tiennent leur nom de l'éditeur étudié (`ActorsSelected`, `MenuActor`, `MenuPilot`, les panneaux `outliner` et `details`…, §3.2) | DEC-018, DEC-081, « Nos noms, partout » | lot E0 (avant tout déplacement) |
| ouvrir, choisir, fermer un document, tirer une poignée, et le reste de l'inventaire du §9 ne passent par aucune commande | règle 09, PIL-3 | pas 2 |
| les valeurs de l'éditeur sont des constantes, des nombres dans les expressions et des arguments | règle 10, DEC-236 | lots E1 et E2 (déclarées à l'entrée, l'étape `hardcoded` verte) ; la disposition au pas 5 |
| des génériques et des `impl Trait` dans l'API publique des composants | règle 07, D14 | lot E1 |
| chemins de polices de macOS ; texte et composants sous macOS seul | DEC-148, DEC-142 | lot E1 (composants) ; E2 (`args.rs`, essais de l'éditeur) |
| l'éditeur lie l'outil `t3dd_project` | `core.md` §3.2 (validé) | lot E2 (les lignes du projet attendent la demande à `core.md`, §13.5) |
| un geste continu alloue à chaque appel (la boîte des arguments, l'enveloppe, la copie JSON des arguments pour le journal de la séance, la boîte de la réponse, la ligne du journal des événements) | D4, C-2 | pas 1 (un appel par image, le journal en anneau) ; pas 1b (zéro, après la demande à `commandes.md`) |
| entre L1 d'`editeur-reglages.md` et le pas 3, deux registres de commandes dans le processus (celui de l'éditeur pour `editor.*`, celui de l'hôte pour `setting.*`), aucun ouvert au dehors | T-PIL-1, DEC-072 | pas 3 (demande C tenue : `editor.*` dans le registre de l'hôte) |
| aucune zone de profilage (couche, vue, bandes, copie, présentation) | règle 07, « Instrumentation » | pas 1 |
| quatre images en vol | T-LAT-2 | pas 1 si sa mesure le permet, au plus tard pas 9 (§8) |
| les fenêtres autres que la principale (réglages, fenêtres de l'éditeur, panneaux détachés, surfaces) envoient encore leur image entière à chaque image ; le présentateur commun est prêt pour leurs rectangles (`Presenter::present_changed`) | §6, « Ce qui coûte trop » ; amendement 11, point 1 | pas 9 `editeur-affichage`, qui possède `panes.rs` et le présentateur (§14.2) |
| le chemin Metal 3 forcé | T-GPU-2 | pas 9 (§8) |
| les commandes ne s'ouvrent pas encore au terminal, à MCP, à UTCP | règle 09, T-PIL-3 | pas 3 |
| pas de mode sans fenêtre | EX-7, T-PIL-2 | pas 4 |
| l'historique est celui de l'éditeur, sans budget en octets ni historique par document | EX-4, EX-8, EX-10, T-EDI-4 | pas 6 |
| la disposition dans un fichier propre, pas en réglages ; la place des fenêtres non retenue | T-EDI-6, EX-22 | pas 5 (en Global) |
| les bulles sont les nôtres alors que DEC-276 (2) choisit celles du système sous macOS et Windows | DEC-276 (2) | **réponse du mainteneur du 2026-12-03** (« Les garder en attendant ») : nos bulles gardées sous macOS et Windows d'ici le service du système, la bulle à courbes du compteur comprise (écart voulu 9 (b)) ; l'écart reste ouvert jusqu'au pas 8b, temps des bulles (lot `fenetre-bulles-systeme` fusionné), qui passe le défaut d'`editor.tooltip.host` à `system` : celles du système |
| les menus du clic droit sont dessinés par l'éditeur | DEC-275 (1) | pas 8b, temps du menu (lot `fenetre-menu-natif` fusionné) ; sous Linux, le nôtre reste (le système n'en sert pas) |
| aucune notification ; les menus, alertes, boîtes de fichiers et surfaces sont écrits par l'éditeur (`muda`, `rfd`, `surfaces.rs`, `panes.rs`), pas servis par `system_ui` | DEC-275, DEC-072, `presentation.md` 14.12 | pas 8b, un temps par service |
| la boucle, la fenêtre et la présentation sont celles de l'éditeur, pas celles de `presentation.md` ; l'image est prise sur le fil de la fenêtre | `presentation.md` §3.13 (écart suivi du 2026-12-01, 9 h 30) | pas 8 et 9 |
| les boutons du système passent par l'adaptateur de l'éditeur, pas par le service `system_ui` | `presentation.md` 16.16 (c), accord du 2026-12-03 | pas 8a, lot `editeur-boutons-systeme`, dès la fusion de `fenetre-en-tete` |
| des fils dédiés hors de l'ordonnanceur (bandes, monde, le fil qui lâche l'ancien monde `world-ender`, lectures de dossier ; dès L1 d'`editeur-reglages.md`, le fil de l'hôte du moteur) | règle 07, « Concurrence » | listés au §5 ; aux tâches de l'ordonnanceur au pas 8 ; le fil de l'hôte à la demande H à `core.md` tenue |
| la couche de l'interface sur un seul fil | D2, brief de P3b | pas 12 |
| macOS seul | DEC-148, DEC-142 | pas 8 et 9 (bloqué visible d'ici là : un lancement sous Windows ou Linux dit qu'il n'a pas encore d'affichage, dès E2, et propose le mode sans fenêtre, dès le pas 4) |
| un doublon (`ui.rs`, hors de son rectangle) ; le second `Rect` est fermé par l'amendement 13 (celui de l'éditeur est celui des composants) | DEC-265 | pas 5 |
| la racine ne se tape pas dans un champ de nombre | EX-28 | pas 5 |
| la cadence en plein écran n'est pas tenue | DEC-285 | pas 1 (mesurée) ; pas 3b (jugée par la mire) |
| la remise en place d'un geste abandonné au début de la fabrication d'un monde s'écrit sur le monde sans commande (amendement 1, point 1) ; d'ici le pas 6, un rejeu du journal des appels ou du script de `editor.session.export` (pas 3) ne remet pas l'entité en place (PIL-8) | règle 09, PIL-3, PIL-8 | pas 6 (le geste est une transaction ouverte, annulée par le moteur) ; d'ici là, nommée seule exception de l'essai du pas 2 |
| une direction du vol ne prend qu'une touche seule, alors que la spec §18.4 accepte toute combinaison (amendement 1, point 2) | spec §18.4, EX-32 | pas 2 pour la touche seule ; le refus de ⌘, Contrôle et de la touche d'accélération reste, soumis au mainteneur (§13.4, DEC-264) |
| `editor.entity.remove` n'est pas marquée destructive, le registre n'admettant `destructive` que sur `external` (amendement 1, point 3) | PIL-9, `commandes.md` §3.3 | le lot de `commandes.md` qui aligne `check_decl` sur §3.3 ; puis le pas 2 |
| `editor.navigation.speed_choices` : la liste « Vitesse » de la barre de la vue offre cinq vitesses (1 à 16 m/s, `theme.rs` `CAMERA_SPEEDS`), le web douze, de 0,5 à 200 (`src/features/viewport/snapping.ts:42`, `7a9fe9d0`) ; au-delà de 16 m/s, seul l'appel par nom y mène (amendement 1, point 4) | règle 10, notion du web | lot `apercu/ecarts-finition` (la liste du web dans `theme.rs`) ; le réglage déclaré au lot E2 |
| la touche qui accélère le vol est Maj, en dur (amendement 1, point 2) | règle 10 (REG-1) | lot E2 (`editor.navigation.boost_key`) |
| les valeurs de la navigation (vitesse et bornes, accélération, sensibilités, pas le plus long d'un vol, borne d'un déplacement) sont des constantes de `theme.rs` (amendement 1, point 4) | règle 10 (REG-1, REG-3) | lot E2 (les réglages `editor.navigation.*` et `editor.camera.travel_most_m` de la table « Réglages ») |

### 13.2 Ce qui n'est pas mesuré

La cadence de l'éditeur sur une machine au calme, à 4112×2658 : les chiffres du §3.9 sont pris sous charge
(au pas 1). Rien mesuré sous Windows ni Linux : les composants y sont seulement compilés et essayés en
CI dès E1. Le coût de la couche repeinte entière, isolé. Les services de `system_ui` (pas 8a, 8b) dans
l'éditeur. Le nombre d'allocations par geste continu aujourd'hui (lu dans le code, pas compté).

### 13.3 Risques, et ce qui les lève

| Risque | Ce qui le lève |
|--------|----------------|
| la relecture des parties 4 à 7 trouve des défauts qui retardent l'entrée | les composants entrent seuls dès que leurs parties sont relues, la partie 3 et la reprise de `develop` faites (lot E0) ; l'entrée de l'éditeur n'attend que ses propres parties |
| le pas 1b tarde (il attend un amendement de `commandes.md`, design validé) | rien ne l'attend dans la file sauf son essai : L1 d'`editeur-reglages.md` et le pas 3 partent sans lui, l'allocation par appel bornée et déclarée (§13.1) |
| le registre de l'hôte n'accepte pas une piste servie par le fil de la fenêtre (demande C) | `[à vérifier au départ du lot de la demande C]` ; à défaut, l'éditeur passe ses commandes par la file de son pont et les applique à sa frontière, toujours sans second registre |
| `t3dd_ui` change son contrat de composant et le passage cesse d'être mécanique | la demande à `interface-de-jeu.md` (§13.5) fixe le passage en place avant sa validation ; l'enveloppe de l'ancien contrat sert de filet |
| la branche de l'éditeur est loin de `develop` (la reprise butait sur le pont) | lot E0, après la fusion du plein écran (`metal-pont-plein-ecran`) |
| un composant de 37 000 lignes ralentit la compilation (D14) | C-1 mesuré au lot E1 ; si la mesure le montre, une découpe de `t3dd_controls` (texte à part) par amendement |
| les retouches de l'entrée (noms, génériques, valeurs en dur, plateformes) noient le déplacement dans un grand diff, difficile à relire | un commit par famille de retouche, séparé du commit qui déplace ; la relecture lit le déplacement comme un déplacement, puis chaque famille à part ; les retouches ne changent rien à l'écran (l'auto-essai et les images comparées avant et après) |
| les essais des composants ne passent pas sous Linux ou Windows à cause d'une police | seuls ceux qui comparent à un relevé fait avec la police de macOS restent liés à macOS, chacun avec sa raison, la liste publiée au lot E1 |
| le service `system_ui` d'un temps du pas 8b tarde (ses lots attendent la porte de P1 et des accords de téléchargement) | chaque service passe dans son propre temps, dès son lot fusionné ; les autres n'attendent pas ; l'écriture de l'éditeur reste jusqu'au temps qui la remplace, déclarée au §13.1 |

### 13.4 Ce qui revient au mainteneur

**La validation de ce design.** Le reste est tranché par les règles et par vos décisions (DEC-277 : ne se
pose que ce qui est à vous) :

- **Les bulles d'aide : tranché par DEC-276 (2), et d'ici le pas 8b par votre réponse du 2026-12-03.**
  Celles du système sous macOS et Windows, servies par le lot `fenetre-bulles-systeme` de
  `presentation.md`, dans un temps du pas 8b ; les nôtres sous Linux, qui n'en a pas ; la bulle à courbes
  du compteur reste la nôtre, parce que vous l'avez demandée depuis (écart voulu 9 (b), qui fait foi) et
  que le système ne dessine pas de courbes (DEC-275 (2) : une fenêtre du système avec notre contenu
  dedans). **D'ici le pas 8b** (réponse du mainteneur du 2026-12-03 au questionnaire, « Les garder en
  attendant ») : l'éditeur garde nos bulles sous macOS et Windows, la bulle à courbes du compteur
  comprise ; au lot E2, `editor.tooltip.host = own` par défaut ; le temps des bulles du pas 8b passe ce
  défaut à `system` sous macOS et Windows (§3.3, §3.16, §9, §13.1, §14.1, §14.2).
- **L'entrée dans `develop` : tranché par DEC-078 et DEC-079.** Rien n'entre sans sa relecture complète ;
  chaque lot entre dès qu'il a passé sa relecture complète, sa conformité et ses contrôles. D'où les deux
  fois du §14.1 : les composants dès que leurs parties sont relues (la partie 3 et la reprise de
  `develop` faites, lot E0), l'éditeur entier quand toutes le sont.
- **Le nom du paquet des composants : tranché par ce design** (`interface-de-jeu.md` §3.16 le lui
  laisse) : `t3dd_controls` (§3.2, la raison).

**La question des bulles d'ici le pas 8b est tranchée** (réponse du mainteneur du 2026-12-03 au
questionnaire : « Les garder en attendant », l'option recommandée) ; elle est retirée de ce paragraphe. Sa
réponse change le défaut d'`editor.tooltip.host` d'ici le pas 8b (`own`, §9), la ligne du §13.1, le lot E2
(§14.1), le temps des bulles du pas 8b (§14.2), l'alternative rejetée du §11, l'essai du §12, et la demande
à `interface-de-jeu.md` du §13.5.

**Question posée au mainteneur à son retour (amendement 1, point 2 (a) ; DEC-264, DEC-090, absent le
2026-12-05)** : une direction du vol peut-elle refuser pour toujours une combinaison avec ⌘ ou Contrôle (le
vol n'est jamais pris avec eux) et une combinaison qui tient la touche d'accélération (elle serait la
vitesse) ? Options : (1, recommandée) **garder ces deux refus**, dits à la page et par `editor.bad_keys` :
une direction tenue avec ⌘ ou Contrôle jouerait un raccourci de menu, et avec la touche d'accélération elle
ne se distinguerait plus de la vitesse ; (2) accepter ces combinaisons et les faire voler, ⌘ et Contrôle
cédant au vol pendant qu'une direction est tenue ; (3) accepter seulement la touche d'accélération comme
part d'une combinaison, la vitesse passant alors à une autre touche. D'ici sa réponse, l'écart reste suivi
au §13.1 et EX-32 reste « en partie ».

**Signalé à la porte (DEC-081)**, pour que vous le sachiez en validant, sans rien à répondre :

1. Les libellés « Placer des acteurs », « Piloter l'acteur » (⇧⌘P), « Journal de sortie », « Navigateur de
   contenu », « Acteur », et les noms de panneaux « Détails », « Outliner » s'ils s'affichent, viennent de
   l'éditeur étudié par l'éditeur web (`trillion3d-interface.md` §9.3) ; l'éditeur garde les libellés du web
   tant que vous ne les renommez pas. Les noms dans le code, eux, sont déjà les nôtres (lot E0, §3.2).
2. D'ici le pas 8b aussi, les menus du clic droit restent les nôtres (DEC-275 (1) veut ceux du système) :
   le système ne s'ouvre que par un appel `unsafe`, que l'éditeur n'a pas le droit d'écrire ; ils passent
   au menu du système dès que le moteur le sert.
3. La fenêtre Réglages a son design, `editeur-reglages.md`, accordé avec celui-ci : sa validation et celle
   de sa demande A (la source « Global » dans `reglages.md`, une septième source) vous reviennent avec lui ;
   répondu le 2026-12-03 (« Je valide », et pour la demande A « Oui, ajoute-le ») ; la demande A est écrite
   dans `reglages.md`, amendement 26, en brouillon jusqu'à sa validation par l'agent qui conduit (DEC-233).

### 13.5 Ce que ce design demande aux autres designs

| Design | Demande |
|--------|---------|
| `interface-de-jeu.md` | §3.16 : la crate des composants est `t3dd_controls` ; ses composants passent au contrat de §3.5 **en place**, famille par famille (§3.11 de ce design) ; `t3dd_ui_text` est faite en déplaçant `text/` de `t3dd_controls` ; `paint` est déplacé dans `t3dd_ui::paint::reference` ; l'enveloppe de l'ancien contrat vit dans `t3dd_controls`, `t3dd_ui` ne connaît pas l'ancien contrat (`t3dd_controls` dépend de `t3dd_ui`, jamais l'inverse) ; les jetons `ui.theme.*`, `ui.metric.*` prennent les défauts des réglages `controls.look.*`, qui partent dans le même lot ; `ui.tooltip.delay_ms` remplace `editor.tooltip.delay_ms`, et `ui.tooltip.host` remplace `editor.tooltip.host`, au passage (un nom, jamais deux). **Par la réponse du mainteneur du 2026-12-03 sur les bulles (§13.4)** : la phrase « D'ici le lot `fenetre-bulles-systeme`, aucune bulle sous macOS et Windows dans l'éditeur du moteur, comme dans l'aperçu (DEC-276) » (l. 2475 à 2478 à la tête de ce jour) se lit « D'ici le lot `fenetre-bulles-systeme`, l'éditeur du moteur garde ses bulles sous macOS et Windows (`ui.tooltip.host = own` par défaut, réponse du mainteneur du 2026-12-03) ; avec `system` choisi avant ce lot, aucune bulle, sauf la bulle à courbes du compteur : la capacité `[tooltip]` est bloquée et dite dans `ui.status` (DEC-142), et la raison d'un contrôle grisé se lit par `ui.element.get` » ; le lot `fenetre-bulles-systeme` passe ce défaut à `system` sous macOS et Windows |
| `mires.md` | amendement 1 : le lot `calibreur-apercu` s'appelle `calibreur` ; ses fichiers sont ceux de A1.12 portés sous `crates/t3dd_editor/src/` (§3.12) ; ses commandes `editor.calibrator.*` ; il part après le pas 2 (§14.2) ; le temps 5 s'écrit par amendement de ce design avec le pas 11 ; le lot de `editor-cadence` côté éditeur est `editeur-cadence` (pas 3b, le seul pas qui la livre), après `mires-L6` et l'ouverture du lien de l'éditeur (pas 3), sur la vue provisoire, jugé par la règle de C-6 ; et la **demande D** d'`editeur-reglages.md` (§13.5 de ce design-là) : A1.2 E (1) écrit dans la cible choisie ; A1.4 et la part « écriture des fichiers » du temps 1 passent à L1 et L2 de la fenêtre Réglages, le temps 1 partant après L1 |
| `presentation.md` | 16.16 (c) : le lot nommé est `editeur-boutons-systeme` (pas 8a), qui part dès la fusion de `fenetre-en-tete` et retire l'adaptateur et `system_buttons.rs` de l'éditeur ; 14.12 : l'éditeur passe à chaque service de `system_ui` dans un temps du pas 8b (`editeur-services-systeme`), dès la fusion de son lot (`fenetre-menu-natif`, `fenetre-alertes-notifications`, `fenetre-boites-fichiers`, `fenetre-surfaces`, `fenetre-bulles-systeme`), et retire son écriture dans le même temps |
| `commandes.md` | **une demande neuve** (pas 1b) : un appel de la piste locale sans allocation en régime établi pour un geste continu — l'enveloppe, la boîte des arguments **et celle de la réponse** rendues à la source et réemployées (une réserve bornée par source, réglable) ; la copie JSON des arguments écrite directement dans la réserve du journal de la séance, sans tampon neuf (PIL-8 garde son rejeu) ; sans rien changer pour un appel du terminal, de MCP ou d'UTCP ; avec l'essai d'allocation du registre ; sinon l'éditeur n'a aucun moyen sûr de tenir C-2 pendant un geste. Pour le reste, l'éditeur emploie le lien (`t3dd_link`) et les transactions (§3.8) tels qu'ils sont ; **amendement 1 de ce design** : (a) `check_decl` admet `destructive` sur toute classe sauf `observe`, avec `way_back`, comme §3.3 l'écrit (pour `editor.entity.remove`, point 3) ; (b) un geste ouvert (`gesture = "drag"`) est abandonné, sans pas, quand une commande de la même piste le refuse (la remise en place du point 1 (a), au pas 6) |
| `core.md` | (1) l'ensemble de réglages `project.*` déclaré hors de `t3dd_project` (un outil, qu'aucun hôte ne lie), dans une crate qu'un hôte peut lier, pour que l'éditeur le lise sans lier l'outil ; d'ici là, les lignes du projet de la fenêtre Réglages attendent (§3.14). (2) **La demande C** d'`editeur-reglages.md`, accordée par ce design : un seul registre de commandes par processus, celui de la façade ; `HostLaunch` prend les ensembles de commandes du programme (un champ, comme `sets`), le programme y a sa piste dont il appelle lui-même la frontière sur son fil (la session de l'éditeur, sur le fil de sa fenêtre), et le lien de l'hôte sert l'une et l'autre ; le pas 3 part elle tenue. (3) **La demande H** d'`editeur-reglages.md` : une forme de la façade qui ouvre la boucle de service sur un fil dédié de son propre ordonnanceur et rend la main à l'appelant ; elle tenue, l'éditeur ne crée plus le fil de l'hôte (§5) |
| `editeur-reglages.md` (brouillon, accordé le 2026-12-03) | la fenêtre Réglages est à lui (§3.7). Accordé : ses demandes C, E et H sont versées ici (§3.6, §5, §9, pas 3, pas 8) ; ses renvois pour `editor.*` et `controls.look.*` vont aux lots E1 et E2 (§9, DEC-236), le pas 5 s'appelle `editeur-disposition` ; `editor-cadence` est au seul pas 3b ; `editor.settings.open` reçoit tous ses arguments (`page?`, `search?`, `name?`) au pas 2, une seule extension ; ses lots ont leur place dans la file unique du §14.2 |
| `docs/architecture/crates.md` (`tools/crates.tsv`) | ajouter `t3dd_controls` (P3b, couche 4, `docs/design/editeur.md`) ; la ligne de `t3dd_editor` dit « First editor: panels, windows, settings window, commands; built on t3dd_controls » ; écrit par l'agent qui conduit au lot E1, après la validation |

## 14. Découpage en lots

### 14.1 L'entrée du code existant, dans l'ordre de sa relecture

La relecture complète (DEC-078) se fait en **sept parties** ; les trois premières sont celles déjà
faites, les quatre suivantes sont fixées ici, de façon que chaque lot d'entrée ne reprenne que du code
relu. `font` et `snapshot`, que les composants emploient, sont dans la partie 4 ; `guard`, qui va dans
`t3dd_editor`, reste dans la partie 7. Lignes à la tête `41b918d7` :

| Partie | Fichiers (sous `examples/p2-apercu/src/`) | Lignes | État le 2026-12-03 |
|--------|--------------------------------------------|-------:|--------------------|
| 1 | la vue 3D et l'image : `space`, `bands`, `swarm`, `view_tools`, `canvas`, `presenter` | 8 104 | relue (trois tours) |
| 2 | l'en-tête, le compteur, les boutons, les menus, le texte : `shell`, `readout`, `system_buttons`, `sysmenu`, `text/` | 8 581 | relue (trois tours) |
| 3 | les panneaux et les fenêtres : `panels`, `panel_menu`, `panes`, `editor_windows`, `layout`, `surfaces`, `scene_menu`, `documents` | 11 789 | premier tour corrigé ; les documents récents de la nouvelle forme en cours ; second tour à venir |
| 4 | les composants, première moitié : les champs et leur édition, les listes, les arbres, les tables, le défilement, les onglets (`widgets.rs`, `edit`, `field`, `number`, `vector`, `slider`, `select`, `choice`, `color`, `asset`, `file_name`, `folders`, `tree`, `table`, `scroll`, `tabs`, `found`, `pointer`, `name`, `rename`) et `paint`, `icons`, `theme`, `font`, `snapshot` | 12 370 | à faire |
| 5 | les composants, seconde moitié : ce qui s'ouvre par-dessus et les assemblages (`menu`, `menu_button`, `surface`, `tooltip`, `toolbar`, `form`, `category`, `tile`, `browser_bar`, `model`, `capture`, `window`, `dialog`, `status`, `section`, `property`, `setting`, et le reste de `widgets/`) et les essais des composants | 21 621 | à faire |
| 6 | les réglages et les commandes : `config`, `engine_settings`, `sample_data`, `command`, `session`, `history` | 9 241 | à faire |
| 7 | la boucle et le reste : `app`, `input`, `asks`, `args`, `main`, `events_log`, `bundle`, `selftest`, `labels`, `ui`, `guard`, `editor`, `carry`, `densities`, `picker` | 20 490 | à faire |

**Ce qu'un lot d'entrée change.** Il déplace le code relu et ne fait, en plus, que les **retouches de
l'entrée** que les règles du dépôt exigent sous `crates/` et que ce design nomme : les noms du code (E0,
§3.2), les génériques de l'API publique (E1, §3.2), les valeurs en dur (E1, E2, §9 « Réglages »), les
plateformes et les polices (E1, E2, §3.2), `t3dd_project` (E2, §3.14). Chaque famille de retouche est un
commit à part, séparé du commit qui déplace ; aucune ne change ce que l'on voit à l'écran (l'auto-essai
et les images du mainteneur comparées avant et après). Chaque lot passe sa relecture complète (DEC-078),
sa conformité et ses contrôles, puis l'agent qui conduit le fusionne dans `develop` (DEC-079) : chaque
lot entre dès qu'il les a passés.

**Comment l'historique entre** (aucun code non relu n'entre, DEC-078). E1 ne fusionne pas la branche de
l'éditeur, qui porte tout `examples/p2-apercu`, parties non relues comprises : il fait entrer les
composants dans `develop` par un commit qui ajoute `crates/t3dd_controls`, le commit d'origine de la
branche cité dans son message ; leur historique reste sur la branche. La branche reprend ensuite `develop`
et retire ses copies (E1b). E2 fusionne la branche entière, toutes ses parties relues : son historique
entre alors, `examples/p2-apercu` déplacé par `git mv` sous `crates/t3dd_editor`.

| Lot | Contenu | Fichiers possédés | Dépend de | Critère de fin |
|-----|---------|-------------------|-----------|----------------|
| E0 `editeur-reprise` | la branche de l'éditeur reprend `develop` (le pont du plein écran fusionné) ; **les noms du code du §3.2 renommés** (identifiants, noms de panneaux de la ligne de commande et des commandes, essais, commentaires), avant tout déplacement ; essais et contrôles verts | la branche `apercu/relecture` entière | la fusion de `metal-pont-plein-ecran` ; la partie 3 relue ; `apercu/ecarts-finition` fusionné dans `apercu/relecture` (les écarts que la finition laisse, `ETAT.md` du 2026-12-05) | 627 essais verts sur `develop` repris ; aucun des noms du §3.2 ni de la recherche qui le suit dans le code ; le renommage relu (relecture complète du commit de renommage) ; rien de changé à l'écran |
| E1 `editeur-composants` | `crates/t3dd_controls`, ajoutée par un commit qui cite le commit d'origine : `widgets/`, `paint`, `canvas`, `snapshot`, `text/`, `font`, `icons`, la part de `theme` que lisent les composants ; **retouches** : les sept familles de génériques et les `impl Trait` publics passés en `&dyn`, tranches et types concrets (§3.2) ; chaque constante et chaque nombre avec sa phrase (`Fixed (<sorte>):` et sa raison, ou `Setting default (<clé>):`), les réglages `controls.look.*` et `controls.text.*` déclarés, chacun avec son titre court et sa catégorie (`editor(title, category)`, la page « Préférences » du web où la fenêtre Réglages le range), `Look::chart` qui lit `LookValues` ; aucune condition de plateforme, aucun chemin de police écrit (Fontique), le texte tiré sur toutes les cibles ; les essais qui lisaient `labels` et `sample_data` prennent leurs mots d'essai ; les métadonnées de module (`controls`, hôtes « jeu » et « éditeur », éteint par défaut) ; l'essai `controls_taken_and_unused_cost_nothing` ; `[workspace.dependencies]` ; la ligne de `tools/crates.tsv` (écrite par l'agent qui conduit) | `crates/t3dd_controls/**`, ces lignes de `Cargo.toml` et `Cargo.lock` | E0 ; **la validation de ce design** ; les parties 4 et 5 relues (et 1, 2 pour `canvas` et `text/`) | `t3dd_controls` compile seul, ses essais verts sur macOS, Linux et Windows (les seuls liés à macOS listés avec leur raison) ; `hardcoded`, `settings-coverage`, `crate-graph`, `deny` verts ; aucun générique ni `impl Trait` dans sa surface publique ; C-1 et le poids de la crate publiés ; relecture complète (le déplacement, puis chaque famille de retouche), conformité, contrôle complet ; fusionné |
| E1b `editeur-composants-branche` | la branche de l'éditeur reprend `develop` après E1, retire ses copies des composants et emploie `t3dd_controls` (ses lignes `use`, les arguments `&dyn`, les `LookValues` par défaut) | sur la branche : les fichiers des composants retirés, les lignes qui les nomment | E1 fusionné | l'éditeur compile contre `t3dd_controls`, ses essais verts ; relecture de la reprise ; **amendement 2, point 3** : en plus, le `SystemLook`, le presse-papiers du système, `Text::load` et `Text::apply`, les essais repartis, chacun avec son essai |
| E2 `editeur-entree` | la branche fusionnée, `examples/p2-apercu` déplacé par `git mv` sous `crates/t3dd_editor` : tout le reste, `guard` (qui lit les sources de `t3dd_editor`), `src/main.rs` (programme `t3dd-editor`), `sample-project/` ; la crate change de description et de métadonnées (`design = "docs/design/editeur.md"`, module `editor`, hôte « éditeur » seul) ; **retouches** : chaque constante et chaque nombre avec sa phrase, les réglages `editor.*` déclarés, chacun avec son titre court et sa catégorie (la ligne de commande devient une de leurs sources), l'éditeur lit le registre et refait son `Look` quand un réglage `controls.look.*` change ; **les bulles de l'éditeur gardées sous macOS et Windows** d'ici le service du système (réponse du mainteneur du 2026-12-03, « Les garder en attendant ») : le réglage `editor.tooltip.host` déclaré avec le défaut `own` partout, la bulle à courbes du compteur gardée ; avec `system` choisi, aucune bulle sauf celle du compteur, la capacité bloquée et dite, la raison d'un contrôle grisé par `editor.unbuilt.list` ; les essais `own_tooltips_under_macos_by_default_until_the_system_ones` et `the_system_host_before_its_service_shows_only_the_readout_curves` (§12) ; `t3dd_project` retiré des dépendances (les lignes du projet attendent, §3.14) ; aucun chemin de police écrit (`args.rs`, essais de `config.rs` et `editor_windows.rs`) ; hors macOS, le programme dit qu'il n'a pas encore d'affichage et s'arrête ; Thème, Densité, Couleur d'accent et Réduire les animations déclarés (`editor.look.theme`, `.density`, `.accent`, `.reduce_motion`) et suivis par le `Look` (écart C 1) ; l'essai `no_text_shown_is_written_in_the_code` (écart C 9) ; son `README` devient `docs/help/en/editor/editor.md` (en anglais) ; l'essai `images_go_on_while_an_alert_is_open` | `crates/t3dd_editor/**`, `docs/help/en/editor/editor.md`, les lignes de l'espace de travail | E1b ; les parties 3, 6 et 7 relues | même programme, mêmes images (l'auto-essai et les images du mainteneur comparées avant et après) ; `hardcoded`, `settings-coverage`, `crate-graph` verts ; le poids de la crate publié ; relecture complète (le déplacement, puis chaque famille de retouche), conformité, contrôle complet ; fusionné |

### 14.2 Ensuite, un pas à la fois

**Un seul lot de l'éditeur à la fois** (DEC-266 : rien de neuf ne part tant que ce qui est commencé n'est
pas fini), parce que presque tous touchent `app.rs`, `command.rs` ou `session.rs` ; les lots
d'`editeur-reglages.md`, ceux du calibreur et ceux des composants qu'ils demandent entrent dans **la même
file**, la seule, écrite après la table (« La file unique »). Les numéros nomment les pas ; **l'ordre de
départ** est celui de cette file.

| Pas | Lot | Contenu | Fichiers possédés (sous `crates/t3dd_editor/src/` sauf dit) | Dépend de | Critère de fin |
|:---:|-----|---------|-------------------------------------------------------------|-----------|----------------|
| 1 | `editeur-vitesse` | n'envoyer à la carte que les rectangles changés (l'image de sortie gardée, les rectangles copiés dans l'anneau) ; la couche repeinte par panneau, plus jamais entière pour un seul ; un geste continu n'envoie qu'un appel par image (§6) ; le journal des événements écrit dans un anneau réservé à son ouverture ; les zones de `t3dd_profiling` (§5) ; quatre images en vol ramenées à deux si la mesure le permet (T-LAT-2) ; la mesure en plein écran par `--spin` et le journal des images ; `bench/editeur-au-repos`, `bench/editeur-interface-locale` ; vérifier que l'écran tient sa cadence entre deux images demandées (§8, Zed) | `app.rs`, `presenter.rs`, `events_log.rs`, le `Cargo.toml` de la crate (`t3dd_profiling`), `canvas` (dans `t3dd_controls`, ses seules fonctions de copie), `bench/editeur-au-repos/`, `bench/editeur-interface-locale/` (nommés : `bench/editeur-reglages/` est au lot L10 d'`editeur-reglages.md`) | E2 | les seuils du §12 (C-5, C-6, le coût d'un changement local) mesurés par `--spin` en plein écran, machine au calme, sa charge écrite, chiffres publiés ; les zones de profilage présentes |
| 1b | `editeur-geste-sans-allocation` | aucune allocation pendant un geste continu : les arguments posés dans une boîte gardée d'un appel à l'autre, l'enveloppe réemployée par le registre (§6) | `command.rs`, `app.rs` (le chemin d'un appel) ; si L1 d'`editeur-reglages.md` est déjà fusionné, la ligne d'envoi de la fenêtre Réglages (`engine_host.rs`) | pas 1 ; l'amendement de `commandes.md` demandé au §13.5 validé et son lot fusionné | l'essai `a_camera_drag_allocates_nothing_per_image` vert, et `a_settings_drag_allocates_nothing_per_value` si L1 est déjà fusionné ; D4 et la ligne C-2 du §12 tenus |
| 2 | `editeur-commandes` | `preview.*` → `editor.*` (module, commandes, erreurs, essais, journal) ; la table des menus et des raccourcis en données de commandes ; **l'inventaire complet des gestes sans commande, écrit d'abord dans le tableau du §9 par amendement**, puis une commande pour chacun (`editor.document.*`, `editor.layout.size.set`, `editor.fold.set`, `editor.view_tool.set`, `editor.files_view.set`, `editor.collection.create`, `editor.field.choose`, `editor.project.open`, `editor.scroll.move` étendu, et `editor.settings.open` avec tous ses arguments, `page?`, `search?`, `name?`, une seule extension) ; les données gardées ne s'écrivent plus que dans l'application d'une commande ; les essais `every_gesture_of_the_self_test_is_a_command_in_the_calls_log` et `open_by_name_scrolls_to_the_line_and_focuses_it` (une commande qui ouvre sans montrer) ; les directions du vol lues par la touche physique (amendement 1, point 2 (a)) ; la remise en place d'un geste abandonné au début d'un monde nommée seule exception de l'essai (amendement 1, point 1 (a)) | `command.rs`, `session.rs`, `shell.rs`, `app.rs`, `documents.rs`, `view_tools.rs`, `panels.rs`, `layout.rs`, `editor_windows.rs`, `selftest.rs`, les lignes de `config.rs` qui ouvrent une page, cherchent ou vont à une ligne (accordées avec `editeur-reglages.md`), les essais qui nomment des commandes | pas 1 | aucun nom `preview` dans le code ; aucun geste de l'inventaire sans commande, sauf la remise en place du point 1 (a) de l'amendement 1, nommée par l'essai ; l'essai vert ; parité interne verte |
| 3 | `editeur-lien` | **ses commandes s'ouvrent au terminal, à MCP et à UTCP, par un seul registre** : les commandes `editor.*` entrent dans le registre de l'hôte du moteur que porte l'éditeur depuis L1 d'`editeur-reglages.md` (demande C à `core.md` : `HostLaunch` prend les ensembles de commandes, la session est la piste dont l'éditeur appelle la frontière sur le fil de sa fenêtre), le registre propre à l'éditeur retiré ; l'hôte ouvre le module `link` du moteur (`t3dd_link`) ; les lectures du §9 ; les événements ; l'auteur de chaque appel inscrit ; la parité (T-PIL-3, C-8) | `session.rs`, `command.rs`, `engine_host.rs` (le champ des commandes de `HostLaunch`), `link.rs` (neuf) | pas 2 ; L1 d'`editeur-reglages.md` ; la demande C validée dans `core.md` et son lot fusionné ; le second temps de `commandes-L3` fusionné | `t3dd editor.state.get` répond depuis un terminal ; `editor.*` et `setting.*` atteints par le même lien ; un seul registre de commandes dans le processus ; parité verte |
| 3b | `editeur-cadence` | la mire `editor-cadence` jouée dans l'éditeur par le lien (§3.12), sur la vue provisoire, en plein écran, sous sa charge | les seuls fichiers de l'éditeur que `mires.md` nomme pour elle (la mire elle-même est écrite au lot que `mires.md` donne) | `mires.md` validé ; `mires-L6` fusionné ; pas 3 | la mire verte en plein écran (la règle de C-6), machine au calme |
| 4 | `editeur-sans-fenetre` | `run_headless` : registre, session, lien, sans fenêtre (EX-7, T-PIL-2) ; l'auto-essai par `ui.input.simulate` et `editor.capture` ; sous Windows et Linux, le lancement dit l'affichage absent et propose ce mode | `main.rs`, `app.rs`, `headless.rs` (neuf), `selftest.rs` | pas 3 | une session jouée par script sans fenêtre, ses captures égales à celles de la fenêtre |
| 4b | `editeur-auto-essai-hors-livre` | l'auto-essai sort de l'éditeur livré : son script, ses ordres et ce qu'il lit à chaque image (`selftest.rs`, l'option `--self-test`, ses chemins dans `app.rs`) ne sont plus que dans une construction qui le demande, comme l'essai du journal des appels l'est déjà derrière la feature `self-test` (amendement 16 point 10) ; un contrôle refuse qu'il entre dans le livré | `selftest.rs`, les lignes de l'auto-essai d'`app.rs`, `args.rs`, `Cargo.toml` de la crate | pas 4 (l'auto-essai par `ui.input.simulate` et `editor.capture`) | une construction livrée ne contient aucun symbole de l'auto-essai, vérifié par un essai ; l'auto-essai passe dans la construction qui le demande |
| 5 | `editeur-disposition` | la disposition et la place des fenêtres en réglages de l'éditeur, écrits en Global (sur ce poste, pour tous les projets), par identité d'écran ; un projet qui en change un pour lui l'écrit dans le fichier du joueur de ce projet, hors du projet (T-EDI-6) ; la région de l'éditeur ; ce que E1 et E2 n'auraient pas pu déclarer, nommé à leur lot ; les deux doublons fondus ; la racine tapée ; la saisie composée du système dans les champs (écart C 3) ; l'inversion des panneaux et des lignes en arabe (écart C 5) ; la liste de `widgets/status.rs` et la mise en page des formulaires des Détails passées aux composants communs (écart C 6, DEC-265) ; **les copies des choix dans `Inputs` retirées** (listes, fichiers, modèle, axes, collections, vue des fichiers : la peinture lit ce que la session garde, amendement 16 point 10) | `layout.rs`, `ui.rs`, `densities.rs`, les composants touchés (`widgets/number.rs`, dans `t3dd_controls`) ; `widgets/status.rs`, `widgets/edit.rs`, `form.rs` (dans `t3dd_controls`) | pas 4 ; L1 et L2 d'`editeur-reglages.md` (l'hôte qui écrit les fichiers, la cible) ; la demande A d'`editeur-reglages.md` à `reglages.md` validée et son lot fusionné (d'ici là, le fichier du joueur de ce projet, et la ligne le dit, comme L2) | C-9 à 100 % ; les écarts voulus inchangés à l'œil |
| 6 | `editeur-transactions` | l'historique de l'éditeur remplacé par les transactions de `commandes.md` §3.8 : par document, budget en octets, gestes fusionnés, lots ; `history.rs` retiré ; la remise en place d'un geste abandonné au début d'un monde devient l'annulation du geste ouvert par le moteur, l'exception retirée de `every_gesture_of_the_self_test_is_a_command_in_the_calls_log` (amendement 1, point 1 (a)) | `history.rs` (retiré), `session.rs`, `command.rs` | pas 5 | les essais d'annulation existants verts sur le moteur ; `editor.history.list` |
| 7 | `calibreur` (temps 0 à 4) | **la part éditeur du calibreur**, `mires.md` amendement 1, A1.12, reprise sous ce nom et ces fichiers (§3.12) ; chaque temps part dès que ses propres dépendances sont fusionnées (A1.3) | ceux de `mires.md` A1.12 sous `crates/t3dd_editor/src/` : `calibrator.rs`, `child.rs` (neufs), `config.rs`, `engine_settings.rs`, `documents.rs`, `panels.rs`, `sample_data.rs`, `labels.rs`, `sysmenu.rs`, `command.rs`, la ligne du menu de `shell.rs`, le `Cargo.toml` de la crate (temps 1) ; les trois composants sont au lot `composants-calibreur` (§14.2), avant le temps 0 | temps 0 : le pas 2 fusionné (l'onglet du calibreur est un document, ouvert par `editor.document.open`, et ses commandes naissent sous `editor.calibrator.*`), l'accord du mainteneur sur l'amendement 1, les trois composants (lot `composants-calibreur`, §14.2) ; temps 1 : `gpu-L3` et L1 d'`editeur-reglages.md` (demande D : le temps 1 ne garde que l'enfant `p2-image-d-essai`, l'inscription des ensembles et l'écriture des fichiers passant à L1 et L2) ; temps 2 : `metal-L1` ; temps 3 : `mires-L3`, le second temps de `commandes-L3` ; temps 4 : `mires-L5` à `mires-L7` | les critères de fin d'A1.12 |
| 8a | `editeur-boutons-systeme` | l'éditeur passe au service `system_ui` des boutons de fenêtre (`presentation.md` 16.16 (c)) et retire son adaptateur et `system_buttons.rs` : aucune copie ne reste (DEC-072) | `system_buttons.rs` (retiré), les lignes de `app.rs` et `shell.rs` qui l'appellent, le `Cargo.toml` de la crate | E2 ; **part dès que `fenetre-en-tete` est fusionné, quel que soit l'état des autres pas** (sa place dans la file : la règle de départ ci-dessous) | aucune copie de l'adaptateur des boutons ; l'essai en fenêtre de `presentation.md` 15.9 vert (une passe à la main ne le remplace pas) ; `no_second_writing_of_a_service_of_the_system` vert pour les boutons |
| 8 | `editeur-fenetre` | la boucle, les fenêtres et les entrées par `t3dd_platform` (module `window`) et `t3dd_input` ; les bandes et les fils dédiés du §5 sur l'ordonnanceur ; **le redémarrage de l'hôte pendant que l'éditeur tourne**, à l'ouverture d'un autre projet (`editor.project.open`, amendement 16 point 9 : l'hôte quitté hors de l'image, la demande H à `core.md` tenue ; d'ici là, il démarre sur le projet à l'ouverture suivante) | `app.rs`, `input.rs`, `densities.rs`, `bands.rs`, `editor_windows.rs` (le fil de lecture) | `fenetre-L1`, `frame-accroche-entrees` fusionnés ; pas 8a | aucun appel direct à `winit` hors de `t3dd_platform` ; plus aucun fil créé par l'éditeur hors du journal et du fil de l'hôte du moteur (`editeur-reglages.md` §3.2, jusqu'à la demande H à `core.md` tenue ; §5) ; l'essai de 15.9 vert |
| 8b | `editeur-services-systeme`, **un temps par service** | chaque service de `system_ui` remplace l'écriture de l'éditeur, dans le même temps : **menus** (la barre et le menu du clic droit du système, d'une seule table ; `sysmenu.rs` réduit à l'appel, `muda` retiré ; sous Linux le nôtre pour le clic droit) ; **alertes et notifications** (`asks.rs` pour les alertes ; les notifications du système, jamais dessinées) ; **boîtes de fichiers** (`asks.rs` pour les boîtes, `rfd` retiré) ; **surfaces** (les listes, le sélecteur de couleur et les bulles dans des fenêtres de la réserve unique : `surfaces.rs` et la part surfaces de `panes.rs` réduits à l'appel) ; **bulles** (celles du système sous macOS et Windows, les nôtres sous Linux, la bulle à courbes du compteur gardée ; ce temps passe le défaut d'`editor.tooltip.host` de `own` à `system` sous macOS et Windows, les nôtres y ayant été gardées jusque-là, réponse du mainteneur du 2026-12-03) | par temps : `sysmenu.rs`, `panel_menu.rs`, `scene_menu.rs` (menus) ; `asks.rs` (alertes, notifications, boîtes) ; `surfaces.rs`, `panes.rs` (surfaces) ; `widgets/tooltip.rs` (dans `t3dd_controls`) et les lignes des bulles d'`app.rs` (bulles) ; le `Cargo.toml` de la crate | chaque temps : E2 et son lot fusionné (`fenetre-menu-natif` ; `fenetre-alertes-notifications` ; `fenetre-boites-fichiers` ; `fenetre-surfaces` ; `fenetre-bulles-systeme`) | aucune seconde écriture d'un service du système (`no_second_writing_of_a_service_of_the_system`) ; les essais du lot du service verts dans l'éditeur |
| 9 | `editeur-affichage` | la présentation par `t3dd_present` et `t3dd_gpu` (Metal, Vulkan, D3D12) : plus d'appel direct au pont ; au plus deux images en vol (T-LAT-2), le chemin Metal de `gpu.md` (T-GPU-2) ; les rectangles changés par `Present1` et `VK_KHR_incremental_present` là où ils existent ; Windows et Linux ouverts | `presenter.rs` (retiré), `panes.rs`, `app.rs` | `metal-L1`, `exemple-L1`, `presentation-L3` fusionnés ; pas 8 | `editor-cadence` tenue sur le nouveau chemin |
| 10 | `editeur-vue-rendu` | la vue 3D sur le rendu du moteur, composée sur la carte sans copie (§3.10) ; la vue provisoire, la nuée et leurs commandes retirées ; `bench/editeur-vue-3d` ; captures côte à côte avec l'éditeur étudié (C-11) | `space.rs`, `swarm.rs`, `bands.rs` (retirés), `view.rs` (neuf) | `renderer.md` (P3) et ses lots | DEC-039 tenu ; `editor-cadence` tenue |
| 11 | P3b : scène, sélection, manipulateurs, inspecteur, points d'accroche | le document de scène (ouvrir, enregistrer, état modifié), la sélection par la carte, les manipulateurs, l'inspecteur tiré de la réflexion, le point d'accroche des panneaux des autres chantiers ; le temps 5 du calibreur | écrits par amendement de ce design au départ de P3b | pas 10 | le « Terminé quand » de P3b |
| 12 | passage à `t3dd_ui`, famille par famille | §3.11 ; la mise en page et la préparation du dessin de l'interface sur les workers (D2) | `t3dd_controls` | `interface-de-jeu.md` validé et ses lots | plus aucun dessin par pixels dans les composants, hors du dessinateur de référence |
| ensuite | les modules, un par un | chaque système arrive avec son panneau (DEC-063) | celles du système | son chantier | son design |

**La file unique** (la décision du 2026-12-03 : la base du moteur, puis les mires au plus vite, puis les
modules ; la vitesse, « règle en or », avant tout ; et les réglages lisibles, rangés Défaut < Global <
Projet et enregistrés, demandés par le mainteneur le même jour). **Tous les lots qui touchent l'éditeur ou
ses composants y passent, un à la fois** : les pas de ce design, les lots d'`editeur-reglages.md`, les
temps du calibreur et les lots de composants qu'ils demandent. Elle fait foi pour l'ordre ; chaque lot
garde ses fichiers, son contenu et ses essais dans la table de son design. **Le lot qui part est le
premier prêt dans l'ordre des rangs** (prêt : ses dépendances fusionnées) ; un lot en cours n'est jamais
interrompu (DEC-266) :

1. **l'entrée** : E0, E1, E1b, E2 ;
2. **la vitesse** : pas 1, puis 1b dès que sa dépendance de `commandes.md` est fusionnée ;
3. **un temps du calibreur** (les mires au plus vite), chacun dès que la partie du moteur qu'il emploie
   est là : `composants-calibreur`, puis le temps 0 (qui attend le pas 2) ; le temps 1 (qui attend L1
   d'`editeur-reglages.md` et `gpu-L3`) ; les temps 2, 3, 4 ;
4. **un service du système qui retire une seconde écriture** : le pas 8a, un temps du pas 8b (DEC-072 :
   aucune copie ne reste après le lot du moteur) ;
5. **la base du moteur dans l'éditeur, dans cet ordre** : pas 2 ; L1 `reglages-hote` ; pas 3 ; pas 3b ;
   L2 `reglages-cible` ; L2b `composants-reglages` ; L3 `reglages-provenance` ; L4b `reglages-titres` ;
   pas 4 ; pas 4b ; pas 5 ; pas 6 ; puis L4 à L9 d'`editeur-reglages.md` (L7 quand le pas 11 a fait le document
   de scène ; L8 peut passer avant lui) ; L10 `reglages-banc` dès L2 et le pas 3b ;
6. **la fenêtre et l'affichage du moteur** : pas 8, 9, dès que leurs lots du moteur sont fusionnés ; la
   vue sur le rendu (pas 10) quand il existe ;
7. pas 11, 12, puis les modules, un par un.

Ainsi, tant qu'aucun lot du moteur n'est prêt, les lots du rang 5 s'enchaînent ; dès qu'un temps du
calibreur ou un service du système devient possible, il passe devant le suivant de la base, sans couper
celui qui tourne. Un lot dont une dépendance du moteur n'est pas fusionnée (le pas 3 attend la demande C à
`core.md` ; « Global » attend la demande A à `reglages.md`) laisse passer le suivant prêt du même rang.
L2, L2b, L3 et L4b passent devant les pas 4 à 6 : ce sont les réglages lisibles et enregistrés que le
mainteneur a demandés, et le pas 5 écrit la disposition par la cible que L2 pose.

| Rang | Lot | Design | Ce qu'il tient (le détail : la table de son design) | Part quand |
|:---:|-----|--------|------------------------------------------------------|------------|
| 1 | E0, E1, E1b, E2 | ce design, §14.1 | la branche, puis `crates/t3dd_controls/**`, puis `crates/t3dd_editor/**` | §14.1 |
| 2 | pas 1 `editeur-vitesse` | ce design | `app.rs`, `presenter.rs`, `events_log.rs`, `canvas`, `bench/editeur-au-repos/`, `bench/editeur-interface-locale/` | E2 |
| 2 | pas 1b `editeur-geste-sans-allocation` | ce design | `command.rs`, `app.rs` (le chemin d'un appel) ; la ligne d'envoi de la fenêtre Réglages si L1 est fusionné | pas 1 ; l'amendement de `commandes.md` |
| 3 | `composants-calibreur` (l'agent des composants) | `mires.md` A1.12, ce design §3.12 | trois fichiers neufs sous `crates/t3dd_controls/src/widgets/` (les volets d'un onglet, le volet d'une image reçue, la courbe d'un compte), nommés au lot, et leurs lignes de `widgets.rs` | E2 ; l'accord du mainteneur sur `mires.md` amendement 1 |
| 3 | `calibreur`, temps 0 à 4 | `mires.md` A1.12, ce design pas 7 | ceux du pas 7 | temps 0 : pas 2, `composants-calibreur` ; temps 1 : L1, `gpu-L3` ; temps 2 à 4 : pas 7 |
| 4 | pas 8a, pas 8b (un temps par service) | ce design | ceux des pas 8a et 8b | leur lot de `presentation.md` fusionné |
| 5 | pas 2 `editeur-commandes` | ce design | ceux du pas 2 | pas 1 |
| 5 | L1 `reglages-hote` | `editeur-reglages.md` | `engine_host.rs` (neuf), `engine_settings.rs`, `config.rs`, `session.rs`, `command.rs`, `main.rs` | pas 2 ; le temps 0 du calibreur |
| 5 | pas 3 `editeur-lien` | ce design | `session.rs`, `command.rs`, `engine_host.rs`, `link.rs` (neuf) | L1 ; la demande C de `core.md` ; le second temps de `commandes-L3` |
| 5 | pas 3b `editeur-cadence` | ce design | ceux du pas 3b | pas 3 ; `mires.md` validé ; `mires-L6` |
| 5 | L2 `reglages-cible` | `editeur-reglages.md` | `settings_target.rs` (neuf), `config.rs` | L1 (« Global » : la demande A codée) |
| 5 | L2b `composants-reglages` (l'agent des composants) | `editeur-reglages.md` | `crates/t3dd_controls/src/widgets/{number.rs, slider.rs, setting.rs, marks.rs}`, leur ligne de `widgets.rs` | E2 |
| 5 | L3 `reglages-provenance` | `editeur-reglages.md` | `settings_origin.rs` (neuf), `config.rs`, `labels.rs` | L2 ; L2b |
| 5 | L4b `reglages-titres` | `editeur-reglages.md` | les fichiers de déclaration des crates qui déclarent des réglages, par exception accordée | L3 ; la demande B codée |
| 5 | pas 4, pas 5, pas 6 | ce design | les leurs (le pas 5 reprend `widgets/number.rs` après L2b) | §14.2 |
| 5 | L4 à L9 | `editeur-reglages.md` | `settings_*.rs` (neufs), `config.rs` ; L5 à L9 l'un après l'autre | leur table |
| 5 | L10 `reglages-banc` (un agent de mesures) | `editeur-reglages.md` | `bench/editeur-reglages/` | L2 ; pas 3b ; `mires-L6` |
| 6 | pas 8, 9, 10 | ce design | les leurs | leurs lots du moteur |
| 7 | pas 11, 12, puis les modules | ce design, puis le design de chaque module | les leurs | leur chantier |

**Les fichiers.** Comme un seul lot de cette file tourne à la fois, deux lots ne tiennent jamais le même
fichier en même temps : `config.rs`, `command.rs`, `session.rs`, `engine_settings.rs`, `shell.rs`,
`labels.rs`, `sample_data.rs`, `panels.rs`, `documents.rs` et `widgets/number.rs` passent d'un lot au suivant
dans l'ordre de la file ; un lot prêt pendant qu'un autre tourne attend sa fusion, puis reprend `develop`
avant de partir. Les bancs sont nommés un par un (`bench/editeur-au-repos/`, `bench/editeur-interface-locale/`
au pas 1 ; `bench/editeur-vue-3d/` au pas 10 ; `bench/editeur-reglages/` à L10) : aucun n'est tenu par deux
lots. L4b ne tient aucun fichier de l'éditeur ; ses fichiers de déclaration ne sont tenus par aucun lot
ouvert quand il part (l'agent qui conduit l'accorde).

## 15. Amendements

Avant l'amendement 1 (ci-dessous), aucun : ce design est un brouillon. Le 2026-12-03, après `d174565a`, sa seconde conformité (4 majeurs, 3
mineurs) est versée au corps et le design est accordé avec `editeur-reglages.md` (une seule vérité entre
les deux) : les bulles sous macOS éteintes par défaut au lot E2, sauf la bulle à courbes du compteur, et
une question au mainteneur (M1, §3.3, §9, §13.1, §13.4, §13.5) ; les six contradictions avec
`editeur-reglages.md` levées (M2 : `editor.setting.*` retirées au lot L1 au profit de `setting.*` dans la
cible choisie ; les réglages de l'éditeur aux lots E1 et E2 ; `editor-cadence` au seul pas 3b ; un seul
registre de commandes, ouvert au pas 3 ; `editor.settings.open` étendu une fois, au pas 2 ; le fil de
l'hôte au §5 et au critère du pas 8) ; les préférences de l'éditeur en Global (M3) ; les quatre allocations
d'un appel nommées à `commandes.md` (M4) ; m1 à m3 ; la file unique du §14.2, calibreur et composants
compris. Aucune promesse n'est retirée (DEC-264) ; le bloc « Validation » reste vide. **Réponse du
mainteneur du 2026-12-03** (questionnaire, « Les garder en attendant ») versée par l'architecte le même jour :
nos bulles gardées sous macOS et Windows d'ici le service du système, la bulle à courbes du compteur
comprise, `editor.tooltip.host = own` par défaut jusqu'au temps des bulles du pas 8b, qui le passe à
`system` ; la question du §13.4 retirée, tranchée (§3.3, §3.16, §9, §11, §12, §13.1, §13.4, §13.5, §14.1,
§14.2) ; rien d'autre ne change.

### Amendement 1 — ce que la finition de l'aperçu a fait (2026-12-05)

| | |
|---|---|
| **Écrit par** | l'architecte, le 2026-12-05, d'après la conformité de la finition (`.claude/worktrees/comptes-rendus/conformite/editeur-finition-2026-12-05.md`, M3 à M8 et m2) et le compte rendu de sa relecture complète (`.claude/worktrees/comptes-rendus/full-review-finition-2026-12-04.md`) |
| **Code lu** | branche `apercu/finition`, tête `90e4c6d5e` (`examples/p2-apercu/src/` : `app.rs`, `command.rs`, `navigation.rs`, `session.rs`, `theme.rs`) |
| **Repris** | le 2026-12-05 après sa conformité (`.claude/worktrees/comptes-rendus/conformite/editeur-amendement-1-conformite-2026-12-05.md` : G1, M1 à M8, m1 à m7, tous versés, mot pour mot sauf où dit ; décisions du conducteur sur G1, M3 et le point 7) |
| **Nature** | amendement de précision : il écrit ce que le code fait et ce que le conducteur a tranché en l'absence du mainteneur (DEC-090, DEC-277) ; **aucune promesse n'est retirée** (DEC-264) : chaque restriction est un écart suivi au §13.1, avec ce qui la lève |
| **Validé par** | DEC-233, par l'agent qui conduit, le 2026-12-05, après deux lectures de sa conformité (l'écart moyen et le mineur de la seconde versés mot pour mot), en l'absence du mainteneur (DEC-090) ; la question du §13.4 lui reste posée |

**Point 1 — un geste abandonné au début de la fabrication d'un monde (M3, M1).** Quand un monde
commence à se faire (`editor.swarm.add`, par la fenêtre, une touche, un menu du système, le terminal), les
commandes qui modifient le monde sont refusées (`editor.making`) jusqu'à sa fin. Ce qui était en cours se
traite selon sa nature :

- (a) **un geste tiré** — la position tirée dans son champ, une poignée de la vue, la couleur tirée dans le
  sélecteur — est **abandonné et remis en place** : l'entité reprend la valeur qu'elle avait au début du
  geste, écrite directement sur le monde (`app.rs` `give_up_edits`, puis `GivenUp::put_back` par
  `swarm.place` et `swarm.paint`), **sans commande, sans pas d'annulation, sans ligne de journal**.
  Décision du conducteur (DEC-090 ; DEC-277, la logique de l'éditeur étudié, non encore lue : `[à vérifier]` par le lecteur-spec,
  spec §18). Pourquoi pas une commande : la fabrication refuse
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
  moment où la fenêtre appelle la demande du monde, comme quand on quitte le champ (spec §18.5), chacun par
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
  promesse validée** d'EX-32 (« toute touche », spec §18.4 : une combinaison avec ou sans modificateurs est
  acceptée) : EX-32 passe à « en partie » (§2) et l'écart est suivi au §13.1. **Ce qui la lève, au pas 2**
  (la table des raccourcis en données de commandes) : une direction se lit par sa **touche physique**
  (`KeyEvent::physical_key` de winit, la place de la touche sur le clavier, que ni la disposition ni Maj ni
  Option ne changent ; documentation de winit 0.30.13, https://docs.rs/winit/latest/winit/event/struct.KeyEvent.html,
  lue le 2026-12-05) et par ses modificateurs autres que la touche d'accélération ; toute combinaison sans ⌘ ni Contrôle est alors acceptée, sauf une qui tient la touche
  d'accélération (elle serait la vitesse, pas une direction) ; ces deux refus restent, dits à la page et par
  `editor.bad_keys` : **une restriction durable d'EX-32, soumise au mainteneur à la validation de cet
  amendement (DEC-264)** ; elle est posée en question au §13.4, à son retour (DEC-090), l'écart restant
  suivi au §13.1. L'éditeur web lit déjà ses directions par la touche physique, sans
  modificateur (`shared/domain/shortcut.ts`, `DEFAULT_MOTION`, commit `7a9fe9d0`) : le moteur fera plus ;
- (b) **Maj accélère, et reste une touche fixe d'ici le lot E2** (choix du conducteur au tour 1 de la
  relecture, tranché ici). L'éditeur web garde lui aussi Maj gauche, fixe (`shared/domain/shortcut.ts`, `DEFAULT_MOTION`, commit
  `7a9fe9d0` : les touches du vol n'y ont aucune surcharge), avec un facteur 3 réglable de 1 à 10.
  **Tranché : une touche en dur (règle 10), pas un raccourci du vol.** Raison : la spec §18.4 fait valider une capture par la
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
nature, prend la classe `destroy` (`commandes.md` §3.4, la marque de DEC-270), si bien qu'un appel par nom
(terminal et MCP au pas 3) demande l'accord comme l'alerte de la fenêtre ; sa réponse et le journal disent
« cette action ne peut pas être annulée ». `editor.entity.remove` reçoit `destructive` avec son retour
`way_back = step` dès que `t3dd_command` admet `destructive` hors de `external`, comme `commandes.md` §3.3
l'écrit (amendement 43, point 60 (a)) ; d'ici là, l'écart est au §13.1 et la demande au §13.5. (Décision du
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
conformité de l'amendement (m7), `editor.navigation.speed_choices` (les douze vitesses du web), la liste
« Vitesse » de l'aperçu n'en offrant que cinq (écart au §13.1, lot E2). Les bornes
marquées « choix de l'architecte » ne viennent d'aucune source : elles encadrent largement le défaut et se
changent par amendement si un usage le demande. Aujourd'hui ce sont des constantes nommées de `theme.rs` :
c'est l'écart B déjà déclaré (« les valeurs sont des constantes ou des options de lancement »), qui se
ferme au lot E2 avec les autres réglages `editor.*` (§13.1, une ligne à part pour la navigation).

**Point 5 — le suivi (M7, M8).** Les quatre décisions prises en l'absence du mainteneur (point 1 (a), point
2 (a), point 2 (b), point 1 (c)) et la liste des écarts C restants, un par un avec ce qui les ferme, sont
écrites en tête de « Où on en est » de `docs/plan/ETAT.md`, le 2026-12-05 (DEC-090, DEC-266).

**Ce que l'amendement touche** : §2 (EX-32), §3.3 (la bulle), §3.6 (le nombre de commandes), §9 (le tableau
des commandes, l'inventaire des gestes sans commande, la table « Réglages », les constantes gardées),
§13.1 (six lignes), §13.4 (une question au mainteneur), §13.5 (`commandes.md`), §14.1 (E0, E2), §14.2
(pas 2, 5 et 6). Rien d'autre ne change ; le statut
et le bloc « Validation » ne changent pas.

### Amendement 2 — ce que le lot E1 a fixé dans `t3dd_controls` (2026-12-05)

| | |
|---|---|
| **Écrit par** | l'architecte, le 2026-12-05, d'après la conformité finale du lot E1 (`.claude/worktrees/comptes-rendus/conformite/e1-editeur-composants-conformite-finale-2026-12-05.md`, m4, m6 et M1) et l'entrée de `docs/plan/ETAT.md` du 2026-12-05 « ce que E1b doit faire dans l'éditeur » |
| **Code lu** | la branche `lot/P3b-editeur-composants`, fusionnée dans `develop` (`3024454fd`) : `crates/t3dd_controls/src/{widgets.rs,widgets/clipboard.rs,text.rs,settings.rs}` |
| **Nature** | amendement de précision : il écrit ce que le code a fixé et que l'esquisse du §4 et la table du §9 ne disaient pas ; **aucune promesse n'est retirée** (DEC-264) ; ce qui reste à faire est confié au lot E1b |
| **Validé par** | DEC-233, par l'agent qui conduit, le 2026-12-07, après la conformité finale du lot E2 et sa seconde lecture (`.claude/worktrees/comptes-rendus/conformite/e2-conformite-2-2026-12-07.md` : « validables tels quels »), en l'absence du mainteneur (DEC-090) |

**Point 1 — le §4, ce que l'API publique est devenue.** L'esquisse du §4 reste juste dans sa forme ; trois points d'entrée ont gagné ce que l'éditeur et le jeu doivent lire du système, car les composants ne nomment aucun système (§3.2, « Sur toutes les plateformes »).

- `Look::chart(values: &LookValues, system: &SystemLook, scale: f64) -> Look` (et non plus `chart(values, scale)`). `SystemLook { buttons: bool, title_bar: f64 }` dit ce que l'hôte a lu du système : si le système met les boutons d'une fenêtre dans sa tête (`buttons`), et la hauteur de la barre de titre qu'il dessine sur une fenêtre autre que la principale (`title_bar`, en points). Son défaut est un système qui ne dessine ni l'un ni l'autre : la tête d'une fenêtre dessine alors ses propres boutons, à sa fin. L'hôte le garde et le repasse à chaque fois qu'il refait le `Look` (une densité, un réglage changé) ; il ne le perd jamais.
- `Text::load(path: Option<&Path>, values: &TextValues) -> Text` (la police donnée par `--font`, puis `editor.font.path`, puis la police du système demandée à Fontique) et `Text::apply(&mut self, values: &TextValues) -> bool`, que l'hôte appelle quand un réglage `controls.text.*` change ; elle dit si quelque chose a changé, et ce qui a été mis en page avec le texte doit l'être de nouveau. Elle ne vide que ce que le réglage touche : le poids d'un texte léger et les bornes des icônes ne touchent ni ligne ni glyphe.
- `SystemClipboard { put: fn(&str), text: fn(usize, bool) -> Option<String> }` et `use_system_clipboard(SystemClipboard) -> bool` : l'hôte donne le presse-papiers du système une fois, à l'ouverture (la lecture est bornée par `kept_units`) ; une seconde remise est refusée. Sans elle, chaque champ copie dans un presse-papiers propre à son fil : le copier-coller avec les autres applications est coupé.

**Point 2 — le §9, les réglages du texte.** À la table « Réglages », ligne `controls.text.mono_family` : elle prend effet **aussitôt** (par `Text::apply`), non au rechargement. Trois familles de réglages que la table ne nommait pas, déclarés dans le domaine `controls.text` avec leur défaut, leurs bornes et leur origine :

| Réglage | Type | Défaut | Portée | Prise d'effet |
|---------|------|--------|--------|---------------|
| `controls.text.han_fallbacks` | liste de textes | les familles de repli pour les idéogrammes que le système donne (une qu'il n'a pas est passée) | utilisateur | immédiat |
| `controls.text.mono_fallbacks` | liste de textes | les familles de repli de la police à chasse fixe | utilisateur | immédiat |
| `controls.text.cache_*` (`cache_layouts`, `cache_direct`, `cache_hinters`, `cache_glyphs`, `cache_coverage_bytes`, `cache_growth`, `cache_regrets_share`, `cache_icons`, `cache_icon_bytes`) | entiers | les bornes que l'éditeur avait (`text.rs`, les constantes `CACHE_*`) | **poste** (voir ci-dessous) | immédiat |

Les valeurs exactes sont celles de `crates/t3dd_controls/src/settings.rs`, qui est la source ; ce tableau en dit la portée et la prise d'effet. **Les bornes des caches (m6)** sont des bornes de mémoire : elles dépendent de l'écran et de la machine, non d'une préférence de la personne. Leur portée est donc « poste », et non « utilisateur » comme le code les a déclarées ; leur page, dans la fenêtre des réglages, n'est pas « Apparence » parmi les couleurs mais une section à part, « Mémoire du texte » (ou, à défaut d'une page « avancé » du web, la dernière section d'Apparence, nommée), et la page du web (`editeur-reglages.md` §3.6) la montre ainsi. La déclaration (`scope`, `category`) se corrige au lot E1b, dans `crates/t3dd_controls/src/settings.rs`, accordé à lui pour cette seule retouche. Deux limites dites, que le code a laissées : les deux listes de repli n'ont ni nombre maximal d'entrées ni longueur de nom (m7 : une borne se déclare dès que `SettingList` le permet) ; et `controls.text.han_fallbacks` n'est pris que par la clé du script : une mise en page qui passerait une langue ne l'emploierait pas (aucune n'en passe aujourd'hui ; le lot E2 le voit avant d'en passer une).

**Point 3 — le §14.1, la ligne E1b : ce qu'elle doit en plus.** La ligne E1b dit « ses lignes `use`, les arguments `&dyn`, les `LookValues` par défaut ». Elle y ajoute, parce que le lot E1 a changé ce que les composants font avec leurs valeurs par défaut, et que « aucune retouche ne change ce que l'on voit à l'écran » (§14.1) tient d'abord à ceci. Chaque point a son essai, côté éditeur :

1. **Le `SystemLook`.** À l'ouverture, l'éditeur lit du système si les boutons d'une fenêtre sont dans sa tête et la hauteur de sa barre de titre ; il les met dans un `SystemLook`, le passe à chaque `Look::chart` (à chaque densité, à chaque réglage changé) et ne le perd jamais quand le `Look` est refait (E2 le refait quand `controls.look.*` change). Essai : sous macOS, avec le défaut lu du système, la tête d'une fenêtre secondaire ne dessine aucun bouton ; sans quoi ils sont dessinés deux fois.
2. **Le presse-papiers.** L'éditeur donne le presse-papiers du système par `use_system_clipboard`, une fois à l'ouverture, la lecture bornée par `kept_units`. Elle reprend la lecture du presse-papiers de macOS que l'aperçu faisait lui-même. Essai : un texte copié dans un champ se colle dans une autre application, et l'inverse.
3. **Le texte.** L'éditeur charge le texte par `Text::load(chemin, valeurs)` et appelle `Text::apply` quand un réglage `controls.text.*` change, puis remet en page. Essai : changer `controls.text.size_body` change la taille de la ligne sans relancer. E2 le dit pour `controls.look.*` ; il le dit aussi pour `controls.text.*`.
4. **Les essais repartis vers l'éditeur**, à réécrire là-bas : les teintes `TINT_PLAYER` (l'encre de l'accent `0x6193f3`) et `TINT_LIGHT` (l'avertissement), avec les constantes `TAB`, `ACCENT_INK`, `TINT_LIGHT` et `TINT_PLAYER` gardées dans le thème de l'éditeur ; le mot « Catégorie » (l'essai `the_list_at_the_end_of_the_bar_keeps_one_category_by_a_surface_of_its_own` compare à un texte écrit en dur : l'égalité avec `labels::Label::PlaceCategory` en français est à vérifier côté éditeur) ; et la fenêtre des licences, qui nomme l'ensemble des icônes (`the_window_of_the_licences_names_the_set_of_the_icons`, avec `sample_data::LICENCES`).
5. **La densité serrée** garde les valeurs 388 et 268 (`FIELD_FOLD_ROW`, `FIELD_YIELD_ROW`), gardées dans le texte de leurs constantes, pour `editor.look.density` (E2).

La ligne E1b du §14.1 renvoie à ce point ; son critère de fin gagne les cinq essais ci-dessus.

**Ce que l'amendement touche** : §4 (esquisse de `Look`, `Text`, `SystemLook`, `SystemClipboard`), §9 (la ligne `controls.text.mono_family`, les réglages `han_fallbacks`, `mono_fallbacks` et `cache_*`), §14.1 (la ligne E1b). Rien d'autre ne change ; le statut et le bloc « Validation » ne changent pas. À valider par DEC-233.

### Amendement 3 — les aides d'essai de `t3dd_controls`, et les réglages du moteur dans l'éditeur (2026-12-06)

| | |
|---|---|
| **Écrit par** | l'agent qui conduit, le 2026-12-06, d'après la relecture complète du lot E1b (branche `apercu/relecture`, `82da0188b`…`e45cb6844`) et la demande du mainteneur du 2026-12-06 : « mettre l'éditeur à jour si des réglages sont ajoutés au moteur » |
| **Nature** | amendement de précision ; **aucune promesse n'est retirée** (DEC-264) ; aucun `unsafe` |
| **Validé par** | DEC-233, par l'agent qui conduit, le 2026-12-07, après la conformité finale du lot E2 et sa seconde lecture (`.claude/worktrees/comptes-rendus/conformite/e2-conformite-2-2026-12-07.md` : « validables tels quels »), en l'absence du mainteneur (DEC-090) |

**Point 1 — l'option `test-support` de `t3dd_controls`.** Les aides d'essai des composants (les comptes de mise en page et de mise en forme du texte, `Shelves::part_rect`, `WALKS`, `TreeRow::name_rect`, `Canvas::clip_of` et `pixels_mut`, `Toolbar::due`, `widgets::test_kit`) sont ouvertes aux essais des autres crates par une option de crate, `test-support`, sans dépendance, sous `cfg(any(test, all(feature = "test-support", debug_assertions)))` (accordé le 2026-12-06 au code de la branche et à la règle de `docs/regles/07-conventions-rust.md`, « Les aides d'essai partagées entre crates » ; la première écriture disait `cfg(any(test, feature = "test-support"))`, contraire à la phrase qui suit). **Où elles vivent** (m-6 de la troisième lecture) : à côté du type qu'elles fabriquent, règlent ou comptent, la forme que la règle admet, chacune sous les deux barrières : dans `crates/t3dd_controls/src/canvas.rs` (`Canvas::clip_of`, `pixels_mut`), `src/text.rs` (les comptes de mise en forme du texte), `src/widgets.rs` (les comptes de mise en page, `TreeRow::name_rect`, et la réexportation de `WALKS`), `src/widgets/category.rs` (`Shelves::part_rect`, le compteur `WALKS` et son incrément dans le code de la liste, l'incrément lui-même sous les deux barrières), `src/widgets/toolbar.rs` (`Toolbar::due`), et le module `src/widgets/test_kit.rs`, tout entier sous elles ; aucun de ces comptes n'existe dans un build livré. Seuls les `[dev-dependencies]` d'une crate qui les emploie la demandent : un build livré n'en bâtit rien. Ainsi les essais de l'éditeur prouvent « rien n'est remis en page » par le compte de mises en page, et non par la seule absence d'allocation, que des caches chauds ne distinguent pas ; et l'éditeur ne recopie aucune aide d'essai des composants (DEC-265). Même règle que l'option `hold-on-gpu` de la frontière Metal (`gpu.md` amendement 30 ligne 6) : deux barrières, chacune suffisante — hors des essais de la crate elle-même, tout ce qu'elle ouvre n'existe que sous `all(feature = "test-support", debug_assertions)`, et seule une dépendance d'essai la demande.

**Point 2 — l'éditeur inscrit tous les réglages du moteur.** La fenêtre des réglages lit un registre que l'éditeur fait à l'ouverture comme le moteur le fait (§9) : il y inscrit **tous** les jeux de réglages que déclarent les crates du moteur, d'une seule liste (`engine_settings::inscribed`), chaque jeu pour le module que son domaine nomme. Un jeu laissé dehors l'est par une liste nommée, chacun avec sa raison (`LEFT_OUT` ; aujourd'hui `controls.look_values`, qui attend le lot E2). L'essai `every_set_a_crate_of_the_engine_declares_is_inscribed_or_left_out` (garde des sources de l'éditeur) échoue en nommant tout jeu déclaré par une crate du moteur que l'éditeur n'inscrit pas, et toute entrée périmée de la liste des jeux laissés dehors. Un lot du moteur qui ajoute un jeu de réglages le voit donc dans l'éditeur, ou fait tomber cet essai.

**Point 3 — le presse-papiers d'essai.** L'essai du copier-coller avec une autre application emploie toujours le même presse-papiers nommé, vidé à la fin par un gardien, sous un verrou de fichier du dossier temporaire pour que deux essais lancés en même temps s'attendent : le libérer demande un appel que la liaison employée (`objc2-app-kit` 0.3.2) n'expose pas sans `unsafe`, ce qu'un essai ne justifie pas (DEC-083) ; un seul presse-papiers reste donc inscrit, vide, et le fichier de verrou reste vide dans le dossier temporaire. La passe en fenêtre (copier-coller réel avec une autre application) se fait à la fin du lot, par l'agent qui conduit.

**Point 4 — ce que le code a fixé en plus.** (a) **Dépendances neuves de l'éditeur** : pour inscrire leurs réglages (point 2), `t3dd_module`, `t3dd_gpu`, `t3dd_input`, `t3dd_link` et `t3dd_mcp` (celle-ci sans ses options par défaut, donc sans serveur) : l'éditeur n'en appelle que les déclarations (`ModuleDefinition::declare`), jamais `prepare` : aucun appareil, aucun fil ; et l'option `NSRange` d'`objc2-foundation`, pour la lecture bornée du presse-papiers. Elles remplacent la phrase « aucune dépendance neuve » pour ce lot. (b) **Les modules d'inscription** suivent ce que fait le moteur (le module qui déclare le jeu), non le seul préfixe du domaine. (c) **La ligne « Taille du texte »** écrit `controls.text.scale` dans le registre ; ses bornes et son pas viennent du réglage. (d) **`--icons` et `--icon-bytes`** sont bornés à la lecture de la ligne de commande par la plage déclarée de `controls.text.cache_icons` et `cache_icon_bytes` : une valeur hors plage est refusée avec un message qui la nomme (`--icon-bytes 4096` l'est). (e) **La barre de titre** : quand la sonde du système échoue, sa hauteur retombe sur celle de macOS (28 points, barre standard d'une fenêtre à titre sans barre d'outils), et les boutons restent où la plateforme les met. (f) **La fenêtre des réglages** range chaque domaine sur sa page, les bornes des caches du texte dans la section « Mémoire du texte », et grise avec sa raison une ligne qui n'a pas d'effet dans l'éditeur.

### Amendement 4 — ce que le lot E2 a fixé : les réglages de l'éditeur, leurs prises d'effet, ses dépendances (2026-12-06)

| | |
|---|---|
| **Écrit par** | l'implémenteur du lot E2, à la demande de l'agent qui conduit (ses décisions du 2026-12-06 sur la relecture complète et la conformité finale du lot ; DEC-090, DEC-277) |
| **Nature** | amendement de précision ; **aucune promesse n'est retirée** (DEC-264) ; aucun `unsafe` |
| **Validé par** | DEC-233, par l'agent qui conduit, le 2026-12-07, après deux lectures de conformité du lot E2 (la seconde : `.claude/worktrees/comptes-rendus/conformite/e2-conformite-2-2026-12-07.md`, N1, N2 et m-a à m-f versés dans `4cd240e6b`) et trois tours de relecture complète de ses corrections, en l'absence du mainteneur (DEC-090) |

**Point 1 — un nom, jamais deux.** À la table « Réglages » du §9 : la ligne `editor.tooltip.delay_ms` se lit
`controls.look.tooltip_delay_ms` (déclaré au lot E1, le même délai) ; `editor.look.accent` se lit
`controls.look.accent`. Aucun des deux n'est déclaré une seconde fois. Une ligne d'exemple de la fenêtre des
réglages qui montre un réglage (les six de `sample_data::MIRRORED` : la langue → `editor.language`, le thème →
`editor.look.theme`, la densité → `editor.look.density`, l'accent → `controls.look.accent`, la réduction des
animations → `editor.look.reduce_motion`, la taille des poignées → `editor.chart.handle_size` ; et la taille du
texte → `controls.text.scale`) s'écrit par le nom du réglage seul : la fenêtre envoie ce nom et les mots du
réglage, et `preview.setting.set` ou `.clear` refuse le nom de la ligne en nommant le réglage. La ligne montre
ce que tient le réglage, quelle que soit la façon dont il a été écrit.

**Point 2 — l'apparence de la fenêtre.** `editor.look.theme` (`dark`, `light`, `system` : l'apparence du
système, **suivie pendant que l'éditeur tourne** : la fenêtre principale entend son changement et les chartes
sont refaites), `editor.look.density` (`comfortable`, `compact`) et `editor.look.reduce_motion` (`system` par
défaut, l'option d'accessibilité du système ; `on` ou `off`, réglés à la main, passent avant ; le web garde ce
réglage indépendant du système : un écart voulu au web, **choisi par le mainteneur** (« Suit le système
(Recommandé) », questionnaire du 2026-12-07), inscrit à la ligne 12 de la liste des écarts voulus au web). Les
valeurs du
thème clair et de la densité compacte des composants vivent dans `t3dd_controls`, un jeu chacune :
`controls.look_light.*` (§2.1 à §2.3 de la charte ; une couleur qu'elle ne redit pas garde sa valeur sombre) et
`controls.look_compact.*` (`control`, `tick`, `control_inline`, `gutter`, `indent`, `rail_button`,
`slider_rail`, `slider_thumb`, `label_max`, `tile_row`, `panel_head` aux valeurs de §2.7 ; 388 et 268 de l'amendement 2,
point 5) ; celles du cadre de l'éditeur dans `editor.chart_compact.*` (`rail` 42, `tab` 32, §2.7) et
`editor.chart_light.*` (vingt couleurs, §2.1 à §2.4, dont les seize teintes de sortes de fichier du thème clair).
`LookValues::themed` pose les variantes sur le `Look`. La tête d'un panneau (son titre, ses outils, le bouton qui
le ferme, `PanelHead`) a son réglage, `controls.look.panel_head` (`--sc-header` : 40 en confort, 28 en compact,
`controls.look_compact.panel_head`), distinct de la barre du haut de la fenêtre, `controls.look.title_bar`
(`--sc-title-bar`, 40 dans les deux densités ; essai
`the_variants_lay_their_values_and_a_picked_accent_derives_its_family`). Des gabarits de §2.7 **ne sont pas
dessinés** par l'éditeur aujourd'hui, donc sans réglage : `--sc-row-stacked` et `--sc-row-filled` (aucune ligne
à sous-titre ni à fond qui reste), `--sc-track-header` (pas de séquenceur). Un accent choisi par la personne dérive sa famille comme l'éditeur web
(`src/shared/domain/color.ts`, commit `7a9fe9d0`) : le texte posé dessus, le survol, la ligne choisie, par le
contraste de WCAG 2.2 calculé sur la courbe sRGB de `t3dd_math` ; un membre que la personne a réglé est gardé,
dans chaque thème. Les deux valeurs du web sont des réglages (`controls.look.accent_hover_step`,
`controls.look.hover_seen_ratio`, avec `controls.look.accent_soft_share` et `controls.look_light.accent_soft_share`).
**L'encre de l'accent** (`--color-accent-ink`) d'un accent choisi est calculée par la fonction publique
`t3dd_controls::variants::ink_for` : elle va vers le blanc ou le noir, **celui qui contraste le plus avec le
fond** (mieux que le web, qui choisit par la luminance et laisse un gris moyen sous 4,5:1), jusqu'au premier pas
lisible à 4,5:1 ; une encre que la personne a réglée (`editor.chart.accent_ink`, `editor.chart_light.accent_ink`)
est gardée. **La réduction des animations** : le `Look` porte `reduce_motion`, le seul point de passage des
transitions ; **l'éditeur n'en a aucune aujourd'hui** : la ligne est grisée avec sa raison (« aucune animation à
réduire pour l'instant ») et listée par `editor.unbuilt.list` (aujourd'hui `preview.unbuilt.list`), jusqu'à la première transition (essai
`the_appearance_lines_write_their_settings_and_show_what_they_hold`).

**Point 3 — tous les réglages neufs ou changés, par jeu.**

| Jeu | Réglages | Prise d'effet |
|---|---|---|
| `editor.*` | `most_boxes`, `growth`, `wheel_rows`, `key_turn`, `key_steps`, `log_lines` (les six `preview.*` devenus `editor.*`), `language` ; `zoom` et `swarm` | immédiat ; `zoom` et `swarm` au rechargement : chaque fenêtre de l'éditeur prend le zoom en s'ouvrant (sa taille, sa plus petite taille et la densité de ce qu'elle pose), le monde est fait à l'ouverture |
| `editor.history` | `depth` | **immédiat**, comme le §9 le promet : une profondeur plus petite oublie les plus anciens pas, l'historique se dit alors rogné |
| `editor.readout` | `period_ms`, `per_image` | immédiat (la période suivie en direct, le compte de fin aussi) |
| `editor.tooltip` | `host` (`own` par défaut ; `system` dit sur sa ligne « pas encore dans le moteur » et listé par `editor.unbuilt.list`, aujourd'hui `preview.unbuilt.list`, §14.1) | immédiat |
| `editor.click`, `editor.wheel` | `slop_px`, `points_per_step` | immédiat |
| `editor.window` | `open_maximized` | au rechargement (la fenêtre s'ouvre une fois) |
| `editor.window.default_size_pt` | `width`, `height` (un couple n'est pas un type de réglage : un domaine de deux réglages) | au rechargement |
| `editor.project`, `editor.font` | `path` | au rechargement (lus à l'ouverture) |
| `editor.present` | `images_in_flight` ; `assumed_rate_hz` ; `display_margin_ms` (4) et `close_wait_ms` (2000), neufs : la marge avant l'échéance d'une image et l'attente de la fin de l'appareil | `assumed_rate_hz` **immédiat**, comme le §9 le promet : chaque lien redemande la cadence de son écran, chaque fenêtre même après une qui échoue ; sur un écran qui n'en dit aucune, le pas du monde (`apply_step_facts` de l'ECS, l'ancre de cadence déplacée au premier pas non joué) et le quota, l'avance et le budget de la frontière prennent la valeur écrite dès l'image suivante (`Host::follow_rate`, essai `a_rate_assumed_written_between_two_images_takes_the_next_one`). La piste principale n'est jamais rouverte : ses tables sont dimensionnées une fois, à l'ouverture, pour la plus grande demande de toutes les cadences de la plage du réglage (24 à 1 000 Hz), si bien qu'aucun appel sans date n'est refusé, aucun joueur oublié, aucun pas renuméroté (une action datée au-delà de l'avance à la nouvelle cadence est refusée : elle est désormais plus loin dans le temps) ; le choix de suivre le réglage se fait sur l'écran de l'ouverture. Coût, avec les valeurs par défaut de `command.play.*` : 19 200 places d'actions datées au lieu de 9 600 à 60 Hz, et 1 600 places d'ordre au lieu de 640, soit 215 040 octets de plus (deux tables de 9 600 pointeurs de 8 octets, 960 entrées d'ordre de 64 octets), et seulement quand l'écran ne dit pas sa cadence ; les trois autres au rechargement (l'anneau d'images, les fils de présentation et l'appareil naissent à l'ouverture ; les suivre en direct coûterait pendant une image) |
| `editor.view` | `bands` (le compte exact de bandes), `threads_most` et `bands_per_thread` (la règle quand `bands` vaut 0) | au rechargement (les fils de la vue naissent avec elle) |
| `editor.measure` | `least_presented`, `most_idle_wakes` | immédiat (lus à chaque vérification d'une course mesurée) |
| `editor.navigation` | `fly_speed`, `speed_choices`, `boost_factor`, `boost_key` (`shift` ou `alt`), `orbit_turn_per_height`, `look_turn_per_point`, `walk_seconds_per_point`, `dolly_points_per_step`, `fly_step_most_ms` | immédiat (la vitesse de départ va aussitôt à la caméra) |
| `editor.camera` | `travel_most_m` | immédiat ; une commande appelée par son nom au-delà est refusée (`preview.too_far`, au pas 2 `editor.too_far`) ; le pas d'un geste de la fenêtre y est coupé, jamais refusé |
| `editor.look` | `theme`, `density`, `reduce_motion` | immédiat |
| `system_ui.full_screen` | `hold_head`, `reserve_menu_band`, `hover_signs`, `band_fill`, `exit_answer_wait_ms`, `exit_resend_span_ms` (`presentation.md` 16.7 et 16.17) | immédiat (les boutons replacés) |
| `editor.system_buttons` (neuf) | `pointer_recalls` (2), `settle_looks` (15), `settle_every_ms` (100) : les règles de l'éditeur pour suivre ses boutons et son plein écran ; **ni dans `system_ui`**, que `presentation.md` déclare | immédiat |
| `editor.chart` (neuf) | 152 réglages : couleurs, mesures, parts et listes du cadre de l'éditeur, chacun avec son origine (la charte quand elle donne le chiffre ; sinon la valeur de l'aperçu, dite comme telle) ; les bornes appariées rangées, les fondus gardant un écart, la direction de la lumière non nulle et le départ de la caméra dans ses bornes, en un seul endroit (`theme::Chart::of`) | immédiat : la charte est remplacée hors des images et lue sans verrou |
| `editor.chart_light` (neuf) | 20 couleurs du thème clair | immédiat |
| `editor.chart_compact` (neuf) | `rail`, `tab` | immédiat |
| `controls.look_light` (neuf) | 14 réglages (§2.1 à §2.3) | immédiat |
| `controls.look_compact` (neuf) | 13 réglages (§2.7) | immédiat |
| `controls.look` | `accent_hover_step`, `hover_seen_ratio`, `accent_soft_share`, `panel_head` (neufs) | immédiat |

`editor.navigation.boost_key` garde ses deux choix du §9 (`shift`, `alt`). Option sert aussi aux gestes de la
caméra avec un bouton (orbite, glissement, travelling) : **pendant un vol, si Option est la touche
d'accélération, elle accélère et ne lance aucun geste**, car aucune pression ne lance de geste pendant un vol, Option
tenue ou non : le geste qui tient le vol garde la souris ; hors d'un vol, elle fait les gestes comme toujours (essai
`the_key_of_the_boost_chosen_makes_the_flight_faster` pour l'accélération ; la pression pendant un vol, l'auto-essai
la joue par les événements de la fenêtre, au pas `PressInFlight` : le vol continue).

**Point 4 — le grisé.** La fenêtre des réglages grise, avec sa raison, toute ligne d'un ensemble du moteur que
l'éditeur ne lit pas (tous sauf ceux du registre, de l'éditeur et des composants), et la ligne « Réduire les
animations » (point 2) ; les ensembles de l'outil `t3dd_project` restent dans `LEFT_OUT` jusqu'à la demande du
§13.5. Chaque ligne grisée d'un réglage du moteur est listée avec sa raison par `editor.unbuilt.list` (aujourd'hui
`preview.unbuilt.list`), qui la lit dans la session : la commande est jouée à la frontière, l'hôte de l'éditeur
jouant les lectures que la frontière range (`play_boundary_reads`), et la fenêtre et la commande tiennent la raison
d'une seule règle, `EngineSettings::greyed` (essai `the_list_of_what_is_not_built_gives_each_setting_greyed_and_why`).
Chaque section d'un jeu de l'éditeur porte le titre que son jeu déclare (`editor(title = …)`), sur la
page que sa catégorie nomme.

**Point 5 — au §10, les dépendances.**

| Crate | Version | Licence | Pour |
|---|---|---|---|
| `arc-swap` | 1.9.5 (déjà dans l'espace de travail, pour `gpu.md`) | MIT OR Apache-2.0 (`rustversion` dans sa chaîne, même licence) | la charte de l'éditeur, remplacée hors des images et lue sans verrou ni allocation sur le chemin d'une image |
| `objc2-app-kit` | 0.3.2, option `NSPasteboard` | Zlib OR Apache-2.0 OR MIT | le presse-papiers du système (amendement 3, point 3) |
| `objc2-quartz-core` | 0.3.2 | Zlib OR Apache-2.0 OR MIT | l'horloge de Core Animation pour l'échéance d'une image |
| `t3dd_math` pour `t3dd_controls` | — | — | la courbe sRGB du contraste d'un accent (les maths viennent du socle) |
| `t3dd_base` pour `t3dd_controls` (jusqu'ici pour ses essais seuls) | — | — | le millième (`t3dd_base::PERMILLE`) des parts que les composants gardent en millièmes : un seul endroit pour ce nombre |

L'éditeur prend `muda`, `rfd`, `objc2-foundation`, `objc2-app-kit` et `objc2-quartz-core` de l'espace de travail
(`workspace = true`) ; les clés communes `objc2-foundation` et `objc2-app-kit` gardent leur version large : le
fichier `Cargo.lock` fixe la version, et d'autres designs tiennent ces clés. Les nombres partagés viennent du
socle et des composants : `t3dd_math::AXES`, `t3dd_base::{NS_PER_SECOND, MS_PER_SECOND}`, et
`t3dd_controls::numbers`, devenu public (les moitiés, la moitié `HALF`, les doubles, le retour en arrière, les
deux bouts d'un intervalle `SPAN_ENDS`, les trois canaux d'une couleur `RGB_CHANNELS`, chacun écrit là une seule
fois, la couche la plus basse qui le peut, `t3dd_math` gardant sa moitié pour lui ; son millième et ses axes, lus
du socle, restent à la crate) ; `numbers.rs` de
l'éditeur ne garde que ce que ni l'un ni l'autre ne nomme.

**Point 6 — demandes aux autres designs (§13.5).** À `presentation.md` : rien à déclarer pour l'éditeur ; les
trois règles de suivi des boutons restent à l'éditeur (`editor.system_buttons.*`). Si le service de
l'interface du système veut les reprendre, il les déclare sous ses noms et l'éditeur les lit, un nom chacune.

**Ce qui reste au pas 5**, comme le §2 le disait déjà : `editor.region` (EX-40) et `editor.layout.save_delay_ms`
(EX-22).

### Amendement 5 — une file occupée n'arrête jamais l'éditeur (2026-12-07)

| | |
|---|---|
| **Écrit par** | l'implémenteur du lot `P2-ecran-endormi` (branche `lot/P2-ecran-endormi`), le 2026-12-07, d'après l'auto-essai d'E2 tombé trois fois sur `gpu.queue_busy` (« the submission: refused by the bridge »), écran endormi ou verrouillé ; reporté sur la branche `apercu/relecture` par l'implémenteur du lot E2, qui l'applique, à la demande de l'agent qui conduit |
| **Nature** | amendement de précision de l'aperçu : il prend la reprise après `gpu.queue_busy` que `presentation.md` (amendement 18, ligne 5) donne à la présentation du moteur, et **s'en écarte sur quatre points**, dits et justifiés ci-dessous (« Ce qui diffère de `presentation.md` ») ; un réglage neuf (`editor.present.late_busy_retries`) et une phrase neuve de la bulle de la lecture du moteur ; **aucune promesse n'est retirée** (DEC-264) ; aucun `unsafe`, aucune dépendance neuve ; il emploie une fonction neuve du pont, `BridgeSurface::let_go_held` (`gpu.md` amendement 37, dans `develop`), point 4 |
| **Validé par** | DEC-233, par l'agent qui conduit, le 2026-12-07, après la relecture complète de la file occupée et sa conformité (`.claude/worktrees/comptes-rendus/conformite/e2-file-occupee-conformite-2026-12-07.md`, G1, M1 à M3 et les mineurs versés ; `let_go_held` du pont fusionné, `gpu.md` amendement 37), en l'absence du mainteneur (DEC-090) |

**Le défaut.** Toutes les fenêtres de l'éditeur présentent par **un seul appareil et une seule file** (`presenter.rs`, `Gpu`) ; chaque fenêtre a son fil de présentation, et chacun envoie son image à la file. La file n'accepte qu'un envoi à la fois : le second, au même instant, est refusé par `gpu.queue_busy`, sans rien faire (`gpu.md` §10, invariant 6). Ce refus est **passager** : il dit « refais l'envoi quand le jeton est rendu », et le jeton n'est tenu que le temps de quelques appels qui n'attendent jamais. Or `WindowScreen::show` le traite comme une faute : il rend une erreur, le fil de présentation s'arrête, et l'éditeur avec lui. Deux envois tombent ensemble surtout quand **toutes les fenêtres se remontrent à la fois** : l'écran se rallume, la session se déverrouille, on revient sur le bureau de l'éditeur. Chaque fenêtre reçoit alors « n'est plus cachée » (`WindowEvent::Occluded(false)`), compose une image, relance son lien d'affichage, et tous les fils envoient au même rafraîchissement de l'écran. Sur une machine chargée, le fil qui tient le jeton peut en plus être suspendu par le système le temps d'une tranche, ce qui élargit la fenêtre. C'est ce qu'a montré l'auto-essai : 3 824 images en 81 s, 45 s sans image (écran éteint : rien n'est envoyé, comme il se doit), puis le refus au réveil.

**La règle.** `gpu.queue_busy` à l'envoi d'une image n'est jamais une faute du fil de présentation, et n'arrête jamais l'éditeur :

1. le lot de l'image est **gardé tel quel** : le pont laisse les lots intacts quand il refuse (`BridgeDevice::submit`, « refused, nothing native is done and `batches` is left as it was ») ; l'image de l'écran reste dans le lot, et l'image composée reste celle à montrer ;
2. le fil **cède son tour** (`std::thread::yield_now`, sans sommeil ni verrou) et **renvoie le même lot** (`Screen::send_again`) : rien n'est ouvert, repris ni encodé de nouveau ;
3. il recommence tant que **l'échéance de l'image** n'est pas passée : celle que le fil tient déjà pour le rafraîchissement en cours (`Screen::updated`, l'échéance de rendu donnée par le lien moins `editor.present.display_margin_ms`). Un rafraîchissement lu dans ce tour (le fil réveillé en retard, sur une machine chargée) garde en plus **au moins `editor.present.late_busy_retries` renvois** (8 par défaut, de 0 à 1 000), même son échéance passée : l'écran le montre au pire à son rafraîchissement suivant, il ne se remet pas au premier refus. Le fil s'arrête aussi de renvoyer dès qu'on lui demande de **finir** ou de **prêter sa surface** : il remet alors l'image ;
4. **remettre** l'image (`Screen::put_off`) : le lot est jeté dans sa réserve (`CommandPool::discard`, son refus ignoré comme à tout envoi refusé), et l'image de l'écran revient tenue à sa surface (P150 de `gpu.md`) ; puis les **seules images tenues** sont lâchées, par une seule fonction de l'éditeur, `let_go_held_images`, qui appelle `BridgeSurface::let_go_held` du pont et rend leur nombre : ni la génération de la surface, ni l'image de la dernière mise à jour, ni la file du lien ne sont touchées. Ainsi la mise à jour suivante, même arrivée pendant les renvois, présente dans **sa propre image**, avec son heure, et non dans l'image périmée ; sa propre image n'est jamais laissée sans être prise puis remplacée (`link_replaced`), et aucune mise à jour n'est jetée sans être comptée. `BridgeSurface::recreate` est écarté : il vide aussi l'image de la dernière mise à jour et la file du lien, et jetterait sans la compter la mise à jour arrivée pendant les renvois. `let_go_held` est dans `develop` (`gpu.md` amendement 37, F21, avec son essai dans le pont). L'image composée attend le rafraîchissement suivant, comme après `Shown::Later` ;
5. tout est **compté** dans les temps du fil (`PresentTimes::busy` : les envois refaits, les images remises, la plus longue suite de renvois **pour une image**, cumulée sur tous les rafraîchissements où elle a été envoyée, et les images de l'écran lâchées à la remise) ; les comptes de **chaque fenêtre qui présente** (la principale, les réglages, les fenêtres de l'éditeur, les panneaux détachés, le sélecteur de couleur et les fenêtres flottantes) sont additionnés et lus par **l'affichage des mesures** (la bulle de la lecture du moteur, une phrase de plus dès que la file a été occupée) et par **l'auto-essai** (sa ligne de fin les écrit).

Un autre refus du pont à l'envoi reste une faute, comme aujourd'hui. Sur le chemin d'un envoi accepté s'ajoutent une comparaison de ce que l'envoi rend, l'écriture du temps d'acquisition dans un champ (`WindowScreen::acquired_in`) et le test des renvois (`retries > 0`), sans allocation.

**Ce qui diffère de `presentation.md` (amendement 18, ligne 5), et pourquoi.** L'aperçu parle au pont (`t3dd_metal_bridge`) directement, pas à `t3dd_present` ; il garde la reprise de la ligne 5 (céder son tour, refaire l'envoi tant que l'échéance n'est pas passée, tout compter) et s'en écarte sur quatre points :

- (a) **l'échéance** vient de `editor.present.display_margin_ms` (l'échéance de rendu que donne le lien, moins cette marge), non de `present.acquire_timeout_periods` : l'aperçu n'a pas ce réglage, et son fil tient déjà, pour chaque rafraîchissement, l'échéance que le lien lui donne ; en prendre une autre ferait deux échéances pour une image ;
- (b) **un réglage neuf**, `editor.present.late_busy_retries`, là où la ligne 5 n'en ajoute aucun (m2) : un rafraîchissement lu après son échéance (le fil réveillé en retard, sur une machine chargée, le cas même qui a fait tomber l'auto-essai) serait sinon remis au premier refus, alors que l'écran le montre au pire à son rafraîchissement suivant ;
- (c) **l'image passée l'échéance est remise** au rafraîchissement suivant, non perdue et comptée `LostReason::PresentQueueBusy` : l'aperçu compose sur le processeur une image qui ne change que quand quelque chose change ; la perdre laisserait l'écran sur l'image d'avant jusqu'au prochain changement, parfois longtemps ; elle est comptée remise (`busy.put_off`) ;
- (d) **le même lot est renvoyé, puis l'image tenue est lâchée**, au lieu de garder l'image tenue et de refaire `acquire` puis `present` (P150) : renvoyer le lot ne refait rien (aucun encodage ni acquisition de plus), et lâcher l'image tenue à la remise fait présenter le rafraîchissement suivant dans sa propre image, avec son heure, au lieu de l'image périmée, dont l'heure est passée, tandis que l'image de la mise à jour suivante serait laissée sans être prise puis remplacée.

**Au pas 9**, quand `t3dd_present` présente les fenêtres de l'éditeur et que `present.*` remplace `editor.present.*` (« un nom, jamais deux », comme `images_in_flight` au §9) : la reprise devient celle de `presentation.md` ligne 5 ; `editor.present.late_busy_retries` est **retiré**, comme `images_in_flight` et `display_margin_ms`, sauf si la mesure montre qu'un rafraîchissement lu en retard doit garder ses renvois : la demande en est alors faite à `presentation.md` (§13.5), sous un nom de `present.*` ; les comptes de `PresentTimes::busy` deviennent ceux de `present.status`, `busy_retries` pour les envois refaits et `busy_lost` pour les images perdues à l'échéance (qui y remplacent les images remises), la plus longue suite et les images lâchées suivant la demande faite à `presentation.md` si l'on veut les garder.

**Ce qu'un écran éteint fait, et ne fait pas.** Écran éteint, verrouillé, ou fenêtre entièrement couverte, l'éditeur ne compose ni n'envoie rien (le lien d'affichage s'arrête, `Occluded(true)` met la fenêtre au repos : c'est déjà le code, et la règle de `presentation.md`, `present.occluded_policy = pause`) ; il ne rend jamais d'erreur pour cela. Au réveil, il reprend à la première image, sans faute même si toutes les fenêtres envoient ensemble. Unreal, quand sa fenêtre n'est plus visible, ne fait pas d'erreur non plus, mais continue de dessiner : l'image non présentable est ignorée sous Direct3D 12, rendue dans une texture de remplacement sous Metal, sans être comptée (`docs/specs/presentation-et-latence.md` §4.2 et `LAT-F16`) ; l'éditeur fait mieux : rien n'est dessiné pour rien, et chaque reprise est comptée.

**Essais demandés au lot qui porte `presenter.rs` et `handoff.rs`.** (a) `a_busy_queue_is_tried_again_until_the_deadline` : un `Screen` d'essai dont l'envoi rend `gpu.queue_busy` trois fois puis réussit ; l'image est présentée au même rafraîchissement, dans son image, trois renvois comptés, le lot fait une seule fois, le fil vit. (b) `a_queue_busy_past_the_deadline_waits_for_the_next_update` : l'envoi refusé jusqu'après l'échéance ; l'image est présentée au rafraîchissement suivant, comptée remise, jamais d'erreur. (b bis) `an_image_put_off_is_presented_into_the_image_of_the_next_update` : une mise à jour arrive pendant les renvois ; après la remise, elle montre l'image dans sa propre image, avec son heure, et aucune image d'un rafraîchissement n'est remplacée sans avoir été prise ; l'écran d'essai qui vide aussi la file du lien, comme `recreate`, fait tomber l'essai. (b) vérifie aussi que la plus longue suite compte les renvois de l'image sur ses deux rafraîchissements. (b ter) `a_fresh_update_read_late_still_sends_again` : le fil réveillé après l'échéance, la file occupée une fois, l'image part quand même. (b quater) `a_busy_queue_gives_way_to_the_end_of_the_thread` et `a_busy_queue_gives_way_to_a_lend_of_the_surface` : la file occupée ne retient pas un fil à qui l'on demande de finir, ni un fil à qui l'on demande sa surface, prêtée au tour suivant. (c) `two_windows_sending_at_once_never_end_a_thread` : deux fenêtres sur une même file, la première la garde jusqu'à ce que la seconde ait été refusée, à chaque tour : le télescopage est sûr, sans dépendre de l'ordonnancement ni d'une durée fixe ; aucun fil ne s'arrête, chaque image est montrée dans son tour. (d) l'auto-essai ajoute, la fenêtre des réglages ouverte, un pas « écran mis en veille puis rallumé » : toutes les fenêtres qui présentent sont cachées ensemble puis remontrées ensemble (seulement celles qu'il a cachées) ; il vérifie que la fenêtre des réglages est de nouveau ouverte et montrée, que l'auto-essai continue, et sa ligne de fin écrit les comptes de la file occupée. La remise réelle (`WindowScreen::put_off`) demande une vraie surface et n'a pas d'essai sans fenêtre : l'essai (b bis) en tient la règle sur un écran d'essai qui se comporte comme la surface (image tenue reprise avant celle du rafraîchissement, image non prise remplacée et comptée) ; `let_go_held` a son essai dans le pont.

**À côté, corrigé dans la frontière Metal, sans amendement** (dans `develop`) : sous Metal 3, l'envoi qui porte des attentes fabriquait son command buffer d'attente **sous le jeton**, et Metal fait attendre cette fabrication quand la file n'a plus de command buffer libre (« blocks the calling CPU thread when the queue doesn't have any free command buffers », fiche `makeCommandBuffer()` d'Apple) : une carte en retard faisait alors refuser par `gpu.queue_busy` tous les autres envois de la file. Le command buffer d'attente est maintenant fabriqué et écrit **avant** de prendre le jeton, et seulement validé sous lui, ce que l'invariant 6 de `gpu.md` promettait déjà (essai `metal3_wait_buffer_is_made_off_the_token`, rouge avant, vert après). L'éditeur n'envoie pas d'attente : ce n'est pas la cause de son arrêt, mais le même défaut sur le chemin du moteur.

**Ce que l'amendement touche.** Le §9 gagne la ligne :

| Réglage | Type | Défaut, et d'où il vient | Bornes | Unité | Portée | Prise d'effet | Dans le jeu livré |
|---|---|---|---|---|---|---|---|
| `editor.present.late_busy_retries` | entier | 8, **par raisonnement, à mesurer** : la file n'est tenue que le temps de quelques appels qui n'attendent jamais, et quelques tours cédés laissent finir l'envoi de l'autre fenêtre, bien en deçà d'une période de l'écran ; aucune mesure ne le dit encore : les comptes de l'auto-essai (`busy.longest_run`, la plus longue suite de renvois pour une image) en donnent la matière, au banc des fenêtres de l'éditeur (pas 1) ; retiré au pas 9 (ci-dessus) | 0 à 1 000 | renvoi | poste | rechargement (les fils de présentation le prennent à leur démarrage) | — |

L'échéance vient toujours de `editor.present.display_margin_ms`. La lecture du moteur gagne une phrase de sa bulle, dans toutes les langues de l'éditeur (`Label::ReadoutBusySays`). Le manuel (`docs/help/en/editor/editor.md`) dit le réglage et la phrase. La ligne du lot qui porte l'aperçu et son critère de fin gagnent la règle et les essais (a) à (d). Le statut et le bloc « Validation » ne changent pas.

### Amendement 6 — une fenêtre refusée par la file attend, elle ne tourne pas à vide (2026-12-07)

| | |
|---|---|
| **Écrit par** | l'implémenteur du lot `lot/E2-file-occupee` (branche du même nom, partie de `develop` à `7ebae1f34`), le 2026-12-07, d'après l'auto-essai du même jour : jusqu'à **863 renvois pour une seule image**, la file occupée |
| **Nature** | validé par le conducteur (DEC-233) ; amendement de vitesse (DEC-080) du point 2 de l'amendement 5 : l'attente active (`yield_now` puis renvoi, en boucle) devient une attente endormie, réveillée par la fenêtre qui rend le jeton ; un réglage neuf (`editor.present.busy_wait_most_us`) ; **aucune promesse n'est retirée** (DEC-264) : l'échéance, les renvois d'un rafraîchissement lu en retard, l'arrêt et le prêt qui priment, la remise et les comptes restent ceux de l'amendement 5 ; aucun `unsafe`, aucune dépendance neuve (`arc-swap` est déjà une dépendance de l'éditeur) ; **le pont n'est pas touché** (`gpu.md` ne change pas) |
| **Validé par** | DEC-233, par l'agent qui conduit, le 2026-12-07, après trois tours de relecture complète (simplify et code-review à chaque tour, les cas rares dans `.claude/full-review-notes.md`), la conformité du lot (`.claude/worktrees/comptes-rendus/conformite/e2-file-occupee-conformite-2-2026-12-07.md` : aucun grave, M1 et m1 à m8 versés dans `06cda1079`, « validable tel quel ») et l'auto-essai en fenêtre (327 étapes, 3 renvois au lieu de 887) ; les sources de l'étude sont citées de mémoire, comme le dit l'étude |

**Le défaut.** L'amendement 5 fait céder son tour au fil refusé (`std::thread::yield_now`) puis renvoyer, en boucle, jusqu'à l'échéance de l'image. Sur une machine dont des cœurs sont libres, céder son tour rend la main tout de suite : le fil renvoie des centaines de fois tant que l'autre fenêtre tient le jeton (863 renvois pour une image à l'auto-essai du 2026-12-07), un cœur brûlé pendant des millisecondes, au moment même où toutes les fenêtres se remontrent. L'essai `a_busy_queue_is_waited_for_never_turned_in_place` le montre : la première fenêtre tient le jeton 30 ms après le refus de la seconde, cinq tours ; l'ancienne boucle renvoie **47 275 fois** (essai rouge), la nouvelle **une fois par jeton rendu** (essai vert).

**L'étude (DEC-277 : le comportement d'Unreal et l'état de l'art, avant de choisir).**

- *Unreal* (source lu, la soumission de son interface Metal, comportement seulement) : les envois de plusieurs fils vont dans une file sans verrou que vide **un seul fil d'envoi**, réveillé par un événement du système quand on lui donne du travail, et qui se réveille de lui-même toutes les millisecondes faute de réveil ; sans ce fil, chaque fil qui envoie prend **un verrou** du système, et celui qui le trouve pris dort dans le verrou jusqu'à ce que le détenteur le rende. Les fenêtres y sont présentées l'une après l'autre par le fil de rendu. Jamais d'attente active, mais toujours soit un verrou, soit un fil de plus avec un réveil périodique.
- *L'attente sur un mot* : le futex de Linux (`futex(2)`, https://man7.org/linux/man-pages/man2/futex.2.html), `WaitOnAddress` de Windows (https://learn.microsoft.com/en-us/windows/win32/api/synchapi/nf-synchapi-waitonaddress), `os_sync_wait_on_address` de macOS 14.4 et plus (https://developer.apple.com/documentation/os/os_sync_wait_on_address) : le fil dort tant qu'un mot garde la valeur lue, et celui qui change le mot réveille les dormeurs ; la crate `atomic-wait` les enveloppe (https://github.com/m-ou-se/atomic-wait), avec de l'`unsafe` dedans ; *Rust Atomics and Locks*, chapitres 8 et 9 (https://marabos.nl/atomics/), en tire la règle : lire le mot, puis ne dormir que s'il n'a pas bougé, et aucun réveil n'est perdu.
- *Le parking* : `std::thread::park_timeout` et `Thread::unpark` (https://doc.rust-lang.org/std/thread/fn.park_timeout.html) donnent la même attente sans `unsafe` : un `unpark` fait avant le `park` le fait revenir tout de suite, et l'attente est bornée. WebKit et `parking_lot` (https://webkit.org/blog/6161/locking-in-webkit/, https://docs.rs/parking_lot) tournent quelques tours avant de dormir, parce que leurs verrous sont rendus en quelques dizaines de nanosecondes ; ici le jeton est tenu le temps d'un envoi à Metal (des microsecondes, une tranche entière si son fil est suspendu), bien au-delà de ce qu'un tour à vide rattrape : on dort tout de suite.
- *Metal* : une `MTLCommandQueue` accepte des envois de plusieurs fils, dans l'ordre de leur validation (https://developer.apple.com/documentation/metal/mtlcommandqueue) ; Apple conseille une file par appareil, partagée, et non une par couche. Le jeton du pont (`gpu.md` §10, invariant 6) n'est pas une limite de Metal : il ordonne les valeurs signalées ; son refus immédiat est voulu (aucun fil d'image n'attend dans le pont), et c'est à l'éditeur, qui seul sait qui d'autre tient le jeton, de bien attendre.

(Les adresses sont celles des pages de référence connues ; elles n'ont pas été rouvertes pendant le lot, l'implémenteur n'ayant pas d'accès au web.)

**Le choix, qui fait mieux que les deux.** Le fil refusé **dort sur un mot**, et la fenêtre qui rend le jeton le **réveille** : ni verrou (Unreal en prend un sans fil d'envoi), ni fil de plus ni réveil périodique (Unreal en a avec), ni tour à vide (l'amendement 5) :

1. toutes les fenêtres d'une file partagent un `TokenWait` (`crates/t3dd_editor/src/token_wait.rs`), tenu par `Gpu` : un mot (`given_back`, le compte des envois acceptés), le nombre de fils qui attendent, et la liste des fils de présentation de la file, remplacée entière quand un fil la rejoint ou la quitte (hors des images, `arc-swap`) et lue sans verrou ;
2. un fil lit le mot **avant** chaque envoi ; refusé, il se dit en attente, **relit le mot**, et ne dort (`park_timeout`) que s'il n'a pas bougé ; un réveil pour autre chose (une image remise, une mise à jour du lien) le rendort sans renvoyer ;
3. un fil dont l'envoi est accepté **lève le mot**, puis, si un fil attend, réveille **un seul** fil qui attend (le premier de la liste qui attend, réservé en baissant son drapeau par un échange atomique, pour que deux réveils n'aillent jamais au même fil ; puis `unpark`) : le jeton ne sert qu'un envoi à la fois, et réveiller tous les fils ferait refuser tous sauf un, puis les rendormir, autant de renvois que le carré des fenêtres ; un ajout et une lecture atomiques sur le chemin d'une image acceptée, rien de plus quand personne n'attend, aucune allocation ; aucun réveil n'est perdu (les quatre opérations sont séquentiellement cohérentes : ou bien le fil qui attend voit le mot levé, ou bien celui qui rend le jeton voit un fil en attente, et un `unpark` fait avant le `park` le fait revenir aussitôt) ; un fil qui n'a pas été choisi dort encore : celui qui l'a été envoie et rend le jeton à son tour, ou passe le réveil (point 6) ;
4. chaque attente est **bornée** par l'échéance de l'image (amendement 5, point 3) et par `editor.present.busy_wait_most_us` : un détenteur qui ne réveillerait personne (aucun aujourd'hui : dans l'éditeur, seuls les fils de présentation envoient à cette file) coûte au plus un renvoi par borne, jamais une boucle. Un rafraîchissement lu en retard garde ses `editor.present.late_busy_retries` renvois (amendement 5, point 3, inchangé), chacun après une attente endormie, finie par un réveil ou au plus tard à la borne `busy_wait_most_us`. Sans aucun réveil, huit renvois retiendraient l'image huit bornes (16 ms par défaut) : la relecture complète n'y a trouvé aucun chemin réel, puisque dans l'éditeur seuls les fils de présentation envoient à cette file et que chacun rend le jeton en réveillant le suivant ; ce cas théorique est noté ici, et le code ne le traite pas (décision du conducteur) ;
5. **l'arrêt et le prêt** de la surface réveillent l'attente (`Handoff::finish` et `Handoff::ask_lend` réveillent déjà le fil) ; le fil les lit **avant** le mot, pour céder sans renvoyer même si le jeton vient d'être rendu ; il remet l'image (amendement 5, point 4) et répond ; un fil qui a dormi relit toutes ses sources avant de se rendormir, le réveil qu'il a pris ayant pu être pour elles (la règle d'attente du fil, en tête de `handoff.rs`) ;
6. une attente qui finit sur le jeton rendu ou à sa borne est **toujours suivie d'un envoi**, qui sert tout réveil que le fil a reçu : rien n'est passé ; un fil qui **cède** (arrêt ou prêt) après avoir été réservé, sans envoyer, **passe le réveil** au fil suivant qui attend (`wait` dit s'il a été réservé : son drapeau, levé par lui, baissé depuis par un autre) ; un fil qui s'arrête quitte la liste par un garde (`Joined`, lâché avec ses tours, même sur une panique) et passe de même le réveil, **sans lever le mot** : il n'a rendu aucun jeton, et le fil réveillé dont le mot n'a pas bougé se rendort ;
7. un envoi qui échoue après avoir pu prendre et rendre le jeton (une erreur du pont, ou celle qui suit un envoi accepté, quand les pièces du lot reviennent mal à leur réserve, `presenter.rs`) **lève le mot** avant de rendre son erreur : aucun fil n'attend alors sa borne pour rien. Il est levé dans `handoff.rs`, à la sortie en erreur de tout envoi, ce qui couvre ce cas et tout autre.

Le pont n'est pas touché : réveiller depuis le jeton lui-même (`SubmitToken`, dans `t3dd_metal_bridge`) mettrait de la logique de l'éditeur dans une crate-frontière, qui n'enveloppe que Metal, et ajouterait un coût à chaque envoi du moteur ; l'éditeur sait, lui, que ses fils de présentation sont les seuls à envoyer à sa file.

**Essais.** `a_busy_queue_is_waited_for_never_turned_in_place` (deux fenêtres, le jeton tenu 30 ms après chaque refus, sans autre borne que l'échéance : de 5 à 10 renvois pour 5 jetons rendus ; rouge à 47 275 sous l'ancienne boucle) ; `the_end_of_the_thread_wakes_its_wait_for_the_token` et `a_lend_wakes_the_wait_for_the_token` (un fil endormi sur une file tenue pour toujours, l'échéance à 20 s : l'arrêt et le prêt répondent tout de suite, l'image remise) ; `a_token_given_back_wakes_one_window_not_all` (cinq fenêtres, chacune tient le jeton 5 ms, trois tours : au plus 15 renvois admis, 12 nécessaires, contre 30 quand tous étaient réveillés, essai rouge) ; `a_thread_ended_on_a_panic_leaves_its_queue` (rouge sans le garde) ; dans `token_wait.rs`, le réveil par le jeton rendu, au plus un fil réveillé par jeton (`a_token_given_back_wakes_one_thread_at_most`), le jeton rendu avant l'attente (pas de sommeil), la borne et l'échéance tenues (une échéance passée finit l'attente tout de suite), le fil qui cède avant de renvoyer même le jeton rendu (`a_wait_gives_way_before_it_sends_again`, rouge avant), le fil qui part sans lever le mot et qui passe le réveil (`a_thread_that_leaves_passes_a_wake_on`, rouge sans la ligne qui le passe) ; dans `handoff.rs` encore, `a_thread_reserved_that_gives_way_passes_the_wake_on` et `a_sending_that_fails_wakes_a_thread_that_waits` (points 6 et 7, chacun rouge sans la ligne qu'il garde), et aucune allocation pour rendre le jeton ni pour attendre. Les essais de l'amendement 5, (a) à (c), passent tels quels, l'attente bornée à 1 ms là où aucun détenteur ne rend le jeton.

**Ce que l'amendement touche.** Le §9 gagne la ligne :

| Réglage | Type | Défaut, et d'où il vient | Bornes | Unité | Portée | Prise d'effet | Dans le jeu livré |
|---|---|---|---|---|---|---|---|
| `editor.present.busy_wait_most_us` | entier | 2 000, **par raisonnement, à mesurer** : le fil qui rend le jeton réveille celui qui attend, et la borne ne sert qu'à un réveil qui ne vient pas : elle borne ce que coûte ce réveil perdu, sans rien supposer de la cadence de l'écran (l'échéance de l'image la coupe quand elle vient avant) ; les comptes de l'auto-essai (`busy.retries`, `busy.longest_run`) en donnent la matière, au banc des fenêtres de l'éditeur (pas 1) ; retiré au pas 9 avec `late_busy_retries`, sauf si la mesure le garde (la demande en est alors faite à `presentation.md`, §13.5) | 50 à 100 000 | µs | poste | rechargement (l'appareil de l'éditeur le prend à son ouverture ; la borne reste une valeur simple de `TokenWait`, sans atomique : un atomique sans personne pour l'écrire serait du code mort, et il viendra avec l'application d'un réglage en jeu) | — |

La ligne de `editor.present.late_busy_retries` (amendement 5) garde son défaut, ses bornes et sa promesse ; sa provenance, raisonnée, dit désormais que chaque renvoi tardif suit une attente endormie, finie par le jeton rendu par une autre fenêtre (une fenêtre réveillée par jeton) ou au plus tard à `busy_wait_most_us`.

Le point 2 de l'amendement 5 se lit désormais « le fil **attend, endormi, que le jeton soit rendu** (au plus `editor.present.busy_wait_most_us`, jamais au-delà de l'échéance), puis renvoie le même lot » ; ses quatre écarts à `presentation.md` restent, et un cinquième s'y ajoute : (e) la ligne 5 de l'amendement 18 de `presentation.md` cède son tour ; l'éditeur attend le réveil du détenteur, pour la raison dite ci-dessus. Le manuel (`docs/help/en/editor/editor.md`) dit le réglage. La ligne du lot qui porte l'aperçu (E2, §14) et son critère de fin gagnent la règle et les essais ci-dessus, comme l'amendement 5 y a versé les siens (a) à (d). Le statut et le bloc « Validation » ne changent pas.

### Amendement 7 — la première image ne prépare plus le texte (2026-12-07)

| | |
|---|---|
| **Écrit par** | l'implémenteur du lot `lot/E2-image-lente` (branche du même nom, partie de `develop` à `5c4dd5a6b`), le 2026-12-07, d'après l'écart ouvert (b) de `docs/plan/ETAT.md` : l'image la plus lente de l'auto-essai à 31 à 39 ms pour un temps d'image moyen de 8,4 ms |
| **Nature** | validé par : DEC-233, par l'agent qui conduit, le 2026-12-07, après la relecture complète du lot `lot/E2-image-lente` (les dernières retouches lues par lui, DEC-243) et l'auto-essai en fenêtre (327 étapes ; pire image du fil principal 16,43 ms au lieu de 37,41 ms, moyenne 7,99 ms, 125,1 images par seconde) ; amendement de vitesse (DEC-080) : un fil de plus, à l'ouverture seulement (§5) ; aucun réglage neuf, aucune valeur neuve ; **aucune promesse n'est retirée** (DEC-264) ; aucun `unsafe`, aucune dépendance neuve ; deux crates touchées, `t3dd_editor` et `t3dd_controls`, ce design étant celui de l'une et de l'autre (les composants, §3.5 ; amendement 2) : une fonction publique neuve dans chacun de `Canvas` et `Ground` (point « Le second défaut ») |

**La cause, mesurée.** L'image la plus lente de l'auto-essai est **sa première image**. Le compte « worst » de l'auto-essai prend le plus long temps de travail d'une image sur le fil principal, la première comprise. Les deux premiers essais du lot (journal `--events-log`, et une mesure provisoire du temps de chaque partie de l'image, retirée depuis) donnent, sur `develop` : première image **34,5 ms** et **34,7 ms**, toutes les autres images des premiers pas sous 16 ms. Elle se décompose ainsi (machine chargée, charge de 20 à 65) :

- `Text::prepare`, appelée par `place` à la première image : **15,1 à 15,8 ms**. Le texte est fait pour la densité de la fenêtre. Pour chaque style, il met en ligne un échantillon et trace les signes de l'interface (`reset`). Cela n'arrive qu'une fois par densité, mais toujours dans une image.
- La peinture de la couche, à froid : 16 ms, contre 10 ms la seconde fois à l'identique. L'écart vient des lignes des mots, mises en forme une première fois, et des pages de la couche prises au système une à une.
- La première copie de la couche dans l'image : 4 à 7 ms, contre 1 ms ensuite, car les pages de l'image composée sont prises une à une. Viennent aussi la première vue (4 à 8 ms) et la présentation.

Ni pipeline à compiler ni atlas de la carte : l'interface est composée par le processeur, et ses glyphes vivent dans un cache du processeur. Le changement de taille, l'ouverture de la fenêtre des réglages et le réveil de l'écran ne sont pas en cause dans les mesures faites : voir « Ce qui reste ».

**L'étude (DEC-277 : le comportement d'Unreal et l'état de l'art, avant de choisir).**

- *Unreal* (source lu, comportement seulement) charge ses polices à la demande. Dans l'éditeur, ce chargement est toujours synchrone : le chargement en tâche de fond n'est permis qu'hors de l'éditeur. Il est alors éteint par défaut, et un texte s'y mesure faux tant que sa police manque, puis l'interface est refaite. Les glyphes sont tracés à la demande pendant la peinture, sur le fil du jeu, dans des atlas vidés au-delà d'un nombre de pages : une saccade connue. La première image de son éditeur paie donc polices et glyphes sur son fil principal.
- *Le lancement d'une application* : Apple conseille de sortir du fil principal tout travail du lancement qui n'est pas l'affichage (« Optimizing App Launch », WWDC 2019, https://developer.apple.com/videos/play/wwdc2019/423/). Android précharge les polices et les ressources avant le départ d'une application, dans son processus père (Zygote). Chromium préchauffe les polices sous Windows sur un fil à part.
- *La mémoire touchée d'avance* : Linux prend les pages d'une projection au moment de la créer avec `MAP_POPULATE` (`mmap(2)`, https://man7.org/linux/man-pages/man2/mmap.2.html). Le même principe vaut pour un tampon écrit une fois hors du chemin chaud : la première image ne prend plus sa mémoire page à page.
- *Le travail fait avant la première image* : Flutter préparait ses shaders avant la première image (« warm-up »). Impeller les compile tous à la construction, pour qu'aucune image n'en paie (https://docs.flutter.dev/perf/impeller).

(Les adresses sont celles des pages de référence connues ; elles n'ont pas été rouvertes pendant le lot, l'implémenteur n'ayant pas d'accès au web.)

**Le choix, qui fait mieux qu'Unreal.** Ce dont la première image a besoin est fait **sur un fil à soi, pendant l'ouverture**, et prêt avant la première image (`crates/t3dd_editor/src/opening.rs`) :

1. Dès l'entrée dans l'ouverture (`App::start`), le fil `opening` lit les polices (`Text::load`). Il ne lui faut que les réglages du texte, déjà ouverts.
2. Une fois la fenêtre faite, sa densité (`scale_factor × zoom`, le calcul même de `place`) et sa taille sont envoyées au fil par un canal. Le fil prépare alors le texte à cette densité (`Text::prepare`) et fait les deux images de la fenêtre : la couche et l'image composée, chacune à la capacité du plus grand écran, mises à la taille de la fenêtre et écrites une fois.
3. Pendant ce temps, le fil principal ouvre l'appareil, la surface, le registre et la session, puis prend le tout (`join`) avant la première image. `place` trouve le texte prêt : `prepare` n'y coûte rien.
4. Si le fil ne peut pas partir, le même travail se fait sur le fil principal, comme avant. S'il s'arrête sans résultat, qu'il ait échoué ou qu'il ait fini sans rien faire, le fil principal refait tout (polices comprises) et l'écrit sur la sortie d'erreur et au journal : l'ouverture est plus lente, jamais refusée (`Told` garde pour cela les polices et les faits de la fenêtre ; `take` dit où le travail s'est fait, `MadeOn`). Une ouverture qui échoue avant la fenêtre laisse le fil finir seul : le canal fermé, il rend « rien ». Une ouverture qui échoue après la fenêtre rejoint le fil en le lâchant (`Drop` de `Told`) : aucun fil ne reste à tourner.

Les deux bénéfices sur Unreal : rien de tout cela ne tombe dans une image, et chaque texte se mesure juste dès la première image, sans police qui manque ni interface refaite. Aucun verrou, et rien sur le chemin d'une image : le fil ne vit que pendant l'ouverture. Le journal (`--events-log`) écrit une ligne `opening:`, qui donne l'endroit où le travail s'est fait (le fil à soi, le fil principal faute de fil, le fil principal après un fil échoué ou fini sans rien faire), le temps de lecture des polices, le temps de préparation du reste et l'attente du fil principal.

**La mesure, avant et après** (MacBook Pro M2 Max, macOS, Metal ; machine chargée par d'autres compilations, charge de 17 à 41 ; chiffres d'alerte, pas de référence ; `t3dd-editor --seconds 1 --events-log …`, lancés tour à tour, avant puis après ; « avant » est `5c4dd5a6b`, « après » la tête du lot) :

| | Avant | Après |
|---|---|---|
| Temps de travail de la première image (14 lancements chacun) | 44,5 à 52,8 ms (médiane ≈ 48,5 ms) | 25,7 à 35,2 ms (médiane ≈ 30 ms) |
| Ouverture jusqu'à la première image présentée (6 lancements chacun) | 216 à 335 ms (médiane ≈ 228 ms) | 172 à 230 ms (médiane ≈ 180 ms) |
| Attente du fil principal pour le texte | — | 0 à 6 ms (polices lues en 43 à 65 ms, le reste fait en 22 à 31 ms, pendant l'ouverture) |

L'auto-essai final (`--self-test`, tête du lot) **passe** : 327 étapes. Sa première image prend **15,6 ms**, contre 34,5 ms sur `develop` au premier essai du lot. Son « worst » en est **inexploitable** (6 626 ms) : la fenêtre était couverte presque tout du long (10 484 images composées, 486 présentées), la charge de la machine allait de 40 à 65, et des images de pur calcul y prennent des secondes, ce qui veut dire que le fil n'était pas servi. Le même effet a bloqué les deux premiers essais : au premier, une application en plein écran ; au second, la fenêtre sans images. **À remesurer** sur une machine calme, fenêtre devant.

**Ce qui reste** (constaté, non corrigé ici) :

- Le reste de la première image : la mise en forme des mots, à froid (environ 5 ms), et la première vue (bandes et profondeur prises une à une). La vue provisoire part au pas 10. Les mots suivront la couche repeinte par morceaux au pas 1.
- Une image après un agrandissement à 2880×1800 : 11 à 16 ms aux deux premiers essais, 41 à 75 ms au troisième, sous charge. La couche y est repeinte entière, ce que le pas 1 (§14.2) corrige déjà. Le remplissage des pixels neufs de la couche, écrits deux fois, est corrigé par ce lot, à la demande du conducteur : voir « Le second défaut ».

**Le second défaut : la couche agrandie, écrite deux fois** (décision du conducteur, DEC-080 : un défaut de vitesse se corrige). Quand la fenêtre grandit, `paint_layer` appelait `Canvas::resize`, qui écrit à zéro chaque pixel gagné, puis `Ground::window`, qui pose aussitôt le fond de la fenêtre sur toute la couche : en plein écran (4112×2658), environ 44 Mo écrits deux fois.

- *La correction* (`t3dd_controls`, sans `unsafe`). La réserve de pixels d'un `Canvas` ne rétrécit plus : elle garde tout ce qu'elle a écrit, et l'image en est le début, `width × height` pixels (`bytes`, `paste`, `lay_over` et `pixels_mut` n'en lisent que ce début). `Canvas::resize` garde sa promesse : les pixels gagnés sont remis à zéro. La fonction neuve `Canvas::resize_filled(width, height, color)` met la taille et pose `color` sur tous les pixels en une seule écriture, sans remise à zéro préalable. Seule la réserve jamais écrite est prise au système, comme avant. Le composant neuf `Ground::window_sized(canvas, look, (width, height))` pose le fond de la fenêtre ainsi, et `paint_layer` l'emploie à la place de `resize` suivi de `Ground::window`. Le fond est posé dans le même appel que la taille : aucun pixel de l'ancienne image ne peut rester visible, ce que le code garantit par sa forme, sans contrat à tenir.
- *Ce qui n'est pas changé, mesure à l'appui.* J'ai essayé la même chose pour l'image composée (`copy_rows_around` : remettre à zéro seulement le trou de la vue et les rangées non copiées, puis copier le reste). C'était **plus lent** : 2,25 à 2,89 ms contre 1,50 à 1,68 ms. Sur cette machine, la remise à zéro d'un bloc entier met d'abord les lignes de la mémoire en cache sans les lire ; la copie qui suit écrit alors dans le cache, alors que sans elle chaque ligne doit être lue avant d'être écrite. La copie garde donc `resize`.
- *Mesure* (essai provisoire, retiré depuis : `t3dd_controls`, en release, médiane de 41 agrandissements de 320×200 à 4112×2658, trois passages, machine chargée, charge de 30 à 70, chiffres d'alerte) : couche agrandie et fond posé, **1,08 à 1,14 ms avant, 0,73 à 0,76 ms après** (environ −0,35 ms par agrandissement plein écran, soit −33 %) ; image composée inchangée (1,41 à 1,63 ms).
- *Essais* (`canvas::tests`) : `a_larger_size_filled_shows_no_pixel_of_before` vérifie qu'une image de 8×8 remplie de rouge, réduite à 2×2 puis agrandie par `resize_filled`, ne montre que la couleur posée, sans reprendre de mémoire, et de même au-delà de la réserve déjà écrite. `a_larger_size_gains_cleared_pixels` vérifie que `resize` garde sa promesse : seuls les pixels gardés gardent leur couleur, les gagnés sont à zéro.

**Essais.** `opening::tests` :

- `the_opening_is_ready_for_the_density_and_the_size_of_the_window` : le texte est prêt à la densité donnée et les deux images sont à la taille de la fenêtre, sur le fil comme sans lui.
- `the_text_made_on_its_thread_measures_as_the_one_made_here` : mêmes hauteurs de ligne et mêmes largeurs, sur le fil ou sur le fil principal.
- `an_opening_left_before_its_window_ends_its_thread` : le canal fermé, le fil rend « rien » et finit.
- `a_thread_that_stops_without_the_opening_leaves_it_made_here` : un fil qui échoue, et un fil qui finit sans rien faire, laissent tout fait sur le fil principal, à la bonne densité et à la bonne taille, et `take` le dit.
- `an_opening_let_go_after_its_window_joins_its_thread` : une ouverture lâchée après la fenêtre attend la fin de son fil avant de rendre la main.

**Ce que l'amendement touche.** Le §5 gagne une ligne : « **Un fil prépare l'ouverture** (`opening`, `opening.rs`). Il lit les polices, prépare le texte à la densité de la fenêtre et fait la couche et l'image composée à sa taille, pendant que la fenêtre, l'appareil, la surface et la session s'ouvrent. Il est joint avant la première image et ne vit que pendant l'ouverture. Ce fil dédié, court, reste un fil : l'ordonnanceur n'existe pas encore à ce moment. » Le §3.8 se lit désormais : « le texte de la fenêtre principale est fait pour sa densité pendant l'ouverture, hors du fil principal ; une fenêtre détachée sur un écran d'une autre densité a son propre cache de texte, fait à la première image et oublié quand plus rien n'y dessine ». Le §3.5 gagne : « le fond d'une fenêtre repeinte entière se pose avec sa taille (`Ground::window_sized`, sur `Canvas::resize_filled`), chaque pixel écrit une fois ; la réserve d'un `Canvas` garde ce qu'elle a écrit quand l'image rétrécit ». Le §9 ne change pas, faute de réglage neuf. L'écart (b) de `docs/plan/ETAT.md` (l'image la plus lente de l'auto-essai) se ferme pour sa cause trouvée, la première image. Il reste ouvert pour la remesure au calme.

### Amendement 8 — la toile lue par pixels, et le compte des pixels d'une couleur dans les essais, écrits une fois (2026-12-07)

Écrit par la session de la chasse aux doublons, branche `lot/doublons-3`, tour 4 ; validé par : DEC-233, par l'agent qui conduit, le 2026-12-07, après la relecture complète des corrections, la conformité courte de la reprise (aucun écart grave ; ses quatre écarts corrigés à `25a1d3cb3`) et `tools/check.sh` complet passé ; le numéro 7 est pris par `lot/E2-image-lente`. Amendement de précision : il écrit une fois ce que plusieurs endroits écrivaient chacun ; aucune promesse retirée (DEC-264), aucun réglage nouveau, aucun `unsafe`.

- `Canvas::pixels(&self) -> &[Pixel]`, publique : les pixels de la toile, rangée par rangée ; la lecture qu'écrivaient à la main `Glyph::picture` (`widgets/marks.rs`), les essais du texte, de la fonte et de la vue de l'éditeur (`bytes()` coupé en morceaux de quatre). Rien ne change de son coût : la même tranche, sans copie.
- `widgets::test_kit::count_of(canvas, color)`, dans les aides d'essai de l'amendement 3 : le nombre des pixels d'une couleur ; écrit une fois au lieu de `lit` (essais de `font.rs`) et de `count` (essais de `space.rs` de l'éditeur).
- Le court texte sur la pile des composants (`widgets::Small`, `SMALL_BYTES` octets) devient un alias du texte sur la pile du socle (`t3dd_base::StackText<SMALL_BYTES>`, `core.md` amendement 39 point 6), qui garde le début qui tient, coupé entre deux caractères ; `t3dd_controls` gagne donc `t3dd_base` parmi ses dépendances publiques (`public-deps` de son `Cargo.toml`), puisque le type paraît dans son API. Rien d'autre ne change : la même place sur la pile, le même texte coupé.

### Amendement 9 — chaque réglage du moteur a sa ligne, gardé par des essais de plus (2026-12-08)

Écrit par l'implémenteur du lot `E2-reglages-suivis`, branche `lot/E2-reglages-suivis`, à la demande de l'agent qui conduit (la règle du mainteneur du 2026-12-06 : tout réglage ajouté au moteur paraît dans la fenêtre Réglages du moteur, et un essai le garde). Validé par : DEC-233, par l'agent qui conduit, le 2026-12-08, après trois tours de relecture complète (les dernières retouches lues par lui, DEC-243) et la conformité du lot (`.claude/worktrees/comptes-rendus/conformite/e2-reglages-suivis-conformite-2026-12-08.md`, tout versé à `5855f1c0a`). Amendement de précision : il complète le point 2 de l'amendement 3 ; aucune promesse retirée (DEC-264), aucun réglage nouveau, aucun `unsafe`.

**Ce que la garde de l'amendement 3 laissait passer.** Elle tient les jeux de réglages (un jeu déclaré par une crate du moteur est inscrit, ou laissé dehors avec sa raison) ; elle ne voyait pas un réglage **à clés** dont l'éditeur ne nomme aucune clé : inscrit, il n'a aucune ligne. C'était le cas des niveaux du journal, `journal.level.*` : leurs clés étaient lues dans le journal du programme (`journal_channel_keys`), que l'éditeur ne fige jamais, donc vides. Et le compte « autant de lignes que de réglages » d'un essai de la fenêtre ne voyait ni une ligne en double qui en cache une absente, ni un domaine qu'aucune page ne nomme, rangé sans choix sur la page « Débogage ».

**Point 1 — les clés comme le moteur les fige, d'une seule écriture.** L'éditeur déclare les clés de `journal.level.*` et de `frame.family.*.budget_permille` par les mêmes fonctions que le moteur à son départ, qu'il appelle sur les modules qu'il inscrit, chacun sous le nom que sa crate exporte (`t3dd_gpu::MODULE_NAME`, `t3dd_input::MODULE_NAME`, `t3dd_link::MODULE_NAME` ; l'essai `the_name_of_each_module_is_the_one_its_manifest_gives` tient chacun égal au `name` de son manifeste ; ces constantes sont reportées dans `gpu.md` amendement 41, `presentation.md` amendement 21 et `commandes.md` amendement 55, brouillons, lu comme texte : l'éditeur ne lie pas `t3dd_project`, et cette crate d'outil ne peut prendre les modules en dépendance d'essai sans bâtir le GPU) : `ModuleDeclarations::journal_channels_of` (les canaux d'un module, chacun au niveau qu'il déclare et avec la constante qui le nomme), puis `t3dd_engine::settings::foundation::journal_channels` (les canaux de la fondation, puis ceux des modules) et `journal_level_keys(profil, canaux)` (une clé par canal, dans l'ordre des canaux) ; `ModuleDeclarations::family_budget_keys` (une clé par famille, avec le budget qu'elle déclare). Le moteur appelle les mêmes : `DeclaredModules::journal_channels`, `ModuleHost::family_budget_keys`, et `inscribe_every_set`, qui prend le profil de l'hôte et lit les canaux dans la table figée du journal, chacun tel qu'il a été déclaré au gel (`JournalChannel::declaration` : son module, son niveau déclaré et sa constante, gardés à côté du niveau en vigueur) : un second hôte du programme garde les canaux du premier, avec leurs niveaux déclarés. Les neuf niveaux du journal (huit canaux de la fondation, celui du GPU) ont donc leur ligne, sur la page « Débogage » que nomme leur domaine, grisée comme tout réglage que l'éditeur ne lit pas (amendement 4, point 4) ; l'essai `the_levels_of_the_journal_are_the_channels_of_the_foundation_and_of_the_modules` tient leur liste.

**Point 1 bis — le défaut de la clé d'un canal de module, par profil** (défaut du moteur corrigé au passage, antérieur à ce lot ; **décision du conducteur DEC-308, prise sous DEC-090, reportée au §4 et au §9 de `core.md` par son amendement 43, brouillon, qui se valide avec celui-ci**). Les clés de `journal.level.*` étaient toutes sans défaut propre : un canal qu'un module déclare à son niveau (`core.md` §4) prenait le défaut commun du réglage, `by_host(development = info, shipped = warning)` (`core.md` §9), et le journal mettait le canal à ce niveau-là au lieu du sien. La décision concilie les deux paragraphes : la clé d'un canal de module prend, **par profil**, en développement (et sans fenêtre, qui prend les défauts de développement) **le niveau déclaré** ; dans un jeu livré, **le moins bavard des deux**, le niveau déclaré ou le défaut de l'hôte (`warning`). Un module ne rend jamais un jeu livré plus bavard que l'hôte ; il peut le rendre plus silencieux. Un canal de la fondation garde le défaut du réglage pour l'hôte. **L'origine du défaut est une constante** : un module nomme le niveau de son canal par une constante, et la déclare par `ModuleDeclarations::journal_channel(nom, channel_level!(CONSTANTE))` (`ChannelLevel` : la valeur et le chemin de la constante pris des mêmes jetons, comme `key_default!`) ; la clé cite ce chemin (`GPU_CHANNEL_LEVEL` pour le GPU, documentée « Setting default (journal.level.gpu) »), ou, dans un jeu livré où l'hôte est le moins bavard, `t3dd_journal::settings::DEFAULT_SHIPPED_LEVEL` : la règle C-9 relève cette constante, et la range parmi les constantes non rapprochées tant que l'essai de son point 1 ne lit pas les défauts des clés (état de l'outil). `ChannelDeclaration` (`t3dd_journal`) porte ce chemin (`origin`, aucun pour un canal de la fondation), et la signature de `journal_channel` du §4 de `core.md` change en conséquence (`core.md` amendement 43). Essais : `the_level_a_module_declares_for_its_channel_is_the_default_of_its_key_by_profile` (`t3dd_engine` : un canal déclaré à info l'est en développement et sans fenêtre, à warning dans un jeu livré ; un canal déclaré à error l'est partout ; la fondation suit l'hôte ; chaque clé cite sa constante ; vu rouge sans la règle du jeu livré) ; `channel_levels_follow_the_freeze_and_their_changes` (`t3dd_journal` : la déclaration est gardée après un changement de niveau).

**Point 2 — un réglage à clés sans clé est dit.** Une liste d'essai, `WITHOUT_KEYS` (`engine_settings.rs`), nomme chaque réglage à clés dont l'éditeur ne connaît aucune clé, avec sa raison : `module.*.initial_state` (une clé par module que le projet prend, son défaut lu dans le manifeste du module : l'éditeur ne lit encore aucun manifeste, `editeur-reglages.md` §3.6, lot L4) et `frame.family.*.budget_permille` (aucun module inscrit ne déclare de famille aujourd'hui ; le premier qui le fait donne sa ligne au réglage, et l'essai demande alors de le retirer de la liste). L'essai `every_setting_of_every_set_inscribed_is_in_the_registry_or_said_without_keys` échoue en nommant tout réglage d'un jeu inscrit qui n'a aucune clé dans le registre de l'éditeur sans être dans cette liste, et toute entrée de la liste qui a une clé depuis ou qu'aucun jeu ne déclare plus.

**Point 3 — une ligne, une seule, sur la page qui nomme son domaine.** L'essai `every_setting_of_the_registry_has_one_line_on_the_page_that_names_its_domain` (fenêtre des réglages) remplace le compte : pour chaque réglage du registre, par son nom, une seule ligne, la sienne ou la ligne d'exemple qui l'écrit ou le montre (amendement 4, point 1) ; chaque ligne d'exemple qui nomme un réglage (la taille du texte, `MIRRORED`) en nomme un du registre, et chaque entrée de `MIRRORED` une ligne d'exemple : un réglage renommé dans le moteur fait tomber l'essai ; la sienne sur la page que donne `named_page` (une seule écriture, pour la fenêtre et l'essai : la page dont la table `PAGES` nomme le domaine ; un réglage de l'éditeur : la page que nomme sa catégorie) ; et quelques domaines sur la page écrite dans l'essai (le journal sur « Débogage », le GPU sur « Rendu »…), pour qu'un domaine mis sur une mauvaise page tombe aussi. Un domaine neuf qu'aucune page ne nomme fait tomber l'essai, en le nommant, au lieu d'aller sans choix à la page de repli : le lot qui l'ajoute choisit sa page dans `PAGES`, suivant la logique des domaines voisins, jusqu'aux pages tirées des déclarations (`editeur-reglages.md` §3.6, lot L4), qui retirent la table et ce contrôle de page avec elle.

### Amendement 10 — les essais de l'éditeur lisent le temps de travail d'un fil (2026-12-10)

Écrit par l'implémenteur du lot `editeur-essai-dessin-sous-charge`, branche `lot/editeur-essai-dessin-sous-charge`, à la demande de l'agent qui conduit, après le premier tour de la relecture complète du lot. Amendement de précision : aucune promesse retirée (DEC-264), aucun réglage nouveau, aucun `unsafe` dans l'éditeur, rien de ce que l'éditeur livre ne change. Validé par : DEC-233, par l'agent qui conduit, le 2026-12-10, après la relecture complète (les dernières retouches lues par lui, DEC-243) et la conformité du lot.

**Pourquoi.** L'essai `the_library_draws_its_first_image_and_each_kind_within_an_image_of_the_screen` bornait le temps d'horloge de chaque dessin de la bibliothèque. Sur une machine chargée (charge de plus de 150 pour 12 cœurs), le fil de l'essai attend son tour, et des pics de 50 à 146 ms le faisaient échouer au hasard sans que le dessin y soit pour rien. La bibliothèque standard ne lit pas le temps de travail d'un fil, et aucune aide du dépôt ne le faisait.

**Ce qui change.**
- `rustix` 1.1.6, clé de l'espace de travail déjà prise par `t3dd_frame`, `t3dd_tasks` et `t3dd_topology`, entre dans les **dépendances d'essai** de `t3dd_editor`, sous macOS seulement (les essais de l'éditeur n'y sont compilés que là), avec les options de l'espace de travail (`thread`, `std`, `time`). Sa chaîne sous macOS : `errno`, `libc`, `bitflags`, toutes sous MIT OR Apache-2.0 et déjà dans le graphe. Le §10 gagne sa ligne, et sa mention parmi les bibliothèques tierces qui contiennent du `unsafe`.
- Une aide d'essai, une seule : `test_kit::thread_work_ms`, le temps de travail du fil appelant pendant un travail (`CLOCK_THREAD_CPUTIME_ID`). Elle compte le travail du fil, pas ses attentes.
- L'essai dessine la bibliothèque `LIBRARY_RUNS` (5) fois, chaque installation refaite (texte, toile, `Ui`, entrées) ; seul le premier passage est froid pour le processus, le moindre garde le coût du dessin sur un processus chaud. Le temps de travail de chaque image reste sous une image de l'écran à la cadence supposée par défaut (§3.15), choisie comme borne de l'essai : `editor.present.assumed_rate_hz`, 60 Hz, soit 16,7 ms. Le temps d'horloge reste sous `LIBRARY_WALL_MOST_MS` (100 ms) : seul un dessin qui attend (disque, verrou, autre processus) l'atteint, ce que le temps de travail ne voit pas.

**Mesuré** (MacBook Pro M2 Max, build d'essai, charge de 87 à 108 venue d'autres processus) : la première image prend 2,8 ms de travail et 2,8 ms d'horloge au moindre de cinq, sans charge ajoutée (15 lancements) comme avec 24 processus `yes` sur les 12 cœurs (40 lancements, aucun échec). Une boucle de travail posée dans le dessin (environ 20 ms) fait échouer la borne de travail ; une attente de 150 ms fait échouer la borne d'horloge, la borne de travail passant (3,2 ms).

### Amendement 11 — ce que le pas 1 a fixé : les rectangles changés, la couche par parties, le geste fondu, l'anneau du journal (2026-12-11)

| | |
|---|---|
| **Écrit par** | l'implémenteur du lot `editeur-vitesse` (pas 1, branche `lot/editeur-vitesse`, partie de `develop` à `0e1c1bfbd`), le 2026-12-11 |
| **Nature** | validé par l'agent qui conduit le 2026-12-11 (DEC-233), après cinq tours de la relecture complète, la conformité finale (versée à `4bc9b280b`) et la lecture par lui des dernières corrections (DEC-243) ; le critère de fin du pas 1 reste ouvert jusqu'aux mesures au calme (règle 05) ; amendement de précision : il dit comment le pas 1 tient ce que la ligne du pas 1 (§14.2), le §5, le §6 et le §8 promettent, là où le design ne le disait pas ; **aucune promesse n'est retirée** (DEC-264) ; aucun réglage neuf du moteur, aucune dépendance neuve hors de `t3dd_profiling` (déjà nommée par la ligne du lot) ; aucun `unsafe` |
| **Validé par** | — |

**1. N'envoyer à la carte que les rectangles changés : la méthode, et ses sources (DEC-313).** L'image de sortie de chaque fenêtre est **gardée sur la carte** d'une image à l'autre ; elle n'est écrite que par les envois de la fenêtre, dans leur ordre. Chaque image dit ce qu'elle change (`presenter::Changed` : l'image entière, ou quelques rectangles) ; ses rectangles sont copiés, lignes serrées, dans une région de l'anneau (`Canvas::rows_of`, `t3dd_controls`), puis copiés par la carte, chacun, dans l'image de sortie (`copy_buffer_to_texture`), qui est ensuite copiée entière dans l'image de l'écran, sur la carte. Une image envoyée n'est pas toujours appliquée (remplacée par une plus neuve, remise par une file occupée, encore en route) : le fil principal tient donc un **registre** (`presenter::Ledger`) de ce que chaque image a changé, par son numéro, et du dernier numéro que le fil de présentation a dit appliqué (`Region::applied`, posé quand l'envoi qui le copie est accepté) ; une image envoie ce qu'elle change **et ce qu'ont changé toutes les images depuis la dernière connue appliquée**. C'est la méthode de l'âge d'un tampon (Khronos, `EGL_EXT_buffer_age`, https://registry.khronos.org/EGL/extensions/EXT/EGL_EXT_buffer_age.txt, lu le 2026-12-11 : « applications can keep track of all the regions that have changed over the last n frames and by knowing the age of the buffer they know how to efficiently repair buffers that are re-cycled instead of redrawing the entire scene »), ici avec une seule image gardée, ce qui la rend exacte sans demander l'âge au système. Les compositeurs de Wayland font de même et, au-delà d'un nombre de rectangles, les remplacent par celui qui les borne (wlroots, `types/wlr_damage_ring.c`, `WLR_DAMAGE_RING_MAX_RECTS` = 20, https://gitlab.freedesktop.org/wlroots/wlroots, lu le 2026-12-11) : nous gardons **au plus `editor.present.changed_rects_most` rectangles** (16 par défaut, un réglage, point 12), au-delà desquels la paire dont la réunion ajoute le moins de pixels est réunie (point 12, troisième et quatrième tours) ; un rectangle tenu par un autre n'est pas envoyé deux fois ; des rectangles qui feraient autant de pixels que l'image l'envoient entière (une seule copie de lignes contiguës). L'envoi passe par un tampon d'envoi puis une copie de la carte vers une image privée : c'est le chemin qu'Apple donne pour remplir une ressource privée (« Use a blit command encoder to copy buffer or texture data to a private resource », *Choosing a resource storage mode for Apple GPUs*, developer.apple.com, lu le 2026-12-11) et celui des tampons de transit de Vulkan ; il ne suppose pas une mémoire partagée (DEC-148). L'image entière est envoyée : à la première image, après un changement de taille (une image de sortie neuve, `Ledger::forget`), et quand plus d'images que le registre n'en retient (`LEDGER_IMAGES`, deux fois les images en vol au plus) attendent d'être sues appliquées. Les fenêtres autres que la principale (réglages, fenêtres de l'éditeur, panneaux détachés, surfaces) envoient encore leur image entière (`Presenter::present`) : elles sont petites, et leurs fichiers ne sont pas au lot. Une image composée mais non remise (fenêtre couverte, aucune région libre) garde ses changements pour la suivante (`Running::unsent`).

**2. La couche repeinte par parties.** La couche a treize parties (`Part`) : l'en-tête avec la bande gardée au-dessus, les deux rails, la barre d'état, le document (sa bande d'onglets et la place de la vue), et la zone de chacun des huit emplacements de panneaux. Une partie repeinte seule reprend son fond, ses pièces notées de nouveau (`Ui::begin_under_within`, `ui.rs`), les poignées entre les zones qui la touchent redessinées ; seules ses pièces sont copiées dans l'image composée, et envoyées. Sont locaux, et repeignent leur seule partie (ou la fenêtre du panneau détaché qui reçoit l'événement) : le survol (la pièce quittée et la pièce sous le pointeur, `stale_hit`), les champs et listes qui ont le focus dans un panneau (nom, couleur, tuiles de fichiers, formulaires, colonne de la bibliothèque, recherches), les barres des collections et du journal, l'arbre de la scène, les dossiers, la liste et le fil d'Ariane du navigateur, les vecteurs, le défilement d'un panneau à la molette, et une ligne écrite dans le journal seule (`stale_panel(Log)`). Ce qui passe par une commande est jugé à la frontière, qui compare ce que montrent les panneaux (`PanelsShown`) **champ par champ** et ne marque que ce qui le montre (`ShownChange`, conformité finale) : l'entité choisie → Propriétés, Arbre et le compte de la barre d'état ; l'arbre → Arbre ; les fichiers et chaque recherche → le panneau de cette recherche ; les filtres du journal → Journal ; les parties de la scène → Propriétés ; l'historique → Historique, la bande des onglets et l'en-tête (la marque d'une scène non enregistrée) ; le monde (nombre, pause) → Arbre, barre d'état et barres sur la vue ; un monde en fabrication → Historique, Palette, Arbre, Propriétés, barre d'état et barres sur la vue (ce qu'il grise) ; l'outil qui déplace → barres sur la vue. La couche entière ne se repeint plus que pour les panneaux ouverts, le plein écran et la disposition (zones changées), la langue, le style, la densité et un panneau porté sur les rails (essai `a_command_that_changes_one_panel_paints_only_what_shows_it`, vu en échec avec l'ancienne règle). **L'auto-essai le garde** : à chaque couche repeinte par parties, il la repeint entière et compare pixel à pixel ; un écart fait échouer l'auto-essai en nommant le pixel (`parts_paint_as_whole`, auto-essai seulement).

**3. Les barres sur la vue.** Les barres d'outils et la marque des axes ne sont redessinées (la vue gardée reposée dessous) que si la vue est redessinée, si l'image ne tient plus la vue (trou déplacé, taille changée), si une barre a été touchée (`overlays_stale` : un événement, un menu, les vitesses relues) ou si ce qu'elles montrent a changé (`OverlayKey` : ce que l'éditeur tient, la langue, la densité) ; sinon l'image les garde et n'envoie rien de la vue. Une couche repeinte entière les redessine aussi (le style a pu changer).

**4. Un geste continu, un appel par image.** Les mouvements du pointeur d'un geste continu (la caméra tirée, une entité tirée sur un axe) sont fondus (`GestureMoves`) : seul le dernier point est gardé, joué en un appel au début de l'image, avant sa frontière (`play_gesture_moves`), et avant la fin du geste ; un geste neuf ne reprend pas un point du précédent. La caméra tourne du chemin entier depuis l'appel d'avant ; une entité est posée au dernier point. La borne de déplacement par pas (`within_travel`) vaut désormais par image.

**5. Le journal des événements dans un anneau.** Il est réservé à son ouverture : `LINES` (1 024) chambres de `LINE_BYTES` (512) octets, qui circulent entre le fil de la fenêtre et le fil du journal par deux files bornées (`sync_channel`), réservées aussi à l'ouverture ; aucune allocation par ligne, ni d'un côté ni de l'autre (essai `a_fact_written_into_the_ring_allocates_nothing`, rouge sur l'ancien journal, qui allouait une chaîne par ligne). Toutes les chambres sorties (le disque en retard), une ligne est comptée perdue, jamais attendue, et la ligne suivante dit combien (essai `lines_lost_with_every_room_out_are_said_by_the_next`) ; une ligne trop longue est coupée, sa fin de ligne gardée. Le menu du système y écrit depuis sa fonction de rappel par la même file, le nom de la ligne sur la pile. À la fermeture seulement, une ligne attend une chambre (`fact_at_closing`). Ces deux tailles sont des **constantes de structure, pas des réglages** : le journal est un outil de mesure et de diagnostic, qu'aucune personne ne lit au travail, et sa mémoire n'est prise que pendant qu'il est ouvert.

**6. Le journal des images.** Quand le journal est ouvert, le fil de présentation de la fenêtre principale garde les heures auxquelles l'écran a montré ses images (`take_presented_times` du pont, à chaque mise à jour lue ; au plus `KEPT_TIMES`, 72 000, dix minutes à 120 images par seconde, puis comptées perdues) ; à la fermeture, le journal écrit les octets envoyés et chaque heure (« screen: image shown at … s », ou « not shown » quand une image plus neuve est passée devant). Chaque image remise y écrit les octets envoyés et le nombre de rectangles (« handed over, N bytes sent in K rectangles » ou « in the whole image »). C'est la matière de C-6 et de « l'écran tient sa cadence entre deux images demandées » : la part des écarts entre deux images montrées qui tombent sur un multiple entier de la période de l'écran (`bench/editeur-interface-locale`).

**7. La ligne de commande.** Deux options de mesure (`args.rs`) : `--sweep hover|type` change un peu de l'interface à chaque image, comme `--spin` tourne la caméra (le pointeur d'une ligne de l'arbre de la scène à la suivante ; une lettre tapée dans sa recherche puis retirée), tenu aux mêmes règles de cadence que `--spin` ; `--images-in-flight <n>` écrit `editor.present.images_in_flight` pour la séance (déjà déclaré, de 1 à 4).

**8. Quatre images en vol, ou deux.** Le défaut reste **4** : la mesure qui le permet (aucune image sautée de plus avec 2) se fait au calme, en plein écran, par `bench/editeur-interface-locale` (lancements `spin-4-in-flight-*` et `spin-2-in-flight-*`, `spin_runs` chacun). La part des images sautées de chaque nombre, en médiane et écart interquartile, est lue par la règle du bruit de DEC-103 : **2 sont prises quand elles ne sautent pas plus que 4**, dans le bruit ou moins ; seul un écart au-delà du bruit en faveur de 4 garde 4 (champ `t_lat_2.take_the_few`). Le défaut passe à 2 sur ce chiffre, par un lot qui ne change que lui et l'origine de sa ligne au §9.

**9. Les zones de profilage** (`t3dd_profiling`, éteintes sans l'option `instrumentation`) : `editor.image.layer` (la couche), `editor.image.panel` (chaque panneau repeint), `editor.image.layer_taken` (la copie de la couche dans l'image), `editor.image.readout`, `editor.image.view` (la vue dessinée), `editor.image.view_laid` (la vue reposée), `editor.view.band` (chaque bande, sur son fil), `editor.image.copy_to_ring` (la copie dans l'anneau), `editor.image.present` (la présentation, sur le fil de présentation). Un build instrumenté : `cargo build -p t3dd_editor --release --features t3dd_profiling/instrumentation`.

**10. Les fichiers hors de la ligne du lot**, chacun pour une ligne ou deux, dits ici faute d'avoir pu le demander avant : `session.rs` et `command.rs` (le compte `Editor::filters_set`, monté par `preview.filter.set` sans allocation, pour qu'une recherche de même longueur repeigne son panneau ; tour 5) ; `ui.rs` (`Ui::begin_under_within` et `keep_within`, les pièces d'une partie notées de nouveau et coupées à elle ; la réunion et l'aire de `Rect`, le seul rectangle de la région des changements), `bands.rs` (la zone de chaque bande, que le §5 demande), `args.rs` (les deux options du point 7), `documents.rs` (la bande des onglets, `tabs_band`, et la carte du document coupée à elle sous la scène), `view_tools.rs` (`ViewTools::face`, ce que montre une barre sur la vue), `settings.rs` (le réglage `editor.present.changed_rects_most`), et dans `t3dd_controls` : `widgets.rs` (l'export de `ToolbarFace`), `widgets/button.rs` (`ButtonState::pressed`), `widgets/pointer.rs` (`Pointer::is_down` hors des essais), `widgets/toolbar.rs` (`Toolbar::face`), pour comparer une barre à elle-même ; `docs/help/en/editor/editor.md` (les options de mesure, le réglage, le journal des images). Les bancs se partagent un fichier, `bench/editeur-au-repos/src/editor_run.rs`, que `bench/editeur-interface-locale` inclut par son chemin, comme `prep-ordonnanceur` inclut un fichier de sa sonde.

**11. Ce que cet amendement touche.** La ligne du pas 1 au §14.2 et son critère de fin ne changent pas. Le §3.9, points 1, 2 et 5, se lit désormais selon les points 1 à 3 ; le §6, « Ce qui coûte trop », est tenu par le point 1 ; le §8, T-LAT-2, par le point 8 ; le §9 gagne la ligne du point 12. Le statut et le bloc « Validation » ne changent pas.

**12. Ce que le premier tour de la relecture complète a corrigé (2026-12-11).**

- *Le réglage du nombre de rectangles.* La borne du point 1 devient un réglage déclaré, lu à la création du présentateur de chaque fenêtre ; la place réservée reste une constante de structure, la plus haute valeur du réglage (`CHANGED_ROOM`, 64). Le §9 gagne la ligne :

| Réglage | Type | Défaut, et d'où il vient | Bornes | Unité | Portée | Prise d'effet | Dans le jeu livré |
|---|---|---|---|---|---|---|---|
| `editor.present.changed_rects_most` | entier | 16, **par raisonnement, sur une pratique connue** : un compositeur borne de même les rectangles de son anneau de dommages (wlroots, `WLR_DAMAGE_RING_MAX_RECTS` = 20) ; 16 tient les parties qu'une image d'interface change (un panneau, les deux bandes du compteur, la vue, les poignées), une copie chacune ; à fixer par `bench/editeur-interface-locale` | 1 à 64 | rectangle | poste | rechargement (chaque fenêtre le lit à la création de son présentateur) | — |

- *Le second tour de la relecture (2026-12-11).* Le journal dans sa propre fenêtre est noté peint quand cette fenêtre le peint, et l'éditeur revient au repos après une ligne. La partie « document » est la seule bande des onglets (`document.x`, `document.y`, sa largeur, jusqu'à `view.y`), la place de la vue s'y ajoutant seulement quand la scène n'est pas affichée ; sous la scène, `documents::paint` ne remplit plus la place de la vue sur la couche (la carte du document y était encore peinte ; le troisième tour la coupe à la bande des onglets). Les barres sur la vue se comparent par ce que la barre montre d'elle-même (`Toolbar::face` : l'élément ouvert, éclairé, pressé). Le banc au repos lit sous Linux `utime + stime` de `/proc/<pid>/stat`, ailleurs `ps`, et refuse une lecture plus grossière que la borne de C-5. Une ligne du journal refusée rend ses comptes de pertes. Le banc refuse moins d'images en vol qui ne soient pas moins nombreuses. `changed_rects_most` est relu à chaque changement de réglage, et chaque présentateur prend la valeur en vigueur à sa création. Un mouvement de la caméra ne demande une image que s'il s'éloigne du point joué. Les rectangles se calculent en place, seules les cases occupées lues et copiées. Le manuel dit le réglage et le refus de `--spin` avec `--sweep`.
- *Le troisième tour de la relecture (2026-12-11).* Sous la scène, la carte du document est peinte coupée à la bande des onglets (`tabs_band`) : ses coins restent ceux du document entier, et aucun pixel de la place de la vue n'est écrit ni mêlé à ce qui y était (essai `under_the_scene_the_documents_touch_no_pixel_of_the_view`). **La fusion des rectangles au-delà de la borne change de règle (DEC-313)** : au lieu de réunir tous les rectangles en un seul, ce qui faisait de deux changements éloignés un rectangle de presque tout l'écran, la liste pleine, la paire dont le rectangle englobant grandit le moins au-delà des pixels des deux (le moins de pixels envoyés sans avoir changé) est réunie, choisie parmi les rectangles gardés et le neuf (au plus 17 × 16 / 2 paires, sans allocation) ; un rectangle neuf qui partage des pixels avec un gardé, ou un joint qui en partage avec un autre, les réunit à leur tour, en boucle bornée par le nombre gardé, si bien qu'aucun pixel n'est compté ni envoyé deux fois (quatrième tour : essais `past_the_bound_a_rectangle_far_away_is_not_stretched_across_the_image`, `after_a_join_no_two_rectangles_share_a_pixel`, `the_whole_image_is_sent_only_when_the_changes_cover_it`) ; la même règle vaut pour les rectangles donnés par les dessins (`Changed::add`), une seule écriture (`keep_in`) ; l'image entière reste envoyée quand l'aire couvre l'image ; aucune allocation. Sources : Slint, `partial_renderer.rs`, `DirtyRegion::add_box` (https://docs.rs/crate/i-slint-core/latest/source/partial_renderer.rs, lu le 2026-12-11 : un nombre borné de rectangles, et au-delà « best_merge », le rectangle dont `union(&b).area() - area()` est le plus petit ; nous choisissons la paire parmi tous, le neuf compris, et réunissons ce qui se chevauche) ; `VK_KHR_incremental_present` (https://registry.khronos.org/vulkan/specs/1.3-extensions/man/html/VK_KHR_incremental_present.html, lu le 2026-12-11), qui présente une liste de rectangles et non un seul. Le banc `editeur-interface-locale` la mesurera au calme. Le banc au repos lit le pas de sa lecture du temps de processeur avec ses réglages, avant tout lancement (`CLK_TCK` lu une fois sous Linux ; ailleurs une lecture de `ps` sur son propre processus), refuse un pas qui n'est pas plus fin que la borne de C-5, et publie `cpu_step_ms`. `Changed` et `Areas` ne se comparent plus : aucun appelant ; leur fusion passe par une seule règle (`least_grown`), qui calcule une fois le rectangle englobant de chaque candidat.
- *La conformité finale (2026-12-11).* La frontière ne repeint plus la couche entière pour un seul panneau (point 2). Les rectangles de la région des changements sont tous des `ui::Rect`, qui porte la réunion, l'intersection et l'aire : `Changed`, `Areas` et `keep_in` l'emploient ; seul le canevas des composants, plus bas dans les couches, prend encore un rectangle comme quatre nombres. Le banc `editeur-interface-locale` répète chaque lancement `spin-*` (`spin_runs`, 5 par défaut) et tranche T-LAT-2 par la règle commune du bruit (DEC-103), comme le dit le point 8 : dans le bruit, deux images en vol sont prises (tour 5). Le banc au repos répète le repos (`rest_runs`, 3 par défaut) ; **chaque repos doit tenir C-5** (décision du conducteur, tour 5) : un seul dépassement, images, réveils ou temps de processeur avec son pas, fait échouer ; la médiane et le pire du temps de processeur sont publiés. Au tour 5 encore : un renommage, un œil, une couleur d'une entité choisie ou non marquent l'Arbre et les Propriétés (les versions `changes` et `renames` du monde) ; le monde marque aussi les Propriétés, qui montrent ses comptes quand rien n'est choisi ; une recherche se compare par un compte de ses réglages (`filters_set`, posé par `preview.filter.set`), non par sa longueur ; un panneau ouvert montré nulle part n'est pas peint ; un lancement `spin` sans la ligne de ses images présentées et remplacées échoue, aucune valeur « pas un nombre » n'est écrite. Les fiches suivent le gabarit.
- *La méthode, vérifiée par le relecteur face à l'état de l'art (DEC-313).* Ses sources : l'âge d'un tampon (Khronos, `EGL_EXT_buffer_age`, déjà citée au point 1) ; l'anneau de dommages de wlroots (`types/wlr_damage_ring.c`, déjà cité) ; et Flutter Impeller sous Metal (`impeller/renderer/backend/metal/surface_mtl.mm`, https://github.com/flutter/flutter, lu le 2026-12-11), qui fait le même choix que nous : il rend le rectangle changé dans une texture à part, puis la carte le copie (`AddCopy`, une passe de copie) dans l'image de l'écran à l'origine du rectangle. **Ce qui n'a pas pu être vérifié sous Metal** : aucune API publique de Metal ni de Core Animation ne présente seulement une partie d'une image (ni l'équivalent de `Present1` ni de `VK_KHR_incremental_present`) ; on ne sait donc pas si le système recompose moins quand seule une partie change, ni si la copie entière de l'image de sortie vers l'image de l'écran, sur la carte, coûte assez pour mériter une autre voie ; la mesure du banc le dira.
- *La partie « document »* n'est plus que la bande des onglets ; la place de la vue n'en fait partie que quand la scène n'y est pas affichée : survoler un onglet n'envoie plus la vue.
- *Les pièces d'une partie* sont coupées à ses rectangles au moment où elle les note (`Ui::keep_within`) : une partie repeinte seule les oublie toutes, et la liste des pièces ne grossit plus.
- *Les barres sur la vue* ne sont marquées à redessiner, au passage du pointeur, que si l'élément éclairé, une liste ouverte ou le bouton tenu change (`BarsLit`).
- *Le journal* : une ligne écrite dans le journal sans frontière (un appel refusé tout de suite) est repeinte à l'image suivante, sa zone seule (`follow_log`) ; le journal n'est noté peint que si la couche entière ou sa zone l'a été.
- *Le geste* : ses mouvements non joués le sont avant le lâcher du bouton et avant `leave` ; un lâcher après une caméra tournée ne choisit rien ; chaque mouvement est gardé, même revenu au point joué.
- *L'anneau du journal* garde la place d'une ligne qui n'a pu être remise ; les lignes du menu perdues sont comptées et dites ; la fermeture écrit aussi les heures que la surface elle-même a perdues.
- *Le journal des images* écrit l'heure de remise de chaque image sur l'horloge de l'écran, pour que le banc ne lise que les heures montrées après la mise en route.
- *La ligne de commande* refuse `--spin` et `--sweep` ensemble.
- *Les bancs* : le tour de la caméra et les deux nombres d'images en vol deviennent des réglages du banc ; T-LAT-2 se lit en proportion des images présentées ; un banc échoue s'il n'a, après la mise en route, aucune image ou moins de deux heures montrées, ou si le journal a perdu des lignes ou des heures ; il lit les sorties de l'éditeur pendant qu'il tourne et regarde d'abord son état de sortie ; il lit le temps de `ps` sous ses deux formes (BSD et POSIX).

### Amendement 12 — L1 d'`editeur-reglages.md` juste après le pas 1 : la file accordée (2026-12-11, validé le 2026-12-11 par l'agent qui conduit, DEC-233)

| | |
|---|---|
| **Écrit par** | l'implémenteur de L1 d'`editeur-reglages.md` (branche `lot/editeur-reglages-L1`, partie de `develop` à `f11b11537`), le 2026-12-11, à la demande de la conformité de son amendement 1 (M4) |
| **Nature** | validé par l'agent qui conduit le 2026-12-11 (DEC-233), après la conformité de l'amendement 1 d'`editeur-reglages.md` et sa reprise ; il accorde la file à une décision du mainteneur ; aucune promesse retirée (DEC-264), aucun réglage, aucune commande neufs |
| **Validé par** | — |

**1. D'où vient l'ordre.** Le questionnaire du mainteneur du 2026-12-11, consigné dans `docs/plan/ETAT.md`
(l'entrée de DEC-312) : « son lot L1 (l'hôte du moteur dans l'éditeur) part sur la place unique de
l'éditeur dès la fin de `editeur-vitesse` ». L1 passe donc devant le pas 2 et devant le temps 0 du
calibreur, que la file du §14.2 plaçait avant lui.

**2. La file du §14.2, accordée.**

- **Rang 3** : le temps 0 du calibreur attend le pas 2 **et L1**. Il emploie les commandes de l'hôte du
  moteur (`setting.set`, `setting.clear`), et jamais une commande propre à l'éditeur pour un réglage. La
  ligne de la table (« temps 0 : pas 2, `composants-calibreur` ») devient « temps 0 : pas 2, L1,
  `composants-calibreur` ».
- **Rang 5** : l'ordre devient : L1 `reglages-hote`, puis le pas 2, puis le pas 3, et la suite inchangée.
  Dans la table, la ligne de L1 « Part quand : pas 2 ; le temps 0 du calibreur » devient « pas 1 ; les
  lots de `core.md` amendements 63 et 64 (l'hôte qui déclare les modules et qui range ses événements) ».
  La ligne du pas 2 « Part quand : pas 1 » devient « pas 1 ; L1 ».
- **Pas 7 de la table du §14.2**, colonne « Dépend de », temps 0 : ajouter « L1 d'`editeur-reglages.md` ».

**3. Ce que cela change au pas 2.** Les commandes `preview.setting.set` et `preview.setting.clear` sont
retirées par L1, avant le renommage `preview.*` → `editor.*` : le pas 2 ne les renomme pas, il n'y a plus
de commande `editor.setting.*` à écrire (`editeur-reglages.md` §9, demande E, inchangée). Le reste du pas
2 ne bouge pas.

**4. Ce qui ne change pas.** Le contenu, les fichiers et les essais de chaque lot restent ceux de sa table.
Un lot en cours n'est jamais coupé (DEC-266). La règle « le premier prêt dans l'ordre des rangs » tient.

### Amendement 13 — le rectangle des composants, un centrage, l'air de l'en-tête (2026-12-11)

Écrit par l'implémenteur de `lot/doublons-15-moteur` (partie de `develop` à `0e1c1bfbd`), pour la chasse aux doublons, à la demande de la conformité du lot (G1, M1). **Décision du mainteneur du 2026-12-11, par questionnaire : « Pixel à la ligne » (l'air de l'en-tête) et « Valider » (le reste).** Le numéro 12 était le plus haut sur toutes les branches. Aucune promesse retirée (DEC-264), aucun réglage neuf, aucune commande ni aucun code d'erreur neufs, aucun `unsafe`. Il reprend ce que `presentation.md` amendement 31 disait de l'éditeur ; celui-ci ne garde que la plateforme et le pont.

**Point 1 — l'API publique de `t3dd_controls` qui change.**
- **Ajouté à `widgets::Rect`** (entiers, `#[inline]`, `const` quand le langage le permet, sans allocation) : `contains_exact` (un point en double, celui de la fenêtre), `centre` (le centre exact, en double), `fits` (dans une toile), `within`, `overlaps`, `inset`, `inset_x`, `inset_y`, `split_top`, `split_bottom`, `span_x` (une colonne à une abscisse, bornée au rectangle), `halves_apart` (ses deux moitiés côte à côte, séparées d'un écart, jamais sous zéro : les deux captures d'un raccourci de l'éditeur et les deux bouts d'une étendue d'un formulaire), `middle_px` (le centre arrondi à la grille), `centred_x`, `centred_y`, `centred`, `square_at_start`, `bounding`, `pixels` et `numbers` (le coin, la largeur et la hauteur, comme la toile les prend).
- **Ajouté à `numbers`** : `centred_in(start, length, size)`, la seule écriture d'un centrage sur la grille des pixels (la moitié de la place restante, tronquée), autour d'un point avec une longueur nulle. `centred_x`, `centred_y`, `Text::centred`, l'alignement au milieu d'une surface et tous les centrages des composants et de l'éditeur passent par elle ou par les méthodes du rectangle.
- **Retiré** : la fonction libre `middle_of` (ses appelants prennent `Rect::centre`) ; `HALVES_F32` et `HALVES_F64` (une division par deux devient un produit par la demie du socle, `HALF` ou `HALF_WIDE`, au même bit près) ; `HALVES_USIZE` (la recherche par moitiés prend `usize::midpoint`) ; `AXIS_ENDS` (un axe a deux bouts comme tout segment : `SPAN_ENDS`). `HALVES_U16` passe interne. `split_left` et `split_right`, ajoutées plus tôt dans le lot, sont remplacées par `span_x`.
- **Changé** : `right` et `bottom` sont saturés au bout des nombres (le rectangle de l'éditeur l'était) ; `HALF` et `HALF_WIDE` ne sont plus écrits par la crate : ce sont ceux de `t3dd_math` (`core.md` amendement 61), réexportés pour la crate seule ; `TWICE_F32`, `TWICE_USIZE` et `HALVES_U16` s'écrivent sur `TWICE` ou `HALVES` (une valeur, un endroit) ; `draw_unsaved_mark` prend la gauche de la marque et son milieu au lieu de son centre, la place d'une marque (réglage changé, document non enregistré) étant écrite une fois (`name.rs`, `draw_mark`).
- **Les tests d'un point et le centre** s'écrivent sur le rectangle du plan de `t3dd_math` (une conversion de quatre entiers en double, en ligne, sans allocation) : `contains_exact` sur `t3dd_math::Rect::contains`, `centre` sur `t3dd_math::Rect::centre`.

**Point 2 — le second `Rect` de `ui.rs`, fermé.** Le rectangle propre de l'éditeur (`ui::Rect`, champs `width` et `height`) devient un alias de celui des composants ; ses méthodes à lui (`cut_to`, `overlaps`, `bounding`, `pixels`, `fits`, `within`, `numbers`) sont celles des composants, et `control()` n'a plus lieu d'être. Le doublon restant de `ui.rs` (le §13, ligne « un doublon ») attend le pas 5.

**Point 3 — la promesse du §4 (l'esquisse de `t3dd_controls`) (« devient le rectangle de `t3dd_math` au pas 5 »), tenue au pas 5.** `t3dd_math::Rect` est le rectangle du plan, en double ; celui des composants compte des pixels entiers, que le dessin, les zones de clic et les rectangles changés demandent exacts. Ce lot n'en fait pas un seul type : le rectangle des composants **s'écrit déjà sur** celui du plan pour ce qu'ils ont en commun (le test d'un point, le centre). La promesse reste pour le pas 5 : le rectangle des pixels y entre dans `t3dd_math`, à côté de celui du plan, avec la conversion entre les deux, par un amendement de `core.md` ; elle n'est pas retirée.

**Point 4 — l'en-tête : une bande, autant d'air dessus que dessous** (la promesse du §3.4, « l'en-tête (une ligne, autant d'air dessous que dessus, écart voulu 3) »). La bande de l'en-tête et la tête de la fenêtre principale ont une seule source, `theme::header_band` (la barre du titre de la charte, `title_bar`, au pixel). `theme::header_line` donne l'air au-dessus de la ligne du contenu, la moitié tronquée de la place que laisse un contrôle, et la hauteur de la ligne, la bande moins deux fois cet air : **le pixel impair va à la ligne**, l'air dessous restant égal à l'air dessus.
- **Ce qui change à l'écran.** Aux échelles entières (1 et 2) et à 1,5 et 2,5, rien : la place autour de la ligne est paire. À 1,25 et à 1,75 (bande de 50 et 70 pixels, contrôle de 35 et 49), la ligne du contenu de l'en-tête (le bouton des réglages, le choix du projet, la scène, la lecture) et la rangée des trois boutons du système sont d'un pixel plus hautes (36 et 50), et l'air sous la ligne redevient égal à l'air dessus (7 et 10). L'air au-dessus et la bande ne changent pas. Au tour 3, la bande de ces échelles avait gagné le pixel qu'elle perdait, et ce qui est dessous (panneaux, rails, document) était descendu d'un pixel.
- **Les marques.** À une échelle où leur diamètre est impair (1,5 : 9 pixels), la marque d'un réglage changé et celle de la scène non enregistrée de l'en-tête bougent d'un demi-pixel. Les autres centrages passés par `centred_in` donnent les mêmes valeurs, sauf ceux de la fenêtre « À propos » (la marque, le bouton, les lignes) qui centraient en deux temps (le milieu, puis la moitié de la taille) et peuvent venir d'un pixel à gauche quand la largeur et la place n'ont pas la même parité.
- **Les essais.** `the_header_keeps_as_much_air_under_its_line_as_over_it_and_the_rails_start_at_its_end` (`shell.rs`) vérifie l'air égal à 1, 1,25, 1,5, 1,75, 2 et 2,5 ; il est rouge à 1,25 si le pixel impair va sous la ligne. `the_band_of_the_header_is_as_high_as_the_head_of_the_window` (`editor.rs`) garde la bande égale à la tête. Le manuel (`docs/help/en/editor/editor.md`) le dit.
- **Face à la charte.** Aucun texte n'impose la hauteur de la ligne de l'en-tête. La charte donne le contrôle et le bouton d'en-tête à 28 points (`trillion3d-interface.md`) ; ses valeurs sont des défauts en points, et l'arrondi aux échelles fractionnaires est le nôtre. À 1,25 et 1,75, la bande moins un contrôle laisse une place impaire : l'écart voulu 3 (la marge sous le contenu égale à la marge au-dessus, le contenu ni plus haut ni plus bas, la hauteur de l'en-tête jugée bonne) et un contrôle exact au pixel ne peuvent pas tenir ensemble, et c'est le contrôle qui prend le pixel (36 pixels, soit 28,8 points, au lieu de 35).

### Amendement 14 — l'état d'un contrôle qu'on presse, écrit une fois ; des traductions fausses (2026-12-11)

Écrit par l'implémenteur de `lot/doublons-28-petits` (partie de `develop` à `e37d86900`), pour la chasse aux doublons (recompte du 2026-12-11, groupe T103, et la note de T1584). Le numéro 13 était le plus haut sur `develop` et sur toutes les branches locales. **À valider par le mainteneur (questionnaire) ; décision du mainteneur du 2026-12-12, par questionnaire : « Valider ».** Aucune promesse retirée (DEC-264), aucun réglage, aucune commande, aucun code d'erreur, aucun `unsafe`.

**Point 1 — un seul état pressable dans `t3dd_controls` (DEC-265).** `Toggle`, `Checkbox` et `ButtonState` écrivaient chacun le même état (le pointeur, `disabled`, `new`, `event`, `cursor`), et `AssetField` refaisait « un clic, Entrée ou Espace » à la main. `ButtonState` est cet état, pour tout contrôle qu'on presse, et un clic ou une touche passe par une seule lecture, `ButtonState::played` (interne à la crate), avec les touches de chacun : Entrée ou Espace pour un bouton et pour ouvrir la liste d'un champ de fichier (`PRESSING_KEYS`, que `MenuButton` lit aussi pour s'ouvrir), Espace pour un interrupteur et une case (`TURNING_KEYS`).
- **`Toggle` et `Checkbox`** sont écrits une fois, par une macro locale de `tick.rs` (`turning_control!`) : la même structure, le même `new`, `event`, `cursor`, et une méthode publique neuve, `set_disabled(bool)`. Leur état reste privé : le champ public `disabled` des deux est retiré (`toggle.set_disabled(true)` le remplace), et rien ne peut jouer l'interrupteur avec les touches d'un bouton. **Une seule façon de griser** : le champ public `disabled` de `ButtonState` devient privé lui aussi ; `ButtonState::set_disabled(bool)` grise, `ButtonState::disabled()` le lit, et tous les appelants des composants et de l'éditeur passent par eux. Le reste de leur API (`at_end`, `at_start`, `draw`) ne change pas. Une macro plutôt qu'un type commun dont les deux seraient des alias : leur dessin et leur place diffèrent, et deux alias d'un même type ne pourraient pas porter deux `draw`.
- **`AssetField`** tient son champ comme un `ButtonState` (`opener`), jamais grisé lui-même : le champ grisé tout entier ne prend aucun événement, comme avant.
- **Un contrôle grisé ne prend aucun appui** : un bouton, un interrupteur ou une case grisés ne se montrent plus enfoncés sous un appui, les griser lâche l'appui qu'ils tenaient (`ButtonState::set_disabled(true)` appelle `Pointer::let_go`, une méthode neuve, interne à la crate), et un relâchement après qu'ils sont redevenus jouables ne joue rien ; le pointeur au-dessus est suivi comme avant (la bulle d'aide dit pourquoi ils sont grisés). C'était la règle de l'interrupteur et de la case ; c'est maintenant celle du bouton aussi.
- **Restés à part, parce que leur règle est autre** : `Slider` (un glissé, pas un clic), `Select` et `MenuButton` (ils s'ouvrent à l'appui, pas au relâchement, comme une liste du système), `ColorField` (son carré de couleur n'a pas de touche : elles vont à sa valeur ; son `disabled` grise le champ entier), `SectionHead` (sa ligne n'est jamais grisée et n'a pas de touche), et les `disabled` de `MenuItem`, `Tool`, `ToolList` et `BarTool` (`widgets/browser_bar.rs`), qui sont des données que l'appelant donne à chaque dessin, pas un état gardé : il n'y a aucun appui à lâcher, et la ligne grisée de « ⋯ » se lit par le `disabled` de son `MenuItem`. Tous lisent le clic par le même `Pointer`. Restent aussi à part, avec leur champ public `disabled`, les **champs de saisie**, qui ne sont pas des contrôles qu'on presse et ne tiennent aucun `ButtonState` : `TextField` (`widgets/field.rs`), `NumberField` (`widgets/number.rs`) et `AssetField` (`widgets/asset.rs`, le champ entier ; son bouton d'ouverture, lui, est un `ButtonState`). Griser un champ ne lâche pas un appui : il défait ce qui est en cours à son événement suivant, et le dit à l'appelant — la saisie de `TextField` est abandonnée (`Intent::Reverted`), `NumberField` rend la valeur d'avant la saisie (`Intent::Cancelled`) et oublie son glissé, `AssetField` ferme sa liste ouverte (`AssetIntent::Closed`). Les faire passer par `ButtonState::set_disabled` leur donnerait une règle qui n'est pas la leur (lâcher un appui qu'ils ne tiennent pas) et ferait perdre à l'appelant ce retour ; une seule règle commune aux champs serait un autre chantier, celui de `Select`, `Slider` et `ColorField` avec eux.

**Point 2 — des traductions fausses dans la table des mots (`labels.rs`).** Écrites d'après le texte de l'éditeur web, et non d'après l'anglais, des traductions disaient autre chose que lui. Ce qui change à l'écran :
- `SkyCloudSkyLight`, en chinois : « 环境光遮蔽 » (occlusion ambiante) devient « 天空光 » (lumière du ciel), le mot de la section de la lumière du ciel.
- `GenFamilyTexture`, en chinois : « 材质 » (matière, le mot de `DocumentMaterial`) devient « 纹理 » (texture).
- Les valeurs par défaut, unités et bornes écrites dans une langue alors que l'anglais ne les dit pas sont retirées : un défaut écrit dans un texte ment dès qu'il change (règle 4), et chaque langue dit ce que dit l'anglais. En chinois, `SkyCoverageHelp`, `SkyCloudDensityHelp`, `SkyPatternSizeHelp` et `SkyCloudSkyLightHelp` ; en espagnol, `SkyMaxOpacityHelp`, `SkyFogStartHelp` et `SkyBaseHeightHelp` ; en turc, `SkyInFogHelp` ; en portugais, `SkySunLeastHelp`, `SkySunHaloHelp` et `SkyThicknessHelp`.
- Les aides du ciel en turc, traduites d'un autre texte que l'anglais (le soleil y était réglé en tangage, lacet et roulis ; des couleurs « linéaires », des unités, des bornes et des défauts que l'anglais ne dit pas), sont traduites à nouveau d'après l'anglais : `SkyHazeStartHelp`, `SkyGainHelp`, `SkyAirGainHelp`, `SkySunLeastHelp`, `SkySunHaloHelp`, `SkyGroundColourHelp`, `SkySunPlaceHelp`, `SkySunIntensityHelp`, `SkyNaturalTintHelp`, `SkyTemperatureHelp`, `SkySunColourHelp`, `SkyDiskSizeHelp`, `SkyCastsShadowsHelp`, `SkyDiskTintHelp`, `SkyShadowsInAirHelp`, `SkyLightIntensityHelp`, `SkyLightColourHelp`, `SkyColourBelowHelp`, `SkyBelowShareHelp`, `SkyLiveCaptureHelp`, `SkyCaptureSizeHelp`, `SkyFogDensityHelp`, `SkyFogColourHelp`, `SkyFalloffHelp`, `SkyBaseHeightHelp`, `SkyMaxOpacityHelp`, `SkyFogStartHelp`, `SkyAltitudeHelp`, `SkyThicknessHelp`.
- `RowGeometryPoolHelp`, en anglais : seul il disait que la couverture racine se tient « à côté de la réserve, jamais dedans », quand les quatorze autres langues et la référence du web (`trillion3d-geometrie-et-lod.md` §5.4, `trillion3d-niveaux-de-rendu.md` : les pages racines dans la région racine de la réserve) disent autre chose ; l'anglais dit maintenant ce que disent les autres langues. Dans les quinze langues, sa taille se dit en Mio (la valeur que la fenêtre montre et règle, `sample_data.rs` : 512 sur 0 à 4 096) et non plus en octets, et le défaut écrit dans le texte est retiré (règle 4).
- `RowTexturePoolHelp`, de même : la fenêtre règle la réserve des textures virtuelles en Mio (`sample_data.rs` : 256 sur 0 à 4 096), quand le texte la disait en octets dans les quinze langues et y écrivait un défaut de 512 Mio (536 870 912 octets) qui n'est pas celui de la fenêtre ; l'anglais, seul, ne disait que la taille, le défaut et le partage entre les deux atlas. Dans les quinze langues, la taille se dit en Mio, aucun défaut n'est écrit (règle 4), et l'anglais dit ce que disent les autres langues (le partage égal entre l'atlas de couleur et l'atlas de données, et ce que coûte une réserve plus grande).
- `SkyHazeStartHelp`, en chinois : la phrase prend son point final, qui manquait.

**Point 3 — lots et fichiers** : `crates/t3dd_controls/src/widgets/{button.rs, pointer.rs, tick.rs, tests.rs, surface_tests.rs, asset.rs, menu_button.rs, browser_bar.rs, capture.rs, chip.rs, model.rs, panel_head.rs, property.rs, toolbar.rs, tree.rs}`, `crates/t3dd_editor/src/{config.rs, labels.rs, editor_windows.rs, panels.rs}`.

### Amendement 15 — les trois composants du calibreur : les volets d'un onglet, le volet d'une image reçue, la courbe d'un compte (2026-12-12)

| | |
|---|---|
| **Écrit par** | l'implémenteur du lot `composants-calibreur` (§14.2, rang 3 ; branche `lot/composants-calibreur`, partie de `develop` à `ef20eb271`), le 2026-12-12 |
| **Nature** | amendement de précision : le lot n'avait pas de table d'essais ; il nomme ses fichiers, ses composants, ses réglages, ses essais et ses sources ; **aucune promesse n'est retirée** (DEC-264) ; aucune commande, aucun code d'erreur, aucune dépendance neuve ; aucun `unsafe`. Le numéro 14 est pris sur `lot/doublons-28-petits` ; 15 est le suivant libre sur toutes les branches |
| **Validé par** | l'agent qui conduit, le 2026-12-13 (DEC-233), après la relecture complète, la conformité finale et le contrôle complet du lot ; le calibreur (`mires.md` amendement 1) validé par le mainteneur (DEC-315) |

**1. Ce que le lot livre, et d'où il vient.** Les trois composants que `mires.md`, amendement 1, A1.12
(« Composants ») demande à `t3dd_controls` avant le temps 0 du calibreur, et que le §3.12 et la ligne
`composants-calibreur` de la file unique (§14.2, rang 3) donnent à ce lot : la division d'un onglet en
un à quatre volets (A1.2 C), le volet qui montre une image reçue (A1.2 D et H), la courbe d'un compte sur
la durée (A1.2 H). Chacun suit le contrat du §3.5 (l'état dans le composant, fait une fois ; `event` rend
une intention ; `draw` dessine au rectangle ; le style vient de `Look`), n'a qu'une écriture (DEC-265) et
réemploie ce qui existe : la poignée de partage (`Sash`) pour les gouttières, l'état vide (`EmptyState`)
pour un volet sans image, le rectangle et ses centrages (amendement 13), la courbe de transfert sRGB du
socle (`t3dd_math::color`). Recherche faite avant d'écrire (`mires.md` A1.14) : aucun composant de
volets, d'image reçue ni de courbe n'existait sous un autre nom dans `widgets/` ni dans l'éditeur (la
« bulle à courbes » du compteur, `readout.rs`, n'écrit que des chiffres). Ils passeront au contrat de
`interface-de-jeu.md` §3.5 en place, au pas 12, comme les autres (§3.11).

**2. Les fichiers.** Neufs, sous `crates/t3dd_controls/src/widgets/` : `panes.rs`, `image_pane.rs`,
`count_curve.rs`, chacun avec ses essais. Leurs lignes de `widgets.rs` : les trois `mod`, leurs `pub use`,
trois lignes du tableau des composants, et trois champs de `Look` (`panes`, `curve`,
`image_pixels_kept`) lus par `Look::chart`. **Hors de la ligne du lot, dits ici** (la consigne de l'agent
qui conduit demande que tailles, marges et nombre de points viennent de réglages déclarés) : cinq
réglages `controls.look.*` déclarés dans `settings.rs` (`LookValues`), et leurs cinq défauts nommés dans
`theme.rs` (`Setting default (<clé>):`). La fenêtre Réglages les montre sans rien de plus : elle lit le
registre (essai existant `every_setting_of_the_registry_has_one_line_on_the_page_that_names_its_domain`).
**Aussi hors de la ligne du lot, entrés en relecture** : `crates/t3dd_controls/src/canvas.rs`
(`Canvas::resize_kept` ouvert à la crate, tour 1) et `crates/t3dd_controls/src/widgets/sash.rs`
(`Sash::holds`, tour 2).

**Ces réglages ne contredisent pas `mires.md` (« le calibreur n'écrit aucun réglage neuf », amendement 1).**
Cette phrase porte sur le calibreur : il ne déclare aucun réglage du moteur ni des mires, et les
réglages se changent dans la fenêtre Réglages qui existe. Les cinq réglages de ce lot sont ceux de
l'apparence de trois composants de `t3dd_controls` (`controls.look.*`, comme les cent autres de la
charte) : la règle n° 4 demande qu'une taille, une part ou un nombre de places d'un composant soit un
réglage, et tout composant de la crate en déclare ainsi.

**3. Les composants.**

- **`PaneSplit`, avec `PaneLayout`** (`panes.rs`). Les cinq dispositions de A1.2 C, celles de la vue de
  scène du web (`trillion3d-interface.md` §7.3, « jusqu'à quatre volets ») : `Single` ; `SideBySide` ;
  `Stacked` ; `Three` (un grand volet au début, deux l'un sur l'autre à la fin) ; `Four` (deux par deux).
  `PaneLayout::holding(n)` donne la disposition qui loge `n` volets (« l'onglet passe à la disposition
  qui le loge » : 1, 2 côte à côte, 3, 4 ; aucune pour 0 ni au-delà de `MOST_PANES`). **`PaneLayout::ALL`**
  donne les cinq dispositions dans l'ordre où une liste les offre, et **`PaneLayout::panes`** le nombre de
  volets que chacune loge : leur appelant est la liste des dispositions de l'onglet Calibreur au temps 0
  (A1.2 C, « l'onglet et ses dispositions », pas 7 du §14.2), qui offre chaque disposition et sait combien
  de mires elle montre ; d'ici là, seuls les essais les lisent. `lay` rend où sont
  les volets, dans l'ordre de lecture (haut gauche, haut droite, bas gauche, bas droite ; pour trois, le
  grand puis les deux de la fin ; `PanesLaid::panes`, que l'hôte lit au temps 0 pour dessiner chaque mire
  dans son volet), et les morceaux de gouttière ; **volets et gouttières pavent le
  rectangle de l'onglet exactement, à toute taille**, une gouttière plus large que la place la prenant
  toute. Chaque frontière (entre colonnes, entre rangées) est gardée comme une part de sa place, si bien
  qu'un onglet redimensionné garde ses proportions ; une poignée (`Sash`) la tire, sans laisser un volet
  plus étroit que `controls.look.pane_least` ; les flèches la déplacent quand elle a le focus.
  `event` rend `SplitIntent::Changed` pendant le geste (la part déjà montrée) et `Committed` au lâcher,
  que l'hôte change en commande (`editor.calibrator.*`, au temps 0). `cursor_at` donne la barre de
  redimensionnement sur une gouttière. `draw` ne dessine que les gouttières (le cadre de la fenêtre, la
  couleur `chassis`, entre les volets ; l'accent sur une poignée qui a le focus) : ce que montre un volet
  est à l'hôte, aux rectangles de `lay`. **Choix faits en l'absence du mainteneur (DEC-090), d'après la
  logique de l'éditeur étudié (DEC-277)** : les frontières se tirent, comme les poignées entre les zones
  de l'éditeur (§3.4) et entre les nœuds de l'éditeur étudié (spec §19.1) ; la vue à quatre volets du
  web n'en a pas, l'éditeur de bureau fait mieux ; la disposition de trois est « un grand au début, deux
  à la fin », la première des quatre dispositions à trois vues que la spec relève (§19.4 : « une grande
  à gauche, à droite, en haut, en bas ») ; deux volets ouverts vont côte à côte (la largeur d'un écran
  l'emporte sur sa hauteur). Les autres dispositions de la spec (EX-62 : douze au moins) ne sont pas
  demandées au calibreur (A1.2 C en nomme cinq) : elles viendront avec la vue de scène, au pas 11, par
  le même composant (une variante de plus de `PaneLayout`).
- **`ImagePane`** (`image_pane.rs`). L'hôte lui donne une image de rouge, vert, bleu et alpha (`show`,
  qui la copie dans une mémoire qui ne grandit que pour une image plus grande que toutes les
  précédentes, et refuse une longueur qui ne va pas avec ses côtés : `ImageRefused`). L'image est
  montrée entière, à la plus grande taille qui garde ses proportions, centrée, le reste du volet au fond
  du panneau (la règle « contain » des CSS) ; sans image, l'état vide d'un panneau (son glyphe et sa
  phrase, donnés par l'hôte). **L'image est mise à l'échelle une fois**, quand elle ou la taille où elle
  se montre change, jamais à chaque image de la fenêtre ; redessinée, ses pixels sont seulement copiés.
  À sa taille, ses pixels sont copiés tels quels. Plus petite, chaque pixel montré est la moyenne de la
  lumière de ceux qu'il couvre : l'image est lue en lumière linéaire sur seize bits (ses canaux sont
  sRGB), prémultipliée par son alpha, pondérée par un triangle aussi large que le pas entre deux pixels
  montrés, en nombres entiers (des poids dont la somme vaut exactement 2¹⁴, si bien que toute somme
  tient sur trente-deux bits), en deux passes (en travers, puis en bas, ligne à ligne dans l'ordre de la
  mémoire), puis réécrite en sRGB par une table de 2¹⁴ pas : un motif fin garde sa luminosité. Plus
  grande, chaque pixel reste un carré net (`controls.look.image_pixels_kept`, vrai par défaut : on juge
  une image du moteur, et les visionneuses d'images des outils graphiques montrent un pixel agrandi comme
  un carré) ou se lisse entre ses voisins. **`prepare(look, rect)`** fait la mise à l'échelle tout de
  suite : un hôte qui reçoit ses images hors de la boucle de sa fenêtre (le temps 1 du calibreur décode
  le PNG de l'enfant hors de la boucle, A1.2 D) la fait là, et `draw` ne fait plus que copier.
- **`CountCurve`** (`count_curve.rs`). Les valeurs qu'un hôte lit, l'une après l'autre, **sur toute la
  durée du volet** (A1.2 H), dans une mémoire fixée à sa création (`controls.look.curve_values`
  places) : chaque place garde la première, la plus basse, la plus haute et la dernière des valeurs
  qu'elle réunit ; tant qu'il reste de la place, chaque valeur en prend une ; quand toutes sont prises,
  elles sont réunies deux à deux (tour 4), si bien que la moitié tient de nouveau toute la durée et que
  chacune réunit ensuite deux fois plus de valeurs : aucune allocation, aucun pic perdu. `push` écrit en
  place ; une valeur qui n'est pas un nombre fini est laissée de côté. Dessinée en une ligne de l'accent
  sur la surface d'un contrôle, épaisse de `controls.look.curve_line`, de la première valeur au début de
  la boîte à la plus neuve au bout de la ligne ; la hauteur va de zéro (ou de la plus basse valeur, si elle est sous zéro, avec alors la
  ligne du zéro, couleur des bords) à la plus haute valeur gardée. Quand plusieurs valeurs tombent dans
  une colonne de pixels, la colonne trace l'étendue de leur plus basse à leur plus haute avec la ligne
  qui vient de la colonne d'avant (la première, la plus basse, la plus haute et la dernière de chaque
  colonne : la méthode M4, qui trace à cette largeur exactement ce que tracerait chaque valeur) ; un pic
  ne tombe jamais entre deux colonnes. Quand elles sont moins nombreuses que les colonnes, la ligne les
  joint droit. Rien n'est dessiné hors de la boîte. Les chiffres en direct (A1.2 H) s'écrivent par les
  composants de texte existants, pas par la courbe.

**Aucun n'est redessiné quand rien ne change** : chacun a `stale`, qui dit s'il doit l'être (le volet :
une image montrée ou retirée, un autre rectangle ; la courbe : une valeur lue, un autre rectangle ou une
autre épaisseur ; les volets : la disposition, une frontière, le focus d'une poignée, le rectangle, la
gouttière) ; un changement de style ou de mots est à l'hôte, qui repeint alors tout (amendement 11,
point 2). **Aucun n'alloue en se redessinant**, ni la courbe en lisant une valeur, ni le volet en
recevant une image des mêmes côtés : prouvé par des essais.

**4. Les réglages** (au §9, à la suite de `controls.look.*`) :

| Réglage | Type | Défaut, et d'où il vient | Bornes | Unité | Portée | Prise d'effet | Dans le jeu livré |
|---|---|---|---|---|---|---|---|
| `controls.look.pane_least` | réel | 140, **par raisonnement** : aussi étroit que la plus petite colonne de l'éditeur (`editor.layout.column_least`), un volet n'est jamais plus étroit qu'un panneau | 1 à 4 096 | point | utilisateur | immédiat | — |
| `controls.look.pane_split` | réel | 0,5, **par raisonnement** : des parts égales, aucun volet d'une division neuve n'est favorisé | 0 à 1 | part | utilisateur | à la prochaine division faite (`reload(resource("split_in_panes"))` : une division garde ses parts) | — |
| `controls.look.curve_values` | entier | 2 048, **par raisonnement** : quelques milliers de places, autant que les colonnes d'un volet large, dans une mémoire de quelques dizaines de kibioctets ; au-delà, les places se réunissent deux à deux, si bien que toute la durée du volet tient dans cette mémoire quelle que soit la cadence des lectures (aucune cadence d'écran supposée, DEC-148) | 2 à 65 536 | place | utilisateur | à la prochaine courbe faite (`reload(resource("curve_of_a_count"))` : les places sont prises à sa création) | — |
| `controls.look.curve_line` | réel | 1, **par raisonnement** : l'épaisseur d'un filet de la charte (un pixel à un pixel par point, `trillion3d-interface.md` §4.10) | 1 à 64 | point | utilisateur | immédiat | — |
| `controls.look.image_pixels_kept` | booléen | vrai, **par raisonnement** : un volet montre une image du moteur à juger, et les visionneuses d'images des outils graphiques montrent un pixel agrandi comme un carré | — | — | utilisateur | immédiat (l'image est remise à l'échelle) | — |

**5. Les techniques, vérifiées sur internet (DEC-313).**

- *La courbe.* La méthode M4 (U. Jugel, Z. Jerzak, G. Hackenbroich, V. Markl, « M4: A
  Visualization-Oriented Time Series Data Aggregation », PVLDB 7(10), 2014,
  https://www.vldb.org/pvldb/vol7/p797-jugel.pdf, lu le 2026-12-11) : pour chaque colonne de pixels,
  « the tuples with the minimum and maximum value, and additionally the first and last tuples » suffisent
  à un tracé de ligne sans erreur à cette largeur. La décimation de Chart.js
  (https://www.chartjs.org/docs/latest/configuration/decimation.html, lu le 2026-12-11) offre « min-max »,
  qui « will preserve peaks », et LTTB, qui garde l'allure mais peut perdre un pic : **rejetée**, car le
  pic d'un compte (une allocation, un réveil de trop) est justement ce qu'on cherche. Nous ne gardons pas
  quatre valeurs par colonne : la ligne est tracée en parcourant les valeurs une fois, chaque colonne
  réunissant l'étendue des segments qui la traversent (même résultat, aucune mémoire de plus, O(valeurs +
  colonnes)). L'anneau est une mémoire réservée une fois, écrite en place.
- *L'image.* Le « contain » des CSS (W3C, CSS Images Module Level 3, `object-fit`,
  https://www.w3.org/TR/css-images-3/, lu le 2026-12-11 : « sized to maintain its natural aspect ratio
  while fitting within the element's content box »). La mise à l'échelle par convolution séparable, le
  support du filtre élargi du rapport quand l'image rétrécit (Pillow, « Filters »,
  https://pillow.readthedocs.io/en/stable/handbook/concepts.html, lu le 2026-12-11 : BILINEAR « on all
  pixels that may contribute to the output value », et son tableau de qualité ; fast_image_resize,
  https://docs.rs/fast_image_resize, lu le 2026-12-11 : convolution séparable en virgule fixe pour les
  pixels de huit bits). La lumière linéaire : fast_image_resize « does not convert image into linear
  colorspace during a resize process ... you have to convert it to a linear color space before
  resizing », et J. Novak, « What every coder should know about gamma », 2016,
  https://blog.johnnovak.net/2016/09/21/what-every-coder-should-know-about-gamma/ (lu le 2026-12-11),
  section « Image resizing » : nous convertissons dans la boucle, par table, sans copie de l'image. Le
  triangle plutôt que Lanczos (le meilleur du tableau de Pillow) : ses lobes négatifs font des franges sur
  les bords nets dont une image d'essai est faite ; le triangle n'en fait aucune et garde la moyenne.

**6. Les essais**, chacun vu rouge avec sa faute posée, puis vert (`cargo test -p t3dd_controls`,
472 verts et 2 ignorés après la conformité de la reprise du lot) :

| Essai | Fichier | La faute qu'il voit (posée, vue rouge) |
|---|---|---|
| `each_layout_places_its_panes_with_no_hole_and_no_overlap_at_every_size` | `panes.rs` | la rangée du bas posée sans la gouttière (deux volets se chevauchent) ; une gouttière plus large que la place qui reste gardée (un trou, un pixel hors de l'onglet) ; cinq dispositions, cinq parts, trois densités, des tailles de 0 à 301 pixels |
| `a_span_cut_keeps_its_length` | `panes.rs` | la même gouttière non bornée |
| `a_tab_passes_to_the_layout_that_holds_its_panes` | `panes.rs` | trois volets donnés à la disposition de quatre |
| `the_panes_lie_in_the_order_of_reading` | `panes.rs` | les quatre volets posés colonne par colonne |
| `a_gutter_dragged_moves_its_boundary_within_the_least_side_of_a_pane` | `panes.rs` | le plus petit côté d'un volet nul (le volet tiré à rien) |
| `a_split_unchanged_is_not_drawn_again` | `panes.rs` | les parts oubliées de ce qui a été dessiné (une frontière déplacée ne redessine pas) |
| `a_split_draws_only_its_gutters_and_allocates_nothing` | `panes.rs` | une liste des volets faite à chaque dessin |
| `the_image_keeps_its_proportions_in_a_pane_of_any_size` | `image_pane.rs` | l'image étirée au volet |
| `an_image_at_its_own_size_lands_pixel_for_pixel` | `image_pane.rs` | le rouge et le bleu permutés ; une image à sa taille passée par la moyenne (un code de travers) |
| `an_image_shrunk_keeps_the_mean_of_its_light` | `image_pane.rs` | la moyenne prise sur les nombres sRGB (128 au lieu de 188) |
| `an_image_shrunk_keeps_its_colour` | `image_pane.rs` | le rouge et le bleu permutés dans le chemin moyenné ; une image à moitié claire posée sur le fond par moitié |
| `an_image_enlarged_keeps_its_pixels_square_unless_smoothed` | `image_pane.rs` | une image agrandie toujours lissée |
| `a_pane_with_no_image_shows_the_empty_state` | `image_pane.rs` | l'état vide non dessiné |
| `an_image_of_the_wrong_length_is_refused` | `image_pane.rs` | une image trop courte acceptée |
| `a_pane_unchanged_is_not_drawn_again_and_a_new_image_allocates_nothing` | `image_pane.rs` | une image neuve des mêmes côtés ne rend pas le volet à redessiner ; l'image copiée dans une mémoire neuve (une allocation) |
| `an_image_prepared_is_only_copied_when_drawn` | `image_pane.rs` | `prepare` qui ne met rien à l'échelle |
| `while_the_size_moves_the_image_is_copied_and_scaled_once_at_rest` | `image_pane.rs` | chaque taille d'un redimensionnement mise à l'échelle |
| `a_copy_while_the_size_moves_takes_the_pixel_under_the_centre_of_each` | `image_pane.rs` | le pixel pris au coin au lieu du centre ; une ligne répétée recopiée à moitié ; la première ligne montrée par la découpe sautée ; une ligne de même largeur que l'image qui oublie les pixels coupés à gauche (huit tailles, dont trois de la largeur de l'image, sans découpe et coupées à gauche, à droite, en haut et en bas) |
| `the_sharp_scaling_and_the_copy_take_the_same_pixel_at_every_size` | `image_pane.rs` | la mise à l'échelle nette qui prend le pixel sous le centre en flottants (4 667 désaccords sous 400 pixels, dont 2 montrés sur 49, pixel 24) ; toutes les paires de côtés jusqu'à 400, depuis le premier pixel et depuis le tiers |
| `a_copy_while_the_size_moves_allocates_nothing` | `image_pane.rs` | une copie de l'image faite pendant le redimensionnement |
| `a_row_copied_lands_within_the_clip_and_allocates_nothing` | `canvas.rs` | une ligne recopiée hors de la découpe |
| `every_value_is_kept_in_places_joined_two_by_two` | `count_curve.rs` | une réunion qui ne double pas les valeurs d'une place (la place d'après une réunion ne garde qu'une valeur) |
| `an_old_peak_stays_after_many_joinings` | `count_curve.rs` | une réunion qui ne garde que la plus haute de la seconde place |
| `the_curve_follows_the_newest_value` | `count_curve.rs` | la plus neuve posée au début de la boîte |
| `the_curve_holds_in_its_box` | `count_curve.rs` | le dessin sans découpe, la hauteur plus grande que la boîte |
| `a_peak_between_two_columns_is_never_lost` | `count_curve.rs` | une seule valeur gardée par colonne de pixels (le pic perdu) |
| `few_values_are_joined_by_a_line` | `count_curve.rs` | un segment qui ne donne que sa dernière colonne (des trous) |
| `a_value_read_and_drawn_allocates_nothing_and_an_unchanged_curve_is_not_drawn_again` | `count_curve.rs` | les lectures oubliées de ce qui a été dessiné ; une copie de l'anneau à chaque valeur |
| `an_image_scaled_into_a_pane_timed` | `image_pane.rs` | une mesure à la main (`#[ignore]`), comme celle de l'ombre de `paint.rs` : rien n'est jugé |

**7. Ce qui n'est pas fait, et ce qui n'est pas mesuré.**

- **Le coût d'une mise à l'échelle n'est pas publié.** La mesure à la main a tourné sur la machine sous
  une charge de 123 (douze cœurs) : ses chiffres (de quelques millisecondes pour une image de 1920 × 1080
  copiée à pixels gardés, à plus de 100 ms pour une image lissée dans un volet de tout l'écran) ne valent
  rien. Ce qu'on sait sans eux : une grande image mise à l'échelle **sur la boucle** de la fenêtre lui
  coûte une image ; c'est pourquoi `prepare` existe, et **le temps 1 du calibreur doit l'appeler hors de
  la boucle**, avec le décodage du PNG (A1.2 D). Pendant qu'on tire le bord d'une fenêtre, le volet remet
  son image à l'échelle à chaque taille : à mesurer au calme, avec la mire `editor-cadence` (pas 3b) ou
  `bench/editeur-interface-locale`, avant que des images n'arrivent en flot (temps 5, par la surface
  partagée de T-EDI-1, qui ne passera pas par ce chemin du processeur). Le banc qui tranche ce chiffre
  revient à l'agent de mesures.
- **Les commandes** des volets (`editor.calibrator.*` : choisir une disposition, tirer une frontière)
  sont au temps 0 du calibreur (pas 7) : ce lot ne rend que des intentions.
- **L'inversion des volets en arabe** suit celle des panneaux, au pas 5 (écart C 5) : aujourd'hui, le
  début est à gauche.
- **Aucune zone de profilage** : `t3dd_controls` ne dépend pas de `t3dd_profiling` ; les zones de
  l'hôte (`editor.image.panel`, amendement 11, point 9) couvrent le dessin d'un volet.
- **Aucune page du manuel** : ces composants n'ont pas de surface pour la personne avant le temps 0 ;
  ses réglages sont dans la référence générée du registre.
- **Aucun essai en fenêtre** : il se fait à la fin, groupé (consigne de l'agent qui conduit).

**Repris au tour 1 de la relecture complète (2026-12-12).** Le volet d'une image ne garde plus la
passe en travers de l'image entière (environ 71 Mo pour une image 4K dans un volet plein écran) : la
passe en bas avance ligne montrée par ligne montrée, avec un anneau d'autant de lignes qu'une ligne
montrée en prend (environ deux fois le pas, plus deux) ; les poids sont faits par arrondi cumulé (leur
somme vaut 2¹⁴ exactement, sans correction après coup), chaque somme bornée à seize bits ; l'image mise
à l'échelle prend sa taille sans remettre ses pixels à zéro (`Canvas::resize_kept`, ouvert à la crate,
`canvas.rs`) ; `stale` prend le `Look` (pixels gardés ou lissés, fond) ; des côtés dont les octets ne
se comptent pas sont refusés (`ImageRefused::TooLarge`). Les volets gardent le plus petit côté d'un
volet à la pose quand la place en tient deux, la part gardée intacte ; une disposition qui perd une
frontière lâche sa poignée ; le curseur de redimensionnement reste tant qu'une poignée est tenue ; un
mouvement de moins d'un pixel ne rend rien ; un lâcher sans place rend la part gardée ; une part non
finie prend le défaut. La ligne de la courbe est aussi épaisse en travers qu'en hauteur, jamais plus
haute que sa boîte. Le défaut de `controls.look.curve_values` passe à 2 048 (point 4), pour que sa
promesse tienne. Essais neufs, chacun vu rouge avec sa faute posée : `an_image_shrunk_keeps_only_a_ring_of_rows`
(l'image entière gardée), `an_image_shrunk_to_a_few_pixels_keeps_its_white` (18 331 pixels dans 3 :
chaque poids arrondi seul), `an_image_too_large_to_count_is_refused` (un compte qui fait le tour),
`a_share_at_an_end_lays_its_pane_at_the_least_side_and_is_kept` (aucun plus petit côté à la pose ; une
part non finie prise pour zéro), `a_handle_held_keeps_its_bar_moves_by_whole_pixels_and_lets_go_with_its_boundary`
(aucun curseur tenu ; un mouvement de 0,4 pixel rendu ; un lâcher sans place rendant zéro ; une poignée
gardée quand sa frontière disparaît), `a_thick_line_is_thick_across_and_held_by_a_low_box` (une ligne
d'une colonne) ; et dans `a_pane_unchanged_is_not_drawn_again_and_a_new_image_allocates_nothing`, `stale`
aveugle aux pixels gardés ou au fond.

**Repris au tour 2 (2026-12-12).** **`sash.rs` entre au lot** : la poignée gagne `Sash::holds()` (sur le
modèle de `ScrollBar::holds`), que `PaneSplit` lit au lieu d'une marque à lui : le curseur de
redimensionnement reste aussi quand une flèche est pressée pendant un glisser. **Un appui et un lâcher
sur une gouttière sans mouvement n'écrivent aucune part** (au lâcher ou à la perte du focus sans
`Changed` depuis l'appui, `SplitIntent::None`) : la frontière dessinée, tenue au plus petit côté d'un
volet, n'est pas la part gardée ; seuls un vrai déplacement ou un pas au clavier en écrivent une (essai
`a_press_and_a_release_with_no_move_write_no_share`, rouge quand le lâcher rend la frontière dessinée,
`Committed(Across, 0.14)` pour une part de 0). La ligne épaisse de la courbe ne pose plus de blocs qui
se chevauchent : chaque colonne de pixels est remplie une fois, sur l'union des rangées des colonnes de
la courbe qui la couvrent (plus petit haut et plus grand bas, glissants dans un anneau aussi large que
la ligne, réservé une fois et qui ne grandit que pour une ligne plus épaisse) ; essai
`a_thick_line_filled_once_by_column_is_the_line_of_the_blocks` (le même rendu que les blocs, de 1 à 7
pixels d'épaisseur ; vu rouge sur la dernière colonne de la boîte quand la fenêtre glissante était
coupée au bout de la courbe). La doc de `ImagePane::stale` dit que le reste du `Look` et les mots de
l'état vide sont à l'appelant. Le défaut de `curve_values` reste 2 048 ; son origine ne promet plus une
valeur par colonne d'une largeur d'écran (point 4). `TapTable::most` est porté par les deux tables, lu
par celle des rangées seulement : sa doc dit pourquoi.

**Repris au tour 3 (2026-12-12).** `CountCurve::new` prend le `curve` du `Look` (le nombre de valeurs et
l'épaisseur de la ligne) et réserve dès sa création l'anneau des rangées pour cette épaisseur : dessinée
avec elle ou une plus fine, la courbe n'alloue rien, dès son premier dessin ; une ligne plus épaisse
(une autre densité, un réglage changé) le fait grandir une fois. L'essai
`a_value_read_and_drawn_allocates_nothing_and_an_unchanged_curve_is_not_drawn_again` compte dès le
premier dessin (rouge quand l'anneau se réserve au premier dessin). La ligne épaisse ne calcule que les
colonnes de pixels de la boîte. Chaque appui que prend une poignée repart sans mouvement, même après un
lâcher perdu (essai `a_press_and_a_release_with_no_move_write_no_share`, étendu, rouge quand seul le
passage de lâchée à tenue efface le mouvement) ; les docs de `SplitIntent::Committed` et de
`PaneSplit::event` disent qu'un lâcher, ou une perte du focus, sans mouvement depuis l'appui rend
`SplitIntent::None`.

**Repris après la conformité (2026-12-12).** La courbe garde toute la durée du volet en mémoire
fixe, ses places réunies deux à deux quand elles sont toutes prises (point 3 ; essais
`every_value_is_kept_in_places_joined_two_by_two` et `an_old_peak_stays_after_many_joinings`, ce dernier
rouge quand une réunion ne garde que la plus haute de la seconde place). **Pendant qu'on redimensionne,
rien de lourd sur la boucle** : tant que la taille du volet bouge d'un dessin à l'autre, l'image déjà mise
à l'échelle est seulement recopiée à la nouvelle taille, chaque pixel le plus proche, et le volet reste
à redessiner ; dessinée de nouveau à une taille qui ne bouge plus, l'image est mise à l'échelle une
fois (ou par `prepare`, hors de la boucle) ; essai
`while_the_size_moves_the_image_is_copied_and_scaled_once_at_rest` (aucune mise à l'échelle pendant
une suite de tailles, une seule au repos ; rouge quand chaque taille est mise à l'échelle).
`pane_split` et `curve_values` déclarent leur prise d'effet (`reload(resource(…))`), `pane_split` vient
du raisonnement, `pane_least` et `curve_line` ont une borne basse d'un point, l'origine de
`curve_values` ne suppose aucune cadence ; `TENT_REACH` est dit choix fixé du filtre (le contrôle des
valeurs en dur n'admet que les sortes `math`, `format`, `standard` et `structure` : il est marqué
`structure`, sa phrase dit le choix et sa raison) ; une part non finie prend le défaut compilé du
réglage, et la doc de `PaneSplit::new` le dit ; chaque conversion `as` qui reste porte sa phrase
d'invariant ; le tableau de `widgets.rs` cite `prepare`, `set_layout`, `set_share` et `focus` ; la doc
des deux modules dit qu'un « volet » est ici une part d'un onglet, pas une fenêtre du système
(`t3dd_editor/src/panes.rs`). Le lot attendait, pour sa fusion, l'accord du mainteneur sur `mires.md`
amendement 1 (dit par la conformité, porté par l'agent qui conduit) : il est donné, questionnaire du
2026-12-12 (DEC-315).

**Repris à la reprise du lot (2026-12-12).** `develop` fusionné dans la branche (les amendements 16 et
17 gardés à leur place, après celui-ci ; aucun composant de L3 ni de L2b n'est réécrit ici : ce lot
n'emploie ni `Slider`, ni `SliderField`, ni les mots d'une ligne de propriété). Le numéro 15 relu libre
sur toutes les branches (14 sur `lot/doublons-28-petits`, 16 et 17 sur `develop`). **La copie faite
pendant un redimensionnement** (relue au tour 1 de la reprise) :
- **chaque pixel est celui sous son centre**, comme la mise à l'échelle nette le prend
  (`TapTable::lay`) : la colonne du pixel `x` de `largeur` montrés, depuis une image large de `l`,
  vaut `⌊(2x + 1)·l / (2·largeur)⌋`, et la ligne de même ; l'image ne saute plus d'un demi-pixel
  quand la mise à l'échelle nette arrive au repos (décision de l'agent qui conduit) ;
- **aucune division par pixel** : le long d'une ligne, la colonne avance du quotient et du reste de
  `2·l` sur la base `2·largeur` (un analyseur différentiel en entiers, la méthode des tracés à pas
  entiers : une addition et, quand le reste déborde, un pas de plus ; « Digital differential analyzer
  (graphics algorithm) », Wikipédia, lu le 2026-12-12), la même colonne que la division, une seule
  division par ligne (une division de 64 bits par pixel en coûtait de l'ordre de dix millions par image
  pour un volet de tout un écran de 4 112 × 2 658 pixels) ; une ligne aussi large que l'image est
  copiée d'un bloc ;
- **une ligne de l'image répétée en hauteur est recopiée** de la ligne peinte juste au-dessus, d'une
  copie dans la mémoire de la toile (`Canvas::copy_row`, ouvert à la crate dans `canvas.rs`, sans
  allocation), sans refaire le pas ;
- **les lignes que cache la découpe ne sont pas calculées** : la boucle part de la première ligne
  montrée et s'arrête à la dernière (`Canvas::clip_rows`) ;
- une place trop grande pour se compter (`checked_mul`) saute sa ligne ;
- **la règle du pixel sous le centre ne s'écrit qu'une fois** (conformité de la reprise) : `under_centre`
  la calcule en entiers, et la mise à l'échelle nette (`TapTable::lay`) comme la copie (`Centres`, le pas
  le long d'une ligne et d'une colonne) la prennent toutes deux ; elles donnent toujours le même pixel,
  et l'image ne saute pas quand la copie laisse la place à la mise à l'échelle au repos. Chaque
  conversion `as` du lot porte sa phrase d'invariant ; celles des essais, une phrase par module.

Essais `a_copy_while_the_size_moves_takes_the_pixel_under_the_centre_of_each`,
`a_copy_while_the_size_moves_allocates_nothing` et `a_row_copied_lands_within_the_clip_and_allocates_nothing`
(au point 6, chacun vu rouge avec sa faute posée).

**8. Ce que cet amendement touche.** Le §3.5 gagne trois composants à sa liste (`PaneSplit`, `ImagePane`,
`CountCurve`) ; le §9 gagne les cinq lignes du point 4 ; la ligne `composants-calibreur` du §14.2 garde
son contenu et sa place, ses fichiers lus selon le point 2. Le statut et le bloc « Validation » ne
changent pas.

### Amendement 16 — le pas 2 : l'inventaire des gestes, les données gardées, les commandes neuves, les menus et raccourcis en données (2026-12-12)

| | |
|---|---|
| **Écrit par** | l'implémenteur du lot `editeur-commandes` (pas 2, branche `lot/editeur-commandes`, partie de `develop` à `2448fe18f`), le 2026-12-12, **avant de coder**, comme la ligne du pas 2 le demande |
| **Nature** | **validé par l'agent qui conduit le 2026-12-12 (DEC-233), après cinq tours de la relecture complète, la conformité finale et la relecture de ses retouches, et le contrôle complet du lot** ; amendement de précision : il écrit l'inventaire que le §9 demande au départ du pas 2, et comment le lot tient chaque part de sa ligne là où le design ne le disait pas ; **aucune promesse n'est retirée** (DEC-264) ; quatre réglages neufs, déclarés et montrés dans la fenêtre Réglages (`editor.chart.column_most`, `editor.recent_projects_most`, `editor.collections_most`, `editor.scroll_unknown_most` : la table « Réglages » du §9 les reçoit, point 10), une feature neuve de la crate (`self-test`, point 10), aucune dépendance neuve, aucun `unsafe`. Les numéros 14 et 15 sont pris (`lot/doublons-28-petits`, `lot/composants-calibreur`) : 16 est le premier libre sur toutes les branches, relu le 2026-12-12 |
| **Validé par** | — |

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
| 17 | la page, la recherche et la ligne de la fenêtre Réglages : une page choisie dans sa liste, une recherche tapée, `Aide › Raccourcis` qui ouvre la page des raccourcis, `--settings <page>`, `--open <ligne>` | `config.rs` `Config::choose`, la recherche ; `app.rs` `menu_event` (`self.config_page = Some(PageId::Shortcuts)`), `follow_settings` (`config_page`, `config_press`) | `editor.settings.open {page?, search?, name?}` étendu (une seule extension, accordée avec `editeur-reglages.md` §9 et son amendement 2, point 16) |
| 18 | les événements de fenêtre qui changent ce que l'éditeur garde : le plein écran pris ou quitté par le bouton vert du système ; la fenêtre Réglages, une fenêtre de l'éditeur fermées par leur bouton du système ; une fenêtre qui ne s'ouvre pas | `app.rs` `fullscreen_from_window` (`editor.fullscreen = filled`), `follow_settings` (`settings_open = false`), `follow_windows` (`windows[place] = false`), `close_*_by_system` | les commandes qui existent : `editor.fullscreen.set`, `editor.settings.close`, `editor.window.set {open: false}` |
| 19 | **la remise en place d'un geste abandonné au début de la fabrication d'un monde** | `app.rs` `give_up_edits`, `GivenUp::put_back` | **aucune** : la seule exception (amendement 1, point 1 (a)), nommée par l'essai, levée au pas 6 |

**Ce qui n'est pas une action** (le §9 le dit ; le lot le précise sur ce qu'il a lu) : le survol, le focus et la zone qui a la main (`hand.rs`, `editor.focused`), une liste ou un menu ouvert, les touches tapées dans un champ avant sa validation, la poignée tenue ; **les champs d'une boîte de dialogue que l'éditeur oublie en la fermant** (la fenêtre « Nouveau document » : sa sorte, son modèle, son nom, son dossier, tant que sa création n'existe pas ; la recherche de la fenêtre Modules ; l'ordre du tableau des Licences) ; la tuile sous le pointeur et la carte d'un récent choisie avant d'être ouverte ; les volets de la barre d'état. Ce que l'éditeur garde au-delà du geste ou de la boîte est une donnée gardée, écrite par une commande.

**Point 2 — les données gardées ne s'écrivent que dans l'application d'une commande.** Elles passent dans une seule structure, `Kept` (`session.rs`), champ privé de `Editor` : la lecture par `Editor::kept()` (partout), l'écriture par `Editor::kept_mut(Writ)` seulement. `Writ` est un jeton vide dont le seul constructeur est privé à `command.rs` : seuls les gestionnaires des commandes en font un. **Le compilateur garde la règle** : une écriture hors d'une commande ne compile pas. `Kept` tient l'entité choisie, l'outil, les panneaux ouverts, la disposition et ses tailles, la vue agrandie, le défilement de chaque panneau, la racine de l'arbre, les branches des dossiers, le dossier et son ordre, la façon de compter du compteur, le plein écran, les recherches, la fenêtre Réglages et ce qu'elle montre, les fenêtres de l'éditeur, les modules, les parties de la scène, les filtres du journal ; et, neufs, les documents (ouverts, choisi, récents), les sections repliées, les choix des barres de la vue, la vue des fichiers, les collections, les valeurs des champs d'exemple, les axes tenus, le projet et ses récents. **Restent hors de `Kept`**, écrits par la boucle, parce qu'ils ne sont pas un choix de la personne : la caméra pour ce qui suit la fenêtre (son objectif, `set_lens`) et le réglage (sa vitesse au changement de `editor.navigation.fly_speed`), la profondeur de l'historique (son réglage) et le document devant (qu'il lit des documents gardés), le monde demandé et le monde en fabrication, le focus, les demandes à la boucle qu'elle consomme (ramener une fenêtre devant, vider le journal). **L'essai** `every_gesture_of_the_self_test_is_a_command_in_the_calls_log` (`selftest.rs`) : l'auto-essai compare, à chaque image, une copie de `Kept` et la version des éditions du monde à celles de l'image d'avant ; un changement sans aucun appel appliqué depuis fait échouer l'auto-essai en nommant le geste, sauf l'image où une remise en place a eu lieu (la seule exception, nommée) ; l'essai unitaire joue cette règle sur des images données, la faute posée (un changement sans appel) rouge, l'exception verte. L'auto-essai en fenêtre la joue sur chaque geste de son script, à la passe groupée.

**Point 3 — les commandes neuves.** Toutes de classe `control`, aucune destructrice, aucune ne s'annule (ce sont des données de l'éditeur, jamais d'un document : §2, Q-2 à Q-5) ; chacune a son plan d'essai à blanc, qui refuse comme l'application refuserait et dit en une ligne ce qui changerait ; chacune a son essai, vu rouge avec sa faute posée puis vert.

| Commande | Arguments | Refus | Effet |
|----------|-----------|-------|-------|
| `editor.document.open` | `document` (rang parmi les documents du projet) | `editor.unknown` | ouvre le document, ou choisit son onglet s'il l'est ; il passe en tête des récents |
| `editor.document.set_chosen` | `tab` | `editor.unknown` | choisit l'onglet |
| `editor.document.close` | `tab` | `editor.unknown` | ferme l'onglet ; le suivant est choisi à sa place, sinon le précédent ; aucun : l'accueil |
| `editor.layout.size.set` | `edge` (le rang de la poignée, `ui::Edge::ALL`), `size` (points pour une colonne et la bande basse ; part de 0 à 1 pour un partage de moitiés) | `editor.unknown`, `editor.bad_size` (hors des bornes de la charte : `column_least` à `column_most`, `split_range`) | règle la taille ; la disposition suit à l'image ; pendant le geste, la zone suit le pointeur à l'écran aussitôt (l'écho, hors de `Kept`, comme le texte tapé avant validation) et un seul appel part par image (le dernier point, comme la caméra, amendement 11 point 4) |
| `editor.fold.set` | `panel` (rang ; `PANEL_COUNT` : l'accueil), `section` (0 à 31 : un bit d'un mot, une borne fixe de structure ; au-delà, refusé aussitôt par les bornes des arguments), `open` | `editor.unknown` | replie ou rouvre la section |
| `editor.view_tool.set` | `list` (le rang de la liste dans la barre du haut de la vue), `line` | `editor.unknown` | garde le choix de la liste (le mode, le pas de la grille, de l'angle, de l'échelle) |
| `editor.files_view.set` | `grid`, `tile` (côté des tuiles en points ; 0 : celui de la charte ; sinon de `controls.look.tile_least` à `tile_most`) | `editor.bad_size` | la façon dont le panneau des fichiers les montre |
| `editor.collection.create` | `name` | `editor.no_name`, `editor.full` (les collections gardées tiennent `editor.collections_most`) | une collection neuve, rendue par son rang (`{rank}`) |
| `editor.field.set` | `field` (le nom du champ, table du point 1, lignes 9 à 14 : `list.generation.family`, `form.0.1`…), `value` (en mots : un rang, un nombre, un texte, `true`), `entity_index` et `entity_generation` (pour un axe tenu ; zéro : aucune entité) | `editor.unknown_name` (aucun champ de ce nom), `editor.setting_refused` (une valeur qui ne lui va pas), `editor.gone` | la valeur du champ ; un champ qui porte un réglage du moteur n'est pas un des siens : il s'écrit par `setting.set` (refusé ici, son nom dit) |
| `editor.project.open` | `folder` ; `opened` (`false` par défaut : la fenêtre seule le dit `true`, une fois le dossier lu) | `editor.no_name` ; `editor.not_read` (`opened` pour un dossier que la fenêtre n'a pas lu) ; un dossier illisible, dit au journal à la lecture, hors de l'image | sans `opened` : le dossier demandé, lu hors de l'image ; avec : le projet lu entre en tête des récents, le choix et le défilement du navigateur repartent ; l'hôte y démarre à l'ouverture suivante |
| `editor.recent_project.remove` | `folder` | `editor.no_name`, `editor.unknown_name` (aucun récent de ce dossier) | le projet quitte les récents ; la fenêtre l'appelle pour un récent dont le dossier n'existe plus, comme « Ouvrir récent » des systèmes |
| `editor.scroll.move` (étendue) | `panel?` (rang ; sans lui : l'arbre de la scène), `lines` | `editor.unknown`, `editor.bad_size` (un nombre de lignes qui n'en est pas un) | fait défiler la place de `lines` lignes de la molette, depuis la place montrée, bornée à sa fin (ou à `editor.scroll_unknown_most` tant qu'elle n'est pas connue) |
| `editor.settings.open` (étendue) | `page?` (le nom d'une page, `page_named`), `search?`, `name?` (le nom d'une ligne : sa page, défilée jusqu'à elle, le focus sur son contrôle), `in_place` (`false` par défaut ; `true` : la fenêtre ouverte reste où elle est, ce que la fenêtre demande pour elle-même) | `editor.unknown_name` (aucune page, aucune ligne de ce nom — pour une ligne du moteur avant le schéma, gardée puis jouée à sa venue, `editeur-reglages.md` amendement 2 point 16) | ouvre la fenêtre, ou la ramène devant, sur ce qu'elle nomme ; sans argument, comme aujourd'hui |

L'essai `open_by_name_scrolls_to_the_line_and_focuses_it` (`config.rs`) : la fenêtre ouverte par le nom d'une ligne, sans être montrée, est sur la page de la ligne, défilée de façon que la ligne soit entière dans la vue, et le focus est sur son contrôle ; faute posée : le défilement oublié, rouge. `--settings <page>` et `--open <ligne>` passent par cette commande ; `--open` d'une ligne du moteur avant le schéma est **gardée, puis pressée** : son nom attend la venue du schéma (amendement 2 d'`editeur-reglages.md`, point 16), puis la ligne est pressée comme celle d'une liste de l'éditeur (le geste de `--open`, le point de la ligne de commande de `play_as_a_person`).

**Point 4 — la table des menus et des raccourcis en données de commandes** (§3.3, Q-11 ; `commandes.md` §3.10). Chaque `Action` dit sa commande par sa `CommandRef` (la constante `REF` que la macro des commandes engendre : une commande forcément inscrite), plus par un texte : `Action::command()` ; `Action::request` en prend le nom. La table des menus (`shell::MENUS`), les touches (`KEYS`), les actions qu'une touche joue (`BOUND`), les barres de la vue, les menus du clic droit et le choix du projet ne nomment que des actions, donc des commandes. **La parité interne** : l'essai `every_row_key_and_button_names_a_command_of_the_registry` parcourt toutes ces liaisons et résout chacune par le registre gelé (`Registry::resolve`) ; une liaison qui ne résout pas une commande inscrite le fait échouer (la faute posée : une `CommandRef` d'un nom absent). **Le raccourci par son nom** (PIL-1, la ligne d'`editor.shortcut.set` au §9) : chaque action qu'une touche joue a un nom stable, celui de sa commande, suivi de `:` et d'une variante quand deux actions jouent la même commande (`editor.camera.step:forward`, `editor.tool.set:move`, `editor.camera.move:turn_left`) ; `editor.shortcut.set {action}` prend ce nom (un nom inconnu : `editor.unknown`) ; le fichier des raccourcis s'écrit par noms (version 2) et lit encore la version 1 (par numéros, qui ne changent pas), pour que les raccourcis d'une personne ne se perdent pas.

**Point 5 — les directions du vol lues par la touche physique** (amendement 1, point 2 (a), ce qui la lève ; codé, point 9). Une direction se lit par la place de la touche sur le clavier (`KeyEvent::physical_key`, documentation de winit 0.30.13, relue le 2026-12-12) et par ses modificateurs **moins la touche d'accélération** (`editor.navigation.boost_key`). La capture d'une direction garde la place de la touche pressée (son signe sur la disposition de référence, `place_sign`), non le signe qu'elle tape : sous une disposition AZERTY, la touche à la place de W reste « avant ». **Admise** : toute combinaison sans ⌘ ni Contrôle (une lettre, un chiffre, un signe, avec ou sans Option ou Maj, quand ni l'une ni l'autre n'est la touche d'accélération). **Refusée**, dits à la page et par `editor.bad_keys` comme aujourd'hui : une combinaison avec ⌘ ou Contrôle, et une qui tient la touche d'accélération — **les deux refus que l'amendement 1 soumet au mainteneur (§13.4), inchangés** ; l'écart du §13.1 se réduit à eux. EX-32 reste « en partie » jusqu'à sa réponse.

**Point 6 — la remise en place d'un geste abandonné** reste la seule écriture sur le monde hors d'une commande (amendement 1, point 1 (a)) : la boucle note l'image où elle a lieu (`given_back`), que l'essai du point 2 nomme comme sa seule exception ; toute autre écriture le fait échouer.

**Point 7 — `preview` → `editor`.** Le module du registre, les noms des commandes, des types de leurs arguments (`editor.entity_args`…), des codes d'erreur (`editor.making`…), les essais, le journal des événements, les commentaires et les textes d'origine des réglages (« la valeur de l'aperçu » devient « la valeur de la première version de l'éditeur ») ; le module Rust des commandes s'appelle `commands` (`command::commands::SET`), pour ne pas prendre le nom du module `crate::editor`. Aucun alias : l'ancien nom part dans le lot. Critère : aucune occurrence du mot dans `crates/t3dd_editor`.

**Point 8 — les sources de la méthode (DEC-313)**, lues le 2026-12-12 :

- *Menus et raccourcis comme données qui nomment une commande.* Visual Studio Code, `contributes.keybindings` et `contributes.menus` (https://code.visualstudio.com/api/references/contribution-points) : « Contribute a key binding rule defining what command should be invoked when the user presses a key combination », et un élément de menu « contains the command that should be invoked when selected and the condition under which the item should show » ; Zed, *Key bindings* (https://zed.dev/docs/key-bindings) : « Almost all of Zed's functionality is exposed as actions », une touche liée à une action par son nom, ses arguments en tableau (`["workspace::ActivatePane", 0]`). Nous faisons de même, et plus : la liaison est une constante engendrée (elle ne peut pas nommer une commande absente), l'essai de parité la résout par le registre, et le nom d'un raccourci est celui de sa commande, que le terminal, MCP et UTCP appellent.
- *L'annulation des gestes continus et les journaux d'actions rejouables.* Qt, `QUndoCommand::mergeWith` et `id()` (https://doc.qt.io/qt-6/qundocommand.html) : la compression de commandes de même identité, l'annulation de la commande fondue valant celle des deux ; Godot, `UndoRedo.MERGE_ENDS` (https://docs.godotengine.org/en/stable/classes/class_undoredo.html) : « Keeps only the first action's "undo" operations and the last action's "do" operations. Useful for sequential changes to a single value » ; Blender, les drapeaux des opérateurs (https://docs.blender.org/api/current/bpy_types_enum_items/operator_type_flag_items.html) : `REGISTER` (« Display in the info window »), `UNDO_GROUPED` (« Push a single undo event for repeated instances of this operator »). Ce lot en retient : un geste continu de l'éditeur (une poignée tirée) envoie **un appel par image, le dernier état**, et ne pose **aucun pas d'annulation** (une donnée de l'éditeur ne s'annule pas) ; chaque appel est au journal des appels, si bien que le rejeu redonne la même disposition (PIL-8). La fusion des pas d'un geste d'un document (la poignée d'une entité) reste au pas 6, sur les transactions de `commandes.md` §3.8, qui la font par le moteur.

**Point 9 — ce que le code a fixé (2026-12-12), là où les points 1 à 8 disaient autrement.**

- *Deux noms changent, par la grammaire des commandes* (`commandes.md`, `t3dd_command::grammar::VERBS` : « each verb has one meaning, and the list grows only by amendment ») : `choose` n'est pas un verbe. `editor.document.choose` s'appelle **`editor.document.set_chosen`** (la forme `verbe_objet`, comme `editor.camera_target.set_chosen`), et `editor.field.choose` s'appelle **`editor.field.set`**. Rien d'autre ne change : arguments, refus, effets du point 3.
- *Les codes.* Quatre codes neufs, chacun avec ses mots en quinze langues (`labels.rs`) : `editor.bad_size` (une taille qu'une poignée, une tuile ou un défilement ne prend pas ; `RefusedSize`), **`editor.unknown_name`** (aucun champ, aucune page, aucune ligne, aucune action qu'une touche joue de ce nom ; `editor.unknown` reste pour un numéro ; `RefusedUnknownName`), `editor.full` (une liste gardée à son maximum ; `RefusedFull`) et `editor.not_read` (un projet dit lu que la fenêtre n'a pas lu ; `RefusedNotRead`). Le tableau du point 3 les porte.
- *`editor.field.set`* porte `field`, `value` et, pour un axe tenu, `entity_index` et `entity_generation` (zéro : aucune entité), l'argument facultatif d'une entité n'existant pas dans la réflexion des arguments ; la valeur refusée répond `editor.setting_refused`, un axe tenu sans entité ou pour une entité partie `editor.gone`. Les valeurs d'un formulaire s'écrivent en mots : `true`, un nombre, un texte, `#rrggbb`, deux nombres séparés d'une espace pour une étendue.
- *`editor.scroll.move`* : `panel` est facultatif (sans lui, l'arbre de la scène, en rangées, comme avant) ; les autres places défilent en lignes de la molette (une ligne, un contrôle de haut), gardées par place ; après les panneaux viennent la colonne des dossiers du navigateur, puis la bibliothèque de l'accueil. **Toutes branchées** (la molette, et la barre de chacune qui en a une) : la palette, les propriétés, les réglages du jeu, la qualité, la génération, la liste et les tuiles du navigateur, sa colonne des dossiers, les tuiles de la bibliothèque de la bande et de l'accueil, le journal (vers ses lignes plus anciennes) et l'historique (en remontant depuis sa fin). Le journal, l'historique et la génération ne défilaient pas avant ce lot : ils montraient ce qui tenait ; ils défilent désormais, bornés à leur fin. Le panneau des problèmes est un état vide : rien à faire défiler. Une seule règle montre une place telle que gardée, après un geste et après une commande. Essais : `every_place_that_scrolls_keeps_its_own_scroll_by_the_command` et `the_history_and_the_generation_are_drawn_scrolled_as_kept`.
- *`editor.settings.open`* : `page`, `search` et `name` sont des `Option<String>` ; une page choisie dans la liste de la fenêtre, une recherche tapée y passent (la fenêtre les montre aussitôt, la commande les garde). `--settings <page>` l'appelle ; **`--open <ligne>` garde son geste** : après la commande qui ouvre la fenêtre, il presse la ligne (ouvrir sa liste est le geste d'une personne, pas une donnée gardée), comme avant ; aller à une ligne par son nom, sans rien ouvrir, est `name`.
- *Les menus et raccourcis* : chaque action nomme sa commande par la constante `REF` que la macro engendre (`commands::<Gestionnaire>Command::REF`), les gestionnaires étant `pub(crate)` pour que leur type se nomme hors du module ; le module Rust des commandes s'appelle `commands`. Les noms des actions qu'une touche joue sont écrits une fois, avec la liste (`BOUND_LIST`).
- *Les données gardées hors de `Kept`, écrites ailleurs qu'une commande, nommées* : ce que les fichiers de la personne rendent à l'ouverture (`Editor::restore_kept`, avant toute commande, contrôlé en débogage) ; l'entité choisie qui suit sa poignée neuve quand un monde fait par sa commande arrive de son fil (`Editor::carry_chosen`, la même entité) ; les raccourcis de la séance (`Session::shortcuts`), écrits par `editor.shortcut.set` et lus du fichier à l'ouverture. L'auto-essai admet l'image où arrive un monde fait par sa commande (la fin de cette commande), en plus de la seule exception du point 6.
- *Les fichiers hors de la ligne du pas 2*, pour une ou quelques lignes, dits ici faute d'avoir pu le demander avant : `editor.rs` (`Sizes::of`, `Sizes::with`, la règle unique d'une taille de poignée), `labels.rs` (deux refus), `guard.rs` (la première ligne du fichier des raccourcis, version 2), `engine_settings.rs` (un essai), et pour les seuls mots `preview` : `settings.rs` (le réglage `editor.chart.library_preview` devient `editor.chart.library_chosen`), `theme.rs`, `args.rs`, `sysmenu.rs`, `presenter.rs`, `ui.rs`, `navigation.rs`, `swarm.rs`, `history.rs`, `sample_data.rs` ; dans `t3dd_controls` : `widgets/category.rs` (`Shelves::categories`, `folded`, `set_folded`, `show`, `query` hors des essais, `set_query`, `offset`, `scroll_to` : ce que l'hôte garde de la palette, rendu) et l'export de `FormIntent` (`widgets.rs`) ; `docs/help/en/editor/editor.md`. Les tours de relecture ont touché aussi, pour une ou quelques fonctions chacun : `asks.rs` (la boîte du système d'un dossier), `shell.rs` et `sysmenu.rs` (Fichier › Ouvrir un projet, Fichier › Projets récents), `selftest.rs` (la barrière `self-test`), `Cargo.toml` de la crate (la feature `self-test`) ; dans `t3dd_controls` : `widgets/form.rs` (`Form::editing`), `widgets/number.rs` (`NumberField::is_pressed`, un clic lâché hors du champ abandonné), `widgets/scroll.rs` (`scroll::most`, `Rows::most`), `widgets/folders.rs` et `widgets/menu.rs` (`scroll::bounded`), `widgets/tree.rs` (la fin rendue par le dessin), `widgets/composed_tests.rs` (leurs essais).
- *Le point 5, codé.* Une direction se lit par la place de sa touche (`command::placed_key`, la table `PLACE_SIGNS` des lettres, des chiffres et de la virgule, sans allocation ; sinon une touche nommée). La capture d'une direction reçoit cette place (`Config::capture_takes_places`). `may_hold` lit `editor.navigation.boost_key`, comme la fenêtre, la commande et la lecture du fichier. Les mots de `ShortcutKeyAlone` disent la règle neuve dans les quinze langues. Les essais de l'ancienne règle sont mis à jour ; essais neufs : `a_way_of_the_flight_is_read_by_the_place_of_its_key`, `a_way_of_the_flight_is_given_any_keys_but_command_control_and_the_boost`, `a_way_of_the_flight_captures_no_key_held_with_the_boost_and_warns_of_it`, `a_file_giving_the_flight_keys_held_with_the_boost_leaves_them_out`.
- *`editor.project.open {folder}`, codé*, sur le redémarrage de l'hôte de L1 d'`editeur-reglages.md` (amendement 2, point 13). La commande garde le dossier demandé et les projets ouverts, le plus récent d'abord ; elle refuse un dossier non nommé (`editor.no_name`). Le dossier se lit hors de l'image, sur un fil à lui (`project-reader`, un à la fois, rejoint dès sa réponse ; à la fermeture, il est lâché sans être attendu : il ne fait que lire un dossier, n'écrit rien, et sa réponse ne trouve plus personne ; il s'ajoute aux fils du §5). Lu, le navigateur montre le projet et `editor.project.path` est écrit pour lui : l'hôte démarre dessus **à l'ouverture suivante** de l'éditeur, par le redémarrage du point 13. Un dossier illisible est refusé au journal avec le message du système. Essai sans fenêtre : `a_project_is_opened_by_its_command_and_a_folder_that_is_no_project_is_refused`. **Ce qui reste, au pas suivant** :
  - redémarrer l'hôte pendant que l'éditeur tourne. L'attente bornée du point 13 se fait avant la première image ; la faire pendant la marche demande de quitter l'hôte hors de l'image (la demande H à `core.md`) : **inscrit au pas 8 `editeur-fenetre`** (§14.2), le seul report qui reste.

  La ligne « Ouvrir un projet » du choix du projet et `Fichier › Ouvrir un projet…` (⌘O) ouvrent désormais la boîte du système d'un dossier (`asks::folder`, `rfd`, sans attente : la boucle lit sa réponse à chaque tour), qui appelle `editor.project.open` ; `Fichier › Projets récents` liste les projets ouverts, le plus récent d'abord (point 10).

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
- *Ouvrir un projet, les projets récents* (la promesse du point 1 ligne 16 et du §9, tenue ; DEC-090, décision du conducteur). La ligne « Ouvrir un projet » du choix du projet et `Fichier › Ouvrir un projet…` (⌘O) montrent la boîte du système d'un dossier (`asks::folder`, `AsyncFileDialog::pick_folder` de `rfd`, déjà employé pour les fichiers) ; le dossier choisi part par `editor.project.open`. `Fichier › Projets récents` liste les projets ouverts, le plus récent d'abord, par le nom de leur dossier, comme `Fichier › Documents récents` liste les documents (le menu `File › Open Recent` des applications de bureau) ; un clic en rouvre un par la même commande. Ils se gardent d'une ouverture à l'autre dans un fichier des préférences de la personne, à côté de la disposition et des raccourcis (`recent-projects.txt`, sa première ligne `trillion3d-editor-recent-projects 1`, un dossier par ligne ; illisible, mis de côté et dit au journal comme les autres), lu à l'ouverture dans la limite d'`editor.recent_projects_most`, écrit à la fermeture. Essais : `the_recent_projects_of_the_file_menu_name_their_folders_and_none_says_so`, `the_recent_projects_read_back_as_they_were_written`.
- *Les projets récents, relus* (2026-12-12).
  - Un clic sur un récent ouvre le dossier que le menu montrait (`ProjectsMenu::shown`, `project_clicked`), jamais celui qui tient ce rang à l'instant : un projet ouvert entre-temps ne décale rien (essai `the_recent_projects_of_the_file_menu_name_their_folders_and_none_says_so`). Une seule fonction lit l'identité d'une ligne de la barre (`place_of`).
  - Deux récents du même nom se distinguent par le dossier qui les contient.
  - Le dossier est rendu absolu (`std::path::absolute`, qui ne lit aucun disque) avant d'être gardé, dans les récents comme dans `editor.project.path`.
  - Baisser `editor.recent_projects_most` coupe aussitôt ce que le menu montre et ce que le fichier garde (`Session::recent_projects_shown`) ; ce qui est gardé l'est au prochain projet ouvert.
  - Le fichier des récents s'écrit hors de l'image, sur un fil à lui (`recent-projects-writer`, il s'ajoute aux fils du §5), dès que la liste change ; à la fermeture, ce fil écrit le dernier état et il est attendu.
  - Un dossier qui tient un signe de contrôle (un saut de ligne) n'est pas gardé dans le fichier ; une ligne vide ou mauvaise est sautée sans jeter tout le fichier.
  - Tout fichier des préférences (la disposition, les raccourcis, les récents) s'écrit d'abord dans un fichier voisin, puis il est renommé par-dessus (`write_whole`) : une fermeture coupée ne laisse jamais un demi-fichier.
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
  - Bevy, *change detection* (https://docs.rs/bevy_ecs/latest/bevy_ecs/change_detection/index.html) : des compteurs (*ticks*) disent qu'une donnée a changé, sans la comparer. D'où un compteur de version des données gardées.
  - Qt, `QAbstractSlider`, propriété `tracking` (même page) : « If tracking is disabled, the slider emits the valueChanged() signal only when the user releases the slider ». Un glissement en cours est une saisie, gardée au relâchement.
  - W3C, *CSSOM View*, défilement d'une vue (https://drafts.csswg.org/cssom-view/) : « Let y be max(0, min(y, viewport scrolling area height − viewport height)) ». La fin est signée puis bornée à 0, et la position est bornée à cette fin.
  - winit, `WindowEvent::ScaleFactorChanged` (https://docs.rs/winit/latest/winit/event/enum.WindowEvent.html) : la densité change quand l'écran change de résolution ou d'échelle, ou quand la fenêtre passe sur un autre écran. Ce qui est posé en pixels se refait alors, sans écriture des données gardées.
  - W3C, *CSSOM View*, `scrollBy()` (https://drafts.csswg.org/cssom-view/) : « Add the value of scrollX to the left dictionary member », puis le défilement est borné. Un cran part de la position courante, déjà bornée.
  - MDN, *Element: setPointerCapture()* (https://developer.mozilla.org/en-US/docs/Web/API/Element/setPointerCapture) : « Subsequent events for the pointer will be targeted at the capture element until capture is released (via Element.releasePointerCapture() or the pointerup event is fired) ». Le relâchement revient au contrôle qui a pris l'appui, même hors de la fenêtre.
  - MDN, *Element: click event* (https://developer.mozilla.org/en-US/docs/Web/API/Element/click_event) : un clic part quand le bouton est « both pressed and released while the pointer is located inside the element ». Relâché hors de la fenêtre, un clic est abandonné.
  - Rust, `std::path::absolute` (https://doc.rust-lang.org/std/path/fn.absolute.html) : « Makes the path absolute without accessing the filesystem ». Le dossier d'un projet se garde absolu sans lire le disque dans une commande.
  - Rust, `std::fs::rename` (https://doc.rust-lang.org/std/fs/fn.rename.html) : « Renames a file or directory to a new name, replacing the original file if to already exists ». Un fichier des préférences s'écrit à côté, puis il remplace l'ancien d'un coup.
  - W3C, *ARIA Authoring Practices*, motif de grille (https://www.w3.org/WAI/ARIA/apg/patterns/grid/) : « Escape: restores grid navigation. If content was being edited, it may also undo edits. » Échap défait la saisie ; la valeur montrée est alors celle qui est gardée.

**Ce que l'amendement touche** : §2 (EX-5, EX-32 : leurs lignes au pas 2 se lisent par ce qu'il livre), §9 (le tableau des commandes gagne celles du point 3, sous les noms du point 9 ; « Les gestes encore sans commande » est remplacé par le point 1 ; `editor.shortcut.set` prend le nom du point 4 ; les codes `editor.bad_size`, `editor.unknown_name`, `editor.full` et `editor.not_read`), §13.1 (la ligne de la direction du vol : seuls les deux refus restent, au point 5 codé), §9 « Réglages » (la table reçoit `editor.chart.column_most`, `editor.recent_projects_most`, `editor.collections_most`, `editor.scroll_unknown_most`), §9 (les arguments `opened` d'`editor.project.open` et `in_place` d'`editor.settings.open`), §14.2 (la ligne du pas 2 : `Kept`, `Writ` dans `session.rs` et `command.rs`, déjà possédés ; les fichiers du point 9 ; le pas 4b neuf `editeur-auto-essai-hors-livre` ; au pas 5, les copies des choix dans `Inputs` ; au pas 8, le redémarrage de l'hôte pendant la marche). Le statut et le bloc « Validation » ne changent pas.

### Amendement 17 — la liste des composants suit L2b d'`editeur-reglages.md` (2026-12-12)

**Validé par l'agent qui conduit le 2026-12-12 (DEC-233), après deux tours de la relecture complète, la conformité finale (retouches relues) et le contrôle complet du lot.** Écrit par l'implémenteur de L2b
(branche `lot/composants-reglages`) ; numéro vérifié libre sur toutes les branches et tous les arbres (le 14
est sur `lot/doublons-28-petits`, le 15 sur `lot/composants-calibreur`, le 16 sur `develop`). Aucune promesse n'est retirée (DEC-264).

1. **§3.5, la liste** : `AlertLine` devient **`ActionLine`** (avec `ActionWords`), la seule « ligne qui agit » :
   ses mots dans leur encre, pliés ou coupés, l'état de son bouton et son événement ; l'alerte d'un raccourci
   déjà pris et la note d'une ligne de réglage passent toutes deux par elle (`editeur-reglages.md` amendement 3,
   point 5). **`Tag`** s'ajoute aux pièces dessinées seulement : une étiquette lue, jamais jouée, qui partage
   avec `Chip` l'écriture de son fond, de sa marge et de son style (même amendement, point 4). `SettingLine` se
   pose une fois (`lay`), se place (`at`) et se dessine (`draw`), avec `SettingWords` (point 3).
2. Le tableau de `widgets.rs`, qui fait foi (§3.5), porte déjà ces lignes depuis L2b.
3. **§14.2, les lignes de L2b et de L3** (rang 5), leurs fichiers comme `editeur-reglages.md` §14 les donne depuis
   son amendement 3 : L2b `composants-reglages` possède, en plus de `crates/t3dd_controls/src/widgets/{number.rs,
   slider.rs, setting.rs, marks.rs}` et de leur ligne de `widgets.rs`, hors de sa ligne : `widgets/{property.rs,
   chip.rs, test_kit.rs, tests.rs, composed_tests.rs, chart_tests.rs, web_tests.rs}` de `t3dd_controls`, `config.rs`
   et `app.rs` de `t3dd_editor` ; il est fusionné avant `lot/doublons-28-petits`. L3 `reglages-provenance` garde
   `settings_origin.rs` (neuf), `config.rs`, `labels.rs` : le cadenas existe déjà (`Icon::Padlock`), aucune icône ne
   lui revient.

### Amendement 18 — une aide de ligne dit ce que fait le réglage ; le défaut, les bornes et l’unité viennent de sa déclaration (2026-12-13)

**Validé par la session des doublons le 2026-12-13, pendant l’absence du mainteneur (DEC-090, DEC-233) : relecture complète en trois tours, deux passages de conformité ; à confirmer par le mainteneur à son retour.** Écrit par l’implémenteur de `lot/doublons-32-aides-de-ligne` (parti de `develop` à `15eb8a4f6`), pour la chasse aux doublons (relevé de la relecture du lot 28). Numéro vérifié libre sur `develop`, sur toutes les branches `lot/*` et dans tous les arbres de travail (le plus haut est le 17). Aucune promesse retirée (DEC-264), aucun réglage nouveau, aucune commande, aucun `unsafe`.

**Le défaut.** Les aides des lignes (`labels.rs`, quinze langues) écrivaient à la main le défaut, l’unité ou la plage d’un réglage : une valeur déclarée ailleurs recopiée (règle 4, REG-2 : une déclaration, une fois), et fausse dans une dizaine de cas — `RowRestitutionHelp` (« 10 m/s² par défaut », la ligne déclare 1), `RowPenetrationHelp` (0,02 contre 0,005), `RowCompilerThreadsHelp` (« omettre » : la ligne est un nombre de 1 à 64, défaut 8), `RowRamBudgetHelp` (« minimum 64 Mo » contre 256 Mio), `RowTriangleBudgetHelp` et `RowSimulationRangeHelp` (« laissé vide » / `null` : la ligne est un nombre), `RowTemporalAaHelp` et `RowSimplificationHelp` (des niveaux ou des choix décrits pour un interrupteur), `RowPixelErrorHelp` (0 hors de la plage 0,1 à 8), `RowAutosaveHelp` (trente secondes écrites, aucune déclaration).

**Point 1 — la règle.** Une aide dit ce que fait le réglage, jamais son défaut, ses bornes ni son unité. Elle peut dire ce que fait une valeur particulière (« 0 l’enlève », « à 1, il flotte sur place », une formule, la température d’un blanc) : c’est un comportement, non une valeur recopiée.

**Point 2 — où la ligne prend ce que l’aide ne dit plus, à un seul endroit.**
- **L’unité** : une ligne du moteur l’avait déjà par son schéma (`unit_words`, amendement 3 d’`editeur-reglages.md`). Comment une unité se dit est écrit à un seul endroit, `labels::unit_said` (fonction constante, privée) : un symbole, le même dans toutes les langues, ou un mot traduit de la table ; `words_of_unit` le met dans la langue, et `unit_words` (le texte d’un schéma) l’appelle. Les unités qu’un champ d’exemple tient sont l’énumération `labels::SymbolUnit` (mètre, kilomètre, seconde, degré, mètre par seconde, mètre par seconde carrée, degré par seconde, kilogramme, newton, kelvin, lux, pixel, pour cent) : la seule écriture de leur symbole (`SymbolUnit::symbol`), par laquelle `unit_said` dit aussi ces unités. Une ligne d’exemple déclare son unité avec elle (`sample_data::Kind::Number { unit }`, de type `SampleUnit` : une unité de la liste fermée des schémas, dite par `words_of_unit`, ou les mébioctets d’une réserve, que la liste n’a pas, par le mot `UnitMebibyte`), mise dans la langue une fois, à l’ouverture de la fenêtre. Un champ d’exemple d’un formulaire (le personnage ; le ciel : le soleil, l’atmosphère, le brouillard, les nuages ; le monde ; l’échelle de la résolution ; la taille d’une génération) la déclare par `measured(NumberSpec, SymbolUnit)` dans `sample_data.rs` : le symbole est tenu par le champ, si bien que `panels::form_fields` ne relit rien, ni à chaque image ni à chaque mouvement du pointeur ; `measured` prend un `NumberSpec`, non un `FormKind`, pour qu’aucun appel ne perde l’unité sans le dire, et un `SymbolUnit`, non une `Unit` des schémas : une unité dite par un mot traduit (octets, images…), faute de mots valables dans toutes les langues, n’est pas un `SymbolUnit`, si bien qu’un champ mesuré en elle ne compile pas, où que l’appel soit écrit — aucun arrêt du programme (`panic!`) n’en tient lieu. Le champ de nombre l’écrit après sa valeur (`NumberSpec::unit`, composant existant, DEC-265). Un curseur d’exemple seul reste sans unité (décision de l’amendement 5 d’`editeur-reglages.md`) : son aide garde l’unité en mots (la vitesse de vol, le décalage au sol) ; de même le champ de texte de la sensibilité du regard (« en radians »), dont le nom ne la redit plus (« Sensibilité », non plus « Sensibilité (rad/px) »). Deux aides disent encore une unité parce qu’elle est ce que fait le réglage : la densité des nuages, une part de lumière « par mètre » (une unité que la liste des schémas n’a pas, que le nom « Densité (/m) » écrit seul faute d’un champ qui la tienne), et la dilution du brouillard, une formule (« tous les 1 ÷ cette valeur mètres »). L’unité se dit à un seul endroit, le champ : le nom d’une ligne dont le champ écrit l’unité ne la redit pas, ni son aide.
- **Le défaut** : une ligne du moteur le dit déjà par la bulle de son bouton de fin de ligne (« Revient : Défaut (100) », `would_return`). Une ligne d’exemple dont la valeur n’est pas le défaut a maintenant la même bulle, composée depuis sa déclaration (`sample_data::ROWS`, `config::write_default_words`) : « Remettre la valeur par défaut » / « Revient : Défaut (0,005) », par la phrase traduite à emplacements `TipComesBack` et le mot neuf `TipBackToDefault` (quinze langues). La bulle est composée quand le pointeur arrive sur le bouton, dans la place qu’elle a déjà : aucune chaîne intermédiaire. Une valeur y est dite comme une personne la lit, à un seul endroit pour les deux sortes de lignes : un nombre par `settings_origin::write_readable_number` (sa forme la plus courte, le signe décimal de la région ; `readable`, qui lit un nombre écrit par l’hôte, l’appelle après son analyse), un interrupteur par les mots neufs `ValueOn` / `ValueOff` (quinze langues, `settings_origin::switch_words`), les mêmes que l’éditeur emploie déjà pour un état activé ou désactivé (l’aide des modules, celle du mode expert des HLOD) — « Activé » / « Désactivé », « On » / « Off », « Eingeschaltet » / « Ausgeschaltet », « Activado » / « Desactivado », « Aktif » / « Nonaktif », « Attivato » / « Disattivato », « Ativado » / « Desativado », « مفعّل » / « معطّل »… —, une valeur vide ou absente par le mot neuf `ValueEmpty` (« Vide », quinze langues ; non plus le nom d’un modèle de projet, `TemplateEmpty`), un choix par ses mots, un texte sans les guillemets de l’hôte (« Défaut (fast) », non plus « Défaut ("fast") »), une liste vide par `ValueEmpty`, une liste par ses éléments, séparés par le signe de liste de la région (`labels::list_sign` : « ; » là où la virgule sépare les décimales, si bien que « 0,01; 0,1 » ne se lit jamais comme quatre nombres ; « , » ailleurs — non un réglage, mais une règle d’écriture tirée du signe décimal : celle des régions qui écrivent la virgule décimale, où le point-virgule sépare les éléments, comme le font les tableurs), une liste dans une liste entre crochets (« [1, 2], [3] », non « 1, 2, 3 ») ; une ligne du moteur passe par `settings_origin::said_value`, qui sert aussi la bulle de provenance et la note d’une valeur en attente ; une valeur du moteur montrée en lecture seule — une ligne d’une sorte que la fenêtre ne règle pas, que l’hôte donne toujours telle qu’il l’écrit (JSON) — se dit de même (`config::show_engine`), par `settings_origin::write_said_value`, qui écrit directement à la suite des mots de la ligne, sans chaîne intermédiaire, et que `said_value` emploie aussi : un interrupteur par `switch_words`, un nombre décimal par `write_readable_number`, une valeur vide par `ValueEmpty` (non plus « — »), un choix par son nom, sans guillemets, un objet par ses membres, « nom : valeur » (la phrase traduite à emplacements `NameAndValue`, l’ancienne `OriginCandidate`, qu’emploie aussi la bulle de provenance : « {} : {} », « {}: {} », « {}：{} »), séparés par le signe de liste de la région, un objet ou une liste à l’intérieur entre accolades ou crochets (« far : 0,5; near : {a : 1}; steps : [1; 2] », non plus le JSON de l’hôte), un objet vide par `ValueEmpty` (`write_said_members`, `write_said_inside`, sans chaîne intermédiaire). `write_said_value` lit la valeur de l’hôte une fois et la dit à un seul endroit (`write_said`) : un nombre comme `readable` l’écrit, qui garde tous les chiffres d’un entier, toute autre valeur par ses mots ; un entier dans une liste est lu par la bibliothèque JSON, exact jusqu’à `u64`, qu’aucun réglage ne dépasse. La bulle d’une ligne d’exemple n’efface le titre partagé qu’une fois son défaut écrit : une ligne sans défaut à dire laisse la bulle montrée telle qu’elle était. Une couleur s’écrit `#rrggbb` par la seule `panels::write_colour`, qu’emploient la bulle, les mots d’une commande (`config::value_words`) et ceux d’un champ de formulaire (`panels::form_words`). **Message visible qui change** : une ligne du moteur ou d’exemple disait « Revient : Défaut (false) », « Défaut () » ; elle dit « Revient : Défaut (Désactivé) », « Défaut (Vide) » ; la provenance et la note d’attente disent de même un interrupteur en mots. Remise à son défaut — par son bouton, une commande, Annuler —, une ligne d’exemple retire sa bulle aussitôt, comme une ligne du moteur, sans attendre le mouvement suivant du pointeur (`compose_open_tip`). Une ligne d’exemple qui écrit un réglage de l’éditeur (`MIRRORED`) n’en a pas : sa valeur est celle du réglage. Un formulaire d’exemple non encore appliqué (le personnage, le HLOD, le ciel) montre sa valeur grisée, qui est son défaut.
- **Les bornes** : le champ les tient (il refuse au-delà) ; aucune aide ne les écrit.

**Point 3 — les aides et les noms corrigés**, dans les quinze langues. **Le nom d’une ligne dont le champ écrit l’unité** (par `measured`, par un intervalle, ou par `Kind::Number { unit }`) ne la redit plus entre parenthèses : les vingt-huit lignes du personnage (« Marche », non plus « Marche (m/s) »), `RowPenetration` (« (m) ») et `RowRamBudget` (« (MB) » dans douze langues, faux : le champ écrit « MiB ») ; de même les lignes d’exemple dont l’unité n’était dite que par leur nom, que leur champ écrit maintenant : `SkySunHeight` et `SkySunHeading` (« (°) », que l’aide `SkySunPlaceHelp` redisait), `SkySunLeast`, `SkyDiskSize`, `SkyHazeStart`, `SkyAltitude`, `SkyThickness`, `SkyPatternSize`, `SkyBaseHeight`, `SkyFogStart`, `SkySunIntensity`, `SkyTemperature`, `FieldGravity`, `FieldFallLimit`, `QualityScale`, `GenWidth`, `GenHeight` ; en indonésien, « Terbang » (vole) devient « Bisa terbang », comme « Bisa berenang », pour ne pas se confondre avec la vitesse de vol, « Terbang » elle aussi une fois son unité retirée. Les unités entre parenthèses d’un nom dont le champ ne peut pas écrire l’unité restent (« Densité (/m) », « Vitesse (m/pas) » du panneau des propriétés). **Les aides** : défaut, unité ou bornes retirés de `RowPhysicsStepHelp`, `RowRestitutionHelp`, `RowPenetrationHelp`, `RowPixelErrorHelp`, `RowGeometryPoolHelp`, `RowTexturePoolHelp`, `RowRamBudgetHelp`, `RowCompilerThreadsHelp`, `RowTriangleBudgetHelp`, `RowSimulationRangeHelp`, `Sound*VolumeHelp`, `Sound*CountHelp`, quarante-six `Setup*Help` (dont `SetupControlsHelp`, qui dit « sans carte » au lieu de « par défaut »), `Hlod{Grouped,Near,Medium,Far}Help`, `SkySunLeastHelp`, `SkyFalloffHelp` ; le sens faux corrigé (`RowTemporalAaHelp` et `RowSimplificationHelp` décrivent un interrupteur ; `RowCompilerThreadsHelp`, `RowTriangleBudgetHelp`, `RowSimulationRangeHelp` ne parlent plus d’un champ vide ; `RowAutosaveHelp` dit « à intervalles réguliers ») ; une aide qui décrit l’état d’un interrupteur le dit par les mots de `ValueOn` / `ValueOff` (« Activé, … » / « Désactivé, … », non plus « Allumé » / « Éteint » ; en italien, portugais, indonésien, russe et arabe de même) : `RowTemporalAaHelp`, `RowSimplificationHelp`, `SkyNaturalTintHelp`, `SkyCastsShadowsHelp`, `SkySolidBelowHelp`, `SeqCarryOverHelp` ; les valeurs d’un niveau de rendu recopiées retirées (`QualityViewDistanceHelp`, `QualityFoliageHelp`, `QualityScaleHelp`) ; `PlaceSphereHelp` ne recopie plus son découpage ; `RowBoostHelp` sans exemple chiffré ; `SkyStormHelp` ne donne plus ses bornes (« (0) », « (1) ») ; sa première phrase ne laisse plus douter de ce qui monte : « The higher it is set, … » / « Plus il est haut, … », dans les quinze langues ; un nombre que l’anglais écrit en lettres (« zero ») s’écrit dans chaque langue dans sa forme naturelle, en chiffres là où elle l’est (coréen « 0보다 », « 0으로 ») ; un nombre en lettres qui ne dit pas ce que fait une valeur est reformulé, dans les quinze langues : `PlaceCubeHelp` (« A box of equal square faces », non plus « Six equal faces »), `RowFlySpeedHelp` (« takes ages », non plus « ten seconds »), `RowSurfaceOffsetHelp` (« faces that share a plane », non plus « two faces »), `PlaceShapeCapsuleHelp` (« a half-sphere at each end »), `PlaceConstraintHelp` (« Holds a body to another, or to the world ») ; en italien, l’état d’un interrupteur se dit « Attivato » / « Disattivato », comme `ValueOn` / `ValueOff` (`SkyNaturalTintHelp`, `HlodForeverHelp`, `SkySolidBelowHelp` : « Se attivato, … » ; `HlodExpertHelp`, `SeqCarryOverHelp`) ; « power of two », « 2の累乗 » et « 2의 거듭제곱 », la puissance de deux telle que ces langues l’écrivent, sont des termes du métier. `SetupEyeHeightHelp` ne nomme plus d’objet par un nom venu d’ailleurs : « le point où le joueur apparaît », « une caméra placée dessous », comme le dit `PlaceStartHelp`. Les aides qui redisaient l’unité en mots ne la disent plus : `HlodObjectHelp` (« en mètres » : l’intervalle écrit « m »), `SkySunPlaceHelp` (« en degrés »), `SkyNaturalTintHelp` (« d’après sa température », non plus « une température en kelvins » : le champ de la température écrit « K »). `RowTemporalAaHelp` dit la même chose dans les quinze langues : l’anglais perd le préfixe « Temporal antialiasing (TAA): », qu’il était seul à porter, et le français dit « d’un sous-pixel », comme les autres. `SetupStartSequenceHelp` et `SeqCarryOverHelp` ne nomment plus de chose par un nom venu d’ailleurs : « la séquence » (non plus « Level Sequence » ni « séquence de niveau »), « les lecteurs de séquence » en minuscules, le mot de notre palette (`PlaceSequencePlayer`), et la phrase des « remplacements de liaisons » est retirée — ce que la séquence animait dans la scène où elle a commencé les comprend. En japonais et en chinois, un compte ou un multiple s’écrit dans sa forme naturelle, en chiffres : « 1つ » (`ToolGroupHelp`, qui dit aussi « まとめます » au lieu d’un « ファイルします » calqué), « 1フレーム » (`QualityDynamicHelp`), « 1メートルあたり » (`SkyCloudDensityHelp`), « 2倍 » (`SeqPlayRateHelp`), « 2的幂 » (`SkyCaptureSizeHelp`). `ToolGroupHelp` ne calque plus l’anglais « files » : « Mengelompokkan seleksi ke dalam satu grup » en indonésien, « Seçimi tek bir grupta toplar » en turc ; sans point final, comme dans les autres langues. `RowPixelError` ne dit plus son unité en mots, que son champ écrit (« px ») : « Erreur à l’écran (LOD) », « Screen Error (LOD) », comme son aide parle d’un seuil d’erreur à l’écran, dans les quinze langues. Les autres noms qu’une recherche large trouve dans la table (« Actor » / « Acteur », « Content Browser » / « Navigateur de contenu », « Game Mode », « Landscape », « Post Processing » ; clés `MenuFindInFiles`, `QualityImageEffects`, `ModuleTerrain`, `PanelGameSetup`, `ModeTerrain`, `FileToolShow` de `labels.rs`) sont hors de ce lot, qui n’y touche pas : leur sort revient au mainteneur.

**Point 4 — l’essai qui garde la règle.** `labels::tests::an_explanation_writes_no_default_no_bound_and_no_unit_by_hand` lit toutes les aides de la table (les mots dont le nom finit par `Help`, lus dans la source, sans liste à tenir) : l’anglais n’a aucun nombre, en chiffres ou en lettres, sauf une liste fermée, `VALUE_MEANINGS` (vingt-cinq aides dont les nombres disent ce que fait une valeur, dont `RowSurfaceOffsetHelp`, « Zero rests it on contact », et `SkyStormHelp`, « Once above zero, the Storm and lightning section appears », chacune inscrite avec sa raison) ; aucune langue ne parle de défaut, dans ses propres mots (`DEFAULT_WORDS`, une liste par langue tenue dans l’essai : le radical du mot, qui en lit toutes les formes — « default », « predeterminad », « predefinit », « predefinid », « 既定 », « 默认 », « varsayılan », « mặc định »… —, et seulement les tournures qui disent un défaut là où le mot seul a aussi un autre sens — « par défaut » et « défaut : », car « défaut » seul est aussi « faille » ; « nilai bawaan », car « bawaan » seul est aussi « intégré » ; « por padrão », car « padrão » seul est aussi « motif » ; « القيمة الافتراضية », « افتراضيًا », « بشكل افتراضي », car l’adjectif arabe « افتراضي » seul est aussi « virtuel », comme dans la texture virtuelle de `RowTexturePoolHelp`) ; aucune langue n’écrit un nombre que l’anglais n’écrit pas, chaque nombre lu entier — une suite de chiffres, ses groupes séparés par une espace fine ou insécable (« 10 000 »), son signe moins (« - », « − » ou « – », jamais un tiret entre deux chiffres), ses décimales après un point ou une virgule —, un nombre que l’anglais écrit en lettres admis en chiffres dans une traduction (une table tenue dans l’essai, `NUMBER_WORDS`, de « zero » à « twelve », sans « one », que l’anglais écrit bien plus souvent pour « un » ou « celui » que pour un nombre), si bien que « 0,02 » ne passe plus pour les chiffres « 2 » et « 0 » d’ailleurs (la forme qu’avaient prise les défauts d’une seule langue, amendement 14) ; une entrée de la liste qui n’a plus de nombre la fait tomber. Les termes du métier écrits avec un nombre (« 3D », « 3B », « power of two ») sont mis à part ; un compte ou un multiple qu’une langue écrit en chiffres là où l’anglais le dit en mots est admis par une liste fermée, `COUNT_FORMS`, chaque forme avec les mots anglais qu’elle rend et seulement là où l’anglais les dit (« 1つ » pour « one », « 1フレーム » pour « a frame », « 1メートルあたり » pour « per metre », « 2倍 » pour « twice », « 2の累乗 », « 2의 거듭제곱 », « 2的幂 » pour « power of two »). Aucune langue ne nomme une unité dans ses mots (`UNIT_WORDS`, une liste par langue tenue dans l’essai : mètres, degrés, kilogrammes, newtons, Mio, radians, kelvins, kilomètres, octets… ; « en secondes » et « en pixels » seulement dans leur tournure, car une vitesse « par seconde » est ce que fait un réglage et un pixel la chose dont l’image est faite ; un mot lu entier, aucune lettre juste avant ni juste après, sauf en japonais et en chinois, qui ne séparent pas les mots), sauf une liste fermée, `UNITS_IN_WORDS`, chaque aide inscrite avec sa raison : les curseurs d’exemple (`RowFlySpeedHelp`, `RowSurfaceOffsetHelp`) et le champ de texte de la sensibilité du regard (`SetupLookSpeedHelp`), qui n’écrivent pas d’unité ; `SkyCloudDensityHelp` (une part de lumière par mètre est ce qu’est le réglage) ; `SkyFalloffHelp` (une formule) ; une entrée qui ne nomme plus d’unité la fait tomber. `panels::tests::a_field_that_writes_its_unit_has_none_in_its_name` refuse, dans toutes les langues, le nom d’un champ qui écrit son unité (un champ de formulaire mesuré, un intervalle, une ligne d’exemple d’une unité) qui finit entre parenthèses, sauf les mots qui disent de quoi parle la ligne (« (LOD) »). `config::tests::a_line_of_example_takes_its_unit_and_its_default_from_its_declaration` tient le champ qui écrit l’unité, la bulle qui dit le défaut déclaré, son retrait dès la valeur remise (`tip()` vaut `None` après le clic, le pointeur toujours sur le bouton), et les mots d’un interrupteur et d’un texte vide ; `config::tests::a_value_of_the_engine_read_only_is_said_in_words` tient la valeur du moteur montrée en lecture seule, telle que l’hôte l’écrit en JSON (un interrupteur par son mot, un décimal par le signe de la région, une liste par son séparateur, un choix par son nom, une valeur vide, une liste vide) ; `labels::tests::a_number_of_an_explanation_is_read_whole` tient la lecture d’un nombre par l’essai des aides ; `sample_data::tests::a_field_of_an_example_holds_the_symbol_of_its_unit` tient le symbole résolu dans le champ, du personnage, du soleil et du monde ; `settings_origin::tests::a_number_of_a_note_reads_as_the_window_writes_it` tient `said_value` (texte sans guillemets, valeur absente, liste, liste vide, liste de listes, objet, objet dans un objet ou dans une liste, objet vide, grand entier), `write_said_value` et `write_readable_number`. L’essai qui veut une ligne par réglage du moteur (amendement 9) ne change pas.

**Comment fait l’outil étudié (DEC-277)** : la bulle d’une propriété vient de sa description ; le défaut se lit par la flèche « revenir au défaut », dont le libellé est composé depuis l’objet par défaut (nom : valeur) ; l’unité est une métadonnée que le champ numérique affiche. Aucune valeur n’est recopiée dans un texte : on fait de même, et mieux sur un point — un essai tient la règle dans toutes les langues.

**L’état de l’art (DEC-313)**, vérifié le 2026-12-13 : un message traduit porte ses valeurs par des emplacements, jamais par des morceaux recollés ni des valeurs écrites (ICU MessageFormat, <https://unicode-org.github.io/icu/userguide/format_parse/messages/> ; Fluent, variables et « placeables », <https://projectfluent.org/fluent/guide/variables.html>) ; un schéma tient la description et le défaut dans deux annotations distinctes (JSON Schema, `description` et `default`, <https://json-schema.org/understanding-json-schema/reference/annotations>) ; une bulle peut donner la valeur par défaut, à part du texte qui explique, entre parenthèses (Microsoft, « Tooltips and infotips » : « make tooltips more helpful by providing keyboard shortcuts and default values. Put this additional information in parentheses », <https://learn.microsoft.com/en-us/windows/win32/uxguide/ctrl-tooltips-and-infotips>, relu le 2026-12-13) — c’est la bulle du bouton de fin de ligne, « Revient : Défaut (0,005) » ; l’éditeur de réglages de VS Code met de même la remise au défaut sur une commande au bord du réglage, qui n’apparaît que pour un réglage modifié (<https://code.visualstudio.com/docs/configure/settings>, « Reset settings », « Modified settings », relu le 2026-12-13) : un bouton qui ne remet rien n’a rien à dire, d’où le retrait de la bulle dès la valeur remise. La valeur y est dite comme la fenêtre l’écrit (un interrupteur en mots, jamais `false`), non comme une commande la porte.

**Lots et fichiers** : `crates/t3dd_editor/src/{labels.rs, sample_data.rs, config.rs, panels.rs, settings_origin.rs}`.

### Amendement 19 — ce que le pas 1b a fixé : les arguments prêtés, l'enveloppe rendue, les fichiers du chemin d'un appel (2026-12-13)

**Validé par l'agent qui conduit le 2026-12-13 (DEC-233), après trois tours de la relecture complète et deux lectures de conformité.** Écrit par l'implémenteur du pas 1b (branche
`lot/editeur-geste-sans-allocation`, partie de `develop` à `b10dba68e`) ; numéro vérifié libre sur toutes les
branches du dépôt, de nouveau à la conformité du 2026-12-13 : le 18 est sur `lot/doublons-32-aides-de-ligne`,
le 20 sur `develop` (et `lot/core-reglages-projet-lies`), aucune branche ne tient le 19 ; à la reprise de
`develop`, le 19 se range avant le 20.
Amendement de précision : il dit comment le pas 1b tient ce que sa ligne (§14.2), le §6 et la ligne C-2 du §12
promettent, là où le design ne le disait pas. **Aucune promesse n'est retirée** (DEC-264) ; aucun réglage neuf,
aucune dépendance neuve, aucun `unsafe`. Il raccorde ce que `commandes.md` amendement 85, point 13, a livré sans
appelant : `CallRequest::lent`, `CallSource::give_back`, `CallSource::reserve_envelopes` et la réserve
`command.local.envelope_reserve` (défaut 8).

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
3. **La fenêtre Réglages** (L1 d'`editeur-reglages.md` fusionné) : la valeur d'une ligne n'est plus écrite en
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
   `pub(crate)`) devient public et se lit `t3dd_settings::file::json_string` ; son jumeau est `reglages.md`
   amendement 53 (brouillon), qui l'écrit au §4.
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
   réveil, en une page à elle (`EventsRead`, `editeur-reglages.md` amendement 6, point 10) ; elle n'est pas
   sur le chemin d'un envoi, que promet `editeur-reglages.md` §6, et l'essai la laisse hors du compte. Un geste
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
8. **Ce que l'amendement touche**, sans retirer de promesse :
   - `editeur-reglages.md` §6, « les arguments s'écrivent dans un tampon gardé par la ligne » : un seul jeu
     d'arguments gardé pour toute la fenêtre (`KeptSteps`), réécrit à chaque envoi ; une ligne n'a qu'un appel
     en vol, et les envois se font l'un après l'autre sur le fil de la fenêtre.
   - Ce design, §6, « de même pour un curseur de la fenêtre Réglages » : l'essai couvre l'envoi direct d'une
     valeur à la séance (`EngineSettings::set`), le chemin de tout envoi de la fenêtre ; le curseur lui-même
     n'envoie qu'au lâcher et à Appliquer.
   - Le statut et le bloc « Validation » ne changent pas.

### Amendement 20 — la page « Développement » dans la file, les fils du transport, ce que l'éditeur lie pour elle (2026-12-13)

**Validé par l'agent qui conduit le 2026-12-13 (DEC-233), après deux lectures de conformité et la relecture par le conducteur des dernières retouches.** Écrit par l'architecte sur la branche `design/demandes-q-r`, partie de
`develop` à `d07c9c6c3`, repris le même jour après sa lecture de conformité (M3, F1, F2, F4) ; c'est la **demande R** d'`editeur-reglages.md` (amendement 6, validé : §13.5, points
2, 4, 11 et 16), avec ce que lui renvoient les notes brouillon de cet amendement 6 et les amendements validés
qui disent ce que L3c déclare : `core.md` 73 (les six ensembles `project.*` dans `t3dd_project_settings`) et 74
(la crate `t3dd_process_transport`, son troisième fil, `editor.dev_tools.event_line_bytes`), `commandes.md` 87
(l'option `federation`). Numéro vérifié libre le 2026-12-13 sur `develop`, `main`, toutes les branches locales
et distantes et les fichiers de tous les arbres de `.claude/worktrees/` : le 17 est le dernier sur `develop`, le
18 est sur `lot/doublons-32-aides-de-ligne`, le 19 sur `lot/editeur-geste-sans-allocation` ; cet amendement les
suit à leur fusion. **Aucune promesse n'est retirée** (DEC-264) ; aucune commande neuve de l'éditeur ; aucun
réglage neuf au-delà des six `editor.dev_tools.*` déjà écrits dans la table §9 d'`editeur-reglages.md` ;
**aucune dépendance externe neuve par ce design** (`process-wrap` 11.1.0 et `windows` 0.101 viennent par
`t3dd_process_transport`, `core.md` amendement 74, accord du mainteneur donné le 2026-12-13) ; aucun `unsafe` ;
une demande à `commandes.md` (point 9). **Sections touchées** : §3.14 ; §5 ; §10 ; §13.5 ; §14.2 (le pas 8, la
file, les fichiers).

**Ce que la personne verra.** Rien de neuf par ce seul amendement : il dit **quand** la page « Développement »
arrive (juste après la note déclarée des réglages, avant les titres lisibles), **quels fils** l'éditeur porte
dès qu'il appelle un outil, et **ce qu'il lie** pour cela. Une fois L3c fusionné, la fenêtre Réglages de
l'éditeur construit pour développer le moteur a sa dernière page, « Développement », et la fenêtre de tout
éditeur montre les réglages des programmes du projet (Cargo, le compilateur, git), qui attendaient jusque-là
(§3.14).

| # | Ce qui est fixé | Pourquoi |
|:--:|-----------------|----------|
| 1 | **La file du §14.2, rang 5** : l'ordre devient « pas 2 ; L1 `reglages-hote` ; pas 3 ; pas 3b ; L2 `reglages-cible` ; L2b `composants-reglages` ; L3 `reglages-provenance` ; **L3b `reglages-note-declaree`** ; **L3c `reglages-page-developpement`** ; L4b `reglages-titres` ; pas 4 ; … » (le reste inchangé). **L3b** y entre comme `editeur-reglages.md` amendement 5 (validé) l'a écrit dans sa table, que la file ne portait pas encore. **L3c juste après L3b** (la demande R : « juste après L3b une fois l'amendement 5 versé ») ; la règle de la file tient : si L3b attend encore sa dépendance (la demande I codée dans `t3dd_settings`), L3c, prêt, passe devant lui, sans couper un lot en cours (DEC-266). **Avant L4b**, parce que L4b donne un titre et une catégorie à chaque réglage déclaré dans `develop` (`every_declared_setting_has_a_title`) : les six `editor.dev_tools.*` et les six ensembles `project.*` que L3c fait entrer dans l'hôte de l'éditeur (point 5) y sont alors, et L4b les couvre ; et avant L4, qui refait `PAGES` (la page « Développement » y est la dernière déclaration, `editeur-reglages.md` amendement 6, point 10). | Demande R (1) ; DEC-266 ; DEC-315. |
| 2 | **Deux lignes de plus dans la table de la file** (rang 5), entre L3 et L4b. **L3b `reglages-note-declaree`** — design `editeur-reglages.md` ; tient `settings_origin.rs`, `config.rs` ; part quand L3 est fusionné et la demande I codée dans `t3dd_settings`. **L3c `reglages-page-developpement`** — design `editeur-reglages.md` (amendement 6) et ce design (cet amendement) ; tient `dev_tools.rs` et `settings_development.rs` (neufs, sous la feature `dev-tools`), `config.rs`, `engine_settings.rs`, `engine_host.rs`, `settings_origin.rs`, `app.rs`, `settings.rs`, `labels.rs`, `guard.rs`, le `Cargo.toml` de la crate, `Cargo.lock`, `docs/help/en/editor/editor.md` ; part quand sont fusionnés L3 (et L3b, sauf s'il attend, point 1), `reglages-reponses-publiques`, `commandes-outillage-appel`, `outils-reglages-dev` (`workspace.md` amendement 45, avec ses propres dépendances), `commandes-federation`, `core-reglages-projet-lies`, `core-transport-par-processus`, et la demande du point 9 versée ; l'accord du mainteneur pour `process-wrap` 11.1.0 et `windows` 0.101, que sa ligne d'`editeur-reglages.md` §14 demande, **est donné** (le 2026-12-13, `docs/plan/ETAT.md`). **Fusionnés d'abord, branches ouvertes le 2026-12-13 qui tiennent un de ses fichiers**, vérifiées une à une : `lot/editeur-geste-sans-allocation` (le pas 1b : `app.rs`, `engine_host.rs`, `engine_settings.rs`, et aussi `command.rs`, `session.rs`) ; `lot/doublons-31-aides-essai-2` (autre session : `app.rs`, `engine_host.rs`, `engine_settings.rs`, et d'autres fichiers de l'éditeur que L3c ne tient pas) ; `lot/doublons-32-aides-de-ligne` (autre session : `config.rs`, `labels.rs`, `settings_origin.rs`, et `panels.rs`, `sample_data.rs`) ; `Cargo.lock` ne bloque aucun lot : il se recompose à la seconde fusion (décision de l'agent qui conduit du 2026-12-13) ; au départ du lot, l'agent qui conduit revérifie qu'aucune autre branche ne tient un de ses fichiers. | Demande R (1) ; DEC-062. |
| 3 | **« Les fichiers » du §14.2** : la liste des fichiers qui passent d'un lot au suivant dans l'ordre de la file gagne `engine_host.rs`, `settings_origin.rs`, `settings.rs`, `app.rs`, `guard.rs` et le `Cargo.toml` de la crate, que L1, L3, L3b et L3c tiennent tour à tour. | DEC-062. |
| 4 | **§5, les fils de l'éditeur** : une puce de plus, après « Le fil de l'hôte du moteur ». **Les trois fils du transport d'un fournisseur de commandes externe** (`provider-transport`, `provider-wait`, `provider-read`, de la crate `t3dd_process_transport`, `core.md` amendement 74, point 10) : dans tout éditeur qui fédère un outil — la construction `dev-tools` pour le fournisseur `dev` (L3c), **et tout éditeur, livré compris**, dès le lot de la fenêtre des modules pour le fournisseur `t3dd` (`commandes.md` §3.2.2) —, un jeu de trois fils par fournisseur déclaré. **Ils ne naissent qu'au premier appel d'une commande du fournisseur**, d'où qu'il vienne (la page, le terminal, un agent), jamais au démarrage de l'éditeur ni à l'ouverture de la fenêtre Réglages, et vivent jusqu'à `command.provider.disable` ou l'arrêt de l'hôte ; au repos, ils dorment sur une attente du système, sans réveil (D16). Sous Windows, un fil de lecture peut être **laissé** finir seul quand un programme hors de la tâche retient la sortie d'erreur d'un appel : au plus un fil laissé par transport, et **jamais deux fils de lecture vivants à la fois** ; tant qu'il vit, le transport ne lance plus d'appel (chacun répond `Failed`, sa raison dite), et à sa fin il redevient le fil de lecture (`core.md` amendement 74, point 8) : un transport tient donc toujours trois fils au plus. **Le paragraphe « Ces fils sont des fils dédiés, listés ici »** gagne la phrase : « les trois fils du transport restent des fils dédiés, jamais des tâches de l'ordonnanceur : ils attendent un processus enfant, des minutes pour un `cargo` qui construit, et ne doivent tenir aucune place de service (`commandes.md` §3.7.1, amendement 87 point B13) ». | Demande R (2), et la note brouillon de l'amendement 6 (`provider-read`, `core.md` amendement 74, point 10). |
| 5 | **Le critère du pas 8** devient : « plus aucun fil créé par l'éditeur hors du journal, du fil de l'hôte du moteur (`editeur-reglages.md` §3.2, jusqu'à la demande H à `core.md` tenue ; §5) **et des trois fils du transport de chaque fournisseur fédéré** (`provider-transport`, `provider-wait`, `provider-read`, `t3dd_process_transport`, §5) ». Le reste du pas 8 ne change pas. | Demande R (2). |
| 6 | **La fédération dans l'éditeur, une seule voie** : par `commandes-federation` (l'option `federation` de `t3dd_command`, prise par l'option `federation` de la façade, `t3dd_engine`, `commandes.md` amendement 87, point B10, qui y ajoute l'ensemble de réglages `command.provider.*` et les trois commandes `command.provider.*`) et par **un seul transport**, `t3dd_process_transport` (son option `provider`, allumée par défaut). L'éditeur n'écrit **aucun** transport, aucune attente de processus, aucune lecture d'enveloppe : il déclare un fournisseur par `t3dd_process_transport::provider_declaration(nom, domaines, lancement, réveil)` et le donne à `Registry::declare_provider`, sur le fil de l'hôte, une fois que l'hôte sert (`serve_the_editor`, `engine_host.rs`). La fédération de l'outil `t3dd` par la fenêtre des modules passe par la même crate et la même déclaration, jamais un second transport. L'éditeur prend l'option `federation` de la façade et la crate du transport **sans condition** (livré compris), dès le premier des deux lots qui fédère : L3c, ou le lot de la fenêtre des modules s'il passe avant (`editeur-reglages.md` amendement 6, point 2). | Demande R (3) ; DEC-072. |
| 7 | **Le fournisseur `dev`, dans la seule construction `dev-tools`** (`dev_tools.rs`, sous `cfg(feature = "dev-tools")`) : son nom et son unique domaine sont **`t3dd_command::grammar::DEV_DOMAIN`**, jamais un mot écrit dans l'éditeur (la garde de L4 : aucun nom de domaine dans les sources de la fenêtre). **Sa description du lancement** (`LaunchSource`, deux lectures à deux rythmes, `core.md` amendement 74, point 4), faite de valeurs que l'éditeur tient déjà, sans entrée ni sortie sur le fil qui la lit : `describe` — le programme, `project.cargo.program` ; les mots qui précèdent l'entrée, `[t3dd_command::grammar::TOOL_ALIAS]` ; le dossier, `editor.dev_tools.repository` (`auto` : la règle du dépôt, appliquée ici, sur le fil du transport, `editeur-reglages.md` amendement 6, point 5) ; la capacité, `editor.dev_tools.queue_capacity` ; la plus longue ligne d'événement, `editor.dev_tools.event_line_bytes` ; `call_settings` — `editor.dev_tools.call_wait_ms` (et ce nom, que `command.provider_timed_out` dit), `error_tail_bytes`, `stopped_look_ms`. **Ces valeurs** viennent des suiveurs de l'hôte (`ServedBy::follow`) sur l'ensemble des six `editor.dev_tools.*` et sur `project.cargo_settings`, posées dans une valeur partagée que le lancement lit sans verrou (`arc-swap`, déjà une dépendance de la crate) : une valeur changée vaut au rythme que dit `core.md` amendement 74, point 10. **Le réveil** : un `ServiceWaker` de l'éditeur qui tient le registre de l'hôte par une référence faible (le registre tient la déclaration : aucun cycle) et réveille son service par `Registry::wake_service` (la demande du point 9) ; une réponse du transport est donc servie par la passe de l'hôte (`service_providers`, que la façade appelle déjà, B6), sans attendre un geste de la fenêtre. | `editeur-reglages.md` amendement 6, points 3, 4, 5 et 11 ; `core.md` amendement 74, points 4 et 10. |
| 8 | **Ce que L3c déclare et lie, en plus de sa ligne d'`editeur-reglages.md` §14** (les notes brouillon de l'amendement 6, et les amendements validés qui les tiennent). (a) **Six réglages `editor.dev_tools.*`**, dans `settings.rs` sous la feature `dev-tools` : les cinq de l'amendement 6 (point 11) — dont **`editor.dev_tools.repository`**, borné à la déclaration par `length(1..=PATH_BYTES_MOST)` (la constante publique de la façade, `t3dd_engine`, `settings/command.rs`, la cellule d'un chemin de `t3dd_command`, `PATH_SETTING_MAX_BYTES`, la borne de `persist.backup_dir`), le mot `auto` ou un chemin absolu sans caractère de contrôle vérifiés par le contrôle de son ensemble, à l'écriture — et **`editor.dev_tools.event_line_bytes`** (`core.md` amendement 74, point 14 : 4 096 octets, bornes 256 à 65 536), avec leurs défauts, sources et prises d'effet de la table §9 d'`editeur-reglages.md` ; **leurs bornes sont lues des constantes publiques de `t3dd_process_transport`** (`CALL_WAIT_MS_LEAST..=CALL_WAIT_MS_MOST`, `QUEUE_CAPACITY_*`, `ERROR_TAIL_BYTES_*`, `EVENT_LINE_BYTES_*`, `STOPPED_LOOK_MS_*`), jamais récrites (DEC-072) ; chacun avec un titre et une catégorie à sa déclaration. (b) **Les six ensembles `project.*`** : l'éditeur lie `t3dd_project_settings` (`core.md` amendement 73), **sans condition** (ces réglages sont ceux des programmes du projet, lus par l'outil `t3dd` que tout éditeur fédère) ; `passed_sets()` (`engine_host.rs`) y ajoute `t3dd_project_settings::SETTING_SETS` ; les six lignes `project.*` de `LEFT_OUT` et leur raison, `PROJECT_LEFT_OUT` (`engine_settings.rs`), sont retirées, `cx.settings` restant seule ; la garde `every_set_a_crate_of_the_engine_declares_is_inscribed_or_left_out` reste vraie (les noms des ensembles ne changent pas). Leurs sources dans l'hôte de l'éditeur sont celles que `core.md` amendement 73, point 5, dit. (c) **Le `Cargo.toml` de la crate** : la feature `dev-tools = []` ; `t3dd_engine` avec son option `federation` ; `t3dd_process_transport` (options par défaut) ; `t3dd_project_settings`. **Ces lignes vont dans la table des dépendances où la crate tient aujourd'hui `t3dd_engine`** ; constat au code de `d07c9c6c3`, hors de ce lot : toutes les dépendances écrites après l'en-tête `[target.'cfg(target_os = "macos")'.dependencies]` de ce fichier (`t3dd_engine`, `t3dd_command`, `t3dd_settings`, `t3dd_controls`…) ne valent que pour macOS ; c'est l'état d'aujourd'hui d'un éditeur qui ne se construit que sous macOS, que le pas 8 (`t3dd_platform`) lèvera ; L3c ne le change pas (décision 2 de l'agent qui conduit). | Notes brouillon de l'amendement 6, points 4, 11 et 16 ; `core.md` amendements 73 (point 5) et 74 (point 14) ; `commandes.md` amendement 87 (B1, B10). |
| 9 | **Demande à `commandes.md`** (lot `commandes-federation`, qui tient `registry.rs`) : **`Registry::wake_service` devient publique** (`pub fn wake_service(&self) -> bool`, aujourd'hui `pub(crate)`, sans changement de corps : sans réveil posé, rien ; sinon la marque du travail global levée puis le réveil appelé ; sans verrou ni allocation). **Pourquoi** : l'amendement 87, point B2, veut que le programme donne à un fournisseur « le même réveil que celui qu'il pose par `set_service_waker` » ; or dans l'éditeur, ce n'est pas le programme mais la façade qui pose ce réveil (`t3dd_engine`, `boot/mod.rs` et `run/start.rs`), et l'éditeur ne peut ni le lire ni réveiller son hôte. L'outil `t3dd`, qui pose le sien, n'en a pas besoin, mais peut le prendre aussi. **Essai demandé**, dans les essais de la fédération : `a_provider_woken_through_the_registry_is_served_by_the_next_pass` (une réponse du transport, le réveil passé par `wake_service` : la passe de service suivante reprend le travail ; faute : un réveil qui n'atteint pas la passe). | `commandes.md` amendement 87, B2 et B6 ; une lacune pour un hôte porté par la façade. |
| 10 | **§3.14**, le paragraphe « L'éditeur ne lie pas `t3dd_project` » se lit, dès L3c : « L'éditeur ne lie pas `t3dd_project`, un outil qu'aucun hôte ne lie (`core.md` §3.2). Il lie `t3dd_project_settings` (`core.md` amendement 73, `kind = "tool"`, refusé dans le graphe d'un jeu), qui ne tient que les six ensembles `project.*` ; ses lignes entrent dans la fenêtre Réglages à L3c. **E2 ne lie pas `t3dd_project`.** » Et l'éditeur lie `t3dd_process_transport` (`kind = "tool"`, de même), jamais un jeu. | `core.md` amendement 73. |
| 11 | **§10, la stack** : trois crates du dépôt de plus (`t3dd_project_settings`, `t3dd_process_transport`, et l'option `federation` de `t3dd_engine`) ; **par `t3dd_process_transport`**, sous Unix `rustix` (clé de l'espace de travail, options `process` et `event`), sous Windows `process-wrap` 11.1.0 (options `std`, `job-object`, `kill-on-drop`), qui tire `windows` 0.101 et ses crates (`windows-core`, `windows-link`, `windows-result`, `windows-strings`) et deux macros procédurales (`windows-implement`, `windows-interface`), toutes MIT OR Apache-2.0, contrôlées par `cargo deny` (`core.md` amendement 74, point 15). **L'éditeur livré pour Windows paie** `windows` 0.101 et ses deux macros, à la construction et dans sa taille (`editeur-reglages.md` amendement 6, point 14) ; aucun jeu livré, aucune construction pour Unix n'en paie rien. `cargo deny` est repassé à L3c. | Règle 04 ; DEC-061. |
| 12 | **§13.5** : la demande (1) à `core.md` (« l'ensemble de réglages `project.*` déclaré hors de `t3dd_project` ») est tenue par `core.md` amendement 73 (validé), et sa part dans l'éditeur par L3c ; une ligne de plus à `commandes.md` : la demande du point 9. | — |

**Essais de plus pour L3c** (dans `crates/t3dd_editor`, chacun vu rouge avant le code, sa faute posée ; ceux de
sa ligne d'`editeur-reglages.md` §14 ne changent pas) : `the_editor_host_carries_the_sets_of_the_programs_of_the_project`
(les six ensembles `project.*` dans l'hôte de l'éditeur, `project.cargo.program` y valant `cargo` ; `LEFT_OUT` ne
tient plus que `cx.settings` ; faute : une ligne de `LEFT_OUT` laissée) ;
`the_threads_of_the_transport_are_born_at_the_first_call_not_at_the_start` (l'éditeur `dev-tools` démarré, la
fenêtre Réglages ouverte sur une autre page : aucun fil `provider-*` ; une commande `dev.*` appelée : trois ;
faute : un transport né avec l'hôte ou avec la fenêtre) ; `an_answer_of_the_tool_is_served_while_the_window_rests`
(la fenêtre sans geste ni image, une réponse du transport arrive : l'hôte la sert et la ligne change à la
première image demandée par sa réponse ; faute : un réveil qui n'atteint pas l'hôte) ;
`the_bounds_of_the_dev_tools_settings_are_those_of_the_transport` (deux sources, et elles seules : les bornes
de `call_wait_ms`, `queue_capacity`, `error_tail_bytes`, `event_line_bytes` et `stopped_look_ms` sont les cinq paires de
constantes de `t3dd_process_transport`, et la longueur de `repository` est `PATH_BYTES_MOST` de la façade ; faute :
une borne récrite) ; `a_build_without_dev_tools_declares_no_provider`
(sans la feature, `command.provider.list` ne dit aucun fournisseur `dev`, et `command.provider.*` existe ; faute :
le fournisseur `dev` déclaré dans un éditeur livré).

**Défauts évités** (les seize, pour ce que l'amendement ajoute ; le §7 tient pour le reste ; C-10 et C-11 :
rien, la page et le transport ne touchent à aucune image, et une construction sans `dev-tools` n'a ni la page ni
le fournisseur `dev`).

| # | Évité ? | Comment | Vérifié par |
|---|:--:|---------|-------------|
| D1 | oui | aucun graphe d'objets : une référence faible au registre dans le réveil, une valeur partagée des réglages lue sans verrou | revue |
| D2 | oui | aucun processus attendu sur le fil de la fenêtre ni sur une place de l'ordonnanceur : trois fils dédiés, listés (§5) | `no_tool_call_holds_the_window_thread_nor_a_service_place` (`editeur-reglages.md` L3c) |
| D3 | sans objet | rien ne touche à la simulation ni à l'image | — |
| D4 | oui | la page alloue à sa première vue et à une réponse, jamais par image ; le lancement ne lit que des valeurs tenues | `the_development_page_at_rest_calls_nothing_and_wakes_nothing` (L3c) |
| D5 | oui | aucune réflexion à l'exécution de plus ; sous Windows, deux macros procédurales de plus à la construction de l'éditeur (point 11) | `dev.build_time.measure` (banc C-1, mode incrémental, `t3dd_editor` avant et après L3c) et la taille du programme de l'éditeur avant et après, chiffres dans le compte rendu de L3c ; `cargo deny` |
| D6 | sans objet | aucun shader | — |
| D7 | sans objet | aucun rendu | — |
| D8 | sans objet | aucune synchronisation du GPU | — |
| D9 | sans objet | aucun script | — |
| D10 | oui | une commande ajoutée à l'outillage paraît dans l'éditeur à la relecture de son catalogue, sans reconstruire l'éditeur | `the_tool_commands_enter_the_registry_from_its_catalogue_at_the_first_view` (L3c) |
| D11 | oui | un outil qui ne se construit pas, pend ou refuse laisse l'éditeur ouvert, son arbre arrêté | `each_code_of_the_transport_is_said_by_the_banner` (L3c) ; les essais de `t3dd_process_transport` |
| D12 | sans objet | ni monde ni réseau | — |
| D13 | oui | aucune entrée ni sortie sur le fil de la fenêtre : la recherche du dépôt et les sorties d'un appel sur le fil du transport | `the_repository_search_runs_on_the_transport_thread` (L3c) |
| D14 | oui | trois crates du dépôt, aucune dépendance externe neuve par ce design ; le poids de l'éditeur avant et après L3c mesuré (`core.md` amendement 73, point 7) | `dev.build_time.measure` (banc C-1, mode incrémental, `t3dd_editor` avant et après L3c) et la taille du programme de l'éditeur avant et après, chiffres dans le compte rendu de L3c ; `tools/check.sh` (étape `deny`) |
| D15 | sans objet | rien sur le chemin d'une entrée | — |
| D16 | oui | aucun fil du transport avant le premier appel ; au repos, aucun réveil | `the_threads_of_the_transport_are_born_at_the_first_call_not_at_the_start` |

**L'état de l'art, vérifié le 2026-12-13 (DEC-313).**

| Sujet | Ce qui se fait de mieux | Ce que cet amendement en prend | Source |
|-------|--------------------------|--------------------------------|--------|
| Une page de réglages réservés au développement, dans une application de bureau | l'éditeur de code de Microsoft cache ses réglages avancés de la recherche sauf filtre (`@tag:advanced`, ou `workbench.settings.alwaysShowAdvancedSettings`) ; JetBrains range les siens dans une page « Advanced Settings », par domaine, que la recherche atteint, clés internes comprises ; Godot cache une part des réglages du projet derrière un interrupteur « Advanced Settings » | une page à part, la dernière de la liste, qui n'existe que dans la construction pour développer le moteur, sans interrupteur qui cache des lignes (`editeur-reglages.md` §11) | <https://code.visualstudio.com/docs/configure/settings>, <https://www.jetbrains.com/help/idea/advanced-settings.html>, <https://docs.godotengine.org/en/stable/tutorials/editor/project_settings.html> |
| Lire le catalogue des commandes d'un autre programme | MCP : `tools/list`, paginé par un `cursor` opaque, la liste relue sur `notifications/tools/list_changed` ; chaque outil porte le schéma de son résultat (`outputSchema`), que le client devrait valider | le catalogue de l'outillage lu une fois par génération (`command.provider.enable`, `command.catalog_changed`), chaque commande reconnue par le nom de la forme de son résultat, jamais par un nom écrit dans l'éditeur | <https://modelcontextprotocol.io/specification/2025-11-25/server/utilities/pagination>, <https://modelcontextprotocol.io/specification/2025-06-18/server/tools> |
| Des fils qui attendent un processus enfant, hors de l'ordonnanceur | `tokio` lit les sorties d'un enfant sous Windows par un fil bloquant ; un processus attendu ne doit pas tenir un ouvrier d'un ordonnanceur | trois fils dédiés, listés, nés au premier appel (`core.md` amendement 74, sources vérifiées le même jour) | <https://raw.githubusercontent.com/tokio-rs/tokio/master/tokio/src/process/windows.rs> |

**Verdict** : la page à part, présente dans la seule construction pour développer, comme JetBrains et
Blender (sources de l'amendement 6 d'`editeur-reglages.md`), mieux qu'eux par la provenance de chaque ligne et
par la parité au terminal ; un catalogue lu à la génération, comme MCP ; des fils dédiés, nés tard et
listés. **Non vérifié** : la page de Godot n'a été lue que par les extraits du moteur de recherche.

**Alternatives rejetées.**

| Alternative | Pourquoi elle était envisageable | Pourquoi elle est rejetée |
|-------------|----------------------------------|---------------------------|
| L3c après L4b, ou après L4 | les titres et les pages d'abord | L4b ne couvrirait pas les six `editor.dev_tools.*` ni les six ensembles `project.*`, et L4 refait `PAGES` : la page « Développement » s'y écrirait deux fois |
| Les fils du transport passés aux tâches de l'ordonnanceur au pas 8, comme les autres fils de l'éditeur | une règle pour tous les fils | ils attendent un processus enfant, des minutes ; une tâche tiendrait un ouvrier (`commandes.md` §3.7.1, B13) |
| Le fournisseur déclaré à l'ouverture de la page | rien avant qu'on la regarde | un terminal ou un agent qui appelle `dev.*` fenêtre fermée ne trouverait aucun fournisseur ; la déclaration ne lance rien, seul `command.provider.enable` lit le catalogue (amendement 6, point 3) |
| Le réveil du fournisseur pris dans `ServedBy` (la façade) | aucun changement de `t3dd_command` | une forme de plus de la façade pour un réveil que le registre sait déjà donner ; `wake_service` sert tout programme, la façade comprise |
| Un réveil de l'éditeur qui réveille la fenêtre, laquelle réveille l'hôte | aucune demande | la réponse attendrait un tour de la boucle de la fenêtre ; une fenêtre au repos ne tourne pas (C-5) |
| `t3dd_project_settings` sous la feature `dev-tools` | moins de lignes dans l'éditeur livré | ces réglages sont ceux des programmes que l'outil `t3dd` lance pour tout éditeur ; `core.md` amendement 73 les fait entrer sans condition |
| Lier `t3dd_project` | aucune crate de plus | « jamais dans un hôte » (`core.md` §3.1) ; tout l'outil et trois dépendances externes pour six déclarations |

**Ce qui ne change pas** : le contenu, les fichiers et les essais de L3c dans la table d'`editeur-reglages.md`
§14, que cet amendement complète sans en rien retirer ; l'ordre des autres lots de la file ; les autres fils du
§5 et ce qu'ils deviennent au pas 8 ; la règle « le premier prêt dans l'ordre des rangs » ; la feature
`self-test` et le pas 4b ; les commandes de l'éditeur.

**Décisions de l'agent qui conduit (DEC-090, 2026-12-13)**, sur les recommandations de l'architecte :

1. **La demande du point 9** (`Registry::wake_service` publique, au lot `commandes-federation`) acceptée, versée par une note brouillon au point B2 de `commandes.md` amendement 87.
2. **Le constat du point 8 (c)** (les dépendances de `t3dd_editor` après la table de la cible macOS ne valent que pour macOS) : inscrit par l'agent qui conduit dans `docs/plan/ETAT.md` comme écart suivi, à fermer au pas 8, non à L3c.

### Amendement 21 — le pas 4b : l'auto-essai hors du livré, ce que `--open` garde, les fichiers qu'il touche (2026-12-13)

| | |
|---|---|
| **Écrit par** | l'implémenteur du pas 4b (branche `lot/editeur-auto-essai-hors-livre`, partie de `develop` à `1b7fdffa7`), le 2026-12-13, et repris aux deux tours de la relecture complète et à la conformité ; numéro vérifié libre le 2026-12-13 sur toutes les branches locales et distantes et dans les fichiers de tous les arbres de `.claude/worktrees/` : le 20 y est partout le plus haut |
| **Nature** | **validé par l'agent qui conduit le 2026-12-14 (DEC-233), après deux tours de relecture complète, la conformité, la relecture par le conducteur des deux corrections du passage en fenêtre et l'auto-essai passé en fenêtre (325 pas)** ; amendement de précision : il dit comment le pas 4b tient sa ligne du §14.2 et le point 10 de l'amendement 16, là où le design ne disait ni ce que devient `--open`, qui joue des gestes de l'auto-essai, ni où vivent les aides que l'auto-essai lit dans d'autres fichiers ; **aucune promesse n'est retirée** (DEC-264) ; aucun réglage, aucune commande, aucune dépendance neufs ; une feature neuve de `t3dd_controls` (point 7) ; une exception à la règle 07 demandée (point 7) ; aucun `unsafe` |
| **Validé par** | l'agent qui conduit, le 2026-12-14 (DEC-233) |

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | **Ce que la construction livrée ne tient plus.** Le module `selftest` (`cfg(all(target_os = "macos", feature = "self-test"))`) et un fichier neuf, `app/self_test_loop.rs` (son nom lève l'ambiguïté des deux `selftest`), module enfant de la boucle sous la même feature, qui reçoit d'`app.rs` tout ce qui n'y servait qu'à l'auto-essai : son tour (`self_test_turn`), les gestes qu'il joue (`play_as_a_person`, `point_at`, la saisie, le glissé d'un axe, la bibliothèque), ce qu'il lit à chaque image (`report_image`, la sonde `look_in`, `kept_seen`, l'empreinte de la vue, le calque peint deux fois `parts_paint_as_whole`), sa fin (`conclude_self_test`), ses dossiers de la personne (`SelfTestFolders`), ses ordres à la fenêtre (`apply`, `hidden_together`), ses réponses aux questions du système (`Open::Test`, `Picking::Test`, `asks_to_the_test`) et ce qu'il fait des gestes d'une personne (`ignores_a_person`). Dans `args.rs`, l'option `--self-test`, son aide (`USAGE_SELF_TEST`) et `Options::self_test`. L'éditeur livré refuse `--self-test` comme un argument inconnu, et son `--help` ne le nomme pas. Seule trace : `Options::self_testing()`, qui y répond `false`, une constante que le compilateur efface (la taille d'ouverture, les fichiers des préférences, une marche qui se ferme seule). Le geste « déplacer, appuyer, relâcher » s'écrit une fois (`App::click_at`). | `lib.rs`, `app.rs`, `app/self_test_loop.rs` (neuf), `args.rs`, `selftest.rs`, `Cargo.toml` |
| 2 | **`--open` garde ses gestes**, que l'amendement 16 (lignes 1 et 17 de son inventaire, « le point de la ligne de commande de `play_as_a_person` ») et `editeur-reglages.md` (amendement 2, point 16) promettent dans l'éditeur : les huit gestes qu'il joue (la boîte la plus proche choisie, la pastille d'une couleur, un outil de la barre de la vue, les catégories de la palette, l'ordre d'une barre de collection, une pièce de la fenêtre, la fermeture de l'onglet, un document récent ouvert) deviennent `OpenGesture` (`pub(crate)`) et `App::play_open`, dans `app.rs`, livrés. Le script de l'auto-essai les joue par une seule variante, `Gesture::Open(OpenGesture)`, sans seconde écriture ni table de traduction ; le choix de la boîte la plus proche y note l'entité choisie pour l'auto-essai, dans une construction de l'auto-essai seulement. | `app.rs`, `selftest.rs`, `app/self_test_loop.rs` |
| 3 | **Les aides que l'auto-essai lit hors de ses fichiers** : chacune sous `cfg(feature = "self-test")`, ou `cfg(any(test, feature = "self-test"))` quand un essai unitaire la lit aussi, et rien d'autre ne change dans ces fichiers : `config.rs` (`CaptureSeen`, `capture_seen`, `stage`, `press_shortcut_reset`), `documents.rs` (`count`), `editor.rs` (`Zones::check`), `editor_windows.rs` (`Part`, `reveal`, `middle_of`, `kind_chosen`, `folder_chosen`), `engine_host.rs` (`PERSON_FOLDER_FACTS`, `person_facts`), `panels.rs` (`form_control`), `picker.rs` (`PickerSeen`, `seen`), `presenter.rs` (`taken`), `space.rs` (`fingerprint`, son pas ; l'import de `Fnv` descend dans la fonction), `surfaces.rs` (`passes`), `swarm.rs` (`number`, `steps`), `sysmenu.rs` (`event_of`), `ui.rs` (`first_inert`), `view_tools.rs` (`CHOOSE`, `MOVE`, `speed_line`), `numbers.rs` (`HALF_WIDE`). Dans `labels.rs`, le libellé `SelfTestWithoutCallsLog` est retiré : l'auto-essai sans l'essai du journal des appels n'existe plus, et ce que le point 10 de l'amendement 16 promettait (jamais en silence) tient par le refus de l'argument inconnu. Ces fichiers sont hors de la ligne du lot ; ils ne sont touchés que pour ces lignes. | les fichiers nommés |
| 4 | **Le contrôle** (règle du mainteneur du 2026-12-12 : jamais d'essai ni d'aide d'essai dans le livré, prouvé par un contrôle) est l'étape `shipped-build` de `tools/check.sh` (`workspace.md` amendement 46, branche `lot/doublons-33-preuve-livre`, pas encore dans `develop`), sans second contrôle : sa ligne `option t3dd_editor/self-test` refuse la feature dans le graphe de tout programme livré ; trois lignes s'ajoutent à `tools/hors-livre.tsv`, versées par l'agent qui conduit à la fusion du second des deux lots : `module	t3dd_editor/selftest	the self-test of the editor: its script, its orders, what it reads at each image` (refuse `selftest.rs`), `module	t3dd_editor/self_test_loop	the part of the loop of the editor the self-test plays` (refuse `app/self_test_loop.rs`) et `option	t3dd_controls/self-test	the aids of the controls the self-test of the editor reads` (point 7) ; il y change aussi la raison de la ligne `option t3dd_editor/self-test`, qui devient « the self-test of the editor ». Dans la crate, l'essai `the_self_test_is_known_only_in_a_build_of_it` (`args.rs`). Vu sur le build livré : aucune chaîne de l'auto-essai (son script, ses messages, son dossier `t3dd-editor-self-test-…`). Les textes de trois réglages qui le nommaient disent maintenant qu'il n'est que dans sa construction : la description de `MeasureSettings` (`editor.measure.*` : « `--spin`, `--sweep`, and the self-test in its build ») et la provenance d'`editor.present.late_busy_retries` et d'`editor.present.busy_wait_most_us` (« the counts of the busy queue a build of the self-test prints ») ; l'aide de `--least-presented` et de `--most-idle-wakes` nomme `--spin` et `--sweep`, et celle de `--self-test` dit qu'il y est tenu aussi. | `tools/hors-livre.tsv` (au lot `doublons-33-preuve-livre`), `args.rs`, `settings.rs` |
| 5 | **La technique, vérifiée sur internet le 2026-12-13 (DEC-313)** : une feature de la crate, que `cfg` retire de la source avant la compilation. Un programme à part (`[[bin]]` avec `required-features`) ne passe que si la feature est là, mais l'auto-essai pilote la boucle de l'éditeur de l'intérieur : la bibliothèque devrait l'exposer, sous la même feature, et la commande changerait. `cfg(test)` ou les essais d'intégration ne conviennent pas : le harnais lance ses essais sur des fils, alors que la fenêtre veut le fil principal, et l'auto-essai se joue en `--release`. `debug_assertions` le lierait au profil, et le livrerait dans une construction de mise au point. Le risque propre aux features, leur réunion (une crate qui l'allumerait l'allume pour toutes), est tenu par le point 4. | — |
| 6 | **Essais** : `cargo test -p t3dd_editor --lib`, sans la feature (732 passés) et avec (745 : les essais de l'auto-essai en plus, dont la sonde du point 1, qui passe d'`app.rs` à `app/self_test_loop.rs`) ; `cargo test -p t3dd_controls` avec et sans sa feature (474 passés) ; clippy des deux crates avec et sans la feature, `--all-targets`, sans avertissement. | — |
| 7 | **Les aides des composants** que lit l'auto-essai passent derrière une feature neuve `self-test` de `t3dd_controls`, que la feature `self-test` de l'éditeur allume (`self-test = ["t3dd_controls/self-test"]`) et rien d'autre, chacune selon ce qui l'appelle vraiment : `VectorField::axis_in_line` (`vector.rs`) et `MenuButton::line_rect` (`menu_button.rs`), l'auto-essai seul : `cfg(feature = "self-test")` ; `ModelChoice::line_rect` (`model.rs`), l'auto-essai et les essais des composants : `cfg(any(test, feature = "self-test"))` ; `Menu::line_rect` (`menu.rs`), l'auto-essai, `MenuButton::line_rect` et deux essais de l'éditeur : `cfg(any(test, all(feature = "test-support", debug_assertions), feature = "self-test"))`, les deux barrières des aides d'essai. **Exception à la règle 07 demandée** (« Les aides d'essai partagées entre crates » : deux barrières, l'option et les assertions de mise au point) : une aide ouverte par `feature = "self-test"` n'a que la barrière de la feature, parce que l'auto-essai se joue en `--release` et qu'il est seul à lire ses aides ; un commentaire au-dessus de chacune le dit. L'agent qui conduit la verse à la règle à la fusion. Ces deux essais de l'éditeur (`each_line_of_the_menu_of_the_project_lies_where_the_menu_finds_it` dans `shell.rs`, `a_click_on_a_line_of_a_menu_or_a_submenu_falls_on_that_line_past_the_margin_of_the_shadow` dans `surfaces.rs`) passent sous `cfg(debug_assertions)`, comme tout essai de l'éditeur qui lit une aide des composants. Fichiers hors de la ligne du lot : `crates/t3dd_controls/Cargo.toml`, `crates/t3dd_controls/src/widgets/{vector.rs, menu_button.rs, model.rs, menu.rs}`, `crates/t3dd_editor/src/shell.rs`. | `t3dd_controls`, `shell.rs`, `surfaces.rs` |

*Les sources, lues le 2026-12-13 (DEC-313) :*
- The Rust Reference, *Conditional compilation* (https://doc.rust-lang.org/reference/conditional-compilation.html) : « If any predicate is false, the form is removed from the source code ».
- The Cargo Book, *Cargo Targets* (https://doc.rust-lang.org/cargo/reference/cargo-targets.html) : « The required-features field specifies which features the target needs in order to be built. If any of the required features are not enabled, the target will be skipped ».
- The Cargo Book, *Features* (https://doc.rust-lang.org/cargo/reference/features.html) : « When a dependency is used by multiple packages, Cargo will use the union of all features enabled on that dependency when building it ».
- The Cargo Book, *Dependency Resolution* (https://doc.rust-lang.org/cargo/reference/resolver.html) : « dev-dependencies will not be unified when those same dependencies are used as a normal dependency, unless those dev-dependencies are currently being built ».

**Ce qui n'est pas à ce lot, signalé** : `--spin`, `--sweep`, `--snapshot`, `--seconds` et `--open` restent dans l'éditeur livré. Ce sont des aides de mesure et de prise d'images, hors de la ligne du pas 4b, et `--open` est une promesse du design. Les sortir du livré, ou les garder, se décide avec le mainteneur, au regard de sa règle du 2026-12-12.

**Amendement 22, « Les tables des panneaux, des zones, des fenêtres et des langues, écrites une fois »** (2026-12-13 ; écrit par l'implémenteur de `lot/doublons-35-choix`, parti de `develop` à `d1995d189`, pour la chasse aux doublons (recompte du 2026-12-13, sujet 11 ; demande de la session des doublons après le tour 1 de la relecture : « zéro doublon », reprendre `WaitMethod` et toutes les tables `ALL` de la même forme) ; numéro vérifié libre le 2026-12-13 sur `develop`, sur toutes les branches locales et dans tous les arbres de travail ; **Validé par la session des doublons le 2026-12-13, pendant l'absence du mainteneur (DEC-090, DEC-233) : relecture complète en quatre tours, conformité ; à confirmer par le mainteneur à son retour.** ; jumeau de `core.md` amendement 78 (points 10, 12 et 13) ; **aucune promesse retirée** (DEC-264), aucun réglage neuf, aucun code d'erreur neuf, aucune commande neuve, aucun `unsafe`, aucune dépendance neuve ; aucun nombre écrit dans un mot, un octet, un événement ou un fichier ne change ; **État de l'art (DEC-313) : sans objet**, aucun algorithme neuf). Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | **`t3dd_base::define_choice_table!`** (`core.md` amendement 78 point 10), gardée dans la crate (`pub(crate)`), écrit `ALL` et `rank` de `PanelId`, `WindowKind`, `PanelZone` (`crates/t3dd_editor/src/session.rs`), `Edge` (`ui.rs`), `Bar` (`view_tools.rs`), `EntityKind` (`swarm.rs`), `Language` (`labels.rs`), `LogLevel` et `LogTopic` (`command.rs`), et `from_rank` de ceux dont le rang est relu (tous sauf `Bar`, `LogLevel`, `LogTopic`). Retirés : leurs `ALL` écrits à la main, `index` (le rang, que 110 appels lisent désormais par `rank` ; les liens de la documentation vers `PanelId::index`, dans `session.rs` et `layout.rs`, pointent vers `PanelId::rank`), les trois `of(index: u32)` (une seule aide, `session::by_place(from_rank, index)`, convertit un numéro de commande), `Edge::rank` et `Bar::index` écrits à la main, et le bloc vide `impl WindowKind {}`. **Le rang écrit et relu par la même table** (relecture du 2026-12-13, tour 2) : la composante d'une entité (`EntityKind::component`) s'écrit par `rank`, relue par `from_rank` (`EntityKind::of`), chaque rang tenant dans son octet par la borne de la table (`core.md` amendement 78 point 14 ; l'assertion propre de `swarm.rs`, posée au tour 3, devenue un doublon, est retirée par la relecture de conformité du 2026-12-13) ; les parties du calque (`Part::rank`, `Part::of_rank`, `app.rs`) et le sous-menu « Déplacer » d'un panneau (`panel_menu.rs`) lisent une zone par `PanelZone::rank` et `PanelZone::from_rank` au lieu d'une recherche dans `PanelZone::ALL` ; le bit d'un niveau et d'un sujet du journal de sortie est leur `rank` (`LogLine::shown`), au lieu de `as usize`. `PANEL_COUNT`, `WINDOW_KINDS`, `ZONE_COUNT` et `LANGUAGE_COUNT` valent la longueur de `ALL`. **Relecture de conformité du 2026-12-13, les tables restantes de cette forme**, dans leur crate : `Way` (`navigation.rs` : `WAY_COUNT` vaut `Way::ALL.len()` au lieu du numéro de la dernière variante plus un, les touches d'une direction s'indexent par `way.rank()`), `Level` (`settings_target.rs` : la table `LEVELS` écrite à la main devient `Level::ALL`, la recherche de son rang par `position` devient `rank`, et son bit dans `Admits` vaut `1 << self.rank()`, une assertion à la compilation vérifiant que chaque niveau est un bit de l'octet) et, dans `t3dd_controls`, `Style` (`text.rs` : `STYLE_COUNT`, écrit à la main 17, vaut `Style::ALL.len()`, et la place d'un style dans la table de ses looks est son `rank` ; un style ajouté sans sa ligne arrête de nouveau la compilation) prennent la macro. Gardé : `Action` (`command.rs`, `kind_rank`), dont une variante porte un champ (`core.md` amendement 78 point 13) | §4 |
| 2 | **Les langues** : la table `LANGUAGES` (une langue et son code par ligne) devient `Language::ALL` et `Language::code`, un `match` ; le script de construction (`crates/t3dd_editor/build.rs`) lit la liste des langues dans les bras de `code`, dans le même ordre : la liste déclarée à macOS ne change pas. **La construction échoue** (relecture du 2026-12-13, tour 2) si le nombre des codes lus diffère du nombre des langues de la table `define_choice_table!(pub(crate) Language { … })`, qu'elle compte aussi, par leurs seuls noms (ni ligne vide ni commentaire, relecture du 2026-12-13, tour 3) : un bras de forme inattendue n'arrête plus la lecture en silence | §4 |
| 3 | **Ce qui change de visible** : rien | — |
| 4 | **Essais** : `every_panel_zone_and_window_is_at_its_place_in_its_list` (`session.rs`), la boucle de `the_folds_of_the_opening_are_those_of_their_panels` qui vérifiait chaque panneau à son rang (`panels.rs`) et celle du journal de sortie qui vérifiait le bit de chaque niveau et de chaque sujet (`command.rs`) sont retirés, la compilation vérifiant ces tables. `a_language_is_read_from_its_code_and_numbers_take_its_decimal_sign` (`labels.rs`) vérifie en plus que chaque langue est relue de son code (`from_code(l.code()) == Some(l)`) | §12 |

### Amendement 23 — le calibreur, temps 0, 1 et 2 : ce que le lot a fixé, et ce qui attend (2026-12-14)

| | |
|---|---|
| **Écrit par** | l'implémenteur du lot `calibreur` (nommé `calibreur-apercu` par la consigne ; branche `lot/calibreur-apercu`, partie de `f401b2f8c`, le pas 4b), le 2026-12-14 ; numéro vérifié libre le même jour sur toutes les branches (22 est pris par `lot/doublons-35-choix`) |
| **Nature** | **validé par l'agent qui conduit le 2026-12-14 (DEC-233), après deux lectures de conformité et sa relecture des reprises (`5d02ea6ca`)** ; amendement de précision du pas 7 (§3.12, §14.2) et de `mires.md` amendement 1 (A1.6, A1.12, A1.14) ; il dit les noms des commandes que la grammaire impose, les fichiers touchés hors de la liste du pas 7, et **trois parts des temps 0 et 1 qui ne sont pas faites** (points 8 à 10) : aucune n'est retirée (DEC-264), chacune attend ce qui est dit ; aucun `unsafe`, aucun réglage neuf ici (l'amendement 24 en ajoute deux de l'apparence, et l'ensemble `editor.calibrator.*` du calibreur, son point 7), une dépendance de plus de la crate (`png`, déjà clé du workspace) ; **l'amendement 24 remplace ce que le point 2 dit du dessin des dispositions et de la tête d'un volet** |

| # | Ce qui est fixé | Où |
|:--:|-----------------|----|
| 1 | **Les commandes**, sous `editor.calibrator.*` (§3.12), accordées à la grammaire des verbes (`t3dd_command::grammar::VERBS`) : `menu.get` (au lieu de `menu`), `open`, `close` (`view` ou `all`), `program.launch` (au lieu de `restart` : relancer le programme d'un volet), `view.move` `{view, place: window\|pane}` (une commande au lieu de `detach` et `attach`), `settings.open` (au lieu de `settings`), `layout.set`, `status` ; et deux de plus, que l'amendement 15 (« `Committed` … que l'hôte change en commande ») et la règle du pas 2 (tout geste est une commande) demandent : `split.set` `{edge: across\|down, share}` et `set_chosen` `{view}` (la vue dont Détails parle). Codes neufs : `editor.no_view`, `editor.too_few_panes`. L'argument `mutant?` d'`open` attend le temps 3 (`mires-L3`) | `command.rs` |
| 2 | **L'onglet** est un document, à la place qui suit ceux du projet (`editor.document.open {"document": 7}`), jamais parmi les documents récents ; une mire ouverte l'amène devant ; fermé par sa croix, il ferme ses vues (« fermé, il ne coûte rien »). Ses dispositions sont cinq segments au-dessus des volets (`Segmented`, amendement 24), celle qui est montrée sur l'accent, toutes jouables comme au web, celle qui ne loge pas les volets ouverts refusée par sa commande, avec son message ; le premier volet libre montre la liste des mires (`Table` : nom, famille, ce qu'elle attend), y choisir une mire l'ouvre dans ce volet ; un volet montre sa tête (`PanelHead`, amendement 24 : son titre, sur l'accent pour la vue choisie, et pour une image d'essai la note « ne suit pas encore les réglages » ; relancer pour une image d'essai, les réglages qu'elle juge, puis fermer), puis son image ou son volet vide qui la décrit (`ImagePane`, `PaneSplit`, amendement 15) | `calibrator.rs`, `documents.rs`, `ui.rs` |
| 3 | **Le sous-menu `Outils › Débogage`** est construit de la table `calibrator::MENU` (une seule écriture, lue par la barre et par `editor.calibrator.menu.get`). **La raison d'une ligne grisée est écrite dans ses mots** (« idle-core — attend mires-L1a ») : `muda` 0.21.2 n'a aucune bulle sur une ligne de menu (lu dans sa source le 2026-12-14 : A1.14, point vérifié) ; elle est aussi dans la liste de l'onglet et dans `menu.get`. La ligne est marquée écart voulu au web dans la table de l'essai de `sysmenu.rs` (« (wanted gap) ») | `shell.rs`, `sysmenu.rs` |
| 4 | **La table d'exemple** (`sample_data::SCENES`, A1.3 temps 0) : les 24 mires des §3.5 et §3.7, rangées par famille du §3.2 ; leurs deux phrases et ce qu'elles mesurent dans les quinze langues (`sample_data::scene_words`, l'anglais celui du contrat ; repris après la conformité, essai `every_test_scene_says_its_sentences_in_every_language`) ; les mots de l'interface (familles, colonnes, dispositions, états) dans les quinze langues. `texture-detail` est rangée sous `object_detail` : le §3.2 n'a pas de famille des textures | `sample_data.rs`, `labels.rs` |
| 5 | **Détails** : la mire choisie, calibreur devant, a sa section dans le panneau des propriétés (nom, famille, ce qu'elle attend, ses deux phrases, ce qu'elle mesure) et une ligne par domaine qu'elle juge, plus `test_scenes`, chacune ouvrant la fenêtre Réglages à sa page (`Action::SettingsPage`, page lue par `config::domain_page`) | `panels.rs`, `config.rs` |
| 6 | **L'enfant `p2-image-d-essai`** est lancé par `std::process::Command` à côté de l'éditeur (le programme cherché dans le dossier de l'éditeur ; absent, le volet dit de le construire), une fois par lancement demandé (ouverture, `program.launch`), avec `--project <dossier du lancement> --file test-image.png --backend <b>`, jamais `--window` (une image, puis il finit seul). Un fil à lui, `t3dd-test-image`, fait le dossier du lancement et lance le programme (aucun lancement de processus sur la boucle ; un programme lancé après son arrêt est tué aussitôt), attend sa fin par la fin de sa sortie standard (sans sonder), le récolte, lit et décode le PNG (`png` ; seul le rouge, vert, bleu, alpha de huit bits que l'exemple écrit est lu, et une image dont les côtés demandent plus que son fichier ne peut tenir est refusée avant toute allocation), met l'image dans un `ImagePane` et la met à l'échelle de son volet (`prepare`), la passe à la boucle et la réveille (`Wake::TestImage`) ; la boucle ne fait que déplacer le volet reçu (aucune allocation, essai). L'arrêt tue le programme sous un verrou que la récolte prend aussi : le numéro d'un processus récolté n'est jamais visé. **`t3dd_process_transport` regardé (DEC-072)** : son `ChildTransport` sert un fournisseur de commandes appel par appel (`ProviderTransport`), pas un programme qui écrit un fichier ; sa `wait_for_end_unreaped` demande une pause réglée (`editor.dev_tools.stopped_look_ms`, d'une construction `dev-tools` seulement) : la fin de la sortie et le verrou donnent la même garantie sans réglage neuf | `child.rs`, `app.rs`, `Cargo.toml` |
| 7 | **Les fichiers** : un dossier par lancement sous `t3dd-editor-test-images-<processus>` du dossier temporaire du système, retiré dès l'image lue, ou à l'arrêt du programme ; le dossier entier à la fermeture de l'éditeur. **Le temps 2** : une ligne par backend que `gpu.backend` nomme (référence, Metal, Vulkan, Direct3D 12) ; le programme prend la référence partout et Metal sur les systèmes d'Apple (`--backend`), les autres grisées avec leur raison | `child.rs`, `calibrator.rs` |
| 8 | **Pas fait : la fenêtre Réglages qui applique aussitôt (A1.2 F, temps 0)**. Elle garde Appliquer : le changement touche le modèle des valeurs en attente de L2 (`config.rs`, `settings_target.rs`) et ses essais ; il demande un temps à lui. L'essai `the_settings_window_applies_each_value_at_once_and_cancel_puts_back_the_values_from_before` n'est pas écrit. **Décision du conducteur** (DEC-090, après la seconde conformité du 2026-12-14) : un lot à lui, **`calibreur-temps-0b`**, au rang 3 de la file unique, avant le temps 3. **Mesuré le 2026-12-14** (demande du conducteur après la conformité : le faire dans ce lot s'il tient en quelques centaines de lignes) : il n'y tient pas. La fenêtre (`config.rs`, 8 800 lignes) tient les valeurs en attente en 104 endroits (`staged`), son pied (Annuler, Appliquer, OK), la question avant de fermer (`asking`, `discard`), les essais à blanc d'une valeur en attente (`dry_runs`, `foreseen`), le texte tapé et le sélecteur de couleur qui gardent « ce qui attendait avant » ; 17 essais disent la règle d'Appliquer. Annuler doit de plus rejouer la valeur d'avant dans sa source, ou l'en retirer, ce que la fenêtre ne garde pas aujourd'hui (la provenance de chaque ligne à son premier changement, `settings_origin.rs`). `EngineSettings` est prêt (`editeur-reglages.md` amendement 4, point 1 : « `set` à chaque valeur et `apply` au relâcher »). **À porter au §14.2 à la validation** : au rang 3, après « puis le temps 0 (qui attend le pas 2) », ajouter « puis `calibreur-temps-0b` (la fenêtre Réglages qui applique aussitôt, A1.2 F, qui attend le temps 0), avant le temps 3 » ; dans la table, la ligne `| 3 | calibreur-temps-0b | ce design, amendement 23 point 8 ; mires.md A1.2 F | config.rs, engine_settings.rs, settings_origin.rs, labels.rs | le temps 0 |` | — |
| 9 | **Pas fait : l'image d'essai qui suit les réglages (temps 1)**. L'exemple ne prend ni `--set` ni d'autre réglage (demande de `mires.md` §15 à `gpu.md`, non tenue à la fusion de `gpu-L3`) : comme A1.14 le prévoit, le volet montre l'image par défaut et dit « ne suit pas encore les réglages ». Les essais `a_setting_changed_with_a_scene_open_reaches_it_once`, `dragging_a_setting_relaunches_once_with_the_last_value` et `cancel_in_the_settings_window_puts_back_what_the_open_scenes_ran_with` attendent l'amendement de `gpu.md` et son lot. Les ensembles `gpu.*`, `input.*`, `link.*` dans la fenêtre et l'écriture de chaque réglage sont tenus par L1 et L2 (demande D) : essais `the_settings_window_shows_every_set_its_modules_declare` et `every_setting_but_a_build_one_is_written_by_the_window`, verts | — |
| 10 | **Pas fait : la fenêtre du système d'une vue détachée**. Le modèle, les commandes (`view.move`, la cinquième vue placée à part) et `status` sont là ; la fenêtre qui la montre (`Pane::open`, comme les fenêtres de l'éditeur) ne l'est pas : une vue à part n'est montrée nulle part (son programme ne tourne donc pas : aucune image faite pour rien), et le bouton « Détacher » d'un volet est retiré jusqu'à elle. **En attendant** (décision du conducteur, DEC-090) : l'onglet dit, après ses dispositions, combien de vues attendent leur fenêtre (« Vues qui attendent leur fenêtre : N », `ActionLine`, écrit quand le compte ou la langue change), et son bouton « Ramener dans un volet » joue `editor.calibrator.view.move {view, place: pane}` pour la première (`Action::CalibratorToPane`) ; quand les quatre volets sont pris, le bouton est grisé et sa bulle dit pourquoi (« Les quatre volets sont pris : fermez d’abord une vue dans un volet », `ActionLine::lit`), et la commande refuse de même. Essai : `the_views_waiting_for_their_window_are_said_and_brought_back_to_a_pane`. **Le temps 2b, inscrit dans la file unique** (§14.2), à porter à la validation : au rang 3, après « les temps 2, 3, 4 », ajouter « le temps 2b (la fenêtre du système d'une vue détachée, qui attend le temps 2) » ; dans la table, la ligne `| 3 | calibreur, temps 2b | ce design, amendement 23 point 10 | calibrator.rs, app.rs, editor_windows.rs, panes.rs | le temps 2 |` | `calibrator.rs`, `command.rs`, `labels.rs`, `widgets/property.rs` (`ActionLine::lit`) |
| 11 | **Hors de la liste du pas 7, touchés** : `app.rs` (suivre le calibreur, lancer et arrêter les enfants, recevoir leurs images, les gestes de la liste et des gouttières), `ui.rs` (deux pièces, l'état montré), `session.rs` (le calibreur gardé, l'état des programmes que `status` lit), `lib.rs`, `guard.rs` (les scripts d'essai de `child/tests.rs` mis à part) ; et deux fichiers d'essais neufs, `calibrator/tests.rs`, `child/tests.rs` | — |
| 12 | **Essais**, chacun disant la faute qu'il voit : au temps 0, `the_debug_menu_lists_every_test_scene_of_the_catalogue_by_family`, `a_test_scene_not_yet_playable_is_greyed_and_says_what_it_waits_for`, `a_greyed_test_scene_chosen_in_the_list_places_a_pane_that_describes_it`, `a_second_test_scene_opens_beside_the_first`, `a_fifth_test_scene_opens_in_a_window_of_its_own` (le modèle : la fenêtre attend le point 10), `a_timed_test_scene_never_opens_in_a_pane`, `the_settings_link_of_a_test_scene_opens_the_window_on_its_domains`, `every_row_of_the_debug_menu_plays_a_command`, `the_calibrator_closed_leaves_nothing_running`, `each_menu_lists_the_rows_of_the_editor_of_the_style` (étendu), et de plus `the_details_describe_the_test_scene_chosen`, `the_layouts_keep_every_view_and_the_boundaries_are_kept`, `drawing_the_panes_allocates_nothing` ; au temps 1, `the_test_image_shown_is_the_file_the_example_wrote`, `a_child_that_fails_says_why_in_its_pane_and_the_editor_goes_on`, `closing_the_test_image_removes_its_file`, `no_child_outlives_the_editor` (l'éditeur fermé ; un éditeur tué net laisse l'exemple finir son unique image, jamais lancé avec une fenêtre), `the_editor_never_waits_on_a_child`, `showing_a_test_image_allocates_nothing_per_image` ; au temps 2, `the_reference_and_metal_test_images_open_side_by_side`, `a_backend_absent_greys_its_row_with_the_reason` | `calibrator/tests.rs`, `child/tests.rs` |
| 13 | **Le §5, une puce de plus**, à porter à la validation, après celle des fils des lectures de dossier : « **Un fil par lancement d'une image d'essai** (`t3dd-test-image`, `child.rs`) fait le dossier du lancement, lance le programme `p2-image-d-essai`, attend sa fin par la fin de sa sortie standard, le récolte, puis lit, décode et met à l'échelle son image : la boucle ne lance jamais un processus et n'attend jamais un enfant. **Il reste un fil dédié au pas 8**, jamais une tâche de l'ordonnanceur : il passe sa vie dans l'attente d'un processus du système (une lecture bloquante jusqu'à la fin de l'enfant, puis `wait`), qu'une tâche ne doit jamais faire (elle prendrait un ouvrier de l'ordonnanceur pour toute la vie du programme) ; c'est la même raison que le fil du journal. Le décodage, lui, pourra passer en tâche au pas 8, une fois l'image lue. » La puce « Ces fils sont des fils dédiés, listés ici » le compte avec le fil du journal | §5 |

*Les sources, lues le 2026-12-14 (DEC-313) :*
- Rust, `std::process::Child` (https://doc.rust-lang.org/std/process/struct.Child.html) : « There is no implementation of Drop for child processes, so if you do not ensure the Child has exited then it will continue to run » ; « A process that terminated but has not been waited on is still around as a “zombie” » : l'éditeur arrête lui-même chaque programme, et le fil de chacun le récolte.
- `waitid(2)` (https://man7.org/linux/man-pages/man2/waitid.2.html) : le numéro d'un enfant reste à lui tant qu'il n'est pas récolté ; c'est la garantie que le verrou tient sans attente sans récolte.
- HTML, *Decoding images* (https://html.spec.whatwg.org/multipage/images.html) : `decoding="async"`, « decode this image asynchronously to avoid delaying presentation of other content » ; Apple, `UIImage.prepareForDisplay` (https://developer.apple.com/documentation/uikit/uiimage/preparefordisplay(completionhandler:)) : l'image décodée et préparée hors du fil de l'interface. Le fil de l'image décode et met à l'échelle ; la boucle ne fait que montrer.
- `png` d'image-rs (https://github.com/image-rs/image-png) : « Performance is typically on par with or better than libpng », sans `unsafe`, déjà clé du workspace ; `zune-png` regardé (https://docs.rs/zune-png), non retenu : une dépendance de plus pour une image de 256 × 256 qu'un fil à part décode déjà hors de la boucle.

### Amendement 24 — deux composants pour le calibreur : la tête d'un volet choisi, et les segments (2026-12-14)

| | |
|---|---|
| **Écrit par** | l'agent de l'éditeur, dans le lot `calibreur-apercu` (branche `lot/calibreur-apercu`, écrit après `04f1e8eb7`, sur la base `f401b2f8c` du lot), le 2026-12-14 ; numéro vérifié libre le même jour sur toutes les branches |
| **Nature** | **validé par l'agent qui conduit le 2026-12-14 (DEC-233), après deux lectures de conformité et sa relecture des reprises (`5d02ea6ca`)** ; amendement de la règle des composants (§3.2, DEC-265) et de l'amendement 23 (point 2, mis à jour) : le calibreur dessinait à la main la tête de ses volets et la rangée de ses dispositions ; deux composants les dessinent désormais, chacun écrit une fois dans `t3dd_controls` et inscrit dans la table de `widgets.rs` ; **deux réglages neufs** de l'apparence et deux du calibreur (point 7) ; une valeur de plus de `--open` ; aucun `unsafe`, aucune dépendance |

| # | Ce qui est fixé | Où |
|:--:|-----------------|----|
| 1 | **`PanelHead` étendu, pas doublé** : son titre devient un `PanelTitle` (ses mots ; `chosen`, le panneau choisi parmi ceux de sa sorte, ses mots alors sur l'accent ; `note`, un `PanelNote` : des mots en `muted` après le titre, mesurés une fois à sa création, `PanelNote::NONE` pour aucune ; le calibreur garde la sienne avec les segments, mesurée de nouveau seulement quand la langue ou l'apparence change) ; `PanelTitle::plain` garde le contrat d'avant pour les panneaux (`ui.rs`). Le titre se coupe à la place de ses outils ; avec une note, il lui laisse ce qu'elle demande, jamais moins de sa part de la place, `controls.look.panel_title_least_share` (la moitié par défaut) : dans une tête étroite les deux se coupent, aucun ne disparaît (la note « ne suit pas encore les réglages » restait invisible dans deux volets côte à côte d'une fenêtre de 1 440 points). La pose des boutons d'une tête (chaque outil noté comme la pièce qu'il joue, la fermeture, celui sous le pointeur) est écrite une fois dans `Paint::head_buttons`, que la tête d'un panneau et celle d'un volet emploient. Le volet du calibreur prend la hauteur et le fond d'une tête de panneau (`panel_head`, `panel`) : relancer (une image d'essai seulement), les réglages qu'elle juge, le filet, fermer | `widgets/panel_head.rs`, `ui.rs`, `calibrator.rs` |
| 2 | **`Segmented` (avec `Segment`), neuf** : aucun composant de choix exclusif en rangée n'existait (`TabStrip` dessine des onglets de documents, `Toolbar` des outils à glyphe, `RadioList` une colonne de ronds ; l'ancien interrupteur de segments de l'aperçu, que plus rien ne dessinait, est parti le 2026-12-01). Il suit le sélecteur de vues de l'éditeur web (`ViewSwitch`), **sans écart** : une auge au fond du panneau, bordée, aux coins moyens, l'espace `segment_inset` autour des segments et entre deux ; les segments jointifs, de la hauteur d'un contrôle, aux petits coins, leurs mots d'une ligne (`segment_style` : 12 points sans graisse, le `text-xs` du web) avec la marge d'un bouton, chacun mesuré une fois à sa création (`Segment::new`) ; le choisi sur l'accent (mots `accent_content`), les autres clairs et `muted`, en couleur du texte sous le pointeur ; **chaque segment a sa bulle**, ce que montrer cette disposition donne, jamais ses mots redits (le `hint` du web ; `Segmented::tip`, cinq phrases dans les quinze langues). **Tous les segments se jouent**, comme ceux du web : une disposition qui ne loge pas les volets ouverts est refusée par sa commande (`editor.calibrator.layout.set`, code `editor.too_few_panes`), dont le message va au journal et à la barre d'état comme tout refus ; aucun état grisé (le conducteur l'a retiré, DEC-090 : pas d'écart au web sans le mot du mainteneur). Il se joue au clavier par le seul moteur d'un choix (`choice.rs`, `Choice::event_walking`, sans seconde écriture du pointeur) : un clic choisit, les flèches Gauche et Droite font le tour de la rangée (du dernier au premier, et retour), Début et Fin vont à ses bouts ; son hôte note la rangée comme une seule pièce (`Hit::CalibratorLayouts`, qui prend le focus à la pression, puis les touches, et le pointeur qui la survole) | `widgets/segmented.rs`, `widgets/choice.rs`, `calibrator.rs`, `app.rs` |
| 3 | **Les deux réglages neufs** : `controls.look.segment_inset` (2 points, le `p-0.5 gap-0.5` du `ViewSwitch` du web) et `controls.look.panel_title_least_share` (0,5 : la part de la place qu'un titre suivi d'une note garde au moins, pour que les deux se voient dans une tête étroite ; une proportion de l'apparence, réglable comme `label_share`), déclarés comme les autres mesures de l'apparence (`theme`, `LookValues`, `Look`), montrés par la fenêtre des réglages avec eux | `theme.rs`, `settings.rs`, `widgets.rs` ; et, pour le calibreur, l'ensemble neuf `editor.calibrator.*` (point 7) |
| 4 | **`--open calibrator.<vues>`** : ouvre chaque vue (séparées par des virgules ; une mire par son nom, une image d'essai par `test-image@<backend>`) par la commande que joue sa ligne d'`Outils › Débogage`, tous les noms lus d'abord (`calibrator::subjects_named`) : un nom faux refuse la liste entière, aucune vue ouverte ; avec `--snapshot`, la prise d'image du calibreur, comme les autres valeurs de `--open` le font de leur contrôle | `app.rs`, `args.rs` |
| 5 | **Essais**, chacun disant la faute qu'il voit : `a_run_of_segments_lays_them_touching_inside_its_trough`, `the_chosen_segment_is_on_the_accent_and_the_one_under_the_pointer_is_lit_with_its_bubble`, `drawing_a_run_allocates_nothing`, `a_run_is_played_by_a_click_and_walked_by_the_keys_as_the_web_switch`, `a_row_walked_by_the_keys_goes_round` ; `the_head_of_the_panel_chosen_has_its_title_in_the_accent_and_its_note_after_it`, `drawing_the_head_of_a_panel_allocates_nothing` ; dans l'éditeur, `every_layout_plays_and_its_command_refuses_and_each_pane_notes_the_buttons_of_its_head` ; `drawing_the_panes_allocates_nothing` (amendement 23) couvre le calibreur entier | `widgets/segmented.rs`, `widgets/choice.rs`, `widgets/tests.rs`, `calibrator/tests.rs` |
| 6 | **Corrigé au second tour de la relecture** (amendement 23 précisé) : une vue ramenée d'une fenêtre dans un volet a un lancement à elle (`launches` monte, comme pour `program.launch`) : le fil du lancement d'avant ne prend jamais son dossier ; une image n'est prise que pour une vue qui joue et pour le lancement qu'elle attend (`View::takes`) ; le plan de `view.move` refuse comme l'appel un retour dans un volet quand les quatre sont pris ; la fin de ce qu'a dit un programme se lit après les blancs de la fin du fichier ; le nombre des volets d'un refus vient de `MOST_PANES`. Essais : `a_fifth_test_scene_opens_in_a_window_of_its_own` (étendu), `the_words_a_program_said_are_read_past_the_blanks_at_its_end`, `a_list_of_views_with_a_wrong_name_is_refused_whole` | `calibrator.rs`, `app.rs`, `command.rs`, `child.rs` |
| 7 | **Repris après la conformité** (les décisions du conducteur, DEC-090) : les segments sans état grisé (point 2) ; une bulle par segment ; **deux réglages déclarés** pour ce qui était écrit en dur, dans un ensemble neuf `editor.calibrator.*` (catégorie « debug ») : `list_column_share` (0,25 : la part de la largeur de la liste des mires de chaque colonne sauf le nom ; suivi par sa version, comme les autres réglages suivis, appliqué aussitôt, `CalibratorShown::follow_settings`) et `said_bytes` (600 : ce qu'un échec cite au plus de la fin de ce qu'a dit le programme, lu à chaque lancement) ; **les raisons d'un échec dans la langue de la fenêtre** (`child::Failure` : ce qui a échoué, une phrase dans les quinze langues, et ce que le système ou le programme a dit, tel quel ; `editor.calibrator.status` les dit en anglais) ; `the_editor_never_waits_on_a_child` : cinq lancements et cinq arrêts d'un programme qui tourne (l'arrêt mesuré une fois le programme parti), la médiane des lancements et celle des arrêts tenues sous une période d'image de l'éditeur (un à-coup d'une machine chargée ne la fait pas échouer ; un éditeur qui attendrait son programme, 30 s, échoue chaque fois). Le réglage `list_column_share` est suivi par sa version et appliqué aussitôt (`CalibratorShown::follow_settings`) ; ce que dit une raison d'échec est séparé de ce dont elle parle par le signe de la langue (`Label::SaidAfter`, l'espace avant « : » en français). Essais : `a_test_image_that_failed_says_why_in_its_pane` (en français), `a_child_that_fails_says_why_in_its_pane_and_the_editor_goes_on` (étendu), `a_change_of_the_settings_of_the_calibrator_applies_at_once`, `a_program_that_said_nothing_is_quoted_by_its_status_alone`, `the_line_of_the_views_waiting_and_the_bubble_of_a_segment_allocate_nothing` (la ligne des vues en attente, bouton actif et grisé, et la bulle d'un segment : aucune allocation) | `calibrator.rs`, `child.rs`, `settings.rs`, `engine_settings.rs`, `labels.rs`, `app.rs`, `panels.rs`, `sample_data.rs`, `command.rs` |

**Les fichiers de `t3dd_controls`.** Ce lot touche, par exception, des fichiers de la crate des composants (`widgets.rs`, `widgets/{panel_head.rs, segmented.rs (neuf), choice.rs, property.rs, tests.rs}`, `theme.rs`, `settings.rs`) : la consigne du conducteur du 2026-12-14 les lui donne, pour que le calibreur ne dessine rien à la main (DEC-265) sans attendre un lot de l'agent des composants.

*La référence, lue le 2026-12-14 :* l'éditeur web, `src/components/ViewSwitch/ViewSwitch.tsx` (l'auge `bg-panel border rounded-md p-0.5 gap-0.5`, les segments `h-control rounded-sm px-3 text-xs`, le choisi `bg-accent text-accent-content`, les autres `text-muted hover:text-text`) ; ses jetons, `docs/references/trillion3d-interface.md` (rayons 4 et 6).

*Les sources du parcours au clavier, lues le 2026-12-14 (DEC-313) :*
- WAI-ARIA Authoring Practices Guide, *Tabs Pattern* (https://www.w3.org/WAI/ARIA/apg/patterns/tabs/), « Keyboard Interaction » : dans une liste d'onglets horizontale, Flèche gauche va à l'onglet précédent, et du premier au dernier ; Flèche droite au suivant, et du dernier au premier ; Début et Fin (facultatifs) au premier et au dernier. C'est le motif que le `ViewSwitch` du web suit (`role="tablist"`).
- WAI-ARIA Authoring Practices Guide, *Radio Group Pattern* (https://www.w3.org/WAI/ARIA/apg/patterns/radio/) : les flèches passent au bouton suivant ou précédent et le cochent, du dernier au premier et retour. Un segment choisi par une flèche est donc choisi aussitôt, comme ici.
- Apple, *Human Interface Guidelines*, « Segmented controls » (https://developer.apple.com/design/human-interface-guidelines/segmented-controls) : un choix unique parmi des options proches qui touchent une vue ; pas plus de cinq à sept segments dans une interface large (les dispositions en ont cinq) ; des segments de largeur égale y sont l'usage : ici, comme au web, chacun prend la largeur de ses mots, pour que les cinq tiennent dans une barre étroite.

### Amendement 25 (2026-12-14 ; **Validé par la session des doublons le 2026-12-14, pendant l'absence du mainteneur (DEC-090, DEC-233) : relecture complète en 3 tours, conformité ; à confirmer par le mainteneur à son retour.** ; écrit par l'implémenteur de `lot/doublons-44-restes`, parti de `develop` à `0420b3821`, pour la chasse aux doublons, après le premier tour de sa relecture complète (décisions de l'agent qui conduit, DEC-090) ; numéro vérifié libre le 2026-12-14 sur `develop` et sur toutes les branches locales (24 le plus haut, sur `lot/calibreur-apercu`) ; jumeau de `core.md` amendement 91 ; **aucune promesse retirée** (DEC-264), aucun réglage, code d'erreur, commande ni dépendance neufs, aucun `unsafe`)

| # | Changement | Section |
|---|------------|---------|
| 1 | **`t3dd_controls::MODULE_NAME`** (public, `controls`), comme les autres crates de module : le nom sous lequel ses essais gèlent ses ensembles de réglages (`module_tests.rs`, `settings_tests.rs`) et que l'éditeur met en vigueur. La liste des modules que l'éditeur met en vigueur (`engine_settings.rs`, `APPLIED_MODULES`) prend aussi `SETTING_MODULE`, `TASK_MODULE`, `EDITOR_MODULE` et `t3dd_engine::settings::FACADE_MODULE`, rendu public pour elle (repris après le deuxième tour de la relecture) ; reste écrit `system_ui`, dont la crate de l'éditeur (`config.rs`, modifié par `lot/calibreur-apercu`) sera reprise dans un lot à part. Le répertoire généré d'`examples/p1-simulation` (`engine_modules.rs`, `@generated` par `project.module.generate`) écrit `controls` depuis le manifeste de la crate, sa déclaration : le jeu ne dépend pas de `t3dd_controls`, et le fichier ne se modifie pas à la main | §14 |
| 2 | **Ce qui change de visible** : rien. **Coût** : aucun | — |

Le statut et le bloc « Validation » ne changent pas.

## 16. Validation

> Réservé au mainteneur. Un agent ne remplit jamais ce bloc.

- Statut : VALIDÉ
- Date : 2026-12-05
- Décision et remarques : validé par le mainteneur, questionnaire du 2026-12-05 (DEC-289) ; lignes écrites à sa demande par l'agent qui conduit, comme pour les designs de P1 (DEC-225).
