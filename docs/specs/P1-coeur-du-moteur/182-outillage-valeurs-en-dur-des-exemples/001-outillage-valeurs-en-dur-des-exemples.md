# 182 — `levee-exemples`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : les exemples tiennent la règle n°4 (008-modules-et-compilation/001-workspace-sommaire-et-validation.md amendement [`023-retouches-de-levee-tooling-nombres-en-dur`](../008-modules-et-compilation/amendements/023-retouches-de-levee-tooling-nombres-en-dur.md) point 2) : les dix refus de

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `levee-exemples`
- **Contenu** : **les exemples tiennent la règle n°4** (`008-modules-et-compilation/001-workspace-sommaire-et-validation.md` amendement [`023-retouches-de-levee-tooling-nombres-en-dur`](../008-modules-et-compilation/amendements/023-retouches-de-levee-tooling-nombres-en-dur.md) point 2) : les dix refus de `examples/p0-profilage/src/main.rs` levés (cinq par une phrase ; la pause de 10 ms en option du programme ; quatre défauts de la ligne de commande déclarés) ; `examples/*/src` entre au défaut de `dev.hardcoded.paths` ; **et les bancs neufs** (`008-modules-et-compilation/001-workspace-sommaire-et-validation.md` amendement [`025-nombres-en-dur-des-bancs-reponse-du-mainteneur`](../008-modules-et-compilation/amendements/025-nombres-en-dur-des-bancs-reponse-du-mainteneur.md), DEC-254) : `bench/*/src` et `bench/*/*/src` entrent au défaut ; le réglage neuf `dev.hardcoded.excluded_paths` nomme les seize bancs préparatoires, un chemin absent y est un refus, et un essai tient la liste fermée
- **Fichiers possédés** : `examples/p0-profilage/src/main.rs` ; le défaut dans `xtask/src/settings.rs`, le manuel ; `tools/hardcoded` ou `xtask` pour le réglage neuf et son essai ; `docs/help/en/tools/workspace-tools.md`
- **Dépend de** : `levee-tooling` fusionné
- **Critère de fin** : `tools/check.sh hardcoded` : zéro refus, les exemples compris
- **Tests et bancs portés** : **pas lancé**

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans l'ancien suivi des lots (archive))
