# Banc — prep-memoire

Banc préparatoire de P1 (`docs/regles/03-techniques-de-pointe.md`, « Mesurer avant la
porte »), demandé par l'architecte de `docs/design/core.md` le 2026-11-17
(`docs/plan/P1-bancs-preparatoires/core.md`, « Banc 2 »). Il mesure ce que coûtent le Rust
sûr et les bibliothèques éprouvées sous `t3dd_alloc`, `t3dd_base`, `t3dd_collections` et
`t3dd_journal` ; il ne contient aucune logique du moteur et n'entre dans aucune crate.

| | |
|---|---|
| **Critères couverts** | aucun critère chiffré ; questions Q-A1 à Q-A4, Q-B1 à Q-B3, Q-C1, Q-C2, Q-D1, Q-D2, Q-E1, Q-E2, Q-F1, Q-G1 de `core.md` (`[à mesurer : banc préparatoire prep-memoire]`) |
| **Chantier d'introduction** | P1 |
| **Commande** | depuis la racine du dépôt : `cargo run --manifest-path bench/prep-memoire/Cargo.toml --target-dir target/bench/prep-memoire --` ; sur une machine qui travaille à côté (DEC-103), voir « Mesurer tout de suite sur une machine chargée » |
| **Sortie** | `bench/resultats/P1/prep-memoire.json` ; sorties brutes (logs des builds, paramètres et JSON de chaque lancement, tous les échantillons) dans `bench/resultats/brut/prep-memoire/<date>/`, ignoré par git |
| **Durée** | estimée, pas encore mesurée : environ 4 min de builds, 1 min de pause, l'attente réglée (0 à 10 min), puis **45 à 60 min de mesure** (voir « Durée ») |

**Résultats : pas encore mesurés.** Aucun chiffre de ce banc n'est publié avant la mesure
réelle, lancée après la relecture complète du code (DEC-078).

## Ce que le banc mesure

Sept parties, celles de la demande :

| Partie | Ce qui se mesure | Questions |
|--------|------------------|-----------|
| A | cinq allocateurs globaux (système, mimalloc 3, mimalloc 2, snmalloc, jemalloc) sous six charges | Q-A1 à Q-A4 |
| B | les arènes de tâche (`bumpalo`, `bumpalo-herd`, `bump-scope`, `blink-alloc`) face au tas et à un tampon qui garde sa capacité | Q-B1 à Q-B3 |
| C | les pools à handles générationnels (`slotmap`, `slab`, `thunderdome`) face à deux témoins en Rust sûr, à plat et par blocs | Q-C1, Q-C2 |
| D | l'horloge (`std` face à `quanta`) ; une lecture de la pression mémoire par `sysctl` | Q-D1, Q-D2 |
| E | trois allocateurs de comptage (`cap`, `stats_alloc`, `allocation-counter`) : surcoût et exactitude | Q-E1, Q-E2 |
| F | trois tables de hachage | Q-F1 |
| G | un anneau `rtrb` par écrivain face à une `ArrayQueue` partagée, pour le journal | Q-G1 |

