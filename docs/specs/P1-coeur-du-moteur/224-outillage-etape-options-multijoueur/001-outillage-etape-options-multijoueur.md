# 224 — `core-LT7`

- **Famille** : P1
- **État** : PAS FAIT
- **Ce que c'est** : DEC-136 : étape multiplayer-options : t3dd_command, t3dd_ecs, t3dd_frame construits et tes

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Passe** : `core-LT7`
- **Contenu** : **DEC-136** : étape `multiplayer-options` : `t3dd_command`, `t3dd_ecs`, `t3dd_frame` construits et testés sans option, avec chacune, avec toutes ; `p1-simulation` avec et sans `multiplayer-test` ; décrite depuis la seconde passe dans `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md` §14 ; seconde passe : étapes `toml-1-0` (`tomllib` de Python épinglé, outil de contrôle seulement, DEC-189) et `scene-canonical` (la lecture des fichiers d'or de `scene-L1` par `tomllib` est jouée par `toml-1-0`, hors de `cargo test`) ; étape `xarch-identity` (demande d'`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`, B5 `prep-ecs-xarch`) : le test d'identité joué sur arm64, x86-64 et `wasm32-wasip1` sous `wasmtime`, outil de CI jamais lié ; **troisième passe** : étape `ecs-options` (`cell-key-128`, `full-photo`)
- **Dépend de** : `core-LT6` ; `commandes-L1`, `ecs-L10`, `frame-L9` ; `scene-L7`, `reglages-L6`, `commandes-L6` (seconde passe)

## Rapport

(à écrire à la fusion : relecture complète, conformité, `tools/check.sh`)
