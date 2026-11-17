# Banc — temps de build

| | |
|---|---|
| **Critères couverts** | `C-1` ; tâches 4, 5, 6, 8 et 11 de P0 |
| **Chantier d'introduction** | P0 |
| **Commande** | `cargo xtask build-time cold\|incremental\|no-change [options] [-- arguments de cargo]` (détail plus bas) |
| **Sortie** | `bench/resultats/P0/build-time-<charge>-<mesure>.json` (chiffres publiés) ; `bench/resultats/P0/variantes/*.json` (comparaisons) |
| **Durée** | une série complète (copie, échauffement, 5 essais) : 5 s au plus pour la charge « moteur », 25 s pour la charge « exemple » à froid sur la configuration finale (`*.conditions.txt`) |

## Ce que le banc mesure

La durée de `cargo build` en profil dev, mesurée par l'outil `xtask` sur une copie du
workspace : build à froid, build après la modification d'une ligne d'une crate feuille
(critère C-1), build sans changement. L'outil copie l'arbre tel que git le voit, vide son
propre dossier de build, chronomètre la seule commande `cargo build`, et refuse un essai
qui a compilé autre chose que ce que sa mesure annonce.

Ce qu'il ne mesure pas :

- la vitesse du code produit : aucun banc d'exécution n'est fait ici ;
- un moteur : le squelette n'a que des crates vides, `t3dd_profiling` et un exemple. **Un
  écart mesuré ici ne se transpose pas à un moteur complet.** Les chiffres sont une ligne
  de base, et chaque choix qui en sort est à remesurer en P1 ;
- le temps de `cargo check`, de `cargo test`, de `cargo clippy` ;
- le cache partagé entre arbres de travail (`sccache`, dossier de build partagé, clonage
  APFS) : non mesuré, voir « Tâche 11 ».

## Charges

