# renderer — 14. Découpage en lots … 14.1 Le chemin de la première image 3D (partie 2/2)
Index : [renderer.md](001-renderer-sommaire-et-validation.md)

### 14.1 Le chemin de la première image 3D

**Le but** (DEC-316 : « voir le moteur 3D dans l'éditeur au plus vite ») : que le mainteneur voie le
moteur dessiner une scène 3D, sur la carte, le plus tôt possible. **Deux règles de ce design**, non de
DEC-316 : la première image se fait **sur l'architecture définitive**, et **rien de ce qu'on écrit pour
elle n'est à jeter**. Le premier lot de ce design est court ; ce qui fait la date, c'est ce qu'il
emploie des autres designs. Le chemin ci-dessous est le plus court qui tient ces deux règles ; les mêmes
lots servent `exemple-L3` de `presentation.md` (porte de P2) : rien n'y est fait pour la seule
démonstration.

**La porte.** Le code de **ce** design attend sa validation, que DEC-317 délègue à l'agent qui
conduit. **Deux portes restent au mainteneur** : celle de P1, pour les lots du chemin qui en relèvent
(question 10 du §13.4, recommandation : oui, comme DEC-258) ; et celle de `shaders-et-pipelines.md`, qui
n'est pas validé et que DEC-317 ne délègue pas : tout ce qui compile ou crée un shader l'attend. Cela
partage le chemin en trois :

- **peut partir sans le mainteneur** : `geometrie-L1` (de ce design, dès sa validation) ;
  `metal-pont-dessin` (une crate-frontière, partie avant la porte de P1 par DEC-242, dès G-R2 validé) ;
  `frame-consommateurs` (un lot de `frame.md`, design de P1, dès F-R1 et F-R3 validés) ;
  `bench-prep-shaders-metal` (un banc préparatoire sur des outils tiers) ;
- **attend le mainteneur, porte de P1 seule (question 10)** : `graphe-L1` (**lancé par l'agent qui
  conduit sur sa lecture de DEC-316** : il se code sur sa branche `lot/graphe-L1`, **il n'est pas
  fusionné avant la réponse**), `frame-graphe-remplace`, `graphe-sortie`, `present-consommateurs`,
  `gpu-L5` (après `metal-pont-dessin`), `gpu-L7` ;
- **attend le mainteneur, les deux portes** (celle de `shaders-et-pipelines.md` **et** celle de P1, la
  question 10 les couvrant pour la porte de P1) : `gpu-L6`, `noyaux-L1`, `metal-dessin`, `shader-L1`,
  `shader-build-L1`, `present-passe-finale` ; et donc `rendu-L1`, qui n'attend lui-même que la
  validation de ce design et ces lots.

**Le banc des shaders, cette nuit** (B-GPU-8, `bench/prep-shaders-metal`) : il ne mesure que les chaînes
dont les outils sont de licence admise ou déjà sur la machine : `slangc` (Slang vers `metallib` direct,
et vers MSL), `spirv-cross` (SPIR-V vers MSL), et `metal` et `metallib` de Xcode. Les chaînes par DXC et
par le convertisseur d'Apple (DXIL vers Metal) **attendent le mainteneur** (téléchargement et lecture de
leurs licences, T-GPU-14) ; le banc les déclare « non mesurées », sans conclure contre elles.

**Ordre 0 : ce qui doit être écrit ou validé, et son état réel le 2026-12-14.**

