# workspace — amendement 1, suite 2
Index : [workspace.md](001-workspace-sommaire-et-validation.md) · [amendements](../../P1/008-modules-et-build/README.md)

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

**La page `docs/help/en/tools/workspace-tools.md`** est réécrite à chaque passe qui change une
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
`docs/help/en/tools/workspace-tools.md`, ni dans la CI ni par défaut ; sous Linux, ces séries sont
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
| `dev.crate_map.generate` | — | `docs/regles/16-decoupage-en-crates.md` écrit depuis `tools/crates.tsv` | `persist` | non : copie gardée (`replace_file`) | — |
| `dev.spec_index.generate` | — | `docs/specs/000-etudes/index-des-etudes.md` et `docs/specs/000-etudes/001-core/etude-reference.md` écrits depuis les specs | `persist` | idem | — |
| `dev.crate_skeleton.create` | `crate` (défaut : toutes les absentes) | crates de `tools/crates.tsv` créées, jamais une existante | `persist` | non | — |
| `dev.target.check` (amendement 2) | `selection` : `socle` (les crates `kind = "socle"`, pour une cible iOS et une cible Android, sans édition de liens), `apple_mobile` (amendement 31 : les crates du moteur qui portent du code d'iPhone et d'iPad, socle compris, liste `APPLE_MOBILE_CRATES`, toutes leurs cibles, essais compris, compilées puis analysées pour `aarch64-apple-ios`, puis de même, options de la liste allumées, pour les crates qui en ont ; `failed_options` dit les options de la passe qui a échoué la première ; Cargo continue après une crate refusée, amendement 31 point 7 (a)) ou `web` (les crates `web-target = true`, pour `wasm32-unknown-unknown`, puis l'analyse de `tools/clippy-web/clippy.toml`, §15.18) | par cible : crates compilées, refusées, et pour `web` les appels refusés (fichier, ligne) ; « aucune crate choisie » dit, et réussi | `control` (lance `cargo`) | non | — |

Les trois générateurs (`dev.crate_map.generate`, `dev.spec_index.generate`, `dev.crate_skeleton.create`) remplacent les générateurs en bash (§15.7, question A1). `dev.target.check` (amendement 2) est la commande des étapes `mobile-targets` (sélections `socle` puis `apple_mobile`, amendement 31) et `web-target` (§15.17, §15.18) : LT1 l'a écrite sous la forme de passage `cargo xtask target-check socle|web`, que LT3 remplace par la commande enregistrée, comme les autres formes de LT1 et LT2 (§15.1). Les cibles sont installées par la CI ; sur la machine du mainteneur, seules celles qu'il a accordées (DEC-252 : `aarch64-apple-ios` ; DEC-254 : tvOS et visionOS) ; absente, la cible est dite (`unavailable`, `details.reason` = `target_missing`) ; sans compilateur C du kit Android, de même (`details.reason` = `c_compiler_missing`, amendement 10). Statut de sortie : 3, comme tout refus `unavailable` ; la forme de passage de LT1 sort encore en 1, et LT3 l'aligne en la remplaçant par la commande enregistrée.

