# Ce que le lot L0 a trouvé

Spec : [`001-ordonnanceur-sommaire-et-validation.md`](../001-ordonnanceur-sommaire-et-validation.md) · amendement 2 de cette spec.

**Précision (2026-11-20, validé par DEC-233 et DEC-234)** : ce que le lot L0 a trouvé.

- **Les manifestes grandissent avec le code** (DEC-234) : L0 écrit les métadonnées des deux crates (`kind = "socle"`), sans dépendance qu'aucun code n'emploie encore ; L1 à L6 ajoutent chacun les lignes des dépendances qu'ils commencent à employer, avec leurs `public-deps` ; l'option `allocation-probe` du §3.17 vient avec L5, qui écrit `allocation-counter` en dépendance facultative qu'elle active (et non en dépendance de test).
- **`atomic_refcell` n'est que dans `t3dd_tasks`** (`WorkerLocal`, `BlockOutput`, l'entrée) ; la phrase du §10 « dans les manifestes des deux crates » se lit « par `t3dd_tasks` ».
- **`crossbeam-queue`** : `t3dd_tasks` ne la prend en direct que si L2 en emploie un type ; la file globale passe par `BoundedQueue` de `t3dd_collections` (§10).
- **Les macros des commandes** : `t3dd_tasks` les prend par `t3dd_command`, qui les réexporte (`commandes.md`, amendement [`002-les-macros-de-t3dd-command-macros-reexportees-par-t3dd`](../../007-commandes-et-pilotage/amendements/002-les-macros-de-t3dd-command-macros-reexportees-par-t3dd.md)) ; `t3dd_command_macros` n'est pas au §3.1.