| Charge | Arguments de cargo | Crate modifiée en incrémental | Ce qui est construit |
|--------|--------------------|-------------------------------|----------------------|
| **moteur** | aucun : `cargo build` à la racine, qui ne construit que les membres par défaut (`crates/*`) | `t3dd_engine` (défaut de l'outil, feuille du graphe) | 62 crates vides, 62 unités ; **aucun exécutable lié**, seules les trois crates de macros procédurales passent par l'éditeur de liens |
| **exemple** | `-- --package p0-profilage --features instrumentation` | `p0-profilage` (`--modified-crate p0-profilage`) : l'exemple lui-même, que le build relie | l'exemple et le client Tracy : 9 unités, dont le script de build de `tracy-client-sys` qui compile le client C++ ; **un exécutable lié** |

La charge « moteur » est celle que C-1 chronomètre (`05-criteres-chiffres.md`) ; sur le
squelette, son chiffre est trivial. La charge « exemple » est la seule du dépôt où un
éditeur de liens, un backend ou un niveau de CPU a quelque chose à faire.

## Protocole

- **Build** : profil dev (release là où c'est dit), niveau de CPU `apple-m1` (plancher de
  `.cargo/config.toml`) sauf variante, toolchain épinglée 1.99.1 sauf la série nightly.
- **Répétitions** : 5 essais par série ; la médiane est publiée, avec le plus court et le
  plus long essai. Jamais le meilleur essai.
- **Échauffement** : un build non chronométré avant les essais de chaque série (l'outil
  l'annonce), plus, pour l'incrémental, un build non chronométré qui ajoute la fonction
  sonde. Le registre de Cargo est chaud : les sources des dépendances sont déjà
  téléchargées.
- **Arbre** : chaque série tourne sur un commit, arbre propre (`tree_changes: []` dans
  chaque résultat). Les résultats sont écrits hors de l'arbre (`--output` vers un dossier
  temporaire), puis rangés ici et committés à la fin d'une série. Le dossier de build est
  celui de l'outil par défaut, `target/xtask/build-time`, écrit en relatif.
- **Une mesure à la fois** : avant chaque série, le script de lancement vérifie qu'aucun
  `rustc` ni `cargo` ne tourne (`pgrep -x`), que l'arbre est propre, relève `pmset -g
  batt`, le mode d'énergie, `pmset -g therm` et les processus les plus gourmands
  (`ps -Ao %cpu,comm -r`) avant et après. Ce relevé est rangé à côté de chaque résultat
  (`*.conditions.txt`, dossier personnel masqué). À partir des séries nightly « reprise »,
  il attend en plus, jusqu'à 10 minutes, qu'aucun processus ne dépasse 1,5 cœur (le
  temps attendu est écrit en tête du relevé).
- **Affichage** : sans objet.

### Conditions réelles de cette nuit (2026-11-17, séries lancées de 01:13 à 01:46 UTC)

| Condition | Relevé |
|-----------|--------|
| Machine | MacBook Pro `Mac14,6`, Apple M2 Max, 12 cœurs, 96 Go, macOS 27.0 (26A428) |
| Alimentation | secteur, batterie à 80 %, sans charge en cours, dans les 61 résultats |
| Mode d'énergie | `powermode 2` (haute performance), `low_power_mode: false`, dans les 61 résultats |
| État thermique | « aucun niveau d'alerte thermique ni de performance relevé », avant et après chaque série, dans les 61 résultats |
| Toolchain | `rustc 1.99.1 (58cf8f9c3 2026-10-13)`, `cargo 1.99.1 (5f94df478 2026-08-27)`, LLVM 23.1.1 ; nightly : `rustc 1.102.0-nightly (5f4effd57 2026-11-13)`, installée par `rustup toolchain install nightly-2026-11-16 --profile minimal --component rustc-codegen-cranelift-preview` |
| Éditeur de liens, compilateur C | `ld-27106.1` (Xcode 27.2), `Apple clang version 21.0.0 (clang-2100.4.1.1)` |
| Environnement | `RUSTUP_TOOLCHAIN` posé par rustup (`1.99.1-aarch64-apple-darwin`, ou la nightly), `SDKROOT` pour les variantes « sdk26 » ; ni `CI`, ni `RUSTFLAGS`, ni `CARGO_INCREMENTAL` |
| Configuration de Cargo | `.cargo/config.toml` de l'arbre, plus celui du dépôt principal (`../../../.cargo/config.toml`), lu parce que l'arbre de travail est rangé sous lui : voir « Pièges connus » |
| Autres programmes | **la machine n'était pas au repos.** Tournaient, sans qu'aucun soit fermé : la machine virtuelle de Docker Desktop (13 à 70 % d'un cœur), l'indexation Spotlight (`spotlightknowledged`, `corespotlightd`, jusqu'à 100 %), `fseventsd` (jusqu'à 134 % après un build), le terminal Warp, WebStorm, des processus `node` (deux d'entre eux à 300 % chacun juste avant une série, écartée et refaite), d'autres agents, dont un qui écrivait la documentation sans compiler, et un `grep` à 97 % lancé par l'un d'eux. Le relevé de chaque série le dit. |

Conséquence : les écarts de moins de 3 % entre deux séries ne se lisent pas. Le même
témoin, mesuré deux fois à vingt minutes d'écart, a donné 5,385 s et 5,402 s ; la même
nightly, 5,586 s et 5,574 s, puis 3,948 s et 4,043 s sur la configuration finale.

## Commandes

Chiffres publiés de C-1, sur le dernier commit de configuration du lot (`1703784`) :

```
cargo xtask build-time cold        --output <dossier>/build-time-moteur-cold.json
cargo xtask build-time incremental --output <dossier>/build-time-moteur-incremental.json
cargo xtask build-time no-change   --output <dossier>/build-time-moteur-no-change.json
cargo xtask build-time cold        --output <dossier>/build-time-exemple-cold.json \
  -- --package p0-profilage --features instrumentation
cargo xtask build-time incremental --modified-crate p0-profilage \
  --output <dossier>/build-time-exemple-incremental.json \
  -- --package p0-profilage --features instrumentation
cargo xtask build-time no-change   --output <dossier>/build-time-exemple-no-change.json \
  -- --package p0-profilage --features instrumentation
```

Une variante ne modifie aucun fichier : elle passe par les arguments de cargo ou par
l'environnement, que le résultat enregistre (`measured_command`, `parameters.cargo_arguments`,
`environment`). Les tableaux donnés par `--config` s'ajoutent après ceux de
`.cargo/config.toml` : le plancher `-C target-cpu=apple-m1` reste, et une option ajoutée
vient après lui. Variantes employées :

| Variante | Ajout à la commande |
|----------|---------------------|
| lld de la toolchain | `SDKROOT=/Library/Developer/CommandLineTools/SDKs/MacOSX26.5.sdk` et `--config 'target.aarch64-apple-darwin.rustflags=["-C","linker=rust-lld"]'` |
| témoin du même SDK | `SDKROOT=/Library/Developer/CommandLineTools/SDKs/MacOSX26.5.sdk` |
| informations de débogage complètes | `--config 'profile.dev.debug="full"'` |
| bibliothèque standard liée dynamiquement | `--config 'target.aarch64-apple-darwin.rustflags=["-C","prefer-dynamic"]'` |
| crates de scripts de build sans optimisation | `--config 'profile.dev.package.cc.opt-level=0' --config 'profile.dev.package.shlex.opt-level=0' --config 'profile.dev.package.find-msvc-tools.opt-level=0'` |
| `build-override` sans optimisation | `--config 'profile.dev.build-override.opt-level=0'` |
| niveau de la machine | `--profile release --config 'target.aarch64-apple-darwin.rustflags=["-C","target-cpu=apple-m2"]'` |
| nightly | `RUSTUP_TOOLCHAIN=nightly-2026-11-16` |
| frontal parallèle | nightly, `--config 'target.aarch64-apple-darwin.rustflags=["-Z","threads=8"]'` |
| Cranelift | nightly, `--config 'target.aarch64-apple-darwin.rustflags=["-C","target-cpu=native"]' --config 'unstable.codegen-backend=true' --config 'profile.dev.codegen-backend="cranelift"'` |
| témoin de Cranelift | nightly, `--config 'target.aarch64-apple-darwin.rustflags=["-C","target-cpu=native"]'` |

Le script qui enchaîne les vérifications de conditions et la commande vit hors du dépôt ;
tout ce qu'il relève est dans les fichiers `*.conditions.txt`.

## Résultats publiés (C-1)

Commit `1703784` (dernier commit de configuration du lot), toolchain 1.99.1, profil dev,
plancher `apple-m1`, arbre propre.

| Charge | Mesure | Médiane | Plus court – plus long | Fichier |
|--------|--------|--------:|------------------------|---------|
| moteur | froid | 0,636 s | 0,621 – 0,652 s | `bench/resultats/P0/build-time-moteur-cold.json` |
| moteur | **incrémental (C-1)** | **0,103 s** | 0,099 – 0,106 s | `bench/resultats/P0/build-time-moteur-incremental.json` |
| moteur | sans changement | 0,059 s | 0,058 – 0,063 s | `bench/resultats/P0/build-time-moteur-no-change.json` |
| exemple | froid | 4,048 s | 4,002 – 4,149 s | `bench/resultats/P0/build-time-exemple-cold.json` |
| exemple | **incrémental (C-1)** | **0,161 s** | 0,156 – 0,167 s | `bench/resultats/P0/build-time-exemple-incremental.json` |
| exemple | sans changement | 0,027 s | 0,026 – 0,029 s | `bench/resultats/P0/build-time-exemple-no-change.json` |

**C-1 : tenu** sur le squelette, 0,103 s pour un seuil de 5 s (0,161 s en reliant
l'exemple). C'est une ligne de base : les crates sont vides.

Avant que les crates des scripts de build passent au niveau 0, les mêmes six séries,
mesurées sur `fb2c882`, avaient donné, dans le même ordre, 0,557 s, 0,098 s, 0,057 s,
5,536 s, 0,156 s et 0,028 s : leurs fichiers sont ceux du commit `3918d91`, que les
fichiers actuels remplacent (`git show 3918d91:bench/resultats/P0/build-time-exemple-cold.json`).
Seul le build à froid de l'exemple a bougé au-delà du bruit.

## Comparaisons de variantes

Chaque variante se lit face à son témoin, mesuré sur le même commit et la même
toolchain. Tous les fichiers sont dans `bench/resultats/P0/variantes/`. Le commit est
celui du résultat : `ff7bc3c` (toolchain épinglée, configuration d'origine), `3918d91`
(configuration du lot avant le changement de profil, valeurs identiques à `ff7bc3c`),
`68e1c23` (configuration finale ; `1703784` ne change qu'un commentaire).

### Éditeur de liens (tâche 4)

| Variante | Charge, mesure | Médiane (plus court – plus long) | Témoin | Écart | Fichiers |
|----------|----------------|----------------------------------|--------|-------|----------|
| lld de la toolchain, SDK 26.5 | exemple, froid | 5,432 s (5,360 – 5,554) | 5,304 s (5,290 – 5,346) | +2,4 % | `exemple-cold-sdk26-rust-lld.json`, `exemple-cold-sdk26-temoin.json` |
| lld de la toolchain, SDK 26.5 | exemple, incrémental | 0,142 s (0,141 – 0,145) | 0,157 s (0,154 – 0,159) | −15 ms (−9,6 %) | `exemple-incremental-sdk26-rust-lld.json`, `exemple-incremental-sdk26-temoin.json` |
| lld de la toolchain, SDK 26.5 | moteur, froid | 0,498 s (0,455 – 0,521) | 0,492 s (0,452 – 0,496) | dans le bruit | `moteur-cold-sdk26-*.json` |
| lld de la toolchain, SDK 26.5 | moteur, incrémental | 0,093 s (0,087 – 0,098) | 0,101 s (0,098 – 0,108) | dans le bruit | `moteur-incremental-sdk26-*.json` |

Ce qui ne se mesure pas, et pourquoi :

- **Ancien mode de l'éditeur d'Apple** : il n'existe plus dans Xcode 27.2. Commande
  `clang a.o -o a.out -Wl,-ld_classic` : `ld: warning: -ld_classic is no longer supported
  and will be ignored` (le lien se fait avec l'éditeur actuel). `-Wl,-ld64` est lu comme
  `-l d64` : `ld: library 'd64' not found`.
- **lld avec le SDK de Xcode 27.2** : refusé. Commande `rustc +1.99.1 m.rs -C
  linker=rust-lld` : `rust-lld: error: could not load TAPI file at
  …/MacOSX27.2.sdk/usr/lib/libSystem.tbd: malformed file … error: unknown target
  arm64e.x1-macos`. Même erreur avec le SDK 27.0 des outils en ligne de commande. Avec
  le SDK 26.5, le lien passe ; l'exécutable de l'exemple porte `tool 4` (LLD) `version
  23.1.1` dans `LC_BUILD_VERSION` (`otool -l`) et s'exécute.
- **Autres façons d'appeler lld** : `-C linker-flavor=ld64.lld` seul : `linker 'lld' not
  found` ; `-C link-arg=-fuse-ld=lld` : `clang: error: invalid linker name in argument
  '-fuse-ld=lld'` ; `-C link-self-contained=+linker -C linker-features=+lld` et `-C
  linker-flavor=darwin-lld-cc` : refusés par le compilateur stable (`-Z unstable-options`
  requis).
- **mold** : n'existe pas sous macOS.

**Choix : l'éditeur de liens d'Apple, par défaut, rien à configurer.** lld ne lit pas le
SDK courant ; avec un SDK plus ancien il gagne 15 ms sur le lien de l'exemple et perd
0,13 s à froid : rien qui vaille un SDK en retard. **À remesurer en P1**, quand un
exécutable liera le moteur, et à chaque nouvelle toolchain (lld suit LLVM).

### Backend Cranelift (tâches 4 et 6)

Nightly seulement. **Cranelift refuse le plancher** : `error: the specified target cpu
isn't currently supported by Cranelift.` (essayé sur un programme minuscule avec
`apple-m1`, `apple-m2` et `generic` ; seul `native` passe). Avec la configuration du
dépôt, la mesure s'arrête au build d'échauffement, sans résultat :

