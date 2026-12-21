# gpu — Annexe du §10 : la surface des crates-frontière, et l'audit de chaque appel natif et de chaque `unsafe` de structure (dossier DEC-086) (partie 7/7)
Index : [gpu.md](001-gpu-sommaire-et-validation.md)

**Les comptes** (après la relecture contre la table de recoupement, refaits par le amendement [`005-la-seconde-partie-de-metal-pont-l1-premier-temps-et-surface`](amendements/005-la-seconde-partie-de-metal-pont-l1-premier-temps-et-surface.md),
après son second contrôle, puis par le amendement [`007-les-reponses-aux-questions-10-11-et-12-openxr`](amendements/007-les-reponses-aux-questions-10-11-et-12-openxr.md) et ses retouches, puis par le amendement [`008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1`](amendements/008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1.md), par
un script qui lit la colonne « statut » de chaque ligne ; le amendement [`008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1`](amendements/008-le-premier-tour-de-la-relecture-complete-de-metal-pont-l1.md) n'ajoute ni fonction, ni
ligne, ni `unsafe` : il précise P72, P112, P176, P180 et P189, et F13 nomme deux appels de plus,
`readback_slot` et `readback_slot_in`, sans appel natif, donc sans ligne) : 34 fonctions, 207 lignes, dont 204 préconditions et 3 lignes
retirées
(P192, P193, P195 : le bloc des heures de présentation, remplacé par la voie sûre, P149 ; la
numérotation est gardée). *(amendement [`064-ce-que-le-lot-metal-pont-dessin-a-trouve-en-codant-15-61`](amendements/064-ce-que-le-lot-metal-pont-dessin-a-trouve-en-codant-15-61.md), ligne 17)* : deux lignes de plus, P214 et P215, que
le amendement [`061-le-dessin-sous-metal-en-premier-deux-lots-courts-metal-pont`](amendements/061-le-dessin-sous-metal-en-premier-deux-lots-courts-metal-pont.md) (ligne 10 (b) et (c)) annonçait ; P210 à P213 ne sont pas prises ici. Treize `unsafe` de structure : P171 à P179, les marques `Send` et `Sync`,
et P186 à P189, le délégué du lien d'affichage ; les `unsafe` neufs du amendement [`005-la-seconde-partie-de-metal-pont-l1-premier-temps-et-surface`](amendements/005-la-seconde-partie-de-metal-pont-l1-premier-temps-et-surface.md) sont rangés
sous la fonction dont ils sont la précondition : P190, F12 ; P191, F21 (P194, F3, n'a pas
d'`unsafe`). P180, la résidence sous Metal, P181, les objets à libérer plus tard, P182, le tas
lâché par son créateur, et P183, le point de service lâché, viennent du amendement [`002-ce-que-la-premiere-partie-de-metal-pont-l1`](amendements/002-ce-que-la-premiere-partie-de-metal-pont-l1.md) ; P184,
l'événement qu'une attente ou un signal nomme, P185, le contrôle du lien d'affichage, et P186 à P189,
du amendement [`003-cinq-precisions-venues-de-la-seconde-partie-de-metal-pont-l1`](amendements/003-cinq-precisions-venues-de-la-seconde-partie-de-metal-pont-l1.md) ; P190, P191 et P194, du amendement [`005-la-seconde-partie-de-metal-pont-l1-premier-temps-et-surface`](amendements/005-la-seconde-partie-de-metal-pont-l1-premier-temps-et-surface.md) ; P196 à P200, la session d'un casque
(F33 et la surface d'un runtime), du amendement [`007-les-reponses-aux-questions-10-11-et-12-openxr`](amendements/007-les-reponses-aux-questions-10-11-et-12-openxr.md), qui fait aussi passer P113 à la possession ;
P201 à P203 (les `unsafe` de la voie du casque sous Direct3D 12 et sous `XR_KHR_vulkan_enable2`)
et P204 à P206 (F34, les services de composition), et P207 (chaque message natif existe sur
les systèmes où il est compilé), de ses retouches.
- **35** tenues par le compilateur : 13 par le type (P189 en plus), 22 par la possession (P183,
  puis P184, puis P194, puis P113 et P198 en plus) ;
- **32** tenues par la frontière, qui calcule elle-même la valeur contrainte (P181, puis P186 à
  P188, puis P191 en plus ; P84 passe au contrôle) ;
- **106** tenues par un contrôle de la frontière (P170, l'attache de la couche, lue, P180 et P182
  en plus, puis P185, puis P190 et P84, puis P197 et P200), toujours actif (dont P102, dont la limite d'un
  fichier forgé exprès est déclarée, DEC-241) ; chacune renvoie, dans sa
  dernière colonne, à la section ou à la ligne de la table par classes qui écrit ce contrôle et
  son coût ;
- **0** tenue seulement en développement : P58, la barrière d'étages, est tenue par le contrôle
  des accès déclarés (DEC-241) ;
- **5** non tenues en production : P168, l'alias sans coupure `Alias` (§3.9), et quatre de la
  classe « ce que fait la carte », limite connue du mainteneur à la validation (DEC-241) : P16 (un shader qui lit un indice périmé pendant la mise à jour de sa case), P47
  et P50 (le contenu des tampons et des arguments que le GPU lit), P144 (l'indice du niveau 2,
  borné par notre noyau, mais qu'un autre shader pourrait récrire). P18 n'en est plus : les
  artefacts sont scellés (§3.14) ;
- **24** non vérifiées, chacune avec le lot qui la lira et, pour Apple, ce qui manque après la
  lecture du 2026-11-27 (P196 et P199, la création d'une session de casque, `vulkan-pont-xr` et
  `d3d12-pont-xr`, dont la fonction reste bloquée d'ici là ; P113 n'en est plus ; par les
  retouches du amendement [`007-les-reponses-aux-questions-10-11-et-12-openxr`](amendements/007-les-reponses-aux-questions-10-11-et-12-openxr.md), P201, P202 et P203, mêmes lots, et P204, P205 et P206,
  `metal-pont-xr`, toutes dans la liste du verrou de leur carte, et P207, la relecture message par
  message des frontières d'Apple, `metal-pont-L1`) : P36 (la mémoire projetée après une
  perte, lots `*-L4`), P88 (le fil qu'impose le système pour la surface, Vulkan et Direct3D 12 : lots `*-L1` et
  `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` ; Metal, lu), P91 (la validité d'une poignée importée, `gpu-L9` et lots `*-L4`), P109
  (les marqueurs de faible latence, lot de `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md`), P146 (la validité d'un compteur importé, `gpu-L9` et lots `*-L4`), P148 (les transferts de la
  surface partagée et la confiance entre les deux processus, `gpu-L9` et `vulkan-L4`), P157 (l'image
  du lien d'affichage non présentée, `metal-L1`), P161 (la chaîne de composition, `d3d12-L4`), P165
  (la libération d'une image sans présentation, `vulkan-L4`), P167 (la boîte aux lettres, lots
  `*-L2`), P171, P174 et P177 (les règles de fil d'Apple pour les ressources employées sans
  changement, le passage d'un allocateur de Metal 4 d'un fil à l'autre, et l'image à présenter :
  aucune page d'Apple ne les écrit ; `metal-pont-L1` et `metal-L1`), P178 (les marques de
  `windows`, `d3d12-pont-L1`), P179 (les tables d'arguments de Metal 4, `metal-pont-L2`). P170
  n'en est plus : la procédure d'attache est lue (amendement [`002-ce-que-la-premiere-partie-de-metal-pont-l1`](amendements/002-ce-que-la-premiere-partie-de-metal-pont-l1.md), ligne 17). Onze lignes tenues
  autrement gardent une part non vérifiée, dite dans leur texte (les huit d'avant le amendement [`007-les-reponses-aux-questions-10-11-et-12-openxr`](amendements/007-les-reponses-aux-questions-10-11-et-12-openxr.md) : sept sous Metal, et P194, sous Vulkan et Direct3D 12) : P7 (ce que rend la
  création d'un tas trop grand), P139 (l'étage des attaches d'une passe de rendu), et, depuis
  le amendement [`003-cinq-precisions-venues-de-la-seconde-partie-de-metal-pont-l1`](amendements/003-cinq-precisions-venues-de-la-seconde-partie-de-metal-pont-l1.md), P155 (les bornes de la plage de cadences, qu'aucune fiche lue n'écrit), P184
  (qu'un command buffer ou une file retienne l'événement, que les fiches n'écrivent pas : la
  possession le rend sans objet) et P189 (le fil où le système appelle le délégué, qu'Apple
  n'écrit pas : le type rend le corps sûr sur tout fil), et, du amendement [`005-la-seconde-partie-de-metal-pont-l1-premier-temps-et-surface`](amendements/005-la-seconde-partie-de-metal-pont-l1-premier-temps-et-surface.md), P180 (le retrait
  de l'ensemble de résidence de la couche pendant qu'un lot est en vol), P190 (la durée de
  validité du pointeur de `contents()`) et P194 (les règles de destruction de Vulkan et de
  Direct3D 12, non relues mot à mot), et, du amendement [`007-les-reponses-aux-questions-10-11-et-12-openxr`](amendements/007-les-reponses-aux-questions-10-11-et-12-openxr.md), P113 (les images après la destruction
  de leur chaîne), P197 (la règle de Direct3D 12, et qu'aucune voie sûre de la crate `openxr` ne
  rende une session typée depuis l'enveloppe) et P200 (les états attendus sous Direct3D 12) : onze
  lignes en tout ;
  P139 repose en plus sur une lecture interprétée de la page d'Apple (« relevant »), avec sa voie
  prudente ;
- **2** sans objet : P61 (sauter un transfert de propriété n'est pas un appel invalide, d'après
  la spécification lue) et P106 (sans graphes de travail, aucun appel natif).

Les lignes tenues par un contrôle qui s'appuient sur une règle non relue mot à mot aujourd'hui
le disent dans leur texte (« non relue », avec le lot qui la relira).

**Les valeurs fournies par l'appelant que l'API contraint** (colonne « Valeur de »), qui ont
fait naître la classe neuve de la table : P7, P10, P19, P45, P48, P53, P74, P111. Chacune est
comparée à la limite lue ou à la constante imposée, sauf P7 sous Metal, où aucune limite de
tas n'est lue (amendement [`002-ce-que-la-premiere-partie-de-metal-pont-l1`](amendements/002-ce-que-la-premiere-partie-de-metal-pont-l1.md)). La plus contrainte de toutes, la valeur
signalée (P73), ne vient plus de l'appelant ; la taille de la destination d'une compaction
(P125) non plus.

