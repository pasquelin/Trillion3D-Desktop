# commandes — 5. Modèle d'exécution
Index : [commandes.md](001-commandes-sommaire-et-validation.md)

## 5. Modèle d'exécution

| Travail | Où | Quand |
|---------|----|-------|
| commandes `immediate` (catalogue, description, recherche, `command.status`, état des modules, lecture d'événements, `frame.status`, `job.status`) | le thread de l'appelant : un thread du point d'entrée, ou celui de l'interface | tout de suite ; elles ne lisent que des données figées ou publiées sans verrou ; une attente longue devient une demande en attente (ci-dessous) |
| commandes `frame_boundary`, `scope = track` | la **frontière de commandes** de la piste visée : étape 1 de chaque pas, **dans** le lot de simulation de la piste (`frame.md` §3.7) ; en pause, un lot à zéro pas | deux nœuds du graphe du pas, décrits ci-dessous |
| commandes `frame_boundary`, `scope = global` | acceptées à la frontière de la piste principale, exécutées dans le **lot de service** qui suit (`frame.md` §3.8) : au nœud S2 (commandes globales), ou S1 pour les écritures de réglages ; sur les workers, jamais sur le conducteur | entre deux lots de simulation, quand les mondes sont rentrés et prêtés au lot de service |
| commandes `background` | tâches de l'ordonnanceur (`BackgroundRunner`, implémenté par `JobRunner` d'`ordonnanceur.md` §3.13, bande `Deferred`) | dès que l'ordonnanceur les prend ; jamais dans la frame |
| point d'entrée `link` | **threads dédiés** `t3dd-link-*`, créés par `spawn_dedicated` d'`ordonnanceur.md` (`DedicatedSpec { name, class: None, stack_bytes: None }` : la classe et la pile du rôle `link`, `task.dedicated_class.link` (défaut `economy`) et `task.stack_bytes.dedicated.link` (défaut 256 Kio)), bornés par `task.max_dedicated_threads` : selon la forme de §3.1.1, un thread (B, C) ou un thread d'accueil, un lecteur par connexion et un écrivain (A, au plus 2 + `link.max_connections`) | seulement si le module `link` est allumé ; au repos, ils dorment dans une attente du système, zéro CPU |
| outil `t3dd` | un autre processus | — |

**La frontière d'une piste : deux nœuds du graphe du pas.** Le lot de simulation reçoit le
monde de la piste en entrée possédée (`run_graph_owned`, `ordonnanceur.md` §3.7). Le graphe
d'un pas est celui de `frame.md` §3.7 : frontière et horloge ▪ → **lectures de la
frontière** → systèmes → plan d'application ▪ → … ▪ (▪ : nœud exclusif). La frontière y
tient deux places. Les deux nœuds sont **construits par `t3dd_frame`** ; leur travail est
fait par les fonctions de `t3dd_command` (§4), qui ne connaissent le monde que par
`WorldAccess` et `WorldRead` :

1. **le nœud exclusif « frontière et horloge »** : un `NodeKind::Exclusive`, dont la tâche
   implémente `ExclusiveTask` (`ordonnanceur.md` §3.8 et §4) et reçoit l'entrée de
   l'exécution en `&mut` (`run(&self, ctx, input: &mut dyn RunInput)` : le monde, la file
   de commandes datées, l'emplacement de frame) par un emprunt contrôlé qui n'attend
   jamais. C'est une **barrière** : rien d'autre ne tourne pendant qu'il tourne. Il
   applique les commandes envoyées par les systèmes au pas précédent, toujours toutes, par
   `World::drain_sent_commands` (`ecs.md` §3.8 : système par système, puis bloc par bloc,
   sans tri) ; il reprend les enveloppes restées dans sa table d'attente (sortie pleine,
   ci-dessous) ; puis il applique celles des surfaces, dans leur ordre d'arrivée, **sous le
   budget**
   `command.boundary_budget_permille` (ce budget ne vaut que pour elles, `frame.md` §3.7 ;
   celles d'un script ne sont prises qu'à leur pas daté). Enfin il **range les lectures**
   du pas dans la table de lectures, une ressource du monde de la piste (`BoundaryReads`,
   voir 2) ;
