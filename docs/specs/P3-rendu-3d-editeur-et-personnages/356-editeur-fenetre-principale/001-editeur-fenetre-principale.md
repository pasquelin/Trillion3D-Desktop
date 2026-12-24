# 356 — `editeur-fenetre`

- **Famille** : P3b
- **État** : FAIT (premiers pas fusionnés le 2026-12-23) ; trois points de plus sur les branches des lots (2026-12-24)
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
- Par `window.set`, un programme peut placer une fenêtre prêtée, lui donner le focus et, si elle change de taille, la redimensionner. Son titre et sa visibilité restent à l'éditeur. Un menu et une bulle ne changent pas.
- Par `window.destroy`, un programme demande la fermeture d'une fenêtre, comme par son bouton. Si l'éditeur la garde ouverte, il la prête à nouveau. Un menu et une bulle n'ont pas de bouton : ils restent ouverts, et l'éditeur seul les ferme.
- L'éditeur dessine lui-même dans ses fenêtres filles (`WindowPlacement::own_surface`). Le module `present` ne leur donne donc ni sortie, ni fil, ni image.
- Une fenêtre que le module refuse (table pleine, `window.max`) marche quand même. Le journal des événements dit la raison une fois. L'éditeur la redemande quand une autre fenêtre se ferme.
- Un seul dossier se lit à la fois. Le dernier dossier demandé pendant une lecture se lit ensuite.

## Changer de projet sans fermer l'éditeur

Quand la personne ouvre un autre projet, le moteur redémarre avec ce projet. L'éditeur et ses fenêtres restent ouverts.

### Voie choisie et preuves

L'éditeur garde la boucle du système, de son ouverture à sa fermeture. Le moteur sert sa boucle tour par tour. L'éditeur arrête un moteur, puis en démarre un autre.

| Fait lu | Conséquence |
|---|---|
| `winit` 0.30.13, `src/event_loop.rs` : la boucle se crée « only once per application » ; une seconde création rend `RecreationAttempt` | L'éditeur ne refait pas sa boucle |
| `winit` 0.30.13, `src/platform/run_on_demand.rs` : « No Window state can be carried between separate runs of the event loop » ; iOS et le web n'ont pas cette extension | Relancer la boucle sort les fenêtres ouvertes de leur contrat : voie écartée |
| `MainThreadEngine::run` garde le fil principal jusqu'à la fin de la boucle | L'éditeur prend la boucle du moteur et la sert lui-même |
| Le moteur ferme le fichier du journal après sa boucle | Deux moteurs ne vivent jamais en même temps |

### Ce qui change

| Crate | Changement |
|---|---|
| `t3dd_module` | Une boucle du fil principal (`MainThreadLoop`) dit son type (`Any`). Celui qui la reçoit peut donc la reconnaître et la servir par tours. |
| `t3dd_engine` | `MainThreadEngine` gagne une seconde façon de tourner : partir, prendre la boucle, savoir si le moteur a fini, rendre l'issue. `run` et `stop` ne changent pas. |
| `t3dd_platform` | Le module `window` se sert aussi par tours : ouvrir, servir un tour, fermer. Les deux façons emploient les mêmes fonctions d'ouverture et de fermeture. |
| `t3dd_editor` | L'éditeur fait tourner la boucle du système lui-même. Il sert le moteur présent, ou aucun. Un moteur prend la place d'un autre entre deux tours. |
| `t3dd_command` | Une commande peut répondre `pending` et nommer la lecture qui dit son issue (`after_pending`). Ce champ existe déjà dans le format. |
| `t3dd_cli` | Le relais de l'IA suit cette issue, à travers le changement de moteur. |

Les deux dernières crates s'ajoutent à la liste de départ. Raison : sans elles, l'IA ne reçoit pas de réponse vraie.

### Ce qui ne change pas pour un jeu livré

