# 220 — `core-LT2`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : bench-runner (bench/shared) membre du workspace, listes de variables uniques, dev.build_ti

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Passe** : `core-LT2`
- **Contenu** : `bench-runner` (`bench/shared`) membre du workspace, listes de variables uniques, `dev.build_time.run_series` (fin de `measure.sh`), étape `bench` en Rust ; seconde passe : séries de T-BUILD-4 (`--timings`, `wild` documenté) ; **passe de cohérence** : la charge permise de `bench-runner` devient la règle dérivée de `dev.bench.load_limit_percent` (niveaux de cœurs lus sur la machine, 400 % n'est que l'exemple du M2 Max ; `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/005-workspace-lot-outillage-p1.md` §15.12, §15.19), écrite une fois et lue aussi par `dev.build_time.run_series`, test `load_limit_rule_on_synthetic_machines`
- **Dépend de** : `core-LT1` ; `serde_json` (par `core-L0`) ; **la fusion des seuls bancs préparatoires encore en cours à la validation, `prep-pistes` et `prep-commandes-recherche`**, fusionnés le 2026-11-19 (décision de l'agent qui conduit, DEC-223 ; `008-modules-et-compilation/001-workspace-sommaire-et-validation.md` §14, §15.5)

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans l'ancien suivi des lots (archive))
