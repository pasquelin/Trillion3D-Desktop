# ordonnanceur — amendement 18
Index : [ordonnanceur.md](001-ordonnanceur-sommaire-et-validation.md) · [amendements](../../P1/005-core-taches-threads/README.md)

**Amendement 18 (2026-11-24, validé par DEC-233)** : ce que le tour 3 de la relecture de L3 a trouvé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | remplace le mécanisme de l'amendement 16 point 2 : « signalé » est un bit du mot du jalon, à côté de la marque de pas ; un signal le pose par un échange atomique qui vérifie la marque dans le même mot, un refus de pose l'enlève de la même façon ; `start` arme les jalons avant de publier la marque ; aucune fenêtre où un signal jeté compte pour un autre pas | §3.7, §4 |
| 2 | un emplacement compte ses signaux de jalon en vol ; `install` et `release` rendent `Busy` tant qu'il n'est pas à zéro : un signal en retard n'est jamais lu avec un autre corps | §3.7 |
| 3 | précise l'amendement 16 point 1 : l'issue d'une exécution est gardée en mots atomiques, relue avec la génération avant et après (compteur de séquence) : elle ne se perd plus quand un lecteur ancien tient une place | §4 |
| 4 | un départ armé refusé ne rend son emplacement occupé qu'après avoir écrit l'échec, la génération et la clôture | §3.7 |
| 5 | précise l'amendement 16 point 4 : un dernier lot rendu par un worker lent porte une marque ; celui qui le reprend l'exécute | §3.7 |
| 6 | précise l'amendement 17 point 2 : les compteurs de croissance de la liste d'attente et des derniers lots rendus sont visibles dans `task.status` | §4, §9 |
| 7 | le cache d'un participant ne dépasse jamais `MOST_GRAPHS` cases ; le repos ne parcourt le cache que si une installation a eu lieu depuis | §3.7 |
| 8 | (ce que les corrections ont précisé) le mot d'un jalon tient la marque du pas, le bit « signal pris » et les unités restantes ; l'armement d'un jalon se fait par un échange atomique (jamais une simple écriture), pour qu'il s'ordonne avec les échanges concurrents ; l'issue d'une exécution garde les noms des nœuds et les codes par leur numéro dans la table des noms ; un code d'utilisateur hors des listes fermées est numéroté sur le chemin d'une exécution en échec, sous le verrou de cette table (jamais en régime établi) ; L3 touche aussi `participant/scheduler.rs` (`graph_spill_growths`, `graph_tail_handoffs` de `SchedulerStatus`) et `participant/throttle.rs` ; les modèles loom du jalon vivent dans `src/graph/model_milestone.rs` | §3.7, §4, §14 |

