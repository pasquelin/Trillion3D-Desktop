# 318 — `commandes-puits-actions`

- **Famille** : P2
- **État** : FAIT (fusionné le 2026-12-23)
- **Ce que c'est** : dans crates/t3dd_command : le trait, sa réalisation tendue par le nœud 1, son test ; fichi

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P2-fenetre-carte-graphique-et-affichage/000-presentation-du-chantier/002-table-des-lots.md`

- **Lot** : `commandes-puits-actions`
- **Design** : `011-commandes-modele-d-execution.md` §5 (le puits typé des actions de jeu, `PlayActionSink`)
- **Fichiers accordés en plus de la ligne du design** : dans `crates/t3dd_command` : le trait, sa réalisation tendue par le nœud 1, son test ; fichiers à fixer à son départ
- **État** : **pas lancé** : code d'une crate de P1 pour un besoin de P2, il attend la porte de P1 ; avant `entrees-L2`

## Rapport

Lot `commandes-puits-actions`, fusionné le 2026-12-23 avec le lot 290.

- **Fait** : `PlayActionSink`, ses quatre refus, les quatre genres de valeur et la réserve d'enveloppes. Les essais comptent zéro allocation dans l'image.
- **Contrôle** : Linux et macOS verts sur `3b94eb9dd` ; ensuite, seuls des textes ont changé. Windows n'est pas essayé.
- **Relecture complète** : deux tours, par un relecteur neuf. Elle a corrigé trois essais qui ne passaient pas la création du registre, trois valeurs en dur et des doublons.
- **Conformité** : deux promesses ne sont pas encore tenues. Le quota par défaut peut refuser une relâche (demande 224). Le relevé ne garde pas les arguments d'une action échantillonnée (demande 225). Les deux sont à tenir avant ou avec `entrees-L2`. Depuis, demande 225 est corrigé : le relevé garde la valeur.
- **Défaut ancien trouvé** : une table pleine peut changer l'ordre des actions (demande 226).
