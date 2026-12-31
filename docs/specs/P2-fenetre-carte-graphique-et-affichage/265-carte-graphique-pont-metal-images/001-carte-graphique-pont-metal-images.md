# 265 — `metal-pont-images`

- **Famille** : P2
- **État** : FAIT
- **Ce que c'est** : P2

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P2-fenetre-carte-graphique-et-affichage/000-presentation-du-chantier/002-table-des-lots.md`

- **Ordre** : 3
- **Lot** : `metal-pont-images` (neuf : `010-carte-graphique/001-gpu-sommaire-et-validation.md` l'ancien texte `017-le-nombre-d-images-baisse-ou-remonte-par-configure-sous` (archive) ligne 4, s'il est validé après la fusion de `metal-pont-surface` ; `LayerDesc::images` admis à `configure` au plus au nombre de la création, gardé par `recreate` ; court, avant `metal-L1` et avant `metal-pont-image-cible`, sans `unsafe` neuf, par exception dans les fichiers de `metal-pont-surface`)
- **Chantier** : P2
- **Ce qu'il attend** : `metal-pont-surface` fusionné
- **État** : **fusionné le 2026-12-04 (`d5b39a3b1`)** : relecture complète en trois tours (plafond, les dernières corrections faibles relues par le conducteur), conformité finale prête (ses trois mineurs corrigés à `0733126cd`, relus), contrôle complet passé sur `669463d6a` ; le `[à vérifier]` de l'ancien texte `017-le-nombre-d-images-baisse-ou-remonte-par-configure-sous` (archive) ligne 1 levé sur la machine de mesure (baisser `maximumDrawableCount` de 3 à 2, trois images prises : ni erreur ni attente) ; avant : pas lancé ; une place de frontière (DEC-242) ; critère de fin : `layer_images_lower_and_rise_at_configure`

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans l'ancien suivi des lots (archive))
