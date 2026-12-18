# 244 — `commandes-L11`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : l'état des commandes globales, demandé par reglages-L4b : état publié figé avec le registr

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `commandes-L11` (`commandes.md` amendement [`024-les-commandes-globales-d-un-module-servies-avec-son-etat`](../007-commandes-et-pilotage/amendements/024-les-commandes-globales-d-un-module-servies-avec-son-etat.md), 2026-11-24)
- **Contenu** : l'état des commandes globales, demandé par `reglages-L4b` : état publié figé avec le registre (`RegistryBuilder::publish`, `published::<T>`), lu par les commandes `immediate`, les plans, les travaux et les poses ; commandes `observe` globales exécutées à S2 avec ce que le lot prête ; essai à blanc d'une commande globale planifié à S2 ; commande globale préparée (`prepared_at_boundary` : à S2 elle répond, part en travail avec un état remis, ou attend sans lot, `Prepared::Later`) ; état remis jusqu'à la pose ; pose jouée même quand le travail échoue ; essai à blanc d'une commande préparée sans écriture ; lecture bornée du stockage (`StorageOp::ReadAtMost`, `read_at_most`, demandée par `reglages.md` amendement 14 point 14) ; réexportation du classement de la recherche (`SearchIndex`)
- **Fichiers possédés** : dans `crates/t3dd_command` : `src/registry.rs`, `src/gate.rs`, `src/boundary.rs`, `src/jobs.rs`, `src/context.rs`, `src/decl.rs`, `src/envelope.rs`, `src/persist.rs`, les lignes de réexportation de `src/lib.rs`, `src/tests/global_service.rs` (neuf) et sa ligne de `src/tests/mod.rs`, `src/derive_refusals.rs` et `tests/derive_commands.rs` (pour l'attribut) ; dans `crates/t3dd_command_macros` : `src/attrs.rs`, `src/set.rs`, la table des attributs de `src/lib.rs` ; **exceptions écrites** à la propriété de `commandes-L1` et `commandes-L2`, fusionnés
- **Dépend de** : `commandes-L1`, `L2`, `L5` (fusionnés ; `commandes-L5`, `c0711fae`, touchait aussi `src/lib.rs`)
- **Critère de fin** : `immediate_reads_published_state`, `second_state_of_a_type_refused`, `global_observe_runs_at_service_with_lent_state`, `global_dry_run_planned_at_service`, `global_order_kept_across_classes`, `prepared_answered_starts_no_job`, `prepared_job_hands_state_to_its_apply`, `prepared_apply_runs_when_its_job_fails`, `prepared_later_waits_without_a_lot_and_keeps_order`, `dry_run_job_writes_no_file`, `read_at_most_stops_past_the_limit` ; l'attribut accepté et refusé (compilations) ; avec et sans chaque option
- **Tests et bancs portés** : `src/tests/global_service.rs`, tests de la macro

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans `docs/specs/000-suivi/ETAT*`)
