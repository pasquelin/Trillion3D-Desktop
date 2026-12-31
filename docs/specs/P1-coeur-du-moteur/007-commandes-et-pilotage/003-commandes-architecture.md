# commandes — 3. Architecture … 3.4 Classes d'effet : le risque se déduit de ce que la commande peut toucher (partie 1/2)
Index : [commandes.md](001-commandes-sommaire-et-validation.md)

## 3. Architecture

### 3.1 Vue d'ensemble

```text
                       processus de l'outil `t3dd` (jamais dans un jeu)
 agent MCP ──stdio/HTTP──▶ t3dd_mcp ┐
 client UTCP ──HTTP/cli──▶ t3dd_utcp├─▶ t3dd_cli (programme `t3dd`) ─┐
 personne au terminal ───▶ t3dd_cli ┘                                │ t3dd_link (client)
                                                                     │ socket locale, fil `t3dd.link.v1`
 ════════════════════════════════════════════════════════════════════╪══════════════
                       processus hôte (exemple, éditeur, jeu)         ▼
                         t3dd_link (point d'entrée, s'il est allumé ; forme en §3.1.1)
                                   │ file sans verrou (entrée)   ▲ file sans verrou (sortie)
                                   ▼                             │ + réveil sans verrou
 interface, code de jeu ──▶ t3dd_command : registre figé, catalogue en cache, porte unique,
   (appel interne)          frontière de frame, travaux de fond, anneaux d'événements, journal
                                   │ contexte par classe d'effet
                                   ▼
               systèmes du moteur (frame, ECS, scène, réglages…) : leurs commandes
```

Deux processus, une seule langue entre eux. **L'hôte ne parle qu'un fil interne**, sur une
socket locale réservée à l'utilisateur. **Tout protocole public** (MCP, HTTP, UTCP, le
terminal) est une traduction faite dans l'outil `t3dd`. Conséquences :

- aucun serveur MCP ni HTTP dans un jeu ni dans le moteur ; `rmcp`, `tokio`, `hyper` et `clap`
  ne sont liés à aucun hôte. Seule exception : un hôte qui n'est jamais un jeu (type `tool`,
  profil `headless`, absent de `dev.crate_graph.game_workspaces`, par exemple `p1-settings-host`)
  sert MCP lui-même sur son entrée et sa sortie standard (§3.12.2) ;
- un défaut d'un protocole public (requête malformée, client lent, nouvelle version de
  MCP) ne touche ni la frame ni la mémoire de l'hôte, et un plantage de l'outil n'emporte
  pas l'hôte (l'esprit de D11) ;
- le coût est un saut de socket locale par appel, petit devant la frontière de frame
  qu'une écriture attend de toute façon. Règle : le relais reste un processus à part si le saut
  ajouté coûte au plus 200 µs au p99 pour 256 octets et 2 ms pour 64 Kio ; au-delà, un amendement
  met MCP et HTTP dans l'hôte. **Mesuré** (`prep-commandes-socket`, verdict (c),
  `bench/resultats/P1/prep-commandes-socket.json`, commit `51bdf39`, 2026-11-18, machine de mesure
  au repos ; socket de domaine Unix, un client) : saut ajouté au p99 de **10 µs** à 256 octets et
  213 µs à 64 Kio pour la forme B, 20 µs et 319 µs pour C ; **560 µs** et 1 038 µs pour A, qui
  manque la limite à 256 octets (la queue de son écrivain, pas le relais : le saut au p50 est de
  9 à 12 µs pour les trois formes). Avec la forme retenue (B, §3.1.1), **le relais est gardé**.

Un agent qui veut un hôte sans fenêtre lance `t3dd mcp --launch <hôte> [options]` : l'outil
démarre l'hôte en enfant, sans fenêtre, et relaie. Un agent qui veut l'éditeur ouvert
lance `t3dd mcp --attach` : l'outil trouve l'hôte par son fichier d'annonce (§3.9.1).

#### 3.1.1 Le point d'entrée de l'hôte : la forme la plus légère qui tient les budgets

Le module `link` est pris par défaut : ce qu'il lie entre dans chaque build de développement
et dans chaque jeu livré préparé en sortie « test » (DEC-113, §3.2.3). Or
l'outil `t3dd` existe justement pour sortir les protocoles de l'hôte ; l'hôte n'a plus à
servir qu'**un petit nombre fixe de connexions** (l'outil `t3dd` qui relaie les agents, et
au plus quelques appels directs d'un terminal), sur une socket locale, avec un seul
format de message. Un exécuteur asynchrone n'y est donc pas acquis. Trois formes sont
pesées, et **la mesure tranche** :

| Forme | Threads dans l'hôte, module allumé | Réveil côté frame (une fois par frontière au plus, s'il y a une réponse) | Ce qu'elle lie dans le jeu | Identité du pair (macOS, Linux) | Windows (spécifié) |
|-------|------------------------------------|--------------------------------------------------------------------------|----------------------------|---------------------------------|--------------------|
| **A. Bibliothèque standard seule** : sockets bloquantes | un thread qui attend les connexions, un lecteur bloqué en lecture par connexion, un seul écrivain pour toutes les connexions (endormi, réveillé par la frame) ; avec `link.max_connections` = 2 : 4 threads, tous endormis au repos | `std::thread::Thread::unpark` sur l'écrivain. Lu dans le source de la bibliothèque standard de la toolchain 1.99.1 (commit `58cf8f9c35`, `library/std/src/sys/sync/thread_parking/`) : un échange atomique, puis un seul appel au système **si et seulement si** l'écrivain dort — sémaphore de libdispatch sous macOS (`darwin.rs`), `futex` sous Linux et sous Windows hors Windows 7 (`futex.rs`, `WakeByAddressSingle`). Aucun verrou, aucune allocation. Le `Thread` est cloné une fois à la mise en place, jamais dans la frame | rien de plus que `std` ; `nix` pour l'identité du pair | `UnixStream::peer_cred` de `std` est **instable** (`peer_credentials_unix_socket`, lu au même commit) ; `nix` 0.32.0 (MIT, interface sûre) le donne : `getpeereid` sous macOS (options `socket`, `user`), `SO_PEERCRED` sous Linux | socket de domaine Unix par `uds_windows` dans le dossier de l'utilisateur, avec le jeton, sans identité du pair ; repli : boucle locale TCP avec le jeton (§3.9.1, DEC-189) |
| **B. `mio` seul** (1.2.5, `os-poll`, `net`, `os-ext`) | un thread, toutes les connexions | `mio::Waker::wake` : un appel au système (`kevent` avec `EVFILT_USER` sous macOS, `eventfd` sous Linux), sans verrou de notre côté | `mio` (+ `libc`), `nix` pour l'identité du pair | `nix`, comme A | comme A : domaine Unix par `uds_windows`, TCP en repli |
| **C. `tokio` `current_thread`** (le premier brouillon) | un thread | octet écrit dans une socket de réveil non bloquante | `tokio` (`rt`, `net`, `io-util`, `time`, `sync`) et `mio` | `tokio::net::UnixStream::peer_cred` | comme A : domaine Unix par `uds_windows`, TCP en repli |

