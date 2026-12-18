# La relecture complète de `commandes-L10`

Spec : [`001-commandes-sommaire-et-validation.md`](../001-commandes-sommaire-et-validation.md) · amendement 30 de cette spec.

**Précision (2026-11-25, validé par DEC-233)** : ce que la relecture complète de `commandes-L10` a montré. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | la table livrée est **vraiment** le défaut de `command.search.synonyms` : le défaut des réglages de la recherche la lit (`SHIPPED_SYNONYMS`), au lieu d'une liste vide. Écrit par `commandes-L10` (exception de fichier : le défaut de `SearchSettings`, et son test dans `crates/t3dd_command/src/tests/gate.rs`, où se construit le registre de test) | §9.4 |
| 2 | la table se range une fois, à la construction de l'index, par mot de gauche, ses mots de droite déjà découpés : une recherche ne parcourt plus toute la table et ne refait aucun découpage de ses mots (DEC-080 ; chaque mot ajouté coûte encore sa place dans la liste des termes du score, hors du chemin d'une image). Un mot de gauche se compare aux seuls mots de la requête et à leurs formes, figés avant l'élargissement : le résultat ne dépend jamais de l'ordre des lignes, et une paire ne s'enchaîne pas à une autre. Écrit par `commandes-L10` (exception de fichier : l'élargissement par synonymes de `search.rs`, jamais le calcul du score ni ses poids) | §3.12.2 |
| 3 | un test de `xtask`, seul endroit qui voit les commandes du moteur et celles de l'outillage, construit l'index réel et vérifie que chaque mot de droite y figure : un texte de commande reformulé qui rend une paire muette fait échouer le test. Écrit par `commandes-L10` (exception de fichier) | §14 |
| 4 | une paire qui met une mauvaise commande en tête sur une requête de sonde écrite par l'auteur de la table (jamais un jeu d'intentions) se retire ; une paire juste aujourd'hui mais qu'une commande à venir rendra trompeuse (`task`, `spawn`, `destroy`) reste, et `commandes-L10b` la revoit (amendement [`028-l-ecriture-de-commandes-l10`](028-l-ecriture-de-commandes-l10.md) point 1, corrigé) | §14 |
| 5 | un mot n'entre dans les termes d'une recherche que si aucune de ses formes n'est déjà portée par un terme présent : un mot de droite (« view lists » avec `view → list`) comme un mot de la requête (« step steps ») ne compte jamais deux fois les mêmes commandes. Écrit par `commandes-L10` (l'exception du point 2 couvre aussi la liste des mots de la requête, jamais le calcul du score) | §3.12.2 |
| 6 | (d'après la conformité de `reglages-L4b`, `reglages.md` amendement 18 point 15) les bornes des arguments des commandes de `t3dd_command` écrites en nombres nus deviennent des constantes nommées et commentées : à faire par `commandes-L10b` | §9, §14 |
