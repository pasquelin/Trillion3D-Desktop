# Design — Le workspace : build, outillage, profilage

| | |
|---|---|
| **Chantier** | P0 ; amendement 1 (§15) : P1, lot d'outillage LT de `core.md` |
| **Statut** | VALIDÉ |
| **Date** | 2026-11-17 (quatrième passe : séries publiées de C-1 reprises, bruit recalculé ; complété à la fusion du lot 3 par l'agent qui conduit le chantier ; passage à 1.100.0, DEC-118) ; 2026-11-17, amendement 1 : le lot d'outillage LT de P1 (§15 ; 2026-11-18, seconde passe d'amendement de P1 : passe LT7 nommée au §14, T-BUILD-4 au §15.10, puits de la plateforme réservé, compteurs à domaine, compilation du socle pour iOS et Android (§15.17)) ; 2026-11-18, troisième passe d'amendement de P1 : profil `game-release`, une crate par mécanique de jeu (§15.18) ; 2026-11-19, passe de cohérence : le défaut de `dev.bench.load_limit_percent` devient une règle lue sur la machine (§15.12, §15.19) ; 2026-11-19, préparation de la validation (DEC-223) : points à trancher par la mesure, chacun avec son défaut, son banc et sa règle ; questions A1, A2, A6 gardées au mainteneur avec leurs options, les autres closes ou passées à la mesure (§15.20) ; puis, le même jour, A1, A2 et A6 tranchées par DEC-224, toutes trois en (a) |
| **Specs d'entrée** | `docs/specs/modules-et-build.md` ; pour l'amendement 1, aussi `docs/specs/pilotage-et-automatisation.md` (par `commandes.md` et `reglages.md`) |
| **Crates concernées** | `t3dd_profiling` (couche 0) ; hors des couches : l'outil `xtask`, l'exemple `examples/p0-profilage` et, par l'amendement 1, la bibliothèque des bancs `bench-runner` (`bench/shared`) |
| **Designs dont celui-ci dépend** | P0 : aucun. Amendement 1 : `core.md` (§3.6, §3.11.4, §12, §14), `commandes.md` (§3.4, §3.12.1, §3.14, §12, §13), `reglages.md` (§3.15, §9, §12, §14), tous `SOUMIS` |

Ce design est celui de P0. P0 est dispensé de la porte « design validé avant code »
(DEC-013) : le code existe déjà, livré en quatre lots. Ce document ne conçoit donc rien de
neuf. Il **consigne** les choix faits, les alternatives rejetées et les réponses aux
défauts. Il est remis avec le rapport du chantier (`docs/plan/P0-squelette.md`,
« Déroulé », point 3). Ce qui demande un accord du mainteneur y est écrit comme une
demande, jamais comme acquis (§13).

**Amendement 1 (P1).** Le §15 porte un amendement écrit en P1 : il **conçoit** le lot
d'outillage LT de `core.md` (§14 de `core.md`), qui ne peut partir qu'après sa validation.
Il ne relève pas de la dispense de DEC-013 : il passe la porte STOP-design avec `core.md`.
Là où il change un choix de P0 (outil sans dépendance, commande du banc en bash, JSON écrit
à la main, statuts de sortie), le texte de P0 est gardé comme historique et renvoie au §15.

**Aucun chiffre de durée ni de gain n'est écrit sans le nom de son fichier de résultat.**
Chaque médiane recopiée a été relue dans le fichier lui-même (`seconds.median`). La fiche
du banc, `bench/temps-de-build/README.md`, donne pour chaque série sa commande, son commit
et ses conditions ; ce design n'en reprend que les chiffres qui décident.

Sources : le code livré, lu le 2026-11-17 sur `develop` (lot 1, commit `f829e93` ; lot 2,
`7c38233` ; lot 4, `7962888` ; lot 3, `f6f4eeb`, dernier commit du lot `a669015` ;
séries publiées de C-1 lancées sur le commit `25c918e`) ; deux recherches sur le web
faites pour le chantier (client
Tracy et `unsafe`, le 2026-11-16 ; état de l'art du build Rust sous macOS, le
2026-11-17) ; `docs/plan/ETAT.md`.

## 1. Objectifs et non-objectifs

P0 livre un workspace où l'on itère vite, instrumenté dès le premier commit, dont le temps
de build est mesuré :

- la crate `t3dd_profiling` : zones CPU, tracés, noms de threads, marque de fin de frame,
  et l'interface des zones GPU horodatées, pour le profileur Tracy ; coût nul quand
  l'instrumentation est coupée à la compilation ;
- l'exemple `examples/p0-profilage`, qui montre ces zones dans Tracy ;
- l'outil `xtask` : mesure du temps de build et vérification du graphe des crates ;
- un script unique de contrôles, `tools/check.sh`, que la CI appelle étape par étape ;
- la CI et le contrôle des licences (`deny.toml`) ;
- les choix d'itération en dev, de niveau de CPU, de toolchain et de profil release,
  chacun avec sa mesure (§3.5), et le banc `bench/temps-de-build/`.

Non-objectifs, et où ils sont traités :

| Ce que P0 ne fait pas | Où |
|-----------------------|-----|
| Rechargement à chaud du code Rust. P0 ne le prépare pas : aucun contrat de cycle de vie, aucune bibliothèque rechargeable. | P7, `code-de-jeu.md` |
| Le cas difficile du rechargement : **un type change de disposition en mémoire** pendant que le programme tourne. Il est nommé ici, comme le demande le brief ; il n'est pas résolu. | P7, `code-de-jeu.md` (EX-8) |
| Ordre de démarrage tiré du graphe ; hôte et phase déclarés par données | à confier à P1 (§13, « À inscrire au brief de P1 ») |
| Registres de commandes et de réglages, auxquels l'outillage de P0 se rattachera | P1, `commandes.md`, `reglages.md` |
| Zones GPU branchées sur Metal | P2, `gpu.md` |
| Sélection du niveau de CPU au lancement | P7, `application-native.md` (écart, §13) |
| PGO et BOLT (T-BUILD-3) | P3 et après |

**En quoi ce système fait mieux qu'Unreal.** Le workspace ne touche pas à l'image : C-11
est sans objet. Il touche au temps de frame par deux voies, le profil release (T-BUILD-1)
et le niveau de CPU (T-BUILD-2) ; leur effet sur C-10 se verra à partir de P3, sur les
bancs `cmp-*`.

**Aucune mesure comparative avec Unreal n'existe en P0.** La spec ne publie aucune durée
de build : ses coûts sont des constats de lecture (`modules-et-build.md`, §10 et §15).
Le brief de P7 mesure le délai d'itération sur le banc `iteration-code-de-jeu`, mais ne
prévoit pas de le comparer à Unreal : aucune comparaison chiffrée de la boucle
d'itération n'est donc prévue au plan. Les lignes ci-dessous comparent à des mécanismes
constatés dans la spec, pas à des chiffres.

| Ce que le système fait mieux | Par rapport à quel constat de spec | Ce qui le montre |
|------------------------------|-------------------------------------|------------------|
| Aucun cycle entre crates, quelle que soit la sorte de dépendance, sans liste d'exceptions | `BLD-F4`, CL-1 : cycles « historiques » tolérés | `cargo xtask crate-graph` et son test sur le vrai workspace |
| Les règles du build sont des données, analysées sans exécuter de code | `BLD-F9` : règles en code compilé à chaque build | `crate-graph` lit `cargo metadata` — `--no-deps` pour les couches et les manifestes ; `--locked`, sans `--no-deps`, pour le graphe résolu d'un jeu (contrôle des hôtes, §15.2) —, qui n'exécute aucun script de build |
| L'itération locale est le critère | `BLD-F5`, CL-8 : le défaut favorise le build complet distribué | C-1 publié à chaque chantier ; en P0, 0,110 s sur le squelette (`bench/resultats/P0/build-time-moteur-incremental.json`, commit `25c918e`), ligne de base sans valeur de preuve pour un moteur |
| Aucune étape de génération de code séparée | `BLD-F2` | revue : aucune crate du dépôt n'a de script de build |
| Une mesure de build rejouable, dans un seul format lisible par machine, avec sa provenance | spec §16 : sorties d'analyse de formats hétérogènes | format `t3dd.build-time.v1` (§3.4) |

## 2. Exigences reprises des specs

| Exigence | Source | Prise en compte |
|----------|--------|-----------------|
| `EX-1` petits modules acycliques, vérifiés au build | spec, §14 | §3.3 : `crate-graph`, six couches ; vérifié par `tools/check.sh crate-graph` avant chaque fusion et en CI. |
| `EX-2` dépendances publiques et privées distinguées ; API peu génériques | spec | En partie. L'API de `t3dd_profiling` n'a aucun générique (§4). La distinction publique / privée n'est pas vérifiée en P0 : à confier à P1 (§13). **Depuis l'amendement 32** : le contrôle vérifie les deux sens (une dépendance nommée par l'API publique et non déclarée publique est refusée, une dépendance déclarée publique que l'API ne nomme pas aussi), lot `outils-dependances-publiques`. |
| `EX-3` hôte, phase de chargement, plateformes déclarés par données | spec | En partie : chaque crate déclare son chantier, sa couche et son design (`[package.metadata.t3dd]`). Rien ne se charge à l'exécution en P0. Hôte et phase : à confier à P1 (§13). |
| `EX-4` ordre de démarrage tiré du graphe ; arrêt inverse | spec | Tout est lié statiquement en P0. Seule exception, hors de notre code : le client Tracy démarre avant `main` dans un build instrumenté (§5). À confier à P1 (§13). |
| `EX-5` liaison dynamique en dev, statique en livraison | spec | Non tenue en P0 : rien n'est activé, faute de code à lier (§3.5). **La spec fait foi (amendement 32)** : le build **permet** la liaison dynamique des crates du moteur en développement (réglage de build `dev.build.linking`, crate `t3dd_dev_dylib`), jamais dans un jeu livré, avec un comportement identique vérifié ; son défaut se tranche par la mesure ; lot `build-liaison-dynamique`. |
| `EX-6` modifier un module feuille ne recompile que lui et ses dépendants par l'API | spec | En partie. Cargo relance le compilateur sur toutes les crates qui dépendent d'une crate modifiée ; l'incrémental limite le travail sans le borner à l'API. **« Feuille » se lit comme la spec l'emploie** (amendement 32 point 6) : un module hors du socle, qui peut avoir des dépendants, puisque EX-6 lui en donne ; pour une crate sans dépendant, c'est tenu (la mesure incrémentale échoue si un essai recompile autre chose, §3.4) ; pour une crate qui a des dépendants, ce qui est visé et le lot qui le mesure : amendement 32, point 6 ; **écart déclaré et daté** (2026-11-30 : un dépendant par une partie privée est relancé, presque sans travail refait), **accepté par le mainteneur (DEC-271)**, mesuré et publié par le lot `outils-recompilation-dependants`. |
| `EX-7` pas de génération de code séparée et bloquante | spec | Tenue : les macros procédurales s'exécutent pendant la compilation (D5). |
| `EX-8` itération à chaud sous macOS ; comportement défini quand un type change de disposition | spec | Renvoi : P7. P0 mesure la boucle « modifier, compiler, relancer » (C-1), que P7 devra battre. |
| `EX-9` un rappel de cycle de vie identique dans tous les scénarios | spec | Renvoi : P1 (démarrage) et P7 (rechargement). P0 ne crée aucun rappel. |
| `EX-10` froid, incrémental, socle, sans changement : mesurés et publiés à chaque chantier, seuils fixés par le design | spec | §3.4 et §12. P0 publie le froid, l'incrémental et le « sans changement ». La mesure « socle » n'est pas faite en P0. Seuil de l'incrémental : C-1, < 5 s. Les autres seuils se fixent en P1, sur du code (§13). |
| `EX-11` cache partageable et exécution distribuable sans changer les règles | spec | Possible par configuration (`build.rustc-wrapper`), sans toucher aux manifestes. Aucun cache retenu en P0 ; décision avant P2 (§3.5), par la règle du §15.11 ; **pas encore prise** : lot de mesure `mesure-cache-build`, avant la porte de P2 (amendement 32, point 5). |
| `EX-12` définitions déclaratives, analysables sans exécuter de code | spec | Tenue pour nos crates. Limite : le script de build d'une dépendance tierce (`tracy-client-sys`) est du code, exécuté au build, jamais à l'analyse. |

Questions de la spec :

| Question | Réponse |
|----------|---------|
| `Q-1` granularité d'un module | Pas de réponse chiffrée sur des crates vides. Une crate se scinde quand ses dépendants font dépasser C-1 ; arrêté à partir de P1. |
| `Q-2` propagation d'un changement du socle | Mesurée par la mesure « socle » à partir de P1 ; en P0, aucune crate ne dépend d'une autre. |
| `Q-3` modules rechargeables, migration d'état | P7, `code-de-jeu.md`. |
| `Q-4` greffon ajouté ou retiré sans recompiler | Sans objet en P0. P7. |
| `Q-5` ordre relatif des greffons | P1, puis P7. |
| `Q-6` cache et reproductibilité | `Cargo.lock` versionné ; preuve de coût nul construite en `--locked` ; toolchain épinglée à 1.100.0 (DEC-118) ; provenance complète dans chaque résultat. Cache : aucun en P0. |
| `Q-7` budget de démarrage dû aux modules | Rien ne se charge. Seul coût connu : 200 ms de calibration du client Tracy dans un build instrumenté (§5). Budget fixé en P1. |
| `Q-8` binaire modulaire pour l'éditeur, monolithique pour le jeu ? | Le jeu livré : statique, toujours. En développement, le build **permet** la liaison dynamique des crates du moteur (EX-5 ; amendement 32) ; elle n'est le **défaut** de la sortie de développement que sur un gain mesuré (DEC-130). |

## 3. Architecture

### 3.1 Vue d'ensemble

```text
workspace (Cargo, resolver 3, édition 2024)
├── crates/                 62 crates du moteur, six couches (tools/crates.tsv fait autorité)
│   └── t3dd_profiling      couche 0, seule crate de P0 ; les 61 autres restent vides
├── examples/p0-profilage   exemple de P0, hors couches
├── xtask                   outillage du workspace, hors couches, sans dépendance
├── tools/check.sh          tous les contrôles d'un lot, une étape par contrôle
├── .github/workflows/ci.yml  appelle tools/check.sh étape par étape
├── deny.toml               licences, sources, interdits, avis de sécurité
├── Cargo.toml              membres, lints, stack centralisée, profils
├── .cargo/config.toml      niveau de CPU, alias `xtask`
├── rust-toolchain.toml     toolchain épinglée et composants
└── bench/temps-de-build    fiche et commande du banc ; résultats dans bench/resultats/P0/
```

Membres : `crates/*`, `examples/p0-profilage`, `xtask`. Membres par défaut : `crates/*`
seulement. Un `cargo build` sans option construit donc le moteur, ni l'outil ni
l'exemple : c'est la commande que C-1 chronomètre, et l'outil ne doit pas se
chronométrer lui-même. Les commandes avec `--workspace` et `cargo run -p …` couvrent tout.

### 3.2 `t3dd_profiling` : l'instrumentation

Une seule option de compilation, la feature Cargo `instrumentation`, coupée par défaut.

- **Coupée** : chaque fonction, macro et type se compile en rien. Les gardes sont de
  taille nulle et sans destructeur ; les points d'entrée sont vides et toujours mis en
  ligne ; le client Tracy n'est même pas compilé. `tests/zero_cost.rs` le prouve : un
  programme qui appelle toute l'interface donne, octet pour octet, le même exécutable que
  le même programme sans les appels, en profil `dev` et en profil `release`. Un programme
  témoin, qui ajoute une opération par frame, doit différer : la comparaison sait donc
  distinguer deux programmes. **La preuve se fait informations de débogage coupées**
  (`--config profile.<profil>.debug=false` dans le test) : ces informations décrivent le
  texte source, qui diffère entre les variantes par construction. Le vrai profil `dev`
  garde ses tables de lignes ; la preuve porte sur le code et les données, pas sur elles.
- **Active** : les événements vont au client Tracy compilé dans l'exécutable
  (`tracy-client` 0.19.0, qui embarque Tracy 0.14.1, protocole 82). Options du client :
  `enable` et `only-localhost` seulement. Tout le reste est coupé : annonce sur le réseau,
  échantillonnage des piles, traçage du système, gestionnaire de plantage, mode
  `ondemand`.

Deux implémentations, choisies à la compilation : `sink_inert` et `sink_tracy`. Les
modules `cpu` et `gpu` sont les mêmes dans les deux builds : ils délèguent. Un binaire
relaie l'option par une feature à lui. Les builds instrumentés utilisent le profil
`profiling`, qui garde les symboles.

**Zones GPU : ce qui est livré, et ce qui attend P2 (tâche 2).**

| Livré en P0 | Attend P2 |
|-------------|-----------|
| L'interface : `GpuTimeline` (une par file de commandes), `begin_zone`, `end_zone`, `resolve`, `resynchronize`, `GpuClock`, `GpuTimestampSlot`, `GpuTimelineError` | Tout ce que fait un backend : lire l'horloge du GPU, l'échantillonner dans le flux de commandes, relire les instants (`gpu.md`) |
| La tenue des numéros de requête (`TimestampRing`) : quelques compteurs, ni allocation ni verrou | Le branchement sur Metal (`t3dd_gpu_metal`) |
| Des tests avec une horloge inventée | Une capture réelle de zones GPU dans Tracy |

Le contrat avec le backend : il ne doit **jamais attendre** le GPU. Il rend chaque instant
quand le GPU a exécuté les commandes, le plus ancien d'abord. Sans instrumentation,
`begin_zone` et `end_zone` rendent toujours `None` : un backend qui traite chaque numéro
sous son propre `if let Some(slot)` ne laisse rien dans l'exécutable.

La bibliothèque cliente n'offre pas encore l'étiquette Metal : une timeline Metal porte
l'étiquette Vulkan dans le profileur, et son nom la distingue. C'est le ticket #134 de
`rust_tracy_client`, ouvert (https://github.com/nagisa/rust_tracy_client/issues/134) ;
Tracy lui-même a cette étiquette.

### 3.3 `xtask crate-graph` : les couches et les cycles

- **Trois déclarations de la couche d'une crate** : la table `tools/crates.tsv`, qui fait
  autorité ; le manifeste de la crate ; la carte générée `docs/architecture/crates.md`.
  Les trois doivent concorder, pour qu'aucune ne puisse être pliée.
- **Toutes les sortes de dépendances sont suivies** : normales, de script de build, de
  développement. Cargo accepte un cycle qui passe par une dépendance de développement ;
  l'outil le refuse.
- **Une option `test-support` n'est allumée que par une déclaration de `[dev-dependencies]`** ;
  elle est refusée quand une déclaration de `[dependencies]` ou une option d'une crate
  l'allume, et quand elle-même allume une dépendance ou une option (elle s'écrit
  `test-support = []`). Une dépendance d'essai d'une crate sur elle-même qui n'allume que
  `test-support` n'est pas un cycle. (Amendement 33 points 9 à 13.)
- **Le moteur ne dépend jamais de ce qui vit hors de `crates/`** (outillage, exemples,
  bancs). Ce qui vit hors de `crates/` n'a pas de couche et peut dépendre du moteur.
- **Recherche des cycles itérative** : la profondeur du graphe ne borne pas la pile du
  programme.
- **Le test porte sur le vrai workspace**, en plus des workspaces d'essai.
- **Chemin hors du workspace.** Une crate prise d'un chemin hors du workspace échapperait
  aux couches et au contrôle des licences. L'agent qui conduit le chantier a vérifié, le
  2026-11-17, avec `cargo-deny` 0.21.0 et le `deny.toml` du dépôt, ce que `cargo-deny`
  en voit. Premier essai : un membre dépend par chemin de deux crates hors du workspace,
  l'une publiable, l'autre `publish = false`. Second essai : un vrai `[patch.crates-io]`
  vers un chemin ; son paquet sort de `Cargo.lock` sans ligne `source`, et
  `cargo metadata --no-deps` le montre comme une crate de registre. Constat : le contrôle
  `sources` ne regarde pas une dépendance par chemin, et le contrôle des licences saute
  une crate `publish = false`. `crate-graph` ferme ce trou par deux contrôles : un membre
  ne dépend d'un chemin que là où vit un autre membre ; tout paquet que `Cargo.lock`
  liste sans source doit être un membre. Le second attrape `[patch]` et `[replace]`.
  Limite : la clé `paths` de la configuration de Cargo n'est vue ni par l'un ni par
  l'autre.
- **La carte est lue par ses titres en français** (`### Couche N`), dans une
  documentation provisoire (DEC-059). Si la carte est traduite, le générateur
  `tools/gen-carte-crates.sh` et la constante de l'outil changent dans le même commit. Si
  l'un change sans l'autre, la vérification échoue bruyamment : la carte ne liste plus
  aucune crate. Si la carte disparaît, la vérification garde la table et les manifestes.

### 3.4 `xtask build-time` : la mesure du temps de build

Trois mesures, une commande chacune : `cold` (dossier de build vide), `incremental` (une
ligne modifiée dans une crate feuille), `no-change` (rien de changé). Chaque mesure fait
des essais chronométrés et publie leur médiane, leurs extrêmes et chaque essai.

**Le protocole.**

1. Tout ce qui peut refuser la mesure est vérifié avant le premier build.
2. **L'arbre de travail n'est jamais écrit.** La mesure copie le workspace tel que git le
   voit (fichiers suivis et fichiers que git suivrait), puis construit et modifie la
   copie.
3. **Le dossier de la mesure** (par défaut `<dossier de build>/xtask/build-time`) porte
   un fichier marqueur : seul un dossier marqué, ou vide, est repris. Un `.gitignore` y
   est écrit. Il est renommé avant d'être effacé : un effacement interrompu laisse un
   dossier que le passage suivant retire.
4. **Un verrou**, tenu pendant toute la mesure, refuse deux mesures dans le même dossier.
   « Un seul banc à la fois sur la machine » est tenu par la commande du banc, pour les
   séries qu'elle lance (voir plus bas) ; une mesure lancée à la main, hors d'elle, reste
   sous la seule consigne.
5. **La commande chronométrée est le build qu'on tape**, pointé sur la copie et lancé
   depuis sa racine : `cargo build --profile <profil> --manifest-path <copie>/Cargo.toml
   --target-dir <cible> --config build.build-dir=<cible> [arguments après --]`. Le
   dossier des fichiers intermédiaires est épinglé au même endroit : un `build-dir`
   configuré ailleurs ne peut pas réchauffer un build froid. Aucun message lisible par
   machine n'est demandé : il coûterait du temps.
6. **L'horloge n'entoure que `cargo`.** Copie, vidage, modification et inspection se font
   hors du chronomètre.
7. **Aucun build caché.** Un build d'amorçage, annoncé et non chronométré, liste les
   unités. La mesure incrémentale fait aussi un build de sonde non chronométré : chaque
   essai mesure ensuite le même changement, une ligne du corps d'une fonction.
8. **Un essai mesure ce que sa mesure dit, ou rien n'est publié.** Un essai froid compile
   toutes les unités ; un essai sans changement, aucune ; un essai incrémental, la crate
   modifiée et, si c'est permis, ses dépendants. Ce qu'un essai a compilé se lit sur les
   fichiers que Cargo a annoncés pour chaque unité (date et taille), après le build.

Deux angles morts du contrôle par les dates de fichiers, écrits dans le code. Un script
de build relancé qui ne réécrit pas sa bibliothèque ne se voit pas. Une unité recompilée
plus vite que la précision des dates de fichiers, en fichiers de même taille, non plus.

**La mesure incrémentale.**

- La crate modifiée par défaut est la feuille du haut du graphe, lue par la mesure dans
  l'espace de travail qu'elle mesure (amendement 34) : parmi les membres par défaut dont aucun
  membre ne dépend et qui peuvent porter la sonde, celui qui dépend du plus de membres. La
  mesure refuse une crate nommée qui a des dépendants, sauf `--allow-dependents`.
- La sonde est une fonction `xtask_build_time_probe`, ajoutée à la bibliothèque de la
  crate (à défaut, à son binaire).
- **À P0, aucune édition de liens dans la charge par défaut** : les membres par défaut étaient
  des bibliothèques. Le lot 3 a donc mesuré deux charges (§3.5) : « moteur », celle que C-1
  chronomètre, et « exemple », qui relie un vrai exécutable. Depuis que le membre par défaut
  `t3dd_editor` porte un exécutable, la charge « moteur » en relie un elle aussi, au froid
  comme en incrémental (amendement 34, point 3).
- **La mesure « socle » d'EX-10** : `--modified-crate t3dd_base --allow-dependents`. Non
  faite en P0 (§12).

**Le format `t3dd.build-time.v1`.** Un document JSON par mesure.

| Champ | Contenu |
|-------|---------|
| `format`, `measure` | identifiant et version du format ; `cold`, `incremental` ou `no-change` |
| `command`, `measured_command`, `paths_relative_to` | la commande qui rejoue la mesure ; la commande chronométrée ; `workspace root` |
| `date`, `commit`, `tree_changes` | date UTC ; commit ; chemins qui diffèrent du commit, chacun avec l'empreinte de son contenu |
| `machine` | modèle, puce, architecture, processeurs, mémoire, système, source d'énergie, mode basse consommation, mode d'énergie |
| `toolchain` | Cargo, compilateur, hôte, LLVM ; première ligne de version de l'éditeur de liens et du compilateur C |
| `environment` | les variables qui pèsent sur le build et qui sont posées |
| `cargo_configuration_files` | les fichiers de configuration que Cargo fusionne, avec leur empreinte, et si le commit les contient |
| `parameters` | essais, profil, crate et fichier modifiés, dépendants recompilés, `allow_dependents`, `keep_build_directory`, dossier de build, arguments de Cargo |
| `workspace` | membres au total, membres construits, unités |
| `trials` | secondes et unités compilées de chaque essai, avec leurs noms sauf pour un essai froid |
| `thermal_state` | ce que le système écrit de l'état thermique, avant et après les essais |
| `seconds` | `median`, `min`, `max` |

- **La médiane** : l'essai du milieu, ou la moyenne des deux du milieu pour un nombre pair.
- **Les durées** sont tronquées à la microseconde.
- **Politique de version.** Un programme qui lit un résultat vérifie sa version. Le format
  a reçu des champs pendant P0, avant toute publication. `v1` est figé par les premiers
  résultats publiés, ceux du lot 3 : désormais, un champ ajouté ou un sens changé fait
  passer à `v2`.

**La provenance.** Ni le contenu des fichiers de configuration (seulement leur empreinte),
ni les variables hors de la liste, ni le nom de l'utilisateur ne sont enregistrés.

- **Étiquettes.** Dans le résultat, le dossier personnel s'écrit `<home>` et le dossier de
  Cargo `<cargo home>`. Quand `CARGO_HOME` désigne sa place par défaut, sa valeur s'écrit
  `<default>`. Limite, déduite du code et non essayée : seul le texte exact du dossier
  personnel est remplacé ; une autre casse ou un lien symbolique passe.
- **Empreintes** : FNV-1a sur 64 bits. Elles distinguent deux contenus ; elles ne
  protègent rien.
- **Variables enregistrées** : celles que lisent Cargo et le compilateur ; celles qui
  choisissent l'éditeur de liens du système, le SDK et le compilateur C ; celles qui
  partagent les tâches avec un autre outil ; les familles `CARGO_BUILD_`,
  `CARGO_PROFILE_`, `CARGO_TARGET_`, `CARGO_UNSTABLE_`. `CI` en fait partie : depuis
  Cargo 1.99, elle coupe l'incrémental par défaut
  (https://github.com/rust-lang/rust/blob/master/RELEASES.md).
- **Conditions** : une machine hors secteur ou en mode basse consommation est signalée
  avant la mesure, qui continue.

Ce que le résultat n'enregistre pas (la fiche le note à la main) : le SDK utilisé quand
`SDKROOT` n'est pas posé, la version de Xcode, les autres programmes qui tournent
(relevés par la commande du banc, `*.conditions.txt`), l'arbre parent dont Cargo lit la
configuration. L'état thermique ne donne que des niveaux d'alerte, ni température ni
fréquence.

**Pièges du protocole** (fiche du banc, « Pièges connus ») :

- **Un arbre de travail rangé dans le dépôt principal** (`.claude/worktrees/…`) lit aussi
  le `.cargo/config.toml` du dépôt principal : Cargo remonte les dossiers parents. Les
  résultats du lot 3 listent deux fichiers de configuration, et le compilateur a reçu
  deux fois `-C target-cpu=apple-m1`, sans effet
  (`bench/resultats/P0/configuration-heritee.txt`). Une configuration différente sur la
  branche du dépôt principal se mélangerait à celle du lot.
- **`RUSTFLAGS`** remplace les options de `.cargo/config.toml` : une variante passe par
  `--config`, dont les tableaux s'ajoutent (le dernier `-C target-cpu` l'emporte).
- **Un résultat écrit dans l'arbre** fausse la mesure suivante : la commande du banc
  refuse un dossier de résultats dans le workspace.
- **Une machine qui n'est pas au repos** : voir §3.5, « Ce que valent ces chiffres ».

**Plateformes.** Seul macOS renseigne la machine ; ailleurs ces champs valent `null`. La
commande de rejeu est écrite pour un shell POSIX. Sous Linux et Windows, seule la CI fait
tourner l'outil, sans que rien n'y vaille mesure.

**Sans dépendance.** L'outil lit et écrit le JSON à la main et lit sa ligne de commande à
la main. Toute dépendance entrerait dans `Cargo.lock` et serait compilée par tout build
`--workspace`, CI comprise (§11). *Changé par l'amendement 1 (§15.1) : en P1, `xtask`
dépend de `t3dd_command`, de `bench-runner` et des analyseurs du registre ; le format passe
à `t3dd.build-time.v2` (§15.5).*

**La commande du banc**, `bench/temps-de-build/measure.sh`, lance une série de `cargo
xtask build-time` :

- elle tient un verrou pour toute la machine pendant sa série (un dossier dans `/tmp`,
  avec le numéro du processus qui le tient, retiré à la fin, interruption comprise) :
  « un seul banc à la fois » est tenu par l'outillage, pour les séries qu'elle lance ;
- elle refuse de partir (statut 3) si ce verrou est pris, si un `rustc`, un `cargo` ou
  l'outil de mesure tourne, si l'arbre a des changements, si le dossier de résultats est
  dans le workspace (chemins résolus), ou si un fichier de la série existe déjà ;
- elle attend que la **charge totale des autres programmes** (somme de leurs `%cpu`, lue
  par `ps` sous `LC_ALL=C`) passe sous une limite, puis refait ses refus avant de lancer ;
- elle relève les conditions avant et après (`<nom>.conditions.txt`), dossier personnel,
  nom de l'utilisateur et dossier de résultats masqués, chaque chemin pris à la lettre ;
- elle lit trois réglages dans l'environnement (§9), en base 10 ; une variable posée
  mais vide est refusée ;
- elle sort en statut 2 sur une ligne de commande ou un réglage mal compris, ou un
  dossier personnel, un nom d'utilisateur ou un dossier de résultats qui contient un
  retour à la ligne ; en 4 quand la charge ne se lit pas avant la série ; en 5 quand le
  masquage des chemins échoue. Ces statuts dépassent le « 0, 1 ou 2 » du §9, qui vaut
  pour `tools/check.sh` et `cargo xtask` : l'écart est inscrit au §13, à régler au
  portage de la commande en Rust (DEC-100).

Elle a pris sa forme actuelle après la plupart des séries : son historique est dans la
fiche (« Protocole »), retouches de P1 comprises (`lot/P1-conformity-script-fixes` :
masquage à la lettre, locale C, statuts 2 et 5). Les six séries publiées de C-1 ont été reprises avec sa version
`2f6a5f7`, qui a corrigé la règle d'attente ; le verrou, le refus de l'outil de mesure et
la lecture des réglages sont venus après, sans reprise des séries (§3.5, et l'écart
déclaré au §13). C'est un script bash, comme `tools/check.sh` : la question qu'il pose
face à DEC-010 est au §13.

### 3.5 Les choix de build du lot 3

Tâches 4, 5, 6, 8 et 11 du brief. Pour chaque choix : la décision, sa raison, les
chiffres qui décident, ce qui se remesure en P1. Le détail des séries est dans la fiche,
à la section nommée. Les fichiers cités sont sous `bench/resultats/P0/`.

**Ce que valent ces chiffres.**

- **Un squelette, pas un moteur.** 61 crates vides, `t3dd_profiling` et un petit exemple.
  Un écart mesuré ici ne se transpose pas à un moteur complet. Chaque choix ci-dessous se
  remesure en P1.
- **Une machine qui n'était pas au repos** (fiche, « Conditions réelles de cette nuit ») :
  secteur, mode haute performance, aucune alerte thermique, mais d'autres programmes et
  d'autres agents au travail. Les séries publiées de C-1 sont toutes parties sous la
  limite de 400 %, après une attente de 10 à 170 s ; la charge des autres programmes est
  remontée avant, pendant ou après plusieurs d'entre elles, jusqu'à 756 %
  (`build-time-*.conditions.txt`). Une première série `nightly-exemple-cold-temoin-native`,
  lancée juste après deux processus très actifs, a été écartée et refaite ; son relevé et
  son résultat ont été écrasés par la reprise.
- **Des conditions qui ne sont pas les mêmes pour toutes les séries.** Le protocole a eu
  quatre versions (fiche, « Protocole ») : sans attente ; attente sur le seul processus le
  plus occupé ; première version de `measure.sh` ; version corrigée, qui attend sur la
  charge totale. Seules les six séries publiées de C-1 et les quatre
  `nightly-moteur-*-final` ont la dernière. Les séries plus anciennes restent dans
  `variantes/`, comme comparaisons et comme séries identiques pour mesurer le bruit ; les
  anciennes séries publiées portent le suffixe `-1703784`.
- **Le bruit, mesuré sur tous les ensembles de séries identiques** (fiche, « Le bruit » :
  21 ensembles, avec leurs fichiers). Plus grande dispersion observée, par build :

  | Build | Plus grande dispersion entre séries identiques |
  |-------|-----------------------------------------------:|
  | exemple, à froid | 16,4 % |
  | exemple, incrémental | 10,6 % |
  | exemple, sans changement | 12,4 % |
  | moteur, à froid | 33,5 % |
  | moteur, incrémental | 21,4 % |
  | moteur, sans changement | 22,2 % |
  | release | non mesurée : aucune paire de séries identiques |

  Les plus grandes viennent de séries lancées à des moments différents de la nuit, sous
  des charges différentes.
- **Règle de lecture de ce design**, celle de la fiche : un écart plus petit que la plus
  grande dispersion de son build s'écrit « dans le bruit » ; on n'en conclut rien. Pour un
  build release, on applique celle du même build en dev.

**C-1 et les chiffres publiés** (commit `25c918e`, `measure.sh` corrigé, toolchain
1.99.1, profil dev, plancher `apple-m1`, arbre propre ; fiche, « Résultats publiés ») :

| Charge | Mesure | Médiane | Plus court – plus long | Fichier |
|--------|--------|--------:|------------------------|---------|
| moteur | froid | 0,611 s | 0,596 – 0,626 s | `bench/resultats/P0/build-time-moteur-cold.json` |
| moteur | **incrémental (C-1)** | **0,110 s** | 0,105 – 0,120 s | `bench/resultats/P0/build-time-moteur-incremental.json` |
| moteur | sans changement | 0,057 s | 0,057 – 0,066 s | `bench/resultats/P0/build-time-moteur-no-change.json` |
| exemple | froid | 4,454 s | 4,381 – 4,611 s | `bench/resultats/P0/build-time-exemple-cold.json` |
| exemple | incrémental | 0,178 s | 0,170 – 0,209 s | `bench/resultats/P0/build-time-exemple-incremental.json` |
| exemple | sans changement | 0,030 s | 0,027 – 0,035 s | `bench/resultats/P0/build-time-exemple-no-change.json` |

« Moteur » : `cargo build` sans argument, 62 crates, aucun exécutable lié. « Exemple » :
`-- --package p0-profilage --features instrumentation`, l'exemple modifié en
incrémental, un exécutable lié, le client C++ de Tracy compilé. **C-1 est tenu**, 0,110 s
pour un seuil de 5 s, sur un squelette : une ligne de base. Le build à froid du moteur
varie de 0,476 s (`variantes/moteur-cold-temoin.json`) à 0,636 s
(`variantes/build-time-moteur-cold-1703784.json`) selon la série cette nuit : 0,611 s est
une série parmi d'autres, pas un état stable. À remesurer en P1 et à chaque chantier.

**Éditeur de liens en dev (tâche 4 ; fiche, « Éditeur de liens »).**

- **Décision : l'éditeur de liens d'Apple, par défaut, rien à configurer.**
- **Raison** : en 1.99.1, lld, livré avec la toolchain (lld 23.1.1), ne lisait pas le
  SDK de Xcode 27.2 (`lieurs.txt`). En 1.100.0 (lld 23.1.5), un programme d'essai a lié
  avec ce SDK (essai du 2026-11-17, pas une mesure : `rustc +1.100.0 m.rs -C
  target-cpu=apple-m1 -C linker=rust-lld`, SDK 27.2, puis l'exemple `p0-profilage` ;
  la sortie est dans `bench/resultats/P1/lieurs-1.100.txt`, sur la méthode de
  `bench/resultats/P0/lieurs.txt`). Les autres options n'existent pas ici : l'ancien mode de
  l'éditeur d'Apple a disparu de Xcode 27.2 (`-ld_classic` est ignoré avec un
  avertissement) ; mold n'existe pas sous macOS ; les autres façons d'appeler lld
  échouent ou demandent des options instables (`lieurs.txt`).
- **Chiffres**, avec le SDK 26.5, face à un témoin du même SDK, charge « exemple » :
  - incrémental : 0,142 s (0,141 – 0,145) contre 0,157 s (0,154 – 0,159), −9,7 % ;
    étendues disjointes, mais sous la dispersion de ce build (10,6 %) : dans le bruit
    (`variantes/exemple-incremental-sdk26-rust-lld.json`,
    `variantes/exemple-incremental-sdk26-temoin.json`) ;
  - froid : 5,432 s (5,360 – 5,554) contre 5,304 s (5,290 – 5,346), +2,4 % ; dans le bruit
    (16,4 %) (`variantes/exemple-cold-sdk26-rust-lld.json`,
    `variantes/exemple-cold-sdk26-temoin.json`).
- Le choix a été fait sur le SDK que lld ne lisait pas en 1.99.1, sur aucun chiffre ; il
  reste en 1.100.0 tant que le gain de lld avec le SDK 27.2 n'est pas chiffré. **À
  remesurer en P1**, quand un exécutable liera le moteur, et à chaque nouvelle toolchain.

**Backend Cranelift (tâches 4 et 6 ; fiche, « Backend Cranelift »).**

- **Décision : pas de Cranelift.**
- **Raison**, qui ne repose sur aucun gain à froid : il demande la nightly (DEC-045) ; il
  refuse le plancher de CPU (`apple-m1`, `apple-m2`, `generic` : seul `native` passe) ;
  il avertit d'un mélange d'ABI (`cranelift.txt`) ; et il ne gagne rien en incrémental,
  où il perd même sur la charge de C-1.
- **Chiffres** (Cranelift et témoin LLVM, tous deux en `native`, nightly) :
  - exemple, froid, configuration finale : 3,607 s (3,483 – 3,767) contre 3,964 s
    (3,901 – 4,067), −9,0 % (`variantes/nightly-exemple-cold-cranelift-native-final.json`,
    `variantes/nightly-exemple-cold-temoin-native-final.json`). Étendues disjointes, mais
    **une seule série, sous la dispersion de ce build (16,4 %) : dans le bruit, gain non
    établi** ;
  - exemple, froid, configuration d'origine : 3,896 s (3,815 – 3,960) contre 5,375 s
    (5,352 – 5,433), −27,5 %, au-delà du bruit ; mais l'essentiel venait de `cc`, que LLVM
    compilait alors au niveau 3 (`variantes/nightly-exemple-cold-cranelift-native.json`,
    `variantes/nightly-exemple-cold-temoin-native.json`) ;
  - exemple, incrémental, configuration d'origine : 0,166 s puis 0,163 s contre 0,173 s
    puis 0,165 s, étendues qui se recouvrent : dans le bruit
    (`variantes/nightly-exemple-incremental-cranelift-native.json`, sa reprise, et leurs
    témoins `…-temoin-native*.json`) ;
  - moteur, incrémental, la charge de C-1 : 0,106 s (0,094 – 0,129) contre 0,086 s
    (0,083 – 0,087), +24,5 %, au-delà de la dispersion de ce build (21,4 %) : **une
    perte**, sur une seule paire de séries
    (`variantes/nightly-moteur-incremental-cranelift-native.json`,
    `variantes/nightly-moteur-incremental-temoin-native.json`).
- **À remesurer en P1**, sur du code où la génération de code pèse.

**Liaison dynamique (tâche 4, EX-5 ; fiche, « Liaison dynamique »).**

- **Décision : rien d'activé.**
- **Raison** : aucune crate du moteur n'a de code à lier. Seule la bibliothèque standard
  liée dynamiquement dans l'exemple (`-C prefer-dynamic`) se mesurait. À froid, 5,463 s
  (5,429 – 5,530) contre 5,385 s (5,332 – 5,406), +1,4 % : étendues disjointes, écart
  dans le bruit (16,4 %). En incrémental, 0,156 s (0,156 – 0,167) contre 0,157 s (0,152 – 0,158) :
  étendues qui se recouvrent (`variantes/exemple-cold-prefer-dynamic.json`,
  `variantes/exemple-incremental-prefer-dynamic.json`, et leurs témoins
  `variantes/exemple-cold-temoin.json`, `variantes/exemple-incremental-temoin.json`). L'exécutable ne tourne pas lancé seul : il ne trouve
  pas la bibliothèque standard (`liaison-dynamique.txt`).
- **Non mesuré** : la liaison dynamique des crates du moteur. La fiche décrit le mécanisme
  à essayer en P1 (une crate `dylib` qui réexporte la façade, activée par une feature de
  développement, jamais dans un build livré) et sa commande de mesure.

**Profil dev (tâche 4 ; fiche, « Profil dev »).**

- **Décision** : `debug = "line-tables-only"` reste. **Seul changement de valeur du profil
  dev** : `cc`, `shlex` et `find-msvc-tools`, qui ne font que piloter un script de build,
  passent à `opt-level = 0` (commit `68e1c23`).
- **Chiffres** :
  - `cc` et ses deux dépendances au niveau 0, exemple, froid : 3,828 s (3,804 – 3,912)
    contre 5,402 s (5,357 – 5,567), −29,1 % ; étendues disjointes, au-delà du bruit
    (16,4 %) (`variantes/exemple-cold-cc-o0.json`, `variantes/exemple-cold-temoin-2.json`).
    **C'est le seul gain du lot qui se lit.** Entre les séries publiées d'avant et d'après
    le changement, le build à froid de l'exemple passe de 5,536 s (commit `fb2c882`, lue
    par `git show 3918d91:bench/resultats/P0/build-time-exemple-cold.json`) à 4,454 s
    (`build-time-exemple-cold.json`), −19,5 %, au-delà du bruit lui aussi ;
  - l'incrémental n'en dépend pas : ce n'est pas une mesure, mais la composition du build.
    Chaque essai incrémental ne recompile que l'exécutable de l'exemple (champ
    `rebuilt_units`), où `cc` n'entre pas ;
  - la même intention par `[profile.dev.build-override]` : 5,624 s (5,362 – 5,649) contre
    5,402 s, étendues qui se recouvrent, aucun gain, car la table
    `[profile.dev.package."*"]` l'emporte sur elle
    (`variantes/exemple-cold-build-override-o0.json`) ;
  - informations de débogage complètes : à froid 5,462 s (5,422 – 5,479) contre 5,385 s
    (5,332 – 5,406), étendues disjointes ; en incrémental 0,161 s (0,157 – 0,163) contre
    0,157 s (0,152 – 0,158), +2,3 %, étendues qui se recouvrent ; les deux écarts sont
    dans le bruit (16,4 % et 10,6 %) (`variantes/exemple-cold-debug-full.json`,
    `variantes/exemple-incremental-debug-full.json`, mêmes témoins que ci-dessus) ;
- **À remesurer en P1**, quand les macros procédurales amèneront `syn`, `quote` et
  `proc-macro2`, compilées elles aussi pour le build. Non mesurés en P0 :
  `split-debuginfo`, `codegen-units`, le niveau d'optimisation de nos crates.

**Niveaux de CPU (tâche 5, T-BUILD-2 ; fiche, « Niveaux de CPU »).**

- **Décision** : seul le plancher `apple-m1` est activé. Un banc se construit au niveau de
  la machine par `--config 'target.aarch64-apple-darwin.rustflags=["-C","target-cpu=apple-m2"]'`
  et un dossier de build à lui ; jamais par `RUSTFLAGS`.
- **Faits** : `apple-m2` ajoute `bf16`, `bti` et `i8mm` à `apple-m1` ; `native` vaut
  `apple-m2` sur la machine (`niveaux-cpu.txt`). Les deux builds release coûtent autant :
  5,475 s (5,450 – 5,503) et 5,481 s (5,413 – 5,621), +0,1 %, étendues qui se
  recouvrent, dans le bruit
  (`variantes/exemple-release-cold-apple-m1.json`, `variantes/exemple-release-cold-apple-m2.json`).
  Le gain d'exécution de `apple-m2` n'est pas mesuré.
- **`is_aarch64_feature_detected!` répond juste sous macOS** : compilé au plancher, un
  programme d'essai répond vrai pour `i8mm`, `bf16` et `bti`, et `sysctl` le confirme
  (`niveaux-cpu.txt`). La documentation de la macro n'est pas à jour pour macOS.
- **Le mécanisme de sélection au lancement n'est pas livré** : écart à T-BUILD-2 (§13).
  Recommandation du lot 3, à trancher en P7 : sur Apple, un exécutable au plancher et des
  noyaux choisis à l'exécution ; sur x86-64, un exécutable par niveau et un lanceur.
  x86-64-v3 : décrit, non exécutable ici.

**Toolchain (tâche 6, DEC-045 ; fiche, « Toolchain »).**

- **Décision : épinglée à 1.100.0** (`rust-toolchain.toml`, DEC-118), la stable du
  2026-11-12. P0 l'avait épinglée à 1.99.1 parce que Cargo 1.100 change la disposition de
  son dossier de build ; l'outil de mesure n'avait rien à adapter : il suit les fichiers
  que lui annoncent les messages JSON de Cargo, pas les chemins du dossier, et ses tests
  passent en 1.100.0. Les chiffres de temps de build de ce §3.5 ont été pris en 1.99.1 ;
  ceux de C-1 se refont en P1 avec 1.100.0.
- **Ce que la nightly ferait gagner** (`nightly-2026-11-16`) :
  - la nightly seule, configuration finale : à froid 3,948 s (3,912 – 4,013) puis
    4,043 s (3,991 – 4,098), contre la série stable publiée, 4,454 s (4,381 – 4,611) :
    −11,4 % puis −9,2 %, dans le bruit (16,4 %) ; en incrémental 0,163 s (0,160 – 0,164)
    contre 0,178 s (0,170 – 0,209), −8,6 %, dans le bruit (10,6 %)
    (`variantes/nightly-exemple-cold-temoin-final.json`, sa reprise,
    `variantes/nightly-exemple-incremental-temoin-final.json`,
    `build-time-exemple-cold.json`, `build-time-exemple-incremental.json`). **Ces séries
    ne se comparent pas directement** : la nightly a tourné sur le commit `68e1c23`, la
    série stable sur `25c918e`, à un autre moment de la nuit et sous une autre version du
    protocole ; entre les deux commits, aucune valeur de configuration ne change ;
  - frontal parallèle (`-Zthreads=8`), configuration finale : 4,214 s (3,907 – 4,571)
    puis 3,888 s (3,794 – 4,054), contre 3,948 s puis 4,043 s, étendues qui se
    recouvrent ; dans le bruit (`variantes/nightly-exemple-cold-threads8-final.json`, sa
    reprise) ;
  - frontal parallèle, configuration d'origine (commit `ff7bc3c`) : 5,308 s
    (5,173 – 5,377) contre 5,586 s (5,331 – 5,607), −5,0 %, étendues qui se recouvrent ;
    puis 5,153 s (5,101 – 5,165) contre 5,574 s (5,422 – 5,772), −7,6 %, étendues
    disjointes (`variantes/nightly-exemple-cold-threads8.json`, sa reprise, contre
    `variantes/nightly-exemple-cold-temoin.json` et sa reprise) ; les deux dans le bruit
    (16,4 %) ;
  - frontal parallèle, charge « moteur » : six paires, toutes plus lentes de 6 à 15 %,
    toutes dans le bruit de la charge (`variantes/nightly-moteur-*-threads8*.json` et
    leurs témoins ; les dernières, `…-final.json`, reprises sur `25c918e`) ;
  - Cranelift : voir plus haut.
- **Bilan** : sur le squelette, la nightly ne gagne rien de lisible : ni seule, ni avec
  le frontal parallèle, ni avec Cranelift. Le canal stable est le défaut en vigueur
  (DEC-045) ; le mainteneur décide sur ces chiffres, à la porte de P0. **À remesurer en P1**. Non mesurés,
  faute de travail à faire sur le squelette : `-Zshare-generics`, `-Zembed-metadata=no`,
  `feature-unification = "workspace"`, et les autres options instables de la fiche.

**Profil release (tâche 8, T-BUILD-1, DEC-067 ; fiche, « Profil release »).**

- **Le profil imposé compile.** Exemple : 5,475 s à froid
  (`variantes/exemple-release-cold-apple-m1.json`), 2,112 s (2,040 – 2,176) après une
  ligne changée (`variantes/exemple-release-incremental-apple-m1.json`). Le profil
  `profiling`, qui en hérite, n'a pas été chronométré.
- **Symboles** (`symboles-release-profiling.txt`) : en release, aucun symbole du moteur ni
  de l'exemple ; restent des fonctions du système importées et quatre symboles du client
  C++ de Tracy. Le profil `profiling` garde ses symboles ; ses tables de lignes restent
  dans les fichiers objets du dossier de build : déplacé sans lui, un exécutable
  `profiling` perd ses numéros de ligne, pas ses noms de fonctions.
- **Écart à DEC-067** : l'exécutable release garde 68 chemins de fichiers source, dont 3
  sous le dossier personnel de qui l'a construit (même fichier). Voir §13.
- **Non vérifié** : que les zones Tracy aient besoin des symboles du profil `profiling`.
  Les zones portent leur propre fichier et leur ligne, et l'échantillonnage des piles est
  coupé.

**Arbres de travail et cache (tâche 11, DEC-062 ; fiche, « Arbres de travail »).**

- **Décision : pas de cache de build partagé entre arbres pour l'instant.**
- **Chiffres** : le premier build d'un arbre neuf est approché par la mesure à froid,
  faite dans une copie à un chemin fixe, registre de Cargo chaud. C'est une
  approximation : 0,611 s pour la charge « moteur », 4,454 s pour la charge « exemple »
  (`build-time-moteur-cold.json`, `build-time-exemple-cold.json`, commit `25c918e`). Il
  n'y a rien à amortir.
- **Raison** : un dossier de build partagé sérialiserait les builds des lots qui tournent
  en parallèle ; `sccache` ne met en cache ni les crates compilées en incrémental ni
  celles qui passent par l'éditeur de liens (§8).
- **Non mesuré** : `sccache`, un dossier de build partagé, le clonage APFS. **La question
  se repose en P1**, avec les premières dépendances externes, et se tranche chiffres à
  l'appui **avant P2**, où arrivent les grosses dépendances.

### 3.6 Contrôles et CI

- **Un seul script, `tools/check.sh`**, déroule tous les contrôles d'un lot. Étapes par
  défaut : `fmt`, `clippy`, `clippy-all-features`, `test`, `test-all-features`, `doc`,
  `conformity`, `deny`, `crate-graph`, `release`. Étapes lancées seulement quand on les
  nomme : `advisories` (données vivantes), `build-time-tool` (trois builds, occupe la
  machine) et `bench` : les projets de `bench/`, hors du workspace (format, lints, tests,
  licences avec le `deny.toml` de la racine, la bibliothèque de maths de Trillion3D
  exclue) ; la CI ne la lance pas, puisque les boucles de `prep-maths` lisent cette
  bibliothèque par un lien qui n'existe que sur la machine de mesure ; un projet sans
  ce lien est dit « NOT VERIFIED ». Une étape qui échoue n'arrête pas les autres ; le statut final est 0, 1 ou 2.
- **Avertissements refusés par Cargo**, `CARGO_BUILD_WARNINGS=deny` (stable depuis Cargo
  1.97), et non plus par `RUSTFLAGS`, qui remplaçait les options de `.cargo/config.toml`.
- **La CI appelle le même script**, étape par étape. Elle suit `rust-toolchain.toml`,
  `.cargo/config.toml` et les profils sans les surcharger. Seule exception :
  l'installation de `cargo-deny` abaisse le profil release, pour cet outil seulement.
- **Quand la CI tourne (DEC-089)** : sur un push de `main` et sur une demande de fusion,
  nulle part ailleurs. Les contrôles d'un lot doivent donc refuser ce que la CI refusera.
  Cinq différences restent : `advisories`, `build-time-tool`, `bench`, que seule la
  machine de mesure lance, Linux et Windows, et
  l'environnement de la CI, qui pose `CARGO_TERM_COLOR=always` (l'usage des workflows
  Rust sur GitHub) quand les contrôles locaux ne posent rien. Cette dernière a coûté le
  premier passage de la CI de fin de chantier : un test de `xtask` cherchait un texte nu
  dans le journal d'un build que la CI colore. Il fixe depuis la couleur du build qu'il
  lit ; un test ne dépend pas de l'environnement de qui le lance.
- **Six jobs** : conformité, licences et graphe ; avis de sécurité, à part, car il peut
  rougir sans commit ; format ; lints, tests et documentation ; profil release ; outil de
  mesure de bout en bout. Les trois derniers tournent sur macOS, Linux et Windows :
  douze exécutions par push.
- **Build instrumenté compilé en CI** (`--all-features`). La seule feature d'aujourd'hui
  compile sur les trois systèmes ; le script dit quoi changer le jour où une feature sera
  liée à une plateforme. *Remplacé par l'amendement 1 (§15.3) : la liste des features se
  calcule par système, depuis les marques des manifestes (DEC-117).*
- **L'outil de mesure tourne en CI**, un essai par mesure. Aucun de ses chiffres n'est une
  mesure : les fichiers s'appellent `<mesure>.not-a-measure.json`, gardés 7 jours.
- **`cargo-deny`** est installé par `cargo install`, version 0.21.0 écrite une seule fois
  dans `ci.yml`.
- **`.gitattributes`** (`* text=auto eol=lf`) : un script extrait avec des fins de ligne
  Windows ne se lance pas.
- **`deny.toml`** : liste blanche inchangée (DEC-061) ; `all-features = true` ;
  `unused-allowed-license = "allow"`, car la liste vaut pour toute la stack ;
  `allow-wildcard-paths = true` : une crate non publiée peut nommer une dépendance par son
  chemin sans version. Ce que cela laisse passer est refusé par `crate-graph` (§3.3).
- **Coût d'une CI de dépôt privé : non mesuré.** Une minute sur macOS décompte dix
  minutes du forfait, une minute sur Windows deux
  (https://docs.github.com/en/billing/managing-billing-for-github-actions/about-billing-for-github-actions).
  La CI de P0 a trois jobs macOS et trois jobs Windows par push.

## 4. API publique

`t3dd_profiling`, esquisse. Aucun générique dans l'API (D14).

```rust
// Macros: one static site per call site; the name is a string literal.
macro_rules! cpu_zone { ($name:literal) => { /* -> CpuZone */ } }
macro_rules! zone_site { ($name:literal) => { /* -> ZoneSite */ } }
macro_rules! plot { ($name:literal, $value:expr) => { /* value evaluated only when instrumented */ } }

pub struct ZoneSite;                 // Copy, Send, Sync
pub struct CpuZone;                  // closes on drop; not Send
impl CpuZone { pub fn enter(site: ZoneSite) -> Self; }

pub fn mark_frame();
pub fn name_current_thread(name: &str);
pub fn is_profiler_connected() -> bool;
pub fn let_last_events_leave();      // never in a frame: may sleep

pub const INSTRUMENTED: bool;
pub enum InstrumentationMode { Off, Full, OnDemand } // amendment 1 (§15.9)
pub const INSTRUMENTATION_MODE: InstrumentationMode;
pub const TRACY_RELEASE: &str;       // "0.14.1"
pub const TRACY_PROTOCOL_VERSION: u32; // 82
pub const TRACY_ADDRESS: Ipv4Addr;   // loopback
pub const TRACY_FIRST_PORT: u16;
pub const TRACY_PORT_ATTEMPTS: u16;
pub const TRACY_PORT_VARIABLE: &str;

pub enum GpuApi { Metal, Vulkan, Direct3D12 }
pub struct GpuClock { pub now_ticks: i64, pub nanoseconds_per_tick: f32 }
pub struct GpuTimestampSlot;         // opaque
pub enum GpuTimelineError { TooManyTimelines, TimestampOutOfOrder }

pub struct GpuTimeline;              // one per command queue, owned by the backend
impl GpuTimeline {
    pub fn new(name: &str, api: GpuApi, clock: GpuClock) -> Result<Self, GpuTimelineError>;
    pub fn begin_zone(&mut self, site: ZoneSite) -> Option<GpuTimestampSlot>;
    pub fn end_zone(&mut self) -> Option<GpuTimestampSlot>;
    pub fn resolve(&mut self, slot: GpuTimestampSlot, gpu_ticks: i64) -> Result<(), GpuTimelineError>;
    pub fn resynchronize(&mut self, gpu_ticks: i64);
}
```

L'outil et l'exemple n'ont pas d'API Rust publique : leur interface est la ligne de
commande (§9).

## 5. Modèle d'exécution

**Build sans instrumentation** : rien ne s'exécute.

**Build instrumenté.**

- Chaque appel s'exécute sur le thread qui l'appelle. Une zone se ferme sur le thread qui
  l'a ouverte : le garde ne peut pas changer de thread, dans les deux builds (vérifié à la
  compilation par un test).
- Une `GpuTimeline` appartient au backend qui la tient (`&mut self`) : ni partage, ni
  verrou de notre côté.
- **Le client Tracy démarre de lui-même**, avant `main`, hors de l'ordonnanceur. Aucun
  appel de la crate ne paie son démarrage.
- **200 ms de calibration au démarrage.** Là où le client lit un compteur matériel pour
  son horloge, comme sur la machine de mesure, il retient le programme 200 ms pour le
  calibrer. Valeur lue dans le source du client (`tracy-client-sys` 0.30.1) : une
  constante du client, pas une mesure.
- **Fin du programme sous macOS** : le client n'est jamais arrêté, et ce qu'il tient
  encore n'est pas envoyé. `let_last_events_leave()` attend deux périodes du thread
  d'envoi (2 × 10 ms) quand un profileur est connecté, et rend la main sinon. C'est une
  attente, pas une garantie (§10). Elle ne s'appelle jamais dans une frame.

**Exceptions demandées pour les seuls builds instrumentés.** `07-conventions-rust.md`,
« Concurrence », n'admet un thread hors de l'ordonnanceur que s'il est « listé dans un
design validé », et ne prévoit aucune exception à « pas de mutex sur le chemin d'une
frame ». Ce design n'a pas de porte de design (DEC-013) : **rien ici n'est acquis**. Les
quatre exceptions suivantes sont demandées au mainteneur (§13, questions) :

| Exception demandée | Ce qu'elle est | Coût |
|--------------------|----------------|------|
| Trois threads créés par le client Tracy | Thread d'envoi ; thread de compression des images de frame ; thread de résolution des symboles, présent sous macOS. Lu dans le source du client 0.30.1 ; leurs fonctions de lancement figurent dans l'exécutable release instrumenté (`bench/resultats/P0/symboles-release-profiling.txt`). Non comptés à l'exécution. | Trois threads de plus, en build instrumenté seulement |
| Verrous du client sur le chemin d'une frame | Un par marque de fin de frame ; quatre par zone GPU (début, fin, et leurs deux instants). Les zones CPU et les tracés n'en prennent pas. Aucun moyen sûr de s'en passer (§10). | **Non mesuré en P0.** Se mesure en P2, avec de vraies zones GPU |
| Le client Tracy hors de l'ordonnanceur | Il démarre avant `main` et vit sa vie ; l'ordonnanceur n'existe pas encore (P1) | Les 200 ms de calibration au démarrage |
| Les threads de travail de l'exemple | `examples/p0-profilage` lance des threads nommés (2 par défaut, option `--workers`) à côté de sa boucle. Ils montrent plusieurs threads nommés côte à côte dans Tracy. L'ordonnanceur du moteur n'existe pas encore ; les conventions s'appliquent pourtant aux exemples. | Aucun pour le moteur : l'exemple n'est pas du moteur |

La recommandation : les admettre **pour les seuls builds instrumentés, jamais dans un
build publié ni dans un build qui produit un chiffre publié** (§13).

**L'exemple** : méthode de capture. L'exemple d'abord, avec `--wait-for-profiler-ms` ; le
profileur ou l'outil de capture ensuite, dans ce délai. Sous macOS, `tracy-capture`
0.14.1 lancé avant le programme abandonne (statut 3) : une observation sur ce système,
pas le comportement général de l'outil. Avec cette méthode, 19 captures sans fenêtre sur
19 ont été complètes (`docs/plan/ETAT.md`, contrôles du lot 1 ; les captures ne sont pas
versionnées). Pas à pas : `docs/manual/profiling.md`.

**L'outil `xtask`** est séquentiel : un build à la fois, lancé comme processus enfant.

## 6. Mémoire

- **Sans instrumentation** : rien. Types de taille nulle, aucun destructeur, aucune
  allocation (`tests/zero_cost.rs`).
- **Instrumenté** :
  - chaque site de zone est construit au premier passage, ce qui alloue une fois ;
  - la file du client : la première zone ou le premier tracé d'un thread installe sa
    part, une fois ; elle prend de la mémoire en se remplissant ;
  - `name_current_thread` : le client garde chaque nom jusqu'à la fin du processus ; à
    appeler une fois par thread ;
  - chaque `GpuTimeline` tient 128 Kio, alloués par la bibliothèque cliente pour une liste
    à elle (65 536 numéros de deux octets), dont la crate ne se sert pas ;
  - `TimestampRing` : quelques compteurs, aucune allocation ;
  - **sans profileur connecté, la mémoire croît sans limite** : l'option `ondemand` est
    coupée, et le client garde tout jusqu'à ce qu'un profileur le lise.
- **`xtask`** : hors de toute frame. Le nombre d'essais demandé ne réserve pas de mémoire
  d'avance : un nombre énorme tapé par erreur ne fait pas échouer l'outil faute de
  mémoire ; les essais s'enchaînent jusqu'au premier qui échoue.

## 7. Défauts évités

| # | S'applique ? | Réponse du design | Vérification |
|---|:---:|---|---|
| D1 | non | Sans objet : aucune donnée de jeu. Le marqueur `PhantomData<Rc<()>>` du garde de zone ne porte rien ; il interdit d'envoyer le garde à un autre thread. | — |
| D2 | oui, en partie | Aucun thread de notre code dans la crate. Les threads du client Tracy et ceux de l'exemple sont des **exceptions demandées**, pour les builds instrumentés seulement (§5). | Lecture du source du client ; test `a_zone_guard_cannot_be_sent_to_another_thread` ; décision du mainteneur attendue |
| D3 | non | Sans objet : aucune boucle de frame du moteur en P0. | — |
| D4 | oui | Instrumentation coupée : zéro allocation, zéro instruction. Instrumentée : allocations déclarées (§6). | `tests/zero_cost.rs` : exécutables identiques octet pour octet, en `dev` et en `release`, informations de débogage coupées |
| D5 | oui | Aucune étape de génération de code avant la compilation ; aucune crate du dépôt n'a de script de build. | Revue ; `crate-graph` suit les dépendances de script de build |
| D6 | non | Sans objet : aucun pipeline en P0. | — |
| D7 | non | Sans objet : aucun rendu. | — |
| D8 | non | Sans objet : aucune synchronisation GPU. L'interface des zones GPU n'attend jamais le GPU. | — |
| D9 | non | Sans objet : aucune logique de jeu. | — |
| D10 | oui | La boucle « modifier, compiler, relancer » est chiffrée ; les choix d'itération en dev se sont faits sur ces chiffres (§3.5). Le rechargement à chaud vient en P7. | C-1 : 0,110 s (`bench/resultats/P0/build-time-moteur-incremental.json`, commit `25c918e`) ; à remesurer en P1 |
| D11 | non | Sans objet : pas d'éditeur. | — |
| D12 | non | Sans objet : pas de monde ni de réseau. | — |
| D13 | non | Sans objet : aucun chargement. `let_last_events_leave` est interdite dans une frame. | Revue |
| D14 | oui | Petites crates en six couches, graphe vérifié ; API sans générique ; outillage hors des membres par défaut et sans dépendance ; build incrémental mesuré sous le seuil. | `tools/check.sh crate-graph` ; C-1 tenu sur le squelette |
| D15 | oui, en partie | En build instrumenté : verrous par marque de frame et par zone GPU, 200 ms au démarrage ; exceptions demandées (§5). Sans instrumentation, aucun de ces coûts. | `tests/zero_cost.rs` pour le build sans instrumentation ; coût du build instrumenté non mesuré, en P2 |
| D16 | oui | Le build sans changement est mesuré : un essai qui recompile quoi que ce soit fait échouer la mesure. Un build instrumenté enregistre même sans profileur (`ondemand` coupé, §6). | `cargo xtask build-time no-change` |

Défauts locaux relevés par la spec :

| Défaut de spec | Réponse du design | Vérification |
|----------------|-------------------|--------------|
| `BLD-F1` tout se recompile quand le socle change | Rust n'inclut pas de texte, mais Cargo relance le compilateur sur toutes les crates dépendantes. Réponse : petites crates, pas de générique dans une API publique, mesure « socle » publiée à chaque chantier. | Mesure « socle », à partir de P1 ; non faite en P0 |
| `BLD-F2` génération de code séparée et bloquante | Aucune : macros procédurales pendant la compilation, dans des crates `*_macros`. | Revue ; unités listées par l'outil de mesure |
| `BLD-F3` concaténation de fichiers pour amortir les en-têtes | Sans objet en Rust : l'unité est la crate. | La mesure incrémentale refuse un essai qui recompile autre chose que la crate modifiée |
| `BLD-F4` cycles tolérés par liste d'exceptions | Aucun cycle toléré, toutes sortes de dépendances comprises. | `crate-graph` et son test sur le vrai workspace |
| `BLD-F5` le défaut favorise le build complet distribué | L'itération locale est le critère : C-1 en dev, publié à chaque chantier. Le seul changement de profil dev gagne à froid sans toucher l'incrémental. | C-1 et §3.5 ; à remesurer en P1 |
| `BLD-F6` rechargement à chaud fragile | P0 ne prépare pas de rechargement à chaud, donc ne pose aucun contrat variable. | Renvoi : `code-de-jeu.md` |
| `BLD-F7` itération à chaud limitée à Windows | P0 mesure sous macOS la boucle de référence ; P7 la remplace. | C-1 ; banc `iteration-code-de-jeu` en P7 |
| `BLD-F8` changement de disposition d'un type | Nommé (§1), non résolu en P0. | Renvoi : `code-de-jeu.md` |
| `BLD-F9` règles de build en code arbitraire | Les règles sont des données, lues par `cargo metadata --no-deps` sans rien exécuter. Limite : le script de build d'une dépendance tierce. | `crate-graph` ; revue |
| `BLD-F10` chargement séquentiel et listes écrites à la main | Rien ne se charge : liaison statique. L'ordre de démarrage tiré du graphe est à confier à P1. | Renvoi : brief de P1 (§13) |
| `BLD-F11` éditeur modulaire, comportement différent du jeu livré | En développement, deux modèles de liaison permis, statique par défaut et dynamique par `dev.build.linking` ; un seul pour la livraison, statique ; les mêmes essais passent dans les deux modes (étape `dynamic-link`) ; le défaut de développement suit la règle unique de l'amendement 32 point 3 (accordé en place par son point 9) | §3.5 ; amendement 32 |

## 8. Techniques appliquées

| Technique | Niveau | Appliquée ici ? | Comment | Statut sur la machine de mesure |
|-----------|:---:|:---:|---------|------------------------------------|
| `T-BUILD-1` profil release `lto = "fat"`, `codegen-units = 1`, `panic = "abort"`, `opt-level = 3` | MUST | oui | Profil `release`, plus `strip = "symbols"` (DEC-067). Il compile (`bench/resultats/P0/variantes/exemple-release-cold-apple-m1.json`). Aucun symbole du moteur ne reste ; 68 chemins de sources restent (écart, §13). | mesurable |
| `T-BUILD-1` amendé (DEC-204) : `panic = "abort"` pour les outils et les bancs, `unwind` pour le jeu livré (troisième passe de P1) | MUST ; statut M pour P0, S pour le code de jeu | oui, en P1 | profil `game-release` (§15.18) ; la frontière qui attrape : `ordonnanceur.md` §3.24 | étape `game-release` ; `prep-panne-systeme` |
| `T-WEB-1` cible du navigateur contrôlée par analyse statique ; `T-WEB-2` profil web à `panic = "abort"` (troisième passe de P1, chemins 1 et 2, DEC-211, DEC-212, DEC-215) | MUST | oui, en P1 | §15.18 | étapes `web-target`, `toolchain-isolation` |
| `T-NON-64` `std::fs`, `std::thread` ou l'horloge système dans une crate centrale ; `T-NON-68` un compilateur de nuit hors de l'outil d'export web (troisième passe de P1) | à ne pas faire | tenu | étape `web-target` (analyse statique) ; contrôle `toolchain-isolation` (§15.18) | étapes `web-target`, `toolchain-isolation` |
| `T-BUILD-2` builds par niveau de CPU, sélection au lancement | MUST | en partie | Plancher `apple-m1` activé ; build au niveau `apple-m2` produit et chronométré. **Sélection au lancement non livrée** : écart, P7 (§13). x86-64-v3 : décrit. | mesurable pour Apple ; spécifiée seulement pour x86-64-v3 |
| `T-BUILD-3` PGO puis BOLT | SHOULD | plus tard (P3 et après) | Demande des scènes de banc. | mesurable pour PGO ; spécifiée seulement pour BOLT |
| Instrumentation Tracy CPU, coût nul coupée (brief) | — | oui | §3.2 | mesurable |
| Tracy GPU (brief, tâche 2) | — | interface oui, branchement en P2 | §3.2 | mesurable en P2 |
| `T-PIL-1` registre de commandes unique | MUST (P1) | plus tard (P1) | L'outillage de P0 se lance du terminal, sans interaction. | mesurable |
| `T-REG-1` registre de réglages unique | MUST (P1) | plus tard (P1) | Toutes les options de P0 ont un défaut (§9). | mesurable |
| `T-BUILD-4` temps de build : éditeur de liens par système, `wild` en option, frontal parallèle et Cranelift remesurés (amendement 1, DEC-150) | SHOULD (P1) | oui, en P1 | §15.10 : `lld` sous Windows et Linux, l'éditeur du système sous macOS, `wild` documenté sous Linux ; les séries de remesure dans `dev.build_time.run_series` (LT2) | mesurable sous macOS ; Linux et Windows conçus |
| `T-CPU-16` ce que la machine de mesure ne teste pas passe en CI (pages de 4, 16 et 64 Kio, grandes pages) (DEC-150) | SHOULD (P1) | oui (le moyen) | la matrice des trois systèmes de la CI (`.github/workflows/ci.yml`) et l'étape `mobile-targets`, nommée (CI à chaque porte, contrôle complet d'avant fusion), qui compile le socle pour iOS et Android, puis, avec leurs essais et leurs options, les crates du moteur qui portent du code d'iPhone et d'iPad, socle compris, pour iOS (§15.17, LT1 ; amendement 31) ; les tests eux-mêmes : `core.md` §12 | CI à chaque porte |
| `T-ECS-7` niveau de build x86-64-v3 à côté du niveau de base, choisi au lancement (DEC-150) | SHOULD (P1) | en partie | le niveau se décrit et se compile (§3.5) ; la sélection au lancement reste l'écart de T-BUILD-2 (P7, §13) ; le constat du code machine : banc B6 d'`ecs.md` | x86-64 conçu, non exécuté ici |
| `T-PHY-6`, `T-ANI-14`, `T-CPU-13` empreintes identiques entre x86-64 et arm64 (DEC-150) | MUST (P1) | oui (le moyen) | la CI joue les tests d'identité sur `ubuntu-latest` et `windows-latest` (x86-64) et sur `macos-latest` (arm64) ; les tests : `core.md`, `ecs.md` | CI à chaque porte |

T-BUILD-2, MUST de P0, n'est livrée qu'en partie : c'est un écart, déclaré en §13.

### État de l'art

Recherches du 2026-11-16 (client Tracy) et du 2026-11-17 (build Rust sous macOS), puis
mesures du lot 3 (§3.5). Rien ne touche à l'image. Un chiffre l'est sur le squelette : il
ne se transpose pas à un moteur.

| Technique récente | Source et date | Gain attendu ici | Retenue ? | Mesure qui le justifie |
|-------------------|----------------|------------------|:---:|------------------------|
| Éditeur de liens d'Apple actuel | https://chromium.googlesource.com/chromium/src.git/+/main/docs/apple_platform_linkers.md ; https://bevy.org/learn/quick-start/getting-started/setup/ (sans date) : plus rapide que lld en local sous macOS | temps de lien en dev | oui : le défaut | §3.5 ; à remesurer en P1 |
| lld livré avec la toolchain | https://doc.rust-lang.org/nightly/rustc/codegen-options/index.html | 15 ms en incrémental sur l'exemple, avec un SDK ancien | non : ne lisait pas le SDK courant en 1.99.1 ; un programme d'essai a lié en 1.100.0 (essai du 2026-11-17, pas une mesure), gain à chiffrer en P1 (§3.5) | `bench/resultats/P0/lieurs.txt`, `bench/resultats/P1/lieurs-1.100.txt`, `bench/resultats/P0/variantes/exemple-incremental-sdk26-*.json` |
| mold, sold, wild | https://github.com/bluewhalesystems/sold (archivé le 2024-11-25) ; wild : https://phoronix.com/news/wild-linker-0.9 (mai 2026) | aucun ici | non : mold et sold indisponibles ; le format Mach-O de wild **non vérifié** (source non relue en entier) | — |
| Backend Cranelift | https://raw.githubusercontent.com/rust-lang/rustc_codegen_cranelift/main/Readme.md (sans date) ; https://doc.rust-lang.org/cargo/guide/build-performance.html | gain à froid non établi ; rien en incrémental | non : nightly, plancher de CPU refusé | `bench/resultats/P0/cranelift.txt` et les séries de §3.5 |
| Frontal parallèle (`-Zthreads`), `-Zshare-generics`, `-Zembed-metadata=no` | guide de performance de Cargo ; https://doc.rust-lang.org/nightly/cargo/CHANGELOG.html | aucun gain lisible sur le squelette | non : nightly | `bench/resultats/P0/variantes/nightly-*-threads8*.json` ; à remesurer en P1 |
| « Relink, don't rebuild » ; backend TPDE | https://goals.rust-lang.org/2026/roadmap-fast-builds.html | moins de recompilation des dépendants ; génération de code plus rapide | non pour l'instant : nightly ; état de TPDE non vérifié | à revoir à chaque chantier |
| `build.build-dir` (stable 1.91) ; nouvelle disposition du dossier de build (1.100) | CHANGELOG de Cargo | dossiers intermédiaires séparés | oui pour `build.build-dir` : l'outil l'épingle ; 1.100 prise (DEC-118), l'outil suit les messages JSON de Cargo (§3.5) | protocole de §3.4 |
| `build.warnings` (stable 1.97) | CHANGELOG de Cargo | garde les options de `.cargo/config.toml` en CI | oui (lot 4) | CI de fin de chantier |
| sccache ; cache entre workspaces de Cargo | https://raw.githubusercontent.com/mozilla/sccache/main/docs/Rust.md ; https://goals.rust-lang.org/2026/cargo-cross-workspace-cache.html | premier build d'un arbre neuf | non pour l'instant : rien à amortir | non mesuré ; question reposée en P1 |
| Noyaux choisis à l'exécution derrière `is_aarch64_feature_detected!` | https://doc.rust-lang.org/std/arch/macro.is_aarch64_feature_detected.html, contredite sous macOS par l'essai du lot 3 | `bf16`, `i8mm` dans un exécutable au plancher | recommandé pour Apple, P7 | `bench/resultats/P0/niveaux-cpu.txt` |
| Option de profil `trim-paths` | CHANGELOG de Cargo : stable annoncée en 1.101 | aucun gain de vitesse ; tiendrait DEC-067 | à décider (§13) | `bench/resultats/P0/symboles-release-profiling.txt` |
| Outils de mesure de build : hyperfine, `cargo --timings`, `-Zbuild-analysis` | guide de performance de Cargo | expliquer où va le temps | `--timings` comme diagnostic seulement (§11) | `bench/resultats/P0/timings-exemple-cold.txt` |
| Tracy 0.15.0 (protocole 83) | https://github.com/wolfpld/tracy/blob/v0.15.0/NEWS | aucun sur la limite de sortie sous Apple | non : `tracy-client` 0.19.0 embarque 0.14.1 | à revoir quand la bibliothèque cliente change |
| Interface GPU manuelle de `tracy-client` (demande de fusion #153, fusionnée le 2026-01-04) | https://github.com/nagisa/rust_tracy_client/pull/153 | évite le verrou et le comptage de références côté Rust | oui : `sink_tracy` s'en sert | lecture du code |

### Notions tirées de Trillion3D

Sans objet : `docs/regles/11-trillion3d.md` n'attache aucune étude à ce design.

### Export web

| Fonction du système | Chemin 1 : par Trillion3D (DEC-215, principal) | Chemin 2 : notre moteur avec WebGPU (DEC-215, P8b) | Ce que fait l'export |
|---------------------|:---:|:---:|----------------------|
| Instrumentation Tracy | perdue | perdue | l'export construit sans la feature `instrumentation` |
| Outillage, contrôles, CI | sans objet | sans objet | outils de développement, jamais exportés ; l'étape `web-target` contrôle les crates que les deux chemins emploient (§15.18, T-WEB-1) |
| Profils et niveaux de CPU | profil `web-release` | profil `web-release` | `panic = "abort"`, à part de `game-release` (§15.18, T-WEB-2) ; le compilateur de nuit seulement dans l'outil d'export, pour la variante à fils (DEC-212) ; le reste des profils dans `export-web.md` et `export-web-webgpu.md` (P8b) |

## 9. Surface de commande

Le registre de commandes n'existe pas encore (P1, `commandes.md`). Tout ce que P0 livre se
lance depuis le terminal, sans interaction, écrit sa progression et ses erreurs sur la
sortie d'erreur, et sort avec un statut stable : 0 succès, 1 échec, 2 ligne de commande
non comprise. Les mesures de `xtask`, sa vérification du graphe et l'exemple répondent en
JSON ; **les scripts de contrôle et les aides répondent en texte** (écart à PIL-6, §13).
*L'amendement 1 (§15.8, §15.12) remplace cette surface en P1 : commandes `dev.*` du
registre (quinze, table du §15.12, dont `dev.module_presence.check` et
`dev.settings_coverage.check` derrière les étapes du même nom), enveloppe JSON, statuts de
`commandes.md` §3.12.1 ; `bench/temps-de-build/measure.sh` et `tools/check-conformite.sh`
deviennent `dev.build_time.run_series` et le binaire `conformity-check` ; leurs réglages
passent au registre (§15.12), sauf les listes qui disent une règle du mainteneur, écrites
dans le code.*

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Événements émis |
|---------------------|-----------|----------|-------|:---:|-----------------|
| `cargo xtask build-time <cold\|incremental\|no-change>` | `--trials`, `--profile`, `--modified-crate`, `--allow-dependents`, `--build-dir`, `--keep-build-dir`, `--output`, arguments de Cargo après `--` | JSON `t3dd.build-time.v1` | copie le workspace et le construit dans son dossier | non : n'efface que son propre dossier, reconnu à son marqueur | progression sur la sortie d'erreur |
| `cargo xtask crate-graph` | — | JSON ; chaque violation a un identifiant stable | aucun | non | violations sur la sortie d'erreur |
| `cargo xtask help` | — | texte | aucun | non | — |
| `bench/temps-de-build/measure.sh` | dossier de résultats, nom de série, mesure, options de l'outil, arguments de Cargo | JSON de l'outil ; relevé des conditions et journal en texte | refuse si la machine ou l'arbre ne s'y prête pas, attend une machine calme, lance une série | non : refuse un nom de série déjà pris | — |
| `tools/check.sh [étape…]` | noms d'étapes ; `--help` ; `--cargo-deny-install` | texte | lance les contrôles | non | — |
| `tools/check-conformite.sh` | — | texte | aucun | non | — |
| `cargo run -p p0-profilage -- [options]` | `--frames`, `--frame-micros`, `--workers`, `--work-steps`, `--wait-for-profiler-ms`, `--profiler-poll-ms` (au moins 1, amendement 36), `--help` | une ligne JSON | joue une boucle de frames instrumentée | non | — |

Ce qui n'est pas encore exposé, et remonte à P1 :

- **L'état de l'instrumentation** (compilée ou non, profileur connecté, port d'écoute) :
  pas encore exposé. Il ne se lit que dans le code et dans la première ligne de l'exemple.
  Il deviendra une requête du registre.
- Le démarrage du client Tracy n'est pas une action : il démarre de lui-même.
- Rattachement en P1 (PIL-1 à PIL-7) : chaque commande ci-dessus devient une commande du
  registre, décrite par schéma. Reportés à ce moment : un identifiant stable par erreur,
  émis en JSON ; des champs structurés dans chaque violation ; un délai maximal sur un
  build mesuré ; des événements (PIL-12) à la place des lignes de progression ; une
  sortie JSON pour les contrôles.

### Réglages

Le registre de réglages n'existe pas encore (P1, `reglages.md`). En P0, chaque valeur de
comportement est une option avec son défaut, ou une valeur de configuration du build.

| Réglage | Type | Défaut, et d'où il vient | Bornes | Unité | Portée | Prise d'effet | Valeur par niveau de rendu |
|---------|------|--------------------------|--------|-------|--------|:---:|----------------------------|
| feature `instrumentation` | booléen | coupée : coût nul par défaut (brief) | — | — | build | build | — |
| options du client Tracy | liste | `enable`, `only-localhost` : le protocole de capture n'a pas d'authentification | options de `tracy-client` | — | build | build | — |
| `TRACY_PORT` | entier | premier port libre à partir de 8086 : défaut du client | port TCP | — | session | démarrage | — |
| `--trials` | entier | 5 : C-1 se définit sur la médiane de 5 essais | ≥ 1 | essais | session | immédiat | — |
| `--profile` | texte | `dev` : C-1 se mesure en profil dev | profils du workspace | — | session | immédiat | — |
| `--modified-crate` | texte | la feuille du haut du graphe, lue par la mesure (amendement 34) | membre par défaut, feuille sauf `--allow-dependents` | — | session | immédiat | — |
| `--allow-dependents` | booléen | non : C-1 porte sur une crate feuille | — | — | session | immédiat | — |
| `--build-dir` | chemin | `<dossier de build>/xtask/build-time` | vide ou marqué | — | session | immédiat | — |
| `--keep-build-dir` | booléen | non | — | — | session | immédiat | — |
| `--output` | chemin | sortie standard | — | — | session | immédiat | — |
| `T3DD_BENCH_LOAD_LIMIT_PERCENT` (`measure.sh`) | entier | 400 : quatre cœurs ; au-delà, les autres programmes prennent des cœurs performance de la machine, qui en a 8 sur 12 (raison écrite en tête du script) | — | % d'un cœur | session | immédiat | — |
| `T3DD_BENCH_WAIT_LIMIT_SECONDS` (`measure.sh`) | entier | 600 : attente la plus longue d'une machine calme | — | s | session | immédiat | — |
| `T3DD_BENCH_POLL_SECONDS` (`measure.sh`) | entier | 10 : pause entre deux regards sur la charge | ≥ 1 | s | session | immédiat | — |
| options de l'exemple | entiers | 300 frames de 16 667 µs (cinq secondes à 60 Hz), 2 threads de travail, 200 000 additions, aucune attente du profileur | 0 à `u32::MAX` | frames, µs, threads, additions, ms | session | immédiat | — |
| `T3DD_BUILD_TIME_TOOL_DIR` | chemin | `$TMPDIR/t3dd-build-time-tool` | — | — | session | immédiat | — |
| `CARGO_BUILD_WARNINGS` | texte | `deny`, posé par `tools/check.sh` | valeurs de Cargo | — | session | build | — |
| `CARGO_PROFILE_RELEASE_LTO`, `CARGO_PROFILE_RELEASE_CODEGEN_UNITS` | texte, entier | `off` et 16, posés par `ci.yml` pour la seule installation de `cargo-deny` : sa LTO complète serait lente à chaque passage sans cache | valeurs de Cargo | — | CI | build | — |
| `CARGO_DENY_VERSION` | texte | `0.21.0` : version vérifiée avec `deny.toml` | — | — | projet | CI | — |
| profil `dev` | table | `opt-level = 1`, tables de lignes, incrémental ; dépendances en `opt-level = 3` sans débogage : préparation (DEC-002), gardés sur la mesure (§3.5) | valeurs de Cargo | — | projet | build | — |
| `opt-level` de `cc`, `shlex`, `find-msvc-tools` en dev | entier | 0 : mesure (§3.5) ; à remesurer en P1 | 0 à 3 | — | projet | build | — |
| profils `release` et `profiling` | table | T-BUILD-1, DEC-067 ; `profiling` hérite du release et garde symboles et tables de lignes | valeurs de Cargo | — | projet | build | — |
| niveau de CPU | texte | `apple-m1` : plancher du brief (T-BUILD-2) | niveaux de LLVM | — | plateforme | build | — |
| toolchain | texte | `1.100.0` : DEC-118 ; les chiffres de P0 ont été pris en 1.99.1 (§3.5) | versions stables | — | projet | build | — |
| éditeur de liens en dev | choix | celui d'Apple, par défaut : mesure (§3.5) | — | — | plateforme | build | — |
| réglages de `deny.toml` | table | liste blanche (DEC-061) ; seuil de confiance 0,9 ; versions multiples : avertissement ; jokers refusés sauf chemins ; versions retirées refusées | — | — | projet | CI | — |
| délais des jobs de CI | entiers | 45, 20 et 120 minutes : n'arrêtent qu'un job bloqué | — | min | projet | CI | — |
| rétention des fichiers de CI | entier | 7 jours | — | jours | projet | CI | — |

Constantes gardées en dur, et pourquoi chacune ne peut pas être un réglage :

| Constante | Valeur | Raison |
|-----------|--------|--------|
| `TRACY_RELEASE`, `TRACY_PROTOCOL_VERSION` | `0.14.1`, 82 | fixées par la version verrouillée du client ; le protocole est vérifié contre le client par un test |
| `TRACY_ADDRESS`, `TRACY_FIRST_PORT`, `TRACY_PORT_ATTEMPTS`, `TRACY_PORT_VARIABLE` | boucle locale, 8086, 20, `TRACY_PORT` | fixées par le client et par `only-localhost` |
| période du thread d'envoi ; périodes attendues à la sortie | 10 ms ; 2 | lues dans le client ; le nombre découle de sa boucle |
| profondeur de pile capturée par zone | 0 | l'échantillonnage des piles est coupé |
| numéros de requête GPU ; numéros par zone | 65 536 ; 2 | fixés par le protocole (16 bits) et par ce qu'est une zone |
| pause entre deux regards sur la connexion, dans l'exemple | 10 ms | ne borne que le retard à remarquer un profileur |
| format du résultat | `t3dd.build-time.v1` | identifiant de format |
| profondeur maximale du lecteur JSON | 64 | borne la récursion contre un document malformé |
| lignes de journal montrées par une erreur ; taille des blocs de lecture | 20 ; 8 Kio | présentation ; le journal complet reste sur disque. Candidats au registre en P1 |
| constantes FNV-1a, de calendrier, de colonnes d'aide | — | définitions et présentation |

### Dans l'éditeur

Sans objet : P0 précède le premier éditeur (P3b, DEC-063).

## 10. Stack et dépendances

| Dépendance | Version | Options activées | Licence | Licences tirées par sa chaîne | Verdict |
|------------|---------|------------------|---------|-------------------------------|---------|
| `tracy-client` | 0.19.0 | `enable`, `only-localhost` ; options par défaut coupées | MIT/Apache-2.0 | toutes dans la liste blanche : `cargo-deny` 0.21.0, `all-features = true` ; 50 paquets tiers dans `Cargo.lock` | admise |
| `tracy-client-sys` | 0.30.1 (Tracy 0.14.1) | par `tracy-client` | (MIT OR Apache-2.0) AND BSD-3-Clause | idem ; construite par `cc` | admise |
| `xtask` | — | aucune dépendance | — | — | — |

Seule dépendance externe du chantier, et seulement avec la feature `instrumentation`.

**Amendement 1 (P1).** L'outillage prend des dépendances déjà choisies par d'autres
designs, aucune nouvelle pour le dépôt ; détail, versions, options et licences au §15.13 :

| Dépendance | Version | Options activées | Licence | Prise par | Verdict |
|------------|---------|------------------|---------|-----------|---------|
| `tracy-client` | 0.19.0 | en plus : `ondemand`, par la feature `instrumentation-on-demand` seulement | MIT/Apache-2.0 | `t3dd_profiling` | admise (aucun paquet de plus) |
| `serde_json` | 1.0.154 | `preserve_order` | MIT OR Apache-2.0 | `bench-runner`, `xtask` (par `t3dd_command`), le paquet de conformité | admise, citée par `commandes.md` §10 |
| `syn` | 3.0.10 | la clé du workspace (jeu d'`ecs.md` §10) ; `visit` ajouté à la reprise (`features = ["visit"]`, amendement 2) | MIT OR Apache-2.0 (chaîne : Unicode-3.0 pour `unicode-ident`) | le paquet de conformité, `xtask` | admise, citée par `reglages.md` §10 |
| `toml_parser` | 1.1.5+spec-1.1.0 | la clé du workspace : sans défaut ; `std`, `simd` (amendement 2) | MIT OR Apache-2.0 (`winnow` : MIT ; avec `simd`, `memchr` : Unlicense OR MIT) | le paquet de conformité | admise, citée par `scene.md` et `reglages.md` §10 |
| `t3dd_command`, `t3dd_settings`, `bench-runner`, `conformity-check` | du workspace | — | nôtres | `xtask` | — |

### Frontières non Rust

**Aucune crate-frontière demandée.** Aucune crate du dépôt ne contient d'`unsafe`. Le
dossier DEC-083 des deux questions où un `unsafe` aurait pu servir suit ; il dit pourquoi
aucun n'a été écrit.

| Crate-frontière demandée | Bibliothèque enveloppée | Recherche sur le web d'une solution sans `unsafe` (sources, date) | Pourquoi aucune piste trouvée ne convient | Appels enveloppés |
|--------------------------|-------------------------|---------------------------------------------------------------------|--------------------------------------------|-------------------|
| aucune | — | les deux questions ci-dessous (2026-11-16) | — | — |

**Question 1 : envoyer les derniers événements à la sortie, sous macOS.**

- *Recherche* (2026-11-16) :
  - versions de `tracy-client` et `tracy-client-sys` (https://crates.io/crates/tracy-client,
    https://crates.io/crates/tracy-client-sys) ;
  - branche principale de `rust_tracy_client`, et sa demande de fusion #171
    (https://github.com/nagisa/rust_tracy_client/pull/171) ;
  - ticket #78, « le client n'appelle jamais l'arrêt du profileur »
    (https://github.com/nagisa/rust_tracy_client/issues/78) ; retrait d'un arrêt sûr en
    2022 (https://github.com/nagisa/rust_tracy_client/commit/13b335a71) ;
  - manuel de Tracy, section « Apple woes », aux versions 0.14.1 et 0.15.0
    (https://github.com/wolfpld/tracy/blob/v0.15.0/manual/tracy.tex) ; tickets #8, #157 et
    #998 de Tracy (https://github.com/wolfpld/tracy/issues/8,
    https://github.com/wolfpld/tracy/issues/157, https://github.com/wolfpld/tracy/issues/998) ;
  - autres crates : `tracy_full` (https://github.com/SparkyPotato/tracy_full),
    `tracy-gizmos` (https://github.com/den-mentiei/tracy-gizmos), `tracing-tracy`
    (https://crates.io/crates/tracing-tracy), `profiling`
    (https://crates.io/crates/profiling), `tracy-rs` (https://crates.io/crates/tracy-rs).
- *Ce qui a été trouvé* : la limite est connue et documentée par Tracy (« profiling is
  interrupted when the application exits »). Elle n'est corrigée ni en 0.15.0 ni sur la
  branche principale, lue le 2026-11-16 à son dernier commit, du 2026-11-14. L'API sûre de
  `tracy-client` n'offre ni arrêt ni vidage. L'option `flush-on-exit` n'agit que si le
  client est arrêté, ce qui n'arrive jamais sous Apple. Le seul arrêt propre passe par
  l'option `manual-lifetime` et une fonction `unsafe`.
- *Pourquoi rien ne convient* :
  - `tracy_full` n'offre l'arrêt qu'en `unsafe` ;
  - `tracy-gizmos` a un arrêt sûr, mais embarque Tracy 0.10.0, n'a pas d'API GPU, n'a pas
    bougé depuis 2024 et compilerait sa propre copie du client ;
  - `tracing-tracy` et `profiling` ne font que relayer `tracy-client` ;
  - `tracy-rs` est sous MPL-2.0, refusée (DEC-061).
  L'arrêt par `unsafe` pose des conditions qu'une interface sûre ne garantit pas : plus
  aucun appel Tracy après l'arrêt, depuis aucun thread ; démarrage et arrêt sur le même
  thread, selon le mainteneur de la crate (constat de sa part, non documenté par Tracy).
- *Ce qui est livré, sans `unsafe`* : la courte attente `let_last_events_leave()` (§5).
  Elle ne garantit rien, et ne couvre ni un envoi en retard ni les noms que le profileur
  demande au client vivant. Un `unsafe` apporterait un arrêt propre qui vide la file.
  L'agent qui conduisait le chantier a choisi de s'en passer (DEC-086) ; le mainteneur
  relit ce choix à la porte.

**Question 2 : zones GPU sans verrou.**

- *Recherche* (2026-11-16) :
  - source de `tracy-client` 0.19.0 et de `tracy-client-sys` 0.30.1 ;
  - demandes de fusion #41 (API GPU sûre, https://github.com/nagisa/rust_tracy_client/pull/41)
    et #153 (API manuelle) ; ticket #134 (étiquette Metal) ;
  - manuel de Tracy, API C (https://github.com/wolfpld/tracy/blob/v0.15.0/manual/tracy.tex) ;
  - backend Metal de Tracy
    (https://github.com/wolfpld/tracy/blob/v0.14.1/public/tracy/TracyMetal.hmm) ;
  - `tracy_full` (https://github.com/SparkyPotato/tracy_full), `wgpu-profiler`
    (https://crates.io/crates/wgpu-profiler).
- *Ce qui a été trouvé* : chaque événement GPU passe par une file sérielle protégée par un
  verrou, dans le client. Les fonctions sans verrou existent en C, mais ne sont exposées
  qu'en `unsafe` par `tracy-client-sys`, et le manuel de Tracy les réserve aux API
  graphiques à un seul thread. Le backend Metal de Tracy passe lui-même par la file
  sérielle.
- *Pourquoi les autres crates ne conviennent pas* : le module GPU de `tracy_full` appelle
  les mêmes fonctions à verrou, et il est lié à wgpu ; `wgpu-profiler` passe par l'API
  GPU de `tracy-client`, avec son verrou côté Rust en plus, et il est lié à wgpu. Le
  moteur a sa propre couche GPU (DEC-027) : ni l'une ni l'autre ne s'y branche.
- *Ce qui est livré, sans `unsafe`* : l'API manuelle de `GpuContext` (#153), qui évite le
  verrou et le comptage de références côté Rust. Restent le verrou du client, quatre fois
  par zone, et les 128 Kio par timeline (§6) : exception demandée (§5).

**Bibliothèques tierces qui contiennent du `unsafe` et du C++.** `tracy-client` et
`tracy-client-sys` (liaisons et client Tracy en C++, compilé par `cc`). Ce qui les rend
dignes de confiance : ce sont les liaisons tenues à jour du profileur imposé par le brief,
sous licences admises, à versions verrouillées dans `Cargo.lock`. Elles ne sont compilées
qu'avec la feature `instrumentation`, et seules deux options sont actives. Aucun `unsafe`
chez nous.

## 11. Alternatives rejetées

| Alternative | Pourquoi elle était envisageable | Pourquoi elle est rejetée |
|-------------|----------------------------------|---------------------------|
| `serde_json` et `clap` dans `xtask` | éprouvées | elles entreraient dans `Cargo.lock` et dans tout build `--workspace` ; le peu de JSON utile tient dans un module |
| hyperfine pour chronométrer | échauffement et statistiques | un outil de plus ; il ne sait pas dire si un essai a recompilé ce qu'il devait ; pas de provenance |
| `cargo build --timings` comme mesure | rapport par unité | ni essais ni médiane ; reste un diagnostic |
| Mesurer dans l'arbre de travail | pas de copie | risque d'y laisser la sonde ; le dossier de build du développeur fausserait le froid |
| Messages JSON de Cargo pendant l'essai chronométré | savoir directement ce qui a été recompilé | ils coûtent du temps : l'essai ne serait plus le build qu'on tape |
| `xtask` membre par défaut | `cargo build` le construirait | C-1 chronométrerait l'outil qui mesure |
| Vérifier le graphe par `cargo-deny` seul | déjà installé | il ne connaît pas nos couches et ne voit pas une dépendance par chemin |
| Tolérer une liste de cycles, comme Unreal | souplesse | c'est le défaut `BLD-F4` |
| Arrêter le client Tracy par `unsafe` | vide la file à la sortie sous macOS | `unsafe` évitable (DEC-083) ; conditions qu'une interface sûre ne garantit pas |
| `tracy-gizmos` à la place de `tracy-client` | arrêt sûr | Tracy 0.10.0, pas d'API GPU, plus maintenu |
| Option `ondemand` du client | mémoire bornée sans profileur | une capture perdrait le démarrage ; piste d'option de build pour P1 (§13) |
| `RUSTFLAGS="-D warnings"` en CI | la forme courante | remplace les options de `.cargo/config.toml` |
| Action tierce pour installer `cargo-deny` | plus rapide | une dépendance de plus dans la CI |
| CI à chaque branche de lot | voir Linux et Windows plus tôt | DEC-089 : la CI tourne une fois par chantier |
| Backend Cranelift en dev | gain à froid annoncé | nightly, plancher de CPU refusé, mélange d'ABI, rien en incrémental ; gain à froid non établi (§3.5) |
| lld livré avec la toolchain | 15 ms en incrémental sur l'exemple | ne lisait pas le SDK courant en 1.99.1 ; un programme d'essai a lié en 1.100.0 (essai du 2026-11-17, pas une mesure, `bench/resultats/P1/lieurs-1.100.txt`), gain à chiffrer en P1 (§3.5) |
| Bibliothèque standard liée dynamiquement | moins de lien annoncé | aucun gain lisible ; l'exécutable ne tourne pas seul (§3.5) |
| Frontal parallèle (`-Zthreads=8`) | gain annoncé à froid | nightly ; aucun gain lisible (§3.5) |
| Un exécutable par niveau de CPU sur Apple | le mécanisme du brief | double les builds release pour trois fonctions ; la détection à l'exécution marche (§3.5). Recommandation, à trancher en P7 |
| Cache de build partagé entre arbres | éviter de tout recompiler dans un arbre neuf | rien à amortir ; un dossier partagé sérialise les builds des lots (§3.5) |

## 12. Plan de tests et de mesures

Le banc : `bench/temps-de-build/`, fiche `bench/temps-de-build/README.md`, commande
`bench/temps-de-build/measure.sh`.

| Critère | Comment il est mesuré | Banc ou test | Seuil |
|---------|-----------------------|--------------|-------|
| `C-1` build incrémental d'une crate feuille, profil dev | `cargo xtask build-time incremental`, médiane de 5 essais | `bench/temps-de-build/` | < 5 s. **Tenu** : 0,110 s (`bench/resultats/P0/build-time-moteur-incremental.json`, commit `25c918e`). Ligne de base ; à remesurer en P1 |
| Build à froid | `cargo xtask build-time cold` | idem | aucun seuil en P0 : fixé en P1, sur du code. 0,611 s (`bench/resultats/P0/build-time-moteur-cold.json`) |
| Build sans changement | `cargo xtask build-time no-change` ; échoue si un essai recompile | idem | aucun seuil en P0 : fixé en P1. 0,057 s (`bench/resultats/P0/build-time-moteur-no-change.json`) |
| Changement du socle (EX-10) | `--modified-crate t3dd_base --allow-dependents` | idem | **non mesuré en P0** : la mesure n'a pas été demandée au lot 3. Sur le squelette, aucune crate ne dépend d'une autre : elle ne mesurerait que `t3dd_base` vide. Première mesure et seuil en P1 |
| Choix du lot 3 | variantes face à leur témoin | `bench/resultats/P0/variantes/` et les constats de `bench/resultats/P0/` | sans seuil : chaque choix porte ses chiffres (§3.5) |

Tests livrés :

- `t3dd_profiling` : `tests/zero_cost.rs` (exécutables identiques sans instrumentation, en
  `dev` et en `release`, informations de débogage coupées ; sous macOS seulement, où deux
  builds du même programme donnent le même fichier) ; tests unitaires de l'interface CPU,
  des zones GPU, des numéros de requête, de l'attente à la sortie, du garde qui ne change
  pas de thread.
- `examples/p0-profilage` : ligne de commande et sortie JSON ; en build instrumenté, un
  échange initial joué contre le client pour vérifier le protocole 82.
- `xtask` : lecteur JSON, ligne de commande, protocole de mesure sur des workspaces
  d'essai, `crate-graph` sur des workspaces d'essai et sur le vrai workspace, provenance.
- CI : tout ce qui précède sur trois systèmes, avec et sans toutes les features.

Test d'allocation : sans objet (aucun système chaud) ; la preuve de coût nul en tient lieu
pour l'instrumentation.

## 13. Écarts, risques, questions ouvertes

**Écarts au brief ou aux règles.**

- **T-BUILD-2 (MUST) livrée en partie** : pas de sélection du niveau de CPU au lancement.
  Elle se tranche et se livre en P7 (`application-native.md`), qui produit l'exécutable
  livré. Coût en P0 : aucun, rien n'est livré.
- **DEC-067 n'est pas entièrement tenue** : l'exécutable release garde 68 chemins de
  fichiers source, dont 3 sous le dossier personnel de qui l'a construit
  (`bench/resultats/P0/symboles-release-profiling.txt`). Le nom de l'utilisateur partirait
  avec un build livré. L'obstacle n'est pas le profil release imposé. Le remplacement des
  préfixes de chemins est une option du compilateur, pas une clé de profil : posée dans la
  configuration, elle s'appliquerait à tous les profils. Le bon endroit est la commande de
  livraison, en P7. L'option de profil `trim-paths`, annoncée stable en Cargo 1.101, serait
  l'autre voie ; elle toucherait le profil release, donc demande le mainteneur.
- **Exceptions de l'instrumentation demandées, non acquises** (§5) : threads hors de
  l'ordonnanceur, verrous sur le chemin d'une frame, client hors de l'ordonnanceur,
  threads de l'exemple. Plus, sans règle qui l'interdise : allocations et enregistrement
  sans profileur dans un build instrumenté (§6).
- **Mesures faites sur une machine qui n'était pas au repos**, contre `bench/README.md`
  (« rien d'autre »), et sous des conditions qui ne sont pas les mêmes pour toutes les
  séries (§3.5).
- **Des séries publiées sorties d'une version du banc retouchée depuis.** La règle
  (`docs/agents/mesures.md`) : un chiffre sorti d'un banc corrigé depuis ne se publie pas.
  Les six séries de C-1 ont été reprises après la correction du second tour de relecture,
  qui changeait la règle d'attente : elles sortent de la version `2f6a5f7` du script. Les
  trois retouches suivantes (le nettoyage `e5d4741` ; le verrou, le refus de l'outil de
  mesure et la lecture des réglages, `46754db` ; l'en-tête seul, `b9888dc`) ne les ont pas
  fait reprendre. Raison : deux comparaisons avec un faux `cargo`, pour une série lancée
  seule avec les réglages par défaut — le relecteur du troisième tour entre la version
  `2f6a5f7` et le nettoyage, l'implémenteur entre la version `2f6a5f7` et la version
  finale, sur les trois mesures — n'ont montré aucune différence (statut, sorties, relevé,
  journal, commande reçue par `cargo`) ; et aucune des 75 séries n'en chevauche une autre.
  Limites : la boucle d'attente n'a pas été comparée sous une charge au-dessus de la
  limite ; les scripts de comparaison ne sont pas versionnés. Prise à la lettre, la règle
  demande une reprise, une commande par série. C'est un choix de l'agent qui conduit le
  chantier, consigné dans `docs/plan/ETAT.md`, à relire par le mainteneur.
- **Les variantes sortent des premières versions du protocole.** Tous les chiffres qui
  portent un choix du lot 3 (`cc` au niveau 0, `lld`, Cranelift, `-Zthreads=8`, release,
  niveaux de CPU) ont été lancés sans attente, puis avec une attente sur le seul processus
  le plus occupé ; ils n'ont pas été repris. Ce qui atténue : l'outil qui chronomètre n'a
  pas changé de la nuit, et chaque variante a tourné à côté de son témoin, sous le même
  protocole (fiche, « La règle et le choix »).
- **La mesure « socle » d'EX-10 n'est pas faite en P0** (§12).
- **PIL-6 en partie** : les scripts de contrôle répondent en texte, pas en JSON (§9).
- **Règle n°3 et C-9** : pas de registre de commandes ni de réglages ; rattachement en P1.
- **Lots qui partagent des fichiers** : `.cargo/config.toml` est touché par L2 (l'alias)
  et par L3 ; `Cargo.toml` par L1, L2 et L3 (membres, profils, commentaires). Le tableau
  du brief avait déjà ce chevauchement ; les lots se sont suivis dans le temps, et l'agent
  qui conduit le chantier a raccordé ces fichiers à chaque fusion (DEC-082).
- **`tools/check-conformite.sh` est écrit en français** (identifiants, commentaires,
  messages), contre `07-conventions-rust.md` ; son en-tête dit encore « autorisées par le
  mainteneur », dépassé par DEC-086 (`ETAT.md`, « En attente du mainteneur »). Résolu depuis :
  DEC-098, script traduit et en-tête corrigé, fusionné le 2026-11-17 (commit `2c570ad`).

**Choix faits en l'absence du mainteneur (DEC-090)**, repris tels quels de
`docs/plan/ETAT.md` :

| Date | Choix | D'où vient la réponse |
|------|-------|-----------------------|
| 2026-11-17 | Un `cargo build` sans option à la racine ne construit que les crates du moteur (`default-members = ["crates/*"]`) : ni `xtask`, ni l'exemple. Les commandes avec `--workspace` et `cargo run -p …` couvrent tout. | Critère C-1 (`05-criteres-chiffres.md`) : il chronomètre `cargo build` ; l'outil de mesure ne doit pas se chronométrer lui-même. Pratique courante des workspaces Cargo. |
| 2026-11-17 | L'outil `xtask` reste sans dépendance (JSON lu et écrit à la main). | Brief P0, tâche 3 ; ses dépendances entreraient dans le `Cargo.lock` du workspace et dans tout build `--workspace`. |
| 2026-11-17 | Le lot 4 (CI) démarre pendant la relecture du lot 2 et se fusionne à son rang, après le lot 3. Ses étapes qui utilisent `xtask` sont écrites d'après l'interface du lot 2 et vérifiées à la fusion. | DEC-082 ; `bench/README.md` : une mesure se fait seule sur la machine, donc tout ce qui compile passe avant le lot 3. |
| 2026-11-17 | `cargo-deny` 0.21.0 installé sur la machine de référence. | Brief P0, tâche 9. |
| 2026-11-17 | Deux mesures lancées en même temps dans le même dossier de build sont refusées par un verrou ; le verrou « un seul banc sur la machine » reste une consigne, à faire tenir par l'outillage des bancs. | `bench/README.md` (« un seul banc à la fois ») ; noté pour le lot 3. |
| 2026-11-17 | Un seul script, `tools/check.sh`, déroule tous les contrôles d'un lot, avertissements refusés ; la CI appelle le même script. Les contrôles d'`AGENTS.md` y renverront à la fusion du lot 4. | DEC-089 : la CI ne tourne qu'à la porte, donc ce qu'elle refuse doit être refusé avant la fusion d'un lot. Pratique courante : une seule source pour les contrôles locaux et ceux de la CI. |
| 2026-11-17 | La CI installe `cargo-deny` par `cargo install` à version épinglée, sans action tierce de plus. Elle contrôle aussi les avis de sécurité et les versions retirées, dans un job à part : un avis publié entre deux portes peut la faire échouer sans aucun commit. | Brief P0, tâche 9 ; DEC-061. Pratique courante des dépôts Rust pour les avis de sécurité. |
| 2026-11-17 | La CI refuse les avertissements par le réglage `build.warnings` de Cargo, et non plus par `RUSTFLAGS`, qui remplaçait les options de `.cargo/config.toml` (le niveau de CPU `apple-m1` n'était pas appliqué). Elle compile aussi le build instrumenté (`--all-features`) et la documentation. | Brief P0, tâche 9 ; notes de version de Cargo 1.97. |
| 2026-11-17 | Le lot 4 possède, en plus de `ci.yml` et `deny.toml`, `tools/check.sh` et la section « Licences » de `tools/check-conformite.sh`. | Mêmes raisons ; le brief ne donnait que les deux premiers fichiers. |
| 2026-11-17 | Le lot 4 (CI) se fusionne juste après le lot 2, avant les mesures du lot 3, et non à son rang. | `bench/README.md` : une mesure se fait seule sur la machine, donc tout ce qui compile passe avant. Les fichiers des lots 3 et 4 ne se croisent pas, et le lot 3 reçoit ainsi le script de contrôles unique. |
| 2026-11-17 | L'outil de mesure du temps de build tourne de bout en bout par une étape de `tools/check.sh` lancée seulement quand on la nomme (`build-time-tool`), que la CI appelle ; ses résultats s'appellent `<mesure>.not-a-measure.json` et la CI les garde 7 jours. | Relecture de conformité du lot 4 : ce que la CI refuse doit pouvoir être refusé avant la fusion d'un lot (DEC-089) ; `08-machine-de-reference.md` : rien de ce que la CI chronomètre n'est une mesure. |
| 2026-11-17 | La règle « une feature Cargo compile sur les trois systèmes » n'est pas écrite : c'est une règle nouvelle, laissée au mainteneur. La CI et `tools/check.sh` construisent avec `--all-features` parce que la seule feature d'aujourd'hui, `instrumentation`, le permet ; le script dit quoi changer le jour où une feature sera liée à une plateforme. | `04-stack-imposee.md` isole les SDK propriétaires « derrière une option de compilation », sans dire laquelle. |
| 2026-11-17 | `cargo xtask crate-graph` refuse tout paquet pris par un chemin hors du workspace : une dépendance déclarée par un membre, mais aussi un `[patch]` ou un `[replace]`, lus dans `Cargo.lock`. | DEC-061 et DEC-077. Vérifié sur un workspace d'essai avec `cargo-deny` 0.21.0 : son contrôle des sources ne regarde pas une dépendance par chemin, et son contrôle des licences saute une crate `publish = false` où qu'elle vive. |
| 2026-11-17 | Un résultat de mesure enregistre en plus l'empreinte de chaque fichier modifié, l'état thermique avant et après, l'éditeur de liens et le compilateur C. Le dossier personnel n'y paraît jamais (`<home>`). | `05-criteres-chiffres.md`, « Conditions », et « ne jamais publier un chiffre non reproductible » ; relecture de conformité du lot 2. |
| 2026-11-17 | Le lot 3 possède, en plus des fichiers du brief, la fiche du banc `bench/temps-de-build/README.md` et la commande du banc `bench/temps-de-build/measure.sh`, et traduit en anglais les commentaires français des trois fichiers de configuration. | `bench/README.md` : un banc a sa fiche ; `07-conventions-rust.md` : commentaires en anglais. |
| 2026-11-17 | Pour chiffrer ce que la version expérimentale ferait gagner (tâche 6), le lot 3 installe une nightly datée par rustup, hors de `rust-toolchain.toml`. | Brief P0, tâche 6 ; DEC-045 : le canal reste stable, le mainteneur décide sur les chiffres. |
| 2026-11-17 | La liaison dynamique des crates du moteur n'est mesurée que dans ce que le squelette permet : aucune crate du moteur n'a encore de code à lier. Le lot 3 décrit le mécanisme et la commande à relancer en P1. | Brief P0, tâche 4 : « chaque choix porte son chiffre » ; un chiffre sur des crates vides ne dirait rien. Pratique des autres moteurs : liaison statique par défaut, liaison dynamique en option de développement. |
| 2026-11-17 | Deux charges de mesure : « moteur » (`cargo build` simple, ce que C-1 chronomètre, sans édition de liens) et « exemple » (l'exemple instrumenté, seul exécutable du dépôt qui lie du code). En incrémental, la crate modifiée de la charge « exemple » est l'exemple lui-même. | `05-criteres-chiffres.md`, C-1 ; un éditeur de liens ou un backend ne se compare que là où quelque chose se lie. |
| 2026-11-17 | Les crates `cc`, `shlex` et `find-msvc-tools`, qui ne servent qu'aux scripts de build, passent à `opt-level = 0` en dev. C'est le seul changement de valeur du lot 3. | Mesure : −29 % sur le build à froid de l'exemple (`bench/resultats/P0/variantes/exemple-cold-cc-o0.json` contre `exemple-cold-temoin-2.json`). |
| 2026-11-17 | Éditeur de liens d'Apple par défaut ; pas de Cranelift ; aucune liaison dynamique activée ; `debug = "line-tables-only"` gardé. | Mesures du lot 3 (`bench/temps-de-build/README.md`) : `lld` ne lisait pas le SDK de macOS 27 en 1.99.1 (un programme d'essai a lié en 1.100.0, essai du 2026-11-17 et pas une mesure, §3.5 ; son gain se chiffre en P1) ; Cranelift demande la nightly (DEC-045), refuse le plancher `apple-m1` et ne gagne rien en incrémental ; les autres écarts sont dans le bruit. Pratique des autres moteurs en Rust sous macOS : éditeur de liens du système. |
| 2026-11-17 | Le mécanisme de sélection du niveau de CPU au lancement n'est pas livré en P0 : seul le plancher `apple-m1` est activé, et la recette d'un build au niveau de la machine est écrite. Recommandation du lot 3, à trancher en P7 : sur Apple, un seul exécutable au plancher et des noyaux choisis à l'exécution ; sur x86-64, un exécutable par niveau et un lanceur. | Brief P0, tâche 5 : « décrire le mécanisme de sélection ». Vérifié sur la machine : la détection à l'exécution répond juste sous macOS. C'est un écart à T-BUILD-2, déclaré dans le design. |
| 2026-11-17 | La toolchain est épinglée à 1.99.1, la version de la machine de référence, et non à la stable du jour (1.100.0, sortie le 2026-11-12). Remplacée par la ligne suivante (DEC-118). | Brief P0, tâche 6. Cargo 1.100 change la disposition de son dossier de build, et les tests de l'outil de mesure n'ont tourné qu'avec 1.99 ; l'épinglage avance quand ils passent avec la nouvelle disposition, et les chiffres se refont alors. |
| 2026-11-17 | La toolchain passe à 1.100.0 (DEC-118). L'outil de mesure n'avait rien à adapter à la nouvelle disposition du dossier de build : il suit les fichiers que lui annoncent les messages JSON de Cargo, pas les chemins du dossier, et ses tests passent en 1.100.0. Les chiffres de P0 restent ceux de 1.99.1 ; ceux de C-1 se refont en P1. | DEC-118 ; lot `P1-toolchain-1-100` et sa relecture complète. Cargo 1.100 rend stables ses propres lints (CHANGELOG de Cargo, https://doc.rust-lang.org/nightly/cargo/CHANGELOG.html : « Stabilize Cargo's own linting system » en 1.100 ; `build.warnings`, stable en 1.97, ne couvre ces lints que depuis cette stabilisation : sa prise en charge des lints de Cargo n'est notée qu'en nightly dans la 1.98) : `unused_workspace_dependencies` est permis dans le workspace, la pile imposée y étant déclarée avant usage (liste de départ de la règle `docs/regles/04-stack-imposee.md`, l. 28-30, et en-tête de `[workspace.dependencies]` ; le lot L0 de `core.md` déclare les dépendances de tous ses lots) ; ce `allow` est compensé par un contrôle demandé au lot d'outillage LT : chaque entrée de `[workspace.dependencies]` doit être citée par un design ; `unused_dependencies` est refusé, dans le workspace par `tools/check.sh` (`CARGO_BUILD_WARNINGS=deny`), dans les projets de `bench/` par leur table `[lints.cargo]`. Ce lint ne s'exerce que quand Cargo compile toutes les cibles du paquet hors tests (`check`, `build`, `clippy`, `test`, ou `run` sans filtre de cible) : l'étape `bench` de `tools/check.sh` (`clippy --all-targets`) et la commande du banc (`build --release` complet, ou `run` sans filtre) le font passer ; une commande qui choisit ses cibles (`--lib`, `--bin`), `cargo doc`, `fmt`, `tree` ou `metadata` ne le passent pas. Il ne regarde que `[dependencies]` et `[build-dependencies]` : Cargo ne vérifie pas les `[dev-dependencies]`. |
| 2026-11-17 | Pas de cache de build partagé entre arbres de travail pour l'instant. | Mesure du lot 3 : le premier build d'un arbre neuf coûte moins d'une seconde pour le moteur, quatre pour l'exemple. La question se repose en P1 et se tranche avant P2, à l'arrivée des grosses dépendances. |
| 2026-11-17 | Le verrou « un seul banc à la fois sur la machine » est tenu par la commande du banc (`bench/temps-de-build/measure.sh`), qui refuse aussi de partir quand un compilateur ou une mesure tourne, attend une machine calme et relève les conditions. Ses seuils sont des réglages : charge totale 400 %, attente 600 s. L'outil `cargo xtask build-time`, lancé directement, ne tient que le verrou de son dossier de build. | `bench/README.md` : un seul banc à la fois ; relecture complète du lot 3. La limite de 400 % est un raisonnement (quatre cœurs sur douze), pas une mesure. |
| 2026-11-17 | Les séries publiées ont été reprises après la correction du script du banc au second tour de relecture, qui changeait la règle d'attente : elles sortent de sa version `2f6a5f7`, lancée sur le commit `25c918e`. Elles n'ont **pas** été reprises après les trois retouches suivantes du script : le nettoyage du troisième tour (`e5d4741`), le verrou pour toute la machine, le refus quand l'outil de mesure tourne et la lecture des réglages (`46754db`), puis l'en-tête seul (`b9888dc`). Les variantes, qui portent les choix du lot, sortent elles des premières versions du protocole (sans attente, puis attente sur le seul processus le plus occupé) et n'ont pas été reprises non plus. | `docs/agents/mesures.md` : « un chiffre sorti d'un banc corrigé depuis ne se publie pas ». Deux comparaisons avec un faux `cargo`, pour une série lancée seule avec les réglages par défaut : le relecteur du troisième tour entre la version `2f6a5f7` et le nettoyage ; l'implémenteur entre la version `2f6a5f7` et la version finale, sur les trois mesures (statut, sorties, relevé, journal, commande reçue par `cargo`) : aucune différence. Aucune des 75 séries n'en chevauche une autre. Limites : la boucle d'attente n'a pas été comparée sous une charge au-dessus de la limite, et les scripts de comparaison ne sont pas versionnés. Pour les variantes : l'outil qui chronomètre n'a pas changé, et chaque variante a tourné à côté de son témoin. La règle prise à la lettre demande une reprise : une commande par série, si le mainteneur la veut (fiche du banc, « La règle et le choix »). |
| 2026-11-17 | La CI de fin de chantier a échoué à son premier passage ; sa correction passe par un lot de correction (`lot/P0-test-couleur`) : un implémenteur, la relecture complète, la conformité, les contrôles, la fusion dans `develop`, puis `develop` dans `main` une seconde fois. Seul le test est corrigé : l'outil de mesure n'est pas touché. | DEC-078 : toute livraison de code est relue, même petite ; DEC-089 : l'agent corrige si la CI échoue. L'outil ne lit jamais le texte du journal de Cargo, seul le test le faisait ; toucher à l'outil obligerait à reprendre les séries publiées. |
| 2026-11-17 | La CI garde `CARGO_TERM_COLOR=always`, que les contrôles locaux ne posent pas. La différence est écrite au design (§3.6) ; le test fautif fixe lui-même la couleur du build qu'il lit. | Pratique des autres projets : les workflows Rust sur GitHub posent cette variable, parce que la CI n'a pas de terminal ; en local, Cargo choisit seul. Un test ne dépend pas de l'environnement de qui le lance. Limite : si le `--color never` du test est retiré, seuls la CI ou un poste réglé de même le verront. |
| 2026-11-17 | La commande du banc sort en statut 3, 4 ou 5 en plus de 0, 1 et 2 (refus, charge illisible, masquage échoué) ; le §9 ne promet « 0, 1 ou 2 » que pour `tools/check.sh` et `cargo xtask`. Écart laissé tel quel jusqu'au portage de la commande en Rust (DEC-100), qui fixera un seul jeu de statuts. | Relecture de conformité du lot `P1-conformity-script-fixes`. |
| 2026-11-17 | Étape `bench` ajoutée à `tools/check.sh` par le lot `P1-prep-maths`, en avance sur le lot d'outillage LT de `core.md`, qui la reprend : elle contrôle les projets de `bench/`, hors du workspace, et seule la machine de référence la lance. | Relecture de conformité du lot `P1-prep-maths` : un banc est du code, contrôlé avant sa fusion (DEC-078, DEC-089) ; ses boucles lisent la bibliothèque de maths de Trillion3D par un lien local. |

**Propositions de règles de ce design.** DEC-090 permet de trancher un doute, pas d'écrire
une règle : ces deux propositions attendent le mainteneur.

1. **Aucun chiffre publié, critère ou banc, ne vient d'un build instrumenté.** Le profil
   `profiling` sert à comprendre, pas à publier. Raison : la règle « coût nul quand
   l'instrumentation est désactivée », et les coûts de §5 et §6.
2. **Aucune de nos crates n'a de script de build sans justification dans son design**
   (EX-12, `BLD-F9`). Aucun contrôle automatique ne le ferait tenir aujourd'hui ; il
   pourrait s'ajouter à `crate-graph`.

**Risques.**

- **Les chiffres de P0 ne disent rien d'un moteur** : chaque choix de §3.5 se remesure en
  P1, et se change par amendement s'il ne tient plus.
- **La mesure par défaut ne lie aucun exécutable** : C-1, tel que défini, ne voit pas
  l'éditeur de liens. À partir de P1, le rapport publie aussi une charge qui relie un
  exécutable du moteur.
- **Le bruit** : jusqu'à 16,4 % entre séries identiques sur l'exemple, 21 à 34 % sur la charge
  « moteur » (§3.5). Pour lire un écart de quelques pour cent en P1, il faut une machine
  au repos, des reprises, et un témoin de la même session.
- **Un arbre de travail lit la configuration de Cargo du dépôt principal** (§3.4). Remède
  possible : ranger les arbres hors du dépôt principal.
- **La clé `paths` de Cargo** échappe à `crate-graph` et à `cargo-deny`.
- **La preuve de coût nul ne tourne que sous macOS.**
- **Un build instrumenté laissé sans profileur grossit sans limite.** Piste pour P1 : une
  option de build « enregistrer seulement quand un profileur est connecté ».
- **Le profil `profiling` hérite de la LTO complète** : non chronométré, mais le release
  dont il hérite coûte 2,112 s après une seule ligne changée
  (`bench/resultats/P0/variantes/exemple-release-incremental-apple-m1.json`).
- **La toolchain a changé depuis les chiffres de P0** : ils ont été pris en 1.99.1, la
  toolchain est 1.100.0 (DEC-118) ; ceux de C-1 se refont en P1. `lld`, qui ne lisait
  pas le SDK de macOS 27 en 1.99.1 : un programme d'essai a lié avec en 1.100.0 (essai
  du 2026-11-17, pas une mesure, `bench/resultats/P1/lieurs-1.100.txt`, §3.5). L'éditeur
  de liens d'Apple reste le défaut tant que le gain de `lld` avec ce SDK n'est pas
  chiffré, en P1.
- **Une entrée abandonnée de `[workspace.dependencies]` n'est plus signalée** : le lint
  `unused_workspace_dependencies` est permis dans le workspace (journal du 2026-11-17).
  Contrôle demandé au lot d'outillage LT : chaque entrée doit être citée par un design.
  Tant qu'il n'existe pas, rien ne le vérifie.
- **Coût de la CI** : non mesuré (§3.6).
- **Version de Tracy** : le profileur de la machine doit rester à la version du client
  embarqué (0.14.1) ; à recompiler quand `tracy-client` passera à 0.15.0.

**À inscrire au brief de P1** (pour le rapport de chantier). `docs/plan/P1-coeur.md` ne
prend en entrée ni `modules-et-build.md` ni ce design, et ne confie à `core.md` aucun des
points suivants :

- prendre `docs/specs/modules-et-build.md` et ce design en entrée ;
- l'ordre de démarrage tiré du graphe et l'arrêt inverse (EX-4, `BLD-F10`) ; l'hôte, la
  phase et les plateformes déclarés par données (EX-3) ; les dépendances publiques et
  privées (EX-2) ;
- la première mesure « socle » et les seuils du froid, du socle et du « sans changement »
  (EX-10) ;
- une charge de mesure qui relie un exécutable du moteur ;
- la décision du cache de build partagé, chiffres à l'appui, avant P2 (EX-11) ;
- les mesures à refaire : éditeur de liens, Cranelift, liaison dynamique des crates du
  moteur, profil dev (dont le niveau des crates de macros), frontal parallèle, gain
  d'exécution de `apple-m2`, coût d'un build `profiling` ;
- l'exposition par commande de l'outillage de P0 et de l'état de l'instrumentation ; le
  passage de ses options au registre de réglages ;
- si le mainteneur l'accepte, le contrôle « pas de script de build » dans `crate-graph`.

Et plus loin : le coût des verrous du client Tracy, avec de vraies zones GPU (P2) ; la
sélection du niveau de CPU et les chemins de sources dans le build livré (P7).

**Questions pour le mainteneur** (aucune posée pendant son absence ; à la porte) :

**Réponses du mainteneur, le 2026-11-17**, par questionnaire (`docs/plan/decisions.md`) ;
le texte des questions est laissé tel qu'il a été posé :

| Question | Réponse | Décision |
|:--------:|---------|----------|
| 1 | exceptions admises, pour les seuls builds instrumentés | DEC-093 |
| 2 | les deux règles sont écrites | DEC-094 |
| 3 | correction en P7, à la livraison | DEC-095 |
| 4 | sélection du niveau de CPU livrée en P7 | DEC-096 |
| 5 | canal stable ; version expérimentale remesurée en P1 | DEC-097 |
| 6 | le script se traduit en anglais, dans un commit dédié | DEC-098 |
| 7 | `cfg` de plateforme pour un SDK ; toute feature compile sur les trois systèmes | DEC-099 |
| 8 | logique du banc portée en Rust en P1 ; scripts admis d'ici là | DEC-100 |
| 9 | écart accepté : les séries ne sont pas reprises | DEC-092 |


1. **Les exceptions de l'instrumentation** (§5) : les trois threads du client Tracy ; ses
   verrous sur le chemin d'une frame, un par marque de fin de frame et quatre par zone
   GPU, coût en temps non mesuré en P0 (mesure en P2) ; le client hors de
   l'ordonnanceur ; les threads de travail de l'exemple. **Recommandation** : les admettre
   pour les seuls builds instrumentés, jamais dans un build publié ni dans un build qui
   produit un chiffre publié.
2. **Les deux propositions de règles** ci-dessus.
3. **DEC-067** : corriger les chemins de sources par le remplacement des préfixes dans la
   commande de livraison de P7, ou par `trim-paths` dans le profil release quand il sera
   stable ?
4. **T-BUILD-2** : accepter que la sélection au lancement soit livrée en P7, avec la
   recommandation du lot 3 comme point de départ.
5. **DEC-045** : la nightly ne gagne rien de lisible sur le squelette (§3.5) ; le canal
   stable est le défaut en vigueur, la décision est au mainteneur.
6. **`tools/check-conformite.sh`** en français : le traduire en un commit dédié, ou
   l'admettre ?
7. **Une feature compile sur les trois systèmes** : l'écrire comme règle, ou isoler un SDK
   propriétaire par un `cfg` de plateforme ?
8. **La commande du banc en bash** (`bench/temps-de-build/measure.sh`), alors que DEC-010
   dit que les outils s'écrivent en Rust ; `tools/check.sh` est un précédent, et ses
   conditions ne sortent qu'en texte (PIL-6). **Recommandation** : porter cette logique
   dans `cargo xtask build-time` en P1, avec le registre de commandes et de réglages ;
   l'admettre d'ici là.
9. **Reprendre les séries publiées** avec la version finale de la commande du banc, ou
   accepter l'écart déclaré plus haut ?

### Questions de l'amendement 1 (lot LT de P1)

Posées au mainteneur à la porte de ce design, avec `core.md`. Chacune porte la
recommandation de l'architecte ; rien n'est acquis avant sa réponse. **Depuis la préparation de
la validation (DEC-223, §15.20)** : A1, A2 et A6 sont **tranchées par DEC-224** (2026-11-19),
toutes trois selon la recommandation, option (a) de §15.20 ; A8 passe à la mesure, avec son
défaut ; A3, A4, A5, A7 et A9 sont des choix de l'outillage que la validation du design retient ;
A10 est close (DEC-189). La table ci-dessous reste pour la trace.

| # | Question | Recommandation | Où |
|:--:|----------|----------------|-----|
| A1 | **Lecture de DEC-100 après le portage du banc.** DEC-100 n'admet les trois scripts bash que « jusqu'au portage du banc dans `cargo xtask` ». Le portage fait, que deviennent `tools/check-conformite.sh`, `tools/check.sh` et **les quatre autres scripts suivis par git**, que DEC-100 ne nomme pas (`tools/gen-carte-crates.sh`, `tools/gen-index-specs.sh`, `tools/gen-squelette.sh`, `tools/normaliser-etudes.sh`) ? | (1) `tools/check-conformite.sh` se porte en Rust dans LT4, dans un paquet sans dépendance au moteur (`tools/conformity/`) dont le binaire se lance sans Cargo pendant une mesure : ses reports sont des problèmes d'analyse que le bash tient mal. (2) `tools/check.sh` reste en bash, **réduit à une liste d'étapes qui n'appellent que `cargo`, le binaire de conformité et `cargo xtask call`**, sans logique ; sous Windows il demande Git Bash, comme aujourd'hui en CI. C'est la commande que `AGENTS.md`, la CI et les relectures nomment ; `dev.check.run` la rejoint au registre ; le porter entièrement se reposerait en P2. (3) Les trois générateurs se portent en commandes (`dev.crate_map.generate`, `dev.spec_index.generate`, `dev.crate_skeleton.create`), sorties identiques à l'octet ; `tools/normaliser-etudes.sh` est retiré, ses corrections devenant des refus du contrôle. Après LT, le seul script hors de Rust est `tools/check.sh`. **Tranchée : retenue telle quelle (DEC-224, A1 (a))** | §15.7, §15.8 |
| A2 | **La section « Licences » du contrôle de conformité** (lot de la CI de P0, clos) : la porter, ou la retirer ? | La retirer : elle refait l'étape `deny` de `tools/check.sh`, que la CI lance déjà dans le même job. Une seule voie pour les licences. Conséquence : LT4 retire tout le script, section « Licences » comprise ; `core.md` §14 lui donne le script entier (D5 faite). **Tranchée : retirée (DEC-224, A2 (a))** : la section disparaît sans être portée dans `tools/conformity/`, l'étape `deny` la couvre | §15.7 |
| A3 | **Fichiers du lot LT** : réglée sans le mainteneur. `core.md` §14 donne à LT `.github/workflows/ci.yml`, `bench/shared/**`, la ligne `members` du `Cargo.toml` racine, les tests de listes des bancs, et, depuis la demande D5 (faite), `tools/conformity/**`, les quatre scripts de `tools/` qu'il retire (A1), tout `tools/check-conformite.sh`, section « Licences » comprise (A2), et, dans les projets de `bench/` qui recopient les listes, les copies, `LEFT_OUT_OF_XTASK` et leur `Cargo.lock` | Rien à décider : gardée pour la trace | §14, §15.5, §15.7, §15.16 |
| A4 | **`bench-runner` entre dans le workspace**, membre hors couches comme `xtask` (`kind = "tool"`, sans couche, hors de `tools/crates.tsv`), pour être l'endroit unique de la partie « machine » des bancs et des listes de variables de build | Oui : sinon la même logique vit deux fois (`xtask` et `bench/shared`), ou un banc compile tout `xtask` | §15.5, §15.14 |
| A5 | **« Chaque entrée de `[workspace.dependencies]` est citée par un design »** : un chantier dont aucun design n'est écrit (P2 à P10) n'a pas de design qui cite sa pile | Admettre la citation par la table de `docs/regles/04-stack-imposee.md` tant qu'aucun design du chantier de la ligne n'est `VALIDÉ` ; ensuite, seule une section 10 de design compte | §15.2 |
| A6 | **Deux reports « à trancher » du contrôle de code propre** (`ETAT.md`) : (a) le suffixe `_unchecked` : refuser seulement une fonction de chez nous qui porte ce nom, et admettre l'appel d'une fonction sûre d'une bibliothèque qui le porte (`toml_parser::Raw::new_unchecked`) ? (b) le type `&'static mut` : l'admettre, en ne refusant que l'élément `static mut` ? | Oui aux deux : un appel `unsafe` est déjà refusé par `unsafe_code = "forbid"`, le nom seul chez un tiers ne dit rien ; un `&'static mut` obtenu en Rust sûr (une fuite de boîte, par exemple) est tenu par le compilateur, quand un `static mut` demande `unsafe`. **Tranchée : oui aux deux (DEC-224, A6 (a))** : LT4 écrit les deux règles précisées | §15.7 |
| A7 | **Un seul jeu de statuts de sortie** : celui de `commandes.md` §3.12.1 pour tout l'outillage (`xtask`, `bench-runner`, la série, le binaire de conformité) ; la charge illisible (4 de `bench-runner` et de `measure.sh`) devient un refus (3, code général `unavailable`, raison `load_unreadable` dans `details`) ; l'échec du masquage (5 de `measure.sh`) et les statuts de signal que le script choisissait (129, 130, 143) disparaissent | Oui | §15.5, §15.12 |
| A8 | **Cache de build partagé entre arbres de travail** : le protocole et la règle de décision du §15.11 ; la décision elle-même au rapport de P1, avant P2 | Accepter le protocole ; trancher sur les chiffres du rapport | §15.11 |
| A9 | **Étape `module-presence` en local** : profil `dev` seulement (quatre builds de `p1-simulation`), le profil `release` en CI seulement | Oui : la marque de construction ne dépend pas du profil (`core.md` §3.2) ; la CI couvre le profil livré | §15.8 |

**Écart déclaré à DEC-100** : le banc est porté (LT2) avant le registre de commandes (LT3) et
de réglages (LT5), alors que DEC-100 le porte « avec » eux ; raison et coût au §15.5.

**Demandes de l'amendement aux autres designs** (détail au §15.16 ; transmises par l'agent
qui conduit le chantier, ce design ne les écrit pas chez eux) :

| # | À | Demande |
|:--:|---|---------|
| D1 | `reglages.md` (L4) | marquer le test `settings_coverage` `#[ignore = "run by the settings-coverage step"]` |
| D2 | `commandes.md` (§12, son L7) | marquer les tests `parity_*`, `parity_terminal_to_catalog` et `dev_federation` `#[ignore = "run by the command-parity step"]` |
| D3 | `core.md` (§9, L7) | `profiling.status` rend un champ `mode` (`off`, `full`, `on_demand`), lu dans `t3dd_profiling::INSTRUMENTATION_MODE` |
| D4 | `commandes.md` (§9.3, son L1) | publier la liste des domaines du socle et de l'outil `t3dd` comme une constante de `t3dd_command`, que `dev.crate_graph.check` lit à LT3 |
| D5 | `core.md` (§14, ligne LT) | ajouter aux fichiers de LT : `tools/conformity/**` ; `tools/gen-carte-crates.sh`, `tools/gen-index-specs.sh`, `tools/gen-squelette.sh`, `tools/normaliser-etudes.sh` (retirés) ; toute `tools/check-conformite.sh`, section « Licences » comprise (A2) ; dans les projets de `bench/` qui recopient les listes, les copies, `LEFT_OUT_OF_XTASK` et leur `Cargo.lock` |

**Ce qui a changé dans l'amendement 1, et où :**

| Date | Version | Ce qui a changé | Où |
|------|---------|-----------------|-----|
| 2026-11-17 | première écriture (`1e9717a`) | l'amendement entier | §15, §13, §14 |
| 2026-11-17 | reprise après la lecture de conformité (« à reprendre ») | commandes `dev.module_presence.check` et `dev.settings_coverage.check` ; cas du vocabulaire fabriqués à l'exécution depuis les motifs exportés ; listes qui disent une règle écrites dans le code, que seul le mainteneur étend ; les quatre générateurs en bash (A1) ; la conformité dans un paquet sans dépendance au moteur, binaire lancé sans Cargo pendant une mesure ; étape `profiling-full` ; demandes D1 à D5 ; réglages `dev.hardcoded.*` alignés sur `reglages.md` §9 ; `dev.bench.cooldown_seconds` ; `&'static mut` joint à A6 ; pile de l'amendement (§15.13) et §9, §10 ; fichiers de LT complétés ; corrections mineures (domaines du socle, fichiers de résultat cités, `cargo metadata --locked`, écart à DEC-100, variantes du vocabulaire, limite `.mesh`/`.task`, Windows, codes et signaux, prise d'effet des réglages, colonnes des passes) | §1, §9, §10, §13, §14, §15 |
| 2026-11-17 | points restants de `docs/plan/P1-lots.md` §4 (#28, #29, #30, #38) | clés de LT4 déclarées par `core-L0b` ; règle de propriété de `bench/shared` et des tests de listes des bancs (seuls les lots de bancs préparatoires avant LT2, LT seul ensuite) ; devenir de la section « Licences » selon A2 ; LT6 attend `commandes-L6` | §13 (A2), §14 (LT4, LT6), §15.5 |
| 2026-11-17 | lecture de conformité courte (« à reprendre ») | LT2 attend la fusion de tous les lots de bancs préparatoires de P1 (décision de l'agent qui conduit), raison fausse retirée ; A2 et A3 mises à jour après D5 (`core.md` donne tout le script à LT) | §13 (A2, A3), §14 (LT2), §15.5 |

## 14. Découpage en lots

P0 n'a pas eu de design avant le code : le tableau « Ordre et fichiers » du brief en a
tenu lieu.

| Lot | Contenu | Fichiers possédés | Dépend de | Critère de fin |
|-----|---------|-------------------|-----------|----------------|
| L1 `lot/P0-profilage` | tâches 1, 2, 10 : `t3dd_profiling`, exemple | `crates/t3dd_profiling/`, `examples/p0-profilage/`, l'inscription de l'exemple dans les membres, `Cargo.lock` | — | fusionné le 2026-11-17 (`f829e93`) |
| L2 `lot/P0-outillage` | tâches 3, 7 : `xtask` | `xtask/`, son inscription dans les membres, `default-members`, l'alias de `.cargo/config.toml`, `Cargo.lock` | — (démarré pendant la relecture de L1, DEC-082) | fusionné le 2026-11-17 (`7c38233`) |
| L4 `lot/P0-ci` | tâche 9 : CI et licences | `.github/workflows/ci.yml`, `deny.toml`, `tools/check.sh`, section « Licences » de `tools/check-conformite.sh`, `.gitattributes` | L2 pour ses étapes `xtask` | fusionné le 2026-11-17 (`7962888`) |
| L3 `lot/P0-mesures` | tâches 4, 5, 6, 8, 11 : mesures et choix | profils et commentaires de `Cargo.toml`, `.cargo/config.toml`, `rust-toolchain.toml`, `bench/temps-de-build/` (fiche et `measure.sh`), `bench/resultats/P0/` | L2 et L4 fusionnés ; machine où rien d'autre ne compile | fusionné le 2026-11-17 (`f6f4eeb`) |

Fichiers partagés entre lots : `Cargo.toml` (L1, L2, L3), `Cargo.lock` (L1, L2) et
`.cargo/config.toml` (L2, L3). Les lots se sont suivis ; l'agent qui conduit le chantier
a raccordé ces fichiers à chaque fusion (écart déclaré en §13).

### Le lot LT de P1 (amendement 1), en sept passes

LT est **un** lot de `core.md` (§14), avec un seul propriétaire. Il est trop gros pour une
seule livraison relue : il se livre en **sept passes** (la septième, LT7, née de DEC-136, reprise ici à la seconde passe d'amendement de P1), chacune sur sa branche, partie de
`develop` après la fusion de la précédente, relue (DEC-078, DEC-121), contrôlée et fusionnée
avant que la suivante parte ; **jamais deux passes en même temps** (`core.md` §14). La
colonne « créés par la passe » ne liste que des fichiers neufs, que nulle autre passe
n'ouvre avant elle ; tout fichier déjà existant qu'une passe modifie est dans « fichiers
existants touchés », même s'il est retouché par une autre passe ensuite. Les fichiers
touchés par plusieurs passes (`tools/check.sh`, `xtask/Cargo.toml`, `xtask/src/main.rs`,
`xtask/src/error.rs`, `.github/workflows/ci.yml`, `docs/manual/workspace-tools.md`, la
ligne `members` du `Cargo.toml` racine) ne sont jamais ouverts par deux passes à la fois,
puisque les passes se suivent. Aucun autre lot de P1 n'y touche (`core.md` §14 ; fichiers
manquants : demande D5).

| Passe | Contenu | Créés par la passe | Fichiers existants touchés | Dépend de | Critère de fin |
|-------|---------|--------------------|----------------------------|-----------|----------------|
| LT1 graphe et features | §15.2 (contrôles de `core.md` §3.6, dépendances refusées ou réservées, entrées de `[workspace.dependencies]` citées, clé `paths`) ; §15.3 (marques de features, listes par système) ; §15.9 (`instrumentation-on-demand`, étape `profiling-full`) ; §15.17 (puits de la plateforme réservé, compteurs à domaine, `cargo check` du socle pour iOS et Android, contrôle `needs`) ; §15.18 (troisième passe : crates de mécanique, crates d'effets jamais sur un serveur, crates de l'éditeur jamais dans un jeu, étape `web-target`, contrôle `toolchain-isolation`) | `xtask/src/crate_graph/**` (le module actuel scindé), `xtask/src/features.rs` | `xtask/src/crate_graph.rs` (retiré), `xtask/src/main.rs`, `xtask/src/error.rs`, `crates/t3dd_profiling/**`, `tools/check.sh`, `ci.yml`, la page de manuel, `tools/clippy-web/clippy.toml` (amendement 2 : la configuration de l'analyse de l'étape `web-target`, §15.18, que LT1 crée) | ce design et `core.md` validés ; L0 de `core.md` (ses clés de manifeste et la section « Foundation ») | tests du §15.2, du §15.3 et du §15.9 ; `tools/check.sh` passe ; CI des trois systèmes à la fin du chantier |
| LT2 série et bancs | §15.5 (`bench-runner` dans le workspace, ses métadonnées, listes uniques, statuts, format v2, série en Rust, mode `fresh-tree`) ; §15.6 (étape `bench` en Rust, manifestes des bancs) ; suppression de `bench/temps-de-build/measure.sh` | `xtask/src/build_time/series.rs`, `xtask/src/bench_projects.rs` | `bench/shared/**` (manifeste et `[package.metadata.t3dd]`, `Cargo.lock` retiré, sources, fiche), `bench/temps-de-build/**`, dans chaque projet de `bench/` qui recopie les listes : ses sources (copies, `LEFT_OUT_OF_XTASK`, test) et son `Cargo.lock` ; `xtask/Cargo.toml`, `xtask/src/build_time/**`, `xtask/src/provenance.rs`, `xtask/src/process.rs`, `xtask/src/error.rs`, `xtask/src/main.rs`, `tools/check.sh`, la ligne `members` du `Cargo.toml` racine, la page de manuel | LT1 ; `serde_json` déclaré par L0 de `core.md` (section « Commands ») ; **la fusion des lots de bancs préparatoires en cours à la validation**, `prep-pistes` et `prep-commandes-recherche`, fusionnés le 2026-11-19 (`002c127`, `cd6f691`) : attente tenue (DEC-223 ; décision de l'agent qui conduit le chantier, §15.5) | tests du §15.5 et du §15.6 ; une série d'essai de chaque mesure jouée de bout en bout (pas une mesure) ; `tools/check.sh bench` passe |
| LT3 commandes `dev.*` | §15.8 (macro de `commandes.md`, `catalog`, `call`, chaque outil devenu commande, JSON par `serde_json`, `dev.check.run`, `dev.math_api.check`, `dev.math_usage.measure`, `dev.crate_skeleton.create`, étapes `command-parity` et `math-api`) ; domaines du socle lus dans `t3dd_command` (D4) | `xtask/src/commands/**`, `xtask/src/math_api.rs`, `xtask/src/math_usage.rs`, `xtask/src/crate_skeleton.rs` | `xtask/Cargo.toml`, `xtask/src/main.rs`, `xtask/src/error.rs`, `xtask/src/cli.rs` et `xtask/src/json.rs` (retirés), `xtask/src/crate_graph/**`, `xtask/src/build_time/**`, `xtask/src/bench_projects.rs`, `xtask/src/features.rs` (déclarés comme commandes), `tools/gen-squelette.sh` (retiré), `tools/check.sh`, `ci.yml`, la page de manuel | LT2 ; L1 et L2 de `commandes.md` (`t3dd_command`, `t3dd_command_macros`) | `cargo xtask catalog` valide contre le schéma `t3dd.catalog.v1` ; tests du §15.8 ; le test de fédération de `commandes.md` (son L7) passe une fois ce lot-là fusionné |
| LT4 conformité en Rust | §15.7 : le paquet `tools/conformity/` (bibliothèque, binaire, motifs, listes de règles, `dev.crate_map.generate`, `dev.spec_index.generate`), ses reports, le corpus de gabarits ; suppression de `tools/check-conformite.sh` après la preuve d'égalité, et des générateurs en bash ; la section « Licences » disparaît avec le script, sans être portée (A2 (a), DEC-224 : l'étape `deny` la couvre) | `tools/conformity/**`, `xtask/src/commands/conformity.rs` | `tools/check-conformite.sh`, `tools/gen-carte-crates.sh`, `tools/gen-index-specs.sh`, `tools/normaliser-etudes.sh` (retirés), les données d'essai de `xtask` et de `bench-runner` qui écrivent un chemin local (§15.7), `xtask/Cargo.toml`, `xtask/src/crate_graph/**` (listes de règles lues dans le paquet, constante du titre de la carte partagée), `xtask/src/bench_projects.rs` (lecture des manifestes par `toml_parser`), la ligne `members` du `Cargo.toml` racine, `tools/check.sh`, la page de manuel | LT3 ; `toml_parser` et `syn` déclarés dans `[workspace.dependencies]` par `core-L0b` (seul auteur, avec `core-L0`, de cette table en P1) ; réponses A1, A2 et A6, données par DEC-224 (toutes (a)) | égalité des verdicts avec le script sur les cas fabriqués et sur le dépôt, aux changements voulus près (listés) ; chaque report d'`ETAT.md` couvert par un cas ; fichiers générés identiques à l'octet à ceux des scripts |
| LT5 réglages | §15.4 : `dev.hardcoded.check` et l'étape `hardcoded`, bloquante ; `dev.settings_coverage.check` et l'étape `settings-coverage` ; réglages `dev.*` passés au registre | `xtask/src/hardcoded/**`, `xtask/src/settings_coverage.rs`, `xtask/src/settings.rs` | **toutes les commandes de `xtask`** dont les options deviennent des réglages : `xtask/src/commands/**`, `xtask/src/crate_graph/**`, `xtask/src/build_time/**`, `xtask/src/bench_projects.rs` ; `xtask/Cargo.toml`, `tools/check.sh`, `ci.yml`, la page de manuel | LT4 ; L1 à L4 de `reglages.md` ; D1 | échantillons de `reglages.md` testés ; taux de fausses alertes publié sur le code de P1 ; les deux étapes dans `--help` et dans la CI |
| LT6 modules | §15.8 : `dev.module_presence.check` et l'étape `module-presence` ; §15.18 (troisième passe) : l'étape `game-release` et le refus de `code_reload` dans un jeu préparé | `xtask/src/module_presence.rs` | `xtask/src/commands/**`, `tools/check.sh`, `ci.yml`, la page de manuel | LT5 ; L7 et L8 de `core.md` ; `commandes-L6` (`t3dd_cli`, l'outil `t3dd`) | les cas du §12 de `core.md` (« module non choisi ») passent ; un binaire à marque fausse est refusé |
| LT7 options du multijoueur (DEC-136 ; décrite d'abord dans `core.md` §14) | l'étape `multiplayer-options` de `tools/check.sh` et de la CI : `t3dd_command`, `t3dd_ecs` et `t3dd_frame` construits et testés sans option, puis avec chacune de leurs options (`rollback`, `paired-tracks`, `replication`), puis avec toutes ; `p1-simulation` avec et sans son option `multiplayer-test` ; **seconde passe** : étapes `toml-1-0` et `scene-canonical` (§15.17) et étape `xarch-identity`, le test d'identité d'une architecture à l'autre de `ecs.md` (B5, `prep-ecs-xarch`) joué sur arm64, x86-64 et `wasm32-wasip1` sous `wasmtime` (§15.17) ; troisième passe : étape `ecs-options` (`cell-key-128`, `full-photo`, §15.18) | `xtask/src/multiplayer_options.rs` | `xtask/src/commands/**`, `tools/check.sh`, `ci.yml`, la page de manuel | LT6 ; `commandes-L1`, `ecs-L10`, `frame-L9` (les lots qui écrivent le code des options) ; `scene-L7`, `reglages-L6`, `commandes-L6` (étapes `toml-1-0` et `scene-canonical`, §15.17) ; `ecs-L5` et `ecs-L10` (le test de l'étape `xarch-identity`, écrit à `ecs-L5`, complété à `ecs-L10`) | chaque combinaison compile et passe ses tests sur les trois systèmes ; `xarch-identity` donne les mêmes empreintes sur les trois architectures ; l'étape est dans `tools/check.sh --help` et dans la CI |

L'ordre suit les dépendances : LT1 et LT2 n'attendent aucun code de P1 hors L0 ; LT3
attend le registre de commandes ; LT5 celui des réglages ; LT6 l'exemple et l'outil `t3dd` ; LT7 le code des options du multijoueur.
Si `reglages.md` livre avant `commandes.md`, LT4 et LT5 ne s'échangent pas : LT5 déclare
ses commandes avec la macro de LT3.

## 15. Amendements

Les passes de P0 du 2026-11-17 ne sont pas des amendements : le design n'a jamais été
validé (DEC-013). L'amendement 1 ci-dessous n'est donc pas écrit sur un design validé : il
ne fait pas passer le statut à `AMENDÉ`, il fait passer le design à `SOUMIS`, et le
mainteneur le valide avec `core.md`, dont il est la condition (`core.md` §14, ligne LT).

### Amendement 1 — le lot d'outillage LT de P1 (2026-11-17)

**Pourquoi.** `core.md` §14 fait de LT **le seul lot qui écrit `xtask/**` et
`tools/check.sh`** ; les autres designs de P1 lui inscrivent des demandes. LT ne part
qu'après « un amendement validé de `docs/design/workspace.md` ». Cet amendement dit, pour
chaque demande, ce que l'outillage fait, où, par quelle commande (règle n°3), avec quels
réglages (règle n°4), comment il se teste, et ce qui reste ouvert (questions A1 à A9, §13).
Il ne contient pas de code. Il ne cite que des mesures déjà publiées ; aucun chiffre neuf.

**Les demandes reçues**, et où elles sont traitées :

| Demande | D'où | Ici |
|---------|------|-----|
| contrôles de `core.md` §3.6 dans `dev.crate_graph.check` : socle → module, `requires`, domaines, `public-deps`, script de build (DEC-094), hôtes, marques `only_in`, `default-only-in`, marques de features ; dépendance refusée vers `trillion3d-math` ; `glam`, `wide`, `ultraviolet` réservées à `t3dd_math` | `core.md` §3.6, §3.11.4, §14 | §15.2 |
| chaque entrée de `[workspace.dependencies]` citée par un design (le lint `unused_workspace_dependencies` est coupé) | lot `P1-toolchain-1-100`, `ETAT.md` | §15.2 |
| la clé `paths` de la configuration de Cargo ; `toolchain.linker` qui ignore `-C linker=` ; couleur des builds mesurés laissée à l'environnement | `P1-coeur.md`, « Reçu de P0 » | §15.2, §15.5 |
| features propres à une plateforme ; `--all-features` dans `tools/check.sh` et la CI | DEC-117, `core.md` §3.6, §14 | §15.3 |
| `dev.hardcoded.check`, étapes `hardcoded` (bloquante) et `settings-coverage` | `reglages.md` §3.15, §12, L5 ; DEC-108 (Q5) | §15.4 |
| `measure.sh` porté en Rust en `dev.build_time.run_series` ; `bench-runner` ; un seul jeu de statuts ; listes de variables de build mises en commun | DEC-100, `commandes.md` §3.14, `ETAT.md` | §15.5 |
| l'étape `bench` de `tools/check.sh` ; `[lints.cargo] unused_dependencies = "deny"` dans les manifestes des bancs | lot `P1-prep-maths`, lot `P1-toolchain-1-100` | §15.6 |
| `tools/check-conformite.sh` (hors « Licences ») et ses reports | `core.md` §14 ; lots `P1-conformity-script-fixes`, `P1-conformity-quoted-names` | §15.7 |
| commandes `dev.*`, `cargo xtask catalog`, `cargo xtask call`, étape `command-parity`, `dev.math_api.check`, `dev.math_usage.measure`, étape `project.module.*` sur `p1-simulation`, page de manuel | `commandes.md` §3.14, §13 ; `core.md` §3.6, §9, §12 | §15.8 |
| feature `instrumentation-on-demand` de `t3dd_profiling` | `core.md` §13 ; « Reçu de P0 » | §15.9 |
| Rust 1.100 ; reprise des chiffres de C-1 | DEC-118, DEC-092 | §15.10 |
| cache de build partagé entre arbres, à trancher avant P2 | §3.5, EX-11, « Reçu de P0 » | §15.11 |

#### 15.1 Ce qui change dans les choix de P0

| Choix de P0 | Devient | Pourquoi |
|-------------|---------|----------|
| `xtask` sans dépendance, JSON et ligne de commande écrits à la main (§3.4, §11) | `xtask` dépend de `t3dd_command` (et de sa macro), de `serde_json` (par lui), de `bench-runner` (LT2), du paquet de conformité `tools/conformity` (LT4, qui apporte `syn` et `toml_parser`), puis de `syn` en direct et de `t3dd_settings` (LT5) ; pile au §15.13. Le module `json.rs` et le lecteur de ligne de commande `cli.rs` disparaissent : une seule implantation du JSON dans le workspace, une seule lecture des arguments (celle des commandes) | `commandes.md` §3.14 (fournisseur externe déclaré avec la macro) ; DEC-100 (banc porté avec le registre) ; DEC-072 (ce qui est commun vit à un seul endroit). Le coût que P0 voulait éviter reste hors de C-1 : `xtask` n'est pas membre par défaut, `cargo build` ne le construit pas ; un build `--workspace` compile déjà `t3dd_command`, `serde_json` et `syn` pour le moteur |
| ligne de commande `cargo xtask build-time …`, `cargo xtask crate-graph` | `cargo xtask catalog`, `cargo xtask call <nom> --args '<json>'`, `cargo xtask help` ; pour une personne, `t3dd dev …` (fédération, `commandes.md` §3.14). Pendant LT1 et LT2, avant le registre, les anciennes formes restent ; LT3 les retire | `commandes.md` §3.14, §13 |
| statuts 0, 1, 2 pour `xtask` ; 0 à 5 pour `measure.sh` ; 0 à 4 pour `bench-runner` | un seul jeu : celui de `commandes.md` §3.12.1 (question A7) | « Un seul jeu de statuts de sortie au portage en Rust » (`ETAT.md`) |
| `bench/temps-de-build/measure.sh` en bash | `dev.build_time.run_series`, en Rust ; le script est retiré | DEC-100 |
| `tools/check-conformite.sh` en bash ; les quatre générateurs de `tools/` en bash | un paquet Rust sans dépendance au moteur, `tools/conformity/` (binaire, et `dev.conformity.check` par `xtask`) ; trois générateurs portés en commandes, le quatrième retiré (question A1) | §15.7 |
| `tools/check.sh` porte de la logique (projets de `bench/`, outil de mesure de bout en bout) | une liste d'étapes qui n'appellent que `cargo` et `cargo xtask call` (question A1) | DEC-100 ; une seule logique, en Rust, testée |
| `t3dd.build-time.v1` | `t3dd.build-time.v2` (§15.5) ; les résultats v1 publiés restent tels quels, jamais convertis | le sens de `toolchain.linker` change ; politique de version du §3.4 |

**Risque accepté.** `xtask` dépend du moteur : quand une crate du moteur ne compile pas,
les étapes qui passent par lui (`crate-graph`, `math-api`, `hardcoded`, et les autres
`cargo xtask call`) échouent avec l'erreur de compilation. Ce n'est pas un trou : l'étape
`clippy` échoue en même temps et dit pourquoi, et rien ne se fusionne sans toutes les
étapes. **La conformité n'en fait pas partie** : elle vit dans un paquet sans dépendance au
moteur et tourne sur un lot qui ne compile pas, et pendant une mesure par son binaire déjà
construit (§15.7).

#### 15.2 `dev.crate_graph.check` : les contrôles ajoutés

**Ce qui est fait, et où.** Le module `xtask/src/crate_graph.rs` (1 277 lignes) est scindé
en `xtask/src/crate_graph/` : la lecture (`cargo metadata --no-deps`, `Cargo.lock`, la
table `tools/crates.tsv`, la carte), un fichier par famille de contrôles, et le rapport.
Chaque violation garde un **identifiant stable** (`commandes.md` §3.14) et reçoit des
champs structurés (crate, dépendance, clé, fichier) : le report de P0 « des champs
structurés dans chaque violation » (§9) est tenu.

| Contrôle | Données lues | Refuse | Identifiant |
|----------|--------------|--------|-------------|
| socle → module | `kind` de `[package.metadata.t3dd]` et le graphe des dépendances normales | une crate `kind = "socle"` qui dépend d'une crate `kind = "module"` | `socle-depends-on-module` |
| `requires` | `[package.metadata.t3dd.module] requires`, dépendances Cargo | un `requires` absent des dépendances Cargo, ou qui nomme un module inconnu | `requires-not-a-dependency`, `requires-unknown-module` |
| domaines | `name` et `extra-domains` de chaque module ; domaines du socle (liste de `commandes.md`, lue dans le catalogue des domaines du socle quand il existe, à défaut un réglage, plus bas) | un domaine possédé deux fois | `domain-owned-twice` |
| `public-deps` (EX-2) | `public-deps` et dépendances Cargo | une dépendance publique déclarée qui n'est pas une dépendance | `public-dep-not-a-dependency` |
| script de build (DEC-094) | champ `build` de la cible `custom-build` dans `cargo metadata`, clé `build-script = "<design>#<section>"` | une de nos crates (membre) qui a un script de build sans la clé ; une clé dont le fichier ou la section n'existe pas (titre de section lu dans le fichier) | `build-script-unjustified`, `justification-not-found` |
| hôtes | `kind = "tool"`, `hosts` ; graphe résolu d'un jeu du workspace (`cargo metadata --locked` de `examples/p1-simulation`, **sans** `--no-deps` pour avoir le graphe résolu, `--filter-platform` par système ; il n'exécute aucun script de build, et `--locked` le fait échouer plutôt que de réécrire `Cargo.lock`) | une crate d'outil, ou un module d'hôte « éditeur » seulement, dans le graphe d'un jeu | `tool-in-game`, `editor-module-in-game` |
| marques `only_in` | marques de `p1-simulation` (clé de son manifeste, `core.md` §3.2), `requires` | un module `development` requis par un module `test` ou `all` ; un module `test` requis par un module `all` | `only-in-widens` |
| `default-only-in` | la clé | une valeur hors de `all`, `test`, `development` | `default-only-in-invalid` |
| marques de features (DEC-117) | `[package.metadata.t3dd.platform-features]` | §15.3 | §15.3 |
| dépendance refusée | dépendances de **tous** les membres, toutes sortes | toute dépendance vers une crate de la liste refusée (`trillion3d-math`), liste de règle écrite dans le code (§15.12) | `refused-dependency` |
| dépendance réservée | idem | `glam`, `wide`, `ultraviolet` ailleurs que dans `t3dd_math` (DEC-072), liste de règle écrite dans le code (§15.12) | `reserved-dependency` |
| entrée de `[workspace.dependencies]` citée | le `Cargo.toml` racine ; la section « 10. Stack et dépendances » de chaque design de `docs/design/` (première colonne de ses tables, nom entre accents graves) ; les tables de `docs/regles/04-stack-imposee.md` et leur colonne « Chantier » ; le statut de chaque design | une entrée citée par aucun design, ni par la table de la pile d'un chantier dont aucun design n'est `VALIDÉ` (question A5) | `workspace-dependency-uncited` |
| clé `paths` de Cargo | les fichiers de configuration que Cargo fusionne pour la racine, trouvés comme l'outil de mesure les trouve déjà (`cargo_configuration_files`, §3.4), plus `CARGO_HOME/config.toml` | une clé `paths` dans l'un d'eux | `cargo-paths-override` |

Ce que la nouvelle famille « citée par un design » ne fait pas : elle ne compare pas la
version de l'entrée à celle du design (la résolution de L0 le fait, `core.md` §14) ; elle
lit du texte de documentation, provisoire et en français (DEC-059) : le titre « 10. Stack
et dépendances » est une constante de l'outil, comme le titre de la carte (§3.3), et la
même règle vaut : si les designs sont traduits, la constante change dans le même commit, et
sinon le contrôle échoue bruyamment (aucun design lu).

Limite de la clé `paths` : une valeur passée par `--config` sur la ligne de commande d'un
build ne se voit pas ; elle ne vit pas dans le dépôt.

**Commande.** `dev.crate_graph.check` (`control` : lance `cargo metadata`). Étape
`crate-graph` de `tools/check.sh`, inchangée de nom.

**Réglages** (défaut et projet : aucune source de session, pour qu'une fusion ne passe pas
par une valeur tapée ; table complète au §15.12) : `dev.crate_graph.socle_domains` (la
liste de `commandes.md` §9.3, repli jusqu'à LT3, demande D4), `dev.crate_graph.game_workspaces`
(`["examples/p1-simulation"]`). Les dépendances refusées et réservées **ne sont pas** des
réglages : ce sont des règles du mainteneur, écrites dans le code, qu'il est seul à étendre
(`tools/conformity/src/maintainer_rules.rs`, §15.12).

**Tests.** Pour chaque identifiant, un workspace d'essai qui le déclenche et un voisin qui
passe (outillage d'essai existant, `xtask/src/test_support.rs`) ; le test sur le vrai
workspace (§3.3) passe. Pour la citation : un design d'essai qui cite, un qui ne cite pas,
une ligne de pile d'un chantier validé que plus rien ne cite.

#### 15.3 Les features propres à une plateforme (DEC-117)

**La marque.** Celle de `core.md` §3.6 :
`[package.metadata.t3dd.platform-features] <feature> = { platforms = ["macos"], design = "<design>#<section>" }`.
`platforms` prend ses valeurs dans `macos`, `linux`, `windows` (les trois systèmes de la
CI ; constante de structure, une valeur de plus serait une plateforme de plus pour tout le
projet).

**Le contrôle** (dans `dev.crate_graph.check`) refuse : une marque qui nomme une feature
que la crate n'a pas (`platform-feature-unknown`) ; une plateforme hors de la liste
(`platform-unknown`) ; un renvoi `design` dont le fichier ou la section manque
(`justification-not-found`) ; **une feature qui active une feature marquée sans être
marquée elle-même, sur les mêmes plateformes ou moins** (`platform-feature-leaks`) — sans
ce dernier, une feature « portable » tirerait une feature d'un seul système, et la règle
de DEC-117 se contournerait. **Amendement 4** : de même, une déclaration de dépendance
d'un membre qui allume une feature marquée d'un autre membre sans que sa condition de cible
la restreigne aux mêmes plateformes ou moins (`platform-dependency-leaks`) ; la condition se
lit prudemment : un `target_os` hors des systèmes de la CI n'en nomme aucun,
`target_vendor = "apple"` se lit macOS, `not(`, `all(` et toute autre clé valent tous les
systèmes.

**Ce que deviennent `--all-features`.** Une commande nouvelle,
`dev.features.list { platform }` (`control` : lance `cargo metadata`), rend la liste des
features du workspace permises sur un système : toutes, sauf celles marquées pour d'autres
systèmes, sous la forme que Cargo prend avec `--workspace`
(`--features <paquet>/<feature>,…`). Les étapes `clippy-all-features`,
`test-all-features` et `doc` de `tools/check.sh` passent cette liste au lieu de
`--all-features`, pour le système où elles tournent ; leurs noms ne changent pas (la CI
les appelle par leur nom). Tant qu'aucune feature n'est marquée — c'est le cas en P1,
`core.md` §10 —, la liste vaut `--all-features` sur les trois systèmes : rien ne change
dans ce qui est compilé. Une feature non marquée est donc construite et testée sur les trois
systèmes de la CI, comme DEC-117 le veut.

`deny.toml` garde `all-features = true` : les licences se contrôlent sur tout ce qui peut
entrer dans un build, quel que soit le système.

**Réglages.** Aucun : la marque est une donnée du manifeste, et la liste se calcule.

**Tests.** Workspace d'essai : une feature marquée `macos` absente de la liste `linux` et
présente dans la liste `macos` ; chaque refus ci-dessus ; sur le vrai workspace, la liste
égale `--all-features` (test qui échouera, volontairement, le jour où une feature sera
marquée : il nomme ce qu'il faut relire).

#### 15.4 Les valeurs en dur et la couverture des réglages

**`dev.hardcoded.check`** fait exactement ce que `reglages.md` §3.15 spécifie ; ce design
n'en change rien, il dit où et comment il tourne.

- **Où** : `xtask/src/hardcoded/` ; analyse par `syn` (options `full`, `visit`, version de
  `reglages.md` §10), fichier par fichier, en parallèle sur les cœurs de la machine
  (threads de la bibliothèque standard, hors de toute frame : l'outil n'est pas le moteur).
- **Ce qu'il lit** : les fichiers `.rs` sous `dev.hardcoded.paths` (défaut
  `crates/*/src`), hors `#[cfg(test)]` (module et élément) ; `tests/`, bancs et exemples
  sont hors du défaut.
- **Ce qu'il rend** : une enveloppe dont chaque refus porte le fichier, la ligne, la
  colonne, le littéral et la raison (identifiant stable : `literal-in-expression`,
  `literal-array-length`, `fixed-constant-without-kind`) ; le nombre de fichiers lus.
- **Bloquant dès son entrée** (DEC-108, Q5 ; lecture de l'architecte de `reglages.md` à
  confirmer, `ETAT.md`) : un refus fait sortir la commande en 1 et échouer l'étape
  `hardcoded`, que la CI lance. Aucune période d'avertissement.
- **Ce qui le lève** : une constante nommée et justifiée (`Fixed (<sorte>):`), ou la liste
  `dev.hardcoded.allowed_literals`. Ses sources et ses bornes sont celles de `reglages.md`
  §9 (projet, session ; 16 éléments ; `dev.hardcoded.paths` : 256), sans écart : l'étape
  `hardcoded` de `tools/check.sh` et la CI ne passent aucun argument, elles lisent donc la
  valeur du projet, versionnée et relue ; une valeur de session ne sert qu'à un essai à la
  main.
- **Tests** : les échantillons positifs et négatifs que fournit `reglages.md` (§14, L5),
  versionnés sous `xtask/tests/hardcoded/` ; un fichier qui ne s'analyse pas fait échouer
  (jamais « rien trouvé » sur un fichier illisible) ; le taux de fausses alertes sur le
  code de P1 est publié au rapport de P1 (`[à mesurer]` de `reglages.md`).

**La couverture des réglages : `dev.settings_coverage.check`** (`persist`, LT5,
`xtask/src/settings_coverage.rs`). L'étape `settings-coverage` de `tools/check.sh` n'est
qu'un appel de cette commande, sans logique (question A1). La commande :

1. lance le test `settings_coverage` que `reglages.md` écrit (son L4) sur sa seule cible,
   avec `--ignored` : il est marqué `#[ignore = "run by the settings-coverage step"]` pour ne
   pas tourner deux fois avec l'étape `test` (demande D1, §15.16) ;
2. lance `setting.coverage.check` par l'outil `t3dd` (`cargo run --locked` sur son paquet)
   sur `p1-simulation` sans fenêtre ;
3. écrit le rapport daté dans `dev.settings_coverage.report_dir` (par défaut
   `bench/resultats/brut/settings-coverage/<date>/`, ignoré par git), par `replace_file`,
   pour que le rapport de chantier le recopie ; refuse un rapport qui existe déjà ;
4. rend le verdict du test, le rapport et son chemin ; sort en 1 si la couverture est sous
   100 % (C-9) ou si le test échoue. Événement `dev.settings_coverage.step_done` après
   chaque point.

**Réglages de l'outillage au registre.** À LT5, les options de `xtask` deviennent des
réglages déclarés avec la macro de `reglages.md`, domaine `dev`, portée `global`, résolus
par `t3dd_settings` avec le dépôt du moteur comme projet (`settings/project.toml` à la
racine, `reglages.md` §9) ; les arguments d'une commande sont la source « session ». Avant
LT5, ce sont des arguments avec leur défaut, comme en P0.

#### 15.5 La commande du banc en Rust : `dev.build_time.run_series`

**Ce qui est fait.** La logique de `bench/temps-de-build/measure.sh` (352 lignes) passe en
Rust ; le script est retiré au même commit que la fiche du banc change sa commande.

**S'appuyer sur `bench-runner` ou l'absorber : il devient l'endroit unique** (question A4).

- `bench/shared` (`bench-runner`) fait déjà, en Rust, presque tout ce que fait le script :
  verrou de la machine, refus (compilateur, Cargo, autre banc, arbre modifié), attente
  d'une machine calme, conditions avant et après, masquage du dossier personnel et du nom
  d'utilisateur, un seul JSON jamais écrasé. Le réécrire dans `xtask` en ferait deux.
- Il **entre dans le workspace**, membre hors couches comme `xtask` (sa table
  `[workspace]` et son `Cargo.lock` partent ; ses lints deviennent `workspace = true` ; sa
  version de `serde_json` devient celle du workspace). Il n'est pas membre par défaut :
  `cargo build`, donc C-1, ne le construit pas. Les projets de `bench/`, hors du workspace,
  gardent leur dépendance par chemin (`../shared`) : Cargo résout les champs hérités d'un
  paquet pris par chemin dans son propre workspace `[à vérifier sur la machine au début de
  LT2 : un projet de banc construit avec `--locked` après le changement]`.
- Il expose, en plus de `main(&mut dyn Bench)`, ses pièces comme fonctions : prendre et
  rendre les verrous, faire les refus, attendre le calme, relever les conditions, masquer.
  `xtask` s'en sert sans passer par `Bench`, parce que la série chronomètre elle-même ses
  builds (`dev.build_time.measure`) au lieu de lancer un programme.
- Il s'exclut lui-même des refus : le processus qui lance la série (et ses parents,
  `cargo` compris) n'est jamais « un autre banc » ni « un compilateur qui tourne » — c'est
  déjà sa règle pour ses lanceurs.
- Le dossier verrou de `measure.sh` (`/tmp/t3dd-build-time-bench.lock`), que
  `bench-runner` tient pour exclure le script, n'a plus de raison d'être une fois le script
  retiré : LT2 le retire, et seul reste le verrou par fichier du système.
- **Qui écrit dans `bench/shared` et dans les tests de listes des bancs.** Jusqu'à la
  fusion de LT2, seuls les lots de bancs préparatoires y écrivent. **LT2 attend la fusion
  des lots de bancs préparatoires qui étaient en cours à la validation** (DEC-223 ; décision
  de l'agent qui conduit le chantier, 2026-11-19, qui remplace « tous les lots de bancs
  préparatoires de P1 ») : `prep-pistes` et `prep-commandes-recherche`, tous deux fusionnés
  dans `develop` le 2026-11-19 (`002c127`, `cd6f691`). Cette attente est donc tenue : LT2 ne
  dépend plus d'aucun banc, seulement de LT1 et de `core-L0` (§14). À partir de LT2, **LT est
  le seul propriétaire** de `bench/shared` et des tests de listes : un banc préparatoire écrit
  après LT2 (ceux de `docs/plan/P1-lots.md` §1.8 qui attendaient la validation) prend
  `bench-runner` comme membre du workspace, et, comme un lot de banc de P1 (`core-L9`,
  `commandes-L9`…), demande à LT ce qu'il lui faut y changer, comme les designs demandent à LT
  ce qu'ils veulent dans `xtask/**`.
- **Sa place face aux contrôles du graphe.** Son manifeste porte
  `[package.metadata.t3dd]` avec `chantier = "P1"`, `design = "docs/design/workspace.md"`,
  `kind = "tool"` et **aucune couche**, comme `xtask` et les exemples : il vit hors de
  `crates/`, il n'est donc pas dans `tools/crates.tsv` ni dans la carte, et `crate-graph`
  le traite comme ce qui vit hors de `crates/` (§3.3) : il peut dépendre du moteur, le moteur
  ne dépend jamais de lui (il n'en dépend d'ailleurs pas : `serde_json` seul). La porte de
  validation ne s'applique qu'à `crates/` : son code n'attend aucun design de plus que
  celui-ci.

**Les listes de variables de build, mises en commun.** Les variables qui changent ou
situent un build (`xtask/src/provenance.rs`), celles qui redirigeraient git et la
ponctuation qu'un shell prend telle quelle (`xtask/src/process.rs`) vivent une seule fois,
dans `bench-runner`, en constantes publiques documentées. `xtask` et chaque banc les
prennent de là. Les tests qui comparaient des copies au texte de `xtask`
(`the_lists_shared_with_xtask_are_the_same`, `the_variable_lists_follow_xtask` dans
`prep-maths`, et leurs pareils dans les autres projets de `bench/`) sont retirés avec les
copies. Ce qu'un banc écartait volontairement (`LEFT_OUT_OF_XTASK`) devient une liste à
part, nommée, avec sa raison, dans `bench-runner`. LT2 touche donc, dans **chaque projet de
`bench/`** qui recopie ces listes (`prep-maths`, `prep-scene-formats`, et ceux fusionnés
d'ici là), ses sources (les copies, `LEFT_OUT_OF_XTASK`, le test) et son `Cargo.lock`
(`bench-runner` change de version de `serde_json` et perd son workspace propre) ; rien
d'autre dans ces projets (§14 ; demande D5).

**La série.** `dev.build_time.run_series` (`persist` : écrit les fichiers du banc par
`replace_file`, `commandes.md` §3.4.1) prend : un nom de série, la mesure (`cold`,
`incremental`, `no-change`, `fresh-tree`, ce dernier au §15.11), les arguments de
`dev.build_time.measure` (essais, profil, crate modifiée, dépendants permis, arguments de
Cargo) et un dossier de résultats. Dans l'ordre :

1. lit ses arguments et ses réglages ; refuse (2) ce qu'il ne comprend pas, avant tout
   verrou ;
2. refuse (3) un fichier de la série qui existe déjà, et un dossier de résultats que git
   verrait (ni ignoré ni hors du dépôt) : la mesure copie l'arbre tel que git le voit
   (§3.4), un résultat non ignoré serait copié dans la mesure suivante. Par défaut :
   `bench/resultats/brut/temps-de-build/<date>/`, ignoré ; un résultat publié y est pris et
   versé dans `bench/resultats/P1/` par un commit ;
3. prend les verrous et fait les refus de `bench-runner` (dont l'arbre modifié) ;
4. attend une machine calme (pas de pause de refroidissement : aucun build ne précède
   l'attente, le build d'amorçage est dans la mesure) puis refait les refus ;
5. relève les conditions, lance `dev.build_time.measure` dans le même processus, relève les
   conditions ;
6. relit le commit, l'arbre et les programmes ; un écart range le résultat en échec
   (règle de `bench-runner`) ;
7. écrit **un** fichier : l'enveloppe de résultat de `bench-runner`, qui reçoit un champ
   `format` (`t3dd.bench-run.v1`) et porte, dans son résultat, le document
   `t3dd.build-time.v2` de la mesure ; plus le journal de la mesure, masqué. Le relevé
   `<nom>.conditions.txt` disparaît : les conditions sont dans l'enveloppe, en JSON
   (report PIL-6 de P0).

Le masquage du dossier de résultats (le script l'écrivait `<results folder>`) n'a plus
d'objet : le dossier est sous la racine du dépôt et s'écrit relatif à elle, comme dans
`bench-runner`.

**Un seul jeu de statuts de sortie** (question A7), celui de `commandes.md` §3.12.1, pour
`xtask`, `bench-runner` et la série : 0 fait ; 1 échec (dont la mesure qui échoue et un
résultat rangé en échec) ; 2 ligne de commande ou réglage incompris, ou un chemin
(dossier personnel, nom d'utilisateur) qui ne se masque pas (non UTF-8, retour à la ligne) ;
3 refusé (verrou, compilateur, arbre, fichier existant, dossier vu par git, **charge
illisible**) : code général `unavailable` de `commandes.md`, avec la raison dans
`details.reason` (`load_unreadable`…, liste au §15.12) — aucun code n'est inscrit dans
`commandes.md` ; 4 et 5 réservés aux sens de `commandes.md` et jamais pris par
l'outillage. Une interruption par signal ne rend aucun statut de l'outil (§15.12). Le statut 5 de `measure.sh` (masquage qui échoue en cours de route)
n'existe plus : le masquage d'une chaîne en Rust ne peut pas échouer à mi-fichier, et
l'impossible se refuse au point 1. Le commentaire du statut 5 du script, reporté par la
conformité, part avec lui.

**Le format `t3dd.build-time.v2`.** Les champs de v1 (§3.4), plus deux changements qui
répondent au « Reçu de P0 » :

| Champ | v1 | v2 |
|-------|----|----|
| `toolchain.linker` | première ligne de version de l'éditeur de liens du système | celle de l'éditeur de liens **effectif** : `-C linker=` trouvé dans les options du compilateur que Cargo recevra (fichiers de configuration, `--config`, `RUSTFLAGS`, `CARGO_ENCODED_RUSTFLAGS`), ou `target.<cible>.linker`, ou `CARGO_TARGET_<CIBLE>_LINKER` ; à défaut, celui du système ; plus `toolchain.linker_source`, qui dit d'où il vient |
| couleur | laissée à l'environnement | `parameters.cargo_color` : la couleur passée au build chronométré (`--color`), réglage `dev.build_time.cargo_color`, défaut `never` (ce que voit un build sans terminal ; et la CI, qui pose `CARGO_TERM_COLOR=always`, ne change plus ce qui est chronométré) |
| mesure | `cold`, `incremental`, `no-change` | plus `fresh-tree` (§15.11), et `parameters.seed` |

Les six séries publiées de P0 restent en v1 ; un lecteur vérifie la version (§3.4).

**Commande et étapes.** `dev.build_time.measure` (P0, devenue commande) et
`dev.build_time.run_series`. L'étape `build-time-tool` de `tools/check.sh` lance trois
`cargo xtask call dev.build_time.measure` d'un essai (« pas une mesure »), comme en P0.

**Réglages** : ceux de `bench-runner` (§15.12), sous le domaine `dev.bench`, avec les
défauts et les raisons de sa fiche (la règle de la charge permise, §15.12, qui donne 400 % sur la
machine de mesure du moment ; 600 s, 10 s, pause de refroidissement 60 s —
lue par les bancs, pas par la série —, `rustc,cargo,clippy-driver`, 7, pression thermique
0) ; `dev.build_time.cargo_color` ; `dev.build_time.results_dir` ;
`dev.build_time.trial_timeout_seconds` (défaut 0, aucun délai : un build tué ne donne aucun
chiffre, et la CI a ses propres délais de job ; report de P0, §9). Pour les bancs hors du
workspace, `bench-runner` garde ses variables `T3DD_BENCH_*` comme moyen de les poser : ce
sont les mêmes réglages, mêmes noms de fond et mêmes défauts, lus par son `main` ; la série
les reçoit du registre.

**Tests.** Les tests de `bench-runner` passent dans le workspace ; une série d'essai de bout
en bout sur un workspace d'essai, avec un faux `cargo` qui enregistre ce qu'il reçoit
(statut, fichiers, journal, commande reçue) : la méthode de comparaison de P0 (§13,
« Des séries publiées sorties d'une version du banc retouchée depuis »), **versionnée**
cette fois (`xtask/tests/series/`) ; chaque statut de sortie provoqué une fois ; la
résolution de l'éditeur de liens sur chaque source ; une série qui trouve un dossier de
résultats vu par git est refusée sans rien écrire.

**Écart déclaré à DEC-100 : le banc est porté avant le registre.** DEC-100 porte la logique
du banc dans `cargo xtask` « avec le registre de commandes et de réglages ». LT2 la porte
avant (LT3 pour les commandes, LT5 pour les réglages) : entre LT2 et LT3, la série se lance
par une sous-commande de `cargo xtask` (`build-time series`) et ses réglages sont des
arguments avec leur défaut. Raison : LT2 n'attend aucun code de P1, et la reprise de C-1
(§15.10) en a besoin tôt ; ce qui change à LT3 et LT5 n'est que la forme d'appel (la même
fonction, déclarée par la macro). Coût : une ligne de commande de transition, retirée par LT3.

**Ce qui reste ouvert** : rien qui demande le mainteneur au-delà d'A4 et A7. Les chiffres de
C-1 se refont avec cette commande (§15.10).

#### 15.6 L'étape `bench` et les manifestes des bancs

**L'étape `bench`**, écrite en avance par le lot `prep-maths`, passe en Rust :
`dev.bench.check` (`control`), dans `xtask/src/bench_projects.rs`. Même comportement que la
fonction `bench_projects` de `tools/check.sh` (format, lints `--no-deps --all-targets`
avertissements refusés, tests, licences avec le `deny.toml` de la racine), mêmes
conditions : lancée seulement quand on la nomme, jamais par la CI ; un projet sans le lien
local vers la bibliothèque de maths de Trillion3D est rendu « non vérifié », ne compte pas
comme vérifié et ne fait pas échouer ; toute autre lecture des dépendances qui échoue fait
échouer. Ce qui change : la réponse est une enveloppe (projets vérifiés, non vérifiés,
échoués, avec la raison) ; `bench/shared`, devenu membre du workspace, n'y est plus vérifié
à part ; la liste des exclusions de licence (`trillion3d-math`) est une liste de règle
écrite dans le code, que seul le mainteneur étend (§15.12).

**`[lints.cargo] unused_dependencies = "deny"` dans les manifestes des bancs.** Un projet
de `bench/` est hors du workspace et n'hérite pas de ses lints. `dev.bench.check` lit chaque
manifeste (`toml_parser` dès LT4 ; avant, la lecture de manifeste de l'outil) et refuse un
projet dont la table `[lints.cargo]` ne porte pas `unused_dependencies = "deny"`
(`bench-lint-missing`), ou dont `[lints.rust]` et `[lints.clippy]` sont moins stricts que
`[workspace.lints]` de la racine, lint par lint (`bench-lint-weaker`). Le lint lui-même ne
s'exerce que quand Cargo compile toutes les cibles hors tests (§13, journal du 2026-11-17) :
l'étape le fait, par `clippy --all-targets`.

**Tests** : un projet d'essai par refus ; un projet sans lien « non vérifié » ; un projet à
dépendances illisibles qui échoue.

#### 15.7 Le contrôle de conformité : porté en Rust, avec tous ses reports

**Il se porte** (question A1), dans **un paquet à lui, sans dépendance au moteur** :
`tools/conformity/` (paquet `conformity-check`, membre du workspace hors couches, comme
`xtask` et `bench-runner` ; pas membre par défaut), une bibliothèque et un binaire. Ses seules
dépendances sont tierces : `syn`, `toml_parser`, `serde_json` (§15.13). Il ne dépend ni de
`t3dd_command`, ni de `t3dd_settings`, ni d'aucune crate de `crates/`. `xtask` le lie et
l'expose au registre sous `dev.conformity.check` (`observe` : il ne lit que des fichiers et
`git ls-files`) ; l'étape `conformity` de `tools/check.sh` lance **son binaire**, pas
`xtask`. Pourquoi ce paquet à part (écart n°5 de la conformité) :

- **un lot qui ne compile pas** : la conformité ne dépend pas du moteur, elle se compile et
  tourne quand une crate du lot est cassée, comme le script aujourd'hui ;
- **pendant une mesure** : aucun compilateur ne doit tourner (`bench/README.md`,
  `dev.bench.compilers`). Le binaire, construit une fois hors mesure
  (`cargo build -p conformity-check`), **se lance directement** depuis le dossier de build
  (`target/debug/conformity-check`), sans Cargo : c'est ainsi qu'un architecte ou un
  relecteur contrôle un document pendant qu'une mesure tourne. Il ne figure pas dans
  `dev.bench.compilers` et ne fait refuser aucun banc. S'il n'est pas construit, ou plus
  vieux que ses sources (il compare l'empreinte de ses sources, gravée à la compilation, à
  celle des fichiers présents, et le dit), il refuse de rendre un verdict et donne la
  commande qui le reconstruit, à lancer hors mesure ;
- **Windows** : il tourne sans Git Bash. `tools/check.sh`, lui, reste en bash (question A1)
  et demande Git Bash sous Windows, comme aujourd'hui en CI.

Pourquoi le porter :

- **DEC-100** n'admet le bash que jusqu'au portage du banc, que LT fait ;
- **les reports sont des problèmes d'analyse**, que des motifs sur des lignes tiennent mal :
  un nom de clé entre guillemets, un en-tête dans un texte sur plusieurs lignes, une marque
  d'ordre des octets, un `#[expect]` dont la raison est sur une autre ligne. Avec
  `toml_parser` (le même analyseur que `scene.md` et `reglages.md`, qui rend clés, valeurs
  et commentaires avec leur empan) et `syn` (déjà pris pour les valeurs en dur), chacun
  devient exact ;
- **sa réponse devient une enveloppe** par `xtask` (écart PIL-6 de P0) ; le binaire seul
  écrit du texte, et du JSON avec `--json` ;
- il garde ce qui fait sa valeur : il ne compile rien du dépôt, il lit tout le dépôt.

Ce qui ne change pas : ses sections 1 à 7 et leur sens (provenance, langages,
documentation, structure, porte de validation, vocabulaire, code propre), la liste figée des
crates dispensées de la porte (que seul le mainteneur étend), le refus d'un design `AMENDÉ`
(DEC-087). **La section 8, « Licences », n'est pas portée** (question A2, tranchée en (a) par
DEC-224) : l'étape `deny` la fait déjà.

**Le seul code qui nomme le moteur étudié** (DEC-119, point 1) : les motifs de recherche du
vocabulaire vivent dans **un** fichier, `tools/conformity/src/vocabulary_patterns.rs`, seul
exempté du contrôle de vocabulaire, par son chemin exact ; ses messages et les commentaires
qui expliquent un motif y restent. Il **exporte** ses motifs (fonction publique), pour que
les tests fabriquent leurs cas sans les écrire (plus bas). Aucun autre fichier du dépôt n'est
exempté, tests compris.

**Les listes de règles** (scripts admis, extensions refusées, mots admis malgré le
vocabulaire, crates dispensées de la porte, dépendances refusées et réservées, exclusions de
licence des bancs) vivent dans `tools/conformity/src/maintainer_rules.rs`, écrites dans le
code, et **seul le mainteneur les étend ou les réduit** (§15.12, écart n°3) : ce ne sont pas
des réglages, pour qu'aucun agent ne puisse affaiblir une règle par un fichier de
réglages. `xtask` lit les dépendances refusées et réservées de là (§15.2).

**Les générateurs en bash** (écart n°4). Quatre scripts suivis par git, hors des trois que
DEC-100 nomme, seraient refusés par le contrôle des langages étendu :

| Script | Rôle | Devient (question A1) |
|--------|------|-----------------------|
| `tools/gen-carte-crates.sh` | écrit `docs/architecture/crates.md` depuis `tools/crates.tsv` | porté : `dev.crate_map.generate` (`persist`), dans `tools/conformity/` (il ne lit que la table) ; le titre `### Couche N` qu'il écrit et que `crate-graph` lit devient **une seule constante**, partagée : le risque du §3.3 (deux constantes à changer dans le même commit) disparaît |
| `tools/gen-index-specs.sh` | écrit `docs/specs/README.md` et `docs/specs/core.md` depuis les specs | porté : `dev.spec_index.generate` (`persist`), même paquet ; le texte des deux fichiers produits vit dans le code, comme aujourd'hui dans le script |
| `tools/gen-squelette.sh` | crée les crates de la table qui n'existent pas, sans toucher aux autres | porté : `dev.crate_skeleton.create` (`persist`, dans `xtask`) ; `docs/plan/plan-action.md` le cite, l'agent qui conduit le raccorde |
| `tools/normaliser-etudes.sh` | remet en forme l'en-tête des études (chemins locaux, renvois, note DEC-057) | retiré : ses trois corrections deviennent trois refus du contrôle (chemins locaux, section 3 ; renvoi et note manquants, section 4 étendue aux études de `docs/references/`) ; l'auteur d'une étude corrige à la main ce que le contrôle lui nomme |

Les fichiers produits doivent être identiques à ceux des scripts au moment du portage
(test : génération dans un dossier temporaire, comparaison octet pour octet), puis les
scripts sont retirés. Ces quatre fichiers n'ont pas de propriétaire dans `core.md` §14 :
demande D5.

**Les reports, un par un** (`ETAT.md`, lots `P1-conformity-script-fixes`,
`P1-conformity-quoted-names`, `P1-prep-*`, `P1-toolchain-1-100`) :

| Report | Ce que fait le contrôle en Rust |
|--------|---------------------------------|
| un `Cargo.toml` ou un `.cargo/config` dont le nom ne diffère que par la casse | les noms de fichiers de manifeste et de configuration sont comparés sans la casse |
| les variantes d'un nom refusé relevées par le lot (pluriel, suffixe collé, `_` puis une abréviation) | le vocabulaire compare des mots : un identifiant est découpé (casse, `_`, `-`, chiffres) ; un mot est refusé s'il **commence par** une racine refusée, quelle que soit la suite (pluriel, suffixe), et une suite de mots l'est si leur concaténation commence par une racine refusée ; les racines sont dans `vocabulary_patterns.rs`. Ce qui est refusé ainsi à tort se lève par la liste « mots admis », que seul le mainteneur étend. Un cas par variante relevée dans `ETAT.md` est fabriqué par le test (plus bas) |
| `include!` et `#[path]` vers un fichier non `.rs` | `syn` trouve `include!`, `include_str!`, `include_bytes!` et `#[path = …]` ; un `include!` ou un `#[path]` qui vise un fichier non `.rs` est refusé ; le fichier visé par un `include!` est contrôlé comme du code |
| les liens symboliques non lus | un lien symbolique suivi par git (`git ls-files -s`, mode 120000) est refusé ; un lien non suivi (celui que la commande de `prep-maths` crée) n'est ni lu ni refusé, comme aujourd'hui |
| le nom d'une crate (`name = "…"`, `tools/crates.tsv`) jamais passé au contrôle des noms | les noms de paquet des manifestes et la première colonne de la table passent au vocabulaire |
| les étapes de shader `mesh` et `task` | un fichier `.mesh` ou `.task` est refusé seulement si sa première ligne utile est une directive de version de langage de shader. **Limite** : une étape de shader écrite sans cette directive passe (le langage l'exige pour une étape compilée seule, mais un fichier inclus par un autre peut s'en passer) ; un fichier de données qui commencerait par une telle directive serait refusé à tort |
| la liste des langages généraux (`py`, `js`…) ; étendre aux langages de script courants, ou renommer le contrôle | la liste s'étend aux langages de script courants (Python, JavaScript et TypeScript sous leurs extensions, Ruby, Perl, Lua, PHP, PowerShell, fichiers de commandes Windows, shell) ; les scripts admis (`tools/check.sh` seul après LT, question A1) sont nommés dans les listes de règles ; le contrôle garde son nom, « Langages » |
| le contrôle des chemins locaux (non fait : il se déclencherait sur des données d'essai de `xtask`) | refuse dans tout fichier suivi un chemin sous le dossier personnel d'un utilisateur, sous macOS, Linux ou Windows (les trois formes du motif que le script a déjà dans sa section 3) ; **aucune liste de fichiers admis** : les tests de `xtask` et de `bench-runner` qui ont besoin d'un tel chemin le fabriquent à l'exécution (assemblé de morceaux, ou lu dans l'environnement), sans l'écrire dans un fichier suivi ; LT4 réécrit ceux d'aujourd'hui |
| le nom de composant refusé relevé dans `core.md` | ajouté aux motifs (il n'est pas recopié ici) |
| refuser un `#[expect(…)]` sans `reason` | `syn` lit chaque `#[allow]`, `#[expect]` (et leurs formes `cfg_attr`) et refuse celui sans `reason = "…"`, dans tout le Rust du dépôt, bancs compris ; le lint `clippy::allow_attributes_without_reason`, déjà refusé dans le workspace, reste la première barrière `[à vérifier : s'il couvre `expect` en 1.100 ; sa documentation ne le dit pas]` |
| accepter `lints = { workspace = true }` et `lints.workspace = true` à la racine d'un manifeste | lu par `toml_parser` : toutes les formes TOML d'une même clé sont la même clé |
| un workspace déclaré seulement par `[workspace.lints]` ou par une clé `workspace…` à la racine | une table `workspace` sous toute forme fait d'un manifeste une racine de workspace |
| un en-tête écrit dans un texte sur plusieurs lignes | ce qui est dans un texte n'est pas un en-tête : l'analyseur le sait |
| une marque d'ordre des octets en tête de manifeste | lue et signalée (`bom-in-manifest`) : Cargo la tolère, nos contrôles ne doivent pas en dépendre |
| le suffixe `_unchecked` sur une fonction sûre d'une bibliothèque, **tranché** (A6 (a), DEC-224) | refusé seulement sur une fonction **définie chez nous** ; l'appel d'une fonction tierce admis (un appel `unsafe` reste refusé par `unsafe_code = "forbid"`) |
| `&'static mut` pris pour un `static mut`, **tranché** (A6 (a), DEC-224) | `syn` distingue l'élément `static mut` (refusé) du type `&'static mut` (admis, le compilateur en tient la sûreté) ; l'alias de `prep-ecs` peut partir |
| `[lints.cargo] unused_dependencies = "deny"` dans les bancs | §15.6 |

**Preuve qu'il ne laisse rien passer de ce que le script refusait.** Avant de retirer le
script, LT4 écrit un **corpus de cas**, reconstruit depuis les cas rejoués par les lots du
script (88, puis 204, puis ceux du lot des noms entre guillemets : leurs scripts n'étaient
pas versionnés), plus un cas par report. **Aucun cas n'écrit un nom refusé dans un fichier
suivi** (DEC-119, écart n°2) : le corpus versionné (`tools/conformity/tests/`) ne contient
que des **gabarits** de cas, où la place d'un nom refusé est marquée par un repère neutre
(l'indice d'un motif) ; le test **fabrique** chaque cas à l'exécution, dans un dossier
temporaire hors du dépôt, en y mettant le motif que `vocabulary_patterns.rs` exporte, puis
lance le script et l'outil sur ce dossier. Les cas sans nom refusé (TOML, attributs, liens,
langages) sont versionnés tels quels. Les verdicts doivent être égaux, à la liste près des
changements voulus (chaque report ci-dessus), écrite dans le test. Le script est retiré au
commit qui fait passer l'étape `conformity` à l'outil ; ce test de comparaison part avec lui,
et les cas restent comme tests de l'outil seul.

**Tests** : le corpus ; chaque section sur un dépôt d'essai fabriqué de la même façon ; le vrai
dépôt passe ; le binaire refuse de conclure quand ses sources ont changé depuis sa
compilation.

**Ce qui reste ouvert** : rien. A1 (dont les quatre générateurs), A2 et A6 sont tranchées par
DEC-224, toutes trois en (a) (§15.20).

#### 15.8 Les commandes `dev.*`, `catalog`, `call`, et les étapes de `tools/check.sh`

**La fédération** (`commandes.md` §3.14). `xtask` déclare ses commandes avec la macro de
`t3dd_command`, dans le domaine `dev` ; `cargo xtask catalog` écrit le catalogue
`t3dd.catalog.v1` sur la sortie standard ; `cargo xtask call <nom> --args '<json>'` exécute
et écrit l'enveloppe ; l'outil `t3dd` les fédère (son L7, `dev_federation.rs`). `xtask` ne
prend ni `tokio`, ni `rmcp`, ni `clap`. La progression d'une commande longue devient des
événements déclarés (`dev.build_time.trial_done`, `dev.bench.waiting`), rendus en lignes
sur la sortie d'erreur par `cargo xtask call` (report PIL-12 de P0).

**Les commandes**, déclarées dans `xtask/src/commands/` (classes selon `commandes.md` §3.4 :
ce qui lance `cargo` est `control`, ce qui écrit un fichier gardé est `persist`) — table
complète au §15.12 : `dev.crate_graph.check`, `dev.features.list`,
`dev.build_time.measure`, `dev.build_time.run_series`, `dev.bench.check`, `dev.check.run`,
`dev.conformity.check`, `dev.hardcoded.check`, `dev.settings_coverage.check`,
`dev.module_presence.check`, `dev.math_api.check`, `dev.math_usage.measure`,
`dev.crate_map.generate`, `dev.spec_index.generate`, `dev.crate_skeleton.create`.
**Chaque étape de `tools/check.sh` qui n'est pas une commande `cargo` directe est l'appel
d'une de ces commandes** (règle n°3, question A1) : le script n'a pas de logique à lui.

- **`dev.check.run { steps }`** lance `tools/check.sh <étapes>` et rend une enveloppe par
  étape (nom, statut, durée, fin du journal) ; `tools/check.sh` reste la seule liste des
  étapes (question A1).
- **`dev.math_api.check`** (`observe`) : `syn` lit le source de `t3dd_math` et refuse toute
  signature publique (fonction, champ public, type d'un élément public, réexport) qui nomme
  `glam::`, `wide::` ou `ultraviolet::` ; étape `math-api`, par défaut. Limite écrite par
  `core.md` §3.11.4 : c'est une lecture du texte (un alias de type local qui cache le chemin
  est suivi dans le fichier, pas au-delà).
- **`dev.math_usage.measure`** (`observe`) : par crate du moteur, les éléments de
  `t3dd_math` qu'elle nomme ; les éléments publics de `t3dd_math` que personne ne nomme
  (`core.md` §3.11.4 et §9, commit `e1420d9`). Pas d'étape : un relevé pour le rapport, sans seuil.

**Les étapes de `tools/check.sh` après LT** (chaque étape demandée présente dans `--help` et
dans la CI, critère de `core.md` §14) :

| Étape | Défaut ou nommée | Ce qu'elle lance | Job de la CI |
|-------|:---:|------------------|--------------|
| `fmt`, `clippy`, `test`, `release` | défaut | inchangées | inchangés |
| `clippy-all-features`, `test-all-features`, `doc` | défaut | la liste de `dev.features.list` pour ce système (§15.3) | lints, tests, documentation (trois systèmes) |
| `conformity` | défaut | le binaire `conformity-check` (`cargo run -p conformity-check`), le même code que `dev.conformity.check` (§15.7) | conformité, licences et graphe |
| `deny` | défaut | inchangée | idem |
| `crate-graph` | défaut | `dev.crate_graph.check` | idem |
| `math-api` | défaut | `dev.math_api.check` | idem |
| `hardcoded` | défaut | `dev.hardcoded.check` | idem |
| `command-parity` | défaut | `cargo test` des tests de parité de `commandes.md` §12 (`parity_*`, `parity_terminal_to_catalog`, `dev_federation`) avec `--ignored`, sur leurs seules cibles : une commande `cargo` directe, sans logique ; les tests sont marqués `#[ignore = "run by the command-parity step"]` (demande D2) pour ne pas tourner deux fois avec l'étape `test` | lints, tests, documentation (trois systèmes : les modules présents dépendent du système) |
| `settings-coverage` | défaut | `dev.settings_coverage.check` (§15.4) | idem |
| `module-presence` | défaut | `dev.module_presence.check` (plus bas) | un job à lui, trois systèmes |
| `profiling-full` | défaut | `cargo clippy` et `cargo test` de `t3dd_profiling` et de `p0-profilage` avec `--features p0-profilage/instrumentation`, qui allume aussi `t3dd_profiling/instrumentation` (§15.9, amendement 3) | lints, tests, documentation (trois systèmes) |
| `advisories`, `build-time-tool` | nommée | inchangées (la seconde par `dev.build_time.measure`) | inchangés |
| `bench` | nommée, jamais en CI | `dev.bench.check` | — |

**`dev.module_presence.check`** (`control` : lance `cargo` et l'outil `t3dd` ;
`xtask/src/module_presence.rs`, LT6 ; arguments, résultat et événement au §15.12) ;
l'étape `module-presence` n'est que son appel. Sur `game` (défaut
`examples/p1-simulation`), elle lance `t3dd project.module.check`, puis construit l'exemple dans
les trois sorties (développement : `t3dd-development` ; « test » : `t3dd-test` ;
« production » : aucune des deux) et une quatrième fois **sans un module**, et passe chaque
binaire à `t3dd project.module.check_presence` (`core.md` §3.6, §12). Elle échoue si un cas
du §12 de `core.md` échoue, et sur un binaire à marque fausse construit exprès (test). Le
module retiré : réglage `dev.module_presence.left_out_module`, défaut `auto` = le dernier,
dans l'ordre du tri, des modules présents qu'aucun autre ne requiert. Les profils :
`dev.module_presence.profiles`, défaut `["dev"]` ; la CI passe `["dev", "release"]`
(question A9). Le contrôle second par la table des symboles (`core.md` §12) est un relevé du
rapport de P1, pas un contrôle de l'étape. L'outil `t3dd` se lance par `cargo run --locked`
sur son paquet ; la commande ne suppose aucun `t3dd` installé. Elle sort en 1 au premier
cas refusé, mais finit les autres builds pour tout dire ; l'événement
`dev.module_presence.build_done` suit chaque build.

**La page `docs/manual/workspace-tools.md`** est réécrite à chaque passe qui change une
commande ou une étape (en anglais, documentation d'utilisation).

**Tests** : le catalogue valide contre le schéma ; `call` sur chaque commande avec des
arguments faux rend 2 et une enveloppe `invalid_arguments` ; chaque étape nouvelle échoue
sur un cas fautif posé exprès (workspace d'essai) ; `tools/check.sh --help` liste toutes
les étapes du tableau.

#### 15.9 L'enregistrement à la demande du profileur

**Ce qui est fait** (`crates/t3dd_profiling/`, P0, dispensée de la porte ; LT1). Une feature
`instrumentation-on-demand` qui implique `instrumentation` et active l'option `ondemand` du
client Tracy (`tracy-client`, option de la crate). Le client n'enregistre alors qu'à partir
de la connexion d'un profileur : sans profileur, la mémoire ne croît plus sans limite
(risque du §6 et du §13 de P0) ; en échange, une capture perd tout ce qui précède la
connexion (démarrage compris). Rien d'autre ne change : mêmes modules `cpu` et `gpu`, même
interface, même `sink_tracy`.

- **Coupée par défaut**, comme `instrumentation` ; le coût nul sans instrumentation
  (`tests/zero_cost.rs`) ne bouge pas.
- **Additivité de Cargo** : si une crate du build active `instrumentation-on-demand`, tout
  le processus enregistre à la demande ; c'est écrit dans la documentation de la feature.
- **Recommandation** (`core.md` §13) : la prendre pour les sessions longues (éditeur, jeu
  lancé à la main) ; garder l'enregistrement complet pour une capture qui part du démarrage
  (bancs instrumentés, exemple de P0). Les exceptions de DEC-093 valent pour elle.
- **Compile sur les trois systèmes** (DEC-099) : non marquée propre à une plateforme.
- **Surface de commande** : `profiling.status` (déclarée par la façade de `core.md`,
  `commandes.md` §3.14) doit rendre en plus le mode, `off`, `full` ou `on_demand`, que porte
  la constante `INSTRUMENTATION_MODE` de la crate : **demande D3** à `core.md` (§9 et son
  L7), qui déclare la commande. **Démarrer, arrêter, marquer et résumer une trace** se fait
  par commande, sans outil de Tracy : `profiling.trace.*` et l'enregistreur de trace de la
  crate (amendement 30).
- **Réglage** : la feature elle-même (build).
- **Le mode complet reste testé** (écart n°6 de la conformité) : avec `--all-features`,
  `instrumentation-on-demand` est toujours active, donc les étapes `*-all-features` ne
  testent plus que le mode à la demande. L'étape par défaut **`profiling-full`** compile,
  passe aux lints et teste `t3dd_profiling` et `p0-profilage` avec
  `--features p0-profilage/instrumentation` (qui allume aussi `t3dd_profiling/instrumentation` ;
  amendement 3 : la seule feature de `t3dd_profiling` laissait de côté le test de l'échange de
  `p0-profilage`) (mode complet, échange initial avec le
  protocole 82 compris), sur les trois systèmes. Le build sans instrumentation reste couvert
  par `clippy` et `test`.
- **Tests** : la feature compile et ses tests passent sur les trois systèmes (étapes
  `*-all-features`) ; le mode complet par `profiling-full` ; sous macOS, l'exemple de P0 construit avec la feature, 10 000 frames
  sans profileur : la mémoire résidente à la fin ne dépasse pas celle d'après l'échauffement
  de plus que la marge du test, alors que le même lancement sans la feature la dépasse (le
  test témoin prouve que la comparaison sait distinguer) ; une capture avec `tracy-capture`
  lancée après le démarrage reçoit des zones.
- **Ouvert** : rien pour le mainteneur. Le coût du mode à la demande sur une frame n'est pas
  mesuré (même chemin que l'enregistrement complet, un test de connexion de plus côté
  client) ; il se mesure en P2 avec les verrous des zones GPU (DEC-093).

#### 15.10 Rust 1.100, et la reprise des chiffres de C-1

**État** : fait. Le lot `lot/P1-toolchain-1-100` est fusionné (`51d4770`) :
`rust-toolchain.toml` épingle 1.100.0 ; l'outil de mesure n'a rien eu à changer ; les lints
de Cargo sont stables, `unused_dependencies` refusé, `unused_workspace_dependencies` permis
et compensé par §15.2 ; `lld` lie avec le SDK de macOS 27 (essai, pas une mesure,
`bench/resultats/P1/lieurs-1.100.txt`).

**La reprise de C-1** (DEC-092, DEC-118, EX-10 ; rapport de P1) se fait avec
`dev.build_time.run_series` (§15.5), donc après LT2, sur du vrai code (après L7 de
`core.md`), une série à la fois, machine au repos si possible et le résultat le dit sinon
(DEC-103). Séries, profil dev, plancher `apple-m1`, 5 essais :

| Charge | Mesure | Ce qu'elle remplace ou ajoute |
|--------|--------|-------------------------------|
| moteur (`cargo build`) | froid, incrémental (la feuille du haut du graphe, amendement 34), sans changement | les trois séries « moteur » de P0 (v1) |
| socle (EX-10) | incrémental, `--modified-crate t3dd_base --allow-dependents` | première mesure « socle » |
| `p1-simulation`, exécutable lié | froid, incrémental (l'exemple, puis `t3dd_engine` avec dépendants) | la charge « exemple » de P0 ; « une charge qui relie un exécutable du moteur » (« Reçu de P0 ») |

Ensuite, avec les mêmes commandes, les mesures à refaire du « Reçu de P0 » : `lld` face à
l'éditeur d'Apple, Cranelift et la version expérimentale (DEC-097), liaison dynamique des
crates du moteur, profil dev (niveau des crates de macros), frontal parallèle, coût d'un
build `profiling`. **Seconde passe d'amendement de P1 (T-BUILD-4, DEC-154, étude
`etude-p1-socle-memoire.md` §2.12 et B7)** : le frontal parallèle et Cranelift sont remesurés sur
le vrai code de P1, pas sur le squelette (la version expérimentale commence à activer le frontal
parallèle, d'après l'étude) ; `cargo build --timings` dit si une même dépendance est compilée
plusieurs fois avec des options différentes (sans cela, pas de crate d'unification) ; `wild`
(Linux seulement, Apache-2.0 OR MIT) est **documenté comme option** dans
`docs/manual/workspace-tools.md`, ni dans la CI ni par défaut ; sous Linux, ces séries sont
conçues sans être mesurées tant qu'aucune machine Linux n'existe. Les seuils du froid, du socle et du « sans changement » sont proposés au
mainteneur par le rapport (DEC-111). Rien de cela n'est écrit dans LT : LT livre les outils,
l'agent de mesures fait les séries.

#### 15.11 Le cache de build partagé entre arbres de travail (avant P2)

**Ce qui est déjà su** (§3.5) : en P0, rien à amortir — 0,611 s à froid pour le moteur
(`bench/resultats/P0/build-time-moteur-cold.json`) et 4,454 s pour l'exemple
(`bench/resultats/P0/build-time-exemple-cold.json`), commit `25c918e`, toolchain 1.99.1 ; un dossier de build partagé sérialiserait les lots parallèles ;
`sccache` ne met en cache ni les crates en incrémental ni celles qui passent par l'éditeur
de liens. La question revient avec les dépendances de P1 (`serde_json`, `syn`, `mimalloc`,
`glam`, `wide`…) et se tranche **avant P2**, qui amène les grosses.

**Ce que LT livre pour la trancher : la mesure `fresh-tree`** de
`dev.build_time.measure`. Chaque essai construit une copie neuve du workspace **à un chemin
neuf** (le premier build d'un arbre de travail neuf, et non plus une copie au chemin fixe),
après une préparation non chronométrée choisie par `seed` :

| `seed` | Préparation | Ce qu'on mesure |
|--------|-------------|-----------------|
| `none` | rien | le témoin : un arbre neuf, dossier de build vide |
| `clone:<dossier>` | le dossier de build d'un arbre déjà construit, copié dans la copie neuve par clonage du système de fichiers (APFS) | un arbre neuf qui part d'un dossier cloné. **Vérifié** (préparation de la validation, 2026-11-19) : sous les systèmes d'Apple, `std::fs::copy` tente d'abord `fclonefileat`, qui clone sur un volume APFS, et retombe sur une copie (`fcopyfile`) quand le volume n'est pas APFS, que la cible existe déjà ou que les deux chemins sont sur deux volumes ; l'`unsafe` reste dans la bibliothèque standard (source de Rust, `library/std/src/sys/fs/unix.rs`, branche `master`, lue le 2026-11-19). Le clonage se fait donc fichier par fichier, en Rust sûr, vers une cible neuve ; ailleurs (Linux, Windows), c'est ce que fait la bibliothèque standard de ce système (une copie, ou un clonage là où le système de fichiers le fait de lui-même, non vérifié ici), conçu sans être mesuré |
| `wrapper` | un premier build non chronométré dans une autre copie avec `build.rustc-wrapper` posé (par les arguments de Cargo, `sccache` installé hors du dépôt), cache conservé | un arbre neuf servi par le cache |

`parameters.seed` l'enregistre. Le dossier de build partagé n'est pas une option mesurée :
il sérialise par construction les lots qui compilent en même temps (verrou de Cargo sur le
dossier), ce que DEC-082 et DEC-106 font arriver.

**Le protocole** (rapport de P1, agent de mesures) : pour les charges « moteur »,
`p1-simulation` et « tout le workspace, toutes features permises » ; chaque `seed`, une série
de 5 ; plus, pour chaque option retenue, la série incrémentale de C-1 avec l'option posée
(une option qui ralentit C-1 au-delà du bruit est écartée).

**La règle de décision** (question A8, relue avec DEC-130 et passée à la mesure par DEC-223,
§15.20) : parmi les options qui rendent le premier build d'un arbre neuf plus rapide que le
témoin **hors du bruit** (règle de DEC-103 : écart au-delà de deux fois le plus grand écart
interquartile), sans ralentir C-1 au-delà du bruit, on prend **la plus rapide au-delà du
bruit**, quelle que soit la taille du gain ; deux options dans le bruit l'une de l'autre : la
moins chère à tenir (rien à installer d'abord, le clonage ; puis un outil tiers hors du dépôt,
`sccache`, Apache-2.0 `[à vérifier à la mesure]`). Si aucune ne gagne hors du bruit : pas de
cache, le défaut d'aujourd'hui. Le résultat est écrit au rapport de P1 ; seule l'installation
d'un outil sur la machine du mainteneur (`sccache`, qui prend aussi du disque, DEC-131) lui est
demandée, si cette option gagne.

#### 15.12 Surface de commande et réglages de l'amendement

| Commande | Arguments | Résultat | Classe | Destructrice ? | Événements |
|----------|-----------|----------|--------|:---:|------------|
| `dev.crate_graph.check` | — | violations, chacune avec identifiant et champs | `control` (lance `cargo metadata`) | non | — |
| `dev.features.list` | `platform` (défaut : le système courant) | features permises, forme `--features` | `control` (idem) | non | — |
| `dev.build_time.measure` | `mode`, `trials`, `profile`, `modified_crate`, `allow_dependents`, `build_dir`, `keep_build_dir`, `seed`, `cargo_args` | `t3dd.build-time.v2` | `control` (lance `cargo`) | non : n'efface que son dossier marqué (§3.4) | `dev.build_time.trial_done` |
| `dev.build_time.run_series` | `name`, `results_dir`, et ceux de `measure` | fichiers de la série (§15.5) | `persist` | non : refuse un fichier existant | `dev.bench.waiting`, `dev.build_time.trial_done` |
| `dev.bench.check` | `projects` (défaut : tous) | vérifiés, non vérifiés, échoués | `control` | non | `dev.bench.project_done` |
| `dev.check.run` | `steps` (défaut : les étapes par défaut) | une enveloppe par étape | `control` | non | `dev.check.step_done` |
| `dev.conformity.check` | `sections` (défaut : toutes), `threads` (défaut : `dev.conformity.threads`) | erreurs et avertissements, chacun avec identifiant, fichier, ligne | `observe` | non | — |
| `dev.hardcoded.check` | — | refus (§15.4) | `observe` | non | — |
| `dev.settings_coverage.check` | `game` (défaut : `examples/p1-simulation`), `report_dir` (défaut : `dev.settings_coverage.report_dir`) | verdict du test `settings_coverage`, rapport `setting.coverage.check`, chemin du rapport daté écrit | `persist` (écrit le rapport daté ; lance `cargo`) | non : refuse un rapport existant | `dev.settings_coverage.step_done` |
| `dev.module_presence.check` | `game` (défaut : `examples/p1-simulation`), `profiles`, `left_out_module` (défauts : les réglages du même nom) | par build (sortie, profil, avec ou sans le module) : chemin du binaire, verdict de `project.module.check_presence`, modules présents, absents, intrus ; verdict de `project.module.check` | `control` (lance `cargo` et l'outil `t3dd`) | non | `dev.module_presence.build_done` |
| `dev.math_api.check` | — | signatures fautives | `observe` | non | — |
| `dev.math_usage.measure` | — | éléments nommés par crate ; éléments que personne ne nomme | `observe` | non | — |
| `dev.crate_map.generate` | — | `docs/architecture/crates.md` écrit depuis `tools/crates.tsv` | `persist` | non : copie gardée (`replace_file`) | — |
| `dev.spec_index.generate` | — | `docs/specs/README.md` et `docs/specs/core.md` écrits depuis les specs | `persist` | idem | — |
| `dev.crate_skeleton.create` | `crate` (défaut : toutes les absentes) | crates de `tools/crates.tsv` créées, jamais une existante | `persist` | non | — |
| `dev.target.check` (amendement 2) | `selection` : `socle` (les crates `kind = "socle"`, pour une cible iOS et une cible Android, sans édition de liens), `apple_mobile` (amendement 31 : les crates du moteur qui portent du code d'iPhone et d'iPad, socle compris, liste `APPLE_MOBILE_CRATES`, toutes leurs cibles, essais compris, compilées puis analysées pour `aarch64-apple-ios`, puis de même, options de la liste allumées, pour les crates qui en ont ; `failed_options` dit les options de la passe qui a échoué la première ; Cargo continue après une crate refusée, amendement 31 point 7 (a)) ou `web` (les crates `web-target = true`, pour `wasm32-unknown-unknown`, puis l'analyse de `tools/clippy-web/clippy.toml`, §15.18) | par cible : crates compilées, refusées, et pour `web` les appels refusés (fichier, ligne) ; « aucune crate choisie » dit, et réussi | `control` (lance `cargo`) | non | — |

Les trois générateurs (`dev.crate_map.generate`, `dev.spec_index.generate`, `dev.crate_skeleton.create`) remplacent les générateurs en bash (§15.7, question A1). `dev.target.check` (amendement 2) est la commande des étapes `mobile-targets` (sélections `socle` puis `apple_mobile`, amendement 31) et `web-target` (§15.17, §15.18) : LT1 l'a écrite sous la forme de passage `cargo xtask target-check socle|web`, que LT3 remplace par la commande enregistrée, comme les autres formes de LT1 et LT2 (§15.1). Les cibles sont installées par la CI ; sur la machine du mainteneur, seules celles qu'il a accordées (DEC-252 : `aarch64-apple-ios` ; DEC-254 : tvOS et visionOS) ; absente, la cible est dite (`unavailable`, `details.reason` = `target_missing`) ; sans compilateur C du kit Android, de même (`details.reason` = `c_compiler_missing`, amendement 10). Statut de sortie : 3, comme tout refus `unavailable` ; la forme de passage de LT1 sort encore en 1, et LT3 l'aligne en la remplaçant par la commande enregistrée.

**Codes d'erreur.** Seuls les codes généraux de `commandes.md` §3.5.3 et les codes de domaine
`dev.<raison>` que chaque commande déclare (`errors`, `commandes.md` §3.3) ; aucun code
n'est inscrit dans `commandes.md`. Un refus rend le code général `unavailable` (statut 3),
avec la raison dans `details.reason` (`machine_locked`, `compiler_running`, `tree_changed`,
`result_exists`, `results_dir_seen_by_git`, `load_unreadable`). Un processus interrompu par
un signal (Ctrl-C, arrêt) ne rend aucun statut de l'outil : c'est le système qui le pose
(128 plus le numéro du signal, 130 pour Ctrl-C dans un shell) ; aucun gestionnaire de signal
n'est posé, et le verrou par fichier est rendu par le système (§15.5). `measure.sh`
choisissait 129, 130 et 143 lui-même : ces statuts partent avec lui.

Ce qui ne peut pas être exposé : rien. Les points d'entrée de processus (`cargo xtask
catalog`, `cargo xtask call`, `tools/check.sh`, le binaire du contrôle de conformité,
§15.7) sont ceux que `commandes.md` §3.12.1 admet.

**Réglages.** Prise d'effet : l'outillage est fait de commandes lancées une à une ; un
réglage prend effet **au prochain appel** de la commande qui le lit (aucun ne change une
commande en cours). Sources : celles de `reglages.md` pour les réglages de portée `global`
que l'outillage lit ; « projet » = `settings/project.toml` du dépôt (le dépôt du moteur est
le projet de l'outil `xtask`, `reglages.md` §9) ; « session » = arguments de la commande.

| Réglage | Type | Défaut, et d'où il vient | Bornes | Unité | Sources | Prise d'effet |
|---------|------|--------------------------|--------|-------|---------|:---:|
| `dev.crate_graph.socle_domains` | liste | les domaines du socle et de l'outil `t3dd` de `commandes.md` §9.3, recopiés `[à vérifier à LT1 contre la liste finale de commandes.md]` ; repli jusqu'à LT3, où la liste est lue dans `t3dd_command` (demande D4) et le réglage disparaît | 256 éléments | — | défaut, projet | prochain appel |
| `dev.crate_graph.game_workspaces` | liste de chemins | `["examples/p1-simulation"]` : seul jeu du workspace en P1 | 64 éléments | — | défaut, projet | prochain appel |
| `dev.hardcoded.allowed_literals` | liste d'entiers | `[0, 1]` : `reglages.md` §9 (ligne `dev.hardcoded.allowed_literals`) | 16 éléments au plus | — | projet, session (`reglages.md` §9) | prochain appel |
| `dev.hardcoded.paths` | liste de chemins | `crates/*/src` : `reglages.md` §9 | 256 éléments au plus | — | projet, session (`reglages.md` §9) | prochain appel |
| `dev.bench.load_limit_percent` | entier ou `auto` | **`derived(bench_load_limit_rule, reads = ["cpu.levels"])`** (DEC-105, DEC-148 ; passe de cohérence du 2026-11-19) : la charge que les autres programmes peuvent prendre sans toucher aux cœurs du niveau le plus rapide, soit **100 % × le nombre de cœurs logiques de tous les niveaux sauf le plus rapide** ; sur une machine d'**un seul niveau** de cœurs, **100 %** (un cœur : toute charge au-delà dispute un cœur au banc) ; le nombre de cœurs et leurs niveaux sont lus au lancement de la commande, jamais supposés. **Exemple de ce que la règle donne** : sur la machine de mesure du moment (M2 Max, 12 cœurs logiques, 8 de performance et 4 d'efficacité), 400 %, la valeur que `measure.sh` et `bench-runner` écrivaient en dur ; sur un processeur à un seul niveau de 16 cœurs, 100 % ; sur un processeur hybride de 8 cœurs performance à deux fils et 16 cœurs d'efficacité, 1 600 % ; sur une machine à un ou deux cœurs, 100 %. Un fait de niveaux absent (système qui ne les donne pas) : la machine est lue comme d'un seul niveau | ≥ 1 | % d'un cœur | défaut, projet, session | prochain appel |
| `dev.bench.wait_limit_seconds` | entier | 600 : attente la plus longue, reprise de `measure.sh` (`bench/shared/README.md`) | ≥ 0 | s | idem | prochain appel |
| `dev.bench.poll_seconds` | entier | 10 : idem | ≥ 1 | s | idem | prochain appel |
| `dev.bench.cooldown_seconds` | entier | 60 : pause pour que la puce refroidisse après les builds d'un banc, avant l'attente (`T3DD_BENCH_COOLDOWN_SECONDS`, `bench/shared/README.md`, « Réglages ») ; **lu par les bancs de `bench-runner`, pas par la série** : aucun build ne précède l'attente d'une série (§15.5) | ≥ 0 | s | idem | prochain appel |
| `dev.bench.allow_compilers` | booléen | non : DEC-103 permet de lever le refus ; la levée est écrite dans le résultat | — | — | idem | prochain appel |
| `dev.bench.compilers` | liste de noms de programmes | `rustc`, `cargo`, `clippy-driver` : les trois programmes qui compilent quand on construit (le compilateur, Cargo qui le pilote, et le pilote de clippy, qui compile lui aussi) ; liste de `bench-runner` (`T3DD_BENCH_COMPILERS`) | 32 éléments | — | idem | prochain appel |
| `dev.bench.tools` | liste de noms de programmes | `["xtask"]` : l'outil de mesure du temps de build lancé à la main, qui n'est pas un banc de `bench-runner` et n'en prend donc pas le verrou (`T3DD_BENCH_TOOLS`). Les bancs de `bench-runner` s'excluent entre eux par le verrou, pas par cette liste ; une série lancée par `xtask` s'exclut elle-même, ses parents compris (§15.5) | 32 éléments | — | idem | prochain appel |
| `dev.bench.listed_processes` | entier | 7 : programmes les plus actifs écrits dans les conditions, `bench/shared/README.md` | 1 à 64 | — | idem | prochain appel |
| `dev.bench.thermal_pressure_limit` | entier | 0, nominale : `bench/shared/README.md` | 0 à 4 | niveau | idem | prochain appel |
| `dev.build_time.cargo_color` | choix | `never` : §15.5 | `never`, `always`, `auto` | — | défaut, projet, session | prochain appel |
| `dev.build_time.results_dir` | chemin | `bench/resultats/brut/temps-de-build/<date>/` : ignoré par git (§15.5) | hors de ce que git voit | — | idem | prochain appel |
| `dev.build_time.trial_timeout_seconds` | entier | 0, aucun délai : §15.5 | ≥ 0 | s | idem | prochain appel |
| `dev.settings_coverage.report_dir` | chemin | `bench/resultats/brut/settings-coverage/<date>/` : ignoré par git ; le rapport de chantier le recopie | hors de ce que git voit | — | idem | prochain appel |
| `dev.module_presence.left_out_module` | texte | `auto` : §15.8 | un module présent | — | idem | prochain appel |
| `dev.module_presence.profiles` | liste | `["dev"]` ; la CI passe `["dev", "release"]` (question A9) | profils du workspace | — | idem | prochain appel |
| `dev.conformity.threads` | entier | 0 : un fil de lecture par cœur lu ; à 1 pendant qu'un banc tient la machine (amendement 15, point 11) | ≥ 0 ; jamais plus de fils que de lots de fichiers | fils | défaut, projet, session | prochain appel |
| `dev.check.shell` | texte | `auto` : le premier `bash` du `PATH`, cherché par l'outil (amendement 14, points 10 et 11) | un programme `bash`, jamais le lanceur de WSL | — | idem | prochain appel |
| feature `instrumentation-on-demand` | booléen | coupée : coût nul par défaut | — | — | build | build |

**Listes de règles écrites dans le code, que seul le mainteneur étend** (écart n°3 de la
conformité ; même statut que la liste `gate_exempt` du contrôle actuel). Ce ne sont pas des
valeurs de comportement : chacune **dit une règle du mainteneur**, et la rendre réglable
permettrait à un agent de l'affaiblir par un commit de `settings/project.toml`. Elles vivent
dans un seul fichier, `tools/conformity/src/maintainer_rules.rs` (§15.7), que `xtask` lit
aussi ; son en-tête dit « seul le mainteneur étend ou réduit ces listes » ; la relecture de
conformité de chaque lot refuse un diff de ce fichier qui ne cite pas une décision du
mainteneur.

| Liste | Contenu | Règle qu'elle dit |
|-------|---------|-------------------|
| dépendances refusées | `trillion3d-math` | DEC-122 (`core.md` §3.11.4) |
| dépendances réservées | `glam`, `wide`, `ultraviolet` → `t3dd_math` | DEC-072 |
| exclusions de licence des bancs | `trillion3d-math` | `bench/prep-maths/README.md`, DEC-061 |
| scripts admis hors de Rust | `tools/check.sh` (question A1) | DEC-100 |
| extensions de langages refusées | celles du §15.7 | `04-stack-imposee.md`, « Langage » |
| mots admis malgré le vocabulaire | vide | DEC-018 |
| crates dispensées de la porte | celles de P0 (reprise de `gate_exempt`) | DEC-013 |

Avant LT4, qui crée ce paquet, les dépendances refusées et réservées (LT1) et les exclusions
de licence (LT2) sont des constantes de `xtask` sous le même en-tête ; LT4 les déplace.

Aucun réglage de l'outillage ne dépend du matériel par une règle : ce ne sont pas des
réglages du moteur ; la limite de charge, qui en dépend, est dite exemple de la machine de
référence (DEC-105).

#### 15.13 Stack et dépendances de l'amendement

Aucune dépendance nouvelle pour le dépôt : chacune est déjà choisie, versionnée et contrôlée
par le design qui la cite ; l'amendement ne fait que la donner à l'outillage. Résolution et
licences refaites par `cargo-deny` au début de chaque passe qui en prend une (critère de L0
de `core.md`).

| Dépendance | Version | Options | Licence (chaîne) | Prise par | Design qui la cite |
|------------|---------|---------|------------------|-----------|--------------------|
| `t3dd_command`, `t3dd_command_macros` | du workspace | — | nôtre | `xtask` (LT3) | `commandes.md` §10 |
| `t3dd_settings`, `t3dd_settings_macros` | du workspace | — | nôtre | `xtask` (LT5) | `reglages.md` §10 |
| `bench-runner` | du workspace (`bench/shared`) | — | nôtre | `xtask` (LT2) ; projets de `bench/` | ce design, §15.5 |
| conformité (`tools/conformity`) | du workspace | — | nôtre | `xtask` (LT4) | ce design, §15.7 |
| `serde_json` | 1.0.154 | `preserve_order` | MIT OR Apache-2.0 | `bench-runner` (LT2), `xtask` par `t3dd_command`, le binaire de conformité (sortie JSON) | `commandes.md` §10 |
| `syn` (avec `quote`, `proc-macro2`, `unicode-ident`) | 3.0.10 (1.0.47, 1.0.107) | **amendement 2** : la clé du workspace garde le jeu d'`ecs.md` §10 (`default-features = false`, `derive`, `full`, `parsing`, `printing`, `proc-macro`, `clone-impls`) ; LT4 et LT5 la reprennent avec `features = ["visit"]` en plus (Cargo unit les options), seul ajout qu'ils font | MIT OR Apache-2.0 ; `unicode-ident` : (MIT OR Apache-2.0) AND Unicode-3.0 | conformité (LT4), `xtask` pour `dev.hardcoded.check` (LT5) | `reglages.md` §10, `ecs.md` §10 |
| `toml_parser` (avec `winnow`) | 1.1.5+spec-1.1.0 (1.0.5) | **amendement 2** : la clé du workspace, épinglée `=1.1.5`, sans défaut ; `std`, **`simd`** pour toute crate qui la reprend, la conformité comprise (`scene.md` §10 et §14 : Cargo unit les options d'une crate partagée, et la règle 7 de `prep-scene-formats` l'a retenue) ; `winnow` tenue par `Cargo.lock` | MIT OR Apache-2.0 (`winnow` : MIT ; `memchr`, tiré par `simd` : Unlicense OR MIT) | conformité (LT4), `dev.bench.check` | `scene.md` §10, `reglages.md` §10 |
| `tracy-client` | 0.19.0 | en plus d'`enable` et `only-localhost` : `ondemand` (qui active `sys/ondemand`, lu dans le manifeste de la crate publiée), seulement par la feature `instrumentation-on-demand` | MIT/Apache-2.0 ; aucun paquet de plus : l'option ne fait que compiler le client C++ autrement | `t3dd_profiling` (LT1) | ce design, §10 et §15.9 |

Aucune crate-frontière, aucun `unsafe` : la conformité et les générateurs ne font que lire et
écrire des fichiers ; le clonage APFS passe par la bibliothèque standard ou la commande du
système (§15.11).

#### 15.14 Défauts, état de l'art, alternatives

**Défauts que l'amendement touche** (les autres lignes du §7 ne changent pas) :

| # | Réponse | Vérification |
|---|---------|--------------|
| D5 | le contrôle « pas de script de build sans justification » devient automatique | `build-script-unjustified` (§15.2) |
| D10 | la boucle d'itération se remesure sur du vrai code avec la même commande partout ; le premier build d'un arbre neuf est mesuré pour la première fois | §15.10, §15.11 |
| D14 | le graphe refuse les dépendances que les designs interdisent ; chaque entrée de la pile est citée | §15.2 |
| D16 | rien ne change pour le « sans changement » ; `instrumentation-on-demand` n'enregistre rien sans profileur | §15.5, §15.9 |

**État de l'art.** Lints de Cargo stables en 1.100 (CHANGELOG de Cargo,
https://doc.rust-lang.org/nightly/cargo/CHANGELOG.html), pris (§15.6) ; `cargo metadata
--filter-platform` (documentation de Cargo), pris pour le graphe résolu par système
(§15.2) ; analyse de source par `syn` et `toml_parser` plutôt que par motifs, pris
(§15.7) ; cache entre workspaces de Cargo (https://goals.rust-lang.org/2026/cargo-cross-workspace-cache.html)
et `sccache` (https://raw.githubusercontent.com/mozilla/sccache/main/docs/Rust.md) : mesurés
avant P2 (§15.11), le premier n'étant pas stable ; option `ondemand` du client Tracy, prise
(§15.9).

**Alternatives rejetées.**

| Alternative | Pourquoi elle était envisageable | Pourquoi elle est rejetée |
|-------------|----------------------------------|---------------------------|
| Réécrire dans `xtask` la partie « machine » de `bench-runner` | `xtask` resterait sans lien avec `bench/` | la même logique deux fois, avec des listes recopiées et un test d'égalité : ce que l'`ETAT.md` demande de supprimer |
| `xtask` dépend de `bench/shared` resté hors du workspace | aucun changement de membres | un paquet à `[workspace]` propre sous la racine, pris par un membre : deux racines de workspace pour Cargo, et `crate-graph` refuse un chemin hors des membres (§3.3) |
| Une bibliothèque dans `xtask` que les bancs prennent | un seul paquet | chaque banc compilerait `t3dd_command`, `syn` et le reste de l'outil |
| Garder `measure.sh` et seulement corriger ses statuts | moins de travail | DEC-100 ; deux protocoles de banc ; conditions en texte |
| Garder `tools/check-conformite.sh` en bash, corrigé report par report | aucun portage | chaque report est un cas d'analyse que des motifs ne tiennent qu'à moitié (trois lots de correction, des régressions entre eux) ; DEC-100 |
| Porter aussi toute la logique de `tools/check.sh` dans `xtask` | plus aucun bash | le script n'aurait plus de logique après LT (question A1) ; le porter changerait la commande que `AGENTS.md`, la CI et les relectures nomment, pour rien de vérifiable en plus |
| Le contrôle des valeurs en dur en avertissement d'abord | moins de fausses alertes bloquantes | DEC-108 (Q5) ; une fausse alerte se lève par une constante nommée ou la liste admise |
| `--all-features` gardé, et un `cfg` dans le code pour chaque feature d'un seul système | rien à calculer | DEC-117 veut l'exclusion par la CI et `tools/check.sh` ; une feature compilée vide sur un système cacherait qu'elle n'y est pas testée |
| Un dossier de build partagé entre arbres | le cache le plus simple | sérialise les lots parallèles (§15.11) |

#### 15.15 Ce que l'amendement ne fait pas

- Il n'écrit ni code ni mesure ; il ne fixe aucun seuil de temps de build (DEC-111).
- Il ne change pas `t3dd.build-time.v1` ni les résultats publiés de P0.
- Il ne change ni `docs/regles/04-stack-imposee.md` (paragraphe « Langage » : les scripts
  admis), ni `bench/README.md`, ni `AGENTS.md`, ni `docs/plan/plan-action.md` (qui cite les
  générateurs) : l'agent qui conduit le chantier les raccorde à la fusion de LT2, LT3 et
  LT4, selon la réponse à A1 ((a), DEC-224 : `tools/check.sh` reste le seul script).
- Il n'écrit rien dans `core.md`, `commandes.md`, `reglages.md` ni `frame.md` : ce qu'il
  leur demande est au §15.16 (D1 à D5), et LT ne touche aucun fichier hors de ceux de
  `core.md` §14 tant que D5 n'y est pas.

#### 15.16 Demandes aux autres designs

Ce design n'écrit rien chez les autres (leurs architectes les amendent en ce moment) : ces
demandes sont transmises par l'agent qui conduit le chantier. Tant qu'une demande n'est pas
reçue, la passe qui en dépend attend (§14).

| # | Design, endroit | Demande | Pourquoi | Passe qui l'attend |
|:--:|-----------------|---------|----------|--------------------|
| D1 | `reglages.md`, son L4 (test `settings_coverage`) | marquer le test `#[ignore = "run by the settings-coverage step"]`, raison écrite | l'étape `test` ne le lance pas une seconde fois ; `dev.settings_coverage.check` le lance avec `--ignored` (§15.4) | LT5 |
| D2 | `commandes.md`, §12 et son L7 (tests `parity_*`, `parity_terminal_to_catalog`, `dev_federation`) | les marquer `#[ignore = "run by the command-parity step"]` | même raison, étape `command-parity` (§15.8) | LT3 |
| D3 | `core.md`, §9 (`profiling.status`) et son L7 | ajouter au résultat de `profiling.status` un champ `mode` : `off`, `full` ou `on_demand`, lu dans `t3dd_profiling::INSTRUMENTATION_MODE` | dire par commande quel mode d'enregistrement tourne (§15.9) | LT1 livre la constante ; L7 la lit |
| D4 | `commandes.md`, §9.3 et son L1 | publier la liste des domaines du socle et de l'outil `t3dd` (§9.3) comme une constante de `t3dd_command` | `dev.crate_graph.check` contrôle qu'aucun module ne prend un domaine du socle ; une seule liste, pas une copie (§15.2, §15.12) | LT3 ; d'ici là, réglage de repli |
| D5 | `core.md`, §14, ligne LT | ajouter aux fichiers de LT : `tools/conformity/**` ; `tools/gen-carte-crates.sh`, `tools/gen-index-specs.sh`, `tools/gen-squelette.sh`, `tools/normaliser-etudes.sh` ; toute `tools/check-conformite.sh`, section « Licences » comprise ; dans les projets de `bench/` qui recopient les listes, les copies, `LEFT_OUT_OF_XTASK` et leur `Cargo.lock` | questions A1, A2, A3 ; §14 | LT2, LT3, LT4 |


#### 15.17 Seconde passe d'amendement de P1 (2026-11-18)

Ce que les décisions et les études prises depuis la soumission ajoutent à l'outillage et au
profilage ; chaque point dit la passe qui le porte et ce qui le teste.

| Point | Décision ou étude | Ce qui change | Passe | Test |
|-------|-------------------|---------------|:---:|------|
| la passe LT7 nommée ici | relecture de la première passe d'amendement (DEC-136) | ligne LT7 au §14, sept passes | — | — |
| troisième puits du profileur (T-CPU-15) | étude `etude-p1-socle-memoire.md` §2.10 et recommandation 8 | `t3dd_profiling` réserve un puits de **la plateforme** à côté de `sink_inert` et `sink_tracy` (Instruments et ses repères sous Apple, Perfetto sous Linux et Android, PIX sous Windows et Xbox) : une option `sink-platform`, coupée, qui se compile **à vide** en P1 ; son branchement sur chaque traceur vient en P2, après la recherche de DEC-083 (aucune crate Rust éprouvée n'a été trouvée par l'étude pour ces interfaces) | LT1 | `tests/zero_cost.rs` étendu : l'option coupée laisse l'exécutable identique à l'octet |
| compteurs et tracés à domaine | DEC-144, étude `etude-debug.md` §4 point 3 | les compteurs et tracés du profileur portent une étiquette de domaine (`ProfileDomain` : processeur, carte graphique, mémoire, réseau, chargement) ; `profiling.status` (`core.md` §9) les liste ; sans instrumentation, rien n'est compilé | LT1 | `tests/zero_cost.rs` ; test de l'étiquette dans un build instrumenté |
| compiler le socle pour iOS et Android dans la CI | DEC-142 (« un chemin qui ne s'exécute pas ici est compilé à chaque contrôle »), DEC-153 (allocateur du système sur téléphone) | une étape de la CI fait `cargo check` des crates du socle pour une cible iOS et une cible Android, sans édition de liens ; puis (amendement 31, lot `controle-metal-cibles-telephone`) la sélection `apple_mobile` compile, essais compris, et analyse pour iOS les crates du moteur qui portent du code d'iPhone et d'iPad, socle compris (la couche Metal, le point d'entrée d'un hôte, des crates du socle), puis de même avec les options de la liste allumées ; la cible est installée par la CI, et sur la machine du mainteneur depuis DEC-252 (`aarch64-apple-ios`) | LT1 ; `controle-metal-cibles-telephone` | l'étape passe (hors l'écart daté de l'amendement 31 point 7 (h)) ; un appel propre à un système mal gardé échoue, dans chacune des deux sélections |
| temps de build (T-BUILD-4) | DEC-154 | §15.10 : frontal parallèle et Cranelift remesurés sur le vrai code, unification des options par `cargo build --timings`, `wild` documenté | LT2 (les séries), puis l'agent de mesures | une série d'essai jouée de bout en bout |
| étapes `toml-1-0` et `scene-canonical` | demandes de `scene.md` et `reglages.md` (fichiers d'or, TOML 1.0 écrit, écriture canonique vérifiée sur tout le dépôt) | `toml-1-0` : chaque fichier TOML écrit par le moteur, relu par `tomllib` de Python (version épinglée entre 3.11 et 3.14), lecteur indépendant du nôtre, dont les fichiers d'or de `scene.md` (`scene-L1`) : cette lecture est jouée par l'étape, hors de `cargo test`, et `scene-L1` ne garde que `golden_files_are_writer_output` ; **un outil de contrôle, jamais dans un binaire** : c'est un écart à « tout en Rust » pour les outils, écrit ici et accepté par le mainteneur (DEC-189, question A10 close) ; `scene-canonical` : relire puis réécrire chaque scène donne le même fichier | LT7 | l'étape refuse un fichier TOML 1.1 et une scène non canonique fabriqués |
| étape `xarch-identity` | demande d'`ecs.md` (B5, `prep-ecs-xarch`, DEC-151 ; T-ECS-6, T-CPU-13, T-PHY-6, T-ANI-14) | le test d'identité d'`ecs.md` (maths de `t3dd_math` à `ecs-L5`, empreintes après retour à `ecs-L10`) joué sur **arm64** (`macos-latest`), **x86-64** (`ubuntu-latest`, `windows-latest`) et **`wasm32-wasip1`** : la CI installe la cible et `wasmtime` (50.0.2, la dernière publiée, API de crates.io lue le 2026-11-18 ; Apache-2.0 WITH LLVM-exception, dans la liste blanche ; épinglé dans `ci.yml`), le lance comme exécuteur de la cible (`CARGO_TARGET_WASM32_WASIP1_RUNNER`) ; **un outil de CI, jamais lié au moteur**, jamais installé sur la machine du mainteneur ; chaque architecture compare ses empreintes au même fichier de référence | LT7 | l'étape refuse une empreinte fabriquée qui diffère sur une seule architecture |
| contrôle `needs` des modules | `core.md` §3.6 (DEC-142) | `dev.crate_graph.check` refuse une valeur de `needs` qui n'a pas la grammaire d'un fait | LT1 | cas du §15.2 étendu |

Rien d'autre ne change dans l'amendement 1 ; les questions A1 à A9 restaient ouvertes à cette passe : leur état est au §15.20 (A1, A2, A6 tranchées par DEC-224 ; A8 passée à la mesure ; les autres retenues avec le design). La question A10,
posée par la seconde passe (le lecteur indépendant de TOML 1.0 de l'étape `toml-1-0`), est **close par
DEC-189** : le `tomllib` de Python (3.11 à 3.14), épinglé, outil de contrôle seulement, jamais lié, avec
notre propre contrôle de l'écrivain.

#### 15.18 Troisième passe d'amendement de P1 (2026-11-18)

Sources : l'étude du code de jeu (DEC-203 à DEC-206), celle des effets visuels (DEC-202, T-EFX-27),
celle de l'éditeur (DEC-207, DEC-209), celle de l'export web (DEC-211, DEC-212, DEC-215) et les demandes
d'`ecs.md` ; T-BUILD-1 amendé, T-JEU-8. P1 prévoit, il ne code pas les
chantiers suivants.

| Point | Décision ou étude | Ce qui change | Passe ou lot | Test |
|-------|-------------------|---------------|:---:|------|
| profil du jeu livré (T-BUILD-1 amendé, DEC-204) | une panique dans un système du jeu livré est attrapée (`ordonnanceur.md` §3.24) | un profil de plus dans le `Cargo.toml` racine : `[profile.game-release]`, `inherits = "release"`, `panic = "unwind"` ; `release` garde `panic = "abort"` pour les outils et les bancs. La stratégie de panique vaut pour tout l'exécutable : Cargo ne permet pas de la changer par paquet (« Overrides cannot specify the `panic`, `lto`, or `rpath` settings »), et les tests l'ignorent (ils déroulent toujours) ; https://doc.rust-lang.org/cargo/reference/profiles.html, lue le 2026-11-18. Le jeu entier, moteur compris, est donc compilé avec le déroulement ; le coût se mesure au banc `prep-panne-systeme`, et sort-il du bruit, le choix revient au mainteneur (DEC-204, DEC-130) | `core-L0` (la table du profil) ; LT6 (l'étape) | étape `game-release` : `p1-simulation` construit avec `--profile game-release` sur les trois systèmes ; un système témoin qui panique y est suspendu, le binaire continue |
| une crate par mécanique de jeu (DEC-205) | P7 : le moteur fournit les mécaniques (caméra, sauvegarde, inventaire, dialogues, quêtes, capacités), chacune un module (DEC-101) | règle du découpage : une mécanique est une crate `t3dd_` + son nom (`t3dd_camera`, `t3dd_save`…), qui porte un manifeste de module (`core.md` §3.6) ; `dev.crate_graph.check` refuse une crate de mécanique sans manifeste de module | LT1 | cas du §15.2 étendu |
| effets en trois crates, jamais sur un serveur (T-EFX-27, DEC-202) | le serveur dédié n'embarque aucun module d'effets | règle : `t3dd_effects` (la simulation), `t3dd_effects_render` (le rendu), `t3dd_effects_tools` (les outils, hôte `editor`) ; `dev.crate_graph.check` refuse qu'une crate d'effets soit dépendance d'un programme d'hôte `server` | LT1 | cas du §15.2 étendu |
| l'éditeur jamais dans un jeu livré (DEC-207) | « Jouer » est un processus enfant ; seule une vue de débogage en lecture seule reste, module `debug`, marque `test` (`core.md` §3.16, point 6) | `dev.crate_graph.check` refuse qu'une crate d'hôte `editor` seulement soit dépendance d'un jeu | LT1 | cas du §15.2 étendu |
| un rechargeur jamais livré (DEC-203, T-NON-42) | le module `code_reload` a la marque `development` | l'étape `module-presence` vérifie qu'un jeu préparé en « production » ou en « test » ne contient pas `code_reload` | LT6 | un binaire de production qui l'embarque est refusé |
| étape `web-target` (DEC-211, DEC-215 ; chemin 1 : le module de jeu en WebAssembly appelle des crates du moteur ; chemin 2 : le moteur dans le navigateur) | étude `etude-export-web.md` §6 ; une compilation pour `wasm32-unknown-unknown` ne suffit pas : `std::time::Instant::now`, `SystemTime::now` paniquent à l'exécution, `std::fs` et `std::thread` échouent à l'exécution (bibliothèque standard de Rust 1.100.0, `library/std/src/sys/time/unsupported.rs`, lu le 2026-11-18) | deux contrôles sur les crates centrales, celles dont le manifeste porte `web-target = true` : `t3dd_base`, `t3dd_math`, `t3dd_collections`, `t3dd_alloc`, `t3dd_journal`, `t3dd_reflect`, `t3dd_ecs`, `t3dd_tasks`, `t3dd_frame`, `t3dd_command`, `t3dd_scene`, `t3dd_settings` (les trois dernières passent par le trait `StorageBackend` de `commandes.md` §3.18.7, jamais par `std::fs`). (a) `cargo check --target wasm32-unknown-unknown` ; (b) **une analyse statique** : `cargo clippy` pour la même cible, avec sa propre configuration (`CLIPPY_CONF_DIR=tools/clippy-web`, qui prime sur le `clippy.toml` du dépôt : https://doc.rust-lang.org/clippy/configuration.html, lue le 2026-11-18) et `-D clippy::disallowed_methods -D clippy::disallowed_types`, qui refuse `std::time::Instant::now`, `std::time::SystemTime::now`, `std::thread::spawn`, `std::thread::Builder`, `std::thread::sleep`, `std::thread::scope`, `std::time::Instant::elapsed`, `std::time::SystemTime::elapsed` (qui lisent l'heure dans la bibliothèque standard), `std::env::temp_dir`, `std::env::current_dir`, `std::process::Command`, `std::net::*`, `std::fs::*` et `std::fs::File` (liste complétée par l'amendement 3). Le code natif, sous `cfg(not(all(target_arch = "wasm32", target_os = "unknown")))` (amendement 13 : WASI garde l'horloge et les fichiers du système), n'est pas analysé pour cette cible. La cible est installée par la CI, jamais sur la machine du mainteneur. Coût pour un jeu natif : aucun, du temps de CI | LT1 | l'étape refuse une crate témoin qui appelle `Instant::now` ou `std::fs::read` ; elle passe sur les crates centrales |
| profil web (DEC-211, DEC-215 ; chemins 1 et 2) | WebAssembly ne déroule pas par défaut ; une panique arrête la page ou le module | `[profile.web-release]`, `inherits = "release"`, `panic = "abort"`, **à part de `game-release`** (le jeu natif livré, `unwind`) ; il tient avec `ordonnanceur.md` §3.24 : là où rien ne déroule, la panique d'un système arrête la page (chemin 2) ou le module de jeu (chemin 1), c'est dit, et rien du moteur ne dépend de la reprise (les erreurs sont des valeurs) ; la reprise reste un filet du jeu natif. Écrit par `core-L0` ; l'outil d'export web (P8b) le prend | `core-L0` | — |
| compilateur de nuit isolé (DEC-212) | la variante web à fils peut demander un compilateur de nuit | le compilateur de nuit, épinglé à une date, n'est employé **que par l'outil d'export web**, pour la seule variante à fils : l'outil vit hors des membres du workspace, avec son propre `rust-toolchain.toml` ; tout le reste du dépôt reste en Rust stable 1.100 (DEC-118). Contrôle `toolchain-isolation` : aucun autre `rust-toolchain.toml` que celui de la racine et celui de l'outil ; aucun `#![feature]` dans une crate du workspace ; aucune crate du workspace ne dépend de l'outil. Retour au stable dès qu'il produit cette variante. L'outil lui-même est à P8b | LT1 | le contrôle refuse un `#![feature]` et un second fichier de compilateur fabriqués |
| options de l'ECS `cell-key-128` et `full-photo` (demande d'`ecs.md`, troisième passe) | `ecs.md` : clé de cellule sur 128 bits au choix de compilation du jeu ; photo complète, que `rollback` active | les deux options portent un marqueur dans la marque de construction (`BuildMark`, `core.md` §4), comme les options du multijoueur ; l'étape `ecs-options` construit et teste `t3dd_ecs` sans option, avec chacune seule, avec les deux | LT7 | chaque combinaison compile et passe ses tests sur les trois systèmes ; le marqueur est présent quand l'option l'est |

#### 15.19 Passe de cohérence (2026-11-19)

| Point | Ce qui change | Passe ou lot | Test |
|-------|---------------|:---:|------|
| `dev.bench.load_limit_percent` tiré de la machine de mesure (400 %, DEC-105, DEC-148) | défaut **dérivé** des niveaux de cœurs (§15.12) ; 400 % n'est plus que l'exemple de ce que la règle donne sur le M2 Max ; `bench-runner` (`bench/shared`, sa constante `DEFAULT_LOAD_LIMIT_PERCENT` et sa variable `T3DD_BENCH_LOAD_LIMIT_PERCENT`, qui accepte `auto`) et la commande portée de `measure.sh` lisent la même règle, écrite une fois | LT2 (`bench/shared`), LT3 (`dev.build_time.run_series`) | `load_limit_rule_on_synthetic_machines` : la règle jouée sur les machines synthétiques de `reglages.md` §3.6 (un cœur, un seul niveau de 16, M2 Max, hybride 8 + 16, 128 cœurs) rend les valeurs écrites ci-dessus |

Rien d'autre ne change dans l'amendement 1.

#### 15.20 Préparation de la validation (DEC-223, 2026-11-19)

Le mainteneur valide les designs **sans attendre les mesures préparatoires** (DEC-223). Pour chaque
point de l'amendement qui attend une mesure, cette section dit le défaut que prend l'outillage en
attendant, le banc qui tranchera et la règle qui choisira : entre deux options mesurées, la plus
rapide au-delà du bruit l'emporte, quelle que soit la taille du gain ; dans le bruit, le défaut
reste et se remesure ; quand chaque option gagne sur un point, on les combine (DEC-103, DEC-130).
LT livre les outils ; l'agent de mesures fait les séries, après LT2 et sur du vrai code. Un chiffre
pris sur la machine de mesure ne vaut que pour elle (DEC-148) : sous Linux et Windows, ces séries
sont conçues sans être mesurées tant qu'aucune machine ne les lance. Le design reste `SOUMIS`.

**À trancher par la mesure**

| N° | Point | Défaut pris en attendant | Réglage ou valeur ? | Banc qui tranchera | Règle qui choisira |
|:--:|-------|--------------------------|---------------------|--------------------|--------------------|
| W-M1 | le cache de build partagé entre arbres de travail (question A8, §15.11) | aucun cache : chaque arbre a son dossier de build | une façon de créer un arbre, pas une valeur du moteur | `dev.build_time.measure`, mode `fresh-tree` (`seed` : `none`, `clone:<dossier>`, `wrapper`), séries du §15.11, rapport de P1, avant P2 | la règle du §15.11, relue avec DEC-130 : la plus rapide au-delà du bruit parmi celles qui battent le témoin sans ralentir C-1 ; aucune : pas de cache |
| W-M2 | l'éditeur de liens, **cible par cible** (DEC-148) | le défaut de chaque cible, rien de configuré : sous macOS, celui d'Apple ; `x86_64-unknown-linux-gnu`, `rust-lld`, le défaut de Rust depuis 1.90 pour **cette seule cible** (https://blog.rust-lang.org/2025/09/18/Rust-1.90.0/, lu le 2026-11-19) ; les autres cibles Linux (aarch64) et Android, l'éditeur du système appelé par le compilateur C ; Windows (MSVC), `link.exe` ; `wild` documenté, en option, sous Linux | une valeur de `.cargo/config.toml` (`[target.<cible>]`) | séries de C-1 sur le vrai code (§15.10, `dev.build_time.run_series`), dont `rust-lld` face à l'éditeur d'Apple ; les autres cibles conçues sans être mesurées tant qu'aucune machine ne les lance | par cible : l'éditeur plus rapide au-delà du bruit devient le défaut de cette cible ; dans le bruit, le défaut reste. **Combinaison** (DEC-130), quand l'un gagne en incrémental et l'autre à froid : dans **un même profil**, elle est impossible (changer d'éditeur change les options du compilateur et reconstruit tout : un build ne peut pas lier à froid avec l'un puis en incrémental avec l'autre) ; elle se fait donc **par profil** : `dev` prend le gagnant en incrémental (C-1, la boucle du développeur, dont le build à froid n'a lieu qu'une fois par arbre), `release` et `game-release` le gagnant à froid (construits surtout de zéro, en CI et pour livrer). Cargo stable n'a pas d'éditeur par profil (les options par profil, `profile-rustflags`, demandent la version de nuit : https://doc.rust-lang.org/cargo/reference/unstable.html, lu le 2026-11-19) : l'éditeur d'un profil est alors donné par les commandes de l'outillage (`--config`, `dev.build_time.run_series`, `tools/check.sh`), et un `cargo build` nu prend le défaut de la cible, ce que la fiche du choix dit |
| W-M3 | le frontal parallèle, Cranelift, la version expérimentale du compilateur (DEC-097) | canal stable, aucun des trois | — | séries de §15.10 | publiés ; les trois demandent la version de nuit : un gain au-delà du bruit va au mainteneur, à qui revient le canal (DEC-045, DEC-097) ; rien n'est pris sans lui |
| W-M4 | la liaison dynamique des crates du moteur en développement | statique par défaut, dynamique permise (`dev.build.linking`, amendement 32) | une option de développement, jamais dans un jeu livré | les séries de l'amendement 32 point 3 : deux cas incrémentaux (un fichier du jeu, un fichier de `t3dd_ecs`) et le démarrage de l'exemple, dans les deux modes | la règle unique de l'amendement 32 point 3 (DEC-130) : plus rapide au-delà du bruit sur les deux cas sans ralentir le démarrage au-delà du bruit, elle devient le défaut de la sortie de développement ; sinon elle reste un choix permis et documenté (accordé en place par le point 9 de l'amendement 32) |
| W-M5 | l'unification des options des dépendances | aucune crate d'unification | — | `cargo build --timings` (§15.10) | une dépendance compilée plusieurs fois avec des options différentes, et un build unifié plus rapide au-delà du bruit (à froid ou en C-1) : une crate d'unification entre, par amendement ; sinon rien |
| W-M6 | le coût du déroulement des paniques dans le jeu livré (`game-release`, DEC-204, §15.18) | `panic = "unwind"` | une valeur du profil, dans le `Cargo.toml` racine | `prep-panne-systeme` | DEC-204 : dans le bruit, accepté ; hors du bruit, le choix revient au mainteneur |
| W-M7 | les seuils de temps de build (froid, socle, sans changement) | aucun promis (DEC-111) ; C-1 reste le critère du brief | — | séries de §15.10 | proposés au mainteneur par le rapport de P1, sur la première mesure (DEC-111) |

**Questions au mainteneur : toutes tranchées.** Les trois qui restaient, A1, A2 et A6, sont
**tranchées le 2026-11-19 par DEC-224**, chacune selon la recommandation : **A1 (a)**, **A2 (a)**,
**A6 (a)**. Leur texte reste ci-dessous pour mémoire ; §13, §14 (LT4) et §15.7 suivent.

- **A1. Après le portage du banc en Rust, que deviennent les scripts bash ?** — **tranchée : (a),
  DEC-224** (la conformité et les générateurs passent en Rust ; `tools/check.sh` reste un lanceur
  bash sans logique). DEC-100 n'admet les
  scripts bash que jusqu'au portage du banc ; DEC-010 veut les outils en Rust. *Pour vous* : c'est
  la commande que vous lancez pour tout contrôler, et ce qui reste à lire en bash.
  (a) **recommandé** — `tools/check-conformite.sh` se porte en Rust (passe LT4, paquet
  `tools/conformity/`, dont le binaire se lance sans Cargo pendant une mesure) ; les trois
  générateurs deviennent des commandes (`dev.crate_map.generate`, `dev.spec_index.generate`,
  `dev.crate_skeleton.create`), sorties identiques à l'octet ; `tools/normaliser-etudes.sh` est
  retiré, ses corrections devenant des refus du contrôle ; **`tools/check.sh` reste en bash**,
  réduit à une liste d'étapes sans logique (il n'appelle que `cargo`, le binaire de conformité et
  `cargo xtask call`), seul script hors de Rust, son portage reposé en P2. Vous gardez la même
  commande qu'aujourd'hui, toute la logique est en Rust et testée ; sous Windows, il demande Git
  Bash, comme aujourd'hui en CI ;
  (b) tout porter en Rust, `tools/check.sh` compris (remplacé par une commande `cargo xtask`) : plus
  aucun bash, mais la commande que nomment `AGENTS.md`, la CI et toutes les consignes change.
  (Garder les scripts tels quels après le portage est exclu : DEC-100 ne les admet que jusque-là.)
- **A2. La section « Licences » du contrôle de conformité : la porter, ou la retirer ?** —
  **tranchée : (a), DEC-224** (retirée sans portage ; `cargo deny` la couvre). *Pour vous* : rien ne change à ce qui est refusé — une licence hors de la
  liste blanche fait toujours échouer les contrôles et la CI.
  (a) **recommandé** — la retirer : l'étape `deny` de `tools/check.sh` (`cargo deny`, liste blanche
  de `deny.toml`) fait déjà ce contrôle, et la CI la lance dans le même job ; une seule voie pour
  les licences ;
  (b) la porter dans `tools/conformity/` (un appel de `cargo deny`, une erreur en CI quand l'outil
  manque) : deux voies qui contrôlent la même chose.
- **A6. Deux règles du contrôle de code propre, à préciser** (reports d'`ETAT.md`) — **tranchée :
  (a), DEC-224** (`_unchecked` refusé seulement dans nos fonctions ; `&'static mut` admis). *Pour vous* :
  ce que le contrôle refuse dans le code ; plus la règle est large, plus elle refuse aussi du code
  sûr, qu'il faut alors contourner.
  (a) **recommandé** — oui aux deux : le suffixe `_unchecked` n'est refusé que sur une fonction
  **définie chez nous** ; l'appel d'une fonction sûre d'une bibliothèque qui porte ce nom
  (`toml_parser::Raw::new_unchecked`) est admis, un appel `unsafe` restant refusé par
  `unsafe_code = "forbid"` ; le type `&'static mut` est admis (obtenu en Rust sûr, le compilateur
  en tient la sûreté), seul l'élément `static mut`, qui demande `unsafe`, reste refusé ; l'alias de
  `prep-ecs` peut partir ;
  (b) garder les deux règles du script : tout `_unchecked` et tout `&'static mut` refusés, les
  contournements restent ;
  (c) l'un des deux seulement.
  (A6 étant tranchée en (a), LT4 écrit les deux règles précisées, pas celles du script.)

**Les autres questions de l'amendement.** A3 (rien à décider), A4 (`bench-runner` membre du
workspace, hors des couches), A5 (citation par la table de `docs/regles/04-stack-imposee.md` tant
qu'aucun design du chantier de la ligne n'est validé), A7 (un seul jeu de statuts de sortie) et A9
(`module-presence` en profil `dev` seulement en local, `release` en CI) sont des choix de
l'outillage, sans effet sur un jeu ni sur une règle du projet : la validation du design les retient
tels que recommandés au §13. A8 passe à la mesure (W-M1). A10 est close (DEC-189).

**L'attente de LT2** (décision de l'agent qui conduit le chantier, 2026-11-19, sur la proposition de
cette préparation) : LT2 n'attend plus « tous les lots de bancs préparatoires de P1 », mais seulement
ceux qui étaient en cours à la validation, `prep-pistes` et `prep-commandes-recherche`, fusionnés le
2026-11-19 (`002c127`, `cd6f691`) ; un banc préparatoire écrit après LT2 prend `bench-runner` comme
membre du workspace et demande à LT ce qu'il lui faut (§14, §15.5).

### Amendement 2 (2026-11-19, validé par DEC-227)

Relevé par les lots `core-L0b` (les clés de `[workspace.dependencies]`) et `core-LT1` (la
première passe de l'outillage). Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui n'allait pas | Ce qui change | Où |
|:--:|---------------------|---------------|----|
| 1 | §15.13 donnait à `syn` les options `full`, `visit`, alors que la clé du workspace, écrite une fois par `core-L0b`, porte le jeu d'`ecs.md` §10 | la clé garde le jeu d'`ecs.md` ; LT4 (conformité) et LT5 (`dev.hardcoded.check`) la reprennent avec `features = ["visit"]` en plus, Cargo unissant les options ; aucune seconde clé | §10, §15.13 |
| 2 | §15.13 donnait à `toml_parser` « sans défaut ; `std` » | la clé du workspace porte `simd` (`scene.md` §10 et §14, règle 7 de `prep-scene-formats`) ; toute crate qui la reprend l'a, la conformité comprise : Cargo unit les options d'une crate partagée, et un même binaire ne peut pas l'avoir sans ; `winnow` est tenue par `Cargo.lock`, sans clé (`reglages.md` amendement 2, `scene.md` amendement 1) | §10, §15.13 |
| 3 | la commande de LT1 qui compile pour iOS, Android et le web (`cargo xtask target-check socle\|web`) n'était pas dans la surface de commande (règle n°3) | `dev.target.check`, argument `selection` (`socle` ou `web`), classe `control` ; la forme `cargo xtask target-check` reste jusqu'à LT3, qui la remplace par la commande enregistrée, comme les autres formes de passage | §15.12 |
| 4 | `tools/clippy-web/clippy.toml`, nommé par §15.18, manquait aux fichiers de LT1 | ajouté aux fichiers de LT1 ; `docs/plan/P1-lots.md` suit | §14 (LT1) |
| 5 | `joltc-sys` et `kira` sont dans la section de la pile imposée de `[workspace.dependencies]`, et aucun design ni la table de `docs/regles/04-stack-imposee.md` ne les cite : le contrôle des entrées citées (§15.2, question A5) les refusera | **retirées**, avec leurs commentaires. DEC-175 : le moteur physique n'est pas imposé, il se choisit par le banc `prep-physique-moteurs` avant le design de P5, et « les ponts Rust actuels de Jolt ne sont pas repris » (`joltc-sys` en est un). DEC-185 : le mélangeur est écrit chez nous sur `cpal`, `kira` est écartée (elle tire `triple_buffer`, MPL-2.0, refusée par DEC-061). La table de la pile imposée le dit déjà (lignes « Physique » et « Audio ») : elle ne change pas. Le design de P5 et celui de P6b écriront leurs clés (`cpal`, le moteur physique retenu) quand ils seront validés. **Qui** : `core-L0b`, seul auteur de `[workspace.dependencies]` pendant P1 (`core.md` §14), dans le même lot que la clé `libm` (`core.md` amendement 2) ; s'il est déjà fusionné, une reprise du même lot. **Quand** : avant la fusion de LT1, dont le contrôle échouerait sinon | `Cargo.toml` racine (par `core-L0b`) |

Aucune dépendance nouvelle pour l'outillage ; aucun `unsafe`. Le texte du §15.13 et la table du §10
suivent les points 1 et 2.

### Amendement 3 (2026-11-20, validé par DEC-229)

Trouvé par la relecture complète de `core-LT1` : (1) l'étape `profiling-full` prend `--features p0-profilage/instrumentation`, sans quoi le test de l'échange avec le profileur en mode complet ne tournait plus nulle part (§15.9, table des étapes) ; (2) la liste de l'analyse web (`tools/clippy-web`) ajoute `std::thread::scope`, `Instant::elapsed`, `SystemTime::elapsed`, `std::env::temp_dir`, `std::env::current_dir`, `std::process::Command` et `std::net::*`, qui paniquent ou échouent dans le navigateur (§15.18).

### Amendement 4 (2026-11-20, validé par DEC-231)

Trouvé par les tours 2 et 3 de la relecture complète de `core-LT1` : (1) le contrôle des fuites de features couvre aussi les déclarations de dépendances des membres, sous un identifiant à part, `platform-dependency-leaks`, pour que chaque identifiant garde une seule forme de champs ; la condition de cible se lit comme le projet l'écrit (`sysctl` sous les systèmes d'Apple, `objc2` sous `target_vendor = "apple"`) (§15.3) ; (2) la liste de l'analyse web ajoute `ToSocketAddrs::to_socket_addrs` (la résolution d'un nom ; une adresse en chiffres se lit par `SocketAddr`), `std::env::current_exe`, `std::env::set_current_dir`, `std::process::id`, `std::process::exit` et `std::process::abort` (§15.18).

### Amendement 5 (2026-11-20, validé par DEC-232)

Ce que la conformité de `core-LT1` a trouvé dans le code sans le trouver dans le design. Le code est déjà fusionné ; l'amendement écrit ce qu'il fait.

1. **Listes du mainteneur (§15.12).**
   - `MECHANIC_CRATES` : les crates de mécanique de jeu, qui doivent être des modules (`mechanic-without-module`). `t3dd_camera` et `t3dd_save` viennent de §15.18 ; `t3dd_inventory`, `t3dd_dialogue`, `t3dd_quest` et `t3dd_ability` ont été choisies par le lot, en attendant que le design de P7 (`mecaniques-de-jeu.md`) fixe la liste.
   - `EFFECT_CRATES` : `t3dd_effects`, `t3dd_effects_render` et `t3dd_effects_tools`, refusées sur un serveur (`effects-on-server`).
   - `TOOLCHAIN_FILES` : le seul `rust-toolchain.toml` de la racine (DEC-118). L'outil d'export web y ajoutera le sien en P8b (DEC-212).
2. **Identifiants de violation (§15.2)** : `module-not-on-server`, `effects-on-server`, `needs-not-a-fact`, `mechanic-without-module`, `second-toolchain-file`, `unstable-feature-attribute` et `malformed-metadata`, chacun décrit dans `docs/manual/workspace-tools.md`.
3. **Fichiers du lot LT1 (§14).** La ligne LT1 compte aussi `xtask/src/cli.rs`, `xtask/src/workspace.rs`, `xtask/src/build_time/layout.rs` et `docs/manual/profiling.md`. Le premier se partage avec LT2, sans conflit, puisque les passes se suivent.
4. **L'étape `profiler-capture` (§15.9).** Une étape nommée de `tools/check.sh`, hors CI, puisque la CI n'a pas les outils de Tracy. Elle prouve qu'une capture lancée après le démarrage, en mode « à la demande », reçoit des zones, et que ce qui précède la connexion n'est pas gardé.
5. **Report à LT3.** `run_ignored_test`, qui cherche dans la sortie de `cargo test` qu'un test nommé a bien tourné, reste en bash dans `tools/check.sh` jusqu'à ce que LT3 le porte dans `xtask` (DEC-224, A1 : le script reste une liste d'étapes).

Aucun `unsafe`, aucune dépendance nouvelle.

### Amendement 6 (2026-11-20, validé par DEC-233)

Ce que le lot `core-LT2` et son premier tour de relecture ont trouvé.

1. **Tests de la série (§15.5).** Ils vivent dans `xtask/src/build_time/series.rs`, sous `cfg(unix)`, et non dans `xtask/tests/series/`. Un test d'intégration ne peut que lancer le binaire : il prendrait le vrai verrou de la machine et gênerait les bancs et les autres arbres de travail. Le faux `cargo` est un petit script écrit par le test.
2. **Format `t3dd.build-time.v2`.** Il gagne `toolchain.linker_program`, sans lequel on ne sait pas quel programme a lié quand sa version ne se lit pas. La source de l'éditeur de liens lit aussi `CARGO_BUILD_RUSTFLAGS`, `CARGO_TARGET_<T>_RUSTFLAGS` et la cible de `--target`. Sous Windows, elle découpe la ligne selon les règles de citation de Windows.
3. **Réglages d'un lancement.** Le contexte d'un banc porte les réglages en vigueur (`Context::settings`), et chaque réglage porte son défaut, écrit une fois. Les bancs `prep-ordonnanceur` et `prep-memoire` les lisent au lieu de valeurs en dur. Les fiches des bancs renvoient à `bench_runner::SETTINGS` et à la règle `auto`.
4. **Fichiers hors de la liste du lot.** `xtask/src/process.rs` reçoit `shell_words` et `repository_root`. `crate_graph/maintainer_rules.rs` reçoit l'exclusion des licences (§15.12). Les fiches des bancs qui citaient des tests retirés ou 400 % en dur sont corrigées. `bench/README.md` et `docs/regles/04-stack-imposee.md` ne citent plus `measure.sh`.
5. **Ordre des clés.** Le `serde_json` du workspace garde l'ordre d'insertion. Les cartes `environment` et `recorded` sont donc triées avant d'être écrites, pour qu'un résultat ne dépende pas du shell.
6. **Niveaux de cœurs.** Sous Linux, ils se lisent d'abord par le type de cœur quand le système le donne (`cpu_core`, `cpu_atom`). Sinon, par paliers de fréquence maximale proches, pour que les cœurs préférés ne coupent pas un niveau en deux (`SAME_LEVEL_PERCENT`, 10 %, une constante de la règle de détection ; `dev.bench.load_limit_percent` remplace toute la règle quand il est posé). Un cœur hors ligne est ignoré. Sous Windows, les niveaux ne sont pas lus : la machine compte pour un seul niveau (100 %).
7. **Refus de la série.** Tout refus d'argument tombe à l'étape 1, avant le verrou et l'attente du calme : sortie 2, sans fichier écrit. C'est aussi le cas d'une variable `T3DD_BENCH_*` posée, en nommant l'option qui la remplace, et d'une graine `clone:` qui contient le dossier de mesure ou qui est dedans.
8. **Temps limite d'un essai.** Le build reste dans le groupe de processus de la série, pour que Ctrl-C l'atteigne. Au temps limite, l'arbre des processus fils est arrêté.
9. **Étape `bench`.** Un membre d'un workspace de banc n'est vérifié qu'une fois, par sa racine.

### Amendement 7 (2026-11-20, validé par DEC-233)

Ce que la conformité de `core-LT2` a trouvé.

1. **Un seul jeu de statuts (§15.5).** Une mesure seule sort comme la série : 2 pour un argument ou une option refusés (dont `--modified-crate` inconnu, une graine `wrapper` sans programme intermédiaire, un `--build-dir` invalide) ; 3 pour un refus. Un dossier de build tenu par une autre mesure est un verrou : 3, avec la raison nommée `build_directory_in_use`, ajoutée à la liste des raisons du §15.12.
2. **Le fil de surveillance du temps limite.** Il appartient à l'outillage, hors de toute image : `wait_within` lance un fil qui surveille le temps limite d'un essai et arrête l'arbre des processus fils à son échéance (amendement 6, point 8). C'est le seul fil de xtask hors de l'ordonnanceur.
3. **Fichiers créés par la passe LT2 (§14)** : en plus de `series.rs` et `bench_projects.rs`, `xtask/src/build_time/linker.rs`, `xtask/src/build_time/fresh.rs`, `bench/shared/src/load_limit.rs` et `bench/shared/src/variables.rs`.
4. **Report, écrit dans `docs/plan/ETAT.md`.** La partie « machine » de `bench-runner`, reprise telle quelle, reste pensée pour macOS : le verrou est dans `/tmp`, la date passe par le programme `date`, et la pression thermique n'est pas lue hors de macOS. La série ne part donc pas sous Windows, et elle note « pas au repos » sous Linux. Une passe LT suivante la rend portable (DEC-148), en Rust et en un seul endroit pour la date.

### Amendement 8 (2026-11-20, validé par DEC-233)

Ce que le second tour de relecture de `core-L4` a trouvé (`core.md` amendement 11, point 3).

1. **Le C des cibles de téléphone.** `t3dd_collections`, crate du socle, dépend maintenant de `t3dd_alloc`, donc de mimalloc, dont le script de build compile du C. L'étape `mobile-targets` compile le socle pour iOS et Android sur le runner macOS. Pour iOS, le kit d'Apple suffit ; pour Android, aucun compilateur n'est réglé. Le job `targets` de la CI pose donc `CC_aarch64_linux_android` et `AR_aarch64_linux_android` sur le clang et l'archiveur du kit Android déjà présents sur le runner, en lisant leur chemin au lancement, sans chemin écrit en dur. Sur une machine sans kit Android, `tools/check.sh mobile-targets` le dit et nomme les deux variables, au lieu d'échouer au milieu d'un script de build. Les commentaires qui disaient « aucun script de build ne compile de C » (`ci.yml`, `xtask/src/features.rs`) sont corrigés. La prochaine passe LT le fait, avant la fin de P1 et la CI de sa porte.

### Amendement 9 (2026-11-20, validé par DEC-233)

**La passe LT2b.** LT3 attend `commandes-L1` et `commandes-L2`. Les deux reports qui doivent être faits avant la CI de la porte de P1 forment donc une passe à part, LT2b, qui ne dépend que de LT2. Elle possède les fichiers qu'elle touche parmi ceux de LT : `.github/workflows/ci.yml`, `xtask/**` (la commande des cibles et ses commentaires), `tools/check.sh`, et la partie « machine » de `bench/shared/**` avec ses fiches et le manuel.

1. **Le C des téléphones** : l'amendement 8, tel qu'écrit.
2. **La partie machine de `bench-runner`, portable (amendement 7, point 4 ; DEC-148)** :
   - **le verrou** est dans le dossier temporaire que donne le système (`std::env::temp_dir()`), et non plus dans `/tmp` ;
   - **la date** d'un résultat est écrite en Rust, en UTC et au format RFC 3339, par une seule fonction de `bench/shared`, sans le programme `date` ni nouvelle dépendance ;
   - **la pression thermique** se lit sous Linux. Pour chaque zone de `/sys/class/thermal`, la température est comparée à son point de déclenchement `passive` le plus bas : une zone qui l'atteint met la machine sous pression. Une machine sans zone lisible donne « non lue ». Sous Windows, la pression est « non lue ». Une pression non lue ne compte pas comme « pas au repos » : le résultat dit qu'elle n'a pas été lue, sur quel système, et la série part. macOS ne change pas.
3. **Les tests** : la date est vérifiée contre des instants connus (dont un 29 février et la fin d'une année) ; la lecture Linux est vérifiée sur une arborescence d'essai écrite dans un dossier temporaire ; le verrou est vérifié dans le dossier temporaire du système.

### Amendement 10 (2026-11-20, validé par DEC-233)

Ce que l'implémentation de LT2b a précisé.

1. **Raison `c_compiler_missing` (§15.12).** `dev.target.check socle` refuse avant de compiler quand `CC_aarch64_linux_android` ou `AR_aarch64_linux_android` manque, avec cette raison, à côté de `target_missing`, et le même statut de sortie. Le contrôle est en Rust dans la commande, pas dans `tools/check.sh`, qui reste une liste d'étapes (A1). Le niveau d'API du compilateur de la CI (21, le plus bas des kits actuels) ne sert qu'à ce contrôle de compilation ; le niveau minimal d'un jeu exporté sera choisi par le design de l'export Android.
2. **Pression thermique sous Linux.** Elle prend la valeur 0 ou 1 sur l'échelle de macOS (0 à 4), et `dev.bench.thermal_pressure_limit` s'y applique tel quel. Sous macOS, une lecture qui échoue compte toujours comme « pas au repos ». Seul un système qui ne donne aucune source est « non lu ».
3. **Format des résultats.** Il reste `t3dd.bench-run.v1` : les champs `not_read`, `thermal_pressure_unread`, `thermal_pressure_read_with` et `thermal_zones` s'ajoutent, et rien n'est retiré.
4. **Verrou.** Le dossier temporaire du système suit `TMPDIR` sous macOS. Deux lancements avec des `TMPDIR` différents ne s'excluent donc pas par le verrou. La recherche des processus `xtask` et des programmes mesurés reste le second garde-fou. C'est écrit dans le manuel.
5. **Report : les processus et la charge hors macOS.** La liste des processus passe encore par `ps`, absent de Windows : la série y refuse avec `load_unreadable`. Sous Linux, le `%cpu` de `ps` est une moyenne sur toute la vie du processus. Les relevés `pmset`, `sysctl` et `sw_vers` sont propres à macOS. Une passe LT suivante lit les processus et la charge par `sysinfo`, déjà au workspace, sur tous les systèmes, avec une charge mesurée sur une fenêtre et non depuis le lancement.
6. **Report : `bench/prep-ordonnanceur`.** Son propre calcul « au repos » compte un niveau thermique vide comme « pas au repos ». Sa reprise lit `thermal_pressure_unread`. Elle se fait avec sa prochaine série.

### Amendement 11 (2026-11-20, validé par DEC-233)

Ce que les deux premiers tours de relecture de LT2b ont trouvé dans la lecture Linux de l'amendement 9.

1. **Quel point compte.** Un point `passive` ne compte que si un appareil de refroidissement y est rattaché : un fichier `cdev<m>_trip_point` de la zone contient son numéro (le fichier est en lecture seule, et vaut -1 quand rien n'est rattaché). Les seuils d'alerte que règle l'espace utilisateur (`x86_pkg_temp`, `int340x`, `iwlwifi`) n'ont pas de rattachement. Sous certains noyaux, ils valent 0 : ils mettaient sinon toute machine Intel « sous pression ». Les droits du fichier ne servent pas à trier : le Linux actuel rend inscriptible chaque point venu de l'arbre matériel (ARM, Android), et ce sont pourtant ceux qui ralentissent la machine.
2. **Lecture ratée.** Des zones ont un point rattaché, mais aucune température ne se lit : c'est un échec de lecture, qui compte comme « pas au repos », comme sous macOS. Si au moins une zone se lit, le niveau vient des zones lues.

### Amendement 12 (2026-11-20, validé par DEC-233)

Ce que le troisième tour de relecture de LT2b a trouvé dans la règle de l'amendement 11.

1. **Quelle zone, quel seuil.** Sur les puces ARM pilotées par le régulateur de puissance du noyau, le premier point `passive` (celui où le régulateur se met en route, déjà en réduisant la puissance) n'a pas d'appareil rattaché ; seul le second en a un. Une zone est donc retenue dès qu'un de ses points `passive` a un appareil rattaché, et elle se compare alors au point `passive` le plus bas de la zone, rattaché ou non. Les zones sans aucun rattachement (`x86_pkg_temp`, `int340x`, `iwlwifi`) restent écartées. Un téléphone refroidi par un programme hors du noyau, sans rattachement, donne « non lue », et le résultat le dit.


### Amendement 13 (2026-11-23, validé par DEC-233)

Ce que le lot `web-target` des crates centrales a trouvé : le code propre au navigateur se met sous `cfg(all(target_arch = "wasm32", target_os = "unknown"))`, la condition que `core.md` donne déjà pour `MonotonicClock`, et non sous `cfg(target_family = "wasm")`, qui couvrirait aussi WASI, où l'horloge et les fichiers du système existent (`core.md` amendement 21). Le §15.18 et le commentaire de `tools/clippy-web/clippy.toml` le disent ainsi ; le commentaire est corrigé par le lot `web-target`.


### Amendement 14 (2026-11-24, validé par DEC-233)

Ce que l'écriture de LT3 (commandes `dev.*`) a précisé.

1. **Classe des commandes longues.** `dev.build_time.run_series` et `dev.crate_skeleton.create` sont `persist` (§15.12) : `t3dd_command` réexporte `SpawnRefused` (exception écrite à la propriété de `commandes-L1`), et LT3 les déclare `persist` dans le même lot.
2. **Dépendances.** `syn` (déjà au dépôt par `core-L0b`) entre dans la ligne LT3 du §15.13 : `dev.math_api.check` et `dev.math_usage.measure` lisent les signatures de `t3dd_math`. Sans `span-locations`, `dev.math_api.check` ne donne pas de numéro de ligne ; `dev.math_usage.measure` lit le texte des crates : une méthode du même nom qu'une méthode d'un autre type compte comme nommée.
3. **Commandes et formes ajoutées.** `dev.check.run` (étapes de `tools/check.sh`, une entrée par étape, `tail_lines` défaut 20), `dev.ignored_test.run` (portage de `run_ignored_test`), `cargo xtask catalog | call <nom> --args <json> [--result-text <champ>] | help` ; `xtask/src/document.rs` (aides de lecture JSON) entre dans les fichiers de LT3. La mesure de temps de build n'a plus d'argument `output` : l'enveloppe va sur la sortie standard. Les modes s'écrivent avec un souligné dans l'argument `mode` (`no_change`, `fresh_tree`) ; le résultat `t3dd.build-time.v2` garde le tiret. `dev.build_time.measure` prend aussi `cargo_color` et `trial_timeout_seconds` ; la série, `trial` et les réglages de la machine (`load_limit_percent`, défaut `auto`, `wait_limit_seconds`, `poll_seconds`, `allow_compilers`, `compilers`, `tools`, `listed_processes`, `thermal_pressure_limit`). Les lignes de progression et les événements partagent la sortie d'erreur.
4. **Domaines.** Les domaines réservés se lisent dans `t3dd_command::grammar` ; le réglage `dev.crate_graph.socle_domains` disparaît ; `dev.crate_graph.check` gagne la violation `domain-reserved`. `bench-runner` expose ce qu'il faut pour l'événement `dev.bench.waiting`.
5. **Schéma du catalogue.** Le schéma `t3dd.catalog.v1` vit dans `crates/t3dd_command/schema/catalog-v1.schema.json`, écrit par LT3 (exception écrite) ; l'étape `command-parity` valide le catalogue de `cargo xtask catalog` contre lui. Sans l'option `descriptions` de la réflexion, le catalogue porte `texts: absent`.
6. **Raccords.** LT3 met à jour les mentions des anciennes formes de commande et de `gen-squelette.sh` dans `bench/README.md`, `bench/prep-commandes-compilation/README.md`, `deny.toml`, `rust-toolchain.toml`, `docs/architecture/crates.md`, `docs/references/etude-modeles-ia.md`, `docs/regles/04-stack-imposee.md`, `docs/regles/07-conventions-rust.md`, l'en-tête de `tools/crates.tsv` et `docs/plan/plan-action.md` (exceptions écrites, texte seulement) ; `tools/gen-carte-crates.sh` reste à LT4.
7. **Parité.** L'étape `command-parity` passe par `dev.ignored_test.run` (le test de parité est marqué `#[ignore]`), plutôt que par une commande cargo directe (§15.8) : un seul chemin lance les tests ignorés.
8. **Résultats en texte JSON, pour l'instant.** La réflexion n'a pas de valeur « objet JSON libre » : le résultat `t3dd.build-time.v2` de `dev.build_time.measure` et les champs propres d'une violation de `dev.crate_graph.check` restent un texte JSON dans un champ texte, ce que le manuel dit. Ils deviennent des objets quand la réflexion gagnera cette valeur (schéma `type: object`), par amendement d'`ecs.md` ; aucune copie du format en types réfléchis, aucune structure de champs presque tous vides. `dev.target.check` rend son résultat par cible (`targets` : `target`, `failed_step`, `failed_options` (amendement 31 : les options de la passe qui a échoué la première, sélection `apple_mobile` ; vide sinon), `refused_crates`, `refused_calls`), chaque cible compilée à part ; il lit Cargo en `--message-format=json`, écrit lui-même `message.rendered` sur la sortie d'erreur et nomme une crate par son `package_id`.
9. **Précisions de la première relecture de LT3.** Une durée de `t3dd.build-time.v2` est tronquée à la microseconde puis écrite comme le plus court nombre JSON qui se relit à l'identique (plus six décimales fixes). `tools/check.sh` se lance par `bash` (Windows). Une commande qui échoue écrit aussi `error: <nom>: <message>` sur la sortie d'erreur ; le champ de `--result-text` se vérifie dans le schéma du résultat avant l'appel ; un nom d'étape qui commence par `-` ou vaut `help` est refusé (statut 2). Un échec avant le travail (dossier courant, racine du dépôt) sort en `command.internal`. La sélection de cible `socle` s'appelle `Foundation` dans le code, `socle` dans les arguments.
10. **Le shell de `tools/check.sh`.** `dev.check.run` lance le script par un programme `bash` déclaré (réglage `dev.check.shell`, défaut `auto` : le premier `bash` du `PATH`, cherché par l'outil lui-même et passé par son chemin complet, jamais la recherche de Windows qui passe par `System32`) ; le lanceur de WSL (`System32\bash.exe`, reconnu par le nom de fichier sans extension et sans casse) est sauté pendant la recherche, et refusé seulement s'il n'y a pas d'autre `bash` ou s'il est nommé, avec un message qui dit d'installer Git Bash ou de régler `dev.check.shell` ; un nom sans dossier est cherché sur le `PATH` comme `auto` ; un shell vide ou un lanceur nommé est une erreur d'usage (statut 2), aucun `bash` trouvé un refus, jamais un échec d'étape ; l'essai à blanc fait les mêmes refus. L'essai à blanc refuse les mêmes noms d'étape que l'appel (une seule fonction). Une série reçoit la racine du dépôt déjà lue. Le manuel dit qu'un script de build qui échoue en tournant ne nomme pas sa crate (`refused_crates` vide, `failed_step` rempli).
11. **Ce que la conformité de LT3 a réglé.** Le refus `dev.check.run` sans `bash` utilisable a la raison `shell_missing` (liste des raisons du §15.12) : aucun `bash` trouvé, un `bash` qui ne démarre pas, ou seulement le lanceur de WSL (reconnu dans `System32`, `Sysnative` et `WindowsApps`) ; jamais `dev.check.step_failed`. Le réglage `dev.check.shell` (défaut `auto`) entre dans la table « Réglages ». Un `tools/check.sh` illisible sort en `command.internal`. Les listes du mainteneur (bibliothèques enveloppées, crate des maths) se lisent dans `maintainer_rules`, jamais recopiées. Les réglages de la machine d'une série portent leur défaut dans le catalogue (pas un `Option` sans défaut). L'essai à blanc de chaque commande `dev.*` refuse ce que l'appel refuse. `tools/check.sh` ne forme aucun texte JSON (DEC-224) : il passe les valeurs à `xtask`, qui forme le JSON. L'étape `test` ne refait pas la validation du catalogue entier, que fait `command-parity`. LT3 touche aussi `crates/t3dd_command/src/tests/catalog.rs` (test du schéma du catalogue) ; `xtask` dépend aussi de `t3dd_base` et, pour ses tests, de `jsonschema` (§15.13). Pour LT4 : `tools/gen-carte-crates.sh` nomme encore `gen-squelette.sh`, retiré.
12. **Les corrections de la conformité de LT3.** `xtask` dépend aussi de `proc-macro2` (déjà au workspace), qui découpe le texte Rust de `dev.math_usage.measure` en jetons (§15.13). `cargo xtask call` prend `--arg <argument> <valeur>`, répété pour une liste, formé en JSON d'après le schéma de l'argument et refusé avant l'appel (statut 2) si le schéma le refuse ; `--args` et `--arg` ensemble sont refusés ; `tools/check.sh` passe par `--arg`. Un shell qui ne démarre pas est le refus `shell_missing`. Le défaut d'un argument s'affiche dans le catalogue quand le rédacteur de schémas l'écrit (`commandes.md` amendement 25, point 13).

### Amendement 15 (2026-11-26, validé par DEC-233)

Ce que l'écriture de LT4 (la conformité en Rust, `tools/conformity`) a précisé.

1. **Lignes des refus.** `proc-macro2` est pris avec l'option `span-locations` (déjà au workspace, sans dépendance nouvelle) : un refus de la section 7 donne sa ligne, et `dev.math_api.check` aussi.
2. **`syn` sans `visit`.** Le Rust est lu en jetons, chaque attribut par `syn` ; aucun parcours d'arbre n'est demandé.
3. **Racines du vocabulaire.** Un mot est refusé s'il **contient** une racine refusée (le script le faisait) ; `ue4`, `ue5` et `rhi` ne le sont qu'en début de mot.
4. **Les générateurs écrivent eux-mêmes.** `dev.crate_map.generate` et `dev.spec_index.generate` écrivent par un fichier temporaire renommé, seulement si le contenu change (le `replace_file` du §15.12 ne convient pas : le registre de `xtask` garde ses fichiers en mémoire).
5. **Fichiers lus.** Le contrôle lit les fichiers suivis par git et ceux qu'un `git add` ajouterait (non suivis, non ignorés : un fichier neuf est contrôlé avant d'être ajouté), plus ceux qu'un `include!` fait entrer ; les fichiers ignorés ne sont pas lus.
6. **Noms entre guillemets d'un manifeste.** Ils sont lus et décodés, plus refusés (le refus du script compensait une lecture qui ne savait pas les décoder).
7. **Codes d'erreur.** `dev.conformity.violations`, `dev.conformity.read_failed`, `dev.crate_map.generate_failed`, `dev.spec_index.generate_failed`.
8. **Raccords, exceptions de fichiers à LT4.** LT4 régénère par ses commandes `docs/architecture/crates.md`, `docs/specs/README.md` et l'index de `docs/specs/core.md` ; il remplace les mentions des scripts retirés par `tools/check.sh conformity` ou `dev.conformity.check` dans l'en-tête de `tools/crates.tsv`, le commentaire de porte des `crates/*/Cargo.toml`, `docs/agents/architecte.md`, `docs/agents/conformite.md`, `docs/regles/01-lire-specifier-concevoir.md`, `04-stack-imposee.md`, `07-conventions-rust.md` et `docs/plan/plan-action.md` ; il retire l'alias de `bench/prep-ecs` qui contournait `&'static mut` (A6). Les fichiers de `.claude/` qui nomment le script se mettent à jour par l'agent qui conduit le chantier, pas par le lot.
9. **Une seule passe sur le dépôt** (DEC-080, mémoire). Le contrôle lit chaque fichier une fois, le sert à toutes les sections qui le lisent, puis le rend : aucun cache de tout le dépôt (relevé de LT4 : pic de 63 Mio à 30 Mio et contrôle deux fois plus rapide ; le pic ne grandit plus avec le dépôt, il est borné par les fils de lecture, un par cœur lu, et ce que chacun lit en même temps ; la vitesse passe avant : on ne réduit pas les fils pour gagner de la mémoire) ; chaque section dit quels fichiers elle lit et reçoit chacun dans la même passe ; les sections qui ont besoin d'une vue d'ensemble (porte, structure) gardent seulement ce qu'elles en retirent. La liste des sources du programme (empreinte du statut 3) vient de la même liste de git.
10. **Les gabarits nomment le moteur étudié.** Les gabarits de `tools/conformity/templates/` portent le texte des fichiers produits (§15.7) : comme `vocabulary_patterns.rs`, ils sont exemptés de la règle « Nos noms » (`docs/regles/07-conventions-rust.md` cite ce point).
11. **Le contrôle pendant une mesure.** Le nombre de fils de lecture est un réglage, `dev.conformity.threads` (défaut 0 : un par cœur lu) ; le manuel dit de le mettre à 1 pendant qu'un banc tient la machine. Le contrôle ne lit pas un sous-module git (le dépôt n'en a aucun) : le manuel le dit dans ses limites, avec les trois racines refusées seulement en début de mot et les mots anglais courants refusés à tort. Le nombre de fichiers qu'un fil prend à la fois (`FILES_PER_BATCH`, 8) est une constante du code, pas un réglage : il ne change rien à ce que trouve le contrôle, seulement la façon de partager le travail (assez peu pour que les fils finissent ensemble, assez pour que la prise ne coûte rien).
12. **Ce que la relecture des corrections de LT4 a réglé.** Un `allow`, un `expect` sans raison, ou un `cfg_attr` qui en porte un, donné comme premier élément du contenu d'un appel de macro (`nom!` suivi de crochets, de parenthèses ou d'accolades) est refusé comme l'attribut qu'il deviendra : ce premier élément se lit comme un attribut quand ses arguments sont des noms de lints ou une raison, et un élément après une virgule se lit comme un appel (`assert_eq!(a, expect(&b))`, où `expect` est une fonction, reste admis) ; le premier élément est le nom suivi de son groupe d'arguments, et il s'arrête à la fin du contenu, à `,`, `;` ou `=>` (un jeton qui suit, comme dans `m![allow(dead_code); fn g() {}]`, n'empêche jamais le refus) ; un mot-clé devant `!` (`if`, `while`, `match`, `return`, `break`, `in`, `yield`) n'est pas un nom de macro ; un appel seul en tête dont le nom et les arguments ressemblent à un lint (`assert!(expect(x))`) est refusé comme tel, limite que le manuel écrit ; un groupe entre crochets qui ne suit pas `nom !` (un tableau, un index) n'est pas visé. Un `cfg_attr` donné à une macro qui porte un `path = "…"` est refusé comme le `#[path]` qu'il deviendra. Le manuel ne dit pas qu'un contrôle à un fil ne prend aucun cœur : il en prend un. Le manuel renvoie à la liste du code des mots que le vocabulaire refuse où qu'ils soient (il ne peut pas les écrire : le vocabulaire les refuse aussi dans `docs/manual/`), et dit que des mots anglais courants y figurent ou les contiennent.

### Amendement 16 (2026-11-26, validé par DEC-233 et DEC-236)

Ce que l'écriture de LT5 (le contrôle des valeurs en dur, `dev.settings_coverage.check`, les réglages `dev.*`) a montré, et ce que `reglages.md` amendement 19 lui demande avant sa fusion. Le mainteneur : « je veux pas de valeurs en dur » ; LT5 n'est fusionné qu'après les lots `levee-*` (DEC-236, `reglages.md` amendement 19 point 6).

1. **Les réglages `dev.*` ont leur lot : LT5.** Il les déclare dans `xtask/src/settings.rs` (sept ensembles, portée `global`), résolus par `t3dd_settings` à chaque appel (défaut, `settings/project.toml` à la racine, arguments de l'appel), ce que le §15 renvoyait à « plus tard en P1 ». Restent : `dev.module_presence.*`, à LT6 qui crée la commande ; `dev.conformity.threads`, que `xtask` résout et passe à `conformity-check` par `--threads` (le programme ne dépend de rien du moteur, §15.7) ; `dev.bench.cooldown_seconds`, déclaré, que `bench-runner` lit encore par `T3DD_BENCH_COOLDOWN_SECONDS` : `levee-tooling` le lui passe depuis la valeur résolue.
2. **Ce que LT5 a choisi, consigné** (rapport de LT5) : `dev.hardcoded.check` prend deux arguments facultatifs, `allowed_literals` et `paths` ; un argument qui porte un réglage est facultatif (absent : la valeur du projet ou le défaut ; cela remplace l'amendement 14 point 11) ; codes `dev.hardcoded.literals_refused`, `dev.hardcoded.read_failed`, `dev.settings_coverage.incomplete`, `dev.settings.project_file_invalid` ; rapport `t3dd.settings-coverage.v1`, écrit par création exclusive ; dépendances de `xtask` : `t3dd_settings`, `t3dd_reflect`, `t3dd_collections` (aucune version neuve) ; le point « jeu » de la couverture est écrit par LT6, qui attend `core-L7` et `commandes-L6`.
3. **Reprise de LT5, sur sa branche, avant les lots de levée** (ils lancent le contrôle depuis son arbre, `paths` sur leurs fichiers) : (a) l'admission de `reglages.md` amendement 19 point 1 (indices, décalages et largeurs d'une opération de bits même en décimal, base d'une conversion), point 5 (corps des `macro_rules!` lus), points 7 et 10 (constantes `Setting default (<clé>):` et `Setting bound (<clé>):`), point 9 (une constante `Fixed` de limite nommée dans un attribut de réglage) ; (b) la liste des constantes `Setting default` et `Setting bound` et la jointure du point 16 (`unverified_setting_constants` tant que le jeu n'existe pas) ; (c) dans l'étape `settings-no-default`, la lecture du graphe sans options qui refuse `toml_edit` et `toml_parser` (`reglages.md` amendement 19 point 25) ; (d) le commentaire d'en-tête de `crates/t3dd_settings/tests/commands_coverage.rs` passe à `levee-settings`, qui tient ce fichier.
4. **Le contrôle couvre ensuite l'outillage.** Le défaut de `dev.hardcoded.paths` (`crates/*/src`) laisse hors du contrôle `xtask/src`, `tools/*/src`, `bench/*/src` et `examples/*/src`, alors que la règle n°4 vaut pour les outils et les bancs. Après la fusion de LT5, le lot `levee-tooling` lève leurs refus (par exemple `FILES_PER_BATCH` de `tools/conformity`, point 11 de l'amendement 15 : une valeur qui ne change que le partage du travail est un réglage, `reglages.md` amendement 19 point 11) et étend le défaut à ces dossiers. Il ne retient pas la fusion de LT5.
5. **Ce que la reprise de LT5 a ajouté, consigné** (rapport de la reprise, `3b2546b2`) : la commande `dev.bare_graph.check {package, refused}`, qui lit le graphe sans options (`cargo tree --no-default-features`) et que l'étape `settings-no-default` appelle sur `t3dd_settings` avec `toml_edit` et `toml_parser` refusés (point 3c), codes `dev.bare_graph.refused_found` et `dev.bare_graph.read_failed` ; la raison de refus `setting-constant-not-public` (une constante `Setting default` ou `Setting bound` doit être publique pour que la façade la nomme) ; le point 4 du rapport `t3dd.settings-coverage.v1` (la jointure des constantes de réglage, `unverified_setting_constants`) ; quatre réglages de l'outil, déclarés dans `xtask/src/settings.rs` avec les défauts qu'avaient les constantes : `dev.build_time.trials` (5), `dev.build_time.failed_log_lines` (20), `dev.build_time.log_read_chunk_bytes` (8 192) et `dev.check.tail_lines` (20). Les défauts textes de `bench_runner` que lisent les réglages `dev.bench.*` vont à `levee-tooling`.
6. **Ce que les lots de levée demandent au contrôle, à reprendre sur la branche de LT5 avant sa relecture** : (a) le numéro écrit d'une variante est admis quand la documentation de l'énumération commence par `Fixed (<sorte>):` (`reglages.md` amendement 19 point 31), par la même voie que pour une constante ; (b) un chemin donné à la main dans `paths` écarte `tests/` et le code de test comme le passage par défaut (`levee-math` : `paths` sur le dossier d'une crate lisait `tests/` et y refusait des nombres que §3.15 admet) ; (c) le contrôle prend la racine du dépôt du dossier courant et refuse un chemin absolu : le manuel dit comment contrôler un autre arbre de travail ; (d) la liste des constantes `Setting default` et `Setting bound` les nomme par leur module, alors que la déclaration les lira par la réexportation à la racine de la crate : la jointure du point 16 compare la constante, pas le chemin écrit. (e) À `levee-tooling`, après la fusion de LT5 : une étape nommée `build-settings` de `tools/check.sh`, que la CI appelle à chaque porte, recompile et rejoue les tests des crates qui lisent un réglage de build numérique (`reflect.pattern.*`, `scene.query.ancestor_window`, `profiling.zone_text_max_bytes`, ceux de `t3dd_command`) avec une valeur autre que le défaut, prise dans leurs bornes ; raison : sans elle, l'effet d'un réglage de build n'est vérifié qu'à la main (relevé par la conformité de `levee-reflect`), alors que chaque réglage lu a un test où sa valeur change ce qu'il règle.

### Amendement 17 (2026-11-27, validé par DEC-233)

Trouvé en rejouant l'étape `web-target` sur `develop` : elle échoue depuis qu'une crate de macros
(`t3dd_reflect_macros`, pour lire une règle des noms à un seul endroit) dépend de `t3dd_base`.
`t3dd_base` est alors compilée deux fois dans cette étape : pour le navigateur, et pour la machine qui
construit, où son horloge prend à bon droit celle du système ; l'analyse du web jugeait cette seconde
compilation avec ses listes et refusait trois appels qui ne tournent jamais dans un navigateur.

1. **Les listes du web ne jugent que ce qui tourne sur le web**, sans aucune permission dans le code
   (la règle « aucun `#[allow]` » reste entière, et une attente `#[expect]` posée à demeure ne serait
   jamais remplie hors de cette étape) : l'analyse du web dit à la compilation qu'elle est l'analyse du
   web, par une condition de compilation à elle (`t3dd_web_analysis`, déclarée une fois pour l'espace de
   travail, que rien d'autre ne pose) ; le code d'une crate de la sélection que la condition de `core.md`
   exclut de la cible web porte, sous ces deux conditions réunies, une attente écrite avec sa raison
   (`#[expect(…, reason = "…")]` : ce chemin n'est jamais compilé pour le navigateur), là où il appelle
   ce que les listes refusent. Dans `t3dd_base` : l'horloge monotone et la date, du côté de l'hôte.
   Hors de l'analyse du web, l'attribut n'existe pas ; sur la cible web non plus, et ces appels y restent
   refusés ; une attente qui ne serait plus remplie (l'appel retiré) arrête l'étape : l'analyse du web
   refuse aussi les attentes non remplies, que le format de messages qu'elle lit laisserait passer en
   simple avertissement. Le manuel de l'étape dit comment écrire ce code d'hôte.
2. **L'étape `web-target` ne tourne que nommée** (§15.9) : une fusion ne la voyait pas. L'agent qui
   conduit le chantier la rejoue sur `develop` après chaque fusion, avec le contrôle complet.

3. **Trouvé par ce lot, pour l'outillage** : sous le format de messages que lit `dev.target.check`, aucun
   avertissement n'arrête ses deux étapes (la compilation et l'analyse, pour iOS, Android et le web),
   alors que le contrôle ordinaire les refuse : à fermer par `levee-tooling`.

4. **Relevé par la conformité courte du lot, pour l'outillage** : (a) rien n'oblige encore une attente
   posée sur les listes du web à porter aussi la condition « pas sur la cible web » : écrite sous la
   seule condition de l'analyse, elle ferait taire le refus sur le web lui-même, et seule une relecture
   le verrait. Le contrôle de conformité refuse une telle attente : `levee-tooling`. (b) Le refus d'une
   attente non remplie vaut pour toute attente d'une crate analysée, pas seulement celles posées sous
   la condition : le manuel de l'étape le dit. (c) `levee-tooling` possède `xtask/**` : il part de
   `develop` après la fusion de `base-horloge-hote`.

Lot : `base-horloge-hote` (`crates/t3dd_base/src/time.rs`, `src/wall.rs` ; `xtask/src/features.rs`
pour la condition que l'analyse pose, avec son test ; le `Cargo.toml` de l'espace de travail pour la
déclarer) ; il passe quand `tools/check.sh web-target` et `tools/check.sh` passent.

### Amendement 18 (2026-11-28, validé par DEC-233)

Demandé par `gpu.md` amendement 2 (ligne 23, §13.6 ; DEC-246 (f) et (g)) : les crates-frontière de la
carte graphique prouvent « zéro allocation sur le chemin d'une image » par des essais qui comptent les
allocations, et ces essais ne peuvent pas tourner avec les assertions de mise au point : la
bibliothèque qui parle à la carte y vérifie chaque message, et cette vérification alloue.

1. **Une étape de plus dans `tools/check.sh` : `bridge-alloc`**, par défaut. Elle lance les essais
   d'allocation des crates-frontière sous un profil à elle, `bridge-alloc`, déclaré dans le
   `Cargo.toml` de l'espace de travail : le profil des essais, sans les assertions de mise au point.
   Les essais ordinaires (`test`, `test-all-features`) gardent ces assertions : chaque message envoyé
   à la carte y reste vérifié. La table des étapes du §15.8 gagne la ligne : `bridge-alloc`, défaut,
   « les essais d'allocation des crates-frontière, profil `bridge-alloc` », job « lints, tests,
   documentation (trois systèmes) ».
2. **Sans carte, l'étape ne prouve rien et le dit** : ses essais qui demandent un appareil disent
   « skipped » et l'étape passe. C'est le cas des machines hébergées de la CI. **La preuve est tenue
   par le contrôle complet d'avant fusion, sur une machine qui a une carte**, et le rapport de chaque
   lot d'une crate-frontière dit sur quelle machine elle a été tenue. Une étape qui passerait sans
   avoir rien lancé sur une machine qui a une carte est un défaut : l'étape dit combien d'essais ont
   tourné et combien ont été sautés.
3. **Qui écrit quoi.** L'étape de `tools/check.sh` et le profil du `Cargo.toml` racine : la seconde
   partie de `metal-pont-L1` (P2), en dernier, dans un commit à part, après la fusion de `core-LT5`
   qui tient ce script. La ligne de `.github/workflows/ci.yml` et la ligne de `--help` vérifiée par
   les essais de l'outil : `levee-tooling`, qui possède ces deux fichiers après `core-LT5` ; si
   `metal-pont-L1` fusionne après `levee-tooling`, il écrit aussi la ligne de la CI, dans le même
   commit que l'étape.
4. Aucun coût pour qui ne touche pas une crate-frontière : l'étape ne construit que ces crates, et
   seulement leurs essais d'allocation.

### Amendement 19 (2026-11-28, validé par DEC-233)

Ce que la conformité finale de `core-LT5` fait dire à ce design. Lot : `core-LT5`.

1. **Le nombre de fils du contrôle des valeurs en dur est un réglage** : `dev.hardcoded.threads` (entier ; défaut 0 : un fil de lecture par cœur lu ; ≥ 0 ; jamais plus de fils que de lots de fichiers ; sources : défaut, projet, session ; prise d'effet : prochain appel), déclaré comme `dev.conformity.threads`. `dev.hardcoded.check` le reçoit par son argument `threads` (défaut : ce réglage), et la jointure des constantes de `dev.settings_coverage.check`, qui lit par le même lecteur, le suit. Le manuel dit de le mettre à 1 pendant qu'un banc tient la machine. Le §15.4 (« sur les cœurs de la machine ») se lit ainsi.
2. **L'étape `settings-coverage` redevient un seul appel, sans logique.** `dev.settings_coverage.check` reçoit un argument `write_report` (booléen ; défaut : le réglage `dev.settings_coverage.write_report`, défaut `true` ; sources : défaut, projet, session ; prise d'effet : prochain appel). À `false`, la commande n'écrit aucun fichier : son résultat porte tout ce que le rapport daté porte, sans chemin de rapport. L'étape de `tools/check.sh`, donc la CI, l'appelle avec `write_report` à `false` : plus de dossier temporaire ni de piège de signal dans le script, rien sur le disque (DEC-131), et une interruption arrête le script comme pour toute autre étape. Le rapport daté s'écrit quand la commande est appelée pour un rapport de chantier. Effacer le dossier depuis Rust n'est pas retenu : un processus interrompu par un signal ne lance pas ses destructeurs, et y poser un gestionnaire demande un `unsafe` ou une dépendance de plus ; ne rien écrire coûte moins qu'écrire puis effacer.
3. **Ce que le contrôle des valeurs en dur fait, consigné.** (a) La raison de refus `constant-without-phrase` (une constante d'un seul littéral qui ne dit pas ce qu'elle est) s'ajoute aux raisons du §15.4. (b) Le lecteur saute tous les attributs, pas seulement ceux de déclaration : un nombre dans un attribut dit un format, une sélection de compilation ou une déclaration, jamais une valeur de comportement lue pendant l'exécution (`reglages.md` §3.15 se lit ainsi). (c) Un flottant dont la valeur est celle d'un entier de la liste admise est admis comme cet entier. (d) L'en-tête de `crates/t3dd_settings/tests/commands_coverage.rs` et la raison de son `#[ignore]` sont écrits par `core-LT5` (l'amendement 16 point 3 (d), qui les donnait à `levee-settings`, se lit ainsi). (e) La couverture lance son test avec les options de l'étape `test-all-features` : elle ne recompile rien de plus.
4. **Le manuel est comparé à ce qu'il décrit.** En plus de la table des réglages, un test compare la table des commandes de `docs/manual/workspace-tools.md` au catalogue de l'outil, et un test compare sa table des étapes à celles que `tools/check.sh` liste : une commande ou une étape ajoutée, retirée ou renommée sans le manuel fait tomber le test. Un texte du manuel nomme un réglage sans recopier sa valeur hors de la table que le test vérifie (`reglages.md` amendement 19 point 59 (d)).
5. **Une borne d'un réglage des bancs s'écrit une fois**, dans `bench/shared`, et l'outil la lit : celle de `dev.bench.thermal_pressure_limit` comme celles déjà publiées (`listed_processes`, `poll_seconds`, la limite de charge) ; chacune porte sa phrase `Setting bound (dev.bench.<clé>):`. La description de ce réglage dit son sens sur chaque système que `bench/shared` lit, pas sur un seul (DEC-148).

### Amendement 20 (2026-11-28, validé par DEC-233)

Ce que l'écriture de `levee-tooling` fait dire à ce design (124 des 128 refus levés ; six arrêts de l'auteur). Lot : `levee-tooling`.

1. **Le manuel des outils est au lot** : `docs/manual/workspace-tools.md`, que des tests comparent au code (amendement 19, point 4). Le lot y écrit le défaut étendu de `dev.hardcoded.paths`, l'étape `build-settings`, les réglages neufs du point 2, le fait qu'un avertissement fait échouer `dev.target.check`, et l'identifiant `web-expectation-unguarded`.
2. **Les quatre refus qui restent sont des réglages à déclarer**, chacun avec son défaut, ses bornes et sa description, là où sa famille se déclare : `FILES_PER_BATCH` et `HEADER_STEM` dans `dev.conformity.*` ; `SAME_LEVEL_PERCENT` et `DEFAULT_CLOCK_STEP_CHANGES` parmi les réglages des bancs, déclarés une fois dans `bench/shared`, que l'outil lit (amendement 19, point 5). Les noms des réglages sont ceux de l'auteur, dits dans son rapport et consignés ici à la fusion.
3. **Fichiers donnés au lot, pour ces seules lignes** : l'en-tête de `tools/clippy-web/clippy.toml` (il dit que la compilation d'hôte d'une crate du web est jugée aussi) ; dans chaque banc de `bench/` qui lit `DEFAULT_CLOCK_STEP_CHANGES` ou un défaut de `bench_runner` écrit en texte, la ligne qui le lit (dont le test de `bench/prep-memoire/src/main.rs`) ; l'étape nommée `bench` de `tools/check.sh` passe sur chaque banc touché.
4. **`dev.bench.cooldown_seconds` passé à `bench-runner` sort de ce lot.** Aucune commande de l'outil ne lance un banc : le réglage est déclaré, mais les bancs lisent le repos par leur variable du côté machine (`T3DD_BENCH_COOLDOWN_SECONDS`). Deux voies, laissées au mainteneur : une commande `dev.bench.run` qui lance un banc avec les réglages `dev.bench.*` résolus (un lot à elle), ou le retrait de la déclaration. D'ici là rien ne change, et la description du réglage dit par où les bancs le lisent.
5. **La ligne de la CI de l'étape `bridge-alloc`** reste au lot de la carte graphique qui crée l'étape (amendement 18), tant que ce lot n'est pas fusionné.

### Amendement 21 (2026-11-29, validé par DEC-233)

Ce que la reprise de `levee-tooling` fait dire à ce design (zéro refus avec le défaut étendu ; deux arrêts de l'auteur). Lot : `levee-tooling`.

1. **Les réglages neufs, consignés** (amendement 20, point 2) : `dev.conformity.files_per_batch` (entier ; défaut 8 ; au moins 1 ; argument `--files-per-batch` du programme) ; `dev.conformity.header_stem_chars` (entier ; défaut 3 ; de 0 au maximum ; `--header-stem-chars`) ; `dev.bench.same_level_percent` (entier ; défaut 10 ; de 0 à 100 ; variable `T3DD_BENCH_SAME_LEVEL_PERCENT` ; il range les cœurs en niveaux pour la limite de charge, et c'est un argument de la série) ; `dev.bench.clock_step_changes` (entier ; défaut 1 000 ; au moins 1 ; variable `T3DD_BENCH_CLOCK_STEP_CHANGES`, lue par les bancs dans chaque processus d'un lancement). Sources : défaut, projet, session ; prise d'effet : prochain appel.
2. **L'étape `build-settings` se joue aux deux bornes** (remplace, à l'amendement 16 point 6 (e), « avec une valeur autre que le défaut, prise dans leurs bornes »). L'outil ne sait pas choisir une telle valeur : les bornes d'un réglage de build sont des expressions de sa crate. La variable d'un réglage de build accepte donc deux mots, `least` et `most`, que le lecteur de `t3dd_base` résout à la borne basse et à la borne haute du réglage, à la compilation, sans rien coûter à l'exécution. La commande `dev.build_settings.check` (`control`) rejoue les tests de chaque crate qui lit un réglage de build numérique, toutes ses variables à `least`, puis toutes à `most` : l'une des deux diffère du défaut dès que la plage n'est pas un point. L'étape nommée `build-settings` de `tools/check.sh` est ce seul appel, et la CI l'appelle à chaque porte. Fichiers en plus, pour ces seules lignes : le lecteur des réglages de build de `crates/t3dd_base/src/` et son test. Un test d'une autre crate qui ne tient pas à une borne suppose le défaut : l'auteur ne le corrige pas, il le liste, et le lot de cette crate le reprend avant la porte.
3. **Les bancs déclarent toutes les lints de l'espace de travail.** Depuis `base-horloge-hote`, l'espace de travail déclare la lint `unexpected_cfgs` (les conditions de compilation connues) ; aucun banc ne la déclarait, et `dev.bench.check` refusait les 38 projets : l'étape nommée `bench` échouait sur `develop`. La règle du contrôle ne change pas (un banc n'hérite pas des lints : il les écrit toutes) : la ligne est ajoutée à chaque manifeste de banc, telle que l'espace de travail la déclare. Fichiers en plus : cette ligne dans chaque `bench/*/Cargo.toml`. `tools/check.sh bench` repasse sur les 38 projets avant la fusion.
4. **À `core-LT6`** : la vérification croisée de la couverture des réglages laisse dix-sept constantes `dev.*` des outils et des bancs « non vérifiées » ; le test de couverture lira les déclarations de `xtask` avant que cette vérification devienne bloquante.

### Amendement 22 (2026-11-29, validé par DEC-233)

Ce que la première exécution de l'étape `build-settings` fait dire à ce design (`levee-tooling`, `18e705e8` : la commande trouve onze réglages de build dans sept crates ; trois crates passent aux deux bornes, quatre non). Lots : `levee-tooling`, `build-aux-bornes`.

1. **Les bornes des réglages de build d'une crate s'atteignent ensemble.** `t3dd_reflect`, ses quatre variables à `most`, ne compile pas : la crate refuse elle-même la combinaison (la pile demandée dépasse `reflect.pattern.stack_room_bytes` à sa propre borne haute). Une borne qu'aucune combinaison ne peut atteindre est fausse : la crate revoit ses bornes pour que « tout à `least` » et « tout à `most` » compilent ; la commande ne change pas (jouer chaque variable seule cacherait les combinaisons). Écarté : jouer chaque variable seule, les autres au défaut.
2. **Un test tient à toute valeur de build.** Six tests supposent le défaut : dans `t3dd_ecs` (`one_walk_serves_every_type`, `the_answers_by_key_are_those_of_a_walk_per_type` : une profondeur de références assez grande), dans `t3dd_profiling` (`the_zone_text_length_is_its_build_setting`, `the_zone_call_stack_depth_is_its_build_setting` : ils relisent la variable comme un entier, alors qu'elle peut porter `least` ou `most`), dans `t3dd_topology` (`probe_loop_stops_at_threshold`, `throttle_probe_detects_injected_slowdown` : assez de morceaux). Chacun est repris pour garder ce que son nom dit à toute valeur dans les bornes.
3. **La commande rejoue aussi les tests d'une crate qui compile le fichier d'une autre** (`t3dd_reflect_macros` compile le fichier des motifs de `t3dd_reflect` : ses tests sont rejoués avec les mêmes variables).
4. **Le lot `build-aux-bornes`** (neuf, après la fusion de `levee-tooling`) écrit les points 1 à 3 ; `tools/check.sh build-settings` passe à sa fin, avant la porte de P1. D'ici là l'étape, qui ne tourne que nommée, échoue, et le dit.

### Amendement 23 (2026-11-29, validé par DEC-233)

Ce que la conformité courte de `levee-tooling` fait dire à ce design (« conforme après retouches » : trois majeurs, dix mineurs). Lot : `levee-tooling`.

1. **Le défaut de `dev.hardcoded.paths`, tel qu'il est** (précise l'amendement 16 point 4, qui nommait `tools/*/src`, `bench/*/src` et `examples/*/src`) : `crates/*/src`, `xtask/src`, `tools/*/src` et `bench/shared/src` : le lot écrit `tools/*/src` à la place de `tools/conformity/src` (aucun refus de plus aujourd'hui, et un outil neuf entre au contrôle sans qu'on y pense). `examples/*/src` y entre aussi si le contrôle n'y trouve aucun refus ou une poignée, que le lot lève alors ; sinon l'auteur donne le compte, et un lot à part les lève. Les sources des dix-sept bancs (`bench/*/src`, hors `bench/shared`) restent hors du défaut : les lever est une question posée au mainteneur (les bancs ne sont pas le moteur, mais DEC-236 ne tolère aucune liste) ; d'ici sa réponse le manuel dit ce que le contrôle lit et ne lit pas. Les tables du §15.12 et de `reglages.md` §9 prennent ce défaut à la fusion du lot.
2. **Un réglage des bancs dit par où il est lu** (corrige l'amendement 21 point 1) : `dev.bench.clock_step_changes`, comme `dev.bench.cooldown_seconds`, est lu par les bancs par sa variable du côté machine ; aucune commande ne leur passe aujourd'hui la valeur du fichier du projet, et une valeur écrite là resterait sans effet sans que rien le dise. La description de chacun le dit en toutes lettres, et sa source déclarée est celle que le code tient. La commande `dev.bench.run`, qui lance un banc avec les réglages `dev.bench.*` résolus, donne leur lecteur à ces réglages : lot `outils-lancer-un-banc` (neuf).
3. **La tête d'une étude est ce qui précède sa première section** (remplace « les quatorze premières lignes ») : une ancienne référence y est refusée ; au-delà, elle est dans le corps d'une section, où la règle ne la visait pas. Aucune étude du dépôt ne change de verdict ; le corpus garde un cas refusé dans la tête et un cas admis juste après la première section.
4. **Fichiers en plus, pour ces seules lignes** : la réexportation des deux mots dans `crates/t3dd_base/src/lib.rs` ; l'import et le champ publié de `bench/prep-temps-rationnel` ; le commentaire de `bench/prep-memoire/kernels`.
5. **Retouches** : la sonde de `bench/prep-commandes-common` refuse une valeur fausse de sa variable au lieu de la taire ; la branche que rien n'atteint dans `bench/shared/src/lib.rs` est retirée ; la borne basse de `dev.conformity.files_per_batch` s'écrit une fois ; le manuel dit ce que `dev.hardcoded.check` lit aujourd'hui, et ne recopie aucune borne hors de la table que le test compare ; plus aucun nom de lot ni numéro d'amendement dans les commentaires neufs.
6. **Le facteur de la règle du bruit est un réglage** (DEC-236 : un choix du projet n'est ni une loi des maths, ni un format, ni une norme, ni une structure ; la sorte `standard` ne lui allait pas) : `dev.bench.noise_iqr_permille` (entier, en millièmes, comme ses voisins du côté machine ; défaut 2 000, soit deux fois l'écart interquartile, la valeur d'aujourd'hui ; au moins 1 ; variable `T3DD_BENCH_NOISE_IQR_PERMILLE`), lu une fois par processus ; la constante publique devient une fonction, que le seuil, les textes de la règle et les bancs qui redisent la règle avec leurs mots appellent (ces seules lignes des bancs sont au lot) ; chaque résultat publie déjà la règle avec son facteur, donc un rapport dit toujours par quelle valeur ses verdicts sont lus. Aux valeurs par défaut aucun verdict ne change. `ONE_STEP_FACTOR` reste fixe : c'est le milieu entre un pas d'horloge et deux.

### Amendement 24 (2026-11-29, validé par DEC-233)

Ce que les retouches de `levee-tooling` ont compté (`6b599a24`). Lots : `levee-tooling`, `levee-exemples`.

1. **Le défaut final de `dev.hardcoded.paths`** : `crates/*/src`, `xtask/src`, `tools/*/src`, `bench/shared/src` (zéro refus) ; les tables du §15.12 et de `reglages.md` §9 le prennent à la fusion du lot.
2. **Les exemples** : le contrôle trouve dix refus dans `examples/p0-profilage/src/main.rs` : cinq se lèvent par une phrase, cinq demandent un choix (une pause de 10 ms à passer en option du programme ; quatre défauts de la ligne de commande à déclarer). Le lot `levee-exemples` (neuf) les lève et ajoute `examples/*/src` au défaut : un exemple est un modèle que les auteurs de jeux recopient, il tient la règle n°4 comme le moteur. Tout exemple fusionné ensuite (`examples/p1-settings-host`, `examples/p1-simulation`) passe le contrôle avec ce chemin avant sa fusion.
3. **Les bancs** : 788 refus dans les sources de seize bancs (`bench/*/src` ; aucun dans `bench/shared`), et 1 034 de plus dans leurs sous-projets (`bench/*/*/src`). Les lever est une question posée au mainteneur ; d'ici sa réponse ils restent hors du défaut, et le manuel le dit.
4. **À juger par la relecture du lot** : le test qui compare le manuel au code admet la ligne de famille `dev.bench.*` pour tout réglage de la famille ; retirer du manuel la ligne d'un réglage neuf ne le fait pas échouer.

### Amendement 25 (2026-11-29, validé par DEC-233 et DEC-253)

Ce que `ecs.md` amendement 31 point 36 (les motifs préparés à la compilation) fait dire à ce
design. Lots : `reflect-motifs-a-la-compilation`, `build-aux-bornes`.

1. **Les bornes de `t3dd_reflect` s'atteignent ensemble parce que trois de ses quatre
   réglages de build disparaissent** (remplace, à l'amendement 22 point 1, « la crate revoit
   ses bornes ») : il reste `reflect.pattern.program_capacity`, que rien à l'exécution ne
   lit ; « tout à `least` » et « tout à `most` » compilent. C'est le lot
   `reflect-motifs-a-la-compilation` qui le fait, plus `build-aux-bornes`. La commande
   `dev.build_settings.check` trouve trois réglages de build de moins.
2. **Le point 3 de l'amendement 22 reste** : `t3dd_reflect_macros` compile encore un fichier
   de `t3dd_reflect` (`src/pattern_tables.rs` : la déclaration de
   `reflect.pattern.program_capacity` et la forme des tables d'un motif) ; ses tests sont
   rejoués avec les mêmes variables.
3. **Le point 4 de l'amendement 22, corrigé** : `build-aux-bornes` écrit le point 2 (les six
   tests de `t3dd_ecs`, `t3dd_profiling` et `t3dd_topology`) et le point 3 ;
   `tools/check.sh build-settings` passe quand les deux lots sont fusionnés ; le second
   fusionné le constate, avant la porte de P1.

### Amendement 26 (2026-11-29, validé par DEC-254)

La réponse du mainteneur sur les nombres en dur des bancs (remplace le point 3 de l'amendement 24). Lot : `levee-exemples`.

1. **Tout banc neuf passe le contrôle** : le défaut de `dev.hardcoded.paths` gagne `bench/*/src` et `bench/*/*/src`. Un banc écrit à partir du 2026-11-29 n'a rien à déclarer pour être lu : ses paramètres d'expérience sont des options de son programme ou des réglages déclarés.
2. **Les seize bancs préparatoires restent tels quels** : un réglage neuf, `dev.hardcoded.excluded_paths` (liste de chemins, outil ; défaut : les seize dossiers de bancs présents dans `bench/` le 2026-11-29, nommés un par un, sans motif à étoile ; `bench/shared` n'y est pas), retire du contrôle ce qu'il nomme. Un chemin de cette liste qui n'existe plus est un refus, pour qu'elle ne garde rien de mort.
3. **La liste est fermée** : un essai de l'outil vérifie que tout dossier de `bench/` qui porte des sources est soit lu, soit l'un des seize ; un banc neuf ajouté à la liste fait échouer l'essai, qui dit de lever ses nombres. Aucun dossier hors de `bench/` n'y entre.
4. **Le manuel** (`docs/manual/workspace-tools.md`) dit quels bancs sont hors du contrôle et pourquoi ; le gabarit d'un banc (`docs/gabarits/banc.md`) dit qu'un banc neuf tient la règle n°4.
5. Les tables du §15.12 et de `reglages.md` §9 prennent le réglage neuf et le défaut final à la fusion du lot.

### Amendement 27 (2026-11-29, validé par DEC-233)

Ce que le premier tour de la relecture complète de `levee-tooling` fait dire à ce design (trois zones : aucun défaut grave, trois moyens dans les bancs, six faibles). Lot : `levee-tooling`.

1. **Un réglage de banc a ses deux bornes, les mêmes partout** : `dev.bench.clock_step_changes` gagne une borne haute déclarée, avec sa raison (la mémoire réservée d'avance et le temps de la lecture) ; `dev.bench.noise_iqr_permille` a la même borne haute dans le banc et dans l'outil. Une valeur hors bornes est refusée au départ du banc (statut 2), par son nom, avant l'attente d'une machine au repos et avant la compilation. Le test qui compare les bornes des deux côtés couvre ces deux réglages.
2. **Une mesure des compléments de `prep-memoire` admet les deux réglages neufs** : ni le facteur du bruit ni le nombre de lectures de l'horloge ne touchent au contrôle d'une machine au repos ; ils entrent dans la liste des réglages libres, et le test qui gardait ce refus à tort est corrigé.
3. **Un résultat ne publie que ce que le banc a employé** : `prep-frame-attente` et `prep-reglages-lecture` prennent le réglage commun comme défaut de leur propre nombre de lectures, si leur défaut ne change pas ; sinon ils gardent le leur et la doc les nomme. La sonde de `prep-ordonnanceur` garde son propre compte. La doc du réglage, le manuel et `bench/shared/README.md` disent quels bancs le lisent.
4. **La règle `web-expectation-unguarded` voit aussi les groupes** : une attente posée sur un groupe de lints qui contient l'un des lints du web est refusée comme l'attente du lint lui-même ; la liste des groupes est à part de celle que la commande passe au compilateur ; un cas au corpus.
5. **Une seule source dans `xtask`** : dire une ligne de suivi ; lancer une étape, lire sa sortie, arrêter puis attendre Cargo sur une erreur ; rattacher un fichier au membre le plus profond : chacune est une fonction commune. Le défaut d'un réglage de machine se lit d'une fonction publique de `bench/shared`, pas d'une copie.
6. **Le manuel et le code se suivent** : dans le test qui compare le manuel au code, la ligne de famille `dev.bench.*` ne couvre que les réglages qui sont aussi un argument d'une série ; les autres ont leur ligne, et la retirer fait échouer le test (répond au point 4 de l'amendement 24). Le manuel écrit les lignes de `dev.build_settings.check` comme le code les écrit. Un essai qui s'arrête net à une borne est dit comme tel, pas comme un échec de compilation.
7. **Les cibles mobiles sont rejouées avant la fusion** : un avertissement fait maintenant échouer `dev.target.check` ; l'étape `mobile-targets` est rejouée pour les cibles installées sur la machine, et son résultat est au rapport.
8. Retouches : les commentaires devenus faux (le nombre de caractères du nom d'un en-tête, devenu un réglage ; les variables qu'une série laisse de côté) et les points de style des trois rapports.

### Amendement 28 (2026-11-29, validé par DEC-233)

Ce que le second tour de la relecture complète de `levee-tooling` fait dire à ce design (aucun défaut grave, un moyen, trois faibles). Lot : `levee-tooling`.

1. **Le nombre de lectures de l'horloge propre à un banc a les deux bornes du réglage commun** (complète le point 1 de l'amendement 27) : `prep-frame-attente` et `prep-reglages-lecture` lisent leur propre nombre par une seule fonction publique de `bench/shared`, qui prend le réglage commun pour défaut et ses deux bornes ; une valeur hors bornes de leur variable est refusée au départ (statut 2), par son nom. Les deux blocs identiques d'aujourd'hui partent.
2. **Les textes disent le défaut d'aujourd'hui** : le README de chacun des deux bancs donne pour défaut la valeur du réglage commun, pas une constante.
3. **La raison d'une borne dit vrai** : celle de la borne haute du facteur du bruit ne promet pas ce que la règle ne fait pas (quand les deux écarts interquartiles sont nuls, la règle lit tout écart, quel que soit le facteur) ; celle de la borne haute des lectures de l'horloge dit sa mémoire dans la bonne unité.

### Amendement 29 (2026-11-29, validé par DEC-233)

Ce que la conformité finale de `levee-tooling` fait dire à ce design (conforme après retouches : aucun bloquant, deux majeurs, trois mineurs). Lot : `levee-tooling`.

1. **Un réglage ne déclare que les sources qui le donnent** (précise l'amendement 23 point 2) : `dev.bench.cooldown_seconds`, `dev.bench.clock_step_changes` et `dev.bench.noise_iqr_permille` se lisent du projet seulement (`sources = "project"`), dans le code et dans le manuel : aucun argument de commande ne les porte aujourd'hui. Le lot `outils-lancer-un-banc`, qui lance un banc par une commande, leur donnera la source « session » avec l'argument qui la porte.
2. **Les fiches des bancs disent le réglage** : là où une fiche de banc dit encore que le nombre de lectures de l'horloge est une constante et « pas un réglage », elle nomme le réglage commun `T3DD_BENCH_CLOCK_STEP_CHANGES`, son défaut et ses bornes. Exception de fichiers pour ce lot, ces seules lignes : `bench/prep-ecs/README.md`, `bench/prep-commandes-common/README.md`, `bench/prep-memoire/README.md`, `bench/prep-temps-rationnel/README.md`, `bench/prep-pistes/README.md`. Aucun résultat versé ne change.
3. **La porte et la commande rendent un seul verdict** : l'étape `conformity` de `tools/check.sh`, donc la CI, lit la valeur du projet de `dev.conformity.header_stem_chars` par la même voie que la commande `dev.conformity.check` : un réglage qui change ce que le contrôle trouve ne peut pas valoir d'un côté et pas de l'autre. Le manuel le dit.
4. **Retouches** : la doc du code qui recopiait en chiffres les bornes des réglages de banc renvoie à leurs constantes ; la sonde des commandes **signale** une valeur fausse (son banc parent l'a déjà refusée au départ) : l'amendement 23 point 5 se lit ainsi.
5. **Un seul verdict, sans build de plus** (arrêt de l'auteur, 2026-11-29 ; **remplace** le point 3) : `dev.conformity.header_stem_chars` ne se donne que par l'argument de la commande `dev.conformity.check` (`sources = "session"`) ; sans argument, la porte et la commande prennent le même défaut, donc rendent le même verdict, et une autre valeur se voit dans la commande tapée. L'étape `conformity` de `tools/check.sh` reste le programme de conformité seul, qui ne dépend de rien du moteur et tourne même sur un lot qui ne compile pas (§15.7). Écartés : l'étape qui passerait par `xtask` (elle ne tournerait plus sur un tel lot, et demande un build de plus) ; une seconde lecture du fichier du projet par le programme (deux voies pour une valeur). Le manuel le dit.

### Amendement 30 (2026-11-30, validé par DEC-233 après sa conformité)

Ce que le contrôle des specs du 2026-11-30 (sujet « commandes ») fait écrire à ce design : `pilotage-et-automatisation.md` §16 demande « Démarrer, arrêter, marquer une trace » (action) et « Analyser une trace en résumé » (lecture) ; aucune commande ni aucun lot ne les porte. Aujourd'hui, `profiling.status` (`core.md` §9) lit seulement ; l'enregistrement à la demande (§15.9) commence quand un profileur Tracy se connecte, ce que le moteur ne déclenche ni n'arrête : seule une personne qui a les outils de Tracy fait une trace, et aucun agent ne peut en lire une. Lot neuf : `profilage-traces`. **Repris en place le 2026-11-30 après sa conformité (point 12, neuf), puis une seconde fois le même jour après la seconde conformité (point 13, neuf).**

1. **Une trace à nous, en mémoire, bornée, à côté de Tracy.** Un build instrumenté (`profiling.instrumentation`, dans ses deux modes) porte un **enregistreur de trace** dans `t3dd_profiling`, à côté de `sink_inert`, `sink_tracy` et `sink_platform`. Il garde les zones processeur (site, fil, début, durée, profondeur), les marques de fin de frame, les tracés des cinq domaines (`ProfileDomain`) et les **marques** posées par commande. Tracy continue de tout recevoir comme aujourd'hui ; l'enregistreur ne dépend pas de sa connexion. Les zones de la carte graphique y entrent quand `GpuTimeline` reçoit leurs instants (le lot de P2 qui branche les instants de Metal), par le même chemin, domaine `gpu` : pas dans ce lot.
2. **Des tranches à un écrivain, sans verrou ni allocation pendant la trace** (repris le 2026-11-30 après la conformité, point 12). `profiling.trace.run` (une commande, jamais un système de la frame) réserve `max_bytes`, découpés en **tranches** de `profiling.trace.chunk_bytes`, et une table de `max_threads` places de fil. Un fil prend sa place à son premier événement de la trace, par un indice atomique : ni allocation, ni verrou ; un fil au-delà du compte n'est pas enregistré, et il est compté (`threads_over_limit`). Un fil **prend une tranche libre** quand la sienne est pleine, par un indice atomique sur la réserve des tranches : un fil chargé (le fil principal, un ouvrier très occupé) en prend autant qu'il lui en faut, un fil calme presque aucune, au lieu d'anneaux de taille égale. Quand la réserve est vide, `when_full` décide : `overwrite_oldest` (par défaut : un enregistreur de vol, qu'on exporte juste après l'à-coup qu'on veut voir) fait réécrire au fil **sa propre** tranche la plus ancienne ; un fil qui n'a encore aucune tranche perd alors ses événements, comptés (`lost`) ; `stop` arrête la trace (`profiling.trace_stopped {reason: full}`). Un événement a une taille fixe, écrit en mots `AtomicU64` : l'écrivain écrit, puis publie sa tête (`Release`) ; un lecteur (export, lecture) copie une tranche sous un contrôle de séquence et, si elle a été réécrite pendant la copie, **la compte perdue au lieu de la relire** (un écrivain rapide n'affame jamais le lecteur ; le nombre est rendu). **Le nom d'un site, en Rust sûr** : chaque site d'instrumentation a un `static` à lui, `SiteSlot { id: AtomicU32, info: &'static SiteInfo }` (nom, fichier, ligne : du texte statique) ; l'enregistreur tient une **table des sites** à capacité fixe, `OnceLock<Box<[OnceLock<&'static SiteInfo>]>>` (bibliothèque standard), allouée une fois au premier `profiling.trace.run` du processus à `profiling.trace.max_sites` places ; une place pèse `size_of::<OnceLock<&'static SiteInfo>>()`, soit **16 octets sur une cible de 64 bits** (l'état de `Once`, un mot de 32 bits là où la bibliothèque standard l'écrit sur le futex du système — Linux, Android, Windows — et un pointeur ailleurs, macOS et iOS compris ; plus la référence, alignée sur 8), 8 sur une cible de 32 bits ; 1 Mio au défaut (sources : le source de la bibliothèque standard, `std/src/sync/once_lock.rs`, les champs `once`, `value` et `_marker`, et `std/src/sys/sync/once/mod.rs`, le choix de l'écriture de `Once` par système, https://doc.rust-lang.org/src/std/sync/once_lock.rs.html et https://doc.rust-lang.org/src/std/sys/sync/once/mod.rs.html, lus le 2026-11-30 ; la bibliothèque standard ne garantit pas cette taille : l'essai `trace_site_table_bytes_said` la lit et `profiling.trace.status` rend les octets de la table). Au premier passage d'un site pendant une trace, son `id` vaut 0 : le fil tire le numéro suivant (`fetch_add` sur un compteur atomique), range `&'static SiteInfo` à cette place (`OnceLock::set`), puis pose le numéro dans le site (`compare_exchange` depuis 0) ; deux fils qui arrivent ensemble tirent deux numéros, le perdant laisse une place inutile, comptée (`site_slots_wasted`) ; une table pleine fait enregistrer le site sous le numéro réservé « sans nom », compté (`sites_over_limit`). L'événement porte le numéro (`u32`), jamais une adresse : aucun `unsafe`, aucune conversion d'entier en référence ; l'export lit la table. Le coût du premier passage d'un site : un `fetch_add`, un `OnceLock::set` et un `compare_exchange`, une fois par site et par processus (le numéro reste d'une trace à l'autre) ; ensuite, une lecture `Relaxed` du numéro. Le texte d'une marque est copié dans une table à part, bornée. **L'horloge, selon la répartition de DEC-228** (repris après la seconde conformité, point 13 (h)) : le **début** d'une zone est un instant que l'export compare entre fils (la ligne de temps de chaque fil), il se lit donc sur `MonotonicClock` (l'horloge standard, `std::time::Instant`, environ 17 ns par lecture sur la machine de mesure, `core.md` §3.3) ; la **durée** d'une zone est mesurée sur le fil qui l'a ouverte, elle se lit donc sur `ThreadStopwatch` (le chronomètre d'un fil, environ 1,3 ns par lecture, ni `Send` ni `Sync`, `core.md` §3.3), lancé à l'ouverture et lu à la fermeture. Par zone tracée : une lecture standard et deux lectures rapides, environ 20 ns au lieu d'environ 34 ns pour deux lectures standard (chiffres de `prep-memoire` D1, à reprendre par le banc du point 3, partie (c)) ; la fin d'une zone n'est jamais comparée entre fils, seulement déduite (début plus durée). Une marque, une marque de frame et un point de tracé sont des instants : `MonotonicClock`.
3. **Ce que coûte l'enregistreur quand aucune trace ne tourne.** Sans instrumentation : **rien**. L'enregistreur n'est pas compilé, et `tests/zero_cost.rs` s'étend à ses points d'entrée (même exécutable, octet pour octet). Avec instrumentation, sans trace : ni mémoire, ni fil, ni tâche ; chaque zone, tracé et marque de frame lit un mot atomique (`Relaxed`) et saute, comme le test de connexion du mode à la demande. La garde d'une zone grandit de 16 octets (l'instant de début et le chronomètre du fil, pris seulement quand une trace tourne et que le domaine de la zone est retenu ; point 2). **Ce coût se mesure par un banc nommé**, `bench/profilage-repos` (neuf, écrit au lot par l'agent de mesures, sur le modèle `opus`, DEC-084) : une zone vide en boucle serrée, dans un build instrumenté, (a) sans enregistreur compilé, (b) avec l'enregistreur au repos, (c) avec une trace qui tourne ; médiane et p99 par zone, séries selon DEC-103, sur la machine de mesure (Linux et Windows conçus sans être mesurés) ; résultat en JSON sous `bench/resultats/P1/`, avec la machine, la commande et le commit. **Règle** : aucun seuil (DEC-130) ; un écart de (b) sur (a) au-delà du bruit est un défaut de performance, corrigé avant la fusion du lot (DEC-080) ; (c) est publié. Pendant une trace : aucune allocation par événement (essai `recording_allocates_nothing`).
4. **Les commandes.** Domaine `profiling`, du socle (`commandes.md` §9.3). Elles sont déclarées par la façade, comme `profiling.status` (demande du point 8). Verbes déjà admis : `run`, `stop`, `add`, `list`, `status`, `export`, `read`, `trim`, `pause`, `resume`. Toutes rendent l'enveloppe `t3dd.result.v1`. Une marque porte un texte venu d'un appelant : il est marqué `untrusted` dans les résultats (PIL-9, DEC-152).

| Commande | Arguments | Résultat | Classe | Destructrice ? | Événements | Refus |
|----------|-----------|----------|--------|:---:|------------|-------|
| `profiling.trace.run` | `max_bytes?`, `max_threads?`, `when_full?` (défauts : les réglages du point 6), `seconds?` (s'arrête seule), `domains?` (les canaux : une liste des cinq `ProfileDomain`, tous par défaut ; point 12 (g)) | numéro de la trace, octets réservés, instant et frame de départ ; la trace remplacée, s'il y en avait une, et le fichier où elle est exportée | `control`, immédiate | **oui**, quand une trace gardée et exportée en entier est là : elle la remplace ; retour : le fichier exporté, que `profiling.trace.read {path}` lit (s'il a été remplacé depuis, sa version est dans la réserve, `backup.restore`) ; elle ne remplace jamais une trace pas exportée en entier (elle refuse, ci-contre) ; non sans trace gardée (point 13 (g)) | `profiling.trace_started` | `profiling.not_instrumented`, `profiling.trace_running`, `profiling.trace_not_exported` (une trace arrêtée, gardée et pas exportée en entier depuis son arrêt ; des exports entre marques qui, mis bout à bout, couvrent toute la trace comptent pour un export entier ; `hint_command` : `profiling.trace.export`, ou `profiling.trace.trim {discard: true}` qui en garde une copie), `profiling.trace_memory_refused` (réservation refusée, ou au-delà de la mémoire permise, `memory.allowed_bytes`), `invalid_arguments` (bornes) |
| `profiling.trace.stop` | — | événements gardés, réécrits, perdus ; durée ; fils, fils au-delà du compte ; sites au-delà de la table | `control`, immédiate | non : la trace reste gardée | `profiling.trace_stopped {reason, duration, events, lost}`, `reason` valant `command`, `seconds` (la durée de `run` atteinte), `full` (`when_full = stop`) ou `host_stopping` ; l'événement part aussi pour un arrêt seul | `profiling.not_instrumented`, `profiling.no_trace_running` |
| `profiling.trace.mark.add` | `label` (texte, au plus `profiling.trace.mark_max_bytes` octets) | numéro de la marque, instant, frame | `control`, immédiate : l'instant est celui de l'appel | non | — | `profiling.not_instrumented`, `profiling.no_trace_running`, `profiling.trace_marks_full`, `invalid_arguments` |
| `profiling.trace.mark.list` | — | marques de la trace gardée : numéro, texte (`untrusted`), instant, frame | `observe` | non | — | `profiling.not_instrumented`, `profiling.no_trace` |
| `profiling.trace.pause` / `profiling.trace.resume` (point 12 (g)) | — | état, instant et frame de la bascule | `control`, immédiate | non : l'une remet exactement ce que l'autre bascule | `profiling.trace_paused`, `profiling.trace_resumed` | `profiling.not_instrumented`, `profiling.no_trace_running` |
| `profiling.trace.status` | — | `available` (et sa raison quand il est faux), état (`idle`, `running`, `stopped`), numéro, octets réservés et pleins, événements, réécrits, perdus, fils, fils au-delà du compte, exportée ou non (chemin), places et octets de la table des sites en vigueur (et la valeur de `max_sites` demandée, si elle attend le prochain démarrage), en pause ou non | `observe` | non | — | aucun : sans instrumentation, `available: false` et la raison |
| `profiling.trace.export` | `path`, `from_mark?`, `to_mark?` | chemin, octets, événements écrits, copie gardée si le fichier existait | `persist` (travail de fond ; un fichier, par `replace_file`) ; une trace qui tourne s'exporte telle qu'elle est à cet instant ; `path` sous la racine `project` ou `local` du stockage seulement (point 12 (f)) | **oui** sur un fichier qui existe : la version remplacée est dans la réserve (`backup.restore`) ; non sinon | `profiling.trace_exported` | `profiling.not_instrumented`, `profiling.no_trace`, `profiling.trace_export_too_large` (au-delà de `profiling.trace.export_max_bytes` : resserrer entre deux marques), `invalid_arguments` (une autre racine, avec celles qui sont admises), codes `persist.*` |
| `profiling.trace.read` | `view` (`summary`, `frames`, `marks`), `from_mark?`, `to_mark?`, `path?` (un fichier écrit par `export`, ou une copie de la réserve, sous la racine `project` ou `local` seulement), `limit?` (défaut `profiling.trace.read_limit`) | `summary` : par site, nom, nombre, total, p50, p95, p99, max ; `frames` : nombre, p50, p95, p99, max de la durée d'une frame, et les `limit` frames les plus longues avec les marques qui les encadrent ; `marks` : les marques ; toujours l'intervalle couvert, ce qui a été réécrit et les tranches comptées perdues à la copie | `observe`, **toujours un travail de fond** (point 12 (b)) : sans `path`, la trace en mémoire est copiée tranche par tranche sous contrôle de séquence, puis résumée, hors de la frame ; avec `path`, le fichier est lu | non | `job.progress`, `job.finished` | `profiling.not_instrumented` (sans `path`), `profiling.no_trace`, `profiling.trace_file_invalid` (pas notre format, ou une autre version), `profiling.mark_unknown`, `invalid_arguments` (une autre racine) |
| `profiling.trace.trim` | `discard?` | octets rendus ; avec `discard: true` sur une trace pas exportée en entier, la copie gardée : son chemin (`profiling.trace.discard_path`), son origine et son groupe, tels que `backup.list` les montre, et ses octets | `persist` : avec `discard: true` sur une trace pas exportée en entier, un travail de fond l'écrit d'abord en copie dans la réserve commune, **par le mécanisme de copie de `commandes.md` amendement 43** (la copie d'un contenu abandonné, origine `discarded`, un lot d'un fichier et son groupe, dans le contexte qu'il donne au travail de fond d'une commande `persist` ; codé par le lot `commandes-destruction-annulable`), au format du point 7, sous le chemin `profiling.trace.discard_path` (point 6) ; puis la mémoire est rendue, une fois lâchée par les copies en cours (`read`, `export`), qui la tiennent sans être coupées ; si la copie ne s'écrit pas, rien n'est rendu. **La copie est bornée comme un export** : sa taille se compte d'abord, sans rien écrire (un passage sur les tranches, dans le travail de fond) ; au-delà de `profiling.trace.export_max_bytes`, rien n'est écrit ni rendu (point 13 (g)) | **oui** : la copie de la réserve, que `profiling.trace.read {path}` lit, que `backup.list` montre et que `backup.restore` remet en fichier sous `discard_path` ; une trace exportée en entier est déjà dans son fichier (retour : ce fichier, comme pour `run`) | — | `profiling.trace_running` (l'arrêter d'abord), `profiling.trace_not_exported` sans `discard: true`, `profiling.trace_export_too_large` (la copie dépasserait `export_max_bytes` : la taille comptée et la borne ; `hint` : exporter par intervalles entre marques, ou relever `profiling.trace.export_max_bytes` dans ses bornes), `profiling.no_trace`, codes `persist.*` |

5. **Quand le moteur est compilé sans instrumentation.** Toutes les commandes `profiling.trace.*` sont déclarées dans tout build : le catalogue ne dépend pas du build (PIL-7, essais de parité). Elles répondent `profiling.not_instrumented`, une fonction bloquée au sens de DEC-142 : la raison, et dans `hint` le réglage de build `profiling.instrumentation` qui l'allume. Deux exceptions : `profiling.trace.status` répond `available: false` avec la raison, et `profiling.trace.read {path}` lit un fichier exporté ailleurs, dans tout build (c'est une lecture de fichier, pas de l'instrumentation). Coût : des entrées au registre, rien qui tourne.
6. **Réglages** (rien en dur ; déclarés par le lot, dans le fichier de ses commandes ; portée `global`, sources utilisateur et session ; prise d'effet au prochain `profiling.trace.run`, sauf `read_limit`, `export_max_bytes` et `discard_path`, au prochain appel, et `max_sites`, au premier `profiling.trace.run` du processus : la table des sites, allouée une fois, garde sa taille jusqu'à la fin du processus, et une valeur changée ensuite prend effet au prochain démarrage, ce que `profiling.trace.status` dit) :

| Réglage | Type | Défaut ; origine | Bornes |
|---------|------|------------------|--------|
| `profiling.trace.max_bytes` | octets | 32 Mio ; `reasoning` : de l'ordre d'un million d'événements, quelques secondes d'une frame chargée gardées en anneau ; `[à mesurer : nombre de zones par frame de p1-simulation]` | 1 Mio à 16 Gio, et au plus la mémoire permise ; la borne haute se resserre, au lot, pour que la borne haute d'`export_max_bytes` écrive toujours une trace pleine (point 13 (g)) |
| `profiling.trace.max_threads` | entier | deux fois les cœurs logiques lus au démarrage, plus 16 ; `machine = topology` ; `reasoning` : les ouvriers des tâches, les fils du moteur et ceux du système | 1 à 4 096 |
| `profiling.trace.chunk_bytes` | octets | **dérivé**, calculé à chaque `run` avec les valeurs de ce `run` : le plus petit de 64 Kio et de `max_bytes` divisé par `max_threads`, arrondi vers le bas à un nombre entier d'événements (point 13 (c)) ; `reasoning` : un millier d'événements par tranche, assez pour qu'un fil chargé ne prenne une tranche que rarement, assez petit pour qu'un fil calme n'en garde pas beaucoup de vide, et jamais plus que la part d'un fil quand tous écrivent ; `[à mesurer : bench/profilage-repos, partie (c)]` (point 12 (d)) ; aux défauts, 64 Kio jusqu'à 248 cœurs logiques, puis moins (16 Kio vers 1 000 cœurs) | 4 Kio à 16 Mio, et au plus `max_bytes` divisé par `max_threads` ; une valeur posée hors de ces bornes, ou un `run` dont `max_bytes` divisé par `max_threads` tombe sous 4 Kio, est refusé (`invalid_arguments`, qui nomme les trois réglages et la valeur qui manque) |
| `profiling.trace.max_sites` | entier | 65 536 ; `reasoning` : bien plus que les sites d'instrumentation du moteur et d'un jeu ; une place coûte 16 octets sur une cible de 64 bits (point 2), 1 Mio au défaut, pris seulement au premier `profiling.trace.run` du processus (point 12 (a), point 13 (c)) | 256 à 16 777 216 (256 Mio de table à la borne haute), et la table au plus la mémoire permise (`memory.allowed_bytes`) : au-delà, le `run` est refusé (`profiling.trace_memory_refused`) |
| `profiling.trace.discard_path` | chemin du stockage | `profiling/discarded-trace.json` sous la racine `local` ; `reasoning` : une trace est une mesure de la machine, pas un fichier du projet ; **un seul chemin**, pour que la borne par chemin de la réserve (`persist.backups_kept`, `commandes.md`) borne aussi le nombre de traces jetées gardées (point 13 (a)) | sous la racine `project` ou `local` du stockage seulement, comme `path` d'`export` (point 12 (f)) ; une autre racine est refusée à l'écriture du réglage |
| `profiling.trace.when_full` | `overwrite_oldest`, `stop` | `overwrite_oldest` ; `reasoning` : un enregistreur de vol, exporté après l'à-coup | — |
| `profiling.trace.mark_max_bytes` | octets | 256 ; `reasoning` : une phrase, jamais un document | 1 à 4 096 |
| `profiling.trace.max_marks` | entier | 4 096 ; `reasoning` : une marque par seconde pendant plus d'une heure | 1 à 1 000 000 |
| `profiling.trace.read_limit` | entier | 50 ; `reasoning` : un résumé qu'un agent lit d'un coup | 1 à 10 000 |
| `profiling.trace.export_max_bytes` | octets | 512 Mio ; `reasoning` : l'export se fait en un seul fichier, donc en mémoire pendant son écriture | 1 Mio à 64 Gio |

7. **Le fichier exporté.** Le format d'événements de traces que lisent l'interface de Perfetto et `chrome://tracing` (objet JSON `traceEvents` : `X` pour une zone, `i` pour une marque et une marque de frame, `C` pour un tracé, `M` pour le nom d'un fil), avec, sous une clé que les visionneurs ignorent, notre en-tête : `t3dd_trace_version`, la marque du build, les faits de la machine, l'intervalle, les comptes réécrits et perdus. `[à vérifier au départ du lot, dans la documentation publiée du format et dans celle de Perfetto : le nom de la clé d'en-tête que les visionneurs ignorent, et l'unité des instants]`. `profiling.trace.read {path}` ne lit que nos fichiers, de notre version (`profiling.trace_file_invalid` sinon). Écrit par un travail de fond, avec `serde_json` (déjà au graphe de la façade), puis `replace_file`. Fixe (format) : un seul format ; un second (binaire, plus compact) viendra par amendement s'il le faut.
8. **Demandes aux autres designs.** (a) **`core.md`** §9 et son lot de façade : les dix commandes de la table du point 4 rejoignent `profiling.status` dans la liste des commandes du socle déclarées par la façade, et leur fichier (point 10) s'ajoute aux fichiers de la façade. **Accordé le 2026-11-30** (point 13 (b)) : la phrase « Qui déclare » et la ligne des `profiling.trace.*` du §9 de `core.md` disent les dix commandes, leurs classes (`trim` en `persist`, `read` toujours de fond), leurs marques destructrices et leurs retours, et les sujets `profiling.trace_paused` et `profiling.trace_resumed` ; la table du point 4 fait foi. (b) **`commandes.md`** : les verbes sont admis, le domaine est du socle ; la copie d'origine `discarded` que garde `trim {discard}` est celle de son amendement 43, dans le contexte qu'il donne au travail de fond d'une commande `persist` (demande écrite au point 13 (a)). Le domaine réservé `trace` (DEC-144) reste au module `debug` (P3b) : les traces de performance sont sous `profiling.trace`, et le design de P3b dira ce que `trace` porte, ou le rendra. (c) **`frame.md`** : l'essai `debug_tools_change_nothing` joue aussi une trace en cours ; l'enregistreur n'écrit dans aucun monde (`core.md` §3.15).
9. **Alternatives rejetées.** (a) **Lancer l'outil de capture de Tracy par une commande** : il dépend d'un outil installé hors du moteur, à la version exacte du protocole (82) ; il n'a qu'une connexion (le profileur d'une personne le bloque) ; l'arrêter proprement demande un signal qu'un processus enfant ne reçoit pas simplement sous Windows ; et le résumé demande un autre outil de Tracy. Aucun agent ne s'en sert en CI. (b) **Écrire la trace dans un fichier pendant qu'elle tourne** : des écritures pendant la frame, même sur un autre fil, et un fichier qui grandit sans borne ; l'anneau en mémoire, puis l'export, est borné et ne touche pas la frame. (c) **Un tampon commun sous verrou** : un verrou sur le chemin de la frame, interdit. (d) **Un format binaire à nous seulement** : aucun visionneur ne le lit. (e) **Placer ces commandes dans le domaine `trace`** : il appartient au module `debug`, absent d'un build de P1 et d'une sortie « production » ; or le profilage est au socle et marche dans tout build instrumenté.
10. **Le lot `profilage-traces`** (sa ligne est à écrire dans `docs/plan/P1-lots.md` par l'agent qui conduit). **Fichiers** : `crates/t3dd_profiling/src/recorder.rs` (neuf) ; `src/cpu.rs` (la garde de zone : l'instant de début quand une trace tourne) ; `src/lib.rs` (les exports, la marque, l'appel de `mark_frame` et de `plot!` vers l'enregistreur) ; `src/sink_tracy.rs` (la marque envoyée aussi à Tracy, `Client::message`, quand un profileur est connecté) ; `src/sink_inert.rs` (les points d'entrée vides) ; `tests/recorder.rs` (neuf) ; `tests/zero_cost.rs` (étendu). `crates/t3dd_profiling/**` appartient à `core-LT`, fini : ce lot prend ces fichiers. Côté façade : `crates/t3dd_engine/src/profiling_trace.rs` (neuf : les commandes et les réglages du point 6), et la seule ligne qui l'inscrit dans `crates/t3dd_engine/src/lib.rs`, par exception. Plus `docs/manual/profiling.md` (une section « Recording a trace by command », en anglais), et `bench/profilage-repos/**` (neuf, le banc du point 3, écrit par un agent de mesures dans l'arbre du lot). **Dépendances** : `core-L7a` (le registre de la façade) et `commandes-L1` (travaux de fond, `replace_file`), tous deux fusionnés ; **`commandes-destruction-annulable`** (`commandes.md` amendement 43 : la copie d'origine `discarded` dans la réserve commune, son groupe, `backup.list` qui la montre), dont la fusion précède ce lot (point 13 (a)) ; la ligne de `lib.rs` attend la fusion de `core-L7b` s'il est ouvert. Hors du chemin de la première fenêtre (DEC-258). **Critère de fin** : `tools/check.sh` passe, étape `profiling-full` comprise ; sur un hôte sans fenêtre instrumenté, un essai de bout en bout fait `run`, 1 000 frames, trois marques, `stop`, puis `read {view: summary, from_mark: 1, to_mark: 2}`, et retrouve les nombres de zones attendus ; `export` puis `read {path}` rendent le même résumé ; sans instrumentation, chaque commande répond `profiling.not_instrumented`, `status` rend `available: false`, et `zero_cost` tient ; **le banc `bench/profilage-repos` est publié** (point 3 : médiane et p99, trois cas, au rapport du lot), et un écart de l'enregistreur au repos au-delà du bruit est corrigé avant la fusion. **Essais** : `trace_run_mark_stop_summary`, `trace_overwrite_oldest_keeps_latest`, `trace_stop_when_full`, `trace_threads_over_limit_counted`, `trace_reader_never_tears` (un écrivain et un export en même temps : chaque événement lu est entier), `trace_chunk_rewritten_during_copy_counted_lost`, `trace_busy_thread_takes_more_chunks`, `trace_sites_named_in_safe_rust` (deux fils au premier passage d'un même site : un seul numéro gardé, l'autre compté), `trace_sites_over_limit_counted`, `trace_stopped_says_reason` (les quatre raisons), `trace_read_runs_off_the_frame` (aucune frontière ne dépasse son budget pendant un `read` d'un million d'événements), `trace_path_outside_roots_refused`, `trace_trim_discard_keeps_copy` (la copie, sous `discard_path`, d'origine `discarded` et de son groupe dans `backup.list`, puis relue par `read {path}` : même résumé), `trace_trim_discard_copy_bounded` (une copie comptée au-delà d'`export_max_bytes` : refus, rien d'écrit, rien de rendu), `trace_trim_waits_for_running_copies` (un `read` en cours finit entier, la mémoire est rendue après), `trace_discarded_copies_bounded_by_path` (plus de traces jetées que `persist.backups_kept` : les plus anciennes partent sous la borne), `trace_run_replacing_exported_says_file` (le résultat nomme la trace remplacée et son fichier ; l'essai à blanc le dit), `trace_site_table_bytes_said` (la taille d'une place lue par `size_of`, rendue par `status`), `trace_max_sites_change_waits_for_restart`, `trace_chunk_default_follows_threads` (le défaut dérivé à 8, 512 et 4 096 fils ; un `run` sous 4 Kio par fil refusé), `trace_zone_start_comparable_across_threads` (deux fils qui se passent la main par un canal, cent mille fois : une zone ouverte après le passage ne commence jamais avant celle de l'autre fil, ouverte avant), `idle_recorder_allocates_nothing`, `recording_allocates_nothing`, `trace_export_read_same_summary`, `trace_file_other_version_refused`, `trace_run_refuses_unexported`, `trace_not_instrumented_refuses`, `trace_mark_text_is_untrusted` ; sous l'étape `profiler-capture` (hors CI) : `mark_reaches_tracy`.
11. **Ce qui fait mieux qu'Unreal**, et se vérifie : une trace se démarre, se marque, s'arrête et **se résume par commande, en JSON**, sans programme à part (Unreal résume une trace par un programme de traitement par lots, spec §16) ; l'enregistreur de vol est le défaut, en mémoire bornée ; au repos, sans instrumentation, rien ; avec, une lecture atomique par zone, mesurée et publiée (point 3). Défauts : D3 (aucun verrou : point 2), D4 (aucune allocation pendant une trace : `recording_allocates_nothing`), D16 (rien au repos : `idle_recorder_allocates_nothing`, `zero_cost`).
12. **Ce que la conformité du 2026-11-30 a trouvé** (commit `aae3663e`, avec `commandes.md` 43 points 60 à 65, `scene.md` 20 et 21, l'amendement 32 ; non conforme dans l'ensemble ; pour cet amendement M9, M10, M11 et les mineurs 4 à 9 ; tout est confirmé par l'architecte ; repris en place le même jour). (a) **M9, juste** : ranger un `&'static str` dans des mots `AtomicU64` puis le retrouver depuis l'entier demande du code non sûr. **Changé** : une table des sites en Rust sûr (`OnceLock`), un numéro par site, le coût du premier passage dit (point 2) ; réglage `profiling.trace.max_sites` (point 6). (b) **M10, juste** : `profiling.trace.read` sans `path` était `observe` à la frontière, et calculait p50, p95 et p99 sur de l'ordre d'un million d'événements dans la frame. **Changé** : toujours un travail de fond (point 4) ; essai `trace_read_runs_off_the_frame`. (c) **M11, juste** : le banc `bench/profilage-repos`, sa règle et sa publication au critère de fin (points 3 et 10). (d) **Mineur 8, juste** : des tranches prises à la demande au lieu d'anneaux égaux ; une tranche réécrite pendant la copie est comptée perdue, jamais relue (point 2) ; réglage `profiling.trace.chunk_bytes` (point 6). (e) **Mineurs 5 et 6, justes** : l'horloge nommée (DEC-228, point 2) ; `profiling.trace_stopped` porte ses quatre raisons et part aussi pour un arrêt seul (point 4). (f) **Mineur 7, juste** : `path` d'`export` et de `read` ne vise que les racines `project` et `local` du stockage ; une autre racine est refusée (`invalid_arguments`, avec les racines admises) ; un agent MCP en lecture ne fait donc lire au moteur aucun fichier hors du projet (point 4). (g) **Mineur 4, juste** : la spec (`pilotage-et-automatisation.md` §16) cite aussi la pause, les régions et les canaux. **Les régions** sont les intervalles entre deux marques (`from_mark`, `to_mark` d'`export` et de `read`) ; **les canaux** : `profiling.trace.run` prend `domains?` (une liste des cinq `ProfileDomain` ; défaut : tous), un site d'un domaine écarté lit le mot de l'enregistreur et saute comme au repos ; **la pause** : deux commandes neuves, `profiling.trace.pause` et `profiling.trace.resume` (`control`, immédiates ; non destructrices, l'une remet exactement ce que l'autre bascule ; refus `profiling.no_trace_running`, `profiling.not_instrumented` ; sujets `profiling.trace_paused`, `profiling.trace_resumed`) : pendant la pause, chaque site saute comme au repos, la trace et ses tranches restent. Verbes `pause` et `resume` admis (`commandes.md` §9.3, déjà employés par `job.*`). Les huit commandes deviennent dix : **demande à `core.md`** (§9 et la ligne des `profiling.trace.*`) par un amendement que l'agent qui conduit fait écrire (un autre architecte écrit `core.md` en ce moment). Essais `trace_pause_resume_skips_events`, `trace_domains_filter_skips_sites`, au lot `profilage-traces`. (h) **Mineur 9, juste** : la phrase « à verser… `core.md` est en relecture » est retirée (point 8). (i) **M2 de `commandes.md`, juste** : l'exception « une trace est une mesure de la session, pas le travail d'une personne » réduisait PIL-9 par un choix d'agent ; elle est retirée (`commandes.md` amendement 43 point 60 (c)). `profiling.trace.run` ne remplace plus jamais une trace gardée pas exportée en entier (`replace` retiré : elle refuse, et dit quoi faire ; précisé au point 13 (g) : une trace exportée en entier est remplacée, et c'est destructeur, retour par son fichier) ; `profiling.trace.trim {discard: true}` d'une trace pas exportée en entier en garde d'abord une copie dans la réserve commune, et devient `persist`, marquée destructrice, sa copie pour retour (point 4) ; essai `trace_trim_discard_keeps_copy`. Coût : une écriture de la trace (au plus `max_bytes`) dans un travail de fond, seulement quand on jette une trace jamais exportée. **Écarté** : rien.
13. **Ce que la seconde conformité du 2026-11-30 a trouvé** (commit `dbe66d76`, avec `commandes.md` 43 points 60 à 66, `scene.md` 20 et 21, `frame.md` 23, `gpu.md` 12 et l'amendement 32 ; non conforme dans l'ensemble, 0 bloquant, 10 majeurs, 15 mineurs ; pour cet amendement N2, N7, les mineurs 7, 8, 9 et une part du mineur 10 ; tout est confirmé par l'architecte sur le texte et sur le code cité ; repris en place le même jour). (a) **N2, juste** : la copie d'origine `discarded` de `trim {discard}` passait par `keep_copies`, que `commandes.md` amendement 43 point 61 (d) ne donne qu'à `DestroyCtx`, pas au contexte d'un travail de fond d'une commande `persist` ; le lot n'en dépendait pas ; et la réserve, rangée par chemin, n'avait pas de chemin pour une trace jamais exportée. **Changé** : la copie est gardée **par le mécanisme de copie de `commandes.md` amendement 43**, dans le contexte que `commandes.md` donne au travail de fond d'une commande `persist` (sa forme exacte est écrite : `PersistCtx::keep_copies`, `commandes.md` amendement 43 point 68 (c) ; le texte d'ici ne demande que la copie d'origine `discarded`, un lot d'un fichier, son groupe, et « rien n'est rendu si elle ne s'écrit pas ») ; le lot dépend de `commandes-destruction-annulable` (point 10) ; le chemin est le réglage `profiling.trace.discard_path`, **un seul chemin** sous la racine `local`, pour que la borne par chemin de la réserve (`persist.backups_kept`) borne aussi le nombre de traces jetées gardées (point 6). (b) **N7, juste** : le §9 de `core.md` gardait `trim` en `control`, `read` en travail de fond seulement avec `path`, aucune marque destructrice, et n'avait ni `pause` ni `resume`. **Changé** : la phrase « Qui déclare » et la ligne des `profiling.trace.*` du §9 de `core.md` sont accordées (dix commandes, classes, marques et retours, cinq sujets), et elles seules ; le point 8 (a) le dit. (c) **Mineur 7, juste** : une place de la table des sites pèse 16 octets sur une cible de 64 bits, pas 8 (sources au point 2 ; 1 Mio au défaut) ; la prise d'effet de `max_sites` se contredisait (en-tête du point 6 accordé : au premier `run` du processus, puis au prochain démarrage, dit par `status`) ; le défaut de `chunk_bytes` sortait de sa borne au-delà d'environ 248 cœurs logiques : il est **dérivé** à chaque `run` (le plus petit de 64 Kio et de la part d'un fil), et un `run` qui ne laisse pas 4 Kio à chaque fil est refusé en nommant les trois réglages. (d) **Mineur 10, pour ce lot** : la ligne de `profilage-traces` à écrire dans `docs/plan/P1-lots.md` est rendue à l'agent qui conduit, qui l'écrit (un architecte n'écrit pas dans `docs/plan/`). (e) **Rien ne reste à `commandes.md`** : `PersistCtx::keep_copies` est écrite à son amendement 43 point 68 (c). (f) **Écarté** : rien. (g) **Mineur 8, juste, en deux parts.** **`run`** : sous la définition de `commandes.md` amendement 43 point 60 (a) (« une trace gardée » est de ce qu'une commande peut retirer), `run` qui remplace une trace gardée et exportée en entier est destructrice ; la colonne dit « oui », son retour est le fichier exporté (ou sa version dans la réserve s'il a été remplacé depuis), et le résultat nomme la trace remplacée et son fichier. Une trace est exportée en entier quand les exports faits depuis son arrêt la couvrent, des intervalles entre marques mis bout à bout comptant (point 4). **La copie de `trim {discard}`** n'avait pas de borne et s'écrivait d'un bloc : elle est bornée comme un export, par `export_max_bytes`, sa taille comptée avant toute écriture ; au-delà, refus, rien d'écrit ni de rendu, et le `hint` dit les deux issues (exporter par intervalles entre marques, relever la borne). **Limite, et ce qui la ferme** : une trace sans marque dont la copie dépasserait même la borne haute d'`export_max_bytes` (64 Gio) ne pourrait ni se jeter ni être remplacée ; le lot mesure donc, sur `p1-simulation`, les octets du format par octet de tranche (`[à mesurer au lot]`), et **resserre la borne haute de `max_bytes`** pour qu'une trace pleine s'écrive toujours sous la borne haute d'`export_max_bytes` ; le rapport du lot publie le rapport mesuré et la borne qui en sort. Coût : un passage de comptage sur les tranches, dans le travail de fond, seulement pour jeter une trace jamais exportée. (h) **Mineur 9, juste** : l'horloge ne suivait pas la répartition de DEC-228 et coûtait environ deux fois plus par zone. **Changé** (point 2) : le début d'une zone sur `MonotonicClock` (comparé entre fils), sa durée sur `ThreadStopwatch` (mesurée sur un fil) ; environ 20 ns par zone tracée au lieu d'environ 34, chiffres de `prep-memoire` à reprendre par le banc du point 3, partie (c) ; la garde grandit de 16 octets (point 3) ; essai `trace_zone_start_comparable_across_threads`.

### Amendement 31 (2026-11-30, validé par DEC-233 après sa conformité)

Ce que le lot `controle-metal-cibles-telephone` a codé (branche `lot/P2-controle-metal-cibles-telephone`, tête `874f7e09`, lu sur le code), accordé à ce design ; avec `gpu.md` amendement 11. Lot : `controle-metal-cibles-telephone`. **Repris le 2026-11-30 après sa conformité** : points 1 à 4 corrigés en place, point 5 neuf. **Repris une seconde fois le même jour après la seconde conformité** (m-d) et sur le code de la tête `a08a80c5` : points 1 et 3 réécrits en place, point 6 neuf. **Repris une troisième fois le même jour** après la troisième conformité des designs du chemin (m3, sur `4e619e39`) et la conformité finale du lot (M1, M2, m6), **sur le code du lot à la tête `250e9fec`, puis sur sa tête finale `cea39e3d`** (arbre du lot, lues le 2026-11-30 ; `a08a80c5` n'était pas final : `2ffac970`, `a584aa79`, `01758c29`, `662890f2`, `878f9023`, `250e9fec` ont suivi) : points 1, 2, 3 et 6 corrigés en place, point 7 neuf (ce que le code final fait de plus, l'écart daté de ce qui est rouge, deux voies écartées), point 8 neuf (ce que les deux conformités ont trouvé) ; le §15.20 point 8 accordé. **Retouché le même jour après la conformité de cet amendement** (sur `89f5f747`, M-a, m-a, m-b) : points 2, 3, 7 (g) et 7 (h) corrigés en place, §15.12 et §15.17 accordés, point 9 neuf.

1. **Une sélection de plus pour `dev.target.check` : `apple_mobile`** (accordé en place au §15.12, à la ligne de `dev.target.check` et au paragraphe qui la suit, au §15.17 et à la ligne T-CPU-16 du §8). Elle prend **les crates du moteur qui portent du code d'iPhone et d'iPad, socle compris** : la sélection `socle` ne compile que les bibliothèques du socle, jamais leurs essais ni leurs options. La liste est la constante `APPLE_MOBILE_CRATES` de `xtask/src/features.rs` : **sept crates aujourd'hui**, `t3dd_alloc`, `t3dd_engine`, `t3dd_link` (le point d'entrée d'un hôte, qui lit les limites du système par `sysctl`), `t3dd_metal_bridge` (la couche Metal, dont la surface prend une vue d'UIKit), `t3dd_profiling`, `t3dd_tasks`, `t3dd_topology` ; chaque entrée (`AppleMobileCrate`) nomme aussi **les options de la crate derrière lesquelles ce code vit** (aujourd'hui `t3dd_profiling` avec `instrumentation`, le client de Tracy). **Deux passes**, pour les cibles de `APPLE_MOBILE_TARGETS` (aujourd'hui la seule `aarch64-apple-ios`) : la première, options par défaut, compile **toutes les cibles** de ces crates, essais compris (le code écrit sous `cfg(test)` pour un système qui n'est pas celui de la machine ne serait sinon jamais compilé), puis les **analyse** (lints, `--no-deps`) ; la seconde fait de même pour les crates qui ont des options dans la liste, ces options allumées. **Cargo continue après une crate refusée** (son option `--keep-going`, à la compilation et à l'analyse des deux passes ; point 7 (a)) : chaque crate de la liste qui ne dépend pas d'une crate refusée est compilée et analysée quand même, et **toutes les étapes des deux passes tournent**. Le résultat gagne `failed_options` : les options de la passe qui a échoué la première (`<crate>/<option>`), vide quand c'est la première passe ; `failed_step` dit la première étape qui a échoué ; `refused_crates` **cumule toutes les crates refusées** (une crate laissée de côté parce qu'une de ses dépendances a échoué n'y est pas : la dépendance l'est). Noms accordés, internes à l'outil : la valeur `apple_mobile` de l'argument est `TargetSelection::AppleMobile` (`xtask/src/commands/features.rs`), qui devient `Selection::AppleMobile` dans `xtask/src/features.rs` (la sélection `socle` y est `Selection::Foundation`) ; `APPLE_MOBILE_TARGETS`, `APPLE_MOBILE_CRATES`, `IOS_TARGET`.
2. **L'étape `mobile-targets`**, qui ne tourne que **nommée** (`on_demand_steps` de `tools/check.sh`) : en CI à chaque porte, et au contrôle complet d'avant fusion de tout lot qui touche une crate du socle ou de `APPLE_MOBILE_CRATES`, où l'agent qui conduit la nomme (`gpu.md` amendement 11 point 3 ; accordée en place au §15.17 et à la ligne T-CPU-16 du §8). Elle lance la sélection `socle`, puis `apple_mobile`, chacune suivie de l'essai qui prouve qu'un appel propre à un système laissé sans garde y échoue, **qui tourne même si la sélection échoue** (il compile un workspace d'essai, sans les dépendances du moteur ; choix de l'agent qui conduit après la conformité de cet amendement, M-a : la ligne de `tools/check.sh` lance la sélection puis son essai, chacun compté à part, au lieu de lier l'essai à la réussite de la sélection) : `phone_targets_refuse_an_unguarded_system_call`, puis `apple_mobile_target_refuses_an_unguarded_system_call`. Les deux sélections tournent même si l'une échoue (la partie iOS ne demande ni le kit Android ni sa cible), et l'étape échoue à la fin en nommant la sélection ou l'essai fautif : elle échoue toujours si l'une ou l'autre sélection échoue, mais la preuve de la garde et celle de la sélection qui continue (point 7 (a)) tournent à chaque passage. La CI l'appelle telle quelle (`.github/workflows/ci.yml`, commentaire accordé), **dès que les cibles sont installées, même quand la recherche du kit Android a échoué** (le travail reste alors en échec, mais la partie iOS dit son propre résultat), et jamais après une annulation (point 7 (f)). **La consigne « nommer `mobile-targets` au contrôle complet d'avant fusion de tout lot qui touche le socle ou la liste » est au plan** (`docs/plan/P1-lots.md` §5) ; tant que l'écart daté du point 7 (h) tient, l'agent qui conduit lit le résultat de la partie iOS crate par crate.
3. **Une crate du moteur qui porte du code d'iPhone et d'iPad est dans la liste, avec ses options** (corrigé après la conformité du 2026-11-30, m6, puis après la seconde, m-d, puis après la troisième et la conformité finale du lot ; **lu sur le code final du lot, tête `cea39e3d`**) : un essai de l'outil (la garde) lit le manifeste et chaque fichier Rust de chaque crate du moteur (les crates des outils, jamais dans un programme d'hôte, en sont exemptées), sans les espaces, et y cherche les **marques** d'un code de ces systèmes : une condition `target_os = "ios"` ou `target_vendor = "apple"`, **dans tout le texte** d'un source, commentaires et chaînes compris, ou d'un manifeste (dans un manifeste, `\"` est lu comme `"`), et, **dans un manifeste seulement**, le nom d'une cible `-apple-ios`, **cherché dans tout le manifeste, commentaires compris** (comme dans une table `[target.<cible>.…]` ; dans un source, ce nom seul ne marque rien). Elle refuse : (a) une crate marquée qui n'est pas dans `APPLE_MOBILE_CRATES`, **même du socle** ; (b) une crate de la liste sans marque (la liste est périmée, ou la crate renommée) ; (c) un fichier marqué dont le module est déclaré derrière une option que la liste n'allume pas : **les options qui gardent un fichier** se lisent dans les attributs intérieurs **en tête du fichier**, après ses commentaires (`#![cfg(feature = "…")]`, lus jusqu'au crochet qui ferme chaque attribut, en sautant les chaînes ordinaires), et dans la condition écrite devant chaque `mod <nom>` de son module **ou d'un module qui le contient**, en remontant jusqu'à l'élément précédent (le dernier `;`, `{` ou `}`) ; `mod <nom>` se reconnaît comme un mot entier suivi de `;` ou `{` ; **une option nommée sous `not(…)`, à toute profondeur, doit être éteinte et ne garde rien** ; (d) une option de la liste qui n'est pas une option de sa crate. **La marque du constructeur vaut aussi sous macOS** : `target_vendor = "apple"` est vrai pour macOS, iOS, iPadOS, tvOS, visionOS et watchOS ; un code ainsi gardé, même écrit pour macOS, **est compilé pour iPhone** : sa crate entre donc dans la liste à raison, et DEC-142 veut qu'il y soit compilé. Ce que cela fait à la liste : elle grandit avec chaque crate qui garde du code de macOS par le constructeur plutôt que par `target_os = "macos"` ; on compile plus, sans danger ; une crate qui ne garde son code de macOS que par `target_os = "macos"` n'est pas marquée et n'y entre pas. **Limites, et faux refus admis** : la garde lit le code comme un texte, pas comme le compilateur ; **ce qu'elle ne voit pas, et ce qu'elle refuse que le compilateur accepterait, sont écrits au manuel des outils** (`docs/manual/workspace-tools.md`, « What it does not see » et « What it refuses, or asks for, that the compiler would not »), qui fait foi : ce design ne les recopie pas (à la tête `cea39e3d` : dix limites, trois faux refus admis, et un cas où la garde demande à raison plus que le compilateur, la marque du constructeur, vraie sous macOS ; le manuel fait foi ; dont l'alias de configuration, un module nommé par `#[path]`, `required-features`, un script de construction qui teste la cible, une chaîne brute dans un attribut de tête). Essais : `every_engine_crate_with_code_of_apple_mobile_systems_is_compiled_for_them` (sur le vrai workspace : la liste est exactement les crates marquées, et les options de chacune celles derrière lesquelles ce code vit), `the_apple_mobile_guard_sees_each_fault` (chaque faute, posée exprès), `the_apple_mobile_guard_reads_the_options_of_a_module` (les options d'un module qui contient, la tête d'un fichier, les négations), `apple_mobile_selection_holds_the_metal_layer` (la liste, ses options, la cible) ; et l'essai de la sélection qui continue après une crate refusée (point 7 (a)).
4. **tvOS et visionOS n'y entrent pas** : c'est la lecture que ce design fait de DEC-256, qui reporte tout lot sur ces systèmes. `gpu.md` amendement 11 le dit pour la couche Metal.
5. **Ce que la conformité du 2026-11-30 a trouvé pour cet amendement** (avec `frame.md` 22, `presentation.md` 9, `gpu.md` 11 ; non conforme dans l'ensemble) : M8 (juste) : `mobile-targets` ne tourne que nommée ; quand elle tourne, point 2 ; m6 (juste) : le nom de la valeur de l'argument et ce que la garde lit, points 1 et 3 ; m7 (juste) : « jamais sur la machine du mainteneur » n'est plus vrai depuis DEC-252 (la cible iOS y est installée), accordé en place au §15.12. **Écarté** : rien.
6. **Ce que la seconde conformité du 2026-11-30 a trouvé pour cet amendement** (sur `2150fc9c`, avec `frame.md` 22, `presentation.md` 9 et 10, `gpu.md` 11 ; non conforme dans l'ensemble) : **m-d** (juste) : la garde était décrite sur un code qui bougeait encore, et la marque du constructeur `apple` vaut aussi sous macOS. **Ce qui a changé** : points 1 et 3 réécrits sur le code final du lot (tête `a08a80c5` : sept crates, socle compris ; les options par crate et la seconde passe ; `failed_options` ; la marque de cible lue dans les manifestes seulement ; les fautes (c) et (d) ; les deux limites écrites) ; ce que la marque du constructeur fait à la liste, dit au point 3 ; « les crates hors socle » corrigé en « les crates du moteur qui portent du code d'iPhone et d'iPad, socle compris » au §15.12 (la ligne de `dev.target.check`), au §15.17 (où « jamais sur la machine du mainteneur » restait aussi, contre DEC-252) et à la ligne T-CPU-16 du §8. **Écarté** : rien. **Reste à la conformité finale du lot** : confirmer la liste sur le workspace réel au moment de sa fusion (fait par la conformité finale, à la lecture ; l'essai sur le vrai workspace, qui n'est pas ignoré, tourne à chaque étape `test`, donc **à chaque contrôle par défaut**, et pas seulement avec `mobile-targets` : point 7 (g)).
7. **Ce que le code final du lot fait de plus** (tête `250e9fec`, lue le 2026-11-30, puis **tête finale `cea39e3d`**, relue après la conformité de cet amendement ; accordé en place aux points 1, 2, 3 et 6, au §15.12 (la ligne de `dev.target.check`), au §15.17 (le critère, hors l'écart daté) et au §15.20 point 8 ; texte proposé par la conformité finale du lot, repris et complété). (a) **La sélection continue après une crate refusée** : la constante `KEEP_GOING_OPTION` (`--keep-going` de Cargo, une option stable) est passée à la compilation et à l'analyse des deux passes d'`apple_mobile` ; toutes les étapes tournent ; `failed_step` et `failed_options` disent le premier échec ; `refused_crates` cumule toutes les crates refusées ; une crate laissée de côté pour une dépendance refusée n'est pas nommée, la dépendance l'est ; un essai de l'outil le prouve (deux crates sans lien, l'une fautive : l'autre est compilée quand même, la fautive seule nommée). (b) **Les options qui gardent un fichier marqué** se lisent comme le point 3 (c) le dit (tête du fichier lue jusqu'au crochet qui ferme chaque attribut ; module qui contient ; mot entier) ; un attribut intérieur d'un module écrit dans le fichier ne garde que ce module. (c) **Une option sous `not(…)`**, à toute profondeur, ne garde rien. (d) **Les marques** se cherchent dans tout le texte, commentaires et chaînes compris ; `-apple-ios` dans tout le manifeste. (e) **Le journal** : une ligne sur la sortie d'erreur dit où commence la seconde passe (`dev.target.check: second pass for <cible>, options on: …`). (f) **La CI** : l'étape « Compile for the targets » tourne dès que les cibles sont installées, même quand la recherche du kit Android a échoué (le travail reste en échec), jamais après une annulation ; la partie iOS dit ainsi son propre résultat. (g) **Essais** : s'ajoutent `the_apple_mobile_guard_reads_the_options_of_a_module` et `apple_mobile_goes_on_past_a_crate_that_fails`, l'essai de (a), appelé par `apple_mobile_target_refuses_an_unguarded_system_call`, donc lancé par `mobile-targets` seulement, et à chaque passage de l'étape, même quand la sélection échoue (point 2), et `only_apple_mobile_goes_on_past_a_failure_in_every_command` (pur, à chaque étape `test`) ; la garde sur le vrai workspace tourne à chaque étape `test`, donc à chaque contrôle par défaut ; `apple_mobile_target_refuses_an_unguarded_system_call` reste ignoré hors de `mobile-targets` (il demande la cible iOS). (h) **Écart daté du 2026-11-29, constaté le 2026-11-30 (R-33 de `docs/plan/risques.md`) : ce qui est rouge aujourd'hui.** `t3dd_alloc` ne compile pas pour `aarch64-apple-ios` (`mimalloc` 0.1.52, option `extended` ; `core.md` amendement 25 point 33) : la crate `mimalloc` est refusée ; `t3dd_alloc`, `t3dd_engine`, `t3dd_tasks` et `t3dd_link` (qui dépend de `t3dd_alloc` par `t3dd_command` puis `t3dd_collections`) sont **sautées**, donc ni compilées ni analysées pour iOS ; **`t3dd_metal_bridge`, `t3dd_topology` et `t3dd_profiling` sont compilées et analysées pour iOS, essais compris, et la seconde passe ne refuse rien**. Sur une machine sans kit Android (celle du mainteneur aujourd'hui), la partie `socle` est refusée en entier avant toute compilation (`c_compiler_missing`), y compris pour la cible iOS ; l'étape sort donc en échec sur la machine. **En CI aussi**, la partie `socle` échoue pour iOS sur `mimalloc` ; cette sélection ne continue pas après un échec, si bien que ses autres bibliothèques n'y sont pas sûrement compilées pour iOS. **Les deux essais de l'étape tournent malgré l'écart** (point 2 : ils compilent un workspace d'essai sans `mimalloc`) : `apple_mobile_target_refuses_an_unguarded_system_call` (partie `apple_mobile-test`, et par lui l'essai de (a)) passe sur la machine comme en CI ; `phone_targets_refuse_an_unguarded_system_call` (partie `socle-test`) compile son témoin pour Android aussi, donc **échoue sur une machine sans kit Android** (`c_compiler_missing`, la même cause que la partie `socle`), et passe en CI. Sur la machine du mainteneur, l'étape nomme donc `socle`, `socle-test` et `apple_mobile` ; tout autre nom est un refus neuf. **Ce qui le lève** : pour iOS, le lot `alloc-option-par-cible` (`docs/plan/P1-lots.md`, avant la porte de P1) ; pour la partie `socle` : le kit Android installé sur la machine, **et `alloc-option-par-cible` partout** (la CI ne le lève pas : elle reste rouge sur `mimalloc` jusque-là). **D'ici là**, au contrôle d'avant fusion, l'agent qui conduit lit le résultat de la partie iOS crate par crate (les trois crates compilées doivent le rester, `mimalloc` seule nommée), et le rapport de P2 le dit ; DEC-142 (3) n'est tenue que pour ces trois crates. (i) **Deux voies écartées** (m6 de la conformité finale) : **une clé de manifeste par crate** (comme `web-target = true` dans `[package.metadata.t3dd]`), au lieu d'une liste tenue dans l'outil : `modules-et-build.md` EX-3 veut que chaque module déclare ses plateformes par des données, et cette clé le ferait ; écartée **pour ce lot seulement** : la liste porte aussi les options de chaque crate, qu'une clé booléenne ne dit pas, et la garde, qui compare la liste aux marques du code, refuserait pareil une clé oubliée ; à reprendre quand la déclaration des plateformes de `modules-et-build.md` sera écrite, la liste devenant alors une lecture de ces clés ; **une seconde passe qui allume toutes les options des crates de la liste permises sur la plateforme**, au lieu de lire les options dans le texte : elle retirerait la lecture des options et la plupart des limites, mais la table des plateformes de l'outil ne connaît pas iOS, et allumer toutes les options compilerait pour iPhone des options qui n'y sont pas permises, donc des refus qui ne concernent pas ces systèmes ; à reprendre si cette table gagne iOS.
8. **Ce que la troisième conformité des designs du chemin** (sur `4e619e39`, m3) **et la conformité finale du lot** (M1, M2, m6) **ont trouvé pour cet amendement.** m3 et M1 (justes : le texte décrivait `a08a80c5`, qu'il appelait « code final », et le manuel donnait d'autres limites) : points 1, 2, 3 et 6 relus et accordés sur la tête `250e9fec`, point 7 (a) à (g) ; les limites renvoyées au manuel au lieu d'être recopiées (point 3). M2 (juste : ce qui est rouge n'était écrit comme écart daté ni ici ni dans `gpu.md` amendement 11, dont le point 3 exigeait que la partie iOS passe) : point 7 (h) ; `gpu.md` amendement 11 point 3 accordé. m6 (juste) : point 7 (i). **Pour l'agent qui conduit** (ce design n'écrit pas dans `docs/plan/`) : la ligne du lot dans `docs/plan/P2-lots.md` nomme `alloc-option-par-cible` et se met à jour (sept crates, socle compris, tête finale `cea39e3d`) ; la validation de cet amendement par DEC-233 (M3 de la conformité finale). **Écarté** : recopier au design les limites du manuel (deux textes à tenir d'accord ; le manuel, livré avec l'outil, fait foi).
9. **Ce que la conformité de cet amendement** (au commit `89f5f747`, face au code `250e9fec` : conforme après retouches, 0 bloquant, 1 majeur, 3 mineurs) **a trouvé.** **M-a** (juste : `tools/check.sh` liait l'essai de chaque sélection à sa réussite, si bien que les deux essais de l'étape, et l'essai de (a) qu'appelle le second, ne tournaient ni sur la machine ni en CI tant que l'écart tient ; et le point 7 (h) disait à tort que la CI lève l'écart du socle) : **la voie retenue par l'agent qui conduit est la (1)** : l'auteur du lot change `tools/check.sh` pour que l'essai de chaque sélection tourne même quand elle échoue, l'étape échouant toujours si l'une ou l'autre échoue ; points 2, 7 (g) et 7 (h) accordés ; `gpu.md` amendement 11 points 1 et 6 accordés. **m-a** (juste) : §15.12 et §15.17 accordés, en-tête du point 7 complété. **m-b** (juste) : « trois faux refus » devient « deux faux refus admis, et un cas où la garde demande à raison plus que le compilateur » (point 3). **m-c** (pour l'agent qui conduit, hors du design) : la ligne du lot dans `docs/plan/P2-lots.md` (sept crates, socle compris, tête `cea39e3d`, `--keep-going`). **Écarté** : la voie (2) (garder le code tel quel et lancer l'essai à la main) : la preuve resterait hors du contrôle.

### Amendement 32 (2026-11-30, validé par DEC-233 après sa conformité)

Le contrôle des specs du 2026-11-30 trouve dans ce design un écart grave, le huitième de sa liste : la liaison dynamique en développement. Il y trouve aussi trois écarts moyens du build. `docs/specs/modules-et-build.md` fait foi. **Repris en place le 2026-11-30 après sa conformité (point 9, neuf ; la question d'EX-6 au mainteneur), puis une seconde fois le même jour après la seconde conformité et la réponse du mainteneur, DEC-271 (point 10, neuf).**

1. **La liaison dynamique en développement : ce que le build permet** (EX-5 : « le build doit permettre la liaison dynamique en développement et la liaison statique pour la livraison, avec un comportement fonctionnel identique » ; **remplace** au §2 la réponse « statique seulement, sauf gain mesuré » pour EX-5 et Q-8, accordée en place). Le rapport de P0 disait « pas mesurée, à refaire en P1 », et aucun lot de P1 ne l'écrivait. **Le mécanisme** (repris après la seconde conformité, point 10) : une crate neuve `t3dd_dev_dylib` (couche de la façade), `crate-type = ["dylib"]`. **Tout son contenu est derrière son option `game-link`** : la dépendance à la façade `t3dd_engine` (facultative), la réexportation de la façade et, par elle, des crates du moteur qu'un jeu emploie ; sans l'option, la crate est vide et ne dépend de rien. Un jeu, et l'exemple `p1-simulation`, la lie par une option à lui, **`dev-dynamic`**, qui active `dep:t3dd_dev_dylib` et `t3dd_dev_dylib/game-link`, **et implique `t3dd-development`** (l'option de la sortie de développement, `core.md` §3.2) ; le jeu y ajoute une seule ligne, `#[cfg(feature = "dev-dynamic")] use t3dd_dev_dylib as _;` : le compilateur prend alors les crates du moteur dans cette bibliothèque partagée, une seule copie. Le jeu se compile seul ; modifier le jeu ne relie plus tout le moteur. **Le réglage** (ligne complète, reprise après la seconde conformité, point 10 (b)) : `dev.build.linking`, choix `static` ou `dynamic` ; défaut `static`, origine `to_measure: bench/temps-de-build, séries du point 3` (la valeur qui gagne au-delà du bruit le remplace, DEC-130) ; **un réglage de build à choix** (`reglages.md` §3.13 : un choix devient une option Cargo, choisie par le manifeste du jeu) : sa valeur est l'option `dev-dynamic` du manifeste du jeu, prise d'effet au prochain build ; il ne vaut que pour la **sortie de développement**, quel que soit le profil de compilation (un build de développement optimisé peut lier en dynamique, sans optimisation à l'édition des liens, point 2 (f)) ; aucune valeur par niveau de rendu. **Par quelle commande un développeur construit et lance son jeu, et où elle lit le réglage** : par Cargo, `cargo run` (ou `cargo build`, `cargo test`) dans le dossier du jeu, la commande de tout projet Rust, que les éditeurs de code appellent aussi ; ce design ne conçoit pas d'autre commande de build. Le build de développement est celui qui active `t3dd-development` ; `dev.build.linking = dynamic` met `dev-dynamic` **au même endroit que `t3dd-development`, dans les options par défaut du manifeste du jeu** (`[features] default`), et `static` l'en retire : Cargo lit donc le réglage à chaque build, par tous les chemins (REG-4), sans outil entre Cargo et le développeur. **L'écrire** : `project.build_setting.set {name: "dev.build.linking", value}` (`reglages.md` §9, outil `t3dd` : « configuration du build du projet écrite (option ou `[env]`) »), ou à la main dans le manifeste (le manuel le montre). **Le lire** : `setting.get dev.build.linking`, que la façade répond comme ses autres réglages de build, par la constante de la crate qui le compile : `t3dd_dev_dylib/game-link` active l'option `dynamic-linking` de `t3dd_engine`, qui ne fait que poser cette constante ; l'écrire à l'exécution rend `setting.build_time`. **Les exemples du dépôt** : `p1-simulation` déclare `dev-dynamic` sans la mettre par défaut ; l'étape `dynamic-link` (point 4) et la mesure du point 3 passent `--features dev-dynamic` (la mesure par l'argument `cargo_args` qui existe, `xtask/src/commands/build_time.rs`) ; aucun code de `xtask` ne lit le réglage. **Ce qui manque ailleurs, demandé** (point 10 (b)) : `core.md` §3.2 ne dit pas où un build de développement active `t3dd-development` (« l'outil `t3dd` l'active », sans commande qui construise) ; la lecture retenue ici, les options par défaut du manifeste qu'écrit `project.create`, est demandée à `core.md` ; aucun lot n'écrit encore `project.build_setting.set` : demandé à `reglages.md`. D'ici là, le réglage se pose à la main dans le manifeste, et le manuel le dit.
2. **Ses limites en Rust, dites.** (a) **Aucune ABI stable** : la bibliothèque et le jeu se compilent par le même compilateur, avec les mêmes options, dans le même build ; ce n'est pas un système de greffons (P7, `code-de-jeu.md`, en traite). (b) **Les génériques et le code mis en ligne** se monomorphisent dans la crate qui les emploie : seul le code non générique profite de la bibliothèque partagée. C'est une raison de plus pour la règle « pas de générique dans une API publique entre crates » (`07-conventions-rust.md`). (c) **Une seule copie** de chaque crate : une crate du moteur liée à la fois en statique et par la bibliothèque doublerait ses variables statiques et ses fils. Le compilateur refuse déjà, au lien, une crate qui figurerait deux fois `[à vérifier au départ du lot : le message du compilateur et le cas qu'il couvre, Rust Reference, « Linkage », https://doc.rust-lang.org/reference/linkage.html, lue le 2026-11-30]` ; le contrôle de `dev.crate_graph.check` (point 4) est un second filet, qui le dit avant le build et nomme la crate. (d) **La bibliothèque standard** est liée dynamiquement avec elle : `-C prefer-dynamic` la demande ; qu'un graphe qui contient une `dylib` la lie en dynamique sans cette option est `[à vérifier au départ du lot, même page]`. L'exécutable ne tourne alors que par `cargo run` ou un lanceur qui donne le chemin des bibliothèques (constaté en P0, `liaison-dynamique.txt`). (e) **Sous Windows**, une bibliothèque partagée a une borne de symboles exportés (65 535 entrées dans la table d'exportation d'un fichier PE `[à vérifier au départ du lot : documentation de Microsoft sur le format PE, et le nombre de symboles qu'exporte une `dylib` Rust de cette taille]`). **Repli, si la borne est atteinte** : la bibliothèque se coupe en deux (`t3dd_dev_dylib_base` pour le socle, `t3dd_dev_dylib` pour le reste), chacune sous la borne ; si la coupe ne suffit pas, le mode dynamique est un **écart déclaré et daté pour Windows**, avec le nombre de symboles mesuré, et le critère de fin du point 8 le dit. (f) Pas d'optimisation à l'édition des liens dans ce mode : c'est un mode de développement. (g) **L'allocateur global** : le moteur pose son allocateur dans le **programme**, par `install_engine_allocator!` (`crates/t3dd_alloc/src/allocator.rs`), et les essais « zéro allocation » le leur par `install_counting_allocator!` (`counting.rs`) ; la bibliothèque standard dit qu'un `#[global_allocator]` ne se déclare qu'une fois dans un programme et ses dépendances (documentation de `std::alloc`, https://doc.rust-lang.org/std/alloc/index.html, lue le 2026-11-30). Que le code des crates prises dans la `dylib` passe bien par l'allocateur déclaré par le programme, et que l'allocateur qui compte voie leurs allocations, est `[à vérifier au départ du lot]`, **et probablement faux** : un contributeur du compilateur écrit que « l'allocateur global employé est fixé quand on lie une `dylib` » (bjorn3, forum interne du projet Rust, fil « Blazing fast unlinking », 1er juillet 2024, https://internals.rust-lang.org/t/blazing-fast-unlinking/21073?page=2, lu le 2026-11-30), et un autre que `#[global_allocator]` est « essentiellement non spécifié » pour la liaison dynamique (même fil, 3 juillet 2024) ; ce n'est pas une documentation, d'où la vérification. **Trois issues, dans cet ordre** (reprises après la seconde conformité, point 10 (d)) : (i) l'allocateur déclaré par le programme sert aussi le code de la bibliothèque : rien ne change ; (ii) **sinon, la bibliothèque installe elle-même l'allocateur du moteur**, avec le même choix que le programme (`memory.allocator`) : la ligne d'allocateur de la liste générée du jeu passe sous `#[cfg(not(feature = "dev-dynamic"))]`, et `dev-dynamic` transmet le choix à `t3dd_dev_dylib` par une option par valeur de `memory.allocator` ; `memory.*` rend alors exactement ce qu'il rend en statique ; seuls les essais « zéro allocation », dont l'allocateur qui compte s'installe dans chaque programme d'essai, ne tournent qu'en statique : l'étape `dynamic-link` les saute en le disant, et c'est un écart déclaré et daté, qui ne touche que ces essais ; (iii) si ni (i) ni (ii) ne tient, le moteur prend en développement dynamique l'allocateur du système, et **l'écart daté d'EX-5 (« comportement fonctionnel identique ») nomme ce qui change** : tout ce que `memory.*` lit de l'allocateur du moteur — son nom, sa version et ses statistiques (`memory.info`), le total et le non étiqueté du tas global (`memory.status`), ce que `memory.tag.list` en tire, le coup de pouce `memory.trim {scope: allocator}` (refusé ou d'un autre effet), et ce que la pression et `memory.allowed_bytes` lisent de ces chiffres —, le lot dressant la liste exacte d'après `core.md` §6 ; plus les essais « zéro allocation », comme en (ii).
3. **La mesure qui dit ce qu'on y gagne** : `dev.build_time.measure` en incrémental, sur `p1-simulation` en deux cas, « un fichier du jeu modifié » et « un fichier de `t3dd_ecs` modifié » (dépendants permis), avec et sans l'option `dev-dynamic` (passée par l'argument `cargo_args` de la mesure, point 1). Une série de 5 par cas, sur la machine de mesure ; plus le temps de démarrage de l'exemple dans les deux modes. **Règle, la seule** (accordée en place à W-M4 du §15.10 et à `BLD-F11` du §2, point 9) : DEC-130. `dynamic` devient le défaut de `dev.build.linking` (ce que `project.create` écrit dans les options par défaut d'un jeu neuf) s'il gagne au-delà du bruit sur les deux cas incrémentaux sans ralentir le démarrage au-delà du bruit ; sinon il reste un choix permis, documenté, jamais retiré. Publié au rapport ; Linux et Windows sont conçus sans être mesurés.
4. **Jamais dans un jeu livré, et un comportement identique** (repris après la conformité, point 9, puis après la seconde, point 10 (a)). **Trois filets, du plus tôt au plus tard** : (a) **par construction, dans le manifeste** : `dev-dynamic` implique `t3dd-development`, et les deux sorties d'un jeu livré, « test » et « production », ne l'activent jamais (`core.md` §3.2 : « test » n'active que `t3dd-test`, « production » aucune des deux) ; une sortie livrée ne peut donc pas prendre `dev-dynamic` sans devenir une sortie de développement, que les filets (b) et (c) refusent déjà ; `project.module.check` (outil `t3dd`, avant tout build) refuse un manifeste de jeu dont une option active `t3dd_dev_dylib` sans impliquer `t3dd-development`, et le message nomme `dev.build.linking`. **Le compilateur ne refuse plus rien selon le profil** : la première forme, un `compile_error!` dans `t3dd_dev_dylib` sans assertions de débogage, faisait échouer `cargo build --workspace --release` (l'étape `release` de `tools/check.sh`, une étape par défaut, puisque la crate est membre par défaut du workspace) et interdisait un build de développement optimisé, que rien ne demande d'interdire ; **ce qui reste du profil** : aucun build d'une crate du dépôt n'active `game-link`, donc `cargo build --workspace --release` construit une bibliothèque vide (essai `workspace_release_builds_with_dev_dylib_present`, qui joue `tools/check.sh release` la crate présente) ; (b) **dans l'outil qui prépare un jeu livré** : la marque de construction du programme dit les options avec lesquelles il a été construit (`core.md` §3.6), dont `dev-dynamic` : elle y entre **de droit**, puisque la marque nomme les options du jeu « qui changent son graphe », c'est-à-dire celles qui activent une dépendance ou une option d'une dépendance (`crates/t3dd_project/src/generate.rs`, fonction qui choisit ces options : une entrée `dep:` ou `crate/option` suffit), et `dev-dynamic` active `dep:t3dd_dev_dylib` (essai `build_mark_names_dev_dynamic` : `p1-simulation` construit avec l'option, sa marque la nomme et son graphe diffère ; sans, ni l'un ni l'autre) ; `project.module.check_presence` (outil `t3dd`, `core.md` ; la preuve d'une sortie « test » ou « production », `commandes.md` §3.2.3) refuse un programme dont la marque nomme cette option, ou dont le graphe résolu contient `t3dd_dev_dylib` ; ce contrôle tourne dans le dépôt d'un jeu, hors de celui du moteur, là où le jeu se prépare ; (c) **dans la CI de ce dépôt** : l'étape `module-presence` (`core.md`, lot `core-LT6`) le joue sur `p1-simulation` construit dans les deux sorties. `dev.crate_graph.check` refuse une crate du moteur qui dépendrait de `t3dd_dev_dylib` (seul un jeu la lie) et une double copie (point 2 (c)). **L'étape `dynamic-link`** construit et teste `p1-simulation` avec `dev-dynamic` : les mêmes essais passent dans les deux modes. Elle ne tourne que **nommée** (`on_demand_steps` de `tools/check.sh`) : un build complet de plus à chaque contrôle local coûterait du disque et du temps (DEC-131) ; elle tourne en CI à chaque porte, sur les trois systèmes, et au contrôle complet d'avant fusion de tout lot qui touche la façade, une crate qu'elle réexporte ou `t3dd_dev_dylib`, où l'agent qui conduit la nomme. **Les autres étapes ne l'allument jamais** : l'option `dynamic-linking` de `t3dd_engine` est déclarée liée à l'étape `dynamic-link` dans le manifeste de la façade (une clé de `[package.metadata.t3dd]`, à côté des options propres à une plateforme de DEC-117), si bien que `dev.features.list` la met à part, avec `t3dd_dev_dylib/game-link` et `dev-dynamic`, qui l'activent (la règle « et celles qui activent une telle option » existe, `xtask/src/features.rs` ; qu'elle suive une chaîne de deux options est `[à vérifier au départ du lot]`, sinon les trois options sont déclarées liées, chacune dans son manifeste) : `clippy-all-features`, `test-all-features` et `doc` restent statiques, et les essais « zéro allocation » y gardent leur allocateur qui compte. **La charge de C-1** (`cargo build` des membres par défaut, `crates/*`) gagne une bibliothèque partagée vide, sans dépendance : construite au froid, jamais refaite par les charges incrémentale et « sans changement ». Le lot rejoue une série de C-1 « moteur » au froid et en incrémental avant et après l'ajout de la crate, et publie l'écart ; un écart au-delà du bruit (DEC-130) est un défaut de performance, corrigé avant la fusion (DEC-080) en retirant la crate des membres par défaut (la liste `default-members` écrite crate par crate, les crates de `tools/crates.tsv` moins celle-ci).
5. **Le cache de build partagé : la décision « avant P2 » n'est pas prise.** Elle est écrite au §15.11 (la mesure `fresh-tree`, la règle de décision, le protocole « rapport de P1 »). La mesure n'a pas été jouée, et P2 a commencé. **Ce n'est pas une question pour le mainteneur** : la règle écrite tranche par la mesure. Seule l'installation de `sccache` sur sa machine lui serait demandée, si cette option gagne. **Lot de mesure `mesure-cache-build`** (agent de mesures, avec les séries existantes de `dev.build_time.run_series`) : les trois `seed` sur les trois charges du §15.11, puis la règle. **Avant la porte de P2**, écrit au rapport de P2. **La promesse « avant P2 » est manquée** : l'agent qui conduit l'écrit comme telle dans `docs/plan/ETAT.md` (une promesse non tenue, datée, avec sa nouvelle échéance), pas comme un simple déplacement d'échéance (point 9).
6. **« Modifier une crate recompile toutes celles qui en dépendent » : ce qui est visé** (EX-6 ; le §2 le disait tenu « en partie », sans lot). Cargo relance le compilateur sur toutes les crates qui dépendent d'une crate modifiée, quelle que soit la nature du changement ; l'incrémental de `rustc` borne alors le travail refait. **Ce qui est visé** : un changement **privé** (le corps d'une fonction non publique) dans une crate du socle ne coûte à ses dépendants que la relance de leur compilation, presque sans travail refait ; un changement de l'API publique les recompile pour de bon. **Ce que la spec demande n'est pas tenu en entier, et c'est un écart déclaré, accepté par le mainteneur** (repris après la conformité, M14, point 9, puis après la seconde, N10, point 10 (c)). **Ce que dit EX-6, lu dans la spec** : « la modification d'un module **feuille** ne recompile que ce module et ceux qui en dépendent par l'API publique ». La spec emploie « module feuille » dans sa table des coûts (§10), en face de « un en-tête du socle » : un module loin du socle, dont peu ou pas d'autres dépendent. EX-6 lui donne lui-même des dépendants (« ceux qui en dépendent par l'API publique ») : « feuille » n'y veut donc pas dire « sans dépendant » — l'exigence serait vide, et Cargo la tiendrait d'office. **La lecture retenue est la plus exigeante** : tout module hors du socle, dépendants compris ; le §2 qui lisait « feuille » comme « sans dépendant » est corrigé par ce point. **Ce que fait Cargo** : il relance le compilateur sur **tous** les dépendants d'une crate modifiée, y compris ceux qui n'en dépendent que par une partie privée ; l'incrémental de `rustc` borne le travail refait. **Ce qui n'est pas promis, et pourquoi** : la fonction `public-dependency` de Cargo (instable, https://doc.rust-lang.org/nightly/cargo/reference/unstable.html, lue le 2026-11-30) et l'objectif du projet Rust de la stabiliser (https://goals.rust-lang.org/2026/pub-priv.html, lu le 2026-11-30) servent à déclarer les dépendances dont les types sont montrés dans l'API, et à avertir quand une dépendance privée y paraît (RFC 3516, https://rust-lang.github.io/rfcs/3516-public-private-dependencies.html, résumé lu le 2026-11-30) ; **la page de l'objectif ne dit rien de la recompilation des dépendants** (son seul effet sur un build est un `cargo doc` plus court). Un autre objectif du projet Rust, « relink, don't rebuild » (https://goals.rust-lang.org/2025h2/relink-dont-rebuild.html, lu le 2026-11-30), vise exactement ce qu'EX-6 demande (« seuls les changements de l'interface publique d'une crate devraient faire recompiler les crates en aval »), mais il est à l'état « proposé », sans rien de stable ni de daté. **Aucun gain futur qui dépende de Rust n'est donc écrit comme acquis.** **Écart** : « un dépendant par une partie privée est relancé, presque sans travail refait » au lieu de « n'est pas recompilé » ; daté du 2026-11-30 ; **accepté par le mainteneur (DEC-271, questionnaire du 2026-11-30 : « Suivre les bonnes pratiques »)** : il reste écrit et daté ici, il est mesuré et son chiffre publié par le lot ci-dessous, rien n'est réorganisé (ni crate coupée en deux, ni outil de compilation à nous), et la spec n'est pas assouplie. **Pour itérer vite**, le moteur compte sur ce que font les projets Rust : des crates petites (Q-1), la liaison dynamique en développement (points 1 à 4), et le rechargement à chaud de DEC-203 — les données se rechargent partout (P4), le code se recharge sur le poste de développement par correctif binaire, la bibliothèque dynamique en secours (P7), et rien de cela n'est dans le jeu livré ; ce design n'en conçoit rien. **Le lot `outils-recompilation-dependants`** : **fichiers** `xtask/src/build_time/fixture.rs` et `xtask/src/build_time/probe.rs` (les seules lignes du cas neuf « corps privé changé » : modifier le corps d'une fonction privée de la crate nommée, dépendants permis, et lire le temps de chaque dépendant dans `cargo build --timings`), `xtask/src/commands/build_time.rs` (la seule valeur neuve de l'argument du cas), `bench/temps-de-build/README.md` (le cas et sa commande), la page `docs/manual/workspace-tools.md` (le cas, en anglais). **Dépendances** : un seul lot d'outillage à la fois sur `xtask/**` et `tools/check.sh` (comme `core-LT`) : il attend la fusion des lots ouverts sur ces fichiers, et ne part pas en même temps qu'`outils-dependances-publiques` ni que `build-liaison-dynamique`. **Critère de fin** : `tools/check.sh` passe ; la série « corps privé changé » sur `t3dd_base` et `t3dd_ecs` est jouée sur la machine de mesure et publiée (temps par dépendant, comparé au build complet de ce dépendant), et le rapport propose au mainteneur un seuil du « presque sans travail refait » (DEC-111). **Essais** : `private_body_change_case_edits_only_a_private_body` (le cas ne touche aucune signature publique, sur une crate d'essai), `private_body_change_reports_each_dependent` (chaque dépendant a son temps, lu dans `--timings`). **La série se rejoue à chaque montée de la chaîne épinglée** (le lot qui la monte la nomme dans son critère de fin) : si Cargo ou `rustc` cessent un jour de relancer un dépendant par une partie privée, le chiffre le montrera, et l'écart se fermera sur cette mesure, pas sur une annonce.
7. **Les dépendances publiques et privées : le contrôle vérifie les deux sens** (EX-2 ; **précise** la règle `public-deps` du §15.2). Aujourd'hui, `check_public_deps` (`xtask/src/crate_graph/modules.rs`) ne refuse qu'une dépendance déclarée publique qui n'est pas une dépendance. L'autre sens n'est pas vérifié, et la liste de `t3dd_ecs` est déjà fausse sans que le contrôle échoue. **Le contrôle doit refuser** : (a) `public-dep-undeclared` : l'API publique d'une crate (signature publique, champ public, réexport, borne de trait) nomme un élément d'une dépendance qui n'est pas dans sa liste `public-deps` ; (b) `public-dep-unused` : une dépendance de la liste que l'API publique ne nomme pas. **Comment** : par le contrôle du compilateur, s'il est stable dans la chaîne épinglée `[à vérifier au départ du lot : la clé « public » des dépendances de Cargo et le lint des dépendances privées exportées ; le 2026-11-30, la fonction `public-dependency` de Cargo est encore instable, mêmes sources qu'au point 6]` ; sinon par une lecture `syn` des signatures publiques, la même que `dev.math_api.check`, avec la même limite écrite (un alias de type local est suivi dans son fichier, pas au-delà). **Le lot `outils-dependances-publiques`** : `xtask/src/crate_graph/modules.rs` (les seules lignes de `check_public_deps`), `xtask/src/crate_graph/public_api.rs` (neuf), ses cas au corpus du §15.2, la page du manuel des outils, et, par exception, les seules lignes `public-deps` des `Cargo.toml` des crates que le contrôle trouve fausses (`t3dd_ecs` d'abord). **Dépendances** (ajoutées après la conformité, point 9) : un seul lot d'outillage à la fois sur `xtask/**` et `tools/check.sh` : il attend la fusion des lots ouverts sur ces fichiers et ne part pas en même temps qu'`outils-recompilation-dependants` ni que `build-liaison-dynamique` ; une ligne `public-deps` d'un `Cargo.toml` tenue par un lot ouvert attend la fusion de ce lot. Critère de fin : `tools/check.sh` passe sur tout le workspace, listes corrigées ; un cas fautif de chaque sens échoue. **Essais** : `public_dep_undeclared_is_refused` (une signature publique nomme un type d'une dépendance absente de la liste), `public_dep_unused_is_refused` (une dépendance de la liste que l'API publique ne nomme pas), `public_dep_through_reexport_is_seen`, `public_dep_through_trait_bound_is_seen`, `local_type_alias_is_followed_in_its_file`, et `workspace_public_deps_are_exact` (sur le vrai workspace).
8. **Le lot `build-liaison-dynamique`** (points 1 à 4 ; repris après la seconde conformité, point 10). **Fichiers** : `crates/t3dd_dev_dylib/**` (neuf ; son manifeste porte `design = "docs/design/workspace.md"`, l'option `game-link` et, derrière elle seule, la dépendance facultative à la façade) ; son entrée de `tools/crates.tsv` et la carte régénérée, dans le commit qui crée la crate (DEC-226) ; le `Cargo.toml` du workspace n'est pas touché (le motif `crates/*` prend la crate), sauf la ligne `default-members` si le repli de C-1 joue (point 4) ; dans `crates/t3dd_engine/` : `Cargo.toml` (les seules lignes de l'option `dynamic-linking` et de sa clé « liée à l'étape `dynamic-link` ») et `src/settings/build.rs` (les seules lignes du réglage de build `dev.build.linking`, lu sur cette option) ; dans `examples/p1-simulation` : les lignes de l'option `dev-dynamic` et de la dépendance facultative de son `Cargo.toml`, et la ligne `use` ; dans `xtask/` : `src/crate_graph/dependencies.rs` (les seules lignes qui refusent la bibliothèque dans le graphe d'une crate du moteur, et une double copie) et `src/features.rs` avec `src/crate_graph/platform_features.rs` (les seules lignes qui mettent à part une option liée à une étape, comme une option propre à une plateforme) ; l'étape `dynamic-link` de `tools/check.sh` (dans `on_demand_steps`) et sa ligne dans `.github/workflows/ci.yml` ; dans `crates/t3dd_project/` : les seules lignes de `project.module.check_presence` qui refusent la marque et le graphe, de `project.module.check` qui refusent une option activant `t3dd_dev_dylib` sans `t3dd-development`, et, **seulement si l'issue (ii) du point 2 (g) joue**, la ligne d'allocateur de la liste générée (`src/generate.rs`) ; la page du manuel des outils (`docs/manual/workspace-tools.md`, une section « Dynamic linking in development » : poser l'option à la main d'ici `project.build_setting.set`, ce qu'elle change, ce qu'elle ne fait jamais). **Le fichier `xtask/src/build_settings.rs` n'en est plus** : c'est `dev.build_settings.check`, qui ne construit rien (point 10 (b)). **Dépendances** : `core-L7b` (la façade complète, et `examples/p1-simulation`, qu'il crée) ; `core-LT6` (l'étape `module-presence`, qui joue le refus en CI) et `core-L8` (`t3dd_project` : `check_presence`, `check`, la liste générée) fusionnés ; la fusion des lots ouverts sur `tools/check.sh`, `xtask/**` et `.github/workflows/ci.yml` (un seul lot d'outillage à la fois, comme `core-LT` ; jamais en même temps qu'`outils-recompilation-dependants` ni qu'`outils-dependances-publiques`, avec qui il partage la page du manuel des outils, tenue par un seul lot à la fois). **Critère de fin** : `tools/check.sh dynamic-link` passe, et `tools/check.sh` aussi (étape `release` comprise, la crate présente), sur les trois systèmes de la CI — ou, si la borne de Windows est atteinte malgré la coupe en deux (point 2 (e)), sur macOS et Linux, avec l'écart daté de Windows et le nombre de symboles mesuré ; l'issue du point 2 (g) établie et écrite ((i), (ii), ou l'écart daté de (iii) avec la liste de ce qui change dans `memory.*`) ; un programme « production » ou « test » qui lie la bibliothèque est refusé par `project.module.check_presence`, et un manifeste dont une option l'active sans `t3dd-development` par `project.module.check` ; la série de C-1 « moteur » avant et après est publiée (point 4) ; la mesure du point 3 est publiée, et le défaut de `dev.build.linking` est posé par sa règle. **Essais** : `dynamic_and_static_give_same_results` (l'étape elle-même), `shipped_game_refuses_dev_dylib` (la marque lue par `check_presence`), `build_mark_names_dev_dynamic` (point 4 (b)), `dev_dynamic_must_imply_development` (`project.module.check`), `workspace_release_builds_with_dev_dylib_present` (`tools/check.sh release`, la crate présente), `engine_crate_never_depends_on_dev_dylib`, `no_crate_linked_twice`, `linking_setting_reads_the_build` (`setting.get dev.build.linking` rend `static` sans l'option, `dynamic` avec ; l'écrire rend `setting.build_time`), `dynamic_linking_options_kept_out_of_the_feature_list` (`dev.features.list` ne rend ni `dev-dynamic`, ni `game-link`, ni `dynamic-linking`), `dynamic_mode_uses_the_engine_allocator` (`[à vérifier]` du point 2 (g) : laquelle des trois issues). `release_build_refuses_dev_dylib` et `linking_setting_sets_the_feature` de la première forme tombent avec le filet de compilation et la lecture par un outil qu'elles éprouvaient (point 10 (a) et (b)).
9. **Ce que la conformité du 2026-11-30 a trouvé** (commit `aae3663e`, avec `commandes.md` 43 points 60 à 65, `scene.md` 20 et 21, l'amendement 30 ; pour cet amendement M12 à M15 et les mineurs 10 à 13 ; tout est confirmé par l'architecte ; repris en place le même jour). (a) **M12, juste** : W-M4 (« dans le bruit, coupée ») et `BLD-F11` (« un seul modèle de liaison, statique ») contredisaient le point 3. **Changé** : une seule règle, celle du point 3 ; W-M4 (§15.10) et `BLD-F11` (§2) accordés en place. (b) **M13, juste** : `module-presence` et `game-release` n'existent pas encore dans `tools/check.sh` (`core-LT6`), et un contrôle de la CI de ce dépôt ne couvre pas un jeu hors du dépôt. **Changé** : trois filets (point 4) : à la compilation, dans `project.module.check_presence` de l'outil `t3dd` là où un jeu se prépare, et en CI ; dépendances `core-LT6` et `core-L8` (point 8). (c) **M14, juste** : EX-6 n'est pas tenu en entier et ne l'était pas déclaré. **Changé** : écart daté (point 6), question au mainteneur (ci-dessous) ; les deux lots d'outillage complétés (fichiers, dépendances, critère de fin, essais : points 6 et 7). (d) **M15, juste** : l'allocateur global dans une bibliothèque partagée, et la borne de symboles de Windows sans repli. **Changé** : point 2 (e) et (g), chacun `[à vérifier]` avec un repli et un écart daté ; critère de fin du point 8. (e) **Mineur 10, juste** : point 2 (c) et (d), sources citées, `[à vérifier]`. (f) **Mineur 11, juste** : la ligne du réglage complète, et comment il pose l'option (point 1). (g) **Mineur 12, juste** : `dynamic-link` ne tourne que nommée, `.github/workflows/ci.yml` est dans les fichiers (points 4 et 8). (h) **Mineur 13, juste** : la promesse « avant P2 » est dite manquée (point 5). **Écarté** : rien. **La question pour le mainteneur (EX-6)** a été posée le 2026-11-30, sous une seconde forme (la première, écrite ici, promettait aux options 1 et 3 un gain que rien n'établit : point 10 (c)) ; **sa réponse est DEC-271** : « Suivre les bonnes pratiques » (l'écart accepté, écrit et daté, mesuré et publié ; l'itération rapide par les petits modules, la liaison dynamique en développement et le rechargement à chaud de DEC-203) ; écartés par lui : couper les gros modules en deux, notre propre outil de compilation, assouplir la spec. Le point 6 l'écrit.
10. **Ce que la seconde conformité du 2026-11-30 a trouvé** (commit `dbe66d76`, avec `commandes.md` 43 points 60 à 66, `scene.md` 20 et 21, `frame.md` 23, `gpu.md` 12 et l'amendement 30 ; non conforme dans l'ensemble, 0 bloquant, 10 majeurs, 15 mineurs ; pour cet amendement N8, N9, N10 et les mineurs 13, 14 et une part du 10 ; tout est confirmé par l'architecte, sur le texte, sur `tools/check.sh`, le `Cargo.toml` du workspace et `crates/t3dd_project` ; repris en place le même jour). (a) **N8, juste** : le `compile_error!` sans assertions de débogage faisait échouer `cargo build --workspace --release` (`tools/check.sh`, étape `release`), la crate étant membre par défaut ; et un `cargo build` simple, la charge « moteur » de C-1, aurait lié tout le moteur en bibliothèque partagée. **Changé** (points 1, 4 et 8) : tout le contenu de `t3dd_dev_dylib` est derrière son option `game-link`, qu'aucun build du dépôt n'active : la crate est vide dans un build du workspace ; le filet de compilation est remplacé par un filet **par construction** (`dev-dynamic` implique `t3dd-development`, que les sorties livrées n'activent jamais ; refusé avant tout build par `project.module.check`) ; les options de la liaison dynamique sont mises à part de `dev.features.list` ; la charge de C-1 gagne une bibliothèque vide, mesurée avant et après, retirée des membres par défaut si l'écart dépasse le bruit ; essai `workspace_release_builds_with_dev_dylib_present`. **Ce que cela change à la promesse** : « jamais dans un jeu livré » reste entier (trois filets) ; « seulement le profil `dev` » devient « seulement la sortie de développement, quel que soit le profil » : un build de développement optimisé peut lier en dynamique, et rien dans la spec ne l'interdit (EX-5 : « dynamique en développement, statique pour la livraison »). Comment fait un autre moteur écrit en Rust : Bevy n'interdit pas un build optimisé lié en dynamique ; il conseille de ne pas mettre son option de liaison dynamique parmi les options par défaut, parce qu'une option de Cargo s'éteint mal, et de garder la ligne `use` sous les assertions de débogage, pour ne pas livrer la bibliothèque par mégarde (documentation de `bevy_dylib`, https://docs.rs/crate/bevy_dylib/latest, lue le 2026-11-30). Ici la livraison passe par les sorties « test » et « production », construites sans `t3dd-development` (`core.md` §3.2), donc sans les options par défaut qui la portent (la lecture demandée à `core.md`, point 1) ; et même sans cette lecture, `dev-dynamic` implique `t3dd-development`, qu'une sortie livrée n'a jamais : le risque de livrer la bibliothèque est fermé par la sortie, pas par le profil, et `setting.get dev.build.linking` dit toujours la liaison réelle. (b) **N9, juste** : aucune commande de `t3dd` ne construit un jeu, et `xtask/src/build_settings.rs` est `dev.build_settings.check`, qui ne construit rien : le réglage n'agissait sur aucun build de tous les jours. **Changé** (point 1) : un développeur construit et lance son jeu par `cargo run` dans son dossier ; `dev.build.linking` est un réglage de build à choix (`reglages.md` §3.13), donc l'option `dev-dynamic` posée dans les options par défaut du manifeste du jeu, au même endroit que `t3dd-development` : Cargo le lit à chaque build, par tous les chemins ; il s'écrit par `project.build_setting.set` (`reglages.md` §9) ou à la main, et se relit par `setting.get` sur la constante de l'option `dynamic-linking` de la façade. **Demandé ailleurs** (liste rendue à l'agent qui conduit) : à `core.md` §3.2, dire où un build de développement active `t3dd-development` ; à `reglages.md`, nommer le lot qui écrit `project.build_setting.set`. (c) **N10, juste** : la question d'EX-6 promettait aux options 1 et 3 un gain que rien n'établit (la fonction `public-dependency` sert un avertissement sur les dépendances privées montrées dans l'API, pas la recompilation : vérifié, sources au point 6), et « feuille » n'était pas lue. **Changé** : la question a été reposée au mainteneur par l'agent qui conduit, qui a répondu (DEC-271) ; le point 6 écrit sa réponse, l'écart accepté, daté et mesuré, sans aucun gain futur de Rust écrit comme acquis (l'objectif « relink, don't rebuild » du projet Rust est cité comme un travail proposé, pas comme une promesse), la série rejouée à chaque montée de la chaîne ; « feuille » est lue dans la spec (point 6, et la ligne d'EX-6 du §2 accordée en place) ; le lien avec DEC-203 tient en une phrase, rien de P7 n'est conçu ici. L'option de coupe que proposait la conformité (une crate d'interface et une d'implémentation) est celle que le mainteneur a écartée (« couper les gros modules en deux ») ; elle n'est pas écrite. (d) **Mineur 13, juste** : le repli « allocateur du système » changeait ce que rend `memory.*` sans que l'écart d'EX-5 le dise. **Changé** (point 2 (g)) : trois issues dans l'ordre, la deuxième (la bibliothèque installe l'allocateur du moteur, avec le même choix) gardant `memory.*` identique ; la troisième nomme ce qui change à l'écart ; source trouvée : « l'allocateur global est fixé quand on lie une `dylib` », d'un contributeur du compilateur, qui rend l'issue (i) peu probable. (e) **Mineur 14, juste** : rien ne disait que `dev-dynamic` entre dans la marque de construction. **Vérifié sur le code** : la marque nomme les options du jeu qui activent une dépendance (`crates/t3dd_project/src/generate.rs`, la fonction qui les choisit) ; `dev-dynamic` active `dep:t3dd_dev_dylib`, elle y entre donc de droit ; écrit au point 4 (b), essai `build_mark_names_dev_dynamic`. (f) **Mineur 10, pour ces lots** : les lignes de `build-liaison-dynamique`, `outils-recompilation-dependants`, `outils-dependances-publiques` et `mesure-cache-build` à écrire dans `docs/plan/P1-lots.md` sont rendues à l'agent qui conduit ; la page `docs/manual/workspace-tools.md`, tenue par les trois lots d'outillage, l'est par un seul à la fois, ce qui suit déjà de leur mise en série (point 8). (g) **Écarté** : rien.


### Amendement 33 (2026-12-06 ; écrit par l'architecte d'après l'audit OpenCode du 2026-12-05 ; validé par : DEC-233, par l'agent qui conduit, le 2026-12-06, après trois lectures de conformité (`.claude/worktrees/comptes-rendus/conformite/audit-amendements-groupe-1-conformite-2026-12-06.md`, `…-groupe-1-conformite-2-…`, `…-groupe-2-conformite-…`, `audit-amendements-conformite-3-2026-12-06.md`), tout versé, la dernière reprise relue par lui (DEC-243))

Le dernier amendement de ce design sur `develop` (`940b963e6`) est le 32 : ce brouillon garde le numéro 33. Points 1 à 8 avec `core.md` amendement 36 ; points 9 à 13 avec `commandes.md` amendement 50, `ordonnanceur.md` amendement 40 et `reglages.md` amendement 29 point 2 (numérotés 48, 38 et 29 dans leurs brouillons). **Relu le 2026-12-06** dans `develop` à `940b963e6` : les crates de macros n'ont pas changé depuis l'audit (aucun point réglé) ; `xtask/src/crate_graph/{games.rs, mod.rs}` ont été touchés par `lot/P1-outillage-bancs-communs` (`f7ede25c8`), sans rien changer à ce que les points 9 à 13 lisent (`Dependency::kind`, `features`, `rename`, `Package::features`, `manifest.rs` ; `find_cycles`, `layers.rs:195`). **Repris le 2026-12-06 après la conformité du groupe 1** (`.claude/worktrees/comptes-rendus/conformite/audit-amendements-groupe-1-conformite-2026-12-06.md`, G1, G2, M1, M2, M3, M5, m5) : la règle des deux barrières au point 12, l'ordre du lot des macros, le contrôle des jeux qui refuse `t3dd_macro_support`, `bench/shared` et `t3dd_controls` au lot d'outillage. Les écarts de la première conformité (`.claude/worktrees/comptes-rendus/conformite/audit-amendements-core-workspace-conformite-2026-12-05.md`, M4 et m7 ; les points 9 à 13, qu'elle n'avait pas relus en profondeur, relus ici) sont versés.

L'audit du code du 2026-12-05 (`.claude/worktrees/comptes-rendus/audit-code-2026-12-05/`, `moteur-commandes.md` D5, `moteur-reglages.md`, synthèse §3.5) trouve environ 120 lignes écrites deux à quatre fois dans les crates de macros procédurales du moteur, et, pour une même faute de l'auteur d'un attribut, des messages différents d'une macro à l'autre. Une crate `proc-macro` ne peut exporter que des macros : partager ces aides demande une crate ordinaire. **Décision : une crate de support, neuve.** Ce design la porte parce qu'elle est un outil de l'espace de travail, qu'aucun système du moteur ne possède, et qu'elle n'entre jamais dans un jeu livré. **Aucune promesse retirée (DEC-264)** : chaque attribut accepté aujourd'hui l'est encore, chaque attribut refusé l'est encore ; seuls trois textes de refus deviennent un seul. Le statut et le bloc « Validation » ne changent pas.

1. **Le constat, vérifié dans le code** (`develop` à `996af51d2`). (a) `set_once` est écrite trois fois au corps identique (`crates/t3dd_command_macros/src/attrs.rs:212`, `crates/t3dd_reflect_macros/src/attrs.rs:184`, `crates/t3dd_settings_macros/src/attrs.rs:229`) ; `pass_over` deux fois (`t3dd_command_macros/src/attrs.rs:634`, `t3dd_settings_macros/src/attrs.rs:703`) ; la recherche d'un mot dans une liste deux fois, sous deux noms (`word_named`, `t3dd_command_macros/src/attrs.rs:204` ; `find_word`, `t3dd_settings_macros/src/attrs.rs:238`), avec le même type `Words<T>` écrit deux fois (`:12`, `:20`) ; les drapeaux trois fois (`set_flag` de `t3dd_command_macros`, `:221`, et de `t3dd_reflect_macros`, `:193` ; `flag` et `flag_at` de `t3dd_ecs_macros/src/names.rs:69`, `:79`) ; la lecture des commentaires `///` deux fois (`doc_of`, `t3dd_reflect_macros/src/attrs.rs:203` ; `doc_line`, `t3dd_command_macros/src/attrs.rs:595`). (b) **Trois réponses à la même faute**, un drapeau écrit avec une valeur (`#[…(admin = true)]`) : `t3dd_ecs_macros` dit « `` `key` takes no value: write `key` alone `` » (`names.rs:56`) ; `t3dd_command_macros` dit « this key is a flag: written alone, without a value » (`attrs.rs:223`) ; `t3dd_reflect_macros` ne le regarde pas (`set_flag` ne lit que le drapeau) et laisse `syn` refuser la suite par un message qui ne nomme pas la clé. Le refus d'une clé donnée deux fois, lui, a déjà le même texte partout (« this key is given twice »).
2. **La crate.** **Nom** : `t3dd_macro_support`. **Couche** : 1, celle des quatre crates qui la prennent (`t3dd_ecs_macros`, `t3dd_reflect_macros`, `t3dd_command_macros`, `t3dd_settings_macros`) ; elle ne dépend d'aucune crate du moteur, si bien qu'aucune couche ne la contraint plus bas. **Sorte** : bibliothèque ordinaire (`lib`), jamais `proc-macro`. **Dépendances** : `syn`, `quote`, `proc-macro2`, déjà dans l'arbre et déjà prises par les quatre crates, mêmes versions et options (`[workspace.dependencies]`) ; **aucun paquet neuf**, aucune licence neuve. **Place dans le graphe** : `syn` → `t3dd_macro_support` → les quatre crates de macros ; aucune crate du moteur n'en dépend, ni d'exécution ni d'essai ; une crate de macros n'est construite que pour la machine qui compile, si bien que **la crate n'entre jamais dans un jeu livré** (seules les quatre crates de macros la prennent) ; **le contrôle des jeux le tient** (m5 de la conformité du groupe 1) : `dev.crate_graph.check` (`xtask/src/crate_graph/games.rs`) refuse qu'une crate d'un jeu atteigne `t3dd_macro_support` par une dépendance qui ne passe pas par une crate de macros (`proc-macro`), dont la compilation tourne sur la machine qui construit et n'entre jamais dans le programme ; refus `Violation::MacroSupportInGame { game, path }`, qui nomme le chemin ; essais : `macro_support_reached_by_a_game_is_refused` (une crate d'essai d'un jeu qui la prend en dépendance normale ; faute : le refus non lu → accepté, vu rouge) et `macro_support_behind_a_macro_crate_is_accepted` (faute : tout chemin refusé → les quatre crates de macros refusées) ; codé par le lot `P1-audit-macros`, qui gagne `xtask/src/crate_graph/{games.rs, violation.rs}` (ces lignes) et attend donc aussi que `P1-outillage-test-support`, seul autre lot sur `xtask/**`, ait fusionné. **Ligne de `tools/crates.tsv`** : `t3dd_macro_support	P1	1	docs/design/workspace.md	lib	Shared parsing helpers of the procedural macro crates: keys set once, flags, word lists, doc comments, one message per fault.` ; la carte régénérée (`dev.crate_map.generate`), dans le commit qui crée la crate (DEC-226) ; manifeste : `[package.metadata.t3dd]` (`chantier = "P1"`, `couche = 1`, `design = "docs/design/workspace.md"`), sans `web-target` (la crate ne compile que sur la machine qui construit).
3. **Ce qu'elle porte** (esquisses, chacune écrite une fois) : `pub type Words<T> = &'static [(&'static str, T)]` ; `pub fn word_named<T: Copy>(words: Words<T>, text: &str) -> Option<T>` ; `pub fn set_once<T>(slot: &mut Option<T>, value: T, meta: &ParseNestedMeta) -> syn::Result<()>` ; `pub fn flag(slot: &mut bool, meta: &ParseNestedMeta) -> syn::Result<()>` et `pub fn flag_at(slot: &mut Option<Span>, meta: &ParseNestedMeta) -> syn::Result<()>`, qui refusent toutes deux une valeur puis un second passage ; `pub fn pass_over(meta: &ParseNestedMeta) -> syn::Result<()>` ; `pub fn doc_line(attr: &Attribute) -> Option<String>` et `pub fn doc_of(attrs: &[Attribute]) -> String` (les lignes `///` sans l'espace qui suit les barres, jointes par des sauts de ligne). **Un message par faute**, en constantes de la crate : la clé donnée deux fois, « this key is given twice » (inchangé) ; le drapeau écrit avec une valeur, la forme de `t3dd_ecs_macros`, la plus utile parce qu'elle nomme la clé et dit quoi écrire : « `` `key` takes no value: write `key` alone `` ». **Ce qui reste dans chaque crate** : ses clés, ses listes de mots, ses règles ; la crate de support ne connaît aucun attribut. **Génériques dans une API publique entre crates** (`07-conventions-rust.md`, « sauf justification dans le design ») : `word_named` et `set_once` le sont ; justification : la règle sert la recompilation du moteur et du jeu, que cette crate ne touche jamais (elle ne vit que dans la compilation des macros) ; une version par type de valeur triplerait les fonctions pour rien.
4. **Ce que voit une personne** : un drapeau écrit avec une valeur est refusé par les quatre macros avec le même texte, qui nomme la clé ; sous `#[reflect(…)]`, ce refus remplace celui de `syn`. Rien d'autre ne change.
5. **Coût.** À l'exécution : aucun (rien n'entre dans un programme). À la compilation : une crate de quelques centaines de lignes entre `syn` et les quatre crates de macros, qui l'attendent ; **non mesuré, mesuré par le lot** : C-1 « moteur » au froid et en incrémental, avant et après (`cargo xtask call dev.build_time.run_series --args '{"name": "<nom>", "mode": "cold"}'` puis `"mode": "incremental"`, `bench/temps-de-build/README.md` ; m7 de la conformité), la série d'avant prise avant toute ligne de code, publiée au compte rendu ; un écart au-delà du bruit (DEC-130) arrête la fusion et va au mainteneur par questionnaire (DEC-088), chiffres à l'appui : la crate contre les copies (seul lui retire « un seul endroit pour ce qui est commun »).
6. **Essais**, chacun vu rouge sur sa faute posée : `a_key_given_twice_is_refused_once` (dans la crate, sur un `ParseNestedMeta` lu par `syn::parse::Parser` ; faute : `set_once` qui écrase → aucun refus) ; `a_flag_with_a_value_names_its_key` (le texte attendu mot pour mot ; faute : le message de `t3dd_command_macros` → l'essai tombe) ; `doc_lines_keep_their_inner_spaces` (deux lignes `///`, une seule espace retirée en tête de chacune ; faute : `trim` → les retraits perdus) ; `pass_over_skips_a_value_and_a_list` ; dans chaque crate de macros, les essais d'attributs existants (`t3dd_ecs_macros/src/attribute_tests.rs`, `t3dd_command_macros/src/set/tests.rs`…) passent, ceux qui attendaient l'ancien texte du drapeau repris au texte unique, et un essai neuf dans `t3dd_reflect_macros` : `a_reflect_flag_with_a_value_names_its_key` (faute : le drapeau sans la lecture de la valeur → le refus de `syn`).
7. **Écarté.** (a) **Garder les copies** : la règle « chaque besoin commun a une seule crate qui le porte » (`07-conventions-rust.md`, DEC-072) et trois messages pour une faute. (b) **Les mettre dans `t3dd_base`** : le socle ne prend pas `syn`, et sa recompilation touche tout le moteur (Q-D1 de `core.md`). (c) **Un fichier partagé par `include!`** : quatre copies compilées, aucun lieu dans le graphe, un chemin relatif hors de chaque crate que l'outillage ne suit pas. (d) **Une seule crate de macros pour les quatre systèmes** : elle recompilerait toutes les dérivations à chaque changement d'une seule, contre D14.
8. **Le lot `P1-audit-macros`** (lot court neuf, hors de `P1-lots.md` ; il n'est pas lancé par cet amendement). **Fichiers** : `crates/t3dd_macro_support/**` (neuf) ; sa ligne de `tools/crates.tsv` et `docs/architecture/crates.md` régénéré ; dans les quatre crates de macros, leur `Cargo.toml` (la dépendance) et les seules fonctions de la liste du point 1 avec leurs appels : `crates/t3dd_command_macros/src/attrs.rs`, `crates/t3dd_reflect_macros/src/attrs.rs`, `crates/t3dd_settings_macros/src/attrs.rs`, `crates/t3dd_ecs_macros/src/names.rs`, et leurs essais d'attributs (`t3dd_ecs_macros/src/attribute_tests.rs`, `t3dd_command_macros/src/set/tests.rs`, celui de `t3dd_reflect_macros`) ; `xtask/src/crate_graph/{games.rs, violation.rs}` (ces lignes : le refus de `t3dd_macro_support` dans un jeu, point 2 ; m-f) ; `Cargo.lock`. **Ordre** : ligne 14 de le tableau « Ordre des lots de l'audit du 2026-12-05 » de `core.md` amendement 36, le seul texte de l'ordre (après la branche de l'éditeur, `core-L7b`, `P1-outillage-test-support`, `P1-audit-socle` et `P1-audit-ordonnanceur`, qui tiennent avec lui `Cargo.lock`, `xtask/**`, `tools/crates.tsv` et la carte). **Critère de fin** : `tools/check.sh` passe ; la mesure du point 5 publiée ; les essais du point 6 verts, chacun vu rouge.
9. **Seconde partie : l'option `test-support` tenue par le contrôle du graphe des crates** (demandée par `commandes.md` amendement 50 point 1 (c) (iii) et (e), que `ordonnanceur.md` amendement 40 point 1 applique à `t3dd_tasks` et `t3dd_topology` ; vérifiée dans `xtask/src/crate_graph` à `996af51d2`, relue à `940b963e6`). **Le constat** : rien ne refuse aujourd'hui qu'une option d'aides d'essai soit allumée par une dépendance normale ou par une option, ce qui la ferait entrer dans un jeu livré (DEC-101) ; et une dépendance d'essai d'une crate sur elle-même, le contournement de Cargo dont les essais d'intégration de la crate propriétaire ont besoin (rust-lang/cargo#2911), est une arête d'un nœud vers lui-même que `find_cycles` (`xtask/src/crate_graph/layers.rs:195`) rend comme un cycle, au titre de la règle « Toutes les sortes de dépendances sont suivies » de ce §3.3. **Ce que le contrôle lit déjà** : chaque déclaration de dépendance avec sa sorte et les options qu'elle allume (`Dependency::kind`, `features`, `xtask/src/crate_graph/manifest.rs`), et les options de chaque paquet avec ce qu'elles allument (`Package::features`) : aucune lecture neuve de Cargo.
10. **S'ajoute au §3.3**, après « Toutes les sortes de dépendances sont suivies », ce texte : « **Une option `test-support` n'est allumée que par une déclaration de `[dev-dependencies]`** ; elle est refusée quand une déclaration de `[dependencies]` ou une option d'une crate l'allume, et quand elle-même allume une dépendance ou une option (elle s'écrit `test-support = []`). Une dépendance d'essai d'une crate sur elle-même qui n'allume que `test-support` n'est pas un cycle. » **La règle neuve de `dev.crate_graph.check`**, sur les membres de l'espace de travail : (a) une déclaration dont la sorte n'est pas « développement » (normale ou de script de build, quelle que soit sa plateforme) et qui allume `test-support` est refusée (`Violation::TestSupportOutsideTests { from, to }`) ; une déclaration de `[target.'cfg(…)'.dev-dependencies]` est de développement ; (b) une option d'un paquet dont une valeur allume `test-support` d'une dépendance (`dep/test-support` ou `dep?/test-support`) est refusée (`Violation::TestSupportByFeature { package, feature }`) ; (c) une option `test-support` dont la liste n'est pas vide est refusée (`Violation::TestSupportTurnsOn { package, turned_on }`) ; (d) avant la recherche des cycles, l'arête de développement d'une crate vers elle-même dont les options allumées sont exactement `["test-support"]` **et qui n'est pas renommée** (`Dependency::rename` vide : Cargo ignore une dépendance sur soi-même renommée, rust-lang/cargo#9454) est retirée ; toute autre arête d'une crate vers elle-même reste un cycle, renommée comprise ; (e) **une option du paquet lui-même qui allume sa propre option `test-support`** (`default = ["test-support"]`, ou `foo = ["test-support"]` : la valeur nue, sans `dep/`) est refusée (`Violation::TestSupportByFeature { package, feature }`, le même refus que (b)) : elle ferait entrer les aides dans tout build qui prend l'option, `default` dans tout jeu livré (M4 de la conformité : ni (a), ni (b), qui ne visait que `dep/…`, ni (c) ne la voyaient, alors que le texte du §3.3 le promet). **Le risque de Cargo, écrit** : la dépendance d'une crate sur elle-même est tolérée, non documentée ; rust-lang/cargo#9518 (ouvert, `A-edition-next`, lu le 2026-12-06) dit que l'équipe de Cargo veut l'interdire un jour ; ce jour-là, (d) n'a plus d'objet (point 12). Le message de chaque refus nomme la crate, la déclaration ou l'option, et dit la seule forme admise. **Coût** : une passe sur les déclarations et les options déjà lues, dans un contrôle hors du moteur ; rien dans aucun programme.
11. **Essais** (module d'essai de la règle, sur des espaces de travail d'essai, comme les autres règles de l'outil), chacun vu rouge sur sa faute posée : `test_support_turned_on_by_a_normal_dependency_is_refused` (faute : la sorte de la déclaration non lue → accepté) ; `test_support_turned_on_by_a_build_dependency_is_refused` (même faute) ; `test_support_turned_on_by_a_feature_is_refused` (deux formes, `dep/test-support` et `dep?/test-support` ; faute : la forme faible non reconnue → la seconde acceptée) ; `test_support_that_turns_on_anything_is_refused` (`test-support = ["dep:foo"]` ; faute : la liste non lue → acceptée) ; `test_support_from_a_platform_test_dependency_is_accepted` ; `test_support_turned_on_by_its_own_package_is_refused` (deux formes, `default = ["test-support"]` et `foo = ["test-support"]` ; faute : la valeur nue non lue, seule `dep/test-support` reconnue → acceptées) ; `a_renamed_self_test_dependency_is_a_cycle` (faute : le renommage non lu → l'arête retirée, aucun cycle rendu) ; `a_self_test_dependency_on_test_support_is_no_cycle` (faute : l'arête gardée → un cycle d'un nœud rendu) ; `a_self_test_dependency_with_another_feature_is_a_cycle` (faute : toute arête vers soi retirée → aucun cycle rendu) ; et l'essai sur le vrai espace de travail passe avec les options des lots qui les ajoutent.
12. **Ce qui n'est pas écrit ici** : la règle des aides elles-mêmes (le module `src/test_support.rs`, sa condition, le commentaire de l'option) est celle de `commandes.md` amendement 50 point 1 (b) ; la lecture du code sous `cfg(any(test, all(feature = "test-support", debug_assertions)))`, la règle des deux barrières (`docs/regles/07-conventions-rust.md`, « Les aides d'essai partagées entre crates »), et sous `cfg(any(test, feature = "test-support"))` pour ses seules exceptions nommées, par le contrôle des valeurs en dur est écrite par `reglages.md` amendement 29 point 2, codée par le même lot ; la dépendance d'essai d'une crate sur elle-même reste `[à vérifier]` par le premier lot qui l'écrit (`commandes.md` amendement 50 point 1 (b) (4)) ; si Cargo la refuse, la partie (d) de la règle n'a plus d'objet et reste sans effet.
13. **Le lot `P1-outillage-test-support`** (lot court neuf, hors de `P1-lots.md`, pas lancé par cet amendement ; le brouillon le nommait `P1-audit-test-support`, le nom que `commandes.md` donne au lot des options, qui vient après lui : G2 de la conformité de `commandes.md`, un nom par lot) ; son ordre : ligne 3 de le tableau « Ordre des lots de l'audit du 2026-12-05 » de `core.md` amendement 36, le seul texte de l'ordre ; il n'attend rien (`P1-outillage-bancs-communs`, qu'il attendait, est fusionné, `f7ede25c8`), et `P1-audit-test-support` et `P1-audit-macros` l'attendent. Il code aussi `reglages.md` amendement 29 point 2 (`xtask/src/hardcoded/reader.rs`, `xtask/tests/hardcoded/{admitted,refused}.rs`). **Fichiers** : `xtask/src/crate_graph/test_support.rs` (neuf, la règle et ses essais), `xtask/src/crate_graph/mod.rs` (l'appel de la règle), `xtask/src/crate_graph/layers.rs` (les seules lignes qui retirent l'arête de (d) avant `find_cycles`), `xtask/src/crate_graph/violation.rs` (les trois refus et leurs messages), la page du manuel des outils (`docs/manual/workspace-tools.md`, la règle en anglais), et ce §3.3 accordé à la validation ; `reglages.md` amendement 29 point 2 (`xtask/src/hardcoded/reader.rs`, `xtask/tests/hardcoded/{admitted,refused}.rs`) ; et **`bench/shared` passé sous deux barrières** (`bench/shared/src/{lib.rs, profile.rs}`, le commentaire de l'option dans `bench/shared/Cargo.toml` ; M5 de la conformité du groupe 1 : ses aides ne servent que sous `cargo test`, avec les assertions, si bien qu'il n'est pas une exception). **`t3dd_controls`** (M3) : la branche de l'éditeur (`apercu/relecture`) porte déjà l'option à deux barrières ; **celui des deux qui fusionne en second s'aligne sur l'autre** : si l'éditeur fusionne d'abord, l'essai sur le vrai espace de travail (point 11) et l'échantillon des valeurs en dur l'acceptent dans ce lot ; si ce lot fusionne d'abord, la branche de l'éditeur reprend `develop` et passe les deux contrôles avant de fusionner. **Critère de fin** : `tools/check.sh` passe ; les essais du point 11 verts, chacun vu rouge.

### Amendement 34 (2026-12-08 ; validé par : DEC-233, par l'agent qui conduit, le 2026-12-08, après deux tours de relecture complète (le dernier lu par lui, DEC-243) et la conformité du lot (`.claude/worktrees/comptes-rendus/conformite/p1-banc-build-feuille-conformite-2026-12-08.md`, tout versé à `f3f15f7fe`))

Lot court d'outillage `P1-banc-build-feuille`, écart ouvert « mesure C-1 », (b), de `docs/plan/ETAT.md`. Le statut et le bloc « Validation » ne changent pas. **Aucune promesse retirée (DEC-264)** : la mesure incrémentale refuse toujours une crate qui a des dépendants sans `allow_dependents` ; `modified_crate` nomme toujours la crate qu'on veut ; la mesure « socle » (`t3dd_base` avec dépendants) ne change pas ; seul le défaut, quand aucune crate n'est nommée, change.

1. **Le constat, vérifié dans le code** (`develop` à `896605cec`). Le §3.4 dit : « La crate modifiée par défaut est `t3dd_engine`, la façade, en couche 5 : aucune crate du moteur n'en dépend » ; le §9 donne à `--modified-crate` le défaut « `t3dd_engine` : façade dont rien ne dépend » ; la table des charges de l'amendement 1 (§15.10) écrit « incrémental (`t3dd_engine`) » ; l'outil l'avait en dur (`xtask/src/build_time.rs:118`, `DEFAULT_MODIFIED_CRATE`) et `bench/temps-de-build/README.md` la disait « feuille du graphe ». **Ce n'est plus vrai** : `t3dd_editor`, membre par défaut, dépend de `t3dd_engine`. `dev.build_time.run_series` avec `"mode": "incremental"` seul est refusé (statut 2, `NotALeaf`, « `t3dd_engine` is not a leaf crate: t3dd_editor depend(s) on it ») : la commande de C-1 que donne le README ne tourne plus.
2. **Décision : le défaut se lit dans le graphe, à chaque mesure, et n'est écrit nulle part.** Parmi les membres par défaut de l'espace de travail mesuré (ceux qu'un `cargo build` simple nomme ; dans le dépôt, `crates/*`) dont **aucun membre de l'espace de travail** ne dépend, dépendances d'essai mises à part, **et qui ont une bibliothèque ou un exécutable où poser la sonde**, **celui qui dépend, directement ou non, du plus de membres** ; à égalité, le premier par nom. Aucun : refus, statut 2, qui dit de nommer la crate (`modified_crate`) et, au besoin, `allow_dependents`. **Cette règle est plus stricte que celle de la mesure** : la mesure, sans argument de build, ne compte comme dépendants que les membres qu'un `cargo build` simple compile, alors qu'ici un membre hors des défauts qui dépend d'une crate (un exemple, un outil) l'écarte aussi ; c'est la lecture littérale de C-1, et la crate choisie est donc toujours acceptée par la mesure sans `allow_dependents`. **Origine** : C-1 (`05-criteres-chiffres.md` : « Modifier une ligne dans une crate dont aucune autre ne dépend ») ; « la feuille du haut » garde le choix du §3.4, la façade qui coiffe le moteur, sans le nom qui vieillit : un graphe qui change déplace le défaut au lieu de le casser. **Pourquoi calculé plutôt qu'un réglage** (règle 10) : un réglage porterait un nom de crate en défaut, qui vieillirait comme `t3dd_engine` ; le calcul n'a pas de valeur à régler, seulement une règle, et la crate nommée reste réglable par l'argument. **Aujourd'hui** (`896605cec`) : `t3dd_editor`, qui dépend de 27 membres (puis `t3dd_project`, 11 ; `t3dd_utcp`, 9 ; les autres feuilles sont vides).
3. **Ce que cela change pour C-1.** `t3dd_editor` a une bibliothèque et un exécutable : la sonde va dans la bibliothèque (`probe.rs`, la bibliothèque d'abord), et chaque essai relie l'exécutable de l'éditeur. La phrase du §3.4 « Aucune édition de liens dans la charge par défaut : les membres par défaut sont des bibliothèques » n'était déjà plus vraie, indépendamment de ce point : l'exécutable de l'éditeur est un membre par défaut, et un `cargo build` à la racine le relie au froid comme après tout changement qui le touche. **Le chiffre de P0 (0,110 s, `t3dd_engine`, squelette sans lien) ne se compare pas** à la prochaine série « moteur incrémental » : elle est une nouvelle ligne de base. Le résultat nomme la crate modifiée (`parameters.modified_crate`), et la commande qui le rejoue l'écrit en clair : une série reste lisible si le défaut se déplace plus tard.
4. **Où le défaut est lu : par la mesure, dans l'espace de travail qu'elle mesure, lu une fois.** `xtask/src/build_time.rs` : `pub fn default_modified_crate(workspace: &Workspace) -> Result<String>` remplace la constante `DEFAULT_MODIFIED_CRATE` ; `Options::modified_crate` devient `Option<String>` (`None` : la feuille). `xtask/src/build_time/probe.rs` : `Modification::plan` lit la feuille dans l'espace de travail que `Planned::read` a déjà chargé, celui du dossier de lancement (les espaces de travail de `bench/*` sont imbriqués dans le dépôt : c'est bien celui-là que la mesure copie) ; la description de Cargo n'est donc lue qu'une fois par mesure ; `probe_file` est ouverte au module pour le filtre du point 2. `xtask/src/workspace.rs` : `Workspace::dependents_of_every_member` rend les dépendants de chaque membre en lisant les arêtes une seule fois (`dependents_of` les relisait et les retriait pour chaque membre). **La crate est connue avant la série** (`series::run` : `Planned::modified_crate`, lu à la vérification, avant le verrou) : la commande de rejeu de la série et celle du résultat la nomment en clair (`replay_arguments`, `replay_command`, un argument `modified_crate` de plus ; `xtask/src/build_time/result.rs`, `series.rs`). Le plan d'une mesure sans crate nommée (la course à blanc) dit « la feuille du haut du graphe, lue par la mesure », sans lire Cargo. **Avec des arguments pour le build** (`cargo_args`), la feuille d'un `cargo build` simple peut ne pas être construite : sans crate nommée, la commande refuse (statut 2) depuis ses seuls arguments (`MeasureArgs::options`, sans rien lire de Cargo), la course à blanc comme l'appel, avant de prendre la machine et de copier l'arbre, et demande de la nommer (règle 9). **Le rejeu ne nomme que la crate planifiée**, jamais celle des options à sa place : une mesure refusée avant son plan n'en nomme aucune.
5. **Essais**, chacun vu rouge sur sa faute : `build_time::tests::the_default_modified_crate_is_the_leaf_on_top_of_the_graph` (graphe en mémoire : la feuille de plus de membres, le premier par nom à égalité, une dépendance d'essai qui ne compte pas, un membre hors des défauts jamais choisi et qui retire la feuille dont il dépend, une feuille de macros sans cible pour la sonde jamais choisie, le refus quand aucune feuille ; fautes : le classement inversé, le filtre de la sonde retiré) ; `build_time::tests::the_default_modified_crate_of_this_workspace_is_a_leaf` (sur l'espace de travail du dépôt, sans crate nommée : la mesure planifie la feuille calculée, sans `allow_dependents` ; **rouge avec `t3dd_engine`** : `NotALeaf { name: "t3dd_engine", dependents: ["t3dd_editor"] }`) ; `commands::tests::an_incremental_measure_naming_no_crate_leaves_the_leaf_to_the_measure` (les options gardent la crate nommée, et `None` sans crate ; faute : `options` qui perd la crate nommée → l'essai tombe) ; `commands::tests::the_replay_of_a_measure_is_a_call_the_tool_accepts` (repris : la crate planifiée est écrite au rejeu quand les options n'en nomment pas) ; `workspace::tests` (repris : `dependents_of_every_member` rend ce que rend `dependents_of` ; faute : le membre compté parmi ses propres dépendants → l'essai tombe) ; `commands::tests::a_build_given_arguments_names_its_crate_even_in_a_dry_run` (la course à blanc de la mesure et de la série refuse, statut 2, une mesure incrémentale à arguments sans crate ; elle planifie avec une crate nommée ou sans argument ; faute : le refus retiré de `options` → la course à blanc accepte) ; `build_time::probe::tests::reads_the_leaf_when_no_crate_is_named` (sur l'espace d'essai, sans crate nommée, la feuille `app`, la première par nom à égalité ; il garde la lecture dans le plan) ; `build_time::series::tests::the_replay_of_an_incremental_series_names_the_crate_planned` (faute : le repli sur la crate des options → un rejeu qui la nomme sans plan).
6. **Accordé en place** (chaque passage marqué « (amendement 34) ») : §3.4, la puce « La crate modifiée par défaut… » devient « La crate modifiée par défaut est la feuille du haut du graphe, lue par la mesure dans l'espace de travail qu'elle mesure (amendement 34) : parmi les membres par défaut dont aucun membre ne dépend et qui peuvent porter la sonde, celui qui dépend du plus de membres. La mesure refuse une crate nommée qui a des dépendants, sauf `--allow-dependents`. » ; la puce « Aucune édition de liens dans la charge par défaut » est corrigée par le point 3 ; §9, ligne `--modified-crate`, défaut « la feuille du haut du graphe (amendement 34) » ; §15.10, table des charges, « incrémental (la feuille du haut du graphe, amendement 34) ».
7. **Le lot `P1-banc-build-feuille`.** **Fichiers** : `xtask/src/build_time.rs`, `xtask/src/build_time/{probe.rs, result.rs, series.rs, fixture.rs}`, `xtask/src/workspace.rs` (la fonction du point 4 et son essai ; le parcours du graphe découpé pour elle : `next_members`, qui lit et trie les arêtes une fois, `others_reached`, et `reached`, devenue une fonction libre sur ces arêtes, que `dependents_of` et `members_built_by_default` emploient), `xtask/src/commands/build_time.rs`, `xtask/src/commands/tests.rs` (les seuls essais de ces commandes), `bench/temps-de-build/README.md` (la règle, la nouvelle base, son nom distinct `build-time-moteur-feuille-incremental`), `docs/manual/workspace-tools.md`, ce design. **Critère de fin** : `tools/check.sh` passe ; les essais du point 5 verts, chacun vu rouge. Aucun banc lancé par le lot : la série « moteur incrémental », nouvelle base non comparable aux 0,110 s de P0, se joue par le conducteur, machine calme.

### Amendement 35 (2026-12-07 ; écrit par la session de la chasse aux doublons, branche `lot/doublons-4`, tour 7 ; **validé par l'agent qui conduit le 2026-12-08 (DEC-233), après la relecture complète des tours 13 et suivants, la conformité de la branche et `tools/check.sh`** ; amendement de précision : il écrit une fois ce que plusieurs endroits écrivaient chacun ; aucune promesse retirée (DEC-264), aucun réglage nouveau, aucun `unsafe`)

**La classe de service d'un fil lue une fois dans `bench/shared`.** Les bancs `prep-ecs` (`loops`), `prep-frame-attente` (`timed`) et `prep-ordonnanceur` (`probe`) lisaient chacun la classe du fil appelant par `NSThread::qualityOfService` et la nommaient. `bench/shared` (`bench-runner`) gagne `thread_class`, `thread_class_raw` et `class_name` (macOS ; ailleurs, « not read on this system », `CLASS_NOT_READ`), la seule lecture qu'ils appellent ; `bench-runner` prend `objc2` et `objc2-foundation` sous macOS seulement, aux versions du workspace ; `loops` et `timed` perdent leurs propres dépendances `objc2` ; `loops` prend `bench-runner` pour cette lecture seule. La sonde de poids de `prep-ordonnanceur` garde sa propre lecture : elle mesure le poids de cette dépendance elle-même. Dans `prep-scene-formats`, l'affichage standard d'un flottant (`f32`, `f64`) est écrit une fois, générique et privé, pour que l'écriture mesurée ne paie aucun appel par un pointeur.

**FNV-1a et SplitMix64 écrits une fois pour les bancs et l'outillage (tour 8).** `bench-runner` gagne `fnv1a(hash, bytes)` et `FNV_OFFSET_BASIS` (le module `fnv`, vérifié par les vecteurs publiés), rend publics `SPLIT_MIX_STEP` et `SplitMix64::finalise` ; `SplitMix64::labelled` prend `fnv1a`. Les générateurs de `prep-ecs/loops`, `prep-maths/kernels`, `prep-scene-formats/work` et `prep-reglages-formats/work` (et `work-kdl-span`, ses mêmes sources) enveloppent `SplitMix64`, chacun gardant sa façon de mêler la graine et de tirer dans ses bornes : les suites tirées ne changent pas (l'empreinte des tirages de `prep-maths` le vérifie). Les empreintes de `xtask` (`provenance`), du classement de `prep-commandes-recherche` et de `prep-temps-rationnel` prennent `fnv1a` ; le mélange d'un ordre de `prep-scene-formats` est celui de `SplitMix64::shuffle`. Ces projets prennent `bench-runner` ; les verrous de tous les bancs suivent ses dépendances. Le moteur garde la sienne (`t3dd_reflect::shape::Fnv`) : aucun banc ni outil ne dépend d'une crate du moteur ; `tools/conformity` prend aussi `bench-runner` pour l'empreinte de ses sources, sa copie retirée (outil hors des couches, qui ne dépend toujours de rien du moteur).

**Le chronométrage, la ligne de commande et la construction des bancs écrits une fois (tour 9).** `bench-runner` gagne : le module `timing` (le cas mesuré `Timed` et son appel `Call`, le protocole `Protocol`, la taille d'un lot de la chauffe `next_batch`, les passes d'un échantillon `passes_per_sample`, la chauffe d'une durée `warm_up`, les manches tirées dans le désordre `sample_in_rounds`, et `measure`), que `prep-pistes` et `prep-scene-formats` recopiaient en entier, que `prep-reglages-formats` prend pour ses manches (son propre étalonnage gardé), et dont `prep-ecs/loops` et `prep-maths/kernels` prennent les deux calculs ; `shuffle_by`, le seul mélange de Fisher et Yates, chaque banc gardant son tirage (les ordres et les données tirés ne changent pas) ; `spread`, le résumé d'une série (médiane, quartiles, 95ᵉ centile, extrêmes), de `prep-pistes` et `prep-scene-formats`, les autres bancs gardant le jeu de clés que leur fiche publie ; le module `arguments` (`named_values`, `read_value`), la lecture de la ligne de commande des programmes mesurés de `prep-commandes-common`, `prep-ordonnanceur` et `prep-scene-formats` ; `release_build_args_with`, `named_level_config` et `NAMED_LEVEL_HOST`, la construction en release d'un programme mesuré et le niveau qu'un banc nomme, que cinq et six bancs écrivaient, et que `release_build_args` prend ; `rust_build_environment_or_stop` dit son refus lui-même. Le niveau de la ligne de construction est vérifié une fois, dans `bench-runner` ; chaque banc vérifie son dossier. Le statut et le bloc « Validation » ne changent pas.

**Les aides des bancs du tour 13 (2026-12-08).** `bench-runner` gagne : `known_names_in`, `whole_setting_in` public, `bytes_from` et `page_by_getconf` (lecture d'une taille du système), `cargo_line` (ligne de rejeu), `joined` (des nombres écrits avec un séparateur), `write_json` (un résultat écrit lisible), `back_to_root(dossier, chemin)` (un chemin sous la racine écrit depuis le dossier d'un programme mesuré, onze constantes et dix écritures retirées), le module `arguments` et son lecteur `Args` (les programmes mesurés et les sondes lisent leurs options par lui ; `args.rs` de la sonde de l'ordonnanceur retiré), `all_of` (une conjonction à trois valeurs des contrôles), `merge_samples` (les échantillons d'une course de plus ajoutés à un chronométrage), `recorded_versions_with` (les versions que résout `cargo metadata`, manifeste et options donnés) et `logged_cargo` (une construction de cargo, son journal gardé, refusée en nommant le journal), `TimedProgram` (le programme mesuré d'un banc, ses dossiers et ses paquets, qui donne sa ligne de construction, son rejeu et le chemin de son programme : les `build_args`, `replay_build` et `program` de trois bancs retirés), `order_by` (un ordre tiré dans le désordre, du module `split_mix`) et `own_clock_step_changes` (le nombre des changements de pas de l'horloge qu'un banc lit lui-même, ses enveloppes retirées) ; `RunFolder::make` et `LeftRuns` sont retirés, les deux bancs de formats prenant `make_marked` ; `named_values` et `read_value` du module `arguments` deviennent privés, `Args` les prenant.

**La commande git et les faits du système écrits une fois (tours 9 et 10).** `bench_runner::git_command(folder)` est la seule commande git des bancs, de `xtask` (réexportée par son module `process`) et de `tools/conformity` (`src/repository.rs`) : elle agit sur le dépôt du dossier donné et sur nul autre, sans verrou facultatif, et retire de son environnement les variables qui redirigent git (`GIT_REDIRECTING_VARIABLES`, liste figée). **Choix fait sans le mainteneur (DEC-090)** : la liste reste figée dans `bench-runner` plutôt que demandée à git à chaque exécution, comme la conformité le faisait : une seule écriture, la couche la plus basse ; un essai de `bench-runner` compare la liste à ce que git nomme et dit la variable qui manque. `bench-runner` gagne aussi `sysctl_number(key)` (le nombre entier que le système donne pour une clé, `None` s'il ne se lit pas) et `CLASS_NAMES` (les noms des classes de service d'un fil, du module `thread_class`), que les bancs écrivaient chacun.

### Amendement 36 (2026-12-08 ; brouillon écrit par l'auteur de `levee-exemples`, branche `lot/levee-exemples` ; **à valider par l'agent qui conduit (DEC-233)** ; aucune promesse retirée (DEC-264), un réglage nouveau, celui de l'amendement 26, aucun `unsafe`)

Ce que le code de `levee-exemples` (amendements 24 point 2 et 26) fait dire à ce design. Lot : `levee-exemples`.

1. **Les exemples fusionnés après l'amendement 24 ne passaient pas le contrôle.** L'amendement 24 point 2 voulait que tout exemple fusionné ensuite passe le contrôle avec `examples/*/src` avant sa fusion ; le chemin n'étant pas encore au défaut, personne ne l'a lancé. Avec le défaut de ce lot, le contrôle trouvait, outre les dix refus de `examples/p0-profilage`, 48 refus dans `examples/p1-simulation/src/engine_modules.rs` (les octets des empreintes de chargement du fichier engendré) et 27 dans `examples/p2-image-d-essai` (`src/main.rs` et `src/window.rs`). Le critère de fin du lot (« zéro refus, les exemples compris ») les lève aussi, par ces fichiers hors de sa ligne :
   - `crates/t3dd_project/src/generate.rs` : chaque entrée de la liste des modules présents que la génération écrit porte la phrase `Fixed (format): the module `<nom>` as this build links it, its load fingerprint as the generation computed it.` ; son essai dans `crates/t3dd_project/tests/project/outputs.rs` ; `examples/p1-simulation/src/engine_modules.rs` écrit à la main comme la génération l'écrit désormais (l'outil `t3dd` n'existe pas encore pour le régénérer). Aucun nombre du fichier engendré n'est un choix : ce sont des sommes calculées, d'où la sorte `format`.
   - `examples/p2-image-d-essai/src/main.rs` et `src/window.rs` : les côtés d'une image nommés (`SIDES`, le type `Extent`), une place dans une image d'un type à part (`Corner`), pour qu'une taille ne passe jamais pour un coin, la place du rouge et du bleu d'un texel, les deux couleurs du damier, les deux marges d'une partie centrée, les numéros des trois passes, les places des trois phases de la fenêtre ; les défauts de la ligne de commande écrits `Fixed (default)` ou sans phrase (sorte refusée) deviennent des constantes `Setting default (p2_image_d_essai.<option>)` publiques, et avec eux ceux que `Fixed (structure)` couvrait à tort (`--size`, `--file`, `--project`, `--wait-ms`).
2. **`examples/p0-profilage`** : cinq refus levés par une phrase (`EXIT_RUN_FAILED`, `EXIT_USAGE` : `standard` ; les deux largeurs de colonnes de `--help` : `format` ; `MILLISECONDS_PER_SECOND` : `math`) ; la pause de 10 ms devient l'option `--profiler-poll-ms` (défaut 10, au moins 1 : 0 est refusé par une erreur d'usage, statut 2, car l'attente ferait tourner un cœur à vide ; dite par `--help`, par le résultat JSON, `profiler_poll_ms`, et par la ligne de l'exemple au §9), et la dernière pause ne dépasse plus la limite d'attente ; les défauts des six options sont des constantes `Setting default (p0_profilage.<option>)` publiques, l'exemple étant sous `t3dd_settings`. Elles restent `pub` sans appelant hors du programme : la règle du contrôle refuse un défaut qui ne l'est pas (`setting-constant-not-public`, `reglages.md` amendement 19) ; il en va de même dans `p2-image-d-essai`. Hors de la ligne : `examples/p0-profilage/tests/run.rs` (le résultat JSON et `--help` disent l'option neuve) et `docs/manual/profiling.md` (la phrase qui énumère les options).
3. **Le défaut final de `dev.hardcoded.paths`** : `crates/*/src`, `xtask/src`, `tools/*/src`, `examples/*/src`, `bench/*/src`, `bench/*/*/src` ; `bench/shared/src`, que `bench/*/src` couvre, n'y est plus écrit à part. **`dev.hardcoded.excluded_paths`** : liste de chemins (0 à 256), sources projet et session, argument `excluded_paths` de `dev.hardcoded.check` ; chaque dossier nommé entier, un `*` refusé ; la racine (`.`, `./`) refusée, car elle retirerait tout et le contrôle passerait sans rien lire ; un dossier absent refusé (statut 2, « take it out of the list ») ; le résumé de l'essai à blanc ne nomme les dossiers retirés que s'il y en a ; un chemin de `paths` dont tous les fichiers sont retirés n'est pas un chemin qui ne nomme rien. Le retrait vaut pour tout ce qui lit ces chemins (`dev.settings_coverage.check`, `dev.build_settings.check`). L'essai `the_list_of_the_benches_left_out_is_closed` (`xtask/src/hardcoded/tests.rs`) tient la liste fermée, sur les valeurs que le dépôt résout : un dossier hors des seize, ou un dossier de `bench/` qui porte des sources et qu'aucun chemin ne lit, le fait échouer (vu rouge dans les deux cas). Hors de la ligne : la description de l'étape `hardcoded` dans `tools/check.sh`, qui disait « the machine side of the benches ». Un `build_setting!` écrit hors d'un membre de l'espace de travail (dans un banc, qui est un espace de travail à lui) reste refusé par `dev.build_settings.check`, même si le contrôle le lit désormais : la commande éprouve un réglage de build en lançant les essais de sa crate à ses deux bornes (`cargo test --package`), ce qu'elle ne peut faire que pour un membre ; un banc lit ses paramètres par ses options ou par des réglages déclarés, jamais par un réglage de build.
4. **Les constantes `Setting default` des exemples et des bancs** (décision de l'agent qui conduit, tour 1 de la relecture) : ce sont les défauts d'options de ligne de commande de programmes hors du jeu, pas des réglages du registre. Le point 3 de `dev.settings_coverage.check` les laisse « non vérifiées » par règle (`p0_profilage.*`, `p2_image_d_essai.*`, `bench.ordonnanceur.*`, `bench.gpu_copies.*`…) ; le lot de l'outil `t3dd`, quand il lira les déclarations du jeu, les retire du champ de la jointure : les exemples et les bancs ne sont pas des modules du jeu.
5. Les tables du §15.12 et de `reglages.md` §9 prennent le réglage neuf et le défaut final à la fusion du lot.

### Amendement 27 (2026-11-29, validé par DEC-233)

Ce que le premier tour de la relecture complète de `levee-tooling` fait dire à ce design (trois zones : aucun défaut grave, trois moyens dans les bancs, six faibles). Lot : `levee-tooling`.

1. **Un réglage de banc a ses deux bornes, les mêmes partout** : `dev.bench.clock_step_changes` gagne une borne haute déclarée, avec sa raison (la mémoire réservée d'avance et le temps de la lecture) ; `dev.bench.noise_iqr_permille` a la même borne haute dans le banc et dans l'outil. Une valeur hors bornes est refusée au départ du banc (statut 2), par son nom, avant l'attente d'une machine au repos et avant la compilation. Le test qui compare les bornes des deux côtés couvre ces deux réglages.
2. **Une mesure des compléments de `prep-memoire` admet les deux réglages neufs** : ni le facteur du bruit ni le nombre de lectures de l'horloge ne touchent au contrôle d'une machine au repos ; ils entrent dans la liste des réglages libres, et le test qui gardait ce refus à tort est corrigé.
3. **Un résultat ne publie que ce que le banc a employé** : `prep-frame-attente` et `prep-reglages-lecture` prennent le réglage commun comme défaut de leur propre nombre de lectures, si leur défaut ne change pas ; sinon ils gardent le leur et la doc les nomme. La sonde de `prep-ordonnanceur` garde son propre compte. La doc du réglage, le manuel et `bench/shared/README.md` disent quels bancs le lisent.
4. **La règle `web-expectation-unguarded` voit aussi les groupes** : une attente posée sur un groupe de lints qui contient l'un des lints du web est refusée comme l'attente du lint lui-même ; la liste des groupes est à part de celle que la commande passe au compilateur ; un cas au corpus.
5. **Une seule source dans `xtask`** : dire une ligne de suivi ; lancer une étape, lire sa sortie, arrêter puis attendre Cargo sur une erreur ; rattacher un fichier au membre le plus profond : chacune est une fonction commune. Le défaut d'un réglage de machine se lit d'une fonction publique de `bench/shared`, pas d'une copie.
6. **Le manuel et le code se suivent** : dans le test qui compare le manuel au code, la ligne de famille `dev.bench.*` ne couvre que les réglages qui sont aussi un argument d'une série ; les autres ont leur ligne, et la retirer fait échouer le test (répond au point 4 de l'amendement 24). Le manuel écrit les lignes de `dev.build_settings.check` comme le code les écrit. Un essai qui s'arrête net à une borne est dit comme tel, pas comme un échec de compilation.
7. **Les cibles mobiles sont rejouées avant la fusion** : un avertissement fait maintenant échouer `dev.target.check` ; l'étape `mobile-targets` est rejouée pour les cibles installées sur la machine, et son résultat est au rapport.
8. Retouches : les commentaires devenus faux (le nombre de caractères du nom d'un en-tête, devenu un réglage ; les variables qu'une série laisse de côté) et les points de style des trois rapports.

### Amendement 28 (2026-11-29, validé par DEC-233)

Ce que le second tour de la relecture complète de `levee-tooling` fait dire à ce design (aucun défaut grave, un moyen, trois faibles). Lot : `levee-tooling`.

1. **Le nombre de lectures de l'horloge propre à un banc a les deux bornes du réglage commun** (complète le point 1 de l'amendement 27) : `prep-frame-attente` et `prep-reglages-lecture` lisent leur propre nombre par une seule fonction publique de `bench/shared`, qui prend le réglage commun pour défaut et ses deux bornes ; une valeur hors bornes de leur variable est refusée au départ (statut 2), par son nom. Les deux blocs identiques d'aujourd'hui partent.
2. **Les textes disent le défaut d'aujourd'hui** : le README de chacun des deux bancs donne pour défaut la valeur du réglage commun, pas une constante.
3. **La raison d'une borne dit vrai** : celle de la borne haute du facteur du bruit ne promet pas ce que la règle ne fait pas (quand les deux écarts interquartiles sont nuls, la règle lit tout écart, quel que soit le facteur) ; celle de la borne haute des lectures de l'horloge dit sa mémoire dans la bonne unité.

### Amendement 29 (2026-11-29, validé par DEC-233)

Ce que la conformité finale de `levee-tooling` fait dire à ce design (conforme après retouches : aucun bloquant, deux majeurs, trois mineurs). Lot : `levee-tooling`.

1. **Un réglage ne déclare que les sources qui le donnent** (précise l'amendement 23 point 2) : `dev.bench.cooldown_seconds`, `dev.bench.clock_step_changes` et `dev.bench.noise_iqr_permille` se lisent du projet seulement (`sources = "project"`), dans le code et dans le manuel : aucun argument de commande ne les porte aujourd'hui. Le lot `outils-lancer-un-banc`, qui lance un banc par une commande, leur donnera la source « session » avec l'argument qui la porte.
2. **Les fiches des bancs disent le réglage** : là où une fiche de banc dit encore que le nombre de lectures de l'horloge est une constante et « pas un réglage », elle nomme le réglage commun `T3DD_BENCH_CLOCK_STEP_CHANGES`, son défaut et ses bornes. Exception de fichiers pour ce lot, ces seules lignes : `bench/prep-ecs/README.md`, `bench/prep-commandes-common/README.md`, `bench/prep-memoire/README.md`, `bench/prep-temps-rationnel/README.md`, `bench/prep-pistes/README.md`. Aucun résultat versé ne change.
3. **La porte et la commande rendent un seul verdict** : l'étape `conformity` de `tools/check.sh`, donc la CI, lit la valeur du projet de `dev.conformity.header_stem_chars` par la même voie que la commande `dev.conformity.check` : un réglage qui change ce que le contrôle trouve ne peut pas valoir d'un côté et pas de l'autre. Le manuel le dit.
4. **Retouches** : la doc du code qui recopiait en chiffres les bornes des réglages de banc renvoie à leurs constantes ; la sonde des commandes **signale** une valeur fausse (son banc parent l'a déjà refusée au départ) : l'amendement 23 point 5 se lit ainsi.
5. **Un seul verdict, sans build de plus** (arrêt de l'auteur, 2026-11-29 ; **remplace** le point 3) : `dev.conformity.header_stem_chars` ne se donne que par l'argument de la commande `dev.conformity.check` (`sources = "session"`) ; sans argument, la porte et la commande prennent le même défaut, donc rendent le même verdict, et une autre valeur se voit dans la commande tapée. L'étape `conformity` de `tools/check.sh` reste le programme de conformité seul, qui ne dépend de rien du moteur et tourne même sur un lot qui ne compile pas (§15.7). Écartés : l'étape qui passerait par `xtask` (elle ne tournerait plus sur un tel lot, et demande un build de plus) ; une seconde lecture du fichier du projet par le programme (deux voies pour une valeur). Le manuel le dit.

### Amendement 30 (2026-11-30, validé par DEC-233 après sa conformité)

Ce que le contrôle des specs du 2026-11-30 (sujet « commandes ») fait écrire à ce design : `pilotage-et-automatisation.md` §16 demande « Démarrer, arrêter, marquer une trace » (action) et « Analyser une trace en résumé » (lecture) ; aucune commande ni aucun lot ne les porte. Aujourd'hui, `profiling.status` (`core.md` §9) lit seulement ; l'enregistrement à la demande (§15.9) commence quand un profileur Tracy se connecte, ce que le moteur ne déclenche ni n'arrête : seule une personne qui a les outils de Tracy fait une trace, et aucun agent ne peut en lire une. Lot neuf : `profilage-traces`. **Repris en place le 2026-11-30 après sa conformité (point 12, neuf), puis une seconde fois le même jour après la seconde conformité (point 13, neuf).**

1. **Une trace à nous, en mémoire, bornée, à côté de Tracy.** Un build instrumenté (`profiling.instrumentation`, dans ses deux modes) porte un **enregistreur de trace** dans `t3dd_profiling`, à côté de `sink_inert`, `sink_tracy` et `sink_platform`. Il garde les zones processeur (site, fil, début, durée, profondeur), les marques de fin de frame, les tracés des cinq domaines (`ProfileDomain`) et les **marques** posées par commande. Tracy continue de tout recevoir comme aujourd'hui ; l'enregistreur ne dépend pas de sa connexion. Les zones de la carte graphique y entrent quand `GpuTimeline` reçoit leurs instants (le lot de P2 qui branche les instants de Metal), par le même chemin, domaine `gpu` : pas dans ce lot.
2. **Des tranches à un écrivain, sans verrou ni allocation pendant la trace** (repris le 2026-11-30 après la conformité, point 12). `profiling.trace.run` (une commande, jamais un système de la frame) réserve `max_bytes`, découpés en **tranches** de `profiling.trace.chunk_bytes`, et une table de `max_threads` places de fil. Un fil prend sa place à son premier événement de la trace, par un indice atomique : ni allocation, ni verrou ; un fil au-delà du compte n'est pas enregistré, et il est compté (`threads_over_limit`). Un fil **prend une tranche libre** quand la sienne est pleine, par un indice atomique sur la réserve des tranches : un fil chargé (le fil principal, un ouvrier très occupé) en prend autant qu'il lui en faut, un fil calme presque aucune, au lieu d'anneaux de taille égale. Quand la réserve est vide, `when_full` décide : `overwrite_oldest` (par défaut : un enregistreur de vol, qu'on exporte juste après l'à-coup qu'on veut voir) fait réécrire au fil **sa propre** tranche la plus ancienne ; un fil qui n'a encore aucune tranche perd alors ses événements, comptés (`lost`) ; `stop` arrête la trace (`profiling.trace_stopped {reason: full}`). Un événement a une taille fixe, écrit en mots `AtomicU64` : l'écrivain écrit, puis publie sa tête (`Release`) ; un lecteur (export, lecture) copie une tranche sous un contrôle de séquence et, si elle a été réécrite pendant la copie, **la compte perdue au lieu de la relire** (un écrivain rapide n'affame jamais le lecteur ; le nombre est rendu). **Le nom d'un site, en Rust sûr** : chaque site d'instrumentation a un `static` à lui, `SiteSlot { id: AtomicU32, info: &'static SiteInfo }` (nom, fichier, ligne : du texte statique) ; l'enregistreur tient une **table des sites** à capacité fixe, `OnceLock<Box<[OnceLock<&'static SiteInfo>]>>` (bibliothèque standard), allouée une fois au premier `profiling.trace.run` du processus à `profiling.trace.max_sites` places ; une place pèse `size_of::<OnceLock<&'static SiteInfo>>()`, soit **16 octets sur une cible de 64 bits** (l'état de `Once`, un mot de 32 bits là où la bibliothèque standard l'écrit sur le futex du système — Linux, Android, Windows — et un pointeur ailleurs, macOS et iOS compris ; plus la référence, alignée sur 8), 8 sur une cible de 32 bits ; 1 Mio au défaut (sources : le source de la bibliothèque standard, `std/src/sync/once_lock.rs`, les champs `once`, `value` et `_marker`, et `std/src/sys/sync/once/mod.rs`, le choix de l'écriture de `Once` par système, https://doc.rust-lang.org/src/std/sync/once_lock.rs.html et https://doc.rust-lang.org/src/std/sys/sync/once/mod.rs.html, lus le 2026-11-30 ; la bibliothèque standard ne garantit pas cette taille : l'essai `trace_site_table_bytes_said` la lit et `profiling.trace.status` rend les octets de la table). Au premier passage d'un site pendant une trace, son `id` vaut 0 : le fil tire le numéro suivant (`fetch_add` sur un compteur atomique), range `&'static SiteInfo` à cette place (`OnceLock::set`), puis pose le numéro dans le site (`compare_exchange` depuis 0) ; deux fils qui arrivent ensemble tirent deux numéros, le perdant laisse une place inutile, comptée (`site_slots_wasted`) ; une table pleine fait enregistrer le site sous le numéro réservé « sans nom », compté (`sites_over_limit`). L'événement porte le numéro (`u32`), jamais une adresse : aucun `unsafe`, aucune conversion d'entier en référence ; l'export lit la table. Le coût du premier passage d'un site : un `fetch_add`, un `OnceLock::set` et un `compare_exchange`, une fois par site et par processus (le numéro reste d'une trace à l'autre) ; ensuite, une lecture `Relaxed` du numéro. Le texte d'une marque est copié dans une table à part, bornée. **L'horloge, selon la répartition de DEC-228** (repris après la seconde conformité, point 13 (h)) : le **début** d'une zone est un instant que l'export compare entre fils (la ligne de temps de chaque fil), il se lit donc sur `MonotonicClock` (l'horloge standard, `std::time::Instant`, environ 17 ns par lecture sur la machine de mesure, `core.md` §3.3) ; la **durée** d'une zone est mesurée sur le fil qui l'a ouverte, elle se lit donc sur `ThreadStopwatch` (le chronomètre d'un fil, environ 1,3 ns par lecture, ni `Send` ni `Sync`, `core.md` §3.3), lancé à l'ouverture et lu à la fermeture. Par zone tracée : une lecture standard et deux lectures rapides, environ 20 ns au lieu d'environ 34 ns pour deux lectures standard (chiffres de `prep-memoire` D1, à reprendre par le banc du point 3, partie (c)) ; la fin d'une zone n'est jamais comparée entre fils, seulement déduite (début plus durée). Une marque, une marque de frame et un point de tracé sont des instants : `MonotonicClock`.
3. **Ce que coûte l'enregistreur quand aucune trace ne tourne.** Sans instrumentation : **rien**. L'enregistreur n'est pas compilé, et `tests/zero_cost.rs` s'étend à ses points d'entrée (même exécutable, octet pour octet). Avec instrumentation, sans trace : ni mémoire, ni fil, ni tâche ; chaque zone, tracé et marque de frame lit un mot atomique (`Relaxed`) et saute, comme le test de connexion du mode à la demande. La garde d'une zone grandit de 16 octets (l'instant de début et le chronomètre du fil, pris seulement quand une trace tourne et que le domaine de la zone est retenu ; point 2). **Ce coût se mesure par un banc nommé**, `bench/profilage-repos` (neuf, écrit au lot par l'agent de mesures, sur le modèle `opus`, DEC-084) : une zone vide en boucle serrée, dans un build instrumenté, (a) sans enregistreur compilé, (b) avec l'enregistreur au repos, (c) avec une trace qui tourne ; médiane et p99 par zone, séries selon DEC-103, sur la machine de mesure (Linux et Windows conçus sans être mesurés) ; résultat en JSON sous `bench/resultats/P1/`, avec la machine, la commande et le commit. **Règle** : aucun seuil (DEC-130) ; un écart de (b) sur (a) au-delà du bruit est un défaut de performance, corrigé avant la fusion du lot (DEC-080) ; (c) est publié. Pendant une trace : aucune allocation par événement (essai `recording_allocates_nothing`).
4. **Les commandes.** Domaine `profiling`, du socle (`commandes.md` §9.3). Elles sont déclarées par la façade, comme `profiling.status` (demande du point 8). Verbes déjà admis : `run`, `stop`, `add`, `list`, `status`, `export`, `read`, `trim`, `pause`, `resume`. Toutes rendent l'enveloppe `t3dd.result.v1`. Une marque porte un texte venu d'un appelant : il est marqué `untrusted` dans les résultats (PIL-9, DEC-152).

| Commande | Arguments | Résultat | Classe | Destructrice ? | Événements | Refus |
|----------|-----------|----------|--------|:---:|------------|-------|
| `profiling.trace.run` | `max_bytes?`, `max_threads?`, `when_full?` (défauts : les réglages du point 6), `seconds?` (s'arrête seule), `domains?` (les canaux : une liste des cinq `ProfileDomain`, tous par défaut ; point 12 (g)) | numéro de la trace, octets réservés, instant et frame de départ ; la trace remplacée, s'il y en avait une, et le fichier où elle est exportée | `control`, immédiate | **oui**, quand une trace gardée et exportée en entier est là : elle la remplace ; retour : le fichier exporté, que `profiling.trace.read {path}` lit (s'il a été remplacé depuis, sa version est dans la réserve, `backup.restore`) ; elle ne remplace jamais une trace pas exportée en entier (elle refuse, ci-contre) ; non sans trace gardée (point 13 (g)) | `profiling.trace_started` | `profiling.not_instrumented`, `profiling.trace_running`, `profiling.trace_not_exported` (une trace arrêtée, gardée et pas exportée en entier depuis son arrêt ; des exports entre marques qui, mis bout à bout, couvrent toute la trace comptent pour un export entier ; `hint_command` : `profiling.trace.export`, ou `profiling.trace.trim {discard: true}` qui en garde une copie), `profiling.trace_memory_refused` (réservation refusée, ou au-delà de la mémoire permise, `memory.allowed_bytes`), `invalid_arguments` (bornes) |
| `profiling.trace.stop` | — | événements gardés, réécrits, perdus ; durée ; fils, fils au-delà du compte ; sites au-delà de la table | `control`, immédiate | non : la trace reste gardée | `profiling.trace_stopped {reason, duration, events, lost}`, `reason` valant `command`, `seconds` (la durée de `run` atteinte), `full` (`when_full = stop`) ou `host_stopping` ; l'événement part aussi pour un arrêt seul | `profiling.not_instrumented`, `profiling.no_trace_running` |
| `profiling.trace.mark.add` | `label` (texte, au plus `profiling.trace.mark_max_bytes` octets) | numéro de la marque, instant, frame | `control`, immédiate : l'instant est celui de l'appel | non | — | `profiling.not_instrumented`, `profiling.no_trace_running`, `profiling.trace_marks_full`, `invalid_arguments` |
| `profiling.trace.mark.list` | — | marques de la trace gardée : numéro, texte (`untrusted`), instant, frame | `observe` | non | — | `profiling.not_instrumented`, `profiling.no_trace` |
| `profiling.trace.pause` / `profiling.trace.resume` (point 12 (g)) | — | état, instant et frame de la bascule | `control`, immédiate | non : l'une remet exactement ce que l'autre bascule | `profiling.trace_paused`, `profiling.trace_resumed` | `profiling.not_instrumented`, `profiling.no_trace_running` |
| `profiling.trace.status` | — | `available` (et sa raison quand il est faux), état (`idle`, `running`, `stopped`), numéro, octets réservés et pleins, événements, réécrits, perdus, fils, fils au-delà du compte, exportée ou non (chemin), places et octets de la table des sites en vigueur (et la valeur de `max_sites` demandée, si elle attend le prochain démarrage), en pause ou non | `observe` | non | — | aucun : sans instrumentation, `available: false` et la raison |
| `profiling.trace.export` | `path`, `from_mark?`, `to_mark?` | chemin, octets, événements écrits, copie gardée si le fichier existait | `persist` (travail de fond ; un fichier, par `replace_file`) ; une trace qui tourne s'exporte telle qu'elle est à cet instant ; `path` sous la racine `project` ou `local` du stockage seulement (point 12 (f)) | **oui** sur un fichier qui existe : la version remplacée est dans la réserve (`backup.restore`) ; non sinon | `profiling.trace_exported` | `profiling.not_instrumented`, `profiling.no_trace`, `profiling.trace_export_too_large` (au-delà de `profiling.trace.export_max_bytes` : resserrer entre deux marques), `invalid_arguments` (une autre racine, avec celles qui sont admises), codes `persist.*` |
| `profiling.trace.read` | `view` (`summary`, `frames`, `marks`), `from_mark?`, `to_mark?`, `path?` (un fichier écrit par `export`, ou une copie de la réserve, sous la racine `project` ou `local` seulement), `limit?` (défaut `profiling.trace.read_limit`) | `summary` : par site, nom, nombre, total, p50, p95, p99, max ; `frames` : nombre, p50, p95, p99, max de la durée d'une frame, et les `limit` frames les plus longues avec les marques qui les encadrent ; `marks` : les marques ; toujours l'intervalle couvert, ce qui a été réécrit et les tranches comptées perdues à la copie | `observe`, **toujours un travail de fond** (point 12 (b)) : sans `path`, la trace en mémoire est copiée tranche par tranche sous contrôle de séquence, puis résumée, hors de la frame ; avec `path`, le fichier est lu | non | `job.progress`, `job.finished` | `profiling.not_instrumented` (sans `path`), `profiling.no_trace`, `profiling.trace_file_invalid` (pas notre format, ou une autre version), `profiling.mark_unknown`, `invalid_arguments` (une autre racine) |
| `profiling.trace.trim` | `discard?` | octets rendus ; avec `discard: true` sur une trace pas exportée en entier, la copie gardée : son chemin (`profiling.trace.discard_path`), son origine et son groupe, tels que `backup.list` les montre, et ses octets | `persist` : avec `discard: true` sur une trace pas exportée en entier, un travail de fond l'écrit d'abord en copie dans la réserve commune, **par le mécanisme de copie de `commandes.md` amendement 43** (la copie d'un contenu abandonné, origine `discarded`, un lot d'un fichier et son groupe, dans le contexte qu'il donne au travail de fond d'une commande `persist` ; codé par le lot `commandes-destruction-annulable`), au format du point 7, sous le chemin `profiling.trace.discard_path` (point 6) ; puis la mémoire est rendue, une fois lâchée par les copies en cours (`read`, `export`), qui la tiennent sans être coupées ; si la copie ne s'écrit pas, rien n'est rendu. **La copie est bornée comme un export** : sa taille se compte d'abord, sans rien écrire (un passage sur les tranches, dans le travail de fond) ; au-delà de `profiling.trace.export_max_bytes`, rien n'est écrit ni rendu (point 13 (g)) | **oui** : la copie de la réserve, que `profiling.trace.read {path}` lit, que `backup.list` montre et que `backup.restore` remet en fichier sous `discard_path` ; une trace exportée en entier est déjà dans son fichier (retour : ce fichier, comme pour `run`) | — | `profiling.trace_running` (l'arrêter d'abord), `profiling.trace_not_exported` sans `discard: true`, `profiling.trace_export_too_large` (la copie dépasserait `export_max_bytes` : la taille comptée et la borne ; `hint` : exporter par intervalles entre marques, ou relever `profiling.trace.export_max_bytes` dans ses bornes), `profiling.no_trace`, codes `persist.*` |

5. **Quand le moteur est compilé sans instrumentation.** Toutes les commandes `profiling.trace.*` sont déclarées dans tout build : le catalogue ne dépend pas du build (PIL-7, essais de parité). Elles répondent `profiling.not_instrumented`, une fonction bloquée au sens de DEC-142 : la raison, et dans `hint` le réglage de build `profiling.instrumentation` qui l'allume. Deux exceptions : `profiling.trace.status` répond `available: false` avec la raison, et `profiling.trace.read {path}` lit un fichier exporté ailleurs, dans tout build (c'est une lecture de fichier, pas de l'instrumentation). Coût : des entrées au registre, rien qui tourne.
6. **Réglages** (rien en dur ; déclarés par le lot, dans le fichier de ses commandes ; portée `global`, sources utilisateur et session ; prise d'effet au prochain `profiling.trace.run`, sauf `read_limit`, `export_max_bytes` et `discard_path`, au prochain appel, et `max_sites`, au premier `profiling.trace.run` du processus : la table des sites, allouée une fois, garde sa taille jusqu'à la fin du processus, et une valeur changée ensuite prend effet au prochain démarrage, ce que `profiling.trace.status` dit) :

| Réglage | Type | Défaut ; origine | Bornes |
|---------|------|------------------|--------|
| `profiling.trace.max_bytes` | octets | 32 Mio ; `reasoning` : de l'ordre d'un million d'événements, quelques secondes d'une frame chargée gardées en anneau ; `[à mesurer : nombre de zones par frame de p1-simulation]` | 1 Mio à 16 Gio, et au plus la mémoire permise ; la borne haute se resserre, au lot, pour que la borne haute d'`export_max_bytes` écrive toujours une trace pleine (point 13 (g)) |
| `profiling.trace.max_threads` | entier | deux fois les cœurs logiques lus au démarrage, plus 16 ; `machine = topology` ; `reasoning` : les ouvriers des tâches, les fils du moteur et ceux du système | 1 à 4 096 |
| `profiling.trace.chunk_bytes` | octets | **dérivé**, calculé à chaque `run` avec les valeurs de ce `run` : le plus petit de 64 Kio et de `max_bytes` divisé par `max_threads`, arrondi vers le bas à un nombre entier d'événements (point 13 (c)) ; `reasoning` : un millier d'événements par tranche, assez pour qu'un fil chargé ne prenne une tranche que rarement, assez petit pour qu'un fil calme n'en garde pas beaucoup de vide, et jamais plus que la part d'un fil quand tous écrivent ; `[à mesurer : bench/profilage-repos, partie (c)]` (point 12 (d)) ; aux défauts, 64 Kio jusqu'à 248 cœurs logiques, puis moins (16 Kio vers 1 000 cœurs) | 4 Kio à 16 Mio, et au plus `max_bytes` divisé par `max_threads` ; une valeur posée hors de ces bornes, ou un `run` dont `max_bytes` divisé par `max_threads` tombe sous 4 Kio, est refusé (`invalid_arguments`, qui nomme les trois réglages et la valeur qui manque) |
| `profiling.trace.max_sites` | entier | 65 536 ; `reasoning` : bien plus que les sites d'instrumentation du moteur et d'un jeu ; une place coûte 16 octets sur une cible de 64 bits (point 2), 1 Mio au défaut, pris seulement au premier `profiling.trace.run` du processus (point 12 (a), point 13 (c)) | 256 à 16 777 216 (256 Mio de table à la borne haute), et la table au plus la mémoire permise (`memory.allowed_bytes`) : au-delà, le `run` est refusé (`profiling.trace_memory_refused`) |
| `profiling.trace.discard_path` | chemin du stockage | `profiling/discarded-trace.json` sous la racine `local` ; `reasoning` : une trace est une mesure de la machine, pas un fichier du projet ; **un seul chemin**, pour que la borne par chemin de la réserve (`persist.backups_kept`, `commandes.md`) borne aussi le nombre de traces jetées gardées (point 13 (a)) | sous la racine `project` ou `local` du stockage seulement, comme `path` d'`export` (point 12 (f)) ; une autre racine est refusée à l'écriture du réglage |
| `profiling.trace.when_full` | `overwrite_oldest`, `stop` | `overwrite_oldest` ; `reasoning` : un enregistreur de vol, exporté après l'à-coup | — |
| `profiling.trace.mark_max_bytes` | octets | 256 ; `reasoning` : une phrase, jamais un document | 1 à 4 096 |
| `profiling.trace.max_marks` | entier | 4 096 ; `reasoning` : une marque par seconde pendant plus d'une heure | 1 à 1 000 000 |
| `profiling.trace.read_limit` | entier | 50 ; `reasoning` : un résumé qu'un agent lit d'un coup | 1 à 10 000 |
| `profiling.trace.export_max_bytes` | octets | 512 Mio ; `reasoning` : l'export se fait en un seul fichier, donc en mémoire pendant son écriture | 1 Mio à 64 Gio |

7. **Le fichier exporté.** Le format d'événements de traces que lisent l'interface de Perfetto et `chrome://tracing` (objet JSON `traceEvents` : `X` pour une zone, `i` pour une marque et une marque de frame, `C` pour un tracé, `M` pour le nom d'un fil), avec, sous une clé que les visionneurs ignorent, notre en-tête : `t3dd_trace_version`, la marque du build, les faits de la machine, l'intervalle, les comptes réécrits et perdus. `[à vérifier au départ du lot, dans la documentation publiée du format et dans celle de Perfetto : le nom de la clé d'en-tête que les visionneurs ignorent, et l'unité des instants]`. `profiling.trace.read {path}` ne lit que nos fichiers, de notre version (`profiling.trace_file_invalid` sinon). Écrit par un travail de fond, avec `serde_json` (déjà au graphe de la façade), puis `replace_file`. Fixe (format) : un seul format ; un second (binaire, plus compact) viendra par amendement s'il le faut.
8. **Demandes aux autres designs.** (a) **`core.md`** §9 et son lot de façade : les dix commandes de la table du point 4 rejoignent `profiling.status` dans la liste des commandes du socle déclarées par la façade, et leur fichier (point 10) s'ajoute aux fichiers de la façade. **Accordé le 2026-11-30** (point 13 (b)) : la phrase « Qui déclare » et la ligne des `profiling.trace.*` du §9 de `core.md` disent les dix commandes, leurs classes (`trim` en `persist`, `read` toujours de fond), leurs marques destructrices et leurs retours, et les sujets `profiling.trace_paused` et `profiling.trace_resumed` ; la table du point 4 fait foi. (b) **`commandes.md`** : les verbes sont admis, le domaine est du socle ; la copie d'origine `discarded` que garde `trim {discard}` est celle de son amendement 43, dans le contexte qu'il donne au travail de fond d'une commande `persist` (demande écrite au point 13 (a)). Le domaine réservé `trace` (DEC-144) reste au module `debug` (P3b) : les traces de performance sont sous `profiling.trace`, et le design de P3b dira ce que `trace` porte, ou le rendra. (c) **`frame.md`** : l'essai `debug_tools_change_nothing` joue aussi une trace en cours ; l'enregistreur n'écrit dans aucun monde (`core.md` §3.15).
9. **Alternatives rejetées.** (a) **Lancer l'outil de capture de Tracy par une commande** : il dépend d'un outil installé hors du moteur, à la version exacte du protocole (82) ; il n'a qu'une connexion (le profileur d'une personne le bloque) ; l'arrêter proprement demande un signal qu'un processus enfant ne reçoit pas simplement sous Windows ; et le résumé demande un autre outil de Tracy. Aucun agent ne s'en sert en CI. (b) **Écrire la trace dans un fichier pendant qu'elle tourne** : des écritures pendant la frame, même sur un autre fil, et un fichier qui grandit sans borne ; l'anneau en mémoire, puis l'export, est borné et ne touche pas la frame. (c) **Un tampon commun sous verrou** : un verrou sur le chemin de la frame, interdit. (d) **Un format binaire à nous seulement** : aucun visionneur ne le lit. (e) **Placer ces commandes dans le domaine `trace`** : il appartient au module `debug`, absent d'un build de P1 et d'une sortie « production » ; or le profilage est au socle et marche dans tout build instrumenté.
10. **Le lot `profilage-traces`** (sa ligne est à écrire dans `docs/plan/P1-lots.md` par l'agent qui conduit). **Fichiers** : `crates/t3dd_profiling/src/recorder.rs` (neuf) ; `src/cpu.rs` (la garde de zone : l'instant de début quand une trace tourne) ; `src/lib.rs` (les exports, la marque, l'appel de `mark_frame` et de `plot!` vers l'enregistreur) ; `src/sink_tracy.rs` (la marque envoyée aussi à Tracy, `Client::message`, quand un profileur est connecté) ; `src/sink_inert.rs` (les points d'entrée vides) ; `tests/recorder.rs` (neuf) ; `tests/zero_cost.rs` (étendu). `crates/t3dd_profiling/**` appartient à `core-LT`, fini : ce lot prend ces fichiers. Côté façade : `crates/t3dd_engine/src/profiling_trace.rs` (neuf : les commandes et les réglages du point 6), et la seule ligne qui l'inscrit dans `crates/t3dd_engine/src/lib.rs`, par exception. Plus `docs/manual/profiling.md` (une section « Recording a trace by command », en anglais), et `bench/profilage-repos/**` (neuf, le banc du point 3, écrit par un agent de mesures dans l'arbre du lot). **Dépendances** : `core-L7a` (le registre de la façade) et `commandes-L1` (travaux de fond, `replace_file`), tous deux fusionnés ; **`commandes-destruction-annulable`** (`commandes.md` amendement 43 : la copie d'origine `discarded` dans la réserve commune, son groupe, `backup.list` qui la montre), dont la fusion précède ce lot (point 13 (a)) ; la ligne de `lib.rs` attend la fusion de `core-L7b` s'il est ouvert. Hors du chemin de la première fenêtre (DEC-258). **Critère de fin** : `tools/check.sh` passe, étape `profiling-full` comprise ; sur un hôte sans fenêtre instrumenté, un essai de bout en bout fait `run`, 1 000 frames, trois marques, `stop`, puis `read {view: summary, from_mark: 1, to_mark: 2}`, et retrouve les nombres de zones attendus ; `export` puis `read {path}` rendent le même résumé ; sans instrumentation, chaque commande répond `profiling.not_instrumented`, `status` rend `available: false`, et `zero_cost` tient ; **le banc `bench/profilage-repos` est publié** (point 3 : médiane et p99, trois cas, au rapport du lot), et un écart de l'enregistreur au repos au-delà du bruit est corrigé avant la fusion. **Essais** : `trace_run_mark_stop_summary`, `trace_overwrite_oldest_keeps_latest`, `trace_stop_when_full`, `trace_threads_over_limit_counted`, `trace_reader_never_tears` (un écrivain et un export en même temps : chaque événement lu est entier), `trace_chunk_rewritten_during_copy_counted_lost`, `trace_busy_thread_takes_more_chunks`, `trace_sites_named_in_safe_rust` (deux fils au premier passage d'un même site : un seul numéro gardé, l'autre compté), `trace_sites_over_limit_counted`, `trace_stopped_says_reason` (les quatre raisons), `trace_read_runs_off_the_frame` (aucune frontière ne dépasse son budget pendant un `read` d'un million d'événements), `trace_path_outside_roots_refused`, `trace_trim_discard_keeps_copy` (la copie, sous `discard_path`, d'origine `discarded` et de son groupe dans `backup.list`, puis relue par `read {path}` : même résumé), `trace_trim_discard_copy_bounded` (une copie comptée au-delà d'`export_max_bytes` : refus, rien d'écrit, rien de rendu), `trace_trim_waits_for_running_copies` (un `read` en cours finit entier, la mémoire est rendue après), `trace_discarded_copies_bounded_by_path` (plus de traces jetées que `persist.backups_kept` : les plus anciennes partent sous la borne), `trace_run_replacing_exported_says_file` (le résultat nomme la trace remplacée et son fichier ; l'essai à blanc le dit), `trace_site_table_bytes_said` (la taille d'une place lue par `size_of`, rendue par `status`), `trace_max_sites_change_waits_for_restart`, `trace_chunk_default_follows_threads` (le défaut dérivé à 8, 512 et 4 096 fils ; un `run` sous 4 Kio par fil refusé), `trace_zone_start_comparable_across_threads` (deux fils qui se passent la main par un canal, cent mille fois : une zone ouverte après le passage ne commence jamais avant celle de l'autre fil, ouverte avant), `idle_recorder_allocates_nothing`, `recording_allocates_nothing`, `trace_export_read_same_summary`, `trace_file_other_version_refused`, `trace_run_refuses_unexported`, `trace_not_instrumented_refuses`, `trace_mark_text_is_untrusted` ; sous l'étape `profiler-capture` (hors CI) : `mark_reaches_tracy`.
11. **Ce qui fait mieux qu'Unreal**, et se vérifie : une trace se démarre, se marque, s'arrête et **se résume par commande, en JSON**, sans programme à part (Unreal résume une trace par un programme de traitement par lots, spec §16) ; l'enregistreur de vol est le défaut, en mémoire bornée ; au repos, sans instrumentation, rien ; avec, une lecture atomique par zone, mesurée et publiée (point 3). Défauts : D3 (aucun verrou : point 2), D4 (aucune allocation pendant une trace : `recording_allocates_nothing`), D16 (rien au repos : `idle_recorder_allocates_nothing`, `zero_cost`).
12. **Ce que la conformité du 2026-11-30 a trouvé** (commit `aae3663e`, avec `commandes.md` 43 points 60 à 65, `scene.md` 20 et 21, l'amendement 32 ; non conforme dans l'ensemble ; pour cet amendement M9, M10, M11 et les mineurs 4 à 9 ; tout est confirmé par l'architecte ; repris en place le même jour). (a) **M9, juste** : ranger un `&'static str` dans des mots `AtomicU64` puis le retrouver depuis l'entier demande du code non sûr. **Changé** : une table des sites en Rust sûr (`OnceLock`), un numéro par site, le coût du premier passage dit (point 2) ; réglage `profiling.trace.max_sites` (point 6). (b) **M10, juste** : `profiling.trace.read` sans `path` était `observe` à la frontière, et calculait p50, p95 et p99 sur de l'ordre d'un million d'événements dans la frame. **Changé** : toujours un travail de fond (point 4) ; essai `trace_read_runs_off_the_frame`. (c) **M11, juste** : le banc `bench/profilage-repos`, sa règle et sa publication au critère de fin (points 3 et 10). (d) **Mineur 8, juste** : des tranches prises à la demande au lieu d'anneaux égaux ; une tranche réécrite pendant la copie est comptée perdue, jamais relue (point 2) ; réglage `profiling.trace.chunk_bytes` (point 6). (e) **Mineurs 5 et 6, justes** : l'horloge nommée (DEC-228, point 2) ; `profiling.trace_stopped` porte ses quatre raisons et part aussi pour un arrêt seul (point 4). (f) **Mineur 7, juste** : `path` d'`export` et de `read` ne vise que les racines `project` et `local` du stockage ; une autre racine est refusée (`invalid_arguments`, avec les racines admises) ; un agent MCP en lecture ne fait donc lire au moteur aucun fichier hors du projet (point 4). (g) **Mineur 4, juste** : la spec (`pilotage-et-automatisation.md` §16) cite aussi la pause, les régions et les canaux. **Les régions** sont les intervalles entre deux marques (`from_mark`, `to_mark` d'`export` et de `read`) ; **les canaux** : `profiling.trace.run` prend `domains?` (une liste des cinq `ProfileDomain` ; défaut : tous), un site d'un domaine écarté lit le mot de l'enregistreur et saute comme au repos ; **la pause** : deux commandes neuves, `profiling.trace.pause` et `profiling.trace.resume` (`control`, immédiates ; non destructrices, l'une remet exactement ce que l'autre bascule ; refus `profiling.no_trace_running`, `profiling.not_instrumented` ; sujets `profiling.trace_paused`, `profiling.trace_resumed`) : pendant la pause, chaque site saute comme au repos, la trace et ses tranches restent. Verbes `pause` et `resume` admis (`commandes.md` §9.3, déjà employés par `job.*`). Les huit commandes deviennent dix : **demande à `core.md`** (§9 et la ligne des `profiling.trace.*`) par un amendement que l'agent qui conduit fait écrire (un autre architecte écrit `core.md` en ce moment). Essais `trace_pause_resume_skips_events`, `trace_domains_filter_skips_sites`, au lot `profilage-traces`. (h) **Mineur 9, juste** : la phrase « à verser… `core.md` est en relecture » est retirée (point 8). (i) **M2 de `commandes.md`, juste** : l'exception « une trace est une mesure de la session, pas le travail d'une personne » réduisait PIL-9 par un choix d'agent ; elle est retirée (`commandes.md` amendement 43 point 60 (c)). `profiling.trace.run` ne remplace plus jamais une trace gardée pas exportée en entier (`replace` retiré : elle refuse, et dit quoi faire ; précisé au point 13 (g) : une trace exportée en entier est remplacée, et c'est destructeur, retour par son fichier) ; `profiling.trace.trim {discard: true}` d'une trace pas exportée en entier en garde d'abord une copie dans la réserve commune, et devient `persist`, marquée destructrice, sa copie pour retour (point 4) ; essai `trace_trim_discard_keeps_copy`. Coût : une écriture de la trace (au plus `max_bytes`) dans un travail de fond, seulement quand on jette une trace jamais exportée. **Écarté** : rien.
13. **Ce que la seconde conformité du 2026-11-30 a trouvé** (commit `dbe66d76`, avec `commandes.md` 43 points 60 à 66, `scene.md` 20 et 21, `frame.md` 23, `gpu.md` 12 et l'amendement 32 ; non conforme dans l'ensemble, 0 bloquant, 10 majeurs, 15 mineurs ; pour cet amendement N2, N7, les mineurs 7, 8, 9 et une part du mineur 10 ; tout est confirmé par l'architecte sur le texte et sur le code cité ; repris en place le même jour). (a) **N2, juste** : la copie d'origine `discarded` de `trim {discard}` passait par `keep_copies`, que `commandes.md` amendement 43 point 61 (d) ne donne qu'à `DestroyCtx`, pas au contexte d'un travail de fond d'une commande `persist` ; le lot n'en dépendait pas ; et la réserve, rangée par chemin, n'avait pas de chemin pour une trace jamais exportée. **Changé** : la copie est gardée **par le mécanisme de copie de `commandes.md` amendement 43**, dans le contexte que `commandes.md` donne au travail de fond d'une commande `persist` (sa forme exacte est écrite : `PersistCtx::keep_copies`, `commandes.md` amendement 43 point 68 (c) ; le texte d'ici ne demande que la copie d'origine `discarded`, un lot d'un fichier, son groupe, et « rien n'est rendu si elle ne s'écrit pas ») ; le lot dépend de `commandes-destruction-annulable` (point 10) ; le chemin est le réglage `profiling.trace.discard_path`, **un seul chemin** sous la racine `local`, pour que la borne par chemin de la réserve (`persist.backups_kept`) borne aussi le nombre de traces jetées gardées (point 6). (b) **N7, juste** : le §9 de `core.md` gardait `trim` en `control`, `read` en travail de fond seulement avec `path`, aucune marque destructrice, et n'avait ni `pause` ni `resume`. **Changé** : la phrase « Qui déclare » et la ligne des `profiling.trace.*` du §9 de `core.md` sont accordées (dix commandes, classes, marques et retours, cinq sujets), et elles seules ; le point 8 (a) le dit. (c) **Mineur 7, juste** : une place de la table des sites pèse 16 octets sur une cible de 64 bits, pas 8 (sources au point 2 ; 1 Mio au défaut) ; la prise d'effet de `max_sites` se contredisait (en-tête du point 6 accordé : au premier `run` du processus, puis au prochain démarrage, dit par `status`) ; le défaut de `chunk_bytes` sortait de sa borne au-delà d'environ 248 cœurs logiques : il est **dérivé** à chaque `run` (le plus petit de 64 Kio et de la part d'un fil), et un `run` qui ne laisse pas 4 Kio à chaque fil est refusé en nommant les trois réglages. (d) **Mineur 10, pour ce lot** : la ligne de `profilage-traces` à écrire dans `docs/plan/P1-lots.md` est rendue à l'agent qui conduit, qui l'écrit (un architecte n'écrit pas dans `docs/plan/`). (e) **Rien ne reste à `commandes.md`** : `PersistCtx::keep_copies` est écrite à son amendement 43 point 68 (c). (f) **Écarté** : rien. (g) **Mineur 8, juste, en deux parts.** **`run`** : sous la définition de `commandes.md` amendement 43 point 60 (a) (« une trace gardée » est de ce qu'une commande peut retirer), `run` qui remplace une trace gardée et exportée en entier est destructrice ; la colonne dit « oui », son retour est le fichier exporté (ou sa version dans la réserve s'il a été remplacé depuis), et le résultat nomme la trace remplacée et son fichier. Une trace est exportée en entier quand les exports faits depuis son arrêt la couvrent, des intervalles entre marques mis bout à bout comptant (point 4). **La copie de `trim {discard}`** n'avait pas de borne et s'écrivait d'un bloc : elle est bornée comme un export, par `export_max_bytes`, sa taille comptée avant toute écriture ; au-delà, refus, rien d'écrit ni de rendu, et le `hint` dit les deux issues (exporter par intervalles entre marques, relever la borne). **Limite, et ce qui la ferme** : une trace sans marque dont la copie dépasserait même la borne haute d'`export_max_bytes` (64 Gio) ne pourrait ni se jeter ni être remplacée ; le lot mesure donc, sur `p1-simulation`, les octets du format par octet de tranche (`[à mesurer au lot]`), et **resserre la borne haute de `max_bytes`** pour qu'une trace pleine s'écrive toujours sous la borne haute d'`export_max_bytes` ; le rapport du lot publie le rapport mesuré et la borne qui en sort. Coût : un passage de comptage sur les tranches, dans le travail de fond, seulement pour jeter une trace jamais exportée. (h) **Mineur 9, juste** : l'horloge ne suivait pas la répartition de DEC-228 et coûtait environ deux fois plus par zone. **Changé** (point 2) : le début d'une zone sur `MonotonicClock` (comparé entre fils), sa durée sur `ThreadStopwatch` (mesurée sur un fil) ; environ 20 ns par zone tracée au lieu d'environ 34, chiffres de `prep-memoire` à reprendre par le banc du point 3, partie (c) ; la garde grandit de 16 octets (point 3) ; essai `trace_zone_start_comparable_across_threads`.

### Amendement 31 (2026-11-30, validé par DEC-233 après sa conformité)

Ce que le lot `controle-metal-cibles-telephone` a codé (branche `lot/P2-controle-metal-cibles-telephone`, tête `874f7e09`, lu sur le code), accordé à ce design ; avec `gpu.md` amendement 11. Lot : `controle-metal-cibles-telephone`. **Repris le 2026-11-30 après sa conformité** : points 1 à 4 corrigés en place, point 5 neuf. **Repris une seconde fois le même jour après la seconde conformité** (m-d) et sur le code de la tête `a08a80c5` : points 1 et 3 réécrits en place, point 6 neuf. **Repris une troisième fois le même jour** après la troisième conformité des designs du chemin (m3, sur `4e619e39`) et la conformité finale du lot (M1, M2, m6), **sur le code du lot à la tête `250e9fec`, puis sur sa tête finale `cea39e3d`** (arbre du lot, lues le 2026-11-30 ; `a08a80c5` n'était pas final : `2ffac970`, `a584aa79`, `01758c29`, `662890f2`, `878f9023`, `250e9fec` ont suivi) : points 1, 2, 3 et 6 corrigés en place, point 7 neuf (ce que le code final fait de plus, l'écart daté de ce qui est rouge, deux voies écartées), point 8 neuf (ce que les deux conformités ont trouvé) ; le §15.20 point 8 accordé. **Retouché le même jour après la conformité de cet amendement** (sur `89f5f747`, M-a, m-a, m-b) : points 2, 3, 7 (g) et 7 (h) corrigés en place, §15.12 et §15.17 accordés, point 9 neuf.

1. **Une sélection de plus pour `dev.target.check` : `apple_mobile`** (accordé en place au §15.12, à la ligne de `dev.target.check` et au paragraphe qui la suit, au §15.17 et à la ligne T-CPU-16 du §8). Elle prend **les crates du moteur qui portent du code d'iPhone et d'iPad, socle compris** : la sélection `socle` ne compile que les bibliothèques du socle, jamais leurs essais ni leurs options. La liste est la constante `APPLE_MOBILE_CRATES` de `xtask/src/features.rs` : **sept crates aujourd'hui**, `t3dd_alloc`, `t3dd_engine`, `t3dd_link` (le point d'entrée d'un hôte, qui lit les limites du système par `sysctl`), `t3dd_metal_bridge` (la couche Metal, dont la surface prend une vue d'UIKit), `t3dd_profiling`, `t3dd_tasks`, `t3dd_topology` ; chaque entrée (`AppleMobileCrate`) nomme aussi **les options de la crate derrière lesquelles ce code vit** (aujourd'hui `t3dd_profiling` avec `instrumentation`, le client de Tracy). **Deux passes**, pour les cibles de `APPLE_MOBILE_TARGETS` (aujourd'hui la seule `aarch64-apple-ios`) : la première, options par défaut, compile **toutes les cibles** de ces crates, essais compris (le code écrit sous `cfg(test)` pour un système qui n'est pas celui de la machine ne serait sinon jamais compilé), puis les **analyse** (lints, `--no-deps`) ; la seconde fait de même pour les crates qui ont des options dans la liste, ces options allumées. **Cargo continue après une crate refusée** (son option `--keep-going`, à la compilation et à l'analyse des deux passes ; point 7 (a)) : chaque crate de la liste qui ne dépend pas d'une crate refusée est compilée et analysée quand même, et **toutes les étapes des deux passes tournent**. Le résultat gagne `failed_options` : les options de la passe qui a échoué la première (`<crate>/<option>`), vide quand c'est la première passe ; `failed_step` dit la première étape qui a échoué ; `refused_crates` **cumule toutes les crates refusées** (une crate laissée de côté parce qu'une de ses dépendances a échoué n'y est pas : la dépendance l'est). Noms accordés, internes à l'outil : la valeur `apple_mobile` de l'argument est `TargetSelection::AppleMobile` (`xtask/src/commands/features.rs`), qui devient `Selection::AppleMobile` dans `xtask/src/features.rs` (la sélection `socle` y est `Selection::Foundation`) ; `APPLE_MOBILE_TARGETS`, `APPLE_MOBILE_CRATES`, `IOS_TARGET`.
2. **L'étape `mobile-targets`**, qui ne tourne que **nommée** (`on_demand_steps` de `tools/check.sh`) : en CI à chaque porte, et au contrôle complet d'avant fusion de tout lot qui touche une crate du socle ou de `APPLE_MOBILE_CRATES`, où l'agent qui conduit la nomme (`gpu.md` amendement 11 point 3 ; accordée en place au §15.17 et à la ligne T-CPU-16 du §8). Elle lance la sélection `socle`, puis `apple_mobile`, chacune suivie de l'essai qui prouve qu'un appel propre à un système laissé sans garde y échoue, **qui tourne même si la sélection échoue** (il compile un workspace d'essai, sans les dépendances du moteur ; choix de l'agent qui conduit après la conformité de cet amendement, M-a : la ligne de `tools/check.sh` lance la sélection puis son essai, chacun compté à part, au lieu de lier l'essai à la réussite de la sélection) : `phone_targets_refuse_an_unguarded_system_call`, puis `apple_mobile_target_refuses_an_unguarded_system_call`. Les deux sélections tournent même si l'une échoue (la partie iOS ne demande ni le kit Android ni sa cible), et l'étape échoue à la fin en nommant la sélection ou l'essai fautif : elle échoue toujours si l'une ou l'autre sélection échoue, mais la preuve de la garde et celle de la sélection qui continue (point 7 (a)) tournent à chaque passage. La CI l'appelle telle quelle (`.github/workflows/ci.yml`, commentaire accordé), **dès que les cibles sont installées, même quand la recherche du kit Android a échoué** (le travail reste alors en échec, mais la partie iOS dit son propre résultat), et jamais après une annulation (point 7 (f)). **La consigne « nommer `mobile-targets` au contrôle complet d'avant fusion de tout lot qui touche le socle ou la liste » est au plan** (`docs/plan/P1-lots.md` §5) ; tant que l'écart daté du point 7 (h) tient, l'agent qui conduit lit le résultat de la partie iOS crate par crate.
3. **Une crate du moteur qui porte du code d'iPhone et d'iPad est dans la liste, avec ses options** (corrigé après la conformité du 2026-11-30, m6, puis après la seconde, m-d, puis après la troisième et la conformité finale du lot ; **lu sur le code final du lot, tête `cea39e3d`**) : un essai de l'outil (la garde) lit le manifeste et chaque fichier Rust de chaque crate du moteur (les crates des outils, jamais dans un programme d'hôte, en sont exemptées), sans les espaces, et y cherche les **marques** d'un code de ces systèmes : une condition `target_os = "ios"` ou `target_vendor = "apple"`, **dans tout le texte** d'un source, commentaires et chaînes compris, ou d'un manifeste (dans un manifeste, `\"` est lu comme `"`), et, **dans un manifeste seulement**, le nom d'une cible `-apple-ios`, **cherché dans tout le manifeste, commentaires compris** (comme dans une table `[target.<cible>.…]` ; dans un source, ce nom seul ne marque rien). Elle refuse : (a) une crate marquée qui n'est pas dans `APPLE_MOBILE_CRATES`, **même du socle** ; (b) une crate de la liste sans marque (la liste est périmée, ou la crate renommée) ; (c) un fichier marqué dont le module est déclaré derrière une option que la liste n'allume pas : **les options qui gardent un fichier** se lisent dans les attributs intérieurs **en tête du fichier**, après ses commentaires (`#![cfg(feature = "…")]`, lus jusqu'au crochet qui ferme chaque attribut, en sautant les chaînes ordinaires), et dans la condition écrite devant chaque `mod <nom>` de son module **ou d'un module qui le contient**, en remontant jusqu'à l'élément précédent (le dernier `;`, `{` ou `}`) ; `mod <nom>` se reconnaît comme un mot entier suivi de `;` ou `{` ; **une option nommée sous `not(…)`, à toute profondeur, doit être éteinte et ne garde rien** ; (d) une option de la liste qui n'est pas une option de sa crate. **La marque du constructeur vaut aussi sous macOS** : `target_vendor = "apple"` est vrai pour macOS, iOS, iPadOS, tvOS, visionOS et watchOS ; un code ainsi gardé, même écrit pour macOS, **est compilé pour iPhone** : sa crate entre donc dans la liste à raison, et DEC-142 veut qu'il y soit compilé. Ce que cela fait à la liste : elle grandit avec chaque crate qui garde du code de macOS par le constructeur plutôt que par `target_os = "macos"` ; on compile plus, sans danger ; une crate qui ne garde son code de macOS que par `target_os = "macos"` n'est pas marquée et n'y entre pas. **Limites, et faux refus admis** : la garde lit le code comme un texte, pas comme le compilateur ; **ce qu'elle ne voit pas, et ce qu'elle refuse que le compilateur accepterait, sont écrits au manuel des outils** (`docs/manual/workspace-tools.md`, « What it does not see » et « What it refuses, or asks for, that the compiler would not »), qui fait foi : ce design ne les recopie pas (à la tête `cea39e3d` : dix limites, trois faux refus admis, et un cas où la garde demande à raison plus que le compilateur, la marque du constructeur, vraie sous macOS ; le manuel fait foi ; dont l'alias de configuration, un module nommé par `#[path]`, `required-features`, un script de construction qui teste la cible, une chaîne brute dans un attribut de tête). Essais : `every_engine_crate_with_code_of_apple_mobile_systems_is_compiled_for_them` (sur le vrai workspace : la liste est exactement les crates marquées, et les options de chacune celles derrière lesquelles ce code vit), `the_apple_mobile_guard_sees_each_fault` (chaque faute, posée exprès), `the_apple_mobile_guard_reads_the_options_of_a_module` (les options d'un module qui contient, la tête d'un fichier, les négations), `apple_mobile_selection_holds_the_metal_layer` (la liste, ses options, la cible) ; et l'essai de la sélection qui continue après une crate refusée (point 7 (a)).
4. **tvOS et visionOS n'y entrent pas** : c'est la lecture que ce design fait de DEC-256, qui reporte tout lot sur ces systèmes. `gpu.md` amendement 11 le dit pour la couche Metal.
5. **Ce que la conformité du 2026-11-30 a trouvé pour cet amendement** (avec `frame.md` 22, `presentation.md` 9, `gpu.md` 11 ; non conforme dans l'ensemble) : M8 (juste) : `mobile-targets` ne tourne que nommée ; quand elle tourne, point 2 ; m6 (juste) : le nom de la valeur de l'argument et ce que la garde lit, points 1 et 3 ; m7 (juste) : « jamais sur la machine du mainteneur » n'est plus vrai depuis DEC-252 (la cible iOS y est installée), accordé en place au §15.12. **Écarté** : rien.
6. **Ce que la seconde conformité du 2026-11-30 a trouvé pour cet amendement** (sur `2150fc9c`, avec `frame.md` 22, `presentation.md` 9 et 10, `gpu.md` 11 ; non conforme dans l'ensemble) : **m-d** (juste) : la garde était décrite sur un code qui bougeait encore, et la marque du constructeur `apple` vaut aussi sous macOS. **Ce qui a changé** : points 1 et 3 réécrits sur le code final du lot (tête `a08a80c5` : sept crates, socle compris ; les options par crate et la seconde passe ; `failed_options` ; la marque de cible lue dans les manifestes seulement ; les fautes (c) et (d) ; les deux limites écrites) ; ce que la marque du constructeur fait à la liste, dit au point 3 ; « les crates hors socle » corrigé en « les crates du moteur qui portent du code d'iPhone et d'iPad, socle compris » au §15.12 (la ligne de `dev.target.check`), au §15.17 (où « jamais sur la machine du mainteneur » restait aussi, contre DEC-252) et à la ligne T-CPU-16 du §8. **Écarté** : rien. **Reste à la conformité finale du lot** : confirmer la liste sur le workspace réel au moment de sa fusion (fait par la conformité finale, à la lecture ; l'essai sur le vrai workspace, qui n'est pas ignoré, tourne à chaque étape `test`, donc **à chaque contrôle par défaut**, et pas seulement avec `mobile-targets` : point 7 (g)).
7. **Ce que le code final du lot fait de plus** (tête `250e9fec`, lue le 2026-11-30, puis **tête finale `cea39e3d`**, relue après la conformité de cet amendement ; accordé en place aux points 1, 2, 3 et 6, au §15.12 (la ligne de `dev.target.check`), au §15.17 (le critère, hors l'écart daté) et au §15.20 point 8 ; texte proposé par la conformité finale du lot, repris et complété). (a) **La sélection continue après une crate refusée** : la constante `KEEP_GOING_OPTION` (`--keep-going` de Cargo, une option stable) est passée à la compilation et à l'analyse des deux passes d'`apple_mobile` ; toutes les étapes tournent ; `failed_step` et `failed_options` disent le premier échec ; `refused_crates` cumule toutes les crates refusées ; une crate laissée de côté pour une dépendance refusée n'est pas nommée, la dépendance l'est ; un essai de l'outil le prouve (deux crates sans lien, l'une fautive : l'autre est compilée quand même, la fautive seule nommée). (b) **Les options qui gardent un fichier marqué** se lisent comme le point 3 (c) le dit (tête du fichier lue jusqu'au crochet qui ferme chaque attribut ; module qui contient ; mot entier) ; un attribut intérieur d'un module écrit dans le fichier ne garde que ce module. (c) **Une option sous `not(…)`**, à toute profondeur, ne garde rien. (d) **Les marques** se cherchent dans tout le texte, commentaires et chaînes compris ; `-apple-ios` dans tout le manifeste. (e) **Le journal** : une ligne sur la sortie d'erreur dit où commence la seconde passe (`dev.target.check: second pass for <cible>, options on: …`). (f) **La CI** : l'étape « Compile for the targets » tourne dès que les cibles sont installées, même quand la recherche du kit Android a échoué (le travail reste en échec), jamais après une annulation ; la partie iOS dit ainsi son propre résultat. (g) **Essais** : s'ajoutent `the_apple_mobile_guard_reads_the_options_of_a_module` et `apple_mobile_goes_on_past_a_crate_that_fails`, l'essai de (a), appelé par `apple_mobile_target_refuses_an_unguarded_system_call`, donc lancé par `mobile-targets` seulement, et à chaque passage de l'étape, même quand la sélection échoue (point 2), et `only_apple_mobile_goes_on_past_a_failure_in_every_command` (pur, à chaque étape `test`) ; la garde sur le vrai workspace tourne à chaque étape `test`, donc à chaque contrôle par défaut ; `apple_mobile_target_refuses_an_unguarded_system_call` reste ignoré hors de `mobile-targets` (il demande la cible iOS). (h) **Écart daté du 2026-11-29, constaté le 2026-11-30 (R-33 de `docs/plan/risques.md`) : ce qui est rouge aujourd'hui.** `t3dd_alloc` ne compile pas pour `aarch64-apple-ios` (`mimalloc` 0.1.52, option `extended` ; `core.md` amendement 25 point 33) : la crate `mimalloc` est refusée ; `t3dd_alloc`, `t3dd_engine`, `t3dd_tasks` et `t3dd_link` (qui dépend de `t3dd_alloc` par `t3dd_command` puis `t3dd_collections`) sont **sautées**, donc ni compilées ni analysées pour iOS ; **`t3dd_metal_bridge`, `t3dd_topology` et `t3dd_profiling` sont compilées et analysées pour iOS, essais compris, et la seconde passe ne refuse rien**. Sur une machine sans kit Android (celle du mainteneur aujourd'hui), la partie `socle` est refusée en entier avant toute compilation (`c_compiler_missing`), y compris pour la cible iOS ; l'étape sort donc en échec sur la machine. **En CI aussi**, la partie `socle` échoue pour iOS sur `mimalloc` ; cette sélection ne continue pas après un échec, si bien que ses autres bibliothèques n'y sont pas sûrement compilées pour iOS. **Les deux essais de l'étape tournent malgré l'écart** (point 2 : ils compilent un workspace d'essai sans `mimalloc`) : `apple_mobile_target_refuses_an_unguarded_system_call` (partie `apple_mobile-test`, et par lui l'essai de (a)) passe sur la machine comme en CI ; `phone_targets_refuse_an_unguarded_system_call` (partie `socle-test`) compile son témoin pour Android aussi, donc **échoue sur une machine sans kit Android** (`c_compiler_missing`, la même cause que la partie `socle`), et passe en CI. Sur la machine du mainteneur, l'étape nomme donc `socle`, `socle-test` et `apple_mobile` ; tout autre nom est un refus neuf. **Ce qui le lève** : pour iOS, le lot `alloc-option-par-cible` (`docs/plan/P1-lots.md`, avant la porte de P1) ; pour la partie `socle` : le kit Android installé sur la machine, **et `alloc-option-par-cible` partout** (la CI ne le lève pas : elle reste rouge sur `mimalloc` jusque-là). **D'ici là**, au contrôle d'avant fusion, l'agent qui conduit lit le résultat de la partie iOS crate par crate (les trois crates compilées doivent le rester, `mimalloc` seule nommée), et le rapport de P2 le dit ; DEC-142 (3) n'est tenue que pour ces trois crates. (i) **Deux voies écartées** (m6 de la conformité finale) : **une clé de manifeste par crate** (comme `web-target = true` dans `[package.metadata.t3dd]`), au lieu d'une liste tenue dans l'outil : `modules-et-build.md` EX-3 veut que chaque module déclare ses plateformes par des données, et cette clé le ferait ; écartée **pour ce lot seulement** : la liste porte aussi les options de chaque crate, qu'une clé booléenne ne dit pas, et la garde, qui compare la liste aux marques du code, refuserait pareil une clé oubliée ; à reprendre quand la déclaration des plateformes de `modules-et-build.md` sera écrite, la liste devenant alors une lecture de ces clés ; **une seconde passe qui allume toutes les options des crates de la liste permises sur la plateforme**, au lieu de lire les options dans le texte : elle retirerait la lecture des options et la plupart des limites, mais la table des plateformes de l'outil ne connaît pas iOS, et allumer toutes les options compilerait pour iPhone des options qui n'y sont pas permises, donc des refus qui ne concernent pas ces systèmes ; à reprendre si cette table gagne iOS.
8. **Ce que la troisième conformité des designs du chemin** (sur `4e619e39`, m3) **et la conformité finale du lot** (M1, M2, m6) **ont trouvé pour cet amendement.** m3 et M1 (justes : le texte décrivait `a08a80c5`, qu'il appelait « code final », et le manuel donnait d'autres limites) : points 1, 2, 3 et 6 relus et accordés sur la tête `250e9fec`, point 7 (a) à (g) ; les limites renvoyées au manuel au lieu d'être recopiées (point 3). M2 (juste : ce qui est rouge n'était écrit comme écart daté ni ici ni dans `gpu.md` amendement 11, dont le point 3 exigeait que la partie iOS passe) : point 7 (h) ; `gpu.md` amendement 11 point 3 accordé. m6 (juste) : point 7 (i). **Pour l'agent qui conduit** (ce design n'écrit pas dans `docs/plan/`) : la ligne du lot dans `docs/plan/P2-lots.md` nomme `alloc-option-par-cible` et se met à jour (sept crates, socle compris, tête finale `cea39e3d`) ; la validation de cet amendement par DEC-233 (M3 de la conformité finale). **Écarté** : recopier au design les limites du manuel (deux textes à tenir d'accord ; le manuel, livré avec l'outil, fait foi).
9. **Ce que la conformité de cet amendement** (au commit `89f5f747`, face au code `250e9fec` : conforme après retouches, 0 bloquant, 1 majeur, 3 mineurs) **a trouvé.** **M-a** (juste : `tools/check.sh` liait l'essai de chaque sélection à sa réussite, si bien que les deux essais de l'étape, et l'essai de (a) qu'appelle le second, ne tournaient ni sur la machine ni en CI tant que l'écart tient ; et le point 7 (h) disait à tort que la CI lève l'écart du socle) : **la voie retenue par l'agent qui conduit est la (1)** : l'auteur du lot change `tools/check.sh` pour que l'essai de chaque sélection tourne même quand elle échoue, l'étape échouant toujours si l'une ou l'autre échoue ; points 2, 7 (g) et 7 (h) accordés ; `gpu.md` amendement 11 points 1 et 6 accordés. **m-a** (juste) : §15.12 et §15.17 accordés, en-tête du point 7 complété. **m-b** (juste) : « trois faux refus » devient « deux faux refus admis, et un cas où la garde demande à raison plus que le compilateur » (point 3). **m-c** (pour l'agent qui conduit, hors du design) : la ligne du lot dans `docs/plan/P2-lots.md` (sept crates, socle compris, tête `cea39e3d`, `--keep-going`). **Écarté** : la voie (2) (garder le code tel quel et lancer l'essai à la main) : la preuve resterait hors du contrôle.

### Amendement 32 (2026-11-30, validé par DEC-233 après sa conformité)

Le contrôle des specs du 2026-11-30 trouve dans ce design un écart grave, le huitième de sa liste : la liaison dynamique en développement. Il y trouve aussi trois écarts moyens du build. `docs/specs/modules-et-build.md` fait foi. **Repris en place le 2026-11-30 après sa conformité (point 9, neuf ; la question d'EX-6 au mainteneur), puis une seconde fois le même jour après la seconde conformité et la réponse du mainteneur, DEC-271 (point 10, neuf).**

1. **La liaison dynamique en développement : ce que le build permet** (EX-5 : « le build doit permettre la liaison dynamique en développement et la liaison statique pour la livraison, avec un comportement fonctionnel identique » ; **remplace** au §2 la réponse « statique seulement, sauf gain mesuré » pour EX-5 et Q-8, accordée en place). Le rapport de P0 disait « pas mesurée, à refaire en P1 », et aucun lot de P1 ne l'écrivait. **Le mécanisme** (repris après la seconde conformité, point 10) : une crate neuve `t3dd_dev_dylib` (couche de la façade), `crate-type = ["dylib"]`. **Tout son contenu est derrière son option `game-link`** : la dépendance à la façade `t3dd_engine` (facultative), la réexportation de la façade et, par elle, des crates du moteur qu'un jeu emploie ; sans l'option, la crate est vide et ne dépend de rien. Un jeu, et l'exemple `p1-simulation`, la lie par une option à lui, **`dev-dynamic`**, qui active `dep:t3dd_dev_dylib` et `t3dd_dev_dylib/game-link`, **et implique `t3dd-development`** (l'option de la sortie de développement, `core.md` §3.2) ; le jeu y ajoute une seule ligne, `#[cfg(feature = "dev-dynamic")] use t3dd_dev_dylib as _;` : le compilateur prend alors les crates du moteur dans cette bibliothèque partagée, une seule copie. Le jeu se compile seul ; modifier le jeu ne relie plus tout le moteur. **Le réglage** (ligne complète, reprise après la seconde conformité, point 10 (b)) : `dev.build.linking`, choix `static` ou `dynamic` ; défaut `static`, origine `to_measure: bench/temps-de-build, séries du point 3` (la valeur qui gagne au-delà du bruit le remplace, DEC-130) ; **un réglage de build à choix** (`reglages.md` §3.13 : un choix devient une option Cargo, choisie par le manifeste du jeu) : sa valeur est l'option `dev-dynamic` du manifeste du jeu, prise d'effet au prochain build ; il ne vaut que pour la **sortie de développement**, quel que soit le profil de compilation (un build de développement optimisé peut lier en dynamique, sans optimisation à l'édition des liens, point 2 (f)) ; aucune valeur par niveau de rendu. **Par quelle commande un développeur construit et lance son jeu, et où elle lit le réglage** : par Cargo, `cargo run` (ou `cargo build`, `cargo test`) dans le dossier du jeu, la commande de tout projet Rust, que les éditeurs de code appellent aussi ; ce design ne conçoit pas d'autre commande de build. Le build de développement est celui qui active `t3dd-development` ; `dev.build.linking = dynamic` met `dev-dynamic` **au même endroit que `t3dd-development`, dans les options par défaut du manifeste du jeu** (`[features] default`), et `static` l'en retire : Cargo lit donc le réglage à chaque build, par tous les chemins (REG-4), sans outil entre Cargo et le développeur. **L'écrire** : `project.build_setting.set {name: "dev.build.linking", value}` (`reglages.md` §9, outil `t3dd` : « configuration du build du projet écrite (option ou `[env]`) »), ou à la main dans le manifeste (le manuel le montre). **Le lire** : `setting.get dev.build.linking`, que la façade répond comme ses autres réglages de build, par la constante de la crate qui le compile : `t3dd_dev_dylib/game-link` active l'option `dynamic-linking` de `t3dd_engine`, qui ne fait que poser cette constante ; l'écrire à l'exécution rend `setting.build_time`. **Les exemples du dépôt** : `p1-simulation` déclare `dev-dynamic` sans la mettre par défaut ; l'étape `dynamic-link` (point 4) et la mesure du point 3 passent `--features dev-dynamic` (la mesure par l'argument `cargo_args` qui existe, `xtask/src/commands/build_time.rs`) ; aucun code de `xtask` ne lit le réglage. **Ce qui manque ailleurs, demandé** (point 10 (b)) : `core.md` §3.2 ne dit pas où un build de développement active `t3dd-development` (« l'outil `t3dd` l'active », sans commande qui construise) ; la lecture retenue ici, les options par défaut du manifeste qu'écrit `project.create`, est demandée à `core.md` ; aucun lot n'écrit encore `project.build_setting.set` : demandé à `reglages.md`. D'ici là, le réglage se pose à la main dans le manifeste, et le manuel le dit.
2. **Ses limites en Rust, dites.** (a) **Aucune ABI stable** : la bibliothèque et le jeu se compilent par le même compilateur, avec les mêmes options, dans le même build ; ce n'est pas un système de greffons (P7, `code-de-jeu.md`, en traite). (b) **Les génériques et le code mis en ligne** se monomorphisent dans la crate qui les emploie : seul le code non générique profite de la bibliothèque partagée. C'est une raison de plus pour la règle « pas de générique dans une API publique entre crates » (`07-conventions-rust.md`). (c) **Une seule copie** de chaque crate : une crate du moteur liée à la fois en statique et par la bibliothèque doublerait ses variables statiques et ses fils. Le compilateur refuse déjà, au lien, une crate qui figurerait deux fois `[à vérifier au départ du lot : le message du compilateur et le cas qu'il couvre, Rust Reference, « Linkage », https://doc.rust-lang.org/reference/linkage.html, lue le 2026-11-30]` ; le contrôle de `dev.crate_graph.check` (point 4) est un second filet, qui le dit avant le build et nomme la crate. (d) **La bibliothèque standard** est liée dynamiquement avec elle : `-C prefer-dynamic` la demande ; qu'un graphe qui contient une `dylib` la lie en dynamique sans cette option est `[à vérifier au départ du lot, même page]`. L'exécutable ne tourne alors que par `cargo run` ou un lanceur qui donne le chemin des bibliothèques (constaté en P0, `liaison-dynamique.txt`). (e) **Sous Windows**, une bibliothèque partagée a une borne de symboles exportés (65 535 entrées dans la table d'exportation d'un fichier PE `[à vérifier au départ du lot : documentation de Microsoft sur le format PE, et le nombre de symboles qu'exporte une `dylib` Rust de cette taille]`). **Repli, si la borne est atteinte** : la bibliothèque se coupe en deux (`t3dd_dev_dylib_base` pour le socle, `t3dd_dev_dylib` pour le reste), chacune sous la borne ; si la coupe ne suffit pas, le mode dynamique est un **écart déclaré et daté pour Windows**, avec le nombre de symboles mesuré, et le critère de fin du point 8 le dit. (f) Pas d'optimisation à l'édition des liens dans ce mode : c'est un mode de développement. (g) **L'allocateur global** : le moteur pose son allocateur dans le **programme**, par `install_engine_allocator!` (`crates/t3dd_alloc/src/allocator.rs`), et les essais « zéro allocation » le leur par `install_counting_allocator!` (`counting.rs`) ; la bibliothèque standard dit qu'un `#[global_allocator]` ne se déclare qu'une fois dans un programme et ses dépendances (documentation de `std::alloc`, https://doc.rust-lang.org/std/alloc/index.html, lue le 2026-11-30). Que le code des crates prises dans la `dylib` passe bien par l'allocateur déclaré par le programme, et que l'allocateur qui compte voie leurs allocations, est `[à vérifier au départ du lot]`, **et probablement faux** : un contributeur du compilateur écrit que « l'allocateur global employé est fixé quand on lie une `dylib` » (bjorn3, forum interne du projet Rust, fil « Blazing fast unlinking », 1er juillet 2024, https://internals.rust-lang.org/t/blazing-fast-unlinking/21073?page=2, lu le 2026-11-30), et un autre que `#[global_allocator]` est « essentiellement non spécifié » pour la liaison dynamique (même fil, 3 juillet 2024) ; ce n'est pas une documentation, d'où la vérification. **Trois issues, dans cet ordre** (reprises après la seconde conformité, point 10 (d)) : (i) l'allocateur déclaré par le programme sert aussi le code de la bibliothèque : rien ne change ; (ii) **sinon, la bibliothèque installe elle-même l'allocateur du moteur**, avec le même choix que le programme (`memory.allocator`) : la ligne d'allocateur de la liste générée du jeu passe sous `#[cfg(not(feature = "dev-dynamic"))]`, et `dev-dynamic` transmet le choix à `t3dd_dev_dylib` par une option par valeur de `memory.allocator` ; `memory.*` rend alors exactement ce qu'il rend en statique ; seuls les essais « zéro allocation », dont l'allocateur qui compte s'installe dans chaque programme d'essai, ne tournent qu'en statique : l'étape `dynamic-link` les saute en le disant, et c'est un écart déclaré et daté, qui ne touche que ces essais ; (iii) si ni (i) ni (ii) ne tient, le moteur prend en développement dynamique l'allocateur du système, et **l'écart daté d'EX-5 (« comportement fonctionnel identique ») nomme ce qui change** : tout ce que `memory.*` lit de l'allocateur du moteur — son nom, sa version et ses statistiques (`memory.info`), le total et le non étiqueté du tas global (`memory.status`), ce que `memory.tag.list` en tire, le coup de pouce `memory.trim {scope: allocator}` (refusé ou d'un autre effet), et ce que la pression et `memory.allowed_bytes` lisent de ces chiffres —, le lot dressant la liste exacte d'après `core.md` §6 ; plus les essais « zéro allocation », comme en (ii).
3. **La mesure qui dit ce qu'on y gagne** : `dev.build_time.measure` en incrémental, sur `p1-simulation` en deux cas, « un fichier du jeu modifié » et « un fichier de `t3dd_ecs` modifié » (dépendants permis), avec et sans l'option `dev-dynamic` (passée par l'argument `cargo_args` de la mesure, point 1). Une série de 5 par cas, sur la machine de mesure ; plus le temps de démarrage de l'exemple dans les deux modes. **Règle, la seule** (accordée en place à W-M4 du §15.10 et à `BLD-F11` du §2, point 9) : DEC-130. `dynamic` devient le défaut de `dev.build.linking` (ce que `project.create` écrit dans les options par défaut d'un jeu neuf) s'il gagne au-delà du bruit sur les deux cas incrémentaux sans ralentir le démarrage au-delà du bruit ; sinon il reste un choix permis, documenté, jamais retiré. Publié au rapport ; Linux et Windows sont conçus sans être mesurés.
4. **Jamais dans un jeu livré, et un comportement identique** (repris après la conformité, point 9, puis après la seconde, point 10 (a)). **Trois filets, du plus tôt au plus tard** : (a) **par construction, dans le manifeste** : `dev-dynamic` implique `t3dd-development`, et les deux sorties d'un jeu livré, « test » et « production », ne l'activent jamais (`core.md` §3.2 : « test » n'active que `t3dd-test`, « production » aucune des deux) ; une sortie livrée ne peut donc pas prendre `dev-dynamic` sans devenir une sortie de développement, que les filets (b) et (c) refusent déjà ; `project.module.check` (outil `t3dd`, avant tout build) refuse un manifeste de jeu dont une option active `t3dd_dev_dylib` sans impliquer `t3dd-development`, et le message nomme `dev.build.linking`. **Le compilateur ne refuse plus rien selon le profil** : la première forme, un `compile_error!` dans `t3dd_dev_dylib` sans assertions de débogage, faisait échouer `cargo build --workspace --release` (l'étape `release` de `tools/check.sh`, une étape par défaut, puisque la crate est membre par défaut du workspace) et interdisait un build de développement optimisé, que rien ne demande d'interdire ; **ce qui reste du profil** : aucun build d'une crate du dépôt n'active `game-link`, donc `cargo build --workspace --release` construit une bibliothèque vide (essai `workspace_release_builds_with_dev_dylib_present`, qui joue `tools/check.sh release` la crate présente) ; (b) **dans l'outil qui prépare un jeu livré** : la marque de construction du programme dit les options avec lesquelles il a été construit (`core.md` §3.6), dont `dev-dynamic` : elle y entre **de droit**, puisque la marque nomme les options du jeu « qui changent son graphe », c'est-à-dire celles qui activent une dépendance ou une option d'une dépendance (`crates/t3dd_project/src/generate.rs`, fonction qui choisit ces options : une entrée `dep:` ou `crate/option` suffit), et `dev-dynamic` active `dep:t3dd_dev_dylib` (essai `build_mark_names_dev_dynamic` : `p1-simulation` construit avec l'option, sa marque la nomme et son graphe diffère ; sans, ni l'un ni l'autre) ; `project.module.check_presence` (outil `t3dd`, `core.md` ; la preuve d'une sortie « test » ou « production », `commandes.md` §3.2.3) refuse un programme dont la marque nomme cette option, ou dont le graphe résolu contient `t3dd_dev_dylib` ; ce contrôle tourne dans le dépôt d'un jeu, hors de celui du moteur, là où le jeu se prépare ; (c) **dans la CI de ce dépôt** : l'étape `module-presence` (`core.md`, lot `core-LT6`) le joue sur `p1-simulation` construit dans les deux sorties. `dev.crate_graph.check` refuse une crate du moteur qui dépendrait de `t3dd_dev_dylib` (seul un jeu la lie) et une double copie (point 2 (c)). **L'étape `dynamic-link`** construit et teste `p1-simulation` avec `dev-dynamic` : les mêmes essais passent dans les deux modes. Elle ne tourne que **nommée** (`on_demand_steps` de `tools/check.sh`) : un build complet de plus à chaque contrôle local coûterait du disque et du temps (DEC-131) ; elle tourne en CI à chaque porte, sur les trois systèmes, et au contrôle complet d'avant fusion de tout lot qui touche la façade, une crate qu'elle réexporte ou `t3dd_dev_dylib`, où l'agent qui conduit la nomme. **Les autres étapes ne l'allument jamais** : l'option `dynamic-linking` de `t3dd_engine` est déclarée liée à l'étape `dynamic-link` dans le manifeste de la façade (une clé de `[package.metadata.t3dd]`, à côté des options propres à une plateforme de DEC-117), si bien que `dev.features.list` la met à part, avec `t3dd_dev_dylib/game-link` et `dev-dynamic`, qui l'activent (la règle « et celles qui activent une telle option » existe, `xtask/src/features.rs` ; qu'elle suive une chaîne de deux options est `[à vérifier au départ du lot]`, sinon les trois options sont déclarées liées, chacune dans son manifeste) : `clippy-all-features`, `test-all-features` et `doc` restent statiques, et les essais « zéro allocation » y gardent leur allocateur qui compte. **La charge de C-1** (`cargo build` des membres par défaut, `crates/*`) gagne une bibliothèque partagée vide, sans dépendance : construite au froid, jamais refaite par les charges incrémentale et « sans changement ». Le lot rejoue une série de C-1 « moteur » au froid et en incrémental avant et après l'ajout de la crate, et publie l'écart ; un écart au-delà du bruit (DEC-130) est un défaut de performance, corrigé avant la fusion (DEC-080) en retirant la crate des membres par défaut (la liste `default-members` écrite crate par crate, les crates de `tools/crates.tsv` moins celle-ci).
5. **Le cache de build partagé : la décision « avant P2 » n'est pas prise.** Elle est écrite au §15.11 (la mesure `fresh-tree`, la règle de décision, le protocole « rapport de P1 »). La mesure n'a pas été jouée, et P2 a commencé. **Ce n'est pas une question pour le mainteneur** : la règle écrite tranche par la mesure. Seule l'installation de `sccache` sur sa machine lui serait demandée, si cette option gagne. **Lot de mesure `mesure-cache-build`** (agent de mesures, avec les séries existantes de `dev.build_time.run_series`) : les trois `seed` sur les trois charges du §15.11, puis la règle. **Avant la porte de P2**, écrit au rapport de P2. **La promesse « avant P2 » est manquée** : l'agent qui conduit l'écrit comme telle dans `docs/plan/ETAT.md` (une promesse non tenue, datée, avec sa nouvelle échéance), pas comme un simple déplacement d'échéance (point 9).
6. **« Modifier une crate recompile toutes celles qui en dépendent » : ce qui est visé** (EX-6 ; le §2 le disait tenu « en partie », sans lot). Cargo relance le compilateur sur toutes les crates qui dépendent d'une crate modifiée, quelle que soit la nature du changement ; l'incrémental de `rustc` borne alors le travail refait. **Ce qui est visé** : un changement **privé** (le corps d'une fonction non publique) dans une crate du socle ne coûte à ses dépendants que la relance de leur compilation, presque sans travail refait ; un changement de l'API publique les recompile pour de bon. **Ce que la spec demande n'est pas tenu en entier, et c'est un écart déclaré, accepté par le mainteneur** (repris après la conformité, M14, point 9, puis après la seconde, N10, point 10 (c)). **Ce que dit EX-6, lu dans la spec** : « la modification d'un module **feuille** ne recompile que ce module et ceux qui en dépendent par l'API publique ». La spec emploie « module feuille » dans sa table des coûts (§10), en face de « un en-tête du socle » : un module loin du socle, dont peu ou pas d'autres dépendent. EX-6 lui donne lui-même des dépendants (« ceux qui en dépendent par l'API publique ») : « feuille » n'y veut donc pas dire « sans dépendant » — l'exigence serait vide, et Cargo la tiendrait d'office. **La lecture retenue est la plus exigeante** : tout module hors du socle, dépendants compris ; le §2 qui lisait « feuille » comme « sans dépendant » est corrigé par ce point. **Ce que fait Cargo** : il relance le compilateur sur **tous** les dépendants d'une crate modifiée, y compris ceux qui n'en dépendent que par une partie privée ; l'incrémental de `rustc` borne le travail refait. **Ce qui n'est pas promis, et pourquoi** : la fonction `public-dependency` de Cargo (instable, https://doc.rust-lang.org/nightly/cargo/reference/unstable.html, lue le 2026-11-30) et l'objectif du projet Rust de la stabiliser (https://goals.rust-lang.org/2026/pub-priv.html, lu le 2026-11-30) servent à déclarer les dépendances dont les types sont montrés dans l'API, et à avertir quand une dépendance privée y paraît (RFC 3516, https://rust-lang.github.io/rfcs/3516-public-private-dependencies.html, résumé lu le 2026-11-30) ; **la page de l'objectif ne dit rien de la recompilation des dépendants** (son seul effet sur un build est un `cargo doc` plus court). Un autre objectif du projet Rust, « relink, don't rebuild » (https://goals.rust-lang.org/2025h2/relink-dont-rebuild.html, lu le 2026-11-30), vise exactement ce qu'EX-6 demande (« seuls les changements de l'interface publique d'une crate devraient faire recompiler les crates en aval »), mais il est à l'état « proposé », sans rien de stable ni de daté. **Aucun gain futur qui dépende de Rust n'est donc écrit comme acquis.** **Écart** : « un dépendant par une partie privée est relancé, presque sans travail refait » au lieu de « n'est pas recompilé » ; daté du 2026-11-30 ; **accepté par le mainteneur (DEC-271, questionnaire du 2026-11-30 : « Suivre les bonnes pratiques »)** : il reste écrit et daté ici, il est mesuré et son chiffre publié par le lot ci-dessous, rien n'est réorganisé (ni crate coupée en deux, ni outil de compilation à nous), et la spec n'est pas assouplie. **Pour itérer vite**, le moteur compte sur ce que font les projets Rust : des crates petites (Q-1), la liaison dynamique en développement (points 1 à 4), et le rechargement à chaud de DEC-203 — les données se rechargent partout (P4), le code se recharge sur le poste de développement par correctif binaire, la bibliothèque dynamique en secours (P7), et rien de cela n'est dans le jeu livré ; ce design n'en conçoit rien. **Le lot `outils-recompilation-dependants`** : **fichiers** `xtask/src/build_time/fixture.rs` et `xtask/src/build_time/probe.rs` (les seules lignes du cas neuf « corps privé changé » : modifier le corps d'une fonction privée de la crate nommée, dépendants permis, et lire le temps de chaque dépendant dans `cargo build --timings`), `xtask/src/commands/build_time.rs` (la seule valeur neuve de l'argument du cas), `bench/temps-de-build/README.md` (le cas et sa commande), la page `docs/manual/workspace-tools.md` (le cas, en anglais). **Dépendances** : un seul lot d'outillage à la fois sur `xtask/**` et `tools/check.sh` (comme `core-LT`) : il attend la fusion des lots ouverts sur ces fichiers, et ne part pas en même temps qu'`outils-dependances-publiques` ni que `build-liaison-dynamique`. **Critère de fin** : `tools/check.sh` passe ; la série « corps privé changé » sur `t3dd_base` et `t3dd_ecs` est jouée sur la machine de mesure et publiée (temps par dépendant, comparé au build complet de ce dépendant), et le rapport propose au mainteneur un seuil du « presque sans travail refait » (DEC-111). **Essais** : `private_body_change_case_edits_only_a_private_body` (le cas ne touche aucune signature publique, sur une crate d'essai), `private_body_change_reports_each_dependent` (chaque dépendant a son temps, lu dans `--timings`). **La série se rejoue à chaque montée de la chaîne épinglée** (le lot qui la monte la nomme dans son critère de fin) : si Cargo ou `rustc` cessent un jour de relancer un dépendant par une partie privée, le chiffre le montrera, et l'écart se fermera sur cette mesure, pas sur une annonce.
7. **Les dépendances publiques et privées : le contrôle vérifie les deux sens** (EX-2 ; **précise** la règle `public-deps` du §15.2). Aujourd'hui, `check_public_deps` (`xtask/src/crate_graph/modules.rs`) ne refuse qu'une dépendance déclarée publique qui n'est pas une dépendance. L'autre sens n'est pas vérifié, et la liste de `t3dd_ecs` est déjà fausse sans que le contrôle échoue. **Le contrôle doit refuser** : (a) `public-dep-undeclared` : l'API publique d'une crate (signature publique, champ public, réexport, borne de trait) nomme un élément d'une dépendance qui n'est pas dans sa liste `public-deps` ; (b) `public-dep-unused` : une dépendance de la liste que l'API publique ne nomme pas. **Comment** : par le contrôle du compilateur, s'il est stable dans la chaîne épinglée `[à vérifier au départ du lot : la clé « public » des dépendances de Cargo et le lint des dépendances privées exportées ; le 2026-11-30, la fonction `public-dependency` de Cargo est encore instable, mêmes sources qu'au point 6]` ; sinon par une lecture `syn` des signatures publiques, la même que `dev.math_api.check`, avec la même limite écrite (un alias de type local est suivi dans son fichier, pas au-delà). **Le lot `outils-dependances-publiques`** : `xtask/src/crate_graph/modules.rs` (les seules lignes de `check_public_deps`), `xtask/src/crate_graph/public_api.rs` (neuf), ses cas au corpus du §15.2, la page du manuel des outils, et, par exception, les seules lignes `public-deps` des `Cargo.toml` des crates que le contrôle trouve fausses (`t3dd_ecs` d'abord). **Dépendances** (ajoutées après la conformité, point 9) : un seul lot d'outillage à la fois sur `xtask/**` et `tools/check.sh` : il attend la fusion des lots ouverts sur ces fichiers et ne part pas en même temps qu'`outils-recompilation-dependants` ni que `build-liaison-dynamique` ; une ligne `public-deps` d'un `Cargo.toml` tenue par un lot ouvert attend la fusion de ce lot. Critère de fin : `tools/check.sh` passe sur tout le workspace, listes corrigées ; un cas fautif de chaque sens échoue. **Essais** : `public_dep_undeclared_is_refused` (une signature publique nomme un type d'une dépendance absente de la liste), `public_dep_unused_is_refused` (une dépendance de la liste que l'API publique ne nomme pas), `public_dep_through_reexport_is_seen`, `public_dep_through_trait_bound_is_seen`, `local_type_alias_is_followed_in_its_file`, et `workspace_public_deps_are_exact` (sur le vrai workspace).
8. **Le lot `build-liaison-dynamique`** (points 1 à 4 ; repris après la seconde conformité, point 10). **Fichiers** : `crates/t3dd_dev_dylib/**` (neuf ; son manifeste porte `design = "docs/design/workspace.md"`, l'option `game-link` et, derrière elle seule, la dépendance facultative à la façade) ; son entrée de `tools/crates.tsv` et la carte régénérée, dans le commit qui crée la crate (DEC-226) ; le `Cargo.toml` du workspace n'est pas touché (le motif `crates/*` prend la crate), sauf la ligne `default-members` si le repli de C-1 joue (point 4) ; dans `crates/t3dd_engine/` : `Cargo.toml` (les seules lignes de l'option `dynamic-linking` et de sa clé « liée à l'étape `dynamic-link` ») et `src/settings/build.rs` (les seules lignes du réglage de build `dev.build.linking`, lu sur cette option) ; dans `examples/p1-simulation` : les lignes de l'option `dev-dynamic` et de la dépendance facultative de son `Cargo.toml`, et la ligne `use` ; dans `xtask/` : `src/crate_graph/dependencies.rs` (les seules lignes qui refusent la bibliothèque dans le graphe d'une crate du moteur, et une double copie) et `src/features.rs` avec `src/crate_graph/platform_features.rs` (les seules lignes qui mettent à part une option liée à une étape, comme une option propre à une plateforme) ; l'étape `dynamic-link` de `tools/check.sh` (dans `on_demand_steps`) et sa ligne dans `.github/workflows/ci.yml` ; dans `crates/t3dd_project/` : les seules lignes de `project.module.check_presence` qui refusent la marque et le graphe, de `project.module.check` qui refusent une option activant `t3dd_dev_dylib` sans `t3dd-development`, et, **seulement si l'issue (ii) du point 2 (g) joue**, la ligne d'allocateur de la liste générée (`src/generate.rs`) ; la page du manuel des outils (`docs/manual/workspace-tools.md`, une section « Dynamic linking in development » : poser l'option à la main d'ici `project.build_setting.set`, ce qu'elle change, ce qu'elle ne fait jamais). **Le fichier `xtask/src/build_settings.rs` n'en est plus** : c'est `dev.build_settings.check`, qui ne construit rien (point 10 (b)). **Dépendances** : `core-L7b` (la façade complète, et `examples/p1-simulation`, qu'il crée) ; `core-LT6` (l'étape `module-presence`, qui joue le refus en CI) et `core-L8` (`t3dd_project` : `check_presence`, `check`, la liste générée) fusionnés ; la fusion des lots ouverts sur `tools/check.sh`, `xtask/**` et `.github/workflows/ci.yml` (un seul lot d'outillage à la fois, comme `core-LT` ; jamais en même temps qu'`outils-recompilation-dependants` ni qu'`outils-dependances-publiques`, avec qui il partage la page du manuel des outils, tenue par un seul lot à la fois). **Critère de fin** : `tools/check.sh dynamic-link` passe, et `tools/check.sh` aussi (étape `release` comprise, la crate présente), sur les trois systèmes de la CI — ou, si la borne de Windows est atteinte malgré la coupe en deux (point 2 (e)), sur macOS et Linux, avec l'écart daté de Windows et le nombre de symboles mesuré ; l'issue du point 2 (g) établie et écrite ((i), (ii), ou l'écart daté de (iii) avec la liste de ce qui change dans `memory.*`) ; un programme « production » ou « test » qui lie la bibliothèque est refusé par `project.module.check_presence`, et un manifeste dont une option l'active sans `t3dd-development` par `project.module.check` ; la série de C-1 « moteur » avant et après est publiée (point 4) ; la mesure du point 3 est publiée, et le défaut de `dev.build.linking` est posé par sa règle. **Essais** : `dynamic_and_static_give_same_results` (l'étape elle-même), `shipped_game_refuses_dev_dylib` (la marque lue par `check_presence`), `build_mark_names_dev_dynamic` (point 4 (b)), `dev_dynamic_must_imply_development` (`project.module.check`), `workspace_release_builds_with_dev_dylib_present` (`tools/check.sh release`, la crate présente), `engine_crate_never_depends_on_dev_dylib`, `no_crate_linked_twice`, `linking_setting_reads_the_build` (`setting.get dev.build.linking` rend `static` sans l'option, `dynamic` avec ; l'écrire rend `setting.build_time`), `dynamic_linking_options_kept_out_of_the_feature_list` (`dev.features.list` ne rend ni `dev-dynamic`, ni `game-link`, ni `dynamic-linking`), `dynamic_mode_uses_the_engine_allocator` (`[à vérifier]` du point 2 (g) : laquelle des trois issues). `release_build_refuses_dev_dylib` et `linking_setting_sets_the_feature` de la première forme tombent avec le filet de compilation et la lecture par un outil qu'elles éprouvaient (point 10 (a) et (b)).
9. **Ce que la conformité du 2026-11-30 a trouvé** (commit `aae3663e`, avec `commandes.md` 43 points 60 à 65, `scene.md` 20 et 21, l'amendement 30 ; pour cet amendement M12 à M15 et les mineurs 10 à 13 ; tout est confirmé par l'architecte ; repris en place le même jour). (a) **M12, juste** : W-M4 (« dans le bruit, coupée ») et `BLD-F11` (« un seul modèle de liaison, statique ») contredisaient le point 3. **Changé** : une seule règle, celle du point 3 ; W-M4 (§15.10) et `BLD-F11` (§2) accordés en place. (b) **M13, juste** : `module-presence` et `game-release` n'existent pas encore dans `tools/check.sh` (`core-LT6`), et un contrôle de la CI de ce dépôt ne couvre pas un jeu hors du dépôt. **Changé** : trois filets (point 4) : à la compilation, dans `project.module.check_presence` de l'outil `t3dd` là où un jeu se prépare, et en CI ; dépendances `core-LT6` et `core-L8` (point 8). (c) **M14, juste** : EX-6 n'est pas tenu en entier et ne l'était pas déclaré. **Changé** : écart daté (point 6), question au mainteneur (ci-dessous) ; les deux lots d'outillage complétés (fichiers, dépendances, critère de fin, essais : points 6 et 7). (d) **M15, juste** : l'allocateur global dans une bibliothèque partagée, et la borne de symboles de Windows sans repli. **Changé** : point 2 (e) et (g), chacun `[à vérifier]` avec un repli et un écart daté ; critère de fin du point 8. (e) **Mineur 10, juste** : point 2 (c) et (d), sources citées, `[à vérifier]`. (f) **Mineur 11, juste** : la ligne du réglage complète, et comment il pose l'option (point 1). (g) **Mineur 12, juste** : `dynamic-link` ne tourne que nommée, `.github/workflows/ci.yml` est dans les fichiers (points 4 et 8). (h) **Mineur 13, juste** : la promesse « avant P2 » est dite manquée (point 5). **Écarté** : rien. **La question pour le mainteneur (EX-6)** a été posée le 2026-11-30, sous une seconde forme (la première, écrite ici, promettait aux options 1 et 3 un gain que rien n'établit : point 10 (c)) ; **sa réponse est DEC-271** : « Suivre les bonnes pratiques » (l'écart accepté, écrit et daté, mesuré et publié ; l'itération rapide par les petits modules, la liaison dynamique en développement et le rechargement à chaud de DEC-203) ; écartés par lui : couper les gros modules en deux, notre propre outil de compilation, assouplir la spec. Le point 6 l'écrit.
10. **Ce que la seconde conformité du 2026-11-30 a trouvé** (commit `dbe66d76`, avec `commandes.md` 43 points 60 à 66, `scene.md` 20 et 21, `frame.md` 23, `gpu.md` 12 et l'amendement 30 ; non conforme dans l'ensemble, 0 bloquant, 10 majeurs, 15 mineurs ; pour cet amendement N8, N9, N10 et les mineurs 13, 14 et une part du 10 ; tout est confirmé par l'architecte, sur le texte, sur `tools/check.sh`, le `Cargo.toml` du workspace et `crates/t3dd_project` ; repris en place le même jour). (a) **N8, juste** : le `compile_error!` sans assertions de débogage faisait échouer `cargo build --workspace --release` (`tools/check.sh`, étape `release`), la crate étant membre par défaut ; et un `cargo build` simple, la charge « moteur » de C-1, aurait lié tout le moteur en bibliothèque partagée. **Changé** (points 1, 4 et 8) : tout le contenu de `t3dd_dev_dylib` est derrière son option `game-link`, qu'aucun build du dépôt n'active : la crate est vide dans un build du workspace ; le filet de compilation est remplacé par un filet **par construction** (`dev-dynamic` implique `t3dd-development`, que les sorties livrées n'activent jamais ; refusé avant tout build par `project.module.check`) ; les options de la liaison dynamique sont mises à part de `dev.features.list` ; la charge de C-1 gagne une bibliothèque vide, mesurée avant et après, retirée des membres par défaut si l'écart dépasse le bruit ; essai `workspace_release_builds_with_dev_dylib_present`. **Ce que cela change à la promesse** : « jamais dans un jeu livré » reste entier (trois filets) ; « seulement le profil `dev` » devient « seulement la sortie de développement, quel que soit le profil » : un build de développement optimisé peut lier en dynamique, et rien dans la spec ne l'interdit (EX-5 : « dynamique en développement, statique pour la livraison »). Comment fait un autre moteur écrit en Rust : Bevy n'interdit pas un build optimisé lié en dynamique ; il conseille de ne pas mettre son option de liaison dynamique parmi les options par défaut, parce qu'une option de Cargo s'éteint mal, et de garder la ligne `use` sous les assertions de débogage, pour ne pas livrer la bibliothèque par mégarde (documentation de `bevy_dylib`, https://docs.rs/crate/bevy_dylib/latest, lue le 2026-11-30). Ici la livraison passe par les sorties « test » et « production », construites sans `t3dd-development` (`core.md` §3.2), donc sans les options par défaut qui la portent (la lecture demandée à `core.md`, point 1) ; et même sans cette lecture, `dev-dynamic` implique `t3dd-development`, qu'une sortie livrée n'a jamais : le risque de livrer la bibliothèque est fermé par la sortie, pas par le profil, et `setting.get dev.build.linking` dit toujours la liaison réelle. (b) **N9, juste** : aucune commande de `t3dd` ne construit un jeu, et `xtask/src/build_settings.rs` est `dev.build_settings.check`, qui ne construit rien : le réglage n'agissait sur aucun build de tous les jours. **Changé** (point 1) : un développeur construit et lance son jeu par `cargo run` dans son dossier ; `dev.build.linking` est un réglage de build à choix (`reglages.md` §3.13), donc l'option `dev-dynamic` posée dans les options par défaut du manifeste du jeu, au même endroit que `t3dd-development` : Cargo le lit à chaque build, par tous les chemins ; il s'écrit par `project.build_setting.set` (`reglages.md` §9) ou à la main, et se relit par `setting.get` sur la constante de l'option `dynamic-linking` de la façade. **Demandé ailleurs** (liste rendue à l'agent qui conduit) : à `core.md` §3.2, dire où un build de développement active `t3dd-development` ; à `reglages.md`, nommer le lot qui écrit `project.build_setting.set`. (c) **N10, juste** : la question d'EX-6 promettait aux options 1 et 3 un gain que rien n'établit (la fonction `public-dependency` sert un avertissement sur les dépendances privées montrées dans l'API, pas la recompilation : vérifié, sources au point 6), et « feuille » n'était pas lue. **Changé** : la question a été reposée au mainteneur par l'agent qui conduit, qui a répondu (DEC-271) ; le point 6 écrit sa réponse, l'écart accepté, daté et mesuré, sans aucun gain futur de Rust écrit comme acquis (l'objectif « relink, don't rebuild » du projet Rust est cité comme un travail proposé, pas comme une promesse), la série rejouée à chaque montée de la chaîne ; « feuille » est lue dans la spec (point 6, et la ligne d'EX-6 du §2 accordée en place) ; le lien avec DEC-203 tient en une phrase, rien de P7 n'est conçu ici. L'option de coupe que proposait la conformité (une crate d'interface et une d'implémentation) est celle que le mainteneur a écartée (« couper les gros modules en deux ») ; elle n'est pas écrite. (d) **Mineur 13, juste** : le repli « allocateur du système » changeait ce que rend `memory.*` sans que l'écart d'EX-5 le dise. **Changé** (point 2 (g)) : trois issues dans l'ordre, la deuxième (la bibliothèque installe l'allocateur du moteur, avec le même choix) gardant `memory.*` identique ; la troisième nomme ce qui change à l'écart ; source trouvée : « l'allocateur global est fixé quand on lie une `dylib` », d'un contributeur du compilateur, qui rend l'issue (i) peu probable. (e) **Mineur 14, juste** : rien ne disait que `dev-dynamic` entre dans la marque de construction. **Vérifié sur le code** : la marque nomme les options du jeu qui activent une dépendance (`crates/t3dd_project/src/generate.rs`, la fonction qui les choisit) ; `dev-dynamic` active `dep:t3dd_dev_dylib`, elle y entre donc de droit ; écrit au point 4 (b), essai `build_mark_names_dev_dynamic`. (f) **Mineur 10, pour ces lots** : les lignes de `build-liaison-dynamique`, `outils-recompilation-dependants`, `outils-dependances-publiques` et `mesure-cache-build` à écrire dans `docs/plan/P1-lots.md` sont rendues à l'agent qui conduit ; la page `docs/manual/workspace-tools.md`, tenue par les trois lots d'outillage, l'est par un seul à la fois, ce qui suit déjà de leur mise en série (point 8). (g) **Écarté** : rien.


### Amendement 33 (2026-12-06 ; écrit par l'architecte d'après l'audit OpenCode du 2026-12-05 ; validé par : DEC-233, par l'agent qui conduit, le 2026-12-06, après trois lectures de conformité (`.claude/worktrees/comptes-rendus/conformite/audit-amendements-groupe-1-conformite-2026-12-06.md`, `…-groupe-1-conformite-2-…`, `…-groupe-2-conformite-…`, `audit-amendements-conformite-3-2026-12-06.md`), tout versé, la dernière reprise relue par lui (DEC-243))

Le dernier amendement de ce design sur `develop` (`940b963e6`) est le 32 : ce brouillon garde le numéro 33. Points 1 à 8 avec `core.md` amendement 36 ; points 9 à 13 avec `commandes.md` amendement 50, `ordonnanceur.md` amendement 40 et `reglages.md` amendement 29 point 2 (numérotés 48, 38 et 29 dans leurs brouillons). **Relu le 2026-12-06** dans `develop` à `940b963e6` : les crates de macros n'ont pas changé depuis l'audit (aucun point réglé) ; `xtask/src/crate_graph/{games.rs, mod.rs}` ont été touchés par `lot/P1-outillage-bancs-communs` (`f7ede25c8`), sans rien changer à ce que les points 9 à 13 lisent (`Dependency::kind`, `features`, `rename`, `Package::features`, `manifest.rs` ; `find_cycles`, `layers.rs:195`). **Repris le 2026-12-06 après la conformité du groupe 1** (`.claude/worktrees/comptes-rendus/conformite/audit-amendements-groupe-1-conformite-2026-12-06.md`, G1, G2, M1, M2, M3, M5, m5) : la règle des deux barrières au point 12, l'ordre du lot des macros, le contrôle des jeux qui refuse `t3dd_macro_support`, `bench/shared` et `t3dd_controls` au lot d'outillage. Les écarts de la première conformité (`.claude/worktrees/comptes-rendus/conformite/audit-amendements-core-workspace-conformite-2026-12-05.md`, M4 et m7 ; les points 9 à 13, qu'elle n'avait pas relus en profondeur, relus ici) sont versés.

L'audit du code du 2026-12-05 (`.claude/worktrees/comptes-rendus/audit-code-2026-12-05/`, `moteur-commandes.md` D5, `moteur-reglages.md`, synthèse §3.5) trouve environ 120 lignes écrites deux à quatre fois dans les crates de macros procédurales du moteur, et, pour une même faute de l'auteur d'un attribut, des messages différents d'une macro à l'autre. Une crate `proc-macro` ne peut exporter que des macros : partager ces aides demande une crate ordinaire. **Décision : une crate de support, neuve.** Ce design la porte parce qu'elle est un outil de l'espace de travail, qu'aucun système du moteur ne possède, et qu'elle n'entre jamais dans un jeu livré. **Aucune promesse retirée (DEC-264)** : chaque attribut accepté aujourd'hui l'est encore, chaque attribut refusé l'est encore ; seuls trois textes de refus deviennent un seul. Le statut et le bloc « Validation » ne changent pas.

1. **Le constat, vérifié dans le code** (`develop` à `996af51d2`). (a) `set_once` est écrite trois fois au corps identique (`crates/t3dd_command_macros/src/attrs.rs:212`, `crates/t3dd_reflect_macros/src/attrs.rs:184`, `crates/t3dd_settings_macros/src/attrs.rs:229`) ; `pass_over` deux fois (`t3dd_command_macros/src/attrs.rs:634`, `t3dd_settings_macros/src/attrs.rs:703`) ; la recherche d'un mot dans une liste deux fois, sous deux noms (`word_named`, `t3dd_command_macros/src/attrs.rs:204` ; `find_word`, `t3dd_settings_macros/src/attrs.rs:238`), avec le même type `Words<T>` écrit deux fois (`:12`, `:20`) ; les drapeaux trois fois (`set_flag` de `t3dd_command_macros`, `:221`, et de `t3dd_reflect_macros`, `:193` ; `flag` et `flag_at` de `t3dd_ecs_macros/src/names.rs:69`, `:79`) ; la lecture des commentaires `///` deux fois (`doc_of`, `t3dd_reflect_macros/src/attrs.rs:203` ; `doc_line`, `t3dd_command_macros/src/attrs.rs:595`). (b) **Trois réponses à la même faute**, un drapeau écrit avec une valeur (`#[…(admin = true)]`) : `t3dd_ecs_macros` dit « `` `key` takes no value: write `key` alone `` » (`names.rs:56`) ; `t3dd_command_macros` dit « this key is a flag: written alone, without a value » (`attrs.rs:223`) ; `t3dd_reflect_macros` ne le regarde pas (`set_flag` ne lit que le drapeau) et laisse `syn` refuser la suite par un message qui ne nomme pas la clé. Le refus d'une clé donnée deux fois, lui, a déjà le même texte partout (« this key is given twice »).
2. **La crate.** **Nom** : `t3dd_macro_support`. **Couche** : 1, celle des quatre crates qui la prennent (`t3dd_ecs_macros`, `t3dd_reflect_macros`, `t3dd_command_macros`, `t3dd_settings_macros`) ; elle ne dépend d'aucune crate du moteur, si bien qu'aucune couche ne la contraint plus bas. **Sorte** : bibliothèque ordinaire (`lib`), jamais `proc-macro`. **Dépendances** : `syn`, `quote`, `proc-macro2`, déjà dans l'arbre et déjà prises par les quatre crates, mêmes versions et options (`[workspace.dependencies]`) ; **aucun paquet neuf**, aucune licence neuve. **Place dans le graphe** : `syn` → `t3dd_macro_support` → les quatre crates de macros ; aucune crate du moteur n'en dépend, ni d'exécution ni d'essai ; une crate de macros n'est construite que pour la machine qui compile, si bien que **la crate n'entre jamais dans un jeu livré** (seules les quatre crates de macros la prennent) ; **le contrôle des jeux le tient** (m5 de la conformité du groupe 1) : `dev.crate_graph.check` (`xtask/src/crate_graph/games.rs`) refuse qu'une crate d'un jeu atteigne `t3dd_macro_support` par une dépendance qui ne passe pas par une crate de macros (`proc-macro`), dont la compilation tourne sur la machine qui construit et n'entre jamais dans le programme ; refus `Violation::MacroSupportInGame { game, path }`, qui nomme le chemin ; essais : `macro_support_reached_by_a_game_is_refused` (une crate d'essai d'un jeu qui la prend en dépendance normale ; faute : le refus non lu → accepté, vu rouge) et `macro_support_behind_a_macro_crate_is_accepted` (faute : tout chemin refusé → les quatre crates de macros refusées) ; codé par le lot `P1-audit-macros`, qui gagne `xtask/src/crate_graph/{games.rs, violation.rs}` (ces lignes) et attend donc aussi que `P1-outillage-test-support`, seul autre lot sur `xtask/**`, ait fusionné. **Ligne de `tools/crates.tsv`** : `t3dd_macro_support	P1	1	docs/design/workspace.md	lib	Shared parsing helpers of the procedural macro crates: keys set once, flags, word lists, doc comments, one message per fault.` ; la carte régénérée (`dev.crate_map.generate`), dans le commit qui crée la crate (DEC-226) ; manifeste : `[package.metadata.t3dd]` (`chantier = "P1"`, `couche = 1`, `design = "docs/design/workspace.md"`), sans `web-target` (la crate ne compile que sur la machine qui construit).
3. **Ce qu'elle porte** (esquisses, chacune écrite une fois) : `pub type Words<T> = &'static [(&'static str, T)]` ; `pub fn word_named<T: Copy>(words: Words<T>, text: &str) -> Option<T>` ; `pub fn set_once<T>(slot: &mut Option<T>, value: T, meta: &ParseNestedMeta) -> syn::Result<()>` ; `pub fn flag(slot: &mut bool, meta: &ParseNestedMeta) -> syn::Result<()>` et `pub fn flag_at(slot: &mut Option<Span>, meta: &ParseNestedMeta) -> syn::Result<()>`, qui refusent toutes deux une valeur puis un second passage ; `pub fn pass_over(meta: &ParseNestedMeta) -> syn::Result<()>` ; `pub fn doc_line(attr: &Attribute) -> Option<String>` et `pub fn doc_of(attrs: &[Attribute]) -> String` (les lignes `///` sans l'espace qui suit les barres, jointes par des sauts de ligne). **Un message par faute**, en constantes de la crate : la clé donnée deux fois, « this key is given twice » (inchangé) ; le drapeau écrit avec une valeur, la forme de `t3dd_ecs_macros`, la plus utile parce qu'elle nomme la clé et dit quoi écrire : « `` `key` takes no value: write `key` alone `` ». **Ce qui reste dans chaque crate** : ses clés, ses listes de mots, ses règles ; la crate de support ne connaît aucun attribut. **Génériques dans une API publique entre crates** (`07-conventions-rust.md`, « sauf justification dans le design ») : `word_named` et `set_once` le sont ; justification : la règle sert la recompilation du moteur et du jeu, que cette crate ne touche jamais (elle ne vit que dans la compilation des macros) ; une version par type de valeur triplerait les fonctions pour rien.
4. **Ce que voit une personne** : un drapeau écrit avec une valeur est refusé par les quatre macros avec le même texte, qui nomme la clé ; sous `#[reflect(…)]`, ce refus remplace celui de `syn`. Rien d'autre ne change.
5. **Coût.** À l'exécution : aucun (rien n'entre dans un programme). À la compilation : une crate de quelques centaines de lignes entre `syn` et les quatre crates de macros, qui l'attendent ; **non mesuré, mesuré par le lot** : C-1 « moteur » au froid et en incrémental, avant et après (`cargo xtask call dev.build_time.run_series --args '{"name": "<nom>", "mode": "cold"}'` puis `"mode": "incremental"`, `bench/temps-de-build/README.md` ; m7 de la conformité), la série d'avant prise avant toute ligne de code, publiée au compte rendu ; un écart au-delà du bruit (DEC-130) arrête la fusion et va au mainteneur par questionnaire (DEC-088), chiffres à l'appui : la crate contre les copies (seul lui retire « un seul endroit pour ce qui est commun »).
6. **Essais**, chacun vu rouge sur sa faute posée : `a_key_given_twice_is_refused_once` (dans la crate, sur un `ParseNestedMeta` lu par `syn::parse::Parser` ; faute : `set_once` qui écrase → aucun refus) ; `a_flag_with_a_value_names_its_key` (le texte attendu mot pour mot ; faute : le message de `t3dd_command_macros` → l'essai tombe) ; `doc_lines_keep_their_inner_spaces` (deux lignes `///`, une seule espace retirée en tête de chacune ; faute : `trim` → les retraits perdus) ; `pass_over_skips_a_value_and_a_list` ; dans chaque crate de macros, les essais d'attributs existants (`t3dd_ecs_macros/src/attribute_tests.rs`, `t3dd_command_macros/src/set/tests.rs`…) passent, ceux qui attendaient l'ancien texte du drapeau repris au texte unique, et un essai neuf dans `t3dd_reflect_macros` : `a_reflect_flag_with_a_value_names_its_key` (faute : le drapeau sans la lecture de la valeur → le refus de `syn`).
7. **Écarté.** (a) **Garder les copies** : la règle « chaque besoin commun a une seule crate qui le porte » (`07-conventions-rust.md`, DEC-072) et trois messages pour une faute. (b) **Les mettre dans `t3dd_base`** : le socle ne prend pas `syn`, et sa recompilation touche tout le moteur (Q-D1 de `core.md`). (c) **Un fichier partagé par `include!`** : quatre copies compilées, aucun lieu dans le graphe, un chemin relatif hors de chaque crate que l'outillage ne suit pas. (d) **Une seule crate de macros pour les quatre systèmes** : elle recompilerait toutes les dérivations à chaque changement d'une seule, contre D14.
8. **Le lot `P1-audit-macros`** (lot court neuf, hors de `P1-lots.md` ; il n'est pas lancé par cet amendement). **Fichiers** : `crates/t3dd_macro_support/**` (neuf) ; sa ligne de `tools/crates.tsv` et `docs/architecture/crates.md` régénéré ; dans les quatre crates de macros, leur `Cargo.toml` (la dépendance) et les seules fonctions de la liste du point 1 avec leurs appels : `crates/t3dd_command_macros/src/attrs.rs`, `crates/t3dd_reflect_macros/src/attrs.rs`, `crates/t3dd_settings_macros/src/attrs.rs`, `crates/t3dd_ecs_macros/src/names.rs`, et leurs essais d'attributs (`t3dd_ecs_macros/src/attribute_tests.rs`, `t3dd_command_macros/src/set/tests.rs`, celui de `t3dd_reflect_macros`) ; `xtask/src/crate_graph/{games.rs, violation.rs}` (ces lignes : le refus de `t3dd_macro_support` dans un jeu, point 2 ; m-f) ; `Cargo.lock`. **Ordre** : ligne 14 de le tableau « Ordre des lots de l'audit du 2026-12-05 » de `core.md` amendement 36, le seul texte de l'ordre (après la branche de l'éditeur, `core-L7b`, `P1-outillage-test-support`, `P1-audit-socle` et `P1-audit-ordonnanceur`, qui tiennent avec lui `Cargo.lock`, `xtask/**`, `tools/crates.tsv` et la carte). **Critère de fin** : `tools/check.sh` passe ; la mesure du point 5 publiée ; les essais du point 6 verts, chacun vu rouge.
9. **Seconde partie : l'option `test-support` tenue par le contrôle du graphe des crates** (demandée par `commandes.md` amendement 50 point 1 (c) (iii) et (e), que `ordonnanceur.md` amendement 40 point 1 applique à `t3dd_tasks` et `t3dd_topology` ; vérifiée dans `xtask/src/crate_graph` à `996af51d2`, relue à `940b963e6`). **Le constat** : rien ne refuse aujourd'hui qu'une option d'aides d'essai soit allumée par une dépendance normale ou par une option, ce qui la ferait entrer dans un jeu livré (DEC-101) ; et une dépendance d'essai d'une crate sur elle-même, le contournement de Cargo dont les essais d'intégration de la crate propriétaire ont besoin (rust-lang/cargo#2911), est une arête d'un nœud vers lui-même que `find_cycles` (`xtask/src/crate_graph/layers.rs:195`) rend comme un cycle, au titre de la règle « Toutes les sortes de dépendances sont suivies » de ce §3.3. **Ce que le contrôle lit déjà** : chaque déclaration de dépendance avec sa sorte et les options qu'elle allume (`Dependency::kind`, `features`, `xtask/src/crate_graph/manifest.rs`), et les options de chaque paquet avec ce qu'elles allument (`Package::features`) : aucune lecture neuve de Cargo.
10. **S'ajoute au §3.3**, après « Toutes les sortes de dépendances sont suivies », ce texte : « **Une option `test-support` n'est allumée que par une déclaration de `[dev-dependencies]`** ; elle est refusée quand une déclaration de `[dependencies]` ou une option d'une crate l'allume, et quand elle-même allume une dépendance ou une option (elle s'écrit `test-support = []`). Une dépendance d'essai d'une crate sur elle-même qui n'allume que `test-support` n'est pas un cycle. » **La règle neuve de `dev.crate_graph.check`**, sur les membres de l'espace de travail : (a) une déclaration dont la sorte n'est pas « développement » (normale ou de script de build, quelle que soit sa plateforme) et qui allume `test-support` est refusée (`Violation::TestSupportOutsideTests { from, to }`) ; une déclaration de `[target.'cfg(…)'.dev-dependencies]` est de développement ; (b) une option d'un paquet dont une valeur allume `test-support` d'une dépendance (`dep/test-support` ou `dep?/test-support`) est refusée (`Violation::TestSupportByFeature { package, feature }`) ; (c) une option `test-support` dont la liste n'est pas vide est refusée (`Violation::TestSupportTurnsOn { package, turned_on }`) ; (d) avant la recherche des cycles, l'arête de développement d'une crate vers elle-même dont les options allumées sont exactement `["test-support"]` **et qui n'est pas renommée** (`Dependency::rename` vide : Cargo ignore une dépendance sur soi-même renommée, rust-lang/cargo#9454) est retirée ; toute autre arête d'une crate vers elle-même reste un cycle, renommée comprise ; (e) **une option du paquet lui-même qui allume sa propre option `test-support`** (`default = ["test-support"]`, ou `foo = ["test-support"]` : la valeur nue, sans `dep/`) est refusée (`Violation::TestSupportByFeature { package, feature }`, le même refus que (b)) : elle ferait entrer les aides dans tout build qui prend l'option, `default` dans tout jeu livré (M4 de la conformité : ni (a), ni (b), qui ne visait que `dep/…`, ni (c) ne la voyaient, alors que le texte du §3.3 le promet). **Le risque de Cargo, écrit** : la dépendance d'une crate sur elle-même est tolérée, non documentée ; rust-lang/cargo#9518 (ouvert, `A-edition-next`, lu le 2026-12-06) dit que l'équipe de Cargo veut l'interdire un jour ; ce jour-là, (d) n'a plus d'objet (point 12). Le message de chaque refus nomme la crate, la déclaration ou l'option, et dit la seule forme admise. **Coût** : une passe sur les déclarations et les options déjà lues, dans un contrôle hors du moteur ; rien dans aucun programme.
11. **Essais** (module d'essai de la règle, sur des espaces de travail d'essai, comme les autres règles de l'outil), chacun vu rouge sur sa faute posée : `test_support_turned_on_by_a_normal_dependency_is_refused` (faute : la sorte de la déclaration non lue → accepté) ; `test_support_turned_on_by_a_build_dependency_is_refused` (même faute) ; `test_support_turned_on_by_a_feature_is_refused` (deux formes, `dep/test-support` et `dep?/test-support` ; faute : la forme faible non reconnue → la seconde acceptée) ; `test_support_that_turns_on_anything_is_refused` (`test-support = ["dep:foo"]` ; faute : la liste non lue → acceptée) ; `test_support_from_a_platform_test_dependency_is_accepted` ; `test_support_turned_on_by_its_own_package_is_refused` (deux formes, `default = ["test-support"]` et `foo = ["test-support"]` ; faute : la valeur nue non lue, seule `dep/test-support` reconnue → acceptées) ; `a_renamed_self_test_dependency_is_a_cycle` (faute : le renommage non lu → l'arête retirée, aucun cycle rendu) ; `a_self_test_dependency_on_test_support_is_no_cycle` (faute : l'arête gardée → un cycle d'un nœud rendu) ; `a_self_test_dependency_with_another_feature_is_a_cycle` (faute : toute arête vers soi retirée → aucun cycle rendu) ; et l'essai sur le vrai espace de travail passe avec les options des lots qui les ajoutent.
12. **Ce qui n'est pas écrit ici** : la règle des aides elles-mêmes (le module `src/test_support.rs`, sa condition, le commentaire de l'option) est celle de `commandes.md` amendement 50 point 1 (b) ; la lecture du code sous `cfg(any(test, all(feature = "test-support", debug_assertions)))`, la règle des deux barrières (`docs/regles/07-conventions-rust.md`, « Les aides d'essai partagées entre crates »), et sous `cfg(any(test, feature = "test-support"))` pour ses seules exceptions nommées, par le contrôle des valeurs en dur est écrite par `reglages.md` amendement 29 point 2, codée par le même lot ; la dépendance d'essai d'une crate sur elle-même reste `[à vérifier]` par le premier lot qui l'écrit (`commandes.md` amendement 50 point 1 (b) (4)) ; si Cargo la refuse, la partie (d) de la règle n'a plus d'objet et reste sans effet.
13. **Le lot `P1-outillage-test-support`** (lot court neuf, hors de `P1-lots.md`, pas lancé par cet amendement ; le brouillon le nommait `P1-audit-test-support`, le nom que `commandes.md` donne au lot des options, qui vient après lui : G2 de la conformité de `commandes.md`, un nom par lot) ; son ordre : ligne 3 de le tableau « Ordre des lots de l'audit du 2026-12-05 » de `core.md` amendement 36, le seul texte de l'ordre ; il n'attend rien (`P1-outillage-bancs-communs`, qu'il attendait, est fusionné, `f7ede25c8`), et `P1-audit-test-support` et `P1-audit-macros` l'attendent. Il code aussi `reglages.md` amendement 29 point 2 (`xtask/src/hardcoded/reader.rs`, `xtask/tests/hardcoded/{admitted,refused}.rs`). **Fichiers** : `xtask/src/crate_graph/test_support.rs` (neuf, la règle et ses essais), `xtask/src/crate_graph/mod.rs` (l'appel de la règle), `xtask/src/crate_graph/layers.rs` (les seules lignes qui retirent l'arête de (d) avant `find_cycles`), `xtask/src/crate_graph/violation.rs` (les trois refus et leurs messages), la page du manuel des outils (`docs/manual/workspace-tools.md`, la règle en anglais), et ce §3.3 accordé à la validation ; `reglages.md` amendement 29 point 2 (`xtask/src/hardcoded/reader.rs`, `xtask/tests/hardcoded/{admitted,refused}.rs`) ; et **`bench/shared` passé sous deux barrières** (`bench/shared/src/{lib.rs, profile.rs}`, le commentaire de l'option dans `bench/shared/Cargo.toml` ; M5 de la conformité du groupe 1 : ses aides ne servent que sous `cargo test`, avec les assertions, si bien qu'il n'est pas une exception). **`t3dd_controls`** (M3) : la branche de l'éditeur (`apercu/relecture`) porte déjà l'option à deux barrières ; **celui des deux qui fusionne en second s'aligne sur l'autre** : si l'éditeur fusionne d'abord, l'essai sur le vrai espace de travail (point 11) et l'échantillon des valeurs en dur l'acceptent dans ce lot ; si ce lot fusionne d'abord, la branche de l'éditeur reprend `develop` et passe les deux contrôles avant de fusionner. **Critère de fin** : `tools/check.sh` passe ; les essais du point 11 verts, chacun vu rouge.

### Amendement 34 (2026-12-08 ; validé par : DEC-233, par l'agent qui conduit, le 2026-12-08, après deux tours de relecture complète (le dernier lu par lui, DEC-243) et la conformité du lot (`.claude/worktrees/comptes-rendus/conformite/p1-banc-build-feuille-conformite-2026-12-08.md`, tout versé à `f3f15f7fe`))

Lot court d'outillage `P1-banc-build-feuille`, écart ouvert « mesure C-1 », (b), de `docs/plan/ETAT.md`. Le statut et le bloc « Validation » ne changent pas. **Aucune promesse retirée (DEC-264)** : la mesure incrémentale refuse toujours une crate qui a des dépendants sans `allow_dependents` ; `modified_crate` nomme toujours la crate qu'on veut ; la mesure « socle » (`t3dd_base` avec dépendants) ne change pas ; seul le défaut, quand aucune crate n'est nommée, change.

1. **Le constat, vérifié dans le code** (`develop` à `896605cec`). Le §3.4 dit : « La crate modifiée par défaut est `t3dd_engine`, la façade, en couche 5 : aucune crate du moteur n'en dépend » ; le §9 donne à `--modified-crate` le défaut « `t3dd_engine` : façade dont rien ne dépend » ; la table des charges de l'amendement 1 (§15.10) écrit « incrémental (`t3dd_engine`) » ; l'outil l'avait en dur (`xtask/src/build_time.rs:118`, `DEFAULT_MODIFIED_CRATE`) et `bench/temps-de-build/README.md` la disait « feuille du graphe ». **Ce n'est plus vrai** : `t3dd_editor`, membre par défaut, dépend de `t3dd_engine`. `dev.build_time.run_series` avec `"mode": "incremental"` seul est refusé (statut 2, `NotALeaf`, « `t3dd_engine` is not a leaf crate: t3dd_editor depend(s) on it ») : la commande de C-1 que donne le README ne tourne plus.
2. **Décision : le défaut se lit dans le graphe, à chaque mesure, et n'est écrit nulle part.** Parmi les membres par défaut de l'espace de travail mesuré (ceux qu'un `cargo build` simple nomme ; dans le dépôt, `crates/*`) dont **aucun membre de l'espace de travail** ne dépend, dépendances d'essai mises à part, **et qui ont une bibliothèque ou un exécutable où poser la sonde**, **celui qui dépend, directement ou non, du plus de membres** ; à égalité, le premier par nom. Aucun : refus, statut 2, qui dit de nommer la crate (`modified_crate`) et, au besoin, `allow_dependents`. **Cette règle est plus stricte que celle de la mesure** : la mesure, sans argument de build, ne compte comme dépendants que les membres qu'un `cargo build` simple compile, alors qu'ici un membre hors des défauts qui dépend d'une crate (un exemple, un outil) l'écarte aussi ; c'est la lecture littérale de C-1, et la crate choisie est donc toujours acceptée par la mesure sans `allow_dependents`. **Origine** : C-1 (`05-criteres-chiffres.md` : « Modifier une ligne dans une crate dont aucune autre ne dépend ») ; « la feuille du haut » garde le choix du §3.4, la façade qui coiffe le moteur, sans le nom qui vieillit : un graphe qui change déplace le défaut au lieu de le casser. **Pourquoi calculé plutôt qu'un réglage** (règle 10) : un réglage porterait un nom de crate en défaut, qui vieillirait comme `t3dd_engine` ; le calcul n'a pas de valeur à régler, seulement une règle, et la crate nommée reste réglable par l'argument. **Aujourd'hui** (`896605cec`) : `t3dd_editor`, qui dépend de 27 membres (puis `t3dd_project`, 11 ; `t3dd_utcp`, 9 ; les autres feuilles sont vides).
3. **Ce que cela change pour C-1.** `t3dd_editor` a une bibliothèque et un exécutable : la sonde va dans la bibliothèque (`probe.rs`, la bibliothèque d'abord), et chaque essai relie l'exécutable de l'éditeur. La phrase du §3.4 « Aucune édition de liens dans la charge par défaut : les membres par défaut sont des bibliothèques » n'était déjà plus vraie, indépendamment de ce point : l'exécutable de l'éditeur est un membre par défaut, et un `cargo build` à la racine le relie au froid comme après tout changement qui le touche. **Le chiffre de P0 (0,110 s, `t3dd_engine`, squelette sans lien) ne se compare pas** à la prochaine série « moteur incrémental » : elle est une nouvelle ligne de base. Le résultat nomme la crate modifiée (`parameters.modified_crate`), et la commande qui le rejoue l'écrit en clair : une série reste lisible si le défaut se déplace plus tard.
4. **Où le défaut est lu : par la mesure, dans l'espace de travail qu'elle mesure, lu une fois.** `xtask/src/build_time.rs` : `pub fn default_modified_crate(workspace: &Workspace) -> Result<String>` remplace la constante `DEFAULT_MODIFIED_CRATE` ; `Options::modified_crate` devient `Option<String>` (`None` : la feuille). `xtask/src/build_time/probe.rs` : `Modification::plan` lit la feuille dans l'espace de travail que `Planned::read` a déjà chargé, celui du dossier de lancement (les espaces de travail de `bench/*` sont imbriqués dans le dépôt : c'est bien celui-là que la mesure copie) ; la description de Cargo n'est donc lue qu'une fois par mesure ; `probe_file` est ouverte au module pour le filtre du point 2. `xtask/src/workspace.rs` : `Workspace::dependents_of_every_member` rend les dépendants de chaque membre en lisant les arêtes une seule fois (`dependents_of` les relisait et les retriait pour chaque membre). **La crate est connue avant la série** (`series::run` : `Planned::modified_crate`, lu à la vérification, avant le verrou) : la commande de rejeu de la série et celle du résultat la nomment en clair (`replay_arguments`, `replay_command`, un argument `modified_crate` de plus ; `xtask/src/build_time/result.rs`, `series.rs`). Le plan d'une mesure sans crate nommée (la course à blanc) dit « la feuille du haut du graphe, lue par la mesure », sans lire Cargo. **Avec des arguments pour le build** (`cargo_args`), la feuille d'un `cargo build` simple peut ne pas être construite : sans crate nommée, la commande refuse (statut 2) depuis ses seuls arguments (`MeasureArgs::options`, sans rien lire de Cargo), la course à blanc comme l'appel, avant de prendre la machine et de copier l'arbre, et demande de la nommer (règle 9). **Le rejeu ne nomme que la crate planifiée**, jamais celle des options à sa place : une mesure refusée avant son plan n'en nomme aucune.
5. **Essais**, chacun vu rouge sur sa faute : `build_time::tests::the_default_modified_crate_is_the_leaf_on_top_of_the_graph` (graphe en mémoire : la feuille de plus de membres, le premier par nom à égalité, une dépendance d'essai qui ne compte pas, un membre hors des défauts jamais choisi et qui retire la feuille dont il dépend, une feuille de macros sans cible pour la sonde jamais choisie, le refus quand aucune feuille ; fautes : le classement inversé, le filtre de la sonde retiré) ; `build_time::tests::the_default_modified_crate_of_this_workspace_is_a_leaf` (sur l'espace de travail du dépôt, sans crate nommée : la mesure planifie la feuille calculée, sans `allow_dependents` ; **rouge avec `t3dd_engine`** : `NotALeaf { name: "t3dd_engine", dependents: ["t3dd_editor"] }`) ; `commands::tests::an_incremental_measure_naming_no_crate_leaves_the_leaf_to_the_measure` (les options gardent la crate nommée, et `None` sans crate ; faute : `options` qui perd la crate nommée → l'essai tombe) ; `commands::tests::the_replay_of_a_measure_is_a_call_the_tool_accepts` (repris : la crate planifiée est écrite au rejeu quand les options n'en nomment pas) ; `workspace::tests` (repris : `dependents_of_every_member` rend ce que rend `dependents_of` ; faute : le membre compté parmi ses propres dépendants → l'essai tombe) ; `commands::tests::a_build_given_arguments_names_its_crate_even_in_a_dry_run` (la course à blanc de la mesure et de la série refuse, statut 2, une mesure incrémentale à arguments sans crate ; elle planifie avec une crate nommée ou sans argument ; faute : le refus retiré de `options` → la course à blanc accepte) ; `build_time::probe::tests::reads_the_leaf_when_no_crate_is_named` (sur l'espace d'essai, sans crate nommée, la feuille `app`, la première par nom à égalité ; il garde la lecture dans le plan) ; `build_time::series::tests::the_replay_of_an_incremental_series_names_the_crate_planned` (faute : le repli sur la crate des options → un rejeu qui la nomme sans plan).
6. **Accordé en place** (chaque passage marqué « (amendement 34) ») : §3.4, la puce « La crate modifiée par défaut… » devient « La crate modifiée par défaut est la feuille du haut du graphe, lue par la mesure dans l'espace de travail qu'elle mesure (amendement 34) : parmi les membres par défaut dont aucun membre ne dépend et qui peuvent porter la sonde, celui qui dépend du plus de membres. La mesure refuse une crate nommée qui a des dépendants, sauf `--allow-dependents`. » ; la puce « Aucune édition de liens dans la charge par défaut » est corrigée par le point 3 ; §9, ligne `--modified-crate`, défaut « la feuille du haut du graphe (amendement 34) » ; §15.10, table des charges, « incrémental (la feuille du haut du graphe, amendement 34) ».
7. **Le lot `P1-banc-build-feuille`.** **Fichiers** : `xtask/src/build_time.rs`, `xtask/src/build_time/{probe.rs, result.rs, series.rs, fixture.rs}`, `xtask/src/workspace.rs` (la fonction du point 4 et son essai ; le parcours du graphe découpé pour elle : `next_members`, qui lit et trie les arêtes une fois, `others_reached`, et `reached`, devenue une fonction libre sur ces arêtes, que `dependents_of` et `members_built_by_default` emploient), `xtask/src/commands/build_time.rs`, `xtask/src/commands/tests.rs` (les seuls essais de ces commandes), `bench/temps-de-build/README.md` (la règle, la nouvelle base, son nom distinct `build-time-moteur-feuille-incremental`), `docs/manual/workspace-tools.md`, ce design. **Critère de fin** : `tools/check.sh` passe ; les essais du point 5 verts, chacun vu rouge. Aucun banc lancé par le lot : la série « moteur incrémental », nouvelle base non comparable aux 0,110 s de P0, se joue par le conducteur, machine calme.

### Amendement 35 (2026-12-07 ; écrit par la session de la chasse aux doublons, branche `lot/doublons-4`, tour 7 ; **validé par l'agent qui conduit le 2026-12-08 (DEC-233), après la relecture complète des tours 13 et suivants, la conformité de la branche et `tools/check.sh`** ; amendement de précision : il écrit une fois ce que plusieurs endroits écrivaient chacun ; aucune promesse retirée (DEC-264), aucun réglage nouveau, aucun `unsafe`)

**La classe de service d'un fil lue une fois dans `bench/shared`.** Les bancs `prep-ecs` (`loops`), `prep-frame-attente` (`timed`) et `prep-ordonnanceur` (`probe`) lisaient chacun la classe du fil appelant par `NSThread::qualityOfService` et la nommaient. `bench/shared` (`bench-runner`) gagne `thread_class`, `thread_class_raw` et `class_name` (macOS ; ailleurs, « not read on this system », `CLASS_NOT_READ`), la seule lecture qu'ils appellent ; `bench-runner` prend `objc2` et `objc2-foundation` sous macOS seulement, aux versions du workspace ; `loops` et `timed` perdent leurs propres dépendances `objc2` ; `loops` prend `bench-runner` pour cette lecture seule. La sonde de poids de `prep-ordonnanceur` garde sa propre lecture : elle mesure le poids de cette dépendance elle-même. Dans `prep-scene-formats`, l'affichage standard d'un flottant (`f32`, `f64`) est écrit une fois, générique et privé, pour que l'écriture mesurée ne paie aucun appel par un pointeur.

**FNV-1a et SplitMix64 écrits une fois pour les bancs et l'outillage (tour 8).** `bench-runner` gagne `fnv1a(hash, bytes)` et `FNV_OFFSET_BASIS` (le module `fnv`, vérifié par les vecteurs publiés), rend publics `SPLIT_MIX_STEP` et `SplitMix64::finalise` ; `SplitMix64::labelled` prend `fnv1a`. Les générateurs de `prep-ecs/loops`, `prep-maths/kernels`, `prep-scene-formats/work` et `prep-reglages-formats/work` (et `work-kdl-span`, ses mêmes sources) enveloppent `SplitMix64`, chacun gardant sa façon de mêler la graine et de tirer dans ses bornes : les suites tirées ne changent pas (l'empreinte des tirages de `prep-maths` le vérifie). Les empreintes de `xtask` (`provenance`), du classement de `prep-commandes-recherche` et de `prep-temps-rationnel` prennent `fnv1a` ; le mélange d'un ordre de `prep-scene-formats` est celui de `SplitMix64::shuffle`. Ces projets prennent `bench-runner` ; les verrous de tous les bancs suivent ses dépendances. Le moteur garde la sienne (`t3dd_reflect::shape::Fnv`) : aucun banc ni outil ne dépend d'une crate du moteur ; `tools/conformity` prend aussi `bench-runner` pour l'empreinte de ses sources, sa copie retirée (outil hors des couches, qui ne dépend toujours de rien du moteur).

**Le chronométrage, la ligne de commande et la construction des bancs écrits une fois (tour 9).** `bench-runner` gagne : le module `timing` (le cas mesuré `Timed` et son appel `Call`, le protocole `Protocol`, la taille d'un lot de la chauffe `next_batch`, les passes d'un échantillon `passes_per_sample`, la chauffe d'une durée `warm_up`, les manches tirées dans le désordre `sample_in_rounds`, et `measure`), que `prep-pistes` et `prep-scene-formats` recopiaient en entier, que `prep-reglages-formats` prend pour ses manches (son propre étalonnage gardé), et dont `prep-ecs/loops` et `prep-maths/kernels` prennent les deux calculs ; `shuffle_by`, le seul mélange de Fisher et Yates, chaque banc gardant son tirage (les ordres et les données tirés ne changent pas) ; `spread`, le résumé d'une série (médiane, quartiles, 95ᵉ centile, extrêmes), de `prep-pistes` et `prep-scene-formats`, les autres bancs gardant le jeu de clés que leur fiche publie ; le module `arguments` (`named_values`, `read_value`), la lecture de la ligne de commande des programmes mesurés de `prep-commandes-common`, `prep-ordonnanceur` et `prep-scene-formats` ; `release_build_args_with`, `named_level_config` et `NAMED_LEVEL_HOST`, la construction en release d'un programme mesuré et le niveau qu'un banc nomme, que cinq et six bancs écrivaient, et que `release_build_args` prend ; `rust_build_environment_or_stop` dit son refus lui-même. Le niveau de la ligne de construction est vérifié une fois, dans `bench-runner` ; chaque banc vérifie son dossier. Le statut et le bloc « Validation » ne changent pas.

**Les aides des bancs du tour 13 (2026-12-08).** `bench-runner` gagne : `known_names_in`, `whole_setting_in` public, `bytes_from` et `page_by_getconf` (lecture d'une taille du système), `cargo_line` (ligne de rejeu), `joined` (des nombres écrits avec un séparateur), `write_json` (un résultat écrit lisible), `back_to_root(dossier, chemin)` (un chemin sous la racine écrit depuis le dossier d'un programme mesuré, onze constantes et dix écritures retirées), le module `arguments` et son lecteur `Args` (les programmes mesurés et les sondes lisent leurs options par lui ; `args.rs` de la sonde de l'ordonnanceur retiré), `all_of` (une conjonction à trois valeurs des contrôles), `merge_samples` (les échantillons d'une course de plus ajoutés à un chronométrage), `recorded_versions_with` (les versions que résout `cargo metadata`, manifeste et options donnés) et `logged_cargo` (une construction de cargo, son journal gardé, refusée en nommant le journal), `TimedProgram` (le programme mesuré d'un banc, ses dossiers et ses paquets, qui donne sa ligne de construction, son rejeu et le chemin de son programme : les `build_args`, `replay_build` et `program` de trois bancs retirés), `order_by` (un ordre tiré dans le désordre, du module `split_mix`) et `own_clock_step_changes` (le nombre des changements de pas de l'horloge qu'un banc lit lui-même, ses enveloppes retirées) ; `RunFolder::make` et `LeftRuns` sont retirés, les deux bancs de formats prenant `make_marked` ; `named_values` et `read_value` du module `arguments` deviennent privés, `Args` les prenant.

**La commande git et les faits du système écrits une fois (tours 9 et 10).** `bench_runner::git_command(folder)` est la seule commande git des bancs, de `xtask` (réexportée par son module `process`) et de `tools/conformity` (`src/repository.rs`) : elle agit sur le dépôt du dossier donné et sur nul autre, sans verrou facultatif, et retire de son environnement les variables qui redirigent git (`GIT_REDIRECTING_VARIABLES`, liste figée). **Choix fait sans le mainteneur (DEC-090)** : la liste reste figée dans `bench-runner` plutôt que demandée à git à chaque exécution, comme la conformité le faisait : une seule écriture, la couche la plus basse ; un essai de `bench-runner` compare la liste à ce que git nomme et dit la variable qui manque. `bench-runner` gagne aussi `sysctl_number(key)` (le nombre entier que le système donne pour une clé, `None` s'il ne se lit pas) et `CLASS_NAMES` (les noms des classes de service d'un fil, du module `thread_class`), que les bancs écrivaient chacun.

### Amendement 36 (2026-12-08 ; brouillon écrit par l'auteur de `levee-exemples`, branche `lot/levee-exemples` ; **à valider par l'agent qui conduit (DEC-233)** ; aucune promesse retirée (DEC-264), un réglage nouveau, celui de l'amendement 26, aucun `unsafe`)

Ce que le code de `levee-exemples` (amendements 24 point 2 et 26) fait dire à ce design. Lot : `levee-exemples`.

1. **Les exemples fusionnés après l'amendement 24 ne passaient pas le contrôle.** L'amendement 24 point 2 voulait que tout exemple fusionné ensuite passe le contrôle avec `examples/*/src` avant sa fusion ; le chemin n'étant pas encore au défaut, personne ne l'a lancé. Avec le défaut de ce lot, le contrôle trouvait, outre les dix refus de `examples/p0-profilage`, 48 refus dans `examples/p1-simulation/src/engine_modules.rs` (les octets des empreintes de chargement du fichier engendré) et 27 dans `examples/p2-image-d-essai` (`src/main.rs` et `src/window.rs`). Le critère de fin du lot (« zéro refus, les exemples compris ») les lève aussi, par ces fichiers hors de sa ligne :
   - `crates/t3dd_project/src/generate.rs` : chaque entrée de la liste des modules présents que la génération écrit porte la phrase `Fixed (format): the module `<nom>` as this build links it, its load fingerprint as the generation computed it.` ; son essai dans `crates/t3dd_project/tests/project/outputs.rs` ; `examples/p1-simulation/src/engine_modules.rs` écrit à la main comme la génération l'écrit désormais (l'outil `t3dd` n'existe pas encore pour le régénérer). Aucun nombre du fichier engendré n'est un choix : ce sont des sommes calculées, d'où la sorte `format`.
   - `examples/p2-image-d-essai/src/main.rs` et `src/window.rs` : les côtés d'une image nommés (`SIDES`, le type `Extent`), une place dans une image d'un type à part (`Corner`), pour qu'une taille ne passe jamais pour un coin, la place du rouge et du bleu d'un texel, les deux couleurs du damier, les deux marges d'une partie centrée, les numéros des trois passes, les places des trois phases de la fenêtre ; les défauts de la ligne de commande écrits `Fixed (default)` ou sans phrase (sorte refusée) deviennent des constantes `Setting default (p2_image_d_essai.<option>)` publiques, et avec eux ceux que `Fixed (structure)` couvrait à tort (`--size`, `--file`, `--project`, `--wait-ms`).
2. **`examples/p0-profilage`** : cinq refus levés par une phrase (`EXIT_RUN_FAILED`, `EXIT_USAGE` : `standard` ; les deux largeurs de colonnes de `--help` : `format` ; `MILLISECONDS_PER_SECOND` : `math`) ; la pause de 10 ms devient l'option `--profiler-poll-ms` (défaut 10, au moins 1 : 0 est refusé par une erreur d'usage, statut 2, car l'attente ferait tourner un cœur à vide ; dite par `--help`, par le résultat JSON, `profiler_poll_ms`, et par la ligne de l'exemple au §9), et la dernière pause ne dépasse plus la limite d'attente ; les défauts des six options sont des constantes `Setting default (p0_profilage.<option>)` publiques, l'exemple étant sous `t3dd_settings`. Elles restent `pub` sans appelant hors du programme : la règle du contrôle refuse un défaut qui ne l'est pas (`setting-constant-not-public`, `reglages.md` amendement 19) ; il en va de même dans `p2-image-d-essai`. Hors de la ligne : `examples/p0-profilage/tests/run.rs` (le résultat JSON et `--help` disent l'option neuve) et `docs/manual/profiling.md` (la phrase qui énumère les options).
3. **Le défaut final de `dev.hardcoded.paths`** : `crates/*/src`, `xtask/src`, `tools/*/src`, `examples/*/src`, `bench/*/src`, `bench/*/*/src` ; `bench/shared/src`, que `bench/*/src` couvre, n'y est plus écrit à part. **`dev.hardcoded.excluded_paths`** : liste de chemins (0 à 256), sources projet et session, argument `excluded_paths` de `dev.hardcoded.check` ; chaque dossier nommé entier, un `*` refusé ; la racine (`.`, `./`) refusée, car elle retirerait tout et le contrôle passerait sans rien lire ; un dossier absent refusé (statut 2, « take it out of the list ») ; le résumé de l'essai à blanc ne nomme les dossiers retirés que s'il y en a ; un chemin de `paths` dont tous les fichiers sont retirés n'est pas un chemin qui ne nomme rien. Le retrait vaut pour tout ce qui lit ces chemins (`dev.settings_coverage.check`, `dev.build_settings.check`). L'essai `the_list_of_the_benches_left_out_is_closed` (`xtask/src/hardcoded/tests.rs`) tient la liste fermée, sur les valeurs que le dépôt résout : un dossier hors des seize, ou un dossier de `bench/` qui porte des sources et qu'aucun chemin ne lit, le fait échouer (vu rouge dans les deux cas). Hors de la ligne : la description de l'étape `hardcoded` dans `tools/check.sh`, qui disait « the machine side of the benches ». Un `build_setting!` écrit hors d'un membre de l'espace de travail (dans un banc, qui est un espace de travail à lui) reste refusé par `dev.build_settings.check`, même si le contrôle le lit désormais : la commande éprouve un réglage de build en lançant les essais de sa crate à ses deux bornes (`cargo test --package`), ce qu'elle ne peut faire que pour un membre ; un banc lit ses paramètres par ses options ou par des réglages déclarés, jamais par un réglage de build.
4. **Question pour l'architecte (sans effet aujourd'hui)** : avec les exemples et les bancs au défaut, le point 3 de `dev.settings_coverage.check` liste des constantes `Setting default` dont la clé n'est déclarée par aucun réglage du registre (`p0_profilage.*`, `p2_image_d_essai.*`, et celles des bancs neufs, `bench.ordonnanceur.*`, `bench.gpu_copies.*`…) : aujourd'hui « non vérifiées », sans échec ; le jour où les déclarations du jeu sont lues (l'outil `t3dd`), le point échoue sur elles. Il faut décider avant ce jour si la jointure les laisse hors d'elle (une option d'un programme hors du moteur n'a pas de déclaration à joindre) ou si elles prennent une autre phrase.
5. Les tables du §15.12 et de `reglages.md` §9 prennent le défaut final et le réglage neuf à la fusion du lot (amendement 26 point 5) : écrites par l'agent qui conduit.

## 16. Validation

> Réservé au mainteneur. Un agent ne remplit jamais ce bloc.

- Statut : VALIDÉ
- Date : 2026-11-19
- Décision et remarques : validé par le mainteneur, questionnaire du 2026-11-19 (DEC-225) ; lignes écrites à sa demande par l'agent qui conduit. Les points « à trancher par la mesure » gardent leur défaut jusqu'à leur mesure (DEC-223).
