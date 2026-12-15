# core — 3. Architecture … 3.4 `t3dd_collections` : tables, noms, files, anneaux, petits conteneurs
Index : [core.md](../core.md)

## 3. Architecture

### 3.1 Les crates du socle

```text
couche 0  t3dd_base         handles, identifiants, temps, erreurs,       (std ; une seule dépendance tierce : quanta, Q-D1 revue)
                            noms et hôtes des modules (KnownModule)
          t3dd_math         maths communes                                (base ; glam, wide)
          t3dd_alloc        allocateur global, arènas, tampons, pools,    (base ; mimalloc, bumpalo, memory-stats ;
                            étiquettes, pression, retour au système        lecture de la machine : §6.3)
          t3dd_collections  tables, noms internés, files et anneaux,     (base, alloc ; hashbrown,
                            petits conteneurs, empreinte de contenu        crossbeam-queue, rtrb, boxcar, arrayvec)
          t3dd_journal          journal du moteur, sans allocation ni dispute  (base, collections)
          t3dd_profiling    livré en P0
          t3dd_topology     ordonnanceur.md
          t3dd_user_folders dossiers de la personne, lus une fois    (std seule ; amendement 79)
couche 1  t3dd_module       descripteurs, annuaire et cycle de vie des modules (tasks, ecs, frame, command, settings)
          …                 tasks, ecs, reflect, frame, command, settings, scene : leurs designs
couche 5  t3dd_engine       façade : socle + modules que le jeu lui passe (socle seul ; getrandom)
          t3dd_project      outil : liste des modules d'un jeu, catalogue, preuves (jamais dans un hôte)
```

Quatre crates s'ajoutent au découpage provisoire (DEC-015), chacune pour une raison
chiffrable ; le mainteneur les a acceptées (DEC-108, question 4 du §13) :

| Crate demandée | Couche | Pourquoi une crate à part |
|----------------|:---:|---------------------------|
| `t3dd_collections` | 0 | le brief demande de placer « hachage, adressage par contenu, noms internés, conteneurs propres au moteur » (§3.8) ; ils ont des dépendances (hashbrown, crossbeam-queue) que `t3dd_base` ne doit pas porter : `t3dd_base` ne garde qu'une dépendance tierce, `quanta` (Q-D1, §3.3), donc sa recompilation, qui touche tout le moteur (mesure « socle », `BLD-F1`), reste la plus courte possible |
| `t3dd_journal` | 0 | le journal du moteur dépend des anneaux de `t3dd_collections` ; le mettre dans `t3dd_base` créerait un cycle. Une crate à part permet aussi un lot à part (§14) |
| `t3dd_module` | 1 | les modules vivent de la couche 1 (`scene`) à la couche 5 (`link`, à côté de la façade) et aucun ne peut dépendre de la façade ; le contrat qu'ils implémentent doit vivre plus bas, à la plus basse couche où vit un module, là où il peut nommer le monde, l'ordonnanceur, les commandes et les réglages qu'un module reçoit au démarrage |
| `t3dd_project` | 5 (outil) | les commandes `project.module.*` servent un jeu hors du dépôt du moteur : leur logique (lecture de `cargo metadata`, génération, preuve de présence) ne doit entrer dans aucun hôte ; l'outil `t3dd` la lie (`commandes.md` §3.1) |
| `t3dd_user_folders` | 0 | la règle des dossiers de la personne est lue par la façade et par l'outillage, qui ne lie pas la façade (`workspace.md` amendement 45) ; ni le registre, ni la base, ni la plateforme ne doivent la porter (amendement 79, point 2) |

Graphe dans la couche 0, sans cycle : `t3dd_base` ← `t3dd_alloc` ← `t3dd_collections` ←
`t3dd_journal` ; `t3dd_base` ← `t3dd_math`, et rien d'autre du moteur sous les maths
(amendement 2 : les maths calculent les courbes de transfert dont `t3dd_base` possède le nom,
§3.13). Aucune de ces crates n'a de
script de build (DEC-094) ; leurs dépendances tierces en ont (`libmimalloc-sys`, `blake3` :
§10).

### 3.2 Module au choix ou socle (DEC-101)

**Le socle est toujours présent ; tout le reste est un module.** Le socle est ce dont tout
dépend et sans quoi aucun projet ne tourne, même un serveur sans fenêtre :

| Partie du socle | Crates | Pourquoi elle ne peut pas être un module |
|-----------------|--------|------------------------------------------|
| types de base, mémoire, maths, collections, journal du moteur, profilage, topologie | toute la couche 0 | chaque crate du moteur en dépend |
| tâches, ECS, réflexion, frame, commandes (avec l'historique d'annulation générique), réglages | `t3dd_tasks`, `t3dd_ecs`, `t3dd_ecs_macros`, `t3dd_reflect`, `t3dd_reflect_macros`, `t3dd_frame`, `t3dd_command`, `t3dd_command_macros`, `t3dd_settings`, `t3dd_settings_macros` (`reglages.md` §3.2) | un projet sans eux n'a ni monde, ni boucle, ni pilotage (règles n°3 et n°4) |
| le contrat des modules et la façade | `t3dd_module`, `t3dd_engine` | ce sont eux qui assemblent les modules |

**Tout ce qui n'est pas dans cette table et qui tourne dans un hôte est un module**, y
compris la fenêtre et le GPU : un serveur de jeu sans rendu ne les prend pas. En P1, deux
modules :

- **`link`** (`t3dd_link`, couche 5), le point d'entrée par lequel un outil pilote un hôte
  (`commandes.md` §3.2) : pris par défaut **avec la marque `test`** (ci-dessous, DEC-113 ;
  `commandes.md` §3.2.3) : présent et allumé au lancement d'un hôte de développement,
  présent et éteint au lancement d'un jeu préparé en sortie « test », absent d'un jeu
  préparé en sortie « production » ;
- **`scene`** (`t3dd_scene`, couche 1), le document de scène : **module au choix, actif par
  défaut**, hôtes `editor`, `tool`, `game` et `server` (tour d'accord final, point 11 ; `server`
  depuis DEC-136 : un serveur dédié charge ses niveaux, `scene.md` §3.2),
  comme le mainteneur l'a décidé (question 1 de `scene.md`, DEC-108). Un serveur ou
  un jeu qui ne charge que des données cuites (P4) peut s'en passer. Le domaine de commandes
  `scene` lui appartient ; l'historique d'annulation générique (`history.*`) reste au socle,
  dans `t3dd_command`.

**Un module présent en développement et absent du jeu livré** (`scene.md`, attente 3 ; la
conception revient à ce design, la commande de préparation d'un jeu livré à
`application-native.md` en P7). Le mainteneur a retenu une marque par module, posée par
commande (DEC-108, question 9 du §13). Elle sert aussi les **deux sorties d'un jeu livré**,
« test » et « production » (DEC-113, `commandes.md` §3.2.3) : en « test », le pilotage
(`link`) est présent, éteint au lancement, avec les explications des commandes ; en
« production », il est retiré avec elles, pour que le jeu reste léger.

