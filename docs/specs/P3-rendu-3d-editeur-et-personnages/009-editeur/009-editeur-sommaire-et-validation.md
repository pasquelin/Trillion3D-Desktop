# Design — L'éditeur du moteur, d'après celui qui existe

| | |
|---|---|
| **Chantier** | P3b (l'éditeur entre dans `develop` dès sa validation, avant la porte de P2, par la décision du 2026-12-03 ; ce qui grandit ensuite suit P3b) |
| **Statut** | **VALIDÉ** le 2026-12-05 par le mainteneur (DEC-289) |
| **Validation par le mainteneur** | **Réponse du mainteneur au questionnaire du 2026-12-03** : « Je valide (Recommandé) » ; et pour les bulles d'aide sous Mac : « Les garder en attendant (Recommandé) » (versé au §13.4 et au lot E2 le 2026-12-03). Le bloc « Validation » du §16 reste à remplir par lui (règle : un agent ne l'écrit jamais). |
| **Date** | 2026-12-03 ; repris le même jour après sa conformité (2 bloquants, 20 majeurs, 10 mineurs, tous versés) ; accordé le même jour avec `docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/001-editeur-reglages-sommaire-et-validation.md` après sa seconde conformité (4 majeurs, 3 mineurs, tous versés) |
| **Specs d'entrée** | les exigences de l'éditeur (§2) ; à connaître : `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` |
| **Références** | la charte d'interface (ses valeurs sont des défauts) ; les techniques de l'éditeur (verrouillées, DEC-150) ; les écarts voulus au web (liste refaite depuis les specs : [§8, « Écarts voulus avec l'éditeur web »](009-editeur-sommaire-et-validation.md#écarts-voulus-avec-léditeur-web) ; le texte d'origine est perdu) ; les défauts vus par le mainteneur (le compte rendu n'est pas dans le dépôt) |
| **Décisions qui l'encadrent** | la décision du 2026-12-03 (ci-dessous) ; DEC-040, DEC-063, DEC-081, DEC-101, DEC-236, DEC-258, DEC-260, DEC-264, DEC-265, DEC-266, DEC-272, DEC-275, DEC-276, DEC-277, DEC-279 à DEC-285 |
| **Crates concernées** | `t3dd_controls` (neuve, couche 4 : les composants), `t3dd_editor` (couche 5 : l'éditeur, bibliothèque et programme `t3dd-editor`) |
| **Designs dont celui-ci dépend** | validés : `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`, `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`, `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` ; en brouillon : `docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/039-interface-en-jeu-sommaire-et-validation.md` (`t3dd_ui`), `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/001-mires-sommaire-et-validation.md` (décision intégrée 1, le calibreur), `docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/001-editeur-reglages-sommaire-et-validation.md` (la fenêtre Réglages du moteur dans l'éditeur, §3.7 ; ses lots dans la file du §14.2) |
| **Code d'où il part** | `examples/p2-apercu`, branche `apercu/relecture`, tête `41b918d7` (2026-12-03) : 106 fichiers, 92 196 lignes, 627 essais (`#[test]`) ; la branche avance (la partie 3 de la relecture, la reprise du plein écran) : les chiffres sont ceux de cette tête |

**La décision du mainteneur** (questionnaire du 2026-12-03, ses mots) : « on le jete pas on a travailler
dessus et il est en review logiquement on a remplacé l'etat apercu par l'editeur directement et sont
design, fini le moteur et place les mires apres (au plus vite) du moins la base du moteur, on fera les
modules ensuite step by step », puis « Oui, mets le plan à jour », puis « vire les spec de l'apercu vu
qu'on a remplacé l'apercu directement par l'interface editor ». Ce design décrit donc **l'éditeur tel
qu'il est**, dit section par section ce qui suit la spec et ce qui ne la suit pas encore, et ordonne ce
qui reste en petits pas. Il ne réécrit pas l'éditeur.


## Parties du document

Le texte de ce design est rangé en parties ; cet index garde le titre, la table, les sections tenues par les contrôles (§7, §8, §16, Statut) et, pour chaque section déplacée, son titre avec le lien vers sa partie.

| Partie | Lignes | Contenu |
|---|---|---|
| [010-editeur-architecture.md](010-editeur-architecture.md) | 422 | 3. Architecture … 3.16 Table des chemins (DEC-142, DEC-148) |
| [011-editeur-surface-de-commande.md](011-editeur-surface-de-commande.md) | 175 | 9. Surface de commande … Dans l'éditeur |
| [012-editeur-ecarts-risques-et-questions.md](012-editeur-ecarts-risques-et-questions.md) | 128 | 13. Écarts, risques, questions ouvertes … 13.5 Ce que ce design demande aux autres designs |
| [013-editeur-decoupage-en-lots.md](013-editeur-decoupage-en-lots.md) | 154 | 14. Découpage en lots … 14.2 Ensuite, un pas à la fois ; l'ordre de la file pour L1 |
| [014-editeur-gestes-commandes-et-menus.md](014-editeur-gestes-commandes-et-menus.md) | 506 | Gestes sans commande, pas 1b, pas 2, pas 3, pas 4b |
| [015-editeur-composants-et-aides-d-essai.md](015-editeur-composants-et-aides-d-essai.md) | 454 | Composants de `t3dd_controls`, aides d'essai, tables écrites une fois |
| [016-editeur-boucle-d-image-et-presentation.md](016-editeur-boucle-d-image-et-presentation.md) | 217 | File occupée, première image, rectangles changés (pas 1), grille du sol |
| [017-editeur-reglages-du-moteur-et-aides-de-ligne.md](017-editeur-reglages-du-moteur-et-aides-de-ligne.md) | 249 | Réglages de l'éditeur (lot E2), une ligne par réglage, aides de ligne, page « Développement » |
| [018-editeur-calibreur-et-document-de-scene.md](018-editeur-calibreur-et-document-de-scene.md) | 79 | Calibreur (temps 0, 1, 2) et document de scène |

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
   les règles du dépôt exigent à l'entrée et qui ne changent rien à l'écran : les noms du code
   qui ne suivent pas nos règles remplacés par les nôtres, aucune valeur laissée en dur, les composants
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
   rendu du moteur quand il existe. Les lots de la fenêtre Réglages (`docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/001-editeur-reglages-sommaire-et-validation.md`) et ceux du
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
sont à renommer (« Acteur », « Journal de sortie »…) : ils restent ceux de l'éditeur web tant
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
  (`011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` 16.16 (c), accord du 2026-12-03), la reprise de la part éditeur du calibreur
  (`011-affichage-a-l-ecran-et-latence`, temps 0 à 4), l'ouverture de ses commandes au terminal, à MCP et à UTCP
  (règle 09), et le lot de sa mire `editor-cadence` (`011-affichage-a-l-ecran-et-latence/001-mires-sommaire-et-validation.md` §3.5, §3.11).

**Non-objectifs.** Le mode Jouer et son processus enfant (P8, la spec du mode Play (à écrire)) ; les éditeurs spécialisés
et le navigateur d'assets complet (P4, P8, la spec de l'éditeur complet (à écrire)) ; le système d'interface lui-même
(`docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/039-interface-en-jeu-sommaire-et-validation.md`) ; le rendu de la vue 3D (`docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/001-renderer-sommaire-et-validation.md`, P3) ; la fenêtre et l'affichage du moteur
(`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md`, `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`, déjà validés). Les manipulateurs, la sélection par la carte graphique,
l'inspecteur tiré de la réflexion et le document de scène sont les pas de P3b (§14.2, pas 9 à 12), qui
seront écrits en détail dans le texte de ce design quand le rendu existera.

**Ce que l'éditeur apporte.**

| Ce que l'éditeur apporte | Risque ou exigence visé | Mesure qui le montrera |
|------------------------------|-------------------------------------|------------------------|
| Au repos, **aucune image et aucun réveil** : ni parcours d'interface, ni dessin, ni tick de monde | EDT-R5 (un tick d'éditeur qui travaille sans rien à faire) | essai `at_rest_no_image_is_asked` (existe) ; banc `bench/editeur-au-repos` (C-5) : temps processeur et réveils sur 60 s, seuil 0 image et au plus 1 réveil par période du compteur |
| Une vue 3D qui bouge **ne repeint aucun panneau** : seule la vue et les deux bandes du compteur changent dans l'image | EDT-R3 (une vue temps réel fait repeindre toute l'interface) | essai `hovers_of_the_interface_alone_never_show_a_rate_and_a_rest_before_an_image_is_not_its_time` (`readout.rs`) et la mesure de la part « interface » d'une image de vue (§12) ; banc `bench/editeur-vue-3d` |
| **Toute action est une commande** nommée, avec arguments et réponse, jouée par le registre du moteur ; l'interface n'est qu'un client (tenu au pas 2 : les gestes encore sans commande sont listés au §9) | EDT-R12 (des commandes d'interface sans nom ni argument), EDT-R13 | essai `every_gesture_of_the_self_test_is_a_command_in_the_calls_log` (pas 2) ; test de parité (C-8, T-PIL-3) à l'ouverture du lien (§14.2, pas 3) |
| Une alerte **n'arrête ni la boucle ni les images** : elle est une feuille du système qui répond plus tard | EDT-R24 (une modale qui arrête le moteur) | essai : images présentées pendant une alerte ouverte (`asks.rs`, §12) |
| La fenêtre de l'éditeur **tient la cadence de l'écran en plein écran** (4112×2658 pixels ici), vue 3D en mouvement | règle d'or du mainteneur (DEC-285) ; C-10 pour la part de l'éditeur | la règle de C-6 sur 10 s de caméra tirée, en plein écran : écart-type du temps entre deux images présentées < 0,5 ms ; 1 % les plus lents ≥ 90 % de la moyenne ; et aucun écart au-delà de 1,5 période ; mesurée au pas 1 par `--spin` et le journal des images, puis jugée par la mire `editor-cadence` (`011-affichage-a-l-ecran-et-latence/001-mires-sommaire-et-validation.md` §3.5) au pas 3b |

