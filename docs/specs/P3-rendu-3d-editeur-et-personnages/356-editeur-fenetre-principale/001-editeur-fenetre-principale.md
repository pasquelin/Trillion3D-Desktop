# 356 — `editeur-fenetre`

- **Famille** : P3b
- **État** : EN PARTIE FAIT (fusionné le 2026-12-23) ; deux points de plus sur la branche du lot (2026-12-24) ; le reste est sous « Pas encore fait »
- **Ce que c'est** : pas 8

## Ce que la spec 357 laisse à celle-ci

La spec 357 servait l'en-tête par `t3dd_system_ui::SoleHeader`, dans la boucle de l'éditeur. Ce pas doit :

1. Donner l'en-tête à la boucle du module `window`, et retirer `SoleHeader`. **Fait.**
2. Inscrire dans l'éditeur les commandes `system_ui.status`, `system_ui.buttons.*` et `system_ui.header.get`, promises par la spec 403. **Fait.**


## Précision : l'éditeur et le conducteur dans le même hôte

L'éditeur et le conducteur du moteur vivent dans un seul hôte. Les modules qui présentent peuvent ainsi afficher dans la fenêtre de l'éditeur.

| Ce que l'éditeur demande à la fenêtre | Ce que `t3dd_platform` donne | Ce qui manque |
|---|---|---|
| Une boucle sur le fil principal, à côté du conducteur | Le module `window` et sa réalisation, à choisir (`WindowModule::new`) | Rien : l'éditeur donne sa boucle |
| Sa fenêtre principale connue des modules | `window.create`, l'identité de la fenêtre, sa tenue partagée | Rien : l'éditeur prête sa fenêtre |
| L'en-tête et ses boutons | `system_ui` sur la boucle du module | Rien : la boucle dit à l'en-tête les moments, le pointeur et les pressions |
| Le signe d'une touche, la place du pointeur, les fenêtres filles | Les événements de la boucle (`PlatformEvent`), les fenêtres du système (`NativeWindows`) et leurs filles | Rien : l'éditeur prête chacune de ses fenêtres au module |

