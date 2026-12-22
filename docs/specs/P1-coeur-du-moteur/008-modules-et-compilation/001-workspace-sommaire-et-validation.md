# Design — Le workspace : build, outillage, profilage

| | |
|---|---|
| **Chantier** | P0 ; §15 : P1, lot d'outillage LT de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` |
| **Statut** | VALIDÉ |
| **Date** | 2026-11-17 (P0, quatrième passe : séries publiées de C-1 reprises, bruit recalculé ; complété à la fusion du lot 3 par l'agent qui conduit le chantier ; passage à 1.100.0, DEC-118) ; du 2026-11-17 au 2026-11-19 : le lot d'outillage LT de P1 (§15.1 à §15.20 ; passes du 2026-11-18 : passe LT7 au §14, T-BUILD-4, puits de la plateforme réservé, compteurs à domaine, compilation du socle pour iOS et Android, profil `game-release`, une crate par mécanique de jeu ; passe de cohérence et préparation de la validation du 2026-11-19, DEC-223 ; A1, A2 et A6 tranchées en (a) par DEC-224) ; puis précisé par les lots, du 2026-11-19 au 2026-12-16 (amendement [`001-corrections-de-la-pile-des-fichiers-de-lt1-et-de-dev-target`](amendements/001-corrections-de-la-pile-des-fichiers-de-lt1-et-de-dev-target.md) à amendement [`058-les-aides-des-essais-des-crates-de-macros-ecrites-une-fois`](amendements/058-les-aides-des-essais-des-crates-de-macros-ecrites-une-fois.md)) |
| **Specs d'entrée** | `docs/specs/000-etudes/008-modules-et-build/etude-reference.md` ; pour le §15, aussi `docs/specs/000-etudes/007-pilotage-et-automatisation/etude-reference.md` (par `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` et `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`) |
| **Crates concernées** | `t3dd_profiling` (couche 0) ; hors des couches : l'outil `xtask`, l'exemple `examples/p0-profilage` et, par le §15, la bibliothèque des bancs `bench-runner` (`bench/shared`) ; par les amendement [`032-audit-des-macros-et-des-aides-d-outillage`](amendements/032-audit-des-macros-et-des-aides-d-outillage.md) et amendement [`035-les-cibles-de-telephone-la-liste-des-crates-ne-se-recopie`](amendements/035-les-cibles-de-telephone-la-liste-des-crates-ne-se-recopie.md), `t3dd_macro_support` (couche 1), les aides des crates de macros procédurales |
| **Designs dont celui-ci dépend** | P0 : aucun. Lot LT de P1 (§15) : `core.md` (§3.6, §3.11.4, §12, §14), `commandes.md` (§3.4, §3.12.1, §3.14, §12, §13), `reglages.md` (§3.15, §9, §12, §14), tous `SOUMIS` |

Ce design est celui de P0. P0 est dispensé de la porte « design validé avant code »
(DEC-013) : le code existe déjà, livré en quatre lots. Ce document ne conçoit donc rien de
neuf. Il **consigne** les choix faits, les alternatives rejetées et les réponses aux
défauts. Il est remis avec le rapport du chantier (`docs/specs/P0-squelette-du-projet/000-presentation-du-chantier/001-chantier-squelette.md`,
« Déroulé », point 3). Ce qui demande un accord du mainteneur y est écrit comme une
demande, jamais comme acquis (§13).

**Le lot LT de P1 (§15).** Le §15 **conçoit** le lot
d'outillage LT de `core.md` (§14 de `core.md`), qui ne peut partir qu'après sa validation.
Il ne relève pas de la dispense de DEC-013 : il passe la porte STOP-design avec `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`.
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
2026-11-17) ; `docs/specs/A-FAIRE-DANS-L-ORDRE.md`.


## Parties du document

Le texte de ce design est rangé en parties ; cet index garde le titre, la table, les sections tenues par les contrôles (§7, §8, §16, Statut) et, pour chaque section déplacée, son titre avec le lien vers sa partie.

| Partie | Lignes | Contenu |
|---|---|---|
| [03-01-3-architecture.md](002-workspace-architecture.md) | 565 | 3. Architecture … 3.6 Contrôles et CI |
| [09-01-9-surface-de-commande.md](003-workspace-surface-de-commande.md) | 95 | 9. Surface de commande … Dans l'éditeur |
| [13-01-13-ecarts-risques-questions-ouvertes.md](004-workspace-ecarts-risques-questions-ouvertes.md) | 248 | 13. Écarts, risques, questions ouvertes … Questions du §15 (lot LT de P1) |
| [15-lot-outillage-p1.md](005-workspace-lot-outillage-p1.md) | 995 | 15. Le lot d'outillage LT de P1 : §15.1 à §15.20 |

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
| Rechargement à chaud du code Rust. P0 ne le prépare pas : aucun contrat de cycle de vie, aucune bibliothèque rechargeable. | P7, `docs/specs/P7-code-de-jeu/029-script-et-code-de-jeu/006-code-de-jeu-sommaire-et-validation.md` |
| Le cas difficile du rechargement : **un type change de disposition en mémoire** pendant que le programme tourne. Il est nommé ici, comme le demande le brief ; il n'est pas résolu. | P7, `docs/specs/P7-code-de-jeu/029-script-et-code-de-jeu/006-code-de-jeu-sommaire-et-validation.md` (EX-8) |
| Ordre de démarrage tiré du graphe ; hôte et phase déclarés par données | à confier à P1 (§13, « À inscrire au brief de P1 ») |
| Registres de commandes et de réglages, auxquels l'outillage de P0 se rattachera | P1, `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` |
| Zones GPU branchées sur Metal | P2, `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` |
| Sélection du niveau de CPU au lancement | P7, `docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/025-jeu-livre-sommaire-et-validation.md` (écart, §13) |
| PGO et BOLT (T-BUILD-3) | P3 et après |

**En quoi ce système fait mieux que l'app de référence.** Le workspace ne touche pas à l'image : C-11
est sans objet. Il touche au temps de frame par deux voies, le profil release (T-BUILD-1)
et le niveau de CPU (T-BUILD-2) ; leur effet sur C-10 se verra à partir de P3, sur les
bancs `cmp-*`.

