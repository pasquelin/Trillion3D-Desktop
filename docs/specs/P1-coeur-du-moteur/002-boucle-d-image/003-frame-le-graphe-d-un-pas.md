# frame — 3. Architecture … 3.7 Le graphe d'un pas (partie 2/2)
Index : [frame.md](001-frame-sommaire-et-validation.md)

### 3.7 Le graphe d'un pas

Accord donné par l'agent qui conduit le chantier aux trois designs (R1), **retenu par
`ordonnanceur.md` (`7a8bf74`, §3.8) après un essai compilé** (1 400 pas, aucune faute, 0
allocation, l'entrée rendue même en cas de faute) :

1. le monde part et revient comme **entrée possédée** du lot ;
2. les nœuds de systèmes tiennent la **possession partagée du stockage** : une `StorageShare`
   (opaque, sans `Clone`), prise par `StorageBinding::share` quand le graphe est **lié**, au nœud
   S6 du lot de service (S2 pour une piste qui naît), donc hors d'un pas (forme B de `ecs.md`,
   `ordonnanceur.md` §3.7) ; ils ne passent pas
   par l'entrée ; les parts sont rendues quand le graphe est retiré, et `world.status` les compte ;
3. l'ordonnanceur offre un **nœud exclusif** : une barrière dans le graphe, dont la tâche reçoit
   l'entrée en exclusif (`&mut`) pendant qu'aucun autre nœud du graphe ne tourne ;
4. un pas est **un seul graphe** ; un lot de n pas le réarme sans repasser par le conducteur.

**Le graphe d'un pas** (`▪` = nœud exclusif, sur un worker ; le reste en parallèle selon les
accès) :

