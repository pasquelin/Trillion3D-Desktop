# Techniques de pointe à appliquer — partie 1/7
Index : [00-sommaire.md](00-sommaire.md)

## Toujours vérifier sur internet (DEC-313)

Règle du mainteneur du 2026-12-11 : **on vérifie toujours sur internet qu'on emploie la meilleure technique connue**, pour faire plus performant et optimiser. Elle s'applique à chaque design, à chaque précision qui choisit une méthode, et à chaque lot qui écrit un algorithme ou une structure de données :

- avant d'écrire, l'agent cherche sur le web l'état de l'art du sujet (publications, conférences, moteurs et bibliothèques récents, notes des fabricants de cartes et de puces), en priorité les deux dernières années ;
- il écrit ce qu'il a cherché, ses sources (liens) et pourquoi la technique retenue est la meilleure, ou ce qui la bat et pourquoi on ne la prend pas encore ;
- une technique plus performante trouvée en route se prend : elle ne part pas dans une note (DEC-080, DEC-130) ;
- la relecture de conformité vérifie que cette recherche est faite et que les sources disent ce qu'on leur prête ;
- un écart entre ce fichier et l'état de l'art trouvé se corrige ici, par l'agent qui conduit.

## Niveaux

| Niveau | Sens |
|--------|------|
| **MUST** | dans la première version du système |
| **SHOULD** | avant la fin du chantier |
| **NICE** | après P10, si les mesures le justifient |

## Statut sur la machine de mesure

La machine de mesure du moment est un Mac Apple Silicon ; ce n'est pas une référence, seulement l'endroit où l'on mesure (DEC-148, `08-machine-de-reference.md`). Chaque
technique porte donc un statut :

| Statut | Sens |
|--------|------|
| **M** | mesurable ici |
| **A** | adaptée : l'intention s'applique, le mécanisme Apple diffère ; l'équivalent est défini dans le design |
| **S** | propre à une autre plateforme : écrite, compilée et validée en CI, bloquée et visible sans le matériel, mesurée dès qu'une machine la porte |

Une technique **S** reste due au niveau fixé par le brief pour sa plateforme. Elle est
écrite, compilée et validée en CI ; sans le matériel elle est bloquée et visible, avec sa
raison ; sa mesure attend une machine qui la porte (DEC-142, DEC-148 (5), qui remplace
DEC-047). `[à vérifier]` signale un point de
plateforme que le design du chantier doit confirmer, documentation à jour à l'appui.

## CPU et mémoire

| Id | Niveau | Technique | Chantier | Statut |
|----|:---:|-----------|:---:|:---:|
| T-CPU-1 | MUST | Données en SoA dans l'ECS, alignement sur les lignes de cache, pas de faux partage entre threads (padding 64/128 octets) | P1 | M — ligne de cache de 128 octets sur cette machine |
| T-CPU-2 | MUST | SIMD sur les boucles chaudes (transformations, culling CPU, animation) via `core::arch` / `wide`, avec repli scalaire | P1, P3 | M (NEON) ; AVX2 : S |
| T-CPU-3 | MUST | Allocateur global mimalloc, arènas par frame (bumpalo), pools par type (amendé, DEC-153, DEC-154) : mimalloc à la dernière 3.x publiée ; l'allocateur se choisit par cible dans `install_engine_allocator!`, réglable ; sur téléphone et tablette, le jeu livré prend l'allocateur du système dès P1 (protections matérielles de la mémoire) ; un banc sur appareil publiera l'écart de vitesse sans changer le défaut sans nouvelle décision | P1 | M |
| T-CPU-4 | MUST | Ordonnanceur conscient de la topologie : cœurs performance / efficacité, affinité des threads critiques, un worker par cœur physique (amendé, DEC-154) : classes de qualité de service posées puis relues, jamais en silence ; domaines de cache et de mémoire et lecture des CPU Sets : voir T-CPU-17 à T-CPU-20 | P1 | M pour la topologie (8 P + 4 E) ; A pour l'affinité : macOS n'expose pas d'épinglage strict sur Apple Silicon, l'orientation passe par les classes de qualité de service `[à vérifier en P1]` |
| T-CPU-5 | MUST | Files sans verrou pour les échanges entre threads, pas de mutex sur le chemin d'une frame | P1 | M |
| T-CPU-6 | MUST | Simulation à pas fixe découplée du rendu, avec interpolation des transformations | P1 | M |
| T-CPU-7 | SHOULD | Grandes pages mémoire pour les gros tas d'assets et de l'ECS (amendé, DEC-154) : réglage éteint par défaut ; testé en CI avec des pages de 4, 16 et 64 Kio (T-CPU-16) | P1, P4 | S probable : pages de 16 Kio sur Apple Silicon, pas de grandes pages exposées `[à vérifier en P1]` |
| T-CPU-8 | SHOULD | Changements d'état ECS différés (command buffers) appliqués en lot, jamais de changement d'archétype au milieu d'un système | P1 | M |

