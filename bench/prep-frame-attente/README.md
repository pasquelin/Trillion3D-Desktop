# Banc — prep-frame-attente

Banc préparatoire de P1 (`docs/regles/03-techniques-de-pointe/00-sommaire.md`, « Mesurer avant la
porte »), demandé par l'architecte de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` le 2026-11-17
(`docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md` : la demande fait foi). Il ne mesure que des
appels de la bibliothèque standard et de deux bibliothèques tierces ; il ne contient aucune
logique du moteur et n'entre dans aucune crate. Aucun design de P1 n'étant validé, les formes
comparées vivent dans le banc, comme prototypes de mesure.

| | |
|---|---|
| **Critères couverts** | aucun critère chiffré ; questions Q-W1 à Q-W7 de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` (`[à mesurer : prep-frame-attente, …]`, §3.5, §3.9, §3.10, §6) ; Q-W5 vérifie le seuil de C-5 proposé au §3.10 ; EX-6 lu par le budget de Q-W1, voie par voie (spec 380, `docs/specs/P1-coeur-du-moteur/380-boucle-d-image-mesure-du-reveil/` ; `002-boucle-d-image` A22.6 à A22.8 et `014-decoupage-en-lots.md`, lot `frame-attente-mesure`) : « Mesure du retard du réveil » |
| **Chantier d'introduction** | P1 |
| **Commande** | depuis la racine du dépôt : `cargo run --locked --manifest-path bench/prep-frame-attente/Cargo.toml --target-dir target/bench/prep-frame-attente --` ; sur une machine qui travaille à côté (DEC-103), voir « Mesurer tout de suite sur une machine chargée » ; les remesures de la troisième passe : « Remesures » ; la mesure du lot `frame-attente-mesure` : « Mesure du retard du réveil » |
| **Sortie** | `bench/resultats/P1/prep-frame-attente.json` avec les réglages par défaut ; une variante prend un autre nom (« Remesures ») ; sorties brutes (log du build, un JSON par lancement et ses échantillons, le relevé de `top` de chaque période de la partie C) dans `bench/resultats/brut/prep-frame-attente/<date>/`, ignoré par git |
| **Durée** | mesurée : 10 525 s (175 min) avec les réglages par défaut ; partie A seule, environ 2 h 40 dans une classe, 5 h 20 dans les deux, 3 h 40 en grille réduite dans les deux (« Remesures ») ; partie D seule, quelques minutes (voir « Durée ») ; mesure du retard du réveil, environ 5 h par commande, plus 12 h 30 de deuxième passe dans la commande 2, soit environ 27 h 30 pour les trois commandes (estimée), en morceaux de 2 à 70 min qui se reprennent (« La lancer en morceaux ») |

**Résultats publiés** : `bench/resultats/P1/prep-frame-attente.json`, versé par le commit
`838186d` (mesure du commit `51bdf39`), dépouillé dans
`docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md`, « Dépouillement de `prep-frame-attente`, parties A
à D ». Ses chiffres valent pour la machine de mesure de ce jour-là seulement : elle n'est pas
une machine de référence (DEC-148), et aucun chiffre d'une plateforme ne vaut pour une autre.

## La question que le banc tranche

Comment le conducteur de frame attend une échéance sur macOS, sans attente active ni verrou,
et ce que coûte son réveil par un autre thread (`frame.wait.method`,
`frame.wait.spin_margin_us`, `WakeHandle`) ; ce que coûte un processus qui dort, pour vérifier
le seuil de C-5 ; et le débit mémoire du processeur, pour chiffrer en temps ce que le §3.9 du
design chiffre en octets.

## Ce que le banc mesure

Quatre parties, chacune dans un processus à part du programme mesuré (`timed/`) :

- **A — précision et coût d'une attente** : le retard au réveil de chaque forme d'attente, à
  des échéances relatives et sur une grille absolue, sous trois charges ; les réveils en
  avance ; le temps CPU du thread qui attend ; pour W3, la part du temps passée à tourner.
- **B — réveil par un autre thread** : la latence du réveil d'un conducteur qui attend sans
  échéance, et le coût de l'appel côté réveilleur, conducteur endormi et éveillé, réveilleur
  inoccupé et occupé.
- **C — le coût d'un processus qui dort** : le temps CPU par seconde d'un processus dont un
  seul thread attend, par W1, des échéances périodiques, et ses réveils par seconde vus du
  système.
- **D — débit mémoire du processeur** : le temps d'une passe D1 (« processeur à chaque
  image ») et D2 (publication), de 10³ à 10⁶ entités, sur 1 à N threads.

Puis il lit chaque question contre ses seuils (`result.questions`, voir « Questions et règles
de décision »). Il donne les chiffres et dit si chaque seuil est tenu ; l'architecte décide.

Par défaut, il ne pose aucune classe de qualité de service, comme la demande le dit ; la
remesure que Q-W2 demande mesure, dans les mêmes lancements, la partie A sur un thread qui
attend sans classe posée et sur un autre en classe la plus haute, et les lit l'un contre
l'autre (`T3DD_PREP_FRAME_A_CONDUCTOR_CLASSES=unset,critical`, « Remesures »), la classe posée
par `gdt-cpus`, la bibliothèque que retient `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` et qui la pose sans `unsafe` chez
nous. Depuis le lot `frame-attente-mesure` (spec 380), le banc mesure aussi les voies sans
`unsafe` de `002-boucle-d-image` A22.7 : la classe `critical` posée (A1), la marge active de W3
dans cette classe (A2), l'attente sur un sémaphore de la bibliothèque de répartition d'Apple
(W5, A2'), et les politiques POSIX à priorité fixe `fifo` et `round-robin` (A4'). Les threads
de charge prennent la classe qu'un réglage leur donne (`T3DD_PREP_FRAME_A_LOAD_CLASSES`) : la
charge de threads de même classe que le conducteur se mesure ainsi (« Mesure du retard du
réveil »). Il ne mesure pas : la cadence d'affichage (P2) ;
`std::thread::sleep_until` (instable sur 1.99.1 d'après la demande, et toujours en 1.100.0 :
un essai de compilation du 2026-11-17 rend l'erreur E0658, `thread_sleep_until`, issue
113752) ; l'attente absolue du noyau d'Apple et la politique de thread « à contrainte de
temps » (appel C). Il ne mesure pas non plus un code du moteur : le coût réel de la
publication et de l'interpolation se mesure après l'implémentation (`bench/frame-pipeline`,
§12 du design).

### Formes d'attente (partie A)

| Id du banc | Id de la demande | Attente jusqu'à l'échéance | Réveillable |
|------------|------------------|-----------------------------|:---:|
| `W1` | W1 | `std::thread::park_timeout(échéance − maintenant)` | oui |
| `W2` | W2 | `std::thread::sleep(échéance − maintenant)` (témoin) | non |
| `W3-25`, `W3-50`, `W3-100`, `W3-200`, `W3-500` | W3, marges 25 à 500 µs | W1 jusqu'à `échéance − marge`, puis une boucle `std::hint::spin_loop()` qui relit `Instant::now()` et une valeur atomique « réveil demandé » (lecture relâchée) | oui |
| `W4-default` | W4, `SpinSleeper::default()` | `spin_sleep` : `sleep_until(échéance)` ; sous macOS, `std::thread::sleep` (comme W2, pas `park_timeout` comme W3) jusqu'à `échéance − 125 µs`, puis boucle qui relit `Instant::now()` et **cède le cœur** (`yield_now`) — le défaut lu et relevé à chaque build (`result.compiled.spin_sleep_default`) | non |
| `W4-spin-hint` | W4, `SpinStrategy::SpinLoopHint` | le même sommeil, puis boucle `spin_loop()` | non |
| `W5` | A2' de `002-boucle-d-image` A22.7 | `DispatchSemaphore::wait(DispatchTime::try_from(échéance − maintenant))` de `dispatch2`, sur un sémaphore à 0 propre au thread qui attend, fait à la naissance de ce thread, avant toute attente chronométrée, même avec `T3DD_PREP_FRAME_A_WARMUP_WAITS=0` ; sous les systèmes d'Apple seulement, refusée ailleurs | oui : la primitive se réveille par `signal` ; le banc ne la réveille pas |
| `W6` | A3 de `002-boucle-d-image` A22.7, sans `unsafe` | `Kqueue::kevent` de `nix` : une minuterie à un coup (`EVFILT_TIMER`, `EV_ONESHOT`) de `échéance − maintenant`, demandée sans la marge du système (`NOTE_CRITICAL`), sur une file d'événements propre au thread qui attend, faite à sa naissance ; sous les systèmes d'Apple seulement, refusée ailleurs | oui : la file se réveille par un événement de l'utilisateur (`EVFILT_USER`) ; le banc ne la réveille pas |

Règle commune à toutes les formes, pour l'équité : si l'appel qui dort revient avant
l'instant qu'on lui a demandé, c'est **un réveil en avance** ; il est compté (avec son
avance), et l'appel est refait pour ce qui reste. Le retard se mesure toujours de la même
façon : `Instant::now()` au retour de la forme, moins l'échéance. Pour W3, l'instant demandé
au sommeil est `échéance − marge` ; la boucle active qui suit ne revient jamais en avance.
W2 et W4 ne reviennent jamais en avance d'après leur source ; elles passent par la même règle.
W6 passe aussi par cette règle. W5 aussi : son délai, écrit par la bibliothèque en temps absolu de la machine, peut tomber un pas
d'horloge avant l'échéance lue par `Instant` ; le retour est alors compté en avance et refait.
Personne ne signale le sémaphore pendant la mesure : chaque attente finit à son délai, comme W1
quand personne ne la réveille.

### Réveils (partie B)

| Id | Le conducteur attend par | Le réveilleur appelle |
|----|--------------------------|-----------------------|
| B1 | `std::thread::park()` | `Thread::unpark` |
| B2 | `Receiver::recv_timeout` sur `std::sync::mpsc::sync_channel(n)`, n = 1 par défaut | `SyncSender::try_send(())` |
| B3 | `Condvar::wait` sur un `Mutex<bool>`, sans échéance, tant que le drapeau est faux | pose le drapeau sous le verrou, le rend, puis `notify_one` |
| B1F | `std::thread::park()` sur un drapeau : échange le drapeau à faux juste avant de se garer et à chaque retour, ne compte un réveil que drapeau levé | écrit un `AtomicBool` (`SeqCst`), puis `Thread::unpark` |
| B1F-store | comme B1F | écrit le drapeau seul, chronométré ; puis, hors de la mesure, `Thread::unpark` quand le conducteur dort, pour que la série finisse |

B1F est l'attente du conducteur du moteur sur son drapeau (`002-boucle-d-image` A32.3),
ligne pour ligne : un retour de `park` sans le drapeau (un jeton laissé par un autre réveil, ou
un retour du système) est compté (`spurious_returns`) et suivi d'un nouveau `park`.
B1F-store ne mesure que le coût de l'écriture neuve côté réveilleur : sa latence n'est pas lue
(`latency_ns` à `null`), son réveil venant d'un appel hors de la mesure. **Q-W4 ne lit que des
réveils** (B1, B2, B3, B1F) : B1F-store, qui ne réveille rien et serait la série la moins chère,
n'entre jamais dans sa comparaison, quelle que soit `T3DD_PREP_FRAME_B_WAKES_COMPARED`.

B1 et B3 attendent sans échéance, chacun dans sa meilleure forme : aucune minuterie armée puis
annulée n'entre dans leur latence. B2 garde `recv_timeout`, que la demande impose ; son délai
(1 s par défaut) ne sert qu'à ne jamais rester bloqué. Un retour sans réveil (un retour de
`park` ou de `wait` sans le jeton ou le drapeau, un délai de B2 écoulé) est compté
(`spurious_returns`) et le conducteur se rendort.

### Dépendances

| Paquet | Version | Où | Licence (toute la chaîne, options comprises) |
|--------|---------|----|----------------------------------------------|
| `spin_sleep` | 1.3.3 | `timed/` (W4) | Apache-2.0 ; sous Windows seulement : `windows-sys` 0.61.2, `windows-link` 0.2.1 (MIT OR Apache-2.0) |
| `cpu-time` | 1.0.0 | `timed/` (temps CPU d'un thread : A ; du processus : C) | MIT/Apache-2.0 ; `libc` 0.2.191 (MIT OR Apache-2.0) ; sous Windows seulement : `winapi` 0.3.9 et ses deux paquets d'appoint (MIT/Apache-2.0) |
| `serde_json` | 1.0.157 | les deux projets | MIT OR Apache-2.0 (et ses dépendances, déjà admises) |
| `gdt-cpus` | 0.2606.1 | `timed/` (la classe du thread qui attend, partie A, quand un réglage la demande) | MIT OR Apache-2.0 ; `raw-cpuid` 11.6.0 (MIT), `bitflags` 2.13.2 (MIT OR Apache-2.0) ; sous Windows seulement : `windows` 0.62.2 et ses paquets (MIT OR Apache-2.0) |
| `objc2-foundation`, `objc2` | 0.3.2, 0.6.5 | `timed/`, sous macOS seulement (la classe relue, `NSThread`) | MIT ; `objc2-encode` 4.1.0 (MIT) |
| `thread-priority` | 3.1.1 | `timed/`, sous Unix seulement (les classes `fifo` et `round-robin` : `set_thread_priority_and_policy`, `thread_schedule_policy_param`) | MIT ; `bitflags` 2.13.2, `cfg-if` 1.0.5, `log` 0.4.35 (MIT OR Apache-2.0), `rustversion` 1.0.23 (MIT OR Apache-2.0), `libc` ; la version du moteur |
| `dispatch2` | 0.3.1 | `timed/`, sous les systèmes d'Apple seulement (W5 : `DispatchSemaphore::new`, `wait`), sans ses options par défaut, avec `std` | Zlib OR Apache-2.0 OR MIT ; la version du `Cargo.lock` du moteur (DEC-249) |
| `nix` | 0.32.0 | `timed/`, sous les systèmes d'Apple seulement (W6 : `Kqueue::new`, `kevent`), option `event` seule ; la constante `NOTE_CRITICAL` vient de `libc`, que `nix` redonne | MIT ; `cfg_aliases` 0.2.2 (MIT) ; la version du moteur (`Cargo.toml` racine) |
| `bench-runner` | `bench/shared/` | la commande ; `timed/`, pour la règle du bruit et le pas de l'horloge (`noise_gap`, `clock_step_ns`) | celle du dépôt |
| `t3dd_apple_process_energy` | `crates/t3dd_apple_process_energy/` | `timed/`, sous macOS seulement (B8 : l'énergie du processus, `process_energy_nj`) ; crate-frontière du moteur, `libc` 0.2.191 | celle du dépôt ; `libc` : MIT OR Apache-2.0 |

Les paquets du registre sont épinglés (`=`), et toute la chaîne figée par les deux
`Cargo.lock` ; `cargo deny check bans licenses sources` passe sur les deux projets
(`tools/check.sh bench`). `cpu-time` lit le temps CPU par
`clock_gettime(CLOCK_THREAD_CPUTIME_ID)` et `CLOCK_PROCESS_CPUTIME_ID` ; le banc ne le lit
que hors des appels mesurés (avant et après une tranche d'attentes). La demande laissait le
choix entre `cpu-time` et `ps` : `ps` donne le temps CPU au centième de seconde, trop
grossier pour 1 ms par seconde sur 60 s.

## Charge

### Partie A

| Charge | Ce qui tourne à côté du thread qui attend | Réglage |
|--------|--------------------------------------------|---------|
| `A-repos` | rien | — |
| `A-charge` | 8 threads de calcul pur | `T3DD_PREP_FRAME_A_LOAD_THREADS` |
| `A-charge-12` | autant de threads de calcul que la machine en exécute à la fois (`available_parallelism` : 12 sur la machine de mesure, « tous les cœurs pris », DEC-105) | `T3DD_PREP_FRAME_A_FULL_LOAD_THREADS`, `auto` par défaut |

**Classe des threads de charge** (`T3DD_PREP_FRAME_A_LOAD_CLASSES`, `unset` par défaut) : le
thread de charge k prend la classe k modulo le nombre de classes données, et la pose à sa
naissance par le même chemin que les threads qui attendent (`class.rs`). `critical` donne une
charge de même classe que le conducteur du moteur ; `unset,critical` donne une charge mêlée,
moitié de chaque classe. Chaque lancement écrit, par thread de charge, la classe demandée, posée
et relue (`result.a[].result.load_classes`). Une classe refusée par le système arrête le
lancement. `A-repos` n'a aucun thread de charge : la classe n'y change rien.

Un thread de calcul fait une suite de multiplications et d'additions entières sur ses
registres (un pas congruentiel suivi d'un mélange par décalage, que le compilateur ne peut ni
replier ni vectoriser), regarde un drapeau d'arrêt tous les 4 096 pas : aucune allocation,
aucun accès mémoire hors de sa pile, aucun appel au système. Les threads de charge partent
avant la mesure, puis la mesure attend `T3DD_PREP_FRAME_A_SETTLE_MS` (2 s) que la fréquence
monte. Chaque charge est un lancement à part du programme mesuré, et les conditions de la
machine sont relevées après chacune.

**Échéances relatives** : 0,5 ; 1 ; 4 ; 8,333 ; 16,667 ; 33,333 ; 100 ms
(`T3DD_PREP_FRAME_A_DEADLINES_NS`, en nanosecondes entières). L'échéance d'une attente est
`Instant::now() + d`, lue juste avant l'attente. Par forme et par échéance,
`T3DD_PREP_FRAME_A_WAITS` attentes (1 000), au plus ce qui tient dans
`T3DD_PREP_FRAME_A_SERIES_LIMIT_S` (40 s) : 400 attentes à 100 ms, 1 000 partout ailleurs.
Un p99,9 demande 1 000 attentes : une série qui en a moins (100 ms par défaut, ou une échéance
ou une grille réglée plus courte) publie son p99,9 à `null` et le dit
(`under_sampled_for_p99_9`) ; ses autres centiles restent publiés.

**Grille absolue** : 30, 60, 120, 144 et 240 Hz (`T3DD_PREP_FRAME_A_GRID_HZ`) pendant 60 s
(`T3DD_PREP_FRAME_A_GRID_SECONDS`) par forme et par charge. L'échéance n est
`t0 + n · 10⁹ / f` nanosecondes, calculée depuis n à chaque fois en entiers, jamais par une
somme de pas : la grille elle-même ne dérive pas, ce qui dérive vient de l'attente. Aucune
cadence d'écran n'est supposée (DEC-105). Une échéance déjà passée au retour de la
précédente est attendue quand même (retour immédiat) et comptée manquée si son retard
atteint ou dépasse un pas.

**Deuxième passe** (spec 380) : après ces lancements, sous la seule charge de même classe
(chaque thread de charge en `critical`), la voie choisie tourne encore, seule, avec
`T3DD_PREP_FRAME_A_SECOND_PASS_WAITS` attentes (10⁵) dans chaque série, échéance relative et
grille. C'est, témoins à part, la voie de moindre coût qui tient le budget de Q-W1 (« Mesure du
retard du réveil »).

### Partie B

Une série par réveil (B1, B2, B3, B1F, B1F-store), par état du réveilleur et par état du
conducteur :
`T3DD_PREP_FRAME_B_WAKES` réveils gardés (10⁵), plus `T3DD_PREP_FRAME_B_WARMUP_WAKES` (100)
écartés au début de chaque tour.

- **Réveilleur inoccupé** (`idle`) : entre deux réveils, il dort
  `T3DD_PREP_FRAME_B_SETTLE_US` (200 µs) par `std::thread::sleep`, puis réveille.
- **Réveilleur occupé** (`computing`) : il calcule pendant le même temps (la boucle des
  threads de charge), puis réveille, comme un worker qui finit un lot.
- **Conducteur endormi** (`asleep`) : il dit qu'il est prêt, puis attend ; les 200 µs du
  réveilleur lui laissent le temps d'entrer dans le noyau. Le réveilleur écrit l'heure et le
  numéro du réveil, puis appelle. Un réveil trouvé émis avant que le conducteur attende est
  compté hors échauffement (`issued_before_waiting`) et sa latence écartée ; comme le numéro
  part avant l'appel, le conducteur qui le voit attend pour de bon ce que l'appel laisse (le
  jeton, le message, le drapeau) au lieu de le prendre sans attendre.
- **Conducteur éveillé** (`awake`) : il tourne sur le numéro du réveil ; le réveilleur
  appelle, **puis** écrit le numéro ; le conducteur prend ce que l'appel a laissé (le jeton,
  le message, le drapeau) sans attendre, et se dit prêt pour le suivant.

Les trois valeurs que le réveilleur et le conducteur se partagent (`issued`, le numéro du
dernier réveil émis ; `ready`, celui que le conducteur attend ; `sent_at`, l'heure du réveil)
sont chacune seules sur une ligne de cache de 128 octets ; le verrou, la variable de condition
et le canal de B2 sont ceux de la bibliothèque standard, tels quels. Les états du réveilleur
et du conducteur se règlent (`T3DD_PREP_FRAME_B_WAKER_STATES`,
`T3DD_PREP_FRAME_B_CONDUCTOR_STATES`) ; par défaut, les quatre combinaisons.

### Partie C

Périodes : aucune (attente sans fin, `park()`), 10 s, 1 s, 100 ms, 16,667 ms, 8,333 ms
(`T3DD_PREP_FRAME_C_PERIODS_NS`, `none` pour « aucune »), 60 s chacune
(`T3DD_PREP_FRAME_C_SECONDS`). Les échéances sont sur une grille `t0 + n · période`. Les
périodes passent dans un ordre tiré de la graine (`T3DD_PREP_FRAME_SEED`) : « aucune », à
laquelle Q-W5 compare toutes les autres, n'est pas toujours la première.

Le processus a deux threads : celui qui attend, et le fil principal, bloqué sur la lecture de
son entrée. La commande et lui se parlent par une ligne : `ready` dès que le thread qui attend
est lancé (lancé ne veut pas dire qu'il attend déjà : la pause qui suit le couvre) ; la
commande attend `T3DD_PREP_FRAME_C_SETTLE_S` (2 s) puis écrit `start` ; le
processus lit son temps CPU (`CLOCK_PROCESS_CPUTIME_ID`) et le compte des retours de son
thread, répond `started` et se rebloque ; la commande lance
`top -l <60/intervalle + 1> -s <intervalle> -c e -pid <pid> -stats pid,cpu,csw,idlew,instrs,cycles`
(intervalle : `T3DD_PREP_FRAME_C_TOP_INTERVAL_S`, 1 s, qui doit diviser la durée : sinon `top`
verrait moins de secondes qu'annoncé, et la commande refuse le réglage), puis écrit `stop` ;
le processus relit son temps CPU et son compte, écrit son résultat en une ligne JSON et finit.
Entre `start` et `stop`, seul le thread qui attend se réveille. Les conditions de la machine
de chaque période sont relevées une fois le processus fini, pour qu'elles ne le comptent pas
parmi les programmes qui tournent.

**Réveils vus du système** : `top` en mode absolu (`-c e` : les comptes depuis le début du
processus), colonne `CSW` (changements de
contexte du processus) : (dernier − premier) / durée entre le premier et le dernier
échantillon, lue sur les lignes d'heure de `top` (à la seconde ; la première attente de
`top` dure plus que les autres). La colonne `IDLEW` (réveils d'un cœur au repos) est relevée
de même, `INSTRS` et `CYCLES` telles que `top` les écrit (par intervalle). Pourquoi `CSW` et
pas `IDLEW` : à l'essai, sur une machine occupée, `IDLEW` n'a pas bougé pour un processus
réveillé à chaque période, alors que `CSW` suivait les réveils ; `IDLEW` ne compte que les réveils d'un cœur qui dormait. Les deux sont publiés ; le compte de retours du
thread, vu de l'intérieur, aussi (`thread_returns_per_second`).

### Partie D

Données tirées par SplitMix64 à la graine `T3DD_PREP_FRAME_SEED` : positions dans
±10 km (`f64`), rotations unitaires (`f32`), échelles dans [0,5 ; 2] (`f32`) (voir
« Constantes de la charge »).

| Passe | Lit par entité | Écrit par entité | Calcul |
|-------|---------------:|-----------------:|--------|
| D1 | 2 × 52 octets : deux états en colonnes (positions `f64` ×3, rotation `f32` ×4, échelle `f32` ×3) | 40 octets en colonnes (position `f32` ×3, rotation, échelle) | interpolation à `t = 0,375` : position en `f64` puis `f32`, rotation par interpolation linéaire normalisée (chemin court), échelle linéaire |
| D2 | 56 octets en colonnes (un état et un index `u32`) | un enregistrement de 64 octets aligné sur 16 (index, drapeaux, position en partie haute et basse `f32`, rotation, échelle, réserve), dans un tampon préalloué | copie et découpe de la position |

Tailles : 10³, 10⁴, 10⁵, 10⁶ entités (`T3DD_PREP_FRAME_D_SIZES`). Threads : de 1 à
`available_parallelism` (`T3DD_PREP_FRAME_D_THREADS`, `auto`) ; le nombre de workers de
frame (`T3DD_PREP_FRAME_D_FRAME_WORKERS`, `auto` = les cœurs performance,
`hw.perflevel0.logicalcpu`, DEC-108 Q4) est toujours mesuré. Les entités sont coupées en
plages disjointes, une par thread, dans `std::thread::scope` ; les threads vivent tout un
tour d'une série et tournent sur un compteur entre deux passes, sans verrou ; le fil
principal prend la première plage, lance chaque passe et attend la fin de toutes. Un
échantillon est le temps de ses passes divisé par leur nombre. Les plages sont égales, comme
la demande le veut : au-delà de 8 threads (les cœurs performance de la machine de
mesure), une plage tombe sur un cœur efficacité, plus lent, et la passe entière va à son
pas.

**La demande compte 52 + 52 + 40 = 144 octets par entité pour D1 ; le §3.9 du design compte
≈ 152 octets** (l'index de l'état et le pas du dernier état en plus). Le banc suit la
demande ; le résultat écrit les octets lus et écrits par passe, et le débit, pour qu'on
ramène le temps à 152 octets.

## Protocole

- **Machine.** La machine de mesure du moment (`docs/regles/08-machine-de-reference.md`),
  qui n'est pas une machine de référence (DEC-148) : ses chiffres ne valent que pour elle ;
  ce que le banc relève d'elle (modèle, OS, secteur, mode d'énergie, pression thermique, charge,
  programmes qui tournent) et les conditions qu'il exige avant de mesurer sont ceux de
  `bench/shared/` (sa fiche, `bench/shared/README.md`), écrits dans le résultat.
- **Exécutions.** Une seule exécution de la commande fait la mesure : un build, le lancement
  `--describe` qui dit pour quoi le programme a été compilé, puis 3 lancements du programme
  mesuré pour A (un par charge), 1 pour B, 6 pour C (un par période), 1 pour D, soit 11
  lancements avec les réglages par défaut (le nombre suit les réglages des charges et des
  périodes). Dans chaque lancement, les séries et leurs tours sont décrits plus bas.
- **Toolchain.** Rust 1.100.0 (DEC-118), `rust-version = "1.100"` dans les deux manifestes.
  Écart à la demande, qui dit 1.99.1 (écrite avant DEC-118).
- **Où vit le banc.** Deux projets Cargo autonomes, chacun avec sa table `[workspace]`, hors
  du workspace du moteur :
  - `bench/prep-frame-attente/` : la commande ; elle ne dépend que de `bench/shared/` et de
    `serde_json`, et porte tous les réglages et leurs défauts (`src/settings.rs`), la lecture
    des questions (`src/rules.rs`) et le relevé de `top`.
  - `bench/prep-frame-attente/timed/` : le programme mesuré (`prep-frame-attente-timed`),
    une partie par lancement ; il ne reçoit que des réglages déjà lus (`--params`) et n'a
    aucun défaut à lui.
  - `bench/shared/` : la partie « machine » commune (verrou « un seul banc à la fois »,
    refus, pause, attente du calme, conditions avant et après, masquage des chemins, un seul
    JSON) : sa fiche, `bench/shared/README.md`. Ce banc s'en sert sans la changer.

  Chacun porte les lints du workspace (`unsafe_code = "forbid"`), et son `Cargo.lock` est
  committé ; l'étape nommée `tools/check.sh bench` les contrôle.
- **Build.** Un seul, en profil `release` du moteur redit dans `timed/Cargo.toml`
  (`opt-level = 3`, `lto = "fat"`, `codegen-units = 1`, `panic = "abort"`, `strip`), **au
  niveau de CPU de la machine de mesure, lu sur elle** et non supposé, comme la demande le veut
  (DEC-148) : le niveau que le compilateur du banc donne à `native` (`rustc --print
  target-cpus`, « (currently … ) », lu par `machine_cpu` de `bench/shared`), `apple-m2` sur le
  M2 Max de la mesure actuelle, posé pour l'hôte lu lui aussi (ligne `host:` de `rustc -vV`) :
  `--config 'target."<hôte>".rustflags=["-C","target-cpu=<niveau lu>"]'`,
  `target."aarch64-apple-darwin".…` sur cette machine (`CpuLevel::rustflags_config` ; l'hôte
  entre guillemets reste une seule clé). Les extensions qui font foi sont celles de `native`
  lui-même (`rustc --print cfg -C target-cpu=native`), pas celles de son nom : quand elles
  diffèrent (machine virtuelle qui masque une extension, extension coupée par le
  microprogramme, puce hybride), la clé ajoute `"-C","target-feature=+…,-…"` pour exactement
  l'écart, que le résultat publie (`result.cpu_level.feature_gap`, vide sur cette machine). Le
  build a ainsi les extensions de `native` que le compilateur nomme (`--print cfg` ne liste pas
  les extensions instables, les `amx-*` par exemple), par une ligne qui ne dit pas `native` et
  se rejoue telle quelle ; un test de `bench/shared` (`the_level_of_this_machine_is_read`)
  vérifie sur la machine que le nom plus l'écart rendent ces extensions-là. Un autre test de
  `bench/shared` (`cargo_takes_the_config_as_written`) vérifie seulement que Cargo accepte cette forme de
  `--config` ; que le niveau agisse, c'est le contrôle du build, ci-dessous, qui le vérifie à
  chaque lancement. Les clés du profil sont redites par `--config`, comme dans `prep-maths`, et
  un test vérifie qu'elles sont celles du manifeste ; toutes sauf `strip`, qui retire les
  symboles une fois le programme construit et ne change aucune instruction (le test la saute).
  Sans instrumentation (DEC-094). La commande refuse (sortie 2) une variable qui changerait le
  build derrière ces `--config` et relève celles qui le situent (`bench/shared/README.md`, « Les listes de variables, communes avec `xtask` ») ;
  les deux listes sont celles de `bench-runner`, les seules, que `xtask` prend aussi, et
  les variables relevées sont écrites triées par nom. Après le build, le
  programme dit pour quoi il a été compilé (`--describe`), et le lancement s'arrête en disant
  pourquoi si l'une de ces règles manque : son architecture est celle de l'hôte ; chacune des
  extensions qu'il relève (NEON, `bf16`, `i8mm` pour aarch64 ; `sse2`, `sse4.2`, `avx2`, `fma`,
  `avx512f` pour x86-64) est présente si et seulement si `native` l'a, c'est-à-dire le niveau
  lu plus son écart (`rustc --print cfg -C target-cpu=native`) ; l'une
  d'elles au moins est présente ; aucune assertion de débogage. Les trois premières règles sont
  le contrôle commun de `bench/shared` (`CpuLevel::check_described`), le même que celui des
  bancs de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` ; la dernière est propre au banc. Depuis le lot de nettoyage du
  2026-11-19, leurs messages sont ceux du contrôle commun : « the program describes no target
  features » (avant : « the timed program reports no target features ») ; « these features are
  not as the level <nom> with its gap [<écart>] sets them: … » (avant : « … not as native (the
  level <nom> plus its gap [<écart>]) sets them: … ») ; « none of the features the program
  describes (…) is on at the level <nom> with its gap: the check would check nothing; describe
  one of this architecture » (avant : « … the timed program reports (…) is on in native (the
  level <nom> plus its gap): … report one of this architecture in `--describe` »). Ce que chaque
  règle garde, exactement :
  - **l'architecture** : un programme construit pour une autre machine ;
  - **« l'une au moins présente »** : une liste relevée qui ne couvrirait pas l'architecture,
    où toutes les extensions seraient absentes des deux côtés et le « si et seulement si » ne
    vérifierait rien. Elle **ne prouve pas** que le niveau a agi : NEON et `sse2` sont
    présents à tout niveau ;
  - **le « si et seulement si »** : il prouve que le niveau a agi **seulement** sur les
    extensions relevées que `native` (le niveau lu plus son écart) pose autrement que le niveau
    par défaut du compilateur
    (`rustc --print cfg` sans `target-cpu`), égal aujourd'hui au plancher de
    `.cargo/config.toml` pour `aarch64-apple-darwin` (`apple-m1`), par coïncidence ; un test
    (`the_floor_of_the_repository_is_the_compiler_s_default`) échoue le jour où le plancher posé
    pour l'hôte diffère du défaut du compilateur. Il ne lit que la table `[target.<hôte>]` (ou
    `[target."<hôte>"]`) de `.cargo/config.toml`, et passe sans rien vérifier s'il n'y trouve
    pas de `target-cpu`. Le résultat le dit :
    `result.cpu_level.level_checked_against_default` (vrai s'il y en a au moins une) et
    `features_differing_from_default` (lesquelles ; `bf16` et `i8mm` pour `apple-m2` sur cette
    machine). Faux, le contrôle ne distingue pas `native` (le niveau lu plus son écart) du
    défaut, et le résultat ne prouve pas que le niveau a agi (sur un M1, par exemple, `native`
    vaut le défaut) ; le lancement continue, et une ligne le dit sur la sortie d'erreur (« the
    check cannot tell native (the level … plus its gap) from the default: no reported feature
    differs »). Depuis le 2026-12-07, ce que le programme dit avoir reçu (`--describe`,
    `result.compiled`) porte aussi sa stratégie de panique (`panic`) : un champ de plus, rien
    de mesuré ne change.

  L'hôte, le niveau, l'architecture, les extensions du niveau et celles du défaut, et la
  commande qui a lu chacun sont écrits dans le résultat (`result.cpu_level`). La règle du bruit
  n'a qu'une source, une fonction de `bench/shared` que la commande et le programme mesuré
  appellent tous deux : rien à comparer. Ce que le niveau change ici : rien pour les attentes
  (appels au système) ; pour D, que le code vectorisé soit le même à `apple-m1` et à `apple-m2`
  n'est **pas vérifié** (aucun build n'a été comparé).
  **La question du niveau, posée à l'auteur de la demande, a reçu sa réponse** (demande
  corrigée le 2026-11-19, `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md`, lignes 6 à 18) : le
  niveau de la machine de mesure, lu sur elle (DEC-148), et non `apple-m1`, le niveau du dépôt.
  La mesure versée (`bench/resultats/P1/prep-frame-attente.json`, mesure du commit `51bdf39`)
  a tourné en `apple-m1`, ce que son `result.build` et son `result.compiled` disent ; les
  remesures (A en classe de qualité de service, D au calme) tournent au niveau lu.