**Aucune mesure comparative avec l'app de référence n'existe en P0.** La spec ne publie aucune durée
de build : ses coûts sont des constats de lecture (`modules-et-build.md`, §10 et §15).
Le brief de P7 mesure le délai d'itération sur le banc `iteration-code-de-jeu`, mais ne
prévoit pas de le comparer à l'app de référence : aucune comparaison chiffrée de la boucle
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
| `EX-2` dépendances publiques et privées distinguées ; API peu génériques | spec | En partie. L'API de `t3dd_profiling` n'a aucun générique (§4). La distinction publique / privée n'est pas vérifiée en P0 : à confier à P1 (§13). **Depuis le amendement [`031-liaison-dynamique-en-developpement-et-ecarts-du-build`](amendements/031-liaison-dynamique-en-developpement-et-ecarts-du-build.md)** : le contrôle vérifie les deux sens (une dépendance nommée par l'API publique et non déclarée publique est refusée, une dépendance déclarée publique que l'API ne nomme pas aussi), lot `outils-dependances-publiques`. |
| `EX-3` hôte, phase de chargement, plateformes déclarés par données | spec | En partie : chaque crate déclare son chantier, sa couche et son design (`[package.metadata.t3dd]`). Rien ne se charge à l'exécution en P0. Hôte et phase : à confier à P1 (§13). |
| `EX-4` ordre de démarrage tiré du graphe ; arrêt inverse | spec | Tout est lié statiquement en P0. Seule exception, hors de notre code : le client Tracy démarre avant `main` dans un build instrumenté, ou, sous Apple, au lancement du programme (§5). À confier à P1 (§13). |
| `EX-5` liaison dynamique en dev, statique en livraison | spec | Non tenue en P0 : rien n'est activé, faute de code à lier (§3.5). **La spec fait foi (amendement [`031-liaison-dynamique-en-developpement-et-ecarts-du-build`](amendements/031-liaison-dynamique-en-developpement-et-ecarts-du-build.md))** : le build **permet** la liaison dynamique des crates du moteur en développement (réglage de build `dev.build.linking`, crate `t3dd_dev_dylib`), jamais dans un jeu livré, avec un comportement identique vérifié ; son défaut se tranche par la mesure ; lot `build-liaison-dynamique`. |
| `EX-6` modifier un module feuille ne recompile que lui et ses dépendants par l'API | spec | En partie. Cargo relance le compilateur sur toutes les crates qui dépendent d'une crate modifiée ; l'incrémental limite le travail sans le borner à l'API. **« Feuille » se lit comme la spec l'emploie** (amendement [`031-liaison-dynamique-en-developpement-et-ecarts-du-build`](amendements/031-liaison-dynamique-en-developpement-et-ecarts-du-build.md) point 6) : un module hors du socle, qui peut avoir des dépendants, puisque EX-6 lui en donne ; pour une crate sans dépendant, c'est tenu (la mesure incrémentale échoue si un essai recompile autre chose, §3.4) ; pour une crate qui a des dépendants, ce qui est visé et le lot qui le mesure : amendement [`031-liaison-dynamique-en-developpement-et-ecarts-du-build`](amendements/031-liaison-dynamique-en-developpement-et-ecarts-du-build.md), point 6 ; **écart déclaré et daté** (2026-11-30 : un dépendant par une partie privée est relancé, presque sans travail refait), **accepté par le mainteneur (DEC-271)**, mesuré et publié par le lot `outils-recompilation-dependants`. |
| `EX-7` pas de génération de code séparée et bloquante | spec | Tenue : les macros procédurales s'exécutent pendant la compilation (D5). |
| `EX-8` itération à chaud sous macOS ; comportement défini quand un type change de disposition | spec | Renvoi : P7. P0 mesure la boucle « modifier, compiler, relancer » (C-1), que P7 devra battre. |
| `EX-9` un rappel de cycle de vie identique dans tous les scénarios | spec | Renvoi : P1 (démarrage) et P7 (rechargement). P0 ne crée aucun rappel. |
| `EX-10` froid, incrémental, socle, sans changement : mesurés et publiés à chaque chantier, seuils fixés par le design | spec | §3.4 et §12. P0 publie le froid, l'incrémental et le « sans changement ». La mesure « socle » n'est pas faite en P0. Seuil de l'incrémental : C-1, < 5 s. Les autres seuils se fixent en P1, sur du code (§13). |
| `EX-11` cache partageable et exécution distribuable sans changer les règles | spec | Possible par configuration (`build.rustc-wrapper`), sans toucher aux manifestes. Aucun cache retenu en P0 ; décision avant P2 (§3.5), par la règle du §15.11 ; **pas encore prise** : lot de mesure `mesure-cache-build`, avant la porte de P2 (amendement [`031-liaison-dynamique-en-developpement-et-ecarts-du-build`](amendements/031-liaison-dynamique-en-developpement-et-ecarts-du-build.md), point 5). |
| `EX-12` définitions déclaratives, analysables sans exécuter de code | spec | Tenue pour nos crates. Limite : le script de build d'une dépendance tierce (`tracy-client-sys`) est du code, exécuté au build, jamais à l'analyse. |

Questions de la spec :

| Question | Réponse |
|----------|---------|
| `Q-1` granularité d'un module | Pas de réponse chiffrée sur des crates vides. Une crate se scinde quand ses dépendants font dépasser C-1 ; arrêté à partir de P1. |
| `Q-2` propagation d'un changement du socle | Mesurée par la mesure « socle » à partir de P1 ; en P0, aucune crate ne dépend d'une autre. |
| `Q-3` modules rechargeables, migration d'état | P7, `docs/specs/P7-code-de-jeu/029-script-et-code-de-jeu/006-code-de-jeu-sommaire-et-validation.md`. |
| `Q-4` greffon ajouté ou retiré sans recompiler | Sans objet en P0. P7. |
| `Q-5` ordre relatif des greffons | P1, puis P7. |
| `Q-6` cache et reproductibilité | `Cargo.lock` versionné ; preuve de coût nul construite en `--locked` ; toolchain épinglée à 1.100.0 (DEC-118) ; provenance complète dans chaque résultat. Cache : aucun en P0. |
| `Q-7` budget de démarrage dû aux modules | Rien ne se charge. Seul coût connu : 200 ms de calibration du client Tracy dans un build instrumenté (§5). Budget fixé en P1. |
| `Q-8` binaire modulaire pour l'éditeur, monolithique pour le jeu ? | Le jeu livré : statique, toujours. En développement, le build **permet** la liaison dynamique des crates du moteur (EX-5 ; amendement [`031-liaison-dynamique-en-developpement-et-ecarts-du-build`](amendements/031-liaison-dynamique-en-developpement-et-ecarts-du-build.md)) ; elle n'est le **défaut** de la sortie de développement que sur un gain mesuré (DEC-130). |

## 3. Architecture
[03-01-3-architecture.md](002-workspace-architecture.md)
### 3.1 Vue d'ensemble
[03-01-3-architecture.md](002-workspace-architecture.md)
### 3.2 `t3dd_profiling` : l'instrumentation
[03-01-3-architecture.md](002-workspace-architecture.md)
### 3.3 `xtask crate-graph` : les couches et les cycles
[03-01-3-architecture.md](002-workspace-architecture.md)
### 3.4 `xtask build-time` : la mesure du temps de build
[03-01-3-architecture.md](002-workspace-architecture.md)
### 3.5 Les choix de build du lot 3
[03-01-3-architecture.md](002-workspace-architecture.md)
### 3.6 Contrôles et CI
[03-01-3-architecture.md](002-workspace-architecture.md)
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

pub fn start_client();               // once, at the launch of the program (§5)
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
  appel de la crate ne paie son démarrage. Sous Apple, le programme le démarre au lancement
  (point suivant).
- **Sous Apple, `start_client()` démarre le client au lancement** (précision, issue 92). Le
  départ commun à tous les hôtes du moteur l'appelle, l'éditeur aussi : avant leur premier
  thread et leur premier événement. Aucune zone, aucune image ne paie donc ce démarrage. Un
  programme écrit sans hôte l'appelle en tête de `main` ; s'il l'oublie, son premier événement
  démarre le client et paie. Pourquoi : démarré avant `main`, le client se crée au premier
  usage, sous un verrou pris sans l'ordre mémoire « acquire ». Sur ARM, un de ses propres
  threads pouvait alors en créer un second, et le programme s'arrêtait
  (`Assertion failed: (!s_instance)`). Le défaut est dans `tracy-client-sys` 0.30.1, et encore
  dans 0.31.0. L'option `manual-lifetime` crée les données du client avant ses threads, sans ce
  verrou. Un `OnceLock` de `t3dd_profiling` garde ce démarrage unique : les appels faits
  pendant ce temps attendent. Essais : `start_client_leaves_nothing_to_start`,
  `the_first_zones_of_many_threads_start_one_client`.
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
| Le client Tracy hors de l'ordonnanceur | Il démarre avant `main` (sous Apple, au lancement du programme, par `start_client`) et vit sa vie ; l'ordonnanceur n'existe pas encore (P1) | Les 200 ms de calibration au démarrage |
| Les threads de travail de l'exemple | `examples/p0-profilage` lance des threads nommés (2 par défaut, option `--workers`) à côté de sa boucle. Ils montrent plusieurs threads nommés côte à côte dans Tracy. L'ordonnanceur du moteur n'existe pas encore ; les conventions s'appliquent pourtant aux exemples. | Aucun pour le moteur : l'exemple n'est pas du moteur |

La recommandation : les admettre **pour les seuls builds instrumentés, jamais dans un
build publié ni dans un build qui produit un chiffre publié** (§13).

