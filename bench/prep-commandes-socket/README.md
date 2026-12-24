# Banc — prep-commandes-socket

Banc préparatoire de P1 (`docs/regles/03-techniques-de-pointe/00-sommaire.md`, « Mesurer avant la
porte »), banc 2 de la demande de l'architecte de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`
(`docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md`, qui fait foi). Il ne mesure que des
bibliothèques tierces et des appels de la plateforme ; aucune logique du moteur, aucune
crate.

| | |
|---|---|
| **Critères couverts** | aucun critère chiffré ; choix de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/003-commandes-architecture.md` §3.1.1, `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §12 : forme du point d'entrée (avec `prep-commandes-reveil` et `prep-commandes-compilation`), socket de domaine Unix ou TCP, relais dans un processus à part |
| **Chantier d'introduction** | P1 |
| **Commande** | depuis la racine du dépôt : `cargo run --locked --manifest-path bench/prep-commandes-socket/Cargo.toml --target-dir target/bench/prep-commandes-socket --` ; sur une machine qui travaille à côté (DEC-103) : `T3DD_BENCH_ALLOW_COMPILERS=1 T3DD_BENCH_WAIT_LIMIT_SECONDS=0` devant ; la remesure de la troisième passe : « Remesure » |
| **Sortie** | `bench/resultats/P1/prep-commandes-socket.json` quand les trois formes sont mesurées ; une partie des formes prend un autre nom (« Format du résultat ») ; sorties brutes (log du build, un JSON et un log par lancement, toutes les séries fusionnées avec leurs échantillons, `timed-merged.json`) dans `bench/resultats/brut/prep-commandes-socket/<date>/`, ignoré par git |
| **Durée** | mesurée : 4 183 s (70 min) de mesure pour les trois formes, plus le build, la pause et l'attente (voir « Durée ») |

**Résultats publiés** : `bench/resultats/P1/prep-commandes-socket.json`, versé par le commit
`838186d` (mesure du commit `51bdf39`), dépouillé dans
`docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md`, « Dépouillement des bancs 1 et 2 ». Ses
chiffres valent pour la machine de mesure de ce jour-là seulement : elle n'est pas une machine
de référence (DEC-148), et aucun chiffre d'une plateforme ne vaut pour une autre. Il a été écrit
quand la règle (b) avait encore son seuil de 20 % au p99 : son `rules.b_unix_or_tcp.forms[].choice`
est celui de cette règle retirée (`unix` pour les trois formes) et ne se lit plus ; le verdict de
(b) y est `forms[].dec_130.choice`, ce que le banc écrit maintenant sous `choice` : `unix` pour A
et C (dans le bruit aux deux tailles), **`tcp` pour B** (au-delà du bruit à 64 Kio, médianes de
32,0 µs en TCP contre 105,6 µs en Unix ; dans le bruit à 256 octets).

## Question tranchée (de la demande)

(a) Le point d'entrée local de l'hôte est-il une socket de domaine Unix ou une socket TCP sur
la boucle locale ? (b) Placer MCP, HTTP et UTCP dans un processus relais séparé, qui parle à
l'hôte par cette socket, coûte un saut de plus : ce saut est-il négligeable ? Et, pour la
règle commune, chaque forme A, B, C tient-elle le budget d'aller-retour du design ?

## Ce que le banc mesure, face à la demande

| La demande | Ce que fait le banc |
|------------|---------------------|
| côté hôte, les trois formes A, B, C | le serveur d'écho de `bench/prep-commandes-common/echo/` (README de la partie commune) : A bibliothèque standard, un lecteur par connexion, un écrivain réveillé par `Thread::unpark`, l'écho passant par une file ; B `mio` 1.2.5, un thread, `Poll` ; C `tokio` 1.54.1 `current_thread` ; chaque forme dans **son propre processus**, ses threads dans la classe `economy` d'`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` (`link.thread_class`), posée par `gdt-cpus` avant tout autre code |
| côté client, bibliothèque standard, sockets bloquantes | `Client` de la partie commune, dans le processus du programme mesuré, threads de classe par défaut |
| socket de domaine Unix, puis TCP `127.0.0.1`, pour chaque forme | les deux, chaque forme ; TCP avec `TCP_NODELAY` des deux côtés ; les sockets de domaine Unix dans le dossier temporaire du lancement (`T3DD_PREP_COMMANDES_TMPDIR`, `$TMPDIR` par défaut, jamais dans le dépôt), retiré à la fin |
| messages préfixés par leur longueur (4 octets) | oui, petit-boutiste |
| un processus intermédiaire qui relaie, sous `tokio`, comme l'outil `t3dd` | un relais `tokio` `current_thread` dans un troisième processus, qui écoute sur le même transport et ouvre une connexion vers l'hôte par client ; il lit un message entier, l'écrit à l'hôte, lit la réponse entière, la renvoie |
| aller-retour p50, p99, max ; 256 o, 4 Kio, 64 Kio, 4 Mio ; 10 000 allers-retours par taille | oui, et aussi q1, q3, écart interquartile, 99,9e centile, moyenne ; 10 000 allers-retours **par client** et par série, répartis sur les lancements |
| un client, puis 4 clients simultanés | oui ; à 4 clients, les échantillons des 4 sont réunis (40 000 par série) |
| écart « deux sauts » moins « un saut » | oui, au 50e et au 99e centile, pour chaque forme, transport et taille, un client (`rules.c_relay` : le verdict sur le domaine Unix, le reste publié) ; les séries à 4 clients à deux sauts sont publiées aussi |
| variante « cœurs saturés », 256 o et 4 Kio, un client, chaque forme : p50, p99, max | oui, sur les deux transports ; les threads de charge (autant que de cœurs logiques lus sur la machine, classe par défaut, boucle de calcul sans mémoire partagée) tournent dans le processus du client, démarrés avant la série et arrêtés après |
| changements de contexte du processus serveur par aller-retour | oui, pour **toutes** les séries : le premier client demande au serveur ses ressources (`getrusage` : temps CPU, changements de contexte volontaires et forcés) juste avant et juste après les allers-retours chronométrés (`host_per_round_trip`, compteurs `host_*`). **Ce sont toujours celles de l'hôte seul** : à deux sauts, la demande traverse le relais et l'hôte y répond, le processus du relais n'est pas compté ; les compteurs portent donc le nom de l'hôte, et `host_per_round_trip.covers` le redit dans chaque série. Comparer leurs valeurs à un et à deux sauts compare l'hôte à l'hôte, pas le coût du relais, qui se lit dans la latence que le saut ajoute (règle c). En forme B, s'y ajoutent les réveils de son attente (`poll_wakes` : retours de `Poll::poll` entre les deux relevés, moins celui qui lit le second relevé ; à un près, quand ce réveil a aussi servi le dernier aller-retour : la forme B lit tout ce que sa socket tient avant d'attendre, et un réveil peut servir plusieurs allers-retours, voire tous sous cœurs saturés), qui montrent qu'elle ne se réveille pas pour rien ; `null` en A et C, qui ne les comptent pas |

