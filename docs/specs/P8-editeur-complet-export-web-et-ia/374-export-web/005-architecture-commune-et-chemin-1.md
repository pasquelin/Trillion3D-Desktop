# Export web — 3.1 à 3.20 : partie commune et chemin 1 (par Trillion3D)

Index : [003-export-web-sommaire-et-validation.md](003-export-web-sommaire-et-validation.md)

## 3.1 Vue d'ensemble

```
projet ──► project.web.check ──► WebPlan (gardé / réduit / perdu, par chemin et par navigateur)
   │                                   │
   └──────► project.web.run ───────────┤
              │ étapes en tâches de service, adressées par contenu (§3.20)
              ├─ chemin 1 : scène → document de niveau (§3.6)
              │             assets → cuisson « web » (018) → compilateur de Trillion3D, programme (§3.7)
              │             module de jeu .wasm + pont (§3.13)
              │             lecteur de Trillion3D épinglé, copié (§3.19)
              ├─ chemin 2 : moteur .wasm (deux binaires) + hôte de page + unités d'assets (partie 006)
              └─ rapport (§3.5), avis de licences, fichiers d'en-têtes
           ──► dossier statique  <out>/web/<chemin>/   ──► project.web.serve / open
```

**Le partage du travail au chemin 1 : notre simulation, sa présentation.** Le module de jeu porte
**toute la simulation** : ECS, systèmes du jeu, physique (la bibliothèque partagée, DEC-296),
animation qui compte pour le jeu, réseau, sauvegarde. Trillion3D porte **la présentation** : rendu,
son, interface en éléments de page, particules. Le pont transmet, à chaque pas, ce qui a changé.

Ce partage a quatre raisons :

1. les règles du jeu restent les nôtres (Q-12) : une requête de physique répond tout de suite, comme en
   natif ;
2. aucune table de correspondance des réglages de physique : la même bibliothèque, au même commit, tourne
   dans notre module (Q-14, Q-23) ;
3. la prédiction et le réseau restent possibles, car tout l'état est à nous (§3.36) ;
4. les demandes à Trillion3D se réduisent à la présentation (§3.18).

## 3.2 Les deux chemins et leur choix

| Chemin | Ce qui tourne dans la page | Qui bride | État |
|---|---|---|---|
| `trillion3d` (1) | lecteur de Trillion3D + notre module de jeu | Trillion3D (DEC-057) | principal ; lots `export-web-*` de la partie 1 |
| `webgpu` (2) | notre moteur entier + hôte de page | le navigateur (DEC-142) | lots `export-web-webgpu-*`, après le chemin 1 |

Le réglage `project.web.path` choisit (défaut `trillion3d`). `project.bundle.run` de 023, cible `web`,
appelle `project.web.plan` puis `project.web.run` avec ce réglage. Les deux chemins partagent le plan, le
rapport, les déclarations, l'hébergement et la reproductibilité.

## 3.3 Déclarations de sortie web

Chaque module du catalogue (DEC-101) déclare, **en données**, le sort de chacune de ses fonctions :

```rust
pub struct WebExportDecl {
    pub feature: FeatureId,          // "physics.ragdoll", "render.indirect.dynamic_probes"…
    pub path1: WebOutcome,           // Kept | Reduced(ReasonCode) | Lost(ReasonCode)
    pub path2: WebOutcome,
    pub browsers: BrowserMask,       // navigateurs où l'issue vaut ; ailleurs, l'issue du bloqué
    pub gate: Option<CapabilityId>,  // capacité du navigateur qui décide (subgroups, shader-f16…)
}
```

- Les tables « Export web » des specs validées deviennent ces déclarations, **telles qu'écrites** ; une
  case « à décider (P8) » prend la réponse de §2.5.
- Chaque module écrit ses déclarations et sa ligne de correspondance dans un fichier neuf
  `crates/t3dd_export_web/src/map/<module>.rs`, par son propre lot (R-PTC-12 de 026 en est le premier
  cas). Deux lots ne possèdent jamais le même fichier.
