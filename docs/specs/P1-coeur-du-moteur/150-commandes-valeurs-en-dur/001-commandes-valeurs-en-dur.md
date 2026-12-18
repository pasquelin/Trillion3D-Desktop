# 150 — `levee-command`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : t3dd_command, t3dd_command_macros : 78 défauts et bornes en Setting default et Setting bou

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `levee-command`
- **Contenu** : `t3dd_command`, `t3dd_command_macros` : 78 défauts et bornes en `Setting default` et `Setting bound` (P-1, `commandes.md` amendement [`031-l-audit-tout-est-reglable-du-groupe-des-commandes`](../007-commandes-et-pilotage/amendements/031-l-audit-tout-est-reglable-du-groupe-des-commandes.md) point 1) ; les bornes de `command.play.*` (M4, point 2) ; 4 réglages neufs (M10, M1 : points 3 et 7) ; E1 `command.busy_retry_permille` lu (point 4) ; E2 `job.paused`, `job.resumed` (point 5) ; E4 l'export des commandes globales (point 6) ; M5 à M8, M11 (points 8 à 11) ; les bornes des arguments en constantes nommées (point 12, l'ancien point 31.6 de `commandes-L10b`) ; 53 constantes (point 13). Taille estimée : 1 000 lignes. Aucun nombre en dur ; `dev.hardcoded.check` sur ses fichiers avant de rendre la main ; **point 38** (conformité finale) : `session.calls_capacity = 0` ne garde aucun relevé, « au moins un poids non nul » jugé, les constructeurs qui reçoivent un réglage
- **Fichiers possédés** : `crates/t3dd_command/**` sauf `data/search_synonyms.tsv`, `crates/t3dd_command_macros/**` ; exceptions : `crates/t3dd_settings/tests/commands_calls/host.rs` (la signature de `create_locked`, la forme des appels, le pas passé à S2 : points 24 et 30) et `crates/t3dd_ecs/tests/l5_world/resources.rs` (la seule forme des appels, point 38) ; point 39 : `host.rs` encore (le relevé global en option), `crates/t3dd_settings/tests/commands_calls/surface.rs` (la taille de l'historique lue de sa borne)
- **Dépend de** : `levee-base`
- **Critère de fin** : idem
- **Tests et bancs portés** : `busy_delay_follows_its_setting`, `job_pause_resume_keeps_progress`, `exported_session_with_global_calls_replays_alike`, `sequence_dated_command_applied_at_its_step` ; le test de `tests/catalog.rs` renommé `pair_queue_input_full_and_slot`

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans `docs/specs/000-suivi/ETAT*`)
