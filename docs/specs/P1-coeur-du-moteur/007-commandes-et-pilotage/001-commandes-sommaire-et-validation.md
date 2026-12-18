# Design — Commandes : registre, terminal, MCP, UTCP, événements

| | |
|---|---|
| **Chantier** | P1 |
| **Statut** | VALIDÉ |
| **Date** | 2026-11-17 (quatrième passe : écarts de la relecture de conformité du commit `391a616`, derniers alignements ; DEC-101, DEC-102, DEC-105 ; puis report des réponses du mainteneur à la porte des designs, DEC-108, DEC-110, DEC-113, DEC-116 : §13, « Réponses du mainteneur ») ; le 2026-11-18, DEC-136 (tout est multijoueur par défaut) et sa précision par le mainteneur (« qui peut le plus peut le moins ») : chaque commande de jeu porte une estampille posée par la porte (pas visé, joueur, numéro, origine), une seule porte pour toutes les origines, quotas par joueur, enveloppe d'origine réseau réservée ; §3.16 nouvelle, table en tête du §13 ; puis, le même jour, la relecture de conformité de DEC-136 reprise : une place par contrôle, doublons par `(joueur, source, numéro)`, origine réseau par la porte et toutes ses étapes, copie appariée en raccourci typé, bornes du nœud 1, codes du domaine `play` ; puis, le même jour, la deuxième relecture de conformité de DEC-136 reprise (estampille copiée sans changement, numéros posés à l'acceptation, sources dérivées des rejeux, places des sources, capacités des files, bornes lues par piste ; puis la troisième relecture de conformité de DEC-136 reprise (file appariée dimensionnée sur deux lots, places rendues, partage du journal) ; puis la dixième relecture de conformité de DEC-136 reprise (`ModuleName` dans l'annuaire)) ; puis, le 2026-11-18, la **seconde passe d'amendement**, qui reporte ce qui a été tranché depuis la soumission (DEC-142 à DEC-184 ; études `etude-p1-commandes-reglages-scene.md`, `etude-debug.md`, `etude-equipe.md`, `etude-usages-hors-jeu.md`, `etude-animation.md`, `etude-pnj-navigation.md`, `etude-audio.md`) : `rmcp` épinglé derrière un trait à nous avec un serveur minimal en plan B, texte non fiable et accord pour un outil nouveau, recherche d'outils mesurée, catalogue en OpenAPI 3.1 et complétion du terminal, nombres de 64 bits, prise locale AF_UNIX sous Windows, verbes `merge` et `move`, domaines réservés, pilote de fusion de git, travaux reprenables, commandes datées en échantillons et sur le temps d'une séquence, sons par événements nommés, table des chemins par plateforme ; §3.9.4 et §3.17 nouvelles, table en tête du §13 ; puis l'alignement sur `core.md` fini : instant en échantillons en `RationalTime`, domaines `debug`, `inspect`, `trace`, `replay` au seul module `debug`, `project.validate` défini ici, DEC-188 ; puis la relecture de conformité de la seconde passe reprise : format des codes temporels, nom unique du budget d'une famille, techniques de DEC-150 au §8, tables par plateforme à une colonne par plateforme, réponses aux questions des fiches de bancs au §12 ; puis, le 2026-11-18, la **troisième passe d'amendement** (DEC-185 à DEC-210 ; études de l'audio, de l'interface en jeu, des grands mondes, des effets visuels, du code de jeu et de l'éditeur ; familles T-AUD, T-UI, T-MON, T-EFX, T-JEU de la règle 03) : domaines `ui`, `effects`, `input`, `water`, `traffic`, `editor`, `world` au socle avec cinq sous-domaines cédés (DEC-218), verbes `load` et `unload`, interface pilotable, bloc audio rationnel, rechargement et intentions, points de contrôle des scripts, points d'accroche de l'éditeur (geste, tuiles, auteur, une seule échelle de droits, agent d'IA en lecture seule, priorité des travaux, hôte qui ordonne) ; §3.18 nouvelle ; table en tête du §13) ; **2026-11-19, passe de cohérence** (relecture de cohérence des designs soumis) : les quatre résultats de `prep-commandes-reveil`, `prep-commandes-socket`, `prep-commandes-compilation` et `prep-commandes-mcp-liste` reportés à leur place (§3.1, §3.1.1, §3.3.1, §3.12.2, §5, §6, §10, §11, §12, §14) et les chiffres de taille rectifiés (B ajoute 17 Kio, A 66 Kio) : la règle commune donne la forme **B** ; pages MCP pré-sérialisées retenues ; `schemars` écarté aussi par la compilation ; prise de domaine Unix sous Windows par défaut, TCP en repli (§3.1.1, §3.9.1 alignés sur DEC-189) ; l'annuaire `&'static [KnownModule]` et `HostProfile` pris de `t3dd_base` (plus de boucle avec `t3dd_module`) ; domaines du socle au singulier, `math`, `ecs` et `base` ajoutés ; `history.get` déclarée ; `ReflectSeed` adaptateur des seules commandes ; « machine de mesure » ; questions 7 à 10 nées des mesures ; table en tête du §13 ; 2026-11-19, amendement validé par DEC-226 : chaque lot qui crée une crate inscrit sa ligne dans `tools/crates.tsv` (§14 : `commandes-L3`) |
| **Specs d'entrée** | `docs/specs/000-etudes/007-pilotage-et-automatisation/etude-reference.md` (relue le 2026-11-17 ; en cours de reprise de forme, voir §2) ; `docs/specs/000-etudes/007-pilotage-et-automatisation/etudes/trillion3d-actions-et-mcp.md` ; `docs/specs/000-etudes/002-core-boucle-de-frame/etude-reference.md` (Q-9, `FRM-F14`) ; `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md` (§9, surface provisoire de P0) |
| **Crates concernées** | `t3dd_command`, `t3dd_command_macros` (couche 1) ; `t3dd_link` (couche 5, **ajoutée par ce design**), `t3dd_cli`, `t3dd_mcp`, `t3dd_utcp` (couche 5) |
| **Designs dont celui-ci dépend** | `core.md` au commit `d740c20` (types de base, mémoire, façade, mécanisme des modules : DEC-101), `ecs.md` `d26ac42` (réflexion, accès au monde, `DeferredWriter`, `StorageShare`), `ordonnanceur.md` `d740c20` (thread dédié, tâches de fond, nœuds exclusifs), `frame.md` `d740c20` (graphe du pas, lot de service), `reglages.md` `2b6b613` (registre de réglages et ses commandes), `scene.md` `d26ac42` (pas d'annulation, identités stables, un écrivain par document) ; les sept designs de P1 sont soumis ensemble, leur accord conduit par l'agent du chantier (tour de clôture) et vérifié par les relectures de conformité ; ce que ce design attend de chacun est listé en §13 |
| **Bancs préparatoires** | demande versée à `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md` ; chaque choix qu'ils tranchent est nommé avec sa règle en §12 |

Règle servie : n°3, « tout est pilotable » (`docs/regles/09-tout-pilotable.md`, PIL-1 à
PIL-12), et le socle de la règle n°4 (chaque réglage se lit et s'écrit par commande ;
le registre de réglages lui-même est `reglages.md`).

Sources externes lues pour ce design le 2026-11-17, citées là où elles servent :
spécification MCP `2026-07-28` (https://modelcontextprotocol.io/specification/2026-07-28,
son journal des changements et sa page « Tools ») ; feuille de route et source de `rmcp`
3.10.0 (https://github.com/modelcontextprotocol/rust-sdk, version publiée le
2026-11-12 ; la seconde passe retient `=3.11.0`, publiée le 2026-11-17, relue sur crates.io le
2026-11-18) ; dépôt de la spécification UTCP
(https://github.com/universal-tool-calling-protocol/utcp-specification, dernier commit le
2026-09-16) et sa bibliothèque de référence (`utcp` 1.2.0 sur PyPI, 2026-09-16) ;
crates.io pour les versions et licences. Pour la plateforme (§3.9.1) : l'en-tête `sys/un.h`
du SDK de macOS de la machine de mesure (`sun_path[104]`) ; la page de manuel `unix(7)`
(https://man7.org/linux/man-pages/man7/unix.7.html) ; la page « Named Pipe Security and
Access Rights » de Microsoft Learn
(https://learn.microsoft.com/en-us/windows/win32/ipc/named-pipe-security-and-access-rights,
mise à jour le 2025-04-15) ; la spécification « XDG Base Directory » 0.8
(https://specifications.freedesktop.org/basedir/latest/) ; la documentation et le source de
`tokio` 1.54.1 (`tokio::io::Stdin`, `ServerOptions` des tubes nommés).


## Parties du document

Le texte de ce design est rangé en parties (texte intact, rien de retiré) ; cet index garde le titre, la table, les sections tenues par les contrôles (§7, §8, §16, Statut) et, pour chaque section déplacée, son titre avec le lien vers sa partie.

| Partie | Lignes | Contenu |
|---|---|---|
| [02-01-2-exigences-reprises-des-specs.md](002-commandes-exigences-reprises-des-specs.md) | 119 | 2. Exigences reprises des specs … Étude `trillion3d-actions-et-mcp.md` : `EX-1` à `EX-20`, `Q-1` à `Q-14` |
| [03-01-p1-3-architecture.md](003-commandes-architecture.md) | 344 | 3. Architecture … 3.2.3 Préparer un jeu livré : sortie « test » ou sortie « production » (DEC-113) |
| [03-01-p2-3-3-la-declaration-d-une-commande.md](004-commandes-la-declaration-d-une-commande.md) | 345 | 3.3 La déclaration d'une commande … 3.4.1 Ce que garantissent persist et destroy, dès P1 |
| [03-02-p1-3-5-la-porte-unique-et-l-enveloppe.md](005-commandes-la-porte-unique-et-l-enveloppe.md) | 438 | 3.5 La porte unique et l'enveloppe … 3.8.4 Identités dans un script rejoué |
| [03-02-p2-3-9-securite.md](006-commandes-securite.md) | 187 | 3.9 Sécurité … 3.11 Ce que ce registre fournit au registre de réglages, et ce qu'il lui laisse |
| [03-03-p1-3-12-les-trois-surfaces.md](007-commandes-les-trois-surfaces.md) | 298 | 3.12 Les trois surfaces … 3.15 Plusieurs pistes : plusieurs frontières en même temps, un écrivain par donnée |
| [03-03-p2-3-16-les-commandes-de-jeu-une-estamp.md](008-commandes-les-commandes-de-jeu-une-estamp.md) | 236 | 3.16 Les commandes de jeu : une estampille, une porte, toutes les origines (DEC-136) … 3.17 Par plateforme : capacité, chemin, repli, état (DEC-142, DEC-148) |
| [03-03-p3-3-18-troisieme-passe-interface-grand.md](009-commandes-troisieme-passe-interface-grand.md) | 173 | 3.18 Troisième passe : interface, grands mondes, son, effets, code de jeu, éditeur (DEC-185 à DEC-210) … 3.18.8 Le canal des commandes sur le web (DEC-215, T-WEB-7, les deux chemins ; etude-export-web.md §6, P1-8) |
| [04-01-4-api-publique.md](010-commandes-api-publique.md) | 206 | 4. API publique |
| [05-01-5-modele-d-execution.md](011-commandes-modele-d-execution.md) | 164 | 5. Modèle d'exécution |
| [09-01-p1-9-surface-de-commande.md](012-commandes-surface-de-commande.md) | 199 | 9. Surface de commande … 9.3 Grammaire des noms (pour tous les designs) |
| [09-01-p2-9-4-reglages.md](013-commandes-reglages.md) | 37 | 9.4 Réglages |
| [09-01-p3-suite-reglage-type-defaut-et-d-ou-il.md](014-commandes-suite-reglage-type-defaut-et-d-ou-il.md) | 94 | suite : Réglage / Type / Défaut, et d'où il vient / Bornes / Unité / Portée / Prise d'effet / Valeur par niveau de rendu / |
| [09-01-p4-suite-pas-de-link-enabled-l-etat-du.md](015-commandes-suite-pas-de-link-enabled-l-etat-du.md) | 36 | suite : Pas de link.enabled. L'état du module au lancement est le réglage de core.md, |
| [09-01-p5-dans-l-editeur.md](016-commandes-dans-l-editeur.md) | 13 | Dans l'éditeur |
| [12-01-12-plan-de-tests-et-de-mesures.md](017-commandes-plan-de-tests-et-de-mesures.md) | 125 | 12. Plan de tests et de mesures … Questions ouvertes des fiches de bancs : réponses (seconde passe) |
| [13-01-p1-13-ecarts-risques-questions-ouvertes.md](018-commandes-ecarts-risques-questions-ouvertes.md) | 263 | 13. Écarts, risques, questions ouvertes … Accord avec core.md |
| [13-01-p2-reponses-aux-attendu-de-commandes-md.md](019-commandes-reponses-aux-attendu-de-commandes-md.md) | 159 | Réponses aux « Attendu de commandes.md » des autres designs … À trancher par la mesure (DEC-223, 2026-11-19) |
| [13-01-p3-questions-pour-le-mainteneur.md](020-commandes-questions-pour-le-mainteneur.md) | 241 | Questions pour le mainteneur … Ce qui n'a pas pu être vérifié |
| [14-01-14-decoupage-en-lots.md](021-commandes-decoupage-en-lots.md) | 115 | 14. Découpage en lots |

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
| Le contenu des pas d'annulation d'une scène, sa révision par objet, la source d'identifiants d'un document ; la résolution d'un chemin d'objet (l'historique générique et `history.*` sont ici, §3.8.2) | `scene.md` |
| Le mécanisme des modules : déclaration par le projet, présence, état allumé ou éteint, ordre de démarrage, preuve qu'un module absent n'est pas lié | `core.md` (ce que ce design fournit et attend : §3.2, §13) |
| La place exacte de la frontière de commandes dans le pipelining | `frame.md` (ce design la demande en §5) |
| Les commandes de chaque système (monde, scène, frame, tâches…) | le design de chaque système ; ce design fixe la forme et les règles |
| L'interface graphique qui appelle les commandes, le panneau de console de l'éditeur | P3b (`editeur.md`) : il ne peut appeler que des commandes (§3.10) |
| L'accès distant hors de la machine (TLS, jetons à portée longue) | conçu ici (§3.9), non livré en P1 : refusé au démarrage |
| La correspondance de nos commandes avec les actions de Trillion3D | `export-web.md` (T3D-7, DEC-060) |

**En quoi ce système fait mieux que l'app de référence.**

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
[02-01-2-exigences-reprises-des-specs.md](002-commandes-exigences-reprises-des-specs.md)
### Règle n°3 : `PIL-1` à `PIL-12`
[02-01-2-exigences-reprises-des-specs.md](002-commandes-exigences-reprises-des-specs.md)
### Spec `pilotage-et-automatisation.md`
[02-01-2-exigences-reprises-des-specs.md](002-commandes-exigences-reprises-des-specs.md)
### Autres specs
[02-01-2-exigences-reprises-des-specs.md](002-commandes-exigences-reprises-des-specs.md)
### Étude `trillion3d-actions-et-mcp.md` : `EX-1` à `EX-20`, `Q-1` à `Q-14`
[02-01-2-exigences-reprises-des-specs.md](002-commandes-exigences-reprises-des-specs.md)
## 3. Architecture
[03-01-p1-3-architecture.md](003-commandes-architecture.md)
### 3.1 Vue d'ensemble
[03-01-p1-3-architecture.md](003-commandes-architecture.md)
### 3.2 Module au choix ou socle (DEC-101)
[03-01-p1-3-architecture.md](003-commandes-architecture.md)
### 3.3 La déclaration d'une commande
[03-01-p1-3-architecture.md](003-commandes-architecture.md)
### 3.4 Classes d'effet : le risque se déduit de ce que la commande peut toucher
[03-01-p1-3-architecture.md](003-commandes-architecture.md)
### 3.5 La porte unique et l'enveloppe
[03-02-p1-3-5-la-porte-unique-et-l-enveloppe.md](005-commandes-la-porte-unique-et-l-enveloppe.md)
### 3.6 Essai à blanc pour toute commande
[03-02-p1-3-5-la-porte-unique-et-l-enveloppe.md](005-commandes-la-porte-unique-et-l-enveloppe.md)
### 3.7 Actions longues, lots, événements
[03-02-p1-3-5-la-porte-unique-et-l-enveloppe.md](005-commandes-la-porte-unique-et-l-enveloppe.md)
### 3.8 Annulation, journal, rejeu, identité
[03-02-p1-3-5-la-porte-unique-et-l-enveloppe.md](005-commandes-la-porte-unique-et-l-enveloppe.md)
### 3.9 Sécurité
[03-02-p1-3-5-la-porte-unique-et-l-enveloppe.md](005-commandes-la-porte-unique-et-l-enveloppe.md)
### 3.10 L'interface est un client comme les autres
[03-02-p1-3-5-la-porte-unique-et-l-enveloppe.md](005-commandes-la-porte-unique-et-l-enveloppe.md)
### 3.11 Ce que ce registre fournit au registre de réglages, et ce qu'il lui laisse
[03-02-p1-3-5-la-porte-unique-et-l-enveloppe.md](005-commandes-la-porte-unique-et-l-enveloppe.md)
### 3.12 Les trois surfaces
[03-03-p1-3-12-les-trois-surfaces.md](007-commandes-les-trois-surfaces.md)
### 3.13 Mode sans fenêtre et capacités de l'hôte
[03-03-p1-3-12-les-trois-surfaces.md](007-commandes-les-trois-surfaces.md)
### 3.14 L'outillage de P0 rejoint le registre, sans que le moteur dépende de lui
[03-03-p1-3-12-les-trois-surfaces.md](007-commandes-les-trois-surfaces.md)
### 3.15 Plusieurs pistes : plusieurs frontières en même temps, un écrivain par donnée
[03-03-p1-3-12-les-trois-surfaces.md](007-commandes-les-trois-surfaces.md)
### 3.16 Les commandes de jeu : une estampille, une porte, toutes les origines (DEC-136)
[03-03-p1-3-12-les-trois-surfaces.md](007-commandes-les-trois-surfaces.md)
### 3.17 Par plateforme : capacité, chemin, repli, état (DEC-142, DEC-148)
[03-03-p1-3-12-les-trois-surfaces.md](007-commandes-les-trois-surfaces.md)
### 3.18 Troisième passe : interface, grands mondes, son, effets, code de jeu, éditeur (DEC-185 à DEC-210)
[03-03-p1-3-12-les-trois-surfaces.md](007-commandes-les-trois-surfaces.md)
## 4. API publique
[04-01-4-api-publique.md](010-commandes-api-publique.md)
## 5. Modèle d'exécution
[05-01-5-modele-d-execution.md](011-commandes-modele-d-execution.md)
## 6. Mémoire

| Donnée | Allocateur | Durée de vie | Sur le chemin de la frame ? |
|--------|------------|--------------|-----------------------------|
| déclarations, descripteurs de types | statiques (binaire) | programme | lus seulement |
| octets du catalogue (index compact, descriptions complètes) | un bloc alloué au gel du registre | jusqu'au prochain gel (rechargement à chaud, P7) | non |
| file d'entrée, file de sortie | anneaux de capacité fixe, alloués au démarrage du point d'entrée (ou de l'interface) | session | oui : écriture et lecture sans allocation |
| appel venu d'une surface : arguments typés | alloués par le thread du point d'entrée ; la boîte traverse la file, revient avec le résultat et est libérée par le point d'entrée | un appel | la frame ne fait ni allocation ni libération pour router |
| appel interne d'un système (paramètre `DeferredWriter` d'`ecs.md`) | files typées par commande dans le monde, une voie par participant, une case par bloc, avec la clé d'ordre des changements différés (rang du système, rang de bloc, ligne, rang de l'enregistrement) ; capacité gardée, vidées par `World::drain_sent_commands` à la frontière suivante | jusqu'à la frontière suivante | oui : zéro allocation en régime établi |
| table d'attente des enveloppes | une par piste, de capacité `command.inbound_capacity`, réservée à la création de la piste | la piste | oui : écriture et relecture sans allocation |
| résultat typé | alloué par le gestionnaire s'il le faut (par exemple une liste) | un appel | dépend de la commande : une commande déclarée `alloc_free` n'alloue rien (test) ; les autres sont comptées à part (ci-dessous) |
| erreur rendue à la frontière | texte statique et arguments de taille fixe, formatés à la sérialisation (§3.5.3) | un appel | aucune allocation |
| anneaux d'événements | un par sujet, alloué au premier abonné, enregistrements de taille fixe | tant qu'un abonné existe, plus la rétention | écriture sans allocation |
| relevé des appels : enregistrements fixes | un anneau par piste, alloué au premier appel | session | une écriture de taille fixe par commande appliquée, sans allocation |
| relevé des appels : journal des arguments | un anneau d'octets par source, alloué au premier appel de la source | session | non : écrit par le thread qui a lu les arguments |
| demandes en attente, confirmations en attente | tables de capacité fixe (réglages), du point d'entrée | session | non |
| table des travaux, clés de requête gardées | tables de capacité fixe (réglages) | session | non |

**Budgets proposés** (à confirmer par `bench/commandes-latence`, banc annoncé). **Ils
valent sur la machine de mesure du moment** (le M2 Max ; DEC-105, DEC-148 point 3) : c'est là
qu'ils se mesurent et qu'un dépassement fait échouer le banc. **Sur une autre machine de
mesure**, ces chiffres ne valent pas tels quels : sa première série les publie, avec la machine,
la commande et le commit, et le rapport du chantier qui l'ajoute propose ses propres seuils
absolus au mainteneur ; d'ici là, seuls les seuils relatifs ci-dessous y font échouer le banc.
Hors des machines de mesure, les tests de la CI ne vérifient que ce qui ne dépend pas du
matériel (zéro allocation sur la frame, aucun verrou, nombre de threads, ordre) ; les durées
sont relevées et publiées, et ce qui tient lieu de seuil est relatif : la frontière doit tenir
dans son budget en millièmes du pas de la piste, et un appel `frame_boundary` doit répondre en
moins d'un pas plus la latence du lien mesurée sur la même machine.

| Mesure | Budget | Déjà mesuré par un banc préparatoire (machine de mesure, macOS) |
|--------|--------|------------------------------------------------------------------|
| frontière sans commande | ≤ 50 ns, aucune allocation | — |
| frontière avec une commande `control` simple (`frame.step`) depuis une surface | routage ≤ 2 µs hors gestionnaire, aucune allocation sur la frame | — |
| réveil du point d'entrée par la frame | ≤ 5 µs au p99, une fois par frontière au plus (budget absolu ; à trancher par la mesure, point M1, §13) | **manqué** par tous les moyens sûrs : `mio::Waker` (forme B) 11,8 µs au p99 à 120 réveils par seconde, machine pas au repos (`prep-commandes-reveil`) |
| `command.describe` côté hôte | ≤ 5 µs (copie d'octets) | — |
| gel du registre et construction du catalogue, 1 000 commandes | ≤ 20 ms au démarrage `[à mesurer]` | — |
| aller-retour d'une commande `immediate` par la socket locale | ≤ 100 µs au p50, ≤ 500 µs au p99 | tenu par la forme B : 6,3 / 71,6 µs (un client), 15,1 / 32,8 µs (quatre), serveur d'écho (`prep-commandes-socket`, au repos) ; le vrai chemin, porte et sérialisation comprises, à `bench/commandes-latence` |
| aller-retour d'une commande `frame_boundary` | ≤ un pas de la piste + 500 µs au p99 (au défaut de 120 pas par seconde, DEC-116 : 8,8 ms) | — |
| index compact du catalogue | ≤ 96 octets par commande en moyenne | — |
| appel initial MCP en mode `search` | ≤ 8 Kio | — |
| mémoire au repos, module `link` éteint | aucune allocation du module | — |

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
| D1 | oui | Le registre est fait de données statiques, adressées par index (`CommandId`) ; travaux et abonnements par poignées générationnelles ; références d'objets par identifiant stable ou poignée (§3.8.4) ; aucun `Rc`/`Arc` dans les données de jeu (seulement dans l'outil `t3dd` et le point d'entrée). | Relecture ; `stale_reference` testé sur une poignée périmée |
| D2 | oui | Les commandes s'appliquent dans le graphe du pas : le nœud exclusif « frontière et horloge » puis le nœud parallèle des lectures (§5) ; plusieurs pistes ont leurs frontières en même temps sans donnée partagée (§3.15) ; les travaux longs vont à l'ordonnanceur ; les seuls threads hors du graphe de frame sont ceux du point d'entrée (`t3dd-link-*`), listés ici, en nombre borné (§3.1.1), créés par l'ordonnanceur. | Test `no_link_thread_when_off` ; compte des threads de l'hôte, module allumé : celui de la forme retenue (§12) |
| D3 | oui | La frontière précède la simulation du pas N+1 et n'attend ni le rendu ni le GPU. | Relecture de l'intégration dans `frame.md` ; banc `bench/commandes-latence` |
| D4 | oui | Routage sans allocation côté frame (§6) ; appels internes dans les files de `DeferredWriter` (`ecs.md`) ; relevé en enregistrements fixes, arguments écrits hors de la frame ; table d'attente des enveloppes réservée ; anneaux préalloués. | Test d'allocation C-2 avec commandes en vol (`boundary_allocates_nothing`) |
| D5 | oui | Déclarations par macros dérivées à la compilation ; schémas écrits une fois depuis les descripteurs statiques de la réflexion ; aucune recherche par nom ni réflexion à l'appel (index). | Compteur `catalog_builds` ; relecture des macros |
| D6 | non | Sans objet : aucun pipeline GPU. | — |
| D7 | non | Sans objet : aucun rendu. | — |
| D8 | non | Sans objet : aucune synchronisation GPU. | — |
| D9 | oui | Les scripts et les lots sont des données (suites d'appels avec références), sans boucle ni condition : rien n'est interprété ; les commandes sont du Rust compilé. | Relecture du format `t3dd.script.v1` |
| D10 | oui | Ajouter une commande = une fonction annotée, recompilée par l'incrémental, sans génération de code séparée ; le catalogue sait se reconstruire au rechargement à chaud (P7) et l'annonce (`command.catalog_changed`, `notifications/tools/list_changed`). | C-1 mesuré avec les crates de commandes ; test de regel du registre |
| D11 | oui | Les protocoles publics vivent dans l'outil `t3dd`, hors de l'hôte ; un message malformé rend une erreur, jamais un arrêt de l'hôte. | Test `malformed_wire_never_panics` (entrées aléatoires) ; test de coupure du relais pendant un appel |
| D12 | oui (DEC-136) | La réplication n'est pas une commande (`reseau.md`) ; mais toute action de jeu porte dès P1 l'estampille dont le réseau aura besoin (joueur posé par la porte, source, numéro, pas visé, origine), une origine distante passe par la même porte et toutes ses étapes, et la liste blanche des commandes admises d'elle est la déclaration `play` (§3.16) : P9 n'ajoute ni second chemin ni second format d'entrée. Les arguments de position utilisent les positions `f64` de `t3dd_math`. | `play_stamp_set_by_gate`, `two_sources_one_player_keep_all_actions`, `remote_origin_only_inputs`, `play_inputs_follow_their_rules` (§12) ; `solo_matches_paired` (`frame.md` §12) ; revue de `reseau.md` (P9) contre §3.16 |
| D13 | oui | Aucune entrée-sortie dans la frame : le journal sur fichier, les écritures et les lectures de fichiers passent en tâche de fond ou sur le thread du point d'entrée. | Relecture ; banc `bench/commandes-latence` (aucune frontière au-delà du budget) |
| D14 | oui | Les crates du moteur ne dépendent que de `t3dd_command` (léger : `serde`, `serde_json`, réflexion), qui ne nomme aucun type de `t3dd_tasks`, `t3dd_ecs` ni `t3dd_frame` : aucune boucle (§4) ; `rmcp`, `hyper`, `clap` ne compilent que pour l'outil `t3dd` ; le jeu qui prend `link` ne lie que la forme retenue en §3.1.1 (forme B : `mio` et `nix`) ; génériques limités à des fonctions en ligne qui délèguent. | C-1 avec du vrai code ; **mesuré** par `prep-commandes-compilation` : la forme B compile à froid en 1,86 s (`dev`) et 3,34 s (`release`), la pile de l'outil en 33,67 s, jamais pour un jeu (§3.1.1) |
| D15 | oui | Budget par frontière ; une commande lente est signalée et doit passer en tâche de fond ; aucune attente bloquante. | Banc `bench/commandes-latence` : temps de frontière p99 sous rafale de 1 000 appels |
| D16 | oui | Sans client : aucun thread, aucune socket, une lecture atomique par frontière ; sans abonné : aucun événement construit ; catalogue jamais reconstruit à la demande ; boucle en pause endormie jusqu'à un appel. | Test `no_link_thread_when_off` ; banc, scénario « au repos » ; C-5 de `p1-simulation` avec et sans module `link` ; DEC-136 : en solo, une commande de jeu ne paie que son estampille — ni doublon cherché, ni copie, ni journal (§3.16) : `bench/session-solo`, partie « porte » (`frame.md`) |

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
| `AUT-F14` disponibilité selon le type de build | même registre dans tous les builds ; seul le module `link` (pris par défaut, marque `test`) gouverne l'accès externe ; un jeu livré en sortie « test » l'a, éteint, et peut l'allumer ; la sortie « production » le retire par choix explicite de l'auteur, et le binaire le prouve (DEC-113, §3.2.3) | test : un hôte au profil « jeu livré », sortie « test », répond par `link` allumé ; `production_output_has_no_link_no_texts` |
| `AUT-F15` console sans joueur silencieuse | aucune commande ne dépend d'un joueur ; une condition manquante rend `unavailable` avec sa raison | relecture des déclarations |
| `AUT-F16` pilotage IA expérimental, éditeur seulement | MCP et UTCP pour tout hôte (jeu, exemple, éditeur), par le même relais | test d'intégration sur `p1-simulation` |
| `AUT-F17` Python, éditeur seulement, démarrage lent | aucun interpréteur : le terminal, MCP et UTCP appellent du Rust compilé ; un hôte sans fenêtre suffit | — |
| `AUT-F18` tube nommé propre à une plateforme | un seul fil, `t3dd.link.v1`, sur les trois systèmes : socket de domaine Unix sous macOS et Linux, boucle locale TCP avec le jeton sous Windows (§3.9.1) | macOS mesuré ; Windows et Linux : CI |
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

| Technique | Niveau | Appliquée ici ? | Comment | Statut sur la machine de mesure |
|-----------|:---:|:---:|---------|------------------------------------|
| `T-PIL-1` registre unique d'où dérivent terminal, MCP, UTCP | MUST | oui | §3.3, §3.12 | mesurable |
| `T-PIL-2` mode sans fenêtre | MUST | oui, pour P1 | §3.13 ; P2, P3b et P8 l'étendent au GPU et à l'éditeur | mesurable |
| `T-PIL-3` test de parité en CI | MUST | oui | §12 | mesurable |
| `T-CPU-5` files sans verrou, pas de mutex sur le chemin d'une frame | MUST | oui | §5 : files bornées, table d'attente des enveloppes ; réveil sans verrou selon la forme (`Thread::unpark` en A, `mio::Waker` en B, octet de réveil en C) | mesurable |
| `T-LAT-6` rien de bloquant dans une frame | MUST | oui | §5, D13 | mesurable |
| `T-CPU-3` mimalloc, arènas de frame, pools | MUST | oui (usage) | appels internes dans les files de `DeferredWriter` ; tables de capacité fixe | mesurable |
| `T-CPU-8` changements différés appliqués en lot | SHOULD | oui | la frontière de commandes est un point de synchronisation ; les changements de structure passent par les tampons de l'ECS | mesurable |
| `T-CPU-1` SoA, alignement, faux partage | MUST | oui (ce qui le concerne) | têtes et queues des files sur des lignes de 128 octets distinctes | mesurable |
| `T-CPU-4` ordonnanceur conscient de la topologie | MUST | oui (usage) | les threads `t3dd-link-*` dans la classe `economy` d'`ordonnanceur.md` (`link.thread_class`), pour qu'ils ne prennent pas un cœur performance et laissent passer le thread du jeu | adaptée |
| `T-REG-1`, `T-REG-3` registre et couverture des réglages | MUST | fournis à `reglages.md` | §3.11 | mesurable |
| `T-CPU-2`, `T-CPU-6`, `T-CPU-7` | — | sans objet | aucune boucle de calcul, aucun pas de simulation, aucun gros tas | — |
| `T-NET-1` réseau : transport, réplication, prédiction et réconciliation | SHOULD (P9) | préparé (DEC-136) | l'estampille des actions de jeu, la porte unique, la liste blanche des origines distantes, le journal des actions qu'une resimulation rejoue (§3.16) : P9 y branche son transport | spécifiée seulement en P1 ; mesurable avec P9 |
| `T-PIL-4` `rmcp` épinglé derrière un trait à nous, serveur minimal en plan B | MUST | **oui** (seconde passe) | `=3.11.0`, trait `McpHost`, plan B derrière le même trait (§3.12.2) | parité sur les deux serveurs ; suite officielle à la fin de `commandes-L4` |
| `T-PIL-5` texte non fiable, accord pour un outil nouveau | MUST | **oui** | `x-t3dd-untrusted` posé par le rédacteur, jamais dans une description ; génération du catalogue par connexion (§3.9.4) | `untrusted_text_never_in_descriptions`, `every_text_result_field_classified`, `new_tool_needs_approval` |
| `T-PIL-6` qualité de la recherche d'outils | SHOULD | **oui** | BM25 et synonymes (§3.12.2) | `prep-commandes-recherche` : 95 % dans les trois premiers |
| `T-PIL-7` OpenAPI 3.1, complétion du terminal | SHOULD | **oui** | `catalog_to_openapi`, `cli.get_completions`, `clap_complete` épinglé (§3.12) | `openapi_covers_catalog`, `completions_cover_catalog` |
| `T-PIL-8` nombres de 64 bits sur toutes les surfaces | MUST | **oui** | texte décimal pour tout entier de 64 bits dont la plage dépasse ±2⁵³ (§3.3.1) | `u64_roundtrip_on_all_surfaces` |
| `T-PIL-9` prise AF_UNIX sous Windows, TCP en repli | SHOULD | **oui** (conçu) | `uds_windows` dans le dossier de l'utilisateur ; TCP gardé (§3.9.1, §3.17) ; choix du mainteneur, DEC-189 | `prep-commandes-socket-windows` : conçu sans être mesuré |
| `T-DOC-5` pilote de fusion de git | MUST | **oui** (sa part) | point d'entrée `t3dd merge-driver` de l'outil (§3.12.1) ; l'algorithme est à `scene.md` §3.19 | tests de `scene.md` ; `prep-scene-fusion` |
| `T-FILM-1` temps du cinéma dès P1 | MUST | **oui** (sa part) | une commande se date sur la séquence (`RationalTime`), à l'échantillon, ou sur un code temporel avec la source qui en donne le format (§3.16) | `sequence_dated_command_applied_at_its_step`, `timecode_format_mismatch_refused` (L1) |
| `T-FILM-2` mode « image par image » | MUST | **sa part seulement** | rien de plus ici : une commande datée sur une autre base s'applique au premier pas dont l'intervalle la contient, ce qui vaut aussi pour N sous-pas par image (`frame.md`) | tests de `frame.md` ; `prep-image-par-image` |
| `T-FILM-3` pistes d'événements et de commandes datées | MUST | **oui** (sa part) | la date `SequenceTime` et le trait `TimeBase` ; les lignes de script portent la même forme (§3.16) | `sequence_dated_command_applied_at_its_step` (L1) ; `prep-pistes` |
| `T-PV-3` code temporel SMPTE, images sautées | MUST | **sa part seulement** | la date `Timecode` porte une valeur et sa source, le format vient de la source ; le décodage LTC est à P9c | `timecode_format_mismatch_refused` (L1) ; tests de `core.md` (`timecode_drop_frame_roundtrip`) |
| `T-IO-3` identité d'asset indépendante du chemin | MUST | **oui** (sa part) | aucune commande de jeu ne prend un chemin : « jouer un son » passe par un événement nommé (`command.path_in_play_input`, §3.16) | `play_input_refuses_path_argument` (L2) |
| `T-UI-9` toute action d'interface, aide technique comprise, est une commande `ui.*` | MUST | **sa part** | domaine `ui` réservé, chemin stable par élément, focus par joueur, parité des actions d'assistance (§3.18.2) ; les commandes sont à P3b | `ui_assistive_actions_are_commands` (P3b) |
| `T-AUD-4` commande sonore datée, bloc en cadence rationnelle | MUST | **oui** (sa part) | dates en échantillons (§3.16), bloc en `RationalTime`, suite exacte (§3.18.3) | `audio_span_sequence_at_30000_1001` (L1) |
| `T-JEU-6` commandes d'un module rechargé retirées puis reposées | MUST | **oui** (sa part) | même nom, `CommandRef` résolues par nom (§3.18.4) | `command_ref_survives_reload` (L1), `reload_rereg_commands_same_names` (L2) |
| `T-JEU-25` un seul format de test de jeu | MUST | **oui** | `t3dd.script.v1` avec points de contrôle d'empreinte (§3.18.5) | `script_checkpoint_mismatch_reported` (L1) ; `prep-rejeu-jeu` (P7) |
| `T-MON-5` cellule entrée par un événement daté | MUST | **sa part** | les commandes `world.cell.*` réservées au module de P6 ; l'événement daté est une entrée de simulation comme une commande (`frame.md`) | `reserved_subdomain_refused` (L1) |
| `T-EDI-3` toute action de l'éditeur est une commande ; l'auteur dans le contexte ; parité par bouton | MUST | **oui** (sa part) | `Author` posé par la porte et écrit au journal ; `CommandRef` par bouton (§3.10, §3.18.6) | `author_set_by_gate` (L1) ; `editor_buttons_are_commands` (P3b) |
| `T-EDI-4` historique par document, gestes fondus, lot atomique, entrées par tuiles | MUST | **oui** (sa part) | commande « geste » à phases, `absorb` ; entrée à tuiles tout ou rien (§3.18.6) ; pas de structure persistante tierce | `gesture_command_is_one_step`, `tile_diff_entry_all_or_none` (L1) ; `prep-editeur-historique` (P3b) |
| `T-EDI-12` session à plusieurs : un hôte ordonne et peut refuser, dernier arrivé gagne, présence jamais écrite, reprise après coupure par le journal | MUST (P8, P1) | **sa part** | origine `peer` réservée, `command.refused_by_host` ; la reprise après coupure d'un pair se fait par le journal ordonné de l'hôte, renvoyée à P8 (§3.18.6) | `refused_by_host_reaches_envelope` (L1) ; `prep-editeur-session-commune` (P8) |
| `T-EDI-14` défaire seulement ses propres pas ; la sélective par clés après lecture des brevets | MUST (P8, P1) | **bloqué en P1** | point d'accroche gardé, chemin non écrit, refus `history.selective_undo_blocked` (§3.8.2) ; levé en P8 | `selective_undo_blocked_until_patent_reading` (L1) |
| `T-EDI-20` agent d'IA : niveaux d'accès par classe d'effet, lecture seule par défaut, chaque modification confirmée | MUST (P8, P8c, P1) | **oui** (sa part) | une seule échelle de droits (§3.9.2) ; `mcp.grants = observe`, `mcp.confirm_classes` (DEC-210, DEC-216) | `mcp_default_is_read_only` (L4) |
| `T-WEB-5` interface de stockage asynchrone (les deux chemins de DEC-215) | MUST | **oui** | `StorageBackend` ; au chemin 1, le stockage de Trillion3D derrière lui ; au chemin 2, `WebStorage` (§3.18.7) | `memory_storage_matches_native`, `persist_promise_holds_on_every_backend` (L1) |
| `T-WEB-7` rien ne bloque le fil principal du navigateur ; canal asynchrone (les deux chemins) | MUST | **oui** (sa part) | `host.caller_may_wait` faux : toute attente bornée devient nulle ; pas de socket d'écoute, pont de l'hôte (§3.18.8) | `no_wait_when_caller_may_not_wait` (L1) |
| `T-NON-55` écrire les procédés des brevets d'édition collaborative, et l'annulation sélective par clés, avant leur lecture | NON (à ne pas faire) | **tenu** | l'annulation sélective est bloquée et refusée avec sa raison (§3.8.2) | `selective_undo_blocked_until_patent_reading` (L1) |
| `T-NON-63` une attente bloquante sur le fil principal du navigateur | NON (à ne pas faire) | **tenu** | §3.18.8 | `no_wait_when_caller_may_not_wait` (L1) |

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
| Recherche d'outils et chargement différé des définitions | https://platform.claude.com/docs/regles/agents-and-tools/tool-use/tool-search-tool ; https://www.anthropic.com/engineering/advanced-tool-use (2025-11) : jusqu'à 85 % de jetons de définition en moins, chiffre du fournisseur | contexte initial borné quel que soit le catalogue | oui : mode `search` par défaut, côté serveur, pour tous les clients | test : appel initial ≤ 8 Kio |
| « Mode code » : l'agent écrit un programme qui appelle une API typée au lieu d'enchaîner les outils | https://blog.cloudflare.com/code-mode/ (2025-09) ; https://infoq.com/news/2026/04/cloudflare-code-mode-mcp-server (2026-04) | moins d'allers-retours et de résultats intermédiaires dans le contexte | en partie : lots avec références de pas (§3.7.2), sans interpréteur ni bac à sable (D9) | test `batch_returns_only_requested` |
| UTCP 1.1 : protocoles autorisés par manuel ; bibliothèque de référence 1.2 : HTTP en clair seulement vers une boucle locale littérale, arguments CLI passés par variables d'environnement | dépôt de la spécification (2026-09-16) ; `utcp` 1.2.0 (PyPI, 2026-09-16) et son source (commit du 2026-10-25) | manuel accepté par les clients de référence, sans injection par le gabarit CLI | oui | `utcp_manual_conforms` |
| Tiers de conformité des SDK MCP (SEP-1730) | feuille de route de `rmcp` | choisir un SDK suivi | oui : `rmcp`, Tier 1 | — |
| Entrées de jeu datées du pas et attribuées à un joueur, seules choses qu'un pair ou un client envoie ; le moteur rend à chaque pas les entrées et leur état (confirmée, prédite) (GGRS 0.13 : `AdvanceFrame` porte `(entrée, InputStatus)` par joueur ; DEC-136) | https://docs.rs/ggrs/0.13.0/ggrs/enum.GgrsRequest.html (lu le 2026-11-18) ; étude `docs/specs/P9-reseau-serveurs-et-production-virtuelle/028-reseau/002-etudes-etude-multijoueur.md`, « Temps, alignement des pas » | une seule entrée pour le solo, le serveur et le client | **oui, et au-delà** : l'estampille est posée par la porte, jamais par l'émetteur ; les entrées passent par le registre de commandes, donc par le terminal, MCP et UTCP aussi (DEC-132) | `play_stamp_set_by_gate` ; `bench/session-solo` |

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
| Un appel d'agent qui écrit attend la fin d'un geste de personne, 3 s au plus (§3.7) | dépassé : aucune attente ; l'appel fait son propre pas, hors du geste ; un conflit sur les mêmes clés se voit à l'annulation (§3.8.1) | `agent_call_during_gesture_is_own_step` |
| Historique joint de deux documents (EX-7) | retenu pour un lot sur deux documents d'une piste (§3.8.2) | `batch_two_documents_undo_together` |
| Textes en dur, grisure par raison (EX-15) | retenus : `title` est une clé de texte ; la grisure lit la disponibilité | `no_hardcoded_text`, `greying_follows_reason` |

### Export web

DEC-215 : deux chemins. **Chemin 1**, le principal : le projet passe par Trillion3D, et seule la
logique de jeu est compilée en WebAssembly. **Chemin 2**, plus tard (P8b, `export-web-webgpu.md`) :
notre moteur entier tourne dans le navigateur avec WebGPU.

| Fonction du système | Chemin 1 : Trillion3D, logique de jeu en WebAssembly | Chemin 2 : notre moteur avec WebGPU (P8b) |
|---------------------|------------------------------------------------------|-------------------------------------------|
| registre et commandes du jeu | réduits : `export-web.md` tient la table qui relie chaque commande exportable à son action dans Trillion3D ; une commande sans équivalent est listée avant l'export (T3D-8) | gardés : le registre tourne dans la page ; le canal est asynchrone, et toute attente devient nulle sur le fil principal (§3.18.8, T-WEB-7) |
| point d'entrée `link`, outil `t3dd`, MCP, UTCP | perdus : Trillion3D a son pont MCP et WebMCP ; l'export ne les remplace pas | pas de socket d'écoute ; MCP et UTCP par un pont de l'hôte sur le fil `t3dd.link.v1` (§3.18.8, P8b) |
| stockage et `persist` (T-WEB-5) | celui de Trillion3D, derrière `StorageBackend`, pour ce que le module de jeu lit ou écrit | `WebStorage`, OPFS et IndexedDB (§3.18.7) ; promesse de `persist` inchangée |
| scripts et journal | réduits : un script se rejoue sur le natif ; sa traduction vers le web n'est pas prévue | gardés |
| événements | perdus | gardés |
| actions de jeu estampillées (DEC-136) | réduites : le jeu exporté garde ses actions comme commandes ; l'estampille se réduit à ce que le moteur web sait porter (`export-web.md`) ; ni origine distante ni copie appariée | gardées ; ce que le multijoueur en fait est à `export-web-webgpu.md` |

## 9. Surface de commande
[09-01-p1-9-surface-de-commande.md](012-commandes-surface-de-commande.md)
### 9.1 Commandes de ce design
[09-01-p1-9-surface-de-commande.md](012-commandes-surface-de-commande.md)
### 9.2 Commandes que d'autres designs déclarent avec ce mécanisme
[09-01-p1-9-surface-de-commande.md](012-commandes-surface-de-commande.md)
### 9.3 Grammaire des noms (pour tous les designs)
[09-01-p1-9-surface-de-commande.md](012-commandes-surface-de-commande.md)
### 9.4 Réglages
[09-01-p1-9-surface-de-commande.md](012-commandes-surface-de-commande.md)
### Dans l'éditeur
[09-01-p1-9-surface-de-commande.md](012-commandes-surface-de-commande.md)
## 10. Stack et dépendances

Le poids de chaque dépendance et ce qu'il faudra ajouter pour les besoins à venir
(DEC-102) : §3.1.1.

Résolution faite le 2026-11-17 hors du dépôt (projet d'essai), avec les options
ci-dessous : 101 paquets en dépendances normales, 154 avec les dépendances de test ;
`cargo deny` 0.21.0 avec le `deny.toml` du dépôt : `bans ok, licenses ok, sources ok`
(un avertissement : deux versions de `syn`). Licences tirées : MIT, Apache-2.0,
Apache-2.0 WITH LLVM-exception, Unicode-3.0, Zlib, et des licences au choix dont une
branche est admise (`memchr` : Unlicense OR MIT ; `r-efi` : MIT OR Apache-2.0 OR
LGPL-2.1-or-later, déjà cité par `deny.toml`).

| Dépendance | Version | Options activées | Licence | Licences tirées par sa chaîne | Verdict | Utilisée par |
|------------|---------|------------------|---------|-------------------------------|---------|--------------|
| `serde` | 1.0.229 | sans `derive` dans `t3dd_command` : ses traits seulement, pour le `DeserializeSeed` et le `Serialize` réfléchis (§3.3.1) | MIT OR Apache-2.0 | toutes dans la liste blanche | admise | `t3dd_command` ; l'outil `t3dd` (ses propres messages) |
| `serde_json` | 1.0.154 | `preserve_order` | MIT OR Apache-2.0 | idem | admise | idem |
| `tokio` | 1.54.1 | sans défaut ; `rt`, `net`, `io-util`, `time`, `sync` ; `io-std` dans l'outil seulement | MIT | idem | admise | outil `t3dd` ; jamais dans `t3dd_link` : la forme C n'est pas retenue (§3.1.1) |
| `mio` | 1.2.5 | sans défaut ; `os-poll`, `net`, `os-ext` | MIT | `libc` : MIT OR Apache-2.0 ; `cargo deny` : ok | admise | `t3dd_link` : la forme B est retenue (§3.1.1, mesure des bancs préparatoires) |
| `nix` | 0.32.0 (2026-11-17) | sans défaut ; `socket`, `user` | MIT | `bitflags`, `cfg-if`, `cfg_aliases` 0.2.2, `libc`, `memoffset` : MIT ou MIT OR Apache-2.0 ; `cargo deny` : ok | admise | `t3dd_link` (forme B retenue) : identité du pair sous macOS et Linux |
| `rmcp` | **`=3.11.0`** (2026-11-17, épinglée exactement, seconde passe, T-PIL-4) | sans défaut (le défaut prend `macros`, donc `rmcp-macros`, inutile ici) ; `server`, `transport-io`, `transport-streamable-http-server` | Apache-2.0 | chaîne relue sur crates.io le 2026-11-18 avec ces options : toujours `serde`, `serde_json`, `tokio`, `tokio-util`, `futures`, `indexmap`, `chrono`, `sha2`, `thiserror`, `tracing`, `percent-encoding`, `pin-project-lite`, `unicode-normalization` ((MIT OR Apache-2.0) AND Unicode-3.0), `unicode-general-category` (Apache-2.0), `libc` (Unix) ; par `server` : `schemars`, `pastey`, `uuid` ; par l'option HTTP : `rand`, `http`, `http-body`, `http-body-util`, `bytes`, `sse-stream`, `tokio-stream`, `tower-service`, `base64`, `async-trait` ; licences MIT, Apache-2.0, MIT OR Apache-2.0, Unicode-3.0 : liste blanche ; `reqwest`, `oauth2`, `jsonwebtoken` et `windows-sys` ne viennent que par des options non prises | admise ; `cargo deny` au lot le confirme | `t3dd_mcp` |
| `uds_windows` | 1.2.1 (2026-03-14) ; **cible Windows seulement** (`[target.'cfg(windows)'.dependencies]`, seconde passe, T-PIL-9) | aucune (la crate n'a pas d'option) | MIT | `memoffset` 0.9 (MIT) ; sous Windows, `tempfile` 3 (MIT OR Apache-2.0 ; sous Windows, `fastrand` Apache-2.0 OR MIT, `windows-sys`) et `windows-sys` 0.60 à 0.61 (MIT OR Apache-2.0 ; `windows-link`, MIT OR Apache-2.0) avec `Win32_Networking_WinSock`, `Win32_Foundation`, `Win32_System_Threading`, `Win32_System_IO` ; relue sur crates.io le 2026-11-18 ; son `unsafe` est interne à la dépendance, aucun chez nous (§3.9.1) | admise ; `cargo deny` au lot le confirme | `t3dd_link` sous Windows (prise AF_UNIX, TCP en repli ; d'ici la réponse du mainteneur, le repli TCP sert seul, amendement [`042-les-arrets-de-l-auteur-de-commandes-l3`](amendements/042-les-arrets-de-l-auteur-de-commandes-l3.md) point 12) |
| `socket2` | 0.6.5 ; **cible Windows seulement** (`[target.'cfg(windows)'.dependencies]`, amendement [`042-les-arrets-de-l-auteur-de-commandes-l3`](amendements/042-les-arrets-de-l-auteur-de-commandes-l3.md) point 18) | aucune (sa seule option, `all`, n'est pas prise) | MIT OR Apache-2.0 | sous Windows, `windows-sys` 0.61.2 (MIT OR Apache-2.0), déjà dans l'arbre ; aucun paquet neuf ; `cargo deny` : ok | admise | `t3dd_link` sous Windows : la taille des tampons d'une connexion (`SockRef::from(&mio::net::TcpStream)`, `set_send_buffer_size`, `set_recv_buffer_size`) |
| `sysctl` | 0.7.1 (clé existante, retenue par `core.md` §10) ; **systèmes d'Apple que la crate porte seulement** (macOS, iOS, tvOS, visionOS ; amendement [`042-les-arrets-de-l-auteur-de-commandes-l3`](amendements/042-les-arrets-de-l-auteur-de-commandes-l3.md) point 7 ; la lecture de la clé hors de macOS est `[à vérifier : iOS]`) | défaut | MIT | contrôlée par `core.md` ; déjà dans l'arbre par `t3dd_alloc` et `t3dd_topology` ; aucun paquet neuf | admise | `t3dd_link` sous les systèmes d'Apple : le plafond des tampons d'une prise (`kern.ipc.maxsockbuf`), lu une fois à l'ouverture |
| `clap_complete` | **`=4.6.12`** (2026-11-16, épinglée exactement : l'option est instable, seconde passe, T-PIL-7) | sans défaut ; **`unstable-dynamic`** (la complétion qui lit le catalogue à la frappe) | MIT OR Apache-2.0 | `clap` (déjà là, plus son option `unstable-ext`) ; par `unstable-dynamic` : `clap_lex` 1 (MIT OR Apache-2.0), `shlex` 2 (MIT OR Apache-2.0), `is_executable` 1 (MIT OR Apache-2.0) ; `completest` et `completest-pty` ne viennent que par `unstable-shell-tests`, non prise ; relue sur crates.io le 2026-11-18 | admise ; `cargo deny` au lot le confirme ; une montée de version se fait par amendement (option instable) | `t3dd_cli` (`cli.get_completions`, §3.12.1) |
| `hyper` | 1.12.0 | sans défaut ; `server`, `http1` | MIT | idem | admise | `t3dd_cli` (serveur HTTP de l'outil) |
| `hyper-util` | 0.1.21 | sans défaut ; `tokio`, `server`, `http1` | MIT | idem | admise | idem |
| `clap` | 4.6.8 | sans défaut ; `std`, `help`, `usage`, `error-context`, `suggestions` (construction dynamique, pas de `derive`) | MIT OR Apache-2.0 | idem | admise | `t3dd_cli` |
| `getrandom` | 0.4.3 (déjà dans l'arbre par `uuid` ; clé déclarée une seule fois dans `[workspace.dependencies]`, par la section « Foundation » de `core.md`, et reprise ici par `workspace = true`) | défaut | MIT OR Apache-2.0 | idem | admise | `t3dd_link` (jeton) |
| `jsonschema` | 0.61.2 | **sans défaut** (les options par défaut tirent la résolution HTTP et `rustls`) | MIT | idem | admise, **dépendance de test seulement** | tests de `t3dd_command`, `t3dd_mcp`, `t3dd_utcp` |
| `schemars` | 1.2.3 | — | MIT | — | **non utilisée par nos crates** (écart, ci-dessous) ; présente par `rmcp` | — |

*[Note d'un amendement brouillon, le tableau validé ci-dessus inchangé : `commandes.md` amendement [`082-la-source-locale-telle-que-son-lot-l-ecrit`](amendements/082-la-source-locale-telle-que-son-lot-l-ecrit.md) (brouillon, à valider), points 1 et 16 : **`arc-swap`** (version et options du workspace, MIT OR Apache-2.0, déjà dans l'arbre par `t3dd_editor`, `t3dd_frame` et `t3dd_gpu_metal`) entre aussi dans les dépendances de **`t3dd_command`**, pour les files et le réveil d'une place de source locale, lus sur le chemin de chaque réponse locale, refaits seulement à une ouverture.]*

**Écart à la stack : `schemars` non retenue pour nos crates.** La stack la propose « à
confirmer » (`04-stack-imposee.md`). Raisons : une seule réflexion du moteur décrit les
types pour la scène, l'éditeur, les réglages et les commandes (D5, `AUT-F23`) ; une seule
dérivation par type au lieu de deux ; les bornes et unités ont une source. Chiffres, **mesurés**
par `prep-commandes-compilation` (règle (a), lue avec DEC-130, sans seuil relatif) : sur une crate
de 50 types, `schemars` ajoute 3,33 s au build à froid et 35 % au build incrémental, **au-delà du
bruit** (§3.3.1) : l'écart est justifié aussi par la compilation, pas seulement par l'unicité de
la réflexion.

**Confirmé** : `rmcp` (SDK officiel Rust, Tier 1, conformité `2026-07-28` et `2025-11-25`),
`clap` 4. **Exécuteur amené par `rmcp`** : `tokio`. Dans l'outil `t3dd`, `tokio` tourne en
`current_thread` sur le thread principal, plus au plus deux threads de blocage pour
l'entrée et la sortie standard (`rmcp` lit l'entrée standard par `tokio`, qui la lit par un
thread de blocage **sur tous les systèmes** : documentation de `tokio::io::Stdin`, source de
`tokio` 1.54.1 lu le 2026-11-17 ; `max_blocking_threads` = `mcp.concurrent_calls` plus les
fils que l'exécuteur tient lui-même, `FIXED_BLOCKING_THREADS`, amendement 30 point 10). C'est un
outil, pas le moteur : la règle « pas de thread
hors de l'ordonnanceur » ne s'y applique pas. **Dans l'hôte, aucun exécuteur asynchrone
n'est acquis** : la forme du point d'entrée se tranche par la mesure (§3.1.1), la
bibliothèque standard seule en premier ; `rmcp`, `hyper` et `clap` n'y sont jamais liés.

**Pas de crate UTCP** (DEC-061) : `rs-utcp` 0.3.2 tire une dépendance sous MPL-2.0 ; la
bibliothèque de référence Python est elle aussi sous MPL-2.0 ; la documentation de l'API
de la spécification aussi (le reste de la spécification est sous Apache-2.0). Rien de
cela n'entre dans le dépôt : le manuel est généré par notre code, et notre schéma du
manuel est écrit de notre main à partir des pages de la spécification. **Deux dépendances de `t3dd_link` par système** (amendement [`042-les-arrets-de-l-auteur-de-commandes-l3`](amendements/042-les-arrets-de-l-auteur-de-commandes-l3.md) points 7 et 18) : `sysctl` 0.7.1 (clé existante, MIT, sans option, déjà dans l'arbre par `t3dd_alloc` et `t3dd_topology`), sous macOS, iOS, tvOS et visionOS, pour lire `kern.ipc.maxsockbuf` ; `socket2` 0.6.5 (MIT OR Apache-2.0, sans option, déjà dans `Cargo.lock`, chaîne `windows-sys` 0.61), sous Windows seulement, pour poser la taille des tampons. Aucune n'ajoute de paquet ; `cargo deny` au lot le confirme.

### Frontières non Rust

Aucune. Tout tient en Rust sûr. Les appels au système passent par des bibliothèques à
interface sûre : la socket locale par la bibliothèque standard (ou `mio`, ou `tokio`,
selon §3.1.1), l'identifiant du pair par `nix` (`getpeereid`, `SO_PEERCRED`), le
réveil par `mio::Waker` (forme B retenue ; son chemin lu par le banc : un `kevent` avec
`EVFILT_USER` sous macOS, sans verrou dans `mio`, §3.1.1), le hasard par `getrandom`, la qualité de service du thread par l'interface que fournira
`ordonnanceur.md`. Les bibliothèques tierces qui contiennent du `unsafe` : `tokio`,
`hyper`, `mio`, `nix` (largement éprouvées, sous audit et fuzzing continus de l'écosystème),
`serde_json` (éprouvée), `rmcp` (une occurrence relevée dans son source ; SDK officiel,
suites de conformité en CI), `getrandom` (éprouvée, interface sûre). Un tube nommé réservé
à l'utilisateur sous Windows aurait demandé un appel non sûr ; il est écarté (§3.9.1).

## 11. Alternatives rejetées

| Alternative | Pourquoi elle était envisageable | Pourquoi elle est rejetée |
|-------------|----------------------------------|---------------------------|
| Une estampille écrite par l'appelant (le client dit pour qui il joue) (DEC-136) | rien à tenir côté porte | un client pourrait jouer pour un autre : le joueur se lit de la liaison de la source, posée par la porte (§3.16) |
| Le numéro d'une source locale posé au nœud 1 plutôt qu'à l'acceptation | une écriture de moins sur le thread de la source | l'ordre de deux actions d'une même source dans un pas dépendrait du tri, et une copie appariée réécrirait ses numéros : la clé `(source, seq)` doit être la même de bout en bout |
| Le doublon cherché sur `(player, seq)`, `seq` compté par la porte pour chaque source | une clé de moins | deux sources liées au même joueur (l'interface et un agent) se perdraient leurs actions ; la clé est `(player, source, seq)`, et une source locale, qui ne renvoie jamais, n'est pas contrôlée |
| Une seconde entrée pour le réseau, à côté de la porte | plus courte | deux chemins de contrôle qui divergeraient (D12) ; l'origine `network` passe par `Registry::call` et toutes ses étapes ; seule la copie appariée, intérieure au processus, prend un raccourci |
| Des contrôles de doublon et de quota à l'acceptation, sur le thread de l'appelant | plus tôt | plusieurs threads écriraient les mêmes compteurs d'un joueur ; au nœud 1, un seul écrivain, et l'ordre est celui des estampilles, le même partout |
| MCP et HTTP dans l'hôte (un seul processus) | un saut de moins | `rmcp`, `hyper` et leurs threads dans chaque hôte, jeu livré compris ; un défaut d'un protocole public touche la frame ; poids et surface d'attaque ; le saut ajouté est petit, **mesuré** : 10 µs au p99 à 256 octets et 213 µs à 64 Kio avec la forme B retenue (`prep-commandes-socket` (c), limites 200 µs et 2 ms) |
| `schemars` pour les schémas | imposée « à confirmer » ; mature | seconde dérivation par type, à côté de la réflexion du moteur ; bornes et unités en double (§10) |
| Collecte automatique des commandes par sections de l'éditeur de liens ou code avant `main` (`inventory`, `linkme`) | aucune liste à tenir | ordre d'inscription non déterministe ou propre à la plateforme ; code avant `main` ; une commande d'un module absent pourrait réapparaître ; l'inscription explicite par module suit DEC-101 |
| Une commande par réglage | chaque réglage serait un outil MCP | des milliers d'outils (la spec en compte environ 11 000 côté de l'app de référence) ; commandes génériques `setting.*` à schéma par réglage |
| Exposer tout le catalogue en outils MCP par défaut | natif pour les clients | le contexte d'un agent sature (Trillion3D : 630 Ko) ; `all` reste un réglage |
| `tokio` d'office dans l'hôte (le premier brouillon) | un seul thread pour toutes les connexions ; même code que l'outil | `tokio` et `mio` liés dans chaque jeu qui prend `link`, pris par défaut, alors que l'hôte ne sert que quelques connexions d'un seul format ; gardé comme forme C ; non retenu : la plus lourde des trois mesurées (+101 008 octets, §3.1.1) |
| La bibliothèque standard seule (forme A), recommandée avant la mesure | aucune bibliothèque d'exécution dans le jeu | plus lourde que B à la mesure (+67 808 octets contre +17 472), et sa queue fait manquer le relais (+560 µs au p99 pour 200 µs, §3.1.1) ; `mio` (forme B) est retenue |
| Un thread par connexion pour écrire (forme A) | aucun écrivain partagé | un thread de plus par connexion pour rien : un seul écrivain, avec un délai d'écriture borné (`link.write_timeout_ms`), sert toutes les connexions, et un client lent est coupé au lieu de bloquer les autres |
| Une attente longue (`job.wait`, `event.read`) qui bloque le thread qui la reçoit | simple | retient toute la connexion de l'outil `t3dd`, qui porte plusieurs agents ; demandes en attente à la place (§5) |
| Écrire les arguments relevés à la frontière | un seul écrivain du relevé | taille variable et allocation sur la frame ; ils sont écrits par le thread qui les a lus (§3.8.3) |
| Attendre une place quand la file de sortie est pleine, ou jeter l'enveloppe | rien à garder | la frame n'attend jamais, et un appel accepté a toujours sa réponse ; table d'attente par piste et pression remontée (§5) |
| Vider vraiment l'historique (`history.clear` en `destroy`) | libère la mémoire tout de suite | une perte sans retour pour une commande de confort ; la réserve part d'elle-même sous la borne d'octets (§3.8.2) |
| Contrôler les portées en refusant toute classe sous confirmation | une règle de moins | la confirmation ne serait jamais atteinte : une destruction par MCP rendrait toujours `permission_denied` (§3.9.2) |
| Réveil par `tokio::sync::Notify` ou un canal de `tokio` depuis la frame | une ligne de code | verrou interne ou allocation possible sur le chemin de la frame |
| Sonder la file de sortie à cadence fixe | aucun réveil à faire | coût au repos et latence ajoutée ; contraire à D16 |
| Fusionner les pas d'annulation par identifiant de contenu | regroupe les glissers sans geste | fond deux appels d'agent en un pas (étude §4.6) |
| Un langage de script (boucles, conditions) | scripts plus puissants | un interpréteur (D9) ; les lots avec références couvrent le besoin d'un agent |
| Essai à blanc par copie complète du monde | universel sans travail par commande | coût proportionnel au monde ; le plan par commande est imposé par la macro |
| Codes d'erreur numériques | compacts | illisibles pour un agent, collisions entre domaines ; chaînes préfixées par domaine |
| Socket TCP de boucle locale pour l'hôte sous macOS et Linux | identique sur les trois systèmes | toute application locale l'atteint, navigateur compris ; la socket de domaine Unix, dans un dossier en 0700, n'est atteinte que par l'utilisateur (la protection vient du dossier, §3.9.1). Gardée sous Windows, pour les trois formes, avec le jeton |
| Tube nommé sous Windows | une connexion locale propre au système | sa sécurité par défaut donne la lecture à Everyone ; le réserver à l'utilisateur demande un appel non sûr (§3.9.1, DEC-083) |
| `persist.sync = once` : un `fsync` simple par fichier, puis une seule vidange du disque par lot | six fois plus rapide que `full` pour 16 fichiers de 1 Mio (12,1 contre 77,2 ms, `prep-scene-formats`) | `full` tient déjà son seuil (règle 6) ; sur une plateforme Apple, la bibliothèque standard n'offre pas de `fsync` simple, et il faudrait `rustix`, une dépendance de plus pour un gain dont le défaut n'a pas besoin. Repris par amendement si un usage mesuré le demande |
| Garder `xtask` sans dépendance, avec un catalogue écrit à la main | aucune dépendance | une surface écrite à la main (PIL-2) ; DEC-100 veut le banc porté avec le registre |
| Gabarit UTCP de type `mcp` (le client UTCP passe par notre serveur MCP) | un seul serveur | contraire au principe d'UTCP (appel direct) ; garde les gabarits `cli` et `http` |

## 12. Plan de tests et de mesures
[12-01-12-plan-de-tests-et-de-mesures.md](017-commandes-plan-de-tests-et-de-mesures.md)
### Tests de la troisième passe
[12-01-12-plan-de-tests-et-de-mesures.md](017-commandes-plan-de-tests-et-de-mesures.md)
### Questions ouvertes des fiches de bancs : réponses (seconde passe)
[12-01-12-plan-de-tests-et-de-mesures.md](017-commandes-plan-de-tests-et-de-mesures.md)
## 13. Écarts, risques, questions ouvertes
[13-01-p1-13-ecarts-risques-questions-ouvertes.md](018-commandes-ecarts-risques-questions-ouvertes.md)
### Préparation à la validation (DEC-223, 2026-11-19) : ce qui a changé, et où
[13-01-p1-13-ecarts-risques-questions-ouvertes.md](018-commandes-ecarts-risques-questions-ouvertes.md)
### Passe de cohérence (2026-11-19) : ce qui a changé, et où
[13-01-p1-13-ecarts-risques-questions-ouvertes.md](018-commandes-ecarts-risques-questions-ouvertes.md)
### Troisième passe d'amendement (2026-11-18) : ce qui a changé, où, et ce qui le tient
[13-01-p1-13-ecarts-risques-questions-ouvertes.md](018-commandes-ecarts-risques-questions-ouvertes.md)
### Seconde passe d'amendement (2026-11-18) : ce qui a changé, où, et ce qui le tient
[13-01-p1-13-ecarts-risques-questions-ouvertes.md](018-commandes-ecarts-risques-questions-ouvertes.md)
### Multijoueur par défaut (DEC-136, 2026-11-18) : ce qui a changé, et où
[13-01-p1-13-ecarts-risques-questions-ouvertes.md](018-commandes-ecarts-risques-questions-ouvertes.md)
### Réponses du mainteneur (2026-11-17) : ce qui a changé, et où
[13-01-p1-13-ecarts-risques-questions-ouvertes.md](018-commandes-ecarts-risques-questions-ouvertes.md)
### Écarts
[13-01-p1-13-ecarts-risques-questions-ouvertes.md](018-commandes-ecarts-risques-questions-ouvertes.md)
### Risques
[13-01-p1-13-ecarts-risques-questions-ouvertes.md](018-commandes-ecarts-risques-questions-ouvertes.md)
### Seconde lecture de conformité (`1b13345`)
[13-01-p1-13-ecarts-risques-questions-ouvertes.md](018-commandes-ecarts-risques-questions-ouvertes.md)
### Modèle de menace
[13-01-p1-13-ecarts-risques-questions-ouvertes.md](018-commandes-ecarts-risques-questions-ouvertes.md)
### Accord avec `core.md`
[13-01-p1-13-ecarts-risques-questions-ouvertes.md](018-commandes-ecarts-risques-questions-ouvertes.md)
### Réponses aux « Attendu de `commandes.md` » des autres designs
[13-01-p1-13-ecarts-risques-questions-ouvertes.md](018-commandes-ecarts-risques-questions-ouvertes.md)
### Ce qui reste `[à accorder]`, et ce que chacun attend
[13-01-p1-13-ecarts-risques-questions-ouvertes.md](018-commandes-ecarts-risques-questions-ouvertes.md)
### Demandes aux autres designs, à la suite de cette passe
[13-01-p1-13-ecarts-risques-questions-ouvertes.md](018-commandes-ecarts-risques-questions-ouvertes.md)
### À trancher par la mesure (DEC-223, 2026-11-19)
[13-01-p1-13-ecarts-risques-questions-ouvertes.md](018-commandes-ecarts-risques-questions-ouvertes.md)
### Questions pour le mainteneur
[13-01-p1-13-ecarts-risques-questions-ouvertes.md](018-commandes-ecarts-risques-questions-ouvertes.md)
### Ce qui n'a pas pu être vérifié
[13-01-p1-13-ecarts-risques-questions-ouvertes.md](018-commandes-ecarts-risques-questions-ouvertes.md)
## 14. Découpage en lots
[14-01-14-decoupage-en-lots.md](021-commandes-decoupage-en-lots.md)
## 15. Précisions apportées par les lots

Les précisions sont rangées en sections amendement [`001-l-accord-avec-core-md-sur-engineerror`](amendements/001-l-accord-avec-core-md-sur-engineerror.md) à amendement [`114-ce-que-la-boucle-de-frame-lit-du-socle-arguments-d-attente`](amendements/114-ce-que-la-boucle-de-frame-lit-du-socle-arguments-d-attente.md), une par ancien amendement, dans l'ordre où elles ont été écrites. Là où une section dit autre chose qu'une section plus ancienne ou que les §1 à §14, la plus récente fait foi. L'index dit en une ligne ce que porte chaque fichier :

| Fichier | Sections | Lignes |
|---|---|---|

## 16. Validation

> Réservé au mainteneur. Un agent ne remplit jamais ce bloc.

- Statut : VALIDÉ
- Date : 2026-11-19
- Décision et remarques : validé par le mainteneur, questionnaire du 2026-11-19 (DEC-225) ; lignes écrites à sa demande par l'agent qui conduit. Les points « à trancher par la mesure » gardent leur défaut jusqu'à leur mesure (DEC-223).

Précisions écrites par les lots (amendement [`001-l-accord-avec-core-md-sur-engineerror`](amendements/001-l-accord-avec-core-md-sur-engineerror.md) à amendement [`114-ce-que-la-boucle-de-frame-lit-du-socle-arguments-d-attente`](amendements/114-ce-que-la-boucle-de-frame-lit-du-socle-arguments-d-attente.md)). Une ligne par validation, recopiée de l'en-tête de l'ancien texte ; « ancien amendement » donne la correspondance avec les anciens renvois.

- 2026-11-19 : amendement [`001-l-accord-avec-core-md-sur-engineerror`](amendements/001-l-accord-avec-core-md-sur-engineerror.md) (ancien amendement 2) : validé par DEC-227.
- 2026-11-20 : amendement [`002-les-macros-de-t3dd-command-macros-reexportees-par-t3dd`](amendements/002-les-macros-de-t3dd-command-macros-reexportees-par-t3dd.md) (ancien amendement 3) : validé par DEC-233.
- 2026-11-23 : amendement [`003-ce-que-commandes-l1-a-precise`](amendements/003-ce-que-commandes-l1-a-precise.md) (ancien amendement 4) : validé par DEC-233.
- 2026-11-23 : amendement [`004-ce-que-la-fin-de-commandes-l1-a-trouve`](amendements/004-ce-que-la-fin-de-commandes-l1-a-trouve.md) (ancien amendement 5) : validé par DEC-233.
- 2026-11-23 : amendement [`005-la-relecture-de-commandes-l1-premier-tour`](amendements/005-la-relecture-de-commandes-l1-premier-tour.md) (ancien amendement 6) : validé par DEC-233.
- 2026-11-23 : amendement [`006-les-corrections-du-premier-tour-de-commandes-l1`](amendements/006-les-corrections-du-premier-tour-de-commandes-l1.md) (ancien amendement 7) : validé par DEC-233.
- 2026-11-23 : amendement [`007-la-relecture-de-commandes-l1-deuxieme-tour`](amendements/007-la-relecture-de-commandes-l1-deuxieme-tour.md) (ancien amendement 8) : validé par DEC-233.
- 2026-11-23 : amendement [`008-les-corrections-du-deuxieme-tour-de-commandes-l1`](amendements/008-les-corrections-du-deuxieme-tour-de-commandes-l1.md) (ancien amendement 9) : validé par DEC-233.
- 2026-11-23 : amendement [`009-la-relecture-de-commandes-l1-troisieme-tour`](amendements/009-la-relecture-de-commandes-l1-troisieme-tour.md) (ancien amendement 10) : validé par DEC-233.
- 2026-11-23 : amendement [`010-les-corrections-du-troisieme-tour-de-commandes-l1`](amendements/010-les-corrections-du-troisieme-tour-de-commandes-l1.md) (ancien amendement 11) : validé par DEC-233.
- 2026-11-23 : amendement [`011-la-conformite-de-commandes-l1`](amendements/011-la-conformite-de-commandes-l1.md) (ancien amendement 12) : validé par DEC-233.
- 2026-11-23 : amendement [`012-la-vie-d-un-point-de-reprise-ecrite-une-fois`](amendements/012-la-vie-d-un-point-de-reprise-ecrite-une-fois.md) (ancien amendement 13) : validé par DEC-233.
- 2026-11-23 : amendement [`013-les-points-de-reprise-appartiennent-a-un-processus`](amendements/013-les-points-de-reprise-appartiennent-a-un-processus.md) (ancien amendement 14) : validé par DEC-233.
- 2026-11-23 : amendement [`014-le-cinquieme-passage-de-conformite-de-commandes-l1-le-verrou`](amendements/014-le-cinquieme-passage-de-conformite-de-commandes-l1-le-verrou.md) (ancien amendement 15) : validé par DEC-233.
- 2026-11-23 : amendement [`015-le-sixieme-passage-de-conformite-de-commandes-l1`](amendements/015-le-sixieme-passage-de-conformite-de-commandes-l1.md) (ancien amendement 16) : validé par DEC-233.
- 2026-11-23 : amendement [`016-le-septieme-passage-de-conformite-de-commandes-l1`](amendements/016-le-septieme-passage-de-conformite-de-commandes-l1.md) (ancien amendement 17) : validé par DEC-233.
- 2026-11-23 : amendement [`017-les-corrections-du-septieme-passage-de-conformite`](amendements/017-les-corrections-du-septieme-passage-de-conformite.md) (ancien amendement 18) : validé par DEC-233.
- 2026-11-23 : amendement [`018-le-huitieme-passage-de-conformite-de-commandes-l1`](amendements/018-le-huitieme-passage-de-conformite-de-commandes-l1.md) (ancien amendement 19) : validé par DEC-233.
- 2026-11-24 : amendement [`019-l-ecriture-de-commandes-l2-les-macros`](amendements/019-l-ecriture-de-commandes-l2-les-macros.md) (ancien amendement 20) : validé par DEC-233.
- 2026-11-24 : amendement [`020-la-relecture-de-commandes-l2-premier-tour`](amendements/020-la-relecture-de-commandes-l2-premier-tour.md) (ancien amendement 21) : validé par DEC-233.
- 2026-11-24 : amendement [`021-la-relecture-de-commandes-l2-second-tour`](amendements/021-la-relecture-de-commandes-l2-second-tour.md) (ancien amendement 22) : validé par DEC-233.
- 2026-11-24 : amendement [`022-la-conformite-de-commandes-l2`](amendements/022-la-conformite-de-commandes-l2.md) (ancien amendement 23) : validé par DEC-233.
- 2026-11-24 : amendement [`023-l-ecriture-de-commandes-l5-utcp`](amendements/023-l-ecriture-de-commandes-l5-utcp.md) (ancien amendement 24) : validé par DEC-233.
- 2026-11-24 : amendement [`024-les-commandes-globales-d-un-module-servies-avec-son-etat`](amendements/024-les-commandes-globales-d-un-module-servies-avec-son-etat.md) (ancien amendement 25) : validé par DEC-233.
- 2026-11-24 : amendement [`025-l-ecriture-de-commandes-l4-la-surface-mcp`](amendements/025-l-ecriture-de-commandes-l4-la-surface-mcp.md) (ancien amendement 26) : validé par DEC-233.
- 2026-11-24 : amendement [`026-ce-que-la-fin-de-commandes-l4-a-laisse-ouvert`](amendements/026-ce-que-la-fin-de-commandes-l4-a-laisse-ouvert.md) (ancien amendement 27) : validé par DEC-233.
- 2026-11-24 : amendement [`027-la-relecture-complete-de-commandes-l4`](amendements/027-la-relecture-complete-de-commandes-l4.md) (ancien amendement 28) : validé par DEC-233.
- 2026-11-25 : amendement [`028-l-ecriture-de-commandes-l10`](amendements/028-l-ecriture-de-commandes-l10.md) (ancien amendement 29) : validé par DEC-233.
- 2026-11-25 : amendement [`029-le-second-tour-de-relecture-de-commandes-l4`](amendements/029-le-second-tour-de-relecture-de-commandes-l4.md) (ancien amendement 30) : validé par DEC-233.
- 2026-11-25 : amendement [`030-la-relecture-complete-de-commandes-l10`](amendements/030-la-relecture-complete-de-commandes-l10.md) (ancien amendement 31) : validé par DEC-233.
- 2026-11-26 : amendement [`031-l-audit-tout-est-reglable-du-groupe-des-commandes`](amendements/031-l-audit-tout-est-reglable-du-groupe-des-commandes.md) (ancien amendement 32) : validé par DEC-233 et DEC-236.
- 2026-11-26 : amendement [`032-un-hote-qui-sert-mcp-sur-son-entree-et-sa-sortie-standard`](amendements/032-un-hote-qui-sert-mcp-sur-son-entree-et-sa-sortie-standard.md) (ancien amendement 33) : validé par DEC-233 et DEC-237.
- 2026-11-27 : amendement [`033-la-frontiere-vue-par-la-boucle-frame-l3-commandes-l12`](amendements/033-la-frontiere-vue-par-la-boucle-frame-l3-commandes-l12.md) (ancien amendement 34) : validé par DEC-233.
- 2026-11-27 : amendement [`034-la-conformite-courte-de-core-l7a-trois-trous-du-premier-hote`](amendements/034-la-conformite-courte-de-core-l7a-trois-trous-du-premier-hote.md) (ancien amendement 35) : validé par DEC-233.
- 2026-11-27 : amendement [`035-un-agent-qui-observe-s-abonne-aux-evenements`](amendements/035-un-agent-qui-observe-s-abonne-aux-evenements.md) (ancien amendement 36) : validé par DEC-244.
- 2026-11-27 : amendement [`036-la-conformite-courte-de-commandes-l4c-ce-que-voit-un-agent`](amendements/036-la-conformite-courte-de-commandes-l4c-ce-que-voit-un-agent.md) (ancien amendement 37) : validé par DEC-233.
- 2026-11-29 : amendement [`037-ce-que-la-boucle-du-jeu-demande-au-registre-etat`](amendements/037-ce-que-la-boucle-du-jeu-demande-au-registre-etat.md) (ancien amendement 38) : validé par DEC-233.
- 2026-11-29 : amendement [`038-les-arrets-de-l-auteur-de-core-l6-la-portee-admin`](amendements/038-les-arrets-de-l-auteur-de-core-l6-la-portee-admin.md) (ancien amendement 39) : validé par DEC-233.
- 2026-11-29 : amendement [`039-la-conformite-de-la-demande-de-la-boucle-du-jeu-deux-places`](amendements/039-la-conformite-de-la-demande-de-la-boucle-du-jeu-deux-places.md) (ancien amendement 40) : validé par DEC-233.
- 2026-11-29 : amendement [`040-les-retouches-de-la-conformite-l-inscription-d-une-attente`](amendements/040-les-retouches-de-la-conformite-l-inscription-d-une-attente.md) (ancien amendement 41) : validé par DEC-233.
- 2026-11-29 : amendement [`041-la-reprise-de-l-hote-des-modules-les-modules-qui-exigent`](amendements/041-la-reprise-de-l-hote-des-modules-les-modules-qui-exigent.md) (ancien amendement 42) : validé par DEC-233.
- 2026-11-30 : amendement [`042-les-arrets-de-l-auteur-de-commandes-l3`](amendements/042-les-arrets-de-l-auteur-de-commandes-l3.md) (ancien amendement 43) : validé par DEC-233.
- 2026-11-30 : amendement [`043-ce-que-l-hote-des-modules-demande-au-registre`](amendements/043-ce-que-l-hote-des-modules-demande-au-registre.md) (ancien amendement 44) : validé par DEC-233 après sa conformité.
- 2026-12-05 : amendement [`044-le-conducteur-qui-tourne-a-vide-ou-ne-repond-plus-tant`](amendements/044-le-conducteur-qui-tourne-a-vide-ou-ne-repond-plus-tant.md) (ancien amendement 45) : validé par : DEC-233, par l'agent qui conduit, le 2026-12-05, avec les cinq autres amendements du défaut du service à vide, après trois lectures de leur conformité, les corrections de la troisième versées mot pour mot et relues par l'agent qui conduit.
- 2026-12-05 : amendement [`045-le-lot-service-sans-boucle-a-vide-et-ce-qu-il-ecrit`](amendements/045-le-lot-service-sans-boucle-a-vide-et-ce-qu-il-ecrit.md) (ancien amendement 46) : validé par : DEC-233, par l'agent qui conduit, le 2026-12-05, avec les trois autres amendements de la transcription du lot `service-sans-boucle-a-vide`, après deux lectures de leur conformité, les mineurs de la seconde versés mot pour mot et relus par l'agent qui conduit.
- 2026-12-05 : amendement [`046-la-reprise-du-constat-g-62-du-gardien`](amendements/046-la-reprise-du-constat-g-62-du-gardien.md) (ancien amendement 47) : validé par : DEC-233, par l'agent qui conduit, le 2026-12-05, après quatre lectures de sa conformité, les corrections de la quatrième versées et relues par l'agent qui conduit.
- 2026-12-06 : amendement [`047-ce-que-les-surfaces-mcp-utcp-et-openapi-relisaient-ecrit`](amendements/047-ce-que-les-surfaces-mcp-utcp-et-openapi-relisaient-ecrit.md) (ancien amendement 48) : validé par : DEC-233, par l'agent qui conduit, le 2026-12-06, à la fusion de `lot/P1-audit-commandes`, après sa conformité finale, `.claude/worktrees/comptes-rendus/conformite/audit-commandes-conformite-finale-2026-12-06.md`, M1.
- 2026-12-06 : amendement [`048-le-registre-lit-ses-echeances-sur-une-horloge-que-la-facade`](amendements/048-le-registre-lit-ses-echeances-sur-une-horloge-que-la-facade.md) (ancien amendement 49) : validé par : DEC-233, par l'agent qui conduit, le 2026-12-06, avec `core.md` amendement [`034-les-cinq-arrets-de-core-l7b-defaut-et-precision`](../001-socle-du-moteur-et-reglages/amendements/034-les-cinq-arrets-de-core-l7b-defaut-et-precision.md), `frame.md` amendement 32 et `commandes.md` amendement [`048-le-registre-lit-ses-echeances-sur-une-horloge-que-la-facade`](amendements/048-le-registre-lit-ses-echeances-sur-une-horloge-que-la-facade.md), après trois lectures de leur conformité, les écarts de la troisième versés et relus par l'agent qui conduit (le renommage de `engine.service_only.drain_retry_us` en `engine.post_retry_us` garde l'ancien nom lisible par `renamed_from`, essayé par la ligne de commande) ; se valide avec `core.md` amendement [`034-les-cinq-arrets-de-core-l7b-defaut-et-precision`](../001-socle-du-moteur-et-reglages/amendements/034-les-cinq-arrets-de-core-l7b-defaut-et-precision.md) et `frame.md` amendement 32.
- 2026-12-06 : amendement [`049-l-audit-du-code-de-t3dd-command-t3dd-mcp-et-des-aides`](amendements/049-l-audit-du-code-de-t3dd-command-t3dd-mcp-et-des-aides.md) (ancien amendement 50) : validé par : DEC-233, par l'agent qui conduit, le 2026-12-06, après trois lectures de conformité (`.claude/worktrees/comptes-rendus/conformite/audit-amendements-groupe-1-conformite-2026-12-06.md`, `…-groupe-1-conformite-2-…`, `…-groupe-2-conformite-…`, `audit-amendements-conformite-3-2026-12-06.md`), tout versé, la dernière reprise relue par lui (DEC-243).
- 2026-12-07 : amendement [`050-le-lot-de-service-le-portail-des-commandes-et-l-hote`](amendements/050-le-lot-de-service-le-portail-des-commandes-et-l-hote.md) (ancien amendement 51) : validé par : DEC-233, par l'agent qui conduit, le 2026-12-07, après la relecture complète des corrections, la conformité courte de la reprise (aucun écart grave ; ses quatre écarts corrigés à `25a1d3cb3`) et `tools/check.sh` complet passé.
- 2026-12-07 : amendement [`051-ce-que-le-code-du-lot-de-correction-de-l-audit-precise`](amendements/051-ce-que-le-code-du-lot-de-correction-de-l-audit-precise.md) (ancien amendement 52) : validé par : DEC-233, par l'agent qui conduit, le 2026-12-07, après trois tours de relecture complète et la conformité du lot (`.claude/worktrees/comptes-rendus/conformite/p1-audit-commandes-suite-conformite-2026-12-07.md` ; M1, F1, F3 versés, F2 suivi dans `docs/specs/A-FAIRE-DANS-L-ORDRE.md`).
- 2026-12-08 : amendement [`052-le-nom-du-module-link`](amendements/052-le-nom-du-module-link.md) (ancien amendement 55) : validé par : DEC-233, par l'agent qui conduit, le 2026-12-08, après trois tours de relecture complète (les dernières retouches lues par lui, DEC-243) et la conformité du lot (`.claude/worktrees/comptes-rendus/conformite/e2-reglages-suivis-conformite-2026-12-08.md`, tout versé à `5855f1c0a`).
- 2026-12-08 : amendement [`053-les-aides-d-essai-des-commandes-ecrites-une-fois`](amendements/053-les-aides-d-essai-des-commandes-ecrites-une-fois.md) (ancien amendement 56) : validé par l'agent qui conduit le 2026-12-08 (DEC-233), après la relecture complète des tours 13 et suivants, la conformité de la branche et `tools/check.sh`.
- 2026-12-08 : amendement [`054-le-coureur-des-travaux-des-essais-et-les-leviers`](amendements/054-le-coureur-des-travaux-des-essais-et-les-leviers.md) (ancien amendement 57) : validé par : DEC-233, par l'agent qui conduit, le 2026-12-08, après deux tours de relecture complète (les dernières retouches lues par lui, DEC-243), la conformité du lot et `tools/check.sh`.
- 2026-12-08 : amendement [`055-un-appel-qui-attend-lu-une-fois-par-les-essais`](amendements/055-un-appel-qui-attend-lu-une-fois-par-les-essais.md) (ancien amendement 58) : validé par l'agent qui conduit le 2026-12-08 (DEC-233), après la relecture complète de la branche, sa conformité et `tools/check.sh`.
- 2026-12-08 : amendement [`056-l-hote-qui-sert-mcp-lui-meme-garde-ses-cles-de-requete`](amendements/056-l-hote-qui-sert-mcp-lui-meme-garde-ses-cles-de-requete.md) (ancien amendement 59) : validé par l'agent qui conduit le 2026-12-08 (DEC-233), après la relecture de conformité et ses quatre retouches.
- 2026-12-08 : amendement [`057-la-fin-d-un-appel-par-un-evenement-telle-que-commandes-l15`](amendements/057-la-fin-d-un-appel-par-un-evenement-telle-que-commandes-l15.md) (ancien amendement 60) : validé par l'agent qui conduit le 2026-12-08 (DEC-233), après la relecture complète et la conformité finale.
- 2026-12-08 : amendement [`058-les-evenements-entendus-par-rang-de-sujet-lus-une-fois`](amendements/058-les-evenements-entendus-par-rang-de-sujet-lus-une-fois.md) (ancien amendement 61) : validé par le mainteneur le 2026-12-08, par questionnaire, la session des doublons menant désormais ses lots seule.
- 2026-12-09 : amendement [`059-les-refus-des-cles-de-requete-ecrits-une-fois-et-le-lien`](amendements/059-les-refus-des-cles-de-requete-ecrits-une-fois-et-le-lien.md) (ancien amendement 62) : validé par l'agent qui conduit le 2026-12-09 (DEC-233), après la relecture complète en trois tours, la relecture de conformité et ses retouches (`3b11ce21e`).
- 2026-12-08 : amendement [`060-les-aides-d-essai-des-commandes-ecrites-une-fois`](amendements/060-les-aides-d-essai-des-commandes-ecrites-une-fois.md) (ancien amendement 63) : validé par le mainteneur le 2026-12-08, par questionnaire ; retire une promesse du amendement [`058-les-evenements-entendus-par-rang-de-sujet-lus-une-fois`](amendements/058-les-evenements-entendus-par-rang-de-sujet-lus-une-fois.md) : l'aide d'essai publique `ranked_events`, remplacée par `Heard`, à valider comme telle par le mainteneur (DEC-264).
- 2026-12-08 : amendement [`061-les-modules-des-essais-des-surfaces-ecrits-une-fois`](amendements/061-les-modules-des-essais-des-surfaces-ecrits-une-fois.md) (ancien amendement 64) : validé par le mainteneur le 2026-12-08, par questionnaire.
- 2026-12-09 : amendement [`062-les-valeurs-d-un-type-nomme-a-l-execution-les-mondes-pretes`](amendements/062-les-valeurs-d-un-type-nomme-a-l-execution-les-mondes-pretes.md) (ancien amendement 65) : validé par l'agent qui conduit le 2026-12-09 (DEC-233), après deux tours de conformité et leurs corrections (`999ca249e`).
- 2026-12-10 : amendement [`063-une-place-liberee-dans-la-file-de-sortie-reveille-la-piste`](amendements/063-une-place-liberee-dans-la-file-de-sortie-reveille-la-piste.md) (ancien amendement 66) : décision du mainteneur du 2026-12-11, par questionnaire : « Tout valider ».
- 2026-12-10 : amendement [`064-une-place-reservee-a-l-arret`](amendements/064-une-place-reservee-a-l-arret.md) (ancien amendement 67) : décision du mainteneur du 2026-12-11, par questionnaire : « Tout valider ».
- 2026-12-11 : amendement [`065-les-classes-d-effet-une-seule-liste-lue-par-rang`](amendements/065-les-classes-d-effet-une-seule-liste-lue-par-rang.md) (ancien amendement 69) : aucune validation écrite dans l'en-tête de l'ancien texte.
- 2026-12-11 : amendement [`066-le-rangeur-de-chaque-hote-et-le-reveil-d-un-abonne`](amendements/066-le-rangeur-de-chaque-hote-et-le-reveil-d-un-abonne.md) (ancien amendement 71) : validé par l'agent qui conduit le 2026-12-11 (DEC-233), après la conformité de l'amendement 1 d'`editeur-reglages.md` et sa reprise.
- 2026-12-11 : amendement [`067-la-table-d-une-piste-a-une-generation-une-piste-fermee`](amendements/067-la-table-d-une-piste-a-une-generation-une-piste-fermee.md) (ancien amendement 72) : validé par l'agent qui conduit le 2026-12-11 (DEC-233), après sept tours de la relecture complète et la conformité finale.
- 2026-12-11 : amendement [`068-la-porte-pour-un-module-qui-demarre-ou-qui-est-bloque`](amendements/068-la-porte-pour-un-module-qui-demarre-ou-qui-est-bloque.md) (ancien amendement 73) : validé par l'agent qui conduit le 2026-12-11 (DEC-233), après quatre tours de la relecture complète et la conformité finale.
- 2026-12-11 : amendement [`069-le-drapeau-commun-des-evenements-le-reveil-d-un-emetteur`](amendements/069-le-drapeau-commun-des-evenements-le-reveil-d-un-emetteur.md) (ancien amendement 74) : DEC-233.
- 2026-12-11 : amendement [`070-le-nouveau-point-ecrit-puis-l-ancien-efface`](amendements/070-le-nouveau-point-ecrit-puis-l-ancien-efface.md) (ancien amendement 75) : validé par le mainteneur, questionnaire du 2026-12-12 (DEC-315).
- 2026-12-11 : amendement [`071-le-puits-compteur-des-commandes-envoyees-ecrit-une-fois`](amendements/071-le-puits-compteur-des-commandes-envoyees-ecrit-une-fois.md) (ancien amendement 76) : à valider par le mainteneur (questionnaire).
- 2026-12-12 : amendement [`072-le-reglage-de-l-intervalle-du-rangeur-et-la-lecture`](amendements/072-le-reglage-de-l-intervalle-du-rangeur-et-la-lecture.md) (ancien amendement 78) : restreint le amendement [`069-le-drapeau-commun-des-evenements-le-reveil-d-un-emetteur`](amendements/069-le-drapeau-commun-des-evenements-le-reveil-d-un-emetteur.md) (g) en jeu, restriction acceptée par le mainteneur (DEC-264, DEC-315).
- 2026-12-12 : amendement [`073-s-abonner-par-un-outil-mcp-de-la-classe-observe`](amendements/073-s-abonner-par-un-outil-mcp-de-la-classe-observe.md) (ancien amendement 79) : validé par l'agent qui conduit le 2026-12-12 (DEC-233), après cinq tours de la relecture complète, la conformité finale et le contrôle complet du lot ; applique le amendement [`035-un-agent-qui-observe-s-abonne-aux-evenements`](amendements/035-un-agent-qui-observe-s-abonne-aux-evenements.md) point 1 (DEC-244), précise le §3.7.3.
- 2026-12-11 : amendement [`074-les-capacites-et-les-gabarits-ecrits-par-la-macro-du-socle`](amendements/074-les-capacites-et-les-gabarits-ecrits-par-la-macro-du-socle.md) (ancien amendement 80) : aucune validation écrite dans l'en-tête de l'ancien texte.
- 2026-12-12 : amendement [`075-le-serveur-mcp-tient-un-abonnement-du-moteur-par-sujet-suivi`](amendements/075-le-serveur-mcp-tient-un-abonnement-du-moteur-par-sujet-suivi.md) (ancien amendement 81) : validé par l'agent qui conduit le 2026-12-12 (DEC-233), après deux tours de la relecture complète, la conformité finale (retouches relues) et le contrôle complet du lot ; applique le amendement [`035-un-agent-qui-observe-s-abonne-aux-evenements`](amendements/035-un-agent-qui-observe-s-abonne-aux-evenements.md) point 2 (DEC-244).
- 2026-12-12 : amendement [`076-un-appel-local-qui-ne-coute-rien-en-regime-etabli`](amendements/076-un-appel-local-qui-ne-coute-rien-en-regime-etabli.md) (ancien amendement 82) : validé par l'agent qui conduit le 2026-12-12 (DEC-233), après quatre lectures de sa conformité, la dernière reprise relue par lui (DEC-243) ; 80 est pris sur `lot/doublons-22-drapeaux`, 75, 76 et 78 sur d'autres branches de lot, et 77 reste un trou. Il précise les §3.5, §3.7.3, §3.8.3, §3.10, §3.15, §5, §6, §9.1 et §9.4. Aucune promesse retirée (DEC-264), aucun `unsafe`, aucune dépendance neuve, trois réglages neufs, aucun code d'erreur neuf.
- 2026-12-12 : amendement [`077-le-verbe-copy`](amendements/077-le-verbe-copy.md) (ancien amendement 83) : aucune validation écrite dans l'en-tête de l'ancien texte.
- 2026-12-12 : amendement [`078-une-seule-aide-prend-la-reponse-d-un-appel-dans-la-file`](amendements/078-une-seule-aide-prend-la-reponse-d-un-appel-dans-la-file.md) (ancien amendement 84) : Validé par la session des doublons le 2026-12-12, pendant l'absence du mainteneur (DEC-090, DEC-233) : relecture complète en trois tours et conformité faites ; à confirmer par le mainteneur à son retour.
- 2026-12-13 : amendement [`079-l-appel-local-tel-que-son-lot-l-ecrit-flottant-non-fini`](amendements/079-l-appel-local-tel-que-son-lot-l-ecrit-flottant-non-fini.md) (ancien amendement 85) : validé par l'agent qui conduit le 2026-12-13 (DEC-233), après cinq tours de la relecture complète, deux lectures de conformité et le contrôle complet du lot.
- 2026-12-13 : amendement [`080-la-piste-principale-n-a-qu-un-nom-trackid-main`](amendements/080-la-piste-principale-n-a-qu-un-nom-trackid-main.md) (ancien amendement 86) : Validé par la session des doublons le 2026-12-13, pendant l'absence du mainteneur (DEC-090, DEC-233) : relecture complète en cinq tours, conformité ; à confirmer par le mainteneur à son retour.
- 2026-12-13 : amendement [`081-les-mots-de-l-appel-de-l-outillage-son-essai-a-blanc`](amendements/081-les-mots-de-l-appel-de-l-outillage-son-essai-a-blanc.md) (ancien amendement 87) : validé par l'agent qui conduit le 2026-12-13 (DEC-233), après deux lectures de conformité et la relecture par le conducteur des trois derniers points (ratio tiré des paires de l'outillage, bornes chiffrées).
- 2026-12-13 : amendement [`082-la-source-locale-telle-que-son-lot-l-ecrit`](amendements/082-la-source-locale-telle-que-son-lot-l-ecrit.md) (ancien amendement 88) : validé par l'agent qui conduit le 2026-12-13 (DEC-233), après cinq tours de la relecture complète, deux lectures de conformité et la relecture par le conducteur des dernières retouches.
- 2026-12-13 : amendement [`083-les-copies-gardees-et-les-fiches-de-reprise-rangees-sous`](amendements/083-les-copies-gardees-et-les-fiches-de-reprise-rangees-sous.md) (ancien amendement 89) : validé par l'agent qui conduit le 2026-12-13 (DEC-233), après deux lectures de conformité et la relecture par le conducteur des dernières retouches ; DEC-264.
- 2026-12-13 : amendement [`084-l-appel-de-l-outillage-tel-que-son-lot-l-ecrit-description`](amendements/084-l-appel-de-l-outillage-tel-que-son-lot-l-ecrit-description.md) (ancien amendement 90) : validé par l'agent qui conduit le 2026-12-13 (DEC-233), après deux tours de la relecture complète et deux lectures de conformité.
- 2026-12-13 : amendement [`085-les-trois-choix-des-commandes-qu-un-reglage-tient-reflechis`](amendements/085-les-trois-choix-des-commandes-qu-un-reglage-tient-reflechis.md) (ancien amendement 91) : Validé par la session des doublons le 2026-12-13, pendant l'absence du mainteneur (DEC-090, DEC-233) : relecture complète en quatre tours, conformité ; à confirmer par le mainteneur à son retour.
- 2026-12-13 : amendement [`086-la-federation-telle-que-son-lot-l-ecrit`](amendements/086-la-federation-telle-que-son-lot-l-ecrit.md) (ancien amendement 92) : validé par l'agent qui conduit le 2026-12-13 (DEC-233), après trois tours de la relecture complète, deux lectures de conformité et la relecture par le conducteur des dernières corrections ; DEC-264.
- 2026-12-13 : amendement [`087-la-forme-d-une-reponse-comparee-a-sa-forme-d-avant-une-aide`](amendements/087-la-forme-d-une-reponse-comparee-a-sa-forme-d-avant-une-aide.md) (ancien amendement 93) : Validé par la session des doublons le 2026-12-13, pendant l'absence du mainteneur (DEC-090, DEC-233) : relecture complète en six tours et relecture de conformité, conformité ; à confirmer par le mainteneur à son retour.
- 2026-12-13 : amendement [`088-le-releve-garde-les-travaux-partis-de-la-porte-et-les-rejoue`](amendements/088-le-releve-garde-les-travaux-partis-de-la-porte-et-les-rejoue.md) (ancien amendement 94) : validé par l'agent qui conduit le 2026-12-13 (DEC-233), après deux lectures de conformité et la relecture par le conducteur des dernières reprises.
- 2026-12-14 : amendement [`089-le-releve-des-travaux-tel-que-son-lot-l-ecrit`](amendements/089-le-releve-des-travaux-tel-que-son-lot-l-ecrit.md) (ancien amendement 95) : validé par l'agent qui conduit le 2026-12-14 (DEC-233), après la relecture complète du lot (trois tours), sa conformité et la relecture par le conducteur de ses corrections et de la déclaration de `session.starts_capacity` ; DEC-264.
- 2026-12-13 : amendement [`090-les-noms-des-reglages-des-commandes-pour-les-crates-sous`](amendements/090-les-noms-des-reglages-des-commandes-pour-les-crates-sous.md) (ancien amendement 96) : Validé par la session des doublons le 2026-12-13, pendant l'absence du mainteneur (DEC-090, DEC-233) : relecture complète en cinq tours et deux relectures de conformité, conformité ; à confirmer par le mainteneur à son retour.
- 2026-12-15 : amendement [`091-la-copie-sur-disque-du-releve-des-appels-un-journal-en-ajout`](amendements/091-la-copie-sur-disque-du-releve-des-appels-un-journal-en-ajout.md) (ancien amendement 97) : validé par l'agent qui conduit le 2026-12-15 (DEC-233), après trois lectures de conformité (la dernière sans grave), leurs reprises et sa relecture de la dernière (`327cdf9e9`).
- 2026-12-14 : amendement [`092-les-noms-des-limites-du-jeu-et-le-proprietaire-des-codes`](amendements/092-les-noms-des-limites-du-jeu-et-le-proprietaire-des-codes.md) (ancien amendement 98) : Validé par la session des doublons le 2026-12-14, pendant l'absence du mainteneur (DEC-090, DEC-233) : relecture complète en deux tours et deux relectures de conformité, conformité ; à confirmer par le mainteneur à son retour.
- 2026-12-14 : amendement [`093-l-outil-t3dd-tel-que-la-premiere-passe-de-commandes-l6`](amendements/093-l-outil-t3dd-tel-que-la-premiere-passe-de-commandes-l6.md) (ancien amendement 99) : validé par l'agent qui conduit le 2026-12-14 (DEC-233), après deux lectures de conformité et sa relecture des reprises (`73126e049`) ; DEC-264.
- 2026-12-14 : amendement [`094-la-charge-d-un-evenement-ecrite-une-fois-eventwords`](amendements/094-la-charge-d-un-evenement-ecrite-une-fois-eventwords.md) (ancien amendement 100) : Validé par la session des doublons le 2026-12-14, pendant l'absence du mainteneur (DEC-090, DEC-233) : relecture complète en 3 tours, conformité ; à confirmer par le mainteneur à son retour.
- 2026-12-14 : amendement [`095-un-sujet-nomme-par-le-chemin-de-sa-constante-note-jumelle`](amendements/095-un-sujet-nomme-par-le-chemin-de-sa-constante-note-jumelle.md) (ancien amendement 101) : Validé par la session des doublons le 2026-12-14, pendant l'absence du mainteneur (DEC-090, DEC-233) : relecture complète en 3 tours, conformité ; à confirmer par le mainteneur à son retour.
- 2026-12-14 : amendement [`096-le-dossier-du-moteur-chez-l-utilisateur-et-les-statuts`](amendements/096-le-dossier-du-moteur-chez-l-utilisateur-et-les-statuts.md) (ancien amendement 102) : Validé par la session des doublons le 2026-12-14, pendant l'absence du mainteneur (DEC-090, DEC-233) : relecture complète en 3 tours, conformité ; à confirmer par le mainteneur à son retour.
- 2026-12-15 : amendement [`097-le-nom-de-l-outil-ecrit-une-fois`](amendements/097-le-nom-de-l-outil-ecrit-une-fois.md) (ancien amendement 103) : Validé par la session des doublons le 2026-12-15, pendant l'absence du mainteneur (DEC-090, DEC-233) : relecture complète en 3 tours, conformité ; à confirmer par le mainteneur à son retour.
- 2026-12-15 : amendement [`098-le-canal-du-journal-des-commandes-nomme-une-fois`](amendements/098-le-canal-du-journal-des-commandes-nomme-une-fois.md) (ancien amendement 104) : Validé par la session des doublons le 2026-12-15, pendant l'absence du mainteneur (DEC-090, DEC-233) : relecture complète en un tour, conformité ; à confirmer par le mainteneur à son retour.
- 2026-12-15 : amendement [`099-la-fermeture-des-fournisseurs-par-le-programme-qui-s-arrete`](amendements/099-la-fermeture-des-fournisseurs-par-le-programme-qui-s-arrete.md) (ancien amendement 105) : validé par l'agent qui conduit le 2026-12-15 (DEC-233), après trois tours de relecture complète, ses corrections relues par le conducteur, et une lecture de conformité sans autre écart.
- 2026-12-15 : amendement [`100-la-borne-d-un-reglage-de-chemin-le-refus-d-un-jeton`](amendements/100-la-borne-d-un-reglage-de-chemin-le-refus-d-un-jeton.md) (ancien amendement 106) : à valider par le mainteneur (questionnaire).
- 2026-12-16 : amendement [`101-le-nom-d-une-commande-ecrit-une-fois-dans-sa-declaration`](amendements/101-le-nom-d-une-commande-ecrit-une-fois-dans-sa-declaration.md) (ancien amendement 107) : validé par le mainteneur le 2026-12-16 (questionnaire).
- 2026-12-16 : amendement [`102-les-signatures-de-commandes-l13-changement-de-joueurs-date`](amendements/102-les-signatures-de-commandes-l13-changement-de-joueurs-date.md) (ancien amendement 108) : validé par l'agent qui conduit le 2026-12-16 (DEC-233), après la relecture complète (cinq tours), sa conformité et `tools/check.sh`.
- 2026-12-16 : amendement [`103-le-resultat-d-un-appel-d-essai-son-json-et-la-verification`](amendements/103-le-resultat-d-un-appel-d-essai-son-json-et-la-verification.md) (ancien amendement 109) : validé par le mainteneur le 2026-12-16.
- 2026-12-16 : amendement [`104-l-essai-des-noms-d-un-ensemble-et-le-reveil-par-le-registre`](amendements/104-l-essai-des-noms-d-un-ensemble-et-le-reveil-par-le-registre.md) (ancien amendement 110) : validé par le mainteneur le 2026-12-16.
- 2026-12-17 : amendement [`105-les-signatures-de-commandes-l14-etat-du-proprietaire`](amendements/105-les-signatures-de-commandes-l14-etat-du-proprietaire.md) (ancien amendement 111) : validé par l'agent qui conduit le 2026-12-17 , après la relecture complète, la conformité et `tools/check ; DEC-233.
- 2026-12-17 : amendement [`106-la-piste-d-un-appel-lue-par-un-gestionnaire-en-lecture`](amendements/106-la-piste-d-un-appel-lue-par-un-gestionnaire-en-lecture.md) (ancien amendement 112) : validé par l'agent qui conduit le 2026-12-17 , après la relecture complète, la conformité et `tools/check ; DEC-233.
- 2026-12-16 : amendement [`107-ce-que-la-reprise-fera-d-une-ecriture-coupee-lu-sans-rien`](amendements/107-ce-que-la-reprise-fera-d-une-ecriture-coupee-lu-sans-rien.md) (ancien amendement 113) : à valider par l'agent qui conduit ; DEC-233.
- 2026-12-17 : amendement [`108-un-geste-ouvert-lu-par-une-edition-d-un-autre-appel`](amendements/108-un-geste-ouvert-lu-par-une-edition-d-un-autre-appel.md) (ancien amendement 114) : validé par l'agent qui conduit le 2026-12-17 , après la relecture complète, la conformité et `tools/check ; DEC-233 ; DEC-264.
- 2026-12-17 : amendement [`109-l-echeance-de-la-frontiere-lue-par-une-edition`](amendements/109-l-echeance-de-la-frontiere-lue-par-une-edition.md) (ancien amendement 115) : validé par l'agent qui conduit le 2026-12-17 , après la relecture complète, la conformité et `tools/check ; DEC-233 ; DEC-264.
- 2026-12-17 : amendement [`110-la-taille-d-un-pas-relue-apres-son-annulation`](amendements/110-la-taille-d-un-pas-relue-apres-son-annulation.md) (ancien amendement 116) : validé par l'agent qui conduit le 2026-12-17 , après la relecture complète, la conformité et `tools/check ; DEC-233 ; DEC-264.
- 2026-12-17 : amendement [`111-l-empreinte-d-un-fichier-calculee-en-le-lisant`](amendements/111-l-empreinte-d-un-fichier-calculee-en-le-lisant.md) (ancien amendement 117) : à valider par l'agent qui conduit ; DEC-233.
- 2026-12-17 : amendement [`112-le-pas-de-l-action-datee-la-plus-proche-lu-sans-parcours`](amendements/112-le-pas-de-l-action-datee-la-plus-proche-lu-sans-parcours.md) (ancien amendement 118) : validé par l'agent qui conduit le 2026-12-17 , après la relecture complète, la conformité et `tools/check ; DEC-233 ; DEC-264.
- 2026-12-17 : amendement [`113-un-message-construit-admis-pour-la-fin-d-un-appel-garde`](amendements/113-un-message-construit-admis-pour-la-fin-d-un-appel-garde.md) (ancien amendement 119) : validé par l'agent qui conduit le 2026-12-17 , après la relecture complète, la conformité et `tools/check ; DEC-233 ; DEC-264.
- 2026-12-17 : amendement [`114-ce-que-la-boucle-de-frame-lit-du-socle-arguments-d-attente`](amendements/114-ce-que-la-boucle-de-frame-lit-du-socle-arguments-d-attente.md) (ancien amendement 120) : validé par l'agent qui conduit le 2026-12-17 , après la relecture complète, la conformité et `tools/check ; DEC-233 ; DEC-264.

## Amendements

Les anciens amendements de cette spec, un fichier par sujet, dans `amendements/` (DEC-365).

- [`001-l-accord-avec-core-md-sur-engineerror`](amendements/001-l-accord-avec-core-md-sur-engineerror.md)
- [`002-les-macros-de-t3dd-command-macros-reexportees-par-t3dd`](amendements/002-les-macros-de-t3dd-command-macros-reexportees-par-t3dd.md)
- [`003-ce-que-commandes-l1-a-precise`](amendements/003-ce-que-commandes-l1-a-precise.md)
- [`004-ce-que-la-fin-de-commandes-l1-a-trouve`](amendements/004-ce-que-la-fin-de-commandes-l1-a-trouve.md)
- [`005-la-relecture-de-commandes-l1-premier-tour`](amendements/005-la-relecture-de-commandes-l1-premier-tour.md)
- [`006-les-corrections-du-premier-tour-de-commandes-l1`](amendements/006-les-corrections-du-premier-tour-de-commandes-l1.md)
- [`007-la-relecture-de-commandes-l1-deuxieme-tour`](amendements/007-la-relecture-de-commandes-l1-deuxieme-tour.md)
- [`008-les-corrections-du-deuxieme-tour-de-commandes-l1`](amendements/008-les-corrections-du-deuxieme-tour-de-commandes-l1.md)
- [`009-la-relecture-de-commandes-l1-troisieme-tour`](amendements/009-la-relecture-de-commandes-l1-troisieme-tour.md)
- [`010-les-corrections-du-troisieme-tour-de-commandes-l1`](amendements/010-les-corrections-du-troisieme-tour-de-commandes-l1.md)
- [`011-la-conformite-de-commandes-l1`](amendements/011-la-conformite-de-commandes-l1.md)
- [`012-la-vie-d-un-point-de-reprise-ecrite-une-fois`](amendements/012-la-vie-d-un-point-de-reprise-ecrite-une-fois.md)
- [`013-les-points-de-reprise-appartiennent-a-un-processus`](amendements/013-les-points-de-reprise-appartiennent-a-un-processus.md)
- [`014-le-cinquieme-passage-de-conformite-de-commandes-l1-le-verrou`](amendements/014-le-cinquieme-passage-de-conformite-de-commandes-l1-le-verrou.md)
- [`015-le-sixieme-passage-de-conformite-de-commandes-l1`](amendements/015-le-sixieme-passage-de-conformite-de-commandes-l1.md)
- [`016-le-septieme-passage-de-conformite-de-commandes-l1`](amendements/016-le-septieme-passage-de-conformite-de-commandes-l1.md)
- [`017-les-corrections-du-septieme-passage-de-conformite`](amendements/017-les-corrections-du-septieme-passage-de-conformite.md)
- [`018-le-huitieme-passage-de-conformite-de-commandes-l1`](amendements/018-le-huitieme-passage-de-conformite-de-commandes-l1.md)
- [`019-l-ecriture-de-commandes-l2-les-macros`](amendements/019-l-ecriture-de-commandes-l2-les-macros.md)
- [`020-la-relecture-de-commandes-l2-premier-tour`](amendements/020-la-relecture-de-commandes-l2-premier-tour.md)
- [`021-la-relecture-de-commandes-l2-second-tour`](amendements/021-la-relecture-de-commandes-l2-second-tour.md)
- [`022-la-conformite-de-commandes-l2`](amendements/022-la-conformite-de-commandes-l2.md)
- [`023-l-ecriture-de-commandes-l5-utcp`](amendements/023-l-ecriture-de-commandes-l5-utcp.md)
- [`024-les-commandes-globales-d-un-module-servies-avec-son-etat`](amendements/024-les-commandes-globales-d-un-module-servies-avec-son-etat.md)
- [`025-l-ecriture-de-commandes-l4-la-surface-mcp`](amendements/025-l-ecriture-de-commandes-l4-la-surface-mcp.md)
- [`026-ce-que-la-fin-de-commandes-l4-a-laisse-ouvert`](amendements/026-ce-que-la-fin-de-commandes-l4-a-laisse-ouvert.md)
- [`027-la-relecture-complete-de-commandes-l4`](amendements/027-la-relecture-complete-de-commandes-l4.md)
- [`028-l-ecriture-de-commandes-l10`](amendements/028-l-ecriture-de-commandes-l10.md)
- [`029-le-second-tour-de-relecture-de-commandes-l4`](amendements/029-le-second-tour-de-relecture-de-commandes-l4.md)
- [`030-la-relecture-complete-de-commandes-l10`](amendements/030-la-relecture-complete-de-commandes-l10.md)
- [`031-l-audit-tout-est-reglable-du-groupe-des-commandes`](amendements/031-l-audit-tout-est-reglable-du-groupe-des-commandes.md)
- [`032-un-hote-qui-sert-mcp-sur-son-entree-et-sa-sortie-standard`](amendements/032-un-hote-qui-sert-mcp-sur-son-entree-et-sa-sortie-standard.md)
- [`033-la-frontiere-vue-par-la-boucle-frame-l3-commandes-l12`](amendements/033-la-frontiere-vue-par-la-boucle-frame-l3-commandes-l12.md)
- [`034-la-conformite-courte-de-core-l7a-trois-trous-du-premier-hote`](amendements/034-la-conformite-courte-de-core-l7a-trois-trous-du-premier-hote.md)
- [`035-un-agent-qui-observe-s-abonne-aux-evenements`](amendements/035-un-agent-qui-observe-s-abonne-aux-evenements.md)
- [`036-la-conformite-courte-de-commandes-l4c-ce-que-voit-un-agent`](amendements/036-la-conformite-courte-de-commandes-l4c-ce-que-voit-un-agent.md)
- [`037-ce-que-la-boucle-du-jeu-demande-au-registre-etat`](amendements/037-ce-que-la-boucle-du-jeu-demande-au-registre-etat.md)
- [`038-les-arrets-de-l-auteur-de-core-l6-la-portee-admin`](amendements/038-les-arrets-de-l-auteur-de-core-l6-la-portee-admin.md)
- [`039-la-conformite-de-la-demande-de-la-boucle-du-jeu-deux-places`](amendements/039-la-conformite-de-la-demande-de-la-boucle-du-jeu-deux-places.md)
- [`040-les-retouches-de-la-conformite-l-inscription-d-une-attente`](amendements/040-les-retouches-de-la-conformite-l-inscription-d-une-attente.md)
- [`041-la-reprise-de-l-hote-des-modules-les-modules-qui-exigent`](amendements/041-la-reprise-de-l-hote-des-modules-les-modules-qui-exigent.md)
- [`042-les-arrets-de-l-auteur-de-commandes-l3`](amendements/042-les-arrets-de-l-auteur-de-commandes-l3.md)
- [`043-ce-que-l-hote-des-modules-demande-au-registre`](amendements/043-ce-que-l-hote-des-modules-demande-au-registre.md)
- [`044-le-conducteur-qui-tourne-a-vide-ou-ne-repond-plus-tant`](amendements/044-le-conducteur-qui-tourne-a-vide-ou-ne-repond-plus-tant.md)
- [`045-le-lot-service-sans-boucle-a-vide-et-ce-qu-il-ecrit`](amendements/045-le-lot-service-sans-boucle-a-vide-et-ce-qu-il-ecrit.md)
- [`046-la-reprise-du-constat-g-62-du-gardien`](amendements/046-la-reprise-du-constat-g-62-du-gardien.md)
- [`047-ce-que-les-surfaces-mcp-utcp-et-openapi-relisaient-ecrit`](amendements/047-ce-que-les-surfaces-mcp-utcp-et-openapi-relisaient-ecrit.md)
- [`048-le-registre-lit-ses-echeances-sur-une-horloge-que-la-facade`](amendements/048-le-registre-lit-ses-echeances-sur-une-horloge-que-la-facade.md)
- [`049-l-audit-du-code-de-t3dd-command-t3dd-mcp-et-des-aides`](amendements/049-l-audit-du-code-de-t3dd-command-t3dd-mcp-et-des-aides.md)
- [`050-le-lot-de-service-le-portail-des-commandes-et-l-hote`](amendements/050-le-lot-de-service-le-portail-des-commandes-et-l-hote.md)
- [`051-ce-que-le-code-du-lot-de-correction-de-l-audit-precise`](amendements/051-ce-que-le-code-du-lot-de-correction-de-l-audit-precise.md)
- [`052-le-nom-du-module-link`](amendements/052-le-nom-du-module-link.md)
- [`053-les-aides-d-essai-des-commandes-ecrites-une-fois`](amendements/053-les-aides-d-essai-des-commandes-ecrites-une-fois.md)
- [`054-le-coureur-des-travaux-des-essais-et-les-leviers`](amendements/054-le-coureur-des-travaux-des-essais-et-les-leviers.md)
- [`055-un-appel-qui-attend-lu-une-fois-par-les-essais`](amendements/055-un-appel-qui-attend-lu-une-fois-par-les-essais.md)
- [`056-l-hote-qui-sert-mcp-lui-meme-garde-ses-cles-de-requete`](amendements/056-l-hote-qui-sert-mcp-lui-meme-garde-ses-cles-de-requete.md)
- [`057-la-fin-d-un-appel-par-un-evenement-telle-que-commandes-l15`](amendements/057-la-fin-d-un-appel-par-un-evenement-telle-que-commandes-l15.md)
- [`058-les-evenements-entendus-par-rang-de-sujet-lus-une-fois`](amendements/058-les-evenements-entendus-par-rang-de-sujet-lus-une-fois.md)
- [`059-les-refus-des-cles-de-requete-ecrits-une-fois-et-le-lien`](amendements/059-les-refus-des-cles-de-requete-ecrits-une-fois-et-le-lien.md)
- [`060-les-aides-d-essai-des-commandes-ecrites-une-fois`](amendements/060-les-aides-d-essai-des-commandes-ecrites-une-fois.md)
- [`061-les-modules-des-essais-des-surfaces-ecrits-une-fois`](amendements/061-les-modules-des-essais-des-surfaces-ecrits-une-fois.md)
- [`062-les-valeurs-d-un-type-nomme-a-l-execution-les-mondes-pretes`](amendements/062-les-valeurs-d-un-type-nomme-a-l-execution-les-mondes-pretes.md)
- [`063-une-place-liberee-dans-la-file-de-sortie-reveille-la-piste`](amendements/063-une-place-liberee-dans-la-file-de-sortie-reveille-la-piste.md)
- [`064-une-place-reservee-a-l-arret`](amendements/064-une-place-reservee-a-l-arret.md)
- [`065-les-classes-d-effet-une-seule-liste-lue-par-rang`](amendements/065-les-classes-d-effet-une-seule-liste-lue-par-rang.md)
- [`066-le-rangeur-de-chaque-hote-et-le-reveil-d-un-abonne`](amendements/066-le-rangeur-de-chaque-hote-et-le-reveil-d-un-abonne.md)
- [`067-la-table-d-une-piste-a-une-generation-une-piste-fermee`](amendements/067-la-table-d-une-piste-a-une-generation-une-piste-fermee.md)
- [`068-la-porte-pour-un-module-qui-demarre-ou-qui-est-bloque`](amendements/068-la-porte-pour-un-module-qui-demarre-ou-qui-est-bloque.md)
- [`069-le-drapeau-commun-des-evenements-le-reveil-d-un-emetteur`](amendements/069-le-drapeau-commun-des-evenements-le-reveil-d-un-emetteur.md)
- [`070-le-nouveau-point-ecrit-puis-l-ancien-efface`](amendements/070-le-nouveau-point-ecrit-puis-l-ancien-efface.md)
- [`071-le-puits-compteur-des-commandes-envoyees-ecrit-une-fois`](amendements/071-le-puits-compteur-des-commandes-envoyees-ecrit-une-fois.md)
- [`072-le-reglage-de-l-intervalle-du-rangeur-et-la-lecture`](amendements/072-le-reglage-de-l-intervalle-du-rangeur-et-la-lecture.md)
- [`073-s-abonner-par-un-outil-mcp-de-la-classe-observe`](amendements/073-s-abonner-par-un-outil-mcp-de-la-classe-observe.md)
- [`074-les-capacites-et-les-gabarits-ecrits-par-la-macro-du-socle`](amendements/074-les-capacites-et-les-gabarits-ecrits-par-la-macro-du-socle.md)
- [`075-le-serveur-mcp-tient-un-abonnement-du-moteur-par-sujet-suivi`](amendements/075-le-serveur-mcp-tient-un-abonnement-du-moteur-par-sujet-suivi.md)
- [`076-un-appel-local-qui-ne-coute-rien-en-regime-etabli`](amendements/076-un-appel-local-qui-ne-coute-rien-en-regime-etabli.md)
- [`077-le-verbe-copy`](amendements/077-le-verbe-copy.md)
- [`078-une-seule-aide-prend-la-reponse-d-un-appel-dans-la-file`](amendements/078-une-seule-aide-prend-la-reponse-d-un-appel-dans-la-file.md)
- [`079-l-appel-local-tel-que-son-lot-l-ecrit-flottant-non-fini`](amendements/079-l-appel-local-tel-que-son-lot-l-ecrit-flottant-non-fini.md)
- [`080-la-piste-principale-n-a-qu-un-nom-trackid-main`](amendements/080-la-piste-principale-n-a-qu-un-nom-trackid-main.md)
- [`081-les-mots-de-l-appel-de-l-outillage-son-essai-a-blanc`](amendements/081-les-mots-de-l-appel-de-l-outillage-son-essai-a-blanc.md)
- [`082-la-source-locale-telle-que-son-lot-l-ecrit`](amendements/082-la-source-locale-telle-que-son-lot-l-ecrit.md)
- [`083-les-copies-gardees-et-les-fiches-de-reprise-rangees-sous`](amendements/083-les-copies-gardees-et-les-fiches-de-reprise-rangees-sous.md)
- [`084-l-appel-de-l-outillage-tel-que-son-lot-l-ecrit-description`](amendements/084-l-appel-de-l-outillage-tel-que-son-lot-l-ecrit-description.md)
- [`085-les-trois-choix-des-commandes-qu-un-reglage-tient-reflechis`](amendements/085-les-trois-choix-des-commandes-qu-un-reglage-tient-reflechis.md)
- [`086-la-federation-telle-que-son-lot-l-ecrit`](amendements/086-la-federation-telle-que-son-lot-l-ecrit.md)
- [`087-la-forme-d-une-reponse-comparee-a-sa-forme-d-avant-une-aide`](amendements/087-la-forme-d-une-reponse-comparee-a-sa-forme-d-avant-une-aide.md)
- [`088-le-releve-garde-les-travaux-partis-de-la-porte-et-les-rejoue`](amendements/088-le-releve-garde-les-travaux-partis-de-la-porte-et-les-rejoue.md)
- [`089-le-releve-des-travaux-tel-que-son-lot-l-ecrit`](amendements/089-le-releve-des-travaux-tel-que-son-lot-l-ecrit.md)
- [`090-les-noms-des-reglages-des-commandes-pour-les-crates-sous`](amendements/090-les-noms-des-reglages-des-commandes-pour-les-crates-sous.md)
- [`091-la-copie-sur-disque-du-releve-des-appels-un-journal-en-ajout`](amendements/091-la-copie-sur-disque-du-releve-des-appels-un-journal-en-ajout.md)
- [`092-les-noms-des-limites-du-jeu-et-le-proprietaire-des-codes`](amendements/092-les-noms-des-limites-du-jeu-et-le-proprietaire-des-codes.md)
- [`093-l-outil-t3dd-tel-que-la-premiere-passe-de-commandes-l6`](amendements/093-l-outil-t3dd-tel-que-la-premiere-passe-de-commandes-l6.md)
- [`094-la-charge-d-un-evenement-ecrite-une-fois-eventwords`](amendements/094-la-charge-d-un-evenement-ecrite-une-fois-eventwords.md)
- [`095-un-sujet-nomme-par-le-chemin-de-sa-constante-note-jumelle`](amendements/095-un-sujet-nomme-par-le-chemin-de-sa-constante-note-jumelle.md)
- [`096-le-dossier-du-moteur-chez-l-utilisateur-et-les-statuts`](amendements/096-le-dossier-du-moteur-chez-l-utilisateur-et-les-statuts.md)
- [`097-le-nom-de-l-outil-ecrit-une-fois`](amendements/097-le-nom-de-l-outil-ecrit-une-fois.md)
- [`098-le-canal-du-journal-des-commandes-nomme-une-fois`](amendements/098-le-canal-du-journal-des-commandes-nomme-une-fois.md)
- [`099-la-fermeture-des-fournisseurs-par-le-programme-qui-s-arrete`](amendements/099-la-fermeture-des-fournisseurs-par-le-programme-qui-s-arrete.md)
- [`100-la-borne-d-un-reglage-de-chemin-le-refus-d-un-jeton`](amendements/100-la-borne-d-un-reglage-de-chemin-le-refus-d-un-jeton.md)
- [`101-le-nom-d-une-commande-ecrit-une-fois-dans-sa-declaration`](amendements/101-le-nom-d-une-commande-ecrit-une-fois-dans-sa-declaration.md)
- [`102-les-signatures-de-commandes-l13-changement-de-joueurs-date`](amendements/102-les-signatures-de-commandes-l13-changement-de-joueurs-date.md)
- [`103-le-resultat-d-un-appel-d-essai-son-json-et-la-verification`](amendements/103-le-resultat-d-un-appel-d-essai-son-json-et-la-verification.md)
- [`104-l-essai-des-noms-d-un-ensemble-et-le-reveil-par-le-registre`](amendements/104-l-essai-des-noms-d-un-ensemble-et-le-reveil-par-le-registre.md)
- [`105-les-signatures-de-commandes-l14-etat-du-proprietaire`](amendements/105-les-signatures-de-commandes-l14-etat-du-proprietaire.md)
- [`106-la-piste-d-un-appel-lue-par-un-gestionnaire-en-lecture`](amendements/106-la-piste-d-un-appel-lue-par-un-gestionnaire-en-lecture.md)
- [`107-ce-que-la-reprise-fera-d-une-ecriture-coupee-lu-sans-rien`](amendements/107-ce-que-la-reprise-fera-d-une-ecriture-coupee-lu-sans-rien.md)
- [`108-un-geste-ouvert-lu-par-une-edition-d-un-autre-appel`](amendements/108-un-geste-ouvert-lu-par-une-edition-d-un-autre-appel.md)
- [`109-l-echeance-de-la-frontiere-lue-par-une-edition`](amendements/109-l-echeance-de-la-frontiere-lue-par-une-edition.md)
- [`110-la-taille-d-un-pas-relue-apres-son-annulation`](amendements/110-la-taille-d-un-pas-relue-apres-son-annulation.md)
- [`111-l-empreinte-d-un-fichier-calculee-en-le-lisant`](amendements/111-l-empreinte-d-un-fichier-calculee-en-le-lisant.md)
- [`112-le-pas-de-l-action-datee-la-plus-proche-lu-sans-parcours`](amendements/112-le-pas-de-l-action-datee-la-plus-proche-lu-sans-parcours.md)
- [`113-un-message-construit-admis-pour-la-fin-d-un-appel-garde`](amendements/113-un-message-construit-admis-pour-la-fin-d-un-appel-garde.md)
- [`114-ce-que-la-boucle-de-frame-lit-du-socle-arguments-d-attente`](amendements/114-ce-que-la-boucle-de-frame-lit-du-socle-arguments-d-attente.md)