| # | Nœud | Genre | Ce qu'il fait | Fourni par |
|---|------|-------|---------------|------------|
| 1 | **frontière et horloge ▪** | exclusif | (a) les commandes envoyées par les systèmes au pas k-1, dans l'ordre de leur clé, toutes, par `World::drain_sent_commands` (`ecs.md`) ; (a′) depuis DEC-136, les actions de jeu datées de ce pas, dans l'ordre de leurs estampilles, hors budget (§3.15, `commandes.md` §3.16) ; (b) puis, par `t3dd_command::apply_surface_writes` (`commandes.md` `1a9ad54`, §4, §5) : les enveloppes restées dans la table d'attente de la piste, puis les commandes des surfaces qui écrivent, par ordre d'arrivée, sous le budget `command.boundary_budget_permille` (millièmes du pas nominal, défaut 30), celles d'un script à leur pas daté ; avant l'appel, le nœud remplit `BoundaryInput::budget` avec les deux réglages de portée `track` de `commandes.md` (§9.4) — `command.boundary_budget_permille`, budget de la frontière, et `command.busy_retry_permille`, délai conseillé d'un `busy` — lus dans la version de réglages appliquée au monde de la piste (celle qu'une étape (c) a posée ; une version appliquée en (c) au pas k vaut pour la frontière du pas k+1), changés en durées par le pas nominal de la piste ; elle range les lectures du pas dans la table de lectures (une ressource du monde) ; (c) la version de réglages déposée pour ce pas, déjà résolue (`reglages.md` §3.9 : écritures de champs, aucune résolution) ; (d) en P2, les entrées datées de ce pas : la table d'association du jeu les a déjà changées, avant la frontière, en actions de jeu estampillées, appliquées à l'étape (a′) (§3.15 : aucun second chemin) ; (d) ne pose que l'état brut des appareils, lu par l'affichage et jamais par la simulation ; (e) les éditions de scène des commandes `scene.*` de la piste d'édition de leur document, par le `&mut World` que porte `EditCtx`, et les paquets de projection venus d'une autre piste, arrivés dans la file datée comme suites internes (`commandes.md` §3.7.1) et relevés, sous le budget des commandes ; le reste attend le nœud S4 (`scene.md` `35b7bf8`, §3.15). Une édition longue est découpée par la scène en suites internes, chacune sous le budget de la frontière (`scene.md` `379ff38`). Un `CreationBatch` sous `ecs.apply.batch_budget_fraction` du pas reste offert par `ecs.md` à la frontière ; la scène, elle, l'emploie au nœud S4 ; (f) écrit `SimClock` et la base de versions du pas, ce qui **ouvre le pas** du monde (`ecs.md` §3.9). **La pause se décide avant (f)** (amendement du 2026-11-19) : après (a) à (e), si une pause est appliquée, le nœud rend `ExclusiveOutcome::EndRun` **sans exécuter (f)** : le pas k n'est pas ouvert, l'horloge reste au pas k − 1, l'exécution finit tout de suite, et l'entrée revient avec `RunOutcome::Ended { node, steps_completed }`, le monde hors d'un pas | ce design |
| 2 | lectures de la frontière | parallèle, lecture de tout le monde par sa `StorageShare` | les commandes de lecture en `frame_boundary` ; elles voient l'état **après** les écritures du nœud 1, celui que verront les systèmes ; plan = `t3dd_command::boundary_read_count` (nul le plus souvent : fini sur place) ; exécution = `play_boundary_reads` sur chaque lot de lectures, avec l'**échéance** du budget du pas : les lectures comptent dans ce budget, après la part prise par le nœud 1 ; une lecture non commencée à l'échéance reste dans la table et passe en tête au pas suivant | ce design construit le nœud et sa tâche ; `commandes.md` fournit les fonctions et les gestionnaires |
| 3 | systèmes de simulation | parallèle | phase `simulate` | `ecs.md` (nœuds, accès), compilés par `ordonnanceur.md` |
| 4 | **plan d'application ▪** | exclusif | plan des changements différés (`World::apply_deferred`, phase 1) | `ecs.md` |
| 5 | un nœud par magasin | parallèle | données des changements (phase 2) | `ecs.md` |
| 6 | **entités et journal ▪** | exclusif | phase 3 | `ecs.md` |
| 7 | réactions et propagation | parallèle | phase `react` : systèmes qui lisent le journal de structure ; propagation du placement, qui écrit `GlobalPlacement` en ne marquant que les lignes dont la valeur change (§3.9, B5) | `ecs.md` |
| 8 | **application des réactions** : 8a **plan ▪**, magasins, 8b **entités et journal ▪** | exclusif, parallèle, puis exclusif (la même suite que 4 à 6, `apply_nodes(…, AfterReact)` de `ecs.md`) | changements différés des réactions ; sans enregistrement, le nœud 8a rend `Continue` dès sa première lecture (un nœud exclusif n'a pas de plan, `ordonnanceur.md` §4), les nœuds des magasins ont un plan nul et finissent sur place, et 8b rend `Continue` de même | `ecs.md` |
| 9 | publication | parallèle | phase `publish` : une tâche par plage de blocs changés ; chacune écrit les cases de ses blocs dans la sortie rangée par bloc du nœud | ce design |
| 10 | **bilan ▪** | exclusif | lit l'horloge du pas et vérifie la place de l'index des segments, puis échange les cases contre les voies de l'emplacement, dans l'ordre des blocs, et relève l'index des segments du pas (amendement 21 point 34) ; « le pas a-t-il écrit ? » ; systèmes « à chaque pas » actifs ; plus proche `WakeAt` ; puis **réarme** le graphe pour le pas suivant du lot, ou rend l'entrée au port | ce design |

C'est la proposition de `ordonnanceur.md` §3.8, **confirmée et complétée** de trois façons : la
frontière est suivie du nœud de lecture partagé que `commandes.md` a retenu (nœud 2) ; la
phase `react` et son point d'application (nœuds 7 et 8) s'ajoutent, parce que la propagation du
placement doit voir les changements de structure du pas et précéder l'extraction (`ecs.md`
§3.12) ; le bilan échange les sorties rangées contre les voies.

