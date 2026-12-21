# Banc — <nom>

<!--
Gabarit de fiche de banc. Une fiche par banc, dans bench/<nom>/README.md.
Un chiffre sans machine, sans commande et sans commit n'est pas une mesure.
-->

| | |
|---|---|
| **Critères couverts** | `C-#` |
| **Chantier d'introduction** | P# |
| **Commande** | commande exacte, jouable depuis le terminal |
| **Sortie** | chemin du JSON produit |
| **Durée** | durée d'une exécution |

## Ce que le banc mesure

Une phrase. Puis ce qu'il ne mesure pas.

## Scène ou charge

Contenu exact : nombre d'entités, de meshes, de lumières, résolution, durée, graine
aléatoire. Tout ce qu'il faut pour la reconstruire à l'identique, y compris dans l'app de référence
pour les bancs de comparaison.

## Protocole

- Build : profil, niveau de CPU, commit.
- Machine : alimentation secteur, mode d'énergie, applications fermées, état thermique
  relevé au début et à la fin ; la charge de la machine relevée avant et après (les
  processus qui prennent le plus le processeur). Si la machine n'était pas au repos, la
  fiche écrit « machine pas au repos » et de combien (DEC-103).
- Échauffement : durée ou nombre de frames ignorées.
- Répétitions : nombre d'exécutions, statistique retenue (médiane) et dispersion.
- Comparer deux options : le bruit de DEC-103 (deux fois le plus grand écart
  interquartile ; règle commune dans `bench/shared/src/noise.rs`, avec le cas « sous la
  résolution de l'horloge »), un écart dans le bruit écrit « dans le bruit », et tout gain
  au-delà du bruit pris, sans seuil relatif (DEC-130).
- Affichage : résolution, fréquence, mode de présentation, limiteur.

## Réglages

Le banc tourne avec les valeurs par défaut du moteur, sauf celles listées ici. Le niveau
de rendu utilisé est nommé. Le résultat enregistre l'ensemble des réglages effectifs
(REG-10), pour que la mesure se rejoue à l'identique.

Le banc tient la règle n°4 comme le moteur (DEC-254) : chaque paramètre de l'expérience est
une option de son programme ou un réglage déclaré, et ses sources passent
`tools/check.sh hardcoded`. Seuls les seize bancs préparatoires d'avant le 2026-11-29 en sont
dispensés.

| Réglage | Valeur du banc | Défaut | Pourquoi il diffère |
|---------|----------------|--------|---------------------|
| | | | |

## Métriques

| Métrique | Unité | Définition exacte |
|----------|-------|-------------------|
| temps de frame moyen | ms | |
| écart-type du temps de frame | ms | |
| 1 % les plus lents | fps | moyenne des 1 % de frames les plus longues, exprimée en fps |
| allocations par frame | nombre | relevé par l'allocateur de test |

## Comparaison avec l'app de référence

Pour les bancs `cmp-*` seulement ; sinon écrire « sans objet ». Règle :
`docs/regles/05-criteres-chiffres.md`, « L'app de référence est le minimum » (DEC-069).

| Point | Ce que la fiche écrit |
|-------|-----------------------|
| Réglage de l'app de référence | version, niveau de qualité, fonctions de rendu actives, upscaler et son réglage : son meilleur réglage raisonnable pour la scène, jamais bridé |
| Parité | même résolution de sortie, même synchronisation, mêmes fonctions de rendu des deux côtés ; aucune image interpolée comptée |
| Image de référence | le rendu hors temps réel de l'app de référence sur la même scène (DEC-075) : avec quels réglages, combien d'échantillons, où elle est rangée. Sans objet là où C-11 n'est pas mesuré (DEC-074 : il l'est en P3c, P6 et P10, et en P3d et P6c, dont les briefs le demandent) |
| Mesure de l'image | la mesure d'écart à la référence et la mesure de stabilité d'une image à l'autre arrêtées par la spec `P3-rendu-3d-editeur-et-personnages/024-ombres-ciel-et-image/015-image-finale-exposition-tonalite-et-sortie.md` (question O-18) |

| Métrique de comparaison | Unité | Définition exacte |
|-------------------------|-------|-------------------|
| rapport d'images par seconde, moyen | sans unité | images par seconde du moteur ÷ celles de l'app de référence |
| rapport d'images par seconde, 1 % le plus lent | sans unité | même rapport sur le 1 % des frames les plus longues |
| écart à la référence, moteur et l'app de référence | selon la mesure retenue | sur les mêmes images de la trajectoire de caméra |

## Format du résultat

Champs du JSON : machine, OS, commit, commande, date, paramètres, métriques. Le rapport
de chantier cite ce fichier.

## Seuils

| Métrique | Seuil | Source |
|----------|-------|--------|
| | | `docs/regles/05-criteres-chiffres.md` |

## Pièges connus

Ce qui fausse ce banc : limitation thermique, synchronisation verticale, tâche de fond.
