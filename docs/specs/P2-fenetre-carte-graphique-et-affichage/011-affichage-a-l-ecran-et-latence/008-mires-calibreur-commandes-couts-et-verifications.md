# mires — 3.14 Le calibreur de mires dans l'éditeur (partie 2/2)
Index : [mires](001-mires-sommaire-et-validation.md) · début : [007](007-mires-calibreur-dans-l-editeur.md)

#### 3.14.6 Les commandes du calibreur

Toutes les actions du calibreur sont des commandes ; rien n'est accessible par l'interface seule.

| Commande | Arguments | Effet | Où |
|----------|-----------|-------|----|
| `test_scenes.list`, `test_scenes.describe` | (§9) | les lignes du menu et la description de Détails ; `concerns` en plus | moteur, `mires-L3` |
| `test_scenes.show` | (§9) plus `mutant?` | `control` ; la mire en mode regarder dans l'hôte qui la reçoit | moteur, `mires-L3` |
| `test_scenes.readings` | — | `observe` ; les comptes lus | moteur, `mires-L3` |
| `test_scenes.run`, `test_scenes.stop`, `test_scenes.status` | (§9) | Juger, arrêter, l'état | moteur, `mires-L3` |
| `frame.pause`, `frame.resume`, `frame.step` | ([frame](../../P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md)) | Pause, Reprendre, Un pas, envoyés à l'enfant | moteur, existe |
| `module.disable`, `module.enable` | ([core](../../P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md)) | le rechargement d'un module dans l'enfant (décision E (3)) | moteur, existe |
| `setting.set`, `setting.clear`, `setting.user.set`, `setting.project.set`, `setting.file.reload` | ([reglages](../../P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md) §9) | ce que la fenêtre écrit (`crates/t3dd_editor/src/settings_target.rs`), et ce que l'éditeur envoie à chaque enfant (décision E) | moteur, existe |
| `editor.calibrator.menu.get` | — | `observe` ; les lignes du sous-menu et la raison de chaque ligne grisée | éditeur, existe |
| `editor.calibrator.open` | `name`, `backend?` (image d'essai), `mutant?` (attend `mires-L3`), `place?` | `control` ; lance l'enfant (ou, pour une mire grisée, place son volet vide), ouvre le volet ; rend `view` | éditeur, existe |
| `editor.calibrator.close` | `view` ou `all` | `control` ; arrête l'enfant, ferme le volet, retire son fichier d'image | éditeur, existe |
| `editor.calibrator.program.launch` | `view` | `control` ; relance l'enfant avec les valeurs du moment | éditeur, existe |
| `editor.calibrator.view.move` | `view`, `place` (`window`, `pane`) | `control` ; le volet part dans sa fenêtre du système, ou revient | éditeur, existe (la fenêtre elle-même : temps 2b) |
| `editor.calibrator.settings.open` | `view`, `own?` | `control` ; ouvre la fenêtre Réglages à la page du premier domaine de `concerns` (avec `own`, à celle de `test_scenes`) | éditeur, existe |
| `editor.calibrator.layout.set` | `layout` (`one`, `two_across`, `two_down`, `three`, `four`) | `control` | éditeur, existe |
| `editor.calibrator.split.set` | `edge` (`across`, `down`), `share` | `control` ; la part d'une gouttière | éditeur, existe |
| `editor.calibrator.set_chosen` | `view` | `control` ; la vue dont Détails parle | éditeur, existe |
| `editor.calibrator.status` | — | `observe` ; les volets, leur mire, leur enfant, **l'adresse de son lien**, son état, ce qu'il attend : un terminal ou un agent rejoint ainsi l'enfant d'un volet et y joue les commandes du moteur | éditeur, existe |

Les noms des commandes de l'éditeur sont ceux de la spec de l'éditeur (018, point 1). **Terminal, MCP,
UTCP** : les commandes du moteur s'y jouent dès que l'hôte ouvre son lien (`commandes-L3`, fusionné) et ses
serveurs ; celles de l'éditeur s'y ouvrent par le lien de l'éditeur (pas 3 de la spec de l'éditeur,
`editeur-lien`, fusionné ; règle n°3).

