# Étude de recherche : les arbres et les buissons en temps réel et en cinéma — partie 3/3
Index : [etude-arbres.md](002-etudes-etude-arbres.md)

## 6. Ce que l'interface de l'éditeur doit offrir pour les arbres et les buissons

### 6.1 Ce que font les autres (état de l'art de l'outil)

| Outil | Ce qu'il offre | Source | Limite relevée |
|---|---|---|---|
| L'app de référence, éditeur de végétation procédurale (PVE) | graphe de nœuds : croissance, semis de graines, maillage, palette de feuillage, export avec données de vent ; préréglages d'espèces | doc PVE 5.8 (2026-12-15) | expérimental ; assets de 5.7 illisibles en 5.8 ; « âge » en cycles, pas de taille réelle ; export figé |
| L'app de référence, mode Foliage | peinture, effacement, règles de pente, d'altitude, de couche, de collision, remplissage | spec `docs/specs/P6-monde-animation-audio-terrain-foules-film/030-terrain-et-vegetation/020-terrain-et-vegetation-sommaire-et-validation.md` (Flux E) | un composant par type et par cellule ; aperçu du coût absent |
| Le PCG de l'app de référence | graphe, GPU en bêta ; interopérabilité d'assemblages | docs PCG et assemblages | instances GPU sans collision, rayons, HLOD (étude de l'herbe) |
| SpeedTree (modeleur et SDK) | arbres paramétriques, saisons, vents, exports vers les moteurs ; Unity en a le SDK d'exécution | docs SpeedTree Runtime SDK 10 et modeleur 10 | outil payant ; le vent dépend du moteur ; aucune table de tailles réelles |
| Unity, terrain et SpeedTree | arbres peints, groupes de niveaux de détail, GPU Resident Drawer | docs Unity 6 | fondu animé qui coûte ou ne marche pas avec le dessin GPU ; ombre coupée à la main |
| Vegetation Studio Pro, Houdini | biomes, règles, masques ; scatter, USD `PointInstancer` | étude de l'herbe, 6.1 | outils tiers ou hors temps réel |
| Horizon / Guerrilla | outillage interne non publié | — | non vérifié |

Constat (**inférence**) : aucun de ces outils ne montre **le coût de la forêt en direct à côté de l'endroit où on la peint**, ni ne **vérifie la taille réelle** contre des relevés, ni ne propose **un profil jeu / cinéma** d'un clic, ni ne présente le **vent hiérarchique** visible dans la vue 3D.

### 6.2 Ce que l'interface doit offrir (une « interface enrichie »)

Tout est un **composant** (DEC-265) : champs, curseurs, listes, onglets sont ceux de l'interface commune, jamais dessinés à la main. Tout réglage vient du schéma (REG-9) ; toute action est une commande (règle 3).

1. **Palette d'espèces** : nom, aperçu 3D tournable, **hauteur adulte (médiane et enveloppe)**, diamètre, couronne, durée de vie, saison de feuillage, type de vent, **poids par couche de terrain**, pente et altitude permises, ombre tolérée (les espèces d'ombre poussent sous les autres), **source de la valeur** affichée (« relevé : … » ou « à renseigner »). Palettes préconfigurées par biome.
2. **Peuplement** : curseurs de **distribution d'âge** (histogramme éditable), dispersion de taille, compétition, agrégation ; bouton « tirer un autre peuplement » (nouvelle graine, **la graine est affichée et enregistrée**) ; aperçu d'une **coupe de forêt** (profil vu de côté) avec une silhouette de **personnage de 1,8 m** et une règle graduée.
3. **Peinture** : pinceau (taille, dureté, force, **densité en arbres par hectare**, affichée en direct), effacer, lisser, remplir par règle ; **non destructif** par couches (comme le terrain, T-EDI-23) ; volumes d'exclusion (routes, clairières) ; annulation par différences de cellules (T-EDI-4) ; **aperçu GPU immédiat**. Une retouche ne recalcule que la cellule touchée (D10).
4. **Contrôle de taille réelle** : « badge » sur chaque arbre et chaque modèle : vert si (H, D, CD) est dans l'enveloppe, orange si à 1 à 2 écarts-types, rouge au-delà (`grove.size.guard`) ; vue « tailles » qui colore toute la scène (trop grand, trop petit, juste) ; échelle réelle d'un modèle importé à confirmer (le mètre étalon).
5. **Variation** : curseurs de **nombre de modèles de base par espèce**, inclinaison, retrait de branches, teinte, densité de feuilles ; **mosaïque de contrôle** : 16 instances de l'espèce côte à côte pour vérifier à l'œil que « ce n'est pas tous pareils » ; indicateur de **répétition** (distance minimale en pixels entre deux instances identiques visibles).
6. **Éditeur d'arbre unique** : paramètres de croissance (tronc, branches, feuilles, dominance apicale), **graine**, âge en **années** (avec la courbe de l'espèce) ; régénérer ; **retoucher à la main** (élaguer une branche, courber, ajouter une pièce) sans casser l'arbre généré (calques non destructifs) ; import d'un arbre (maillage, squelette, USD) avec **liaison aux os**.
7. **Aperçu des niveaux de détail** : vue colorée des représentations (R0 à R4), nombre de feuilles par arbre, carte des **arbres écartés** (champ, occlusion, taille à l'écran), carte du **surdessin**, vue des couches d'ombre ; un curseur « caméra virtuelle » pour voir une autre distance sans bouger.
8. **Vent** : direction, force, rafales, échelle, sources locales (tourbillon, souffle) posées dans la scène ; **flèches du champ dans la vue 3D** ; **vue du squelette de vent** (os, pivots, mode actif) d'un arbre sélectionné ; bouton « figer le vent » ; c'est le vent du monde (EX-14) partagé avec l'herbe.
9. **Saisons** : un curseur de saison qui anime la couleur, la chute des feuilles, la neige ; lecture accélérée d'une année pour juger la transition.
10. **Profils jeu et cinéma** : sélecteur par plateforme ; comparaison **avant / après** côte à côte avec le coût de chacun ; résumé « ce que ce profil change » (portée, feuilles, os, ombres, indirect).
11. **Panneau de mesure du coût en direct** : temps GPU **par étage** (tri, peuplement, pose, grappes, dessin, ombres, éclairage), arbres et grappes vus / gardés / dessinés par représentation, mémoire (instances, pièces, os), pages d'ombre invalidées, **barre de budget** (vert, orange, rouge), historique sur quelques secondes, export JSON ; lisible par commande (C-8).
12. **Régulation** : l'interrupteur « tenir le budget » avec témoin visible ; avertissement quand le plafond d'arbres est atteint ; **la hauteur des arbres ne bouge jamais** : l'interface le dit.
13. **Interaction à l'essai** : un personnage d'essai que l'on promène pour voir le pliage des buissons, l'écart des branches, l'abattage d'un arbre et la souche.
14. **Simuler une autre machine** : bascule « comme sur un GPU intégré / une console portable » (chemin C).
15. **Image de référence** : bouton qui rend une image accumulée, avec flou de mouvement ; utilisé aussi par les bancs C-11.
16. **Aide intégrée** : chaque réglage porte description et unité ; aucun formulaire écrit à la main.

**Comment faire mieux** (**inférence**) : (a) le coût **dans le même panneau** que la peinture ; (b) le **contrôle de taille réelle** que personne n'offre ; (c) la **mosaïque** et l'indicateur de répétition contre « tous pareils » ; (d) un budget qui **s'applique** ; (e) des profils qui changent l'éclairage et les ombres, pas seulement la densité ; (f) l'éditeur suit chaque nouveau réglage du moteur (essai qui le garde).

## 7. Les mesures

### 7.1 Protocole (un seul banc à la fois ; plein écran ; machine, commande et commit publiés)

- **Trois régimes**, 10 tours chacun : **caméra fixe** (D16, C-5), **en marche** (≈ 2 m/s), **très vite** (véhicule ≈ 30 m/s, rotation brusque).
- **Une mire dédiée** `forêt` : une forêt à graine fixée avec trois zones (proche, moyenne, lointaine), un champ de contre-jour, une zone avec personnage d'essai, un champ de vent réglable, un nombre d'arbres connu, une espèce par bande de hauteur connue ; plus une scène de monde ouvert complète (`cmp-*`).
- **Résolutions** : plein écran de l'écran du mainteneur et une plus basse.
- **Mesures** : temps GPU par étage (requêtes de temps), temps d'image moyen et 1 % le plus lent, arbres et grappes générés / gardés / dessinés, taux de rejet de chaque test, surdessin, mémoire (instances, pièces, os, tampons), consommation si lisible ; **stabilité** : écart d'image à image sur une séquence rejouée (scintillement sous les trois agrandisseurs) ; **écart à la référence** : image accumulée (64 images ou plus) du même moteur, puis la référence hors temps réel de l'app de référence (DEC-075) pour C-11.
- **Face à l'app de référence** (DEC-069, C-10, C-11) : même scène, **trois configurations de l'app de référence** : feuillage ordinaire (instances hiérarchiques), feuillage de la géométrie virtualisée de l'app de référence avec assemblages, voxels et peau d'os, et PCG. L'app de référence se lance sur la machine pour comprendre (DEC-068), **jamais pendant un banc**.

### 7.2 Chiffres à battre

**Aucun chiffre publié n'est utilisable comme cible dure** (2.14). Les chiffres à battre sont **à mesurer d'abord sur l'app de référence**, même machine, configuration équivalente. Repères externes (non comparables) : 100 000 os ≈ 0,1 ms (doc de l'app de référence) ; HPG 2025 : 3,13 ms / 4,72 ms avec ombres / 7,74 ms l'image pour 1 200 arbres (RX 7900 XTX, 1080p) ; BroadLeaf : feuillage 2,5 ms contre 5,7 ms pour la géométrie virtualisée de l'app de référence (RTX 3090, chiffres de l'auteur) ; ≈ 60 000 éléments dessinés sur plus d'un million (Yōtei). Plancher : strictement plus d'images par seconde que l'app de référence, en moyenne et sur le 1 % le plus lent ; cible : le double (C-10), **lu avec** l'écart à la référence (C-11).

### 7.3 Bancs de préparation à écrire avant de choisir

| Banc | Question | Contrôle |
|---|---|---|
| B-arbres-1 | compute + dessin indirect : temps par étage et arbres gardés, trois régimes, avec et sans occlusion | le coût de base et la part rejetée |
| B-arbres-2 | feuille en **géométrie opaque** contre carte alpha : temps de dessin, surdessin, bande passante, à 1, 2, 4 pixels de large | la géométrie opaque tient-elle sur GPU à tuiles ? |
| B-arbres-3 | assemblage à une ou deux couches : mémoire par arbre, coût de tri des grappes, partage des pièces | la mémoire gagnée justifie-t-elle le coût de tri ? |
| B-arbres-4 | voxels (rastérisation compute avec **minimum atomique 64 bits**, Apple8 **sous macOS seulement**) contre imposteur à profondeur (dont RiLoD) contre grappes simplifiées contre **forêt de niveaux de feuilles** (BroadLeaf) au loin | quelle représentation lointaine pour quel matériel ? |
| B-arbres-5 | élagage stochastique par hachage contre **rang précalculé** par modèle de base (Gasch) : couverture, erreur d'image, scintillement sous lissage temporel et agrandisseurs, **avec vent** | l'agrandissement plafonné suffit-il ? le rang précalculé vaut-il son stockage ? |
| B-arbres-6 | vent : os contre pivots dans les attributs ; coût à 1 000, 10 000, 50 000 arbres ; fréquence décroissante | quel nombre d'os par arbre tient le budget ? |
| B-arbres-7 | ombres : deux couches contre ombre complète ; invalidation par le vent ; couche figée | le vent coûte-t-il des images ? |
| B-arbres-8 | transmission et occlusion de canopée : coût et gain de réalisme (référence image accumulée) | gain par ms |
| B-arbres-9 | scène immobile (C-5) : arbres actifs, caméra, vent, pousseurs immobiles | coût ≈ 0 CPU et GPU |
| B-arbres-10 | génération sur GPU d'arbres uniques (peuplement) et tirage statistique : temps, **conformité à l'enveloppe de taille** | la forêt générée est-elle dans l'enveloppe ? |
| B-arbres-11 | **perception de répétition** : nombre de modèles de base contre sensation de copie (panel d'observateurs sur la mosaïque, étude à définir) | combien de variantes ? (départ : 6 à 12) |
| B-arbres-12 | cinéma : temps par image, convergence selon le nombre d'images ; rayons sur grappes avec TLAS partitionnée et micro-cartes d'opacité (si le matériel existe) | quelle structure tient le feuillage animé ? |
| B-arbres-13 | **banc prioritaire** : mesh shaders (là où la famille le porte : Apple9+, NVIDIA, AMD) face à B-arbres-1 ; un mémoire de 2026 donne les meshlets gagnants sans chiffre | A vaut-il d'être adopté ? |
| B-arbres-14 | `cmp-arbres` : face à l'app de référence, trois configurations | C-10 et C-11 |

## 8. Ce que les designs déjà écrits ou à écrire doivent prévoir dès maintenant

| Design (nom visé) | Section | Ce qu'il doit prévoir |
|---|---|---|
| `docs/specs/P6-monde-animation-audio-terrain-foules-film/030-terrain-et-vegetation/026-vegetation-arbres-placement-et-lointain.md` | tout | le module `grove`, la **table d'espèces**, le **peuplement statistique**, les représentations R0 à R4, le **budget commun** avec `sward` |
| `terrain.md` | champs d'entrée | **graine par cellule**, hauteur ≥ 16 bits, poids de couche par **espèce**, pente |
| `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`, `docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/001-renderer-sommaire-et-validation.md` | tampon de surfaces, tri | drapeau « feuille mince », couleur de transmission, **vecteur de mouvement exact d'os**, un dessin indirect par représentation, masque « géométrie fine » |
| `docs/specs/P3-rendu-3d-editeur-et-personnages/024-ombres-ciel-et-image/008-ombres-ciel-et-image-sommaire-et-validation.md` | couches d'ombre | couche figée **par pose de repos** pour arbres, invalidation quantifiée |
| `vent.md` ou `docs/specs/P6-monde-animation-audio-terrain-foules-film/372-monde-ouvert/003-monde-ouvert-sommaire-et-validation.md` | vent du monde | un seul champ de vent, **hiérarchie** au consommateur ; rafales à l'horloge du monde |
| `docs/specs/P5-physique/027-physique/009-physique-sommaire-et-validation.md` | interaction | **champ de déformation partagé**, volume de contact du personnage, abattage (sous-squelette, souche) |
| `docs/specs/P4-assets-et-chargement/018-registre-et-preparation-des-assets/008-registre-et-cuisson-sommaire-et-validation.md`, `streaming.md` | pièces et arbres | **pièces partagées**, mémoire par arbre, import d'un arbre avec **échelle réelle déclarée** et squelette |
| `docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md` | panneaux | les 16 points de la partie 6 ; **composants** (DEC-265) |
| `usages-hors-jeu` | cinéma | export `PointInstancer` **non aplati** ; rendu image par image |
| `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` | profils | REG-11 pour `grove.*` ; table d'espèces comme donnée |

## 9. Où le reste se range dans le plan

| Chantier | Ce qui s'y range |
|---|---|
| P3 (rendu) | tampon de surfaces, tri GPU, voxels en compute, dessin indirect, vecteurs de mouvement |
| P3 (éditeur) | palette d'espèces, peinture, mosaïque, contrôle de taille, panneaux |
| P3 (ombres, lumière) | couches d'ombre, transmission, occlusion de canopée |
| P6 (monde) | vent du monde, graine par cellule, peuplement |
| **P6 (terrain, végétation)** | le module `grove`, le semis, la table d'espèces, la génération paramétrique, la saison |
| P6 (particules) | feuilles mortes, pollen, gouttes de pluie sur les feuilles |
| P6 (PNJ, navigation) | collision des troncs, obstacles dans la grille de navigation, abattage |
| P6 (usages hors jeu) | export USD non aplati |
| P10 (qualité haute) | le chemin cinéma : rayons sur grappes, TLAS partitionnée, micro-cartes d'opacité, accumulation |

## 10. Proposition pour la spec `docs/specs/P6-monde-animation-audio-terrain-foules-film/030-terrain-et-vegetation/020-terrain-et-vegetation-sommaire-et-validation.md`

Cette section est une **proposition** : la spec n'est pas modifiée. Elle est écrite pour être reprise par l'agent qui conduit. Ajouts au format de la spec ; les identifiants sont provisoires (`A` pour arbres) pour ne pas heurter la numérotation en cours.

### 10.1 Défauts à ajouter (section 11, `TVG-F`)

| Id | Défaut | Ce qui se passe | Ce que ça coûte | Défaut visé | Gravité |
|---|---|---|---|---|---|
| `TVG-F22` | Feuillage la géométrie virtualisée de l'app de référence expérimental et éteint par défaut | trois pièces (assemblages, voxels, peau d'os) derrière un réglage de projet ; les propriétés de voxels « changeront » ; assets du PVE de 5.7 illisibles en 5.8 | tout projet qui l'utilise suit les changements de format ; aucune garantie de livraison | hors liste | haute |
| `TVG-F23` | Assemblages à une couche, sans partage ni valeur par instance de pièce | chaque assemblage garde sa copie des données de pièces ; pas d'assemblage dans un assemblage ; les pièces squelettiques restent rigides dans la pose de repos ; aucune donnée par instance dans la matière | mémoire par arbre plus haute qu'à deux couches partagées ; feuilles d'un même arbre toutes pareilles | D4 | moyenne |
| `TVG-F24` | Vent dynamique global seulement | un vent unique, sans simulation de champ proche, sans collision avec joueurs ou objets ; les données de vent viennent d'un JSON ; l'animation s'arrête sous une taille à l'écran | arbres sourds au passage d'un personnage ; ombres à désactiver au loin | hors liste | moyenne |
| `TVG-F25` | Aucun lien entre âge et taille réelle dans l'outil de génération | l'âge est un nombre de cycles de croissance, sans table d'espèce ni enveloppe de taille ; la variation vient de graines et d'angles | forêts de tailles fausses ou trop semblables selon l'artiste ; aucun contrôle automatique | hors liste | moyenne |
| `TVG-F26` | Ombres par rayons des arbres voxélisés défaillantes (anecdote du forum de 5.7, état de 5.8 non vérifié) | les rayons ne voient pas la représentation voxélisée | ombres absentes sous le feuillage au loin avec les rayons | hors liste | à vérifier |

### 10.2 Exigences à ajouter (section 14)

- **EX-A1. Feuillage en géométrie opaque par grappes, sans test alpha** au dessin des surfaces visibles ; la carte alpha reste un repli et un format d'import. Mieux que l'app de référence : celui-ci le fait seulement en expérimental ; mieux qu'Unity : sans surdessin.
- **EX-A2. Assemblages à deux couches et pièces partagées**, avec **valeur par instance de pièce** (couleur, phase, retrait). Mieux que l'app de référence (TVG-F23).
- **EX-A3. Représentations emboîtées sans saut** (géométrie, grappes, élagage stochastique, volume de feuilles, fusion au fond), choisies sur le GPU, **sans parcours processeur** (TVG-F4).
- **EX-A4. Un seul registre d'instances par monde**, pas de composant par type et par cellule (TVG-F5) ; instance peinte en **16 octets visés** (TVG-F6).
- **EX-A5. Vent hiérarchique du monde** (tronc, branches, feuilles), partagé avec l'herbe ; os ou pivots ; fréquence décroissante avec la distance ; vecteurs de mouvement exacts ; **collision et champ proche** (TVG-F24).
- **EX-A6. Transmission par feuille, ombre de transmission, occlusion de canopée.**
- **EX-A7. Ombres en couches** (dynamique, pose de repos figée, contact), invalidation quantifiée par puissances de 2.
- **EX-A8. Table d'espèces** (donnée), **peuplement statistique** (âge, site, compétition, agrégation), **contrôle automatique de taille réelle** contre la **plage plausible de l'espèce** (Tallo, CC BY 4.0), **échelle réelle déclarée** pour tout import (TVG-F25).
- **EX-A9. Variation par instance** (modèles de base, inclinaison, retrait de branches, teinte, densité) et **indicateur de répétition** dans l'éditeur.
- **EX-A10. Saisons** (courbe globale, pigments, chute par retrait de pièces).
- **EX-A11. Buissons de la même famille** (plusieurs tiges, pivot unique, déformés par le champ de pousseurs).
- **EX-A12. Interaction** : pliage au contact, abattage par sous-squelette, souche.
- **EX-A13. Mode cinéma** : représentation pleine, rayons sur grappes (TLAS partitionnée, micro-cartes d'opacité : **D3D12 et NVIDIA seulement, preuves dans le fichier 04, 14.2** ; sur Apple, interface de rayons en calcul sans TLAS partitionnée), flou de mouvement par instants d'obturateur, accumulation, export USD non aplati.
- **EX-A14. Profils** `fast`, `game`, `high`, `cinema_live`, `cinema_frame`, `custom` pour `grove.*`, **budget commun** avec l'herbe, plafond dur, régulateur qui **ne change jamais la taille réelle**.
- **EX-A15. Interface** : les 16 points de la partie 6.

### 10.3 Questions à ajouter (section 14, « Questions »)

- **Q-A1.** Voxels contre imposteur à profondeur contre grappes simplifiées pour le lointain : à trancher par B-arbres-4 sur chaque famille de matériel.
- **Q-A2.** Nombre de modèles de base par espèce : par B-arbres-11 (départ 6 à 12).
- **Q-A3.** Table d'espèces : **proposition : Tallo** (Jucker et coll. 2022, 498 838 arbres, 5 163 espèces, **CC BY 4.0**, mention de la source obligatoire) pour les rapports hauteur / diamètre / couronne, plus un inventaire national pour les peuplements. Biais écrits : peu de boréal, plantations gérées exclues ; arbustes : aucun jeu libre de droits trouvé (fichier 04, 15.4). Licence des coefficients de Savine et coll. : à lire.
- **Q-A4.** Un budget commun pour toute la végétation (herbe, buissons, arbres) ou un par module ?
- **Q-A5.** Les micro-cartes d'opacité en cinéma : à quelle API et sur quel matériel ? (promues en `KHR`, interface changée).
- **Q-A6.** Brevets : transmission de feuilles (`US 7 589 723` : **Microsoft**, 2005-2009, autre méthode que le papier d'Habel, « expiré » supposé) et alpha haché stable dans le temps (demande **NVIDIA** confirmée ; titulaire du brevet délivré 10417813 non lu) : à confier au conseil.

### 10.4 Barre à dépasser (section 13, complément)

**Arbres et buissons (2026-12-15, `docs/specs/P6-monde-animation-audio-terrain-foules-film/030-terrain-et-vegetation/002-etudes-etude-arbres.md`).** À égaler au minimum : feuillage sans carte ni niveau à la main (voxels), assemblages (29 Mo pour un arbre de 41 millions de triangles), 100 000 os en 0,1 ms, fondu stochastique, chaîne de création de bout en bout (graphe, export, vent). À dépasser : géométrie opaque par défaut ; assemblages à deux couches partagés avec valeur par instance ; vent avec champ proche et collision ; tri GPU sans parcours processeur ; taille réelle garantie ; interface de coût en direct.

### 10.5 Actions pilotables à ajouter (section 16)

Lire et régler `grove.*` ; changer de profil ; figer le vent ; fixer la saison ; tirer un autre peuplement (graine) ; lire la table d'espèces et le **rapport de taille** ; planter, effacer, remplir par règle ; abattre un arbre ; lire le panneau de coût ; lancer l'image de référence. Chacune est une commande enregistrée (règle 3).

### 10.6 Amendement de Flux E

Remplacer, dans le Flux E, l'étape 4 (« parcours de l'arbre de grappes par vue et par image sur le processeur ») par le tri GPU à étages de la partie 3.1, et l'étape 5 (« mise à l'échelle de la densité ») par le plafond et le régulateur de la section 4, **sans toucher à la taille réelle**. L'agent qui conduit tranche (DEC-264 : un amendement d'agent ne retire jamais une promesse d'un design validé).

## 11. Ce qui n'est pas vérifié

Mise à jour du 2026-12-15 après la vérification par preuves : le détail, le verdict de chaque technique et les corrections sont dans le **fichier 04** (`04-verification-par-preuves.md`, sections 12 à 18). Ici, ce qui **reste** sans preuve.

- **RAGE (GTA, Red Dead, GTA VI)** : **aucune source primaire** (recherche refaite) ; les pages « GTA VI » sont des sites tiers sans lien avec l'éditeur ; le moteur sera étudié par un flux d'analyse d'images plus tard.
- **Frostbite** : exposés sur le terrain seulement, **rien sur la végétation**. **Snowdrop** : vidéos et sessions sans détail technique. **Anvil** : seul « GPU-Driven Rendering Pipelines » (2015) est primaire, il ne traite pas d'arbres. **Red Engine, CryEngine récent** : rien de primaire de 2022 à 2026.
- **Decima** : placement GPU (GDC 2017) lu ; la session sur la végétation (GDC 2018) : titre confirmé, **contenu non lu** (accès payant) ; texturage différé : page de la session, **sans chiffre**. **Ghost of Tsushima** : le remplacement du feuillage lointain par une image est **non prouvé** ; les diapositives sur les arbres n'ont pas été trouvées.
- **Vent d'arbre chez Pixar** : **aucune source publique** ; chez Disney (Zootopia, 2016) : bruit d'Habel et branches pilotées par courbes.
- **Rayons sur Apple** : l'interface existe dès Apple6 (calcul), l'intersecteur matériel dès Apple9 ; vitesse sur M2 Max **non mesurée** ; **TLAS partitionnée et micro-cartes d'opacité : aucune trace dans les tableaux d'Apple**. **Vulkan** : `VK_NV_partitioned_acceleration_structure` est propre à NVIDIA, aucun équivalent KHR trouvé. Agility SDK 1.722.0-preview : version non revérifiée.
- **HPG 2025** : lu en entier ; **code non trouvé**, licence d'un éventuel code non vérifiée ; **un seul GPU** ; la phrase de presse « RDNA 3 et plus, NVIDIA série 30 et plus » est **rapportée**.
- **Meilleur non démontré** (aucune comparaison publiée directe) : feuilles en géométrie contre cartes alpha ; voxels contre forêt de niveaux de feuilles contre grappes simplifiées ; os contre décalage de sommets ; compute indirect contre mesh shaders (un mémoire de 2026 donne les meshlets gagnants, **sans chiffre ni matériel**) ; couche d'ombre figée ; élagage avec **vent** ; nombre de variantes par espèce.
- **L'app de référence** : la doc du feuillage de la géométrie virtualisée de l'app de référence est titrée 5.9 ; l'état exact de 5.8 (voxels, assemblages) n'est pas dans les notes de version trouvées. Les anecdotes de forum (ombres par rayons des arbres voxélisés, albédo des deux faces) sont **non prouvées**. L'arbre de grappes parcouru par le processeur (TVG-F4) vient de la spec du dépôt, non revérifiée sur internet.
- **Unity** : la correction du fondu animé avec le dessin GPU (6000.2.12f1) n'est pas confirmée ; le gain du dessin GPU n'est pas chiffré ; les coupures d'ombre à 15 et 25 m (2018) n'ont pas été rouvertes.
- **Tailles réelles** : valeurs remplacées par un inventaire national (Savine 2026) et Tallo (CC BY 4.0) ; **non prouvé** : le coefficient de variation de 20 à 40 % (à calculer sur Tallo), la loi de Weibull et la fonction K de Ripley pour des forêts virtuelles (résumés de recherche), la dispersion de hauteur hors inventaire français ; boréal et plantations mal couverts par Tallo. **Buissons** : **aucune table de dimensions sous licence libre** ; jeux trouvés : Conti et coll. (2019, 3 243 arbustes, licence non lue) et un jeu chinois à usage non commercial.
- **Imposteurs** : RiLoD (EGSR 2025) résumé lu, chiffres et animation non lus. **Gaussiennes** : DynamicTree (2025) sans chiffres ni licence de code.
- **Brevets** : transmission de feuilles : Microsoft, autre méthode, « expiré » supposé ; alpha haché : demande NVIDIA confirmée, titulaire du brevet délivré non lu ; à confier au conseil.
- **Licences** : aucun code de référence repris ; aucune bibliothèque recommandée ; SpeedTree est un produit payant (SDK d'exécution propriétaire, non vérifié).
- **Budget de recherche** : première passe ≈ 40 recherches et 25 pages ; seconde passe ≈ 50 recherches et 30 pages ou PDF. **Non lus** : diapositives de Guerrilla sur la végétation, papiers complets de RiLoD, de Li et coll. (2025) et de Conti et coll., mémoire de Cal Poly, notes de version 5.8.
- **Tout chiffre de budget et de réglage des parties 3 à 5 est une cible, pas une mesure** de notre moteur ; seuls les chiffres de 14.3 (fichier 04) sont des mesures, **d'autres équipes**.

## Sources

Ouvertes et lues pendant cette étude (le 2026-12-15) sauf mention « résumé de recherche ».

**Moteurs et jeux**
- l'app de référence, le feuillage de la géométrie virtualisée de l'app de référence (doc, titrée 5.9, expérimental) : https://dev.epicgames.com/documentation/en-us/unreal-engine/nanite-foliage
- l'app de référence, les assemblages de la géométrie virtualisée de l'app de référence (doc) : https://dev.epicgames.com/documentation/en-us/unreal-engine/nanite-assemblies
- l'app de référence, éditeur de végétation procédurale (doc, nœuds, 5.8) : https://dev.epicgames.com/documentation/en-us/unreal-engine/procedural-vegetation-editor-in-unreal-engine
- l'app de référence, annonce (2026-06-17) : https://forums.unrealengine.com/t/unreal-engine-5-8-released/2729274 ; l'app de référence, annonce (2025-11-12) : https://www.unrealengine.com/news/unreal-engine-5-7-is-now-available
- l'app de référence, fils de forum : https://forums.unrealengine.com/t/bad-raytraced-shadows-with-voxelised-nanite-foliage-in-5-7/2696233 (résumé de recherche, non ouvert)
- Unity, scène forestière (2018-06-29) : https://unity.com/blog/industry/book-of-the-dead-quixel-wind-scene-building-and-content-optimization-tricks
- Unity 6, GPU Resident Drawer : https://docs.unity.com/en-us/engine/6000.0/manual/analysis/graphics-performance-profiling/in-urp/reduce-draw-calls-urp/reduce-rendering-work-on-cpu/gpu-resident-drawer ; SpeedTree Runtime SDK 10 : https://docs.unity.com/en-us/speedtree-runtime-sdk/10/gpu-performance ; saisons SpeedTree : https://docs.speedtree.com/doku.php?id=season
- Sucker Punch, Ghost of Yōtei (2025-10-23) : https://blog.playstation.com/?p=411201 ; Ghost of Tsushima, blog (2021-01-12) : https://blog.playstation.com/?p=345372 ; vent (2021-07-23) : https://gamedeveloper.com/design/using-vorticles-to-simulate-wind-in-i-ghost-of-tsushima-i-
- Guerrilla, texturage différé (résumé de session) : https://www.guerrilla-games.com/read/adventures-with-deferred-texturing-in-horizon-forbidden-west ; Sony Santa Monica, vent et végétation interactifs (résumé de session) : https://gdcvault.com/play/1026036/Interactive-Wind-and-Vegetation-in
- CryEngine : https://www.cryengine.com/docs/static/engines/cryengine-5/categories/23756816/pages/24285901 (arbres cassables) ; GPU Gems 3 ch. 16 (jeu de tir de 2007) : https://developer.nvidia.com/gpugems/GPUGems3/gpugems3_ch16.html

**Recherche et matériel**
- Kuth et coll., « Real-Time GPU Tree Generation », HPG 2025 : https://diglib.eg.org/handle/10.2312/hpg20251168 (résumé et page ; PDF : https://gpuopen.com/download/Real-Time_GPU_Tree_Generation.pdf, non lu)
- Runions, Lane, Prusinkiewicz, espace colonisé (2007) : https://www.algorithmicbotany.org/papers/colonization.egwnp2007.html ; Pirk et coll. (2012) : https://cs.purdue.edu/homes/bbenes/papers/Pirk12ToG.pdf ; Pirk et coll., arbres et vent (2014) : https://www.cs.purdue.edu/cgvlab/www/resources/papers/Pirk-ACM_Trans_Graph-2014-Windy_Trees_Computing_Stress_Response_for_Developmental_Tree_Mod.pdf ; Li et coll., rupture de branches (SIGGRAPH 2025) : https://cs.purdue.edu/homes/bbenes/papers/Li25Sigg.pdf
- Habel, Kusternig, Wimmer, vent (2009) : https://www.cg.tuwien.ac.at/research/publications/2009/Habel_09_PGT/ ; translucidité des feuilles (2007) : https://diglib.eg.org/items/e7e2b825-64f0-4059-adf9-1ad4a2f089aa ; GPU Gems 3 ch. 6 : https://developer.nvidia.com/gpugems/gpugems3/part-i-geometry/chapter-6-gpu-generated-procedural-wind-animations-trees
- Cook et coll., simplification stochastique (Pixar, 2007) : https://graphics.pixar.com/library/StochasticSimplification ; élagage stochastique : https://graphics.pixar.com/library/StochasticPruning/paper.pdf
- Wyman et McGuire, alpha haché (I3D 2017) : https://research.nvidia.com/labs/rtr/publication/wyman2017hashed ; diapositives GDC 2017 : https://developer.download.nvidia.com/assets/gameworks/downloads/regular/GDC17/RealTimeRenderingAdvances_HashedAlphaTesting_GDC2017_FINAL.pdf
- Surdessin : https://blog.selfshadow.com/publications/overdraw-in-overdrive/ ; imposteurs octaédriques (communauté, 2025-08) : https://discourse.threejs.org/t/a-forest-of-octahedral-impostors/85735
- Gaussiennes : arXiv 2505.06523 (Virtualized 3D Gaussians, 2025-05) ; arXiv 2512.14087 (GaussianPlant, 2025-12) (résumés)
- NVIDIA, Mega Geometry et feuillage (2026-03-10) : https://developer.nvidia.com/blog/nvidia-rtx-innovations-are-powering-the-next-era-of-game-development ; Microsoft, grappes et TLAS partitionnée (2026-10-28) : https://devblogs.microsoft.com/directx/clas-ptlas-preview/
- Micro-cartes d'opacité : https://docs.vulkan.org/refpages/latest/refpages/source/VK_EXT_opacity_micromap.html ; NVIDIA, tracé de chemins et OMM : https://developer.nvidia.com/blog/path-tracing-optimizations-in-indiana-jones-opacity-micromaps-and-compaction-of-dynamic-blass ; Arm, OMM sur Mali : https://developer.arm.com/community/arm-community-blogs/b/mobile-graphics-and-gaming-blog/posts/reducing-ray-traced-shadow-costs-for-foliage-with-omm-moku-results-on-arm-mali-g2 (résumés de recherche)
- Instances imbriquées, OpenUSD : https://docs.nvidia.com/learn-openusd/latest/asset-modularity-instancing/authoring-point-instancing/point-instancing-intro.html ; fil AOUSD : https://forum.aousd.org/t/how-to-prevent-instancer-flattening-in-hydra-2-0/2794
- Apple, matériel : https://developer.apple.com/metal/Metal-Feature-Set-Tables.pdf (2026-10-23, **lu** : dessin par maillage dès Apple7, dessin de maillage indirect dès Apple9, atomiques 64 bits en min et max seulement sous macOS en Apple8, rayons en calcul dès Apple6) ; tech talk 111375
- **Partie 4 de cette étude** : toutes les sources de la vérification par preuves (HPG 2025 lu en entier, BroadLeaf, Gasch, RiLoD, Disney, Tallo, Savine, brevets) sont listées en 18.

**Tailles réelles**
- Jucker et coll., Global Change Biology 23 (2017) : https://pmc.ncbi.nlm.nih.gov/articles/PMC6849852/
- Savine et coll., Eur. J. Forest Res. 145 (2026) : https://doi.org/10.1007/s10342-026-01925-2 ; Tallo (Jucker et coll., 2022, CC BY 4.0) : https://pmc.ncbi.nlm.nih.gov/articles/PMC9542605/ ; Wikipédia (anglais), liste des arbres les plus hauts (records seulement, seconde main)
- Chapman-Richards et peuplements, Weibull, fonction K de Ripley : résumés de recherche (USDA, Forest Service, revues forestières), lecture non rouverte

**Notes internes lues**
- Notes de la session web sur les arbres et les buissons (2026-12-15) : ce que le moteur web fait, ce qu'il a écarté (WebGPU), pistes natives ; chemins de source de l'app de référence cités dans ces notes **non repris** ici (ils vivent dans `.ue-ref/`).
