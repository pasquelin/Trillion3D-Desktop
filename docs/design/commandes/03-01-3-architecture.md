# commandes — 3. Architecture … 3.4 Classes d'effet : le risque se déduit de ce que la commande peut toucher
Index : [commandes.md](../commandes.md)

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

- aucun serveur MCP ni HTTP dans un jeu ni dans le moteur ; `rmcp`, `hyper` et `clap`
  ne sont jamais liés à l'hôte ;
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
`docs/plan/P1-bancs-preparatoires/commandes.md`. Recommandation avant mesure : A, qui n'ajoutait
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
à l'ouverture, `link.socket_buffer_bytes` = 256 Kio ; M4, la classe du fil — défaut : `economy`
(`link.thread_class`). Aucun ne retient `commandes-L3` : changer d'option sera un changement de
valeur, ou pour M2 un lot de `t3dd_link` seul.

**Sous Windows** (conçu, non mesuré : aucune machine Windows), **les trois formes** prennent la
**socket de domaine Unix** par `uds_windows` dans le dossier de l'utilisateur, avec le jeton, et
gardent la **boucle locale TCP avec le jeton en repli** (§3.9.1, §3.17 ; T-PIL-9, DEC-154,
DEC-189) ; dans les deux cas, le pair n'est pas lu (pas d'`unsafe`) : conforme à EX-9, jeton
toujours exigé. Un tube nommé ne ferait pas mieux sans `unsafe` : sa sécurité par défaut ouvre la
lecture à tous (§3.9.1). Le banc `prep-commandes-socket-windows` dira si `uds_windows` tient les
mêmes budgets. Comment la prise de `uds_windows` s'inscrit à la boucle `Poll` de la forme B sous
Windows (la documentation de `mio` 1.2.5 sur docs.rs, lue le 2026-11-19, ne dit pas si ses types
`UnixStream` et `UnixListener` y existent) est `[à vérifier : commandes-L3]` ; à défaut, la boucle
TCP de repli s'y inscrit sans question.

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
https://man7.org/linux/man-pages/man7/socket.7.html, lue le 2026-11-19 ; sous Windows, que la prise de
`uds_windows` accepte ces options est `[à vérifier : commandes-L3]` ; à défaut, elle garde les
tampons du système, et le journal le dit) ; un refus du système est écrit au journal et
la connexion garde les tampons du système. La valeur 0 laisse ceux du système. La remesure de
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

### 3.2 Module au choix ou socle (DEC-101)

| Partie | Socle ou module | Actif par défaut dans un nouveau projet | Ce qu'elle coûte éteinte ou absente |
|--------|-----------------|------------------------------------------|-------------------------------------|
| `t3dd_command`, `t3dd_command_macros` | **socle**, toujours présent : c'est par là que l'interface, le code de jeu, les outils et les autres modules agissent ; chaque module y inscrit ses commandes | — (toujours là) | Sans aucune commande : une lecture atomique par frontière de frame ; le catalogue (données statiques du binaire, plus ses octets sérialisés, construits au démarrage) ; le journal et les anneaux d'événements ne sont alloués qu'au premier usage |
| `t3dd_link` (point d'entrée externe de l'hôte) | **module au choix**, identifiant `link`, hôtes `game`, `editor`, `server` ; il implémente le contrat de module de `core.md` : `declare` inscrit ses commandes `link.*`, `start` ouvre la socket et crée ses threads, `stop` les rend | **pris** par défaut, avec la marque `test` de `core.md` (DEC-113, §3.2.3) ; **allumé** au lancement d'un hôte de développement (éditeur, exemples, `--dev`) ; dans un jeu livré, **présent et éteint** au lancement en sortie « test », allumé seulement par une option de lancement explicite (`--link`) ou son réglage ; **retiré** en sortie « production » | Éteint : aucun thread, aucune socket, aucun fichier d'annonce, aucune mémoire hors du code. Absent : non lié (preuve par le contrôle de présence de `core.md`). Poids dans l'exécutable selon la forme retenue (§3.1.1) : forme B, **+17 472 octets** sur un exécutable témoin d'écho (mesuré par `prep-commandes-compilation`, machine de mesure, macOS) ; le poids réel du module, avec ses commandes, se relève sur `p1-simulation` avec et sans le module en P1, puis par `bench/build-application` en P7 |
| `t3dd_cli`, `t3dd_mcp`, `t3dd_utcp` | **outils**, ni socle ni module d'un jeu : ils vivent dans le programme `t3dd`, jamais dans un hôte | sans objet | sans objet : **un jeu livré n'embarque jamais le serveur MCP** |

Pourquoi `link` est pris par défaut, avec la marque `test` : un jeu doit
rester pilotable pendant son développement, et dans les versions livrées qui servent à ses
tests, sa CI et son assurance qualité (`AUT-F14` : le pilotage d'un produit livré ne doit
pas être impossible) ; éteint, il ne coûte rien. Mais le jeu qui part chez les joueurs n'a
pas à le porter « pour rien » : la sortie « production » le retire, avec les explications
des commandes. Tranché par le mainteneur (DEC-113, questions 2 et 6 du §13) ; le mécanisme
est en §3.2.3.

**Les commandes d'un module suivent son état.** Chaque commande appartient à un module
(ou au socle), par le **domaine** de son nom. Règle : le domaine d'une commande d'un
module **est le nom du module** (`sky.*` pour le module `sky`) ; un module peut posséder
d'autres domaines s'il les déclare dans ses métadonnées (clé `domains`, `core.md`) ; un
domaine appartient à un seul module ou au socle, vérifié au gel du registre et par
`project.module.check`. Les domaines du socle sont fixés en §9.3.

| État du module | Dans le registre et les trois surfaces | Ce que reçoit l'appelant |
|----------------|-----------------------------------------|--------------------------|
| absent du projet | **n'existe pas** : ni dans le registre, ni dans le terminal, ni dans MCP, ni dans le manuel UTCP | `module_absent` : « les commandes `gi.*` viennent du module `gi`, que ce projet ne prend pas ; ajoutez-le aux modules du projet (`project.module.add`) puis reconstruisez ». Le registre le sait sans lier le module : il ne garde que l'**annuaire des modules du moteur** (§3.2.1), pas leurs commandes |
| pris, éteint | existe, listé, avec son module et l'état `module_off` dans sa disponibilité | `module_off` : « le module `gi` est éteint ; `module.enable {"name":"gi"}` l'allume ». Exception déclarée par commande (`when_module_off = allow`) : une commande qui, module éteint, ne lit aucun état du module et n'agit pas : une lecture de sa seule configuration, ou une commande qui rend son propre refus, plus précis que celui de la porte (amendement 44 point 7). La porte ne dit « éteint » qu'une fois l'état du module retiré : celui qui baisse le drapeau (`Registry::set_module_on`) le fait après ce retrait |
| pris, allumé | existe, disponible selon ses autres conditions | le résultat |