#### 3.14.7 Coûts

- **Fermé** : aucun enfant, aucun fil, aucune allocation, aucune image ; le sous-menu est une table fixe.
- **Ouvert** : chaque mire coûte ce qu'elle coûte jouée seule (son programme, son monde, sa carte), plus
  l'éditeur. **Dessiner un volet n'alloue rien.** Les comptes se lisent **hors de la boucle de l'éditeur**, au
  plus une fois par image de l'enfant, par abonnement à un événement de l'enfant (PIL-12) ou par requête, au
  choix de la spec de l'éditeur, avec son essai d'allocation ; aucune lecture en pause ni au repos.
- **L'image reçue** : aux temps 1 et 2, un fichier décodé sur un fil à part (`t3dd-test-image`), une fois
  par image neuve ; au temps 5, la surface partagée, sans copie par le processeur.
- **Un rechargement** (décision E (3)) part une fois par geste, jamais par valeur. La cadence de l'éditeur
  baisse pendant que des mires jouent : son compteur le montre, c'est voulu.
- **Mémoire** : bornée par `test_scenes.batch.max` programmes ; chaque mire réserve la sienne (§6). La
  mémoire d'un enfant `t3dd-test-scenes` se mesure à `mires-L3` ; elle fixe le défaut de `batch.max`.
- **Fichiers** : aux temps 1 et 2, un dossier par lancement sous `t3dd-editor-test-images-<processus>` du
  dossier temporaire du système, hors du dépôt, retiré dès l'image lue, et le dossier entier à la fermeture
  de l'éditeur ; à partir de `mires-L3`, sous `test_scenes.output_dir` (DEC-131).

#### 3.14.8 Défauts évités

| # | S'applique ? | Réponse | Vérification |
|---|:---:|---------|--------------|
| D1 | oui | l'éditeur ne tient que des numéros de volets et d'enfants, aucun objet partagé avec le monde d'une mire | relecture |
| D2 | oui | chaque mire tourne dans son programme, sur ses workers ; l'éditeur ne l'attend jamais | `a_child_that_fails_says_why_in_its_pane_and_the_editor_goes_on` |
| D3 | oui | aucune attente de l'éditeur sur un enfant : lectures, images et relances arrivent hors de sa boucle | `the_editor_never_waits_on_a_child` |
| D4 | oui | dessiner un volet n'alloue rien ; la lecture des comptes se fait hors de la boucle, au plus une fois par image de l'enfant | `showing_a_test_image_allocates_nothing_per_image` ; `reading_the_counts_allocates_nothing_in_the_editor_loop` (temps 3) |
| D5 | non | sans objet : aucune réflexion à l'exécution dans le calibreur | — |
| D6 | oui | un rechargement d'enfant ne compile rien dans l'éditeur ; dans l'enfant, C-3 reste jugé par Juger (§3.4.5) | §3.4.5 |
| D7 | non | sans objet : le calibreur ne rend rien lui-même | — |
| D8 | oui | aucune ressource de la carte partagée à la main avant la surface de T-EDI-1 | relecture |
| D9 | oui | aucun script : tout est commande | `every_row_of_the_debug_menu_plays_a_command` |
| D10 | oui | changer un réglage ne recompile rien ; la mire se recharge sans relancer l'éditeur | `dragging_a_setting_relaunches_once_with_the_last_value` |
| D11 | oui | un programme par mire : un plantage ne coûte qu'une mire | `a_child_that_fails_says_why_in_its_pane_and_the_editor_goes_on` |
| D12 | oui | les mires gardent leur partie loin de l'origine ; le calibreur n'ajoute aucune coordonnée | §3.4.5 |
| D13 | oui | aucun fichier lu sur la boucle de l'éditeur : l'image d'essai se décode sur un fil à part | `the_editor_never_waits_on_a_child` |
| D14 | oui | le calibreur ne dépend que des commandes de `test_scenes` et du lien, jamais des crates d'une mire | carte des crates |
| D15 | oui | les mires qui chronomètrent ne se jouent jamais dans un volet (R5) | `a_timed_test_scene_never_opens_in_a_pane` |
| D16 | oui | fermé, rien ne tourne ; une mire en pause ne demande aucune image à l'éditeur ; aucun enfant ne survit à l'éditeur | `the_calibrator_closed_leaves_nothing_running`, `no_child_outlives_the_editor` |

