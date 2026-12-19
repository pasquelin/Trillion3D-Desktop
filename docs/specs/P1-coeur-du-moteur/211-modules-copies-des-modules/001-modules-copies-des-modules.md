# 211 — `copies-modules`

- **Famille** : P1
- **État** : PAS FAIT
- **Ce que c'est** : core-L6, core-L6b

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `copies-modules`
- **Contenu** : `core.md` amendement [`024-la-facade-coupee-en-deux-lots-l7a-et-l7b`](../001-socle-du-moteur-et-reglages/amendements/024-la-facade-coupee-en-deux-lots-l7a-et-l7b.md) point 75, `001-socle-du-moteur-et-reglages/200-reglages-decision-022-validation.md` point 4, `004-monde-entites-et-composants` 31.42 : les copies d'un module éteint n'existent pas ; insertion à l'installation, retrait à l'arrêt, version sautée pour une copie absente ; plus `core.md` amendement [`024-la-facade-coupee-en-deux-lots-l7a-et-l7b`](../001-socle-du-moteur-et-reglages/amendements/024-la-facade-coupee-en-deux-lots-l7a-et-l7b.md) point 130 (la copie insérée porte les valeurs du pas suivant)
- **Fichiers possédés** : `crates/t3dd_module/src/host/**` ; exceptions : `crates/t3dd_settings/src/registry/mod.rs`, `crates/t3dd_settings/src/registry/publish.rs`, `crates/t3dd_ecs/src/resource/settings.rs`
- **Dépend de** : `core-L6`, **`core-L6b`**
- **Critère de fin** : `tools/check.sh`
- **Tests et bancs portés** : `an_off_module_has_no_copy`, `a_copy_inserted_at_install_holds_the_last_values`, `a_version_for_an_absent_copy_is_skipped`, `a_settings_copy_is_inserted_and_removed_out_of_a_step` ; avant la porte de P1 ; aucun lot de la fenêtre n'en dépend ; **pas lancé** : né le 2026-11-29 (`core.md` amendement [`024-la-facade-coupee-en-deux-lots-l7a-et-l7b`](../001-socle-du-moteur-et-reglages/amendements/024-la-facade-coupee-en-deux-lots-l7a-et-l7b.md) point 75) ; `a_copy_inserted_at_install_holds_the_next_step_values`

## Rapport

(à écrire à la fusion : relecture complète, conformité, `tools/check.sh`)
