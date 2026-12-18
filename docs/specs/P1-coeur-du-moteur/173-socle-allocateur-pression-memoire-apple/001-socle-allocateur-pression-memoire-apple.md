# 173 — `alloc-pression-apple`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : la lecture de la pression mémoire sous les systèmes d'Apple n'alloue plus : aujourd'hui ci

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `alloc-pression-apple` (`core.md` amendement [`024-la-facade-coupee-en-deux-lots-l7a-et-l7b`](../001-socle-du-moteur-et-reglages/amendements/024-la-facade-coupee-en-deux-lots-l7a-et-l7b.md) point 18 (d), 2026-11-27)
- **Contenu** : **la lecture de la pression mémoire sous les systèmes d'Apple n'alloue plus** : aujourd'hui cinq allocations à chaque lecture (la lecture d'une clé du noyau par la bibliothèque `sysctl` rend une valeur allouée), toutes les 1 à 10 s pendant le jeu ; à son départ, une courte recherche dit la voie : une lecture sans allocation et sans `unsafe`, ou mieux un signal du système à chaque changement de niveau, sans lecture périodique (DEC-083 avant tout `unsafe` ; aucune dépendance absente du cache sans l'accord du mainteneur)
- **Fichiers possédés** : `crates/t3dd_alloc/src/machine/apple.rs` et son test ; le reste à fixer à son départ
- **Dépend de** : `core-L7a` fusionné (son test sans allocation de la boucle se resserre alors)
- **Critère de fin** : une lecture de la pression : zéro allocation, prouvé par un test au compteur ; le coût d'une lecture dit avant et après
- **Tests et bancs portés** : à fixer à son départ

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans `docs/specs/000-suivi/ETAT*`)
