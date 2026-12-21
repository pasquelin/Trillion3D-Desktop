# Rendu de la scène — 14. Découpage en lots … 14.1 Le chemin de la première image 3D (partie 2/2)
Index : [Sommaire et validation](001-renderer-sommaire-et-validation.md)

### 14.1 Le chemin de la première image 3D

**Le but** (DEC-316 : « voir le moteur 3D dans l'éditeur au plus vite ») : que le mainteneur voie le
moteur dessiner une scène 3D, sur la carte, le plus tôt possible. **Deux règles de ce design**, non de
DEC-316 : la première image se fait **sur l'architecture définitive**, et **rien de ce qu'on écrit pour
elle n'est à jeter**. Le premier lot de ce design est court ; ce qui fait la date, c'est ce qu'il
emploie des autres designs. Le chemin ci-dessous est le plus court qui tient ces deux règles ; les mêmes
lots servent `exemple-L3` de `presentation.md` (porte de P2) : rien n'y est fait pour la seule
démonstration.

**La porte.** Le code de **ce** design attend sa validation, que DEC-317 délègue à l'agent qui conduit. `shaders-et-pipelines.md` est VALIDÉ (DEC-318), par délégation du mainteneur à l'agent qui conduit : la porte des shaders ne reste plus au mainteneur. Restent à lui, hors du chemin de Metal, ses questions 1 (C-3 dans un monde ouvert), 5 (shaders en Rust) et 7 (DXC). **La question 10 du §13.4 est tranchée** (DEC-318) : les lots du chemin se fusionnent dès leur relecture complète, leur conformité et leur contrôle complet, **avant la porte de P1**, qui reste au mainteneur. **Plus aucun lot du chemin n'attend le mainteneur**, sauf la part DXIL de `shader-build-L1` (question 7), hors du chemin de Metal. La colonne « Sans le mainteneur ? » se lit donc : **oui**, pour chaque lot du chemin, une fois ses prérequis fusionnés.

**Le banc des shaders, cette nuit** (B-GPU-8, `bench/prep-shaders-metal`) : il ne mesure que les chaînes
dont les outils sont de licence admise ou déjà sur la machine : `slangc` (Slang vers `metallib` direct,
et vers MSL), `spirv-cross` (SPIR-V vers MSL), et `metal` et `metallib` de Xcode. Les chaînes par DXC et
par le convertisseur d'Apple (DXIL vers Metal) **attendent le mainteneur** (téléchargement et lecture de
leurs licences, T-GPU-14) ; le banc les déclare « non mesurées », sans conclure contre elles. Le banc ne choisit pas la chaîne : elle se choisit à la ligne 235, après la mesure sur le GPU (choix du mainteneur, 2026-12-21).

**Ordre 0 : ce qui doit être écrit ou validé, et son état réel, vérifié dans le code et dans git le 2026-12-21.**

