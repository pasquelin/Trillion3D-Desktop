# 188 — `arret-garde-travail`

- **Famille** : P1
- **État** : PAS FAIT
- **Ce que c'est** : engine.stop garde d'abord les changements non enregistrés (le trait UnsavedKeeper du contr

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `arret-garde-travail`
- **Contenu** : `engine.stop` garde d'abord les changements non enregistrés (le trait `UnsavedKeeper` du contrat des modules, `RunningModule::keep_unsaved`), refuse l'arrêt quand la copie échoue ou dépasse sa borne (`engine.unsaved_not_kept`) ; `engine.stop {discard_unsaved}` attend l'accord d'une personne
- **Fichiers possédés** : `core.md` amendement [`024-la-facade-coupee-en-deux-lots-l7a-et-l7b`](../001-socle-du-moteur-et-reglages/amendements/024-la-facade-coupee-en-deux-lots-l7a-et-l7b.md) points 270, 271, 273, 274 et 275
- **Dépend de** : `core-L6`, `core-L7b`, `commandes-destruction-annulable` et `frame-service-par-piste` fusionnés ; `scene-L7` code le gardien du côté de la scène ; après le quatrième temps d'`entrees-L1` s'il est en cours quand il part (`crates/t3dd_module/src/contract.rs`, `src/host/mod.rs`, exceptions de `core.md` amendement [`024-la-facade-coupee-en-deux-lots-l7a-et-l7b`](../001-socle-du-moteur-et-reglages/amendements/024-la-facade-coupee-en-deux-lots-l7a-et-l7b.md) point 287), ou en le reprenant de `develop`
- **Critère de fin** : `tools/check.sh` ; `stop_keeps_unsaved_changes_first`, `stop_refused_when_the_copy_fails`, `stop_refused_when_the_copy_overruns_its_budget`, `discard_unsaved_waits_for_a_person`, `a_system_stop_keeps_what_it_can`, `edits_are_refused_while_the_stop_keeps_copies` ; ceux du point 274 (f) : le modèle `closing_never_loses_an_edit` (`loom`, ses deux fautes posées), `both_sides_refuse_then_the_next_call_passes`, `a_module_with_work_in_another_track_is_not_stopped`, `keeper_snapshots_every_track`, `a_paused_track_serves_its_snapshot`, `a_sleeping_track_is_woken_for_its_snapshot`, `a_track_that_cannot_serve_refuses_the_stop`, `stop_refused_reopens_after_close_edits` ; ceux du point 275 : `an_edit_racing_the_close_is_never_lost` (sa faute posée : la demande aux seules pistes vues modifiées), `a_stale_snapshot_request_is_ignored` ; l'ajout au décideur : la batterie B4 (48 312 suites de plus, 892 723 en tout), la vérification I9, les fautes RF17 et RF18
- **Tests et bancs portés** : points 270, 271, 273, 274 et 275 (validés par DEC-233) : en plus du point 270, `RunningModule::close_edits` au contrat, appelé avant chaque arrêt et chaque extinction (la règle à deux barrières, sans verrou), une demande d'instantané à chaque piste qui tient un document ouvert du module, portant le numéro de l'arrêt ; **il part avant tout lot de la scène qui édite un document (`scene-L5` et suivants) ne fusionne**, pour que le refus d'éteindre une scène au travail non enregistré existe dès qu'une scène peut en avoir ; ordre des lots de l'hôte (point 275, fixé le 2026-11-30) : lui d'abord, puis `hote-places-de-sortie` (qui reprend leurs lignes communes de `src/host/mod.rs` à sa fusion), puis `modules-reouverture` (qui porte le même refus pour la réouverture) ; **`core.md` amendement [`029-les-arrets-ouverts-de-core-l7b-apres-son-temps-4`](../001-socle-du-moteur-et-reglages/amendements/029-les-arrets-ouverts-de-core-l7b-apres-son-temps-4.md) point 6 (b)** : `core-L7b` accepte `engine.stop {discard_unsaved}` sans effet et sa doc le dit ; ce lot lui donne son effet et retire la phrase

## Rapport

(à écrire à la fusion : relecture complète, conformité, `tools/check.sh`)