- **Ordre.** Les parties dans l'ordre de `T3DD_PREP_FRAME_PARTS` (A, B, C, D) ; A une charge
  après l'autre ; C dans un ordre de périodes tiré de la graine ; les conditions de la machine
  sont relevées après chaque lancement (`conditions_after`).
- **Équité dans A.** Les attentes tournent sur des threads que le programme mesuré fait pour
  la partie, un par classe demandée (« Qualité de service »), comme le moteur fait son
  conducteur ; toutes les formes tournent sur chacun, avec le même code de mesure, sous la même
  charge. Aux échéances relatives, elles prennent leur tour **par tranches** de
  `T3DD_PREP_FRAME_A_ROUND_WAITS` attentes (20), dans un ordre mélangé à chaque tour à partir
  de la graine : une dérive de la machine tombe sur toutes les formes. Avec deux classes,
  chaque forme joue sa tranche dans une classe puis dans l'autre, et la classe qui passe la
  première change à chaque tour (A-B, B-A, A-B…), à partir d'une première classe tirée de la
  graine pour la série et publiée (`first_class`) : chaque classe passe la première aussi souvent
  que l'autre, à un tour près. Le temps CPU (`CLOCK_THREAD_CPUTIME_ID`) et le temps écoulé se
  lisent autour de chaque tranche. Avant chaque série, `T3DD_PREP_FRAME_A_WARMUP_WAITS` (10) attentes de chaque
  forme dans chaque classe, non comptées. Sur la grille, une série doit durer 60 s d'un seul
  tenant (la dérive se lit sur toute la durée) : les formes s'y suivent, dans un ordre mélangé
  pour chaque cadence, et chaque forme joue sa grille entière dans une classe puis dans l'autre ;
  la classe qui passe la première est tirée de la graine une fois pour le lancement, puis avance
  avec l'indice de la forme et celui de la cadence (`first_class`). L'indice de la forme est sa
  place dans la liste des formes du réglage, pas son ordre de passage, mélangé à chaque cadence :
  chaque forme, W1 comprise, passe la première dans une classe puis dans l'autre d'une cadence à
  la suivante, et, à une même cadence, deux formes d'indices voisins commencent l'une par une
  classe, l'autre par l'autre, où que le mélange les place. Une grille de 60 s ne
  se coupe pas : les deux grilles d'une paire ne tournent pas au même moment, et une dérive de
  la machine entre les deux ne tombe que sur la seconde. La pression thermique avant et après
  chaque grille le dit : une paire dont les deux grilles n'ont pas tourné sous la même pression,
  avant et après, ou dont la pression n'a pas pu être lue (hors de macOS, DEC-148), ne reçoit
  aucun verdict de classe (« Lecture des classes ») ; ce que la
  pression ne voit pas (la charge des autres programmes, un réglage de fréquence) reste une
  limite de la lecture des grilles. C'est la seule partie où les formes ne s'entrelacent pas. Une forme passée tard dans
  une cadence (jusqu'à 36 min après le début des grilles sous une charge) pourrait tourner
  sur une machine plus chaude : chaque grille publie sa place dans sa cadence
  (`position_at_this_rate`) et la pression thermique avant et après elle
  (`thermal_pressure_level_before`, `_after`, lue par `notifyutil` comme les conditions de la
  commande, hors des attentes chronométrées). Le banc ne repasse pas les grilles dans un
  second ordre : cela doublerait les 36 min de grilles de chaque charge (A passerait à plus
  de 4 h), et ces heures de plus sous 8 à 12 threads de calcul feraient chauffer la machine,
  ce que la correction devait éviter ; la pression relevée à chaque grille dit si une forme
  a tourné sur une machine qui avait changé.
- **Équité dans B.** Les réveils prennent leur tour par tranches de
  `T3DD_PREP_FRAME_B_ROUND_WAKES` (10⁴), dans un ordre mélangé ; chaque tranche a un
  conducteur neuf. Le même code entoure les trois appels. Les listes d'une série (coûts,
  latences, paires d'horloge) sont réservées pour toutes ses tranches avant la première :
  aucune ne grandit entre deux réveils.
- **L'horloge.** `Instant` avance par pas ; le banc relève ce pas sur la machine
  (`clock_tick_ns`, plus bas), et la note de Q-W4 le donne tel qu'il l'a mesuré, aucun
  chiffre écrit d'avance. Un appel isolé plus court est donc chronométré au pas près : les
  médianes du coût côté réveilleur avancent par pas entiers. La moyenne, elle, n'a pas ce
  biais (le départ tombe au hasard dans un pas) : le banc publie la moyenne du coût, moins
  la moyenne d'une paire vide de lectures d'horloge mesurée sur le même thread
  (`clock_pair_ns`, `T3DD_PREP_FRAME_B_CLOCK_PAIRS` par tour, écrit
  `bench_settings.b.clock_pairs`). Q-W3 et Q-W4 lisent un seul coût corrigé par série : la
  moyenne des `T3DD_PREP_FRAME_B_KEPT_PERCENT` (99) % d'appels les moins chers, moins la
  même moyenne des paires vides (`waker_cost_lowest_mean_less_clock_ns`), la moyenne de tous
  les appels publiée à côté (voir « Comment le banc lit chaque règle », Q-W3). Le pas de
  l'horloge est relevé au début de la partie (`clock_tick_ns`) par la fonction commune de `bench/shared` (`clock_step_ns` : l'horloge lue d'affilée jusqu'à ce
  qu'elle ait changé `T3DD_PREP_FRAME_TICK_CHANGES` fois, puis la moyenne des changements d'un
  seul pas, ceux d'au plus 1,5 fois le plus petit : une horloge de 24 MHz lue en nanosecondes
  change de 41 ou 42 ns, son pas est 41,67 ns, un réel). Ce
  coût corrigé (`waker_cost_lowest_mean_less_clock_ns`) à zéro ou en dessous (un appel qui
  ne coûte pas plus qu'une paire vide) est dit « sous la résolution de l'horloge ». Q-W3 le
  dit d'une série (`below_the_clock_resolution`, par état de B1) ; Q-W4 le dit d'une
  comparaison entre B1 et un autre réveil quand les deux coûts sont à zéro ou en dessous, et
  seulement alors (plus bas).
  Conducteur endormi, la fenêtre chronométrée ne contient que l'appel ; la latence part de
  l'heure écrite juste avant l'écriture du numéro du réveil (deux écritures et une lecture
  d'horloge de plus, moins de 0,1 µs).
- **Statistique.** Retards et latences : p50, p90, p99, p99,9, maximum, moyenne, quartiles,
  sur tous les échantillons (rangs voisins interpolés, comme `prep-maths`) ; jamais le
  meilleur essai. Les échantillons bruts vont dans le dossier brut. Partie D :
  `T3DD_PREP_FRAME_D_SAMPLES` (21) échantillons visant `T3DD_PREP_FRAME_D_SAMPLE_MS` (20 ms)
  au rythme de l'échauffement, répartis en `T3DD_PREP_FRAME_D_RUNS` (3) tours ; chaque tour
  reprend un échauffement de `T3DD_PREP_FRAME_D_WARMUP_MS` (100 ms), par lots de passes qui
  doublent depuis une. Le rythme **le plus rapide des
  `T3DD_PREP_FRAME_D_WARMUP_BATCHES_COMPARED` (3) derniers lots** fixe le nombre de passes
  d'un échantillon. Un rythme lu plus lent que celui des échantillons donnerait moins de
  passes, donc des échantillons plus courts que leurs 20 ms ; trois choses le ralentissent :
  la première passe, froide (caches, pages, prédiction des branchements), qui est dans le
  premier lot ; sur une machine chargée, un thread préempté pendant un lot ; et, pour tous
  les derniers lots à la fois, une machine chargée tout l'échauffement ou un processeur qui
  monte encore en fréquence pendant celui-ci. La troisième échappe toujours au choix du plus
  rapide ; les deux autres seulement dans les cas dits plus bas. Les lots doublent : les
  trois derniers portent les sept huitièmes des passes de l'échauffement, sans la passe
  froide dès qu'il y a quatre lots ; un lot ralenti par une préemption est battu par les
  deux autres. Parmi les lots comparés, le plus rapide donne les échantillons les plus longs
  ; il ne les raccourcit que si tous ont été ralentis, et un échantillon plus long ne fausse
  pas le temps par passe. Un lot n'est comparé que s'il a duré au moins
  `T3DD_PREP_FRAME_D_LEAST_BATCH_US` (10 µs). Cette durée tient à l'horloge, pas à
  l'échauffement : un lot plus court est chronométré au pas de l'horloge près, et peut se
  lire à 0 ns, un rythme nul qui donnerait des milliards de passes par échantillon ; à 10
  µs, l'erreur due au pas vaut au plus `clock_tick_ns` ÷ 10 µs, sous 0,5 % sur la machine de
  mesure : son compteur de temps bat à 24 MHz (`sysctl hw.tbfrequency` : 24 000 000),
  soit 41,67 ns par pas, et l'essai à blanc de `4223a60` (plus bas) a relevé `clock_tick_ns`
  à 41 ns. Une durée tirée de l'échauffement, elle, écarterait les lots normaux et garderait
  le seul lot ralenti quand l'arrêt tombe dans l'un des derniers lots (par défaut, à 1 µs
  par passe, un arrêt de 90 ms dans le lot de 4 096 passes : derniers lots de 2, 94 et 8
  ms). Ici, où que tombe l'arrêt parmi les derniers lots, le plus rapide des autres
  l'emporte. Si aucun des derniers lots ne dure 10 µs, le rythme est le plus rapide de ceux
  qui ont duré plus que zéro, jamais la moyenne de tout l'échauffement, qui contiendrait
  justement l'arrêt ou la passe froide ; ce repli n'est pas silencieux : chaque série
  publie, un par tour, la durée du lot qui a fixé le rythme (`pace_batch_ns`) et s'il venait
  du repli (`pace_under_least_batch`). Le dernier lot dure toujours plus que zéro (c'est lui
  qui finit l'échauffement) : il y en a toujours un. Si une seule passe dure plus que
  l'échauffement, c'est le seul lot. La durée d'un échantillon se lit `passes_per_sample`,
  publié un par tour dans la série, × le `ns_per_pass` de chaque échantillon, dans le
  dossier brut (la série n'en publie que le résumé) : elle reste plus courte que visé si les
  derniers lots ont tous été ralentis (la troisième cause, plus haut). Rien n'est ajouté au
  code chronométré (aucune lecture d'horloge par passe). L'ordre des (passe, threads) est
  mélangé à chaque tour. Médiane, quartiles, écart interquartile.
- **Règle « dans le bruit »** (DEC-103) : un écart entre deux médianes ne se lit que s'il
  dépasse deux fois le plus grand des deux écarts interquartiles ; et jamais quand les deux
  écarts interquartiles sont nuls et que les médianes s'écartent de moins de 1,5 pas de
  l'horloge (en nanosecondes entières, deux médianes à un pas de 41,67 ns s'écartent de 41, 42
  ou 43 ns : un pas au plus) (« below the clock's resolution »), le pas lu au début de chaque lancement des parties
  A, B et D (`clock_tick_ns`) par la fonction commune de `bench/shared` (`clock_step_ns` : l'horloge lue d'affilée jusqu'à ce
  qu'elle ait changé `T3DD_PREP_FRAME_TICK_CHANGES` fois, puis la moyenne des changements d'un
  seul pas, ceux d'au plus 1,5 fois le plus petit : une horloge de 24 MHz lue en nanosecondes
  change de 41 ou 42 ns, son pas est 41,67 ns, un réel). Une seule règle, de `bench/shared`, que la
  commande et le programme mesuré appellent : `noise_gap` pour les médianes, `noise_gap_of_means`
  pour les moyennes de Q-W4. Elle sert aux classes de la
  partie A (« Lecture des classes »), à la dérive d'une grille (premier dixième contre dernier dixième des échéances : `no accumulation` sinon
  `delays grow` / `delays shrink` ; la pente des moindres carrés est publiée aussi), au
  « nombre de threads au-delà duquel le débit ne monte plus » (le plus petit nombre de
  threads dont la médiane est dans le bruit de la plus rapide). Les comparaisons de Q-W4 se
  lisent sur les moyennes des `T3DD_PREP_FRAME_B_KEPT_PERCENT` (99) % d'appels les moins
  chers, moins l'horloge, par la même règle sans le cas de l'horloge (`noise_gap_of_means` de
  `bench/shared` : une moyenne tombe entre les pas ; voir plus bas).
- **Qualité de service.** La partie A attend sur des threads que le programme mesuré fait
  pour elle, nés avant les threads de charge : un par classe de
  `T3DD_PREP_FRAME_A_CONDUCTOR_CLASSES`. Le conducteur du moteur est un thread fait par le
  moteur, qui naît dans la classe d'un thread neuf ; attendre sur le fil principal du
  programme, comme la mesure publiée, mesurait une autre classe (« Pièges connus »). Chaque
  thread relit sa classe à sa naissance (`NSThread::qualityOfService`, sous macOS seulement ;
  ailleurs, posée sans être relue). `unset` n'en pose aucune : le thread garde la classe d'un
  thread neuf. `critical` pose la classe la plus haute de la plateforme : `gdt-cpus`,
  `set_thread_priority(Highest)` (sous macOS, la classe « interactive pour l'utilisateur »), le
  chemin de la classe `critical` d'`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/003-ordonnanceur-architecture.md` §3.4, puis la
  relit. Les threads de charge prennent la classe de `T3DD_PREP_FRAME_A_LOAD_CLASSES`, par le même
  chemin (`unset` par défaut : celle qu'ils ont en naissant). Chaque lancement de A
  écrit, par classe, la classe lue à la naissance, ce que `gdt-cpus` dit avoir appliqué, s'il
  l'a dégradée (`degraded`), et la classe relue (`result.a[].result.conductor_classes`, repris
  dans `result.conductor_class.born`) ; une classe refusée par le système arrête le lancement,
  une pose dégradée ne donne aucun verdict de classe. Les parties B, C et D ne posent aucune
  classe. Une classe autre que `unset` demandée sans la partie A est refusée (sortie 2).

## Questions et règles de décision

Recopiées de la demande ; `result.questions` donne, pour chacune, les chiffres qu'elle lit et
si chaque seuil est tenu. Les seuils sont ceux de la demande, pas des réglages : les changer
changerait la question. La cadence des pas (120 par seconde, DEC-116 : celle où Q-W1 lit le
coût de W3) et celle des images (120 par seconde, celle de la règle de Q-W7) sont des
réglages (`T3DD_PREP_FRAME_STEPS_PER_SECOND`, `T3DD_PREP_FRAME_IMAGES_PER_SECOND`).

| Question | Ce que la mesure tranche | Règle de décision |
|----------|--------------------------|-------------------|
| Q-W1 | méthode d'attente par défaut du conducteur (`frame.wait.method`, `frame.wait.spin_margin_us`) | **W1** si, sur A-repos et A-charge, le retard p99 est ≤ 250 µs et le p99,9 ≤ 1 ms pour toutes les échéances de 1 à 33 ms, et la dérive sur la grille nulle (aucune accumulation). Sinon **W3** avec la plus petite marge qui donne un retard p99 ≤ 50 µs, **à condition** que son coût CPU à 120 Hz reste ≤ 2 % d'un cœur. Sinon, c'est un **défaut ouvert, pas une limite** (`002-boucle-d-image` A22.6, réécrit le 2026-12-21 pour le lot `frame-attente-mesure`) : chaque forme de chaque classe est lue contre le budget de Q-W1 (`budget_by_form`) ; la voie qui le tient au moindre coût devient le défaut (lot `frame-attente-precise`) ; aucune voie ne le tient : la question va au mainteneur, chiffres à l'appui. W4 n'est retenue que si elle bat W3 à coût CPU égal **et** qu'elle peut être interrompue : elle ne le peut pas, elle reste un témoin de l'état de l'art |
| Q-W2 | la précision de W1 sous charge pleine (A-charge-12) | publiée ; si le p99 dépasse 1 ms, le design note que le thread du conducteur demande la classe de qualité de service la plus haute (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`) et la mesure est refaite avec elle dès que le moyen existe |
| Q-W3 | le réveil du conducteur par la fin d'un lot et par une commande | B1 retenu si sa latence p99 ≤ 50 µs et son coût côté réveilleur ≤ 1 µs conducteur endormi, ≤ 50 ns éveillé ; au-delà, le design réduit les réveils (réveil seulement sur demande, déjà prévu) et publie le chiffre |
| Q-W4 | B2 et B3 face à B1 | témoins : B1 doit être au moins aussi rapide côté réveilleur ; si B2 était plus rapide **et** sans verrou dans le cas mesuré, le design le reconsidère (il ne l'est pas d'après le source) |
| Q-W5 | le coût d'un réveil d'un processus endormi | sert à valider le seuil C-5 du design (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/005-scene-immobile-et-latence.md` §3.10 : ≤ 1 réveil par seconde pour tout le processus, 0,1 attendu du socle, le journal étant réveillé par celui qui écrit ; ≤ 1 ms de CPU par seconde sur la machine de mesure) : si le réveil mesuré rend le seuil en temps intenable au nombre de réveils permis, ce seuil en temps est revu au rapport de P1 ; les seuils en comptes ne bougent pas |
| Q-W7 | débit mémoire du processeur (partie D) | le temps de la voie « processeur à chaque image » à 10⁶ entités, multiplié par 120 images par seconde, est publié dans le design et dans le rapport de P1 ; la décision « le rendu interpole sur la carte graphique » est déjà prise par le volume, la mesure dit seulement à partir de combien d'entités une petite population coûte moins sur le processeur (point de départ du seuil que P3 mesurera avec la carte graphique). La publication à 10⁶ entités doit tenir sous 1,5 ms sur tous les workers de frame : sinon, le design le dit avant la porte et propose l'amendement « colonnes à double tampon » de son §11 avec ce chiffre |
| Q-W6 | `spin_sleep` : stratégie « céder le cœur » face à « indication de boucle » | publié comme état de l'art : confirme ou infirme, sur la machine, le conseil d'Apple de ne pas céder le cœur dans une attente |

Comment le banc lit chaque règle :

- **Q-W1** : « les échéances de 1 à 33 ms » = les échéances relatives de 1 à 33,333 ms **et**
  les grilles dont le pas y tombe (30 à 240 Hz : 33,3 à 4,2 ms). La règle a besoin de chacune
  (1 ; 4 ; 8,333 ; 16,667 ; 33,333 ms et les grilles à 30, 60, 120, 144 et 240 Hz : celles de la
  demande, et 30 Hz, avec 60 Hz le pire cas, `002-boucle-d-image` A22.6) sur les deux charges : il en manque une (`missing`), ou un chiffre est inconnu (un
  p99,9 sous 1 000 attentes, une grille sans verdict de dérive), et la réponse est « non
  mesurée », sauf si un chiffre connu manque déjà le seuil. « Aucune accumulation » = aucune
  grille de W1 dont la dérive soit `delays grow`, sur chaque grille dont le pas tombe dans la
  fenêtre (toutes celles de la demande) ; `delays shrink` n'est pas une accumulation, ces
  grilles sont comptées à part. « Coût CPU à 120 Hz » = la part d'un cœur (temps CPU du
  thread ÷ temps écoulé) sur la grille à la cadence des pas, la plus forte des deux charges ;
  sans cette grille, le coût de W3 est « non mesuré », et la plus petite marge n'est nommée
  que si toutes les plus petites sont connues pour manquer la règle. Une marge non lancée ne
  décide rien : si l'une des marges de la demande (25, 50, 100, 200 et 500 µs, constante de
  `src/rules.rs`) plus petite que la marge retenue n'a pas tourné (toutes celles qui n'ont pas
  tourné, quand aucune marge lancée ne tient la règle), la plus petite marge est « non
  mesurée » et la lecture nomme les marges manquantes (`w3_margins_of_the_rule_not_run`).
- **Q-W1, le budget par forme** (`budget_by_form`, `budget_rule`) : pour chaque forme qui a
  tourné dans la classe, sur A-repos, A-charge et A-charge-12 (cœurs saturés, `002-boucle-d-image`
  A22.7 et A22.8 : sous les charges du banc), aux échéances et grilles de la règle : le pire
  p95, p99 et p99,9 (`worst_p95`, `worst_p99`, `worst_p99_9`, avec la charge et l'échéance qui
  les donnent), ce qui manque (`missing`), les quatre portes (`p99_at_most_250_us`,
  `p99_9_at_most_1_ms`, `no_accumulation`, `cpu_at_most_2_percent` sur la grille à la cadence
  des pas, la plus forte des trois charges) et `holds`. Une échéance ou une grille de la règle qui
  manque, ou un chiffre inconnu, rend la porte « non mesurée » (`null`), sauf si un chiffre connu
  la manque déjà. C'est la lecture d'EX-6 voie par voie que demande `002-boucle-d-image` A22.8 :
  A1 se lit sur W1 en `critical`, A2 sur les W3 en `critical`, A2' sur W5, A3 sur W6, A4' sur W1 en `fifo`
  ou `round-robin`. Les essais `the_budget_is_read_on_every_form` et
  `the_budget_reads_the_saturated_cores` la tiennent ; `the_rule_needs_the_grid_at_30_hz` tient
  la grille à 30 Hz.
- **Q-W3** : la latence p99 lue conducteur endormi, réveilleur inoccupé et occupé ; le coût,
  dans les quatre états, sur la moyenne des 99 % d'appels les moins chers
  (`T3DD_PREP_FRAME_B_KEPT_PERCENT`), moins la moyenne des 99 % de paires d'horloge les
  moins chères (`waker_cost_lowest_mean_less_clock_ns`). Pourquoi : la moyenne de tous les
  appels prend en entier les rares appels qu'une préemption allonge ; cent appels de 50 µs
  sur 10⁵ lui ajoutent 50 ns, de quoi faire basculer à eux seuls la porte de 50 ns,
  conducteur éveillé. La médiane, elle, ne convient pas : un appel de quelques dizaines de
  nanosecondes est chronométré au pas de l'horloge près (« L'horloge », plus haut), sa
  médiane avance par pas entiers et ne dit pas si l'appel coûte 30 ou 60 ns. La moyenne des
  99 % les plus bas garde ce que la moyenne a de bon (le départ tombe au hasard dans un pas
  : la moyenne de beaucoup d'appels ne suit pas les pas entiers) et laisse le 1 % le plus
  long, où l'on suppose que tombent les préemptions. C'est une hypothèse : aucun appel
  préempté n'est compté ; sous charge, plus de 1 % des appels peuvent l'être ; et la coupe
  retire aussi la vraie queue de l'appel (un `unpark` lent sans préemption). Le p99 de
  `waker_cost_ns`, publié pour chaque série, montre où passe la coupe et ce qu'elle laisse
  de côté. Cette coupe n'est pas sans biais : sans aucune préemption, elle abaisse la
  moyenne d'au plus la part coupée de l'étalement des appels (le plus long moins le plus
  court) ; c'est environ 1 % d'un pas quand ils se lisent tous à un pas près, comme l'appel
  du conducteur éveillé (environ 0,4 ns pour le pas de 41,67 ns du compteur à 24 MHz de la
  machine de mesure, « Statistique »), davantage quand ils s'étalent plus,
  comme l'appel du conducteur endormi ; la paire d'horloge, coupée de même, en rend une
  part. La moyenne de tous les appels, moins l'horloge, est publiée à côté
  (`waker_cost_mean_less_clock_ns`) ; la porte de 1 µs, conducteur endormi, se lit de la
  même façon. Le seuil, lui, reste celui de la demande ; seule la part gardée est un
  réglage. Les états sont des réglages : s'il manque à B1 un des quatre (listés dans
  `b1.missing`), la réponse est « non mesurée » (`null`). Les portes de B1 et leurs
  chiffres sont publiés sous `b1` (`b1.figures`, `b1.missing`, les trois portes et
  `b1.holds`), à côté de ceux de B1F sous `b1f`, avec les mêmes valeurs : ils étaient
  avant au premier niveau de Q-W3 (`figures`, `missing`, `latency_p99_at_most_50_us`,
  `cost_asleep_at_most_1_us`, `cost_awake_at_most_50_ns`) ; un résultat versé avant ce
  rangement les y garde. Le `holds` du premier niveau reste la réponse de Q-W3.
  **Le réveil à drapeau** (`002-boucle-d-image` A32.3) : quand B1F a tourné dans le
  lancement, ses portes sont lues de même (`b1f`), et Q-W3 est dit tenu ou non par ses
  chiffres (`holds`, `holds_read_on` à `B1F` ; à `B1` sinon) ; les portes de B1 restent
  publiées sous `b1`. Ses trois arrêts sont lus dans le même lancement (`flag_stops`,
  `stops` vrai si l'un arrête, `null` si aucun n'arrête et l'un n'est pas mesuré) : (1)
  B1F manque une porte que B1 tient (`gate_missed`) ; (2) conducteur endormi, la médiane
  des p99 par tour de B1F (`latency_p99_per_round`) dépasse celle de B1 au-delà du bruit,
  par `noise_gap` avec le pas de l'horloge (`latency_p99_per_round_above_b1`) ; (3) dans
  un état, le coût corrigé de B1F dépasse la somme de ceux de B1 et de B1F-store au-delà
  du bruit, par `noise_gap_of_means`, avec le plus grand des écarts interquartiles de B1
  et de B1F-store (`cost_beyond_the_write`). Dans cette somme, le coût de B1F-store compte
  au moins zéro : une écriture sous la paire vide de l'horloge ne coûte rien, elle
  n'abaisse jamais ce que B1 explique seul. Et quand les écarts interquartiles sont tous
  deux nuls, un écart de moins d'un pas d'horloge (`clock_tick_ns`) se lit « sous la
  résolution de l'horloge », comme Q-W4 le dit de deux coûts à zéro ou en dessous : ce
  n'est pas un arrêt (décision du conducteur, DEC-090). Les essais
  `q_w3_is_read_on_b1f_once_it_ran`, `the_flag_stops_on_a_gate_b1_holds_and_b1f_misses`,
  `the_flag_stops_on_a_latency_per_round_above_b1_beyond_the_noise`,
  `the_flag_stops_on_a_cost_the_write_does_not_explain`,
  `a_write_below_the_clock_never_lowers_what_b1_explains` et
  `a_cost_gap_under_one_step_of_the_clock_with_no_spread_is_no_stop` les tiennent.
- **Q-W4** : le verdict se lit sur le même coût que Q-W3, la moyenne des
  `T3DD_PREP_FRAME_B_KEPT_PERCENT` (99) % d'appels les moins chers moins celle des paires
  d'horloge (`lowest_mean_less_clock_ns` dans chaque comparaison,
  `verdict_on_the_lowest_means`) : une même série B1 ne se lit pas sur deux statistiques, et
  quelques appels préemptés ne font pas basculer le verdict ; la moyenne de tous les appels,
  moins l'horloge, est publiée à côté (`mean_less_clock_ns`). Ces moyennes ne suivent pas
  les pas entiers (le biais de la coupe, plus haut, vaut au plus la part coupée de
  l'étalement des appels non préemptés : environ 1 % d'un pas quand ils se lisent tous à un
  pas près) : « sous la résolution de l'horloge » quand les deux sont à zéro ou en dessous,
  et seulement alors ; sinon « dans le bruit » (DEC-103) quand les moyennes ne s'écartent que
  de deux fois le plus grand des deux écarts interquartiles au plus ; sinon la plus basse.
  Les moyennes n'ont pas le cas de l'horloge des médianes (moins de 1,5 pas, écarts
  interquartiles nuls) : justes à environ 1 % d'un pas, elles mesurent un écart de moins d'un
  pas, et le taire cacherait une option plus rapide au-delà du bruit (DEC-130 ;
  `noise_gap_of_means` de `bench/shared`, qui dit pourquoi). Les médianes et leurs écarts interquartiles sont publiés à côté. Le banc ne
  peut pas dire si B2 prend un verrou dans le cas mesuré : il donne son coût.
