# P1 — demandes de bancs préparatoires

Un design qui choisit par la mesure ne fait écrire aucun code du moteur avant sa validation
(`docs/regles/03-techniques-de-pointe/00-sommaire.md`, « Mesurer avant la porte »). Quand la mesure ne
porte que sur des bibliothèques tierces ou des appels de la plateforme, l'architecte demande
un **banc préparatoire** : un agent de mesures l'écrit dans `bench/`, hors du workspace.

Ce dossier garde ces demandes, une par design de P1. Chacune dit ce qui est comparé, sur
quelles charges, et **la règle qui décidera** de chaque choix marqué `[à mesurer]` dans le
design : c'est elle que le mainteneur lit pour savoir ce que la mesure tranchera.

| Fichier | Design | Bancs demandés |
|---------|--------|----------------|
| `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` | `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` | `bench/prep-maths/` (et son complément B5), `bench/prep-memoire/` (et ses compléments 1, 2, B1, B3), `bench/prep-temps-rationnel/` (seconde passe) |
| `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` | `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` | `bench/prep-commandes-reveil/`, `bench/prep-commandes-socket/`, `bench/prep-commandes-mcp-liste/`, `bench/prep-commandes-compilation/`, `bench/prep-commandes-recherche/` (seconde passe) |
| `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` | `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` | `bench/prep-ecs/` (et son second tour) ; seconde passe : `bench/prep-ecs-contention/`, `prep-ecs-masse/`, `prep-ecs-photo-grain/`, `prep-ecs-groupes/`, `prep-ecs-xarch/` (test de CI), `prep-ecs-simd/` (constat du code machine), `prep-ecs-relations/`, `prep-ecs-positions/`, `prep-ecs-classique/`, `prep-grande-maquette/` (partagé avec `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`) ; troisième passe : `prep-monde-cle/` |
| `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` | `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` | `bench/prep-frame-attente/` (et sa partie « Windows et Linux », conçue, non mesurée), `bench/prep-image-par-image/` (seconde passe) ; lit `prep-temps-rationnel` (fiche dans `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`) |
| `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` | `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` | `bench/prep-ordonnanceur/` (parties A à F ; seconde passe : C4, C5 et deux candidates de plus en D) ; troisième passe : `bench/prep-panne-systeme/` |
| `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` | `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` | `bench/prep-reglages-formats/`, `bench/prep-reglages-lecture/` (seconde passe) ; `prep-durable-plateforme` : fiche dans `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` |
| `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` | `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` | `bench/prep-scene-formats/` ; seconde passe : `bench/prep-scene-fusion/`, `bench/prep-pistes/`, `bench/prep-durable-plateforme/` (conçu, non mesuré) ; lit `prep-grande-maquette` (fiche dans `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`) |

Les contraintes communes de la seconde passe (2026-11-18) sont écrites une fois, dans `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`
(« Contraintes communes de la seconde passe ») ; les autres fiches y renvoient. Un banc qui ne se
mesure que sur une machine absente (Windows, Linux, x86-64, téléphone, beaucoup de cœurs) s'écrit
maintenant et se marque « conçu, non mesuré » (DEC-142, DEC-148).

Une demande n'est pas un résultat : aucun chiffre n'y est mesuré. Quand un banc est écrit, sa
fiche (`bench/<banc>/README.md`) fait foi pour ce qu'il mesure vraiment, et ses résultats
vivent dans `bench/resultats/`. Chaque banc passe la relecture complète et la conformité avant
sa mesure réelle, seul sur la machine.

## Demande de bancs préparatoires — design `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` (P1)

Demandeur : architecte de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` (statut SOUMIS), 2026-11-17 ;
cinquième version : réponses aux quatre questions de l'auteur des bancs (nombre de réveils
du banc 1, règle et témoin du banc 3, classes des threads, transport lu par le banc 2),
reprises dans « Réponses à l'auteur des bancs » en fin de demande. Passe de cohérence du
2026-11-19 (architecte) : règles (a) du banc 4 et (b) du banc 2 relues avec DEC-130 (ce qu'elles
comparent se lit sur les médianes ; plus aucun seuil relatif) ; tailles des formes rectifiées dans
le dépouillement (B est la plus légère, pas A) ; « machine de mesure ».

**Ce que ces bancs tranchent, et la règle de chaque choix** (chaque ligne est reprise au §12
du design, table « Choix tranchés par un banc préparatoire ») :

| Choix du design | Banc | Règle de décision |
|-----------------|------|-------------------|
| forme du point d'entrée de l'hôte : A (bibliothèque standard seule), B (`mio` seul), C (`tokio` `current_thread`) | 1, 2, 4 | **la plus légère — A, puis B, puis C — qui tient les budgets de latence du design** : aller-retour d'un appel immédiat ≤ 100 µs au p50 et ≤ 500 µs au p99, réveil côté frame ≤ 5 µs au p99 sans verrou ni allocation ; la taille de l'exécutable, puis le build à froid, départagent ce qui est dans le bruit |
| moyen de réveil, pour chaque forme | 1 | tient s'il coûte ≤ 5 µs au p99 côté frame, sans allocation ni verrou, et réveille en ≤ 100 µs au p99 |
| tenue quand les cœurs sont occupés | 1, 2 (variante « cœurs saturés ») | une forme dont le p99 dépasse la durée d'un pas à la cadence par défaut (`1 / frame.sim.rate_hz`, 8,3 ms à 120 pas par seconde, DEC-116) est écartée |
| socket de domaine Unix ou TCP en boucle locale (macOS, Linux) | 2 (b) | domaine Unix, sauf si TCP est plus rapide **au-delà du bruit** (DEC-103, DEC-130), lu sur les **médianes**, pour 256 octets et 64 Kio ; plus rapide à une taille et plus lent à l'autre : chaque option gagne un point, on cherche à combiner avant de choisir ; les p99 sont publiés à côté (voir « Conditions », point 3) |
| relais MCP/HTTP dans un processus à part | 2 (c) | gardé si le saut ajouté coûte ≤ 200 µs au p99 pour 256 octets et ≤ 2 ms pour 64 Kio ; sinon le design est amendé |
| liste MCP servie par `rmcp` ou pré-sérialisée | 3 | pré-sérialisée si, dans un catalogue de 2 000 outils, `rmcp` sert une page de 100 outils en plus de 2 ms au p99, ou le parcours complet par curseur en plus de 20 ms au p99, sur l'un des transports, **et** si les pages pré-sérialisées font mieux au-delà du bruit ; les allocations sont publiées, sans seuil |
| raison de l'écart « pas de `schemars` dans nos crates » | 4 (a) | justifié aussi par la compilation si `schemars` ajoute un surcoût de compilation **au-delà du bruit** (DEC-103, DEC-130, médianes de 5 essais), à froid ou à l'incrémental d'une crate de 50 types, quelle que soit sa taille ; dans le bruit, par l'unicité de la réflexion seule |

Sous Windows, les trois formes passent par la socket de domaine Unix de `uds_windows`, la boucle
locale TCP avec le jeton en repli (le design, §3.1.1 et §3.9.1, DEC-189 ; il explique aussi pourquoi
pas un tube nommé) ; Windows n'est pas mesuré ici (`prep-commandes-socket-windows`, plus tard).

Règle : `docs/regles/03-techniques-de-pointe/00-sommaire.md`, « Mesurer avant la porte ». Ces quatre
bancs ne portent que sur des bibliothèques tierces : aucune logique du moteur, aucun
`unsafe` écrit dans le banc (un allocateur qui compte passe par une bibliothèque éprouvée,
choisie et citée par l'agent de mesures). Un banc à la fois, sur la machine de mesure du moment
(M2 Max, macOS 27.0 ; DEC-148 : elle n'est pas une référence), secteur, mode haute performance, applications fermées, état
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
retient alors la forme la plus légère) ; (2) DEC-105, DEC-148 : les seuils ci-dessous valent sur la
machine de mesure du moment seulement ; une autre machine de mesure publie ses chiffres et son
rapport propose ses seuils ; une variante **« cœurs saturés »** s'ajoute aux bancs 1
et 2 pour voir ce que deviennent les formes quand les threads du point d'entrée partagent
les cœurs avec le jeu, comme sur une petite machine ; (3) **DEC-130 se lit sur les médianes** :
la règle du bruit compare deux médianes à deux fois le plus grand de leurs écarts interquartiles,
et un 99e centile n'a pas d'écart interquartile : un écart entre deux p99 ne se juge donc pas
« au-delà du bruit ». Un p99 ne se lit que contre un **budget absolu** (100 µs, 500 µs, 200 µs,
2 ms, un pas…), qui ne change pas avec DEC-130 ; quand deux options tiennent toutes deux le
budget, ce sont leurs médianes qui les départagent, et leurs p99 se publient à côté.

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
  les threads des formes au repos dans la classe `economy` d'`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, celle que le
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
(b) Socket de domaine Unix, sauf si TCP est plus rapide au-delà du bruit, lu sur les médianes
(« Conditions », point 3), sur 256 octets et 64 Kio ; plus rapide à une taille et plus lent à
l'autre : on cherche à combiner avant de choisir ; les p99 se publient à côté, sans verdict. La
règle d'origine (TCP s'il est plus rapide d'au moins 20 % au p99) est retirée par DEC-130 ; le
banc corrigé (`lot/P1-bancs-commandes-dec130`) publie la lecture par DEC-130 sous
`rules.b_unix_or_tcp.forms[].choice` ; un résultat versé avant lui la porte sous `dec_130.choice`. (c) Le relais est gardé si le saut ajouté coûte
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

**Règle de décision, lue avec DEC-130.** Si B − A est **au-delà du bruit** (DEC-103, sur les
médianes de 5 essais), à froid ou sur l'incrémental de la crate de 50 types, quelle que soit sa
taille, l'écart à la stack (pas de `schemars` dans le cœur) est justifié aussi par la compilation ;
dans le bruit, il ne l'est que par l'unicité de la réflexion (D5), et le design le dira. Aucun
seuil de durée ni de part ne s'y ajoute. Le banc corrigé (`lot/P1-bancs-commandes-dec130`) n'a plus ces seuils dans
`rules.a_schemars.rule` ; un résultat versé avant lui les y porte encore, et ce que DEC-130 y lit,
ce sont ses verdicts par la règle du bruit (`cold_verdict`, `incremental_verdict`). C et D sont publiés pour D14 et DEC-102, sans seuil : cette pile ne compile que pour le programme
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
| 3 | classe `economy` du point d'entrée même sur cœurs libres, réveilleur en `critical` | **acceptées** : le design donne `economy` au point d'entrée en toute circonstance, et le réveil est appelé par la frontière, qui tourne sur un worker de frame (`critical`, `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`) ; la demande l'écrit (banc 1) | rien, sauf la série de contrôle en `standard` du point 1 ; la fiche retire « choix faits sans la demande » pour ces deux classes |
| 4 | `prep-commandes-socket` : verdicts lus sur la socket de domaine Unix, TCP publié | **accepté**, pour (a) et (c) ; (b) compare les deux transports ; TCP renseigne sur Windows, non mesuré (banc 2) | rien ; la fiche cite la demande au lieu d'une lecture choisie |

---

## Seconde passe (2026-11-18) : banc 5, `prep-commandes-recherche` (T-PIL-6)

Ajouté le 2026-11-18 par un agent de mesures, à la demande de l'agent qui conduit le chantier
(`docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md` §1.8), sur `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §3.12.2 (« La qualité de la recherche
d'outils se mesure »), §8 (T-PIL-6), §9 (`command.search.synonyms`), §12 et §14 (`commandes-L9`), et
sur T-PIL-6. **Les bancs 1 à 4 ne changent pas.**
Aucun chiffre ci-dessous n'est une mesure. Le design se retouche peut-être en ce moment : la fiche suit
le texte lu le 2026-11-18. Contraintes : celles de la seconde passe de
`docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md` (« Contraintes communes de la seconde passe »).

| | |
|---|---|
| **Demandé par** | `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §3.12.2, §8, §12 |
| **Informe** | `commandes-L9` (le banc de qualité de la recherche) et le classement de `command.search` (BM25, table livrée de `command.search.synonyms`) ; un échec amende **le classement**, jamais le mode `search` |
| **Sortie** | `bench/resultats/P1/prep-commandes-recherche.json` |

**Question tranchée.** Pour 50 intentions écrites en mots courants (« move the crate », « raise
shadow quality »), la bonne commande sort-elle dans les **trois premiers** résultats de
`command.search` — un score lexical BM25 sur le nom, `summary`, `details`, les exemples et une table de
synonymes en anglais — dans au moins 95 % des cas, sur le catalogue réel de P1 et sur un catalogue
synthétique de 2 000 commandes ?

**Quand il se mesure : question ouverte n° 1.** Le design rattache ce banc à `commandes-L9`, donc après
le code (il lit le vrai registre et notre classement) ; `005-table-des-lots.md` §1.8 le range parmi les bancs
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

**Règle de décision, écrite avant la mesure** (`007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §3.12.2, §12) : la bonne commande dans les
trois premiers dans **au moins 95 %** des cas, soit au moins **48 intentions sur 50** (95 % de 50 font
47,5), sur chacun des deux catalogues ; sinon le classement est amendé, jamais le mode `search`.

**Conçu, non mesurable ici.** Rien qui dépende de la plateforme pour les rangs ; la durée d'une
recherche n'est mesurée que sur la machine de mesure.

**Sorties et nettoyage.** Le JSON (rangs par intention, catalogues résumés par leur empreinte) ; le
catalogue synthétique se regénère par sa graine et n'est pas gardé.

### Questions ouvertes de la seconde passe (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`)

1. **Quand** : une partie avant la porte (catalogue des designs, BM25 de référence) et le verdict après
   `commandes-L9` (lecture proposée), ou seulement après `commandes-L9`, comme le design l'écrit ?
2. **Qui écrit et fige les 50 intentions** (et le second jeu), pour que la table de synonymes ne soit
   pas réglée sur elles ? Recommandé : un agent qui n'écrit ni la table ni le classement.
3. **Le catalogue synthétique** contient-il le catalogue réel, ou est-il fait de commandes inventées
   seulement ? Recommandé : il le contient.

---

## Dépouillement des bancs 1 et 2 (2026-11-18)

Dépouillé par l'agent de mesures, sans relancer aucun banc. **Les chiffres valent pour cette
machine seulement** (MacBook Pro `Mac14,6`, Apple M2 Max, 8 cœurs performance et 4 d'efficacité,
96 Go, macOS 27.0 build 26A428, secteur branché, mode d'énergie 2, pression thermique 0) : ce n'est
pas une machine de référence (DEC-148). Windows, Linux, Android et les consoles ne sont pas
mesurés ; tout ce qui les concerne reste « conçu sans être mesuré ». Un chiffre de macOS ne vaut
pas pour une autre plateforme.

| | Banc 2 — `prep-commandes-socket` | Banc 1 — `prep-commandes-reveil` |
|---|---|---|
| Résultat versé | `bench/resultats/P1/prep-commandes-socket.json` | `bench/resultats/P1/prep-commandes-reveil.json` |
| Commit | `51bdf39` (arbre détaché `mesures-p1`, propre au début et à la fin, aucun commit pendant la mesure, DEC-124) | idem |
| Chaîne | Rust 1.100.0 (`0ef1bc386`), LLVM 23.1.5 ; programme mesuré en `release`, `opt-level=3`, LTO complète, `codegen-units=1`, `panic=abort`, `target-cpu=apple-m2` | idem |
| Commande | `T3DD_BENCH_ALLOW_COMPILERS=1 cargo run --manifest-path bench/prep-commandes-socket/Cargo.toml --target-dir target/bench/prep-commandes-socket --` | la même, pour `prep-commandes-reveil` |
| Date, durée | 2026-11-18 ; 4 183 s de mesure (70 min) | 2026-11-18 ; 7 095 s de mesure (118 min) |
| Exécutions | 3 lancements, séries fusionnées ; verdicts lus sur les séries fusionnées | 3 lancements de 10 000 réveils par série ; séries de contrôle et de repos : 3 lancements |
| Repos de la machine | **oui** (`machine_at_rest: true`) : charge 157 % au début après 290 s d'attente, 267 % à la fin (limite 400 %) ; d'autres programmes tournaient (machine virtuelle, `node`, `esbuild`) ; la charge relevée après chaque lancement va de 144 à 822 % | **non** (`machine_at_rest: false`) : « la charge après la mesure était 401 %, la limite 400 % » ; charge 190 % au début, sans attente ; après chaque lancement ou série, de 78 à 1 070 % (les deux plus hautes sur les séries de contrôle de C3) |
| Contrôles du banc | aucun problème d'intégrité ; 1 200 réponses comparées, 0 différente ; aucun compilateur en route avant ni après | aucun problème d'intégrité ; aucun compilateur en route avant ni après ; aucune allocation comptée sauf C3 |

**Lecture de la charge de 401 % (DEC-103).** La règle écrite n'interdit pas une mesure sur une
machine qui travaille : elle la publie avec la mention « pas au repos », la charge avant et après,
et lit chaque écart avec la règle du bruit (deux fois le plus grand écart interquartile). Le
dépassement de 1 point sur 400 n'est pas une cause de remesure : la charge allait de 78 à 1 070 %
pendant la mesure elle-même, et le relevé final n'est qu'un de ces points. **Le résultat se publie
tel quel, avec cette mention.** Ce qu'il faut en retenir est autre : une mesure de latence de
queue (p99) sur une machine qui travaille à côté est plus sensible que les médianes. Les verdicts
qui tiennent à un p99 de moins de 1 ms (ci-dessous, marqués « à confirmer au calme ») se remesurent
sur une machine calme avant d'amender un design. Ceux qui sont de l'ordre de plusieurs fois le
seuil (le coût du réveil, les cœurs saturés) ne changent pas avec un peu moins de bruit.

### Banc 2 — `prep-commandes-socket` : réponses

Toutes les valeurs ci-dessous sont en µs, médiane (p50) et 99e centile (p99) des allers-retours,
socket de domaine Unix, un saut, sauf mention contraire. Les séries TCP sont publiées sans verdict
(elles renseignent sur Windows, non mesuré).

| 256 octets | A (std) p50 / p99 | B (`mio`) p50 / p99 | C (`tokio`) p50 / p99 |
|---|---|---|---|
| un client | 8,3 / 215,9 | 6,3 / 71,6 | 5,9 / 16,6 |
| 4 clients | 25,6 / 433,0 | 15,1 / 32,8 | 17,8 / 46,4 |
| cœurs saturés, un client | 6,0 / **2 274** (max 152 ms) | 3,8 / **2 070** (max 80 ms) | 4,2 / **1 258** (max 173 ms) |

**Q2(a) — quelle forme tient les budgets ?** Les trois tiennent : p50 ≤ 100 µs et p99 ≤ 500 µs à
256 octets, pour un client puis quatre, en domaine Unix ; et, cœurs saturés, un p99 sous la durée
d'un pas (8,33 ms à 120 pas par seconde) pour 256 octets et 4 Kio. La forme A tient avec la
marge la plus mince (p99 de 433 µs à quatre clients, pour 500 µs). Les 48 comparaisons deux à deux
entre formes (taille, nombre de clients, transport) sont **toutes dans le bruit** : la règle commune
retient donc la plus légère **en taille d'exécutable**, puis en build à froid. Les p99 de A restent de
3 à 13 fois ceux de B et C à 256 octets (un client : 216 contre 72 et 17 µs) : c'est visible, mais un
p99 ne se compare pas par la règle du bruit (« Conditions », point 3). **La taille de l'exécutable
départage : B +17 472 octets (17,1 Kio), A +67 808 (66,2 Kio), C +101 008 (98,6 Kio)** sur le témoin
de 302 432 octets ; build `release` à froid 3,34 s (B), 4,04 s (A), 5,96 s (C)
(`bench/resultats/P1/prep-commandes-compilation.json`, `rules.c_host_forms`, mesuré avant). **La
règle commune donne donc B.** (Une première écriture de ce paragraphe inversait A et B, et donnait
A ; rectifié à la passe de cohérence du 2026-11-19.)
**Ouvert, à confirmer au calme : les queues de A.** Elles viennent de l'écrivain réveillé par
`unpark` (voir le banc 1) et c'est là que le relais échoue (ci-dessous).

**Q2(b) — domaine Unix ou TCP ?** La règle est celle de DEC-130, lue sur les médianes (`dec_130`
du résultat) : A et C restent sur Unix (dans le bruit aux deux tailles) ; **B donne TCP** (à 64 Kio,
32,0 µs en TCP contre 105,6 en Unix, hors du bruit, et à 256 octets dans le bruit). À 64 Kio le TCP
est de fait 2,8 à 3,3 fois plus rapide au p50 pour les trois formes (36,5, 32,0 et 34,0 µs contre
96,0, 105,6 et 99,8 µs) ; Unix y change de contexte 15 à 17 fois par aller-retour ; au p99, publié à
côté, Unix reste meilleur pour B à 64 Kio (196 contre 244 µs). (La règle d'origine, retirée, donnait
Unix pour les trois ; le banc la publie encore sous `choice`.) Ce que l'architecte en a fait
(passe de cohérence) : le design garde Unix pour la sécurité (contrôle du pair, §3.9.1) et le dit,
et propose au mainteneur de combiner (tampons de socket agrandis, puis remesure de 64 Kio :
`007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §13, question 9). **Cœurs saturés, TCP** (sans verdict, c'est le chemin de
Windows) : p99 de 24,0 ms (A), 14,4 ms (B) et 17,7 ms (C) à 256 octets, **au-dessus de la durée
d'un pas** ; en Unix ils sont de 1,3 à 2,3 ms. Cela se mesure sous Windows, pas ici.

**Q2(c) — le relais est-il négligeable ?** Saut ajouté au p99 (deux sauts moins un), Unix, un
client :

| | 256 octets (limite 200 µs) | 64 Kio (limite 2 ms) | verdict |
|---|---|---|---|
| A | **560 µs** (p50 : +11 µs) | 1 038 µs (p50 : +127 µs) | **manqué** pour A |
| B | 10 µs (p50 : +12 µs) | 213 µs (p50 : +117 µs) | tenu |
| C | 20 µs (p50 : +9 µs) | 319 µs (p50 : +128 µs) | tenu |

Publié sans seuil : à 4 Kio le saut est de 11 à 13 µs au p50 ; à 4 Mio de 8,0 à 8,6 ms au p50 en
Unix (0,7 à 1,0 ms en TCP). Le saut au p50 est le même pour les trois formes (9 à 12 µs à 256
octets) : **l'échec de A tient entièrement à la queue de son serveur** (p99 de 216 µs à un saut,
776 µs à deux), pas au relais lui-même. À confirmer au calme avant d'amender : la charge après le
troisième lancement était de 822 %.

**Ce qu'on ne sait pas.** Windows (TCP seul, avec `uds_windows`) ; Linux ; la même mesure avec le
client dans la classe `economy` ; quatre clients cœurs saturés (non demandé).

### Banc 1 — `prep-commandes-reveil` : réponses

Latence du réveil jusqu'à l'exécution de la tâche (p99, µs), cœurs libres, réveillé en `economy`,
réveilleur en `critical` ; coût de l'appel côté réveilleur (p50 / p99, µs) à 120 par seconde, la
cadence par défaut :

| | coût p50 / p99 (120 Hz) | latence p99 à 60 / 120 / 1 000 Hz | verrou | allocation | tient ? |
|---|---|---|---|---|---|
| A1 `unpark` | 1,9 / 11,3 | 9 074 / **86,9** / **37,9** | non | non | **non** : appel > 5 µs ; 60 Hz |
| B1 `mio::Waker` | 2,4 / 11,8 | 214 / 311 / 123 | non | non | **non** : appel, latence |
| C1 octet sur socket | 4,3 / 25,0 | 230 / 104 / 43 | non | non | **non** : appel, latence |
| C2 `Notify` | 2,7 / 13,1 | 226 / 120 / 77 | **oui** (lu dans le source) | non | écarté |
| C3 `mpsc` | 2,6 / 11,5 | 2 721 / 4 819 / 43 | **oui** | **oui** (32 en contention) | écarté |
| T sondage 1 ms | 0,1 / 0,5 | 5 012 / 13 160 / 8 950 | non | non | écarté : repos 0,21 % d'un cœur (limite 0,1 %) |

**Q1 — quel moyen par forme ?** **Aucune candidate ne tient aucune forme** (`has_a_candidate_that_holds:
false` pour A, B et C). Trois causes, par ordre de poids :

1. **Le coût de l'appel dépasse 5 µs au p99, pour toutes** : de 6,7 à 29 µs (A1 : 12,0 / 11,3 /
   6,8 µs à 60 / 120 / 1 000 Hz ; B1 : 12,8 / 11,8 / 6,9 ; C1 : 29,1 / 25,0 / 10,4). Plus le
   récepteur dort longtemps, plus l'appel coûte (le p50 de A1 va de 1,2 µs à 1 000 Hz à 2,7 µs à
   60 Hz) : c'est l'appel système qui signale le sémaphore. La partie B de `prep-frame-attente`
   retrouve la même chose : p99 de 5,0 µs pour `unpark` sur un conducteur endormi (5,7 µs si le
   réveilleur calcule), mais 0,7 µs si le conducteur est éveillé. Le seuil de 5 µs n'est tenu par
   aucun moyen sûr mesuré dans le cas du réveil d'un thread endormi.
2. **Cœurs saturés : tous échouent**, à 45–83 ms de p99 (limite : un pas, 8,33 ms), témoin compris.
   Le réveillé en `economy` est affamé par 12 threads de charge à priorité normale. Le banc ne dit
   pas ce que donnerait `standard` sur cœurs saturés (la série de contrôle n'a été jouée que sur cœurs
   libres).
3. **Latence p99 > 100 µs sur cœurs libres** sauf A1 à 120 et 1 000 Hz (86,9 et 37,9 µs) ; B1, C1 et
   C2 la manquent à 120 Hz, de 4 % (C1 : 104 µs) à 3 fois (B1 : 311 µs). A1 est la seule à tenir ses deux
   cadences hautes ; à 60 Hz elle a une queue de 9 ms en `economy`.

**Série de contrôle (réveillé en `standard`, publiée sans changer le verdict).** Elle ne tranche
pas en faveur de la classe : A1 à 60 Hz passe de 9 074 à 63,5 µs (la classe en est la cause pour
cette série) ; mais B1 est **moins bonne** en `standard` (681 / 1 772 / 777 µs contre 214 / 311 /
123), C1 passe de 104 à 659 µs à 120 Hz, C3 reste à 1,9 ms et 2,7 ms. Pas de conclusion générale
sur `link.thread_class`. **À confirmer au calme** : les p99 de 60 Hz et de B1 en `standard`, la
charge était de 78 à 1 070 % pendant ces séries.

**Contention à huit threads réveilleurs** (100 000 appels chacun) : A1 0,43 µs par appel en
moyenne (bloc de 32 appels : p99 31 µs) ; C2 0,51 µs ; C3 0,42 µs mais 713 795 appels refusés
(file pleine) ; C1 20,6 µs et 5 364 refus ; **B1 14,2 µs par appel, 33 fois A1** (p99 d'un bloc de
32 : 8,1 ms). Le design n'a qu'un réveilleur par frontière, donc ce point ne pèse pas sur lui ;
il compte si plusieurs workers de frame réveillent en même temps.

**Coût au repos (60 s).** A : 267 ns de CPU par seconde sans connexion, 200 ns avec deux, 3 puis 5
threads ; B : 217 et 200 ns, 2 threads ; C : 250 ns, 2 threads ; aucun changement de contexte
volontaire. Le témoin T coûte 2,14 ms par seconde, soit 0,21 % d'un cœur : jamais retenu.
**Les trois formes ont le même coût au repos, négligeable.** Allocation : 0 pour A1, B1, C1, C2 ;
C3 alloue.

### Ce que ces bancs ont changé dans le design (passe de cohérence du 2026-11-19)

Reportés par l'architecte dans `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` (§3.1, §3.1.1, §3.3.1, §3.12.2, §5, §6, §10, §11, §12,
§14), avec les deux autres bancs de cette demande :

- **forme B retenue** par la règle commune (bancs 1, 2, 4) ; relais gardé ;
- **pages MCP pré-sérialisées retenues** (banc 3 : parcours par curseur de `rmcp` à 20,01 ms au p99
  en stdio pour 20 ms, `plan_b_pre_serialized_pages: true`, et pages pré-sérialisées plus rapides
  au-delà du bruit dans les quatre cas lus) ;
- **`schemars` hors du moteur, justifié aussi par la compilation** (banc 4 (a) :
  `justified_by_the_build_too: true`, +3,33 s à froid et +35 % à l'incrémental sur la crate de
  50 types, au-delà du bruit) ;
- quatre questions au mainteneur (`007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §13, questions 7 à 10) : le budget du réveil
  manqué partout, la latence du réveil de B, les tampons de la socket de domaine Unix, la classe
  du point d'entrée.

### Ce qui reste à mesurer

- **Au calme, sur cette machine** : la queue de A (banc 2, 256 octets, un client, et le relais) et
  les p99 de 60 Hz du banc 1 ; le reste est de l'ordre de plusieurs fois le seuil.
- **Une série « cœurs saturés » avec le réveillé en `standard`** (banc 1), pour dire si la classe
  `economy` est seule en cause des 45 à 83 ms.
- **Ailleurs** : Windows (`prep-commandes-socket-windows`, TCP contre `uds_windows`), Linux (futex,
  `epoll`), Android, iOS, consoles : conçu sans être mesuré.
- **Les tampons de la socket de domaine Unix** (banc 2 (b), forme B, 64 Kio), ajoutés le 2026-11-19
  (DEC-223, point M3 de `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §13) : la même série avec le réglage `link.socket_buffer_bytes`
  à 0 (tampons du système), 64 Kio, 256 Kio et 1 Mio, posé par `SO_SNDBUF` et `SO_RCVBUF` des deux
  côtés ; TCP publié à côté. Règle : la valeur la plus rapide au-delà du bruit sur les médianes ;
  dans le bruit, 256 Kio (le défaut du design) reste.

## Préparation à la validation (DEC-223, 2026-11-19)

Le mainteneur valide les designs sans attendre leurs mesures (DEC-223). Dans `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §13,
« À trancher par la mesure », chaque point qui attendait un banc de cette demande a son défaut, son
banc et sa règle : M1 (coût du réveil : `mio::Waker`, budget absolu de 5 µs au p99, aujourd'hui
manqué), M2 (latence du réveil de B : B, budget absolu de 100 µs au p99, aujourd'hui manqué ; un
budget encore manqué au calme revient au mainteneur avec la mesure), M3 (tampons de la socket : 256 Kio), M4 (classe
du point d'entrée : `economy`), M5 (classement de `command.search`). Aucun lot n'attend ces mesures.
Aucun nouveau banc n'est lancé avant la validation ; `prep-commandes-recherche`, en cours, finit.

**Réponses de l'architecte aux six questions de `bench/prep-commandes-recherche/README.md`**
(détail dans `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §13) :

1. **Les résumés anglais** : gardés tels quels pour la partie d'avant la porte, avec la réserve que
   le banc publie déjà ; pas réécrits. Le verdict se lit après `commandes-L9` sur les vrais `summary`
   du registre.
2. **Le second jeu** : écrit par un agent neuf (ni la table, ni le classement, ni le premier jeu),
   committé sur une branche à lui (`lot/P1-recherche-second-jeu`) ; seule son empreinte entre dans
   `develop` avant l'écriture de la table ; la branche est fusionnée après le gel de la table.
3. **La table de synonymes** : écrite par un agent neuf, dans le lot `commandes-L10`, après la fusion
   de `commandes-L1` et le gel des deux jeux, d'après le seul catalogue réel.
4. **Le classement** : écrit dans `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §3.12.2 et §9.4 — BM25F (nom 2, `summary` 1,5,
   `details` 1, exemples 1), pluriel ramené au singulier, courte liste de mots écartés, table qui
   élargit la requête ; `k1` 1,2, `b` 0,75. Chacun est un réglage, jugé contre son autre option sur
   le second jeu après `commandes-L9` (rangs déterministes : l'option qui place plus d'intentions
   dans les trois premiers l'emporte, l'égalité garde le défaut). Le banc n'a pas à changer pour la
   partie d'avant la porte, qui publie BM25 seul et ne tranche rien.
5. **Le catalogue réel** : `project.validate` en est (commande de l'outil `t3dd`, DEC-188) ; les
   `dev.*` n'en sont pas pour le verdict (outillage du dépôt du moteur, absent d'un projet de jeu),
   une lecture avec elles peut se publier à part.
6. **Le classement de référence** écrit par l'auteur des intentions : accepté avant la porte ; le
   classement jugé est `command.search`, écrit par un autre agent.

Le fait que le banc a fait changer : sa grammaire synthétique prend `vegetation`, et les domaines
réservés de `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §9.3 sous leur forme courte ; le design le dit désormais au §9.3.

## Demande de bancs préparatoires — design `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` (P1)

Auteur : l'architecte de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, le 2026-11-17 (mise à jour à la quatrième
passe du design ; le 2026-11-18, après la mesure de `prep-memoire` : version de Rust fixée par
DEC-118 et suite demandée, en fin de page). Versée à `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md`. Pour l'agent de
mesures (rôle `mesures`, modèle `opus` pour écrire le banc). Chaque question ci-dessous
tranche un choix du design, qui reprend sa règle en une phrase (§12 de `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, table
« Chaque choix qu'un banc tranche »). Règles : `docs/regles/03-techniques-de-pointe/00-sommaire.md`
(« Mesurer avant la porte »), `docs/regles/05-criteres-chiffres.md`, `bench/README.md`,
`docs/regles/gabarits/banc.md`.

**Lecture selon DEC-130 (2026-11-18).** Plus aucun seuil relatif ne protège l'option en
place : entre deux options mesurées, celle qui est plus rapide au-delà du bruit de DEC-103 est
prise, quelle que soit la taille du gain ; un écart dans le bruit garde l'option en place et se
remesure ; quand chacune gagne sur un point, on cherche à combiner avant de choisir. Les
règles ci-dessous qui disaient « au moins 10 % », « à 10 % près », « au moins 20 % » ou « au
moins 2 fois » (Q-M4, Q-A2, Q-B1, Q-C1, Q-C2, Q-D1, Q-G1 ; Q-M1 se lisait déjà hors du
bruit, DEC-122) se lisent ainsi : depuis la passe de cohérence du 2026-11-19, chacune est **écrite**
selon DEC-130, et son seuil d'origine n'y est plus cité que comme retiré. Les budgets absolus
ne changent pas : 90 % rendus (Q-A3, Q-A3 bis), 90 % et 10 % de Q-A4, 100 µs par lecture
(Q-D2). Aucun verdict déjà rendu ne change (`001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §12). Les questions 10 à 12 de `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`
sont répondues (DEC-129) : la suite, en fin de page, en tient compte.

Deux bancs préparatoires, indépendants, lancés l'un après l'autre (un seul banc à la fois) ;
depuis la seconde passe du design (2026-11-18), un troisième et trois compléments, décrits en fin
de page (« Seconde passe ») :

| Banc proposé | Tranche | Priorité |
|--------------|---------|:---:|
| `bench/prep-maths/` | ce qu'il y a sous `t3dd_math` (glam, la bibliothèque de maths de Trillion3D) et la place du SIMD portable (`wide`) ; **seconde passe** : complément B5, `fearless_simd` face à `wide` | 1 |
| `bench/prep-memoire/` | allocateur global, arènes de tâche, pools, horloge, lecture de la pression, allocateur de comptage, tables, journal : ce que le Rust sûr et les bibliothèques éprouvées coûtent ; **seconde passe** : compléments B1 (mimalloc récent) et B3 (gros blocs directs) | 1 (parties A, B, C, G), 2 (D, E, F) |
| `bench/prep-temps-rationnel/` (**seconde passe**, neuf) | coût de la cadence rationnelle, dérive sur 24 h, aller-retour du code temporel (DEC-181) | 1 |

Seul macOS est mesuré (machine de mesure) : les lectures de la machine sous Linux et
Windows que le design conçoit ne sont pas dans ces bancs.

## Parties du document

Le texte de ce document est rangé en parties (texte intact, rien de retiré) ; ce fichier garde le titre, l'en-tête et la table des parties, une ligne chacune.

| Partie | Lignes | Contenu |
|---|---|---|
| [01-contraintes-communes.md](004-bancs-preparatoires-du-2026-11-18.md) | 295 | Contraintes communes … Complément 2 — Q-A3 bis : ce que rend une purge provoquée, et ce qu'elle coûte (question 11) |
| [02-seconde-passe-2026-11-18-un-banc-neu.md](004-bancs-preparatoires-du-2026-11-18.md) | 231 | Seconde passe (2026-11-18) : un banc neuf et trois compléments … Questions ouvertes de la seconde passe (001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md) |

## Demande de bancs préparatoires — design `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` (P1) — partie 1/2
Index : [core.md](004-bancs-preparatoires-du-2026-11-18.md)

## Contraintes communes

- **Aucune logique du moteur, aucun `unsafe`, aucun nom d'un autre produit.** Seuls des appels aux
  bibliothèques candidates et à la plateforme. Là où une candidate n'offre pas la boucle
  telle quelle, le banc écrit la **boucle de référence la plus courte** avec les opérations
  de la candidate (une dizaine de lignes, nommée `reference_*`), la même pour toutes les
  candidates ; les **témoins** en Rust sûr demandés plus bas sont dans ce cas. Si l'agent
  juge qu'un témoin dépasse « boucle de référence », il le retire et le dit.
- **Compilateur : Rust 1.100.0**, celui que fixe `rust-toolchain.toml` (DEC-118, qui remplace
  1.99.1) ; la version lue est écrite dans le résultat. `prep-maths` a été mesuré en 1.99.1,
  avant DEC-118 (`bench/resultats/P1/prep-maths.json`) ; sa rotation et `prep-memoire`, en
  1.100.0.
- **Profil `release` du workspace** (`lto = "fat"`, `codegen-units = 1`, `panic = "abort"`,
  `opt-level = 3`), **sans instrumentation** (DEC-094). Niveau de CPU : `apple-m2` pour
  toutes les mesures ; le banc maths refait ses mesures f32 à `apple-m1` (plancher,
  T-BUILD-2), pour information.
- **Machine au repos**, secteur, mode haute performance, état thermique relevé avant et
  après (`08-machine-de-reference.md`). P0 a montré un bruit fort quand la machine n'était
  pas au repos : la commande du banc attend une machine calme comme
  `bench/temps-de-build/measure.sh`.
- **Statistique** : médiane d'au moins 10 échantillons après échauffement, avec l'écart
  interquartile ; jamais le meilleur essai. Un écart entre deux candidates ne se lit que
  s'il dépasse **deux fois le plus grand écart interquartile** des deux ; sinon le résultat
  dit « dans le bruit ».
- **Cadre de mesure** : `criterion` 0.8.2 (`default-features = false`) ou `divan` 0.1.21,
  au choix de l'agent (licences contrôlées : toutes dans la liste blanche) ; `divan`
  compte aussi les allocations par banc, ce qui sert la partie B.
- **Où vit le banc.** Chaque banc est un projet Cargo autonome sous `bench/<nom>/`, **exclu
  du workspace** du moteur (son propre `[workspace]`), pour que ses dépendances n'entrent
  ni dans `Cargo.lock` ni dans le contrôle des crates du moteur. Il passe tout de même
  `cargo deny check licenses bans sources` avec le `deny.toml` du dépôt (fait par
  l'architecte le 2026-11-17 sur toutes les candidates ci-dessous, `cargo-deny` 0.21.0 :
  **licenses ok**).
- **Sortie** : un JSON par banc dans `bench/resultats/P1/prep-maths.json` et
  `bench/resultats/P1/prep-memoire.json` (machine, OS, commit, commande, date, versions
  résolues des candidates, options, paramètres, métriques), et la fiche `README.md`.

## Banc 1 — `bench/prep-maths/`

### Candidates

| Candidate | Version | Options | Remarque |
|-----------|---------|---------|----------|
| `glam` | 0.34.3 | `default-features = false`, `features = ["std", "f64"]` | lu dans son source le 2026-11-17 : voie NEON pour `Vec3A`, `Vec4`, `Mat2`, `Mat4`, `Quat` en `f32` sur `aarch64` (`src/f32/neon/`), aucune instruction FMA dans le produit de `Mat4` ; les types `f64` (`DVec3`, `DMat4`, `DAffine3`, `DQuat`) sont scalaires |
| `glam` scalaire | 0.34.3 | idem + `scalar-math` | **construit à part** (les features s'unifient) : mesure ce que la voie NEON de glam apporte |
| bibliothèque de maths de Trillion3D | `trillion3d-math` 0.1.0, commit `4daee7ff4c` du dépôt `Trillion3D-Motor` (`packages/math/rust`) | aucune feature | **lecture seule**. Dépendance par chemin **relatif** vers le dépôt voisin (le fichier local des chemins des dépôts voisins, ignoré par git, donne la racine ; aucun chemin personnel dans le dépôt). Sa licence déclarée (`PolyForm-Noncommercial-1.0.0`) n'est pas dans la liste blanche : elle n'entre que dans ce projet de banc exclu du workspace, jamais dans le moteur ; la fiche le dit. Calcul scalaire, surtout `f64`, résultats identiques au bit près à ceux du moteur web. |
| `wide` | 1.7.1 | `default-features = false`, `features = ["std"]` | SIMD portable ; sur `aarch64`, `f32x4` et `f64x2` sont des registres NEON, `f32x8` et `f64x4` deux registres |
| `ultraviolet` | 0.10.0 | `features = ["f64"]` | types SoA bâtis sur `wide` (`Vec3x4`, `Vec3x8`, `DVec3x2`…) ; il tire `wide` 0.7.33, une autre version : noter le doublon |

### Boucles à mesurer

Chaque boucle traite **N éléments**, N ∈ {16, 1 024, 65 536, 1 048 576} (16 : coût d'appel ;
1 024 : tient dans le cache L1 de données de 128 Kio d'un cœur performance ; 65 536 : dans
le L2 de 16 Mio ; 1 048 576 : au-delà, bande passante mémoire). Données pseudo-aléatoires à
graine fixe, mêmes entrées pour toutes les candidates, matrices affines bien conditionnées,
quaternions normés. Un seul thread, sur un cœur performance (classe de qualité de service
« interactive pour l'utilisateur » si le cadre le permet sans `unsafe` ; sinon le dire).
Métrique : nanosecondes par élément.

| # | Boucle | f32 | f64 | Forme glam | Forme Trillion3D | Forme SoA |
|---|--------|:---:|:---:|------------|------------------|-----------|
| M1 | transformer N points par une même matrice affine | oui | oui | `Affine3A::transform_point3a` ; `Mat4::transform_point3` ; `DAffine3::transform_point3` | `matrix::transform_point` (f64), `transform_point_f32` | `wide` `f32x4`/`f32x8` et `f64x2`/`f64x4` ; `ultraviolet` `Vec3x8` |
| M2 | produit de N paires de matrices 4×4 (monde = parent × local) | oui | oui | `Mat4 * Mat4` ; `Affine3A * Affine3A` ; `DMat4 * DMat4` | `multiply_matrix4_batch` (f64), `multiply_matrix4::<f32>` | — |
| M3 | composer N matrices depuis translation, rotation, échelle | oui | oui | `Affine3A::from_scale_rotation_translation`, `DAffine3::…` | `compose_trs` (f64) | — |
| M4 | tourner N vecteurs par N quaternions ; interpoler N paires par slerp (t aléatoire) | oui | oui | `Quat * Vec3A`, `Quat::slerp`, `DQuat::…` | `quaternion::rotate`, `slerp_arc` + `slerp_weights` | `ultraviolet` `Rotor3x8` pour la rotation, pour information |
| M5 | transformer N boîtes englobantes alignées sur les axes par N matrices | oui | oui | boucle de référence avec `Vec3A`/`Mat3A` (méthode des valeurs absolues) | `box_transform_batch` (f64) | `wide` `f32x4` |
| M6 | N tests rayon contre boîte (méthode des dalles), réussite et échec mélangés | oui | oui | boucle de référence avec `Vec3A` | `ray_box::ray_aabb` | `wide` `f32x4` (4 boîtes par rayon) |
| M7 | N sphères contre les 6 plans d'un frustum (cull CPU) | oui | non | boucle de référence avec `Vec4::dot` | `vecn::dot` | `wide` `f32x4`/`f32x8` en SoA ; `ultraviolet` |
| M8 | normaliser N vecteurs | oui | oui | `Vec3A::normalize`, `DVec3::normalize` | `vec3::normalize` (f64) | `wide` |
| M9 | N positions du monde en `f64` ramenées en `f32` relatives à la caméra (D12) | — | oui → f32 | `(DVec3 - DVec3).as_vec3()` | `vecn::sub` puis conversion | `wide` `f64x4` → `f32x4` |
| M10 | interpoler N transformations (lerp de la translation, slerp de la rotation, lerp de l'échelle) puis composer la matrice (T-CPU-6) | oui | oui | `Vec3A::lerp`, `Quat::slerp`, `Affine3A::from_…` | `vecn::lerp`, `slerp_*`, `compose_trs` | — |
| M11 | inverser N matrices affines | oui | oui | `Affine3A::inverse`, `DAffine3::inverse` | décomposition de `matrix::linear` si elle offre l'inverse ; sinon « sans objet » | — |

### Exactitude (aussi importante que la vitesse)

Pour chaque boucle en `f64` où glam et Trillion3D calculent la même chose : la part des
résultats **identiques au bit près** à ceux de Trillion3D (référence : le moteur web) et
l'écart maximal en ULP. Pour chaque boucle `f32` de glam : l'erreur relative maximale face
au résultat `f64` de Trillion3D arrondi en `f32`. Pour les formes SoA : la même chose face
à leur forme scalaire.

### Ce que chaque mesure tranche, et la règle qui décidera

| Question | Comparaison | Règle de décision (écrite dans le design, `[à mesurer : banc préparatoire prep-maths]`) |
|----------|-------------|-------------------------------|
| Q-M1 : sous `t3dd_math`, pour les boucles chaudes du natif, glam ou Trillion3D ? | glam f32 et f64 face à Trillion3D, M1 à M11, N = 1 024 et 65 536 | une famille de boucles prend la forme la plus rapide **hors du bruit** (DEC-122, DEC-103), des deux côtés : glam s'il est plus rapide hors du bruit ; si c'est Trillion3D, hors du bruit, sa méthode est **réécrite** dans `t3dd_math`, sous nos noms et sur nos types (DEC-122), jamais versée ni prise en dépendance ; dans le bruit : glam (dépendance imposée, types `f32` SIMD) |
| Q-M2 : là où l'identité des résultats avec le web compte (préparation des assets, export), Trillion3D est-il indispensable ? | part de résultats identiques au bit près, glam `f64` face à Trillion3D | si glam `f64` donne **100 %** de résultats identiques sur une boucle, Trillion3D n'y est pas indispensable ; sinon Trillion3D reste la voie « exacte » de cette boucle, quelle que soit sa vitesse |
| Q-M3 : faut-il une voie SoA vectorisée par `wide` dans `t3dd_math` (T-CPU-2) ? | SoA `wide` face à glam AoS, M1, M5, M6, M7, M9, N ≥ 1 024 | une API de lots SoA entre dans `t3dd_math` pour une boucle dès qu'elle est plus rapide que glam AoS **hors du bruit** (DEC-123, qui remplace le seuil de 1,5 fois) ; sinon les lots s'écrivent en glam AoS. La rotation d'une série de vecteurs (M4-rotate) reçoit une forme SoA `wide`, mesurée à part (DEC-123) |
| Q-M4 : `ultraviolet` plutôt que `wide` écrit à la main dans `t3dd_math` ? | ultraviolet face à `wide` direct, mêmes boucles | ultraviolet n'entre que s'il est **plus rapide que `wide` direct au-delà du bruit** (DEC-103, DEC-130), quelle que soit la taille du gain ; dans le bruit, `wide` direct reste (une dépendance de moins). Le seuil d'origine (au moins 10 %) est retiré. Mesuré : il ne l'est nulle part, verdict inchangé |
| Q-M5 : que vaut la voie NEON de glam ? | glam face à glam `scalar-math` | information : si l'écart est dans le bruit, le levier est la disposition SoA (Q-M3), pas glam |
| Q-M6 : le niveau `apple-m2` change-t-il les maths ? | M1 à M11 f32 à `apple-m1` et `apple-m2` | information pour T-BUILD-2 et P7 (DEC-096) |

## Banc 2 — `bench/prep-memoire/`

### Partie A — allocateur global (priorité 1)

| Candidate | Version | Options |
|-----------|---------|---------|
| allocateur du système (macOS 27) | — | aucune ; relever quelle implémentation le système donne au processus si une lecture sans `unsafe` le permet, sinon le dire |
| `mimalloc` (bibliothèque mimalloc 3.3.2 embarquée) | 0.1.52 | `default-features = false` (la version 3 est le défaut de cette crate) ; `extended` seulement pour lire `stats_json()` |
| `mimalloc` version 2 (2.3.2 embarquée) | 0.1.52 | `features = ["v2"]` |
| `snmalloc-rs` (référence) | 0.7.6 | défaut |
| `tikv-jemallocator` (référence) | 0.7.0 | défaut |

Charges (chacune à 1, 4, 8 et 12 threads indépendants, sauf mention) :

| # | Charge | Mesure |
|---|--------|--------|
| A1 | petites allocations du même thread : tailles 16, 64, 256, 1 024 octets ; lots de 1 000 allocations puis libérations, en ordre inverse et dans l'ordre | ns par paire allocation + libération |
| A2 | libération par un autre thread : un producteur alloue, un consommateur libère, passage par `crossbeam-queue` 0.3.14 `ArrayQueue` bornée ; 1→1 et 4→4 | ns par paire (EX-3) |
| A3 | grandes allocations de « frame » : un `Vec<u8>` qui croît par ajouts jusqu'à 256 Kio, 4 Mio et 64 Mio puis est libéré, 1 000 cycles ; et une allocation qui alterne 120 Kio et 136 Kio à chaque cycle (autour du seuil de 128 Kio, `MEM-R11`) | µs par cycle, empreinte mémoire |
| A4 | même charge que A3 mais en gardant la capacité (`clear()`) : le témoin « rien ne se rend » | µs par cycle |
| A5 | retour de la mémoire au système : allouer 1 Gio en blocs de 64 Kio, tout libérer, puis relever à 0, 10, 100 ms, 1 s et 5 s **deux** grandeurs : l'empreinte physique (`phys_footprint`, celle que montre le Moniteur d'activité ; par `libproc` 0.15.0 (MIT) `pidrusage`, ou à défaut par la commande `/usr/bin/footprint` du système) et la mémoire résidente (`memory-stats` 1.2.0, qui lit `resident_size`). Les deux diffèrent quand la mémoire est rendue en « réutilisable » (CL-3) : c'est ce que le design doit savoir | Mio rendus au système en fonction du temps, par grandeur |
| A6 | démarrage : coût de la première allocation, empreinte d'un programme qui n'alloue presque rien | µs, Mio |

| Question | Règle de décision |
|----------|-------------------|
| Q-A1 : mimalloc (imposé) reste-t-il le défaut ? | mimalloc reste, sauf si l'allocateur du système est **dans le bruit ou plus rapide** sur A1 à A3 à 8 threads **et** rend la mémoire au moins aussi vite (A5) : la question remonte alors au mainteneur (écart à la stack, chiffres à l'appui ; on gagnerait un script de build C en moins) |
| Q-A2 : version 3 ou version 2 de mimalloc ? | la 3 (défaut de la crate), sauf si la 2 gagne **au-delà du bruit en moyenne** sur A1 et A2 à 8 threads (règle de combinaison du complément 1, DEC-130) sans rendre la mémoire moins vite ; lue sur la mesure au calme (DEC-129). Le seuil d'origine (au moins 10 %) est retiré |
| Q-A3 : faut-il forcer le retour au système par un appel à mimalloc (donc une crate-frontière) ? | non si mimalloc 3 rend **au moins 90 %** de la mémoire libérée dans son délai de purge par défaut (1 s, lu dans `options.c` de la version embarquée) ; sinon la demande remonte au mainteneur |
| Q-A4 : la mémoire rendue en « réutilisable » (défaut de mimalloc) suffit-elle, ou faut-il la rendre fermement (`Q-6`) ? Mesure : A5, mimalloc 3, mode `active`, 5 s après la libération : l'empreinte rendue F et le résident rendu R (déjà relevés), et la mémoire que macOS tient pour **reprenable** dans le processus (total de la colonne `Reclaimable` de `/usr/bin/footprint`), relevée avant l'allocation et 5 s après la libération | Sur macOS, mimalloc rend la mémoire par `madvise(MADV_FREE_REUSABLE)` (source de mimalloc 3, `src/prim/unix/prim.c`, `_mi_prim_decommit`, commentaire « immediate rss accounting », option `purge_decommits` à 1 par défaut, `src/options.c` ; lue dans `libmimalloc-sys` 0.1.49, la version que `mimalloc` 0.1.52 résout, d'après le verrou du banc) ; que cela sorte la mémoire de l'empreinte (ce que le système compte au processus : limites, Moniteur d'activité, pression) sans la sortir du résident est **attendu, à confirmer par A5** : R proche de zéro n'est alors pas un défaut. Soit G = F − R, ce qui a quitté l'empreinte en restant résident. « Réutilisable » reste si la hausse de `Reclaimable` entre les deux relevés couvre **au moins 90 %** de G : le système reprend cette mémoire sans l'écrire ni la compresser. Sinon, la question d'une crate-frontière (ou de l'option de mimalloc) qui rend fermement remonte au mainteneur. Si G est sous 10 % de la mémoire libérée, il n'y a rien de « réutilisable » à juger : la règle est sans objet et le résultat le dit (ce qui n'a pas quitté l'empreinte relève de Q-A3). Le mode `idle` est publié pour information |

### Partie B — arènes de tâche (priorité 1)

| Candidate | Version | Options |
|-----------|---------|---------|
| `bumpalo` (imposée) | 3.20.4 | `features = ["collections"]` |
| `bumpalo-herd` (arènas par thread, durée de vie partagée) | 0.1.3 | défaut ; lu dans son source : `Herd::get` prend un `Mutex` de la bibliothèque standard, une fois par membre |
| `bump-scope` (portées et arènas par thread) | 2.4.1 | défaut ; `BumpPool` (lu dans `src/bump_pool.rs` : `Mutex` à la prise d'une arène) |
| `blink-alloc` | 0.4.0 | `features = ["sync"]` (`SyncBlinkAlloc` partagée, `LocalBlinkAlloc` par thread) |
| témoin « tas » | — | une `Box` par objet, sur mimalloc 3 |
| témoin « capacité gardée » | — | un `Vec<T>` typé par thread, `clear()` à chaque frame |

Charge : une frame alloue K objets de S octets (K ∈ {1 000, 100 000} ; S ∈ {16, 64, 256}),
plus 16 tranches de 1 à 4 Kio et une tranche de 1 Mio, puis remise à zéro ; 1 000 frames ;
1, 4 et 8 threads, chacun avec sa part d'arène. Mesures : ns par allocation ; coût de la
remise à zéro ; **nombre d'allocations du tas global par frame après échauffement**
(compté par `cap` 0.1.2 avec `stats`, ou par `divan`) ; mémoire gardée après la remise à
zéro.

| Question | Règle de décision |
|----------|-------------------|
| Q-B1 : bumpalo (imposée) suffit-elle pour l'arène d'un thread ? | oui, sauf si une autre est **plus rapide au-delà du bruit** par allocation (DEC-130) **et** n'alloue rien dans le tas global en régime établi. Le seuil d'origine (au moins 20 %) est retiré. Mesuré : aucune ne l'est, sur aucune grandeur : verdict inchangé |
| Q-B2 : que coûtent les arènes partagées entre threads (`bumpalo-herd`, `bump-scope`, `blink-alloc`), que le design n'offre pas (le partage entre tâches d'une étape passe par un tampon possédé) ? | information, aucun choix : le dossier garde leur coût face à l'arène possédée par la boucle du worker |
| Q-B3 : une arène fait-elle mieux que le témoin « capacité gardée » ? | information, aucun choix : le design garde les deux formes (arène de tâche, tampon typé gardé) |

### Partie C — pools à handles générationnels (priorité 1)

| Candidate | Version | Options |
|-----------|---------|---------|
| `slotmap` | 1.1.1 | défaut ; `SlotMap` et `DenseSlotMap` |
| `slab` (sans générations, référence de vitesse) | 0.4.12 | défaut |
| `thunderdome` | 0.6.1 | défaut |
| témoin en Rust sûr | — | `Vec<Emplacement>` où un emplacement est `enum { Libre { suivant: u32 }, Pris(T) }` avec un `u32` de génération à côté, liste libre ; une quarantaine de lignes, aucun `unsafe` |
| témoin en Rust sûr **par blocs** (ajout de la seconde passe) | — | le même emplacement, rangé dans des blocs de taille fixe (une puissance de deux d'emplacements, bloc de 64 Kio par défaut), table des blocs réservée à la création : le bloc par décalage, l'emplacement par masque ; grandir = allouer un bloc, sans déplacer |

Opérations, T de 16, 64 et 256 octets, N ∈ {1 024, 65 536, 1 048 576} : insérer N ; lire par
handle valide dans un ordre aléatoire ; lire par handle périmé ; retirer la moitié au
hasard ; parcourir tous les vivants ; réinsérer (réutilisation des emplacements).

| Question | Règle de décision |
|----------|-------------------|
| Q-C1 : le pool générationnel de `t3dd_alloc` s'écrit-il chez nous en Rust sûr, ou enveloppe-t-il `slotmap` ? | tranchée par DEC-129, écrite selon DEC-130 : **chez nous** ; chaque opération où `slotmap` est plus rapide au-delà du bruit se corrige, en reprenant au besoin son idée ; `bench/pool`, lot L9 de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, vérifie qu'il n'en reste aucune. La règle d'origine (« à 10 % près » de `slotmap`) est retirée |
| Q-C2 : le pool par blocs coûte-t-il à la lecture et au parcours face au témoin à plat ? Et que coûte une croissance (à plat : réallocation et déplacement ; par blocs : un bloc), mesurée en µs **au moment où elle arrive** ? | la forme la plus rapide au-delà du bruit sur chaque opération (DEC-130) ; quand chaque forme gagne sur un point, on combine ; on publie aussi le pire temps d'une insertion qui fait grandir, pour les deux formes (D15). Mesuré : la forme à plat gagne en lecture et en parcours, les blocs à la croissance ; combinaison : blocs par défaut, forme à plat au choix par pool. La règle d'origine (« à 10 % près ») est retirée ; même résultat |

### Partie D — horloge (priorité 2)

`std::time::Instant::now()` face à `quanta` 0.13.0 (`default-features = false`) `Instant::now()` :
ns par appel, monotonie sur 10⁸ appels répartis sur 8 threads.

| Question | Règle |
|----------|-------|
| Q-D1 : quelle source de temps sous `t3dd_base` ? | `std` sauf si `quanta` est **moins cher au-delà du bruit** par appel (DEC-130), monotone, sans thread de fond. Le seuil d'origine (au moins 2 fois) est retiré. Mesuré : 13,4 fois moins cher, `quanta` : verdict inchangé |
| Q-D2 : que coûte une lecture de `kern.memorystatus_vm_pressure_level` par `sysctl` 0.7.1 (`Ctl::new` une fois, puis `value()`), en µs et en allocations par lecture ? | le défaut de `memory.pressure.poll_interval_ms` reste à 1 s si une lecture coûte **moins de 100 µs** ; sinon il devient l'intervalle qui ramène la lecture à 0,01 % d'un cœur ; les allocations par lecture sont publiées (la lecture tourne hors de la frame) |

### Partie E — allocateur de comptage pour C-2 (priorité 2)

`cap` 0.1.2 (`stats`) autour de mimalloc 3, `stats_alloc` 0.1.10 (`INSTRUMENTED_SYSTEM`,
seul constructeur `const` en stable), `allocation-counter` 0.8.1 (compte **par thread et
par portée** ; déclare lui-même l'allocateur global : binaire de banc à part ; ajout de la
seconde passe), et l'allocateur seul : surcoût par paire
allocation + libération à 1 et 8 threads ; et **exactitude** : N allocations connues
→ le compteur avance de N (`stats_alloc`) ou de leurs octets (`cap`), réallocations
comprises.

| Question | Règle |
|----------|-------|
| Q-E1 : quelle bibliothèque compte les allocations de **tout le processus** dans le test global de C-2 ? | celle qui compte juste ; à exactitude égale, celle qui enveloppe mimalloc (le test voit l'allocateur livré) |
| Q-E2 : `allocation-counter` compte-t-il juste **par thread**, y compris quand d'autres threads allouent en même temps (essai de l'architecte : oui sur un cas), et que coûte-t-il par allocation à 1 et 8 threads ? | il sert le test par thread de C-2 et le test de frontière de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` s'il compte juste ; son coût est publié, sans seuil (test seulement) |

### Partie F — tables de hachage (priorité 2)

`hashbrown` 0.17.1 (hachage par défaut `foldhash`), `std::collections::HashMap`
(SipHash), `hashbrown` avec `rustc-hash` 2.1.3 : recherche réussie et ratée, insertion,
clés `u64` et clés de 32 octets, N ∈ {1 024, 1 048 576}.

| Question | Règle |
|----------|-------|
| Q-F1 : quel hachage par défaut pour les tables du socle ? | le plus rapide hors du bruit sur la recherche ; à égalité, `foldhash` (défaut de hashbrown, aucune dépendance de plus) |

### Partie G — anneau par thread ou file partagée (priorité 1, ajout de la seconde passe)

Pour le journal du moteur (`001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.5) : des enregistrements de 128 octets (la taille de son format) écrits par
1, 4, 8 et 12 threads simultanés (les 8 cœurs performance, puis les 12), pendant 1 s, et lus
par un seul thread.

| Candidate | Version | Forme |
|-----------|---------|-------|
| `rtrb` | 0.4.1 (MIT OR Apache-2.0, licences contrôlées) | un anneau à un producteur et un consommateur **par thread écrivain** ; le lecteur parcourt les anneaux |
| `crossbeam-queue` | 0.3.14 | **une seule** `ArrayQueue` partagée par tous les écrivains ; pleine : `force_push` (écrase le plus ancien) |

Mesures : ns par écriture (médiane et 99e centile), à chaque nombre d'écrivains ; débit du
lecteur ; pertes.

| Question | Règle |
|----------|-------|
| Q-G1 : un anneau par thread, ou une file partagée ? | l'anneau par thread, sauf si la file partagée est **plus rapide au-delà du bruit** par écriture à 8 et à 12 écrivains (DEC-130). La règle d'origine (« à 10 % près », qui aurait pris la file partagée pour sa simplicité) est retirée. Mesuré dans le bruit : l'anneau reste et `bench/journal` remesure |

## Ce que l'architecte attend en retour

Pour chaque question Q-…, la réponse que donne la règle, avec les chiffres (médiane,
écart interquartile, N, type, threads) et le chemin du résultat JSON. Le design
`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` porte chaque question marquée `[à mesurer : banc préparatoire
prep-maths, Q-…]` ou `[à mesurer : banc préparatoire prep-memoire, Q-…]` ; un amendement
du design, ou la passe qui suit la mesure avant la porte, y reporte les réponses.

Reporté : `prep-maths` (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/007-core-t3dd-math-ce-dont-le-moteur-a-b.md` §3.11.3) ; `prep-memoire` le 2026-11-18 (`001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §12,
« Résultats de `prep-memoire` »).

## Suite de la mesure du 2026-11-18

Résultat mesuré : `bench/resultats/P1/prep-memoire.json`, commit `4979a19`, Rust 1.100.0,
machine de mesure **pas au repos** (DEC-103). Deux constats demandent une suite :
mimalloc 3 n'a rien rendu du Gio libéré en 5 s (Q-A3 : 0 % pour 90 %), et la comparaison des
deux versions de mimalloc (Q-A2) n'a pas pu se lire sur A2 (dans le bruit partout). Le
mainteneur a retenu les options qui demandent les deux compléments ci-dessous (questions 10 (a)
et 11 (a) de `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §13, **DEC-129**, 2026-11-18) : **ils sont à mesurer**. Même banc (`bench/prep-memoire`), mêmes contraintes
communes, et cette fois une machine au repos (`machine_at_rest: true`) ; un seul banc à la fois.

### Complément 1 — Q-A2 sur machine calme (question 10, option (a))

| Charge | Paramètres |
|--------|------------|
| A1 | mimalloc 3 et mimalloc 2 seuls ; tailles 16, 64, 256, 512, 1 024 et 4 096 octets ; lots de 100, 1 000 et 10 000 allocations (`T3DD_PREP_MEMOIRE_A1_BATCH`) ; 1, 4, 8 et 12 threads |
| A2 | mimalloc 3 et mimalloc 2 ; 1→1 et 4→4 ; mêmes tailles |

Règle : celle de Q-A2, lue avec DEC-130 (plus de seuil de 10 %) et sur cette seule mesure
(DEC-129), avec **la façon de combiner des résultats mêlés, écrite avant la mesure** (la
première mesure a montré la 2 cinq fois plus rapide à 1 Kio et la 3 devant à 16 et 64
octets) : à 8 threads, pour chacun des huit cas de A1 de la question (16, 64, 256 et
1 024 octets, deux ordres de libération) et des quatre cas de A2 (4→4), le rapport des
médianes, temps de la 2 sur temps de la 3, s'il est hors du bruit, et 1 s'il est dans le bruit
(DEC-103). **La 2 remplace la 3 dès que la moyenne géométrique des douze rapports est sous
1** (elle gagne au-delà du bruit en moyenne, quelle que soit la taille du gain), sans rendre la
mémoire moins vite (A5) ; à 1 exactement (tout dans le bruit), la 3 reste et se remesure ;
au-dessus de 1, la 3 reste. Combiner les deux versions, comme DEC-130 le demande quand chacune
gagne sur un point, n'est pas possible : un processus n'a qu'un allocateur global, d'où la
moyenne. Les tailles comptent à égalité (supposition : la répartition des tailles que le moteur
demande n'est pas connue). Pour mémoire, cette règle aurait donné 0,76 sur la mesure chargée
du 2026-11-18 ; elle ne se lit que sur la mesure au calme. Les tailles 512 et 4 096 octets, les autres
nombres de threads et la taille des lots sont publiés pour information : ils disent si
l'écart de la version 3 suit le passage d'une page, comme la fiche du banc le suppose.

### Complément 2 — Q-A3 bis : ce que rend une purge provoquée, et ce qu'elle coûte (question 11)

A5, mimalloc 3, des modes de plus que `idle` et `active`, 10 processus neufs chacun. Les deux
voies sans `unsafe` ni dépendance nouvelle, que le mainteneur a retenues (option (a) de la
question 11, DEC-129) :

| Mode | Ce qui change |
|------|---------------|
| `purge-zero` | le processus est lancé par la commande du banc avec `MIMALLOC_PURGE_DELAY=0` (mimalloc purge alors à chaque page libérée : « purge directly », `mi_arena_schedule_purge` dans `arena.c` de la version embarquée). C'est une exception voulue à la liste des variables refusées : la commande la pose elle-même pour ce seul mode et l'écrit dans le résultat ; elle refuse toujours une variable `MIMALLOC_*` venue de l'environnement de l'appelant. **A3 et A4 tournent aussi dans ce mode**, face au délai par défaut : c'est le coût de la voie (snmalloc, qui rend à chaque libération, est 2,3 à 2,8 fois plus lent sur A3 à 64 Mio) |
| `nudge` | le processus en activité comme `active` ; à 1 100 ms après la libération (au-delà du délai de purge de 1 s), il alloue puis libère un bloc de 64 Mio, bien au-delà des classes de taille de mimalloc, pour qu'il prenne et rende ses propres pages ; puis les relevés habituels. Les deux valeurs sont des réglages du banc, avec ces défauts |

Pas maintenant : seulement si les deux échouent, que la question 11 revient et qu'elle retient
alors (b) ou (c), et après vérification de `brk_alloc`
(licences de toute sa chaîne, options de `mimalloc` qu'elle active, `cargo deny check licenses
bans sources` avec le `deny.toml` du dépôt, ancienneté ; aujourd'hui elle n'est lue que sur
docs.rs, déclarée MIT, publiée le 2026-10-30) :

| Mode | Ce qui change |
|------|---------------|
| `collect` | un appel à `brk_alloc::collect()` (qui appelle `mi_collect(true)` ; l'`unsafe` reste dans la bibliothèque, comme pour `mimalloc`) après la libération, puis les relevés habituels |

Relevés : ceux de A5 (empreinte, résident, à 0, 10, 100 ms, 1 s, 1,5 s et 5 s ; `Reclaimable`,
`Dirty` et `(Swapped)` avant l'allocation et au dernier instant), plus la durée du coup de
pouce et de l'appel `collect()`.

| Question | Règle |
|----------|-------|
| Q-A3 bis : la purge provoquée rend-elle la mémoire ? | une voie convient si elle rend **au moins 90 %** de la mémoire libérée en empreinte **à 1,5 s** ; et « réutilisable » se vérifie comme Q-A4 : la hausse de `Reclaimable` couvre au moins 90 % de ce qui a quitté l'empreinte en restant résident (ce qui confirme ou non la lecture de `Q-6` faite sur snmalloc) ; pour `purge-zero`, en plus, A3 et A4 ne sont pas plus lents hors du bruit qu'avec le délai par défaut (« sans ralentir le reste », DEC-129 ; DEC-130 : tout ralentissement lisible compte). Parmi les voies qui conviennent, la première dans l'ordre de la question 11 (le délai à zéro, puis le coup de pouce) ; si aucune ne convient, la question 11 revient au mainteneur avec ces chiffres |

## Demande de bancs préparatoires — design `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` (P1) — partie 2/2
Index : [core.md](004-bancs-preparatoires-du-2026-11-18.md)

## Seconde passe (2026-11-18) : un banc neuf et trois compléments

Ajouté le 2026-11-18 par un agent de mesures, à la demande de l'agent qui conduit le chantier
(`docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md` §1.8), sur `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.13, §3.14, §6.7, §10 et §12
(« Tests et mesures de la seconde passe »).
**Rien de ce qui précède ne change** : les parties déjà mesurées gardent leurs règles et leurs
verdicts. Aucun chiffre ci-dessous n'est une mesure. Là où le design ne dit pas assez pour écrire
une règle chiffrée, la fiche le dit comme **question ouverte** et donne une lecture proposée, que
l'architecte de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` confirme ou corrige avant la mesure.

### Contraintes communes de la seconde passe

Elles valent pour les bancs neufs et les compléments de **tous** les fichiers de ce dossier ; les
autres fiches y renvoient.

- **Celles de « Contraintes communes » ci-dessus**, avec Rust 1.100.0 (DEC-118), profil `release`
  du workspace, `apple-m2`, aucun `unsafe` dans le code du banc, aucune logique du moteur, aucun nom
  d'un autre produit. Quand une candidate n'offre pas la boucle telle quelle, le banc écrit la boucle de
  référence la plus courte (`reference_*`), d'après une formule publique ou une phrase du design,
  jamais le code d'une crate du moteur.
- **Machine au repos demandée** (`005-table-des-lots.md` §1.8) : la commande attend une machine calme avec les
  réglages par défaut de `bench/shared` ; si elle ne se calme pas, c'est l'agent qui conduit le
  chantier qui décide de lancer avec la levée du refus (DEC-103), et le résultat le dit
  (`machine_at_rest`, charge avant et après).
- **Un seul banc à la fois** ; aucun agent ne compile, aucun commit n'entre dans l'arbre mesuré
  pendant la mesure (DEC-124).
- **Bruit et lecture** : un écart ne se lit que s'il dépasse deux fois le plus grand écart
  interquartile des deux séries (DEC-103) ; l'option plus rapide au-delà du bruit est prise, quelle
  que soit la taille du gain ; dans le bruit, l'option en place reste et se remesure ; quand chacune
  gagne sur un point différent, on cherche à combiner avant de choisir (DEC-130). Les budgets
  absolus du design restent.
- **Rien ne suppose la machine (DEC-148)** : nombre de processeurs logiques et de niveaux de cœurs,
  taille des caches, taille de page et mémoire physique sont **lus** au départ et écrits dans le
  résultat. Un paramètre qui en dépend se dit en fraction ou en rapport de ce qui est lu (« le
  nombre de cœurs du niveau le plus rapide », « la moitié des processeurs logiques ») ; une valeur
  fixe venue d'un design est gardée telle quelle et nommée comme valeur du design.
- **Conçu, non mesurable ici** : chaque fiche le dit. Une partie qui ne demande qu'une autre machine
  (Windows, Linux, x86-64, téléphone, plus de 12 processeurs logiques, plusieurs domaines de cache)
  s'écrit quand même dans le banc ; elle ne produit aucun chiffre ici et ne se présente jamais comme
  mesurée (DEC-142, DEC-148).
- **Rien ne traîne (DEC-131)** : les sorties brutes vont dans `bench/resultats/brut/` et s'effacent
  dès que le résultat est versé ; les fichiers générés (jeux de données, dépôts git d'essai,
  relevés de `footprint`, code machine émis) vivent dans un dossier temporaire du banc, effacé à la
  fin de la commande, même en cas d'échec ; le dossier de build du banc (`target/`) s'efface après
  la mesure versée ; aucun essai à blanc ne reste. Un complément écrit un fichier à part : le premier
  résultat reste tel quel (comme le second tour de `prep-ecs`).
- **Relecture complète (DEC-078) et conformité avant la mesure** ; un banc corrigé par elles se
  relance et ses chiffres remplacent les premiers.

### Banc neuf — `bench/prep-temps-rationnel/`

| | |
|---|---|
| **Demandé par** | `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.13 et §12 (DEC-181) ; lu aussi par `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.16, point 1 |
| **Informe** | `core-L1` (`Rate`, `RationalTime`, `Timecode`), qui ne l'attend plus (DEC-223) : il code les défauts des points C-M1 et C-M2 de `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §13, revus par amendement après la mesure ; `frame-L1` le lit (`rational_rate_never_drifts`) |
| **Sortie** | `bench/resultats/P1/prep-temps-rationnel.json` |

**Question tranchée.** La cadence rationnelle (`num / den`, instant de l'image `k` égal à
`⌊k × 10⁹ × den / num⌋` nanosecondes, calculé en entiers de 128 bits) coûte-t-elle plus, par pas, que
la formule entière qu'avaient les designs (`⌊k × 10⁹ / cadence⌋`) ? Garde-t-elle zéro dérive sur une
journée ? Le code temporel à images sautées fait-il l'aller-retour exact sur 10⁶ valeurs ?

**Ce qui est mesuré.** Trois parties, chacune sa commande ; toutes sur un thread.

| Partie | Formes et paramètres | Mesures |
|--------|----------------------|---------|
| T1 — coût par pas | `reference_integer` : `⌊k × 10⁹ / cadence⌋` en 64 bits ; `reference_rational` : `⌊k × 10⁹ × den / num⌋` en 128 bits ; `reference_rational_den1` : la même, avec une branche qui prend la formule entière quand `den = 1` (**le défaut du design** depuis la préparation de la validation, point C-M1 de `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §13) ; et l'inverse de chacune, l'image qui contient un instant : **l'inverse corrigé** de `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.13, `⌊((ns + 1) × num − 1) / (10⁹ × den)⌋`, la dernière image qui commence au plus à `ns` (l'ancienne forme, `⌊ns × num / (10⁹ × den)⌋`, est fausse quand la période n'est pas un nombre entier de nanosecondes : le banc écrit l'a montré par T2, de 1 381 020 à 6 912 000 images perdues ou doublées par jour, de `24000/1001` à `120`). Cadences : `60`, `120` (défaut, DEC-116), `1000` (borne haute de `frame.sim.rate_hz`), `24000/1001`, `30000/1001`, `60000/1001`. Indices : consécutifs depuis un `k₀` (ce que fait un conducteur), proches de la fin d'une journée, et la famille `past_64_bits` (depuis le premier indice où `k × 10⁹ × den` dépasse 2⁶⁴), que le banc ajoute. **À ajouter au banc** (point C-M2 de `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §13) : dans `past_64_bits`, la **forme décomposée**, `k = q × num + r`, instant = `q × 10⁹ × den + ⌊r × 10⁹ × den / num⌋`, et son inverse (`ns + 1 = q × D + r` avec `D = 10⁹ × den` : `q × num − 1` si `r = 0`, sinon `q × num + ⌊(r × num − 1) / D⌋`), là où `num × 10⁹ × den` tient en 64 bits ; son accord avec la forme de 128 bits est vérifié avant tout chronométrage, comme pour les autres formes. `num` et `den` passent par `std::hint::black_box` : dans le moteur, ce sont des réglages lus en marche, jamais des constantes que le compilateur plie | ns par appel, médiane et écart interquartile, sur au moins 10 échantillons de 10⁶ appels après échauffement |
| T2 — dérive sur 24 h | cadences `24000/1001`, `30000/1001`, `60000/1001`, `120` ; tous les indices d'une journée et la première image du jour suivant. Contrôle indépendant de l'arrondi : `instant × num ≤ k × 10⁹ × den < (instant + 1) × num`, en 128 bits. Témoins, pour chiffrer ce qu'on évite : somme de périodes en `f64`, somme de périodes arrondies à la nanoseconde, produit `k / cadence` en `f64`, et la cadence `30` jouée contre `30000/1001` (par le calcul : environ 108 images par heure) | pour la forme rationnelle : images perdues ou doublées (`index_at(instant(k)) = k` et `index_at(instant(k + 1) − 1) = k`), écart maximal à la fraction exacte, en ns ; pour chaque témoin : dérive en images et en ns à 1 h et à 24 h |
| T3 — code temporel | `reference_timecode` : la règle publique des images sautées (numéros 0 et 1 sautés au début de chaque minute qui n'est pas un multiple de dix à `30000/1001`, 0 à 3 à `60000/1001`) ; 10⁶ numéros d'image par format, avec et sans images sautées : consécutifs depuis 0, tirés au hasard sur une journée (graine écrite), et autour de chaque changement de minute ; codes de numéros sautés ; passage de 24 h ; au moins dix valeurs publiques de référence, citées avec leur source à l'écriture du banc | allers-retours image → code → image faux (attendu : 0) ; codes sautés refusés (attendu : tous) ; jours rendus à part au-delà de 24 h ; ns par conversion, dans chaque sens |

**Règle de décision, écrite avant la mesure** (`001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §12) :

1. La cadence rationnelle **reste** : c'est décidé (DEC-181), le banc ne la remet pas en cause.
2. Coût (point C-M1 de `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §13 ; **réécrite à la préparation de la validation**, DEC-223,
   DEC-103, DEC-130) : le défaut est la branche `den = 1` (`core-L1` l'écrit). À chaque cadence
   entière, `reference_rational` (avec `den = 1`) face à `reference_integer` : la branche ne part
   que si la formule unique de 128 bits est **plus rapide au-delà du bruit** à chaque cadence
   entière ; dans le bruit, ou plus lente, la branche reste (dans le bruit, elle se remesure). Le
   banc dit aussi si `reference_rational_den1` est dans le bruit de `reference_integer` (sinon, la
   question revient à l'architecte avec les chiffres). *Était* : « dans le bruit, une seule
   formule », qui retirait le défaut sur un écart illisible, contre DEC-103.
3. Dérive : la forme rationnelle doit donner **0** image perdue ou doublée et **0** ns d'écart à la
   fraction exacte sur 24 h, aux quatre cadences. Code temporel : **0** aller-retour faux, tous les
   codes sautés refusés. Un seul écart est un défaut de la formule du design, revu par l'architecte ;
   rien ne se règle dans le banc pour qu'il passe. Ce point a déjà joué : l'ancien inverse est
   corrigé dans `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.13 ; le banc compte désormais les images perdues ou doublées avec
   **l'inverse corrigé** (à reprendre dans son code, `timed/src/drift.rs` et `forms.rs`).
4. Publiés sans règle : le coût à `den = 1001`, celui de l'inverse et du code temporel, la dérive
   des témoins.
5. Au-delà de 64 bits (point C-M2 de `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §13, ajouté à la préparation de la validation) : dans
   la famille `past_64_bits`, la forme décomposée face à `reference_rational` (chemin long), à
   chaque cadence où elle s'applique ; elle prend le chemin long, et lui seul, si elle est plus
   rapide au-delà du bruit à chacune ; dans le bruit, la formule unique de 128 bits reste.

**Conçu, non mesurable ici.** Le coût sur x86-64 (la division de 128 bits y passe aussi par une
fonction de la bibliothèque du compilateur, d'un autre coût) et sur wasm32 (P8b) ; les cœurs plus
lents d'un téléphone. L'exactitude, elle, ne dépend d'aucune machine : elle est aussi tenue par les
tests de `core-L1` sur la CI des trois systèmes (`rate_instants_exact_over_a_day`,
`timecode_drop_frame_roundtrip`).

**Sorties et nettoyage.** Le JSON seul (machine, commande, commit, cadences, nombre d'indices,
métriques) ; aucune liste d'instants n'est gardée.

### Complément B1 de `prep-memoire` — mimalloc récent (DEC-154)

| | |
|---|---|
| **Demandé par** | `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §6.7 (« mimalloc à la dernière 3.x publiée ») et §12 |
| **Informe** | `core-L0` (la version de la crate `mimalloc` prise dans `[workspace.dependencies]`) |
| **Sortie** | dans le fichier à part du second lancement de `prep-memoire` (nom proposé : `bench/resultats/P1/prep-memoire-tour2.json`), `prep-memoire.json` restant tel quel |

**Question tranchée.** La version de la crate `mimalloc` qui embarque la plus récente 3.x (au moins
3.4.1, qui corrige les nœuds mémoire et les blocs de plus de 4 Gio) est-elle aussi
rapide que 3.3.2 (`mimalloc` 0.1.52) et rend-elle la mémoire aussi bien ?

**Candidates.** `mimalloc` 0.1.52 (3.3.2) ; la version de la crate qui embarque la dernière 3.x,
relevée sur crates.io à l'écriture du banc, avec la version de `libmimalloc-sys` et de la
bibliothèque C embarquée, écrites dans le résultat ; licences refaites par `cargo deny`. Deux
binaires de banc à part (un processus n'a qu'un allocateur global, et deux versions 0.1.x de la même
crate s'unifient). **S'il n'existe pas encore de crate qui embarque une 3.x plus récente, le
complément est « sans objet »**, le résultat le dit, et `core-L0` garde 3.3.2 (le design le prévoit).

**Charges.** A1, A2, A3 et A5 de la partie A, mêmes paramètres, aux nombres de threads de la partie
A (pour se lire avec elle ; sur une autre machine : 1, la moitié et la totalité du niveau de cœurs le
plus rapide, et tous les processeurs logiques, lus). **Lancé dans la même session que le complément
1** (qui compare déjà mimalloc 3 et 2 sur A1 et A2, machine au calme) : un troisième binaire, la
même fenêtre calme.

**Règle de décision, écrite avant la mesure** (`001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §6.7, §12) : pour chaque cas de A1 (taille,
ordre de libération, threads), de A2 (1→1, 4→4), de A3 (tailles et alternance) et pour la mémoire
rendue de A5 (à 1 s et à 5 s, médiane des 10 processus), le rapport « dernière 3.x sur 3.3.2 » est
publié avec son verdict de bruit. **Une perte au-delà du bruit, sur un seul cas, revient au
mainteneur**, chiffres à l'appui, et `core-L0` attend sa réponse ; sans aucune perte lisible,
`core-L0` prend la dernière 3.x. Les gains sont publiés ; la moyenne géométrique des rapports, à la
façon du complément 1, est publiée pour information, sans décider.

**Conçu, non mesurable ici.** Ce que la nouvelle version corrige justement : plusieurs nœuds
mémoire et la machine qui les porte ; les blocs de plus de 4 Gio n'y sont pas une charge du banc.

### Complément B3 de `prep-memoire` — gros blocs rendus au système (T-CPU-9)

| | |
|---|---|
| **Demandé par** | `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §6.7 (« Les gros blocs d'octets rendus au système, sans `unsafe` »), §10, §12 ; réglage `memory.block.direct_min_bytes` (`to_measure: B3`) |
| **Informe** | `core-L3` (`DirectBuffer<T: Pod>` sur `memmap2`, ou un `Vec` dessous) ; le défaut de `memory.block.direct_min_bytes` |
| **Sortie** | le fichier du second lancement de `prep-memoire` (ci-dessus) |

**Question tranchée.** Un gros tampon de types simples pris directement au système par une mémoire
anonyme de `memmap2` (`MmapMut::map_anon`, sûre) et vu par `bytemuck` (sûr pour un type `Pod`)
rend-il sa mémoire au système à sa destruction, et à quel coût face au même tampon pris à
l'allocateur courant ?

**Candidates.** `memmap2` 0.9.12 (`map_anon`, puis destruction) et `bytemuck` (la version que tire
déjà `wide`, `derive`), licences refaites par `cargo deny` ; témoin : un `Vec<u8>` de la même taille
sur mimalloc 3 (l'allocateur du moteur : 3.3.2, ou la version que retient B1 si elle est connue au
moment de la mesure).

**Charges.** Tailles 1, 4, 16 et 64 Mio (valeurs du design), et la taille que donne la règle du
défaut sur la machine (le plus grand de 2 Mio et de 128 pages, page **lue**), pour information. Par
taille, des cycles « prendre, écrire chaque page une fois (ce que fait le propriétaire, comme le
pré-chauffage `memory.prefault`), rendre » ; et, pour information, « prendre, rendre » sans écrire.

**Mesures.** Durée de la prise, de l'écriture complète et de la remise (µs : médiane, écart
interquartile, p99) ; empreinte du processus (`/usr/bin/footprint`, et `phys_footprint` comme en A5)
et mémoire résidente, avant la prise, après l'écriture, juste après la remise, puis à 10 ms, 100 ms
et 1 s ; part rendue = (empreinte après l'écriture − empreinte après la remise) ÷ taille.

**Règle de décision, écrite avant la mesure** (`001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §6.7) : `DirectBuffer` sur `memmap2` est
**retenu** s'il rend **au moins 90 %** de la mémoire (en empreinte) et si son coût est « dans le
bruit du banc d'allocation courant ». Sinon, `DirectBuffer` garde son interface et prend un `Vec`
dessous ; ses utilisateurs ne changent pas. Tout `unsafe` pour cela ne s'envisage qu'après cette
mesure et la recherche écrite de DEC-083.
**Question ouverte (n° 1 de la fin de page)** : la phrase « coût dans le bruit du banc d'allocation
courant » ne dit pas ce qui est comparé. Lecture proposée : à chaque taille, le cycle complet
(prise, écriture, remise) de `DirectBuffer` n'est pas plus lent au-delà du bruit que le même cycle
avec le témoin ; s'il ne l'est qu'au-dessus d'une taille, c'est une combinaison au sens de DEC-130 :
la plus petite taille à partir de laquelle il ne perd plus est publiée comme la donnée du seuil
`memory.block.direct_min_bytes`, dont le défaut ne change que par amendement.

**Conçu, non mesurable ici.** Les conseils de Linux sur un bloc direct (« remplir pour écrire »,
grandes pages, DEC-154) ; la mémoire anonyme sous Windows ; les pages de 4 et 64 Kio (les règles y
sont tenues par les tests de CI de T-CPU-16, pas leur coût) ; la première écriture sur une machine à
plusieurs nœuds mémoire.

### Complément B5 de `prep-maths` — `fearless_simd` face à `wide` (T-CPU-12)

| | |
|---|---|
| **Demandé par** | `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.14, §10 (`fearless_simd` au banc seulement, DEC-154), §12 |
| **Informe** | `core-L2` (les séries de `t3dd_math`) : `fearless_simd` n'entre dans le workspace que par amendement, licence et chaîne vérifiées, s'il gagne |
| **Sortie** | `bench/resultats/P1/prep-maths-simd.json` (nom proposé) ; `prep-maths.json` et `prep-maths-rotation.json` restent tels quels |

**Question tranchée.** Sur les séries que `t3dd_math` écrit en `wide`, `fearless_simd` (choix du jeu
d'instructions à l'exécution) fait-il mieux que `wide` ?

**Candidates.** `wide` 1.7.1, dans les formes SoA du banc ; `fearless_simd` 1.0, version relevée sur
crates.io à l'écriture du banc. **Sa licence n'est pas vérifiée** (elle a été lue sur 0.4.1 seulement) : le
banc la contrôle par `cargo deny` avec toute sa chaîne ; si elle n'est pas dans la liste blanche, le
complément n'est pas mesuré et le dit. Seule son interface sûre est appelée ; le résultat écrit le
jeu d'instructions que la bibliothèque a choisi en marche.

**Charges.** Les séries M1 (`f32`, `f64`), M5 (`f32`, `f64`), M6 (`f32`, `f64`), M7 (`f32` : la
boucle n'a pas de forme `f64`), M8 (`f32`, `f64`) et M9 (`f64` vers `f32`), aux quatre tailles du banc
(16, 1 024, 65 536, 1 048 576 éléments), mêmes données et mêmes graines que le banc 1, un thread,
même protocole. Les formes `wide` de M5 et M6 en `f64`, que le premier lancement n'avait pas, sont
écrites à côté. Exactitude : erreur face à la forme scalaire, comme au banc 1.

**Règle de décision, écrite avant la mesure** (DEC-130, `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §12) : par série et par type, la
plus rapide au-delà du bruit aux quatre tailles. `fearless_simd` plus rapide : son entrée se décide
par amendement de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` (licence et chaîne vérifiées) ; dans le bruit ou `wide` plus rapide :
`wide` reste. Si les tailles se contredisent sur une série, le banc publie la table et l'architecte
cherche la combinaison (DEC-130). Une forme moins exacte que la forme scalaire au-delà de ce que le
banc 1 admettait est signalée, quelle que soit sa vitesse.

**Conçu, non mesurable ici.** Ce qui fait l'intérêt de `fearless_simd` : le choix à l'exécution
entre les niveaux de x86-64 (SSE2, AVX2, au-delà). Ici, seul NEON tourne. **Question ouverte n° 2** :
un verdict « `wide` reste » rendu sur NEON seul ferme-t-il T-CPU-12, ou la question reste-t-elle
ouverte pour x86-64 jusqu'à une machine qui le mesure (le niveau x86-64-v3 livré à côté du niveau de
base, T-BUILD-2, couvre déjà une partie du besoin) ?

### Questions ouvertes de la seconde passe (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`)

1. **B3** : que compare « coût dans le bruit du banc d'allocation courant » ? Lecture proposée
   ci-dessus (le cycle complet face au même tampon sur mimalloc, et le seuil comme combinaison).
2. **B5** : NEON seul suffit-il à clore T-CPU-12 ?
3. **B1 et complément 2** : si `core-L0` prend une 3.x plus récente, le verdict du complément 2
   (purge provoquée), mesuré sur 3.3.2, vaut-il encore ? Recommandé : jouer les modes `purge-zero` et
   `nudge` avec les deux versions dans la même session ; coût : dix processus de plus par mode.

## Demande de bancs préparatoires — design `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` (P1)

Auteur : l'architecte de `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`, le 2026-11-17 ; version à jour de la relecture de conformité du design (quatrième version : DEC-105, tranches suivies, découpage laissé à l'ordonnanceur, somme de flottants par arbre aligné, Q-ECS11) ; puis, le 2026-11-18, la toolchain 1.100.0 (DEC-118) et la mesure avec les réponses de l'auteur (dernière section). Ce fichier se lit seul ; il est versé ici, dans `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md`. Pour l'agent de mesures
(rôle `mesures`, modèle `opus` pour écrire le banc). Règles : `docs/regles/03-techniques-de-pointe/00-sommaire.md`
(« Mesurer avant la porte »), `docs/regles/05-criteres-chiffres.md`, `bench/README.md`,
`docs/regles/gabarits/banc.md`. Les contraintes communes sont **celles de la demande de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`**
(`docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md`, section « Contraintes communes ») : aucune logique du moteur,
aucun `unsafe` dans le code du banc, aucun nom d'un autre produit ; profil `release` du workspace,
sans instrumentation, niveau de CPU de la machine de mesure, lu sur elle (DEC-148 ; `apple-m2` sur le
M2 Max actuel), toolchain Rust 1.100.0 (DEC-118, celle du
dépôt) ; mesure lancée dès que le banc est prêt,
même si la machine travaille à côté (DEC-103), avec les conditions de la machine relevées
avant et après et dites dans la fiche ; médiane d'au moins 10
échantillons, écart interquartile publié, écart lisible seulement au-delà de deux fois le
plus grand écart interquartile ; `criterion` 0.8.2 ou `divan` 0.1.21 ; projet Cargo autonome
**exclu du workspace** ; sortie JSON dans `bench/resultats/P1/prep-ecs.json` et fiche
`README.md`. Un seul banc à la fois sur la machine : celui-ci passe après `prep-maths` et
`prep-memoire`.

Un banc : `bench/prep-ecs/`, six parties.

| Partie | Tranche | Priorité |
|--------|---------|:---:|
| A | stockage des composants : écrire le nôtre en Rust sûr, ou partir d'une bibliothèque | 1 |
| B | taille de bloc, coût du marquage des changements par ligne | 1 |
| C | disposition des positions du monde en `f64` | 2 |
| D | coût de compilation d'une dérivation de réflexion (le budget de la nôtre) | 2 |
| E | parcours parallèle : plages contiguës ou blocs entrelacés | 2 |
| F | somme de flottants dont le résultat ne dépend pas de la taille des blocs | 2 |


## Parties du document

Le texte de ce document est rangé en parties (texte intact, rien de retiré) ; cet index garde le titre, l'en-tête, les sections courtes et, pour chaque section déplacée, son titre avec le lien vers sa partie.

| Partie | Lignes | Contenu |
|---|---|---|
| [11-01-second-tour-dec-128.md](004-bancs-preparatoires-du-2026-11-18.md) | 160 | Second tour (DEC-128) … Ce qui revient à l'architecte |
| [12-01-seconde-passe-2026-11-18-dix-bancs-neu.md](004-bancs-preparatoires-du-2026-11-18.md) | 517 | Seconde passe (2026-11-18) : dix bancs neufs … Questions ouvertes de la seconde passe (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`) |

## Candidates

| Candidate | Version | Options | Remarque |
|-----------|---------|---------|----------|
| `hecs` | 0.11.2 | `default-features = false`, `features = ["std"]` | tables par archétype, colonnes contiguës qui grandissent par copie (`archetype.rs`, `grow_exact`) ; requêtes concurrentes sur `&World` par emprunts atomiques ; pas de détection de changement intégrée (`ChangeTracker` compare des copies et exige `&mut World`) ; parcours par lots (`iter_batched`) |
| témoin T1 « colonnes par type, en blocs, Rust sûr » | écrit dans le banc, `#![forbid(unsafe_code)]` | — | **boucle de référence** au sens de la demande de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` : un magasin par type de composant (`Vec` de colonnes, une par archétype), chaque colonne faite de blocs `Vec<T>` de capacité fixe ; déplacement d'une ligne entre deux colonnes par `<[T]>::get_disjoint_mut` ; accès typé par `dyn Any` (conversion d'un objet de trait vers `dyn Any`, stable depuis Rust 1.86) ; une colonne de marques de version par ligne (`u32`, décalage depuis une époque par bloc) activable ; parallélisme par `std::thread::scope` sur des plages de blocs. L'architecte a compilé et testé cette forme dans un essai hors du dépôt (8 tests, toolchain 1.99.1 à la date de l'essai, avant DEC-118, édition 2024, `unsafe_code = "forbid"`) ; l'agent l'écrit à neuf, au plus court, et le banc se construit en Rust 1.100.0 (DEC-118) |
| témoin T1-B « le même, blocs derrière des emprunts vérifiés à l'exécution » | écrit dans le banc ; `atomic_refcell` 0.1.14 (Apache-2.0 OR MIT, aucune dépendance) | — | la forme retenue par le design (§3.9, forme B, alignée sur `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`) : magasins derrière `AtomicRefCell`, pris en partagé par chaque tâche ; chaque bloc derrière son `AtomicRefCell`, pris en exclusif (écrit) ou en partagé (lu) ; tâches `'static` sur des threads **persistants** (créés une fois, nourris par une file), monde partagé par un seul `Arc` ; l'architecte a compilé et testé cette forme (essai B, 3 tests) |
| témoin T0 « un `Vec<T>` par type, un seul archétype » | écrit dans le banc | — | borne haute du parcours : aucune table, aucun bloc |

Licences : `hecs` 0.11.2 et `glam` 0.34 résolus
ensemble le 2026-11-17, `cargo-deny` 0.21.0 avec le `deny.toml` du dépôt : **licenses ok**.
L'agent refait le contrôle avec les options exactes du banc.

Composants des charges : `Position { x, y, z: f32 }`, `Velocity { x, y, z: f32 }`,
`Health(f32)`, `Mass(f32)`, `Flags(u32)`, et pour la fragmentation 64 étiquettes vides
(`Tag0` … `Tag63`). Données à graine fixe, mêmes entrées pour toutes les candidates.

## Partie A — stockage et parcours (priorité 1)

Un thread sur un cœur performance, sauf A7. N ∈ {10 000, 100 000, 1 000 000, 4 000 000}.

| # | Charge | Métrique |
|---|--------|----------|
| A1 | parcourir N entités `Position`, `Velocity` : `p += v * dt` ; un archétype | ns par entité |
| A2 | même chose avec N entités réparties sur 64 archétypes (chaque entité porte une étiquette `TagK`, K tiré au hasard) | ns par entité |
| A3 | lire `Health` de N handles tirés au hasard (ordre mélangé), entités réparties comme A2 | ns par lecture |
| A4 | ajouter puis retirer `Mass` à 10 % des entités, tirées au hasard, par une file différée de la candidate (son tampon de commandes) appliquée en une fois | ns par changement ; allocations du tas par passe après échauffement (compteur de `divan`) |
| A5 | créer 100 000 entités `Position`, `Velocity`, `Health`, puis en détruire 100 000 tirées au hasard, en régime établi | ns par création, par destruction ; allocations par passe |
| A6 | 1 000 000 d'entités ; un « écrivain » modifie `Health` sur 1 % des lignes (tirées au hasard) ou sur 0 % ; un « lecteur » trouve les lignes changées depuis son dernier passage | ns pour le lecteur, à 1 % et à 0 % ; T1 avec son résumé par bloc et par colonne, `hecs` avec `ChangeTracker` |
| A7 | A1 à 1 000 000 et 4 000 000 d'entités sur 1, 2, 4, 6, 8 threads placés sur les cœurs performance de la machine de mesure (sur une autre machine : de 1 au nombre de cœurs du niveau le plus rapide, lu, DEC-105) (qualité de service « interactive pour l'utilisateur » si le cadre le permet sans `unsafe`, sinon le dire) | accélération et efficacité (accélération ÷ threads) ; T1 et T0 par `std::thread::scope`, T1-B par ses threads persistants (et le temps des emprunts seuls, rapporté au temps de la boucle), `hecs` par `iter_batched` dans `std::thread::scope` |
| A8 | mémoire de 1 000 000 d'entités `Position`, `Velocity`, `Health` | octets résidents par entité (différence de mémoire résidente avant et après, `memory-stats`) |

## Partie B — taille de bloc et marquage (priorité 1)

**B1, taille de bloc, exprimée en fraction du cache** (DEC-105 : le design en fait une règle,
`auto` = une fraction du cache de données de premier niveau des cœurs de frame). T1 seul.
Fractions : 1/8, 1/4, 1/2, 1, 2 du cache L1 de données du niveau de cœurs où tourne le banc,
**lu sur la machine** (`hw.perflevel0.l1dcachesize` sur la machine de mesure : 128 Kio, donc
16 à 256 Kio), et T1 sans blocs (une colonne contiguë). Pour chaque fraction : A1, A2, A3, A4 à
1 000 000. La fiche publie le cache lu et la taille en octets qui en sort. Si l'agent a accès à
une seconde machine d'un autre cache (aucune n'est exigée), il refait B1 pour information.

**B2, coût du marquage, à l'écriture et en aval** (une boucle vectorisée qui marquerait tout le bloc rendrait « changé » tout ce qu'elle touche). T1, à
la taille retenue, 1 000 000 d'entités, quatre formes d'écriture de `Position` :

| Forme | Ce qu'elle fait |
|-------|-----------------|
| sans marques | la boucle par tranche, aucune colonne de marques (témoin) |
| tranche brute | la boucle par tranche, le bloc marqué en une fois |
| tranche suivie | la boucle compare l'ancienne et la nouvelle valeur et pose la marque de la ligne par une sélection sans branche (`marque = si différent { version } sinon { marque }`) ; l'agent relève si elle se vectorise (code machine), pour `Position` (`f32` × 3) et pour une position `f64` × 3 avec un quaternion |
| ligne par ligne | un accès qui marque la ligne seulement quand on l'écrit vraiment |
| suites allumées | sous un commutateur, une tranche suivie par suite de lignes allumées |

Pour chaque forme, des lignes **réellement** modifiées réparties dans tous les blocs à 1 %,
10 % et 100 % (les autres récrivent la même valeur) ; on mesure : (a) le temps de l'écrivain ;
(b) le temps d'un **lecteur aval** qui ne traite que les lignes marquées depuis son dernier
passage (il lit les marques, saute les blocs non marqués, copie les lignes marquées dans un
tampon : ce que font la propagation et l'extraction) ; (c) la somme des deux.

## Partie C — positions du monde en `f64` (priorité 2)

Pas de chevauchement avec `prep-maths` M9 (conversion relative à la caméra), qui reste la
référence pour la conversion. N ∈ {65 536, 1 048 576}, un thread.

| # | Boucle | Formes |
|---|--------|--------|
| C1 | intégrer `p += v * dt` (vitesse `f32`, position du type indiqué) | `glam::DVec3` en colonne (AoS) ; trois colonnes `f64` séparées (SoA) ; `glam::Vec3` (`f32`) pour comparaison |
| C2 | distance au carré de chaque position à un point, comptage sous un seuil | mêmes formes |
| C3 | lire la position et l'écrire dans un tampon contigu de `f64` (ce que ferait une extraction) | mêmes formes |

## Partie D — coût de compilation d'une dérivation de réflexion (priorité 2)

Un crate de 200 types (150 structures de 5 champs scalaires, 50 énumérations de 4 variantes
dont 2 à données), dérivés par : (a) `serde` 1.0.229 (`Serialize`, `Deserialize`, dérivation
sur `syn` 3) ; (b) `facet`
0.46.5 (dernière version stable, dérivation sur `unsynn`) ; (d) aucun (témoin). Mesures : build
à froid du crate et de ses dépendances, build incrémental après la modification d'un seul
type, en profil dev (C-1) ; nombre de versions majeures de `syn` dans l'arbre. Les mêmes règles
de mesure que le banc `bench/temps-de-build/` (médiane de 5), avec la réserve de DEC-103 :
une mesure de temps de compilation est très sensible à la charge de la machine, la fiche dit
de combien elle était chargée.

## Partie E — parcours parallèle : plages contiguës ou blocs entrelacés (priorité 2)

T1, A1 à 1 000 000, 8 threads (sur une autre machine : le nombre de cœurs du niveau le plus
rapide). Deux répartitions : chaque thread prend une plage contiguë de blocs (vol seulement en
fin de plage) ; ou les blocs sont distribués un à un, en tourniquet. Plus le nombre minimal de
**blocs** par lot (l'élément que l'ordonnanceur découpe, `task.min_blocks_per_batch`) : 1, 2,
4, 8, 16, à deux tailles de bloc. Le résultat va à `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` : le découpage est le
sien.

## Partie F — somme de flottants indépendante de la taille des blocs (priorité 2)

Une colonne `f32` de N = 1 000 000 et 4 000 000 lignes (valeurs tirées d'une graine fixe, de
signes et d'ordres de grandeur mêlés), sur un thread puis sur 8 threads (autre machine : le
nombre de cœurs du niveau le plus rapide), à deux tailles de bloc (la plus petite et la plus
grande de la partie B1). Trois sommes : (a) en suite, ligne après ligne, par bloc, puis les
blocs dans l'ordre (témoin le plus rapide) ; (b) **par paires alignées sur le rang de ligne** :
la ligne 2i avec la ligne 2i+1, puis les paires deux à deux, chaque bloc calculant le nœud de
l'arbre qui le couvre, puis les blocs combinés par le même arbre ; écrite en Rust sûr, d'abord
simple, puis en laissant le compilateur vectoriser l'addition de voisins (relever dans le code
machine si l'addition par paires `faddp` apparaît) ; (c) la somme exacte en `f64` (référence
de précision). Mesures : ns par ligne ; erreur relative à (c) ; et, pour (b), **l'égalité au
bit près** du résultat aux deux tailles de bloc et à 1 et à 8 threads (pour (a), l'écart entre
les deux tailles de bloc).

## Ce que chaque mesure tranche, et la règle qui décidera

Les questions portent le préfixe `Q-ECS` pour ne pas se confondre avec celles de
`prep-memoire`.

| Question | Comparaison | Règle de décision d'origine (écrite dans le design avant DEC-130 ; **la règle qui décide aujourd'hui est la lecture DEC-130**, table « Seuil retiré » plus bas) |
|----------|-------------|---------------------------------------------------------------|
| Q-ECS1 : le stockage des composants s'écrit-il chez nous, en Rust sûr ? | T1 face à `hecs`, A1, A2, A3, A7 (opérations chaudes) et A4, A5 (changements de structure) | **D'abord la capacité** (table du design, §10) : aucune bibliothèque ne gagne sur sa seule vitesse. Puis, **décidé (DEC-114)** : T1 est retenu s'il est **à 10 % près** de `hecs`, la bibliothèque Rust que nous pourrions prendre, sur chaque opération chaude ; au-delà, **le seul stockage est pris à une bibliothèque éprouvée** (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §10, « Si le seul stockage bascule »), sans question au mainteneur et sans `unsafe` chez nous. **Lectures de l'architecte, à confirmer par le mainteneur** (DEC-114 ne les dit pas) : (a) T1 doit aussi être **à 25 % près** sur les changements de structure, et au-delà la même bascule s'applique ; (c) avant la bascule, l'agent qui conduit le chantier fait optimiser le témoin et remesure une fois, puis la bascule prend la candidate admissible la plus rapide sur l'opération en cause, si elle n'est pas plus lente de plus de 10 % sur les autres ; (b) si aucune candidate admissible ne fait mieux que le témoin optimisé, notre stockage reste et l'écart est publié. Pour cela, le banc mesure `hecs` aussi dans la forme qu'aurait la bascule : accès concurrent par `&World`, parcours par paquets sur nos workers |
| Q-ECS2 : quelle **fraction** du cache L1 de données vise un bloc ? | partie B1, A1 à A4 | la plus **petite** fraction dont A1 et A2 sont à 5 % du meilleur temps, si A4 n'y est pas plus de 10 % au-dessus du meilleur ; c'est le défaut de `ecs.chunk.l1_fraction` (la taille en octets en sort sur chaque machine) |
| Q-ECS3 : la tranche suivie est-elle la forme par défaut, et le marquage par ligne le défaut ? | partie B2 | (1) la **tranche suivie** est la forme par défaut des boucles par tranche si son écrivain coûte au plus 10 % de plus que la tranche brute, **ou** si la somme écrivain + lecteur aval est plus petite que celle de la tranche brute à 1 % et à 10 % ; sinon, la tranche brute reste la forme par défaut et la tranche suivie se déclare ; (2) le marquage par ligne est le défaut si la ligne par ligne coûte au plus 10 % de plus que sans marques ; sinon le défaut devient le marquage par bloc, et le marquage par ligne reste déclaré pour les composants répliqués et spatiaux ; (3) publié : à 100 %, ce que la tranche suivie coûte de plus que la tranche brute |
| Q-ECS4 : la détection de changement à trois niveaux tient-elle ses promesses ? | A6 | à 0 % de lignes modifiées, le lecteur de T1 coûte **moins d'1 µs pour 1 000 000 d'entités** (il saute colonnes et blocs) ; à 1 %, son temps est publié, et un résumé par colonne écrit dans le banc sert de témoin (lecture dans la table « Seuil retiré »). Sinon, la forme des marques est revue avant la porte |
| Q-ECS5 : combien de blocs au moins par lot ? | partie E | information pour `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` (`task.min_blocks_per_batch`) : le plus petit nombre qui atteint 90 % de l'efficacité du plus grand, à chacune des deux tailles de bloc |
| Q-ECS6 : plages contiguës ou blocs entrelacés ? | partie E | information pour `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` : plages contiguës (son découpage) sauf si l'entrelacement est **plus rapide de 5 %** hors du bruit |
| Q-ECS7 : les positions `f64` en une colonne ou en trois ? | partie C | une colonne (`[f64; 3]` par ligne) sauf si les trois colonnes sont **au moins 1,3 fois plus rapides** sur deux des trois boucles à 1 048 576 ; dans ce cas la dérivation de composant offre une disposition « champs séparés » pour les positions. Le surcoût `f64` face à `f32` est publié, sans seuil |
| Q-ECS8 : quel budget de compilation pour notre dérivation de réflexion ? | partie D | information : le temps par type de `serde` (a) devient le budget de notre dérivation, vérifié après l'implémentation par le banc annoncé `bench/macros-expansion` ; le nombre de versions de `syn` est publié |
| Q-ECS9 : que coûte la mémoire par entité ? | A8 | information : publié pour les quatre formes |
| Q-ECS10 : que coûtent les emprunts vérifiés à l'exécution (forme B) ? | T1-B face à T1, A1 et A7, et parties B1 et E (taille de bloc, blocs par lot) | la forme B reste si elle coûte **au plus 1 %** du temps de la boucle à la taille de bloc et de tâche retenue ; sinon, la prise du magasin passe au nœud (une fois par exécution) par amendement, et l'écart est publié |
| Q-ECS11 : que coûte une somme de flottants qui ne dépend pas de la taille des blocs ? | partie F | (b) doit être identique au bit près dans les quatre configurations (sinon, défaut de conception, revu avant la porte) ; (b) reste la forme de `ReduceInOrder` si elle coûte au plus **1,5 fois** (a) par ligne sur un thread ; au-delà, le design garde (b) pour ce qui entre dans le monde, et la somme en suite reste offerte pour ce qui n'y entre pas (statistiques, affichage), le choix étant écrit dans la documentation ; l'erreur relative de (a) et de (b) est publiée |

**Depuis DEC-130 (2026-11-18)**, les seuils relatifs de cette table (10 %, 25 %, 5 %, 90 %, 1,3 fois,
1 %, 1,5 fois) ne protègent plus l'option en place : l'option plus rapide au-delà du bruit est prise,
quelle que soit la taille du gain. Chaque règle relue est dans « Second tour (DEC-128) », plus bas ;
les budgets absolus (1 µs à 0 % en Q-ECS4, budget de `serde` en Q-ECS8) restent.

## Ce que l'architecte attend en retour

Pour chaque question `Q-ECS…`, la réponse que donne la règle, avec les chiffres (médiane,
écart interquartile, N, threads, archétypes) et le chemin du résultat JSON. Le design
`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` porte chaque choix marqué `[à mesurer : banc préparatoire prep-ecs,
Q-ECS…]` et dit, en une phrase, la règle de chaque question (son §12, « Choix décidés par un banc préparatoire ») ; il y reporte les réponses, par amendement, avant la porte.

## Mesure et réponses de l'auteur de la demande (2026-11-18)

**Mesuré** : `bench/resultats/P1/prep-ecs.json` (fiche `bench/prep-ecs/README.md`), commit
`4979a19`, Rust 1.100.0, MacBook Pro M2 Max, le 2026-11-18, **machine pas au repos** (charge des
autres programmes de 629 % à la lecture qui a lancé la mesure, 549 % au relevé d'avant, 376 à 1 127 % après les 69 premiers lancements, 166 % après la partie D, 167 % à la fin ; lancé
avec `T3DD_BENCH_ALLOW_COMPILERS=1 T3DD_BENCH_WAIT_LIMIT_SECONDS=0`, DEC-103). Les réponses des
règles, avec leurs chiffres, sont dans `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §12, « Résultats de `prep-ecs` ».

**Les deux questions que la fiche pose à l'auteur de la demande**, tranchées avec les chiffres :

1. **Le verdict de Q-ECS1 en A7 garde-t-il le coût de la pose de la classe dans les threads de
   scope ?** Oui, il la garde, comme la règle le veut (« chaque thread qui calcule »). La question
   ne change aucun verdict : la pose seule (`scope-empty` moins `scope-empty-unposed`) est dans le
   bruit aux dix points (−1,5 à +15 µs par passe, EIQ de 19 à 81 µs là où des threads sont créés),
   et la seule ligne A7 hors des 10 % au-delà du bruit est à un thread, où aucun thread n'est créé.
   Le coût de **création** des threads (31 à 115 µs par passe), que l'ordonnanceur du design ne
   paie pas, reste publié à côté de chaque ligne, avec la forme B sur workers persistants.
2. **Q-ECS5, une référence commune** (le même ordonnanceur sur un worker au plus grand lot
   minimal) plutôt qu'une référence par lot : **retenue**, c'est la lecture voulue : avec une
   référence par lot, le coût propre des petits lots se retrouve des deux côtés du rapport et
   s'efface, alors que c'est lui que la règle doit voir. L'autre lecture, publiée à côté, donne ici
   les mêmes nombres (8 blocs à 16 Kio, 1 bloc à 256 Kio).

**Lectures de règle restées au mainteneur** (questions 6 et 7 de `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §13) : le tour
d'optimisation du témoin et la seconde mesure avant la bascule de DEC-114 (lecture (c) de
Q-ECS1) ; et, pour Q-ECS2, Q-ECS3 (1), Q-ECS4 (à 1 %) et Q-ECS10, toutes dans le bruit, la
lecture « le défaut écrit reste, et se remesure ». Le mainteneur a répondu (a) aux deux le
2026-11-18 (DEC-128) : la consigne du second tour suit.

## Second tour (DEC-128)
[11-01-second-tour-dec-128.md](004-bancs-preparatoires-du-2026-11-18.md)
### Les trois corrections de la maquette T1
[11-01-second-tour-dec-128.md](004-bancs-preparatoires-du-2026-11-18.md)
### Le compte des allocations de `hecs` dans la forme de la bascule
[11-01-second-tour-dec-128.md](004-bancs-preparatoires-du-2026-11-18.md)
### Ce qui se remesure
[11-01-second-tour-dec-128.md](004-bancs-preparatoires-du-2026-11-18.md)
### Ce qui ne se remesure pas
[11-01-second-tour-dec-128.md](004-bancs-preparatoires-du-2026-11-18.md)
### La règle de décision (DEC-128, lue avec DEC-130)
[11-01-second-tour-dec-128.md](004-bancs-preparatoires-du-2026-11-18.md)
### Les autres règles de cette demande, lues avec DEC-130
[11-01-second-tour-dec-128.md](004-bancs-preparatoires-du-2026-11-18.md)
### Conditions et durée
[11-01-second-tour-dec-128.md](004-bancs-preparatoires-du-2026-11-18.md)
### Ce qui revient à l'architecte
[11-01-second-tour-dec-128.md](004-bancs-preparatoires-du-2026-11-18.md)
## Seconde passe (2026-11-18) : dix bancs neufs
[12-01-seconde-passe-2026-11-18-dix-bancs-neu.md](004-bancs-preparatoires-du-2026-11-18.md)
### Contraintes propres à ces bancs
[12-01-seconde-passe-2026-11-18-dix-bancs-neu.md](004-bancs-preparatoires-du-2026-11-18.md)
### B1 — `bench/prep-ecs-contention/` (T-ECS-1)
[12-01-seconde-passe-2026-11-18-dix-bancs-neu.md](004-bancs-preparatoires-du-2026-11-18.md)
### B2 — `bench/prep-ecs-masse/` (T-ECS-3)
[12-01-seconde-passe-2026-11-18-dix-bancs-neu.md](004-bancs-preparatoires-du-2026-11-18.md)
### B3 — `bench/prep-ecs-photo-grain/` (T-ECS-5)
[12-01-seconde-passe-2026-11-18-dix-bancs-neu.md](004-bancs-preparatoires-du-2026-11-18.md)
### B4 — `bench/prep-ecs-groupes/` (T-ECS-4)
[12-01-seconde-passe-2026-11-18-dix-bancs-neu.md](004-bancs-preparatoires-du-2026-11-18.md)
### B5 — `bench/prep-ecs-xarch/` (T-ECS-6) : un test de CI, pas un banc de vitesse
[12-01-seconde-passe-2026-11-18-dix-bancs-neu.md](004-bancs-preparatoires-du-2026-11-18.md)
### B6 — `bench/prep-ecs-simd/` (T-ECS-7) : un constat du code machine
[12-01-seconde-passe-2026-11-18-dix-bancs-neu.md](004-bancs-preparatoires-du-2026-11-18.md)
### B7 — `bench/prep-ecs-relations/` (T-ECS-2)
[12-01-seconde-passe-2026-11-18-dix-bancs-neu.md](004-bancs-preparatoires-du-2026-11-18.md)
### B8 — `bench/prep-ecs-positions/` (suite de Q-ECS7)
[12-01-seconde-passe-2026-11-18-dix-bancs-neu.md](004-bancs-preparatoires-du-2026-11-18.md)
### B9 — `bench/prep-ecs-classique/` (T-ECS-9)
[12-01-seconde-passe-2026-11-18-dix-bancs-neu.md](004-bancs-preparatoires-du-2026-11-18.md)
### `bench/prep-grande-maquette/` (DEC-181)
[12-01-seconde-passe-2026-11-18-dix-bancs-neu.md](004-bancs-preparatoires-du-2026-11-18.md)
### `bench/prep-monde-cle/` (troisième passe : T-MON-1, DEC-217)
[12-01-seconde-passe-2026-11-18-dix-bancs-neu.md](004-bancs-preparatoires-du-2026-11-18.md)
### Questions ouvertes de la seconde passe (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`)
[12-01-seconde-passe-2026-11-18-dix-bancs-neu.md](004-bancs-preparatoires-du-2026-11-18.md)

## ecs — Second tour (DEC-128) … Ce qui revient à l'architecte
Index : [ecs.md](004-bancs-preparatoires-du-2026-11-18.md)

## Second tour (DEC-128)

Consigne pour l'agent de mesures (rôle `mesures`, modèle `opus` : il modifie le banc). Décision :
DEC-128 (questions 6 et 7 de `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`, réponses (a)). Le banc reste celui de la
première mesure, `bench/prep-ecs/`, avec ses contraintes (aucun `unsafe`, aucune logique du moteur,
aucun nom d'un autre produit, Rust 1.100.0, profil `release`, `apple-m2`, alternance des
cas, contrôles hors chronométrage) ; il passe par la relecture complète et la conformité avant la
mesure (DEC-078), comme la première fois. L'architecte n'écrit rien dans `bench/`.

### Les trois corrections de la maquette T1

Ce sont trois écarts de la maquette au design (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.5, §3.7, §3.8), pas des changements du
design. La forme actuelle de chaque charge **reste mesurée**, sous son nom, à côté de la forme
corrigée : la fiche publie les deux, et la règle lit la meilleure forme de T1, comme au premier tour.

1. **Lecture par handle (A3).** Aujourd'hui, `t1/get` fait : table des entités (génération,
   archétype, ligne) → table archétype → colonne du magasin (`column_of`) → liste des blocs de la
   colonne → bloc → ligne. Correction : la **requête préparée** du design. Une fois par passe (par
   exécution du système, hors de la boucle), la requête construit, pour le type lu, une table
   indexée par archétype qui donne directement la liste des blocs de sa colonne (ou « absent ») ;
   chaque lecture fait alors : table des entités → table préparée → bloc → ligne, génération
   toujours comparée. Nouvelle forme `t1/get-prepared` (et `t1b/get-prepared` : un emprunt partagé
   par bloc, comme aujourd'hui). La construction de la table est chronométrée avec la passe.
2. **Rangement des paquets (A1, A2, A7, B1).** Aujourd'hui, chaque bloc est un `Vec<T>` alloué à
   part. Correction : les blocs d'une colonne sont rangés **côte à côte, par segments** de
   `T3DD_PREP_ECS_SEGMENT_BLOCKS` blocs (réglage du banc, défaut 16, une puissance de deux ; 1
   redonne la forme actuelle) : un segment est un seul `Vec<T>` de capacité fixe, jamais
   réalloué ; un bloc est une plage de lignes de son segment, atteinte par découpage de tranche
   (`split_at_mut`, `chunks_mut`), en Rust sûr ; la colonne grandit d'un segment, jamais par
   réallocation de toute la colonne (D15 tenu) ; les marques, versions et époques restent par bloc.
   Nouvelles formes `t1/slices-raw-segmented` (A1, A2, A7, B1 à chaque fraction) et la même en
   A7. Pour T1-B, seulement si c'est faisable sans `unsafe` avec un emprunt par bloc ; sinon T1-B
   garde ses blocs séparés, et la fiche dit pourquoi (la règle de Q-ECS10 se lit alors sur la forme
   actuelle).
3. **Créations, destructions, ajouts et retraits (A4, A5).** Aujourd'hui, T1 crée une entité à la
   fois et rend tout bloc vidé au-delà du premier (`spare_per_column` = 1). Corrections, comme le
   design : (a) **création par lots** (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.8, `CreationBatch`) : les handles sont pris dans
   l'ordre en une passe sur la table des entités, puis chaque magasin pousse ses lignes d'un coup
   (remplissage du dernier bloc, puis blocs neufs ou de réserve) ; (b) **destruction groupée par
   magasin** : le plan (séquentiel) range les lignes à retirer, puis chaque magasin les retire par
   échange dans un ordre qui ne déplace jamais une ligne déjà retirée ; (c) **mémoire rendue
   seulement à `trim`** : un bloc vidé reste dans la réserve de sa colonne, sans plafond, jusqu'à
   un appel explicite de `trim`, que le banc ne fait qu'entre deux groupes, hors chronométrage ;
   s'applique aussi à la file différée de A4. Nouvelles formes `t1/batch` (A5) et la file de A4
   corrigée sous son nom actuel plus `-kept-blocks`. Attendu, et contrôlé : **0 allocation par
   passe** en régime établi pour T1 en A4 et A5 (build `count-allocations`).

### Le compte des allocations de `hecs` dans la forme de la bascule

La bascule appliquerait nos changements par les `insert` et `remove` directs de `hecs`, pas par son
tampon de commandes (qui alloue 4 fois et réalloue une fois par entité changée en A4 au premier
tour). Le banc ajoute en A4 la forme `hecs/insert-remove` (`World::insert_one`, `World::remove_one`
sur `&mut World`, dans l'ordre de la liste des entités changées) et compte, pour elle et pour
`hecs/one-by-one` et `hecs/batch` en A5, les allocations, réallocations et octets par passe après
échauffement (build `count-allocations`, mêmes réglages qu'au premier tour). Chronométrée aussi :
elle entre dans la règle de structure comme meilleure forme possible de `hecs`.

### Ce qui se remesure

| Question | Parties | Ce qui change par rapport au premier tour |
|----------|---------|-------------------------------------------|
| Q-ECS1, opérations courantes | A1, A2, A3 aux quatre tailles ; A7 à 1 000 000 et 4 000 000, sur 1, 2, 4, 6, 8 threads | formes corrigées (1) et (2) en plus des actuelles |
| Q-ECS1, structure | A4, A5 aux quatre tailles ; allocations | formes corrigées (3), `hecs/insert-remove` |
| Q-ECS2 | B1 (A1, A2, A3, A4 à chaque fraction et sans blocs) | formes corrigées (1), (2), (3) dans B1 aussi |
| Q-ECS3 (1) | B2, à la fraction que donne Q-ECS2 au second tour (½ si rien ne sort du bruit) | aucune |
| Q-ECS4 à 1 % | A6 | aucune (les chiffres à 0 % sortent avec, et sont republiés) |
| Q-ECS10 | A1 sur un thread (T1-B contre T1), B1 (T1-B), A7 (`workers-borrows-only`), E | E mesuré aussi **à la taille par défaut** (½, 64 Kio sur la machine de mesure) en plus des deux tailles extrêmes, pour que la règle se lise à la taille retenue |
| Q-ECS7 (rouvert par DEC-130) | C, aux deux tailles | aucune ; au premier tour, trois colonnes gagnaient la distance à 65 536 au-delà du bruit (1,31 fois), tout le reste dans le bruit : sans le seuil de 1,3 fois, la question n'est plus tranchée |

Les chiffres de Q-ECS5 et Q-ECS6 sortent de E avec Q-ECS10 : publiés comme information, ils ne
changent rien à `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` sauf écart au-delà du bruit, que la fiche signale.

### Ce qui ne se remesure pas

A8 (Q-ECS9 : des comptes de mémoire, que la charge ne change pas), D (Q-ECS8, budget fixé en
rapport à `serde`), F (Q-ECS11, tranché au-delà du bruit),
Q-ECS3 (2) (tranché au-delà du bruit : `ecs.change.default_tracking = chunks`) et Q-ECS4 à 0 %
(tenu au-delà du bruit). Commande : `T3DD_PREP_ECS_PARTS=A1,A2,A3,A4,A5,A6,A7,B1,B2,C,E`. La partie
B2 se lance après B1 si Q-ECS2 change de fraction (`T3DD_PREP_ECS_CHUNK_FRACTION`, « Pièges
connus » de la fiche).

### La règle de décision (DEC-128, lue avec DEC-130)

DEC-128 disait : « si l'écart dépasse encore 10 % sur une opération courante (25 % sur les
créations, destructions, ajouts et retraits), le stockage est pris à `hecs` sans revenir au
mainteneur (DEC-114), sinon le nôtre reste ». **DEC-130 retire ces seuils** ; la règle du second
tour est donc :

1. **Opérations courantes** (A1, A2, A3 aux quatre tailles ; A7 aux deux tailles et cinq nombres de
   threads). Pour chaque ligne, la meilleure forme de T1 (corrigée ou non) contre la meilleure
   bibliothèque admissible (`hecs`, toutes formes) : le banc publie le rapport des médianes, les
   deux écarts interquartiles et le verdict « au-delà du bruit » ou non (DEC-103 : l'écart dépasse
   deux fois le plus grand des deux), **sans seuil relatif**.
2. Si `hecs` est plus rapide au-delà du bruit sur **au moins une** ligne courante, quelle que soit
   la taille du gain, et que T1 ne l'est sur **aucune** : le stockage est pris à `hecs`, sans
   revenir au mainteneur.
3. Si chacun gagne au-delà du bruit sur des lignes différentes : **combinaison d'abord**
   (DEC-130) ; l'agent de mesures le signale, l'architecte conçoit dans `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` la combinaison qui
   garde les deux gains (notre stockage reprenant l'idée de `hecs`, ou `hecs` sous nos couches),
   et elle est représentée au mainteneur avec le design (DEC-107).
4. Si aucune ligne n'est lisible au-delà du bruit en faveur de `hecs` : notre stockage reste.
5. **Structure** (A4, A5) : publiée de même, ligne par ligne, sans seuil ; un gain lisible de
   `hecs` se traite par combinaison (reprendre son idée dans notre application
   des changements, ou, en cas de bascule, appliquer nos changements par `hecs/insert-remove`) ; il
   ne fait pas basculer le stockage à lui seul (DEC-130 fait trancher le stockage par les
   opérations courantes).

### Les autres règles de cette demande, lues avec DEC-130

Partout, l'option plus rapide au-delà du bruit est prise, quelle que soit la taille du gain ; un
écart dans le bruit garde l'option en place (le défaut écrit du design, DEC-128 question 7) et se
remesure ; quand chacune gagne sur un point différent, on cherche à combiner avant de choisir ; les
budgets absolus restent. Le banc publie pour chaque comparaison le rapport, les deux écarts
interquartiles et le verdict de bruit ; ses constantes de seuil relatif (`Q_ECS1_HOT_MARGIN`,
`Q_ECS1_STRUCTURE_MARGIN`, `Q_ECS2_TRAVERSAL_FACTOR`, `Q_ECS2_CHANGES_FACTOR`,
`Q_ECS3_WRITER_FACTOR`, `Q_ECS5_SHARE_OF_THE_LARGEST`, `Q_ECS6_INTERLEAVED_FACTOR`,
`Q_ECS7_THREE_COLUMNS_SPEEDUP`, `Q_ECS10_BORROWS_SHARE`, `Q_ECS11_PAIRWISE_FACTOR`) ne décident
plus rien : le verdict se lit sans elles (elles peuvent rester publiées, pour comparaison avec le
premier tour, marquées comme telles).

| Question | Seuil retiré | Lecture |
|----------|--------------|---------|
| Q-ECS2 | 5 % sur A1 et A2, 10 % sur A4 | la fraction qu'aucune autre ne bat au-delà du bruit sur A1, A2, A3 et A4 ; dans le bruit, ½ ; si une fraction gagne le parcours et une autre A4, combinaison cherchée, sinon le parcours l'emporte (lecture de l'architecte) |
| Q-ECS3 (1) | 10 % sur l'écrivain | la forme dont écrivain plus lecteur aval coûte le moins au-delà du bruit à 1 % et à 10 % devient le défaut ; dans le bruit, la tranche suivie |
| Q-ECS3 (2) | 10 % | non remesuré (tranché au-delà du bruit, même conclusion sans seuil) |
| Q-ECS4 | aucun ; 1 µs à 0 % est un budget absolu, gardé | à 1 %, si un résumé par colonne gagne au-delà du bruit, son idée est reprise dans nos marques |
| Q-ECS5 | 90 % de l'efficacité du plus grand lot | le plus petit lot minimal qu'aucun autre ne bat au-delà du bruit, à chaque taille de bloc ; dans le bruit, 1 (le défaut de `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`) |
| Q-ECS6 | 5 % | l'entrelacement est pris s'il gagne au-delà du bruit, quel que soit le gain |
| Q-ECS7 | 1,3 fois sur deux boucles | trois colonnes si elles gagnent au-delà du bruit ; si chaque disposition gagne une boucle différente, la dérivation offre les deux (combinaison), avec un défaut mesuré ; dans le bruit, une colonne |
| Q-ECS10 | 1 % du temps de la boucle | la forme B reste si son coût (T1-B contre T1 ; emprunts nets de l'envoi en A7 et de l'ordonnancement en E) n'est pas lisible au-delà du bruit ; dès qu'il l'est, la prise du magasin passe au nœud |
| Q-ECS11 | 1,5 fois | non remesuré : (b) est déjà la plus rapide au-delà du bruit |

### Conditions et durée

**À un moment calme si possible** (DEC-128) : lancer d'abord **sans** lever le refus et l'attente
(réglages par défaut de `bench/shared` : la mesure part quand la charge des autres programmes passe
sous 400 %, et attend au plus `T3DD_BENCH_WAIT_LIMIT_SECONDS`, 600 s par défaut) ; si la machine ne
se calme pas, l'agent qui conduit le chantier décide de lancer avec
`T3DD_BENCH_ALLOW_COMPILERS=1 T3DD_BENCH_WAIT_LIMIT_SECONDS=0` (DEC-103), et le résultat le dit.
Un seul banc à la fois ; aucun commit pendant la mesure (DEC-124). Sortie dans un fichier à part,
le premier résultat restant tel quel : `--output bench/resultats/P1/prep-ecs-tour2.json`.

**Durée, estimée, pas mesurée** : le premier tour a pris 18 min 12 s de mesure (toutes les
parties) et 3 min 23 s de builds et de pause. Sans A8, D et F (dont D, à elle seule, environ
5 minutes de builds), avec C (18 cas, rouvert par DEC-130), avec environ 70 cas de plus (formes corrigées, `hecs/insert-remove`, et les 26 cas de
E à une troisième taille), soit à peu près autant de cas qu'au premier tour dans le lancement
principal, le second tour devrait prendre **environ 12 à 16 minutes de mesure,
plus 3 à 4 minutes de builds et de pause, soit 15 à 20 minutes**, plus l'attente d'une machine
calme. L'écriture des formes, leurs tests et la relecture complète ne sont pas comptés.

### Ce qui revient à l'architecte

Le résultat et la fiche à jour ; l'architecte applique la règle ci-dessus et reporte dans
`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` : le stockage retenu (§10, §11, §14, licence de `hecs`), les quatre points de
la question 7, et toute forme corrigée qui serait retenue (par exemple les segments de blocs, qui
deviendraient un réglage du design, avec son défaut et sa provenance) ; puis le design est
représenté au mainteneur (DEC-107).

---

## ecs — Seconde passe (2026-11-18) : dix bancs neufs … Questions ouvertes de la seconde passe (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`)
Index : [ecs.md](004-bancs-preparatoires-du-2026-11-18.md)

## Seconde passe (2026-11-18) : dix bancs neufs

Ajouté le 2026-11-18 par un agent de mesures, à la demande de l'agent qui conduit le chantier
(`docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md` §1.8), sur `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.6, §3.9, §3.12, §3.17.2, §3.18 à §3.21,
§8, §9, §12 et §14 (seconde passe, DEC-151, T-ECS-1 à T-ECS-9, DEC-181).
**Ce qui précède ne change pas** : `prep-ecs` et son second tour gardent leurs questions et leurs
règles. Aucun chiffre ci-dessous n'est une mesure. Le design se retouche peut-être en ce moment : la
fiche suit le texte lu le 2026-11-18 ; un écart avec une version plus récente se signale à
l'architecte, il ne se corrige pas ici.

### Contraintes propres à ces bancs

- **Celles de la seconde passe** de `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md` (« Contraintes
  communes de la seconde passe »), et celles du premier tour de cette page : toolchain 1.100.0,
  `apple-m2`, `criterion` ou `divan`, projet Cargo autonome hors du workspace, `#![forbid(unsafe_code)]`.
- **Machine au repos** (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §14 : « un à la fois, machine au repos ») ; pour B8, **aucun chiffre
  n'est retenu sans machine au repos** : un lancement sous charge se publie comme
  indicatif et se refait.
- **Aucune logique du moteur.** Comme le témoin T1 du premier tour, chaque mécanisme du design que ces
  bancs comparent (version de type, emprunt de magasin, magasin de paires, groupes, photo par bloc,
  opérations en masse) s'écrit en **maquette la plus courte**, en Rust sûr, d'après les phrases du
  design qui le décrivent ; jamais le code d'une crate. La maquette T1 corrigée du second tour de
  `prep-ecs` peut servir de base (le partage de code passe par un dossier commun sous `bench/`, comme
  `bench/shared`), sans que ces bancs deviennent une partie de `prep-ecs`.
- **Un projet par nom** (les noms sont ceux du design), chacun sa commande et son JSON
  dans `bench/resultats/P1/` ; ils se construisent et se mesurent l'un après l'autre, et chaque dossier
  de build s'efface après sa mesure versée (DEC-131).
- **Nombres de threads** : de 1 au nombre de processeurs logiques **lu** (DEC-148) ; le résultat écrit
  le plus grand nombre atteint (12 sur la machine de mesure, ce qui ne dit rien de 96).

### B1 — `bench/prep-ecs-contention/` (T-ECS-1)

| | |
|---|---|
| **Demandé par** | `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.6, §3.9 (« L'emprunt du magasin, une fois par nœud »), §9 (`ecs.borrow.per_task`), §12 |
| **Informe** | `ecs-L4` (version de type lue avant d'être écrite) ; `ecs-L6` (emprunt par nœud, option de build `borrow-per-task` en repli) |

**Question tranchée.** Quand toutes les tâches d'un nœud écrivent le même type, que coûte la ligne de
cache que chacune écrit, et les deux remèdes du design gagnent-ils : lire la version de type avant de
l'écrire (l'écrire seulement si elle diffère), et prendre l'emprunt partagé du magasin **une fois par
nœud** au lieu d'une fois par tâche ?

**Formes.** Version de type : (a) écrite par chaque tâche ; (b) lue puis écrite seulement si elle
diffère ; (c) une case par participant, fusionnée à la barrière. Emprunt du magasin : (d) pris et
rendu par chaque tâche (deux écritures atomiques sur le compteur du magasin, la forme B du premier
tour) ; (e) pris une fois au plan du nœud, rendu à sa fin, les tâches n'empruntant que leurs blocs.

**Charges.** Un nœud de 64 tâches qui écrivent un même type (valeur du design, §12) ; tâches d'un bloc
et de 64 blocs ; threads persistants (comme T1-B), de 1 à tous les processeurs logiques ; la
taille de bloc par défaut du design (½ du cache L1 de données lu).

**Mesures.** Temps d'un nœud (p50, p99) et d'une tâche ; part du temps passée hors du travail utile ;
versions écrites par nœud et par type (compteur, attendu : une en (b) et en (e)).

**Règle de décision, écrite avant la mesure** (lue avec DEC-130) : une forme est retenue si elle
est la plus rapide **au-delà du bruit à tous les nombres de threads** ; si aucune ne l'est partout,
les formes en place du design restent ((b) et (e) : choisies pour les machines de beaucoup de cœurs,
que celle-ci ne montre pas) et se remesurent ; si (d) bat (e) au-delà du bruit à certains nombres de
threads seulement, l'architecte cherche la combinaison (DEC-130). Le résultat publie le nombre de
threads atteint.

**Conçu, non mesurable ici.** 64 cœurs et plus ; plusieurs domaines de cache ou nœuds mémoire ;
x86-64 (ligne de cache et cohérence d'un autre fabricant).

### B2 — `bench/prep-ecs-masse/` (T-ECS-3)

| | |
|---|---|
| **Demandé par** | `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.19 (« Opérations en masse, au niveau du bloc ») |
| **Informe** | `ecs-L5` (opérations en masse et leurs chemins par bloc) |

**Question tranchée.** Détruire, ajouter ou retirer un marqueur ou un composant, créer N entités : la
forme « en masse par requête », avec les chemins rapides du design (blocs d'un archétype entier
rendus à la réserve sans échange ; colonne qui change d'archétype pour un marqueur quand l'archétype
d'arrivée est vide ; création par tranches de bloc), bat-elle les mêmes opérations entité par entité ?

**Charges.** 10⁵ et 10⁶ entités ; trois formes d'archétype (**question ouverte n° 1**) ; un
marqueur (type sans taille) et un composant de 16 octets ; chaque opération en un seul pas.

**Mesures.** ns par entité touchée ; **temps du pire pas** (toute la masse dans un pas, publié) ;
allocations par passe en régime établi (attendu : 0, comme le test `bulk_allocates_nothing`) ;
empreinte du monde obtenu, comparée à celle de la forme par entité (contrôle hors chronométrage).

**Règle de décision, écrite avant la mesure** (DEC-130) : la masse est retenue si elle est plus
rapide au-delà du bruit ; dans le bruit, elle reste (c'est la forme du design) et se remesure ; si la
forme par entité gagne au-delà du bruit sur un cas, l'architecte combine (le chemin par entité pour ce
cas). Le temps du pire pas est publié sans seuil.

### B3 — `bench/prep-ecs-photo-grain/` (T-ECS-5)

| | |
|---|---|
| **Demandé par** | `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.17.2 (« La ligne ou le bloc, choisi par une part étalonnée »), §9 (`ecs.rollback.block_copy_margin`), §12 |
| **Informe** | `ecs-L10` (photo par bloc ou par ligne, étalonnage, photo complète) ; le défaut 1 de `ecs.rollback.block_copy_margin` |

**Question tranchée.** Pour la photo d'un pas, laquelle coûte le moins selon la part de lignes
changées : ranger ligne par ligne, copier le bloc, choisir par bloc (l'hybride : une entrée de bloc si
`part × c_ligne > marge × c_bloc`, `c_ligne` et `c_bloc` étalonnés au démarrage sur un bloc
synthétique), ou copier tout ?

**Charges.** Lignes changées à 0,1, 1, 10, 50 et 100 % (valeurs du design, §12), réparties dans tous
les blocs ; blocs de 16, 64 et 256 Kio (valeurs du design ; ce sont, sur la machine de mesure, ⅛, ½ et
2 fois le cache L1 de données lu — **question ouverte n° 2**) ; dix pas de suite à 100 % ; un nombre
de lignes que le design ne donne pas (**question ouverte n° 2**, proposé : 10⁶, comme A6).

**Mesures.** Temps de la photo et du retour (p50, p99) ; octets rangés par pas ; temps de
l'étalonnage ; résultat du retour identique au bit près quelle que soit la forme (contrôle hors
chronométrage, comme `photo_forms_agree`) ; pour information, l'hybride aux marges 0,25, 0,5, 2 et 4
(bornes du réglage).

**Règle de décision, écrite avant la mesure** (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.17.2, DEC-130) : l'hybride (marge 1) reste
s'il n'est battu **nulle part** au-delà du bruit ; si une forme gagne partout, elle reste seule, par
amendement ; si chacune gagne quelque part sans que l'hybride suive, l'architecte cherche la
combinaison (une autre marge ne change de défaut que par amendement). Le cas à 100 % doit marcher
(toutes les entrées sont des entrées de bloc).

### B4 — `bench/prep-ecs-groupes/` (T-ECS-4)

| | |
|---|---|
| **Demandé par** | `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.19 (« Regrouper par clé, parcourir un seul groupe »), la phase d'une famille (« B4 dit laquelle coûte le moins »), §14 (L7) |
| **Informe** | `ecs-L3`, `ecs-L4` (groupes, `Query::groups`, `Query::group`) ; `ecs-L7` (la profondeur comme clé de groupe, **seulement si** ce banc le justifie) |

**Question tranchée.** Parcourir un seul groupe d'une clé coûte-t-il moins que parcourir tout
l'archétype en filtrant ? La profondeur dans la hiérarchie vaut-elle une clé de groupe pour la
propagation ? La phase d'une famille (« un pas sur n ») se range-t-elle mieux par une clé de groupe
ou par une colonne dense d'un octet comparée ligne par ligne ?

**Charges.** 10⁶ entités en 1 000 cellules (la cellule est la clé) : un groupe, quelques groupes, tous
les groupes un à un, face au parcours filtré ; une hiérarchie de profondeur 1 à 6, propagée niveau par
niveau avec la profondeur en clé, face au parcours filtré par profondeur ; une phase « un pas sur n »
(n : **question ouverte n° 3**) sous les deux formes.

**Mesures.** ns par entité visitée et par passe ; coût d'un changement de groupe (une ligne déplacée) ;
place perdue dans le dernier bloc de chaque groupe.

**Règle de décision, écrite avant la mesure** (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.19, DEC-130) : `group_by` est gardé s'il
gagne au-delà du bruit, sinon retiré par amendement ; la profondeur devient la clé de la propagation
seulement si elle gagne au-delà du bruit (`ecs-L7`), sinon rien ne change ; pour la phase, les deux
formes restent offertes au choix du module, et le banc dit laquelle coûte le moins (publié, pour la
documentation).

### B5 — `bench/prep-ecs-xarch/` (T-ECS-6) : un test de CI, pas un banc de vitesse

| | |
|---|---|
| **Demandé par** | `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.20, §3.21, §8, §12 (« identité entre architectures ») |
| **Informe** | tout type `predicted` ou `replicated` : un échec est **bloquant** |

**Question tranchée.** Après 100 pas du script d'invariance, avec les seules fonctions de `t3dd_math`,
les empreintes par composant sont-elles égales au bit près sur arm64, x86-64 et WebAssembly ?

**Ce qui ne peut pas être préparatoire.** Le test demande `t3dd_math` et le script d'invariance du
monde : du code du moteur, qui n'existe qu'après les lots (`core-L2`, lots de `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`). Il vit donc en
CI, après eux (question ouverte n° 4). Ce qui peut se faire avant la porte, sans code du moteur : une
**maquette** en bibliothèque standard qui intègre des positions `f64` avec les seules opérations que
la norme IEEE 754 arrondit exactement (addition, soustraction, multiplication, division, racine carrée,
sans multiplication-addition fusionnée), puis les mêmes avec les fonctions de la bibliothèque standard
(`sin`, `cos`, `exp`, `ln`, `powf`, `mul_add`) ; empreintes comparées entre les trois cibles. Elle
montre que la première famille est identique et dit lesquelles de la seconde diffèrent : c'est ce qui
justifie la liste fermée que la dérivation refuse (§3.21).

**Règle de décision, écrite avant la mesure** (design) : un bit d'écart sur le test réel bloque
tout type `predicted`. Maquette : la première famille doit être identique au bit près sur les trois
cibles (sinon, défaut de la prémisse, revu avant la porte) ; les écarts de la seconde famille sont
publiés.

**Conçu, non mesurable ici.** x86-64 : seulement en CI ou sur une machine x86-64 (une traduction
d'instructions sur la machine de mesure ne vaut pas preuve, DEC-148) ; WebAssembly : par un moteur
d'exécution WebAssembly, en CI de préférence (question ouverte n° 4).

### B6 — `bench/prep-ecs-simd/` (T-ECS-7) : un constat du code machine

| | |
|---|---|
| **Demandé par** | `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.21, §8 (« largeur des instructions vectorielles ») |
| **Informe** | la ligne T-ECS-7 du design (constat) ; aucune forme du code ne dépend de ce banc |

**Question tranchée.** Les boucles de bloc — tranche brute, tranche suivie, pose de positions `f64`,
somme par paires — se vectorisent-elles pour x86-64 au niveau de base (SSE2) et au niveau x86-64-v3
(AVX2), sans `unsafe` ni `target_feature` dans le code ?

**Méthode.** Les mêmes boucles en Rust sûr (celles du premier tour, B2 et F), compilées sans
exécution pour une cible x86-64 aux deux niveaux (`-C target-cpu=x86-64` et `x86-64-v3`) et pour
aarch64 (`apple-m2`), code machine émis (`--emit asm`) ; par boucle, le compte des instructions
larges (registres de 128 et de 256 bits sur x86-64, NEON sur aarch64, addition de voisins par paires).
La compilation croisée se fait sur la machine de mesure ; elle demande la cible x86-64 du compilateur
(de la place sur le disque, retirée après, DEC-131).

**Règle de décision** : un constat, publié par boucle et par niveau ; une boucle sans
instruction large est signalée à l'architecte, avec le code machine en cause (extrait dans le
résultat, le reste effacé). Aucune vitesse n'est publiée pour x86-64.

**Conçu, non mesurable ici.** La vitesse sur un PC (aucune machine x86-64).

### B7 — `bench/prep-ecs-relations/` (T-ECS-2)

| | |
|---|---|
| **Demandé par** | `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.18 (liens entre entités) |
| **Informe** | `ecs-L3` (magasin de paires et ses index), `ecs-L5` (`relate`, `unrelate`, nettoyage au nœud de plan) |

**Question tranchée.** Le magasin de paires hors archétype, avec son index inverse et le nettoyage au
point d'application, coûte-t-il moins qu'un lien qui fragmente (une paire, un archétype), pour poser
les liens, trouver les sources d'une cible et nettoyer quand la cible meurt ?

**Charges.** 10⁵ entités qui visent la même cible, puis la cible détruite, sous les règles
`remove` et `destroy_source` de `ecs.relation.on_target_destroyed` (§9 ; `keep_dangling` ne nettoie
rien, publiée pour information).

**Mesures.** Temps de pose des 10⁵ liens, de la liste des sources, du nettoyage ; nombre d'archétypes
créés ; mémoire ; allocations par passe.

**Règle de décision, écrite avant la mesure** (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.18, DEC-130) : le magasin de paires est
gardé s'il gagne au-delà du bruit ; s'il perd sur un point, on combine ; dans le bruit, il reste (forme
du design, qui ne fragmente pas les archétypes) et se remesure.

### B8 — `bench/prep-ecs-positions/` (suite de Q-ECS7)

| | |
|---|---|
| **Demandé par** | `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.12, §8 (ligne « Cellules entières plus décalage `f32` »), §12 |
| **Informe** | `ecs-L2` (une disposition « champs séparés » offerte par la dérivation, ou non) ; `ecs-L7` (propagation) |

**Question tranchée.** Les positions du monde en `f64` : une colonne (`[f64; 3]` par ligne, la forme
en place), trois colonnes, ou une cellule entière (`i64` × 3) plus un décalage `f32` — laquelle est la
plus rapide, boucle par boucle ?

**Charges.** Intégration, distance à un point avec comptage sous un seuil, propagation (parent ×
local), publication (positions `f32` relatives à la caméra écrites dans un tampon contigu, comme M9
de `prep-maths` et C3 du premier tour) ; 65 536 et 1 048 576 positions ; un thread. Exactitude de la
forme cellule face à `f64` (écart maximal, en mètres et en ULP), publiée.

**Règle de décision, écrite avant la mesure** (DEC-130 ; Q-ECS7 relue) : sur **chaque boucle**,
la forme la plus rapide au-delà du bruit ; si elles se partagent les boucles, la dérivation offre deux
formes au choix du composant, avec un défaut mesuré ; dans le bruit, une colonne. La forme cellule est
**comparée, pas une forme du design** : **question ouverte n° 5**.

### B9 — `bench/prep-ecs-classique/` (T-ECS-9)

| | |
|---|---|
| **Demandé par** | `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §8 (T-ECS-9), §12 |
| **Informe** | rien n'est décidé : un point de référence avec la littérature |

**Question tranchée.** Où se placent nos mesures face aux charges classiques des bancs d'ECS publiés ?

**Charges.** Les charges de `ecs_bench_suite` (six en sont connues : insertion de 10 000 entités,
parcours simple, parcours fragmenté, ordonnancement, calcul lourd, ajout et retrait ; la septième et
les paramètres de chacune se relèvent dans son dépôt à l'écriture du banc, avec sa licence : on
reprend ses charges, pas son code, sauf licence admise) ; candidates : `hecs`
0.11.2, la maquette T1 corrigée du second tour de `prep-ecs`, et le témoin « `hecs` + nos marques »
(T-ECS-9).

**Règle** : **aucun seuil** ; le tableau est publié.

### `bench/prep-grande-maquette/` (DEC-181)

| | |
|---|---|
| **Demandé par** | `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.20 (« Un monde ne contient pas tout un document »), §12 ; `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.20 (charge différée), §12 |
| **Informe** | `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §14 : un levier décidé par amendement s'il le faut (ne pas garder de `GlobalPlacement` à part pour une racine immobile) ; la règle de projection partielle de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` |

**Question tranchée.** Un monde tient-il 10⁶ et 10⁷ entités placées quand seule une part du document
est projetée — quelle mémoire, quel temps de propagation ? Et quelle erreur fait une position `f32`
relative à la caméra, loin de l'origine, face à `f64` ?

**G1 — mémoire et propagation.** Maquette en colonnes, aux tailles du design : `Placement` (56
octets) et `GlobalPlacement` (64 octets) par entité placée (§3.12) ; un document de D objets,
D ∈ {10⁶, 10⁷} ; une part projetée et une forme de hiérarchie que le design ne donne pas (**question
ouverte n° 6** ; proposé : 1, 10 et 100 % projetés ; des racines et trois niveaux). Mesures : octets
résidents par entité et au total ; temps d'une passe de propagation quand 0, 1 et 100 % des entités
bougent ; avec et sans le levier (racine immobile sans `GlobalPlacement` à part). **Garde-fou
(DEC-148)** : le banc lit la mémoire physique et refuse une taille dont l'estimation passe une part
d'elle (proposé : un quart), et le dit ; il ne suppose jamais la mémoire de la machine de mesure.

**G2 — précision.** Positions à 10 km, 100 km et 6 400 km de l'origine (valeurs du design) ; caméra à
1 m, 100 m et 10 km de l'objet (proposé) ; formes : (a) différence en `f64` puis conversion en `f32`
(la forme du design) ; (b) différence de deux `f32` absolus (le témoin naïf). Erreur face à la
différence exacte : maximum et p99, en mètres et en ULP de la distance relative. L'ordre de grandeur
attendu (environ 1 mm de pas à 10 km en `f32` absolu) est un calcul ; le banc le mesure.

**Règle de décision.** Le design n'en donne aucune, au-delà de « un levier, décidé par amendement s'il
le faut » : **question ouverte n° 6**. Lecture proposée, à confirmer par l'architecte avant la mesure :
G1 publié ; le levier est proposé à l'amendement s'il réduit la mémoire par entité (un compte, pas une
durée) sans ralentir la propagation au-delà du bruit. G2 : la forme (a) doit rester sous une ULP de la
distance relative (sinon, défaut, revu avant la porte) ; la forme (b) est publiée.

**Conçu, non mesurable ici.** Ce qui dépasse la mémoire de la machine (10⁸ entités) ; x86-64.

**Sorties et nettoyage.** `bench/resultats/P1/prep-grande-maquette.json` ; aucun jeu de données gardé.

### `bench/prep-monde-cle/` (troisième passe : T-MON-1, DEC-217)

Ajouté le 2026-11-18 par un agent de mesures, à la demande de l'agent qui conduit le chantier
(`docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md` §1.8), sur `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` au commit `920ae5c` : §3.19 (« Regrouper par
clé », « Un seul index de cases »), §3.22.1, §4 (`CellKey`), §8 (ligne T-MON-1), §12 (ligne « clé de
cellule ») et §14 (L3) ; sur T-MON-1 (`docs/regles/03-techniques-de-pointe/00-sommaire.md`), DEC-217 et DEC-130
(« Choix du mainteneur » des specs). Aucun chiffre
ci-dessous n'est une mesure.

| | |
|---|---|
| **Demandé par** | `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.22.1 (« le banc `prep-monde-cle` confirme ou fait changer par amendement »), §8 (T-MON-1), §12 ; DEC-217 |
| **Informe** | `ecs-L3` (« réponses de `prep-monde-cle` » : la forme de `CellKey`, ses deux largeurs, son ordre) ; l'index de cases du monde (§3.19), que les groupes d'un composant de case rangent par `CellKey` |
| **Commande proposée** | depuis la racine du dépôt : `cargo run --manifest-path bench/prep-monde-cle/Cargo.toml --target-dir target/bench/prep-monde-cle --` ; parties choisies par `T3DD_PREP_MONDE_CLE_PARTS` (défaut : toutes) |
| **Sortie** | `bench/resultats/P1/prep-monde-cle.json` |

**Ce qui est en place, avant la mesure.** La clé tient en **64 bits** par défaut, découpés **6/20/18/20**
(niveau, x, y, z) ; l'option de compilation `cell-key-128` la passe à **128 bits**, découpés
**8/40/40/40** (DEC-217, `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.22.1). L'index rangé par clé est une **table triée** (§3.19 :
« une recherche dans une petite table triée ») ; les groupes se rangent dans l'ordre du mot (niveau
d'abord, puis x, y, z) ; un ordre en courbe de Morton n'entre que si ce banc le justifie (§3.22.1). Ce
banc ne change rien de lui-même : il confirme ce défaut ou le rouvre, et un changement passe par un
amendement de `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` (DEC-217).

**Questions tranchées.** Q-MC1 : la clé de 128 bits coûte-t-elle plus que celle de 64 bits, et où ?
Q-MC2 : la table triée ou une table de hachage, pour trouver une cellule et parcourir les cellules
dans l'ordre ? Q-MC3 : l'ordre de Morton range-t-il mieux la table triée que l'ordre du mot ?

**Ce qu'il ne mesure pas.** Le parcours des entités d'un groupe (`prep-ecs-groupes`, B4) ; la précision
des positions loin de l'origine (`prep-grande-maquette`, G2 ; `prep-monde-precision` en P6) ; le
chargement des cellules (P6) ; des lectures de l'index par plusieurs threads à la fois.

#### Maquettes et candidates

Aucune logique du moteur (contraintes de la seconde passe, plus haut) : la clé s'écrit en
**maquette la plus courte**, en Rust sûr, d'après les phrases du design (§3.22.1, §4) : un mot `u64`
ou `u128` ; une construction `new(niveau, x, y, z)` qui refuse une coordonnée hors des bits ; des
lectures par champ ; l'ordre du mot comme ordre de la clé. Les coordonnées signées sont rangées
**décalées** (la valeur plus la moitié de la plage du champ), pour que l'ordre du mot soit celui des
coordonnées (question n° 1, **tranchée** par `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.22.1 : décalées).

| Forme | Ce qui la porte dans ce banc | Rôle |
|-------|------------------------------|------|
| clé de 64 bits, 6/20/18/20 | maquette, `u64` | en place (DEC-217) |
| clé de 128 bits, 8/40/40/40 | maquette, `u128` | l'option `cell-key-128` |
| table triée | deux colonnes : les clés triées, puis les valeurs, dans le même ordre ; recherche par `binary_search` de la bibliothèque standard | en place (§3.19) |
| table triée, recherche par plage | la même table ; pour une rangée de cellules voisines, une seule recherche, puis une lecture en suite tant que la clé reste dans la rangée | la meilleure forme de la table en streaming : la table de hachage n'a pas d'équivalent |
| table de hachage | `hashbrown` 0.17.1 (options de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §10), hachage `rustc-hash` 2.1.3 : la `FastMap` de `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.4, aucun paquet de plus pour le moteur | candidate |
| table de hachage, `foldhash` | `hashbrown` avec `foldhash` 0.2.0 à graine fixe (la `SeededMap` de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`) | **pour information** : les clés de cellule sont choisies par le moteur, la `FastMap` est la forme qui s'appliquerait |
| témoin T0, sans recherche | la même boucle qui fabrique les clés demandées et les additionne, sans rien chercher | le plancher : le coût de la boucle elle-même, publié à côté de chaque ligne |
| témoin dense | une grille indexée directement par (x, y, z) dans la boîte du jeu de clés | **pour information**, borne haute de la recherche ; seulement pour les jeux de clés qui sont des boîtes (S et V ci-dessous) |

Valeur rangée avec chaque clé : **une plage de blocs, deux `u32` (premier bloc, nombre de blocs), 8 octets**
(question n° 2, **tranchée** par `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.22.1 ; la case de la table compte ces 8 octets en K1 et K2).
Versions de `hashbrown`, `foldhash` et `rustc-hash` : celles de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §10 ; l'auteur du banc refait
`cargo deny check licenses bans sources` avec le `deny.toml` du dépôt et l'écrit dans la fiche.

#### Jeux de clés (10⁶ cellules ; question n° 3 tranchée par `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §12 : retenus tels quels)

| Jeu | Contenu | Pourquoi |
|-----|---------|----------|
| S « surface » | 1 000 × 1 000 cellules au niveau 0, y = 0, x et z de −500 à 499 | un monde ouvert à plat ; les coordonnées négatives et positives se côtoient |
| V « volume » | 100 × 100 × 100 cellules au niveau 0, de −50 à 49 sur chaque axe | un monde en volume (espace, sous-sol) |
| H « hiérarchie » | quatre niveaux sur la même surface, cellules deux fois plus grandes à chaque niveau : côtés 866, 433, 217 et 109, soit 996 415 cellules | des cases emboîtées, comme le veut la clé (niveau, x, y, z) |

Les trois jeux sont les mêmes pour les deux largeurs et toutes les formes ; les requêtes et la
trajectoire sont tirées d'une **graine fixe**, écrite dans le résultat. Une seconde copie de chaque jeu,
décalée près du bord de la plage de 64 bits, sert aux contrôles d'exactitude seulement (pas au
chronométrage).

#### Partie K1 — recherche d'une cellule (Q-MC1, Q-MC2)

Un thread. Trois formes d'accès :

| Forme | Ce qu'elle fait |
|-------|-----------------|
| streaming | un point suit une trajectoire fixe (graine), à 0,1 et à 2 cellules par pas ; à chaque pas, il cherche toutes les cellules à moins de r = 8 cellules de lui (17 × 17 en S et à chaque niveau de H, 17 × 17 × 17 en V), dans l'ordre x, puis y, puis z ; 10 000 pas |
| aléatoire | 10⁶ requêtes tirées uniformément parmi les cellules présentes, en ordre mélangé |
| aléatoire, mi-absentes | 10⁶ requêtes, une sur deux vers une cellule absente (dans la boîte élargie d'un quart) |

**Mesures.** ns par recherche et recherches par seconde (l'inverse), pour chaque largeur, chaque
forme de table, chaque forme d'accès et chaque jeu de clés ; le témoin T0 à côté de chaque ligne.
Contrôle hors chronométrage : toutes les formes rendent les mêmes valeurs pour les mêmes requêtes.

#### Partie K2 — mémoire (Q-MC1, Q-MC2, publiée)

Pour chaque largeur et chaque forme, les 10⁶ cellules rangées : (a) le compte exact, en octets par
cellule (capacité × taille d'une case pour la table triée ; taille de l'allocation rendue par
`hashbrown` pour la table de hachage, cases de contrôle comprises) ; (b) la mémoire résidente avant et
après la construction (`memory-stats` 1.2.0, comme A8 de `prep-ecs`). La taille d'une case de chaque
table est publiée : une clé de 128 bits est alignée sur 16 octets, ce qui fait grandir aussi la case
de la valeur qui l'accompagne. Une table construite pour 10⁶ cellules d'un coup, et la même construite
par les entrées du streaming de K5.

#### Partie K3 — tri et parcours dans l'ordre (Q-MC1, Q-MC2)

(a) Trier 10⁶ clés par `sort_unstable` de la bibliothèque standard, partant d'un ordre mélangé, puis de
l'ordre d'arrivée du streaming (presque trié) ; 64 contre 128 bits. (b) **Parcourir toutes les clés dans
l'ordre** (ce que fait `Query::groups()`, qui rend les groupes dans l'ordre des clés, §3.19) : la table
triée se lit en suite ; la table de hachage rassemble ses clés, les trie, puis les lit. Mesures : ns par
clé. Contrôle hors chronométrage : l'ordre obtenu est celui des quadruplets (niveau, x, y, z) comparés
champ par champ, coordonnées négatives comprises.

#### Partie K4 — ordre de Morton (Q-MC3)

La table triée rangée dans l'ordre de Morton (les bits de x, y et z entrelacés, niveau d'abord), en Rust
sûr, sans instruction propre à un processeur. Mesures : (a) ns par clé pour fabriquer la clé de Morton,
64 et 128 bits ; (b) K1, formes streaming et aléatoire, sur la table triée en ordre de Morton contre la
même en ordre du mot, la fabrication de la clé demandée **comprise** dans le temps de chaque recherche ;
(c) K3 (b) dans les deux ordres. La table de hachage n'est pas concernée (son ordre ne compte pas).

#### Partie K5 — cellules qui entrent et qui sortent (Q-MC2, structure)

Le point de K1 garde chargées toutes les cellules à moins de R cellules de lui, R choisi pour que
l'ensemble chargé fasse environ 10⁶ cellules (R = 500 sur une surface : 1 001² ≈ 1,0 × 10⁶, proposé). À chaque
pas, les cellules qui entrent sont ajoutées, celles qui sortent retirées : dans la table triée, par
**une fusion par pas** (les entrées triées, les sorties marquées, une passe) ; dans la table de hachage,
par ajouts et retraits. Aux deux vitesses de K1, 10 000 pas. Mesures : ns par cellule entrée ou sortie ;
temps d'un pas (p50, p99) ; allocations par pas en régime établi. Ajouté par cette fiche : le design ne le
nomme pas (question n° 4, **tranchée** par `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §12 : mesurée et publiée, combinaison si la table de hachage gagne sur K5 seul).

#### Protocole

- Contraintes de la seconde passe de cette page et de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` : Rust 1.100.0, profil `release` du
  workspace recopié (`lto = "fat"`, `codegen-units = 1`, `panic = "abort"`), `apple-m2`, sans
  instrumentation, projet Cargo autonome hors du workspace, `#![forbid(unsafe_code)]`.
- **Machine au repos demandée** ; sinon, la levée du refus est décidée par l'agent qui conduit le
  chantier (DEC-103), et le résultat le dit, charge avant et après.
- `divan` 0.1.21 ou `criterion` 0.8.2 ; **au moins 10 échantillons** par cas, chaque échantillon une
  passe complète de la charge ; échauffement exclu (une passe au moins, durée écrite dans la fiche du
  banc) ; **cas joués en alternance** (64 et 128 bits, table triée et table de hachage), pour qu'une
  dérive de la machine ne tombe pas sur une seule forme ; les tables sont construites hors du
  chronométrage, sauf en K5.
- **Statistique** : médiane, écart interquartile publié ; un écart ne se lit que s'il dépasse **deux fois
  le plus grand écart interquartile** des deux séries comparées (DEC-103). Le résultat publie, pour
  chaque comparaison, le rapport des médianes, les deux écarts interquartiles et le verdict « au-delà du
  bruit » ou « dans le bruit ».
- **Une chose à la fois** : chaque comparaison ne change qu'une variable ; Q-MC1 compare les deux
  largeurs à forme de table, forme d'accès et jeu de clés égaux ; Q-MC2 les deux tables à largeur égale ;
  Q-MC3 les deux ordres sur la seule table triée.
- Le cache de données de premier niveau, la ligne de cache, la taille de page et la mémoire physique
  sont **lus** au départ et écrits dans le résultat (DEC-148) ; aucun paramètre n'en dépend ici.
- **Durée, estimée, pas mesurée** : de l'ordre de 5 à 10 minutes de mesure, plus la construction ;
  l'auteur du banc la remplace par la durée relevée.

#### Règles de décision, écrites avant la mesure (DEC-130)

Partout : l'option plus rapide au-delà du bruit est prise, **quelle que soit la taille du gain**, sans
seuil de 10 % ; dans le bruit, l'option en place reste et se remesure ; quand chacune gagne sur des
lignes différentes, on cherche à combiner avant de choisir. Un compte (octets, allocations) n'a pas de
bruit : il se compare tel quel.

| Question | Lignes lues | Règle |
|----------|-------------|-------|
| Q-MC1, largeur | K1 (toutes les lignes : table, accès, jeu), K3 | (1) si la clé de 128 bits n'est plus rapide au-delà du bruit sur **aucune** ligne, le défaut de 64 bits est **confirmé** ; ce que coûte l'option `cell-key-128` (rapport des médianes, octets par cellule) est publié, sans seuil, pour sa documentation ; (2) si elle est plus rapide au-delà du bruit sur **au moins une** ligne et la clé de 64 bits sur **aucune**, le défaut est **rouvert** : l'architecte écrit l'amendement, avec la mémoire de K2, et le design revient au mainteneur (DEC-107, DEC-217) ; (3) si chacune gagne sur des lignes différentes, l'architecte cherche la combinaison ; d'ici là, 64 bits reste |
| Q-MC2, structure | K1 et K3 (b) : les opérations courantes ; K5 : la structure | à largeur de 64 bits (le défaut ; les lignes de 128 bits sont publiées) : la table triée est lue dans sa meilleure forme (point par point ou par plage). (1) Si la table de hachage est plus rapide au-delà du bruit sur **au moins une** ligne courante et la table triée sur **aucune**, la table de hachage (la `FastMap` de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`) entre par amendement ; (2) si la table triée gagne ou si tout est dans le bruit, elle reste ; (3) si chacune gagne sur des lignes différentes (par exemple la table de hachage en accès aléatoire, la table triée en streaming ou dans le parcours ordonné), **combinaison d'abord** : l'architecte la conçoit dans `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` ; (4) K5 est publié ; un gain de la table de hachage sur K5 seul ne change pas la structure, il se traite par combinaison (même lecture que la règle de structure du second tour de `prep-ecs`) ; (5) K2 est publiée et ne décide rien seule (question n° 5, **tranchée** par `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §12) |
| Q-MC3, ordre de Morton | K4 (b) et (c), table triée, 64 bits | l'ordre de Morton entre par amendement s'il est plus rapide au-delà du bruit en streaming sur S **et** sur H, et plus lent au-delà du bruit sur **aucune** autre ligne de K4 ; s'il gagne le streaming et perd ailleurs, l'architecte cherche la combinaison ; sinon, l'ordre du mot reste. Si Q-MC2 retient la table de hachage, Q-MC3 ne se lit que sur le parcours ordonné |

Contrôles qui arrêtent la lecture s'ils échouent (défaut de la maquette, corrigé avant toute
conclusion) : les mêmes valeurs rendues par toutes les formes ; l'ordre de K3 égal à celui des
quadruplets ; aucune clé hors de ses bits acceptée par `new`.

#### Machine et plateformes (DEC-148)

Le banc tourne sur **arm64**, sur la machine de mesure du moment : ses chiffres ne valent que pour elle.
**Conçu, non mesurable ici** : la vitesse sur **x86-64** (une autre mémoire cache, un autre coût du
hachage et des mots de 128 bits), à mesurer sur une machine x86-64 ; **WebAssembly**, où un mot de
128 bits n'a pas d'instruction à lui et se calcule en deux mots de 64 bits ; les consoles et les
téléphones. Ce que la CI couvre déjà, et seulement cela : l'**ordre** de la clé identique sur arm64 et
x86-64 (`cell_key_orders_same_any_machine`, L3, joué sur les trois systèmes de la CI, et l'étape
`ecs-options` de `core-LT7`, qui construit et teste la crate avec `cell-key-128`) ; ce test dit que
l'ordre est le même, pas ce qu'il coûte.

**Sorties et nettoyage (DEC-131).** Le résultat JSON seul ; les jeux de clés sont fabriqués en mémoire
à chaque lancement, aucun n'est gardé ; le dossier de build du banc s'efface après la mesure versée.

#### Questions (`prep-monde-cle`), tranchées par `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` (§3.22.1 et §12, troisième passe)

Réponses : (1) rangement **décalé** ; (2) une **plage de blocs**, deux `u32`, 8 octets ; (3) jeux S, V,
H, r = 8, vitesses 0,1 et 2 **retenus** ; (4) K5 **mesurée et publiée**, combinaison si la table de
hachage gagne sur K5 seul ; (5) la mémoire est **publiée**, elle ne décide pas ; (6) « tableau » est la
**table triée** de §3.19, la grille dense reste un témoin pour information. Les questions telles que la
fiche les posait :

1. **Rangement des coordonnées signées.** Le design dit « entiers signés, rangés dans un seul mot » et
   « l'ordre total de la clé : le mot rangé ». Rangées telles quelles (complément à deux), les
   coordonnées négatives se classent après les positives : l'ordre reste total et le même partout,
   mais x = −1 et x = 0 ne sont plus voisins dans la table. Recommandé : le rangement décalé de la
   maquette, où l'ordre du mot est celui des coordonnées, ce qui garde voisines dans la table les
   cellules voisines dans le monde. À confirmer dans `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.22.1.
2. **La valeur rangée avec la clé** : un `u32` (le rang d'un groupe) est-il la bonne taille, ou l'index
   range-t-il autre chose (une liste de blocs, une plage) ? Elle change la taille d'une case, donc K2
   et un peu K1.
3. **Les jeux de clés et la forme d'accès** : les trois jeux (surface, volume, hiérarchie), le rayon
   r = 8 et les deux vitesses sont proposés par cette fiche ; le design ne donne que
   « 10⁶ cellules ».
4. **K5, les cellules qui entrent et qui sortent** : le design nomme recherche, mémoire et tri, pas la
   mise à jour ; or une table triée paie chaque entrée par une fusion, une table de hachage non.
   Recommandé : la mesurer, et la lire comme ci-dessus (publiée ; combinaison si elle s'oppose aux
   recherches).
5. **La mémoire entre-t-elle dans Q-MC2 ?** Le design n'a pas de budget de mémoire pour l'index.
   Lecture proposée : publiée seulement ; DEC-130 tranche sur la vitesse. Si la table de hachage gagne
   la vitesse au prix de plusieurs fois la mémoire, l'architecte le dit dans l'amendement.
6. **« Tableau »** : la fiche lit « tableau » comme la table triée du design (§3.19). Si le design
   voulait dire une grille dense indexée directement (une fenêtre qui suit le point, sans recherche),
   le témoin dense devient une candidate, et ses règles se relisent.

### Questions ouvertes de la seconde passe (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`)

1. **B2** : quelles sont les « trois formes d'archétype » de ce banc ? Le design ne les nomme pas.
   Lecture proposée : un archétype entier visé ; une part d'un archétype ; plusieurs archétypes.
2. **B3** : les blocs de 16, 64 et 256 Kio sont-ils des tailles fixes, ou des fractions du cache lu
   (⅛, ½, 2), comme le veut la règle de taille de bloc (DEC-105, DEC-148) ? Et combien de lignes ?
3. **B4** : quelle valeur de n pour la phase « un pas sur n », et quelle forme de hiérarchie pour la
   profondeur de 1 à 6 ?
4. **B5** : le test réel est-il un test de CI après `core-L2` et les lots de `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` (seul possible :
   il demande `t3dd_math`), et la maquette en bibliothèque standard part-elle avant la porte ?
   Recommandé : les deux. Qui ajoute le travail de CI (x86-64 et WebAssembly), et sur quel moteur
   d'exécution WebAssembly ?
5. **B8** : si la cellule entière plus décalage gagne au-delà du bruit, la forme est-elle rouverte
   (DEC-130), ou reste-t-elle « comparée, non retenue » (§8) ? Recommandé : rouverte par amendement,
   jamais d'office.
6. **`prep-grande-maquette`** : la règle de décision (lecture proposée ci-dessus), la part projetée, la
   forme de la hiérarchie et les distances de la caméra.

## Demande de bancs — design `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` (P1)

Date : 2026-11-17. Demandeur : l'architecte de `002-boucle-d-image/001-frame-sommaire-et-validation.md`. Destinataire : l'agent qui conduit
le chantier, qui confie l'écriture à un agent de mesures (`opus` pour écrire le banc).

Règles communes (`docs/regles/03-techniques-de-pointe/00-sommaire.md`, « Mesurer avant la porte » ;
`bench/README.md`) : projet Cargo autonome hors du workspace, toolchain 1.100.0 (DEC-118),
édition 2024, `unsafe_code = "forbid"`, aucune logique du moteur, aucun nom d'un autre produit, un seul banc
à la fois sur la machine, profil release **au niveau de CPU de la machine de mesure**, lu sur elle
et non supposé (DEC-148 ; `docs/regles/05-criteres-chiffres.md`, règle 3 ;
`docs/regles/08-machine-de-reference.md` : `apple-m2` sur le M2 Max de la mesure actuelle), build
**sans** instrumentation, secteur branché, mode d'énergie le plus performant, applications fermées,
état thermique relevé avant et après, médiane et dispersion publiées, jamais le meilleur
essai. Chaque série écrit un JSON avec la machine, la commande exacte et le commit. Le banc
partage la partie « machine » commune de `bench/shared` (provenance, conditions, règle de bruit).
*Corrigé le 2026-11-19 : cette demande écrivait toolchain 1.99.1, niveau de CPU `apple-m1` (celui
du dépôt) et la partie machine de `bench/prep-maths/`. La mesure versée en `838186d` a tourné en
`apple-m1` ; le banc sera corrigé pour lire le niveau de la machine.*

Ce qui exige du code du moteur n'est **pas** ici : c'est un banc annoncé par le design
(`bench/scene-immobile-cpu`, `bench/frame-pipeline`, §12 du design), mesuré après
l'implémentation.

---

## Banc préparatoire `bench/prep-frame-attente/`

But : choisir, par la mesure, comment le conducteur de frame attend une échéance sur macOS
sans attente active ni verrou, et ce que coûte son réveil par un autre thread. Seuls des
appels de la bibliothèque standard et de deux bibliothèques tierces sont mesurés.

### Candidates

| Id | Attente jusqu'à une échéance | Réveillable par un autre thread ? | Remarque lue dans le source (2026-11-17) |
|----|------------------------------|:---:|-------------------------------------------|
| W1 | `std::thread::park_timeout(échéance − maintenant)` | oui (`Thread::unpark`) | 1.99.1, commit `58cf8f9c35` : sémaphore de libdispatch, attente avec délai relatif ; `unpark` = un échange atomique, et un signal du sémaphore seulement si le thread dort |
| W2 | `std::thread::sleep(échéance − maintenant)` | non | `nanosleep` sur les systèmes d'Apple (même commit) ; témoin |
| W3 | W1 jusqu'à `échéance − marge`, puis boucle `std::hint::spin_loop()` qui relit `Instant::now()` et une valeur atomique « réveil demandé » | oui | marges : 25, 50, 100, 200, 500 µs |
| W4 | `spin_sleep` 1.3.3 (`SpinSleeper::default()`, puis `SpinStrategy::SpinLoopHint`) | non | défaut lu dans le source : précision supposée 125 µs, et sous macOS la boucle finale **cède le cœur** (`yield_now`), ce qu'Apple déconseille (une cession peut durer jusqu'à 10 ms) : mesurer les deux stratégies |

Hors banc, et pourquoi : `std::thread::sleep_until` (qui passe par l'attente absolue du
noyau d'Apple) est instable sur 1.99.1 (`thread_sleep_until`, issue 113752 ; erreur E0658
constatée) ; l'attente absolue du noyau appelée directement et la politique de thread « à
contrainte de temps » demandent un appel C (`unsafe`), interdit dans un banc. Si W1 et W3
manquent tous deux la règle Q-W1, la question remonte au design (crate-frontière, DEC-083),
pas au banc.

Licences à contrôler sur toute la chaîne par l'agent de mesures, options comprises :
`spin_sleep` 1.3.3 (Apache-2.0 ; sous Windows seulement : `windows-sys`) ; pour lire le temps
CPU d'un thread ou du processus, `cpu-time` 1.0.0 (MIT/Apache-2.0) ou la lecture par `ps`
depuis le script du banc, au choix de l'agent de mesures.

### Partie A — précision et coût d'une attente

Charges :

- A-repos : machine au repos, un seul thread qui attend ;
- A-charge : 8 threads de calcul pur (boucle arithmétique, aucune allocation) qui occupent la
  machine, plus le thread qui attend ;
- A-charge-12 : 12 threads de calcul, plus le thread qui attend (tous les cœurs pris).

Échéances : relatives de 0,5 ; 1 ; 4 ; 8,333 ; 16,667 ; 33,333 ; 100 ms ; et **sur une
grille absolue** à 60, 120, 144 et 240 Hz pendant 60 s (aucune cadence d'écran n'est supposée, DEC-105) (l'échéance n+1 est `t0 + (n+1)·pas`, en
entiers de nanosecondes : la dérive se voit).

Relevés par candidate, échéance et charge : retard au réveil (`Instant::now()` au retour −
échéance) en p50, p90, p99, p99,9 et maximum ; réveils en avance (avant l'échéance) et leur
nombre ; temps CPU consommé par le thread qui attend, par seconde ; pour W3, la part du temps
passée à tourner.

### Partie B — réveil par un autre thread

Un thread « conducteur » attend sans échéance ; un thread « worker » le réveille.

| Id | Réveil |
|----|--------|
| B1 | `Thread::unpark` (attente par `park`) |
| B2 | `std::sync::mpsc::sync_channel(n)` : `try_send` puis `recv_timeout` chez le conducteur (témoin : lu dans le source, l'envoi vers un récepteur en attente prend un verrou) |
| B3 | `Mutex` + `Condvar` (témoin classique) |

Relevés : latence du réveil (de l'appel de réveil à la reprise du conducteur) p50, p99,
p99,9, maximum ; coût **côté réveilleur** en ns par appel, conducteur endormi et conducteur
éveillé ; avec le réveilleur sur un thread chargé et non chargé ; 10⁵ réveils par série.

### Partie C — le coût d'un processus qui dort

Un processus dont un seul thread attend, par W1, des échéances périodiques de : aucune
(attente sans fin), 10 s, 1 s, 100 ms, 16,667 ms, 8,333 ms. Relevés sur 60 s : temps CPU du
processus par seconde ; réveils du processus par seconde vus du système (`top -l` colonne des
réveils au repos, ou l'équivalent que l'agent de mesures retient et décrit). Cette partie
donne le coût d'un réveil sur la machine, qui sert à vérifier le seuil proposé pour C-5.

### Partie D — débit mémoire du processeur (seconde passe : B4)

But : chiffrer en temps ce que le design chiffre en octets (§3.9 : la voie « processeur à
chaque image » parcourt 152 octets par entité en mouvement, la publication écrit 64 octets par
entité changée). Code de pure bibliothèque standard, aucune logique du moteur.

- D1 : relire deux tableaux SoA (précédent, dernier : 52 octets par entité, positions `f64`,
  rotations et échelles `f32`) et écrire un troisième (40 octets), pour 10³, 10⁴, 10⁵, 10⁶
  entités, sur 1 thread, puis sur 4 et 8 threads (plages disjointes, `std::thread::scope`).
- D2 : écrire des enregistrements de 64 octets alignés sur 16 dans des tampons préalloués, à
  partir d'une lecture de 56 octets par entité, mêmes tailles et mêmes nombres de threads.
- Relevés : temps par passe (médiane, dispersion), octets par seconde, et le nombre de threads au
  delà duquel le débit ne monte plus.

Règle (Q-W7) : le temps de la voie « processeur à chaque image » à 10⁶ entités, multiplié par
120 images par seconde, est publié dans le design et dans le rapport de P1 ; la décision « le
rendu interpole sur la carte graphique » est déjà prise par le volume, la mesure dit seulement
à partir de combien d'entités une petite population coûte moins sur le processeur (point de
départ du seuil que P3 mesurera avec la carte graphique). La publication à 10⁶ entités doit tenir
sous 1,5 ms sur tous les workers de frame : sinon, le design le dit avant la porte et propose
l'amendement « colonnes à double tampon » de son §11 avec ce chiffre.

### Questions et règles de décision

| Question | Ce que la mesure tranche | Règle de décision |
|----------|--------------------------|-------------------|
| Q-W1 | méthode d'attente par défaut du conducteur (`frame.wait.method`, `frame.wait.spin_margin_us`) | **W1** si, sur A-repos et A-charge, le retard p99 est ≤ 250 µs et le p99,9 ≤ 1 ms pour toutes les échéances de 1 à 33 ms, et la dérive sur la grille nulle (aucune accumulation). Sinon **W3** avec la plus petite marge qui donne un retard p99 ≤ 50 µs, **à condition** que son coût CPU à 120 Hz reste ≤ 2 % d'un cœur. Sinon, c'est un **défaut ouvert, pas une limite** (`002-boucle-d-image` A22.6 et A22.8, ligne réécrite le 2026-12-21 avant la mesure du lot `frame-attente-mesure`, spec 380) : le banc lit le même budget sur chaque voie de A22.7 (A1, A2, A2', A4') ; la voie qui le tient au moindre coût devient le défaut (lot `frame-attente-precise`) ; aucune ne le tient : la question va au mainteneur, chiffres à l'appui. W4 n'est retenue que si elle bat W3 à coût CPU égal **et** qu'elle peut être interrompue : elle ne le peut pas, elle reste un témoin |
| Q-W2 | la précision de W1 sous charge pleine (A-charge-12) | publiée ; si le p99 dépasse 1 ms, le design note que le thread du conducteur demande la classe de qualité de service la plus haute (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`) et la mesure est refaite avec elle dès que le moyen existe |
| Q-W3 | le réveil du conducteur par la fin d'un lot et par une commande | B1 retenu si sa latence p99 ≤ 50 µs et son coût côté réveilleur ≤ 1 µs conducteur endormi, ≤ 50 ns éveillé ; au-delà, le design réduit les réveils (réveil seulement sur demande, déjà prévu) et publie le chiffre |
| Q-W4 | B2 et B3 face à B1 | témoins : B1 doit être au moins aussi rapide côté réveilleur ; si B2 était plus rapide **et** sans verrou dans le cas mesuré, le design le reconsidère (il ne l'est pas d'après le source) |
| Q-W5 | le coût d'un réveil d'un processus endormi | sert à valider le seuil C-5 du design (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.10 : ≤ 1 réveil par seconde pour tout le processus, 0,1 attendu du socle, le journal étant réveillé par celui qui écrit ; ≤ 1 ms de CPU par seconde sur la machine de mesure) : si le réveil mesuré rend le seuil en temps intenable au nombre de réveils permis, ce seuil en temps est revu au rapport de P1 ; les seuils en comptes ne bougent pas |
| Q-W7 | débit mémoire du processeur (partie D) | voir la règle de la partie D |
| Q-W6 | `spin_sleep` : stratégie « céder le cœur » face à « indication de boucle » | publié pour information : confirme ou infirme, sur la machine, le conseil d'Apple de ne pas céder le cœur dans une attente |

### Ce que le banc ne mesure pas

- l'effet d'une classe de qualité de service sur ces chiffres : la poser demande un appel C
  (aucune bibliothèque sûre lue ne l'offre : `thread-priority` 3.1.1 n'a rien pour les
  classes de macOS, lu dans son source) ; c'est `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` qui en décide ;
- la cadence d'affichage (synchronisation verticale, lien d'affichage du système) : P2.

---

## Seconde passe (2026-11-18) : un banc neuf, un banc partagé, un complément

Ajouté le 2026-11-18 par un agent de mesures, à la demande de l'agent qui conduit le chantier
(`docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md` §1.8), sur `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.16 (points 1, 2, 4 et 7), §9, §10 et
§12. **Ce qui précède ne change pas** : `prep-frame-attente` parties A à D garde ses questions et
ses règles. Aucun chiffre ci-dessous n'est une mesure. Contraintes : celles de la seconde passe de
`docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md` (« Contraintes communes de la seconde passe ») — Rust
1.100.0 (DEC-118, qui remplace la 1.99.1 écrite plus haut), machine au repos demandée, un seul banc
à la fois, aucun commit pendant la mesure (DEC-124), DEC-130, DEC-148, DEC-131.

### Banc lu par ce design — `bench/prep-temps-rationnel/`

La fiche est dans `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md` (« Banc neuf —
`bench/prep-temps-rationnel/` ») : la cadence rationnelle est un type de `t3dd_base`. Ce design en
lit le coût par pas et la dérive sur 24 h pour `frame.sim.rate_hz` et `frame.output.rate_hz` en
`Rate` (§3.16, point 1) ; sa règle est celle de `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §12, que `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §12 reprend.

### Banc neuf — `bench/prep-image-par-image/`

| | |
|---|---|
| **Demandé par** | `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.16, points 2 et 4, et §12 (DEC-181) |
| **Informe** | `frame-L2` (le cycle `lockstep` : « réponses de `prep-image-par-image` ») |
| **Sortie** | `bench/resultats/P1/prep-image-par-image.json` |

**Question tranchée.** Un cycle « image par image » — N pas par image, puis l'image, puis l'attente
de la fin de l'étage de sortie avant les pas suivants ; rien de sauté, rien de rattrapé, aucun temps
abandonné — rend-il la **même sortie au bit près** à chaque lancement, quels que soient le nombre de
workers et la durée de chaque image, sans image sautée sur 10⁵ images ? Et les instants d'un
obturateur, pris aux fins des pas que couvre une image, trouvent-ils chacun leurs deux états voisins ?

**Ce que le banc peut prouver, et ce qu'il ne prouve pas.** Il ne contient pas le conducteur du
moteur : il écrit, en bibliothèque standard seule, la **maquette la plus courte** du cycle tel que
§3.16 le décrit (une boucle, une simulation qui ne lit aucune horloge, un étage de sortie d'essai sur
un thread, une attente par `park` et `unpark`). Il prouve que la méthode tient — une sortie qui ne
dépend que du numéro d'image, une somme dont le résultat ne dépend pas du nombre de workers — et il
chiffre ce qu'elle coûte. Le conducteur réel est prouvé par le test
`lockstep_output_is_a_function_of_image_number` (`frame-L7`).

**Charges et paramètres** (réglages du banc ; les défauts proposés sont marqués *) :

| Paramètre | Valeurs |
|-----------|---------|
| simulation | E entités en colonnes (positions `f64`, vitesses `f32`, comme la partie D), intégrées à chaque pas ; la part parallèle découpée en plages fixes, sommée par paires alignées sur le rang de ligne (la forme (b) de la partie F de `prep-ecs`, dont le résultat ne dépend ni des blocs ni des workers) ; E ∈ {10³, 10⁵}* |
| pas par image | N ∈ {1, 5}* (5 : l'exemple du design, une sortie à `24000/1001` pour un projet à 120 pas par seconde) ; et N = 1 024, la borne de `frame.lockstep.substeps`, sur 10³ images, pour information |
| images | 10⁵ (valeur du design) |
| workers | 1 puis 8 (valeurs du test du design) ; sur une autre machine : 1 puis le nombre de cœurs du niveau le plus rapide, lu |
| durée d'une image | l'étage de sortie dort une durée tirée au hasard entre 0 et deux périodes de l'image ; la graine des durées **change** d'un lancement à l'autre, celle de la simulation ne change jamais |
| obturateur | M instants par image, aux fins des pas qu'elle couvre, M ∈ {1, 4, N}* |
| lancements | deux processus neufs par configuration, plus un à l'autre nombre de workers |
| sortie d'essai | une empreinte de 64 bits par image, sur les bits des positions aux instants demandés, par une fonction de hachage écrite dans le banc (sa définition dans la fiche), jamais par un hachage dont les clés changent d'un processus à l'autre |

**Mesures.** Empreintes égales d'un lancement à l'autre et d'un nombre de workers à l'autre (nombre
d'images qui diffèrent) ; images sautées ; pas joués comparés à N × images (temps abandonné) ;
instants demandés sans leurs deux états voisins ; délai entre la fin de l'étage de sortie et le
premier pas suivant (p50, p99, maximum) et temps CPU du thread qui attend, par seconde ; mémoire des
publications gardées par image (N × E × octets par entité).

**Règle de décision, écrite avant la mesure** (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §12) : empreintes **identiques au bit près**
dans toutes les configurations, **0** image sautée, **0** temps abandonné, **0** instant d'obturateur
sans ses deux états. Un seul écart : défaut de la forme du cycle, revu par l'architecte avant la
porte (`frame-L2` attend). Le délai d'attente et la mémoire gardée sont publiés **sans seuil** (le
mode sert au rendu hors temps réel ; question ouverte n° 1 ci-dessous).

**Conçu, non mesurable ici.** L'identité de la sortie d'une architecture à l'autre (x86-64,
WebAssembly : c'est le test de CI de `prep-ecs-xarch`) ; l'attente de la fin du travail de la carte
graphique (P2) ; une horloge extérieure (`external`).

**Sorties et nettoyage.** Le JSON (empreintes résumées : la première et la dernière, et le nombre
d'images qui diffèrent ; jamais les 10⁵ empreintes) ; aucun fichier d'image n'est écrit.

### Complément de `prep-frame-attente` — partie « Windows et Linux »

| | |
|---|---|
| **Demandé par** | `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.16, point 7 (T-CPU-17, DEC-154), §9 (`frame.wait.method`, `frame.wait.timer_slack_ns`), §10 |
| **Informe** | aucun lot : **conçue, non mesurée** tant qu'aucune machine Windows ou Linux n'existe ; le jour où elle tourne, les défauts de `frame.wait.method` et `frame.wait.timer_slack_ns` sur ces systèmes |
| **Sortie, le jour où elle tourne** | `bench/resultats/P<n>/prep-frame-attente-windows.json` et `…-linux.json`, avec la machine ; jamais un chiffre de macOS présenté pour ces systèmes |

**Question tranchée.** Sous Windows et sous Linux, l'attente seule (`park_timeout`) tient-elle une
échéance à 120 et 480 Hz ? Sous Windows, que vaut le repli sûr `HelperSleepWaiter` (deux threads
d'aide qui dorment par `std::thread::sleep`, minuteur à haute résolution depuis Windows 10 1803, puis
réveillent par `unpark` le conducteur endormi par `park()`), et que coûte son réveil de plus ? Sous
Linux, que change la marge de minuterie du thread qui attend ?

**Candidates** (bibliothèque standard et interfaces sûres ; aucun `unsafe` dans le banc) :

(* : valeur proposée par la fiche, réglage du banc.)

| Système | Id | Attente |
|---------|----|---------|
| les deux | W1 | `park_timeout(échéance − maintenant)` (futex sous Linux ; sous Windows, `WaitOnAddress` avec un délai en millisecondes entières, d'après le source lu par le design) |
| les deux | W2 | `std::thread::sleep` (témoin ; sous Windows, il prend le minuteur à haute résolution) |
| les deux | W3 | W1 puis rotation courte, marges de la partie A |
| Windows | W5 | maquette du repli `HelperSleepWaiter`, écrite d'après §3.16 (deux threads d'aide, une aide libre pour chaque échéance) |
| Linux | W1 à W3 | chacun avec la marge de minuterie héritée (lue et écrite dans le résultat), puis posée sur le thread qui attend par l'interface sûre de `rustix` 1.1.6 que nomme `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §10 ; valeurs : héritée, 1 ns, 50 µs* |

**Hors banc, et pourquoi.** Le minuteur à haute résolution **réveillable** (un minuteur et un
événement attendus ensemble) demande des appels `unsafe` : il est mesuré en P2, avec la crate-frontière
de la plateforme dont le design prépare le dossier (§10).

**Charges et mesures.** Celles de la partie A : repos ; charge (autant de threads de calcul que de
cœurs du niveau le plus rapide, lus) ; charge pleine (tous les processeurs logiques) ; échéances
relatives de la partie A et **grille absolue à 120 et 480 Hz** pendant 60 s (480 Hz : une image de
2,08 ms) ; retard au réveil p50, p90, p99, p99,9, maximum ; réveils en avance ; dérive sur la grille ;
CPU du thread qui attend par seconde ; pour W5, réveils de plus par échéance et CPU des aides. Le
résultat écrit la version du système, du noyau sous Linux, et la marge effective.

**Règle de décision, écrite avant la mesure** (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.16, point 7) : par système, si
W1 garde un retard p99 **≤ 250 µs sans dérive** sur la grille à 120 et à 480 Hz, l'attente seule
suffit (`frame.wait.method = park`) ; sinon l'attente propre à la plateforme est obligatoire. Sous
Windows, W5 est jugé par la même règle : tenue, il reste le défaut tant que la crate-frontière de P2
n'existe pas ; manquée, son chiffre est écrit comme limite du repli. Sous Linux, une marge posée qui
réduit le retard p99 au-delà du bruit devient la donnée du défaut de `frame.wait.timer_slack_ns`,
changé par amendement (lecture DEC-130 proposée, question ouverte n° 2).

**Conçu, non mesurable ici.** Toute la partie : aucune machine Windows ni Linux. Elle s'écrit
maintenant dans le banc ; sur la machine de mesure, elle ne produit aucun chiffre.

### Questions ouvertes de la seconde passe (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`)

1. **`prep-image-par-image`** : le délai entre la fin de l'étage de sortie et le pas suivant a-t-il
   un budget, ou se publie-t-il seulement (lecture de la fiche : publié, le mode sert au rendu hors
   temps réel) ?
2. **Partie « Windows et Linux »** : la marge de minuterie se lit-elle avec DEC-130 (la valeur plus
   rapide au-delà du bruit devient le défaut) ? Et, sous Linux, quelle est « l'attente propre à la
   plateforme » si W1 manque la règle (le design ne la nomme que pour Windows) ?
3. **Partie « Windows et Linux »** : qui vérifie, avant qu'une machine existe, que ces parties se
   compilent (une vérification croisée sur la machine de mesure demande les cibles de Windows et de
   Linux du compilateur, donc de la place sur le disque, DEC-131) ? Recommandé : une vérification
   croisée sans édition de liens, cibles retirées ensuite.

---

## Dépouillement de `prep-frame-attente`, parties A à D (2026-11-18)

Dépouillé par l'agent de mesures, sans relancer le banc. **Les chiffres valent pour cette machine
seulement** : MacBook Pro `Mac14,6`, Apple M2 Max (8 cœurs performance, 4 d'efficacité), 96 Go,
macOS 27.0 build 26A428, secteur branché, mode d'énergie 2, pression thermique 0. Elle n'est pas une
machine de référence (DEC-148). Windows, Linux, Android et les consoles ne sont pas mesurés : la partie
« Windows et Linux » reste **conçue, non mesurée** ; sous macOS seul, `park_timeout` est mesuré.

| | |
|---|---|
| Résultat versé | `bench/resultats/P1/prep-frame-attente.json` |
| Commit | `51bdf39` (arbre détaché `mesures-p1`, propre au début et à la fin, aucun commit pendant la mesure, DEC-124) |
| Chaîne | Rust 1.100.0 (`0ef1bc386`), LLVM 23.1.5 ; programme mesuré en `release`, `opt-level=3`, LTO complète, `codegen-units=1`, `panic=abort`, `target-cpu=apple-m1` (niveau du dépôt) |
| Commande | `T3DD_BENCH_ALLOW_COMPILERS=1 cargo run --manifest-path bench/prep-frame-attente/Cargo.toml --target-dir target/bench/prep-frame-attente --` |
| Date, durée | 2026-11-18 ; 10 525 s de mesure (175 min) |
| Exécutions | A : 1 000 attentes par échéance relative (20 tours de 50), grilles à 60, 120, 144 et 240 Hz pendant 60 s ; B : 100 000 réveils par série ; C : 60 s par période ; D : 3 lancements de 21 échantillons ; médiane et dispersion publiées |
| Repos de la machine | **oui pour le banc** (`machine_at_rest: true`) : charge 344 % au début après 70 s d'attente, 369 % à la fin (limite 400 %). **Mais** les relevés de chaque partie montrent d'autres programmes (jusqu'à six processus `node`, une machine virtuelle) : charge de 1 118 % après la partie A au repos, 409 % et 179 % après les deux autres charges, de 100 à 607 % pendant la partie C, 368 % après D. À lire comme « machine qui travaille à côté » (DEC-103), pas comme une machine calme. |
| Contrôles du banc | aucun problème d'intégrité ; aucun compilateur en route ; 0 retour en avance sur toutes les séries |

**Verdict de publication.** Publiable tel quel, avec la mention ci-dessus. Les parties A, B et C ne
changent pas de verdict avec un peu moins de bruit : les retards de la partie A sont **réguliers**
(médiane et p99 presque égaux sur les échéances de 8 à 33 ms), donc un effet du système, pas du
bruit. La **partie D** (débit mémoire) est la plus sensible à des cœurs pris par d'autres programmes
(écarts interquartile de 0,25 à 13 ms aux grands nombres de threads) : elle se remesure au calme
avant d'amender le design.

### Partie A — précision d'une attente (Q-W1, Q-W2, Q-W6)

Retard au réveil de `park_timeout` (W1), échéances relatives, machine au repos (A-repos), en µs :

| échéance | 0,5 ms | 1 ms | 4 ms | 8,33 ms | 16,67 ms | 33,3 ms | 100 ms |
|---|---|---|---|---|---|---|---|
| p50 | 132 | 257 | 1 009 | 2 092 | 4 173 | 5 005 | 4 156 |
| p99 | 148 | 311 | 2 058 | 2 298 | 4 190 | 5 032 | 5 782 |

**Le retard vaut environ un quart de la durée attendue, jusqu'à environ 5 ms** (26 % à 0,5 et 1 ms,
25 % à 4, 8,33 et 16,67 ms), à chaque attente, hors du bruit. W2 (`sleep`) et W4 (`spin_sleep`, les
deux stratégies) font pareil ; aucun retour en avance. Cela ressemble à la marge de regroupement des
minuteries du système pour un thread sans classe de qualité de service : **c'est une lecture, pas
une mesure** (le banc n'a posé aucune classe sur le thread qui attend). Sur la grille absolue de
120 Hz (A-repos), W1 donne un retard de 1,68 ms au p50, 4,0 ms au p99 et 4,2 ms au p99,9 ; à 60 Hz
4,17 ms au p99 ; à 144 Hz 1,75 ms ; à 240 Hz 0,84 ms au p50 et 1,05 ms au p99. **Aucune dérive** sur
aucune des 12 grilles de W1 (« no accumulation », pente de 20 µs par seconde à 120 Hz, 0 grille à
retards croissants) : l'échéance n+1 se calcule bien en nombres entiers depuis `t0`.

**Q-W1 — manquée.** Règle : W1 si, sur A-repos et A-charge, p99 ≤ 250 µs et p99,9 ≤ 1 ms de 1 à 33 ms et
sans dérive. W1 : pire p99 de 11,3 ms (grille à 60 Hz sous A-charge), pire p99,9 de 17,6 ms. Repli
W3 (marge active, plus petite marge à p99 ≤ 50 µs avec ≤ 2 % d'un cœur à 120 Hz) : **aucune marge de
25 à 500 µs ne tient** (pire p99 de 9,1 ms à 24,3 ms selon la marge). Le coût de W3 reste bas (de
0,10 % d'un cœur pour 25 µs à 0,65 % pour 500 µs à 120 Hz), mais ce n'est pas lui qui limite : une
marge de 500 µs ne ramène le retard à presque rien (p50 0 µs, p99 55 µs) qu'à l'échéance de
1 ms, et au prix de 36 % d'un cœur ; à 4 ms, W3-500 est encore en retard de 384 µs au p50 et de 4,5
ms au p99. Une marge qui suffit demande d'être au moins égale au retard (jusqu'à 5 ms) : trop cher.
La règle donne donc : **W1 quand même, sa précision écrite comme limite** — ici une limite
de l'ordre de 25 % de l'attente jusqu'à environ 5 ms de retard, pas de 250 µs. W4 ne bat W3 nulle
part et ne peut pas être interrompue : elle reste un témoin.

**Q-W2 — publiée.** Sous charge pleine (A-charge-12, tous les cœurs) le p99 de W1 est de 2,6 à 13,2
ms ; toutes les séries dépassent 1 ms, y compris au repos. La règle dit alors : le design note que
le conducteur demande la classe de qualité de service la plus haute, et la mesure est refaite avec
elle. Le banc ne l'a pas posée ; `bench/prep-commandes-reveil` pose pourtant des classes par une
bibliothèque sûre (réveilleur en `critical`), donc le moyen existe déjà dans le dépôt : **c'est la
première remesure à faire**.

**Q-W6 — ni confirmée ni infirmée nettement.** Stratégie « céder le cœur » contre « indication de
boucle » de `spin_sleep` : p99 plus bas pour l'indication dans 5 séries sur 11 au repos, 9 sur 11
sous A-charge, 10 sur 11 sous A-charge-12 ; les coûts CPU sont presque égaux. Sous charge l'indication
est un peu meilleure, ce qui va dans le sens du conseil d'Apple, mais les retards sont de l'ordre de
la milliseconde dans les deux cas, donc la différence est petite devant la cause principale.

### Partie B — réveil par un autre thread (Q-W3, Q-W4)

100 000 réveils par série ; coût côté réveilleur en ns (moyenne des 99 % plus rapides, moins
l'horloge, 41 ns le pas), latence du réveil en µs :

| | conducteur endormi, réveilleur au repos | endormi, réveilleur qui calcule | éveillé, au repos | éveillé, calcule |
|---|---|---|---|---|
| B1 `unpark` : coût | 1 187 | 1 582 | 119 | 68 |
| B1 : latence p50 / p99 / p99,9 | 5,8 / **43,4** / 726 | 7,3 / **53,4** / 765 | — | — |
| B2 canal : coût | 1 574 | 1 976 | 191 | 77 |
| B3 verrou et condition : coût | 1 396 | 1 880 | 188 | 157 |
| B3 : latence p99 | 94,1 | 48,5 | — | — |

**Q-W3 — manquée sur les deux coûts.** La règle (latence p99 ≤ 50 µs, coût ≤ 1 µs endormi, ≤ 50 ns
éveillé) : latence 43,4 µs réveilleur au repos mais 53,4 µs réveilleur occupé ; coût 1,19 à 1,58 µs
endormi (seuil 1 µs), 119 et 68 ns éveillé (seuil 50 ns). La règle prévoit : le design réduit les
réveils et publie le chiffre (le réveil « seulement sur demande » y est déjà). **Q-W4 — B1 reste.**
B2 et B3 ne sont pas plus rapides que B1 : les huit comparaisons sont dans le bruit, avec B1 le
plus bas en valeur dans chacune ; B2 prend un verrou d'après le source, B3 a une queue plus longue
(p99 de 94 µs endormi, au repos). B2 n'est donc pas à reconsidérer.

### Partie C — le coût d'un processus qui dort (Q-W5)

| période d'attente | CPU du processus par seconde | changements de contexte par s | CPU par réveil |
|---|---|---|---|
| aucune (sans fin) | 0,27 µs | 0 | — |
| 10 s | 1,25 µs | 0,09 | non lu (6 réveils sur 60 s) |
| 1 s | 12,1 µs | 1,05 | 11,3 µs |
| 100 ms | 108,6 µs | 10,1 | 10,8 µs |
| 16,67 ms | 419,5 µs | 62,5 | 6,7 µs |
| 8,33 ms | 714,6 µs | 122,3 | 5,8 µs |

**Q-W5 — le seuil de C-5 est tenable** : à un réveil par seconde, le processus consomme 12,1 µs de
CPU par seconde, 1,2 % du seuil de 1 ms par seconde ; un réveil coûte de 5,8 à 11,3 µs de CPU. Les
seuils en comptes ne bougent pas, le seuil en temps non plus. Pour mémoire : un conducteur qui se
réveille à chaque pas de 120 Hz consomme 0,71 ms de CPU par seconde (0,07 % d'un cœur) rien qu'en
attendant.

### Partie D — débit mémoire du processeur (Q-W7), 10⁶ entités

| threads | D1 relire deux états, écrire le troisième : temps par passe | D2 publier 64 octets par entité : temps |
|---|---|---|
| 1 | 2,69 ms (54 Go/s) | 3,15 ms (38 Go/s) |
| 3 | 1,70 ms | 1,44 ms |
| 5 | 1,23 ms | **1,22 ms** (le plus rapide, 99 Go/s) |
| 6 | **1,21 ms** (le plus rapide, 119 Go/s) | 1,33 ms |
| 8 (workers de frame, cœurs performance) | 1,98 ms (écart interquartile 0,67 ms) | **1,68 ms** (écart 0,25 ms) |
| 12 | 10,1 ms | 11,8 ms |

**Q-W7 — manquée, avec réserve.** Voie « processeur à chaque image » à 10⁶ entités : 2,69 ms sur un
thread, 1,98 ms sur les 8 workers de frame ; à 120 images par seconde, cela fait 237 ms par
seconde de temps réel (23,7 % de chaque seconde, sur 8 threads), 145 ms par seconde au mieux
(6 threads). La publication à 10⁶ entités : **1,68 ms sur les 8 workers, au-dessus du seuil de
1,5 ms** (+12 %), soit 20 % d'un pas à 120 par seconde (le design écrit 18 %). Le débit ne monte
plus au-delà de 5 à 7 threads et **s'effondre à 11 et 12** (D1 : 20 puis 14 Go/s) : tous les cœurs
pris, les threads se gênent. Avec 3 threads, D2 tient déjà (1,44 ms), avec 5 aussi (1,22 ms). La
réserve : d'autres programmes prenaient des cœurs pendant D (charge de 368 % après), ce qui
pénalise le plus les nombres de threads proches du nombre de cœurs ; le chiffre à 8 threads se
remesure au calme.

### Ce que ces mesures n'ont pas dit

- l'effet d'une classe de qualité de service sur la partie A (non posée, la règle de Q-W2 la demande) ;
- Windows, Linux, Android et les consoles : la partie « Windows et Linux » reste conçue, non
  mesurée ; le retard d'un quart de l'attente est celui de macOS, aucun chiffre d'un autre système ;
- la cadence d'affichage (P2) ;
- Q-W7 sur une autre machine : le point de saturation à 5–7 threads est celui d'un M2 Max.

### Ce que ces mesures obligent à changer dans les designs

Voir le message de remise : amendements proposés pour `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` (§3.5, §3.9, §9) et pour
`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` (le seuil de réveil, qui lit le même appel). `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` : la partie D de sa
demande (bibliothèques de tâches) n'a aucun rapport avec ces chiffres ; seul le choix d'une classe
pour le conducteur (partie A du banc `prep-ordonnanceur`, non versé) peut les expliquer.

### Ce qui reste à mesurer

1. **Partie A avec le conducteur en classe de qualité de service la plus haute** (le moyen sûr existe
   dans `bench/shared`) : dit si le retard d'un quart de l'attente disparaît. À faire en premier : tous
   les autres choix du conducteur en dépendent.
2. **Partie D au calme** (quelques minutes), pour fixer le nombre de threads de la publication.
3. **Parties « Windows et Linux »** : une machine qui les exécute.

## Demande de bancs préparatoires — design `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` (P1)

Demandeur : architecte de `005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, 2026-11-17 ; révisée le même jour pour la
seconde passe du design (DEC-105 : le moteur ne suppose jamais la machine ; les nombres de
workers sont une règle, rejouée quand le matériel disponible change), puis après la
relecture de conformité du design (rotation plafonnée par une fraction de la période
d'image, cas du processus bridé, plus de nombre de workers de service décidé ici) ; amendée
encore le 2026-11-17 sur les écarts signalés par l'auteur du banc (étalonnage de A, nombre
de réveils de B, référence de B4, règle de C, un JSON par commande). Statut du design :
SOUMIS. Chaque règle de décision ci-dessous est reprise en une phrase dans le
design (§12, tableau « Bancs préparatoires demandés »).
**Lecture selon DEC-130 (2026-11-18).** Entre deux options mesurées, aucun seuil relatif : celle qui gagne
au-delà du bruit de DEC-103 l'emporte, quelle que soit la taille du gain ; dans le bruit, le repli
s'applique. Les règles relatives de cette page (Q-S1, Q-S2, Q-S4, Q-S5) sont réécrites ainsi ; le banc
publie cette lecture à côté de chaque règle écrite (champ `dec_130` de son résultat), et **c'est elle qui
décide**. Les budgets absolus ne changent pas (5 µs, 50 µs, 20 µs, 90 %, 1 ms, et la borne de 20 ms
de B4). La condition de ± 30 % de B4 n'est plus une règle : manquée (0 % des démarrages), elle est
remplacée par la règle de `005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §3.25 point 5 (la méthode la plus proche de B1 au-delà du
bruit l'emporte ; amendement du 2026-11-19).
Règle : `docs/regles/03-techniques-de-pointe/00-sommaire.md`, « Mesurer avant la porte ». Ce banc ne
porte que sur des **bibliothèques tierces** et des **appels de la plateforme passés par
elles** : il ne contient aucune logique du moteur (ni graphe de frame, ni file de
travail écrite par nous, ni boucle de worker à nous) et aucun `unsafe` écrit dans le
banc. Ce qui demande le code de l'ordonnanceur (sa file fixe, son graphe, son sommeil)
est mesuré plus tard par le banc annoncé `bench/ordonnanceur`, dans le même harnais que
la partie D ci-dessous, pour que les chiffres se comparent.

Un seul banc : `bench/prep-ordonnanceur/`, projet Cargo autonome hors du workspace,
découpé en parties lancées chacune par sa commande. Il passe la relecture complète et la
conformité avant toute mesure, comme les autres bancs préparatoires de P1.


## Parties du document

Le texte de ce document est rangé en parties (texte intact, rien de retiré) ; cet index garde le titre, l'en-tête, les sections courtes et, pour chaque section déplacée, son titre avec le lien vers sa partie.

| Partie | Lignes | Contenu |
|---|---|---|
| [02-01-partie-a-ou-le-systeme-place-un-thread.md](004-bancs-preparatoires-du-2026-11-18.md) | 97 | Partie A — Où le système place un thread selon sa classe (priorité 1) |
| [03-01-partie-b-cout-d-un-reveil-priorite-1.md](004-bancs-preparatoires-du-2026-11-18.md) | 87 | Partie B — Coût d'un réveil (priorité 1) |
| [12-01-seconde-passe-2026-11-18-parties-c-et.md](004-bancs-preparatoires-du-2026-11-18.md) | 108 | Seconde passe (2026-11-18) : parties C et D élargies (B3 et B2) … Questions ouvertes de la seconde passe (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`) |
| [13-01-troisieme-passe-2026-11-18-bench-prep.md](004-bancs-preparatoires-du-2026-11-18.md) | 246 | Troisième passe (2026-11-18) : `bench/prep-panne-systeme/` … Questions de la troisième passe (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`) — tranchées par `005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §3.24, point 1 |
| [14-01-depouillement-de-la-mesure-2026-11-18.md](004-bancs-preparatoires-du-2026-11-18.md) | 413 | Dépouillement de la mesure (2026-11-18) … À remesurer |

## Contraintes communes

- Machine de référence (M2 Max, macOS 27.0), secteur, mode haute performance. **DEC-103** :
  la mesure part dès que le banc est prêt, même si d'autres sessions compilent ; aucun
  agent de ce chantier ne compile pendant la mesure ; un seul banc à la fois. Chaque
  résultat porte la charge de la machine avant et après (charge moyenne, les cinq
  processus qui prennent le plus le processeur), l'état thermique (`thermalState` de
  `NSProcessInfo`, lu par `objc2-foundation`), le mode basse consommation, et la fiche dit
  que la machine n'était pas au repos et de combien.
- **Attention propre à ce banc** : le placement des threads par le système dépend de la
  concurrence pour les cœurs. Sous une charge étrangère, la partie A mesure le placement
  *sous cette charge*, pas le comportement à vide. La fiche le dit ; la partie A se
  relance sur une machine calme au rapport de P1 (DEC-103 le permet).
- Profil `release`, au niveau de CPU de la machine de mesure, lu sur elle (DEC-148 ; `-C
  target-cpu=apple-m2` sur le M2 Max actuel) (bancs d'exécution) ; profil `dev` pour la
  partie F (compilation). Médiane et dispersion (p50, p90, p99, max, écart
  interquartile) publiées, jamais le meilleur essai. Un résultat JSON par commande, comme les
  autres bancs (amendé le 2026-11-17) : `bench/resultats/P1/prep-ordonnanceur.json` pour la
  mesure principale, `bench/resultats/P1/prep-ordonnanceur-basse-consommation.json` pour la
  seconde moitié de la partie E (E2) ; chacun avec machine, commande exacte, commit et
  réglages.
- **Règle de bruit (DEC-103)** : un écart qui ne dépasse pas deux fois le plus grand
  écart interquartile des deux séries comparées s'écrit « dans le bruit », et le design
  applique alors la **règle de repli** écrite pour chaque question, sans trancher sur ce
  chiffre.
- Toolchain 1.100.0 (DEC-118 ; la demande écrivait 1.99.1, corrigé le 2026-11-19), édition 2024,
  `unsafe_code = "forbid"` dans le banc.

Versions à épingler (relevées sur crates.io le 2026-11-17 ; `cargo deny` 0.21.0 passe avec
le `deny.toml` du dépôt sur la chaîne des dépendances que le design retient : 38 paquets) :

| Paquet | Version | Options | Licence | Rôle dans le banc |
|--------|---------|---------|---------|-------------------|
| `gdt-cpus` | 0.2606.1 | `default-features = false` | MIT OR Apache-2.0 | poser la classe de qualité de service d'un thread (interface sûre) ; lire la topologie |
| `objc2-foundation` | 0.3.2 | `default-features = false`, `std`, `NSThread`, `NSObjCRuntime`, `NSProcessInfo` | MIT | relire la classe d'un thread (`NSThread::currentThread().qualityOfService()`), état thermique, mode basse consommation |
| `objc2` | 0.6.5 | `std` | MIT | pool d'autorelease autour des lectures |
| `sysctl` | 0.7.1 | défaut | MIT | clés `hw.perflevel*`, `hw.nperflevels`, `hw.cachelinesize` |
| `rayon-core` | 1.13.0 | défaut | MIT OR Apache-2.0 | candidate « bibliothèque de tâches » (témoin de vitesse) |
| `chili` | 0.2.1 | défaut | MIT OR Apache-2.0 | candidate « fork-join par battement » (témoin de vitesse) |
| `crossbeam-deque` | 0.8.8 | défaut | MIT OR Apache-2.0 | file de vol de référence (témoin) |
| `crossbeam-queue` | 0.3.14 | défaut | MIT OR Apache-2.0 | file globale bornée retenue (`ArrayQueue`) |
| `crossbeam-utils` | 0.8.23 | défaut | MIT OR Apache-2.0 | `Parker` (témoin de réveil) |
| `stats_alloc` | 0.1.10 | défaut | MIT | compter les allocations de tout le processus (aucun `unsafe` écrit dans le banc : vérifié dans le projet d'essai du design) |

L'agent de mesures refait `cargo deny check licenses bans sources` sur le banc complet et
écrit le résultat dans la fiche.

**Fait vérifié par l'architecte, à confirmer par le banc** (projet d'essai hors du dépôt,
2026-11-17) : une classe posée par `gdt_cpus::set_thread_priority` se relit par
`NSThread::currentThread().qualityOfService()` ; une priorité POSIX relue par
`pthread_getschedparam` (crate `thread-priority`) vaut 31 quelle que soit la classe : elle
ne sert pas à vérifier. `NSThread::setQualityOfService` sur un thread déjà lancé reste
sans effet (la relecture rend « défaut »).

Correspondance des niveaux de `gdt-cpus` avec les classes du système (lue dans son
source, version ci-dessus) : `Highest` → interactive pour l'utilisateur, décalage 0 ;
`AboveNormal` → interactive, décalage −4 ; `Normal` → initiée par l'utilisateur ;
`BelowNormal` → défaut ; `Lowest` → utilitaire ; `Background` → arrière-plan ;
`TimeCritical` → politique à tourniquet POSIX de priorité 47, qui sort le thread des
classes pour de bon.

---

## Partie A — Où le système place un thread selon sa classe (priorité 1)
[02-01-partie-a-ou-le-systeme-place-un-thread.md](004-bancs-preparatoires-du-2026-11-18.md)
## Partie B — Coût d'un réveil (priorité 1)
[03-01-partie-b-cout-d-un-reveil-priorite-1.md](004-bancs-preparatoires-du-2026-11-18.md)
## Partie C — Files de référence (priorité 2)

**Question tranchée.** (1) Confirmer qu'une file de vol qui grandit et rétrécit alloue
en régime établi (lu dans `crossbeam-deque` 0.8.8 : le tampon de la file d'un worker
double quand il est plein et est réduit de moitié quand il tombe au quart, et la file
globale `Injector` alloue un bloc tous les 63 éléments) ; (2) donner les temps de
référence que la file fixe du moteur devra égaler ; (3) mesurer la file globale bornée
retenue sous contention.

**Charges.**
- C1 : `crossbeam_deque::Worker` + `Stealer` : un propriétaire pousse puis dépile
  n ∈ {32, 64, 200, 1 000} éléments `u64` par « frame », 7 voleurs volent pendant ce
  temps ; 10 000 frames après 100 d'échauffement. Allocations par frame (compteur de
  `stats_alloc`), ns par poussée, par retrait, par vol réussi et par vol à vide.
- C2 : `crossbeam_deque::Injector<u64>` : 1, 4 et 12 producteurs, 8 consommateurs ;
  allocations par 1 000 éléments ; ns par opération.
- C3 : `crossbeam_queue::ArrayQueue<u64>` de capacité 1 024 : mêmes charges que C2 ;
  ns par opération, p99 ; nombre d'appels à `yield_now` observés n'est pas lisible
  sans `unsafe` : on mesure à la place la latence p99.9 sous contention à 12 producteurs
  (l'attente de cette file, sous forte contention, finit par céder le processeur d'après
  son source : l'exposé d'Apple déconseille de céder le cœur).

**Règle de décision.**
- Si C1 montre des allocations en régime établi (au moins une sur les 10 000 frames
  gardées) pour n = 200 **ou** n = 1 000, et C2 pour tout nombre de producteurs, le design
  garde sa file fixe à nous et sa file globale bornée (confirmation de §10) ; sinon
  `crossbeam-deque` redevient candidate pour la file locale, départagée par le banc
  annoncé. n = 32 et n = 64 sont publiés sans entrer dans la règle (amendé le 2026-11-17) :
  à l'essai du banc, n = 64 tient dans le tampon initial de la file et alloue tantôt,
  tantôt non (indicatif, essai à blanc non publié (branche `lot/P1-prep-ordonnanceur`, commit `79544ad`)) ; la question est de savoir si la file alloue **quand elle doit grandir**, ce
  que seules les tailles au-delà de son tampon initial montrent.
- Seuil pour la file fixe du moteur (banc annoncé `bench/ordonnanceur`) : poussée +
  retrait local pas plus lent que C1 au-delà du bruit, par élément ; vol pas plus lent que C1 au-delà du
  bruit, par vol (DEC-130).
- Si C3 a un p99.9 au-dessus de 20 µs à 12 producteurs, le design ajoute une file globale
  par famille de workers (déjà prévue) et réduit le nombre de producteurs qui partagent
  la même file ; **repli** : C3 gardée.

## Partie D — Bibliothèques de tâches : vitesse et allocations (priorité 1)

**Question tranchée.** Critère « rapide » de DEC-102 pour le choix « une bibliothèque de
tâches, ou notre propre boucle de workers ». Le design écarte déjà `rayon-core` et
`chili` sur ce qu'elles savent faire (verrous au réveil, allocations, fil caché ; §10 du
design). Ce banc fournit leurs chiffres comme **barre de vitesse** que l'ordonnanceur du
moteur doit franchir dans le banc annoncé, mesuré dans le même harnais.

**Charges** (identiques pour chaque candidate ; les données sont de simples tableaux de
`f32` découpés en morceaux de 256 éléments, sans ECS) :
- D1 « boucle large » : 1 024 morceaux, un calcul de 16 multiplications-additions par
  élément, découpé en lots ; 1, 2, 4, 8 et 12 threads.
- D2 « graphe de frame » : trois étapes dépendantes (D1, puis deux passes indépendantes
  qui lisent son résultat), répété 1 000 fois comme 1 000 frames.
- D3 « petites tâches » : 200 tâches vides par frame en 8 chaînes de 25.
- D4 « repos entre frames » : D2 avec une pause de 8 ms entre frames (les workers
  s'endorment) : coût du redémarrage de chaque frame.

| Candidate | Forme |
|-----------|-------|
| `rayon-core` 1.13.0 | `ThreadPoolBuilder` avec `spawn_handler` (threads créés par le banc), `join` et `scope` ; nombre de threads réglé |
| `chili` 0.2.1 | `ThreadPool` et `Scope::join` |
| témoin séquentiel | un seul thread, mêmes calculs |

**Ce qui se mesure.** Temps de frame (µs : p50, p99) ; efficacité = accélération ÷
nombre de threads, à 8 threads ; allocations par frame en régime établi ; pour D4, le
temps entre le début de la frame et le moment où 8 threads travaillent.

**Règle de décision.** Les chiffres de D sont publiés et deviennent le seuil du banc
annoncé : l'ordonnanceur du moteur doit faire **au moins aussi bien que la meilleure
candidate** sur D1 à D4 (p50 et p99), avec zéro allocation par frame. S'il ne l'atteint
pas après implémentation, un amendement du design rouvre le choix, chiffres à l'appui.
**Repli si dans le bruit** : aucun changement de choix (le critère « capable » de DEC-102
a déjà tranché).

## Partie E — Topologie, état d'énergie : comment le moteur apprend un changement (priorité 2)

**Ce qui n'est plus en question (DEC-105).** Le moteur **suit** le matériel disponible
quand il change, par défaut, sans redémarrer. Cette partie ne décide que **comment il
l'apprend et à quelle cadence**. Aucune interface sûre ne permet de s'abonner aux
notifications de mode d'énergie et d'état thermique de macOS (recherche du design, §10) :
le design relit par une tâche de service que le conducteur pose à un cycle qui a lieu de
toute façon, au plus une fois par `task.topology.reread_interval_ms`, sans aucun réveil de
plus (la relecture ne se fait jamais chez le conducteur).

**Question tranchée.** Le coût et la stabilité de ce que lit `t3dd_topology` ; point 4 de
la spec (mode basse consommation).

**Ce qui se mesure.** Durée de `gdt_cpus::CpuInfo::detect()`, de
`std::thread::available_parallelism()`, de la lecture des clés `hw.perflevel*` par `sysctl`
(dont `hw.perflevelN.logicalcpu` seul : c'est ce que la relecture de la tâche de service lit), de la relecture de classe par `objc2-foundation`, de la
lecture de l'état thermique et du mode basse consommation (µs, p50, p99), et leurs
allocations (elles ne sont jamais sur le chemin d'une frame : le chiffre sert à fixer
l'intervalle de relecture). Puis, **le mainteneur bascule lui-même** le mode basse
consommation dans les réglages du système (il l'a accepté, DEC-108 ; aucun agent ni le banc
ne le fait), entre deux commandes du banc : la mesure principale, mode inactif, puis une
seconde commande (E2), mode actif, chacune refusant de partir si le mode n'est pas dans
l'état attendu (un banc se lance sans interaction, `bench/README.md`). E2 relève : les valeurs de `hw.perflevel0.logicalcpu` et `hw.perflevel0.logicalcpu_max`,
de `activeProcessorCount` et de la partie A à N = 8, mode basse consommation actif.

**Règle de décision.** L'intervalle par défaut de relecture
(`task.topology.reread_interval_ms`) est 2 000 ms si la relecture
complète (cœurs disponibles par niveau, état d'énergie) coûte au plus 50 µs au p99 ; sinon
seule la clé `hw.perflevel0.logicalcpu` est relue à cette cadence, et le reste à la
commande ; si même cette clé coûte plus de 50 µs, la relecture passe à 10 000 ms. Le suivi
lui-même n'est jamais coupé : la valeur 0 n'est qu'un choix de l'auteur. Si le mode basse
consommation ne change pas le nombre de cœurs disponibles, le design le dit, et la
relecture garde l'état thermique pour le journal. **Repli** : 2 000 ms.

## Partie F — Poids des dépendances du design (priorité 3)

**Question tranchée.** Ce que coûtent `gdt-cpus` et `objc2-foundation` (options
ci-dessus) en temps de build et en taille d'exécutable, face à `sysctl` seul.

**Ce qui se mesure.** Build à froid et incrémental (profil `dev`, `cargo build --timings`)
d'une crate témoin qui dépend de : (a) `sysctl` seul ; (b) `sysctl` + `gdt-cpus` ;
(c) (b) + `objc2-foundation`. Taille de l'exécutable `release` de chaque témoin.

**Règle de décision.** Publiée seulement ; si (c) ajoute plus de 3 s au build à froid du
moteur, le design le signale au rapport de P1 (P2 tirera `objc2` de toute façon pour
Metal et la fenêtre).

---

## Ce qui se mesure après l'implémentation (banc annoncé `bench/ordonnanceur`), et pourquoi pas ici

Ces mesures demandent le code du moteur ; elles ne sont pas dans ce banc :
la taille des files à 64 et 256 participants (plages coupées à la demande, §3.7 du design :
exactitude par tests, vitesse au banc annoncé) ; le surcoût d'une barrière ; le chargement
découpé en pas sur les workers de frame (« fond », §3.13) ; l'aide des cœurs lents à la
frame ; l'inversion bornée par le budget de lot ; les fils matériels ; et, depuis le tour d'accord
final, le **pas vide** (graphe du pas de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`, au moins six nœuds exclusifs — 1, 4, 6, 8a, 8b
et 10, compte corrigé le 2026-11-19 — enchaînés sur un
même worker quand les nœuds parallèles qui les séparent ont un plan nul : CPU de tous les
threads par pas contre le seuil de 25 µs, réveils par lot, avec puis sans
`task.chain_exclusive`) ; la partie « emprunts » (part du temps d'un système passée sur la
ligne du compteur d'emprunt et de version d'un magasin, à 1, 8 et 64 lots par nœud) ; la
partie « équilibrage » (`task.wake_worth_ratio`, `task.steal_retries`,
`task.max_searching_ratio`, `task.batches_per_participant`) ; et, sur une machine Linux
ou Windows à deux niveaux quand le projet en aura une, la partie « affinité »
(`task.pin_workers`).

## Conçu, non mesuré (DEC-105, point 4)

Ne se mesure pas sur la machine de mesure, et ne se mesurera qu'avec une autre machine :
la lecture des quotas (cgroup) et des masques d'affinité sous Linux ; la capacité des
niveaux sous Linux ; les groupes de processeurs et les objets de travail sous Windows
au-delà de 64 processeurs ; les machines à trois niveaux ; les fils matériels (« cœurs ou
fils ») ; 64 et 128 cœurs. Le design les joue par des topologies injectées (test de sa
règle) ; aucune partie de ce banc ne les remplace.

## Ce qui n'est pas demandé, et pourquoi

| Point à mesurer | Pourquoi pas ici |
|----------------------------------------|------------------|
| 2. effet de l'étiquette d'affinité | aucune bibliothèque à interface sûre ne la pose (recherche du design, §10) ; le design ne s'en sert pas en P1 |
| 3. recommandation du nombre de threads d'un groupe de travail | aucune interface sûre ; utile à l'audio (P6b), qui la demandera |
| 7. stabilité de la numérotation des cœurs du firmware ; 8. numéro de cœur courant | le design ne s'appuie sur aucun numéro de cœur ; aucune interface sûre ne le donne |

## Ce que l'architecte attend en retour

Pour chaque partie : le JSON, la fiche, la règle appliquée et sa conclusion (« tranche
pour X », « dans le bruit : repli Y », « méthode inopérante »). Les questions du design
qui attendent ces réponses : Q-S1 (classe des workers de frame), Q-S2 (classe des workers de
service, et si elle oriente le service sur cette machine), Q-S3 (rotation avant sommeil),
Q-S4 (politique de réveil), Q-S5 (files), Q-S6 (barre de vitesse), Q-S7 (cadence de la
relecture de la topologie), Q-S8 (poids), Q-S9 (étalonnage de la rotation, B4), Q-S10
(processus bridé, A5).

---

## Seconde passe (2026-11-18) : parties C et D élargies (B3 et B2)
[12-01-seconde-passe-2026-11-18-parties-c-et.md](004-bancs-preparatoires-du-2026-11-18.md)
### D, candidates de la seconde passe (B2) : `forte`
[12-01-seconde-passe-2026-11-18-parties-c-et.md](004-bancs-preparatoires-du-2026-11-18.md)
### C4 et C5, partie C élargie (B3) : file à blocs, Chase et Lev, `crossbeam-deque`
[12-01-seconde-passe-2026-11-18-parties-c-et.md](004-bancs-preparatoires-du-2026-11-18.md)
### Questions ouvertes de la seconde passe (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`)
[12-01-seconde-passe-2026-11-18-parties-c-et.md](004-bancs-preparatoires-du-2026-11-18.md)
## Troisième passe (2026-11-18) : `bench/prep-panne-systeme/`
[13-01-troisieme-passe-2026-11-18-bench-prep.md](004-bancs-preparatoires-du-2026-11-18.md)
### La maquette
[13-01-troisieme-passe-2026-11-18-bench-prep.md](004-bancs-preparatoires-du-2026-11-18.md)
### Les quatre variantes, et ce que chaque comparaison isole
[13-01-troisieme-passe-2026-11-18-bench-prep.md](004-bancs-preparatoires-du-2026-11-18.md)
### Partie T — taille de l'exécutable
[13-01-troisieme-passe-2026-11-18-bench-prep.md](004-bancs-preparatoires-du-2026-11-18.md)
### Partie F — la frontière seule
[13-01-troisieme-passe-2026-11-18-bench-prep.md](004-bancs-preparatoires-du-2026-11-18.md)
### Partie G — un graphe de systèmes qui ne panique pas
[13-01-troisieme-passe-2026-11-18-bench-prep.md](004-bancs-preparatoires-du-2026-11-18.md)
### Partie R — la récupération quand un système panique
[13-01-troisieme-passe-2026-11-18-bench-prep.md](004-bancs-preparatoires-du-2026-11-18.md)
### Partie X — contrôle en `abort`
[13-01-troisieme-passe-2026-11-18-bench-prep.md](004-bancs-preparatoires-du-2026-11-18.md)
### Protocole
[13-01-troisieme-passe-2026-11-18-bench-prep.md](004-bancs-preparatoires-du-2026-11-18.md)
### Règle de décision, écrite avant la mesure (DEC-204, lu avec DEC-130)
[13-01-troisieme-passe-2026-11-18-bench-prep.md](004-bancs-preparatoires-du-2026-11-18.md)
### Le lot qu'il précède
[13-01-troisieme-passe-2026-11-18-bench-prep.md](004-bancs-preparatoires-du-2026-11-18.md)
### Le chemin web (`abort`)
[13-01-troisieme-passe-2026-11-18-bench-prep.md](004-bancs-preparatoires-du-2026-11-18.md)
### Machine et plateformes (DEC-148)
[13-01-troisieme-passe-2026-11-18-bench-prep.md](004-bancs-preparatoires-du-2026-11-18.md)
### Questions de la troisième passe (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`) — tranchées par `005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §3.24, point 1
[13-01-troisieme-passe-2026-11-18-bench-prep.md](004-bancs-preparatoires-du-2026-11-18.md)
## Dépouillement de la mesure (2026-11-18)
[14-01-depouillement-de-la-mesure-2026-11-18.md](004-bancs-preparatoires-du-2026-11-18.md)
### Ce qui a tourné
[14-01-depouillement-de-la-mesure-2026-11-18.md](004-bancs-preparatoires-du-2026-11-18.md)
### Verdicts
[14-01-depouillement-de-la-mesure-2026-11-18.md](004-bancs-preparatoires-du-2026-11-18.md)
### Partie A — placement des threads par classe
[14-01-depouillement-de-la-mesure-2026-11-18.md](004-bancs-preparatoires-du-2026-11-18.md)
### Partie B — réveil, rotation, étalonnage
[14-01-depouillement-de-la-mesure-2026-11-18.md](004-bancs-preparatoires-du-2026-11-18.md)
### Partie C — files
[14-01-depouillement-de-la-mesure-2026-11-18.md](004-bancs-preparatoires-du-2026-11-18.md)
### Partie D — bibliothèques de tâches (barre de vitesse)
[14-01-depouillement-de-la-mesure-2026-11-18.md](004-bancs-preparatoires-du-2026-11-18.md)
### Partie E — relecture de la topologie, E2
[14-01-depouillement-de-la-mesure-2026-11-18.md](004-bancs-preparatoires-du-2026-11-18.md)
### Partie F — poids des dépendances (dev, 5 constructions à froid par variante)
[14-01-depouillement-de-la-mesure-2026-11-18.md](004-bancs-preparatoires-du-2026-11-18.md)
### Seconde passe de la demande : non mesurée
[14-01-depouillement-de-la-mesure-2026-11-18.md](004-bancs-preparatoires-du-2026-11-18.md)
### Amendements que ces mesures imposent à `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`
[14-01-depouillement-de-la-mesure-2026-11-18.md](004-bancs-preparatoires-du-2026-11-18.md)
### À revoir par le mainteneur
[14-01-depouillement-de-la-mesure-2026-11-18.md](004-bancs-preparatoires-du-2026-11-18.md)
### À remesurer
[14-01-depouillement-de-la-mesure-2026-11-18.md](004-bancs-preparatoires-du-2026-11-18.md)

## ordonnanceur — Partie A — Où le système place un thread selon sa classe (priorité 1)
Index : [ordonnanceur.md](004-bancs-preparatoires-du-2026-11-18.md)

## Partie A — Où le système place un thread selon sa classe (priorité 1)

**Question tranchée.** Quelle classe donner aux workers de frame, aux workers de service
et aux travaux de fond pour que (1) le travail de frame tourne sur les cœurs
performance, (2) le travail de service tourne sur les cœurs efficacité sans gêner la
frame ? Et la politique à tourniquet (que l'exposé technique d'Apple « Tune CPU job
scheduling for Apple silicon games » conseille pour des workers de frame) fait-elle mieux
que la classe interactive ? (Points 1, 5 et 6 de la liste des mesures.)

**Méthode sans `unsafe` (le numéro du cœur courant n'a pas d'interface sûre).** On
reconnaît le type de cœur à la vitesse : chaque thread exécute une boucle de calcul
dépendante et calibrée (une chaîne de multiplications-additions flottantes dont chaque
résultat dépend du précédent : sa vitesse suit la fréquence et le cœur, pas la mémoire),
par tranches de 200 µs, et note le nombre d'itérations de chaque tranche.
- Étalonnage, en début de série, par trois méthodes essayées dans cet ordre (amendé le
  2026-11-17 sur l'écart signalé par l'auteur du banc) ; la première qui sépare les deux
  références d'au moins un facteur 1,5 est gardée, et toutes celles essayées sont publiées
  avec leurs vitesses, leur dispersion et la méthode retenue :
  1. un thread seul en classe interactive (référence « performance ») et un thread seul en
     classe arrière-plan (référence « efficacité »), avec la chaîne dépendante ci-dessus ;
  2. les mêmes références avec un **noyau de débit** (des multiplications-additions
     indépendantes tenues en registres, dont la vitesse suit les unités de calcul du cœur,
     pas la seule latence) ;
  3. un étalonnage **saturé** avec ce noyau : autant de threads interactifs que de
     processeurs logiques ; les vitesses des tranches sont coupées en deux groupes (la
     coupure qui laisse le moins de dispersion dans chacun, sur le logarithme de la
     vitesse) ; la médiane du groupe rapide est la référence « performance », celle du
     groupe lent la référence « efficacité » ; la part du groupe lent est publiée.

  Pourquoi : l'hypothèse de départ (« un thread seul en arrière-plan reste sur les cœurs
  efficacité », observations tierces) n'a pas tenu à l'essai à blanc du banc : seul, un tel
  thread a tourné aussi vite qu'un thread interactif (rapport 1,00), et ne s'est séparé
  (rapport de 3,8 à 4,0) que tous cœurs occupés — chiffres indicatif, essai à blanc non publié (branche `lot/P1-prep-ordonnanceur`, commit `79544ad`). D'où une **hypothèse tirée
  de l'essai à blanc, à confirmer par la partie A** : le système ne placerait un thread sur
  un cœur lent que si la machine est occupée. Aucun de ces chiffres ne fonde une règle ; ils
  ne justifient que l'ordre des trois méthodes. Le noyau et le nombre de threads saturants sont des réglages du banc ;
  réglés sur « chaîne » et 0, ils rendent la première méthode seule. Si aucune ne sépare,
  la partie A s'arrête et le dit (la méthode ne distingue pas les cœurs), et le repli
  s'applique.
- Chaque tranche est classée « performance » ou « efficacité » par la référence la plus
  proche.

**Charges.** N threads identiques, N ∈ {1, 4, 8, 12, 16}, pendant 10 s après 2 s
d'échauffement, pour chaque mode :

| Mode | Comment |
|------|---------|
| aucune classe posée | thread créé par `std::thread`, rien d'autre |
| interactive (0) | `gdt-cpus` `Highest` |
| interactive (−4) | `gdt-cpus` `AboveNormal` |
| initiée par l'utilisateur | `Normal` |
| défaut | `BelowNormal` |
| utilitaire | `Lowest` |
| arrière-plan | `Background` |
| tourniquet POSIX 47 | `TimeCritical` |
| mélange « moteur » | 8 threads interactifs (frame) + 4 utilitaires (service) en même temps, et la même chose avec 8 interactifs + 4 arrière-plan |

**Ce qui se mesure.** Par mode et par N : part des tranches sur cœur performance (par
thread et en tout), itérations par seconde (médiane et p10 par thread), nombre de
migrations apparentes (changement de type entre deux tranches), et pour le mélange
« moteur » : la vitesse des 8 threads de frame avec et sans les 4 threads de service.
Pour chaque thread, la classe relue par `objc2-foundation` au début et à la fin.

**Règle de décision.**
- Classe des workers de frame : la classe interactive (0), sauf si le tourniquet 47 donne
  **à la fois** une part sur cœur performance au moins égale à N = 8 **et** une vitesse
  p10 par thread meilleure au-delà du bruit, quel que soit le gain (DEC-130) ; même alors, la classe du système
  reste le défaut (réponse du mainteneur à la question 2, DEC-108) : le tourniquet reste un
  réglage de `task.frame_class`, et son chiffre est publié.
- Classe des workers de service : `utilitaire` si, dans le mélange « moteur », la vitesse
  des 8 threads de frame ne baisse pas au-delà du bruit avec les 4 threads de service à
  côté (DEC-130) ; sinon `arrière-plan`, à condition que les threads arrière-plan avancent (au moins
  une tranche par seconde : l'exposé d'Apple prévient qu'ils peuvent ne pas tourner du
  tout pendant longtemps).
- Ce que la classe dit au système : si, en mode `utilitaire` à N = 4, au moins 90 % des
  tranches sont sur cœur efficacité, la classe oriente bien le service sur cette machine ;
  sinon le design l'écrit comme un risque. Le **nombre** de workers de service n'est pas
  décidé ici : c'est une règle sur la topologie (DEC-105, §3.3 du design), que ce banc ne
  change pas.
- Processus bridé (cas A5 ci-dessous) : si les threads relisent toujours « interactive »
  alors que leur vitesse tombe à celle des cœurs efficacité, le design ajoute la détection
  du bridage aux faits qu'il lit ; sinon la relecture de classe suffit à le voir.
- **Repli si dans le bruit ou méthode inopérante** : interactive (0) pour la frame,
  utilitaire pour le service (documentation d'Apple : classe interactive pour le travail
  que l'utilisateur attend, utilitaire pour l'équilibre vitesse et énergie) ; pour le
  processus bridé, la relecture de classe seule.

**A5 — processus bridé (ajout après la relecture de conformité).** Le
système peut borner un processus entier (plafond de classe d'un processus en arrière-plan),
et une classe ne dépasse pas les limites posées au processus. On relance le mélange
« moteur » (8 interactifs + 4 utilitaires) avec le processus du banc lancé sous un plafond
posé par la commande du système `taskpolicy` (options d'arrière-plan et de classe
utilitaire, une série chacune). On mesure, pour chaque thread : la classe relue au début et
à la fin, la part des tranches sur cœur performance, la vitesse p10. La commande est
publiée dans la fiche.

## ordonnanceur — Partie B — Coût d'un réveil (priorité 1)
Index : [ordonnanceur.md](004-bancs-preparatoires-du-2026-11-18.md)

## Partie B — Coût d'un réveil (priorité 1)

**Question tranchée.** Ce que coûte de réveiller un worker endormi, côté réveilleur et
jusqu'à ce que le worker tourne, selon la classe des deux threads ; et donc combien de
temps un worker doit tourner à vide avant de dormir (le design retient « tourner au plus
le temps que coûte un réveil ») et quelle politique de réveil adopter. (Point 6 de la liste des mesures.)

**Candidates** (toutes à interface sûre) :
- B1. `std::thread::park` / `Thread::unpark` (toolchain 1.99.1 : sous macOS, un sémaphore
  de libdispatch derrière un état atomique ; lu dans le source de la bibliothèque
  standard au commit `58cf8f9c35`) ;
- B2. `crossbeam_utils::sync::Parker` (verrou et variable de condition : témoin
  négatif, il prend un verrou à chaque réveil) ;
- B3. attente active pure (`std::hint::spin_loop`, qui émet `isb sy` sur aarch64 d'après
  le source de `core` au même commit) sur une valeur atomique : témoin du coût minimal,
  à CPU plein.

**Charges.** Paires réveilleur → dormeur, classes (frame → frame : interactive →
interactive ; frame → service : interactive → utilitaire ; service → frame) ; le dormeur
dort depuis 50 µs, 1 ms, 16 ms et 200 ms avant le réveil (les cœurs entrent plus ou moins
profondément au repos) ; 100 000 réveils à 50 µs, 20 000 à 1 ms, 1 250 à 16 ms et 100 à
200 ms, soit une vingtaine de secondes par cas (amendé le 2026-11-17 : 100 000 réveils de
200 ms dureraient 5 h 30 par cas). Ces nombres sont des **réglages du banc**, avec ces
défauts : `T3DD_PREP_ORDONNANCEUR_B_WAKES` (`100000,20000,1250,100`, un nombre par durée de
`T3DD_PREP_ORDONNANCEUR_B_SLEEPS_US`, dans le même ordre), et les réveils d'échauffement
`T3DD_PREP_ORDONNANCEUR_B_WARMUP_WAKES` (`100,100,10,5`). Un centile au-delà de ce que le nombre de réveils permet
de lire (le p99 de 100 réveils, le p99,9 de moins de 10 000) est publié comme
**indicatif** ; aucune règle ne le lit. Puis « rafale » : un réveilleur réveille
k ∈ {1, 2, 4, 7} dormeurs, (a) tous d'un coup, (b) en chaîne (chaque réveillé réveille le
suivant).

**Ce qui se mesure.** Durée de l'appel de réveil côté réveilleur (ns : p50, p99, max) ;
latence entre l'appel et la première instruction du réveillé (µs : p50, p99, max) ;
allocations par réveil (0 attendu) ; pour la rafale, le temps jusqu'à ce que les k
tournent.

**Règle de décision.**
- Primitive de sommeil : B1 si elle tient ≤ 5 µs au p99 côté réveilleur, sans
  allocation ; ce p99 est le pire des trois paires aux durées de 50 µs, 1 ms et 16 ms (le p99
  de 100 réveils à 200 ms est indicatif, publié à part). B2 est écartée quel que soit son temps (verrou sur le chemin d'une frame,
  `07-conventions-rust.md`). Si B1 dépasse, le design le dit et la question devient un
  dossier de crate-frontière (DEC-083), sans rien décider ici.
- Durée de rotation avant sommeil : **le design ne la fixe plus par un nombre** (DEC-105) ;
  il l'**étalonne au démarrage** sur la machine où il tourne (§3.9 du design), et la plafonne
  par une fraction de la période d'image visée (1/256 par défaut). Ce banc dit si ce plafond
  est au-dessus du p99 d'un réveil (la rotation ne serait sinon jamais assez longue pour
  éviter un sommeil), **à la période de 120 images par seconde** (DEC-116 : 1/256 donne
  33 µs) ; s'il est dessous, le défaut passe à 1/128 (`005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §9,
  `task.spin_before_sleep_max_fraction`). Ce banc
  dit si l'étalonnage est juste : voir B4 ci-dessous. Pour les workers de service sur une
  machine à cœurs lents : 0 (aucune rotation) sauf si leur latence de réveil dépasse 1 ms
  au p50.
- Politique de réveil (`task.wake_policy`) : « en chaîne » si le temps pour que 7
  workers tournent n'est pas plus long que « d'un coup » au-delà du bruit (DEC-130) ; sinon « d'un coup »
  jusqu'au nombre de tâches poussées.
- **Repli si dans le bruit** : B1, étalonnage gardé pour la frame et 0 pour le service,
  réveil en chaîne (la politique la plus économe : l'exposé d'Apple demande de ne réveiller
  que ce que le travail justifie).

**B4 — l'étalonnage au démarrage (ajout de la seconde passe).** Ce n'est que la
bibliothèque standard : deux threads fraîchement créés, de classe interactive, se réveillent
l'un l'autre 200 fois par `park`/`unpark` (aller et retour) ; la valeur étalonnée est la
médiane d'un réveil, plafonnée par la fraction de la période d'image visée (pour le banc :
1/256 de la période d'image, 33 µs à 120 images par seconde, DEC-116) ; si le p90 dépasse 4 fois la médiane, le design prend le 10ᵉ centile au
lieu de la médiane. Ces trois nombres (200, 4, 10ᵉ centile) sont des réglages du design ;
le banc dit s'ils conviennent. À mesurer : durée totale de l'étalonnage (ms) ; valeur étalonnée sur
30 démarrages, machine calme et machine chargée, avec 200 **et** 400 allers et retours à
chaque démarrage (la règle se lit sans relancer) ; la valeur comparée est celle **d'avant le
plafond** (le plafond de 33 µs cacherait l'écart), la valeur plafonnée est publiée à côté ;
écart entre la valeur étalonnée et la médiane mesurée par B1 frame → frame **après 50 µs de
sommeil** (et, publié à côté, après 1 ms) ; part des démarrages où le repli se déclenche.

Pourquoi 50 µs et non 1 ms (amendé le 2026-11-17, sur l'essai à blanc du banc : un
aller-retour à chaud se réveille en environ 1 µs, B1 après 1 ms de sommeil en environ 8 µs ;
chiffres indicatif, essai à blanc non publié (branche `lot/P1-prep-ordonnanceur`, commit `79544ad`), qui ne fondent pas la règle : c'est le raisonnement qui suit qui la fonde).
Un aller-retour enchaîné ne laisse jamais le cœur s'enfoncer dans le repos : il mesure le
réveil d'un thread qui vient de s'endormir. C'est le cas que la rotation arbitre (un worker
qui vient de finir de tourner et s'endort), et B1 à 50 µs est la mesure la plus proche ; le
réveil après 1 ms dit autre chose (le coût du réveil d'un cœur au repos, que la rotation ne
peut pas éviter). **Règle d'origine, remplacée le 2026-11-19 par celle de `005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §3.25
point 5** (gardée ici pour mémoire : elle a été manquée, 0 % des démarrages) : l'étalonnage est gardé si, sur machine calme, il tombe à
± 30 % de la médiane de B1 frame → frame après 50 µs dans 90 % des démarrages et dure moins
de 20 ms ; sinon le design passe à 400 allers et retours ; si cela ne suffit pas, le design
le dit par amendement, avec l'écart mesuré à 50 µs et à 1 ms. Le banc publie aussi
la part des démarrages où le 10ᵉ centile a remplacé la médiane, et l'écart entre ce centile
et la médiane de B1. **Repli si dans le bruit** : étalonnage gardé.

## ordonnanceur — Seconde passe (2026-11-18) : parties C et D élargies (B3 et B2) … Questions ouvertes de la seconde passe (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`)
Index : [ordonnanceur.md](004-bancs-preparatoires-du-2026-11-18.md)

## Seconde passe (2026-11-18) : parties C et D élargies (B3 et B2)

Ajouté le 2026-11-18 par un agent de mesures, à la demande de l'agent qui conduit le chantier
(`docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md` §1.8), sur `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §3.23, §10 (table « notre boucle de
workers, ou une bibliothèque de tâches ») et §12 (« Tests et mesures de la seconde passe », ligne
« barre de D et files élargies », T-NON-11). **Les parties A à F ci-dessus ne changent pas** ; les ajouts sont marqués C4, C5 et
« D, candidates de la seconde passe ». Aucun chiffre ci-dessous n'est une mesure.

**Contraintes.** Celles de la seconde passe de `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md`
(« Contraintes communes de la seconde passe »), en plus des « Contraintes communes » ci-dessus.
Toolchain : **1.100.0** (DEC-118) pour les ajouts, et pour toute la mesure si les parties A à F ne
sont pas encore mesurées à leur lancement (aucun résultat de ce banc dans `bench/resultats/P1/` le
2026-11-18). Les ajouts tournent **dans le même lancement** que les parties A à F (une seule
fenêtre calme, une seule construction) ; si les parties A à F étaient mesurées avant, les ajouts
écrivent un fichier à part (`bench/resultats/P1/prep-ordonnanceur-tour2.json`, nom proposé). DEC-148 :
les nombres de threads des ajouts se disent en rapport de ce qui est lu (1, 2, 4, le nombre de cœurs
du niveau le plus rapide, tous les processeurs logiques), pas en nombres de la machine de mesure.

### D, candidates de la seconde passe (B2) : `forte`

**Question tranchée.** La barre de vitesse que l'ordonnanceur du moteur devra franchir dans
`bench/ordonnanceur` est-elle plus haute quand on y met les deux autres bibliothèques de tâches que le
design a lues (§10) ?

| Candidate | Version | Forme |
|-----------|---------|-------|
| `forte` | **à relever** : le design a lu `1.0.0-beta.2`, docs.rs montrait `1.0.0-alpha.4` ; l'auteur du banc prend la dernière publiée sur crates.io et l'écrit | son réservoir de threads, réglé au même nombre de threads ; `join` et ses portées pour D1 à D3 |

Licences (MIT OR Apache-2.0, à vérifier) et chaîne refaites par `cargo deny` avec le `deny.toml`
du dépôt. Une candidate qui ne se construit pas en Rust 1.100.0 ou ne passe pas `cargo deny` est
retirée, et la fiche du banc le dit.

**Charges et mesures.** D1 à D4, inchangées, mêmes mesures (temps de frame p50 et p99, efficacité,
allocations par frame en régime établi, et pour D4 le temps jusqu'à ce que les threads travaillent).

**Règle de décision, écrite avant la mesure** : celle de la partie D, sur **quatre** candidates au
lieu de deux — la barre est, pour chaque charge et chaque centile, le meilleur temps des quatre ;
l'ordonnanceur du moteur doit faire au moins aussi bien, avec zéro allocation par frame. Repli dans
le bruit : aucun changement de choix (le critère « capable » de DEC-102 a déjà tranché, §10).

### C4 et C5, partie C élargie (B3) : file à blocs, Chase et Lev, `crossbeam-deque`

**Question tranchée.** Une file de vol découpée en blocs (la famille de BWoS, OSDI 2023 : voleurs et
propriétaire travaillent rarement sur le même bloc) fait-elle mieux que la file de Chase et Lev, sur
la charge réelle du moteur — **peu de tâches**, une plage coupée en deux — et sur **des millions de
petites tâches** ? C'est la confirmation, ou non, de T-NON-11 (« ne pas changer Chase–Lev »).

**Candidates.** Ce banc ne contient aucune file écrite par nous (contrainte de cette demande, en tête
de page) :

| Forme | Ce qui la porte dans ce banc |
|-------|------------------------------|
| Chase et Lev | `crossbeam-deque` 0.8.8 (`Worker`, `Stealer`), déjà candidate de C1 : même algorithme, tampon qui grandit |
| file à blocs | **une bibliothèque publiée en Rust, à trouver par l'auteur du banc** (recherche sur crates.io, licence, `cargo deny`, ancienneté) ; ni le code ni la licence de BWoS ne sont vérifiés |
| file de vol à capacité fixe | pour information, une bibliothèque publiée de cette forme si elle existe (piste non vérifiée : `st3`), plus proche de la file fixe du moteur |

Si aucune file à blocs publiée n'est admissible, C4 et C5 ne mesurent que les autres formes, le
résultat le dit, et la question revient à l'architecte (question ouverte n° 1 ci-dessous).

**Charges** (valeurs proposées par la fiche, réglages du banc) :

- **C4 « peu de tâches »** (la charge réelle) : à chaque frame, chaque participant reçoit une plage
  de B blocs et la coupe en deux à chaque prise (moitié haute poussée, moitié basse gardée), jusqu'au
  bloc ; un bloc coûte le calcul de D1 sur 256 éléments ; les voleurs prennent des moitiés. Une file
  ne porte donc jamais plus de ⌈log₂ B⌉ entrées. B ∈ {64, 1 024} ; participants aux nombres
  ci-dessus ; 1 000 frames après 100 d'échauffement. (Le moteur coupe à la demande, §3.7 du design :
  ce découpage-là se mesure dans `bench/ordonnanceur`, qui demande son code.)
- **C5 « millions de petites tâches »** : un propriétaire pousse 2²⁰ tâches presque vides par frame,
  tous les autres volent ; puis chaque participant pousse et reprend les siennes pendant que les
  autres volent ; 100 frames après 10.

**Mesures.** Temps de frame (p50, p99) ; ns par poussée, par reprise, par vol réussi et par vol à
vide ; part des vols à vide ; allocations par frame en régime établi (`stats_alloc`, comme C1).

**Règle de décision, écrite avant la mesure** (`005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §12, DEC-130) :

1. **Admissibilité** : une forme qui alloue en régime établi (au moins une allocation sur les frames
   gardées) ne peut pas être la file locale du moteur (zéro allocation sur le chemin d'une frame,
   `07-conventions-rust.md`) ; sa vitesse est publiée, elle n'entre pas dans la règle.
2. **Sur C4** (charge réelle) : dans le bruit, **Chase et Lev reste** (T-NON-11). Si une file à blocs
   admissible est plus rapide **au-delà du bruit**, T-NON-11 est rouvert : l'architecte amende
   `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, chiffres à l'appui (DEC-130 : tout gain lisible compte).
3. **C5** est publié : un gain sur C5 seul ne change pas la file du moteur (ce n'est pas sa charge),
   il se note pour un usage qui en aurait (aucun en P1).
4. Les temps de C4 et C5 s'ajoutent à la barre de C : la file fixe du moteur, mesurée dans
   `bench/ordonnanceur`, doit les égaler, comme ceux de C1.

**Conçu, non mesurable ici.** Plus de 12 processeurs logiques ; plusieurs domaines de cache ou
nœuds mémoire (`bench/ordonnanceur`, conçu) ; une mémoire au modèle fort (x86-64),
où le gain des files à blocs sur les barrières du propriétaire n'est pas le même qu'ici, sur ARM.

**Sorties et nettoyage.** Dans le résultat de la mesure principale (ou le fichier à part
ci-dessus) ; rien d'autre ne reste.

### Questions ouvertes de la seconde passe (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`)

1. **C4 et C5 sans file à blocs publiée** : la comparaison attend-elle `bench/ordonnanceur`, ou une
   maquette d'une file à blocs (plus qu'une « boucle de référence », donc contraire à la règle de
   cette demande) est-elle admise dans ce banc ? Recommandé : attendre, et publier les autres formes.
2. **`forte`** : quelle version (bêta lue par le design, alpha vue sur docs.rs) ? L'auteur du banc
   prend la dernière publiée et l'écrit ; si elle est plus ancienne que celle que le design a lue, il
   le signale.

---

## ordonnanceur — Troisième passe (2026-11-18) : `bench/prep-panne-systeme/` … Questions de la troisième passe (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`) — tranchées par `005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §3.24, point 1
Index : [ordonnanceur.md](004-bancs-preparatoires-du-2026-11-18.md)

## Troisième passe (2026-11-18) : `bench/prep-panne-systeme/`

Ajouté le 2026-11-18 par un agent de mesures, à la demande de l'agent qui conduit le chantier
(`docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md` §1.8), sur `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` au commit `920ae5c` : §3.24 point 1
(panique attrapée par système), §8 (ligne T-JEU-8), §9 (`task.panic.on_system`), §12 (ligne « panique
d'un système ») et §13 (lignes DEC-204 et T-BUILD-1 amendé) ; sur `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md` §8 (ligne
T-BUILD-1 amendé) et §15.18 (profils `game-release`, `panic = "unwind"`, et `web-release`,
`panic = "abort"`) ; sur T-JEU-8, T-BUILD-1 et T-WEB-2 (`docs/regles/03-techniques-de-pointe/00-sommaire.md`),
DEC-204, DEC-130 et DEC-215. **Les parties A à F et la seconde passe ne changent pas.** Aucun chiffre
ci-dessous n'est une mesure.

| | |
|---|---|
| **Demandé par** | `005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §3.24 point 1 (« le banc `prep-panne-systeme` mesure la taille, la vitesse d'un graphe de systèmes et la durée de la récupération ; si le surcoût sort du bruit, le choix revient au mainteneur avec la mesure ») ; DEC-204 ; T-JEU-8 ; T-BUILD-1 amendé |
| **Informe** | le choix du profil du jeu livré (`game-release`, `panic = "unwind"`) et la frontière par lot de système ; voir « Le lot qu'il précède » |
| **Commande proposée** | depuis la racine du dépôt : `cargo run --manifest-path bench/prep-panne-systeme/Cargo.toml --target-dir target/bench/prep-panne-systeme --` ; la commande construit elle-même les quatre variantes ci-dessous, puis les lance ; parties choisies par `T3DD_PREP_PANNE_PARTS` (défaut : toutes) |
| **Sortie** | `bench/resultats/P1/prep-panne-systeme.json` |

**Question tranchée.** Que coûte au jeu livré la récupération d'une panique — le binaire compilé
avec `panic = "unwind"` et un `std::panic::catch_unwind` à la frontière de chaque lot de système —
face à un binaire compilé avec `panic = "abort"` : en taille de l'exécutable, en vitesse d'un graphe de
systèmes qui ne panique jamais, et, quand un système panique, en durée de la récupération jusqu'à sa
suspension au pas suivant et à l'événement `task.system_suspended` ?

**Ce qu'il ne mesure pas.** Le code de l'ordonnanceur (sa file, son graphe, ses workers) : c'est
`bench/ordonnanceur` (`ordonnanceur-L6`) et les tests de `ordonnanceur-L3` qui le jugeront ; le temps de
compilation ; la réponse `stop` de `task.panic.on_system` (un arrêt, pas une reprise) ; WebAssembly
(voir « Le chemin web ») ; Windows et Linux.

### La maquette

Bibliothèque standard seulement, plus `bench/shared` pour la partie « machine » ; aucune logique du
moteur, aucun `unsafe` (`#![forbid(unsafe_code)]`) ; la maquette la plus courte d'après les phrases de
§3.24 :

- **des systèmes** : 32 fonctions rangées dans une table et appelées par un appel indirect, comme un
  système qu'un module déclare ; chacune travaille sur ses deux colonnes `f32` de 65 536 lignes
  (`p += v × dt`, accès indexés, donc vérifiés : ce sont ces vérifications qui peuvent paniquer) ;
- **des emprunts** : chaque lot prend, pour chaque colonne qu'il touche, un **garde** — un compteur
  atomique augmenté à la prise et rendu par `Drop` —, comme les emprunts du nœud que le déroulement
  rend (§3.24) ; c'est ce qui donne au compilateur du travail de nettoyage à prévoir en `unwind` ;
- **un graphe de pas** : quatre étages de huit systèmes ; les systèmes d'un étage tournent en parallèle,
  l'étage suivant attend la fin du précédent ; chaque système est coupé en **lots** de lignes ;
- **des workers persistants** (threads créés une fois) ; les lots se distribuent par un compteur
  atomique partagé, la fin d'un étage s'attend en tournant sur un compteur atomique ; aucun verrou ;
  cette partie est identique dans toutes les variantes : **seule la frontière change** ;
- **la suspension** : un drapeau par système, lu au plan de chaque pas (plan nul s'il est levé) ;
  l'**événement** : un enregistrement (système, pas, message de la panique) poussé vers un thread
  lecteur ; la **relance** (`task.system.resume`) : le drapeau baissé.

### Les quatre variantes, et ce que chaque comparaison isole

Une variante est un exécutable à part. La frontière s'allume par une option de compilation du banc
(`boundary`), jamais par un commutateur à l'exécution, qui laisserait les deux chemins dans les quatre
binaires et fausserait la taille et l'optimisation.

| Variante | Profil | Frontière par lot | Rôle |
|----------|--------|:---:|------|
| A | `release` recopié du workspace (`panic = "abort"`) | non | **témoin** : les outils et les bancs aujourd'hui |
| B | le même | oui | le code de la frontière compilé là où rien ne déroule (outils, bancs ; le profil `web-release` aussi, en natif) |
| C | `game-release` recopié de `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/005-workspace-lot-outillage-p1.md` §15.18 (`inherits = "release"`, `panic = "unwind"`) | non | le déroulement seul |
| D | le même | oui | **la forme de DEC-204** : le jeu livré |

| Comparaison | Ce qu'elle isole |
|-------------|------------------|
| D contre A | **le surcoût de DEC-204**, celui que la règle lit |
| C contre A | ce que coûte la stratégie `unwind` seule |
| D contre C | ce que coûte la frontière quand le binaire déroule |
| B contre A | ce que coûte la frontière quand rien ne déroule |

À savoir : la bibliothèque standard livrée par Rust est compilée pour dérouler, quel que soit le
profil ; la reconstruire en `abort` demande un compilateur de nuit, exclu (DEC-212). Les chiffres
disent donc ce que la stratégie change à **notre** code et à celui des dépendances, comme pour le jeu
livré.

### Partie T — taille de l'exécutable

Les quatre exécutables, `strip = "symbols"` comme le profil du workspace. Mesures : taille du fichier ;
taille des sections de code et des tables de déroulement, lues par l'outil `size` du système (`-m`).
Comme la maquette est petite, une **masse de code** s'y ajoute : un programme plus gros, fait seulement
de bibliothèques tierces, construit en A et en C (**question ouverte n° 2** ; recommandé : les charges
chronométrées de `prep-ecs`, qui lient `hecs`). Masse de code : les charges de `prep-ecs` (question 2 tranchée par `005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §3.24 ; après les
lots, l'étape `game-release` de LT6 publie l'écart réel sur `p1-simulation`, qui va au mainteneur). Chaque exécutable est construit **deux
fois**, dossier de build vidé entre les deux : s'ils sont identiques à l'octet, un seul chiffre est
publié ; sinon les deux, et l'écart est signalé. Une taille est un compte : elle n'a pas de dispersion.

### Partie F — la frontière seule

Un thread. 10⁷ appels d'un lot vide, par l'appel indirect, après 10⁵ appels d'échauffement, dans les
quatre variantes. Mesure : ns par lot. C'est le pire cas en proportion : aucun travail ne cache le coût
de la frontière.

### Partie G — un graphe de systèmes qui ne panique pas

Le graphe de la maquette ; chaque système coupé en **1, 8 et 64 lots par nœud** (le coût de la
frontière se paie par lot) ; sur **1 worker** et sur **le nombre de cœurs du niveau le plus rapide**,
lu sur la machine (DEC-148) ; 1 000 pas par échantillon, après 100 pas d'échauffement ; les quatre
variantes. Mesures : temps d'un pas (p50 et p99 de chaque échantillon) ; ns par lot (temps du pas
divisé par le nombre de lots). Contrôle hors chronométrage : les colonnes finales sont identiques au bit
près dans les quatre variantes.

### Partie R — la récupération quand un système panique

Variante D seulement (en C, rien n'attrape la panique : le worker qui la porte mourrait). Le système n° 7 panique, au milieu de son lot, une
fois tous les 50 pas ; il est relancé 10 pas après sa suspension ; **200 paniques par échantillon**.
La panique part à deux profondeurs : dans la fonction du lot, et 32 appels plus bas, chaque appel
tenant un garde (le déroulement a alors 32 cadres et 32 gardes à défaire). Le crochet de panique est
celui du jeu livré (`005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §3.24, question 5 tranchée) : il copie le message dans l'événement
(ce que le journal recevrait) **et capture la pile d'appels sans la résoudre**
(`Backtrace::force_capture`) ; **cette mesure « avec capture » est la principale**, la même sans capture
est publiée pour information. `RUST_BACKTRACE` est
forcé à `0` et le résultat l'écrit.

| Mesure | Définition |
|--------|------------|
| déroulement | de l'instant juste avant l'appel qui panique au retour de `catch_unwind` (µs : p50, p99, max) |
| événement | du retour de `catch_unwind` à la réception de l'événement par le thread lecteur (µs : p50, p99, max) |
| pas de la panique | durée du pas où la panique a lieu, moins la médiane des pas sans panique |
| pas suivant | durée du pas d'après, système suspendu (plan nul), comparée à la médiane des pas sans panique |

**Contrôles** (hors chronométrage ; ce sont ceux des tests `panicking_system_is_suspended_others_run` et
`suspended_system_listed_and_resumed`, rejoués sur la maquette) : un événement et un seul par panique ;
tous les gardes rendus à la fin du pas (compteurs revenus à zéro) ; les 31 autres systèmes ont tourné à
chaque pas ; le système suspendu ne tourne plus jusqu'à sa relance, puis tourne de nouveau.

### Partie X — contrôle en `abort`

La variante B, lancée dans un processus enfant avec un système qui panique : le processus doit s'arrêter
par le signal d'abandon, sans aucun pas de plus. Ni chronométré ni décidant : il prouve que la
récupération n'existe que si le binaire déroule (§3.24).

### Protocole

- Contraintes de la seconde passe de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` et des « Contraintes communes » de cette page : Rust
  1.100.0, `apple-m2`, sans instrumentation, projet Cargo autonome hors du workspace.
- **Machine au repos demandée** ; sinon la levée du refus est décidée par l'agent qui conduit le chantier
  (DEC-103), et le résultat le dit, charge avant et après.
- **15 échantillons** par cas en F et en G ; **10 échantillons** de 200 paniques en R (2 000
  récupérations). Les variantes se lancent **en tourniquet** (A, B, C, D, puis B, C, D, A…), pour qu'une
  dérive de la machine ne tombe pas sur une seule variante.
- **Statistique** : médiane, écart interquartile publié ; un écart ne se lit que s'il dépasse **deux fois
  le plus grand écart interquartile** des deux séries comparées (DEC-103) ; le résultat publie, pour
  chaque comparaison, le rapport des médianes, les deux écarts interquartiles et le verdict « au-delà du
  bruit » ou « dans le bruit ». Le p99 d'un échantillon de 1 000 pas est lisible ; au-delà, un centile
  est publié comme indicatif.
- **Durée, estimée, pas mesurée** : quatre constructions de la maquette et deux de la masse de code,
  chacune deux fois (quelques minutes), puis de l'ordre de 5 minutes de mesure ; l'auteur du banc la
  remplace par la durée relevée.

### Règle de décision, écrite avant la mesure (DEC-204, lu avec DEC-130)

Lignes de vitesse : F, et G aux trois nombres de lots par nœud et aux deux nombres de workers, p50 et
p99.

1. **D contre A dans le bruit sur toutes les lignes de vitesse** : le choix de DEC-204 est confirmé pour
   la vitesse (`game-release` en `unwind`, frontière par lot).
2. **D plus lent que A au-delà du bruit sur au moins une ligne**, quelle que soit la taille de l'écart :
   le choix **revient au mainteneur avec la mesure** (DEC-204). Avant de le lui présenter, l'architecte
   lit la décomposition et cherche la combinaison (DEC-130) : si seule la frontière coûte (D contre C
   au-delà du bruit, C contre A dans le bruit), une frontière par nœud au lieu de par lot, par
   amendement de §3.24, remesurée (question 4 tranchée : elle tient les promesses de §3.24 si les lots
   réservés et abandonnés comptent comme finis et si l'événement n'est émis qu'une fois par nœud et par
   pas) ; si c'est la stratégie elle-même (C contre
   A au-delà du bruit), la frontière n'y peut rien, et le mainteneur reçoit la mesure telle quelle.
3. **D plus rapide que A au-delà du bruit** : publié ; le choix de DEC-204 reste (l'option la plus
   rapide, DEC-130).
4. **B contre A** : si la frontière coûte au-delà du bruit là où rien ne déroule, l'architecte amende
   §3.24 pour qu'elle ne soit compilée que dans un binaire qui déroule (`cfg(panic = "unwind")`, stable
   depuis Rust 1.60) : les outils, les bancs et le chemin web ne la paient plus. Dans le bruit : rien ne
   change.
5. **Taille (partie T)** : un compte, sans bruit ; la règle de DEC-103 ne s'y applique pas. Lecture
   stricte de DEC-204 : tout octet de plus de D sur A (maquette) et de C sur A (masse de code) est un
   surcoût hors du bruit, publié en octets et en part de l'exécutable, et présenté au mainteneur avec
   la mesure, **sans seuil ni catégorie** (`005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §3.24, question 1 tranchée ; DEC-130), et
   toujours de la même façon : l'écart en Kio et en %, sur la masse de code ; le détail, sections de code
   et tables de déroulement ; les chiffres de vitesse et de récupération ; le repli par nœud de la règle 2,
   comme option.
6. **Récupération (partie R)** : publiée, **sans seuil** : le design n'en donne pas, et le chemin de la
   panique n'est pas le chemin chaud (§3.24). Les contrôles doivent passer : un contrôle qui échoue (un
   garde non rendu, deux événements, un autre système arrêté) est un défaut de la maquette ou de la
   prémisse du design, revu avant la porte (question 3 tranchée : publiée sans seuil).

### Le lot qu'il précède

Aucun lot ne le nomme dans sa colonne « Dépend de » (`005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §14, `005-table-des-lots.md` §1.8) : il
précède **la porte de `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`**, donc tous ses lots. Le code dont il confirme le choix vit
dans trois lots, qui changeraient par amendement avant leur lancement si le mainteneur choisissait
autrement après une mesure hors du bruit : `ordonnanceur-L3` (le `catch_unwind` par lot de système, la
suspension, `panicking_system_is_suspended_others_run`, `panic_in_template_node_stops_in_order`),
`ordonnanceur-L5` (`task.system_suspended`, `task.system.resume`, `task.panic.on_system`,
`suspended_system_listed_and_resumed`) et `core-L0` (la table du profil `game-release`, `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/005-workspace-lot-outillage-p1.md`
§15.18), avec l'étape `game-release` de LT6.

### Le chemin web (`abort`)

**Ce qui se mesure ici** : seulement le natif. Les variantes A et B disent, sur arm64, ce que coûte le
code de la frontière quand rien ne déroule (règle 4) ; c'est le cas du profil `web-release`, mais
compilé pour la machine, pas pour WebAssembly.

**Conçu, non mesuré** : le module WebAssembly compilé avec `web-release`. La cible WebAssembly et un
moteur d'exécution ne sont installés qu'en CI, jamais sur la machine du mainteneur (`docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/005-workspace-lot-outillage-p1.md`
§15.18) ; la taille du `.wasm` est la question de `prep-web-wasm-compile`,
pas de ce banc. Le déroulement sous WebAssembly n'est pas mesuré : ce n'est pas une option du chemin
web (DEC-215, T-WEB-2 : `panic = "abort"`, une panique arrête la page ou le module de jeu, et rien du
moteur ne dépend de la reprise).

### Machine et plateformes (DEC-148)

Le banc tourne sur **arm64** sous macOS, sur la machine de mesure du moment : ses chiffres ne valent que
pour elle. **Conçu, non mesurable ici** : x86-64 sous Linux (tables de déroulement d'un autre format),
Windows (un autre mécanisme de déroulement, donc une autre taille et un autre coût), Android, iOS et les
consoles. Un chiffre de cette machine ne se transpose pas à une autre ; DEC-204 se relit sur chaque
plateforme quand une machine la mesure.

**Sorties et nettoyage (DEC-131).** Le résultat JSON seul ; les exécutables et les dossiers de build
des variantes et de la masse de code s'effacent après la mesure versée ; la sortie d'erreur du crochet
par défaut, s'il est lancé, va dans un dossier temporaire effacé à la fin de la commande.

### Questions de la troisième passe (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`) — tranchées par `005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §3.24, point 1

Réponses, dans l'ordre : (1) lecture stricte gardée : tout écart de taille va au mainteneur, sans seuil ni
catégorie, toujours présenté de la même façon ; (2) les charges de `prep-ecs` conviennent avant la porte, `p1-simulation`
à LT6 ensuite ; (3) récupération publiée sans seuil ; (4) frontière par nœud valable à deux conditions
(lots réservés comptés finis, un seul événement par nœud et par pas) ; (5) oui, la pile est capturée
sans être résolue, la mesure avec capture est la principale. **Aucun lot n'attend ce banc** : il
précède la porte de `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`. Les questions telles qu'elles étaient posées :


1. **La taille et DEC-204.** Une taille n'a pas de bruit : lue strictement, DEC-204 renvoie au mainteneur
   tout octet de plus, donc presque sûrement. Recommandé : cette lecture stricte (la taille est
   présentée au mainteneur avec la vitesse) ; l'architecte dit s'il lit DEC-204 autrement (par exemple :
   seule la vitesse décide, la taille est publiée).
2. **La masse de code de la partie T** : les charges de `prep-ecs` (bibliothèques tierces seulement)
   conviennent-elles ? L'exemple `p1-simulation`, plus représentatif, n'existe qu'après les lots, donc
   après la porte.
3. **Un budget pour la récupération ?** Le design n'en donne pas. Recommandé : publiée seulement ;
   sinon, l'architecte fixe un budget absolu (par exemple, la récupération tient dans le pas où elle a
   lieu).
4. **La frontière par nœud comme combinaison** : une frontière par nœud au lieu de par lot changerait-elle
   ce que §3.24 promet (les lots qui n'ont pas commencé ne sont pas pris ; ceux qui tournent finissent) ?
   À dire avant la mesure, pour que la règle 2 ait sa combinaison prête.
5. **Le crochet de panique du jeu livré** capture-t-il la pile d'appels ? Si oui, la mesure « avec
   capture » de la partie R devient la mesure principale.

---

## ordonnanceur — Dépouillement de la mesure (2026-11-18) … À remesurer
Index : [ordonnanceur.md](004-bancs-preparatoires-du-2026-11-18.md)

## Dépouillement de la mesure (2026-11-18)

Écrit par l'agent de mesures, sur deux résultats lancés par le mainteneur dans son Terminal. Les
chiffres de cette section sont ceux de ces deux fichiers et d'eux seuls ; **aucun n'est une
valeur de l'architecte ni du banc annoncé**. Chaque chiffre vaut pour la machine de mesure
seulement (DEC-148) : Windows, Linux, Android, iOS et les consoles restent conçus, non mesurés.

### Ce qui a tourné

| | Mesure principale | E2 (mode basse consommation actif) |
|---|---|---|
| Résultat versé | `bench/resultats/P1/prep-ordonnanceur.json` | `bench/resultats/P1/prep-ordonnanceur-basse-consommation.json` |
| Commande | `cargo run --manifest-path bench/prep-ordonnanceur/Cargo.toml --target-dir target/bench/prep-ordonnanceur --` | `T3DD_PREP_ORDONNANCEUR_PARTS=E2 cargo run --manifest-path bench/prep-ordonnanceur/Cargo.toml --target-dir target/bench/prep-ordonnanceur --` |
| Parties | A, A5, B, B4, C, D, E, F | E2 |
| Commit mesuré | `51bdf39d766c43b3efd22ffcb25472ad7f087a15` (arbre détaché) | le même |
| Date | 2026-11-18, de 22:00 à 22:33 (heure locale), dont 31 min de mesure | 2026-11-18, de 22:45 à 22:48, dont 2 min de mesure |
| Machine | MacBook Pro `Mac14,6`, Apple M2 Max, 8 cœurs performance et 4 cœurs efficacité (12 processeurs logiques), 96 Gio, macOS 27.0 (26A428) | la même |
| Compilateur | Rust 1.100.0 (`0ef1bc386`, LLVM 23.1.5), programme mesuré en `release`, `apple-m2`, LTO complet, `panic = "abort"` ; la partie F en profil `dev` | le même |
| Secteur | **secteur** (`AC Power`), batterie à 80 % | **batterie** (`Battery Power`, 78-80 %, en décharge) |
| Mode d'énergie relevé | `pmset` : `powermode 2` ; `NSProcessInfo` : mode basse consommation **inactif** ; pression thermique 0, état « nominal » au début, à la fin et à la construction | `pmset` : `powermode 1` ; mode basse consommation **actif** ; pression thermique 0, « nominal » |
| Intégrité | `integrity_problems` vide, `trial` faux, aucun compilateur ni cargo avant ou après | idem |

Le banc relève donc **aussi le mode de puissance** (`pmset powermode`, 2 = haute puissance, 1 = basse
consommation) à côté du mode basse consommation de `NSProcessInfo` et de la source d'alimentation. La
partie A de la mesure principale tourne en mode haute puissance, comme la demande le prévoit.

**Machine au repos (DEC-103) : non.** Le champ `machine_at_rest` du banc dit « vrai », mais sa limite
est 400 % d'un cœur (un tiers de la machine, 1 200 % en tout) et il ne la lit qu'au départ et à la fin.
D'autres sessions du mainteneur travaillaient pendant la mesure. Charge des autres programmes au
départ de chaque partie : A 314 %, A5 154 %, B 345 %, B4 148 %, C 172 %, D 125 %, E 427 %, F 417 % ;
charge moyenne (1 min) de 4,3 au départ à 16,0 à la fin ; processus les plus gourmands : `node`
(jusqu'à 298 %), la machine virtuelle du système (jusqu'à 50 %), un navigateur, un terminal, un `git`. Pour E2 :
157 % au départ, 347 % à la fin, une machine virtuelle à 172 % à la fin. **Tout chiffre ci-dessous est
donc pris sous charge étrangère** ; la partie A en dépend le plus (la demande le dit : elle mesure le
placement *sous cette charge*), et elle se relance sur une machine calme au rapport de P1.

**Changement de commit pendant la mesure (DEC-124) : rien de mis de côté.** Des documents ont été
commités sur `develop` dans le dépôt principal pendant la mesure ; l'arbre mesuré est un arbre
détaché à part. Le banc a enregistré, dans les deux résultats : `commit` = `51bdf39d…` (relu à la fin :
le contrôle « le commit a changé pendant la mesure » n'a rien levé), `tree_changes` = `{ start: [], end: [] }`
(arbre propre au départ et à la fin), `integrity_problems` = `[]`, `publication_note` absent. Aucune
note de publication n'est donc nécessaire. Le résultat n'est pas « mis de côté ».

**Première tentative de E2 (22:42)** : refusée par le banc, comme prévu, parce que le mode basse
consommation n'était pas actif au lancement. Elle a laissé un dossier d'échec (`failed.json`), effacé
et non publié (DEC-131). Les chemins de E2 sont masqués : `E2_MAIN_RESULT` pointait vers le dossier
temporaire de la session, il est écrit `<temp>/mesures/resultats/prep-ordonnanceur.json` dans le résultat
versé ; le résultat principal est `bench/resultats/P1/prep-ordonnanceur.json`.

**Ce que ce lancement ne contenait pas (non mesuré).** Le banc au commit `51bdf39` ne porte ni
`forte`, ni les charges C4 et C5 (aucun des deux paquets dans ses `Cargo.toml`, la
liste `D_CANDIDATES` du résultat est `sequential, rayon-core, rayon-core-scope, chili`, aucun réglage
C4/C5). La « seconde passe » de cette page (D élargie, file à blocs contre Chase et Lev) est donc
**non mesurée** : voir la fin de cette section.

**Lecture « DEC-130 »** : le banc la publie à côté de la règle écrite pour Q-S1, Q-S4 et Q-S5 (champ
`dec_130`) ; pour **Q-S2 il ne la publie pas** (sa règle écrite porte un seuil de 3 %, que DEC-130
retire) : je l'ai appliquée moi-même sur les chiffres qu'il publie, et je le dis à l'endroit voulu.
Les budgets absolus ne changent pas. Règle de bruit : un écart ne compte que s'il dépasse deux fois
le plus grand écart interquartile des deux séries (DEC-103).

### Verdicts

| Question | Réponse en une ligne |
|----------|----------------------|
| Q-S1 classe de frame | interactive reste le défaut (DEC-108) ; le tourniquet 47 remplit la condition : chiffre publié |
| Q-S2 classe de service | **DEC-130 : arrière-plan** (la règle écrite, avec son seuil de 3 %, disait utilitaire) ; l'utilitaire n'oriente pas le service sur les cœurs efficacité : risque |
| Q-S3 réveil et rotation | `park`/`unpark` **manque** le budget de 5 µs au p99 ; plafond 1/256 gardé ; rotation du service : 0 |
| Q-S4 politique de réveil | dans le bruit : repli, **en chaîne** |
| Q-S5 files | file locale et file globale à nous confirmées ; budget de 20 µs de la file bornée **manqué** à 12 producteurs |
| Q-S6 barre de vitesse | publiée ; `rayon-core` (`join`) fixe presque toute la barre, `chili` celle des petites tâches |
| Q-S7 cadence de relecture | **2 000 ms**, relecture complète (2,96 µs au p99) |
| Q-S8 poids | publié ; (c) ajoute 0,18 s au build à froid, dans le bruit, sous les 3 s |
| Q-S9 étalonnage de la rotation | dans le bruit : gardé ; mais il mesure 1,2 µs là où B1 dit 7,5 µs : à amender |
| Q-S10 processus bridé | la classe relue ne suffit pas : détection du bridage à ajouter |
| E2 | le mode basse consommation ne change pas le nombre de cœurs ; il ralentit les cœurs performance de 16,5 % |

### Partie A — placement des threads par classe

**Étalonnage.** Les deux premières méthodes (un thread seul, chaîne puis noyau de débit) ne séparent
pas les cœurs : rapports 0,9998 et 0,980 (seuil 1,5). Un thread seul en arrière-plan tourne donc
aussi vite qu'un thread interactif : confirmation de l'hypothèse de l'essai à blanc (le système ne
met un thread sur un cœur lent que si la machine est occupée). La troisième (saturée, noyau de débit,
12 threads) sépare à 4,03 : référence « performance » 503,2 M itérations par seconde, « efficacité »
124,9 M. Les parts ci-dessous sont lues avec elle. `pose_failures` = 0 partout ; chaque classe posée
est relue égale au début et à la fin, sauf le tourniquet 47, relu « défaut » (il sort le thread des
classes, comme la demande le dit).

**Part sur cœur performance et vitesse p10 par thread, N = 8** (une série de 10 s par mode, les modes
tirés dans un ordre au hasard, sous une charge étrangère qui varie d'une série à l'autre) :

| Mode | part perf. | p10 par thread (M it/s) | migrations apparentes |
|------|-----------:|-----------------------:|----------------------:|
| aucune classe | 0,839 | 125 | 11 921 |
| interactive (0) | 0,906 | 342 | 15 510 |
| interactive (−4) | 0,859 | 125 | 8 600 |
| initiée par l'utilisateur | 0,953 | 490 | 5 533 |
| défaut | 0,772 | 123 | 9 596 |
| utilitaire | 0,602 | 122 | 50 683 |
| arrière-plan | 0,237 | 13 | 91 |
| tourniquet 47 | 0,993 | 499 | 366 |

À N = 1, tous les modes tiennent plus de 99 % de tranches sur cœur performance (l'arrière-plan aussi :
99,4 %) ; à N = 4, plus de 92 % sauf l'arrière-plan (26 %, donc 74 % sur cœurs efficacité) ; à N = 12
et 16, entre 52 % et 81 %
(les 4 cœurs efficacité sont occupés par force : 8 cœurs performance sur 12). Le classement des
classes entre elles (par exemple « initiée par l'utilisateur » devant « interactive (0) » à N = 8)
**n'est pas lu** : les séries se suivent sous une charge étrangère qui change, et aucune règle ne le lit.

**Q-S1.** Règle écrite : tourniquet 47 seulement s'il tient au moins autant de tranches sur cœur
performance à 8 threads et un p10 meilleur d'au moins 10 % au-delà du bruit ; même alors la classe du
système reste le défaut (DEC-108).
- Réponse du banc : part 0,993 contre 0,906 ; p10 par thread 499,4 M contre 342,2 M (+45,9 %) ; écart
  157,2 M, bruit (deux fois le plus grand écart interquartile : 39,1 M) ; hors du bruit.
- Verdict DEC-130 (publié par le banc, `dec_130.round_robin_meets_the_condition` = vrai) : le
  tourniquet remplit la condition, quel que soit le gain. **`task.frame_class` reste interactive (0)**
  (DEC-108) ; le chiffre va au rapport de P1 et le manuel dit ce que `fixed_realtime` fait gagner
  (p10, part) et perdre (le thread sort des classes du système, il est relu « défaut »).
- Ouvert : sous charge étrangère, le tourniquet l'emporte en partie parce qu'il passe devant les autres
  programmes ; à N = 4 et N = 1 les deux sont à égalité (p10 497 M contre 494 M ; 479 M contre 477 M). À
  remesurer sur machine calme. E2 donne le même profil (voir plus bas).

**Q-S2.** Règle du design : utilitaire si, dans le mélange (8 threads de frame + 4 de service), la
vitesse des threads de frame ne baisse pas au-delà du bruit à côté des 4 de service ; sinon
arrière-plan, si ses threads avancent (au moins une tranche par seconde).
- Réponse du banc : les 8 threads de frame, médiane de leurs médianes, 502,52 M it/s seuls et
  502,10 M avec 4 threads utilitaires : −0,083 %. Écart 417 562 it/s, bruit 5 020 : **hors du bruit**.
  Avec 4 threads d'arrière-plan : 503,04 M des deux côtés, écart nul ; les threads d'arrière-plan
  avancent (au moins 2 564 tranches par seconde, seuil 1). Hors médiane : part des tranches de frame
  sur cœur performance 0,834 avec l'utilitaire (0,939 seuls) contre 0,904 avec l'arrière-plan (0,927
  seuls) ; p10 par thread de frame 125 M avec l'utilitaire (496 M seuls) contre 406 M avec
  l'arrière-plan (493 M seuls). Les 4 threads utilitaires prennent donc des cœurs performance à la
  frame une partie du temps ; ceux d'arrière-plan n'en prennent pas (part du service sur cœur
  performance : 0,264 contre 0,000).
- Le banc publie « utilitaire » parce que sa règle écrite garde un seuil de 3 % ; DEC-130 le retire.
- **Verdict DEC-130 : arrière-plan.** La vitesse des threads de frame baisse au-delà du bruit à côté
  du service utilitaire, et les threads d'arrière-plan avancent. Réserve à dire : l'écart de −0,083 %
  vaut quatre pas de l'horloge (une tranche de 200 µs se lit à 41,7 ns près, soit 0,02 % par pas) et le
  bruit mesuré est presque nul parce que les médianes sont quantifiées ; l'architecte confirme la
  lecture, appuyée par le p10 et la part de tranches, qui vont dans le même sens et sont bien plus
  grands.
- **Lecture de l'architecte (2026-11-19)** : confirmée. Écart 417 562 it/s, bruit 2 × 2 510 = 5 020,
  le cas d'horloge de `bench/shared/src/noise.rs` ne s'applique pas (un écart interquartile n'est pas
  nul) : hors du bruit, la règle donne `idle`. Le design (`005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §3.25 point 1, §13
  question 7) le porte au mainteneur, en recommandant d'appliquer la règle ; garder `economy` serait
  un écart à DEC-130. La question se tranche sur la remesure au calme (tranches de 2 000 µs pour A,
  1 000 µs pour Aservice).
- Ce que la classe dit au système : à N = 4, **7,3 %** seulement des tranches utilitaires tombent sur
  les cœurs efficacité (seuil 90 %) : l'utilitaire **n'oriente pas** le service sur cette machine ;
  le design l'écrit comme un risque. L'arrière-plan, lui, tient 100 % du service sur les cœurs
  efficacité dans le mélange (74 % à N = 4 seul).
- Ouvert : l'arrière-plan à N = 12 et 16 tient la vitesse p50 des threads à 90 M et 67 M it/s, avec
  1 244 tranches par seconde au pire : il avance, mais lentement ; le design doit dire que le service
  en arrière-plan est lent par construction. À remesurer calme.

**Q-S10 / A5.** Le processus du banc lancé sous `taskpolicy -c utility` (puis `-b`), mélange 8 + 4,
une série chacune.

| Plafond | classe relue des workers (début, fin) | part perf. de frame | p10 de frame (M it/s) | classe du thread principal |
|---------|---------------------------------------|--------------------:|----------------------:|----------------------------|
| `taskpolicy -c utility` | interactive, interactive | 0,318 | 112,5 (cœurs efficacité : ~125) | utility |
| `taskpolicy -b` | interactive, interactive | 0,000 | 8,3 (**15 fois** sous la référence efficacité) | interactive |

- Règle : si les threads relisent « interactive » alors que leur vitesse tombe à celle des cœurs
  efficacité, le design ajoute la détection du bridage. **C'est le cas des deux bridages** : la classe
  relue ne suffit pas.
- Observation utile : sous `-c utility`, la classe du thread principal du processus se lit « utility »
  (indice de bridage) ; sous `-b` elle se lit « interactive » : aucun indice par la classe. Une
  détection par la vitesse (sonde) est donc nécessaire dans le second cas.
- Ouvert : une série par plafond ; sous charge étrangère.

### Partie B — réveil, rotation, étalonnage

Tous les cas de la demande ont tourné (3 primitives × 3 paires × 4 durées de sommeil) avec 0 allocation
par réveil. Le p99,9 d'un cas de moins de 10 000 réveils est indicatif ; les cas à 200 ms le sont aussi.

**Q-S3, primitive de sommeil.** Règle : `park`/`unpark` si le p99 côté réveilleur ≤ 5 µs, sans
allocation, le pire des trois paires à 50 µs, 1 ms et 16 ms.
- Réponse : p99 de l'appel de réveil entre **6,96 µs** (frame → service, 50 µs) et **83,8 µs**
  (service → frame, 50 µs) ; aucun des neuf cas lus ne tient 5 µs (p50 de 0,46 à 4,5 µs). Allocations :
  0. À titre de comparaison, `Parker` : p99 de 6,8 à 402 µs (écartée de toute façon, verrou) ; attente
  active : p99 de 0,13 à 3,5 µs, à CPU plein.
- **Verdict : manqué.** Le design le dit ; la question devient un dossier de crate-frontière (DEC-083),
  rien n'est décidé ici. Réserve : ce p99 vient d'une machine chargée (345 % au départ de B) ; avant
  d'ouvrir un dossier d'`unsafe`, remesurer B sur machine calme.

**Q-S3, plafond de rotation.** Le plafond (1/256 de la période d'image à 120 images par seconde)
vaut 32,55 µs ; le p99 d'un réveil après 1 ms de sommeil (frame → frame) est de 29,38 µs. **Il est
au-dessus : 1/256 reste.** La marge est de 3,2 µs. Réserve : à 50 µs de sommeil (le cas que la rotation
arbitre, B4), le p99 est de 660 µs, très au-dessus du plafond ; la règle lit 1 ms.

**Q-S3, rotation du service.** Latence de réveil p50 du service au pire de 13,1 µs, bien sous 1 ms :
**0** (le service ne tourne pas à vide).

**Q-S4, politique de réveil.** Sept dormeurs, 5 000 tours : temps jusqu'à ce que les 7 tournent, p50
16,29 µs d'un coup (écart interquartile 7,93 µs), 20,50 µs en chaîne (5,67 µs) ; rapport 1,26 ; écart
4,2 µs contre un bruit de 15,9 µs.
- Verdict DEC-130 (publié par le banc) : **dans le bruit : repli, en chaîne.** La règle écrite
  (seuil de 20 %) aurait donné « d'un coup » ; DEC-130 le lit autrement.
- Autres tailles (p50) : 1 dormeur 8,1 µs d'un coup, 7,8 en chaîne ; 4 dormeurs 14,1 et 13,9. Coût côté
  réveilleur à 7 dormeurs : 9,7 µs d'un coup, 1,0 µs en chaîne.

**Q-S9 / B4, étalonnage au démarrage.** 30 démarrages par cas, 200 puis 400 allers et retours.
- Machine « calme » du banc (sa limite : moins de 400 %) : valeur étalonnée 1,17 µs (200 allers et
  retours ; écart interquartile 42 ns), 1,13 µs (400) ; durée 0,60 ms (p50, max 1,7 ms), 1,09 ms ; 100 %
  des démarrages sous 20 ms ; le repli au 10ᵉ centile n'est jamais pris. Machine chargée : 2,88 µs ;
  durée p50 1,4 ms (max 33 ms), 96,7 % des démarrages sous 20 ms à 200 allers et retours, 100 % à 400.
- Référence B1 frame → frame : 7,50 µs après 50 µs de sommeil, 8,25 µs après 1 ms. L'étalonnage tombe
  **6,3 µs sous B1** (−84 %) ; **0 %** des démarrages à ± 30 % de B1.
- Règle appliquée : l'écart (6,3 µs) ne dépasse pas deux fois l'écart interquartile de B1 (3,29 µs,
  soit 6,58 µs) : **dans le bruit, repli : gardé** (durée sous 20 ms dans 100 % des démarrages calmes).
  Le banc publie à côté, sans verdict, la lecture sans la règle du bruit : elle donnerait « manqué »
  (0 % à ± 30 %).
- Ouvert, et à dire : le verdict « gardé » tient à la largeur de l'écart interquartile de B1, qui vient
  de la charge de la machine ; l'écart de 6,3 µs est à 0,3 µs de la limite du bruit. Passer à
  400 allers et retours ne change rien (1,13 µs). Ce que l'étalonnage mesure (un aller-retour à
  chaud) n'est pas le réveil d'un thread qui vient de s'endormir (7,5 µs) : amendement à examiner.
  À remesurer sur machine calme.

### Partie C — files

**Q-S5.** Règle : le design garde sa file fixe et sa file globale bornée si la file qui grandit alloue
en régime établi (au moins une allocation sur les frames gardées) à n = 200 ou 1 000, et si
l'`Injector` alloue pour tout nombre de producteurs.
- C1 (`crossbeam-deque`, 7 voleurs, 10 000 frames) : **n = 200 : 6,0 allocations par frame** (9 939
  frames sur 10 000 en ont) ; **n = 1 000 : 19,8 par frame** (9 993 frames) ; n = 32 et 64 : 0 (publiés, non lus).
- C2 (`Injector`) : 15,9 (1 producteur), 24,0 (4), 27,7 (12) allocations par 1 000 éléments ; le premier
  chiffre est 1 000 ÷ 63 (un bloc tous les 63 éléments, comme lu dans la source).
- **Verdict : confirmé, le design garde sa file fixe et sa file globale bornée** (DEC-130 ne change pas
  cette partie : c'est un compte).
- Références pour le banc annoncé (médianes de C1, horloge retirée, par élément et par vol réussi, et
  écart interquartile de C1 ; DEC-130, sans marge : la file du moteur ne doit pas être plus lente
  que C1 au-delà du bruit) :

| n | poussée (ns) | retrait (ns) | poussée + retrait (ns, écart interq.) | vol réussi (ns, écart interq.) | vol à vide (ns, horloge comprise) |
|--:|-----:|-----:|-------:|-------:|-----:|
| 32 | 133,0 | 255,9 | 388,9 (47,0) | 344,8 (20,7) | 63,6 |
| 64 | 150,5 | 281,4 | 431,9 (255,2) | 367,6 (115,9) | 78,5 |
| 200 | 131,2 | 191,8 | 323,0 (53,8) | 331,7 (24,8) | 56,9 |
| 1 000 | 142,4 | 253,3 | 395,7 (86,1) | 352,5 (38,5) | 62,5 |

  Le banc publie aussi les seuils de la règle écrite (110 % de ces médianes) : 427,8 / 379,3 ns à
  n = 32, 475,0 / 404,3 à 64, 355,3 / 364,9 à 200, 435,3 / 387,8 à 1 000 (poussée + retrait / vol).
  C2 et C3 par opération (médiane, horloge retirée) : C2 retrait 283-341 ns, poussée 12-290 ns selon
  les producteurs ; C3 retrait 364-1 474 ns, poussée 170-645 ns.
- **C3 (`ArrayQueue`, 12 producteurs, 8 consommateurs)** : p99,9 de la poussée **278,5 µs**, du retrait
  143,4 µs (max de l'opération 4,2 ms) ; à 4 producteurs 44 et 80 µs ; même à 1 producteur le retrait
  est à 53 µs au p99,9. Budget : 20 µs. **Manqué** : le design ajoute une file globale par famille de
  workers et réduit le nombre de producteurs par file (règle écrite). Réserve forte : 12 producteurs
  et 8 consommateurs font 20 threads sur 12 processeurs, sous charge étrangère ; ces queues de
  distribution viennent peut-être de la préemption, pas de la file. À remesurer calme avant de
  rien changer.

### Partie D — bibliothèques de tâches (barre de vitesse)

Toutes les candidates ont un pool dans la classe interactive (relue avant et après) : aucune n'est
écartée de la barre. Temps de frame (p50 ; p99) en µs ; « seq. » = le témoin séquentiel ; les allocations
par frame sont celles de `stats_alloc` en régime établi. Le p50 de la meilleure candidate est la barre.

| Charge, threads | `rayon-core` (join) | `chili` | seq. | barre p50 / p99 |
|-----------------|--------------------|---------|------|-----------------|
| D1, 1 | 1 480 ; 1 668 | 1 489 ; 1 612 | 1 476 | 1 480 (rayon) / 1 612 (chili) |
| D1, 4 | 376 ; 399 | 1 472 ; 14 638 | | 376 / 399 (rayon) |
| D1, 8 | 231 ; 347 | 479 ; 753 | | 231 / 347 (rayon) |
| D1, 12 | 314 ; 889 | 512 ; 635 | | 314 (rayon) / 635 (chili) |
| D2, 8 | 673 ; 1 111 | 1 218 ; 1 870 | 4 435 | 673 / 1 111 (rayon) |
| D2, 12 | 764 ; 1 164 | 1 215 ; 1 526 | | 764 / 1 164 (rayon) |
| D3, 8 | 8,6 ; 47,3 | 0,8 ; 1,0 | 0,1 | 0,75 / 1,0 (chili) |
| D3, 12 | 15,2 ; 38,0 | 0,8 ; 1,8 | | 0,83 / 1,8 (chili) |
| D4, 8 | 823 ; 4 344 | 1 306 ; 2 304 | 4 549 | 823 (rayon) / 2 304 (chili) |
| D4, 12 | 871 ; 2 416 | 1 297 ; 2 985 | | 871 / 2 416 (rayon) |

La barre complète (1, 2, 4, 8 et 12 threads, D1 à D4, p50 et p99) est dans `Q-S6_speed_bar.bars` du
résultat. `rayon-core` avec `scope` (D3 seulement) : 5,6 à 40,8 µs et **200 allocations par frame**.
- Efficacité à 8 threads (accélération ÷ 8) : `rayon-core` D1 **79,8 %**, D2 **82,4 %**, D4 69,1 %,
  D3 0,12 % ; `chili` D1 38,5 %, D2 45,5 %, D4 43,6 %, D3 1,4 %.
- Allocations par frame : `rayon-core` (`join`) **0** sur D1 à D4 ; `chili` de 4,3 (D1, 1 thread) à 75,7
  (D2, 12 threads) sur D1, D2, D4, et 0,006 à 0,009 sur D3 ; `rayon-core` `scope` 200.
- D4 : temps jusqu'à ce que 8 threads travaillent, p50 : `rayon-core` 64 µs (8 threads) et 86 µs
  (12) ; `chili` 352 et 338 µs. `rayon-core` n'y arrive pas dans 36 frames sur 1 000 à 8 threads
  (p99 de la frame : 4,3 ms).
- `chili` à 4 threads sur D1 : 1 472 µs au p50, aussi lent que le témoin séquentiel, p99 14,6 ms : à
  surveiller (le fil de battement sous charge étrangère ?).
- **Verdict** : publié, comme la demande le dit. La barre du banc annoncé est le meilleur des
  candidates comparables, par charge et par centile, avec **zéro allocation par frame** (que
  `rayon-core` `join` atteint, `scope` et `chili` non). Repli dans le bruit : aucun changement de
  choix. Le choix « bibliothèque de tâches ou notre boucle » reste au mainteneur (DEC-102), sur le
  banc annoncé.
- Ouvert : toutes ces vitesses sont prises sous charge étrangère ; à N = 12 les 12 processeurs sont
  partagés avec d'autres programmes ; à remesurer calme (D1, D2 à 12 threads, p99 en particulier).

### Partie E — relecture de la topologie, E2

**Q-S7.** Coût (µs, p50 ; p99), allocations par lecture :

| Lecture | p50 | p99 | allocations |
|---------|----:|----:|------------:|
| relecture complète (clés des deux niveaux, état thermique, mode basse consommation) | 2,67 | **2,96** | 10 |
| `hw.perflevel0.logicalcpu` seule | 1,29 | 1,58 | 5 |
| `activeProcessorCount` | 0,34 | 0,37 | 0 |
| `available_parallelism` | 0,29 | 0,33 | 0 |
| relecture de la classe d'un thread | 0,035 | 0,036 | 0 |
| état thermique ; mode basse consommation | 0,034 ; 0,033 | 0,035 | 0 |
| `gdt_cpus::CpuInfo::detect()` (au démarrage seulement) | 43,9 | 50,4 | 105 |
| toutes les clés `hw.perflevel*` par `sysctl` (au démarrage) | 33,1 | 36,5 | 132 |

- Règle : 2 000 ms si la relecture complète coûte au plus 50 µs au p99. **Verdict : 2 000 ms**, la
  relecture complète (2,96 µs, soit 6 % du budget). Allocations : jamais sur le chemin d'une frame
  (tâche de service).
- Ouvert : la machine était chargée (427 % au départ de E) ; le coût est tellement sous le budget que la
  réserve n'y change rien. `CpuInfo::detect()` frôle 50 µs : sans conséquence, il ne s'exécute qu'au démarrage.

**E2 (mode basse consommation actif).** Le banc a refusé le lancement tant que le mode n'était pas
actif ; mode relu actif au départ, à la construction et à la fin.
- **Nombre de cœurs disponibles : inchangé.** `activeProcessorCount` 12 dans les deux modes ;
  `hw.perflevel0.logicalcpu` 8 et `logicalcpu_max` 8, `hw.perflevel1.logicalcpu` 4 ; `gdt-cpus` : 8
  cœurs performance, 4 efficacité. **Le design l'écrit** : le mode basse consommation ne change pas
  le nombre de cœurs ; la relecture garde l'état thermique pour le journal (règle de E).
- **Vitesse : changée.** Référence « performance » de la partie A : **420,2 M it/s** en mode basse
  consommation contre 503,2 M dans la mesure principale (**−16,5 %**) ; référence « efficacité » :
  125,2 M contre 124,9 M (inchangée). Le nombre de cœurs ne le dit pas : seule la lecture du mode
  basse consommation (ou un étalonnage) le voit.
- **Réserve de lecture : E2 a tourné sur batterie** (la mesure principale, sur secteur). Le mode
  basse consommation et la batterie sont deux changements à la fois : les −16,5 % ne se rapportent pas
  au seul mode. À remesurer secteur branché, mode actif.
- **Répartition de la partie A à N = 8** (E2, avec ses propres références ; la charge étrangère
  n'est pas celle de la mesure principale : 157 % puis 347 %) : part sur cœur performance, p10 par
  thread (M it/s) : interactive 0,871 ; 125 | tourniquet 47 0,996 ; 417 | aucune classe 0,968 ; 415 |
  utilisateur 0,977 ; 415 | défaut 0,958 ; 414 | utilitaire 0,918 ; 286 | arrière-plan 0,246 ; 11. Le
  profil des classes **ne change pas** : le tourniquet tient les cœurs performance, l'arrière-plan
  reste sur les cœurs efficacité (75 %), l'interactive a une queue de tranches sur cœurs efficacité.
  Le détail des parts entre les deux mesures ne se compare pas (charges différentes, source
  d'alimentation différente) ; la ligne « interactive » (0,871 contre 0,906) et le p10 de 125 M
  (contre 342 M) vont dans le même sens que la mesure principale, sans qu'on puisse en tirer plus.

### Partie F — poids des dépendances (dev, 5 constructions à froid par variante)

| Variante | build à froid (s, p50 ; écart interq.) | incrémental (s, p50) | build release (s) | exécutable release |
|----------|---------------------------------------:|---------------------:|------------------:|-------------------:|
| (a) `sysctl` | 5,68 ; 0,39 | 0,136 | 4,45 | 302 704 o |
| (b) + `gdt-cpus` | 5,64 ; 0,34 | 0,138 | 4,35 | 336 176 o (+33 472) |
| (c) + `objc2-foundation` | 5,86 ; 0,11 | 0,191 | 4,64 | 353 488 o (+50 784, +16,8 %) |

- Règle : publiée ; (c) ajouterait plus de 3 s au build à froid du moteur → signalé au rapport de P1.
  **(c) contre (a) : +0,18 s** (dans le bruit : 2 × 0,39 = 0,78 s), très sous 3 s ; (b) est même 0,04 s
  sous (a). **Rien à signaler.** Le build incrémental coûte 0,05 s de plus avec `objc2-foundation` (0,191 s contre 0,136 s).
- Ouvert : la machine était chargée (417 % au départ) ; la release est une seule construction (pas de
  dispersion).

### Seconde passe de la demande : non mesurée

**`forte`, file à blocs, `st3`, charges C4 et C5 : non mesurés.** Le banc du commit
`51bdf39` ne les contient pas (voir « Ce qui a tourné »). Le seuil de T-NON-11 (« ne pas changer Chase et
Lev ») n'est donc ni confirmé ni infirmé ; la barre de la partie D n'est celle que de `rayon-core` et
`chili`. Pour les mesurer : un lot du banc (écriture par un agent de mesures sur `opus`, relecture complète
DEC-078), puis un lancement. Les questions ouvertes 1 et 2 de la seconde passe (file à blocs publiée,
version de `forte`) attendent ce lot.

### Amendements que ces mesures imposent à `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`

(Proposés, pas appliqués. Chaque amendement attend la confirmation de l'architecte, et les remesures
sur machine calme sont listées plus bas.)

| # | Section visée | Valeur ou choix | Chiffre |
|--:|---------------|-----------------|---------|
| 1 | §9 `task.service_class` (règle dérivée), §12 ligne A | par défaut, sur une machine à niveaux plus lents : arrière-plan (`idle`), non plus `economy` ; lecture confirmée par l'architecte le 2026-11-19, portée au mainteneur (question 7 du design), tranchée sur la remesure au calme | Q-S2 : écart 0,083 % hors du bruit (417 562 it/s contre 5 020) ; p10 125 M avec l'utilitaire, 406 M avec l'arrière-plan ; arrière-plan avance (2 564 tranches/s) |
| 2 | §13, risque « la classe n'oriente pas le service » | écrire le risque pour l'utilitaire ; l'arrière-plan oriente | 7,3 % sur cœurs efficacité à N = 4 (seuil 90 %) ; 100 % en arrière-plan dans le mélange |
| 3 | §3.3 / §9 `task.frame_class` | inchangé (interactive) ; manuel : ce que gagne `fixed_realtime` | p10 499 M contre 342 M, part 0,993 contre 0,906, à N = 8 |
| 4 | §3.3, processus bridé | ajouter la détection du bridage aux faits lus ; la classe relue ne suffit pas ; l'indice du thread principal n'existe que sous `-c utility` | A5 : workers relus « interactive » à 0,318 (p10 112 M) et 0,000 (p10 8,3 M) |
| 5 | §3.9 primitive de sommeil | écrire que `park`/`unpark` manque 5 µs au p99 sur la machine de mesure ; dossier DEC-083 ou remesure calme d'abord | 6,96 à 83,8 µs ; 0 allocation |
| 6 | §3.9 / §9 plafond de rotation | `1/256` gardé ; noter la marge de 3,2 µs et le p99 de 660 µs à 50 µs | 32,55 µs contre 29,38 µs |
| 7 | §9 `task.spin_before_sleep_ratio.service` | 0 | latence p50 du service au pire 13,1 µs |
| 8 | §9 `task.wake_policy` | défaut en chaîne (repli, dans le bruit) | 20,5 µs contre 16,3 µs, bruit 15,9 µs |
| 9 | §3.9, étalonnage au démarrage (B4) | gardé par le repli du bruit, mais examiner un étalonnage qui mesure un réveil après un court sommeil (aujourd'hui 1,17 µs contre 7,5 µs) | 0 % des démarrages à ± 30 % ; 400 allers et retours : 1,13 µs |
| 10 | §3.6, §10 files | confirmation chiffrée : file fixe et file globale à nous | C1 : 6,0 et 19,8 allocations par frame ; C2 : 15,9 à 27,7 par 1 000 |
| 11 | §10, file globale bornée | la règle « fewer producers par file » est déclenchée mais à confirmer d'abord sur machine calme | C3 : p99,9 278,5 µs à 12 producteurs (budget 20 µs) |
| 12 | §10, tableau des bibliothèques ; §12 « coûts par opération » | barre chiffrée (tableau D ci-dessus ; fichier de résultat pour le détail) ; préciser que l'allocation de `rayon-core` est celle de `scope`, pas de `join` (0 allocation) ; `chili` alloue (4 à 76 par frame) | D : efficacité `rayon-core` 79,8 % (D1) et 82,4 % (D2) à 8 threads |
| 13 | §9 `task.topology.reread_interval_ms` | défaut 2 000 ms | relecture complète 2,96 µs au p99 |
| 14 | §3.3 mode basse consommation | écrire que le nombre de cœurs ne change pas ; la relecture garde l'état thermique ; ajouter que la vitesse des cœurs performance peut changer (−16,5 % relevé, sur batterie) | E2 : 12, 8, 4 des deux côtés ; 420,2 M contre 503,2 M it/s |
| 15 | §12 ligne F | (c) +0,18 s au build à froid : rien à signaler au rapport de P1 | 5,86 s contre 5,68 s ; +50 784 octets |

### À revoir par le mainteneur

- **Le choix entre une bibliothèque de tâches et notre boucle** (DEC-102, critère « rapide ») : les
  chiffres de `rayon-core` et `chili` sont la barre ; le choix attend le banc annoncé, mais
  `rayon-core` `join` n'alloue pas et atteint 80 % d'efficacité à 8 threads, ce qui tranche moins
  net que le texte du design (demande, partie D : « verrous au réveil, allocations, fil caché »). La lecture du design écarte
  déjà `rayon-core` pour ses verrous et pour `scope.spawn` (200 allocations par frame mesurées).
- **L'ouverture d'un dossier d'`unsafe`** pour une primitive de réveil (Q-S3) : ne pas l'ouvrir avant
  la remesure de B sur machine calme.
- **La classe du service** (Q-S2) : le défaut dérivé passe, selon DEC-130, de l'utilitaire à
  l'arrière-plan.

### À remesurer

1. **Machine calme (DEC-103), secteur branché, aucun autre programme** : parties A, A5, B, B4, C, D
   (surtout A, B, C3 et le p99 de D). Les verdicts sensibles : Q-S2, Q-S3 (5 µs), Q-S9, C3 (20 µs).
2. **E2 secteur branché**, mode basse consommation actif : séparer l'effet du mode de celui de la batterie.
3. **Seconde passe** (`forte`, file à blocs, C4, C5) : le banc n'a pas ces parties.
4. **Rapport entre niveaux de la sonde** (demandé par l'architecte le 2026-11-19, `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`
   §3.25 point 3) : le design remplace le défaut fixe `task.throttle.assumed_level_ratio` = 4 par une
   règle dérivée qui mesure le rapport au démarrage, par la méthode saturée, **avec la boucle de la
   sonde**. Le banc, qui lit aujourd'hui ce réglage comme `PROBE_ASSUMED_LEVEL_RATIO` = 4, devra :
   mesurer ce rapport par la méthode saturée avec la boucle de la sonde, sur
   `task.throttle.level_calibration_ms` (20 ms par défaut), après l'étalonnage de la rotation et jamais
   avec lui, et s'en servir pour le facteur ; **retirer `PROBE_ASSUMED_LEVEL_RATIO` sans le remplacer** :
   le design n'a plus de repli numérique (décision de l'agent qui conduit, 2026-11-19 ; DEC-142,
   DEC-105 point 1, DEC-148 point 2) ; quand la coupure ne sépare pas, le banc publie la sonde
   **« bloquée »** (raison `level_ratio_unmeasured`), sans verdict de bridage ; publier le rapport
   mesuré, sa durée et sa dispersion sur plusieurs démarrages, comparée par la règle commune à un
   étalonnage saturé de 10 s ; rejouer A5 et le taux de fausses alertes avec ce facteur.
   **Ouvert** : sous `-b` posé après le départ, la sonde n'a rien signalé à l'essai chargé (note du
   banc) ; la mesure au calme de cette nuit dit si c'est la charge ou la méthode.

## Demande de bancs préparatoires — design `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` (P1)

Demandeur : architecte de `001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`, le 2026-11-17 ; **mise à jour de la seconde passe** (même jour) : les fichiers de réglages se lisent par un analyseur de syntaxe qui garde la position de chaque valeur, puis par le lecteur de valeurs piloté par la réflexion (`004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.14, voie (a)) ; plus aucune dérivation `serde` sur nos types. **Dernier alignement** : le lecteur de valeurs est `ReflectReader` (à événements, sans `serde`) ; `toml_edit` se mesure sans son option `serde`. Destinataire : un agent de
mesures (`opus` pour écrire le banc). Règle : `docs/regles/03-techniques-de-pointe/00-sommaire.md`,
« Mesurer avant la porte ». Ces bancs ne portent que sur des bibliothèques tierces : ils
ne contiennent aucune logique du moteur, n'entrent dans aucune crate, et passent la
relecture complète et la conformité avant leur mesure réelle, seuls sur la machine.

Un seul banc est demandé, en quatre parties. Il tranche les choix marqués
`[à mesurer : banc préparatoire prep-reglages-formats]` dans le design (§3.11, §10).

## `bench/prep-reglages-formats/`

Projet Cargo autonome, hors du workspace, toolchain 1.100.0 (DEC-118 ; la demande disait
1.99.1 avant le passage de la toolchain), édition 2024,
`unsafe_code = "forbid"`, profil `release` du dépôt (copié), machine de mesure du moment au
repos (DEC-148 : elle n'est pas une référence ; un chiffre d'elle ne vaut pas pour une autre
machine), sur secteur ; sinon mesuré quand même et dit (DEC-103). Chaque mesure : médiane et p95 de 30 essais après 5 d'échauffement,
avec la machine, la commande et le commit, au format JSON des bancs du dépôt.

### Candidates et versions (résolues le 2026-11-17, licences contrôlées par `cargo deny` 0.21.0 avec le `deny.toml` du dépôt : `bans ok, licenses ok, sources ok`)

| Candidate | Version | Options | Rôle visé |
|-----------|---------|---------|-----------|
| `toml_edit` | 0.25.19+spec-1.1.0 | sans défaut ; `parse`, `display` (**sans** `serde`) ; **et `toml_parser` avec son option `simd`** (donc `winnow/simd` et `memchr` 2.8.3), la chaîne réelle de `t3dd_settings` : `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` prend `simd` (règle 7 de `prep-scene-formats`) et Cargo unit les options d'une crate partagée (amendement du 2026-11-17, ci-dessous) | **la candidate retenue** (même `toml_parser` 1.1.5 que la scène, accord final du 2026-11-17) : lire (arbre de valeurs avec positions), écrire, éditer sans perdre commentaires ni ordre, dans le jeu livré et dans les outils |
| `toml` | 1.2.1+spec-1.1.0 | sans défaut ; `std`, `parse`, `serde`, `display` | **témoin** : la lecture par `serde` qu'on n'emploie plus, pour chiffrer ce que coûte le passage par un arbre |
| `serde_json` | 1.0.154 | défaut | témoin : déjà lié par `t3dd_command` dans chaque hôte |
| `ron` | 0.12.3 | défaut | candidate écartée sur le papier (pas d'édition qui garde la forme) : mesurée pour que l'écart soit chiffré |
| `kdl` | 6.7.1 | sans défaut, puis avec `span` | candidate qui garde la forme et les positions, mesurée en face de `toml_edit` |
| `serde` | 1.0.229 | `derive` | commun |

YAML n'est pas mesuré : `serde_yaml` 0.9.34 est déclaré obsolète par son auteur,
`serde_yml` aussi, et le typage implicite du format (« no », « on » lus comme booléens)
est le défaut même que le design doit éviter (`AUT-R21`).

### Charges

Fichiers générés par le banc, avec une graine écrite dans le banc :

- **C1** : un fichier de réglages « plat » de 100, 1 000 et 10 000 clés pointées
  (`"domaine.groupe.nom" = valeur`), un tiers d'entiers, un tiers de flottants, un
  sixième de booléens, un sixième de textes courts (≤ 32 octets), un commentaire toutes
  les dix lignes ;
- **C2** : un fichier de profils : 50 profils de 200 clés chacun, dans des tables
  `[profiles.<sélecteur>.<nom>]`, avec une clé `extends` ;
- **C3** : un fichier utilisateur de 200 clés ;
- **C4** : un fichier C1 de 1 000 clés où une clé change de valeur.

### Mesures

**Amendement du 2026-11-17 (après la mesure de `prep-scene-formats`).** F1 à F6 mesurent la
chaîne réelle de `t3dd_settings` : `toml_edit` avec `toml_parser/simd` (donc `winnow/simd` et
`memchr`), puisque `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` prend l'option `simd` et que Cargo unit les options du
`toml_parser` partagé. F5 (temps de build) et F6 (poids) **se lisent sur cette chaîne** : c'est
elle que les règles de décision ci-dessous comparent à leurs seuils. La variante **sans `simd`**
est mesurée et publiée à côté, **sans verdict** (aucune règle ne la lit). Les autres candidates
(`toml`, `kdl`…) sont mesurées comme avant ; `toml`, qui tire le même `toml_parser`, le prend avec
`simd` dans la mesure principale, comme `toml_edit`.

| Id | Mesure | Ce qu'elle tranche |
|----|--------|--------------------|
| F1 | lecture de C1 (100, 1 000, 10 000 clés) jusqu'à une liste `(clé, valeur typée par le format, ligne, colonne)` obtenue en parcourant l'arbre de l'analyseur (`toml_edit::Document`, chaque valeur passée avec la position de son `span()` à un lecteur strict d'essai — la forme de `ReflectReader`, sans `serde` ; `kdl` avec `span`) ; pour `toml`, `serde_json` et `ron`, jusqu'à une table `clé → valeur` par `serde` (sans positions), comme témoins. Le banc ne contient pas notre lecteur de valeurs : il mesure l'analyse et le parcours, seuls | le temps de lecture des fichiers au démarrage et au rechargement (budget du design : 1 000 clés ≤ 2 ms, 10 000 ≤ 20 ms, hors de toute frame) |
| F2 | lecture de C2 jusqu'à une table de profils | idem, pour les profils |
| F3 | écriture complète de C3 (texte produit depuis la table) | l'enregistrement du fichier utilisateur dans un jeu livré |
| F4 | sur C4 : changer une clé dans un fichier de 1 000 lignes en gardant commentaires, ordre et mise en forme, puis produire le texte ; vérifier que le diff du texte ne touche qu'une ligne | l'éditeur et l'outil écrivent dans un fichier que l'auteur écrit aussi à la main (fusion dans un outil de versions) ; `toml_edit` contre `kdl` seulement, les autres ne gardent pas la forme |
| F5 | temps de build à froid et incrémental (une ligne changée dans le fichier qui appelle l'analyseur) d'une crate minimale qui lit C3 avec chaque candidate | le coût de build (D14) |
| F6 | taille de l'exécutable `release` d'un programme minimal qui lit et écrit C3 avec `serde_json` seul, puis avec `serde_json` et `toml_edit` (`parse`, `display`, sans `serde`), puis avec `serde_json` et `kdl` | le poids ajouté à chaque jeu livré (le jeu lit et écrit le fichier utilisateur) |
| F7 | qualité des erreurs (relevé, pas un chiffre) : pour cinq fichiers fautifs (clé en double, valeur `abc` pour un entier, `2.7` pour un entier, `"On"` pour un booléen, guillemet non fermé), l'analyseur rend-il la position de l'erreur de syntaxe, et la position de chaque valeur pour que notre lecteur nomme la ligne d'une erreur de type ? le genre de la valeur (texte, entier, flottant, booléen) est-il distingué ? | `AUT-R21` : rien n'est converti en silence ; EX-18 : une erreur nomme sa ligne |

### Règle de décision

1. Format des fichiers écrits par l'auteur (projet, plateformes, profils) : **TOML par
   `toml_edit`**, sauf si F4 montre que `toml_edit` touche plus d'une ligne pour une clé
   changée, si F7 montre qu'il ne rend pas la position d'une valeur, ou si F1 dépasse le
   budget à 1 000 clés ; alors KDL si `kdl` tient F1, F4 et F7 ; sinon le design est amendé.
2. Fichier utilisateur du jeu livré : TOML par `toml_edit` si F6 ajoute **≤ 150 Kio** à
   l'exécutable par rapport à `serde_json` seul et si F3 tient en ≤ 1 ms pour 200 clés ;
   sinon JSON, lu par un analyseur qui garde les positions (à choisir alors), avec le même
   lecteur de valeurs et les mêmes contrôles.
3. L'écart entre `toml_edit` et le témoin `toml` en F1 est publié : il dit ce que coûte
   de lire par un arbre à positions plutôt que par `serde` ; il ne change pas le choix
   tant que le budget de F1 tient.
4. Un écart dans le bruit du banc ne départage rien : on garde la candidate déjà la plus
   capable (critère 1 de DEC-102).

Ces règles se lisent avec DEC-130 (tout gain lisible compte, les budgets absolus restent) ; lues
ainsi, elles ne changent aucun choix (design, §12, « Lues avec DEC-130 »).

**Décision du mainteneur sur la lecture de F6 (2026-11-17, DEC-126).** La règle 2 se lit **à la lettre** : l'octet ajouté par
`toml_edit` se compte « par rapport à `serde_json` seul », sans la base commune de la
bibliothèque standard que le banc ajoute à part (lecture et écriture d'un flottant en texte,
table de hachage à graine aléatoire : `bench/prep-reglages-formats/README.md`, « F6 : la base
commune »). Le chiffre sur la base commune est publié à côté, **sans verdict**, comme la
variante sans `simd`. Le lire demanderait d'amender la règle 2.

### Ce que le banc ne mesure pas

Notre lecteur de valeurs piloté par la réflexion (c'est du code du moteur, mesuré après
l'implémentation), ni rien d'autre du moteur : la résolution des sources, l'écriture à la frontière de frame, la
lecture dans un système et le coût d'une bascule de profil se mesurent sur le banc
annoncé `bench/reglages`, après l'implémentation (design, §12).

### Mesure et suite

Mesuré le 2026-11-18 sur le commit `4979a19`, Rust 1.100.0, MacBook Pro M2 Max, macOS 27.0,
sur secteur, **la machine pas au repos** (charge des autres programmes au-dessus de la limite
de 400 % à la fin : 481 %), permis par DEC-103 :
`bench/resultats/P1/prep-reglages-formats.json`. Les règles sont appliquées par l'auteur de la
demande dans le design (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §12, « Résultats de
`prep-reglages-formats` ») : règle 1 tenue, **TOML par `toml_edit`** pour les fichiers de
l'auteur ; règle 2 **non tenue** (F6 : `toml_edit` ajoute 165 680 octets, 161,8 Kio, au-delà
de 150 Kio ; F3 tient), donc **JSON pour le fichier du joueur**, et l'analyseur qui garde les
positions est à choisir (design, §13, questions 7 et 8) ; règle 3 publiée ; règle 4 sans
emploi (aucune décision ne tient à un écart dans le bruit).

---

## Seconde passe (2026-11-18) : `bench/prep-reglages-lecture/` (T-REG-5)

Ajouté le 2026-11-18 par un agent de mesures, à la demande de l'agent qui conduit le chantier
(`docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md` §1.8), sur `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §3.9 (« Lire sans coût »), §3.19, §8
(T-REG-5), §12 et §14.
**`prep-reglages-formats` ne change pas.** Aucun chiffre ci-dessous n'est une mesure. Le design se
retouche peut-être en ce moment : la fiche suit le texte lu le 2026-11-18. Contraintes : celles de la
seconde passe de `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md` (« Contraintes communes de la seconde
passe »).

| | |
|---|---|
| **Demandé par** | `001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §3.9, §3.19, §8, §12 |
| **Informe** | les lots de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` qui écrivent la copie publiée et sa lecture (§14) ; la preuve de T-REG-5 (MUST) |
| **Sortie** | `bench/resultats/P1/prep-reglages-lecture.json` |

**Question tranchée.** Lire un réglage dans une boucle chaude par un champ de la **copie publiée** (une
structure de champs ordinaires, sans mutabilité intérieure, prise une fois par exécution du système)
ne coûte-t-il qu'un chargement mémoire, face à ses rivales : la lecture atomique (`AtomicU64`), le
verrou de lecture (`RwLock`) et `arc-swap` 1.9.5 ?

**Formes** (la copie publiée est modélisée dans le banc : un champ ordinaire, aucun code du moteur,
design §12) :

| Id | Lecture | Écritures |
|----|---------|-----------|
| R0 | témoin : une valeur dans une variable locale, passée une fois par `std::hint::black_box` avant la boucle | aucune |
| R1 | **copie publiée** : une `&Struct` prise une fois par passe, son champ lu dans la boucle (le compilateur peut le garder dans un registre : c'est ce que le design attend) | entre deux passes seulement, en exclusif, comme l'étape 1c (`001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §3.9) : jamais pendant une lecture |
| R2 | `AtomicU64::load`, ordre `Relaxed`, et `Acquire` pour information, à chaque lecture | par un autre thread, pendant les lectures |
| R3 | `RwLock::read` à chaque lecture | idem |
| R4 | `arc-swap` 1.9.5 (MIT OR Apache-2.0, **dans le banc seulement**, jamais dans le workspace ; licence refaite par `cargo deny`), `load` à chaque lecture | idem |

**Charges.** Une boucle chaude sur une colonne de 10⁶ valeurs `f32` (proposé) qui se sert du réglage à
chaque élément ; 1, 4 et 8 threads lecteurs (valeurs du design ; sur une autre machine : 1, la moitié
et la totalité du niveau de cœurs le plus rapide, lus, DEC-148) ; sans écriture, puis avec un écrivain
qui écrit une fois par pas à la cadence par défaut (120 par seconde, DEC-116), puis sans arrêt (le pire
cas des rivales).

**Mesures.** ns par lecture (par élément) et par passe, médiane, écart interquartile, p99 ;
allocations par passe (attendu : 0) ; pour R2 à R4, l'effet de l'écrivain sur les lecteurs.

**Règle de décision, écrite avant la mesure** (`001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §12) : **publié sans seuil** ; la copie
publiée ne doit coûter qu'un chargement : un écart **au-delà du bruit entre R1 et R0** se dit et se
corrige avant la porte (l'architecte en cherche la cause, par exemple un champ que le compilateur ne
peut plus garder dans un registre). R2 à R4 sont publiés : ils sont la preuve chiffrée que T-REG-5
demande.

**Conçu, non mesurable ici.** x86-64 (l'ordre de la mémoire y diffère ; la copie publiée ne dépend
d'aucun ordre, design §3.19) ; plus de lecteurs que le plus grand nombre lancé : par défaut la
totalité du niveau rapide lu (8 sur le M2 Max de la mesure du moment) ; de 9 à 12, cette machine
peut les lancer (réglage posé), sur ses cœurs économes ; au-delà de ses 12 processeurs logiques, une
autre machine (précisé le 2026-11-19, fiche du banc, « Conçu, non mesurable ici »).

**Sorties et nettoyage.** Le JSON seul.

### Banc rangé ailleurs — `bench/prep-durable-plateforme/`

`005-table-des-lots.md` §1.8 le range sous ce design (« demande de l'autre architecte ») ; sa fiche est dans
`docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md` (« Banc conçu, non mesuré »), là où le design le décrit
(`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.21 ; `001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §3.19 y renvoie). Conçu, non mesuré : aucune machine Linux ni
Windows.

### Question ouverte de la seconde passe (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`)

1. Les nombres de threads 1, 4 et 8 viennent du design : se lisent-ils, sur une autre machine, comme
   « 1, la moitié et la totalité du niveau le plus rapide » (lecture de la fiche, DEC-148) ?

## Demande de bancs préparatoires — design `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` (P1)

Auteur : l'architecte de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`, le 2026-11-17 ; mise à jour aux deuxième et
troisième passes du design (Q-SC1 : la traduction en événements de valeur et l'option `simd` ;
Q-SC2 : le découpage vectorisé ; Q-SC6 et règle 6 : ce que fait une synchronisation sous macOS,
établi dans le source de la bibliothèque standard ; `rustix` ; règle 7). La table des questions et
les règles de décision font foi dans le design (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §12) ; cette demande en est
le document de travail, pour l'agent qui écrira le banc. Pour l'agent de mesures
(rôle `mesures`, modèle `opus` pour écrire le banc). Règles : `docs/regles/03-techniques-de-pointe/00-sommaire.md`
(« Mesurer avant la porte »), `docs/regles/05-criteres-chiffres.md`, `bench/README.md`,
`docs/regles/gabarits/banc.md`. Les contraintes communes sont **celles de la demande de `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`**
(`docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md`, « Contraintes communes ») : aucune logique du moteur, aucun
`unsafe`, aucun nom d'un autre produit ; profil `release` du workspace, sans instrumentation, niveau de
CPU `apple-m2` ; mesure lancée dès que le banc est prêt, même si la machine travaille à côté
(DEC-103), conditions de la machine relevées avant et après et dites dans la fiche ; médiane
d'au moins 10 échantillons après échauffement, écart interquartile publié ; **un écart qui ne
dépasse pas deux fois le plus grand écart interquartile des deux s'écrit « dans le bruit » et
ne tranche rien** ; `criterion` 0.8.2 ou `divan` 0.1.21 ; projet Cargo autonome **exclu du
workspace** ; sortie JSON dans `bench/resultats/P1/prep-scene-formats.json` et fiche
`README.md`. Un seul banc à la fois sur la machine.

**Ce que ce banc ne refait pas.** Le banc `prep-reglages-formats` (demande
`docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md`) mesure déjà, sur de **petits** fichiers de réglages, la
lecture et l'écriture par `toml`, `toml_edit`, `serde_json`, `ron` et `kdl`, le temps de build
(F5), le poids ajouté à l'exécutable (F6) et la qualité des messages d'erreur (F7). Ce banc
ne refait aucune de ces mesures : il renvoie à F5, F6 et F7 et mesure ce qui est propre à une
**grosse scène** : la lecture en flux sans arbre, le découpage en blocs lus en parallèle, la
mémoire de pointe, l'écriture des nombres, la fusion par git et le coût d'un enregistrement
sûr.

Un banc : `bench/prep-scene-formats/`, sept questions.

## Candidates (résolues le 2026-11-17 hors du dépôt ; `cargo-deny` 0.21.0 avec le `deny.toml` du dépôt : `bans ok, licenses ok, sources ok`)

| Candidate | Version | Options | Remarque |
|-----------|---------|---------|----------|
| `toml_parser` | 1.1.5+spec-1.1.0 | sans défaut ; `std` ; et, pour la variante vectorisée, `std`, `simd` (qui active `winnow/simd`, donc `memchr`) | analyseur **à événements** (trait `EventReceiver` : ouverture de table, de tableau de tables, clé, valeur, commentaire, chacun avec son empan) ; aucun arbre construit ; `forbid(unsafe)` sauf son option `unsafe`, **non activée** ; déjà dans la chaîne de `toml` |
| `toml` | 1.2.1+spec-1.1.0 | sans défaut ; `std`, `parse`, `serde`, `display` | lecture en arbre (`toml::Table`), pour comparer |
| `serde_json` | 1.0.154 | défaut | même contenu en **JSON Lines** (un objet par ligne), lu par `StreamDeserializer` vers une structure `serde` ; déjà lié par `t3dd_command` |
| `ron` | 0.12.3 | défaut | même contenu, lu vers une structure `serde` |
| `kdl` | 6.7.1 | sans défaut | même contenu en KDL 2, lu en arbre (`KdlDocument`) ; s'arrêter à 10⁵ objets si 10⁶ dépasse 8 Gio de mémoire, et le dire |
| `zmij` | 1.0.23 | défaut | écriture des flottants au plus court ; déjà dans la chaîne de `serde_json` |
| `ryu` | 1.0.23 | défaut | écriture des flottants au plus court, témoin |
| formatage de la bibliothèque standard | toolchain 1.99.1 | — | `write!(out, "{}", x)` pour `f32` et `f64`, témoin sans dépendance |
| `memchr` | 2.8.3 | défaut | `memchr::memmem` pour le découpage vectorisé de Q-SC2 ; licence Unlicense OR MIT ; déjà dans le `Cargo.lock` du dépôt |
| `rustix` | 1.1.6 | sans défaut ; `std`, `fs` | `rustix::fs::fsync` (un `fsync` simple, que la bibliothèque standard n'offre pas sous macOS) pour la variante (ii) de Q-SC6 ; interface sûre ; chaîne : `libc` 0.2.191, `errno` 0.3.15, `bitflags` |

Chaînes tirées : `toml_parser` → `winnow` 1.0.5 ; `toml` → `toml_datetime`, `toml_writer`,
`serde_spanned`, `serde_core` ; `kdl` → `miette` 7.6.0, `winnow` 0.7.15, `num-traits` ;
`ron` → `serde`, `bitflags`, `typeid` ; licences toutes dans la liste blanche (MIT,
Apache-2.0, et leurs variantes ; `ryu` : Apache-2.0 OR BSL-1.0). L'agent refait le contrôle
avec les options exactes du banc.

## Jeu de données

Généré par le banc, graine écrite dans le banc. Trois tailles : **10⁴, 10⁵, 10⁶ objets**.
Chaque objet :

- un identifiant de 128 bits écrit `<16 chiffres hexadécimaux>-<16 chiffres hexadécimaux>` ;
  les 64 premiers bits sont une « graine de session » tirée parmi 8, les 64 derniers un
  compteur par graine ;
- un nom (texte de 6 à 24 caractères), un parent (identifiant d'un objet déjà créé, ou aucun
  pour 1 % des objets), une clé d'ordre (texte de 2 à 6 caractères sur l'alphabet
  `0-9A-Za-z`) ;
- un bloc `spatial.placement` : position (3 × `f64`), rotation (4 × `f32`, quaternion
  normé), échelle (3 × `f32`) ;
- 0 à 3 blocs de plus, tirés parmi : `render.mesh_ref` (un identifiant d'asset en texte et
  une liste de 1 à 4 identifiants de matière), `physics.body` (masse `f32`, frottement
  `f32`, drapeaux `u32`, sorte en texte parmi 4), `game.health` (`f32`, `i32`),
  `anim.curve` (liste de 4 à 16 couples `{ t, v }` en `f32`) ;
- un commentaire d'une ligne avant un objet sur cent.

Le **même contenu** est écrit dans chaque forme : TOML (forme ci-dessous), JSON Lines, RON,
KDL. La forme TOML est celle du design (§3.4), essayée et validée par l'architecte avec
`toml` 1.2.1 et `toml_parser` 1.1.5 le 2026-11-17 :

```toml
format = "t3dd.scene.v1"
id = "1f2c4a1b7e3d5f60-0000000000000001"

# A crate on the floor
[[object]]
id = "1f2c4a1b7e3d5f60-000000000000002a"
name = "Crate"
parent = "1f2c4a1b7e3d5f60-0000000000000007"
order = "a0V"

[object."spatial.placement@1"]
position = [12.5, 0.0, -3.25]
rotation = [0.0, 0.0, 0.0, 1.0]
scale = [1.0, 1.0, 1.0]

[object."anim.curve@2"]
keys = [
  { t = 0.0, v = 1.0 },
  { t = 1.0, v = 0.1 },
]
```

Chaque bloc qui commence par une ligne `[[object]]` (commentaires qui le précèdent compris)
est un document TOML valide à lui seul : c'est ce qui permet la lecture en parallèle.

**Le récepteur de référence** (le même travail pour toutes les candidates, boucle de
référence au sens de la demande de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`) : pour chaque objet, décoder chaque nombre dans
son type (`f64` pour la position, `f32` ailleurs, entiers), chaque texte en `&str` ou
`String`, et accumuler une somme de contrôle (somme des bits des nombres, longueur des
textes, nombre d'objets et de blocs) ; les sommes doivent être **égales** entre candidates,
sinon la mesure est fausse. Pour `toml_parser`, le récepteur décode les valeurs scalaires par
le décodeur de la crate ; pour les candidates `serde`, une structure dérivée.

**La variante « événements de valeur »** (`toml_parser` seulement). Le moteur ne lit pas les
valeurs dans le récepteur de `toml_parser` : une couche de la scène traduit ses événements en
événements de valeur (début et fin de table, clé, début et fin de liste, scalaire typé avec son
empan) qu'elle pousse, **un appel indirect par événement**, à un lecteur derrière un
`&mut dyn` (`ReflectReader` de `t3dd_reflect`, `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.14). Le banc reproduit cette forme
sans code du moteur : un trait d'objet à une méthode `push(event, span)`, un consommateur qui
fait la somme de contrôle, appelé par `&mut dyn`. Il publie l'écart avec la lecture directe.

## Questions

| Id | Mesure | Variantes | Ce qu'elle tranche dans le design |
|----|--------|-----------|------------------------------------|
| **Q-SC1** | lecture en flux, un thread : Mo/s et ns par objet, aux trois tailles | `toml_parser` à événements, lecture directe **et** variante « événements de valeur », chacune **avec et sans l'option `simd`** ; `toml` en arbre ; `serde_json` JSON Lines ; `ron` ; `kdl` en arbre | §3.4 : lire la scène en TOML par l'analyseur à événements, ou écrire notre propre lecteur de la forme canonique (sous-ensemble de TOML), ou changer de forme ; §3.12 : le temps d'ouverture |
| **Q-SC2** | lecture en parallèle par blocs : découpage (recherche des lignes `[[object]]`, commentaires qui précèdent rattachés au bloc suivant) puis lecture de tranches de `chunk` octets sur 1, 2, 4, 6, 8 threads (`std::thread::scope`), sur 10⁶ objets | `chunk` ∈ {64 Kio, 256 Kio, 1 Mio, 4 Mio} ; `toml_parser` seulement (et `serde_json` JSON Lines pour comparer) ; découpage par boucle simple **et** par `memchr::memmem` (recherche de `\n[[object]]`), avec la part du découpage dans le temps total publiée | le défaut de `scene.load.chunk_bytes` ; l'accélération réelle, que le design ne suppose pas |
| **Q-SC3** | mémoire de pointe (octets alloués au plus haut, compteur de `divan` ou relevé du processus) pour lire 10⁶ objets, rapportée à la taille du fichier | toutes les candidates de Q-SC1 | qu'une lecture en arbre est exclue pour les grosses scènes ; le facteur mémoire d'une ouverture |
| **Q-SC4** | écriture d'un flottant au plus court : ns par valeur pour `f32` et `f64` ; puis écriture de tout le fichier TOML de 10⁶ objets (Mo/s), un thread | bibliothèque standard ; `ryu` ; `zmij` ; **et** exactitude : 10⁷ valeurs par type (aléatoires, sous-normales, `-0.0`, extrêmes, infinis) écrites puis relues par `str::parse` du même type : toutes identiques au bit près (les NaN : relus NaN, charge perdue, à compter) | le formateur des nombres de l'écrivain canonique (§3.4) ; le temps d'enregistrement |
| **Q-SC5** | fusion par git : 1 000 essais par disposition ; un fichier de base de 10⁴ objets ; deux versions tirées de la base par deux « auteurs » (graines de session différentes) qui, chacun, ajoutent 20 objets et changent un champ de 50 objets **disjoints** de ceux de l'autre ; `git merge-file -p base ours theirs` ; compter les essais avec conflit et le nombre de blocs en conflit | (a) objets triés par identifiant ; (b) objets dans l'ordre de la hiérarchie (parent avant enfants, frères par clé d'ordre) ; (c) objets dans l'ordre de création (ajout en fin) ; et deux formes de l'ordre des frères : (d) une clé d'ordre par enfant, (e) une liste des enfants dans le parent ; puis, sur (a), deux auteurs qui changent **deux champs différents du même bloc** (lignes voisines) | la règle d'ordre du fichier (§3.4) ; la forme de l'ordre des frères (§3.8) ; ce que le design promet d'une fusion |
| **Q-SC6** | enregistrement sûr sur le volume de la machine (APFS) : écrire N fichiers (N ∈ {1, 16, 256}) de taille {64 Kio, 1 Mio} sous un nom temporaire, les rendre durables, puis les renommer. **Établi, pas à mesurer** (design §3.13, source de la bibliothèque standard 1.99.1, `library/std/src/sys/fs/unix.rs`, et page `fcntl(2)`) : sur une plateforme Apple, `File::sync_all` **et** `File::sync_data` font `fcntl(F_FULLFSYNC)`, qui vide toute la file du disque et fait barrière pour les données passées par `fsync` avant | (i) `File::sync_all` sur chaque fichier (`full`) ; (ii) `rustix::fs::fsync` sur chaque fichier, puis **un** `sync_all` sur le dernier, avant tous les renommages (`once`) ; (iii) aucune synchronisation (`none`) ; et, ajoutée à (i) et à (ii), (iv) un `sync_all` sur le **dossier** ouvert en lecture, après les renommages ; durée totale, médiane et p95 | le défaut de `persist.sync` (`007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §3.4.1) et l'entrée de `rustix` dans `t3dd_command` ; écrire des tranches nombreuses ou peu ; ce que coûte la durabilité, et ce que coûte la synchronisation du dossier. La garantie de (ii) vient de la page de manuel ; celle de (iv) (un renommage rendu durable) n'est **pas** établie : le banc en mesure le coût, il ne la prouve pas |
| **Q-SC7** | taille du fichier par forme pour 10⁶ objets, brute et compressée (`zstd` niveau 3 si disponible en Rust sûr sans nouvelle licence, sinon taille brute seule) | TOML, JSON Lines, RON, KDL | le poids d'une scène dans un dépôt ; l'ordre de grandeur d'un fichier de 10⁶ objets, qui sert aux seuils de §12 |

## Règles de décision, écrites d'avance

1. **Lecture de la forme TOML** (§3.4, §3.12). Deux **budgets absolus**, que DEC-130 garde, et
   leur raison (design §12) : `toml_parser` à événements lit la forme canonique à **≥ 150 Mo/s sur
   un thread** à 10⁶ objets, **dans la variante « événements de valeur »**, qui est la forme du
   moteur (Q-SC1) — environ 600 Mo en 4 s sur un fil, donc sous les 3 s de la règle 2 sur huit — et
   sa mémoire de pointe reste **≤ 1,5 fois la taille du fichier** (Q-SC3) — une lecture en flux ne
   garde que le texte et une demi-fois pour ses structures. Les deux tenus : le moteur lit les
   scènes par `toml_parser`, sans lecteur à nous annoncé. Entre 50 et 150 Mo/s : `toml_parser` reste
   le lecteur de tout fichier, et le design annonce un lecteur rapide de la seule forme canonique,
   écrit chez nous ; sous 50 Mo/s, il est dû dès le premier lot. Un tel lecteur, s'il est écrit,
   est gardé dès qu'il lit plus vite que `toml_parser` **au-delà du bruit** sur le banc annoncé
   `bench/scene-document`, quelle que soit la taille du gain (DEC-130 ; « au moins deux fois mieux »
   est retiré). Dans tous les cas, la forme du fichier reste du TOML 1.1 valide.
2. **Changer de forme.** La forme se choisit d'abord sur ce qu'elle sait faire (DEC-102,
   « capable ») : TOML garde les commentaires et la forme d'un fichier écrit à la main, se fusionne
   ligne à ligne par git, et c'est la famille des réglages ; JSON Lines ne couvre pas ces besoins
   et ne gagne donc pas sur sa seule vitesse, même au-delà du bruit. Le design n'est amendé que si
   la lecture TOML de 10⁶ objets dépasse le **budget absolu de 3 s** sur 8 threads (Q-SC2) ; JSON
   Lines est publié à côté. (Le seuil relatif d'origine, « plus de 4 fois plus vite », est retiré
   par DEC-130, passe de cohérence du 2026-11-19.) Sinon TOML est gardé.
3. **Taille de tranche** : la valeur de `chunk` dont l'accélération à 8 threads n'est battue par
   aucune autre au-delà du bruit (Q-SC2, lue avec DEC-130 : plus de seuil de 10 %) ; si plusieurs
   sont invaincues, le repli, 1 Mio, s'il est lui-même invaincu ; sinon la plus rapide des
   invaincues (le bruit n'est pas transitif : deux tailles invaincues peuvent battre le repli).
4. **Formateur des nombres** : `zmij` si Q-SC4 le donne plus rapide que la bibliothèque
   standard au-delà du bruit et que l'exactitude est totale ; sinon la bibliothèque
   standard. `ryu` n'est retenu que s'il bat les deux. Une valeur qui ne se relit pas au bit
   près exclut la candidate. (Mesuré : `ryu` bat les deux sur les `f32` de scène, `zmij` sur les
   trois autres jeux ; DEC-221, 2026-11-19, lu avec DEC-130 : on combine, `ryu` pour les `f32` de
   scène, `zmij` ailleurs.)
5. **Ordre du fichier** : la disposition qui a le moins d'essais en conflit à Q-SC5 ; à
   égalité (dans le bruit statistique : intervalle de confiance à 95 % sur la proportion),
   (a), triée par identifiant. Si deux champs voisins du même bloc changés par deux auteurs
   donnent un conflit dans plus de la moitié des essais, le design le dit comme limite
   (conflit réel à résoudre) et renvoie l'outil de fusion par champ à P8.
6. **Durabilité** : `persist.sync` (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/004-commandes-la-declaration-d-une-commande.md` §3.4.1) vaut `full` par défaut si (i) tient
   en **≤ 200 ms** pour 16 fichiers de 1 Mio ; sinon `once` (ii), s'il fait mieux que `full`
   au-delà du bruit, et `rustix` entre alors dans les dépendances de `t3dd_command`, pour les
   seules plateformes Apple ; sinon `full`, et `rustix` n'entre pas. Le coût de la
   synchronisation des dossiers (iv) est publié ; elle est faite avec `full` et `once`, sous
   macOS et Linux. La durabilité d'un renommage n'est promise qu'avec la documentation d'Apple.
7. **Vectorisation.** L'option `simd` de `toml_parser` est retenue si elle lit plus vite au-delà
   du bruit à 10⁶ objets (Q-SC1) ; le découpage par `memchr::memmem` est retenu s'il découpe plus
   vite que la boucle simple au-delà du bruit (Q-SC2), quelle que soit la part du découpage dans la
   lecture (DEC-130 ; la condition « pèse plus de 5 % » est retirée).

## Ce que le banc ne mesure pas

Rien du moteur : la réflexion qui décode vers les vrais composants, la projection dans le
monde, l'application sous budget, l'annulation, la mémoire du document se mesurent sur le
banc annoncé `bench/scene-document` après l'implémentation (design, §12). Le temps de build
et le poids des bibliothèques TOML : `prep-reglages-formats`, F5 et F6.

---

## Seconde passe (2026-11-18) : deux bancs neufs, un banc conçu, un banc partagé

Ajouté le 2026-11-18 par un agent de mesures, à la demande de l'agent qui conduit le chantier
(`docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md` §1.8), sur `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.19 à §3.21, §12 et §14 (DEC-143,
DEC-181, T-DOC-5, T-DOC-8). **`prep-scene-formats` ne change pas.** Aucun chiffre
ci-dessous n'est une mesure, sauf ceux que la fiche cite de `bench/resultats/P1/prep-scene-formats.json`
par le design. Le design se retouche peut-être en ce moment : la fiche suit le texte lu le
2026-11-18. Contraintes : celles de la seconde passe de `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md`
(« Contraintes communes de la seconde passe »).

### Banc neuf — `bench/prep-scene-fusion/` (T-DOC-5, DEC-143)

| | |
|---|---|
| **Demandé par** | `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.19 (« Juste, prouvé »), §8, §12 (ligne « pilote, mesuré »), §14 |
| **Informe** | `scene-L10` (la fusion à trois voies `merge3` et le pilote `t3dd merge-driver`) : la barre qu'il doit passer |
| **Sortie** | `bench/resultats/P1/prep-scene-fusion.json` (partie avant la porte) |

**Question tranchée.** Sur les cas où la fusion de texte de git échoue — deux auteurs qui changent
deux champs voisins d'un même bloc donnent un conflit 1 000 fois sur 1 000 (Q-SC5 de
`prep-scene-formats`, cité par le design) — que font git et un pilote qui fusionne par arbre
syntaxique (Mergiraf 0.20.0, l'étalon extérieur) ? C'est la barre que notre pilote devra passer, à
**zéro conflit** sur les champs voisins et **zéro fusion fausse**.

**Deux parties, deux moments** (design, §3.19) : la partie `git merge-file` et Mergiraf se mesure
**avant la porte** ; la partie « notre pilote » après `scene-L10`, comme un banc annoncé (avec la
fusion de 10⁶ objets de `bench/scene-document`, B12, `scene-L9`). Cette fiche écrit les deux, pour
que les deux se comparent sur les mêmes données.

**Jeu de données.** Le générateur de `prep-scene-formats` (même forme TOML, mêmes règles d'identité),
une base de 10⁴ objets, deux auteurs à graines de session différentes ; ordre du fichier et ordre des
frères tels que la règle 5 les a retenus (l'ordre de la hiérarchie, une clé d'ordre par enfant :
`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.4, §12).

**Scénarios** (1 000 essais chacun, graines écrites) :

| Id | Ce que font les deux auteurs |
|----|------------------------------|
| S1 | deux champs **voisins** d'un même bloc, un chacun (Q-SC5 rejoué) |
| S2 | des objets différents : chacun ajoute 20 objets et change un champ de 50 objets disjoints de ceux de l'autre (Q-SC5) |
| S3 | l'un **déplace** un objet (parent ou rang changé), l'autre change un champ de ce même objet |
| S4 | **témoin ajouté par la fiche** : le même champ changé des deux côtés, à deux valeurs différentes — un vrai conflit ; une fusion propre y serait fausse. Il ne change aucune règle : il rend la mesure « zéro fusion fausse » lisible |

**Outils.** `git merge-file -p base ours theirs`, par le programme `git` du système (version écrite
dans le résultat) ; Mergiraf 0.20.0 (GPL-3.0) en pilote **extérieur** : un programme installé hors
du dépôt pour la mesure, appelé par son chemin (réglage du banc), **jamais une dépendance** ni une
ligne de son code dans le dépôt (DEC-061) ; installé dans un dossier temporaire et effacé après
(DEC-131). Notre pilote : après `scene-L10`.

**Mesures.** Essais en conflit et blocs en conflit ; **fusions fausses** : une fusion propre dont le
contenu (le TOML relu, tables comparées) diffère du résultat attendu, connu par construction (la base
plus les deux ensembles de changements) ; sorties qui ne sont pas du TOML valide ; durée d'une fusion
(p50, p99) à 10⁴ objets ; et une fusion d'un fichier de 10⁶ objets (un changement de chaque côté),
pour information.

**Règle de décision, écrite avant la mesure** (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.19, §12) : **avant la porte**, rien ne se
choisit : git et Mergiraf sont publiés comme étalons, Mergiraf « qu'il gagne ou non ». **Pour notre
pilote** (après `scene-L10`) : **0** conflit sur S1, **0** fusion fausse sur S1 à S4 (S4 doit être
listé en conflit dans le document, `[[merge_conflict]]`), et toujours un fichier valide. Un seul
écart : défaut de `merge3`, revu avant de rendre le lot. Le temps d'une fusion de 10⁶ objets est
publié `[à mesurer]` (design, §12), sans seuil.

**Conçu, non mesurable ici.** Les fins de ligne et la casse des chemins de Windows (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.21) ;
git sous Windows et Linux.

**Sorties et nettoyage.** Le JSON seul ; les dépôts git d'essai, les fichiers des trois versions et
l'installation de Mergiraf s'effacent à la fin de la commande.

### Banc neuf — `bench/prep-pistes/` (DEC-181)

| | |
|---|---|
| **Demandé par** | `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.20 (« le temps en entiers », « la piste », « les types de courbes »), §12 |
| **Informe** | `scene-L1` (le schéma des pistes : ticks entiers et `Rate`) ; plus tard le séquenceur (P6e) |
| **Sortie** | `bench/resultats/P1/prep-pistes.json` |

**Question tranchée.** Évaluer 10⁵ courbes de 10 clés à chaque image coûte combien, avec le temps
écrit en ticks entiers d'une cadence rationnelle, face au temps en secondes flottantes ? Et l'aller
et retour par l'écriture du document garde-t-il chaque clé au bit près ?

**Ce qui est mesuré.** Un évaluateur **écrit dans le banc**, sans code du moteur (design, §3.20) :
courbes `step`, `linear`, `hermite`, `bezier` (les genres que P1 connaît), valeurs `f32`, 10 clés
triées par courbe, 10⁵ courbes (valeurs du design). Formes du temps : (a) ticks `i64` à une `Rate`
(`24000/1001` et `120`), l'instant de l'image converti exactement aux ticks de la courbe (produit
croisé en entiers, comme `RationalTime`), recherche de la clé par comparaison d'entiers ; (b)
secondes `f32` ; (c) secondes `f64`. Deux lectures : à la suite (un curseur par courbe, comme une
lecture) et par sauts tirés au hasard (recherche par dichotomie, comme un défilement à la main).

**Mesures.** ns par courbe et par image (médiane, écart interquartile) ; le temps des 10⁵ courbes
rapporté à la période de l'image, pour information ; aller-retour : courbes écrites dans la forme de
§3.20 (`{ t = <ticks>, v = … }`), par les formateurs retenus (`ryu` pour les `f32`, `zmij` pour les
`f64` : règle 4, lue avec DEC-221), relues par `toml_parser` :
clés égales au bit près ; pour (b) et (c), le nombre de clés dont le temps relu tombe sur une autre
image de la séquence que celle d'origine.

**Règle de décision.** Le temps en ticks entiers est **décidé** (design, §3.20 : « jamais de secondes
flottantes, qui dérivent ») ; le banc ne le remet pas en cause. L'aller-retour des ticks doit être
exact (**0** clé différente), sinon défaut, revu avant la porte. Pour le coût, le design ne donne pas
de règle : **question ouverte n° 1**. Lecture proposée, à la façon de `prep-temps-rationnel` : si les
ticks coûtent plus que les secondes flottantes au-delà du bruit, l'écart est publié et l'architecte en
cherche la cause par amendement (par exemple une conversion de cadence préparée une fois par courbe),
sans changer le format.

**Conçu, non mesurable ici.** x86-64 ; WebAssembly (P8b) ; l'évaluation sur la carte graphique (P6b).

### Banc conçu, non mesuré — `bench/prep-durable-plateforme/` (T-DOC-8)

| | |
|---|---|
| **Demandé par** | `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.21 et §12 (ligne « durabilité par plateforme ») ; `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/004-commandes-la-declaration-d-une-commande.md` §3.4.1 (le mécanisme commun) ; `001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §3.19 y renvoie. `005-table-des-lots.md` §1.8 le range sous `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` (« demande de l'autre architecte ») : sa fiche est ici, où le design le décrit |
| **Informe** | aucun lot : **conçu, non mesuré** tant qu'aucune machine Linux ou Windows n'existe ; le jour où il tourne, le défaut de `persist.sync` sur ces systèmes |
| **Sortie, le jour où il tourne** | `bench/resultats/P<n>/prep-durable-plateforme-<système>.json`, avec la machine, le système de fichiers et le type de disque |

**Question tranchée.** Sous Linux et sous Windows, que coûte une écriture sans perte — fichiers
rendus durables, renommés, dossier synchronisé là où le système le demande — et `persist.sync = full`
tient-il **200 ms pour 16 fichiers de 1 Mio**, comme sur macOS (77 ms mesurées, cité par le design) ?

**Variantes** (bibliothèque standard ; aucun `unsafe` dans le banc) : Linux, (i) `File::sync_all`
(`fsync`) de chaque fichier puis du dossier ; (ii) `File::sync_data` de chaque fichier puis le dossier ;
(iii) aucune synchronisation (témoin). Windows : `File::sync_all` (vidage des tampons du fichier) puis
renommage avec remplacement par la bibliothèque standard, sans écriture directe sur le disque (design,
§3.21) ; aucune synchronisation (témoin). Charges de Q-SC6 : N ∈ {1, 16, 256} fichiers de {64 Kio,
1 Mio} ; durée totale, médiane et p95.

**Règle de décision, écrite avant la mesure** (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.21) : `persist.sync = full`
partout, sauf si une plateforme dépasse 200 ms pour 16 fichiers de 1 Mio ; le dépassement est publié.
**Question ouverte n° 2** : sur une plateforme qui dépasse, quel défaut prend la place de `full` (sous
macOS, la règle 6 avait `once` en réserve ; sous Linux et Windows, le design ne dit rien) ?

**Conçu, non mesurable ici.** Tout le banc. Il s'écrit maintenant (DEC-142, DEC-148) et ne produit
aucun chiffre sur la machine de mesure. Les téléphones (le dossier de l'application) et les consoles
(l'interface de sauvegarde du constructeur, P7) ne sont pas dans ce banc.

### Banc partagé avec `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` — `bench/prep-grande-maquette/`

Sa fiche est dans `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md` (« `bench/prep-grande-maquette/` ») ; ce
design en lit la projection partielle (`load = "deferred"`, §3.20) et la règle `[à mesurer]` de §12.

### Questions ouvertes de la seconde passe (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`)

1. **`prep-pistes`** : quelle règle pour le coût des ticks face aux secondes flottantes (lecture
   proposée ci-dessus) ? Et les secondes flottantes du témoin : `f32`, `f64`, ou les deux (la fiche
   mesure les deux) ?
2. **`prep-durable-plateforme`** : quel défaut sur une plateforme qui dépasse 200 ms ?
3. **`prep-scene-fusion`** : le témoin S4, ajouté par la fiche, convient-il à l'architecte ?

## Préparation à la validation (DEC-223, 2026-11-19)

Le mainteneur valide les designs sans attendre leurs mesures (DEC-223). Aucun nouveau banc n'est
lancé avant la validation : `prep-pistes`, en cours, finit ; `prep-scene-fusion` (pas écrit, il
demande Mergiraf) et `prep-grande-maquette` se mesurent après. **Aucun lot de `006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` n'attend
plus ces bancs** : `scene-L1` code le format des pistes, `scene-L10` la fusion. Le détail — défaut,
banc et règle de chaque point — est dans `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §13, « À trancher par la mesure »
(TM-S1, TM-S2 pour la fusion ; TM-S3 à TM-S9 pour les pistes ; TM-S10, TM-S11).

**`prep-scene-fusion`** : sa partie `git merge-file` et Mergiraf se mesure après la validation, et non
plus « avant la porte » ; le téléchargement de Mergiraf était la question B de `006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §13,
**tranchée en (a) par DEC-224** : Mergiraf s'installe au lancement de `prep-scene-fusion`, après la
validation, dans un dossier temporaire effacé à la fin (DEC-131) ; la cible WebAssembly et `wasmtime`
à l'ouverture de P8b. La règle
de notre pilote ne change pas (0 conflit sur S1, 0 fusion fausse sur S1 à S4).

**Réponses de l'architecte aux cinq questions de `bench/prep-pistes/README.md`** :

1. **La forme qui prépare la conversion** (une fois par cadence et par image) : c'est le défaut que
   `006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` laisse à l'évaluateur de P6b et P6e. Le banc peut l'ajouter tout de suite comme forme
   (a′) si l'agent qui conduit l'accepte avant sa mesure ; sinon elle se mesure au banc du design du
   séquenceur. Règle : la plus rapide au-delà du bruit entre (a′) et (a) ; dans le bruit, (a′) reste.
2. **`mixed`** : lu dans la règle de coût, comme les quatre autres genres.
3. **Les clés sur une autre image** : pour les ticks, les deux définitions doivent donner 0 ; pour les
   secondes flottantes (publiées sans règle), le design lit la définition calculée en flottant,
   l'exacte publiée à côté.
4. **Le formateur de l'aller-retour** : `ryu` pour les `f32`, `zmij` pour les `f64` (DEC-221), comme
   le banc le fait ; la ligne de cette fiche qui disait `zmij` seul est corrigée.
5. **La carte graphique** : ticks `i64` là où l'appareil a les entiers de 64 bits dans ses shaders,
   capacité lue sur l'appareil au démarrage, jamais supposée (DEC-148) ;
   ailleurs, ticks ramenés sur le processeur à un décalage de 32 bits depuis le début de la séquence,
   la forme que la partie conçue mesurera à P6b ; une courbe trop longue pour ce décalage s'évalue sur
   le processeur.

**Les choix que le banc a faits faute de texte** (cadence des images 120, séquence de 60 s, aller-retour
sur 60 s, 1 h et 24 h, 4 pas de Newton pour `bezier`, pentes `hermite` en valeur par seconde, plages
des nombres tirés en constantes nommées) sont acceptés : ce sont des données de banc, écrites dans le
résultat. Le design fixe désormais ce qui touche au format (pentes en valeur par seconde, poignées en
part de l'intervalle et écart de valeur, courbe en sous-table `[object.track.curve]`, `006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`
§3.20). Les parties bloquées (carte graphique avant P2, WebAssembly faute de la cible et du lanceur)
le restent, et le disent (DEC-142).
