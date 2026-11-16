# Rapports de chantier

Un rapport par chantier : `RAPPORT-P0.md` à `RAPPORT-P10.md`, plus `RAPPORT-P3b.md`,
`RAPPORT-P3c.md`, `RAPPORT-P6b.md` et `RAPPORT-P8b.md`, selon `docs/gabarits/rapport.md`.
Aucun n'existe encore.

Un rapport dit ce qui est fait, mesure chaque critère, déclare les écarts et les risques,
et propose l'étape suivante. Il ouvre la porte STOP-chantier : le chantier suivant ne
démarre qu'après accord du mainteneur.

## Ce qu'un rapport doit toujours contenir

- La machine, le commit, et pour chaque chiffre la commande exacte et le fichier de
  résultat (`bench/resultats/`).
- Un verdict par critère : tenu, manqué, non mesuré, sans objet.
- La couverture de commande du chantier (critère C-8).
- Ce qui n'a pas pu être vérifié sur la machine de référence.
- À partir de P3 : la comparaison avec Unreal, même scène, même machine, mêmes fonctions
  de rendu des deux côtés ; sur image complète à partir de P3c.
- À partir de P3c : ce que le chantier a ajouté à l'éditeur.

Règles de mesure : `docs/regles/05-criteres-chiffres.md`.
