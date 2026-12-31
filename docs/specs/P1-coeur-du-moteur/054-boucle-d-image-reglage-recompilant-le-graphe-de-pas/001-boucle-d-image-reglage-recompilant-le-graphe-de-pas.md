# 054 — `reglages-graphe-de-pas`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : une nouvelle valeur d'un réglage partagé à cible step_graph recompile le graphe de pas : a

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `reglages-graphe-de-pas` (créé par le conducteur le 2026-12-10, conformité d'`ecs-L7d` ; `004-monde-entites-et-composants` 53.3, `004-monde-entites-et-composants` 27.2, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`)
- **Contenu** : **une nouvelle valeur d'un réglage partagé à cible `step_graph` recompile le graphe de pas** : aujourd'hui `ecs.spatial.depth_passes` (et `ecs.authority.*`) changés sur un hôte en marche ne sont vus ni par `take_changed_sets` ni par `pending_reloads` ; le service des réglages expose les valeurs partagées qui attendent un rechargement de cette cible, le nœud S3 les lit, recompile, puis accuse `Reloaded` une fois les graphes en vigueur ; amendements de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` et d'`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` à son départ
- **Fichiers possédés** : à fixer à son départ par amendement (`t3dd_settings`, `crates/t3dd_module/src/host/serve.rs`, ses essais)
- **Dépend de** : `ecs-L7d` fusionné (fait)
- **Critère de fin** : ses tests ; `tools/check.sh`
- **Tests et bancs portés** : `ecs.spatial.depth_passes` écrit sur un hôte en marche : le graphe suivant compte le nouveau nombre de nœuds ; même essai pour un réglage `ecs.authority.*` ; **fusionné le 2026-12-10** : `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` 39, `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` 55 et `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` 51 (validés par le conducteur), trois tours de relecture complète, conformité finale et ses retouches, `tools/check.sh` passé en entier ; défaut en plus corrigé : la façade jetait une recette renouvelée ; les mondes non principaux portés par `mondes-graphe-de-pas`

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans l'ancien suivi des lots (archive))
