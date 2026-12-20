# 086 — `frame-vidage`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : les nœuds de vidage au graphe de service : le graphe de service se lie au monde à S6 (à S2

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `frame-vidage` (`002-boucle-d-image/004-point-de-service-et-publication.md` A13.98 (d), 2026-11-28 ; le point 70 (b) de l'`002-boucle-d-image/001-frame-sommaire-et-validation.md` A12, sorti de `frame-L3b`)
- **Contenu** : **les nœuds de vidage au graphe de service** : le graphe de service se lie au monde à S6 (à S2 pour une piste qui naît) et porte les nœuds parallèles par magasin de `trim_nodes` ; ces nœuds portent un drapeau de présence que le conducteur allume, avec le drapeau « vidage demandé » du monde, seulement pour un lot qui vide (`002-boucle-d-image/004-point-de-service-et-publication.md` A37.1, qui remplace le nœud exclusif d'avant S5) ; changer de mode d'autorité reste possible graphe de service lié ; aucun nombre en dur ; sans vidage demandé, aucun nœud ne parcourt rien ; **`004-monde-entites-et-composants` 31.31 (c)** : la demande de vidage baissée sur tous les chemins, un lot qui échoue compris ; **`002-boucle-d-image/004-point-de-service-et-publication.md` A21.5** (2026-11-29) : les emplacements libres de la piste passent au lot de service qui vide (portée des tampons, mémoire qui revient au système), S5 leur rend la capacité au-dessus de leur besoin, `frame.pipeline.trim_keep_permille` déclaré ; aucune mémoire rendue chez le conducteur
- **Fichiers possédés** : `crates/t3dd_frame/src/service/**`, `tests/trim_at_service.rs` (nommé `tests/vidage_*.rs` avant le tour 1 de la relecture complète, `002-boucle-d-image/001-frame-sommaire-et-validation.md` A37) ; exceptions (`002-boucle-d-image/004-point-de-service-et-publication.md` A21.5) : `src/conductor/cycle.rs` (le passage des emplacements), `src/ring/mod.rs` (la seconde liste), `src/publish/lanes.rs` (`release_capacity_keeping`), l'ensemble des réglages de l'anneau dans `src/settings/`
- **Dépend de** : `frame-L3b` et `ecs-entretien` fusionnés ; `frame-L4` (amendement 21 point 5) ; après le quatrième temps d'`entrees-L1` s'il est en cours (`src/service/nodes.rs`, `src/service/tests.rs`, exceptions de `core.md` amendement [`024-la-facade-coupee-en-deux-lots-l7a-et-l7b`](../001-socle-du-moteur-et-reglages/amendements/024-la-facade-coupee-en-deux-lots-l7a-et-l7b.md) point 287)
- **Critère de fin** : ses tests ; un lot de service sans vidage n'alloue rien et ne parcourt aucun archétype ; zéro refus au contrôle des valeurs en dur ; `free_slots_are_trimmed_on_a_worker`, `a_trim_keeps_the_last_need`, `no_slot_moves_without_the_trim_request`, `no_slot_moves_where_memory_never_returns`
- **Tests et bancs portés** : `trim_nodes_plan_nothing_without_trim`, `an_authority_switch_passes_with_the_service_graph_bound`

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans `docs/specs/000-suivi/ETAT*`)
