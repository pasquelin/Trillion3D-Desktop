# workspace — amendement 2
Index : [workspace.md](001-workspace-sommaire-et-validation.md) · [amendements](../../P1/008-modules-et-build/README.md)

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
| `dev.hardcoded.paths` | liste de chemins | `crates/*/src`, `xtask/src`, `tools/*/src`, `examples/*/src`, `bench/*/src`, `bench/*/*/src` (amendements 24, 26 et 37) : `reglages.md` §9 | 256 éléments au plus | — | projet, session (`reglages.md` §9) | prochain appel |
| `dev.hardcoded.excluded_paths` | liste de chemins (dossiers ou fichiers) | les seize bancs préparatoires de `bench/` (amendements 26 et 37) : `reglages.md` §9 | 256 éléments au plus ; `*`, la racine et un chemin absent refusés | — | projet, session (`reglages.md` §9) | prochain appel |
| `dev.bench.load_limit_percent` | entier ou `auto` | **`derived(bench_load_limit_rule, reads = ["cpu.levels"])`** (DEC-105, DEC-148 ; passe de cohérence du 2026-11-19) : la charge que les autres programmes peuvent prendre sans toucher aux cœurs du niveau le plus rapide, soit **100 % × le nombre de cœurs logiques de tous les niveaux sauf le plus rapide** ; sur une machine d'**un seul niveau** de cœurs, **100 %** (un cœur : toute charge au-delà dispute un cœur au banc) ; le nombre de cœurs et leurs niveaux sont lus au lancement de la commande, jamais supposés. **Exemple de ce que la règle donne** : sur la machine de mesure du moment (M2 Max, 12 cœurs logiques, 8 de performance et 4 d'efficacité), 400 %, la valeur que `measure.sh` et `bench-runner` écrivaient en dur ; sur un processeur à un seul niveau de 16 cœurs, 100 % ; sur un processeur hybride de 8 cœurs performance à deux fils et 16 cœurs d'efficacité, 1 600 % ; sur une machine à un ou deux cœurs, 100 %. Un fait de niveaux absent (système qui ne les donne pas) : la machine est lue comme d'un seul niveau | ≥ 1 | % d'un cœur | défaut, projet, session | prochain appel |
| `dev.bench.wait_limit_seconds` | entier | 600 : attente la plus longue, reprise de `measure.sh` (`bench/shared/README.md`) | ≥ 0 | s | idem | prochain appel |
| `dev.bench.poll_seconds` | entier | 10 : idem | ≥ 1 | s | idem | prochain appel |
| `dev.bench.cooldown_seconds` | entier | 60 : pause pour que la puce refroidisse après les builds d'un banc, avant l'attente (`T3DD_BENCH_COOLDOWN_SECONDS`, `bench/shared/README.md`, « Réglages ») ; **lu par les bancs de `bench-runner`, pas par la série** : aucun build ne précède l'attente d'une série (§15.5) | ≥ 0 | s | idem | prochain appel |
| `dev.bench.allow_compilers` | booléen | non : DEC-103 permet de lever le refus ; la levée est écrite dans le résultat | — | — | idem | prochain appel |
| `dev.bench.compilers` | liste de noms de programmes | `rustc`, `cargo`, `clippy-driver` : les trois programmes qui compilent quand on construit (le compilateur, Cargo qui le pilote, et le pilote de clippy, qui compile lui aussi) ; liste de `bench-runner` (`T3DD_BENCH_COMPILERS`) | 32 éléments | — | idem | prochain appel |
| `dev.bench.tools` | liste de noms de programmes | `["xtask"]` : l'outil de mesure du temps de build lancé à la main, qui n'est pas un banc de `bench-runner` et n'en prend donc pas le verrou (`T3DD_BENCH_TOOLS`). Les bancs de `bench-runner` s'excluent entre eux par le verrou, pas par cette liste ; une série lancée par `xtask` s'exclut elle-même, ses parents compris (§15.5) | 32 éléments | — | idem | prochain appel |
| `dev.bench.listed_processes` | entier | 7 : programmes les plus actifs écrits dans les conditions, `bench/shared/README.md` | 1 à 64 | — | idem | prochain appel |
| `dev.bench.thermal_pressure_limit` | entier | 0, nominale : `bench/shared/README.md` | 0 à 4 | niveau | idem | prochain appel |
| `dev.bench.end_look_ms` | entier | 100 : un regard est un appel au système, et un dixième de seconde est assez tôt pour qui attend la réponse (amendement 39, point 11) ; lu par l'outil seul | 1 à 2³² − 1 | ms | défaut, projet | prochain appel |
| `dev.bench.read_after_end_ms` | entier | 1 000 : ce que le banc écrit avant sa fin est toujours lu, jusqu'à la marque de sa fin ; ce qui vient après vient d'un programme laissé en vie, qu'une seconde suffit à écouter (amendement 39, point 11 ; amendement 41, point 6) ; 0 : la course répond dès que ce que le banc a écrit est lu ; lu par l'outil seul | 0 à 2³² − 1 | ms | défaut, projet | prochain appel |
| `dev.bench.end_mark_wait_ms` | entier | 60 000 : borne d'un défaut, une marque de la fin qu'un système n'a pas gardée entière ; la marque est lue en 16 ms au plus sous charge (amendement 41, point 5) ; lu par l'outil seul | 1 à 2³² − 1 | ms | défaut, projet | prochain appel |
| `dev.build_time.cargo_color` | choix | `never` : §15.5 | `never`, `always`, `auto` | — | défaut, projet, session | prochain appel |
| `dev.build_time.results_dir` | chemin | `bench/resultats/brut/temps-de-build/<date>/` : ignoré par git (§15.5) | hors de ce que git voit | — | idem | prochain appel |
| `dev.build_time.trial_timeout_seconds` | entier | 0, aucun délai : §15.5 | ≥ 0 | s | idem | prochain appel |
| `dev.build_time.stop_reads` | entier | 3 : une lecture des processus échoue quand le système refuse un instant de lancer un programme ou de faire un fichier (EAGAIN, une table pleine) ; bash retente ainsi un `fork` refusé, après une pause ; trois tentatives, deux pauses, passent un tel instant sans retenir l'arrêt longtemps ; sous Windows, borne aussi les lancements de `taskkill` qui n'ont pu se faire (amendement 43) ; lu par l'outil seul | 1 à 2³² − 1 | lectures | défaut, projet | prochain appel |
| `dev.build_time.stop_read_pause_ms` | entier | 1 000 : la première pause de bash avant de retenter un `fork` refusé (EAGAIN), le temps que des programmes finissent et rendent leur place (amendement 43) ; 0 : aussitôt ; lu par l'outil seul | 0 à 2³² − 1 | ms | défaut, projet | prochain appel |
| `dev.build_time.stop_rounds` | entier | 5 : un build lance au plus quatre générations de processus sous Cargo (un script de build ou le compilateur, le pilote de l'éditeur de liens, l'éditeur de liens) ; un tour arrête au moins la génération lancée depuis la lecture d'avant : quatre tours arrêtent l'arbre le plus profond, un cinquième ne voit rien de nouveau (amendement 43) ; lu par l'outil seul, sous Windows | 1 à 2³² − 1 | tours | défaut, projet | prochain appel |
| `dev.build_time.frozen_poll_ms` | entier | 50 : l'attente de CPython d'un enfant avec une limite de temps (`subprocess`, `Popen._wait`) le regarde avec une pause qui double d'une demi-milliseconde jusqu'à 50 ms ; un regard ne coûte rien, et 50 ms de retard ne se voient pas à côté d'un arrêt déjà au-delà de sa limite (amendement 43) ; lu par l'outil seul, sous Unix | 1 à 2³² − 1 | ms | défaut, projet | prochain appel |
| `dev.settings_coverage.report_dir` | chemin | `bench/resultats/brut/settings-coverage/<date>/` : ignoré par git ; le rapport de chantier le recopie | hors de ce que git voit | — | idem | prochain appel |
| `dev.module_presence.left_out_module` | texte | `auto` : §15.8 | un module présent | — | idem | prochain appel |
| `dev.module_presence.profiles` | liste | `["dev"]` ; la CI passe `["dev", "release"]` (question A9) | profils du workspace | — | idem | prochain appel |
| `dev.conformity.threads` | entier | 0 : un fil de lecture par cœur lu ; à 1 pendant qu'un banc tient la machine (amendement 15, point 11) | ≥ 0 ; jamais plus de fils que de cœurs lus ni que de lots de fichiers (amendement 38 point 1) | fils | défaut, projet, session | prochain appel |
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
  admis), ni `bench/README.md`, ni `AGENTS.md`, ni `docs/specs/000-suivi/059-plan-action.md` (qui cite les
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

