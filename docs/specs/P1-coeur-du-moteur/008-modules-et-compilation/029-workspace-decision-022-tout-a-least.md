# workspace — amendement 22
Index : [workspace.md](001-workspace-sommaire-et-validation.md) · [amendements](../../P1/008-modules-et-build/README.md)

### Amendement 22 (2026-11-29, validé par DEC-233)

Ce que la première exécution de l'étape `build-settings` fait dire à ce design (`levee-tooling`, `18e705e8` : la commande trouve onze réglages de build dans sept crates ; trois crates passent aux deux bornes, quatre non). Lots : `levee-tooling`, `build-aux-bornes`.

1. **Les bornes des réglages de build d'une crate s'atteignent ensemble.** `t3dd_reflect`, ses quatre variables à `most`, ne compile pas : la crate refuse elle-même la combinaison (la pile demandée dépasse `reflect.pattern.stack_room_bytes` à sa propre borne haute). Une borne qu'aucune combinaison ne peut atteindre est fausse : la crate revoit ses bornes pour que « tout à `least` » et « tout à `most` » compilent ; la commande ne change pas (jouer chaque variable seule cacherait les combinaisons). Écarté : jouer chaque variable seule, les autres au défaut.
2. **Un test tient à toute valeur de build.** Six tests supposent le défaut : dans `t3dd_ecs` (`one_walk_serves_every_type`, `the_answers_by_key_are_those_of_a_walk_per_type` : une profondeur de références assez grande), dans `t3dd_profiling` (`the_zone_text_length_is_its_build_setting`, `the_zone_call_stack_depth_is_its_build_setting` : ils relisent la variable comme un entier, alors qu'elle peut porter `least` ou `most`), dans `t3dd_topology` (`probe_loop_stops_at_threshold`, `throttle_probe_detects_injected_slowdown` : assez de morceaux). Chacun est repris pour garder ce que son nom dit à toute valeur dans les bornes.
3. **La commande rejoue aussi les tests d'une crate qui compile le fichier d'une autre** (`t3dd_reflect_macros` compile le fichier des motifs de `t3dd_reflect` : ses tests sont rejoués avec les mêmes variables).
4. **Le lot `build-aux-bornes`** (neuf, après la fusion de `levee-tooling`) écrit les points 1 à 3 ; `tools/check.sh build-settings` passe à sa fin, avant la porte de P1. D'ici là l'étape, qui ne tourne que nommée, échoue, et le dit.

