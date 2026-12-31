# core — 3. Architecture … 3.4 `t3dd_collections` : tables, noms, files, anneaux, petits conteneurs (partie 1/2)
Index : [core.md](001-core-sommaire-et-validation.md)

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
          t3dd_topology     005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md
          t3dd_user_folders dossiers de la personne, lus une fois    (std seule ; l'ancien texte `077-la-lecture-des-dossiers-de-la-personne-dans-une-petite-crate` (archive))
couche 1  t3dd_module       descripteurs, annuaire et cycle de vie des modules (tasks, ecs, frame, command, settings)
          …                 tasks, ecs, reflect, frame, command, settings, scene : leurs designs
couche 5  t3dd_engine       façade : socle + modules que le jeu lui passe (socle seul ; getrandom)
          t3dd_project      outil : liste des modules d'un jeu, catalogue, preuves (jamais dans un hôte)
```

Quatre crates s'ajoutent au découpage provisoire (DEC-015), chacune pour une raison
chiffrable ; le mainteneur les a acceptées (DEC-108, question 4 du §13) :

| Crate demandée | Couche | Pourquoi une crate à part |
|----------------|:---:|---------------------------|
| `t3dd_collections` | 0 | le brief demande de placer « hachage, adressage par contenu, noms internés, conteneurs propres au moteur » (§3.8) ; ils ont des dépendances (hashbrown, crossbeam-queue) que `t3dd_base` ne doit pas porter : `t3dd_base` ne garde qu'une dépendance tierce, `quanta` (Q-D1, §3.3), donc sa recompilation, qui touche tout le moteur (mesure « socle », `BLD-R1`), reste la plus courte possible |
| `t3dd_journal` | 0 | le journal du moteur dépend des anneaux de `t3dd_collections` ; le mettre dans `t3dd_base` créerait un cycle. Une crate à part permet aussi un lot à part (§14) |
| `t3dd_module` | 1 | les modules vivent de la couche 1 (`scene`) à la couche 5 (`link`, à côté de la façade) et aucun ne peut dépendre de la façade ; le contrat qu'ils implémentent doit vivre plus bas, à la plus basse couche où vit un module, là où il peut nommer le monde, l'ordonnanceur, les commandes et les réglages qu'un module reçoit au démarrage |
| `t3dd_project` | 5 (outil) | les commandes `project.module.*` servent un jeu hors du dépôt du moteur : leur logique (lecture de `cargo metadata`, génération, preuve de présence) ne doit entrer dans aucun hôte ; l'outil `t3dd` la lie (`007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §3.1) |
| `t3dd_user_folders` | 0 | la règle des dossiers de la personne est lue par la façade et par l'outillage, qui ne lie pas la façade (`008-modules-et-compilation/001-workspace-sommaire-et-validation.md` amendement [`044-reglages-de-l-outillage-liste-lecture-et-ecriture`](../008-modules-et-compilation/amendements/044-reglages-de-l-outillage-liste-lecture-et-ecriture.md)) ; ni le registre, ni la base, ni la plateforme ne doivent la porter (l'ancien texte `077-la-lecture-des-dossiers-de-la-personne-dans-une-petite-crate` (archive), point 2) |

Graphe dans la couche 0, sans cycle : `t3dd_base` ← `t3dd_alloc` ← `t3dd_collections` ←
`t3dd_journal` ; `t3dd_base` ← `t3dd_math`, et rien d'autre du moteur sous les maths
(l'ancien texte `001-ce-que-core-l1-core-l2-et-core-l0b-ont-trouve-d-impossible` (archive) : les maths calculent les courbes de transfert dont `t3dd_base` possède le nom,
§3.13). Aucune de ces crates n'a de
script de build (DEC-094) ; leurs dépendances tierces en ont (`libmimalloc-sys`, `blake3` :
§10).

### 3.2 Module au choix ou socle (DEC-101)

**Le socle est toujours présent ; tout le reste est un module.** Le socle est ce dont tout
dépend et sans quoi aucun projet ne tourne, même un serveur sans fenêtre :

