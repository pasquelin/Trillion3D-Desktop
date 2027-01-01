# 356 — `editeur-fenetre`

- **Famille** : P3b
- **État** : EN PARTIE. Premiers pas fusionnés le 2026-12-23 ; trois points de plus sur les branches des lots (2026-12-24). L'accord pour un travail non enregistré vaut par toutes les voies (2026-12-26, demande 384). La fenêtre des projets et ses suites (#2) : tout le code est écrit, les mesures restent à lancer. Restent en partie : les fils dédiés du §5, et la mémoire de la carte graphique après un changement de projet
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
| `t3dd_tasks` | Un fil attaché qui part après l'arrêt libère les graphes que l'arrêt lui a laissés. |

Les trois dernières crates s'ajoutent à la liste de départ. Sans les deux premières, l'IA ne reçoit pas de réponse vraie. Sans la troisième, le moteur arrêté reste en mémoire.

### Ce qui ne change pas pour un jeu livré

- Un jeu appelle `Engine::run` ou `MainThreadEngine::run`, comme avant. Sa boucle ne passe par aucun détour de plus à chaque tour.
- Le service par tours n'est appelé que par l'éditeur. Un jeu ne l'exécute jamais.
- Au démarrage, un moteur qui donne le fil principal crée une cellule vide de plus. C'est le seul ajout du démarrage, hors de toute image.
- À l'arrêt, un fil qui se détache lit un mot de plus. Rien ne s'ajoute à une image.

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
- Un dossier relu avant la demande ne compte pas pour le changement : seul le dossier demandé le fait avancer.
- Le changement attend la fermeture d'une boîte sur la scène ou le projet ouverts, ou la fin d'un monde en fabrication. `waits_for` le dit (`box`, `world`).
- L'alerte d'une IA, d'une copie de secours ou d'un projet qui ne s'est pas ouvert ne retient rien : personne n'est peut-être là pour répondre.
- Une alerte d'IA reste ouverte après le départ de son moteur. Si la personne accepte, l'éditeur lui dit que rien n'est fait.
- La scène de `--scene` s'ouvre seulement dans le projet du lancement, au retour aussi.
- La scène de départ attend que la scène d'avant ait fini de se fermer. L'éditeur la demande alors.
- Un dossier illisible ne change rien : l'ancien moteur sert toujours. Un avis dit la raison à la personne. Sans moteur, les trois choix se montrent.
- Un fichier de réglages du projet abîmé est un échec : `settings/project.toml`, un fichier de plateforme ou un profil que le moteur ne peut pas lire du tout. L'éditeur n'ouvre jamais ce projet avec les réglages par défaut. Il dit le fichier, la ligne et la colonne. Il ne change pas ce fichier.
- Un dossier de plateformes ou de profils que l'éditeur ne peut pas lister est le même échec : ses fichiers manquent tous.
- Un fichier écrit par un éditeur plus récent n'est pas abîmé. L'éditeur le dit, et demande d'ouvrir le projet avec cette version.
- Le lancement (`--project`) suit la même règle. « Revenir au projet précédent » mène alors au dernier autre projet ouvert. Sans projet connu, ce choix ne se montre pas.
- Une seule ligne refusée n'arrête rien : le reste du fichier vaut (spec 168 des réglages, §3.11). Le fichier de réglages de la personne et le fichier Global n'arrêtent rien non plus. Le journal de l'éditeur dit chaque fichier ou ligne laissés de côté.
- Un jeu, un outil et un serveur gardent leur règle : ils démarrent sans le fichier abîmé, sauf avec `setting.strict_files`.
- Les valeurs d'essai des réglages partent avec le moteur. Seuls les droits retirés aux IA restent (« Réponse à une IA »).

### Travail non enregistré

- La personne reçoit la question déjà présente de la fermeture d'une scène : enregistrer, abandonner, rester.
- Une commande sans `discard` est refusée avec `editor.unsaved`. Avec `discard`, tout programme demande l'accord déjà prévu pour un travail perdu, par toutes les voies : MCP, HTTP, UTCP, liaison directe, terminal. L'accord se demande seulement quand la scène a des changements non enregistrés. Il ne se donne jamais à l'avance, même à une connexion qui a la classe `destroy` (spec 006 des commandes, DEC-274). Une connexion à qui cette classe est refusée est refusée. La fenêtre pose sa propre question, une seule fois.
- L'éditeur refait ce contrôle après la lecture du dossier. Un travail fait entre-temps arrête le changement, qui se redemande.
- La scène d'avant se ferme seulement après la lecture du nouveau dossier.

### Réponse à une IA

- `editor.project.open` répond `pending`, et nomme `editor.project.get_change`.
- `editor.project.get_change` dit l'étape (`ready`, `reading`, `stopping`, `starting`, `failed`), le numéro de l'appel, le projet, celui d'avant et l'erreur.
- Quand le moteur refuse le projet, elle dit aussi le code (`error_code`), le fichier (`file`), la ligne (`line`), la colonne (`column`) et le remède (`remedy`).
- Une réponse déjà donnée part avant la coupure de la liaison. Si la liaison casse avant la réponse, le relais nomme `editor.project.get_change`.
- Le relais compare ce numéro au sien. Si un autre changement a pris la place, il rend la réponse `pending`, jamais « faite ».
- L'arrêt de l'ancien moteur coupe la liaison de l'IA. Le nouveau moteur ouvre la sienne, avec un nouveau secret.
- Le relais `t3dd` (terminal, MCP, UTCP) se rattache seul au même programme. Il lit l'étape jusqu'à la fin, puis rend l'issue : faite, ou en erreur. Il n'envoie jamais deux fois l'ouverture.
- Sa borne est `cli.call_timeout_ms`. Passé ce délai, il rend la réponse `pending`, qui nomme la lecture.
- Un accord donné à l'IA pour l'ancien moteur ne passe pas au nouveau : elle le redemande. Un projet dont le moteur ne démarre pas compte aussi. Un dossier illisible ne compte pas : l'éditeur ne quitte pas le projet d'avant. Choix du mainteneur du 2026-12-25, par questionnaire (spec 006 des commandes, §3.9.2, « Sa durée »).
- Les droits que la personne a retirés aux IA pendant qu'un moteur servait (`link.grants`, `link.confirm_classes`) restent retirés dans les moteurs suivants, dès l'ouverture de leur liaison. Ils le restent jusqu'à ce qu'elle les redonne. Un droit ajouté ne passe pas. `link.confirm_classes` vaut pour toutes les connexions. Une classe qui y est retirée ou ajoutée l'est aussi pour les terminaux, sauf si `link.terminal_grants` l'accorde déjà. Un refus qui vient des réglages de départ de l'ancien projet ne passe pas non plus. Pour chaque classe d'effet, le plus strict vaut, entre ce retrait et les réglages du nouveau projet : refusé, puis à confirmer, puis accordé. Les réglages du nouveau moteur le disent, avec la source `session`. Si l'éditeur ne peut pas les écrire, la liaison ne s'ouvre pas.
- Après un échec, l'éditeur ouvre la liaison sur son propre registre. L'IA lit l'erreur et peut réessayer. Cette liaison a son fil dédié, `t3dd_link::THREAD_NAME`, joint à sa fermeture. Raison : aucun ordonnanceur ne tourne alors. Si l'éditeur n'a jamais eu de moteur, elle ne s'ouvre pas.
- Cette liaison garde les droits que la personne a retirés aux IA pendant que le moteur tournait. Si elle ne s'ouvre pas, l'essai suivant la rouvre.

