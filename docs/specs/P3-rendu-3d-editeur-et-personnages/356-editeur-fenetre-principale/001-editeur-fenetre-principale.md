# 356 — `editeur-fenetre`

- **Famille** : P3b
- **État** : PAS FAIT
- **Ce que c'est** : pas 8

## Ce que la spec 357 laisse à celle-ci

L'éditeur sert lui-même son en-tête par `t3dd_system_ui::SoleHeader`, parce qu'il tient encore sa propre boucle. Ce pas doit :

1. Donner l'en-tête à la boucle du module `window`, et retirer `SoleHeader`.
2. Inscrire dans l'éditeur les commandes `system_ui.status`, `system_ui.buttons.*` et `system_ui.header.get`, promises par la spec 403.


## Précision : l'éditeur et le conducteur dans le même hôte

L'éditeur et le conducteur du moteur vivent dans un seul hôte. Les modules qui présentent peuvent ainsi afficher dans la fenêtre de l'éditeur.

| Ce que l'éditeur demande à la fenêtre | Ce que `t3dd_platform` donne | Ce qui manque |
|---|---|---|
| Une boucle sur le fil principal, à côté du conducteur | Le module `window` et sa réalisation, à choisir (`WindowModule::new`) | Rien : l'éditeur donne sa boucle |
| Sa fenêtre principale connue des modules | `window.create`, l'identité de la fenêtre, sa tenue partagée | Rien : l'éditeur prête sa fenêtre |
| L'en-tête et ses boutons | `system_ui` sur la boucle du module | Rien : la boucle dit à l'en-tête les moments, le pointeur et les pressions |
| Le signe d'une touche, la place du pointeur, les fenêtres filles | La ligne des événements (`EventLine`) et les fenêtres filles | Écrire l'éditeur sur cette ligne ; il lit encore les événements de `winit` |

- L'hôte démarre sur son fil. Le fil principal reçoit ensuite le moteur (`Engine::given_to_main`) et fait tourner la boucle.
- Les commandes de l'éditeur ont leur piste, à côté de celle du conducteur (spec des commandes, §3.5.1).
- Le monde du moteur commence en pause (`EngineBuilder::paused`). Raison : l'éditeur au repos ne calcule rien.
- Les modules `input`, `window` et `system_ui` tournent. Les autres sont seulement déclarés, jusqu'à la présentation par le moteur (pas 9).
- Si le module `window` est éteint au démarrage, l'hôte sert seulement les réglages. L'éditeur fait alors tourner sa boucle seul.
- Si le moteur s'arrête, l'éditeur reste ouvert et le dit.
- La fenêtre principale se montre quand ses boutons sont sur la ligne de l'en-tête. L'attente ne dépasse pas `editor.engine_host.start_wait_ms`.
- Le module `system_ui` donne son service à l'éditeur (`SystemUiModule::new`). Raison : l'éditeur dessine hors du monde du moteur.
- Sans le module `window` ou sans `system_ui`, les boutons restent là où le système les met.
- Le travail qui fait un monde, celui qui lâche l'ancien, la lecture d'un projet et la lecture d'un dossier sont des tâches de l'ordonnanceur de l'hôte. Sans hôte, ou si l'ordonnanceur refuse, un fil nommé fait le travail.
- Un seul dossier se lit à la fois. Le dernier dossier demandé pendant une lecture se lit ensuite.

## Rapport

(à écrire à la fusion : relecture complète, conformité, `tools/check.sh`)