**Le coût des barrières.** Un pas a **au moins six** nœuds exclusifs (1, 4, 6, 8a, 8b, 10), plus un
par système déclaré `exclusive` (`ecs.md` §3.9) ; l'ancien compte de cinq oubliait que le point
d'application de `react` en porte deux (amendement du 2026-11-19). Le budget que
`ordonnanceur.md` propose pour une barrière (≤ 5 µs au p50, ≤ 30 µs au p99) vaut quand du travail
parallèle la précède. Quand tous les nœuds parallèles entre deux nœuds exclusifs ont un plan nul —
un pas où rien ne change, ou une phase `react` vide —, les nœuds exclusifs s'enchaînent **sur le
même worker, sans s'endormir** (accepté par `ordonnanceur.md` §3.7, `13a337d`) : le worker qui
libère un nœud évalue lui-même le plan du suivant ; un nœud à plan nul finit sur place ; le
premier nœud prêt qui a du travail part dans l'emplacement de suite de ce worker ; le réarmement
relance la racine sur le même worker. Un lot de n pas vides coûte **un seul réveil**, et le pas
vide la somme des sections exclusives et des plans, pas six barrières (à 5 µs la barrière, six
barrières feraient 30 µs, au-delà du seuil). Le seuil est un budget absolu tiré de C-5 (§3.10 : 3 ms
par seconde à 120 pas par seconde), il ne dépend pas du nombre de nœuds exclusifs ; il reste mesuré :
**≤ 25 µs de processeur par pas où rien ne change**, tous threads (§3.10) `[à mesurer :
bench/ordonnanceur, « pas vide », avec et sans task.chain_exclusive ; bench/scene-immobile-cpu]`.

**Qui assemble le graphe** (tranché, point 1 du tour d'accord) :

- ce design fournit le **gabarit** du pas : les phases nommées (`boundary`, `simulate`, `react`,
  `publish`), ses nœuds 1, 2, 9 et 10, et les points d'application (après `simulate`, après
  `react`) — c'est la réponse à `ecs.md`, attente 1 ;
- `ecs.md` fournit les nœuds de systèmes de chaque phase avec leurs accès, et la fabrique des
  nœuds d'application (4 à 6, 8) ;
- `ordonnanceur.md` compile le gabarit et les nœuds en un graphe (arêtes tirées des accès dans une
  phase, phases enchaînées par les nœuds exclusifs) et l'exécute. Il offre, essai à l'appui,
  l'entrée en `&mut` à un nœud exclusif et le **réarmement** du même graphe par le nœud de bilan ;
  il offre aussi la **fin anticipée** (accepté, §3.7 et §11 de `ordonnanceur.md`) : tout nœud
  exclusif peut rendre `ExclusiveOutcome::EndRun` ; le nœud de frontière s'en sert pour une pause
  appliquée au pas k (k − 1 pas joués, horloge avancée de k − 1, aucun nœud suivant joué, entrée
  rendue avec `RunOutcome::Ended { node, steps_completed }`), au prix d'un dépôt dans le port.
  La pause se décide **avant** l'étape (f) du nœud 1 : le pas k n'est jamais ouvert, il n'y a rien à
  refermer.