- **Q-W5** : CPU du processus par seconde, réveils par seconde (`CSW`), et le coût d'un
  réveil, (CPU − CPU sans échéance) ÷ (réveils − réveils sans échéance), par période ; ce
  coût est `null` quand la période ne coûte pas plus que « aucune », ou qu'elle n'a pas, sur
  la durée vue par `top`, au moins `T3DD_PREP_FRAME_C_LEAST_WAKE_GAP` (50) réveils de plus
  qu'elle (à 10 s : 6 en 60 s ; diviser par si peu porterait le bruit du temps CPU de base sur
  chaque réveil). Le seuil en temps est dit tenable à 1 réveil par seconde si la période de
  1 s coûte ≤ 1 ms de CPU par seconde.
- **Q-W6** : les deux stratégies de W4, charge par charge et échéance par échéance
  (`comparisons`) ; sans l'une des deux formes, la lecture dit « not measured » et nomme celles
  qui n'ont pas tourné (« not measured: W4-default and W4-spin-hint not run »), comme dans la
  grille réduite de la remesure de la partie A.
- **Q-W7** : D1 à 10⁶ entités sur 1 thread, sur les workers de frame et sur le nombre le plus
  rapide, en ns par passe et en ms par seconde à 120 images par seconde, comme la demande le
  dit (`T3DD_PREP_FRAME_IMAGES_PER_SECOND`, distinct de la cadence des pas) ; D2 à 10⁶ sur les
  workers de frame contre 1,5 ms. « À partir de combien d'entités une petite population coûte
  moins sur le processeur » se lit dans les séries par taille ; le banc ne le tranche pas, il
  manque le coût côté carte graphique (P3).

