# scene — amendement 8
Index : [scene.md](001-scene-sommaire-et-validation.md) · [amendements](../../P1/006-monde/README.md)

**Amendement 8 (2026-11-23, validé par DEC-233)** : ce que la conformité de L1 a trouvé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | entrent au §4 (la plupart servent aux lots suivants) : `SceneError::ParseFailed(SourceSpot, ParseProblem)`, `ParseProblem`, `Remark`, `Remarks`, `CellBase`, `CommentPlace`, `FilledField`, `Entry`, `LoadMode`, `ObjectNode`, `Table`, `TableKind`, `ValueShape`, `MigrationRegistry`, `FixtureFailure`, `FixtureProblem`, `next_version`, `StepAction::form` | §4 |
| 2 | `crates/t3dd_scene/tests/common/` (aides de test partagées) est créé par L1 ; chaque lot suivant y ajoute les siennes, une ligne chacune, raccordées à la fusion (DEC-234) | §14 |
| 3 | le test qui relit `inf` et `-inf` dans un champ de composant (amendement 5 point 4) est écrit par le premier lot de la scène fusionné après `ecs-L2b` | §14 |
| 4 | un champ mis de côté rattrapé à la racine d'un bloc dont la racine porte déjà ce nom fait échouer le pas (`NameSetAside`, bloc gardé `MigrationFailed`) | §3.5 |
| 5 | les commentaires dans la valeur d'un champ inconnu, et ceux autour d'une liste de tables d'un composant, sont gardés sur les deux chemins de lecture ; un objet en ligne gardé dont les commentaires ne peuvent pas suivre le signale | §3.4 |

