# workspace — amendements 1
Index : [workspace.md](../workspace.md)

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
| hôtes | `kind = "tool"`, `hosts` ; graphe résolu d'un jeu du workspace (`cargo metadata --locked` de `examples/p1-simulation`, **sans** `--no-deps` pour avoir le graphe résolu, `--filter-platform` par système ; il n'exécute aucun script de build, et `--locked` le fait échouer plutôt que de réécrire `Cargo.lock`) ; le graphe d'un jeu est celui des crates qu'un build du jeu lie : ses dépendances normales, sans celles d'un script de build ni d'une crate de macros procédurales, construites pour la machine qui compile (amendement 57) | une crate d'outil, ou un module d'hôte « éditeur » seulement, dans le graphe d'un jeu ; `t3dd_macro_support` atteinte sans crate de macros (amendements 33 et 36) | `tool-in-game`, `editor-module-in-game`, `macro-support-in-game` |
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
| `dev.crate_map.generate` | — | `docs/architecture/crates.md` écrit depuis `tools/crates.tsv` | `persist` | non : copie gardée (`replace_file`) | — |
| `dev.spec_index.generate` | — | `docs/specs/README.md` et `docs/specs/core.md` écrits depuis les specs | `persist` | idem | — |
| `dev.crate_skeleton.create` | `crate` (défaut : toutes les absentes) | crates de `tools/crates.tsv` créées, jamais une existante | `persist` | non | — |
| `dev.target.check` (amendement 2) | `selection` : `socle` (les crates `kind = "socle"`, pour une cible iOS et une cible Android, sans édition de liens), `apple_mobile` (amendement 31 : les crates du moteur qui portent du code d'iPhone et d'iPad, socle compris, liste `APPLE_MOBILE_CRATES`, toutes leurs cibles, essais compris, compilées puis analysées pour `aarch64-apple-ios`, puis de même, options de la liste allumées, pour les crates qui en ont ; `failed_options` dit les options de la passe qui a échoué la première ; Cargo continue après une crate refusée, amendement 31 point 7 (a)) ou `web` (les crates `web-target = true`, pour `wasm32-unknown-unknown`, puis l'analyse de `tools/clippy-web/clippy.toml`, §15.18) | par cible : crates compilées, refusées, et pour `web` les appels refusés (fichier, ligne) ; « aucune crate choisie » dit, et réussi | `control` (lance `cargo`) | non | — |

Les trois générateurs (`dev.crate_map.generate`, `dev.spec_index.generate`, `dev.crate_skeleton.create`) remplacent les générateurs en bash (§15.7, question A1). `dev.target.check` (amendement 2) est la commande des étapes `mobile-targets` (sélections `socle` puis `apple_mobile`, amendement 31) et `web-target` (§15.17, §15.18) : LT1 l'a écrite sous la forme de passage `cargo xtask target-check socle|web`, que LT3 remplace par la commande enregistrée, comme les autres formes de LT1 et LT2 (§15.1). Les cibles sont installées par la CI ; sur la machine du mainteneur, seules celles qu'il a accordées (DEC-252 : `aarch64-apple-ios` ; DEC-254 : tvOS et visionOS) ; absente, la cible est dite (`unavailable`, `details.reason` = `target_missing`) ; sans compilateur C du kit Android, de même (`details.reason` = `c_compiler_missing`, amendement 10). Statut de sortie : 3, comme tout refus `unavailable` ; la forme de passage de LT1 sort encore en 1, et LT3 l'aligne en la remplaçant par la commande enregistrée.