## Build release

| Id | Niveau | Technique | Chantier | Statut |
|----|:---:|-----------|:---:|:---:|
| T-BUILD-1 | MUST | Profil release : `lto = "fat"`, `codegen-units = 1`, `panic = "abort"`, `opt-level = 3` (amendé, DEC-204) : `panic = "abort"` vaut pour les outils et les bancs de P0 ; le code de jeu livré est compilé avec la récupération de panique active (`unwind`), attrapée à la frontière de chaque système (T-JEU-8), tant que le surcoût reste dans le bruit au banc `prep-panne-systeme` | P0, P7 | M pour P0 ; S pour le code de jeu |
| T-BUILD-2 | MUST | Builds par niveau de CPU (x86-64-v3 pour AVX2, apple-m1+ sur Mac), sélection au lancement (amendé, DEC-154) : le niveau x86-64-v3 est livré à côté du niveau de base et choisi au lancement (T-ECS-7) | P0 | M pour Apple ; S pour x86-64-v3 |
| T-BUILD-3 | SHOULD | PGO à partir des scènes de banc, puis BOLT sur Linux | P3+ | M pour PGO ; S pour BOLT |

## Couche GPU

| Id | Niveau | Technique | Chantier | Statut |
|----|:---:|-----------|:---:|:---:|
| T-GPU-1 | MUST | Bindless complet : descriptor buffers / descriptor indexing (Vulkan), descriptor heaps (D3D12), argument buffers niveau 2 (Metal 3) (amendé, DEC-158) : un seul modèle de liaison (tas de descripteurs, indices, petites données poussées, résidence) ; en tête, le tas de descripteurs de Vulkan et les tables d'arguments de Metal 4 avec ensembles de résidence ; tampon de descripteurs et indexation en repli | P2 | M pour Metal ; S pour Vulkan et D3D12 |
| T-GPU-2 | MUST | Vulkan 1.3+ (dynamic rendering, synchronization2, timeline semaphores, buffer device address) ; D3D12 enhanced barriers ; Metal 3 (amendé, DEC-158) : plancher D3D12 avec modèle de shader 6.6 et barrières renforcées ; Vulkan 1.3 avec chaîne de repli ; Metal 4 en voie principale avec un chemin Metal 3 écrit ; DEC-049 est tranchée par cette ligne | P2 | M pour Metal ; S pour le reste. La machine annonce Metal 4 : à évaluer (DEC-049) |
| T-GPU-3 | MUST | Plusieurs files GPU : graphique, async compute, copie, avec synchronisation par timelines (amendé, DEC-158) : un compteur monotone par file (sémaphore à compteur, fence, événement partagé de Metal 4), trois traductions ; l'asynchrone est une politique mesurée par paire de passes, jamais présumée (B-GPU-3) | P2 | A : Metal n'a pas de familles de files ; plusieurs files de commandes et événements partagés `[à vérifier en P2]` |
| T-GPU-4 | MUST | Un seul device GPU partagé par la scène et l'UI, pas de second contexte (amendé, DEC-158) : un device par GPU, un seul par défaut ; la scène et l'UI partagent le device principal ; voir T-GPU-15 pour le second GPU | P2, P3b, P8 | M |
| T-GPU-5 | MUST | Cache de pipelines sur disque, préchauffé au chargement (amendé, DEC-158) : inventaire de pipelines à nous exporté vers la base de pipelines de Windows, l'archive de Metal 4 et le cache de Vulkan (T-GPU-13) | P2 | M — forme du cache Metal `[à vérifier en P2]` |
| T-GPU-6 | SHOULD | Lectures GPU→CPU toujours asynchrones, jamais d'attente bloquante | P2 | M |
| T-GPU-7 | SHOULD | Intégration RenderDoc, PIX, NVIDIA Aftermath (amendé, DEC-158) : intégré au débogage en trois étages et aux rapports de plantage locaux de T-GPU-16 | P2 | S ; A : outils Apple équivalents (débogueur Metal de Xcode, Instruments) |