**Règle de décision, telle qu'appliquée** (passe de cohérence du 2026-11-19) : (1) les formes
qui tiennent l'aller-retour d'un appel `immediate` (≤ 100 µs au p50 et ≤ 500 µs au p99, sur cœurs
libres ; sous un pas au p99 sur cœurs saturés) **et** le saut du relais (≤ 200 µs au p99 pour
256 octets, ≤ 2 ms pour 64 Kio) ; (2) parmi elles, la plus légère **en taille d'exécutable** d'un
jeu qui prend `link` ; (3) puis la plus courte **en build à froid**. Le réveil côté frame (≤ 5 µs
au p99, sans verrou ni allocation) n'entre pas dans cette règle : aucune forme ne le tient, il est
renvoyé au point M1, à trancher par la mesure (§13). La première écriture disait « la plus légère — A, puis B, puis C » :
cet ordre supposait A la plus légère, ce que la mesure dément, et exigeait un réveil qu'aucune
forme ne tient ; elle est remplacée. La demande, avec le détail des seuils, est versée à
`docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md`. Recommandation avant mesure : A, qui n'ajoutait
aucune bibliothèque d'exécution au jeu. Le reste du design ne
dépend pas de la forme : la frame ne voit que deux files sans verrou et une fonction de
réveil (§5).

**Ce que les bancs ont mesuré** (machine de mesure du moment, M2 Max sous macOS, Rust 1.100.0 ;
dépouillement dans la demande ; un chiffre de macOS ne vaut pas pour une autre plateforme,
DEC-148) :

| Ce que la règle lit | A (bibliothèque standard) | B (`mio`) | C (`tokio`) | Source |
|---------------------|---------------------------|-----------|-------------|--------|
| aller-retour `immediate`, 256 octets, domaine Unix, un client puis quatre (p50 / p99) | 8,3 / 215,9 µs ; 25,6 / 433,0 µs : **tient** | 6,3 / 71,6 µs ; 15,1 / 32,8 µs : **tient** | 5,9 / 16,6 µs ; 17,8 / 46,4 µs : **tient** | `prep-commandes-socket` (a), commit `51bdf39`, au repos |
| cœurs saturés, 256 octets (p99, un pas = 8,33 ms) | 2,27 ms : gardée | 2,07 ms : gardée | 1,26 ms : gardée | idem |
| comparaison des formes deux à deux (48 cas : taille, clients, transport) | — | — | — | idem : **toutes dans le bruit** (règle de DEC-103 sur les médianes) |
| saut du relais au p99, 256 octets / 64 Kio (limites 200 µs / 2 ms) | **560 µs** / 1 038 µs : **manqué** | 10 / 213 µs : tenu | 20 / 319 µs : tenu | `prep-commandes-socket` (c) |
| réveil côté frame, coût de l'appel au p99 à 60 / 120 / 1 000 réveils par seconde (budget 5 µs) | `unpark` : 12,0 / 11,3 / 6,8 µs : **manqué** | `mio::Waker` : 12,8 / 11,8 / 6,9 µs : **manqué** | octet sur socket : 29,1 / 25,0 / 10,4 µs : **manqué** (`Notify` et `mpsc` écartés : verrou) | `prep-commandes-reveil`, commit `51bdf39`, machine **pas au repos** |
| latence du réveil au p99, mêmes cadences (budget 100 µs) | 9 074 / **86,9** / **37,9** µs | 214 / 311 / 123 µs | 230 / 104 / 43 µs | idem |
| octets ajoutés à l'exécutable `release` (témoin : 302 432 octets) | +67 808 (66,2 Kio) | **+17 472 (17,1 Kio)** | +101 008 (98,6 Kio) | `prep-commandes-compilation`, `rules.c_host_forms`, commit `4979a19`, machine pas au repos |
| build `release` à froid (médiane de 5) | 4,04 s | **3,34 s** | 5,96 s | idem |

**Ce que la règle en tire : la forme B.** Les trois formes tiennent les budgets
d'aller-retour, sur cœurs libres comme saturés, et toutes leurs comparaisons sont dans le bruit ;
B et C tiennent le relais, A le manque ; la taille de l'exécutable départage B et C, et **B est la
plus légère mesurée** (17 Kio de plus, contre
66 pour A et 99 pour C ; son build à froid aussi est le plus court). B tient en plus le saut du
relais, que A manque. Le budget du réveil côté frame (5 µs au p99) n'est tenu par **aucun** moyen
sûr mesuré, dans aucune forme : il ne départage donc rien (point M1 ci-dessous) ;
la latence du réveil de B au p99 dépasse 100 µs sur la machine chargée, comme celle de C, quand
A la tient à 120 et 1 000 réveils par seconde : elle se remesure au calme (point M2). **Forme
retenue : B** ; l'ordre « A, puis B, puis C » d'avant la
mesure supposait A la plus légère, ce que la taille mesurée dément. Ce que B change au reste du
design : un thread pour toutes les connexions au lieu de deux plus un par connexion (§5, §12),
`mio` et `nix` dans le jeu qui prend `link` (§10).