- L'hôte démarre sur son fil. Le fil principal reçoit ensuite le moteur (`Engine::given_to_main`) et fait tourner la boucle.
- Les commandes de l'éditeur ont leur piste, à côté de celle du conducteur (spec des commandes, §3.5.1).
- Le monde du moteur commence en pause (`EngineBuilder::paused`). Raison : l'éditeur au repos ne calcule rien.
- Les modules `input`, `window` et `system_ui` tournent. Les autres sont seulement déclarés, jusqu'à la présentation par le moteur (pas 9).
- Si le module `window` est éteint au démarrage, l'hôte sert seulement les réglages. L'éditeur fait alors tourner sa boucle seul.
- Si le moteur s'arrête, l'éditeur reste ouvert et le dit dans son journal. Le registre du moteur refuse alors tout appel : l'éditeur continue sur son propre registre, comme sans hôte. La personne peut donc enregistrer sa scène et fermer la fenêtre.
- La fenêtre principale se montre quand ses boutons sont sur la ligne de l'en-tête. L'attente de l'hôte et celle des boutons, ensemble, ne dépassent pas `editor.engine_host.start_wait_ms`. Après ce délai, la fenêtre se montre et le journal des événements le dit.
- Le module `system_ui` donne son service à l'éditeur (`SystemUiModule::new`). Raison : l'éditeur dessine hors du monde du moteur.
- Sans le module `window` ou sans `system_ui`, les boutons restent là où le système les met. L'en-tête déplace quand même la fenêtre. Si `system_ui` s'allume après le départ, il sert l'en-tête à l'ouverture suivante de l'éditeur.
- Le module `window` reçoit la fenêtre principale par la seule demande de l'éditeur. S'il la lâche, l'éditeur la redemande aussitôt.
- Les panneaux détachés s'ouvrent après la fenêtre principale.
- Le travail qui fait un monde, celui qui lâche l'ancien, la lecture d'un projet et la lecture d'un dossier sont des tâches de l'ordonnanceur de l'hôte. Sans hôte, si l'ordonnanceur refuse, ou si la tâche d'avant travaille encore, un fil nommé fait le travail. Raison : un disque muet ne retient pas l'ouverture d'une scène.
- Les bandes de la vue sont des tâches de l'ordonnanceur de l'hôte. Le fil principal dessine aussi : il n'attend que les bandes déjà commencées. Sans hôte, ou si l'ordonnanceur s'arrête, des fils de l'éditeur aident à la place.
- À la fermeture, l'éditeur attend la fin du moteur au plus le délai d'arrêt de l'hôte (`engine.stop.user_files_budget_ms` et `editor.engine_host.stop_margin_ms`). Après ce délai, le programme finit et le dit : un disque muet ne le garde pas ouvert sans fenêtre.
- Un hôte démarré sur un autre projet que celui de l'éditeur s'arrête avant le suivant. Son moteur ne tourne pas encore : l'éditeur ne lui demande rien et n'attend aucune réponse.
- L'éditeur entend chaque événement de sa boucle avant le module `window`. Il ne donne au module que l'état de la fenêtre prêtée : taille, échelle, place, focus, visibilité.
- L'éditeur ne lit pas ses événements par la ligne du module (`EventLine`). Raison : cette ligne se ferme avec le moteur, et l'éditeur reste ouvert sans lui. Choix du mainteneur, 2026-12-23 : « Oui, par la boucle ».
- Une fenêtre se fait ou se ferme à la fin d'un tour de la boucle, jamais pendant un événement.
- Ses listes et ses menus sont des filles « menu ». Ses bulles sont des filles « bulle ». Le choix d'une couleur et un panneau sorti de sa zone sont des filles « palette ».
- Les réglages et les autres fenêtres de l'éditeur restent des fenêtres ordinaires : la fenêtre principale peut passer devant.
- Une fille se ferme avant la fenêtre d'où elle s'ouvre.
- Un champ lit le signe d'une touche avec la touche. Avec Commande ou Contrôle, une touche n'écrit rien. La saisie composée du système reste au pas 5.
- Une palette se cache avec la fenêtre d'où elle s'ouvre, quand la personne la réduit. Elle revient avec elle.
- Une palette qui ne change pas de taille n'a que le bouton qui ferme.
- L'éditeur fait lui-même chaque fenêtre, puis la prête au module `window`, comme la principale. Raison : une fenêtre reste ouverte si le moteur s'arrête.
- `window.list` dit donc toutes les fenêtres de l'éditeur. Un menu s'y nomme « menu », une bulle « tooltip » : ces fenêtres n'ont pas de titre.
- Par `window.set`, un programme peut placer une fenêtre prêtée, lui donner le focus et, si elle change de taille, la redimensionner. La fenêtre principale est comprise. Son titre et sa visibilité restent à l'éditeur. Un menu et une bulle ne changent pas.
- Une taille demandée ne descend pas sous la taille minimale de la fenêtre. Une fenêtre en plein écran refuse une place et une taille : l'écran les donne.
- `window.get` dit chaque changement refusé et sa raison (`refused`), quand `waiting` est faux. L'événement `window.change_refused` le dit aussitôt.
- Par `window.destroy`, un programme demande la fermeture d'une fenêtre, comme par son bouton. Si l'éditeur la garde ouverte, il la prête à nouveau. Un menu et une bulle n'ont pas de bouton : l'éditeur seul les ferme. `window.destroy` les refuse avec sa raison (`window.program_closes`), et `window.list` le dit (`own_close`).
- `window.destroy` refuse aussi la fenêtre principale, avec la même raison. `editor.app.close` ferme l'éditeur et dit d'abord ce qui n'est pas enregistré. Raison : le module la lâchait, l'éditeur la prêtait à nouveau, et la réponse la disait détruite alors qu'elle restait ouverte.
- Un menu et une bulle fermés gardent leur fenêtre, cachée, pour les suivants. `window.list` ne les dit donc que visibles.
- L'éditeur dessine lui-même dans toutes ses fenêtres sauf la principale (`WindowPlacement::own_surface`). Le module `present` ne leur donne donc ni sortie, ni fil, ni image. `window.list` le dit (`own_surface`).
- Une fenêtre que le module refuse (table pleine, `window.max`) marche quand même. Le journal des événements dit la raison une fois. L'éditeur la redemande quand une autre fenêtre se ferme.
- Un seul dossier se lit à la fois. Le dernier dossier demandé pendant une lecture se lit ensuite.

## Pas encore fait

Le pas 8 n'est pas fini. Il reste, sur la branche `lot/editeur-changer-de-projet` :

- Redémarrer l'hôte pendant que l'éditeur tourne, à l'ouverture d'un autre projet (`editor.project.open`). D'ici là, l'hôte démarre sur ce projet à l'ouverture suivante de l'éditeur.

### Pourquoi le redémarrage de l'hôte demande son propre lot

