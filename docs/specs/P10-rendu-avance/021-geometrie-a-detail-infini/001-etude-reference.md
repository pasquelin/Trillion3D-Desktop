# Spec — Géométrie virtualisée (la géométrie virtualisée de l'app de référence)

| | |
|---|---|
| **Chantier** | P10 |
| **Statut** | BROUILLON |
| **Version de l'app de référence lue** | 5.8 |
| **Date** | 2026-11-16 |
| **Modules de l'app de référence parcourus** | constructeur et outils de la géométrie virtualisée (survol), Engine (partie de la géométrie virtualisée de l'app de référence : ressources, streaming, proxy de scène), RenderCore (aptitude de plateforme), Renderer (partie de la géométrie virtualisée de l'app de référence : culling, rastérisation, shading, ray tracing), shaders la géométrie virtualisée de l'app de référence, MetalRHI (exigences seulement) |
| **Design associé** | `docs/specs/P10-rendu-avance/021-geometrie-a-detail-infini/010-geometrie-a-detail-infini-sommaire-et-validation.md` |

## 1. Périmètre

Cette spec couvre la géométrie virtualisée de l'app de référence de bout en bout : la construction hors ligne d'une représentation hiérarchique de maillage (clusters, groupes, graphe de niveaux de détail, erreur, pages, encodage, maillage de repli), le choix du niveau de détail et le culling à l'exécution, la rastérisation vers un visibility buffer, le streaming des pages, et les interfaces vers le shading, les ombres virtuelles, le ray tracing et le rendu multi-vues.

Hors périmètre, couvert ailleurs : la scène GPU et le culling d'instances général (`renderer-scene-et-culling`) ; le shading des matériaux et l'éclairage (`renderer-shading-et-eclairage`) ; les ombres virtuelles (`ombres-virtuelles`) ; l'illumination globale et le ray tracing en général (`illumination-globale`). Ces systèmes ne sont décrits ici que par ce que la géométrie virtualisée de l'app de référence leur demande et leur offre.

Choix de lecture : les chemins expérimentaux par défaut désactivés (voxels, courbes, assemblages, translucidité, feuillage) sont décrits en surface, car ils étendent le format sans changer l'architecture. Le streaming de maillages grossiers est obsolète en 5.8 et n'est pas décrit. Les plateformes cibles sont Metal d'abord, puis D3D12 et Vulkan.

## 2. Rôle du système

1. Transformer un maillage source dense en une hiérarchie de clusters de triangles dont chaque niveau est une version simplifiée du précédent, avec une erreur géométrique mesurée et monotone.
2. Découper cette hiérarchie en pages de taille fixe, compressées sur disque, et produire pour chaque page les informations nécessaires à son installation partielle (dépendances, corrections).
3. Produire un maillage de repli classique, pour les machines sans prise en charge et pour le ray tracing.
4. À chaque frame et pour chaque vue, choisir sur le GPU, cluster par cluster, le niveau de détail dont l'erreur projetée est inférieure à un seuil en pixels, en écartant ce qui est hors champ, hors distance ou caché.
5. Rastériser les clusters retenus avec deux rastériseurs (matériel pour les grands triangles, logiciel en calcul pour les petits) dans un tampon de visibilité contenant, par pixel, la profondeur et l'identité du triangle.
6. Fournir au shading un masque de matériau par pixel pour que le shading soit exécuté par lots de pixels de même matériau.
7. Demander en retour au GPU les pages manquantes, les charger, les transcoder sur le GPU et les installer sans arrêter le rendu.
8. Fournir la profondeur de scène aux ombres virtuelles et aux autres vues secondaires, avec leurs propres seuils de détail.
9. Exposer au ray tracing une géométrie : le maillage de repli par défaut, ou la coupe courante du graphe de niveaux de détail sortie en tampons.
10. Rendre plusieurs vues dans une même passe de culling et de rastérisation.

## 3. Vocabulaire

| Terme public de l'app de référence | Notion neutre | Remarque |
|-----------------|---------------|----------|
| La géométrie virtualisée de l'app de référence | géométrie virtualisée | Hiérarchie de clusters + rastérisation pilotée par le GPU. |
| Cluster | paquet de triangles | Au plus 128 triangles et 256 sommets, de 124 à 128 triangles visés. Unité de culling et de rastérisation. |
| Groupe de clusters | ensemble simplifié ensemble | 8 à 32 clusters voisins simplifiés d'un bloc ; unité de la décision de niveau de détail. |
| Graphe de LOD (DAG) | graphe de niveaux de détail | Un cluster fin a pour parents les clusters du groupe simplifié qui le remplace. |
| Erreur de LOD | écart géométrique de simplification | Distance maximale (unités du maillage) entre un niveau et sa source. |
| Coupe | ensemble de clusters affichés | Ensemble qui recouvre une fois la surface, choisi par le seuil d'erreur. |
| Page | bloc de streaming | 32 Ko (page racine, résidente) ou 128 Ko (page de flux) une fois décompressée sur le GPU. |
| Page racine | page toujours résidente | Garantit qu'il y a toujours quelque chose à dessiner. |
| Visibility buffer | tampon de visibilité | 64 bits par pixel : profondeur et identifiant de triangle. |
| HZB | pyramide de profondeur | Sert au culling d'occlusion. |
| Mesh de repli (fallback mesh) | maillage classique de substitution | Utilisé hors de la géométrie virtualisée de l'app de référence et par défaut en ray tracing. |
| Assemblage (Assembly) | maillage composé de pièces instanciées | Fonction désactivée par défaut. |
| Voxel, courbes | géométrie alternative dans le même format | Fonctions désactivées par défaut. |

## 4. Flux de bout en bout

### 4.1 Flux principal : du maillage au pixel

**Construction (éditeur ou cuisson, hors ligne, parallèle sur les cœurs).**

1. Le maillage d'entrée arrive avec positions, normales, jusqu'à 4 jeux d'UV, couleurs et poids d'os optionnels, et un matériau par triangle. Il est rejeté (le composant retombe alors sur le maillage classique) s'il n'a aucun triangle, ou si un indice de matériau atteint ou dépasse 64 (la limite est de 64 matériaux par objet, indices de 0 à 63). La tessellation hors ligne (cartes de déplacement) précède le reste ; elle n'est faite que pour un maillage unique avec une réduction relative non nulle.
2. Les triangles sont reliés par leurs arêtes, par comparaison de **positions** et non d'indices : des sommets distincts de même position sont soudés pour l'adjacence. Une arête partagée par plus de deux triangles est liée dans un ordre trié, pour que le résultat soit identique d'une exécution à l'autre.
3. Un partitionneur de graphe (la bibliothèque METIS) découpe les triangles en clusters de 124 à 128 triangles, en tenant compte de l'adjacence et de la proximité spatiale, et en regroupant les triangles de même matériau. Les arêtes de bord d'un cluster sont marquées « externes ».
4. Boucle de niveaux : à chaque niveau, les clusters voisins sont regroupés par partition de graphe (8 à 32 par groupe, l'adjacence partagée pèse plus que la proximité). Chaque groupe est fusionné puis simplifié à environ la moitié de ses triangles avec une métrique quadrique, **les arêtes externes du groupe étant verrouillées** : deux groupes voisins simplifiés à des niveaux différents partagent donc toujours des sommets identiques sur leur frontière, ce qui évite fissures et trous. La simplification pondère normales, tangentes, couleurs et UV ; elle travaille à une échelle normalisée de la taille des triangles. La fusion est ensuite redécoupée en clusters parents ; si le découpage ne tient pas dans le nombre de parents prévu, la cible est abaissée par pas de deux triangles par cluster et tout est refait depuis les enfants. La boucle s'arrête quand il reste un seul cluster. Les parents sont triés par une clef déterministe.
5. Chaque groupe enregistre l'erreur de ses clusters parents ; l'erreur est rendue monotone : un parent n'a jamais une erreur inférieure à celle de ses enfants (le groupe prend le maximum de l'erreur des enfants et de l'erreur de simplification). Les parents d'un même groupe partagent la même sphère de bornes de LOD et la même erreur, car ils sont tous dépendants.
6. Les clusters sont ordonnés (par matériau, par réutilisation de sommets dans une fenêtre de 32 entrées, en bandes de triangles) puis les positions sont quantifiées sur une grille uniforme dont la finesse est choisie d'après la taille moyenne des clusters les plus fins (plancher automatique d'un seizième d'unité).
7. Les groupes sont répartis en pages, triés par niveau décroissant puis par ordre de Morton, pour qu'aucune dépendance entre pages ne soit cyclique. Les premières pages, jusqu'à une taille résidente cible, sont les pages racines. Une hiérarchie d'arbres à quatre branches (un arbre par niveau, puis un arbre d'arbres) est construite sur les groupes pour la traversée GPU.
8. Pour chaque page, la construction calcule les corrections (fixups) qui permettront de l'installer et de la désinstaller, et les dépendances vers les pages dont elle réutilise des sommets (codage relatif). Les pages sont écrites : les pages racines dans une zone toujours chargée, les autres dans une zone de streaming lue par plage d'octets.
9. Le maillage de repli est produit à partir de la hiérarchie : on prend une coupe, puis on la simplifie jusqu'à un nombre de triangles ou une erreur relative cible, avec au moins 64 triangles ; sans réduction, le maillage source est réutilisé tel quel.

**Exécution, à chaque frame (thread de rendu pour l'enregistrement, GPU pour le travail).**

1. Au début du rendu, le gestionnaire de streaming fait installer les nouvelles ressources (téléversement des pages racines et de la hiérarchie), lance une tâche asynchrone de mise à jour, et programme la copie du tampon de demandes de la frame précédente vers le CPU.
2. Le renderer construit les vues (une ou plusieurs) avec le seuil de pixels par arête, la distance, le HZB de la frame précédente, un drapeau d'occlusion.
3. Culling d'instances : chaque instance de la géométrie virtualisée de l'app de référence de la scène GPU est testée (visibilité, distance, frustum, occlusion HZB). Les instances survivantes écrivent leurs nœuds racines dans la file de candidats.
4. Traversée de la hiérarchie sur le GPU : pour chaque nœud candidat, on teste chaque enfant (bornes, distance, frustum, HZB) ; l'enfant est visité seulement si l'erreur de ses parents était trop grande pour la vue ; ses feuilles produisent des clusters candidats. En plateforme sans garantie de progression des threads (Metal), la traversée procède niveau par niveau avec des dispatches indirects, puis une passe distincte traite les clusters candidats.
5. Test des clusters : un cluster est dessiné si sa propre erreur projetée est assez petite, sauf s'il est « feuille de streaming » (plus fin chargé), auquel cas il est dessiné même trop grossier. Le cluster est ensuite classé : petite taille à l'écran (arête maximale projetée inférieure à environ 32 pixels) vers le rastériseur logiciel, sinon vers le matériel ; les clusters qui coupent le plan proche vont au matériel.
6. Occlusion en deux passes : les clusters et nœuds occultés par le HZB de la frame précédente ne sont pas dessinés dans la passe principale mais mémorisés ; après la passe principale, un nouveau HZB est construit à partir de ce qui vient d'être rastérisé, et la post-passe reteste ce qui avait été écarté puis dessine ce qui devient visible.
7. Rastérisation : un groupe de threads par cluster pour le logiciel (un thread par triangle), un tirage indirect (un instance par cluster) ou un dispatch de mesh shader pour le matériel. Chaque pixel couvert écrit par atomique de maximum sur 64 bits : profondeur en poids fort, identifiant en poids faible (indice de cluster visible et indice de triangle dans le cluster). Les clusters sont rangés dans des bacs par pipeline de raster pour que les matériaux programmables aient leurs propres passes.
8. Export : un passage lit le tampon de visibilité et écrit la profondeur de scène, le masque de shading (bac de matériau par pixel), la vitesse, le stencil et les compositions (profondeur personnalisée).
9. Shading : les pixels sont classés par bac de matériau ; un dispatch de calcul par bac évalue le matériau sur le sous-ensemble de pixels, reconstitue les attributs depuis les données de cluster, et écrit le G-buffer.
10. En parallèle, côté CPU, la tâche de streaming trie les demandes lues avec retard (en général une ou plusieurs frames), choisit les pages à charger, lance les lectures asynchrones ; les pages arrivées sont installées (corrections de hiérarchie, téléversement), puis transcodées sur le GPU en calcul asynchrone.

### 4.2 Second flux : rien ne change, et chemins dégradés

- **Scène immobile** : la caméra et les objets sont immobiles, mais la traversée de hiérarchie, le test des clusters, la rastérisation et l'export sont refaits intégralement à chaque frame. Aucun cache de résultat de culling n'existe pour la vue principale. Seules les ombres virtuelles ont un cache de pages. Voir `NAN-F4`.
- **Streaming au repos** : quand plus aucune demande n'arrive, le tampon de retour reste lu à chaque frame (copie GPU vers CPU et nettoyage). Le coût est faible mais jamais nul.
- **Page absente** : le cluster feuille chargé le plus fin est dessiné, même avec une erreur trop grande ; l'image est grossière jusqu'à l'arrivée des pages, jamais trouée. Si même les pages racines manquent, la ressource n'est pas rendue.
- **Échec de construction** : le composant est rendu par le maillage de repli ; l'avertissement ne figure que dans le journal de construction.
- **Plateforme non éligible** : tout le contenu de la géométrie virtualisée de l'app de référence est rendu par le maillage de repli, sans changer la scène.
- **Débordement de tampons de travail** : la traversée tronque silencieusement ; un message n'est émis qu'en build non finale. Voir `NAN-F6`.

### 4.3 Maillages animés, ray tracing par coupe diffusée, tessellation (lus le 2026-12-05)

**Maillages à squelette.** Le constructeur écrit, par cluster, une liste d'os qui l'influencent (seize au plus), et, par nœud de la hiérarchie, la liste des os dont dépendent ses descendants (seize au plus ; la liste est mutualisée entre nœuds). Au rendu, la rastérisation lit les influences par sommet (poids et indices d'os, par cluster), et mélange linéairement les matrices d'os de l'image courante et de l'image précédente (la seconde ne sert qu'au vecteur de vitesse). Le **culling** tient compte de l'animation : la boîte d'un nœud est recalculée comme l'union des boîtes transformées par chacun de ses os, et celle d'un cluster par ses propres influences ; sans liste d'os pour un nœud, une borne plus lâche est utilisée. Une passe de calcul par vue décide quelles instances animées sont à mettre à jour : une instance dont l'étendue à l'écran tombe sous un **seuil d'écran minimal d'animation** (réglable par primitive, avec une valeur par défaut globale) n'est plus mise à jour pour cette vue ; ce que la personne voit alors (pose gelée ou pose de repos) n'a pas été établi `[à vérifier]`. Ce qui n'est pas pris en charge : les **cibles de déformation de forme** (morph targets). Le chemin de mise à jour reçoit leurs poids mais ne les emploie pas, et le tampon de morph de l'objet est explicitement nul ; aucun shader de la géométrie virtualisée ne les lit. Un personnage dont le visage ou les muscles passent par des formes ne les montre donc pas en géométrie virtualisée, à moins de passer par le chemin de maillage classique.

**Ray tracing par coupe diffusée.** Quand le mode de ray tracing n'est pas le repli, une passe GPU choisit, pour chaque instance de la scène de ray tracing, une coupe de la hiérarchie (même règle d'erreur que le rendu, avec un biais de niveau de détail de zéro pour ce qui est à l'écran et d'un cran de moins de détail hors écran, et une erreur minimale de coupe de 0 à l'écran, 4 hors écran), diffuse les triangles de cette coupe vers des tampons (jusqu'à environ seize millions de sommets et soixante-quatre millions d'indices), puis construit la structure d'accélération par géométrie. Les décisions de LOD peuvent être partagées par une « instance de référence » par ressource (par défaut) plutôt que par instance, ce qui borne le nombre de structures distinctes ; un **cache de structures d'accélération** de 64 Mo (par défaut) réutilise une structure quand l'erreur relative de la coupe demandée reste dans une tolérance (0,5 par défaut). Un budget par image limite le nombre de triangles construits (huit millions par défaut), avec un tampon intermédiaire de 1 Go et un tampon de travail arrondi par multiples de 64 Mo ; les pages installées ou retirées par le streaming invalident les structures qui en dépendaient. Une limite de 2 Go par ressource, imposée par Direct3D 12, se retrouve dans le code. Le mode « structures de clusters » (si le GPU les offre) évite la reconstruction complète en construisant des structures par cluster, avec un tampon de taille réglable par blocs. Par défaut, la coupe diffusée ne pilote pas le streaming (les pages demandées par le rendu servent). Aucune de ces capacités n'est déclarée par le backend Metal (voir section 15 de `illumination-globale`).

**Tessellation et déplacement.** Quand la tessellation est active, les triangles d'un cluster dont le matériau déplace la surface sont **découpés en patches** par une file de travail (jusqu'à six niveaux de découpe, une table de découpe de quatorze subdivisions, cinq patches par groupe de rastérisation) en micro-polygones d'environ deux pixels (réglable). Le facteur de découpe de chaque arête est sa longueur à l'écran divisée par le taux de découpe ; au-delà d'une distance où le déplacement maximal vaut la taille de fondu fixée par matériau, le facteur est réduit à un quart (valeur fixe dans le code). Les patches sont **culled par des cônes de directions de déplacement** (occlusion de patches), avec une seconde passe pour ceux que la pyramide de profondeur avait occultés. Le coût dépend du nombre de patches produits par image, plafonné par les tampons de travail (2 Mi patches par défaut, silencieusement tronqué : NAN-F6).

## 5. Entrées, sorties, interfaces

| Sens | Quoi | Avec qui | Fréquence | Remarque |
|------|------|----------|-----------|----------|
| entrée | maillage source (sommets, index, matériau par triangle, UV, couleurs, poids d'os) | import / éditeur | à la construction | 64 matériaux au plus par maillage (indices de 0 à 63) ; un matériau par triangle. |
| entrée | réglages de construction (précisions, résidence minimale, réduction de maillage, repli, forme, rayons, déplacement) | éditeur, propriétés d'asset | à la construction | Changer un réglage invalide la ressource dérivée. |
| sortie | ressource dérivée : pages racines, pages de flux, hiérarchie, états de pages, dépendances, bornes | disque / cache de données dérivées | à la construction | La construction vise un contenu identique pour des entrées identiques sur une même machine ; ce n'est pas établi par un test (voir INV-7). [à vérifier] |
| sortie | maillage de repli et maillage de repli pour le ray tracing | rendu classique, ray tracing | à la construction | Réduit ou non selon les réglages. |
| entrée | liste de vues empaquetées (matrices, rectangle, seuils de pixels, drapeaux, catégorie de priorité, HZB précédent) | renderer principal, ombres virtuelles, captures, hit proxy | par frame | Jusqu'à 4096 vues par passe. |
| entrée | instances visibles et leurs données (scène GPU) | scène GPU, culling d'instances | par frame | Jusqu'à 16 millions d'instances adressables. |
| sortie | visibility buffer 64 bits, profondeur, masque de shading, vitesse, stencil | shading, post-process | par frame et par vue | Sert aussi d'entrée au HZB. |
| sortie | liste des clusters visibles et leurs bacs | shading | par frame | Identifiant visible = cluster visible, triangle. |
| sortie | profondeur de scène de la géométrie virtualisée de l'app de référence | ombres virtuelles et ombres classiques | par vue d'ombre | Émission convertie en profondeur de carte. |
| sortie | tampon de demandes de pages (ressource, plage de pages, priorité) | streaming | par frame | Lu par le CPU avec retard. |
| entrée | octets de pages (E/S) | disque, cache de données dérivées en éditeur | selon demandes | Lecture de pages de 128 Ko décompressées ; la taille disque est plus petite. |
| sortie | géométrie pour le ray tracing | construction d'accélération | selon le mode | Repli par défaut ; sinon coupe diffusée en tampons ; ou structures de clusters si le GPU les offre. |
| entrée | matériaux et leurs drapeaux (déplacement du sommet, profondeur de pixel, masque, deux faces, translucidité) | système de matériaux | à la création du proxy | Détermine les bacs de raster et de shading. |

Ce que les autres systèmes attendent de la géométrie virtualisée de l'app de référence : un tampon de visibilité complet en fin de rastérisation avant le shading ; un identifiant de pixel qui permette de retrouver le triangle, ses attributs et son matériau ; des profondeurs valides pour les ombres ; une garantie de n'avoir jamais de trou visible lorsque des pages manquent.

## 6. Modèle d'exécution

- **Construction** : parallèle sur tous les cœurs (adjacence, partition, simplification par groupe, encodage par page), annulable. Le parallélisme est suivi de tris de fin qui imposent un ordre, pour viser le déterminisme du résultat (voir INV-7, non établi). [à vérifier]
- **Thread de jeu** : crée le proxy et vérifie, sur la liste des matériaux du composant, si la géométrie virtualisée de l'app de référence est autorisé ; un seul matériau non pris en charge (mode de fusion, modèle d'ombrage, usage non déclaré) renvoie **tout le composant** au maillage de repli.
- **Thread de rendu** : enregistre les passes ; installe les nouvelles ressources ; programme la copie de retour ; lance la tâche de streaming. Toutes les passes de culling et de raster sont des passes de calcul ou de dessin décrites dans le graphe de rendu (voir `render-graph`).
- **Tâche de streaming (asynchrone)** : lit le tampon de retour de l'une des frames précédentes, fusionne avec les requêtes explicites et les préchargements, trie par priorité (tas), cherche des pages libres par LRU, lance les E/S, installe les pages arrivées, applique les corrections sur la hiérarchie et les clusters par mises à jour de dispersion ordonnées. Les installations et désinstallations sont **sérielles** côté CPU par choix de simplicité.
- **GPU** : travail de culling et de raster en calcul synchrone ou asynchrone ; le transcodage de pages est lancé en calcul asynchrone. Sur plateforme à garantie de progression, une variante persistante fusionne traversée de nœuds et culling de clusters.
- **Ordre dans une frame** : instances, hiérarchie et clusters (passe principale), raster, HZB, instances/hiérarchie/clusters (post-passe), raster, export, shading. L'ordre entre vues d'une même passe n'est pas garanti.
- **Parallélisme dans la rastérisation** : le logiciel et le matériel peuvent se chevaucher sur des files différentes ; trois politiques existent (matériel seulement, matériel puis logiciel, chevauchement).
- **Synchronisations** : le retour du GPU est asynchrone et en retard par construction ; aucune attente bloquante dans le flux nominal. Pendant une mise à jour de streaming active, le rendu doit attendre sa fin (un point de contrôle de sûreté).

## 7. Mémoire

- **Pages et pool** : tout le streaming vit dans un grand tampon unique de pages. Le pool de pages de flux est de 512 Mo par défaut ; les pages racines partagent le même tampon physique (allocation initiale de 2048 pages de 32 Ko, extensible). La taille maximale du tampon vient du matériel (2 Go, 4 Go sur un fabricant). Le pool de flux doit rester strictement plus petit que ce maximum sous peine d'erreur fatale. Le streaming peut aussi employer, de façon optionnelle, des ressources GPU réservées (adresse virtuelle réservée, mémoire physique attachée par blocs de 16 Mo) : elles ne sont utilisées que si la RHI les prend en charge et si le réglage correspondant est activé (expérimental, lu au démarrage seulement). Ce réglage vaut « désactivé » dans le code, mais la configuration livrée pour Windows le met à « activé » ; il n'y a aucune surcharge dans les configurations livrées pour Mac ni pour Linux : le défaut effectif est donc « activé » sur Windows (si le pilote le prend en charge) et « désactivé » ailleurs ; le backend Metal lu ne déclare pas cette capacité et n'en contient aucune trace, donc sur Metal le tampon de pages est toujours une allocation ordinaire, quel que soit le réglage (constat de lecture, pas d'essai) ; la pagination des pages racines se comporte alors autrement (allocation initiale ignorable, croissance dynamique).
- **Hiérarchie** : toutes les hiérarchies de toutes les ressources chargées sont dans un autre tampon GPU alloué par segments ; elles ne sont jamais évincées tant que la ressource existe.
- **Pages racines** : résidentes tant que la ressource existe ; si leur allocation dépasse la capacité du tampon, **le moteur s'arrête** (erreur fatale).
- **Taille de cluster** : un cluster a un en-tête de 128 octets environ empaqueté et des flux : index (en bandes), positions quantifiées, attributs, plages de matériaux, informations de décodage, tables de lots de réutilisation de sommets. Les positions ont jusqu'à 21 bits par composante ; normales jusqu'à 15 bits (8 par défaut) ; tangentes jusqu'à 12 bits (7 par défaut) ; UV en flottants de 14 bits de mantisse.
- **Mémoire de travail par frame** : des tampons de taille fixe : 2 Mi nœuds, 16 Mi clusters candidats, 4 Mi clusters visibles, 2 Mi patches de tessellation candidats et visibles, 256 Ki pièces d'assemblage. Ils sont alloués par le graphe de rendu pour la durée de la passe ; les tampons persistants du mode threads persistants le restent.
- **Retour GPU** : tampon de demandes de 64 Ki éléments par défaut, jusqu'à 1 Mi, ajusté dynamiquement avec 25 % de marge, réduit lentement après 30 frames sous le seuil ; plusieurs exemplaires en file pour absorber le retard.
- **Allocations CPU** : les chunks de corrections sont réalloués à chaque installation de page ; la file d'attente de pages en cours est préallouée ; un tampon d'organisation circulaire sert de zone d'attente pour les lectures disque.
- **Indirections** : un identifiant de cluster visible mène à la page, puis à l'en-tête, puis aux flux ; la hiérarchie se parcourt par pointeurs d'enfant dans le tampon ; le shading recalcule les attributs depuis les flux au pixel.

## 8. Invariants

- **INV-1** : l'erreur de LOD d'un parent est supérieure ou égale à celle de ses enfants ; la sphère de bornes de LOD d'un parent contient celle de ses enfants.
- **INV-2** : les arêtes externes d'un groupe ne sont pas modifiées par la simplification, donc deux niveaux voisins se raccordent sans fissure.
- **INV-3** : une coupe valide (clusters dessinés) recouvre la surface exactement une fois : un cluster n'est dessiné que si son erreur est acceptable ET que celle de son parent ne l'est pas.
- **INV-4** : un cluster contient au plus 128 triangles, 256 sommets, 64 matériaux ; un groupe contient au plus 511 clusters (le constructeur en produit au plus 32) ; une page contient au plus 256 clusters en page de flux, 64 en page racine.
- **INV-5** : l'ordre des pages garantit qu'une page ne dépend que de pages de niveaux plus grossiers ou égaux ; il n'y a pas de dépendance cyclique.
- **INV-6** : une page dont le codage est relatif ne peut être installée que si les pages dont elle dépend sont résidentes.
- **INV-7** : la construction vise le déterminisme sur une même machine. Ce qui est établi par lecture : plusieurs étapes parallèles (arêtes d'adjacence, voisinages de clusters, clusters parents générés) sont suivies d'un tri qui impose l'ordre, ce qui vise à l'assurer ; un relevé de sommes de contrôle des étapes existe pour tester le déterminisme, mais il est désactivé à la compilation. Ce qui n'est pas établi : aucun test lu ne vérifie « mêmes octets », et rien ne garantit un résultat identique d'une plateforme ou d'un processeur à l'autre (arithmétique flottante, nombre de cœurs). [à vérifier]
- **INV-8** : une ressource a toujours au moins une page racine résidente tant qu'elle existe.
- **INV-9** : l'identifiant de pixel du tampon de visibilité encode un cluster visible et un triangle de 0 à 127 ; la valeur d'identifiant tout à un signifie « aucun triangle ».
- **INV-10** : la profondeur est écrite avec le test par maximum sur la valeur inversée (plus proche = plus grand), donc l'ordre des écritures n'a pas d'importance.

## 9. Cas limites et pièges

- **CL-1 — Plus de 64 matériaux (indice de matériau supérieur à 63).** l'app de référence refuse de construire et le maillage reste classique. Piège : le message n'est qu'un avertissement de journal.
- **CL-2 — Un seul matériau incompatible.** Mode de fusion translucide, domaine autre que surface, modèle d'ombrage « eau mono-couche », usage de la géométrie virtualisée de l'app de référence non déclaré : tout le composant sort de la géométrie virtualisée de l'app de référence. Les matériaux masqués sont autorisés par défaut mais peuvent être interdits par monde. Le rendu devient très différent (coût, ombres, ray tracing).
- **CL-3 — Maillage non fermé ou à arêtes non manifestes.** Les arêtes à plus de deux triangles sont liées en ordre trié ; elles restent verrouillées comme les bords du maillage. Le maillage tient mais la simplification est contrainte : les surfaces très trouées ou en lamelles ne réduisent pas.
- **CL-4 — Adjacence par position.** L'adjacence se calcule sur les positions : des sommets de même position mais d'attributs différents (coutures d'UV, normales dures) restent des sommets distincts, mais leurs arêtes comptent comme internes. Ces coutures sont des discontinuités d'attributs que la simplification doit respecter ; un triangle dont l'UV est en miroir force une discontinuité.
- **CL-5 — UV non interpolables.** Si les UV portent des indices ou des données non interpolables, l'option d'interpolation d'UV doit être coupée ; l'erreur d'UV n'est alors plus prise en compte dans le choix de LOD.
- **CL-6 — Déformation après coup.** Les maillages déformés par déplacement du sommet dans le matériau, par spline ou par squelette doivent empêcher la simplification de trop réduire les arêtes (réglage de longueur d'arête maximale), sinon les déformations révèlent des triangles aplatis. Par défaut le réglage est à zéro.
- **CL-7 — Erreur codée sur 16 bits flottants.** L'erreur du parent, le rayon de sphère de parent et les bornes d'erreur de hiérarchie sont stockés en flottants à demi-précision, avec arrondi vers le bas pour les bornes : la décision de LOD est donc grossière aux très grandes et très petites échelles. Les unités du maillage doivent rester dans une plage raisonnable ; une coordonnée est de plus bornée à 10^12.
- **CL-8 — Positions hors plage.** Les positions quantifiées ont au plus 21 bits par composante ; si un cluster est trop grand pour la précision demandée, la précision est abaissée par pas de deux jusqu'à ce que cela tienne. Un maillage immense avec une précision demandée trop fine perd de la précision au lieu d'échouer.
- **CL-9 — Pages racines trop nombreuses.** Chaque ressource chargée occupe ses pages racines en permanence ; ajouter assez de ressources épuise le tampon et provoque une erreur fatale, pas un refus gracieux. Le réglage de résidence minimale cible l'augmente.
- **CL-10 — Pool de flux saturé.** Quand la demande dépasse environ 85 % du pool pendant deux frames, un facteur de qualité baisse de 3 % par frame (plancher 0,3) et agrandit le seuil de pixels, donc l'image devient plus grossière ; le facteur remonte de 1 % par frame après 30 frames sous 70 %. Piège : la qualité varie avec la charge, sans signal pour l'utilisateur.
- **CL-11 — Retard de retour GPU.** Le CPU décide sur des demandes vieilles de plusieurs frames ; une caméra qui tourne vite sur un maillage non résident voit longtemps des clusters grossiers (jamais de trous grâce aux pages racines).
- **CL-12 — Page écrite deux fois dans une même mise à jour.** Une page GPU peut être réaffectée plusieurs fois dans la même frame ; seule la dernière écriture est téléversée, les corrections intermédiaires sont ignorées pour éviter une course.
- **CL-13 — Ressource invalide.** Après trois échecs de lecture ou de cache, ou si le chunk de corrections est incohérent, la ressource est marquée invalide : elle cesse de charger des pages et reste grossière.
- **CL-14 — Débordement silencieux.** Le dépassement du nombre de nœuds, de clusters candidats ou visibles tronque le travail ; le résultat est un trou ou un manque de détail visible, signalé seulement en journal et à l'écran hors build final.
- **CL-15 — Nombreuses vues.** Au-delà de 4096 vues par passe, les identifiants de vue ne tiennent plus ; un avertissement est émis.
- **CL-16 — Vue orthographique.** L'échelle projetée d'arête y est constante : le niveau de détail ne dépend plus de la distance mais seulement du seuil et de la taille de la vue ; les cartes d'ombre orthographiques utilisent un multiplicateur de LOD à part.
- **CL-17 — Caméra dans le volume.** Un nœud dont la sphère contient l'origine de la caméra a une projection d'arête dégénérée : la formule borne l'angle ; les triangles qui coupent le plan proche sont forcés vers le rastériseur matériel.
- **CL-18 — Rastériseur logiciel et grands triangles.** La boîte englobante d'un triangle logiciel est plafonnée à 64 pixels ; les triangles plus grands doivent aller au matériel. Le classement repose sur l'arête maximale du cluster, pas sur le triangle.

## 10. Coûts observés

Constats de lecture, pas mesures.

| Coût | Nature | Quand | Passe à l'échelle avec |
|------|--------|-------|------------------------|
| Construction du graphe de LOD | travail CPU parallèle, mémoire de pointe élevée | à l'import, à chaque changement de réglage | nombre de triangles source ; partition de graphe et simplification par groupe |
| Culling d'instances | GPU, un thread par instance | chaque frame, chaque vue | nombre d'instances de la scène (linéaire si pas de structure spatiale), nombre de vues |
| Traversée de hiérarchie | GPU, niveau par niveau (Metal) | chaque frame | nombre de nœuds visités ; profondeur de l'arbre (une passe indirecte par niveau) |
| Test des clusters et HZB | GPU, lectures de texture par cluster | chaque frame, deux passes | nombre de clusters candidats |
| Rastérisation logicielle | GPU calcul, atomiques 64 bits en espace mémoire | chaque frame | nombre de triangles minuscules ; contention sur pixels très recouverts |
| Rastérisation matérielle | GPU, tirage indirect, un cluster par instance, 384 sommets traités par cluster | chaque frame | nombre de grands triangles ; absence de réutilisation de sommets sans mesh shader |
| Export de profondeur et de masque | GPU, plein écran | chaque frame, chaque vue | résolution |
| Shading par bac de matériau | GPU calcul, une passe par bac | chaque frame | nombre de matériaux distincts, surface des tuiles occupées |
| Retour GPU vers CPU | copie GPU, attente de fin de copie sans blocage | chaque frame | taille du tampon de demandes |
| Mise à jour de streaming | thread de tâche : tas de demandes, LRU, corrections | chaque frame avec demandes | nombre de demandes, de pages installées par frame (128 au plus) |
| E/S de pages | lecture asynchrone, copie dans la zone d'attente | par page demandée | débit disque ; taille des pages |
| Transcodage GPU | calcul asynchrone, un dispatch par lot de pages | par installation | nombre de clusters installés |
| Corrections de hiérarchie | CPU sériel puis dispersion GPU | par installation | nombre de pages installées et de nœuds touchés |
| Pipelines de raster | compilation de shaders | au chargement de matériaux | produit des dimensions (voir `NAN-F5`) |
| Ray tracing par repli | construction d'accélération du maillage de repli | au chargement | triangles du repli |
| Ray tracing par coupe diffusée | calcul de coupe, diffusion, construction d'accélération | chaque mise à jour de LOD | nombre de clusters de la coupe ; budget de triangles par frame |

## 11. Défauts identifiés

| Id | Défaut | Mécanisme en cause | Conséquence | Réf. D1–D16 | Gravité |
|----|--------|--------------------|-------------|:---:|:---:|
| `NAN-F1` | Pages racines non évictables et épuisement fatal | Chaque ressource garde toutes ses pages racines dans le même tampon que le pool de flux ; l'allocation d'une page hors capacité est une erreur fatale ; le pool de flux ne peut pas égaler le maximum du tampon | Un monde ou un niveau trop riche en ressources distinctes arrête le moteur au lieu de dégrader ; la mémoire minimale croît avec le nombre d'assets chargés, pas avec ce qui est visible | D13 | haute |
| `NAN-F2` | Décision de streaming sur retour GPU avec plusieurs frames de retard | Le tampon de demandes est copié vers le CPU avec une latence de frames ; la tâche décide ensuite ; E/S puis transcodage ajoutent encore du retard | Sur caméra rapide, le détail arrive tard ; aucune anticipation basée sur le mouvement de caméra n'est faite par défaut (le préchargement par ressource est explicite) | D3 | moyenne |
| `NAN-F3` | Mises à jour du streaming sérielles, avec allocations par page | Installations et désinstallations s'exécutent en série sur le CPU ; un chunk de corrections est réalloué pour chaque page installée ; les corrections de hiérarchie sont calculées en CPU puis dispersées | Plafond de 128 installations par frame ; coût CPU croissant avec la dispersion des pages ; allocations répétées dans une tâche chaude | D4, D13 | moyenne |
| `NAN-F4` | Aucun travail évité quand rien ne change | La traversée de hiérarchie, le test des clusters et la rastérisation sont refaits intégralement pour la vue principale à chaque frame, même caméra et scène immobiles ; le culling d'instances parcourt toutes les instances sans structure d'accélération, sauf si le culling hiérarchique de scène est actif | Le coût GPU d'une scène statique est égal à celui d'une scène animée ; les éditeurs en pause consomment | D16, D7 | haute |
| `NAN-F5` | Explosion des permutations de pipelines de raster | Chaque pipeline croise : fixed-function ou programmable (sommet, pixel), deux faces, déplacement, spline, skinning, voxel, courbe, translucide, distance de WPO, repli de déplacement, plus chemin (vertex, mesh, primitive shader), profondeur seule, ombres virtuelles, matériau, visualisation ; chaque combinaison est un shader et un PSO | Temps de compilation et saccades au premier usage ; le moteur a besoin d'un précache de PSO spécifique | D6 | haute |
| `NAN-F6` | Tampons de travail de taille fixe, débordement silencieux | Nœuds, clusters candidats, clusters visibles, patches : capacités fixes par défaut (2 Mi, 16 Mi, 4 Mi, 2 Mi) ; au dépassement la traversée tronque | Trous ou détail manquant visibles sans erreur franche ; dimensionnement à régler à la main | hors liste | haute |
| `NAN-F7` | Retombée tout-ou-rien au niveau du composant | Un seul matériau non pris en charge renvoie tout le composant au maillage de repli, dont la qualité et le coût diffèrent grandement | Une rupture brutale de rendu, de coût et d'ombres sur un changement de matériau | hors liste | moyenne |
| `NAN-F8` | Qualité dépendante de la charge du pool sans signal | Le facteur de qualité multiplie le seuil de pixels quand le pool dépasse 85 % ; il agit aussi sur les ombres et le ray tracing | L'image se dégrade par paliers imprévisibles ; difficile de reproduire un bug visuel | D15 | basse |
| `NAN-F9` | Variantes matériel dispersées par plateforme | Chemin persistant, mesh shader, primitive shader, vertex shader, travail sur graphe de travail : chaque variante possède ses permutations et son code ; Metal désactive d'office le chemin persistant | Surface de test très large ; certains chemins ne sont exercés que sur certaines plateformes | D6 | moyenne |
| `NAN-F10` | Erreur de LOD en demi-précision | Bornes d'erreur et d'erreur de parent stockées sur 16 bits | Décision de LOD imprécise aux échelles extrêmes ; dépend du système d'unités du maillage | hors liste | basse |
| `NAN-F11` | Construction coûteuse en mémoire de pointe | Le maillage d'entrée, la représentation de clusters et les sorties coexistent ; l'entrée n'est libérée qu'avant la réduction si le repli est réduit ; plusieurs maillages en parallèle multiplient la pointe | Constructions parallèles de très gros maillages saturent la mémoire de l'éditeur | D13 | moyenne |
| `NAN-F12` | Les cibles de déformation de forme sont ignorées | le chemin de mise à jour des objets à squelette reçoit les poids de morph et ne les applique pas ; le tampon de morph est nul ; aucun shader ne les lit | un personnage à visage animé par formes perd ses formes en géométrie virtualisée sans avertissement lu | hors liste | haute |
| `NAN-F13` | Ray tracing par coupe diffusée : reconstruction d'une structure d'accélération à chaque changement de coupe | une page installée ou retirée invalide les structures associées ; budget par image en triangles (8 millions) mais pas en temps ; tampon intermédiaire de 1 Go | pics de GPU et de mémoire à l'arrivée de géométrie ; recette de réglage par scène | D16, D4 | moyenne |
| `NAN-F14` | Tessellation : tampons de patches de taille fixe, taux de découpe unique | 2 Mi patches par défaut, tronqués sans signal ; le même taux (2 pixels) vaut pour tous les matériaux ; le quart de facteur au loin est une constante du code | trous ou manque de relief à forte densité de patches ; le relief lointain ne se règle pas matériau par matériau | D4 | moyenne |

## 12. Comportements discutables à ne pas reproduire

- **Pages racines non évictables, avec arrêt fatal à l'épuisement** : contrainte d'architecture (garantir qu'il y a toujours un niveau grossier pour éviter les trous) mal gérée ; un moteur neuf peut garantir le même invariant avec une dégradation contrôlée.
- **Réglages par variables de console sans validation croisée** : la tessellation exige à la fois le raster programmable et le raster en calcul ; certaines combinaisons échouent à l'exécution plutôt qu'à la configuration.
- **Surcharge du multiplicateur de LOD par plusieurs sources** (suréchantillonnage temporel, facteur de qualité de streaming, résolution dynamique, ombres, ray tracing) combinées multiplicativement sans point unique de décision : difficile à raisonner.
- **Couplage de l'activation de la géométrie virtualisée de l'app de référence aux matériaux du composant** : l'éligibilité se décide sur la liste de matériaux, donc un changement de matériau déclenche une recréation de proxy.
- **Maillage de repli par composant, par défaut sans réduction** : le repli est une copie du maillage source ; sa mémoire n'est évitée que par un réglage explicite.
- **Fonctions étiquetées expérimentales dans le même format** (voxels, courbes, assemblages, translucidité) dont le défaut est désactivé : le format de cluster, la hiérarchie et le shading portent les champs de ces fonctions même quand elles sont désactivées.

## 13. Ce que l'app de référence fait bien : la barre à dépasser

- **Rendu piloté par le GPU de bout en bout** : instances, hiérarchie, clusters et rastérisation se décident sans retour CPU ; le CPU ne fait que le streaming asynchrone.
- **Erreur de simplification mesurée, monotone, imposée à la construction**, avec arêtes externes verrouillées : le critère de choix de LOD à l'exécution est une simple comparaison en pixels, sans fissure ni pop-in qui dépende des voisins.
- **Un seul seuil de qualité en pixels par arête**, compréhensible et réglable.
- **Visibility buffer** : le coût de shading est proportionnel aux pixels visibles, indépendant du nombre de triangles.
- **Double rastériseur** : logiciel pour les petits triangles (évite le goulot du rastériseur matériel), matériel pour les grands.
- **Occlusion à deux passes avec HZB** : bonne occlusion sans prédiction de la visibilité ; le retest en post-passe corrige les erreurs de prédiction.
- **Pages racines toujours résidentes** : jamais de trou.
- **Streaming par pages à granularité fixe, avec priorités par erreur projetée**, dépendances explicites, LRU et corrections incrémentales.
- **Transcodage GPU des pages** : le format disque est compact, le GPU décompresse dans le format de rendu.
- **Déterminisme de la construction** et clé de version de la ressource dérivée, ce qui permet un cache partagé.
- **Chemin de repli maillage classique** pour les plateformes non compatibles et pour le ray tracing.
- **Outils de visualisation et statistiques** (modes de débogage des clusters, groupes, pages, vues de surcharge, statistiques de culling) : indispensables pour comprendre les décisions.
- **Multi-vues dans une passe** : plusieurs vues dans une seule traversée, avec un identifiant de vue dans chaque candidat.

## 14. Exigences et questions pour le design

### Exigences

- **EX-1** : la construction doit produire, pour un maillage donné, une hiérarchie de clusters à erreur monotone, dont les groupes voisins se raccordent sans fissure ; elle doit être annulable et son déterminisme sur une même machine doit être testable (Q-15).
- **EX-2** : les limites par cluster, par groupe, par page, par matériau et par vue doivent être explicites et documentées ; tout dépassement à la construction doit retourner un refus clair de la géométrie virtualisée de l'app de référence avec la raison, et jamais une corruption ou un arrêt.
- **EX-3** : l'éligibilité de la géométrie virtualisée de l'app de référence d'un maillage et de ses matériaux doit être interrogeable par commande avec la liste des causes de refus par matériau.
- **EX-4** : le choix de LOD doit se faire sur le GPU, par cluster, selon l'erreur projetée comparée à un seuil en pixels réglable, et doit pouvoir être compensé pour le suréchantillonnage temporel et la résolution dynamique.
- **EX-5** : le rendu doit supporter l'occlusion en deux passes à partir d'une pyramide de profondeur et le culling d'instances par vue, avec un visibility buffer contenant profondeur et identité de triangle.
- **EX-6** : le moteur doit supporter les deux rastériseurs (petits triangles en calcul, grands triangles par le matériel) et la possibilité de forcer un seul pour le diagnostic.
- **EX-7** : sur Apple Silicon (Metal), la géométrie virtualisée doit fonctionner sans mesh shaders et sans garantie de progression entre groupes de threads : aucune étape ne doit dépendre d'une attente d'un groupe sur un autre. La manière de structurer la traversée de hiérarchie relève du design (Q-4). Les conditions de plateforme observées dans l'app de référence sont décrites en section 15.
- **EX-8** : le streaming doit être piloté par les demandes du GPU avec priorité par erreur, E/S asynchrones, budget mémoire borné, éviction LRU, et ne jamais laisser de trou si les pages racines sont résidentes.
- **EX-9** : l'épuisement du budget mémoire (pages racines, pool de flux, tampons de travail) doit se traduire par une dégradation contrôlée et un signal observable, pas par un arrêt ni par une troncature silencieuse.
- **EX-10** : à scène et caméra inchangées, le coût GPU et CPU doit être sensiblement plus bas qu'à scène animée.
- **EX-11** : le nombre de pipelines de raster compilés doit être borné et précompilé à l'avance, sans compilation pendant le jeu.
- **EX-12** : les matériaux programmables (déplacement du sommet, profondeur de pixel, masque, déplacement) doivent passer par des passes de raster séparées, sans coût pour les matériaux fixes.
- **EX-13** : la géométrie doit fournir au ray tracing un maillage de repli, et, à terme, la coupe courante du graphe de LOD.
- **EX-14** : les ombres virtuelles doivent pouvoir demander leurs propres vues avec leurs propres seuils de LOD, et recevoir de la profondeur.
- **EX-15** : toute action de construction, de diagnostic et de réglage doit être pilotable (section 16).
- **EX-16** : les maillages à squelette doivent passer par la géométrie virtualisée avec les formes de déformation (morph), ou le moteur dit par un signal visible ce qui retombe sur le chemin classique ; la mise à jour d'une instance animée s'arrête au-delà d'un seuil d'écran réglable (NAN-F12).
- **EX-17** : les bornes de culling d'un nœud animé doivent se recalculer à partir des os dont il dépend, avec un plafond du nombre d'os par nœud documenté et testé.
- **EX-18** : le ray tracing d'une géométrie virtualisée doit offrir une coupe dont l'erreur est bornée en pixels vus, sans reconstruire à chaque image ; le budget de construction se donne en temps GPU autant qu'en triangles (NAN-F13).
- **EX-19** : le taux de découpe de la tessellation, la distance de fondu et le facteur de réduction au loin sont des réglages (par vue et par matériau), et le dépassement de capacité des patches se signale (NAN-F14).

### Questions pour le design

- **Q-1** : quelle taille de cluster, de groupe et de page convient au matériel cible (surtout Apple Silicon, mémoire unifiée, taille d'onde 32) ? Faut-il garder 128 triangles et les mêmes constantes ?
- **Q-2** : comment garantir « jamais de trou » sans pages racines non évictables ? Quelle dégradation contrôlée adopter à l'épuisement ?
- **Q-3** : quelle unité d'erreur et quelle précision (demi-précision ou plus) ? Quelle échelle d'unités de maillage imposer ?
- **Q-4** : comment structurer la traversée de hiérarchie sur Metal (niveaux indirects ou autre) pour limiter la latence des dispatches successifs ?
- **Q-5** : quel format de visibility buffer sur Metal, et quel repli pour les GPU sans atomique 64 bits sur image ? Les conditions d'activation observées dans l'app de référence sont décrites en section 15.
- **Q-6** : comment éviter le travail inutile à scène immobile (cache de coupe, cache de visibilité, invalidation par changement) ?
- **Q-7** : quelle architecture de streaming : demandes issues du GPU avec retard, prédiction CPU, ou les deux ? Quelle latence maximale de bout en bout accepter ?
- **Q-8** : faut-il un format disque compressé avec transcodage GPU, ou des pages directement prêtes pour le GPU (décompression par le système de stockage) ? Impact sur Metal.
- **Q-9** : comment réduire le nombre de pipelines de raster (ubershader, spécialisation tardive) tout en gardant un rastériseur logiciel performant ?
- **Q-10** : quels matériaux autoriser en raster programmable, et comment signaler au créateur le coût de chaque cas (masque, déplacement du sommet, profondeur de pixel) ?
- **Q-11** : quel maillage de repli par défaut (réduit, source, absent) et quel contrat avec le ray tracing sur Metal ?
- **Q-12** : comment répartir le budget entre vue principale, ombres, captures : une seule traversée multi-vues ou plusieurs ?
- **Q-13** : quelle politique pour les maillages déformables (squelette, déplacement du sommet) : bornes de nœud recalculées ou rapport d'agrandissement fixe ?
- **Q-14** : quelle stratégie de construction pour borner la mémoire de pointe sur de gros maillages ?
- **Q-15** : comment tester le déterminisme de construction et la monotonie de l'erreur automatiquement ?
- **Q-16** : faut-il appliquer les formes de déformation avant la hiérarchie de clusters (reconstruire les bornes), après (déformer à la lecture des sommets, comme les os) ou garder un chemin classique pour les maillages à formes ? Que coûte chaque choix en mémoire de pages et en temps de culling ?
- **Q-17** : une coupe diffusée par instance ou par ressource ? Quelle tolérance d'erreur pour réutiliser une structure d'accélération, et que se passe-t-il quand la caméra recule d'une page à l'autre ?

## 15. Limites de cette spec

Ce qui a été lu : constantes et définitions partagées ; l'intégralité de la chaîne de construction hors ligne (interface, DAG, clusters, simplification, regroupement, pages, hiérarchie, fixups, encodage de géométrie, matériaux, bandes, lots de réutilisation) ; les ressources et le gestionnaire de streaming, y compris retour GPU, installation, corrections, LRU, E/S ; la chaîne de rendu : création de vues, passe de culling, traversée, test de clusters, HZB, rastériseurs, écriture de pixel, export de profondeur, shading par bacs ; l'éligibilité des matériaux ; les exigences de plateforme, dont Metal ; les modes de ray tracing.

Comblé le 2026-12-05 (voir 4.3) : le skinning des clusters et des nœuds, l'absence d'application des formes de déformation, le ray tracing par coupe diffusée (réglages et flux), la tessellation (découpe, taux, culling de patches). Reste incertain ou non lu en détail :
- Le **détail interne du cache de structures d'accélération** et de la construction par clusters (lus par leurs réglages et par leurs commentaires). `[à vérifier]`
- Les **assemblages** (jusqu'à une pièce par nœud avec influences d'os propres) et les **voxels animés** : lus en structure seulement. `[à vérifier]`
- Le **format binaire exact des flux disque** et le transcodage GPU : seul le résumé produit par l'encodeur et les grandes lignes du shader de transcodage ont été lus. `[à vérifier]`
- Les **assemblages, voxels, courbes, translucidité** : désactivés par défaut et à statut expérimental ; leurs formats sont connus par les constantes mais pas leurs algorithmes. `[à vérifier]`
- Les **tables de matériaux par primitive** et la **composition de profondeur sur plateformes avec compression de tuiles** : lues seulement partiellement. Sur Metal, la voie par compression de tuiles est absente. `[à vérifier]`
- **Ressources réservées sur Metal** : absence constatée par le défaut du backend (aucune déclaration, aucune trace), non par un essai ; le brief P10 range les textures éparses parmi les capacités Metal à confirmer, et la documentation Apple n'a pas été consultée. [à vérifier]
- **Condition de plateforme sur Mac** (lue ; elle motive EX-7 et Q-5) : la géométrie virtualisée n'est déclarée que pour le niveau de shader le plus récent de Metal ; ce niveau est retenu à l'initialisation seulement si macOS est en version 15.0 ou plus ET si le GPU appartient à la famille Apple de la génération du M2 (huitième famille) ou plus récente ; les atomiques 64 bits, la taille de groupe de threads persistante et les lumières ponctuelles sont posés dans ce même bloc. Le niveau précédent de Metal déclare explicitement la géométrie virtualisée et les atomiques 64 bits d'image comme absents. Sur iOS la famille exigée est plus récente ; non étudié.
- Le **comportement de Metal en pratique** (taille d'onde fixe à 32, absence de mesh shaders par la fiche de plateforme, désactivation des threads persistants) est déduit de la configuration de la plateforme ; aucune mesure.
- La **spec des ombres virtuelles** décrit la consommation de la profondeur ; la logique d'invalidation de cache n'est pas ici.

Dépendances : `rhi` (atomiques 64 bits, tampons indirects), `render-graph` (passes, tampons transitoires), `shaders-et-pipelines` (permutations, précache de PSO), `renderer-scene-et-culling` (scène GPU, instances), `ombres-virtuelles`, `illumination-globale`, `texturing-virtuel`.

## 16. Actions et états pilotables

| Action ou état | Nature | Canal dans l'app de référence | Pilotable sans interface graphique ? | Remarque |
|----------------|--------|---------------|:---:|----------|
| Activer la géométrie virtualisée de l'app de référence sur un maillage et régler ses paramètres (précisions, résidence minimale, réduction, repli, déplacement) | réglage | éditeur (propriétés d'asset), script éditeur, code | partiel | Les propriétés sont accessibles aux scripts éditeur ; pas de commande dédiée en ligne de commande. |
| Reconstruire les données de la géométrie virtualisée de l'app de référence d'un asset | action | éditeur, commandlet de cuisson | partiel | Cuisson en ligne de commande, pas de commande « reconstruire ce maillage » isolée. |
| Interroger l'éligibilité de la géométrie virtualisée de l'app de référence d'un composant et la raison d'un refus | lecture | éditeur (audit de matériaux), journal | partiel | Message de journal et indication dans l'éditeur ; pas d'API structurée. |
| Activer / désactiver globalement la géométrie virtualisée de l'app de référence, le raster en calcul, le raster programmable, la tessellation | réglage | console, configuration | oui | Plusieurs réglages recréent l'état de rendu de tous les composants. |
| Régler le seuil de pixels par arête, le seuil de passage au rastériseur matériel, le débit de dicing | réglage | console | oui | Effet immédiat. |
| Régler les budgets de temps du raster principal et des ombres et la mise à l'échelle de qualité associée | réglage | console | oui | Dépend de la résolution dynamique. |
| Activer/désactiver chaque type de culling (HZB, frustum, distance, plan global, LOD minimal, nœuds skinnés, distance de WPO) pour test | réglage | console | oui | Utile pour isoler une cause ; coût. |
| Activer l'occlusion à deux passes et amorcer le HZB | réglage | console | oui | |
| Régler la taille du pool de flux, des pages racines initiales, de la croissance, des pages en attente, des installations par frame, de la bande passante simulée | réglage | console | oui | Quelques-uns sont lus au démarrage seulement. |
| Réinitialiser le pool de streaming | action | commande console | oui | |
| Précharger une ressource, demander des pages explicitement | action | code (API du gestionnaire de streaming) | non | Pas d'accès console ou distant. |
| Lire les statistiques de streaming (pages résidentes, demandes, installations, taille d'E/S, facteur de qualité) | lecture | console (groupe de statistiques), traces, CSV | oui | |
| Lire les statistiques de raster et de culling (instances, nœuds, clusters, triangles SW/HW) | lecture | console de statistiques, filtres par passe | oui | Passe par une commande de statistiques dédiée. |
| Modes de visualisation (triangles, clusters, groupes, pages, instances, surcharge, bacs de raster, de shading, profondeur, matériau, tessellation, déplacement, voxels, skinning…) | lecture | console, menus de la fenêtre de vue | partiel | Console accessible, rendu à l'écran seulement ; pas de sortie machine structurée. |
| Capturer la profondeur, le masque de matériau ou le tampon de visibilité | lecture | outils de capture GPU, modes de visualisation | non | Aucune commande de capture structurée. |
| Choisir le mode de ray tracing de la géométrie virtualisée de l'app de référence (repli, diffusion, structures de clusters) et ses budgets | réglage | console | oui | Le changement de mode recrée l'état des composants. |
| Régler le seuil d'écran minimal d'animation, le taux de découpe, la distance de fondu de la tessellation, le biais de LOD et la tolérance de cache de structures d'accélération du ray tracing | réglage | console, réglage de ressource | oui | plusieurs recréent l'état de rendu |
| Choisir le rendu des proxys quand la géométrie virtualisée de l'app de référence n'est pas pris en charge | réglage | console | oui | |
| Activer le rendu de la géométrie virtualisée de l'app de référence dans la profondeur personnalisée ou le feuillage, les maillages à splines, skinnés, les voxels, les courbes, la translucidité | réglage | console, configuration de projet | oui | Beaucoup de ces réglages sont en lecture seule après le démarrage. |
| Régler les capacités de tampons de travail (nœuds, clusters candidats, clusters visibles, patches) | réglage | console | oui | Dimensionnement manuel ; aucune adaptation automatique. |
| Recevoir un événement de débordement de tampons de travail ou d'échec d'E/S | événement | journal, message à l'écran | partiel | Pas d'événement structuré. |
| Émettre des avertissements de performances de matériaux (programmable avec masque ou profondeur de pixel) | réglage | console | oui | |
| Activer le mode « tout dessiner via le repli » pour comparer | réglage | éditeur (bouton de maillage statique), console (mode de rendu de proxys) | partiel | |
| Bascule de la compensation de LOD pour le suréchantillonnage temporel | réglage | console | oui | |

Trous à ne pas reproduire : le préchargement explicite et la lecture des demandes de pages n'existent que dans le code ; les modes de visualisation n'ont aucune sortie structurée ; l'éligibilité n'a pas de requête machine ; la reconstruction d'un seul asset n'a pas de commande.
