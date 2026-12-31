# ordonnanceur — 3.8 Le monde pendant une étape : une seule forme pour les trois designs … 3.22 Le multijoueur par défaut : rafales, troisième graphe, pistes des canaux (DEC-136) (partie 1/2)
Index : [ordonnanceur.md](001-ordonnanceur-sommaire-et-validation.md)

### 3.8 Le monde pendant une étape : une seule forme pour les trois designs

**Le trou que la seconde passe ferme.** Un lot de simulation (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.6) joue n pas ;
chaque pas a des sections qui exigent l'accès exclusif au monde (frontière de commandes,
horloge, plan d'application, table des entités, bilan), écrites « un thread, `&mut World` »
par `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` ; les systèmes, eux, tournent en parallèle sur les workers. La première passe
ne donnait aux tâches qu'un accès partagé à l'entrée, sans dire comment une section
exclusive obtient `&mut`.

**La forme commune** (direction R1 de l'agent qui conduit le chantier, essayée et retenue) :

| Question | Réponse |
|----------|---------|
| Qui possède le monde entre deux lots ? | le **conducteur** (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`) : la valeur `World` de `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`, qui tient la possession partagée de son stockage |
| Comment part-il ? | **déplacé** dans l'emplacement de l'exécution : `run_graph_owned(slot, band, version_base, input, port)`, où `input` est une `Box` (pour un pas : le monde, la file de commandes datées, l'emplacement de frame ; pour un lot de service : les mondes des pistes rentrées, les modules prêtés, le registre) et `port` l'identifiant d'un port inscrit une fois (ci-dessous) ; déplacer une boîte copie un pointeur, rien n'est alloué. Le conducteur ne peut plus y toucher : c'est le compilateur qui le dit (essai : E0382) |
| Comment les systèmes parallèles atteignent-ils le stockage ? | **pas par l'entrée** : chaque nœud parallèle tient une **part de stockage** (`StorageShare` de `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.9 : opaque, sans `Clone`), reçue **une fois, à la liaison du graphe** (temps 2 de §3.7 : `CompiledGraph::bind`, par S6 ou S2, dans le lot de service, donc hors d'un pas) ; avant la liaison, le nœud a une place vide, et un graphe non lié n'est jamais installé ; il emprunte ses blocs par des emprunts contrôlés qui n'attendent jamais. **Aucune opération atomique par tâche sur l'entrée** |
| Comment une section exclusive obtient-elle `&mut World` ? | c'est un **nœud exclusif** : sa tâche emprunte l'entrée en exclusif (une prise et un rendu atomiques) ; l'emprunt est libre par construction, puisque le nœud est une barrière et que les nœuds parallèles ne touchent pas l'entrée |
| Et s'il la trouve prise ? | c'est un défaut de construction du graphe (deux nœuds exclusifs concurrents, ou un lecteur partagé de l'entrée oublié) : la tâche ne fait rien, l'exécution finit en `RunOutcome::Failed { node }` avec le nom du nœud, et **l'entrée revient quand même** au conducteur. Jamais d'attente, jamais de blocage (essai : faute nommée, monde rendu) ; la compilation refuse déjà le cas des deux nœuds exclusifs non ordonnés |
| Comment revient-il ? | à la fin de l'exécution (ou à sa fin anticipée, §3.7), aucune tâche n'est en vol et personne ne tient l'entrée : le dernier nœud la dépose **aussitôt** dans le port de fin (`CompletionPort` de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`), avec le bilan (`RunReport`) |
| Qui referme ce que l'entrée laisse ouvert, quand l'exécution finit avant son bilan (`Ended`, `Failed`) ? | **pas ce design** : il ne connaît pas le sens de l'entrée. L'exécution finit sans bilan du propriétaire ; l'état que l'entrée porte (pour un pas : le monde « dans un pas », `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.9) est refermé par **le propriétaire de l'entrée, dans son port de fin** : `CompletionPort::finish` est appelé sur le worker qui finit l'exécution, jamais chez le conducteur, et reçoit l'issue. Pour un pas, `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.7 le tient : une pause est décidée par le nœud 1 **avant** qu'il ouvre le pas, donc `Ended` ne laisse rien d'ouvert ; sur `Failed`, son port appelle `World::abandon_step` avant de déposer le monde, qui revient donc toujours au conducteur hors d'un pas (amendement du 2026-11-19) |
| Qui tient le port ? | **l'ordonnanceur, en possession partagée**, inscrit **une fois** : `Scheduler::register_port(Arc<dyn CompletionPort>) -> PortId`, au démarrage du conducteur, hors de toute frame ; chaque exécution ne porte que le `PortId` (un indice dans une table fixe de `task.ports.max` entrées, réservée au démarrage ; pleine : `task.port_table_full`, à l'inscription, hors de toute frame). Une référence `&'static` demanderait une donnée statique (un seul moteur par processus) ou une fuite volontaire, interdite (`07-conventions-rust.md`) : refusée (accord avec `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §13, point 1). Le compte de l'`Arc` ne bouge qu'à l'inscription et au retrait du port, jamais dans une frame. C'est la même lecture de la règle sur `Arc` que pour le stockage partagé du monde (ci-dessous) |
| Comment le conducteur retrouve-t-il l'accès exclusif au stockage, à la frontière ? | `World` en `&mut` : ses méthodes prennent chaque magasin en exclusif (une opération atomique par magasin, sans attente : rien ne tourne) ; si un nœud tournait encore, la prise échouerait (`EcsError::Busy` de `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`) : un défaut d'ordonnancement nommé, jamais une course |
| Combien de pas par lot ? | le nœud de bilan réarme le graphe (§3.7) : n pas sans repasser par le conducteur |

**Un pas, dans cette forme** (proposé ici, **confirmé et complété** par `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.7, le
tour d'accord le tranche) : frontière et horloge ▪ → lectures de la frontière → systèmes
→ plan d'application ▪ → un nœud par magasin → entités et journal ▪ → phase `react` et son
point d'application ▪ → publication → bilan ▪, qui réarme, rend, ou — à la frontière, quand
une pause s'applique — finit l'exécution (▪ : nœud exclusif ; au moins six par pas — 1, 4, 6, 8a, 8b, 10 —, enchaînés sur un
même worker quand rien de parallèle ne les sépare, §3.7). `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` fournit le gabarit et
ses nœuds 1, 2, 9 et 10, `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` les nœuds de systèmes et la fabrique des nœuds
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
ou tiennent eux-mêmes, depuis leur construction, ce qu'ils lisent. Accord de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`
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
comptés (D1). Ici, il y a **une** possession partagée du stockage par monde (dans `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`, elle ne sort de `t3dd_ecs` que sous la forme d'une `StorageShare` opaque, sans `Clone`, comptée par `world.status`), créée
avec le monde et tenue par l'infrastructure (la valeur `World` et les nœuds de systèmes
compilés), et une par graphe compilé (tenue par l'emplacement du graphe et, une fois par
installation, par le cache de chaque participant : §3.7) : aucune entité, aucun composant,
aucune donnée de jeu ne tient un `Arc` ; leurs comptes ne bougent qu'à la création d'un
monde, à la compilation, à l'installation et au retrait d'un graphe, **jamais en régime
établi** (test `graph_count_steady` : compte inchangé pendant 1 000 frames sans
installation). C'est la même lecture que `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`
§3.9 ; la conformité en juge.

**Ce que Rust sûr refuse, et ce que cela décide** (essais de la première passe, toujours
valables) : remettre à des workers persistants un nœud qui emprunte une donnée locale est
refusé (E0597) ; une portée à nous, qui le permettrait, ne s'écrit qu'avec `unsafe`, que
DEC-083 n'admet pas puisque cette forme existe ; `rayon-core`, qui offre une portée, est
écarté pour ses verrous et ses allocations (§10). Le contrat de l'arène de `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §6.1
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
   `task.spin_calibration.round_trips` fois (défaut 200 ; `park`/`unpark`). Avant chaque
   réveil, le thread à réveiller dort `task.spin_calibration.rest_us` (défaut 50 µs), et la
   mesure va du réveil donné à l'instant où il voit son travail ; à 0, la mesure est l'aller et
   retour à chaud (mesures et choix : §3.25 point 5). Le thread qui réveille compte ce repos en cédant
   le cœur, au démarrage et hors image seulement. Ce sont deux workers de frame, ou, quand la règle n'en donne qu'un (une ou deux unités,
   petit conteneur, machine virtuelle à deux processeurs), le worker de frame et le worker
   de service, qui existe toujours (§3.3) ; si la machine n'a qu'une unité, les deux se
   partagent le cœur et l'étalonnage mesure ce partage, ce qui est le coût réel d'un réveil
   sur cette machine. La rotation vaut `task.spin_before_sleep_ratio.frame` fois la
   médiane d'un réveil (défaut 1), plafonnée à `task.spin_before_sleep_max_fraction` de la
   période d'image visée (défaut 1/256 : 33 µs à 120 images par seconde, ce que donne aussi un
   hôte sans écran à la cadence de simulation par défaut de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`, DEC-116 ; 65 µs à 60) : ni
   l'une ni l'autre n'est une durée fixe. Si la dispersion est trop forte (p90 au-delà de
   `task.spin_calibration.max_dispersion` fois la médiane, ou médiane au-delà de ce même nombre
   de fois le centile de repli, défaut 4 : machine chargée,
   virtualisée), la médiane est remplacée par le centile
   `task.spin_calibration.fallback_percentile` (défaut 10 : le réveil quand rien ne le
   gêne) et `task.status` le signale ; ces trois défauts sont **mesurés** par
   `prep-ordonnanceur` B4 (§3.25 point 5, commit mesuré `51bdf39`) : gardés par le repli,
   l'étalonnage mesurant 1,17 µs (un aller et retour à chaud) là où B1 mesure 7,5 µs pour le
   réveil d'un thread endormi depuis 50 µs. **La règle de décision est celle de §3.25 point 5,
   et elle seule** (DEC-130) : la méthode la plus proche de B1 au-delà du bruit l'emporte, dans
   le bruit l'étalonnage à chaud reste ; seule la borne de 20 ms de durée reste absolue. La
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
   du processeur dans une image.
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

**Un réveil de plus, jamais un de moins** (demande 383). Un chercheur peut trouver la tâche et rendre son compte entre le
dépôt et la lecture des chercheurs par celui qui pose. Celui qui pose ne lit alors aucun chercheur : il réveille un
dormeur, en plus de celui que la chaîne réveille. Ce dormeur ne trouve rien et se rendort. Se taire dans ce cas pourrait
perdre un réveil. Essais : `a_keeper_counted_when_it_finds_work_hands_nothing_over` (la lecture avant la prise : un seul
réveil), `a_post_that_looks_after_the_find_wakes_one_more` (la lecture après : deux). La partie 004 compte « un seul
réveil » pour un lot de pas vides : ce compte vaut hors de ce cas rare.

**Réveiller tout le monde, chacun une fois** (demande 140). Un changement de classe ou de placement, une mesure de
tous les cœurs et l'arrêt réveillent chaque dormeur des deux familles une seule fois. Celui qui réveille écrit le
changement, passe une barrière, puis parcourt le masque des dormeurs une fois. Un worker qui s'endort derrière ce
parcours lit le changement dans la dernière vérification de son sommeil, après sa propre barrière : la classe et le
placement en font partie. Coût : deux lectures par sommeil, rien par tâche. Un bit déjà pris par un autre rend le compte
des chercheurs par la règle de celui qui part, donc un réveil laissé à ce compte est transmis. Essais :
`a_change_of_class_or_placement_wakes_each_worker_once`,
`a_worker_about_to_sleep_takes_the_class_changed_meanwhile`, `wake_protocol_targeted_wake_all_passes_a_wake_on`,
`wake_protocol_targeted_wake_all_leaves_no_change_unseen`.

**Réveil d'avance.** Le conducteur peut appeler `prewake(n)` un peu avant le début d'une frame
(`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` connaît l'échéance) : n workers sortent du sommeil et tournent pendant leur
rotation, prêts quand les racines arrivent. Sans appel, rien ne change. Délai : la
rotation étalonnée (accord de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §13, point 9).

**Le gardien du temps.** Les minuteurs de service (§3.12) n'ont pas de thread à eux : le
dernier worker de service qui s'endort, s'il reste un minuteur armé, dort avec une
échéance (`park_timeout`) jusqu'au plus proche ; armer un minuteur plus proche le réveille
pour qu'il recalcule. **Sans minuteur armé, tous les workers dorment sans échéance : zéro
réveil par seconde.**

**Sans worker d'une famille, la boucle qui joue ce travail dort parmi les dormeurs de cette famille** (demande 161 et demande 166 ;
`LoopPlayer::falls_asleep`, API : [`009`](009-ordonnanceur-api-publique.md)). C'est le protocole d'un worker : elle pose son bit
dans chaque famille sans worker, passe une seule barrière, puis regarde une dernière fois s'il reste du travail de l'une
d'elles. S'il en reste, elle joue au lieu de dormir. Celui qui pose une tâche d'une de ces familles, ou un minuteur sans
worker de service, prend son bit et la réveille par le réveil de sa propre attente. À son réveil, elle retire ses bits et rend
le compte de chercheur de chaque famille où un autre l'a pris. Trois règles la distinguent d'un worker :

- Elle ne prend pas le rôle de gardien du temps. Elle lit l'échéance après avoir posé son bit, et dort jusqu'à elle au plus.
- Un fil attaché qui gardait le temps pendant son attente, ou qu'une échéance vient de réveiller, puis joue ou finit son
  attente, passe l'échéance à un dormeur du service. Une échéance plus proche posée entre-temps n'avait été dite qu'à lui.
  Le dernier worker de service fait de même quand il part, et aussi quand il prend une tâche avant de partir.
- Une tâche d'une famille qui a des workers ne la réveille pas : ils la jouent. `task.service_helps_frame` vaut « non » tant
  qu'il n'y a aucun worker de service : il ne la fait pas réveiller par une tâche de frame. De même, une étape de fond
  confiée à la famille Frame va au service quand il n'y a aucun worker de frame : ni son post, ni la fin de la dernière
  course ne réveille la boucle (demande 216, `a_loop_asleep_is_not_woken_for_a_step_it_does_not_take`).

Le réglage qui retire le dernier worker d'une famille réveille chaque boucle, une fois les comptes écrits : une boucle endormie
sur les comptes d'avant les relit. Avec un worker dans chaque famille, rien ne s'ajoute au post d'une tâche. Preuves : quatre scénarios
du modèle `loom` (`wake_protocol_targeted_a_loop_misses_no_post_nor_deadline`,
`wake_protocol_targeted_a_loop_of_two_families_misses_no_post`,
`wake_protocol_targeted_a_keeper_hands_the_time_to_the_loop`,
`wake_protocol_targeted_a_participant_woken_for_a_deadline_passes_it_on`) ; essais `a_loop_asleep_is_woken_by_each_family_without_a_worker`,
`a_loop_asleep_beside_workers_is_among_no_sleeper`,
`a_loop_asleep_follows_the_deadline_of_the_timers`, `the_last_worker_of_service_passes_the_time_to_the_loop`,
`the_last_worker_that_takes_work_hands_the_time_to_an_attached_sleeper` et
`a_wait_that_ends_as_a_deadline_wakes_it_passes_the_deadline_on` (`t3dd_tasks`). La boucle réveillée au départ du dernier
worker : `the_workers_of_service_taken_away_in_a_sleep_wake_the_loop` (`t3dd_frame`).

**Au repos, avec les modules par défaut, ce n'est pas zéro, et le design le dit.** Les
réveils au repos sont exactement ceux des minuteurs que les modules actifs déclarent. Dans
la composition par défaut de P1, il n'en reste qu'un : la lecture de la pression mémoire de
`001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` (§6.4), dont l'intervalle double au repos jusqu'à
`memory.pressure.idle_poll_max_ms` (10 s) : **0,1 réveil par seconde**. Le journal n'a plus
de minuteur : l'écrivain qui remplit un anneau vide réveille le conducteur, seulement quand
la boucle est au repos (« réveil armé », `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.5). C'est ce que `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` retient
pour C-5 (≤ 1 réveil par seconde pour tout le processus, 0,1 attendu du socle). Le test
« repos » se joue dans cette composition : seuil = la somme des cadences déclarées par les
minuteurs armés, lue par `task.timer.list`.

### 3.10 Attendre

| Qui attend | Comment | Coût |
|------------|---------|------|
| un thread attaché de rôle **`Participant`** (la façade au démarrage, un test, un outil) attend une exécution | **coopératif** : il exécute des tâches de son graphe (et des bandes qu'il sert) ; plus rien à faire et l'exécution pas finie : rotation de sa famille, puis `park` ; le dernier nœud fini l'`unpark` | aucune attente si son graphe a du travail ; un réveil par étape au plus |
| le **conducteur** de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` | il n'attend pas : la fin de l'étape arrive par son port de fin avec l'entrée possédée (§3.8) ; il dort dans son propre réveil | aucun |
| un thread attaché qui ne participe pas (thread principal) | il demande `is_done(ticket)` à chaque tour de sa boucle, ou attend avec `wait`, qui vide sa boîte de réception pendant l'attente | — |
| un thread extérieur (point d'entrée, outil) | `wait` bloquant, compté (`blocking_waits`) | un `park` |
| une **tâche**, quelle qu'elle soit et quel que soit le fil qui la joue (l'ancien texte `032-la-conformite-du-lot-p1-tasks-ecarts-controle` (archive)) : de la réserve, d'un graphe, un pas d'un travail, le vidage d'une voie, **un rappel de minuteur** (joué par un worker, ou par le gardien du temps sur un fil attaché), **une tâche d'amorçage** (jouée par un worker, ou par un fil attaché à son attache et à l'entrée de `wait_for` et de `pump`) | **refusé** : `task.wait_inside_task`, rendu tout de suite (EX-9) ; on déclare une dépendance, un enfant ou un jalon à la place. **L'attache aussi** : `attach_current_thread` demandé depuis une tâche est refusé de même, avant toute prise et quel que soit le rôle (l'ancien texte `032-la-conformite-du-lot-p1-tasks-ecarts-controle` (archive)) | — |
| un **worker** hors d'une tâche | **refusé** : `task.wait_on_worker`, rendu tout de suite, pour une attente comme pour une attache. Son seul cas : le récepteur du conseil de performance (`set_perf_hint`), que le worker de service au repos appelle hors d'une tâche (l'ancien texte `032-la-conformite-du-lot-p1-tasks-ecarts-controle` (archive)) | — |
| **l'arrêt de l'ordonnanceur** (`stop`, ou la chute du dernier `Arc<Scheduler>`) demandé depuis une tâche ou sur un worker (l'ancien texte `034-deux-blocages-du-code-fusionne-confirmes-hors-de-leur-lot` (archive)) | **il n'attend aucun worker** : il écrit l'arrêt, réveille tout le monde et revient ; `StopReport::workers_left` compte chaque worker encore en place, le fil appelant compris ; un worker part ensuite par son chemin ordinaire, à son tour suivant. Il n'attend que si le fil peut attendre : le fournisseur le permet et ce fil n'est ni dans une tâche ni un worker (la règle de cette table). **Le démarrage** (`start`) suit la même règle : depuis une tâche ou sur un worker, il n'attend ni ses workers, ni l'étalonnage, ni la mesure du rapport des niveaux, qui est demandée et jouée plus tard par les workers au repos (l'ancien texte `034-deux-blocages-du-code-fusionne-confirmes-hors-de-leur-lot` (archive) point 17) | deux lectures locales au fil et une lecture atomique par autre attache du fil, à l'arrêt et au démarrage seulement |

Qui attend une tâche de la réserve qui a paniqué reçoit `task.task_panicked` ; si une tâche plus récente de la même place a paniqué avant sa lecture, `task.outcome_lost` (l'ancien texte `034-deux-blocages-du-code-fusionne-confirmes-hors-de-leur-lot` (archive) points 7 à 9) : la fin d'une tâche est un garde, quelle que soit sa sortie, et l'attente ne dure jamais au-delà.

Aucune sur-souscription, aucun thread de réserve (`TSK-R5`, CL-2, CL-3) : rien dans le
moteur n'immobilise un worker de frame. Une tâche déclarée **bloquante** (une écriture
de fichier dans un travail de fond, en P1) n'est acceptée que dans les bandes `Service`
et `Deferred` ; au plus `task.service.max_blocking` tâches bloquantes tournent en même
temps, les autres attendent leur tour dans une voie (§3.14) ; chaque attente bloquante est
comptée par thread.

### 3.11 Threads attachés, threads dédiés

**Thread attaché** (`attach_current_thread(role, occupancy)`, l'occupation d'un cœur étant déclarée : §3.19) : un thread que l'ordonnanceur n'a pas
créé mais qui possède une donnée ou une boucle — le thread principal (fenêtre et
événements en P2), le conducteur de frame (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`), plus tard le thread de soumission au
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
| `Conductor` | **non** : il soumet des exécutions, reçoit leur fin par son port, dort le reste du temps ; il n'a ni arène ni file locale | le conducteur de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.5 : « il n'est pas un worker ») |
| `Main` | seulement les tâches liées à lui (sa boîte), à chaque tour de sa boucle (`pump`) ; il ne vole pas, pour rester réactif | le thread principal (P2) |
| `Participant` | oui : il vole du travail des bandes de frame pendant qu'il attend une exécution | la façade au démarrage des modules, un test, un outil |

**Thread dédié** (`spawn_dedicated`) : un thread que l'ordonnanceur crée pour un code qui
doit bloquer dans le système (attente d'une socket : le point d'entrée de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`).
Il porte un nom (`t3dd-link-accept`…), une classe (`Economy` par défaut), une taille de
pile (réglage par rôle), son inscription au journal et au profileur. Il ne prend aucune
tâche des files. Il est listé par `task.thread.list`, borné par
`task.max_dedicated_threads`, et s'arrête par son jeton d'arrêt quand le module qui l'a
créé s'arrête. C'est la seule façon de créer un thread dans le moteur
(`07-conventions-rust.md`, « pas de thread hors de l'ordonnanceur »).

### 3.12 Tâches de service et minuteurs

- **Au point de service** d'une piste (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.8 : le moment entre deux lots de pas où
  son monde est rentré), **le conducteur ne fait que décider** ; il n'exécute rien et
  n'évalue aucun plan. Si quelque chose attend, il lance le **lot de service** de la piste :
  un `run_graph_owned` sur le second graphe de la piste (§3.7, « deux graphes par piste »),
  dont l'**entrée possédée** contient les mondes des pistes rentrées que le lot touche et les
  modules prêtés par la façade (leurs `install`, `stop`, `trim`, `settings_changed`), le
  registre des réglages quand des entrées attendent, et les commandes de portée globale. Ses
  nœuds exclusifs reçoivent tout cela en `&mut` (c'est le `ServiceContext` de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`) ;
  ses nœuds parallèles (vidage des caches, un nœud par magasin) tiennent les cellules du monde
  depuis la liaison de leur graphe, comme ceux d'un pas (§3.7, §3.8). Le lot part en bande
  `Frame`, servie par la famille de frame (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.6, « Lots ») : il tient le monde de la
  piste en `&mut`, et les pas de cette piste attendent sa fin, au plus son budget ; servi par la
  famille de service en classe `economy`, il allongerait cette attente (amendement du
  2026-11-19, qui corrige « bande `Service` »). Ses graphes et son budget sont ceux de
  `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.8 (six nœuds, S1 à S6 ; `frame.service.budget_fraction`, un quart du pas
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
  `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.8 la poste hors du lot de service, puisqu'elle n'a pas besoin d'un monde ;
  rien n'empêche de la poser comme nœud du lot quand un lot part au même cycle.
- **Tâches de service qui possèdent leurs tampons** (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §13, attente 1) : une tâche à
  charge fixe ne porte qu'un handle ; une tâche en boîte (`spawn_boxed`, bande `Service` ou
  `Deferred`) est `'static` et **possède** ce qu'elle lit et écrit (un tampon d'octets, un
  lot décodé) ; elle rend son résultat par une file de fin que son propriétaire lui donne
  (`BoundedQueue` de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, ou un `CompletionPort` à lui) et que le conducteur lit à son
  cycle. Rien n'est emprunté à une autre tâche, rien n'est attendu. Une tâche **déclarée
  bloquante** (`TaskFlags::BLOCKING` : lecture ou écriture d'un fichier en P1) suit la même
  forme ; elle n'est prise que par la famille de service, au plus
  `task.service.max_blocking` à la fois (règle de §3.3) ; au-delà, elle attend son tour dans
  la file, sans occuper de worker.
- **Annuler un travail de fond** (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §13, attente 2) : `JobHandle::cancel()` (et la
  commande `job.cancel` de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`) pose un drapeau atomique ; le travail le lit par
  `TaskContext::is_cancelled()` (une lecture relâchée) **entre deux pas**, et une tâche
  bloquante entre deux lectures. Annuler n'interrompt jamais un pas en cours ; le travail
  rend ce qu'il possède et finit par `JobStep::Done` ; un travail qui n'a pas commencé est
  retiré de sa file sans tourner. Le délai d'une annulation est donc au plus un pas (§3.13).
- **Combien de workers de service** (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §13, attente 3) : `Scheduler::worker_counts()`
  rend les nombres appliqués (frame, service, tâches bloquantes permises), et la commande
  `task.worker.list` les mêmes ; chaque changement (règle rejouée, réglage écrit) émet
  `task.workers.changed` avec les anciens nombres, les nouveaux et la cause, l'hôte au repos
  aussi : la fin de chaque application de `task.*` redemande la pompe, car celle lancée avec
  elle a pu passer avant le changement (essai `an_application_of_task_values_asks_the_pump_again`). Une valeur
  `auto` d'un autre design peut se calculer sur ces nombres ; mieux, quand c'est possible, le
  travail se découpe en morceaux indépendants du nombre de workers, que la famille prend à
  mesure. C'est ce que fait `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` : ses chargements sont des tranches d'octets, et
  `scene.load.max_concurrent` n'est **pas** `auto` : `machine = none`, défaut 2 (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §9 ;
  corrigé le 2026-11-19), puisqu'un seul chargement occupe déjà toute la machine.
- **Minuteurs** : table fixe (`task.max_timers`), chacun avec une `TaskKind`, une charge,
  une période ou une échéance. Exemple : la lecture de la pression
  (`memory.pressure.poll_interval_ms`, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`), seul minuteur armé au repos dans la
  composition par défaut (§3.9). Table pleine : `task.timer_table_full`, à l'armement, hors de
  toute frame. Un minuteur appartient à un module ; l'étape `stop`
  du module le retire. Armé ou non, il ne coûte rien sur les workers de frame.

### 3.13 Travaux de fond : toute la machine quand aucune étape ne tourne

`JobRunner` implémente le `BackgroundRunner` de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` : `spawn(JobTask)` dépose une
tâche en boîte dans la bande `Deferred` (la boîte est allouée par l'appel de la commande,
hors de la frame). Le travail reçoit un `TaskContext` qui donne `is_cancelled()`,
`publish_progress(ratio, étape)` et `should_yield()`.

**Le problème (B1).** Avec la première passe, le travail de fond n'avait que les workers de
service : un seul sur un PC de 16 cœurs d'un seul niveau ; quatre cœurs lents sur la machine
de mesure pendant qu'un écran de chargement laisse dormir les huit rapides. Le temps de
chargement a son budget (C-S2, P4).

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
donne par `Scheduler::set_target_frame_period` (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.5 : la sortie, l'écran, ou le
pas quand il n'y a pas de sortie), et le budget suit quand elle change. Sans écran, la période
est le pas de la piste principale : 8,3 ms à la cadence par défaut de 120 pas par seconde
(`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`, DEC-116), donc un pas de fond de 0,52 ms.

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
`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`, pour le décodage d'une scène, et à tout travail de fond) :

| Règle | Pourquoi | Comment le moteur le voit |
|-------|----------|---------------------------|
| écrit **en pas** (`JobTask::step`, qui rend `JobStep::Continue` ou `Done`) et **reprenable** : un curseur dans ses propres données (rang de l'objet, position dans la tranche), pas une pile d'appels à retrouver | un worker de frame doit pouvoir rendre la main au milieu d'une tranche | un travail en un seul appel n'a pas `step` : il est rangé à la famille de service |
| chaque pas s'arrête quand `TaskContext::should_yield()` le dit, et le consulte souvent : au moins à chaque objet ou à chaque millier d'octets décodés. `should_yield` est vrai quand le budget du pas est dépensé ou qu'une bande plus haute a du travail ; il coûte une lecture d'horloge et une lecture de masque `[à mesurer : bench/ordonnanceur, coûts par opération]` | c'est ce qui borne le retard d'un pas de simulation | `task.step_overran` nomme le travail qui dépasse (§3.20) ; `task.step_overruns_before_demotion` dépassements de suite le rangent à la famille de service jusqu'à sa fin, et le journal le dit |
| **aucune attente bloquante** : ni fichier, ni verrou, ni attente d'une autre tâche ; les octets sont lus avant, par une tâche **déclarée bloquante** de la famille de service, qui passe le tampon au décodage | un worker de frame ne s'endort jamais au milieu d'un pas | `TaskFlags::BLOCKING` refusé aux pas pris par la famille de frame (`task.blocking_on_frame_worker`) |
| **possède** ses entrées et ses sorties (`'static`) ; rend le résultat par sa file de fin ; ne touche à aucun monde (la projection passe au lot de service, nœud exclusif) | aucun emprunt ne peut traverser un pas qui change de worker | le compilateur (le travail est `'static + Send`) |
| lit `is_cancelled()` entre deux pas | l'annulation coûte au plus un pas | — |

Un décodage de scène découpé en tranches d'octets (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`) qui suit ces règles est pris
par **tous** les workers quand aucun pas ne tourne, et par la famille de service seule
pendant le jeu si `task.frame_helps_background = loading_only`.

