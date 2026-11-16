# Méthode de lecture du code Unreal

> Autorité : `docs/00-brief.md`, section « Méthode de lecture du code UE ».
> S'applique à tout agent qui ouvre le source : le lecteur-spec d'abord, mais aussi
> l'architecte et l'implémenteur, qui peuvent le lire pour comprendre (DEC-017).
> Lire sert à faire mieux, jamais à faire pareil.

## Où est le source

Le chemin local du source UE n'est pas versionné. Il est écrit dans
`.ue-ref/chemins.md` (dossier ignoré par git). Version lue : **UE 5.8**.

La carte « chantier → modules à lire » est dans `docs/plan/carte-lecture-ue.md`.
Elle reste au niveau des modules : aucun nom de fichier.

## Ordre de lecture

1. **En-têtes publics et points d'entrée d'abord.** La boucle de frame, l'initialisation
   du module, l'interface que les autres systèmes appellent. Pas l'implémentation.
2. **Tracer un flux de bout en bout** avant de spécifier. Exemples : un mesh, de l'asset
   jusqu'au draw ; une entrée clavier, de l'OS jusqu'au pixel ; une propriété répliquée,
   du serveur jusqu'au client. La spec raconte ce flux.
3. **Descendre dans l'implémentation seulement là où le flux l'exige** : un cas limite,
   un coût, une synchronisation.
4. **S'arrêter** quand les questions de la spec ont une réponse. On ne lit pas un module
   en entier.

## Ce qu'on note pour chaque système

C'est là que se trouvent les défauts à corriger.

| Question | Ce qu'on cherche |
|----------|------------------|
| Quels threads le touchent ? | thread de jeu, de rendu, RHI, workers, threads dédiés ; qui possède quelle donnée |
| Quelles synchronisations ? | verrous, sections critiques, attentes bloquantes, files de commandes, points de rendez-vous par frame |
| Quelles allocations ? | par frame, par objet, par appel ; quel allocateur ; durée de vie |
| Quelles indirections ? | pointeurs suivis sur le chemin chaud, appels virtuels, tables de recherche, défauts de cache probables |
| Qu'est-ce qui se passe quand rien ne change ? | travail refait à chaque frame sans nécessité |
| Qu'est-ce qui bloque ? | I/O synchrones, compilation à la volée, attente du GPU |
| Qu'est-ce qui passe mal à l'échelle ? | coût par objet, par lumière, par joueur, par cœur |

Ces constats viennent de la **lecture**, pas d'une mesure. On les écrit comme tels :
« constat de lecture ». Un chiffre de performance ne figure dans une spec que s'il a été
lu dans le source comme valeur par défaut ou seuil.

## Ce qu'on ignore

- Le code de compatibilité legacy et les chemins dépréciés.
- Les plateformes non ciblées : consoles, mobiles, OpenGL, Direct3D 11, VR/XR.
- Les variantes éditeur d'un système runtime, sauf pour la spec de l'éditeur.
- Les outils d'analytique, de télémétrie, de localisation.

Plateformes ciblées, par ordre de priorité : **macOS / Metal** (machine de référence),
puis Windows / D3D12, puis Linux / Vulkan. Voir `docs/regles/08-machine-de-reference.md`.

## Quand un comportement est discutable

On ne le reproduit pas. On le **signale** dans la spec, section « Comportements
discutables », avec la raison : coût caché, surprise pour l'utilisateur, contrainte
historique. La proposition de remplacement appartient au design, pas à la spec.

À l'inverse, quand UE fait quelque chose de bien, on le note dans « Ce qu'Unreal fait
bien : la barre à dépasser ». Ce n'est pas un modèle à reproduire : c'est le niveau que
le moteur doit dépasser, par ses propres moyens et sous ses propres noms.

## Trace de lecture locale

Pendant la lecture, on tient `.ue-ref/lecture/<systeme>.md` (non versionné) :

- la liste des fichiers lus, avec une ligne de note chacun ;
- pour chaque section de la spec, les fichiers et symboles qui l'étayent ;
- ce qui n'a pas été lu et qui mériterait de l'être.

Cette trace sert à lever un doute plus tard sans tout relire. Elle peut contenir des
chemins et des noms de symboles. Elle ne contient **pas** de code recopié. Rien n'en
sort vers le dépôt.

## Hygiène

- Lecture seule : on ne modifie rien dans le source UE, on n'y écrit aucun fichier.
- On ne copie aucun fichier UE dans le dépôt, même temporairement.
- On ne colle pas de code UE dans une conversation destinée à produire du code Rust.
