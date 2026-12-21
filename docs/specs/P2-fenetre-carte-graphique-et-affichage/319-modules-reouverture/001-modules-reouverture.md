# 319 — `modules-reouverture`

- **Famille** : P2
- **État** : FAIT
- **Ce que c'est** : dans crates/t3dd_engine : la commande, ses événements, ses tests ; fichiers à fixer à son 

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P2-fenetre-carte-graphique-et-affichage/000-presentation-du-chantier/002-table-des-lots.md`

- **Lot** : `modules-reouverture`
- **Design** : `core.md` amendement [`024-la-facade-coupee-en-deux-lots-l7a-et-l7b`](../../P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/amendements/024-la-facade-coupee-en-deux-lots-l7a-et-l7b.md) point 27 (la commande `module.reopen`) ; la place de réouverture de chaque module, tenue hors de la liste des libres depuis `core-L6` (rang 2·N·k + i), se rend à sa réponse sans y revenir (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` point 265 « La réouverture », accordé par le point 277 (9)) ; la garde de `give_back` est codée par `core-L6` (`core.md` amendement [`024-la-facade-coupee-en-deux-lots-l7a-et-l7b`](../../P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/amendements/024-la-facade-coupee-en-deux-lots-l7a-et-l7b.md) point 278 (j)) : ce lot ne touche pas `switch_queue.rs` pour elle ; la réouverture se compte à part dans `join` et `undo` (aujourd'hui parmi les extinctions)
- **Fichiers accordés en plus de la ligne du design** : dans `crates/t3dd_engine` : la commande, ses événements, ses tests ; fichiers à fixer à son départ
- **État** : **pas lancé** : attend la porte de P1 et `core-L7b` ; avant `gpu-L8` et `presentation-L2` (l'essai de perte de la carte)

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans `docs/specs/000-suivi/ETAT*`)
