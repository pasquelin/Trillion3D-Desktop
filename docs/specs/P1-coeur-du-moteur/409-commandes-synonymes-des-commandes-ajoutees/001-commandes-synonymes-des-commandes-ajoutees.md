# 409 — `commandes-L10b`

- **Famille** : P1
- **État** : PAS FAIT
- **Ce que c'est** : la table de synonymes complétée pour les commandes déclarées depuis `commandes-L10`

## La ligne du plan, telle qu'écrite

Source :
- `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/021-commandes-decoupage-en-lots.md` (ligne 72)

- **Lot** : `commandes-L10b`
- **Contenu** : la table de synonymes complétée pour les commandes déclarées depuis `commandes-L10`, mêmes règles (un agent neuf, le seul catalogue réel, jamais un jeu d'intentions)
- **Fichiers** : `crates/t3dd_command/data/search_synonyms.tsv` (à lui seul, après `commandes-L10`)
- **Dépend de** : `commandes-L10` ; les lots de P1 qui déclarent des commandes, fusionnés
- **Critère de fin** : la table se lit (au plus 4 096 couples) ; chaque mot de droite est au catalogue
- **Débloque** : les specs 353 et 354, selon la consigne du conducteur (seule la 354 a une ligne dans le plan, ordre 328 ; aucun de leurs fichiers ne cite `commandes-L10b`)

## Attend

- Aucune question au mainteneur n'est citée pour ce lot.
- Il part après les lots de P1 qui déclarent des commandes, fusionnés ; il faut un agent neuf et le seul catalogue réel.

## Rapport

(à écrire à la fusion : relecture complète, conformité, `tools/check.sh`)
