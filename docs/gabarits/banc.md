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
aléatoire. Tout ce qu'il faut pour la reconstruire à l'identique, y compris dans Unreal
pour les bancs de comparaison.

## Protocole

- Build : profil, niveau de CPU, commit.
- Machine : alimentation secteur, mode d'énergie, applications fermées, état thermique
  relevé au début et à la fin.
- Échauffement : durée ou nombre de frames ignorées.
- Répétitions : nombre d'exécutions, statistique retenue (médiane) et dispersion.
- Affichage : résolution, fréquence, mode de présentation, limiteur.

## Réglages

Le banc tourne avec les valeurs par défaut du moteur, sauf celles listées ici. Le niveau
de rendu utilisé est nommé. Le résultat enregistre l'ensemble des réglages effectifs
(REG-10), pour que la mesure se rejoue à l'identique.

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

## Format du résultat

Champs du JSON : machine, OS, commit, commande, date, paramètres, métriques. Le rapport
de chantier cite ce fichier.

## Seuils

| Métrique | Seuil | Source |
|----------|-------|--------|
| | | `docs/regles/05-criteres-chiffres.md` |

## Pièges connus

Ce qui fausse ce banc : limitation thermique, synchronisation verticale, tâche de fond.