| Prérequis | Pour quel lot | État |
|-----------|---------------|------|
| ce design | tous ceux de ce design | **VALIDÉ** le 2026-12-14 (DEC-317) ; ses règles R2.11 à R2.20 sont validées le 2026-12-21 |
| la question 10 (porte de P1) | les lots des autres designs du chemin | **tranchée** (DEC-318) : fusion avant la porte de P1 |
| `shaders-et-pipelines.md` | `gpu-L6`, `shader-L1`, `shader-build-L1`, `noyaux-L1`, `present-passe-finale`, `metal-dessin` | **VALIDÉ** (DEC-318) |
| ses demandes, telles que son §13.6 les nomme : à `gpu.md`, **G-S2, G-S3, G-S8 (a) et G-S9** (avant `gpu-L6`), G-S1, G-S5, G-S6 et G-S7 (hors du chemin), **G-S4 seulement sous la lecture (a) de sa question 1** ; à `core.md`, **les points (1) à (3)** (la fenêtre de chargement de la façade et son dépôt, `ToolRuns`, `programs_on_path`) ; à `workspace.md`, **l'amendement de précision** (la clé pour lancer l'éditeur et les exemples, `dev.program.launch`) ; à `ordonnanceur.md`, la fenêtre de préparation, **prérequis d'aucun lot** ; à `render-graph.md`, **rien pour S1** (la liste que tient la forme compilée, écrite par `graphe-L1`, est reçue telle quelle), un amendement en deux points pour le lot `graphe-accord-pipelines`, hors du chemin | `shader-L1`, `shader-build-L1`, `gpu-L6`, `metal-dessin`, les passes déclarées | **écrites et codées** pour le chemin : `gpu-L6` (`686c10b97`), `core-travail-de-fond` (`c63f23259`), `core-lancements-ponctuels` (`8d86d9c7e`), `core-porte-de-chargement` (`08b713820`), `shader-L1` (`24d991279`) ; `dev.program.launch` est à la spec 338, hors du chemin |
| **G-R2** (`gpu.md`) : dessiner et calculer sous Metal | `metal-pont-dessin`, `metal-dessin` | **écrite et codée** ([partie 042](../../P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/042-gpu-suite-metal-pont-l1-frontiere-metal.md)) ; `metal-pont-dessin` fusionné (`9db10a2fa`), `metal-dessin` fusionné (`e124880a1`, spec 331) |
| **F-R1** (`frame.md`) : le champ `instance` reste l'indice de l'entité | `frame-consommateurs` | **écrite et codée** : A55.1 ([partie 004](../../P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md)), `TransformRecord::instance` ; fusionné (`a9925f1a0`) |
| **F-R3** (`frame.md`) : les consommateurs des emplacements et les canaux d'un module | `frame-consommateurs`, `frame-canaux-modules` | **écrite et codée** : A55, A56 et A57 ([partie 002](../../P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md)), `SlotConsumer`, `ImageInput::feed_consumers`, `OutputBoard::add_consumer`, `ChannelOut` ; fusionnés (`a9925f1a0`, `10b44e7ab`). Aucun code livré ne l'appelle encore : c'est `present-consommateurs` |
| **G-R3** (`gpu.md`) : l'anneau d'envoi lu par un shader, une cible entière, l'image exportée | `gpu-besoins-du-rendu` | manquait ; **écrite le 2026-12-21, validée** ([partie 016](../../P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/016-gpu-api-publique.md)) ; non codée |
| **G6** (`gpu.md`, demande du graphe de rendu) : l'empreinte d'une ressource | `gpu-empreinte` | la lecture est codée dans chaque réalisation, la voie publique manquait ; **écrite le 2026-12-21, validée** ([partie 016](../../P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/016-gpu-api-publique.md)) ; non codée |
| le trajet d'un pas jusqu'à la carte (demandé par `frame.md` A55.12 (a)) | `rendu-L1` | manquait ; **écrit le 2026-12-21, validée** ([R2.11 à R2.20](003-architecture.md)) |
| F-R3 côté `present` et P-R3 (`presentation.md`, P-R1 tenue par P-R3) | `present-consommateurs`, `present-passe-finale` | **écrites et validées le 2026-12-21** ([partie 024](../../P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/024-presentation-api-publique.md), PC.1 à PC.19 et PF.1 à PF.22) ; **l'aspect par défaut de P-R3 validé par le mainteneur** (question 12 du §13.4, avec la question 10) |
| les deux demandes de `render-graph.md` (VALIDÉ, DEC-314) : F1 (`frame.md`, `OutputBoard::replace_graph`) et P1 (`presentation.md`, `present` construit son graphe par `RenderGraphs`) | `frame-graphe-remplace`, `graphe-sortie` | **F1 écrite et validée le 2026-12-21** (F1.1 à F1.20 de `frame.md`) ; **P1 écrite et validée le 2026-12-21** (P1.1 à P1.20 de `presentation.md`, R5.1 à R5.11 de `render-graph.md`) ; état d'avant : ni `replace_graph` dans `frame.md`, ni `RenderGraphs` dans `presentation.md` |
| le banc B-GPU-8 | `shader-build-L1` | **n'existe pas** : lot de mesures `bench-prep-shaders-metal` (`bench/prep-shaders-metal`), spec 324, à faire |
| `gpu-L3`, `gpu-L5`, `gpu-L6`, `gpu-L7`, `metal-L1`, `frame-etages-en-marche`, `frame-disparitions`, `geometrie-L1`, `graphe-L1`, `porte-chargement-modules` | `gpu-L5`, `gpu-L6`, `gpu-L7`, `metal-dessin`, `graphe-sortie`, `rendu-L1` | **fusionnés** |

En tout, les sept amendements écrits pour `shaders-et-pipelines.md` (`gpu.md` 67, `core.md` 90, `workspace.md` 53, `ordonnanceur.md` 72, `render-graph.md` (retenue de chargement), `shaders-et-pipelines.md` (création sous Metal) et la réécriture de ce §14.1), ceux de ce design (cinq) et les deux de `render-graph.md` (F1, P1) précèdent `rendu-L1`.

