# 116 — `scene-L4b`

- **Famille** : P1
- **État** : PAS FAIT
- **Ce que c'est** : ce que scene-L4 laisse, avec un porteur : (a) la projection incrémentale et les paquets ve

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `scene-L4b` (créé par le conducteur le 2026-12-08, conformité finale de `scene-L4` ; `006-scenes-et-sauvegarde/005-projection-chargement-et-enregistrement.md` A27.10)
- **Contenu** : **ce que `scene-L4` laisse, avec un porteur** : (a) la projection incrémentale et les paquets vers les autres pistes, leur boîte sortante, `scene.projection.outbox_max_bytes`, `scene.play.live_edit`, sur l'ensemble de changements de `scene-L5` ; (b) le décodage d'un fichier par plusieurs travaux en tranches de `scene.load.chunk_bytes`, et `scene.load.large_block_bytes` ; (d) le recouvrement « une tranche d'écart » du §3.11 étape 3 ; (e) les liens d'un type de lien écrits comme liens du lot, après l'amendement du format qui dit comment un document écrit un lien et sa cible ; (f) `project_cell` et `cell_projection_is_pure` (§3.22.1) ; (h) le relevé du pas d'application pour le rejeu (§3.15) ; (i) le renommage pendant la session (`006-scenes-et-sauvegarde/004-identites-compositions-et-documents.md` A21.9 : identité vérifiée à l'ouverture, entrée de l'index marquée périmée et relue par un travail de fond, par exception les seules lignes de `src/index/resolve.rs` qui le font) ; (j) **le nœud S4 posé dans la façade** : le gabarit de service, la lecture de `ServiceDemand::SCENE` dans `crates/t3dd_engine/src/run/source.rs`, l'appel de `has_pending` ; (k) `World::cancel_creation_batch` rendu par tranches sous le budget (exception dans `t3dd_ecs`, par amendement d'`004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`) ; aucun nombre en dur
- **Fichiers possédés** (fixés au départ du lot, 2027-01-01) : `crates/t3dd_scene/src/project/**`, `src/load/**`, `src/edit/projection.rs`, `src/edit/track.rs`, `src/settings/load.rs`, `src/index/resolve.rs` et `src/index/mod.rs` (l'ouverture par l'identité), `src/test_support.rs`, `tests/project.rs`, `tests/load.rs`, `tests/compose.rs` (l'essai du renommage), `src/document/**` (`absorb.rs`, la réunion des tranches), `src/compose/resolve.rs` (l'écart d'une cellule), `crates/t3dd_ecs/src/deferred/batch.rs` (le lot de création y vit, et non dans `entity/world.rs`), ses lignes d'export, `src/fingerprint/mod.rs` et `tests/l5_world/batches.rs`, `crates/t3dd_frame/src/service/template.rs` et `service/mod.rs` (le nœud qu'une crate ajoute), `crates/t3dd_engine/src/run/source.rs`, `run/start.rs`, `run/mod.rs`, `boot/mod.rs` (la pose du nœud), `crates/t3dd_tasks/src/participant/context.rs` et `tests/l4_jobs.rs` (qui lit un gros bloc), `docs/help/en/world/scene-loading.md`, `docs/help/en/world/deferred-changes.md`
- **Dépend de** : `scene-L4` fusionné ; `scene-L5` pour (a) ; `facade-fil-principal` fusionné pour (j)
- **Critère de fin** : ses tests ; aucune allocation en régime établi ; `tools/check.sh`
- **Tests et bancs portés** : `cell_projection_is_pure`, `decode_steps_yield_between_blocks`, `rename_during_session_keeps_links`, un essai du nœud S4 posé par la façade (un ajout qui se projette sans appel d'essai), un essai d'un lot de création rendu par tranches

## Rapport

Le lot n'est pas fini : les points (a) et (e) restent. Sa ligne reste dans la table.

### Relevé de départ

- `scene-L4`, `scene-L5` et `facade-fil-principal` sont fusionnés.
- `scene-L7` ne l'est pas : aucune commande de la scène n'existe, aucun hôte du jeu ne donne un `SceneService`.
- Avant ce lot, aucun nœud S4 n'était posé, `ServiceDemand::SCENE` n'était lu nulle part, et aucun des quatre réglages n'était déclaré.

### Point par point

Les choix et leurs sources sont dans `006-scenes-et-sauvegarde/005-projection-chargement-et-enregistrement.md` A27.17.

| Point | État | Essais |
|---|---|---|
| (a) paquets vers les autres pistes | **à faire** | — |
| (b) décodage par tranches | fait | `decode_steps_yield_between_blocks`, `slices_give_the_document_of_a_reading_in_one_piece`, `slices_never_hold_two_shard_files`, `a_loading_without_helpers_reads_each_block_once_in_its_place`, `only_a_frame_worker_leaves_long_steps_to_the_service`, `a_waiting_loading_never_turns_the_job_of_a_large_block_away` |
| (d) une tranche d'écart | fait | `the_filling_follows_the_reservation_one_slice_behind`, `a_filling_that_panics_says_it_ended` |
| (e) liens d'un type de lien | **à faire** | — |
| (f) cellule pure | fait | `cell_projection_is_pure` |
| (h) relevé du pas d'application | fait pour l'écriture ; la lecture vient avec le rejeu | `each_slice_is_recorded_with_its_step` |
| (i) renommage pendant la session | fait | `rename_during_session_keeps_links` |
| (j) nœud S4 posé par la façade | fait | `an_addition_is_projected_by_the_node_the_facade_lays`, `the_work_of_a_node_of_the_program_asks_its_lot` |
| (k) lot de création rendu par tranches | fait | `a_cancelled_batch_gives_its_handles_back_by_slices`, `a_cancelled_batch_goes_back_by_slices` |

### Ce qui reste, et pourquoi

- **(a)** Un paquet voyage comme une suite interne, `scene.projection.set`, et une cible s'ajoute par `scene.projection.add` (`006-editions-annulation-et-reglages-de-scene.md` §3.15). Ces deux commandes sont à `scene-L7`. Sans elles, une boîte sortante ne se vide jamais : ce serait du code que rien n'appelle. Ce qui sert déjà : `Projection` (`src/edit/projection.rs`) possède les valeurs qu'elle porte, et s'applique à tout monde par sa carte. Il manque l'envoi, la borne `scene.projection.outbox_max_bytes`, la reprojection depuis un instantané et `scene.play.live_edit`.
- **(e)** Le format ne dit pas comment un document écrit un lien et sa cible. Forme proposée, à valider avant le code : `target = "<identité>"` et les champs de la valeur, pour un type à une cible ; `links = [{ target = "<identité>", … }]`, pour un type à plusieurs cibles. Elle touche la lecture, l'écriture, les surcharges, la comparaison et la fusion. D'ici là, un tel composant est compté et laissé hors du plan (A27.6).

### Essais vus rouges

Chaque faute ci-dessous a été posée sur une branche temporaire, supprimée depuis. L'essai a échoué sur le contrôle Linux.

| Faute posée | Essai qui échoue |
|---|---|
| le lot de création annulé rendu d'un bloc | `a_cancelled_batch_gives_its_handles_back_by_slices`, `a_cancelled_batch_goes_back_by_slices` |
| une tranche qui cède encore après son dernier bloc | `decode_steps_yield_between_blocks` |
| le rapport perdu pour une tranche prise, compté deux fois pour une tranche relue | `slices_give_the_document_of_a_reading_in_one_piece`, `slices_never_hold_two_shard_files` |
| l'entrée périmée de l'index gardée | `rename_during_session_keeps_links` |
| l'écart d'une cellule oublié | `cell_projection_is_pure` |
| le remplissage lancé quand toutes les poignées sont réservées | `the_filling_follows_the_reservation_one_slice_behind` |
| la fin d'un remplissage en panique jamais dite | `a_filling_that_panics_says_it_ended` |
| un gros bloc laissé aux autres par la famille de service | `only_a_frame_worker_leaves_long_steps_to_the_service`, `decode_steps_yield_between_blocks` |
| le verrou d'un gros bloc pris par le chargement qui l'attend | `a_waiting_loading_never_turns_the_job_of_a_large_block_away` |
| les poignées relevées à la place des groupes | `each_slice_is_recorded_with_its_step` |
| la demande d'un nœud du programme oubliée | `the_work_of_a_node_of_the_program_asks_its_lot` |
| le nœud S4 absent du graphe de la piste principale | `an_addition_is_projected_by_the_node_the_facade_lays` |

### À mesurer

- `scene.load.large_block_bytes` : `bench/scene-document` B10.
- Le gain du décodage par tranches et la pointe de mémoire des tranches lues par avance : `bench/scene-document` B1 et B2.
