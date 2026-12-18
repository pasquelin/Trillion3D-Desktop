# 192 — `profilage-traces`

- **Famille** : P1
- **État** : PAS FAIT
- **Ce que c'est** : l'enregistreur de traces de t3dd_profiling et les dix commandes profiling.trace., leurs ré

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `profilage-traces`
- **Contenu** : l'enregistreur de traces de `t3dd_profiling` et les dix commandes `profiling.trace.*`, leurs réglages, le banc du repos
- **Fichiers possédés** : `workspace.md` amendement [`029-commandes-de-trace-du-profileur-et-mesures-demandees`](../008-modules-et-compilation/amendements/029-commandes-de-trace-du-profileur-et-mesures-demandees.md) points 10 et 13 (`crates/t3dd_profiling/src/recorder.rs` neuf, `src/cpu.rs`, `src/lib.rs`, les puits, `tests/recorder.rs`, `tests/zero_cost.rs` ; `crates/t3dd_engine/src/profiling_trace.rs` neuf et une ligne de `src/lib.rs` ; `docs/help/en/tools/profiling.md` ; `bench/profilage-repos/**`)
- **Dépend de** : `core-L7a`, `commandes-L1`, `commandes-destruction-annulable` fusionnés ; la ligne de `lib.rs` après `core-L7b`
- **Critère de fin** : `tools/check.sh` (dont `profiling-full`) ; le bout en bout de l'amendement 30 ; le banc publié
- **Tests et bancs portés** : amendement 30 point 10 ; `bench/profilage-repos`

## Rapport

(à écrire à la fusion : relecture complète, conformité, `tools/check.sh`)