**À trancher par la mesure** (DEC-223 ; détail, banc et règle de chacun au §13, « À trancher par la
mesure ») : M1, le coût du réveil côté frame — défaut : `mio::Waker::wake` tel quel, contre le
budget absolu de 5 µs au p99, aujourd'hui **manqué** (11,8 µs) ; M2, la latence du réveil de B —
défaut : B, contre le budget absolu de 100 µs au p99, aujourd'hui **manqué** (311 µs à 120 réveils
par seconde) ; un budget encore manqué au calme revient au mainteneur avec la mesure ; M3, les tampons de la socket de domaine Unix — défaut : agrandis
à l'ouverture, `link.socket_buffer_bytes` = 256 Kio ; M4, la classe du fil — défaut : `economy` (`prompt` sous Windows, `005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §3.4)
(`task.dedicated_class.link`). Aucun ne retient `commandes-L3` : changer d'option sera un changement de
valeur, ou pour M2 un lot de `t3dd_link` seul.

**Sous Windows** (conçu, non mesuré : aucune machine Windows), la **boucle locale TCP avec le jeton** sert seule les trois formes,
d'ici la décision du mainteneur (§3.9.1, question sur Windows de `020-commandes-questions-pour-le-mainteneur.md`). La prise de domaine Unix de `uds_windows` ne peut pas entrer
dans la boucle sans `unsafe` : elle n'y entre pas avant cette décision (DEC-189 reste le défaut voulu). Le pair n'est pas lu (pas d'`unsafe`) : conforme à EX-9, jeton
toujours exigé. Un tube nommé ne ferait pas mieux sans `unsafe` : sa sécurité par défaut ouvre la lecture à tous (§3.9.1). Le banc
`prep-commandes-socket-windows` dira, sur une machine Windows, s'il faut une autre forme.

**Socket de domaine Unix ou TCP, sous macOS et Linux** : tranché aussi par `prep-commandes-socket`,
verdict (b), lu avec DEC-130 **sur les médianes** (la règle de bruit de DEC-103 ne se calcule que
sur une médiane et son écart interquartile ; un p99 n'en a pas : il se publie à côté et ne se juge
que contre un budget absolu, §6). Résultat : pour A et C, les deux transports sont dans le bruit
aux deux tailles, la socket de domaine Unix reste. **Pour B, TCP est plus rapide au-delà du bruit à
64 Kio** (médiane de 32,0 µs contre 105,6 µs ; dans le bruit à 256 octets) ; les p99 (196 µs en
Unix, 244 µs en TCP, à 64 Kio) sont publiés sans verdict. Le design **garde la socket de domaine
Unix pour la seule sécurité**, le contrôle du pair : la sécurité le demande (§3.9.1, §11 : un pair d'un
autre utilisateur est refusé avant tout échange, ce que TCP ne permet pas), et il le dit ; comme
chaque option gagne sur un point, DEC-130 demande de chercher à combiner avant de choisir : la
lenteur d'Unix à 64 Kio vient de 15 à 17 changements de contexte par aller-retour, c'est-à-dire de
tampons de socket petits par défaut (relevé sur la machine de mesure : `net.local.stream.sendspace`
et `recvspace` à 8 192 octets, `kern.ipc.maxsockbuf` à 8 Mio ; un fait de cette machine, pas une
hypothèse du design). **Le design les agrandit donc par défaut** (point M3, combinaison de
DEC-130) : à l'ouverture de chaque connexion, `SO_SNDBUF` et `SO_RCVBUF` reçoivent
`link.socket_buffer_bytes` (§9.4, défaut 256 Kio), par `nix::sys::socket::sockopt::SndBuf` et
`RcvBuf` (option `socket` de `nix`, déjà prise ; interface sûre, docs.rs, `nix` 0.31.3, lu le
2026-11-19), la valeur bornée par le maximum que le système permet, **lu au démarrage** (DEC-148 :
`kern.ipc.maxsockbuf` sous macOS ; sous Linux le noyau double la valeur demandée et la borne à
`net.core.wmem_max` et `rmem_max`, page `socket(7)`,
https://man7.org/linux/man-pages/man7/socket.7.html, lue le 2026-11-19). Là où aucun maximum ne se lit (Windows, qui n'en publie pas ; Linux ou Android
quand `/proc` refuse la lecture), la taille demandée est posée telle quelle. Sous macOS, iOS, tvOS et visionOS, `sysctl` lit `kern.ipc.maxsockbuf` une
fois, à l'ouverture (la lecture hors de macOS est `[à vérifier : iOS]`). Sous Windows, `socket2` pose la taille (`SockRef::from(&stream)`, puis
`set_send_buffer_size` et `set_recv_buffer_size`) ; que `mio::net::TcpStream` offre cela sous Windows est `[à vérifier : compilation Windows]`, sinon la taille
se pose sur la prise d'écoute, dont les connexions acceptées héritent. Un refus du système est écrit au journal et la connexion garde ses tampons.
« Refusé » ne s'écrit que si une taille a été demandée : là où rien ne peut l'être, une seule ligne à l'ouverture dit que le réglage est sans effet sur
ce système. La valeur 0 laisse les tampons du système. La remesure de
64 Kio fixera la valeur (§13).

**Ce que chaque forme coûte pour les besoins à venir (DEC-102).** Une bibliothèque se choisit
aussi sur ce qu'il faudra lui ajouter plus tard :

