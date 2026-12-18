# scene — amendement 11
Index : [scene.md](001-scene-sommaire-et-validation.md) · [amendements](../../P1/006-monde/README.md)

**Amendement 11 (2026-11-23, validé par DEC-233)** : ce que le tour 1 de la relecture complète de L2 a trouvé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | remplacer par commande la valeur d'un composant retire les blocs gardés du même nom stable (une valeur invalide corrigée ne revient pas à la réouverture) et les champs inconnus rangés à l'intérieur de l'ancienne valeur ; le pas d'annulation les rend | §3.6 |
| 2 | un champ inconnu imbriqué est remis dans sa valeur par l'arbre de valeurs de L1 (`ValueTree`), sans second lecteur de texte | §3.4 |
| 3 | les tampons du document (liens, textes, blocs gardés, champs inconnus, commentaires, références) sont compactés à chaque enregistrement et dès que leur place morte dépasse leur place vivante (règle d'amortissement, comme la croissance d'un tableau) : la mémoire suit la taille du document, pas le nombre d'éditions | §6 |
| 4 | la liste des composants d'un objet est une plage d'un tableau commun du document (pas quatre couples rangés dans l'enregistrement) | §6 |
| 5 | une copie de sous-arbres est tout ou rien (types copiables et identités libres vérifiés avant toute insertion) ; une source qui descend d'une autre source n'est copiée qu'avec elle ; une copie n'a pas de `source_key` ; un sous-arbre qui contient un objet en double (lecture seule) n'est pas copié, et un objet en lecture seule ne gagne ni ne perd d'enfant | §3.8 |
| 6 | une édition garde ses tampons de travail dans le document (capacité gardée) : le budget du §6 (une allocation par pas nouveau) vaut pour la résolution d'un chemin, la copie, le retrait d'un sous-arbre et le nom libre | §6 |
| 7 | un bloc libre (objet aux clés illisibles) est réécrit à sa place, après l'objet qui le précédait : ouvrir puis enregistrer sans changement rend les mêmes octets | §3.4 |
| 8 | entre deux fichiers de même identité, un lien suit son indication de chemin quand elle désigne l'un d'eux ; sinon le premier, signalé | §3.10 |
| 9 | quand une insertion ne trouve aucune clé d'ordre entre deux frères (`Tied`, clés absentes ou égales), l'édition donne des clés neuves à la suite de frères à égalité, dans le même pas, dans l'ordre voulu ; une clé lue hors de l'alphabet `0-9A-Za-z` est gardée et signalée `scene.value_invalid` ; les clés d'ordre suivent le schéma à tête entière de longueur variable (§8) : ajouter toujours en fin ou en tête les allonge comme un logarithme | §3.8, §8 |
| 10 | un nom vide s'écrit dans un chemin par l'identité, comme un objet sans nom | §3.8 |
| 11 | l'index lit un en-tête par une fonction interne `cut_header` de `format::syntax`, écrite par L2 (exception à la propriété de L1), qui s'arrête au premier `[[object]]` : l'index ne parcourt jamais les objets | §3.10 |