## Réglages

Le banc ne fait tourner aucun code du moteur : aucun réglage du moteur ne s'applique. Ses
propres réglages, chacun avec un défaut, tous lus et vérifiés avant le verrou et le build
(une valeur incomprise arrête tout, sortie 2) ; les variables `T3DD_*` posées sont écrites
dans le résultat (`environment`), les valeurs effectives aussi (`bench_settings`).

| Réglage | Défaut | Rôle | Pourquoi ce défaut |
|---------|--------|------|--------------------|
| `T3DD_PREP_FRAME_PARTS` | `A,B,C,D` | parties à lancer, dans cet ordre | les quatre parties de la demande, dans son ordre |
| `T3DD_PREP_FRAME_SEED` | `20261117` | graine des ordres de passage et des données de D | défaut de l'auteur du banc ; écrite dans le résultat |
| `T3DD_PREP_FRAME_STEPS_PER_SECOND` | `120` | cadence des pas (DEC-116), où Q-W1 lit le coût de W3 (la grille à cette cadence doit être mesurée) | les 120 pas par seconde d'un nouveau jeu (DEC-116) |
| `T3DD_PREP_FRAME_IMAGES_PER_SECOND` | `120` | images par seconde par lesquelles Q-W7 multiplie le temps de D1 | la demande (Q-W7 : 120 images par seconde) |
| `T3DD_PREP_FRAME_A_LOADS` | `A-repos,A-charge,A-charge-12` | charges de A | les trois charges de la demande |
| `T3DD_PREP_FRAME_A_CONDUCTOR_CLASSES` | `unset` | classes des threads qui attendent dans la partie A, un thread chacune : `unset`, aucune posée ; `critical`, la plus haute de la plateforme ; `fifo` et `round-robin`, la politique POSIX `SCHED_FIFO` ou `SCHED_RR` à sa priorité la plus haute, posée par `thread-priority` et relue (A4', sous Unix seulement) ; plusieurs, dans les mêmes lancements, en alternance ; `critical` est lue contre `unset` (« Protocole », Qualité de service ; « Lecture des classes ») ; autre chose que `unset` sans la partie A est refusé | aucune classe posée, sur un thread neuf ; la mesure publiée attendait sur le fil principal ; `unset,critical` est la remesure de Q-W2 ; `unset,critical,fifo`, la mesure du retard du réveil |
| `T3DD_PREP_FRAME_A_LOAD_CLASSES` | `unset` | classes des threads de charge de la partie A, prises à tour de rôle (le thread k prend la classe k modulo leur nombre), parmi celles de la ligne précédente ; autre chose que `unset` sans la partie A est refusé | aucune classe posée, comme la mesure publiée ; `critical`, la charge de même classe que le conducteur (« Mesure du retard du réveil ») |
| `T3DD_PREP_FRAME_TICK_CHANGES` | la valeur de `T3DD_BENCH_CLOCK_STEP_CHANGES` (`1000` par défaut) | changements de l'horloge lus d'affilée, dont la moyenne des changements d'un seul pas donne le pas de l'horloge (`clock_step_ns` de `bench/shared`), lu au début des parties A, B et D pour la règle du bruit ; de 1 à 1 000 000, les bornes du réglage commun : une valeur hors bornes est refusée au départ (statut 2), par son nom | le réglage commun des bancs (`dev.bench.clock_step_changes`), pour que le résultat publie le nombre lu : assez de changements pour voir les deux lectures d'un pas qui n'est pas un nombre entier de nanosecondes |
| `T3DD_PREP_FRAME_A_LOAD_THREADS` | `8` | threads de calcul de `A-charge` | la demande (`A-charge` : 8 threads de calcul) |
| `T3DD_PREP_FRAME_A_FULL_LOAD_THREADS` | `auto` (`available_parallelism`) | threads de calcul de `A-charge-12` | la demande, « tous les cœurs pris », lue sur la machine au lieu des 12 qu'elle écrit (DEC-105) |
| `T3DD_PREP_FRAME_A_FORMS` | `W1,W2,W3,W4-default,W4-spin-hint` | formes ; `W3` vaut une forme par marge ; `W5`, le sémaphore de la bibliothèque de répartition d'Apple, et `W6`, la minuterie stricte de son noyau, se demandent par leur nom (refusées hors des systèmes d'Apple) | les candidates W1 à W4 de la demande ; W5 et W6 sont hors du défaut pour que la commande par défaut reste celle de la mesure publiée |
| `T3DD_PREP_FRAME_A_MARGINS_US` | `25,50,100,200,500` | marges de W3, en µs | la demande (marges de W3) |
| `T3DD_PREP_FRAME_A_DEADLINES_NS` | `500000,1000000,4000000,8333333,16666667,33333333,100000000` | échéances relatives, en ns | la demande |
| `T3DD_PREP_FRAME_A_WAITS` | `1000` | attentes par forme et échéance relative ; au moins 1 000 hors essai ; une série qui en a moins publie son p99,9 à `null` | le plancher du p99,9 (une attente sur mille) ; la demande ne fixe pas de nombre |
| `T3DD_PREP_FRAME_A_SERIES_LIMIT_S` | `40` | durée au plus des attentes d'une forme à une échéance relative | défaut de l'auteur du banc |
| `T3DD_PREP_FRAME_A_SECOND_PASS_WAITS` | `100000` | attentes de chaque série de la deuxième passe de A, échéance relative et grille, pour la seule voie choisie (témoins à part, le moindre coût parmi celles qui tiennent le budget de Q-W1 à la première passe), sous la seule charge de même classe ; au moins 1 000 hors essai | les 10⁵ attentes par voie de `002-boucle-d-image` A22.7 ; la passe en deux temps, puis sa limite à la voie choisie, sont les choix du mainteneur du 2026-12-21 (spec 380) |
| `T3DD_PREP_FRAME_A_RESUME` | non posé | nom de la reprise (lettres, chiffres, tirets) : la partie A tourne en morceaux, gardés dans `bench/resultats/brut/prep-frame-attente/resume-<nom>/` et repris par la même commande ; demandé avec une autre partie que A, il est refusé | en un seul passage, comme la mesure publiée |
| `T3DD_PREP_FRAME_A_MINUTES` | `0` | temps, en minutes, après lequel une commande ne lance plus de morceau et s'arrête (sortie 3) ; `0` : aucune limite ; refusé sans `T3DD_PREP_FRAME_A_RESUME` | aucune limite : la commande va au bout |
| `T3DD_PREP_FRAME_A_ROUND_WAITS` | `20` | attentes d'une forme par tour | défaut de l'auteur du banc |
| `T3DD_PREP_FRAME_A_GRID_HZ` | `30,60,120,144,240` | cadences des grilles | la demande (60 à 240 Hz), et 30 Hz : l'attente la plus longue de la fenêtre de Q-W1, avec 60 Hz le pire cas (`002-boucle-d-image` A22.6) ; la règle de Q-W1 demande chacune |
| `T3DD_PREP_FRAME_A_GRID_SECONDS` | `60` | durée d'une grille | la demande (60 s) |
| `T3DD_PREP_FRAME_A_WARMUP_WAITS` | `10` | attentes d'échauffement par forme avant chaque série | défaut de l'auteur du banc |
| `T3DD_PREP_FRAME_A_SETTLE_MS` | `2000` | pause après le départ des threads de charge | défaut de l'auteur du banc |
| `T3DD_PREP_FRAME_B_WAKES_COMPARED` | `B1,B2,B3,B1F,B1F-store` | réveils comparés | les trois réveils de la demande, et les deux séries du réveil à drapeau (`002-boucle-d-image` A32.3), mesurées dans les mêmes lancements que B1 |
| `T3DD_PREP_FRAME_B_WAKER_STATES` | `idle,computing` | états du réveilleur entre deux réveils | la demande (réveilleur chargé et non chargé, lus « occupé » et « inoccupé ») |
| `T3DD_PREP_FRAME_B_CONDUCTOR_STATES` | `asleep,awake` | états du conducteur quand le réveil arrive | la demande (conducteur endormi et éveillé) |
| `T3DD_PREP_FRAME_B_WAKES` | `100000` | réveils gardés par série ; au moins 1 000 hors essai | la demande (10⁵ réveils par série) |
| `T3DD_PREP_FRAME_B_ROUND_WAKES` | `10000` | réveils d'un tour ; `T3DD_PREP_FRAME_B_WAKES` en est un multiple (ou en compte moins, un seul tour), sinon le banc refuse de partir : un dernier tour plus court pèserait autant qu'un tour entier dans `latency_p99_per_round` | défaut de l'auteur du banc |
| `T3DD_PREP_FRAME_B_WARMUP_WAKES` | `100` | réveils écartés au début de chaque tour | défaut de l'auteur du banc |
| `T3DD_PREP_FRAME_B_SETTLE_US` | `200` | temps laissé au conducteur avant un réveil (dormi ou calculé) | défaut de l'auteur du banc ; assez, d'après la fiche, pour que le conducteur entre dans le noyau (« Partie B ») |
| `T3DD_PREP_FRAME_B_CHANNEL_CAPACITY` | `1` | n de `sync_channel(n)` | défaut de l'auteur du banc (la demande laisse n ouvert) |
| `T3DD_PREP_FRAME_B_TIMEOUT_MS` | `1000` | délai de garde de B2 (B1 et B3 attendent sans échéance) | défaut de l'auteur du banc ; ne sert qu'à ne jamais rester bloqué (« Réveils ») |
| `T3DD_PREP_FRAME_B_CLOCK_PAIRS` | `1000` | paires de lectures d'horloge mesurées par tour | défaut de l'auteur du banc |
| `T3DD_PREP_FRAME_B_KEPT_PERCENT` | `99` | part, en %, des appels les moins chers (et des paires d'horloge) dont la moyenne lit les portes de coût de Q-W3 ; de 1 à 100 (100 : la moyenne de tous) | défaut de l'auteur du banc, sur une hypothèse : le 1 % laissé prendrait les préemptions, qui ne sont pas comptées ; le p99 de `waker_cost_ns` montre ce qui est laissé (« Comment le banc lit chaque règle », Q-W3) |
| `T3DD_PREP_FRAME_C_PERIODS_NS` | `none,10000000000,1000000000,100000000,16666667,8333333` | périodes de C, en ns | la demande |
| `T3DD_PREP_FRAME_C_SECONDS` | `60` | durée relevée par période | la demande (60 s) |
| `T3DD_PREP_FRAME_C_TOP_INTERVAL_S` | `1` | intervalle des échantillons de `top` ; doit diviser `T3DD_PREP_FRAME_C_SECONDS` | défaut de l'auteur du banc |
| `T3DD_PREP_FRAME_C_SETTLE_S` | `2` | pause entre le départ du processus et `start` | défaut de l'auteur du banc ; couvre le temps que le thread lancé se mette à attendre (« Partie C ») |
| `T3DD_PREP_FRAME_C_LEAST_WAKE_GAP` | `50` | réveils de plus que « aucune », sur la durée vue par `top`, en dessous desquels Q-W5 ne divise pas | en dessous, un compte de `top` pèse 2 % ou plus, et le temps CPU au repos tombe sur une poignée de réveils (`src/settings.rs`) |
| `T3DD_PREP_FRAME_D_PASSES` | `D1,D2` | passes | les deux passes de la demande |
| `T3DD_PREP_FRAME_D_SIZES` | `1000,10000,100000,1000000` | tailles | la demande |
| `T3DD_PREP_FRAME_D_THREADS` | `auto` (1 à `available_parallelism`) | nombres de threads ; celui des workers de frame y est toujours ajouté | défaut de l'auteur du banc : de 1 à tous les cœurs, lus sur la machine (DEC-105), ce qui contient les 1, 4 et 8 de la demande |
| `T3DD_PREP_FRAME_D_FRAME_WORKERS` | `auto` (`hw.perflevel0.logicalcpu`, sinon `available_parallelism`) | workers de frame, lus par Q-W7 | les cœurs performance (DEC-108 Q4), lus sur la machine (DEC-105) |
| `T3DD_PREP_FRAME_D_RUNS` | `3` | tours ; au plus les échantillons | défaut de l'auteur du banc |
| `T3DD_PREP_FRAME_D_SAMPLES` | `21` | échantillons par passe, taille et threads ; au moins 10 hors essai | défaut de l'auteur du banc |
| `T3DD_PREP_FRAME_D_SAMPLE_MS` | `20` | durée visée d'un échantillon (au rythme de l'échauffement ; un échantillon peut rester plus court, voir « Statistique ») | défaut de l'auteur du banc |
| `T3DD_PREP_FRAME_D_WARMUP_MS` | `100` | échauffement par tour | défaut de l'auteur du banc |
| `T3DD_PREP_FRAME_D_WARMUP_BATCHES_COMPARED` | `3` | derniers lots de l'échauffement dont le rythme le plus rapide fixe les passes d'un échantillon ; 1 au moins | défaut de l'auteur du banc : les trois derniers lots portent 7/8 des passes de l'échauffement, sans la passe froide dès quatre lots, et un lot préempté y est battu par les deux autres (« Statistique ») |
| `T3DD_PREP_FRAME_D_LEAST_BATCH_US` | `10` | durée la plus courte d'un lot d'échauffement dont le rythme est comparé ; 1 au moins | défaut de l'auteur du banc : l'erreur due au pas de l'horloge vaut au plus `clock_tick_ns` ÷ 10 µs, sous 0,5 % pour le pas de 41,67 ns du compteur de temps à 24 MHz de la machine de mesure (« Statistique ») |
| `T3DD_BENCH_*` | voir `bench/shared/README.md` | verrou, refus, pause, attente, relevés | ceux de `bench/shared/` |

