# scene — amendement 6
Index : [scene.md](001-scene-sommaire-et-validation.md) · [amendements](../../P1/006-monde/README.md)

**Amendement 6 (2026-11-23, validé par DEC-233)** : ce que la relecture de L1 (tour 1) a trouvé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | entrent au §4, publics parce que les lots suivants (chargement, enregistrement, fusion, comparaison) et les tests s'en servent : `RecordReader`, `SyntaxReader`, `TreeWriter`, `ComponentWriter`, `write_source_tree`, `cut_blocks` et `Blocks`, `shard_of`, `ReadReport`, `ReadContext`, `DocumentFormat`, `DocumentClass`, `check_cell_base`, `WriteReport`, les constantes `RESERVED_*` et `KNOWN_*` | §4 |
| 2 | une table du format écrite sous une autre forme que la sienne est refusée par une erreur de grammaire (`[include]` au lieu de `[[include]]`, de même `override`, `removed`, `variant.override` ; `[[settings]]`) ; les formes en ligne (`object = [{…}]`, `include = [{…}]`, `settings = {…}`) sont lues comme les tables | §3.4 |
| 3 | un objet dont l'en-tête est invalide (`id`, `parent`, `instance_of`) est gardé en entier, composants compris, et signalé | §3.5 |
| 4 | une faute dans `load` est signalée (pas `Eager` en silence) ; deux blocs du même type dans un objet (ancien et nouveau nom) : le second est gardé et signalé ; un bloc qu'un pas d'objet ne migre pas est gardé (`MigrationMissing`) | §3.5 |
| 5 | `ScaleNumber` garde un entier quand le champ en était un, et refuse un résultat non entier | §3.5 |
| 6 | `TreeWriter::write_objects(tree, out)` écrit tout ; `write_shards(tree, outs: &mut [String])` calcule l'ordre une fois et répartit les objets par tranche ; `SyntaxEvent::DottedTable` (une clé pointée rouvre sa table) ; `MigrationError::NotAnInteger` et `ChainMissing` (code `scene.migration_failed`) ; un second bloc du même type est gardé en `KeptReason::ParseFailed` ; `[object.override]` et `[object.track]` en table simple sont refusés comme les autres tables du format | §3.4, §3.5, §4 |
| 7 | `RecordReader::read_head(text, blocks, context, sink, report)` lit aussi les objets écrits en ligne dans l'en-tête et les passe à `sink.object` ; `write_shards` rend `Result<(), SceneError>` et refuse un nombre de tranches hors des puissances de deux de 2 à 65 536 (`Unwritable::ShardCount`), bornes de `scene.file.default_shard_count`, les mêmes à la lecture ; un champ mis de côté par une migration garde son chemin ; un double de type n'est jamais migré ; les deux chemins de lecture placent un commentaire au même endroit | §3.4, §3.5, §4 |

