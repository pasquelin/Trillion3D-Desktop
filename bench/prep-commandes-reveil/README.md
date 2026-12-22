# Banc — prep-commandes-reveil

Banc préparatoire de P1 (`docs/regles/03-techniques-de-pointe/00-sommaire.md`, « Mesurer avant la
porte »), banc 1 de la demande de l'architecte de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`
(`docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md`, qui fait foi). Il ne mesure que des
bibliothèques tierces et des appels de la plateforme ; aucune logique du moteur, aucune
crate.

| | |
|---|---|
| **Critères couverts** | aucun critère chiffré ; choix de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §5 et §12 : moyen de réveil de chaque forme, forme du point d'entrée (avec `prep-commandes-socket` et `prep-commandes-compilation`), tenue sur cœurs occupés |
| **Chantier d'introduction** | P1 |
| **Commande** | **depuis un terminal au premier plan** (voir « Pièges connus »), à la racine du dépôt : `cargo run --locked --manifest-path bench/prep-commandes-reveil/Cargo.toml --target-dir target/bench/prep-commandes-reveil --` ; sur une machine qui travaille à côté (DEC-103) : `T3DD_BENCH_ALLOW_COMPILERS=1 T3DD_BENCH_WAIT_LIMIT_SECONDS=0` devant ; les remesures de la troisième passe : « Remesures » |
| **Sortie** | `bench/resultats/P1/prep-commandes-reveil.json` avec les séries par défaut ; un autre choix de séries prend un autre nom (« Format du résultat ») ; sorties brutes (logs des deux builds, un JSON et un log par lancement, les séries fusionnées avec leurs échantillons) dans `bench/resultats/brut/prep-commandes-reveil/<date>/`, ignoré par git |
| **Durée** | mesurée : 7 095 s (118 min) aux défauts, dont 74 min pour le build chronométré (réveils cadencés et contention), 20 min de séries de contrôle, 23 min de repos (voir « Durée ») |

**Résultats publiés** : `bench/resultats/P1/prep-commandes-reveil.json`, versé par le commit
`838186d` (mesure du commit `51bdf39`, machine pas au repos), dépouillé dans
`docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md`, « Dépouillement des bancs 1 et 2 ». Ses
chiffres valent pour la machine de mesure de ce jour-là seulement : elle n'est pas une machine
de référence (DEC-148), et aucun chiffre d'une plateforme ne vaut pour une autre.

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

Dans les trois candidates C, le réveillé est un runtime `current_thread`, qui ne crée aucun
thread, avec le seul pilote d'entrées-sorties allumé (`enable_io`), comme la forme C du serveur
d'écho : aucune minuterie n'y sert, et un pilote de temps allumé serait regardé à chaque
attente, ce qui pèserait sur les seules candidates C. **Classes des threads, comme la demande les fixe** (« Classes des threads, dans toutes
les séries », réponse 3 de « Réponses à l'auteur des bancs ») : chaque réveillé tourne dans son
propre thread, dans la classe `economy` d'`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` (celle que le design donne
toujours au point d'entrée, `link.thread_class`), sur cœurs libres comme saturés, posée par
`gdt-cpus` avant tout autre code ; le réveilleur dans la classe `critical` (celle des workers
de frame qui exécutent la frontière et appellent le réveil). Toutes deux sont des réglages ; la
classe que `gdt-cpus` dit avoir appliquée est écrite dans l'info de chaque série
(`waker_class`, `receiver_class` ; `classes_posed` pour les formes au repos, rangée par rôle
de thread : l'ordre de démarrage des threads, qui change d'un lancement à l'autre, n'y paraît
pas). L'info d'une série
fusionnée est celle du premier lancement ; si un autre lancement l'écrit autrement (une classe
appliquée autrement), la série porte `info_by_run`, l'info de chaque lancement dans l'ordre.

## Ce que le banc mesure, face à la demande

