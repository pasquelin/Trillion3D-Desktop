# 243 — `commandes-L10b`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : la table de synonymes complétée pour les commandes déclarées depuis commandes-L10, mêmes r

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/030-lots-lignes-de-tableau-commandes-l4d-comm.md`

- **Id** : `commandes-L10b` (`commandes.md` amendement 29)
- **Contenu** : la table de synonymes complétée pour les commandes déclarées depuis `commandes-L10`, mêmes règles, par un agent neuf
- **Fichiers possédés** : `crates/t3dd_command/data/search_synonyms.tsv` (après `commandes-L10`) ; **le point 6 de l'amendement 31 (bornes des arguments en constantes nommées) n'est plus à lui** : il passe à `levee-command`, qui tient ces fichiers (`commandes.md` amendement 32 point 12)
- **Dépend de** : `commandes-L10` ; les lots de P1 qui déclarent des commandes, fusionnés (dont `core-L7b`, pour les commandes du socle)
- **Critère de fin** : la table se lit ; chaque mot de droite est au catalogue
- **Tests et bancs portés** : le test de `commandes-L1` sur le fichier

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans `docs/specs/000-suivi/ETAT*`)
