# Demande de bancs préparatoires — design `docs/design/commandes.md` (P1)

Demandeur : architecte de `docs/design/commandes.md` (statut SOUMIS), 2026-11-17 ;
cinquième version : réponses aux quatre questions de l'auteur des bancs (nombre de réveils
du banc 1, règle et témoin du banc 3, classes des threads, transport lu par le banc 2),
reprises dans « Réponses à l'auteur des bancs » en fin de demande.

**Ce que ces bancs tranchent, et la règle de chaque choix** (chaque ligne est reprise au §12
du design, table « Choix tranchés par un banc préparatoire ») :

| Choix du design | Banc | Règle de décision |
|-----------------|------|-------------------|
| forme du point d'entrée de l'hôte : A (bibliothèque standard seule), B (`mio` seul), C (`tokio` `current_thread`) | 1, 2, 4 | **la plus légère — A, puis B, puis C — qui tient les budgets de latence du design** : aller-retour d'un appel immédiat ≤ 100 µs au p50 et ≤ 500 µs au p99, réveil côté frame ≤ 5 µs au p99 sans verrou ni allocation ; la taille de l'exécutable, puis le build à froid, départagent ce qui est dans le bruit |
| moyen de réveil, pour chaque forme | 1 | tient s'il coûte ≤ 5 µs au p99 côté frame, sans allocation ni verrou, et réveille en ≤ 100 µs au p99 |
| tenue quand les cœurs sont occupés | 1, 2 (variante « cœurs saturés ») | une forme dont le p99 dépasse la durée d'un pas à la cadence par défaut (`1 / frame.sim.rate_hz`, 8,3 ms à 120 pas par seconde, DEC-116) est écartée |
| socket de domaine Unix ou TCP en boucle locale (macOS, Linux) | 2 (b) | domaine Unix, sauf si TCP est plus rapide de 20 % ou plus au p99 pour 256 octets et 64 Kio |
| relais MCP/HTTP dans un processus à part | 2 (c) | gardé si le saut ajouté coûte ≤ 200 µs au p99 pour 256 octets et ≤ 2 ms pour 64 Kio ; sinon le design est amendé |
| liste MCP servie par `rmcp` ou pré-sérialisée | 3 | pré-sérialisée si, dans un catalogue de 2 000 outils, `rmcp` sert une page de 100 outils en plus de 2 ms au p99, ou le parcours complet par curseur en plus de 20 ms au p99, sur l'un des transports, **et** si les pages pré-sérialisées font mieux au-delà du bruit ; les allocations sont publiées, sans seuil |
| raison de l'écart « pas de `schemars` dans nos crates » | 4 (a) | justifié aussi par la compilation si `schemars` ajoute ≥ 1,0 s au build à froid ou ≥ 10 % à l'incrémental d'une crate de 50 types ; sinon par l'unicité de la réflexion seule |

Sous Windows, les trois formes passent par la boucle locale TCP avec le jeton (le design,
§3.9.1, explique pourquoi pas un tube nommé) ; Windows n'est pas mesuré ici.

