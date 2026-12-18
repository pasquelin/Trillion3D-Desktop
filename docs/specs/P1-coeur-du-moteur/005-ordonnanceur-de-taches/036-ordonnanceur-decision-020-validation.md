# ordonnanceur — amendement 20
Index : [ordonnanceur.md](001-ordonnanceur-sommaire-et-validation.md) · [amendements](../../P1/005-core-taches-threads/README.md)

**Amendement 20 (2026-11-24, validé par DEC-233)** : ce que la conformité de L3 a trouvé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | un port de fin reçoit toujours l'entrée de son exécution : l'enregistrement d'un port cherche une place libre en lecture partagée et ne prend en exclusif qu'une place vue libre ; la fin d'une exécution qui trouve la cellule de son port tenue relit un instant plus tard, jamais ne jette l'entrée ; un départ ne refuse pas un port bien enregistré (`UnknownPort`) pendant cet instant | §3.8 |
| 2 | le type interne d'un travail de graphe s'appelle `GraphWork` | §3.7 |
| 3 | `install` relit l'indicateur « exécution en vol » une fois la cellule tenue : un corps n'est jamais remplacé au milieu d'une exécution ; les noms des nœuds s'enregistrent avant la prise de la cellule (section exclusive courte, DEC-080) | §3.7 |
| 4 | les modèles loom appellent `arm_past` et la règle « compté avant de libérer » de la fin d'un nœud (fonction générique sur `Atomics`) au lieu de la recopier | §3.7, §12 |
| 5 | un départ armé refusé publie le code de l'erreur reçue (`task.busy`, `task.graph_unknown`…), pas toujours `task.queue_full` ; le message de `Busy` dit ses trois causes (exécution en vol, cellule tenue par un lecteur, signal encore à jouer) | §3.7, §9 |
| 6 | quand la liste des corps retirés est pleine, l'installation (et de même la libération d'un emplacement, qui retire aussi un corps) est refusée ; une place y est réservée avant de remplacer un corps (`InstallRefused`, code `task.graph_retired_full`) au lieu de lâcher le corps : la dernière référence d'un corps n'est jamais celle d'un participant | §3.7, §9 |
| 7 | l'indicateur « rendu » d'un nœud ne s'écrit que s'il est levé (une lecture avant) ; l'inscription d'une attente d'exécution porte la génération attendue (une inscription laissée par l'exécution précédente ne fait pas refuser l'attente suivante) | §3.7 |
| 8 | le code `NODE_UNBOUND`, que le type `BoundGraph` rend impossible, disparaît du §4 et du §9 | §4, §9 |
| 9 | L3 touche aussi `tests/l2_common/mod.rs` (`within` relance la panique du fil du test avec son message) ; les constantes de structure des mots (demi-mot, masques) sont nommées une fois et réutilisées (`START_SHIFT`, `HALF_MASK`) ; une conversion qui tronque est masquée ou dite voulue ; les commentaires renvoient aux amendements, jamais aux comptes rendus de relecture | §14 |