- Un jeu appelle `Engine::run` ou `MainThreadEngine::run`, comme avant. Sa boucle ne passe par aucun détour de plus à chaque tour.
- Le service par tours n'est appelé que par l'éditeur. Un jeu ne l'exécute jamais.
- Au démarrage, un moteur qui donne le fil principal crée une cellule vide de plus. C'est le seul ajout, hors de toute image.

### Déroulement

| Étape | Ce que fait l'éditeur | Ce que voit la personne |
|---|---|---|
| Lecture | Lit le dossier hors de l'image. Le moteur présent tourne encore. | La vue d'avant ; la barre d'état dit « Ouverture du projet… » |
| Arrêt | Passe sur son propre registre, lâche tout ce qui tient l'ancien moteur, lui demande de s'arrêter, attend sa fin complète. | « Fermeture du projet précédent… » |
| Démarrage | Démarre le moteur sur le nouveau dossier, hors de l'image. | « Ouverture du projet… » |
| Prêt | Prend le registre du nouveau moteur, lui prête ses fenêtres, ouvre la scène de départ. | La vue montre la scène |
| Échec | Reste ouvert sans moteur. Dit la raison. Propose de réessayer, de revenir au projet d'avant ou de continuer sans moteur. | La raison et trois choix |

- L'éditeur ne calcule ni n'attend rien dans une image : il regarde l'avancement à chaque tour.
- Pendant l'arrêt et le démarrage, la vue cache l'image de la scène. Elle dit l'étape, comme la barre d'état ; l'en-tête dit le nom du projet. Raison : une image sans moteur serait fausse.
- L'attente de la fin de l'ancien moteur a une borne : le délai d'arrêt de l'hôte, multiplié par `editor.engine_host.restart_wait_factor`. Après cette borne, l'éditeur dit l'échec. Il ne démarre jamais un second moteur à côté.
- L'attente du démarrage a la borne du premier démarrage (`editor.engine_host.start_wait_ms`).
- Ouvrir le projet déjà ouvert ne redémarre rien, si son moteur tourne.
- Une seconde demande pendant un changement est refusée (`editor.changing_project`).

### Travail non enregistré

- La personne reçoit la question déjà présente de la fermeture d'une scène : enregistrer, abandonner, rester.
- Une commande sans `discard` est refusée avec `editor.unsaved`. Avec `discard`, une IA demande l'accord déjà prévu pour un travail perdu.
- L'éditeur refait ce contrôle après la lecture du dossier. Un travail fait entre-temps arrête le changement, qui se redemande.
- La scène d'avant se ferme seulement après la lecture du nouveau dossier.

### Réponse à une IA

- `editor.project.open` répond `pending`, et nomme `editor.project.get_change`.
- `editor.project.get_change` dit l'étape (`ready`, `reading`, `stopping`, `starting`, `failed`), le projet, celui d'avant et l'erreur.
- L'arrêt de l'ancien moteur coupe la liaison de l'IA. Le nouveau moteur ouvre la sienne, avec un nouveau secret.
- Le relais `t3dd` (terminal, MCP, UTCP) se rattache seul au même programme. Il lit l'étape jusqu'à la fin, puis rend l'issue : faite, ou en erreur. Il n'envoie jamais deux fois l'ouverture.
- Sa borne est `cli.call_timeout_ms`. Passé ce délai, il rend la réponse `pending`, qui nomme la lecture.
- Un accord donné à l'IA pour l'ancien moteur ne passe pas au nouveau : elle le redemande.
- Après un échec, l'éditeur ouvre la liaison sur son propre registre. L'IA lit l'erreur et peut réessayer. Cette liaison a son fil dédié, `t3dd_link::THREAD_NAME`, joint à sa fermeture. Raison : aucun ordonnanceur ne tourne alors. Si l'éditeur n'a jamais eu de moteur, elle ne s'ouvre pas.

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

