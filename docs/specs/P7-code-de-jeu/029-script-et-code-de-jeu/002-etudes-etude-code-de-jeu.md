# Étude R&D : le code de jeu en Rust, son rechargement, et les mécaniques que le moteur offre

| | |
|---|---|
| **Sujet** | écrire et recharger le code de jeu d'un moteur tout en Rust ; les mécaniques courantes que le moteur fournit comme systèmes |
| **Date de l'étude** | 2026-11-18 |
| **Demandée par** | l'agent qui conduit le chantier (DEC-140, DEC-150) |
| **Chantier principal** | P7 (`docs/specs/P7-code-de-jeu/000-presentation-du-chantier/001-chantier-code-de-jeu.md`), avec P1, P5, P6, P8, P9 pour ce qu'ils doivent prévoir |
| **Spec couverte** | `docs/specs/P7-code-de-jeu/029-script-et-code-de-jeu/001-etude-reference.md` |
| **Recherches** | 40 appels (36 recherches et 4 lectures de page) ; aucun refus pour cause de limite |

Légende des marques, comme dans les autres études : **source** (page, publication ou
documentation nommée), **inférence** (mon raisonnement pour notre moteur), **non vérifié**
(résumé, page non lue, ou souvenir). Aucun chiffre ici n'est une mesure de notre moteur.
Plusieurs résultats de recherche viennent de blogs ou de miroirs : je le dis quand le
chiffre en dépend.

---


## Parties du document

Le texte de ce document est rangé en parties (texte intact, rien de retiré) ; cet index garde le titre, l'en-tête, les sections courtes et, pour chaque section déplacée, son titre avec le lien vers sa partie.

| Partie | Lignes | Contenu |
|---|---|---|
| [03-01-3-l-etat-de-l-art-partie-1-ecrire-et-r.md](003-etudes-etude-code-de-jeu-l-etat-de-l-art-partie-1-ecrire-et-r.md) | 273 | 3. L'état de l'art, partie 1 : écrire et recharger le code de jeu … 3.9 Ce qui se recharge sans code : les données |
| [04-01-4-l-etat-de-l-art-partie-2-les-mecaniq.md](004-etudes-etude-code-de-jeu-l-etat-de-l-art-partie-2-les-mecaniq.md) | 334 | 4. L'état de l'art, partie 2 : les mécaniques que le moteur offre en systèmes … 4.9 L'IA de jeu |
| [05-etudes-etude-code-de-jeu-mise-a-jour-du-2026-12-18.md](005-etudes-etude-code-de-jeu-mise-a-jour-du-2026-12-18.md) | 455 | **Mise à jour du 2026-12-18** : brevets relus (revendication 1), rechargement, mods WebAssembly (plafonds, déterminisme), sentinelle, sauvegarde, licences lues, questions neuves |

## 1. Ce qui est décidé, et la question que l'étude tranche

**Décidé par le mainteneur** (tout est dans « Choix du mainteneur » des specs) :

- DEC-010 : aucun script visuel, aucun C++ ; tout, jeux compris, s'écrit en Rust. Seuls les
  shaders y échappent.
- DEC-016 et DEC-041 : WebAssembly reste disponible pour exécuter du code de jeu *Rust*
  compilé vers WASM ; c'est aussi la voie de l'export web.
- DEC-042, DEC-083, DEC-086 : charger du code à chaud demande `unsafe` ; seule une
  crate-frontière inscrite peut en porter, et seulement après une recherche sur le web
  d'une solution qui s'en passe.
- DEC-101 : chaque fonctionnalité est un module que le projet choisit ; non choisi, il
  n'est pas dans le jeu livré ; choisi mais éteint, il ne coûte rien.
- DEC-136 : tout est multijoueur par défaut ; un monde qui fait foi ; le code de jeu ne teste
  jamais « en réseau ou non » ; photo du monde par pas et retour en arrière pour la
  prédiction ; DEC-132 : toute action en jeu est une commande.
- DEC-173 : un répartiteur CPU/GPU ; la simulation qui doit être identique reste sur le CPU.
- DEC-190 : le moteur fournit le système, le jeu écrit les comportements, quelques
  comportements de base sont livrés en module éteint et en exemples. C'est le modèle que le
  mainteneur demande ici de reprendre pour les mécaniques de jeu.
- DEC-195 : le contenu d'une cellule se partage en autorité (rejouée, dans la photo) et
  présentation (hors photo) ; sauvegarde par écarts de cellule (T-MON-15).
- DEC-148 et DEC-142 : aucune plateforme n'est la référence ; une fonction absente est
  écrite et bloquée seulement là où le matériel manque, visiblement.

**Déjà acquis par les designs de P1** (lus, non modifiés) :

- `core.md` §3.7 : un cycle de vie en six étapes (`declare`, `prepare`, `install`, `trim`,
  `settings_changed`, `stop`), les mêmes au démarrage, à l'allumage par commande et, plus tard,
  au rechargement.
- `frame.md`, lignes D10 : le lot de service réinstalle un graphe recompilé entre deux pas,
  « le point où se branchera le rechargement à chaud du code (P7) ».
- `commandes.md` §3.4 : le rechargement refera le registre (nouveaux `declare`, nouveau gel,
  nouveau catalogue, `command.catalog_changed`, notification MCP).
