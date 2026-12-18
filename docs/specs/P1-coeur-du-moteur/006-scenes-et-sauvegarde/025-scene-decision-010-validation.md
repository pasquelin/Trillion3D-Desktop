# scene — amendement 10
Index : [scene.md](001-scene-sommaire-et-validation.md) · [amendements](../../P1/006-monde/README.md)

**Amendement 10 (2026-11-23, validé par DEC-233)** : ce que l'écriture de L2 (document, identités, index) a précisé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | le nom d'un objet est rangé dans le texte du document (décalage et longueur), pas comme `NameId` du processus : un nom d'objet n'a pas à vivre plus longtemps que son document, et un nom long ne fait pas échouer l'ouverture | §6 |
| 2 | codes ajoutés au §9 : `scene.object_stale` (poignée d'un objet retiré), `scene.object_not_found`, `scene.hierarchy_cycle` (un parent qui ferait un cycle est refusé ; à la lecture, le lien est cassé et signalé `scene.value_invalid`) | §9 |
| 3 | `ObjectRef::parse` rend `base.text_invalid` (une erreur de texte du socle), pas un `SceneError` | §4 |
| 4 | tant que `StorageBackend` n'est pas à `t3dd_command`, l'index lit les fichiers par un trait `DocumentFiles` que l'hôte fournit ; il passe à `StorageBackend` au lot qui le branche | §3.2, §4 |
| 5 | la révision d'un objet est un entier `u64` jusqu'à ce que `t3dd_command` porte `Revision` et `DocumentId` (amendement 2) | §4 |
| 6 | les tables `[[merge_conflict]]` placées après le dernier objet sont données au récepteur par un crochet `RecordSink::trailer` du lecteur d'enregistrements ; L2 écrit ce crochet dans `src/format/records.rs` (exception à la propriété de L1, déjà fusionné) et ne relit pas le fichier par la syntaxe | §3.4, §14 |
| 7 | un objet sans nom apparaît dans un chemin lisible par son identité ; le chemin stable d'un élément d'écran s'écrit « identité du document/identité/… » ; quand aucune clé d'ordre ne tient entre deux frères, la nouvelle est égale à la suivante et l'identité départage | §3.3, §3.22.2 |

