# P1-lots — 4. Incohérences entre les §14 … 4.5 Ce que les seconde et troisième passes changent au découpage (2026-11-18)
Index : [P1-lots.md](003-lots.md)

## 4. Incohérences entre les §14

### 4.1 Les 24 de la première version

| # | Objet | État | Où elle est fermée |
|---|-------|------|--------------------|
| 1 | ligne `t3dd_settings_macros` et squelette | **fermée** | `core.md:2648` (six lignes), `reglages.md:2136-2139` (pas de squelette régénéré) |
| 2 | règle des `lib.rs` vides de `core-L0` citée par `ecs.md` | **fermée** | `ecs.md:3010-3013` |
| 3 | `core-L0` et la validation de `commandes.md` | **fermée** | `core.md:2648`, `commandes.md:2724` |
| 4 | `TrackId`, `TickIndex` dans `core-L1` | **fermée** dans les §14 | `core.md:2650`, `commandes.md:2759` ; reste l'esquisse de `reglages.md:1212` (point 36) |
| 5 | boucle de `core-L6`, deux tests de l'hôte des modules | **fermée** | `core.md:2655`, `ordonnanceur.md:2628`, `ordonnanceur.md:2642-2643`, `frame.md:1899`, `commandes.md:2749-2753` |
| 6 | `core-L8` et l'outil `t3dd` | **fermée** | `core.md:2657`, `commandes.md:2754-2755` |
| 7 | `ecs-L5` sans `commandes-L1` | **fermée** | `ecs.md:2990` |
| 8 | dépendances de `frame-L3`, `frame-L4` | **fermée** | `frame.md:1899-1900` |
| 9 | fichiers de `reglages-L6` ; « livré » | **fermée** | `reglages.md:2158`, `reglages.md:2165-2176` ; `ecs.md:2993`, `scene.md:2538` ; suite au point 31 |
| 10 | noms de lots dans `scene.md` | **fermée** | `scene.md:2531-2535` |
| 11 | « mécanisme de `reglages.md` », « fusionnées » | **fermée** | `ordonnanceur.md:2630`, `frame.md:1902` |
| 12 | C-9 sur `p1-simulation` à `reglages-L4` | **fermée** | `reglages.md:2156`, `reglages.md:2158` |
| 13 | auteurs des clés de `[workspace.dependencies]` | **fermée** | `core.md:2648-2649`, `core.md:2710-2712`, `ordonnanceur.md:2625`, `ecs.md:2963-2971`, `reglages.md:2139-2143`, `scene.md:2510-2517`, `commandes.md:2721-2729` ; suite au point 28 |
| 14 | bancs de `core.md`, fichiers des tests C-2 | **fermée** | `core.md:2658` (`core-L9`), `core.md:2656` |
| 15 | `ci.yml` hors de LT ; section « Licences » | **fermée** | `core.md:2659` ; « Licences » : point 30, fermé |
| 16 | `bench/shared` | **fermée** | `core.md:2659`, `workspace.md:1349` ; recouvrement : point 29, fermé |
| 17 | réglages de projet de `frame-L7` | **fermée** | `frame.md:1906-1910`, `reglages.md:2158`, `reglages.md:2178-2179` |
| 18 | propriétaire de l'exemple | **fermée** | `core.md:2656`, `core.md:2661-2678` ; `ETAT.md:429` le dit encore « à fixer » (point 37) |
| 19 | manifeste de `t3dd_ecs` | **fermée** | `ecs.md:2988` |
| 20 | réglages de `commandes.md` | **fermée** | `commandes.md:2743-2747`, `core.md:2656`, `reglages.md:2171` ; phrase périmée (point 33) |
| 21 | fichiers de tests de `frame`, de `reglages-L6` | **fermée** | `frame.md:1891-1892`, `reglages.md:2158` |
| 22 | « réveil armé » | **fermée** | `core.md:2654` |
| 23 | ordonnanceur et conducteur dans `core-L7` | **fermée** | `core.md:2656` |
| 24 | `os.user_data_dir` dans `ETAT.md` | **fermée** | `ETAT.md` (ligne retirée par `e26283b`) |

### 4.2 Les 14 de la deuxième version

Toutes **fermées** par `db22750` (numéros de ligne à ce commit).