**Fenêtres prêtées au module `window` et bandes sur l'ordonnanceur, 2026-12-24.** Deux points sur trois.
Le troisième, le redémarrage du moteur, a son propre lot, décrit à la fin de ce rapport.

| Promesse | État | Fichier | Essai |
|---|---|---|---|
| `window.list` et `window.*` connaissent toutes les fenêtres de l'éditeur | tenue | `t3dd_editor/src/app/lent_windows.rs`, `app/hosted.rs` | `the_module_window_lists_every_window_of_the_editor` |
| Une fenêtre reste ouverte si le moteur s'arrête | tenue | `t3dd_editor/src/app/lent_windows.rs`, `app/hosted.rs` | `the_windows_of_the_editor_stay_open_once_its_engine_stopped` |
| Le moteur ne présente rien dans une fenêtre que l'éditeur dessine | tenue | `t3dd_platform/src/client.rs`, `t3dd_present/src/module.rs` | `a_window_with_a_surface_of_its_program_takes_no_output` |
| Les bandes de la vue sont des tâches de l'ordonnanceur | tenue | `t3dd_editor/src/bands.rs` | `the_bands_are_drawn_by_tasks_of_the_scheduler_of_the_host` |
| L'attente d'une bande n'alloue rien | tenue | `t3dd_editor/src/bands.rs` | `a_wait_for_a_band_handed_back_late_allocates_nothing_even_the_first_of_a_thread` |
| Les autres fils dédiés du §5 sont sur l'ordonnanceur | en partie : certains restent dédiés, chacun avec sa raison au §5 | `t3dd_editor/src/answering.rs` | essais d'avant |
| Redémarrer le moteur à l'ouverture d'un projet | voir le lot « Changer de projet » | `t3dd_editor/src/app/engine_change.rs` | voir ce lot |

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
- **Relecture complète** : faite par un agent neuf. **Conformité** : à faire par un agent neuf.
- **Défauts trouvés et corrigés** : une fenêtre ouverte à la fermeture d'un menu était prise pour ce menu, car le
  système lui donne la même identité ; le focus reçu avant le prêt n'était pas dit ; une fenêtre refusée ne se
  redemandait pas ; l'essai de la bande rendue tard pouvait dessiner cette bande dans le fil qui attend.

Essais à faire dans l'éditeur ouvert :

1. Ouvre l'éditeur, puis ses réglages, puis le choix d'une couleur.
2. Appelle `window.list`. Vérifie que chaque fenêtre ouverte a sa ligne, avec son titre.
3. Ouvre un menu, puis appelle `window.list`. Vérifie la ligne « menu ». Ferme le menu : la ligne part.
4. Appelle `window.set` avec une position pour les réglages. Vérifie que la fenêtre se déplace.
5. Appelle `window.set` avec un titre pour les réglages. Vérifie le refus et sa raison.
6. Appelle `window.destroy` pour les réglages. Vérifie qu'ils se ferment comme par leur bouton.
7. Agrandis la vue et déplace la caméra. Vérifie que l'image reste fluide et entière.
8. Laisse l'éditeur au repos une minute. Vérifie dans le Moniteur d'activité qu'il ne calcule presque rien.
9. Ouvre un autre projet. Vérifie que la fenêtre reste, que la vue dit chaque étape, puis montre la scène.
10. Change une scène sans l'enregistrer, puis ouvre un autre projet. Vérifie la question et ses trois choix.
11. Ouvre des réglages et un panneau sorti, puis change de projet. Vérifie qu'ils restent ouverts et répondent.
12. Rends illisible `settings/project.toml` d'un projet, puis ouvre-le. Vérifie l'erreur, « Réessayer » et « Revenir au projet précédent ».
13. Change de projet dix fois. Vérifie dans le Moniteur d'activité que la mémoire et les fils ne montent pas.
14. Lance `t3dd call editor.project.open '{"folder":"<dossier>"}'`. Vérifie que la réponse arrive quand le projet est prêt.
