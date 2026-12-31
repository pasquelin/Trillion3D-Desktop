# 273 — `gpu-L4`

- **Famille** : P2
- **État** : FAIT
- **Ce que c'est** : P2

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P2-fenetre-carte-graphique-et-affichage/000-presentation-du-chantier/002-table-des-lots.md`

- **Ordre** : 6
- **Lot** : `gpu-L4`
- **Chantier** : P2
- **Ce qu'il attend** : `gpu-L3`
- **État** : **fusionné le 2026-12-04 (`8129d635e`), poussé** : relecture complète en deux zones close, conformité finale lue deux fois (`gpu-L4-code-conformite-2026-12-03.md`, puis `-2-2026-12-04.md` : prête à fusionner), contrôle complet passé ; l'ancien texte `017-le-nombre-d-images-baisse-ou-remonte-par-configure-sous` (archive) part au lot court `gpu-L4-images` ; **lancé le 2026-12-03** (arbre `.claude/worktrees/lot-gpu-L4`, de `8d3e99d4`) : les lignes 228 et 234 de l'ancien texte `010-les-quatre-arrets-de-l-auteur-de-gpu-l1` (archive) codées (`d941e6af`, relues au tour 1), puis arrêt pour la forme de la surface ; `010-carte-graphique/001-gpu-sommaire-et-validation.md` l'ancien texte `016-la-forme-de-la-surface-et-le-contrat-que-sa-realisation` (archive) (validé par DEC-233 le 2026-12-03) : les trois traits du contrat de surface, `present` qui prête l'appareil, la table des surfaces, `gpu.surface.max`, les ensembles `gpu.timing` et `gpu.metal` ; le seul chemin `copy`, `compose` et `direct` refusés par leur nom par la référence jusqu'à `gpu-L4b` ; `a_surface_refuses_another_device` dans `src/surface/present.rs` ; `010-carte-graphique/001-gpu-sommaire-et-validation.md` l'ancien texte `017-le-nombre-d-images-baisse-ou-remonte-par-configure-sous` (archive), validé par DEC-233 le 2026-12-04 pendant les corrections de la conformité finale, part au lot court `gpu-L4-images` après sa fusion : ses lignes 1, 2 et 6 à 10 (le nombre en service, `FinalStep` et `OutputLastWrite`, les coupures de la copie de la référence, le veilleur, le mode en service, les quatre modes de la référence, l'enveloppe d'essai)

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans l'ancien suivi des lots (archive))
