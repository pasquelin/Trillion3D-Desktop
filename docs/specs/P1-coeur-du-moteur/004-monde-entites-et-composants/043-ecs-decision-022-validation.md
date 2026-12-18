# ecs — amendement 22
Index : [ecs.md](001-ecs-sommaire-et-validation.md) · [amendements](../../P1/004-core-modele-objet/README.md)

**Amendement 22 (2026-11-25, validé par DEC-233)** : ce que l'écriture d'`ecs-L5` a montré. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | les ressources et les événements se déclarent par un `ResourceSet` à part (`TypeRegistry::declare_resources`), pas par deux champs neufs de `ComponentSet` : les déclarations existantes (`t3dd_scene`, lots en cours) ne changent pas | §4 |
| 2 | `World` implémente `WorldRead` et `WorldAccess` dès L5 (`drain_sent_commands` en a besoin) ; `StorageReadView` reste à L8 | §14 |
| 3 | `extract` ferme la sélection par les liens `follow` seuls jusqu'à L7 (la hiérarchie), exige un lot vide, et **déplace** les valeurs en mode `Move` (jamais une copie suivie d'une destruction : à corriger à la relecture complète, DEC-080) | §3 (extraction) |
| 4 | `EcsFacts.step_nanos` : la durée nominale du pas, base du budget d'horloge d'un lot `Service` | §9 |
| 5 | le nœud de plan applique lui-même la table des entités, les magasins par clé, les liens et les identités (et, en `remote`, l'autorité et `Predicted`), qu'il relit pour les enregistrements suivants ; le nœud 3 n'écrit que le journal et les observateurs ; `on_destroy` se consulte à la destruction | §3 (application) |
| 6 | `World::set_local_machine` ; `WorldSeed([0,0])` naît avec le monde et `set_world_seed` pose la vraie graine ; `PlayersResource` et `BoundaryReadsResource` sont déclarées par le socle et insérées par le conducteur (`frame-L3`) | §3.16 |
| 7 | `ReduceInOrder` : un arbre par groupe, puis la somme des groupes et des archétypes dans l'ordre | §3 |
| 8 | `RemovedRowSink`, `RecordCheck` et `StructureObserver` exigent `Sync` (`WorldRead: Sync`) | §3.16 |
| 9 | `apply_nodes` et `trim_nodes` prennent `&FrozenTypes` ; le monde est l'entrée possédée d'un lot (`impl RunInput for World`) : `frame-L3` s'y accorde | §3, `frame.md` |
| 10 | `set_ref` prend une `ComponentKey` en plus du chemin du champ | §4 |
| 11 | l'API du différé reste interne (`add_writer(SystemId)`, `set_lanes`, `begin_writes`, `write_deferred`) jusqu'au paramètre de système de `ecs-L6`, qui la rend publique et traite les sous-passes | §14 |
| 12 | `create_n` et `insert_matching` copient côté file de valeurs ; un type qui ne se copie pas est refusé (`NotCopyable`) | §4 |
| 13 | la copie de retour en arrière de `PlayersResource` passe par `PlayerTable::copy_into` (`t3dd_command`), sans allocation (à corriger à la relecture complète : `clone_from` alloue) | §3.16 |
| 14 | les commandes envoyées par les systèmes sont drainées au nœud 1 même si leur voie est encore à l'état `WRITTEN` | §3 |
| 15 | fichiers hors de la liste d'`ecs-L5`, permis : les correctifs de L3 et L4 (`storage/**`, `registry/**`, `entity/**` dont `entity/pairs.rs` pour les liens ordonnés, `change/step.rs`, `lib.rs`, `Cargo.toml`, `tests/common/machine.rs`), le dossier `tests/l5_world/`, la dépendance de test `t3dd_topology`, la page `docs/help/en/world/deferred-changes.md` | §14 |
| 16 | `world_batch_cut_by_rows` tourne sans ordonnanceur (`apply_creation_batch` est exclusif) ; son invariance se prouve par la taille de bloc et la vitesse de la machine | §14 |
| 17 | (DEC-080, demande de `scene-L8`) lecture typée publique de l'identité stable d'une entité : `World::stable_id_of(&self, EntityHandle) -> Result<Option<StableId>, EcsError>` (place de l'entité, puis la colonne d'identités en lecture partagée ; ni emprunt exclusif, ni réflexion, ni allocation), dans `entity/world.rs` (permis par le point 15) ; écrite par `ecs-L5` pendant sa relecture complète, avec un test (identité posée, entité sans identité, entité détruite) | §3, §4 |