- **Pourquoi un dossier commun, et pas une déclaration dans la crate de chaque module.** Trois raisons :
  1. Le type `WebExportDecl` vit dans `t3dd_export_web`, une crate d'outil au-dessus des modules. Une
     déclaration dans la crate d'un module ferait dépendre ce module de l'outil d'export : la couche
     serait inversée (`07-conventions-rust.md`, couches sans cycle).
  2. Le jeu livré ne doit porter aucun code d'export (DEC-101 : ce qui n'est pas choisi est absent). Un
     dossier de l'outil reste hors du jeu sans `cfg` dans chaque module.
  3. La correspondance vers Trillion3D dépend de son commit épinglé ; un seul endroit la change à une
     montée de version.

  Le lot du module reste l'auteur de son fichier ; l'étape `web-declarations` vérifie qu'un fichier
  existe pour chaque module du catalogue.
- L'étape de CI `web-declarations` compare le catalogue des modules aux déclarations : un module sans
  déclaration échoue. À l'export, un module pris sans déclaration bloque avec `undeclared_module`.
- Les déclarations sont lues à la compilation (D5) ; aucun texte n'est analysé à l'exécution.

## 3.4 Plan et vérification

`project.web.check` calcule un `WebPlan` sans rien écrire :

1. lit les modules pris, les scènes de départ, les réglages du projet et les assets atteints ;
2. pour chaque fonction **employée** (pas seulement prise), prend l'issue du chemin choisi ;
3. croise avec la matrice des navigateurs garantis (DEC-213) et leurs capacités (`002` §1) ;
4. vérifie les **budgets du web** : mémoire par classe d'appareil, mémoire de la carte, nombre de corps,
   taille des fichiers ; ce sont des règles de l'export (T3D-3), lues de `project.web.budget.*` ;
5. rend, pour chaque ligne : fonction, objet (identifiant stable ou asset), issue, cause, navigateurs.

L'auteur choisit ce qui bloque : `project.web.block_on` (liste de familles ; défaut `["logic",
"input"]`). Ce qui casse les règles du jeu bloque toujours ; une perte d'image ne bloque jamais seule.

## 3.5 Rapport d'export

- Une ligne par perte ou réduction : `code`, `object`, `cause`, `path`, `browsers`, `hint` (ce que
  l'auteur peut faire). Codes à nous, stables, listés au §4.1.
- Le rapport s'écrit dans `<out>/web/<chemin>/report.json` et se lit par `project.web.report`.
- Il porte en tête : versions (moteur, commit épinglé de Trillion3D, formats lus), cadence retenue
  (§3.15), variante des binaires, part des fonctions employées qui sont gardées.
- **Aucune perte silencieuse** : l'essai `no_silent_loss` compare toutes les déclarations employées aux
  lignes du rapport.

## 3.6 Scène vers document de niveau

- Source : la **forme résolue** de la scène (`scene` §3.17), jamais le fichier source.
- Aplatissement en liste parents avant enfants ; identifiant texte stable tiré de `StableId` (même
  scène, même identifiant à chaque export).
- Conversions : mètres, Y vers le haut, angles d'Euler XYZ en degrés ou quaternions selon le champ,
  couleurs `#rrggbb` (`scene`, exigences reprises). Chaque conversion faite est comptée au rapport.
- Chaque objet devient un acteur **piloté par le module** (demande T3D-D2) : Trillion3D l'affiche, le
  module le déplace. Les objets immobiles sans logique restent des acteurs statiques ordinaires.
- Les champs obligatoires par espèce d'acteur sont remplis ; l'essai `level_passes_target_reader` passe
  le document au lecteur de Trillion3D, lancé comme programme (EX-25).
- Plusieurs scènes : un document par scène, l'index des scènes du projet ; le chargement d'une scène
  passe par le pont (`LoadLevel`).

## 3.7 Assets

1. `cook.release` avec le profil `web` (018) rend, pour chaque asset atteint, sa **source triangulée** en
   GLB, ses images, son son, par `cook.output.get`.
2. L'export écrit les `extras` que le compilateur lit (compression, événements de clip, paramètres
   d'objet) dans le GLB.
3. Il lance le compilateur de Trillion3D **comme programme séparé** (DEC-077) : un travail par lot
   d'assets, événements JSON lus sur la sortie d'erreur, annulation par l'entrée, code de sortie lu.