**Ce qui n'est pas un réglage, et pourquoi** : les seuils des règles (ceux de la demande), et
les échéances et grilles que Q-W1 exige (celles de la demande) ; le plancher de 1 000
attentes par série, sous lequel le p99,9 est `null` et `T3DD_PREP_FRAME_A_WAITS` refusé hors
essai (il tient à la définition du p99,9 : un échantillon sur mille ; écrit dans
`bench_settings.a.p99_9_least_waits`) ; les constantes de la charge, qui la définissent et
sont figées par le commit, comme les bornes des tirages de `prep-maths`, chacune écrite dans
le résultat (paragraphe suivant) ; la ligne de cache de 128 octets où vivent les valeurs
partagées (celle des cœurs de la machine de mesure, le double de la plupart des autres :
jamais trop petite) ; les constantes du générateur (SplitMix64, commun aux bancs,
`bench/shared/src/split_mix.rs`) et du calcul de charge
(celles du générateur MMIX de Knuth) ; la part des échéances que compare la dérive, la
période de 1 s où Q-W5 lit le seuil de C-5, et les conversions d'unités (« Autres
constantes »).

### Constantes de la charge

| Constante | Valeur | Écrite dans | Pourquoi cette valeur |
|-----------|--------|-------------|-----------------------|
| `ROUNDS_PER_LOOK` (`bench/shared/`, lu par `timed/src/load.rs` au travers de `busy_rounds`) | 4 096 pas | `result.a[].result.load_rounds_per_look`, `result.b.result.load_rounds_per_look` | quelques microsecondes de calcul entre deux regards sur le drapeau d'arrêt ou l'horloge : un arrêt se voit aussitôt, et l'horloge n'est pas lue assez souvent pour peser |
| `POSITION_HALF_RANGE_M` (`timed/src/memory.rs`) | ±10 km | `result.d.result.constants.position_half_range_m` | un monde de 20 km, où un `f32` seul perd le millimètre : la découpe en partie haute et basse de D2 y a un sens |
| `SCALE_RANGE` | [0,5 ; 2] | `result.d.result.constants.scale_range` | des objets réduits et grandis, aucun aplati |
| `INTERPOLATION_T` | 0,375 | `result.d.result.constants.interpolation_t` | ni l'un ni l'autre bout (aucun raccourci sur un des deux états), et une fraction exacte en binaire, la même à chaque passe |

### Autres constantes

Figées par le commit, comme celles de la charge.

