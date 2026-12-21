# 074 — `ecs-L9`

- **Famille** : P1
- **État** : PAS FAIT
- **Ce que c'est** : six bancs (dont, DEC-136, bench/ecs-structure sur des lots du jeu de lignes de 16 octets à

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `ecs-L9`
- **Contenu** : six bancs (dont, DEC-136, `bench/ecs-structure` sur des lots du jeu de lignes de 16 octets à plusieurs centaines) ; seconde passe : extraction de 10⁵ entités ; témoin du bit sale ; **troisième passe (demandes d'`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`)** : arbre d'interface de 10 000 éléments (publié) ; **`004-monde-entites-et-composants` 29.1** : `bench/ecs-hierarchie` gagne une troisième charge, « édition » (une racine de 10⁵ enfants, 10³ créations et destructions par pas en lot et une par une, des sous-arbres de 20 nœuds déplacés) : ce que paient le gardien et le pas suivant ; elle donne la mesure d'`ecs.spatial.page_merge_fill` ; **`bench/ecs-hierarchie` après la réécriture d'`ecs-L7`** (2026-11-27) : la charge « édition » (une feuille ajoutée et retirée sous une racine large, un sous-arbre déplacé, une chaîne créée en un lot), en temps et en cases déplacées ; `ecs.spatial.page_merge_fill` et `ecs.spatial.spare_pages` ; les coûts mesurés au démarrage sur la série qui parcourt les pages
- **Fichiers possédés** : `bench/ecs-scaling/**`, `ecs-structure/**`, `ecs-changement/**`, `ecs-hierarchie/**`, `reflect/**`, `macros-expansion/**`
- **Dépend de** : `ecs-L8`
- **Critère de fin** : **C-4 mesuré** ; seuils de §12
- **Tests et bancs portés** : bancs, agent de mesures

## Rapport

(à écrire à la fusion : relecture complète, conformité, `tools/check.sh`)