| Fait lu dans le code | Conséquence |
|---|---|
| `MainThreadEngine::run` garde le fil principal, du départ de la boucle du système à sa fin (`t3dd_engine/src/run/main_thread.rs`) | Un second moteur ne reçoit pas le fil principal tant que la boucle du premier tourne |
| `WinitBackend::run` prend la boucle du système et la rend finie ; le système n'en permet qu'une par processus | L'éditeur ne peut ni refaire sa boucle, ni l'appeler dans elle-même |
| `run_app_on_demand` de `winit` relance une boucle, mais sa documentation dit qu'aucun état de fenêtre ne passe d'un tour à l'autre | Les fenêtres ouvertes de l'éditeur seraient hors du contrat de `winit` |
| Le premier moteur ferme le fichier du journal après sa boucle (`after_the_end`) | Il fermerait le fichier du second, s'ils se recouvraient |
| La session, l'en-tête, le débogage, l'accord d'une IA et l'écran tiennent le registre du moteur | Chacun doit lâcher l'ancien registre et prendre le nouveau, sans perdre ce qui n'est pas enregistré |

Voie proposée, à valider par le mainteneur :

1. Le moteur donne sa boucle par pas : commencer, servir un tour, finir. Il ne garde plus le fil principal.
2. L'éditeur fait tourner la boucle du système de son ouverture à sa fermeture. Il sert le moteur présent à chaque tour.
3. À l'ouverture d'un projet, l'éditeur continue sur son propre registre, arrête l'ancien moteur hors de l'image, puis démarre l'autre.
4. Quand le nouvel hôte sert, la session prend son registre. S'il ne démarre pas, l'éditeur continue seul et le dit.

## Rapport

**Événements et fenêtres filles, 2026-12-23.** L'éditeur lit ses événements par la boucle de `t3dd_platform`. Ses
menus, ses bulles, le choix d'une couleur et ses panneaux sortis sont des fenêtres filles.

- **Relecture complète** : faite par un agent neuf, sur le lot et sur ses réunions avec la vue 3D et le repos.
- **Défauts trouvés et corrigés** : la fenêtre principale figée après une réduction ; une fille cachée qui
  dessinait encore ; le journal sorti et réduit qui faisait dessiner la fenêtre principale sans fin.
- **GitHub** : macOS, Linux et Windows verts sur la tête relue ; macOS et Linux verts sur la réunion avec
  `develop`.
- **Pas essayé** : aucune fenêtre n'a été ouverte. Les trois défauts corrigés sont établis par lecture.
- **Défauts connus, suivis** : #256 (une fenêtre couverte puis réduite) et #261 (quatre défauts mineurs).

**Fenêtres prêtées au module `window` et bandes sur l'ordonnanceur, 2026-12-24.** Deux points sur trois sont faits.
Le redémarrage de l'hôte reste à faire : il demande son propre lot et un choix du mainteneur (« Pas encore fait »).

| Promesse | État | Fichier | Essai |
|---|---|---|---|
| `window.list` et `window.*` connaissent toutes les fenêtres de l'éditeur | tenue | `t3dd_editor/src/app/lent_windows.rs`, `app/hosted.rs` | `the_module_window_lists_every_window_of_the_editor` |
| Une fenêtre reste ouverte si le moteur s'arrête | tenue | `t3dd_editor/src/app/lent_windows.rs`, `app/hosted.rs` | `the_windows_of_the_editor_stay_open_once_its_engine_stopped` |
| Le moteur ne présente rien dans une fenêtre que l'éditeur dessine | tenue | `t3dd_platform/src/client.rs`, `t3dd_present/src/module.rs` | `a_window_with_a_surface_of_its_program_takes_no_output` |
| Les bandes de la vue sont des tâches de l'ordonnanceur | tenue | `t3dd_editor/src/bands.rs` | `the_bands_are_drawn_by_tasks_of_the_scheduler_of_the_host` |
| L'attente d'une bande n'alloue rien | tenue | `t3dd_editor/src/bands.rs` | `a_wait_for_a_band_handed_back_late_allocates_nothing_even_the_first_of_a_thread` |
| Les autres fils dédiés du §5 sont sur l'ordonnanceur | en partie : certains restent dédiés, chacun avec sa raison au §5 | `t3dd_editor/src/answering.rs` | essais d'avant |
| Redémarrer l'hôte à l'ouverture d'un projet | non tenue | aucun | aucun |

Fautes posées sous macOS, sur une branche supprimée depuis. Les dix sont rouges :

