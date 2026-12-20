# 270 — `platform-avis-fenetres-ecrans`

- **Famille** : P2
- **État** : FAIT
- **Ce que c'est** : P2

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P2-fenetre-carte-graphique-et-affichage/000-presentation-du-chantier/002-table-des-lots.md`

- **Ordre** : 4
- **Lot** : `platform-avis-fenetres-ecrans` (neuf, 2026-12-11 : `presentation.md` amendement [`029-la-liste-des-fenetres-dit-une-fenetre-sautee-la-liste`](../011-affichage-a-l-ecran-et-latence/amendements/029-la-liste-des-fenetres-dit-une-fenetre-sautee-la-liste.md), validé par DEC-233)
- **Chantier** : P2
- **Ce qu'il attend** : `present-rechargements-restants`
- **État** : **FUSIONNÉ le 2026-12-11** (`ef1a6b6fc`) : la plateforme dit aux fenêtres et aux écrans ce qui change (la marge HDR, la description des couleurs, la période de rafraîchissement par écran et par version, `PeriodKey`) ; relecture complète, conformité, contrôle complet vert sauf trois essais de l'ordonnanceur affamés sous une charge de 130 à 160 (hors du lot, levés par `tasks-classe-idle-macos` et `moteur-essais-sous-charge`) ; reste à suivre : `PumpHost::displays_notified` (F6)

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans `docs/specs/000-suivi/ETAT*`)