## Rendu

| Id | Niveau | Technique | Chantier | Statut |
|----|:---:|-----------|:---:|:---:|
| T-RND-1 | MUST | Pipeline GPU-driven : culling GPU en deux passes (frustum + occlusion via HZB), multi-draw indirect, compaction GPU (amendé, DEC-162) : scène GPU persistante à identifiant stable et deltas à l'instance, une description de vue commune à toutes les vues d'une image, aucune lecture en retard (latence d'occlusion d'une image au plus) ; B1 | P3 | M — forme des draws indirects sur Metal `[à vérifier en P3]` |
| T-RND-2 | MUST | Géométrie en meshlets (meshoptimizer), mesh shaders + task/amplification shaders quand disponibles, repli compute + indirect sinon (amendé, DEC-158) : les mesh shaders sont un chemin mesuré contre le calcul indirect (B-GPU-6), jamais supposé gagnant | P3 | M — mesh shaders Metal `[à vérifier en P3]` |
| T-RND-3 | MUST | Visibility buffer + matériaux appliqués en passe différée (shading par tuiles ou bins de matériaux) (amendé, DEC-162) : visibility buffer de 64 bits classé par matière, plan B en deux écritures de 32 bits, chemin en mémoire de tuile sur GPU à tuiles, classe de complexité par tuile (B2, B3) | P3 | M |
| T-RND-4 | MUST | Éclairage clusterisé (milliers de lumières) (amendé, DEC-149, DEC-162, DEC-167, DEC-202) : une grille de lumières unique (opaque, translucide, décalques, brouillard, particules et lumières d'effets), un arbre de lumières au-delà d'un seuil, un tirage par pixel sans aucun réservoir conservé (B-lum) | P3 | M |
| T-RND-5 | MUST | Upscaling temporel maison + intégration DLSS, FSR, XeSS, MetalFX via leurs SDK (amendé, DEC-163, DEC-146) : agrandisseur à nous en deux étages (T-RND-41, T-RND-42) et un contrat unique ; DLSS, FSR, XeSS et MetalFX en modules éteints par défaut, choisis à la mesure | P3 | M pour l'upscaler maison et MetalFX ; S pour DLSS et XeSS ; FSR : portage Metal à évaluer en P3 |
| T-RND-6 | SHOULD | Géométrie virtualisée : hiérarchie de clusters avec LOD continu, rastérisation logicielle des micro-triangles en compute (atomics 64 bits) | P10 | M — atomics 64 bits en shader sur Metal : la lecture de l'app de référence les situe à partir de la génération de GPU du M2, donc présents sur cette machine et absents du M1. Dans l'app de référence, la porte est le niveau de shader le plus récent de Metal, qui exige à la fois cette génération de GPU et macOS 15 (`docs/specs/P10-rendu-avance/021-geometrie-a-detail-infini/`) ; à confirmer en P10 |
| T-RND-7 | SHOULD | Ombres virtuelles avec mise en cache des pages inchangées (amendé, DEC-160, DEC-162) : le seuil de matériel n'est plus celui du moteur de référence mais l'atomique 32 bits sur image (T-RND-32) ; pages pour le soleil et un nombre borné de lumières, le reste par atlas puis tirage (T-RND-30, T-RND-33) | P10 | M |
| T-RND-8 | SHOULD | Texturing virtuel / ressources éparses pour le streaming de textures (amendé, DEC-167) : deux chemins dès P4, éparse matérielle et table logicielle (T-IO-9) | P4, P10 | M — textures éparses Metal `[à vérifier en P10]` |
| T-RND-9 | SHOULD | Illumination globale et réflexions temps réel : ray queries matérielles avec un arbre de lumières, des caches de lumière en espace monde à nous et notre débruitage, sans la famille ReSTIR brevetée (DEC-149) ; chemin principal là où le matériel accélère les rayons, repli logiciel ailleurs (DEC-141, DEC-148) (amendé, DEC-149, DEC-167) : aucun tampon de réservoirs, ni pour la lumière directe ni pour les ombres ; arbre de lumières, un tirage par pixel et notre filtre (T-NON-1, T-NON-2) | P10 | A : sur la machine de mesure du moment (M2 Max), l'API de ray tracing Metal existe sans unité dédiée `[à vérifier en P10]` ; le repli logiciel y est le chemin mesuré, les autres chemins sont écrits (DEC-142) |
| T-RND-10 | SHOULD | Variable rate shading | P3, P3c, P10 | A : Metal propose un mécanisme différent `[à vérifier]` |
| T-RND-11 | SHOULD | Génération de frames (DLSS FG, FSR FG) en option, désactivée par défaut en compétitif (amendé, DEC-155, DEC-163, DEC-167) : option comptée à part, jamais le moyen de tenir C-10 ; exige le mode basse latence actif ; d'abord les produits des fabricants en modules éteints ; la génération à nous attend les bancs et la lecture des brevets ; en P2, point d'accroche après la tonalité et module éteint à vecteurs « vers l'arrière » et confiance continue (T-NON-4, T-LAT-15) | P3+ | S ; équivalent MetalFX `[à vérifier]` |
| T-RND-12 | SHOULD | Animation et skinning en compute sur GPU | P6b | M |
| T-RND-13 | NICE | Work graphs (D3D12 et extension Vulkan équivalente) (amendé, DEC-158) : module optionnel D3D12, niveau indirect d'abord ; jamais le cœur du moteur (T-NON-8) | après P10 | S |
| T-RND-14 | NICE | Compression neuronale de textures et matériaux neuronaux (amendé, DEC-167) : le codec neuronal est réservé dans le conteneur (T-IO-6) ; brevets lus d'abord ; le chemin « à la charge » (transcodage en BC ou ASTC) s'écrit avant le chemin « à l'échantillon », qui reste bloqué jusqu'au banc `prep-neuronal-charge` ; passage de NICE à SHOULD si les bancs le justifient | après P10 | à évaluer |

## Latence et régularité des frames

| Id | Niveau | Technique | Chantier | Statut |
|----|:---:|-----------|:---:|:---:|
| T-LAT-1 | MUST | Présentation Mailbox (ou Immediate + limiteur), jamais Fifo non piloté par défaut ; flip model DXGI sous Windows ; CAMetalLayer configuré pour faible latence sous macOS (amendé, DEC-158) : par défaut un FIFO piloté à l'heure d'affichage quand l'heure est lisible, MAILBOX en repli visible, IMMEDIATE avec limiteur seulement si le mode est choisi ; jamais un FIFO non piloté par défaut ; le mode se choisit par capacité (T-LAT-9) | P2 | M pour CAMetalLayer ; S pour le reste |
| T-LAT-2 | MUST | 2 frames en vol maximum, réglable (amendé, DEC-158) : au plus 2 images en vol, réglable ; 1 ou 2 choisi à chaud d'après les temps CPU et GPU mesurés (T-LAT-9) | P2 | M |
| T-LAT-3 | MUST | Entrées brutes, lues le plus tard possible ; late latching de la caméra (amendé, DEC-158) : entrée sur fil dédié (T-LAT-10) ; late latching de la caméra par un petit tampon que la carte lit à l'exécution ; reprojection de rotation en option mesurée (T-LAT-14) | P2 | M |
| T-LAT-4 | MUST | Limiteur de FPS précis (attente active fine + timer haute résolution), pacing régulier (amendé, DEC-158) : attente en deux temps (sommeil jusqu'à une marge calculée sur la gigue mesurée, puis attente active courte), aucune valeur magique ; test de précision à 60, 120, 240 et 480 Hz (B5) | P2 | M |
| T-LAT-5 | MUST | NVIDIA Reflex et AMD Anti-Lag 2 intégrés (amendé, DEC-156, DEC-154) : par le pilote, jamais liés au moteur (extensions du pilote en Vulkan, bibliothèque livrée avec le pilote en D3D12, chargée au lancement, après lecture des licences) ; modules au choix, crochets seuls en P1 ; tous derrière l'interface unique de T-LAT-13 | P2 | S : aucun équivalent Apple ; la latence est mesurée ici par les marqueurs du moteur |
| T-LAT-6 | MUST | Aucune compilation, allocation système ou I/O bloquante pendant une frame | P1, P2 | M |
| T-LAT-7 | SHOULD | Thread audio dédié à faible latence, buffers courts | P6b | M |

## I/O et assets

| Id | Niveau | Technique | Chantier | Statut |
|----|:---:|-----------|:---:|:---:|
| T-IO-1 | MUST | io_uring (Linux), DirectStorage avec décompression GPU GDeflate (Windows), Metal IO (macOS) (amendé, DEC-167) : derrière l'interface de lecture unique de T-IO-8, avec repli sur fil et `pread` | P4 | M pour Metal IO ; S pour io_uring et DirectStorage |
| T-IO-2 | MUST | Formats runtime lisibles sans désérialisation (rkyv), assets cookés adressés par leur contenu, streaming par priorité de distance et de visibilité (amendé, DEC-167) : conteneur à blocs de 64 Kio, cuisson hermétique, identité indépendante du chemin : T-IO-3 à T-IO-6 | P4 | M |

## Réseau

| Id | Niveau | Technique | Chantier | Statut |
|----|:---:|-----------|:---:|:---:|
| T-NET-1 | SHOULD | Transport QUIC (quinn) ou UDP maison, compression delta des états, réplication par intérêt, prédiction client et réconciliation ; rollback en option | P9 | M en local |

## Pilotage

Ajout du mainteneur (règle n°3, `09-tout-pilotable.md`).

| Id | Niveau | Technique | Chantier | Statut |
|----|:---:|-----------|:---:|:---:|
| T-PIL-1 | MUST | Registre de commandes unique dont dérivent le terminal, le serveur MCP et le manuel UTCP | P1 | M |
| T-PIL-2 | MUST | Mode sans fenêtre pour le moteur et l'éditeur | P1, P2, P3b, P8 | M |
| T-PIL-3 | MUST | Test de parité des trois surfaces en CI | P1 | M |

## Réglages

Ajout du mainteneur (règle n°4, `10-tout-reglable.md`).

| Id | Niveau | Technique | Chantier | Statut |
|----|:---:|-----------|:---:|:---:|
| T-REG-1 | MUST | Registre de réglages unique : chaque valeur déclarée une fois, avec défaut, bornes et portée ; lue sans coût dans les systèmes | P1 | M |
| T-REG-2 | MUST | Niveaux de rendu : jeux nommés de valeurs de réglages, choix selon l'appareil, adaptation en cours de jeu | P3 | M |
| T-REG-3 | MUST | Test de couverture des réglages en CI | P1 | M |

## Techniques ajoutées en application de DEC-070

Décision du 2026-11-16 : la liste du brief est un plancher, pas un plafond. Le mainteneur
a demandé toutes les techniques les plus récentes ; le choix de ces six-là et leur niveau
sont une proposition d'agent, que chaque design confirme ou écarte. Elles servent les
critères C-10 (plus d'images par seconde que l'app de référence) et C-11 (une image plus belle).
Chacune est **évaluée par la mesure** (« Mesurer avant la porte », plus bas) et adoptée
si elle gagne sur la machine de mesure. Une technique qui ne gagne pas est écartée,
mesure à l'appui, dans la table « État de l'art » du design : ce n'est pas un écart. Les
points de plateforme marqués `[à vérifier]` se confirment dans la documentation Apple à
jour.

| Id | Niveau | Technique | Chantier | Statut |
|----|:---:|-----------|:---:|:---:|
| T-GPU-8 | MUST pour les GPU à tuiles ; SHOULD ailleurs | Exploiter l'architecture à tuiles des GPU Apple : cibles de rendu sans mémoire, lecture du contenu de la tuile, shaders de tuile, passes fusionnées pour éviter les allers-retours avec la mémoire (amendé, DEC-158) : la fusion de passes devient MUST là où la capacité « à tuiles » est lue ; le choix reste une capacité lue (T-GPU-10) | P2, P3 | M `[à vérifier en P2]` — d'après la lecture, le backend Mac de l'app de référence ne se déclare pas « GPU à tuiles » et n'en tire pas parti (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/`, `docs/specs/P3-rendu-3d-editeur-et-personnages/012-graphe-de-rendu/`) : c'est un terrain où faire mieux |
| T-RND-15 | SHOULD ; MUST pour la compensation de multi-diffusion | Matériaux physiquement fondés qui conservent l'énergie, avec couches (vernis, tissu, diffusion sous la surface) décrites dans le graphe de matière (amendé, DEC-162) : OpenPBR à l'import, modèle interne plus large à nous, compensation de la multi-diffusion, test « four blanc » (T-RND-21) | P3, P3c | M |
| T-RND-16 | SHOULD | Sortie à grande plage dynamique et à large gamut de bout en bout, jusqu'à l'écran de la machine de mesure (amendé, DEC-158) : blanc de papier donné par un écran de calibration, valeur du système sinon, réglable ; profils de sortie lus à chaud (T-LAT-12) | P3c | M `[à vérifier en P3c]` |
| T-RND-17 | SHOULD | Transparence indépendante de l'ordre de dessin (amendé, DEC-162, DEC-199) : transparence sans ordre à voxels adaptatifs en chemin principal, unifiée avec le brouillard local, **écrite seulement après la lecture du brevet d'Activision par le conseil (T-NON-34)** ; WBOIT en repli, prêt dès le départ et seul chemin en attendant l'avis ; choix après le banc B7 | P3c | M |
| T-RND-18 | SHOULD | Rendu de référence hors temps réel par tracé de chemins, dans le moteur : il sert à vérifier les rendus temps réel. Il ne juge pas la comparaison : la référence de C-11 est le rendu hors temps réel de l'app de référence (DEC-075) | P3c (première forme), P10 | M — accélération matérielle des rayons sur la machine de mesure `[à vérifier en P10]` ; un rendu lent suffit à une vérification |
| T-RND-19 | SHOULD | Débruitage joint à l'upscaling pour les rendus par rayons, par l'outil du système quand il existe | P10 | A `[à vérifier en P10]` |

