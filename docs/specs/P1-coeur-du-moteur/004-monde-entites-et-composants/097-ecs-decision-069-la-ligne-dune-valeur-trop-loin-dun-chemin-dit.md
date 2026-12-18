# ecs — amendement 69
Index : [ecs.md](001-ecs-sommaire-et-validation.md) · [amendements](../../P1/004-core-modele-objet/README.md)

**Amendement 69, « La ligne d'une valeur trop loin d'un chemin dit le code que rend le refus »** — **Validé par la session des doublons le 2026-12-14, pendant l'absence du mainteneur (DEC-090, DEC-233) : relecture complète en 3 tours, conformité ; à confirmer par le mainteneur à son retour.** (2026-12-14 ; écrit par l'implémenteur de `lot/doublons-41-petits-sujets`, parti de `develop` à `02e62ecdc`, en cherchant les lignes de journal qui écrivent un code ; numéro vérifié libre le 2026-12-14 sur `develop`, toutes les branches locales et tous les arbres de travail : 68 est le plus haut ; jumeau de `core.md` amendement 89 ; **corrige** le texte de l'amendement 42, qui nomme le refus `reflect.path_too_long` ; **aucune promesse retirée** (DEC-264), aucun réglage, code d'erreur, commande ni dépendance neufs, aucun `unsafe`). Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | **Le code de la ligne d'erreur du gel** (amendement 42 point (g)) : elle commençait par le texte `reflect.path_too_long`, alors que le refus rendu est `EcsError::Reflect(ReflectError::PathTooLong)`, de code `ecs.reflect_path_too_long` (`t3dd_reflect::codes::PATH_TOO_LONG`) : une personne qui cherchait le code lu dans le journal parmi les codes de `error.code.list` ne le trouvait pas. La ligne l'écrit désormais par `journal!(…, code = t3dd_reflect::codes::PATH_TOO_LONG, "…")` (`core.md` amendement 89) : le code tenu par sa déclaration, jamais recopié | `crates/t3dd_ecs/src/deferred/reference_table.rs` |
| 2 | **Les mentions du code** : les commentaires de `t3dd_ecs` (`deferred/values.rs`, `deferred/reference_table.rs`) et de `t3dd_scene` (`document/walk.rs`, `document/change.rs`), et le manuel (`docs/help/en/world/deferred-changes.md`, deux endroits) disent `ecs.reflect_path_too_long`. Les amendements 34, 40 et 42 de ce design, et `scene.md` amendement 26, gardent leur texte d'alors : où ils écrivent `reflect.path_too_long`, lire `ecs.reflect_path_too_long` | les fichiers cités |
| 3 | **Ce qui change de visible** : le début de la ligne d'erreur du gel, `ecs.reflect_path_too_long: …` au lieu de `reflect.path_too_long: …` ; le reste du texte est le même. **Coût** : aucun | §3.8 |

**État de l'art (DEC-313)** : sans algorithme neuf ; la forme de la ligne suit `core.md` amendement 89, dont le paragraphe « État de l'art » est vérifié sur internet le 2026-12-14. **Défauts évités** : sans objet.

