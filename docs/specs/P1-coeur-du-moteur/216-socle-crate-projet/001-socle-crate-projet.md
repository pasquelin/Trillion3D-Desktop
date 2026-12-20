# 216 — `core-L8`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : crate t3dd_project (logique des project.) ; marque de construction avec l'état des options

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `core-L8`
- **Contenu** : crate `t3dd_project` (logique des `project.*`) ; marque de construction avec l'état des options `rollback`, `paired-tracks`, `replication` (DEC-136) ; **seconde passe** : `project.vcs.generate`, `project.vcs.status`, la préparation git de `project.create` (DEC-145), la ligne de l'allocateur par cible (DEC-153), dont, DEC-223, la valeur `mimalloc_v2` (refusée par la génération si l'option `mimalloc-v2` de `t3dd_alloc` n'est pas allumée, `core.md` amendement [`013-ce-que-core-l8-le-projet-a-precise`](../001-socle-du-moteur-et-reglages/amendements/013-ce-que-core-l8-le-projet-a-precise.md), point 23), manifeste rangé ; `.gitignore` avec `.t3dd/`, `.gitattributes` avec `merge=t3dd` pour `*.scene.toml`, `*.scene/**/*.toml`, `settings/**/*.toml` et `eol=lf` ; **troisième passe** : la liste générée calcule l'empreinte de chargement de chaque module ; **DEC-226** : sa ligne de `tools/crates.tsv` et la carte régénérée, dans le commit qui crée la crate
- **Fichiers possédés** : `crates/t3dd_project/**` ; la ligne `t3dd_project` de `tools/crates.tsv` ; `docs/regles/16-decoupage-en-crates.md` (régénéré)
- **Dépend de** : `core-L0`, `L1`, `L4` (pas l'outil `t3dd`)
- **Critère de fin** : jeu d'essai avec et sans un module, trois sorties ; gestes de la fenêtre des modules ; `build_mark_reports_multiplayer_options` (sur le jeu d'essai, l'exemple n'existant pas encore) ; `project_create_prepares_git`, `vcs_generate_is_idempotent`, `vcs_prepare_off_writes_nothing`, `lfs_missing_is_reported`, `module_manifest_lines_sorted`, `allocator_line_follows_target`
- **Tests et bancs portés** : tests de la crate

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans `docs/specs/000-suivi/ETAT*`)