**Les lots, dans l'ordre.** Quatorze lots d'autres designs, plus `geometrie-L1` de celui-ci, précèdent
`rendu-L1` ; les **longs** sont `graphe-L1` (le socle du graphe de rendu), `shader-L1` (le module des
shaders) et `shader-build-L1` (la chaîne Slang vers trois API) ; les autres sont courts.

| Ordre | Lot | Design | Ce qu'il apporte à l'image | Attend | Sans le mainteneur ? |
|:---:|-----|--------|----------------------------|--------|:---:|
| 1 | `geometrie-L1` | ce design | les formes de base découpées en paquets, prêtes à envoyer | ce design validé ; crate pure, sans carte, **en parallèle de tout le reste** | oui |
| 1 | `metal-pont-dessin` | `gpu.md` (G-R2) | la frontière Metal qui sait dessiner et calculer, tables d'arguments et contrôle des accès compris | G-R2 validé ; une place de frontière (DEC-242) | oui |
| 1 | `gpu-L7` | `gpu.md` | les portées de temps de la carte | `gpu-L3` (fusionné) | oui |
| 1 | `frame-consommateurs` | `frame.md` (F-R1, F-R3) | les mouvements des objets lus par le rendu, sans copie | F-R1, F-R3 validés | oui |
| 1 | `bench-prep-shaders-metal` | `shaders-et-pipelines.md` (B-GPU-8) | la comparaison mesurée, sans GPU, des chaînes vers Metal admises (choix du mainteneur, 2026-12-21) | un agent de mesures ; la chaîne (4), par DXC, attend la question 7 | oui, tout de suite |
| 1 | `graphe-L1` | `render-graph.md` (VALIDÉ) | les passes déclarées, la liste des pipelines de chaque forme | lancé ; **fusion permise** (DEC-318) | oui |
| 1 | `core-travail-de-fond` | `core.md` (§15.84) | le travail de fond d'un module (lecture des paquets de shaders, tables refaites) ; le champ `indivisible` d'un travail | l'amendement 86 validé | oui |
| 1 | `core-lancements-ponctuels` | `core.md` (§15.88, partie B) | les compilateurs lancés sans attente, arbres arrêtés ; une seule recherche d'un programme dans le chemin | l'amendement 90 validé | oui |
| 1 | `core-porte-de-chargement` | `core.md` (§15.88, partie A) | la fenêtre de chargement de la façade et son dépôt | l'amendement 90 validé ; la fusion de `core-travail-de-fond`, `frame-canaux-modules`, `commandes-L6` et `doublons-43-charge-evenements` | oui |
| 2 | `gpu-L5` | `gpu.md` | la soumission qui reçoit les accès déclarés des bandes (vérificateur strict) | `gpu-L3` (fusionné) ; le premier `*-pont-L2` : `metal-pont-dessin` | oui |
| 2 | `frame-graphe-remplace`, `graphe-sortie` | `render-graph.md` | la fenêtre rendue par le graphe | `graphe-L1` ; F1 et P1 écrits et validés | oui |
| 2 | `gpu-besoins-du-rendu` | `gpu.md` (G-R3) | la caméra et les placements lus par les shaders ; la cible du tampon de visibilité ; la capture | G-R3 validée ; `metal-dessin` (fusionné) ; jamais en même temps que `graphe-sortie` | oui |
| 3 | `gpu-empreinte` | `gpu.md` (G6) | la profondeur transitoire acceptée par le graphe | G6 validée ; `graphe-sortie` | oui |
| 2 | `gpu-L6` | `gpu.md` | les types d'un pipeline, sa création en fond, le sceau vérifié par le moteur de référence | `gpu-L3` (fusionné) ; **G-S2, G-S3, G-S8 (a) et G-S9 validés** (`gpu.md` amendement [`066-ce-que-shaders-et-pipelines-md-demande-a-la-couche-gpu-g-s1`](../../P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/amendements/066-ce-que-shaders-et-pipelines-md-demande-a-la-couche-gpu-g-s1.md)) ; **`core-travail-de-fond`** (chaque création est un travail indivisible, amendement 67 ligne 7) ; **`metal-pont-dessin`** (il touche `src/lib.rs` et emploie `gpu.push_data_bytes`, amendement 65) | oui |
| 3 | `shader-L1` | `shaders-et-pipelines.md` | les pipelines demandés au chargement, jamais pendant le jeu | `gpu-L6`, `core-travail-de-fond` ; il **n'attend plus** l'amendement d'`ordonnanceur.md` | oui |
| 3 | `metal-dessin` | `gpu.md` (G-R2) | les dessins et lancements encodés sous Metal | `metal-L1` (fusionné), `metal-pont-dessin`, `gpu-L6`, `gpu-L5`, `gpu-L7` | oui |
| 3 | `present-consommateurs` | `presentation.md` (F-R3) | les mouvements pris à la tête de l'image | `frame-consommateurs`, `graphe-sortie` ; son temps 1 (la boucle d'image) dès `frame-graphe-remplace` | oui |
| 4 | `shader-build-L1` | `shaders-et-pipelines.md` | les shaders écrits en Slang, compilés pour Metal, signés par la clé de la machine | `shader-L1` ; `bench-prep-shaders-metal` publié ; `core-lancements-ponctuels` ; l'amendement de précision de `workspace.md` amendement [`052-lancer-l-editeur-ou-un-exemple-avec-la-cle-de-la-machine-dev`](../../P1-coeur-du-moteur/008-modules-et-compilation/amendements/052-lancer-l-editeur-ou-un-exemple-avec-la-cle-de-la-machine-dev.md) ; il **n'attend plus** d'amendement de `workspace.md` sur les essais sans carte (ils vont sous le garde `sealed-draw`) ; la part DXIL attend la question 7 | oui pour Metal et Vulkan |
| 4 | `noyaux-L1` | `gpu.md` | somme préfixe, tri, encodage des arguments (pour `rendu-L2`, pas pour la première image) | `gpu-L6` ; `shader-L1` | oui |
| 5 | `porte-chargement-modules` | `core.md` (§15.88, point 5) ; `render-graph.md` (partie « retenue de chargement ») | la liste de chaque forme remise à `shader`, la porte attendue avant `mark_loading_done` | `core-porte-de-chargement`, `gpu-L6`, `graphe-L1`, `graphe-compilation-de-fond`, `shader-L1` | oui |
| 5 | `present-passe-finale` | `presentation.md` (P-R3) | la passe finale jouée dans l'image et copiée, en SDR | `present-consommateurs` (mêmes fichiers), `graphe-sortie` ; `shader-build-L1` pour son temps 2 seulement | oui |
| 6 | **`rendu-L1`** | ce design | **la première image 3D**, dans la fenêtre de `examples/p3-premiere-scene` | tout ce qui précède, **sauf `noyaux-L1`** ; **avec `porte-chargement-modules`** | **non** (par ses dépendances) |
| 7 | `calibreur-apercu`, temps 2b « Première scène du rendu » | `mires.md`, `editeur.md` (E-R1) | **la même scène lancée depuis l'éditeur**, par son calibreur | `rendu-L1` ; le temps 2 de `calibreur-apercu` | — |
| 7 | `rendu-L2` | ce design | rien n'est refait quand rien ne bouge ; deux faces ; élimination plus fine | `rendu-L1`, `noyaux-L1` | — |
| 8 | `rendu-aides` | ce design | la grille et les poignées dessinées par le moteur | `rendu-L2` | — |
| 9 | `editeur-vue-rendu` (pas 10) | `editeur.md` | **la vue 3D de l'éditeur dessinée par le moteur**, sans copie ; la vue provisoire retirée | `rendu-L2`, `rendu-aides` ; le pas 9 (`editeur-affichage`) | — |
| après | `graphe-accord-pipelines` | `render-graph.md` (§13.6 de `shaders-et-pipelines.md`) | le refus nommé d'un écart de cibles, les replis déclarés d'eux-mêmes | `graphe-L1`, `gpu-L6` | oui ; **hors du chemin** : la première image a un inventaire complet et n'emploie pas le repli |
| hors du chemin | `outils-lancer-avec-la-cle` | `workspace.md` amendement [`052-lancer-l-editeur-ou-un-exemple-avec-la-cle-de-la-machine-dev`](../../P1-coeur-du-moteur/008-modules-et-compilation/amendements/052-lancer-l-editeur-ou-un-exemple-avec-la-cle-de-la-machine-dev.md) | l'éditeur et les exemples lancés en développement avec la clé de la machine, par `dev.program.launch` | `core-lancements-ponctuels`, `commandes-L6`, `shader-build-L1` | oui |
| hors du chemin | `metal-concurrence-porte`, `taches-pret-de-preparation` ; `metal-pipelines-asynchrones` (la forme asynchrone, mesurée contre le travail indivisible par B-GPU-7, la plus rapide gardée) | `gpu.md` (§15.66 ligne 6), `ordonnanceur.md` (§15.72) | la compilation concurrente maximale de Metal pendant une porte ; toute la machine pour préparer à l'écran de chargement (fils de préparation) | leurs lignes (`taches-pret-de-preparation` après `core-porte-de-chargement`, `shader-L1` et `gpu-L6`) ; prérequis d'aucun lot du chemin | oui |

