# Banc — prep-commandes-compilation

Banc préparatoire de P1 (`docs/regles/03-techniques-de-pointe/00-sommaire.md`, « Mesurer avant la
porte »), banc 4 de la demande de l'architecte de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`
(`docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md`, qui fait foi). Il ne mesure que des
bibliothèques tierces ; aucune logique du moteur, aucune crate.

| | |
|---|---|
| **Critères couverts** | aucun critère chiffré ; choix de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/003-commandes-architecture.md` §3.1.1, `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/004-commandes-la-declaration-d-une-commande.md` §3.3.1, `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §10 et §12 : raison de l'écart « pas de `schemars` dans nos crates » (a) ; poids de build de la pile de l'outil `t3dd` (b) ; build et taille d'exécutable des formes A, B, C côté hôte, pour la règle commune (c) ; poids de build de chaque dépendance seule, pour D14 et DEC-102 (d) |
| **Chantier d'introduction** | P1 |
| **Commande** | depuis la racine du dépôt : `cargo run --locked --manifest-path bench/prep-commandes-compilation/Cargo.toml --target-dir target/bench/prep-commandes-compilation --` ; sur une machine qui travaille à côté (DEC-103) : `T3DD_BENCH_ALLOW_COMPILERS=1 T3DD_BENCH_WAIT_LIMIT_SECONDS=0` devant (voir « Pièges connus » : ici, d'autres compilations faussent directement ce qu'on mesure) |
| **Sortie** | `bench/resultats/P1/prep-commandes-compilation.json` ; les journaux de chaque build (`build-<feuille>-t<rang>.log` pour un essai mesuré, `build-<feuille>-w<rang>.log` pour un essai d'échauffement, le rang compté parmi les essais de même sorte à partir de 0, comme `trials[].trial` et `warmup_trials[].trial` ; chaque entrée donne dans `logs` le nom réel du journal de chacune de ses feuilles, dans l'ordre de `order` (`leaf-h-a` dans `order`, `build-h-a-t0.log` dans `logs`) ; la commande et la sortie de Cargo) dans `bench/resultats/brut/prep-commandes-compilation/<date>/`, ignoré par git |
| **Durée** | d'après la mesure de `4979a19` (machine pas au repos) : 737 s pour 5 essais des 17 feuilles, soit **environ 15 min** de builds avec l'essai d'échauffement en plus, précédés d'un `cargo fetch`, de la pause de 60 s et de l'attente réglée (voir « Durée ») |

**Résultats : un résultat mesuré sur `4979a19` existe**
(`bench/resultats/P1/prep-commandes-compilation.json`), **d'avant les corrections de l'audit**
(CO-12 : l'essai à froid y entrait dans les médianes ; format ancien, sans échauffement). Il
sera remplacé par la remesure de ce banc corrigé ; ses chiffres ne valent pas pour le banc
tel qu'il est ici. Il a été écrit avant DEC-130 : son texte de la règle (a)
(`rules.a_schemars.rule`) et ses lectures (`cold_reading`, `incremental_reading`) portent encore
les seuils d'origine ; ses verdicts de bruit, que la règle lit maintenant, sont `a faster` à
froid et à l'incrémental des 50 types, ce qui donne `justified_by_the_build_too` à `true`, comme
il l'écrit. Il a aussi été écrit avant que `bench/shared/` masque le dossier temporaire du
système : son `bench_settings.temporary_folder` portait le chemin de la machine
(`/private/var/folders/…/T`), remplacé à la main par `<temp>`, comme le masquage l'écrit
aujourd'hui, sans toucher à aucun autre champ.

## Question tranchée (de la demande)

(a) Le design n'utilise pas `schemars` dans les crates du cœur (les schémas viennent de la
réflexion du moteur) : quel temps de build cela évite-t-il ? (b) Quel est le poids de build de
la pile du programme `t3dd` (relais), qui n'entre pas dans le moteur ? (c) Côté hôte : que
coûtent au build, et à la taille de l'exécutable d'un jeu qui prend le module `link`, les
formes A, B et C du point d'entrée ? (d) Quel est le poids de build de chaque dépendance du
design prise seule (DEC-102 : le design en donne le nombre de paquets tirés, pas le temps) ?

## Candidates : les feuilles

Un workspace à part, `leaves/` (manifeste virtuel, un seul `Cargo.lock` : les mêmes versions
dans chaque feuille), une crate par ensemble de dépendances, avec les versions et les options
du tableau de la demande :