| Besoin du moteur | Quand | A | B | C | Coût pour compléter |
|------------------|-------|---|---|---|---------------------|
| quelques connexions locales, un seul format | P1 | oui | oui | oui | — |
| attentes longues (`job.wait`, `event.read`) sans bloquer un thread | P1 | demandes en attente servies par l'écrivain (§5) | idem, dans la boucle `Poll` | idem, dans l'exécuteur | — |
| l'éditeur pilote un jeu lancé (P8 : flux d'état, événements à la cadence du jeu) | P8 | oui pour quelques connexions ; débit borné par un seul écrivain | oui | oui | `[à mesurer en P8]` ; B est retenue (mesure de P1) ; si elle ne tient pas, passer à C est un lot de `t3dd_link` seul : la frame ne voit que deux files et `OutboundWaker` (§5) |
| accès distant chiffré (TLS, jetons à portées) | quand un chantier le demande | sans objet : le distant passe par l'outil `t3dd`, qui a déjà `tokio` ; l'hôte ne parle que localement | idem | idem | dans l'outil seulement (`rustls` et son adaptateur pour `tokio`, `[à vérifier : licences et poids le jour venu]`) ; rien dans l'hôte |
| beaucoup de connexions directes (des dizaines) | aucun chantier prévu : l'outil `t3dd` rassemble les agents sur une connexion par surface | non : un lecteur par connexion | oui | oui | passer à B, un lot de `t3dd_link` |
| Windows | spécifié en P1, mesuré plus tard | socket de domaine Unix par `uds_windows`, TCP en repli (DEC-189) | idem | idem | `uds_windows` (cible Windows seulement, §10) |

Poids de chaque dépendance, en paquets tirés (elle comprise ; comptés le 2026-11-17 par
`cargo tree -e normal -p <paquet>` sur un projet d'essai hors du dépôt, avec les options de
§10 ; un paquet partagé compte pour chacune) ; le build à froid de chacune, seule dans une
feuille vide, est **mesuré** par `prep-commandes-compilation` (partie D, profil `dev`, médiane de
5 essais, commit `4979a19`, machine de mesure pas au repos ; paquets compilés dans la feuille,
la feuille comprise) ; la taille d'exécutable des trois formes est au tableau précédent :