**Ce qui n'est pas mesuré** : Windows (la demande l'écarte), le jeton de session et le
fichier d'annonce (aucune logique du moteur), le chiffrement. Le relais n'est mesuré qu'avec
le même transport des deux côtés : dans le design, un agent parle à l'outil `t3dd` par
entrée-sortie standard ou HTTP, ce que mesure `prep-commandes-mcp-liste`.

## Protocole

- **Build** : profil `release` du moteur (`opt-level = 3`, LTO complète, une unité de
  code, `panic = "abort"`, symboles retirés), redit par `--config` ; niveau de CPU de la
  machine, lu par `rustc` au départ : `native`, son nom et, s'il en diffère, l'écart
  d'extensions (`T3DD_PREP_COMMANDES_CPU` le change ; `apple-m2` sans écart sur la machine de
  mesure) ; refus de `RUSTFLAGS` et des variables qui changeraient le build ; le
  programme dit ce pour quoi il a été compilé (`describe`), et la commande refuse un build
  qui n'est pas de l'architecture du niveau, dont une extension décrite (`neon`, `bf16`,
  `i8mm`, `sse2`, `sse4.2`, `avx2`, `fma`, `avx512f`) n'est pas active exactement quand elle
  est parmi les extensions de `native` (ou du niveau donné par le réglage), dont aucune n'est active, ou qui a des assertions de débogage. Toolchain : Rust 1.100.0
  (DEC-118), `rust-version = "1.100"` dans les manifestes ; écart à la demande, qui dit
  1.99.1 (écrite avant DEC-118).
- **Un aller-retour** est chronométré de juste avant l'écriture du message à juste après la
  lecture de la réponse entière (`Instant`, résolution relevée : `describe.clock_resolution_ns` ;
  sur la machine de mesure, le compteur de temps avance à 24 MHz, `sysctl hw.tbfrequency`
  = 24 000 000, soit un pas de 41,67 ns). La longueur de chaque réponse chronométrée est
  vérifiée par l'aller-retour lui-même (une longueur fausse fait échouer le banc) ; **entre deux
  allers-retours chronométrés, rien d'autre ne tourne** que la lecture de l'horloge.
- **Contrôle des réponses, hors du temps mesuré** : chaque réponse est comparée octet par
  octet à son message pendant l'échauffement, et pendant `T3DD_PREP_SOCKET_CHECKED_ROUND_TRIPS`
  allers-retours (200) que chaque client fait après les allers-retours chronométrés et la
  seconde lecture des ressources, sur la même connexion, tous les clients ensemble, sous la
  même charge ; jamais pendant les allers-retours chronométrés. Une seule réponse différente,
  ou une série sans réponse comparée, fait échouer le banc (`answers_compared`,
  `answers_differing`). **Pourquoi hors du temps plutôt qu'un contrôle plus rare** : comparer
  une réponse entre deux allers-retours chronométrés relit les tampons (le cache en sort
  réchauffé) et retarde la requête suivante (le serveur dort plus longtemps, et se réveille
  d'un sommeil plus profond) ; un contrôle une fois sur N toucherait encore une réponse sur N,
  soit, à une sur cent, le 1 % le plus lent que lit justement le p99. Hors du temps, ce qui est
  mesuré est le chemin réel de l'outil `t3dd` vers l'hôte, sans rien d'ajouté ; et le contrôle
  reste sûr : chaque taille, chaque forme, chaque transport, chaque nombre de clients et chaque
  charge sont contrôlés sur la même connexion, juste avant et juste après les allers-retours
  chronométrés, par le même code d'aller-retour.
- **Ordre** : un groupe = une forme sur un transport (son serveur, son relais) ; dans un
  groupe, les séries (taille, clients, sauts, puis la variante saturée). D'un lancement à
  l'autre, les formes tournent (A B C, puis B C A, puis C A B pour trois lancements : chaque
  forme ouvre un lancement), et les transports tournent aussi dans chaque forme, de la même
façon (à deux transports et trois lancements, Unix ouvre les deux premiers, TCP le
troisième) ; dans un
  groupe, la liste des séries commence à une place répartie sur la liste (pour 18 séries et
  trois lancements : à la 1re, à la 7e, à la 13e). Une dérive de la machine se répartit ainsi
  sur toutes les formes et sur toutes les tailles. L'ordre suivi est écrit dans la sortie de
  chaque lancement (`groups`, dans le dossier brut).
