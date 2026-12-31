# 115 — `scene-L4`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : projection, chargement, nœud S4 ; lots du nœud S4 d'origine Service { owner: "scene" }, ch

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `scene-L4`
- **Contenu** : projection, chargement, nœud S4 ; lots du nœud S4 d'origine `Service { owner: "scene" }`, chargement selon la liste `ModulesNotHosted` reçue (DEC-136 ; sans `t3dd_module`) ; seconde passe : projection partielle ; **troisième passe (demandes d'`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`)** : `cell_projection_is_pure` ; **`006-scenes-et-sauvegarde/010-reglages-et-editeur.md` A19.8 (f) et 10 (d)** : le refus avec la plage, `Document::set_compact_dead_factor` compris ; **s'ajoute** : la place du nœud S4 dans le gabarit de service (`ServiceTemplate::with_node`, `BeforeTrim`, après S3 ; `002-boucle-d-image/004-point-de-service-et-publication.md` A20.184) ; le nœud de la scène posé au rang 1 de `BeforeTrim`, après celui des modules (`001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` l'ancien texte `024-la-facade-coupee-en-deux-lots-l7a-et-l7b` (archive) point 125)
- **Fichiers possédés** : `src/project/**`, `src/load/**`, `tests/project.rs`
- **Dépend de** : `scene-L2`, `L3` ; `ecs-L5` ; `ordonnanceur-L4` ; `frame-L3` ; `commandes-L1` ; **`levee-scene` fusionné** (DEC-236 : il tient `src/**` des lots fusionnés) ; `frame-L3b` (`002-boucle-d-image/001-frame-sommaire-et-validation.md` A12) ; `core-L6` (pour `with_node`)
- **Critère de fin** : « projection », rejeu à deux pistes, réservation par tranches, `same_identities_any_composition`, `server_skips_client_only_modules_silently`, C-2 au repos ; `meta_never_projected`, `deferred_subtree_not_projected_until_added`
- **Tests et bancs portés** : `tests/project.rs` ; **fusionné le 2026-12-09** : huit tours de relecture complète, conformité finale (`006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` A27, `004-monde-entites-et-composants`), `tools/check.sh` passé sauf un essai de `t3dd_engine` hors du lot, intermittent sous charge ; ce qu'il laisse est porté par `scene-L4b`

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans l'ancien suivi des lots (archive))
