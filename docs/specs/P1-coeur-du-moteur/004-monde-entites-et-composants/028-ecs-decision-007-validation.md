# ecs — amendement 7
Index : [ecs.md](001-ecs-sommaire-et-validation.md) · [amendements](../../P1/004-core-modele-objet/README.md)

**Amendement 7 (2026-11-23, validé par DEC-233)** : ce que le lot `ecs-L3` (le monde) a précisé. Le
statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | fichiers : `EcsError` dans `src/registry/error.rs`, `EcsRules` et `EcsFacts` dans `src/registry/rules.rs`, `World` dans `src/entity/world.rs` ; les lots suivants ajoutent leurs champs à `World` et `WorldCells` et leurs variantes à `EcsError` par des correctifs de L3 (§14) | §14 |
| 2 | variantes d'`EcsError` : `WrongType`, `NoSuchRow`, `DuplicateComponent`, `DuplicateType`, `DeclarationRefused`, `TooManyTypes`, `CellKeyOutOfRange`, `NotToggle`, `NotRelation` ; `ModuleAbsent` porte un `NameKey` ; `AccessConflict` vient avec L6 (son code appartient à `t3dd_tasks`). Le gel refuse un commutateur ou un type `predicted` sur un magasin par clé, et une seconde clé de groupe dans un archétype | §4, §9 |
| 3 | `read_reflected` prend le magasin en exclusif le temps de la lecture (`atomic_refcell` n'imbrique pas deux emprunts dans une valeur rendue) ; `fingerprint`, `fingerprint_components`, `status` et `trim` rendent un `Result` (`Busy` si une cellule est empruntée) | §4 |
| 4 | `AppliedFrom::Immediate` pour un changement fait tout de suite (`create_now`…) ; `add_structure_observer` est public ; `BatchOrigin` est défini dès L3 | §3.19, §4 |
| 5 | un groupe par clé garde la liste de ses blocs, non une plage : un groupe qui grandit ne déplace aucune ligne, et l'ordre ne dépend pas de la taille des blocs | §3.18 |
| 6 | les commutateurs vivent dans le bloc, sous la porte interne du stockage : le bit appartient au bloc qu'on emprunte | §10 |
| 7 | `CellKey64` et `CellKey128` sont deux types publics, toujours compilés, avec `widen` et `try_narrow` ; `CellKey` est l'alias que l'option `cell-key-128` choisit | §3.22 |
| 8 | types définis par L3 : `MachineId(u32)` ; `WorldSeed([low, high])`, valeur simple que L5 fait ressource ; `ObjectLink` décrit comme une structure de deux `StableId` ; `AssetHandle` décrit comme un entier opaque de 64 bits, jamais enregistré | §3.20, §4 |
| 9 | la version d'un type, à côté de son compteur d'emprunt (§3.6), est une case `AtomicU64` de la cellule de chaque magasin, ajoutée par L4 par un correctif de L3 | §3.6 |
| 10 | API publique de L3 en plus : `create_reserved_now`, `cancel_reserved`, `remove_now`, `place` et `EntityPlace`, `has`, `contains`, `is_enabled` et `set_enabled_now`, `for_each_target` et `for_each_source`, `reserve_rows`, `StorageShare::{blocks, groups, rows, entity_at}`, `StoreRead::{block, block_mut}`, `ReflectedValues`, `BundleValue` et `BundleVisitor` | §4 |
| 11 | les blocs du monde sont comptés dans leurs comptes mémoire (`ecs.storage`…) dès L3 : par le chemin compté de `t3dd_alloc` s'il en a un pour des blocs, sinon par les fonctions de comptage que `t3dd_alloc` rend publiques (`core.md` amendement 19) | §3.22.8, §9 |