## Fenêtre des projets, et un seul projet actif (#2)

### Ce que fait l'éditeur

| Geste | Effet | Commande |
|---|---|---|
| Lancer l'éditeur | Le dernier projet, ou la fenêtre des projets, selon `editor.project.at_launch`. Le projet d'exemple ne s'ouvre plus seul. | `--project` |
| Fermer la fenêtre principale, ou Fichier › Fermer le projet | Le projet se ferme, la fenêtre des projets s'ouvre. L'éditeur ne quitte pas. | `editor.project.close` |
| Quitter (⌘Q), ou fermer la fenêtre des projets sans projet ouvert | L'éditeur quitte. `editor.project.confirm_quit` ajoute une question. | `editor.app.close` |
| Ouvrir un projet quand un autre est ouvert | Une question : dans un onglet, dans une nouvelle fenêtre, à la place, ou annuler. `editor.project.open_second` garde le choix. | `editor.project.open`, avec `tab` ou `window` |
| Créer un projet | La page « Nouveau projet » : un nom, un emplacement, un modèle. Le dossier est créé, puis le projet s'ouvre. Fichier › Nouveau projet (⌥⌘N), le menu du projet et le bouton de la fenêtre des projets mènent à cette page. | `editor.project.create` ; sans éditeur, `project.create` |
| Aller à un autre onglet | Un clic, ⌥⌘→ ou ⌥⌘←. Le projet revient comme la personne l'a laissé : scène, changements, annulations, sélection, caméra, panneaux. | `editor.project.open`, `editor.project.open_next` |
| Fermer un onglet | Son bouton. Le projet affiché laisse sa place à l'onglet voisin. | `editor.project.close`, avec `folder` |
| Lister les onglets | La bande de l'en-tête, visible dès deux projets. Un point marque les changements non enregistrés. | `editor.project.list` : champs `open`, `tab`, `unsaved` |
| Ouvrir un fichier (⇧⌘O) | La boîte du système. Un fichier hors du projet pose une question : le fichier seul, ou son dossier comme projet, dans un onglet. `editor.project.outside_file` garde le choix. | `editor.scene.open`, avec `outside` |
| Déposer un élément sur une fenêtre de l'éditeur | Un dossier s'ouvre comme projet. Une scène s'ouvre comme par Fichier › Ouvrir un fichier, avec les mêmes questions. Autre chose : le journal dit quoi déposer. | `editor.project.open` pour un dossier, `editor.scene.open` avec `outside` pour une scène |
| Changer de projet depuis l'en-tête | Le menu du projet liste les projets récents sous un trait. | la même |
| Chercher un projet | Le champ en haut de la fenêtre. | `editor.project.list` avec `search` |
| Montrer le dossier | Le Finder, l'Explorateur ou le gestionnaire de fichiers. | `editor.project.open_files` |
| Retirer de la liste | Aucun fichier n'est effacé. | `editor.recent_project.remove` |

Un travail non enregistré pose la question existante avant toute fermeture. Un dossier disparu reste dans la liste, en gris. Seul « Retirer de la liste » lui reste permis. Sans projet, aucun moteur ne tourne. Une commande qui demande un projet répond `editor.no_project`.

### Choix faits

