# Méthode de lecture du code de l'app de référence

> Autorité : `docs/regles/00-brief.md`, section « Méthode de lecture du code de l'app de référence ».
> S'applique à tout agent qui ouvre le source : le lecteur-spec d'abord, mais aussi
> l'architecte et l'implémenteur, qui peuvent le lire pour comprendre (DEC-017).
> Lire sert à faire mieux, jamais à faire pareil.

## Où est le source

Le chemin local du source de l'app de référence n'est pas versionné. Il est écrit dans
`.ue-ref/chemins.md` (dossier ignoré par git). Version lue : **version 5.8 de l'app de référence**.

La carte « chantier → modules à lire » est dans `docs/regles/17-carte-de-lecture-de-l-app-de-reference.md`.
Elle reste au niveau des modules : aucun nom de fichier.

## Lancer de l'app de référence pour comprendre (DEC-068)

Lire reste la méthode. Quand la lecture ne suffit pas à saisir un fonctionnement
d'ensemble — l'enchaînement d'un outil de l'éditeur, le comportement visible d'un système,
ce qu'un réglage change à l'écran — un agent peut **ouvrir et exécuter l'app de référence** sur la
machine de mesure. Le mainteneur l'autorise : c'est permis quand il faut vraiment
comprendre.

| Règle | Détail |
|-------|--------|
| En dernier recours | On lance l'app de référence quand une question précise n'a pas de réponse dans le source. La question s'écrit avant, dans la trace locale. |
| Observer, pas emporter | Aucune capture, aucun asset, aucun fichier de l'app de référence n'entre dans le dépôt. Seule exception : les images de nos scènes de comparaison rendues par l'app de référence, que les bancs `cmp-*` et les rapports publient côte à côte avec les nôtres (`05-criteres-chiffres.md`) ; ce sont des rendus de nos scènes, pas des captures de son éditeur ni de son contenu. Ce qu'on a compris s'écrit dans la spec, en mots propres, comme **constat d'observation**, distinct d'un constat de lecture. |
| Mêmes interdits | Nos noms, jamais pareil : un nom de panneau, de menu ou d'outil vu à l'écran ne passe pas plus dans le moteur qu'un nom lu dans le source. |
| Rien n'est modifié | Un projet d'essai, s'il en faut un, vit hors du dépôt et hors du dossier de l'app de référence. On ne touche ni à son installation ni à son source. |
| Jamais pendant un banc | L'app de référence ouvert fausse toute mesure. Un seul banc à la fois, et rien d'autre sur la machine. |
| Pas une mesure | Observer n'est pas mesurer. La comparaison chiffrée suit le protocole des bancs `cmp-*` (DEC-050). |

L'emplacement de l'application est celui du source, noté dans `.ue-ref/chemins.md`.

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
- Ce qui est hors cible : OpenGL, Direct3D 11 et les chemins dépréciés. Les consoles, les
  mobiles et la réalité virtuelle et augmentée sont des cibles (DEC-148, DEC-182, DEC-184).
- Les variantes éditeur d'un système runtime, sauf pour la spec de l'éditeur.
- Les outils d'analytique, de télémétrie, de localisation.

Plateformes ciblées, toutes à égalité, sans ordre de priorité (DEC-148) : Windows et Xbox
(D3D12), Linux et Android (Vulkan), macOS, iOS et iPadOS (Metal), PlayStation, et la
réalité virtuelle et augmentée (P2 et P3, DEC-182). La machine de mesure du moment n'en
est pas une référence : voir `docs/regles/08-machine-de-reference.md`.

## Quand un comportement est discutable

On ne le reproduit pas. On le **signale** dans la spec, section « Comportements
discutables », avec la raison : coût caché, surprise pour l'utilisateur, contrainte
historique. La proposition de remplacement appartient au design, pas à la spec.

À l'inverse, quand l'app de référence fait quelque chose de bien, on le note dans « Ce que l'app de référence fait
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

- Lecture seule : on ne modifie rien dans le source de l'app de référence, on n'y écrit aucun fichier.
- On ne copie aucun fichier de l'app de référence dans le dépôt, même temporairement.
- On ne colle pas de code de l'app de référence dans une conversation destinée à produire du code Rust.