- `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.5 et 3.7 : une version de format, une version par type de composant, des pas
  de migration déclarés et testés, un document plus récent refusé ou lu en partie ; les champs
  `saved` seuls entrent dans un fichier.
- `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` : clés de composants par ordre d'inscription, `StableId`, types désignés par des
  noms stables hors du processus (P8, P9).
- `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` : une prise d'effet « rechargement » déclarée avec sa cible (`module`, `scene`,
  `resource`, `host`).

**La question que l'étude tranche.** Comment un jeu écrit en Rust se modifie pendant qu'il
tourne, sur toutes les plateformes, sans `unsafe` superflu et sans lâcher les 120 images par
seconde ; et quelles mécaniques de jeu le moteur doit-il offrir en systèmes pour que le jeu
n'écrive que ses comportements, sans les refaire à chaque projet.

**Ce que l'étude ne refait pas** : l'IA des PNJ, la navigation, la perception, les foules
(`docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/008-etudes-etude-pnj-navigation.md`, DEC-170 à DEC-172, DEC-190) ; la physique du personnage
(`docs/specs/P5-physique/027-physique/002-etudes-etude-physique.md`) ; le réseau (`docs/specs/P9-reseau-serveurs-et-production-virtuelle/028-reseau/002-etudes-etude-multijoueur.md`) ; l'interface en jeu
(`docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/025-etudes-etude-interface-jeu.md`) ; le débogage général (`docs/specs/P8-editeur-complet-export-web-et-ia/365-outils-de-debogage/001-etude-debug.md`). Je les cite quand une
mécanique s'y accroche.

---

## 2. Brevets d'abord

Méthode : sept recherches de brevets (rechargement à chaud, capacités et effets, sauvegarde,
caméra, dialogues et quêtes, échange de bibliothèque, entrées adaptatives, tests rejoués),
puis la lecture de la fiche de deux brevets. **Je n'ai lu les revendications d'aucun brevet
en entier** : les pages de brevet que j'ai ouvertes étaient tronquées. Tout verdict est donc
« non tranché » tant qu'un conseil n'a pas lu les revendications. Les statuts « actif » et
les dates d'expiration viennent de Google Patents, qui les marque lui-même comme des
suppositions, pas des conclusions juridiques.

| Sujet | Brevet ou demande | Titulaire, dates | Ce que j'ai lu | Verdict |
|-------|------------------|------------------|----------------|---------|
| Rechargement à chaud | US 11847433 « Source code editing combining edit and continue with hot reload » | Microsoft Technology Licensing ; dépôt 2021-09-10, délivré 2023-12-19, expiration supposée 2041-12-04, actif (source : Google Patents, page ouverte) | résumé : détecter un changement pendant qu'une application tourne sous un débogueur, choisir entre « modifier et continuer » (application suspendue) et « rechargement à chaud » (application en marche, nouvelles entités en mémoire, anciennes gardées), puis présenter au débogueur la version du source qui correspond au code réellement exécuté | **non tranché**. L'idée est liée au débogueur et au choix entre deux modes selon l'état de suspension ; notre rechargement n'est pas une fonction d'un débogueur. Un conseil lit la revendication 1 avant le design de P7. |
| Rechargement à chaud | US 11249879 « Time-travel debugging with hot code replacement » | indiqué dans les résultats sans titulaire lu | seulement l'extrait : remplacer du code sans repartir de l'état initial, dans un débogueur à voyage dans le temps | **non tranché** ; à lire si le débogage de P7 propose un rejeu avec code changé. |
| Remplacement en ligne | US 6154878 (interface mandataire entre l'application et l'implémentation, état sauvé et restauré) ; US 6199203 (HP, mémoire de composants remplaçables) ; US 7886287 (mise à jour de processus en marche) ; patch de fonctions en usage de Microsoft (US 2004/0107416) | dépôts de la fin des années 1990 et des années 2000 ; **dates non lues** | extraits seulement | **non tranché**. Probablement échus vu leur âge (**inférence**, dates non lues). Ils décrivent justement les approches « table de redirection » et « échange de bibliothèque dynamique » ; leur âge laisse penser qu'elles sont libres, mais je ne l'ai pas vérifié. |
| Capacités et effets de jeu | aucun brevet trouvé | — | une recherche, qui n'a rendu que de la documentation d'éditeurs de moteurs | **non tranché**. Une recherche ne prouve pas l'absence. Les attributs à valeur de base et valeur courante, les modificateurs additifs, multiplicatifs ou de remplacement, les effets instantanés, durables ou infinis, et les étiquettes hiérarchiques sont documentés publiquement depuis des années (source : documentation de l'éditeur et un portage Unity open source trouvés) ; ce sont des idées anciennes et répandues. |
| Sauvegarde | US 6811490 « System and method for saving game data » (deux copies de l'état, on écrase l'une par la nouvelle en vérifiant) ; US 5971856 (sauvegarde de la progression en éléments communs et distincts) ; US 8517839 (sauver l'état d'exécution indépendamment de la progression) ; US 2006/0148571 (historique pour se « réacquaintancer » à la reprise) ; US 2015/0298003 (point de contrôle puis menu quitter) ; Sony, états de sauvegarde en temps réel et points de saut partagés dans le nuage (demande, d'après la presse) ; « sauvegarde, transfert, reprise pour le jeu en nuage » (US 2021/0038983) | **dates de dépôt non lues** pour la plupart | titres et résumés | **non tranché**. Notre écriture atomique (fichiers provisoires, renommage, version précédente gardée, `persist.backups_kept` de `scene.md`) ressemble à « deux copies » (US 6811490), brevet que son âge probable (dépôt vers 2001, **inférence**) rend sans doute échu. La demande Sony et le nuage sont à lire avant tout module de sauvegarde partagée. |
| Caméra | CA 3056269 C « Method and system for automated camera collision and composition preservation » (famille WO 2018/167319) | Unity IPR ; priorité 2017-03-17, expiration supposée 2038-03-16, actif (source : Google Patents, page ouverte) | revendication 1 d'après le résumé de la page : un module de composition garde une partie du sujet dans une « zone cible » de l'écran de la caméra en réorientant celle-ci ; il définit une **limite douce et une limite dure** autour de la zone ; quand le sujet entre dans la bande entre les deux, il fixe un **temps de suivi dépendant de l'écart** et réoriente la caméra dans ce temps | **non tranché, et le seul risque net de cette étude.** Une zone morte avec zone douce et limite dure est le cadrage classique de plusieurs moteurs. Équivalent américain **non cherché**. Voir §3.9 et la question Q1. |
| Caméra | US 7,470,195 et US 8,523,677 (Microsoft : passage entre vue « explorateur » et vue « prêt » selon l'état du jeu) ; US 9,327,191 (Nintendo : la caméra pivote en vue d'épaule quand le personnage vise à l'arc) ; EP 2030661 (zone de collision autour du point de vue, déplacement quand un obstacle y entre) | dates non lues | extraits | **non tranché**. Vues liées à l'état de visée ou de tir : notre caméra n'a pas à décider d'un mode par état de visée *dans le moteur* ; le jeu l'écrit. La zone de collision autour du point de vue est un lancer de forme, technique générale publiée par la documentation de plusieurs moteurs (source : documentation Godot, bras à ressort). |
| Dialogues et quêtes | WO 2025/006277 « Generative narrative game experience with player feedback » | Microsoft Technology Licensing ; dépôt juin 2024 (d'après la presse) | un article de presse seulement, pas le texte | **non tranché**, **non vérifié**. Concerne la génération par modèle ; notre dialogue est un graphe de données écrit par une personne. À relire si un module de dialogue à modèle de langage existe un jour (DEC-172 pose déjà le modèle de langage en module facultatif, éteint). |
| Entrées | demande Sony d'un système d'IA qui adapte les entrées d'une manette selon l'intention et les limites du joueur ; demande « gestes mains libres » (US 2022/0241688) | titulaires et dates non lus pour la seconde | actualité de presse seulement | **non tranché**. Notre remappage d'actions et les bascules automatiques ne sont pas une IA d'intention ; **ne pas écrire** d'inférence d'intention des entrées sans lecture. |
| Tests | aucun brevet trouvé sur l'enregistrement et le rejeu d'entrées avec points de contrôle | — | une recherche, rien d'autre que des articles | **non tranché**. |

Le tableau ci-dessus est ce qu'une recherche d'une demi-journée trouve, pas une analyse de
liberté d'exploitation. La règle du dépôt reste : ce qui est « non tranché » ne s'écrit pas
tant que le conseil n'a pas lu (comme pour les brevets de l'étude PNJ, DEC-172).

---

## 3. L'état de l'art, partie 1 : écrire et recharger le code de jeu
[03-01-3-l-etat-de-l-art-partie-1-ecrire-et-r.md](003-etudes-etude-code-de-jeu-l-etat-de-l-art-partie-1-ecrire-et-r.md)
### 3.1 Les trois familles de rechargement
[03-01-3-l-etat-de-l-art-partie-1-ecrire-et-r.md](003-etudes-etude-code-de-jeu-l-etat-de-l-art-partie-1-ecrire-et-r.md)
### 3.2 Ce qui est gardé au rechargement (l'état)
[03-01-3-l-etat-de-l-art-partie-1-ecrire-et-r.md](003-etudes-etude-code-de-jeu-l-etat-de-l-art-partie-1-ecrire-et-r.md)
### 3.3 Le temps de compilation et l'édition de liens
[03-01-3-l-etat-de-l-art-partie-1-ecrire-et-r.md](003-etudes-etude-code-de-jeu-l-etat-de-l-art-partie-1-ecrire-et-r.md)
### 3.4 Une API de jeu stable entre crates, sans générique public
[03-01-3-l-etat-de-l-art-partie-1-ecrire-et-r.md](003-etudes-etude-code-de-jeu-l-etat-de-l-art-partie-1-ecrire-et-r.md)
### 3.5 Modules de jeu au choix du projet (DEC-101)
[03-01-3-l-etat-de-l-art-partie-1-ecrire-et-r.md](003-etudes-etude-code-de-jeu-l-etat-de-l-art-partie-1-ecrire-et-r.md)
### 3.6 Tests de jeu automatisés et rejeu
[03-01-3-l-etat-de-l-art-partie-1-ecrire-et-r.md](003-etudes-etude-code-de-jeu-l-etat-de-l-art-partie-1-ecrire-et-r.md)
### 3.7 Débogage du code de jeu
[03-01-3-l-etat-de-l-art-partie-1-ecrire-et-r.md](003-etudes-etude-code-de-jeu-l-etat-de-l-art-partie-1-ecrire-et-r.md)
### 3.8 Le `unsafe` du rechargement : ce que j'ai cherché (DEC-083)
[03-01-3-l-etat-de-l-art-partie-1-ecrire-et-r.md](003-etudes-etude-code-de-jeu-l-etat-de-l-art-partie-1-ecrire-et-r.md)
### 3.9 Ce qui se recharge sans code : les données
[03-01-3-l-etat-de-l-art-partie-1-ecrire-et-r.md](003-etudes-etude-code-de-jeu-l-etat-de-l-art-partie-1-ecrire-et-r.md)
## 4. L'état de l'art, partie 2 : les mécaniques que le moteur offre en systèmes
[04-01-4-l-etat-de-l-art-partie-2-les-mecaniq.md](004-etudes-etude-code-de-jeu-l-etat-de-l-art-partie-2-les-mecaniq.md)
### 4.1 Caméra
[04-01-4-l-etat-de-l-art-partie-2-les-mecaniq.md](004-etudes-etude-code-de-jeu-l-etat-de-l-art-partie-2-les-mecaniq.md)
### 4.2 Contrôleur de personnage côté jeu
[04-01-4-l-etat-de-l-art-partie-2-les-mecaniq.md](004-etudes-etude-code-de-jeu-l-etat-de-l-art-partie-2-les-mecaniq.md)
### 4.3 Entrées : actions, remappage, manettes, accessibilité
[04-01-4-l-etat-de-l-art-partie-2-les-mecaniq.md](004-etudes-etude-code-de-jeu-l-etat-de-l-art-partie-2-les-mecaniq.md)
### 4.4 Inventaire et objets
[04-01-4-l-etat-de-l-art-partie-2-les-mecaniq.md](004-etudes-etude-code-de-jeu-l-etat-de-l-art-partie-2-les-mecaniq.md)
### 4.5 Sauvegarde et chargement de partie
[04-01-4-l-etat-de-l-art-partie-2-les-mecaniq.md](004-etudes-etude-code-de-jeu-l-etat-de-l-art-partie-2-les-mecaniq.md)
### 4.6 Dialogues et quêtes
[04-01-4-l-etat-de-l-art-partie-2-les-mecaniq.md](004-etudes-etude-code-de-jeu-l-etat-de-l-art-partie-2-les-mecaniq.md)
### 4.7 Capacités et effets de jeu (attributs, modificateurs, effets dans le temps, réseau)
[04-01-4-l-etat-de-l-art-partie-2-les-mecaniq.md](004-etudes-etude-code-de-jeu-l-etat-de-l-art-partie-2-les-mecaniq.md)
### 4.8 Événements et messages de jeu
[04-01-4-l-etat-de-l-art-partie-2-les-mecaniq.md](004-etudes-etude-code-de-jeu-l-etat-de-l-art-partie-2-les-mecaniq.md)
### 4.9 L'IA de jeu
[04-01-4-l-etat-de-l-art-partie-2-les-mecaniq.md](004-etudes-etude-code-de-jeu-l-etat-de-l-art-partie-2-les-mecaniq.md)
## 5. Bibliothèques, versions et licences

Seules les licences de `deny.toml` (MIT, Apache-2.0, Apache-2.0 avec exception LLVM,
BSD-2, BSD-3, ISC, Zlib, BSL-1.0, CC0-1.0, Unicode-3.0) sont admises (DEC-061). Tout ce qui
est marqué « non vérifié » doit être lu avant d'être proposé à un design.

| Bibliothèque | Rôle | Version vue | Licence | Dans `deny.toml` | Maintenance |
|--------------|------|-------------|---------|:---:|-------------|
| `subsecond` | correctifs binaires | 0.7.10 | `MIT OR Apache-2.0` (docs.rs) | oui | expérimentale (Dioxus 0.7) |
| outil en ligne de commande de Dioxus qui pilote Subsecond | compile et envoie les tables | 0.7.x | **non vérifié** | ? | idem |
| `hot-lib-reloader` | bibliothèque dynamique rechargée | 0.8.2 | **non vérifié** (je crois MIT) | ? | actif en 2025 |
| `libloading` | chargement de bibliothèque | — | **non vérifié** (je crois ISC) | ? | — |
| Fyrox (`fyrox-impl`, `fyrox-dylib`) | plugins dynamiques | 1.0.1 | **non vérifié** (je crois MIT) | ? | actif ; la fonction « expérimentale » |
| `abi_stable`, `stabby`, `xabi` | frontière ABI stable | `abi_stable` récent (docs.rs), `stabby` 5.0.0 ou 72.x selon la source | **non vérifié** | ? | `xabi` 0.1.x, jeune |
| Wasmtime | hôte WASM | 44.0.x (docs.rs, page de stabilité) | **non vérifié** ici ; `deny.toml` cite déjà Wasmtime et la licence double de `ittapi` (le projet l'admet donc déjà) | oui, d'après `deny.toml` | Pulley : niveau 2 ; `aarch64-apple-ios` : niveau 3 |
| `bevy_enhanced_input` | entrées (à titre de comparaison) | 0.26.0 | **non vérifié** | ? | actif ; **inspiré de l'app de référence** |
| `bevy_simple_subsecond_system`, `bevy_hotpatching_experiments` | Bevy + Subsecond | 0.1.0 ; 0.4.0 | **non vérifié** | ? | communautaires |
| `bevy_yarnspinner` / Yarn Spinner | dialogue | — | **non vérifié** (Yarn Spinner : MIT pour l'existant, YSPL pour les nouvelles offres) | ? | actif |
| `cargo-nextest` | exécution des tests | 0.9.x | **non vérifié** | ? | actif |
| `mold`, `wild` | éditeurs de liens (outils, hors dépendances du dépôt) | wild 0.6 à 0.10 ; mold 2.41 | **non vérifié** ; ils ne s'ajoutent pas au dépôt | n/a | actifs |

**Aucune de ces bibliothèques n'est recommandée à l'état de dépendance du jeu livré.**
Subsecond et son outil sont des outils de développement. Wasmtime est la seule dépendance
d'exécution proposée, pour les mods, derrière une interface à nous (DEC-016).

---

## 6. Par plateforme

DEC-148 : aucune n'est la référence. Rien n'est absent faute de matériel : ce qui manque est
écrit et bloqué visiblement (DEC-142).

| Plateforme | Rechargement du code (développement) | Code chargé dans un jeu livré | Mods (WASM) | Sauvegarde | Entrées |
|-----------|------------------------------------|-------------------------------|-------------|-----------|---------|
| **Windows** | correctif binaire listé par Subsecond (x86_64, arm64, source) ; bibliothèque dynamique possible ; **un fichier de bibliothèque chargé est verrouillé** : copier avant de charger (**inférence** de pratique courante, non lue) | autorisé techniquement ; **non conseillé** (§3.4) | Wasmtime niveau 1 (x86_64-pc-windows-msvc, source) | fichiers locaux ; nuage Steam ; conteneurs Xbox pour GDK | manettes, clavier, souris ; interface système : non vérifié |
| **Linux** | correctif binaire (x86_64, aarch64) ; bibliothèque dynamique ; éditeurs de liens rapides disponibles | idem | Wasmtime niveau 1 (x86_64), niveau 2 (aarch64) | fichiers locaux ; Steam ; Steam Deck | idem |
| **macOS** | correctif binaire (x86_64, aarch64) ; bibliothèque dynamique ; l'éditeur de liens par défaut est « aussi rapide » d'après le guide de Bevy (ancienne note) ; **signature et runtime renforcé** : non vérifié | autorisé hors App Store ; en App Store : non lu | Wasmtime niveau 2 (aarch64-apple-darwin), niveau 1 (x86_64) | fichiers locaux ; iCloud : non vérifié | idem |
| **Android** | correctif binaire listé (arm64-v8a, armeabi-v7a) ; bibliothèque dynamique : non vérifié | bibliothèques natives dans l'archive ; téléchargement de code : non vérifié | Wasmtime niveau 3 (aarch64-linux-android) ; Pulley possible (niveau 2 pour le moteur d'interprétation) | sauvegarde Android : non vérifié | manettes, tactile ; capteurs |
| **iOS** | correctif binaire **seulement sur simulateur** (la signature bloque l'appareil, source Subsecond) ; **rechargement du code sur appareil : non disponible d'après nos sources** ; rechargement des **données** : oui | **interdit de télécharger ou d'exécuter du code qui introduit ou change des fonctions** (règle 2.5.2 de l'App Store, d'après des citations anciennes et des billets de 2026 de fiabilité faible ; **à relire dans le texte officiel**) ; les JIT sont réservés aux navigateurs ; RWX bloqué par le bac à sable (source : papiers et fils) | Wasmtime niveau 3 pour `aarch64-apple-ios` ; **seul l'interpréteur Pulley** peut convenir sans mémoire exécutable ; si cela marche pour des modules chargés : **non confirmé** ; l'autorisation d'exécuter des mods en App Store : **non lue** | iCloud ; fichiers de l'appli | manettes, tactile, capteurs |
| **Xbox** | accès aux kits sous accord de confidentialité : **non vérifié** ; le rechargement des **données** est la voie sûre | pas de JIT sur console, d'après un éditeur de moteur de scripts (déclaration de vendeur, pas politique officielle) ; chargement de bibliothèques : non lu | interpréteur seulement, **non vérifié** | `XGameSave` : blobs en conteneurs ; sauvegarde itinérante requise pour GDK (source XR052, titre) ; limites chiffrées **non vérifiées** | GameInput : non vérifié |
| **PlayStation** | sous NDA : **non vérifié** | idem | idem | sous NDA | idem |
| **Switch** | sous NDA : **non vérifié** | idem | idem | sous NDA | idem |
| **Web** (export, P8) | rechargement de module WASM trivial ; Subsecond a une cible wasm32 (source) | le code est du WASM : plus lisible que du code machine mais jamais le source (brief P7) | n/a | stockage du navigateur : non lu | clavier, souris, manette du navigateur |

**Message à retenir (inférence)** : sur trois plateformes au moins (iOS, consoles, et en
partie Android) le rechargement du *code* d'un jeu livré n'est pas une promesse tenable. Le
rechargement des *données* l'est partout. Le design doit donc faire tourner presque toute
l'itération par les données, et réserver le rechargement du code natif au développement sur
poste (Windows, Linux, macOS), avec le correctif de simulateur pour iOS et un redémarrage
rapide ailleurs.

**Machine de mesure** : le M2 Max sous macOS n'exécute pas Vulkan, D3D12, Windows ni les
consoles. Tout banc de §9 est mesuré sur macOS ; les lignes Windows, Linux, Android, iOS
appareil et consoles sont « conçues sans être mesurées » (AGENTS.md, machine de mesure).

---

## 7. La combinaison recommandée, et ce qui reste un pari

### 7.1 Ce qui bat l'existant

Trois points distinguent ce que nous proposons de ce qui existe.

1. **Trois couches d'itération, dans cet ordre de préférence** : (1) les *données* se
   rechargent partout, y compris sur consoles et appareils iOS, par poignées à la frontière
   d'image ; (2) le *code natif* se recharge sur poste par correctif binaire (Subsecond ou
   équivalent, à mesurer) avec, si le banc le préfère, une bibliothèque dynamique en
   secours ; (3) le *code non fiable* et les *mods* tournent en WASM. En livraison, tout est
   statique. L'app de référence n'offre un correctif binaire que sous Windows et par un produit fermé ;
   Bevy et Fyrox rechargent le code mais restent « expérimentaux » et ne disent rien des
   consoles et d'iOS. Une réponse par plateforme, écrite et honnête sur ce qui ne marche pas,
   est une avance **documentée**, à prouver.
2. **Un état de jeu qui ne peut pas être perdu par un rechargement**, parce qu'il vit dans
   le monde de l'ECS et passe, quand la disposition change, par la sérialisation et les pas de
   migration que `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` a déjà. Aucun des moteurs lus ne dit faire cela.
3. **Des mécaniques sans second mécanisme réseau** : capacités, effets, inventaire, quêtes
   sont des composants d'autorité ; la prédiction, la correction, la sauvegarde et le rejeu
   sont ceux du moteur. Les systèmes comparables que j'ai lus portent leur propre prédiction
   (clés de prédiction) : c'est la complexité qu'on évite.

### 7.2 Ce qui est un pari, à mesurer

- Que le correctif binaire tienne sur **notre** dépôt (crates multiples ; Subsecond ne corrige
  que la crate de tête — **c'est une limite lourde** pour un jeu en plusieurs crates) :
  banc `prep-recharge-code`.
- Que les 5 s de C-1 soient tenues avec nos éditeurs de liens et sur nos plateformes.
- Que `panic=unwind` en livraison coûte peu.
- Que la sauvegarde en fond d'un monde chargé ne produise aucune saccade au-delà du bruit.
- Que la couche d'intentions ajoute moins qu'une fraction mesurable de la latence d'entrée.
- Que la pile de modificateurs recalculée sur drapeau sale batte un recalcul complet à
  l'échelle de 10⁵ entités.
- Que le brevet de caméra (§2) soit sans effet sur notre cadrage : **non tranché**.

---

## 8. Ce que les designs déjà écrits doivent prévoir dès maintenant

Lecture seule des fichiers `docs/design/*.md`. Chaque ligne dit : où, quoi, pourquoi.

| Design, section | Ce qu'il doit prévoir | Pourquoi |
|-----------------|----------------------|----------|
| `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`, §3.3 (`StableId`) et la ligne « types désignés par des noms stables » | Dire que le **nom stable d'un type de composant** sert aussi à traverser un rechargement de code ; interdire à toute logique de rechargement de se fonder sur `TypeId` ; inscrire dans les tests : « un rechargement qui ne change pas la disposition ne perd aucune entité ». | `hot-lib-reloader` et l'exemple Bevy montrent que les `TypeId` changent et vident les requêtes (§3.1). |
| `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`, photo du monde (`ecs-L10`, `L11`, option `rollback`) | Un chemin « tout le bloc » assez rapide pour servir de **photo de rechargement** même sans l'option `rollback` (solo sans anneau de retour) ; fixer sa durée maximale par rapport à un pas. | §3.2 : la voie de scène exige une photo ou une sérialisation à tout moment. |
| `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`, §3.5 et §3.7 | Déclarer que le **pas de migration** sert deux fois : fichier et rechargement de code ; prévoir un mode « sérialiser sans écrire un fichier » (tampon mémoire) ; garder la liste des champs `saved` comme seule frontière d'état rechargé. | §3.2 ; Fyrox sérialise dans un tampon avant de décharger. |
| `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`, §3.15 et le chemin d'écriture (`PersistCtx::replace_files`) | Nommer la **sauvegarde de partie** comme une seconde classe de document de `persist` (comme les scènes), avec les mêmes garanties d'écriture atomique ; déclarer que la photo de sauvegarde se prend à la frontière de la piste d'autorité sous une fraction du pas. | §4.5. |
| `core.md`, §3.7 (six étapes) | Écrire au même endroit que l'étape `stop` rend **tout** (abonnements de commandes, minuteries, services) et que `declare` est **rejouable** à chaud ; ajouter au descripteur de module : `reloadable` (oui/non), plateformes concernées, empreinte d'API (version du compilateur, options). | §3.5 ; EX-9 déjà posée ; `BLD-F6`. |
| `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, §10 (dépendances) et ligne « bibliothèques dynamiques chargées par nom » | Prévoir que la crate-frontière du rechargement existera ou non selon le banc ; ne rien y inscrire avant le dossier de DEC-086. | §3.8. |
| `commandes.md`, §3.4 (gel du registre) | Ajouter que les commandes d'un module de jeu rechargé sont **retirées puis reposées** sous le même nom stable, que les `CommandRef` se résolvent par nom, et qu'une **intention** (§4.3) est une commande comme les autres. | §4.3, §4.8. |
| `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`, lot de service (D10, §3.8) | Dire que l'échange du code de jeu se fait **dans le lot de service entre deux pas**, après avoir fini les appels en cours, et que ce lot a un plafond de durée ; prévoir un nœud « photo de rechargement » avant l'échange. | §3.1, §3.2. |
| `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`, §3.12 (dernier geste) | Dire que l'orientation de visée et la **caméra** sont relues au dernier instant, et que l'intention de visée est une commande datée. | §4.1, §4.3. |
| `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`, portées et prises d'effet | Déclarer la portée « joueur » pour les cartes d'entrées et l'accessibilité ; la cible `module` de `reload(...)` est celle du code de jeu ; **un jeu livré n'y expose que des réglages « au joueur »** (déjà Q4 de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`). | §4.3, §3.1. |
| `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` | Une bande de travail de fond sans risque pour l'image (écriture de sauvegarde) et une **faute attrapée par système** : une tâche qui panique est suspendue, signalée, et le reste du graphe continue. | §3.7, EX-18. |
| `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md` (si la structure du dépôt y est décrite) | Une crate par mécanique de jeu (`t3dd_` + nom), chaque mécanique un module (DEC-101). | §3.5 ; règle du dépôt. |

**Ce qui n'est pas à changer en P1** : la décision d'un chargement par correctif binaire ou par
bibliothèque (P7, après banc) ; le format de la carte d'entrées (P2 et P6) ; les graphes
de dialogue et de quêtes (P7 ou après).

---

## 9. Où le reste se range dans le plan, et les bancs de préparation

### 9.1 Chantier par chantier

| Chantier | Ce qui s'y range |
|----------|------------------|
| **P1** | Les lignes du §8 ; la règle « un nom stable, jamais `TypeId` » ; le mode de sérialisation en mémoire ; la photo de rechargement ; la faute attrapée par système. |
| **P2** (présentation et entrées de la fenêtre) | Les interfaces d'entrée par plateforme, derrière la couche d'intentions ; l'échantillonnage tardif. |
| **P4** (assets) | Le rechargement de ressources par poignées (T-IO-11, déjà verrouillé) pour les données de jeu (cartes d'entrées, définitions, graphes). |
| **P5** (physique) | Les requêtes en lots utilisées par la caméra et les lancers de formes ; le contrôleur cinématique que la couche de jeu pilote. |
| **P6** (animation, audio, interface, PNJ, séquenceur) | Les événements de présentation à clé stable (T-AUD-14) ; l'accessibilité d'interface (T-UI-7) déjà là ; les points d'accroche de l'IA (déjà dans le brief de P7) ; les objets intelligents s'appuient sur l'inventaire et les capacités ; la caméra cinématique comme un comportement de la pile de caméra (§4.1). |
| **P7** | Tout le §3 : rechargement à trois couches, bornage des pannes, API de jeu par descripteurs, tests par rejeu ; le §4 : un design par mécanique ou groupe de mécaniques. **Proposition** : le brief de P7 prévoit deux designs (`docs/specs/P7-code-de-jeu/029-script-et-code-de-jeu/006-code-de-jeu-sommaire-et-validation.md`, `docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/025-jeu-livre-sommaire-et-validation.md`) ; les mécaniques de §4 ne tiennent pas dedans. Un troisième design, `mecaniques-de-jeu.md` (ou plusieurs), est à décider par le mainteneur (Q2). |
| **P8** (éditeur, export web) | L'état du rechargement et ses erreurs ; l'éditeur de graphes de dialogue et de quêtes ; l'éditeur de cartes d'entrées ; la frontière d'API entre le jeu et le moteur en descripteurs de données ; le rechargement WASM. |
| **P9** | Les commandes d'intention et les événements d'autorité sont ceux du réseau ; la sauvegarde côté serveur (DEC-137) utilise le même format. |

### 9.2 Bancs de préparation proposés (sur la machine de mesure, macOS)

Chaque banc est dans `bench/`, avec machine, commande et commit ; aucun chiffre ne sort d'ici.

| Banc | Question | Mesure | Plateformes |
|------|----------|--------|-------------|
| `prep-recharge-code` | Quelle voie recharge le mieux un jeu de plusieurs crates : correctif binaire, bibliothèque dynamique, ou relance rapide ? | délai « modification → effet visible » (médiane, p95) pour une fonction de système, un composant ajouté, une disposition changée ; état gardé ou non ; échec ; taille des symboles | macOS mesuré ; Windows, Linux, Android : conçus |
| `prep-liaison-rechargement` | Quel éditeur de liens et quel générateur de code tiennent C-1 ? | build incrémental d'une crate de jeu avec l'éditeur de liens par défaut, `lld`, `wild` si présent sur macOS, avec et sans liaison dynamique des dépendances, avec et sans Cranelift (nuit) | macOS ; autres : conçus |
| `prep-etat-recharge` | Combien coûte le chemin « sérialiser, remplacer, relire » ? | durée et arrêt de pas pour 10³, 10⁵, 10⁶ entités ; comparaison avec le chemin « tout le bloc » de la photo | macOS |
| `prep-panne-systeme` | Que coûte `panic=unwind` et la suspension d'un système fautif ? | taille de l'exécutable, vitesse d'un graphe de systèmes, durée de récupération après panique | macOS |
| `prep-sauvegarde-fond` | La sauvegarde en fond d'un monde chargé fait-elle une saccade ? | durée de la photo, p99 et p99,9 du temps d'image pendant l'écriture, 10⁴ et 10⁶ entités sauvées, comparé à une écriture synchrone ; reprise après coupure | macOS ; stockages de console : conçus |
| `prep-entrees-intentions` | La couche d'intentions ajoute-t-elle de la latence ? | durée par pas pour 10², 10³ liaisons ; temps de l'événement matériel à la commande datée | macOS |
| `prep-effets-jeu` | La pile de modificateurs à drapeau sale bat-elle un recalcul complet ? | durée par pas pour 10⁴ et 10⁵ entités à 1, 8, 32 modificateurs et 0, 1 %, 10 % de changement ; échéancier d'effets contre sondage | macOS |
| `prep-evenements-jeu` | Les anneaux d'événements typés tiennent-ils le débit sans allocation ? | événements par seconde, allocations (zéro prouvé par test) | macOS |
| `prep-rejeu-jeu` | Un fichier de commandes datées plus empreintes détecte-t-il toute divergence ? | surcoût d'enregistrement, taille, plus petit changement détecté ; test « solo égale deux pistes reliées » | macOS |
| `prep-camera-collision` | Un lancer de forme par pas suffit-il ? | durée de la requête en lots pour 1, 16, 64 caméras ; saccade de l'angle dans les scénarios de §4.1 | macOS |

---

## 10. Dix recommandations

Format : numéro, recommandation, chantier, mesure. La première de chaque ligne est celle que
je défends.

1. **Itérer par trois couches : données partout, code natif sur poste, WASM pour les mods ;
   statique en livraison.** P7 ; banc `prep-recharge-code`. Un jeu livré n'embarque aucun
   rechargeur de code (DEC-101).
2. **L'état de jeu vit dans le monde, les types sont désignés par des noms stables, et une
   disposition qui change passe par la sérialisation et la migration de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`.**
   P1 (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`) puis P7 ; banc `prep-etat-recharge`.
3. **Pour le code natif, essayer d'abord le correctif binaire (dépendance publiée MIT ou
   Apache enfermée dans une crate-frontière si besoin), et ne garder la bibliothèque
   dynamique qu'en secours** ; le dossier de DEC-086 se fait après le banc, jamais avant.
   P7.
4. **Borner une panne par système, y compris en livraison** (`panic=unwind`, attrapé à la
   frontière du système, système suspendu et signalé). P1 (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`), P7 ; banc
   `prep-panne-systeme`.
5. **Mesurer la boucle de compilation avant de la promettre** : éditeur de liens,
   liaison dynamique de développement, Cranelift ; ne rien choisir sur les chiffres des
   auteurs. P7 ; banc `prep-liaison-rechargement` (critère C-1).
6. **Une couche d'intentions, des commandes datées, un remappage en jeu et une accessibilité
   dans le modèle** (XAG 107 comme plancher), avec nos noms, pas ceux de l'app de référence. P2, P6, P7 ;
   banc `prep-entrees-intentions`.
7. **Sauvegarde : photo de l'autorité à la frontière du pas, écriture atomique en fond,
   migrations Rust déclarées et fichiers d'or par version, refus des sauvegardes plus
   récentes, stockage par plateforme derrière une interface.** P1 (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`), P4, P6, P7 ;
   banc `prep-sauvegarde-fond`.
8. **Capacités, effets, inventaire et événements d'autorité comme composants compacts, sans
   clés de prédiction, avec ordre de calcul déterministe, drapeau sale et échéancier.**
   P7 (et P6 pour les objets intelligents) ; bancs `prep-effets-jeu` et
   `prep-evenements-jeu`.
9. **Caméra, contrôleur de jeu, dialogues et quêtes : le système en module, les
   comportements en exemples éteints (modèle de DEC-190), les graphes en données avec
   conditions typées et fonctions Rust enregistrées, aucun script.** P6 (caméra
   cinématique), P7, P8 (éditeurs) ; bancs `prep-camera-collision`.
10. **Un format unique de test : commandes datées plus empreintes d'état, au service de
    la non-régression, de la preuve solo = deux pistes, du rejeu de bogue et du fichier d'or
    de sauvegarde ; et lire avant tout design les brevets cités (rechargement à chaud,
    cadrage de caméra, sauvegarde partagée).** P1 (infrastructure de test), P7 ; banc
    `prep-rejeu-jeu`.

---

## 11. Questions pour le mainteneur (la recommandation d'abord)

**Q1. Cadrage de la caméra et brevet de Unity (CA 3056269 C).**
- *Recommandé* : ne pas écrire de zone double (limite douce, limite dure, temps de suivi
  dépendant de l'écart) ; prendre un ressort amorti continu, et faire lire les revendications
  (et l'équivalent américain, que je n'ai pas cherché) par un conseil avant le design.
- Autre : écrire la zone double et la retirer si un conseil l'exige.
- Autre : ne pas offrir de cadrage automatique dans le moteur.

**Q2. Où écrire les mécaniques ?**
- *Recommandé* : un troisième design de P7, `mecaniques-de-jeu.md`, qui regroupe caméra,
  contrôleur, entrées, inventaire, sauvegarde, dialogues et quêtes, capacités, événements ;
  la sauvegarde et les entrées peuvent avoir leur propre design si elles grossissent.
- Autre : un chantier à part, après P7 (si P7 devient trop long).
- Autre : mécaniques dans les chantiers de leurs voisins (caméra en P6, entrées en P2).

**Q3. Quels modules de mécaniques actifs par défaut dans un nouveau projet ?**
- *Recommandé* : entrées, caméra de base, sauvegarde actives ; inventaire, dialogues, quêtes,
  capacités éteints et conseillés par le moteur quand une scène en a besoin (DEC-101, DEC-108).
- Autre : tout éteint, le projet choisit.
- Autre : tout actif.

**Q4. Code natif rechargé à chaud : quelle règle pour la crate-frontière ?**
- *Recommandé* : attendre le banc `prep-recharge-code` ; si le correctif binaire gagne,
  l'`unsafe` reste dans une dépendance publiée et non chez nous (aucune crate-frontière
  nouvelle) ; si seule la bibliothèque dynamique convient, on fait le dossier de DEC-086.
- Autre : décider tout de suite pour la bibliothèque dynamique.
- Autre : ne pas offrir de rechargement du code natif, seulement des données (itération plus
  lente, aucun `unsafe`).

**Q5. Récupération de panique en livraison.**
- *Recommandé* : compiler le code de jeu avec la récupération active, système fautif suspendu
  et signalé ; accepter le surcoût s'il reste dans le bruit au banc.
- Autre : arrêt immédiat du processus avec un rapport (plus petit, plus rapide, un seul
  système fautif tue le jeu).
- Autre : récupération seulement en développement.

**Q6. Mods : WASM seulement, ou aussi des bibliothèques natives sur poste ?**
- *Recommandé* : WASM seulement, par une interface à nous ; aucun code natif d'un tiers.
- Autre : WASM, et bibliothèques natives sur Windows, Linux, macOS pour un jeu qui le choisit.
- Autre : pas de mods dans le moteur (le jeu les fait).

**Q7. Remappage et accessibilité des entrées : plancher.**
- *Recommandé* : XAG 107 comme plancher dans le moteur (remappage d'actions, inversion par
  axe, bascules, sensibilité ±50 %), testé par pseudo-scénarios.
- Autre : un plancher plus bas, et le jeu ajoute le reste.
- Autre : un plancher plus haut (périphériques adaptatifs, aide à l'intention par IA, mais
  voir le brevet Sony, §2).

**Q8. Format des conditions de dialogue et de quête.**
- *Recommandé* : expressions typées en données plus fonctions Rust enregistrées par nom
  stable ; pas de langage embarqué.
- Autre : seulement des fonctions Rust, sans expression en données (plus rapide, moins
  accessible à un non-programmeur).
- Autre : un petit langage d'expressions à nous, plus riche.

**Q9. Dialogue : adopter le langage de Yarn Spinner ou un format à nous ?**
- *Recommandé* : un format à nous, dans le format de scène (versions et migration), avec un
  convertisseur depuis Yarn si le mainteneur le veut ; la licence de l'adaptation Bevy n'est
  pas confirmée.
- Autre : le langage de Yarn tel quel, si sa licence entre dans `deny.toml`.
- Autre : un format à nous seulement, sans convertisseur.

**Q10. Les brevets de cette étude.**
- *Recommandé* : un conseil lit, avant les designs de P7, les revendications de
  US 11847433 (rechargement à chaud), CA 3056269 et son équivalent américain (caméra), et les
  demandes de sauvegarde partagée de Sony.
- Autre : les lire au moment du design de chaque mécanique.
- Autre : ne pas les lire et écarter les fonctions concernées.

---

## 12. Ce qui n'est pas vérifié

- **Aucune revendication de brevet lue en entier.** Les pages de brevet ouvertes étaient
  tronquées (au-delà de 100 000 caractères). Les statuts « actif » et les dates
  d'expiration viennent de Google Patents, qui les donne pour de simples suppositions.
- **Équivalents américains** du brevet de caméra de Unity : non cherchés.
- **Brevets de capacités et d'effets, de tests rejoués** : une recherche chacun, sans
  résultat ; cela ne prouve pas leur absence.
- **Licences** de `hot-lib-reloader`, `libloading`, Fyrox, `abi_stable`, `stabby`, `xabi`,
  `bevy_enhanced_input`, `bevy_yarnspinner`, `cargo-nextest`, de l'outil en ligne de commande
  de Dioxus et de `gilrs`/SDL3 : de mémoire ou non lues.
- **Maturité réelle de Subsecond en 0.18 de Bevy** : aucune note de version lue sur le
  sujet.
- **Chiffres** : les 500 ms de ThinLink n'ont pas de matériel ; les temps d'édition de liens
  viennent de l'auteur de `wild`, d'un tableau de l'auteur de `mold` et d'un résumé
  intermédiaire ; le gain de Cranelift vient de pages d'objectifs du projet Rust ; aucun
  n'est une mesure de notre moteur.
- **Règles de plateformes** : la règle 2.5.2 d'Apple n'est pas lue dans son texte officiel ;
  les restrictions des consoles viennent d'un vendeur de moteur de scripts, pas des
  documents officiels sous accord de confidentialité ; Android, iCloud, PlayStation, Switch,
  GameInput : non lus.
- **Wasmtime sur iOS et consoles** : niveau 3 pour iOS (source) ; l'utilité de Pulley pour
  des modules chargés sur appareil est une question posée sur le canal de discussion du
  projet, sans réponse trouvée.
- **Talk de Nesky** : le contenu des 50 points n'est pas lu ; **talks de saut et de
  sensation de contrôle** : cités de mémoire, non vérifiés.
- **Inventaire** : aucune source solide trouvée, la section est une inférence.
- **Quêtes** : le talk de Tim Cain n'est pas confirmé (miroir de wiki).
- **Windows : verrouillage des bibliothèques chargées** : pratique courante, non lue dans
  une source.
- **Limites de stockage Xbox** (16 Mo par blob, 256 Mo par joueur) : traduction non
  officielle.
- **Le coût de `panic=unwind`** n'est pas dans mes sources.
- Aucune recherche refusée pour cause de limite ; je me suis arrêté au budget (40 appels).