| Faute | Ce que l'essai dit |
|---|---|
| Une fenêtre demandée au module n'est pas suivie | la liste n'a que la fenêtre principale |
| Un titre changé n'est pas redit | la liste garde l'ancien titre |
| `window.destroy` n'est pas transmis à l'éditeur | aucune fermeture demandée à l'éditeur |
| Le module ferme lui-même la fenêtre | une autre fenêtre que le menu se ferme |
| Un programme renomme une fenêtre | « the editor alone names it » |
| Le suivi alloue à chaque tour | des allocations au repos |
| Aucune tâche n'est postée | les tâches ne dessinent pas toutes les bandes |
| Aucun fil n'aide quand l'ordonnanceur s'arrête | « threads help instead » |
| L'attente passe par un canal de la bibliothèque standard | l'attente alloue |
| Une fenêtre dessinée par son programme reçoit une sortie | une sortie existe pour elle |

- **GitHub** : Linux et Windows sont verts sur 9ef8e14e9. macOS y a montré deux défauts, corrigés ensuite : un
  fil d'aide qui allouait à son premier dessin tardif, et un texte de refus écrit hors de son unique fonction. Le
  passage de la tête de la branche dit l'état final.
- **Pas essayé** : aucune fenêtre n'a été ouverte. Aucune mesure d'images par seconde n'a été faite.
- **Relecture complète** : faite par un agent neuf. **Conformité** : faite par un agent neuf. Ses écarts sont
  corrigés plus bas ; les corrections attendent leur relecture.
- **Défauts trouvés et corrigés** : une fenêtre ouverte à la fermeture d'un menu était prise pour ce menu, car le
  système lui donne la même identité ; le focus reçu avant le prêt n'était pas dit ; une fenêtre refusée ne se
  redemandait pas ; l'essai de la bande rendue tard pouvait dessiner cette bande dans le fil qui attend.

**Écarts de la conformité corrigés, 2026-12-24.**

| Écart | Correction | Essai |
|---|---|---|
| Un programme ne lisait ni le refus de `window.set` ni sa raison | `window.get` et `window.list` donnent `refused` (changement, code, raison) ; l'événement `window.change_refused` le dit ; la réponse de `window.set` nomme `asked_values` ce qui est demandé | `a_change_refused_is_said_with_its_reason`, `the_module_window_lists_every_window_of_the_editor` |
| La fenêtre principale refusait position, taille et focus | elle les prend, jamais sous sa taille la plus petite ; en plein écran, elle refuse place et taille avec sa raison | `the_main_window_takes_a_place_a_size_and_the_focus` |
| `window.destroy` sur un menu ou une bulle ne fermait rien, sans le dire | refus `window.program_closes`, avec sa raison ; `own_close` le dit dans la liste | `a_window_its_program_closes_is_refused_to_a_command` |

Fautes posées sur une branche supprimée depuis, vues rouges :

| Faute | Ce que l'essai dit |
|---|---|
| Le refus du système n'est pas gardé | aucune ligne dans `refused` |
| La fenêtre ne dit plus que son programme la ferme | `window.destroy` est accepté |
| La taille la plus petite est oubliée | la fenêtre principale descend sous elle |

- **GitHub**, tête 70215fb22 : macOS et Linux verts (passage 51611434228) ; Windows et Linux verts (passage
  51611434617). Le passage macOS de ce second contrôle a un essai rouge, `lockstep_output_is_a_function_of_image_number`,
  vert dans le premier sur le même code : c'est le défaut connu de l'issue #187.
- **Auto-essai** (`--self-test`) sur la machine de travail : 322 étapes sur 322, trois lancements sur trois.
- **Pas essayé** : les gestes de la liste ci-dessous, à la main.

Essais à faire dans l'éditeur ouvert :

1. Ouvre l'éditeur, puis ses réglages, puis le choix d'une couleur.
2. Appelle `window.list`. Vérifie que chaque fenêtre ouverte a sa ligne, avec son titre.
3. Ouvre un menu, puis appelle `window.list`. Vérifie la ligne « menu ». Ferme le menu : la ligne part.
4. Appelle `window.set` avec une position pour les réglages. Vérifie que la fenêtre se déplace.
5. Appelle `window.set` avec un titre pour les réglages, puis `window.get`. Vérifie le refus et sa raison dans `refused`.
6. Appelle `window.destroy` pour les réglages. Vérifie qu'ils se ferment comme par leur bouton.
7. Agrandis la vue et déplace la caméra. Vérifie que l'image reste fluide et entière.
8. Laisse l'éditeur au repos une minute. Vérifie dans le Moniteur d'activité qu'il ne calcule presque rien.
9. Ouvre un autre projet. Vérifie qu'il s'affiche. Son hôte ne démarre qu'à l'ouverture suivante de l'éditeur.