Il ne mesure pas : du code du moteur (aucun n'existe), une autre machine que la machine de
référence, Linux ni Windows (la demande les écarte), le temps de compilation des
candidates, ni l'allocateur du système réglé autrement que par défaut.

### Candidates

Versions de la demande, épinglées (`=`) dans `kernels/Cargo.toml` et figées par
`kernels/Cargo.lock` ; licences contrôlées par `cargo deny` avec le `deny.toml` de la racine,
toutes features comprises (licences, interdits et sources : ok). `cargo deny` lit la
licence que déclare chaque crate, pas celle du code C qu'elle embarque et compile. Celle-ci,
relue pour ce banc, est dans la liste blanche : MIT pour mimalloc 2 et 3 et BSD-2-Clause
pour jemalloc (fichiers de licence de la copie embarquée) ; MIT pour snmalloc, dont la
crate est publiée depuis le dépôt même de la bibliothèque (sa copie embarquée n'a pas de
fichier de licence). Les versions et licences résolues sont écrites dans
le résultat (`result.resolved_versions`).

| Partie | Candidate | Version | Options |
|--------|-----------|---------|---------|
| A | allocateur du système (macOS) | — | aucune ; la table des zones `malloc` du processus est relevée par `vmmap --summary` (voir « Ce que le système donne ») |
| A | `mimalloc` (mimalloc 3.3.2 embarquée) | 0.1.52 | `default-features = false`, `extended` (déclare seulement `version` et `stats_json` côté Rust : la bibliothèque C se construit à l'identique) |
| A | `mimalloc` version 2 (2.3.2 embarquée) | 0.1.52 | `v2`, `extended` (pour `version`) |
| A | `snmalloc-rs` (référence) | 0.7.6 | défaut (construit par `cmake`) |
| A | `tikv-jemallocator` (référence) | 0.7.0 | défaut |
| A2, G | `crossbeam-queue` | 0.3.14 | défaut |
| B | `bumpalo` | 3.20.4 | `collections` |
| B | `bumpalo-herd` | 0.1.3 | défaut |
| B | `bump-scope` | 2.4.1 | défaut ; mesurée deux fois : `Bump` possédée par le thread (`bump-scope`) et `BumpPool` partagée (`bump-scope-pool`) |
| B | `blink-alloc` | 0.4.0 | `sync` : `SyncBlinkAlloc` partagée, une `LocalBlinkAlloc` par thread et par frame, sous un `Blink` |
| C | `slotmap` | 1.1.1 | défaut ; `SlotMap` (`slotmap`) et `DenseSlotMap` (`slotmap-dense`) |
| C | `slab` | 0.4.12 | défaut |
| C | `thunderdome` | 0.6.1 | défaut |
| D | `quanta` | 0.13.0 | `default-features = false` |
| D | `sysctl` | 0.7.1 | défaut |
| E | `cap` | 0.1.2 | `stats`, autour de mimalloc 3 |
| E | `stats_alloc` | 0.1.10 | `INSTRUMENTED_SYSTEM` (autour de l'allocateur du système) |
| E | `allocation-counter` | 0.8.1 | défaut (déclare lui-même l'allocateur global, autour de celui du système) |
| F | `hashbrown` | 0.17.1 | défaut (`foldhash`) |
| F | `rustc-hash` | 2.1.3 | défaut (`FxBuildHasher`, sous `hashbrown`) |
| G | `rtrb` | 0.4.1 | défaut |
| relevés | `libproc` | 0.15.0 | défaut ; `pidrusage` (empreinte `phys_footprint`, pic de l'empreinte), `pidinfo` (nombre de threads). Son build passe par `bindgen`, qui demande `libclang` (présent avec les outils de Xcode) |
| relevés | `memory-stats` | 1.2.0 | défaut ; mémoire résidente (`resident_size`) |

Témoins écrits par le banc (boucles de référence, aucune logique du moteur) : les deux
pools de la partie C (`kernels/src/pools.rs`, voir « Ce qui manque, ou diffère de la
demande »), le tas (`heap-box`) et la capacité gardée (`kept-capacity`) de la partie B.

## Charge, partie par partie

Toutes les valeurs de comportement sont des réglages (voir « Réglages ») ; les nombres
ci-dessous sont leurs défauts. « Sur tous les lancements » : la valeur est répartie entre
les `T3DD_PREP_MEMOIRE_RUNS` lancements d'un build.

### Partie A — allocateur global

Chaque allocateur est un **build à part** (l'allocateur global se choisit à la
compilation, par une feature de `kernels/Cargo.toml`). A1 à A4 tournent à 1, 4, 8 et
12 threads indépendants.

| # | Charge | Échantillon |
|---|--------|-------------|
| A1 | par thread, des lots de 1 000 allocations de 16, 64, 256 ou 1 024 octets (chacune touchée par une écriture), puis leur libération en ordre inverse (`reverse`) ou dans l'ordre (`same`) | lots répétés pendant au moins 10 ms ; ns par paire allocation + libération |
| A2 | 1 et 4 paires producteur → consommateur : le producteur alloue (mêmes tailles que A1), passe le bloc par une `ArrayQueue` bornée (1 024 places) **à lui**, le consommateur le libère ; 2 et 8 threads | temps du consommateur pour recevoir et libérer 10 000 blocs, ÷ 10 000 ; 3 échantillons d'échauffement écartés |
| A3 | par thread, un `Vec<u8>` qui croît par ajouts de 4 Kio jusqu'à 256 Kio, 4 Mio et 64 Mio, puis est libéré ; et une allocation de 120 Kio puis de 136 Kio à chaque cycle, chacune remplie (autour du seuil de 128 Kio, `MEM-F11`) ; 1 000 cycles par thread sur tous les lancements, 3 cycles d'échauffement par tour | un cycle d'un thread, en µs ; l'empreinte du processus relevée par le thread 0 quand son tampon est plein (hors du temps du cycle), et après chaque tour |
| A4 | A3 en gardant la capacité (`clear()`) : le témoin « rien ne se rend » | idem |
| A5 | dans un processus neuf : allouer 1 Gio en blocs de 64 Kio, chacun rempli, tout libérer, puis relever l'empreinte (`phys_footprint`, par `libproc`) et la mémoire résidente (`memory-stats`) à 0, 10, 100 ms, 1 s et 5 s après la libération ; en deux modes : `idle` (le processus dort entre les relevés) et `active` (il alloue et libère un bloc de 64 octets toutes les 1 ms, comme un programme qui tourne) ; 10 processus par mode et par allocateur, sur tous les lancements | Mio rendus et part rendue, par grandeur et par instant |
| A6 | au tout début de `main`, avant de lire les paramètres : l'empreinte et la mémoire résidente, le temps de la première allocation de 16 octets puis d'une de 1 Mio ; relevé dans chaque processus de A5 | µs, Mio |

Pourquoi deux modes en A5 : mimalloc ne purge que lorsqu'il est appelé (il n'a pas de thread
de fond) ; un processus qui dort après la libération ne rendrait rien, quel que soit le délai
de purge. Le moteur, lui, alloue à chaque frame : le mode `active` en est l'image, le mode
`idle` dit ce qui se passe quand il s'endort (`frame.md` Q2).

Les comptes « par frame » de A3 au sens de `MEM-F11` (appels au système) ne se lisent pas
sans outil du système ; le banc publie le temps par cycle, qui les contient, et l'empreinte.

### Partie B — arènes de tâche

Sur mimalloc 3. Une frame, sur chaque thread : K objets de S octets (K ∈ {1 000, 100 000},
S ∈ {16, 64, 256} ; un objet est `[u64; S/8]`, écrit en entier), puis 16 tranches de 1 à
4 Kio (longueurs régulièrement espacées) et une tranche de 1 Mio, remplies d'un octet non
nul ; puis la remise à zéro. 1 000 frames sur tous les lancements, 20 d'échauffement par
tour ; 1, 4 et 8 threads. Des barrières ouvrent et ferment chaque frame sur tous les
threads, comme une frame du moteur ; le temps n'en compte aucune.

| Candidate | Forme | Remise à zéro |
|-----------|-------|---------------|
| `bumpalo` | une `Bump` par thread, possédée par sa boucle | `reset` par son thread |
| `bump-scope` | une `Bump` par thread | `reset` par son thread |
| `bumpalo-herd` | un `Herd` partagé ; chaque thread prend un membre (`get`) par frame | `reset` par le thread 0, une fois les membres rendus |
| `bump-scope-pool` | un `BumpPool` partagé ; un `get` par thread et par frame | `reset` par le thread 0 |
| `blink-alloc` | une `SyncBlinkAlloc` partagée ; une `LocalBlinkAlloc` par thread et par frame | `reset` par le thread 0 |
| `heap-box` (témoin « tas ») | une `Box` par objet, une `Box<[u8]>` par tranche, gardées dans des `Vec` par thread | `clear()` des `Vec` (libère tout) |
| `kept-capacity` (témoin « capacité gardée ») | un `Vec<Obj>` par thread, un `Vec<u8>` pour les tranches | `clear()` |

Les arènes partagées passent derrière un `RwLock` : chaque frame le lit, la remise à zéro
l'écrit, hors de tout temps mesuré. Les tranches de `blink-alloc` se remplissent par
`emplace_no_drop().from_iter(repeat_n(…))` : sa seule façon sûre d'allouer une tranche
remplie ; les autres remplissent par leur fonction de remplissage. L'écart entre ces deux
façons pèse sur `slices_us_per_frame`, pas sur `ns_per_object`.

Le nombre d'allocations du tas global par frame se compte dans les **builds de comptage**
(partie E), pas dans le build chronométré : `allocation-counter` par thread (exact même quand
d'autres threads allouent), `stats_alloc` et `cap` pour tout le processus. 100 frames sur tous
les lancements, après le même échauffement.

### Partie C — pools à handles générationnels

Sur mimalloc 3. T de 16, 64 et 256 octets, N ∈ {1 024, 65 536, 1 048 576}. Une séquence sur
un pool neuf, sans réservation : insérer N ; lire par handle valide dans un ordre aléatoire ;
retirer la moitié au hasard ; lire par ces handles périmés (emplacements libres) ;
parcourir les vivants ; réinsérer N/2 ; relire les handles périmés (emplacements
réutilisés). Un échantillon : des séquences répétées pendant au moins 10 ms ; ns par
opération, opération par opération. Puis un remplissage d'un pool neuf, une insertion
chronométrée à la fois : la pire insertion, la pire de celles qui ont fait grandir le pool
(µs, **au moment où elle arrive**, Q-C2), le nombre de croissances. Les ordres sont tirés
une fois par N, les mêmes pour toutes les candidates. Chaque séquence vérifie ce que le
pool rend (somme des lectures, aucun handle périmé ne trouve de valeur avant réutilisation) ;
une réponse fausse arrête le banc. `slab`, sans générations, trouve une valeur par un
handle périmé une fois l'emplacement réutilisé : c'est compté
(`stale_handles_answered_after_reuse`), pas une erreur.

Le témoin par blocs prend la plus grande puissance de deux d'emplacements qui tient dans
64 Kio, et réserve sa table de blocs pour le plus grand N à la création.

### Partie D — horloge et pression mémoire

D1 : `std::time::Instant::now()` face à `quanta::Instant::now()`, ns par appel (1 000 appels
par pas, des pas pendant au moins 10 ms) ; puis 10⁸ appels de chaque horloge sur tous les
lancements, répartis sur 8 threads, chacun comptant les lectures inférieures à sa
précédente. Le nombre de threads du processus est relevé avant et après le premier appel de
`quanta` : cette mesure passe en premier dans son processus, avant tout autre thread.

D2 : `sysctl::Ctl::new("kern.memorystatus_vm_pressure_level")` une fois, puis `value()` ;
µs par lecture dans le build chronométré, allocations et octets par lecture dans les
builds de comptage (1 000 lectures, après autant d'échauffement).

### Partie E — allocateurs de comptage

Trois builds : `count-cap` (`cap` autour de mimalloc 3), `count-stats-alloc` et
`count-allocation-counter` (tous deux autour de l'allocateur du système : sur Rust stable,
`stats_alloc` n'a de constructeur utilisable dans un `static` que pour lui, et
`allocation-counter` déclare lui-même son allocateur global, autour de celui du système).

- **Surcoût** : A1 tourne dans chaque build de comptage à 1 et 8 threads ; la commande le
  compare à A1 du build de l'allocateur enveloppé (mimalloc 3 pour `cap`, le système pour
  les deux autres).
- **Exactitude** : un travail connu sur le thread principal — 1 000 blocs de tailles
  connues alloués puis libérés, puis un `Vec<u8>` qui croît octet par octet jusqu'à 1 Mio,
  dont chaque changement de capacité est relevé (le premier est une allocation, les autres
  des réallocations). Compté seul, puis pendant que 7 autres threads allouent et libèrent
  sans pause. Le compteur est exact s'il avance de ce que sa bibliothèque documente :
  - `stats_alloc` : allocations, réallocations et libérations au nombre près, octets =
    ceux des allocations + ce que chaque réallocation ajoute ;
  - `cap` : octets = ceux des allocations + la nouvelle taille de chaque réallocation ;
  - `allocation-counter` : allocations = allocations + réallocations (la réallocation par
    défaut du trait alloue, copie, libère), octets = ceux des allocations + la nouvelle
    taille de chaque réallocation.

  `stats_alloc` et `cap` comptent tout le processus : parmi d'autres threads, ils ne peuvent
  pas être exacts pour le seul thread mesuré, et le résultat le montre.

### Partie F — tables de hachage

Sur mimalloc 3. `hashbrown` (`foldhash`), `std::collections::HashMap` (SipHash 1-3, graine
aléatoire), `hashbrown` + `rustc_hash::FxBuildHasher`. Clés `u64` et clés de 32 octets
(`[u8; 32]`), N ∈ {1 024, 1 048 576}, tirées distinctes à graine fixe ; valeurs `u64`. Une
séquence : une table neuve remplie des N clés (sans réservation : sa croissance compte dans
l'insertion), puis les N clés cherchées dans un ordre mélangé (réussites), puis N clés
absentes (échecs) ; chaque séquence vérifie ses comptes. Un échantillon : des séquences
pendant au moins 10 ms ; ns par opération.

### Partie G — anneau par thread ou file partagée

Sur mimalloc 3. Des enregistrements de 128 octets (la taille du format du journal, `core.md`
§3.5 : une constante de la charge, le type étant dimensionné à la compilation) écrits par 1,
4, 8 et 12 threads pendant 1 s, aussi vite que possible, et lus par un seul thread qui
visite les files sans pause, puis les vide une fois tous les écrivains finis.

- `rtrb-ring-per-writer` : un anneau de 4 096 enregistrements par écrivain ; plein, il
  refuse (l'enregistrement est perdu par l'écrivain) ;
- `crossbeam-shared-queue` : **une** `ArrayQueue` de 4 096 × écrivains places (la même
  capacité totale) ; pleine, `force_push` écrase le plus ancien (perdu).

Chaque écriture est chronométrée seule (deux lectures de l'horloge autour), dans un
histogramme (exact sous 1 024 ns, puis 64 cases par puissance de deux : pas relatif sous
1,6 %). Le coût des deux lectures de l'horloge est mesuré à part (`G-clock`), pour être lu
en regard. Mesures : ns par écriture (médiane, quartiles, 99e centile), part perdue, débit
du lecteur.

À 12 écrivains, le lecteur fait un treizième thread sur une machine à 12 cœurs.

## Protocole

- **Où vit le banc.** Deux projets Cargo autonomes, chacun avec sa table `[workspace]`, hors
  du workspace du moteur, et `bench/shared/`, dont ils dépendent :
  - `bench/prep-memoire/` : la commande, qui ne dépend que de `bench/shared/` et de
    `serde_json`. Elle porte tous les réglages et leurs défauts.
  - `bench/prep-memoire/kernels/` : les charges et les candidates, construites une fois par
    allocateur ; elles reçoivent leurs réglages de la commande (un fichier JSON par
    lancement, dans le dossier brut).
  Chacun porte les lints du workspace (`unsafe_code = "forbid"`), son `Cargo.lock` est
  committé, et l'étape `tools/check.sh bench` le contrôle (format, lints, tests, licences).
  **Ce contrôle ne voit que les features par défaut des charges** (l'allocateur du
  système) ; le code des autres builds passe `clippy` à chaque build du banc, et a été
  vérifié à la main, build par build (`cargo clippy --all-targets --features <build> --
  -D warnings`, sans avertissement), au moment de ce lot.
- **Aucun `unsafe` chez nous.** Déclarer un allocateur global
  (`#[global_allocator] static …`) est du code sûr : chaque bibliothèque implémente elle-même
  le trait. `forbid(unsafe_code)` le confirme à chaque build.
- **Huit builds**, chacun dans son dossier (`target/bench/prep-memoire-kernels/<build>`),
  pour que les features ne s'unifient pas :

  | Build | Allocateur global | Parties |
  |-------|-------------------|---------|
  | `system` | système | A1 à A6 |
  | `mimalloc3` | mimalloc 3 | A1 à A6, B, C, D1, D2, F, G |
  | `mimalloc2` | mimalloc 2 | A1 à A6 |
  | `snmalloc` | snmalloc | A1 à A6 |
  | `jemalloc` | jemalloc | A1 à A6 |
  | `count-cap` | `cap` autour de mimalloc 3 | A1 (1 et 8 threads), B (comptes), D2 (comptes), E |
  | `count-stats-alloc` | `stats_alloc` autour du système | idem |
  | `count-allocation-counter` | `allocation-counter` autour du système | idem |

  `T3DD_PREP_MEMOIRE_VARIANTS` choisit les builds, `T3DD_PREP_MEMOIRE_PARTS` les parties
  (toutes par défaut).
- **Build.** Profil `release` du moteur redit dans `kernels/Cargo.toml` et redit à chaque
  build par `--config` (`opt-level=3`, `lto="fat"`, `codegen-units=1`, `panic="abort"`,
  `debug-assertions=false`, `overflow-checks=false`, `incremental=false`) ; un test exige
  chaque clé du manifeste dans ces `--config`, sauf `strip`, écartée comme dans `prep-maths`
  (elle ne change aucune instruction mesurée). Niveau de CPU `apple-m2` par `--config
  'target.aarch64-apple-darwin.rustflags=["-C","target-cpu=apple-m2"]'`, comme
  `prep-maths`. Sans instrumentation (DEC-094). Ce que ces `--config` ne couvrent pas (un
  fichier de configuration de Cargo hors du dépôt qui ajouterait des `rustflags`, changerait
  `rustc` ou un profil par paquet) est décrit dans la fiche de `prep-maths` et vaut ici. Les
  bibliothèques C (mimalloc, snmalloc, jemalloc) sont compilées par leurs scripts de build,
  avec le compilateur C du système ; sa version et celle de `cmake` sont relevées
  (`result.toolchain`).
- **Après chaque build**, la commande demande au programme ce qu'il est (`--describe`) :
  son allocateur, la version majeure de mimalloc qu'il exécute (3 pour `mimalloc3` et
  `count-cap`, 2 pour `mimalloc2`, aucune ailleurs), les extensions d'`apple-m2` (`bf16`,
  `i8mm`), aucune assertion de débogage ; sinon le lancement s'arrête (sortie 1). La
  réponse, avec la table des zones `malloc`, est écrite dans le résultat
  (`result.builds[].described`).
- **Environnement.** À chaque lancement, essai compris, avant le verrou et le premier
  build, la commande refuse (sortie 2) une variable qui changerait un build ou un
  allocateur : celles de `prep-maths` (`RUSTFLAGS`, `CARGO_ENCODED_RUSTFLAGS`, `RUSTC` et
  ses enveloppes, `RUSTC_BOOTSTRAP`, `CARGO_INCREMENTAL`, toute `CARGO_BUILD_*`,
  `CARGO_PROFILE_*`, `CARGO_TARGET_*`, `CARGO_UNSTABLE_*`) ; les outils C et leurs options
  (`AR`, `CC`, `CFLAGS`, `CXX`, `CXXFLAGS`, `CPPFLAGS`, `LDFLAGS`, `TARGET_*` de `cc`,
  `CRATE_CC_NO_DEFAULTS`, et toute `CC_*`, `CXX_*`, `CFLAGS_*`, `CXXFLAGS_*`, `AR_*`,
  `HOST_*`, `CMAKE_*`, `JEMALLOC_*`) ; les options lues par un allocateur en marche
  (`MIMALLOC_*`, `SNMALLOC_*`, `MALLOC_CONF`, `_RJEM_MALLOC_CONF`, toute `Malloc*` de
  l'allocateur de macOS, `DYLD_INSERT_LIBRARIES`, `DYLD_LIBRARY_PATH`). Elle relève
  `CARGO_HOME`, `DEVELOPER_DIR`, `MACOSX_DEPLOYMENT_TARGET`, `SDKROOT`, `RUSTUP_TOOLCHAIN`,
  `CI`, `MAKEFLAGS`, `CARGO_MAKEFLAGS` (`bench_settings.build_environment`). Un test
  compare ces listes à celles de `xtask/src/provenance.rs`.
- **Lancements alternés.** Chaque build est lancé `T3DD_PREP_MEMOIRE_RUNS` fois (3), les
  builds à tour de rôle dans un ordre décalé à chaque tour ; les échantillons, cycles et
  frames « sur tous les lancements » y sont répartis, et les statistiques portent sur
  l'ensemble. Les processus neufs de A5 suivent le lancement principal de leur build, les
  deux modes en alternance. Les conditions de la machine sont relevées après chaque
  lancement (`result.launches`).
- **Dans un lancement**, les cas d'une partie sont mesurés **en tours**
  (`T3DD_PREP_MEMOIRE_ROUNDS`, 2) : à chaque tour, chaque cas une fois, dans un ordre mélangé
  à partir de la graine ; chaque cas s'échauffe à chaque tour (`T3DD_PREP_MEMOIRE_WARMUP_MS`,
  100 ms, ou les cycles et frames d'échauffement de A3 et B). Les candidates d'une même
  partie (B, C, D, F, G) alternent ainsi dans le même processus ; les allocateurs de la
  partie A, qui sont des builds, alternent entre processus, comme Q-M5 et Q-M6 de
  `prep-maths` : ces comparaisons-là restent plus exposées au bruit.
- **Échantillons.** `T3DD_PREP_MEMOIRE_SAMPLES` (21, au moins 10 pour une mesure) par cas,
  **et par thread** pour une charge à plusieurs threads, sur tous les lancements ; un
  échantillon borné par le temps dure au moins `T3DD_PREP_MEMOIRE_SAMPLE_MS` (10 ms).
  Statistique : médiane, quartiles (interpolés entre rangs voisins), écart interquartile,
  99e centile, extrêmes ; jamais le meilleur essai. Un relevé qui a échoué (`null`) est
  compté à part (`failed_readings`), jamais pris pour un zéro.
- **Règle « dans le bruit »** (celle de la demande) : un écart entre deux médianes ne se lit
  que s'il dépasse deux fois le plus grand des deux écarts interquartiles ; sinon
  `in the noise`. Le banc calcule les comparaisons que lisent les questions
  (`result.comparisons`), toujours entre cas de mêmes paramètres, avec les médianes, leur
  rapport, les 99e centiles et le verdict ; il n'applique pas les seuils de décision (10 %,
  20 %, 90 %…) : c'est le design qui les lit. Ce qui n'est pas une comparaison de deux
  médianes (A5, A6, comptes de B, exactitude de E, pertes de G…) est rassemblé par question
  dans `result.readings`.
- **Un seul cœur performance, une classe de qualité de service : non demandés.** Comme
  `prep-maths` : il faudrait un appel au système (`pthread_set_qos_class_self_np`), donc
  du code `unsafe` ou une dépendance de plus. Les threads gardent la classe par défaut d'un
  programme lancé du terminal. À 12 threads (et 13 en G), des threads tombent forcément sur
  les 4 cœurs efficacité : c'est ce que mesure la demande à ce nombre de threads.
- **Cadre de mesure : diffère de la demande**, pour les raisons données dans la fiche de
  `prep-maths` (alternance des cas dans un processus, échantillons répartis sur des
  processus alternés, contrôles des résultats dans le même JSON), et ici en plus : les
  charges à plusieurs threads synchronisés par barrières, les processus neufs de A5, les
  allocateurs globaux par build. Les comptes d'allocations que `divan` aurait donnés
  viennent des trois allocateurs de comptage de la partie E.

### Ce que le système donne (Q-A1)

L'implémentation de `malloc` que macOS donne au processus ne se lit par aucune interface
sûre. Le banc relève, sans `unsafe`, la table des zones `malloc` du processus par
`/usr/bin/vmmap --summary <pid>` (section `MALLOC ZONE`), après quelques allocations de
chaque classe de taille, dans chaque build (`result.builds[].described.malloc_zones`).
Le nom des zones (`DefaultMallocZone`, et selon le système une zone « nano » ou « xzone »)
dit laquelle sert ; sous un allocateur Rust, elle ne montre que ce que le système alloue
pour lui-même.

## Réglages

Le banc ne fait tourner aucun code du moteur : aucun réglage du moteur ne s'applique, et
aucun niveau de rendu. Ses propres réglages, chacun avec un défaut, tous lus et vérifiés
avant le verrou et le premier build ; les variables `T3DD_*` posées sont écrites dans le
résultat (`environment`), les valeurs effectives aussi (`bench_settings`). Une liste se
donne séparée par des virgules.

| Réglage | Défaut | Rôle |
|---------|--------|------|
| `T3DD_PREP_MEMOIRE_VARIANTS` | les huit | builds à construire et lancer |
| `T3DD_PREP_MEMOIRE_PARTS` | toutes | parties (`A1`…`A6`, `B`, `C`, `D1`, `D2`, `E`, `F`, `G`) ; `A5` ou `A6` lance les processus neufs, qui relèvent les deux |
| `T3DD_PREP_MEMOIRE_RUNS` | 3 | lancements de chaque build, alternés ; au plus `A5_PROCESSES`, et `RUNS × ROUNDS` au plus `SAMPLES` |
| `T3DD_PREP_MEMOIRE_SAMPLES` | 21 | échantillons par cas (et par thread) sur tous les lancements ; au moins 10 hors essai |
| `T3DD_PREP_MEMOIRE_ROUNDS` | 2 | tours qui alternent les cas d'une partie dans un lancement |
| `T3DD_PREP_MEMOIRE_SAMPLE_MS` | 10 | durée minimale d'un échantillon borné par le temps, en ms |
| `T3DD_PREP_MEMOIRE_WARMUP_MS` | 100 | échauffement d'un cas à chaque tour, en ms |
| `T3DD_PREP_MEMOIRE_SEED` | 20261117 | graine des tirages et de l'ordre des cas |
| `T3DD_PREP_MEMOIRE_A_THREADS` | `1,4,8,12` | threads de A1, A3, A4 |
| `T3DD_PREP_MEMOIRE_COUNTING_THREADS` | `1,8` | threads de A1 dans les builds de comptage |
| `T3DD_PREP_MEMOIRE_A1_SIZES` | `16,64,256,1024` | tailles de A1 et A2, en octets |
| `T3DD_PREP_MEMOIRE_A1_BATCH` | 1000 | allocations d'un lot de A1 |
| `T3DD_PREP_MEMOIRE_A2_PAIRS` | `1,4` | paires producteur → consommateur |
| `T3DD_PREP_MEMOIRE_A2_QUEUE_CAPACITY` | 1024 | places de la file d'une paire |
| `T3DD_PREP_MEMOIRE_A2_OBJECTS_PER_SAMPLE` | 10000 | blocs par échantillon de A2 |
| `T3DD_PREP_MEMOIRE_A2_WARMUP_SAMPLES` | 3 | échantillons écartés de A2 à chaque tour |
| `T3DD_PREP_MEMOIRE_A3_TARGETS` | `262144,4194304,67108864` | tailles atteintes par croissance (A3, A4) |
| `T3DD_PREP_MEMOIRE_A3_ALTERNATE` | `122880,139264` | les deux tailles qui alternent (A3, A4) |
| `T3DD_PREP_MEMOIRE_A3_CYCLES` | 1000 | cycles par thread sur tous les lancements |
| `T3DD_PREP_MEMOIRE_A3_WARMUP_CYCLES` | 3 | cycles d'échauffement à chaque tour |
| `T3DD_PREP_MEMOIRE_A3_PUSH_BYTES` | 4096 | octets d'un ajout |
| `T3DD_PREP_MEMOIRE_A5_BYTES` | 1073741824 | mémoire allouée puis rendue (A5) |
| `T3DD_PREP_MEMOIRE_A5_BLOCK_BYTES` | 65536 | taille d'un bloc de A5 |
| `T3DD_PREP_MEMOIRE_A5_TIMES_MS` | `0,10,100,1000,5000` | instants des relevés après la libération |
| `T3DD_PREP_MEMOIRE_A5_PROCESSES` | 10 | processus neufs par mode et par build, sur tous les lancements |
| `T3DD_PREP_MEMOIRE_A5_MODES` | `idle,active` | modes de A5 |
| `T3DD_PREP_MEMOIRE_A5_ACTIVITY_MS` | 1 | pas de l'activité du mode `active` |
| `T3DD_PREP_MEMOIRE_A5_ACTIVITY_BYTES` | 64 | bloc alloué à chaque pas du mode `active` |
| `T3DD_PREP_MEMOIRE_B_COUNTS` | `1000,100000` | objets par frame (K) |
| `T3DD_PREP_MEMOIRE_B_SIZES` | `16,64,256` | octets d'un objet (S), parmi 16, 32, 64, 128, 256, 512 |
| `T3DD_PREP_MEMOIRE_B_THREADS` | `1,4,8` | threads de B |
| `T3DD_PREP_MEMOIRE_B_FRAMES` | 1000 | frames mesurées sur tous les lancements |
| `T3DD_PREP_MEMOIRE_B_COUNT_FRAMES` | 100 | frames comptées dans un build de comptage, sur tous les lancements |
| `T3DD_PREP_MEMOIRE_B_WARMUP_FRAMES` | 20 | frames d'échauffement à chaque tour |
| `T3DD_PREP_MEMOIRE_B_SMALL_SLICES` | 16 | petites tranches par frame |
| `T3DD_PREP_MEMOIRE_B_SMALL_SLICE_MIN` | 1024 | plus petite tranche |
| `T3DD_PREP_MEMOIRE_B_SMALL_SLICE_MAX` | 4096 | plus grande petite tranche |
| `T3DD_PREP_MEMOIRE_B_LARGE_SLICE` | 1048576 | la grande tranche |
| `T3DD_PREP_MEMOIRE_C_SIZES` | `16,64,256` | octets d'un élément (T), parmi 16 à 512 |
| `T3DD_PREP_MEMOIRE_C_COUNTS` | `1024,65536,1048576` | éléments (N) |
| `T3DD_PREP_MEMOIRE_C_BLOCK_BYTES` | 65536 | taille visée d'un bloc du témoin par blocs |
| `T3DD_PREP_MEMOIRE_D1_MONOTONY_CALLS` | 100000000 | appels de chaque horloge pour la monotonie, sur tous les lancements |
| `T3DD_PREP_MEMOIRE_D1_MONOTONY_THREADS` | 8 | threads de la monotonie |
| `T3DD_PREP_MEMOIRE_D2_SYSCTL_NAME` | `kern.memorystatus_vm_pressure_level` | lecture de D2 |
| `T3DD_PREP_MEMOIRE_D2_COUNT_READS` | 1000 | lectures comptées dans un build de comptage |
| `T3DD_PREP_MEMOIRE_E_EXACT_BLOCKS` | 1000 | blocs du travail connu |
| `T3DD_PREP_MEMOIRE_E_EXACT_GROW_BYTES` | 1048576 | taille atteinte par le `Vec` du travail connu |
| `T3DD_PREP_MEMOIRE_E_OTHER_THREADS` | 7 | threads qui allouent pendant le second compte |
| `T3DD_PREP_MEMOIRE_E_BUSY_BYTES` | 64 | bloc que ces threads allouent |
| `T3DD_PREP_MEMOIRE_F_COUNTS` | `1024,1048576` | clés (N) |
| `T3DD_PREP_MEMOIRE_G_WRITERS` | `1,4,8,12` | écrivains |
| `T3DD_PREP_MEMOIRE_G_WINDOW_MS` | 1000 | durée d'une fenêtre d'écriture |
| `T3DD_PREP_MEMOIRE_G_RECORDS_PER_WRITER` | 4096 | enregistrements d'un anneau ; la file partagée en a autant par écrivain |
| `T3DD_BENCH_*` | voir `bench/shared/README.md` | verrou, refus, pause, attente, relevés |

Restent des constantes, et c'est voulu : la taille d'un enregistrement de G (128 octets, le
type est dimensionné à la compilation), les tailles des premières allocations de A6
(16 octets et 1 Mio : elles sont chronométrées avant que les réglages puissent être lus), les
tailles d'objets que le programme sait construire (16 à 512 octets, puissances de deux), et
les 1 000 appels d'horloge par pas de D1.

Options de la commande : `--trial` (essai à blanc, voir `bench/shared/README.md`) et
`--output <fichier>`. La commande compile et tourne **sous macOS seulement** (`vmmap`,
`libproc`, `sysctl`, `pmset`, `notifyutil`).

## Mesurer tout de suite sur une machine chargée (DEC-103)

Depuis la racine, sur un commit, l'arbre propre :

```
T3DD_BENCH_ALLOW_COMPILERS=1 T3DD_BENCH_WAIT_LIMIT_SECONDS=0 \
  cargo run --manifest-path bench/prep-memoire/Cargo.toml --target-dir target/bench/prep-memoire --
```

Comme pour `prep-maths` : un autre banc ou un programme `prep-memoire-kernels` laissé par un
lancement interrompu fait toujours refuser ; le résultat dit `"machine_at_rest": false` et
pourquoi, avec la charge avant, après chaque lancement et après. Ce banc y est **plus
sensible** que `prep-maths` : les charges à 8 et 12 threads, la bande passante mémoire de A3
et les relevés de mémoire de A5 sont tous touchés par ce qui tourne à côté (la mémoire
qu'un autre programme prend ou rend ne change pas l'empreinte de ce processus, mais la
pression mémoire peut pousser le système à reprendre plus vite).

## Métriques

| Métrique | Unité | Définition exacte |
|----------|-------|-------------------|
| `ns_per_pair` | ns | A1 : durée des lots ÷ paires allocation + libération ; A2 : durée du consommateur ÷ blocs reçus et libérés |
| `us_per_cycle` | µs | A3, A4 : remplissage + libération (ou `clear`) d'un cycle d'un thread, sans le relevé de l'empreinte |
| `footprint_at_full_mib` | Mio | empreinte du processus quand le tampon du thread 0 est plein |
| `footprint_after_mib`, `resident_after_mib` | Mio | après un tour de A3 ou A4 |
| `returned_mib_footprint_at_<t>ms`, `returned_mib_resident_at_<t>ms` | Mio | A5 : pic − relevé à l'instant t |
| `returned_share_footprint_at_<t>ms`, `returned_share_resident_at_<t>ms` | part | A5 : (pic − relevé) ÷ (pic − avant l'allocation) |
| `footprint_kept_share_of_resident_returned_at_<t>ms` | part | A5 : de ce que la mémoire résidente a rendu, la part que l'empreinte garde encore : (résident rendu − empreinte rendue) ÷ résident rendu ; `null` quand le résident n'a rien rendu |
| `release_ms` | ms | A5 : durée de la libération des blocs |
| `first_small_allocation_us`, `first_large_allocation_us` | µs | A6 : première allocation de 16 octets, puis de 1 Mio, faites par `main` |
| `footprint_at_main_mib`, `resident_at_main_mib`, `footprint_after_first_allocations_mib` | Mio | A6 |
| `ns_per_object` | ns | B : durée des K allocations d'objets d'un thread dans une frame ÷ K |
| `slices_us_per_frame`, `reset_us_per_frame` | µs | B : les 17 tranches d'un thread ; la remise à zéro (par thread, ou celle du thread 0 pour une arène partagée) |
| `global_allocations_per_frame`, `global_bytes_per_frame` | nombre, octets | B, builds de comptage : allocations (et octets) du tas global pendant une frame, tous threads ensemble |
| `footprint_kept_after_reset_mib`, `resident_kept_after_reset_mib` | Mio | B : après la dernière remise à zéro d'un tour, tout encore vivant, moins avant le tour |
| `<opération>_ns_per_op` | ns | C, F : durée d'une opération sur toute la séquence ÷ opérations |
| `worst_insert_us`, `worst_growing_insert_us`, `growths_per_fill` | µs, nombre | C : pire insertion, pire insertion qui fait grandir, croissances d'un remplissage |
| `stale_handles_answered_after_reuse` | nombre | C : handles périmés qui trouvent une valeur après réutilisation de leur emplacement |
| `ns_per_call` | ns | D1 : durée de 1 000 appels ÷ 1 000 |
| `backward_readings`, `ns_per_call_all_threads` | nombre, ns | D1, monotonie : lectures inférieures à la précédente du même thread ; durée × threads ÷ appels |
| `us_per_read`, `allocations_per_read`, `bytes_per_read` | µs, nombre, octets | D2 |
| `exact` | 0 ou 1 | E : le compteur avance de ce que sa bibliothèque documente (voir partie E) |
| `write_ns` | ns | G : une écriture, médiane, quartiles et 99e centile tirés de l'histogramme |
| `lost_share`, `reader_records_per_s` | part, enregistrements/s | G : perdus ÷ écrits ; lus ÷ durée du lecteur |
| `clock_pair_ns` | ns | G : deux lectures de l'horloge l'une après l'autre |
| `comparisons[].ratio_b_over_a`, `verdict` | — | rapport des médianes ; `a faster`, `b faster` ou `in the noise` selon la règle de bruit |

## Ce que chaque mesure tranche, et la règle qui décidera

Recopiées de la demande ; le banc donne les chiffres, le design applique la règle.

| Question | Ce que le banc donne | Règle de décision (demande) |
|----------|----------------------|-----------------------------|
| Q-A1 : mimalloc (imposé) reste-t-il le défaut ? | `comparisons` « Q-A1 » (système face à mimalloc 3, A1 à A3, 8 threads) ; `readings` A5 | mimalloc reste, sauf si l'allocateur du système est **dans le bruit ou plus rapide** sur A1 à A3 à 8 threads **et** rend la mémoire au moins aussi vite (A5) : la question remonte alors au mainteneur |
| Q-A2 : version 3 ou version 2 ? | « Q-A2 » (A1, A2 à 8 threads) ; A5 des deux | la 3, sauf si la 2 est **au moins 10 % plus rapide** sur A1 et A2 à 8 threads sans rendre la mémoire moins vite |
| Q-A3 : forcer le retour au système ? | A5 de mimalloc 3, `returned_share_*_at_1000ms`, deux modes | non si mimalloc 3 rend **au moins 90 %** de la mémoire libérée dans son délai de purge par défaut (1 s, `options.c` de la 3.3.2 embarquée, relu pour ce banc) ; sinon la demande remonte au mainteneur |
| Q-A4 : « réutilisable » suffit-il ? | A5 de mimalloc 3, `footprint_kept_share_of_resident_returned_at_5000ms` | « réutilisable » reste, sauf si l'empreinte garde **plus de 10 %** de ce que le résident a rendu |
| Q-B1 : bumpalo suffit-elle ? | « Q-B1 » (`ns_per_object` face à bumpalo) ; `readings` des allocations par frame | oui, sauf si une autre est **au moins 20 % plus rapide** par allocation **et** n'alloue rien dans le tas global en régime établi |
| Q-B2 : coût des arènes partagées | « Q-B1, Q-B2 » | information, aucun choix |
| Q-B3 : arène face à la capacité gardée | « Q-B3 » | information, aucun choix |
| Q-C1 : pool sûr chez nous ou `slotmap` ? | « Q-C1 » (témoin à plat face à `SlotMap` et `DenseSlotMap`) | chez nous si le témoin sûr est **à 10 % près** de `slotmap` sur la lecture et le parcours |
| Q-C2 : blocs face au plat ; coût d'une croissance | « Q-C2 », dont `worst_growing_insert_us` | les blocs restent si leur lecture et leur parcours sont **à 10 % près** de la forme à plat ; le pire temps d'une insertion qui fait grandir est publié pour les deux formes (D15) |
| Q-D1 : quelle source de temps ? | « Q-D1 » ; `readings` de la monotonie et des threads | `std` sauf si `quanta` est **au moins 2 fois moins cher** par appel, monotone, sans thread de fond |
| Q-D2 : coût d'une lecture de la pression | `readings` D2 | le défaut de `memory.pressure.poll_interval_ms` reste à 1 s si une lecture coûte **moins de 100 µs** ; sinon il devient l'intervalle qui ramène la lecture à 0,01 % d'un cœur ; les allocations par lecture sont publiées |
| Q-E1 : quel compteur pour tout le processus ? | `readings` E (`exact`, seul) ; « Q-E1 » (surcoût) | celle qui compte juste ; à exactitude égale, celle qui enveloppe mimalloc |
| Q-E2 : `allocation-counter` par thread | `readings` E (`exact`, parmi 7 threads) ; « Q-E2 » | il sert les tests par thread s'il compte juste ; son coût est publié, sans seuil |
| Q-F1 : quel hachage par défaut ? | « Q-F1 » | le plus rapide hors du bruit sur la recherche ; à égalité, `foldhash` |
| Q-G1 : anneau par thread ou file partagée ? | « Q-G1 » (`write_ns`, médiane et 99e centile) ; `readings` G | l'anneau par thread, sauf si la file partagée est **à 10 % près** par écriture à 8 et à 12 écrivains |

## Ce qui manque, ou diffère de la demande

- **A1 à A3 « à 12 threads » sur 8 cœurs performance + 4 efficacité** : mesuré tel que
  demandé ; le placement des threads n'est pas maîtrisé (aucun appel de qualité de service
  sans `unsafe`).
- **A2 « 4→4 »** : lu comme quatre paires indépendantes, chacune sa file. Une seule file
  pour les quatre mesurerait surtout la dispute sur la file.
- **A6, « coût de la première allocation »** : celle que fait `main`, pas la première du
  processus — le démarrage de la bibliothèque standard peut allouer avant `main`, et cela ne
  se mesure pas sans s'insérer avant lui.
- **Q-A4, la mémoire rendue « fermement »** : le banc mesure le défaut de mimalloc
  (« réutilisable »), comme la demande. Mesurer l'autre façon demanderait de changer une
  option de mimalloc : par un appel C (`mi_option_set`, donc `unsafe`, refusé ici) ou par
  la variable `MIMALLOC_PURGE_DECOMMITS` (sans `unsafe`, mais le banc refuse toute
  `MIMALLOC_*` pour mesurer le défaut). C'est une extension possible, non faite.
- **Forcer la purge (`mi_collect`)** : appel C, donc `unsafe` ; non mesuré, et Q-A3 n'en a
  pas besoin (elle demande ce que le défaut rend).
- **Quelle implémentation de `malloc` le système donne** : lue indirectement par la table
  des zones de `vmmap` (voir plus haut), aucune interface sûre ne la nomme.
- **`stats_alloc` et `allocation-counter` n'enveloppent pas mimalloc** : sur Rust stable,
  ils ne le peuvent pas sans `unsafe` (le constructeur `const` de `StatsAlloc` générique est
  réservé à `nightly`, `allocation-counter` fixe son allocateur). Leur surcoût se lit donc
  face à l'allocateur du système ; seul `cap` enveloppe mimalloc 3.
- **`stats_json` de mimalloc** : relu à la fin de chaque processus de A5 du build
  `mimalloc3` (`readings` A5, dans les notes de chaque cas), pour dire quels champs un build
  sans statistiques de mimalloc remplit (information demandée par `core.md` §6.4).
- **`criterion` et `divan` ne sont pas employés** (voir « Protocole »).
- **Les échantillons bruts ne sont pas dans le résultat committé** : A3 et A4 en produisent
  près d'un million par build (1 000 cycles × 25 threads-cas × 4 tailles × 2 charges). Ils
  sont dans les JSON de chaque lancement, dans le dossier brut ; le résultat porte leurs
  statistiques et leur nombre.
- **Témoins de la partie C** : une centaine de lignes chacun, plus que la « quarantaine de
  lignes » annoncée, parce qu'ils offrent aussi le parcours, la capacité et les tests ; leur
  forme est celle de la demande.

## Comparaison avec Unreal

Sans objet : un banc préparatoire compare des bibliothèques tierces.

## Format du résultat

Un seul JSON, `bench/resultats/P1/prep-memoire.json` :

- l'enveloppe de `bench/shared/` : banc, essai ou non, machine au repos ou non et pourquoi,
  date, commit, changements de l'arbre, commande rejouable depuis la racine, réglages
  `T3DD_*` posés, machine et OS, réglages effectifs, programmes mesurés, attente,
  conditions avant et après, compilateurs vus, durées ;
- `result.toolchain` (rustc, cargo, compilateur C, cmake), `result.resolved_versions` ;
- `result.builds[]` : build, feature, parties, commande de build rejouable, et ce que le
  programme dit de lui-même (allocateur, version de mimalloc, extensions, zones `malloc`) ;
- `result.launches[]` : chaque lancement, son build, ses parties, les conditions après lui ;
- `result.comparisons[]` : question, partie, paramètres, métrique, `a`, `b`, médianes,
  écarts interquartiles, 99e centiles, rapport, seuil de bruit, verdict ;
- `result.readings[]` : par question, les relevés qui ne se comparent pas deux à deux ;
- `result.cases[]` : chaque cas de chaque build (`partie/candidate/paramètres`), ses
  métriques résumées (médiane, quartiles, écart interquartile, 99e centile, extrêmes,
  nombre, relevés échoués, unité) et ses notes.

Les chemins sous le dossier personnel y sont écrits `<home>`, le nom d'utilisateur
`<user>`.

## Seuils

Aucun seuil de critère. Les règles de décision sont celles de la demande, recopiées
plus haut ; le banc donne les chiffres et le verdict de bruit, il ne tranche pas.

## Durée

Estimée sur la construction du banc et l'essai à blanc, **pas mesurée** ; les champs
`seconds` de la vraie mesure la diront.

- **Builds** : huit builds en LTO complète avec leurs bibliothèques C ; 3 min 30 s à l'essai
  à blanc du 2026-11-17, sur une machine où d'autres sessions compilaient. Puis 60 s de
  pause et l'attente réglée.
- **Mesure**, par ordre de poids :
  - A3 et A4 : environ 25 à 30 min pour les cinq allocateurs. Le cas de 64 Mio domine :
    1 000 cycles par thread, chacun de l'ordre de 10 à 100 ms selon le nombre de threads,
    puisque la bande passante mémoire se partage.
  - A5 : environ 9 min (10 processus × 2 modes × 5 allocateurs × environ 5,5 s).
  - B : environ 7 min ; C : environ 3 min.
  - A1, A2, D, E, F, G et les builds de comptage : environ 5 min ensemble.
  - **Total : 45 à 60 minutes.**
- Pour l'abréger, réduire d'abord `T3DD_PREP_MEMOIRE_A3_TARGETS` ou
  `T3DD_PREP_MEMOIRE_A3_CYCLES` (au prix de s'écarter de la demande, ce que le résultat
  écrit).

## Pièges connus

- La machine qui travaille à côté (DEC-103) : voir plus haut ; la dispersion le montre.
- La limitation thermique : A3 à 12 threads chauffe la puce pendant plusieurs minutes ; la
  pression thermique est relevée après chaque lancement.
- La mémoire des cas précédents : un processus garde ce que son allocateur n'a pas rendu ;
  les relevés d'empreinte de A3, A4 et B sont des différences ou des valeurs absolues
  dans un processus qui a déjà travaillé. Seuls A5 et A6 partent d'un processus neuf.
- Les échantillons très courts (A1 à 16 octets, D1) : le pas d'un échantillon est de
  1 000 opérations ; la lecture de l'horloge y pèse à égalité pour toutes les candidates.
- G : chaque écriture porte deux lectures de l'horloge (`clock_pair_ns`, à lire en
  regard) ; un écart entre les candidates se lit au-delà de ce coût.

## Essai à blanc

Le 2026-11-17, sur la machine de référence, sur le code de ce lot avant son commit, avec
des réglages réduits (2 échantillons, 2 lancements, 1 tour, 1 ms par échantillon et
d'échauffement, 1 et 2 threads, A3 à 256 Kio et 4 Mio sur 4 cycles, A5 sur 64 Mio à 0, 10
et 100 ms dans 2 processus par mode, B à K = 1 000 sur 4 frames, C à N = 1 024 et 65 536,
G sur 50 ms), sortie hors de `bench/resultats/`. Il a montré que les huit builds se
construisent avec le profil redit, au niveau `apple-m2`, sans assertion de débogage, et
exécutent l'allocateur demandé (mimalloc 30302 et 20302 où il le faut) ; que tous les
lancements et les 36 processus tournent à tour de rôle ; que chaque séquence de C et F
passe ses contrôles ; que `vmmap` rend la table des zones dans chaque build ; que la
lecture `sysctl` rend un entier ; que le JSON se forme avec ses comparaisons et ses
relevés pour chaque question. La machine n'était pas au repos (des compilateurs
tournaient) : aucun de ses chiffres n'est une mesure, aucun n'est publié, et son résultat
n'est pas committé.

Relancé le même jour sur le commit `a968ed7`, arbre propre, à 1 et 8 threads (A, E, G) :
mêmes constats, et les comparaisons à 8 threads de Q-A1, Q-A2 et Q-G1 sortent. Il a dû
attendre que le verrou de la machine se libère : le banc d'un autre lot tournait (refus,
sortie 3, comme prévu).