```
RUSTUP_TOOLCHAIN=nightly-2026-11-16 cargo xtask build-time cold \
  -- --package p0-profilage --features instrumentation \
  --config 'unstable.codegen-backend=true' --config 'profile.dev.codegen-backend="cranelift"'
error: the specified target cpu isn't currently supported by Cranelift.
error: could not compile `shlex` (lib) due to 1 previous error
error: could not compile `find-msvc-tools` (lib) due to 1 previous error
error: could not compile `once_cell` (lib) due to 1 previous error
error: could not compile `cc` (lib) due to 1 previous error
```

La variante mesurée ajoute donc `-C target-cpu=native`, et son témoin aussi.

| Configuration | Charge, mesure | Cranelift | Témoin LLVM | Écart | Fichiers |
|---------------|----------------|-----------|-------------|-------|----------|
| finale (`68e1c23`) | exemple, froid | 3,607 s (3,483 – 3,767) | 3,964 s (3,901 – 4,067) | −9,0 % | `nightly-exemple-cold-cranelift-native-final.json`, `nightly-exemple-cold-temoin-native-final.json` |
| d'origine (`ff7bc3c`) | exemple, froid | 3,896 s (3,815 – 3,960) | 5,375 s (5,352 – 5,433) | −27,5 % | `nightly-exemple-cold-cranelift-native.json`, `nightly-exemple-cold-temoin-native.json` |
| d'origine | exemple, incrémental | 0,166 s (0,162 – 0,212) ; reprise 0,163 s (0,153 – 0,173) | 0,173 s (0,168 – 0,182) ; reprise 0,165 s (0,161 – 0,167) | dans le bruit | `nightly-exemple-incremental-*-native*.json` |
| d'origine | moteur, froid | 0,518 s (0,502 – 0,533) | 0,631 s (0,549 – 0,645) | −18 %, témoin dispersé à 15 % | `nightly-moteur-cold-*-native.json` |
| d'origine | moteur, incrémental | 0,106 s (0,094 – 0,129) | 0,086 s (0,083 – 0,087) | +23 %, dispersé à 33 % | `nightly-moteur-incremental-*-native.json` |

