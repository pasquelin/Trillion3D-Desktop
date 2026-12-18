# scene — amendement 4
Index : [scene.md](001-scene-sommaire-et-validation.md) · [amendements](../../P1/006-monde/README.md)

**Amendement 4 (2026-11-23, validé par DEC-233)** : ce que la conformité de `scene-L0` a trouvé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | le descripteur du module est `t3dd_scene::MODULE: ModuleDefinition` à la racine de la crate (le nom que la liste générée de `core.md` §3.6 attend), hôtes `editor`, `tool`, `game`, `server` ; il remplace `SCENE_MODULE: PresentModule` | §4 |
| 2 | `lib.rs` reçoit deux lignes d'export après L0 : `pub use module::MODULE;` par `scene-L7`, `pub use …::scan_types;` (`core.md` l'attend à la racine) par `scene-L1` ; une ligne chacun, raccordée à la fusion par l'agent qui conduit (comme `state.rs`, DEC-234) | §14 |
| 3 | `tools/check.sh` construit `t3dd_scene` sans `engine` dès qu'une étape le fait (lot d'outillage `core-LT`) ; d'ici là, l'agent qui conduit le lance à la main avant chaque fusion d'un lot de la scène | §14 |

