# ordonnanceur — 3.8 Le monde pendant une étape : une seule forme pour les trois designs … 3.22 Le multijoueur par défaut : rafales, troisième graphe, pistes des canaux (DEC-136)
Index : [ordonnanceur.md](../ordonnanceur.md)

### 3.8 Le monde pendant une étape : une seule forme pour les trois designs

**Le trou que la seconde passe ferme.** Un lot de simulation (`frame.md` §3.6) joue n pas ;
chaque pas a des sections qui exigent l'accès exclusif au monde (frontière de commandes,
horloge, plan d'application, table des entités, bilan), écrites « un thread, `&mut World` »
par `ecs.md` ; les systèmes, eux, tournent en parallèle sur les workers. La première passe
ne donnait aux tâches qu'un accès partagé à l'entrée, sans dire comment une section
exclusive obtient `&mut`.

**La forme commune** (direction R1 de l'agent qui conduit le chantier, essayée et retenue) :

| Question | Réponse |
|----------|---------|
| Qui possède le monde entre deux lots ? | le **conducteur** (`frame.md`) : la valeur `World` de `ecs.md`, qui tient la possession partagée de son stockage |
| Comment part-il ? | **déplacé** dans l'emplacement de l'exécution : `run_graph_owned(slot, band, version_base, input, port)`, où `input` est une `Box` (pour un pas : le monde, la file de commandes datées, l'emplacement de frame ; pour un lot de service : les mondes des pistes rentrées, les modules prêtés, le registre) et `port` l'identifiant d'un port inscrit une fois (ci-dessous) ; déplacer une boîte copie un pointeur, rien n'est alloué. Le conducteur ne peut plus y toucher : c'est le compilateur qui le dit (essai : E0382) |
| Comment les systèmes parallèles atteignent-ils le stockage ? | **pas par l'entrée** : chaque nœud parallèle tient une **part de stockage** (`StorageShare` de `ecs.md` §3.9 : opaque, sans `Clone`), reçue **une fois, à la liaison du graphe** (temps 2 de §3.7 : `CompiledGraph::bind`, par S6 ou S2, dans le lot de service, donc hors d'un pas) ; avant la liaison, le nœud a une place vide, et un graphe non lié n'est jamais installé ; il emprunte ses blocs par des emprunts contrôlés qui n'attendent jamais. **Aucune opération atomique par tâche sur l'entrée** |
| Comment une section exclusive obtient-elle `&mut World` ? | c'est un **nœud exclusif** : sa tâche emprunte l'entrée en exclusif (une prise et un rendu atomiques) ; l'emprunt est libre par construction, puisque le nœud est une barrière et que les nœuds parallèles ne touchent pas l'entrée |
| Et s'il la trouve prise ? | c'est un défaut de construction du graphe (deux nœuds exclusifs concurrents, ou un lecteur partagé de l'entrée oublié) : la tâche ne fait rien, l'exécution finit en `RunOutcome::Failed { node }` avec le nom du nœud, et **l'entrée revient quand même** au conducteur. Jamais d'attente, jamais de blocage (essai : faute nommée, monde rendu) ; la compilation refuse déjà le cas des deux nœuds exclusifs non ordonnés |
| Comment revient-il ? | à la fin de l'exécution (ou à sa fin anticipée, §3.7), aucune tâche n'est en vol et personne ne tient l'entrée : le dernier nœud la dépose **aussitôt** dans le port de fin (`CompletionPort` de `frame.md`), avec le bilan (`RunReport`) |
| Qui referme ce que l'entrée laisse ouvert, quand l'exécution finit avant son bilan (`Ended`, `Failed`) ? | **pas ce design** : il ne connaît pas le sens de l'entrée. L'exécution finit sans bilan du propriétaire ; l'état que l'entrée porte (pour un pas : le monde « dans un pas », `ecs.md` §3.9) est refermé par **le propriétaire de l'entrée, dans son port de fin** : `CompletionPort::finish` est appelé sur le worker qui finit l'exécution, jamais chez le conducteur, et reçoit l'issue. Pour un pas, `frame.md` §3.7 le tient : une pause est décidée par le nœud 1 **avant** qu'il ouvre le pas, donc `Ended` ne laisse rien d'ouvert ; sur `Failed`, son port appelle `World::abandon_step` avant de déposer le monde, qui revient donc toujours au conducteur hors d'un pas (amendement du 2026-11-19) |
| Qui tient le port ? | **l'ordonnanceur, en possession partagée**, inscrit **une fois** : `Scheduler::register_port(Arc<dyn CompletionPort>) -> PortId`, au démarrage du conducteur, hors de toute frame ; chaque exécution ne porte que le `PortId` (un indice dans une table fixe de `task.ports.max` entrées, réservée au démarrage ; pleine : `task.port_table_full`, à l'inscription, hors de toute frame). Une référence `&'static` demanderait une donnée statique (un seul moteur par processus) ou une fuite volontaire, interdite (`07-conventions-rust.md`) : refusée (accord avec `frame.md` §13, point 1). Le compte de l'`Arc` ne bouge qu'à l'inscription et au retrait du port, jamais dans une frame. C'est la même lecture de la règle sur `Arc` que pour le stockage partagé du monde (ci-dessous) |
| Comment le conducteur retrouve-t-il l'accès exclusif au stockage, à la frontière ? | `World` en `&mut` : ses méthodes prennent chaque magasin en exclusif (une opération atomique par magasin, sans attente : rien ne tourne) ; si un nœud tournait encore, la prise échouerait (`EcsError::Busy` de `ecs.md`) : un défaut d'ordonnancement nommé, jamais une course |
| Combien de pas par lot ? | le nœud de bilan réarme le graphe (§3.7) : n pas sans repasser par le conducteur |

**Un pas, dans cette forme** (proposé ici, **confirmé et complété** par `frame.md` §3.7, le
tour d'accord le tranche) : frontière et horloge ▪ → lectures de la frontière → systèmes
→ plan d'application ▪ → un nœud par magasin → entités et journal ▪ → phase `react` et son
point d'application ▪ → publication → bilan ▪, qui réarme, rend, ou — à la frontière, quand
une pause s'applique — finit l'exécution (▪ : nœud exclusif ; au moins six par pas — 1, 4, 6, 8a, 8b, 10 —, enchaînés sur un
même worker quand rien de parallèle ne les sépare, §3.7). `frame.md` fournit le gabarit et
ses nœuds 1, 2, 9 et 10, `ecs.md` les nœuds de systèmes et la fabrique des nœuds
d'application, ce design compile et exécute.

**L'essai `r1-essai`** (2026-11-17, Rust sûr, workers persistants, tâches `'static`) : le
monde est déplacé dans l'emplacement de l'exécution et rendu par un port ; quatre nœuds
exclusifs obtiennent `&mut World` ; les nœuds parallèles passent par une possession partagée du stockage
pris à leur construction ; le nœud de bilan réarme quatre pas par lot.
- Constat (essai, pas une mesure) : la forme s'écrit sans `unsafe` ; elle a tourné
  1 400 pas sans faute, à 1 et à 8 participants ; à la fin de chaque lot, le conducteur
  reprend l'accès exclusif à chaque bloc du premier coup. L'absence d'allocation se prouve
  par C-2 (§12), pas par l'essai.
- Graphe mal construit exprès (deux nœuds exclusifs concurrents) : la faute est rendue avec
  le nom du nœud, le monde revient, rien ne se bloque. Quand les deux nœuds ne se recouvrent
  pas dans le temps, l'exécution ne le voit pas : c'est pourquoi la compilation du graphe
  est la vraie garde, l'emprunt contrôlé n'étant que le filet.

**Coût d'un nœud exclusif** : une prise et un rendu atomiques de l'emprunt de l'entrée ; et
surtout la **barrière** elle-même : les participants qui n'ont plus rien attendent la fin de
la section exclusive (ils s'endorment après leur rotation), puis sont réveillés quand les
nœuds suivants arrivent. Budget proposé, sur la machine de mesure : surcoût d'une
barrière (fin du dernier lot avant elle → premier lot après elle, section exclusive vide)
≤ 5 µs au p50 et ≤ 30 µs au p99 `[à mesurer : bench/ordonnanceur, « barrière »]`. Ce budget
ne vaut que quand du travail parallèle précède la barrière : sinon les nœuds exclusifs
s'enchaînent sur le même worker et la barrière ne coûte que la fin des nœuds vides (§3.7,
essai `chain-essai`). C'est aussi la raison de garder les sections exclusives courtes.

**`TaskContext::input()` en partagé** : **retiré**. Les rares lecteurs de l'entrée hors du
stockage (la file de commandes datées, l'emplacement de frame) sont des nœuds exclusifs,
ou tiennent eux-mêmes, depuis leur construction, ce qu'ils lisent. Accord de `frame.md`
§13 (point 12) : l'emplacement de frame reste dans l'entrée possédée ; les tâches de
publication écrivent dans une `BlockOutput` tenue depuis la construction, que le nœud
exclusif de bilan échange contre les voies de l'emplacement. Ainsi aucune tâche parallèle ne
touche l'entrée, et le retour de l'entrée n'attend personne.

**La forme rejetée, et pourquoi (B2).** La première passe prêtait l'entrée aux participants :
chacun prenait un emprunt partagé à sa première tâche de l'exécution, le rendait avant de
dormir ou à la fin, et le dernier à rendre déposait l'entrée. Un essai compilé hors du
dépôt (`lend-essai`) l'a joué avec deux politiques, sur deux exécutions concurrentes dont
l'une a un long lot pris par un participant qui tenait déjà l'emprunt de l'autre. Constat
(essai, pas une mesure) : en gardant l'emprunt jusqu'au repos, le retour de la première
attend **la fin du long lot de la seconde** ; en le rendant dès que la tâche suivante est
d'une autre exécution, et toujours avant de dormir, il n'attend plus.

La seconde politique tient, mais elle coûte deux opérations atomiques sur une ligne partagée
à chaque changement d'exécution, un protocole de « dernier qui dépose » à prouver, et elle
n'offre toujours pas `&mut`. La forme commune n'a rien de tout cela.

**« Pas de `Rc` ni d'`Arc` dans les données de jeu » (`07-conventions-rust.md`), tel que ce
design l'applique.** La règle vise le graphe d'objets de jeu tenus par des pointeurs
comptés (D1). Ici, il y a **une** possession partagée du stockage par monde (dans `ecs.md`, elle ne sort de `t3dd_ecs` que sous la forme d'une `StorageShare` opaque, sans `Clone`, comptée par `world.status`), créée
avec le monde et tenue par l'infrastructure (la valeur `World` et les nœuds de systèmes
compilés), et une par graphe compilé (tenue par l'emplacement du graphe et, une fois par
installation, par le cache de chaque participant : §3.7) : aucune entité, aucun composant,
aucune donnée de jeu ne tient un `Arc` ; leurs comptes ne bougent qu'à la création d'un
monde, à la compilation, à l'installation et au retrait d'un graphe, **jamais en régime
établi** (test `graph_count_steady` : compte inchangé pendant 1 000 frames sans
installation). C'est la même lecture que `ecs.md`
§3.9 ; la conformité en juge.

**Ce que Rust sûr refuse, et ce que cela décide** (essais de la première passe, toujours
valables) : remettre à des workers persistants un nœud qui emprunte une donnée locale est
refusé (E0597) ; une portée à nous, qui le permettrait, ne s'écrit qu'avec `unsafe`, que
DEC-083 n'admet pas puisque cette forme existe ; `rayon-core`, qui offre une portée, est
écarté pour ses verrous et ses allocations (§10). Le contrat de l'arène de `core.md` §6.1
reste honoré au niveau (a) (§3.16) ; le niveau (b) n'est pas offert. Le premier essai
compilé (`sched-essai`) montre que les files et le sommeil s'écrivent en Rust sûr et
tournent sans faute de 1 à 8 participants — essai, pas une mesure ; C-2 et
`bench/ordonnanceur` en prennent la place.

### 3.9 Sommeil, réveil, rotation : un worker qui n'a rien à faire ne coûte rien

**Primitive.** `std::thread::park` et `Thread::unpark` : sous macOS, un sémaphore de
libdispatch derrière un état atomique ; `unpark` d'un thread qui ne dort pas coûte un
échange atomique, et un seul appel au système s'il dort (lu dans le source de la
bibliothèque standard au commit `58cf8f9c35` de la toolchain 1.99.1). Ni verrou ni
allocation. `crossbeam-utils` `Parker` est écartée : elle prend un verrou et une variable
de condition (lu dans son source, 0.8.23). Mesuré (partie B, machine de mesure seulement, commit mesuré `51bdf39`, versé en `6312072`) : **budget manqué**, de 6,96 à
83,8 µs au p99 côté réveilleur pour 5 µs, sans allocation (§3.25 point 4).

**S'endormir, en deux temps, sans perdre un réveil.**

1. **Rotation bornée en temps** : tant que la durée de rotation de sa
   famille n'est pas écoulée (horloge monotone lue toutes les 64 itérations), le
   participant relit les masques des bandes qu'il sert et la longueur des files globales,
   avec `std::hint::spin_loop` entre deux lectures (sur aarch64, une barrière
   d'instructions `isb sy`, lu dans le source de `core`). C'est la règle classique qui
   borne le gâchis : on ne tourne pas plus longtemps que ce que coûterait de s'endormir et
   d'être réveillé. Or ce coût dépend de la machine (DEC-105) : le défaut est donc `auto`,
   **étalonné au démarrage**. Pendant que les modules se déclarent (hors de toute frame),
   deux workers fraîchement créés se réveillent l'un l'autre
   `task.spin_calibration.round_trips` fois (défaut 200 ; `park`/`unpark`, aller et
   retour) — deux workers de frame, ou, quand la règle n'en donne qu'un (une ou deux unités,
   petit conteneur, machine virtuelle à deux processeurs), le worker de frame et le worker
   de service, qui existe toujours (§3.3) ; si la machine n'a qu'une unité, les deux se
   partagent le cœur et l'étalonnage mesure ce partage, ce qui est le coût réel d'un réveil
   sur cette machine. La rotation vaut `task.spin_before_sleep_ratio.frame` fois la
   médiane d'un réveil (défaut 1), plafonnée à `task.spin_before_sleep_max_fraction` de la
   période d'image visée (défaut 1/256 : 33 µs à 120 images par seconde, ce que donne aussi un
   hôte sans écran à la cadence de simulation par défaut de `frame.md`, DEC-116 ; 65 µs à 60) : ni
   l'une ni l'autre n'est une durée fixe. Si la dispersion est trop forte (p90 au-delà de
   `task.spin_calibration.max_dispersion` fois la médiane, défaut 4 : machine chargée,
   virtualisée), la médiane est remplacée par le centile
   `task.spin_calibration.fallback_percentile` (défaut 10 : le réveil quand rien ne le
   gêne) et `task.status` le signale ; ces trois défauts sont **mesurés** par
   `prep-ordonnanceur` B4 (§3.25 point 5, commit mesuré `51bdf39`) : gardés par le repli,
   l'étalonnage mesurant 1,17 µs (un aller et retour à chaud) là où B1 mesure 7,5 µs pour le
   réveil d'un thread endormi depuis 50 µs. **La règle de décision est celle de §3.25 point 5,
   et elle seule** (DEC-130) : la méthode la plus proche de B1 au-delà du bruit l'emporte, dans
   le bruit l'étalonnage actuel reste ; seule la borne de 20 ms de durée reste absolue. La
   condition écrite ici auparavant (± 30 % de B1 dans 90 % des démarrages, sinon 400
   allers-retours) est **manquée** (0 % des démarrages) et **remplacée** (amendement du
   2026-11-19) ;
   l'étalonnage se refait à chaque relecture de la topologie qui change un fait, et sa
   valeur se lit (`task.topology.get`). Pesé contre un
   nombre par plateforme : un nombre ne suit ni la fréquence des cœurs, ni une machine
   virtuelle, ni le mode d'énergie, et il faudrait une machine de chaque sorte pour le
   fixer ; l'étalonnage coûte quelques millisecondes au démarrage, hors frame. Retenu :
   l'étalonnage, avec un repli. Famille de service : **0** sur une machine à cœurs lents
   (on s'y endort tout de suite), la valeur étalonnée sur un seul niveau. Mesuré (partie B,
   §3.25 points 4 et 5) : la médiane étalonnée ne tombe **pas** près de la médiane du banc
   (1,17 µs contre 7,5 µs) ; la rotation reste bornée par son plafond de 1/256, et
   `ordonnanceur-L6` rejoue la méthode. Apple déconseille l'attente active et le fait de céder le cœur (§8) :
   la rotation est courte, réglable jusqu'à 0, et le moteur n'appelle jamais une cession
   du processeur.
2. **Annoncer** : le participant pose son bit dans le masque des dormeurs de sa famille
   (opération séquentiellement cohérente), **revérifie** les masques et les files, et
   seulement alors appelle `park`. Celui qui pose une tâche fait l'inverse : il pose, puis
   lit le masque des dormeurs (barrière séquentiellement cohérente entre les deux). L'un
   des deux voit forcément l'autre : aucun réveil ne se perd. Un `unpark` arrivé avant le
   `park` laisse un jeton : le `park` rend tout de suite.

**Réveiller juste ce qu'il faut** (Q-5) : après avoir posé du travail, un participant ne
réveille quelqu'un **que si personne de la famille ne cherche déjà** ; il prend alors un
bit du masque des dormeurs (une comparaison-échange) et réveille ce thread. Celui qui
trouve du travail en cherchant, s'il était le dernier à chercher, réveille le suivant :
la montée en charge suit le travail. Politique `chain` (celle-ci) ou `burst` (réveiller
d'un coup autant de dormeurs que de tâches posées, jusqu'à `task.wake_burst_ratio` des workers de la famille) :
mesuré (partie B, machine de mesure seulement, commit mesuré `51bdf39`, versé en `6312072`) : 20,5 contre 16,3 µs, dans le bruit (15,9 µs), donc le repli `chain`.

**Réveil d'avance.** Le conducteur peut appeler `prewake(n)` un peu avant le début d'une frame
(`frame.md` connaît l'échéance) : n workers sortent du sommeil et tournent pendant leur
rotation, prêts quand les racines arrivent. Sans appel, rien ne change. Délai : la
rotation étalonnée (accord de `frame.md` §13, point 9).

**Le gardien du temps.** Les minuteurs de service (§3.12) n'ont pas de thread à eux : le
dernier worker de service qui s'endort, s'il reste un minuteur armé, dort avec une
échéance (`park_timeout`) jusqu'au plus proche ; armer un minuteur plus proche le réveille
pour qu'il recalcule. **Sans minuteur armé, tous les workers dorment sans échéance : zéro
réveil par seconde.**

**Au repos, avec les modules par défaut, ce n'est pas zéro, et le design le dit.** Les
réveils au repos sont exactement ceux des minuteurs que les modules actifs déclarent. Dans
la composition par défaut de P1, il n'en reste qu'un : la lecture de la pression mémoire de
`core.md` (§6.4), dont l'intervalle double au repos jusqu'à
`memory.pressure.idle_poll_max_ms` (10 s) : **0,1 réveil par seconde**. Le journal n'a plus
de minuteur : l'écrivain qui remplit un anneau vide réveille le conducteur, seulement quand
la boucle est au repos (« réveil armé », `core.md` §3.5). C'est ce que `frame.md` retient
pour C-5 (≤ 1 réveil par seconde pour tout le processus, 0,1 attendu du socle). Le test
« repos » se joue dans cette composition : seuil = la somme des cadences déclarées par les
minuteurs armés, lue par `task.timer.list`.

### 3.10 Attendre

| Qui attend | Comment | Coût |
|------------|---------|------|
| un thread attaché de rôle **`Participant`** (la façade au démarrage, un test, un outil) attend une exécution | **coopératif** : il exécute des tâches de son graphe (et des bandes qu'il sert) ; plus rien à faire et l'exécution pas finie : rotation de sa famille, puis `park` ; le dernier nœud fini l'`unpark` | aucune attente si son graphe a du travail ; un réveil par étape au plus |
| le **conducteur** de `frame.md` | il n'attend pas : la fin de l'étape arrive par son port de fin avec l'entrée possédée (§3.8) ; il dort dans son propre réveil | aucun |
| un thread attaché qui ne participe pas (thread principal) | il demande `is_done(ticket)` à chaque tour de sa boucle, ou attend avec `wait`, qui vide sa boîte de réception pendant l'attente | — |
| un thread extérieur (point d'entrée, outil) | `wait` bloquant, compté (`blocking_waits`) | un `park` |
| une **tâche**, quelle qu'elle soit et quel que soit le fil qui la joue (amendement 32) : de la réserve, d'un graphe, un pas d'un travail, le vidage d'une voie, **un rappel de minuteur** (joué par un worker, ou par le gardien du temps sur un fil attaché), **une tâche d'amorçage** (jouée par un worker, ou par un fil attaché à son attache et à l'entrée de `wait_for` et de `pump`) | **refusé** : `task.wait_inside_task`, rendu tout de suite (EX-9) ; on déclare une dépendance, un enfant ou un jalon à la place. **L'attache aussi** : `attach_current_thread` demandé depuis une tâche est refusé de même, avant toute prise et quel que soit le rôle (amendement 32) | — |
| un **worker** hors d'une tâche | **refusé** : `task.wait_on_worker`, rendu tout de suite, pour une attente comme pour une attache. Son seul cas : le récepteur du conseil de performance (`set_perf_hint`), que le worker de service au repos appelle hors d'une tâche (amendement 32) | — |
| **l'arrêt de l'ordonnanceur** (`stop`, ou la chute du dernier `Arc<Scheduler>`) demandé depuis une tâche ou sur un worker (amendement 34) | **il n'attend aucun worker** : il écrit l'arrêt, réveille tout le monde et revient ; `StopReport::workers_left` compte chaque worker encore en place, le fil appelant compris ; un worker part ensuite par son chemin ordinaire, à son tour suivant. Il n'attend que si le fil peut attendre : le fournisseur le permet et ce fil n'est ni dans une tâche ni un worker (la règle de cette table). **Le démarrage** (`start`) suit la même règle : depuis une tâche ou sur un worker, il n'attend ni ses workers, ni l'étalonnage, ni la mesure du rapport des niveaux, qui est demandée et jouée plus tard par les workers au repos (amendement 34 point 17) | deux lectures locales au fil et une lecture atomique par autre attache du fil, à l'arrêt et au démarrage seulement |

Qui attend une tâche de la réserve qui a paniqué reçoit `task.task_panicked` ; si une tâche plus récente de la même place a paniqué avant sa lecture, `task.outcome_lost` (amendement 34 points 7 à 9) : la fin d'une tâche est un garde, quelle que soit sa sortie, et l'attente ne dure jamais au-delà.

Aucune sur-souscription, aucun thread de réserve (`TSK-F5`, CL-2, CL-3) : rien dans le
moteur n'immobilise un worker de frame. Une tâche déclarée **bloquante** (une écriture
de fichier dans un travail de fond, en P1) n'est acceptée que dans les bandes `Service`
et `Deferred` ; au plus `task.service.max_blocking` tâches bloquantes tournent en même
temps, les autres attendent leur tour dans une voie (§3.14) ; chaque attente bloquante est
comptée par thread.

### 3.11 Threads attachés, threads dédiés

**Thread attaché** (`attach_current_thread(role, occupancy)`, l'occupation d'un cœur étant déclarée : §3.19) : un thread que l'ordonnanceur n'a pas
créé mais qui possède une donnée ou une boucle — le thread principal (fenêtre et
événements en P2), le conducteur de frame (`frame.md`), plus tard le thread de soumission au
GPU. Il reçoit sa classe (posée et relue), son inscription au journal et au profileur ;
s'il exécute des tâches (rôles `Main` et `Participant`), un indice de participant, une
arène et une boîte de réception par bande servie. Ce qu'un `Conductor` soumet part dans
la file globale de la bande (il n'a pas de file locale). Un nœud
du graphe peut porter son affinité : ses lots vont dans sa boîte et le réveillent par son
`unpark`, ou par le rappel de réveil que son rôle fournit (le thread principal d'une
application macOS dort dans la boucle d'événements du système : P2 fournira le rappel qui
y poste un événement). Son rôle (`AttachedRole`) dit s'il exécute des tâches :

| Rôle | Exécute des tâches ? | Exemple |
|------|----------------------|---------|
| `Conductor` | **non** : il soumet des exécutions, reçoit leur fin par son port, dort le reste du temps ; il n'a ni arène ni file locale | le conducteur de `frame.md` (`frame.md` §3.5 : « il n'est pas un worker ») |
| `Main` | seulement les tâches liées à lui (sa boîte), à chaque tour de sa boucle (`pump`) ; il ne vole pas, pour rester réactif | le thread principal (P2) |
| `Participant` | oui : il vole du travail des bandes de frame pendant qu'il attend une exécution | la façade au démarrage des modules, un test, un outil |

**Thread dédié** (`spawn_dedicated`) : un thread que l'ordonnanceur crée pour un code qui
doit bloquer dans le système (attente d'une socket : le point d'entrée de `commandes.md`).
Il porte un nom (`t3dd-link-accept`…), une classe (`Economy` par défaut), une taille de
pile (réglage par rôle), son inscription au journal et au profileur. Il ne prend aucune
tâche des files. Il est listé par `task.thread.list`, borné par
`task.max_dedicated_threads`, et s'arrête par son jeton d'arrêt quand le module qui l'a
créé s'arrête. C'est la seule façon de créer un thread dans le moteur
(`07-conventions-rust.md`, « pas de thread hors de l'ordonnanceur »).

### 3.12 Tâches de service et minuteurs

- **Au point de service** d'une piste (`frame.md` §3.8 : le moment entre deux lots de pas où
  son monde est rentré), **le conducteur ne fait que décider** ; il n'exécute rien et
  n'évalue aucun plan. Si quelque chose attend, il lance le **lot de service** de la piste :
  un `run_graph_owned` sur le second graphe de la piste (§3.7, « deux graphes par piste »),
  dont l'**entrée possédée** contient les mondes des pistes rentrées que le lot touche et les
  modules prêtés par la façade (leurs `install`, `stop`, `trim`, `settings_changed`), le
  registre des réglages quand des entrées attendent, et les commandes de portée globale. Ses
  nœuds exclusifs reçoivent tout cela en `&mut` (c'est le `ServiceContext` de `core.md`) ;
  ses nœuds parallèles (vidage des caches, un nœud par magasin) tiennent les cellules du monde
  depuis la liaison de leur graphe, comme ceux d'un pas (§3.7, §3.8). Le lot part en bande
  `Frame`, servie par la famille de frame (`frame.md` §3.6, « Lots ») : il tient le monde de la
  piste en `&mut`, et les pas de cette piste attendent sa fin, au plus son budget ; servi par la
  famille de service en classe `economy`, il allongerait cette attente (amendement du
  2026-11-19, qui corrige « bande `Service` »). Ses graphes et son budget sont ceux de
  `frame.md` §3.8 (six nœuds, S1 à S6 ; `frame.service.budget_fraction`, un quart du pas
  nominal par défaut). Tout graphe y passe par trois temps
  (§3.7) : compilé hors de la frame, **lié** dans le lot de service (S6 pour une piste qui
  tourne, S2 pour une piste qui naît), installé ; son nœud S6 lie et installe le graphe de
  **pas**, et lie le graphe de **service** suivant, que le conducteur installe au retour du
  lot, avant le lot suivant de la piste ; tout revient par le port de fin, faute comprise. Ce design n'en connaît que la
  forme : une entrée possédée, des nœuds, un port.
- **Sans monde**, au même cycle du conducteur (retour d'un lot, qui a lieu de toute façon :
  aucun réveil n'est ajouté) : le conducteur pose en bande `Service` des **tâches à charge
  fixe** — vidage du journal quand un anneau est non vide (le conducteur le lit au retour d'un
  lot, ou l'écrivain l'a réveillé), relecture de la pression quand son intervalle est échu,
  et **relecture de la topologie** au plus une fois par
  `task.topology.reread_interval_ms` (§3.15). Une relecture complète coûte 2,96 µs au p99
  (partie E, machine de mesure seulement, commit mesuré `51bdf39`, versé en `6312072`), plus que la borne d'un cycle du conducteur : elle ne se fait jamais chez lui.
  `frame.md` §3.8 la poste hors du lot de service, puisqu'elle n'a pas besoin d'un monde ;
  rien n'empêche de la poser comme nœud du lot quand un lot part au même cycle.
- **Tâches de service qui possèdent leurs tampons** (`scene.md` §13, attente 1) : une tâche à
  charge fixe ne porte qu'un handle ; une tâche en boîte (`spawn_boxed`, bande `Service` ou
  `Deferred`) est `'static` et **possède** ce qu'elle lit et écrit (un tampon d'octets, un
  lot décodé) ; elle rend son résultat par une file de fin que son propriétaire lui donne
  (`BoundedQueue` de `core.md`, ou un `CompletionPort` à lui) et que le conducteur lit à son
  cycle. Rien n'est emprunté à une autre tâche, rien n'est attendu. Une tâche **déclarée
  bloquante** (`TaskFlags::BLOCKING` : lecture ou écriture d'un fichier en P1) suit la même
  forme ; elle n'est prise que par la famille de service, au plus
  `task.service.max_blocking` à la fois (règle de §3.3) ; au-delà, elle attend son tour dans
  la file, sans occuper de worker.
- **Annuler un travail de fond** (`scene.md` §13, attente 2) : `JobHandle::cancel()` (et la
  commande `job.cancel` de `commandes.md`) pose un drapeau atomique ; le travail le lit par
  `TaskContext::is_cancelled()` (une lecture relâchée) **entre deux pas**, et une tâche
  bloquante entre deux lectures. Annuler n'interrompt jamais un pas en cours ; le travail
  rend ce qu'il possède et finit par `JobStep::Done` ; un travail qui n'a pas commencé est
  retiré de sa file sans tourner. Le délai d'une annulation est donc au plus un pas (§3.13).
- **Combien de workers de service** (`scene.md` §13, attente 3) : `Scheduler::worker_counts()`
  rend les nombres appliqués (frame, service, tâches bloquantes permises), et la commande
  `task.worker.list` les mêmes ; chaque changement (règle rejouée, réglage écrit) émet
  `task.workers.changed` avec les anciens nombres, les nouveaux et la cause. Une valeur
  `auto` d'un autre design peut se calculer sur ces nombres ; mieux, quand c'est possible, le
  travail se découpe en morceaux indépendants du nombre de workers, que la famille prend à
  mesure. C'est ce que fait `scene.md` : ses chargements sont des tranches d'octets, et
  `scene.load.max_concurrent` n'est **pas** `auto` : `machine = none`, défaut 2 (`scene.md` §9 ;
  corrigé le 2026-11-19), puisqu'un seul chargement occupe déjà toute la machine.
- **Minuteurs** : table fixe (`task.max_timers`), chacun avec une `TaskKind`, une charge,
  une période ou une échéance. Exemple : la lecture de la pression
  (`memory.pressure.poll_interval_ms`, `core.md`), seul minuteur armé au repos dans la
  composition par défaut (§3.9). Table pleine : `task.timer_table_full`, à l'armement, hors de
  toute frame. Un minuteur appartient à un module ; l'étape `stop`
  du module le retire. Armé ou non, il ne coûte rien sur les workers de frame.

### 3.13 Travaux de fond : toute la machine quand aucune étape ne tourne

`JobRunner` implémente le `BackgroundRunner` de `commandes.md` : `spawn(JobTask)` dépose une
tâche en boîte dans la bande `Deferred` (la boîte est allouée par l'appel de la commande,
hors de la frame). Le travail reçoit un `TaskContext` qui donne `is_cancelled()`,
`publish_progress(ratio, étape)` et `should_yield()`.

**Le problème (B1).** Avec la première passe, le travail de fond n'avait que les workers de
service : un seul sur un PC de 16 cœurs d'un seul niveau ; quatre cœurs lents sur la machine
de mesure pendant qu'un écran de chargement laisse dormir les huit rapides. Le temps de
chargement est un critère face à Unreal (C-S2, P4).

**La règle.** Un travail de fond est écrit **en pas** : chaque appel fait un morceau et rend
`JobStep::Continue` ou `JobStep::Done`. Les workers de frame prennent ces pas **quand aucune
exécution de graphe de bande `Urgent` ou `Frame` n'est en cours** (`task.frame_helps_background`,
défaut `between_runs`) ; dès qu'une exécution est soumise, ils finissent le pas en cours et
passent aux nœuds. Un pas qui travaille plus que son budget (ci-dessous) sans
rendre la main est compté et nommé (`task.step_overran`, §3.20) : le budget est un contrat
vérifié, pas une préemption.

**La borne écrite.** Le retard qu'un pas de fond peut infliger au début d'une étape est au
plus **le budget d'un pas** (plus le réveil, si le worker dormait). Ce budget est une
**fraction de la période d'image visée** (`task.background_step_budget_fraction`, défaut un
seizième : 0,52 ms à 120 images par seconde, 1,04 ms à 60, 4,2 ms pour un éditeur en arrière-
plan à 15 images par seconde), jamais une durée fixe : la période vient du conducteur, qui la
donne par `Scheduler::set_target_frame_period` (`frame.md` §3.5 : la sortie, l'écran, ou le
pas quand il n'y a pas de sortie), et le budget suit quand elle change. Sans écran, la période
est le pas de la piste principale : 8,3 ms à la cadence par défaut de 120 pas par seconde
(`frame.md`, DEC-116), donc un pas de fond de 0,52 ms.

**Entre deux pas, à 120 pas par seconde** (DEC-116). Un lot de pas part toutes les 8,3 ms au
lieu de 16,7 : les plages où les workers de frame prennent du fond entre deux exécutions sont
deux fois plus nombreuses et deux fois plus courtes, et le budget d'un pas de fond suit la
période. Ce que cela change : deux fois plus de rendus de main (`should_yield`) par seconde pour
le même travail, donc un léger surcoût par pas de fond, que la partie « fond » de
`bench/ordonnanceur` mesure à 120 ; et, à travail égal par pas, deux fois plus de pas par
seconde laissent moins de temps au fond pendant le jeu qu'à 60. Une piste endormie ne lance aucun
lot : le fond prend alors toute la machine, quelle que soit la cadence. Un travail qui ne
sait pas se couper (bloquant, ou en un seul appel) ne tourne jamais sur un worker de frame :
il reste à la famille de service.

**Ce qu'un travail doit respecter pour que les workers de frame le prennent** (réponse à
`scene.md`, pour le décodage d'une scène, et à tout travail de fond) :

| Règle | Pourquoi | Comment le moteur le voit |
|-------|----------|---------------------------|
| écrit **en pas** (`JobTask::step`, qui rend `JobStep::Continue` ou `Done`) et **reprenable** : un curseur dans ses propres données (rang de l'objet, position dans la tranche), pas une pile d'appels à retrouver | un worker de frame doit pouvoir rendre la main au milieu d'une tranche | un travail en un seul appel n'a pas `step` : il est rangé à la famille de service |
| chaque pas s'arrête quand `TaskContext::should_yield()` le dit, et le consulte souvent : au moins à chaque objet ou à chaque millier d'octets décodés. `should_yield` est vrai quand le budget du pas est dépensé ou qu'une bande plus haute a du travail ; il coûte une lecture d'horloge et une lecture de masque `[à mesurer : bench/ordonnanceur, coûts par opération]` | c'est ce qui borne le retard d'un pas de simulation | `task.step_overran` nomme le travail qui dépasse (§3.20) ; `task.step_overruns_before_demotion` dépassements de suite le rangent à la famille de service jusqu'à sa fin, et le journal le dit |
| **aucune attente bloquante** : ni fichier, ni verrou, ni attente d'une autre tâche ; les octets sont lus avant, par une tâche **déclarée bloquante** de la famille de service, qui passe le tampon au décodage | un worker de frame ne s'endort jamais au milieu d'un pas | `TaskFlags::BLOCKING` refusé aux pas pris par la famille de frame (`task.blocking_on_frame_worker`) |
| **possède** ses entrées et ses sorties (`'static`) ; rend le résultat par sa file de fin ; ne touche à aucun monde (la projection passe au lot de service, nœud exclusif) | aucun emprunt ne peut traverser un pas qui change de worker | le compilateur (le travail est `'static + Send`) |
| lit `is_cancelled()` entre deux pas | l'annulation coûte au plus un pas | — |

Un décodage de scène découpé en tranches d'octets (`scene.md`) qui suit ces règles est pris
par **tous** les workers quand aucun pas ne tourne, et par la famille de service seule
pendant le jeu si `task.frame_helps_background = loading_only`.

**L'écran de chargement.** Aucune étape de simulation ne tourne (une piste en pause ne lance
aucun lot, une piste immobile s'endort : `frame.md` §3.10) : tous les workers, de frame et de service, prennent
les pas de chargement ; sur la machine de mesure, douze cœurs chargent au lieu de quatre ;
sur le PC de 16 cœurs, seize au lieu d'un. Pendant le jeu, les mêmes workers prennent des pas
entre deux étapes, quand le rythme d'image leur laisse du temps.

**La mesure qui tranche** (`bench/ordonnanceur`, partie « fond », banc annoncé : il faut le
code du moteur) : une charge de chargement découpée en pas (lecture en mémoire et décodage
simulés, 500 ms de travail sur un cœur) avec `task.frame_helps_background` à `never` et à
`between_runs` ; on relève le temps total, et pendant un rythme de 120 pas et 120 images par
seconde (la cadence par défaut de `frame.md`, DEC-116), puis de 60, le retard du début de
chaque étape (p50, p99, max). Règles (préparation de la validation, DEC-223 ; DEC-130 retire
l'ancien seuil « temps de chargement divisé au moins par 2 », un seuil relatif entre deux options) :
retard du début d'étape ≤ budget du pas + 20 µs au p99 (un budget absolu) ; si le retard dépasse, le
défaut passe à `loading_only` (seulement quand aucune piste ne simule) ; si le chargement n'est pas
plus court au-delà du bruit avec l'aide des workers de frame, à `never`. **À trancher par la mesure
(TM-11, §13)** : défaut `between_runs`. Sur une machine d'un seul niveau, conçu, non mesuré
(DEC-105, point 4).

Une tâche bloquante y reste permise sur la famille de service seule (§3.10), dans la limite
des tâches bloquantes permises (règle de §3.3).

**Un pas qui panique** (accordé par l'amendement 34 point 27) : le worker survit et le travail
est rendu en faute à celui qui l'a lancé. Un travail par étapes du moteur se lit
`SteppedJobState::Failed { code: task.job_panicked }` ; un travail de commande est fermé en
échec par le registre, qui répond à l'appelant (`commandes.md` amendement 44 point 8).

### 3.14 Voies : séquenceur et limiteur, un seul mécanisme

Une **voie** (`LaneSpec { name, max_concurrent, capacity, band }`) est une file ordonnée de
tâches à charge fixe et un nombre maximal de tâches de la voie qui tournent ensemble.
`max_concurrent = 1` : un **séquenceur** (INV-5 : jamais deux à la fois) ; `n` : un
**limiteur**.

- Déposer : l'élément entre dans la file de la voie (`BoundedQueue<u64>`, capacité fixe ;
  pleine → `task.lane_full`) ; si la voie a une place libre (compteur atomique), une
  tâche de vidage est posée dans la bande de la voie.
- Vider : la tâche de vidage exécute les éléments **dans l'ordre de dépôt**, l'un après
  l'autre, puis rend sa place en revérifiant la file (aucun élément n'est oublié).
- **Prérequis** : un élément peut porter un `RunTicket` à attendre. Si l'élément de tête
  n'a pas son prérequis, la voie **s'arrête** (elle ne double jamais un élément) et repart
  quand le prérequis finit. L'ordre est donc toujours l'ordre de dépôt, prérequis compris
  (EX-16 ; `CL-12` dépassé), au prix d'un blocage en tête documenté.
- Aucune allocation par élément (`TSK-F20` et la file du limiteur de la spec dépassés).

### 3.15 Suivre le matériel en marche (DEC-105, point 3)

**Par défaut, en mode `auto`, les deux familles suivent la topologie** : quand ce que le
processus a le droit d'utiliser change, la règle de §3.3 est rejouée et les familles
grandissent ou rétrécissent, sans redémarrer. Ce n'est pas une option conditionnée par une
mesure ; la mesure (`prep-ordonnanceur` E) ne décide que de la façon d'apprendre le
changement et de sa cadence.

**Comment le moteur l'apprend, sans interrogation périodique (D16).**
- macOS prévient d'un changement de mode d'énergie et d'état thermique par deux
  notifications (`NSProcessInfoPowerStateDidChangeNotification`,
  `NSProcessInfoThermalStateDidChangeNotification`). Recherche du 2026-11-17 (DEC-083) :
  `objc2-foundation` 0.3.2 offre les deux noms, mais les deux façons de s'y abonner
  (`addObserverForName_object_queue_usingBlock`, `addObserver_selector_name_object`) sont
  des fonctions `unsafe` (lu dans son source) ; aucune bibliothèque à interface sûre
  trouvée (registre de Cargo, recherche sur le web : seules des liaisons de bas niveau). Le
  moteur ne s'y abonne donc pas en P1, et ne demande pas de crate-frontière pour cela (§10).
- À la place, la **relecture est une tâche de service** (à charge fixe, bande `Service`) que
  le conducteur pose à un cycle qui a lieu de toute façon (le retour d'un lot), au plus une
  fois par `task.topology.reread_interval_ms` (défaut 2 000 ms, mesuré par
  `prep-ordonnanceur` partie E, §3.25 point 8 : une relecture complète coûte 2,96 µs au p99,
  sous les 50 µs de la règle, d'où la cadence de 2 000 ms) ; il ne la fait
  jamais lui-même (§3.12). Aucun réveil de plus ; quand tout dort, rien n'est relu, et la
  relecture se fait au premier lot qui suit le réveil. Sous
  Linux (quota et masque, par `available_parallelism` et `gdt-cpus`) et Windows (masque),
  même chemin ; conçu, non mesuré.
- Commande : `task.topology.reread` (classe `control` : elle peut changer les nombres de workers) ; `task.topology.get` ne fait que lire.

**Ce qui se passe quand les nombres changent** (sans redémarrer, `TSK-F18` dépassé) :

| Changement | Ce qui se passe | Délai avant effet |
|------------|-----------------|-------------------|
| des workers arrivent | une tâche de service crée les threads (création hors de la frame) ; ils posent leur classe, la relisent, et volent | une frontière, plus la création d'un thread |
| des workers partent | chacun est marqué « sur le départ » : il finit **la tâche en cours** (jamais interrompue), ne prend plus rien, rend ses emprunts, laisse voler ce qui reste dans ses files (au plus ⌈log₂ k⌉ moitiés de plage par nœud en cours) et sort à son prochain repos | la fin de sa tâche en cours : rien ne la borne d'office ; le budget de lot la rend observable et nomme le nœud qui le dépasse (§3.20) |
| un worker de frame devient de service (ou l'inverse) | il repose sa classe sur lui-même à son prochain repos, et la relit | son prochain repos |

Ce qui en dérive suit seul : le nombre de lots d'un nœud se calcule à chaque exécution sur
le nombre de participants **du moment** ; les tâches bloquantes permises et le budget de pas
de fond se recalculent avec la règle. Les files et les emplacements de participants sont
réservés au démarrage pour le **maximum** (`task.max_participants`, défaut `auto` : le
maximum d'unités à vie du processus, `cores_max` de chaque niveau, plus
`task.attached_participants_max`), jamais pour les cœurs disponibles à l'instant : sinon
rien ne pourrait grandir à la sortie du mode basse consommation.

**Les faits pour les réglages** (accord avec `reglages.md` §3.6). La topologie et l'état
d'énergie sont des **faits** (`cpu.levels`, `cpu.allowed_units`, `cpu.quota`,
`cpu.available_total`, `power.low_power_mode`, `power.thermal_state`), fournis par
`t3dd_topology`. Une relecture qui change un fait le pousse au registre comme un changement ;
le registre recalcule les seuls défauts `derived(…)` qui lisent ce fait (les `task.*` de §9)
et les rend à ce design par `settings_changed`, au lot de service suivant ; la façade les
passe à `Scheduler::apply`. `task.topology.changed` est émis avec les faits changés. Un fait
qui bat (mode d'énergie qui va et vient) est lissé par `reglages.md` (`0ccf7b2`, §3.6), pas
ici, avec la même règle des deux côtés : **une baisse de moyens s'applique tout de suite**
(des workers sont retirés au lot de service suivant), **seule une hausse attend**
`setting.fact_settle_ms` avant d'ajouter des workers. Le moteur ne garde donc jamais plus de
workers que la machine ne lui en laisse, et ne recrée pas de threads à chaque battement.

### 3.16 Le contrat de l'arène de tâche (`core.md` §6.1), honoré

| Niveau | Ce que fait ce design | Coût |
|--------|-----------------------|------|
| (a) une arène de tâche | chaque participant (worker, ou thread attaché qui participe) possède son `WorkerArena` dans sa boucle ; à chaque tâche, il lit le numéro d'étape (`stage_epoch`, une lecture atomique) ; s'il a changé, il appelle `end_stage` (accès exclusif, aucune tâche en cours) ; puis il prête `TaskScratch<'t>` à la tâche par `TaskContext::scratch()`. C'est la forme A de l'essai de `core.md`, refaite dans l'essai de §3.8 | une lecture atomique par tâche ; aucun verrou ; aucune opération atomique par allocation |
| (b) partage entre les tâches d'une étape | **non offert** : pas de portée (§3.8) | — |
| demande de vidage (`trim_requested_epoch`) | lue une fois par étape, à la remise à zéro | une lecture par étape |

Un thread dédié n'a pas d'arène : il n'exécute pas de tâche.

### 3.17 Compteurs, durées, profilage, sonde

- **Compteurs de base** (toujours compilés) par participant, sur sa propre ligne de 128
  octets, écrits par lui seul avec des écritures relâchées simples (lecture puis
  écriture, aucune opération de lecture-modification-écriture) : tâches exécutées par
  bande, vols réussis et ratés, recherches vides, sommeils, réveils reçus, temps de
  rotation, débordements, attentes bloquantes. Coût visé : moins de 1 ns par tâche
  `[à mesurer : banc annoncé]` ; coupables (`task.counters`).
- **Durée par nœud** (deux lectures d'horloge par lot) : `task.node_timing`, allumée en
  développement, coupée dans un jeu livré ; elle sert l'attribution du coût par système
  (EX-9 de `core-boucle-de-frame.md`) et `task.graph.get`.
- **Profileur** (build instrumenté seulement, DEC-093) : chaque participant nomme son
  thread (`t3dd_profiling`), chaque tâche ouvre une zone au nom de son nœud ou de sa
  `TaskKind`. Coût nul sans la feature (`t3dd_profiling`, P0). Les threads du client du
  profileur restent hors de l'ordonnanceur et ses verrous restent admis, dans ce seul
  build ; aucun chiffre publié n'en vient.
- **Sonde d'allocation par tâche** (`core.md` §12) : feature `allocation-probe` de
  `t3dd_tasks`, compilée seulement dans le binaire de test de C-2. La boucle exécute
  chaque tâche de frame dans une portée de comptage par thread (`allocation-counter`,
  `core.md` §10) et note, dans une table fixe, le nom de chaque tâche qui a alloué et
  combien. Sans la feature, rien n'est compilé.

### 3.18 Mêmes résultats à 1, 2 ou 8 workers : le contrat de `WorkerLocal` et des sorties rangées

Ce qu'un participant accumule dépend de qui a volé quoi, et le découpage en lots dépend du
nombre de participants. `frame.md` promet un rejeu exact, `ecs.md` le même monde à 1 et à 8
workers : d'où trois règles, écrites dans la documentation de chaque type.

| Ce qu'on veut produire | Par quoi | Ce qui est stable |
|------------------------|----------|-------------------|
| une réduction **exactement** commutative et associative : somme, minimum, maximum d'**entiers** ; ou, et, ou exclusif de bits ; compte ; minimum d'un couple (valeur, rang de bloc) pour départager les égalités | `WorkerLocal<T>` : une cellule par participant, réduite par un nœud suivant (exclusif, ou un nœud de réduction) | le résultat, quel que soit le nombre de participants et l'ordre (l'arithmétique entière est exacte) |
| tout le reste : somme de **flottants**, liste ordonnée, premier trouvé, tampon de sortie | **sortie rangée par bloc** (`BlockOutput<T>`) : une case par bloc du plan (le plan rend `k` blocs, la sortie a `k` cases), écrite par le lot qui traite ce bloc ; le nœud suivant parcourt les cases **dans l'ordre des blocs** | le résultat : les blocs ne dépendent pas du nombre de participants ; seul le regroupement des blocs en lots en dépend, et il ne change pas l'ordre de lecture |
| ce qui ne doit pas dépendre de l'exécution du tout (changements différés) | la clé d'ordre de `ecs.md` : rang du nœud, rang du bloc, rang dans la tâche | l'ordre d'application |

Ce que `WorkerLocal<T>` n'a **pas** le droit de porter : un flottant qu'on additionne, une
liste dont l'ordre compte, quoi que ce soit dont le nœud suivant lirait l'ordre des cellules.
Le type ne peut pas l'interdire au compilateur ; il le documente, le relecteur le vérifie,
et le test suivant l'attrape :

**Test « mêmes résultats »** (§12) : un graphe de trois systèmes qui produisent une
réduction entière par `WorkerLocal`, une somme de flottants par `BlockOutput` et des
changements différés ; joué à 1, 2, 3, 8, 64 et 256 participants forcés, et avec
`task.test.shuffle_seed` sur dix graines : l'empreinte du résultat est identique au bit
près dans tous les cas. Une réduction de flottants faite par erreur dans un `WorkerLocal`
fait échouer le test d'au moins une graine (exemple fautif gardé dans les tests).

**`BlockOutput<T>` : qui le construit, qui le possède, qui le remet à zéro.** C'est un
conteneur ordinaire, sans lien avec le `Scheduler` (contrairement à `WorkerLocal`, qui compte
les participants) : **n'importe qui le construit** (`BlockOutput::with_capacity(cases)`, hors
d'une frame : il alloue), et **celui qui le tient le possède** — un nœud depuis sa
construction, ou le monde, qui le range dans son stockage partagé pour que d'autres nœuds le lisent
(la sortie d'un `DeferredWriter`, lue par les nœuds d'application puis à la frontière du pas
suivant, `ecs.md` §3.8). Une cellule par case, à capacité gardée ; ses règles :

| Opération | Par qui, quand | Coût |
|-----------|----------------|------|
| `begin(&self, cases)` : fixe le nombre de cases de ce tour et les marque vides, **sans allocation** sous la capacité | un nœud exclusif qui précède les écrivains (barrière : aucun lot ne tourne), ou le plan du nœud écrivain ; refusé (`task.output_busy`) si une case est encore empruntée, jamais une attente | une écriture par case marquée |
| au-delà de la capacité | `begin` rend `NeedsGrowth` ; celui qui a `&mut` le fait grandir (`grow`, une allocation comptée par C-2 comme un événement hors régime, comme un archétype neuf) ; dans le stockage partagé du monde, il le garde dans une cellule qu'un nœud exclusif prend en exclusif à la barrière | une allocation, hors régime établi |
| `write(&self, block, …)` | le lot qui traite ce bloc, seul à toucher cette case | deux opérations atomiques sur la ligne de la case |
| `read_in_order(&self)` | un nœud suivant (exclusif, ou parallèle s'il ne fait que lire) | lecture des cases dans l'ordre des blocs |
| remise à zéro | le `begin` du tour suivant ; le contenu des cases garde sa capacité | — |

Rien n'est lié à une exécution : la sortie peut être écrite à un pas et lue au pas suivant,
puisque seuls les nœuds qui la tiennent y touchent, et que chaque `begin` se fait à une
barrière.

### 3.19 Les threads qui occupent un cœur sans exécuter de tâches

En P2, le thread de soumission au GPU, et en P6b le thread audio, travailleront pendant la
frame sans prendre de tâches. Avec autant de workers `Critical` que de cœurs rapides, l'un
d'eux serait délogé, et la frame attendrait son lot. Dès maintenant, tout thread attaché ou
dédié déclare, à sa création, **s'il occupe un cœur pendant la frame** (`CoreOccupancy::
DuringFrame` ou `Sleeping`, champ de `DedicatedSpec` et de `attach_current_thread`), et la
règle de §3.3 le retire des unités disponibles pour la famille de frame (`occ`). Exemple de
la table : 8 + 4 avec un thread de soumission occupant → 7 workers de frame. Le thread qui se
déclare `Sleeping` (le point d'entrée de `commandes.md`, le conducteur de `frame.md`) n'est
pas compté. La déclaration est lisible par `task.thread.list` ; une déclaration fausse se
voit sur le banc de l'étape concernée (temps de frame avec et sans le thread), pas par une
lecture en marche (lire le temps de processeur d'un thread demande un appel au système
qu'aucune dépendance retenue n'offre aujourd'hui). P2 et P6b n'ont donc pas à amender ce
design : ils déclarent.

### 3.20 Le budget d'un lot : rendre la borne observable

« Le retard d'une tâche urgente est borné par la durée d'un lot » ne vaut que si la durée
d'un lot est connue. Rien ne la borne d'office : c'est le système qui la fait. Ce design la
rend **observable et pilotable** :

- `task.batch_budget_fraction` (défaut un seizième **de la période d'image visée**, que le
  conducteur donne par `set_target_frame_period`, comme le pas de fond) : la durée qu'un lot
  ne devrait pas dépasser, une fraction de la cadence et jamais une durée fixe (0,52 ms à 120
  images par seconde, ou sans écran à 120 pas par seconde, la cadence par défaut de
  `frame.md`, DEC-116 ; 1,04 ms à 60) ;
- le découpage s'en sert : le plan d'un nœud peut donner son nombre de lignes (`WorkPlan {
  blocks, rows }`) ; avec le **coût par ligne appris** pour ce nœud (ci-dessous), le nombre
  de blocs par lot est réduit pour tenir le budget ; sans estimation, il reste celui de §3.7 ;
- chaque lot qui dépasse le budget est compté par nœud (`task.graph.get` : dépassements,
  durée la plus longue), et émet `task.batch_overran` avec le nom du nœud, la durée et le
  budget, au plus une fois par nœud et par `task.overflow_report_interval_ms` ;
- la mesure se fait avec les deux lectures d'horloge de `task.node_timing` : quand ce
  réglage est coupé (jeu livré), les dépassements ne sont pas vus, et `task.status` le dit.

La borne d'une tâche urgente devient : **au plus le budget de lot, et chaque fois qu'elle ne
tient pas, le nœud fautif est nommé**. Même règle pour les pas de fond (§3.13 :
`task.step_overran`).

**Le coût par ligne appris, et la règle « réveiller ou garder pour soi »** (réponse à
`ecs.md` `15dd586`, qui a retiré son seuil `ecs.apply.parallel_min_moves` : un nœud de
magasin rend `WorkPlan { blocks: 1, rows: Some(déplacements) }`, et c'est l'ordonnanceur,
seul à découper, qui décide).

- **Apprendre.** Pour chaque nœud, l'ordonnanceur garde le coût d'une ligne : une moyenne
  glissante (poids `task.cost_learning_weight`, défaut 1/8) de la durée d'un lot divisée
  par ses lignes. Avec `task.node_timing` allumé, chaque lot est relevé ; coupé (jeu livré),
  un lot sur `task.cost_sample_period` (défaut 64) l'est, soit deux lectures d'horloge pour
  64 lots. Le coût appris se lit par `task.graph.get`. Il suit la machine où l'on tourne,
  par construction : aucun seuil n'y est supposé (DEC-105).
- **Décider.** Quand une fin de nœud rend prêts des nœuds qui ont du travail (étape 2 de
  §3.7), le worker en garde le premier dans son emplacement de suite ; pour les suivants, il
  calcule leur coût estimé (lignes × coût par ligne appris). Si la somme reste sous
  `task.wake_worth_ratio` fois le coût d'un réveil **étalonné sur cette machine** (§3.9 ;
  défaut 2 : un réveil ne vaut la peine que si le travail qu'il fait gagner dépasse ce qu'il
  coûte, aller et retour), il les pose dans sa file locale **sans réveiller personne** et les
  enchaîne lui-même ; sinon il réveille selon la politique de §3.9, et les autres volent.
  Un nœud sans estimation (pas de `rows`, ou pas encore de coût appris) compte comme « vaut
  un réveil » : c'est le comportement de §3.9, sans changement.
- **Un nœud d'un seul bloc** (`blocks: 1`, le cas d'un nœud de magasin) n'est jamais coupé ;
  la règle ne décide que de qui l'exécute. Plusieurs nœuds de magasin d'un même point
  d'application sont donc répartis quand ils sont lourds, enchaînés sur un worker quand ils
  sont légers, sur le seul critère de leur coût estimé face au réveil de la machine.
- Test : `light_nodes_stay_on_one_worker` (cent nœuds de magasin d'une ligne : aucun réveil),
  `heavy_nodes_spread` (huit nœuds de 10⁵ déplacements : au moins deux participants).
  `[à mesurer : bench/ordonnanceur, « équilibrage », pour `task.wake_worth_ratio`]`.

### 3.21 Une topologie donnée, pour les tests et les autres machines

`read_topology` est remplaçable par une topologie **donnée** :

- en test : `CpuTopology::from_description(&TopologyDescription)` construit une topologie
  depuis une description (niveaux, cœurs, fils, capacités, quota, masque), sans lire le
  système ; `plan_workers` est une fonction pure, testée sur la table de §3.3 (essai
  `rule-essai`) ;
- pour jouer une autre machine sur celle-ci : **un seul mécanisme, celui des faits donnés**
  de `reglages.md` §3.6 — `setting.facts_override` (un fichier de faits au format des
  machines synthétiques, `writer = author`, rechargement de l'hôte), `--fact` au lancement,
  `setting.fact.simulate` en marche. La façade construit alors la topologie par
  `CpuTopology::from_description` à partir des faits donnés au lieu de la lire, et les défauts
  dérivés des `task.*` suivent ces faits comme ils suivraient la machine. Ce design n'a
  **plus** de réglage `task.topology.override` : deux façons de décrire une autre machine,
  dont l'une échapperait aux défauts dérivés, seraient une source d'écart. `task.topology.get`
  dit d'où vient la topologie (`read`, `given`) ; `task.topology.plan`, en lecture seule, dit
  ce que la règle donnerait pour une description passée en argument, sans rien changer ;
- les nombres de workers se forcent aussi directement (`task.frame_workers = 64`), pour la
  suite de tests jouée à 1, 2, 3, 64 et 256 participants (exactitude, pas vitesse : sur une
  machine de 12 cœurs, 256 participants s'y partagent le temps).

### 3.22 Le multijoueur par défaut : rafales, troisième graphe, pistes des canaux (DEC-136)

Tout est pensé pour le multijoueur dès P1 ; un jeu solo peut retirer les modules du réseau et du
serveur et ne paie rien pour eux (DEC-136 et sa précision du 2026-11-18). Ce que cela demande à
l'ordonnanceur se fait **avec ce qu'il a déjà** ; cette section le dit, et ce qu'il faut tester.

**Une rafale de resimulation est une exécution ordinaire** (`frame.md` §3.15). Le lot de rafale
d'une piste qui prédit part par `run_graph_owned` sur son **graphe de resimulation**, en bande
`Urgent` (l'image suivante attend l'état corrigé, §3.6) ; son premier nœud exclusif ramène le
monde au pas visé ; le nœud final réarme le graphe n fois (`RepeatStep`, §3.7), sans repasser par
le conducteur, sur le même worker quand les pas rejoués ont peu à faire (l'enchaînement de §3.7).
Une rafale étalée sur deux lots s'arrête par `Finish` avec ses pas joués, et la suivante repart
de là. **La base de versions continue de croître** à travers une rafale, alors même que le
monde revient en arrière : les lignes remises sont marquées à des versions neuves (`ecs.md`
§3.17), jamais à d'anciennes, et aucune marque ne recule.

**Un troisième graphe par piste qui prédit.** Une piste qui prédit (rôle `predicting`, `frame.md` §3.15) a son graphe de pas, son graphe
de service et son graphe de resimulation (« deux graphes par piste », §3.7, devient « deux, et
un troisième pour une piste qui prédit »). Les trois ne tournent jamais en même temps : le monde
de la piste est dans l'entrée de l'un d'eux. Le troisième est compilé, lié et installé comme les
autres (trois temps, §3.7) : compilé hors de la frame par un travail de fond ; **lié et installé
par S6** du lot de service, comme le graphe de pas (aucune rafale n'est alors en vol), ou **lié
par S2** pour une piste qui naît `predicting`, et installé par le conducteur au retour du lot,
avec ses deux autres graphes ; `frame.resim.enable` attend le point de service suivant
(`frame.md` §3.15 ; amendement du 2026-11-19) ; la table des graphes grandit par segments, rien de
neuf. Une piste qui ne prédit pas n'en a pas : un jeu solo, un serveur et une piste d'autorité
n'en paient rien.

**La marche liée de pistes appariées** (`frame.md` §3.15) se règle **dans le conducteur, dans les
deux sens**, pas dans l'ordonnanceur : avant chaque lot de pas de l'une ou l'autre piste, le
crochet de la paire dit combien de pas lancer, ou « pas encore ». L'autorité ne joue que des pas
que le miroir a finis ; le miroir ne prend jamais plus de 2 × `frame.sim.max_ticks_per_job` pas
d'avance ; une piste qui attend est redemandée à la fin de chaque lot de pas de l'autre, et
`frame.md` §3.15 montre que les deux ne peuvent pas attendre ensemble. L'ordonnanceur ne voit
que des lots ordinaires, lancés par `run_graph_owned` quand le conducteur les décide ; il n'a
ni attente entre lots à tenir ni `run_graph_after` à armer pour cela. Les actions copiées d'un
miroir vers son autorité passent par la `PairQueue` de `commandes.md` §3.16 : une voie
`SpscRing` (`core.md`) par commande de jeu, un seul producteur (le nœud 1 du miroir) et un seul
consommateur (le nœud 1 de l'autorité), sans verrou, sur des workers qui peuvent être
différents ; la règle (a) garantit que le consommateur ne lit un pas qu'après que le producteur
l'a fini. Rien à tenir pour l'ordonnanceur, et c'est voulu : la règle tient en un seul endroit.

**Beaucoup de pistes : les canaux d'un serveur** (P9b, plusieurs mondes par processus). Chaque
piste a au plus un lot en vol ; le conducteur lance les lots dans l'ordre de leurs échéances
(`frame.md` §3.5) ; dans une bande, leurs tâches se volent comme les autres. Aucune piste n'en
affame une autre : un lot est borné (`frame.sim.max_ticks_per_job` pas), et un worker libre prend
la plus ancienne moitié de plage disponible, d'où qu'elle vienne (§3.6). Ce que ce design donne
de plus à P9b : la durée par nœud (§3.17) se lit par graphe, donc **par piste et par canal**
(`task.graph.get`). Cible, à mesurer : 64 pistes d'un petit monde à 120 pas par seconde, retard
p99 de chaque piste sur son échéance au plus un pas nominal tant que la charge totale reste sous
80 % des workers `[à mesurer : bench/ordonnanceur, partie « canaux »]`.

**Les travaux du réseau hors de la frame** (P9). Le transport tourne sur des **threads dédiés**
(`spawn_dedicated`, §3.11), classe `Economy` ou `Normal` selon sa mesure, reliés à la frontière
de chaque piste par des files bornées sans verrou (`BoundedQueue` de `core.md`), réveillés comme
le point d'entrée de `commandes.md` (`OutboundWaker`) : la même forme que `t3dd_link`, rien à
ajouter ici. Le travail « que dire à qui » est un nœud parallèle par destinataire, qui lit le
monde sans l'écrire et range ses sorties dans un `BlockOutput` (§3.18). Le simulateur de
conditions réseau de P9 est un décorateur du transport, sur le même thread.

**L'ordre reste indépendant des workers** pour tout ce qui entre dans le monde (§3.18) : il vaut
dans le graphe de resimulation comme dans le graphe du pas.

