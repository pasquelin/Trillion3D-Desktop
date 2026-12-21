# 402 — `rendu-aides`

- **Famille** : P3
- **État** : PAS FAIT
- **Ce que c'est** : les dessins d'aide et la grille analytique

## La ligne du plan, telle qu'écrite

Source :
- `docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/011-decoupage-en-lots.md` (table, lot `rendu-aides`)
- `docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/013-editeur-decoupage-en-lots.md` (pas 9 : `editeur-vue-rendu` attend `rendu-aides`)

- **Lot** : `rendu-aides`
- **Contenu** : les dessins d'aide (§3.18) et la grille analytique ; commandes `render.helpers.draw`, `render.helpers.clear`
- **Fichiers possédés** : `R/src/helpers/**`, `R/shaders/helpers.slang`, `R/shaders/grid.slang`, `R/tests/helpers.rs`
- **Lignes hors de ses fichiers (coutures)** : `R/src/lib.rs` ; `R/src/view/sections.rs` (section `Helpers`) ; `R/src/commands/mod.rs`, `R/src/settings/mod.rs` ; manifeste ; manuel
- **Dépend de** : `rendu-L2`
- **Critère de fin** : `unchanged_helper_batch_keeps_its_tape` ; la grille capturée égale à celle de la vue provisoire de l'éditeur (DEC-284)
- **Débloque** : la spec 246 du plan (`editeur-vue-rendu`)

## Attend

- Aucune question au mainteneur n'est citée pour ce lot.
- `rendu-L2` doit être fusionné : il n'a pas de dossier propre dans ce plan (il fait peut-être partie de la spec 240) : à vérifier au départ.

## Rapport

(à écrire à la fusion : relecture complète, conformité, `tools/check.sh`)
