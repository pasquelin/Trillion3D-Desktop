# 404 — `fenetre-menu-natif`

- **Famille** : P2
- **État** : PAS FAIT
- **Ce que c'est** : le temps de la fenêtre pour le service « menus (la barre et le menu du clic droit du système, d'une seule table) » de `system_ui` (contenu écrit ci-dessous)

## La ligne du plan, telle qu'écrite

Source :
- `docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/013-editeur-decoupage-en-lots.md` (ligne 68, pas 8b)
- `docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/012-editeur-ecarts-risques-et-questions.md` (ligne 122)
- `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/033-presentation-questions-pour-le-mainteneur.md`

- **Lot** : `fenetre-menu-natif`
- **Contenu** : non dit dans le découpage ; écrit ci-dessous. Ce que l'éditeur en attend : « chaque service de `system_ui` remplace l'écriture de l'éditeur, dans le même temps » ; le service ici : menus (la barre et le menu du clic droit du système, d'une seule table).
- **Fichiers** : non dit dans le découpage ; écrit ci-dessous
- **Dépend de** : non dit dans le découpage ; écrit ci-dessous
- **Critère de fin** : non dit dans le découpage ; écrit ci-dessous
- **Débloque** : la spec 244 du plan (`editeur-services-systeme`, un temps par service)

## Contenu, tiré de la présentation validée (part macOS)

Les renvois 14.x nomment des parties validées de la présentation (`011-affichage-a-l-ecran-et-latence`). Leur texte complet a été retiré par le commit `6e98e0341`. Lis-le par `git show 6e98e0341^:<dossier de la spec 011>/amendements/014-…`.

| Partie | Ce que ce lot en fait sous macOS |
|--------|----------------------------------|
| 14.1 | Le service vit dans le module `system_ui`. Éteint, il ne coûte rien. |
| 14.4 | La barre de menus du système, faite par `muda`, sans `unsafe`. Les menus de l'application, « Fenêtre » et « Aide » vont aux places attendues du système. |
| 14.6 | Le menu du clic droit du système. Son chemin se dit `system` ou `absent`. Le choix arrive avec son origine. |
| 14.7 | Le menu ouvert tient le fil principal. Les images continuent. Ce temps est compté. |
| 14.8 | Commandes `system_ui.context_menu.create`, `.list`, `.wait` et `.destroy`. `system_ui.status` dit le chemin de chaque menu. Là où rien n'est servi, `create` répond `absent` et sa raison. |
| 14.10 | L'ouverture d'un menu en un point d'une fenêtre passe par la crate de frontière (précision 19). |

**Fichiers** :