Un nom inconnu dont le domaine n'appartient à aucun module reçoit `unknown_command`, avec
les noms proches. Allumer ou éteindre un module ne change pas le catalogue (ses commandes
existent dans les deux cas) : la liste MCP reste stable et se met en cache ; seul l'état de
disponibilité change, et les événements `module.started` et `module.stopped` le disent.

Les commandes des modules (`module.list`, `module.describe`, `module.enable`,
`module.disable`, `module.list_changes`) sont déclarées par `t3dd_module` (`core.md`) avec
ce mécanisme ; ce design en fixe la forme en §9.2.

**Le gel du registre et l'allumage pendant le jeu sont compatibles.** Au démarrage, la
façade fait passer **tous** les modules présents par leur étape `declare` (`core.md` §3.7),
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
`ModuleName` sont des formes de donnée de `t3dd_base` (`core.md` §3.6 et §4), si bien que
`t3dd_command` les reçoit sans dépendre de `t3dd_module`, qui dépend de lui. C'est le seul nom de
l'annuaire. Environ soixante-dix entrées (`core.md` §3.2) ; une cinquantaine d'octets par entrée,
de l'ordre de 3,5 Kio en tout : le test `directory_bytes_reported` de `core-L7` tranche. Il est tiré du catalogue des modules de `core.md`
(`t3dd.modules.v1`, qui voyage avec l'outil `t3dd`) et écrit, comme donnée constante, dans
le fichier que `project.module.generate` produit pour le jeu ; la façade le passe au
registre (`RegistryBuilder::new`). Un module du moteur plus récent que l'annuaire du jeu
n'est pas reconnu : son domaine rend `unknown_command`, et `project.module.check` signale
l'annuaire périmé.

#### 3.2.2 La fenêtre des modules de l'éditeur (DEC-110) : ce que la surface lui donne

Le mainteneur veut une fenêtre de l'éditeur qui liste les modules, avec un interrupteur
chacun (DEC-110). La fenêtre elle-même est à `editeur.md` (P3b), à nos noms et dans le style
de l'éditeur web (DEC-081). Ce design s'assure que **chaque geste de la fenêtre est une
commande**, jouable aussi depuis un terminal, par MCP et par UTCP (règle n°3), et que rien
ne demande de recompiler le moteur :

| Ce que la fenêtre montre ou fait | Commande | Classe | Propriétaire |
|----------------------------------|----------|--------|--------------|
| la liste de tous les modules du moteur, et pour chacun : pris ou non par le projet, marque `only_in`, pris par défaut, requis par qui, hôtes, plateformes | `project.module.list` (`core.md` §9) | `observe` | outil `t3dd` (`t3dd_project`) |
| le détail d'un module (requis, fournis, domaines de commandes, conseils) | `project.module.describe {name}` (`core.md` §9) | `observe` | idem |
| l'interrupteur « pris dans le projet » | `project.module.add {name}` / `project.module.remove {name}` (`dry_run` pour montrer avant le clic ce qui viendra ou partira avec lui) | `persist` (le manifeste du jeu, copie gardée, §3.4.1) | idem |
| la marque « jusqu'en test » ou « développement seulement » (§3.2.3) | `project.module.add {name, only_in}` pour un module qu'on ajoute ; `project.module.set {name, only_in}` pour un module déjà pris (`core.md` §9 ; verbe `set` de §9.3) | `persist` | idem |
| l'interrupteur « allumé maintenant », quand un hôte tourne | `module.enable {name}` / `module.disable {name}` | `control` (`admin` en plus pour `link`) | `t3dd_module` (`core.md`), dans l'hôte |
| les conseils (module inutile, module manquant) | `project.module.suggest` | `control` (lance `cargo`, §3.4) | outil `t3dd` |
| « à reconstruire » : le choix du projet n'est pas encore dans le jeu qui tourne | `project.module.check` ; sujet `project.module.changed` | `control` | outil `t3dd` |

Une case grisée lit la disponibilité de sa commande, avec la même raison que l'erreur
(§3.10) : par exemple « `link` ne se retire pas tant que `X` le requiert », ou « éteindre
`link` demande la portée `admin` ». Prendre ou retirer un module change le manifeste du jeu
et régénère sa liste (`core.md` §3.6) ; le **moteur** n'est pas recompilé, le **jeu** l'est
à son build suivant, et la fenêtre le dit. Allumer ou éteindre un module déjà présent prend
effet tout de suite, sans build.

**Comment l'éditeur atteint `project.*`.** Ces commandes sont de l'outil `t3dd`, et leur
logique (`t3dd_project`) n'entre dans aucun hôte (`core.md` §3.2). L'éditeur les **fédère**,
comme l'outil fédère `xtask` (§3.14) : il lit le catalogue de l'outil `t3dd` de la même
version, les inscrit à son registre comme commandes d'un fournisseur externe, et les exécute
dans un processus enfant `t3dd`, en travail de fond, jamais dans la frame. Elles passent
donc par la porte unique, l'enveloppe, le relevé et la parité comme toutes les autres. Ce
que l'éditeur en fait est à `editeur.md` (demande, §13).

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

**Le mécanisme est la marque de `core.md`** (§3.2 de `core.md` : question 9, conseil suivi,
DEC-108, étendu par DEC-113). Ce design n'en ajoute pas un second ; il dit ce qu'il en tire :

- **La marque, module par module.** Un module pris porte `only_in` : `all` (présent
  partout), `test` (présent en développement et en sortie « test », absent en
  « production ») ou `development` (présent en développement seulement). **`link` est pris
  par défaut avec la marque `test`** (`core.md` §3.2) : le manifeste de `t3dd_link` porte la
  clé `default-only-in = "test"` (`core.md` §3.6), que `project.create` et
  `project.module.add` sans `only_in` appliquent. **Lecture de l'architecte, confirmée par
  le mainteneur (DEC-224, question A (a))** : « ajuster module par module » (DEC-113) veut dire
  changer la marque d'un module dans le projet, par `project.module.set {name, only_in}` ou
  par la fenêtre des modules (§3.2.2) ; ainsi `project.module.set {"name": "link", "only_in":
  "all"}` garde `link` jusque dans la sortie « production », sans les textes (ci-dessous).
  Aucune option par module n'est ajoutée à la préparation.
- **Deux options du jeu**, tenues par `core.md` : `t3dd-development`, active dans tout build
  de développement, et `t3dd-test`, qu'elle implique et que la sortie « test » active seule ;
  la sortie « production » n'active aucune des deux.
- **Les explications suivent `t3dd-test`.** L'option `t3dd-test` du jeu active l'option
  `descriptions` de `t3dd_reflect` (§3.3.1), comme `core.md` le propose (§3.2, « ce qui n'est
  pas un module ») ; `t3dd-development` l'implique. Un build de développement et une sortie
  « test » ont donc les textes ; une sortie « production » ne les a pas, même si l'auteur y
  garde `link` (marque `all`, selon la lecture ci-dessus, confirmée par DEC-224) : son catalogue est alors typé et borné, sans phrases, et
  l'outil `t3dd` retrouve les textes dans le catalogue de la même version (§3.3.1).
- **Le jeu se construit seul**, jamais à côté d'un outil qui activerait une option de
  développement (unification des options de Cargo, `core.md` §3.2).
- **La preuve.** La marque de construction inscrite dans le binaire (`core.md` §3.6) porte
  les options de la préparation ; `project.module.check_presence {binary}` dit, sur un jeu
  préparé, quels modules sont présents, et donc si les textes y sont (`t3dd-test`). Le jeu
  lancé le dit aussi : `session.info` rend la sortie (`development`, `test`, `production`)
  et `command.get_catalog` le niveau des textes.
- Les options compilent sur macOS, Linux et Windows (DEC-099, DEC-117).

**Quelles commandes pilotent ce choix (règle n°3).**

| Action | Commande | Propriétaire |
|--------|----------|--------------|
| préparer un jeu livré et choisir sa sortie | la commande de préparation de `application-native.md` (P7) : argument `output` (`test` ou `production`) **sans défaut**, puisque l'auteur choisit à chaque fois ; `dry_run` (le plan dit les modules présents, les textes, et le poids publié de chacun). Son nom et sa classe sont à ce design-là, selon §9.3 | `application-native.md` (P7), exigence en §13 |
| poser ou changer la marque d'un module | `project.module.add {name, only_in}`, `project.module.set {name, only_in}` | `core.md` (`t3dd_project`) |
| lire les marques du projet | `project.module.list`, `project.module.describe` | `core.md` |
| vérifier un jeu préparé | `project.module.check_presence {binary}` | `core.md` |
| lire, depuis le jeu lancé, sa sortie et ses textes | `session.info`, `command.get_catalog` | ce design |

En P1, aucune commande ne prépare encore un jeu livré : `p1-simulation` est construit au
profil « jeu livré » avec `t3dd-test` seule, puis sans aucune option, pour éprouver ce que
feront les deux sorties (tests de §12, lot L8).

### 3.3 La déclaration d'une commande

Une commande est une fonction Rust annotée, dans le module de commandes d'une crate. La
macro en tire, **à la compilation**, une déclaration statique ; rien n'est construit par
réflexion à l'exécution, appel par appel.

| Champ de la déclaration | Rôle | Vérifié par |
|-------------------------|------|-------------|
| `name` | `domaine.verbe` ou `domaine.verbe_objet`, minuscules, chiffres et `_`, segments séparés par `.` ; 64 caractères au plus ; verbe d'une liste fermée (§9.3) | la macro (grammaire), le test `names_follow_grammar` (verbe), le registre (unicité) |
| `title` | libellé court pour l'interface (clé de texte traduisible, P3b) | test de parité |
| `summary` | une ligne, 100 caractères au plus (constante, §9.4), en anglais, écrite pour un agent | macro |
| `details` | ce que fait la commande, unités, ce qu'elle rend, effets de bord, quoi appeler ensuite | test (non vide, sans répéter `summary`) |
| `effect` | classe d'effet (§3.4) | le type du contexte que reçoit la fonction (§3.4) |
| `phase` | `immediate`, `frame_boundary` (défaut), `background` | macro |
| `scope` | `track` (défaut : agit sur le monde d'une piste) ou `global` (modules, réglages, moteur, point d'entrée : accepté à la frontière de la piste principale, exécuté dans le lot de service, §3.15) ; seules les commandes `track` peuvent être envoyées par un système (§4) | macro ; test de parité |
| `args`, `result` | types Rust, décrits par la réflexion du moteur ; schémas JSON 2020-12 dérivés | §3.3.1 |
| `examples` | au moins un appel d'exemple, avec son résultat attendu quand il est déterministe | test : chaque exemple se valide contre le schéma et s'exécute dans l'hôte de test |
| `errors` | liste fermée des codes que la commande peut rendre, en plus des codes généraux | test `every_outcome_has_declared_code` ; assertion dans les builds de test |
| `undo` | `none`, `step` (un pas par appel), `recoverable` (corbeille, copie) | cohérence avec `effect` (test) |
| `destructive` | vrai si la commande peut retirer ou remplacer quelque chose qui existe (amendement 43, point 60 (a)) : admis sur toute classe sauf `observe`, toujours vrai pour `destroy` ; donne `destructiveHint` | `check_decl` ; essai `unmarked_commands_replace_nothing` |
| `way_back` | **le retour d'une commande destructrice**, exigé dès qu'elle l'est (amendement 43, point 69, DEC-270) : `step` (un pas, `history.undo`) ; `undone_by = "<commande>"` (la commande qui remet ce qui a été retiré ou remplacé, ses arguments rendus par le résultat, champ `way_back` de l'enveloppe) ; `undone_by = result` (le résultat nomme la commande, par exemple un travail coupé que relance la commande qui l'a lancé) ; ou `no_way_back(reason = "…", loses_work?)`, **la marque « ne se défait pas »** de DEC-270, que l'essai à blanc, le résultat, `command.describe` et la description MCP affichent ; `loses_work` : elle fait perdre le travail d'une personne, et attend d'abord l'accord d'une personne (§3.9.2) | `check_decl` (une commande destructrice sans retour ni marque est refusée au gel ; `undone_by` doit nommer une commande du catalogue) ; l'aller-retour `destroy_with_way_back_round_trips` ; `no_way_back_is_shown_before_and_after` |
| `requires` | capacités de l'hôte (`gpu`, `window`, `editor`, `document_open`…) | §3.13 |
| `when_module_off` | `refuse` (défaut) ou `allow` | §3.2 |
| `admin` | vrai si la commande touche le pilotage lui-même (allumer ou éteindre un transport, changer les portées d'une connexion en cours) : la portée `admin` est exigée en plus de la classe | §3.9.2 ; test de parité |
| `idempotent` | vrai si rappeler avec les mêmes arguments ne change rien de plus | test : appel double dans l'hôte de test |
| `connection_state` | (amendement 79 point 1) vrai pour une commande `observe` qui ouvre ou ferme un état de sa propre connexion (un abonnement), rien du jeu ni du projet : sa classe reste `observe`, mais elle n'est pas en lecture seule (`readOnlyHint: false`) et n'est idempotente que déclarée `idempotent` ; admis sur `observe` seule ; publié dans le catalogue | la macro et `check_decl` ; tests `the_marks_of_what_a_command_does_stand_in_their_class`, `the_hints_of_a_subscription_say_what_it_does`, `parity_mcp_schemas` |
| `alloc_free` | vrai si le gestionnaire et son résultat n'allouent rien sur la frame | test `boundary_allocates_nothing` (§6) |
| `play` | `none` (défaut : une commande d'outil, d'éditeur ou du moteur) ou `input` : une **action de jeu** (DEC-132, DEC-136), estampillée par la porte, rejouable, et la seule sorte qu'une origine distante pourra envoyer (§3.16). Une commande `input` est `scope = track`, `control`, `frame_boundary`, `alloc_free`, `undo = none`, ses arguments sont `Copy` et tiennent dans `PLAY_ARGS_MAX_BYTES` (§9.4, constantes) ; elle peut déclarer son quota (`rate = <n> per second`), sinon le quota par joueur de §9.4 vaut | la macro (chaque contrainte, avec un message qui nomme la règle) ; test `play_inputs_follow_their_rules` |
| `since`, `deprecated` | niveau d'API d'apparition ; remplaçant et échéance | §3.5.3 |

Esquisse d'usage (signatures seulement) :

```rust
#[command_set(module = "frame")]
mod commands {
    /// Advance the simulation by `steps` fixed steps, then stay paused.
    #[command(name = "frame.step", effect = control, errors(frame.not_paused),
              example(args = r#"{"steps": 1}"#))]
    fn step(args: StepArgs, ctx: &mut ControlCtx<'_>) -> Result<StepDone, CommandError>;

    #[plan] // required for every effect except `observe`
    fn step_plan(args: &StepArgs, ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError>;
}

#[command_args]
pub struct StepArgs {
    /// Number of fixed steps to run.
    #[range(1..=100_000)]
    pub steps: u32,
}
```

`#[command_set]` rassemble les commandes d'un module Rust en une liste statique
(`commands::SET`) ; la crate l'expose, la façade de `core.md` l'inscrit **si le module de
moteur est présent**. Aucune collecte par sections de l'éditeur de liens ni par
constructeur avant `main` (§11) : l'inscription est un appel explicite, dans l'ordre de
démarrage tiré du graphe des modules présents.

#### 3.3.1 Une seule description, un seul lecteur : la réflexion pilote `serde_json`

`#[command_args]` et `#[command_result]` n'ajoutent au type **qu'une** dérivation : celle de
la réflexion de `t3dd_reflect` (`ecs.md` §3.14). Aucune dérivation `serde` sur nos types.
Les attributs de la réflexion (`range`, `length`, `pattern`, `unit`, `default`, `rename`,
documentation des champs) sont la seule source des noms et des bornes, pour :

- le **schéma JSON 2020-12**, écrit par un seul rédacteur dans `t3dd_command`, qui lit les
  descripteurs statiques (`TypeDesc`, `FieldDesc`) ; construit une fois au gel, mis en
  cache avec le catalogue ; il accepte les mots-clés d'annotation `x-t3dd-*` que
  `reglages.md` déclare pour ses réglages ;
- la **lecture** des arguments : `serde_json` reste le lecteur (éprouvé, rapide), piloté
  par la réflexion. Le lecteur de valeurs est **`ReflectReader`** de `t3dd_reflect`, un lecteur
  à événements **sans `serde`**, le seul du moteur (`ecs.md` §3.14) : `t3dd_settings` (TOML par
  `toml_edit`, JSON du joueur par notre lecteur) et `t3dd_scene` (TOML par `toml_parser`) lui
  passent leurs événements directement, sans `serde` (`reglages.md` §3.11, `scene.md` §3.4).
  La graine de lecture et l'écrivain `serde` (`ReflectSeed`, `ValueToSerde`) sont **les
  adaptateurs `serde` des seules commandes** : écrits une fois dans `t3dd_reflect`, derrière son
  option `serde` (sans aucune dérivation), ils traduisent le visiteur de `serde_json` en
  événements pour `ReflectReader` et le parcours de la réflexion en `Serialize` ; seul
  `t3dd_command` active cette option et les branche sur `serde_json`. Pour
  « une valeur réfléchie d'un type donné », le lecteur parcourt les champs du
  descripteur, refuse un champ inconnu (avec les noms proches), écrit chaque champ par
  `field_mut` (rang, conversion vérifiée), **vérifie les bornes au moment où il lit la
  valeur**, et tient un ensemble de bits des champs vus pour refuser un champ requis
  absent. Une valeur non convertible est refusée, jamais convertie en zéro (`AUT-F21`) ;
- l'**écriture** des résultats : le même `Serialize` réfléchi, sur le thread du point
  d'entrée.

Ce que cela change, par rapport au premier brouillon (dérivation `serde` à côté) :

| | Effet |
|--|-------|
| schémas | aucun changement : ils venaient déjà de la réflexion |
| validation | elle n'est plus générée par une macro à part : elle a lieu pendant la lecture, une seule passe, avec le chemin exact du champ (`/spawn/count`) et la plage admise ; le test `validator_agrees_with_schema` (validateur JSON Schema indépendant, `jsonschema`, test seulement) reste et compare son verdict à celui du lecteur |
| messages d'erreur | même enveloppe ; les erreurs de syntaxe JSON gardent la ligne et la colonne de `serde_json`, les erreurs de forme et de bornes donnent le chemin du champ |
| un type d'argument | doit offrir une valeur de départ, `TypeDesc::default_value` (`ecs.md` §3.14), dans laquelle le lecteur écrit ; un type d'argument qui n'en a pas est **refusé à l'enregistrement de la commande**, avec le champ fautif, avant tout démarrage, et `#[command_args]` le vérifie déjà à la compilation |
| latence | une lecture par la réflexion fait, par champ, un appel par rang et une conversion vérifiée au lieu du code en ligne d'une dérivation : plus lente, sur le thread du point d'entrée seulement, jamais dans la frame. Budget proposé : ≤ 20 µs pour 1 Kio d'arguments et ≤ 2 µs de plus que le témoin `serde` dérivé pour un argument de 5 champs `[à mesurer : banc annoncé bench/commandes-latence, partie « lecture »]` — c'est du code du moteur (la réflexion), donc un banc annoncé, pas préparatoire |
| compilation | une dérivation de moins par type (`bench/macros-expansion` d'`ecs.md` le lit) |

C'est la forme tranchée au tour d'accord final (point 6) et accordée avec `ecs.md` §3.14 :
la valeur de départ (`TypeDesc::default_value`) et `field_mut` par rang sont donnés par la
réflexion pour tout type d'argument.

**Les nombres de 64 bits** (seconde passe, T-PIL-8, `etude-p1-commandes-reglages-scene.md` R5). JSON
ne garde un entier exact que jusqu'à 2⁵³ dans la plupart des clients ; une graine de partie, une
identité réseau, un nombre d'octets passent au-delà et changeraient en silence. Règle du rédacteur
de schémas, la même pour les trois surfaces et sans attribut à écrire : un champ entier de 64 bits
**dont la plage déclarée tient dans ±2⁵³** (`range` de la réflexion) est un nombre JSON ; tout autre
champ entier de 64 bits (sans plage, ou d'une plage plus large) est **toujours** un texte décimal
(`{"type": "string", "pattern": "^-?[0-9]{1,20}$", "x-t3dd-int": "u64"}`), en entrée comme en
sortie : son type ne change pas selon sa valeur. En entrée, un tel champ accepte aussi un nombre
JSON s'il est exact (au plus 2⁵³), pour la commodité d'un appel à la main. Le terminal suit la même
règle ; le manuel UTCP et le catalogue OpenAPI aussi (ils sortent du même rédacteur). Test
`u64_roundtrip_on_all_surfaces` (L1 pour le rédacteur et la lecture ; L8 sur les trois surfaces de
`p1-simulation`) : 2⁶⁴ − 1, 2⁵³ + 1 et une graine tirée font l'aller-retour à l'identique.

**Le niveau « textes » d'un jeu livré.** Les explications suivent la sortie de la
préparation (DEC-113, §3.2.3) : **incluses** en sortie « test », **retirées** en sortie
« production », avec `link`. Sans la feature `descriptions` de `t3dd_reflect` (option
`t3dd-test` du jeu absente), les schémas gardent noms, types, bornes, unités et valeurs
par défaut — la validation en a besoin — mais **pas** les phrases de documentation des
champs ; `summary` et `details` des commandes suivent le même niveau. Le catalogue le dit
(`texts: "absent"`). Un jeu qui garde `link` sans textes n'arrive que si l'auteur l'a
voulu : `link` gardé en « production » par la marque `only_in = all`. Ce que voit alors un agent : des commandes et des champs bien typés et bornés,
sans explication. L'outil `t3dd` comble le manque s'il a le catalogue **avec textes** de la
même version du moteur (fichier `t3dd.catalog.v1` produit au build, reconnu par
l'empreinte du catalogue sans textes) ; sinon l'agent voit le catalogue nu.

Pourquoi pas `schemars` dans les crates du moteur : une seule réflexion sert la scène,
l'éditeur, les réglages et les commandes (D5) ; un type d'argument porte une seule
dérivation de description ; les bornes et les unités des réglages et des commandes ont la
même source. `schemars` reste dans l'arbre par `rmcp`, dans l'outil `t3dd` seulement. C'est
un écart à la stack (§10, §13). Règle, lue avec DEC-130 : **tout surcoût de compilation au-delà
du bruit** (DEC-103), au build à froid ou à l'incrémental d'une crate de 50 types, justifie aussi
l'écart par la compilation ; dans le bruit, l'écart n'est justifié que par l'unicité de la
réflexion. (La première écriture demandait au moins 1,0 s à froid ou 10 % à l'incrémental ;
DEC-130 retire ces seuils.) **Mesuré** (`prep-commandes-compilation`, règle (a),
`bench/resultats/P1/prep-commandes-compilation.json`, commit `4979a19`, 2026-11-18, profil `dev`,
médianes de 5 essais, machine de mesure pas au repos) : sur la crate de 50 types, `schemars` ajoute
**3,33 s au build à froid** (10,30 s contre 6,97 s) et **35 % au build incrémental** (0,410 s
contre 0,303 s), au-delà du bruit dans les deux cas ; sur les feuilles vides, l'écart est dans le
bruit. **L'écart est donc justifié aussi par la compilation** (`justified_by_the_build_too`).

### 3.4 Classes d'effet : le risque se déduit de ce que la commande peut toucher

Trillion3D déclare un risque par jugement, sans contrôle, et l'étude relève des
incohérences (§1.3 de l'étude). Ici, la classe d'effet **détermine le type du contexte**
que reçoit la fonction : une commande ne peut pas faire plus que sa classe, le compilateur
le refuse.

| Classe | Sens | Contexte reçu | Annulation | Indices MCP posés |
|--------|------|---------------|------------|-------------------|
| `observe` | ne change rien | `&ObserveCtx` : lecture seule | sans objet | `readOnlyHint: true`, `idempotentHint: true`, `destructiveHint: false`, `openWorldHint: false` ; une commande `observe` marquée `connection_state` : `readOnlyHint: false`, `idempotentHint` seulement déclarée `idempotent` (amendement 79 point 1) |
| `control` | change un état de session qui ne s'enregistre pas : pause, pas, sélection, vue, niveau de journal, monde vivant en jeu | `&mut ControlCtx` | aucune : une autre commande le défait ou le refait à l'identique, nommée dans la colonne « Destructrice ? » du design (amendement 43, point 60 (b)) | `readOnlyHint: false`, `destructiveHint` selon la déclaration `destructive` (amendement 43, point 62), `idempotentHint` selon la déclaration, `openWorldHint: false` |
| `edit` | change un document ouvert | `&mut EditCtx` : porte la portée du pas (§3.8) | un pas par appel | idem `control` : `destructiveHint: true` pour une édition déclarée `destructive`, qui peut retirer ou remplacer ce qui existe |
| `persist` | écrit hors du processus (fichiers du projet), récupérable | `&mut PersistCtx` : seul contexte qui porte le jeton d'écriture de fichiers ; `replace_files`, `remove_files`, `keep_copies` (une copie d'origine `discarded` de ce qu'elle abandonne, amendement 43 point 68) ; ses lectures, jamais un effacement brut (point 71) | `recoverable` : corbeille ou copie | idem `control` : `destructiveHint: true` pour une écriture déclarée `destructive`, qui peut remplacer ou retirer un fichier qui existe |
| `destroy` | retire ou remplace en bloc ce qu'une personne a fait ou gardé (changements non enregistrés abandonnés, contenu remplacé, rapports retirés), **en gardant de quoi revenir**, ou ce qui ne se défait pas par nature, sous la marque de DEC-270 (amendement 43, points 60, 61, 67 à 69) | sans travail de fond, `&mut DestroyCtx` : le monde vivant de la piste, les lectures de fichiers, un fichier retiré par `remove_files` (copie gardée) ; aucun pas, aucun effacement brut. **Avec un travail de fond** (relire, copier, appliquer en tranches) : `Entry::Background { effect: Destroy }`, son travail reçoit `&mut JobCtx` (`keep_copies`, `remove_files`), sa fin à la frontière `&mut EditCtx` (`record_step`, `again`) (point 68) | `step` (`history.undo`, `history.redo`), ou `recoverable` avec `undone_by` (la copie, et la commande qui la remet), ou la marque `no_way_back` | `destructiveHint: true` |
| `external` | sort de la machine ou coûte (réseau, compte) ; aucune en P1 | `&mut ExternalCtx` | aucune ; une commande `external` déclarée `destructive` porte la marque `no_way_back` (point 69) | `openWorldHint: true`, `destructiveHint` selon la déclaration |

Tous les indices MCP sont posés explicitement (la spécification MCP prend `destructiveHint`
et `openWorldHint` vrais par défaut). Le jeton d'écriture de fichiers est un type que seuls
`PersistCtx`, `DestroyCtx` et le `JobCtx` d'une commande marquée destructrice fournissent, et
aucun contexte n'efface sans copie : `files()` ne rend plus que des lectures (amendement 43,
points 61 (e) et 71) ; dès P1,
une commande n'écrit un fichier que par `PersistCtx::replace_files` (§3.4.1), que la façade
d'entrées-sorties de P4 reprendra. Le test `effect_matches_reach` exécute chaque
commande `observe` dans l'hôte de test et vérifie que les empreintes du monde, des
documents et des réglages n'ont pas bougé.

**Le dossier de build n'est pas un fichier du projet.** Une commande qui lance `cargo`
(`dev.check.run`, `dev.crate_graph.check`, `dev.build_time.measure`, `project.module.check`,
`project.module.check_presence`, `project.module.suggest`) peut écrire le fichier de verrou
et des produits régénérables dans le dossier de build : elle est `control`, jamais
`observe` (elle change quelque chose) ni `persist` (rien du projet n'est perdu). Une
commande qui écrit un fichier qu'on garde (les résultats d'un banc, un manuel, un script)
est `persist`.

#### 3.4.1 Ce que garantissent `persist` et `destroy`, dès P1

**`persist` : une écriture en lot, durable selon une politique, une copie gardée, toujours.**
Une commande n'écrit des fichiers que par `PersistCtx::replace_files(files)` de
`t3dd_command` ; `PersistCtx::replace_file(path, bytes)` en est le cas à un fichier. Six
temps, sur une tâche déclarée bloquante, jamais dans la frame. « Synchroniser » veut dire,
ici et plus bas, avec `full` ; avec `none`, rien ne l'est.

1. **temporaires** : chaque fichier s'écrit sous `.<nom>.<n>.t3dd-writing` dans son propre
   dossier (`n` : un numéro tiré pour le lot), son empreinte (`ContentHash`) calculée en
   l'écrivant ; l'écrivain tient un **verrou exclusif** sur chaque temporaire jusqu'à la fin
   du lot (`File::try_lock` de la bibliothèque standard, stable dans la toolchain du dépôt
   1.99.1 : essayé le 2026-11-17, un second `try_lock` sur le même fichier échoue) ; puis
   les temporaires sont synchronisés selon `persist.sync` (ci-dessous) ;
2. **copies gardées** : pour chaque fichier qui existe, sa version actuelle entre dans la
   **réserve de copies** — par un **lien dur** quand la réserve est sur le même système de
   fichiers et que celui-ci les admet (aucun octet copié, même pour un gros fichier : l'ancien
   contenu reste sous le lien quand le renommage remplacera le nom), par une copie sinon, la
   copie étant synchronisée ; jamais zéro copie gardée ;
3. **fiche de reprise** : dans le sous-dossier `pending/` de la réserve, un fichier par lot :
   pour chaque fichier, son chemin, son temporaire, sa copie gardée, l'empreinte de
   l'ancienne version (ou « absent ») et celle de la nouvelle, et si les temporaires ont été
   synchronisés ; la fiche est synchronisée à son tour ;
4. **dossiers, avant le premier renommage** (macOS, Linux) : les dossiers des temporaires, la
   réserve et `pending/` sont synchronisés. La page `fsync(2)` de Linux le demande : l'entrée
   de dossier d'un fichier neuf n'est durable qu'après un `fsync` du dossier. Sans cela, une
   coupure pourrait laisser des renommages faits et la fiche ou une copie gardée disparues ;
5. **renommages**, fichier par fichier : le temporaire est renommé sur le nom ; puis les
   dossiers d'arrivée sont synchronisés (macOS, Linux) ;
6. **fin** : la fiche de reprise est retirée ; seulement alors l'écriture est réussie et la
   commande répond.

La réserve de copies et les fiches de reprise vivent dans un dossier de données de l'utilisateur, jamais dans un cache : `$XDG_DATA_HOME` sous Linux, `~/Library/Application Support` sous macOS, `%LOCALAPPDATA%` sous Windows, puis `t3dd/backup` (réglage `persist.backup_dir`). Le choix d'un dossier de données, et non d'un cache, est
voulu : ce qui rend `persist` récupérable ne doit pas disparaître sous un nettoyeur. La
spécification « XDG Base Directory » 0.8 réserve `$XDG_CACHE_HOME` aux « données non
essentielles » et `$XDG_DATA_HOME` (défaut `$HOME/.local/share`) aux « fichiers de données »
de l'utilisateur ; le guide d'Apple (« File System Programming Guide », table A-1,
https://developer.apple.com/library/archive/documentation/FileManagement/Conceptual/FileSystemProgrammingGuide/MacOSXDirectories/MacOSXDirectories.html)
dit de `Caches` que les applications ne doivent « jamais compter sur l'existence » de ses
fichiers, et d'`Application Support` qu'il contient les fichiers que l'application crée et
gère pour l'utilisateur ; sous Windows, `%LOCALAPPDATA%` est `FOLDERID_LocalAppData`
(défaut `%USERPROFILE%\AppData\Local`, page « KNOWNFOLDERID » de Microsoft Learn), et
qu'aucun nettoyage du système ne le vide est `[à vérifier]`. La réserve garde
`persist.backups_kept` versions par chemin, au moins une. Le résultat nomme les copies
gardées ; `backup.list {path?}` les liste, `backup.restore {path, copy?}` remet une copie
(elle-même `persist` : la version qu'elle remplace est gardée à son tour).

**Ce qui est promis après une coupure** — de courant, ou un arrêt du système ; un arrêt du
seul processus laisse toujours l'ancienne ou la nouvelle version complète, le cache du
système survivant. Ce que fait chaque appel de synchronisation sur chaque système est établi
et sourcé dans `scene.md` (`67355ac`, §3.13 : `File::sync_all` fait `F_FULLFSYNC` sur une
plateforme Apple, page `fcntl(2)` ; `fsync` et l'entrée de dossier sous Linux, page `fsync(2)` ;
`FlushFileBuffers` et `MoveFileExW` sans `MOVEFILE_WRITE_THROUGH` sous Windows) ; ce design
ne fait que s'en servir :

| `persist.sync` | Ce qui est fait | macOS (APFS) | Linux | Windows |
|----------------|-----------------|--------------|-------|---------|
| `full` | `sync_all` sur chaque temporaire, chaque copie faite par copie, la fiche ; puis, avant le premier renommage, `sync_all` des dossiers des temporaires, de la réserve et de `pending/` ; après les renommages, des dossiers d'arrivée | chaque fichier est l'ancienne ou la nouvelle version, complète ; une écriture coupée se **termine** ou **revient** (reprise, ci-dessous) ; que `sync_all` d'un dossier rende ses entrées durables sous APFS, et donc la fiche, les copies et les renommages après une coupure : `[à vérifier : documentation d'Apple]` | les mêmes : la fiche, les copies gardées et les temporaires sont durables, entrées de dossier comprises, avant le premier renommage, et les renommages le sont quand la commande répond (`fsync` du fichier puis du dossier, `fsync(2)`) | chaque fichier est l'ancienne ou la nouvelle version `[à vérifier : remplacement atomique de MoveFileExW, documentation de Microsoft]` ; aucune synchronisation de dossier n'existe : les entrées de la fiche et des copies ne sont pas promises durables, donc ni la reprise après une coupure ni la durabilité des renommages ne sont promises ; après un arrêt du processus seul, la reprise vaut |
| `none` | aucune synchronisation, ni de fichier ni de dossier | Avec `none`, après un arrêt du processus seul, une écriture coupée se termine ou revient ; après une coupure de courant ou un arrêt du système, rien n'est promis, ni le contenu ni la détection : si la fiche de reprise a survécu, l'écriture coupée est signalée, et ramenée à la version gardée si celle-ci est intacte. Réservé aux essais et aux bancs | idem | idem |

**Le défaut est `full`, mesuré** (banc préparatoire `prep-scene-formats`, question **Q-SC6**,
règle 6 de `docs/plan/P1-bancs-preparatoires/scene.md` ; `bench/resultats/P1/prep-scene-formats.json`,
commit `6515a8d`, DEC-124, machine de mesure au repos) : 16 fichiers de 1 Mio s'écrivent
avec `full` en **77,2 ms** (médiane de 11 ; écart interquartile 6,6 ms ; p95 82,3 ms), sous le
seuil de 200 ms. La règle retient donc `full`, et **`rustix` n'entre pas** dans les
dépendances (§10). La mesure publiait aussi, pour mémoire, un `fsync` simple par fichier puis
une seule vidange (12,1 ms, six fois plus rapide) : sans `rustix`, aucune interface sûre ne
l'offre sur une plateforme Apple, où `sync_all` et `sync_data` font tous deux `F_FULLFSYNC` ;
cette valeur (`once`) quitte donc le réglage (§11). Pour une grosse scène, 256 fichiers de
1 Mio prennent 1,29 s avec `full`, en tâche de fond, jamais dans la frame.

**Ce que coûte la synchronisation des dossiers**, mesurée par le même banc (`full` avec et
sans `sync_all` du dossier, médianes) : **dans le bruit** pour 16 fichiers (1 Mio : 80,0 contre
77,2 ms ; 64 Kio : 74,0 contre 72,3 ms) et pour 256 fichiers (1 292,8 contre 1 291,7 ms ;
1 233,1 contre 1 233,3 ms) ; **+4,9 ms pour un seul fichier** (1 Mio : 9,9 contre 5,1 ms ;
64 Kio : 9,9 contre 5,1 ms). Elle est faite avec `full`, sous macOS et Linux. Linux et Windows
sont **conçus sans être mesurés**.

**La reprise d'une écriture coupée.** Au premier usage du mécanisme dans un processus, le
dossier `pending/` est listé une fois. Une fiche qui y reste est une écriture coupée ; elle
est traitée **à la prochaine écriture** d'un de ses fichiers par le mécanisme, ou par
`persist.pending.resume`, jamais en lisant. Pour chaque fichier de la fiche, la reprise
regarde d'abord **le fichier d'arrivée** : s'il porte l'empreinte nouvelle, il est **déjà
renommé** ; s'il porte encore l'empreinte ancienne (ou s'il est absent alors que la fiche dit
« absent »), il **n'est pas renommé** et n'a jamais quitté sa version précédente. Seul un
fichier déjà renommé a besoin de sa copie gardée pour revenir ; seul un fichier pas encore
renommé a besoin de son temporaire pour se terminer :

| Ce que la fiche et le disque disent | Ce qui est fait | Comment c'est dit |
|-------------------------------------|-----------------|-------------------|
| temporaires synchronisés (`full`), et chaque fichier pas encore renommé a son temporaire, présent avec l'empreinte nouvelle | l'écriture est **terminée** : pour chaque fichier pas encore renommé, sa copie gardée est faite d'abord si elle manque (elle est prise sur le fichier d'arrivée, intact), puis le renommage ; synchronisation des dossiers ; fiche retirée. Les copies des fichiers déjà renommés ne sont pas lues | sujet `persist.write_resumed {batch, files, outcome: "completed"}` ; avertissement `persist.write_interrupted` dans l'enveloppe de la commande qui l'a déclenchée |
| un fichier pas encore renommé dont le temporaire est absent ou abîmé, ou temporaires non synchronisés (`none`) ; et chaque fichier **déjà renommé** a sa copie gardée, présente avec l'empreinte ancienne | l'écriture **revient** : chaque fichier déjà renommé reprend sa version précédente depuis sa copie (un fichier que la fiche dit « absent » avant le lot est retiré) ; un fichier pas encore renommé est déjà revenu, et sa copie, présente ou non, ne sert pas ; les temporaires restants et la fiche sont retirés. C'est le cas d'une coupure entre les temps 3 et 4 : fiche présente, un temporaire et une copie disparus, aucun renommage ; tout revient, rien n'est abîmé | `persist.write_resumed {…, outcome: "rolled_back"}` ; même avertissement |
| un fichier qui n'a ni l'empreinte ancienne ni la nouvelle (changé par un autre outil depuis, ou abîmé par une coupure avec `none`) ; ou un fichier **déjà renommé** dont la copie gardée est **absente** ou **abîmée**, quand l'écriture ne peut pas se terminer | rien n'est touché ; la fiche reste | code `persist.write_torn` : la commande échoue, avec `backup.restore` et `persist.pending.resume {batch, accept: true}` (garder le disque tel qu'il est, explicitement) dans `hint_command` |

**Lire n'écrit rien.** Un lecteur qui passe par le mécanisme (`persist::pending_write(path)`,
une lecture du dossier `pending/`) apprend qu'une écriture coupée concerne son fichier, et
quoi lire ; il le **signale** et ne réécrit rien. Ainsi l'ouverture d'un document reste une
lecture (`scene.md` dit ce que la scène en montre).

**Temporaires orphelins.** Un temporaire qu'aucune fiche ne cite (coupure avant la fin du
temps 3 : les anciennes versions sont intactes) est retiré par la prochaine écriture du même
fichier, **seulement si son verrou se prend** : un temporaire verrouillé appartient à une
écriture en cours, peut-être d'un autre processus, et reste. Le système rend le verrou à la
mort du processus, sans rien laisser. `persist.pending.list` les liste, avec les fiches.

**Plusieurs fichiers.** Un lot n'est pas atomique sur le disque : une coupure pendant le temps
5 laisse des fichiers nouveaux et des anciens, et c'est la fiche qui permet de terminer ou de
revenir. Deux processus qui écrivent le même fichier en même temps ne sont pas protégés l'un
de l'autre (la dernière écriture gagne, l'autre version est dans la réserve).

C'est **le seul mécanisme d'écriture de fichier et de copie de secours du moteur** (DEC-072) :
`reglages.md` et `scene.md` passent par lui, avec ces réglages et ces commandes communs, et ne
gardent que ce qui leur est propre (ce que déclenche la remise d'un fichier de réglages ; pour
la scène, qui enregistre un document en tranches comme un seul lot de `replace_files` et n'a
plus de fiche à elle (`scene.md` `cc0070f`), ce que l'ouverture montre d'une écriture coupée et
la remise d'une copie dans un document ouvert, `scene.reload {backup}`). L'outil `t3dd` lie `t3dd_command` : ses écritures
(`utcp.export_manual`, `project.module.generate`, `session.export_script` avec `path`)
suivent la même règle.

Tests, par injection de faute (un point d'échec dans l'écrivain, compilé pour les seuls tests
de la crate) : `persist_keeps_backup` ; `persist_cut_before_first_rename_keeps_old` (anciennes
versions intactes, reprise : retour, temporaires retirés) ;
`persist_cut_between_renames_completes` (`full` : l'écriture est terminée à la reprise) ;
`persist_cut_between_renames_unsynced_rolls_back` (`none`, arrêt du processus seul : retour aux versions gardées) ;
`persist_cut_after_last_rename_closes_record` (fiche retirée, rien d'autre) ;
`persist_cut_between_record_and_folders_rolls_back` (coupure entre les temps 3 et 4 : fiche
présente, un temporaire et une copie gardée absents, aucun renommage ; la reprise retire la
fiche et les temporaires restants, aucun `persist.write_torn`) ;
`persist_renamed_without_copy_is_torn` (un fichier déjà renommé sans copie intacte et un
temporaire manquant : `persist.write_torn`, rien n'est touché) ;
`persist_orphan_temp_removed` (retiré seulement si son verrou se prend ; un temporaire verrouillé reste) ;
`persist_read_reports_without_writing` (une lecture signale et n'écrit rien) ;
`persist_torn_file_untouched`.

**`destroy` : une transaction qui dit comment on revient** (amendement 43, points 60 à 66 :
PIL-9 fait foi). Une commande `destroy` suit le chemin de toutes : essai à blanc (son plan dit
ce qui sera retiré, avec les tailles), confirmation d'une personne par défaut sur toute
surface d'agent (§3.9.2), clé de requête contre un double effet, entrée au relevé. **Tout ou
rien** : ce qu'elle change est validé en entier avant la première tranche, ce qu'elle touche
est tenu de son acceptation à sa fin par le module qui le possède (aucune autre commande ne voit
un état partiel ; amendement 43 point 68 (d)), et l'application va au bout. **Deux formes, celles
que le registre a déjà** (point 68) : sans travail de fond, une `Entry::Destroy` s'applique en une
fois (à la frontière de sa piste avec le monde vivant, ou seule dans un travail pour retirer des
fichiers) ; avec un travail de fond (relire un fichier, garder une copie, appliquer en tranches),
c'est un `Entry::Background { effect: Destroy }` avec `applied_at_boundary` (§3.7.1) : son travail
reçoit un `JobCtx` (`keep_copies`, `remove_files`), sa fin à la frontière un `EditCtx`
(`record_step`, et `again()` pour les tranches, comme une édition longue). **Elle dit son
retour** (`way_back`, §3.3) : un pas dans l'historique de chaque document qu'elle change
(`history.undo` la défait, `history.redo` la refait) ou `undone_by` (la commande qui remet ce
qu'elle a retiré, ses arguments rendus par le résultat) ; ce qu'elle retire qui n'est écrit nulle
part ailleurs part d'abord, en copie, dans la réserve commune ci-dessus (origine `discarded`, un
groupe pour un lot de fichiers, groupe qui porte l'identité du lot et un ordre qui survit au
redémarrage, point 70), et survit à la fermeture du document, au rognage de l'historique et au
redémarrage, dans la borne de `persist.backups_kept`. L'aller-retour est vérifié par un essai
(`destroy_with_way_back_round_trips`). **Ce qui ne se défait pas par nature** est permis
(DEC-270, réponse du mainteneur à la question 11) sous trois conditions (point 67) : la marque
`no_way_back`, que l'essai à blanc et le résultat affichent (« ne peut pas être annulée ») et que
`check_decl` exige ; l'accord d'une personne d'abord, qu'une IA ne donne jamais, pour ce qui fait
perdre le travail d'une personne (`loses_work`) ; un retour donné quand il coûte peu (le
rembobinage d'une partie de test garde ce qu'il abandonne et le rejoue, `frame.md` amendement
24). **Le recensement** de toutes les commandes destructrices sans retour, design par design, est
à la fin du §15 (amendement 43, point 73). `history.clear` garde ce qu'il
retire (§3.8.2, sujet `history.changed`), `journal.clear` ne fait que poser une marque de
lecture (§9.2, `core.md`). Le chemin de confirmation est éprouvé par une commande `destroy`
qui n'existe que dans l'hôte de test (`destroy_from_mcp_needs_confirmation`, §12).

