# 087 — `frame-suite-publication`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : la reprise d'une suite rompue par le conducteur (étage ajouté, emplacement sauté ou repris

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `frame-suite-publication` (`002-boucle-d-image/004-point-de-service-et-publication.md` A21.4, 2026-11-29)
- **Contenu** : la reprise d'une suite rompue par le conducteur (étage ajouté, emplacement sauté ou repris, graphe de pas neuf du même monde), portée par le lot, posée par le nœud 1 ; `after` et `through` dans l'emplacement ; une piste endormie réveillée pour un étage neuf ; aucun nombre en dur
- **Fichiers possédés** : `crates/t3dd_frame/src/conductor/cycle.rs`, `src/conductor/lot.rs`, `src/step/boundary.rs`, `src/publish/node.rs`, `src/publish/lanes.rs`, `src/ring/mod.rs`, `tests/suite_*.rs`
- **Dépend de** : `frame-L3b` et `frame-L4` fusionnés
- **Critère de fin** : `a_stage_added_late_receives_the_still_rows`, `a_skipping_stage_gets_what_it_skipped`, `a_taken_back_slot_is_published_again`, `a_new_step_graph_publishes_no_complete_state`, `an_asleep_track_wakes_for_a_new_stage`, `an_ordinary_lot_carries_no_resume`
- **Tests et bancs portés** : ses essais ; un lot ordinaire ne lit qu'un champ vide de plus ; zéro allocation ; zéro refus au contrôle des valeurs en dur ; **pas lancé** : né le 2026-11-29, hors du chemin de la première fenêtre ; **fusionné le 2026-12-09** : `002-boucle-d-image/001-frame-sommaire-et-validation.md` A38 (réécrit par un architecte, validé par le conducteur) ; quatre tours de relecture complète, relecture des retouches de conformité, conformité finale ; `tools/check.sh` passé en entier ; la remise du point 14 (a) portée par `frame-service-par-piste`

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans l'ancien suivi des lots (archive))