| Partie du socle | Crates | Pourquoi elle ne peut pas être un module |
|-----------------|--------|------------------------------------------|
| types de base, mémoire, maths, collections, journal du moteur, profilage, topologie | toute la couche 0 | chaque crate du moteur en dépend |
| tâches, ECS, réflexion, frame, commandes (avec l'historique d'annulation générique), réglages | `t3dd_tasks`, `t3dd_ecs`, `t3dd_ecs_macros`, `t3dd_reflect`, `t3dd_reflect_macros`, `t3dd_frame`, `t3dd_command`, `t3dd_command_macros`, `t3dd_settings`, `t3dd_settings_macros` (`163-reglages-sommaire-et-validation.md` §3.2) | un projet sans eux n'a ni monde, ni boucle, ni pilotage (règles n°3 et n°4) |
| le contrat des modules et la façade | `t3dd_module`, `t3dd_engine` | ce sont eux qui assemblent les modules |

**Tout ce qui n'est pas dans cette table et qui tourne dans un hôte est un module**, y
compris la fenêtre et le GPU : un serveur de jeu sans rendu ne les prend pas. En P1, deux
modules :

- **`link`** (`t3dd_link`, couche 5), le point d'entrée par lequel un outil pilote un hôte
  (`007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §3.2) : pris par défaut **avec la marque `test`** (ci-dessous, DEC-113 ;
  `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/003-commandes-architecture.md` §3.2.3) : présent et allumé au lancement d'un hôte de développement,
  présent et éteint au lancement d'un jeu préparé en sortie « test », absent d'un jeu
  préparé en sortie « production » ;
- **`scene`** (`t3dd_scene`, couche 1), le document de scène : **module au choix, actif par
  défaut**, hôtes `editor`, `tool`, `game` et `server` (tour d'accord final, point 11 ; `server`
  depuis DEC-136 : un serveur dédié charge ses niveaux, `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.2),
  comme le mainteneur l'a décidé (question 1 de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`, DEC-108). Un serveur ou
  un jeu qui ne charge que des données cuites (P4) peut s'en passer. Le domaine de commandes
  `scene` lui appartient ; l'historique d'annulation générique (`history.*`) reste au socle,
  dans `t3dd_command`.

