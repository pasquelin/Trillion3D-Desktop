# 088 — `frame-disparitions`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : tout le point 2 de `002-boucle-d-image/001-frame-sommaire-et-validation.md` A21 tel que les points 13 et 14 le précisent : les disparit

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `frame-disparitions` (`002-boucle-d-image` A21.23, 2026-11-30)
- **Contenu** : tout le point 2 de `002-boucle-d-image/001-frame-sommaire-et-validation.md` A21 tel que les points 13 et 14 le précisent : les disparitions et les sorties par retrait lues par `removals_since`, la voie de tête remise la première par le nœud 10, le trou du journal qui rend la publication complète, un emprunt refusé du journal traité comme une faute, le consommateur qui lâche une entité disparue ; aucun nombre en dur
- **Fichiers possédés** : `crates/t3dd_frame/src/publish/**`, `src/interp/cpu.rs`, `crates/t3dd_frame/src/publish/node/tests/disappearances.rs`
- **Dépend de** : `frame-L4`, `ecs-journal-sorties`
- **Critère de fin** : `publish_says_destroyed_rows_once`, `publish_says_a_set_left_by_removal`, `a_vanished_index_comes_before_its_new_owner`, `a_log_gap_makes_the_publication_complete`, `a_publication_without_removal_writes_no_notice`, `cpu_interpolation_drops_a_vanished_entity`, `a_mass_birth_reads_no_removal`, `a_refused_log_borrow_is_a_fault`, `a_world_emptied_of_placed_rows_says_every_disappearance`
- **Tests et bancs portés** : ses essais ; une publication sans sortie ne lit qu'un compteur ; zéro allocation en régime ; **FUSIONNÉ** le 2026-12-11 (`beea2ecee`) : trois tours de relecture complète, conformité versée, contrôle complet passé ; `002-boucle-d-image/001-frame-sommaire-et-validation.md` A45 validé (DEC-233)

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans l'ancien suivi des lots (archive))