**L'exemple** : méthode de capture. L'exemple d'abord, avec `--wait-for-profiler-ms` ; le
profileur ou l'outil de capture ensuite, dans ce délai. Sous macOS, `tracy-capture`
0.14.1 lancé avant le programme abandonne (statut 3) : une observation sur ce système,
pas le comportement général de l'outil. Avec cette méthode, 19 captures sans fenêtre sur
19 ont été complètes (`docs/specs/A-FAIRE-DANS-L-ORDRE.md`, contrôles du lot 1 ; les captures ne sont pas
versionnées). Pas à pas : `docs/help/en/tools/profiling.md`.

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
| `BLD-F6` rechargement à chaud fragile | P0 ne prépare pas de rechargement à chaud, donc ne pose aucun contrat variable. | Renvoi : `docs/specs/P7-code-de-jeu/029-script-et-code-de-jeu/006-code-de-jeu-sommaire-et-validation.md` |
| `BLD-F7` itération à chaud limitée à Windows | P0 mesure sous macOS la boucle de référence ; P7 la remplace. | C-1 ; banc `iteration-code-de-jeu` en P7 |
| `BLD-F8` changement de disposition d'un type | Nommé (§1), non résolu en P0. | Renvoi : `docs/specs/P7-code-de-jeu/029-script-et-code-de-jeu/006-code-de-jeu-sommaire-et-validation.md` |
| `BLD-F9` règles de build en code arbitraire | Les règles sont des données, lues par `cargo metadata --no-deps` sans rien exécuter. Limite : le script de build d'une dépendance tierce. | `crate-graph` ; revue |
| `BLD-F10` chargement séquentiel et listes écrites à la main | Rien ne se charge : liaison statique. L'ordre de démarrage tiré du graphe est à confier à P1. | Renvoi : brief de P1 (§13) |
| `BLD-F11` éditeur modulaire, comportement différent du jeu livré | En développement, deux modèles de liaison permis, statique par défaut et dynamique par `dev.build.linking` ; un seul pour la livraison, statique ; les mêmes essais passent dans les deux modes (étape `dynamic-link`) ; le défaut de développement suit la règle unique du amendement [`031-liaison-dynamique-en-developpement-et-ecarts-du-build`](amendements/031-liaison-dynamique-en-developpement-et-ecarts-du-build.md) point 3 (accordé en place par son point 9) | §3.5 ; amendement [`031-liaison-dynamique-en-developpement-et-ecarts-du-build`](amendements/031-liaison-dynamique-en-developpement-et-ecarts-du-build.md) |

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
| `T-BUILD-4` temps de build : éditeur de liens par système, `wild` en option, frontal parallèle et Cranelift remesurés (§15, DEC-150) | SHOULD (P1) | oui, en P1 | §15.10 : `lld` sous Windows et Linux, l'éditeur du système sous macOS, `wild` documenté sous Linux ; les séries de remesure dans `dev.build_time.run_series` (LT2) | mesurable sous macOS ; Linux et Windows conçus |
| `T-CPU-16` ce que la machine de mesure ne teste pas passe en CI (pages de 4, 16 et 64 Kio, grandes pages) (DEC-150) | SHOULD (P1) | oui (le moyen) | la matrice des trois systèmes de la CI (`.github/workflows/ci.yml`) et l'étape `mobile-targets`, nommée (CI à chaque porte, contrôle complet d'avant fusion), qui compile le socle pour iOS et Android, puis, avec leurs essais et leurs options, les crates du moteur qui portent du code d'iPhone et d'iPad, socle compris, pour iOS (§15.17, LT1 ; amendement [`030-les-cibles-de-telephone-dev-target-check-apple-mobile`](amendements/030-les-cibles-de-telephone-dev-target-check-apple-mobile.md)) ; les tests eux-mêmes : `core.md` §12 | CI à chaque porte |
| `T-ECS-7` niveau de build x86-64-v3 à côté du niveau de base, choisi au lancement (DEC-150) | SHOULD (P1) | en partie | le niveau se décrit et se compile (§3.5) ; la sélection au lancement reste l'écart de T-BUILD-2 (P7, §13) ; le constat du code machine : banc B6 d'`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` | x86-64 conçu, non exécuté ici |
| `T-PHY-6`, `T-ANI-14`, `T-CPU-13` empreintes identiques entre x86-64 et arm64 (DEC-150) | MUST (P1) | oui (le moyen) | la CI joue les tests d'identité sur `ubuntu-latest` et `windows-latest` (x86-64) et sur `macos-latest` (arm64) ; les tests : `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` | CI à chaque porte |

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
| Profils et niveaux de CPU | profil `web-release` | profil `web-release` | `panic = "abort"`, à part de `game-release` (§15.18, T-WEB-2) ; le compilateur de nuit seulement dans l'outil d'export, pour la variante à fils (DEC-212) ; le reste des profils dans `docs/specs/P8-editeur-complet-export-web-et-ia/374-export-web/003-export-web-sommaire-et-validation.md` et `export-web-webgpu.md` (P8b) |

## 9. Surface de commande
[09-01-9-surface-de-commande.md](003-workspace-surface-de-commande.md)
### Réglages
[09-01-9-surface-de-commande.md](003-workspace-surface-de-commande.md)
### Dans l'éditeur
[09-01-9-surface-de-commande.md](003-workspace-surface-de-commande.md)
## 10. Stack et dépendances

| Dépendance | Version | Options activées | Licence | Licences tirées par sa chaîne | Verdict |
|------------|---------|------------------|---------|-------------------------------|---------|
| `tracy-client` | 0.19.0 | `enable`, `only-localhost` ; sous Apple, `manual-lifetime` en plus (§5) ; options par défaut coupées | MIT/Apache-2.0 | toutes dans la liste blanche : `cargo-deny` 0.21.0, `all-features = true` ; 50 paquets tiers dans `Cargo.lock` | admise |
| `tracy-client-sys` | 0.30.1 (Tracy 0.14.1) | par `tracy-client` | (MIT OR Apache-2.0) AND BSD-3-Clause | idem ; construite par `cc` | admise |
| `xtask` | — | aucune dépendance | — | — | — |

Seule dépendance externe du chantier, et seulement avec la feature `instrumentation`.

**Lot LT de P1.** L'outillage prend des dépendances déjà choisies par d'autres
designs, aucune nouvelle pour le dépôt ; détail, versions, options et licences au §15.13 :

| Dépendance | Version | Options activées | Licence | Prise par | Verdict |
|------------|---------|------------------|---------|-----------|---------|
| `tracy-client` | 0.19.0 | en plus : `ondemand`, par la feature `instrumentation-on-demand` seulement | MIT/Apache-2.0 | `t3dd_profiling` | admise (aucun paquet de plus) |
| `serde_json` | 1.0.154 | `preserve_order` | MIT OR Apache-2.0 | `bench-runner`, `xtask` (par `t3dd_command`), le paquet de conformité | admise, citée par `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §10 |
| `syn` | 3.0.10 | la clé du workspace (jeu d'`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §10) ; `visit` ajouté à la reprise (`features = ["visit"]`, amendement [`001-corrections-de-la-pile-des-fichiers-de-lt1-et-de-dev-target`](amendements/001-corrections-de-la-pile-des-fichiers-de-lt1-et-de-dev-target.md)) | MIT OR Apache-2.0 (chaîne : Unicode-3.0 pour `unicode-ident`) | le paquet de conformité, `xtask` | admise, citée par `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §10 |
| `toml_parser` | 1.1.5+spec-1.1.0 | la clé du workspace : sans défaut ; `std`, `simd` (amendement [`001-corrections-de-la-pile-des-fichiers-de-lt1-et-de-dev-target`](amendements/001-corrections-de-la-pile-des-fichiers-de-lt1-et-de-dev-target.md)) | MIT OR Apache-2.0 (`winnow` : MIT ; avec `simd`, `memchr` : Unlicense OR MIT) | `bench-runner` (`std` seul : un banc qui chronomètre ce lecteur choisit `simd` lui-même), par lui le paquet de conformité et `xtask` | admise, citée par `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` et `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §10 |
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
| Tolérer une liste de cycles, comme l'app de référence | souplesse | c'est le défaut `BLD-F4` |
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
[13-01-13-ecarts-risques-questions-ouvertes.md](004-workspace-ecarts-risques-questions-ouvertes.md)
### Questions du §15 (lot LT de P1)
[13-01-13-ecarts-risques-questions-ouvertes.md](004-workspace-ecarts-risques-questions-ouvertes.md)
## 14. Découpage en lots

