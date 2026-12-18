# P1-lots — 1. Table des lots … 1.11 Lots nés d'un blocage (partie 15/29)
Index : [P1-lots.md](../P1-lots.md)

`ecs-L3` et `core-L5`, vérifié : le manifeste de `t3dd_ecs` nomme `t3dd_journal`, crate neuve
née à `core-L5` ; la dépendance est donc nécessaire et suffisante (`t3dd_tasks`,
`t3dd_command`, `t3dd_settings`, `t3dd_ecs_macros` sont des crates du squelette ;
`t3dd_collections` arrive par `ecs-L1`, qui attend `core-L4`). Elle ne retarde rien :
`ecs-L1` et `core-L5` sont dans la même vague (V5), `ecs-L3` part en V6 comme avant. Elle a
disparu de `ordonnanceur-L0` (`atomic_refcell` vient de `core-L0b`). La même règle vaut
désormais pour `frame-L0` (`core-L5`) et `ordonnanceur-L0` (`core-L4`, `core-L5`), et pour le
manifeste de l'exemple (`core-L7b` attend `commandes-L3`, qui crée `t3dd_link`), et, depuis
`154fa75`, pour `reglages-L1` et `scene-L0` (`core-L5`, `t3dd_journal`) : `core-L5` est en V5,
leurs vagues ne bougent pas. `t3dd_module` n'est plus au manifeste de `t3dd_scene` à `scene-L0` :
`scene-L7`, qui attend `core-L6`, en ajoute la ligne ; de même `t3dd_settings_macros` pour
`reglages-L2`.

