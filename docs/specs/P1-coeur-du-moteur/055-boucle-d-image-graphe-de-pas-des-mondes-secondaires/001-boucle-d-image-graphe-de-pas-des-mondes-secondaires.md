# 055 — `mondes-graphe-de-pas`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : le graphe de pas d'un monde non principal suit ses attentes step_graph : aujourd'hui seul 

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `mondes-graphe-de-pas` (créé par le conducteur le 2026-12-10, conformité de `reglages-graphe-de-pas` ; `004-monde-entites-et-composants` 55.3, `004-monde-entites-et-composants` 27.2)
- **Contenu** : **le graphe de pas d'un monde non principal suit ses attentes `step_graph`** : aujourd'hui seul le monde principal est rebâti ; une attente `step_graph` d'un monde non principal (`ecs.authority.*` par piste) reste sans effet, et une valeur commune (`ecs.spatial.depth_passes`) dite « en vigueur » par le `Reloaded` du monde principal laisse l'ancien nombre de passes dans un monde non principal déjà compilé (REG-14, jamais sans effet en silence) ; l'hôte rebâtit le graphe de pas de chaque monde qui en tient un, et `Reloaded` n'est dit qu'une fois tous les graphes en vigueur ; amendements de `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` et d'`004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` à son départ
- **Fichiers possédés** : à fixer à son départ par amendement (`crates/t3dd_module/src/host/**`, `crates/t3dd_engine/src/run/source.rs`, ses essais)
- **Dépend de** : `reglages-graphe-de-pas` fusionné ; après les branches des doublons qui touchent `serve.rs` et `source.rs`
- **Critère de fin** : ses tests ; `tools/check.sh`
- **Tests et bancs portés** : une attente `step_graph` d'un monde non principal recompile son graphe ; une valeur commune n'est dite en vigueur qu'une fois tous les mondes recompilés ; **fusionné le 2026-12-10 (`455ffe9ef`)**

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans l'ancien suivi des lots (archive))