**Un module présent en développement et absent du jeu livré** (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`, attente 3 ; la
conception revient à ce design, la commande de préparation d'un jeu livré à
`docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/025-jeu-livre-sommaire-et-validation.md` en P7). Le mainteneur a retenu une marque par module, posée par
commande (DEC-108, question 9 du §13). Elle sert aussi les **deux sorties d'un jeu livré**,
« test » et « production » (DEC-113, `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/003-commandes-architecture.md` §3.2.3) : en « test », le pilotage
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
de développement l'active** (l'ancien texte `024-la-facade-coupee-en-deux-lots-l7a-et-l7b` (archive) point 270, demandé par `008-modules-et-compilation/amendements/031-liaison-dynamique-en-developpement-et-ecarts-du-build.md`) : `project.create` écrit `t3dd-development` parmi les options par défaut du manifeste du jeu
(`[features] default`) : `cargo run` et `cargo build` dans le dossier du jeu construisent la
sortie de développement, sans outil entre Cargo et le développeur (et `dev-dynamic` s'y pose au
même endroit, `008-modules-et-compilation/001-workspace-sommaire-et-validation.md` amendement [`031-liaison-dynamique-en-developpement-et-ecarts-du-build`](../008-modules-et-compilation/amendements/031-liaison-dynamique-en-developpement-et-ecarts-du-build.md)) ; la préparation des sorties « test » et
« production » construit **sans les options par défaut** (`--no-default-features`, puis
`--features t3dd-test` pour « test »), et `project.module.check_presence` le prouve sur le
binaire préparé (la marque de construction porte les options) : un jeu préparé par le moteur
n'est jamais un build par défaut ; un binaire construit à la main par `cargo build` est une
sortie de développement, que les filets de `008-modules-et-compilation/001-workspace-sommaire-et-validation.md` amendement [`031-liaison-dynamique-en-developpement-et-ecarts-du-build`](../008-modules-et-compilation/amendements/031-liaison-dynamique-en-developpement-et-ecarts-du-build.md) refusent comme sortie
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
| ce qui n'est pas un module : les explications des commandes | `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/003-commandes-architecture.md` (§3.2.3) les rattache à **`t3dd-test`** : cette option du jeu active l'option `descriptions` de `t3dd_reflect`. Elles sont donc présentes en développement et en sortie « test », absentes en sortie « production » ; la marque de construction le porte, et `project.module.check_presence` le rend (« textes : présents » ou « absents ») |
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
programme `t3dd`, jamais dans un hôte (`007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §3.1) ; de même `t3dd_cook`,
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
| document de scène (`scene`) | `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` | P1 |
| pilotage par un outil (`link`), marque `test` (§3.2 ci-dessus) | `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` | P1 |
| fenêtre, entrées, présentation : les modules `window`, `input` et `present` | `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` | P2 |
| outils de faible latence des fabricants (`vendor_latency`), chargés par le pilote, jamais liés (DEC-154, DEC-156) ; l'outil du fabricant quand le pilote l'offre, notre pilote de rythme sinon (DEC-251, question 2 de `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md`) | `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` | P2 |
| carte graphique et son backend de la plateforme | `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` | P2 |
| répartiteur entre processeur et carte graphique (`offload`) | `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` | P2 |
| shaders | `docs/specs/P3-rendu-3d-editeur-et-personnages/013-shaders-et-pipelines/001-shaders-et-pipelines-sommaire-et-validation.md` | P2 |
| rendu et géométrie | `docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/001-renderer-sommaire-et-validation.md` | P3 |
| matériaux et éclairage | `docs/specs/P3-rendu-3d-editeur-et-personnages/015-eclairage-et-matieres/016-eclairage-et-matieres-sommaire-et-validation.md` | P3 |
| mise à l'échelle de l'image | `docs/specs/P3-rendu-3d-editeur-et-personnages/032-image-temporelle-et-montee-en-resolution/007-image-temporelle-sommaire-et-validation.md` | P3 |
| niveaux de rendu | `docs/specs/P3-rendu-3d-editeur-et-personnages/369-niveaux-de-rendu/004-niveaux-de-rendu-sommaire-et-validation.md` | P3 |
| ombres | `docs/specs/P3-rendu-3d-editeur-et-personnages/024-ombres-ciel-et-image/008-ombres-ciel-et-image-sommaire-et-validation.md` | P3c |
| ciel | `docs/specs/P3-rendu-3d-editeur-et-personnages/024-ombres-ciel-et-image/008-ombres-ciel-et-image-sommaire-et-validation.md` | P3c |
| image finale | `docs/specs/P3-rendu-3d-editeur-et-personnages/024-ombres-ciel-et-image/015-image-finale-exposition-tonalite-et-sortie.md` | P3c |
| entrées (`input`) : dans « fenêtre, entrées, présentation » ci-dessus, nom fixé à la troisième passe | `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` | P2 |
| interface des jeux : `ui`, avec `ui_text` (la pile de texte) et `ui_access` (l'accessibilité, dont l'arbre n'est construit que quand une technologie d'assistance se connecte), troisième passe (DEC-192, §3.16) | `docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/039-interface-en-jeu-sommaire-et-validation.md` | P3b |
| assets, lecture des fichiers, chargement progressif | `docs/specs/P4-assets-et-chargement/018-registre-et-preparation-des-assets/008-registre-et-cuisson-sommaire-et-validation.md`, `docs/specs/P4-assets-et-chargement/017-chargement-des-assets-en-continu/007-chargement-sommaire-et-validation.md` | P4 |
| physique | `docs/specs/P5-physique/027-physique/009-physique-sommaire-et-validation.md` | P5 |
| animation | `docs/specs/P6-monde-animation-audio-terrain-foules-film/019-animation/009-animation-sommaire-et-validation.md` | P6b |
| son | `docs/specs/P6-monde-animation-audio-terrain-foules-film/020-audio/010-audio-sommaire-et-validation.md` | P6b |
| code de jeu | `docs/specs/P7-code-de-jeu/029-script-et-code-de-jeu/006-code-de-jeu-sommaire-et-validation.md` | P7 |
| **caméra de base** (`camera`) et **sauvegarde** (`save`), troisième passe (DEC-205) ; les entrées sont dans « fenêtre, entrées, présentation » | la spec des mécaniques de jeu (à écrire) | P7 |
| **effets visuels** : `effects` (la simulation) et `effects_render` (leur rendu), troisième passe (DEC-202, T-EFX-27) ; hôtes `game` et `editor`, **jamais `server`** : le serveur dédié n'en embarque aucun | designs des effets (P6b) | P6b |
| **lumière indirecte** (module de `t3dd_gi`) | `docs/specs/P10-rendu-avance/022-eclairage-global/004-eclairage-global-sommaire-et-validation.md` | P10 |
| **réseau** (`net`) (DEC-136, DEC-147, §3.12) ; `server` (P9b) n'y est pas ; `project.module.suggest` conseille de retirer `net` à un jeu qui ne s'en sert pas | `docs/specs/P9-reseau-serveurs-et-production-virtuelle/028-reseau/010-reseau-sommaire-et-validation.md` | P9 |
| **navigation** (`nav`) et **personnages non joueurs** (`npc`), seconde passe : ils vont dans un nouveau projet ; un jeu sans personnage les retire, et `project.module.suggest` le lui dit | designs de P6d (DEC-170) | P6d |