Sur la configuration d'origine, l'essentiel du gain venait de la crate `cc`, compilée en
niveau 3 par LLVM (voir « Profil dev ») ; une fois `cc` sans optimisation, il reste
−9 % à froid, et rien en incrémental.

L'exemple produit par Cranelift s'exécute (10 frames, sortie JSON normale) et ses 20
tests passent (`cargo test -p p0-profilage --features instrumentation` avec les mêmes
options). Le compilateur avertit d'un mélange d'ABI : `warning: mixing target features
will cause an ABI mismatch in crate 'p0_profilage' … the target feature fp-armv8 is
enabled in 'panic_unwind' but disabled in this crate`.

**Choix : pas de Cranelift.** Il demande la nightly (DEC-045), il refuse le plancher de
CPU, il avertit d'un mélange d'ABI, et il ne gagne rien sur le build incrémental, celui
de C-1. **À remesurer en P1** sur du vrai code, où la génération de code pèse plus.

### Liaison dynamique (tâche 4)

Aucune crate du moteur n'a de code à lier, et le lot n'en crée pas : seul ce que le
squelette permet est mesuré, la bibliothèque standard liée dynamiquement dans l'exemple.

| Variante | Charge, mesure | Médiane | Témoin | Écart | Fichiers |
|----------|----------------|---------|--------|-------|----------|
| `-C prefer-dynamic` | exemple, froid | 5,463 s (5,429 – 5,530) | 5,385 s (5,332 – 5,406) | +1,4 % | `exemple-cold-prefer-dynamic.json`, `exemple-cold-temoin.json` |
| `-C prefer-dynamic` | exemple, incrémental | 0,156 s (0,156 – 0,167) | 0,157 s (0,152 – 0,158) | aucun | `exemple-incremental-prefer-dynamic.json`, `exemple-incremental-temoin.json` |