**Après la première image : l'EDR** (le second temps de la passe finale, §3.20). Ces lots ne retardent
pas la première image ; ils allument `compose` sous Metal et le prolongement EDR :

| Lot | Design | Ce qu'il apporte | Attend | État le 2026-12-14 |
|-----|--------|------------------|--------|--------------------|
| `gpu-L4b` | `gpu.md` (§15.16) | l'image acquise comme cible (chemins `compose` et `direct`) | `gpu-L4` (fusionné) | **pas lancé** |
| `metal-pont-image-cible` | `gpu.md` (§15.16) | la part `compose` de la frontière Metal | `metal-pont-surface`, `metal-pont-images` (fusionnés) | **fusionné** (`6d96dd8fd`) |
| `metal-L2`, part `compose` | `gpu.md` (§15.16) | `compose` sous Metal | `gpu-L4b`, `metal-pont-image-cible` (fusionné), `metal-L1`, et les dépendances de `metal-L2` | **pas lancé** |
| `presentation-L2` | `presentation.md` | la suite de la présentation, prérequis de L4 | `presentation-L1` et ses autres dépendances | **pas lancé** |
| `presentation-L4` | `presentation.md` | la lecture des profils HDR, du pic et du blanc de papier | `presentation-L2`, `gpu-L4b`, `gpu-L5`, `frame-presentation-tardive`, `metal-pont-L2`, les premiers lots de `render-graph.md` et `shaders-et-pipelines.md` | **pas lancé** |

