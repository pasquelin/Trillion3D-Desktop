# 107 — `reglages-L6`

- **Famille** : P1
- **État** : PAS FAIT
- **Ce que c'est** : intégration sur l'exemple : réglages du projet (dont ceux de frame-L7), test de bout en bo

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/041-lots-reglages-md-14.md`

- **Id** : `reglages-L6`
- **Contenu** : intégration sur l'exemple : réglages du projet (dont ceux de `frame-L7`), test de bout en bout, C-9 sur `p1-simulation` ; seconde passe : ligne `#:schema` sur les fichiers de l'exemple
- **Fichiers possédés** : `examples/p1-simulation/settings/**` (`project.toml` est une coquille de `core-L7b`, puis à ce lot seul), `settings/platforms/*.toml`, `scripts/reglages-demo.jsonl` et `tests/settings_integration.rs`, tous trois neufs, créés par ce lot, aucun autre lot n'y écrit ; aucun fichier de `t3dd_engine`, `t3dd_module`, `t3dd_frame`
- **Dépend de** : `reglages-L1` à `L3`, `L4a`, `L4b` ; `ecs-L8`, `core-L7b`, `frame-L7`
- **Critère de fin** : C-9 sur `p1-simulation` ; cinq tests d'intégration
- **Tests et bancs portés** : `tests/settings_integration.rs`

## Rapport

(à écrire à la fusion : relecture complète, conformité, `tools/check.sh`)
