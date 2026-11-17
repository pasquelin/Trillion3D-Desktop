# Design — Commandes : registre, terminal, MCP, UTCP, événements

| | |
|---|---|
| **Chantier** | P1 |
| **Statut** | BROUILLON |
| **Date** | 2026-11-17 |
| **Specs d'entrée** | `docs/specs/pilotage-et-automatisation.md` (relue le 2026-11-17 ; en cours de reprise de forme, voir §2) ; `docs/references/trillion3d-actions-et-mcp.md` ; `docs/specs/core-boucle-de-frame.md` (Q-9, `FRM-F14`) ; `docs/design/workspace.md` (§9, surface provisoire de P0) |
| **Crates concernées** | `t3dd_command`, `t3dd_command_macros` (couche 1) ; `t3dd_link` (couche 5, **ajoutée par ce design**), `t3dd_cli`, `t3dd_mcp`, `t3dd_utcp` (couche 5) |
| **Designs dont celui-ci dépend** | `core.md` (types de base, mémoire, façade, mécanisme des modules : DEC-101), `ecs.md` (réflexion, accès au monde), `ordonnanceur.md` (thread dédié, tâches de fond), `frame.md` (place de la frontière de commandes), `scene.md` (pas d'annulation, identités stables) : tous en rédaction ; ce que ce design attend de chacun est listé en §13 |

Règle servie : n°3, « tout est pilotable » (`docs/regles/09-tout-pilotable.md`, PIL-1 à
PIL-12), et le socle de la règle n°4 (chaque réglage se lit et s'écrit par commande ;
le registre de réglages lui-même est `reglages.md`).

Sources externes lues pour ce design le 2026-11-17, citées là où elles servent :
spécification MCP `2026-07-28` (https://modelcontextprotocol.io/specification/2026-07-28,
son journal des changements et sa page « Tools ») ; feuille de route et source de `rmcp`
3.10.0 (https://github.com/modelcontextprotocol/rust-sdk, version publiée le
2026-11-12) ; dépôt de la spécification UTCP
(https://github.com/universal-tool-calling-protocol/utcp-specification, dernier commit le
2026-09-16) et sa bibliothèque de référence (`utcp` 1.2.0 sur PyPI, 2026-09-16) ;
crates.io pour les versions et licences.

## 1. Objectifs et non-objectifs

Ce design livre le **socle de commande** sur lequel tout le moteur s'enregistre :

- une **déclaration unique** par commande, en Rust, d'où dérivent sans écriture à la main
  le terminal, l'outil MCP, l'entrée du manuel UTCP, la documentation et l'appel interne
  depuis l'interface ou le code de jeu ;
- un **registre** composé de ce que les modules présents dans le projet y inscrivent
  (DEC-101), figé avant la première frame, avec son catalogue mis en cache une fois ;
- une **porte d'exécution unique** qui ne lève jamais et rend toujours une enveloppe
  typée : résultat, code d'erreur stable, distinction « fait », « rien à faire »,
  « échoué », « en attente » ;
- l'**application aux frontières de frame**, sans verrou, sans allocation et sans attente
  sur le chemin de la frame, et un coût nul quand aucun client n'est connecté ;
- les **actions longues** (travaux de fond avec progression et annulation), les
  **lots** atomiques, l'**essai à blanc** pour toute commande, la **confirmation
  humaine** des commandes destructrices ;
- les **événements poussés**, numérotés, sans perte silencieuse ;
- le **journal** de session, qui s'exporte en script, et le **rejeu** de ce script avec
  les mêmes résultats et les mêmes identifiants ;
- le **mode sans fenêtre** : un hôte se lance et se pilote sans interface ni GPU, et une
  commande qui ne peut pas tourner dans ce mode dit pourquoi ;
- les trois surfaces : le programme `t3dd` (terminal), son serveur MCP, son manuel UTCP ;
- le **test de parité** (C-8) qui échoue si une commande manque dans une surface ;
- le rattachement de l'outillage de P0 (`cargo xtask`, état de l'instrumentation).

Non-objectifs, et où ils sont traités :

| Ce que ce design ne fait pas | Où |
|------------------------------|-----|
| Le registre de réglages : stockage, sources et priorité, profils, fichiers, lecture sans coût, test C-9. Ce design lui fournit la grammaire des noms, les schémas, les événements, les classes d'effet et l'enveloppe (§3.11) | `reglages.md` |
| Les historiques d'annulation par document et les commandes `history.*` ; la forme des identités stables et des références d'objets | `scene.md` (interface en §3.8) |
| Le mécanisme des modules : déclaration par le projet, présence, état allumé ou éteint, ordre de démarrage, preuve qu'un module absent n'est pas lié | `core.md` (ce que ce design fournit et attend : §3.2, §13) |
| La place exacte de la frontière de commandes dans le pipelining | `frame.md` (ce design la demande en §5) |
| Les commandes de chaque système (monde, scène, frame, tâches…) | le design de chaque système ; ce design fixe la forme et les règles |
| L'interface graphique qui appelle les commandes, le panneau de console de l'éditeur | P3b (`editeur.md`) : il ne peut appeler que des commandes (§3.10) |
| L'accès distant hors de la machine (TLS, jetons à portée longue) | conçu ici (§3.9), non livré en P1 : refusé au démarrage |
| La correspondance de nos commandes avec les actions de Trillion3D | `export-web.md` (T3D-7, DEC-060) |

**En quoi ce système fait mieux qu'Unreal.**