| Constante | Valeur | Écrite dans | Pourquoi cette valeur |
|-----------|--------|-------------|-----------------------|
| `DRIFT_PARTS` (`timed/src/waits.rs`) | 10 : la dérive compare le premier et le dernier dixième des échéances d'une grille | nommée par les champs de `drift` (`first_tenth_median_ns`, `last_tenth_median_ns`…) | défaut de l'auteur du banc (la demande n'en fixe pas) : 6 s à chaque bout d'une grille de 60 s, assez d'échéances pour une médiane et son écart interquartile, et les deux bouts loin l'un de l'autre ; une grille de moins de 10 échéances n'a pas de verdict de dérive |
| `C5_PERIOD_NS` (`src/rules.rs`) | 1 s | `result.questions` (Q-W5 : `process_cpu_ns_per_second_at_one_wake_per_second`) | un réveil par seconde, le plus que C-5 permet à tout le processus (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/005-scene-immobile-et-latence.md` §3.10) : la période où Q-W5 lit le seuil en temps ; celle de la demande, comme les seuils |
| `NANOS_PER_SECOND`, `NANOS_PER_MILLI`, `NANOS_PER_MICRO` (`bench/shared/`) | 10⁹ ; 10⁶ ; 10³ | — | les conversions d'unités, une constante par conversion pour tous les bancs, la commande et le programme chronométré compris |
| `WHOLE_PERCENT` (`bench/shared/`) | 100 | — | le tout, en pour cent : la borne haute de `T3DD_PREP_FRAME_B_KEPT_PERCENT`, vérifiée par la commande et par le programme mesuré, une seule constante pour les deux (comme les `NANOS_PER_*`) |

La commande **tourne sous macOS seulement** : elle compile ailleurs, mais ses relevés
(`top -c e`, `sysctl hw.perflevel0.logicalcpu`, `pmset`, `notifyutil`) n'y existent pas. Le
programme mesuré compile sous Linux et Windows, sans y être mesuré (la pression thermique de
chaque grille y vaut `null`).

## Mesurer tout de suite sur une machine chargée (DEC-103)

Depuis la racine, sur un commit, l'arbre propre :

```
T3DD_BENCH_ALLOW_COMPILERS=1 T3DD_BENCH_WAIT_LIMIT_SECONDS=0 \
  cargo run --locked --manifest-path bench/prep-frame-attente/Cargo.toml --target-dir target/bench/prep-frame-attente --
```

Le résultat dit alors `"machine_at_rest": false` et pourquoi, avec la charge avant, après et
après chaque lancement (`conditions_after`). **Ce banc est plus sensible à la charge que les
autres** : A-repos n'est plus au repos, les cœurs pris par d'autres changent le retard au
réveil, et une partie D à autant de threads que de cœurs perd un thread chaque fois que le
système en endort un (les autres tournent en l'attendant). Une mesure sur machine calme
est à préférer ; ce que la charge a fait se lit dans les conditions relevées, rien ne le
prouve.

## Remesures (troisième passe)

Demandées avant la porte de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` (`docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md` §1.8 ; fiche
`docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md`, « Ce qui reste à mesurer », points 1 et 2). Chacune
se lance seule sur la machine, depuis un terminal au premier plan, à la racine du dépôt, sur un
commit, l'arbre propre, sans aucun commit pendant qu'elle tourne (DEC-124), la machine au
calme : `bench/shared/` attend qu'elle le soit, et le résultat dit si elle l'était. Aucun
réglage du système n'est à changer.

1. **Partie A, les deux classes du thread qui attend, en alternance** (Q-W1, Q-W2 ; `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md`
   §3.5). Grille réduite, recommandée : W1, la méthode du conducteur, et W3 aux cinq marges de
   la demande, pour que Q-W1 puisse nommer la plus petite marge qui tient sa règle si W1 la
   manque (une marge non lancée laisserait la réponse « non mesurée ») ; les trois charges, que
   lisent Q-W1 (A-repos, A-charge) et Q-W2 (A-charge-12) ; W2 et W4, témoins, laissés de côté :

   ```
   T3DD_PREP_FRAME_PARTS=A T3DD_PREP_FRAME_A_CONDUCTOR_CLASSES=unset,critical \
   T3DD_PREP_FRAME_A_FORMS=W1,W3 T3DD_PREP_FRAME_A_MARGINS_US=25,50,100,200,500 \
     cargo run --locked --manifest-path bench/prep-frame-attente/Cargo.toml --target-dir target/bench/prep-frame-attente --
   ```

   Résultat : `bench/resultats/P1/prep-frame-attente-a-unset-critical.json`. Durée : environ
   3 h 40, estimée d'après la mesure publiée (environ 6 min par forme, classe et charge : 104 s
   d'attentes aux échéances relatives, un quart de plus de retard, 4 grilles de 60 s ; ici 6
   formes, 2 classes, 3 charges : 216 min), plus le build, la pause et l'attente d'une machine
   calme.

   La grille entière (les neuf formes, sans `T3DD_PREP_FRAME_A_FORMS` ni
   `T3DD_PREP_FRAME_A_MARGINS_US`) double la partie A publiée : environ **5 h 20**. Elle ajoute
   Q-W6 et les témoins W2 et W4 ; elle ne change pas la question.

2. **Partie D au calme** (Q-W7 ; `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md` §3.9) :

   ```
   T3DD_PREP_FRAME_PARTS=D \
     cargo run --locked --manifest-path bench/prep-frame-attente/Cargo.toml --target-dir target/bench/prep-frame-attente --
   ```

   Résultat : `bench/resultats/P1/prep-frame-attente-d.json`. Durée : quelques minutes de
   mesure (1,2 à 1,6 min estimées, « Durée »), plus le build, la pause de 60 s et l'attente
   d'une machine calme.

## Mesure du retard du réveil (spec 380)

Demandée par la spec 380 (`docs/specs/P1-coeur-du-moteur/380-boucle-d-image-mesure-du-reveil/`)
pour le lot `frame-attente-mesure` (`002-boucle-d-image` A22.6 à A22.8, `014-decoupage-en-lots.md`).
Le lot `frame-echeance-au-repos-sure` a vu jusqu'à 100 ms de retard du réveil du conducteur sous
la charge de threads de même classe que lui.

**Ce que la mesure tranche.** EX-6, lu par le budget de Q-W1, voie par voie, sous macOS : retard
p99 ≤ 250 µs et p99,9 ≤ 1 ms, sans dérive, pour toute échéance de 1 à 33 ms, pour au plus 2 %
d'un cœur à 120 Hz (`budget_by_form`). Le budget se lit sous les trois charges : au repos,
sous charge, cœurs saturés (A-charge-12, A22.7 et A22.8). La voie qui tient le budget au moindre
coût devient le défaut (lot `frame-attente-precise`). Deux coûts dans le bruit se départagent
par DEC-130 : la voie dont le retard est le plus bas au-delà du bruit est prise, quel que soit
l'écart, sans seuil relatif (`002-boucle-d-image`, TM-R1). Aucune voie, témoins à part, ne tient le budget : la
question va au mainteneur, avec les chiffres de chaque voie et leur coût. Le banc choisit
seulement la voie à reprendre en deuxième passe (`rules::chosen_way`). Le défaut du moteur
reste au lot `frame-attente-precise`.

**Ce que le banc mesure.** Le retard du réveil : `Instant::now()` au retour de l'attente, moins
l'instant voulu (« Métriques », `lateness_ns`). Pour chaque série : médiane (`p50`), écart
interquartile (`iqr`), `p95`, `p99`, `p99_9`, maximum (`max`), moyenne, et les échantillons bruts
dans le dossier brut. Sur les grilles, l'instant voulu est `t0 + n · pas`, calculé depuis n : un
réveil en retard ne décale pas l'échéance suivante, et la dérive se lit (« Charge »).

| Voie (A22.7) | Classe du thread qui attend | Forme |
|--------------|-----------------------------|-------|
| A1 | `critical` | W1 (`park_timeout`) |
| A2 | `critical` | W3-25, W3-50, W3-100, W3-200, W3-500 |
| A2' | `critical` (et `unset`, `fifo`) | W5 (sémaphore de `dispatch2`) |
| A3, sans `unsafe` | `critical` (et `unset`, `fifo`) | W6 (minuterie stricte de `kqueue`, par `nix`) |
| A4' | `fifo` (`SCHED_FIFO`, priorité la plus haute) | W1, W3, W5 |
| témoin | `unset` (aucune classe : celle d'un thread neuf) | W1, W3, W5, W6 |

| Charge | Commande 1 | Commande 2 | Commande 3 |
|--------|------------|------------|------------|
| `A-repos` | rien à côté | rien à côté | rien à côté |
| `A-charge` | 8 threads de calcul sans classe | 8 threads de calcul en `critical` | 8 threads de calcul, un sur deux en `critical` |
| `A-charge-12` | autant de threads que la machine en exécute à la fois, sans classe | les mêmes, en `critical` | les mêmes, un sur deux en `critical` |

La commande 2 donne la charge de threads de même classe que le conducteur en `critical`. Pour le
thread `unset`, c'est une charge de classe plus haute ; pour le thread `fifo`, une charge d'une
autre politique. La commande 3 donne la charge mêlée de A22.7 : le thread k prend `unset` quand k
est pair, `critical` sinon. Les trois commandes rejouent A-repos : la règle de Q-W1 le lit dans
chaque résultat.

**Commandes.** Trois, l'une après l'autre : « La lancer en morceaux », plus bas. Elles tournent sur le
même commit, l'arbre propre, sans commit tant que les trois ne sont pas finies (DEC-124).

**Résultats.** `bench/resultats/P1/prep-frame-attente-a-unset-critical-fifo.json` (commande 1) et
`bench/resultats/P1/prep-frame-attente-a-unset-critical-fifo-charge-critical.json` (commande 2) et
`bench/resultats/P1/prep-frame-attente-a-unset-critical-fifo-charge-unset-critical.json`
(commande 3), noms posés par « Format du résultat ». La mesure publiée (`prep-frame-attente.json`) reste
intacte.

**La passe en deux temps (choix du mainteneur du 2026-12-21, spec 380).** A22.7 demande 10⁵
attentes par voie. Une voie est une forme dans une classe du thread qui attend (W5 en `critical`,
par exemple). Un second choix du même jour limite la deuxième passe à la voie choisie, sous la
seule charge de même classe : sur toutes les voies qui tiennent le budget, elle durerait de 2 à
33 jours.

1. La première passe fait tourner toutes les voies, dans chaque commande, avec 1 000 attentes
   par échéance relative et les grilles de 34 s. Elle lit le budget de Q-W1, voie par voie
   (`budget_by_form`).
2. La deuxième passe tourne seulement dans la commande 2 : chaque thread de charge y est en
   `critical`, la classe du conducteur du moteur (`second_pass.rs`, `SAME_CLASS_LOAD`). Les
   commandes 1 et 3 ne la lancent pas ; la mesure publiée, sans classe de charge, non plus.
3. Elle reprend une seule voie : celle qui devient le défaut. C'est la voie de moindre coût parmi
   celles dont le budget tient (`holds` vrai) à la première passe de la commande 2. Le coût est
   la part d'un cœur au pas (120 Hz), la plus haute des trois charges, comme le budget la lit
   (`cpu_share_of_a_core_at_step_rate`). Un budget manqué ou non mesuré ne passe pas.
   Un témoin n'est jamais choisi : W2 et W4, qu'aucun autre thread ne peut réveiller, et la classe
   `unset`, que le conducteur du moteur ne garde pas. Son budget est publié comme les autres.
4. Deux coûts se comparent par la règle du bruit (DEC-130, `noise_gap_of_means` de
   `bench/shared`). Chaque coût est une seule valeur, sans écart interquartile publié : deux coûts
   sont donc dans le bruit seulement s'ils sont égaux. Dans le bruit, le pire p99,9 le plus bas
   l'emporte, puis le pire p99 le plus bas, puis la voie la première dans l'ordre demandé
   (classes, puis formes).
5. La voie choisie tourne une fois, sous les trois charges de la commande 2. Chaque série y fait
   `T3DD_PREP_FRAME_A_SECOND_PASS_WAITS` attentes (10⁵ par défaut), échéance relative et grille.
   Seules tournent les échéances et les cadences que lit Q-W1 : échéance ou pas de grille entre
   1 et 33 ms (`rules::reads_the_deadline`). La limite d'une série est levée : aucune série n'est
   coupée. Chaque échéance et chaque grille tourne dans son propre lancement ; une grille dure le
   nombre entier de secondes le plus petit qui tient 10⁵ pas à sa cadence.
6. Le résultat publie les deux passes : la première dans `result.a` et `result.questions`, la
   deuxième dans `result.a_second_pass`, avec Q-W1 relu sur elle seule (« Format du résultat »).

Aucune voie, témoins à part, ne tient le budget à 1 000 attentes : la deuxième passe ne lance
rien, et le résultat le dit. Les commandes 1 et 3 publient aussi `result.a_second_pass` : les voies
qui tiennent, et la raison pour laquelle rien n'est lancé.

**Durée, estimée, pas mesurée.** Première passe, par commande : 8 formes × 3 classes = 24 séries
par échéance. Aux échéances relatives, 1 000 attentes de 1 + 4 + 8,3 + 16,7 + 33,3 ms font 63 s,
plus un quart de retard au plus : environ 80 s par série, 32 min par charge. Sur les grilles,
5 cadences × 34 s × 24 séries font 68 min par charge. Une charge : environ 1 h 40. Trois charges :
**environ 5 h par commande**, plus le build (une minute environ), la pause de 60 s et l'attente
du calme. Chaque commande refait A-repos, pour environ 1 h 40 (« Durée »). Les trois commandes :
**environ 15 h**.

Deuxième passe, dans la commande 2 seulement, pour la seule voie choisie, par charge : 10⁵
attentes aux cinq échéances relatives font 6 333 s, plus un quart de retard au plus, soit environ
2 h 13 ; 10⁵ pas à chacune des cinq cadences (1/30 + 1/60 + 1/120 + 1/144 + 1/240 s) font
6 944 s, soit environ 1 h 56. Une charge : environ 4 h 10. Les trois charges : **environ 12 h 30
de plus**.

| Commande | Première passe | Deuxième passe | Durée |
|----------|----------------|----------------|-------|
| 1 | environ 5 h | aucune | environ 5 h |
| 2 | environ 5 h | environ 12 h 30 (la voie choisie ; rien si aucune voie ne tient) | environ 17 h 30 |
| 3 | environ 5 h | aucune | environ 5 h |
| les trois | environ 15 h | environ 12 h 30 | **environ 27 h 30** |

Avec 10⁵ attentes partout et en une seule passe, chaque commande prendrait environ 11 jours. Ce chiffre compte aussi les grilles de cadences, que les 4,6 jours de la spec 380 ne comptent pas : il est donc plus grand.

**Réglages qui diffèrent du défaut, et pourquoi.**

| Réglage | Valeur de la mesure | Défaut | Pourquoi |
|---------|---------------------|--------|----------|
| `T3DD_PREP_FRAME_PARTS` | `A` | `A,B,C,D` | seule la partie A mesure le retard d'une attente |
| `T3DD_PREP_FRAME_A_CONDUCTOR_CLASSES` | `unset,critical,fifo` | `unset` | A1 et A2 en `critical`, A4' en `fifo`, `unset` en témoin, dans les mêmes lancements |
| `T3DD_PREP_FRAME_A_LOAD_CLASSES` | `unset`, puis `critical`, puis `unset,critical` | `unset` | la charge de threads de même classe que le conducteur, puis la charge mêlée (A22.7) |
| `T3DD_PREP_FRAME_A_FORMS` | `W1,W3,W5,W6` | `W1,W2,W3,W4-default,W4-spin-hint` | les voies de A22.7 ; W2 et W4 sont des témoins déjà publiés, qu'aucun autre thread ne peut réveiller |
| `T3DD_PREP_FRAME_A_DEADLINES_NS` | les cinq de la règle, de 1 à 33,3 ms | aussi 0,5 et 100 ms | 0,5 et 100 ms sont hors de la fenêtre de la règle |
| `T3DD_PREP_FRAME_A_GRID_SECONDS` | `34` | `60` | une grille de 34 s fait 1 020 attentes à 30 Hz, la cadence la plus lente, au-dessus des 1 000 du p99,9 (30 s n'en ferait que 900, et le p99,9 à 30 Hz serait `null`) ; 60 s porterait les 68 min de grilles par charge à 2 h |

**L'énergie par image (B8).** La spec 380 la demande sans droits d'administrateur (choix du
mainteneur du 2026-12-21). Le programme mesuré lit l'énergie de son propre processus avant et
après chaque passage d'une série, et en fait la somme. Il la divise par les attentes de la série :
une attente est une image. Aux échéances relatives, une série tourne par tranches qui alternent
avec les autres séries ; chaque tranche est encadrée de ses deux lectures. Une grille est encadrée
en une fois.

- Sous macOS, la lecture passe par la crate-frontière `t3dd_apple_process_energy` :
  `proc_pid_rusage` dans sa version 6, champ `ri_energy_nj`, l'énergie du processus comptée par le
  système, en nanojoules. Aucune crate sûre ne la donne (recherche du 2026-12-21) :
  `libproc` 0.15.0 (MIT) s'arrête à la version 4, dont `ri_billed_energy` n'est pas l'énergie
  du processus lui-même ; `darwin-libproc` 0.2.0 n'est plus maintenue depuis 2020 et s'arrête
  aussi avant la version 6 ; `macpow` 0.3.0 (MIT) lit `ri_energy_nj` dans une fonction privée, et
  sa fonction publique parcourt tous les processus. Le dossier de l'`unsafe` est dans la
  documentation de la crate (DEC-083, DEC-086).
- Hors de macOS, la série dit « not measured here » avec sa raison (DEC-148). `libc` déclare
  `proc_pid_rusage` pour macOS seulement : iOS, iPadOS, tvOS et visionOS l'interdisent à une
  application.
- Le système refuse la version 6, ou ne compte pas l'énergie (le champ vaut 0) : la série dit
  « not measured » avec sa raison. Un zéro n'est jamais publié comme une mesure. Une seule
  lecture manquée suffit : la série ne publie jamais l'énergie d'une partie de ses attentes.
- La résolution de `ri_energy_nj` n'est pas vérifiée : le système peut la mettre à jour par pas.
  Une attente courte peut tomber sous le pas du compteur. L'énergie d'une série entière est alors
  juste, mais la valeur par image n'a pas été comparée à la résolution du compteur.
- L'énergie est celle du processus entier : le thread qui attend, le thread principal, et sous
  charge les threads de charge. A-repos donne donc l'énergie de l'attente presque seule.

### La lancer en morceaux

La mesure dure plus d'une nuit. Elle se coupe donc en morceaux, gardés d'une commande à la suivante
(`src/pieces.rs`). Un arrêt ne perd que le morceau en cours.

**L'état du Mac.** Vérifie chaque point avant chaque commande :

- secteur branché, batterie chargée, mode d'énergie « haute performance », capot ouvert ;
- aucune autre application au premier plan, aucune compilation, aucun autre banc, aucun agent qui
  travaille ; la charge des autres programmes sous la limite de `bench/shared/` ;
- un arbre de travail git à part, propre, sur le commit à mesurer ; ne change ni son commit ni ses
  fichiers avant la fin des trois commandes ;
- un terminal au premier plan ; `caffeinate -d -i -s` empêche la veille de l'écran et du système :
  un écran qui s'éteint au milieu d'un morceau change l'état mesuré.

**Les lignes à lancer**, depuis la racine de cet arbre :

```
reveil() { # $1 : le nom de la reprise ; $2 : les classes des threads de charge
  T3DD_PREP_FRAME_PARTS=A \
  T3DD_PREP_FRAME_A_CONDUCTOR_CLASSES=unset,critical,fifo \
  T3DD_PREP_FRAME_A_LOAD_CLASSES="$2" \
  T3DD_PREP_FRAME_A_FORMS=W1,W3,W5,W6 T3DD_PREP_FRAME_A_MARGINS_US=25,50,100,200,500 \
  T3DD_PREP_FRAME_A_DEADLINES_NS=1000000,4000000,8333333,16666667,33333333 \
  T3DD_PREP_FRAME_A_GRID_HZ=30,60,120,144,240 T3DD_PREP_FRAME_A_GRID_SECONDS=34 \
  T3DD_PREP_FRAME_A_RESUME="$1" T3DD_PREP_FRAME_A_MINUTES="${MINUTES:-60}" \
    caffeinate -d -i -s cargo run --locked --manifest-path bench/prep-frame-attente/Cargo.toml \
    --target-dir target/bench/prep-frame-attente -- \
    --output "bench/resultats/brut/prep-frame-attente-$1.json"
}
reveil commande-1 unset
reveil commande-3 unset,critical
reveil commande-2 critical
```

La commande 2 passe la dernière : sa deuxième passe dure environ 12 h 30 sur une seule voie. Les
résultats des commandes 1 et 3 disent avant elle si cette voie tient aussi sous leurs charges.

1. Lance la première ligne `reveil commande-1 unset`.
2. Elle finit par « paused before the piece … » (sortie 3) : relance la même ligne, tout de suite ou
   un autre jour. Les morceaux faits ne se refont pas.
3. La commande 2 finit une fois par « paused before the second pass … » (sortie 3). Le message nomme la
   voie choisie et chaque morceau pris hors du calme. Efface d'abord les fichiers de ces morceaux, s'il y
   en a. Cherche ensuite la voie dans les résultats des commandes 1 et 3, `budget_by_form[]`. `holds` y vaut
   `true` : relance la même ligne. Sinon, arrête-toi : la question va au mainteneur.
4. Elle finit par `result …` (sortie 0) : passe à la ligne suivante.
5. Un autre message est un refus ou une faute : lis-le et corrige sa cause, puis relance.
6. Les trois résultats écrits : déplace-les sous leurs noms de « Résultats », puis committe-les.
7. Efface alors les dossiers `resume-commande-1` à `resume-commande-3` et les dossiers bruts (DEC-131).

Le résultat s'écrit d'abord sous `bench/resultats/brut/`, que git ignore. Sous `P1/`, il rendrait
l'arbre sale, et la commande suivante serait refusée.

**Les morceaux et leur durée, estimée, pas mesurée.** `T3DD_PREP_FRAME_A_MINUTES` (60 ici) arrête une
commande avant le premier morceau qui partirait après ce temps. `MINUTES=1` fait un morceau par
commande. Chaque commande ajoute le build, la pause de 60 s et l'attente du calme (10 min au plus).

| Passe | Morceau, sous chaque charge | Durée d'un morceau |
|-------|------------------------------|--------------------|
| première (18 morceaux par commande) | les cinq échéances relatives, 24 séries | environ 32 min |
| première | une cadence de grille, 24 séries ; cinq morceaux | environ 14 min |
| deuxième (30 morceaux, commande 2 seulement) | une échéance relative : 1 ; 4 ; 8,3 ; 16,7 ; 33,3 ms | environ 2, 8, 17, 35 et 70 min |
| deuxième | une grille : 240, 144, 120, 60, 30 Hz | environ 7, 12, 14, 28 et 56 min |

Le morceau le plus long dure environ 32 min à la première passe et 1 h 10 à la deuxième. Une série de
10⁵ attentes à 33,3 ms ne se coupe pas : son p99,9 et sa dérive se lisent sur la série entière.

**Ce qu'un morceau garde.** Chaque morceau fini est écrit dans
`bench/resultats/brut/prep-frame-attente/resume-<nom>/`, avec l'état de la machine avant et après lui.
Il porte le commit, les réglages et le build qui l'ont fait, la version du système, la source du
courant et le mode d'énergie. Un morceau d'une autre mesure arrête la
commande : deux mesures ne se mêlent jamais. Une grille seule garde l'ordre des formes et la première
classe qu'elle aurait dans un lancement entier (`grid_rates_before`).

**Lire le résultat.** Lis ces champs dans cet ordre :

1. `result.a_pieces.every_piece_at_rest`. Il doit valoir `true`. Sinon `pieces_not_at_rest` nomme
   chaque morceau et sa raison : efface son fichier et le fichier de résultat, puis relance la même
   ligne. Le `machine_at_rest` de l'enveloppe ne parle que de la dernière commande.
2. `result.conductor_class.born` et `result.a[].result.load_classes`. Aucune pose ne doit dire
   `degraded: true`.
3. `result.questions.Q-W1`, pour chaque classe : `budget_by_form[]`. `holds: true` dit que la voie tient
   le budget ; `false`, qu'elle le manque ; `null`, qu'il n'est pas mesuré. Les pires p99 et p99,9, avec
   leur charge et leur échéance, disent où.
4. Commande 2 : `result.a_second_pass`. `way` est la voie choisie ; `questions.Q-W1` relit son budget sur
   10⁵ attentes. C'est cette lecture qui décide du défaut (lot `frame-attente-precise`).
5. Commandes 1 et 3 : la voie choisie doit y tenir aussi son budget. Sinon, écris-le dans le rapport.
6. `result.conductor_class`, « Lecture des classes » : ce que la classe `critical` change.
7. `energy_nj_per_frame` : lis-le sur A-repos.

Aucune voie, témoins à part, ne tient le budget : la question va au mainteneur, avec les chiffres de
chaque voie.

### La mesure courte : choisir la voie en une commande

Cette commande compare seulement les quatre voies qui restent en jeu, dans la classe du conducteur, sous
la charge de même classe. Elle garde les mêmes seuils et les mêmes nombres d'attentes.

```
T3DD_PREP_FRAME_PARTS=A T3DD_PREP_FRAME_A_CONDUCTOR_CLASSES=critical T3DD_PREP_FRAME_A_LOAD_CLASSES=critical \
T3DD_PREP_FRAME_A_FORMS=W1,W3,W5,W6 T3DD_PREP_FRAME_A_MARGINS_US=500 \
T3DD_PREP_FRAME_A_DEADLINES_NS=1000000,4000000,8333333,16666667,33333333 \
T3DD_PREP_FRAME_A_GRID_HZ=30,60,120,144,240 T3DD_PREP_FRAME_A_GRID_SECONDS=34 \
T3DD_PREP_FRAME_A_RESUME=courte T3DD_PREP_FRAME_A_MINUTES=60 \
  caffeinate -d -i -s cargo run --locked --manifest-path bench/prep-frame-attente/Cargo.toml \
  --target-dir target/bench/prep-frame-attente -- \
  --output bench/resultats/brut/prep-frame-attente-courte.json
```

- Durée estimée, pas mesurée : environ 50 min, en 18 morceaux de 2 à 6 min. Une coupure ne perd qu'un
  morceau.
- Elle s'arrête une fois, avant la deuxième passe, et nomme la voie choisie. La deuxième passe (10⁵
  attentes, environ 12 h 30) part seulement si la même commande est relancée.
- Elle donne la voie. Elle ne remplace ni la deuxième passe, ni les charges des commandes 1 et 3.

**Pourquoi ces voies.** macOS retarde une minuterie d'une part de l'attente, selon la classe du thread. Ses
réglages se lisent par `sysctl kern` (lus le 2026-12-31, macOS 27.2) : `timer_coalesce_tier0` (classe la plus
haute) permet 1/8 de l'attente, 1 ms au plus ; `timer_coalesce_fp` (priorité fixe) permet la même chose ;
`timer_coalesce_tier1` permet 1/4, 5 ms au plus. À 8,3 ms, 1/8 vaut déjà 1 ms : le budget est de 250 µs.
Seule une minuterie demandée stricte (W6) sort de cette règle, d'après la documentation du système
(`man kqueue`, `NOTE_CRITICAL`). C'est une prévision ; la mesure décide.

### Sur une machine macOS virtuelle

La spec 380 la demande aussi (demande 143). Le contrôle `wake delay` de GitHub
(`.github/workflows/wake-delay.yml`) la joue sur `macos-latest`, une machine virtuelle. Elle ne part que
sur demande :

```
git push origin <commit>:refs/heads/lot/frame-attente-mesure-virtuelle
gh run list --branch lot/frame-attente-mesure-virtuelle --workflow "wake delay"
gh run download <numéro>
git push origin --delete lot/frame-attente-mesure-virtuelle
```

- Trois travaux tournent à la fois, un par charge : sans classe, en `critical`, mêlée. Durée
  mesurée le 2026-12-31 : 2 h 10 environ chacun.
- Formes : W1 (`park_timeout`, l'attente du moteur) et W2 (`sleep`), les deux appels de la trace de
  la demande 143, et W6 (la minuterie stricte), dans les classes `unset` et `critical`. Échéances : celles de Q-W1, et 20 ms, celle de la trace.
- Les autres voies et les 10⁵ attentes restent à la machine de mesure. `budget_by_form` y
  lit donc W1, W2 et W6 seulement.
- Lis la même suite de champs. La machine est partagée : elle peut ne pas être au repos, et le résultat
  le dit. L'énergie peut y manquer.
- Ses chiffres disent si le retard vient aussi de la machine virtuelle. Ils ne valent pas mesure de
  performance (`docs/regles/08-machine-de-reference.md`) et ne choisissent aucune voie.

À chaque envoi d'une branche `lot/frame-attente-mesure…`, le même contrôle vérifie le format, les lints et les
essais du banc sur les trois systèmes. Sous macOS, il joue aussi un essai à blanc en morceaux. Un essai à
blanc n'est pas une mesure.

**Ce que la mesure ne mesure pas, et pourquoi.**

- **L'énergie d'un seul thread** : le système compte l'énergie du processus, pas celle d'un
  thread. Sous charge, l'énergie par image de B8 comprend celle des threads de charge ; seule la
  charge A-repos donne l'énergie de l'attente presque seule (« L'énergie par image (B8) »).
- **A3 par la bibliothèque de répartition** et **A4** (politique de thread à contrainte de temps
  d'Apple) : elles demandent un `unsafe`. Elles passent au banc seulement par la crate-frontière du
  lot `frame-attente-frontiere` (A22.8), et seulement si aucune voie sûre, W6 comprise, ne tient la
  règle.
- **A5** (le lien d'affichage comme source du réveil) : il tient à la cadence de l'écran, en P2.
- **`round-robin`** : c'est un réglage, hors des trois commandes. `SCHED_RR` ne diffère de
  `SCHED_FIFO` qu'entre threads de même priorité qui tournent sans dormir ; le conducteur dort
  entre deux échéances.
- **Les autres systèmes** (Windows, Linux, Android) : conçus sans être mesurés ici (DEC-142,
  DEC-148). Le programme mesuré compile sous Linux (W5 y est refusée) et sous Windows (W5, `fifo`
  et `round-robin` y sont refusés). Ce qui sera retenu pour macOS ne vaut pas pour eux.
- **Le code du moteur** (`ParkWaiter`) : le banc mesure les appels de la plateforme. L'essai du
  moteur (`conductor_wake_within_budget_1_to_33_ms`) appartient au lot `frame-attente-precise`.
- **Le réveil par un autre thread** dans ces classes (partie B) : la spec 380 ne le demande pas.
- **Les 10⁵ attentes, pour les voies non choisies et sous les commandes 1 et 3** : elles ne sont
  pas mesurées (choix du mainteneur du 2026-12-21, spec 380). Seule la voie choisie les reçoit,
  sous la commande 2.

**État de l'art de la mesure d'un réveil (DEC-313), lu le 2026-12-21.**

| Source | Ce qu'elle fait | Ce que le banc en prend |
|--------|-----------------|-------------------------|
| `cyclictest` (rt-tests), https://man.archlinux.org/man/cyclictest.8.en | un thread par cœur, à une priorité donnée, se réveille sur une minuterie absolue ; il publie le retard minimum, moyen et maximum, et un histogramme | l'instant voulu absolu sur la grille, le maximum publié, la classe du thread posée et relue |
| traceur `timerlat` de Linux, https://docs.kernel.org/trace/timerlat-tracer.html | le retard du réveil est la différence entre l'heure courante et l'heure absolue où la minuterie devait expirer ; il sépare le retard de l'interruption et celui du thread | la même définition du retard ; la séparation demande un traceur du noyau, absent de macOS sans les droits d'administrateur : non prise |
| Apple, « Prioritize Work at the Task Level », https://developer.apple.com/library/archive/documentation/Performance/Conceptual/power_efficiency_guidelines_osx/PrioritizeWorkAtTheTaskLevel.html | le système règle la latence des minuteries d'un thread selon sa classe de qualité de service | la classe de chaque thread, qui attend ou qui charge, posée et relue ; une mesure par classe |
| Apple, « Minimize Timer Usage », https://developer.apple.com/library/archive/documentation/Performance/Conceptual/power_efficiency_guidelines_osx/Timers.html | le système regroupe les minuteries dans une marge de tolérance | une raison possible du retard qui grandit avec l'attente ; le banc lit chaque échéance de 1 à 33 ms |

Le banc garde tous les échantillons bruts au lieu d'un histogramme : un histogramme se refait
depuis eux, l'inverse est faux.

## Métriques

| Métrique | Unité | Définition exacte |
|----------|-------|-------------------|
| `lateness_ns` (A) | ns | `Instant::now()` au retour de la forme − échéance : p50, p90, p95, p99, p99,9, max, moyenne, quartiles et écart interquartile (`iqr`) ; d'une série vide, chacun `null` (non mesuré), seul `count` à 0 ; le p95 depuis le lot `frame-attente-mesure` (absent des résultats versés avant) |
| `load_classes` (A) | nom | par thread de charge : la classe demandée, ce qu'il a lu à sa naissance, posé et relu (comme `conductor_classes`) |
| `budget_by_form` (A, Q-W1) | oui/non, ns | par classe et par forme : les pires p95, p99 et p99,9, les quatre portes du budget de Q-W1 et `holds` (« Comment le banc lit chaque règle ») |
| `early_returns`, `earliness_ns` (A) | nombre, ns | appels qui dorment revenus avant l'instant demandé, et de combien le premier de chaque attente (une valeur par attente au plus : la série ne grandit pas pendant une attente) ; aucun : `count` 0, ses quantiles, sa moyenne et son max `null` (`bench_runner::quantile`, `bench_runner::mean` ; 0 dans les résultats versés avant le 2026-12-05, et avant la fusion de `lot/P1-outillage-bancs-communs` pour la moyenne et le max) |
| `under_sampled_for_p99_9` (A) | oui/non | moins de 1 000 attentes : le p99,9 de la série est `null` |
| `calls` (A) | nombre | appels qui dorment |
| `cpu_share_of_a_core` (A) | part | temps CPU du thread qui attend ÷ temps écoulé de la série |
| `process_energy_nj` (A, B8) | nJ | somme, sur chaque passage de la série, de l'énergie du processus lue après moins celle lue avant (`ri_energy_nj`, macOS) ; `null` quand une lecture manque ou vaut 0 |
| `energy_nj_per_frame` (A, B8) | nJ | `process_energy_nj` ÷ attentes de la série (une attente, une image) ; `null` quand l'énergie n'est pas lue |
| `energy_not_measured` (A, B8) | texte | `null` quand l'énergie est lue ; sinon la raison : hors de macOS, ou version 6 refusée ou énergie non comptée par le système |
| `spin_share` (A, W3) | part | temps passé à tourner ÷ temps écoulé de la série |
| `missed_deadlines`, `drift` (A, grille) | nombre, ns | échéances dont le retard atteint ou dépasse un pas ; premier et dernier dixièmes (médiane, écart interquartile, verdict), pente en ns par seconde |
| `position_at_this_rate`, `thermal_pressure_level_before`, `_after` (A, grille) | rang, niveau | place de la forme dans l'ordre de sa cadence ; pression thermique avant et après sa grille (0 : nominale) |
| `latency_ns` (B, endormi) | ns | reprise du conducteur − heure écrite par le réveilleur avant l'appel ; d'une série vide, chaque chiffre `null` (non mesuré), seul `count` à 0 |
| `latency_p99_per_round` (B, endormi) | ns | la p99 de chaque tour de la série (un tour fait `T3DD_PREP_FRAME_B_ROUND_WAKES` réveils, d'où une p99 lue sur une centaine de valeurs au défaut), publiées dans l'ordre des tours (`p99s`), puis leur médiane et leur écart interquartile (`median`, `iqr`, `rounds`) : l'entrée de l'arrêt (2) du réveil à drapeau, lu par Q-W3 (`002-boucle-d-image` A32.3) ; `null` pour B1F-store et un conducteur éveillé |
| `waker_cost_ns`, `clock_pair_ns`, `waker_cost_mean_less_clock_ns` (B) | ns | durée de l'appel de réveil vue par le réveilleur ; paire vide de lectures d'horloge ; moyenne de tous les appels moins celle de toutes les paires, publiée à côté, lue par aucune règle ; `null` si l'une des deux séries est vide (pour `waker_cost_ns` et `clock_pair_ns` : chaque chiffre `null`, seul `count` à 0) |
| `waker_cost_lowest_mean_less_clock_ns`, `kept_percent` (B) | ns, % | moyenne des `kept_percent` % d'appels les moins chers moins celle des `kept_percent` % de paires vides les moins chères : le coût corrigé que lisent Q-W3 et Q-W4 (à zéro ou en dessous : sous la résolution de l'horloge, `below_the_clock_resolution` dans Q-W3 ; `null` si l'une des deux séries est vide : les règles Q-W3 et Q-W4 le lisent « non mesuré », jamais « sous la résolution de l'horloge » ; l'essai `an_empty_series_writes_a_null_cost_that_no_rule_reads_as_under_the_clock`) |
| `clock_tick_ns` (A, B, D) | ns | le pas de l'horloge, un réel, lu au début du lancement par la fonction commune de `bench/shared` (`clock_step_ns` : la moyenne des changements d'un seul pas sur `T3DD_PREP_FRAME_TICK_CHANGES` changements) |
| `class`, `first_class` (A) | nom | classe du thread qui a joué la série ; classe passée la première au premier tour (échéances relatives) ou pour la forme (grilles) |
| `wakes_refused`, `spurious_returns`, `issued_before_waiting` (B) | nombre | `try_send` refusés ; retours d'attente sans réveil ; réveils émis avant que le conducteur attende, hors échauffement |
| `process_cpu_ns_per_second` (C) | ns/s | temps CPU du processus entre `start` et `stop` ÷ durée |
| `thread_returns_per_second` (C) | 1/s | retours du thread qui attend, vus de l'intérieur |
| `context_switches_per_second`, `idle_wakeups_per_second` (C) | 1/s | `CSW` et `IDLEW` de `top -c e` (mode absolu), du premier au dernier échantillon |
| `ns_per_pass` (D) | ns | médiane, quartiles, écart interquartile du temps d'une passe |
| `passes_per_sample`, `pace_batch_ns`, `pace_under_least_batch` (D) | nombre, ns, oui/non | un par tour : passes d'un échantillon ; durée du lot d'échauffement qui en a fixé le rythme ; oui quand aucun des derniers lots comparés n'a duré `T3DD_PREP_FRAME_D_LEAST_BATCH_US` (le repli) |
| `bytes_per_second_at_median` (D) | octets/s | (octets lus + écrits par passe) ÷ médiane ; `null` (non mesuré) quand la médiane ne l'est pas, jamais 0 |
| `fewest_threads_in_the_noise_of_the_fastest` (D) | nombre | nombre de threads au-delà duquel le débit ne monte plus |

## Format du résultat

Un seul JSON, `bench/resultats/P1/prep-frame-attente.json` avec les réglages par défaut. Une
variante prend un autre nom, pour qu'une remesure n'écrase jamais la mesure publiée (et
`bench/shared/` refuse d'écrire sur un résultat qui existe) : au nom publié s'ajoutent les
parties lancées quand ce ne sont pas les quatre (`-a`, `-d`, `-ad`…), puis les classes de la
partie A quand ce ne sont pas celles par défaut et que la partie A tourne (`-unset-critical`),
puis celles de ses threads de charge quand ce ne sont pas celles par défaut (`-charge-critical`).
Ainsi `bench/resultats/P1/prep-frame-attente-a-unset-critical.json` pour la partie A seule dans
les deux classes, `bench/resultats/P1/prep-frame-attente-d.json` pour la partie D seule. Le nom
ne dit ni les formes ni les charges : deux variantes qui ne diffèrent que par elles se
distinguent par `--output`, sinon `bench/shared/` refuse d'écrire. Le nom est posé une fois,
après la lecture des réglages, par `VariantOutput` de `bench/shared/`.

- l'enveloppe de `bench/shared/` : banc, essai ou non, machine au repos ou non et pourquoi,
  date, commit (lu au départ, relu à la fin), changements de l'arbre, commande (rejouable
  depuis la racine), réglages `T3DD_*` posés, machine et OS, réglages effectifs
  (`bench_settings`), programmes mesurés, attente, conditions avant et après, compilateurs
  vus, durées ;
- `result.toolchain`, `result.resolved_versions` (nom, version, licence), `result.build` (la
  commande de build rejouable depuis la racine), `result.cpu_level` (l'hôte et le niveau de CPU
  lus sur la machine, l'architecture, les extensions de `native` (`target_features`), celles du
  nom seul (`level_target_features`), l'écart que le build ajoute (`feature_gap`), celles du
  niveau par défaut (`default_target_features`), la commande qui a lu chacun —
  `host_read_with`, `level_read_with`, `native_features_read_with`, `level_features_read_with`,
  `default_features_read_with` — et le dossier où ils ont été lus, `read_in` ;
  `level_checked_against_default` et `features_differing_from_default`, voir « Protocole »,
  Build ; absent de la mesure versée, qui a tourné en `apple-m1`), `result.compiled` (ce que `--describe` a dit, dont le défaut de
  `spin_sleep`) ;
- `result.noise_rule` (la règle du bruit, et ce que chaque lecture compare : deux médianes
  dans le programme mesuré, les moyennes des `T3DD_PREP_FRAME_B_KEPT_PERCENT` (99) %
  d'appels les moins chers, moins l'horloge, dans Q-W4 ; depuis le lot de nettoyage du
  2026-11-19, elle commence par le texte commun de `bench/shared`,
  `noise_rule_text_with_the_clock`, « DEC-103, the noise rule of bench_runner between two
  medians (noise_gap), the step of the clock given: … below the clock's resolution », suivi de
  « ; 1.5 steps being one step at most in whole nanoseconds, the step read in the same launch:
  for the drift of part A … ; the same rule under its second name, noise_gap_of_means, for
  Q-W4's means … » (la précision sur la nanoseconde rattachée au pas, le facteur lu dans
  `ONE_STEP_FACTOR` ; dans le texte du premier commit de ce lot, elle suivait le nom du verdict :
  « … below the clock's resolution (one step at most in whole nanoseconds), the step read in the
  same launch: … ») ; avant ce lot, elle commençait par « a gap is read only past 2 times … ; one rule, of bench/shared,
  under two names: noise_gap for medians … » : les mêmes règles, aucun verdict ne
  change), `result.questions`
  (Q-W1 à Q-W7 : règle, chiffres lus, seuils tenus ; Q-W1, Q-W2 et Q-W6 pour chaque classe de
  la partie A, sur ses seules séries) ;
- `result.conductor_class` : les classes demandées, ce que les threads de chaque lancement de A
  ont lu à leur naissance, posé et relu, et, quand les deux classes ont tourné, la lecture de
  `critical` contre `unset` (« Lecture des classes ») ;
- `result.a[]` (une entrée par charge), `result.b`, `result.c[]` (une par période),
  `result.d` : le résumé de chaque lancement et les conditions de la machine après lui ;
- `result.a_second_pass` (`null` sans la partie A) : la deuxième passe de A (spec 380) ; sa
  règle (`rule`), ses attentes par série (`waits_per_series`), les classes de charge sous
  lesquelles elle tourne (`runs_under_load_classes` : `critical`, la commande 2), les voies qui
  tiennent le budget de Q-W1 à la première passe (`ways_holding_the_budget` : classe, forme, coût
  au pas, pires p99,9 et p99), la voie choisie (`way`, `null` sans voie ou hors de la commande 2),
  sa lecture (`reading`), ses lancements (`launches[]`, un par charge et par échéance ou cadence :
  `a2-<charge>-<classe>-<forme>-deadline-<ns>`, `a2-<charge>-<classe>-<forme>-grid-<Hz>`) et Q-W1 relu
  sur elle seule (`questions.Q-W1`, pour sa classe). Les deux passes sont publiées dans le même
  résultat : la première dans `result.a` et `result.questions`, la deuxième ici ;
- `result.a_pieces` (`null` sans `T3DD_PREP_FRAME_A_RESUME`) : le nom de la reprise, le nombre de
  lancements, `every_piece_at_rest` et `pieces_not_at_rest` (chaque morceau autour duquel la machine
  n'était pas au repos, et pourquoi). `result.a[]` a alors un lancement par morceau
  (`a-<charge>-relative`, `a-<charge>-grid-<Hz>`), avec en plus `conditions_before`, `not_at_rest` et
  `raw_folder`, le dossier brut de ses échantillons.

Les chemins sous le dossier personnel y sont écrits `<home>`, le nom d'utilisateur `<user>`.

## Lecture des classes (DEC-130)

Avec `T3DD_PREP_FRAME_A_CONDUCTOR_CLASSES=unset,critical`, chaque série de la partie A tourne
dans les deux classes, dans le même lancement, en alternance (« Équité dans A ») : la comparaison
ne mêle ni deux commits, ni deux machines, ni deux moments. Chaque série en `critical` est lue
contre la même série (même charge, même forme, même genre, relative ou grille, même échéance) en
`unset`. Aux échéances relatives, les tranches des deux classes alternent et chacune passe la
première aussi souvent que l'autre : une dérive de la machine tombe sur les deux. Les grilles,
elles, tournent l'une après l'autre : une paire de grilles dont la pression thermique, avant ou
après, diffère d'une classe à l'autre ne reçoit aucun verdict (« not read: the thermal pressure
differed between the two grids ») ; une paire dont l'une des quatre lectures manque non plus
(« not read: the thermal pressure could not be read » : hors de macOS, elle n'est pas lue,
DEC-148). Les pressions des deux grilles sont publiées avec la paire.
Lecture DEC-130, sans seuil entre les deux options : **la classe `critical` gagne une
série quand elle y abaisse le retard médian au-delà du bruit**, quel que soit l'écart (la règle
du bruit, avec son cas « below the clock's resolution », et le pas de l'horloge lu dans le
lancement) ; un écart dans le bruit garde la classe `unset`. Le verdict de chaque paire est
« lower in critical », « higher in critical », « in the noise » ou « below the clock's
resolution » ; `verdicts` les compte pour toutes les formes, `verdicts_of_w1` pour W1 seule, la
méthode du conducteur. Les p99 et p99,9, que gardent Q-W1 et Q-W2, sont publiés à côté, et
`first_class` dit quelle classe est passée la première. Une pose de `critical` que le système a
dégradée (`degraded`) dans un lancement ne donne aucun verdict : la lecture dit pourquoi. Q-W1,
Q-W2 et Q-W6 se jugent pour chaque classe, sur ses seules séries ; une classe dont la pose a été
dégradée dans un lancement y dit « not measured: the pose of <classe> was degraded ». Un thread
de charge dont la pose a été dégradée dans un lancement (`result.a[].result.load_classes`) fait
dire à toutes les classes « not measured: the pose of a load thread was degraded », et la
comparaison de `critical` à `unset` ne donne aucun verdict : la charge n'était pas celle
demandée. C'est sur `critical` que `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md` §3.5 juge Q-W1 et Q-W2.

Le texte de cette lecture (la `rule` du bloc des classes) cite la règle du bruit par le texte
commun de `bench/shared` (`noise_rule_text_with_the_clock`) depuis le lot de nettoyage du
2026-11-19 : « (DEC-103, the noise rule of bench_runner between two medians (noise_gap), the
step of the clock given: a gap is read only past 2 times the larger interquartile range of the
two; otherwise: in the noise; both ranges zero and the gap under 1.5 steps of the clock: below
the clock's resolution; 1.5 steps being one step at most in whole nanoseconds, the step read in
the launch) » ;
avant : « (DEC-103, the noise rule of bench/shared: medians apart by more than twice the larger
interquartile range; never when both ranges are zero and the medians under 1.5 steps of the clock
apart, one step at most in whole nanoseconds, the step read in the launch) ». Le reste du texte
et les verdicts ne changent pas.

## Seuils

Aucun seuil de critère. Les seuils lus sont ceux des règles de la demande (plus haut) ; le
banc dit s'ils sont tenus, l'architecte de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` décide.

## Durée

Estimée sur la construction du banc, **pas mesurée** ; les champs `seconds` du résultat la
donneront.

- **A**, par charge : aux échéances relatives, environ 104 s d'attente par forme (0,5 + 1 + 4
  + 8,3 + 16,7 + 33,3 + 40 s), plus le retard au réveil, soit 16 à 24 min pour les neuf
  formes ; sur les grilles, 9 formes × 5 cadences (30 à 240 Hz) × 60 s = 45 min. Trois
  charges : **3 h 05 à 3 h 30**.
- **B** : 4 états × 3 réveils × 10⁵ réveils, chacun les 200 µs de pause plus le réveil :
  **5 à 6 min**.
- **C** : 6 périodes × (2 + 60 s + la lecture des conditions) : **environ 6,5 min**.
- **D** : 2 passes × 12 nombres de threads × 4 tailles, soit 96 séries de 3 tours
  (`result.d.result.series` en porte 96, plus 8 entrées de synthèse, `fastest_threads`, une
  par passe et par taille), soit 288 échauffements, chacun suivi de 7 échantillons visant 20
  ms. À rythme régulier, entre 288 × (0,1 s + 7 × 20 ms), **environ 1,2 min**, et 288 × (0,2
  s + 7 × 20 ms), **environ 1,6 min** : le dernier lot de l'échauffement dure à peu près
  autant que tous les précédents, donc l'échauffement reste sous le double de
  `T3DD_PREP_FRAME_D_WARMUP_MS`. Plus le tirage des données. Sous charge, pas de borne haute
  : un échantillon dure plus que visé quand il tourne plus lentement que le plus rapide des
  lots comparés.
- Avant : le build (quelques dizaines de secondes, LTO complète), la pause de 60 s et
  l'attente réglée.

Total estimé : **environ 3 h 35** (3 h 20 à 3 h 50) ; mesuré le 2026-11-18, avec 4 cadences
(sans 30 Hz) : 10 525 s (175 min), dont la partie A pour l'essentiel.
Avec deux classes, la partie A double : environ 5 h 20 à
grille entière ; la remesure en grille réduite, environ 3 h 40 (« Remesures »). Pour une mesure plus courte, réduire
`T3DD_PREP_FRAME_A_GRID_SECONDS` ou les formes ; le résultat écrit ce qui a été réglé, et la
fiche de la demande fixe 60 s.

**Mesure du retard du réveil (spec 380)**, estimée, pas mesurée (section du même nom) :

| Poste | Durée |
|-------|-------|
| une charge, par commande : 24 séries aux échéances relatives (32 min), 24 séries × 5 cadences × 34 s sur les grilles (68 min) | environ 1 h 40 |
| A-repos, refait par chaque commande : la règle de Q-W1 le lit dans chaque résultat | environ 1 h 40 par commande, soit environ 3 h 20 pour les reprises des commandes 2 et 3 |
| une commande, première passe : trois charges, plus le build, la pause de 60 s et l'attente du calme | environ 5 h |
| les trois commandes, première passe | **environ 15 h**  |
| deuxième passe, pour la seule voie choisie, par charge : 10⁵ attentes aux cinq échéances relatives (2 h 13), 10⁵ pas à chacune des cinq cadences (1 h 56) | environ 4 h 10 |
| deuxième passe, dans la commande 2 seulement (trois charges) | **environ 12 h 30** |
| les trois commandes, les deux passes | **environ 27 h 30** |

## Pièges connus

- **La latitude des minuteries.** Ces observations viennent d'essais à blanc sur un code
  antérieur à celui-ci ; elles semblent tenir au système (les minuteries de macOS) plutôt
  qu'au code du banc (hypothèse non vérifiée, plus bas). L'essai à blanc de `4223a60`, à 20
  attentes par série, ne permet pas de les revoir. À chaque essai à blanc, lancé depuis la
  session d'un agent sur une machine occupée (pas des mesures, aucun chiffre publié), le
  retard au réveil de W1 et celui de W2 a semblé, au repos, suivre l'échéance en médiane,
  comme une part à peu près fixe de celle-ci. Un plafond aussi régulier, le même pour
  `park_timeout` (W1) et `nanosleep` (W2), ressemblerait à une latitude que le système
  laisse aux minuteries d'un processus selon sa classe (regroupement des réveils) : c'est
  **une hypothèse**, non vérifiée, et non un défaut de `park_timeout`. W3 n'y changerait
  rien tant que sa marge est plus petite que cette latitude. Cela dirait que **la façon de
  lancer le banc compte** : depuis le Terminal, au premier plan. Par défaut, le banc ne pose
  aucune classe (voir « Protocole ») ; la remesure de Q-W2 la pose (« Remesures »).
  `taskpolicy -l 0 -t 0` (niveaux de latence et de débit) n'a rien changé
  à un premier essai (commit non relevé ; aucun de ses chiffres n'est gardé).
- **Ce que la mesure publiée mesurait : le fil principal, déjà « interactif ».** La mesure
  publiée (commit `51bdf39`) attendait sur le fil principal du programme mesuré, sans relire sa
  classe. Le fil principal d'un programme lancé relit la classe « interactive » avant toute
  pose : ainsi l'essai à
  blanc du commit `558f283` de ce banc, où le fil principal relisait « interactive » avant que
  la classe `critical` ne soit posée. La mesure publiée a donc vraisemblablement mesuré
  l'attente d'un thread de la classe la plus haute, et une remesure `critical` sur le fil
  principal aurait mesuré la même chose. Le conducteur du moteur, lui, est un thread que le
  moteur fait, qui naît dans la classe d'un thread neuf (« default » à l'essai à blanc du
  commit `a934f39`). D'où les threads faits pour la partie A, chacun dans sa classe, et les
  deux classes mesurées ensemble (« Qualité de service », « Lecture des classes »). Le retard
  d'un quart de l'attente, publié, n'est donc pas celui d'un thread sans classe.
- La machine qui travaille à côté (DEC-103), plus sensible ici qu'ailleurs (voir plus haut).
- La limitation thermique : trois heures, dont plus d'une heure sous 8 à 12 threads de calcul
  (le double pour la partie A dans ses deux classes, à grille entière) ;
  la pression thermique est relevée avant, après chaque lancement et après.
- Partie D à autant de threads que de cœurs : les threads d'un tour tournent en attendant la
  passe suivante ; si le système en endort un, les autres l'attendent. Le chiffre est alors
  mauvais, et c'est le vrai coût d'un tel partage sur une machine qui a autre chose à faire.
- Partie D aux petites tailles : la passe tient dans les caches, et l'aller-retour entre threads
  (quelques centaines de nanosecondes) pèse autant qu'elle : c'est ce que coûte de partager si
  peu de travail.
- `IDLEW` de `top` peut rester à 0 sur une machine occupée (voir « Partie C »).

## Ce que le banc ne couvre pas de la demande

Rien de la liste de la demande ne manque. Ce que la mesure du retard du réveil ne couvre pas de
`002-boucle-d-image` A22.7 : « Mesure du retard du réveil ». Écarts de lecture, dits plus haut :

- **D1 à 144 octets** par entité, comme la demande, et non 152 comme le §3.9 du design.
- **« Réveilleur chargé »** lu comme « le thread qui réveille calcule entre deux réveils », et
  « non chargé » comme « il dort entre deux réveils » ; la machine reste au repos dans B.
- **Réveils du processus vus du système** : `CSW` de `top`, et non `IDLEW` (voir « Partie C ») ;
  les deux sont publiés.
- **La grille de A** : les formes s'y suivent au lieu de s'entrelacer.
- **La latence du réveil (B)** est mesurée conducteur endormi seulement : éveillé, le
  conducteur tourne sur le numéro du réveil et prend ce que l'appel a laissé sans attendre, il
  n'a pas de reprise à chronométrer. Le coût côté réveilleur est mesuré dans les deux états,
  comme la demande le dit.
- **Le niveau de CPU** : la mesure versée a tourné en `apple-m1`, comme la demande l'écrivait
  alors ; corrigée, la demande veut le niveau de la machine de mesure, lu sur elle, et le banc
  le lit désormais (« Protocole », Build).
- **La toolchain** : Rust 1.100.0 (DEC-118), et non 1.99.1 comme la demande, écrite avant.

## Contrôle de conformité

Le contrôle refuse le suffixe `_unchecked` et prend `&'static mut` pour un `static mut`. Aucune
forme n'en a eu besoin : le seul `static` du banc (les compteurs du processus qui dort, partie
C) est un `static` d'atomiques, sans `mut`. Aucun `unsafe` chez nous, aucune forme n'en
demandait : celles qui en demanderaient (attente absolue du noyau, politique « à contrainte de
temps ») sont hors du banc, comme la demande le dit (DEC-083). Depuis le lot
`frame-attente-mesure`, les politiques `fifo` et `round-robin` sont posées et relues par
`thread-priority`, et W5 attend par `dispatch2` : deux interfaces sûres, aucun `unsafe` chez nous
(l'`unsafe` est dans ces deux bibliothèques). Le sémaphore de W5 vit dans une variable propre au
thread qui attend (`thread_local!`), faite à la naissance de ce thread, hors des attentes chronométrées.
La classe de qualité de service
de la remesure est posée par `gdt-cpus` et relue par `objc2-foundation`, deux interfaces sûres :
aucun `unsafe` chez nous. Les threads qui
attendent reçoivent leur travail par des canaux de la bibliothèque standard, hors des attentes
chronométrées. Le nom du résultat d'une variante est celui de `VariantOutput` de
`bench/shared/`, posé une fois après la lecture des réglages, sans fuite de mémoire.

## Essai à blanc

Un premier essai à blanc, le 2026-11-17 sur le commit `880f6f5`, et ceux faits pendant les
corrections de l'audit portaient sur un code remplacé depuis ; leurs observations ne valent
plus.

Le 2026-11-18 à 12 h 44 (UTC), sur le commit `4223a60` : l'essai porte sur ce commit ; les
commits suivants ne changent que cette fiche et des commentaires, sans effet sur ce qui
tourne. En Rust 1.100.0, depuis la racine, avec une sortie hors de l'arbre :

```text
T3DD_PREP_FRAME_A_DEADLINES_NS=1000000,8333333 T3DD_PREP_FRAME_A_WAITS=20 \
T3DD_PREP_FRAME_A_GRID_HZ=120 T3DD_PREP_FRAME_A_GRID_SECONDS=1 \
T3DD_PREP_FRAME_A_SETTLE_MS=200 \
T3DD_PREP_FRAME_B_WAKES=200 T3DD_PREP_FRAME_B_ROUND_WAKES=100 \
T3DD_PREP_FRAME_C_PERIODS_NS=none,16666667 T3DD_PREP_FRAME_C_SECONDS=2 \
T3DD_PREP_FRAME_C_SETTLE_S=0 \
T3DD_PREP_FRAME_D_SIZES=1,1000,1000000 T3DD_PREP_FRAME_D_THREADS=1,4 \
T3DD_PREP_FRAME_D_SAMPLES=3 T3DD_PREP_FRAME_D_RUNS=1 \
cargo run --release --manifest-path bench/prep-frame-attente/Cargo.toml \
  --target-dir target/bench/prep-frame-attente -- --trial --output <fichier hors de l'arbre>
```

`--release` n'y vaut que pour le lanceur : le programme mesuré, lui, est toujours compilé en
release par le lanceur. Les prochains essais prendront la commande du banc, sans
`--release`.

Les quatre parties, environ 51 s de lancement. La machine n'était pas au repos : charge de
123 % avant le lancement, de 402 % après ; pression thermique nominale avant et après ; aucun
compilateur ni Cargo ne tournait, ni avant ni après. Il a montré que le programme se
construit au niveau `apple-m1` (`result.compiled` : `neon`, ni `bf16` ni `i8mm`) sans
assertion de débogage ; que les trois charges de A tournent jusqu'au bout avec leurs neuf
formes, chaque série de 20 attentes se disant sous-échantillonnée (p99,9 à `null`) ; que les
douze séries de B tournent jusqu'au bout, sans réveil refusé, sans retour sans réveil, sans
réveil trouvé émis avant l'attente, et relèvent `clock_tick_ns` à 41 ns ; que les deux
périodes de C tournent sous `top` jusqu'au bout ; que les dix-huit séries de D (et leurs six
entrées de synthèse) tournent jusqu'au bout, y compris la taille 1 ; que les réglages
arrivent au programme (`bench_settings.b.kept_percent` : 99,
`bench_settings.d.least_batch_us` : 10) ; que `result.questions` sort pour Q-W1 à Q-W7, Q-W3
sans état manquant, les huit comparaisons de Q-W4 sur `verdict_on_the_lowest_means` ; que
`result.noise_rule` dit ce que lit Q-W4 ; et que chaque champ de la table « Métriques » est
dans le JSON. En D, `pace_batch_ns` va de 9,7 à 81 ms, `pace_under_least_batch` ne marque
jamais le repli, et les échantillons ont duré, à la médiane, de 18,8 à 23,3 ms selon la
série. Aucun chiffre de cet essai n'est une mesure.

Le 2026-11-19, sur le commit `43a6a7f` (le niveau de CPU lu sur la machine), un essai court de la
partie D seule (`T3DD_PREP_FRAME_PARTS=D`, tailles 1 et 1 000, 1 et 2 threads, 3 échantillons,
un tour), par la commande du banc avec `--trial` et une sortie hors de l'arbre : le niveau lu
est `apple-m2` (`result.cpu_level`, ses 31 extensions dont `bf16`, `i8mm` et NEON), le build
rejouable le porte (`target-cpu=apple-m2`), et le programme mesuré dit avoir reçu `bf16`,
`i8mm` et NEON, ce que le contrôle du build a accepté. Aucun chiffre de cet essai n'est une
mesure.

Le même essai, le 2026-11-19 sur le commit `d3fcb89` (le niveau posé pour l'hôte lu) : l'hôte lu
est `aarch64-apple-darwin`, le niveau `apple-m2`, l'architecture `aarch64` ; `result.cpu_level`
nomme la commande qui a lu chacun ; la ligne de rejeu porte
`target.aarch64-apple-darwin.rustflags=["-C","target-cpu=apple-m2"]`, bâtie sur l'hôte lu ; le
programme mesuré dit `aarch64`, NEON, `bf16` et `i8mm` présents, les cinq extensions de x86-64
absentes, ce que le contrôle a accepté. Aucun chiffre de cet essai n'est une mesure.

Le même essai, le 2026-11-19 sur le commit `d79eef5` (l'hôte entre guillemets dans la clé, le
niveau comparé au défaut) : la ligne de rejeu porte
`target."aarch64-apple-darwin".rustflags=["-C","target-cpu=apple-m2"]`, que Cargo a prise ; le
programme mesuré a reçu `bf16` et `i8mm`, absents du niveau par défaut du compilateur, donc le
niveau a agi : `level_checked_against_default` vrai, `features_differing_from_default`
`["bf16", "i8mm"]` ; `result.toolchain.rustc` est le texte de `rustc -vV` lu avec le niveau.
Aucun chiffre de cet essai n'est une mesure.

Le même essai, le 2026-11-19 sur le commit `e8d6854` (les extensions de `native` font foi) :
`native` a ici les 31 extensions de son nom `apple-m2`, l'écart publié
(`result.cpu_level.feature_gap`) est vide, et la clé ne porte donc pas de `target-feature` ; le
contrôle du build, fait sur les extensions de `native`, a accepté le programme. Aucun chiffre
de cet essai n'est une mesure.

Le 2026-11-18 à 22 h 12 (UTC), un essai à blanc du commit `558f283` (une classe posée sur le fil
principal) a montré que ce fil relisait déjà « interactive » avant la pose (« Pièges connus ») :
ce code est remplacé depuis, ses observations ne valent plus que pour cette lecture.

Le 2026-11-18 vers 22 h 45 (UTC), sur le commit `a934f39` (les threads qui attendent, un par
classe, les deux classes en alternance, la règle du bruit commune), en Rust 1.100.0, depuis la
session d'un agent, sur une machine occupée, arbre propre hors de cette fiche, sorties hors de l'arbre,
sorties brutes effacées ensuite (DEC-131), trois essais l'un après l'autre :

```text
T3DD_BENCH_COOLDOWN_SECONDS=0 T3DD_BENCH_WAIT_LIMIT_SECONDS=0 \
T3DD_PREP_FRAME_PARTS=A T3DD_PREP_FRAME_A_CONDUCTOR_CLASSES=unset,critical \
T3DD_PREP_FRAME_A_FORMS=W1,W3 T3DD_PREP_FRAME_A_MARGINS_US=50 \
T3DD_PREP_FRAME_A_DEADLINES_NS=1000000,8333333 T3DD_PREP_FRAME_A_WAITS=40 \
T3DD_PREP_FRAME_A_GRID_HZ=120 T3DD_PREP_FRAME_A_GRID_SECONDS=1 T3DD_PREP_FRAME_A_SETTLE_MS=200 \
cargo run --locked --manifest-path bench/prep-frame-attente/Cargo.toml \
  --target-dir target/bench/prep-frame-attente -- --trial --output <fichier hors de l'arbre>

T3DD_PREP_FRAME_PARTS=D T3DD_PREP_FRAME_A_CONDUCTOR_CLASSES=unset,critical \
cargo run --locked --manifest-path bench/prep-frame-attente/Cargo.toml \
  --target-dir target/bench/prep-frame-attente -- --trial --output <fichier hors de l'arbre>

T3DD_BENCH_COOLDOWN_SECONDS=0 T3DD_BENCH_WAIT_LIMIT_SECONDS=0 \
T3DD_PREP_FRAME_PARTS=D T3DD_PREP_FRAME_D_SIZES=1000,1000000 T3DD_PREP_FRAME_D_THREADS=1,4 \
T3DD_PREP_FRAME_D_SAMPLES=3 T3DD_PREP_FRAME_D_RUNS=1 \
cargo run --locked --manifest-path bench/prep-frame-attente/Cargo.toml \
  --target-dir target/bench/prep-frame-attente -- --trial --output <fichier hors de l'arbre>
```

La partie A seule a tourné 34 s (dont 21 s de lancement) ; la partie D seule, 4 s (dont 3 s).
Ils ont montré que la partie A se lance seule, ses trois charges jusqu'au bout, sur deux
threads faits pour elle : le thread `unset` relit « default » à sa naissance, le thread
`critical` relit « default » puis « interactive » après la pose (`gdt-cpus` : appliquée sans
dégradation) ; que chaque forme joue ses séries dans les deux classes, la première tirée de la
graine (`first_class`) ; que chaque paire reçoit son verdict, le pas de l'horloge lu dans le
lancement (`clock_tick_ns` : 41 ns) ; que Q-W1, Q-W2 et Q-W6 sortent pour chaque classe ; que
deux classes demandées sans la partie A arrêtent la commande avant tout build (sortie 2, le
message nommant les deux réglages) ; que la partie D se lance seule, lit son pas d'horloge
(41 ns) et le nombre de threads dans le bruit du plus rapide. Le nom du résultat d'une variante
est vérifié par un test (`a_variant_never_takes_the_published_name`) : un essai écrit là où
`--output` le dit. Aucun chiffre de ces essais n'est une mesure.

Le 2026-11-19, sur le commit `9f92e48` (l'ordre des classes qui tourne, les paires de grilles sous
une autre pression, la mesure commune du pas de l'horloge), même façon de lancer, sorties
effacées ensuite :
`T3DD_BENCH_COOLDOWN_SECONDS=0 T3DD_BENCH_WAIT_LIMIT_SECONDS=0 T3DD_PREP_FRAME_PARTS=A,B
T3DD_PREP_FRAME_A_CONDUCTOR_CLASSES=unset,critical T3DD_PREP_FRAME_A_FORMS=W1,W3
T3DD_PREP_FRAME_A_MARGINS_US=50 T3DD_PREP_FRAME_A_DEADLINES_NS=1000000,8333333
T3DD_PREP_FRAME_A_WAITS=60 T3DD_PREP_FRAME_A_GRID_HZ=120,240 T3DD_PREP_FRAME_A_GRID_SECONDS=1
T3DD_PREP_FRAME_A_SETTLE_MS=200 T3DD_PREP_FRAME_A_LOADS=A-repos T3DD_PREP_FRAME_B_WAKES=200
T3DD_PREP_FRAME_B_ROUND_WAKES=100 cargo run --locked --manifest-path bench/prep-frame-attente/Cargo.toml
--target-dir target/bench/prep-frame-attente -- --trial --output <fichier hors de l'arbre>`.
26 s en tout, dont 13 s de lancement. Il a montré que, sur les grilles, la classe qui passe la
première change d'une forme à la suivante à une cadence ; que chaque paire de grilles publie la
pression thermique de ses deux grilles ; que les parties A et B relèvent le même pas d'horloge
(41 ns) par la fonction commune ; et que Q-W2 sort pour chaque classe. Le changement de la
première classe à chaque tour, aux échéances relatives, est vérifié par un test
(`the_order_of_the_classes_turns`), comme le refus des questions d'une classe dégradée et d'une
paire de grilles sous une autre pression (`critical_is_read_against_unset_in_the_same_launch`).
Aucun chiffre de cet essai n'est une mesure.

Le 2026-11-19, sur le commit `4fc584b` (le pas de l'horloge en moyenne, l'ordre des grilles par
forme et par cadence), même façon de lancer, sorties effacées ensuite :
`T3DD_BENCH_COOLDOWN_SECONDS=0 T3DD_BENCH_WAIT_LIMIT_SECONDS=0 T3DD_PREP_FRAME_PARTS=A,B,D
T3DD_PREP_FRAME_A_CONDUCTOR_CLASSES=unset,critical T3DD_PREP_FRAME_A_FORMS=W1,W2
T3DD_PREP_FRAME_A_DEADLINES_NS=1000000 T3DD_PREP_FRAME_A_WAITS=40
T3DD_PREP_FRAME_A_GRID_HZ=60,120,144,240 T3DD_PREP_FRAME_A_GRID_SECONDS=1
T3DD_PREP_FRAME_A_SETTLE_MS=200 T3DD_PREP_FRAME_A_LOADS=A-repos T3DD_PREP_FRAME_B_WAKES=200
T3DD_PREP_FRAME_B_ROUND_WAKES=100 T3DD_PREP_FRAME_D_SIZES=1000 T3DD_PREP_FRAME_D_THREADS=1,2
T3DD_PREP_FRAME_D_SAMPLES=3 T3DD_PREP_FRAME_D_RUNS=1 cargo run --manifest-path
bench/prep-frame-attente/Cargo.toml --target-dir target/bench/prep-frame-attente -- --trial
--output <fichier hors de l'arbre>`. 33 s en tout, dont 21 s de lancement. Il a montré que les
parties A, B et D relèvent le pas de l'horloge en réel (41,67 ns, la moyenne des changements de
41 et 42 ns) ; et que, sur les quatre cadences, W1 a commencé ses grilles deux fois par chaque
classe, en alternance d'une cadence à l'autre, W2 de même, les deux formes d'une cadence
commençant par des classes différentes. Aucun chiffre de cet essai n'est une mesure.

Le 2026-11-19, sur le commit `ec1e629` (les marges de la demande non lancées, Q-W6 sans W4, le
bruit à moins de 1,5 pas), même façon de lancer, sorties effacées ensuite :
`T3DD_BENCH_COOLDOWN_SECONDS=0 T3DD_BENCH_WAIT_LIMIT_SECONDS=0 T3DD_PREP_FRAME_PARTS=A
T3DD_PREP_FRAME_A_CONDUCTOR_CLASSES=unset,critical T3DD_PREP_FRAME_A_FORMS=W1,W3
T3DD_PREP_FRAME_A_MARGINS_US=50,200 T3DD_PREP_FRAME_A_DEADLINES_NS=1000000,8333333
T3DD_PREP_FRAME_A_WAITS=60 T3DD_PREP_FRAME_A_GRID_HZ=120,240 T3DD_PREP_FRAME_A_GRID_SECONDS=1
T3DD_PREP_FRAME_A_SETTLE_MS=200 T3DD_PREP_FRAME_A_LOADS=A-repos cargo run --manifest-path
bench/prep-frame-attente/Cargo.toml --target-dir target/bench/prep-frame-attente -- --trial
--output <fichier hors de l'arbre>`. 19 s de lancement. Il a montré que Q-W1, pour chaque
classe, nomme les marges de la demande qui n'ont pas tourné (« W3-25, W3-100, W3-500 not run,
and every margin run misses it ») et ne nomme aucune marge ; que Q-W6 dit « not measured:
W4-default and W4-spin-hint not run » ; et que le pas de l'horloge reste lu en réel
(41,66 ns). Aucun chiffre de cet essai n'est une mesure.
