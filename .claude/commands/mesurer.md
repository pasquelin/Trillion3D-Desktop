---
description: Lance les bancs d'un chantier et rédige son rapport
argument-hint: P1 à P11
---

Chantier à mesurer : $ARGUMENTS

Confie le travail au sous-agent `mesures`, lancé avec le modèle `sonnet` pour lancer des
bancs existants et rédiger le rapport ; `opus` seulement pour écrire un banc (DEC-084) :
lancer les bancs du chantier sur la machine de mesure, **un à la fois**, puis rédiger
`rapport.md` dans le dossier du chantier (`docs/specs/P#-…/000-presentation-du-chantier/`) selon `docs/regles/gabarits/rapport.md`.

Le code des bancs est une livraison : fais-le passer par `/quality-review` (DEC-078) avant de
rendre le rapport. Si la relecture corrige un banc, fais-le relancer et remplacer ses
chiffres.

Vérifie ensuite que chaque chiffre du rapport renvoie à un fichier de résultat, une
commande et un commit, et que chaque critère a un verdict : tenu, manqué, non mesuré ou
sans objet.

Mets `docs/specs/A-FAIRE-DANS-L-ORDRE.md` à jour (critères, rapport) et **arrête-toi** : le rapport ouvre la
porte STOP-chantier, que seul le mainteneur franchit.