4. Le cache du compilateur, adressé par contenu, vit dans `<out>/web/trillion3d/.cache/` et sert au
   réexport (D10).
5. Réductions au plus proche (EX-5) : jeux d'UV au-delà de 8 retirés, influences ramenées aux 4 plus
   fortes et renormalisées, points et lignes retirés, positions quantifiées décodées ; chacune dite.
6. Le compilateur ne se construit aujourd'hui que sur macOS arm64 (`015` §7) : sur un autre système,
   l'export du chemin 1 est **bloqué et visible** (`EW-F11`), demande T3D-D8.

## 3.8 Matières

- Sous-ensemble exportable : métal-rugosité, non éclairé, et les extensions glTF que lit le compilateur
  (vernis, velours, transmission, volume, spécularité, iridescence, anisotropie, indice, dispersion).
- Un graphe de matière (P3) se traduit nœud par nœud vers le graphe de Trillion3D si chaque nœud a son
  équivalent dans la table ; sinon le **repli déclaré** de la matière (`material.web_fallback`) part, et
  le rapport le dit.
- Un shader Slang sur mesure n'a aucune voie au chemin 1 : `lost.custom_shader`, avec le nom de la
  matière.

## 3.9 Lumières, ciel, image finale, lumière indirecte

- Lumières : types et unités convertis (EX-8) ; disque et tube approchés par rectangle, dits.
- Ciel, brouillard, image finale, image temporelle, niveaux : les tables « Export web » de 024, 032, 369
  et 370 sont chargées comme déclarations (§3.3). Ce design ne les refait pas.
- Niveaux de rendu : chaque niveau du projet correspond à un niveau de Trillion3D par la table de
  correspondance ; le départ ne dépasse jamais `render.levels.web_start_max` (369).

## 3.10 Physique, interface

**Physique.** La simulation tourne dans notre module (§3.1). La bibliothèque partagée
`Trillion3D-Physics` (Jolt derrière notre interface C, DEC-296) entre dans le module ; c'est la seule
partie non Rust du module, sous l'exception de DEC-296. Le commit compilé est celui que le moteur natif
épingle (Q-23 sans objet de comparaison). Les acteurs de Trillion3D n'ont pas de corps physique : ils
reçoivent leurs positions.

**Ce qui rend ce lien difficile** (étude faite le 2026-12-19, sources en fin de paragraphe) :

- `wasm32-unknown-unknown` n'a pas de bibliothèque C ni C++ : Jolt a besoin de `libc` et de `libc++`.
- Cette cible n'a pas de fils C++ : `std::thread` n'y existe pas.
- Son ABI C (la façon de passer les arguments) diffère de celle de clang. Le blog de Rust du
  2025-04-04 annonce le passage à l'ABI de la norme ; le drapeau `-Zwasm-c-abi=spec` le donne déjà, et
  le compilateur stable le prendra par défaut sans retour possible.

Sources : blog de Rust, « C ABI Changes for `wasm32-unknown-unknown` » (2025-04-04) ; livre instable
de Rust, `wasm-c-abi` ; page de la cible `wasm32-unknown-unknown` (la chaîne `wasi-sdk` compile le C et
le C++) ; documentation de Jolt, `JobSystem` et `JobSystemWithBarrier`.

**Chaîne de lien retenue.**

