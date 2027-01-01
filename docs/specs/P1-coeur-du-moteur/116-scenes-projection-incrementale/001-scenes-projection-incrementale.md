# 116 — `scene-L4b`

- **Famille** : P1
- **État** : PAS FAIT
- **Ce que c'est** : ce que scene-L4 laisse, avec un porteur : (a) la projection incrémentale et les paquets ve

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `scene-L4b` (créé par le conducteur le 2026-12-08, conformité finale de `scene-L4` ; `006-scenes-et-sauvegarde/005-projection-chargement-et-enregistrement.md` A27.10)
- **Contenu** : **ce que `scene-L4` laisse, avec un porteur** : (a) la projection incrémentale et les paquets vers les autres pistes, leur boîte sortante, `scene.projection.outbox_max_bytes`, `scene.play.live_edit`, sur l'ensemble de changements de `scene-L5` ; (b) le décodage d'un fichier par plusieurs travaux en tranches de `scene.load.chunk_bytes`, et `scene.load.large_block_bytes` ; (d) le recouvrement « une tranche d'écart » du §3.11 étape 3 ; (e) les liens d'un type de lien écrits comme liens du lot, après l'amendement du format qui dit comment un document écrit un lien et sa cible ; (f) `project_cell` et `cell_projection_is_pure` (§3.22.1) ; (h) le relevé du pas d'application pour le rejeu (§3.15) ; (i) le renommage pendant la session (`006-scenes-et-sauvegarde/004-identites-compositions-et-documents.md` A21.9 : identité vérifiée à l'ouverture, entrée de l'index marquée périmée et relue par un travail de fond, par exception les seules lignes de `src/index/resolve.rs` qui le font) ; (j) **le nœud S4 posé dans la façade** : le gabarit de service, la lecture de `ServiceDemand::SCENE` dans `crates/t3dd_engine/src/run/source.rs`, l'appel de `has_pending` ; (k) `World::cancel_creation_batch` rendu par tranches sous le budget (exception dans `t3dd_ecs`, par amendement d'`004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`) ; aucun nombre en dur
- **Fichiers possédés** (fixés au départ du lot, 2027-01-01) : `crates/t3dd_scene/src/project/**`, `src/load/**`, `src/edit/projection.rs`, `src/edit/track.rs`, `src/settings/load.rs`, `src/index/resolve.rs` et `src/index/mod.rs` (l'ouverture par l'identité), `src/test_support.rs`, `tests/project.rs`, `tests/load.rs`, `tests/compose.rs` (l'essai du renommage), `crates/t3dd_ecs/src/deferred/batch.rs` (le lot de création y vit, et non dans `entity/world.rs`), ses lignes d'export et `tests/l5_world/batches.rs`, `crates/t3dd_frame/src/service/template.rs` et `service/mod.rs` (le nœud qu'une crate ajoute), `crates/t3dd_engine/src/run/source.rs`, `run/start.rs`, `run/mod.rs`, `boot/mod.rs` (la pose du nœud), `docs/help/en/world/scene-loading.md`, `docs/help/en/world/deferred-changes.md`
- **Dépend de** : `scene-L4` fusionné ; `scene-L5` pour (a) ; `facade-fil-principal` fusionné pour (j)
- **Critère de fin** : ses tests ; aucune allocation en régime établi ; `tools/check.sh`
- **Tests et bancs portés** : `cell_projection_is_pure`, `decode_steps_yield_between_blocks`, `rename_during_session_keeps_links`, un essai du nœud S4 posé par la façade (un ajout qui se projette sans appel d'essai), un essai d'un lot de création rendu par tranches

## Rapport

(à écrire à la fusion : relecture complète, conformité, `tools/check.sh`)