P0 n'a pas eu de design avant le code : le tableau « Ordre et fichiers » du brief en a
tenu lieu.

| Lot | Contenu | Fichiers possédés | Dépend de | Critère de fin |
|-----|---------|-------------------|-----------|----------------|
| L1 `lot/P0-profilage` | tâches 1, 2, 10 : `t3dd_profiling`, exemple | `crates/t3dd_profiling/`, `examples/p0-profilage/`, l'inscription de l'exemple dans les membres, `Cargo.lock` | — | fusionné le 2026-11-17 (`f829e93`) |
| L2 `lot/P0-outillage` | tâches 3, 7 : `xtask` | `xtask/`, son inscription dans les membres, `default-members`, l'alias de `.cargo/config.toml`, `Cargo.lock` | — (démarré pendant la relecture de L1, DEC-082) | fusionné le 2026-11-17 (`7c38233`) |
| L4 `lot/P0-ci` | tâche 9 : CI et licences | `.github/workflows/ci.yml`, `deny.toml`, `tools/check.sh`, section « Licences » de `tools/check.sh conformity`, `.gitattributes` | L2 pour ses étapes `xtask` | fusionné le 2026-11-17 (`7962888`) |
| L3 `lot/P0-mesures` | tâches 4, 5, 6, 8, 11 : mesures et choix | profils et commentaires de `Cargo.toml`, `.cargo/config.toml`, `rust-toolchain.toml`, `bench/temps-de-build/` (fiche et `measure.sh`), `bench/resultats/P0/` | L2 et L4 fusionnés ; machine où rien d'autre ne compile | fusionné le 2026-11-17 (`f6f4eeb`) |

Fichiers partagés entre lots : `Cargo.toml` (L1, L2, L3), `Cargo.lock` (L1, L2) et
`.cargo/config.toml` (L2, L3). Les lots se sont suivis ; l'agent qui conduit le chantier
a raccordé ces fichiers à chaque fusion (écart déclaré en §13).

### Le lot LT de P1 (§15), en sept passes

LT est **un** lot de `core.md` (§14), avec un seul propriétaire. Il est trop gros pour une
seule livraison relue : il se livre en **sept passes** (la septième, LT7, née de DEC-136, reprise ici à la seconde passe d'amendement de P1), chacune sur sa branche, partie de
`develop` après la fusion de la précédente, relue (DEC-078, DEC-121), contrôlée et fusionnée
avant que la suivante parte ; **jamais deux passes en même temps** (`core.md` §14). La
colonne « créés par la passe » ne liste que des fichiers neufs, que nulle autre passe
n'ouvre avant elle ; tout fichier déjà existant qu'une passe modifie est dans « fichiers
existants touchés », même s'il est retouché par une autre passe ensuite. Les fichiers
touchés par plusieurs passes (`tools/check.sh`, `xtask/Cargo.toml`, `xtask/src/main.rs`,
`xtask/src/error.rs`, `.github/workflows/ci.yml`, `docs/help/en/tools/workspace-tools.md`, la
ligne `members` du `Cargo.toml` racine) ne sont jamais ouverts par deux passes à la fois,
puisque les passes se suivent. Aucun autre lot de P1 n'y touche (`core.md` §14 ; fichiers
manquants : demande D5).