| La demande | Ce que fait le banc |
|------------|---------------------|
| côté réveilleur : durée de l'appel (p50, p99, max, en ns) | l'horloge lue juste avant et juste après l'appel, à chaque réveil cadencé (`call_ns`) : **l'appel seul**, l'émission du réveil (son heure et son numéro écrits pour le réveillé) faite avant la première lecture et laissée dehors ; pour T, qui n'a pas d'appel, l'émission elle-même, qui est tout son travail côté réveilleur ; aussi q1, q3, 99,9e centile |
| côté réveilleur : allocations par appel | dans un **build à part** qui compte les allocations (`stats_alloc` 0.1.10 devant l'allocateur du système) : allocations de **tout le processus** pendant les réveils chronométrés (l'échauffement exclu, le réveillé déjà en place), à `T3DD_PREP_REVEIL_ALLOC_RATE` réveils par seconde, et pendant la série de contention. Le compte est global : il borne ce que fait l'appel côté réveilleur (le réveillé est compris) ; zéro le prouve nul. **Une réallocation compte comme une allocation** : `stats_alloc` compte à part toute réallocation, d'un bloc qu'on agrandit (une `Vec` ou une `String` qui grossit) ou qu'on rétrécit, sans la compter dans les allocations ; la règle lit donc les deux, et une seule réallocation fait « alloue » |
| côté réveilleur : un verrou est-il pris (lecture du source de la version épinglée + contention à 8 réveilleurs) | lecture du source, écrite dans le résultat (`rules.candidates[].lock`) et ci-dessous ; série de contention : 8 threads réveilleurs (classe du réveilleur) appellent la candidate en même temps, sans pause, sur un seul réveillé, 100 000 appels chacun sur tous les lancements. Chacun fait d'abord `T3DD_PREP_REVEIL_WARMUP` appels non chronométrés ; puis ses appels sont chronométrés **par blocs** de `T3DD_PREP_REVEIL_CONTENTION_BLOCK` (32) : un appel seul dure à peu près un pas de l'horloge (41,67 ns), un bloc en dure une trentaine. Les appels de chacun sont arrondis au bloc entier : jusqu'à 31 de plus par réveilleur (aux défauts, 3 lancements de 33 334 ou 33 333 appels, 1 042 blocs chacun : 100 032 appels au lieu de 100 000 ; le compteur `calls` donne le nombre vrai). Les blocs dont tous les appels ont été donnés (`block_ns`) sont séparés de ceux qui contiennent un refus (`refused_block_ns` : canal ou socket pleins) ; le résultat donne **les blocs eux-mêmes** (`block_ns_all_given`, `block_ns_with_a_refusal` : p50, p99, 99,9e centile, max, sans division : un appel retenu 10 µs s'y voit entier), puis la **moyenne par appel** (`mean_per_call_ns_…` : le bloc médian et le bloc moyen divisés par les appels d'un bloc), et la part des blocs plus courts qu'un pas. T n'a pas de série de contention : son « appel » n'est que l'émission du réveil |
| latence du réveil à l'exécution de la tâche réveillée (p50, p99, en µs), **10 000 réveils chronométrés par série** (une candidate, une cadence, une charge ; tous lancements réunis), à 60, 120 et 1 000 réveils par seconde ; la règle lit le p99, le 99,9e centile et le max publiés sans seuil | oui (`latency_ns`, en ns) : de l'émission du réveil, juste avant l'appel du réveilleur, au retour du réveillé de son attente, le numéro du réveil lu avant l'horloge ; 10 000 réveils par série, répartis sur les lancements ; p50, p99, 99,9e centile et max dans `rules` |
| si une candidate ne tient pas sa latence sur cœurs libres en `economy` : la même série refaite avec le réveillé en `standard`, publiée à côté, sans changer le verdict | oui : pour chaque candidate (hors T) dont la latence ne tient pas sur cœurs libres, les séries des cadences où elle ne tient pas sont refaites, mêmes réglages, réveillé dans la classe `T3DD_PREP_REVEIL_CONTROL_CLASS` (`standard`), juste après les séries chronométrées ; elles sont fusionnées à part (`control_series`, identifiant `control/<classe>/idle/<candidate>/<cadence>hz`) et publiées dans `rules.candidates[].control.idle` ; aucun verdict ne les lit |
| (troisième passe, fiche « Ce qui reste à mesurer ») une série « cœurs saturés » avec le réveillé en `standard` | quand `T3DD_PREP_REVEIL_SERIES` contient `control-saturated` : pour chaque candidate (hors T) dont la latence dépasse un pas sur cœurs saturés en `economy`, les séries des cadences où elle le dépasse sont refaites sur cœurs saturés (mêmes threads de charge), réveillé dans la classe de contrôle ; identifiant `control/<classe>/saturated/<candidate>/<cadence>hz`, publiées dans `rules.candidates[].control.saturated` ; aucun verdict ne les lit. Pas dans les séries par défaut : la mesure publiée ne l'avait pas |
| (DEC-130) lire les deux classes du réveillé sans seuil | chaque série de contrôle tourne lancement par lancement avec une **reprise** de la même série en `economy` (la reprise d'abord aux lancements pairs, la série de contrôle d'abord aux impairs : A-B, B-A, A-B), et se lit contre elle, par la règle du bruit sur les latences médianes (« Règles de décision ») ; la pression thermique après chaque lancement des deux est publiée |
| (fiche, « les p99 de B1 en `standard` ») forcer une série de contrôle là où la candidate tient | `T3DD_PREP_REVEIL_CONTROL_WHEN=always` : une série de contrôle, et sa reprise, à chaque cadence, pour chaque candidate hors T, sur chaque charge dont la série de contrôle tourne |
| variante « cœurs saturés » : threads de charge (autant que de cœurs logiques lus sur la machine, priorité normale, boucle de calcul sans mémoire partagée), point d'entrée en classe `economy` : latence p50, p99, max | oui, même mesure (les trois cadences), threads de charge dans le même processus, classe par défaut (aucune n'est posée : c'est la « priorité normale ») |
| coût au repos : CPU du point d'entrée sans travail pendant 60 s, et nombre de threads de chaque forme | chaque forme du serveur d'écho de `bench/prep-commandes-common/echo/` seule dans un processus (classe `economy`), sur une socket de domaine Unix, avec 0 puis 2 clients connectés (un aller-retour chacun, puis plus rien) ; T, un thread qui regarde le compteur toutes les 1 ms. Après 5 s, le temps CPU du processus sur 60 s (`getrusage`) et ses threads (`ps -M`, thread principal compris : A attend 1 + accueil + écrivain + un lecteur par connexion ; B et C, 1 + 1 ; le runtime ne doit créer aucun thread de blocage). Trois fois chaque cas, un processus chacun : **la part d'un cœur de chaque lancement**, leur médiane (lue par la règle de T), leur minimum et leur maximum ; le temps utilisateur, le temps système et les changements de contexte forcés de chaque lancement et leur médiane ; les threads de chaque lancement, et s'ils sont les mêmes à chaque fois. Un thread de la forme qui ne pose pas sa classe, ou un serveur qui s'arrête, fait échouer le lancement |

**Ce qui n'est pas mesuré** : Windows ; une autre machine que la machine de mesure ; le
réveil de la boucle de jeu en pause (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`), qui est un autre chemin.

## Verrou : lecture du source

| Candidate | Verrou côté réveilleur | Où (versions épinglées) |
|-----------|:---:|-------------------------|
| A1 | non | bibliothèque standard 1.99.1 (`58cf8f9c35`), `library/std/src/sys/sync/thread_parking/darwin.rs` : un échange atomique, puis `dispatch_semaphore_signal` si le thread dort. **Lecture de l'architecte** (§3.1.1 du design), faite en 1.99.1 et **pas refaite en 1.100.0**, la toolchain du banc (DEC-118) : le source de la bibliothèque standard n'est pas installé sur la machine de ce banc |
| B1 | non | `mio` 1.2.5, `src/waker.rs:93`, puis `src/sys/unix/selector/kqueue.rs:253-264` : un `kevent` (`EVFILT_USER`, `NOTE_TRIGGER`) |
| C1 | non | une écriture de la bibliothèque standard sur une socket non bloquante : un appel au système ; la lisibilité atteint `tokio` par son `kqueue` |
| C2 | **oui** | `tokio` 1.54.1, `src/sync/notify.rs:696` : `notify_one` prend le mutex des attentes quand une tâche attend ; la tâche est alors planifiée depuis l'extérieur du runtime, `src/runtime/scheduler/current_thread/mod.rs:736` puis `src/runtime/scheduler/inject.rs:57`, le mutex de la file d'injection |
| C3 | **oui** | `tokio` 1.54.1, `src/sync/mpsc/bounded.rs:925` (prise atomique d'une place), `src/sync/mpsc/chan.rs:553` (ajout dans une liste de blocs ; `src/sync/mpsc/block.rs:358` alloue un bloc quand un bloc est plein), puis la tâche réceptrice planifiée depuis l'extérieur : le mutex de la file d'injection |
| T | non | une écriture atomique |

La demande s'attendait à ce que C2 et C3 prennent un verrou : la lecture le confirme. Le
résultat écrit ce tableau ; la règle de décision le lit.

## Protocole

- **Builds** : deux, au profil `release` du moteur redit par `--config`, au niveau de CPU de la machine, lu
  par `rustc` au départ : `native`, son nom et, s'il en diffère, l'écart d'extensions
  (`T3DD_PREP_COMMANDES_CPU` le change ; `apple-m2` sans écart sur la machine de mesure),
  contrôlés par ce que le programme dit de lui (`describe`) : le build chronométré, et le
  build qui compte les allocations (ses compteurs atomiques touchent chaque allocation : il
  ne sert qu'aux comptes). Toolchain : Rust 1.100.0 (DEC-118), `rust-version = "1.100"` dans
  les manifestes ; écart à la demande, qui dit 1.99.1 (écrite avant DEC-118).
- **Un réveil cadencé** : un réveil par frontière de frame, à heure fixe (une frontière toutes
  les `1 / cadence`). Le réveilleur dort d'abord jusqu'à la frontière de son réveil ; si elle
  est déjà passée avant qu'il ne s'endorme (l'appel précédent ou le sommeil l'ont dépassée), il
  ne rattrape pas : il saute les frontières passées, vise la prochaine, et compte le réveil en
  retard (`late_wakes`). À la frontière, si le réveillé n'a pas encore vu le réveil précédent,
  le réveilleur attend qu'il l'ait vu (au plus `T3DD_PREP_REVEIL_ACK_TIMEOUT_MS`, sinon il le
  compte : `unseen_wakes`), compte ce réveil en retard, vise la frontière suivante et y dort.
  Aucun réveil ne part donc après sa frontière sans être compté en retard, et le réveilleur
  n'attend activement que dans ce cas : pendant que le réveillé se réveille, il dort, sans
  prendre de cœur à la charge. Il lit l'horloge et écrit cette heure et le numéro du réveil
  (l'émission), relit l'horloge, appelle la candidate, relit l'horloge : `call_ns` est
  **l'appel seul**, sans l'émission (deux écritures atomiques et une conversion). Seule
  exception, T, qui n'a pas d'appel : son émission est tout ce que fait son réveilleur, et
  c'est elle que son `call_ns` chronomètre (l'horloge lue, l'émission, l'horloge relue ; le
  choix entre les deux est fait avant toute lecture de l'horloge). La latence
  part de l'heure émise : elle compte en plus, côté réveilleur, l'émission et la lecture de
  l'horloge qui ouvre l'appel ; côté réveillé, la lecture du numéro, faite avant l'horloge, sur
  une ligne de cache qu'un autre cœur vient d'écrire et qui doit donc venir de ce cœur. Ce
  biais est **estimé, non mesuré** : deux écritures atomiques, une lecture de l'horloge (qui
  avance par pas de 41,67 ns) et un passage de ligne de cache d'un cœur à l'autre. Par
  défaut, le réveilleur (`critical`) et le réveillé (`economy`) sont dans deux classes
  (`T3DD_PREP_REVEIL_WAKER_CLASS`, `T3DD_PREP_REVEIL_ENDPOINT_CLASS`), donc
  probablement sur deux groupes de cœurs (performance et efficacité) : le passage de la ligne
  peut alors coûter plus qu'entre deux cœurs d'un même groupe, et le réveillé, sur un cœur
  plus lent, lit aussi plus lentement. Aucun chiffre de la machine n'est connu pour ces
  passages ; la borne prudente retenue est **moins de 1 µs** (quelques accès mémoire et une
  lecture d'horloge, même lents, restent loin d'une microseconde). Même à cette borne, le biais
  pèse au plus 1 % du seuil de 100 µs : la conclusion tient.
  Le réveillé, de retour de son attente, regarde d'abord s'il doit s'arrêter (le réveil qui
  l'arrête n'est pas un réveil de la série), lit le numéro, puis l'horloge : un numéro nouveau
  donne une latence, sinon c'est un retour à vide (`empty_returns`). Dans cet ordre, un réveil
  émis entre les deux lectures n'est jamais daté par une horloge lue avant son émission (une
  latence sous zéro, qui se lirait nulle) : il est pris au retour suivant, avec sa latence ; il vide ensuite ce que
  sa candidate a mis en file (la socket de C1, le canal de C3), et **seulement après** dit
  qu'il a vu le réveil : le réveil suivant ne peut pas être vidé sans être vu. Les retards et
  les réveils non vus ne comptent que les réveils chronométrés. Les valeurs partagées sont
  chacune seule sur sa ligne de cache (128 octets). Horloge : `Instant`, résolution relevée
  dans `describe` (sur la machine de mesure, le compteur de temps avance à 24 MHz,
  `sysctl hw.tbfrequency` = 24 000 000, soit un pas de 41,67 ns).
- **Un réveillé neuf par série** (candidate, cadence, charge), attendu prêt (runtime construit,
  tampons faits) avant le premier réveil, au plus `T3DD_PREP_REVEIL_ACK_TIMEOUT_MS`. Un
  réveillé qui s'arrête (une erreur) arrête le réveilleur aussitôt, et son erreur est rendue ;
  la première série en échec arrête le lancement, la charge arrêtée d'abord.
- **Échauffement** : `T3DD_PREP_REVEIL_WARMUP` réveils (100) avant chaque série de chaque
  lancement, hors des échantillons et hors du compte des allocations.
- **Ordre** : d'un lancement à l'autre, l'ordre des candidates et des charges tourne (A1, B1,
  C1… puis B1, C1, …, A1) ; la contention vient après les séries cadencées.
- **Répétitions** : `T3DD_PREP_REVEIL_RUNS` lancements (3) du build chronométré, un processus
  chacun ; autant pour chaque série de contrôle ; un lancement du build qui compte ; trois
  repos de 60 s par forme et par nombre de clients.
- **Machine** : `bench/shared/` relève les conditions avant, après chaque lancement et après.

## Règles de décision (recopiées de la demande)

La demande citée est celle de `develop`, avec ses « Réponses à l'auteur des bancs »
(2026-11-17) : **10 000 réveils chronométrés par série** (candidate, cadence, charge), tous
lancements réunis ; **la règle lit le p99** à chaque cadence ; le 99,9e centile et le max sont
publiés sans seuil ; la contention garde ses 100 000 appels par réveilleur ; si une candidate
ne tient pas sa latence sur cœurs libres en `economy`, la même série est refaite avec le
réveillé en `standard` et publiée à côté, **sans changer le verdict**.

Une candidate **tient si son coût côté réveilleur est ≤ 5 µs au p99, sans allocation ni
verrou, et sa latence de réveil ≤ 100 µs au p99**. Une candidate qui prend un verrou côté
réveilleur est écartée quel que soit son temps (`docs/regles/07-conventions-rust.md`, « pas de mutex sur
le chemin d'une frame ») : on s'attend à ce que C2 et C3 le soient. Le résultat dit, pour
chaque forme, si elle a une candidate qui tient ; la forme se choisit ensuite par la règle
commune. Le témoin T chiffre ce que coûterait le sondage au repos ; **il n'est retenu en
aucun cas si son coût au repos dépasse 0,1 % d'un cœur**. Tenue sur cœurs occupés : **une
forme dont le p99 dépasse la durée d'un pas à la cadence par défaut** (`1 / frame.sim.rate_hz`,
**8,3 ms à 120 pas par seconde**, DEC-116) est écartée.

**Lecture DEC-130 des séries de contrôle**, publiée à côté de la règle de la demande, qu'elle
ne remplace pas : aucun seuil entre les deux classes du réveillé. Chaque série de contrôle
tourne en alternance, lancement par lancement, avec une reprise de la même série (même charge,
même candidate, même cadence) dans la classe du point d'entrée : la reprise d'abord aux
lancements pairs, la série de contrôle d'abord aux impairs (A-B, B-A, A-B). Le nombre de ces
lancements est pair, pour que chacune passe la première aussi souvent que l'autre :
`T3DD_PREP_REVEIL_RUNS`, un de plus quand il est impair (3 donne 4) ; les réveils d'une série
sont répartis sur eux, seuls des lancements s'ajoutent, et le résultat le dit
(`control_runs_per_series`). La comparaison ne lit donc ni la série cadencée du début du banc,
ni un autre moment de la machine. La classe de
contrôle gagne quand sa latence médiane est plus basse que celle de la reprise au-delà du bruit
(DEC-103, la règle de `bench/shared/`, `noise_gap` : deux médianes ne se lisent que si leur
écart passe deux fois le plus grand des deux écarts interquartiles, et jamais quand les deux
écarts sont nuls et les médianes à moins de 1,5 pas de l'horloge, un pas au plus en lectures
entières, `describe.clock_resolution_ns`,
mesuré par la fonction commune de `bench/shared/`, `clock_step_ns`),
quel que soit l'écart ; un écart dans le bruit garde la classe du point d'entrée
(`link.thread_class`) et se remesure. Une série, reprise ou contrôle, où un réveil n'a pas été
vu ne donne aucun verdict (« not measured: a wake unseen in … », la série nommée). Les p99, que
lit la règle de la demande, sont publiés à côté, et la pression thermique après chaque
lancement des deux séries (`control_runs[].thermal_pressure_level_after_each_run`). Aucun
verdict de la demande ne change. Le texte de cette lecture est dans
`result.rules.control_dec_130`. Depuis le lot de nettoyage du 2026-11-19, la règle du bruit y
est le texte commun de `bench/shared` (`noise_rule_text_with_the_clock`), plus redite à la
main : la parenthèse dit « (DEC-103, the noise rule of bench_runner between two medians
(noise_gap), the step of the clock given: a gap is read only past 2 times the larger
interquartile range of the two; otherwise: in the noise; both ranges zero and the gap under 1.5
steps of the clock: below the clock's resolution; 1.5 steps being one step at most in whole
nanoseconds) » ;
avant : « (DEC-103, the noise rule of bench/shared: medians apart by more than twice the larger
interquartile range; never when both ranges are zero and the medians under 1.5 steps of the clock
apart, one step at most in whole nanoseconds) ». Le reste du texte et les verdicts ne changent
pas.

Ce que le résultat en écrit (`result.rules`), sans trancher à la place du design :

- `candidates[]` : par cadence, sur cœurs libres puis saturés (`not measured` si la charge
  n'est pas mesurée), l'appel et la latence (p50, p99, 99,9e centile, max), les réveils
  chronométrés, les latences relevées, les réveils non vus et en retard, et
  `every_wake_seen` ; `waker_p99_at_most_5_us` et `latency_p99_at_most_100_us` (**à toutes
  les cadences**, cœurs libres ; **une série où un réveil n'est pas vu, ou qui a moins de
  latences que de réveils, ne tient pas**, quels que soient ses centiles ; `null` si les cœurs
  libres ne sont pas mesurés) ; les allocations et les réallocations comptées, et `allocates`
  (vrai dès qu'une série compte une allocation **ou une réallocation** ; un compte absent vaut
  « alloue ») ; le verrou lu ; la contention (les blocs donnés et les blocs avec un refus,
  p50, p99, 99,9e centile et max des blocs, la moyenne par appel, la part des blocs sous un
  pas) ; `holds` (`false` pour T, un verrou, une allocation ou des cœurs libres manqués ;
  sinon `null` si les cœurs libres ne sont pas mesurés ou les allocations pas comptées) ;
  `saturated_p99_under_one_step` (à toutes les cadences, même lecture des réveils non vus ;
  `null` si les cœurs saturés ne sont pas mesurés) ; `control` : la classe de contrôle, puis,
  pour les cœurs libres (`idle`) et saturés (`saturated`), les séries de contrôle (leur lecture,
  le seuil de la charge, `latency_p99_at_most_100_us` ou `latency_p99_under_one_step`, leur
  reprise en `economy`, `replay` et `replay_reading`, et leur lecture DEC-130, `dec_130`), ou
  pourquoi il n'y en a pas (série absente de
  `T3DD_PREP_REVEIL_SERIES`, réveillé déjà dans cette classe, charge non mesurée, latence qui
  tient à toutes les cadences) ; sans comptage des allocations, `allocations` et `allocates`
  disent `not measured` et `null` ;
- `forms` : pour A, B, C, les candidates qui tiennent (`candidates_that_hold`) et
  `has_a_candidate_that_holds` (tous deux `not measured` sans cœurs libres), celles qui tiennent aussi sous cœurs saturés (`not measured`
  sans l'une des deux charges), et la forme au repos (part d'un cœur par lancement et leur
  médiane, temps utilisateur et système et changements de contexte forcés par lancement et
  leur médiane, threads par lancement, réveils volontaires par seconde) ;
  `candidates_that_hold`, `candidates_that_hold_under_saturated_cores` et
  `has_a_candidate_that_holds` disent « not measured: no candidate of the form in
  T3DD_PREP_REVEIL_CANDIDATES » quand aucune candidate de la forme n'est demandée, et
  `not measured` quand aucune ne tient et qu'une n'est pas
  décidée (allocations pas comptées) ; une contention retirée des séries dit `not run: 'contention'
  is not in T3DD_PREP_REVEIL_SERIES` ; `poll_witness` : la médiane de la part d'un cœur que
  prend T au repos, et « jamais retenu » (`not measured` sans les repos).

## Réglages

| Réglage | Défaut | Rôle |
|---------|--------|------|
| `T3DD_PREP_REVEIL_SERIES` | `paced,contention,control,counting,rest` | séries lancées : `paced`, les réveils cadencés (charges de `T3DD_PREP_REVEIL_LOADS`) ; `contention`, la série de contention (builds chronométré et qui compte) ; `control`, les séries de contrôle sur cœurs libres ; `control-saturated`, les séries de contrôle sur cœurs saturés ; `counting`, le build qui compte les allocations ; `rest`, les formes au repos. Le défaut est la mesure publiée, sans `control-saturated` ; un autre choix nomme le résultat d'après lui. Une série de contrôle demande les réveils cadencés de sa charge : sans eux, elle ne tourne pas, et le résultat dit pourquoi |
| `T3DD_PREP_REVEIL_CANDIDATES` | `A1,B1,C1,C2,C3,T` | candidates ; une partie d'entre elles, aux séries par défaut, nomme le résultat (« Format du résultat ») |
| `T3DD_PREP_REVEIL_RATES` | `60,120,1000` | réveils par seconde |
| `T3DD_PREP_REVEIL_WAKES` | `10000` | réveils chronométrés par série (candidate, cadence, charge), sur tous les lancements ; au moins 100 hors essai |
| `T3DD_PREP_REVEIL_WARMUP` | `100` | réveils non chronométrés avant chaque série de chaque lancement |
| `T3DD_PREP_REVEIL_LOADS` | `idle,saturated` | cœurs libres ; tous les cœurs logiques sous un thread de charge |
| `T3DD_PREP_REVEIL_LOAD_THREADS` | `auto` | threads de charge ; `auto` : les cœurs logiques lus sur la machine |
| `T3DD_PREP_REVEIL_WAKER_CLASS` | `critical` | classe du réveilleur |
| `T3DD_PREP_REVEIL_ENDPOINT_CLASS` | `economy` | classe du réveillé et des threads des formes au repos (`link.thread_class`) |
| `T3DD_PREP_REVEIL_CONTROL_CLASS` | `standard` | classe du réveillé dans les séries de contrôle ; égale à `T3DD_PREP_REVEIL_ENDPOINT_CLASS`, aucune ne tourne. `none` n'est plus lu (refusé, sortie 2) : une série de contrôle se retire de `T3DD_PREP_REVEIL_SERIES` |
| `T3DD_PREP_REVEIL_CONTROL_WHEN` | `missed` | `missed` : une série de contrôle aux cadences où la latence ne tient pas, comme la demande le dit ; `always` : à chaque cadence, pour chaque candidate hors T, qu'elle tienne ou non (la remesure 2) |
| `T3DD_PREP_REVEIL_CONTENTION_THREADS` | `8` | réveilleurs simultanés de la série de contention, dans le build chronométré et dans le build qui compte. `0` est refusé (sortie 2) tant que `contention` ou `counting` est dans `T3DD_PREP_REVEIL_SERIES` : le build qui compte compte aussi les allocations sous contention ; une série se retire de la liste |
| `T3DD_PREP_REVEIL_CONTENTION_CALLS` | `100000` | appels de chacun, sur tous les lancements ; `T3DD_PREP_REVEIL_RUNS` ne doit pas les dépasser quand `contention` ou `counting` tourne |
| `T3DD_PREP_REVEIL_CONTENTION_BLOCK` | `32` | appels chronométrés ensemble dans la série de contention (32 appels d'environ un pas de 41,67 ns : le pas pèse au plus 3 % d'un bloc) ; 1 : chaque appel seul |
| `T3DD_PREP_REVEIL_POLL_INTERVAL_US` | `1000` | intervalle de T, en µs |
| `T3DD_PREP_REVEIL_CHANNEL_CAPACITY` | `1024` | borne du canal de C3 (assez grande pour que `try_send` passe par le chemin complet, sauf sous contention) |
| `T3DD_PREP_REVEIL_ACK_TIMEOUT_MS` | `1000` | attente la plus longue du réveilleur pour que le réveillé ait vu un réveil |
| `T3DD_PREP_REVEIL_RUNS` | `3` | lancements du build chronométré ; ceux d'une série de contrôle et de sa reprise, un de plus quand il est impair ; ni eux ni ceux du build chronométré ne dépassent les réveils |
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
| `T3DD_PREP_COMMANDES_CPU` | celui de la machine | niveau de CPU des builds `release` ; non posé ou vide : celui que `rustc --print target-cpus` nomme pour la machine ; écrit dans `bench_settings.cpu_level` ; un niveau donné est refusé s'il est inconnu de `rustc`, s'il vaut `native`, ou s'il active une extension que la machine n'a pas (`bench/prep-commandes-common/README.md`) |
| `T3DD_BENCH_*` | voir `bench/shared/README.md` | verrou, refus, pause, attente, relevés |

## Remesures (troisième passe)

Demandées avant la porte de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` (`docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md` §1.8 ; fiche
`docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md`, « Ce qui reste à mesurer » ; questions 1 et 5
du §13 du design) : les p99 à 60 Hz, la série de contrôle en `standard`, au calme, et une série
« cœurs saturés » avec le réveillé en `standard`. Chaque commande se lance seule sur la machine,
depuis un terminal au premier plan, à la racine du dépôt, sur un commit, l'arbre propre, sans
aucun commit pendant qu'elle tourne (DEC-124), la machine au calme : `bench/shared/` attend
qu'elle le soit, et le résultat dit si elle l'était. Aucun réglage du système n'est à changer.
Ni contention, ni comptage, ni repos : la mesure publiée les a donnés, loin de leurs seuils.

1. **À 60 Hz : cœurs libres et saturés en `economy`, et leurs séries de contrôle en
   `standard`** :

   ```
   T3DD_PREP_REVEIL_SERIES=paced,control,control-saturated T3DD_PREP_REVEIL_RATES=60 \
     cargo run --locked --manifest-path bench/prep-commandes-reveil/Cargo.toml --target-dir target/bench/prep-commandes-reveil --
   ```

   Résultat : `bench/resultats/P1/prep-commandes-reveil-paced-control-control-saturated.json`.
   Les six candidates, 10 000 réveils par série en 3 lancements ; les séries de contrôle suivent
   pour chaque candidate qui ne tient pas, sur chaque charge, chacune avec sa reprise en
   `economy`, en alternance sur 4 lancements (3 arrondi au nombre pair au-dessus ; les 10 000
   réveils répartis sur eux) (lecture DEC-130). Cette remesure ne lit la série « cœurs
   saturés » en `standard` qu'à 60 Hz : seule la commande « tout en une fois », plus bas,
   couvre les trois cadences (60, 120 et 1 000 Hz). Durée : 167 s de réveils par série ; 12 séries
   cadencées (33 min), au plus 10 séries de contrôle et 10 reprises (56 min), soit au plus
   89 min de réveils, environ **2 h 05 au plus** avec le rapport de 1,4 mesuré (« Durée ») ;
   le lancement de plus de chaque série de contrôle et de sa reprise ajoute son échauffement,
   quelques secondes ; plus les builds, la pause et l'attente d'une machine calme.

2. **B1 en `standard` aux deux autres cadences** (la fiche : « les p99 de 60 Hz et de B1 en
   `standard` ») :

   ```
   T3DD_PREP_REVEIL_SERIES=paced,control T3DD_PREP_REVEIL_CONTROL_WHEN=always \
   T3DD_PREP_REVEIL_CANDIDATES=B1 T3DD_PREP_REVEIL_RATES=120,1000 T3DD_PREP_REVEIL_LOADS=idle \
     cargo run --locked --manifest-path bench/prep-commandes-reveil/Cargo.toml --target-dir target/bench/prep-commandes-reveil --
   ```

   Résultat : `bench/resultats/P1/prep-commandes-reveil-paced-control.json`. B1 sur cœurs libres
   en `economy` à 120 et 1 000 Hz ; puis, forcée par `always`, sa série en `standard` aux deux
   cadences, qu'elle tienne ou non en `economy`, chacune avec sa reprise, en alternance sur 4
   lancements. Les formes A et C, sans candidate demandée, disent « not measured: no candidate
   of the form in T3DD_PREP_REVEIL_CANDIDATES ». Durée : 93 s de réveils par passage (série
   cadencée, reprise, contrôle), soit environ **6 min 30** avec le rapport de 1,4, plus les
   builds, la pause et l'attente.

Les deux en une fois, à toutes les cadences et pour toutes les candidates, le contrôle forcé
pour avoir les p99 en `standard` de chacune, qu'elle tienne ou non :

```
T3DD_PREP_REVEIL_SERIES=paced,control,control-saturated T3DD_PREP_REVEIL_CONTROL_WHEN=always \
  cargo run --locked --manifest-path bench/prep-commandes-reveil/Cargo.toml --target-dir target/bench/prep-commandes-reveil --
```

Résultat : `bench/resultats/P1/prep-commandes-reveil-paced-control-control-saturated.json`,
comme la remesure 1 : elles ne se lancent pas toutes deux sans `--output`. Durée : les réveils
cadencés ont duré 74 min à la mesure publiée (contention comprise, moins d'une minute) ; avec
`always`, chaque charge ajoute 5 séries de contrôle de 260 s (les cinq candidates hors T, aux
trois cadences), soit environ 30 min avec le rapport de 1,4, et autant pour leurs reprises :
60 min par charge, 2 h pour les deux. En tout, environ **3 h 15**, plus les builds, la pause et
l'attente.

## Métriques

| Métrique | Unité | Définition |
|----------|-------|------------|
| `series[].metrics.call_ns` | ns | durée de l'appel côté réveilleur, l'émission laissée dehors ; pour T, qui n'a pas d'appel, durée de l'émission elle-même : `count`, `min`, `q1`, `p50`, `q3`, `iqr`, `p99`, `p999`, `max`, `mean`, tous lancements réunis |
| `series[].metrics.latency_ns` | ns | de l'émission du réveil, juste avant l'appel (pour T, au début de l'émission), au retour du réveillé de son attente ; mêmes statistiques |
| `series[].counters` | nombre | réveils chronométrés, réveils en retard sur leur frontière (`late_wakes` : frontière passée avant que le réveilleur ne s'endorme pour elle, ou atteinte avant que le réveil précédent ne soit vu ; envoyés à la suivante), réveils non vus à temps (`unseen_wakes`), refusés (canal ou socket pleins), retours à vide ; l'échauffement exclu |
| `series[].metrics.block_ns`, `refused_block_ns` | ns | contention : durée d'un bloc de `info.calls_per_block` appels, tous donnés ou avec un refus |
| `counting_series[].counters.allocations_all_threads`, `reallocations_all_threads` | nombre | allocations et réallocations (toute réallocation d'un bloc, qu'elle l'agrandisse ou le rétrécisse) du processus entier pendant les réveils chronométrés du build qui compte, toutes deux lues par la règle (et `bytes_allocated_all_threads` : les octets des allocations, et ce dont une réallocation agrandit un bloc, rien quand elle le rétrécit) |
| `rest[].share_of_one_core_by_run` | part | temps CPU du processus (utilisateur et système, résolution 1 µs) ÷ durée du repos, par lancement ; `share_of_one_core` : leur médiane, min, max |
| `rest[].threads_of_process_by_run` | nombre | threads du processus au repos, thread principal compris, par lancement ; `same_threads_every_run` |

## Format du résultat

Un seul JSON, `bench/resultats/P1/prep-commandes-reveil.json` avec les séries par défaut (dans
n'importe quel ordre). Un autre choix de séries prend un autre nom, pour qu'une remesure
n'écrase jamais la mesure publiée (et `bench/shared/` refuse d'écrire sur un résultat qui
existe) : au nom publié s'ajoutent les séries lancées, dans l'ordre du tableau des réglages ;
ainsi `bench/resultats/P1/prep-commandes-reveil-paced-control-control-saturated.json`. Aux séries par
défaut, une partie des candidates, des charges ou des formes au repos prend la place des séries
dans le nom. Un nom qui dit les séries ne dit pas les candidates, et aucun ne dit les cadences :
deux remesures qui ne diffèrent que par là se distinguent par `--output`. `--output` choisit un autre fichier.

L'enveloppe de `bench/shared/`, puis `result` : `toolchain`, `resolved_versions` (`tokio`,
`mio`, `nix`, `gdt-cpus`, `stats_alloc`, `serde_json`, avec leur licence), `builds` (le build
qui compte seulement s'il sert), `series_run`, `describe`, `load_threads`, `noise_rule` (le texte de `bench/prep-commandes-common/`, voir sa fiche),
`runs`, `control_runs_per_series` (les lancements d'une série de contrôle et de sa reprise, le
nombre demandé, pourquoi ; `not run` sans série de contrôle), `control_runs` (par candidate et
par charge : l'ordre des lancements, la pression
thermique après chaque lancement de la reprise et de la série de contrôle, leurs durées et
conditions), `counting_runs`, `rest_runs` (durée et conditions après chaque lancement ; `not
run` pour une série absente), `rules` (dont `control_dec_130`), `series`, `control_series`,
`replay_series` (identifiant `replay/<classe du point d'entrée>/<charge>/<candidate>/<cadence>hz`),
`counting_series`, `rest`, `raw_samples` (`null` sans build chronométré).

## Durée

Mesurée le 2026-11-18 aux défauts : 7 095 s (118 min) de mesure, dont 4 433 s pour le build
chronométré (réveils cadencés et contention, 3 lancements), 1 213 s pour cinq séries de contrôle
(de 172 à 268 s chacune), 80 s pour le build qui compte, 1 365 s pour les repos. Les réveils
cadencés ont duré environ 1,4 fois ce que donne leur nombre (des réveils en retard, qui
sautent une frontière, surtout sur cœurs saturés ; l'échauffement de chaque série).

L'estimation d'avant la mesure, gardée pour sa méthode : les réveils cadencés dominent : 10 000 réveils à 60, 120 et 1 000 par
seconde prennent 167 + 83 + 10 = 260 s par candidate et par charge, soit 6 × 2 × 260 s ≈
**52 min**. S'y ajoutent la contention (moins d'une minute), le build qui compte (environ
1 min), les repos (7 cas × 3 × 65 s ≈ 23 min), deux builds, la pause et l'attente : **environ
1 h 20**. Chaque série de contrôle ajoute la durée de sa série : 167 s à 60 par seconde, 83 s à
120, 10 s à 1 000 (au plus 5 × 260 s ≈ 22 min si aucune candidate ne tient). Avec 10 000
échantillons, le p99 repose sur les 100 plus lents (la demande : l'intervalle de confiance à
95 % de son rang va à peu près du 98,8e au 99,2e centile). Le résultat dit les réglages pris et
les durées réelles (`seconds`, `runs[].seconds`, `control_runs`).

## Limites et choix faits sans la demande

- **La toolchain** : Rust 1.100.0 (DEC-118), et non 1.99.1 comme la demande, écrite avant ; la
  lecture du verrou de A1 date de 1.99.1 et n'a pas été refaite (« Verrou : lecture du
  source »).
- **Allocations** : comptées pour tout le processus, faute d'un compteur par thread sans
  `unsafe` (un allocateur qui compte par thread s'écrirait avec `unsafe impl GlobalAlloc` ;
  la demande exige une bibliothèque éprouvée, `stats_alloc` ne compte que globalement). Le
  compte borne donc l'appel côté réveilleur ; à l'essai, il s'est lu pour chaque candidate,
  cadencé et sous contention (C3 peut allouer : un bloc de la liste du canal quand un bloc est
  plein, d'après la lecture du source).
- **T** n'a pas de série de contention, et son « appel » est l'émission elle-même (l'heure et
  le numéro du réveil écrits pour le réveillé, qui les regarde à chaque sondage) : son
  `call_ns` chronomètre cette émission, quand celui des autres candidates la laisse dehors.
- **Classe des threads** : ce que `gdt-cpus` dit avoir appliqué est écrit dans l'info de
  chaque série ; la classe n'est pas relue au système.
- **Série de contrôle** : refaite pour les seules cadences où la latence ne tient pas (cœurs
  libres : 100 µs ; cœurs saturés : un pas), ou à toutes avec `always`, juste après les séries
  chronométrées, avec autant de lancements, chacun en alternance avec un lancement de sa
  reprise en `economy` ; jamais pour T, témoin dont la latence est son intervalle de sondage.
- **Nom du résultat d'une variante** : `VariantOutput` de `bench/shared/`, posé une fois après
  la lecture des réglages, sans fuite de mémoire.
- **Le contrôle de conformité** refuse le suffixe `_unchecked` et prend `&'static mut` pour
  un `static mut` : aucun des deux n'est employé ; rien n'a dû être contourné.
- Aucun `unsafe` dans le banc.

## Licences

`cargo deny` avec le `deny.toml` de la racine, sans exclusion : `tokio` 1.54.1 (MIT), `mio`
1.2.5 (MIT), `nix` 0.32.0 (MIT), `gdt-cpus` 0.2606.1 (MIT OR Apache-2.0), `stats_alloc`
0.1.10 (MIT), `serde_json` 1.0.154 (MIT OR Apache-2.0).

## Comparaison avec l'app de référence

Sans objet : un banc préparatoire compare des bibliothèques tierces.

## Pièges connus

- **D'où le lancer : un terminal au premier plan** (Terminal ou un autre, fenêtre active),
  pas une session d'agent ni un processus en arrière-plan. Lancé hors du premier plan, un
  processus de classe par défaut peut voir ses minuteries regroupées par le noyau (une
  latitude proportionnelle au délai : le banc voisin `prep-frame-attente` l'a vue à l'essai).
  Ici, cela touche l'heure des réveils cadencés (comptés `late_wakes`) et surtout T, qui
  dort 1 ms à chaque tour : à l'essai, lancé depuis une session d'agent, sa latence s'en est
  allongée. Le banc pose les classes des threads qu'il mesure, pas celle du
  processus. Les latences des autres candidates ne dépendent pas d'une minuterie.
- La machine qui travaille à côté (DEC-103) : à l'essai, sur une machine occupée, l'appel
  côté réveilleur s'est allongé pour toutes les candidates ; une mesure sur machine calme est
  ce qui tranche.
- La limitation thermique : la variante saturée occupe tous les cœurs pendant environ 26 min
  aux défauts, plus ses séries de contrôle avec `control-saturated` ; la pression thermique est relevée avant, après chaque lancement et après, et
  l'alternance des charges d'un lancement à l'autre répartit une dérive.

## Essai à blanc

Le 2026-11-19, sur le commit `9f92e48` (les lancements appariés en nombre pair, la forme sans
candidate demandée, la contention exigée par le comptage), depuis la session d'un agent, sur une
machine occupée, sorties effacées ensuite. D'abord
`T3DD_PREP_REVEIL_SERIES=paced,counting T3DD_PREP_REVEIL_CONTENTION_THREADS=0 cargo run
--manifest-path bench/prep-commandes-reveil/Cargo.toml --target-dir
target/bench/prep-commandes-reveil -- --trial --output <fichier hors de l'arbre>` : refus avant
tout build (sortie 2), « 'counting' in T3DD_PREP_REVEIL_SERIES needs it ». Puis
`T3DD_BENCH_COOLDOWN_SECONDS=0 T3DD_BENCH_WAIT_LIMIT_SECONDS=0 T3DD_PREP_REVEIL_SERIES=paced,control
T3DD_PREP_REVEIL_CONTROL_WHEN=always T3DD_PREP_REVEIL_CANDIDATES=B1 T3DD_PREP_REVEIL_RATES=1000
T3DD_PREP_REVEIL_LOADS=idle T3DD_PREP_REVEIL_WAKES=200 T3DD_PREP_REVEIL_WARMUP=5
T3DD_PREP_REVEIL_RUNS=3`, même commande : 10 s, dont 1 s de lancement. Il a montré que trois
lancements demandés en donnent quatre à la série de contrôle et à sa reprise
(`control_runs_per_series`), chacune la première deux fois (reprise, contrôle ; contrôle,
reprise ; …), la pression thermique publiée après chacun ; et que les formes A et C, sans
candidate demandée, le disent dans leurs trois champs. Aucun chiffre de cet essai n'est une
mesure.

Depuis, le code du banc et de son module commun a changé par :
- **ses réglages et la règle du bruit** : `230725f` (la pression thermique d'une série lue à un
  seul endroit), `4ec2460` (`CONTROL_CLASS=none` refusé tel quel, `CONTENTION_THREADS=0` refusé
  en nommant chaque série qui en a besoin), `5a7260c` (`CONTENTION_THREADS` refusé sur la valeur
  lue, `00` comme `0`), `0ebc50c` et `14617a3` (le pas de l'horloge comme la moyenne des
  changements d'un pas, et lu par la règle du bruit) ;
- **le niveau de CPU** (DEC-148) : `05cfd39` (lu sur la machine au lieu de `apple-m2` écrit dans
  le banc, avec le réglage `T3DD_PREP_COMMANDES_CPU`), `d0ff6d8` (le `CpuLevel` de
  `bench/shared/`, l'architecture et les extensions de la sonde contrôlées, jamais à vide),
  `fb60826` (la liste unique `TARGET_FEATURES` de la sonde), `165c2c7` (les extensions de
  `native` et l'écart à son nom) ;
- **le refus d'un niveau donné** : `fb60826` (`native`), `e24158b` (un niveau qui active une
  extension absente de la machine) ;
- **les verdicts typés** du module commun : `e24158b` (`noise_gap_of`), `e299945` et `d7bcef5`
  (`verdict_words`, puis `named_verdict`, mêmes mots) ; `0a372c3` et `7dc7703` ne touchent que
  les tests.

DEC-130 ne change pas ce banc : sa lecture des séries de contrôle était déjà sans seuil relatif.
Rien n'a été relancé depuis : d'après le code, les mots publiés sont les mêmes, et l'écart lu sur
la machine de mesure est vide (essai de `prep-commandes-socket` sur `165c2c7`).

Le 2026-11-18 vers 22 h 35 (UTC), sur le commit `f727f3f` (les reprises en `economy`, le contrôle
forcé, la règle du bruit commune), en Rust 1.100.0, depuis la session d'un agent, sur une machine
occupée, arbre propre, sortie hors de l'arbre, sorties brutes effacées ensuite (DEC-131) :

```text
T3DD_BENCH_COOLDOWN_SECONDS=0 T3DD_BENCH_WAIT_LIMIT_SECONDS=0 \
T3DD_PREP_REVEIL_SERIES=paced,control,control-saturated T3DD_PREP_REVEIL_CONTROL_WHEN=always \
T3DD_PREP_REVEIL_CANDIDATES=A1,B1,T T3DD_PREP_REVEIL_WAKES=200 T3DD_PREP_REVEIL_RATES=1000 \
T3DD_PREP_REVEIL_WARMUP=5 T3DD_PREP_REVEIL_RUNS=2 \
cargo run --locked --manifest-path bench/prep-commandes-reveil/Cargo.toml \
  --target-dir target/bench/prep-commandes-reveil -- --trial --output <fichier hors de l'arbre>
```

31 s en tout, dont 19 s de lancement. Il a montré que `always` donne une série de contrôle à A1
et B1 sur les deux charges, jamais à T ; que chaque série de contrôle tourne en alternance avec sa
reprise en `economy` (reprise puis contrôle au lancement 0, contrôle puis reprise au lancement 1) ;
que `dec_130` lit le contrôle contre sa reprise, avec le pas de l'horloge (41 ns), et publie la
pression thermique après chaque lancement des deux ; qu'une contention retirée des séries le
dit ; et que, sans comptage, les formes disent `not measured`, liste comprise. Aucun chiffre de
cet essai n'est une mesure.

Le 2026-11-18 à 22 h 19 (UTC), sur le commit `abe5865` (le choix des séries et le contrôle
sur cœurs saturés), en Rust 1.100.0, depuis la session d'un agent, sur une machine occupée
(charge de 456 % après le lancement), arbre propre, sortie hors de l'arbre,
sorties brutes effacées ensuite (DEC-131) :

```text
T3DD_BENCH_COOLDOWN_SECONDS=0 T3DD_BENCH_WAIT_LIMIT_SECONDS=0 \
T3DD_PREP_REVEIL_SERIES=paced,control,control-saturated T3DD_PREP_REVEIL_CANDIDATES=A1,B1,T \
T3DD_PREP_REVEIL_WAKES=200 T3DD_PREP_REVEIL_RATES=1000 T3DD_PREP_REVEIL_WARMUP=5 \
T3DD_PREP_REVEIL_RUNS=2 T3DD_PREP_COMMANDES_SIM_RATE_HZ=1000000 \
cargo run --locked --manifest-path bench/prep-commandes-reveil/Cargo.toml \
  --target-dir target/bench/prep-commandes-reveil -- --trial --output <fichier hors de l'arbre>
```

Un pas de 1 µs (`T3DD_PREP_COMMANDES_SIM_RATE_HZ=1000000`) y force les séries de contrôle sur
cœurs saturés : aucune série saturée ne tient sous un pas aussi court. 11 s en tout, dont 10 s
de lancement. Il a montré que seul le build chronométré se construit ; que les réveils cadencés
tournent sur les deux charges sans contention, ni comptage, ni repos (`not run`) ; que les
séries de contrôle tournent sur cœurs libres (la machine était occupée) et sur cœurs saturés,
pour A1 et B1, jamais pour T ; que chacune est lue contre sa série en `economy` (`dec_130`) ;
que, sans comptage, `allocates` est `null` et `allocations` dit `not measured`, et que le témoin
de sondage dit `not measured` sans les repos. Le nom du résultat d'une variante est vérifié par
un test (`a_choice_of_series_never_takes_the_published_name`) : un essai écrit là où
`--output` le dit. Aucun chiffre de cet essai n'est une mesure.

Le 2026-11-18, après la relecture complète (tour 1), sur le commit `66f4313`, machine occupée
(pression thermique relevée à 2), lancé depuis une session d'agent, arbre propre, à la racine
du dépôt : `T3DD_BENCH_COOLDOWN_SECONDS=0 T3DD_BENCH_ALLOW_COMPILERS=1
T3DD_BENCH_WAIT_LIMIT_SECONDS=0 T3DD_PREP_REVEIL_CANDIDATES=A1,T T3DD_PREP_REVEIL_WAKES=200
T3DD_PREP_REVEIL_RATES=1000 T3DD_PREP_REVEIL_WARMUP=5 T3DD_PREP_REVEIL_LOADS=idle
T3DD_PREP_REVEIL_CONTENTION_CALLS=2000 T3DD_PREP_REVEIL_RUNS=2
T3DD_PREP_REVEIL_ALLOC_WAKES=200 T3DD_PREP_REVEIL_ALLOC_CONTENTION_CALLS=500
T3DD_PREP_REVEIL_REST_FORMS=t T3DD_PREP_REVEIL_REST_CONNECTIONS=0
T3DD_PREP_REVEIL_REST_SECONDS=2 T3DD_PREP_REVEIL_REST_SETTLE_SECONDS=1
T3DD_PREP_REVEIL_REST_RUNS=1 cargo run --locked --manifest-path bench/prep-commandes-reveil/Cargo.toml
--target-dir target/bench/prep-commandes-reveil -- --trial --output <fichier hors du dépôt>`,
sorties brutes effacées ensuite. Ce n'est pas une mesure. Il a montré que l'appel de T
chronomètre désormais son émission (de l'ordre d'un pas de l'horloge), quand celui de A1 laisse
l'émission dehors, et que chaque réveil est vu avec sa latence.

Le 2026-11-18, après les corrections de l'audit (CO-2, CO-8), sur la machine de mesure
occupée par d'autres travaux, lancé depuis une session d'agent, sur le commit `b2ed962` de
`lot/P1-audit-commandes`, en Rust 1.100.0, arbre propre, à la racine du dépôt :
`T3DD_BENCH_COOLDOWN_SECONDS=0 T3DD_BENCH_ALLOW_COMPILERS=1 T3DD_BENCH_WAIT_LIMIT_SECONDS=0
T3DD_PREP_REVEIL_WAKES=200 T3DD_PREP_REVEIL_RATES=120,1000 T3DD_PREP_REVEIL_WARMUP=5
T3DD_PREP_REVEIL_CONTENTION_CALLS=2000 T3DD_PREP_REVEIL_RUNS=2
T3DD_PREP_REVEIL_ALLOC_WAKES=200 T3DD_PREP_REVEIL_ALLOC_CONTENTION_CALLS=500
T3DD_PREP_REVEIL_REST_SECONDS=2 T3DD_PREP_REVEIL_REST_SETTLE_SECONDS=1
T3DD_PREP_REVEIL_REST_RUNS=3 cargo run --locked --manifest-path bench/prep-commandes-reveil/Cargo.toml
--target-dir target/bench/prep-commandes-reveil -- --trial --output <fichier hors du dépôt>`
(les réglages de l'essai ci-dessous), sorties brutes effacées ensuite (DEC-131). Ce
n'est pas une mesure. Il a montré que le build qui compte publie, pour chaque série comptée, les
réallocations à côté des allocations, et que la règle les lit (`allocates`) : aucune candidate
n'en fait, seule C3 alloue (comme avant) ; que l'appel chronométré, l'émission laissée dehors,
et la latence sortent pour chaque candidate, chaque réveil chronométré vu avec sa latence ; et
que les règles sortent. La machine n'était pas au repos et le banc n'était pas au premier
plan : aucun chiffre n'est une mesure, aucun n'est publié.

Le 2026-11-18, avant ces corrections, sur la machine de mesure occupée par d'autres travaux
(compilateurs en marche), lancé depuis une session d'agent, sur le commit `3131ab5` de ce lot (les corrections
de la conformité), en Rust 1.100.0 (DEC-118 ; `result.toolchain` le dit), arbre propre :
`T3DD_PREP_REVEIL_WAKES=200 T3DD_PREP_REVEIL_RATES=120,1000 T3DD_PREP_REVEIL_WARMUP=5
T3DD_PREP_REVEIL_CONTENTION_CALLS=2000 T3DD_PREP_REVEIL_RUNS=2
T3DD_PREP_REVEIL_ALLOC_WAKES=200 T3DD_PREP_REVEIL_ALLOC_CONTENTION_CALLS=500
T3DD_PREP_REVEIL_REST_SECONDS=2 T3DD_PREP_REVEIL_REST_SETTLE_SECONDS=1
T3DD_PREP_REVEIL_REST_RUNS=3 T3DD_BENCH_COOLDOWN_SECONDS=0 T3DD_BENCH_ALLOW_COMPILERS=1
T3DD_BENCH_WAIT_LIMIT_SECONDS=0`, `--trial`, résultat hors de `bench/resultats/` (les sorties
brutes restent dans le dossier brut, ignoré par git). Ce n'est pas une mesure. Il a montré que
les deux builds ont le niveau demandé et comptent ou non les allocations comme voulu ; que
chaque candidate réveille son réveillé et que **chaque réveil chronométré est vu, avec sa
latence** (aucun réveil non vu, une latence par réveil dans chaque série, cœurs libres et
saturés) ; que les réveils en retard sont comptés, sur cœurs libres comme sur cœurs saturés
(la machine était chargée et le banc hors du premier plan, voir « Pièges connus ») ; que les
séries de contrôle en `standard` se lancent et sortent à part ; que la contention se publie
par bloc, sans division, avec la moyenne par appel à part, et que les appels y sont arrondis
au bloc entier (le compteur `calls` le dit) ; que le build qui compte lit les allocations de
chaque candidate, et que seule C3 en fait ; que les formes au repos ont les threads attendus
(« Ce que le banc mesure »), les mêmes à chaque lancement, et publient le temps utilisateur,
le temps système et les changements de contexte forcés de chaque lancement ; qu'aucune série
n'a d'info qui change d'un lancement à l'autre (`info_by_run` absent) ; que
`rules.candidates[].lock` écrit pour A1 que sa lecture date de 1.99.1 ; et que les règles
sortent. La machine n'était pas au repos et le banc n'était pas au premier plan : aucun
chiffre n'est une mesure, aucun n'est publié.

Le 2026-11-17, sur le commit `2b6618a`, en Rust 1.99.1, un lancement
`T3DD_PREP_REVEIL_LOADS=saturated` (machine chargée, mêmes réglages sinon) avait montré que
chaque réveil est vu et que `candidates_that_hold`, `has_a_candidate_that_holds` et
`candidates_that_hold_under_saturated_cores` disent `not measured` pour A, B et C sans cœurs
libres mesurés ; il n'a pas été refait en 1.100.0. Pas une mesure.
