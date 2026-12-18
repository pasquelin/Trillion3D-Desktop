# reglages — 14. Découpage en lots
Index : [reglages.md](163-reglages-sommaire-et-validation.md)

## 14. Découpage en lots

Les noms de lots des autres designs sont ceux de `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/003-lots.md` §1. La ligne de
`t3dd_settings_macros` dans `tools/crates.tsv` est écrite par **L2**, qui crée la crate, et
la carte `docs/regles/crates.md` est régénérée par `tools/gen-carte-crates.sh` (par
`dev.crate_map.generate` une fois le script retiré par `core-LT4`), dans le même commit que la
crate (amendement DEC-226 : `cargo xtask crate-graph` refuse une ligne sans crate derrière ;
ces deux fichiers ont plusieurs écrivains, une ligne chacun, `core.md` §14) ; aucun squelette
n'est régénéré : la crate naît entière dans L2, manifeste compris. La ligne, colonnes séparées
par des tabulations :

```
t3dd_settings_macros	P1	1	docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md	macro	Derive macros for t3dd_settings.
``` **Aucun lot de ce design n'écrit
`[workspace.dependencies]`** : les clés de ce design (`toml_edit`, `zmij`, la même que celle de
`scene.md`, et, s'il les faut, `syn`, `quote`, `proc-macro2`) sont écrites une seule fois par la passe `core-L0b` de `core.md`,
après les sept validations, qui recopie les versions et options du §10 ; tout lot qui en
emploie une attend `core-L0b`. `Cargo.lock` se raccorde à la fusion (DEC-082). L1 crée l'arbre des modules de la crate, avec `src/file/mod.rs` et
`src/commands/mod.rs` vides ; une fois L1 fusionné, ces deux dossiers passent à L3 et à L4,
qui seuls y écrivent, avec leurs tests (`tests/files_*` à L3, `tests/commands_*` à L4). Le
manifeste de la crate n'a qu'un propriétaire, L1 : il y déclare d'emblée toutes les
dépendances du design, si bien que ni L3 ni L4 n'ont à le toucher ; s'il en manque une, elle
s'ajoute par un correctif de L1, jamais par L3 ou L4. Seule exception : la ligne
`t3dd_settings_macros` (crate neuve, née à L2) et sa réexportation dans `lib.rs`, ajoutées par
L2 (tableau ci-dessous). Le manifeste de `t3dd_settings_macros` est à L2. **Renvoi du 2026-12-01** (écrit par l'architecte, validé par DEC-233 après sa conformité) : la marque `admin` et ce qu'elle demande se codent au lot `reglages-ecriture-admin`, en deux temps (amendement 24 point 10). **Renvoi du 2026-12-03** (amendement 26, validé par DEC-233) : la source Global se code au lot `reglages-source-global` (amendement 26 point 13).

| Lot | Contenu | Fichiers possédés | Dépend de | Critère de fin |
|-----|---------|-------------------|-----------|----------------|
| L1 | `t3dd_settings` : déclarations, valeurs, sources (dont l'adresse `nom@piste`), profils et sélecteurs, faits, défauts dérivés et leur recalcul, limites, résolution globale et par piste, provenance, validation, réponses d'écriture, versions et tampons par piste, `SettingsPublisher`, gel ; table des machines synthétiques ; DEC-136 : valeurs imposées par piste (`impose`, `release_imposed`), empreinte des réglages `simulation` | `crates/t3dd_settings/**` sauf `src/file/**`, `src/commands/**`, `tests/files_*` et `tests/commands_*` ; **le manifeste `crates/t3dd_settings/Cargo.toml`**, où L1 déclare toutes les dépendances de la crate, celles dont L3 et L4 se servent comprises : `toml_edit` (par `workspace = true`, **optionnelle**, tirée par l'option `author-files`, que L1 déclare et met dans les options par défaut, avec le réglage de build `setting.author_files` qui la décrit ; §3.11, §3.13), `zmij` (par `workspace = true`), `t3dd_base` (dont, depuis la passe de cohérence, `KnownModule`, `HostKind` et `HostProfile` que prend `SettingsBuilder::new` : ni `t3dd_module` ni `t3dd_engine`, qui dépendent de cette crate), `t3dd_collections`, `t3dd_journal`, `t3dd_reflect`, `t3dd_command` (les crates du squelette existent depuis P0, une dépendance vers une crate pas encore écrite compile donc, **sauf les six crates neuves de P1, attendues par leur lot** : ici `t3dd_collections` par `core-L4` et `t3dd_journal` par `core-L5`). Il ne nomme **pas** `t3dd_settings_macros`, qui naît à L2 : c'est L2 qui ajoute cette seule ligne au manifeste, avec la réexportation des dérivations dans `src/lib.rs` (une ligne), exception écrite à « L1 seul propriétaire du manifeste et de `lib.rs` » (même design, lots successifs, jamais en même temps) ; ainsi une crate qui déclare des réglages ne nomme que `t3dd_settings` | les six autres designs validés ; `core-L1`, `core-L4`, `core-L5` (`t3dd_journal`) ; `ecs-L1` ; `core-L0b` (clés `toml_edit`, `zmij`) | tests de résolution, de provenance, de profils et de limites ; `same_inputs_same_result` ; `resolves_on_synthetic_machines` ; `settings_task_allocates_nothing_in_steady_state` avec des pistes factices ; `mirror_track_simulation_settings_imposed` |
| L2 | `t3dd_settings_macros` : `Settings`, `SettingChoice`, réglages à clé, défauts dérivés, `machine`, `scope`, `simulation` (qui exige `scope = track`, DEC-136), diagnostics | `crates/t3dd_settings_macros/**`, manifeste compris ; et, par exception écrite (ligne L1), la seule ligne `t3dd_settings_macros` du manifeste de `t3dd_settings` et la ligne de réexportation de `crates/t3dd_settings/src/lib.rs` ; **DEC-226** : dans `tools/crates.tsv`, la seule ligne `t3dd_settings_macros` (texte ci-dessus), et `docs/regles/crates.md` (régénéré), dans le commit qui crée la crate | L1 (interface publiée, DEC-082) ; `ecs-L2` (`t3dd_reflect_macros`) ; `core-L0` ; `core-L0b` (clés `syn`, `quote`, `proc-macro2`) | tests de compilation réussie et refusée (dont un défaut fixe sans `machine = none`, une source scène sans `scope = track`, un type à mutabilité intérieure) ; `default_exists_once` |
| L3 | fichiers : syntaxe par `toml_edit` (fichiers de l'auteur, derrière l'option `author-files`) et par notre lecteur JSON (fichier du joueur), sens par le lecteur de valeurs de la réflexion, écriture (notre écrivain JSON, flottants par `zmij`), édition qui garde la forme, fichier utilisateur, migration, ligne de commande (`--set`, `nom@piste`, `--fact`, `--settings-file` d'après l'extension), table du jeu livré (forme d'échange) | `crates/t3dd_settings/src/file/**`, `crates/t3dd_settings/tests/files_*` | L1 ; `ecs-L1` (lecteur de valeurs de `t3dd_reflect`) ; le banc préparatoire `prep-reglages-formats` est mesuré et ses règles appliquées (§12) ; réponses aux questions 7 et 8 : DEC-127 (§13) ; `commandes-L1` (troisième passe : le trait `StorageBackend`) | `parse_never_panics` (TOML et JSON), `reader_error_has_line_and_column`, `edit_keeps_comments_and_order`, `unknown_name_in_file_reported_with_line`, `user_file_migration_reports_kept_renamed_dropped`, `player_file_error_has_line_and_column`, `player_file_duplicate_key_refused`, `player_file_keeps_unapplied_entries`, `player_file_depth_within_schema`, `player_file_unknown_extension_refused`, `shipped_build_links_no_toml` |
| L4 | commandes `setting.*` (`scope = global`), `setting.machine.check`, `setting.get_fingerprint` et le code `setting.imposed_by_authority` (DEC-136), sujets, codes, schéma, test `settings_coverage`, marqué `#[ignore = "run by the settings-coverage step"]` (l'étape `settings-coverage` de `tools/check.sh` le lance par `dev.settings_coverage.check` ; il ne tourne pas une seconde fois avec l'étape `test`, `workspace.md` §15.16, D1), page de manuel générée `docs/help/en/settings/settings.md` | `crates/t3dd_settings/src/commands/**`, `crates/t3dd_settings/tests/commands_*`, `docs/help/en/settings/settings.md` | L1, L2 ; `commandes-L1`, `commandes-L2` (avec la phase « service ») | C-9 sur les déclarations présentes (celles de `t3dd_settings` et des crates déjà fusionnées ; C-9 sur `p1-simulation` est à L6) ; `schema_matches_validation` ; `system_cannot_send_setting_command`, `untyped_setting_command_from_system_refused` |
| L5 | **pas un lot de ce design : une demande au lot d'outillage LT de `core.md`** (`ee9006c` §14), seul propriétaire de `xtask/**` et de `tools/check.sh`, qui l'a inscrite : `dev.hardcoded.check` (contrôle des valeurs en dur, §3.15, déclarée avec la macro des commandes), et les étapes `hardcoded` et `settings-coverage` de `tools/check.sh` | aucun fichier : ce design n'écrit ni dans `xtask/**` ni dans `tools/check.sh` ; il fournit la spécification du contrôle (§3.15) et les échantillons positifs et négatifs à tester | L4 (pour `settings-coverage`) ; amendement validé de `workspace.md` | ceux que LT tient pour cette demande : l'étape `hardcoded` **bloquante** (DEC-108, question 5), dès son entrée (choix de l'architecte, conforme à l'option (a), confirmé par DEC-224, question 9 (a)) : un littéral refusé fait échouer `tools/check.sh` et la CI ; taux de fausses alertes publié sur le code de P1 ; échantillons positifs et négatifs testés ; les deux étapes présentes dans `tools/check.sh --help` et dans la CI |
| L6 | intégration sur l'exemple : les réglages de projet de `p1-simulation`, dont ceux que `frame-L7` demande (`frame.output.rate_hz` à 120, et les autres réglages du projet que nomme `frame.md`) ; le test d'intégration de bout en bout ; C-9 sur `p1-simulation`. Le branchement du registre dans la façade, le module et la frame n'est **pas** à ce lot : il est demandé aux lots qui possèdent ces fichiers (ci-dessous) | `examples/p1-simulation/settings/project.toml` (créé vide par `core-L7`, propriétaire de l'exemple, puis à ce lot seul) ; `examples/p1-simulation/settings/platforms/*.toml`, `examples/p1-simulation/scripts/reglages-demo.jsonl` (le script de démonstration, §12) et `examples/p1-simulation/tests/settings_integration.rs`, créés par ce lot, aucun autre lot n'y écrit ; aucun fichier de `t3dd_engine`, `t3dd_module` ni `t3dd_frame` | L1 à L4 ; `ecs-L8`, `core-L7`, `frame-L7` | C-9 sur `p1-simulation` ; dans `settings_integration.rs` : `declared_default_is_running_value`, `tracks_apply_version_concurrently`, `version_applied_at_recorded_tick_on_replay`, `render_slot_keeps_its_settings`, `no_work_when_nothing_changes` |
| L7 | banc `bench/reglages` (fiche, commande, résultats), par un agent de mesures ; dont le scénario « fichier du joueur » (poids de notre lecteur et de notre écrivain JSON dans un jeu livré, par rapport à `serde_json` seul, et leur vitesse sur 200 clés) | `bench/reglages/**` | L6 | budgets de §6 et §12 mesurés et publiés |

**Ce que la seconde passe ajoute à chaque lot** (aucun lot nouveau, aucun fichier partagé) :

| Lot | Contenu ajouté | Tests et bancs ajoutés au critère de fin ; dépendances nouvelles |
|-----|----------------|------------------------------------------------------------------|
| L1 | types `Rate` et `ColorSpace` ; forme facultative `Option<T>` (texte `{}` et `null`, schéma `anyOf`) ; portée `output` et ses adresses ; périphériques audio synthétiques dans la table des machines | `rate_setting_round_trips_exactly`, `color_space_setting_lists_its_values`, `optional_setting_round_trips_empty`, `optional_setting_empty_is_not_absent`, `output_scope_resolves_per_output`, `output_born_gets_resolution`, `output_common_entry_applies_to_every_stage`, `unknown_output_address_refused` ; `core-L1` déjà dépendance (types de `core.md`) |
| L2 | attribut `only_in` ; refus d'un réglage `debug.*` déclaré `simulation` | `development_settings_absent_from_production` (partie macro), `debug_setting_cannot_be_simulation` |
| L3 | partagé ou local, fichier utilisateur de développement par projet ; `file::merge3` et la table `[[merge_conflict]]` ; directive `#:schema` et écriture en TOML 1.0 | `dev_user_file_is_per_project_and_outside`, `settings_merge3_disjoint_keys_clean`, `settings_merge3_same_key_listed`, `settings_merge3_keeps_comments`, `author_file_written_is_toml_1_0` |
| L4 | `setting.file.merge`, `setting.schema.generate` ; réglages `setting.schema_directive`, `setting.dev_user_dir` ; marques `untrusted` | `schema_file_validates_all_shipped_files`, `export_marks_file_texts_untrusted`, `development_settings_absent_from_production` ; parité, couverture |
| L6 | les fichiers de réglages de `p1-simulation` portent la directive `#:schema` | `schema_file_validates_all_shipped_files` sur l'exemple |
| L7 | rien de plus dans `bench/reglages` | — |

**Ce que la troisième passe ajoute à chaque lot** (aucun lot nouveau, aucun fichier partagé) :

| Lot | Contenu ajouté | Tests ajoutés au critère de fin |
|-----|----------------|---------------------------------|
| L1 | portée `user` : profils, adresses `nom@user:<profil>`, fichier par profil, valeurs de départ écrites depuis les faits `platform.a11y.*` ; faits d'accessibilité, `host.caller_may_wait`, `memory.returns_to_system`, `device.class`, `memory.copy_saturation_threads` (présent et absent), `cpu.throttled` (vrai et faux) et `clock.resolution_ns` (une valeur fine et une valeur grossière, celle d'un navigateur) dans la table des machines synthétiques ; règle des faits dérivés et refus d'un cycle ; codes `not_per_user`, `unknown_user` | `user_scope_resolves_per_profile`, `user_profile_starts_from_platform_facts`, `unknown_user_address_refused`, `derived_fact_cycle_refused` |
| L2 | refus des sources `project`, `platform`, `scene` pour la famille `editor.*` ; refus de `scope = user` avec la source `scene` | `editor_settings_refuse_project_source` (compilation refusée) |
| L3 | fichiers de profil `users/<profil>.json` dans le dossier de l'utilisateur ; lecture et écriture de tous les fichiers par `StorageBackend` (DEC-215, T-WEB-5, les deux chemins) | `user_profile_file_round_trips`, `settings_round_trip_on_memory_storage` ; **dépend en plus de `commandes-L1`** pour le trait `StorageBackend` |
| L4 | commandes `setting.user.create`, `setting.user.list`, `setting.user.remove` ; réglage `setting.user.follow_platform` | parité, couverture ; `user_profile_follows_platform_when_asked` |

Banc préparatoire neuf : `prep-reglages-lecture` (T-REG-5), écrit, mesuré après la validation
(DEC-223) ; aucun lot ne l'attend : L1 code la copie publiée, le défaut du point R-M1 du §13. Demandes aux lots des
autres designs : `core-L7` lit le fait `os.user_config_dir` (déjà) et range `.t3dd/` dans le
`.gitignore` de `project.create` (`core.md`, DEC-145) ; `commandes-L6` appelle `file::merge3` depuis
le pilote `t3dd merge-driver`.

L2 peut démarrer pendant la relecture de L1 (DEC-082) ; L3 et L4 en parallèle après L1 et
L2. Les réglages des autres designs se déclarent dans leurs propres lots, avec ce
mécanisme, une fois L1 et L2 fusionnés.

**Ce que ce design demande aux lots qui possèdent la façade, le module et la frame** (le
branchement du registre ; ce n'était pas à L6, qui ne possède aucun de leurs fichiers). Chacun
l'écrit dans son propre code, avec l'interface publiée de `t3dd_settings` (L1) :

| Lot | Ce qui lui est demandé | Où ce design le décrit |
|-----|------------------------|------------------------|
| `core-L7` (façade, `t3dd_engine`) | lecture des faits du socle et de la topologie, dont les quatre dossiers de l'utilisateur ; ligne de commande (`--set`, `--settings-file`, `--fact`) ; ensembles `EngineCoreSettings` et `CommandCoreSettings`, valeurs passées à la construction (`CommandSettingsValues` pour `t3dd_command`), puis `Registry::apply_settings` depuis `settings_changed` ; lecture des fichiers et gel avant les services du socle ; registre passé au conducteur ; profil de lancement | §3.3, §3.6, §3.11, §3.12, §13 (attendu de `core.md`, points 1, 2, 4, 6, 7) |
| `core-L6` (`t3dd_module`) | `settings_changed` des modules au nœud S3, seulement pour les ensembles changés, et au `start` avec tous les champs marqués ; copies publiées insérées au `start` d'un module et retirées à son `stop` ; annuaire des modules pour `command.module_absent` | §3.10, §13 (attendu de `core.md`, points 3, 5, 9) |
| `frame-L1` (temps et pistes) | entrée « version v » dans la file datée de chaque piste, datée au premier pas non commencé, forcée au pas relevé au rejeu ; les calculs purs des défauts `auto` (la déclaration de `frame.sim.rate_hz` en `reload(resource("track_clock"))` et des enveloppes `auto` revient à `frame-L6`, `frame.md` amendement 4 point 7) | §3.10, §13 (attendu de `frame.md`, points 1, 4) |
| `frame-L3` (graphe du pas et service) | nœud S1 « registre des réglages » (la tâche de réglages) et nœud S3 du lot de service ; `track_born(track, scene)` et `track_removed(track)` au nœud S2, copies publiées insérées avant le pas 0 ; application de la version à l'étape 1c de la frontière | §3.9, §3.10, §13 (attendu de `frame.md`, points 1, 2, 6) |
| `frame-L4` (publication) | copie, à l'extraction, des ensembles lus par la préparation du rendu dont la marque de version a avancé | §3.9, §13 (attendu de `frame.md`, point 3) |
| `frame-L6` (commandes et réglages de la frame) | pas de commande `frame.set_fixed_step` qui doublerait `setting.set` | §13 (attendu de `frame.md`, point 5) |

Ce qui est demandé à `frame-L7` en retour : rien d'écrit dans `settings/project.toml` ; son test
de rejeu passe ses valeurs par la source session, et L6 les écrit au projet.