2. **le nœud parallèle « lectures de la frontière »** : un `NodeKind::Parallel` dont la
   tâche implémente `FrameTask`. Comme tout nœud parallèle, il ne touche pas l'entrée : il
   tient, depuis la liaison de son graphe, une part du stockage du monde (`StorageShare`,
   `ecs.md` §3.9 : type opaque, sans `Clone`, prise par `StorageBinding::share()` dans son
   `FrameTask::bind`, quand le graphe est lié dans le lot de service, donc hors d'un pas ;
   `ordonnanceur.md` §3.7), et présente aux
   lectures une vue qui
   implémente `WorldRead` (la table de lectures en fait partie). Son **plan** est le nombre
   de lectures rangées (`boundary_read_count`) : zéro, le nœud est fini sur place sans
   tâche ni réveil ; sinon les lectures sont découpées en lots et jouées **en parallèle**
   (`play_boundary_reads`), chacune empruntant en lecture les blocs qu'elle lit (emprunts
   contrôlés sans attente, `ordonnanceur.md` §3.8). Les systèmes suivent.

**Les lectures comptent dans le budget.** Le budget du pas est partagé : les écritures du
nœud 1 en prennent leur part, les lectures du nœud 2 ont ce qui reste, sous forme d'une
échéance. Une lecture qui n'a pas commencé à l'échéance reste dans la table et passe au
pas suivant, en tête ; elle verra alors l'état de ce pas-là, ce que dit son
`applied_at_tick`. Retarder une lecture ne change rien à la simulation (elle n'écrit rien) :
le déterminisme n'en dépend pas. Test `reads_over_budget_wait_next_step`.

**Pourquoi deux nœuds, et pas les lectures en série dans le nœud exclusif.** Les deux
formes ont été pesées :

| Forme | Coût quand il n'y a aucune lecture | Coût avec R lectures de durée t sur P participants | Ce que voit une lecture |
|-------|-------------------------------------|----------------------------------------------------|-------------------------|
| lectures en série dans le nœud exclusif | rien | R × t, sur un seul worker, avant les systèmes | l'état après les écritures de la frontière |
| **nœud parallèle de lecture après le nœud exclusif** (retenue) | un plan nul évalué sur place, sans tâche ni réveil ; sa durée `[à mesurer : bench/commandes-latence, « frontière »]` | environ R × t ÷ P, plus le coût d'un lot | la même chose |

Le nœud de lecture coûte un plan nul quand personne ne lit, et gagne dès qu'un agent pose
plusieurs lectures lourdes dans le même pas (une requête sur le monde, une liste
d'entités). Sur une machine à un cœur (DEC-105), P = 1 et les deux formes coûtent la même
chose. **Toutes les lectures d'une frontière voient l'état après ses écritures** : c'est
l'état que les systèmes du pas verront ; un client qui écrit puis lit dans le même pas lit
ce qu'il a écrit. L'enveloppe le dit par `applied_at_tick`. Accordé avec `ordonnanceur.md`
§3.8 et `frame.md` §3.7 (graphe d'un pas fixé au tour d'accord final). Le coût de la
barrière elle-même est celui d'`ordonnanceur.md` : ≤ 5 µs au p50 et ≤ 30 µs au p99 sur la
machine de mesure `[à mesurer : bench/ordonnanceur, « barrière »]`.

**Les threads du point d'entrée** lisent les messages de la socket, désérialisent et
valident les arguments (allocations permises : ce n'est pas la frame), posent l'appel prêt
dans la **file d'entrée**, reçoivent les résultats par la **file de sortie**, et les
sérialisent. Ils ne font ni lecture de l'entrée standard, ni fichiers, ni résolution de
noms. Forme C seulement : le runtime `tokio` est `current_thread` et ne crée jamais de
thread de blocage.

**Les attentes longues ne bloquent aucun thread**, dans aucune forme. `job.wait` et
`event.read` avec `wait_ms` n'attendent pas sur le thread qui les reçoit : la demande entre
dans la **table des demandes en attente** du point d'entrée (`link.max_waiting_calls` ;
pleine : `busy`), avec son échéance. L'écrivain (forme A), la boucle `Poll` (B) ou
l'exécuteur (C) y répond quand l'événement ou la fin du travail arrive — le rangeur des
événements et la fin d'un travail le signalent par le même réveil —, ou à l'échéance
(`park_timeout`, délai de `Poll`, minuterie de `tokio`). Un lecteur reste libre de lire
l'appel suivant, et la connexion de l'outil `t3dd`, qui porte plusieurs agents, n'est jamais
retenue par l'attente de l'un d'eux. Test `long_wait_blocks_no_thread`.

**Frame ↔ point d'entrée, sans verrou ni attente** :

1. entrée : une file bornée sans verrou **par piste**, à plusieurs producteurs (point
   d'entrée, interface, script) et un consommateur (la frontière de la piste) ; les
   systèmes n'y passent pas, ils envoient par le paramètre `DeferredWriter` d'`ecs.md`
   (§6) ; pleine, l'appel rend `busy` avec un délai conseillé (`command.busy_retry_permille`
   du pas de la piste) — jamais d'attente du producteur ;
2. frontière : une lecture atomique de « file vide ? » ; vide, elle ne fait rien d'autre ;
3. sortie : la frontière pose les enveloppes dans une file bornée sans verrou, puis, **une
   fois par frontière au plus et seulement si elle a posé quelque chose**, appelle
   `OutboundWaker::wake` : `Thread::unpark` de l'écrivain (forme A), `mio::Waker::wake`
   (forme B), ou un octet non bloquant dans une socket de réveil (forme C, `WouldBlock`
   ignoré). Jamais `Notify` ni un canal de `tokio` côté frame : ils prennent un verrou
   interne ou peuvent allouer — **mesuré** par `prep-commandes-reveil` (lu dans leur source :
   `Notify` et `mpsc` prennent le verrou de la file d'injection ; `mpsc` alloue en contention) ;
   règle : un moyen de réveil tient s'il coûte au plus 5 µs au p99 côté frame, sans allocation ni
   verrou, et réveille en moins de 100 µs au p99. **Mesuré** (commit `51bdf39`, machine de mesure
   pas au repos) : aucun moyen sûr ne tient le coût de l'appel, de 6,7 à 29 µs au p99 selon le
   moyen et la cadence (§3.1.1) ; `mio::Waker::wake` de la forme retenue coûte 2,4 µs au p50 et
   11,8 µs au p99 à 120 réveils par seconde, sans verrou ni allocation, une fois par frontière au
   plus. **À trancher par la mesure** (point M1, §13) : en attendant, l'appel reste sur le thread de
   la frontière ; le budget reste **5 µs au p99**, budget absolu, aujourd'hui **manqué** (11,8 µs,
   soit 0,14 % d'un pas de 8,3 ms, et rien quand aucune réponse n'attend) ; s'il l'est encore au
   calme, il revient au mainteneur avec la mesure ;
   **file de sortie pleine** (point d'entrée lent ou endormi) : la frontière n'attend pas et
   ne perd rien. L'enveloppe qui ne trouve pas de place reste dans la **table d'attente de
   la piste**, de capacité `command.inbound_capacity`, réservée à la création de la piste ;
   à la frontière suivante, la frontière y reprend d'abord ses enveloppes, dans l'ordre.
   Tant que cette table n'est pas vide, elle ne prend des surfaces que autant d'appels
   qu'il y reste de places : **tout appel accepté a une place pour son enveloppe**. Les
   autres attendent dans la file d'entrée, qui finit par rendre `busy` : la pression
   remonte jusqu'au client, rien n'est perdu, la frame n'attend jamais. Les commandes des
   systèmes n'ont pas d'appelant qui attende, donc pas d'enveloppe : elles ne sont jamais
   retenues. Les commandes `immediate` sont servies par un thread du point d'entrée, qui
   peut, lui, attendre une place (ce n'est pas la frame). Les fins de travaux de fond qui ne
   touchent pas le monde ne passent pas par cette file (§3.15). La taille de la file de
   sortie ne règle donc que la fréquence de cette retenue, jamais la correction. Test
   `outbound_full_keeps_envelopes` ;
4. réveil de la boucle en pause : quand la boucle dort (pause, scène immobile), le point
   d'entrée appelle la poignée de réveil de `frame.md` après avoir posé un appel.

**Budget par frontière** (`command.boundary_budget_permille`, en millièmes de la durée
d'un pas de la piste) : la frontière applique les commandes **venues des surfaces** tant que
le budget n'est pas dépassé ; les suivantes attendent la frontière suivante. Les commandes
des systèmes ne sont jamais différées : les différer selon le temps réel rendrait la
simulation dépendante de l'heure (`frame.md` §3.7).
Une commande n'est jamais coupée, l'ordre n'est jamais changé, et le pas d'application
réel est écrit au relevé (le rejeu le respecte). Un hôte sans fenêtre de CI peut
mettre le budget à « sans limite ». Une commande qui dépasse seule le budget est signalée
au journal (avertissement « commande lente à la frontière », avec sa durée) et comptée
(`command.status`) : c'est un défaut de cette commande, qui doit passer en `background`.

**Place dans le pipelining** : la frontière précède les systèmes de chaque pas ; elle ne
touche ni la préparation du rendu ni le GPU (D3). Plusieurs pistes ont chacune leur
frontière, en même temps, sans donnée partagée (§3.15).

**Sur une petite machine (DEC-105).** Le nombre de threads du point d'entrée ne dépend pas
du nombre de cœurs : il dépend des connexions (forme A) ou vaut un (B, C). Sur une machine à
un ou deux cœurs, ces threads partagent le cœur du jeu **seulement quand un appel arrive** :
au repos, ils dorment. Le travail par appel (lire le JSON, l'écrire) est le même dans les
trois formes ; la forme A ajoute un passage d'un thread à l'autre par réponse (lecteur,
frontière, écrivain), donc un changement de contexte de plus sur un seul cœur. Leur classe
`Economy` laisse le système passer le thread du jeu avant eux. Le choix de la forme est un
choix de construction, pas de démarrage : il ne dépend pas de la machine, et il est fait
pour tenir aussi quand les cœurs sont pris (banc 2, variante « cœurs saturés » : règle, une
forme dont le p99 dépasse la durée d'un pas à la cadence par défaut d'un nouveau jeu,
`1 / frame.sim.rate_hz`, quand tous les cœurs sont occupés est écartée ; au défaut de 120
pas par seconde, DEC-116, cela fait 8,3 ms).

**Sur une très grosse machine (DEC-105).** Rien ne grandit avec les cœurs dans le point
d'entrée : ses threads dépendent des connexions (A) ou valent un (B, C), et c'est voulu,
une socket locale de quelques connexions n'a rien à paralléliser. Ce qui profite des
cœurs est le nœud de lecture : P participants jouent les lectures en parallèle, sous le
même budget, une fraction du pas. Les capacités (files, anneaux, tables) ne dépendent pas
de la machine (§9.4) : elles bornent un usage, pas une ressource du matériel.

**Précisions du modèle d'exécution.**
- **`busy`** : à la frontière, `busy` reçoit le `BoundaryBudget` de la piste. À la porte, il lit la dernière valeur de `command.busy_retry_permille` appliquée au monde de la piste, publiée par piste dans un mot atomique à la frontière (aucun verrou, aucune recherche par nom). La cadence vient de la piste, plus de `host.steps_per_second` figé au gel. Avant sa première frontière, une piste conseille le délai du défaut à la cadence d'une piste neuve, publié à son ouverture. Le quota par pas d'une action de jeu à cadence déclarée (`play_rate`) se compte aussi à la cadence de la piste (`BoundaryInput::budget.step_ns`).
- **File d'entrée d'une piste** : faite une fois, à la première ouverture de sa place, et jamais remplacée (les appelants la remplissent sans verrou). La place garde le nombre de places avec lequel sa file a été faite ; c'est cette valeur que reçoit la piste ouverte et que rend `TrackCommands::inbound_places`, pour que les tables dimensionnées par elle (les lectures de la frontière) correspondent toujours à la file.
- **Pas de S2** : `GlobalInput::tick` est le dernier pas que la piste principale a joué avant ce lot de service. Un appel global accepté à la frontière du pas k est relevé au pas k, après les appels de cette frontière (passe 0) et avant ceux de la frontière k+1.

**Réveil du service.** Le registre regroupe lui-même les réveils.
- Chaque piste a, dans sa place, une marque atomique « réveil demandé ». Un dépôt met l'appel en file, passe une barrière complète, puis lit la marque : déjà posée, il ne fait rien de plus ; sinon il la pose par un échange, et seul celui qui la pose appelle `ServiceWaker::wake`. La lecture des files baisse la marque, passe une barrière (seulement si la marque était levée), puis lit la file. Un réveil part donc une fois au plus entre deux lectures des files. La file globale passe par la marque de la piste principale ; une place rendue dans la file de sortie se dit par un drapeau commun à toutes les pistes ; une piste jamais ouverte réveille tel quel ; une piste rouverte remet sa marque à zéro. Sans réveil posé : une lecture, aucune barrière.
- **Contrat de `ServiceWaker::wake`** : appelé depuis n'importe quel fil, sans verrou, sans allocation, sans attente. Un réveil qui arrive pendant que le service tourne n'est jamais perdu. L'appel est visible dans la file avant que le réveil parte.
- **Ce qui est laissé est redemandé.** Une frontière qui s'arrête en laissant des appels dans sa file (tranches du pas d'avant, appels reportés par le budget, lectures en vol) redemande le service en sortant : elle lève sa marque et réveille une fois. Le nœud 2 et le passage global redemandent de même pour ce qu'ils laissent, par la marque de leur piste (un seul réveil pour toutes les tâches du nœud 2). Quand la cause est une table pleine que seul un événement libère, c'est cet événement qui redemande le service : jamais de lots à vide.
- **Fins de travaux endormies faute de place** : la fin d'un travail de piste entre dans la file de sa piste et réveille comme tout dépôt. Si la file est pleine, le travail dort dans une liste par piste, dans la place de la piste, que seule la frontière de cette piste vide ; au plus une entrée par travail (une marque dans la place du travail). La frontière réveille ces travaux à sa fin, sans barrière : le travail inscrit son sommeil, passe une barrière, puis regarde la place de la file ; la frontière retire des appels, puis regarde les travaux endormis. `BoundedQueue` promet que ses dépôts, retraits et regards (`is_empty`, `is_full`, `len`) sont dans un seul ordre total entre fils, d'après les ordres mémoire de la file `crossbeam` lus dans son code à la version du `Cargo.lock` ; un changement de version les relit. Une frontière où rien ne dort ne paie qu'un regard. Un travail endormi jusqu'à un pas (un script qui attend sa ligne suivante) est réveillé au début de la frontière et ne coûte rien à sa fin. Limite acceptée : la fin d'une frontière réveille toutes les fins endormies de sa piste même s'il reste moins de places ; c'est le chemin de surcharge, borné par le nombre de travaux endormis.
- **Fins de travaux globaux** : la fin d'un travail global qui trouve la file globale pleine rejoint la liste des fins que le service sert en premier (une place par travail, jamais pleine). Les fins venues des workers ont leur liste, servie derrière celles du passage global et jamais tournée. L'ordre entre une fin de travail et un appel n'est pas promis ; aucune fin n'attend plus d'un passage.
- **Lot sans pas** (une piste en pause, des réglages seuls) : il ne joue aucune action de jeu datée (étape 3 passée), n'avance pas le pas donné aux actions sans date, et porte le numéro du pas que le prochain lot ouvrira. Le rang d'une commande ne repart de zéro que quand le pas change : deux frontières d'un même pas continuent les rangs. Les commandes des surfaces restent jouées.
- **Échéances** : `BoundaryReport.reads_deadline: Nanos` donne l'instant où le budget de la frontière finit (« sans limite » quand le budget n'en pose pas), sans lecture d'horloge de plus. La boucle l'écrit quand le nœud 1 a rangé des lectures, ou quand des lectures laissées par une échéance d'avant attendent encore. `BoundaryReads` se construit avec sa piste et ses places (depuis `TrackCommands`). `apply_global_writes` reçoit son budget en durée et calcule son échéance du début qu'il lit déjà ; une passe dont la file globale est vide ne lit pas l'horloge. `Registry::calls_waiting(&self, track) -> bool` est une lecture atomique sans verrou : le conducteur l'emploie pour donner un lot sans pas à une piste en pause qui a des appels, et pour réveiller une piste endormie ; jamais lue pour une piste qui joue.
- **Table de piste remplacée** : quand la boucle remplace ou lâche la table des commandes d'une piste, chaque appel qu'elle tient encore (reportés, à rejouer, gardés d'un changement de joueurs daté) reçoit un refus `command.cancelled` dont le message dit que la piste a été remplacée, avant que la table soit lâchée.
- **Attentes longues** (§5) : dans un hôte qui sert MCP lui-même, l'appel gardé dort sur un fil du groupe d'appels, borné par `mcp.concurrent_calls` ; au-delà des places, l'attente devient nulle.

*Promis, pas encore dans le code* : le registre reçoit l'horloge du moteur à sa construction (une copie lit la même origine) ; le lot de service lui passe alors la fin de son budget comme échéance, sans lecture de plus.