| Prérequis | Pour quel lot | État |
|-----------|---------------|------|
| ce design | tous ceux de ce design | brouillon ; validation déléguée à l'agent qui conduit (DEC-317), après trois conformités |
| la question 10 (porte de P1) | les lots des autres designs du chemin : `graphe-L1` (fusion), `frame-graphe-remplace`, `graphe-sortie`, `present-consommateurs`, `gpu-L5`, `gpu-L7`, et, après la porte des shaders, `gpu-L6`, `noyaux-L1`, `metal-dessin`, `shader-L1`, `shader-build-L1`, `present-passe-finale` | **posée au mainteneur**, avec la question 12 (P-R3) |
| `shaders-et-pipelines.md` | `gpu-L6`, `shader-L1`, `shader-build-L1`, `noyaux-L1`, `present-passe-finale`, `metal-dessin` | **brouillon à sa porte** (`cdc256433`, huit questions au mainteneur) ; non délégué |
| ses six demandes : S1 à `render-graph.md` ; l'amendement d'`ordonnanceur.md` ; l'amendement de `workspace.md` ; G-S2, G-S3, G-S4 à `gpu.md` | `shader-L1`, `shader-build-L1`, `gpu-L6`, `metal-dessin`, les passes déclarées | **non écrites** : après la validation de `shaders-et-pipelines.md` |
| les cinq demandes de ce design sur le chemin : G-R2 (`gpu.md`) ; F-R1 et F-R3 (`frame.md`) ; F-R3 côté `present` et P-R3 (`presentation.md`, P-R1 tenue par P-R3) | `metal-pont-dessin`, `metal-dessin`, `frame-consommateurs`, `present-consommateurs`, `present-passe-finale` | **non écrites** : à écrire par l'architecte ; G-R2, F-R1 et F-R3 validés par l'agent qui conduit (DEC-233) ; **P-R3 validée par le mainteneur** (question 12 du §13.4, avec la question 10) |
| les deux demandes de `render-graph.md` (VALIDÉ, DEC-314) : F1 (`frame.md`, `OutputBoard::replace_graph`) et P1 (`presentation.md`, `present` construit son graphe par `RenderGraphs`) | `frame-graphe-remplace`, `graphe-sortie` | **non écrites** : ni `replace_graph` dans `frame.md`, ni `RenderGraphs` dans `presentation.md` |
| le banc B-GPU-8 | `shader-build-L1` | **n'existe pas** : lot de mesures `bench-prep-shaders-metal` (`bench/prep-shaders-metal`), partie admise cette nuit |
| `gpu-L3`, `metal-L1`, `frame-etages-en-marche`, `frame-disparitions` | `gpu-L5`, `gpu-L6`, `gpu-L7`, `metal-dessin`, `graphe-sortie`, `rendu-L1` | **fusionnés** |

En tout, **treize amendements** sont à écrire avant `rendu-L1` : six pour `shaders-et-pipelines.md`, cinq
de ce design, deux de `render-graph.md`.

**Les lots, dans l'ordre.** Quatorze lots d'autres designs, plus `geometrie-L1` de celui-ci, précèdent
`rendu-L1` ; les **longs** sont `graphe-L1` (le socle du graphe de rendu), `shader-L1` (le module des
shaders) et `shader-build-L1` (la chaîne Slang vers trois API) ; les autres sont courts.