L'exécutable se lie (292 928 octets, `@rpath/libstd-c8df3f17af30326b.dylib` dans `otool
-L`). Lancé par `cargo run`, il s'exécute. Lancé seul, il échoue : `dyld: Library not
loaded: @rpath/libstd-c8df3f17af30326b.dylib … Reason: no LC_RPATH's found` (code 134).

**Choix : rien d'activé.** Non mesuré sur le squelette : la liaison dynamique des crates du
moteur. Mécanisme à essayer en P1 : une crate `dylib` qui réexporte le moteur
(`crate-type = ["dylib"]`, `pub use` des crates de la façade), dépendance optionnelle de
l'exécutable de développement, activée par une feature de développement, jamais dans un
build livré ; l'exécutable reçoit un `rpath` vers le dossier de build. La commande à
lancer le jour où un exécutable liera le moteur, avec `<exe>` l'exécutable et
`<feature>` la feature de développement :

```
cargo xtask build-time incremental --modified-crate <crate feuille du moteur> --allow-dependents \
  -- --package <exe>
cargo xtask build-time incremental --modified-crate <crate feuille du moteur> --allow-dependents \
  -- --package <exe> --features <feature>
```

### Profil dev (tâche 4)

| Variante | Charge, mesure | Médiane | Témoin | Écart | Fichiers |
|----------|----------------|---------|--------|-------|----------|
| `debug = "full"` | exemple, froid | 5,462 s (5,422 – 5,479) | 5,385 s (5,332 – 5,406) | +1,4 % | `exemple-cold-debug-full.json`, `exemple-cold-temoin.json` |
| `debug = "full"` | exemple, incrémental | 0,161 s (0,157 – 0,163) | 0,157 s (0,152 – 0,158) | +4 ms | `exemple-incremental-debug-full.json`, `exemple-incremental-temoin.json` |
| `cc`, `shlex`, `find-msvc-tools` au niveau 0 | exemple, froid | 3,828 s (3,804 – 3,912) | 5,402 s (5,357 – 5,567) | **−29 %** | `exemple-cold-cc-o0.json`, `exemple-cold-temoin-2.json` |
| `build-override` au niveau 0 | exemple, froid | 5,624 s (5,362 – 5,649) | 5,402 s (5,357 – 5,567) | aucun gain | `exemple-cold-build-override-o0.json`, `exemple-cold-temoin-2.json` |

D'où vient le temps d'un build à froid de l'exemple : un build unique avec `cargo build
--timings`, par unité, avant et après le changement (`bench/resultats/P0/timings-exemple-cold.txt` ;
une décomposition, pas une mesure). Le chemin critique est en série : la crate `cc`
(2,18 s au niveau 3, 0,46 s au niveau 0), puis le script de build de
`tracy-client-sys` (0,29 s), puis son exécution, qui compile le client C++ (2,5 s),
puis les crates Rust (0,5 s).

**Choix** :

- `debug = "line-tables-only"` reste : les informations complètes coûtent un peu et ne
  servent à rien au squelette.
- **`cc`, `shlex` et `find-msvc-tools` passent au niveau 0 en dev** (`Cargo.toml`, commit
  `68e1c23`). Elles ne servent qu'à piloter un script de build ; la table
  `[profile.dev.package."*"]` les compilait au niveau 3, et elle l'emporte sur
  `[profile.dev.build-override]` : le second essai le montre. Le build à froid de
  l'exemple passe de 5,402 s à 3,828 s face au même témoin, l'incrémental ne bouge pas.
- **À remesurer en P1** : les macros procédurales y amènent `syn`, `quote` et
  `proc-macro2`, aussi compilées pour le build ; au niveau 3 elles coûtent à froid, au
  niveau 0 l'expansion des macros ralentit. Le choix se refait sur ce chiffre.

### Niveaux de CPU (tâche 5)

| Niveau | Charge, mesure | Médiane | Fichier |
|--------|----------------|---------|---------|
| `apple-m1` (plancher) | exemple, release, froid | 5,475 s (5,450 – 5,503) | `exemple-release-cold-apple-m1.json` |
| `apple-m2` (machine) | exemple, release, froid | 5,481 s (5,413 – 5,621) | `exemple-release-cold-apple-m2.json` |

Les deux exécutables tournent (`--frames 5 --frame-micros 1000`, sortie JSON normale) :
`bench/resultats/P0/symboles-release-profiling.txt`.

Ce que vaut chaque niveau sur la machine (`bench/resultats/P0/niveaux-cpu.txt`) :
`native` désigne `apple-m2` ici (`rustc --print target-cpus`) et donne la même
configuration ; `apple-m1` active 28 fonctions du processeur, `apple-m2` 31 : `bf16`,
`bti` et `i8mm` en plus. Avec deux `-C target-cpu`, le dernier l'emporte.

**La détection à l'exécution marche sous macOS.** Un programme d'essai, hors du dépôt,
compilé au plancher (`rustc +1.99.1 -O -C target-cpu=apple-m1 detect.rs`), appelle
`std::arch::is_aarch64_feature_detected!` : il répond `true` pour `i8mm`, `bf16` et
`bti`, absentes à la compilation, et pour `dotprod`, `lse`, `fp16`, `sha3`, présentes.
`sysctl hw.optional.arm` dit la même chose (`FEAT_I8MM: 1`, `FEAT_BF16: 1`, `FEAT_BTI:
1`, `FEAT_SME: 0`). La documentation de la macro, qui dit qu'hors de Linux elle répond
toujours faux, n'est pas à jour pour macOS. Le programme :

```rust
fn main() {
    let detected = [
        ("i8mm", std::arch::is_aarch64_feature_detected!("i8mm")),
        ("bf16", std::arch::is_aarch64_feature_detected!("bf16")),
        // … dotprod, lse, fp16, sha3, bti, de même
    ];
    // … imprime chaque réponse avec `cfg!(target_feature = "…")`
}
```

**Recommandation pour `docs/design/workspace.md` (livrée en P7, sans code ici)** : un
seul exécutable au plancher, et des noyaux choisis à l'exécution
(`#[target_feature(enable = "…")]` derrière `is_aarch64_feature_detected!`), là où une
fonction le mérite. Raisons : sur Apple, l'écart entre le plancher et la machine est de
trois fonctions (`bf16`, `i8mm`, `bti`), utiles à quelques noyaux de calcul, et la
détection marche ; un exécutable par niveau doublerait les builds release (5,5 s chacun
ici, autant de fois plus sur le moteur) et demanderait un lanceur, pour un gain que rien
ne mesure encore. Sur x86-64, où l'écart entre le niveau de base et `x86-64-v3` (AVX2,
FMA) touche tout le code vectorisé par le compilateur, un exécutable par niveau et un
lanceur restent le mécanisme du brief (T-BUILD-2) : à trancher par le design de P7 sur
une machine x86.

