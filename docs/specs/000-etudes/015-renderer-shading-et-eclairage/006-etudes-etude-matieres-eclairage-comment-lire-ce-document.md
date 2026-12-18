# Étude des matières difficiles, de la scène de rendu et de l'éclairage direct (état de l'art au 18 novembre 2026) — partie 1/3
Index : [etude-matieres-eclairage.md](005-etudes-etude-matieres-eclairage.md)

## Comment lire ce document

Chaque affirmation porte une marque :

- **source** : lue dans une page, un article, une présentation ou un fichier du dépôt, nommé ;
- **inférence** : mon raisonnement pour notre moteur, à confirmer par un banc ;
- **non vérifié** : de mémoire, vu dans un résumé de moteur de recherche, ou page inaccessible.
  Une piste, jamais un fait.

**Aucun chiffre n'a été mesuré sur notre moteur ni sur le M2 Max.** Chaque chiffre publié porte sa
machine ; il ne vaut ni pour une autre plateforme ni pour un autre contenu (DEC-148). L'app de référence n'est
nommé que pour comparer (DEC-071) ; quand une technique nous vient de lui par un intermédiaire,
c'est dit. Une conversion, qui est de l'arithmétique et non une mesure : **120 images par seconde
laissent 8,33 ms par image** (60 en laissent 16,7) ; un coût de 2 ms « qui tient à 60 » en prend
donc le quart à 120. **inférence**

Date de la recherche : 2026-11-18. Le moteur de recherche du poste a atteint sa limite en cours
de travail : yeux, eau, tissu, brouillard local et décalques reposent sur moins de sources lues
en entier ; la section 10 le dit.

---

## 1. Ce que le mainteneur a décidé, et la question que l'étude tranche

| Décision | Ce qu'elle impose |
|---|---|
| DEC-069, DEC-070, DEC-130 | Plus d'images par seconde que l'app de référence pour une image plus belle ; toute technique récente qui gagne à la mesure ; pas de seuil de 10 %. |
| DEC-071, DEC-060 | Aucun nom ni valeur de l'app de référence. Une norme ouverte (OpenPBR, MaterialX) n'est pas un nom de l'app de référence : elle peut servir de contrat. |
| DEC-052 | Le graphe de matière est admis : il décrit une apparence, compilé en shader à la préparation des assets. |
| DEC-142 | Aucune fonction absente : un chemin sans matériel est écrit et bloqué, visible. Une table « capacité, chemin, repli » par technique. |
| DEC-146, DEC-149 | Pas de famille ReSTIR (brevets) : arbre de lumières, caches et filtre à nous. |
| DEC-148 | Aucune plateforme ni aucun matériel n'est un modèle ; tout se lit au démarrage. |
| DEC-150 | 120 images par seconde et réalisme : chaque étude dit comment tenir les 120 sans rien céder sur l'image (C-10, C-11). |

**La question.** Pour la scène de rendu, le culling, le modèle de matière, l'éclairage direct de
très nombreuses lumières et les matières difficiles (peau, cheveux et fourrure, yeux, tissu, eau
et surfaces mouillées, verre), quelle combinaison, sur tous les matériels à égalité, bat de l'app de référence
en vitesse et en beauté, vise les 120 images par seconde, évite les brevets, et que doivent
prévoir P3 et P3c pour ne pas la fermer ?

**La réponse en une phrase.** Un modèle de matière à couches compatible avec la norme OpenPBR,
évalué par matière sur un visibility buffer (avec un chemin « mémoire de tuile » pour les GPU à
tuiles) ; une scène GPU persistante et un culling sur GPU sans lecture en retard ; une grille de
lumières unique et un arbre de lumières à tirage par pixel, sans conservation du choix d'un
pixel à l'autre ; pour chaque matière difficile **un chemin principal borné, un repli écrit et un
réglage par palier de matériel** ; et un banc de calibration contre un tracé de chemins.

---

