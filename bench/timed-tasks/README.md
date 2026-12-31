# timed-tasks — ce que les programmes mesurés partagent de l'ordonnanceur

Une bibliothèque des bancs, pas un banc : elle ne mesure rien seule et n'écrit aucun résultat.
Elle écrit une fois ce que les programmes mesurés (`timed/`) faisaient chacun de leur côté avec
l'ordonnanceur de `t3dd_tasks` (décision du conducteur du 2026-12-08 : pas de doublon) :

| Pièce | Ce qu'elle fait |
|-------|-----------------|
| `machine` | la topologie de la machine, lue sur elle (DEC-148), avec la ligne et la page que lit la mémoire du moteur |
| `config` | les réglages de base d'un ordonnanceur de banc : `frame` workers d'image, aucun de service (`NO_SERVICE_WORKER`), la sonde éteinte, le reste aux défauts déclarés de la crate bâtie |
| `fits` | refuse plus de fils occupés que d'unités de la machine, en nommant le chemin et ce qu'il faut baisser |
| `started` | démarre un ordonnanceur et contrôle ses workers (autant d'image que demandé, aucun de service) ; l'arrête s'il le refuse |
| `install` | compile, lie, réserve une place et installe un graphe, nommé dans ses refus par le mot que l'appelant donne (`the bench`, `an image`) |
| `run_once`, `RunWords` | une course d'un graphe dans la bande d'une image, depuis le fil rattaché, jusqu'à sa fin ; ses échecs dits par les mots que l'appelant donne |

Elle sert `bench/ordonnanceur/timed` et `bench/timed-gpu`. Chacun garde ses textes : les mots de
ce qu'ils nomment (`fits`, `install`, `run_once`) sont donnés par l'appelant, si bien que les
messages et les refus de l'ordonnanceur (« a run of the bench », « the graph of the bench »…) et
ceux des programmes de `t3dd_gpu` (« a run of the image », « the graph of an image »…) sont ceux
d'avant ; l'ordonnanceur ajoute à `started` son contrôle des places de participant.
`bench/timed-gpu` en tient `bench/gpu-plan/timed` et `bench/gpu-encodage-copies/timed`. **Rien de la couche graphique n'y entre** : l'ordonnanceur ne
tire jamais `t3dd_gpu`.

**Dans le cadre à deux bâtis** (`bench_runner::pair`) : la bibliothèque est dans l'arbre du commit
du banc, que les copies prennent en entier ; elle dépend par chemin de `crates/t3dd_tasks`,
`t3dd_topology` et `t3dd_alloc`, si bien que chaque copie la bâtit contre la `t3dd_tasks` qu'elle
a remise. Elle ne nomme que l'interface publique de l'ordonnanceur ; vérifié le 2026-12-08 en
bâtissant et en lançant à la main les programmes de `ordonnanceur`, `gpu-plan` et
`gpu-encodage-copies`. **Si une tête change cette interface**, le bâti d'une des copies échoue et
le banc s'arrête.

Un projet Cargo à lui, hors du workspace, contrôlé par `dev.bench.check` comme les bancs ;
aucune option, aucun `unsafe`.