**Modules au choix connus, hors du jeu par défaut** (seconde passe, 2026-11-18). Ces modules
n'existent pas encore ; leur nom est réservé dans l'annuaire dès qu'une crate le porte, et
leur design pose `active-by-default = false`. Les noms sont des identifiants du code, donc en
anglais (`07-conventions-rust.md`) ; d'anciens textes les écrivaient en français (`pnj`, `foule`,
`pnj-langage`), la correspondance est dans la colonne de gauche. Ils sont **alignés sur les domaines
réservés** par `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` (accord de la seconde passe ; `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §9.3 s'aligne sur cette
liste, mot pour mot) : `anim` (l'animation), `audio` (le son), `npc`, `nav`, `crowd`, `debug` (avec
`inspect`, `trace`, `replay`), `console`, `render` (le rendu), `net` (le réseau), `ui` (l'interface des
jeux), `effects` (les effets visuels), `input` (les entrées), `water` (l'eau), `traffic` (la
circulation), `editor` (l'éditeur, hôte `editor` seulement) ; un module porte le nom de son domaine
(les six derniers ajoutés à la troisième passe, §3.16 ; `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` les reprend). **Une exception,
la cession** : le domaine `world` reste **au socle** ; le module `world` (les grands mondes) ne prend que
les sous-domaines que le socle lui cède, `world.cell`, `world.source`, `world.layer`, `world.seed` et
`world.delta`, par la table `CEDED_SUBDOMAINS` de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/009-commandes-troisieme-passe-interface-grand.md` §3.18.1 ; un autre sous-domaine de
`world` qu'un module voudrait prendre est refusé.

| Module (ancien nom en français) | Pourquoi hors du défaut | Marque par défaut à la prise | Chantier |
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
la nomme** dans la liste par défaut. Son design, `docs/specs/P10-rendu-avance/022-eclairage-global/004-eclairage-global-sommaire-et-validation.md`, pose
`active-by-default = true` et dit le coût du module éteint et son poids (DEC-112). Un projet
créé avant l'arrivée d'un module de la table ne peut pas le prendre (il n'y a pas de crate à
dépendre) : `project.module.suggest` le signale ensuite, comme « pris par défaut dans un
nouveau projet, absent de celui-ci », à titre d'information ; l'auteur l'ajoute d'une
commande, ou d'un clic dans la fenêtre des modules (DEC-110) ; l'outil ne l'ajoute jamais de
lui-même (tranché par le mainteneur, DEC-224, question 18 (a)). Il en va de même des autres
modules de la table tant que leur chantier n'est pas livré.
