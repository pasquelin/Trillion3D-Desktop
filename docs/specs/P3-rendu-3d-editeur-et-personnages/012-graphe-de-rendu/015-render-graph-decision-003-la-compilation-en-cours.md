# render-graph — amendement 3
Index : [render-graph.md](001-render-graph-sommaire-et-validation.md) · [amendements](../../P3/012-render-graph/README.md)

### Amendement 3 — la compilation en travail de fond, telle que le lot `graphe-compilation-de-fond` la code (validé par l'agent qui conduit le 2026-12-15 (DEC-233), après une lecture de conformité, sa reprise et la relecture de la porte par l'agent qui conduit, `3c87193b8`)

**Brouillon, à valider par l'agent qui conduit (DEC-233).** Écrit le 2026-12-15 par l'architecte sur
la branche `design/render-graph-compilation-de-fond`, partie de `develop` à `705162e00`, sur la
consigne de l'agent qui conduit, après la lecture de conformité du point 11 de l'amendement 1 (écarts
G1, M1 à M8). **Il reprend** le point 11 de l'amendement 1 (validé), sa ligne
`graphe-compilation-de-fond` du §14 et la part du point 54 qui lui est renvoyée (« la compilation en
cours » de `render_graph.status`), pour que ce lot se code tel quel. **Numéro** : 3, vérifié libre le
2026-12-15 par `git log --all -S "Amendement 3" -- docs/specs/P3-rendu-3d-editeur-et-personnages/012-graphe-de-rendu/001-render-graph-sommaire-et-validation.md` (aucun commit) et dans
les fichiers de `docs/specs/P3-rendu-3d-editeur-et-personnages/012-graphe-de-rendu/001-render-graph-sommaire-et-validation.md` des onze arbres de `git worktree list` (deux
amendements au plus). **Note jumelle** : `core.md` amendement 100 (brouillon, même branche), pour deux
ajouts à `t3dd_module` (l'annulation d'un travail qui n'a pas commencé ; la lecture d'un ticket).
**Aucune promesse retirée (DEC-264)** : la compilation hors de l'image et hors du lot de service (§3.7,
amendement 1 point 11 (3)), l'annulation par ticket à une contribution nouvelle, la forme gardée sur
`Cancelled` et `Interrupted`, les deux priorités de l'inventaire (amendement 1 point 11 (2)), « la
compilation en cours » de `render_graph.status` (§9) sont tenues, et précisées ; les seuls mots retirés
sont ceux d'un mécanisme, « le compilateur prêté », qui n'a plus d'objet (point 2), et la sortie de la
tâche, qui ne compile plus le graphe de l'ordonnanceur (point 2) : ce que la personne obtient ne change
pas. **Précision d'un mécanisme** (décision de l'agent qui conduit, DEC-090 ; ce n'est pas un retrait
de promesse) : l'amendement 1 point 11 (3) disait « une contribution nouvelle pendant une compilation
annule l'ancienne par son ticket » ; désormais l'annulation est **toujours demandée par le ticket**,
mais elle ne prend effet que sur un travail dont aucun pas n'a tourné (`core.md` amendement 100 point 1),
et un travail dont le pas a commencé va au bout, sa forme mise en place (point 4 (c)). Raisons : un pas
indivisible déjà commencé ne pouvait de toute façon pas s'arrêter (`core.md` amendement 86 point 6 (c) :
« un pas indivisible déjà lancé finit son calcul ») ; et ce que la personne obtient s'améliore : la forme
avance pendant un glissé au lieu d'être jetée à chaque demande (point 4 (c), alternative (A)). **Un réglage neuf** (`render_graph.compile.retry_after_ms`, point 9) ; aucune commande, aucun code
d'erreur, aucun événement, aucune dépendance neufs ; aucun `unsafe`. Le statut et le bloc « Validation »
ne changent pas.

**Ce que la personne verra.** Rien, et c'est le but : quand une fenêtre grandit au-delà de sa marge,
qu'une vue s'ouvre ou qu'un niveau de rendu change, le plan du rendu se refait à côté ; les images
continuent avec l'ancien plan, puis prennent le nouveau ; le point de service de la piste principale ne
s'allonge plus du temps de la compilation. `render_graph.status` dit, par sortie, la compilation en
cours, sa priorité, son âge et son ticket.

**Ce que l'amendement fait mieux.** (a) **Contre le moteur étudié** (la spec, RDG-F1) : son graphe se
reconstruit et se compile à chaque image, sur le fil qui le soumet ; ici, une compilation par
changement de forme, hors de l'image **et** hors du lot de service, et jamais deux pour une même sortie
en même temps. (b) **C-10** : le pas de la piste principale ne porte plus la compilation (jusqu'à 1 ms
pour 300 passes et 1 000 ressources, le seuil du §3.7) ; **C-6** : le glissé d'une fenêtre ne coûte plus
une compilation par point de service. **C-11** : sans objet direct (même image) ; un graphe plus riche
se paie hors du temps de l'image. (c) **Mesure** : `bench/graphe-rendu`, scénario « recompilation »
(lot `graphe-banc`) : la durée du lot de service pendant un changement de forme au p99, avant (code de
`graphe-L1`) et après ce lot, seuil de `core.md` amendement 86 point 12 bis (le lot de service tient sa
part du pas) ; `bench/pacing`, scénario « recompilation en fond » (C-6, §12). Mesuré sur la machine de
mesure du moment ; ailleurs, conçu sans être mesuré (DEC-148).

