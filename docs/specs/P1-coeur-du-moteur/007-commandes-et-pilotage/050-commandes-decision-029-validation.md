# commandes — amendement 29
Index : [commandes.md](001-commandes-sommaire-et-validation.md) · [amendements](../../P1/007-pilotage-et-automatisation/README.md)

**Amendement 29 (2026-11-25, validé par DEC-233)** : ce que l'écriture de `commandes-L10` a montré. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | la table de synonymes ne couvre que les commandes déclarées le jour où elle s'écrit (55 à `commandes-L10` : 44 du moteur, 11 de l'outillage). Elle se **complète** par un lot neuf, `commandes-L10b`, quand les lots de P1 qui déclarent des commandes (`setting.*`, `scene.*`, `frame.*`, `ecs.*`, `task.*`, `module.*`, `project.*`…) sont fusionnés, et avant le verdict de `prep-commandes-recherche` (`commandes-L9` attend donc `commandes-L10b`) ; mêmes règles que `commandes-L10` : un agent neuf qui n'a écrit ni les intentions ni le classement, d'après le seul catalogue réel, jamais réglé sur un jeu d'intentions ; il retire ou redirige une paire qu'une commande nouvelle rend trompeuse (amendement 31). Il étend aussi le registre du test de `xtask` (amendement 31 point 3) aux jeux de commandes des crates qui en déclarent depuis. Il ajoute aussi un test de la branche d'un mot écarté qui est aussi un mot de gauche (`stop_lefts`), et met en minuscules, à la construction de l'index, un mot de gauche donné par le réglage sans passer par `parse_synonyms` (ou le fait refuser à la lecture du réglage). Le fichier reste au seul lot qui l'écrit, l'un après l'autre. Un chantier suivant qui déclare des commandes complète la table de la même façon, dans un lot à lui | §14, §3.12.2 |
| 2 | un mot de gauche se reconnaît sous toutes les formes que la recherche ramène à lui (le pluriel quand `command.search.stemming` est allumé) : la table n'écrit que la forme de base. Lu dans le code de `commandes-L1` (la requête compare le mot de gauche aux formes de chaque mot) | §3.12.2 |

