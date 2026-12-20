# 272 — `facade-fil-principal`

- **Famille** : P2
- **État** : FAIT
- **Ce que c'est** : P2

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P2-fenetre-carte-graphique-et-affichage/000-presentation-du-chantier/002-table-des-lots.md`

- **Lot** : `facade-fil-principal`
- **Design** : `core.md` amendement [`024-la-facade-coupee-en-deux-lots-l7a-et-l7b`](../../P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/amendements/024-la-facade-coupee-en-deux-lots-l7a-et-l7b.md) point 24 (la remise du fil principal), `002-boucle-d-image/002-architecture-conducteur-et-lots.md` A13.114
- **Fichiers accordés en plus de la ligne du design** : dans `crates/t3dd_engine` : la création du conducteur sur un fil dédié quand `window` est présent, et la remise du fil principal à `WindowPump::run` ; fichiers à fixer à son départ
- **État** : **pas lancé** : attend la porte de P1 et `core-L7b` ; avant `fenetre-L1` ; **DEC-258** : sur le chemin de la première fenêtre, ne dépend plus de la porte de P1

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans `docs/specs/000-suivi/ETAT*`)