**x86-64-v3 : décrit, non mesuré** (machine de référence ARM). Il se produirait par
`cargo build --profile release --target x86_64-unknown-linux-gnu --config
'target.x86_64-unknown-linux-gnu.rustflags=["-C","target-cpu=x86-64-v3"]'`, sur une
machine x86 (ou en compilation croisée, sans pouvoir l'exécuter ici).

**Choix** : rien d'autre que le plancher n'est activé. `.cargo/config.toml` dit comment
un banc se construit au niveau de la machine :

```
cargo build --profile release --target-dir target/apple-m2 \
  --config 'target.aarch64-apple-darwin.rustflags=["-C","target-cpu=apple-m2"]'
```

Pas de `RUSTFLAGS` : il remplacerait le plancher au lieu de s'y ajouter. Les deux builds
durent autant ; le gain d'exécution de `apple-m2` n'est **pas mesuré** (aucun banc
d'exécution en P0) : à mesurer sur les bancs de P1.

### Profil release (tâche 8)

| Charge | Mesure | Médiane | Fichier |
|--------|--------|---------|---------|
| exemple | release, froid | 5,475 s (5,450 – 5,503) | `exemple-release-cold-apple-m1.json` |
| exemple | release, après une ligne changée dans l'exemple | 2,112 s (2,040 – 2,176) | `exemple-release-incremental-apple-m1.json` |
| moteur | release, froid | 0,481 s (0,454 – 0,516) | `moteur-release-cold.json` |

Le profil imposé compile. Un build de banc de l'exemple coûte 5,5 s à froid et 2,1 s
après un changement ; cause probable des 2,1 s, non décomposée : la LTO complète reprend
tout le code Rust à chaque lien. Le changement de profil dev de ce lot ne touche pas le
release (aucune table `package` n'y est écrite), ces chiffres restent valables.

Symboles (`bench/resultats/P0/symboles-release-profiling.txt`, commit `ff7bc3c`,
exemple avec l'instrumentation) :

| Exécutable | Taille | `nm -a` | Symboles définis (`nm -U`) | `t3dd_profiling` | `p0_profilage` | `dsymutil -s`, entrées `N_FUN` |
|------------|-------:|--------:|---------------------------:|-----------------:|---------------:|-------------------------------:|
| release, `apple-m1` | 458 832 octets | 137 | 5 | 0 | 0 | 0 |
| release, `apple-m2` | 458 912 octets | 137 | 5 | 0 | 0 | 0 |
| profiling | 621 440 octets | 4 441 | 997 | 2 | 62 | 1 618 |

En release, aucun symbole du moteur ni de l'exemple ne reste. Les 137 entrées sont 132
symboles importés (les fonctions du système que l'exécutable appelle, nécessaires au
chargeur), `__mh_execute_header`, et **quatre symboles du client C++ de Tracy**, définis
en « weak external » (`tracy::Thread::Launch`, `tracy::Profiler::LaunchWorker`,
`LaunchSymbolWorker`, `LaunchCompressWorker`) : le retrait des symboles ne touche pas les
symboles externes. Ce sont des noms d'une dépendance, pas du moteur.

**Écart à DEC-067, relevé et non corrigé ici** (le profil release est imposé) :
l'exécutable release garde, en chaînes de caractères, 68 chemins de fichiers source
(emplacements de panique), dont `examples/p0-profilage/src/main.rs` et **trois chemins
sous le dossier personnel** de la machine qui l'a construit (sources du registre de
Cargo : `once_cell`, `tracy-client`). Le nom de l'utilisateur part donc avec un build
livré. Remède possible, à décider : `--remap-path-prefix`, ou l'option de profil
`trim-paths`, que les notes de version de Cargo annoncent stable en 1.101.

Le profil `profiling` garde ses symboles pour Tracy. Ses informations de lignes restent
dans les fichiers objets (2 entrées `N_OSO`, pas de `.dSYM`, pas de section `__DWARF`) :
un exécutable `profiling` déplacé sans son dossier de build perd ses numéros de ligne,
pas ses noms de fonctions.

### Toolchain (tâche 6)

`rust-toolchain.toml` épingle `channel = "1.99.1"`, mêmes composants. Dans l'arbre :
`rustc 1.99.1 (58cf8f9c3 2026-10-13)`, `cargo 1.99.1 (5f94df478 2026-08-27)`, et
`tools/check.sh` passe en entier. La 1.100.0 n'est pas prise : elle change la disposition
du dossier de build de Cargo, et l'outil de mesure n'a été testé qu'avec la 1.99.

Ce que la nightly ferait gagner (`nightly-2026-11-16`, rustc 1.102.0-nightly) :

| Option | Charge, mesure | Médiane | Témoin nightly | Écart | Fichiers |
|--------|----------------|---------|----------------|-------|----------|
| la nightly elle-même, contre le stable | exemple, froid, configuration finale | 3,948 s (3,912 – 4,013) ; reprise 4,043 s | stable 4,048 s (`1703784`, même configuration) | dans le bruit | `nightly-exemple-cold-temoin-final*.json`, `build-time-exemple-cold.json` |
| la nightly elle-même | exemple, incrémental, configuration finale | 0,163 s (0,160 – 0,164) | stable 0,161 s | aucun | `nightly-exemple-incremental-temoin-final.json` |
| `-Zthreads=8` | exemple, froid, configuration finale | 4,214 s (3,907 – 4,571) ; reprise 3,888 s (3,794 – 4,054) | 3,948 s ; reprise 4,043 s | +7 %, puis −4 % : **aucun gain lisible** | `nightly-exemple-cold-threads8-final*.json`, `nightly-exemple-cold-temoin-final*.json` |
| `-Zthreads=8` | exemple, incrémental, configuration finale | 0,165 s (0,163 – 0,170) | 0,163 s | aucun | `nightly-exemple-incremental-threads8-final.json` |
| `-Zthreads=8` | exemple, froid, configuration d'origine | 5,308 s ; reprise 5,153 s | 5,586 s ; reprise 5,574 s | −5 % à −8 % | `nightly-exemple-cold-threads8*.json`, `nightly-exemple-cold-temoin*.json` |
| `-Zthreads=8` | moteur, froid / incrémental | 0,550 s / 0,105 s | 0,509 s / 0,099 s | dans le bruit | `nightly-moteur-*-threads8.json`, `nightly-moteur-*-temoin.json` |
| Cranelift | voir plus haut | −9 % à froid sur la configuration finale, rien en incrémental | | | |

**Ce que la nightly ferait gagner sur le squelette : rien sur le build incrémental, au
plus 9 % sur un build à froid de l'exemple avec Cranelift, au prix des défauts écrits
plus haut.** Le canal reste stable (DEC-045). À remesurer en P1, où le frontal du
compilateur aura du code à analyser.

Non mesuré, une ligne chacune (options relevées par la recherche sur le web du
2026-11-17 faite pour ce lot, hors du dépôt ; sa synthèse ira dans
`docs/design/workspace.md`) :

- `-Zshare-generics` : utile quand des génériques se partagent entre crates ; aucune
  crate du squelette n'en a.
- `-Zembed-metadata=no` : réduit surtout la place sur disque et `cargo check` ; aucun
  des deux n'est mesuré ici.
- `feature-unification = "workspace"` : ne sert qu'avec des dépendances partagées entre
  membres, que le squelette n'a pas.
- `-Zprofile-hint-mostly-unused`, `-Zhint-min-opt-level` : visent de grosses
  dépendances peu utilisées, absentes du squelette.
- `-Zchecksum-freshness` : ne sert qu'à des copies de dossiers de build, non mesurées.
- `-Zfine-grain-locking` : ne sert qu'à des builds concurrents sur un même dossier,
  exclus par le protocole.
- `-Zsection-timings`, `-Zmem-stats`, `-Zbuild-analysis` : outils d'analyse, sans effet
  sur la durée.
- TPDE et « Relink Don't Rebuild » : pas disponibles dans cette nightly d'après l'état
  de l'art ; non vérifié.

### Arbres de travail (tâche 11)

Le premier build dans un arbre neuf est un build à froid à un chemin neuf, registre de
Cargo chaud : la mesure à froid, qui part d'un dossier de build vide à un chemin neuf.

| Charge | Premier build d'un arbre neuf | Fichier |
|--------|------------------------------:|---------|
| moteur | 0,636 s (0,621 – 0,652) | `bench/resultats/P0/build-time-moteur-cold.json` |
| exemple | 4,048 s (4,002 – 4,149) | `bench/resultats/P0/build-time-exemple-cold.json` |

**Recommandation : pas de cache de build partagé entre arbres pour l'instant.** Un arbre
neuf coûte environ 4 s de build, sous le seuil de C-1 : il n'y a rien à amortir. Un
dossier de build partagé sérialiserait les builds de lots qui tournent en parallèle (un
verrou par dossier) et ne partagerait rien d'utile pour les crates du workspace, dont
l'empreinte dépend du chemin ; `sccache` ne met en cache ni les crates compilées en
incrémental ni celles qui passent par l'éditeur de liens (exécutables, macros
procédurales), d'après sa documentation lue pour l'état de l'art du lot.

**Non mesuré** : `sccache`, un dossier de build partagé, le clonage APFS d'un dossier de
build (`cp -c`), faute d'outil installé pour le premier et parce qu'aucun coût ne le
demande pour les deux autres. **La question se repose en P1**, avec les
premières dépendances externes (`serde`, `clap`, `rmcp` et les crates de macros qu'elles
tirent), et doit être tranchée chiffres à l'appui avant P2, où arrivent les grosses
(`winit`, `objc2-metal`, `shader-slang`), puis `joltc-sys` (P5) et `wasmtime` (P7).

## Comparaison avec Unreal

Sans objet.

## Format du résultat

`t3dd.build-time.v1`, écrit par l'outil : commande de l'outil et commande mesurée, date,
commit, changements de l'arbre, machine (modèle, puce, mémoire, système, alimentation,
mode d'énergie), toolchain (cargo, rustc, LLVM, éditeur de liens, compilateur C),
variables d'environnement qui pèsent sur un build, fichiers de configuration de Cargo et
leur empreinte, paramètres, nombre d'unités, chaque essai (durée, unités recompilées),
état thermique avant et après, médiane, plus court, plus long.

Ce que le résultat n'enregistre pas, noté ici : les autres programmes qui tournent
(relevé à côté, `*.conditions.txt`), le SDK effectivement employé quand `SDKROOT` n'est
pas posé (Xcode 27.2, `MacOSX27.2.sdk`), la version de Xcode, l'arbre de travail
parent dont Cargo lit la configuration (seule son empreinte y est).

## Seuils

| Métrique | Seuil | Source |
|----------|-------|--------|
| build incrémental en dev d'une crate feuille, médiane de 5 essais | < 5 s | C-1, `docs/regles/05-criteres-chiffres.md` |

## Pièges connus

- **La variable `CI`** : depuis Cargo 1.99, l'incrémental est coupé par défaut quand
  elle est posée. Une mesure lancée avec elle ne chronomètre pas le build d'un
  développeur. L'outil l'enregistre ; elle n'était pas posée cette nuit.
- **Cargo 1.100** change la disposition du dossier de build. La toolchain est épinglée à
  1.99.1 pour cette raison. La nightly 1.102, qui a la nouvelle disposition, a fait
  tourner l'outil sans erreur à froid et en incrémental (la mesure sans changement n'y a
  pas été lancée), ce qui ne remplace pas ses tests.
- **Un résultat écrit dans l'arbre** est un changement d'arbre pour la mesure suivante,
  et il est copié avec le workspace : écrire hors de l'arbre (`--output`), committer
  ensuite.
- **Un chemin sous le dossier personnel** : l'outil le remplace par `<home>`, mais un
  `--build-dir` absolu serait publié tel quel. Les résultats d'ici gardent le dossier par
  défaut, relatif ; aucun ne contient le dossier personnel ni le nom de l'utilisateur.
- **Un arbre de travail rangé dans le dépôt principal** (`.claude/worktrees/…`) lit aussi
  le `.cargo/config.toml` du dépôt principal, celui de la branche qui y est extraite :
  Cargo remonte les dossiers parents. Ses tableaux s'ajoutent à ceux de l'arbre : le
  compilateur reçoit deux fois `-C target-cpu=apple-m1` (vu dans `cargo build -v`), sans
  effet. Une configuration différente sur
  l'autre branche se mélangerait à celle du lot. Le résultat liste le fichier et son
  empreinte.
- **`RUSTFLAGS`** remplace les options de `.cargo/config.toml` au lieu de s'y ajouter :
  une variante se passe par `--config`, jamais par lui.
- **Une machine qui n'est pas au repos** : un build à froid de l'exemple est surtout en
  série (le client C++ est une seule unité), mais une série lancée pendant que deux
  processus prenaient 300 % chacun a été écartée, puis refaite (`nightly-exemple-cold-temoin-native`).
  Lire les écarts de moins de 3 % comme du bruit.
- **rustup se met à jour lui-même** quand on installe une toolchain sans
  `--no-self-update` : c'est arrivé cette nuit (1.29.1 vers 1.29.3).