| # | Objet | Où elle est fermée |
|---|-------|--------------------|
| 25 | `t3dd_link` dans le manifeste de l'exemple | `core.md:2658` : `core-L7` attend `commandes-L3` |
| 26 | manifestes qui nomment une crate neuve | `frame.md:1897` (`frame-L0` attend `core-L5`) ; `ordonnanceur.md:2626` (`ordonnanceur-L0` attend `core-L4`, `core-L5`) |
| 27 | `commandes-L7`, `commandes-L2` | `commandes.md:2779` (`core-LT3`) ; `commandes.md:2774` (`core-L0b`) |
| 28 | clés de LT4 | `workspace.md:1387` (`core-L0b`) ; `core.md:2698` |
| 29 | propriété de `bench/shared` | `workspace.md:1615-1620` (bancs préparatoires jusqu'à LT2, LT seul ensuite) ; suite au point 39, fermé |
| 30 | section « Licences » | `workspace.md` §13 (A2), §14 (LT4) ; A2 tranchée en (a) par DEC-224 : retirée sans portage |
| 31 | branchement des réglages | `core.md:2657` (`core-L6` dépend de `reglages-L1`, reprend S3, copies, annuaire), `core.md:2658` (`core-L7`) ; `frame.md:1898`, `1900`, `1901`, `1903` (`frame-L1`, `L3`, `L4` dépendent de `reglages-L1` ; `L6` sans `frame.set_fixed_step`) |
| 32 | `core-L0b` en une passe | gardé en une passe (décision de l'agent qui conduit) : sans effet, `commandes-L1` et `reglages-L1` attendent déjà les sept validations |
| 33 | nom `CommandCoreSettings` | `commandes.md:2759` |
| 34 | fichiers de plateforme et script des réglages | `reglages.md:1747`, `reglages.md:2161` |
| 35 | fichiers neufs de l'exemple | `core.md:2678-2682` |
| 36 | `TrackId` dans `reglages.md` | `reglages.md:1212` (`pub use t3dd_base::{TrackId, TickIndex}`) |
| 37 | `ETAT.md` sur l'exemple | `ETAT.md:428` (`a4accdb`) |
| 38 | LT6 sans identifiant | `workspace.md:1390` (`commandes-L6`) ; `core.md:2703` aussi (point 41, fermé) |

### 4.3 Les trois de la troisième version

Toutes **fermées** par `154fa75` (numéros de ligne à ce commit).

| # | Objet | Où elle est fermée |
|---|-------|--------------------|
| 39 | LT2 et les bancs préparatoires | `workspace.md:1386` (colonne « Dépend de » de LT2), `workspace.md:1617` et `core.md:2706` : LT2 attend la fusion de **tous** les lots de bancs préparatoires de P1 ; la raison fausse (« donc mesurés ») est retirée ; LT1 n'attend que les designs ; assouplie par DEC-223 (point 87) |
| 40 | `core.md` : « Points signalés à l'agent qui conduit » | `core.md:2705-2711` : le paragraphe ne laisse plus que la règle de `bench/shared` et la section « Licences » (A2), l'une et l'autre tranchées ; `core.md` n'est plus périmé |
| 41 | `core.md` : dépendance de LT6 | `core.md:2703` : `commandes-L6` (`t3dd_cli`), comme `workspace.md:1390` |

Reportés sans numéro de `154fa75` (déjà dans la table du §1 et le §3) :

- `scene-L0` attend aussi `core-L5` (`t3dd_journal` au manifeste) et ne nomme plus
  `t3dd_module` ; `scene-L7` en ajoute la ligne (exception écrite, `scene.md` §10, §14).
- `reglages-L1` attend aussi `core-L5` ; `reglages-L2` ajoute `t3dd_settings_macros` au
  manifeste de `t3dd_settings` et une réexportation à `lib.rs` (exception écrite,
  `reglages.md` §14).
- `reglages-L6` possède aussi `settings/platforms/*.toml` et `scripts/reglages-demo.jsonl`
  de l'exemple, créés par lui (`reglages.md` §14).
- `core-LT4` ajoute l'entrée `tools/conformity` à `members` : trois écrivains de la ligne
  (`core-L7`, `core-LT2`, `core-LT4`), chacun son entrée (`core.md:2720`).

Les numéros de ligne du §4.1 sont ceux de `e26283b`, ceux du §4.2 de `db22750`.

Aucun lot ne fournit deux fois la même chose ; aucune boucle de dépendances (vérifié par le
calcul des vagues sur la table du §1).

### 4.4 Ce que DEC-136 change au découpage (2026-11-18)

Les sept §14 sont amendés pour le multijoueur par défaut (DEC-136 et sa précision par le
mainteneur), puis repris sur la relecture de conformité du même jour. Ce qu'il faut savoir pour
lancer :

| # | Objet | Où c'est écrit |
|---|-------|----------------|
| 42 | quatre lots neufs : `ecs-L10` (tout le code de l'option `rollback` de `t3dd_ecs`), `ecs-L11` (banc `bench/ecs-instantane`), `frame-L9` (tout le code des options `paired-tracks` et `rollback` de `t3dd_frame`), `frame-L10` (bancs `bench/resimulation`, `bench/session-solo`) ; et une passe neuve de LT, `core-LT7` (l'étape `multiplayer-options`) | `ecs.md` §14, `frame.md` §14, `core.md` §14 ; table du §1 |
| 43 | **aucune boucle entre lots** : les lots du socle (`ecs-L4`, `L5`, `L6` ; `frame-L1`, `L2`, `L3`) ne posent que des points d'accroche génériques, sans code d'option ; tout le code des options est à `commandes-L1`, `ecs-L10`, `frame-L9` ; le test du rôle `local_pair` avec l'option est à `frame-L9`, celui des refus à `core-L7` ; l'étape qui construit les crates avec et sans leurs options est à `core-LT7`, après les lots qui les écrivent | `ecs.md` §3.17, `frame.md` §3.15, `core.md` §3.12 ; vérifié par le calcul du §2.2 |
| 44 | fichiers neufs, un propriétaire chacun : `crates/t3dd_ecs/src/rollback/**` (coquille créée par `ecs-L3`, à `ecs-L10` ensuite), `crates/t3dd_frame/src/pairing/**`, `src/resim/**` et `src/effects/**` (coquilles de `frame-L0`, à `frame-L9` ensuite) ; leurs tests `tests/l10_*.rs` et `tests/l9_*.rs` ; trois dossiers de bancs | `ecs.md` §14, `frame.md` §14 |
| 45 | options de crates : `rollback` (`t3dd_command`, `t3dd_ecs`, `t3dd_frame`), `replication` (`t3dd_ecs`), `paired-tracks` (`t3dd_command`, `t3dd_frame`) ; chacune déclarée par le lot qui possède le manifeste (`commandes-L1`, `ecs-L3`, `frame-L0`), éteinte par défaut ; l'exemple les prend par son option `multiplayer-test` (`core-L7`, seul auteur du manifeste de l'exemple) | `commandes.md` §14, `ecs.md` §14, `frame.md` §14, `core.md` §14 |
| 46 | dépendances nouvelles : `frame-L10` attend aussi `scene-L7` (la scène de l'exemple) et `ecs-L8` (la commande de jeu `demo.move`) ; `scene-L4` ne lit pas l'annuaire des modules (il reçoit la liste `ModulesNotHosted`, que `scene-L7` remplit), donc son manifeste n'a pas à nommer `t3dd_module` ; `core-L8` prouve la marque sur un jeu d'essai, l'exemple est vérifié par `core-LT6` | table du §1 |
| 47 | contenus complétés, sans fichier nouveau : `core-L1`, `L2`, `L6`, `L7`, `L8`, `LT1`, `LT6` ; `commandes-L1`, `L2` ; `ordonnanceur-L3`, `L6` ; `ecs-L3` à `L6`, `L8` ; `frame-L0` à `L3`, `L6` ; `reglages-L1`, `L2`, `L4` ; `scene-L0`, `L4`, `L7` | table du §1, marques « DEC-136 » |
| 48 | vingt vagues et un chemin critique de vingt lots qui finit par `ecs-L8` → `ecs-L10` → `frame-L9` → `frame-L10` ; comptes de dépendants refaits sur les 72 lancements | §2.2, §2.3 |
| 49 | le module réseau pris par défaut dans un nouveau projet, `server` non : tranché (DEC-147, question 13 de `core.md` close) ; sans effet sur l'ordre | `core.md` §3.2, §3.12, §13 |
| 50 | **fermé à la seconde passe** : `core-LT7` est décrite dans `core.md` §14, et `workspace.md` §14 la nomme depuis la seconde passe d'amendement (sept passes, ligne LT7) | `core.md` §14 ; `workspace.md` §14 |
| 51 | deuxième relecture de conformité : une paire a **un** miroir en P1 (`frame.pairing.max_mirrors` retiré) ; l'estampille, `(source, seq)` compris, est copiée sans changement ; joueurs, réglages et chargements entrent au même pas dans les deux mondes ; nouveaux points d'accroche (`TrackGroup` à `frame-L1`, `BoundaryHook` et `SettingsFanout` à `frame-L3`, reprise par groupe à `frame-L6`) ; `frame-L9` attend aussi `core-L7` et crée `examples/p1-simulation/tests/pairing.rs` (§3.3) ; `scene-L7` refuse un chargement dans une paire en marche ; `core-L9` porte cinq bancs (`bench/pool`, DEC-129) | `frame.md` §3.15, §14 ; `commandes.md` §3.16 ; `scene.md` §3.18 ; table du §1 |
| 52 | troisième relecture : la pause d'un groupe arrête ses pistes à un pas commun, `frame.step` avance tout le groupe (`frame-L6`, test `group_pause_stops_at_common_step`) ; la marche liée borne l'avance du miroir à deux lots, d'où la capacité de la `PairQueue` ; `frame.resim.enable` ne change pas le jeu et est refusée dans un groupe ; les marqueurs des options sont lus par leur code, un lot chacun (`commandes-L1`, `ecs-L3`, `ecs-L10`, `frame-L9`) ; DEC-168 (un miroir en P1, jeu entre deux ordinateurs sans serveur externe en P9) et DEC-169 (chargement dans une paire en pause) reportés ; aucune dépendance nouvelle | `frame.md` §3.15, §12, §14 ; `commandes.md` §3.16, §9.4 ; `ecs.md` §3.17.1 ; `scene.md` §3.18 |
| 53 | quatrième relecture : la marche liée se règle en pas, dans les deux sens, par le crochet de la paire (`LotChoice::NotYet`, redemandé à la fin de chaque lot de pas de l'autre piste) : l'autorité ne joue que des pas finis par le miroir, le miroir ne prend jamais plus de 2J pas d'avance, et la paire ne peut pas se bloquer (preuve dans `frame.md` §3.15, test `pair_lockstep_never_deadlocks`) ; ne se photographie et ne se remet que ce qu'une rafale rejoue (les entités `Predicted`) ; aucune dépendance nouvelle | `frame.md` §3.15, §4, §12 ; `ordonnanceur.md` §3.22 ; `ecs.md` §3.17.2 |
| 54 | cinquième relecture : portée du retour choisie à `frame.resim.enable` (`all` par défaut d'une autorité locale, sans marquage ; `marked` pour P9), commutateur basculé dans la fenêtre traité (`ecs-L10`), J de l'autorité et une seule horloge dans une paire (`frame-L9`) ; aucune dépendance nouvelle | `frame.md` §3.15 ; `ecs.md` §3.17.2 |
| 55 | sixième relecture : règle de la portée `all` sur les descripteurs, vérifiée à l'activation et à chaque compilation (`TrackHook::validate_graph`, `frame-L2`/`frame-L3`) ; un écrivain structurel dit ce qu'il touche (`ecs-L6`) ; rembobinage en une commande (`frame.rewind.from_start`) et page `docs/manual/rewind.md` neuve (`frame-L9`) ; horloge du miroir imposée à l'autorité ; banc de la photo dans les deux portées (`ecs-L11`) ; aucune dépendance nouvelle | `frame.md` §3.15 ; `ecs.md` §3.8, §3.17.2 ; `reglages.md` §3.17 |
| 56 | septième relecture : troisième point d'accroche générique à `ecs-L5`, le contrôle des enregistrements au nœud de plan (origine donnée par la voie), branché par `ecs-L10` ; `frame.rewind.from_start` posé au lancement seulement (`script.run {rewindable}` retiré) ; `Placement` et `ParentLink` `predicted` (`ecs-L7`), démonstration rembobinable (`ecs-L8`) ; aucune dépendance nouvelle | `ecs.md` §3.8, §3.17.1, §14 ; `frame.md` §3.15, §9 |
| 57 | huitième relecture : `GlobalPlacement` `predicted` et la propagation prédite (`ecs-L7`), la phase `react` gardée dans le graphe de resimulation, la publication qui suit un retour marquée téléportation, le plancher monté au dernier lot de création (`ecs-L10`, `ecs.rollback_before_load`) ; aucune dépendance nouvelle | `ecs.md` §3.17.2, §14 ; `frame.md` §3.15, §12 |
| 58 | neuvième relecture : l'origine d'un lot de création (`BatchOrigin`, `ecs-L5`), marquée par qui l'applique (`scene-L4` : `Service { owner: "scene" }`) ; seul un lot de service fait monter le plancher (`ecs-L10`) ; systèmes dérivés sans filtre d'entités (`ecs-L6`, la propagation à `ecs-L7`) ; limite pour P6 écrite (`ecs.md` §3.17.2, §13) ; aucune dépendance nouvelle | `ecs.md` §3.8, §3.17, §14 ; `frame.md` §3.15 ; `scene.md` §14 |
| 59 | dixième relecture : un lot `World` se coupe par un compte (`ecs.apply.world_batch_rows_per_step`, réglage `simulation`, jamais d'après la machine), un lot `Service` au budget d'horloge (`ecs-L5`) ; l'origine s'écrit une fois par application ; `ModuleName` au socle (`core-L1`) pour nommer le service ; l'étape (e) du nœud 1 applique des lots `Service` ; aucune dépendance nouvelle | `ecs.md` §3.8, §9 ; `core.md` §4 ; `frame.md` §12 |
| 60 | onzième relecture : seconde borne en octets des lots du jeu et durée surveillée, entrée de journal par lot sous l'option `rollback` (`ecs-L5`) ; éditions et projections vers une paire en marche refusées (`scene-L7`, `scene.pair_running`) ; limite écrite : une partie éditée en direct ne se rembobine pas avant sa dernière édition ; `bench/ecs-structure` mesure des lignes lourdes (`ecs-L9`) ; aucune dépendance nouvelle | `ecs.md` §3.8, §3.17.2, §9 ; `scene.md` §3.18 ; `frame.md` §3.15 |


### 4.5 Ce que les seconde et troisième passes changent au découpage (2026-11-18)

| # | Objet | Où c'est écrit |
|---|-------|----------------|
| 61 | **un lot neuf**, `scene-L10` (fusion à trois voies, DEC-143) : `src/merge/**`, `tests/merge.rs`, fichiers neufs, un seul propriétaire ; `scene-L0` déclare le module `merge` dans `lib.rs` ; `scene-L7` et `commandes-L6` l'attendent | `scene.md` §14 ; table du §1.7 |
| 62 | dépendances nouvelles : `frame-L2` sur `commandes-L1` (`TimeBase`) (sa dépendance aux réponses de `prep-image-par-image` est retirée par DEC-223, point 86) ; `frame-L4` sur `frame-L2` (types de `src/pacing/`, que `frame-L2` possède) ; `commandes-L6` sur `scene-L10` et `reglages-L3` ; `core-L1` sur les réponses de `prep-temps-rationnel` (retirée de même, point 86) ; `core-LT7` sur `scene-L7`, `reglages-L6`, `commandes-L6` (étapes `toml-1-0` et `scene-canonical`) ; aucune boucle | `frame.md` §14, `core.md` §14, `workspace.md` §14 ; table du §1 |
| 63 | coquilles neuves de `frame-L0` : `src/pacing/mod.rs`, `src/clock_source/mod.rs` (à `frame-L2` ensuite), `src/family/mod.rs` (à `frame-L3` ensuite) | `frame.md` §14 |
| 64 | clés de dépendances neuves, aucun autre auteur : `core-L0` (`mimalloc` dernière 3.x, `memmap2`, `bytemuck`, `rmcp = "=3.11.0"`, `uds_windows`, `clap_complete = "=4.6.12"`), `core-L0b` (`rustix`, une clé pour `ordonnanceur.md` et `frame.md`) ; `arc-swap` et `fearless_simd` restent hors du workspace (bancs) | `core.md` §10, §14 ; `ordonnanceur.md` §10 |
| 65 | `AssetId` (T-IO-3) écrit dans `t3dd_base` par `core-L1`, réexporté par `t3dd_ecs::identity` (`ecs-L3`) | `core.md` §3.3 |
| 66 | contenus complétés, sans fichier nouveau hors de ceux ci-dessus : marques « seconde passe » dans les tables du §1, pour les sept designs | table du §1 |
| 67 | bancs préparatoires nouveaux ou étendus, chacun avec sa fiche dans `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/P1-bancs-preparatoires/` (écrites, `5ba746a`) ; `prep-commandes-recherche` et `prep-scene-fusion` en deux temps, la partie sans notre code (après la validation, DEC-223) puis un verdict sur notre code | §1.8 |
| 68 | toujours vingt vagues et un chemin critique de vingt lots ; 73 lancements (74 depuis DEC-223, point 86) | §2.2, §2.3 |
| 69 | la question A10 de `workspace.md` (le lecteur indépendant de TOML 1.0) est close par DEC-189 : `tomllib` de Python, outil de contrôle seulement ; elle ne retient plus `core-LT7` | `workspace.md` §15.17 |
| 70 | relecture de conformité de la seconde passe : `scene-L10` attend aussi `commandes-L1` et `commandes-L2` ; vagues inchangées, sept lots d'une vague plus tard que dans l'ordre d'avant la seconde passe (§2.2) | §1.7, §2.2, §2.3 |
| 71 | propriété des fichiers écrite : `frame-L2` possède `src/pacing/**` et `src/clock_source/**`, `frame-L3` `src/family/**` | §1.5, §5.5 ; `frame.md` §14 |
| 72 | tests déplacés vers le lot qui a ce qu'ils demandent : `timecode_source_is_a_time_base` (`frame-L2` → `L6`), `family_quota_is_recorded_and_replayed` (`frame-L3` → `L6`), `debug_tools_change_nothing` (`frame-L7` → `L9`), `absent_facts_are_reported` et `realtime_audio_refusal_is_visible` (`ordonnanceur-L1` → `L5`, un test sur la valeur reste à L1) ; `blocked_module_says_why` (`core-L6`) et `background_yields_when_hot` (`ordonnanceur-L4`) écrits avec un double des faits, sans `setting.fact.simulate` | §1.1, §1.3, §1.5 ; `core.md`, `ordonnanceur.md`, `frame.md` §12 et §14 |
| 73 | tests nouveaux d'`ecs.md` et de `commandes.md` : `timecode_format_mismatch_refused` (`commandes-L1`), `timecode_field_without_format_refused` (`ecs-L2`), à `ecs-L6`, `substep_writes_seen_by_next_pass`, `substep_structural_changes_apply_in_pass_order` et un test de compilation refusée pour un nom de famille hors grammaire (le nom est un `NameKey` vérifié dès la compilation, message qui cite `base.name_key_invalid`) ; de `frame.md` : `family_substeps_run_n_times`, `family_duplicate_refused` (`frame-L3`) | §1.2, §1.4, §1.5 |
| 74 | étape de CI `xarch-identity` (demande d'`ecs.md`, B5) à `core-LT7` : arm64, x86-64, `wasm32-wasip1` sous `wasmtime` | §1.1 ; `workspace.md` §14, §15.17 |
| 75 | consigne de lancement de `scene-L10` écrite | §5.7 |
| 76 | « Dépend de » alignés sur §1.8 : `core-L0` (B1 de `prep-memoire`), `scene-L1` (`prep-pistes`), `scene-L10` (`prep-scene-fusion`, première partie), `commandes-L9` (verdict de `prep-commandes-recherche`) ; **périmé par DEC-223** (point 86) : `core-L0`, `scene-L1` et `scene-L10` n'attendent plus ces bancs ; seul `commandes-L9` attend `commandes-L10`, pour le verdict | §1, §1.8 |
| 77 | **troisième passe (2026-11-18)** : aucun lot neuf ; contenus et tests ajoutés à `core-L0`, `L1`, `L2`, `L4`, `L6`, `L8`, `LT1`, `LT6`, `ordonnanceur-L1`, `L3`, `L4`, `L5`, `frame-L3`, `L4`, `L6`, `L9` (études de l'audio, de l'interface, des grands mondes, des effets, du code de jeu et de l'éditeur) | §1 ; les §13 de `core.md`, `ordonnanceur.md`, `frame.md` ; `workspace.md` §15.18 |
| 78 | le crochet d'échange du code se teste à `frame-L3` avec un double (`t3dd_module` vient après) ; l'entrée datée d'une cellule à `frame-L9`, qui attend déjà `ecs-L10` ; trois dépendances nouvelles, demandées par l'autre moitié (`commandes-L1` sur `core-L1`, `reglages-L3` sur `commandes-L1`, `ecs-L5` sur `ordonnanceur-L2` ; `scene-L4` attendait déjà `ecs-L5`) ; `commandes-L1` n'attend pas `ordonnanceur-L2` (doublure, puis `background_job_on_real_band` à `commandes-L8`) : vingt vagues, chemin critique de vingt lots, aucun lot ne change de vague (§2.2, §2.3, recalculés) | §2 |
| 79 | banc préparatoire neuf `prep-panne-systeme`, fiche à écrire | §1.8 |
| 80 | remarque de la contre-relecture : `ordonnanceur-L6` attendait les réponses de `prep-ordonnanceur` D (DEC-223, point 86 : il n'attend plus que `ordonnanceur-L5`, la barre de D prenant `forte` et `bevy_tasks` quand D2nd est mesuré) ; `reglages-L1` porte la forme facultative `Option<T>` et ses deux tests | §1.3, §1.6 |
| 81 | export web (DEC-211, DEC-212, DEC-215) : `ThreadProvider` et zéro fil à `ordonnanceur-L2` ; image conduite par l'hôte à `frame-L2` ; budget par classe d'appareil et mémoire qui ne revient pas au système à `core-L3` ; faits d'hôte à `core-L7` ; profil `web-release` à `core-L0` ; étapes `web-target` et `toolchain-isolation` à `core-LT1` ; aucun coût pour un jeu natif | §1 ; `core.md` §3.16 point 8, `ordonnanceur.md` §3.24 point 6, `frame.md` §3.17 point 9, `workspace.md` §15.18 |
| 82 | table de l'autre moitié reprise (tests de `ecs`, `scene`, `commandes`, `reglages`) ; options `cell-key-128` et `full-photo` au manifeste d'`ecs-L3`, étape `ecs-options` à `core-LT7` ; banc `prep-monde-cle`, qui n'est plus avant `ecs-L3` mais après la validation, sans retenir de lot (DEC-223, point 86) | §1, §1.8 ; `workspace.md` §15.18 |
| 83 | relecture de conformité de la troisième passe : lignes T-WEB et T-EDI citées ; mode conduit par l'hôte pour les deux chemins ; plafonds de rechargement par rapport au pas (`frame.reload.max_pause_steps`, `frame.reload.snapshot_max_permille`) ; mesures de `prep-frame-attente` (commit `838186d`) reportées dans `frame.md`, avec `frame.publish.threads` à `frame-L4` et, après la validation, sans retenir de lot (DEC-223), la partie A rejouée en classe `critical` et la partie D au calme ; aucune dépendance nouvelle | `frame.md`, `core.md`, `ordonnanceur.md`, `workspace.md` |
| 84 | mesures de `prep-ordonnanceur` (commit mesuré `51bdf39`, versé en `6312072`, machine de mesure seulement) : sonde de vitesse à `ordonnanceur-L1` (boucle, rapport, second indice), `L2` (sur un worker qui va dormir, porte « en vol », hystérésis, extinction), `L5` (rapport, sujets, réglages) ; `conductor_never_runs_the_probe` à `frame-L2` ; étalonnage après un court sommeil à `ordonnanceur-L6` ; remesures au calme, E2 sur secteur et parties de la seconde passe au §1.8, après la validation, sans retenir de lot (DEC-223) ; aucune dépendance nouvelle | §1.3, §1.5, §1.8 ; `ordonnanceur.md` §3.25 |
| 85 | **contre-relecture des designs (2026-11-19)** : aucun lot neuf, aucune dépendance neuve ; contenus complétés et neuf tests nommés : `ordonnanceur-L1` (coupure en deux groupes, fait `cpu.level_ratio` absent faute de séparation, sonde bloquée sans repli chiffré : `level_ratio_measured_with_probe_loop`, `probe_blocked_when_level_ratio_unmeasured`), `ordonnanceur-L2` (mesure saturée du rapport : `level_calibration_after_spin_calibration_never_together`, `level_remeasure_waits_for_nothing_in_flight`), `ecs-L4` (`World::abandon_step` : `abandoned_step_leaves_step_state`), `ecs-L5` (`trim_nodes`, sans test nouveau nommé), `frame-L2` (`RunEndHook` : `run_end_hook_called_on_worker_before_deposit`, `conductor_end_hook_costs_nothing`), `frame-L3` (pause avant l'étape (f), `abandon_step` sur `Failed` : `paused_run_never_opens_step`, `failed_step_closed_before_world_returns`) ; repli chiffré du rapport retiré | §1 ; `ordonnanceur.md`, `ecs.md`, `frame.md` §14 |
| 86 | **DEC-223 (2026-11-19)** : aucun lot de code n'attend plus un banc. Retirées des colonnes « Dépend de » : `prep-memoire` (`core-L0`, `core-L3`), `prep-temps-rationnel` (`core-L1`), `prep-ordonnanceur` (`ordonnanceur-L1` A et E, `L2` B et C, `L6` D), `prep-monde-cle` (`ecs-L3`), `prep-image-par-image` (`frame-L2`), `prep-pistes` (`scene-L1`), `prep-scene-fusion` (`scene-L10`) ; les résultats déjà reçus (`prep-commandes-*`, `prep-commandes-mcp-liste`, `prep-scene-formats`, `prep-reglages-formats`, `prep-maths`) restent cités comme reçus. **Un lot neuf**, `commandes-L10` (la table de synonymes), 74 lancements. Contenus, réglages et tests nommés ajoutés à `core-L1`, `L3`, `L8`, `commandes-L1`, `L3`, `ordonnanceur-L1`, `L2`, `L5`, `ecs-L3`, `frame-L6` (les fondus en durée : question 5 de `frame.md` tranchée en (a) par DEC-224), `scene-L1`, `scene-L10` ; consignes du §5.1 (`core-L1`, `L3`, `L8`), du §5.2 (`commandes-L1`, `L10`) et du §5.7 (`scene-L1`, `scene-L10`) ; aucune boucle, vagues inchangées | §1, §1.8, §5 ; les §13 de `core.md`, `ordonnanceur.md`, `frame.md`, `ecs.md`, `commandes.md`, `scene.md`, `reglages.md` ; `workspace.md` §15.20 |
| 87 | `core-LT2` n'attend plus « tous les lots de bancs préparatoires de P1 » : seulement les bancs encore ouverts à la validation, `prep-pistes` et `prep-commandes-recherche`, fusionnés le 2026-11-19 ; décision de l'agent qui conduit (DEC-223) ; `core.md` §14 et `workspace.md` §15.5 sont retouchés dans le même sens | §1.1, §3.1, §5.1 ; `workspace.md` §14, §15.5, §15.20 |
| 88 | tâche du second jeu de 50 intentions (`lot/P1-recherche-second-jeu`, l'empreinte d'abord, un agent neuf), hors des 74 lancements ; `commandes-L10` l'attend | §1.8 ; `commandes.md` §13 |
| 89 | **DEC-226 (2026-11-19)** : `core.md` §14 disait qu'une ligne de `tools/crates.tsv` sans crate derrière est admise par les contrôles ; `cargo xtask crate-graph` la refuse (`MissingFromWorkspace`). `core-L0` n'inscrit plus les six crates neuves : `core-L4`, `L5`, `L6`, `L8`, `commandes-L3` et `reglages-L2` inscrivent chacun la ligne de la crate qu'ils créent et régénèrent la carte, dans le même commit ; `core-L0` garde la description de `t3dd_base` et les deux profils ; aucun lot neuf, aucune dépendance neuve, vagues inchangées | §1.1, §1.2, §1.6, §3.1, §5 ; `core.md`, `commandes.md`, `reglages.md` §14 |
| 90 | **`ecs.md` amendement 24 (2026-11-26)** : `ecs-L6` coupé en trois lots qui se suivent, `ecs-L6a` (la base), `ecs-L6b` (les attributs, la porte, les sous-passes, les refus), `ecs-L6c` (le regel) ; dépendances : `frame-L3` et `ecs-L7` attendent `ecs-L6b`, `core-L6` attend `ecs-L6a`, `ecs-L8` attend aussi `ecs-L6c` ; l'emprunt du magasin par nœud et le réglage `ecs.borrow.per_task` disparaissent (`ecs-L8`) ; `frame-L3` prend le point 36 de `frame.md` (amendement 10) ; deux lancements de plus, comptes et vagues du §2.3 à recalculer par le script | §1.4, §1.5, §2.2, §2.3, §3.1, §5.4 |

---

