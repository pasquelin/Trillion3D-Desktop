# 111 — `scene-L0`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : squelette : manifeste (sans t3dd_module ; hôtes du module, server compris, DEC-136), lib.r

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `scene-L0`
- **Contenu** : squelette : manifeste (sans `t3dd_module` ; hôtes du module, `server` compris, DEC-136), `lib.rs`, `state.rs`, `mod.rs` et `module.rs` vides ; seconde passe : option `engine` au manifeste, `lib.rs` déclare `merge`
- **Fichiers possédés** : `crates/t3dd_scene/Cargo.toml`, `src/lib.rs`, `src/state.rs`
- **Dépend de** : `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` validé ; `core-L1`, `L4`, `L5` (`t3dd_journal` au manifeste) ; `ecs-L1`, `ecs-L3` ; `core-L0b`
- **Critère de fin** : `tools/check.sh`
- **Tests et bancs portés** : —

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans l'ancien suivi des lots (archive))