**Ce que cela change à la date de la première image.** Deux lots courts s'ajoutent au chemin, `core-porte-de-chargement` (parallèle, à l'ordre 1) et `porte-chargement-modules` (court, après `shader-L1`) : sans eux, personne n'appelle `mark_loading_done` et la porte des pipelines ne retient pas le chargement (`core.md` `005-commandes-la-porte-unique-et-l-enveloppe.md` §3.8.3, point 1). `gpu-L6` attend en plus `core-travail-de-fond`, déjà un prérequis de `shader-L1`, à l'ordre 1. Aucun lot n'attend plus le mainteneur.

**Ce qu'on voit à la fin de `rendu-L1`** : une fenêtre du moteur, sur la machine de mesure, qui montre un
sol et une vingtaine de formes de base (boîtes, sphères, cylindres, cônes, capsules, tores) de couleurs
différentes, à leur place, en perspective, éclairées par un soleil et la lumière d'un ciel (ombrées sur
la face opposée au soleil, sans ombre portée, sans reflet, sans matière : P3c et `eclairage.md`). On
tourne autour par une commande ; on déplace, ajoute ou retire un objet par les commandes du monde, et
l'image le suit à l'image suivante. Les comptes (`render.scene.get`, `render.cull.stats`) disent combien
d'objets et de paquets sont dessinés, en **un seul ordre de dessin**. À la fin du temps 2b de `calibreur-apercu`,
la même fenêtre s'ouvre depuis l'éditeur ; au pas 10, la scène de l'éditeur elle-même est dessinée par le
moteur dans sa vue 3D.

**Ce que fait la carte, et pas le processeur, dès cette première image** : la scène reste sur la carte
(un objet qui bouge envoie 64 octets), la carte choisit ce qui est dans le champ, écrit elle-même le
nombre d'objets à dessiner, et le processeur n'enregistre qu'un dessin par vue, quel que soit le nombre
d'objets. C'est la forme définitive ; les lots suivants l'affinent sans la changer.

**Après l'image** : les autres lots partent en parallèle après `rendu-L2`, sur leurs fichiers neufs et
leurs coutures ; `rendu-mobiles`, `rendu-occlusion` et `rendu-blocs` d'abord, parce que C-S1 et C-5 en
dépendent ; `rendu-niveaux` dès `geometrie-niveaux` ; `bench-rendu`, `bench-cmp` (CMP-1) et, après
`rendu-hierarchie`, `rendu-flux-geometrie`, `rendu-tramage-micro` et `geometrie-compacte`,
`bench-cmp-massive` (CMP-2), pour la comparaison chiffrée avec le moteur étudié (géométrie dense).

