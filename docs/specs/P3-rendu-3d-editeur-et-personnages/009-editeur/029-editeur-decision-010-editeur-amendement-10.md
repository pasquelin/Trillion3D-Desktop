# editeur — amendement 10
Index : [editeur.md](014-editeur-sommaire-et-validation.md) · [amendements](../../P3b/009-editeur/README.md)

### Amendement 10 — les essais de l'éditeur lisent le temps de travail d'un fil (2026-12-10)

Écrit par l'implémenteur du lot `editeur-essai-dessin-sous-charge`, branche `lot/editeur-essai-dessin-sous-charge`, à la demande de l'agent qui conduit, après le premier tour de la relecture complète du lot. Amendement de précision : aucune promesse retirée (DEC-264), aucun réglage nouveau, aucun `unsafe` dans l'éditeur, rien de ce que l'éditeur livre ne change. Validé par : DEC-233, par l'agent qui conduit, le 2026-12-10, après la relecture complète (les dernières retouches lues par lui, DEC-243) et la conformité du lot.

**Pourquoi.** L'essai `the_library_draws_its_first_image_and_each_kind_within_an_image_of_the_screen` bornait le temps d'horloge de chaque dessin de la bibliothèque. Sur une machine chargée (charge de plus de 150 pour 12 cœurs), le fil de l'essai attend son tour, et des pics de 50 à 146 ms le faisaient échouer au hasard sans que le dessin y soit pour rien. La bibliothèque standard ne lit pas le temps de travail d'un fil, et aucune aide du dépôt ne le faisait.

**Ce qui change.**
- `rustix` 1.1.6, clé de l'espace de travail déjà prise par `t3dd_frame`, `t3dd_tasks` et `t3dd_topology`, entre dans les **dépendances d'essai** de `t3dd_editor`, sous macOS seulement (les essais de l'éditeur n'y sont compilés que là), avec les options de l'espace de travail (`thread`, `std`, `time`). Sa chaîne sous macOS : `errno`, `libc`, `bitflags`, toutes sous MIT OR Apache-2.0 et déjà dans le graphe. Le §10 gagne sa ligne, et sa mention parmi les bibliothèques tierces qui contiennent du `unsafe`.
- Une aide d'essai, une seule : `test_kit::thread_work_ms`, le temps de travail du fil appelant pendant un travail (`CLOCK_THREAD_CPUTIME_ID`). Elle compte le travail du fil, pas ses attentes.
- L'essai dessine la bibliothèque `LIBRARY_RUNS` (5) fois, chaque installation refaite (texte, toile, `Ui`, entrées) ; seul le premier passage est froid pour le processus, le moindre garde le coût du dessin sur un processus chaud. Le temps de travail de chaque image reste sous une image de l'écran à la cadence supposée par défaut (§3.15), choisie comme borne de l'essai : `editor.present.assumed_rate_hz`, 60 Hz, soit 16,7 ms. Le temps d'horloge reste sous `LIBRARY_WALL_MOST_MS` (100 ms) : seul un dessin qui attend (disque, verrou, autre processus) l'atteint, ce que le temps de travail ne voit pas.

**Mesuré** (MacBook Pro M2 Max, build d'essai, charge de 87 à 108 venue d'autres processus) : la première image prend 2,8 ms de travail et 2,8 ms d'horloge au moindre de cinq, sans charge ajoutée (15 lancements) comme avec 24 processus `yes` sur les 12 cœurs (40 lancements, aucun échec). Une boucle de travail posée dans le dessin (environ 20 ms) fait échouer la borne de travail ; une attente de 150 ms fait échouer la borne d'horloge, la borne de travail passant (3,2 ms).

