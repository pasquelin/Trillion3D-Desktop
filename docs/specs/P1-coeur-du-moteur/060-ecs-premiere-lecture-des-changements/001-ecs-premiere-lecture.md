# 060 — `ecs-premiere-lecture`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : un passage de requête à since = 0 ne filtre pas par changement (la première passe voit les

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/034-lots-lignes-de-tableau-modules-ressources.md`

- **Id** : `ecs-premiere-lecture` (`ecs.md` amendement 31 point 44, 2026-11-29)
- **Contenu** : un passage de requête à `since` = 0 ne filtre pas par changement (la première passe voit les lignes nées à la version 0)
- **Fichiers possédés** : `crates/t3dd_ecs/src/query/walk.rs` (et `filter.rs` s'il le faut), `tests/first_read_walk.rs`
- **Dépend de** : aucun lot en vol connu (à vérifier au lancement : `ecs-L6c` tient `query/state.rs`, pas `walk.rs`)
- **Critère de fin** : `a_first_pass_sees_rows_born_at_version_zero`
- **Tests et bancs portés** : son essai ; un passage ordinaire ne paie qu'une comparaison ; **pas lancé** : né le 2026-11-29, hors du chemin de la première fenêtre

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans `docs/specs/000-suivi/ETAT*`)
