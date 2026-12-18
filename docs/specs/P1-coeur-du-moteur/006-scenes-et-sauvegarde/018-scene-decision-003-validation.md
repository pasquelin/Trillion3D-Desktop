# scene — amendement 3
Index : [scene.md](001-scene-sommaire-et-validation.md) · [amendements](../../P1/006-monde/README.md)

**Amendement 3 (2026-11-23, validé par DEC-233)** : ce que `scene-L0` a trouvé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | `state.rs` grandit avec le code (DEC-234) : `scene-L0` le crée vide ; le premier lot qui emploie un état l'y déclare (`SceneCatalog`, `EditedDocuments`), et chaque lot ajoute les champs dont il écrit le type, une ligne chacun, raccordées à la fusion par l'agent qui conduit. Les `mod.rs` ne déclarent pas d'avance les types des champs. « Aucun autre lot ne touche `state.rs` » tombe | §14 |
| 2 | §10 et §14 suivent DEC-234 : un manifeste ne déclare que les dépendances que le code emploie ; une dépendance qui ne sert qu'au moteur s'écrit `optional = true` et entre dans l'option `engine` dans le même commit ; la ligne `t3dd_module` de L7 n'est plus une exception | §10, §14 |
| 3 | module `scene` : `initial-state = { development = "on", shipped = "on" }` (un jeu livré qui garde le module, un jeu à mods, s'en sert) ; ni `default-only-in`, ni `provides`, ni `platforms` | §3.2 |
| 4 | `scene-L0` crée aussi, vides, les `mod.rs` de chaque module du §3.1, `merge`, et `module.rs` | §14 |

