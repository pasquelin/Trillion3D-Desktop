# P1-lots — 1. Table des lots … 1.11 Lots nés d'un blocage (partie 28/29)
Index : [P1-lots.md](../P1-lots.md)

`commandes-L4c` (les événements en ressources MCP) et `commandes-L4d` (l'hôte qui sert MCP lui-même)
sont au §1.2 : ce ne sont pas des levées, et ils ne retiennent pas la fusion de `core-LT5`.
Total des lots qui retiennent `core-LT5` : environ 8 800 lignes en quatorze livraisons (la reprise et
les treize `levee-*`) ; `levee-tooling` vient après.

Ce qui ne revient pas aux lots de levée : `core-L7a` déclare `EngineCoreSettings` et
`CommandCoreSettings` et inscrit les ensembles du socle (`core.md` amendement 25) ; `frame-L3` joue
`World::apply_step_facts` au lot de service (`frame.md` point 46) ; `ecs-L7` déclare `ecs.spatial.*`
avec son lecteur ; `commandes-L3` déclare la combinaison invalide `mcp.max_message_bytes` >
`link.max_message_bytes` ; `commandes-L6` déclare `utcp.cli.*` dans `t3dd_utcp` et inscrit `mcp.*`,
`utcp.*` et `project.*`.

---

