# timed-gpu — ce que les programmes mesurés de `t3dd_gpu` partagent

Une bibliothèque des bancs, pas un banc : elle ne mesure rien seule et n'écrit aucun résultat.
Elle écrit une fois ce que les programmes mesurés (`timed/`) des bancs de `t3dd_gpu` faisaient
chacun de leur côté (décision du conducteur du 2026-12-08 : pas de doublon) :

| Pièce | Ce qu'elle fait |
|-------|-----------------|
| `ImageGraph::start` | la mise en place d'une forme : les fils occupés (P parts et le fil du programme) contrôlés contre les unités de la machine, l'ordonnanceur de P parts démarré et ses workers contrôlés, le fil du programme rattaché, le veilleur de l'appareil démarré sur cet ordonnanceur (`GpuDevice::start_watch_on`), le graphe d'une image installé : le nœud qui encode de la crate (`NativeEncodeTask`) et son nœud qui soumet (`SubmitTask`), faits par la porte de l'image de l'appareil (`GpuDevice::image_access`, `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` ligne 3 (f)) comme le module les fait, chacun enveloppé par un nœud qui lit l'horloge juste avant et juste après l'appel de la crate, rien entre les deux ; laissé tomber, le fil rattaché part, puis l'ordonnanceur s'arrête |
| `ImageGraph::image`, `Bands`, `push` | une image : ses cases réservées, les bandes que le programme prête (`Bands::lend`) et reprend (`Bands::take_back`), son graphe couru jusqu'à sa fin, une valeur propre soumise et attendue ; ce que les nœuds enveloppés en ont lu (`Reading`) |
| `play_lots`, `LotCounts`, `LotSums`, `Refused` | les lots d'une forme : la première image de l'appareil à part, l'échauffement, les lots gardés, chaque image contrôlée (interne : `not_as_asked`, pas un plan, pas une soumission, pas P blocs, aucun appel des parts), le lot refusé écrit une fois |
| `machine` | la topologie de la machine, lue sur elle (DEC-148), redonnée de `bench/timed-tasks` |
| `options_for` | les options d'un appareil de P parts : P cases d'image au moins, la réserve d'une file relevée au plancher que la crate exige |

Chaque programme garde ce qui est à lui : son appareil, ses bandes, ce qu'il somme d'une image, les temps qu'il lit
(`bench/gpu-plan` lit le plan, les parts et la soumission sur la réalisation de référence ;
`bench/gpu-encodage-copies` lit les parts sur Metal).

**Dans le cadre à deux bâtis** (`bench_runner::pair`) : la bibliothèque est dans l'arbre du commit
du banc, que les copies prennent en entier ; elle dépend par chemin de `crates/t3dd_gpu`,
`t3dd_tasks`, `t3dd_topology`, `t3dd_alloc` et `t3dd_base`, si bien que chaque copie la bâtit
contre les crates qu'elle a remises (la tête dans l'une, la référence dans l'autre). Elle ne
nomme que l'interface publique de la couche que les lignes mesurées ne changent pas ; vérifié le
2026-12-08 : pour `gpu-encodage-copies`, contre les trois crates de `c087f19c4` (son « avant ») et de
`188289216` (son « après »), le programme bâti et lancé à la main ; pour `gpu-plan`, contre la
`t3dd_gpu` du commit du banc (`develop` à `dd6bc2cf2` et plus, la base commune de tout lot qui en
part, sa référence par défaut) et contre celle de `0d8c542b3` (avant `lot/doublons-7`), bâti. **Si une
tête change cette interface**, le bâti d'une des copies échoue et le banc s'arrête : il ne mesure
jamais un autre programme.

**Ce qu'elle prend ailleurs.** De `bench/timed-tasks` : la topologie de la machine (`machine`,
qu'elle redonne), les réglages de base d'un ordonnanceur, le contrôle des fils occupés et une
course d'un graphe. De `bench/shared` (`bench-runner`, par son seul côté commun,
`default-features = false`) : `PROGRAM_THREADS`, le seul compte du fil du programme, que la
commande contrôle aussi (`bench_runner::pair::parts_fit`).

**Ce qu'elle donne aussi** : `nanos`, la durée d'une lecture de l'horloge en nanosecondes,
saturée (`bench/gpu-encodage-copies/timed/src/surface.rs` y lit ses tours) ; `ONE_PER_IMAGE`, un
plan et une soumission par image, ce que `not_as_asked` exige et que `gpu-plan` écrit comme
lectures d'une valeur de plan ou de soumission.

Un projet Cargo à lui, hors du workspace, contrôlé par `dev.bench.check` comme les bancs ;
aucune option, aucun `unsafe`.
