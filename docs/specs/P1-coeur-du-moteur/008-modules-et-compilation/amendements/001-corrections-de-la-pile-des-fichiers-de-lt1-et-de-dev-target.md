# Corrections de la pile, des fichiers de LT1 et de `dev.target.check`

Spec : [`001-workspace-sommaire-et-validation.md`](../001-workspace-sommaire-et-validation.md) · amendement 1 de cette spec.

Relevé par les lots `core-L0b` (les clés de `[workspace.dependencies]`) et `core-LT1` (la
première passe de l'outillage).

| # | Ce qui n'allait pas | Ce qui change | Où |
|:--:|---------------------|---------------|----|
| 1 | §15.13 donnait à `syn` les options `full`, `visit`, alors que la clé du workspace, écrite une fois par `core-L0b`, porte le jeu d'`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §10 | la clé garde le jeu d'`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` ; LT4 (conformité) et LT5 (`dev.hardcoded.check`) la reprennent avec `features = ["visit"]` en plus, Cargo unissant les options ; aucune seconde clé | §10, §15.13 |
| 2 | §15.13 donnait à `toml_parser` « sans défaut ; `std` » | la clé du workspace porte `simd` (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §10 et §14, règle 7 de `prep-scene-formats`) ; toute crate qui la reprend l'a, la conformité comprise : Cargo unit les options d'une crate partagée, et un même binaire ne peut pas l'avoir sans ; `winnow` est tenue par `Cargo.lock`, sans clé (`reglages.md` amendement 2, `scene.md` amendement 1) | §10, §15.13 |
| 3 | la commande de LT1 qui compile pour iOS, Android et le web (`cargo xtask target-check socle\|web`) n'était pas dans la surface de commande (règle n°3) | `dev.target.check`, argument `selection` (`socle` ou `web`), classe `control` ; la forme `cargo xtask target-check` reste jusqu'à LT3, qui la remplace par la commande enregistrée, comme les autres formes de passage | §15.12 |
| 4 | `tools/clippy-web/clippy.toml`, nommé par §15.18, manquait aux fichiers de LT1 | ajouté aux fichiers de LT1 ; `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md` suit | §14 (LT1) |
| 5 | `joltc-sys` et `kira` sont dans la section de la pile imposée de `[workspace.dependencies]`, et aucun design ni la table de `docs/regles/04-stack-imposee.md` ne les cite : le contrôle des entrées citées (§15.2, question A5) les refusera | **retirées**, avec leurs commentaires. DEC-175 : le moteur physique n'est pas imposé, il se choisit par le banc `prep-physique-moteurs` avant le design de P5, et « les ponts Rust actuels de Jolt ne sont pas repris » (`joltc-sys` en est un). DEC-185 : le mélangeur est écrit chez nous sur `cpal`, `kira` est écartée (elle tire `triple_buffer`, MPL-2.0, refusée par DEC-061). La table de la pile imposée le dit déjà (lignes « Physique » et « Audio ») : elle ne change pas. Le design de P5 et celui de P6b écriront leurs clés (`cpal`, le moteur physique retenu) quand ils seront validés. **Qui** : `core-L0b`, seul auteur de `[workspace.dependencies]` pendant P1 (`core.md` §14), dans le même lot que la clé `libm` (`core.md` amendement `001-ce-que-core-l1-core-l2-et-core-l0b-ont-trouve-d-impossible`) ; s'il est déjà fusionné, une reprise du même lot. **Quand** : avant la fusion de LT1, dont le contrôle échouerait sinon | `Cargo.toml` racine (par `core-L0b`) |

Aucune dépendance nouvelle pour l'outillage ; aucun `unsafe`. Le texte du §15.13 et la table du §10
suivent les points 1 et 2.