**L'écran de chargement.** Aucune étape de simulation ne tourne (une piste en pause ne lance
aucun lot, une piste immobile s'endort : `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.10) : tous les workers, de frame et de service, prennent
les pas de chargement ; sur la machine de mesure, douze cœurs chargent au lieu de quatre ;
sur le PC de 16 cœurs, seize au lieu d'un. Pendant le jeu, les mêmes workers prennent des pas
entre deux étapes, quand le rythme d'image leur laisse du temps.

**La mesure qui tranche** (`bench/ordonnanceur`, partie « fond », banc annoncé : il faut le
code du moteur) : une charge de chargement découpée en pas (lecture en mémoire et décodage
simulés, 500 ms de travail sur un cœur) avec `task.frame_helps_background` à `never` et à
`between_runs` ; on relève le temps total, et pendant un rythme de 120 pas et 120 images par
seconde (la cadence par défaut de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`, DEC-116), puis de 60, le retard du début de
chaque étape (p50, p99, max). Règles (préparation de la validation, DEC-223 ; DEC-130 retire
l'ancien seuil « temps de chargement divisé au moins par 2 », un seuil relatif entre deux options) :
retard du début d'étape ≤ budget du pas + 20 µs au p99 (un budget absolu) ; si le retard dépasse, le
défaut passe à `loading_only` (seulement quand aucune piste ne simule) ; si le chargement n'est pas
plus court au-delà du bruit avec l'aide des workers de frame, à `never`. **À trancher par la mesure
(TM-11, §13)** : défaut `between_runs`. Sur une machine d'un seul niveau, conçu, non mesuré
(DEC-105, point 4).

Une tâche bloquante y reste permise sur la famille de service seule (§3.10), dans la limite
des tâches bloquantes permises (règle de §3.3).

**Un pas qui panique** (accordé par l'ancien texte `034-deux-blocages-du-code-fusionne-confirmes-hors-de-leur-lot` (archive) point 27) : le worker survit et le travail
est rendu en faute à celui qui l'a lancé. Un travail par étapes du moteur se lit
`SteppedJobState::Failed { code: task.job_panicked }` ; un travail de commande est fermé en
échec par le registre, qui répond à l'appelant (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` [`005-commandes-la-porte-unique-et-l-enveloppe.md` §3.7.3](../007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md)).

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
  (EX-16 ; `CL-12` évité), au prix d'un blocage en tête documenté.
- Aucune allocation par élément (`TSK-R20` et une file de limiteur qui alloue : évités).