La marque d'un module pris, `only_in`, a trois valeurs :

| Marque | Développement (outil `t3dd`, éditeur) | Jeu livré, sortie « test » | Jeu livré, sortie « production » |
|--------|:---:|:---:|:---:|
| `all` (défaut) | présent | présent | présent |
| `test` | présent | présent | **absent** |
| `development` | présent | **absent** | **absent** |

Le choix est une donnée du manifeste du jeu, comme tout choix de module : la dépendance
Cargo d'un module marqué y est **facultative** et rattachée à une option du jeu.
Deux options : **`t3dd-development`**, active pour tout build de développement ;
**`t3dd-test`**, que `t3dd-development` implique et que la préparation en
sortie « test » active seule. La sortie « production » n'active aucune des deux. **Où le build
de développement l'active** (amendement 25 point 270, demandé par `workspace.md` amendement
32) : `project.create` écrit `t3dd-development` parmi les options par défaut du manifeste du jeu
(`[features] default`) : `cargo run` et `cargo build` dans le dossier du jeu construisent la
sortie de développement, sans outil entre Cargo et le développeur (et `dev-dynamic` s'y pose au
même endroit, `workspace.md` amendement 32) ; la préparation des sorties « test » et
« production » construit **sans les options par défaut** (`--no-default-features`, puis
`--features t3dd-test` pour « test »), et `project.module.check_presence` le prouve sur le
binaire préparé (la marque de construction porte les options) : un jeu préparé par le moteur
n'est jamais un build par défaut ; un binaire construit à la main par `cargo build` est une
sortie de développement, que les filets de `workspace.md` amendement 32 refusent comme sortie
livrée (point 271, n2). Un module
marqué `development` dépend de `t3dd-development`, un module marqué `test` de `t3dd-test`.
L'auteur choisit la sortie à chaque préparation (P7). DEC-113 veut aussi qu'il puisse
« ajuster module par module » : **tranché par le mainteneur (DEC-224, question 17 (a))**,
il ajuste en changeant la marque d'un module dans le projet, par `project.module.set` (§9) ou
par la fenêtre des modules de l'éditeur (DEC-110, §9 « Dans l'éditeur »), et non par une
option de préparation propre à chaque module.

**La marque par défaut d'un module à sa prise.** Un module peut la déclarer dans son
manifeste, `default-only-in` (§3.6, point 1) ; `link` y écrit `test`. `project.create` et
`project.module.add` sans `only_in` l'appliquent ; à défaut de la clé, `all`.

| Ce qui le porte | Comment |
|-----------------|---------|
| le manifeste du jeu | `project.module.add {"name": "scene", "only_in": "development"}` écrit la dépendance en `optional = true` et l'ajoute à l'option `t3dd-development` ; `only_in: "test"` l'ajoute à `t3dd-test` ; `project.module.set {"name", "only_in"}` fait passer un module déjà pris d'une marque à l'autre |
| la liste générée | `project.module.generate` écrit l'entrée de ce module sous `#[cfg(feature = "t3dd-development")]` ou `#[cfg(feature = "t3dd-test")]` ; l'annuaire, lui, le nomme toujours (une commande `scene.*` dans un jeu livré répond « module absent », pas « commande inconnue ») |
| la preuve | `project.module.check_presence` sur le binaire livré : il lit dans le binaire la marque de construction (§3.6 : modules présents et options avec lesquelles il a été construit), puis le graphe résolu pour ces options ; un module marqué est absent **sans** son option, présent avec ; la réponse dit aussi si les **textes des commandes** sont présents ou absents (ligne suivante) |
| ce qui n'est pas un module : les explications des commandes | `commandes.md` (§3.2.3) les rattache à **`t3dd-test`** : cette option du jeu active l'option `descriptions` de `t3dd_reflect`. Elles sont donc présentes en développement et en sortie « test », absentes en sortie « production » ; la marque de construction le porte, et `project.module.check_presence` le rend (« textes : présents » ou « absents ») |
| le jeu livré | la sortie « production » n'est jamais construite avec l'une des deux options, la sortie « test » seulement avec `t3dd-test` (P7) ; la règle DEC-099, précisée par DEC-117, tient : les deux options compilent sur les trois systèmes, aucune n'est propre à une plateforme |
| `crate-graph` et `project.module.check` | refusent qu'un module marqué `development` soit requis (`requires`) par un module marqué `test` ou `all`, et qu'un module marqué `test` soit requis par un module marqué `all` |