| Passe | Contenu | Créés par la passe | Fichiers existants touchés | Dépend de | Critère de fin |
|-------|---------|--------------------|----------------------------|-----------|----------------|
| LT1 graphe et features | §15.2 (contrôles de `core.md` §3.6, dépendances refusées ou réservées, entrées de `[workspace.dependencies]` citées, clé `paths`) ; §15.3 (marques de features, listes par système) ; §15.9 (`instrumentation-on-demand`, étape `profiling-full`) ; §15.17 (puits de la plateforme réservé, compteurs à domaine, `cargo check` du socle pour iOS et Android, contrôle `needs`) ; §15.18 (troisième passe : crates de mécanique, crates d'effets jamais sur un serveur, crates de l'éditeur jamais dans un jeu, étape `web-target`, contrôle `toolchain-isolation`) | `xtask/src/crate_graph/**` (le module actuel scindé), `xtask/src/features.rs` | `xtask/src/crate_graph.rs` (retiré), `xtask/src/main.rs`, `xtask/src/error.rs`, `crates/t3dd_profiling/**`, `tools/check.sh`, `ci.yml`, la page de manuel, `tools/clippy-web/clippy.toml` (amendement [`001-corrections-de-la-pile-des-fichiers-de-lt1-et-de-dev-target`](amendements/001-corrections-de-la-pile-des-fichiers-de-lt1-et-de-dev-target.md) : la configuration de l'analyse de l'étape `web-target`, §15.18, que LT1 crée) | ce design et `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` validés ; L0 de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` (ses clés de manifeste et la section « Foundation ») | tests du §15.2, du §15.3 et du §15.9 ; `tools/check.sh` passe ; CI des trois systèmes à la fin du chantier |
| LT2 série et bancs | §15.5 (`bench-runner` dans le workspace, ses métadonnées, listes uniques, statuts, format v2, série en Rust, mode `fresh-tree`) ; §15.6 (étape `bench` en Rust, manifestes des bancs) ; suppression de `bench/temps-de-build/measure.sh` | `xtask/src/build_time/series.rs`, `xtask/src/bench_projects.rs` | `bench/shared/**` (manifeste et `[package.metadata.t3dd]`, `Cargo.lock` retiré, sources, fiche), `bench/temps-de-build/**`, dans chaque projet de `bench/` qui recopie les listes : ses sources (copies, `LEFT_OUT_OF_XTASK`, test) et son `Cargo.lock` ; `xtask/Cargo.toml`, `xtask/src/build_time/**`, `xtask/src/provenance.rs`, `xtask/src/process.rs`, `xtask/src/error.rs`, `xtask/src/main.rs`, `tools/check.sh`, la ligne `members` du `Cargo.toml` racine, la page de manuel | LT1 ; `serde_json` déclaré par L0 de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` (section « Commands ») ; **la fusion des lots de bancs préparatoires en cours à la validation**, `prep-pistes` et `prep-commandes-recherche`, fusionnés le 2026-11-19 (`002c127`, `cd6f691`) : attente tenue (DEC-223 ; décision de l'agent qui conduit le chantier, §15.5) | tests du §15.5 et du §15.6 ; une série d'essai de chaque mesure jouée de bout en bout (pas une mesure) ; `tools/check.sh bench` passe |
| LT3 commandes `dev.*` | §15.8 (macro de `commandes.md`, `catalog`, `call`, chaque outil devenu commande, JSON par `serde_json`, `dev.check.run`, `dev.math_api.check`, `dev.math_usage.measure`, `dev.crate_skeleton.create`, étapes `command-parity` et `math-api`) ; domaines du socle lus dans `t3dd_command` (D4) | `xtask/src/commands/**`, `xtask/src/math_api.rs`, `xtask/src/math_usage.rs`, `xtask/src/crate_skeleton.rs` | `xtask/Cargo.toml`, `xtask/src/main.rs`, `xtask/src/error.rs`, `xtask/src/cli.rs` et `xtask/src/json.rs` (retirés), `xtask/src/crate_graph/**`, `xtask/src/build_time/**`, `xtask/src/bench_projects.rs`, `xtask/src/features.rs` (déclarés comme commandes), `tools/gen-squelette.sh` (retiré), `tools/check.sh`, `ci.yml`, la page de manuel | LT2 ; L1 et L2 de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` (`t3dd_command`, `t3dd_command_macros`) | `cargo xtask catalog` valide contre le schéma `t3dd.catalog.v1` ; tests du §15.8 ; le test de fédération de `commandes.md` (son L7) passe une fois ce lot-là fusionné |
| LT4 conformité en Rust | §15.7 : le paquet `tools/conformity/` (bibliothèque, binaire, motifs, listes de règles, `dev.crate_map.generate`, `dev.spec_index.generate`), ses reports, le corpus de gabarits ; suppression de `tools/check.sh conformity` après la preuve d'égalité, et des générateurs en bash ; la section « Licences » disparaît avec le script, sans être portée (A2 (a), DEC-224 : l'étape `deny` la couvre) | `tools/conformity/**`, `xtask/src/commands/conformity.rs` | `tools/check.sh conformity`, `tools/gen-carte-crates.sh`, `tools/gen-index-specs.sh`, `tools/normaliser-etudes.sh` (retirés), les données d'essai de `xtask` et de `bench-runner` qui écrivent un chemin local (§15.7), `xtask/Cargo.toml`, `xtask/src/crate_graph/**` (listes de règles lues dans le paquet, constante du titre de la carte partagée), `xtask/src/bench_projects.rs` (lecture des manifestes par `toml_parser`), la ligne `members` du `Cargo.toml` racine, `tools/check.sh`, la page de manuel | LT3 ; `toml_parser` et `syn` déclarés dans `[workspace.dependencies]` par `core-L0b` (seul auteur, avec `core-L0`, de cette table en P1) ; réponses A1, A2 et A6, données par DEC-224 (toutes (a)) | égalité des verdicts avec le script sur les cas fabriqués et sur le dépôt, aux changements voulus près (listés) ; chaque report d'`ETAT.md` couvert par un cas ; fichiers générés identiques à l'octet à ceux des scripts |
| LT5 réglages | §15.4 : `dev.hardcoded.check` et l'étape `hardcoded`, bloquante ; `dev.settings_coverage.check` et l'étape `settings-coverage` ; réglages `dev.*` passés au registre | `xtask/src/hardcoded/**`, `xtask/src/settings_coverage.rs`, `xtask/src/settings.rs` | **toutes les commandes de `xtask`** dont les options deviennent des réglages : `xtask/src/commands/**`, `xtask/src/crate_graph/**`, `xtask/src/build_time/**`, `xtask/src/bench_projects.rs` ; `xtask/Cargo.toml`, `tools/check.sh`, `ci.yml`, la page de manuel | LT4 ; L1 à L4 de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` ; D1 | échantillons de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` testés ; taux de fausses alertes publié sur le code de P1 ; les deux étapes dans `--help` et dans la CI |
| LT6 modules | §15.8 : `dev.module_presence.check` et l'étape `module-presence` ; §15.18 (troisième passe) : l'étape `game-release` et le refus de `code_reload` dans un jeu préparé | `xtask/src/module_presence.rs` | `xtask/src/commands/**`, `tools/check.sh`, `ci.yml`, la page de manuel | LT5 ; L7 et L8 de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` ; `commandes-L6` (`t3dd_cli`, l'outil `t3dd`) | les cas du §12 de `core.md` (« module non choisi ») passent ; un binaire à marque fausse est refusé |
| LT7 options du multijoueur (DEC-136 ; décrite d'abord dans `core.md` §14) | l'étape `multiplayer-options` de `tools/check.sh` et de la CI : `t3dd_command`, `t3dd_ecs` et `t3dd_frame` construits et testés sans option, puis avec chacune de leurs options (`rollback`, `paired-tracks`, `replication`), puis avec toutes ; `p1-simulation` avec et sans son option `multiplayer-test` ; **seconde passe** : étapes `toml-1-0` et `scene-canonical` (§15.17) et étape `xarch-identity`, le test d'identité d'une architecture à l'autre de `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` (B5, `prep-ecs-xarch`) joué sur arm64, x86-64 et `wasm32-wasip1` sous `wasmtime` (§15.17) ; troisième passe : étape `ecs-options` (`cell-key-128`, `full-photo`, §15.18) | `xtask/src/multiplayer_options.rs` | `xtask/src/commands/**`, `tools/check.sh`, `ci.yml`, la page de manuel | LT6 ; `commandes-L1`, `ecs-L10`, `frame-L9` (les lots qui écrivent le code des options) ; `scene-L7`, `reglages-L6`, `commandes-L6` (étapes `toml-1-0` et `scene-canonical`, §15.17) ; `ecs-L5` et `ecs-L10` (le test de l'étape `xarch-identity`, écrit à `ecs-L5`, complété à `ecs-L10`) | chaque combinaison compile et passe ses tests sur les trois systèmes ; `xarch-identity` donne les mêmes empreintes sur les trois architectures ; l'étape est dans `tools/check.sh --help` et dans la CI |

L'ordre suit les dépendances : LT1 et LT2 n'attendent aucun code de P1 hors L0 ; LT3
attend le registre de commandes ; LT5 celui des réglages ; LT6 l'exemple et l'outil `t3dd` ; LT7 le code des options du multijoueur.
Si `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` livre avant `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`, LT4 et LT5 ne s'échangent pas : LT5 déclare
ses commandes avec la macro de LT3.

## 15. Le lot d'outillage LT de P1

## 16. Validation

> Réservé au mainteneur. Un agent ne remplit jamais ce bloc.

- Statut : VALIDÉ
- Date : 2026-11-19
- Décision et remarques : validé par le mainteneur, questionnaire du 2026-11-19 (DEC-225) ; lignes écrites à sa demande par l'agent qui conduit. Les points « à trancher par la mesure » gardent leur défaut jusqu'à leur mesure (DEC-223).

Précisions écrites par les lots après cette validation (amendement [`001-corrections-de-la-pile-des-fichiers-de-lt1-et-de-dev-target`](amendements/001-corrections-de-la-pile-des-fichiers-de-lt1-et-de-dev-target.md) à amendement [`058-les-aides-des-essais-des-crates-de-macros-ecrites-une-fois`](amendements/058-les-aides-des-essais-des-crates-de-macros-ecrites-une-fois.md)). Une ligne par validation, recopiée telle qu'elle était écrite ; l'agent qui conduit les a validées au nom de DEC-233, sauf mention du mainteneur.

- 2026-11-19 : amendement [`001-corrections-de-la-pile-des-fichiers-de-lt1-et-de-dev-target`](amendements/001-corrections-de-la-pile-des-fichiers-de-lt1-et-de-dev-target.md) (ancien amendement 2) : validé par DEC-227.
- 2026-11-20 : amendement [`002-relecture-de-lt1-profiling-full-et-liste-de-l-analyse-web`](amendements/002-relecture-de-lt1-profiling-full-et-liste-de-l-analyse-web.md) (ancien amendement 3) : validé par DEC-229.
- 2026-11-20 : amendement [`003-relecture-de-lt1-fuites-de-dependances-propres`](amendements/003-relecture-de-lt1-fuites-de-dependances-propres.md) (ancien amendement 4) : validé par DEC-231.
- 2026-11-20 : amendement [`004-ce-que-le-code-de-lt1-ecrit-en-plus-listes-du-mainteneur`](amendements/004-ce-que-le-code-de-lt1-ecrit-en-plus-listes-du-mainteneur.md) (ancien amendement 5) : validé par DEC-232.
- 2026-11-20 : amendement [`005-ce-que-le-code-de-lt2-ecrit-en-plus-tests-de-la-serie-format`](amendements/005-ce-que-le-code-de-lt2-ecrit-en-plus-tests-de-la-serie-format.md) (ancien amendement 6) : validé par DEC-233.
- 2026-11-20 : amendement [`006-conformite-de-lt2-statuts-fil-de-surveillance-fichiers`](amendements/006-conformite-de-lt2-statuts-fil-de-surveillance-fichiers.md) (ancien amendement 7) : validé par DEC-233.
- 2026-11-20 : amendement [`007-le-c-des-cibles-de-telephone-dans-la-ci`](amendements/007-le-c-des-cibles-de-telephone-dans-la-ci.md) (ancien amendement 8) : validé par DEC-233.
- 2026-11-20 : amendement [`008-la-passe-lt2b-le-c-des-telephones-et-la-partie-machine`](amendements/008-la-passe-lt2b-le-c-des-telephones-et-la-partie-machine.md) (ancien amendement 9) : validé par DEC-233.
- 2026-11-20 : amendement [`009-precisions-de-lt2b-c-compiler-missing-pression-thermique`](amendements/009-precisions-de-lt2b-c-compiler-missing-pression-thermique.md) (ancien amendement 10) : validé par DEC-233.
- 2026-11-20 : amendement [`010-pression-thermique-sous-linux-quel-point-compte`](amendements/010-pression-thermique-sous-linux-quel-point-compte.md) (ancien amendement 11) : validé par DEC-233.
- 2026-11-20 : amendement [`011-pression-thermique-sous-linux-quelle-zone-quel-seuil`](amendements/011-pression-thermique-sous-linux-quelle-zone-quel-seuil.md) (ancien amendement 12) : validé par DEC-233.
- 2026-11-23 : amendement [`012-le-code-propre-au-navigateur-la-condition-de-compilation`](amendements/012-le-code-propre-au-navigateur-la-condition-de-compilation.md) (ancien amendement 13) : validé par DEC-233.
- 2026-11-24 : amendement [`013-ce-que-le-code-de-lt3-commandes-dev-precise`](amendements/013-ce-que-le-code-de-lt3-commandes-dev-precise.md) (ancien amendement 14) : validé par DEC-233.
- 2026-11-26 : amendement [`014-ce-que-le-code-de-lt4-conformite-en-rust-precise`](amendements/014-ce-que-le-code-de-lt4-conformite-en-rust-precise.md) (ancien amendement 15) : validé par DEC-233.
- 2026-11-26 : amendement [`015-ce-que-le-code-de-lt5-valeurs-en-dur-couverture-des-reglages`](amendements/015-ce-que-le-code-de-lt5-valeurs-en-dur-couverture-des-reglages.md) (ancien amendement 16) : validé par DEC-233 et DEC-236.
- 2026-11-27 : amendement [`016-l-etape-web-target-une-crate-compilee-deux-fois`](amendements/016-l-etape-web-target-une-crate-compilee-deux-fois.md) (ancien amendement 17) : validé par DEC-233.
- 2026-11-28 : amendement [`017-essais-d-allocation-des-crates-frontiere-de-la-carte`](amendements/017-essais-d-allocation-des-crates-frontiere-de-la-carte.md) (ancien amendement 18) : validé par DEC-233.
- 2026-11-28 : amendement [`018-conformite-finale-de-lt5`](amendements/018-conformite-finale-de-lt5.md) (ancien amendement 19) : validé par DEC-233.
- 2026-11-28 : amendement [`019-lot-levee-tooling-refus-leves`](amendements/019-lot-levee-tooling-refus-leves.md) (ancien amendement 20) : validé par DEC-233.
- 2026-11-29 : amendement [`020-lot-levee-tooling-reprise-zero-refus-avec-le-defaut-etendu`](amendements/020-lot-levee-tooling-reprise-zero-refus-avec-le-defaut-etendu.md) (ancien amendement 21) : validé par DEC-233.
- 2026-11-29 : amendement [`021-l-etape-build-settings-bornes-des-reglages-de-build`](amendements/021-l-etape-build-settings-bornes-des-reglages-de-build.md) (ancien amendement 22) : validé par DEC-233.
- 2026-11-29 : amendement [`022-conformite-courte-de-levee-tooling`](amendements/022-conformite-courte-de-levee-tooling.md) (ancien amendement 23) : validé par DEC-233.
- 2026-11-29 : amendement [`023-retouches-de-levee-tooling-nombres-en-dur`](amendements/023-retouches-de-levee-tooling-nombres-en-dur.md) (ancien amendement 24) : validé par DEC-233.
- 2026-11-29 : amendement [`024-motifs-prepares-a-la-compilation-build-aux-bornes`](amendements/024-motifs-prepares-a-la-compilation-build-aux-bornes.md) (ancien amendement 25) : validé par DEC-233 et DEC-253.
- 2026-11-29 : amendement [`025-nombres-en-dur-des-bancs-reponse-du-mainteneur`](amendements/025-nombres-en-dur-des-bancs-reponse-du-mainteneur.md) (ancien amendement 26) : validé par DEC-254.
- 2026-11-29 : amendement [`026-relecture-complete-de-levee-tooling-premier-tour`](amendements/026-relecture-complete-de-levee-tooling-premier-tour.md) (ancien amendement 27) : validé par DEC-233.
- 2026-11-29 : amendement [`027-relecture-complete-de-levee-tooling-second-tour`](amendements/027-relecture-complete-de-levee-tooling-second-tour.md) (ancien amendement 28) : validé par DEC-233.
- 2026-11-29 : amendement [`028-conformite-finale-de-levee-tooling`](amendements/028-conformite-finale-de-levee-tooling.md) (ancien amendement 29) : validé par DEC-233.
- 2026-11-30 : amendement [`029-commandes-de-trace-du-profileur-et-mesures-demandees`](amendements/029-commandes-de-trace-du-profileur-et-mesures-demandees.md) (ancien amendement 30) : validé par DEC-233 après sa conformité.
- 2026-11-30 : amendement [`030-les-cibles-de-telephone-dev-target-check-apple-mobile`](amendements/030-les-cibles-de-telephone-dev-target-check-apple-mobile.md) (ancien amendement 31) : validé par DEC-233 après sa conformité.
- 2026-11-30 : amendement [`031-liaison-dynamique-en-developpement-et-ecarts-du-build`](amendements/031-liaison-dynamique-en-developpement-et-ecarts-du-build.md) (ancien amendement 32) : validé par DEC-233 après sa conformité.
- 2026-12-06 : amendement [`032-audit-des-macros-et-des-aides-d-outillage`](amendements/032-audit-des-macros-et-des-aides-d-outillage.md) (ancien amendement 33) : validé par DEC-233.
- 2026-12-08 : amendement [`033-mesure-incrementale-d-une-crate-feuille`](amendements/033-mesure-incrementale-d-une-crate-feuille.md) (ancien amendement 34) : validé par DEC-233.
- 2026-12-08 : amendement [`034-la-classe-de-service-d-un-fil-lue-une-fois-dans-bench-shared`](amendements/034-la-classe-de-service-d-un-fil-lue-une-fois-dans-bench-shared.md) (ancien amendement 35) : validé par l'agent qui conduit (DEC-233).
- 2026-12-08 : amendement [`035-les-cibles-de-telephone-la-liste-des-crates-ne-se-recopie`](amendements/035-les-cibles-de-telephone-la-liste-des-crates-ne-se-recopie.md) (ancien amendement 36) : validé par l'agent qui conduit (DEC-233).
- 2026-12-08 : amendement [`036-nombres-en-dur-des-exemples-et-des-bancs-levee-exemples`](amendements/036-nombres-en-dur-des-exemples-et-des-bancs-levee-exemples.md) (ancien amendement 37) : validé par l'agent qui conduit (DEC-233).
- 2026-12-08 : amendement [`037-bornes-des-reglages-de-build-precisions-de-build-aux-bornes`](amendements/037-bornes-des-reglages-de-build-precisions-de-build-aux-bornes.md) (ancien amendement 38) : validé par l'agent qui conduit (DEC-233).
- 2026-12-11 : amendement [`038-dev-bench-run-lancer-un-banc`](amendements/038-dev-bench-run-lancer-un-banc.md) (ancien amendement 39) : validé par l'agent qui conduit (DEC-233).
- 2026-12-11 : amendement [`039-bancs-communs-bench-shared-et-doublons-18-bancs`](amendements/039-bancs-communs-bench-shared-et-doublons-18-bancs.md) (ancien amendement 40) : décision du mainteneur, par questionnaire : « Valider ».
- 2026-12-12 : amendement [`040-dev-bench-run-sortie-perdue-sous-charge`](amendements/040-dev-bench-run-sortie-perdue-sous-charge.md) (ancien amendement 41) : validé par l'agent qui conduit (DEC-233).
- 2026-12-12 : amendement [`041-temps-limite-d-un-essai-l-essai-froid-reveille`](amendements/041-temps-limite-d-un-essai-l-essai-froid-reveille.md) (ancien amendement 42) : validé par l'agent qui conduit (DEC-233).
- 2026-12-12 : amendement [`042-arret-d-un-essai-l-heure-de-depart-du-programme`](amendements/042-arret-d-un-essai-l-heure-de-depart-du-programme.md) (ancien amendement 43) : décision du mainteneur, par questionnaire : « Valider ».
- 2026-12-13 : amendement [`043-l-essai-a-blanc-et-la-ligne-de-commande-de-l-outillage`](amendements/043-l-essai-a-blanc-et-la-ligne-de-commande-de-l-outillage.md) (ancien amendement 44) : validé par l'agent qui conduit (DEC-233).
- 2026-12-13 : amendement [`044-reglages-de-l-outillage-liste-lecture-et-ecriture`](amendements/044-reglages-de-l-outillage-liste-lecture-et-ecriture.md) (ancien amendement 45) : validé par l'agent qui conduit (DEC-233).
- 2026-12-13 : amendement [`045-preuve-que-test-support-n-entre-jamais-dans-le-livre`](amendements/045-preuve-que-test-support-n-entre-jamais-dans-le-livre.md) (ancien amendement 46) : validé par la session des doublons, mainteneur absent (DEC-090, DEC-233) ; à confirmer par le mainteneur à son retour.
- 2026-12-13 : amendement [`046-les-mots-de-l-outillage-pris-de-bench-runner`](amendements/046-les-mots-de-l-outillage-pris-de-bench-runner.md) (ancien amendement 47) : validé par la session des doublons, mainteneur absent (DEC-090, DEC-233) ; à confirmer par le mainteneur à son retour.
- 2026-12-13 : amendement [`047-les-arguments-de-la-machine-et-de-la-mesure-ecrits-une-fois`](amendements/047-les-arguments-de-la-machine-et-de-la-mesure-ecrits-une-fois.md) (ancien amendement 48) : validé par la session des doublons, mainteneur absent (DEC-090, DEC-233) ; à confirmer par le mainteneur à son retour.
- 2026-12-14 : amendement [`048-le-sceau-des-shaders-d-essai-dev-test-shaders-seal-la-cle`](amendements/048-le-sceau-des-shaders-d-essai-dev-test-shaders-seal-la-cle.md) (ancien amendement 49) : validé par l'agent qui conduit (DEC-233).
- 2026-12-14 : amendement [`049-ce-que-le-lot-outils-sceau-essai-a-trouve-en-codant-le-15-68`](amendements/049-ce-que-le-lot-outils-sceau-essai-a-trouve-en-codant-le-15-68.md) (ancien amendement 50) : validé par l'agent qui conduit (DEC-233).
- 2026-12-14 : amendement [`050-les-noms-du-format-d-un-projet-et-du-depot-ecrits-une-fois`](amendements/050-les-noms-du-format-d-un-projet-et-du-depot-ecrits-une-fois.md) (ancien amendement 51) : validé par la session des doublons, mainteneur absent (DEC-090, DEC-233) ; à confirmer par le mainteneur à son retour.
- 2026-12-14 : amendement [`051-la-suite-des-bancs-ecrite-une-fois-dans-bench-runner`](amendements/051-la-suite-des-bancs-ecrite-une-fois-dans-bench-runner.md) (ancien amendement 52) : validé par la session des doublons, mainteneur absent (DEC-090, DEC-233) ; à confirmer par le mainteneur à son retour.
- 2026-12-14 : amendement [`052-lancer-l-editeur-ou-un-exemple-avec-la-cle-de-la-machine-dev`](amendements/052-lancer-l-editeur-ou-un-exemple-avec-la-cle-de-la-machine-dev.md) (ancien amendement 53) : validé par l'agent qui conduit (DEC-233).
- 2026-12-14 : amendement [`053-le-dossier-de-build-la-sorte-d-un-programme-et-les-statuts`](amendements/053-le-dossier-de-build-la-sorte-d-un-programme-et-les-statuts.md) (ancien amendement 55) : validé par la session des doublons, mainteneur absent (DEC-090, DEC-233) ; à confirmer par le mainteneur à son retour.
- 2026-12-15 : amendement [`054-les-verrous-des-bancs-verifies-a-chaque-controle`](amendements/054-les-verrous-des-bancs-verifies-a-chaque-controle.md) (ancien amendement 56) : validé par la session des doublons, mainteneur absent (DEC-090, DEC-233) ; à confirmer par le mainteneur à son retour.
- 2026-12-15 : amendement [`055-les-crates-de-macros-ce-que-le-lot-p1-audit-macros-ecrit`](amendements/055-les-crates-de-macros-ce-que-le-lot-p1-audit-macros-ecrit.md) (ancien amendement 57) : validé par l'agent qui conduit (DEC-233).
- 2026-12-16 : amendement [`056-les-mots-repetes-de-l-outillage-ecrits-une-fois-xtask-src`](amendements/056-les-mots-repetes-de-l-outillage-ecrits-une-fois-xtask-src.md) (ancien amendement 58) : validé par le mainteneur, par questionnaire.
- 2026-12-16 : amendement [`057-les-pieces-que-chaque-expansion-ecrit-pareil-une-fois`](amendements/057-les-pieces-que-chaque-expansion-ecrit-pareil-une-fois.md) (ancien amendement 59) : validé par le mainteneur, par questionnaire.
- 2026-12-16 : amendement [`058-les-aides-des-essais-des-crates-de-macros-ecrites-une-fois`](amendements/058-les-aides-des-essais-des-crates-de-macros-ecrites-une-fois.md) (ancien amendement 60) : validé par le mainteneur, par questionnaire.

## Amendements

Les anciens amendements de cette spec (DEC-365) ne sont plus dans le dépôt. L'historique de git garde leur texte (commit `6e98e0341`). Leurs titres :

- [`001-corrections-de-la-pile-des-fichiers-de-lt1-et-de-dev-target`](amendements/001-corrections-de-la-pile-des-fichiers-de-lt1-et-de-dev-target.md)
- [`002-relecture-de-lt1-profiling-full-et-liste-de-l-analyse-web`](amendements/002-relecture-de-lt1-profiling-full-et-liste-de-l-analyse-web.md)
- [`003-relecture-de-lt1-fuites-de-dependances-propres`](amendements/003-relecture-de-lt1-fuites-de-dependances-propres.md)
- [`004-ce-que-le-code-de-lt1-ecrit-en-plus-listes-du-mainteneur`](amendements/004-ce-que-le-code-de-lt1-ecrit-en-plus-listes-du-mainteneur.md)
- [`005-ce-que-le-code-de-lt2-ecrit-en-plus-tests-de-la-serie-format`](amendements/005-ce-que-le-code-de-lt2-ecrit-en-plus-tests-de-la-serie-format.md)
- [`006-conformite-de-lt2-statuts-fil-de-surveillance-fichiers`](amendements/006-conformite-de-lt2-statuts-fil-de-surveillance-fichiers.md)
- [`007-le-c-des-cibles-de-telephone-dans-la-ci`](amendements/007-le-c-des-cibles-de-telephone-dans-la-ci.md)
- [`008-la-passe-lt2b-le-c-des-telephones-et-la-partie-machine`](amendements/008-la-passe-lt2b-le-c-des-telephones-et-la-partie-machine.md)
- [`009-precisions-de-lt2b-c-compiler-missing-pression-thermique`](amendements/009-precisions-de-lt2b-c-compiler-missing-pression-thermique.md)
- [`010-pression-thermique-sous-linux-quel-point-compte`](amendements/010-pression-thermique-sous-linux-quel-point-compte.md)
- [`011-pression-thermique-sous-linux-quelle-zone-quel-seuil`](amendements/011-pression-thermique-sous-linux-quelle-zone-quel-seuil.md)
- [`012-le-code-propre-au-navigateur-la-condition-de-compilation`](amendements/012-le-code-propre-au-navigateur-la-condition-de-compilation.md)
- [`013-ce-que-le-code-de-lt3-commandes-dev-precise`](amendements/013-ce-que-le-code-de-lt3-commandes-dev-precise.md)
- [`014-ce-que-le-code-de-lt4-conformite-en-rust-precise`](amendements/014-ce-que-le-code-de-lt4-conformite-en-rust-precise.md)
- [`015-ce-que-le-code-de-lt5-valeurs-en-dur-couverture-des-reglages`](amendements/015-ce-que-le-code-de-lt5-valeurs-en-dur-couverture-des-reglages.md)
- [`016-l-etape-web-target-une-crate-compilee-deux-fois`](amendements/016-l-etape-web-target-une-crate-compilee-deux-fois.md)
- [`017-essais-d-allocation-des-crates-frontiere-de-la-carte`](amendements/017-essais-d-allocation-des-crates-frontiere-de-la-carte.md)
- [`018-conformite-finale-de-lt5`](amendements/018-conformite-finale-de-lt5.md)
- [`019-lot-levee-tooling-refus-leves`](amendements/019-lot-levee-tooling-refus-leves.md)
- [`020-lot-levee-tooling-reprise-zero-refus-avec-le-defaut-etendu`](amendements/020-lot-levee-tooling-reprise-zero-refus-avec-le-defaut-etendu.md)
- [`021-l-etape-build-settings-bornes-des-reglages-de-build`](amendements/021-l-etape-build-settings-bornes-des-reglages-de-build.md)
- [`022-conformite-courte-de-levee-tooling`](amendements/022-conformite-courte-de-levee-tooling.md)
- [`023-retouches-de-levee-tooling-nombres-en-dur`](amendements/023-retouches-de-levee-tooling-nombres-en-dur.md)
- [`024-motifs-prepares-a-la-compilation-build-aux-bornes`](amendements/024-motifs-prepares-a-la-compilation-build-aux-bornes.md)
- [`025-nombres-en-dur-des-bancs-reponse-du-mainteneur`](amendements/025-nombres-en-dur-des-bancs-reponse-du-mainteneur.md)
- [`026-relecture-complete-de-levee-tooling-premier-tour`](amendements/026-relecture-complete-de-levee-tooling-premier-tour.md)
- [`027-relecture-complete-de-levee-tooling-second-tour`](amendements/027-relecture-complete-de-levee-tooling-second-tour.md)
- [`028-conformite-finale-de-levee-tooling`](amendements/028-conformite-finale-de-levee-tooling.md)
- [`029-commandes-de-trace-du-profileur-et-mesures-demandees`](amendements/029-commandes-de-trace-du-profileur-et-mesures-demandees.md)
- [`030-les-cibles-de-telephone-dev-target-check-apple-mobile`](amendements/030-les-cibles-de-telephone-dev-target-check-apple-mobile.md)
- [`031-liaison-dynamique-en-developpement-et-ecarts-du-build`](amendements/031-liaison-dynamique-en-developpement-et-ecarts-du-build.md)
- [`032-audit-des-macros-et-des-aides-d-outillage`](amendements/032-audit-des-macros-et-des-aides-d-outillage.md)
- [`033-mesure-incrementale-d-une-crate-feuille`](amendements/033-mesure-incrementale-d-une-crate-feuille.md)
- [`034-la-classe-de-service-d-un-fil-lue-une-fois-dans-bench-shared`](amendements/034-la-classe-de-service-d-un-fil-lue-une-fois-dans-bench-shared.md)
- [`035-les-cibles-de-telephone-la-liste-des-crates-ne-se-recopie`](amendements/035-les-cibles-de-telephone-la-liste-des-crates-ne-se-recopie.md)
- [`036-nombres-en-dur-des-exemples-et-des-bancs-levee-exemples`](amendements/036-nombres-en-dur-des-exemples-et-des-bancs-levee-exemples.md)
- [`037-bornes-des-reglages-de-build-precisions-de-build-aux-bornes`](amendements/037-bornes-des-reglages-de-build-precisions-de-build-aux-bornes.md)
- [`038-dev-bench-run-lancer-un-banc`](amendements/038-dev-bench-run-lancer-un-banc.md)
- [`039-bancs-communs-bench-shared-et-doublons-18-bancs`](amendements/039-bancs-communs-bench-shared-et-doublons-18-bancs.md)
- [`040-dev-bench-run-sortie-perdue-sous-charge`](amendements/040-dev-bench-run-sortie-perdue-sous-charge.md)
- [`041-temps-limite-d-un-essai-l-essai-froid-reveille`](amendements/041-temps-limite-d-un-essai-l-essai-froid-reveille.md)
- [`042-arret-d-un-essai-l-heure-de-depart-du-programme`](amendements/042-arret-d-un-essai-l-heure-de-depart-du-programme.md)
- [`043-l-essai-a-blanc-et-la-ligne-de-commande-de-l-outillage`](amendements/043-l-essai-a-blanc-et-la-ligne-de-commande-de-l-outillage.md)
- [`044-reglages-de-l-outillage-liste-lecture-et-ecriture`](amendements/044-reglages-de-l-outillage-liste-lecture-et-ecriture.md)
- [`045-preuve-que-test-support-n-entre-jamais-dans-le-livre`](amendements/045-preuve-que-test-support-n-entre-jamais-dans-le-livre.md)
- [`046-les-mots-de-l-outillage-pris-de-bench-runner`](amendements/046-les-mots-de-l-outillage-pris-de-bench-runner.md)
- [`047-les-arguments-de-la-machine-et-de-la-mesure-ecrits-une-fois`](amendements/047-les-arguments-de-la-machine-et-de-la-mesure-ecrits-une-fois.md)
- [`048-le-sceau-des-shaders-d-essai-dev-test-shaders-seal-la-cle`](amendements/048-le-sceau-des-shaders-d-essai-dev-test-shaders-seal-la-cle.md)
- [`049-ce-que-le-lot-outils-sceau-essai-a-trouve-en-codant-le-15-68`](amendements/049-ce-que-le-lot-outils-sceau-essai-a-trouve-en-codant-le-15-68.md)
- [`050-les-noms-du-format-d-un-projet-et-du-depot-ecrits-une-fois`](amendements/050-les-noms-du-format-d-un-projet-et-du-depot-ecrits-une-fois.md)
- [`051-la-suite-des-bancs-ecrite-une-fois-dans-bench-runner`](amendements/051-la-suite-des-bancs-ecrite-une-fois-dans-bench-runner.md)
- [`052-lancer-l-editeur-ou-un-exemple-avec-la-cle-de-la-machine-dev`](amendements/052-lancer-l-editeur-ou-un-exemple-avec-la-cle-de-la-machine-dev.md)
- [`053-le-dossier-de-build-la-sorte-d-un-programme-et-les-statuts`](amendements/053-le-dossier-de-build-la-sorte-d-un-programme-et-les-statuts.md)
- [`054-les-verrous-des-bancs-verifies-a-chaque-controle`](amendements/054-les-verrous-des-bancs-verifies-a-chaque-controle.md)
- [`055-les-crates-de-macros-ce-que-le-lot-p1-audit-macros-ecrit`](amendements/055-les-crates-de-macros-ce-que-le-lot-p1-audit-macros-ecrit.md)
- [`056-les-mots-repetes-de-l-outillage-ecrits-une-fois-xtask-src`](amendements/056-les-mots-repetes-de-l-outillage-ecrits-une-fois-xtask-src.md)
- [`057-les-pieces-que-chaque-expansion-ecrit-pareil-une-fois`](amendements/057-les-pieces-que-chaque-expansion-ecrit-pareil-une-fois.md)
- [`058-les-aides-des-essais-des-crates-de-macros-ecrites-une-fois`](amendements/058-les-aides-des-essais-des-crates-de-macros-ecrites-une-fois.md)
