# 290 — `frame-accroche-entrees`

- **Famille** : P2
- **État** : FAIT (fusionné le 2026-12-23)
- **Ce que c'est** : dans crates/t3dd_frame : le point d'accroche au début du nœud 1 (BoundarySampler::sample, 

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P2-fenetre-carte-graphique-et-affichage/000-presentation-du-chantier/002-table-des-lots.md`

- **Lot** : `frame-accroche-entrees`
- **Design** : `002-boucle-d-image` A13.111 (le point d'accroche), 112 (le marqueur) et 114 (où tourne le conducteur), demandés par `011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` §13.6
- **Fichiers accordés en plus de la ligne du design** : dans `crates/t3dd_frame` : le point d'accroche au début du nœud 1 (`BoundarySampler::sample`, absent sans le module des entrées), les types `InputSinceBoundary` et `LateInputValue`, le marqueur `PacingMarker::InputSample` ; fichiers à fixer à son départ, avec l'amendement
- **État** : **pas lancé** : attend la porte de P1 (code d'une crate de P1) ; avant `frame-presentation-tardive`, `entrees-L2` et les lots de `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` qui lisent les entrées tardives ; après la fusion du quatrième temps d'`entrees-L1` (`011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` l'ancien texte `008-les-arrets-de-l-auteur-de-entrees-l1-et-de-sa-conformite` (archive) point 103 (e))

## Rapport

Lot `frame-accroche-entrees`, fusionné le 2026-12-23.

- **Fait** : le nœud 1 appelle l'échantillonneur des entrées avant tout autre travail, dans un lot qui ouvre un pas. Le conducteur pose le marqueur `InputSample`. Les entrées tardives se prêtent à un worker.
- **Contrôle** : Linux et macOS verts sur `3b94eb9dd` ; ensuite, seuls des textes ont changé. Windows n'est pas essayé.
- **Relecture complète** : deux tours, par un relecteur neuf. Elle a corrigé trois essais qui ne passaient pas la création du registre, trois valeurs en dur et des doublons.
- **Conformité** : un écart dit. Le conducteur pose le marqueur, et non l'échantillonneur. La spec le précise.
- **Reste** : aucun vrai appareil n'est branché. L'échantillonneur réel vient avec `entrees-L2`.
