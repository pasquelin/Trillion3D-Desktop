# trillion3d-geometrie-et-lod — 13. Limites de l'étude et sources lues … 13.2 Sources lues
Index : [trillion3d-geometrie-et-lod.md](002-etudes-trillion3d-geometrie-et-lod.md)

## 13. Limites de l'étude et sources lues

### 13.1 Limites

- Lecture seule ; aucune compilation, aucun banc relancé. Aucun chiffre n'a été reproduit : tous viennent
  du dépôt (`AUDIT-PERF.md`, messages de commit).
- Le dépôt Trillion3D ne remonte qu'au 2026-09-12 (17 772 commits). Les raisons de la bascule d'un LOD CPU
  vers le DAG et du retrait du cône de normales n'ont pas été lues.
- Non lus ou seulement survolés `[à vérifier]` : le détail de l'algorithme d'approximation (nombre
  d'enroulement, marching cubes, simplification de coque), du dépliage UV (patches, charts, spectral), du
  raster logiciel et des shaders WGSL de la coupe ligne à ligne, de la voxélisation, des champs de
  distance, du texturing virtuel, des ombres virtuelles, de la physique, des importeurs, du benchmark matériel
  `auto`, du dossier `Trillion3D-Site`. La liste complète des dépendances transitives de Cargo et leurs
  licences n'a pas été établie. Le détail des fonctions de test du corpus n'a pas été lu cas par cas.
- Deux calculs d'erreur d'écran coexistent dans la lecture (échelles d'arête dans le shader, majorant certifié
  dans le module TypeScript de test) ; lequel fait foi côté GPU est `[à vérifier]`.
- La documentation de Trillion3D cite des comparaisons avec un moteur de bureau ; elles ont été omises ici.

### 13.2 Sources lues

Briefs Trillion3D Desktop : `AGENTS.md` (règles) ; `docs/specs/P3-rendu-3d-editeur-et-personnages/000-presentation-du-chantier/001-chantier-renderer.md`, `P4-assets.md`, `P6-monde.md`,
`P10-rendu-avance.md` (ce que Trillion3D Desktop doit construire) ; `docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/015-etudes-trillion3d-export-web.md` (style et
périmètre voisin).

Documents de Trillion3D (`Motor/docs/`) :

1. `COMPILER.md` : carte du compilateur.
2. `compiler/how-a-mesh-coarsens.md` : lecture, soudure, bords verrouillés, `meshBuild`.
3. `compiler/hlod.md` : couches, grilles, enchaînement.
4. `compiler/hlod/the-two-forms.md` : forme simple et experte.
5. `compiler/hlod/assignment-and-marks.md` : assignation des objets.
6. `compiler/hlod/layer-settings.md` : tous les réglages de couche.
7. `compiler/hlod/simplified-layers.md` : algorithme `simplify`.
8. `compiler/hlod/refusals-and-the-merge-atlas.md` : refus, atlas de fusion.
9. `compiler/hlod/incremental-builds.md` : clés de cellules.
10. `compiler/hlod/gpu-baking.md` : cuisson d'atlas sur GPU.
11. `compiler/hlod/translucent-sources.md` : sources translucides.
12. `compiler/voxels-far-away.md` : voxels.
13. `compiler/the-partitions-grids.md` : grilles de partition.
14. `compiler/assemblies.md` : assemblages.
15. `compiler/internals.md` : étapes et modules.
16. `compiler/invocation.md` : arguments, défauts.
17. `compiler/reusing-a-compiled-folder.md` : réutilisation d'un dossier.
18. `FORMAT.md`, `format/clustersjson.md`, `format/pages.md`, `format/layout.md`, `format/the-version-rule.md`,
    `format/prepared-scene-tables.md` : formats, versions, tables du monde.
19. `RESIDENCY.md` : pool, requêtes, éviction, partitions.
20. `ENGINE.md`, `engine/webgpu-page-raster.md`, `the-cut.md`, `rasterizers-and-voxels.md`,
    `depth-pyramid-and-light-grid.md`, `engine/a-partitioned-scene.md`, `engine/dynamic-geometry.md`,
    `engine/terrain.md` : coupe, occlusion, raster, partitions, terrain.
21. `sdk/memory-budgets.md`, `sdk/canvas-camera-and-teardown.md` (via `world.pixelError`) : budgets.
22. `AUDIT-PERF.md` : mesures du banc d'audit.
23. `TESTS.md`, `bench/runner/README.md` : organisation des tests et du banc.
24. `README.md`, `THIRD_PARTY_NOTICES.md`, `.cargo/config.toml`, `MATHS.md` : présentation, licences, déterminisme.

Code Rust de Trillion3D :

25. `geo/lib.rs`, `geo/dag.rs`, `geo/dag/build.rs`, `levels.rs`, `groups.rs`, `reduce.rs`, `solved.rs`,
    `quality.rs`, `attributes.rs`, `bounds.rs`, `trim.rs`, `tally.rs`, `diagnosis.rs`, `border/cut.rs`,
    `assembly.rs` : le DAG.
26. `geo/simplify.rs`, `simplify/region.rs`, `region/collapse.rs`, `region/quadric.rs` et en-têtes de
    `collapse/*.rs` (`area`, `held`, `merge`, `moves`, `fixup`, `run`, `build`) : simplificateur.
27. `geo/runtime.rs`, `geo/abi_meshes.rs` : coupe à l'exécution et défauts.
28. `geo/dag/tests/{levels,boundary,stalls,soup,window_panes,cut_border,cut_holding,cut_fans}.rs` : tests
    de non-régression du DAG.
29. `codec/partition.rs`, `clusters.rs`, `balls.rs`, `culling/tree.rs`, `lib.rs` : partitionneur, clusterer,
    boules, arbre de culling.
30. `rust/lib.rs`, `shared_math/abi.rs`, `compiler/budget.rs`, `budget/admission.rs`, `compiler/plan.rs`,
    `compiler/cache/identity.rs`, `compiler/source/mesh_share.rs`, `compiler/source/fallback.rs` : constantes,
    admission, identité, partage, repli.
31. `rust/hlod/chain.rs`, `chain/cook.rs`, `chain/builds.rs`, `cells.rs`, `flatten/merge.rs`,
    `flatten/merge/fallback.rs` : HLOD.
32. `rust/tests/corpus.rs`, `corpus/invariants.rs`, `corpus/foliage.rs`, `tests/thin_shapes.rs`,
    `tests/dag_hausdorff.rs`, `tests/closed_solids.rs` : corpus et cas minces.
33. Manifestes `Cargo.toml` des crates `geometry-rust`, `page-codec-wasm`, `asset-compiler-rust`.

Code TypeScript de Trillion3D :

34. `core/lod/policy.ts`, `core/lod/screenErrorBound.ts` : seuil, majorant certifié.
35. `core/contracts/cutOptions.ts`, `streamingOptions.ts`, `worldStreamingOptions.ts` : réglages de coupe et de
    streaming, avec défauts.
36. `core/runtime/qualityLevels.ts` : niveaux de qualité.
37. `browser/geometry/cut/rule.ts` : règle de coupe.
38. `browser/geometry/dag/shader/shader.ts`, `error.ts` : cœur de la descente et projection de l'erreur.
39. `browser/geometry/dag/placement/placementTree.ts` : arbre de placement.
40. `browser/geometry/residency/poolPressure.ts`, `frame/render/gpuCut.ts` : pression du pool, uniformes de coupe.
41. `browser/geometry/dag/worlds/worldFollow.ts` : bascule des cellules HLOD.
42. Recherches de présence dans `browser/visibility/` (face arrière, `cullMode`).

Historique git de Trillion3D (lecture seule : `git log`, `git show -s`), environ 70 commits cités dans le
journal de la section 8.

Éditeur : `Trillion3D-Editor/docs/fr/ecarts-moteur.md` (HLOD d'un acteur modifié, deux géométries sur les
mêmes nombres) et `audit-performances.md` (survolé, sans lien avec la géométrie).
