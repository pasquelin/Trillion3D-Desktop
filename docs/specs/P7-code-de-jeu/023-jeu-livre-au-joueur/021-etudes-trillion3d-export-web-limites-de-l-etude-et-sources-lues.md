# trillion3d-export-web — 10. Limites de l'étude et sources lues … 10.2 Sources lues
Index : [trillion3d-export-web.md](015-etudes-trillion3d-export-web.md)

## 10. Limites de l'étude et sources lues

### 10.1 Limites

**Ce qui manquait pour concevoir un exporteur : comblé le 2026-12-05, sauf ce qui suit.** Les schémas champ par champ du niveau, de `world`, `foliage`, `landscape` et `partition`, des documents de projet (manifeste, avatar, cartes d'entrées, graphes d'animation, séquences, interfaces, tables), des fichiers du cache (tables de scène, lumières, physique, banques d'animation) et un exemple complet de niveau sont en §2.6 à 2.8 et §3.5. Reste :

- l'ordre exact des échantillons dans un morceau de relief dense, et le générateur des dispersions, non lus (§2.6.1) ;
- les schémas des fichiers `.particles.json`, `.foliage.json`, `.physics.json` (asset de ragdoll), `.mtlx` et des graphes de matière : non lus champ par champ ;
- la disposition binaire de `clusters.json`, des pages de géométrie et des fichiers `rayTracing.bin`, `distanceFields.bin` : décrite dans `Motor/docs/format/`, non reprise (aucun n'est produit par l'export) ;
- le dictionnaire exhaustif des champs moteur acceptés par `engine`, `character`, `cine`, `postProcess` (le moteur les publie par un schéma et une commande de description) : non relevé ;
- aucune interface offerte par Trillion3D pour de la logique de jeu écrite en Rust : elle est à concevoir entièrement (§ 5.5). Relu le 2026-12-05 : aucune n'est apparue dans la documentation du moteur ni de l'éditeur ;
- la correspondance du § 8 est écrite sans les designs de Trillion3D Desktop, et sur les noms d'avant le renommage fini : elle se refait sur les noms du moment (§2.6) ;
- l'exemple de niveau a passé le lecteur de l'éditeur (schéma seul) ; aucun export n'a été lancé de bout en bout.

**Autres limites.**

- **Version.** J'ai lu le dépôt `Motor/` tel qu'il est le 2026-11-16 et `Editor/` en cours de
  développement ; l'éditeur épingle le moteur au commit `ddd6f045a0`, **plus ancien de 930 commits** que la tête de `Motor/`
  lue ici (`4fa3b9d2d8`) : voir § 7. Les écarts entre les audits (début novembre) et le
  moteur actuel sont signalés en §7 ; d'autres peuvent exister `[à vérifier]`.
- **Pas exécuté.** Rien n'a été lancé : ni compilateur, ni éditeur, ni export. Les affirmations
  sur le comportement viennent de la documentation et du code lu, pas de tests.
- **Trillion3D Desktop.** Les designs n'existent pas encore ; la correspondance du §8 est écrite à partir des
  décisions et de `AGENTS.md` seulement.
- **Non lu ou lu en partie :** `PHYSICS.md` (lu : monde, corps, budgets ; non lu : canaux, joints
  en détail, véhicules, ragdolls, corps mous, personnage) ; `RESIDENCY.md`, `MATHS.md`,
  `AUDIT-PERF.md`, `TESTS.md` (non lus, ou seulement l'en-tête) ; `docs/engine/` hors `physics`,
  `particles`, `gltf-export`, `loading-a-model`, `material-surfaces` ; `docs/compiler/hlod*`,
  `ragdoll`, `distance-fields`, `ray-tracing`, `volumetric-lightmap` (non lus) ; `docs/sdk/` hors
  les pages listées en 10.2 ; `bench/`, `tests/`, les sources Rust du compilateur (lues seulement par
  recherche de motifs pour la liste d'extensions glTF) ; `Editor/src/model/{world,foliage,landscape,
  sequence,particleSystem,pawn,gameMode}.ts` (en-têtes seulement), `levelUpgrade.ts` (chaîne de
  version seulement) ; `Editor/docs/fr/{guide,bibliotheque,regles-panneaux,dependances,audit-iso,
  audit-details,audit-vue-organiseur,couverture-exemples}.md` (en-têtes ou extraits) ;
  `audit-paysage`, `audit-vegetation`, `audit-materiaux`, `audit-performances` (début seulement).
- **Hypothèses non testées :** qu'un script puisse charger du WASM par `fetch` ; que l'hébergeur
  statique choisi honore les requêtes Range ; que `fov` soit vertical ; que la main du repère soit
  celle de glTF ; que les scripts n'aient aucune barrière d'exécution autre que leurs imports.
- **Licence de Trillion3D** : lue dans les README, pas dans `LICENSE` ni `THIRD_PARTY_NOTICES.md`.

### 10.2 Sources lues

**Trillion3D-Motor (documentation et code)**

1. `Motor/README.md` — présentation, limites actuelles, licence.
2. `Motor/AGENTS.md` — but, règles de travail du dépôt, langage (TypeScript ; Rust où un gain est mesuré).
3. `Motor/packages/README.md` — architecture des paquets, hôtes, travail de release restant.
4. `Motor/docs/README.md`, `FORMAT.md`, `COMPILER.md`, `SDK.md`, `ENGINE.md`, `SHADOWS.md` — index des sections.
5. `Motor/docs/format/the-version-rule.md` — règle de version et contrôle CI.
6. `Motor/docs/format/layout.md`, `pointer.md` — dossier de cache et pointeur.
7. `Motor/docs/format/clustersjson.md` — colonnes, DAG, pages de streaming.
8. `Motor/docs/format/pages.md` (début) — pages `WGP3` disque/résident.
9. `Motor/docs/format/textures.md` — familles de blocs, stockages nommés.
10. `Motor/docs/format/lightsjson.md`, `physicsjson-cooked-colliders.md`, `animation-banksbin.md` — produits annexes.
11. `Motor/docs/format/prepared-scene-tables.md` (début), `source-files.md`, `source-gltf.md`.
12. `Motor/docs/compiler/input-formats.md` — formats, monde `.t3dworld`, extensions glTF.
13. `Motor/docs/compiler/invocation.md`, `the-pointer.md`, `reusing-a-compiled-folder.md`.
14. `Motor/docs/compiler/in-a-browser.md`, `using-it-from-any-other-host.md`, `internals.md` (début).
15. `Motor/docs/sdk/create-a-world.md`, `entry-points.md`, `families.md`, `principles.md`, `loop.md`.
16. `Motor/docs/sdk/memory-budgets.md`, `modules.md`, `installation-and-environment-api.md`, `what-draws.md`.
17. `Motor/docs/sdk/lights.md`, `lights/declared-lights.md`, `scene-hierarchy-foundation.md`, `page-materials.md`.
18. `Motor/docs/sdk/sound.md`, `terrain.md`, `sequencer.md`, `animation-graph.md` (débuts).
19. `Motor/docs/sdk/material-graph/making-a-graph.md`, `outputs-and-types.md`.
20. `Motor/docs/sdk/canvas-camera-and-teardown/render-scale-and-frame-rate.md`, `picking-moving-and-saving.md` (début).
21. `Motor/docs/engine/physics.md`, `particles.md`, `gltf-export.md`, `loading-a-model.md`, `material-surfaces.md` (débuts).
22. `Motor/docs/PHYSICS.md` — monde, corps, budgets, tables.
23. `Motor/docs/RESIDENCY.md` (début), `shadows/pages-and-the-pool.md`, `shadows/memory.md`.
24. `Motor/packages/asset-compiler-rust/Cargo.toml` et recherche de motifs d'extensions glTF dans `src/`.

**Trillion3D-Editor**

25. `Editor/README.md`, `AGENTS.md`, `package.json` — rôle, règles, commit moteur épinglé.
26. `Editor/src/model/level.ts` — le document de niveau (lu en entier).
27. `Editor/src/model/project.ts`, `compiledModel.ts`, `hierarchy.ts` — projet, modèles compilés, arbre.
28. `Editor/src/model/levelUpgrade.ts` (chaîne de version), `world.ts`, `sound.ts`, `gameMode.ts`, `pawn.ts`, `sequence.ts`, `particleSystem.ts` (en-têtes).
29. `Editor/src/shared/domain/folderRole.ts` — rôles de dossiers.
30. `Editor/src/project/references.ts` (début) — index de références.
31. `Editor/src/runtime/scripting.ts`, `compile.ts`, `contract.ts`, `sessionScripts.ts` (début) — exécution des scripts.
32. `Editor/src/runtime/player.ts`, `build.ts` (début), `game.d.ts` (extraits), `hud.ts`, `ui/` (début), `gameStreaming.ts` (début).
33. `Editor/src/features/export/buildGame.ts`, `layout.ts`, `page.ts`, `actions.ts` — export.
34. `Editor/src/features/play/play.ts` (début), `features/compile/jobs.ts` (début), `bridge/compile.ts` (début).
35. `Editor/docs/fr/scripts.md` — API de script, cycle de vie, erreurs.
36. `Editor/docs/fr/ecarts-moteur.md` — écarts ouverts du moteur.
37. `Editor/docs/fr/architecture.md` (principe, moteur, jeu, interfaces).
38. `Editor/docs/fr/mcp.md` (début), `guide.md` (recherche des mentions d'export).
39. `Editor/docs/fr/audit-audio.md`, `audit-personnages.md`, `audit-particules.md`, `audit-sequencer.md` (débuts et tableaux).
40. `Editor/docs/fr/audit-paysage.md`, `audit-vegetation.md`, `audit-materiaux.md`, `audit-performances.md` (débuts).
41. `Editor/docs/fr/audit-parite.md` (§3), `couverture-exemples.md` (§1), `audit-contenu-outils.md`, `audit-details.md`, `audit-vue-organiseur.md`, `audit-iso.md` (en-têtes).

**Lectures du 2026-12-05 (complément)**

43. `Editor/src/model/{level,world,foliage,landscape,hlodLayer,sequence,dataTable,gameMode,project,avatar}.ts` (entiers ou presque), `Editor/src/shared/domain/{inputMap,animationGraph,ui,uiSchema}.ts`, `Editor/src/runtime/inputMap.ts`, `Editor/src/model/foliageInstances.ts`, `Editor/src/shared/domain/reliefPacking.ts`, `Editor/src/shared/legacyNames.ts`, `Editor/src/templates/build.ts`.
44. `Motor/docs/format/{prepared-scene-tables,lightsjson,physicsjson-cooked-colliders,animation-banksbin}.md`, `Motor/docs/compiler/{the-partitions-grids,hlod,hlod/the-two-forms}.md`, `Motor/docs/sdk/create-a-world.md` (politique de sécurité), `Motor/packages/sdk-core/src/scene/core/table*.ts`, `scene/light/{contracts,validate}.ts`, `contracts/renamedNames.ts` (en-tête), `sdk-browser/src/lighting/importedLights.ts`.
45. Un cache réel de modèle (le personnage « Hero » de l'éditeur) et deux caches de scènes d'essai du moteur : `scene-tables.json`, `lights.json`, `physics.json`, `scene-cell-*.json`.
46. Trillion3D-Physics : `README.md` (dépôt partagé de la physique, DEC-296).

**Trillion3D Desktop (contexte)**

42. `AGENTS.md` de ce dépôt, `docs/specs/A-FAIRE-DANS-L-ORDRE.md`, `decisions.md`, `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/013-risques-reponses-et-attendus.md`, `P7-code-de-jeu.md`, `docs/regles/04-stack-imposee.md`, `docs/regles/00-brief.md` (extraits sur WASM et wasmtime).
