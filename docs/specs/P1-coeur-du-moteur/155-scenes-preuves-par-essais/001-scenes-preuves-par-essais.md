# 155 — `scene-preuves`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : des preuves seulement, sur du code fusionné : cinq des douze essais que la table des défau

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `scene-preuves` (neuf, 2026-11-30 ; contrôle des specs, rapport 07 ; `006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` A21.6)
- **Contenu** : **des preuves seulement, sur du code fusionné** : cinq des douze essais que la table des défauts évités de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` (§7) cite et qui n'existaient pas, sous leur nom exact ; les aides d'essai réunies dans `tests/common/` ; aucun fichier de `src/`
- **Fichiers possédés** : `crates/t3dd_scene/tests/{compose,identity,format,migrate,diff}.rs`, `crates/t3dd_scene/tests/common/{documents,files,types,mod}.rs`
- **Dépend de** : aucun (code fusionné)
- **Critère de fin** : idem
- **Tests et bancs portés** : `rename_keeps_links` (OBJ-R29), `default_change_does_not_change_documents` (OBJ-R25), `move_keeps_file` (OBJ-R30), `newer_block_opens_rest` et `format_too_new_is_refused_cleanly` (OBJ-R27), chacun vu rouge sur sa faute posée ; **écrit** (`836f3799`), relecture complète : un tour, propre ; quatre essais durcis et aides réunies (`e0505f9a`) ; conformité finale : 1 majeur, 4 mineurs, levés (`71a75eab`) ; tête `36fb4829`, contrôle complet lancé le 2026-11-30 ; **restent hors du lot**, confiés par `006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` A21.5 (brouillon) : sept essais à `scene-L4`, `L5`, `L6`, `L7` ; à écrire par l'architecte : un essai du renommage pendant la session (l'index bâti avant) à `scene-L4`, un essai du rafraîchissement des indications de chemin à `scene-L6`, les deux versions dans l'événement `scene.type_version_too_new` à `scene-L7`, et la contradiction entre `006-scenes-et-sauvegarde/003-architecture-format-et-migration.md` A11.1 et le §3.5 pour un bloc plus récent que le code ; **FUSIONNÉ le 2026-11-30 à 14 h 11 (`981d28e1`)** : contrôle complet passé sur `36fb4829` (17 étapes), le code fusionné est celui qui a été contrôlé, conformité du dépôt : 0 erreur, 1 814 fichiers

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans l'ancien suivi des lots (archive))
