# frame — amendement 2
Index : [frame.md](001-frame-sommaire-et-validation.md) · [amendements](../../P1/002-core-boucle-de-frame/README.md)

**Amendement 2 (2026-11-20, validé par DEC-233 et DEC-234)** : ce que le lot L0 a précisé.

- **Le manifeste grandit avec le code** (DEC-234) : L0 écrit les métadonnées (`kind = "socle"`) et les options `paired-tracks` et `rollback`, vides. Le premier lot de ce design qui ajoute la dépendance à `t3dd_command` ou à `t3dd_ecs` y ajoute aussi la ligne qui transmet l'option (`t3dd_command/paired-tracks`, `t3dd_command/rollback`, `t3dd_ecs/rollback`), une fois `commandes-L1` et `ecs-L3` fusionnés ; au plus tard frame-L9. `rustix` arrive avec frame-L2, qui l'emploie.
- **`public-deps`** : chaque lot qui ajoute une dépendance que le §4 montre dans l'API (`t3dd_base`, `t3dd_alloc`, `t3dd_collections`, `t3dd_tasks`, `t3dd_ecs`, `t3dd_command`, `t3dd_settings`) l'inscrit aussi dans `public-deps`.
- **Dépendances de test** : le lot qui écrit le premier test de non-allocation ajoute `allocation-counter` en dépendance de test (`workspace = true`).

