# 036 — `ordonnanceur-L3`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : graphe, liaison, ModulePresence, nœuds exclusifs, BlockOutput ; test burst_rearms_and_neve

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/031-lots-ordonnanceur-md-14.md`

- **Id** : `ordonnanceur-L3`
- **Contenu** : graphe, liaison, `ModulePresence`, nœuds exclusifs, `BlockOutput` ; test `burst_rearms_and_never_overlaps` (DEC-136) ; seconde passe : `gpu_variant` et `determinism` (DEC-173)
- **Fichiers possédés** : `src/graph/**`, `src/wait.rs`, `src/output.rs`, `tests/l3_*.rs`
- **Dépend de** : `ordonnanceur-L2`
- **Critère de fin** : tests du graphe ; `absent_node_plans_nothing`, `refused_bind_keeps_absent_nodes_idle` ; E0597, E0382 ; `gpu_variant_declared_never_chosen_in_p1`, `gpu_variant_refused_on_deterministic_node` ; troisième passe (DEC-204) : panique attrapée par lot de système, `panicking_system_is_suspended_others_run`, `panic_in_template_node_stops_in_order`
- **Tests et bancs portés** : `tests/l3_*.rs`

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans `docs/specs/000-suivi/ETAT*`)
