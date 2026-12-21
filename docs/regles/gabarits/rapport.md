# RAPPORT-P# — <Nom du chantier>

<!--
Gabarit de rapport de chantier. À déposer dans `rapport.md` dans le dossier du chantier (`docs/specs/P#-…/000-presentation-du-chantier/`).
Un rapport dit ce qui est vrai, pas ce qui était prévu : un critère non mesuré est écrit
« non mesuré », un critère manqué est écrit « manqué » avec le chiffre.
-->

| | |
|---|---|
| **Chantier** | P# |
| **Date** | AAAA-MM-JJ |
| **Commit** | hash court |
| **Machine de mesure** | voir `docs/regles/08-machine-de-reference.md` ; préciser tout écart (alimentation, mode d'énergie, état thermique) |
| **Designs validés couverts** | le fichier `*-sommaire-et-validation.md` du dossier de la spec |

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
| `C-4` scaling de l'ordonnanceur, de 1 aux cœurs de la machine de mesure (publié avec sa machine) | ≥ 80 % | | | | |
| `C-5` scène immobile | ≈ 0 | | | | |
| `C-6` régularité : écart-type du temps de frame | < 0,5 ms | | | | |
| `C-6` régularité : 1 % les plus lents | ≥ 90 % du FPS moyen | | | | |
| `C-7` latence entrée → affichage | publiée, comme latence mesurée par le moteur, jamais de bout en bout (DEC-157) | | | | |
| `C-8` couverture de commande | 100 % | | | | |
| `C-9` couverture des réglages | 100 % | | | | |
| `C-10` avance sur l'app de référence, par scène `cmp-*` | plancher : plus que l'app de référence, en moyenne et sur le 1 % le plus lent ; cible : le double, en moyenne | rapport moyen et rapport sur le 1 % le plus lent | plancher tenu · manqué ; cible atteinte · manquée | | |
| `C-11` qualité d'image, par scène `cmp-*` (P3c, P6, P10, et P3d et P6c dont les briefs le demandent ; ailleurs « non mesuré ») | écart à la référence plus faible que celui de l'app de référence ; image aussi stable ou plus stable | écart du moteur, écart de l'app de référence, stabilité de chacun | | | |
| `C-S1` 1 M d'instances, 10 k meshes | ≥ 60 fps | | | | |
| `C-S2` chargement du niveau de référence | < 2 s | | | | |

## 4. Comparaison avec l'app de référence

À partir de P3. Mêmes scènes, même machine. FPS moyen, 1 % les plus lents, temps de
frame CPU et GPU, mémoire, latence, écart à l'image de référence, captures côte à côte.

L'app de référence est le minimum (DEC-069). Pour chaque scène : le rapport entre les images par
seconde du moteur et celles de l'app de référence (C-10), et l'écart de chacun à l'image de référence,
qui est le rendu hors temps réel de l'app de référence (C-11, DEC-075). Les deux se lisent ensemble :
plus d'images par seconde pour une image moins belle s'écrit « manqué ». C-11 se mesure
en P3c, P6 et P10 (DEC-074), et en P3d et P6c, dont les briefs le demandent : ailleurs, le rapport écrit « non mesuré », publie les
captures côte à côte et lit C-10 face au dernier C-11 mesuré. La fiche du banc dit comment
L'app de référence était réglé. Ce chiffre vaut pour la machine de mesure et ne se transpose pas à
une autre plateforme.

| Scène | Mesure | Moteur | L'app de référence | Écart |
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
- Mieux que l'app de référence : pour chaque système du chantier, ce que le natif fait de mieux,
  mesure à l'appui.
- Export web : ce que le chantier garde, réduit ou perd à l'export
  (`docs/regles/11-trillion3d.md`).
- Difficultés relevées dans Trillion3D et couvertes par un test ou un banc ; celles qui
  ne le sont pas encore.

## 6. Écarts

Ce qui s'écarte du design validé ou du brief, pourquoi, et ce que cela coûte. Cite ici chaque précision écrite
dans le texte et chaque écart signalé. Aucun écart ne s'écrit sans le mainteneur.

## 7. Conçu sans être mesuré

Ce qui est écrit, compilé et validé en CI mais n'a pas pu être mesuré sur la machine de
mesure (backends, technologies propres à d'autres plateformes), et ce qu'il faudrait pour
le mesurer. Un chemin n'est jamais absent parce que la machine ne le porte pas : il est
bloqué et visible, avec sa raison (DEC-142, DEC-148).

| Capacité demandée | Chemin pris | Chemin de repli | État | Ce qu'il faut pour le mesurer |
|-------------------|-------------|-----------------|------|-------------------------------|
| | | | mesuré ici · conçu sans être mesuré | machine, plateforme, matériel |

## 8. Relectures complètes (DEC-078)

Pour chaque lot : qui l'a lancée (jamais l'auteur du code), le nombre de tours, les défauts
réels trouvés et corrigés (performances d'abord, DEC-080), les cas notés sans correction
et pourquoi, et le commit des corrections sur la branche du lot. La relecture de
conformité qui suit y figure aussi.

| Lot | Lancée par | Tours | Défauts corrigés | Notes sans correction | Conformité |
|-----|------------|:---:|------------------|-----------------------|------------|
| | | | | | |

## 9. Inscriptions dans `tools/frontieres-autorisees.txt` (DEC-086)

Chaque crate-frontière inscrite pendant le chantier par l'agent qui le conduit : son nom,
la recherche sur le web faite d'une solution sans `unsafe` (sources, date), la raison qui
écarte chaque piste, les appels enveloppés, et, pour un gain de vitesse, la mesure
rejouable. Le mainteneur les relit à la porte. Aucune inscription : l'écrire.

| Crate | Recherche et sources | Pourquoi rien d'autre ne convient | Ce que l'`unsafe` enveloppe |
|-------|----------------------|------------------------------------|------------------------------|
| | | | |

## 10. Choix faits en l'absence du mainteneur (DEC-090)

Chaque doute tranché sans question : la question, ce que les specs en disent, à défaut
comment font les autres applications 3D, le choix fait. Aucun choix : l'écrire.

| Question | Specs | Autres applications 3D | Choix |
|----------|-------|------------------------|-------|
| | | | |

## 11. CI sur `main` (DEC-089)

Résultat de la CI après la fusion de `develop` dans `main` et le push de `main`, à la fin
du chantier, juste avant la porte : système par système (macOS, Linux, Windows), vert ou
rouge ; en cas d'échec, la cause et la correction poussée, puis le nouveau résultat.

| Système | Résultat | Cause et correction si rouge |
|---------|----------|------------------------------|
| macOS | | |
| Linux | | |
| Windows | | |

## 12. Risques

| Risque | Probabilité | Impact | Parade |
|--------|:---:|:---:|--------|
| | | | |

## 13. Prochaine étape proposée

Ce que le chantier suivant devrait faire en premier, et les décisions attendues du
mainteneur.

## 14. Validation

> Réservé au mainteneur.

- Décision :
- Date :
- Remarques :