Pourquoi une option du jeu et pas un profil de compilation : un profil de Cargo ne règle que
la compilation (optimisation, informations de débogage, édition de liens…) et ne choisit
aucune dépendance ni option (référence des profils de Cargo,
https://doc.rust-lang.org/cargo/reference/profiles.html, section « Profile settings », lue le
2026-11-17). Une dépendance facultative, elle, n'est compilée que si une option l'active
(https://doc.rust-lang.org/cargo/reference/features.html, « Optional dependencies », même
date) ; elle se lit dans le manifeste, se vérifie par `cargo metadata`, dont le graphe résolu
ne liste pas une dépendance facultative inactive et qui prend les options du jeu
(`--features`, `--no-default-features`) et sa cible (`--filter-platform`), mais aucun profil
(https://doc.rust-lang.org/cargo/commands/cargo-metadata.html, même date) ; elle ne demande
aucun script de build.

**Ce qui changerait si ces faits changeaient.** Le mécanisme repose sur trois faits de
Cargo : (1) une dépendance facultative inactive n'est ni compilée ni dans le graphe résolu ;
(2) les options s'unifient entre paquets construits **dans une même invocation**
(https://doc.rust-lang.org/cargo/reference/resolver.html, « Features », même date) : le jeu
livré se construit donc seul, jamais avec `--workspace` à côté d'un outil qui active
`t3dd-development` ou `t3dd-test` ; (3) le profil ne choisit pas de dépendance. Si (1)
changeait, la preuve passerait à la marque inscrite dans le binaire seule (§3.6) ; si (2)
s'élargissait, la commande de préparation de P7 garderait une invocation par jeu et par
sortie, ce qu'elle fait déjà ; si (3) changeait (des dépendances par profil), le profil
pourrait remplacer les options, sans rien changer pour l'auteur, qui ne voit que la marque
`only_in` d'un module.

**Les outils ne sont pas des modules.** `t3dd_cli`, `t3dd_mcp` et `t3dd_utcp` vivent dans le
programme `t3dd`, jamais dans un hôte (`commandes.md` §3.1) ; de même `t3dd_cook`,
`t3dd_import`, `t3dd_bundle`, `t3dd_export_web`, `t3dd_project` et `xtask`. Ils déclarent l'hôte « outil » et
`crate-graph` refuse qu'ils entrent dans le graphe d'un jeu. L'éditeur et ses outils
déclarent l'hôte « éditeur ».

**Le jeu de modules actifs par défaut** d'un nouveau projet n'est **écrit nulle part à la
main** : c'est l'ensemble des crates de module dont les métadonnées portent
`active-by-default = true` pour l'hôte « jeu ». Chaque design dit si son module l'est, et
pourquoi (gabarit, §3). Ce que ce jeu doit contenir est une **décision de produit** du
mainteneur, prise le 2026-11-17 : la liste conseillée, **plus la lumière indirecte**
(DEC-112, question 6 du §13). La table ci-dessous est la liste décidée ; chaque design
qu'elle nomme pose `active-by-default = true` sur son module, et sa relecture de conformité
le vérifie contre cette table. Un module qui n'est pas dans la table n'est pas pris par
défaut, sauf amendement de ce design.

| Pris par défaut dans un nouveau projet (hôte « jeu ») | Design qui pose `active-by-default = true` | Chantier |
|--------------------------------------------------------|---------------------------------------------|:---:|
| document de scène (`scene`) | `scene.md` | P1 |
| pilotage par un outil (`link`), marque `test` (§3.2 ci-dessus) | `commandes.md` | P1 |
| fenêtre, entrées, présentation : les modules `window`, `input` et `present` | `presentation.md` | P2 |
| outils de faible latence des fabricants (`vendor_latency`), chargés par le pilote, jamais liés (DEC-154, DEC-156) ; l'outil du fabricant quand le pilote l'offre, notre pilote de rythme sinon (DEC-251, question 2 de `presentation.md`) | `presentation.md` | P2 |
| carte graphique et son backend de la plateforme | `gpu.md` | P2 |
| répartiteur entre processeur et carte graphique (`offload`) | `gpu.md` | P2 |
| shaders | `shaders-et-pipelines.md` | P2 |
| rendu et géométrie | `renderer.md` | P3 |
| matériaux et éclairage | `eclairage.md` | P3 |
| mise à l'échelle de l'image | `upscaling.md` | P3 |
| niveaux de rendu | `niveaux-de-rendu.md` | P3 |
| ombres | `ombres.md` | P3c |
| ciel | `ciel-et-atmosphere.md` | P3c |
| image finale | `image-finale.md` | P3c |
| entrées (`input`) : dans « fenêtre, entrées, présentation » ci-dessus, nom fixé à la troisième passe | `presentation.md` | P2 |
| interface des jeux : `ui`, avec `ui_text` (la pile de texte) et `ui_access` (l'accessibilité, dont l'arbre n'est construit que quand une technologie d'assistance se connecte), troisième passe (DEC-192, §3.16) | `interface-de-jeu.md` | P3b |
| assets, lecture des fichiers, chargement progressif | `assets.md`, `io-et-streaming.md` | P4 |
| physique | `physique.md` | P5 |
| animation | `animation.md` | P6b |
| son | `audio.md` | P6b |
| code de jeu | `code-de-jeu.md` | P7 |
| **caméra de base** (`camera`) et **sauvegarde** (`save`), troisième passe (DEC-205) ; les entrées sont dans « fenêtre, entrées, présentation » | `mecaniques-de-jeu.md` | P7 |
| **effets visuels** : `effects` (la simulation) et `effects_render` (leur rendu), troisième passe (DEC-202, T-EFX-27) ; hôtes `game` et `editor`, **jamais `server`** : le serveur dédié n'en embarque aucun | designs des effets (P6b) | P6b |
| **lumière indirecte** (module de `t3dd_gi`) | `illumination-globale.md` | P10 |
| **réseau** (`net`) (DEC-136, DEC-147, §3.12) ; `server` (P9b) n'y est pas ; `project.module.suggest` conseille de retirer `net` à un jeu qui ne s'en sert pas | `reseau.md` | P9 |
| **navigation** (`nav`) et **personnages non joueurs** (`npc`), seconde passe : l'étude `etude-pnj-navigation.md` (§8) les met dans un nouveau projet ; un jeu sans personnage les retire, et `project.module.suggest` le lui dit | designs de P6d (DEC-170) | P6d |

**Modules au choix connus, hors du jeu par défaut** (seconde passe, 2026-11-18). Ces modules
n'existent pas encore ; leur nom est réservé dans l'annuaire dès qu'une crate le porte, et
leur design pose `active-by-default = false`. Les noms sont des identifiants du code, donc en
anglais (`07-conventions-rust.md`) ; les études les écrivaient en français (`pnj`, `foule`,
`pnj-langage`), la correspondance est dans la colonne de gauche. Ils sont **alignés sur les domaines
réservés** par `commandes.md` (accord de la seconde passe ; `commandes.md` §9.3 s'aligne sur cette
liste, mot pour mot) : `anim` (l'animation), `audio` (le son), `npc`, `nav`, `crowd`, `debug` (avec
`inspect`, `trace`, `replay`), `console`, `render` (le rendu), `net` (le réseau), `ui` (l'interface des
jeux), `effects` (les effets visuels), `input` (les entrées), `water` (l'eau), `traffic` (la
circulation), `editor` (l'éditeur, hôte `editor` seulement) ; un module porte le nom de son domaine
(les six derniers ajoutés à la troisième passe, §3.16 ; `commandes.md` les reprend). **Une exception,
la cession** : le domaine `world` reste **au socle** ; le module `world` (les grands mondes) ne prend que
les sous-domaines que le socle lui cède, `world.cell`, `world.source`, `world.layer`, `world.seed` et
`world.delta`, par la table `CEDED_SUBDOMAINS` de `commandes.md` §3.18.1 ; un autre sous-domaine de
`world` qu'un module voudrait prendre est refusé.

| Module (nom de l'étude) | Pourquoi hors du défaut | Marque par défaut à la prise | Chantier |
|-------------------------|-------------------------|:---:|:---:|
| `console`, la console de commandes du jeu (DEC-144) | présente dans la sortie « test », absente du jeu livré en « production » ; un jeu qui la veut chez ses joueurs change sa marque et la protège par un droit | `test` | P3b |
| `debug`, les outils de débogage, qui possède aussi les domaines `inspect`, `trace` et `replay` (DEC-144, §3.15) | rien de ses outils n'entre dans un jeu de production | `test` | P3b |
| `npc_behaviors`, les comportements de base des PNJ (patrouiller, suivre, fuir, garder une zone, errer), livrés aussi en exemples à copier (DEC-190 ; le jeu écrit les siens, en Rust ou en données) | éteint même pris : le moteur n'impose aucun comportement | `all` | P6d |
| `crowd` (`foule`), `npc_language` (`pnj-langage`, éteint même pris : DEC-172) | une foule et un personnage à modèle de langage sont des choix de jeu ; `npc_language` est mis en œuvre après P8c | `all` | P6d, P8c |
| `motion_matching`, `ik`, `face`, `crowd_anim`, `anim_learned` (éteint même pris : DEC-180) | autour du module `anim` (l'animation, nom aligné sur son domaine), pris par défaut, chacun pour les jeux qui en ont besoin | `all` | P6b, P8c |
| `vehicle`, `destruction`, `cloth`, `fluids` (DEC-176, DEC-174) | autour du module de physique, pris par défaut | `all` | P5, P6b |
| `film`, `usd`, `gltf`, `cad`, `bim`, `broadcast`, `st2110`, `ndi`, `sdi`, `genlock`, `xr`, `ar` (DEC-177, DEC-182, DEC-184) | usages hors jeu : un jeu qui ne les choisit pas ne les paie pas (DEC-101) ; ceux qui demandent un matériel sont **bloqués** là où il manque (ci-dessous) | `all` | P2, P3, P4, P6e, P7, P9c, P11 |
| `editor`, les commandes et outils de l'éditeur (DEC-207), troisième passe | **jamais dans un jeu** : hôte `editor` seulement ; seule une vue de débogage en lecture seule reste dans `debug` | `development` | P3b, P8 |
| `ui_debug` (le mode immédiat, seulement pour le débogage, DEC-030, DEC-192) et `ui_vector` (le dessin vectoriel par Vello, jamais sur le chemin du jeu, DEC-192), troisième passe | rien de l'un ni de l'autre n'est sur le chemin d'un jeu | `test` pour `ui_debug`, `all` pour `ui_vector` | P3b |
| `effects_tools`, les outils d'auteur des effets (DEC-202), troisième passe | hôte `editor` seulement | `all` | P6b |
| `world` (le chargement par cellules ; sous-domaines cédés seulement, ci-dessus), `water` (l'eau), `traffic` (la circulation), `world_gen` (l'assemblage par règles de voisinage, DEC-196), `geo` (3D Tiles, DEC-198), troisième passe | un jeu qui tient dans une scène ne les paie pas ; `project.module.suggest` propose `world` quand une scène dépasse sa taille | `all` | P6, P11 |
| `inventory`, `dialogue`, `quest`, `ability`, troisième passe (DEC-205) | éteints, proposés par le moteur quand une scène en a besoin (`project.module.suggest`) | `all` | P7 |
| `code_reload`, le rechargement du code de jeu sur le poste (DEC-203), troisième passe | **jamais dans un jeu livré** (T-NON-42) : hôtes `editor` et `tool`, plateformes de bureau seulement ; `mods` (WebAssembly, P7) à part | `development` | P7 |

**Un module présent mais bloqué** (DEC-142). Un module peut déclarer les capacités du matériel
ou du système dont il a besoin, par des **faits** (`needs = ["xr.runtime"]`, clé de son
manifeste, §3.6). Au démarrage, et à chaque changement d'un de ces faits, l'hôte des modules
les lit ; s'il en manque un, le module est **bloqué** : il est dans le binaire, il se lit par
`module.list` et `module.describe` avec la capacité qui manque et sa raison, et `module.enable`
le refuse par `module.blocked {capability, reason}`. Il n'est jamais retiré en silence ; il
s'allume de lui-même quand le fait apparaît (un casque branché, un pilote mis à jour), si son
état demandé est « allumé ». Test : `blocked_module_says_why` (§12).

Ce qu'un module de la table requiert (`requires`, le render graph par exemple) vient avec
lui : `project.create` prend les modules requis comme `project.module.add`. Laissés hors du
défaut, avec la raison : la table de la question 6 du §13 (la lumière indirecte en sort,
DEC-112).

**La lumière indirecte, d'ici P10.** Son module n'existe qu'en P10 ; d'ici là, aucune crate
ne porte encore `active-by-default` pour elle, et c'est **la ligne de la table ci-dessus qui
la nomme** dans la liste par défaut. Son design, `illumination-globale.md`, pose
`active-by-default = true` et dit le coût du module éteint et son poids (DEC-112). Un projet
créé avant l'arrivée d'un module de la table ne peut pas le prendre (il n'y a pas de crate à
dépendre) : `project.module.suggest` le signale ensuite, comme « pris par défaut dans un
nouveau projet, absent de celui-ci », à titre d'information ; l'auteur l'ajoute d'une
commande, ou d'un clic dans la fenêtre des modules (DEC-110) ; l'outil ne l'ajoute jamais de
lui-même (tranché par le mainteneur, DEC-224, question 18 (a)). Il en va de même des autres
modules de la table tant que leur chantier n'est pas livré.
### 3.3 `t3dd_base` : handles, identifiants, temps, erreurs

`t3dd_base` n'a **aucune dépendance du moteur**, et **une seule dépendance tierce** :
`quanta`, la source du **chronomètre rapide d'un fil** (`ThreadStopwatch`), retenue par la mesure
(Q-D1, ci-dessous et §12 ; revue par l'amendement 3, DEC-228 : `quanta` n'est plus la source de
l'horloge monotone, sauf dans le navigateur, §3.16 point 8). La
demande du banc la plaçait là (« quelle source de temps sous `t3dd_base` ? ») ; jusqu'à la
mesure, `t3dd_base` n'avait que la bibliothèque standard. Ce que cela coûte : `quanta` 0.13.0
et ce qu'il tire sur la cible (`libc`, `portable-atomic` ; `raw-cpuid` sur x86, `windows-sys`
sous Windows ; pour le navigateur `web-sys`, `js-sys` et `wasm-bindgen` avec ses macros, donc
`syn` ; pour WASI `wasip1` et `wasip2`), compilés une fois ; ils ne changent jamais avec le code du moteur, donc
n'ajoutent rien à une recompilation incrémentale ; la mesure « socle » de §12 le dira.

- **Handle générationnel.** `RawHandle { index: u32, generation: NonZeroU32 }`, 8 octets,
  `Option<RawHandle>` aussi (niche). Un emplacement dont la génération atteindrait
  `u32::MAX` est **retiré** au lieu de reboucler : aucune référence périmée ne peut redevenir
  valide (pas d'ABA), au prix d'un emplacement perdu tous les 4 milliards de réutilisations.
  Forme textuelle stable : `<index>v<génération>` en décimal (`17v3`), analysée sans
  allocation. Les handles typés se déclarent par une macro déclarative, `define_handle!`, qui
  produit un type concret par usage (`EntityHandle` dans `ecs.md`, par exemple) : aucune API
  publique générique sur le type pointé (D14).
- **Identifiant stable.** `StableId(u128)` : 64 bits de **graine de session**, puis 64 bits
  de rang. `t3dd_base` ne tire aucun hasard. Une source, `IdSource { seed, next }`, est une
  valeur ordinaire, sans atomique, instanciable et restaurable : son propriétaire la fait
  avancer, son état se sauve et se restaure. Elle ne se partage pas : deux créateurs
  parallèles reçoivent chacun une plage disjointe (`split`), dans un ordre fixé par
  l'appelant, jamais par l'horloge. Ce qui l'emploie (le contexte d'une commande, un script
  rejoué) est dit par `commandes.md` et `scene.md` ;
  **un script rejoué installe la sienne** (sa graine et son rang sont dans l'en-tête du
  script, `commandes.md` §3.8.3), donc rejouer depuis le même document redonne les mêmes
  identifiants. La graine de la session est fixée par le réglage `id.session_seed` ; à
  défaut, **la façade** la tire de l'entropie du système au démarrage (`getrandom` est une
  dépendance de `t3dd_engine`, jamais de `t3dd_base`, qui n'a que `quanta`).
  **Forme textuelle** (tour d'accord final, point 13) : 16 chiffres hexadécimaux minuscules,
  un tiret, 16 chiffres (`<part de session>-<rang>`, par exemple
  `3f2a9c0d81e4b7a2-0000000000000017`), stable d'une version à l'autre, lue et écrite sans
  allocation. **Le bit de poids fort de la part de session** distingue deux familles qui ne
  peuvent jamais se rencontrer : **0** pour une identité **tirée** (graine tirée de
  l'entropie ou fixée par réglage : la façade force ce bit à 0, et le réglage refuse une
  graine qui l'a à 1) ; **1** pour une identité **dérivée** (calculée à partir d'autres
  identités, par exemple par `ContentHasher` sur une chaîne d'identifiants, `scene.md` §3.8).
  Unique sans coordination entre machines (probabilité de collision entre deux graines
  tirées : 2⁻⁶³, puisqu'un bit est fixé), jamais réutilisé. Créer un `StableId` n'est **jamais sur le chemin d'une
  frame** : les objets du jeu en cours d'exécution ont des handles ; les identifiants
  stables sont ceux des objets d'un document (chargement, édition, commandes à la
  frontière, dans l'ordre total des commandes) ; aucun compteur partagé, donc aucune
  dispute.
- **Compteur de session.** `SessionCounter` : un entier monotone, à un seul propriétaire
  (numéros d'invocation, numéros d'enregistrements du journal), sans atomique ; celui qui
  doit être lu par d'autres threads le publie lui-même.
- **Temps.** Tout temps du moteur est un entier de nanosecondes : `Nanos(u64)` (instant
  depuis le démarrage, horloge monotone), `NanoDuration(u64)`, `FrameIndex(u64)`,
  `TickIndex(u64)`. **`TrackId(u16)`**, l'identifiant d'une piste, vit aussi ici (demande de
  `commandes.md` `1a9ad54` : `t3dd_command` le nomme sans dépendre de `t3dd_frame`) ; son sens
  et son allocation restent à `frame.md`. Aucun temps n'est accumulé en flottant : un rejeu à pas fixe reste exact
  (EX-11 de `core-boucle-de-frame`). **Deux horloges, chacune pour ce qu'elle tient**
  (amendement 3, DEC-228, Q-D1 revue) :
  - **`MonotonicClock`, l'horloge des instants**, lit **`std::time::Instant`**. C'est l'horloge
    de **tout instant comparé ou trié entre fils** : l'instant d'un enregistrement du journal
    (§3.5), d'un événement, d'une image, `WallClock::sample` (§3.13), tout `Nanos`. Une lecture
    prise sur un fil après qu'un autre fil a publié la sienne n'est jamais plus petite : la
    bibliothèque standard s'appuie sur l'horloge monotone du système (`clock_gettime` avec
    `CLOCK_UPTIME_RAW` sur les systèmes d'Apple, `CLOCK_MONOTONIC` sous Linux, Android et WASI,
    `QueryPerformanceCounter` sous Windows : https://doc.rust-lang.org/std/time/struct.Instant.html,
    « Underlying System calls » et « Monotonicity », lu le 2026-11-20), et l'essai de DEC-228 n'y
    trouve aucun recul. Coût : **environ 17 ns** par lecture sur la machine de mesure (17,28 ns,
    écart interquartile 0,14 ns, `prep-memoire` D1). `start` ne fait plus d'étalonnage : il prend
    l'origine de `Nanos`. Exception : dans le navigateur (`wasm32-unknown-unknown`), où
    `std::time::Instant::now` panique, `MonotonicClock` lit `quanta` sur l'horloge de la page
    (§3.16 point 8).
  - **`ThreadStopwatch`, le chronomètre d'un fil**, lit **`quanta`** (`quanta::Instant::now()`,
    `default-features = false`) : **1,29 ns** par lecture (écart interquartile 0,05 ns), 13,4 fois
    moins cher que `std`, hors du bruit (`prep-memoire` D1, §12). Il ne mesure **qu'une durée sur le
    fil qui l'a lancé** : profilage, chronos internes, une boucle d'attente bornée en temps. Il ne
    rend **jamais un instant**, seulement des `NanoDuration`, et **son type n'est ni `Send` ni
    `Sync`** (un champ `PhantomData<Rc<()>>`, en Rust sûr) : le compilateur refuse de le passer
    ou de le partager à un autre fil, donc deux de ses lectures prises sur deux fils ne peuvent pas
    être comparées. Une durée, elle, se publie librement : elle a le même sens sur tous les fils.
  - **Pourquoi pas `quanta` partout** (Q-D1, première réponse) : sur la machine de mesure, `quanta`
    lit le compteur système du processeur (registre `cntvct_el0`, `src/clocks/counter.rs`) **sans
    barrière**. Le processeur peut lire ce registre avant les accès mémoire qui le précèdent dans le
    programme : l'architecture ARM demande une barrière d'instructions (`isb`) avant la lecture, ou
    le registre auto-synchronisé `cntvctss_el0` d'Armv8.6 (FEAT_ECV), pour l'ordonner (série de
    correctifs du noyau Linux pour Armv8.6, « removing the need for an ISB »,
    https://lkml.iu.edu/hypermail/linux/kernel/2108.1/01019.html, lue le 2026-11-20). Même chose sur x86-64 : `rdtsc` « n'est pas une instruction sérialisante », il faut
    un `lfence` avant (https://www.felixcloutier.com/x86/rdtsc, lu le 2026-11-20). Mesuré (essai de
    DEC-228, 8 fils × 100 000 lectures, `release`) : une lecture prise sur un fil sortait plus petite
    qu'une lecture **publiée avant elle** par un autre fil **61 760 et 64 825 fois** sur deux essais,
    **jusqu'à 959 ns** ; sur un même fil, aucun recul. La première mesure de `prep-memoire` (0 recul
    sur 10⁸ appels) ne comparait que des lectures d'un même fil (chaque fil à sa lecture
    précédente : `bench/prep-memoire/kernels/src/part_d.rs`, fonction `monotony`). Ajouter la barrière demanderait de
    l'assembleur en ligne, donc `unsafe` et une crate-frontière, refusées (DEC-083, DEC-228).
  **L'étalonnage de `quanta` se fait au premier appel, une fois par processus** : au moins 500 tours
  d'une microseconde, au plus 200 ms (constantes de `src/lib.rs`) ; la façade le déclenche par
  `ThreadStopwatch::calibrate()` à la première étape du démarrage (§3.7), avant tout fil du moteur,
  jamais dans une frame, et `bench/demarrage` en publie la durée. Sur une cible sans compteur,
  `quanta` retombe de lui-même sur l'horloge du système. Seul `t3dd_base` nomme `quanta` : aucune
  autre crate ne la met dans son manifeste, sans quoi un `quanta::Instant`, lui `Send`, pourrait
  passer d'un fil à l'autre (revue de conformité).
  **L'heure du monde**, pour l'audit et les fichiers (`commandes.md`), est un autre type,
  `UtcTime(i64)` (nanosecondes depuis l'époque Unix, en temps universel), lue par
  `UtcClock::now()` (`std::time::SystemTime`), forme textuelle RFC 3339. Elle ne sert jamais
  à ordonner ni à mesurer une durée, et n'est jamais lue dans une frame. Ce que les types de
  temps signifient dans une frame (pas fixe, interpolation, pause) : `frame.md`.
- **Temps du film et de la vidéo** (seconde passe, DEC-181 ; détail et raisons : §3.13).
  `Rate` est une **cadence rationnelle**, numérateur et dénominateur entiers
  (`24000/1001`, `120/1`), toujours rangée sous sa forme réduite ; `RationalTime` est un
  instant ou une durée comptée en images d'une cadence (un entier et une `Rate`) ;
  `Timecode` est un code temporel heures, minutes, secondes, images, **avec ou sans images
  sautées** ; `WallTime` est une lecture de l'**horloge murale**, prise au même instant que
  l'horloge monotone, à côté de `Nanos`, qui reste le temps du moteur. Aucun de ces types
  n'accumule de flottant.
- **Couleur et lumière déclarables** (seconde passe, DEC-181 ; §3.13). `ColorSpace` nomme un
  espace colorimétrique (une étiquette, sans calcul : les conversions sont à `t3dd_math`,
  P3c) ; `PhotometricUnit` nomme une unité de lumière (lumen, candela, lux, nit,
  exposition). La réflexion de `ecs.md` les porte sur un champ, comme elle porte déjà une
  unité et des bornes.
- **Réservés, sans code en P1** (seconde passe) : `CompactHandle`, un handle de 32 bits pour
  les tables chaudes, n'entre que si le banc de pool le justifie (T-CPU-11, DEC-154, §12) ;
  sa forme textuelle reprend `17v3`, sans casser celle de `RawHandle`. **`AssetId` n'est plus seulement réservé** (accord avec `ecs.md`, seconde passe) : l'identité
  d'un asset indépendante de son chemin (T-IO-3, DEC-145) est un identifiant de 128 bits
  (`AssetId(u128)`, forme textuelle de 32 chiffres hexadécimaux minuscules) qui vit **ici**, dans
  `t3dd_base`, parce que l'outil (`t3dd_project`), la scène et les assets de P4 le nomment sans
  dépendre de l'ECS ; `t3dd_ecs::identity` le réexporte et garde `AssetRef` et `AssetHandle`. Sa
  création (128 bits tirés au hasard, collision testée) est à l'outil et à P4 ; où il s'écrit (fichier
  d'accompagnement ou index central) se tranche avec l'architecte de P4 (§3.15).
- **Erreurs** (accord avec `commandes.md` §3.5.3). `ErrorCode` : un `&'static str` stable,
  `domaine.raison` en `snake_case` (`memory.pool_full`) ; les codes généraux sont dans le
  domaine `command` (`command.not_found`…), possédés par `t3dd_command`. La liste des codes
  d'un domaine est **fermée et versionnée** : déclarée avec les commandes du module
  (`errors(...)`), vérifiée au gel du registre. `t3dd_base` fournit le type et le test de
  grammaire. Les fonctions chaudes rendent de petites énumérations
  `Copy` qui donnent leur `ErrorCode` sans allocation (`fn code(&self) -> ErrorCode`).
  **L'erreur du moteur** (amendement 2, qui remplace la première forme : elle nommait un
  `FieldPath` que `t3dd_base` ne peut pas voir, un `ErrorDetails` défini nulle part, et logeait
  des textes statiques dans des valeurs de 8 octets). `EngineError` porte l'enveloppe de
  `commandes.md` (`{code, message, hint?, field?, hint_command?, retryable, details}`) en
  **quatre champs** : `{ code, message, field, retryable }`. Les trois autres parties de
  l'enveloppe sont **tirées du message**, sans place de plus :
  - **le gabarit** (`MessageTemplate`, un `static` que crée la macro `message!`) porte le
    texte, **le nom de chacune de ses valeurs**, et, s'il y en a, la phrase d'aide (`hint`) et
    la commande à appeler (`hint_command`), toutes deux statiques ;
  - **`details`** est l'objet des valeurs nommées du message : un gabarit
    `"input queue full; retry in {retry_after_ms} ms"` donne `details.retry_after_ms`. Les clés
    sont statiques (les noms du gabarit), les valeurs sont dans les arguments encodés ; aucun
    `ErrorDetails` à part ;
  - **`field`** est un `FieldPath` (ci-dessous), vide quand l'erreur ne vise pas un champ.

  `ErrorMessage` a deux formes : `Encoded { template, args }`, sans allocation, qui peut naître
  partout, la frame comprise ; `Built(Box<BuiltMessage>)`, **hors de la frame seulement**, pour
  un texte déjà construit (une erreur d'entrée-sortie et son chemin, la sortie d'un outil) et
  des détails que la porte des commandes calcule (les noms proches d'une commande inconnue) ;
  `BuiltMessage` garde son gabarit pour l'aide et la commande à appeler. Les tests de zéro
  allocation de la frame (§12) attrapent un `Built` qui y naîtrait. Le formatage se fait à la
  lecture, par la surface qui rend l'enveloppe ou par le lecteur du journal.

  **Les arguments encodés**, une forme pour le journal et pour les messages. Chaque valeur est
  rangée dans des **places de 8 octets**, et **chaque place a une étiquette de 4 bits**, toutes
  rassemblées dans un mot à part : le tampon se lit seul, sans le gabarit. Étiquettes : place
  vide, entier sans signe, entier signé, réel (`f64`), booléen, handle (`17v3`), nom interné
  (le nombre de `NameId` ; son texte vient du lecteur, qui le demande à `t3dd_collections` par
  un objet de recherche que la surface lui passe), identifiant de 128 bits (`StableId`,
  `AssetId` : deux places), durée, instant, pas (`TickIndex`), texte, suite d'une valeur. **Un
  texte est toujours copié** : son premier octet dit sa longueur, ses octets suivent dans les
  places suivantes, marquées « suite » ; trop long, il est coupé à une limite de caractère et
  une marque « tronqué » le dit. Un texte statique (`&'static str`, un `ErrorCode`, un nom de
  module) se copie de même : il n'y a **aucune référence** dans les arguments, donc rien à
  reconstruire depuis des mots, et aucun `unsafe` (`u64::from_le_bytes` et
  `str::from_utf8`). Deux capacités, une seule écriture et une seule lecture (`ArgWriter`, sur
  une tranche, et `ArgsView`, non génériques) :

  | Type | Places | Taille | Texte le plus long | Pour |
  |------|-------:|-------:|-------------------:|------|
  | `EncodedArgs` | 12 | 104 octets (un mot d'étiquettes, 96 octets de places) | 95 octets | un enregistrement du journal (§3.5) |
  | `MessageArgs` | 6 | 52 octets (un mot de 32 bits d'étiquettes, 48 octets de places) | 47 octets | une erreur |

  Un type qui veut entrer dans des arguments implémente le trait `EncodeArg` de `t3dd_base` dans
  sa crate (`NameId` dans `t3dd_collections`, `EntityHandle` dans `t3dd_ecs`). **Les noms d'un
  gabarit sont vérifiés à la compilation** : `message!` pose une assertion constante (une
  fonction `const` qui lit le texte) qui refuse un nom de valeur absent du texte ou une marque
  `{nom}` sans valeur ; `journal!` vérifie de même que le nombre de `{}` égale le nombre de
  valeurs. Aucun coût à l'exécution.

  **Pourquoi la taille compte.** Une fonction qui rend `Result<_, EngineError>` porte la taille
  de l'erreur, et le lint `clippy::result_large_err`, que le workspace refuse comme tout
  avertissement, signale une erreur qui atteint le seuil (par défaut
  `large-error-threshold = 128` octets : https://doc.rust-lang.org/clippy/lint_configuration.html, lu le
  2026-11-19). `EngineError` tient en **120 octets au plus** : code 16, message 64 (la forme
  `Built` loge à côté de la référence du gabarit, dont la valeur nulle impossible sert de
  marque), chemin 32, drapeau 1, arrondi à 8. Un test le vérifie
  (`engine_error_fits_under_the_large_error_threshold`, §12) ; si une cible le dépassait, les
  places du message passent de 6 à 5, jamais l'erreur dans une boîte.

  **Le chemin d'un champ** (`FieldPath`, amendement 2 : il était défini dans `t3dd_reflect`,
  au-dessus de `t3dd_base`, qui ne pouvait pas le nommer). Il vit **ici**, et `t3dd_reflect` le
  réexporte. C'est une suite de **rangs** : 32 octets, un octet de longueur (le bit de poids fort
  dit « tronqué ») et `FIELD_PATH_BYTES` = 31 octets de rangs écrits en **entiers de longueur
  variable** (7 bits par octet, un rang sous 128 tient en un octet, tout `u32` en cinq).
  Capacité : **au moins 6 pas de rang quelconque, jusqu'à 31 pas de rang sous 128**. Les octets
  inutilisés valent toujours zéro, donc l'égalité et le hachage dérivés sont justes. `t3dd_base`
  ne connaît que des rangs (`push`, `pop`, `steps`, et une forme textuelle en rangs, `#2/0/5`,
  pour le journal) ; **leur sens est à la réflexion** (`ecs.md` §3.14) : rang de champ d'une
  structure ou d'un n-uplet, indice d'un élément de liste, et pour une énumération à données,
  le rang de la variante puis celui du champ ; `Option` ne prend pas de pas. La réflexion rend
  la forme en noms (`/spawn/count`) quand elle connaît le type de départ. `FIELD_PATH_BYTES`
  est une **constante nommée** de la catégorie « invariant de structure » de la règle n°4, pas
  un réglage ni une règle lue sur la machine (DEC-105 porte sur la machine ; ceci est la taille
  d'un type, fixée à la compilation, que portent l'erreur, chaque liaison d'interface et chaque
  pas d'édition de la scène). Ce qu'elle laisse dehors est dit et vérifié : un type déclaré dont
  le chemin le plus long vers un champ, sans récursion et en comptant 5 octets par indice de
  liste, dépasse 31 octets est refusé par un test de déclaration de la réflexion
  (`declared_types_fit_field_paths`, `ecs.md`), qui nomme le type et le chemin ; un chemin plus
  long, possible seulement dans un type récursif, est refusé là où il faudrait le construire
  (`FieldPath::push` rend une erreur, la réflexion `ReflectError::PathTooLong`), et un message
  d'erreur le montre tronqué.

### 3.4 `t3dd_collections` : tables, noms, files, anneaux, petits conteneurs

- **`FastMap<K, V>`, `FastSet<K>`** : hashbrown 0.17, hachage **`rustc-hash`**
  (`FxBuildHasher`, version 2.1.3) par défaut, retenu par la règle de Q-F1 (§12) : le plus
  rapide hors du bruit en recherche. Face à `foldhash` (le hachage par défaut de hashbrown), il
  est plus rapide hors du bruit sur 5 des 8 recherches mesurées (clés de 32 octets, réussies et
  ratées, à 1 024 et à 1 048 576 clés : 1,30 à 1,75 fois ; clés `u64` ratées à 1 024 : 1,55
  fois), dans le bruit sur les 3 autres, jamais plus lent ; les deux battent la table de la
  bibliothèque standard (SipHash) de 1,7 à 6,9 fois. Machine chargée (§12), un seul thread.
  Acceptent une arène.
- **`SeededMap<K, V>`, `SeededSet<K>`** : la même table avec une graine, pour les seules tables
  dont les clés viennent **de l'extérieur du processus** (textes d'une requête MCP ou UTCP, noms
  lus dans un fichier de projet ou de scène, et la table d'internement des noms). `rustc-hash`
  n'a pas de graine : des clés choisies pour se heurter peuvent ralentir une table jusqu'à la
  rendre linéaire. **Ce qu'une graine protège, et ce qu'elle ne protège pas.** `foldhash` se dit
  lui-même « minimalement résistant » et écrit qu'il « ne prétend pas résister à un attaquant
  interactif » (README de `foldhash` 0.2.0, « HashDoS resistance ») ; et par hashbrown
  (`default-hasher`, sans l'option `std` de `foldhash`) sa graine ne vient que des adresses du
  processus (`foldhash` 0.2.0, `src/seed.rs`, `generate_global_seed`). D'où deux degrés :
  - `SeededHash` : `foldhash` (`fast::SeedableRandomState::with_seed`, `SharedSeed::from_u64`)
    avec une graine **tirée de l'entropie du système** par la façade au démarrage (`getrandom`,
    déjà dépendance de `t3dd_engine`, §3.3) et passée à `t3dd_collections` ; pour les fichiers
    et les requêtes d'outils locaux ;
  - **SipHash** de la bibliothèque standard (`std::collections::hash_map::RandomState`, graine
    tirée du système à chaque table) pour une table exposée à un attaquant qui peut essayer
    et mesurer : les requêtes reçues du réseau quand `link` écoute au-delà de la machine
    (`commandes.md`). Son coût est mesuré : 1,7 à 6,9 fois celui des deux autres (Q-F1, §12) ;
    ces tables sont hors de toute frame.
  Le coût de `foldhash` avec une graine explicite n'est pas mesuré à part : seule la source de
  la graine change, le calcul est celui que Q-F1 a mesuré ; c'est une supposition, dite. La
  graine s'installe une fois, à l'étape 1 du démarrage (`install_hash_seed`, §3.7, §4), avant
  tout `declare` ; aucune table à graine n'est créée avant dans cet ordre. DEC-102 : chacune sert là où elle est la meilleure — la plus rapide partout
  où le moteur choisit ses clés (handles, `NameId`, identifiants), une graine là où un autre les
  choisit. `foldhash` est déjà tiré par hashbrown (option `default-hasher`) : aucun paquet de plus.
- **Noms internés.** `NameId(u32)`. Le texte d'un nom se lit **sans verrou** : un tableau en
  ajout seul (`boxcar`, sans `unsafe` de notre côté), dans une table de processus. L'internement
  (texte → identifiant) passe par une table fragmentée sous verrou lecteur-écrivain : il ne
  se fait qu'au chargement et au traitement d'une commande, jamais dans une frame (un test
  de C-2 le prouve : aucun internement dans la fenêtre). Le nombre de fragments est une
  règle, `name.intern_shards` (§9) : la puissance de deux au-dessus des unités de calcul que
  le processus a le droit d'utiliser, pour que deux chargeurs se rencontrent rarement. Un nom
  ne se libère jamais (INV-6 de la spec) ; sa longueur est bornée par `name.max_bytes` (§9).
  Comparaison : égalité d'entiers. Le texte d'un identifiant et l'identifiant d'un texte se
  lisent par la requête `name.get` (§9), sans rien interner.
- **Trois formes d'échange entre threads, toutes de capacité fixée à la création, sans
  nœud par message (EX-14)** :

  | Forme | Producteurs → lecteurs | Bibliothèque | Pleine | Usage |
  |-------|------------------------|--------------|--------|-------|
  | `BoundedQueue<T>` | plusieurs → un (ou plusieurs) | `crossbeam-queue` `ArrayQueue` | la poussée échoue ; l'appelant décide (`busy` pour les commandes) | file d'entrée et de sortie des commandes (`commandes.md` §5) |
  | `SpscRing<T>` | un → un | `rtrb` 0.4.1 | la poussée échoue, le producteur compte la perte | un anneau par thread écrivain du journal (§3.5) |
  | `SequencedRing<R>` | un écrivain → lecteurs sans nombre, **sans verrou**, depuis n'importe quel thread | écrit chez nous en Rust sûr : chaque emplacement est fait de mots atomiques et d'un numéro de séquence ; l'écrivain pose le numéro impair, écrit, pose le numéro pair ; un lecteur copie puis vérifie le numéro et recommence s'il a changé | le plus ancien est écrasé ; un lecteur en retard l'apprend par le numéro | historique du journal (`journal.read` après un numéro), anneaux d'événements de `commandes.md`, historique des modules |

  Un enregistrement de `SequencedRing` est de taille fixe et se convertit en mots
  (`[u64; N]`) : c'est ce qui rend la lecture concurrente sûre sans `unsafe`. **Il ne porte
  donc jamais de référence** (amendement 2) : une référence ne se reconstruit pas depuis des
  mots sans `unsafe`. Un texte s'y copie en octets ; un site du journal, un module, une
  commande s'y écrivent par leur **rang** dans une table en ajout seul ou fixée au démarrage
  (§3.5, §3.6).
  **Ordres mémoire** (la forme d'un verrou de séquence écrite avec des atomiques et des
  barrières, H.-J. Boehm, « Can Seqlocks Get Along With Programming Language Memory
  Models? », 2012, https://www.hpl.hp.com/techreports/2012/HPL-2012-68.pdf, lu le
  2026-11-17) :
  - l'écrivain pose le numéro impair (écriture relâchée), puis une **barrière « release »**
    (`fence(Release)`), puis écrit les N mots (écritures relâchées), puis pose le numéro pair
    par une **écriture « release »** ;
  - le lecteur lit le numéro par une **lecture « acquire »** (impair : il recommence), lit les
    N mots (lectures relâchées), puis une **barrière « acquire »** (`fence(Acquire)`), puis
    relit le numéro (lecture relâchée) : s'il a changé, la copie est jetée et il recommence.
  Sur ARM, la barrière de l'écrivain empêche qu'un mot soit vu écrit avant le numéro impair,
  celle du lecteur qu'un mot soit lu après la seconde lecture du numéro. Un test sous `loom`
  (§10, §12) explore les entrelacements d'un écrivain et de deux lecteurs sur un anneau de
  deux emplacements ; le test de lecteurs concurrents sur la machine ne suffit pas seul. Son
  coût d'écriture (N écritures atomiques relâchées, de simples écritures sur la machine de
  référence, deux du numéro et une barrière) se lit sur le banc annoncé `bench/journal` (§12).
- **Petits conteneurs** : `InlineVec<T, N>` (capacité fixe, jamais d'allocation,
  `arrayvec`) ; `BitSet` (mots de 64 bits, écrit chez nous en Rust sûr).
- **Empreinte de contenu.** `ContentHash([u8; 32])`, BLAKE3, stable d'une machine à l'autre,
  calculable **par morceaux** sans allocation (`ContentHasher` : `update` puis `finish`, pour
  dériver une identité d'une chaîne d'identifiants, `scene.md`) :
  elle sert l'empreinte du catalogue des commandes (`commandes.md`), puis le document de
  scène et les assets. La dépendance entre avec ce premier utilisateur, contrôlée ici (§10).