**C-10 et C-11.** L'éditeur ne rend pas lui-même l'image du monde (le rendu du moteur la rendra) ; sa part
de C-10 est de **ne rien coûter à la vue** : une fois la vue sur le rendu du moteur, la même scène rendue
seule puis dans l'éditeur ne diffère que dans le bruit de mesure (DEC-039, banc `bench/editeur-vue-3d`).
Sa part de C-11 : la vue montre l'image du rendu **à la définition de l'écran**, sans réduction propre à
l'éditeur, et l'interface est composée à la définition de l'écran, sans flou ; la grille du sol est lissée
et sans moiré (DEC-284 ; essai `the_floor_draws_no_line_finer_than_the_step_of_the_grid`) ;
les captures se jugent au pas 10.

## 2. Exigences reprises des specs

Légende : **suivi** (le code le tient) · **en partie** · **pas encore** (le lot qui le livre).

| Exigence | Ce que fait l'éditeur aujourd'hui | État | Section ou lot |
|----------|-----------------------------------|:---:|----------------|
| EX-1 Jouer dans un processus séparé | rien ne se joue encore | pas encore | P8, la spec du mode Play (à écrire) ; le calibreur lance déjà ses mires dans un programme à part (§3.12) |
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
| EX-15, EX-16 en-tête et boutons du système | barre de titre du système, ses trois boutons placés sur la ligne de notre en-tête par le module `system_ui` | suivi sous macOS | §3.3 ; pas 8a (spec 357) |
| EX-17 menus du système | barre de menus du système (`muda`), une seule table | suivi | §3.3 |
| EX-18, EX-19 ce qui s'ouvre par-dessus | toujours une fenêtre du système sans cadre, faite une fois et gardée ; fermée par Échap, clic ailleurs, perte d'activation ; mais le menu du clic droit est le nôtre, pas celui du système (DEC-275 (1)) | en partie | §3.3 ; pas 8b (le menu du clic droit du système) |
| EX-20 alertes, fichiers, notifications du système | alertes et boîtes de fichiers du système (`system_ui`) ; pas encore de notification | en partie | pas 8b (notifications) |
| EX-21 une modale n'arrête rien | les alertes répondent plus tard, les images continuent | suivi | §3.3 |
| EX-22 position, taille, écran retenus | la disposition des panneaux est retenue ; pas la place des fenêtres ni leur écran | en partie | pas 5 |
| EX-23 l'échelle suit l'écran | une densité par écran, fenêtres détachées comprises (`densities.rs`) | suivi | §3.8 |
| EX-24 rien en dur | valeurs en constantes nommées, en nombres dans les expressions et en arguments | pas encore | lots E1 et E2 (déclarées à l'entrée, §9 « Réglages ») ; la disposition au pas 5 |
| EX-25 fenêtres par commande | ouvrir, fermer, placer (`preview.window.set`, `preview.panel.*`) ; pas de liste | en partie | pas 3 |
| EX-26 Wayland | sans objet ici (macOS seul aujourd'hui) | pas encore | pas 8 et 9 (Linux) |
| EX-27 point et virgule décimaux | le signe des formats régionaux du système, et le point toujours ; jamais le signe de la langue de la fenêtre : une fenêtre en français sur une région qui écrit le point montre « 1.0 Gio » (précision du lot `issues-controle-github`, demande 120 : les essais de l'éditeur fixent la virgule, quelle que soit la région de la machine) | suivi | `widgets/number.rs`, `labels.rs` |
| EX-28 expressions et affectations | `2*3`, `+=5` ; lettres et espaces refusés à la frappe, donc pas de racine | en partie | pas 5 (la racine tapée) |
| EX-29 quitter valide, Échap abandonne partout | suivi dans tous les champs | suivi | `widgets/edit.rs` |
| EX-30 grille de vignettes au clavier | grille de tuiles des modèles et du navigateur | suivi | `widgets/tile.rs` |
| EX-31 liste déroulante | se ferme au clic sur son bouton sans changer la valeur ; molette sans effet fermée | suivi | `widgets/select.rs` |
| EX-32 capture d'un raccourci | toute touche, Échap compris ; conflit signalé avec remplacement accordé (l'avertissement et son bouton sont amenés entiers dans la vue) ; **sauf une direction du vol, qui ne prend qu'une touche seule** (une lettre qui a une majuscule, ou une touche nommée : flèche, Espace), refusée à la page, par `editor.shortcut.set` et à la lecture du fichier (décision intégrée 1, point 2) | en partie | `widgets/capture.rs` ; la touche seule levée au pas 2 ; le refus de ⌘, Contrôle et de la touche d'accélération reste, au mainteneur (§13.4) |
| EX-33 sélecteur de couleur | fenêtre du système non modale, valeur en direct, un pas d'annulation | suivi | `picker.rs` |
| EX-34 onglets trop nombreux | règle écrite dans le composant des onglets | suivi | `widgets/tabs.rs` |
| EX-35 à EX-37 document principal, onglets, documents d'un autre genre | onglets de documents, accueil sans document (DEC-283) ; aucun document réel | en partie | P3b (document de scène), P4 |
| EX-38, EX-39 alertes et focus | l'alerte du système (Entrée ne valide jamais ce qui perd du travail) ; le focus revient | suivi | `asks.rs` |
| EX-40 région de l'éditeur | la région du système lue au lancement ; pas encore un réglage | en partie | pas 5 |
| EX-41 remplacement d'un raccourci | par emplacement | suivi | `widgets/capture.rs` |

**Les questions de la spec.** Q-1, Q-13 : le jeu enfant et son protocole sont à la spec du mode Play (à écrire) (P8) ; le
calibreur en donne le premier usage (un programme à part piloté par le lien, `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/007-mires-calibreur-dans-l-editeur.md` §3.14.2 D). Q-2 à
Q-5, Q-10 : à `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` (§3.8, la classe d'effet et l'inverse déclarés par commande, l'historique
par document) ; l'éditeur y passe au pas 6 ; la sélection et la disposition sont des données d'éditeur,
jamais de document, et ne s'annulent pas (elles passent pourtant par des commandes, pas 2). Q-6, Q-7 : aujourd'hui une couche repeinte entière quand un
panneau change, la vue à part (§3.9) ; au pas 1, par panneau ; avec `t3dd_ui`, par élément (§3.11). Q-8 :
§3.10. Q-9 : sur le processeur aujourd'hui ; par la carte, lu sans attente, en P3b (T-EDI-7). Q-11 : une
seule table (`shell::MENUS`) nourrit les menus du système, les raccourcis et la bulle ; elle devient une
donnée de commandes au pas 2. Q-12 : la disposition dans un fichier de l'utilisateur aujourd'hui ; au
pas 5, des réglages de l'éditeur écrits **en Global** par défaut (choix du mainteneur du 2026-12-03,
`001-editeur-reglages-sommaire-et-validation.md` §3.4 ; la source `all_projects`), un projet pouvant en changer un pour lui dans le
fichier du joueur de ce projet (T-EDI-6). Q-14, Q-15 : P4, P8. Q-16, Q-17 : `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` 15 et
16 (le pont place les boutons ; les menus du système partout). Q-18 : une fenêtre par sorte de surface,
faite une fois et gardée (§3.3). Q-19 : sans objet dans l'éditeur (pas de plein écran exclusif) ; à
`docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/039-interface-en-jeu-sommaire-et-validation.md` pour un jeu. Q-20 : §3.3. Q-21, Q-22, Q-25 : pas 5 et 8 (place des fenêtres par
identité d'écran, `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md`). Q-23 : pas 5. Q-24 : pas de glisser vers l'extérieur avant P4. Q-26 :
refus à la frappe, sans message, la valeur d'avant revient (DEC-277). Q-28 à Q-36 :
tranchées par la logique d'usage (DEC-277), dans les composants cités au tableau ci-dessus.

**Le brief de P3b** (« Surface de commande minimale », « Terminé quand ») : ce qui est là (les vues
s'ouvrent, la caméra se place, l'image se capture : `--snapshot`) et ce qui manque (scènes, entités,
propriétés par réflexion, transactions, session rejouable) est réparti dans les pas du §14.2.

## 3. Architecture
[010-editeur-architecture.md](010-editeur-architecture.md)
### 3.1 Ce qui existe, en chiffres (tête `41b918d7`)
[010-editeur-architecture.md](010-editeur-architecture.md)
### 3.2 Où il vit une fois fusionné
[010-editeur-architecture.md](010-editeur-architecture.md)
### 3.3 Les fenêtres, telles qu'elles sont (DEC-275)
[010-editeur-architecture.md](010-editeur-architecture.md)
### 3.4 La disposition (`editor.rs`, `layout.rs`, charte §1.3, brief P3b « La gestion des panneaux »)
[010-editeur-architecture.md](010-editeur-architecture.md)
### 3.5 Les composants (`t3dd_controls`, DEC-265)
[010-editeur-architecture.md](010-editeur-architecture.md)
### 3.6 Les commandes et la session (`command.rs`, `session.rs`, `history.rs`)
[010-editeur-architecture.md](010-editeur-architecture.md)
### 3.7 Les réglages (`config.rs`, `engine_settings.rs`, `sample_data.rs`)
[010-editeur-architecture.md](010-editeur-architecture.md)
### 3.8 Le texte, les mots, les langues (`text/`, `labels.rs`, `densities.rs`)
[010-editeur-architecture.md](010-editeur-architecture.md)
### 3.9 Le rendu de son interface (`app.rs`, `canvas.rs`, `presenter.rs`)
[010-editeur-architecture.md](010-editeur-architecture.md)
### 3.10 La vue 3D : aujourd'hui, et son branchement sur le rendu du moteur
[010-editeur-architecture.md](010-editeur-architecture.md)
### 3.11 Le rapport entre ses composants et `t3dd_ui` : tranché
[010-editeur-architecture.md](010-editeur-architecture.md)
### 3.12 Les mires dans l'éditeur
[010-editeur-architecture.md](010-editeur-architecture.md)
### 3.13 Sujet par sujet : suivi, pas encore
[010-editeur-architecture.md](010-editeur-architecture.md)
### 3.14 Module au choix ou socle (DEC-101)
[010-editeur-architecture.md](010-editeur-architecture.md)
### 3.15 Très petite et très grosse machine (DEC-105, DEC-141, DEC-148)
[010-editeur-architecture.md](010-editeur-architecture.md)
### 3.16 Table des chemins (DEC-142, DEC-148)
[010-editeur-architecture.md](010-editeur-architecture.md)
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
- **Les bandes de la vue** sont des tâches de l'ordonnanceur de l'hôte, une par fil qui aide
  (`editor.view.threads_most`), dans la bande des images. Chaque bande a ses tampons, donnés et rendus
  par une file bornée ; aucun verrou. Le fil principal dessine aussi : il n'attend que les bandes déjà
  commencées. Sans hôte, ou si l'ordonnanceur s'arrête, des fils de l'éditeur (`view-band-N`) aident à la
  place ; ils dorment entre deux images.
- **Une tâche de l'ordonnanceur de l'hôte fait un monde** (la nuée) hors des images ; la boucle le prend à
  son tour. Sans hôte, ou si la tâche est refusée, un fil nommé fait ce travail.
- **Le fil du journal des événements** (`--events-log`) écrit et vide chaque ligne : la boucle n'attend
  jamais le disque.
- **Les fils des deux sorties** (`errors-out` pour la sortie d'erreur, `lines-out` pour la sortie
  standard, `lines_out.rs`) écrivent chaque ligne dite par l'éditeur de son lancement à sa fermeture
  (`t3dd_base::hold_errors`, `hold_output`) : ni une image ni la fermeture n'attendent celui qui lit une
  sortie. Une sortie fermée perd les lignes, l'éditeur continue. À la fermeture, l'éditeur attend chaque fil
  jusqu'à la limite du journal des événements, et une seconde au moins, puis finit : la ligne
  qui dit ce journal incomplet a le temps de s'écrire, même quand l'attente du disque est à zéro.
- **Un fil par lecture de dossier** (la boîte de choix d'un dossier, `editor_windows.rs`, fil nommé
  `READER_THREAD`) lit le disque hors de la boucle, un seul à la fois.
- **Un fil par lancement d'une image d'essai** (`t3dd-test-image`, `child.rs`) fait le dossier du lancement, lance le programme `p2-image-d-essai`, attend sa fin par la fin de sa sortie standard, le récolte, puis lit, décode et met à l'échelle son image : la boucle ne lance jamais un processus et n'attend jamais un enfant. **Il reste un fil dédié au pas 8**, jamais une tâche de l'ordonnanceur : il passe sa vie dans l'attente d'un processus du système (une lecture bloquante jusqu'à la fin de l'enfant, puis `wait`), qu'une tâche ne doit jamais faire (elle prendrait un ouvrier de l'ordonnanceur pour toute la vie du programme) ; c'est la même raison que le fil du journal. Le décodage, lui, pourra passer en tâche au pas 8, une fois l'image lue.
- **Un fil prépare l'ouverture** (`opening`, `opening.rs`). Il lit les polices, prépare le texte à la densité de la fenêtre et fait la couche et l'image composée à sa taille, pendant que la fenêtre, l'appareil, la surface et la session s'ouvrent. Il est joint avant la première image et ne vit que pendant l'ouverture. Ce fil dédié, court, reste un fil : l'ordonnanceur n'existe pas encore à ce moment.
- **Une tâche de l'ordonnanceur lâche l'ancien monde** de la nuée hors des images (sans hôte, ou si la tâche
  est refusée, le fil nommé `world-ender`), pour que sa
  libération ne tombe jamais dans une image.
- **Le fil de l'hôte du moteur** (dès L1 d'`001-editeur-reglages-sommaire-et-validation.md`, §3.2 de ce design-là) : l'éditeur
  porte l'hôte du moteur, dont la boucle de service tourne sur le fil qui l'appelle
  (`serve_without_track`) ; l'éditeur crée donc ce fil, nommé, avant que l'ordonnanceur de l'hôte
  n'existe. Il part quand la façade sait ouvrir sa boucle de service sur un fil dédié de son propre
  ordonnanceur et rendre la main (demande H d'`docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/001-editeur-reglages-sommaire-et-validation.md` à `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, §13.5).
- **Les trois fils du transport d'un fournisseur de commandes externe** (`provider-transport`, `provider-wait`, `provider-read`, de la crate `t3dd_process_transport`, `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` l'ancien texte `072-le-transport-d-un-fournisseur-de-commandes-par-processus` (archive), point 10) : dans tout éditeur qui fédère un outil — la construction `dev-tools` pour le fournisseur `dev` (L3c), **et tout éditeur, livré compris**, dès le lot de la fenêtre des modules pour le fournisseur `t3dd` (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/003-commandes-architecture.md` §3.2.2) —, un jeu de trois fils par fournisseur déclaré. **Ils ne naissent qu'au premier appel d'une commande du fournisseur**, d'où qu'il vienne (la page, le terminal, un agent), jamais au démarrage de l'éditeur ni à l'ouverture de la fenêtre Réglages, et vivent jusqu'à `command.provider.disable` ou l'arrêt de l'hôte ; au repos, ils dorment sur une attente du système, sans réveil (D16). Sous Windows, un fil de lecture peut être **laissé** finir seul quand un programme hors de la tâche retient la sortie d'erreur d'un appel : au plus un fil laissé par transport, et **jamais deux fils de lecture vivants à la fois** ; tant qu'il vit, le transport ne lance plus d'appel (chacun répond `Failed`, sa raison dite), et à sa fin il redevient le fil de lecture (`001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` l'ancien texte `072-le-transport-d-un-fournisseur-de-commandes-par-processus` (archive), point 8) : un transport tient donc toujours trois fils au plus.
- **Ces fils sont des fils dédiés, listés ici** (règle 07, « Concurrence ») : celui qui fait un monde,
  celui qui lâche l'ancien, ceux des lectures de dossier et de projet et les bandes sont des tâches de
  l'ordonnanceur (pas 8, fait) ; un fil les remplace seulement sans hôte ou si l'ordonnanceur refuse ;
  restent aussi des fils dédiés, car chacun attend le disque ou l'écran : celui qui lit et écrit les
  scènes, celui qui écrit les préférences et les copies de secours, celui qui remet les images à
  l'écran, et celui qui borne la fin du moteur (`t3dd-editor-last-wait`) ; le fil du journal
  et celui de la sortie d'erreur restent des fils dédiés (une écriture qui peut attendre, jamais une tâche de l'ordonnanceur) ;
  le fil de l'hôte reste jusqu'à la demande H tenue ; les trois fils du transport restent des fils dédiés, jamais des tâches de l'ordonnanceur : ils attendent un processus enfant, des minutes pour un `cargo` qui construit, et ne doivent tenir aucune place de service (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md` §3.7.1, décision intégrée 87 point B13) ; le fil d'une image d'essai reste un fil dédié (voir sa puce).
- **Ce qui ne tourne pas encore sur le moteur** : le conducteur d'images (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`), la présentation du moteur
  (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md`). Les bandes sont sur l'ordonnanceur (pas 8) ; la boucle passe au conducteur et au fil
  de présentation de `011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` §3.13 au pas 8 et 9 (c'est là qu'une image n'attend plus le système
  sur le fil de la fenêtre, l'écart du 2026-12-01 vers 9 h 30 dans `docs/specs/A-FAIRE-DANS-L-ORDRE.md`).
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
  séance, par une demande à `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` (§13.5) ; l'essai `a_camera_drag_allocates_nothing_per_image`
  le prouve (dix secondes de caméra tirée, zéro allocation après la première image du geste), et
  `a_settings_drag_allocates_nothing_per_value` (`docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/001-editeur-reglages-sommaire-et-validation.md` §6) de même pour un curseur de la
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
| D6 | sans objet | aucun pipeline de la carte aujourd'hui | au pas 9 et 10 : `docs/specs/P3-rendu-3d-editeur-et-personnages/013-shaders-et-pipelines/001-shaders-et-pipelines-sommaire-et-validation.md` |
| D7 | oui | l'interface ne fait aucun appel de dessin par élément : une image entière par fenêtre, une copie | au passage à `t3dd_ui` : instances en peu de lots |
| D8 | sans objet | aucune ressource de la carte gérée ici hors du pont | au pas 9 : `docs/specs/P3-rendu-3d-editeur-et-personnages/012-graphe-de-rendu/001-render-graph-sommaire-et-validation.md` |
| D9 | sans objet | aucun script | — |
| D10 | oui | deux crates, la seconde seule recompilée quand un panneau change | C-1 mesuré au lot d'entrée (§12) |
| D11 | oui | les mires tournent dans leur propre programme (calibreur) ; le jeu, en P8 | `no_child_outlives_the_editor` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/001-mires-sommaire-et-validation.md` A1.12) |
| D12 | sans objet | — | — |
| D13 | oui | aucun chargement bloquant pendant une image : la disposition est lue avant la première image, le monde fait sur un fil | essai : `at_rest_no_image_is_asked` et le journal des images |
| D14 | oui | petites API sans générique (§3.2) ; composants à part | `dev.crate_graph.check` ; C-1 |
| D15 | oui | rien n'attend la carte ; une image non prise est représentée, jamais recomposée ; l'image de l'écran est la mesure | la mesure de cadence du pas 1 (`--spin`, journal des images) ; la mire `editor-cadence` (pas 3b) |
| D16 | oui | au repos rien ; une vue qui bouge ne repeint aucun panneau ; un survol ne redessine pas la vue | `at_rest_no_image_is_asked`, `a_click_on_the_interface_draws_no_view_and_a_turn_of_the_camera_draws_it`, `bench/editeur-au-repos` |

**Risques propres à l'éditeur.**

| Risque | Réponse | Vérification |
|--------|---------|--------------|
| EDT-R1, R2, R10 | le jeu en processus enfant (P8) ; les mires déjà ainsi | `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/001-mires-sommaire-et-validation.md` A1.12 |
| EDT-R3 | la vue ne réveille pas les panneaux (§3.9) | §12, part « interface » d'une image de vue |
| EDT-R4, R5 | aucun sondage, aucun tick au repos | `at_rest_no_image_is_asked` |
| EDT-R6 | valeurs typées, jamais du texte | essais des champs |
| EDT-R7, R8, R9 | pas 6 (transactions par différences de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`) | essais de `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §3.8 |
| EDT-R11 | pas d'attente de la carte au clic | essai de sélection |
| EDT-R12, R13 | toute action est une commande (les gestes encore sans commande en reçoivent une au pas 2) | `every_gesture_of_the_self_test_is_a_command_in_the_calls_log` (pas 2) ; parité (pas 3) |
| EDT-R14, R17 | aucune boîte de son propre chef | revue de `asks.rs` |
| EDT-R15, R16 | aucun monde courant global : la session est passée à chaque commande | revue |
| EDT-R18, R19 | boutons et barre du système ; une seule façon de déplacer (le système) | `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` 15, 16 |
| EDT-R20 | aucune attente dans le redimensionnement | journal des événements |
| EDT-R21 | une fenêtre par sorte de surface, gardée | `a_list_opened_again_allocates_nothing` et ses pareils |
| EDT-R22, R23 | alertes et boîtes du système ; notifications du système au pas 8b | essais de `011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` 14.6 et 14.7 au pas 8b |
| EDT-R24 | l'alerte n'arrête rien | essai du §12 |
| EDT-R25 | disposition écrite à chaque changement ; place des fenêtres au pas 5 | — |
| EDT-R26, R27 | Linux et Wayland aux pas 8 et 9 | — |
| EDT-R28 | toutes ces valeurs deviennent des réglages déclarés à l'entrée (E1, E2) ; la disposition et la place des fenêtres au pas 5 | `hardcoded`, `settings-coverage` (C-9) |
| EDT-R29 | une densité par écran, sans arrondi | `densities.rs` |
| EDT-R30 | mots de nos alertes dans les quinze langues | `labels.rs` |
| EDT-R31, R32 | P4 (glisser vers l'extérieur) ; sans objet (pas de couche dans l'éditeur) | — |
| EDT-R33 à R40 | la logique d'usage (DEC-277), dans les composants (tableau du §2) | essais des composants |

## 8. Techniques appliquées

| Technique | Niveau | Appliquée ici ? | Comment | Statut sur la machine de mesure |
|-----------|:---:|:---:|---------|------------------------------------|
| T-GPU-4 | MUST | oui | un seul appareil ouvert pour toutes les fenêtres (`Gpu`) ; la vue sur ce même appareil (§3.10) | mesuré ici |
| T-GPU-2 | MUST | plus tard (pas 9) — **écart déclaré** | aujourd'hui le chemin Metal 3 forcé par l'éditeur (`presenter.rs` : une faute connue du pont sous Metal 4, corrigée ailleurs) ; au pas 9, le chemin de `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` (Metal 4 en voie principale, Metal 3 en plancher ; Vulkan 1.3 ; D3D12) | mesuré ici (Metal 3) ; le reste conçu |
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
| Interface entièrement sur la carte à 120 images par seconde, primitives faites pour l'interface (GPUI de Zed) ; la cadence de l'écran de macOS ne tient que si une image est présentée à chaque période | [zed.dev/blog/videogame](https://zed.dev/blog/videogame), [zed.dev/blog/120fps](https://zed.dev/blog/120fps) (2023) | confirme la direction de `t3dd_ui_draw` ; **nous ne redessinons pas au repos**, même pour tenir la cadence : à vérifier sur notre machine que l'écran ne baisse pas sa cadence entre deux images demandées | oui (passage à `t3dd_ui`) ; la vérification au pas 1 | journal des images du pas 1 |
| Une région de changements bornée en rectangles, la paire réunie qui ajoute le moins de pixels au-delà de la borne | [Slint, `partial_renderer.rs`, `DirtyRegion::add_box`](https://docs.rs/crate/i-slint-core/latest/source/partial_renderer.rs) (lu le 2026-12-11) ; [wlroots, `wlr_damage_ring.c`](https://gitlab.freedesktop.org/wlroots/wlroots) (lu le 2026-12-11) | deux changements éloignés envoient deux rectangles, jamais presque tout l'écran | oui (pas 1, décision intégrée 11) | `bench/editeur-interface-locale` |
| L'âge d'un tampon : réparer une image gardée par les régions changées depuis qu'elle l'a été | [Khronos, `EGL_EXT_buffer_age`](https://registry.khronos.org/EGL/extensions/EXT/EGL_EXT_buffer_age.txt) (lu le 2026-12-11) | n'envoyer que ce que l'image de sortie ne tient pas encore | oui (pas 1, le registre des images) | `bench/editeur-interface-locale` |
| Rendu partiel sous Metal : le rectangle changé rendu à part, copié par la carte dans l'image de l'écran | [Flutter Impeller, `surface_mtl.mm`](https://github.com/flutter/flutter) (lu le 2026-12-11) | confirme la copie par la carte des seuls rectangles | oui (pas 1) | `bench/editeur-interface-locale` |
| Une couche gardée réduit fortement un écran immobile redessiné (une branche de GPUI annonce 3,31 ms → 0,19 ms pour 60 panneaux) | [gpui-fast](https://raw.githubusercontent.com/longbridge/gpui-fast/main/README.md) (chiffres de l'auteur, non vérifiés) | confirme la couche gardée et la repeinte par panneau | oui (pas 1 : par panneau) | `bench/editeur-interface-locale` |
| Éditeur redessiné seulement quand quelque chose change, mode continu en réglage | règle à nous | déjà fait ; le réglage « mise à jour continue » reste en mode de mesure seulement (`--spin`) | déjà fait | `at_rest_no_image_is_asked` |
| Le menu du clic droit du système depuis Rust : `muda` l'offre sous macOS et Windows, mais par `ContextMenu::show_context_menu_for_nsview` et `show_context_menu_for_hwnd`, des fonctions `unsafe` qui prennent un pointeur brut vers la vue | [docs.rs, `muda` 0.17.1, trait `ContextMenu` (cible `aarch64-apple-darwin`)](https://docs.rs/muda/0.17.1/aarch64-apple-darwin/muda/trait.ContextMenu.html) (lu le 2026-12-03) ; le source de la version employée, `muda` 0.21.2, `src/context_menu.rs` l. 30 et 121 (lu dans le cache local le 2026-12-03 ; la dernière version publiée est 0.22.0) | le menu du système, comme DEC-275 (1) le veut | non dans l'éditeur (aucun `unsafe` hors d'une crate-frontière, DEC-083) : le menu passe par `system_ui` (`fenetre-menu-natif`, sa frontière et son dossier), pas 8b | essai de `fenetre-menu-natif` |
| Dessin 2D sur le processeur par bandes creuses, SIMD et plusieurs fils (`vello_cpu`, `vello_hybrid`) | [vello, sparse strips](https://skia.googlesource.com/external/github.com/linebender/vello/+/refs/heads/main/sparse_strips) (encore en développement) | pourrait remplacer `paint` comme dessinateur de référence | non pour l'instant : API instable ; `docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/039-interface-en-jeu-sommaire-et-validation.md` le garde en option (T-UI-6) | — |

### Notions tirées de Trillion3D

| Leçon, difficulté ou réglage relevé dans Trillion3D | Ce que ce design en fait | Test ou banc |
|-----------------------------------------------------|--------------------------|--------------|
| l'apparence de l'éditeur web (charte, composants, disposition, mots) | retenu : la marque, à la valeur près (écarts voulus, règle 1) | `chart_tests.rs`, `web_tests.rs` |
| ce que le web fait parce qu'il est un navigateur (calque dessiné, voile, bouton de plein écran) | dépassé : le système le fait (DEC-275, écarts voulus 1, 2, 5) | `the_header_carries_no_button_of_the_full_screen` |
| la grille du sol du web finit en moiré et s'arrête à 50 m | dépassé (DEC-284) | `the_floor_draws_no_line_finer_than_the_step_of_the_grid` |
| le compteur du web : une moyenne sur 500 ms, « – FPS » au repos | dépassé (écarts voulus 4, 9, 11) | essais de `readout.rs` |
| documents récents absents du web | ajoutés (DEC-283), le web prévenu | essais de `documents.rs` |

### Écarts voulus avec l'éditeur web

Le texte d'origine de cette liste est perdu. Cette liste vient seulement de ce que les specs en gardent.
« Non écrit » veut dire : aucune spec lue ne le dit. Les numéros sont ceux de la liste d'origine.

**Règle 1.** L'éditeur de bureau reprend l'apparence de l'éditeur web à la valeur près : charte, composants,
disposition et mots (§8, « Notions tirées de Trillion3D »).

| N° | L'éditeur web | L'éditeur de bureau | Raison écrite | Source |
|----|---------------|---------------------|---------------|--------|
| 1 | un bouton de plein écran | le plein écran du système (bouton vert), sans bouton à nous | le système le fait (DEC-275) | `010` §3.3 ; §8 |
| 2 et 5 | un calque dessiné et un voile. La source ne dit pas quel numéro porte lequel | le système fait ce travail | le web le fait parce qu'il est un navigateur (DEC-275) | §8 |
| 3 | non écrit | l'en-tête tient sur une ligne, avec autant d'air dessous que dessus | non écrite | `010` §3.4 ; `015`, point 4 |
| 4, 9 et 11 | le compteur montre une moyenne sur 500 ms, et « – FPS » au repos | le compteur montre par défaut la dernière image de vue, et au clic une moyenne sur 200 ms. Au repos, il montre la mémoire seule. La source ne dit pas ce que porte chacun des trois numéros | pour le 9 : choix du mainteneur (`editor.readout.period_ms`, `editor.readout.per_image`) | `010` §3.9 ; `011` ; §8 |
| 9 (b) | non écrit | la bulle à courbes du compteur reste dessinée par l'éditeur | le mainteneur l'a demandée ; elle passe avant les bulles du système (DEC-276 (2)) | `010` §3.3 ; `012` |
| 6 | non écrit | aucun panneau ne dessine un champ à la main ; un composant qui manque se demande | DEC-265 | `002` ; `010` §3.5 |
| 8 | la grille du sol finit en moiré et s'arrête à 50 m | la grille a plusieurs tailles de cases et des lignes qui s'effacent, sans moiré ; elle passe au rendu du moteur avec ses règles | DEC-284 | `010` §3.10 ; §8 |
| 12 | la réduction des animations est indépendante du système | `editor.look.reduce_motion` suit le système par défaut ; `on` et `off` passent avant | choix du mainteneur : « Suit le système (Recommandé) », 2026-12-07 | `017` |

Les specs disent aussi ces écarts, sans numéro.

| L'éditeur web | L'éditeur de bureau | Raison écrite | Source |
|---------------|---------------------|---------------|--------|
| aucun anneau de focus au clavier | chaque contrôle montre le focus clavier, écrit une seule fois | DEC-292 | `037` de P6/016, §12.6 (EX-39, Q-28) |
| une ligne de liste ne se remplit pas au survol | les lignes de liste s'éclairent au survol | DEC-292 : comme une application de bureau | `037` de P6/016, §12.6 (EX-38, Q-29) |
| non écrit | le sous-menu `Outils › Débogage` | non écrite | `018`, point 3 |
| l'encre d'un accent choisi suit la luminance ; un gris moyen reste sous 4,5:1 | l'encre va vers le blanc ou le noir, celui qui contraste le plus avec le fond, jusqu'au premier pas lisible à 4,5:1 | mieux que le web | `017` |
| Maj gauche seule accélère le vol | les deux touches Maj accélèrent le vol | la seconde n'a pas d'autre usage pendant un vol | `011`, `editor.navigation.boost_key` |
| pas de documents récents | des documents récents ; le web est prévenu | DEC-283 | §8 |
| non écrit | une ligne de réglage d'exemple a un curseur et sa lecture, sans saisie ; une ligne du moteur a le curseur et le champ de saisie | non écrite | `007`, point 13 (n) |

Dans la colonne « Source », `002` à `018` désignent les textes de ce dossier.

### Export web

| Fonction du système | À l'export web | Ce que fait l'export |
|---------------------|:---:|----------------------|
| l'éditeur | perdu | l'éditeur ne s'exporte pas : l'export produit un jeu, et l'éditeur web est celui de Trillion3D |
| les composants (`t3dd_controls`) dans un jeu | réduits | ce que `docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/039-interface-en-jeu-sommaire-et-validation.md` dit de l'export (T-UI-12) |

## 9. Surface de commande
[011-editeur-surface-de-commande.md](011-editeur-surface-de-commande.md)
### Réglages
[011-editeur-surface-de-commande.md](011-editeur-surface-de-commande.md)
### Dans l'éditeur
[011-editeur-surface-de-commande.md](011-editeur-surface-de-commande.md)
## 10. Stack et dépendances

Aucune dépendance neuve dans ce que l'éditeur livre : toutes sont celles que l'éditeur emploie déjà,
déplacées dans `[workspace.dependencies]` au lot d'entrée, avec les mêmes options. Ses essais en
prennent une de plus, déjà clé de l'espace de travail : `rustix`, sous macOS seulement (décision intégrée 10,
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
| menus du système sur les trois systèmes (P3b) | `muda` : offert sous macOS et Windows, GTK sous Linux, pour la barre de menus | écrire le pont nous-mêmes (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md`, demande 23) : `fenetre-menu-natif` | le service `system_ui` remplace `muda` au pas 8b, sans changer la table des menus ; `muda` sort alors de l'éditeur |
| menu du clic droit du système | le service `system_ui` (`fenetre-menu-natif`, `ContextMenuRequest`), pas 8b | `muda` : son menu du clic droit demande un appel `unsafe` (§8, « État de l'art »), interdit dans l'éditeur | le nôtre dans une fenêtre sans cadre d'ici le pas 8b (écart à DEC-275 (1), §13.1) |
| alertes et boîtes de fichiers du système (P3b) | le service `system_ui` (`fenetre-alertes-notifications`, `fenetre-boites-fichiers`) | écrire chaque appel : absent | une boîte à nous dans une fenêtre du système là où le système manque |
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
| `rfd` | =0.18.0 | aucune par défaut | MIT | toutes dans la liste blanche | retirée : `system_ui` la remplace (demande 378) |
| `objc2-foundation` | =0.3.2 | `std`, `NSLocale`, `NSString`, `NSUserDefaults` | MIT | toutes dans la liste blanche | admise |
| `parley` | =0.13.0 | défaut (Fontique, HarfRust, Skrifa, ICU4X) | Apache-2.0 OR MIT | Unicode-3.0 pour les données ICU4X ; le reste dans la liste blanche | admise |
| `skrifa` | =0.49.0 | défaut | MIT OR Apache-2.0 | dans la liste blanche | admise |
| `ab_glyph_rasterizer` | =0.1.10 | défaut | Apache-2.0 | — | admise |
| `sha2` | 0.11.1 | aucune par défaut | MIT OR Apache-2.0 | déjà dans `Cargo.lock` | admise, pour l'essai de `t3dd_fonts` seulement : l'empreinte de chaque police livrée (demande 148) |
| `yeslogic-fontconfig-sys` (tiré par Fontique sous Linux, dès E1) | 6.0.2 | celles de Fontique (`fontconfig-dlopen` selon l'essai de E1) | MIT | lie la bibliothèque Fontconfig du système (licence permissive de type MIT), comme `libudev` admise par DEC-251 pour une bibliothèque du système | admise ; contrôlée par `cargo deny` au lot |
| `windows`, `windows-core` (tirés par Fontique sous Windows, dès E1) | 0.62.2 | `Win32_Graphics_DirectWrite` | MIT OR Apache-2.0 | dans la liste blanche | admise ; contrôlée par `cargo deny` au lot |
| `roxmltree` (tiré par Fontique sous Android) | 0.21.2 | celles de Fontique | MIT OR Apache-2.0 | — | admise |
| `allocation-counter` (essais seulement) | celle de l'espace de travail | — | dans la liste blanche (déjà admise) | — | admise |
| `rustix` (essais seulement, sous macOS ; décision intégrée 10) | 1.1.6 | celles de l'espace de travail, sans défaut : `thread`, `std`, `time` | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | sous macOS, `errno` 0.3.15 et `libc` 0.2.191 (MIT OR Apache-2.0), `bitflags` 2.13.2 (MIT OR Apache-2.0) ; tous déjà dans le graphe (`t3dd_frame`, `t3dd_tasks`, `t3dd_topology`) | admise |

### Frontières non Rust

Aucune. L'éditeur n'a aucun `unsafe` (`#![forbid(unsafe_code)]` hérité des lints de l'espace de travail) :
tout ce qui touche au système passe par `t3dd_metal_bridge` (crate-frontière déjà inscrite) et par des
bibliothèques à interface sûre. Bibliothèques tierces qui contiennent du `unsafe` : `winit`, `muda`,
`objc2-foundation` (appels au système, très employées, la première déjà choisie par
`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md`) ; Parley, Skrifa (lecture de polices, projets de Linebender et de Google Fonts,
essayés à grande échelle) ; pour les essais seulement, `rustix` (appels au système, sa lecture de
l'horloge d'un fil derrière une interface sûre ; décision intégrée 10).

## 11. Alternatives rejetées

| Alternative | Pourquoi elle était envisageable | Pourquoi elle est rejetée |
|-------------|----------------------------------|---------------------------|
| Refaire les composants dans `t3dd_ui` puis retirer ceux de l'éditeur | c'était le plan d'`016-interface-en-jeu/039-interface-en-jeu-sommaire-et-validation.md` §3.16 quand l'éditeur devait être jeté | deux écritures de chaque champ pendant toute la transition (DEC-265) ; jette du code relu (DEC-276 (1), décision du 2026-12-03) ; le contrat de `t3dd_ui` vient de ces composants |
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
| la grille du sol sans bruit (décision intégrée 26, brouillon) | le bruit des lignes du sol dans l'espace (contre la grille rendue quatre fois plus fine) et dans le temps (la caméra qui avance d'un huitième de pixel), par bande de distance ; la teinte allumée ; le sol teinté redessiné sans allocation ; le coût du sol et de son fond en plein écran | essais `the_lines_of_the_floor_have_little_noise_in_space_at_every_distance`, `the_lines_of_the_floor_flicker_little_as_the_camera_walks`, `the_tint_of_the_faded_lines_stays_within_its_inks_and_keeps_the_light_of_the_floor`, `the_tinted_floor_is_drawn_again_with_no_allocation` ; mesure ignorée `the_floor_of_a_full_screen_costs_a_few_milliseconds_on_one_thread`, au calme | les bornes de la décision intégrée 26, point 5 ; 0 allocation ; le coût, à mesurer au calme avant la fusion |
| C-8 couverture de commande | chaque bouton, menu, raccourci, geste relié à une commande ; chaque commande atteinte par le terminal, MCP et UTCP | essai neuf `every_gesture_of_the_self_test_is_a_command_in_the_calls_log` et la garde des données gardées (pas 2) ; parité (pas 3) | 100 % |
| C-9 couverture des réglages | chaque valeur de l'éditeur déclarée | `hardcoded` et `settings-coverage`, verts dès E1 (composants) et E2 (éditeur) ; la disposition au pas 5 | 100 %, les constantes du tableau du §9 seules exceptées |
| C-1 build incrémental | une ligne changée dans un panneau, puis dans un composant | `bench/temps-de-build` étendu (lot d'entrée) | publié ; le panneau ne recompile pas `t3dd_controls` |
| ce que pèsent les crates (DEC-101) | taille du code compilé de `t3dd_controls` et de `t3dd_editor`, en version de sortie | `bench/temps-de-build` (lots E1, E2) | publié |
| composants sur toutes les plateformes (DEC-142) | `cargo test -p t3dd_controls` | CI sur macOS, Linux et Windows (lot E1) | vert sur les trois ; les seuls essais liés à macOS listés avec leur raison |
| aucun générique public | la surface publique de `t3dd_controls` | relecture du lot E1, ou `cargo public-api` s'il est dans le cache | aucun paramètre générique ni `impl Trait` dans une signature publique |
| bulles d'aide, d'ici le pas 8b et après (réponse du mainteneur du 2026-12-03 ; DEC-276 (2)) | survol de chaque contrôle qui porte une bulle, avec le défaut : `system` sous macOS, que le pas 8b sert ; `own` ailleurs ; puis la bulle à courbes du compteur ; puis les mêmes survols avec `editor.tooltip.host = system` là où le moteur ne le sert pas | essais `the_bubbles_are_the_systems_by_default_where_the_engine_asks_them` (faute posée : le défaut `system` là où le moteur ne le sert pas, aucune bulle ne s'ouvre) et `the_readout_curves_are_the_editors_whoever_draws_the_others` (faute posée : avec `system` choisi là où le moteur ne le sert pas, une de nos bulles s'ouvre, ou la capacité n'est pas dite bloquée) (lot E2) | avec le défaut, une bulle sur chaque contrôle : celle du système sous macOS, la nôtre ailleurs ; celle du compteur toujours la nôtre ; avec `system` là où le moteur ne le sert pas, aucune bulle, sauf celle du compteur, et la capacité dite bloquée |
| alerte sans arrêt | images présentées pendant qu'une alerte est ouverte | essai neuf `images_go_on_while_an_alert_is_open` (lot d'entrée E2) | au moins une image par période demandée |
| module au choix (DEC-101) | `t3dd_controls` pris, aucun composant affiché | essai neuf `controls_taken_and_unused_cost_nothing` (lot E1) | aucun fil, aucune allocation |
| services du système (pas 8a, 8b) | les boutons, menus, menu du clic droit, alertes, boîtes, bulles et notifications par `system_ui` | l'essai en fenêtre de `011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` 15.9 (boutons), les essais de 14.4 à 14.7 ; l'essai neuf `no_second_writing_of_a_service_of_the_system` (aucun appel de `muda`, `rfd`, ni d'adaptateur des boutons dans l'éditeur après le temps qui le remplace) | verts ; une passe à la main ne remplace aucun essai |

**Ce qui est gardé** : les 627 essais de l'éditeur passent tels quels dans leurs crates (ceux des
composants qui lisent les mots de `labels.rs` ou les données d'exemple prennent des mots d'essai à eux,
au lot E1). L'auto-essai (`cargo run --release -p t3dd_editor --features self-test -- --self-test`, décision intégrée 16, point 10) reste l'essai en fenêtre ; il passe aux commandes
`ui.input.simulate` et `editor.capture` au pas 4. Toute mesure de cadence se fait **en plein écran, à la
définition de l'écran**, machine au calme, sa charge écrite avec le chiffre (mémoire du mainteneur, « la
règle c'est de mesurer en full screen »).

## 13. Écarts, risques, questions ouvertes
[012-editeur-ecarts-risques-et-questions.md](012-editeur-ecarts-risques-et-questions.md)
### 13.1 Écarts au brief et aux règles, et quand ils se ferment
[012-editeur-ecarts-risques-et-questions.md](012-editeur-ecarts-risques-et-questions.md)
### 13.2 Ce qui n'est pas mesuré
[012-editeur-ecarts-risques-et-questions.md](012-editeur-ecarts-risques-et-questions.md)
### 13.3 Risques, et ce qui les lève
[012-editeur-ecarts-risques-et-questions.md](012-editeur-ecarts-risques-et-questions.md)
### 13.4 Ce qui revient au mainteneur
[012-editeur-ecarts-risques-et-questions.md](012-editeur-ecarts-risques-et-questions.md)
### 13.5 Ce que ce design demande aux autres designs
[012-editeur-ecarts-risques-et-questions.md](012-editeur-ecarts-risques-et-questions.md)
## 14. Découpage en lots
[013-editeur-decoupage-en-lots.md](013-editeur-decoupage-en-lots.md)
### 14.1 L'entrée du code existant, dans l'ordre de sa relecture
[013-editeur-decoupage-en-lots.md](013-editeur-decoupage-en-lots.md)
### 14.2 Ensuite, un pas à la fois
[013-editeur-decoupage-en-lots.md](013-editeur-decoupage-en-lots.md)
## 15. Décisions intégrées

Chaque ancien amendement est écrit dans la partie qui porte maintenant sa règle ; il n'existe plus de fichier d'amendement. Le numéro garde le renvoi de l'ancien texte (« décision intégrée N »).

| N° | Sujet | Partie |
|---|---|---|
| 1 | gestes sans commande laissés par la finition | 014-editeur-gestes-commandes-et-menus.md |
| 2 | ce que le lot E1 fixe dans `t3dd_controls` | 015-editeur-composants-et-aides-d-essai.md |
| 3 | aides d'essai de `t3dd_controls`, réglages du moteur dans l'éditeur | 015-editeur-composants-et-aides-d-essai.md |
| 4 | réglages de l'éditeur, prises d'effet, dépendances (E2) | 017-editeur-reglages-du-moteur-et-aides-de-ligne.md |
| 5 | une file occupée n'arrête jamais l'éditeur | 016-editeur-boucle-d-image-et-presentation.md |
| 6 | une fenêtre refusée par la file attend | 016-editeur-boucle-d-image-et-presentation.md |
| 7 | la première image ne prépare plus le texte | 016-editeur-boucle-d-image-et-presentation.md |
| 8 | toile lue par pixels, compte des pixels, écrits une fois | 015-editeur-composants-et-aides-d-essai.md |
| 9 | chaque réglage du moteur a sa ligne, gardé par des essais | 017-editeur-reglages-du-moteur-et-aides-de-ligne.md |
| 10 | essais lisant le temps de travail d'un fil | 016-editeur-boucle-d-image-et-presentation.md |
| 11 | pas 1 : rectangles changés, couche par parties, anneau du journal | 016-editeur-boucle-d-image-et-presentation.md |
| 12 | ordre de la file : L1 juste après le pas 1 | 013-editeur-decoupage-en-lots.md |
| 13 | rectangle des composants, centrage, air de l'en-tête | 015-editeur-composants-et-aides-d-essai.md |
| 14 | état d'un contrôle pressé écrit une fois, traductions | 015-editeur-composants-et-aides-d-essai.md |
| 15 | trois composants du calibreur : volets, image reçue, courbe | 015-editeur-composants-et-aides-d-essai.md |
| 16 | pas 2 : inventaire des gestes, commandes neuves, menus | 014-editeur-gestes-commandes-et-menus.md |
| 17 | liste des composants suit le lot L2b | 015-editeur-composants-et-aides-d-essai.md |
| 18 | aide de ligne : ce que fait le réglage, pas son défaut | 017-editeur-reglages-du-moteur-et-aides-de-ligne.md |
| 19 | pas 1b : arguments prêtés, enveloppe rendue | 014-editeur-gestes-commandes-et-menus.md |
| 20 | page « Développement » dans la file, fils du transport | 017-editeur-reglages-du-moteur-et-aides-de-ligne.md |
| 21 | pas 4b : auto-essai hors du livré, `--open` | 014-editeur-gestes-commandes-et-menus.md |
| 22 | tables des panneaux, zones, fenêtres, langues écrites une fois | 015-editeur-composants-et-aides-d-essai.md |
| 23 | calibreur, temps 0, 1 et 2 : ce qui est fixé | 018-editeur-calibreur-et-document-de-scene.md |
| 24 | deux composants du calibreur : tête de volet, segments | 015-editeur-composants-et-aides-d-essai.md |
| 25 | nom de module de `t3dd_controls` | 015-editeur-composants-et-aides-d-essai.md |
| 26 | grille du sol sans bruit | 016-editeur-boucle-d-image-et-presentation.md |
| 27 | document de scène avancé (DEC-321) | 018-editeur-calibreur-et-document-de-scene.md |
| 28 | pas 3 : registre dans le processus, piste principale | 014-editeur-gestes-commandes-et-menus.md |

## 16. Validation

> Réservé au mainteneur. Un agent ne remplit jamais ce bloc.

- Statut : VALIDÉ
- Date : 2026-12-05
- Décision et remarques : validé par le mainteneur, questionnaire du 2026-12-05 (DEC-289) ; lignes écrites à sa demande par l'agent qui conduit, comme pour les designs de P1 (DEC-225).

## Choix du mainteneur

- Après un clic sur la barre d'outils, la vue perd ses lettres d'outil. La touche Retour arrière supprime la sélection (DEC-286).
- Un éditeur d'asset travaille sur une copie de l'asset (DEC-301).
- Chaque document a sa propre pile d'annulation (DEC-301).
- Les extensions de l'éditeur tournent hors du processus de l'éditeur, isolées (DEC-301).
- Le bouton « Jouer » ne demande pas d'enregistrer d'abord (DEC-301).
- Un changement de sélection n'entre pas dans l'historique d'annulation (DEC-291).
- La position de la caméra de chaque vue se garde dans les réglages de l'utilisateur, jamais dans le fichier de scène (DEC-291).
- Une scène neuve s'ouvre sur une seule vue en perspective (DEC-291).
- Dupliquer ou coller sans aimantation décale toujours les copies d'un petit écart visible. La grille d'aimantation est en mètres ; son pas de départ n'est pas 0,1 m (DEC-291).
- Une disposition de panneaux d'une ancienne version est migrée. À défaut, elle est gardée telle quelle avec un message, jamais remplacée (DEC-291).
- La molette d'une vue 3D porte une valeur continue (DEC-291).
- La personne choisit ses gestes de navigation : ceux du studio, d'un des profils livrés, ou les siens. Elle change aussi ses raccourcis (mainteneur, 2026-12-23).
- La liste des profils de navigation affiche « Marche et vol » pour le profil dont l'identifiant est `walk_and_fly`. Aucun nom affiché ne nomme un autre logiciel.
- L'éditeur livre les polices Noto, environ 21 Mo au plus, pour le latin, l'arabe, le hindi, le chinois, le japonais et le coréen. La licence OFL-1.1 entre dans la liste des licences permises (mainteneur, 2026-12-28, demande 148).
