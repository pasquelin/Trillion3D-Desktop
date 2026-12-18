# workspace — amendement 24
Index : [workspace.md](001-workspace-sommaire-et-validation.md) · [amendements](../../P1/008-modules-et-build/README.md)

### Amendement 24 (2026-11-29, validé par DEC-233)

Ce que les retouches de `levee-tooling` ont compté (`6b599a24`). Lots : `levee-tooling`, `levee-exemples`.

1. **Le défaut final de `dev.hardcoded.paths`** : `crates/*/src`, `xtask/src`, `tools/*/src`, `bench/shared/src` (zéro refus) ; les tables du §15.12 et de `reglages.md` §9 le prennent à la fusion du lot.
2. **Les exemples** : le contrôle trouve dix refus dans `examples/p0-profilage/src/main.rs` : cinq se lèvent par une phrase, cinq demandent un choix (une pause de 10 ms à passer en option du programme ; quatre défauts de la ligne de commande à déclarer). Le lot `levee-exemples` (neuf) les lève et ajoute `examples/*/src` au défaut : un exemple est un modèle que les auteurs de jeux recopient, il tient la règle n°4 comme le moteur. Tout exemple fusionné ensuite (`examples/p1-settings-host`, `examples/p1-simulation`) passe le contrôle avec ce chemin avant sa fusion.
3. **Les bancs** : 788 refus dans les sources de seize bancs (`bench/*/src` ; aucun dans `bench/shared`), et 1 034 de plus dans leurs sous-projets (`bench/*/*/src`). Les lever est une question posée au mainteneur ; d'ici sa réponse ils restent hors du défaut, et le manuel le dit.
4. **À juger par la relecture du lot** : le test qui compare le manuel au code admet la ligne de famille `dev.bench.*` pour tout réglage de la famille ; retirer du manuel la ligne d'un réglage neuf ne le fait pas échouer.

