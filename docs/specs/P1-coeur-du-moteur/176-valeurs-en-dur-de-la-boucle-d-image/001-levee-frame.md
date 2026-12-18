# 176 — `levee-frame`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : t3dd_frame : la déclaration FrameConductorSettings (19 réglages tenus) ; frame.sim.backlog

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/047-lots-lignes-de-tableau-ordonnanceur-banc.md`

- **Id** : `levee-frame`
- **Contenu** : `t3dd_frame` : la déclaration `FrameConductorSettings` (19 réglages tenus) ; `frame.sim.backlog_lots` ; le plafond à 64 ; plus de `clamp` ; les unités ; les constantes du double tampon ; `LotKind::ALL.len()` (repris de `frame-L3`) ; 15 constantes, 25 refus de structure (`frame.md` amendement 11 points 38 à 47). Il crée le module `src/settings/` (qui remplace `src/settings.rs`) et y crée vide le fichier de `frame-L6`. Taille estimée : 700 lignes. Aucun nombre en dur ; `dev.hardcoded.check` sur ses fichiers avant de rendre la main
- **Fichiers possédés** : `src/conductor/**`, `src/clock/**`, `src/clock_source/mod.rs`, `src/ring/mod.rs`, `src/track/group.rs`, `src/settings/**` (remplace `src/settings.rs`, repris de `frame-L6`), `crates/t3dd_frame/tests/l1_*.rs` (les défauts et l'unité lus des constantes, `frame.md` amendement 11 point 52 (e)), `crates/t3dd_frame/tests/l2_cases/lots.rs` (le test rendu sûr sous charge, `frame.md` amendement 11 point 53 (e)) ; `src/track/table.rs` (le seul retrait de la limite ramenée en silence, son commentaire et l'assertion à la compilation qui lie la borne déclarée à la constante de la table, `frame.md` amendement 11 point 54 (b))
- **Dépend de** : `levee-base`, `levee-settings` (constantes associées) ; **fini avant le départ de `frame-L3`**
- **Critère de fin** : idem
- **Tests et bancs portés** : tests de la crate, dont ceux du chrono dans l'étape `frame-realtime`

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans `docs/specs/000-suivi/ETAT*`)