| Sujet | Choix | Raison |
|---|---|---|
| Autre fenêtre | Un second processus de l'éditeur, lancé avec `--project` | Un moteur par processus : aucune mémoire partagée, aucun arrêt commun |
| Projet inactif, dans une autre fenêtre | En pause : sa fenêtre garde sa dernière image et le dit. Son moteur reste en mémoire. | Le retour est immédiat |
| Projet inactif, dans un onglet | Son moteur est arrêté. L'éditeur garde sa place en mémoire. | Un seul moteur par fenêtre ; la mémoire du moteur est rendue |
| Question du second projet | Quatre boutons : onglet, nouvelle fenêtre, à la place, annuler. Entrée choisit l'onglet. | L'onglet ne ferme rien. « À la place » pose ensuite la question des changements non enregistrés. |
| Question du second projet, sur un système qui ne la montre pas (Windows et Linux aujourd'hui, spec 405) | Le projet s'ouvre dans un onglet | Le geste n'est jamais sans effet, et un onglet ne ferme rien |
| Question du fichier hors du projet, sur un système qui ne la montre pas | Le fichier choisi par la personne s'ouvre seul. Le journal le dit, et nomme l'autre choix. Le fichier qu'une commande nomme reste fermé ; le journal dit de l'ouvrir soi-même. | Le geste n'est jamais sans effet, et un fichier ouvert seul ne ferme rien. Un programme ne lit toujours rien sans accord. |
| Travail en cours dans le moteur quitté | Une question : finir d'abord, arrêter, rester. Une commande est refusée (`editor.work_under_way`), sauf avec `stop_work`. | Aucun travail ne s'arrête sans accord |
| Quitter avec des changements dans un onglet non affiché | Une question par projet : l'afficher, ne pas enregistrer, annuler. Une commande est refusée (`editor.unsaved`). | Rien n'est perdu sans accord |
| Commande d'une IA vers un onglet non affiché | Refusée ; l'erreur nomme `editor.project.open`, qui affiche le projet | L'IA sait quoi faire ensuite |
| Copie de secours | L'éditeur en écrit une par onglet modifié, pendant le travail puis à sa fin | La même règle que pour le projet affiché |
| Plusieurs éléments déposés à la fois | Le premier s'ouvre. Le journal nomme les autres. | Une seule scène s'affiche : ouvrir les autres fermerait la première |
| Lecture d'un élément déposé | Hors du fil des images | Un disque réseau lent ne bloque aucune image |
| Fichier ouvert seul | Le projet affiché reste. Seul ce fichier est permis hors du dossier. | Aucun autre fichier n'est ouvert à tous |
| Question de confiance | Aucune. Ouvrir un projet ne lance aucun code : les modules sont compilés dans le programme. | Une question sans danger réel serait inutile. À poser le jour où un projet apporte du code. |
| Plusieurs projets actifs | Un avertissement quand la personne éteint `editor.project.one_at_a_time` | Le coût est dit au bon moment |
| Qui est actif | La dernière fenêtre choisie. Un petit fichier du dossier des préférences garde le numéro de son processus. Un verrou à côté dit que ce processus vit. | Aucun lien entre les processus. Un éditeur planté ne met personne en pause. |
| Fichier d'une scène changé par un autre programme | L'enregistrement garde toujours une copie de l'autre version, et le journal le dit. Sans copie possible, rien n'est écrit. | Le travail de l'autre n'est jamais perdu en silence |
| Fichier hors du projet demandé par une commande | La question est toujours posée. `editor.project.outside_file` vaut pour les fichiers que la personne choisit. | Un programme ne lit pas un fichier sans accord |
| Question sur les changements d'un onglet | Aucun projet ne prend la place de celui affiché avant la réponse | L'accord vaut pour ce que la personne voit |
| Projets récents de deux fenêtres | Chaque fenêtre garde ceux que l'autre a écrits | Aucun projet ouvert n'est oublié |
| Fenêtre cachée | En pause ; le titre le dit. `editor.project.pause_out_of_sight` l'éteint : le monde avance alors sans image. | Rien n'est calculé pour personne |
| Fenêtre visible sans le focus | `editor.project.unfocused_rate_hz` images par seconde, 30 par défaut. Le monde garde son pas. | Seules les images coûtent |
| Mesure ou enregistrement en cours | Un lancement qui mesure (`--seconds`, `--spin`, `--sweep`) et le journal des événements (`--events-log`) gardent la pleine cadence sans le focus. Le journal ne lève aucune pause. | Une cadence limitée fausserait les chiffres |
| Lecture par un programme | Le champ `runs` de `editor.project.get_change` : `whole`, `limited`, `paused_unseen`, `paused_elsewhere` | Une IA sait pourquoi rien ne bouge |
| Commande d'une IA à un projet en pause | Elle s'applique. Le monde n'avance pas. | Aucun ordre n'est perdu |
| Actions d'un projet | Au pied de la fenêtre, et dans le menu du clic droit de sa ligne : ouvrir, dans une nouvelle fenêtre, montrer le dossier, retirer de la liste | Un débutant voit les boutons ; le clavier les atteint. Le menu est le geste rapide. |
| Ligne grisée du menu | Sa bulle dit pourquoi, comme pour le bouton | La personne sait quoi faire |
| Échap | Vide la recherche. Ne quitte jamais l'éditeur. | Aucune sortie par erreur |
| Réglages sans projet | La fenêtre des réglages se lit, sans se modifier : le moteur héberge les réglages | Un seul lieu pour les écrire |
| Cloner, Apprendre | Grisés, avec la raison | La fonction n'existe pas |

### Copie de secours pendant le travail

Un éditeur tué (`kill -9`), une panne ou une coupure de courant ne perdent qu'un court travail. À la réouverture du projet, la question de la copie de secours revient : reprendre, supprimer la copie, plus tard. `editor.rescue.restore` et `editor.rescue.remove` font de même. C'est le système de la spec 009 (« La copie de secours ») : mêmes fichiers, même question, mêmes commandes.

| Sujet | Choix | Raison |
|---|---|---|
| Quand | `editor.scene_file.rescue_every_s` après un changement, puis au plus une fois par cette durée : 30 s par défaut. 0 l'éteint. | C'est le travail perdu au plus. Une petite écriture par demi-minute ne se sent pas. |
| Où | Le dossier `rescue` des préférences, une copie par projet ouvert, onglets non affichés compris | Le fichier de la personne n'est jamais touché |
| `.t3dd/backup` | Un autre rôle : les versions qu'un enregistrement remplace. Rien n'y est écrit ici. | Aucun doublon |
| Lecture de la scène | `editor.scene_file.rescue_objects_a_turn` objets par tour de la boucle, 4 096 par défaut. Un changement recommence la lecture. | Aucune image n'attend une grande scène. Coût par tour : non mesuré. |
| Écriture | Par le fil des fichiers, dans un fichier à part puis un renommage | Une coupure laisse la copie d'avant entière |
| Éditeur vivant | Un verrou tient la copie. Un autre éditeur ne la propose pas. | La question ne vient qu'après un arrêt |
| Fin de la copie | La scène enregistrée, ou ses changements oubliés par accord, l'effacent | Rien n'est proposé sans raison |
| Fermeture pendant une écriture | L'éditeur attend la copie commencée, dans la limite de `editor.scene_file.close_wait_most_ms` | Une écriture en retard ramènerait une copie effacée |
| Fichier de la scène illisible pendant la copie | La copie garde ce que l'éditeur montre. L'enregistrement suivant relit le fichier d'abord. | Le fichier de la personne ne perd rien de ce que l'éditeur ne montre pas |
| Fichier de la scène supprimé ou déplacé, son dossier toujours là | L'enregistrement écrit ce que l'éditeur montre. Si le dossier manque aussi (disque débranché), il est refusé. | Il ne reste rien à relire : un refus bloquerait tout enregistrement |
| Copie plus grande que `editor.scene_file.most_bytes` | Elle reste à sa place. Le journal nomme le réglage. Elle est proposée dès qu'il le permet. | Le travail n'est pas mis de côté pour une limite de lecture |
| Scène ouverte seule, hors du projet, que la personne reprend elle-même par la question | Elle s'enregistre encore à sa place | La personne a donné son accord avant l'arrêt |
| La même scène, reprise par une commande (IA, terminal) | Elle se reprend. Son enregistrement hors du projet est d'abord refusé, et pose la question du fichier hors du projet. « Le fichier seul » l'enregistre à sa place. | Un programme n'écrit pas hors du projet sans l'accord de la personne |
| Chemin de la scène lu dans la copie | Vérifié comme tout chemin hors du projet : les `..` sont repris. Un lien du projet qui mène dehors, un fichier d'un autre onglet ou un fichier qui n'est pas une scène ne reçoit aucun droit. | Une copie ne donne pas plus de droits que la personne |
| Copie refusée (disque plein, droits) | Le journal le dit une fois. L'éditeur essaie encore. | La personne sait qu'elle doit enregistrer |
| Lecture par un programme | `editor.rescue.get_kept` : la copie, si elle tient tous les changements, pourquoi la dernière a été refusée | Une IA sait ce qui serait perdu |

Limite : une scène très grande qui change sans cesse recommence sa lecture. Sa copie attend alors une courte pause du travail.

### Créer un projet

| Sujet | Choix | Raison |
|---|---|---|
| Deux commandes, une seule fonction | `project.create` crée, sans éditeur (terminal, MCP, UTCP). `editor.project.create` crée, puis ouvre. Les deux appellent `t3dd_project_settings::NewProject`. | Une IA sans éditeur crée aussi un projet. Aucun code n'est écrit deux fois. |
| Contenu | Un dossier par sorte de document, `Scenes/Main.scene.toml` vide, `settings/project.toml` sans valeur, `.gitignore`, `.gitattributes`. Un fichier vide garde chaque dossier vide dans git. | L'éditeur et `t3dd` ouvrent le projet sans remarque |
| Modules | Le fichier de réglages n'en nomme aucun : le jeu par défaut du moteur vaut | Un défaut écrit dans chaque projet vieillirait |
| Première scène | Sans `editor.scene_file.open_at_start`, un projet s'ouvre sur `Scenes/Main.scene.toml` s'il l'a | Un projet neuf ne montre pas la scène d'exemple. Le réglage de la personne passe avant. Un fichier déjà ouvert reste. Une scène illisible se dit dans le journal : la scène d'exemple reste, le fichier n'est pas touché. |
| Fichiers pour git | Ceux de `project.vcs.*`. `project.vcs.prepare` les éteint. | Un seul lieu les décrit |
| Création | Dans un dossier temporaire à côté, puis un renommage | Un disque plein ou une panne ne laisse pas un projet à moitié fait. |
| Création arrêtée brutalement | La création suivante au même endroit efface ce qui reste. Un verrou à côté du dossier temporaire (`.t3dd-new-project-….lock`) dit s'il sert encore. | Un dossier sans verrou, ou dont le verrou est tenu, n'est jamais touché. Sur un disque sans verrou, le reste demeure. |
| Dossier existant | Vide : il est pris. Sinon : refus (`project.already_exists`), sans accord possible. | Écrire dans un dossier plein n'a pas d'usage sûr |
| Nom | Refusé sur tous les systèmes selon les règles les plus strictes : caractères et noms réservés de Windows, point au début ou à la fin, signe invisible, longueur | Un projet passe d'un système à l'autre |
| Refus | La page revient, remplie comme avant, avec la raison. Un nom refusé se dit pendant la frappe. | La personne corrige sans tout refaire |
| Annuler une question qui suit « Créer » (où ouvrir, travail en cours, changements non enregistrés, nom du fichier) | La page revient, remplie comme avant. Aucun dossier n'est créé. | La saisie n'est jamais perdue |
| Emplacement proposé | `editor.project.new_folder` ; vide, le dossier du dernier projet ; sinon le dossier de la personne | Un projet neuf va près des autres |
| Modèles | « Vide » seul. Les autres restent gris, avec la raison. | Leur contenu n'existe pas |
| Disque | Le fil qui lit les projets écrit aussi le projet neuf | Aucune image n'attend |

Restent à leur spec : le manifeste Rust du projet, qui attend du code de jeu ; la cuisson ; le pilote de fusion des graphes. La commande ne lance pas git.

### Preuves

Chaque essai de ce tableau a été vu rouge sous sa faute, sur une branche supprimée depuis (macOS ou Linux).

| Règle | Essai |
|---|---|
| Un projet créé par sa commande : entier, jamais sur un autre, rien d'écrit sur le fil des images | `a_project_is_made_by_its_command_whole_and_never_over_another` |
| Un projet créé, ouvert, enregistré, ouvert de nouveau, sans fenêtre | `a_project_made_opens_is_saved_and_opens_again`, `a_project_made_opens_with_an_engine_on_its_first_scene` |
| Un projet créé sans éditeur, par une commande de la classe de ce qui écrit | `a_project_is_made_without_an_editor`, `a_creation_is_of_the_class_of_what_writes` |
| Créer, changer, enregistrer, fermer et rouvrir par commandes seules | `a_program_makes_edits_saves_closes_and_opens_a_project_by_commands_alone` |
| Plusieurs créations du même nom à la fois : un seul projet | `several_creations_of_one_name_make_one_project` |
| Un lien au nom du projet n'est jamais suivi | `a_link_at_the_name_is_never_followed` |
| Un projet qui n'a pas pu être créé ne ferme pas l'onglet du projet affiché | `a_project_not_made_leaves_the_one_shown_its_tab` |
| La première scène ne remplace jamais un fichier déjà ouvert | `the_first_scene_never_takes_the_place_of_a_file_opened` |
| La page « Nouveau projet » au clavier, ses refus | `a_new_project_is_named_placed_and_asked_with_the_keys_alone` |
| Un projet fermé, dix fois : aucun moteur ne reste, un autre s'ouvre, une commande qui édite est refusée | `a_project_closed_leaves_no_engine_and_another_opens`, `a_project_closed_leaves_none_open_until_another_serves` |
| Deux projets en onglets, des changements non enregistrés dans chacun : aller et retour sans perte | `two_projects_with_changes_not_saved_go_and_come_back_without_a_loss` |
| Trois projets en onglets : un seul moteur. Dix onglets ouverts puis fermés : la mémoire comptée ne monte pas | `three_projects_in_tabs_have_one_engine_and_ten_tabs_leave_no_memory`, `ten_tabs_opened_and_closed_leave_nothing_and_changes_are_asked_for` |
| L'onglet affiché se ferme : son voisin prend sa place | `closing_the_tab_shown_shows_the_one_beside_it` |
| Une commande vers un onglet non affiché nomme celle qui l'affiche | `a_program_that_aims_at_a_tab_not_shown_reads_how_to_show_it` |
| L'éditeur ne quitte pas sur les changements d'un onglet non affiché | `the_editor_does_not_quit_on_changes_of_a_tab_not_shown` |
| Un éditeur qui échoue garde les changements de chaque onglet dans une copie de secours | `an_editor_that_fails_keeps_the_changes_of_each_tab_in_a_copy` |
| Un éditeur tué laisse le travail au suivant (un vrai processus, tué) | `an_editor_killed_leaves_its_work_to_the_next_one` |
| La copie pendant le travail : tenue, lue par parts, éteinte à 0, un refus dit une fois, un onglet non affiché, la fermeture | `the_work_goes_in_a_copy_held_while_its_editor_lives`, `a_scene_is_read_for_its_copy_a_part_at_a_turn`, `no_copy_is_written_while_working_with_a_time_of_zero`, `a_copy_refused_is_told_once_and_written_when_the_disk_takes_it`, `a_tab_not_shown_has_its_copy_and_leaves_the_document_shown`, `a_copy_under_way_as_the_editor_closes_goes_with_what_is_forgotten`, `the_close_waits_for_each_rescue_copy_under_way` |
| Une copie faite sans le fichier de la scène n'ôte rien à ce fichier | `a_copy_made_without_its_file_takes_nothing_from_that_file` |
| Une scène dont le fichier a disparu s'enregistre | `a_scene_whose_file_was_taken_away_is_saved` |
| Reprise par la personne, une scène hors du projet s'y enregistre ; reprise par une commande, son enregistrement pose la question | `a_scene_restored_out_of_the_project_is_saved_there_when_the_person_restores_it`, `a_rescue_copy_gives_no_right_to_a_file_a_link_leads_out_of_the_project` |
| Un dossier déposé est un projet ; un fichier, une scène ou rien | `a_folder_dropped_is_a_project_and_a_file_a_scene_or_nothing` |
| Sans question possible, un fichier hors du projet s'ouvre seul ou reste fermé, et le journal le dit | `a_file_out_of_the_project_is_said_where_no_question_shows`, `a_question_the_system_does_not_show_says_so` |
| Un nouveau projet abandonné à une question rend sa page remplie | `a_new_project_given_up_gives_its_page_back_as_it_was_filled`, `a_new_project_is_named_placed_and_asked_with_the_keys_alone` |
| Chaque réglage de #2, écrit comme la fenêtre des réglages l'écrit, change ce que fait l'éditeur : un second projet, l'exemple, le lancement ; un fichier hors du projet ; la pause, la cadence, un seul projet actif. La fermeture du dernier projet et la question avant de quitter ont leur ligne plus bas. | `the_settings_of_what_opens_change_what_the_editor_opens`, `the_setting_of_a_file_out_of_the_project_changes_how_it_opens`, `the_settings_of_the_turns_change_how_a_project_runs` |
| Un journal qui enregistre garde la pleine cadence | `a_journal_that_records_keeps_the_whole_rate_and_no_pause_ends_for_it` |
| `--tab` ouvre les projets dans leur ordre, `--returns` y revient en tour, un refus se dit | `the_tabs_of_the_command_line_open_then_are_shown_again_in_turn`, `a_tab_of_the_command_line_that_does_not_open_is_said`, `the_tabs_to_open_are_kept_in_order_and_returns_need_one` |
| La bande des onglets : elle paraît dès deux projets, un clic affiche, le bouton ferme | `the_header_shows_the_tabs_of_the_projects_once_two_are_open`, `a_tab_shows_its_project_and_its_button_closes_it` |
| L'avertissement vient quand la personne éteint le réglage, pas au lancement | `several_projects_at_once_are_warned_of_when_the_switch_goes_off` |
| L'éditeur s'ouvre sur le dernier projet, ou sur aucun | `the_editor_opens_on_the_last_project_or_on_none` |
| La taille minimale d'une fenêtre suit la langue | `the_least_size_of_a_window_follows_its_language` |
| Un seul projet tourne ; les autres sont en pause ou ralentis | `one_project_runs_whole_and_the_others_pause_or_slow_down` |
| Une fenêtre choisie de nouveau reprend son tour ; un éditeur planté ne le garde pas | `the_focus_takes_the_turn_again_and_a_dead_editor_holds_it_no_more` |
| Un accord vaut pour le projet affiché alors | `the_changes_a_person_agrees_to_lose_are_those_of_the_project_shown_then`, `a_question_about_a_tab_holds_a_change_of_project` |
| Une scène écrite par un autre programme garde sa copie | `a_scene_another_program_wrote_is_never_written_over_without_a_copy` |
| Une commande ne lit pas un fichier hors du projet sans question | `a_file_out_of_the_project_that_a_command_names_is_always_asked_about` |
| Deux fenêtres gardent leurs projets récents | `the_recent_projects_of_two_windows_are_kept_together` |
| Le monde garde son pas quand les images sont plus rares | `the_world_keeps_its_step_whatever_the_images` |
| Un projet en pause n'avance pas, même si une image est demandée | `the_swarm_moves_unless_paused` |
| La fenêtre en pause le dit | `a_project_paused_for_another_says_it_over_its_last_image` |
| Le chemin entier par commandes : lister, fermer, montrer, oublier | `a_program_lists_closes_shows_and_forgets_projects_by_commands_alone` |
| La question du second projet offre chaque place ; Entrée ne ferme rien | `the_question_of_another_project_offers_every_place` |
| Le clic droit ouvre le menu du projet sous le pointeur ; une ligne grisée dit sa raison | `a_right_click_on_a_project_opens_its_menu` |
| Cloner et Apprendre disent leur raison | `what_the_page_cannot_do_yet_says_it` |
| Une création efface le reste d'une création arrêtée, et rien d'autre | `a_creation_clears_what_one_that_stopped_short_left_and_nothing_else` |
| Sans le focus, la carte reçoit les images de la limite et le monde joue chaque pas | `without_the_focus_the_card_gets_the_images_of_the_limit_and_the_world_every_step` |
| Un dossier disparu reste en gris | `a_project_whose_folder_is_gone_stays_greyed_and_can_only_leave_the_list` |
| Le menu de l'en-tête change de projet | `the_menu_of_the_project_lists_the_projects_then_closing_then_making_opening_and_managing` |
| Une ligne grisée se voit et ne montre pas la main | `a_table_greys_a_row_and_draws_the_glyph_of_another`, `a_line_of_a_list_greyed_shows_no_hand` |
| Fermer la fenêtre principale ferme le projet et montre la fenêtre des projets ; fermer celle-ci quitte | `the_main_window_closed_leads_to_the_projects_and_these_closed_quit` |
| `editor.project.after_last_close` et `editor.project.confirm_quit` agissent comme ils sont écrits | `the_settings_of_the_way_out_quit_or_ask_as_they_are_written` |
| Un fichier hors du projet s'ouvre seul, ou avec son dossier, selon le bouton pressé | `the_person_opens_a_file_out_of_the_project_alone_or_with_its_folder` |
| Des projets en onglets et en fenêtres : un seul demande des images, autant que s'il était seul | `projects_in_tabs_and_in_windows_have_one_engine_that_draws` |
| Le focus rendu : l'image suivante vient tout de suite, puis à pleine cadence | `the_focus_given_back_asks_an_image_at_once_at_the_whole_rate` |
| Sans question possible, le second projet s'ouvre dans un onglet | `another_project_opens_in_a_tab_where_no_question_shows` |
| Dix ouvertures et fermetures : ni les fils ni la mémoire comptée ne montent (macOS) | `ten_projects_opened_and_closed_leave_no_thread_and_no_memory` |

Limites de ces essais : aucune fenêtre du système n'est ouverte. Les essais jouent les règles et les commandes que la fenêtre emploie. Dans l'essai des onglets et des fenêtres, seule la fenêtre à onglets a de vrais moteurs. Les autres fenêtres y sont leur tour de passage.

Pas essayé : l'éditeur ouvert à la main. Aucune fenêtre n'a été ouverte. La cadence sans le focus, l'aspect de la bande des onglets et deux éditeurs côte à côte restent à voir.

### Mesures

Le banc `bench/editeur-projets-en-onglets` donne le coût des images avec un puis plusieurs projets ouverts, la durée du retour à un onglet et la mémoire par projet. Il ouvre l'éditeur en plein écran. Lance-le au calme, depuis la racine du dépôt.

```
cargo run --locked --manifest-path bench/editeur-projets-en-onglets/Cargo.toml --target-dir target/bench/editeur-projets-en-onglets
```

- L'éditeur reçoit pour lui deux options : `--tab <dossier>` ouvre un projet dans un onglet, `--returns <n>` revient aux onglets et écrit chaque durée dans le journal des événements.
- Avec `--returns`, l'éditeur ne lit ni n'écrit les projets récents, les places de fenêtres, les raccourcis et les copies de secours de la personne. Il lit ses réglages.
- Le temps de la carte se lit dans le panneau des statistiques de l'éditeur ouvert.
- Aucun chiffre n'est publié : non mesuré.

### Reste à faire

| Promesse de #2 | État |
|---|---|
| Dépôt de fichier sous Wayland | La bibliothèque de fenêtres n'y dit pas encore un dépôt. Fichier › Ouvrir un fichier sert. |

## Rapport

**Événements et fenêtres filles, 2026-12-23.** L'éditeur lit ses événements par la boucle de `t3dd_platform`. Ses
menus, ses bulles, le choix d'une couleur et ses panneaux sortis sont des fenêtres filles.

- **Relecture complète** : faite par un agent neuf, sur le lot et sur ses réunions avec la vue 3D et le repos.
- **Défauts trouvés et corrigés** : la fenêtre principale figée après une réduction ; une fille cachée qui
  dessinait encore ; le journal sorti et réduit qui faisait dessiner la fenêtre principale sans fin.
- **GitHub** : macOS, Linux et Windows verts sur la tête relue ; macOS et Linux verts sur la réunion avec
  `develop`.
- **Pas essayé** : aucune fenêtre n'a été ouverte. Les trois défauts corrigés sont établis par lecture.
- **Défaut connu, corrigé depuis** : demande 256 (une fenêtre couverte puis réduite), par `PlatformEvent::Minimized`.

**Quatre défauts mineurs des fenêtres filles, 2026-12-28 (demande 261).**

| Défaut | Règle | Fichier | Essai |
|---|---|---|---|
| une palette revenait avec son ancienne image | elle se dessine avant de se montrer | `t3dd_editor/src/panes.rs` (`ChildSight`) | `a_child_hidden_or_minimised_draws_nothing_before_its_return` |
| un panneau prenait une taille fausse entre deux écrans de densités différentes | il garde sa taille en points | `t3dd_editor/src/app/kept_frame.rs` | `a_panel_keeps_its_size_from_a_screen_to_another` |
| le moteur s'arrêtait pendant une sortie de plein écran | l'éditeur redemande le changement, et dit ce que la fenêtre dit | `t3dd_editor/src/app.rs` | `a_full_screen_the_engine_leaves_undone_is_asked_again` |
| une réduction ignorée par le système figeait l'image | l'état du système est relu après `window.sight_settle_ms` | `t3dd_platform/src/pump.rs` | `a_window_the_system_does_not_minimise_draws_again` |

Un panneau ne revient plus non plus à une place que sa fenêtre a déjà quittée
(`a_window_is_never_laid_where_it_was`).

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
  vert dans le premier sur le même code : c'est le défaut connu de la demande 187.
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
9. Ouvre un autre projet. Vérifie que la fenêtre reste, que la vue dit chaque étape, puis montre la scène.
10. Change une scène sans l'enregistrer, puis ouvre un autre projet. Vérifie la question et ses trois choix.
11. Ouvre des réglages et un panneau sorti, puis change de projet. Vérifie qu'ils restent ouverts et répondent.
12. Rends illisible `settings/project.toml` d'un projet, puis ouvre-le. Vérifie l'erreur, « Réessayer » et « Revenir au projet précédent ».
13. Change de projet dix fois. Vérifie dans le Moniteur d'activité que la mémoire et les fils ne montent pas.
14. Lance `t3dd call editor.project.open '{"folder":"<dossier>"}'`. Vérifie que la réponse arrive quand le projet est prêt.
15. Laisse ouverte l'alerte d'une IA, puis change de projet. Accepte ensuite l'alerte. Vérifie que l'éditeur dit que rien n'est fait.
16. Réduis la fenêtre pendant l'ouverture d'un projet. Rouvre-la. Vérifie que le nouveau projet est là.
17. Lance l'éditeur avec `--scene`, ouvre un autre projet, puis reviens au premier. Vérifie que la scène revient avec lui seul.

**Changer de projet sans fermer l'éditeur, 2026-12-24.** Le troisième point de la ligne 242.

| Promesse | État | Fichier | Essai |
|---|---|---|---|
| Le moteur redémarre avec le nouveau projet, sans fermer l'éditeur ni ses fenêtres | tenue | `t3dd_editor/src/app/engine_change.rs`, `app/hosted.rs` | `projects_opened_in_turn_leave_nothing_of_the_engines_before` |
| Une seule boucle du système sert plusieurs moteurs, l'un après l'autre | tenue | `t3dd_platform/src/module.rs`, `t3dd_engine/src/run/main_thread.rs` | `one_loop_serves_the_modules_of_two_engines_in_turn`, `an_engine_is_served_turn_by_turn_and_another_takes_its_place` |
| Une boucle inconnue est refusée | tenue | `t3dd_platform/src/module.rs` | `another_loop_than_the_one_of_the_windows_is_not_served` |
| Rien ne reste de l'ancien moteur : fils, mémoire, fichiers, liaison | tenue | `t3dd_tasks/src/graph/table.rs`, `participant/attached.rs` | `a_thread_detached_after_the_stop_frees_the_graphs_it_kept` et les deux essais de changement |
| Rien ne reste sur la carte graphique | en partie : les objets partent avec leur moteur ; la mémoire de la carte n'est pas mesurée | `t3dd_editor/src/app/hosted.rs` | essai 13 ci-dessus |
| L'éditeur répond et dit l'étape pendant le changement | tenue | `t3dd_editor/src/project_change.rs`, `app/engine_change.rs` | `a_change_says_where_it_is_and_what_it_goes_back_to` |
| Un projet qui ne démarre pas laisse l'éditeur ouvert, avec la raison et trois choix | tenue | `t3dd_editor/src/app/engine_change.rs` | `a_project_that_does_not_start_is_said_and_another_opens` |
| Un travail non enregistré n'est jamais perdu sans accord | tenue depuis le 2026-12-26 ; avant, par MCP seulement (demande 384) | `t3dd_command/src/consent.rs`, `gate.rs`, `t3dd_editor/src/command.rs`, `app.rs`, `t3dd_cli/src/remote.rs` | `work_not_saved_is_never_lost_without_a_person`, `mcp_never_loses_the_scene_without_a_person`, `http_and_utcp_never_lose_the_scene_without_a_person`, `a_direct_link_never_loses_the_scene_without_a_person`, `no_way_of_http_loses_work_without_a_person`, `a_line_of_a_script_waits_for_a_person_before_it_loses_work`, `a_client_gone_takes_its_request_from_the_person`, `a_call_of_a_terminal_waits_for_the_person_in_front_of_the_host`, `changes_made_as_a_call_comes_are_kept`, `another_project_asks_for_the_scene_and_says_where_its_end_is_read`, `changes_made_after_the_call_are_not_admitted` |
| Une seconde demande pendant un changement est refusée | tenue | `t3dd_editor/src/command.rs` | `another_project_asks_for_the_scene_and_says_where_its_end_is_read` |
| L'IA reçoit une réponse vraie, à travers le changement de liaison | tenue | `t3dd_cli/src/relay.rs`, `remote.rs`, `t3dd_command/src/gate.rs` | `a_change_of_project_ends_as_the_editor_says`, `a_host_that_opens_its_entry_point_again_is_reached_again`, `an_end_read_later_is_pending_and_names_its_reader` |

Fautes posées sur une branche supprimée depuis, sous Linux et macOS. Toutes sont rouges :

| Faute | Ce que l'essai dit |
|---|---|
| Le fil détaché après l'arrêt ne libère pas les graphes | « nothing holds the registry of the engine left » : cinq prises au lieu de zéro ; « nothing holds the one before » |
| Le moteur suivant démarre avant la fin du précédent | « a host runs already in this process » |
| L'éditeur n'ouvre pas sa liaison après un échec | aucune liaison annoncée |
| Une scène non enregistrée n'est pas contrôlée | l'ouverture passe au lieu d'`editor.unsaved` |
| Un changement fait après l'appel est admis | l'essai refuse de le perdre |
| L'ouverture répond « faite » tout de suite | « faite » au lieu de « en attente » |
| Une seconde demande passe pendant un changement | « one change at a time » |
| Un échec garde l'étape en cours | « asked again » |
| La réponse en attente ne nomme pas sa lecture | aucune lecture nommée |
| Le relais prend la lecture du dossier pour la fin | « faite » au lieu de rien |
| Le relais garde l'ancien secret | « the token of the session is wrong » |
| La boucle servie laisse ses fenêtres ouvertes | « its window closed with it » |
| Une boucle inconnue est acceptée | aucun refus |

- **Défaut trouvé et corrigé** : un moteur arrêté restait en mémoire. Le fil de la fenêtre part après l'arrêt. Il
  empêchait l'arrêt de libérer les graphes remplacés, qui tiennent le registre des commandes, donc tout le moteur.
  Le défaut existait avant ce lot ; un seul moteur par programme le cachait.
- **GitHub** : le passage de la tête de la branche dit l'état final, sous macOS, Linux et Windows.
- **Pas essayé à la date de ce lot** : aucune fenêtre n'avait été ouverte. L'essai réel du 2026-12-26, plus bas, a
  ouvert l'éditeur depuis. La mémoire de la carte graphique n'a pas été mesurée. Les essais 9 à 17 ci-dessus que cet
  essai réel ne nomme pas restent à faire dans l'éditeur ouvert.
- **Relecture complète** : faite par un agent neuf, en quatre tours. **Conformité** : faite par un agent neuf ; ses écarts sont corrigés plus bas.
- **Défauts trouvés à la relecture et corrigés** :
  - un dossier relu avant la demande faisait avancer le changement ;
  - la scène de `--scene` s'ouvrait dans un autre projet ;
  - une liaison refusée après un échec ne se rouvrait plus ;
  - cette liaison rendait à une IA les droits que la personne lui avait retirés ;
  - le relais pouvait dire « faite » pour le changement d'un autre programme ;
  - une alerte d'IA sans réponse retenait le changement sans fin ;
  - après un échec, l'éditeur gardait en mémoire l'ancien moteur, par le service de son en-tête ;
  - la liaison de l'ancien moteur finissait après lui, et effaçait les fichiers de la liaison suivante ;
  - une fenêtre cachée ne finissait pas le changement après la fermeture d'une boîte ;
  - après un dossier illisible, l'éditeur sans moteur ne montrait plus les trois choix ;
  - un moteur quitté avant l'ouverture de sa liaison disait une erreur au journal, sans qu'aucune n'existe.
- **Établi par lecture seule**, sans essai : l'alerte d'IA, la fenêtre cachée, les trois choix après un dossier
  illisible et l'erreur tue du moteur quitté. Les trois premiers demandent une vraie fenêtre.

Fautes posées à la relecture, sur une branche supprimée depuis :

| Faute | Essai rouge |
|---|---|
| Tout dossier lu fait avancer le changement | `a_folder_read_before_the_change_does_not_end_it` |
| La scène de `--scene` suit dans un autre projet | `the_scene_of_the_launch_opens_in_no_other_project` |
| La liaison refusée est perdue | `an_entry_point_that_did_not_open_opens_at_the_next_try` |
| Les droits retirés reviennent | `a_project_that_does_not_start_is_said_and_another_opens` |
| Le numéro de l'appel n'est pas gardé | `a_change_says_where_it_is_and_what_it_goes_back_to` |
| Le relais ne compare pas ce numéro | `a_change_of_project_ends_as_the_editor_says` |
| La scène de `--scene` ne revient pas avec son projet | `the_scene_of_the_launch_opens_in_no_other_project` |
| Deux changements ne se distinguent pas | `a_change_says_where_it_is_and_what_it_goes_back_to` |
| `waits_for` reste après la lecture | `a_folder_read_before_the_change_does_not_end_it` |
| Le service de l'en-tête de l'ancien moteur est gardé | `a_project_that_does_not_start_is_said_and_another_opens` |
| La fin du fil de la liaison n'est pas attendue | le même essai, dans 5 passages sur 30 |
| Le dossier de la liaison suit un réglage qui attend un redémarrage | `the_values_kept_follow_all_but_the_folder` |

**Écarts de la conformité corrigés, 2026-12-25.**

| Écart | Correction | Essai |
|---|---|---|
| Une IA reprenait, dans le moteur suivant, les droits retirés pour la séance | le retrait passe, avant l'ouverture de la liaison | `the_agents_are_allowed_no_more_in_the_next_project`, `only_what_was_taken_back_goes_from_engine_to_engine`, `a_project_that_does_not_start_is_said_and_another_opens`, `the_agents_of_the_next_host_are_allowed_what_both_allow` |
| Un accord donné sans moteur, après un échec, servait encore au projet essayé ensuite | il part avec la liaison de l'éditeur | `an_accord_for_the_session_ends_with_its_project` |
| Un dossier illisible, un moteur présent, ne se disait qu'au journal | un avis le dit à la personne | aucun : il demande une vraie fenêtre |
| La scène de départ était refusée pendant la fermeture de la scène d'avant | elle attend cette fin | `the_first_scene_waits_for_the_one_before_to_close` |
| La liaison d'un moteur fini hors délai effaçait les fichiers de la suivante | une liaison n'efface que les fichiers qu'aucune autre n'a repris | `an_endpoint_that_ends_late_leaves_the_files_of_the_next` |

Fautes posées sous macOS, chacune puis retirée. Toutes sont rouges :

| Faute | Essai rouge |
|---|---|
| Le retrait ne passe pas au moteur suivant | `the_agents_are_allowed_no_more_in_the_next_project`, `a_project_that_does_not_start_is_said_and_another_opens` |
| Les réglages du nouveau moteur ne le disent pas | `the_agents_are_allowed_no_more_in_the_next_project` |
| Un droit ajouté passe | le même essai, `the_agents_of_the_next_host_are_allowed_what_both_allow` |
| Une classe accordée aux IA quitte la liste que lisent les terminaux | `the_agents_of_the_next_host_are_allowed_what_both_allow` |
| Un refus des réglages de départ passe | `only_what_was_taken_back_goes_from_engine_to_engine` |
| Un droit redonné « à confirmer » devient accordé | `only_what_was_taken_back_goes_from_engine_to_engine` |
| La scène de départ est demandée aussitôt | `the_first_scene_waits_for_the_one_before_to_close` |
| Un accord du premier projet sert dans le second | `an_accord_for_the_session_ends_with_its_project` |
| Un accord donné sans moteur reste au projet suivant | `an_accord_for_the_session_ends_with_its_project` |
| Les fichiers s'effacent par leur seul nom | `an_endpoint_that_ends_late_leaves_the_files_of_the_next` |

- **Corrigé le 2026-12-26** (demande 384) : `discard` ne demandait un accord que par MCP. Une seule règle, dans la
  porte unique des commandes, vaut pour toute commande qui a cet argument : `editor.project.open`,
  `editor.scene.open`, `editor.document.close`, `editor.app.close`, `editor.rescue.restore`. Elle vaut aussi dans un
  lot. Sans personne devant l'éditeur, la réponse est `command.needs_confirmation`, et la scène reste.
- Un changement fait entre la demande et son exécution n'est pas perdu : la commande répond `editor.unsaved`.
- Le plan de ces cinq commandes dit la perte avant l'accord : « the changes not saved of the scene are lost: this
  cannot be undone ». Il le dit dans l'essai à blanc et dans `command.needs_confirmation`. Il n'en dit rien quand rien
  n'est perdu. Avant l'accord, la porte sait qu'un travail n'est pas enregistré, mais ne lit pas la scène. Pour un
  onglet ou un projet, le plan montré dit donc « if this closes the scene ». Le plan d'un lot le dit aussi, dès
  qu'une étape peut perdre ces changements : « a step may lose the changes not saved: this cannot be undone ».
- **Trouvé à la relecture et corrigé** : un client HTTP parti laissait sa demande à l'écran, et un accord donné ensuite
  faisait perdre la scène pour personne. Sa demande part maintenant avec lui, comme par MCP. `t3dd call` rendait
  `command.needs_confirmation` puis finissait : sa demande partait avec lui, et la personne ne pouvait plus accepter.
  Il attend maintenant sa réponse. Il le dit avant sur la sortie d'erreur, avec la durée la plus longue. Sans réponse à
  temps, il finit avec le statut 3, comme avant. Un serveur HTTP lié à l'éditeur avant l'ouverture de sa fenêtre
  répondait tout de suite, et sa demande restait à l'écran : il relit maintenant si une personne répond, puis refait l'appel, qui attend sa réponse.
- Un fichier ou un dossier de projet illisible se dit dans la langue de la personne, avec son chemin entier. Après un
  échec, `host.project_not_opened` donne le remède et nomme `editor.project.get_change`.

Fautes posées sous macOS, chacune puis retirée. Toutes sont rouges :

| Faute | Ce que l'essai dit |
|---|---|
| La porte ne demande rien pour une perte, et la commande croit `discard` | « nobody asked », avec les cinq commandes, par MCP, par HTTP et UTCP, par la liaison directe |
| La même, à travers le serveur HTTP | « nobody asked », par la route des commandes et par MCP sur HTTP |
| La commande seule croit `discard` | le changement fait entre-temps est perdu |
| L'état de la scène n'est pas dit à la porte | personne n'est interrogé |
| La classe `destroy` accordée vaut un accord | l'appel passe |
| Un droit retiré de `http.*` n'est pas redit à l'hôte | l'appel attend au lieu d'être refusé |
| Le texte brut du moteur est montré | le texte traduit manque |
| Une ligne de script ne demande rien | personne n'est interrogé |
| L'appel d'un client HTTP parti n'est pas abandonné | « her request stays » |
| Le terminal ne dit pas ses droits à l'hôte | `command.needs_confirmation` tout de suite, et la demande a disparu |
| Le terminal les dit aussi pour la réponse d'une personne | sa réponse est refusée, `command.permission_denied` |
| Le relais ne lit pas le remède | « correct what it says » au lieu du remède |
| L'outil lié avant la fenêtre ne relit pas si une personne répond | « her request stays » |
| La connexion d'une demande est lâchée quand personne n'est devant l'hôte | aucune demande n'attend plus, au lieu de deux |
| Une demande sans réponse à temps finit comme un échec | statut 1 au lieu de 3 |

**Essai réel, 2026-12-26.** Tête `986369d0f`, macOS 27.2, Apple M2 Max. Environ 50 changements de projet par
`editor.project.open`. Ces chiffres valent pour cette tête seulement : les corrections faites après elle n'ont pas été
mesurées.

| Mesure | Résultat |
|---|---|
| Fils du programme | de 37 à 43, sans hausse |
| Mémoire (`footprint`), 26 derniers changements | de 1150 à 1297 Mo ; la hausse passe de 18 à environ 2 Mo par changement |
| Objets alloués, six derniers changements | stables : 127 678, puis 127 339 |
| Fuites (`leaks`) | 0 |

- **Pas expliqué** : la hausse d'environ 2 Mo par changement. Les objets alloués sont stables et `leaks` ne trouve rien.
  La promesse sur la mémoire reste donc « en partie ».

- Le mainteneur a essayé l'éditeur le 2026-12-25. Il répond « Tout va bien ».
- **Défaut trouvé** : l'essai 12 ne tenait pas. Un `settings/project.toml` abîmé s'ouvrait avec les réglages par
  défaut, état `ready`, sans erreur.
- **Défaut trouvé** : une réponse sur 50 environ était `link.interrupted`, alors que le changement avait réussi.

**Fichier de réglages abîmé, corrigé le 2026-12-26.** Le texte de la spec était juste. Le moteur prenait un fichier
refusé en entier pour un simple avertissement. L'essai présent employait seulement un dossier absent : il ne voyait
pas la faute.

| Promesse | Fichier | Essai |
|---|---|---|
| Un projet aux réglages abîmés ne s'ouvre pas ; une IA lit le code, le fichier, la ligne et le remède ; le fichier reste intact | `t3dd_engine/src/boot/mod.rs`, `t3dd_editor/src/app/engine_change.rs` | `a_project_whose_settings_are_damaged_is_not_opened_and_its_fault_is_said` |
| La personne lit le fichier et la ligne, dans sa langue ; un lancement en échec propose le projet d'avant | `t3dd_editor/src/project_change.rs` | `a_launch_that_failed_names_the_file_to_correct` |
| Ce que le démarrage laisse de côté arrive à l'éditeur | `t3dd_engine/src/host/mod.rs`, `t3dd_editor/src/engine_host.rs` | `what_the_start_leaves_out_of_the_settings_is_handed_to_the_editor` |
| Le fichier abîmé de la personne est mis de côté avant toute écriture | `t3dd_settings/src/commands/player.rs` | `a_file_of_the_player_that_is_no_json_is_set_aside` |
| Une réponse donnée pendant l'arrêt de la liaison arrive | `t3dd_link/src/endpoint.rs` | `an_answer_given_as_the_endpoint_stops_is_read` |
| Une liaison cassée avant la réponse nomme la lecture | `t3dd_cli/src/relay.rs` | `a_change_of_project_cut_names_what_reads_it` |

Fautes posées sous macOS, chacune puis retirée. Toutes sont rouges :

| Faute | Ce que l'essai dit |
|---|---|
| Un fichier refusé en entier n'est qu'un avertissement | « opened on the defaults » |
| Le refus du moteur est gardé comme simple texte | `error_code` est vide |
| Le projet d'avant est perdu au lancement | « one » au lieu de « two » |
| Ce que le démarrage laisse de côté n'est pas transmis | la liste est vide |
| Le fichier abîmé de la personne est réécrit | aucun fichier mis de côté |
| La réponse reste dans la file du registre à l'arrêt | la liaison finit sans la réponse |
| La réponse reste dans le tampon de la connexion | la liaison finit sans la réponse |
| Le relais répond comme pour tout autre appel coupé | `editor.project.get_change` n'est pas nommée |

- **Pas essayé** : la question à l'écran, au lancement comme au changement. Elle demande une vraie fenêtre.
- **Limite** : au lancement, aucune liaison ne s'ouvre après un échec, comme dit plus haut. Une IA lit alors la raison
  sur la sortie d'erreur du programme.

**Relecture de cette correction, 2026-12-26.** Un agent neuf a relu le code. Il a trouvé et corrigé cinq défauts :

| Défaut | Correction | Essai |
|---|---|---|
| Un `project.toml` qui n'est pas du texte UTF-8 était refusé sans sa ligne | la place du premier octet faux suit le refus | `the_editor_refuses_a_project_with_a_file_of_settings_refused_whole` |
| Un dossier de plateformes ou de profils impossible à lister laissait ouvrir le projet | c'est un échec, comme un fichier perdu | le même essai |
| Un fichier d'un éditeur plus récent était dit abîmé, à corriger | la question et le remède disent d'ouvrir le projet avec cette version | le même essai, `a_launch_that_failed_names_the_file_to_correct` |
| « Revenir au projet précédent » pouvait ramener au même projet, nommé avec `..` ou une barre finale | les dossiers se comparent une fois leurs mots résolus | `a_launch_on_damaged_settings_names_the_file_and_another_project` |
| Le nouveau nom du fichier de la personne, mis de côté avant une écriture, n'était dit nulle part | le journal du moteur le dit | aucun : une ligne de journal |

- `a_launch_on_damaged_settings_names_the_file_and_another_project` joue le lancement sans fenêtre : le démarrage,
  l'attente du moteur, l'échec, le journal et le projet d'avant. Seule la question à l'écran manque.
- `what_the_start_leaves_out_of_the_settings_is_handed_to_the_editor` couvre aussi le fichier Global abîmé.

**Essais à l'écran, 2026-12-27.** macOS, éditeur compilé à `34863c4ae`.

| Essai | Résultat |
|---|---|
| 46 changements de projet par `t3dd`, dans le même processus | aucun `link.interrupted` |
| Le démarrage du moteur, sur un Mac très chargé | trois changements au moins ont échoué par `editor.engine_host.start_wait_ms` (10 s) ; l'essai suivant a réussi |
| Mémoire, six changements de plus | 213 851, puis 213 875 blocs vivants : pas de fuite vue |
| `project.toml` abîmé | le mainteneur a vu le titre, le chemin, la ligne, la colonne et les trois boutons |
| Une IA ouvre un projet sans `discard`, travail non enregistré | refus `editor.unsaved` |
| Le même appel avec `discard` | l'alerte dit la perte |
| L'accord donné après la fin de la demande | rien ne part, et l'éditeur le dit |
| L'accord donné à temps | le projet change |

- **Pas essayé** : un clic sur chacun des trois boutons du fichier abîmé ; le refus de la demande de l'IA.
- **Défaut trouvé une fois** : `t3dd` a rendu `host.unreachable`, « bounding a read: Invalid argument », alors que le
  projet s'était ouvert. macOS refuse de borner la lecture d'une connexion que l'hôte a déjà fermée.
- **Correction** : `t3dd_link/src/client.rs` lit alors sans attendre ce que l'hôte a dit avant de fermer. `t3dd` suit donc
  le changement jusqu'à sa fin. Sans réponse reçue, la liaison est dite coupée (`link.interrupted`). Essai :
  `an_answer_of_a_host_gone_before_the_bound_is_read_then_the_link_is_cut`.