| Dépendance | Paquets | Build à froid seule (paquets compilés) | Où elle est liée |
|------------|:---:|:---:|------------------|
| `nix` (`socket`, `user`) | 5 | 1,72 s (8) | hôte, formes A et B (B retenue) |
| `mio` (`os-poll`, `net`, `os-ext`) | 2 | 1,29 s (3) | hôte, forme B (retenue) |
| `tokio` (`rt`, `net`, `io-util`, `time`, `sync`) | 11 | 3,43 s (7) | outil `t3dd` ; hôte seulement en forme C (non retenue) |
| `serde`, `serde_json` | 7, 9 (avec la dérivation, que seul l'outil prend) | `serde_json` : 2,29 s (10) | moteur et outil |
| `rmcp` | 72 | 33,66 s (73) | outil |
| `hyper`, `hyper-util` | 20, 21 | 2,39 s (14) | outil |
| `clap` | 5 | 2,43 s (6) | outil |
| `schemars` (non retenue pour nos crates) | 23 | 7,26 s (21) | outil, par `rmcp` |

La pile complète de l'outil (partie C : `tokio`, `rmcp`, `hyper`, `hyper-util`, `clap`) compile à
froid en 33,67 s (84 paquets) ; elle n'entre jamais dans un jeu ni dans le moteur (D14).

#### 3.1.2 Le module du lien : réglages à chaud, sonnette, numéros de source, tableau, événements

- **Attentes bornées du lien.** `Endpoint::pending_bounded` compte les attentes bornées de toutes les connexions ; `Connection::wait_for` et `stop_waiting` le tiennent, `take_out` le retire avec la connexion. `answer_runs_out` sort tout de suite quand il vaut 0, et `next_timeout` le lit avant de regarder une connexion.
- **Le nom du module.** `t3dd_link` exporte `pub const MODULE_NAME: ModuleName = ModuleName("link")`, le nom que donne son manifeste (`[package.metadata.t3dd.module]`) et que l'éditeur lit pour inscrire les déclarations du module. C'est un autre nom que celui de son canal du journal, `CHANNEL`, même s'il s'écrit du même mot ; `t3dd_base` est dans ses `public-deps`.
- **Réglages à chaud par mots atomiques.** La part partagée du point d'entrée tient un mot atomique par réglage à chaud : `link.max_connections`, `link.socket_buffer_bytes`, `link.request_keys_kept`, `link.request_keys_bytes`, `link.write_timeout_ms`, `link.greeting_timeout_ms`, `link.greeting_max_bytes`, `link.keep_awake`. Un mot de 64 bits tient les trois ensembles de portées en bits : `link.grants` (bits 0 à 6), `link.terminal_grants` (8 à 15), `link.confirm_classes` (16 à 21). Un compte des changements les accompagne. Un seul écrivain : `settings_changed`, au nœud S3, sans verrou ni allocation. Il compare chaque valeur à son mot ; si rien ne diffère, il ne fait rien (ni écriture, ni réveil). Sinon il écrit les mots changés (`Relaxed`), ajoute 1 au compte (`Release`), puis sonne la sonnette. La boucle lit le compte (`Acquire`) au début de chaque tour ; s'il a bougé, elle relit les mots et applique tout de suite les clés gardées de chaque source vivante et partie, et l'oubli des sources parties au-delà des places. Le reste vaut à l'usage : `link.max_connections` à l'acceptation suivante (les connexions ouvertes gardent leurs places) ; `link.socket_buffer_bytes` et `link.greeting_timeout_ms` aux connexions acceptées ensuite ; `link.greeting_max_bytes` au premier message lu ensuite ; `link.write_timeout_ms` et `link.keep_awake` au tour suivant ; les portées au salut suivant. `link.socket_dir`, `link.local_transport` et `link.max_message_bytes` valent au rallumage du module. Deux changements pendant une lecture donnent au plus un mélange de valeurs valides, pour un tour. Coût : une dizaine d'accès atomiques et un réveil par changement ; rien quand rien ne change, rien par image.
- **La sonnette** (`LinkDoorbell`) est la boucle `mio::Poll` avec son `mio::Waker`. Le module la crée à son premier allumage et la confie aussitôt à l'hôte, pour toute la vie de l'hôte. Chaque préparation l'emprunte sans la prendre ; `Endpoint::serve` la rend à sa fin, une fois par vie, jamais dans une image. Ordre de la préparation : (1) aucune sonnette confiée : en créer une et la confier avant toute étape qui peut échouer ; (2) sonnette non marquée installée : `Registry::set_waker`, puis la marque (un drapeau atomique, posé juste après) ; un refus de `set_waker` (un autre réveil est installé, §3.12.2) fait échouer la préparation par `link.waker_taken` ; (3) emprunter la boucle. Si la boucle n'est pas encore rendue (le fil de la vie d'avant vit encore), la préparation attend. `Registry::set_waker` reste « une fois ». Coût éteint : rien avant le premier allumage ; ensuite la boucle tient ses descripteurs du système, sans fil, sans réveil, sans calcul.
- **Une réponse arrivée lien éteint** est lue au début de la vie suivante, sans attendre un réveil. Avant sa première attente, la boucle vide une fois la file de sortie : une réponse dont la source n'est plus tenue est comptée `unclaimed` et lâchée ; une fin de travail est gardée pour `job.status` ; la réponse d'un rejeu de script va à son travail. Le passage suit le prêt de la boucle ; une barrière `SeqCst` le sépare du drapeau « prêtée ».
- **Les numéros des sources vivantes** : une seule autorité (DEC-072), `Registry::take_source_number() -> Option<u32>`, `#[must_use]`. Une mise à jour atomique refuse de dépasser la borne (comparer-échanger, `Relaxed`) : jamais deux fois le même numéro dans la vie du registre ; épuisés, `None` (la connexion reçoit `command.limit_exceeded`). Le premier numéro donné est 1 ; 0 n'est jamais donné. Les numéros s'arrêtent sous les sources réservées : `SourceId::SYSTEM` et `SourceId::ENGINE` sont de la suite 0, comme les sources vivantes, et les donner ferait passer une connexion pour eux. Ils vont jusque sous les sources locales, elles-mêmes sous les sources réservées. La même autorité numérote les rejeux de `script.run` (`take_replay_number`), dans le même mot de 64 bits. Les sources montent depuis 1, les rejeux descendent depuis le dernier numéro : aucun n'a de part réservée, et les numéros s'épuisent seulement quand les deux suites se rencontrent (deux piles dans un même tableau, Cormen, Leiserson, Rivest et Stein, *Introduction to Algorithms*, 3e édition, exercice 10.1-2). `script.run` répond alors `command.limit_exceeded`. La borne vient de `SourceId::ENGINE`, jamais d'un nombre écrit ; une vérification à la compilation tient qu'`ENGINE` est la plus basse des sources réservées ; une source réservée neuve s'ajoute à la liste unique de `ids.rs`, d'où la borne se tire. La façade prend ses numéros juste après le gel, avant toute préparation de module. Le point d'entrée en prend un à chaque salut neuf ; une reprise garde le sien. Aucune plage n'est réservée à un module.
- **Le lien ne suit pas les pistes.** Seules les origines qui peuvent renvoyer (`network`, `script` : `CallOrigin::may_resend`) prennent une place dans les fenêtres de doublons d'une piste. Une source du lien a l'origine `link` et n'en tient jamais : le lien ne note aucune piste et ne marque finie aucune source (`source_ended`). Cette marque est l'affaire de l'hôte qui sert une source dont l'origine renvoie (le réseau, le rejeu). Un programme local qui craint un renvoi a la clé de requête (§3.9.3).
- **Une écriture par réponse.** Les réponses aux appels d'une même lecture ne s'attendent pas : une réponse faite part avant que l'appel suivant s'exécute, car un appel `immediate` peut durer. Regrouper retarderait la première réponse du temps de toutes les suivantes. Les réponses qui arrivent ensemble partent déjà en une écriture par connexion à la fin du tour.
- **Le tableau des connexions** vit dans la ressource d'état du module, lu sans verrou par les commandes `link.*` (globales, jouées au nœud S2) ; la boucle est seule à le remplir. Il a `CONNECTIONS_MOST` places (la borne haute de `link.max_connections`), réservées à l'ouverture, au même rang que les places de connexion de la boucle. Par place : un **mot de tête** de 64 bits (bits 0 à 31 : numéro de la source, 0 si aucune connexion saluée ; les portées ; le genre ; les marques « portées demandées », « fermeture demandée », « pair connu »), un mot du pair (l'utilisateur lu à l'acceptation sur une prise de domaine Unix, le port du client sur la boucle TCP ; quand le système ne le dit pas, la marque « pair connu » reste baissée et `peer` est absent du résultat, pour que 0 ne se lise pas comme `root`), un mot des appels en attente (remis à 0 à la sortie de la place). La boucle écrit le pair, les appels et l'en-tête ; une commande n'écrit que le mot de tête, par comparer-échanger, tant qu'il porte le numéro qu'elle vise. Le mot de tête est écrit à trois moments : au salut (`Release`, après le pair), à l'application d'une demande (un comparer-échanger efface ses bits), à la sortie de la place (un échange contre 0 : une demande posée avant est appliquée avant que la source parte). Une commande qui lit une place relit le mot de tête, et se refait une fois si le numéro a changé, puis saute la place : une ligne ne mêle jamais deux connexions. L'en-tête, les mots à chaud et le tableau commencent chacun sur leur ligne de cache (`CacheAligned`).
- **Les trois événements du lien** : un sujet par `#[event_topic]` (charge `event.words`, six mots, un mot non dit vaut 0), émis par la boucle avec les `TopicEmitter` faits à la préparation, sans invocation ; un émetteur refusé fait échouer la préparation avec son code. `link.connected` : à l'acceptation d'un salut, jamais pour une connexion qui n'a pas salué ; mots : numéro de la source, genre (0 agent, 1 terminal ; bit 8 levé pour une reprise), transport (0 domaine Unix, 1 boucle TCP), pair (32 bits bas ; bit 32 levé s'il est connu), portées, connexions saluées. `link.disconnected` : quand une connexion saluée quitte sa place ; mots : numéro, cause (0 `ended` : le client a fini ou sa prise a failli ; 1 `closed` : `link.connection.close` ; 2 `cut_slow` : une réponse sans lecture au-delà de `link.write_timeout_ms` ; 3 `refused` : un message refusé qui ferme la connexion ; 4 `taken_back` : son client a repris sa source sur une connexion neuve ; 5 `stopped` : le module s'arrête ; 6 `loop_ended` : la boucle s'est arrêtée sur une erreur du système et ferme toutes ses connexions, le module restant allumé, `link.status` dit `ended`), appels qui attendaient leur réponse, connexions saluées restantes. `link.grants_changed` : quand la boucle applique des portées demandées qui diffèrent de celles en force ; mots : numéro, portées après, portées d'avant. Le manuel (`docs/help/en/commands-and-automation/link.md`) dit les trois événements, leurs mots et les sept causes.
- **La statique du module** s'appelle `MODULE` : `pub static MODULE: LinkModule`, du type qui implémente `ModuleDefinition` ; la liste générée la nomme `&t3dd_link::MODULE`.
- **Promis, pas encore dans le code : la réponse d'un appel en file d'une source du processus.** Lien allumé, la réponse d'un appel mis en file par une source du processus (origine `Local` : l'interface, la façade) est perdue pour elle, car le lien consomme la file de sortie. Aujourd'hui rien n'est perdu : la seule source concernée est celle des sauvegardes de la façade, qui n'attend pas son enveloppe. La règle : chaque réponse va à sa source. Une source du processus qui attend la réponse d'un appel en file ouvre au registre une boîte de réponses, comme le rejeu d'un script ; sans boîte, sa réponse reste comptée comme aujourd'hui. La forme de la boîte (rangement sans verrou sur le chemin d'une image, capacité réglable, consommateur de la file quand le lien est éteint) se tranche au départ du premier lot qui donne à un appelant du processus une source qui attend. L'écart reste suivi dans `docs/specs/A-FAIRE-DANS-L-ORDRE.md`.

### 3.2 Module au choix ou socle (DEC-101)

| Partie | Socle ou module | Actif par défaut dans un nouveau projet | Ce qu'elle coûte éteinte ou absente |
|--------|-----------------|------------------------------------------|-------------------------------------|
| `t3dd_command`, `t3dd_command_macros` | **socle**, toujours présent : c'est par là que l'interface, le code de jeu, les outils et les autres modules agissent ; chaque module y inscrit ses commandes | — (toujours là) | Sans aucune commande : une lecture atomique par frontière de frame ; le catalogue (données statiques du binaire, plus ses octets sérialisés, construits au démarrage) ; le journal et les anneaux d'événements ne sont alloués qu'au premier usage |
| `t3dd_link` (point d'entrée externe de l'hôte) | **module au choix**, identifiant `link`, hôtes `game`, `editor`, `server` ; il implémente le contrat de module de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` : `declare` inscrit ses commandes `link.*`, `start` ouvre la socket et crée ses threads, `stop` les rend | **pris** par défaut, avec la marque `test` de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` (DEC-113, §3.2.3) ; **allumé** au lancement d'un hôte de développement (éditeur, exemples, `--dev`) ; dans un jeu livré, **présent et éteint** au lancement en sortie « test », allumé seulement par une option de lancement explicite (`--link`) ou son réglage ; **retiré** en sortie « production » | Éteint : aucun thread, aucune socket, aucun fichier d'annonce, aucune mémoire hors du code. Absent : non lié (preuve par le contrôle de présence de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`). Poids dans l'exécutable selon la forme retenue (§3.1.1) : forme B, **+17 472 octets** sur un exécutable témoin d'écho (mesuré par `prep-commandes-compilation`, machine de mesure, macOS) ; le poids réel du module, avec ses commandes, se relève sur `p1-simulation` avec et sans le module en P1, puis par `bench/build-application` en P7 |
| `t3dd_cli`, `t3dd_mcp`, `t3dd_utcp` | **outils**, ni socle ni module d'un jeu : ils vivent dans le programme `t3dd`, jamais dans un hôte | sans objet | sans objet : **un jeu livré n'embarque jamais le serveur MCP** |

Pourquoi `link` est pris par défaut, avec la marque `test` : un jeu doit
rester pilotable pendant son développement, et dans les versions livrées qui servent à ses
tests, sa CI et son assurance qualité (`AUT-R14` : le pilotage d'un produit livré ne doit
pas être impossible) ; éteint, il ne coûte rien. Mais le jeu qui part chez les joueurs n'a
pas à le porter « pour rien » : la sortie « production » le retire, avec les explications
des commandes. Tranché par le mainteneur (DEC-113, questions 2 et 6 du §13) ; le mécanisme
est en §3.2.3.

**Les commandes d'un module suivent son état.** Chaque commande appartient à un module
(ou au socle), par le **domaine** de son nom. Règle : le domaine d'une commande d'un
module **est le nom du module** (`sky.*` pour le module `sky`) ; un module peut posséder
d'autres domaines s'il les déclare dans ses métadonnées (clé `domains`, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`) ; un
domaine appartient à un seul module ou au socle, vérifié au gel du registre et par
`project.module.check`. Les domaines du socle sont fixés en §9.3.

| État du module | Dans le registre et les trois surfaces | Ce que reçoit l'appelant |
|----------------|-----------------------------------------|--------------------------|
| absent du projet | **n'existe pas** : ni dans le registre, ni dans le terminal, ni dans MCP, ni dans le manuel UTCP | `module_absent` : « les commandes `gi.*` viennent du module `gi`, que ce projet ne prend pas ; ajoutez-le aux modules du projet (`project.module.add`) puis reconstruisez ». Le registre le sait sans lier le module : il ne garde que l'**annuaire des modules du moteur** (§3.2.1), pas leurs commandes |
| pris, éteint | existe, listé, avec son module et l'état `module_off` dans sa disponibilité | `module_off` : « le module `gi` est éteint ; `module.enable {"name":"gi"}` l'allume ». Exception déclarée par commande (`when_module_off = allow`) : une commande qui, module éteint, ne lit aucun état du module et n'agit pas : une lecture de sa seule configuration, ou une commande qui rend son propre refus, plus précis que celui de la porte. La porte ne dit « éteint » qu'une fois l'état du module retiré : celui qui baisse le drapeau (`Registry::set_module_on`) le fait après ce retrait |
| pris, demandé allumé, démarre (préparé, pas encore installé : son état n'est pas dans le monde) | existe, listé avec l'état `module.starting` dans sa disponibilité | `module.starting` : « le module démarre ; rappeler une fois que `module.started` le dit » (à rappeler) |
| pris, demandé allumé, bloqué (il lui manque une capacité, un appareil, un fait) | existe, listé avec `module.blocked` et ce qui manque | `module.blocked` et ce qui manque (conseil `module.status`, la raison au journal). Exception : une commande `when_module_off = answers_blocked` atteint le module et rend sa propre réponse « bloqué ». Une commande `allow` d'un module qui n'est pas allumé n'est jamais refusée pour une capacité que ce module donne lui-même |
| pris, allumé | existe, disponible selon ses autres conditions | le résultat |

Un nom inconnu dont le domaine n'appartient à aucun module reçoit `unknown_command`, avec
les noms proches. Allumer ou éteindre un module ne change pas le catalogue (ses commandes
existent dans les deux cas) : la liste MCP reste stable et se met en cache ; seul l'état de
disponibilité change, et les événements `module.started` et `module.stopped` le disent.

Les commandes des modules (`module.list`, `module.describe`, `module.enable`,
`module.disable`, `module.list_changes`) sont déclarées par `t3dd_module` (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`) avec
ce mécanisme ; ce design en fixe la forme en §9.2.

**Le gel du registre et l'allumage pendant le jeu sont compatibles.** Au démarrage, la
façade fait passer **tous** les modules présents par leur étape `declare` (`001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.7),
allumés ou éteints : leurs commandes entrent au registre, qui est figé avant la première
frame. `start` et `stop` à la demande ne changent que l'état lu par la porte (§3.5.1,
contrôle 3) : ni le catalogue, ni son empreinte, ni les identifiants internes des
commandes ne bougent. Le rechargement à chaud de P7 devra, lui, refaire un registre :
nouvel appel des `declare` concernés, nouveau gel, nouveau catalogue et nouvelle empreinte,
échange à une frontière de frame, appels en cours finis sur l'ancien registre, événement
`command.catalog_changed` et notification MCP de liste changée ; les `CommandRef` de
l'interface se résolvent alors par nom.

#### 3.2.1 L'annuaire des modules du moteur

Pour dire `module_absent` sans lier le module, chaque exécutable porte l'annuaire de
**tous** les modules du moteur : pour chacun, son nom et les domaines qu'il possède en plus
de son nom. Forme : `&'static [KnownModule]`, chaque entrée `{ name: ModuleName, extra_domains:
&'static [&'static str], hosts: HostSet }` (les hôtes depuis DEC-136) ; `KnownModule`, `HostSet` et
`ModuleName` sont des formes de donnée de `t3dd_base` (`001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.6 et §4), si bien que
`t3dd_command` les reçoit sans dépendre de `t3dd_module`, qui dépend de lui. C'est le seul nom de
l'annuaire. Environ soixante-dix entrées (`001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.2) ; une cinquantaine d'octets par entrée,
de l'ordre de 3,5 Kio en tout : le test `directory_bytes_reported` de `core-L7` tranche. Il est tiré du catalogue des modules de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`
(`t3dd.modules.v1`, qui voyage avec l'outil `t3dd`) et écrit, comme donnée constante, dans
le fichier que `project.module.generate` produit pour le jeu ; la façade le passe au
registre (`RegistryBuilder::new`). Un module du moteur plus récent que l'annuaire du jeu
n'est pas reconnu : son domaine rend `unknown_command`, et `project.module.check` signale
l'annuaire périmé.

#### 3.2.2 La fenêtre des modules de l'éditeur (DEC-110) : ce que la surface lui donne

Le mainteneur veut une fenêtre de l'éditeur qui liste les modules, avec un interrupteur
chacun (DEC-110). La fenêtre elle-même est à `docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md` (P3b), à nos noms et dans le style
de l'éditeur web (DEC-081). Ce design s'assure que **chaque geste de la fenêtre est une
commande**, jouable aussi depuis un terminal, par MCP et par UTCP (règle n°3), et que rien
ne demande de recompiler le moteur :

| Ce que la fenêtre montre ou fait | Commande | Classe | Propriétaire |
|----------------------------------|----------|--------|--------------|
| la liste de tous les modules du moteur, et pour chacun : pris ou non par le projet, marque `only_in`, pris par défaut, requis par qui, hôtes, plateformes | `project.module.list` (`001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §9) | `observe` | outil `t3dd` (`t3dd_project`) |
| le détail d'un module (requis, fournis, domaines de commandes, conseils) | `project.module.describe {name}` (`001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §9) | `observe` | idem |
| l'interrupteur « pris dans le projet » | `project.module.add {name}` / `project.module.remove {name}` (`dry_run` pour montrer avant le clic ce qui viendra ou partira avec lui) | `persist` (le manifeste du jeu, copie gardée, §3.4.1) | idem |
| la marque « jusqu'en test » ou « développement seulement » (§3.2.3) | `project.module.add {name, only_in}` pour un module qu'on ajoute ; `project.module.set {name, only_in}` pour un module déjà pris (`001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §9 ; verbe `set` de §9.3) | `persist` | idem |
| l'interrupteur « allumé maintenant », quand un hôte tourne | `module.enable {name}` / `module.disable {name}` | `control` (`admin` en plus pour `link`) | `t3dd_module` (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`), dans l'hôte |
| les conseils (module inutile, module manquant) | `project.module.suggest` | `control` (lance `cargo`, §3.4) | outil `t3dd` |
| « à reconstruire » : le choix du projet n'est pas encore dans le jeu qui tourne | `project.module.check` ; sujet `project.module.changed` | `control` | outil `t3dd` |

Une case grisée lit la disponibilité de sa commande, avec la même raison que l'erreur
(§3.10) : par exemple « `link` ne se retire pas tant que `X` le requiert », ou « éteindre
`link` demande la portée `admin` ». Prendre ou retirer un module change le manifeste du jeu
et régénère sa liste (`001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.6) ; le **moteur** n'est pas recompilé, le **jeu** l'est
à son build suivant, et la fenêtre le dit. Allumer ou éteindre un module déjà présent prend
effet tout de suite, sans build.

**Comment l'éditeur atteint `project.*`.** Ces commandes sont de l'outil `t3dd`, et leur
logique (`t3dd_project`) n'entre dans aucun hôte (`001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.2). L'éditeur les **fédère**,
comme l'outil fédère `xtask` (§3.14) : il lit le catalogue de l'outil `t3dd` de la même
version, les inscrit à son registre comme commandes d'un fournisseur externe, et les exécute
dans un processus enfant `t3dd`, en travail de fond, jamais dans la frame. Elles passent
donc par la porte unique, l'enveloppe, le relevé et la parité comme toutes les autres. Ce
que l'éditeur en fait est à `docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md` (demande, §13).

#### 3.2.3 Préparer un jeu livré : sortie « test » ou sortie « production » (DEC-113)

Le mainteneur veut pouvoir retirer le pilotage d'un jeu « pour ne pas le charger pour
rien » : « soit on fait des tests, soit ça va en prod ». La préparation d'un jeu livré
propose donc **deux sorties**, et l'auteur choisit **à chaque préparation** :

| | Sortie « test » | Sortie « production » |
|--|-----------------|------------------------|
| modules marqués `test` (`link` par défaut) | présents | **retirés** : ni compilés ni liés (preuve : `project.module.check_presence`) |
| `link` | présent, **éteint au lancement** (profil d'hôte « jeu livré », `module.link.initial_state`), allumé seulement par `--link` ou son réglage, local seulement | absent ; un `--link` donné au lancement n'ouvre rien et l'écrit au journal (« module `link` absent de ce jeu ») |
| explications des commandes : `summary`, `details`, documentation des champs | **incluses** : le catalogue dit `texts: "present"` | **retirées** : le catalogue dit `texts: "absent"` |
| ce qui reste dans les deux | le registre (socle), les noms, les types, les bornes, les unités et les défauts, dont la validation a besoin (§3.3.1) ; le code de jeu et l'interface du jeu appellent leurs commandes | |
| poids ajouté au jeu | celui de `link` dans la forme retenue (B : +17 472 octets sur le témoin d'écho, `prep-commandes-compilation`, macOS), plus les textes ; le poids réel de `p1-simulation` dans les deux sorties se publie au rapport de P1 (§12), puis par `bench/build-application` en P7 | rien de `link` ni des textes |

**Le mécanisme est la marque de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`** (§3.2 de `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` : question 9, conseil suivi,
DEC-108, étendu par DEC-113). Ce design n'en ajoute pas un second ; il dit ce qu'il en tire :

- **La marque, module par module.** Un module pris porte `only_in` : `all` (présent
  partout), `test` (présent en développement et en sortie « test », absent en
  « production ») ou `development` (présent en développement seulement). **`link` est pris
  par défaut avec la marque `test`** (`001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.2) : le manifeste de `t3dd_link` porte la
  clé `default-only-in = "test"` (`001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.6), que `project.create` et
  `project.module.add` sans `only_in` appliquent. **Lecture de l'architecte, confirmée par
  le mainteneur (DEC-224, question A (a))** : « ajuster module par module » (DEC-113) veut dire
  changer la marque d'un module dans le projet, par `project.module.set {name, only_in}` ou
  par la fenêtre des modules (§3.2.2) ; ainsi `project.module.set {"name": "link", "only_in":
  "all"}` garde `link` jusque dans la sortie « production », sans les textes (ci-dessous).
  Aucune option par module n'est ajoutée à la préparation.
- **Deux options du jeu**, tenues par `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` : `t3dd-development`, active dans tout build
  de développement, et `t3dd-test`, qu'elle implique et que la sortie « test » active seule ;
  la sortie « production » n'active aucune des deux.
- **Les explications suivent `t3dd-test`.** L'option `t3dd-test` du jeu active l'option
  `descriptions` de `t3dd_reflect` (§3.3.1), comme `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` le propose (§3.2, « ce qui n'est
  pas un module ») ; `t3dd-development` l'implique. Un build de développement et une sortie
  « test » ont donc les textes ; une sortie « production » ne les a pas, même si l'auteur y
  garde `link` (marque `all`, selon la lecture ci-dessus, confirmée par DEC-224) : son catalogue est alors typé et borné, sans phrases, et
  l'outil `t3dd` retrouve les textes dans le catalogue de la même version (§3.3.1).
- **Le jeu se construit seul**, jamais à côté d'un outil qui activerait une option de
  développement (unification des options de Cargo, `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.2).
- **La preuve.** La marque de construction inscrite dans le binaire (`001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.6) porte
  les options de la préparation ; `project.module.check_presence {binary}` dit, sur un jeu
  préparé, quels modules sont présents, et donc si les textes y sont (`t3dd-test`). Le jeu
  lancé le dit aussi : `session.info` rend la sortie (`development`, `test`, `production`)
  et `command.get_catalog` le niveau des textes.
- Les options compilent sur macOS, Linux et Windows (DEC-099, DEC-117).

**Quelles commandes pilotent ce choix (règle n°3).**

| Action | Commande | Propriétaire |
|--------|----------|--------------|
| préparer un jeu livré et choisir sa sortie | la commande de préparation de `docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/025-jeu-livre-sommaire-et-validation.md` (P7) : argument `output` (`test` ou `production`) **sans défaut**, puisque l'auteur choisit à chaque fois ; `dry_run` (le plan dit les modules présents, les textes, et le poids publié de chacun). Son nom et sa classe sont à ce design-là, selon §9.3 | `docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/025-jeu-livre-sommaire-et-validation.md` (P7), exigence en §13 |
| poser ou changer la marque d'un module | `project.module.add {name, only_in}`, `project.module.set {name, only_in}` | `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` (`t3dd_project`) |
| lire les marques du projet | `project.module.list`, `project.module.describe` | `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` |
| vérifier un jeu préparé | `project.module.check_presence {binary}` | `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` |
| lire, depuis le jeu lancé, sa sortie et ses textes | `session.info`, `command.get_catalog` | ce design |

En P1, aucune commande ne prépare encore un jeu livré : `p1-simulation` est construit au
profil « jeu livré » avec `t3dd-test` seule, puis sans aucune option, pour éprouver ce que
feront les deux sorties (tests de §12, lot L8).

