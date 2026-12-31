# 077 — `ecs-L12`

- **Famille** : P1
- **État** : FAIT (fusionné le 2026-12-21)
- **Ce que c'est** : la fenêtre de rangs : un paramètre restreint, à son plan, la première requête de son nœud 

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `ecs-L12` (`004-monde-entites-et-composants` 28.1, 2026-11-27)
- **Contenu** : **la fenêtre de rangs** : un paramètre restreint, à son plan, la première requête de son nœud à une plage de rangs dans l'ordre de la requête ; le nœud ne planifie que les blocs touchés et chaque tâche reçoit sa plage, lignes coupées comprises ; rien par entité, les lignes hors de la fenêtre ne sont plus visitées ; signatures par amendement à son départ
- **Fichiers possédés** : à fixer à son départ (`src/stage/need.rs`, `src/query/**`, `src/storage/**`, `tests/l12_*.rs`)
- **Dépend de** : `ecs-L8` ; `ecs-L7c` (mêmes fichiers) ; avant `ecs-L10`
- **Critère de fin** : ses tests ; aucune allocation en régime établi ; `tools/check.sh`
- **Tests et bancs portés** : `narrowed_rows_same_any_chunk_size_and_cut`

## Rapport

Lot `ecs-L12`, fusionné le 2026-12-21.

- **Fait** : la première requête d'un système se restreint à une fenêtre de rangs ; seuls les blocs touchés sont planifiés ; l'ordre est celui de la requête sur toute machine.
- **Relecture complète et conformité** : 1 tour, deux relecteurs : l'ordre des changements dépendait de la taille des blocs, le parcours sans fenêtre payait un test par bloc. Corrigés. Le gain sans fenêtre n'est pas mesuré.
- **Contrôle complet des lots réunis du 2026-12-21 (nuit)** : toutes les étapes passent ; quatre essais ou listes corrigés à la réunion, puis relancés.
