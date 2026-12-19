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
Le budget compte la trace et la réponse : la boucle des appels venus des surfaces (étape 4 d'`apply_surface_writes`) juge l'appel suivant à une lecture de l'horloge faite **après** `record_call` et `put_out` de l'appel précédent (deux lectures par appel sous budget, aucune sans budget). Le jugement d'une commande lente mesure la seule application (`apply_one`) : c'est le coût de la commande, pas celui de la frontière. Le budget ne coupe qu'après un appel compté (`applied > 0`) ; les tranches d'une fin de travail qui continue (`again`) ne comptent pas dans `applied` : celles placées avant le premier appel compté passent même budget épuisé, une fois chacune par frontière, bornées par la capacité de la piste (écart suivi dans `docs/specs/A-FAIRE-DANS-L-ORDRE.md`).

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
- Chaque piste a, dans sa place, une marque atomique « réveil demandé ». Un dépôt met l'appel en file, passe une barrière complète, puis lit la marque : déjà posée, il ne fait rien de plus ; sinon il la pose par un échange, et seul celui qui la pose appelle `ServiceWaker::wake`. La lecture des files baisse la marque, passe une barrière (seulement si la marque était levée), puis lit la file. Un réveil part donc une fois au plus entre deux lectures des files. Le travail de S2 (la file globale, les fins de travaux globaux, une place rendue dans la file de sortie) a **sa marque à lui**, `global_wake_asked`, et jamais celle de la piste principale (voir ci-dessous) ; une piste jamais ouverte réveille tel quel (branche gardée : `Registry::wake_service_on` avec une piste jamais ouverte réveille à chaque appel ; son retrait revient au mainteneur, 020) ; une piste rouverte remet sa marque à zéro. Sans réveil posé : une lecture, aucune barrière.
- **La marque du travail global.** Sans elle, la fin d'un travail global levait la marque de la piste principale : le conducteur réveillait la piste endormie et jouait un lot de pas pour rien, dont la frontière baissait la marque sans que S2 ait lu la file globale (la réponse de `setting.project.set` ne venait jamais). `Registry::wake_service` (place rendue, passe coupée par le budget) et la branche globale de `post_job_end` lèvent `global_wake_asked` par le même échange et la même barrière que `wake_service_for` ; seul celui qui la lève appelle `ServiceWaker::wake`. `wake_service` rend `bool` : vrai seulement pour celui qui a levé la marque et réveillé. S2 baisse la marque (écriture, puis barrière `SeqCst`) **en tête de `apply_global_writes`**, par `Registry::global_pass_begins`, qui remet ensuite `room_made` à faux : la baisse vient avant toute lecture de `room_made`, `retry_carried`, des fins des ouvriers, de `poses`, de `held_starts` et de la file globale. Baissée plus tard, une place rendue entre la lecture de `room_made` et la baisse serait avalée. La marque de chaque piste ne dit plus que ses appels et ce que sa frontière et son nœud 2 ont laissé ; `calls_waiting` garde son sens. Une commande globale déposée par une surface entre toujours dans la file de la piste principale et lève sa marque.
  - **Le conducteur lit `Registry::global_wake_taken()`** (lecture `Acquire`). Baissée : `false`, aucune autre lecture. Levée : `global_work()` vrai donne la raison `ServiceDemand::COMMANDS`, et S2 baissera la marque. Levée sans travail (une fin déposée et lue par la passe de S2 avant que son dépôt lève la marque) : le conducteur tient la place d'une passe, baisse la marque (écriture, puis barrière `SeqCst`), relit `global_work()` et rend ce qu'il lit ; sans cela, chaque dépôt suivant repartirait sans réveiller. Le conducteur ne lit la marque que la piste principale à la maison, jamais pendant une passe de S2 : les deux baisses ne se croisent pas. Coût : une écriture et une barrière de plus, seulement quand la marque est levée sans travail ; un échange atomique par dépôt global ; rien sur le chemin d'une frame.
  - **Une passe de S2 qui laisse une fin en tranches demande la passe suivante** : `service_pass_ended(goes_on)`, `goes_on` vrai pour ce que le budget a coupé, ou pour une fin dont la tranche suivante est due quand la table d'attente a de la place (`waiting.len() < global_queue.capacity()`). Une table pleine attend une prise de la file sortante, qui réveille le service (`wait_for_room`, `outbound_room_made`) et ne lance aucun lot pour rien. `outbound_room_made` lève la marque globale même quand la prise sert aussi une piste : le conducteur n'est réveillé qu'une fois (le réveil des pistes n'est appelé que si `wake_service` n'a pas réveillé).
  - **`BoundaryReport` compte deux choses de plus**, que S2 ajoute au `progress` de son lot : `slices: u32` (tranches de fins appliquées, la dernière comprise) et `passed_on: u32` (enveloppes en attente transmises à la file sortante, départs retenus dont le `pending` est sorti). `flush_waiting` rend le nombre transmis ; le réveil de la sortie suit `passed_on > 0`. Une addition par élément, rien d'alloué. Les comptes que lisent S2 et la boucle sont `applied`, `reads`, `global`, `slices`, `passed_on`, `reads_deadline` et `deferred_by_budget` ; `BoundaryReport` n'a plus ni `slow` ni `woke` (la commande lente reste comptée par `slow_commands`, avec son avertissement `SLOW_AT_BOUNDARY`, et le point d'entrée est réveillé par `registry.wake()`).
  - **La barrière de `outbound_room_made` reste** : `fence(SeqCst)` en tête de la fonction ; les deux marques de place voulue (`tracks_want_room`, `room_wanted`) se lisent en `Relaxed`. La preuve est barrière contre barrière : la fin d'une passe de S2 et la fin d'une frontière de piste écrivent ce qu'elles veulent puis lisent la place, et l'un des deux voit l'autre. Écarté : la prise sans barrière, dont la preuve ne tient que par un ordre interne de `ArrayQueue::pop` (`crossbeam-queue` 0.3.14) que la bibliothèque ne documente pas ; un réveil perdu serait une attente sans terme, et le gain (une barrière par réponse remise) n'est pas mesuré.
- **Contrat de `ServiceWaker::wake`** : appelé depuis n'importe quel fil, sans verrou, sans allocation, sans attente. Un réveil qui arrive pendant que le service tourne n'est jamais perdu. L'appel est visible dans la file avant que le réveil parte.
- **Ce qui est laissé est redemandé.** Une frontière qui s'arrête en laissant des appels dans sa file (tranches du pas d'avant, appels reportés par le budget, lectures en vol) redemande le service en sortant : elle lève sa marque et réveille une fois. Le nœud 2 et le passage global redemandent de même pour ce qu'ils laissent, par la marque de leur piste (un seul réveil pour toutes les tâches du nœud 2). Quand la cause est une table pleine que seul un événement libère, c'est cet événement qui redemande le service : jamais de lots à vide.
- **Fins de travaux endormies faute de place** : la fin d'un travail de piste entre dans la file de sa piste et réveille comme tout dépôt. Si la file est pleine, le travail dort dans une liste par piste, dans la place de la piste, que seule la frontière de cette piste vide ; au plus une entrée par travail (une marque dans la place du travail). La frontière réveille ces travaux à sa fin, sans barrière : le travail inscrit son sommeil, passe une barrière, puis regarde la place de la file ; la frontière retire des appels, puis regarde les travaux endormis. `BoundedQueue` promet que ses dépôts, retraits et regards (`is_empty`, `is_full`, `len`) sont dans un seul ordre total entre fils, d'après les ordres mémoire de la file `crossbeam` lus dans son code à la version du `Cargo.lock` ; un changement de version les relit. Une frontière où rien ne dort ne paie qu'un regard. Un travail endormi jusqu'à un pas (un script qui attend sa ligne suivante) est réveillé au début de la frontière et ne coûte rien à sa fin. Limite acceptée : la fin d'une frontière réveille toutes les fins endormies de sa piste même s'il reste moins de places ; c'est le chemin de surcharge, borné par le nombre de travaux endormis.
- **Travaux endormis jusqu'à un pas** (un script qui attend sa ligne suivante). **Règle** : un travail endormi avant le début de la frontière de sa piste, dont le pas est atteint, est réveillé par cette frontière ; au pire un réveil de trop, jamais un réveil perdu. Un sommeil n'est jamais refusé : `sleep_until` ne rend pas de `bool` et ne réveille jamais le travail. Une frontière où rien n'est dû paie une lecture atomique `SeqCst` et un regard privé au sommet d'un tas.
  - **État du sommeil**, dans la place du travail (`JobSlot`, réservée au gel) : `asleep_until: AtomicU64` (le pas visé ; `NO_SLEEPER_DUE = u64::MAX` quand le travail ne dort pas jusqu'à un pas) et `asleep_on: AtomicU16` (la piste). **Un seul écrivain** : le travail, dans `sleep_until`, au début de chacun de ses pas (il remet `NO_SLEEPER_DUE` s'il avait un pas, `Relaxed`) et à sa fin (`close_job`). La frontière ne fait que lire. `take_place` n'y touche pas.
  - **Par piste** (`TrackInbound`, réservé à l'ouverture, jamais sur une frontière) : `sleepers_listed: Box<[AtomicU64]>`, un bit par place de travail, levé quand la file d'arrivée tient une arrivée de cette place ; `sleepers_arrived: BoundedQueue<u32>`, `jobs.places()` places ; `sleepers_due`, le pas d'arrivée le plus tôt (`NO_SLEEPER_DUE` quand aucun). Seule la frontière de la piste baisse un bit, en retirant l'arrivée ; ni la fin du travail ni `take_place` n'y touchent. Une place n'a jamais qu'une arrivée dans la file d'une piste, donc la file ne manque jamais de place.
  - **`sleep_until`** (sur l'ouvrier du travail, hors image) écrit `asleep_on`, puis `asleep_until` (`SeqCst`) ; si `fetch_or(bit de la place, SeqCst)` rend le bit baissé, il dépose le numéro de la place dans la file d'arrivée ; déposé ou non, il fait un `fetch_min` de `sleepers_due` (`SeqCst`). **Piste pas encore née** : il prend le verrou `track_births: Mutex<()>` du registre (un verrou empoisonné se prend tel quel) et cherche de nouveau la place de la piste ; trouvée, il dépose et fait son `fetch_min` ; sinon il ne dépose rien. `Registry::open_inbound` publie la place de la piste (`get_or_init`) sous ce verrou, le lâche, puis fait `open.store(true)`. `open_track` balaie ensuite les places de travail (une lecture par place, hors image) pour remplir le tas avant de rendre `TrackCommands` : une piste rouverte retrouve ses dormeurs, une piste qui naît, ceux qui s'y sont endormis avant. Seuls `open_inbound` et un travail qui s'endort sur une piste pas née prennent ce verrou, jamais une frontière.
  - **Le tas de la frontière**, `SleepHeap`, dans `TrackCommands` : un tas binaire de clés `(pas, numéro de place)` et un tableau des positions, `jobs.places()` cases réservées par `open_track`, jamais agrandies. Une entrée au plus par place : le tas ne déborde pas ; une arrivée d'une place déjà dans le tas change la clé de son entrée (O(log n)).
  - **La frontière** (`wake_due_sleepers`) : (1) elle lit `sleepers_due` (`SeqCst`) ; au-delà du pas, aucune arrivée n'est retirée ; sinon un échange le lève à `NO_SLEEPER_DUE`, puis chaque arrivée est retirée : bit baissé (`fetch_and`, `SeqCst`), `asleep_until` et `asleep_on` lus, entrée posée dans le tas à ce pas (ou retirée si la place ne dort plus ou dort sur une autre piste). (2) À chaque frontière, elle regarde le sommet du tas ; tant que son pas est atteint, l'entrée sort ; elle lit `asleep_until` puis `asleep_on` (`SeqCst`) ; si la place dort sur cette piste jusqu'à un pas atteint, elle lit **ensuite** la génération de la place (`SeqCst`) et appelle `wake_job` avec l'identifiant formé ; si le pas est plus tardif, l'entrée revient au tas à ce pas ; sinon elle est jetée. Elle n'écrit rien de l'état du sommeil. Si la place a changé de travail entre les deux lectures, le travail neuf reçoit un réveil de trop (un tour sans rien soumettre, puis il se rendort). Un crochet d'essai `#[cfg(test)]` se tient entre ces deux lectures. Un travail annulé n'a rien à faire : `close_job` remet `NO_SLEEPER_DUE`, et son entrée est jetée à son pas ou remplacée quand la place sert à un autre sommeil sur cette piste.
  - **Preuve**. Le début d'une frontière est sa lecture de `sleepers_due` ; un travail est endormi avant ce début quand son `fetch_min` précède cette lecture. Chaque dépôt est suivi, sur le même fil, d'un `fetch_min` ; la levée est un échange qui synchronise avec lui. Un travail qui se rendort pendant que son arrivée attend écrit `asleep_until` puis lève le bit ; la frontière baisse le bit puis lit `asleep_until`, tout en `SeqCst` : l'un des deux voit l'autre. L'état d'un dormeur que rien n'a réveillé ne change pas : sa place n'est pas reprise et sa génération reste. Si la place change de travail pendant la sortie du tas, la frontière réveille au pire le travail neuf une fois de trop. Si un travail neuf s'endort sur la piste jusqu'au même pas, la frontière suivante le réveille.
  - **Coût** : par frontière où rien n'est dû, une lecture `SeqCst` et un regard ; par arrivée, une opération de file et trois accès atomiques à la place, une fois dans sa vie ; par réveil, O(log n) comparaisons privées et trois lectures atomiques de la place, aucune écriture de l'état du sommeil ; aucune allocation ; aucune barrière par sommeil ni par ouverture ; un verrou, hors image, par ouverture et par sommeil sur une piste pas née. Mémoire : par piste ouverte, `jobs.places()` clés de 16 octets, autant de positions de 4 octets, la file d'arrivée et `jobs.places()` bits ; par place de travail, deux mots atomiques.
  - **Écarté** : la marche d'une liste commune à toutes les pistes (2n opérations atomiques par pas dû, retard sans borne) ; une file d'arrivée qui refuse un dépôt plein (sommeil refusable) ; une sortie du tas qui compare la génération puis écrit `NO_SLEEPER_DUE` (elle efface le sommeil d'un travail neuf de la place) ; un `compare_exchange` de la frontière sur `asleep_until` ; la liste des pistes pas nées (le balayage d'`open_track` la couvre) ; retirer l'entrée à l'annulation (`cancel_job` ne tient pas le tas).
- **Fins de travaux globaux** : la fin d'un travail global qui trouve la file globale pleine rejoint la liste des fins que le service sert en premier (une place par travail, jamais pleine). Les fins venues des workers ont leur liste, servie derrière celles du passage global et jamais tournée. L'ordre entre une fin de travail et un appel n'est pas promis ; aucune fin n'attend plus d'un passage.
- **Lot sans pas** (une piste en pause, des réglages seuls) : il ne joue aucune action de jeu datée (étape 3 passée), n'avance pas le pas donné aux actions sans date, et porte le numéro du pas que le prochain lot ouvrira. Le rang d'une commande ne repart de zéro que quand le pas change : deux frontières d'un même pas continuent les rangs. Les commandes des surfaces restent jouées.
- **Échéances** : `BoundaryReport.reads_deadline: Nanos` donne l'instant où le budget de la frontière finit (« sans limite » quand le budget n'en pose pas), sans lecture d'horloge de plus. La boucle l'écrit quand le nœud 1 a rangé des lectures, ou quand des lectures laissées par une échéance d'avant attendent encore. `BoundaryReads` se construit avec sa piste et ses places (depuis `TrackCommands`). `apply_global_writes` reçoit la fin de son budget (« Horloge du registre », ci-dessous) ; une passe dont la file globale est vide ne lit pas l'horloge. `Registry::calls_waiting(&self, track) -> bool` est une lecture atomique sans verrou : le conducteur l'emploie pour donner un lot sans pas à une piste en pause qui a des appels, et pour réveiller une piste endormie ; jamais lue pour une piste qui joue.
- **Table de piste remplacée** : quand la boucle remplace ou lâche la table des commandes d'une piste, chaque appel qu'elle tient encore (reportés, à rejouer, gardés d'un changement de joueurs daté) reçoit un refus `command.cancelled` dont le message dit que la piste a été remplacée, avant que la table soit lâchée.
- **Attentes longues** (§5) : dans un hôte qui sert MCP lui-même, l'appel gardé dort sur un fil du groupe d'appels, borné par `mcp.concurrent_calls` ; au-delà des places, l'attente devient nulle.

**Horloge du registre.** La façade donne au registre l'horloge de l'hôte à sa construction (`RegistryBuilder::with_clock`) ; sans elle, le gel en crée une (un registre sans hôte : un essai, un outil). `Registry::clock()` rend une copie (même origine, sans allocation ni verrou). `ServiceTemplate::main(commands)` la lit pour que S1 date le budget du lot, que S2 donne `budget.end()` à la passe globale et que la passe compare sur la même horloge. `GlobalInput::budget` est la fin du budget, un instant `Option<Nanos>` sur l'horloge du registre : la passe ne lit plus l'horloge au premier élément et la lit avant chacun des suivants.