| Feuille | Ce qu'elle tire | Forme |
|---------|-----------------|-------|
| `leaf-a-empty` | A : `serde` 1.0.229 (`derive`) + `serde_json` 1.0.154 (`preserve_order`) | bibliothèque vide |
| `leaf-a-types` | A, et 50 structures qui dérivent `Serialize` et `Deserialize` | bibliothèque |
| `leaf-b-empty` | B : A + `schemars` 1.2.3 (sans défaut, `derive`, `std`, `preserve_order`) | bibliothèque vide |
| `leaf-b-types` | B, et les mêmes 50 structures qui dérivent aussi `JsonSchema` | bibliothèque |
| `leaf-c` | C : `tokio` 1.54.1 (`rt`, `net`, `io-util`, `io-std`, `time`, `sync`) + `rmcp` 3.10.0 (`server`, `transport-io`, `transport-streamable-http-server`) + `hyper` 1.12.0 (`server`, `http1`) + `hyper-util` 0.1.21 (`tokio`, `server`, `http1`) + `clap` 4.6.8 (`std`, `help`, `usage`, `error-context`, `suggestions`) | bibliothèque vide |
| `leaf-h-a` | H-A : bibliothèque standard + `nix` 0.32.0 (`socket`, `user`) | exécutable : le serveur d'écho de `prep-commandes-socket`, forme A |
| `leaf-h-b` | H-B : `mio` 1.2.5 (`os-poll`, `net`, `os-ext`) + `nix` | exécutable : le même serveur, forme B |
| `leaf-h-c` | H-C : `tokio` (`rt`, `net`, `io-util`, `time`, `sync`) | exécutable : le même serveur, forme C |
| `leaf-witness` | rien | exécutable témoin, qui ne fait rien |
| `leaf-d-nix`, `-d-mio`, `-d-tokio` (options de l'hôte), `-d-serde-json`, `-d-rmcp`, `-d-hyper` (avec `hyper-util`), `-d-clap`, `-d-schemars` | D : chaque dépendance seule | bibliothèque vide |

Les trois feuilles H appellent `prep_commandes_echo::host_main()` (une même fonction pour les
trois formes, sans logique du moteur ; `bench/prep-commandes-common/README.md`), chacune avec
une seule forme et sans les options par défaut ni `report` : elles ne lient que leurs propres
dépendances. Les 50 structures (`leaf-a-types`, `leaf-b-types`) : 5 à 8 champs chacune, de
tous les types courants (entiers, réels, chaînes, booléens, vecteurs, options), chacune
imbriquant la structure d'avant-avant, une sur cinq listant aussi une structure antérieure,
chaque champ documenté (`schemars` en fait des descriptions) ; fichier généré une fois et
versionné. Chaque feuille porte la ligne `REVISION: u32 = 0;`, que le banc modifie pour le
build incrémental.

## Ce que le banc mesure, face à la demande

| La demande | Ce que fait le banc |
|------------|---------------------|
| build à froid, build incrémental après la modification d'une ligne (crate de 50 types, ou exécutable d'écho), build sans changement | pour chaque feuille : build `dev` dans un dossier de build vide ; puis la ligne `REVISION` changée (dans la crate de 50 types pour A et B, dans `main.rs` pour H, dans la feuille elle-même pour les autres) et build ; puis build sans changement. Durée murale du processus `cargo` ; paquets compilés comptés dans sa sortie (« Compiling ») : la modification doit en compiler au moins un, le build sans changement aucun, sinon le banc échoue |
| médiane de 5 essais | **d'abord un essai d'échauffement** (`T3DD_PREP_COMPILATION_WARMUP_TRIALS`, 1, au moins 1), fait comme les autres, **jeté** : une précaution que l'audit demande (CO-12), le premier essai pouvant payer ce qui serait froid dans la machine (le cache de pages des sources et du registre, le premier `rustc`) ; rien ne l'a montré jusqu'ici : dans le seul résultat mesuré (`4979a19`, machine chargée), l'essai 0 est au contraire le plus court (133 s, puis 149, 161, 151 et 143 s), et le plus court à froid pour 14 feuilles sur 17, ce qui ressemble à une dérive de la machine, pas à un démarrage à froid ; `warmup_leaves` de la remesure le tranchera. Il n'entre dans aucune statistique ; seule la règle (c) le lit, pour refuser une taille d'exécutable qui bouge ; il est publié à part (`warmup_trials`, `warmup_leaves` : les secondes de chaque build, sans statistique). Puis 5 essais mesurés (`T3DD_PREP_COMPILATION_TRIALS`) ; médiane, quartiles, écart interquartile, min, max ; l'ordre des feuilles est **tiré d'une graine** (`T3DD_PREP_COMPILATION_SEED`, écrite dans le résultat), tiré à nouveau à chaque essai (graine + rang de l'essai, l'échauffement compté : avec un échauffement, le premier essai mesuré tire son ordre de la graine + 1), et écrit pour chaque essai (`trials[].order`, `warmup_trials[].order`) : aucune feuille ne suit toujours la même. Un build à froid doit compiler à chaque essai le même nombre de paquets, non nul, qu'au premier (l'échauffement compris), sinon le banc échoue |
| profil `dev`, toolchain 1.99.1 | le profil `dev` du moteur (`opt-level = 1`, `debug = "line-tables-only"`, incrémental, dépendances en `opt-level = 3` sans débogage), redit par `--config` ; le serveur d'écho des feuilles H, hors du workspace des feuilles, est une crate du genre du moteur : il prend en `dev` le profil d'une crate du moteur (`opt-level = 1`, `debug = "line-tables-only"`), pas celui d'une dépendance ; niveau de CPU : le plancher que `.cargo/config.toml` du dépôt donne à la cible de la machine (lue par `rustc -vV`), lu dans ce fichier au départ (`apple-m1` pour `aarch64-apple-darwin` ; aucun niveau, celui de la cible, pour une cible qu'il ne nomme pas), et redit par `--config` (une copie hors du dépôt ne lit pas ce fichier) ; toolchain du dépôt, Rust 1.100.0 (DEC-118), et non 1.99.1 comme la demande, écrite avant : son `rust-toolchain.toml` est copié dans chaque copie, si bien que les builds prennent la toolchain que le résultat relève |
| avec la commande du banc `bench/temps-de-build` si elle s'y prête | **elle ne s'y prête pas** : la mesure `dev.build_time.measure` (et sa série, `dev.build_time.run_series`, qui a remplacé au lot `core-LT2` le script `measure.sh` qui la lançait alors) mesure le workspace du moteur dans une copie de l'arbre, pas un projet arbitraire ; le banc chronomètre `cargo build` lui-même, avec les mêmes refus (variables qui changeraient un build, compilateurs qui tournent) et les mêmes relevés de la machine (`bench/shared/`) |
| H-A, H-B, H-C : build `release` à froid, taille de l'exécutable `release` (symboles retirés comme le profil du dépôt), différence avec un exécutable témoin | build `release` à froid (profil `release` du moteur redit par `--config`, `strip = "symbols"`, au niveau de CPU de la machine, `native` lu par `rustc` (son nom, et l'écart d'extensions s'il en diffère), ou donné par `T3DD_PREP_COMMANDES_CPU` : `apple-m2` sans écart sur la machine de mesure) de chaque feuille H et du témoin, à chaque essai (l'échauffement publié à part) ; taille en octets de l'exécutable produit **à chaque essai**, si elle est la même à chaque essai, **l'échauffement compris** (comme le nombre de paquets compilés ; sinon la règle (c) ne la lit pas : `null`), et sa différence avec le témoin |

Chaque build tourne **hors ligne** (`--offline`) et **verrouillé** (`--locked`), dans une copie
des feuilles, du serveur d'écho et de `rust-toolchain.toml` faite pour cet essai et cette
feuille dans le dossier temporaire (`T3DD_PREP_COMMANDES_TMPDIR`, jamais dans le dépôt), avec ses
dossiers de build à l'intérieur ; la copie est retirée après la feuille. La copie a **le même
chemin** pour chaque essai et chaque feuille (`copy`, dans le dossier du lancement), et ce
chemin est de plus remplacé par `/copy` dans ce qui est compilé (`--remap-path-prefix`, dans
les drapeaux du niveau de CPU) : la taille d'un exécutable ne dépend pas de l'endroit où il est
construit (le chemin absolu du serveur d'écho, dépendance par chemin, restait sinon dans
l'exécutable `release`). Les paquets sont téléchargés et décompressés une fois, avant la mesure
(`cargo fetch --locked`) : « à froid » veut dire un dossier de build vide, le cache des sources
de Cargo étant déjà rempli. **Un build qui attend le verrou du cache de paquets de Cargo** (« Blocking
waiting for file lock » : un autre Cargo tourne) **est refusé**, cette attente étant dans son
temps : l'essai de cette feuille est refait une fois, à la même place dans l'ordre, dans une
copie neuve (le message le dit, et `trials[].made_again_after_a_lock_wait` nomme la feuille) ;
si le build refait attend encore, le banc s'arrête.

**Ce qui n'est pas mesuré** : le build d'un vrai jeu qui prend `link` (aucun code du moteur
n'existe) ; Linux et Windows ; le temps de lien seul ; un autre lieur.

## Règles de décision (recopiées de la demande)

(a) **Règle de décision, lue avec DEC-130.** « Si B − A est **au-delà du bruit** (DEC-103, sur
les médianes de 5 essais), à froid ou sur l'incrémental de la crate de 50 types, quelle que soit
sa taille, l'écart à la stack (pas de `schemars` dans le cœur) est justifié aussi par la
compilation ; dans le bruit, il ne l'est que par l'unicité de la réflexion (D5), et le design le
dira. Aucun seuil de durée ni de part ne s'y ajoute. » Les seuils d'origine (1,0 s à froid,
10 % à l'incrémental) sont retirés par DEC-130 : le banc ne les lit plus. C et D sont publiés
pour D14 et DEC-102, sans seuil : cette pile ne compile que pour le programme `t3dd`, jamais
pour un jeu. H-A, H-B, H-C : publiés, et utilisés par la règle commune pour départager deux
formes qui tiennent toutes deux les budgets de latence (la plus légère en taille d'exécutable,
puis en build à froid).

Ce que le résultat en écrit (`result.rules`) :

- `a_schemars` : pour les 50 types, à froid et à l'incrémental, le verdict de la règle du bruit
  entre les médianes de A et de B (`cold_verdict`, `incremental_verdict` : `a faster`, `b
  faster`, `in the noise`, `not measured`) et sa lecture (`justified` : B coûte plus que A
  au-delà du bruit, quel que soit l'écart ; `in the noise` ; `b not dearer` : B coûte moins au-delà
  du bruit ; `not measured` : une mesure manque, ou une feuille a moins d'essais que
  `T3DD_PREP_COMPILATION_RULE_MIN_TRIALS`, écrit dans `min_trials`) ; à côté, sans seuil, B − A à
  froid (secondes, médianes) et B ÷ A − 1 à l'incrémental ; les mêmes chiffres pour les feuilles
  vides ; `justified_by_the_build_too` : `true` si l'une des deux lectures est `justified`, sinon
  `null` si une mesure manque ou si les essais sont trop peu nombreux (un seul essai n'a pas
  d'écart interquartile), sinon `in the noise` si l'une est dans le bruit (l'unicité de la
  réflexion seule, et la mesure se refait), sinon `false` (B ne coûte pas plus, aux deux). Le
  texte de la règle (`rule`) cite la règle du bruit par le texte commun de `bench/shared`
  (`noise_rule_text`) depuis le lot de nettoyage du 2026-11-19 : « (DEC-103, the noise rule of
  bench_runner between two medians (noise_gap), no step of the clock given: a gap is read only
  past 2 times the larger interquartile range of the two; otherwise: in the noise) » ; avant :
  « (DEC-103: the gap of the medians past twice the larger interquartile range) ». Le reste du
  texte et les verdicts ne changent pas ;
- `c_host_forms` : la taille du témoin, et pour A, B, C la taille (lue seulement si elle est la
  même à chaque essai, l'échauffement compris ; à côté, les tailles de chaque essai mesuré, `executable_bytes_by_trial`, et de l'échauffement, `warmup_executable_bytes_by_trial`), l'écart au témoin, les médianes des
  builds `release` et `dev` à froid et de l'incrémental, rangées de la plus légère à la plus
  lourde (taille, puis build à froid) ;
- (b) et (d) : les feuilles `leaf-c` et `leaf-d-*` dans `result.leaves`.

## Réglages

| Réglage | Défaut | Rôle |
|---------|--------|------|
| `T3DD_PREP_COMPILATION_LEAVES` | les 17 feuilles | feuilles mesurées, par leur nom sans `leaf-` ; une partie des feuilles, ou des feuilles pesées, nomme le résultat d'après elle, jamais `prep-commandes-compilation.json` |
| `T3DD_PREP_COMPILATION_TRIALS` | `5` | essais mesurés de chaque build |
| `T3DD_PREP_COMPILATION_WARMUP_TRIALS` | `1` | essais d'échauffement de chaque build, faits d'abord, jetés de toute statistique (seule la règle (c) les lit, pour refuser une taille qui bouge), publiés à part ; au moins 1 |
| `T3DD_PREP_COMPILATION_RULE_MIN_TRIALS` | `3` | essais de chaque feuille dont la règle (a) a besoin ; en dessous, elle dit `not measured` ; au moins 2 ; si `T3DD_PREP_COMPILATION_TRIALS` est en dessous, le banc le dit au départ par un avertissement (il fait tous ses builds, et la règle (a) ne peut dire que `not measured`) |
| `T3DD_PREP_COMPILATION_RELEASE_LEAVES` | celles de `h-a,h-b,h-c,witness` qui sont mesurées (aucune si aucune ne l'est) | feuilles construites aussi en `release` et pesées, parmi ces quatre et parmi les feuilles mesurées (une liste donnée qui en nomme une autre est refusée) ; vide (`""`) : aucune |
| `T3DD_PREP_COMPILATION_SEED` | `20261117` | graine de l'ordre des feuilles, écrite dans le résultat ; tiré par SplitMix64, le générateur commun aux bancs (`bench/shared/src/split_mix.rs`), sans étiquette ni mélange : l'ordre d'un essai (échauffement compris) part de la graine plus le rang de l'essai, en addition modulo 2⁶⁴, et le générateur reçoit ce nombre tel quel |
| `T3DD_PREP_COMMANDES_TMPDIR` | `$TMPDIR`, sinon `/tmp` | dossier des copies et de leurs builds, hors du dépôt, retiré à la fin |
| `T3DD_PREP_COMMANDES_CPU` | celui de la machine | niveau de CPU des builds `release` ; non posé ou vide : celui de la machine, que `rustc --print target-cpus` nomme (`native`, « currently … ») ; un niveau donné est refusé s'il est inconnu de `rustc`, s'il vaut `native`, ou s'il active une extension que la machine n'a pas (`bench/prep-commandes-common/README.md`) |
| `T3DD_BENCH_*` | voir `bench/shared/README.md` | verrou, refus, pause, attente, relevés |

Le nombre de tâches de Cargo n'est pas réglé : celui de Cargo par défaut (les cœurs logiques),
comme un build du moteur. Les variables qui changeraient un build (`RUSTFLAGS`,
`CARGO_PROFILE_*`, `CARGO_INCREMENTAL`…) sont refusées, comme dans `prep-maths`.

## Métriques

| Métrique | Unité | Définition |
|----------|-------|------------|
| `leaves[].dev.cold`, `incremental`, `no_change` | s | durée murale de `cargo build`, statistiques sur les essais (`p50` : médiane) ; les valeurs de chaque essai à côté (`*_seconds`) |
| `leaves[].dev.packages_compiled_*` | nombre | paquets que Cargo dit compiler, par essai |
| `leaves[].release.cold` | s | build `release` à froid, mêmes statistiques |
| `leaves[].release.executable_bytes` | octets | taille de l'exécutable, par essai mesuré ; `warmup_executable_bytes` : par essai d'échauffement ; `executable_bytes_same_every_trial` : la même à chaque essai, l'échauffement compris |
| `warmup_leaves[]` | s, octets | l'échauffement, à part : les secondes de chaque build (`dev.cold_seconds`, `incremental_seconds`, `no_change_seconds`, `release.cold_seconds`) et la taille de l'exécutable, par essai d'échauffement, sans statistique ; aucune règle n'en tire de chiffre ; la règle (c) s'en sert pour vérifier que la taille ne bouge pas |

## Format du résultat

L'enveloppe de `bench/shared/`, puis `result` : `toolchain`, `resolved_versions` (`serde`,
`serde_json`, `schemars`, `tokio`, `rmcp`, `hyper`, `hyper-util`, `clap`, `mio`, `nix`, avec
leur licence), `noise_rule` (le texte de `bench/prep-commandes-common/`, voir sa fiche), `seed`, `warmup_trials` puis `trials` (ordre, durée et conditions
après chaque essai, l'échauffement à part), `rules`, `leaves`, `warmup_leaves`. Les réglages effectifs (`bench_settings`) disent les profils et les niveaux donnés : `dev_cpu`, `release_cpu`, et `release_cpu_level` (ce que `CpuLevel::written` écrit : l'hôte, le nom du niveau, l'architecture, les extensions de `native`, celles du nom seul, l'écart entre les deux, celles du niveau par défaut, la commande qui a lu chacune et le dossier où elles ont été lues ; pour un niveau donné par `T3DD_PREP_COMMANDES_CPU`, `level_read_with` et `native_features_read_with` le disent, et l'écart est vide).

## Durée

D'après la mesure de `4979a19` (`bench/resultats/P1/prep-commandes-compilation.json`), faite
sur une machine qui n'était pas au repos (charge de 516 % après la mesure, au-delà de la limite
de 400 %) : 737 s pour les 5 essais des 17 feuilles (133, 149, 161, 151 et 143 s), soit environ
2,5 min par essai, et 70 s de build, de pause et d'attente avant. Avec l'essai d'échauffement,
qui fait les mêmes builds, **environ 15 min** de builds, plus le `cargo fetch`, la pause et
l'attente. Sur une machine calme, ce peut être moins. Le champ `seconds` du résultat,
`warmup_trials[].seconds` et `trials[].seconds` donneront la durée de la remesure.

## Limites et choix faits sans la demande

- **La toolchain** : Rust 1.100.0 (DEC-118), et non 1.99.1 comme la demande, écrite avant.
- **Les feuilles vides nomment leurs dépendances** (`use serde as _;`…, dans leur source, et
  `serde_json` dans les deux crates de 50 types) : `[workspace.lints.cargo]
  unused_dependencies = "deny"` refuse sinon une dépendance qu'aucun code ne nomme. Le
  compilateur lit désormais ces dépendances à chaque build de la feuille, comme pour une crate
  qui s'en sert ; aucun paquet ni aucun code en plus.
- **Une seule fonction pour H** : le serveur d'écho de `prep-commandes-socket`, appelé par
  `host_main()` ; une ligne `std::hint::black_box(REVISION)` de plus dans chaque `main`, la même
  pour les trois formes et le témoin.
- **« Crate feuille vide »** : une bibliothèque qui dépend des paquets et ne les appelle pas
  (le compilateur les compile entièrement : une dépendance n'est pas élaguée avant le lien).
- **Le paquet de la crate de 50 types** porte lui-même les dépendances A ou B : la demande
  parle d'« une crate de 50 structures » ; le build à froid de `leaf-*-types` compte donc les
  dépendances et les dérivations, l'incrémental seulement la crate.
- **Les paquets `cc`, `find-msvc-tools`, `shlex`** que le profil `dev` du dépôt met au niveau 0
  sont dans `Cargo.lock` (par `iana-time-zone-haiku`) mais jamais construits sous macOS : ces
  lignes ne sont pas redites.
- **Le contrôle de conformité** refuse le suffixe `_unchecked` et prend `&'static mut` pour
  un `static mut` : aucun des deux n'est employé ; rien n'a dû être contourné.
- Aucun `unsafe` dans le banc.

## Licences

`cargo deny` avec le `deny.toml` de la racine, sans exclusion, sur le workspace des feuilles
(et sur chaque feuille, par `tools/check.sh bench`) : `serde`, `serde_json`, `clap` (MIT OR
Apache-2.0), `schemars`, `tokio`, `mio`, `nix`, `hyper`, `hyper-util` (MIT), `rmcp`
(Apache-2.0). Un doublon de `syn` est signalé (avertissement, permis par `deny.toml`).

## Comparaison avec l'app de référence

Sans objet : un banc préparatoire compare des bibliothèques tierces.

## Pièges connus

- **D'autres compilations sur la machine faussent directement la mesure** (elles prennent les
  mêmes cœurs que Cargo). DEC-103 permet de lancer quand même : le résultat dit la charge avant,
  après chaque essai et après ; une mesure sur machine calme reste ce qui tranche.
- **Un autre Cargo qui prend le verrou du cache de paquets** pendant un build mesuré fait refaire
  l'essai de la feuille une fois, dans une copie neuve ; une seconde attente arrête le banc (le
  build l'attendait, dans son temps) : `T3DD_BENCH_ALLOW_COMPILERS=1` laisse lancer le banc à
  côté d'autres compilations, pas mesurer à travers leur verrou.
- La limitation thermique : environ 15 min de builds sur tous les cœurs ; la pression thermique
  est relevée après chaque essai, et l'ordre des feuilles est tiré à nouveau à chaque essai.
- Le cache de fichiers du système : les sources des paquets sont lues depuis le cache de Cargo,
  qui pourrait être froid au premier essai. Par précaution (CO-12), le premier essai est un
  échauffement jeté (avec un seul essai mesuré, `T3DD_PREP_COMPILATION_TRIALS=1`, la médiane
  aurait sinon été celle de ce premier essai) : ses chiffres sont publiés à part, aucune médiane
  ne les lit. Que ce premier essai soit vraiment plus lent n'est pas établi : à `4979a19`, il
  était le plus court (voir « Ce que le banc mesure ») ; `warmup_leaves` de la remesure le
  dira.

## Essai à blanc

Le 2026-11-19, sur le commit `05cfd39` de `lot/P1-bancs-commandes-dec130` (la règle (a) lue par
DEC-130, le niveau de CPU lu sur la machine), en Rust 1.100.0, machine occupée par d'autres
travaux (charge de 676 % après), lancé depuis une session d'agent, arbre propre, à la racine du
dépôt : `T3DD_BENCH_COOLDOWN_SECONDS=0 T3DD_BENCH_ALLOW_COMPILERS=1
T3DD_BENCH_WAIT_LIMIT_SECONDS=0 T3DD_PREP_COMPILATION_LEAVES=a-types,b-types,h-a
T3DD_PREP_COMPILATION_TRIALS=3 cargo run --manifest-path
bench/prep-commandes-compilation/Cargo.toml --target-dir target/bench/prep-commandes-compilation
-- --trial --output <fichier hors du dépôt>`, résultat et journaux effacés ensuite (DEC-131). Ce
n'est pas une mesure. Un premier lancement, avec `witness` en plus, s'est arrêté comme prévu :
le build `release` de `leaf-h-a` a attendu deux fois le verrou du cache de paquets de Cargo
(d'autres agents compilaient). Le second a montré que les niveaux sont lus : `dev_cpu`
`apple-m1` (le plancher de `aarch64-apple-darwin` dans `.cargo/config.toml`), `release_cpu`
`apple-m2` (lu sur la machine par `rustc`), les journaux des
builds les donnant à `rustc` ; que la règle (a) ne lit plus que les verdicts de bruit
(`cold_verdict` et `incremental_verdict` à `a faster`, d'où `justified` et
`justified_by_the_build_too` à `true`), les écarts publiés à côté sans seuil ; et que le dossier
temporaire est écrit `<temp>`. Aucun chiffre de cet essai n'est une mesure. Depuis, le code du
banc a changé par : `d0ff6d8` (le niveau pris au `CpuLevel` de `bench/shared/`, l'hôte lu pour
la clé des drapeaux) ; `fb60826` (le verdict typé de la règle (a), `Gap` lu par `Reading::of`
au lieu de mots retraduits ; `native` refusé comme niveau donné) ; `165c2c7` (les builds
`release` reçoivent l'écart entre `native` et son nom, après le niveau ; la clé de l'hôte entre
guillemets) ; `e299945` (les mots du verdict écrits par `verdict_words`, le drapeau de l'écart
écrit une fois par `gap_flag`) ; `e24158b` (un niveau donné qui active une extension absente de
la machine est refusé) ; `d7bcef5` (`verdict_words` passe par `named_verdict`, mêmes mots).
Rien n'a été relancé depuis : d'après le code, les mots des verdicts sont les mêmes, et l'écart
lu sur cette machine est vide (essai de `prep-commandes-socket` sur `165c2c7`). Le lot de nettoyage du 2026-11-19 remplace `gap_flag` par `CpuLevel::target_feature_flag` de `bench/shared/`, la même écriture de l'écart, et le mot « in the noise » de la lecture de la règle (a) par celui de la règle commune (`IN_THE_NOISE`), le même.

Le 2026-11-18, sur le commit `46fbee4` de `lot/P1-audit-commandes` (depuis, le code du banc n'a
changé que par le commentaire de `run_trials`, en `3e0dab8` et `958021a` ; rien de ce qu'il
exécute),
machine occupée par d'autres travaux, lancé depuis une session d'agent, arbre propre, à la
racine du dépôt : `T3DD_BENCH_COOLDOWN_SECONDS=0 T3DD_BENCH_ALLOW_COMPILERS=1
T3DD_BENCH_WAIT_LIMIT_SECONDS=0 T3DD_PREP_COMPILATION_LEAVES=a-empty,h-a,witness
T3DD_PREP_COMPILATION_TRIALS=2 cargo run --manifest-path
bench/prep-commandes-compilation/Cargo.toml --target-dir target/bench/prep-commandes-compilation
-- --trial --output <fichier hors du dépôt>`, résultat et journaux effacés ensuite (DEC-131). Ce
n'est pas une mesure. Un premier lancement s'est arrêté comme prévu : le build `release` de
`leaf-witness`, à l'échauffement, a attendu le verrou du cache de paquets de Cargo (un autre
Cargo tournait sur la machine), l'essai a été refait une fois, a attendu de nouveau, et le banc
s'est arrêté en le disant (« warm-up trial 1 of 1 »). Relancé dès qu'aucun Cargo ne tournait, il
a montré que chaque entrée de `warmup_trials` et de `trials` donne dans `logs` le nom réel du
journal de chaque feuille, dans l'ordre de `order`, et que ces journaux existent (`w0` pour
l'échauffement, `t0` et `t1` pour les essais mesurés) ; que la règle (c) et `leaves[].release`
publient la taille de l'échauffement à côté de celles des essais mesurés
(`warmup_executable_bytes_by_trial`, `warmup_executable_bytes`), la même ici, d'où
`executable_bytes_same_every_trial` à `true` ; et que le dossier temporaire est retiré.

Le 2026-11-18, après la relecture complète (tour 1), sur le commit `66f4313`, machine occupée,
lancé depuis une session d'agent, arbre propre, à la racine du dépôt :
`T3DD_BENCH_COOLDOWN_SECONDS=0 T3DD_BENCH_ALLOW_COMPILERS=1 T3DD_BENCH_WAIT_LIMIT_SECONDS=0
T3DD_PREP_COMPILATION_LEAVES=a-empty,h-a,witness T3DD_PREP_COMPILATION_TRIALS=2 cargo run
--manifest-path bench/prep-commandes-compilation/Cargo.toml --target-dir
target/bench/prep-commandes-compilation -- --trial --output <fichier hors du dépôt>`,
journaux effacés ensuite.
Ce n'est pas une mesure. Il a montré que les journaux s'appellent `w0` pour l'échauffement,
`t0` et `t1` pour les essais mesurés, comme `warmup_trials[].logs` et `trials[].logs` le
disaient alors par un gabarit (depuis, ils donnent le nom réel du journal de chaque feuille) ; que les messages nomment « warm-up trial 1 of 1 », puis « trial 1 of 2 » et « trial 2
of 2 » ; et que la taille des exécutables pesés, la même à l'échauffement et aux deux essais,
est lue par la règle (c).

Le 2026-11-18, après la correction de l'audit (CO-12), sur la machine de mesure occupée par
d'autres travaux, lancé depuis une session d'agent, sur le commit `b2ed962` de
`lot/P1-audit-commandes`, en Rust 1.100.0, arbre propre, à la racine du dépôt :
`T3DD_PREP_COMPILATION_LEAVES=a-empty,a-types,h-a,witness T3DD_PREP_COMPILATION_TRIALS=2
T3DD_BENCH_COOLDOWN_SECONDS=0 T3DD_BENCH_ALLOW_COMPILERS=1 T3DD_BENCH_WAIT_LIMIT_SECONDS=0
cargo run --locked --manifest-path bench/prep-commandes-compilation/Cargo.toml --target-dir
target/bench/prep-commandes-compilation -- --trial --output <fichier hors du dépôt>`,
`T3DD_PREP_COMPILATION_WARMUP_TRIALS` à son défaut (1), résultat hors du dépôt,
journaux effacés ensuite (DEC-131). Ce n'est pas une mesure. Il a montré que l'essai
d'échauffement est fait d'abord, pour chaque feuille, dans un ordre tiré comme les autres
(`warmup_trials`), qu'il n'entre dans aucune statistique (les médianes de `leaves` ne lisent
que les deux essais mesurés) et qu'il est publié à part, sans statistique (`warmup_leaves`,
builds `dev` et `release`) ; que les journaux de l'échauffement portaient alors le rang `t0`, ceux des
essais mesurés `t1` et `t2` (depuis, l'échauffement a les siens, `w0`, et les essais mesurés
repartent de `t0`, comme leurs entrées dans le résultat) ; que les builds à froid compilent le même nombre de paquets à
l'échauffement et aux essais mesurés ; que l'avertissement des essais trop peu nombreux pour la
règle (a) sort toujours ; et que les règles (a) et (c) sortent. La machine n'était pas au
repos : aucun chiffre n'est une mesure, aucun n'est publié.

Le 2026-11-18, avant cette correction, sur la machine de mesure occupée par d'autres travaux
(compilateurs en marche), lancé depuis une session d'agent, sur le commit `3131ab5` de ce lot (les corrections
de la conformité : la table `[workspace.lints.cargo]` des feuilles, et les feuilles vides qui
nomment leurs dépendances), en Rust 1.100.0 (DEC-118 ; `result.toolchain` le dit), arbre
propre : `T3DD_PREP_COMPILATION_LEAVES=a-empty,a-types,b-types,h-a,witness,d-nix
T3DD_PREP_COMPILATION_TRIALS=2 T3DD_BENCH_COOLDOWN_SECONDS=0 T3DD_BENCH_ALLOW_COMPILERS=1
T3DD_BENCH_WAIT_LIMIT_SECONDS=0`, sans `T3DD_PREP_COMPILATION_RELEASE_LEAVES`, `--trial`,
résultat hors de `bench/resultats/` (les journaux restent dans le dossier brut, ignoré par
git). Ce n'est pas une mesure. Le banc a dit au départ que `T3DD_PREP_COMPILATION_TRIALS = 2`
est sous `T3DD_PREP_COMPILATION_RULE_MIN_TRIALS = 3` et que la règle (a) ne peut dire que
`not measured`, puis a fait tous ses builds. Il a montré que chaque feuille se construit hors
ligne dans sa copie, au même chemin, avec la toolchain du dépôt, la table des lints de Cargo
comprise (aucune dépendance refusée) ; que la modification d'une ligne recompile la feuille
seule et que le build sans changement ne compile rien ; que les builds à froid compilent le
même nombre de paquets aux deux essais ; qu'en `release` le banc construit et pèse les seules
feuilles pesables mesurées, `h-a` et `witness`, et que leurs exécutables ont la même taille
aux deux essais ; que l'ordre des feuilles est tiré de la graine et change d'un essai à
l'autre ; que la règle (a) dit `not measured` sur ses deux lectures
(`justified_by_the_build_too` à `null`) et que la règle (c) sort ; qu'aucun build n'a attendu
le verrou de Cargo ; et que le dossier temporaire est retiré. La machine n'était pas au
repos : aucun chiffre n'est une mesure, aucun n'est publié.