- **Échauffement** : `T3DD_PREP_SOCKET_WARMUP` allers-retours par client avant chaque série
  de chaque lancement (200 par défaut), non chronométrés, leurs réponses comparées ; plus un
  aller-retour d'un octet à la connexion.
- **Répétitions** : `T3DD_PREP_SOCKET_RUNS` lancements (3), chacun un processus ; les
  échantillons d'une série sont réunis sur les lancements, puis résumés.
- **Machine** : `bench/shared/` relève les conditions avant, après chaque lancement et
  après ; la fiche dit si la machine était au repos.

## Règles de décision (recopiées de la demande)

(a) Pour chaque forme : tient-elle **≤ 100 µs au p50 et ≤ 500 µs au p99 pour 256 octets, un
client puis 4** ? La forme se choisit ensuite par la règle commune. Variante « cœurs
saturés » : chaque forme doit garder un **p99 inférieur à la durée d'un pas à la cadence par
défaut** (`1 / frame.sim.rate_hz`, **8,3 ms à 120 pas par seconde**, DEC-116) pour 256 octets ;
une forme qui ne le tient pas est écartée.
(b) **Socket de domaine Unix, sauf si TCP est plus rapide au-delà du bruit, lu sur les médianes
(« Conditions », point 3), sur 256 octets et 64 Kio ; plus rapide à une taille et plus lent à
l'autre : on cherche à combiner avant de choisir ; les p99 se publient à côté, sans verdict.**
La règle d'origine (TCP s'il est plus rapide d'au moins 20 % au p99) est retirée par DEC-130.
(c) **Le relais est gardé si le saut ajouté coûte ≤ 200 µs au p99 pour 256 octets et ≤ 2 ms
pour 64 Kio** ; au-delà, le design est amendé : MCP et HTTP tournent dans l'hôte.

« Conditions », point 3, de la demande : « **DEC-130 se lit sur les médianes** : la règle du
bruit compare deux médianes à deux fois le plus grand de leurs écarts interquartiles, et un 99e
centile n'a pas d'écart interquartile : un écart entre deux p99 ne se juge donc pas « au-delà
du bruit ». Un p99 ne se lit que contre un **budget absolu** (100 µs, 500 µs, 200 µs, 2 ms, un
pas…), qui ne change pas avec DEC-130 ; quand deux options tiennent toutes deux le budget, ce
sont leurs médianes qui les départagent, et leurs p99 se publient à côté. »

