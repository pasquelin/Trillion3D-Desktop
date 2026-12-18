# ecs — amendement 81
Index : [ecs.md](001-ecs-sommaire-et-validation.md)

**Amendement 81, « Une ligne d'une colonne détachée déplacée vers une autre, jamais jetée »** — brouillon, à valider par l'agent qui conduit (DEC-233). (2026-12-17 ; écrit par l'implémenteur de `lot/scene-L6`, pour la fin d'un « enregistrer sous » suivi, `scene.md` amendement 28 point 28 ; numéro vérifié libre le 2026-12-17 sur `develop`, sur toutes les branches locales et dans les arbres de travail : 79 est pris par `lot/ecs-L8b`, 80 par `lot/scene-L5`.) Rien n'est retiré.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | **Le besoin.** À la fin d'un « enregistrer sous » que la session suit, la scène retire de la copie les valeurs des objets changés depuis la copie, à la frontière de la piste d'édition. `DetachedColumn::swap_remove` jette la valeur retirée : ses tampons (textes, listes) sont libérés dans l'image, un coût qui suit le nombre d'objets changés | §3.8 (la colonne détachée) |
| 2 | **`DetachedColumn::swap_remove_into(&mut self, row, dest: &mut dyn DetachedColumn) -> Result<(), EcsError>`** : retire `row` comme `swap_remove` (la dernière ligne prend sa place) et **déplace** sa valeur à la fin de `dest`, une colonne du même type, sans la jeter ; ses tampons partent avec `dest`, que l'appelant libère où il veut (un travail de fond). `WrongType` pour une colonne d'un autre type, `NoSuchRow` hors des lignes, `Full` au-delà d'un rang de 32 bits ; rien n'est déplacé sur un refus. Une seule écriture, sur `DetachedVec<T>` par `take_row`, comme le monde prend ses lignes | `crates/t3dd_ecs/src/registry/detached.rs` |
| 3 | **Essai** `a_row_removed_into_another_column_is_moved_not_freed` : une valeur à tampon déplacée ne libère ni n'alloue rien (compteur d'allocations), la dernière ligne prend sa place, une colonne d'un autre type est refusée sans rien déplacer | `detached.rs` |
| 4 | **Lot.** Écrit dans `lot/scene-L6` (exception de fichier pour `detached.rs`, à accorder par l'agent qui conduit), qui l'emploie (`Document::take_renewed`, `RemovedRows`) | §14 |
