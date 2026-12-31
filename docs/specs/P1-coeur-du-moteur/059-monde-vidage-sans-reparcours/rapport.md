# RAPPORT — 059 `ecs-vidage-sans-colonnes`

| | |
|---|---|
| **Spec** | 059 (`001-monde-vidage-sans-reparcours.md`) |
| **Date** | 2026-12-19 |
| **Commit** | 11a92f8bf, fusionné dans `develop` par 83fa518a1 (branche `lot/ecs-vidage-sans-colonnes`) |
| **Machine de mesure** | aucune : aucun banc n'a tourné |

## 1. Résumé

- Le vidage de S5 ne reparcourt plus un magasin que les nœuds ont déjà vidé.
- Le vidage des colonnes reste entier là où la mémoire ne revient jamais au système.
- S5 lit le nombre de magasins finis par les nœuds, pas la demande seule.
- Si un nœud n'a pas fini son magasin dans ce lot, le vidage parcourt lui-même chaque magasin, une fois.
- Aucun chiffre mesuré n'est publié.
- Le contrôle complet (`tools/check.sh`) passe, toutes étapes, le 2026-12-19, sur l'assemblage des cinq lots de la boucle d'image (e72a7aae2).

## 2. Ce que la spec demande et ce que le lot fait

| Point de la spec | Ce que fait le lot | Essai qui le prouve |
|---|---|---|
| Le vidage de S5 laisse les magasins que les nœuds ont vidés. | `World::trim_after_store_nodes` laisse les colonnes aux nœuds, avec une portée `ColumnTrim`. | `the_trim_after_the_nodes_walks_no_store_again` |
| S5 demande ce vidage. | Le nœud S5 de `t3dd_frame` appelle `trim_after_store_nodes`. | `a_trim_at_service_walks_each_store_once` |
| Le vidage des colonnes reste entier là où la mémoire ne revient jamais au système. | Dans ce cas, les nœuds des magasins ne tournent pas : le vidage parcourt les colonnes. | `the_trim_after_the_nodes_walks_the_columns_where_memory_never_returns`, `a_trim_at_service_walks_the_columns_where_memory_never_returns` |
| Les docs de `t3dd_ecs` disent le drapeau que pose le conducteur. | Les commentaires de `entity/world.rs` et de `deferred/nodes.rs` sont corrigés. | Relecture de la conformité. |
| Le point 31.19 de la spec du monde renvoie à la spec de la boucle. | Le renvoi est écrit. Le texte du point dit la règle du nombre de vidages finis (accord du mainteneur). | Relecture de la conformité. |
| Aucun magasin parcouru deux fois par un vidage. | Un compteur d'essai (`trim_walks`) compte les parcours de colonnes. | `the_trim_after_the_nodes_walks_no_store_again` |
| Un lot où une partie des nœuds seulement finit ne laisse aucun bloc gardé. | S5 compte les magasins finis ; le compte est incomplet, il parcourt chaque magasin. | `the_trim_after_a_lot_with_part_of_the_nodes_walks_the_columns` |
| Un essai compte les magasins parcourus par un vidage demandé à S5. | Le banc d'essai de `t3dd_frame` lance un vidage de S5 et lit le compteur. | `a_trim_at_service_walks_each_store_once` |

Fichiers du lot : `crates/t3dd_ecs/src/entity/world.rs`, `deferred/nodes.rs`, `storage/mod.rs`, `test_support.rs`, `tests/l5_world/graph.rs`, `crates/t3dd_frame/src/service/nodes.rs`, `tests/trim_at_service.rs`, les deux pages d'aide `docs/help/en/` et les renvois des specs de la boucle et du monde.

## 3. Correction tardive

- Première version : S5 lisait seulement la demande de vidage des nœuds.
- Défaut : la demande dit que le conducteur a demandé le vidage. Elle ne dit pas que les nœuds l'ont fait.
- Un lot sans les nœuds, ou un lot en échec, laissait alors des colonnes jamais vidées.
- Correction : chaque nœud note son magasin fini (`Stores::node_trims`). S5 lit ce nombre.
- Si le nombre est complet, le vidage laisse le travail aux nœuds. Sinon il parcourt chaque magasin, une fois.
- Le nombre sert un seul vidage, puis il revient à zéro.
- Essais de la correction :
  - `the_trim_after_a_lot_without_the_nodes_walks_the_columns` : un lot sans les nœuds donne un parcours entier.
  - `the_count_of_the_nodes_serves_one_trim` : un second vidage ne réutilise pas le nombre.
  - `the_trim_after_the_nodes_walks_the_columns_without_the_request` : sans demande, le vidage parcourt les colonnes.
  - `the_trim_after_a_lot_without_the_nodes_walks_the_columns` (`LotBefore::Failed`) : un lot en échec donne un parcours entier.
  - `the_trim_after_a_lot_with_part_of_the_nodes_walks_the_columns` : un lot où un seul nœud tourne donne un parcours entier.

## 4. Mesures face aux critères

| Critère de la spec | Résultat |
|---|---|
| Ses tests | écrits ; passent dans l'arbre du lot |
| Aucun magasin parcouru deux fois | prouvé par les essais du compteur ; non mesuré en temps |
| `tools/check.sh` | passe, toutes étapes, le 2026-12-19 (e72a7aae2) |

Aucun banc n'a tourné. Le rapport ne donne aucun gain en millisecondes.

## 5. Écarts

- Aucune promesse de la spec n'est retirée.
- Le texte du point 31.19 de la spec du monde change sur accord du mainteneur.

## 6. Relectures complètes

- Deux relectures sont dans l'historique (`9ac8fedd1`, `04b2129a7`). Elles ont corrigé la lecture des deux drapeaux, le contrat d'appel et un essai manquant.
- La conformité a relu le code final.

## 7. Prochaine étape proposée

Aucune pour ce lot : il est fusionné.