| Ordre | Lot | Design | Ce qu'il apporte à l'image | Attend | Sans le mainteneur ? |
|:---:|-----|--------|----------------------------|--------|:---:|
| 1 | `geometrie-L1` | ce design | les formes de base découpées en paquets, prêtes à envoyer | ce design validé ; crate pure, sans carte, **en parallèle de tout le reste** | oui |
| 1 | `metal-pont-dessin` | `gpu.md` (G-R2) | la frontière Metal qui sait dessiner et calculer, tables d'arguments et contrôle des accès compris | G-R2 validé ; une place de frontière (DEC-242) | oui |
| 1 | `gpu-L7` | `gpu.md` | les portées de temps de la carte | `gpu-L3` (fusionné) | **non** (porte de P1) |
| 1 | `frame-consommateurs` | `frame.md` (F-R1, F-R3) | les mouvements des objets lus par le rendu, sans copie | F-R1, F-R3 validés | oui |
| 1 | `bench-prep-shaders-metal` | `shaders-et-pipelines.md` (B-GPU-8) | le choix mesuré de la chaîne vers Metal, parmi les chaînes admises | un agent de mesures | oui (banc préparatoire) |
| 1 | `graphe-L1` | `render-graph.md` (VALIDÉ) | les passes déclarées, la mémoire de l'image | lancé ; **fusion après la question 10** | **non** (porte de P1) |
| 2 | `gpu-L5` | `gpu.md` | la soumission qui reçoit les accès déclarés des bandes (vérificateur strict) | `gpu-L3` (fusionné) ; le premier `*-pont-L2` : `metal-pont-dessin` | **non** (porte de P1) |
| 2 | `frame-graphe-remplace`, `graphe-sortie` | `render-graph.md` | la fenêtre rendue par le graphe | `graphe-L1` ; F1 et P1 écrits et validés | **non** (porte de P1) |
| 2 | `gpu-L6` | `gpu.md` | les pipelines natifs créés en fond | `gpu-L3` (fusionné) ; `shaders-et-pipelines.md` validé, G-S2 à G-S4 | **non** (les deux portes) |
| 3 | `shader-L1` | `shaders-et-pipelines.md` | les pipelines demandés au chargement, jamais pendant le jeu | `gpu-L6` ; l'amendement d'`ordonnanceur.md` | **non** (les deux portes) |
| 3 | `metal-dessin` | `gpu.md` (G-R2) | les dessins et lancements encodés sous Metal | `metal-L1` (fusionné), `metal-pont-dessin`, `gpu-L6`, `gpu-L5`, `gpu-L7` | **non** (les deux portes) |
| 3 | `present-consommateurs` | `presentation.md` (F-R3) | les mouvements pris à la tête de l'image | `frame-consommateurs`, `graphe-sortie` | **non** (porte de P1) |
| 4 | `shader-build-L1` | `shaders-et-pipelines.md` | les shaders écrits en Slang, compilés pour Metal | `shader-L1` ; `bench-prep-shaders-metal` publié ; l'amendement de `workspace.md` | **non** (les deux portes) |
| 4 | `noyaux-L1` | `gpu.md` | somme préfixe, tri, encodage des arguments (pour `rendu-L2`, pas pour la première image) | `gpu-L6` ; `shaders-et-pipelines.md` validé et son premier lot | **non** (les deux portes) |
| 5 | `present-passe-finale` | `presentation.md` (P-R3) | la passe finale **jouée dans l'image et copiée** (`copy`), en SDR : l'image linéaire montrée juste à l'écran | `shader-build-L1`, `graphe-sortie` | **non** (les deux portes) |
| 6 | **`rendu-L1`** | ce design | **la première image 3D**, dans la fenêtre de `examples/p3-premiere-scene` | tout ce qui précède, sauf `noyaux-L1` | **non** (par ses dépendances) |
| 7 | `calibreur-apercu`, temps 2b « Première scène du rendu » | `mires.md`, `editeur.md` (E-R1) | **la même scène lancée depuis l'éditeur**, par son calibreur | `rendu-L1` ; le temps 2 de `calibreur-apercu` | — |
| 7 | `rendu-L2` | ce design | rien n'est refait quand rien ne bouge ; deux faces ; élimination plus fine | `rendu-L1`, `noyaux-L1` | — |
| 8 | `rendu-aides` | ce design | la grille et les poignées dessinées par le moteur | `rendu-L2` | — |
| 9 | `editeur-vue-rendu` (pas 10) | `editeur.md` | **la vue 3D de l'éditeur dessinée par le moteur**, sans copie ; la vue provisoire retirée | `rendu-L2`, `rendu-aides` ; le pas 9 (`editeur-affichage`) | — |

**Après la première image : l'EDR** (le second temps de la passe finale, §3.20). Ces lots ne retardent
pas la première image ; ils allument `compose` sous Metal et le prolongement EDR :

| Lot | Design | Ce qu'il apporte | Attend | État le 2026-12-14 |
|-----|--------|------------------|--------|--------------------|
| `gpu-L4b` | `gpu.md` (amendement 16) | l'image acquise comme cible (chemins `compose` et `direct`) | `gpu-L4` (fusionné) | **pas lancé** |
| `metal-pont-image-cible` | `gpu.md` (amendement 16) | la part `compose` de la frontière Metal | `metal-pont-surface`, `metal-pont-images` (fusionnés) | **fusionné** (`6d96dd8fd`) |
| `metal-L2`, part `compose` | `gpu.md` (amendement 16) | `compose` sous Metal | `gpu-L4b`, `metal-pont-image-cible` (fusionné), `metal-L1`, et les dépendances de `metal-L2` | **pas lancé** |
| `presentation-L2` | `presentation.md` | la suite de la présentation, prérequis de L4 | `presentation-L1` et ses autres dépendances | **pas lancé** |
| `presentation-L4` | `presentation.md` | la lecture des profils HDR, du pic et du blanc de papier | `presentation-L2`, `gpu-L4b`, `gpu-L5`, `frame-presentation-tardive`, `metal-pont-L2`, les premiers lots de `render-graph.md` et `shaders-et-pipelines.md` | **pas lancé** |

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
`bench-cmp-massive` (CMP-2), pour la comparaison chiffrée avec le moteur étudié (amendement 3).

