# scene — amendement 17
Index : [scene.md](001-scene-sommaire-et-validation.md) · [amendements](../../P1/006-monde/README.md)

**Amendement 17 (2026-11-24, validé par DEC-233)** : ce que l'écriture de `scene-L8` (comparaison) a précisé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | les sortes d'entrées du diff sont vingt : celles du §3 (`override_*` et `track_*` lus comme `added`, `removed`, `changed`), plus `object_key_changed`, `header_changed`, `comment_changed`, `table_changed`, pour que deux fichiers ne diffèrent jamais sans que ce soit dit | §3, §4 |
| 2 | `diff_trees` rend un compte (`DiffReport`) ; une page se demande par `DiffWindow`, tout est compté et le curseur de la page suivante est rendu | §4 |
| 3 | deux codes déclarés dans `diff::codes::ALL` : `scene.not_canonical` (neuf, celui de `check_canonical`) et `scene.conflicts_present` (déjà au §9, déclaré nulle part) | §9 |
| 4 | `deny` prend une sorte (`filled`, `unknown`, `orphaned`, `merge_conflict`) ou un code complet ; `unknown` couvre `field_unknown`, `module_missing` et `type_retired` ; `scene.parse_failed`, et `scene.not_canonical` quand `check_canonical` est demandé, échouent toujours | §9 |
| 5 | sans `engine`, seul `diff::tree` compile (§3.19) ; le reste du diff est derrière `engine` (les chemins lisibles emploient `identity::write_segment`) | §3.19, §10 |
| 6 | tant que L4 n'est pas fusionné, la comparaison d'une projection trouve l'entité par `World::find_stable` ; les composants que la projection tire des clés de l'objet (`StableIdentity`, `Name`, puis `ParentLink`) ne comptent pas comme en trop ; elle passera par les cartes de L4 quand elles existeront | §3, §14 |
| 7 | `check_canonical` passe par l'écrivain des documents (le chemin d'un enregistrement) : jusqu'à `scene.save.migrate = touched` (L6), un fichier qui garde un bloc de version ancienne est dit non canonique | §3, §9 |
| 8 | vont à L7 : la déclaration de `scene.diff`, `scene.projection.diff`, `scene.validate` et du réglage `scene.diff.max_entries` ; pour `scene.validate`, les remarques de la résolution des compositions (`Validator::document()`, puis `Validation::add_remarks`) avant `judge` ; la marque `untrusted` des textes venus du document ; `diff::codes::ALL` dans `signals_have_a_channel` ; `check_canonical` sur les scènes de l'exemple ; `document@révision` attend l'historique de L5 | §14 |