#### 3.14.9 Techniques et état de l'art

T-EDI-1 (un programme à part, image par surface partagée), T-EDI-3 (toute action est une commande), T-PIL-1
(un registre, trois surfaces), T-REG-1 (un registre de réglages, lu sans coût) : appliquées.

| Où | Ce qui s'y fait | Ce qu'on en prend |
|----|-----------------|-------------------|
| l'éditeur de l'app de référence (son source, lu le 2026-12-03) | un sous-menu « Débogage » dans Outils, groupes débogage et essais ; une fenêtre de réglages sans Appliquer ; un seul jeu de variables de réglage par processus | la place du menu et l'écriture aussitôt (DEC-277, DEC-275) ; on fait mieux sur le dernier point : un programme par mire |
| Unity, « Rendering Debugger » (https://docs.unity3d.com/Packages/com.unity.render-pipelines.core@17.0/manual/Rendering-Debugger.html) | une fenêtre de réglages de débogage du rendu, réservée aux builds de développement, qui agit quand une valeur change | une valeur se voit quand elle change ; l'outil n'entre pas dans un jeu livré (DEC-101, R8) |
| Godot, menu « Debug » en tête de barre (https://docs.godotengine.org/en/4.0/tutorials/scripting/debug/overview_of_debugging_tools.html) | des cases de débogage qui valent pour le jeu lancé depuis l'éditeur | regardé, non retenu (§3.14.11) |
| le guide d'Apple sur la barre de menus (https://developer.apple.com/design/human-interface-guidelines/the-menu-bar) | un menu propre à l'application se range entre Présentation et Fenêtre ; une ligne qui ne peut pas agir se grise | la ligne grisée (décision B) |

#### 3.14.10 Mieux que l'éditeur de l'app de référence

| Ce qui est mieux | Mesure qui le montre |
|------------------|----------------------|
| **Plusieurs mires côte à côte, chacune dans son programme** : un plantage ne coûte qu'une mire ; chaque mire a son registre, donc deux valeurs d'un même réglage se comparent côte à côte, même un réglage de tout le processus (le nombre de workers, l'appareil) — impossible dans un seul processus à un seul jeu de variables | `a_second_test_scene_opens_beside_the_first`, `a_child_that_fails_says_why_in_its_pane_and_the_editor_goes_on` |
| **Chaque geste est une commande** que le terminal, MCP et UTCP jouent aussi ; les menus de l'éditeur de l'app de référence n'ont aucun appel par nom depuis l'extérieur (constat lu dans son source le 2026-12-03) | parité des surfaces (T-PIL-3) sur les commandes du §3.14.6 |
| **Tout réglage du moteur se voit en marche**, même un réglage lu au démarrage (la mire se recharge, une fois par geste) ; l'app de référence dit seulement qu'il faut redémarrer | `a_setting_changed_with_a_scene_open_reaches_it_once`, `dragging_a_setting_relaunches_once_with_the_last_value` |
| **Le défaut volontaire se montre à côté de la bonne image** | `show_with_a_mutant_shows_the_defect_and_never_judges` |

**C-10 et C-11** : le calibreur ne rend rien et ne change aucun temps d'image du moteur. Il rend visibles, en
direct, l'effet d'un réglage sur la cadence et sur l'image, donc aide à trouver les valeurs qui servent les
deux. C-10 et C-11 restent mesurés aux bancs `cmp-*`.

#### 3.14.11 Alternatives rejetées

| Alternative | Pourquoi non |
|-------------|--------------|
| un panneau de réglages propre au calibreur, avec la liste des réglages de chaque mire | rejeté par le mainteneur : la fenêtre Réglages existe ; une seconde écriture des mêmes lignes est un doublon (DEC-265) ; une liste à la main vieillit à chaque réglage neuf |
| les mires dans le processus de l'éditeur, chacune sur sa piste | moins de mémoire, pas de surface partagée ; mais un plantage ferme l'éditeur (D11), toutes partagent le même registre, et l'éditeur devrait porter la façade du moteur |
| un menu « Débogage » en tête de barre (Godot, Xcode) | s'écarte de la référence de DEC-277 sans raison ; la barre garde l'ordre du web |
| garder Appliquer, ou n'appliquer aussitôt que si une mire est ouverte | DEC-275 prend l'éditeur de l'app de référence pour référence des fenêtres, et il écrit aussitôt ; une fenêtre qui se conduit de deux façons surprend ; avec Appliquer, un curseur tiré ne se voit pas dans une mire |
| ne suivre en direct que les réglages qui admettent la séance | contraire à la demande confirmée ; la décision E les couvre tous, sauf ceux de compilation |
| relancer le programme de la mire à chaque changement | une relance par pas de curseur (DEC-080) ; le lien porte la valeur en direct, un rechargement part une fois par geste |
| des pas d'annulation pour les réglages | contraire à la classe `control` ; Annuler de la fenêtre, le retour par ligne et la copie gardée d'un fichier suffisent |
| écrire des mires propres à l'éditeur (sa vue dessinée par le processeur) pour avoir tout de suite quelque chose qui joue | faux : la mire jugerait le dessin de l'éditeur, pas le moteur ; la mire de l'éditeur est `editor-cadence` (§3.11) |
| montrer l'image d'essai rendue dans le processus de l'éditeur (lier `t3dd_gpu`) | une seconde façon de jouer une mire, sans l'isolement de la décision D (D11) ; l'exemple que `gpu-L3` a écrit sait déjà la produire, lancé à part |

#### 3.14.12 Ce qui a été vérifié, et ce qui reste à trancher

| Point | Réponse au 2026-12-19 | Comment |
|-------|-----------------------|---------|
| `p2-image-d-essai` accepte un chemin de sortie | **oui** : `--project <dossier>` et `--file <nom>` | lu dans `examples/p2-image-d-essai/src/main.rs` ; employé par `crates/t3dd_editor/src/child.rs` |
| `p2-image-d-essai` accepte `--set nom=valeur` | **non** : l'exemple ne prend aucun réglage. Le temps 1 reste donc « ne suit pas encore les réglages » | lu dans le même fichier ; exigence E-GPU-3 (fichier 009), bloquante pour la fin du temps 1 |
| l'éditeur inscrit les ensembles d'un module par sa seule déclaration | **oui** : `ModuleDeclarations::setting_sets` existe ; la spec de l'éditeur (018, point 9) dit `gpu.*`, `input.*`, `link.*` tenus par ses lots L1 et L2 | `crates/t3dd_module/src/declarations.rs` |
| l'éditeur écrit les fichiers de l'utilisateur et du projet par les commandes du registre | **oui** : `setting.user.set` et `setting.project.set` | `crates/t3dd_editor/src/settings_target.rs`, `engine_settings.rs` |
| `muda` montre une bulle sur une ligne de menu | **non** (version 0.21.2) : la raison s'écrit dans les mots de la ligne (décision B) | lu dans la source de `muda` le 2026-12-14 (spec de l'éditeur, 018, point 3) |
| aucun composant de courbe ou de volets n'existait sous un autre nom | **réglé** : le lot `composants-calibreur` a écrit `panes.rs`, `image_pane.rs`, `count_curve.rs` sous `crates/t3dd_controls/src/widgets/`, une seule écriture chacun (DEC-265) | lu dans le dépôt |
| le coût en mémoire d'un enfant `t3dd-test-scenes` | **ne peut pas être vérifié** : la crate `t3dd_test_scenes` n'existe pas encore | **`mires-L3` le mesure** et revoit le défaut de `test_scenes.batch.max` |
