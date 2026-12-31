# 180 — `build-aux-bornes`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : tout réglage de build tient à ses deux bornes (008-modules-et-compilation/001-workspace-sommaire-et-validation.md amendement [`021-l-etape-build-settings-bornes-des-reglages-de-build`](../008-modules-et-compilation/amendements/021-l-etape-build-settings-bornes-des-reglages-de-build.md), corrigé par l'a

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `build-aux-bornes`
- **Contenu** : **tout réglage de build tient à ses deux bornes** (`008-modules-et-compilation/001-workspace-sommaire-et-validation.md` amendement [`021-l-etape-build-settings-bornes-des-reglages-de-build`](../008-modules-et-compilation/amendements/021-l-etape-build-settings-bornes-des-reglages-de-build.md), corrigé par §15.44) : six tests de `t3dd_ecs`, `t3dd_profiling` et `t3dd_topology` repris pour tenir à toute valeur ; la commande rejoue aussi les tests de `t3dd_reflect_macros`, qui compile un fichier de `t3dd_reflect`. Les bornes de `t3dd_reflect` ne sont plus à ce lot : `reflect-motifs-a-la-compilation` retire trois de ses quatre réglages, et le dernier ne pèse sur rien à l'exécution ; **à la fusion (2026-12-09, conducteur)** : des six essais d'abord nommés, les deux de `t3dd_profiling` et les deux de `t3dd_topology` étaient déjà repris sur `develop` (`bb0d7d584`, `c6994c3a2`), les deux de `t3dd_ecs` n'existaient plus (`2abf6706a`) ; le lot a repris le seul essai de `t3dd_ecs` qui tombait à la borne basse (`deferred/values.rs`) ; `tools/check.sh build-settings` passé
- **Fichiers possédés** : les six tests nommés ; `xtask/src/build_settings.rs` (le point 3)
- **Dépend de** : `levee-tooling` fusionné ; peut tourner en même temps que `reflect-motifs-a-la-compilation` (aucun fichier commun)
- **Critère de fin** : `tools/check.sh build-settings` passe, une fois les deux lots fusionnés ; le second fusionné le constate
- **Tests et bancs portés** : **pas lancé**

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans l'ancien suivi des lots (archive))
