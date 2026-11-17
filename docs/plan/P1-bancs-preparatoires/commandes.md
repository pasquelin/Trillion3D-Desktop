# Demande de bancs préparatoires — design `docs/design/commandes.md` (P1)

Demandeur : architecte de `docs/design/commandes.md` (statut BROUILLON), 2026-11-17 ;
quatrième version, alignée sur la quatrième passe du design (relecture de conformité).

**Ce que ces bancs tranchent, et la règle de chaque choix** (chaque ligne est reprise au §12
du design, table « Choix tranchés par un banc préparatoire ») :

| Choix du design | Banc | Règle de décision |
|-----------------|------|-------------------|
| forme du point d'entrée de l'hôte : A (bibliothèque standard seule), B (`mio` seul), C (`tokio` `current_thread`) | 1, 2, 4 | **la plus légère — A, puis B, puis C — qui tient les budgets de latence du design** : aller-retour d'un appel immédiat ≤ 100 µs au p50 et ≤ 500 µs au p99, réveil côté frame ≤ 5 µs au p99 sans verrou ni allocation ; la taille de l'exécutable, puis le build à froid, départagent ce qui est dans le bruit |
| moyen de réveil, pour chaque forme | 1 | tient s'il coûte ≤ 5 µs au p99 côté frame, sans allocation ni verrou, et réveille en ≤ 100 µs au p99 |
| tenue quand les cœurs sont occupés | 1, 2 (variante « cœurs saturés ») | une forme dont le p99 dépasse la durée d'un pas à la cadence par défaut (`1 / frame.sim.rate_hz`, 8,3 ms à 120 pas par seconde, DEC-116) est écartée |
| socket de domaine Unix ou TCP en boucle locale (macOS, Linux) | 2 (b) | domaine Unix, sauf si TCP est plus rapide de 20 % ou plus au p99 pour 256 octets et 64 Kio |
| relais MCP/HTTP dans un processus à part | 2 (c) | gardé si le saut ajouté coûte ≤ 200 µs au p99 pour 256 octets et ≤ 2 ms pour 64 Kio ; sinon le design est amendé |
| liste MCP servie par `rmcp` ou pré-sérialisée | 3 | pré-sérialisée si `tools/list` de 2 000 outils dépasse 2 ms au p99, ou si ses allocations croissent plus de deux fois plus vite que le témoin |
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
- Latence du réveil à l'exécution de la tâche réveillée (p50, p99, en µs), 100 000 réveils,
  à 60, 120 et 1 000 réveils par seconde.
- Variante « cœurs saturés » : la même mesure pendant que des threads de charge (autant
  que de cœurs logiques lus sur la machine, priorité normale, boucle de calcul sans
  mémoire partagée) occupent tous les cœurs ; le thread du point d'entrée est dans la
  classe `economy` du design `ordonnanceur.md` (celle que le design donne aux threads du
  point d'entrée). Publier la latence de réveil p50, p99, max.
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
(clonée d'une liste en mémoire) ; contre une réponse pré-sérialisée en octets servie par
`hyper` sur le même chemin HTTP (témoin de ce qu'on gagnerait). Catalogues synthétiques de
50, 500 et 2 000 outils, schémas d'entrée et de sortie réalistes (environ 1,5 Kio par
outil, objets imbriqués, énumérations, bornes). Transports : entrée-sortie standard et
HTTP en flux (`hyper` 1.12.0), version de protocole `2026-07-28`, sans session.

**Ce qui se mesure.** Pour `tools/list` (une page, puis tout le catalogue par curseur) :
temps serveur (p50, p99), allocations par requête, octets envoyés. Pour `tools/call` d'un
outil d'écho à 200 octets d'arguments : aller-retour (p50, p99) par transport, allocations
côté serveur par appel.

**Seuil de décision.** Si `tools/list` de 2 000 outils prend plus de 2 ms au p99, ou si
ses allocations croissent avec le nombre d'outils plus de 2 fois plus vite que le témoin
pré-sérialisé, la crate MCP sert des pages pré-sérialisées (plan B, écrit au design).
Sinon, `rmcp` sert la liste lui-même. Le surcoût de `tools/call` par rapport au banc 2 est
publié, sans seuil : il entre dans le budget de latence du design.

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