| Ce que le système fait mieux | Par rapport à quel constat de spec | Mesure qui le montrera |
|------------------------------|-------------------------------------|------------------------|
| Une déclaration, trois surfaces dérivées, parité vérifiée : 100 % des commandes présentes dans le terminal, MCP et UTCP, quel que soit le jeu de modules du projet | `AUT-F1` (une dizaine de canaux, chacun sa déclaration), `AUT-F8`, `AUT-F10` | C-8, test `parity_*` (§12) |
| Toute réponse, succès ou échec, a un code stable déclaré et un message qui dit quoi corriger ; « rien à faire » se distingue de « fait » | `AUT-F2`, `AUT-F9`, `AUT-F29`, flux 4 (écriture distante : corps vide, code d'erreur par défaut) | test `every_outcome_has_declared_code` ; test `write_returns_effective_state` |
| Le catalogue est construit une fois : décrire une commande sert des octets déjà prêts, l'appel initial d'un agent coûte moins de 8 Kio de contexte quel que soit le nombre de commandes | spec §7 : schéma régénéré à chaque description ; 270 outils ; Trillion3D : 630 Ko pour 474 outils | compteur `catalog_builds` = 1 après démarrage (test) ; banc `bench/commandes-latence` : `command.describe` ≤ 5 µs côté hôte ; octets de `tools/list` en mode recherche ≤ 8 Kio (test) |
| Aucun client connecté : aucun thread, aucune allocation, une seule lecture atomique par frontière de frame | spec §7 et §10 : serveurs tickés par le thread de jeu, `AUT-F4` | test `no_link_thread_when_off` ; banc `bench/commandes-latence`, scénario « au repos » ≤ 50 ns par frontière |
| Un script exporté d'une session se rejoue avec les mêmes résultats et les mêmes identifiants, quel que soit l'historique du processus | `AUT-F12` ; spec §15 : numéro de nom tiré d'un compteur de processus | test `replay_twice_same_results_and_ids` |

Ce design touche au temps de frame par un seul point, la frontière de commandes : il n'y
ajoute rien quand aucune commande n'arrive (C-5), et rien qui bloque quand il en arrive
(budget en §6). Il n'apporte rien à C-10 par lui-même et ne lui retire rien ; le banc
`bench/commandes-latence` le montre. C-11 : sans objet, aucune image n'est produite.

## 2. Exigences reprises des specs

### Spec `pilotage-et-automatisation.md`

La spec est en reprise de forme pendant la rédaction de ce design (relecture de
conformité du 2026-11-17) : ses faits restent ; la liste numérotée des sources de valeur
d'un réglage et la liste des couches de configuration disparaissent, et EX-17, EX-19,
EX-20, EX-23 seront réécrites en garanties. Ce design ne reprend ni ces numéros ni ces
listes, et ne prend pas les formulations actuelles de ces exigences pour acquises : il
les renvoie à `reglages.md`, qui conçoit l'ordre de nos sources à partir de REG-5.

| Exigence | Prise en compte |
|----------|-----------------|
| `EX-1` une déclaration, nom, arguments et résultat typés, description, exemples, caractère destructeur ; surfaces dérivées | §3.3 (déclaration), §3.12 (surfaces) ; test de parité §12 |
| `EX-2` tout état observable lisible par commande | §3.3 : chaque système déclare ses lectures ; ce design fournit `command.*`, `job.*`, `event.*`, `session.*` ; le journal du moteur, la mémoire et l'instrumentation par la façade (§9.2) ; les captures avec leur système (P2, P3) |
| `EX-3` résultat structuré, code stable, message actionnable, succès / échec / rien à faire ; sortie humaine | §3.5 (enveloppe, codes) ; §3.12.1 (rendu humain du terminal) |
| `EX-4` l'interface n'appelle que des commandes | §3.10 : l'interface ne reçoit qu'un émetteur de commandes ; test de parité dans les deux sens |
| `EX-5` sans fenêtre et sans GPU ; dire ce qui est impossible | §3.13 : capacités de l'hôte ; code `unsupported_in_mode` avec la raison |
| `EX-6` frontière de frame définie, sans bloquer, résultat même différé | §5 ; l'appelant reçoit toujours son enveloppe, y compris après une application différée |
| `EX-7` sources de valeur d'un réglage tracées et retirables | renvoi à `reglages.md` ; ce design fournit l'enveloppe qui porte la provenance (§3.11) |
| `EX-8` destructrices marquées, essai à blanc, transaction ; client externe transactionnel par défaut | §3.4 (classes d'effet), §3.6 (essai à blanc universel), §3.7 (lots atomiques), §3.8 (un appel = un pas), §3.9 (confirmation) |
| `EX-9` local par défaut ; distant authentifié à portées ; aucune restriction par case à cocher ; pas d'identité déclarée | §3.9 : jeton toujours exigé (constante, pas un réglage), portées par surface, identité tirée du transport |
| `EX-10` événements abonnables numérotés sur tous les transports | §3.7.3 |
| `EX-11` suite enregistrée rejouable, arrêt sur erreur, export d'une session | §3.8.2 |
| `EX-12` liste, schémas et documentation par commande, outillage compris | `command.list`, `command.search`, `command.describe`, `command.get_catalog` ; outillage fédéré (§3.14) |
| `EX-13` aucun coût sur le chemin chaud pour un client connecté | §5, §6 ; test d'allocation C-2 avec commandes en vol |
| `EX-14` test de parité des surfaces | §12, `parity_*` |
| `EX-15` code de sortie du terminal qui reflète le résultat | §3.12.1, table des statuts de sortie |
| `EX-16` à `EX-25` (réglages : déclaration, valeur effective, inconnus, profils, niveaux, provenance, ordre, fichier utilisateur, découverte, invalidation fine) | renvoi à `reglages.md`. Ce que ce design lui fournit : §3.11 |

Questions de la spec :

| Question | Réponse |
|----------|---------|
| `Q-1` instantané, long avec progression et annulation, flux | Trois phases d'exécution (`immediate`, `frame_boundary`, `background`) et un modèle unique de travail de fond (§3.7.1) ; les flux sont des abonnements (§3.7.3) et des lectures paginées par curseur |
| `Q-2` moment d'application sans que l'appelant le sache | La déclaration porte la phase ; l'enveloppe d'appel est la même pour toutes ; l'appelant reçoit son résultat quand il est prêt, ou un ticket de travail (§5) |
| `Q-3` commandes, tampons différés de l'ECS, transactions | Trois couches distinctes (§3.8.1) : la commande est l'unité publique ; le tampon différé est interne à l'ECS ; le pas d'annulation n'existe que pour les commandes d'édition d'un document. Une commande n'est pas toujours une transaction ; un lot atomique en est une |
| `Q-4` portées et authentification | Portées = classes d'effet + `admin` + `approve` (§3.9) ; jeton aléatoire de 256 bits par session, fichier lisible du seul utilisateur ; pair Unix vérifié sur la socket locale |
| `Q-5` garanties sur plusieurs commandes | `command.batch` avec `atomic` : une seule frontière, tout ou rien, un seul pas d'annulation (§3.7.2) |
| `Q-6` programme de traitement par lots : mode ou binaire dédié | Mode du même hôte : `--headless`, choisi avant l'initialisation des systèmes ; toute opération par lots est une commande, jouée par `t3dd script run` (§3.13) |
| `Q-7` compatibilité avec la ligne de commande d'Unreal | Rupture complète : nos noms, nos arguments typés, aucune syntaxe reprise |
| `Q-8` découvrabilité dans un jeu livré | Le jeu livré garde son registre (socle) ; le point d'entrée externe est un module, éteint par défaut au lancement d'un jeu livré ; allumé, le catalogue complet se lit (§3.2, §3.9) |
| `Q-9` forme des événements, garantie | Sujets abonnables, anneau par sujet, numéro de séquence global ; livraison ordonnée par sujet, au moins une fois dans la rétention ; un trou est signalé, jamais tu (§3.7.3) |
| `Q-10` référence stable à une entité pour une IA | Union `ObjectRef` : identifiant stable du document, chemin, ou poignée de session générationnelle ; les résultats rendent l'identifiant stable et la poignée (§3.8.3) ; formes arrêtées par `scene.md` |
| `Q-11` version UTCP | **UTCP 1.1**, dernière version publiée de la spécification (instantané `versions.json` du dépôt, re-coupé le 2026-09-16) ; conçu contre les règles de sécurité de la bibliothèque de référence 1.2.0 du même jour (§3.12.3) |
| `Q-12` essai à blanc d'un effet qui dépend de la simulation | L'essai à blanc décrit le changement immédiat (document, monde, fichiers) sans rien appliquer ; il ne simule pas les frames suivantes. Un aperçu simulé sur une copie du monde en tâche de fond est une piste, hors P1 (§13) |
| `Q-13` niveau de qualité : profil ou axe à part ; choix de l'utilisateur face au profil | renvoi à `reglages.md`, question ouverte |
| `Q-14` deux profils sur le même réglage | renvoi à `reglages.md`, question ouverte |
| `Q-15` retour en arrière d'un profil, retour au défaut | renvoi à `reglages.md` |
| `Q-16` une préférence égale au défaut est-elle une préférence | renvoi à `reglages.md`, question ouverte |
| `Q-17` place de la ligne de commande parmi les sources | renvoi à `reglages.md` |
| `Q-18` un réglage qui change d'effet sans être réécrit | renvoi à `reglages.md` ; ce design fournit l'événement `setting.changed`, émis seulement quand la valeur effective change (§3.11) |

### Autres specs

| Point | Prise en compte |
|-------|-----------------|
| `core-boucle-de-frame.md`, `Q-9` : commandes aux frontières de frame sans coût sans client | §5 : une lecture atomique de file par frontière ; aucun thread, aucune socket tant que le point d'entrée est éteint |
| `core-boucle-de-frame.md`, `FRM-F14` : pause, ralenti, pas-à-pas dépendants d'un contrôleur ou de l'éditeur | Les commandes `frame.*` (de `frame.md`) passent par ce registre, sans joueur ni objet de jeu ; une frontière « commandes seules » s'applique même en pause (§5) |
| `docs/design/workspace.md` §9 : rattacher l'outillage de P0 | §3.14 |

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
  qu'une écriture attend de toute façon `[à mesurer : banc préparatoire prep-commandes-socket]`.

Un agent qui veut un hôte sans fenêtre lance `t3dd mcp --launch <hôte> [options]` : l'outil
démarre l'hôte en enfant, sans fenêtre, et relaie. Un agent qui veut l'éditeur ouvert
lance `t3dd mcp --attach` : l'outil trouve l'hôte par son fichier d'annonce (§3.9.1).

#### 3.1.1 Le point d'entrée de l'hôte : la forme la plus légère qui tient les budgets

Le module `link` est pris par défaut : ce qu'il lie entre dans chaque jeu par défaut. Or
l'outil `t3dd` existe justement pour sortir les protocoles de l'hôte ; l'hôte n'a plus à
servir qu'**un petit nombre fixe de connexions** (l'outil `t3dd` qui relaie les agents, et
au plus quelques appels directs d'un terminal), sur une socket locale, avec un seul
format de message. Un exécuteur asynchrone n'y est donc pas acquis. Trois formes sont
pesées, et **la mesure tranche** :

| Forme | Threads dans l'hôte, module allumé | Réveil côté frame (une fois par frontière au plus, s'il y a une réponse) | Ce qu'elle lie dans le jeu | Identité du pair (macOS, Linux) | Windows (spécifié) |
|-------|------------------------------------|--------------------------------------------------------------------------|----------------------------|---------------------------------|--------------------|
| **A. Bibliothèque standard seule** : sockets bloquantes | un thread qui attend les connexions, un lecteur bloqué en lecture par connexion, un seul écrivain pour toutes les connexions (endormi, réveillé par la frame) ; avec `link.max_connections` = 2 : 4 threads, tous endormis au repos | `std::thread::Thread::unpark` sur l'écrivain. Lu dans le source de la bibliothèque standard de la toolchain 1.99.1 (commit `58cf8f9c35`, `library/std/src/sys/sync/thread_parking/`) : un échange atomique, puis un seul appel au système **si et seulement si** l'écrivain dort — sémaphore de libdispatch sous macOS (`darwin.rs`), `futex` sous Linux et sous Windows hors Windows 7 (`futex.rs`, `WakeByAddressSingle`). Aucun verrou, aucune allocation. Le `Thread` est cloné une fois à la mise en place, jamais dans la frame | rien de plus que `std` ; `nix` pour l'identité du pair | `UnixStream::peer_cred` de `std` est **instable** (`peer_credentials_unix_socket`, lu au même commit) ; `nix` 0.32.0 (MIT, interface sûre) le donne : `getpeereid` sous macOS (options `socket`, `user`), `SO_PEERCRED` sous Linux | `std` n'a ni tube nommé ni socket de domaine Unix stable sous Windows : boucle locale TCP avec le jeton seul (aucune identité du pair), ou forme B |
| **B. `mio` seul** (1.2.5, `os-poll`, `net`, `os-ext`) | un thread, toutes les connexions | `mio::Waker::wake` : un appel au système (`kevent` avec `EVFILT_USER` sous macOS, `eventfd` sous Linux), sans verrou de notre côté | `mio` (+ `libc`), `nix` pour l'identité du pair | `nix`, comme A | `mio` a un tube nommé à interface sûre (`os-ext`) |
| **C. `tokio` `current_thread`** (le premier brouillon) | un thread | octet écrit dans une socket de réveil non bloquante | `tokio` (`rt`, `net`, `io-util`, `time`, `sync`) et `mio` | `tokio::net::UnixStream::peer_cred` | tube nommé de `tokio` |

**Règle de décision** : la forme la plus légère — A, puis B, puis C — qui tient les budgets
de §6 (aller-retour d'un appel `immediate` ≤ 100 µs au p50 et ≤ 500 µs au p99 ; réveil côté
frame ≤ 5 µs au p99, sans verrou ni allocation), le poids de build et la taille de
l'exécutable d'un jeu qui prend `link` départageant ce qui est dans le bruit
`[à mesurer : bancs préparatoires prep-commandes-reveil, prep-commandes-socket,
prep-commandes-compilation]`. Recommandation avant mesure : **A**. Elle n'ajoute aucune
bibliothèque d'exécution au jeu, son réveil est le plus simple, et ses threads de plus
sont endormis, donc sans coût CPU ; leur pile se règle petite. Le reste du design ne
dépend pas de la forme : la frame ne voit que deux files sans verrou et une fonction de
réveil (§5). Sous Windows, la forme A passe par la boucle locale TCP avec le jeton, ce qui
reste conforme à EX-9 (jeton toujours exigé), mais sans contrôle du pair ; si le
mainteneur veut ce contrôle sous Windows aussi, B s'y applique seule.

### 3.2 Module au choix ou socle (DEC-101)

| Partie | Socle ou module | Actif par défaut dans un nouveau projet | Ce qu'elle coûte éteinte ou absente |
|--------|-----------------|------------------------------------------|-------------------------------------|
| `t3dd_command`, `t3dd_command_macros` | **socle**, toujours présent : c'est par là que l'interface, le code de jeu, les outils et les autres modules agissent ; chaque module y inscrit ses commandes | — (toujours là) | Sans aucune commande : une lecture atomique par frontière de frame ; le catalogue (données statiques du binaire, plus ses octets sérialisés, construits au démarrage) ; le journal et les anneaux d'événements ne sont alloués qu'au premier usage |
| `t3dd_link` (point d'entrée externe de l'hôte) | **module au choix**, identifiant `link`, hôtes `game`, `editor`, `server` ; il implémente le contrat de module de `core.md` : `declare` inscrit ses commandes `link.*`, `start` ouvre la socket et crée ses threads, `stop` les rend | **pris** par défaut ; **allumé** au lancement d'un hôte de développement (éditeur, exemples, `--dev`), **éteint** au lancement d'un jeu livré, qui ne l'allume que par une option de lancement explicite (`--link`) ou son réglage | Éteint : aucun thread, aucune socket, aucun fichier d'annonce, aucune mémoire hors du code. Absent : non lié (preuve par le contrôle de présence de `core.md`). Poids dans l'exécutable selon la forme retenue (§3.1.1) : `[à mesurer : banc préparatoire prep-commandes-compilation ; p1-simulation avec et sans le module en P1 ; bench/build-application en P7]` |
| `t3dd_cli`, `t3dd_mcp`, `t3dd_utcp` | **outils**, ni socle ni module d'un jeu : ils vivent dans le programme `t3dd`, jamais dans un hôte | sans objet | sans objet : **un jeu livré n'embarque jamais le serveur MCP** |

Pourquoi `link` est pris par défaut : un jeu doit rester pilotable pour ses tests, sa CI et
son assurance qualité (`AUT-F14` : le pilotage d'un produit livré ne doit pas être
impossible) ; éteint, il ne coûte rien ; l'auteur le retire s'il veut un exécutable
qui ne peut pas l'être. Ce choix est une question au mainteneur (§13, question 2).

**Les commandes d'un module suivent son état.** Chaque commande appartient à un module
(ou au socle), par le **domaine** de son nom. Règle : le domaine d'une commande d'un
module **est le nom du module** (`sky.*` pour le module `sky`) ; un module peut posséder
d'autres domaines s'il les déclare dans ses métadonnées (clé `domains`, `core.md`) ; un
domaine appartient à un seul module ou au socle, vérifié au gel du registre et par
`project.module.check`. Les domaines du socle sont fixés en §9.3.

| État du module | Dans le registre et les trois surfaces | Ce que reçoit l'appelant |
|----------------|-----------------------------------------|--------------------------|
| absent du projet | **n'existe pas** : ni dans le registre, ni dans le terminal, ni dans MCP, ni dans le manuel UTCP | `module_absent` : « les commandes `gi.*` viennent du module `gi`, que ce projet ne prend pas ; ajoutez-le aux modules du projet (`project.module.add`) puis reconstruisez ». Le registre le sait sans lier le module : il ne garde que l'**annuaire des modules du moteur** (§3.2.1), pas leurs commandes |
| pris, éteint | existe, listé, avec son module et l'état `module_off` dans sa disponibilité | `module_off` : « le module `gi` est éteint ; `module.enable {"name":"gi"}` l'allume ». Exception déclarée par commande (`when_module_off = allow`) : les lectures qui ne touchent que la configuration du module |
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
de son nom. Forme minimale : `&'static [ModuleEntry { name: &'static str, extra_domains:
&'static [&'static str] }]`, environ soixante entrées ; quelques dizaines d'octets par
entrée, moins de 4 Kio en tout. Il est tiré du catalogue des modules de `core.md`
(`t3dd.modules.v1`, qui voyage avec l'outil `t3dd`) et écrit, comme donnée constante, dans
le fichier que `project.module.generate` produit pour le jeu ; la façade le passe au
registre (`RegistryBuilder::new`). Un module du moteur plus récent que l'annuaire du jeu
n'est pas reconnu : son domaine rend `unknown_command`, et `project.module.check` signale
l'annuaire périmé.

### 3.3 La déclaration d'une commande

Une commande est une fonction Rust annotée, dans le module de commandes d'une crate. La
macro en tire, **à la compilation**, une déclaration statique ; rien n'est construit par
réflexion à l'exécution, appel par appel.

| Champ de la déclaration | Rôle | Vérifié par |
|-------------------------|------|-------------|
| `name` | `domaine.verbe` ou `domaine.verbe_objet`, minuscules, chiffres et `_`, segments séparés par `.` ; 64 caractères au plus ; verbe d'une liste fermée (§9.3) | la macro (grammaire), le test `names_follow_grammar` (verbe), le registre (unicité) |
| `title` | libellé court pour l'interface (clé de texte traduisible, P3b) | test de parité |
| `summary` | une ligne, 100 caractères au plus, en anglais, écrite pour un agent | macro |
| `details` | ce que fait la commande, unités, ce qu'elle rend, effets de bord, quoi appeler ensuite | test (non vide, sans répéter `summary`) |
| `effect` | classe d'effet (§3.4) | le type du contexte que reçoit la fonction (§3.4) |
| `phase` | `immediate`, `frame_boundary` (défaut), `background` | macro |
| `args`, `result` | types Rust, décrits par la réflexion du moteur ; schémas JSON 2020-12 dérivés | §3.3.1 |
| `examples` | au moins un appel d'exemple, avec son résultat attendu quand il est déterministe | test : chaque exemple se valide contre le schéma et s'exécute dans l'hôte de test |
| `errors` | liste fermée des codes que la commande peut rendre, en plus des codes généraux | test `every_outcome_has_declared_code` ; assertion dans les builds de test |
| `undo` | `none`, `step` (un pas par appel), `recoverable` (corbeille, copie) | cohérence avec `effect` (test) |
| `requires` | capacités de l'hôte (`gpu`, `window`, `editor`, `document_open`…) | §3.13 |
| `when_module_off` | `refuse` (défaut) ou `allow` | §3.2 |
| `idempotent` | vrai si rappeler avec les mêmes arguments ne change rien de plus | test : appel double dans l'hôte de test |
| `alloc_free` | vrai si le gestionnaire et son résultat n'allouent rien sur la frame | test `boundary_allocates_nothing` (§6) |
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

#### 3.3.1 Schémas : de la réflexion du moteur, une seule fois

`#[command_args]` et `#[command_result]` ajoutent au type la dérivation de réflexion de
`t3dd_reflect` (`ecs.md`) et les dérivations `serde` avec `deny_unknown_fields` et des noms
en `snake_case`. Les mêmes attributs (`range`, `length`, `pattern`, `unit`, doc des champs)
donnent :

- le **schéma JSON 2020-12**, écrit par un seul rédacteur de schéma dans `t3dd_command`,
  qui parcourt les descripteurs statiques de la réflexion ;
- la **validation** générée par la macro (bornes, longueurs, motifs), exécutée par la
  porte avant le gestionnaire : une valeur hors bornes est refusée avec le chemin du champ
  et la plage admise (`invalid_arguments`) ;
- la **désérialisation** par `serde` : une valeur non convertible est refusée, jamais
  convertie en zéro (`AUT-F21`).

Un test tire des valeurs valides et invalides de chaque schéma et vérifie que la
validation générée et un validateur JSON Schema indépendant (`jsonschema`, dépendance de
test seulement) donnent le même verdict : le schéma ne peut pas mentir sur la validation.

Pourquoi pas `schemars` dans les crates du moteur : une seule réflexion sert la scène,
l'éditeur, les réglages et les commandes (D5) ; un type d'argument porte une seule
dérivation de description au lieu de deux qui peuvent diverger ; les bornes et les unités
des réglages et des commandes ont la même source. `schemars` reste dans l'arbre par
`rmcp`, dans l'outil `t3dd` seulement. C'est un écart à la stack (§10, §13) ; son coût de
build évité est `[à mesurer : banc préparatoire prep-commandes-compilation]`.

### 3.4 Classes d'effet : le risque se déduit de ce que la commande peut toucher

Trillion3D déclare un risque par jugement, sans contrôle, et l'étude relève des
incohérences (§1.3 de l'étude). Ici, la classe d'effet **détermine le type du contexte**
que reçoit la fonction : une commande ne peut pas faire plus que sa classe, le compilateur
le refuse.

| Classe | Sens | Contexte reçu | Annulation | Indices MCP posés |
|--------|------|---------------|------------|-------------------|
| `observe` | ne change rien | `&ObserveCtx` : lecture seule | sans objet | `readOnlyHint: true`, `idempotentHint: true`, `destructiveHint: false`, `openWorldHint: false` |
| `control` | change un état de session qui ne s'enregistre pas : pause, pas, sélection, vue, niveau de journal, monde vivant en jeu | `&mut ControlCtx` | aucune : une autre commande le défait | `readOnlyHint: false`, `destructiveHint: false`, `idempotentHint` selon la déclaration, `openWorldHint: false` |
| `edit` | change un document ouvert | `&mut EditCtx` : porte la portée du pas (§3.8) | un pas par appel | idem `control` |
| `persist` | écrit hors du processus (fichiers du projet), récupérable | `&mut PersistCtx` : seul contexte qui porte le jeton d'écriture de fichiers | `recoverable` : corbeille ou copie | idem `control` |
| `destroy` | perte irréversible : suppression sans corbeille, écrasement sans copie, historique vidé | `&mut DestroyCtx` | aucune | `destructiveHint: true` |
| `external` | sort de la machine ou coûte (réseau, compte) ; aucune en P1 | `&mut ExternalCtx` | aucune | `openWorldHint: true`, `destructiveHint` selon la déclaration |

Tous les indices MCP sont posés explicitement (la spécification MCP prend `destructiveHint`
et `openWorldHint` vrais par défaut). Le jeton d'écriture de fichiers et le jeton
d'effacement sont des types que seuls `PersistCtx` et `DestroyCtx` fournissent ; la façade
d'entrées-sorties du moteur les exige (P4). Le test `effect_matches_reach` exécute chaque
commande `observe` dans l'hôte de test et vérifie que les empreintes du monde, des
documents et des réglages n'ont pas bougé.

### 3.5 La porte unique et l'enveloppe

#### 3.5.1 Appel

Une seule porte, `Registry::call`, pour toutes les origines. Elle ne lève jamais et rend
toujours une enveloppe. Ordre des contrôles :

1. nom connu ? sinon `module_absent` (domaine d'un module absent) ou `unknown_command`
   (avec les trois noms les plus proches) ;
2. portée accordée à cette session pour la classe d'effet ? sinon `permission_denied` ;
3. disponibilité : module éteint (`module_off`), capacité de l'hôte (`unsupported_in_mode`),
   condition dynamique déclarée (`unavailable`, avec la raison et la commande qui
   débloque) ;
4. désérialisation et validation des arguments (`invalid_arguments`, chemin du champ,
   plage admise) ;
5. confirmation requise par la politique de la surface ? (`needs_confirmation`, §3.9) ;
6. clé de requête déjà vue ? rend le résultat gardé (§3.9.3) ;
7. mise en file selon la phase, exécution, résultat.

L'appel d'origine n'est **pas** visible du gestionnaire : le contexte ne porte ni la
surface ni le client. Une commande ne peut donc pas se comporter autrement pour une
personne et pour un agent (ce que deux actions de Trillion3D font, étude §3.1) ; seule
l'interface décide comment présenter un résultat.

#### 3.5.2 Enveloppe de résultat

Format `t3dd.result.v1`, identique sur toutes les surfaces :

| Champ | Sens |
|-------|------|
| `status` | `done` (effet appliqué), `unchanged` (rien à faire : l'état valait déjà la cible ; aucun pas, aucun événement), `failed`, `pending` (travail de fond lancé, ou application différée au-delà de l'attente demandée) |
| `result` | valeur typée selon le schéma de résultat ; pour une écriture : **l'état effectif après application**, relu, jamais la valeur demandée |
| `error` | `{code, message, hint?, field?, hint_command?, retryable, details}` |
| `invocation` | numéro d'appel de la session ; `request_key` rendue si fournie |
| `applied_at_frame` | indice de la frame dont la frontière a appliqué la commande |
| `undo` | `{document, step}` si un pas a été poussé ; `null` sinon, et `undoable: false` |
| `job` | identifiant du travail de fond si `pending` |
| `dry_run` | vrai pour un essai à blanc ; `result` est alors un `Plan` |
| `warnings` | avertissements typés (par exemple : valeur masquée par une source plus forte, pour `reglages.md`) |
| `events_after` | numéro du dernier événement émis par cet appel, pour reprendre la lecture des événements juste après |

#### 3.5.3 Codes d'erreur stables, noms stables

Un code est l'`ErrorCode` de `core.md` : texte pointé en minuscules, `domaine.raison`, la
raison en `snake_case` (`scene.version_too_new`, `alloc.pool_full`), déclaré par la macro
`error_code!` à l'étape `declare` du module qui le possède ; une liste fermée et
versionnée, lisible par `error.list`. Les codes généraux sont possédés par `t3dd_command`
dans le domaine `command` (`command.module_absent`) ; ce document les cite sans leur
préfixe. Seul `link.interrupted` appartient au module `link`. Codes généraux :

| Code | Quand |
|------|-------|
| `unknown_command` | nom inconnu, aucun module ne possède son domaine |
| `module_absent` | le domaine appartient à un module que le projet ne prend pas |
| `module_off` | module pris mais éteint |
| `invalid_arguments` | désérialisation ou validation |
| `unavailable` | condition dynamique non remplie ; la raison dit quoi faire d'abord |
| `unsupported_in_mode` | capacité absente de l'hôte (sans fenêtre, sans GPU) |
| `permission_denied` | portée non accordée à la session |
| `needs_confirmation` | confirmation humaine requise ; porte un jeton de confirmation |
| `not_found`, `stale_reference`, `id_conflict` | référence d'objet introuvable, poignée périmée, identifiant demandé déjà pris |
| `conflict`, `invalid_state` | état incompatible (document modifié par ailleurs, travail déjà fini) |
| `busy` | file d'entrée pleine ; `retryable: true`, délai conseillé |
| `timeout`, `cancelled` | attente bornée dépassée (le travail continue : `pending`) ; annulation prise en compte |
| `limit_exceeded` | taille de message, nombre d'éléments, budget |
| `link.interrupted` | le lien avec l'hôte est tombé pendant un appel qui écrit : rappeler avec la même clé de requête |
| `io_failed` | erreur d'entrée-sortie, avec sa cause |
| `internal` | défaut du moteur ; un rapport est écrit au journal |

**Correspondance avec `EngineError` de `core.md`, sans allocation sur la frame.** Une
erreur de commande est un `CommandError { code: ErrorCode, message: MessageText, hint:
Option<MessageText>, field: Option<FieldPath>, hint_command: Option<CommandId>,
retryable: bool, details: Option<DetailsRef> }`. `code` passe tel quel (`&'static str`,
rien à copier). `MessageText` est soit un texte statique, soit un texte statique et
quelques arguments de taille fixe (entiers, noms internés, chemin de champ borné) :
**le formatage se fait à la sérialisation**, sur le thread du point d'entrée, comme le
journal de `core.md` formate à la lecture. Une erreur rendue à la frontière de frame
n'alloue donc rien. `EngineError { code, message, hint }` se convertit en `CommandError`
par `From` hors de la frame ; une erreur qui arrive avec un message déjà construit (une
erreur d'entrée-sortie, en tâche de fond) garde son texte. `hint` (une phrase) et
`hint_command` (la commande à appeler, structurée) coexistent : l'un pour lire, l'autre
pour qu'un agent l'appelle sans analyser de texte.

Un code ne change jamais de sens ; un code retiré n'est jamais réutilisé. Un nom de
commande ne change pas : un renommage garde l'ancien nom comme alias déclaré
(`deprecated`, avec son remplaçant), au moins jusqu'à la fin du chantier suivant ; un
changement de schéma incompatible passe par un nom nouveau. Le catalogue porte un
**niveau d'API** (entier) et une **empreinte** de son contenu (Q-13 de l'étude).

### 3.6 Essai à blanc pour toute commande

Toute enveloppe d'appel accepte `dry_run`. La macro **exige** une fonction `#[plan]` pour
chaque commande qui n'est pas `observe` : sans elle, le code ne compile pas. Le plan rend
un `Plan {summary, changes}` : changements du document (calculés par l'édition pure de
`scene.md`, sans validation), état de session visé, fichiers qui seraient écrits ou
effacés avec leur taille, travail de fond qui serait lancé. Un essai à blanc ne pousse
aucun pas, n'émet aucun événement, n'écrit rien, et passe par les mêmes contrôles que
l'appel (§3.5.1), confirmation exceptée. Il ne simule pas les frames suivantes (Q-12).

### 3.7 Actions longues, lots, événements

#### 3.7.1 Travaux de fond

Une commande de phase `background` rend aussitôt `pending` et un `JobId` (poignée
générationnelle), ou attend au plus `wait_ms` (borné par le réglage
`job.wait_max_ms`, sous le délai du transport) et rend son résultat s'il est prêt. Le
travail tourne sur l'ordonnanceur du moteur (§5), jamais sur un thread à lui.

- `job.status`, `job.wait {id, wait_ms}` (attente bornée qui n'est pas un échec : elle
  rend `running` avec sa progression, à rappeler), `job.cancel`, `job.list`.
- Progression : un ratio et une étape, publiés dans l'événement `job.progress`, et, pour
  un appel MCP qui a donné un jeton de progression, en `notifications/progress`.
- Annulation honnête : `job.cancel` rend `stopped: true` ou `stopped: false` (trop tard,
  le travail a fini) ; ce qui est déjà écrit reste, et le résultat le dit.
- Les `job.finished_kept` dernières fins sont gardées : un agent qui revient tard lit la
  fin au lieu de « travail inconnu ».

#### 3.7.2 Lots

`command.batch {steps, atomic, stop_on_error, dry_run, return}` applique une suite d'appels
**à une seule frontière de frame**, dans l'ordre. Un pas peut citer le résultat d'un pas
précédent (`{"$step": 0, "pointer": "/entity"}`, pointeur JSON). Avec `atomic`, c'est une
transaction : tout ou rien, un seul pas d'annulation par document touché, et un échec
défait les pas déjà appliqués par leurs enregistrements d'annulation. `return` choisit les
résultats rendus : un agent fait en un appel ce qui en demandait vingt, sans que les
résultats intermédiaires entrent dans son contexte. Ce n'est pas un langage : ni boucle,
ni condition, ni variable hors des références de pas (D9 : rien n'est interprété).

#### 3.7.3 Événements

Un **sujet** est un flux nommé (`job.progress`, `scene.changed`…), déclaré comme une
commande, avec le schéma de sa charge. Chaque sujet a un anneau de capacité fixe
(`event.ring_capacity`), alloué au premier abonné. Chaque événement porte un numéro de
séquence global, l'indice de frame et l'invocation qui l'a causé.

- **Émettre ne coûte rien sans abonné** : le site d'émission lit le compteur d'abonnés du
  sujet (une lecture atomique) et s'arrête à zéro ; la charge n'est même pas construite.
- Avec abonnés, la charge est un enregistrement de taille fixe écrit dans l'anneau, sans
  allocation ; ce qui est grand se lit par une commande (l'événement porte l'identifiant).
  La sérialisation en JSON se fait sur le thread du point d'entrée, jamais dans la frame.
- **Garantie** : ordonné par sujet, au moins une fois tant que l'événement est dans
  l'anneau ; un abonné en retard reçoit `event.gap {first, last}`, jamais un silence.
- Transports : `event.subscribe` sur la socket locale (poussée) ; `event.read {topics,
  after, limit, wait_ms}`, longue attente bornée, sur toutes les surfaces ; en MCP, chaque
  sujet est une ressource `t3dd://events/<sujet>` notifiée par `subscriptions/listen`
  (`resourceSubscriptions`) ; en HTTP, un flux SSE `GET /v1/events`, décrit dans le
  manuel UTCP.

### 3.8 Annulation, journal, rejeu, identité

#### 3.8.1 Une commande, des tampons différés, un pas d'annulation

| Couche | Ce qu'elle est | Public ? | Journalisé ? | Annulable ? |
|--------|----------------|:---:|:---:|:---:|
| la commande | l'unité de pilotage : un appel typé, d'une surface ou de l'intérieur | oui | oui | selon sa classe |
| le tampon différé de l'ECS | les changements de structure qu'un système produit pendant une frame, appliqués au point de synchronisation (`ecs.md`, T-CPU-8) | non | non | non |
| le pas d'annulation | ce qu'une commande `edit` laisse dans l'historique d'un document (`scene.md`) | par `history.*` | par la commande qui l'a produit | oui |

**Règle du pas** : un appel externe produit au plus **un pas par document touché**, nommé
d'après la commande la plus extérieure. L'identité d'un pas est celle de l'**appel** (son
numéro d'invocation), d'un **lot** ou d'un **geste**, jamais une clé tirée du contenu :
deux appels successifs d'un agent sur les mêmes objets font deux pas. C'est la difficulté
relevée dans Trillion3D (étude §4.6, fusion par identifiant de contenu) ; le test
`two_calls_same_objects_two_steps` la couvre (T3D-4). Un geste (`gesture.open`,
`gesture.close`) regroupe explicitement plusieurs appels d'une interface (un glisser) en un
pas ; un agent n'en a que s'il en ouvre un. Une commande sans effet rend `unchanged` et ne
pousse rien.

Interface avec `scene.md` (esquisse) :

```rust
pub struct StepScope { pub invocation: InvocationId, pub group: StepGroup, pub label: CommandName }
pub enum StepGroup { Call, Batch(BatchId), Gesture(GestureId) }

/// Implemented by the owner of a document history (scene.md).
pub trait StepSink {
    fn record(&mut self, scope: &StepScope, document: DocumentId, entry: UndoEntry) -> Result<(), CommandError>;
    fn rollback_scope(&mut self, scope: &StepScope) -> Result<(), CommandError>; // atomic batch failure
}
```

`EditCtx` porte la `StepScope` et le `&mut dyn StepSink` ; la forme d'une `UndoEntry` et
la pile par document sont à `scene.md`.

#### 3.8.2 Relevé des appels et scripts

Chaque commande appliquée, quelle qu'en soit l'origine (interface comprise), entre au
**relevé des appels** de la session : nom, arguments validés, statut, frame
d'application, identifiants créés. Ce relevé est typé et rejouable ; il est distinct du
journal du moteur de `core.md` (`journal.*`, messages de diagnostic). C'est un anneau
(`session.calls_capacity`), alloué au premier appel, et, si le réglage le demande, recopié
en continu dans un fichier par une tâche de fond (jamais par la frame).

Un **script** (`t3dd.script.v1`, JSON Lines) est une suite d'appels : un en-tête (niveau
d'API, empreinte du catalogue, modules présents, graine d'identifiants, document de
départ), puis une ligne par appel, avec sa frame relative facultative et un résultat
attendu facultatif. `session.export_script` écrit le relevé en script ; `script.run` le
rejoue, frame par frame si les frames sont données, avec arrêt sur erreur au choix, et rend
un rapport : résultats, écarts aux résultats attendus, statut d'ensemble. Un script qui
nomme une commande d'un module absent échoue à la validation (`script.validate`), avant
toute exécution.

#### 3.8.3 Identités dans un script rejoué

Les objets créés par commande reçoivent un **identifiant stable** (`StableId` de
`core.md` : 64 bits de part de session, 64 bits de compteur) tiré d'une **source
d'identifiants** propre au relevé des appels, jamais d'un compteur partagé par tout le
processus ni de l'horloge :

- **la graine** est la part de session, un entier de 64 bits écrit en 16 chiffres
  hexadécimaux. L'hôte la fixe au démarrage : le réglage `ids.session_seed` (`core.md`) s'il
  est donné, sinon l'entropie du système ;
- **le compteur** est le rang de la création parmi les objets créés **par des commandes**
  dans cette source, à partir d'une valeur de départ ;
- l'en-tête d'un script exporté porte la graine et la valeur de départ du compteur ;
  `script.run` installe **une source à lui**, avec cette graine et ce départ, pour la
  durée du script, puis rend la source de la session. Ce que le processus a créé avant, ou
  crée à côté (systèmes, chargement), passe par d'autres sources et ne décale rien.

Ce qui doit être identique au rejeu pour redonner les mêmes identifiants : la graine, le
départ du compteur, le document de départ, et la suite des commandes qui créent. Un
script peut aussi imposer l'identifiant d'un objet qu'il crée ; un identifiant déjà pris
(par exemple en rejouant deux fois le même script dans le même document) rend
`id_conflict`, jamais un doublon. Le type `StableId` et la source (`IdSource { seed, next }`,
état sauvegardable et restaurable) vivent dans le socle (`t3dd_base`) ; **quelle** source
sert pour les objets d'un document est l'affaire de `scene.md`.

Les commandes acceptent une **référence d'objet** (`ObjectRef`) : identifiant stable,
chemin dans le document, ou poignée de session générationnelle (valide le temps du
processus ; périmée, elle rend `stale_reference`, jamais un autre objet). Les résultats
rendent l'identifiant stable **et** la poignée. La forme textuelle de ces trois références
et la source d'identifiants sont à `scene.md` et `core.md` (§13).

### 3.9 Sécurité

#### 3.9.1 Transports et identité

| Transport | Où | Par défaut | Identité de l'appelant |
|-----------|----|------------|------------------------|
| appel interne | l'interface, le code de jeu, les tests | toujours | « interne » ; portées complètes, confirmation selon la politique de l'interface |
| socket locale de l'hôte | macOS, Linux : socket de domaine Unix dans un dossier propre à l'utilisateur (droits 0700, socket 0600), plus un fichier d'annonce (hôte, projet, processus, socket, version du fil) ; Windows : selon la forme (§3.1.1), tube nommé réservé à l'utilisateur ou boucle locale TCP (spécifié, non mesuré) | allumée selon le module `link` (§3.2) | l'utilisateur du pair, lu au système et refusé s'il diffère du nôtre : `getpeereid` sous macOS, `SO_PEERCRED` sous Linux, par `nix` (forme A ou B) ou par `tokio` (forme C) ; plus le jeton de session ; au plus `link.max_connections` connexions |
| entrée-sortie standard de l'outil `t3dd` | MCP lancé par un agent | à la demande de l'agent | le processus qui a lancé l'outil |
| HTTP de l'outil `t3dd` | `127.0.0.1` littéral, port choisi au lancement et écrit dans le fichier d'annonce | **éteint** ; `t3dd serve --http` | jeton porteur obligatoire ; en-tête `Host` restreint à la boucle locale (contre la réassociation DNS) ; toute requête qui porte une `Origin` de navigateur hors de la liste est refusée (liste vide par défaut) |
| accès hors de la machine | — | **refusé au démarrage en P1** | conçu : TLS obligatoire, jeton à portées et à durée bornée ; livré quand un chantier en aura besoin |

Le **jeton de session** : 32 octets aléatoires du système (`getrandom`), créés au
lancement, écrits dans un fichier lisible du seul utilisateur, comparés en temps constant.
**Il est toujours exigé** : ce n'est pas un réglage (EX-9 : aucune restriction ne dépend
d'une case à cocher). Le nom qu'un client déclare (`clientInfo` en MCP) est consigné au
journal, jamais utilisé comme identité (CL-17).

#### 3.9.2 Portées, confirmation, approbation

Une session reçoit des **portées** : les six classes d'effet, plus `admin` (allumer ou
éteindre un transport, changer les portées) et `approve` (approuver une confirmation).
Défauts par transport (réglages, §9.4) :

| Transport | Portées par défaut | Confirmation humaine exigée pour |
|-----------|--------------------|----------------------------------|
| appel interne (interface) | toutes | `destroy`, `external` (boîte de dialogue de l'éditeur, P3b) |
| programme `t3dd` lancé sur un terminal interactif par l'utilisateur de l'hôte | toutes, `approve` compris | `destroy`, `external` (question posée au terminal) |
| socket locale, MCP, HTTP | `observe`, `control`, `edit`, `persist` | `destroy`, `external` |
| hôte lancé par `t3dd … --grant <portées>` (CI) | celles données, écrites au journal | aucune, si `--grant` l'a dit |

**`approve` ne s'accorde jamais à MCP ni à HTTP** (constante) : un agent ne confirme pas
lui-même ce qui demande une personne. Une commande à confirmer rend `needs_confirmation`
avec un jeton et un résumé (le plan de l'essai à blanc) ; une personne l'approuve par
l'interface ou par `t3dd confirm <jeton>` sur un terminal interactif. En MCP `2026-07-28`,
si le client sait demander une saisie (`elicitation`), la réponse est un
`input_required` (requêtes à plusieurs allers-retours) qui montre le plan à la personne ;
l'acceptation revient avec l'appel rejoué.

#### 3.9.3 Rejeu sûr après une coupure

Le relais `t3dd` ne rejoue de lui-même que les appels `observe`. Un appel qui écrit, coupé
par la chute du lien, rend `link.interrupted`. Tout appel peut porter une **clé de
requête** ; l'hôte garde les `link.request_keys_kept` dernières clés avec leur résultat :
rappeler avec la même clé rend le résultat déjà obtenu au lieu de réexécuter. Trillion3D
demande à l'agent de vérifier l'état à la main (étude §6.3) ; ici, rappeler est sûr.

### 3.10 L'interface est un client comme les autres

L'interface (P3b) ne reçoit qu'un **émetteur de commandes** : une entrée de menu, un
raccourci, un bouton se déclarent avec une `CommandRef` (constante générée par la macro,
donc forcément une commande inscrite) et des arguments. Aucune autre voie d'écriture n'est
exposée aux crates d'interface. Le test de parité parcourt toutes les liaisons d'interface
(menus, raccourcis, boutons déclarés) et échoue si l'une ne résout pas une commande
présente ; en P1 la liste est vide, P3b la remplit. La grisure d'une entrée lit la
disponibilité de sa commande (même raison que l'erreur).

### 3.11 Ce que ce registre fournit au registre de réglages, et ce qu'il lui laisse

| Fourni par ce design | Laissé à `reglages.md` |
|----------------------|-------------------------|
| la grammaire des noms (`domaine.nom`, même règle, même liste de domaines possédés par les modules) | le stockage, les sources de valeur et leur ordre (conçu à partir de REG-5), les profils, les fichiers |
| le rédacteur de schémas (réflexion → JSON Schema), bornes, unités, descriptions | la déclaration d'un réglage et ce que la compilation en vérifie |
| des commandes génériques par lesquelles **tous** les réglages se lisent et s'écrivent (par exemple `setting.get`, `setting.set`, `setting.list`, `setting.describe` ; noms arrêtés par `reglages.md`) : pas une commande par réglage, le catalogue ne gonfle pas avec leur nombre | la provenance, les refus par priorité, les bornes, la portée d'écriture |
| l'enveloppe : `unchanged` pour une écriture identique ; `warnings` pour une valeur masquée par une source plus forte ; l'état effectif rendu | la lecture sans coût dans les systèmes, la résolution aux frontières de frame |
| le sujet d'événements `setting.changed`, émis **seulement** quand la valeur effective change | l'invalidation fine des consommateurs |
| les classes d'effet : écrire un réglage de session est `control`, écrire un fichier de réglages est `persist` | quels réglages un joueur peut changer dans un jeu livré |
| `module_absent` et `module_off` pour les réglages d'un module absent ou éteint (même annuaire de modules) | le test C-9 |

### 3.12 Les trois surfaces

Toutes trois lisent le **même catalogue**, transmis une fois par l'hôte à l'outil `t3dd`
avec son empreinte, et gardé sur disque par empreinte : sans hôte, la liste s'affiche et
un appel répond comment lancer ou rejoindre un hôte.

#### 3.12.1 Terminal (`t3dd_cli`, programme `t3dd`)

- Arbre de sous-commandes construit à l'exécution depuis le catalogue avec l'interface de
  construction de `clap` : `t3dd frame step --steps 4`, `t3dd call frame.step --args
  '{"steps":4}'`. Aucune seconde définition des arguments : un champ est une option
  `--champ`, un champ composé se donne en JSON ou par `--args`.
- Sortie JSON (l'enveloppe) quand la sortie n'est pas un terminal, ou avec `--json` ;
  rendu humain sinon (tableaux pour les listes, clé : valeur pour les objets).
- `t3dd script run <fichier>`, `t3dd events follow --topics …` (une ligne JSON par
  événement), `t3dd confirm <jeton>`, `t3dd hosts` (hôtes annoncés), `t3dd mcp`,
  `t3dd serve --http`, `t3dd utcp manual`.
- Statut de sortie stable :

| Statut | Sens |
|:---:|------|
| 0 | `done` ou `unchanged` (pour un script : tous les appels) |
| 1 | `failed` : la commande a échoué |
| 2 | ligne de commande non comprise : `unknown_command`, `invalid_arguments` |
| 3 | refusé : `permission_denied`, `needs_confirmation`, `unavailable`, `unsupported_in_mode`, `module_off`, `module_absent` |
| 4 | lien : aucun hôte, `link.interrupted`, `timeout` du transport |
| 5 | partiel : lot ou script sans arrêt sur erreur, au moins un appel en échec |

Les statuts 0, 1 et 2 gardent le sens qu'ils avaient dans l'outillage de P0
(`workspace.md` §9).

#### 3.12.2 MCP (`t3dd_mcp`, sur `rmcp`)

- **Version visée : `2026-07-28`**, la révision courante de la spécification (sans session,
  sans poignée de main d'initialisation, `server/discover`, en-têtes `Mcp-Method` et
  `Mcp-Name`, listes avec `ttlMs` et `cacheScope`, `subscriptions/listen`, requêtes à
  plusieurs allers-retours). `2025-11-25` reste acceptée pour les clients qui ne l'ont pas
  encore. `rmcp` 3.10.0 passe les suites de conformité des deux versions, serveur et
  client, à 100 % (feuille de route du SDK, lue le 2026-11-17).
- Transports : entrée-sortie standard (`t3dd mcp`), HTTP en flux sur la boucle locale
  (`t3dd serve --http`, chemin `/mcp`).
- **Exposition** (réglage `mcp.exposure`) : `search` par défaut : trois méta-outils
  (`command.search`, `command.describe`, `command.call`) et une **liste épinglée** courte
  (`session.info`, `command.list`, `event.read`, `job.wait`, et les commandes que le
  projet épingle), soit un appel initial de moins de 8 Kio quel que soit le catalogue ;
  `domains` : les outils natifs des domaines choisis ; `all` : tout le catalogue en outils
  natifs, paginé, ordre déterministe (le nom), `ttlMs` long et `cacheScope: private`.
- Nom d'outil = nom de commande (le point est admis par `2026-07-28`) ; `title` ;
  description = `summary`, `details`, classe d'effet et annulation ; `inputSchema` et
  `outputSchema` du catalogue. `outputSchema` décrit l'enveloppe entière, de sorte que
  `structuredContent` s'y conforme même en échec.
- Résultat : `structuredContent` = l'enveloppe ; un bloc texte qui la recopie en JSON
  (recommandation de compatibilité de la spécification ; réglage `mcp.text_mirror`) ; une
  image typée devient un bloc image. Erreur de commande : `isError: true` avec le code et
  le message ; seuls un outil inconnu et une requête malformée sont des erreurs JSON-RPC
  (`-32602`), comme la spécification le demande.
- Travaux de fond : jeton de progression → `notifications/progress` ; extension
  `io.modelcontextprotocol/tasks` quand le client la déclare, sinon ticket `job` et
  `job.wait`. Annulation MCP → `job.cancel`, ou retrait de la file si la commande n'est
  pas encore appliquée.
- Consignes du serveur : « commencez par `session.info` puis `command.search` ; vérifiez
  l'effet par une lecture ; une commande `destroy` demande une personne ».
- Plan B si `rmcp` sérialise trop lentement une grande liste : pages pré-sérialisées
  servies sous lui `[à mesurer : banc préparatoire prep-commandes-mcp-liste]`.

#### 3.12.3 UTCP (`t3dd_utcp`)

- **Version visée : UTCP 1.1**, dernière version publiée de la spécification (le dépôt
  publie les versions 0.1, 1.0 et 1.1 ; dernier commit du 2026-09-16, qui re-coupe 1.1
  avant 1.2). Le manuel déclare `"utcp_version": "1.1.0"` et `manual_version` = le niveau
  d'API du catalogue. La spécification est encore marquée « brouillon » sur son site.
- Le manuel est **généré du catalogue**, par une fonction pure ; aucune crate UTCP tierce
  (`rs-utcp` refusée, DEC-061) ; il se lit par `utcp.get_manual`, s'écrit par
  `utcp.export_manual`, se sert en `GET /utcp` quand HTTP est allumé.
- Chaque outil : `name`, `description`, `inputs`, `outputs` (l'enveloppe), `tags` (domaine,
  classe d'effet, module), `average_response_size` (mesuré par l'hôte de test), et un
  `tool_call_template` :
  - `http` (quand HTTP est allumé) : `POST http://127.0.0.1:<port>/v1/commands/<nom>`,
    `body_field: "args"`, `dry_run` en paramètre de requête, authentification par
    `api_key` dans l'en-tête `Authorization` lue d'une variable d'environnement ; adresse
    de boucle locale **littérale**, seule forme HTTP en clair que la bibliothèque de
    référence 1.2 accepte ;
  - `cli` (toujours) : `t3dd call <nom> --args UTCP_ARG_args_UTCP_END`. La bibliothèque de
    référence passe la valeur par une variable d'environnement, pas par substitution dans
    le texte du script (lu dans son source le 2026-11-17) ; de notre côté, `--args` n'est
    lu que comme du JSON strict, et rien ne passe par un interpréteur de commandes ;
  - `sse` pour `event.read` en flux.
  Le champ `allowed_communication_protocols` (1.1) nomme exactement les protocoles que le
  manuel emploie.
- **Conformité** : la spécification ne publie pas de schéma JSON du manuel. Ce design
  écrit le nôtre, à partir des pages de la version 1.1 (manuel, outil, gabarits `http`,
  `cli`, `sse`), versionné dans la crate avec la date de lecture ; le test
  `utcp_manual_conforms` valide chaque manuel généré contre lui, vérifie que chaque outil
  a ses deux schémas, que chaque gabarit HTTP vise une adresse de boucle locale littérale,
  et que les noms d'outils sont ceux du catalogue. Un essai d'interopérabilité avec la
  bibliothèque de référence (Python, MPL-2.0, jamais liée) reste hors du dépôt : question 1
  au mainteneur (§13).

### 3.13 Mode sans fenêtre et capacités de l'hôte

Un hôte se lance en mode `headless` (sans fenêtre, sans GPU), choisi **avant**
l'initialisation des systèmes. Il annonce ses **capacités** (`gpu`, `window`, `editor`,
`audio_device`…) ; une commande dont une capacité requise manque reste au catalogue et
rend `unsupported_in_mode` avec la raison (« sans GPU : pas de capture ; relancez sans
`--headless` »), jamais un silence (EX-5, CL-8). Quand la boucle de frame est en pause et
qu'aucune commande n'arrive, l'hôte dort : zéro CPU (D16). Une commande qui arrive le
réveille et s'applique à une frontière « commandes seules », sans avancer la simulation.
`t3dd script run --launch <hôte> --headless` fait d'un script un traitement par lots avec
un statut de sortie (Q-6).

### 3.14 L'outillage de P0 rejoint le registre, sans que le moteur dépende de lui

Le graphe des crates interdit au moteur de dépendre de `xtask`. Le sens inverse est
permis : `xtask` dépend de `t3dd_command` (couche 1, léger : `serde`, `serde_json`, la
réflexion), déclare ses commandes avec la même macro, dans le domaine `dev`, et devient un
**fournisseur externe** de commandes :

- `cargo xtask catalog` écrit son catalogue (`t3dd.catalog.v1`) ;
- `cargo xtask call <nom> --args '<json>'` exécute et écrit l'enveloppe ;
- l'outil `t3dd` **fédère** ce fournisseur : ses commandes apparaissent dans le terminal
  (`t3dd dev build-time measure --mode cold --trials 5`), dans MCP et dans le manuel
  UTCP, et s'exécutent en processus enfant, en travail de fond, jamais dans un hôte.

| Outil de P0 (`workspace.md` §9) | Commande | Classe |
|---------------------------------|----------|--------|
| `cargo xtask build-time <cold\|incremental\|no-change>` | `dev.build_time.measure` ; résultat `t3dd.build-time.v1` inchangé | `persist` (écrit dans son dossier de build et sa sortie) |
| `cargo xtask crate-graph` | `dev.crate_graph.check` ; chaque violation garde son identifiant stable | `observe` |
| `bench/temps-de-build/measure.sh` (portée en Rust, DEC-100) | `dev.build_time.run_series` ; ses trois seuils deviennent des réglages | `persist` |
| `tools/check.sh <étape>` | `dev.check.run {steps}` ; enveloppe par étape (le script reste en bash jusqu'à son portage) | `observe` |
| état de l'instrumentation | `profiling.status` (compilée ou non, profileur connecté, port, version du protocole), déclarée par la façade de `core.md` pour `t3dd_profiling` (couche 0) | `observe` |

La ligne de commande actuelle de `cargo xtask` change : c'est un amendement de
`workspace.md`, lot d'outillage de P1 (§14). `xtask` ne prend ni `tokio`, ni `rmcp`, ni
`clap`.

## 4. API publique

Esquisses de signatures. Les génériques n'apparaissent que dans de minces fonctions en
ligne qui effacent le type aussitôt et délèguent à un cœur non générique (D14).

```rust
// t3dd_command — declarations (static, produced by the macros)
pub struct CommandDecl { /* name, title, summary, details, effect, phase, module,
                            args: &'static TypeDesc, result: &'static TypeDesc, examples,
                            errors, undo, requires, when_module_off, idempotent, since,
                            deprecated, entry: Entry */ }
pub enum Effect { Observe, Control, Edit, Persist, Destroy, External }
pub enum Phase { Immediate, FrameBoundary, Background }
pub struct CommandSet { pub module: ModuleName, pub commands: &'static [&'static CommandDecl],
                        pub topics: &'static [&'static TopicDecl] }

// registry
pub struct RegistryBuilder;
impl RegistryBuilder {
    pub fn new(directory: &'static ModuleDirectory) -> Self;
    pub fn add_set(&mut self, set: &'static CommandSet) -> Result<(), RegistrationError>;
    pub fn freeze(self, host: HostProfile) -> Result<Registry, RegistrationError>;
}
pub struct Registry; // frozen; catalog bytes built once
impl Registry {
    pub fn call(&self, call: CallRequest, origin: Origin) -> CallTicket;          // never panics
    pub fn catalog(&self) -> &CatalogBytes;                                       // cached
    pub fn describe(&self, name: &str) -> Result<&[u8], CommandError>;           // cached bytes
    pub fn fingerprint(&self) -> CatalogFingerprint;
    pub fn sender(&self) -> CommandSender;                                        // for systems and UI
}

/// Typed submission from a system or the UI: zero allocation (frame arena).
pub struct CommandSender;
impl CommandSender {
    #[inline]
    pub fn send<C: TypedCommand>(&self, args: C::Args) -> Ticket { self.send_erased(C::ID, &args) }
    pub fn send_erased(&self, id: CommandId, args: &dyn ErasedArgs) -> Ticket;
}

/// Called by the frame loop at the command boundary (frame.md places it).
pub struct BoundaryInput<'w> { pub world: &'w mut dyn WorldAccess, pub steps: &'w mut dyn StepSink,
                               pub frame: FrameIndex, pub budget: BoundaryBudget }
pub fn apply_boundary(registry: &Registry, input: BoundaryInput<'_>) -> BoundaryReport;

/// Provided by the façade (core.md) on top of the scheduler (ordonnanceur.md).
pub trait BackgroundRunner: Send + Sync { fn spawn(&self, job: JobTask) -> Result<(), CommandError>; }

/// External surfaces reach a registry only through this port (in-process or via link).
pub trait CommandPort: Send + Sync {
    fn call(&self, request: WireCall, reply: Box<dyn FnOnce(WireOutcome) + Send>);
    fn catalog(&self) -> CatalogSnapshot;
    fn subscribe(&self, topics: &[TopicName], sink: Box<dyn EventSink>) -> Result<SubscriptionId, CommandError>;
}

/// The only thing the frame calls to tell the endpoint that envelopes wait (§5).
/// Implemented by t3dd_link with the form kept in §3.1.1; lock-free, never allocates.
pub trait OutboundWaker: Send + Sync { fn wake(&self); }

// t3dd_link — host side (a module: core.md's EngineModule) and client side
pub static LINK_MODULE: ModuleDescriptor; // name "link"; declare: link.* ; start: endpoint ; stop: close
pub struct LinkClient; // blocking client for t3dd and tests; implements CommandPort
impl LinkClient { pub fn attach(announcement: &HostAnnouncement, token: &SessionToken) -> Result<Self, LinkError>; }

// t3dd_mcp, t3dd_utcp, t3dd_cli
pub fn mcp_server(port: std::sync::Arc<dyn CommandPort>, settings: &McpSettings) -> McpServer; // rmcp handler
pub fn utcp_manual(catalog: &CatalogSnapshot, endpoints: &UtcpEndpoints) -> UtcpManual;          // pure
pub fn cli_tree(catalog: &CatalogSnapshot) -> clap::Command;                                     // pure
```

`Arc` n'apparaît que dans l'outil `t3dd` et le point d'entrée, jamais dans les données de
jeu (D1).

## 5. Modèle d'exécution

| Travail | Où | Quand |
|---------|----|-------|
| commandes `immediate` (catalogue, description, recherche, journal, état des modules, lecture d'événements) | le thread de l'appelant : thread du point d'entrée, ou thread de l'interface | tout de suite ; elles ne lisent que des données figées ou lisibles sans verrou |
| commandes `frame_boundary` | la **frontière de commandes**, un point de synchronisation au début de chaque pas de simulation, avant les systèmes (proposé à `frame.md`) | dans l'ordre total (frame, numéro d'arrivée) ; les lectures de la frontière peuvent tourner en parallèle sur les workers (accès en lecture déclaré), les écritures ensuite, l'une après l'autre |
| commandes `background` | tâches de l'ordonnanceur (`BackgroundRunner`) | dès que l'ordonnanceur les prend ; jamais dans la frame |
| point d'entrée `link` | **threads dédiés** `t3dd-link-*`, créés par l'ordonnanceur (threads dédiés listés ici, `07-conventions-rust.md`), qualité de service « utilitaire » sous macOS : selon la forme de §3.1.1, un thread (B, C) ou un thread d'accueil, un lecteur par connexion et un écrivain (A, au plus 2 + `link.max_connections`) | seulement si le module `link` est allumé ; au repos, ils dorment dans une attente du système, zéro CPU |
| outil `t3dd` | un autre processus | — |

**Les threads du point d'entrée** lisent les messages de la socket, désérialisent et
valident les arguments (allocations permises : ce n'est pas la frame), posent l'appel prêt
dans la **file d'entrée**, reçoivent les résultats par la **file de sortie**, et les
sérialisent. Ils ne font ni lecture de l'entrée standard, ni fichiers, ni résolution de
noms. Forme C seulement : le runtime `tokio` est `current_thread` et ne crée jamais de
thread de blocage.

**Frame ↔ point d'entrée, sans verrou ni attente** :

1. entrée : file bornée sans verrou, à plusieurs producteurs (point d'entrée, interface,
   systèmes) et un consommateur (la frontière) ; pleine, l'appel rend `busy` avec un délai
   conseillé — jamais d'attente du producteur ;
2. frontière : une lecture atomique de « file vide ? » ; vide, elle ne fait rien d'autre ;
3. sortie : la frontière pose les enveloppes dans une file bornée sans verrou, puis, **une
   fois par frontière au plus et seulement si elle a posé quelque chose**, appelle
   `OutboundWaker::wake` : `Thread::unpark` de l'écrivain (forme A), `mio::Waker::wake`
   (forme B), ou un octet non bloquant dans une socket de réveil (forme C, `WouldBlock`
   ignoré). Jamais `Notify` ni un canal de `tokio` côté frame : ils prennent un verrou
   interne ou peuvent allouer `[à mesurer : banc préparatoire prep-commandes-reveil]` ;
4. réveil de la boucle en pause : quand la boucle dort (pause, scène immobile), le point
   d'entrée appelle la poignée de réveil de `frame.md` après avoir posé un appel.

**Budget par frontière** (`command.boundary_budget_us`) : la frontière applique les
commandes tant que le budget n'est pas dépassé ; la suivante attend la frontière suivante.
Une commande n'est jamais coupée, l'ordre n'est jamais changé, et la frame d'application
réelle est écrite au journal (le rejeu la respecte). Un hôte sans fenêtre de CI peut
mettre le budget à « sans limite ». Une commande qui dépasse seule le budget est signalée
au journal (avertissement « commande lente à la frontière », avec sa durée) : c'est un
défaut de cette commande, qui doit passer en `background`.

**Place dans le pipelining** : la frontière précède la simulation du pas N+1 ; elle ne
touche ni la préparation du rendu N ni le GPU N-1 (D3). Les lectures d'état faites à la
frontière voient l'état stable de fin du pas N.

## 6. Mémoire

| Donnée | Allocateur | Durée de vie | Sur le chemin de la frame ? |
|--------|------------|--------------|-----------------------------|
| déclarations, descripteurs de types | statiques (binaire) | programme | lus seulement |
| octets du catalogue (index compact, descriptions complètes) | un bloc alloué au gel du registre | jusqu'au prochain gel (rechargement à chaud, P7) | non |
| file d'entrée, file de sortie | anneaux de capacité fixe, alloués au démarrage du point d'entrée (ou de l'interface) | session | oui : écriture et lecture sans allocation |
| appel venu d'une surface : arguments typés | alloués par le thread du point d'entrée ; la boîte traverse la file, revient avec le résultat et est libérée par le point d'entrée | un appel | la frame ne fait ni allocation ni libération pour router |
| appel interne d'un système (`CommandSender`) | aréna de frame (`core.md`) | jusqu'à la frontière | oui : zéro allocation du tas |
| résultat typé | alloué par le gestionnaire s'il le faut (par exemple une liste) | un appel | dépend de la commande : une commande déclarée `alloc_free` n'alloue rien (test) ; les autres sont comptées à part (ci-dessous) |
| erreur rendue à la frontière | texte statique et arguments de taille fixe, formatés à la sérialisation (§3.5.3) | un appel | aucune allocation |
| anneaux d'événements | un par sujet, alloué au premier abonné, enregistrements de taille fixe | tant qu'un abonné existe, plus la rétention | écriture sans allocation |
| relevé des appels | anneau alloué au premier appel | session | une écriture d'enregistrement fixe par commande appliquée |
| table des travaux, clés de requête gardées | tables de capacité fixe (réglages) | session | non |

**Budgets proposés** (à confirmer par `bench/commandes-latence`, banc annoncé) :

| Mesure | Budget |
|--------|--------|
| frontière sans commande | ≤ 50 ns, aucune allocation |
| frontière avec une commande `control` simple (`frame.step`) depuis une surface | routage ≤ 2 µs hors gestionnaire, aucune allocation sur la frame |
| réveil du point d'entrée par la frame | ≤ 5 µs au p99, une fois par frontière au plus |
| `command.describe` côté hôte | ≤ 5 µs (copie d'octets) |
| gel du registre et construction du catalogue, 1 000 commandes | ≤ 20 ms au démarrage `[à mesurer]` |
| aller-retour d'une commande `immediate` par la socket locale | ≤ 100 µs au p50, ≤ 500 µs au p99 |
| aller-retour d'une commande `frame_boundary` | ≤ une frame + 500 µs au p99 |
| index compact du catalogue | ≤ 96 octets par commande en moyenne |
| appel initial MCP en mode `search` | ≤ 8 Kio |
| mémoire au repos, module `link` éteint | aucune allocation du module |

**Ce que le test C-2 compte quand la frontière applique des commandes.** Rien n'est
retranché, rien n'est compté deux fois :

1. **C-2 au sens de `core.md` §12** : frames en régime établi, point d'entrée allumé mais
   sans appel. Fenêtre ouverte du début à la fin de la frame : 0 allocation exigée. Les
   threads du point d'entrée, endormis, n'allouent rien ; s'ils allouaient, le compteur
   global le verrait et le test échouerait.
2. **`boundary_allocates_nothing`** (ce design) : des frames dont la frontière applique des
   commandes déclarées `alloc_free` (par exemple `frame.step`, `frame.pause`,
   `job.status`, `module.describe` à résultat de taille fixe), venues d'un système et d'une
   surface. La fenêtre compte **par thread** : les threads du graphe de frame doivent
   rester à 0 ; les allocations des threads du point d'entrée (lecture du JSON, boîte de
   l'appel, sérialisation) sont **relevées et publiées à part**, par appel, jamais
   ajoutées ni ôtées du compte de la frame. L'allocateur de comptage de `core.md` doit
   donc savoir compter par thread (§13).
3. **Une commande qui n'est pas `alloc_free`** (une liste, une création d'entités) alloue
   par nature. Une frontière qui en applique une n'est pas une frame en régime établi :
   le test la compte à part, nomme la commande et son nombre d'allocations, et le banc
   `bench/commandes-latence` les publie. La déclaration `alloc_free` est vérifiée par le
   test (une commande qui la porte et alloue fait échouer le test).

**Quand rien ne change** : aucune commande, aucun abonné, point d'entrée éteint : rien
n'est construit, rien n'est sérialisé, aucun thread ne tourne. Le catalogue n'est jamais
reconstruit à une demande : un compteur `catalog_builds` le prouve (test).

## 7. Défauts évités

| # | S'applique ? | Réponse du design | Vérification |
|---|:---:|---|---|
| D1 | oui | Le registre est fait de données statiques, adressées par index (`CommandId`) ; travaux et abonnements par poignées générationnelles ; références d'objets par identifiant stable ou poignée (§3.8.3) ; aucun `Rc`/`Arc` dans les données de jeu (seulement dans l'outil `t3dd` et le point d'entrée). | Relecture ; `stale_reference` testé sur une poignée périmée |
| D2 | oui | Les commandes s'appliquent à un point de synchronisation du graphe de frame ; les lectures de la frontière tournent en parallèle ; les travaux longs vont à l'ordonnanceur ; les seuls threads hors du graphe de frame sont ceux du point d'entrée (`t3dd-link-*`), listés ici, en nombre borné (§3.1.1), créés par l'ordonnanceur. | Test `no_link_thread_when_off` ; compte des threads de l'hôte, module allumé : celui de la forme retenue (§12) |
| D3 | oui | La frontière précède la simulation du pas N+1 et n'attend ni le rendu ni le GPU. | Relecture de l'intégration dans `frame.md` ; banc `bench/commandes-latence` |
| D4 | oui | Routage sans allocation côté frame (§6) ; appels internes dans l'aréna de frame ; anneaux préalloués. | Test d'allocation C-2 avec commandes en vol (`boundary_allocates_nothing`) |
| D5 | oui | Déclarations par macros dérivées à la compilation ; schémas écrits une fois depuis les descripteurs statiques de la réflexion ; aucune recherche par nom ni réflexion à l'appel (index). | Compteur `catalog_builds` ; relecture des macros |
| D6 | non | Sans objet : aucun pipeline GPU. | — |
| D7 | non | Sans objet : aucun rendu. | — |
| D8 | non | Sans objet : aucune synchronisation GPU. | — |
| D9 | oui | Les scripts et les lots sont des données (suites d'appels avec références), sans boucle ni condition : rien n'est interprété ; les commandes sont du Rust compilé. | Relecture du format `t3dd.script.v1` |
| D10 | oui | Ajouter une commande = une fonction annotée, recompilée par l'incrémental, sans génération de code séparée ; le catalogue sait se reconstruire au rechargement à chaud (P7) et l'annonce (`command.catalog_changed`, `notifications/tools/list_changed`). | C-1 mesuré avec les crates de commandes ; test de regel du registre |
| D11 | oui | Les protocoles publics vivent dans l'outil `t3dd`, hors de l'hôte ; un message malformé rend une erreur, jamais un arrêt de l'hôte. | Test `malformed_wire_never_panics` (entrées aléatoires) ; test de coupure du relais pendant un appel |
| D12 | non | Sans objet pour le registre : les commandes sont locales à une machine ; la réplication n'est pas une commande (`reseau.md`). Les arguments de position utilisent les positions `f64` de `t3dd_math`. | — |
| D13 | oui | Aucune entrée-sortie dans la frame : le journal sur fichier, les écritures et les lectures de fichiers passent en tâche de fond ou sur le thread du point d'entrée. | Relecture ; banc `bench/commandes-latence` (aucune frontière au-delà du budget) |
| D14 | oui | Les crates du moteur ne dépendent que de `t3dd_command` (léger : `serde`, `serde_json`, réflexion) ; `rmcp`, `hyper`, `clap` ne compilent que pour l'outil `t3dd` ; le jeu qui prend `link` ne lie que la forme retenue en §3.1.1 (la bibliothèque standard et `nix`, `mio`, ou `tokio`) ; génériques limités à des fonctions en ligne qui délèguent. | C-1 avec du vrai code ; `[à mesurer : banc préparatoire prep-commandes-compilation]` |
| D15 | oui | Budget par frontière ; une commande lente est signalée et doit passer en tâche de fond ; aucune attente bloquante. | Banc `bench/commandes-latence` : temps de frontière p99 sous rafale de 1 000 appels |
| D16 | oui | Sans client : aucun thread, aucune socket, une lecture atomique par frontière ; sans abonné : aucun événement construit ; catalogue jamais reconstruit à la demande ; boucle en pause endormie jusqu'à un appel. | Test `no_link_thread_when_off` ; banc, scénario « au repos » ; C-5 de `p1-simulation` avec et sans module `link` |

Défauts locaux relevés par la spec :

| Défaut de spec | Réponse du design | Vérification |
|----------------|-------------------|--------------|
| `AUT-F1` aucun modèle unifié | une déclaration, un registre, une enveloppe ; toutes les surfaces dérivées | C-8, `parity_*` |
| `AUT-F2` texte libre sans schéma | arguments et résultats typés, schémas JSON 2020-12 | `utcp_manual_conforms`, `schemas_validate_examples` |
| `AUT-F3` résolution « premier gagnant » | un nom désigne une seule commande ; doublon refusé au gel ; aucun état implicite (joueur) | test d'unicité au gel |
| `AUT-F4` tout sur le thread de jeu, hors frontière | phases déclarées ; frontière définie ; travaux de fond sur l'ordonnanceur | banc `bench/commandes-latence` |
| `AUT-F5` aucun retour pour les commandes différées | toute commande rend une enveloppe, différée ou non | `deferred_call_returns_envelope` |
| `AUT-F6` sécurité laxiste | jeton toujours exigé, boucle locale, `Host` et `Origin` vérifiés, portées, pair Unix vérifié, distant refusé en P1 | tests `link_rejects_*`, `http_rejects_*` |
| `AUT-F7` pas de transaction ni d'essai à blanc | essai à blanc universel (compilation), lots atomiques, un pas par appel | `every_mutating_command_has_plan` (garanti par la macro), `atomic_batch_rolls_back` |
| `AUT-F8` commandes d'interface non pilotables | l'interface ne peut appeler que des commandes (`CommandRef`) | parité dans les deux sens (P3b remplit) |
| `AUT-F9` codes non stables | liste fermée, versionnée, déclarée par commande | `every_outcome_has_declared_code` |
| `AUT-F10` découvrabilité hétérogène | `command.list`, `search`, `describe`, `catalog`, outillage fédéré | parité |
| `AUT-F11` exposition liée à la réflexion et aux macros | une annotation sur une fonction suffit ; la réflexion ne sert qu'à décrire les types, pas à exposer | relecture |
| `AUT-F12` rejouabilité faible | journal, export, rejeu, identifiants déterministes | `replay_twice_same_results_and_ids` |
| `AUT-F13` événements éparpillés | un bus de sujets numérotés, sur toutes les surfaces | `events_gap_reported`, `events_ordered_per_topic` |
| `AUT-F14` disponibilité selon le type de build | même registre dans tous les builds ; seul le module `link` (pris par défaut) gouverne l'accès externe, et un jeu peut l'allumer | test : un hôte au profil « jeu livré » répond par `link` allumé |
| `AUT-F15` console sans joueur silencieuse | aucune commande ne dépend d'un joueur ; une condition manquante rend `unavailable` avec sa raison | relecture des déclarations |
| `AUT-F16` pilotage IA expérimental, éditeur seulement | MCP et UTCP pour tout hôte (jeu, exemple, éditeur), par le même relais | test d'intégration sur `p1-simulation` |
| `AUT-F17` Python, éditeur seulement, démarrage lent | aucun interpréteur : le terminal, MCP et UTCP appellent du Rust compilé ; un hôte sans fenêtre suffit | — |
| `AUT-F18` tube nommé propre à une plateforme | socket locale sur les trois systèmes (tube nommé sous Windows, même protocole) | macOS mesuré ; Windows et Linux : CI |
| `AUT-F19` priorités qui contredisent l'intuition | renvoi à `reglages.md` ; ce design rend la source qui masque dans `warnings` | — |
| `AUT-F20` réglage inconnu ignoré en silence | renvoi à `reglages.md` ; pour les commandes : `unknown_command` ou `module_absent`, jamais un silence | test |
| `AUT-F21` écriture non typée | désérialisation stricte, aucune conversion silencieuse | `unconvertible_value_refused` |
| `AUT-F22` ni bornes ni unité | bornes et unités dans la déclaration des types, validées à chaque écriture et publiées au schéma (réglages : `reglages.md`) | test validateur / schéma |
| `AUT-F23` deux systèmes de déclaration | une seule réflexion, un seul rédacteur de schéma pour les commandes et les réglages | relecture |
| `AUT-F24` valeur déclarée ≠ effective | renvoi à `reglages.md` ; une écriture rend l'état effectif relu | `write_returns_effective_state` |
| `AUT-F25` moment d'effet non déclaré | phase déclarée par commande ; moment d'effet des réglages : `reglages.md` | — |
| `AUT-F26` invalidation grossière | `setting.changed` seulement sur changement effectif ; abonnements par sujet | renvoi à `reglages.md` |
| `AUT-F27` intention perdue à l'enregistrement | renvoi à `reglages.md` | — |
| `AUT-F28` résultat difficile à prévoir à priorité égale | ordre total des commandes (frame, arrivée), écrit au journal ; réglages : `reglages.md` | `boundary_order_is_total` |
| `AUT-F29` retour d'écriture pauvre | `done` / `unchanged` / `failed`, état effectif, avertissements typés | `write_returns_effective_state` |
| `AUT-F30` niveaux de qualité : aide inexacte | renvoi à `reglages.md` et `niveaux-de-rendu.md` ; l'aide est générée du schéma, elle ne peut pas annoncer d'autres bornes | — |
| `AUT-F31` chaîne de profils : cas dégénérés | renvoi à `reglages.md` | — |

## 8. Techniques appliquées

| Technique | Niveau | Appliquée ici ? | Comment | Statut sur la machine de référence |
|-----------|:---:|:---:|---------|------------------------------------|
| `T-PIL-1` registre unique d'où dérivent terminal, MCP, UTCP | MUST | oui | §3.3, §3.12 | mesurable |
| `T-PIL-2` mode sans fenêtre | MUST | oui, pour P1 | §3.13 ; P2, P3b et P8 l'étendent au GPU et à l'éditeur | mesurable |
| `T-PIL-3` test de parité en CI | MUST | oui | §12 | mesurable |
| `T-CPU-5` files sans verrou, pas de mutex sur le chemin d'une frame | MUST | oui | §5 : files bornées, octet de réveil | mesurable |
| `T-LAT-6` rien de bloquant dans une frame | MUST | oui | §5, D13 | mesurable |
| `T-CPU-3` mimalloc, arènas de frame, pools | MUST | oui (usage) | appels internes dans l'aréna de frame ; tables de capacité fixe | mesurable |
| `T-CPU-8` changements différés appliqués en lot | SHOULD | oui | la frontière de commandes est un point de synchronisation ; les changements de structure passent par les tampons de l'ECS | mesurable |
| `T-CPU-1` SoA, alignement, faux partage | MUST | oui (ce qui le concerne) | têtes et queues des files sur des lignes de 128 octets distinctes | mesurable |
| `T-CPU-4` ordonnanceur conscient de la topologie | MUST | oui (usage) | les threads `t3dd-link-*` en qualité de service « utilitaire », pour qu'ils ne prennent pas un cœur performance au repos | adaptée |
| `T-REG-1`, `T-REG-3` registre et couverture des réglages | MUST | fournis à `reglages.md` | §3.11 | mesurable |
| `T-CPU-2`, `T-CPU-6`, `T-CPU-7` | — | sans objet | aucune boucle de calcul, aucun pas de simulation, aucun gros tas | — |

### État de l'art

Recherches du 2026-11-17. Rien ne touche à l'image ; le temps de frame n'est touché que
par la frontière (§5).

| Technique récente | Source et date | Gain attendu ici | Retenue ? | Mesure qui le justifie ou banc qui le montrera |
|-------------------|----------------|------------------|:---:|---------------------------------------------------|
| MCP sans état (`2026-07-28`) : plus de session ni de poignée de main, version et capacités dans chaque requête, `server/discover` | https://modelcontextprotocol.io/specification/2026-07-28/changelog ; https://blog.modelcontextprotocol.io/posts/2026-07-28/ (2026-07-28) | aucun état de connexion côté relais ; relance d'un relais sans perte | oui | `rmcp` 3.10.0 : conformité `2026-07-28` 100 % (feuille de route du SDK) ; test d'intégration |
| Listes MCP en cache (`ttlMs`, `cacheScope`), ordre déterministe | même changelog, SEP-2549 | le client ne redemande pas la liste ; meilleur taux de cache des invites | oui | test : deux `tools/list` identiques octet pour octet |
| `outputSchema` et `structuredContent` en JSON Schema 2020-12 complet | page « Tools », `2026-07-28`, SEP-2106 | résultats typés lisibles sans analyse de texte | oui | `parity_mcp_schemas` |
| Requêtes à plusieurs allers-retours (`input_required`) pour demander une saisie | changelog, SEP-2322 | confirmation humaine dans le client même | oui | test d'intégration de la confirmation |
| Extension des travaux (`io.modelcontextprotocol/tasks`), `subscriptions/listen` | changelog, SEP-2663, SEP-2575 | travaux longs et événements natifs | oui, si le client les déclare | test d'intégration |
| Contexte de trace OpenTelemetry dans `_meta` | changelog, SEP-414 | relier un appel d'agent à sa zone de profilage | plus tard (quand un chantier en aura l'usage) | — |
| Recherche d'outils et chargement différé des définitions | https://platform.claude.com/docs/agents-and-tools/tool-use/tool-search-tool ; https://www.anthropic.com/engineering/advanced-tool-use (2025-11) : jusqu'à 85 % de jetons de définition en moins, chiffre du fournisseur | contexte initial borné quel que soit le catalogue | oui : mode `search` par défaut, côté serveur, pour tous les clients | test : appel initial ≤ 8 Kio |
| « Mode code » : l'agent écrit un programme qui appelle une API typée au lieu d'enchaîner les outils | https://blog.cloudflare.com/code-mode/ (2025-09) ; https://infoq.com/news/2026/04/cloudflare-code-mode-mcp-server (2026-04) | moins d'allers-retours et de résultats intermédiaires dans le contexte | en partie : lots avec références de pas (§3.7.2), sans interpréteur ni bac à sable (D9) | test `batch_returns_only_requested` |
| UTCP 1.1 : protocoles autorisés par manuel ; bibliothèque de référence 1.2 : HTTP en clair seulement vers une boucle locale littérale, arguments CLI passés par variables d'environnement | dépôt de la spécification (2026-09-16) ; `utcp` 1.2.0 (PyPI, 2026-09-16) et son source (commit du 2026-10-25) | manuel accepté par les clients de référence, sans injection par le gabarit CLI | oui | `utcp_manual_conforms` |
| Tiers de conformité des SDK MCP (SEP-1730) | feuille de route de `rmcp` | choisir un SDK suivi | oui : `rmcp`, Tier 1 | — |

### Notions tirées de Trillion3D

Étude `trillion3d-actions-et-mcp.md` (lue le 2026-11-16). Le mécanisme est du mainteneur
(classe 3) ; son vocabulaire d'actions ne se reprend pas (T3D-10, DEC-060).

| Leçon, difficulté ou réglage relevé dans Trillion3D | Ce que ce design en fait | Test ou banc qui couvre la difficulté |
|-----------------------------------------------------|--------------------------|---------------------------------------|
| Un registre unique d'où dérivent menus, outils MCP et liste d'actions (EX-1 de l'étude) | retenu, et dépassé : résultat typé, exemples, UTCP, terminal, documentation | `parity_*` |
| Porte unique qui ne lève jamais (EX-2) | retenu ; dépassé par des codes stables | `call_never_panics` (entrées aléatoires) |
| Pas de schéma de sortie (§1.1) | dépassé : schéma de sortie obligatoire | `parity_mcp_schemas` |
| Risque déclaré à la main, incohérent (§1.3, EX-4) | dépassé : la classe d'effet fixe le contexte, le compilateur l'impose | `effect_matches_reach` |
| La raison d'indisponibilité, l'action d'un module éteint qui reste listée (EX-5, §1.4) | retenu, étendu à DEC-101 : absent (`module_absent`), éteint (`module_off`, avec la commande qui rallume) | `module_states_reported` |
| Une action = un pas ; fusion par identifiant de contenu qui fond deux appels d'agent (§4.6, EX-6) | dépassé : l'identité du pas est l'appel, le lot ou le geste | `two_calls_same_objects_two_steps` (T3D-4) |
| Pas composé tout ou rien ; une commande sans effet ne pousse rien (§4.3) | retenu : lot atomique, `unchanged` | `atomic_batch_rolls_back`, `noop_pushes_no_step` |
| Attente bornée sous le délai du transport ; 20 fins gardées (§3.6) | retenu comme indice : `job.wait_max_ms` = 50 000, `job.finished_kept` = 20, à revoir sur l'usage | `job_wait_returns_running` |
| Après une coupure, seules les lectures sont rejouées ; l'agent doit vérifier à la main (§6.3, EX-14) | dépassé : clé de requête, rappel sûr | `retry_with_same_key_does_not_reapply` |
| Catalogue gardé sur disque, empreinte (§6.4) | retenu : empreinte de contenu, cache par empreinte dans l'outil | `catalog_cache_by_fingerprint` |
| Catalogue de plusieurs centaines de Ko, descriptions très longues (Q-12 de l'étude) | dépassé : mode `search`, index compact, `summary` d'une ligne | test d'octets |
| Boucle locale, `Host`, `Origin`, jeton facultatif (EX-12) | dépassé : jeton obligatoire, portées, pair Unix | `http_rejects_*` |
| Identifiants tirés de l'horloge et du hasard (EX-17) | dépassé : source déterministe à graine | `replay_twice_same_results_and_ids` |
| Aucune notification poussée vers l'agent (§8, EX-11) | dépassé : sujets numérotés sur toutes les surfaces | `events_*` |
| Pas de test global de parité (§9.2, EX-15) | dépassé : parité dans les deux sens, en CI | C-8 |
| Deux actions lisent leur source (§3.1, EX-3) | dépassé : le gestionnaire ne voit pas l'origine | relecture de l'API |
| Taille maximale de message 64 Mo (§6.3) | retenu comme indice : `link.max_message_bytes` | `limit_exceeded` testé |
| Rien sans page visible au premier plan (EX-19) | sans objet en natif : hôte sans fenêtre | `p1-simulation --headless` |

### Export web

| Fonction du système | À l'export web | Ce que fait l'export |
|---------------------|:---:|----------------------|
| Registre et commandes du jeu | réduite | `export-web.md` tient la table qui relie chaque commande exportable à son action dans Trillion3D ; une commande sans équivalent est listée avant l'export (T3D-8) |
| Point d'entrée `link`, outil `t3dd`, MCP, UTCP | perdue | Trillion3D a son pont MCP et WebMCP ; l'export ne les remplace pas |
| Scripts et journal | réduite | un script se rejoue sur le natif ; sa traduction vers le web n'est pas prévue |
| Événements | perdue | — |

## 9. Surface de commande

### 9.1 Commandes de ce design

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Événements émis |
|---------------------|-----------|----------|-------|:---:|-----------------|
| `command.list` | `domain?`, `module?`, `effect?`, `available_only?`, `cursor?`, `limit?` | page de l'index : nom, `summary`, classe, phase, module, disponibilité | `observe` | non | — |
| `command.search` | `query`, `limit?` | noms classés, avec `summary` | `observe` | non | — |
| `command.describe` | `name` | descripteur complet : schémas, détails, exemples, erreurs, classe, phase, annulation, capacités, module, disponibilité | `observe` | non | — |
| `command.get_catalog` | `format: index\|full`, `fingerprint_only?` | catalogue et empreinte, niveau d'API, modules présents | `observe` | non | — |
| `command.call` | `name`, `args`, `dry_run?`, `wait_ms?`, `request_key?` | l'enveloppe de la commande appelée (méta-outil du mode `search`) | celui de la commande appelée | selon elle | ceux de la commande |
| `command.batch` | `steps`, `atomic?`, `stop_on_error?`, `dry_run?`, `return?` | enveloppe par pas demandé, statut d'ensemble | la plus forte des classes des pas | selon les pas | ceux des pas |
| `job.list` | `state?`, `cursor?` | travaux en cours et fins gardées | `observe` | non | — |
| `job.status` | `id` | état, progression, résultat si fini | `observe` | non | — |
| `job.wait` | `id`, `wait_ms?` | comme `job.status`, après attente bornée | `observe` | non | — |
| `job.cancel` | `id` | `stopped` vrai ou faux, ce qui reste écrit | `control` | non | `job.finished` |
| `event.list_topics` | — | sujets, schémas des charges, abonnés | `observe` | non | — |
| `event.read` | `topics`, `after?`, `limit?`, `wait_ms?` | événements, dernier numéro, trous signalés | `observe` | non | — |
| `event.subscribe` / `event.unsubscribe` | `topics` / `subscription` | identifiant d'abonnement (lié à la connexion) | `control` | non | — |
| `session.info` | — | hôte (genre, projet, version, build, mode, capacités), transport, portées, versions de protocole, niveau d'API, empreinte du catalogue | `observe` | non | — |
| `session.list_calls` | `from?`, `limit?` | appels appliqués | `observe` | non | — |
| `session.export_script` | `from?`, `to?`, `path?` | script, ou chemin écrit | `observe` sans `path`, `persist` avec | non | — |
| `script.validate` | `path` ou `steps` | erreurs par ligne : nom, module absent, arguments | `observe` | non | — |
| `script.run` | `path` ou `steps`, `stop_on_error?`, `timing: recorded\|asap`, `dry_run?` | rapport : résultats, écarts aux attendus, statut | la plus forte des classes du script | selon le script | ceux des appels, `job.*` |
| `gesture.open` / `gesture.close` | `label` / `id` | identifiant de geste | `control` | non | — |
| `confirmation.list` | — | confirmations en attente : jeton, commande, plan | `observe` | non | — |
| `confirmation.approve` / `confirmation.reject` | `token` | résultat de la commande confirmée, ou refus | portée `approve` (jamais MCP ni HTTP) | selon la commande | `confirmation.resolved` |
| `link.status` | — | point d'entrée allumé ou non, forme, socket, connexions, portées par transport | `observe` | non | — |
| `link.connection.list` | — | connexions : transport, pair, portées, appels en cours | `observe` | non | — |
| `link.connection.close` | `connection` | — | `control`, portée `admin` | non | `link.disconnected` |
| `utcp.get_manual` | `templates?` | manuel UTCP 1.1 | `observe` | non | — |
| `utcp.export_manual` | `path`, `templates?` | chemin écrit | `persist` | non | — |
| `mcp.get_client_config` | `client?` | ligne de configuration à donner à un client MCP (commande `t3dd mcp --attach` ou `--launch`) | `observe` | non | — |

Les commandes `link.*` appartiennent au module `link` (`link.status` se déclare
`when_module_off = allow` : un point d'entrée éteint se lit par l'appel interne) ;
`utcp.*`, `mcp.*` et les commandes du terminal sont servies par l'outil `t3dd`, hors de
tout hôte ; les autres sont du socle.

Sujets d'événements de ce design : `command.catalog_changed {fingerprint}`,
`command.applied {invocation, name, status, frame}` (sur abonnement explicite, volume
élevé), `job.progress`, `job.finished`, `confirmation.requested`, `confirmation.resolved`,
`link.connected`, `link.disconnected`, `event.gap`.

### 9.2 Commandes que d'autres designs déclarent avec ce mécanisme

Ce design n'en est pas le propriétaire ; il les cite pour que rien ne manque (`EX-2`,
surface minimale du brief), dans leur **forme définitive** selon §9.3. Les noms de la
colonne de gauche remplacent ceux, provisoires, de `core.md` §9 (correspondance en §13).

| Commandes et sujets | Qui les déclare | Remarque |
|---------------------|-----------------|----------|
| `module.list`, `module.describe` (état, raison, mémoire de ses étiquettes, systèmes, `requires`), `module.enable`, `module.disable`, `module.list_changes` (ce qui l'a allumé ou éteint : défaut du projet, commande et son invocation, besoin d'une scène) ; sujets `module.started`, `module.stopped` | `t3dd_module` (`core.md`), à son étape `declare` | `enable` : `control` ; `disable` : `control` (rend des données d'exécution qui se reconstruisent ; aucune donnée du projet perdue) ; un module qui ne peut pas changer d'état à chaud le dit (`unavailable`, raison) |
| `journal.read`, `journal.clear`, `journal.channel.list` ; sujets `journal.record`, `journal.cleared` | la façade `t3dd_engine` (`t3dd_journal` est en couche 0 et ne peut pas dépendre de ce registre) | `journal.clear` : `destroy` (l'historique effacé ne revient pas) ; l'abonnement passe par `event.subscribe {topics: ["journal.record"]}`, pas par une commande à part ; le niveau d'un canal est un réglage (`journal.level.<canal>`), donc `setting.set` |
| `memory.status`, `memory.info` (allocateur), `memory.trim`, `memory.tag.list`, `memory.arena.list`, `memory.pool.list`, `memory.pressure.get`, `memory.pressure.simulate` ; sujets `memory.trimmed`, `memory.pressure.changed` | la façade `t3dd_engine` | `trim` : `control` ; `pressure.simulate` : `control` |
| `error.list`, `name.status` | la façade `t3dd_engine` | — |
| `engine.info`, `engine.stop` ; sujet `engine.stopping` | la façade `t3dd_engine` | `stop` : `control` (arrêt propre, ordre inverse) |
| `profiling.status` | la façade `t3dd_engine` (`t3dd_profiling`, couche 0) | reçu de P0 |
| `project.create`, `project.module.add`, `project.module.remove`, `project.module.suggest` (modules pris inutiles, modules manquants), `project.module.generate` (écrit la liste des modules du jeu), `project.module.check` (la liste correspond au manifeste ; l'annuaire n'est pas périmé ; un domaine par module), `project.module.export_catalog`, `project.module.check_presence` (un exécutable ne contient que les modules choisis) ; sujets `project.created`, `project.module.changed` | **l'outil `t3dd`** : ces commandes travaillent sur les fichiers d'un projet, avec ou sans hôte, dans le dépôt d'un jeu comme dans celui du moteur ; leur logique est spécifiée par `core.md` | `add`, `remove`, `generate`, `create`, `export_catalog` : `persist` ; `check`, `check_presence`, `suggest` : `observe` |
| `task.worker.list`, `task.graph.get` | `ordonnanceur.md` | état des workers |
| `entity.*`, `component.*`, `world.*`, `system.*` | `ecs.md` | — |
| `scene.*`, `history.*` | `scene.md` | annulation par document |
| `frame.step`, `frame.pause`, `frame.resume`, `frame.set_fixed_step` | `frame.md` | — |
| `setting.*` ; sujet `setting.changed` | `reglages.md` | §3.11 |
| `dev.*` | `xtask` (amendement de `workspace.md`) | §3.14 ; propres au dépôt du moteur |

### 9.3 Grammaire des noms (pour tous les designs)

- `domaine.verbe`, `domaine.verbe_objet`, ou `domaine.sous_domaine.verbe[_objet]` ;
  minuscules ASCII, chiffres, `_` ; segments séparés par `.` ; 64 caractères au plus.
- **Domaine au singulier.** Un domaine appartient à un seul module ou au socle (§3.2). Le
  domaine d'un module est son nom. Domaines du socle : `command`, `job`, `event`,
  `session`, `script`, `gesture`, `confirmation`, `module`, `journal`, `memory`, `error`,
  `name`, `engine`, `profiling`, `task`, `entity`, `component`, `world`, `system`, `scene`,
  `history`, `frame`, `setting`. Domaines de l'outil `t3dd` : `project`, `mcp`, `utcp`.
  Domaine de l'outillage du dépôt : `dev`.
- **Sous-domaine ou verbe et objet** : un sous-domaine quand l'objet est une collection
  ou une chose qui a plusieurs verbes (`memory.pressure.get`, `memory.pressure.simulate` ;
  `project.module.add`, `project.module.remove`) ; sinon le verbe et l'objet en un segment
  (`event.list_topics`, `session.export_script`).
- **Verbes admis**, chacun avec un seul sens : `get` (un élément), `list` (énumérer,
  paginé), `search`, `describe` (métadonnées et schéma), `read` (contenu ou flux), `set`
  (poser une valeur), `create`, `destroy`, `add`, `remove` (appartenance à une
  collection), `open`, `close`, `save`, `save_as`, `run`, `stop`, `pause`, `resume`,
  `step`, `wait`, `cancel`, `enable`, `disable`, `export`, `import`, `generate` (écrire un
  fichier dérivé), `diff`, `migrate`, `validate`, `check`, `measure`, `trim` (rendre de la
  mémoire gardée), `clear` (vider), `simulate`, `suggest`, `subscribe`, `unsubscribe`,
  `approve`, `reject`, `status`, `info`. La liste ne s'allonge que par amendement de ce
  design. Une forme au pluriel n'existe pas : une commande prend un ou plusieurs éléments.
- **Sujets d'événements** : `domaine[.sous_domaine].evenement`, l'événement étant un
  participe passé (`module.started`, `memory.trimmed`) ou un nom (`job.progress`,
  `journal.record`).
- **Codes d'erreur** : `domaine.raison` (§3.5.3).
- Aucun nom ne reprend le vocabulaire d'Unreal ni celui que Trillion3D en tient
  (T3D-10) ; le contrôle du vocabulaire s'applique aux noms de commandes.

### 9.4 Réglages

Ces réglages seront déclarés par le mécanisme de `reglages.md` une fois validé ; ce
design en fixe la liste et les défauts.

| Réglage | Type | Défaut, et d'où il vient | Bornes | Unité | Portée | Prise d'effet | Valeur par niveau de rendu |
|---------|------|--------------------------|--------|-------|--------|:---:|----------------------------|
| `command.boundary_budget_us` | entier | 500 : 3 % d'une frame de 16,7 ms ; à mesurer (`bench/commandes-latence`) ; 0 = sans limite | 0 à 16 667 | µs | moteur, projet, session | immédiat | — |
| `command.inbound_capacity` | entier | 1 024 appels : une rafale d'agent de quelques centaines d'appels tient ; à mesurer | 16 à 65 536 | appels | moteur | rechargement (redémarrage du point d'entrée) | — |
| `command.outbound_capacity` | entier | 1 024 enveloppes, même raison | 16 à 65 536 | enveloppes | moteur | rechargement | — |
| `job.wait_max_ms` | entier | 50 000 : indice Trillion3D (attente sous un délai de transport de 60 s) | 0 à `link.call_timeout_ms` − 1 000 | ms | moteur | immédiat | — |
| `job.finished_kept` | entier | 20 : indice Trillion3D | 0 à 4 096 | travaux | moteur | immédiat | — |
| `event.ring_capacity` | entier | 1 024 enregistrements par sujet : quelques secondes d'événements fréquents ; à mesurer | 64 à 1 048 576 | enregistrements | moteur | au prochain abonnement | — |
| `event.max_subscriptions` | entier | 64 | 1 à 4 096 | abonnements | moteur | immédiat | — |
| `session.calls_capacity` | entier | 4 096 appels | 0 à 1 048 576 | appels | moteur, projet | rechargement | — |
| `session.calls_file` | chemin ou vide | vide (pas de copie sur disque) | — | — | utilisateur, session | immédiat | — |
| `link.enabled` | booléen | vrai pour un hôte de développement, faux pour un jeu livré (§3.2) | — | — | projet, plateforme, session | immédiat | — |
| `link.socket_dir` | chemin | dossier d'exécution propre à l'utilisateur (`$TMPDIR` sous macOS, `$XDG_RUNTIME_DIR` sous Linux) | — | — | utilisateur | redémarrage du point d'entrée | — |
| `link.max_connections` | entier | 4 : l'outil `t3dd`, qui rassemble les agents, plus trois appels directs d'un terminal ; au-delà, `busy` | 1 à 64 | connexions | moteur | immédiat (nouvelles connexions) | — |
| `link.thread_stack_bytes` | entier | 128 Kio, à mesurer (le plus haut niveau de pile relevé, doublé) | 16 Kio à 8 Mio | octets | moteur | redémarrage du point d'entrée | — |
| `link.max_message_bytes` | entier | 64 Mio : indice Trillion3D (images, fichiers) | 64 Kio à 1 Gio | octets | moteur | immédiat | — |
| `link.call_timeout_ms` | entier | 60 000 : indice Trillion3D | 1 000 à 3 600 000 | ms | outil `t3dd`, session | immédiat | — |
| `link.request_keys_kept` | entier | 256 | 0 à 65 536 | clés | moteur | immédiat | — |
| `link.thread_qos` | choix | `utility` : ne réclame pas un cœur performance au repos | `user_interactive`, `user_initiated`, `utility`, `background` | — | plateforme | redémarrage du point d'entrée | — |
| `link.grants.local` | ensemble de portées | `observe, control, edit, persist` | portées sauf `approve` | — | utilisateur, session | nouvelles connexions | — |
| `surface.confirm.local`, `surface.confirm.mcp`, `surface.confirm.http` | ensemble de classes | `destroy, external` | classes | — | utilisateur, session | immédiat | — |
| `http.port` | entier | 0 (choisi au lancement, écrit dans le fichier d'annonce) | 0 à 65 535 | — | utilisateur, session | au lancement de `t3dd serve --http` | — |
| `http.allowed_origins` | liste | vide : toute requête de navigateur refusée | origines | — | utilisateur | immédiat | — |
| `http.max_requests_per_s` | entier | 200 par connexion | 1 à 100 000 | requêtes/s | utilisateur | immédiat | — |
| `mcp.exposure` | choix | `search` (§3.12.2) | `search`, `domains`, `all` | — | utilisateur, projet | à la prochaine liste | — |
| `mcp.pinned` | liste de noms | `session.info`, `command.list`, `command.search`, `command.describe`, `command.call`, `event.read`, `job.wait` | noms du catalogue | — | utilisateur, projet | à la prochaine liste | — |
| `mcp.domains` | liste | vide | domaines du catalogue | — | utilisateur, projet | à la prochaine liste | — |
| `mcp.list_ttl_ms` | entier | 3 600 000 : le catalogue ne change qu'au rechargement à chaud, qui notifie | 0 à 86 400 000 | ms | utilisateur | immédiat | — |
| `mcp.text_mirror` | choix | `json` : recommandation de compatibilité de la spécification | `json`, `summary`, `none` | — | utilisateur | immédiat | — |
| `utcp.templates` | ensemble | `cli` ; plus `http` quand HTTP est allumé | `cli`, `http`, `sse` | — | utilisateur | à la génération | — |
| `cli.output` | choix | `auto` (JSON hors terminal, humain sinon) | `auto`, `json`, `human` | — | utilisateur, session | immédiat | — |
| `cli.color` | choix | `auto` | `auto`, `always`, `never` | — | utilisateur, session | immédiat | — |
| `script.stop_on_error` | booléen | vrai | — | — | session | immédiat | — |
| `command.catalog_cache_dir` | chemin | dossier de cache de l'utilisateur | — | — | utilisateur | immédiat | — |

Constantes gardées en dur, et pourquoi chacune ne peut pas être un réglage :

| Constante | Valeur | Raison |
|-----------|--------|--------|
| formats `t3dd.result.v1`, `t3dd.catalog.v1`, `t3dd.script.v1`, `t3dd.link.v1` | — | identifiants de format et de protocole |
| version MCP visée, versions acceptées | `2026-07-28` ; `2025-11-25` | fixées par la norme et le SDK épinglé |
| version UTCP déclarée | `1.1.0` | fixée par la spécification visée |
| jeton de session exigé | toujours | EX-9 : aucune restriction ne dépend d'une case à cocher |
| longueur du jeton ; comparaison | 32 octets ; en temps constant | sécurité ; une valeur plus courte serait un défaut |
| liaison HTTP en P1 | boucle locale littérale seulement | distant refusé tant que TLS et les jetons à portées n'existent pas (§3.9.1) |
| `approve` jamais accordé à MCP ni HTTP | — | un agent ne confirme pas ce qui demande une personne |
| grammaire des noms, longueur maximale 64, liste des verbes | — | contrat de nommage, vérifié par test ; la changer est un amendement |
| liste des codes d'erreur généraux | §3.5.3 | contrat stable ; un code ne change jamais de sens |
| préfixe de longueur des messages du fil | 4 octets | invariant de format |
| forme du point d'entrée (§3.1.1) | celle que la mesure retient | un choix de construction, pas de fonctionnement : garder les trois formes pour les choisir par réglage ferait peser les trois dans chaque jeu, contre le but même du choix |

### Dans l'éditeur

Sans objet en P1 : l'éditeur arrive en P3b (DEC-063). Ce que ce design lui impose : toute
action de l'interface est une `CommandRef` (§3.10) ; la grisure lit la disponibilité ; la
confirmation humaine passe par une boîte de dialogue qui appelle `confirmation.approve`.
Un panneau de console des commandes et un panneau de journal se conçoivent dans
`editeur.md`.

## 10. Stack et dépendances

Résolution faite le 2026-11-17 hors du dépôt (projet d'essai), avec les options
ci-dessous : 101 paquets en dépendances normales, 154 avec les dépendances de test ;
`cargo deny` 0.21.0 avec le `deny.toml` du dépôt : `bans ok, licenses ok, sources ok`
(un avertissement : deux versions de `syn`). Licences tirées : MIT, Apache-2.0,
Apache-2.0 WITH LLVM-exception, Unicode-3.0, Zlib, et des licences au choix dont une
branche est admise (`memchr` : Unlicense OR MIT ; `r-efi` : MIT OR Apache-2.0 OR
LGPL-2.1-or-later, déjà cité par `deny.toml`).

| Dépendance | Version | Options activées | Licence | Licences tirées par sa chaîne | Verdict | Utilisée par |
|------------|---------|------------------|---------|-------------------------------|---------|--------------|
| `serde` | 1.0.229 | `derive` | MIT OR Apache-2.0 | toutes dans la liste blanche | admise | `t3dd_command` et tout le reste |
| `serde_json` | 1.0.154 | `preserve_order` | MIT OR Apache-2.0 | idem | admise | idem |
| `tokio` | 1.54.1 | sans défaut ; `rt`, `net`, `io-util`, `time`, `sync` ; `io-std` dans l'outil seulement | MIT | idem | admise | outil `t3dd` ; `t3dd_link` seulement si la forme C est retenue (§3.1.1) |
| `mio` | 1.2.5 | sans défaut ; `os-poll`, `net`, `os-ext` | MIT | `libc` : MIT OR Apache-2.0 ; `cargo deny` : ok | admise | `t3dd_link` si la forme B est retenue |
| `nix` | 0.32.0 (2026-11-17) | sans défaut ; `socket`, `user` | MIT | `bitflags`, `cfg-if`, `libc`, `memoffset` : MIT ou MIT OR Apache-2.0 ; `cargo deny` : ok | admise | `t3dd_link`, formes A et B : identité du pair sous macOS et Linux |
| `rmcp` | 3.10.0 (2026-11-12) | sans défaut ; `server`, `transport-io`, `transport-streamable-http-server` | Apache-2.0 | idem (`schemars`, `uuid`, `sha2`, `chrono`, `tokio-util`…) | admise | `t3dd_mcp` |
| `hyper` | 1.12.0 | sans défaut ; `server`, `http1` | MIT | idem | admise | `t3dd_cli` (serveur HTTP de l'outil) |
| `hyper-util` | 0.1.21 | sans défaut ; `tokio`, `server`, `http1` | MIT | idem | admise | idem |
| `clap` | 4.6.8 | sans défaut ; `std`, `help`, `usage`, `error-context`, `suggestions` (construction dynamique, pas de `derive`) | MIT OR Apache-2.0 | idem | admise | `t3dd_cli` |
| `getrandom` | 0.4.3 (déjà dans l'arbre par `uuid`) | défaut | MIT OR Apache-2.0 | idem | admise | `t3dd_link` (jeton) |
| `jsonschema` | 0.61.2 | **sans défaut** (les options par défaut tirent la résolution HTTP et `rustls`) | MIT | idem | admise, **dépendance de test seulement** | tests de `t3dd_command`, `t3dd_mcp`, `t3dd_utcp` |
| `schemars` | 1.2.3 | — | MIT | — | **non utilisée par nos crates** (écart, ci-dessous) ; présente par `rmcp` | — |

**Écart à la stack : `schemars` non retenue pour nos crates.** La stack la propose « à
confirmer » (`04-stack-imposee.md`). Raisons : une seule réflexion du moteur décrit les
types pour la scène, l'éditeur, les réglages et les commandes (D5, `AUT-F23`) ; une seule
dérivation par type au lieu de deux ; les bornes et unités ont une source. Chiffres : le
temps de build évité `[à mesurer : banc préparatoire prep-commandes-compilation]` ; si
l'écart de build est sous le seuil du banc, la justification ne repose que sur l'unicité
de la réflexion, et le design le dira.

**Confirmé** : `rmcp` (SDK officiel Rust, Tier 1, conformité `2026-07-28` et `2025-11-25`),
`clap` 4. **Exécuteur amené par `rmcp`** : `tokio`. Dans l'outil `t3dd`, `tokio` tourne en
`current_thread` sur le thread principal, plus au plus deux threads de blocage pour
l'entrée et la sortie standard (`rmcp` lit l'entrée standard par `tokio`, qui la lit par un
thread de blocage hors de Linux : source de `rmcp` 3.10.0 lu le 2026-11-17 ;
`max_blocking_threads` = 2). C'est un outil, pas le moteur : la règle « pas de thread
hors de l'ordonnanceur » ne s'y applique pas. **Dans l'hôte, aucun exécuteur asynchrone
n'est acquis** : la forme du point d'entrée se tranche par la mesure (§3.1.1), la
bibliothèque standard seule en premier ; `rmcp`, `hyper` et `clap` n'y sont jamais liés.

**Pas de crate UTCP** (DEC-061) : `rs-utcp` 0.3.2 tire une dépendance sous MPL-2.0 ; la
bibliothèque de référence Python est elle aussi sous MPL-2.0 ; la documentation de l'API
de la spécification aussi (le reste de la spécification est sous Apache-2.0). Rien de
cela n'entre dans le dépôt : le manuel est généré par notre code, et notre schéma du
manuel est écrit de notre main à partir des pages de la spécification.

### Frontières non Rust

Aucune. Tout tient en Rust sûr. Les appels au système passent par des bibliothèques à
interface sûre : la socket locale par la bibliothèque standard (ou `mio`, ou `tokio`,
selon §3.1.1), l'identifiant du pair par `nix` (`getpeereid`, `SO_PEERCRED`) ou `tokio`, le
réveil par `Thread::unpark` (son source a été lu, §3.1.1), le hasard par `getrandom`, la qualité de service du thread par l'interface que fournira
`ordonnanceur.md`. Les bibliothèques tierces qui contiennent du `unsafe` : `tokio`,
`hyper`, `mio`, `nix` (largement éprouvées, sous audit et fuzzing continus de l'écosystème),
`serde_json` (éprouvée), `rmcp` (une occurrence relevée dans son source ; SDK officiel,
suites de conformité en CI), `getrandom` (éprouvée, interface sûre).

## 11. Alternatives rejetées

| Alternative | Pourquoi elle était envisageable | Pourquoi elle est rejetée |
|-------------|----------------------------------|---------------------------|
| MCP et HTTP dans l'hôte (un seul processus) | un saut de moins | `rmcp`, `hyper` et leurs threads dans chaque hôte, jeu livré compris ; un défaut d'un protocole public touche la frame ; poids et surface d'attaque ; le saut ajouté est petit `[à mesurer : banc préparatoire prep-commandes-socket]`. Repris par amendement si le banc dépasse son seuil |
| `schemars` pour les schémas | imposée « à confirmer » ; mature | seconde dérivation par type, à côté de la réflexion du moteur ; bornes et unités en double (§10) |
| Collecte automatique des commandes par sections de l'éditeur de liens ou code avant `main` (`inventory`, `linkme`) | aucune liste à tenir | ordre d'inscription non déterministe ou propre à la plateforme ; code avant `main` ; une commande d'un module absent pourrait réapparaître ; l'inscription explicite par module suit DEC-101 |
| Une commande par réglage | chaque réglage serait un outil MCP | des milliers d'outils (la spec en compte environ 11 000 côté Unreal) ; commandes génériques `setting.*` à schéma par réglage |
| Exposer tout le catalogue en outils MCP par défaut | natif pour les clients | le contexte d'un agent sature (Trillion3D : 630 Ko) ; `all` reste un réglage |
| `tokio` d'office dans l'hôte (le premier brouillon) | un seul thread pour toutes les connexions ; même code que l'outil | `tokio` et `mio` liés dans chaque jeu qui prend `link`, pris par défaut, alors que l'hôte ne sert que quelques connexions d'un seul format ; gardé comme forme C, retenu seulement si les formes A et B ne tiennent pas les budgets (§3.1.1) |
| `mio` d'office dans l'hôte | un thread, toutes les connexions, réveil natif | plus lourd que la bibliothèque standard sans gain démontré ; forme B, départagée par la mesure |
| Un thread par connexion pour écrire (forme A) | aucun écrivain partagé | un thread de plus par connexion pour rien : un seul écrivain, avec un délai d'écriture borné, sert toutes les connexions, et un client lent est coupé au lieu de bloquer les autres |
| Réveil par `tokio::sync::Notify` ou un canal de `tokio` depuis la frame | une ligne de code | verrou interne ou allocation possible sur le chemin de la frame |
| Sonder la file de sortie à cadence fixe | aucun réveil à faire | coût au repos et latence ajoutée ; contraire à D16 |
| Fusionner les pas d'annulation par identifiant de contenu | regroupe les glissers sans geste | fond deux appels d'agent en un pas (étude §4.6) |
| Un langage de script (boucles, conditions) | scripts plus puissants | un interpréteur (D9) ; les lots avec références couvrent le besoin d'un agent |
| Essai à blanc par copie complète du monde | universel sans travail par commande | coût proportionnel au monde ; le plan par commande est imposé par la macro |
| Codes d'erreur numériques | compacts | illisibles pour un agent, collisions entre domaines ; chaînes préfixées par domaine |
| Socket TCP de boucle locale pour l'hôte sous macOS et Linux | identique sur les trois systèmes | toute application locale l'atteint, navigateur compris ; la socket de domaine Unix est réservée à l'utilisateur par le système de fichiers. Gardée seulement sous Windows en forme A, avec le jeton |
| Garder `xtask` sans dépendance, avec un catalogue écrit à la main | aucune dépendance | une surface écrite à la main (PIL-2) ; DEC-100 veut le banc porté avec le registre |
| Gabarit UTCP de type `mcp` (le client UTCP passe par notre serveur MCP) | un seul serveur | contraire au principe d'UTCP (appel direct) ; garde les gabarits `cli` et `http` |

## 12. Plan de tests et de mesures

| Critère | Comment il est mesuré | Banc ou test | Seuil |
|---------|-----------------------|--------------|-------|
| C-8 couverture de commande | pour **trois compositions** de modules (tous les modules du moteur ; le socle seul ; un sous-ensemble tiré d'une graine écrite dans le test) : chaque commande présente est dans l'arbre du terminal, dans `tools/list` en mode `all` (schémas identiques au catalogue, indices cohérents avec la classe) et dans le manuel UTCP ; aucune commande d'un module absent n'y est ; chaque domaine d'un module absent rend `module_absent` sur les trois surfaces ; chaque liaison d'interface résout une commande présente ; les commandes fédérées de `xtask` sont présentes | tests `parity_terminal`, `parity_mcp_schemas`, `parity_utcp`, `parity_absent_modules`, `parity_ui_bindings` ; étape `command-parity` de `tools/check.sh` | 100 % |
| C-2 zéro allocation | (1) frames en régime établi, point d'entrée allumé sans appel : test C-2 de `core.md` ; (2) frontière qui applique des commandes `alloc_free` venues d'une surface et d'un système, compte par thread ; les commandes qui allouent, comptées et publiées à part (§6) | `bench/alloc-frame` (`core.md`) ; `boundary_allocates_nothing` | 0 sur les threads du graphe de frame |
| C-5 scène immobile (contribution) | `p1-simulation` en pause, avec et sans module `link` allumé, sans client | `bench/scene-immobile-cpu` | écart dans le bruit du banc ; ≤ 50 ns par frontière (`bench/commandes-latence`) |
| Coût, latence, réveil | budgets de §6 : frontière vide, routage, réveil, `describe`, gel du catalogue, allers-retours `immediate` et `frame_boundary`, rafale de 1 000 appels | `bench/commandes-latence` (annoncé, après implémentation) | budgets §6 |
| Threads | hôte avec module `link` éteint : aucun thread de plus ; allumé : ceux de la forme retenue, pas un de plus (A : 2 + connexions ouvertes ; B, C : 1) | `no_link_thread_when_off`, `link_threads_match_form` | exact |
| Module pris, éteint : ne coûte rien (DEC-101) | `link` éteint : aucune allocation du module, aucun thread, aucune socket ; poids de `p1-simulation` avec et sans le module ; présence vérifiée par `project.module.check_presence` | tests ci-dessus ; mesure de taille dans le rapport de P1 ; `bench/build-application` en P7 | rien éteint ; poids publié |
| Forme du point d'entrée | bancs préparatoires (réveil, socket, compilation et taille) sur les trois formes | `prep-commandes-reveil`, `prep-commandes-socket`, `prep-commandes-compilation` | la plus légère qui tient les budgets de §6 |

Tests unitaires et d'intégration prévus, outre la table : `call_never_panics` et
`malformed_wire_never_panics` (entrées aléatoires), `every_outcome_has_declared_code`,
`effect_matches_reach`, `every_mutating_command_has_plan`, `schemas_validate_examples`,
`validator_agrees_with_schema`, `unconvertible_value_refused`,
`write_returns_effective_state`, `noop_pushes_no_step`, `two_calls_same_objects_two_steps`,
`atomic_batch_rolls_back`, `batch_returns_only_requested`, `boundary_order_is_total`,
`deferred_call_returns_envelope`, `job_wait_returns_running`, `events_ordered_per_topic`,
`events_gap_reported`, `replay_twice_same_results_and_ids`,
`retry_with_same_key_does_not_reapply`, `catalog_cache_by_fingerprint`,
`module_states_reported`, `link_rejects_foreign_peer`, `link_rejects_bad_token`,
`http_rejects_foreign_host`, `http_rejects_browser_origin`, `utcp_manual_conforms`,
`mcp_search_mode_under_8k`, `names_follow_grammar`.

L'exemple `examples/p1-simulation` se lance sans fenêtre, se pilote entièrement par
`t3dd` (terminal), par MCP (`t3dd mcp --launch`) et par UTCP (manuel `cli`), et un script
de démonstration le rejoue deux fois avec les mêmes identifiants.

## 13. Écarts, risques, questions ouvertes

### Écarts

| Écart | Coût | Raison |
|-------|------|--------|
| Une crate ajoutée : `t3dd_link` (couche 5, un module : `link`) | une crate de plus au squelette (DEC-015 le permet) | le point d'entrée de l'hôte et son client ne doivent tirer ni `clap` ni `rmcp`, et l'hôte ne doit pas dépendre du terminal ; sans elle, chaque hôte lierait la pile MCP |
| `schemars` non retenue pour nos crates | §10 | une seule réflexion |
| Accès hors de la machine non livré en P1 | aucun usage en P1 | PIL-9 est tenu en le refusant tant que TLS et les jetons à portées n'existent pas |
| La ligne de commande de `cargo xtask` change ; les commandes de modules que `core.md` plaçait dans `cargo xtask` passent à l'outil `t3dd` (`project.module.*`) | les documents et la CI qui l'appellent | un vrai jeu vit hors du dépôt du moteur, où `cargo xtask` n'existe pas ; amendement de `workspace.md`, lot d'outillage de P1 |
| Le schéma du manuel UTCP est écrit par nous | il peut s'écarter de la spécification | la spécification n'en publie pas ; question 1 |

### Risques

- `rmcp` publie souvent (3.7 à 3.10 en trois semaines) : version épinglée exactement,
  montée de version dans un lot à part, conformité relancée.
- La spécification UTCP est marquée brouillon et son écosystème est petit : le manuel
  reste généré, donc il suit une nouvelle version par un changement de la génération.
- Ce design dépend de cinq designs écrits en même temps (attentes ci-dessous) : un
  désaccord se règle par amendement avant validation.
- Windows (tube nommé ou TCP selon la forme, qualité de service) et Linux : spécifiés,
  vérifiés seulement par la CI.
- La forme A crée un lecteur par connexion : si un usage demande beaucoup de connexions
  directes, les threads croissent ; `link.max_connections` le borne, et l'outil `t3dd`
  rassemble les agents sur une seule connexion.

### Attendu de `core.md`

Mise en accord faite le 2026-11-17 sur le brouillon de `core.md` (§3.2 à §3.10, §4, §9).

1. **Erreurs.** `ErrorCode` (texte pointé, `domaine.raison`) et `EngineError { code,
   message, hint }` conviennent : ce design en fait sa forme de code (§3.5.3). Ce qu'il
   faut en plus : un message qui **n'alloue pas** quand une erreur naît à la frontière de
   frame — un texte statique avec quelques arguments de taille fixe, formaté à la
   lecture, comme le journal (`MessageText`, §3.5.3) — et la conversion `From<EngineError>`
   vers `CommandError`. Les codes généraux des commandes vivent dans le domaine `command`.
2. **Identifiants.** `RawHandle` et `StableId(u128)` (64 bits de session, 64 bits de
   compteur) conviennent. Ce qu'il faut : (a) la part de session **donnée au démarrage**
   par un réglage `ids.session_seed` (entier de 64 bits, 16 chiffres hexadécimaux), à
   défaut l'entropie du système ; (b) une **source d'identifiants instanciable**,
   `IdSource { seed: u64, next: u64 }`, dans `t3dd_base`, dont l'état se lit et se
   restaure, et dont on peut créer plusieurs instances (celle du relevé des appels, celle
   d'un script en cours, d'autres pour le chargement) : un compteur unique pour tout le
   processus ne permet pas le rejeu (§3.8.3) ; (c) une forme textuelle de `StableId`
   stable entre versions.
3. **Temps.** Les temps monotones en nanosecondes conviennent pour tout ce qui ordonne.
   Ce qu'il faut en plus, **dans le socle** (`t3dd_base`) : `UtcTime(i64)`, nanosecondes
   depuis l'époque Unix, en temps universel, et `UtcClock::now()` sur
   `std::time::SystemTime`. Usage : l'horodatage d'audit d'un appel externe, l'en-tête d'un
   script, le relevé des appels. Jamais pour ordonner (l'heure du système peut reculer),
   jamais lu dans une frame.
4. **Journal.** La forme de `core.md` §3.5 (enregistrements de 128 octets, file bornée sans
   verrou, service qui vide dans un historique borné, formatage à la lecture) **suffit**,
   avec trois précisions : (a) un **numéro de séquence** croissant posé à chaque
   enregistrement quand le service le range, pour que `journal.read {since}` reprenne sans
   doublon ni trou caché ; (b) la lecture (`t3dd_journal::read`) appelable depuis un
   thread du point d'entrée, sans jamais prendre un verrou que la frame prend (un verrou
   entre le service et le lecteur est admis : aucun des deux n'est la frame) ; (c) un
   **crochet** appelé par le service à chaque lot rangé, pour émettre le sujet
   `journal.record` quand il a un abonné, et les pertes par écrasement, pour émettre
   `event.gap`. Le coût reste chez le service, jamais chez celui qui écrit. Le retard
   d'un événement de journal est celui du service (`journal.drain_interval_ms`, 100 ms).
5. **Mémoire.** L'aréna de frame (`FrameScratch`) pour `CommandSender` ; `BoundedQueue`
   pour les files d'entrée et de sortie ; un anneau à enregistrements de taille fixe pour
   les sujets d'événements et le relevé des appels (dans `t3dd_collections`) ; et un
   **allocateur de comptage qui compte par thread** (ou qui filtre par ensemble de
   threads), pour que `boundary_allocates_nothing` sépare les threads du graphe de frame
   des threads du point d'entrée (§6).
6. **Empreinte de contenu** : `ContentHash` (BLAKE3) pour l'empreinte du catalogue ; ce
   design en est un premier utilisateur, en P1.
7. **Modules (DEC-101).** Le mécanisme de `core.md` §3.6 et §3.7 convient. Ce qu'il faut
   en plus : (a) une clé `domains` facultative dans `[package.metadata.t3dd.module]`
   (domaines de commandes et de réglages possédés en plus du nom du module) ; (b)
   l'**annuaire des modules du moteur** (§3.2.1 : nom et domaines de chaque module, moins
   de 4 Kio), écrit comme donnée constante dans la liste que `project.module.generate`
   produit pour le jeu, et passé par la façade au registre ; (c) l'état d'un module lisible
   **sans verrou** à chaque appel (une valeur atomique par module) ; (d) l'historique de ce
   qui l'a allumé ou éteint ; (e) un état initial qui dépend du profil de lancement, pour
   `link` : allumé pour un hôte de développement, éteint pour un jeu livré
   (`initial-state` par hôte, ou un défaut de `module.link.initial_state` qui dépend du
   profil).
8. **Façade et modules.** Tous les modules présents passent par `declare` avant le gel du
   registre, allumés ou éteints (§3.2) ; la façade appelle `add_set` pour le socle et
   chaque module présent dans l'ordre de démarrage ; elle fournit le `BackgroundRunner`,
   annonce les capacités de l'hôte (`gpu`, `window`, `editor`…) et déclare les commandes
   de la couche 0 (§9.2). `link` démarre et s'arrête comme tout module (`start`, `stop`).
9. **Le jeu de modules actifs par défaut** d'un nouveau projet comprend `link`
   (`active-by-default = true`), éteint au lancement d'un jeu livré (§3.2, question 2).

### Ce que `core.md` doit changer pour s'aligner

| Point | Ce que `core.md` écrit aujourd'hui | Ce qu'il doit écrire |
|-------|------------------------------------|----------------------|
| Surfaces | §3.2 : `t3dd_cli`, `t3dd_mcp`, `t3dd_utcp` proposés comme modules | ce sont des **outils** du programme `t3dd` (hôte « outil »), jamais dans un jeu ; le seul module est `link` (`t3dd_link`, couche 5), pris par défaut, éteint au lancement d'un jeu livré |
| Noms des commandes | §9 : noms provisoires | ceux de §9.2 de ce design : `journal.channels` → `journal.channel.list` ; `journal.subscribe` → supprimée (`event.subscribe` sur le sujet `journal.record`) ; `memory.tags`, `memory.arenas`, `memory.pools` → `memory.tag.list`, `memory.arena.list`, `memory.pool.list` ; `memory.allocator` → `memory.info` ; `memory.pressure` → `memory.pressure.get` ; `memory.pressure.simulate` gardé ; `names.stats` → `name.status` ; `errors.list` → `error.list` ; `engine.shutdown` → `engine.stop` ; `module.state` → `module.describe` ; ajout de `module.list_changes` ; `project.modules.add`, `remove`, `audit` → `project.module.add`, `project.module.remove`, `project.module.suggest` ; inchangés : `journal.read`, `journal.clear`, `memory.status`, `memory.trim`, `engine.info`, `module.list`, `module.enable`, `module.disable`, `project.create` |
| Sujets d'événements | `memory.pressure_changed`, `project.modules_changed` | `memory.pressure.changed`, `project.module.changed` ; inchangés : `memory.trimmed`, `module.started`, `module.stopped`, `journal.cleared`, `journal.record`, `engine.stopping`, `project.created` |
| Classes d'effet | colonne « Destructrice ? » | la classe de §3.4 pour chaque commande : `journal.clear` → `destroy` ; `module.disable`, `engine.stop`, `memory.trim`, `memory.pressure.simulate` → `control` ; `project.module.remove` → `persist` (le manifeste se récupère par le contrôle de version) |
| Outillage des modules | `cargo xtask modules generate \| check \| catalog`, `cargo xtask module-presence` | commandes de l'outil `t3dd`, utilisables dans le dépôt d'un jeu : `project.module.generate`, `project.module.check`, `project.module.export_catalog`, `project.module.check_presence` ; `cargo xtask` ne garde que `dev.*` |
| Métadonnées d'un module | `name`, `requires`, `provides`, `hosts`… | ajouter `domains` (facultatif) et un état initial par profil de lancement |
| `StableId` | 64 bits d'entropie au démarrage + compteur | part de session donnée par `ids.session_seed` ; `IdSource` instanciable et restaurable (point 2) |
| Temps | monotone seulement | ajouter `UtcTime` et `UtcClock` (point 3) |
| Journal | §3.5 | numéro de séquence au rangement, lecture depuis un autre thread, crochet du service (point 4) |
| `EngineError` | `message: Box<str>` | message sans allocation quand l'erreur naît à la frontière de frame (point 1) |
| Allocateur de comptage | fenêtre globale | compte par thread, ou filtre par ensemble de threads (point 5) |

### Attendu des autres designs de P1

- `ordonnanceur.md` : une interface de **thread dédié** avec sa qualité de service et la
  taille de sa pile, pour les threads `t3dd-link-*` (créés au démarrage du module et à
  l'arrivée d'une connexion en forme A) ; un lancement de tâche de fond annulable, pour `BackgroundRunner`.
- `frame.md` : la **frontière de commandes** au début de chaque pas, avant les systèmes ;
  une frontière « commandes seules » en pause ; une **poignée de réveil** appelable d'un
  autre thread sans verrou ; l'indice de frame.
- `ecs.md` : `t3dd_reflect` porte la doc des champs, les bornes, les unités, les motifs, et
  des noms identiques à ceux de `serde` ; le monde implémente `WorldAccess` (accès par type
  en lecture et en écriture, lectures parallèles à la frontière).
- `scene.md` : `StepSink` et `UndoEntry` (§3.8.1) ; l'édition pure qui sert le plan d'un
  essai à blanc ; la forme textuelle d'`ObjectRef` ; la source d'identifiants à graine et
  son état restaurable ; `history.*`.
- `reglages.md` : §3.11.

### Questions pour le mainteneur

Formulées comme des choix, la recommandation en premier, avec ce que le choix change pour
l'auteur d'un jeu.

1. **Vérifier que nos serveurs MCP et UTCP s'entendent avec les outils de référence**,
   qui ne sont pas en Rust (suite de conformité MCP en TypeScript, bibliothèque UTCP de
   référence en Python sous MPL-2.0) :
   (a) **recommandé** — un agent les lance hors du dépôt, contre l'outil `t3dd`, à chaque
   porte de chantier, et le rapport publie le résultat ; rien n'entre dans le dépôt ;
   (b) les lancer dans la CI comme outils externes ;
   (c) s'en tenir à nos tests en Rust (schémas écrits par nous).
   *Pour l'auteur d'un jeu :* plus on vérifie avec les outils de référence, plus il est
   sûr que son assistant IA, quel qu'il soit, sait piloter le moteur ; rien ne change dans
   son jeu.
2. **Le module `link` dans un jeu livré** :
   (a) **recommandé** — pris par défaut dans un nouveau projet, éteint au lancement d'un
   jeu livré, allumé par une option de lancement explicite, local seulement ;
   (b) non pris par défaut : l'auteur l'ajoute pour piloter son jeu ;
   (c) pris et allumé par défaut.
   *Pour l'auteur d'un jeu :* avec (a), il peut faire tester et piloter son jeu livré par
   un script ou une IA en ajoutant une option au lancement, sans que ses joueurs en
   paient le moindre coût ; avec (b), son jeu est un peu plus léger mais il doit penser à
   ajouter ce module pour ses tests ; avec (c), le jeu s'ouvre au pilotage dès qu'il est
   lancé.
3. **Ce que voit un assistant IA quand il se connecte** :
   (a) **recommandé** — une recherche dans le catalogue et une courte liste d'outils
   épinglés, moins de 8 Kio ;
   (b) tout le catalogue d'un coup.
   *Pour l'auteur d'un jeu :* avec (a), son assistant reste rapide et précis même quand le
   moteur a des centaines de commandes ; avec (b), certains assistants voient tout tout de
   suite, mais remplissent leur mémoire de travail et se trompent plus souvent.
4. **Une commande qui efface pour de bon, demandée par une IA** :
   (a) **recommandé** — une personne confirme (dans l'assistant, dans l'éditeur ou au
   terminal) ; un lancement de test automatique peut l'autoriser d'avance ;
   (b) l'IA confirme elle-même.
   *Pour l'auteur d'un jeu :* avec (a), une IA ne peut pas supprimer son travail sans
   qu'il ait dit oui ; avec (b), l'IA va plus vite mais peut détruire sans demander.
5. **La forme du point d'entrée de l'hôte** (§3.1.1) se tranche par la mesure, pas par
   une question ; une seule chose est demandée : sous Windows, la forme la plus légère
   n'a pas de contrôle de l'utilisateur à l'autre bout de la connexion (le jeton reste
   exigé) :
   (a) **recommandé** — l'accepter sous Windows, tant que Windows n'est pas mesuré ;
   (b) exiger ce contrôle partout, quitte à lier `mio` dans les jeux Windows.
   *Pour l'auteur d'un jeu :* avec (a), un jeu Windows est un peu plus léger et le
   pilotage reste protégé par un secret que seul l'utilisateur peut lire ; avec (b), il
   est protégé deux fois.

### Ce qui n'a pas pu être vérifié

- La conformité du manuel à UTCP n'est vérifiée que contre notre lecture des pages de la
  spécification ; aucun client UTCP n'a été lancé.
- L'API de `rmcp` 3.10.0 n'a été lue qu'en partie (méthodes du gestionnaire, configuration
  du serveur HTTP, transport standard) ; la façon dont un outil émet une progression et
  dont l'extension des travaux se branche est à confirmer au premier lot de `t3dd_mcp`.
- Les chiffres de §6 sont des budgets proposés, non mesurés.
- Que `nix::unistd::getpeereid` (ou `peer_cred` de `tokio`) rende l'identifiant
  d'utilisateur du pair sous macOS 27 : documenté, non essayé.
- Le source de `Thread::unpark` a été lu au commit de la toolchain 1.99.1 ; son coût réel
  n'est pas mesuré (banc `prep-commandes-reveil`). Le tube nommé de `mio` sous Windows
  n'a pas été lu.

## 14. Découpage en lots

Avant le premier lot, l'agent qui conduit le chantier ajoute `t3dd_link` à
`tools/crates.tsv` et régénère le squelette et la carte (fichiers à lui). Les versions des
dépendances de ce design entrent toutes dans `[workspace.dependencies]` par le lot L1, et
seulement par lui ; `Cargo.lock` et la liste des membres se raccordent à la fusion
(DEC-082).

| Lot | Contenu | Fichiers possédés | Dépend de | Critère de fin |
|-----|---------|-------------------|-----------|----------------|
| L1 | `t3dd_command` : déclarations, registre et gel, annuaire de modules, catalogue et cache, porte, enveloppe et codes, rédacteur de schémas, frontière et files, travaux, événements, journal et scripts, lots, essai à blanc, contextes par classe ; les versions de toutes les dépendances du design | `crates/t3dd_command/**` ; les lignes ajoutées à `[workspace.dependencies]` du `Cargo.toml` racine | designs dépendants validés ; crates de `core.md` (`t3dd_base`, `t3dd_alloc`) et `t3dd_reflect` fusionnées | tests du registre, C-2 sur la frontière, `call_never_panics`, `replay_twice_same_results_and_ids` avec un monde factice |
| L2 | `t3dd_command_macros` : `#[command_set]`, `#[command]`, `#[plan]`, `#[command_args]`, `#[command_result]`, `#[event_topic]` ; diagnostics de compilation (plan manquant, nom hors grammaire) | `crates/t3dd_command_macros/**` | L1 | tests de compilation réussie et refusée ; `names_follow_grammar` |
| L3 | `t3dd_link` : le module `link` (`declare`, `start`, `stop`), point d'entrée dans la forme retenue par les bancs (§3.1.1 : threads, socket locale, pair, jeton, fichier d'annonce, réveil), fil `t3dd.link.v1`, client | `crates/t3dd_link/**` | L1, L2 ; résultats des bancs préparatoires ; `t3dd_module` fusionnée | `no_link_thread_when_off`, `link_threads_match_form`, `link_rejects_*`, `malformed_wire_never_panics`, `retry_with_same_key_does_not_reapply` |
| L4 | `t3dd_mcp` : serveur sur `rmcp`, modes d'exposition, schémas, résultats, progression, travaux, confirmation par saisie | `crates/t3dd_mcp/**` | L1, L2 | `parity_mcp_schemas`, `mcp_search_mode_under_8k`, test d'intégration en entrée-sortie standard |
| L5 | `t3dd_utcp` : manuel 1.1, notre schéma du manuel, gabarits `cli`, `http`, `sse` | `crates/t3dd_utcp/**` | L1, L2 | `utcp_manual_conforms`, `parity_utcp` |
| L6 | `t3dd_cli` : terminal, programme `t3dd`, serveur HTTP de l'outil, relais `--attach` et `--launch`, fédération des fournisseurs externes, `confirm`, tests de parité, page de manuel `docs/manual/commands.md` | `crates/t3dd_cli/**`, `docs/manual/commands.md` | L3, L4, L5 | C-8 sur trois compositions, `http_rejects_*` |
| L7 | outillage : `xtask` déclare `dev.*` et devient fournisseur ; portage de `bench/temps-de-build/measure.sh` (DEC-100) ; étape `command-parity` de `tools/check.sh` | `xtask/**`, `bench/temps-de-build/**`, `tools/check.sh`, `docs/manual/workspace-tools.md` | L1, L2 ; **amendement validé de `workspace.md`** | commandes `dev.*` fédérées, présentes dans la parité |
| L8 | commandes du socle et intégration dans l'hôte : la façade inscrit les ensembles et passe l'annuaire des modules ; `journal.*`, `memory.*`, `error.list`, `name.status`, `engine.*`, `profiling.status` déclarées par la façade ; `module.*` par `t3dd_module` ; les commandes `project.*` de l'outil `t3dd` | fichiers de `t3dd_engine` et de `t3dd_module` que `core.md` attribue à ce lot ; le module `project` de `t3dd_cli` (si `core.md` ne demande pas une crate à part) | L1, L2, L3, L6 ; lots de `core.md` | commandes présentes et testées dans `p1-simulation` ; `project.module.check_presence` sur `p1-simulation` |
| L9 | banc `bench/commandes-latence` (fiche, commande, résultats), par un agent de mesures | `bench/commandes-latence/**` | L6, L8 | budgets de §6 mesurés et publiés |

L2 peut démarrer pendant la relecture de L1 sur l'interface publiée de L1 (DEC-082) ; L4
et L5 démarrent en parallèle après L2 ; L3 en parallèle de L4 et L5.

## 15. Amendements

Aucun.

## 16. Validation

> Réservé au mainteneur. Un agent ne remplit jamais ce bloc.

- Statut :
- Date :
- Décision et remarques :
