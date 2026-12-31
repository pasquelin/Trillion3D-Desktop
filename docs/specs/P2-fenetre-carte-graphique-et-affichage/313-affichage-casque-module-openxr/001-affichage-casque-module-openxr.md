# 313 — `xr-L1`

- **Famille** : P2
- **État** : PAS FAIT
- **Ce que c'est** : —

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P2-fenetre-carte-graphique-et-affichage/000-presentation-du-chantier/002-table-des-lots.md`

- **Lot** : `xr-L1`
- **Design** : `011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` §14 (module `xr` sous OpenXR, éteint par défaut ; l'ancien texte `002-l-accord-avec-les-retouches-de-gpu-md-sur-le-puits-du-lien` (archive) : `t3dd-xr-frame` fil de présentation du casque, reprise bornée après `gpu.queue_busy`, réglage `xr.busy_retry_margin_permille`)
- **Fichiers accordés en plus de la ligne du design** : —
- **État** : **pas lancé** : attend `openxr-pont-L1`, `presentation-L2`, `vulkan-pont-xr`, `d3d12-pont-xr`, `gpu-L4` ; pas avant la première fenêtre (DEC-256, lecture de l'agent qui conduit), et après les retouches de la conformité du §15.2 de `011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md`

## Réglages obligatoires

Le mainteneur a demandé ces réglages. Sa décision du 30 décembre 2026 : chaque réglage dont la fonction n'est pas finie entre dans la spec de sa fonction. Le lot qui code la fonction livre aussi ses réglages.

- Chaque ligne est une exigence. Le défaut écrit ici fait foi, même si le code en a un autre aujourd'hui.
- Chaque réglage suit la règle 10 : un nom stable, un type, une unité, des bornes, une aide, un essai. L'éditeur, le terminal et une IA le changent.
- « À chaud : oui » vient de REG-7. Un réglage qui ne peut pas l'être écrit sa raison dans cette ligne.
- Un nom de réglage dans la première colonne existe déjà, dans une spec ou dans le code. La ligne le complète : aucun second réglage ne se crée.
- « auto » veut dire que le moteur choisit et que la personne garde le dernier mot.

### Éditeur, vue 3D

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Casque dans l'éditeur** | travailler dans la scène avec un casque | non | personne | oui | tout | spec 313 (issue 331) |

### Éditeur, filtres d'affichage de la vue

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Rendu pour les deux yeux** | montrer l'image des deux yeux | non | personne | oui | tout | spec 313 (issue 332) |

### Rendu, lumière et image

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Deux yeux en un dessin** | dessiner les deux yeux d'un coup | en casque | projet, plateforme | oui | tout | spec 313 (issue 341) |

### Paliers de qualité et appareils

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Casque par appareil** | choisir deux yeux ensemble, bords moins fins et départ en casque | auto | plateforme | oui | tout | spec 313, 011 (issue 342) |

### Casque et réalité mêlée

**But (issue 348), à prouver par un essai** : Le jeu en casque reste fluide et sans malaise. La personne essaie aussi le casque sans l'appareil.

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Bords moins fins** | baisser la finesse au bord, fixe ou selon la charge | moyen | projet, personne, plateforme | oui | tout | spec 313 (issue 348) |
| **Déformation des lentilles** | appliquer la correction des lentilles | oui | personne | oui | tout | spec 313 (issue 348) |
| **Prise en main de l'appareil** | corriger la place et l'angle de la main | auto | plateforme | oui | tout | spec 314 (issue 348) |
| **Mains sans manette** | donner un nom précis à chaque main suivie | oui | projet | oui | tout | spec 314 (issue 348) |
| **Réalité posée sur le monde réel** | donner plus de priorité au suivi de la caméra | auto | projet, plateforme | oui | tout | (issue 348) |
| **Confort** | choisir téléportation, rotation par pas et réduction du champ | confortable | personne | oui | tout | spec 314 (issue 348) |
| **Main principale du joueur** | choisir droite ou gauche | droite | personne | oui | tout | spec 314 (issue 348) |
| **Deux yeux sur un écran** | montrer un œil, les deux ou une vue à part | un œil | personne | oui | tout | spec 313 (issue 348) |
| **Deux yeux simulés** | choisir écart, champ et différence entre les yeux | 64 mm | projet, personne | oui | tout | spec 313 (issue 348) |
| **Casque dans un essai à plusieurs** | choisir la fenêtre qui a le casque | la première | personne | oui | tout | spec 313 (issue 348) |
| **Casque par le réseau** | envoyer l'image à un casque et choisir son champ | non | personne | oui | tout | (issue 348) |
| **Travailler dans le casque** | ouvrir l'éditeur dans le casque quand on le met | non | personne | oui | tout | (issue 348) |
| **Poignées et panneaux en casque** | choisir taille et clarté | moyennes | personne | oui | tout | (issue 348) |
| **Se déplacer en casque** | choisir grille, fondu, échelle et point d'appui | grille montrée | personne | oui | tout | (issue 348) |
| **Casque, valeurs avancées** | choisir finesse, bords, retard et mouvement prévu | auto | personne, projet, plateforme | oui | tout | spec 313 (issue 348) |
| **Édition en casque, valeurs avancées** | choisir vitesse, rayon, menus et déplacement | livrées | personne | oui | tout | (issue 348) |

### Téléphones, consoles et ordinateurs

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Réalité augmentée** | demander l'appareil, le visage, le corps et les images | éteinte | projet, plateforme | oui | tout | (issue 359) |

## Rapport

(à écrire à la fusion : relecture complète, conformité, `tools/check.sh`)
