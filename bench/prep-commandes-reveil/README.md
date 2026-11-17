# Banc — prep-commandes-reveil

Banc préparatoire de P1 (`docs/regles/03-techniques-de-pointe.md`, « Mesurer avant la
porte »), banc 1 de la demande de l'architecte de `docs/design/commandes.md`
(`docs/plan/P1-bancs-preparatoires/commandes.md`, qui fait foi). Il ne mesure que des
bibliothèques tierces et des appels de la plateforme ; aucune logique du moteur, aucune
crate.

| | |
|---|---|
| **Critères couverts** | aucun critère chiffré ; choix de `commandes.md` §5 et §12 : moyen de réveil de chaque forme, forme du point d'entrée (avec `prep-commandes-socket` et `prep-commandes-compilation`), tenue sur cœurs occupés |
| **Chantier d'introduction** | P1 |
| **Commande** | **depuis un terminal au premier plan** (voir « Pièges connus »), à la racine du dépôt : `cargo run --manifest-path bench/prep-commandes-reveil/Cargo.toml --target-dir target/bench/prep-commandes-reveil --` ; sur une machine qui travaille à côté (DEC-103) : `T3DD_BENCH_ALLOW_COMPILERS=1 T3DD_BENCH_WAIT_LIMIT_SECONDS=0` devant |
| **Sortie** | `bench/resultats/P1/prep-commandes-reveil.json` ; sorties brutes (logs des deux builds, un JSON et un log par lancement, les séries fusionnées avec leurs échantillons) dans `bench/resultats/brut/prep-commandes-reveil/<date>/`, ignoré par git |
| **Durée** | estimée, pas mesurée : **environ 9 h** aux défauts de la demande (100 000 réveils à 60, 120 et 1 000 par seconde, deux charges), dont 8 h 40 de réveils cadencés ; **environ 1 h 20** avec `T3DD_PREP_REVEIL_WAKES=10000` (voir « Durée ») |

**Résultats : pas encore mesurés.** Aucun chiffre de ce banc n'est publié avant la mesure
réelle, lancée après la relecture complète du code (DEC-078).

## Question tranchée (de la demande)

Le thread de frame doit prévenir le point d'entrée qu'un résultat attend, une fois par
frontière de frame au plus, **sans verrou, sans allocation, sans attente**. Quel moyen, pour
chacune des trois formes de point d'entrée ?

## Candidates

