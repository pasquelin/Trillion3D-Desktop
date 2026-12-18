# workspace — amendement 20
Index : [workspace.md](001-workspace-sommaire-et-validation.md) · [amendements](../../P1/008-modules-et-build/README.md)

### Amendement 20 (2026-11-28, validé par DEC-233)

Ce que l'écriture de `levee-tooling` fait dire à ce design (124 des 128 refus levés ; six arrêts de l'auteur). Lot : `levee-tooling`.

1. **Le manuel des outils est au lot** : `docs/help/en/tools/workspace-tools.md`, que des tests comparent au code (amendement 19, point 4). Le lot y écrit le défaut étendu de `dev.hardcoded.paths`, l'étape `build-settings`, les réglages neufs du point 2, le fait qu'un avertissement fait échouer `dev.target.check`, et l'identifiant `web-expectation-unguarded`.
2. **Les quatre refus qui restent sont des réglages à déclarer**, chacun avec son défaut, ses bornes et sa description, là où sa famille se déclare : `FILES_PER_BATCH` et `HEADER_STEM` dans `dev.conformity.*` ; `SAME_LEVEL_PERCENT` et `DEFAULT_CLOCK_STEP_CHANGES` parmi les réglages des bancs, déclarés une fois dans `bench/shared`, que l'outil lit (amendement 19, point 5). Les noms des réglages sont ceux de l'auteur, dits dans son rapport et consignés ici à la fusion.
3. **Fichiers donnés au lot, pour ces seules lignes** : l'en-tête de `tools/clippy-web/clippy.toml` (il dit que la compilation d'hôte d'une crate du web est jugée aussi) ; dans chaque banc de `bench/` qui lit `DEFAULT_CLOCK_STEP_CHANGES` ou un défaut de `bench_runner` écrit en texte, la ligne qui le lit (dont le test de `bench/prep-memoire/src/main.rs`) ; l'étape nommée `bench` de `tools/check.sh` passe sur chaque banc touché.
4. **`dev.bench.cooldown_seconds` passé à `bench-runner` sort de ce lot.** Aucune commande de l'outil ne lance un banc : le réglage est déclaré, mais les bancs lisent le repos par leur variable du côté machine (`T3DD_BENCH_COOLDOWN_SECONDS`). Deux voies, laissées au mainteneur : une commande `dev.bench.run` qui lance un banc avec les réglages `dev.bench.*` résolus (un lot à elle), ou le retrait de la déclaration. D'ici là rien ne change, et la description du réglage dit par où les bancs le lisent.
5. **La ligne de la CI de l'étape `bridge-alloc`** reste au lot de la carte graphique qui crée l'étape (amendement 18), tant que ce lot n'est pas fusionné.

