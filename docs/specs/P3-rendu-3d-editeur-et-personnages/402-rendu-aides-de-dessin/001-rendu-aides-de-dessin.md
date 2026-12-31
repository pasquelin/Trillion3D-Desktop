# 402 — `rendu-aides`

- **Famille** : P3
- **État** : FAIT (fusionné le 2026-12-23)
- **Ce que c'est** : les dessins d'aide et la grille analytique

## La ligne du plan, telle qu'écrite

Source :
- `docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/011-decoupage-en-lots.md` (table, lot `rendu-aides`)
- `docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/013-editeur-decoupage-en-lots.md` (pas 9 : `editeur-vue-rendu` attend `rendu-aides`)

- **Lot** : `rendu-aides`
- **Contenu** : les dessins d'aide (§3.18) et la grille analytique ; commandes `render.helpers.add`, `render.helpers.clear`
- **Fichiers possédés** : `R/src/helpers/**`, `R/shaders/helpers.slang`, `R/shaders/grid.slang`, `R/tests/helpers.rs`
- **Lignes hors de ses fichiers (coutures)** : `R/src/lib.rs` ; `R/src/view/sections.rs` (section `Helpers`) ; `R/src/commands/mod.rs`, `R/src/settings/mod.rs` ; manifeste ; manuel
- **Dépend de** : `rendu-L2`
- **Critère de fin** : `unchanged_helper_batch_keeps_its_tape` ; la grille capturée égale à celle de la vue provisoire de l'éditeur (DEC-284)
- **Débloque** : la spec 246 du plan (`editeur-vue-rendu`)

## Attend

- Aucune question au mainteneur n'est citée pour ce lot.
- `rendu-L2` doit être fusionné : il n'a pas de dossier propre dans ce plan (il fait peut-être partie de la spec 240) : à vérifier au départ.

## Précisions de réalisation

- La commande qui dépose un lot se nomme `render.helpers.add`, face à `render.helpers.clear`. Le nom prévu
  finissait par `draw`, qui n'est pas dans la liste fermée des verbes (`t3dd_command::grammar::VERBS`).
  Les arguments et le résultat restent les mêmes.
- Une grille ajoutée par une commande prend ses autres mesures dans `render.helpers.grid_*`.
- Les choix du dessin sont dans `014-rendu-de-la-scene`, §3.18.
- Le lot branche aussi les aides dans l'éditeur (consigne du 2026-12-23) : grille, axes, contour et
  poignées, prises à la souris. La vue provisoire reste, avec les cas de `009-editeur` §3.10.
- `the_grid_of_the_engine_is_that_of_this_view` compare la grille à celle de la vue provisoire.
  `the_grid_of_the_card_is_that_of_the_processor` compare la carte au même calcul.
- Les essais du rendu vivent dans `R/src/module/helper_tests.rs` et
  `R/src/module/sealed_tests/helpers.rs`, pas dans `R/tests/helpers.rs` : leur banc est privé à la crate.

## Rapport

**2026-12-23.** Le moteur dessine la grille du sol, les axes, le contour de l'objet choisi et les poignées dans
la vue 3D de l'éditeur.

- **Relecture complète** : faite par un agent neuf. L'agent qui conduit a relu sa dernière correction, la marge
  de profondeur en vue orthographique.
- **GitHub** : macOS, Linux et Windows verts sur la tête relue.
- **Carte graphique** : 134 essais de dessin réussis (`sealed-draw`), aucun échec.
- **Réunion avec `develop`** : `clippy` vert ; 1 296 essais réussis dans `t3dd_editor`, `t3dd_renderer` et
  `t3dd_present` ; format, conformité et valeurs en dur verts.
- **Essai à l'œil** : l'éditeur ouvert montre la grille, les axes, le contour et les flèches.
- **Pas essayé à la main** : tirer une poignée avec la souris. Seuls les essais automatiques le couvrent.
- **Des valeurs trop grandes sont refusées, 2026-12-29 (demande 258)** : `render.helpers.add` refuse une coordonnée
  au-delà de 10¹² mètres et une largeur au-delà de 65 504. Le refus nomme l'aide, le champ et la borne. Au-delà, les
  réels de 32 et de 16 bits de la carte débordent. Une aide que le moteur pose lui-même garde une largeur finie :
  au-delà de 65 504, elle est dessinée à 65 504. Une poignée d'un objet de la taille d'une planète reste ainsi visible.
- **Des poignées non dessinées ne se prennent pas, 2026-12-28 (demande 259)** : le rendu dit si une sortie dessine
  ses aides (`RenderModule::draws_helpers`). La souris ne prend une poignée du moteur qu'à cette condition. Si la
  carte refuse le shader des aides, le processeur dessine la vue avec ses poignées, et la vue dit pourquoi.
