# Ce que `commandes-L1` a précisé

Spec : [`001-commandes-sommaire-et-validation.md`](../001-commandes-sommaire-et-validation.md) · amendement 3 de cette spec.

**Précision (2026-11-23, validé par DEC-233)** : ce que le lot `commandes-L1` a précisé. Le statut et
le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | le réexport des macros (amendement [`002-les-macros-de-t3dd-command-macros-reexportees-par-t3dd`](002-les-macros-de-t3dd-command-macros-reexportees-par-t3dd.md)) est écrit par `commandes-L2`, qui ajoute la dépendance à `t3dd_command_macros` et le `pub use` | §14 |
| 2 | la confiance d'un texte (`untrusted`, `trusted`) et le genre « chemin » d'un argument se lisent dans la réflexion : `FieldFlags::UNTRUSTED`, `TRUSTED` et `PATH` (`ecs.md` amendement 8), posés par la dérivation ou par un descripteur écrit à la main ; le rédacteur de schémas et la porte lisent ces drapeaux, sans liste à part dans la déclaration | §3.10, §3.18 |
| 3 | `BoundaryInput` reçoit aussi `play_limits` et `commands: &mut TrackCommands` (table d'attente, file des appels acceptés, table des actions datées, anneau du relevé, source d'identifiants, gestes), réservés à la naissance de la piste par `Registry::open_track` ; `frame-L3` le passe | §4 ; `frame.md` |
| 4 | `RegistryBuilder::new(directory, settings, host: HostFacts)` (sorte d'hôte, profil, sortie, capacités, `caller_may_wait`, graine, cadence), `freeze()` sans argument, `with_storage`, `after(&Registry)`, `add_time_base` ; la porte est `call(&self, source: &mut CallSource, request)` : l'état de chaque source (numéros, portées, liaisons, journal des arguments, clés de requête) appartient à son fil, sans verrou | §4 |
| 5 | les chemins de réglages (`persist.backup_dir`, `session.calls_file`, `job.checkpoint_dir`) vivent dans une `PathCell` (mots atomiques à verrou de séquence, au plus 4 096 octets) : la dernière valeur l'emporte, une lecture déchirée est refaite, rien n'est alloué sur la frame | §4, §9.4 |
| 6 | synonymes, mots écartés, racine et poids de la recherche sont pris au gel suivant (`command.search.synonyms` compris) | §3.13, §9 |
| 7 | les commandes `persist` s'exécutent toujours en travail de fond, quelle que soit leur phase déclarée : une écriture de fichier ne bloque jamais une frame | §3.4.1 |
| 8 | `history.list` et `history.get` se jouent au nœud 1, qui tient l'historique | §5 |
| 9 | `DocumentId`, `Revision` et `StepNumber` sont définis dans `t3dd_command` ; `t3dd_scene` les reprend (`scene.md` amendement 2) | §4 ; `scene.md` |
| 10 | `DocumentAccess::as_any_mut`, `StepSink::store`, `rollback_scope(&mut OpenDocuments)` ; `TimeBase::rate` et `TimeBase::sequence` | §3.8.2, §3.16 |
| 11 | un réglage `job.max_running` borne la table des travaux (défaut : `command.inbound_capacity`) | §9 |
| 12 | les commandes du socle sont déclarées à la main par une macro interne tant que `#[derive(Reflect)]` (`ecs-L2`) et `#[command]` (`commandes-L2`) ne sont pas fusionnés ; `commandes-L2` les réécrit avec elles | §14 |
