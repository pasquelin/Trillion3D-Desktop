# RAPPORT-P# — <Nom du chantier>

<!--
Gabarit de rapport de chantier. À déposer dans docs/rapports/RAPPORT-P#.md.
Un rapport dit ce qui est vrai, pas ce qui était prévu : un critère non mesuré est écrit
« non mesuré », un critère manqué est écrit « manqué » avec le chiffre.
-->

| | |
|---|---|
| **Chantier** | P# |
| **Date** | AAAA-MM-JJ |
| **Commit** | hash court |
| **Machine** | voir `docs/regles/08-machine-de-reference.md` ; préciser tout écart (alimentation, mode d'énergie, état thermique) |
| **Designs validés couverts** | `docs/design/…md` |

## 1. Résumé

Cinq lignes : ce qui est livré, ce qui ne l'est pas, le résultat principal.

## 2. Ce qui est fait

| Lot | État | Crates | Tests | Exemple |
|-----|------|--------|-------|---------|
| | terminé · partiel · non commencé | | | `examples/…` |

## 3. Mesures face aux critères

Chaque ligne cite le banc, la commande exacte et le commit. Critères :
`docs/regles/05-criteres-chiffres.md`.

| Critère | Seuil | Mesuré | Verdict | Banc | Commande |
|---------|-------|--------|---------|------|----------|
| `C-1` build incrémental | < 5 s | | tenu · manqué · non mesuré · sans objet | | |
| `C-2` zéro allocation par frame | 0 | | | | |
| `C-3` zéro compilation de pipeline après chargement | 0 | | | | |
| `C-4` scaling de l'ordonnanceur 1→8 cœurs | ≥ 80 % | | | | |
| `C-5` scène immobile | ≈ 0 | | | | |
| `C-6` régularité : écart-type du temps de frame | < 0,5 ms | | | | |
| `C-6` régularité : 1 % les plus lents | ≥ 90 % du FPS moyen | | | | |
| `C-7` latence entrée → affichage | publiée | | | | |
| `C-8` couverture de commande | 100 % | | | | |
| `C-9` couverture des réglages | 100 % | | | | |
| `C-10` avance sur Unreal, par scène `cmp-*` | plancher : plus qu'Unreal, en moyenne et sur le 1 % le plus lent ; cible : le double, en moyenne | rapport moyen et rapport sur le 1 % le plus lent | plancher tenu · manqué ; cible atteinte · manquée | | |
| `C-11` qualité d'image, par scène `cmp-*` (P3c, P6, P10 ; ailleurs « non mesuré ») | écart à la référence plus faible que celui d'Unreal ; image aussi stable ou plus stable | écart du moteur, écart d'Unreal, stabilité de chacun | | | |
| `C-S1` 1 M d'instances, 10 k meshes | ≥ 60 fps | | | | |
| `C-S2` chargement du niveau de référence | < 2 s | | | | |

## 4. Comparaison avec Unreal

À partir de P3. Mêmes scènes, même machine. FPS moyen, 1 % les plus lents, temps de
frame CPU et GPU, mémoire, latence, écart à l'image de référence, captures côte à côte.

Unreal est le minimum (DEC-069). Pour chaque scène : le rapport entre les images par
seconde du moteur et celles d'Unreal (C-10), et l'écart de chacun à l'image de référence,
qui est le rendu hors temps réel d'Unreal (C-11, DEC-075). Les deux se lisent ensemble :
plus d'images par seconde pour une image moins belle s'écrit « manqué ». C-11 se mesure
en P3c, P6 et P10 (DEC-074) : ailleurs, le rapport écrit « non mesuré », publie les
captures côte à côte et lit C-10 face au dernier C-11 mesuré. La fiche du banc dit comment
Unreal était réglé. Ce chiffre vaut pour la machine de référence et ne se transpose pas à
une autre plateforme.

| Scène | Mesure | Moteur | Unreal 5.8 | Écart |
|-------|--------|--------|------------|-------|
| | | | | |

### Dans l'éditeur

À partir de P3c. Ce que le chantier a ajouté à l'éditeur : panneaux, lignes d'inspecteur,
outils de la vue 3D, vues de diagnostic, avec les commandes qu'ils appellent (DEC-063).
Si le chantier n'y ajoute rien, écrire « sans objet » et la raison.

## 5. Défauts et techniques

| Élément | Prévu au design | Constaté | Preuve |
|---------|-----------------|----------|--------|
| D# évité | | oui · non · partiel | test, banc, compteur |
| `T-…` appliquée | | | |

### Réglages, notions et export

- Valeurs restées en dur, et pourquoi (règle n°4) : chacune est un écart.
- Mieux qu'Unreal : pour chaque système du chantier, ce que le natif fait de mieux,
  mesure à l'appui.
- Export web : ce que le chantier garde, réduit ou perd à l'export
  (`docs/regles/11-trillion3d.md`).
- Difficultés relevées dans Trillion3D et couvertes par un test ou un banc ; celles qui
  ne le sont pas encore.

## 6. Écarts

Ce qui s'écarte du design validé ou du brief, pourquoi, et ce que cela coûte. Tout écart
au design a dû passer par un amendement validé : le citer.

## 7. Non vérifiable sur la machine de référence

Ce qui est spécifié ou codé mais n'a pas pu être mesuré ici (backends, technologies
propres à d'autres plateformes), et ce qu'il faudrait pour le mesurer.

## 8. Risques

| Risque | Probabilité | Impact | Parade |
|--------|:---:|:---:|--------|
| | | | |

## 9. Prochaine étape proposée

Ce que le chantier suivant devrait faire en premier, et les décisions attendues du
mainteneur.

## 10. Validation

> Réservé au mainteneur.

- Décision :
- Date :
- Remarques :
