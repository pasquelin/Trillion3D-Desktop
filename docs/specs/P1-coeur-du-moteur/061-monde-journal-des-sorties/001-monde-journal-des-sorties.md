# 061 — `ecs-journal-sorties`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : la seconde suite du journal (les sorties), la version de la dernière sortie, removals_sinc

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `ecs-journal-sorties` (`004-monde-entites-et-composants` 31.45, 2026-11-30)
- **Contenu** : la seconde suite du journal (les sorties), la version de la dernière sortie, `removals_since` ; aucun nombre en dur
- **Fichiers possédés** : `crates/t3dd_ecs/src/change/log.rs`, `src/change/step.rs`, `tests/journal_sorties_*.rs`, une ligne du manuel
- **Dépend de** : aucun lot en vol connu (à vérifier au lancement)
- **Critère de fin** : `removals_since_skips_births`, `removals_since_reads_one_word_without_removal`, `removals_since_reports_a_gap`, `removals_allocate_nothing_once_warm`
- **Tests et bancs portés** : ses essais ; zéro allocation en régime ; une création n'écrit rien de plus ; **fusionné le 2026-12-09 (`d9bc4a12c`)** : les essais réunis dans `tests/journal_sorties_world.rs` ; fichiers touchés hors de la ligne, couverts par `004-monde-entites-et-composants` : `src/entity/world.rs`, `src/test_support.rs`, `src/stage/tests.rs`, `tests/l3_world/storage.rs`, `tests/l4_world/step.rs` ; trois tours de relecture complète, conformité, `tools/check.sh` passé en entier ; `frame-disparitions` peut partir

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans l'ancien suivi des lots (archive))
