# workspace — 15. Le lot d'outillage LT de P1
Index : [workspace](001-workspace-sommaire-et-validation.md)

## 15. Le lot d'outillage LT de P1

Les passes de P0 du 2026-11-17 ne sont pas des changements d'un design validé : le design n'a jamais été validé avant (DEC-013). Ce §15 **conçoit** le lot LT de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` ; le mainteneur le valide avec `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, dont il est la condition (`001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §14, ligne LT).

**Pourquoi.** `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §14 fait de LT **le seul lot qui écrit `xtask/**` et
`tools/check.sh`** ; les autres designs de P1 lui inscrivent des demandes. LT ne part
qu'après la validation de ce design. Ce §15 dit, pour
chaque demande, ce que l'outillage fait, où, par quelle commande (règle n°3), avec quels
réglages (règle n°4), comment il se teste, et ce qui reste ouvert (questions A1 à A9, §13).
Il ne contient pas de code. Il ne cite que des mesures déjà publiées ; aucun chiffre neuf.

**Les demandes reçues**, et où elles sont traitées :

| Demande | D'où | Ici |
|---------|------|-----|
| contrôles de `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.6 dans `dev.crate_graph.check` : socle → module, `requires`, domaines, `public-deps`, script de build (DEC-094), hôtes, marques `only_in`, `default-only-in`, marques de features ; dépendance refusée vers `trillion3d-math` ; `glam`, `wide`, `ultraviolet` réservées à `t3dd_math` | `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.6, §3.11.4, §14 | §15.2 |
| chaque entrée de `[workspace.dependencies]` citée par un design (le lint `unused_workspace_dependencies` est coupé) | lot `P1-toolchain-1-100`, l'ancien suivi des lots (archive) | §15.2 |
| la clé `paths` de la configuration de Cargo ; `toolchain.linker` qui ignore `-C linker=` ; couleur des builds mesurés laissée à l'environnement | `000-presentation-du-chantier/001-chantier-coeur.md`, « Reçu de P0 » | §15.2, §15.5 |
| features propres à une plateforme ; `--all-features` dans `tools/check.sh` et la CI | DEC-117, `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.6, §14 | §15.3 |
| `dev.hardcoded.check`, étapes `hardcoded` (bloquante) et `settings-coverage` | `001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §3.15, §12, L5 ; DEC-108 (Q5) | §15.4 |
| `measure.sh` porté en Rust en `dev.build_time.run_series` ; `bench-runner` ; un seul jeu de statuts ; listes de variables de build mises en commun | DEC-100, `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §3.14, l'ancien suivi des lots (archive) | §15.5 |
| l'étape `bench` de `tools/check.sh` ; `[lints.cargo] unused_dependencies = "deny"` dans les manifestes des bancs | lot `P1-prep-maths`, lot `P1-toolchain-1-100` | §15.6 |
| `tools/check.sh conformity` (hors « Licences ») et ses reports | `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §14 ; lots `P1-conformity-script-fixes`, `P1-conformity-quoted-names` | §15.7 |
| commandes `dev.*`, `cargo xtask catalog`, `cargo xtask call`, étape `command-parity`, `dev.math_api.check`, `dev.math_usage.measure`, étape `project.module.*` sur `p1-simulation`, page de manuel | `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §3.14, §13 ; `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.6, §9, §12 | §15.8 |
| feature `instrumentation-on-demand` de `t3dd_profiling` | `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §13 ; « Reçu de P0 » | §15.9 |
| Rust 1.100 ; reprise des chiffres de C-1 | DEC-118, DEC-092 | §15.10 |
| cache de build partagé entre arbres, à trancher avant P2 | §3.5, EX-11, « Reçu de P0 » | §15.11 |

#### 15.1 Ce qui change dans les choix de P0

| Choix de P0 | Devient | Pourquoi |
|-------------|---------|----------|
| `xtask` sans dépendance, JSON et ligne de commande écrits à la main (§3.4, §11) | `xtask` dépend de `t3dd_command` (et de sa macro), de `serde_json` (par lui), de `bench-runner` (LT2), du paquet de conformité `tools/conformity` (LT4, qui apporte `syn` et `toml_parser`), puis de `syn` en direct et de `t3dd_settings` (LT5) ; pile au §15.13. Le module `json.rs` et le lecteur de ligne de commande `cli.rs` disparaissent : une seule implantation du JSON dans le workspace, une seule lecture des arguments (celle des commandes) | `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §3.14 (fournisseur externe déclaré avec la macro) ; DEC-100 (banc porté avec le registre) ; DEC-072 (ce qui est commun vit à un seul endroit). Le coût que P0 voulait éviter reste hors de C-1 : `xtask` n'est pas membre par défaut, `cargo build` ne le construit pas ; un build `--workspace` compile déjà `t3dd_command`, `serde_json` et `syn` pour le moteur |
| ligne de commande `cargo xtask build-time …`, `cargo xtask crate-graph` | `cargo xtask catalog`, `cargo xtask call <nom> --args '<json>'`, `cargo xtask help` ; pour une personne, `t3dd dev …` (fédération, `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §3.14). Pendant LT1 et LT2, avant le registre, les anciennes formes restent ; LT3 les retire | `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §3.14, §13 |
| statuts 0, 1, 2 pour `xtask` ; 0 à 5 pour `measure.sh` ; 0 à 4 pour `bench-runner` | un seul jeu : celui de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md` §3.12.1 (question A7) | « Un seul jeu de statuts de sortie au portage en Rust » (l'ancien suivi des lots (archive)) |
| `bench/temps-de-build/measure.sh` en bash | `dev.build_time.run_series`, en Rust ; le script est retiré | DEC-100 |
| `tools/check.sh conformity` en bash ; les quatre générateurs de `tools/` en bash | un paquet Rust sans dépendance au moteur, `tools/conformity/` (binaire, et `dev.conformity.check` par `xtask`) ; trois générateurs portés en commandes, le quatrième retiré (question A1) | §15.7 |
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
Chaque violation garde un **identifiant stable** (`007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §3.14) et reçoit des
champs structurés (crate, dépendance, clé, fichier) : le report de P0 « des champs
structurés dans chaque violation » (§9) est tenu.

| Contrôle | Données lues | Refuse | Identifiant |
|----------|--------------|--------|-------------|
| socle → module | `kind` de `[package.metadata.t3dd]` et le graphe des dépendances normales | une crate `kind = "socle"` qui dépend d'une crate `kind = "module"` | `socle-depends-on-module` |
| `requires` | `[package.metadata.t3dd.module] requires`, dépendances Cargo | un `requires` absent des dépendances Cargo, ou qui nomme un module inconnu | `requires-not-a-dependency`, `requires-unknown-module` |
| domaines | `name` et `extra-domains` de chaque module ; domaines du socle (liste de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`, lue dans le catalogue des domaines du socle quand il existe, à défaut un réglage, plus bas) | un domaine possédé deux fois | `domain-owned-twice` |
| `public-deps` (EX-2) | `public-deps` et dépendances Cargo | une dépendance publique déclarée qui n'est pas une dépendance | `public-dep-not-a-dependency` |
| script de build (DEC-094) | champ `build` de la cible `custom-build` dans `cargo metadata`, clé `build-script = "<design>#<section>"` | une de nos crates (membre) qui a un script de build sans la clé ; une clé dont le fichier ou la section n'existe pas (titre de section lu dans le fichier) | `build-script-unjustified`, `justification-not-found` |
| hôtes | `kind = "tool"`, `hosts` ; graphe résolu d'un jeu du workspace (`cargo metadata --locked` de `examples/p1-simulation`, **sans** `--no-deps` pour avoir le graphe résolu, `--filter-platform` par système ; il n'exécute aucun script de build, et `--locked` le fait échouer plutôt que de réécrire `Cargo.lock`) ; `cargo metadata` unit les options de tout le workspace : les liens suivis sont ceux que `cargo tree --locked --package <jeu>` donne pour ce jeu seul, par système, pour qu'une dépendance qu'un autre membre allume ne compte pas ; le graphe d'un jeu est celui des crates qu'un build du jeu lie : ses dépendances normales, sans celles d'un script de build ni d'une crate de macros procédurales, construites pour la machine qui compile (amendement [`055-les-crates-de-macros-ce-que-le-lot-p1-audit-macros-ecrit`](amendements/055-les-crates-de-macros-ce-que-le-lot-p1-audit-macros-ecrit.md)) | une crate d'outil, ou un module d'hôte « éditeur » seulement, dans le graphe d'un jeu ; `t3dd_macro_support` atteinte sans crate de macros (amendement [`032-audit-des-macros-et-des-aides-d-outillage`](amendements/032-audit-des-macros-et-des-aides-d-outillage.md) et amendement [`035-les-cibles-de-telephone-la-liste-des-crates-ne-se-recopie`](amendements/035-les-cibles-de-telephone-la-liste-des-crates-ne-se-recopie.md)) | `tool-in-game`, `editor-module-in-game`, `macro-support-in-game` |
| marques `only_in` | marques de `p1-simulation` (clé de son manifeste, `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.2), `requires` | un module `development` requis par un module `test` ou `all` ; un module `test` requis par un module `all` | `only-in-widens` |
| `default-only-in` | la clé | une valeur hors de `all`, `test`, `development` | `default-only-in-invalid` |
| marques de features (DEC-117) | `[package.metadata.t3dd.platform-features]` | §15.3 | §15.3 |
| dépendance refusée | dépendances de **tous** les membres, toutes sortes | toute dépendance vers une crate de la liste refusée (`trillion3d-math`), liste de règle écrite dans le code (§15.12) | `refused-dependency` |
| dépendance réservée | idem | `glam`, `wide`, `ultraviolet` ailleurs que dans `t3dd_math` (DEC-072), liste de règle écrite dans le code (§15.12) | `reserved-dependency` |
| entrée de `[workspace.dependencies]` citée | le `Cargo.toml` racine ; la section « 10. Stack et dépendances » de chaque design de l'ancien dossier des designs (archive) (première colonne de ses tables, nom entre accents graves) ; les tables de `docs/regles/04-stack-imposee.md` et leur colonne « Chantier » ; le statut de chaque design | une entrée citée par aucun design, ni par la table de la pile d'un chantier dont aucun design n'est `VALIDÉ` (question A5) | `workspace-dependency-uncited` |
| clé `paths` de Cargo | les fichiers de configuration que Cargo fusionne pour la racine, trouvés comme l'outil de mesure les trouve déjà (`cargo_configuration_files`, §3.4), plus `CARGO_HOME/config.toml` | une clé `paths` dans l'un d'eux | `cargo-paths-override` |

Ce que la nouvelle famille « citée par un design » ne fait pas : elle ne compare pas la
version de l'entrée à celle du design (la résolution de L0 le fait, `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §14) ; elle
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
liste de `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §9.3, repli jusqu'à LT3, demande D4), `dev.crate_graph.game_workspaces`
(`["examples/p1-simulation"]`). Les dépendances refusées et réservées **ne sont pas** des
réglages : ce sont des règles du mainteneur, écrites dans le code, qu'il est seul à étendre
(`tools/conformity/src/maintainer_rules.rs`, §15.12).

**Tests.** Pour chaque identifiant, un workspace d'essai qui le déclenche et un voisin qui
passe (outillage d'essai existant, `xtask/src/test_support.rs`) ; le test sur le vrai
workspace (§3.3) passe. Pour la citation : un design d'essai qui cite, un qui ne cite pas,
une ligne de pile d'un chantier validé que plus rien ne cite.

#### 15.3 Les features propres à une plateforme (DEC-117)

**La marque.** Celle de `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.6 :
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
de DEC-117 se contournerait. **amendement [`003-relecture-de-lt1-fuites-de-dependances-propres`](amendements/003-relecture-de-lt1-fuites-de-dependances-propres.md)** : de même, une déclaration de dépendance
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
`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §10 —, la liste vaut `--all-features` sur les trois systèmes : rien ne change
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

**`dev.hardcoded.check`** fait exactement ce que `001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §3.15 spécifie ; ce design
n'en change rien, il dit où et comment il tourne.

- **Où** : `xtask/src/hardcoded/` ; analyse par `syn` (options `full`, `visit`, version de
  `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §10), fichier par fichier, en parallèle sur les cœurs de la machine
  (threads de la bibliothèque standard, hors de toute frame : l'outil n'est pas le moteur).
- **Ce qu'il lit** : les fichiers `.rs` sous `dev.hardcoded.paths` (défaut
  `crates/*/src`), hors `#[cfg(test)]` (module et élément) ; `tests/`, bancs et exemples
  sont hors du défaut.
- **Ce qu'il rend** : une enveloppe dont chaque refus porte le fichier, la ligne, la
  colonne, le littéral et la raison (identifiant stable : `literal-in-expression`,
  `literal-array-length`, `fixed-constant-without-kind`) ; le nombre de fichiers lus.
- **Bloquant dès son entrée** (DEC-108, Q5 ; lecture de l'architecte de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` à
  confirmer, l'ancien suivi des lots (archive)) : un refus fait sortir la commande en 1 et échouer l'étape
  `hardcoded`, que la CI lance. Aucune période d'avertissement.
- **Ce qui le lève** : une constante nommée et justifiée (`Fixed (<sorte>):`), ou la liste
  `dev.hardcoded.allowed_literals`. Ses sources et ses bornes sont celles de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`
  §9 (projet, session ; 16 éléments ; `dev.hardcoded.paths` : 256), sans écart : l'étape
  `hardcoded` de `tools/check.sh` et la CI ne passent aucun argument, elles lisent donc la
  valeur du projet, versionnée et relue ; une valeur de session ne sert qu'à un essai à la
  main.
- **Tests** : les échantillons positifs et négatifs que fournit `001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` (§14, L5),
  versionnés sous `xtask/tests/hardcoded/` ; un fichier qui ne s'analyse pas fait échouer
  (jamais « rien trouvé » sur un fichier illisible) ; le taux de fausses alertes sur le
  code de P1 est publié au rapport de P1 (`[à mesurer]` de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`).

**La couverture des réglages : `dev.settings_coverage.check`** (`persist`, LT5,
`xtask/src/settings_coverage.rs`). L'étape `settings-coverage` de `tools/check.sh` n'est
qu'un appel de cette commande, sans logique (question A1). La commande :

1. lance le test `settings_coverage` que `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` écrit (son L4) sur sa seule cible,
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
réglages déclarés avec la macro de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`, domaine `dev`, portée `global`, résolus
par `t3dd_settings` avec le dépôt du moteur comme projet (`settings/project.toml` à la
racine, `001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §9) ; les arguments d'une commande sont la source « session ». Avant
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
  après LT2 (ceux de `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md` §1.8 qui attendaient la validation) prend
  `bench-runner` comme membre du workspace, et, comme un lot de banc de P1 (`core-L9`,
  `commandes-L9`…), demande à LT ce qu'il lui faut y changer, comme les designs demandent à LT
  ce qu'ils veulent dans `xtask/**`.
- **Sa place face aux contrôles du graphe.** Son manifeste porte
  `[package.metadata.t3dd]` avec `chantier = "P1"`, `design = "docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md"`,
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
`replace_file`, `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/004-commandes-la-declaration-d-une-commande.md` §3.4.1) prend : un nom de série, la mesure (`cold`,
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

**Un seul jeu de statuts de sortie** (question A7), celui de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md` §3.12.1, pour
`xtask`, `bench-runner` et la série : 0 fait ; 1 échec (dont la mesure qui échoue et un
résultat rangé en échec) ; 2 ligne de commande ou réglage incompris, ou un chemin
(dossier personnel, nom d'utilisateur) qui ne se masque pas (non UTF-8, retour à la ligne ;
sous Windows, `\` se masque, simple ou doublé, comme `/`, l'autre casse et le nom court ;
partout, une lettre écrite par ses octets, `%C3%A9`, ou par son numéro, `\u00e9`, se masque aussi) ;
3 refusé (verrou, compilateur, arbre, fichier existant, dossier vu par git, **charge
illisible**) : code général `unavailable` de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`, avec la raison dans
`details.reason` (`load_unreadable`…, liste au §15.12) — aucun code n'est inscrit dans
`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` ; 4 et 5 réservés aux sens de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` et jamais pris par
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

**L'arrêt d'un essai au temps limite : le build a un groupe de processus à lui** (demande 9,
2026-12-20). Cette règle remplace le choix d'avant, qui laissait le build dans le groupe de la
série pour que Ctrl-C l'atteigne. Elle fait foi devant les anciennes précisions de l'arrêt
d'un essai.

- **Pourquoi.** Un processus dont le parent a fini passe au premier processus du système
  (`launchd` sous macOS, `init` ou un « subreaper » sous Linux). La lecture par parent le
  perdait : il n'était ni gelé ni arrêté. Son groupe de processus, lui, ne change pas.
- **Sous Unix.** Le build est lancé à la tête d'un groupe à lui (`CommandExt::process_group(0)`),
  par `t3dd_process_transport::TreeHeld::launch_held` (option `held`). `TreeHeld` est le seul
  type de l'arbre sous Unix : l'arbre d'un appel du transport et celui d'un lancement ponctuel le
  prennent aussi, avec le cas d'un chef ramassé par un autre (`ECHILD`). `bench_runner::ProcessList`
  lit le groupe de chaque processus (colonne `pgid` de `ps`, champ 5 `pgrp` de `/proc/<pid>/stat`).
  `tree_below` part de la racine et de tous les membres du groupe qu'elle mène, puis suit les
  parents. Les gels confirmés de l'arrêt ne changent pas. À la fin, quand le build reçoit la fin,
  le groupe entier la reçoit aussi : ce qu'aucune lecture n'a montré finit avec lui.
- **Aucun autre programme visé.** Le numéro du groupe est celui du build. Il reste à lui tant que
  le build n'est pas ramassé : l'outil attend sa fin sans le ramasser. Le groupe sort de la liste
  des groupes tenus avant ce ramassage ; ensuite, aucun signal ne part vers lui. Un verrou
  empoisonné par une panique ne lance plus rien et n'envoie plus aucun signal.
- **Ctrl-C atteint toujours le build : la série le transmet.** Le terminal n'envoie plus Ctrl-C au
  groupe du build. La série écoute `SIGINT`, `SIGTERM`, `SIGHUP` et `SIGQUIT` : chacun arrête
  chaque groupe tenu, puis agit sur la série par son action par défaut. Un signal que le lanceur
  de la série ignore (`nohup`) reste ignoré. `SIGTSTP` (Ctrl-Z) gèle le groupe ; la reprise de la
  série le reprend. Un `SIGTERM` envoyé à la série seule arrête maintenant le build aussi.
- **Sous Windows.** Le build est lancé dans un objet de tâche (`process-wrap`, déjà prise par
  `t3dd_process_transport`) ; ses processus y entrent d'eux-mêmes. `TreeHeld` y est aussi le seul
  type de l'arbre ; `src/job.rs` écrit une fois le lancement dans un objet. L'arrêt finit l'objet
  après les tours de `taskkill`. La fermeture de l'objet finit ce qui y reste, donc aussi quand la
  série s'arrête. **Cette partie est écrite sans essai sur la machine de mesure** (macOS) : elle
  se compile pour Windows sans alerte (`cargo check --target x86_64-pc-windows-msvc`, option
  `held`), aucun essai n'y a tourné.
- **L'option `held`** de `t3dd_process_transport` est éteinte par défaut ; `xtask` la prend. Elle
  ajoute `signal-hook` et `t3dd_unix_signal_disposition` sous Unix, `process-wrap` sous Windows,
  toutes déjà dans l'espace de travail. Sans elle, rien ne change pour le transport.
- **Sources, lues le 2026-12-20.** `setpgid(2)` de Linux : un enfant de `fork` hérite du groupe,
  et `execve` le garde (https://man7.org/linux/man-pages/man2/setpgid.2.html) ; `kill(2)` de
  Linux (https://man7.org/linux/man-pages/man2/kill.2.html) et de POSIX
  (https://pubs.opengroup.org/onlinepubs/9799919799/functions/kill.html) : un numéro négatif vise
  le groupe ; `proc_pid_stat(5)`, champ 5 `pgrp`
  (https://man7.org/linux/man-pages/man5/proc_pid_stat.5.html) ; les pages `setpgid(2)` et
  `kill(2)` de macOS, lues sur la machine ; `CommandExt::process_group`
  (https://doc.rust-lang.org/std/os/unix/process/trait.CommandExt.html) ; les objets de tâche
  de Windows (https://learn.microsoft.com/en-us/windows/win32/procthread/job-objects).
- **Façons écartées.** Le groupe sans relais des signaux : Ctrl-C n'atteindrait plus le build.
  Lire la liste sans lancer de programme (`sysinfo`) : une dépendance de plus pour
  `bench_runner`, que chaque banc prend par son chemin.
- **Limites.**
  - Une série arrêtée de force (`SIGKILL`) laisse son build sous Unix.
  - Un processus qui a quitté le groupe et dont le parent a fini n'est plus trouvé.
  - Quand le système refuse l'attente sans ramasser, le build est ramassé d'abord : un signal
    reçu ensuite n'atteint plus son groupe.
  - Sous Windows, un processus créé par `Win32_Process.Create` n'entre pas dans l'objet ; un
    programme laissé par un build fini est arrêté avec l'objet.
  - **Le numéro repris reste une limite ouverte, réduite.** Les gels et la fin visent encore
    chaque processus lu par son numéro. Entre la lecture qui confirme et le signal, un processus
    confirmé dont le parent n'est pas gelé peut finir et voir son numéro redonné. Seul un
    descripteur de processus fermerait cette fenêtre. La fin envoyée au groupe, elle, ne vise
    jamais un autre programme : le numéro du groupe est tenu.
  - **Les enfants repris par le système : corrigée** par ce groupe.
- **Essais.** `a_process_whose_parent_ended_stays_in_the_tree_of_its_group` (`bench/shared`) ;
  `a_build_past_its_limit_is_stopped_with_what_it_started` (`xtask`, avec un processus dont le
  parent a fini, et le build hors du groupe de l'outil) ; dans `t3dd_process_transport` :
  `the_end_of_a_tree_reaches_a_program_whose_parent_ended`, `a_tree_taken_back_gets_no_signal`,
  `a_launcher_stopped_by_a_signal_ends_its_tree`,
  `a_launcher_frozen_freezes_its_tree_and_resumed_resumes_it`. Chacun tombe sans sa correction.
  L'horloge de la limite d'un essai est donnée au build. `a_build_past_its_limit_is_stopped_with_what_it_started`
  et `a_trial_past_its_longest_time_is_stopped_and_gives_no_figure` la font passer eux-mêmes, quand
  le programme a dit ce que l'essai regarde. La vitesse de la machine n'y change rien : la limite
  qui double de 2 à 32 s n'existe plus (issue 121). `the_limit_passes_only_while_the_build_runs`
  prouve l'horloge de la machine.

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
dépendances sont tierces (`syn`, `toml_parser`, `serde_json`, §15.13), avec `bench-runner`, qui
ne dépend pas non plus du moteur et porte l'unique lecteur TOML de l'outillage et des bancs
(`bench/shared/src/toml_document.rs`, compté parmi les sources du binaire). Il ne dépend ni de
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
  `toml_parser` (le même analyseur que `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` et `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`, qui rend clés, valeurs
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

**Le seul code qui porte les noms refusés** (DEC-119, point 1) : les motifs de recherche du
vocabulaire vivent dans **un** fichier, `tools/conformity/src/vocabulary_patterns.rs`, seul
exempté du contrôle de vocabulaire, par son chemin exact ; ses messages et les commentaires
qui expliquent un motif y restent. Il **exporte** ses motifs (fonction publique), pour que
les tests fabriquent leurs cas sans les écrire (plus bas). Aucun autre fichier du dépôt n'est
exempté, tests compris. Entre des octets qui ne sont pas du texte (une police), une suite
de moins de 8 caractères n'est pas un mot : quelques lettres y paraissent par hasard.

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
| `tools/gen-carte-crates.sh` | écrit `docs/regles/16-decoupage-en-crates.md` depuis `tools/crates.tsv` | porté : `dev.crate_map.generate` (`persist`), dans `tools/conformity/` (il ne lit que la table) ; le titre `### Couche N` qu'il écrit et que `crate-graph` lit devient **une seule constante**, partagée : le risque du §3.3 (deux constantes à changer dans le même commit) disparaît |
| `tools/gen-index-specs.sh` | écrit l'ancien index des études (archive) et `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` depuis les specs | porté : `dev.spec_index.generate` (`persist`), même paquet ; le texte des deux fichiers produits vit dans le code, comme aujourd'hui dans le script |
| `tools/gen-squelette.sh` | crée les crates de la table qui n'existent pas, sans toucher aux autres | porté : `dev.crate_skeleton.create` (`persist`, dans `xtask`) ; `docs/regles/15-plan-d-action.md` le cite, l'agent qui conduit le raccorde |
| `tools/normaliser-etudes.sh` | remet en forme l'en-tête des études (chemins locaux, renvois, note DEC-057) | retiré : ses trois corrections deviennent trois refus du contrôle (chemins locaux, section 3 ; renvoi et note manquants, section 4 étendue aux études de `docs/references/`) ; l'auteur d'une étude corrige à la main ce que le contrôle lui nomme |

Les fichiers produits doivent être identiques à ceux des scripts au moment du portage
(test : génération dans un dossier temporaire, comparaison octet pour octet), puis les
scripts sont retirés. Ces quatre fichiers n'ont pas de propriétaire dans `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §14 :
demande D5.

**Les reports, un par un** (l'ancien suivi des lots (archive), lots `P1-conformity-script-fixes`,
`P1-conformity-quoted-names`, `P1-prep-*`, `P1-toolchain-1-100`) :

| Report | Ce que fait le contrôle en Rust |
|--------|---------------------------------|
| un `Cargo.toml` ou un `.cargo/config` dont le nom ne diffère que par la casse | les noms de fichiers de manifeste et de configuration sont comparés sans la casse |
| les variantes d'un nom refusé relevées par le lot (pluriel, suffixe collé, `_` puis une abréviation) | le vocabulaire compare des mots : un identifiant est découpé (casse, `_`, `-`, chiffres) ; un mot est refusé s'il **commence par** une racine refusée, quelle que soit la suite (pluriel, suffixe), et une suite de mots l'est si leur concaténation commence par une racine refusée ; les racines sont dans `vocabulary_patterns.rs`. Ce qui est refusé ainsi à tort se lève par la liste « mots admis », que seul le mainteneur étend. Un cas par variante relevée dans l'ancien suivi des lots (archive) est fabriqué par le test (plus bas) |
| `include!` et `#[path]` vers un fichier non `.rs` | `syn` trouve `include!`, `include_str!`, `include_bytes!` et `#[path = …]` ; un `include!` ou un `#[path]` qui vise un fichier non `.rs` est refusé ; le fichier visé par un `include!` est contrôlé comme du code. Un fichier qu'un `include!`, un `#[path]` ou un `mod` amène dans la construction est lu et contrôlé comme du code, même si git l'ignore ou s'il vit dans une crate-frontière ; un fichier hors du dépôt est refusé (`rust-outside-repository`) ; la recherche suit aussi les fichiers qu'il amène à son tour. Une cible absente n'est pas refusée : le compilateur la refuse |
| les liens symboliques non lus | un lien symbolique suivi par git (`git ls-files -s`, mode 120000) est refusé ; un lien non suivi (celui que la commande de `prep-maths` crée) n'est ni lu ni refusé, comme aujourd'hui |
| les fichiers que les exclusions personnelles de git cachent | le contrôle lit tout fichier que le `.gitignore` du dépôt n'ignore pas : `.git/info/exclude` et `core.excludesFile` ne cachent rien ; un dossier de travail du poste s'écrit dans `.gitignore` |
| les extensions du C et du C++ | toutes les extensions que leurs compilateurs reconnaissent : sources, en-têtes, corps inclus, unités de module, dialectes pour les cartes |
| le nom d'une crate (`name = "…"`, `tools/crates.tsv`) jamais passé au contrôle des noms | les noms de paquet des manifestes et la première colonne de la table passent au vocabulaire |
| les étapes de shader `mesh` et `task` | un fichier `.mesh` ou `.task` est refusé seulement si sa première ligne utile est une directive de version de langage de shader. **Limite** : une étape de shader écrite sans cette directive passe (le langage l'exige pour une étape compilée seule, mais un fichier inclus par un autre peut s'en passer) ; un fichier de données qui commencerait par une telle directive serait refusé à tort |
| la liste des langages généraux (`py`, `js`…) ; étendre aux langages de script courants, ou renommer le contrôle | la liste s'étend aux langages de script courants (Python, JavaScript et TypeScript sous leurs extensions, Ruby, Perl, Lua, PHP, PowerShell, fichiers de commandes Windows, shell) ; les scripts admis (`tools/check.sh` seul après LT, question A1) sont nommés dans les listes de règles ; le contrôle garde son nom, « Langages » |
| le contrôle des chemins locaux (non fait : il se déclencherait sur des données d'essai de `xtask`) | refuse dans tout fichier suivi un chemin sous le dossier personnel d'un utilisateur, sous macOS, Linux ou Windows (les trois formes du motif que le script a déjà dans sa section 3) ; **aucune liste de fichiers admis** : les tests de `xtask` et de `bench-runner` qui ont besoin d'un tel chemin le fabriquent à l'exécution (assemblé de morceaux, ou lu dans l'environnement), sans l'écrire dans un fichier suivi ; LT4 réécrit ceux d'aujourd'hui. Le nom de la personne peut porter des accents ; un séparateur, un guillemet, une parenthèse, un signe de ponctuation, `<`, `%`, une tabulation ou la fin de la ligne le finit. Un nom qui contient des espaces est refusé dans trois cas : un séparateur le suit ; `:/` le suit, sauf `://` ; un guillemet fermant le suit, et le même guillemet est juste avant le chemin. **Limites** : un autre nom qui contient des espaces passe (suivi de mots, d'un `:` sans séparateur après, de l'adresse d'un site, ou d'un guillemet ouvert ailleurs) ; une route d'un site qui commence comme un dossier personnel est refusée à tort quand plusieurs mots la séparent d'un séparateur ou du guillemet qui ferme le sien, car rien ne la distingue d'un nom de plusieurs mots |
| le nom de composant refusé relevé dans `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` | ajouté aux motifs (il n'est pas recopié ici) |
| refuser un `#[expect(…)]` sans `reason` | `syn` lit chaque `#[allow]`, `#[expect]` (et leurs formes `cfg_attr`) et refuse celui sans `reason = "…"`, dans tout le Rust du dépôt, bancs compris ; le lint `clippy::allow_attributes_without_reason`, déjà refusé dans le workspace, reste la première barrière `[à vérifier : s'il couvre `expect` en 1.100 ; sa documentation ne le dit pas]` |
| accepter `lints = { workspace = true }` et `lints.workspace = true` à la racine d'un manifeste | lu par `toml_parser` : toutes les formes TOML d'une même clé sont la même clé |
| un workspace déclaré seulement par `[workspace.lints]` ou par une clé `workspace…` à la racine | une table `workspace` sous toute forme fait d'un manifeste une racine de workspace |
| un en-tête écrit dans un texte sur plusieurs lignes | ce qui est dans un texte n'est pas un en-tête : l'analyseur le sait |
| une marque d'ordre des octets en tête de manifeste | lue et signalée (`bom-in-manifest`) : Cargo la tolère, nos contrôles ne doivent pas en dépendre |
| le suffixe `_unchecked` sur une fonction sûre d'une bibliothèque, **tranché** (A6 (a), DEC-224) | refusé seulement sur une fonction **définie chez nous** ; l'appel d'une fonction tierce admis (un appel `unsafe` reste refusé par `unsafe_code = "forbid"`) |
| `&'static mut` pris pour un `static mut`, **tranché** (A6 (a), DEC-224) | `syn` distingue l'élément `static mut` (refusé) du type `&'static mut` (admis, le compilateur en tient la sûreté) ; l'alias de `prep-ecs` peut partir |
| `[lints.cargo] unused_dependencies = "deny"` dans les bancs | §15.6 |

**Le contrôle d'un lot qui corrige Windows** (précision du 2026-12-22, demande 134 ; changée le 2026-12-24).
GitHub contrôle une branche `lot/windows-<nom>` sous Windows seul, et sa branche de faute aussi : les
machines macOS ont une longue file. La branche `lot/<nom>` du même lot est contrôlée sous macOS et
Linux. Pousse les deux branches : une partie de l'éditeur ne compile que sous macOS, et un lot Windows
peut y toucher.
Sous Windows, les étapes `fmt`, `conformity` et `sealed-draw` ne tournent pas. Les deux
premières lisent des textes et tournent sous Linux ; la dernière demande Metal.
Le contrôle Windows se partage entre deux machines (précision du 2026-12-31). L'une compile et essaie
les options par défaut, l'autre toutes les options. Chaque compilation de l'espace de travail prend
environ 30 minutes : un lot qui touche toutes les crates dépassait 120 minutes sur une machine. Les
deux listes d'étapes de `lot.yml` portent ensemble toutes les étapes.
`hardcoded` y tourne depuis la demande 146 : elle finissait en deux secondes, mais sa réponse sur une ligne
de 170 Kio faisait perdre à `gh run view --log` toute la suite du journal. `cargo xtask call` écrit
maintenant une longue réponse sur plusieurs lignes.

**La durée limite d'un essai** (précision du 2026-12-22, demande 160). Sur tous les systèmes,
`cargo-nextest` arrête un essai après dix minutes et le dit en échec, par son nom. Sans cela, un essai
qui attend sans fin cache le résultat de tous les autres. La limite est dans `.config/nextest.toml`.

**Les renvois vers un fichier absent** (précision du 2026-12-22, demande 41, demande 76, demande 102 et demande 107).
Un renvoi mort ne dit plus où lire la raison. Le contrôle le refuse à trois endroits. Il
compare les chemins à la liste des fichiers qu'il a déjà : il n'ouvre pas le fichier visé.

| Refus | Section | Ce qui est refusé |
|-------|:-:|-------------------|
| `table-design-missing` | 5 | une ligne de `tools/crates.tsv` nomme un design qui n'existe pas, que la crate ait du code ou non ; dit une fois par design, à la première ligne qui le nomme |
| `dead-link` | 3 | un lien relatif d'un fichier `.md` de `docs/specs/` vise un fichier ou un dossier absent du dépôt. **Limites** : seule la forme `[texte](cible)` est lue, hors du code ; ni la partie après `#`, ni une adresse de site, ni un chemin qui commence par `/` ne sont vérifiés |
| `dead-reference` | 3 | un nom de document (`….md`), dans un texte de `docs/` ou sur une ligne de commentaire (`.rs`, `.toml`, `.sh`, `.yml`, `.slang`), ne mène à aucun fichier : un chemin sous `docs/specs/` ou `amendements/`, un fichier numéroté, un fichier de `docs/regles/`, ou le nom court d'une spec retirée. Même faute : un ancien texte cité par son numéro (le mot `amendment` ou `amendement`, puis un nombre). Même faute aussi : juste après le nom d'un fichier de `docs/specs/`, un « point N » ou une « ligne N » (`point`, `line`) dont le numéro n'ouvre aucun point ni rang de ce fichier (le numéro d'un titre est celui d'une section). **Limites** : ni une chaîne du code, ni un commentaire en fin de ligne de code, ni le texte d'un lien, ni un autre nom court, ni un nombre écrit à la ligne qui suit le mot `amendment` ne sont lus |
| `origin-document-missing` | 7 | le texte `origin` d'un réglage nomme un fichier `docs/….md` absent du dépôt, dans toutes les crates, crates-frontière comprises. **Limite** : la section ou le numéro qui suit le chemin n'est pas vérifié |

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

**La fédération** (`007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §3.14). `xtask` déclare ses commandes avec la macro de
`t3dd_command`, dans le domaine `dev` ; `cargo xtask catalog` écrit le catalogue
`t3dd.catalog.v1` sur la sortie standard ; `cargo xtask call <nom> --args '<json>'` exécute
et écrit l'enveloppe ; l'outil `t3dd` les fédère (son L7, `dev_federation.rs`). `xtask` ne
prend ni `tokio`, ni `rmcp`, ni `clap`. La progression d'une commande longue devient des
événements déclarés (`dev.build_time.trial_done`, `dev.bench.waiting`), rendus en lignes
sur la sortie d'erreur par `cargo xtask call` (report PIL-12 de P0).

**Les commandes**, déclarées dans `xtask/src/commands/` (classes selon `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §3.4 :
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
  `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/008-core-reversible-nos-types-la-bibli.md` §3.11.4 : c'est une lecture du texte (un alias de type local qui cache le chemin
  est suivi dans le fichier, pas au-delà).
- **`dev.math_usage.measure`** (`observe`) : par crate du moteur, les éléments de
  `t3dd_math` qu'elle nomme ; les éléments publics de `t3dd_math` que personne ne nomme
  (`001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.11.4 et §9, commit `e1420d9`). Pas d'étape : un relevé pour le rapport, sans seuil.

**Les étapes de `tools/check.sh` après LT** (chaque étape demandée présente dans `--help` et
dans la CI, critère de `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §14) :

| Étape | Défaut ou nommée | Ce qu'elle lance | Job de la CI |
|-------|:---:|------------------|--------------|
| `fmt`, `clippy`, `test`, `release` | défaut | inchangées | inchangés |
| `clippy-all-features`, `test-all-features`, `doc` | défaut | la liste de `dev.features.list` pour ce système (§15.3) ; au contrôle d'un lot, `doc` n'allume pas les options `test-support`, que le contrôle complet documente | lints, tests, documentation (trois systèmes) |
| `conformity` | défaut | le binaire `conformity-check` (`cargo run -p conformity-check`), le même code que `dev.conformity.check` (§15.7) | conformité, licences et graphe |
| `deny` | défaut | inchangée | idem |
| `crate-graph` | défaut | `dev.crate_graph.check` | idem |
| `math-api` | défaut | `dev.math_api.check` | idem |
| `hardcoded` | défaut | `dev.hardcoded.check` | idem |
| `command-parity` | défaut | `cargo test` des tests de parité de `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §12 (`parity_*`, `parity_terminal_to_catalog`, `dev_federation`) avec `--ignored`, sur leurs seules cibles : une commande `cargo` directe, sans logique ; les tests sont marqués `#[ignore = "run by the command-parity step"]` (demande D2) pour ne pas tourner deux fois avec l'étape `test` | lints, tests, documentation (trois systèmes : les modules présents dépendent du système) |
| `settings-coverage` | défaut | `dev.settings_coverage.check` (§15.4) | idem |
| `module-presence` | défaut | `dev.module_presence.check` (plus bas) | un job à lui, trois systèmes |
| `profiling-full` | défaut | `cargo clippy` et `cargo test` de `t3dd_profiling` et de `p0-profilage` avec `--features p0-profilage/instrumentation`, qui allume aussi `t3dd_profiling/instrumentation` (§15.9, amendement [`002-relecture-de-lt1-profiling-full-et-liste-de-l-analyse-web`](amendements/002-relecture-de-lt1-profiling-full-et-liste-de-l-analyse-web.md)) | lints, tests, documentation (trois systèmes) |
| `advisories`, `build-time-tool` | nommée | inchangées (la seconde par `dev.build_time.measure`) | inchangés |
| `bench` | nommée, jamais en CI | `dev.bench.check` | — |

**`dev.module_presence.check`** (`control` : lance `cargo` et l'outil `t3dd` ;
`xtask/src/module_presence.rs`, LT6 ; arguments, résultat et événement au §15.12) ;
l'étape `module-presence` n'est que son appel. Sur `game` (défaut
`examples/p1-simulation`), elle lance `t3dd project.module.check`, puis construit l'exemple dans
les trois sorties (développement : `t3dd-development` ; « test » : `t3dd-test` ;
« production » : aucune des deux) et une quatrième fois **sans un module**, et passe chaque
binaire à `t3dd project.module.check_presence` (`001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.6, §12). Elle échoue si un cas
du §12 de `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` échoue, et sur un binaire à marque fausse construit exprès (test). Le
module retiré : réglage `dev.module_presence.left_out_module`, défaut `auto` = le dernier,
dans l'ordre du tri, des modules présents qu'aucun autre ne requiert. Les profils :
`dev.module_presence.profiles`, défaut `["dev"]` ; la CI passe `["dev", "release"]`
(question A9). Le contrôle second par la table des symboles (`001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §12) est un relevé du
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
- **Recommandation** (`001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §13) : la prendre pour les sessions longues (éditeur, jeu
  lancé à la main) ; garder l'enregistrement complet pour une capture qui part du démarrage
  (bancs instrumentés, exemple de P0). Les exceptions de DEC-093 valent pour elle.
- **Compile sur les trois systèmes** (DEC-099) : non marquée propre à une plateforme.
- **Surface de commande** : `profiling.status` (déclarée par la façade de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`,
  `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §3.14) doit rendre en plus le mode, `off`, `full` ou `on_demand`, que porte
  la constante `INSTRUMENTATION_MODE` de la crate : **demande D3** à `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` (§9 et son
  L7), qui déclare la commande. **Démarrer, arrêter, marquer et résumer une trace** se fait
  par commande, sans outil de Tracy : `profiling.trace.*` et l'enregistreur de trace de la
  crate (amendement [`029-commandes-de-trace-du-profileur-et-mesures-demandees`](amendements/029-commandes-de-trace-du-profileur-et-mesures-demandees.md)).
- **Réglage** : la feature elle-même (build).
- **Le mode complet reste testé** (écart n°6 de la conformité) : avec `--all-features`,
  `instrumentation-on-demand` est toujours active, donc les étapes `*-all-features` ne
  testent plus que le mode à la demande. L'étape par défaut **`profiling-full`** compile,
  passe aux lints et teste `t3dd_profiling` et `p0-profilage` avec
  `--features p0-profilage/instrumentation` (qui allume aussi `t3dd_profiling/instrumentation` ;
  amendement [`002-relecture-de-lt1-profiling-full-et-liste-de-l-analyse-web`](amendements/002-relecture-de-lt1-profiling-full-et-liste-de-l-analyse-web.md) : la seule feature de `t3dd_profiling` laissait de côté le test de l'échange de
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
`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`), une série à la fois, machine au repos si possible et le résultat le dit sinon
(DEC-103). Séries, profil dev, plancher `apple-m1`, 5 essais :

| Charge | Mesure | Ce qu'elle remplace ou ajoute |
|--------|--------|-------------------------------|
| moteur (`cargo build`) | froid, incrémental (la feuille du haut du graphe, amendement [`033-mesure-incrementale-d-une-crate-feuille`](amendements/033-mesure-incrementale-d-une-crate-feuille.md)), sans changement | les trois séries « moteur » de P0 (v1) |
| socle (EX-10) | incrémental, `--modified-crate t3dd_base --allow-dependents` | première mesure « socle » |
| `p1-simulation`, exécutable lié | froid, incrémental (l'exemple, puis `t3dd_engine` avec dépendants) | la charge « exemple » de P0 ; « une charge qui relie un exécutable du moteur » (« Reçu de P0 ») |

Ensuite, avec les mêmes commandes, les mesures à refaire du « Reçu de P0 » : `lld` face à
l'éditeur d'Apple, Cranelift et la version expérimentale (DEC-097), liaison dynamique des
crates du moteur, profil dev (niveau des crates de macros), frontal parallèle, coût d'un
build `profiling`. **Seconde passe d'amendement de P1 (T-BUILD-4, DEC-154)** : le frontal parallèle et Cranelift sont remesurés sur
le vrai code de P1, pas sur le squelette (la version expérimentale commence à activer le frontal
parallèle) ; `cargo build --timings` dit si une même dépendance est compilée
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

#### 15.12 Surface de commande et réglages du lot LT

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
| `dev.spec_index.generate` | — | l'ancien index des études (archive) et `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` écrits depuis les specs | `persist` | idem | — |
| `dev.crate_skeleton.create` | `crate` (défaut : toutes les absentes) | crates de `tools/crates.tsv` créées, jamais une existante | `persist` | non | — |
| `dev.target.check` (amendement [`001-corrections-de-la-pile-des-fichiers-de-lt1-et-de-dev-target`](amendements/001-corrections-de-la-pile-des-fichiers-de-lt1-et-de-dev-target.md)) | `selection` : `socle` (les crates `kind = "socle"`, pour une cible iOS et une cible Android, sans édition de liens), `apple_mobile` (amendement [`030-les-cibles-de-telephone-dev-target-check-apple-mobile`](amendements/030-les-cibles-de-telephone-dev-target-check-apple-mobile.md) : les crates du moteur qui portent du code d'iPhone et d'iPad, socle compris, liste `APPLE_MOBILE_CRATES`, toutes leurs cibles, essais compris, compilées puis analysées pour `aarch64-apple-ios`, puis de même, options de la liste allumées, pour les crates qui en ont ; `failed_options` dit les options de la passe qui a échoué la première ; Cargo continue après une crate refusée, amendement [`030-les-cibles-de-telephone-dev-target-check-apple-mobile`](amendements/030-les-cibles-de-telephone-dev-target-check-apple-mobile.md) point 7 (a)) ou `web` (les crates `web-target = true`, pour `wasm32-unknown-unknown`, puis l'analyse de `tools/clippy-web/clippy.toml`, §15.18) | par cible : crates compilées, refusées, et pour `web` les appels refusés (fichier, ligne) ; « aucune crate choisie » dit, et réussi | `control` (lance `cargo`) | non | — |

Les trois générateurs (`dev.crate_map.generate`, `dev.spec_index.generate`, `dev.crate_skeleton.create`) remplacent les générateurs en bash (§15.7, question A1). `dev.target.check` (amendement [`001-corrections-de-la-pile-des-fichiers-de-lt1-et-de-dev-target`](amendements/001-corrections-de-la-pile-des-fichiers-de-lt1-et-de-dev-target.md)) est la commande des étapes `mobile-targets` (sélections `socle` puis `apple_mobile`, amendement [`030-les-cibles-de-telephone-dev-target-check-apple-mobile`](amendements/030-les-cibles-de-telephone-dev-target-check-apple-mobile.md)) et `web-target` (§15.17, §15.18) : LT1 l'a écrite sous la forme de passage `cargo xtask target-check socle|web`, que LT3 remplace par la commande enregistrée, comme les autres formes de LT1 et LT2 (§15.1). Les cibles sont installées par la CI ; sur la machine du mainteneur, seules celles qu'il a accordées (DEC-252 : `aarch64-apple-ios` ; DEC-254 : tvOS et visionOS) ; absente, la cible est dite (`unavailable`, `details.reason` = `target_missing`) ; sans compilateur C du kit Android, de même (`details.reason` = `c_compiler_missing`, amendement [`009-precisions-de-lt2b-c-compiler-missing-pression-thermique`](amendements/009-precisions-de-lt2b-c-compiler-missing-pression-thermique.md)). Statut de sortie : 3, comme tout refus `unavailable` ; la forme de passage de LT1 sort encore en 1, et LT3 l'aligne en la remplaçant par la commande enregistrée.

**Codes d'erreur.** Seuls les codes généraux de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md` §3.5.3 et les codes de domaine
`dev.<raison>` que chaque commande déclare (`errors`, `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §3.3) ; aucun code
n'est inscrit dans `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`. Un refus rend le code général `unavailable` (statut 3),
avec la raison dans `details.reason` (`machine_locked`, `compiler_running`, `tree_changed`,
`result_exists`, `results_dir_seen_by_git`, `load_unreadable`). Un processus interrompu par
un signal (Ctrl-C, arrêt) ne rend aucun statut de l'outil : c'est le système qui le pose
(128 plus le numéro du signal, 130 pour Ctrl-C dans un shell). Dès son premier build mesuré, la série
écoute ces signaux : elle arrête chaque groupe de build tenu, puis joue l'action par défaut du
signal, qui la finit avec ce même statut (§15.5). Le verrou par fichier est rendu par le système. `measure.sh`
choisissait 129, 130 et 143 lui-même : ces statuts partent avec lui.

Ce qui ne peut pas être exposé : rien. Les points d'entrée de processus (`cargo xtask
catalog`, `cargo xtask call`, `tools/check.sh`, le binaire du contrôle de conformité,
§15.7) sont ceux que `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md` §3.12.1 admet.

**Réglages.** Prise d'effet : l'outillage est fait de commandes lancées une à une ; un
réglage prend effet **au prochain appel** de la commande qui le lit (aucun ne change une
commande en cours). Sources : celles de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` pour les réglages de portée `global`
que l'outillage lit ; « projet » = `settings/project.toml` du dépôt (le dépôt du moteur est
le projet de l'outil `xtask`, `001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §9) ; « session » = arguments de la commande.

| Réglage | Type | Défaut, et d'où il vient | Bornes | Unité | Sources | Prise d'effet |
|---------|------|--------------------------|--------|-------|---------|:---:|
| `dev.crate_graph.socle_domains` | liste | les domaines du socle et de l'outil `t3dd` de `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §9.3, recopiés `[à vérifier à LT1 contre la liste finale de 007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md]` ; repli jusqu'à LT3, où la liste est lue dans `t3dd_command` (demande D4) et le réglage disparaît | 256 éléments | — | défaut, projet | prochain appel |
| `dev.crate_graph.game_workspaces` | liste de chemins | `["examples/p1-simulation"]` : seul jeu du workspace en P1 | 64 éléments | — | défaut, projet | prochain appel |
| `dev.hardcoded.allowed_literals` | liste d'entiers | `[0, 1]` : `001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §9 (ligne `dev.hardcoded.allowed_literals`) | 16 éléments au plus | — | projet, session (`001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §9) | prochain appel |
| `dev.hardcoded.paths` | liste de chemins | `crates/*/src`, `xtask/src`, `tools/*/src`, `examples/*/src`, `bench/*/src`, `bench/*/*/src` (amendement [`023-retouches-de-levee-tooling-nombres-en-dur`](amendements/023-retouches-de-levee-tooling-nombres-en-dur.md), amendement [`025-nombres-en-dur-des-bancs-reponse-du-mainteneur`](amendements/025-nombres-en-dur-des-bancs-reponse-du-mainteneur.md) et amendement [`036-nombres-en-dur-des-exemples-et-des-bancs-levee-exemples`](amendements/036-nombres-en-dur-des-exemples-et-des-bancs-levee-exemples.md)) : `001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §9 | 256 éléments au plus | — | projet, session (`001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §9) | prochain appel |
| `dev.hardcoded.excluded_paths` | liste de chemins (dossiers ou fichiers) | les seize bancs préparatoires de `bench/` (amendement [`025-nombres-en-dur-des-bancs-reponse-du-mainteneur`](amendements/025-nombres-en-dur-des-bancs-reponse-du-mainteneur.md) et amendement [`036-nombres-en-dur-des-exemples-et-des-bancs-levee-exemples`](amendements/036-nombres-en-dur-des-exemples-et-des-bancs-levee-exemples.md)) : `001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §9 | 256 éléments au plus ; `*`, la racine et un chemin absent refusés | — | projet, session (`001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §9) | prochain appel |
| `dev.bench.load_limit_percent` | entier ou `auto` | **`derived(bench_load_limit_rule, reads = ["cpu.levels"])`** (DEC-105, DEC-148 ; passe de cohérence du 2026-11-19) : la charge que les autres programmes peuvent prendre sans toucher aux cœurs du niveau le plus rapide, soit **100 % × le nombre de cœurs logiques de tous les niveaux sauf le plus rapide** ; sur une machine d'**un seul niveau** de cœurs, **100 %** (un cœur : toute charge au-delà dispute un cœur au banc) ; le nombre de cœurs et leurs niveaux sont lus au lancement de la commande, jamais supposés. **Exemple de ce que la règle donne** : sur la machine de mesure du moment (M2 Max, 12 cœurs logiques, 8 de performance et 4 d'efficacité), 400 %, la valeur que `measure.sh` et `bench-runner` écrivaient en dur ; sur un processeur à un seul niveau de 16 cœurs, 100 % ; sur un processeur hybride de 8 cœurs performance à deux fils et 16 cœurs d'efficacité, 1 600 % ; sur une machine à un ou deux cœurs, 100 %. Un fait de niveaux absent (système qui ne les donne pas) : la machine est lue comme d'un seul niveau | ≥ 1 | % d'un cœur | défaut, projet, session | prochain appel |
| `dev.bench.wait_limit_seconds` | entier | 600 : attente la plus longue, reprise de `measure.sh` (`bench/shared/README.md`) | ≥ 0 | s | idem | prochain appel |
| `dev.bench.poll_seconds` | entier | 10 : idem | ≥ 1 | s | idem | prochain appel |
| `dev.bench.cooldown_seconds` | entier | 60 : pause pour que la puce refroidisse après les builds d'un banc, avant l'attente (`T3DD_BENCH_COOLDOWN_SECONDS`, `bench/shared/README.md`, « Réglages ») ; **lu par les bancs de `bench-runner`, pas par la série** : aucun build ne précède l'attente d'une série (§15.5) | ≥ 0 | s | idem | prochain appel |
| `dev.bench.allow_compilers` | booléen | non : DEC-103 permet de lever le refus ; la levée est écrite dans le résultat | — | — | idem | prochain appel |
| `dev.bench.compilers` | liste de noms de programmes | `rustc`, `cargo`, `clippy-driver` : les trois programmes qui compilent quand on construit (le compilateur, Cargo qui le pilote, et le pilote de clippy, qui compile lui aussi) ; liste de `bench-runner` (`T3DD_BENCH_COMPILERS`) | 32 éléments | — | idem | prochain appel |
| `dev.bench.tools` | liste de noms de programmes | `["xtask"]` : l'outil de mesure du temps de build lancé à la main, qui n'est pas un banc de `bench-runner` et n'en prend donc pas le verrou (`T3DD_BENCH_TOOLS`). Les bancs de `bench-runner` s'excluent entre eux par le verrou, pas par cette liste ; une série lancée par `xtask` s'exclut elle-même, ses parents compris (§15.5) | 32 éléments | — | idem | prochain appel |
| `dev.bench.listed_processes` | entier | 7 : programmes les plus actifs écrits dans les conditions, `bench/shared/README.md` | 1 à 64 | — | idem | prochain appel |
| `dev.bench.thermal_pressure_limit` | entier | 0, nominale : `bench/shared/README.md` | 0 à 4 | niveau | idem | prochain appel |
| `dev.bench.end_look_ms` | entier | 100 : un regard est un appel au système, et un dixième de seconde est assez tôt pour qui attend la réponse (amendement [`038-dev-bench-run-lancer-un-banc`](amendements/038-dev-bench-run-lancer-un-banc.md), point 11) ; lu par l'outil seul | 1 à 2³² − 1 | ms | défaut, projet | prochain appel |
| `dev.bench.read_after_end_ms` | entier | 1 000 : ce que le banc écrit avant sa fin est toujours lu, jusqu'à la marque de sa fin ; ce qui vient après vient d'un programme laissé en vie, qu'une seconde suffit à écouter (amendement [`038-dev-bench-run-lancer-un-banc`](amendements/038-dev-bench-run-lancer-un-banc.md), point 11 ; amendement [`040-dev-bench-run-sortie-perdue-sous-charge`](amendements/040-dev-bench-run-sortie-perdue-sous-charge.md), point 6) ; 0 : la course répond dès que ce que le banc a écrit est lu ; lu par l'outil seul | 0 à 2³² − 1 | ms | défaut, projet | prochain appel |
| `dev.bench.end_mark_wait_ms` | entier | 60 000 : borne d'un défaut, une marque de la fin qu'un système n'a pas gardée entière ; la marque est lue en 16 ms au plus sous charge (amendement [`040-dev-bench-run-sortie-perdue-sous-charge`](amendements/040-dev-bench-run-sortie-perdue-sous-charge.md), point 5) ; lu par l'outil seul | 1 à 2³² − 1 | ms | défaut, projet | prochain appel |
| `dev.build_time.cargo_color` | choix | `never` : §15.5 | `never`, `always`, `auto` | — | défaut, projet, session | prochain appel |
| `dev.build_time.results_dir` | chemin | `bench/resultats/brut/temps-de-build/<date>/` : ignoré par git (§15.5) | hors de ce que git voit | — | idem | prochain appel |
| `dev.build_time.trial_timeout_seconds` | entier | 0, aucun délai : §15.5 | ≥ 0 | s | idem | prochain appel |
| `dev.build_time.stop_reads` | entier | 3 : une lecture des processus échoue quand le système refuse un instant de lancer un programme ou de faire un fichier (EAGAIN, une table pleine) ; bash retente ainsi un `fork` refusé, après une pause ; trois tentatives, deux pauses, passent un tel instant sans retenir l'arrêt longtemps ; sous Windows, borne aussi les lancements de `taskkill` qui n'ont pu se faire (amendement [`042-arret-d-un-essai-l-heure-de-depart-du-programme`](amendements/042-arret-d-un-essai-l-heure-de-depart-du-programme.md)) ; lu par l'outil seul | 1 à 2³² − 1 | lectures | défaut, projet | prochain appel |
| `dev.build_time.stop_read_pause_ms` | entier | 1 000 : la première pause de bash avant de retenter un `fork` refusé (EAGAIN), le temps que des programmes finissent et rendent leur place (amendement [`042-arret-d-un-essai-l-heure-de-depart-du-programme`](amendements/042-arret-d-un-essai-l-heure-de-depart-du-programme.md)) ; 0 : aussitôt ; lu par l'outil seul | 0 à 2³² − 1 | ms | défaut, projet | prochain appel |
| `dev.build_time.stop_rounds` | entier | 5 : un build lance au plus quatre générations de processus sous Cargo (un script de build ou le compilateur, le pilote de l'éditeur de liens, l'éditeur de liens) ; un tour arrête au moins la génération lancée depuis la lecture d'avant : quatre tours arrêtent l'arbre le plus profond, un cinquième ne voit rien de nouveau (amendement [`042-arret-d-un-essai-l-heure-de-depart-du-programme`](amendements/042-arret-d-un-essai-l-heure-de-depart-du-programme.md)) ; lu par l'outil seul, sous Windows | 1 à 2³² − 1 | tours | défaut, projet | prochain appel |
| `dev.build_time.frozen_poll_ms` | entier | 50 : l'attente de CPython d'un enfant avec une limite de temps (`subprocess`, `Popen._wait`) le regarde avec une pause qui double d'une demi-milliseconde jusqu'à 50 ms ; un regard ne coûte rien, et 50 ms de retard ne se voient pas à côté d'un arrêt déjà au-delà de sa limite (amendement [`042-arret-d-un-essai-l-heure-de-depart-du-programme`](amendements/042-arret-d-un-essai-l-heure-de-depart-du-programme.md)) ; lu par l'outil seul, sous Unix | 1 à 2³² − 1 | ms | défaut, projet | prochain appel |
| `dev.settings_coverage.report_dir` | chemin | `bench/resultats/brut/settings-coverage/<date>/` : ignoré par git ; le rapport de chantier le recopie | hors de ce que git voit | — | idem | prochain appel |
| `dev.module_presence.left_out_module` | texte | `auto` : §15.8 | un module présent | — | idem | prochain appel |
| `dev.module_presence.profiles` | liste | `["dev"]` ; la CI passe `["dev", "release"]` (question A9) | profils du workspace | — | idem | prochain appel |
| `dev.conformity.threads` | entier | 0 : un fil de lecture par cœur lu ; à 1 pendant qu'un banc tient la machine (amendement [`014-ce-que-le-code-de-lt4-conformite-en-rust-precise`](amendements/014-ce-que-le-code-de-lt4-conformite-en-rust-precise.md), point 11) | ≥ 0 ; jamais plus de fils que de cœurs lus ni que de lots de fichiers (amendement [`037-bornes-des-reglages-de-build-precisions-de-build-aux-bornes`](amendements/037-bornes-des-reglages-de-build-precisions-de-build-aux-bornes.md) point 1) | fils | défaut, projet, session | prochain appel |
| `dev.check.shell` | texte | `auto` : le premier `bash` du `PATH`, cherché par l'outil (amendement [`013-ce-que-le-code-de-lt3-commandes-dev-precise`](amendements/013-ce-que-le-code-de-lt3-commandes-dev-precise.md), points 10 et 11) | un programme `bash`, jamais le lanceur de WSL | — | idem | prochain appel |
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
| dépendances refusées | `trillion3d-math` | DEC-122 (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/008-core-reversible-nos-types-la-bibli.md` §3.11.4) |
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

#### 15.13 Stack et dépendances du lot LT

Aucune dépendance nouvelle pour le dépôt : chacune est déjà choisie, versionnée et contrôlée
par le design qui la cite ; ce §15 ne fait que la donner à l'outillage. Résolution et
licences refaites par `cargo-deny` au début de chaque passe qui en prend une (critère de L0
de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).

| Dépendance | Version | Options | Licence (chaîne) | Prise par | Design qui la cite |
|------------|---------|---------|------------------|-----------|--------------------|
| `t3dd_command`, `t3dd_command_macros` | du workspace | — | nôtre | `xtask` (LT3) | `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §10 |
| `t3dd_settings`, `t3dd_settings_macros` | du workspace | — | nôtre | `xtask` (LT5) | `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §10 |
| `bench-runner` | du workspace (`bench/shared`) | — | nôtre | `xtask` (LT2) ; projets de `bench/` | ce design, §15.5 |
| conformité (`tools/conformity`) | du workspace | — | nôtre | `xtask` (LT4) | ce design, §15.7 |
| `serde_json` | 1.0.154 | `preserve_order` | MIT OR Apache-2.0 | `bench-runner` (LT2), `xtask` par `t3dd_command`, le binaire de conformité (sortie JSON) | `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §10 |
| `syn` (avec `quote`, `proc-macro2`, `unicode-ident`) | 3.0.10 (1.0.47, 1.0.107) | **amendement [`001-corrections-de-la-pile-des-fichiers-de-lt1-et-de-dev-target`](amendements/001-corrections-de-la-pile-des-fichiers-de-lt1-et-de-dev-target.md)** : la clé du workspace garde le jeu d'`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §10 (`default-features = false`, `derive`, `full`, `parsing`, `printing`, `proc-macro`, `clone-impls`) ; LT4 et LT5 la reprennent avec `features = ["visit"]` en plus (Cargo unit les options), seul ajout qu'ils font | MIT OR Apache-2.0 ; `unicode-ident` : (MIT OR Apache-2.0) AND Unicode-3.0 | conformité (LT4), `xtask` pour `dev.hardcoded.check` (LT5) | `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §10, `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §10 |
| `toml_parser` (avec `winnow`) | 1.1.5+spec-1.1.0 (1.0.5) | **amendement [`001-corrections-de-la-pile-des-fichiers-de-lt1-et-de-dev-target`](amendements/001-corrections-de-la-pile-des-fichiers-de-lt1-et-de-dev-target.md)** : la clé du workspace, épinglée `=1.1.5`, sans défaut ; `std`, **`simd`** pour toute crate qui la reprend, la conformité comprise (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §10 et §14 : Cargo unit les options d'une crate partagée, et la règle 7 de `prep-scene-formats` l'a retenue) ; `winnow` tenue par `Cargo.lock` | MIT OR Apache-2.0 (`winnow` : MIT ; `memchr`, tiré par `simd` : Unlicense OR MIT) | conformité (LT4), `dev.bench.check` | `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §10, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §10 |
| `tracy-client` | 0.19.0 | en plus d'`enable` et `only-localhost` : `ondemand` (qui active `sys/ondemand`, lu dans le manifeste de la crate publiée), seulement par la feature `instrumentation-on-demand` | MIT/Apache-2.0 ; aucun paquet de plus : l'option ne fait que compiler le client C++ autrement | `t3dd_profiling` (LT1) | ce design, §10 et §15.9 |

Aucune crate-frontière, aucun `unsafe` : la conformité et les générateurs ne font que lire et
écrire des fichiers ; le clonage APFS passe par la bibliothèque standard ou la commande du
système (§15.11).

#### 15.14 Défauts, état de l'art, alternatives

**Défauts que le lot LT touche** (les autres lignes du §7 ne changent pas) :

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
| Réécrire dans `xtask` la partie « machine » de `bench-runner` | `xtask` resterait sans lien avec `bench/` | la même logique deux fois, avec des listes recopiées et un test d'égalité : ce que l'ancien suivi des lots (archive) demande de supprimer |
| `xtask` dépend de `bench/shared` resté hors du workspace | aucun changement de membres | un paquet à `[workspace]` propre sous la racine, pris par un membre : deux racines de workspace pour Cargo, et `crate-graph` refuse un chemin hors des membres (§3.3) |
| Une bibliothèque dans `xtask` que les bancs prennent | un seul paquet | chaque banc compilerait `t3dd_command`, `syn` et le reste de l'outil |
| Garder `measure.sh` et seulement corriger ses statuts | moins de travail | DEC-100 ; deux protocoles de banc ; conditions en texte |
| Garder `tools/check.sh conformity` en bash, corrigé report par report | aucun portage | chaque report est un cas d'analyse que des motifs ne tiennent qu'à moitié (trois lots de correction, des régressions entre eux) ; DEC-100 |
| Porter aussi toute la logique de `tools/check.sh` dans `xtask` | plus aucun bash | le script n'aurait plus de logique après LT (question A1) ; le porter changerait la commande que `AGENTS.md`, la CI et les relectures nomment, pour rien de vérifiable en plus |
| Le contrôle des valeurs en dur en avertissement d'abord | moins de fausses alertes bloquantes | DEC-108 (Q5) ; une fausse alerte se lève par une constante nommée ou la liste admise |
| `--all-features` gardé, et un `cfg` dans le code pour chaque feature d'un seul système | rien à calculer | DEC-117 veut l'exclusion par la CI et `tools/check.sh` ; une feature compilée vide sur un système cacherait qu'elle n'y est pas testée |
| Un dossier de build partagé entre arbres | le cache le plus simple | sérialise les lots parallèles (§15.11) |

#### 15.15 Ce que le lot LT ne fait pas

- Il n'écrit ni code ni mesure ; il ne fixe aucun seuil de temps de build (DEC-111).
- Il ne change pas `t3dd.build-time.v1` ni les résultats publiés de P0.
- Il ne change ni `docs/regles/04-stack-imposee.md` (paragraphe « Langage » : les scripts
  admis), ni `bench/README.md`, ni `AGENTS.md`, ni `docs/regles/15-plan-d-action.md` (qui cite les
  générateurs) : l'agent qui conduit le chantier les raccorde à la fusion de LT2, LT3 et
  LT4, selon la réponse à A1 ((a), DEC-224 : `tools/check.sh` reste le seul script).
- Il n'écrit rien dans `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` ni `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` : ce qu'il
  leur demande est au §15.16 (D1 à D5), et LT ne touche aucun fichier hors de ceux de
  `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §14 tant que D5 n'y est pas.

#### 15.16 Demandes aux autres designs

Ce design n'écrit rien chez les autres (leurs architectes les amendent en ce moment) : ces
demandes sont transmises par l'agent qui conduit le chantier. Tant qu'une demande n'est pas
reçue, la passe qui en dépend attend (§14).

| # | Design, endroit | Demande | Pourquoi | Passe qui l'attend |
|:--:|-----------------|---------|----------|--------------------|
| D1 | `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`, son L4 (test `settings_coverage`) | marquer le test `#[ignore = "run by the settings-coverage step"]`, raison écrite | l'étape `test` ne le lance pas une seconde fois ; `dev.settings_coverage.check` le lance avec `--ignored` (§15.4) | LT5 |
| D2 | `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`, §12 et son L7 (tests `parity_*`, `parity_terminal_to_catalog`, `dev_federation`) | les marquer `#[ignore = "run by the command-parity step"]` | même raison, étape `command-parity` (§15.8) | LT3 |
| D3 | `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, §9 (`profiling.status`) et son L7 | ajouter au résultat de `profiling.status` un champ `mode` : `off`, `full` ou `on_demand`, lu dans `t3dd_profiling::INSTRUMENTATION_MODE` | dire par commande quel mode d'enregistrement tourne (§15.9) | LT1 livre la constante ; L7 la lit |
| D4 | `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`, §9.3 et son L1 | publier la liste des domaines du socle et de l'outil `t3dd` (§9.3) comme une constante de `t3dd_command` | `dev.crate_graph.check` contrôle qu'aucun module ne prend un domaine du socle ; une seule liste, pas une copie (§15.2, §15.12) | LT3 ; d'ici là, réglage de repli |
| D5 | `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, §14, ligne LT | ajouter aux fichiers de LT : `tools/conformity/**` ; `tools/gen-carte-crates.sh`, `tools/gen-index-specs.sh`, `tools/gen-squelette.sh`, `tools/normaliser-etudes.sh` ; toute `tools/check.sh conformity`, section « Licences » comprise ; dans les projets de `bench/` qui recopient les listes, les copies, `LEFT_OUT_OF_XTASK` et leur `Cargo.lock` | questions A1, A2, A3 ; §14 | LT2, LT3, LT4 |


#### 15.17 Seconde passe de P1 (2026-11-18)

Ce que les décisions prises depuis la soumission ajoutent à l'outillage et au
profilage ; chaque point dit la passe qui le porte et ce qui le teste.

| Point | Décision ou demande | Ce qui change | Passe | Test |
|-------|-------------------|---------------|:---:|------|
| la passe LT7 nommée ici | relecture de la première passe d'amendement (DEC-136) | ligne LT7 au §14, sept passes | — | — |
| troisième puits du profileur (T-CPU-15) | T-CPU-15 | `t3dd_profiling` réserve un puits de **la plateforme** à côté de `sink_inert` et `sink_tracy` (Instruments et ses repères sous Apple, Perfetto sous Linux et Android, PIX sous Windows et Xbox) : une option `sink-platform`, coupée, qui se compile **à vide** en P1 ; son branchement sur chaque traceur vient en P2, après la recherche de DEC-083 (aucune crate Rust éprouvée n'a été trouvée pour ces interfaces) | LT1 | `tests/zero_cost.rs` étendu : l'option coupée laisse l'exécutable identique à l'octet |
| compteurs et tracés à domaine | DEC-144 | les compteurs et tracés du profileur portent une étiquette de domaine (`ProfileDomain` : processeur, carte graphique, mémoire, réseau, chargement) ; `profiling.status` (`001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §9) les liste ; sans instrumentation, rien n'est compilé | LT1 | `tests/zero_cost.rs` ; test de l'étiquette dans un build instrumenté |
| compiler le socle pour iOS et Android dans la CI | DEC-142 (« un chemin qui ne s'exécute pas ici est compilé à chaque contrôle »), DEC-153 (allocateur du système sur téléphone) | une étape de la CI fait `cargo check` des crates du socle pour une cible iOS et une cible Android, sans édition de liens ; puis (amendement [`030-les-cibles-de-telephone-dev-target-check-apple-mobile`](amendements/030-les-cibles-de-telephone-dev-target-check-apple-mobile.md), lot `controle-metal-cibles-telephone`) la sélection `apple_mobile` compile, essais compris, et analyse pour iOS les crates du moteur qui portent du code d'iPhone et d'iPad, socle compris (la couche Metal, le point d'entrée d'un hôte, des crates du socle), puis de même avec les options de la liste allumées ; la cible est installée par la CI, et sur la machine du mainteneur depuis DEC-252 (`aarch64-apple-ios`) | LT1 ; `controle-metal-cibles-telephone` | l'étape passe (hors l'écart daté du amendement [`030-les-cibles-de-telephone-dev-target-check-apple-mobile`](amendements/030-les-cibles-de-telephone-dev-target-check-apple-mobile.md) point 7 (h)) ; un appel propre à un système mal gardé échoue, dans chacune des deux sélections |
| temps de build (T-BUILD-4) | DEC-154 | §15.10 : frontal parallèle et Cranelift remesurés sur le vrai code, unification des options par `cargo build --timings`, `wild` documenté | LT2 (les séries), puis l'agent de mesures | une série d'essai jouée de bout en bout |
| étapes `toml-1-0` et `scene-canonical` | demandes de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` et `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` (fichiers d'or, TOML 1.0 écrit, écriture canonique vérifiée sur tout le dépôt) | `toml-1-0` : chaque fichier TOML écrit par le moteur, relu par `tomllib` de Python (version épinglée entre 3.11 et 3.14), lecteur indépendant du nôtre, dont les fichiers d'or de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` (`scene-L1`) : cette lecture est jouée par l'étape, hors de `cargo test`, et `scene-L1` ne garde que `golden_files_are_writer_output` ; **un outil de contrôle, jamais dans un binaire** : c'est un écart à « tout en Rust » pour les outils, écrit ici et accepté par le mainteneur (DEC-189, question A10 close) ; `scene-canonical` : relire puis réécrire chaque scène donne le même fichier | LT7 | l'étape refuse un fichier TOML 1.1 et une scène non canonique fabriqués |
| étape `xarch-identity` | demande d'`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` (B5, `prep-ecs-xarch`, DEC-151 ; T-ECS-6, T-CPU-13, T-PHY-6, T-ANI-14) | le test d'identité d'`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` (maths de `t3dd_math` à `ecs-L5`, empreintes après retour à `ecs-L10`) joué sur **arm64** (`macos-latest`), **x86-64** (`ubuntu-latest`, `windows-latest`) et **`wasm32-wasip1`** : la CI installe la cible et `wasmtime` (50.0.2, la dernière publiée, API de crates.io lue le 2026-11-18 ; Apache-2.0 WITH LLVM-exception, dans la liste blanche ; épinglé dans `ci.yml`), le lance comme exécuteur de la cible (`CARGO_TARGET_WASM32_WASIP1_RUNNER`) ; **un outil de CI, jamais lié au moteur**, jamais installé sur la machine du mainteneur ; chaque architecture compare ses empreintes au même fichier de référence | LT7 | l'étape refuse une empreinte fabriquée qui diffère sur une seule architecture |
| contrôle `needs` des modules | `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.6 (DEC-142) | `dev.crate_graph.check` refuse une valeur de `needs` qui n'a pas la grammaire d'un fait | LT1 | cas du §15.2 étendu |

Rien d'autre ne change dans le §15 ; les questions A1 à A9 restaient ouvertes à cette passe : leur état est au §15.20 (A1, A2, A6 tranchées par DEC-224 ; A8 passée à la mesure ; les autres retenues avec le design). La question A10,
posée par la seconde passe (le lecteur indépendant de TOML 1.0 de l'étape `toml-1-0`), est **close par
DEC-189** : le `tomllib` de Python (3.11 à 3.14), épinglé, outil de contrôle seulement, jamais lié, avec
notre propre contrôle de l'écrivain.

#### 15.18 Troisième passe de P1 (2026-11-18)

Sources : le code de jeu (DEC-203 à DEC-206), les effets visuels (DEC-202, T-EFX-27),
l'éditeur (DEC-207, DEC-209), l'export web (DEC-211, DEC-212, DEC-215) et les demandes
d'`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` ; T-BUILD-1 amendé, T-JEU-8. P1 prévoit, il ne code pas les
chantiers suivants.

| Point | Décision ou demande | Ce qui change | Passe ou lot | Test |
|-------|-------------------|---------------|:---:|------|
| profil du jeu livré (T-BUILD-1 amendé, DEC-204) | une panique dans un système du jeu livré est attrapée (`005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §3.24) | un profil de plus dans le `Cargo.toml` racine : `[profile.game-release]`, `inherits = "release"`, `panic = "unwind"` ; `release` garde `panic = "abort"` pour les outils et les bancs. La stratégie de panique vaut pour tout l'exécutable : Cargo ne permet pas de la changer par paquet (« Overrides cannot specify the `panic`, `lto`, or `rpath` settings »), et les tests l'ignorent (ils déroulent toujours) ; https://doc.rust-lang.org/cargo/reference/profiles.html, lue le 2026-11-18. Le jeu entier, moteur compris, est donc compilé avec le déroulement ; le coût se mesure au banc `prep-panne-systeme`, et sort-il du bruit, le choix revient au mainteneur (DEC-204, DEC-130) | `core-L0` (la table du profil) ; LT6 (l'étape) | étape `game-release` : `p1-simulation` construit avec `--profile game-release` sur les trois systèmes ; un système témoin qui panique y est suspendu, le binaire continue |
| une crate par mécanique de jeu (DEC-205) | P7 : le moteur fournit les mécaniques (caméra, sauvegarde, inventaire, dialogues, quêtes, capacités), chacune un module (DEC-101) | règle du découpage : une mécanique est une crate `t3dd_` + son nom (`t3dd_camera`, `t3dd_save`…), qui porte un manifeste de module (`001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.6) ; `dev.crate_graph.check` refuse une crate de mécanique sans manifeste de module | LT1 | cas du §15.2 étendu |
| effets en trois crates, jamais sur un serveur (T-EFX-27, DEC-202) | le serveur dédié n'embarque aucun module d'effets | règle : `t3dd_effects` (la simulation), `t3dd_effects_render` (le rendu), `t3dd_effects_tools` (les outils, hôte `editor`) ; `dev.crate_graph.check` refuse qu'une crate d'effets soit dépendance d'un programme d'hôte `server` | LT1 | cas du §15.2 étendu |
| l'éditeur jamais dans un jeu livré (DEC-207) | « Jouer » est un processus enfant ; seule une vue de débogage en lecture seule reste, module `debug`, marque `test` (`001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.16, point 6) | `dev.crate_graph.check` refuse qu'une crate d'hôte `editor` seulement soit dépendance d'un jeu | LT1 | cas du §15.2 étendu |
| un rechargeur jamais livré (DEC-203, T-NON-42) | le module `code_reload` a la marque `development` | l'étape `module-presence` vérifie qu'un jeu préparé en « production » ou en « test » ne contient pas `code_reload` | LT6 | un binaire de production qui l'embarque est refusé |
| étape `web-target` (DEC-211, DEC-215 ; chemin 1 : le module de jeu en WebAssembly appelle des crates du moteur ; chemin 2 : le moteur dans le navigateur) | une compilation pour `wasm32-unknown-unknown` ne suffit pas : `std::time::Instant::now`, `SystemTime::now` paniquent à l'exécution, `std::fs` et `std::thread` échouent à l'exécution (bibliothèque standard de Rust 1.100.0, `library/std/src/sys/time/unsupported.rs`, lu le 2026-11-18) | deux contrôles sur les crates centrales, celles dont le manifeste porte `web-target = true` : `t3dd_base`, `t3dd_math`, `t3dd_collections`, `t3dd_alloc`, `t3dd_journal`, `t3dd_reflect`, `t3dd_ecs`, `t3dd_tasks`, `t3dd_frame`, `t3dd_command`, `t3dd_scene`, `t3dd_settings` (les trois dernières passent par le trait `StorageBackend` de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/009-commandes-troisieme-passe-interface-grand.md` §3.18.7, jamais par `std::fs`). (a) `cargo check --target wasm32-unknown-unknown` ; (b) **une analyse statique** : `cargo clippy` pour la même cible, avec sa propre configuration (`CLIPPY_CONF_DIR=tools/clippy-web`, qui prime sur le `clippy.toml` du dépôt : https://doc.rust-lang.org/clippy/configuration.html, lue le 2026-11-18) et `-D clippy::disallowed_methods -D clippy::disallowed_types`, qui refuse `std::time::Instant::now`, `std::time::SystemTime::now`, `std::thread::spawn`, `std::thread::Builder`, `std::thread::sleep`, `std::thread::scope`, `std::time::Instant::elapsed`, `std::time::SystemTime::elapsed` (qui lisent l'heure dans la bibliothèque standard), `std::env::temp_dir`, `std::env::current_dir`, `std::process::Command`, `std::net::*`, `std::fs::*` et `std::fs::File` (liste complétée par le amendement [`002-relecture-de-lt1-profiling-full-et-liste-de-l-analyse-web`](amendements/002-relecture-de-lt1-profiling-full-et-liste-de-l-analyse-web.md)). Le code natif, sous `cfg(not(all(target_arch = "wasm32", target_os = "unknown")))` (amendement [`012-le-code-propre-au-navigateur-la-condition-de-compilation`](amendements/012-le-code-propre-au-navigateur-la-condition-de-compilation.md) : WASI garde l'horloge et les fichiers du système), n'est pas analysé pour cette cible. La cible est installée par la CI, jamais sur la machine du mainteneur. Coût pour un jeu natif : aucun, du temps de CI | LT1 | l'étape refuse une crate témoin qui appelle `Instant::now` ou `std::fs::read` ; elle passe sur les crates centrales |
| profil web (DEC-211, DEC-215 ; chemins 1 et 2) | WebAssembly ne déroule pas par défaut ; une panique arrête la page ou le module | `[profile.web-release]`, `inherits = "release"`, `panic = "abort"`, **à part de `game-release`** (le jeu natif livré, `unwind`) ; il tient avec `005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §3.24 : là où rien ne déroule, la panique d'un système arrête la page (chemin 2) ou le module de jeu (chemin 1), c'est dit, et rien du moteur ne dépend de la reprise (les erreurs sont des valeurs) ; la reprise reste un filet du jeu natif. Écrit par `core-L0` ; l'outil d'export web (P8b) le prend | `core-L0` | — |
| compilateur de nuit isolé (DEC-212) | la variante web à fils peut demander un compilateur de nuit | le compilateur de nuit, épinglé à une date, n'est employé **que par l'outil d'export web**, pour la seule variante à fils : l'outil vit hors des membres du workspace, avec son propre `rust-toolchain.toml` ; tout le reste du dépôt reste en Rust stable 1.100 (DEC-118). Contrôle `toolchain-isolation` : aucun autre `rust-toolchain.toml` que celui de la racine et celui de l'outil ; aucun `#![feature]` dans une crate du workspace ; aucune crate du workspace ne dépend de l'outil. Retour au stable dès qu'il produit cette variante. L'outil lui-même est à P8b | LT1 | le contrôle refuse un `#![feature]` et un second fichier de compilateur fabriqués |
| options de l'ECS `cell-key-128` et `full-photo` (demande d'`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`, troisième passe) | `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` : clé de cellule sur 128 bits au choix de compilation du jeu ; photo complète, que `rollback` active | les deux options portent un marqueur dans la marque de construction (`BuildMark`, `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §4), comme les options du multijoueur ; l'étape `ecs-options` construit et teste `t3dd_ecs` sans option, avec chacune seule, avec les deux | LT7 | chaque combinaison compile et passe ses tests sur les trois systèmes ; le marqueur est présent quand l'option l'est |

#### 15.19 Passe de cohérence (2026-11-19)

| Point | Ce qui change | Passe ou lot | Test |
|-------|---------------|:---:|------|
| `dev.bench.load_limit_percent` tiré de la machine de mesure (400 %, DEC-105, DEC-148) | défaut **dérivé** des niveaux de cœurs (§15.12) ; 400 % n'est plus que l'exemple de ce que la règle donne sur le M2 Max ; `bench-runner` (`bench/shared`, sa constante `DEFAULT_LOAD_LIMIT_PERCENT` et sa variable `T3DD_BENCH_LOAD_LIMIT_PERCENT`, qui accepte `auto`) et la commande portée de `measure.sh` lisent la même règle, écrite une fois | LT2 (`bench/shared`), LT3 (`dev.build_time.run_series`) | `load_limit_rule_on_synthetic_machines` : la règle jouée sur les machines synthétiques de `001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §3.6 (un cœur, un seul niveau de 16, M2 Max, hybride 8 + 16, 128 cœurs) rend les valeurs écrites ci-dessus |

Rien d'autre ne change dans le §15.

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
| W-M4 | la liaison dynamique des crates du moteur en développement | statique par défaut, dynamique permise (`dev.build.linking`, amendement [`031-liaison-dynamique-en-developpement-et-ecarts-du-build`](amendements/031-liaison-dynamique-en-developpement-et-ecarts-du-build.md)) | une option de développement, jamais dans un jeu livré | les séries du amendement [`031-liaison-dynamique-en-developpement-et-ecarts-du-build`](amendements/031-liaison-dynamique-en-developpement-et-ecarts-du-build.md) point 3 : deux cas incrémentaux (un fichier du jeu, un fichier de `t3dd_ecs`) et le démarrage de l'exemple, dans les deux modes | la règle unique du amendement [`031-liaison-dynamique-en-developpement-et-ecarts-du-build`](amendements/031-liaison-dynamique-en-developpement-et-ecarts-du-build.md) point 3 (DEC-130) : plus rapide au-delà du bruit sur les deux cas sans ralentir le démarrage au-delà du bruit, elle devient le défaut de la sortie de développement ; sinon elle reste un choix permis et documenté (accordé en place par le point 9 du amendement [`031-liaison-dynamique-en-developpement-et-ecarts-du-build`](amendements/031-liaison-dynamique-en-developpement-et-ecarts-du-build.md)) |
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
  (a) **recommandé** — `tools/check.sh conformity` se porte en Rust (passe LT4, paquet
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
- **A6. Deux règles du contrôle de code propre, à préciser** (reports de l'ancien suivi des lots (archive)) — **tranchée :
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

**Les autres questions du lot LT.** A3 (rien à décider), A4 (`bench-runner` membre du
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

**Les lecteurs d'une source Rust** (précision du 2026-12-22, demande 81). Un outil ou un essai
qui lit une source prend un lecteur de ce tableau. Il n'écrit jamais le sien :

| Lecture | Son écriture | Qui s'en sert |
|---|---|---|
| en arbre (`syn`) | `with_rust_text` et `with_rust_file`, dans `xtask` | `hardcoded`, `math_api`, les réglages de compilation, le graphe des crates |
| en jetons (`proc-macro2`) | `with_tokens`, dans `conformity-check` | `conformity`, l'emploi des maths dans `xtask` |
| signe par signe, pour les essais | `comment_end` et `literal_at`, dans `t3dd_base::test_support` ; `without_comments`, `without_items`, `texts_in` et `code_files` en sortent | les essais qui lisent des sources : `xtask`, `t3dd_editor`, `t3dd_ecs`, `t3dd_frame`, `t3dd_engine`, `t3dd_settings`, `t3dd_mcp`, `t3dd_link` |

- `hardcoded` et `math_api` ne prennent pas le lecteur des essais. Elles ont besoin des positions, de
  la documentation et des attributs, que ce lecteur retire.
- `rust_text::Strings`, dans `xtask`, suit les chaînes d'un attribut. L'outil livré s'en sert, et une
  aide d'essai n'entre pas dans un outil livré.
- `t3dd_command::test_support` ne lit aucune source elle-même (demande 154). Son option
  `test-support` n'allume aucune option de `t3dd_base`. L'essai qui appelle `refusals_written_once`
  lui donne donc le code, lu par `code_files`.

**Un saut dans l'étape `bridge-alloc`** (précision du 2026-12-22, demande 142). L'étape lit la raison
depuis le premier `skipped:` de la ligne jusqu'à sa fin. Seule la raison « aucune carte au
plancher » passe.
