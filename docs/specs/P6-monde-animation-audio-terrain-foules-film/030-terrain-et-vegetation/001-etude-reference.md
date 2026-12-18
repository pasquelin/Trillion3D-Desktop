# Spec — Terrain et végétation (du relief et des instances à l'image)

| | |
|---|---|
| **Chantier** | P6c |
| **Statut** | BROUILLON |
| **Version de l'app de référence lue** | 5.8 |
| **Date** | 2026-12-05 |
| **Modules de l'app de référence parcourus** | Landscape (exécution : composants, rendu, culling GPU, niveaux de détail, collision, herbe, cartes d'herbe, couches d'édition, relecture GPU vers CPU, la géométrie virtualisée de l'app de référence, HLOD, sous-système), outils d'édition du Landscape, Foliage (exécution : types, acteur d'instances partitionné, placement procédural), outils d'édition du Foliage, Engine (composant d'instances hiérarchique, source de vent, arbre SpeedTree), Renderer (filtre la géométrie virtualisée de l'app de référence du feuillage), shaders du Landscape, greffons PCG, MeshPartition, Landscape Patch (cités), Water et greffons expérimentaux voisins (cités seulement) |
| **Design associé** | `docs/design/terrain.md` et `docs/design/vegetation.md` |

## 1. Périmètre

Cette spec décrit comment l'app de référence représente, dessine, édite, fait streamer et fait entrer en collision un terrain de grande taille (le Landscape), et comment il peuple le monde de végétation : instances peintes à la main (le Foliage), herbe générée à partir des couches de matière du terrain, placement procédural par simulation d'écosystème, et le système plus récent de génération procédurale (PCG). Elle décrit aussi le vent qui agite cette végétation, les niveaux de détail et les ombres qui s'y appliquent, et ce que voit et fait la personne qui fabrique (outils de sculpture, de peinture, de dispersion).

Hors périmètre, couvert ailleurs :

- le culling GPU générique des instances, la GPU Scene, le tri des commandes de dessin : `renderer-scene-et-culling` ;
- la géométrie virtualisée la géométrie virtualisée de l'app de référence, ses cas difficiles et ses fonctions de feuillage expérimentales : `geometrie-virtualisee` ;
- les pages d'ombre virtuelles et leurs invalidations : `ombres-virtuelles` ; l'éclairage global et les champs de distance : `illumination-globale` ;
- les textures virtuelles à l'exécution, que le terrain emploie : `texturing-virtuel` ;
- la partition du monde, les HLOD, les cellules, le rendu relatif à la caméra : `monde` ;
- le corps physique d'un terrain, le moteur de physique : `physique` ;
- les particules qui lisent le vent ou le sol : `particules`.

Non lus, déclarés en section 15 : l'eau (rivières, océan, lacs), les shaders de mélange de couches du terrain, les splines de terrain en détail, l'éclairage précalculé, le détail des éléments PCG, les greffons expérimentaux de terrain à maillage et de végétation procédurale.

**Herbe, mise à jour du 2026-12-15 (seconde matière).** L'état de l'art de l'herbe en temps réel est dans `docs/specs/P6-monde-animation-audio-terrain-foules-film/030-terrain-et-vegetation/007-etudes-etude-herbe.md` ; l'étude de Trillion3D rapporte l'audit d'une démo d'herbe WebGPU (`docs/specs/P6-monde-animation-audio-terrain-foules-film/030-terrain-et-vegetation/013-trillion3d-terrain-et-vegetation.md`, partie 12). Les exigences EX-27 à EX-62 et les compléments des questions Q-6, Q-7, Q-8 et Q-15 en viennent. Ce ne sont pas des constats de lecture de l'app de référence : ils sont signalés comme tels, et rien n'a été mesuré. Le flux D reste celui de l'app de référence ; ce qu'il manque face à l'état de l'art est dit en 11, 12 et 13.

## 2. Rôle du système

Le terrain donne au monde un sol : une surface de grande étendue, sculptée dans l'éditeur, qui porte des matières mélangées, une collision, et une végétation. La végétation donne à ce sol ses arbres, ses buissons, ses rochers et son herbe. Ses responsabilités :

1. Stocker un relief et des poids de couches de matière sur une grille, découpée en composants chargeables séparément.
2. Choisir, pour chaque vue, le niveau de détail de chaque composant et le dessiner sans fissure entre voisins.
3. Mélanger les couches de matière et fournir au rendu, à la physique, à la navigation et à la végétation la hauteur, la pente et la couche dominante en chaque point.
4. Offrir une collision à hauteurs, avec une matière physique par couche et des trous.
5. Se découper en acteurs que la partition du monde charge et décharge, avec une représentation lointaine.
6. Se laisser sculpter et peindre dans l'éditeur, sur plusieurs couches d'édition non destructives, avec annulation.
7. Poser des instances de végétation (peintes, procédurales, dispersées par règles) et les stocker, les grouper, les dessiner par millions.
8. Générer de l'herbe autour de la caméra à partir des couches peintes du terrain.
9. Agiter la végétation (vent) et l'ombrer.
10. Réduire le coût (niveaux de détail, fondus, imposteurs, plafond de densité par plateforme).

Le reste du moteur en dépend : le rendu (terrain comme géométrie, comme source pour les textures virtuelles, pour la carte d'eau, pour l'éclairage global), la physique (corps de terrain), la navigation (géométrie de marche), les particules et l'audio (matière du sol, vent), le jeu (hauteur sous un point), l'éditeur (modes de peinture).

## 3. Vocabulaire

| Terme public de l'app de référence | Notion neutre | Remarque |
|-----------------|---------------|----------|
| Landscape | terrain en champ de hauteurs découpé en composants | Un composant = un carré de mailles ; 1 ou 2×2 sous-sections par composant |
| Component, section, sous-section | tuile de rendu et de collision ; sa subdivision pour les niveaux de détail | Défaut de l'outil : 63 mailles par section, une section par composant `[à vérifier : liste complète des tailles permises]` |
| Heightmap | texture de hauteurs 16 bits (deux canaux) et de normale (deux canaux 8 bits) | Hauteur et normale partagent une même texture |
| Weightmap | texture de poids de couches, quatre couches par texture, 8 bits par canal | Les couches d'un composant sont réparties sur plusieurs textures |
| Layer, target layer, paint layer | couche de matière peinte | Chaque couche a un objet d'information (matière physique, mode de mélange) |
| Edit layer | couche d'édition non destructive empilable | Huit au plus par défaut (configuration), jusqu'à 32 |
| Landscape Streaming Proxy | acteur de terrain chargé par la partition du monde | Un acteur racine, des proxies de streaming |
| Le terrain de la géométrie virtualisée de l'app de référence | rendu du terrain comme maillage de la géométrie virtualisée de l'app de référence cuit | Désactivé par défaut |
| Landscape Grass Type | variété d'herbe liée à une couche | Variétés : maillage, densité, distances, échelle |
| Grass map | carte de densité d'herbe d'un composant | Rendue sur GPU puis lue par le processeur |
| Foliage, Foliage Type | instances posées à la main et leur type | Type : maillage, règles de peinture et de placement |
| Instanced Foliage Actor | acteur qui range les instances de feuillage | Partitionné par grille quand le monde l'est |
| Hierarchical Instanced Static Mesh | composant d'instances avec arbre de grappes | Sert au feuillage et à l'herbe |
| Procedural Foliage (Spawner, Volume) | simulation d'écosystème par tuiles | Distinct de PCG |
| PCG (Procedural Content Generation) | graphe de nœuds qui peuple un monde, en éditeur ou à l'exécution | Plus récent que le Foliage procédural |
| Wind Directional Source | source de vent | N'agit que sur les arbres SpeedTree |
| SpeedTree | format d'arbres avec vent intégré | Le vent des autres feuillages est dans leur matière |
| Runtime Virtual Texture | texture virtuelle rendue à l'exécution | Employée pour mélanger terrain et objets |
| MeshPartition | système expérimental de grands maillages découpés, à modificateurs non destructifs | Désactivé par défaut |

## 4. Flux de bout en bout

### Flux A — un coup de pinceau de sculpture dans l'éditeur

1. **Thread de jeu, éditeur.** L'outil de sculpture calcule l'empreinte du pinceau (rayon, chute, force) et touche les composants concernés. Il ne modifie pas les textures finales : il écrit dans la couche d'édition active.
2. **Fusion, GPU.** Le mode par lots rend les couches d'édition vers des cibles de rendu, composant par composant, en ne retraitant que les composants et les couches touchés (une optimisation de sélection est active par défaut) ; la fusion des hauteurs, puis celle des poids, passent par des cibles de rendu temporaires, avec résolution des bords entre composants voisins.
3. **Relecture GPU vers CPU.** Les textures fusionnées sont copiées dans des tampons de relecture d'une réserve (taille minimale réglable) et lues un peu plus tard par le processeur ; un seuil réglable (zéro par défaut) évite de prendre pour un changement le bruit de précision de certains GPU.
4. **Mise à jour de ce qui dérive.** À l'arrivée de la relecture, le moteur met à jour la collision (la partie hauteurs est recréée pour les composants dont le contenu a changé), invalide les cartes d'herbe des composants concernés (l'herbe sera regénérée) `[à vérifier : chemin exact de ces mises à jour]`, marque le maillage de la géométrie virtualisée de l'app de référence comme périmé s'il existe (sa reconstruction en direct est désactivée par défaut), met à jour la matière physique et, selon le réglage du projet (aucun recollage par défaut), recolle ou non les instances de feuillage sur la nouvelle surface.
5. **Undo.** La transaction capture les textures de la couche d'édition et les allocations de poids ; l'annulation les restaure.
6. **Sortie.** La vue montre un terrain à jour ; le maillage de la géométrie virtualisée de l'app de référence, s'il est employé, ne l'est pas tant qu'une reconstruction n'a pas été demandée ou n'est pas arrivée à terme `[à vérifier : ce que la vue dessine entre-temps]`.

### Flux B — la caméra traverse un monde partitionné

1. **Partition du monde.** Les proxies de terrain proches sont chargés par la partition (voir `monde`) ; chacun enregistre ses composants auprès du sous-système du Landscape et du rendu.
2. **Enregistrement.** Pour chaque composant, un représentant de rendu est créé (tampons de sommets partagés selon la taille de sous-section, texture de hauteurs, matières) et un composant de collision est enregistré ; les textures de hauteurs et de poids sont demandées au streaming de textures (un gestionnaire propre au terrain, qui peut attendre qu'une texture soit entièrement résidente pour certaines opérations).
3. **Chaque frame, pour chaque vue.** Une tâche calcule, pour chaque section de chaque terrain de la scène, un niveau de détail continu à partir de la taille à l'écran de la sphère englobante, corrigé du plus fin niveau actuellement résident de la texture de hauteurs ; le tableau résultant est téléversé dans un tampon volatil par vue, avec un tableau d'indirection par terrain.
4. **Dessin.** Les lots de dessin sont mis en cache à la création (un par niveau de détail et par composant, plus des variantes en grille fixe pour les textures virtuelles, la carte d'eau et la capture de l'éclairage global de l'app de référence) ; le vertex shader lit le niveau continu dans le tampon, déplace les sommets entre deux niveaux (morphing) et lit la hauteur dans la texture. Lorsque le culling GPU est actif (défaut), une passe de calcul teste par tuile de 4×4 mailles (frustum, boîte agrandie du voisinage) et écrit des arguments de dessin indirects.
5. **Herbe.** Voir le flux D.
6. **Sortie.** Un terrain sans fissure : les voisins de niveaux différents se rejoignent par l'interpolation continue et un fondu qui occupe une fraction réglable de chaque section.

### Flux C — rien ne change (caméra immobile)

Le niveau de détail de chaque section est recalculé et téléversé à chaque frame et pour chaque vue, même si rien n'a bougé (le tableau est remis à zéro puis remonté). Les lots mis en cache ne sont pas reconstruits. Le culling GPU rejoue sa passe chaque frame. La mise à jour de l'herbe parcourt chaque frame tous les composants du proxy à portée, et touche chaque sous-section existante pour la garder vivante ; le sous-système ne la saute qu'avec l'intervalle de tick réglable (une frame par défaut). Les ombres des feuillages animés par le vent sont invalidées à chaque frame tant que leur déformation est active (voir 9, CL-6).

### Flux D — de l'herbe qui naît et meurt autour du joueur

1. **Données d'entrée.** Les densités d'herbe d'un composant (une valeur par couche à variétés d'herbe) sont rendues sur GPU à partir du graphe de matière du terrain, puis lues par le processeur : soit sérialisées au cuisson, soit, si le projet le demande, générées à l'exécution avec une concurrence faible (un composant en rendu à la fois, un en chargement de textures par défaut). Par défaut elles sont sérialisées (valeur de configuration du moteur).
2. **Sélection.** À chaque tick, sur le thread de jeu, le proxy parcourt ses composants à portée de la caméra, retient ceux dont la distance minimale est inférieure à la plus grande distance d'élimination de ses variétés, multipliée par la plus grande des deux bandes de garde (1,3 pour créer, 1,4 pour détruire, valeurs du code) ; il ne trie par distance que quand la création est prioritaire ou en mode d'édition.
3. **Création.** Pour chaque variété et chaque sous-section à portée, s'il n'existe pas de composant d'instances en cache, une tâche asynchrone sur un pool de travail construit sur le processeur les positions (grille perturbée ou suite à faible discrépance), tire l'échelle et la rotation, aligne sur la surface (normale lissée ou normale de triangle), écarte les boîtes d'exclusion, puis construit l'arbre de grappes. Un composant d'instances ne dépasse pas 65 536 instances par défaut ; quatre tâches simultanées au plus ; un seul composant créé par frame ; ces limites sont multipliées par quatre quand la création est prioritaire.
4. **Maintien.** Un composant en cache n'est détruit qu'après un nombre minimal de frames (30) et de secondes (5), et au plus 25 contrôles de rejet par frame sont faits pour les cartes de densité.
5. **Dessin.** Voir le flux E ; les instances sont des instances d'un composant d'instances hiérarchique, avec une distance de fondu et de coupe par variété.

### Flux E — un arbre peint par la personne qui fabrique, dessiné à l'exécution

1. **Peinture.** Le pinceau du mode Foliage tire des points au hasard dans son disque (proportionnellement à la densité du type), les place par tir de rayon sur le sol, les filtre (pente, altitude, couches incluses ou exclues avec un poids minimal, collision avec le monde, rayon d'exclusion entre instances), aligne l'instance sur la normale (moyennée sur plusieurs tirs si demandé) et ajoute l'instance au type dans l'acteur de feuillage de la cellule.
2. **Stockage.** Chaque instance garde en édition une position en double précision, une rotation, une rotation d'avant alignement, une échelle, un décalage vertical, des drapeaux, l'identifiant de sa base, un identifiant d'origine procédurale (l'ordre de grandeur est d'une centaine d'octets par instance, calcul de lecture), et une table de hachage spatiale la retrouve par zone. Un composant d'instances hiérarchique par type et par acteur-cellule les porte pour le rendu (trois vecteurs de quatre flottants par instance côté GPU Scene, voir `renderer-scene-et-culling`).
3. **Construction d'arbre.** Un arbre de grappes (branchement 16) est construit en tâche asynchrone ; il sert à couper et à choisir le niveau de détail. Les instances postérieures à l'arbre sont toujours dessinées.
4. **Dessin, par vue et par frame.** Sur le thread de rendu ou en tâche de collecte, le parcours de l'arbre coupe par frustum, par distance, par taille à l'écran minimale, par occlusion (quelques requêtes par composant, seize au plus par défaut), choisit un niveau de détail par noeud, remplit des séquences d'indices d'instances par niveau, et crée un lot de dessin par section de chaque niveau ; le fondu entre niveaux est dithéré par défaut ; la coupe par distance est faite sur le processeur et non sur le GPU (le texte du code explique que le fondu de fin tombe sinon sous la coupe GPU).
5. **Mise à l'échelle de la densité.** Un type qui y consent (réglage du type) affiche une fraction de ses instances selon un multiplicateur de qualité (1 par défaut).

## 5. Entrées, sorties, interfaces

| Sens | Quoi | Avec qui | Fréquence | Remarque |
|------|------|----------|-----------|----------|
| entrée | hauteurs, poids de couches, trous (images importées ou coups de pinceau) | éditeur, import de fichier | à l'édition | Import d'images de hauteur et de poids ; formats PNG et brut 16 bits, fichiers lus par un cache d'images réglé à 256 Mo par défaut |
| entrée | caméras (positions des vues) | rendu, sous-système | par frame | Niveaux de détail, herbe, feuillage |
| entrée | proxies chargés, déchargés | partition du monde | à l'événement | Streaming par acteur |
| entrée | matière du terrain, graphes de poids, sortie d'herbe | système de matières | à la compilation | Un graphe unique, avec des nœuds de couches |
| entrée | exclusions d'herbe (boîtes), volumes de blocage du feuillage | niveau, jeu | à l'événement | Les boîtes se déclarent par des acteurs |
| entrée | sources de vent | niveau | à l'événement | Ne touchent que les arbres SpeedTree |
| sortie | surface et hauteur sous un point | jeu, navigation, physique | à la demande | Tir de rayon contre le champ de hauteurs ; pas de requête dédiée lue `[à vérifier]` |
| sortie | corps de collision à hauteurs (simple et complexe) | physique | création et modification | Matière physique par quad |
| sortie | textures de hauteur et de poids du terrain, rendu en pages dans une texture virtuelle à l'exécution | rendu | par frame | Pour mélanger terrain et objets |
| sortie | carte de hauteur du terrain pour l'eau, capture pour l'éclairage global de l'app de référence | eau, éclairage global | chargement | Via la grille fixe |
| sortie | texture de hauteur ou de poids rendue à la demande dans une cible | jeu | à la demande | Lecture de relief à l'exécution, par rendu |
| sortie | maillage de navigation, géométrie de marche | navigation | à la construction | Réglage « utilisé pour la navigation » par acteur |

Contrat attendu des autres systèmes : une hauteur et une pente fiables en tout point chargé, une matière physique par point, des événements de chargement, de déchargement et de modification, et la certitude que ce qui est dessiné correspond à ce qui est solide.

## 6. Modèle d'exécution

- **Thread de jeu.** Enregistrement des composants, mise à jour de l'herbe (parcours, création de composants d'instances, un à la fois par défaut), outils d'édition, appel des commandes de relecture, snap du feuillage.
- **Thread de rendu et tâche parallèle de préparation.** Calcul des niveaux de détail de toutes les sections, pour chaque vue, dans une tâche déclarée en début de rendu ; création des tampons volatils ; collecte dynamique de lots (feuillage, via le parcours d'arbre).
- **Pool de travail.** Construction des arbres de grappes et des positions d'herbe ; construction asynchrone des maillages de la géométrie virtualisée de l'app de référence du terrain (le nombre de constructions simultanées est limité) ; simulation procédurale par tuiles en pool ; relecture asynchrone des cartes d'herbe si demandée (non active par défaut).
- **GPU.** Culling par tuiles de 4×4 mailles, rendu des cartes de densité d'herbe et de poids, fusion des couches d'édition, rendu des pages de texture virtuelle.
- **Propriété.** Les textures de hauteur et de poids sont des ressources de matière du moteur ; la collision a sa propre copie de hauteurs (cuite et partagée par identifiant entre composants de même contenu, avec un verrou sur le thread de jeu pour la table partagée en dehors de l'éditeur) ; l'herbe garde une copie compressée des hauteurs et des densités.
- **Synchronisations.** La création d'herbe attend les tâches si elle est « prioritaire » (chargement initial, saut de caméra) ; les constructions de la géométrie virtualisée de l'app de référence se terminent à l'enregistrement ou à la sauvegarde en l'absence de reconstruction en direct ; la relecture GPU vers CPU suit l'ordre des frames (latence de quelques frames).
- **Ordre dans la frame.** Mise à jour du sous-système → calcul des niveaux de détail par vue → téléversement des tampons → culling GPU par tuiles → dessin → herbe : jamais dans la même frame que sa décision, la création de composants est étalée.

## 7. Mémoire

- **Terrain.** Un composant porte : sa texture de hauteurs (RGBA8 : hauteur 16 bits dans deux canaux, normale dans deux autres ; chaînes de mips), ses textures de poids (RGBA8, quatre couches chacune), la liste des allocations de couches, une instance de matière, un représentant de rendu, un composant de collision. Les tampons de sommets et d'indices sont partagés entre composants de même géométrie.
- **Copies de la hauteur.** Un même relief existe en plusieurs exemplaires : texture du rendu, géométrie de collision (simple et complexe), copie pour l'herbe (hauteurs et poids compressés), maillage cuit pour la géométrie virtualisée de l'app de référence s'il est activé, représentation HLOD. Voir TVG-F13.
- **Couches d'édition.** En éditeur, chaque couche d'édition ajoute des textures de hauteur et de poids par composant ; huit couches par défaut.
- **Herbe.** Données de densité sérialisées par composant et par variété (ou générées à l'exécution) ; composants d'instances par variété et par sous-section, avec leur arbre ; jusqu'à 65 536 instances par composant d'instances ; copie CPU du tampon d'instances en option par variété.
- **Feuillage.** En édition : table de hachage spatiale et tableau d'instances par type ; au rendu : tampon d'instances par composant, arbre de grappes, tampons de dessin transitoires par vue.
- **Allocations par frame.** Collecte dynamique de lots pour le feuillage (tableaux de séquences d'indices par niveau, lots alloués dans l'allocateur de la frame) ; tampons volatils de niveaux de détail du terrain pour chaque vue.
- **Indirections sur le chemin chaud.** Un tampon d'indirection par terrain ; lecture de hauteur par échantillonnage de texture dans le vertex shader.
- **Disposition.** Hauteur sur 16 bits à un pas de 1/128 d'unité locale, soit environ 0,78 cm à l'échelle verticale par défaut de 100 `[à vérifier : défaut d'échelle verticale du nouvel acteur]` ; plage ±256 unités locales.

## 8. Invariants

- **INV-1.** Deux composants voisins se rejoignent sans fissure à tout niveau de détail : le niveau est continu, et la zone de fondu aux bords est un réglage (0,1 de la section par défaut, de 0,01 à 1).
- **INV-2.** Un groupe de niveaux de détail partagé par plusieurs terrains calcule ses niveaux ensemble, ce qui supprime les coutures entre terrains distincts.
- **INV-3.** Un composant de collision est enregistré pour chaque composant chargé du terrain ; sa géométrie correspond au niveau de maillage de collision choisi, pas au niveau dessiné.
- **INV-4.** Une couche se range dans un canal d'une texture de poids, par allocation ; une couche non allouée n'a pas de poids.
- **INV-5.** L'herbe ne se crée jamais hors d'une bande de garde calculée sur la distance de coupe de ses variétés (1,3 pour créer, 1,4 pour détruire).
- **INV-6.** Sans reconstruction en direct (désactivée par défaut), une retouche ne relance pas la construction du maillage de la géométrie virtualisée de l'app de référence : elle attend la sauvegarde ou une demande explicite `[à vérifier : comportement exact pendant le geste]`.
- **INV-7.** Le décalage de position des sommets (vent) d'un maillage de terrain de la géométrie virtualisée de l'app de référence est désactivé ; le terrain de la géométrie virtualisée de l'app de référence n'est pas dans la scène de lancer de rayons.
- **INV-8.** Une instance de feuillage appartient à une base (un composant sur lequel elle est posée) ; si la base disparaît, l'instance disparaît ou est détachée selon l'opération.

## 9. Cas limites et pièges

- **CL-1. Sculpture et la géométrie virtualisée de l'app de référence.** Après une sculpture, le maillage de la géométrie virtualisée de l'app de référence du terrain n'est pas à jour tant qu'une reconstruction n'a pas eu lieu : la reconstruction en direct est éteinte par défaut, elle est lancée à la sauvegarde ou sur demande, de façon asynchrone par proxy, avec un nombre limité de tâches simultanées. Piège : la vue d'édition et la vue du jeu cuit peuvent différer.
- **CL-2. Relief extrême.** Hauteur sur 16 bits : un relief de plusieurs kilomètres de dénivelé n'a de précision qu'en agrandissant l'échelle verticale, ce qui grossit d'autant le pas. Piège : marches visibles sur de grandes pentes douces.
- **CL-3. Trous.** Un trou est une couche de visibilité peinte ; il est traité par une matière masquée spécifique `[à vérifier : détail du mécanisme et coût en profondeur]`, et par un trou dans la collision.
- **CL-4. Nombre de couches.** Quatre couches par texture de poids ; le nombre de couches par composant est limité par un réglage (qui peut interdire d'en peindre plus) et par la matière. `[à vérifier : limite de lecteurs de textures de la matière]`.
- **CL-5. Herbe qui apparaît tard.** Un véhicule rapide franchit les bandes de garde avant que les composants d'herbe soient créés : seule une création à la fois par frame est permise par défaut ; la création est prioritaire dans certains cas (chargement, saut).
- **CL-6. Vent et ombres.** Tout feuillage dont les sommets sont déplacés par la matière (vent) marque ses pages d'ombre comme invalides à chaque frame (voir `ombres-virtuelles`, CL-8) ; un réglage par type et par variété d'herbe coupe cette déformation à partir d'une distance. Piège : coût des ombres lointaines du feuillage, même immobile.
- **CL-7. Sculpture sous les arbres.** Par défaut, sculpter le sol ne déplace pas les instances de feuillage : elles restent à leur hauteur ; deux autres modes recollent seulement sous le pinceau ou partout.
- **CL-8. Distance de coupe et fondu.** Le feuillage coupe par distance sur le processeur, le fondu de sortie étant dithéré ; le culling par distance côté GPU est désactivé pour ce composant parce qu'il supprimerait les instances avant leur fondu.
- **CL-9. Placement procédural par tuiles.** La simulation travaille par tuiles de 100 m par défaut, avec dix tuiles différentes seulement et une graine unique (42) ; les tuiles se recouvrent d'une bordure pour limiter les coutures. Piège : motif répétitif sur de grandes surfaces `[à vérifier : règle de choix de tuile parmi les dix]`.
- **CL-10. Partition du feuillage.** Les instances d'un type sont rangées dans un acteur par cellule d'une grille dont la taille est un réglage du monde `[à vérifier : valeur par défaut]` ; changer la grille impose une migration des instances.
- **CL-11. Collision et niveaux de détail.** La collision est construite sur un niveau réglable (mip de collision), simple et complexe ; un niveau plus grossier économise de la mémoire mais écarte la collision du relief dessiné.
- **CL-12. Vent sans SpeedTree.** La source de vent n'a pas d'effet sur une herbe ou un arbre ordinaire ; leur matière doit lire une autre source de vent ou un paramètre. `[à vérifier : mécanismes de matière pour le vent global]`.
- **CL-13. Grille de l'éclairage global de l'app de référence et de l'eau.** Le terrain non la géométrie virtualisée de l'app de référence est dessiné une seconde fois en grille fixe de niveau 0 pour la capture de l'éclairage global de l'app de référence, pour les textures virtuelles et pour la carte d'eau, ce qui multiplie les lots de dessin et les variantes de shaders.
- **CL-14. Édition à l'exécution.** Il n'existe pas d'édition du terrain à l'exécution ; les patchs de terrain sont réservés à l'éditeur (leur propre commentaire dit qu'ils n'agissent pas à l'exécution).

## 10. Coûts observés

Constats de lecture, pas mesures.

| Coût | Nature | Quand | Passe à l'échelle avec |
|------|--------|-------|------------------------|
| Calcul des niveaux de détail du terrain | travail inutile (scène immobile), tâche parallèle | chaque frame, chaque vue | nombre de sections × nombre de vues |
| Téléversement du tampon de niveaux | I/O CPU→GPU, allocation volatile | chaque frame, chaque vue | nombre de sections × vues |
| Culling GPU par tuiles | GPU | chaque frame | nombre de tuiles (mailles / 16) × vues |
| Dessin du terrain classique | GPU, un lot par niveau et composant | chaque frame | composants visibles ; échantillonnage de hauteur par sommet |
| Pixel du terrain | GPU | chaque pixel | nombre de couches, lectures de poids et de matière |
| Invalidation d'ombres du morphing | travail inutile | quand la différence de hauteur franchit un seuil | sections visibles, couches de clipmaps |
| Mise à jour de l'herbe | thread de jeu, boucle | chaque frame (intervalle réglable) | composants × variétés × sous-sections |
| Création d'un composant d'herbe | pool de travail, allocation | à l'entrée dans les bandes | positions (jusqu'à 65 536) ; arbre |
| Rendu des cartes d'herbe à l'exécution | GPU puis relecture | si activé | composants nouvellement approchés |
| Parcours de l'arbre de feuillage | thread de rendu ou tâche | chaque frame, chaque vue | nombre de composants d'instances, nœuds visités |
| Lots de dessin du feuillage | allocation de frame, dessin | chaque frame | niveaux de détail × sections × composants |
| Occlusion du feuillage | requêtes matérielles | chaque frame | requêtes par composant |
| Ombres du feuillage | GPU, invalidations | chaque frame si vent | instances ombrées |
| Reconstruction la géométrie virtualisée de l'app de référence du terrain | pool de travail | sauvegarde ou demande | composants d'un proxy |
| Fusion des couches d'édition | GPU, relecture | à chaque coup de pinceau | composants touchés × couches d'édition |
| Collision | création de corps, mémoire | à l'enregistrement et à la modification | composants chargés |
| Simulation procédurale | pool de travail, tirs de rayons | à la demande | tuiles × étapes |

**Compléments de lecture sur l'herbe (2026-12-15).** Constats de lecture du source de l'app de référence, valeurs lues là où elles prennent effet.

- Les cartes d'herbe d'un composant de terrain sont rendues par le GPU (hauteur sur 16 bits dans les deux premiers canaux, poids de chaque variété dans les autres), puis relues par le processeur de façon asynchrone, environ trois images plus tard ; la génération à l'exécution est éteinte par défaut (valeur de configuration). Le placement, lui, reste sur le processeur, par tâches du pool.
- Le nombre de candidats par composant vaut l'aire fois la densité, arrondi au carré supérieur de sa racine ; la densité réelle est multipliée par un facteur de qualité (de 0 à 1 selon le niveau de qualité : 0, 0,4, 0,8, 1, valeurs de configuration). Un candidat est gardé si le poids de la couche est dans l'intervalle permis et au moins égal à un tirage uniforme : la densité agit comme une probabilité de rejet. Création à 1,3 fois la distance de fin, destruction à 1,4 fois, durée de vie minimale de 30 images et 5 secondes, une création par image (quatre quand elle est prioritaire), quatre tâches au plus, 65 536 instances au plus par composant.
- Le fondu à distance est calculé dans le vertex shader, sur la taille de l'instance : un facteur linéaire entre la distance de début et celle de fin.
- Le feuillage animé invalide ses pages d'ombre à chaque image ; la parade principale est de ne plus appliquer le vent dans les niveaux lointains de l'ombre du soleil, avec un seuil quantifié en puissances de 2 (pour ne pas invalider en continu) et un biais réglable. L'invalidation se fait sur GPU, instance par instance, en ne parcourant que les pages allouées que la boîte de l'instance couvre, et rien n'est invalidé pour une instance cachée par la pyramide de profondeur. Les caches statique et dynamique sont séparés ; un objet sans invalidation pendant 100 images redevient statique ; le travail d'invalidation peut s'étaler sur plusieurs images. Chaque variété d'herbe choisit son comportement d'invalidation (auto, toujours, rigide, statique).
- Le feuillage de la géométrie virtualisée de l'app de référence est expérimental : les assemblages, le feuillage et les voxels sont éteints par défaut (valeurs de configuration). Le lointain y est en voxels (briques de 4×4×4, taille de voxel dérivée de l'aire du groupe), le vent par os plutôt que par décalage de sommets (0,1 ms pour 100 000 os, selon la documentation publique).
- L'anticrénelage temporel de l'app de référence détecte la géométrie fine (ligne de bord, trou de cluster) et relâche le rejet de l'historique ; il s'allume de lui-même quand le feuillage de la géométrie virtualisée de l'app de référence est actif.

## 11. Défauts identifiés

| Id | Défaut | Mécanisme en cause | Conséquence | Réf. D1–D16 | Gravité |
|----|--------|--------------------|-------------|:---:|:---:|
| `TVG-F1` | Niveaux de détail du terrain refaits à chaque frame | le tableau de niveaux de toutes les sections est remis à zéro, recalculé, et téléversé dans un tampon volatil par vue, même sans mouvement | coût CPU et GPU proportionnel aux sections pour une scène immobile | D16 | moyenne |
| `TVG-F2` | Mise à jour de l'herbe à chaque frame | une boucle sur tous les composants à portée, sur tous les types, toutes les variétés et sous-sections, pour les garder vivantes ; l'intervalle de tick par défaut est 1 | coût de thread de jeu sans changement ; grandit avec la portée | D16 | moyenne |
| `TVG-F3` | Herbe générée sur le processeur, en retard sur un véhicule | positions calculées par des tâches du pool, un composant créé par frame, quatre tâches au plus, cartes de densité rendues puis relues par GPU | herbe qui pousse sous les yeux ou arrive après le passage ; compromis entre latence et coût | D13 | haute |
| `TVG-F4` | Feuillage dessiné par parcours CPU de l'arbre | l'arbre de grappes est parcouru sur processeur pour chaque vue et chaque frame, le fondu et la distance de coupe sont traités là (le culling distance GPU est coupé), les lots sont construits par niveau et section | coût de thread de rendu proportionnel au nombre de composants visibles ; reconstruction de lots chaque frame | D7 | haute |
| `TVG-F5` | Un composant d'instances par type et par cellule | chaque type d'arbre est un composant, chaque cellule un acteur ; l'arbre, l'occlusion et les lots sont par composant | dizaines de milliers de composants dans un monde peuplé ; surcoût de chaque composant | D1 | moyenne |
| `TVG-F6` | Données d'édition d'instance lourdes | position en double, rotation et rotation d'avant alignement, échelle, base, identifiants : de l'ordre d'une centaine d'octets par instance, calcul de lecture, plus table de hachage | mémoire d'édition élevée ; un million d'instances pèse un ordre de grandeur de plus que sa version rendue | D4 | moyenne |
| `TVG-F7` | Vent réservé aux arbres SpeedTree | la source de vent n'agit que sur eux ; herbe et autres feuillages lisent leur propre matière | pas de vent commun pour la végétation, les particules, l'audio et la physique | hors liste | haute |
| `TVG-F8` | Vent par déplacement de sommets : ombres et coût | le décalage des sommets par la matière invalide les pages d'ombre en continu ; un réglage de distance par type coupe la déformation | coût d'ombres, qualité qui varie avec la distance | D16 | haute |
| `TVG-F9` | Le terrain de la géométrie virtualisée de l'app de référence cuit, rebuild différé | maillage construit hors ligne par proxy ; reconstruction en direct éteinte par défaut ; vent et lancer de rayons absents | une retouche rend le maillage périmé ; rebuild de tout un proxy ; ne se compare pas au rendu final pendant l'édition | D10 | haute |
| `TVG-F10` | Édition par fusion GPU et relecture CPU | les coups de pinceau passent par des cibles de rendu temporaires puis une relecture asynchrone vers la collision, l'herbe et la géométrie virtualisée de l'app de référence ; seuils pour contourner la précision GPU | latence de quelques frames pour voir la collision et l'herbe à jour ; coût proportionnel aux composants touchés et aux couches d'édition | D10 | moyenne |
| `TVG-F11` | Hauteur sur 16 bits, poids sur 8 bits | une texture de hauteurs RGBA8 porte hauteur et normale ; une texture de poids porte quatre couches | pas vertical grossier dans les grands reliefs ; faible plage de poids ; quatre couches par texture | hors liste | moyenne |
| `TVG-F12` | Permutations de shaders du terrain | trois familles de géométrie (standard, tuile pour le culling GPU, grille fixe pour textures virtuelles, eau, l'éclairage global de l'app de référence), plus la géométrie virtualisée de l'app de référence, croisées avec les matières | compilation multipliée ; risque de saccade de compilation | D6 | moyenne |
| `TVG-F13` | Plusieurs copies du relief | texture de rendu, collision simple et complexe, copie d'herbe, maillage de la géométrie virtualisée de l'app de référence, HLOD | mémoire multipliée et mises à jour à propager pour chacune | D4 | moyenne |
| `TVG-F14` | HLOD du terrain par proxy | un maillage et des textures par proxy, sans les fusionner (le code le note comme manque) ; taille de texture bornée à 1 024 par défaut | beaucoup de petits HLOD lointains ; qualité limitée | hors liste | moyenne |
| `TVG-F15` | Sculpture sans recollage du feuillage | par défaut les instances ne suivent pas le terrain modifié | arbres flottants ou enterrés après une retouche | hors liste | moyenne |
| `TVG-F16` | Placement procédural en tuiles répétées | tuiles de 100 m, dix tuiles uniques, graine fixe ; deux systèmes coexistent (Foliage procédural et PCG) | motifs répétés ; confusion sur le système à employer | hors liste | moyenne |
| `TVG-F17` | Le terrain est dessiné jusqu'à cinq fois | niveaux classiques, variante grille fixe pour les textures virtuelles, la carte d'eau, la capture de l'éclairage global de l'app de référence, et maillage de la géométrie virtualisée de l'app de référence | coût mémoire et lots doublés, risque de divergence entre représentations | D7 | moyenne |
| `TVG-F18` | Aucune édition ni déformation à l'exécution | patchs et couches d'édition réservés à l'éditeur ; seul le rendu d'une texture de hauteur ou de poids existe à l'exécution | pas de cratères, de traces, de creusement dans le jeu | hors liste | moyenne |
| `TVG-F19` | Herbe en copies d'un modèle, sans tri par brin | chaque touffe est une instance d'un maillage, regroupée en composants dont les arbres de grappes se parcourent sur processeur (voir TVG-F4) ; la coupe et le fondu se décident par composant ou par grappe, non par brin ; aucune occlusion par brin n'a été lue ; indices web (forums de l'app de référence, **rapporté**, versions 5.x) : la coupe, l'occlusion et le niveau de détail d'une instance hiérarchique se font **par grappe**, et la coupe par instance sur GPU est réservée à l'instance simple, par un réglage dont l'effet est contesté ; **non prouvé pour l'herbe de paysage** (reste à trancher par une lecture du source) | des brins invisibles (hors champ, masqués, vus par la tranche) restent dessinés tant que leur grappe l'est ; le coût d'une herbe dense grandit avec le nombre de brins dans les grappes visibles, non avec ce qui se voit. L'état de l'art écarte jusqu'à 75 % des brins par tri individuel sans perte visible (étude herbe, Jahrmann et Wimmer 2017) | D7 | moyenne |
| `TVG-F20` | Aucune interaction de l'herbe lue | aucune déformation de l'herbe par le joueur ou des corps n'a été relevée dans la lecture ; seul le vent propre à la matière agit `[à vérifier : traces de pas, poussée par des corps]` | pas de chemin dans l'herbe haute, pas de réaction d'un véhicule | hors liste | basse |

**Amendement du 2026-12-15 : TVG-F19 et TVG-F20 tranchés par une lecture plus poussée.** TVG-F20 est confirmé : l'herbe n'a aucune interaction native (pas de traces de pas, pas de poussée par des corps) ; la recette habituelle est une cible de rendu que le projet fait suivre à la caméra et que la matière de l'herbe lit pour déplacer ses sommets (lecture du source ; recherche sur les moteurs). Le marqueur `[à vérifier]` de TVG-F20 est levé pour l'interaction native, pas pour les extensions de tiers. TVG-F19 : la coupe et le fondu se font bien par instance, dans le vertex shader pour le fondu, et par grappe de l'arbre pour la coupe ; aucune occlusion par brin n'a été lue ; l'occlusion appliquée aux composants d'herbe reste `[à vérifier]`. Le vent n'a toujours pas de champ global : un vent directionnel somme des sources pondérées par la distance, sans texture de vent.

**TVG-F21 (complément, 2026-12-15).** Taille des brins d'une herbe de paysage : un intervalle d'échelle par axe (minimum, maximum), avec trois modes (uniforme, libre, deux axes liés), tiré par instance ; la taille peut être réduite quand le poids de la couche baisse (option éteinte par défaut, seuil de 0,5). Conséquence : une seule loi par variété, sans corrélation dans la touffe, sans lien avec la pente ou l'altitude, sans carte de hauteur peinte `[à vérifier : loi de tirage]`. Réf. : hors liste, gravité basse.

## 12. Comportements discutables à ne pas reproduire

- **Hauteur qui se lit dans une texture de rendu.** Le relief du jeu et la collision viennent d'une texture de couleur quantifiée ; la raison est historique (réutiliser le pipeline de textures), pas un besoin.
- **Composants de terrain de tailles à puissance de deux moins un.** Les tailles de sous-section dont le nombre de sommets est une puissance de deux (63 mailles par défaut) viennent de la contrainte d'une grille de sommets partagés dont les niveaux de détail se divisent par deux ; un moteur neuf n'a pas à s'y plier.
- **Une famille de géométrie par usage** (rendu, textures virtuelles, eau, l'éclairage global de l'app de référence) : conséquence de l'architecture des lots, pas d'un besoin.
- **Un composant par type et par cellule pour le feuillage** : conséquence d'un modèle où chaque composant porte ses propres distances, son arbre et ses requêtes d'occlusion.
- **Le vent des arbres lié à un format d'arbres.** Une seule source de vent pour un seul format d'asset est un héritage d'un fournisseur d'arbres.
- **Herbe qui dépend d'un tick de jeu.** La génération attend un thread de jeu qui cadence la création ; la raison est de brider le coût, pas de modéliser l'herbe.
- **Deux systèmes de placement procédural** (Foliage et PCG) : double héritage.
- **Ce que la comparaison avec une démo d'herbe WebGPU montre à ne pas faire** (audit du 2026-12-15, comme comparaison : ni modèle ni référence) : un semis identique répété de tuile en tuile et masqué par un bruit de couleur ; un tri des tuiles sur le processeur à chaque image ; un tri par brin dans le vertex shader qui envoie les brins rejetés à l'infini après en avoir payé le calcul (environ 80 % de calculs perdus sur une démo voisine, ordre de grandeur) ; un saut de niveau par tuile entière adouci par un éclaircissement aléatoire ; un reflet et une « translucidité » calculés d'après la caméra seule ; une interaction relevée à une vitesse liée à la cadence, qui couche l'herbe dans une direction au hasard ; des hauteurs de terrain en 8 bits ; un seul masque d'herbe par sol. L'app de référence n'a pas forcément ces défauts ; ils sont rangés ici pour que le design ne les rejoue pas (EX-27 à EX-40).
- **Reconstruction de maillage différée pour le terrain à haute densité** : héritage de la cuisson.

## 13. Ce que l'app de référence fait bien : la barre à dépasser

- Un terrain à l'échelle de dizaines de kilomètres, découpé en acteurs que la partition du monde charge, avec des niveaux de détail continus qui ne fissurent pas, une collision à hauteurs, et un HLOD lointain.
- Un mélange de couches d'une grande liberté (graphe de matière, quatre couches par texture, mélange par poids ou par hauteur) et une matière physique par couche.
- Un outillage d'édition riche : sculpture, peinture, rampe, érosion (thermique et hydraulique), bruit, miroir, copier-coller, splines, import et export de relief, couches d'édition non destructives, brosses pilotées par script, annulation.
- Un culling GPU du terrain par tuiles et un rendu par instances dont le coût de dessin ne dépend pas du nombre de sommets.
- Une herbe qui suit les couches peintes, avec distances de coupe, densité et échelle par variété et par plateforme, et des boîtes d'exclusion.
- Un mode de peinture du feuillage complet (peindre, effacer, réappliquer, sélection, remplissage), avec règles de pente, altitude, couches, collision ; un placement procédural par simulation d'écosystème (compétition, ombre, âge) et un système plus récent de graphe de génération (PCG) qui peuple le monde à l'exécution par grilles hiérarchiques.
- Un fondu dithéré entre niveaux de détail de feuillage, une mise à l'échelle de la densité par qualité, et la possibilité de désactiver le vent par distance.
- Des textures virtuelles à l'exécution pour fondre terrain et objets.
- Une tentative expérimentale d'un autre modèle de terrain (grands maillages sur la grille de la partition, modificateurs non destructifs, représentations par plateforme) qui montre la direction : la barre est un terrain sans composants de taille imposée.
- **Barre complémentaire pour l'herbe (état de l'art et démo étudiée, 2026-12-15).** À égaler au minimum : des brins générés sans mémoire par brin, un niveau de détail fondu sans saut, une portée de 100 à 220 m selon la qualité avec des préréglages lisibles (de 9 à 30 brins par m² au plus près), une interaction visible avec le joueur, un vent par champ de bruit partagé. À dépasser : tri par brin sur GPU avec occlusion et un dessin indirect par niveau, soleil réel dans la translucidité, ombres reçues et projetées, plusieurs espèces mêlées, hauteurs lisibles en précision suffisante, interaction indépendante de la cadence. Aucun chiffre de performance de la démo n'est publié ; les chiffres publiés de l'état de l'art ne sont pas comparables entre eux (étude herbe).

- **Herbe : ce que d'autres moteurs font bien, à égaler (2026-12-15, `etude-herbe.md`).** De l'app de référence : la taille réduite quand la densité baisse (bords de zones naturels, sans coût) ; l'hystérésis de création (1,3 et 1,4) et le quota de création par image ; l'invalidation d'ombres par instance sur GPU qui ignore les instances cachées et sépare les caches statique et dynamique ; le vent coupé dans les niveaux lointains de l'ombre, quantifié en puissances de 2 ; un seul modèle d'éclairage du feuillage (un diffus enveloppant tourné vers l'arrière, multiplié par un lobe de contre-jour large, avec une ombre de transmission séparée tirée de l'épaisseur, une opacité bornée pour que les ombres de contact ne l'éteignent pas, et une couleur de transmission stockée en racine carrée pour garder de la précision dans les sombres) ; la couleur et la normale du sol lues à la base du brin par une texture virtuelle de terrain ; la détection de géométrie fine de l'anticrénelage temporel. D'Unity (Book of the Dead, vérifié) : vent par pivots hiérarchiques codés dans la couleur des sommets ; carte d'épaisseur et profil de diffusion pour la translucidité ; petite végétation fusionnée en quinze à vingt morceaux par lieu ; ombre coupée à 15 m et végétation retirée au-delà de 25 m (ces deux distances : **rapportées, non revérifiées** le 2026-12-15) ; fondu de niveau de détail évité parce qu'il coûte. Un tutoriel d'herbe en compute pour Unity (vérifié) : tri en liste puis copie du compteur dans les arguments de dessin indirect, marge de tri au bord de l'écran contre les apparitions, 500 000 instances dont 89 000 restent. De Rockstar (RAGE) : un réglage de distance d'herbe qui commande aussi ses ombres, et le constat que les ombres d'herbe coûtent cher (guides tiers, vérifié ; Red Dead Redemption 2) ; un masque végétation/peau dans le G-buffer de GTA V (étude d'un tiers, vérifié) ; le reste (quads croisés au loin, alpha-to-coverage, fondu tramé) est de mémoire : **non prouvé** (aucune source retrouvée le 2026-12-15). De Guerrilla (Horizon) : placement sur GPU de plus de 100 000 objets en environ 250 µs (diapositives, vérifié) ; Forbidden West : tampon de visibilité et éclairage en calcul contre le coût de la découpe alpha du feuillage (vérifié sur console ; le portage PC a renoncé à ce chemin, gain décrit comme propre à la console : rapporté). De Ghost of Tsushima (résumés de tiers, `[à vérifier]`) : brin en Bézier cubique de 15 sommets de près et 7 de loin, un brin sur quatre au plus loin, touffes de Voronoï, environ 83 000 brins pour 2,5 ms, un seul dessin.

## 14. Exigences et questions pour le design

### Exigences

- **EX-1.** Un terrain est découpé en parties chargeables séparément par la partition du monde, avec un streaming qui ne bloque jamais la frame (D13).
- **EX-2.** Aucune fissure ni couture d'ombrage entre deux parties de niveaux de détail différents, y compris pendant un changement ; un test par combinaison de niveaux.
- **EX-3.** Scène immobile : aucun niveau de détail du terrain, aucune mise à jour d'herbe, aucune reconstruction de lots de feuillage, aucune invalidation d'ombres n'est refait (D16).
- **EX-4.** Le choix des niveaux de détail du terrain, de l'herbe et du feuillage est fait sur GPU, sans lot de dessin par instance ni par composant de type (D7).
- **EX-5.** Zéro allocation par instance et par frame ; tampons dimensionnés sur l'occupation (D4).
- **EX-6.** Une retouche d'une zone du terrain ne recalcule que cette zone (relief, collision, herbe, ombres, représentation lointaine) et ne bloque pas la vue 3D (D10).
- **EX-7.** Une retouche est annulable, y compris la peinture de poids et l'effet sur les instances.
- **EX-8.** Le relief a une précision suffisante pour des dénivelés de plusieurs kilomètres sans marches visibles, et un pas constant lisible.
- **EX-9.** Les couches de matière se composent sans explosion de permutations de shaders ; zéro compilation après le chargement (D6).
- **EX-10.** Chaque point de terrain a une hauteur, une pente, une couche dominante et une matière physique lisibles par la physique, la navigation, la végétation, les particules et l'audio.
- **EX-11.** La collision du terrain se met à jour en place après une retouche ; un corps posé dessus ne traverse pas le sol ni ne reste suspendu.
- **EX-12.** Les trous du terrain sont traités à la fois dans le rendu, la collision et la navigation.
- **EX-13.** La végétation se compte en millions d'instances dessinables ; une instance a un coût mémoire borné et connu.
- **EX-14.** Un vent unique et lisible, commun à tout ce que le vent touche (arbres, herbe, tissus, particules, audio), réglable par zone, qui ne force pas à invalider les ombres hors champ ni quand il est nul.
- **EX-15.** L'ombre de la végétation est possible à distance sans coût proportionnel au nombre d'instances ; le vent s'arrête de déformer au-delà d'une distance réglable.
- **EX-16.** Les niveaux de détail de végétation passent par un fondu sans saut, jusqu'à un imposteur ou une représentation lointaine ; un feuillage mince n'est pas supprimé par la simplification.
- **EX-17.** Une instance a un identifiant stable, un nombre aléatoire stable, et un point de mesure unique pour tous ses maillages.
- **EX-18.** Le placement procédural est déterministe : même graine, même résultat, et la reconstruction d'une zone voisine ne déplace pas les instances d'à côté.
- **EX-19.** Un seul système de placement procédural, avec règles (pente, altitude, couche, poids, distance à un objet), exclusions, sélection d'instances et volumes bloquants.
- **EX-20.** L'herbe n'a jamais de trou visible à la repousse : l'ancienne reste dessinée jusqu'à ce que la nouvelle soit prête, et ne dépend pas d'un tick.
- **EX-21.** La représentation lointaine du terrain et celle de la végétation sont produites par le même mécanisme et sur la même grille que le streaming (T-IO-9).
- **EX-22.** L'éditeur fournit sculpture, peinture, rampe, érosion, bruit, miroir, copier-coller, splines, import et export, avec couches d'édition, annulation, et aperçu des niveaux de détail et des jointures.
- **EX-23.** Toute action est une commande enregistrée, pilotable par terminal, MCP et UTCP ; toute valeur est un réglage déclaré avec un défaut.
- **EX-24.** Chaque niveau de rendu déclare ses réglages de terrain et de végétation, et dit ce qui est réduit à l'export web.
- **EX-25.** Le terrain peut être modifié à l'exécution (cratères, creusement) sans contourner la collision ni l'herbe.
- **EX-26.** Terrain et végétation éteints ne coûtent rien ; le module éteint laisse le document intact.
- **EX-27. Semis sans mémoire et sans motif répété (herbe).** Position, hauteur, largeur, couleur, orientation et appartenance à une touffe d'un brin se déduisent d'un hachage de sa position dans le monde : aucun brin n'est stocké, deux endroits du monde n'ont jamais le même semis, un même endroit donne le même brin d'une image à l'autre et après un déplacement de la grille. Source : `etude-herbe.md` (état de l'art) et l'audit du 2026-12-15 d'une démo commerciale d'herbe WebGPU, lue sans être exécutée (aucune mesure) ; présentation de Ghost of Tsushima (GDC 2021), rapportée par l'audit (seul son résumé officiel est vérifié) ; Ghost of Yōtei (blog PlayStation, 2025-10-23) et Horizon (GDC 2017, diapositives relues : ~250 µs de charge GPU moyenne pour tout le décor naturel) confirment la génération sur GPU. **Hachage : un seul hachage de la famille PCG 32 bits** pour tout le semis (JCGT 2020, Jarzynski et Olano ; billet de Reed du 2021-05-21 : « défaut conseillé pour GPU ») ; la comparaison avec d'autres familles n'a pas été relue en entier (preuve : partie 04 de l'étude).
- **EX-28. Tri par brin sur GPU, avec occlusion.** Le champ de vision, la distance, l'orientation (un brin vu par la tranche) et l'occlusion par la profondeur de l'image précédente écartent les brins avant tout calcul de forme ; le processeur ne teste ni tuile ni brin (D7, D16). **Piège connu** : la pyramide de l'image précédente donne de faux rejets quand la caméra bouge très vite ; la parade publiée pour les objets (la géométrie virtualisée de l'app de référence, SIGGRAPH 2021, rapportée) est l'occlusion en deux passes ; une marge de tri sur les bords et une seconde passe sont à mesurer au banc B-herbe-1 (tour « très vite »). Source : `etude-herbe.md` (état de l'art, partie 04) et l'audit du 2026-12-15 d'une démo commerciale d'herbe WebGPU, lue sans être exécutée (aucune mesure) ; Jahrmann et Wimmer 2017 (jusqu'à 75 % de brins écartés, matériel de 2013).
- **EX-29. Un dessin indirect par niveau de détail.** Les brins retenus vont dans une liste compacte ; le nombre d'appels de dessin ne dépend ni du nombre de tuiles ni de brins (la démo étudiée en fait jusqu'à environ 1 000 par vue). Source : audit ; étude herbe.
- **EX-30. Couverture constante, sans saut.** Plus un brin est loin, plus les brins gardés sont larges, avec un nombre de brins fractionnaire (le dernier à largeur fractionnaire), un sous-ensemble stable de brins qui disparaît (même graine), un brin plus fin qu'un pixel élargi ; aucun changement de niveau par tuile entière. Source : AMD GPUOpen sur l'herbe en mesh shaders (2024-03-20, vérifié : largeur élargie de `max / courant`, dernier brin à largeur fractionnaire) ; audit. Le « sous-ensemble stable emboîté » n'a **aucune publication d'herbe** : non prouvé, banc B-herbe-3 ; le principe voisin « retirer des éléments au hasard en compensant l'aire des restants » est publié (Cook et coll., SIGGRAPH 2007, Pixar).
- **EX-31. Retour à la couleur du sol au-delà de la portée.** Au-delà de la distance des brins, la couleur de l'herbe se fond dans celle du sol sans bord visible, pour une portée de fait illimitée à presque aucun coût. Source : audit, présentation de 2021 (rapportée).
- **EX-32. Contre-jour réel.** La lumière qui traverse un brin dépend de la direction du soleil, non de la caméra seule ; l'herbe est éclairée de dos quand on regarde vers le soleil. Elle lit les ombres, la lumière indirecte, le brouillard et le ciel comme tout autre sol. Source : audit (défaut de la démo étudiée) ; fiche T-RND-39 de l'étude des ombres ; la famille « approximation de translucidité fondée sur l'épaisseur locale » est celle de GDC 2011 (EA DICE, livrée dans Battlefield 3) ; le modèle précis retenu (lobe + ombre de transmission) n'a pas de preuve publiée et se mesure au banc B-herbe-6.
- **EX-33. Ombres reçues et projetées.** L'herbe reçoit les ombres du soleil ; les brins proches en projettent, le détail fin passe par des ombres de contact ; un vent qui bouge n'invalide pas les ombres lointaines à chaque image (voir CL-6, Q-9). Source : audit ; étude herbe.
- **EX-34. Interaction indépendante de la cadence et dans le sens du mouvement.** La déformation par le joueur et les corps se relève selon le temps écoulé réel, pas selon le nombre d'images ; l'herbe se couche dans le sens du mouvement ; la déformation est écrite sur GPU, sans envoi par image depuis le processeur. Source : audit (défauts de la démo étudiée : relevé de 5 % par image, couchage au hasard, 256 Ko envoyés par image) ; étude herbe.
- **EX-35. Plusieurs espèces mêlées.** Plusieurs variétés d'herbe (et de fleurs, de buissons bas) coexistent sur un même sol, chacune lue dans sa couche, avec ses propres hauteur, largeur, raideur, couleurs et densité. Source : audit (défaut de la démo étudiée, un seul masque).
- **EX-36. Hauteurs et normales du terrain lisibles par le GPU, en précision suffisante.** Le placement des brins lit des hauteurs d'au moins 16 bits (ou flottantes) : pas de marche visible sous le pied d'un brin (la démo étudiée a des marches d'environ 16 cm pour 40 m de dénivelé, probablement en 8 bits, DÉDUIT). Complète EX-8 et EX-10. Source : audit ; Horizon (GDC 2017, diapositives relues) range la hauteur du terrain en 16 bits à 0,5 m par texel, ce qui confirme la précision visée.
- **EX-37. Vent de monde partagé.** Le même champ de vent (direction, force, rafales, échelle) alimente les brins, les arbres, les particules et l'audio, avec une inclinaison de base par espèce ; la forme à retenir reste ouverte (Q-7). Complète EX-14. Source : audit ; AMD GPUOpen (vérifié) ; étude herbe.
- **EX-38. Le brin lui-même.** Une courbe dont la longueur se conserve quand elle se plie, une largeur qui s'effile, des normales qui donnent un brin rond avec peu de sommets, puis fondues vers la normale de la touffe avec la distance (anti-scintillement), des touffes qui partagent orientation et hauteur, une base plus sombre. Courbe de départ : **quadratique** (AMD GPUOpen, 2024-03-20 : 3 points de contrôle, 8 sommets par brin, normale mêlée à 25 % vers le haut) ; le cubique de Ghost of Tsushima n'est confirmé par aucune source primaire (rapporté par un fil tiers) : il ne s'adopte que si un banc d'aspect le montre meilleur. Source : AMD GPUOpen (vérifié) ; présentation de 2021 (rapportée par l'audit).
- **EX-39. Rien n'est recalculé quand rien ne change.** Caméra, vent, pousseurs et terrain immobiles : la liste des brins visibles et leurs ombres ne se recalculent pas (D16). Précise EX-3 pour l'herbe générée sur GPU. Source : règle D16 ; inférence.
- **EX-40. Chemin portable d'abord, chemins matériels ensuite.** Le chemin de base (calcul, liste compacte, dessin indirect) fonctionne sur tout matériel ciblé ; les mesh shaders (Metal, Vulkan, Direct3D 12) et les nœuds de maillage des graphes de travail (expérimentaux, Direct3D 12) peuvent s'y ajouter là où le matériel les porte, adoptés seulement si un banc les montre plus rapides sur ce matériel (DEC-142, DEC-148). Un réglage dit lequel est actif. Ce qui est écarté pour l'export web (mesh shaders, tessellation) ne l'est pas pour le natif. Source : étude herbe ; pages d'Apple, de Khronos et d'AMD ouvertes le 2026-12-15. Preuves relues (partie 04 de l'étude) : le dessin de maillage indirect exige Apple9 (le M2 Max, Apple8, ne l'a pas) ; les graphes de travail sont expérimentaux sous Vulkan (AMD) et leur gain publié (1,64 × contre ExecuteIndirect, RX 7900 XTX, pilote préliminaire, 2024-03-15) vient d'une démo AMD sans herbe ; le seul indice publié que les meshlets battent calcul + indirect est une thèse de juin 2026 sur une forêt (matériel illisible) ; la couverture des mesh shaders sur Android n'est pas prouvée.
- **EX-41. Cinq profils et un profil personnalisé, points de départ à fixer par banc.** Un profil est un jeu nommé de valeurs que le projet choisit par plateforme, que l'export web plafonne et que tout réglage surcharge. Cibles de cadence et de budget d'herbe proposées (jamais des mesures, à fixer par banc sur une machine de la classe cible du profil, DEC-148) : `rapide` (jeu, 120 images/s, environ 0,8 ms d'herbe) ; `jeu` (60 images/s, environ 1,5 ms, profil par défaut) ; `haut` (jeu haut de gamme, 60 images/s, environ 2,5 ms) ; `cinéma temps réel` (30 à 60 images/s, très haut de gamme, environ 6 ms) ; `cinéma image par image` (aucune limite de temps ; le temps par image est publié) ; et `personnalisé`. Quand on change de profil, tout ce qui règle l'herbe suit : densité, portée, segments, couches d'ombre, mode de lumière indirecte, qualité du vent, finesse de l'interaction, flou de mouvement, accumulation. Source : `etude-herbe.md` (parties 3 à 6) (partie 5, valeurs « points de départ » ; noms de profils proposés par l'étude).
- **EX-42. Plafond dur de brins par image.** Un nombre maximal de brins générés par image dimensionne les listes (D4) et borne le coût quel que soit le réglage ; atteindre le plafond se voit (EX-52). Départs proposés, à fixer par banc : 150 000 (`rapide`), 300 000 (`jeu`), 600 000 (`haut`), 2 000 000 (`cinéma temps réel`), 20 000 000 (`cinéma image par image`). Source : `etude-herbe.md` (parties 3 à 6) (4, 5).
- **EX-43. Régulateur de budget sans lecture bloquante.** Un régulateur facultatif compare le temps GPU de l'herbe, lu par des requêtes de temps de l'image précédente, au budget du profil et baisse la densité de départ en douceur (amincissement continu, pas de saut ; réaction de 2 à 3 images) ; il n'attend jamais le GPU et ne lit rien de façon bloquante (D13). Éteint par défaut. Source : `etude-herbe.md` (parties 3 à 6) (4).
- **EX-44. Un profil change aussi l'éclairage et les ombres.** Le passage de `jeu` à `cinéma` ne change pas que la densité : ombres de brins sur toute la portée, lumière indirecte par rayons, flou de mouvement, accumulation, aucun amincissement, aucun upscaler. La transmission, l'ombre de transmission, les ombres de contact et le vent de monde restent actifs dans tous les profils. Même générateur pour le jeu et le cinéma. Mieux que l'app de référence : en lecture de cette spec, sa qualité d'herbe ne change que la densité et la distance de coupe. Source : `etude-herbe.md` (parties 3 à 6) (3.5, 5).
- **EX-45. Espèces mêlées, réglables une à une (éditeur).** Une liste d'espèces (herbe haute, herbe courte, fleurs, trèfle, mousse, buissons bas) ; par espèce : hauteur, largeur, courbure, raideur, couleurs de racine et de pointe, variation, force de touffe, poids par couche de terrain (une espèce sur plusieurs couches), pente et altitude permises, résistance au vent, sensibilité aux pas, réponse à la coupe ; l'ordre de préséance est un réglage visible ; une palette d'espèces par biome. Mieux que l'app de référence : une variété liée à une couche, sans préséance visible (spec, section 3) ; mieux qu'Unity : un pinceau de détail par maillage ou texture, sans biome (étude herbe, 6.1). Source : étude herbe, 6.2 (1).
- **EX-46. Peinture de densité non destructive, aperçu GPU immédiat (éditeur).** Pinceau (taille, dureté, force), effacer, lisser, remplir par règle, boîtes et volumes d'exclusion, couches annulables par différences de tuiles ; une retouche ne recalcule que la tuile touchée (D10, EX-6, EX-7). Mieux que l'app de référence : l'herbe y suit les couches peintes, avec une carte relue par le processeur (TVG-F3, TVG-F10) ; mieux qu'Unity : lots de 1 023 sans budget affiché (étude, 6.1). Source : étude herbe, 6.2 (2) ; étude de l'éditeur (T-EDI-4, T-EDI-23).
- **EX-47. Aperçu des niveaux de détail (éditeur).** Vue colorée des bandes (brins pleins, fins, touffes, sol coloré), brins par m², carte des brins écartés (hors champ, occlusion, orientation), surdessin, couches d'ombre (dynamique, figée, contact), et une caméra virtuelle pour voir une autre distance sans bouger. Mieux que l'app de référence et Unity : leurs aperçus montrent le niveau de détail du maillage, pas ce que le tri écarte (inférence de l'étude). Source : étude herbe, 6.2 (3).
- **EX-48. Vent visible dans la vue 3D (éditeur).** Direction, force, rafales (fréquence, durée), échelle, sources locales (tourbillon, souffle) posées dans la scène, flèches du champ de vent dessinées dans la vue, bouton « figer le vent » ; c'est le vent du monde (EX-14, EX-37). Mieux que l'app de référence : sa source de vent n'agit que sur un format d'arbres (TVG-F7) et rien ne le montre dans la vue. Source : étude herbe, 6.2 (4).
- **EX-49. Profil par plateforme, avec avant/après (éditeur).** Un sélecteur de profil par plateforme et une comparaison de deux profils côte à côte (curseur de séparation) avec le coût de chacun, et un résumé « ce que ce profil change ». Mieux que l'app de référence et Unity : aucun des deux ne propose un profil jeu ou cinéma d'un clic ni ne montre le coût de chacun. Source : étude herbe, 6.2 (5).
- **EX-50. Panneau de coût en direct, par étage, avec barre de budget (éditeur).** Temps GPU par étage (tri, semis, compaction, dessin, ombres, éclairage), brins générés, gardés et dessinés par niveau, appels de dessin, mémoire, pages d'ombre invalidées, barre verte, orange, rouge face au budget du profil, historique de quelques secondes, export JSON ; placé à côté de l'endroit où l'on peint. Mieux que l'app de référence et Unity : aucun n'affiche le coût de l'herbe à côté du pinceau (étude, 6.1). Source : étude herbe, 6.2 (6) ; critère C-8.
- **EX-51. Témoin du régulateur (éditeur).** L'interrupteur « tenir le budget » montre quand il agit (densité réduite en cours). Mieux que l'app de référence et Unity : la qualité y est un réglage fixe, sans budget qui s'applique. Source : étude herbe, 6.2 (7).
- **EX-52. Avertissement de plafond (éditeur).** Quand le plafond de brins (EX-42) est atteint, l'éditeur l'indique et dit ce qui est écarté. Source : étude herbe, 6.2 (7).
- **EX-53. Pousseur d'essai (éditeur).** Un pousseur que l'on promène dans la vue pour voir le couchage, le relevé (en secondes), la coupe et la repousse, avec son coût. Mieux que l'app de référence : l'interaction n'y a pas été lue (TVG-F20) ; mieux qu'Unity : non prouvé (la page de documentation 6.3 des détails de terrain, relue, ne décrit aucune interaction ; une absence n'est pas une preuve). Source : étude herbe, 6.2 (8).
- **EX-54. Simulation d'un GPU plus modeste (éditeur).** Une bascule fait voir le chemin réduit (GPU intégré, console portable) sans posséder le matériel, avec le même code que sur la cible (DEC-148). Mieux que l'app de référence et Unity : leurs prévisualisations de plateforme changent le rendu général, pas un budget d'herbe (inférence). Source : étude herbe, 6.2 (9).
- **EX-55. Image de référence cinéma (éditeur).** Un bouton rend l'image par accumulation d'images avec flou de mouvement ; elle sert aussi aux bancs de qualité (C-11). Source : étude herbe, 6.2 (10).
- **EX-56. Composants, pilotable, fidèle, à jour.** Tous les panneaux d'herbe n'emploient que les composants communs de l'interface (DEC-265) ; chaque action est une commande du terminal, de MCP et d'UTCP (règle 9) ; l'aperçu de l'éditeur est le chemin du jeu, pas une approximation ; chaque nouveau réglage du moteur apparaît dans l'éditeur par son schéma, et un essai le garde (règle 10). Source : étude herbe, 6.2 (11) et « comment faire mieux ».
- **EX-57. La taille des brins est une loi par espèce, pas une valeur.** Chaque espèce déclare, en unités réelles (mètres pour la hauteur, millimètres pour la largeur, degrés pour les angles), une hauteur minimale et maximale avec une loi de tirage (pas seulement uniforme : au moins uniforme, triangulaire, normale tronquée, log-normale), une largeur à la base (en fourchette, comme la hauteur), un effilement vers la pointe, une courbure, une inclinaison de repos, une torsion et une raideur ; chacune a son défaut et ses bornes (section 16.1). Ordres de grandeur réels, **sourcés en partie** (extensions universitaires, relues le 2026-12-15, voir la partie 04 de l'étude) : pelouse tondue de 5 à 10 cm pour les pelouses d'Amérique du Nord (pâturin et fétuque : 2 à 4 pouces) ; plus bas pour un terrain de sport (non sourcé) ; pelouse non tondue de 10 à 20 cm et prairie de 20 à 80 cm : **non prouvés** comme règle ; grandes herbes de prairie de 0,8 à 2 m (grand barbon, panic raide, rapporté) ; largeur de feuille d'environ 1,5 mm (ray-grass, rapporté) à environ 13 mm (fétuque élevée, panic raide, rapporté), 2 à 6 mm pour le grand barbon. Le plan web de Trillion3D propose, sans mesure, une hauteur de 0,25 à 0,6 m et une largeur au pied de 4 à 9 mm par défaut, en fourchettes (hauteur et largeur au pied), avec une finesse de pointe, une inclinaison au repos, une torsion, une variation lente à grande échelle, une couche peinte du terrain qui multiplie la hauteur, une couleur sèche et une sécheresse avec sa variation : les mêmes notions que ci-dessous, puisque l'export web les partage (les noms de champs viendront du design). Source : demande du mainteneur du 2026-12-15 (réalisme de la taille des brins) ; lecture de l'app de référence ; audit d'une démo commerciale d'herbe WebGPU ; `etude-herbe.md`. Mieux que l'app de référence : un intervalle d'échelle par axe, une seule loi tirée par instance (nul réalisme de touffe) ; mieux que la démo étudiée : une hauteur tirée d'un bruit de monde élevé à une puissance, modulée seulement par son masque d'herbe.
- **EX-58. Les variations qui font le réalisme.** (a) La hauteur est corrélée dans la touffe (les brins d'une touffe partagent une part réglable de leur hauteur, de leur direction et de leur courbure) ; (b) une variation lente à grande échelle, par un bruit stable ancré au monde, fait varier la hauteur et la teinte sur des dizaines de mètres, sans motif répété ; (c) la hauteur peut dépendre de la pente, de l'altitude, de l'humidité (si le monde en porte une carte) et du poids d'une couche du terrain, par des courbes réglables ; (d) la hauteur baisse quand la densité peinte baisse, aux bords d'une zone peinte (jamais avec la distance ni le profil : EX-61) (ce que fait l'app de référence par un réglage éteint par défaut : ici actif par défaut, point de départ à fixer) ; (e) deux espèces voisines ne partagent pas leur loi. Source : demande du mainteneur du 2026-12-15 (réalisme de la taille des brins) ; lecture de l'app de référence ; audit d'une démo commerciale d'herbe WebGPU ; `etude-herbe.md` ; lecture de l'app de référence (taille atténuée par le poids).
- **EX-59. Carte de hauteur peinte, non destructive.** Un pinceau de hauteur (tonte, chemin, bord de route, herbe écrasée, pelouse haute) écrit un facteur de hauteur dans une couche d'édition par espèce, avec aperçu GPU immédiat, annulation par différences de tuiles, une retouche qui ne recalcule que la tuile touchée (D10) ; la coupe (par un outil, un véhicule, un corps) change la hauteur dans cette carte et la repousse la rend, en temps réel (constante de repousse réglable). La carte de hauteur peinte est distincte de la carte de densité : un sol peut être dense et tondu. Source : demande du mainteneur du 2026-12-15 (réalisme de la taille des brins) ; lecture de l'app de référence ; audit d'une démo commerciale d'herbe WebGPU ; `etude-herbe.md` ; EX-46.
- **EX-60. Saison et âge (optionnel, par espèce).** Un état continu (vert, sec, jaune, paille) fait varier la couleur de racine et de pointe, la raideur et la hauteur ; il peut suivre une carte peinte, une valeur de monde (saison) ou l'âge depuis la dernière coupe. L'état de l'art le justifie comme extension (AMD GPUOpen, 2024-03-20, ne le **réalise pas** : la page le range dans ses « travaux futurs », où l'herbe serait plus souple en saison chaude, plus raide et plus basse en saison froide ; vérifié) ; « aucun moteur lu ne l'offre en natif pour l'herbe » : **non prouvé** (absence dans les pages relues). Il comporte une couleur sèche, un degré de sécheresse et sa variation lente (notions que le plan web de Trillion3D a adoptées le 2026-12-15 : l'export les partage). Valeur par défaut : éteint. Source : AMD GPUOpen ; plan web ; inférence.
- **EX-61. Invariant de cohérence : la taille réelle d'un brin ne dépend jamais de la distance, du profil, du niveau de détail ni de la cadence.** Seuls le nombre de brins, leur largeur de couverture (EX-30), le nombre de segments et la qualité d'éclairage changent. Sinon l'herbe « pousse » quand la caméra bouge ou quand on change de profil. Les profils jeu et cinéma (EX-41) changent la densité et les segments, jamais la taille ; au loin, ce sont toujours les mêmes brins qui sont retirés (amincissement stable du semis, EX-27), la couleur d'ensemble rejoint celle du sol (EX-31), et le web a adopté la même règle le 2026-12-15 (il abandonne la hauteur qui tendait vers zéro à la distance de fin) ; un brin gardé au loin garde sa hauteur monde, et seul l'élargissement de couverture compense sa finesse. Contrôle : un essai mesure la hauteur monde d'un même brin depuis plusieurs distances et sous tous les profils, et exige l'égalité (aux tolérances de quantification près). Source : demande du mainteneur du 2026-12-15 (réalisme de la taille des brins) ; lecture de l'app de référence ; audit d'une démo commerciale d'herbe WebGPU ; `etude-herbe.md` ; AMD GPUOpen (largeur élargie, longueur conservée, vérifié).
- **EX-62. Interface de la taille des brins (éditeur).** Un aperçu en direct des lois d'une espèce : histogramme de la hauteur et de la largeur tirées (sur un échantillon du monde ou de la vue), un brin type et un brin de chaque extrémité de la loi affichés à l'échelle réelle à côté d'une silhouette de référence (une main, un mollet), la hauteur effective sous le pointeur ; un pinceau de hauteur (EX-59) ; chaque loi réglable par des composants communs (DEC-265) et par commande de terminal, MCP et UTCP (règle 9). Mieux que l'app de référence : un champ « échelle min, max » sans aperçu de ce qu'il donne dans le monde ; mieux qu'Unity : un réglage de hauteur par type de détail sans histogramme (étude herbe, 6.1 ; l'aperçu d'Unity : **non prouvé**). Source : demande du mainteneur du 2026-12-15 (réalisme de la taille des brins) ; lecture de l'app de référence ; audit d'une démo commerciale d'herbe WebGPU ; `etude-herbe.md`.

### Questions

- **Q-1.** Quelle représentation du sol : champ de hauteurs en texture, maillage à clusters, ou les deux ? Quelle taille de partie chargeable ?
- **Q-2.** La hauteur et les poids sont-ils stockés dans des textures de rendu, des tampons, des tuiles virtuelles ? Quelle précision de hauteur ?
- **Q-3.** Comment mélanger les couches de matière sans permutations (matière unique, tableaux de textures, texture virtuelle) ? Combien de couches ?
- **Q-4.** Le terrain participe-t-il à l'éclairage global et aux ombres lointaines comme n'importe quelle géométrie, ou reste-t-il un cas à part ?
- **Q-5.** Comment relier le découpage de l'éditeur, celui de la partition du monde et celui de la végétation ?
- **Q-6.** L'herbe est-elle générée sur GPU à partir des couches, sans carte relue par le processeur, ou stockée ? *Complément (2026-12-15).* Options : (a) tout sur GPU, sans mémoire par brin (EX-27), densité lue dans la couche peinte ; (b) carte de densité cuite, lue par le GPU sans relecture processeur ; (c) brins stockés (l'app de référence, voir TVG-F3 : en retard sur un véhicule rapide). L'état de l'art (étude herbe) retient (a) : zéro mémoire par brin, aucun motif répété ; la démo étudiée, dont les attributs de brins sont remplis une fois par le processeur, répète son semis. Reste à décider : la graine et le hachage, la taille de cellule, ce qui se met en cache quand rien ne change (EX-39), et la façon dont une retouche du terrain ou des couches se propage (Q-15).
- **Q-7.** Quelle forme de vent : champ de vents, texture de vent, courbes par zone ? Comment les particules, l'audio et la physique le lisent-ils ? *Complément (2026-12-15).* Options : un champ de bruit qui défile dans le sens du vent (la démo étudiée, Ghost of Tsushima en un seul champ partagé processeur et GPU, rapporté) ; une texture de vent de monde lue par les brins, les arbres, les particules, l'audio ; des courbes par zone ; un vent par os pour les arbres (feuillage de la géométrie virtualisée de l'app de référence, rapporté par l'audit, non lu ici). L'état de l'art donne à l'herbe un bruit défilant plus une inclinaison de base par espèce, des rafales, et un vent qui n'invalide pas les ombres (EX-33, EX-37).
- **Q-8.** Quels imposteurs ou représentations lointaines pour les arbres (billboards, volumes, géométrie virtualisée) ? Et pour l'herbe ? *Complément (2026-12-15), pour l'herbe.* Options : moins de brins mais plus larges (EX-30) ; un ou deux panneaux croisés texturés à distance moyenne (variante de la démo étudiée) ; un fondu vers la couleur du sol (EX-31) ; une représentation lointaine en voxels de la taille d'un pixel (feuillage de la géométrie virtualisée de l'app de référence, rapporté par l'audit) ; une image lointaine en texture (présentation de 2021, rapportée). Un chemin en mesh shaders réduit la géométrie sans liste intermédiaire (étude herbe).
- **Q-9.** Comment ombrer la végétation lointaine sans invalider chaque frame ?
- **Q-10.** Le placement procédural se fait-il à l'édition, à la cuisson ou à l'exécution ? Un graphe commun ?
- **Q-11.** La modification du terrain à l'exécution est-elle dans le périmètre ? Avec quelle collision ?
- **Q-12.** Que stocke le fichier d'un monde de plusieurs dizaines de kilomètres : relief, poids, instances ? À quelle taille ?
- **Q-13.** Quel plafond de coût (instances par frame, triangles) et par niveau de rendu ?
- **Q-14.** Les splines (routes, rivières) sont-elles des données du terrain ou des retouches appliquées ?
- **Q-15.** Comment le feuillage et l'herbe se comportent-ils quand le terrain change (recollage, régénération) ? *Complément (2026-12-15).* Avec une herbe sans mémoire (EX-27), il n'y a rien à recoller : le semis relit les hauteurs et les couches et suit toute retouche ; reste à décider ce qui s'invalide (les hauteurs lisibles par le GPU, EX-36, et la carte de densité) et à garder l'ancienne herbe dessinée tant que la nouvelle n'est pas prête (EX-20).
- **Q-16. (herbe, 2026-12-15)** Faut-il un chemin par mesh shaders ou par nœuds de maillage en plus du chemin en calcul, sur quels matériels, d'après quels bancs (étude herbe, bancs de préparation) ? Preuves au 2026-12-15 (partie 04 de l'étude) : indice publié favorable aux meshlets sur une forêt, sans matériel lisible ; dessin de maillage indirect absent d'Apple8 ; graphes de travail expérimentaux sous Vulkan.
- **Q-17. (herbe, 2026-12-15)** Quelle part des brins l'occlusion écarte-t-elle réellement dans un monde ouvert, et le tri par brin coûte-t-il moins que ce qu'il économise sur un matériel intégré ?
- **Q-18. (herbe, 2026-12-15)** Quel plafond de brins par vue et par niveau de rendu, et quelles portées et densités par préréglage (la démo étudiée : de 100 m et 9 brins par m² à 220 m et 30) ? Les réglages et préréglages sont repris dans une seconde passe.

### Bancs proposés pour l'herbe

Un seul banc à la fois sur la machine, en plein écran, machine, commande et commit publiés, trois régimes (caméra fixe, en marche environ 2 m/s, très vite environ 30 m/s avec rotation brusque), dix tours chacun, jamais pendant que l'app de référence tourne (DEC-068). Les noms sont des propositions de l'étude. Source : `etude-herbe.md`, partie 7.

- **Mire dédiée « herbe »** : prairie à graine fixée, nombre de brins connu, trois zones (proche, moyenne, lointaine), champ de contre-jour, zone à pousseur, vent réglable.
- **B-herbe-1** compute et dessin indirect : temps par étage, brins gardés, trois régimes, avec et sans occlusion. **B-herbe-2** mesh shaders face à B-herbe-1, là où le matériel les porte. **B-herbe-3** semis emboîté contre niveau par tuile : stabilité d'image à image, coût. **B-herbe-4** élargissement sous le pixel sous anticrénelage temporel et upscaler. **B-herbe-5** ombres : deux couches contre ombre complète, coût et invalidations quand le vent bouge. **B-herbe-6** transmission : coût et gain de réalisme. **B-herbe-7** interaction à 30 et 120 images/s, relevé identique en secondes. **B-herbe-8** petits triangles sur GPU à tuiles (1, 2, 4 pixels). **B-herbe-9** scène immobile : coût proche de zéro (EX-39). **B-herbe-10** cinéma : temps par image et convergence.
- **cmp-herbe** (B-herbe-11) : la même scène (même terrain, même couche, même densité visuelle) face à l'app de référence dans trois configurations (herbe de paysage par défaut, génération procédurale sur GPU, et, à part, le feuillage de la géométrie virtualisée de l'app de référence pour les arbres seulement), dans les trois régimes, en plein écran. Plancher : strictement plus d'images par seconde, en moyenne et sur le 1 % le plus lent (C-10) ; cible : le double ; lu avec l'écart à la référence et la stabilité (C-11). Aucun chiffre publié n'est utilisable comme cible dure : les chiffres à battre se mesurent d'abord sur l'app de référence, sur la même machine.
- Mesures de chaque banc : temps GPU par étage (requêtes de temps), temps d'image moyen et 1 % le plus lent, brins générés, gardés et dessinés, taux de rejet de chaque test, surdessin, mémoire, écart d'image à image, écart à une image accumulée de 64 images ou plus.

## 15. Limites de cette spec

- Lancer de l'app de référence n'a pas été employé : tout vient de la lecture. Aucun constat d'observation.
- **Lu en surface.** La liste exacte des tailles de composant permises ; le plafond de couches par composant dû aux lecteurs de textures de la matière ; ce que la vue dessine entre une sculpture et la reconstruction de la géométrie virtualisée de l'app de référence ; l'occlusion appliquée au terrain (le culling par tuile n'a montré que le frustum) ; le choix de la tuile parmi les dix du placement procédural ; la taille par défaut de la grille de partition du feuillage ; la valeur par défaut de l'échelle verticale ; le détail des trous (matière masquée).
- **Non lu.** Les shaders de matière du terrain et le mélange de couches ; la matière physique rendue sur GPU ; les splines de terrain ; l'éclairage précalculé du terrain ; l'eau (rivières, lacs, océan) ; les éléments PCG au-delà de leurs en-têtes ; le placement de feuillage par volumes ; les greffons expérimentaux (terrain à maillage, mode d'édition de maillage, hauteur virtuelle en maillage, végétation procédurale) lus seulement dans leur description et leurs en-têtes principaux.
- **Dépend d'autres specs.** Culling d'instances, ombres virtuelles, textures virtuelles, géométrie virtualisée, monde, physique.
- **Constat croisé avec l'étude de Trillion3D.** Cette lecture établit que plusieurs éléments que l'étude de Trillion3D classe « d'origine à établir » viennent de l'app de référence : les bandes de garde de l'herbe (1,3 et 1,4), les valeurs par défaut du feuillage (densité 100, pente 0–45 degrés, poids minimal 0,5, échelle de collision 0,9, dix tirs de moyenne), la tuile de 100 m et la graine 42 du placement procédural, le fondu dithéré. À corriger dans l'étude à sa remise à jour (T3D-11).
- **Herbe, matière ajoutée le 2026-12-15.** EX-27 à EX-40, TVG-F19 et TVG-F20, les compléments de Q-6, Q-7, Q-8, Q-15 et les questions Q-16 à Q-18 ne viennent pas d'une lecture de l'app de référence en plus : ils viennent de l'étude herbe (sources en ligne, vérifiées ou non, voir ses limites) et de l'audit d'une démo, lue sans être exécutée, dont aucune valeur n'a été mesurée. L'interaction de l'app de référence (TVG-F20) est tranchée ; l'occlusion des composants d'herbe (TVG-F19) reste **non prouvée** (indices web seulement) et se tranche par une lecture du source. La section 16 n'est pas complétée pour les réglages d'herbe (densité, portée, préréglages, interaction) : seconde passe prévue. Seconde passe du même jour (étude herbe écrite) : EX-41 à EX-56, les bancs proposés et la section 16.1 ; les valeurs de profils sont des points de départ à fixer par banc, jamais des mesures ; les noms de réglages et le module « sward » sont des propositions.
- **Herbe, lectures du 2026-12-15 (troisième passe).** Lu dans le source de l'app de référence : placement et réglages de l'herbe de paysage, échelle par variété, formule de transmission du feuillage, coupure du vent dans l'ombre lointaine, invalidation par instance, réglages du feuillage de la géométrie virtualisée de l'app de référence (par sondage de repères vérifiés dans le source local ; quelques numéros de ligne approximatifs). Non lu : la formule de la matière d'herbe au vent fournie avec le moteur (fichier binaire, déduite d'une onde en dents de scie déphasée par la position le long du vent) ; le détail du décalage de profondeur de pixel et des shaders de l'anticrénelage temporel ; trois pages de documentation de l'app de référence revenues vides (feuillage à deux faces, types d'herbe de paysage, texture virtuelle d'exécution). Pour les autres moteurs : aucune source primaire trouvée pour Red Dead Redemption 2 (hors guides de réglages), Far Cry 5 (hors terrain), Frostbite et Ghost of Yōtei ; les diapositives de Ghost of Tsushima n'ont pas été lues. Les points marqués de mémoire ou de résumé tiers restent non vérifiés.

## 16. Actions et états pilotables

Règle : `docs/regles/09-tout-pilotable.md`.

| Action ou état | Nature | Canal dans l'app de référence | Pilotable sans interface graphique ? | Remarque |
|----------------|--------|---------------|:---:|----------|
| Sculpter (élever, creuser, lisser, aplanir, rampe, érosion, bruit, miroir, copier-coller) | action | éditeur (mode de terrain), outils scriptables par script visuel | partiel | Les outils scriptés existent, pas de commande console |
| Peindre une couche, effacer, remplir | action | éditeur | non | |
| Importer et exporter un relief ou des poids | action | éditeur, commandlets d'import `[à vérifier]` | partiel | |
| Créer, redimensionner, étendre un terrain | action | éditeur | non | |
| Reconstruire le maillage de la géométrie virtualisée de l'app de référence, les cartes d'herbe, les HLOD | action | éditeur, ligne de commande de construction | oui | Étapes de construction du monde |
| Activer la reconstruction de la géométrie virtualisée de l'app de référence en direct | réglage | console | oui | |
| Régler les niveaux de détail du terrain (taille d'écran, distribution, fondu), forcer un niveau | réglage | propriétés de l'acteur, console | oui | Mises à l'échelle par qualité en option |
| Forcer un niveau de détail ; visualiser les niveaux, la collision, les zones sales | réglage | console, modes d'affichage | oui | |
| Activer ou désactiver le culling GPU du terrain | réglage | console | oui | |
| Multiplier la densité et la distance de coupe de l'herbe ; activer l'herbe ; vider le cache d'herbe | réglage, action | console | oui | |
| Régler les bandes de garde, le nombre de créations par frame, les tâches simultanées | réglage | console | oui | |
| Activer ou non la génération d'herbe à l'exécution | réglage | console | oui | |
| Activer l'herbe d'un acteur de terrain | réglage | propriété, script | oui | |
| Boîtes d'exclusion d'herbe | action | acteurs, script | oui | |
| Types d'herbe : densité, distances, échelle, alignement, ombres | réglage | éditeur | non | Plusieurs valeurs par plateforme et qualité |
| Peindre, effacer, réappliquer, sélectionner, remplir le feuillage | action | éditeur | non | |
| Placer des instances de feuillage par script | action | script | partiel | |
| Multiplier la densité du feuillage ; forcer un niveau ; désactiver la coupe | réglage | console | oui | |
| Distance de coupe, niveaux de détail, déformation par distance d'une instance | réglage | propriétés du type | non | |
| Mode de recollage du feuillage sur le terrain modifié | réglage | paramètres du projet | oui | Aucun recollage par défaut |
| Simuler un volume de feuillage procédural | action | éditeur, script | partiel | |
| Générer avec PCG (à la charge, à la demande, à l'exécution) | action | éditeur, script | partiel | |
| Régler la source de vent (force, vitesse, rafales, rayon, type) | réglage | éditeur, script | oui | N'agit que sur les arbres SpeedTree |
| Rendre une texture de hauteur ou de poids dans une cible, à l'exécution | action | script | oui | |
| Nombre d'instances visibles, statistiques de feuillage | lecture | statistiques de console | oui | |
| Cartes d'herbe en attente de rendu | lecture | code | non | |
| Événements « terrain modifié », « cellule chargée » | événement | code | non | |

Valeurs figées dans le code de l'app de référence qui gênent : taille de tuile de culling du terrain (4×4 mailles), nombre de lots par niveau de détail, 16 bits de hauteur, quatre couches par texture, branchement de l'arbre de feuillage (réglable en console mais pas par type), taille de tuile de simulation (réglable sur l'asset mais pas par volume), maximum de 32 couches d'édition.

### 16.1 Herbe : actions, états et réglages à rendre pilotables (exigences de spec, seconde passe du 2026-12-15)

Ce ne sont pas des constats de l'app de référence : ce sont les actions, les états et les réglages que l'herbe du moteur natif devra offrir (règles 3, 4 et 9), tirés de `etude-herbe.md` (parties 5 et 6). Tout se joue depuis un terminal, par MCP et par UTCP ; les panneaux de l'éditeur ne sont qu'une façon de les appeler. Les noms de réglages (préfixe `sward.`, module « sward ») sont des **propositions** de l'étude : le design les fixera. Valeurs : points de départ à fixer par banc (profil `jeu`), non des mesures.

**Actions (commandes).**

| Action | Canal exigé | Remarque |
|---|---|---|
| Choisir un profil (par plateforme), en charger un, le surcharger | terminal, MCP, UTCP, éditeur | EX-41 ; le changement est annulable |
| Comparer deux profils (avant/après) et lire le coût de chacun | terminal, MCP, UTCP, éditeur | EX-49 |
| Peindre, effacer, lisser, remplir la densité d'une espèce ; poser ou retirer une boîte d'exclusion | terminal, MCP, UTCP, éditeur | EX-46 ; annulable par tuile |
| Ajouter, retirer, ordonner, régler une espèce ; charger une palette de biome | terminal, MCP, UTCP, éditeur | EX-45 |
| Régler le vent (direction, force, rafales, échelle), poser ou retirer une source locale, figer le vent | terminal, MCP, UTCP, éditeur | EX-37, EX-48 |
| Poser, déplacer et retirer un pousseur d'essai ; couper l'herbe d'une zone ; lancer la repousse | terminal, MCP, UTCP, éditeur | EX-53 |
| Forcer un chemin de dessin (automatique, indirect, maillage, graphes de travail, réduit) ; refus motivé si le matériel ne le porte pas | terminal, MCP, UTCP | EX-40 |
| Simuler un GPU plus modeste | terminal, MCP, UTCP, éditeur | EX-54 |
| Choisir une vue de diagnostic (niveaux, densité, brins écartés, nombre de brins, surdessin, couche d'ombre) ; déplacer la caméra virtuelle | terminal, MCP, UTCP, éditeur | EX-47 |
| Lire le coût par étage ; exporter la mesure en JSON | terminal, MCP, UTCP, éditeur | EX-50 ; le même export que les bancs |
| Rendre l'image de référence cinéma | terminal, MCP, UTCP, éditeur | EX-55 |
| Régler les lois de taille d'une espèce ; lire son histogramme et son brin type | terminal, MCP, UTCP, éditeur | EX-57, EX-58, EX-62 |
| Peindre ou effacer la hauteur (tonte, chemin, herbe écrasée) ; couper une zone ; rendre la hauteur d'origine | terminal, MCP, UTCP, éditeur | EX-59 ; annulable par tuile |
| Fixer la saison, l'âge ou l'état d'une espèce | terminal, MCP, UTCP, éditeur | EX-60 |
| Lancer la mire d'herbe et les bancs d'herbe | terminal, MCP, UTCP | un seul banc à la fois |

**États lisibles.** Profil actif et valeurs effectives (profil plus surcharges, avec l'origine de chaque valeur) ; chemin de dessin actif et raison d'un repli ; temps GPU de chaque étage et total d'herbe face au budget ; brins générés, gardés, dessinés, par niveau ; taux de rejet de chaque test (champ, distance, orientation, occlusion, amincissement) ; appels de dessin ; mémoire des listes ; pages d'ombre invalidées par image ; état du régulateur (agit ou non, densité courante) ; plafond de brins atteint ou non ; direction et force effectives du vent en un point ; état et relevé de la déformation d'un point ; module éteint, module choisi mais au repos (aucun étage lancé). Loi effective de taille d'une espèce, histogramme de hauteur et de largeur tirées, hauteur monde d'un brin au point visé, facteur de hauteur peint en ce point, état de saison ou d'âge, et le résultat de l'essai d'invariance de taille (EX-61).

**Réglages** (nom proposé, unité, défaut, bornes ; les cinq profils en donnent des valeurs de départ à fixer par banc).

| Réglage proposé | Unité | Défaut | Bornes | Effet |
|---|---|---|---|---|
| module d'herbe actif | bool | oui si le module est choisi | | éteint : aucun étage, coût nul (DEC-101) |
| profil | choix | `jeu` | les six profils | charge un jeu de valeurs |
| chemin de dessin | choix | automatique | automatique, indirect, maillage, graphes de travail, réduit | `auto` lit le matériel |
| densité au plus près | brins/m² | 80 | 1 à 5 000 | densité de départ |
| rayon de densité pleine | m | 12 | 1 à 100 | |
| portée des brins | m | 100 | 10 à 1 000 | au-delà, la couleur du sol |
| largeur du fondu vers le sol | m | 20 | 0 à 200 | |
| segments au plus près / au loin | entier | 5 / 1 | 1 à 16 | |
| force de touffe | ratio | 0,3 | 0 à 1 | |
| niveaux de détail | entier | 3 | 1 à 6 | niveaux emboîtés |
| bruit de bascule | ratio | 0,15 | 0 à 0,5 | stable par brin |
| plancher sous le pixel | bool | oui | | brin élargi et gardé avec une probabilité égale à sa largeur |
| largeur minimale à l'écran | px | 1,0 | 0,25 à 2 | |
| occlusion par la profondeur | bool | oui | | |
| écart d'orientation | ratio | 0,1 | 0 à 1 | écarte un brin vu par la tranche |
| marge de tri au bord de l'écran | ratio | 0,05 | 0 à 0,3 | |
| plafond de brins par image | entier | 300 000 | 10 000 à 100 000 000 | EX-42 |
| budget d'herbe | ms | 1,5 | 0 à 100 (0 : aucun) | EX-41, EX-43 |
| régulateur de budget | bool | non | | EX-43 |
| force de la transmission | ratio | 0,5 | 0 à 1 | contre-jour |
| ombre de transmission | bool | oui | | |
| assombrissement à la racine | ratio | 0,35 | 0 à 1 | réduit quand les ombres de contact existent |
| couleur du sol à la racine | ratio | 0,6 | 0 à 1 | |
| distance où la normale rejoint celle de la touffe | m | 30 | 5 à 200 | |
| mode de lumière indirecte | choix | sol | aucune, sol, rayons sur courbes | |
| ombre dynamique / ombre figée | m | 10 / 30 | 0 à la portée | couches d'ombre, EX-33 |
| quantification du vent dans l'ombre | choix | puissances de 2 | aucune, puissances de 2 | évite le vacillement |
| pages d'ombre invalidées par image | entier | 64 | 1 à 4 096 | étale l'invalidation |
| lire le vent de monde ; échelle locale | bool ; ratio | oui ; 1,0 | ; 0 à 4 | EX-37 |
| interaction active ; constante de relevé ; traces conservées | bool ; s ; bool | oui ; 1,5 ; non | ; 0,05 à 30 ; | relevé en secondes réelles (EX-34) |
| coupe active ; temps de repousse | bool ; s | oui ; 120 | ; 0 à 3 600 | |
| échantillons de flou de mouvement ; images accumulées | entier | 0 ; 1 | 0 à 64 ; 1 à 4 096 | cinéma |
| vue de diagnostic | choix | aucune | niveaux, densité, écartés, nombre de brins, surdessin, couche d'ombre | EX-47 |

Valeurs de départ des autres profils, à fixer par banc : densité au plus près 40 (`rapide`), 150 (`haut`), 400 (`cinéma temps réel`), 1 500 (`cinéma image par image`) ; portée 60, 150, 250, 400 m ; segments au plus près 3, 7, 9, 12 ; ombre dynamique 0, 15, 40 m et portée entière ; résolution de la déformation 0,30, 0,10, 0,05 et 0,02 m par texel. Source : `etude-herbe.md`, 5.1.

**Réglages de taille des brins, par espèce** (EX-57 à EX-61). Noms proposés ; défauts de départ pour une prairie, à fixer par banc ; ordres de grandeur réels **sourcés en partie** (voir EX-57). Les défauts d'une prairie (hauteur 0,25 à 0,6 m, largeur 4 à 9 mm) sont des **cibles d'aspect plausibles**, pas des mesures. Aucun n'est modifié par le profil (EX-61).

| Réglage proposé | Unité | Défaut | Bornes | Effet |
|---|---|---|---|---|
| hauteur minimale / maximale | m | 0,25 / 0,6 | 0,005 à 3 | tirage par brin dans cet intervalle |
| loi de tirage de hauteur | choix | normale tronquée | uniforme, triangulaire, normale tronquée, log-normale | forme de la distribution |
| largeur à la base, minimale / maximale | mm | 4 / 9 | 0,5 à 40 | largeur monde, jamais modifiée par la distance ; défaut aligné sur le plan web, à fixer par banc |
| effilement vers la pointe | ratio | 0 (pointe fine) | 0 à 1 | largeur de la pointe sur celle de la base |
| courbure | degrés | 25 | 0 à 90 | flexion de la pointe au repos |
| inclinaison de repos | degrés | 8 | 0 à 60 | écart à la verticale |
| torsion | degrés sur la hauteur | 15 | 0 à 180 | vrille du brin |
| raideur | ratio | 0,5 | 0 à 1 | résistance au vent et aux pas |
| part de hauteur commune dans la touffe | ratio | 0,6 | 0 à 1 | corrélation (EX-58 a) |
| variation lente de grande échelle | ratio ; m | 0,2 ; 40 | 0 à 1 ; 1 à 500 | amplitude et échelle du bruit stable |
| hauteur selon pente, altitude, humidité, couche | courbes | plates | | EX-58 c |
| hauteur réduite avec la densité | ratio | 0,5 | 0 à 1 | EX-58 d (0 : éteint) |
| facteur de hauteur peint | ratio | 1 | 0 à 2 | multiplie la hauteur ; vient de la carte peinte (EX-59) |
| hauteur après coupe ; repousse | m ; s | 0,05 ; 120 | 0,005 à 1 ; 0 à 3 600 | EX-59 |
| état de saison ou d'âge ; couleur sèche | ratio ; couleur | 0 (vert), éteint ; jaune paille | 0 à 1 | EX-60 |
| sécheresse, variation lente de sécheresse | ratio ; ratio, m | 0 ; 0,2, 30 | 0 à 1 ; 0 à 1, 1 à 500 | EX-60 |