**Qui referme un pas interrompu** (amendement du 2026-11-19). Le monde sait qu'il est « dans un
pas » entre l'étape (f) du nœud 1 et le bilan (`ecs.md` §3.9) ; tant qu'il l'est, il refuse
`World::storage_binding()` (`ShareInStep`), donc S6 et S2 ne pourraient plus lier. Règle : **le monde
revient toujours au conducteur hors d'un pas.** Trois issues :
- `Done` : le bilan (nœud 10) a fermé le pas par `written_in` ;
- `Ended` (pause) : le pas n'a pas été ouvert (ci-dessus) ;
- `Failed { node, code }` (faute nommée d'un nœud, panique d'un nœud du gabarit, `ordonnanceur.md`
  §3.24) : `FrameCompletionPort::finish`, appelé **sur le worker qui finit l'exécution, jamais chez
  le conducteur**, appelle, avant de déposer l'entrée, le **crochet de fin d'exécution** du genre de
  lot (`RunEndHook`, un emplacement par genre, vide par défaut, qui ne coûte rien vide). Le crochet
  du lot de pas appelle `World::abandon_step()` (`ecs.md` §4) si le monde est dans un pas. Le port
  et l'emplacement du crochet sont à `frame-L2` (qui ne dépend pas d'`ecs-L4`) ; le crochet du lot
  de pas est écrit et inscrit par `frame-L3`, avec le gabarit du pas. Le pas abandonné n'a pas de bilan : ses enregistrements différés et ses
  commandes envoyées sont jetés (les voies gardent leur capacité), l'horloge reste celle qu'il a
  écrite et sera réécrite par le nœud 1 suivant, et la piste passe en pause (`frame.stage_failed`,
  §13, point 5). Coût : hors régime (une faute), proportionnel aux voies remplies, sur un worker.
  Un système dont le lot panique (DEC-204) ne fait pas finir l'exécution : il est suspendu, le pas
  continue et son bilan le ferme.
  Tests : `run_end_hook_called_on_worker_before_deposit` et `conductor_end_hook_costs_nothing`
  (`frame-L2`, avec un crochet d'essai) ; `paused_run_never_opens_step` et
  `failed_step_closed_before_world_returns` (`frame-L3`, qui écrit le nœud 1 et le crochet du lot de
  pas ; `World::abandon_step` vient d'`ecs-L4`, que `frame-L3` reçoit par `ecs-L6`).

**Compiler, lier, installer.** Tout graphe est compilé hors de la frame par un travail de fond, sans le monde ; lié dans le lot de service, hors d'un pas ; installé ensuite. Le graphe de pas est lié et installé par S6 ; le graphe de service est lié par S6 et installé par le conducteur au cycle où le lot de service rentre, avant le lot suivant de la piste. Un graphe qui n'est pas lié n'est jamais installé. La compilation
(`Scheduler::compile_graph(GraphSpec) -> CompiledGraph`) a lieu quand un module s'allume ou
s'éteint ou qu'un système s'ajoute ; la liaison (`CompiledGraph::bind(self, binding: &mut dyn Any)
-> Result<BoundGraph, BindRefused>`) reçoit la `StorageBinding` que S6 (ou S2) obtient par
`World::storage_binding()`, hors d'un pas seulement, et rend ensuite ; l'installation prend un
`BoundGraph` (§3.8).

**Plans des racines (B2) : aucun chez le conducteur.** La racine du graphe est le nœud 1, un nœud
exclusif qui a toujours du travail (il écrit `SimClock`) : il n'y a pas de plan à évaluer, et ceux
des systèmes viennent après une barrière, sur les workers. `ordonnanceur.md` propose d'évaluer les
plans des racines chez le soumetteur pour qu'un pas vide ne réveille aucun worker ; ce design le
**refuse pour les lots de pas**, avec cette raison : un pas vide ne coûte un réveil que si la piste
est éveillée, et une piste dont les pas ne changent rien **s'endort** (§3.10) — elle ne lance
alors aucun lot du tout. Le conducteur garde ainsi sa borne proposée (≤ 2 µs par cycle, `[à
mesurer : bench/frame-pipeline]`), indépendante du nombre de systèmes. Pour le lot d'image, la racine est aussi un nœud exclusif (§3.9).

**L'indice d'une commande appliquée est le numéro du pas** qu'elle précède, pas l'indice d'une
image : l'ordre total est `(piste, pas, rang)` (§3.11) ; `commandes.md` l'a repris
(`applied_at_tick` et `track` dans l'enveloppe).

**Qui construit les deux nœuds de la frontière.** `t3dd_frame` : `t3dd_command` ne nomme ni les
types de tâche de l'ordonnanceur ni la part du stockage (`commandes.md` `1a9ad54`, §4 : pas de
boucle entre crates). Le nœud 1 est une tâche exclusive de ce design qui appelle, dans l'ordre,
`World::drain_sent_commands` puis `apply_surface_writes` ; le nœud 2 est une tâche parallèle de ce
design qui tient sa `StorageShare` et appelle `boundary_read_count` puis `play_boundary_reads`.
**Chaque piste a sa table d'attente des enveloppes** (sortie pleine, `commandes.md` §5), de
capacité `command.inbound_capacity`, tenue par `t3dd_command`, rendue au retrait de la piste. Ce
que le design applique : elle est réservée à la **première frontière** de la piste, hors régime et
comptée par C-2, faute d'une fonction de `t3dd_command` qui permette de la réserver au nœud S2
(point ouvert, §13). L'événement d'une commande appliquée
est `command.applied {invocation, name, status, track, tick}`.

**Le budget ne vaut que pour les commandes des surfaces.** Une commande envoyée par un système au
pas k-1 est toujours appliquée au nœud 1 du pas k : la différer selon le temps réel ferait
dépendre la simulation de l'heure. Les commandes des surfaces peuvent attendre la frontière
suivante : leur pas réel est relevé et le rejeu le respecte.

**Où vivent les arguments d'une commande qu'un système envoie** (le point ouvert entre `core.md` et
`commandes.md`, tranché par le point 5 du tour d'accord). **Dans le paramètre `DeferredWriter` du
système (`ecs.md` §3.8, `5734fe3`)**, exactement comme ses changements de structure :
`DeferredWriter::send::<C>(args)` range `args` dans une file typée par commande
(`FrameBuffer<C::Args>`) de la **voie de son participant**, et note sa place dans la **case de son
bloc** (`BlockOutput`). Voies et cases sont rangées **dans le monde** (et non dans l'état du
système : la barrière de frontière doit les atteindre, et un nœud n'atteint pas l'état d'un
autre) ; une voie est un rangement, jamais une source d'ordre. **Même clé d'ordre** que les changements différés : `(rang du système dans le
graphe, rang du bloc dans le plan du système, ligne dans le bloc, rang de l'enregistrement pour
cette ligne)` — rang de bloc, jamais rang de lot ni worker. Le point d'application qui suit le
système **ne touche pas** aux files de commandes. Au nœud 1 du pas suivant,
`World::drain_sent_commands(sink)` les lit **système par système, puis bloc par bloc**, sans tri
ni fusion, et appelle pour chacune la fonction de vidage monomorphisée de sa commande, sur
`&mut World`. Le résultat ne dépend ni du worker, ni du regroupement des blocs en lots,
ni de la taille des blocs (`ecs.md` §3.8, invariance). Les files gardent leur capacité (`recycle`
au vidage).

| Forme | Durée de vie | Ordre | Verdict |
|-------|--------------|-------|---------|
| arène de tâche (`commandes.md`, première forme) | la tâche : une donnée d'arène ne survit pas à la tâche en Rust sûr (essai de `core.md`) | — | impossible sans `unsafe` |
| `WorkerLocal` réduit par participant | jusqu'à la frontière | l'ordre des cellules dépend du worker qui a exécuté la tâche : avec le vol de travail, il change d'une partie à l'autre | **rejeté** : rejeu faux |
| **`DeferredWriter` de `ecs.md`** : voies par participant et cases par bloc, dans le monde | jusqu'à la frontière | clé par rang de bloc, la même à chaque partie et sur toute machine | **retenu** : zéro allocation en régime, aucun tri, un seul mécanisme pour les changements et les commandes |

Le tampon est typé par la commande envoyée : ni effacement de type, ni sérialisation ; une fonction
de vidage monomorphisée par commande est inscrite à la déclaration. Un système ne peut pas envoyer
une commande `setting.*` qui écrit : `DeferredWriter::send` la refuse **à la compilation**, par la
constante « envoyable par un système » de la déclaration de la commande (`ecs.md` §3.8 ; point 5
du tour d'accord ; question 6 de `reglages.md` au mainteneur).

