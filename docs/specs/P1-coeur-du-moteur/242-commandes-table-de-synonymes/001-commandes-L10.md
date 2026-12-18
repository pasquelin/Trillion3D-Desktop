# 242 — `commandes-L10`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : la table de synonymes livrée avec le moteur, défaut de command.search.synonyms : des mots 

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/030-lots-lignes-de-tableau-commandes-l4d-comm.md`

- **Id** : `commandes-L10` (DEC-223)
- **Contenu** : la table de synonymes livrée avec le moteur, défaut de `command.search.synonyms` : des mots courants en anglais vers les mots du catalogue, écrite par **un agent neuf** qui n'a écrit ni les intentions ni le classement, d'après le seul catalogue réel, jamais réglée sur le second jeu d'intentions
- **Fichiers possédés** : `crates/t3dd_command/data/search_synonyms.tsv` (créé vide par `commandes-L1`, à lui seul ensuite) ; exceptions de l'amendement 31 de `commandes.md` : le défaut de `SearchSettings`, l'élargissement par synonymes de `search.rs` (jamais le score), un test de `xtask`
- **Dépend de** : `commandes-L1` ; les deux jeux d'intentions figés (le second par son empreinte : tâche du §1.8)
- **Critère de fin** : la table se lit (au plus 4 096 couples, test de `commandes-L1` sur le fichier) ; les parties « synonymes » de `prep-commandes-recherche` débloquées
- **Tests et bancs portés** : le test de `commandes-L1` sur le fichier

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans `docs/specs/000-suivi/ETAT*`)