Règle : `docs/regles/03-techniques-de-pointe.md`, « Mesurer avant la porte ». Ces quatre
bancs ne portent que sur des bibliothèques tierces : aucune logique du moteur, aucun
`unsafe` écrit dans le banc (un allocateur qui compte passe par une bibliothèque éprouvée,
choisie et citée par l'agent de mesures). Un banc à la fois, sur la machine de référence
(M2 Max, macOS 27.0), secteur, mode haute performance, applications fermées, état
thermique relevé. Profil `release` au niveau de CPU de la machine pour les bancs
d'exécution ; profil `dev` pour le banc de compilation. Médiane et dispersion publiées,
jamais le meilleur essai. Résultats JSON dans `bench/resultats/P1/`.

Versions à épingler (relevées sur crates.io le 2026-11-17, `cargo deny` 0.21.0 passe
avec le `deny.toml` du dépôt sur cette chaîne, options ci-dessous) :

| Paquet | Version | Options |
|--------|---------|---------|
| `tokio` | 1.54.1 | `default-features = false`, `rt`, `net`, `io-util`, `io-std`, `time`, `sync` (jamais `rt-multi-thread`) |
| `rmcp` | 3.10.0 | `default-features = false`, `server`, `transport-io`, `transport-streamable-http-server` |
| `hyper` | 1.12.0 | `default-features = false`, `server`, `http1` |
| `hyper-util` | 0.1.21 | `default-features = false`, `tokio`, `server`, `http1` |
| `serde` / `serde_json` | 1.0.229 / 1.0.154 | `derive` ; `preserve_order` |
| `schemars` | 1.2.3 | `default-features = false`, `derive`, `std`, `preserve_order` |
| `clap` | 4.6.8 | `default-features = false`, `std`, `help`, `usage`, `error-context`, `suggestions` |
| `mio` | 1.2.5 | `default-features = false`, `os-poll`, `net`, `os-ext` |
| `nix` | 0.32.0 | `default-features = false`, `socket`, `user` (identité du pair : `getpeereid` sous macOS) |

**Conditions** : (1) DEC-103 s'applique (mesures
lancées même si la machine travaille à côté, conditions relevées, « dans le bruit » quand
l'écart ne dépasse pas deux fois le plus grand écart interquartile : la règle commune
retient alors la forme la plus légère) ; (2) DEC-105 : les seuils ci-dessous valent sur la
machine de référence seulement ; une variante **« cœurs saturés »** s'ajoute aux bancs 1
et 2 pour voir ce que deviennent les formes quand les threads du point d'entrée partagent
les cœurs avec le jeu, comme sur une petite machine.

Toolchain : 1.99.1 (commit `58cf8f9c35`). `mio` et `nix` avec ces options passent aussi
`cargo deny` 0.21.0 avec le `deny.toml` du dépôt.

---

## Banc 1 — `prep-commandes-reveil` : réveiller le thread d'entrées-sorties depuis le thread de frame

**Question tranchée.** Le thread de frame doit prévenir le point d'entrée qu'un résultat
attend, une fois par frontière de frame au plus, **sans verrou, sans allocation, sans
attente**. Quel moyen, pour chacune des trois formes de point d'entrée ?

**Candidates.**
- Forme A (bibliothèque standard seule) :
  - A1. `std::thread::Thread::unpark` sur un thread écrivain endormi dans
    `std::thread::park` (le `Thread` est cloné une fois avant la mesure). Lu dans le
    source de la toolchain 1.99.1 : un échange atomique, puis, si l'écrivain dort, un
    signal de sémaphore de libdispatch sous macOS. À confirmer par la mesure : aucun
    verrou, aucune allocation.
- Forme B (`mio` seul) :
  - B1. `mio::Waker::wake` (sous macOS : `kevent` avec `EVFILT_USER`), le thread du point
    d'entrée attendant dans `mio::Poll::poll`.
- Forme C (`tokio` `current_thread`) :
  - C1. Une paire de sockets locales (`std::os::unix::net::UnixStream::pair`), côté réveilleur
   non bloquante : écrire un octet (`WouldBlock` ignoré) ; côté runtime, la socket
   enregistrée dans `tokio` (`tokio::net::UnixStream`), on attend qu'elle soit lisible et
   on vide.
  - C2. `tokio::sync::Notify::notify_one` depuis le thread réveilleur.
  - C3. `tokio::sync::mpsc` borné, `try_send` d'un jeton depuis le thread réveilleur.
- Témoin T : aucun réveil ; le point d'entrée sonde une file toutes les 1 ms.

**Ce qui se mesure.**
- Côté réveilleur : durée de l'appel (p50, p99, max, en ns), nombre d'allocations par
  appel, et si un verrou est pris (lecture du source de la version épinglée + mesure de la
  contention avec 8 threads réveilleurs).
