# 066 — `ecs-L8b`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : points 2, 3, 4, 5, 6 (a), 8 et 10 de ecs.md amendement 52 (la part du monde ; celle de la 

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/051-lots-ordre-de-lancement.md`

- **Vague** : V20
- **Lots (≤ 5)** : `ecs-L8b` (premier temps) seul, tout de suite, puis `ecs-L10a` ; `commandes-pour-le-monde` dès que `commandes-L13` est fusionné ; `commandes-L8`, `core-LT6`, `reglages-L6`, `commandes-L7`
- **Ce qui la débloque** : `ecs-L8`, `commandes-L6`, `frame-L7`, `levee-tooling` ; `ecs-L10a` après `ecs-L8b` (premier temps ; `src/commands/**`, `src/entity/world.rs` communs) ; jamais en même temps que `commandes-pour-le-monde` (la page `docs/help/en/world/world-commands.md`) ; `commandes-pour-le-monde` après la fusion de `commandes-L13` (`crates/t3dd_command/src/boundary.rs`, `envelope.rs`, `registry.rs`, `lib.rs`, `src/tests/mod.rs`), jamais en même temps que `commandes-L14` (les mêmes, plus `context.rs`) ni que `commandes-L15` (`gate.rs`, `decl.rs`, `crates/t3dd_command_macros/src/set.rs`) ; `ecs-L8b` et `commandes-pour-le-monde` n'ont aucun fichier commun (`ecs.md` amendement 76, validé)
- **Remarque** : `ecs-L8b` (premier temps) puis `ecs-L10a` (DEC-136) en tête : le premier temps d'`ecs-L8b` ouvre `ecs-L8c` et, avec `ecs-L10a`, `ecs-L10b`, puis `frame-L9` ; `commandes-pour-le-monde`, qui n'était dans aucune vague, ouvre `ecs-L8b-valeurs` et `frame-mondes-pretes` (`ecs.md` amendement 75, `frame.md` amendement 62, validés) ; `core-LT6` attend aussi `levee-tooling` (mêmes fichiers `xtask/**`)

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans `docs/specs/000-suivi/ETAT*`)