| Id | Forme | Côté réveilleur (le thread de frame) | Côté réveillé (le point d'entrée) |
|----|-------|--------------------------------------|-----------------------------------|
| A1 | A, bibliothèque standard | `Thread::unpark` (le `Thread` est cloné une fois, avant la mesure) | `thread::park` |
| B1 | B, `mio` 1.2.5 | `mio::Waker::wake` (sous macOS, `kevent` avec `EVFILT_USER`) | `mio::Poll::poll` |
| C1 | C, `tokio` 1.54.1 | un octet écrit dans une socket d'une paire (`UnixStream::pair`), non bloquante, `WouldBlock` ignoré | l'autre bout enregistré dans `tokio` (`tokio::net::UnixStream`), attente de lisibilité, puis vidé |
| C2 | C | `tokio::sync::Notify::notify_one` | `notified().await` |
| C3 | C | `tokio::sync::mpsc` borné, `try_send` d'un jeton | `recv().await`, puis vidé |
| T | témoin | aucun réveil : le réveilleur écrit un compteur | regarde le compteur toutes les 1 ms (`thread::sleep`) |

Dans les trois candidates C, le réveillé est un runtime `current_thread` (`rt`, `net`,
`io-util`, `time`, `sync`, pilotes d'entrées-sorties et de temps allumés), qui ne crée aucun
thread. Chaque réveillé tourne dans son propre thread, dans la classe `economy`
d'`ordonnanceur.md` (celle que le design donne aux threads du point d'entrée), posée par
`gdt-cpus` avant tout autre code ; le réveilleur, dans la classe `critical` (celle du
conducteur de frame). Toutes deux sont des réglages.

## Ce que le banc mesure, face à la demande

| La demande | Ce que fait le banc |
|------------|---------------------|
| côté réveilleur : durée de l'appel (p50, p99, max, en ns) | l'horloge lue juste avant et juste après l'appel, à chaque réveil cadencé (`call_ns`) ; aussi q1, q3, 99,9e centile |
| côté réveilleur : allocations par appel | dans un **build à part** qui compte les allocations (`stats_alloc` 0.1.10 devant l'allocateur du système) : allocations de **tout le processus** pendant les réveils chronométrés (l'échauffement exclu, le réveillé déjà en place), à `T3DD_PREP_REVEIL_ALLOC_RATE` réveils par seconde, et pendant la série de contention. Le compte est global : il borne ce que fait l'appel côté réveilleur (le réveillé est compris) ; zéro le prouve nul |
| côté réveilleur : un verrou est-il pris (lecture du source de la version épinglée + contention à 8 réveilleurs) | lecture du source, écrite dans le résultat (`rules.candidates[].lock`) et ci-dessous ; série de contention : 8 threads réveilleurs (classe du réveilleur) appellent la candidate en même temps, sans pause, sur un seul réveillé, durée de chaque appel (p50, p99, max). T n'a pas de série de contention : son « appel » n'est qu'une écriture |
| latence du réveil à l'exécution de la tâche réveillée (p50, p99, en µs), 100 000 réveils, à 60, 120 et 1 000 réveils par seconde | oui (`latency_ns`, en ns) : du début de l'appel du réveilleur au retour du réveillé de son attente, l'horloge lue en premier ; 100 000 réveils par candidate, cadence et charge, répartis sur les lancements |
| variante « cœurs saturés » : threads de charge (autant que de cœurs logiques lus sur la machine, priorité normale, boucle de calcul sans mémoire partagée), point d'entrée en classe `economy` : latence p50, p99, max | oui, même mesure (les trois cadences), threads de charge dans le même processus, classe par défaut (aucune n'est posée : c'est la « priorité normale ») |
| coût au repos : CPU du point d'entrée sans travail pendant 60 s, et nombre de threads de chaque forme | chaque forme du serveur d'écho de `bench/prep-commandes-common/echo/` seule dans un processus (classe `economy`), sur une socket de domaine Unix, avec 0 puis 2 clients connectés (un aller-retour chacun, puis plus rien) ; T, un thread qui regarde le compteur toutes les 1 ms. Après 5 s, le temps CPU du processus sur 60 s (`getrusage`) et ses threads (`ps -M`, thread principal compris : A attend 1 + accueil + écrivain + un lecteur par connexion ; B et C, 1 + 1 ; le runtime ne doit créer aucun thread de blocage). Trois fois chaque cas, un processus chacun |

**Ce qui n'est pas mesuré** : Windows ; une autre machine que la machine de référence ; le
réveil de la boucle de jeu en pause (`frame.md`), qui est un autre chemin.

## Verrou : lecture du source

| Candidate | Verrou côté réveilleur | Où (versions épinglées) |
|-----------|:---:|-------------------------|
| A1 | non | bibliothèque standard 1.99.1 (`58cf8f9c35`), `library/std/src/sys/sync/thread_parking/darwin.rs` : un échange atomique, puis `dispatch_semaphore_signal` si le thread dort. **Lecture de l'architecte** (§3.1.1 du design) : le source de la toolchain n'est pas installé sur la machine de ce banc, il n'a pas été relu ici |
| B1 | non | `mio` 1.2.5, `src/waker.rs:93`, puis `src/sys/unix/selector/kqueue.rs:253-264` : un `kevent` (`EVFILT_USER`, `NOTE_TRIGGER`) |
| C1 | non | une écriture de la bibliothèque standard sur une socket non bloquante : un appel au système ; la lisibilité atteint `tokio` par son `kqueue` |
| C2 | **oui** | `tokio` 1.54.1, `src/sync/notify.rs:696` : `notify_one` prend le mutex des attentes quand une tâche attend ; la tâche est alors planifiée depuis l'extérieur du runtime, `src/runtime/scheduler/current_thread/mod.rs:736` puis `src/runtime/scheduler/inject.rs:57`, le mutex de la file d'injection |
| C3 | **oui** | `tokio` 1.54.1, `src/sync/mpsc/bounded.rs:925` (prise atomique d'une place), `src/sync/mpsc/chan.rs:553` (ajout dans une liste de blocs ; `src/sync/mpsc/block.rs:358` alloue un bloc quand un bloc est plein), puis la tâche réceptrice planifiée depuis l'extérieur : le mutex de la file d'injection |
| T | non | une écriture atomique |

La demande s'attendait à ce que C2 et C3 prennent un verrou : la lecture le confirme. Le
résultat écrit ce tableau ; la règle de décision le lit.

## Protocole

- **Builds** : deux, au profil `release` du moteur redit par `--config`, niveau `apple-m2`,
  contrôlés par ce que le programme dit de lui (`describe`) : le build chronométré, et le
  build qui compte les allocations (ses compteurs atomiques touchent chaque allocation : il
  ne sert qu'aux comptes).
- **Un réveil cadencé** : le réveilleur dort jusqu'à l'heure du réveil (période
  `1 / cadence`), vérifie que le réveillé a vu le réveil précédent (sinon il attend, au plus
  `T3DD_PREP_REVEIL_ACK_TIMEOUT_MS`, et le compte : `unseen_wakes`), lit l'horloge, écrit
  l'heure et le numéro du réveil, appelle la candidate, relit l'horloge. Le réveillé, de
  retour de son attente, lit l'horloge, puis le numéro : un numéro nouveau donne une latence,
  sinon c'est un retour à vide (`empty_returns`). Les valeurs partagées sont chacune seule sur
  sa ligne de cache (128 octets). Horloge : `Instant`, résolution relevée dans `describe`
  (41 ns sur la machine de référence).
- **Un réveillé neuf par série** (candidate, cadence, charge), attendu prêt (runtime construit,
  tampons faits) avant le premier réveil.
- **Échauffement** : `T3DD_PREP_REVEIL_WARMUP` réveils (100) avant chaque série de chaque
  lancement, hors des échantillons et hors du compte des allocations.
- **Ordre** : d'un lancement à l'autre, l'ordre des candidates et des charges tourne (A1, B1,
  C1… puis B1, C1, …, A1) ; la contention vient après les séries cadencées.
- **Répétitions** : `T3DD_PREP_REVEIL_RUNS` lancements (3) du build chronométré, un processus
  chacun ; un lancement du build qui compte ; trois repos de 60 s par forme et par nombre de
  clients.
- **Machine** : `bench/shared/` relève les conditions avant, après chaque lancement et après.

## Règles de décision (recopiées de la demande)

Une candidate **tient si son coût côté réveilleur est ≤ 5 µs au p99, sans allocation ni
verrou, et sa latence de réveil ≤ 100 µs au p99**. Une candidate qui prend un verrou côté
réveilleur est écartée quel que soit son temps (`07-conventions-rust.md`, « pas de mutex sur
le chemin d'une frame ») : on s'attend à ce que C2 et C3 le soient. Le résultat dit, pour
chaque forme, si elle a une candidate qui tient ; la forme se choisit ensuite par la règle
commune. Le témoin T chiffre ce que coûterait le sondage au repos ; **il n'est retenu en
aucun cas si son coût au repos dépasse 0,1 % d'un cœur**. Tenue sur cœurs occupés : **une
forme dont le p99 dépasse la durée d'un pas à la cadence par défaut** (`1 / frame.sim.rate_hz`,
**8,3 ms à 120 pas par seconde**, DEC-116) est écartée.

Ce que le résultat en écrit (`result.rules`), sans trancher à la place du design :

- `candidates[]` : par cadence, l'appel (p50, p99, max), la latence (p50, p99, max), la
  latence saturée (p50, p99, max) ; `waker_p99_at_most_5_us` et `latency_p99_at_most_100_us`
  (**à toutes les cadences**, cœurs libres) ; les allocations comptées et `allocates` (un
  compte absent vaut « alloue ») ; le verrou lu ; l'appel sous contention ; `holds` ;
  `saturated_p99_under_one_step` (à toutes les cadences) ;
- `forms` : pour A, B, C, les candidates qui tiennent, celles qui tiennent aussi sous cœurs
  saturés, et la forme au repos (part d'un cœur, threads, réveils volontaires par seconde) ;
  `poll_witness` : la part d'un cœur que prend T au repos, et « jamais retenu ».

## Réglages

| Réglage | Défaut | Rôle |
|---------|--------|------|
| `T3DD_PREP_REVEIL_CANDIDATES` | `A1,B1,C1,C2,C3,T` | candidates |
| `T3DD_PREP_REVEIL_RATES` | `60,120,1000` | réveils par seconde |
| `T3DD_PREP_REVEIL_WAKES` | `100000` | réveils chronométrés par candidate, cadence et charge, sur tous les lancements ; au moins 100 hors essai |
| `T3DD_PREP_REVEIL_WARMUP` | `100` | réveils non chronométrés avant chaque série de chaque lancement |
| `T3DD_PREP_REVEIL_LOADS` | `idle,saturated` | cœurs libres ; tous les cœurs logiques sous un thread de charge |
| `T3DD_PREP_REVEIL_LOAD_THREADS` | `auto` | threads de charge ; `auto` : les cœurs logiques lus sur la machine |
| `T3DD_PREP_REVEIL_WAKER_CLASS` | `critical` | classe du réveilleur |
| `T3DD_PREP_REVEIL_ENDPOINT_CLASS` | `economy` | classe du réveillé et des threads des formes au repos (`link.thread_class`) |
| `T3DD_PREP_REVEIL_CONTENTION_THREADS` | `8` | réveilleurs simultanés de la série de contention ; 0 la retire |
| `T3DD_PREP_REVEIL_CONTENTION_CALLS` | `100000` | appels de chacun, sur tous les lancements |
| `T3DD_PREP_REVEIL_POLL_INTERVAL_US` | `1000` | intervalle de T, en µs |
| `T3DD_PREP_REVEIL_CHANNEL_CAPACITY` | `1024` | borne du canal de C3 (assez grande pour que `try_send` passe par le chemin complet, sauf sous contention) |
| `T3DD_PREP_REVEIL_ACK_TIMEOUT_MS` | `1000` | attente la plus longue du réveilleur pour que le réveillé ait vu un réveil |
| `T3DD_PREP_REVEIL_RUNS` | `3` | lancements du build chronométré |
| `T3DD_PREP_REVEIL_ALLOC_WAKES` | `10000` | réveils par candidate du build qui compte |
| `T3DD_PREP_REVEIL_ALLOC_RATE` | `1000` | leur cadence |
| `T3DD_PREP_REVEIL_ALLOC_CONTENTION_CALLS` | `10000` | appels par réveilleur de sa série de contention |
| `T3DD_PREP_REVEIL_REST_FORMS` | `a,b,c,t` | formes au repos |
| `T3DD_PREP_REVEIL_REST_CONNECTIONS` | `0,2` | clients connectés à une forme au repos (2 : l'exemple du design, 4 threads en A) |
| `T3DD_PREP_REVEIL_REST_SECONDS` | `60` | durée d'un repos |
| `T3DD_PREP_REVEIL_REST_SETTLE_SECONDS` | `5` | pause avant |
| `T3DD_PREP_REVEIL_REST_RUNS` | `3` | repos de chaque cas, un processus chacun |
| `T3DD_PREP_REVEIL_MAX_CONNECTIONS` | `4` | `link.max_connections` d'une forme au repos |
| `T3DD_PREP_COMMANDES_TMPDIR` | `$TMPDIR`, sinon `/tmp` | dossier des sockets des formes au repos, hors du dépôt, retiré à la fin |
| `T3DD_PREP_COMMANDES_SIM_RATE_HZ` | `120` | `frame.sim.rate_hz` (DEC-116) : seuil de la variante saturée |
| `T3DD_BENCH_*` | voir `bench/shared/README.md` | verrou, refus, pause, attente, relevés |

## Métriques

| Métrique | Unité | Définition |
|----------|-------|------------|
| `series[].metrics.call_ns` | ns | durée de l'appel côté réveilleur : `count`, `min`, `q1`, `p50`, `q3`, `iqr`, `p99`, `p999`, `max`, `mean`, tous lancements réunis |
| `series[].metrics.latency_ns` | ns | du début de l'appel au retour du réveillé de son attente ; mêmes statistiques |
| `series[].counters` | nombre | réveils, réveils en retard sur leur heure (`late_wakes`), réveils non vus à temps (`unseen_wakes`), refusés (canal ou socket pleins), retours à vide |
| `counting_series[].counters.allocations_all_threads` | nombre | allocations du processus entier pendant les réveils chronométrés du build qui compte (et `bytes_allocated_all_threads`, `reallocations_all_threads`) |
| `rest[].share_of_one_core` | part | temps CPU du processus (utilisateur et système, résolution 1 µs) ÷ durée du repos |
| `rest[].threads_of_process_per_run` | nombre | threads du processus au repos, thread principal compris |

## Format du résultat

L'enveloppe de `bench/shared/`, puis `result` : `toolchain`, `resolved_versions` (`tokio`,
`mio`, `nix`, `gdt-cpus`, `stats_alloc`, `serde_json`, avec leur licence), `builds`,
`describe`, `load_threads`, `noise_rule`, `runs`, `counting_runs`, `rest_runs` (durée et
conditions après chaque lancement), `rules`, `series`, `counting_series`, `rest`,
`raw_samples`.

## Durée

Estimée, pas mesurée. Les réveils cadencés dominent : 100 000 réveils à 60, 120 et 1 000
par seconde prennent 1 667 + 833 + 100 = 2 600 s par candidate et par charge, soit
6 × 2 × 2 600 s ≈ **8 h 40**. S'y ajoutent la contention (moins d'une minute), le build qui
compte (environ 1 min), les repos (7 cas × 3 × 65 s ≈ 23 min), deux builds, la pause et
l'attente : **environ 9 h**. Avec `T3DD_PREP_REVEIL_WAKES=10000` (le p99 repose alors sur
10 000 réveils par série au lieu de 100 000) : 52 min de réveils, **environ 1 h 20** en tout.
Le résultat dit les réglages pris et les durées réelles (`seconds`, `runs[].seconds`).

## Limites et choix faits sans la demande

- **Classe du réveilleur** : `critical`, celle du conducteur de frame ; la demande ne la
  fixe pas. Réglage.
- **Classe du point d'entrée aussi sur cœurs libres** : la demande nomme `economy` pour la
  variante saturée ; le design la donne au point d'entrée en toute circonstance, le banc la
  prend donc partout. Réglage.
- **Allocations** : comptées pour tout le processus, faute d'un compteur par thread sans
  `unsafe` (un allocateur qui compte par thread s'écrirait avec `unsafe impl GlobalAlloc` ;
  la demande exige une bibliothèque éprouvée, `stats_alloc` ne compte que globalement). Le
  compte borne donc l'appel côté réveilleur ; à l'essai, il est nul pour A1, B1, C1, C2 et T,
  et non nul pour C3 (blocs de la liste du canal, cadencé et sous contention).
- **T** n'a pas de série de contention, et son « appel » est une écriture du compteur : son
  `call_ns` vaut la lecture de l'horloge.
- **Classe des threads** : `gdt-cpus` rend ce qu'il a appliqué ; elle n'est pas relue par le
  système.
- **Le contrôle de conformité** refuse le suffixe `_unchecked` et prend `&'static mut` pour
  un `static mut` : aucun des deux n'est employé ; rien n'a dû être contourné.
- Aucun `unsafe` dans le banc.

## Licences

`cargo deny` avec le `deny.toml` de la racine, sans exclusion : `tokio` 1.54.1 (MIT), `mio`
1.2.5 (MIT), `nix` 0.32.0 (MIT), `gdt-cpus` 0.2606.1 (MIT OR Apache-2.0), `stats_alloc`
0.1.10 (MIT), `serde_json` 1.0.154 (MIT OR Apache-2.0).

## Comparaison avec Unreal

Sans objet : un banc préparatoire compare des bibliothèques tierces.

## Pièges connus

- **D'où le lancer : un terminal au premier plan** (Terminal ou un autre, fenêtre active),
  pas une session d'agent ni un processus en arrière-plan. Lancé hors du premier plan, un
  processus de classe par défaut peut voir ses minuteries regroupées par le noyau (une
  latitude proportionnelle au délai : le banc voisin `prep-frame-attente` l'a vue à l'essai).
  Ici, cela touche l'heure des réveils cadencés (comptés `late_wakes`) et surtout T, qui
  dort 1 ms à chaque tour : à l'essai, lancé depuis une session d'agent, sa latence médiane
  était de 2 ms et plus. Le banc pose les classes des threads qu'il mesure, pas celle du
  processus. Les latences des autres candidates ne dépendent pas d'une minuterie.
- La machine qui travaille à côté (DEC-103) : à l'essai, sur une machine occupée, l'appel
  côté réveilleur dépassait 5 µs au p99 pour toutes les candidates ; une mesure sur machine
  calme est ce qui tranche.
- La limitation thermique : la variante saturée occupe tous les cœurs pendant plus de 4 h
  aux défauts ; la pression thermique est relevée avant, après chaque lancement et après, et
  l'alternance des charges d'un lancement à l'autre répartit une dérive.

## Essai à blanc

Le 2026-11-17, sur la machine de référence occupée par d'autres compilations, lancé depuis
une session d'agent, sur le code de ce lot avant son commit :
`T3DD_PREP_REVEIL_WAKES=200 T3DD_PREP_REVEIL_RATES=120,1000 T3DD_PREP_REVEIL_WARMUP=5
T3DD_PREP_REVEIL_CONTENTION_CALLS=2000 T3DD_PREP_REVEIL_RUNS=2
T3DD_PREP_REVEIL_ALLOC_WAKES=200 T3DD_PREP_REVEIL_ALLOC_CONTENTION_CALLS=500
T3DD_PREP_REVEIL_REST_SECONDS=2 T3DD_PREP_REVEIL_REST_SETTLE_SECONDS=1
T3DD_PREP_REVEIL_REST_RUNS=1`, `--trial` (73 s). Il a montré que les deux builds ont le
niveau demandé et comptent ou non les allocations comme voulu ; que chaque candidate
réveille son réveillé, sans réveil perdu ; que les allocations se comptent (nulles pour A1,
B1, C1, C2, T ; non nulles pour C3, cadencé et sous contention) ; que les formes au repos ont les threads
attendus (A : 3 sans client, 5 avec 2 ; B et C : 2, thread principal compris) ; que les
règles sortent. La machine n'était pas au repos et le banc n'était pas au premier plan :
aucun chiffre n'est une mesure, aucun n'est publié.