- Latence du réveil à l'exécution de la tâche réveillée (p50, p99, en µs), **10 000
  réveils chronométrés par série** (une série : une candidate, une cadence, une charge ;
  tous lancements réunis), à 60, 120 et 1 000 réveils par seconde. 120 est la cadence par
  défaut d'un nouveau jeu (DEC-116) ; 1 000 la borne haute de `frame.sim.rate_hz` ; 60 reste,
  parce qu'un jeu peut la prendre et que c'est la cadence la plus lente, donc le sommeil le
  plus profond entre deux réveils, le cas le moins favorable à la latence. **La règle lit le
  p99** ; le 99,9e centile et le max sont publiés sans seuil. Avec 10 000 échantillons, le
  p99 repose sur les 100 plus lents, et l'intervalle de confiance à 95 % de son rang va à
  peu près du 98,8e au 99,2e centile : assez pour la règle. (« 100 000 réveils » dans la
  version précédente était ambigu ; ce nombre n'est pas demandé par série.) La série
  de contention garde ses 100 000 appels par réveilleur : elle ne dépend d'aucune cadence.
- Variante « cœurs saturés » : la même mesure pendant que des threads de charge (autant
  que de cœurs logiques lus sur la machine, priorité normale, boucle de calcul sans
  mémoire partagée) occupent tous les cœurs. Publier la latence de réveil p50, p99, max.
- **Classes des threads, dans toutes les séries** (cœurs libres et saturés) : le réveillé et
  les threads des formes au repos dans la classe `economy` d'`ordonnanceur.md`, celle que le
  design donne toujours au point d'entrée (`link.thread_class`) ; le réveilleur dans la
  classe `critical`, celle des workers de frame qui exécutent la frontière et appellent le
  réveil. Si une candidate ne tient pas sa latence sur cœurs libres en `economy`, la même
  série est refaite avec le réveillé en `standard` et publiée à côté, sans changer le
  verdict : elle dit si la classe en est la cause (le design changerait alors
  `link.thread_class`, par amendement).
- Coût au repos : CPU consommé par le point d'entrée sans aucun travail pendant 60 s
  (temps CPU du processus), et nombre de threads du processus pour chaque forme (A : le
  thread d'accueil, un lecteur par connexion, l'écrivain ; B et C : un seul ; le runtime
  `current_thread` ne doit créer aucun thread de blocage).

**Seuil de décision.** Une candidate tient si son coût côté réveilleur est ≤ 5 µs au
p99, sans allocation ni verrou, et sa latence de réveil ≤ 100 µs au p99. Une candidate qui
prend un verrou côté réveilleur est écartée quel que soit son temps
(`07-conventions-rust.md`, « pas de mutex sur le chemin d'une frame ») : on s'attend à ce
que C2 et C3 le soient. Le résultat dit, pour chaque forme, si elle a une candidate qui
tient ; la forme se choisit ensuite par la règle commune. Le témoin T chiffre ce que
coûterait le sondage au repos ; il n'est retenu en aucun cas si son coût au repos
dépasse 0,1 % d'un cœur.

---

## Banc 2 — `prep-commandes-socket` : la socket locale et le saut du relais

**Question tranchée.** (a) Le point d'entrée local de l'hôte est-il une socket de domaine
Unix ou une socket TCP sur la boucle locale ? (b) Placer MCP, HTTP et UTCP dans un
processus relais séparé, qui parle à l'hôte par cette socket, coûte un saut de plus :
ce saut est-il négligeable ?

**Candidates.** Côté hôte (le serveur d'écho), les trois formes :
- A : bibliothèque standard seule, sockets bloquantes ; un thread lecteur par connexion,
  un seul thread écrivain réveillé par `Thread::unpark` (l'écho passe par une file entre
  les deux, comme dans le design) ;
- B : `mio` 1.2.5 seul, un thread, `Poll` ;
- C : `tokio` 1.54.1 `current_thread`.
Côté client : la bibliothèque standard, sockets bloquantes (c'est la forme de l'outil
`t3dd` vers l'hôte). Socket de domaine Unix, puis TCP `127.0.0.1`, pour chaque forme (TCP
est la seule voie sous Windows). Messages préfixés par leur longueur (4 octets). Puis un processus
intermédiaire qui relaie (deux sauts au lieu d'un), sous `tokio`, comme l'outil `t3dd`.

**Ce qui se mesure.** Aller-retour (p50, p99, max) pour des messages de 256 octets, 4 Kio,
64 Kio et 4 Mio ; 10 000 allers-retours par taille ; un client, puis 4 clients
simultanés (la borne `link.max_connections` du design). Écart « deux sauts » moins « un
saut ». Variante « cœurs saturés » (comme au banc 1) pour 256 octets et 4 Kio, un client,
pour chaque forme : publier p50, p99, max, et le nombre de changements de contexte du
processus serveur par aller-retour s'il se relève (outil du système).

**Transport lu par les verdicts.** Les verdicts (a) et (c) lisent la **socket de domaine
Unix**, celle de l'hôte sous macOS et Linux dans le design ; les séries TCP sont publiées
à côté, sans verdict : elles renseignent sur Windows (où l'hôte écoute en TCP), qui n'est
pas mesuré ici. Le verdict (b) compare les deux transports, par définition. Les threads du
serveur sont dans la classe `economy` (`link.thread_class`) dans toutes les séries.

**Seuil de décision.** (a) Pour chaque forme : tient-elle ≤ 100 µs au p50 et ≤ 500 µs au
p99 pour 256 octets, un client puis 4 ? La forme se choisit ensuite par la règle commune.
Variante « cœurs saturés » : chaque forme doit garder un p99 inférieur à la durée d'un
pas à la cadence par défaut (`1 / frame.sim.rate_hz`, 8,3 ms à 120 pas par seconde, DEC-116)
pour 256 octets ; une forme qui ne le tient pas est écartée.
(b) Socket de domaine Unix, sauf si TCP est plus rapide de 20 % ou plus au p99 sur
256 octets et 64 Kio. (c) Le relais est gardé si le saut ajouté coûte
≤ 200 µs au p99 pour 256 octets et ≤ 2 ms pour 64 Kio : c'est petit devant la frontière de
frame (jusqu'à un pas, 8,3 ms à 120 pas par seconde) que toute commande d'écriture attend de toute façon.
Au-delà, le design est amendé : MCP et HTTP tournent dans l'hôte.

---

## Banc 3 — `prep-commandes-mcp-liste` : ce que coûte `rmcp` pour lister et appeler

**Question tranchée.** `rmcp` 3.10.0 sérialise la liste des outils à chaque `tools/list`.
Pour un catalogue de plusieurs centaines d'outils, faut-il servir des pages
pré-sérialisées sous `rmcp`, ou `rmcp` suffit-il ?

**Candidates.** Un serveur `rmcp` dont `list_tools` rend une liste déjà construite
(clonée d'une liste en mémoire) ; contre **le plan B lui-même** : des pages pré-sérialisées
en octets, servies sur le même chemin (c'est ce qu'on gagnerait). Un second témoin,
**« sérialisé à la requête »**, est publié sans seuil : un serveur à nous, sans `rmcp`, qui
sérialise la page demandée à chaque requête, par `serde_json`, depuis les mêmes types, dans
un tampon neuf par réponse, et l'envoie sur le même chemin. Il sépare ce que coûte `rmcp` de
ce que coûte la sérialisation elle-même, que tout serveur sans plan B paierait. Catalogues synthétiques de
50, 500 et 2 000 outils, schémas d'entrée et de sortie réalistes (environ 1,5 Kio par
outil, objets imbriqués, énumérations, bornes). Transports : entrée-sortie standard et
HTTP en flux (`hyper` 1.12.0), version de protocole `2026-07-28`, sans session.

**Ce qui se mesure.** Pour `tools/list` (une page, puis tout le catalogue par curseur) :
temps serveur (p50, p99), allocations par requête, octets envoyés. Pour `tools/call` d'un
outil d'écho à 200 octets d'arguments : aller-retour (p50, p99) par transport, allocations
côté serveur par appel.

**Ce que la règle lit.** Le serveur MCP du design ne rend jamais le catalogue en une
réponse : en mode `all`, il le pagine (`mcp.list_page_size`, 100 outils par défaut). La
règle lit donc ce qu'un client reçoit vraiment, dans un catalogue de 2 000 outils : **une
page de 100 outils**, et **le parcours complet par curseur** (21 pages : le catalogue du banc compte 2 000 outils plus l'outil d'écho, soit 2 001, donc 20 pages pleines et une page d'un outil ; c'est la première liste
d'un client en mode `all`). Le temps lu est le **temps serveur, au p99**, sur chacun des deux
transports. La réponse unique de 2 000 outils est publiée sans seuil.

**Seuil de décision.** La crate MCP sert des pages pré-sérialisées (plan B, écrit au design)
si, sur l'un des transports, `rmcp` dépasse **2 ms au p99 pour une page** ou **20 ms au p99
pour le parcours**, **et** si le plan B fait mieux que `rmcp` au-delà du bruit (DEC-103) sur
ce même cas. Sinon, `rmcp` sert la liste lui-même. Pourquoi ces seuils : l'outil `t3dd` sert
tous ses agents sur un seul thread (`current_thread`) ; une page doit le tenir à peine plus
longtemps qu'un aller-retour d'appel, et le parcours, fait une fois par client puis gardé
`mcp.list_ttl_ms`, ne doit pas retenir les autres agents plus d'une vingtaine de
millisecondes.

Les allocations sont **publiées sans seuil**, pour `rmcp` et pour les deux témoins (nombre et
octets par requête, à 50, 500 et 2 000 outils) : l'ancienne règle (« croissent plus de deux
fois plus vite que le témoin pré-sérialisé ») comparait `rmcp` à une copie d'octets dont les
allocations ne dépendent pas du nombre d'outils, et menait au plan B quoi qu'il arrive ; elle
est retirée. Le serveur MCP vit dans l'outil `t3dd`, jamais dans la frame : ses allocations
ne comptent que par le temps, que la règle lit déjà. Le surcoût de `tools/call` par rapport
au banc 2 est publié, sans seuil : il entre dans le budget de latence du design.

---

## Banc 4 — `prep-commandes-compilation` : ce que les dépendances coûtent au build

**Question tranchée.** (a) Le design n'utilise pas `schemars` dans les crates du cœur
(les schémas viennent de la réflexion du moteur) : quel temps de build cela évite-t-il ?
(b) Quel est le poids de build de la pile du programme `t3dd` (relais), qui n'entre pas
dans le moteur ? (c) **Côté hôte** : que coûtent au build, et à la taille de l'exécutable
d'un jeu qui prend le module `link`, les formes A, B et C du point d'entrée ? (d) Quel est
le poids de build de chaque dépendance du design prise seule (DEC-102 : le design en donne
le nombre de paquets tirés, pas le temps) ?

**Candidates.** Une crate feuille vide qui dépend de :
- A : `serde` (`derive`) + `serde_json` ;
- B : A + `schemars` (`derive`) ;
- C : `tokio` + `rmcp` + `hyper` + `hyper-util` + `clap` (options ci-dessus).
- H-A : bibliothèque standard seule, plus `nix` (`socket`, `user`) ;
- H-B : `mio` (`os-poll`, `net`, `os-ext`) plus `nix` ;
- H-C : `tokio` (`rt`, `net`, `io-util`, `time`, `sync`).
Pour H-A, H-B et H-C, la feuille est un petit exécutable « côté hôte » qui fait le même
serveur d'écho que le banc 2 (même fonction pour les trois formes, sans logique du
moteur), compilé en profil `release` au niveau de CPU de la machine.
- D : pour (d), une feuille par dépendance, chacune seule avec les options du tableau
  ci-dessus : `nix`, `mio`, `tokio` (options de l'hôte), `serde_json`, `rmcp`, `hyper`
  avec `hyper-util`, `clap`, `schemars`.
Puis une crate de 50 structures dérivées (`Serialize`, `Deserialize`, et pour B
`JsonSchema`), modifiée d'une ligne.

**Ce qui se mesure.** Build à froid, build incrémental après la modification d'une ligne
de la crate de 50 types (ou de l'exécutable d'écho pour H-A, H-B, H-C), build sans
changement ; médiane de 5 essais, profil `dev`, toolchain 1.99.1, avec la commande du
banc `bench/temps-de-build` si elle s'y prête. Pour H-A, H-B et H-C en plus : temps du
build `release` à froid, et **taille de l'exécutable `release`** (octets, symboles
retirés comme le profil du dépôt le fait), et la différence avec un exécutable témoin
qui ne fait rien.

**Seuil de décision.** Si B − A ≥ 1,0 s à froid ou ≥ 10 % sur l'incrémental de la crate de
50 types, l'écart à la stack (pas de `schemars` dans le cœur) est justifié aussi par la
compilation ; sinon il ne l'est que par l'unicité de la réflexion (D5), et le design le
dira. C et D sont publiés pour D14 et DEC-102, sans seuil : cette pile ne compile que pour le programme
`t3dd`, jamais pour un jeu. H-A, H-B, H-C : publiés, et utilisés par la règle commune pour
départager deux formes qui tiennent toutes deux les budgets de latence (la plus légère
en taille d'exécutable, puis en build à froid).

---

## Réponses à l'auteur des bancs (2026-11-17)

Questions posées à la relecture des quatre bancs (arbre `lot/P1-prep-commandes`). Ce que
chaque banc doit changer est dit ici ; le reste de la demande l'écrit déjà.

| # | Question | Réponse de l'architecte | Ce que le banc change |
|:---:|----------|-------------------------|-----------------------|
| 1 | `prep-commandes-reveil` : « 100 000 réveils », par cadence, candidate et charge (environ 9 h) ? | non : **10 000 réveils chronométrés par série** (candidate, cadence, charge), tous lancements réunis ; la règle lit le **p99** à chaque cadence ; 99,9e centile et max publiés sans seuil ; cadences 60, 120 et 1 000 gardées (banc 1) | défaut de `T3DD_PREP_REVEIL_WAKES` à `10000` ; la fiche cite la demande nouvelle et la durée (environ 1 h 20) ; ajouter la série de contrôle en `standard` pour une candidate qui ne tient pas sa latence en `economy` sur cœurs libres, publiée sans changer le verdict (réglage du banc, avec un défaut) |
| 2 | `prep-commandes-mcp-liste` : la règle lit une réponse de 2 000 outils, et la règle d'allocations mène au plan B quoi qu'il arrive | la règle est réécrite (banc 3) : elle lit **une page de 100 outils** et **le parcours par curseur** dans un catalogue de 2 000, temps serveur au p99 (2 ms et 20 ms), plan B seulement s'il fait mieux au-delà du bruit ; la règle d'allocations est retirée, les allocations publiées sans seuil ; un témoin « sérialisé à la requête » s'ajoute, publié | `rules.list_time` lit `page` et `cursor` à 2 000 outils (plus `full`) et la comparaison au plan B par la règle de bruit ; `rules.allocation_growth` devient une publication sans verdict ; `plan_b_pre_serialized_pages` ne dépend plus que du temps ; nouveau témoin `serialize` (`serde_json` à chaque requête, tampon neuf par réponse, mêmes types, mêmes transports), dont les réponses sont comparées comme celles du témoin `bytes` ; `T3DD_PREP_MCP_LISTE_PAGE_SIZE` reste à 100 (= `mcp.list_page_size` du design) |
| 3 | classe `economy` du point d'entrée même sur cœurs libres, réveilleur en `critical` | **acceptées** : le design donne `economy` au point d'entrée en toute circonstance, et le réveil est appelé par la frontière, qui tourne sur un worker de frame (`critical`, `ordonnanceur.md`) ; la demande l'écrit (banc 1) | rien, sauf la série de contrôle en `standard` du point 1 ; la fiche retire « choix faits sans la demande » pour ces deux classes |
| 4 | `prep-commandes-socket` : verdicts lus sur la socket de domaine Unix, TCP publié | **accepté**, pour (a) et (c) ; (b) compare les deux transports ; TCP renseigne sur Windows, non mesuré (banc 2) | rien ; la fiche cite la demande au lieu d'une lecture choisie |

---

## Seconde passe (2026-11-18) : banc 5, `prep-commandes-recherche` (T-PIL-6)

Ajouté le 2026-11-18 par un agent de mesures, à la demande de l'agent qui conduit le chantier
(`docs/plan/P1-lots.md` §1.8), sur `docs/design/commandes.md` §3.12.2 (« La qualité de la recherche
d'outils se mesure »), §8 (T-PIL-6), §9 (`command.search.synonyms`), §12 et §14 (`commandes-L9`), et
sur l'étude `etude-p1-commandes-reglages-scene.md` §6, banc 1. **Les bancs 1 à 4 ne changent pas.**
Aucun chiffre ci-dessous n'est une mesure. Le design se retouche peut-être en ce moment : la fiche suit
le texte lu le 2026-11-18. Contraintes : celles de la seconde passe de
`docs/plan/P1-bancs-preparatoires/core.md` (« Contraintes communes de la seconde passe »).

| | |
|---|---|
| **Demandé par** | `commandes.md` §3.12.2, §8, §12 |
| **Informe** | `commandes-L9` (le banc de qualité de la recherche) et le classement de `command.search` (BM25, table livrée de `command.search.synonyms`) ; un échec amende **le classement**, jamais le mode `search` |
| **Sortie** | `bench/resultats/P1/prep-commandes-recherche.json` |

**Question tranchée.** Pour 50 intentions écrites en mots courants (« move the crate », « raise
shadow quality »), la bonne commande sort-elle dans les **trois premiers** résultats de
`command.search` — un score lexical BM25 sur le nom, `summary`, `details`, les exemples et une table de
synonymes en anglais — dans au moins 95 % des cas, sur le catalogue réel de P1 et sur un catalogue
synthétique de 2 000 commandes ?

**Quand il se mesure : question ouverte n° 1.** Le design rattache ce banc à `commandes-L9`, donc après
le code (il lit le vrai registre et notre classement) ; `P1-lots.md` §1.8 le range parmi les bancs
préparatoires, mesurés avant la validation. Lecture proposée, en deux parties, sur les mêmes
intentions :

- **avant la porte** : le catalogue tiré des tables de commandes des sept designs (noms et résumés tels
  qu'écrits), et le catalogue synthétique ; le classement par une **boucle de référence** BM25 (la
  formule publique, ses deux paramètres réglables avec leurs valeurs usuelles, écrits dans le résultat),
  ou par une bibliothèque BM25 publiée, licence contrôlée. Elle dit, avant d'écrire le code, si BM25 et
  une table de synonymes peuvent tenir 95 % ;
- **après `commandes-L9`** : le vrai `command.search` sur le vrai registre ; c'est son verdict qui
  compte pour la règle.

**Les intentions et la table de synonymes : le banc ne se règle pas pour passer.** Les 50 intentions,
avec pour chacune la ou les commandes justes, sont écrites **et figées avant toute mesure**, par
quelqu'un qui n'écrit pas la table de synonymes ; leur empreinte est dans le résultat. Une table
réglée après avoir vu les résultats ne se juge que sur un **second jeu** de 50 intentions, écrit avant
ce réglage (**question ouverte n° 2** : qui les écrit).

**Charges.** Les 50 intentions ; le catalogue réel ; un catalogue synthétique de 2 000 commandes,
généré par une grammaire de domaines, verbes et objets à graine écrite, qui contient le catalogue réel
(proposé : pour juger l'effet de l'échelle sur les mêmes réponses justes ; **question ouverte n° 3**).

**Mesures.** Rang de la bonne commande pour chaque intention (absente au-delà de dix) ; part dans les
trois premiers, et, pour information, au premier rang et dans les cinq premiers ; par catalogue ; durée
d'une recherche dans 2 000 commandes (p50, p99), pour information. Le classement est déterministe : un
seul passage pour les rangs ; la durée, en médiane de plusieurs.

**Règle de décision, écrite avant la mesure** (`commandes.md` §3.12.2, §12) : la bonne commande dans les
trois premiers dans **au moins 95 %** des cas, soit au moins **48 intentions sur 50** (95 % de 50 font
47,5), sur chacun des deux catalogues ; sinon le classement est amendé, jamais le mode `search`.

**Conçu, non mesurable ici.** Rien qui dépende de la plateforme pour les rangs ; la durée d'une
recherche n'est mesurée que sur la machine de mesure.

**Sorties et nettoyage.** Le JSON (rangs par intention, catalogues résumés par leur empreinte) ; le
catalogue synthétique se regénère par sa graine et n'est pas gardé.

### Questions ouvertes de la seconde passe (`commandes.md`)

1. **Quand** : une partie avant la porte (catalogue des designs, BM25 de référence) et le verdict après
   `commandes-L9` (lecture proposée), ou seulement après `commandes-L9`, comme le design l'écrit ?
2. **Qui écrit et fige les 50 intentions** (et le second jeu), pour que la table de synonymes ne soit
   pas réglée sur elles ? Recommandé : un agent qui n'écrit ni la table ni le classement.
3. **Le catalogue synthétique** contient-il le catalogue réel, ou est-il fait de commandes inventées
   seulement ? Recommandé : il le contient.