**Ce que le banc lit pour (b).** TCP est pris s'il est plus rapide que le domaine Unix
**au-delà du bruit** (DEC-103, la règle de bruit du reste du banc : des médianes écartées de
plus de deux fois le plus grand écart interquartile), sans seuil de part, à 256 octets et à
64 Kio, un client, un saut. Plus rapide à une taille et pas plus lent à l'autre : `tcp` ; plus
rapide à l'une et plus lent à l'autre : `mixed` (chaque option gagne une taille : on cherche à
combiner avant de choisir) ; sinon le domaine Unix reste (un écart dans le bruit le garde, et
se remesure). La demande ne donne à (b) aucun budget absolu : les 99e centiles des deux
transports sont publiés à côté de chaque verdict, **sans verdict**. Le design garde la socket
de domaine Unix pour la seule sécurité, le contrôle du pair (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/006-commandes-securite.md` §3.9.1, un pair
d'un autre utilisateur refusé avant tout échange, ce que TCP ne permet pas), quel que soit ce
verdict ; c'est le choix de l'architecte, pas celui de la règle, et le résultat le rappelle à
côté (`design`).

Transport lu par les verdicts, tel que la demande l'écrit (banc 2, « Transport lu par les
verdicts », et « Réponses à l'auteur des bancs », point 4) : « Les verdicts (a) et (c) lisent
la **socket de domaine Unix**, celle de l'hôte sous macOS et Linux dans le design ; les séries
TCP sont publiées à côté, sans verdict : elles renseignent sur Windows (où l'hôte écoute en
TCP), qui n'est pas mesuré ici. Le verdict (b) compare les deux transports, par
définition. »

Règle commune de la demande : la plus légère — A, puis B, puis C — qui tient les budgets ;
la taille de l'exécutable, puis le build à froid (`prep-commandes-compilation`), départagent
ce qui est dans le bruit (DEC-103 : un écart qui ne dépasse pas deux fois le plus grand écart
interquartile).

Ce que le résultat en écrit (`result.rules`), sans trancher à la place du design. Les règles
(a), (b), (c) lisent toujours les formes A, B et C, quelles que soient celles que
`T3DD_PREP_SOCKET_FORMS` mesure : une forme laissée de côté y figure, `not measured`. Une
série lue par un verdict et qui manque porte `"verdict": "not measured"` ; une série publiée
sans verdict et qui manque porte `"measured": false`.

- `a_forms` : pour chaque forme, les séries que la demande fait lire, quels que soient les
  réglages — domaine Unix, un saut, 256 o, un client puis quatre (`budget_256_bytes_on_unix`,
  p50, p99 et « tient ») —, et le verdict `holds_the_budget_on_unix` ; la variante saturée
  Unix à 256 o (`saturated_256_bytes_on_unix`, p50, p99, max, « sous un pas ») et
  `kept_under_saturated_cores_on_unix`. Un verdict vaut `false` dès qu'une série lue ne tient
  pas, sinon `not measured` dès qu'il en manque une (une liste réglée sans 256, sans 4 clients,
  `TRANSPORTS=tcp`, `HOPS=2`…), sinon `true`. Les autres séries de 256 o à un saut (TCP,
  d'autres nombres de clients) et la variante saturée en TCP sont publiées sans verdict
  (`published_256_bytes`, `saturated_256_bytes_published`) ;
- `b_unix_or_tcp` : la règle (`rule` ; depuis le lot de nettoyage du 2026-11-19, la règle du
  bruit y est le texte commun de `bench/shared`, `noise_rule_text`, celle que lit le verdict par
  `noise_gap_of` : « (DEC-103, the noise rule of bench_runner between two medians (noise_gap), no
  step of the clock given: a gap is read only past 2 times the larger interquartile range of the
  two; otherwise: in the noise) » ; avant : « (DEC-103, the noise rule of this bench: medians apart
  by more than twice the larger interquartile range) », qui la disait à tort propre au banc ; le
  reste du texte et les verdicts ne changent pas), ce qu'en sont les 99e centiles (`p99` : publiés sans
  verdict) et ce qu'en fait le design (`design` : le domaine Unix gardé pour le contrôle du
  pair) ; pour chaque forme (`forms[]`), à 256 o et à 64 Kio (`sizes`), le verdict de bruit
  sur les médianes, `tcp faster`, `unix faster`, `in the noise` ou `not measured`, avec les
  médianes et les écarts interquartiles sur lesquels il est pris, et les 99e centiles des deux
  transports, publiés à côté ; et le choix, **le verdict de (b)** (`choice`) : `tcp`, `unix`,
  `mixed`, ou `not measured` dès qu'une taille manque sur l'un des transports. Les champs
  `dec_130`, `dec_130_rule`, `decided_by` et `tcp_faster_share` des résultats d'avant ne
  sont plus écrits : le verdict de DEC-130 est `choice` ;
- `c_relay` : pour chaque forme, sur le domaine Unix, le saut ajouté au p50 et au p99 à
  256 o et 64 Kio, quels que soient les réglages, avec la limite de la règle
  (`on_unix`), et le verdict `relay_kept_on_unix` (même lecture : une taille non mesurée
  donne `not measured`, jamais « gardé ») ; les autres tailles et TCP sont publiés sans
  verdict (`published`) ;
- `form_comparisons` : les formes deux à deux, série par série, par la règle de bruit, pour
  la règle commune.

## Réglages

Aucun réglage du moteur ne s'applique. Ceux du banc, chacun avec un défaut, lus et vérifiés
avant le verrou et le build, écrits dans le résultat (`bench_settings`, `environment`) :

| Réglage | Défaut | Rôle |
|---------|--------|------|
| `T3DD_PREP_SOCKET_FORMS` | `a,b,c` | formes ; une partie d'entre elles nomme le résultat d'après elles (`a` seule : la remesure, « Remesure ») |
| `T3DD_PREP_SOCKET_TRANSPORTS` | `unix,tcp` | transports ; un seul s'ajoute au nom du résultat |
| `T3DD_PREP_SOCKET_SIZES` | `256,4096,65536,4194304` | tailles des messages, en octets |
| `T3DD_PREP_SOCKET_ROUND_TRIPS` | `10000` | allers-retours chronométrés par client et par série, sur tous les lancements ; au moins 100 hors essai |
| `T3DD_PREP_SOCKET_WARMUP` | `200` | allers-retours non chronométrés par client, avant chaque série de chaque lancement |
| `T3DD_PREP_SOCKET_CLIENTS` | `1,4` | clients simultanés ; au plus `T3DD_PREP_SOCKET_MAX_CONNECTIONS` |
| `T3DD_PREP_SOCKET_HOPS` | `1,2` | un saut, deux sauts (relais) |
| `T3DD_PREP_SOCKET_SATURATED_SIZES` | `256,4096` | tailles de la variante « cœurs saturés » (un client, un saut) ; vide (`""`) : pas de variante saturée (son verdict dit alors `not measured`) ; les autres listes refusent d'être vides |
| `T3DD_PREP_SOCKET_SATURATED_ROUND_TRIPS` | `10000` | ses allers-retours par série |
| `T3DD_PREP_SOCKET_LOAD_THREADS` | `auto` | threads de charge ; `auto` : les cœurs logiques lus sur la machine |
| `T3DD_PREP_SOCKET_SERVER_CLASS` | `economy` | classe des threads du serveur (`link.thread_class` du design) |
| `T3DD_PREP_SOCKET_RELAY_CLASS` | `unset` | classe du thread du relais (aucune n'est posée) |
| `T3DD_PREP_SOCKET_MAX_CONNECTIONS` | `4` | `link.max_connections` du serveur |
| `T3DD_PREP_SOCKET_MAX_FRAME_BYTES` | `67108864` | plus grand message accepté |
| `T3DD_PREP_SOCKET_READ_BUFFER_BYTES` | `65536` | premier tampon d'une connexion de la forme B |
| `T3DD_PREP_SOCKET_CHECKED_ROUND_TRIPS` | `200` | allers-retours non chronométrés par client, après chaque série de chaque lancement, chaque réponse comparée octet par octet (celles de l'échauffement le sont aussi) ; au moins 1 |
| `T3DD_PREP_SOCKET_CHECK_EVERY` | — | **retiré** (une réponse sur N comparée après son horloge) : posé, même vide, il arrête le banc par une erreur d'usage qui renvoie à `T3DD_PREP_SOCKET_CHECKED_ROUND_TRIPS`, plutôt que d'être ignoré sans un mot |
| `T3DD_PREP_SOCKET_CONNECT_TRIES` | `1000` | essais de connexion, tant que le serveur compte encore une connexion fermée |
| `T3DD_PREP_SOCKET_CONNECT_PAUSE_MS` | `2` | pause entre deux essais de connexion, en ms |
| `T3DD_PREP_SOCKET_RUNS` | `3` | lancements du programme mesuré |
| `T3DD_PREP_SOCKET_SEED` | `20261117` | graine des octets des messages |
| `T3DD_PREP_COMMANDES_TMPDIR` | `$TMPDIR`, sinon `/tmp` | dossier des sockets (vide : comme absent) ; refusé dans le dépôt, ou si le chemin d'une socket, dossier du lancement `t3dd-socket-<processus>` compris, dépasse 103 octets |
| `T3DD_PREP_COMMANDES_SIM_RATE_HZ` | `120` | `frame.sim.rate_hz` (DEC-116) : la durée d'un pas est le seuil de la variante saturée |
| `T3DD_PREP_COMMANDES_CPU` | celui de la machine | niveau de CPU du build `release` ; non posé ou vide : celui que `rustc --print target-cpus` nomme pour la machine ; écrit dans `bench_settings.cpu_level` ; un niveau donné est refusé s'il est inconnu de `rustc`, s'il vaut `native`, ou s'il active une extension que la machine n'a pas (`bench/prep-commandes-common/README.md`) |
| `T3DD_BENCH_*` | voir `bench/shared/README.md` | verrou, refus, pause, attente, relevés |

Options de la commande : `--trial` (essai à blanc) et `--output <fichier>`.

## Métriques

| Métrique | Unité | Définition |
|----------|-------|------------|
| `series[].metrics.round_trip_ns` | ns | `count`, `min`, `q1`, `p50`, `q3`, `iqr`, `p99`, `p999`, `max`, `mean` des allers-retours d'une série, tous clients et tous lancements réunis ; centiles interpolés entre les rangs voisins |
| `series[].counters` | nombre, ns | allers-retours chronométrés, réponses comparées hors du temps (`answers_compared` : échauffement et allers-retours de contrôle, jamais nul dans un résultat écrit), réponses différentes (toujours 0 dans un résultat écrit), temps CPU et changements de contexte de l'hôte seul pendant les allers-retours chronométrés (`host_*`, sommés sur les lancements ; à deux sauts, le relais n'y est pas) |
| `series[].host_per_round_trip` | nombre, ns | changements de contexte volontaires et forcés, temps CPU de l'hôte, et en forme B réveils de son attente (`poll_wakes`, `null` en A et C), divisés par les allers-retours ; `covers` dit qu'ils sont de l'hôte seul |
| `rules.*` | — | voir « Règles de décision » |

## Format du résultat

Un seul JSON, `bench/resultats/P1/prep-commandes-socket.json` quand les trois formes sont
mesurées. Une partie des formes prend un autre nom, pour qu'une remesure n'écrase jamais la
mesure publiée (et `bench/shared/` refuse d'écrire sur un résultat qui existe) : au nom publié
s'ajoutent les formes mesurées, dans l'ordre A, B, C ; ainsi
`bench/resultats/P1/prep-commandes-socket-a.json` pour la forme A seule. Le nom ne dit pas les
autres réglages : deux mesures de la forme A à d'autres tailles se distinguent par `--output`.
Ce nom est celui de `VariantOutput` de `bench/shared/`, posé une fois après la lecture des
réglages, sans fuite de mémoire.

L'enveloppe de `bench/shared/` (banc, essai, machine au repos ou non et pourquoi, date,
commit, commande rejouable, réglages, conditions avant et après…), puis `result` :
`toolchain`, `resolved_versions` (`tokio`, `mio`, `nix`, `gdt-cpus`, `serde_json`, avec leur
licence), `build` (commande de build rejouable depuis la racine, ce que le programme dit de
lui), `describe`, `load_threads`, `noise_rule` (le texte de `bench/prep-commandes-common/`, voir sa fiche), `runs` (durée et conditions après chaque
lancement), `rules`, `series`, `raw_samples` (chemin des échantillons, dans le dossier brut).
Les chemins sous le dossier personnel y sont écrits `<home>`.

## Durée

Mesurée le 2026-11-18 : 4 183 s (70 min) de mesure pour les trois formes, plus 363 s de build,
de pause et d'attente ; environ un tiers par forme, soit une vingtaine de minutes pour la
forme A seule.

L'estimation d'avant la mesure, gardée pour sa méthode : estimée sur l'essai à blanc et un essai de mise au point (machine occupée), pas mesurée.
Ce qui domine : les messages de 4 Mio sur la socket de domaine Unix, les plus lents à
l'essai (à un client, à deux sauts, à quatre clients), soit environ 10 min par forme pour
10 000 allers-retours de chaque série de 4 Mio ; TCP, 2 min ; les autres tailles, moins
d'une minute par forme. La variante saturée en TCP est la plus lente des autres (jusqu'à
10 min en tout). Sans les allers-retours de contrôle : 45 à 60 min de mesure,
plus le build (environ 1 min), la pause de 60 s et l'attente réglée. Les allers-retours de
contrôle (200 par client, série et lancement, soit 600 par client et par série contre 10 000
chronométrés) y ajoutent environ 6 % : **total, environ 48 à 64 min**. Le champ `seconds` du
résultat et `result.runs[].seconds` donneront la durée réelle. Pour une mesure plus courte :
`T3DD_PREP_SOCKET_SIZES=256,4096,65536`, et un autre nom donné par `--output` (le résultat dit
alors que 4 Mio n'est pas mesuré).

## Remesure (troisième passe)

Demandée avant la porte de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` (`docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md` §1.8 ; fiche
`docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md`, « Ce qui reste à mesurer » ; question 2 du
§13 du design) : la queue de la forme A au calme (256 octets, un client, et le saut du
relais). Elle se lance seule sur la machine, depuis un terminal au premier plan, à la racine du
dépôt, sur un commit, l'arbre propre, sans aucun commit pendant qu'elle tourne (DEC-124), la
machine au calme : `bench/shared/` attend qu'elle le soit, et le résultat dit si elle l'était.
Aucun réglage du système n'est à changer.

```
T3DD_PREP_SOCKET_FORMS=a \
  cargo run --locked --manifest-path bench/prep-commandes-socket/Cargo.toml --target-dir target/bench/prep-commandes-socket --
```

Résultat : `bench/resultats/P1/prep-commandes-socket-a.json`. Toutes les séries de la forme A,
comme la mesure publiée : règles (a), (b) et (c), (b) lue par DEC-130 sur les médianes ;
les formes B et C y sont dites `not measured`, et `form_comparisons` est vide (une seule
forme). Cette remesure répond aux budgets de la forme A (la queue à 256 octets, le saut du
relais) ; elle ne choisit pas la forme : le choix demande les formes mesurées ensemble
(DEC-130), et d'ici là c'est la comparaison publiée qui vaut. Durée : une vingtaine de minutes de mesure (« Durée »), plus le build, la
pause et l'attente d'une machine calme.

## Limites et choix faits sans la demande

- **La toolchain** : Rust 1.100.0 (DEC-118), et non 1.99.1 comme la demande, écrite avant.
- **Où tourne la charge saturée** : dans le processus du client, pas dans celui du serveur ;
  elle occupe tous les cœurs logiques de la machine, comme le demande la demande, et le
  serveur (classe `economy`) doit trouver sa place parmi eux.
- **Lecture des ressources de l'hôte** : par un message de longueur 0 sur la connexion du
  premier client (à deux sauts, le relais le transmet à l'hôte comme un autre message : ses
  propres ressources ne sont pas lues, ce que les noms `host_*` disent), avant et après les allers-retours chronométrés, chaque fois entre deux
  barrières que tous les clients passent (quatre en tout) ; cette lecture ne tombe dans aucun
  aller-retour chronométré, et aucun client ne ferme sa connexion avant la seconde (une
  fermeture réveille aussi le serveur). Elle ne rétrécit pas le tampon de la connexion.
- **Classe des threads** : `gdt-cpus` rend ce qu'il a appliqué ; la classe n'est pas relue
  par le système (l'ordonnanceur la relit par `objc2-foundation`, que ce banc ne prend pas).
- **Le contrôle de conformité** refuse le suffixe `_unchecked` et prend `&'static mut` pour
  un `static mut` : aucun des deux n'est employé ici ; rien n'a dû être contourné.
- Aucun `unsafe` dans le banc ; `nix`, `mio`, `tokio`, `gdt-cpus` en ont en interne, derrière
  leurs interfaces sûres.

## Licences

Toutes les dépendances passent `cargo deny` avec le `deny.toml` de la racine, sans
exclusion (`tools/check.sh bench`) : `tokio` 1.54.1 (MIT), `mio` 1.2.5 (MIT), `nix` 0.32.0
(MIT), `gdt-cpus` 0.2606.1 (MIT OR Apache-2.0), `serde_json` 1.0.157 (MIT OR Apache-2.0).

## Comparaison avec l'app de référence

Sans objet : un banc préparatoire compare des bibliothèques tierces.

## Pièges connus

- La machine qui travaille à côté (DEC-103) : la dispersion le montre ; un écart dans le
  bruit ne tranche rien.
- Lancé hors du premier plan, un processus de classe par défaut peut voir ses minuteries
  regroupées : ce banc n'attend aucune minuterie dans ses allers-retours, mais la variante
  saturée dépend de l'ordonnanceur ; le lancer depuis un terminal au premier plan, comme
  `prep-commandes-reveil`.
- Un serveur qui compte encore une connexion fermée refuse la suivante : le client réessaie
  (`T3DD_PREP_SOCKET_CONNECT_TRIES`).
- La socket de domaine Unix de macOS a de petits tampons : les gros messages y font
  beaucoup d'appels au système ; c'est ce qu'on mesure.

## Essai à blanc

Le 2026-11-19, sur le commit `165c2c7` de `lot/P1-bancs-commandes-dec130` (le `CpuLevel` final
de `bench/shared/` : extensions de `native` et écart à son nom), même commande courte que
l'essai qui suit, arbre propre, machine occupée, `--trial`, résultat hors du dépôt, effacé
ensuite (DEC-131). Ce n'est pas une mesure. `bench_settings.cpu_level` y écrit l'hôte
`aarch64-apple-darwin`, le nom `apple-m2`, l'architecture `aarch64`, 31 extensions de `native`
et 31 du nom (28 au niveau par défaut), un écart vide (`feature_gap` : `[]`), les commandes qui
les ont lues et le dossier (`read_in` : la racine du dépôt). Le build a reçu
`target."aarch64-apple-darwin".rustflags=["-C","target-cpu=apple-m2"]`, sans `target-feature`
puisque l'écart est vide, et le contrôle l'a accepté contre les extensions de `native` (`neon`,
`bf16`, `i8mm` actives ; les cinq de x86-64 inactives). Depuis, le code du banc a changé par
`e299945` (`noise_verdict` passe par `verdict_words`, mêmes mots), `e24158b` (la règle (b) lit
le verdict typé, un `Gap` de `noise_gap_of`, au lieu de comparer des mots ; un niveau donné qui
active une extension absente de la machine est refusé) et `d7bcef5` (ses mots écrits par
`named_verdict` du module commun) ; les textes publiés et les choix restent les mêmes.

Le 2026-11-19, sur le commit `d0ff6d8` de `lot/P1-bancs-commandes-dec130` (le niveau pris au
`CpuLevel` de `bench/shared/`, l'architecture et les extensions des deux architectures
contrôlées), machine occupée, lancé depuis une session d'agent, arbre propre, essai court :
`T3DD_BENCH_COOLDOWN_SECONDS=0 T3DD_BENCH_ALLOW_COMPILERS=1 T3DD_BENCH_WAIT_LIMIT_SECONDS=0
T3DD_PREP_SOCKET_FORMS=a T3DD_PREP_SOCKET_TRANSPORTS=unix T3DD_PREP_SOCKET_CLIENTS=1
T3DD_PREP_SOCKET_HOPS=1 T3DD_PREP_SOCKET_SATURATED_SIZES= T3DD_PREP_SOCKET_ROUND_TRIPS=30
T3DD_PREP_SOCKET_WARMUP=5 T3DD_PREP_SOCKET_CHECKED_ROUND_TRIPS=5 T3DD_PREP_SOCKET_SIZES=256
T3DD_PREP_SOCKET_RUNS=1`, `--trial`, résultat hors du dépôt, effacé ensuite (DEC-131). Ce n'est
pas une mesure. Il a montré que `bench_settings.cpu_level` écrit l'hôte
(`aarch64-apple-darwin`), le niveau (`apple-m2`), l'architecture (`aarch64`), ses 31 extensions
et la commande qui a lu chacun ; que le build a reçu `--config` sur la clé de l'hôte lu ; et que
le programme décrit `target_arch` et les huit extensions (`neon`, `bf16`, `i8mm` actives ;
`sse2`, `sse4.2`, `avx2`, `fma`, `avx512f` inactives), acceptées par le contrôle.

Le 2026-11-19, sur le commit `05cfd39` de `lot/P1-bancs-commandes-dec130` (la règle (b) lue par
DEC-130, le niveau de CPU lu sur la machine), en Rust 1.100.0, machine occupée par d'autres
travaux, lancé depuis une session d'agent, arbre propre, à la racine du dépôt :
`T3DD_BENCH_COOLDOWN_SECONDS=0 T3DD_BENCH_ALLOW_COMPILERS=1 T3DD_BENCH_WAIT_LIMIT_SECONDS=0
T3DD_PREP_SOCKET_ROUND_TRIPS=60 T3DD_PREP_SOCKET_SATURATED_ROUND_TRIPS=30
T3DD_PREP_SOCKET_WARMUP=5 T3DD_PREP_SOCKET_CHECKED_ROUND_TRIPS=5
T3DD_PREP_SOCKET_SIZES=256,65536 T3DD_PREP_SOCKET_RUNS=3 cargo run --manifest-path
bench/prep-commandes-socket/Cargo.toml --target-dir target/bench/prep-commandes-socket --
--trial --output <fichier hors du dépôt>`, résultat et sorties brutes effacés ensuite
(DEC-131). Ce n'est pas une mesure. Il a montré que le niveau est lu sur la machine
(`bench_settings.cpu_level` : `apple-m2`, cible `aarch64-apple-darwin`, lu par `rustc`, avec
les extensions que `rustc` dit qu'il active) et que le build est contrôlé contre elles
(`neon`, `bf16`, `i8mm` actives) ; que `rules.b_unix_or_tcp` écrit `rule`, `p99`, `design`, et
pour chaque forme un verdict de bruit par taille et un choix (`choice`), sans `dec_130` ni
part de gain ; que le choix sort sur ces séries courtes (`unix` pour A et C, `mixed` pour B,
où chaque transport gagnait une taille) ; et que le dossier temporaire est écrit `<temp>`.
Aucun chiffre de cet essai n'est une mesure.

Le 2026-11-18 à 22 h 21 (UTC), sur le commit `6576b7a` (le nom du résultat d'après les
formes), en Rust 1.100.0, depuis la session d'un agent, sur une machine occupée, arbre propre,
sortie hors de l'arbre, sorties brutes effacées ensuite (DEC-131) :
`T3DD_BENCH_COOLDOWN_SECONDS=0 T3DD_BENCH_WAIT_LIMIT_SECONDS=0 T3DD_PREP_SOCKET_FORMS=a
T3DD_PREP_SOCKET_ROUND_TRIPS=60 T3DD_PREP_SOCKET_SATURATED_ROUND_TRIPS=30
T3DD_PREP_SOCKET_WARMUP=5 T3DD_PREP_SOCKET_CHECKED_ROUND_TRIPS=5
T3DD_PREP_SOCKET_SIZES=256,65536 T3DD_PREP_SOCKET_RUNS=3 cargo run --manifest-path
bench/prep-commandes-socket/Cargo.toml --target-dir target/bench/prep-commandes-socket --
--trial --output <fichier hors du dépôt>`. 14 s en tout, dont 2 s de lancement. Il a montré
que la forme A se mesure seule (20 séries, toutes de la forme A), que les règles (a) et (c)
la lisent et disent les formes B et C `not measured`, et que `form_comparisons` est vide. Le
nom du résultat d'une partie des formes est vérifié par un test
(`a_choice_of_forms_never_takes_the_published_name`) : un essai écrit là où `--output` le dit.
Aucun chiffre de cet essai n'est une mesure.

Le 2026-11-18, sur le commit `940311b` de `lot/P1-audit-commandes` (code du banc identique à
`b1f8488`), machine occupée, lancé depuis une session d'agent, arbre propre, avec la première
commande de l'essai ci-dessous (celle sans `T3DD_PREP_SOCKET_CHECK_EVERY`), résultat et sorties brutes effacés
ensuite (DEC-131). Ce n'est pas une mesure. Il a montré que `dec_130.sizes` publie, pour chaque
forme et chaque taille, à côté du verdict de bruit pris sur les médianes, les médianes, les
écarts interquartiles sur lesquels il est pris et les 99e centiles des deux transports, et que
`dec_130_rule` dit que cette lecture porte sur la médiane.

Le 2026-11-18, sur le commit `46fbee4` de `lot/P1-audit-commandes` (avant que `dec_130` ne
publie les 99e centiles et les écarts interquartiles),
machine occupée par d'autres travaux, lancé depuis une session d'agent, arbre propre, à la
racine du dépôt : `T3DD_BENCH_COOLDOWN_SECONDS=0 T3DD_BENCH_ALLOW_COMPILERS=1
T3DD_BENCH_WAIT_LIMIT_SECONDS=0 T3DD_PREP_SOCKET_ROUND_TRIPS=60
T3DD_PREP_SOCKET_SATURATED_ROUND_TRIPS=30 T3DD_PREP_SOCKET_WARMUP=5
T3DD_PREP_SOCKET_CHECKED_ROUND_TRIPS=5 T3DD_PREP_SOCKET_SIZES=256,65536
T3DD_PREP_SOCKET_RUNS=3 cargo run --locked --manifest-path bench/prep-commandes-socket/Cargo.toml
--target-dir target/bench/prep-commandes-socket -- --trial --output <fichier hors du dépôt>`,
résultat et sorties brutes effacés ensuite (DEC-131). Ce n'est pas une mesure. Il a montré que
la règle (b) publie, pour chaque forme, la règle de la demande et à côté sa lecture par DEC-130
(`dec_130` : un verdict de bruit par taille et un choix), avec `dec_130_rule` et
`decided_by` ; que les réponses comparées hors du temps sont comptées (30 à un client, 120 à
quatre), aucune différente ; et que `check_every` n'apparaît plus dans les réglages. Puis, avec
les mêmes `T3DD_BENCH_*` et la même commande `cargo run`, mais
`T3DD_PREP_SOCKET_CHECK_EVERY=1 T3DD_PREP_SOCKET_ROUND_TRIPS=60` pour seuls réglages du banc :
le banc a refusé de partir, sortie 2 (erreur d'usage), avec le message
« T3DD_PREP_SOCKET_CHECK_EVERY is no longer read: […] by T3DD_PREP_SOCKET_CHECKED_ROUND_TRIPS;
unset it », sans résultat écrit.

Le 2026-11-18, après les corrections de l'audit (CO-10, CO-11), sur la machine de mesure
occupée par d'autres travaux (compilateurs en marche), lancé depuis une session d'agent, sur
le commit `b2ed962` de `lot/P1-audit-commandes`, en Rust 1.100.0, arbre propre :
`T3DD_PREP_SOCKET_ROUND_TRIPS=60 T3DD_PREP_SOCKET_SATURATED_ROUND_TRIPS=30
T3DD_PREP_SOCKET_WARMUP=5 T3DD_PREP_SOCKET_CHECKED_ROUND_TRIPS=5
T3DD_PREP_SOCKET_SIZES=256,65536 T3DD_PREP_SOCKET_RUNS=3 T3DD_BENCH_COOLDOWN_SECONDS=0
T3DD_BENCH_ALLOW_COMPILERS=1 T3DD_BENCH_WAIT_LIMIT_SECONDS=0`, `--trial`, résultat hors du
dépôt, sorties brutes effacées ensuite (DEC-131). Ce n'est pas une mesure. Il a montré que les
allers-retours chronométrés ne sont plus comparés : chaque série compte ses réponses comparées
hors du temps, celles de l'échauffement et des allers-retours de contrôle (`answers_compared` :
30 à un client, 3 lancements × (5 + 5) ; 120 à quatre clients), aucune différente ; que les
compteurs des ressources s'appellent `host_*` et `host_per_round_trip`, avec `covers` dans
chaque série, à un saut comme à deux (aucun nom `server_*` ne reste), les réveils de l'attente
en forme B seulement ; et que les règles (a), (b), (c) sortent comme avant. La machine n'était
pas au repos : aucun chiffre n'est une mesure, aucun n'est publié.

Le 2026-11-18, avant ces corrections, sur la machine de mesure occupée par d'autres travaux
(compilateurs en marche), lancé depuis une session d'agent, sur le commit `3131ab5` de ce lot (les corrections
de la conformité), en Rust 1.100.0 (DEC-118 ; `result.toolchain` le dit), arbre propre :
`T3DD_PREP_SOCKET_ROUND_TRIPS=60`, `T3DD_PREP_SOCKET_SATURATED_ROUND_TRIPS=30`,
`T3DD_PREP_SOCKET_WARMUP=5`, `T3DD_PREP_SOCKET_SIZES=256,65536`, `T3DD_PREP_SOCKET_RUNS=3`,
`T3DD_BENCH_COOLDOWN_SECONDS=0`, `T3DD_BENCH_ALLOW_COMPILERS=1`,
`T3DD_BENCH_WAIT_LIMIT_SECONDS=0`, `--trial`, résultat hors de `bench/resultats/` (les sorties
brutes restent dans le dossier brut, ignoré par git). Ce n'est pas une mesure. Il a montré que
le programme se construit au niveau demandé (`bf16` et `i8mm`, sans assertion de débogage) ;
que les trois formes servent sur les deux transports, avec et sans relais, à un et quatre
clients, et que toutes les réponses sont identiques au message (une seule différence aurait
arrêté le banc ; chaque réponse chronométrée était alors comparée, ce que CO-11 a retiré) ; que
les ressources du serveur se lisent pour chaque série, et les réveils de
l'attente en forme B seulement (`null` en A et C) ; que les règles (a), (b), (c) et les
comparaisons sortent pour A, B et C, les séries TCP sans verdict en (a) et (c) ; que l'ordre
des groupes tourne d'un lancement à l'autre (A, B, puis C en tête ; Unix en tête aux deux
premiers lancements, TCP au troisième) ; et que le dossier temporaire est retiré. La machine
n'était pas au repos : aucun chiffre n'est une mesure, aucun n'est publié.