| Où | Fichiers |
|----|----------|
| `crates/t3dd_system_ui/`, au lot seul | `src/menu.rs`, `src/menu_commands.rs`, `src/shell/menu/` (part Windows : `made.rs`, le code commun à macOS et à Windows ; `win32.rs` ; `keys.rs`, les touches du menu de l'application ; `door.rs`), `tests/system_menus.rs`, `tests/context_menu.rs` |
| `crates/t3dd_system_ui/`, partagés avec les specs 403, 405, 406 et 407 | `Cargo.toml`, `src/lib.rs`, `src/module.rs`, `src/module_tests.rs`, `src/state.rs`, `src/settings.rs`, `src/commands.rs`, `src/test_support.rs`, `src/shell/mod.rs`, `src/shell/line.rs` ; pour l'attente commune : `src/asked.rs`, `src/alert_commands.rs`, `src/file_dialog_commands.rs`, `src/shell/sheet.rs` ; pour fermer les surfaces : `src/popup.rs`, `src/popup_commands.rs`, `src/alert.rs`, `src/file_dialog.rs`, `src/shell/popup/tests.rs` ; pour les essais en fenêtre : `tests/common/hosted.rs`, `tests/caption_buttons.rs` |
| `crates/t3dd_metal_bridge/` | `src/system_menu.rs`, `src/windows_at_exit.rs`, `src/window_sight.rs`, `src/test_kit.rs`, leurs lignes dans `src/lib.rs`, les options de `Cargo.toml` |
| `crates/t3dd_win32_bridge/` (part Windows) | crate de frontière neuve : `Cargo.toml`, `src/lib.rs`, `src/system_menu.rs`, `src/window_menu.rs` ; pour les essais : `src/test_support.rs` |
| `crates/t3dd_platform/` (part Windows, précisions 27 et 38) | `src/client.rs`, `src/header.rs`, `src/backend.rs`, `src/pump.rs`, `src/winit_backend.rs`, `src/conformance.rs` ; pour la limite des essais : `src/test_support.rs` ; pour le pointeur tenu (précision 46) : `src/window.rs` ; pour les touches relâchées (précision 45) : `src/translate.rs` |
| `crates/t3dd_platform/` et `crates/t3dd_editor/` | la protection des fenêtres à la fin de la boucle : `src/winit_backend.rs`, `src/winit_backend/macos.rs`, `tests/macos_loop.rs` ; `src/app/hosted.rs` n'a plus d'appel à lui |
| `examples/p2-fenetre/` | `tests/menu_keeps_presenting.rs`, `Cargo.toml` (dépendances d'essai) |
| Éditeur, la section des réglages et la fenêtre prêtée au module (précision 38) | `src/engine_settings.rs`, `src/app/hosted.rs`, `tests/fixtures/declared-names.txt`, `tests/fixtures/engine-sets.txt` |
| Aide | `docs/help/en/README.md`, `gpu-and-display/system-menus.md`, `gpu-and-display/system-popups.md`, `gpu-and-display/window-header.md`, `editor/editor.md` |
| Outils | `tools/frontieres-autorisees.txt` (écrit par l'agent qui conduit), `tools/crates.tsv` et la carte des crates (`docs/regles/16-decoupage-en-crates.md`), `Cargo.lock`, `.config/nextest.toml`, `.github/workflows/lot.yml` (précisions 23 et 37) |
| Specs | celle-ci ; l'audit de la carte graphique (spec 010, ligne F37) ; les surfaces (spec 407, précision 14) ; les services de l'éditeur (spec 358, « Reçu de la spec 404 ») ; l'outillage de P1 (spec 008, contrôle d'une branche Windows) |

**Dépend de** : `fenetre-en-tete` (spec 403), fusionné : le module, sa ligne sur le fil principal.

**Essais nommés** (14.1 et 14.12) : `context_menu_keeps_presenting`, `menu_choice_arrives_as_a_record`, `menu_choice_carries_its_origin`, `system_ui_off_costs_nothing`.

## Critère de fin

1. Un menu du clic droit du système s'ouvre sous macOS (14.12). La barre de menus du système vient de la même table.
2. Chaque essai nommé est vert, et sa faute a été vue rouge.
3. Au repos, le service n'alloue rien et ne demande aucun réveil.
4. Aucun `unsafe` neuf sous macOS pour les menus. Un seul sert la fin du programme, avec son dossier (« Frontière non Rust de la fin sous macOS »). Sous Windows, dossier fait (« Frontière non Rust de la part Windows »).
5. Sous Windows et Linux, tout compile. Ce qui n'y est pas servi répond « non disponible » par son nom.
   Sous Windows, un vrai menu du clic droit s'ouvre, se ferme et rend un choix, sur une machine de GitHub. Le menu de l'application aussi, par son icône, par les touches et par une commande.
6. Une passe en fenêtre vraie ouvre un menu, le ferme et lit un choix, avec l'accord du mainteneur.

## Précisions écrites par ce lot

1. **Les contrats vivent dans `t3dd_system_ui`**, et non dans `t3dd_platform` (14.1). La boucle des fenêtres n'en lit aucun. `t3dd_platform` change pourtant, pour servir les menus. `HeaderWindows` dit si une fenêtre tient le pointeur (`holds_pointer`), et reçoit l'ouverture et la fermeture d'un menu (`menu_open`). La boucle relâche alors les touches tenues, et n'écoute plus les mouvements bruts de la souris. `HeaderLine` donne l'appel à faire juste avant la fin de la boucle (`at_loop_end`). Sous Windows, la boucle n'attend plus de message à sa fin.
2. **La table est plate.** Chaque ligne nomme le menu qui la porte (`under`). Elle sert la barre et le clic droit. Ses sortes : action, coche, trait, titre de groupe, menu, menu « Fenêtre », menu « Aide ».
3. **La table est donnée entière à chaque changement.** Les mêmes lignes dans le même ordre, avec les mêmes raccourcis, les mêmes titres de groupe et des images aux mêmes lignes, s'écrivent sur place : un menu ouvert ne se ferme pas. Une autre forme, ou un autre raccourci, refait la barre : `muda` ne retire jamais un raccourci d'une ligne déjà faite.
4. **La coche montrée est celle de la table.** Le système coche une ligne de lui-même au clic : le service remet la coche de la table.
5. **La barre d'avant revient** quand la table est retirée ou le module éteint. Elle revient aussi quand la boucle des fenêtres part avant que le module ne finisse. Si un autre propriétaire a mis la sienne entre-temps, elle reste. Une nouvelle table remontre alors la nôtre, et rend plus tard celle de ce propriétaire. AppKit garde un menu « Fenêtre » inscrit, même sans barre qui le montre : aucune voie publique ne l'en retire (mesuré, macOS 26.7, passage 51589297590).
6. **Un seul menu du clic droit à la fois.** Un nouveau ferme celui d'avant, dit « fermé sans choix ». `system_ui.context_menu.list` dit celui qui attend : sa demande, sa fenêtre, ses lignes, et s'il est ouvert.
7. **Le choix arrive par deux voies** : une file bornée que lit l'interface (`next_menu_choice`), et un événement. L'anneau d'entrée du fil principal (`entrees-porte`) n'existe pas encore : le choix y passera quand il existera. Un choix que personne ne lit à temps est perdu : `system_ui.status` le compte (`menu_choices_lost`).
8. **L'origine** dit une personne ou une commande. Une commande choisit une ligne par `system_ui.menu.simulate`. Une ligne grisée est refusée, comme à une personne.
9. **Les images des lignes** se donnent en Rust seulement. Une commande ne les porte pas. Une image dont les pixels ne remplissent pas le carré est refusée.
10. **Le temps du fil principal** est dit par `system_ui.status` (`context_menu_held_ms`), et non par `window.main_busy_ms` (14.7) : cette mesure n'existe pas, et le module `window` appartient à un autre lot. **Limite** : `context_menu_held_ms` compte les menus ouverts sur une fenêtre : ceux du clic droit, et sous Windows celui de l'application. Le temps tenu par un menu de la barre de macOS n'est pas compté. La promesse de 14.7 (« Ce temps est compté ») reste due par cette spec, pour cette barre.
11. **Le réglage `system_ui.app_menu.layout`** (14.8) vient avec la part Windows (précision 47). Il ne sert pas macOS.
12. **Aucun `unsafe` neuf.** `muda` ouvre un menu en un point par un appel `unsafe`. Le service reprend donc le menu à AppKit : il le pose comme barre, le relit, puis remet la barre d'avant, dans le même tour. AppKit l'ouvre ensuite par un appel sûr.
13. **Le menu reste sur l'écran** qui contient le point demandé : son coin est ramené dans la partie visible.
14. **Ouvre le menu au relâcher du bouton.** Le menu du système prend tous les gestes de la souris. Ouvert à l'appui, il garde le relâcher, et l'interface croit le bouton tenu.
15. **Après un menu, la boucle fait un tour de plus.** La bibliothèque des fenêtres perd les réveils envoyés pendant que le menu est ouvert.
16. **Limite : un seul lecteur des clics par processus.** `muda` donne tous les clics à un seul endroit. L'éditeur pose le sien : dans l'éditeur, les clics de ces menus vont chez lui jusqu'à la spec 358.
17. **Quatre réglages** : `system_ui.menu.rows_max`, `.answers_kept`, `.choices_max` et `.wait_max_ms`. L'éditeur les montre dans sa page « Général ».
18. **La promesse des images (14.7) a deux essais.** `context_menu_keeps_presenting` ne présente rien : sa crate est sous le module `present`. Un fil y lit la fenêtre au rythme des images. `an_open_menu_keeps_the_images_presented` fait tourner un jeu complet, dans `examples/p2-fenetre`, pendant qu'un vrai menu est ouvert. Avec une carte au niveau minimal du moteur, les images vont à l'écran par Metal. Sans elle, comme sur les machines de GitHub, elles vont à la réalisation de référence, sans écran : l'essai le dit. L'essai compte les images présentées, et le plus long temps sans image.
19. **La crate de frontière est `t3dd_metal_bridge`**, et non `t3dd_apple_bridge` que 14.10 et 14.12 nommaient. Cette crate n'existe pas. `t3dd_metal_bridge` tire déjà la vue d'AppKit de la poignée (F21) : le menu réemploie cette conversion, sans `unsafe` neuf. Les boutons (F35) et les feuilles (F38) y sont aussi.
20. **L'attente d'un menu ne tient aucun fil.** `system_ui.context_menu.wait` regarde, puis rend son fil jusqu'au regard suivant (`system_ui.os_dialog.look_every_ms`). Les alertes et les boîtes de fichiers emploient le même code. Les demandes, elles, restent à part : un menu neuf remplace celui d'avant, une boîte neuve attend son tour.
21. **Un menu demandé sur une fenêtre pas encore faite attend cette fenêtre.** Il ne se ferme plus à tort.
22. **Au repos**, un tour du fil principal compare deux pointeurs. Tant qu'un menu à nous existe, il lit aussi la file des clics de `muda`, qui est vide. Il n'alloue rien et ne demande aucun réveil.
23. **Le contrôle d'une branche Windows** (accepté par l'agent qui conduit). Une branche `lot/windows-<nom>` tourne seulement sous Windows. Avant, elle tournait aussi sous macOS et Linux, que la branche `lot/<nom>` contrôle déjà. Fichier : `.github/workflows/lot.yml`. La règle est écrite dans la spec 008.
24. **Un menu du clic droit ferme les surfaces** (spec 407), comme une alerte. L'événement `system_ui.os_box_opened` le dit : 2, un menu. Demandé sur une surface, le menu s'ouvre au même endroit de l'écran, sur la fenêtre au-dessous. Il s'ouvre un tour après, pour que la boucle cache d'abord les surfaces. **Limite** : un menu de la barre, ouvert par la personne, ne ferme pas les surfaces. L'avis d'AppKit demanderait un `unsafe`.
25. **Une alerte ou une boîte de fichiers ferme le menu du clic droit ouvert.** Le menu tient le fil principal, qui montre la boîte : sans cela, la boîte attendait la fermeture du menu. Le menu se dit « fermé sans choix ».
    - **Un menu demandé ensuite sur la même fenêtre est refusé** (`system_ui.menu.window_held`), tant que la boîte attend sa réponse. La règle vaut pour le menu du clic droit, et pour celui de l'application sous Windows.
    - **La raison** : la personne doit d'abord répondre à la boîte. Windows coupe la souris et le clavier de cette fenêtre, mais une commande y ouvrait encore le menu. Sa ligne « Fermer » aurait fermé la fenêtre sous la question.
    - Une alerte que l'interface montre elle-même (`absent`) ne refuse aucun menu.
    - L'icône de l'en-tête, `Alt` et `F10` suivent la même règle : le geste est pris, et rien ne s'ouvre. Une boîte de fichiers peut tarder à se montrer quand son dossier est lent.
    - **Une table changée pendant que le menu est ouvert** : une ligne grisée ou retirée depuis n'est pas choisie. Le menu à l'écran garde l'ancienne table jusqu'à sa fermeture.

### Part Windows : le menu du clic droit

Cette part sert `system_ui.context_menu.*` sous Windows. Le menu de l'application a sa propre partie, plus bas. Les alertes et les notifications ont leurs specs.

26. **Le menu est celui du système**, fait par `muda` à partir de la même table. Le code qui fait les lignes est commun à macOS et à Windows : une seule écriture (DEC-265). Les commandes, les réglages, les événements et les refus sont ceux des précisions 2, 4, 6 à 10, 14, 15, 17, 20, 21, 24 et 25.
27. **Chaque service dit son propre chemin.** Sous Windows, `system_ui.status` dit `context_menu` : `system` et `app_menu` : `system`. `app_menu_behind_icon` y dit que ce menu s'ouvre d'une icône. Un en-tête à nous (`header: own`) y est servi par la part Windows de la spec 403. Les en-têtes, les alertes, les boîtes de fichiers, les notifications et le menu tiennent dans une seule ligne de la boucle.
28. **Windows garde lui-même le menu sur l'écran.** Le point demandé devient le coin haut et gauche du menu. Près d'un bord, Windows déplace le menu.
29. **Un menu ouvert tient le fil principal**, comme sous macOS (14.7). `TrackPopupMenu` fait tourner sa propre boucle de messages, et rend la main à la fermeture. Les images viennent d'autres fils : elles continuent. Deux essais le prouvent sous Windows : `context_menu_keeps_presenting` et `an_open_menu_keeps_the_images_presented`. Il n'existe pas encore de réalisation Direct3D 12 : le second essai présente sur la réalisation de référence, sans écran.
    - **La question de 14.14 a sa réponse : non, la boucle du menu ne sert pas les demandes de fenêtre.** Elles attendent la fermeture du menu, comme sous macOS.
    - **La supposition de 14.7 était fausse.** Elle disait que le réveil de la file des demandes passait encore pendant un menu de Windows.
    - `context_menu_keeps_presenting` le prouve. Il demande une seconde fenêtre pendant que le menu est ouvert. Cette fenêtre s'ouvre seulement après la fermeture.
30. **Fermer un menu depuis un autre fil.** Une commande ferme le menu pendant que le fil principal est tenu. Elle poste `WM_CANCELMODE` à la fenêtre du menu. Le traitement par défaut de Windows ferme alors le menu. Le message attend dans la file : il ne se perd pas si le menu n'a pas encore commencé sa boucle.
31. **Une porte garde l'ordre** entre l'ouverture et la fermeture. Elle retient la demande ouverte et sa fenêtre. Une fermeture venue avant l'ouverture empêche le menu de se montrer. Une fermeture venue après la fin du menu ne poste rien.
32. **Un titre de groupe est une ligne grisée** : Windows n'a pas de titre de groupe (source 12). Le trait, la coche, l'image et le sous-menu sont ceux de Windows.
33. **Un raccourci est seulement montré.** Windows ne l'écoute pas dans un menu du clic droit. `Meta` n'a pas de signe dans un menu de Windows : la ligne se montre sans raccourci. Emploie `Ctrl`.
34. **Limites, dues à `muda`** : seul le bouton gauche choisit une ligne. Le menu s'ouvre toujours à droite du point, même si la personne a choisi l'autre côté dans Windows.
35. **La crate de frontière est `t3dd_win32_bridge`**, le nom prévu par la présentation (spec 011, 14.10, marque FW11). Elle naît ici, avec un seul fichier. `win32-pont-L1` y ajoutera les siens.
36. **La ligne du plan reste ouverte.** Le menu de l'application derrière l'icône et `system_ui.app_menu.layout` sont faits sous Windows (précisions 42 à 50), sauf sa valeur `drawn_titles`. Restent dus : cette valeur ; l'éditeur dessiné hors du fil principal, avec une image redemandée après le menu (spec 358, précision 50) ; sous Linux, les menus que nous dessinons et les alertes (leur spec). Les alertes et les notifications de Windows et les notifications de Linux sont écrites.
37. **Le contrôle d'une branche `lot/windows-<nom>` ouvre de vrais menus sous Windows.** Une étape de `lot.yml` lance les deux essais en vraie fenêtre. Elle tourne seulement quand le lot touche les fenêtres, ou `Cargo.lock`. Une branche `lot/<nom>` ne tourne pas sous Windows (précision 23). Dans le premier essai, Windows reçoit deux touches, comme d'une personne : la ligne choisie revient avec l'origine « personne ». Un essai qui dure plus de 90 s s'arrête et dit pourquoi : un menu que rien n'a fermé tient le fil principal.
38. **Les mouvements bruts de la souris ne sont pas écoutés pendant un menu.** `winit` les garderait sans borne jusqu'à la fermeture, puis les donnerait tous au jeu d'un coup : la vue sauterait. L'écoute est coupée avant l'ouverture et rendue après, par `listen_device_events` de `winit` (source 11), sans `unsafe`. Sous macOS, cet appel ne fait rien.
39. **Le type `NativeMenu` de 14.10 (marque FW11) : promesse gardée, pas encore tenue.** 14.10 promet que ce type tiendra le menu, et qu'« aucun type de `muda` ne sort de la frontière ». DEC-265 est la raison de l'écart. Le mainteneur doit choisir : son choix est attendu.
    - **Ce qui est écrit** : `pop_up_menu` de `t3dd_win32_bridge` prend un `&muda::Menu`. `t3dd_system_ui` fabrique ce menu dans `src/shell/menu/made.rs`.
    - **La raison** : une seule écriture des lignes sert macOS et Windows (DEC-265). Chaque système a sa crate de frontière. Avec `NativeMenu`, chacune fabriquerait les lignes de son côté.
    - **Ce qui reste tenu** : la frontière ne nomme aucun type du moteur, et garde seule l'`unsafe`. Fabriquer un menu par `muda` est sûr.
40. **Sous Windows, l'essai du clic droit lance PowerShell.** C'est un écart à « Tout en Rust ». Pour les menus, il touche `tests/context_menu.rs` : rien de livré ne lance PowerShell.
    - **Ce qu'il fait** : il cherche la fenêtre et lui poste deux touches. Il demande une peinture de la fenêtre, puis lit le temps de processeur du programme.
    - **Ce que la frontière sait déjà faire** : `test_support.rs` de `t3dd_win32_bridge` trouve une fenêtre par son titre et lui poste une touche (`Hand::over_title`, `Hand::key`). L'essai du clic droit ne les emploie pas encore.
    - **Ce qui manque** : ce fichier ne sait pas demander la peinture (`InvalidateRect`, un appel `unsafe`).
    - **Ce qui lèvera l'écart** : employer ces aides, et en ajouter une pour la peinture, avec son dossier (DEC-083).

### Part Windows : le menu de l'application derrière l'icône

Cette part sert `system_ui.app_menu.*` sous Windows, selon le choix du mainteneur du 2026-12-24.

42. **Le menu est celui que Windows donne à la fenêtre** (`GetSystemMenu`). Fichier, Édition… y entrent en tête, en sous-menus, puis un trait. Restaurer, Déplacer, Taille, Réduire, Agrandir et Fermer suivent, dans la langue de Windows. Windows fait lui-même ces six gestes. Une ligne que la fenêtre ne peut pas faire est grisée. « Réduire » est toujours rendu actif, comme dans `winit` : Windows le grise quand il ouvre lui-même ce menu sur une fenêtre réduite (non vu en vraie fenêtre).
    - Les sous-menus viennent de la table de `system_ui.app_menu.set`, par le code commun à macOS (`made.rs`). Aucune ligne n'est décrite deux fois (DEC-265).
    - Ils sont prêtés le temps de l'ouverture, puis retirés. `muda` les garde.
    - **Écart avec 14.4 (a)** : 14.4 attendait le choix par `WM_SYSCOMMAND`, avec des numéros multiples de 16. `TrackPopupMenu` rend ici le numéro choisi (`TPM_RETURNCMD`). La contrainte des multiples de 16 tombe, et aucun numéro n'est à tenir.
43. **L'icône est une zone `window_menu` de l'en-tête** (spec 403, précision 6). L'interface la dessine à gauche. Trois traits sont le signe conseillé dans l'aide : un débutant le connaît. Le menu s'ouvre sous l'icône. Un second clic sur l'icône le ferme. Windows garde ce clic : le menu ne se rouvre pas (mesuré, passage 51912506058).
44. **Les deux sortes de boutons donnent le même menu.** Le chemin ne lit pas `system_ui.buttons.drawn_by`. L'essai joue tout avec les boutons de l'interface, puis avec ceux de Windows.
45. **Un seul chemin pour toutes les ouvertures** : l'icône, le second bouton de la souris, les touches et la commande. Le fil principal ouvre le menu au tour suivant. Les mouvements bruts de la souris ne sont pas écoutés pendant ce temps (précision 38). L'événement `system_ui.os_box_opened` dit 2 : l'interface ferme ses listes. Un menu du clic droit, une alerte et une boîte de fichiers ferment ce menu, et l'inverse vaut pour le menu du clic droit.
    - **Ce que la personne tient à l'ouverture est relâché pour le jeu**, comme à la perte du focus (`input.focus_loss.release`). Le menu garde les relâchers : sans cela, une touche de marche tenue resterait enfoncée. Le menu du clic droit suit la même règle, sous macOS aussi. Alt+Espace aussi : Windows garde les deux relâchers.
46. **Le clavier.** Alt seul et F10 ouvrent le menu de l'application, comme dans un programme de Windows. Alt+Espace reste à Windows : il ouvre lui-même le menu de la fenêtre, sans nos menus (vu en vraie fenêtre). Le mainteneur l'a choisi le 2026-12-27 (voir « Choix du mainteneur »). Ce choix remplace la phrase de 14.4 (a) « nos menus par Alt+Espace aussi ».
    - Le menu s'ouvre quand la touche est relâchée. Ouvert, il prend le clavier : le jeu n'entendrait jamais le relâcher, et croirait la touche tenue.
    - Une autre touche, un bouton de la souris ou la molette entre les deux annule, sur l'en-tête aussi : Alt et un glissement restent à la vue 3D. AltGr n'est pas Alt.
    - Sans table, ou quand le jeu tient le pointeur, Alt et F10 restent au jeu.
    - Le réglage `system_ui.app_menu.by_keys` les rend toutes les deux au programme. Vrai par défaut.
47. **Le réglage `system_ui.app_menu.layout`** a deux valeurs. `window_menu`, le défaut, est la précision 42. `menu_button` ouvre nos menus seuls par l'icône, Alt et F10. Le second bouton ouvre alors le menu de la fenêtre seul. **Écart avec 14.8** : le réglage est lu à chaque ouverture, sans refaire la fenêtre. `drawn_titles` de 14.8 n'est pas déclarée, et reste due : ce réglage affichera Fichier, Édition… dans l'en-tête. Le mainteneur a retiré `system_bar` le 2026-12-26 (« Choix du mainteneur »). L'icône reste le défaut.
48. **Une IA fait tout par commande.** `system_ui.app_menu.open` ouvre le menu sur une fenêtre. `system_ui.app_menu.get` dit les lignes et la fenêtre (`open_in`). `system_ui.menu.simulate` choisit une ligne, et ferme le menu. `system_ui.app_menu.close` le ferme sans choix. Sous macOS, `open` est refusé : la barre est toujours là.
49. **Limites.** Aucune lettre n'est soulignée : Alt+F n'ouvre pas Fichier. Les mouvements bruts de la souris restent écoutés pendant le menu d'Alt+Espace, que Windows ouvre seul (précision 38). Un raccourci est montré, et l'interface l'écoute elle-même (précision 33).
50. **L'éditeur pendant un menu : le point reste dû par la spec 358.** Lu dans le code : le moteur présente depuis d'autres fils, et ses images continuent (précision 29). L'éditeur dessine encore sur le fil principal, et ne tourne que sous macOS. `system_ui` n'a donc aucune image à redemander. La spec 358 porte déjà les deux gestes (« Reçu de la spec 404 »). L'icône de l'éditeur y va aussi.

### La fin de la boucle, sous macOS

41. **La fin de la boucle ne libère plus les fenêtres d'AppKit.** winit ferme toutes les fenêtres de l'application quand sa boucle finit, même celles qu'il n'a pas faites. Sous macOS 27, le cadre d'un menu tient une fenêtre de verre, que sa fermeture libère une fois de trop. Le programme plantait alors (SIGSEGV), si un menu venait de se fermer. Juste avant la fin, la boucle fait maintenant elle-même l'appel (`closes_release_no_window`), pour tout jeu, avec ou sans `system_ui` : aucune fermeture ne libère plus une fenêtre. Un seul endroit le fait : `about_to_wait`, dans `crates/t3dd_platform/src/winit_backend.rs`. Ni `system_ui` ni l'éditeur ne le font plus. La boucle ne le fait qu'à sa vraie fin. Elle le refait à chaque tour jusqu'à son retour : un menu de la barre tenu ouvert la fait encore tourner, et winit ferme de nouveau les fenêtres. Dans l'éditeur, la boucle continue après l'arrêt du moteur : l'appel fait trop tôt garderait en mémoire les fenêtres d'AppKit fermées ensuite. L'essai `crates/t3dd_platform/tests/macos_loop.rs` le prouve : un programme sert deux moteurs l'un après l'autre, la fermeture d'une fenêtre la libère encore ensuite, et celle qu'un autre propriétaire tient survit à la fin de la boucle. **Limite** : « Quitter » d'AppKit (`terminate:`) ferme aussi les fenêtres, sans passer par ce point ; le processus finit aussitôt.

### Frontière non Rust de la fin sous macOS (règle 07, DEC-083)

**1. La recherche** (web et sources des crates, le 2026-12-26). Cherché : une voie sûre pour que la fermeture d'une fenêtre d'AppKit ne la libère pas.

**2. Pourquoi rien ne convient** :

| Piste | Ce qui l'écarte |
|-------|-----------------|
| `objc2-app-kit` 0.3.2, la version en place | Il lit le réglage par un appel sûr (`isReleasedWhenClosed`). Il l'écrit par un appel `unsafe`. |
| `winit` 0.30.13 | Il fait le même appel `unsafe`, pour ses seules fenêtres. À sa fin, il ferme aussi celles des autres. |
| Poser le réglage à la création de la fenêtre | AppKit crée lui-même la fenêtre qui dessine le verre d'un menu. Nous ne la créons pas. |

**3. Ce que l'`unsafe` enveloppe**, dans `crates/t3dd_metal_bridge/src/windows_at_exit.rs` :

| Appel | Invariant |
|-------|-----------|
| `NSWindow::setReleasedWhenClosed(false)` | L'appel exige qu'une fenêtre libérée par sa fermeture ne serve plus après. `false` retire cette libération : la fenêtre vit plus longtemps, jamais moins. Il se fait sur le fil principal, dans le tour qui finit la boucle. |

L'essai `crates/t3dd_platform/tests/macos_loop.rs` tient une fenêtre que sa fermeture libère (`HeldWindow`, dans `src/test_kit.rs`, option `test-support`). Elle est faite par `NSWindow::initWithContentRect_styleMask_backing_defer`, `unsafe` lui aussi. L'essai ne s'en sert plus après la fin de la boucle. Sans la protection, il est rouge.

### Frontière non Rust de la part Windows (règle 07, DEC-083)

**1. La recherche** (web, le 2026-12-25). Cherché : une bibliothèque Rust sûre qui ouvre un menu de Windows au-dessus d'une fenêtre donnée ; une version plus récente de `muda` ; une voie de `winit` ; une voie sûre pour fermer le menu.

**2. Pourquoi rien ne convient** :

| Piste | Ce qui l'écarte |
|-------|-----------------|
| `muda` 0.21.2, et 0.22.3 la plus récente (sources 9 et 10) | L'ouverture (`show_context_menu_for_hwnd`) est `unsafe` dans les deux. |
| `winit` 0.30.13, `show_window_menu` (source 11) | Sûr, mais ouvre le menu de la fenêtre (réduire, fermer), pas nos lignes. |
| `winapi-easy` 0.3.0 (source 13) | Son ouverture est sûre. Elle ne rend pas la ligne choisie : le choix part en message à la fenêtre, que `winit` ne nous montre pas sans pointeur brut. Elle demande aussi un paquet neuf, et une seconde écriture des lignes, contraire à DEC-265. |
| `winsafe` (source 14) | Ouvrir et lire le choix y est sûr. Tirer la fenêtre de sa poignée y est `unsafe` (`from_ptr`), et poster un message aussi. On pourrait lire sans `unsafe` la fenêtre au premier plan, mais ce n'est pas toujours la nôtre. Paquet neuf et seconde écriture des lignes. |
| Fermer par `set_enable` de `winit` (sources 8 et 11) | Sûr : désactiver la fenêtre envoie `WM_CANCELMODE`. Mais l'appel attend le fil principal, coupe le clavier et la souris de la fenêtre, et se perd si le menu n'a pas encore commencé. |
| Fermer par `EndMenu` (source 7) | Il ne ferme que le menu du fil qui l'appelle. Le nôtre est tenu. |

**3. Ce que l'`unsafe` enveloppe**, dans `crates/t3dd_win32_bridge/src/system_menu.rs` :

| Appel | Invariant |
|-------|-----------|
| `muda::ContextMenu::show_context_menu_for_hwnd` | La poignée est celle d'une fenêtre vivante. Elle est empruntée (`WindowHandle`) pour toute la durée de l'appel, sur le fil principal qui possède la fenêtre. |
| `PostMessageW(fenêtre, WM_CANCELMODE, 0, 0)` | Le message ne porte aucun pointeur. La fenêtre vient de l'ouverture en cours : la porte la retire avant que l'emprunt finisse. Une poignée morte rendrait une erreur, sans accès à la mémoire. |

La crate ne nomme aucun type du moteur. Elle est vide hors de Windows.

#### Le menu de la fenêtre avec les menus de l'application

**1. La recherche** (web, le 2026-12-26). Cherché : une bibliothèque Rust sûre qui ajoute des sous-menus au menu de fenêtre de Windows et rend le choix ; une version de `muda` qui le fait ; une voie de `winit`.

**2. Pourquoi rien ne convient** :

| Piste | Ce qui l'écarte |
|-------|-----------------|
| `muda`, 0.21.2 et le journal de ses versions (source 18) | Aucun appel ne touche le menu de la fenêtre. |
| `winit` 0.30.13, `show_window_menu` (source 11) | Sûr, mais il ouvre le menu et envoie lui-même le choix. Une ligne à nous partirait en `WM_SYSCOMMAND`, que `winit` ne nous montre pas. |
| `winsafe` (source 17) | `GetSystemMenu` y est sûr. Tirer la fenêtre de sa poignée y est `unsafe`. Paquet neuf. |
| Copier les six lignes de Windows dans un menu de `muda` | Sûr, mais ce serait notre menu : ses mots et ses états seraient écrits une seconde fois. |

**3. Ce que l'`unsafe` enveloppe**, dans `crates/t3dd_win32_bridge/src/window_menu.rs` :

| Appel | Invariant |
|-------|-----------|
| `GetSystemMenu`, `EnableMenuItem` | La fenêtre est empruntée vivante pour tout l'appel, sur son fil. Le menu rendu vit autant qu'elle. |
| `InsertMenuW`, `RemoveMenu` | Les sous-menus prêtés sont ceux d'un `muda::Menu` emprunté pour tout l'appel. Ils sont retirés avant la fin. `RemoveMenu` ne les détruit pas (source 16). Les mots vivent pendant l'appel, qui les copie. |
| `ClientToScreen`, `SetForegroundWindow`, `TrackPopupMenu` | La fenêtre et son menu sont vivants, comme ci-dessus. Le point vit pendant l'appel. |
| `muda` : `attach_menu_subclass_for_hwnd`, `detach_menu_subclass_from_hwnd` | `muda` garde l'adresse du menu entre les deux. Le menu est emprunté pour tout l'appel, et la procédure est retirée avant sa fin. |
| `SendMessageW(WM_COMMAND)`, `PostMessageW(WM_SYSCOMMAND)` | Les messages portent un numéro, aucune adresse. |

Pour les essais seuls, dans `src/test_support.rs` : `PostMessageW` (une touche), `SendMessageTimeoutW(MN_GETHMENU)`, `GetMenuItemCount`, `GetMenuStringW` et `GetMenuState`. Windows vérifie chaque numéro de fenêtre et de menu.

## Sources (macOS, API publiques seulement ; lues le 2026-12-24)

1. Ouvrir un menu : [`popUp(positioning:at:in:)`](https://developer.apple.com/documentation/appkit/nsmenu/popup(positioning:at:in:)). Rend vrai quand une ligne est choisie, faux quand le menu est fermé sans choix.
2. Fermer un menu : [`cancelTracking()`](https://developer.apple.com/documentation/appkit/nsmenu/canceltracking()). « Dismisses the menu and ends all menu tracking ».
3. La barre : [`mainMenu`](https://developer.apple.com/documentation/appkit/nsapplication/mainmenu), que l'application lit et change.
4. La bibliothèque des menus : [`muda`](https://docs.rs/muda), version 0.21 déjà prise par le dépôt ; un seul lecteur des clics par processus.

### Sources de la part Windows (lues le 2026-12-25)

5. Ouvrir un menu : [`TrackPopupMenu`](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-trackpopupmenu). Rend le numéro de la ligne choisie, ou zéro.
6. Fermer un menu : [`WM_CANCELMODE`](https://learn.microsoft.com/en-us/windows/win32/winmsg/wm-cancelmode). Le traitement par défaut « cancels internal menu processing ». [`PostMessageW`](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-postmessagew) pose un message dans la file du fil de la fenêtre, sans attendre.
7. [`EndMenu`](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-endmenu) : « Ends the calling thread's active menu ».
8. [`EnableWindow`](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-enablewindow) : désactiver une fenêtre envoie `WM_CANCELMODE` avant que l'appel rende la main.
9. [`muda::ContextMenu`](https://docs.rs/muda/0.21.2/x86_64-pc-windows-msvc/muda/trait.ContextMenu.html) : « The `hwnd` must be a valid window HWND ». Lu dans le source de la version 0.21.2.
10. [Le dépôt de `muda`](https://github.com/tauri-apps/muda/blob/dev/README.md), version 0.22.3 : l'appel y est encore `unsafe`.
11. `winit` 0.30.13, source de `show_window_menu`, de `set_enable` et de `listen_device_events` ([`ActiveEventLoop`](https://docs.rs/winit/0.30.13/winit/event_loop/struct.ActiveEventLoop.html)) : [`Window`](https://docs.rs/winit/0.30.13/winit/window/struct.Window.html), [extension de Windows](https://docs.rs/winit/0.30.13/winit/platform/windows/trait.WindowExtWindows.html).
12. [`PredefinedMenuItem::section_header`](https://docs.rs/muda/0.21.2/muda/struct.PredefinedMenuItem.html) : sous Windows, « rendered as a disabled menu item ».
13. [`winapi-easy` 0.3.0, `ui/menu.rs`](https://docs.rs/crate/winapi-easy/0.3.0/source/src/ui/menu.rs).
14. `winsafe` : [`HWND`](https://docs.rs/winsafe/latest/winsafe/struct.HWND.html), [`HMENU`](https://rodrigocfd.github.io/winsafe/src/winsafe/user/handles/hmenu.rs.html).

### Sources du menu de l'application sous Windows (lues le 2026-12-26)

15. [`GetSystemMenu`](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-getsystemmenu) : rend une copie du menu de la fenêtre ; « it can be modified ».
16. [`RemoveMenu`](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-removemenu) : « does not destroy the menu or its handle, allowing the menu to be reused ».
17. `winsafe`, [`HWND::GetSystemMenu`](https://docs.rs/winsafe/latest/winsafe/struct.HWND.html).
18. [Le journal des versions de `muda`](https://raw.githubusercontent.com/tauri-apps/muda/dev/CHANGELOG.md).
19. [Les menus de Windows et le clavier](https://learn.microsoft.com/en-us/windows/win32/menurc/about-menus) : Alt entre dans la barre et en sort ; Alt+Espace « Displays the window menu ».

## Choix du mainteneur

| Date | Question | Ses mots | Ce que cela fixe |
|------|----------|----------|------------------|
| 2026-12-24 | 13 : où va le menu de l'application sous Windows et Linux | « Icône à gauche (Recommandé) » | Choix (a). Une icône, à gauche de notre en-tête, ouvre le menu de fenêtre de Windows. Fichier, Édition… y sont ajoutés en sous-menus. Sous Linux : la barre du haut de l'écran sur KDE, notre propre menu sur GNOME. |
| 2026-12-24 | 19 : les surfaces du système sous Linux | « Les nôtres (Recommandé) » | Sous Linux, nous dessinons les menus du clic droit, les alertes et les bulles, chacun dans une petite fenêtre à part, jamais dans la fenêtre de l'éditeur. Nous dessinons aussi les boutons de fenêtre. Pour ce lot : les menus du clic droit. |
| 2026-12-26 | Les deux autres valeurs de `system_ui.app_menu.layout` : la barre classique de Windows, et les titres dessinés dans l'en-tête | « Garder les titres (Recommandé) » | L'icône reste le défaut. `drawn_titles` reste due. `system_bar` est retirée : elle ajoute une seconde barre sous notre en-tête. |
| 2026-12-25 | Pour nommer ces demandes en Rust, que fait un jeu ? | « Il ajoute system_ui » | Un jeu ajoute le module `system_ui`. |
| 2026-12-27 | Ce que montre Alt+Espace sous Windows | « Le menu de Windows seul (Recommandé) » | Alt+Espace ouvre le menu de la fenêtre de Windows, comme dans les autres programmes. Fichier, Édition… restent sur l'icône à gauche, Alt et F10. |

La part macOS n'écrit aucun code pour Windows ni pour Linux. La part Windows écrit le menu du clic droit de Windows (précisions 26 à 40), puis le menu de l'application (précisions 42 à 50). La ligne du plan reste ouverte pour ce qui est dû.

## Attend

- Question 13 : répondue le 2026-12-24 (voir « Choix du mainteneur »). Les deux menus de Windows sont écrits. Le reste est à écrire (précision 36).
- Les valeurs de `system_ui.app_menu.layout` (14.8) : répondu le 2026-12-26 (voir « Choix du mainteneur »). `drawn_titles` est à écrire.
- Ce lot et `apple-pont-L1` et `win32-pont-L1` se partagent `src/shell/**` des deux ponts (`002-boucle-d-image` A14, selon le tableau des fichiers possédés).

## Rapport

**La part macOS est codée. Des menus se sont ouverts et fermés dans une vraie fenêtre, sur une machine macOS de GitHub.** Aucune image n'est encore allée à l'écran par Metal pendant qu'un menu était ouvert. La part Windows sert le menu du clic droit et le menu de l'application (« Rapport de la part Windows », « Rapport du menu de l'application »). La part Linux n'est pas faite : le mainteneur a choisi sa forme le 2026-12-24 (« Choix du mainteneur »). Là, le service répond « non disponible » par son nom.

| Critère de fin | Résultat |
|----------------|----------|
| 1. Le menu du clic droit et la barre, d'une seule table | tenu : la barre et le menu sont relus dans AppKit (`tests/system_menus.rs`) ; le menu s'ouvre au-dessus d'une vraie fenêtre (`tests/context_menu.rs`, passage 51663375140) |
| 2. Essais nommés, faute vue rouge | les quatre essais sont verts, `context_menu_keeps_presenting` compris (passage 51663375140). **La promesse des images présentées à l'écran (14.7) est non tenue** : aucun essai n'a présenté par Metal pendant un menu. Les machines de GitHub n'ont pas de carte au niveau minimal du moteur. Le même jeu y est vert sur la réalisation de référence (`an_open_menu_keeps_the_images_presented`), sans image à l'écran. **La faute de `context_menu_keeps_presenting` n'a pas été vue rouge** ; la faute voisine l'a été sur `an_open_menu_keeps_the_images_presented` (0 image en 2 s, même passage) |
| 3. Rien au repos | tenu : `a_menu_at_rest_calls_nothing_and_allocates_nothing` ; le coût exact est en précision 22 |
| 4. Aucun `unsafe` neuf pour les menus de macOS | tenu ; un seul, pour la fin du programme, a son dossier |
| 5. Windows et Linux | tenu : tout compile, essai `menus_answer_on_every_system` |
| 6. Passe en fenêtre vraie | en partie : faite sur GitHub macOS, où un menu s'ouvre, se ferme, et rend un choix fait par une commande ; la passe à la main attend l'accord du mainteneur |

**Les reprises de la présentation qui portent sur ce lot** (14.17, point M4 et ses renvois 14.1, 14.10 et 14.12) :

| Point M4 | Résultat |
|----------|----------|
| La crate de frontière ne nomme aucun type du moteur (14.10, 14.12) | tenu : `pop_up_menu` (`crates/t3dd_metal_bridge/src/system_menu.rs`) prend la poignée de la fenêtre, le témoin du fil principal, un menu d'AppKit et deux nombres ; elle rend un booléen ou l'erreur de sa crate |
| Les contrats vivent dans `t3dd_platform` (14.1) | non tenu à la lettre : ils vivent dans `t3dd_system_ui` (précision 1). Un jeu qui ne prend pas `system_ui` ne peut donc pas nommer une demande de menu |
| Les fichiers du lot sont nommés (14.12) | tenu : tableau « Fichiers » |

**Contrôle par GitHub avant la relecture** (2026-12-24, tête `53cdc0eef`, `develop` compris) : Linux et macOS verts (passage 51547008726) ; Linux, macOS et Windows verts (passage 51547015447).

**Contrôle après la réunion avec les specs 405, 406 et 407** (2026-12-24) : macOS et Linux verts à la tête `bf6fceeee`, avant la réunion avec la spec 407 (passage 51657422671). Après elle, Linux vert à la tête `28ac51f1f` (passage 51663368540). Le contrôle de la tête finale est celui de la branche. Après la relecture, les trois systèmes sont verts à la tête `b7a882441` : macOS et Linux (passage 51682923079), Windows (passage 51682929187).

**Vraies fenêtres, GitHub macOS** (passage 51663375140, branche de mesure jamais fusionnée) : `context_menu`, `window_alert`, `window_file_dialog`, `window_header`, `window_popup` et `menu_keeps_presenting` verts. Dans le dernier, sur la réalisation de référence :

| Pendant 2 s | Images présentées | Plus long temps sans image |
|-------------|-------------------|----------------------------|
| menu fermé | 33 | 134 ms |
| menu ouvert | 38 | 110 ms |

Ces nombres montrent que le menu ne retient pas les images. Ils ne mesurent pas la vitesse du moteur : la machine est virtuelle et partagée.

**Fautes des corrections, vues rouges** :

| Faute posée | Essai | Passage |
|-------------|-------|---------|
| le fil qui présente attend le menu (0 image en 2 s) | `an_open_menu_keeps_the_images_presented` | 51663375140 |
| la fin de la boucle libère une fenêtre que son propriétaire tient (l'appel `leaving` retiré) | `the_end_of_the_loop_frees_no_window_another_owner_holds` | 51834777812 |
| l'appel de la fin jamais fait ; fait dès l'arrêt du module ; perdu avec la vie du module ; fait au premier tour seulement | `the_line_of_the_headers_is_told_the_loop_ends` | sur la machine de travail, 2026-12-25 |
| le refus d'un choix nomme la table de la barre | `the_menu_that_waits_is_listed_with_its_rows` | 51663375140 |
| le menu qui attend n'est pas dans la liste | `the_menu_that_waits_is_listed_with_its_rows` | 51663375140 |
| une fenêtre pas encore faite ferme le menu ; elle n'est pas regardée de nouveau | `a_menu_waits_for_a_window_that_is_not_made_yet` | 51663375140 |
| l'attente tient son fil jusqu'au bout | `a_wait_for_a_menu_is_cut_in_steps` | 51663375140 |
| un choix perdu n'est pas compté | `menu_choice_arrives_as_a_record` | 51663375140 |
| un menu laisse les surfaces ouvertes ; il va à la fenêtre de la surface ; il change de place | `a_change_of_the_owner_or_a_box_of_the_system_closes_its_surfaces` | 51665687096 |
| un menu s'ouvre avant que les surfaces soient cachées | `a_menu_opens_once_the_surfaces_it_closes_are_hidden` | 51665687096 |
| une alerte ou une boîte de fichiers laisse le menu ouvert | `a_box_of_the_system_closes_the_menu_of_the_right_click` | 51694087488 |
| les menus faits sont gardés en mémoire (2 menus et 8 lignes restent) | `system_menus` | 51694087488 |

**Fautes vues rouges avant ces corrections** (passages 51531873573 et 51547023893, branche jamais fusionnée) : les dix-huit essais neufs qui tournent sans fenêtre, et `system_ui_off_costs_nothing`, étendu aux menus. Les fautes des corrections de la relecture aussi, dans `tests/system_menus.rs` et les essais de la crate (passages 51568406029 et 51577724672). L'attente se prouve maintenant sans dépendre du rythme des fils, par `a_wait_ends_with_the_menu_and_says_pending_at_its_end` et `a_command_waits_until_the_menu_closes`. Le second est neuf et tourne sur tous les systèmes. `a_menu_of_the_right_click_is_awaited_by_a_command` garde le chemin complet, de la demande à la réponse.

**Ce que les essais ont fait corriger** : `muda` ne retire jamais un raccourci d'une ligne déjà faite. Un raccourci changé refait donc la barre.

**Ce que la relecture a fait corriger** :

- Un raccourci sans signe dans le système (`Meta+CapsLock`) refusait toute la barre. La ligne se montre maintenant sans raccourci.
- `app_menu_shown` restait vrai après l'arrêt, et pour une table demandée mais pas encore montrée.
- Avec `answers_kept` à 1, la réponse du menu d'avant se perdait.
- Un menu près du bord entre deux écrans changeait d'écran.
- Une image vide ou incomplète n'était pas refusée.
- La barre d'un autre propriétaire cachait nos tables suivantes. L'ancien menu « Aide » restait inscrit dans AppKit.
- Les essais d'attente ferment maintenant le menu seulement quand l'attente dort.
- Une alerte demandée pendant un menu du clic droit restait cachée jusqu'à la fermeture du menu (précision 25). Essai : `a_box_of_the_system_closes_the_menu_of_the_right_click`.
- Aucun essai ne prouvait que les objets d'AppKit d'un menu sont rendus. `tests/system_menus.rs` le prouve maintenant pour un menu fait puis lâché, sans l'ouvrir : le menu, son sous-menu et leurs lignes.

### Rapport de la part Windows

**Sous Windows, de vrais menus du clic droit se sont ouverts et fermés sur une machine de GitHub.** Deux touches envoyées par l'essai ont choisi une ligne, comme une personne. Le passage est 51737508224, sur la branche de mesure, jamais fusionnée.

La boucle présente encore des images pendant qu'un menu est ouvert (`an_open_menu_keeps_the_images_presented`) :

| Pendant 2 s, sous Windows | Images présentées | Plus long temps sans image |
|---------------------------|-------------------|----------------------------|
| menu fermé | 128 | 17,9 ms |
| menu ouvert | 128 | 17,7 ms |

**Ces images vont à la réalisation de référence, sans écran.** Il n'existe pas encore de réalisation Direct3D 12. L'essai prouve que le menu ne retient pas la boucle. Il ne prouve pas qu'une carte graphique présente à l'écran.

**Le menu ouvert ne prend presque pas de processeur.** Le total du programme passe de 0,06 s à 0,09 s pendant la seconde où le menu est ouvert (`context_menu_keeps_presenting`, même passage).

**La peinture pendant un menu ne prend pas le processeur.** À la lecture, `winit` 0.30.13 redemande une peinture chaque fois qu'il ne peut pas la rendre (`event_loop.rs`, `WM_PAINT`). On pouvait craindre une boucle sans fin. L'essai le dément sur Windows Server 2025 (passage 51750948240, branche de mesure) :

| Pendant une seconde, menu ouvert, peinture demandée | Mesure |
|------------------------------------------------------|--------|
| peintures rendues à la fenêtre | 1 |
| demandes de `winit` retirées par la boucle du menu, sans suite | 1 |
| processeur pris par le programme | 0 ms |
| témoin : un fil qui tourne sans repos exprès | 1219 ms |

La boucle du menu regarde la file avant de retirer un message. Ce regard suffit à effacer une demande sans zone à peindre. Aucun remède n'est donc écrit. L'essai `context_menu_keeps_presenting` garde ce fait : il échoue au-dessus de 500 ms.

**Les mouvements bruts de la souris** (précision 38), passage 51752133576. Un essai de la branche de mesure, non gardé, envoie 100 mouvements pendant chaque menu. Écoutés, 100 arrivent au moteur dès la fermeture du premier menu. Non écoutés, aucun n'arrive ; ceux faits hors des menus arrivent encore.

**Fautes vues rouges sous Windows**, au passage 51737508224, sauf si la ligne en dit un autre ou un essai de la relecture (passages 51750948240 et 51752133576) :

| Faute posée | Essai |
|-------------|-------|
| un menu fermé avant son ouverture se montre | `a_menu_closed_before_it_opens_never_shows` |
| la fermeture d'une demande ferme le menu d'une autre | `the_menu_open_alone_is_closed` |
| une ligne grisée reste active | `the_rows_read_back_from_windows_are_those_of_the_table` |
| le service se dit absent sous Windows | `menus_answer_on_every_system` |
| un en-tête à nous est accepté | `a_header_of_ours_is_said_unavailable` ; sans objet sous Windows depuis la part Windows de la spec 403 |
| les en-têtes se disent servis un instant, puis non disponibles (passage 51764119379, sous Linux) | `a_line_without_headers_never_says_them_served`, retiré avec `serve_line_without_headers` : les trois systèmes servent les en-têtes depuis la part Windows de la spec 403 |
| la lecture de la fenêtre attend le menu (717 ms sans image) | `context_menu_keeps_presenting` |
| la fermeture ne poste rien (passage 51747408999) | `context_menu_keeps_presenting` et `an_open_menu_keeps_the_images_presented` : chacun s'arrête à 90 s et dit que le menu tient le fil principal |
| une fermeture en retard efface la plus récente | `a_menu_closed_before_it_opens_never_shows` |
| l'écoute de la souris n'est pas rendue après le menu | `the_motions_of_the_mouse_are_not_heard_under_a_menu_alone` |
| le fil principal ne se repose pas (1219 ms) | `context_menu_keeps_presenting` |
| le choix de la personne n'est pas rendu | `context_menu_keeps_presenting` |
| le fil qui présente attend le menu (0 image en 2 s) | `an_open_menu_keeps_the_images_presented` |

**Limites connues** :

- **L'éditeur n'est pas essayé avec un menu de Windows, et cette part est due.** Aucun geste de l'éditeur n'ouvre ce menu : seule la commande y mène. L'éditeur dessine sur le fil principal, à la demande. Ses images attendent donc la fermeture du menu. Une peinture demandée par Windows pendant le menu peut même se perdre (« La peinture pendant un menu »). Il faut dessiner l'éditeur hors du fil principal, et redemander une image de chaque fenêtre après le menu.
- Si un menu se termine à l'instant où une commande le ferme, `WM_CANCELMODE` arrive après lui. Hors d'un menu, ce message arrête seulement une capture de la souris en cours.
- Les limites de `muda` sont en précision 34.

**L'essai à faire sur un vrai Windows** :

1. Lance `cargo test -p t3dd_system_ui --test context_menu` avec `T3DD_WINDOW_LOOP_TESTS=1`. Ne touche ni la souris ni le clavier.
2. Lance un jeu qui prend `system_ui`. Demande un menu par `system_ui.context_menu.create`.
3. Vérifie que le menu a l'aspect de Windows, en thème clair et en thème sombre.
4. Vérifie que son coin est sous le pointeur, à 100 %, à 150 % et sur deux écrans d'échelles différentes.
5. Ouvre un menu près du bord bas et du bord droit. Vérifie qu'il reste entier à l'écran.
6. Choisis une ligne à la souris, puis une autre au clavier. Vérifie la ligne rendue par `system_ui.context_menu.wait`.
7. Clique hors du menu, puis appuie sur Échap. Vérifie que chaque menu se ferme sans choix.
8. Ferme un menu ouvert par `system_ui.context_menu.destroy`.
9. Quand Direct3D 12 existe, vérifie que l'image bouge encore pendant le menu.

### Rapport du menu de l'application sous Windows

**Sous Windows, l'icône ouvre le menu de fenêtre de Windows, avec Fichier et Édition en tête.** L'essai `caption_buttons` le prouve dans une vraie fenêtre, sur une machine de GitHub (passage 51912506058). Il joue la même suite avec les boutons de l'interface, puis avec ceux de Windows :

| Geste de l'essai | Résultat |
|------------------|----------|
| un clic sur l'icône | nos deux menus, un trait, les sept lignes de Windows |
| Bas, Entrée, Entrée | « Save » est choisie, avec l'origine « personne » |
| un second clic sur l'icône | le menu se ferme et reste fermé |
| `system_ui.app_menu.open`, `.close`, `system_ui.menu.simulate` | le menu s'ouvre, se ferme, et rend le choix d'une commande |
| Alt seul, F10 | le même menu |
| Alt+Espace | le menu de Windows, sans les nôtres |
| Alt+W | rien |
| Agrandir, puis Restaurer, par le menu | la fenêtre obéit ; « Déplacer » est grisé quand elle est agrandie |
| la table retirée | le menu de Windows, sans reste des nôtres |

**Fautes vues rouges** (branche de mesure, jamais fusionnée) :

| Faute posée | Essai | Passage |
|-------------|-------|---------|
| la place de l'icône non lue ; le réglage `layout` non lu | `the_icon_and_the_second_click_open_the_menu_the_setting_says` | 51905746752 |
| le réglage `by_keys` non lu ; le pointeur tenu non regardé | `the_keys_open_it_unless_the_game_has_them` | 51905746752 |
| rien ne s'ouvre sans table | `without_menus_of_the_application_the_icon_opens_that_of_the_window` | 51905746752 |
| le choix d'une commande laisse le menu ouvert | `the_menu_of_the_application_says_its_choice_and_closes_by_command` | 51905746752 |
| deux menus à la fois | `one_menu_is_open_over_the_windows` | 51905746752 |
| une autre touche n'annule pas ; la souris non plus ; Maj non regardée ; un relâcher perdu bloque la touche | `the_keys_of_windows_alone_open_the_menu_once_up` | 51912506058 |
| « Taille » reste actif dans une fenêtre de taille fixe | `the_rows_of_a_window_are_those_it_can_do` | 51905746752 |
| les touches tenues non relâchées à l'ouverture d'un menu | `a_menu_of_the_system_releases_the_keys_held` | sur la machine de travail, 2026-12-26 |
| l'appui pris par l'en-tête non entendu ; Alt gardé pendant un menu ; Alt+Espace non entendu | `the_header_and_a_menu_let_go_of_the_keys_held` | sur la machine de travail, 2026-12-26 |
| la ligne « Réduire » non rendue active | `the_rows_of_a_window_are_those_it_can_do` | 51929418735 |
| l'ouverture acceptée sous macOS | `menus_answer_on_every_system` | sur la machine de travail, 2026-12-26 |
| nos menus restent dans celui de Windows ; le choix n'est pas rendu ; les touches n'ouvrent rien | `caption_buttons` | 51905746752 |
| la ligne de Windows ne fait rien ; « Déplacer » reste actif ; l'appui sur l'icône laissé à `winit` | `caption_buttons` | 51912506058 |

**Ce que l'essai a fait corriger** :

- Alt+Espace était pris pour une touche que `winit` garde. Windows ouvre en fait son menu lui-même. Notre code de cette touche est retiré.
- Une garde retirait de la file le clic qui ferme le menu. Sans elle, le menu ne se rouvre pas : quatre jeux de l'essai le montrent, deux par sorte de boutons. La garde et son appel `unsafe` sont retirés.

**Non essayé dans une vraie fenêtre** : `layout: menu_button`, le menu du second bouton avec nos menus, une fenêtre à barre de titre de Windows, le plein écran, deux écrans d'échelles différentes.

**L'essai à faire sur un vrai Windows** :

1. Lance `T3DD_WINDOW_LOOP_TESTS=1 cargo test -p t3dd_system_ui --test caption_buttons`. Ne touche ni la souris ni le clavier.
2. Lance un jeu qui dessine son en-tête. Donne des menus par `system_ui.app_menu.set`. Publie l'icône en zone `window_menu`.
3. Clique l'icône. Vérifie que le menu est sous elle, à 100 % et à 150 %, en thème clair et en thème sombre.
4. Clique le second bouton sur l'en-tête. Vérifie que le menu est sous le pointeur.
5. Mets `system_ui.app_menu.layout` à `menu_button`. Vérifie que l'icône ouvre nos menus seuls.
6. Tiens Alt et fais glisser la souris dans la vue. Vérifie qu'aucun menu ne s'ouvre.

### L'essai à faire dans une vraie fenêtre (macOS)

1. Sur un Mac avec un écran et une carte au niveau minimal du moteur, lance `T3DD_WINDOW_LOOP_TESTS=1 cargo test -p t3dd_system_ui --test context_menu`. Lance ensuite `T3DD_WINDOW_LOOP_TESTS=1 cargo test -p p2-fenetre --test menu_keeps_presenting`. Vérifie qu'il écrit « the images go to the screen, by Metal ».
2. Ne touche ni la souris ni le clavier. Un menu s'ouvre une seconde, se ferme, puis un second s'ouvre et se ferme.
3. Lance ensuite un jeu qui prend `system_ui` et dont l'image bouge. Demande un menu par `system_ui.context_menu.create`.
4. Vérifie à l'œil que l'image bouge encore pendant que le menu est ouvert.
5. Choisis une ligne à la souris, puis une autre au clavier. Vérifie que `system_ui.context_menu.wait` rend la bonne ligne.
6. Ouvre un menu près du bord bas et du bord droit. Vérifie qu'il reste entier à l'écran.
7. Montre une barre par `system_ui.app_menu.set`. Vérifie « Fenêtre », « Aide », un raccourci et une coche, puis rends la barre.
8. Grise un menu dont une ligne active a un raccourci. Vérifie que ce raccourci ne choisit rien.
9. Avec deux écrans, pose la fenêtre à cheval. Vérifie que le menu s'ouvre sous le pointeur, de chaque côté.
10. Ouvre un menu du clic droit. Demande une alerte par `system_ui.alert.create`. Vérifie que le menu se ferme et que l'alerte se montre.
11. Tiens un menu de la barre ouvert. Demande un menu par `system_ui.context_menu.create`. Vérifie que le programme répond encore et que la barre reste entière.
12. Ouvre un menu du clic droit, puis arrête le jeu par une commande. Vérifie que le menu se ferme et que le programme finit.

**Le plantage du 2026-12-25**, sur un Mac sous macOS 27.2 : SIGSEGV 3 fois sur 3 à l'arrêt du jeu, juste après la fermeture d'un menu (précision 41). GitHub n'a que macOS 26, où le même essai ne plante pas, même sans la correction. La preuve de GitHub porte donc sur la cause seule : la fermeture faite par winit.

**L'essai sur ce Mac, avec la correction** (2026-12-25 à 22 h 28, macOS 27.2, Apple M2 Max, tête `35b9a5e65`) : `menu_keeps_presenting`, avec `T3DD_WINDOW_LOOP_TESTS=1`, 6 lancements, 6 verts. Avant la correction, la même suite donnait 3 SIGSEGV sur 6.

| Menu ouvert, pendant 2 s | Sur les 6 lancements |
|--------------------------|----------------------|
| images présentées | 239 à 241 |
| plus long temps sans image | 13,5 à 16,2 ms |
| fenêtre cachée | jamais |

Depuis cette tête, la relecture a changé le moment de l'appel : à la vraie fin de la boucle seulement (précision 41). Une fenêtre découverte pendant qu'un menu est ouvert dessine tout de suite : tant que le menu est ouvert, aucune fenêtre n'est tenue pour couverte, car l'avis du système ne vient qu'à la fermeture. À la fermeture, la boucle relit l'état de chaque fenêtre (011 §3.7). **À relancer sur ce Mac** : `menu_keeps_presenting`, plusieurs fois.

**Reste, pour toute la spec** :

- La passe à la main sous macOS, dont les images à l'écran par Metal ; la passe à la main sur un vrai Windows.
- La faute de `context_menu_keeps_presenting`, à voir rouge sous macOS. Elle est vue rouge sous Windows.
- Le temps tenu par un menu de la barre, à compter.
- Sous Windows : la valeur `drawn_titles` de `system_ui.app_menu.layout` (précision 47). Les deux menus sont écrits.
- L'icône à gauche de l'en-tête de l'éditeur, quand l'éditeur tournera sous Windows (spec 358).
- Sous Linux : les menus que nous dessinons, selon « Choix du mainteneur ».
- Sous Linux : les alertes, dans leur spec.
- L'emploi de ces menus par l'éditeur (spec 358).
- L'éditeur dessiné hors du fil principal, avec une image de chaque fenêtre redemandée après le menu (spec 358).
