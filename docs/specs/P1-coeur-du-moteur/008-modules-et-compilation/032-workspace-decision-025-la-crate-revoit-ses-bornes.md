# workspace — amendement 25
Index : [workspace.md](001-workspace-sommaire-et-validation.md) · [amendements](../../P1/008-modules-et-build/README.md)

### Amendement 25 (2026-11-29, validé par DEC-233 et DEC-253)

Ce que `ecs.md` amendement 31 point 36 (les motifs préparés à la compilation) fait dire à ce
design. Lots : `reflect-motifs-a-la-compilation`, `build-aux-bornes`.

1. **Les bornes de `t3dd_reflect` s'atteignent ensemble parce que trois de ses quatre
   réglages de build disparaissent** (remplace, à l'amendement 22 point 1, « la crate revoit
   ses bornes ») : il reste `reflect.pattern.program_capacity`, que rien à l'exécution ne
   lit ; « tout à `least` » et « tout à `most` » compilent. C'est le lot
   `reflect-motifs-a-la-compilation` qui le fait, plus `build-aux-bornes`. La commande
   `dev.build_settings.check` trouve trois réglages de build de moins.
2. **Le point 3 de l'amendement 22 reste** : `t3dd_reflect_macros` compile encore un fichier
   de `t3dd_reflect` (`src/pattern_tables.rs` : la déclaration de
   `reflect.pattern.program_capacity` et la forme des tables d'un motif) ; ses tests sont
   rejoués avec les mêmes variables.
3. **Le point 4 de l'amendement 22, corrigé** : `build-aux-bornes` écrit le point 2 (les six
   tests de `t3dd_ecs`, `t3dd_profiling` et `t3dd_topology`) et le point 3 ;
   `tools/check.sh build-settings` passe quand les deux lots sont fusionnés ; le second
   fusionné le constate, avant la porte de P1.