| Étape | Outil | Résultat |
|---|---|---|
| 1. Compiler Jolt et notre interface C | clang de `wasi-sdk`, cible `wasm32-wasip1` (binaire sans fils) ou `wasm32-wasip1-threads` (binaire à fils, mêmes drapeaux `+atomics,+bulk-memory` que notre Rust) ; `-fno-exceptions -fno-rtti` | une bibliothèque statique `.a` par binaire |
| 2. Fournir `libc` et `libc++` | sysroot de `wasi-sdk` : `wasi-libc` et `libc++`, liés en statique | aucune bibliothèque cherchée au chargement |
| 3. Fermer les appels au système | une petite couche Rust à nous fournit les seules fonctions WASI que `wasi-libc` appelle (heure, sortie d'erreur) ; l'allocation de Jolt passe par ses points d'allocation vers l'allocateur de Rust | le `.wasm` final n'importe **aucune** fonction `wasi_snapshot_preview1` |
| 4. Lier avec Rust | `rustc` avec `-Zwasm-c-abi=spec` (compilateur de nuit isolé, §3.21) puis `wasm-ld` ; `cc` dans le `build.rs` de la crate de liaison | un seul module, une seule mémoire |
| 5. Garder l'ABI sûr | notre interface C ne passe **aucune structure par valeur** : des entiers, des flottants et des pointeurs | aucun écart d'ABI possible, même sous l'ancien défaut |

**Fils de Jolt.** Jolt ne crée aucun fil. Une classe à nous, dérivée de `JobSystemWithBarrier`, pose
chaque tâche de Jolt dans **notre ordonnanceur** par un rappel de l'interface C ; nos Workers les
exécutent (§3.26, ordonnanceur §3.24). Le binaire sans fils prend `JobSystemSingleThreaded`. Les verrous
de Jolt reposent sur les atomiques de WebAssembly, jamais sur `pthread_create`.

**Essai de construction au lot L3** (`export-web-module-de-jeu`) : `physics_links_into_web_module`
construit les deux binaires, vérifie l'absence d'import WASI, lance une chute de cubes dans un
navigateur réel et compare l'état au natif pas à pas.

**Repli écrit**, dans l'ordre, si l'essai échoue :

1. Construire Jolt en module WebAssembly **séparé** (même chaîne `wasi-sdk`), à mémoire partagée avec
   le nôtre ; l'hôte relie les deux. Coût : un appel par l'hôte à chaque pas, mesuré par
   `bench/web-fils`.
2. Si ce module séparé échoue aussi : physique sans fils, dans notre module, avec `JobSystemSingleThreaded`.
3. Si rien ne lie : l'export du chemin 1 est **bloqué** pour un projet qui prend la physique
   (`blocked.physics_link`), et la question D revient au mainteneur. Aucune autre physique n'est prise
   en silence.

Le risque est suivi au §13.2 de `007`.

**Interface.** L'arbre d'éléments de 016 se convertit en documents d'interface de Trillion3D, rendus en
éléments de page avec ARIA (T-UI-12). Les valeurs liées passent par le pont (`UiSet`). Les entrées de
l'interface reviennent au module comme événements. Ce qui ne passe pas est dans la table de 016
(plusieurs fenêtres perdues ; HDR réduit).

## 3.11 Son

Le module son du moteur de Trillion3D (Q-16) joue les sons. Le pont porte des **événements** :
`SoundPlay { asset, actor, params }`, `SoundStop`, `SoundParam`. La spatialisation et les
atténuations de 020 se convertissent par la table ; ce qui manque (sons procéduraux, effets sur mesure)
est dit.

## 3.12 Monde, flux, terrain, grands mondes

- Les cellules de 017 deviennent les cellules de Trillion3D (taille, portée, priorité) ; sinon le monde
  se charge d'un bloc, dit (EX-10).
- Grands mondes (D12) : le module garde ses positions `f64`. Il envoie des positions `f32` relatives à
  une **origine locale** par cellule ; l'origine change quand la caméra passe une borne
  (`project.web.origin_shift_m`). Le document de niveau porte des origines locales.
- Terrain (030) et feuillage : convertis vers les blocs de Trillion3D quand ces modules sont pris (EX-26,
  Q-22).

## 3.13 Module de jeu et pont

**Le module.** Les crates du jeu et la part du moteur qui simule (ECS, boucle d'image, ordonnanceur à
zéro fil ou à Workers, maths, physique, animation pour le jeu, entrées, réseau, sauvegarde) se compilent
pour `wasm32-unknown-unknown`, profil `web-release` (§3.38). L'étape `web-target` les contrôle (T-WEB-1).
Deux binaires si le module emploie des fils (DEC-211, DEC-215).

**Où il tourne.** Dans un **Worker** dédié (Q-7). Repli sur le fil principal en tranches bornées
(`project.web.module.main_thread_slice_ms`) tant que la demande T3D-D1 n'est pas livrée ; le rapport le
dit.

**Le pont : deux files circulaires, un passage par pas.**

| File | Sens | Contenu |
|---|---|---|
| `GameToPresentation` | module → lecteur | positions des acteurs qui ont bougé (poignée, position, rotation, échelle), apparitions et retraits, palettes d'os des personnages, événements de son, de particules, d'interface, caméra, chargement de niveau |
| `PresentationToGame` | lecteur → module | entrées brutes (clavier, souris, toucher, manette lue par interrogation), taille de la vue, visibilité de l'onglet, heure de l'image |

- Page isolée : les deux files vivent dans une mémoire partagée ; un producteur, un consommateur, sans
  attente (D4) ; le module dort sur `Atomics.wait` dans son Worker, jamais sur le fil principal.
- Page non isolée : deux tampons **transférés** à chaque pas (`postMessage` avec transfert : aucun
  octet copié), échangés en va-et-vient.
- Enregistrements à taille fixe et en-tête court ; aucune chaîne par pas ; les noms d'assets passent une
  fois, au chargement, en table d'indices.
- Poignées : `(index, génération)` ; le lecteur tient la table poignée → acteur, construite par l'export.
- **D16** : seuls les acteurs qui ont changé partent ; une scène immobile n'écrit rien.
- La manette n'existe pas dans un Worker : le lecteur l'interroge avant chaque image et pousse l'état.
- Le lecteur interpole entre les deux derniers pas reçus, avec la fraction donnée par le module
  (`frame` §3.9). Latence ajoutée : au plus un pas, dite au rapport.

**L'interface du pont est versionnée** (`t3dd_game_abi`, version entière). Le lecteur refuse une version
qu'il ne connaît pas, avec les deux versions.

**Liste des appels employés (EX-14).** L'export calcule les enregistrements que le jeu peut écrire ;
chacun a son équivalent chez Trillion3D ou une ligne de rapport.

## 3.14 Table de correspondance

- Une seule table, générée des déclarations (§3.3) et des fichiers `map/<module>.rs` : notre commande,
  notre type, notre réglage → l'action, le champ, le réglage de Trillion3D (T3D-7).
- Réglages : `setting.export` et le schéma (`168`) donnent nos noms ; la table écrit les noms courants
  de la version épinglée de Trillion3D (EX-27).
- Boucle d'image : pause, ralenti, pas-à-pas correspondent aux commandes de l'horloge du monde de
  Trillion3D ; le ralenti au-delà de 4 pas de rattrapage est dit (`EW-F10`).
- Image temporelle : les coupures (`upscale.history.cut`) correspondent (032).
- Une commande sans équivalent est listée **avant** l'export (commandes, table « Export web »).
- `project.web.mapping` lit la table ; l'essai `mapping_is_generated` refuse une ligne écrite à la main
  hors de `map/`.

## 3.15 Cadence de la simulation (DEC-116)

1. La cadence se choisit **au lancement, une fois par partie**, avant le premier pas, et s'écrit au
   relevé de la partie (`frame` §13).
2. Elle vient d'une **table de politique** mesurée avant la livraison, par classe d'appareil et par
   variante (à fils, sans fils), comme le départ de 369 ; aucun banc chez le joueur (DEC-363).
3. Choix : la cadence du projet si la ligne de la classe la tient ; sinon la plus haute de
   `project.web.rate_candidates_hz` (défaut `[120, 90, 60, 30]`) que la ligne tient ; classe inconnue :
   `project.web.rate_unknown_hz` (défaut 60).
4. `frame.sim.rate_hz` reçoit la source « plateforme » ; le projet garde la sienne en natif.
5. Le rapport dit la cadence retenue par classe, l'écart au natif, et ce qui compte en pas dans le jeu.
6. Un relevé (rejeu, script daté) joué à une autre cadence est refusé, avec les deux cadences.

## 3.16 Maths, graines, horloges

**Maths (DEC-122).** La simulation est à nous : nos maths compilées en WebAssembly. Calcul par calcul :

| Calcul | Chemin 1 | Chemin 2 | Vérification |
|---|---|---|---|
| maths de la simulation (`math.deterministic`) | recalculées dans le module | recalculées | identité d'architecture étendue à `wasm32-unknown-unknown` : mêmes sorties que arm64 et x86-64 sur les jeux d'essai |
| SIMD relâché | interdit dans ce chemin de calcul | interdit | `deterministic_math_has_no_relaxed_simd` |
| positions envoyées à la présentation | converties en `f32` par origine locale | sans objet | tolérance visuelle (FLIP) |
| calculs de Trillion3D (rendu, son) | non vérifiés : présentation seulement | sans objet | — |

Les chiffres de Q-M2 (socle §3.11.3) servent de départ : glam `f64` égal au natif pour M1, M2, M3, M6,
M9 ; l'essai d'identité tranche pour `wasm32`.

**Graines.** Avant toute graine, le code généré du Worker (ou de l'hôte au chemin 2) lit 32 octets de
`crypto.getRandomValues` et les donne au moteur : graines des tables, graine de session, jeton du
processus (socle, décision 040 ; commandes, décision 052). Essai : deux exécutions, deux graines
différentes.

**Horloges.** Horloge monotone par `performance.now()` (socle §3.3). Date du monde : l'hôte pose la
source (`UtcClock::set_host_source`) avant le premier pas. **Tranché** (décision 022 du socle, point 2 :
`P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/amendements/021-la-conformite-de-reglages-l1.md`) : avant toute source,
`utc()` rend `None` et l'échantillon porte `pending`, jamais l'époque comme une vraie date. Le texte de
`core` ne porte pas encore cette règle : le lot `export-web-raccord-socle` l'écrit dans la partie
« temps » de `core` (`004-core-t3dd-base-handles-identifiants-t.md`).

## 3.17 Sauvegarde et stockage

- Le module écrit par `StorageBackend` (commandes §3.17). Au chemin 1 aussi, la réalisation est
  **`WebStorage`** (OPFS dans le Worker, table dans IndexedDB), pas le stockage de Trillion3D : un seul
  code, aucune demande. Précision demandée à `commandes` (R-EW-3, §13.3).
- Format : celui de la sauvegarde du moteur, binaire et versionné (EX-16 écartée).
- Persistance : `navigator.storage.persist()` demandé à la première sauvegarde ; refusé, le jeu le dit
  et offre l'export de la sauvegarde en fichier (Safari plafonne à sept jours hors installation, `023`
  étude, §3.7).
- Le cache d'assets (chemin 2) se reconstruit toujours ; une sauvegarde n'y vit jamais.

## 3.18 Demandes à Trillion3D (T3D-12, DEC-055)

L'export les écrit dans `<out>/web/trillion3d/requests.json` ; `project.web.requests` les lit. Le
mainteneur les réalise dans Trillion3D. Aucun agent ne modifie Trillion3D.

| Id | Demande | Pourquoi | Repli tant qu'elle manque |
|---|---|---|---|
| T3D-D1 | Un **chargeur de module de jeu** dans le lecteur : lance un Worker, instancie le `.wasm` en flux, crée les deux files du pont, transmet les entrées brutes et la manette interrogée | DEC-041, Q-5, Q-7 | aucun : sans elle, le chemin 1 n'a pas de logique ; l'export est bloqué et le dit |
| T3D-D2 | Des **acteurs pilotés de l'extérieur** : positions écrites par le module à chaque pas, interpolées par le lecteur, sans corps physique | §3.1 | aucun |
| T3D-D3 | Des **poses données** : la palette d'os d'un personnage vient du module | animation qui compte pour le jeu (019, `CombatBones` DEC-360) | graphe d'animation converti vers celui de Trillion3D, réduit et dit |
| T3D-D4 | **Son par événements** venus du pont | §3.11 | sons perdus, dits |
| T3D-D5 | **Valeurs d'interface et événements** par le pont, sur nos documents convertis | §3.10 | interface statique, dite |
| T3D-D6 | **Politique de sécurité** : `connect-src` vers les serveurs que le manifeste déclare ; `'wasm-unsafe-eval'` | réseau du module (§3.36), compilation du module | réseau perdu, dit |
| T3D-D7 | Le **lecteur en paquet versionné** : fichiers statiques, schéma, liste des modules, produits par une ligne de commande depuis un commit | Q-3, Q-19, export sans navigateur | aucun : l'export est bloqué |
| T3D-D8 | Le **compilateur d'assets construit sur Windows et Linux** | `EW-F11` | export du chemin 1 bloqué hors macOS arm64, dit |
| T3D-D9 | Le **rattrapage de pas réglable** au-delà de 4 dans l'horloge du monde du lecteur, pour la présentation | `EW-F10` | ralenti fort dit au rapport |

La liste porte la version du pont (`t3dd_game_abi`) et le commit épinglé.

## 3.19 Hébergement, navigateurs, licences

- **Fichiers d'en-têtes** écrits dans le dossier : `_headers` (hébergeurs courants) et `serve.json`. Ils
  posent :
  - COOP `same-origin` et COEP `require-corp` (défaut de `project.web.isolation.coep`) ;
  - `Cross-Origin-Resource-Policy: same-origin` sur **chaque** fichier servi ;
  - **Document-Isolation-Policy** `isolate-and-require-corp`, pour un jeu dans un cadre sous Chrome ;
  - `application/wasm` ; politique de sécurité avec `'wasm-unsafe-eval'` et `connect-src`.

  Safari ne prend ni COEP `credentialless` ni Document-Isolation-Policy (`002` §1.3, R24) : sans
  `require-corp`, Safari n'aurait jamais de fils. `credentialless` reste une option, pour un site qui
  charge des ressources tierces sans `Cross-Origin-Resource-Policy` ; le rapport dit alors « sans fils
  sous Safari ».
- **Serveur de développement** (`project.web.serve`) : Rust, dans `t3dd_export_web`, sur la boucle locale ;
  il sert ces en-têtes, honore les plages, compresse en `zstd` ou Brotli à la volée, recharge la page à
  la fin d'un réexport. Il refuse toute adresse autre que la boucle locale.
- **Essai d'un hôte** (`project.web.host.check <url>`) : en-têtes reçus, plages, type des `.wasm`,
  politique de sécurité, isolation obtenue ; chaque manque a sa ligne. La ligne **« Safari est isolé »**
  vérifie COOP `same-origin`, COEP `require-corp` et `Cross-Origin-Resource-Policy` sur chaque fichier
  lu ; un seul fichier sans cet en-tête la rend fausse, avec son adresse.
- **Navigateurs garantis** (DEC-213), d'après la table MDN de décembre 2026 (`002` R24) :

  | Navigateur | Systèmes garantis | Hors liste |
  |---|---|---|
  | Chrome et Edge | Windows, macOS, ChromeOS ; Android 12 et plus (`002` §1.1) ; Linux avec un GPU Intel de 12e génération et plus | Linux avec un autre GPU |
  | Safari 26 et plus | macOS, iOS, iPadOS | — |
  | Firefox | Windows (141 et plus) ; macOS sur puce Apple (145 et plus sous macOS 26, 147 et plus avant) | Mac Intel, Linux, Android |

  Hors liste, la page dit que le navigateur bloque. Sans WebGPU : refus nommé (`blocked.browser`).
- **Version de Trillion3D** : un commit épinglé par projet (`project.web.trillion3d.commit`) ; le lecteur
  part **copié** dans le dossier (le jeu marche hors ligne) ; une adresse de réseau de diffusion est une
  option (`project.web.trillion3d.cdn`, défaut vide).
- **Licences** : les avis de licences du moteur, des crates livrées, des polices, du lecteur de Trillion3D
  et de la bibliothèque de physique partent dans `LICENSES/`. La licence de Trillion3D pour un jeu
  commercial est la question A (§13.6).

## 3.20 Reproductibilité, réexport, sortie sûre

- Chaque étape a une **empreinte** : ses entrées (contenu), ses options, la version des outils (moteur,
  compilateur Rust épinglé, `wasm-bindgen`, `wasm-opt`, commit de Trillion3D). Même empreinte : l'étape
  est sautée (D10).
- Mêmes entrées et mêmes options donnent les **mêmes octets** : dates retirées des sorties, ordres
  triés, chemins de la machine retirés (`--remap-path-prefix`, comme 023).
- La sortie s'écrit dans un dossier neuf, puis remplace l'ancienne par **renommage** : un échec laisse la
  sortie précédente et le projet intacts (D11).
- L'export tourne en tâches de service, annulable à chaque étape ; la progression part en événements
  (`project.web.progress`, §9.4).
