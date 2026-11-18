# Techniques de pointe à appliquer

> Autorité : `docs/00-brief.md`. Ce fichier donne à chaque technique un identifiant
> stable, son chantier, et son statut sur la machine de référence.

## Niveaux

| Niveau | Sens |
|--------|------|
| **MUST** | dans la première version du système |
| **SHOULD** | avant la fin du chantier |
| **NICE** | après P10, si les mesures le justifient |

## Statut sur la machine de référence

La machine de référence est un Mac Apple Silicon (`08-machine-de-reference.md`). Chaque
technique porte donc un statut :

| Statut | Sens |
|--------|------|
| **M** | mesurable ici |
| **A** | adaptée : l'intention s'applique, le mécanisme Apple diffère ; l'équivalent est défini dans le design |
| **S** | spécifiée seulement : propre à une autre plateforme ; conçue, mais non mesurable ici |

Une technique **S** reste due au niveau fixé par le brief pour sa plateforme. Elle est
conçue dans le design ; son implémentation et sa mesure attendent une machine adaptée
(DEC-047 de `docs/plan/decisions.md`). `[à vérifier]` signale un point de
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
| T-BUILD-1 | MUST | Profil release : `lto = "fat"`, `codegen-units = 1`, `panic = "abort"`, `opt-level = 3` | P0 | M |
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
| T-RND-4 | MUST | Éclairage clusterisé (milliers de lumières) (amendé, DEC-149, DEC-162, DEC-167) : une grille de lumières unique (opaque, translucide, décalques, brouillard), un arbre de lumières au-delà d'un seuil, un tirage par pixel sans aucun réservoir conservé (B-lum) | P3 | M |
| T-RND-5 | MUST | Upscaling temporel maison + intégration DLSS, FSR, XeSS, MetalFX via leurs SDK (amendé, DEC-163, DEC-146) : agrandisseur à nous en deux étages (T-RND-41, T-RND-42) et un contrat unique ; DLSS, FSR, XeSS et MetalFX en modules éteints par défaut, choisis à la mesure | P3 | M pour l'upscaler maison et MetalFX ; S pour DLSS et XeSS ; FSR : portage Metal à évaluer en P3 |
| T-RND-6 | SHOULD | Géométrie virtualisée : hiérarchie de clusters avec LOD continu, rastérisation logicielle des micro-triangles en compute (atomics 64 bits) | P10 | M — atomics 64 bits en shader sur Metal : la lecture d'Unreal les situe à partir de la génération de GPU du M2, donc présents sur cette machine et absents du M1. Dans Unreal, la porte est le niveau de shader le plus récent de Metal, qui exige à la fois cette génération de GPU et macOS 15 (`specs/geometrie-virtualisee.md`) ; à confirmer en P10 |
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
| T-LAT-1 | MUST | Présentation Mailbox (ou Immediate + limiteur), jamais Fifo par défaut ; flip model DXGI sous Windows ; CAMetalLayer configuré pour faible latence sous macOS (amendé, DEC-158) : par défaut un FIFO piloté à l'heure d'affichage quand l'heure est lisible, MAILBOX en repli visible, IMMEDIATE avec limiteur seulement si le mode est choisi ; jamais un FIFO non piloté par défaut ; le mode se choisit par capacité (T-LAT-9) | P2 | M pour CAMetalLayer ; S pour le reste |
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
critères C-10 (plus d'images par seconde qu'Unreal) et C-11 (une image plus belle).
Chacune est **évaluée par la mesure** (« Mesurer avant la porte », plus bas) et adoptée
si elle gagne sur la machine de référence. Une technique qui ne gagne pas est écartée,
mesure à l'appui, dans la table « État de l'art » du design : ce n'est pas un écart. Les
points de plateforme marqués `[à vérifier]` se confirment dans la documentation Apple à
jour.

| Id | Niveau | Technique | Chantier | Statut |
|----|:---:|-----------|:---:|:---:|
| T-GPU-8 | MUST pour les GPU à tuiles ; SHOULD ailleurs | Exploiter l'architecture à tuiles des GPU Apple : cibles de rendu sans mémoire, lecture du contenu de la tuile, shaders de tuile, passes fusionnées pour éviter les allers-retours avec la mémoire (amendé, DEC-158) : la fusion de passes devient MUST là où la capacité « à tuiles » est lue ; le choix reste une capacité lue (T-GPU-10) | P2, P3 | M `[à vérifier en P2]` — d'après la lecture, le backend Mac d'Unreal ne se déclare pas « GPU à tuiles » et n'en tire pas parti (`specs/rhi.md`, `specs/render-graph.md`) : c'est un terrain où faire mieux |
| T-RND-15 | SHOULD ; MUST pour la compensation de multi-diffusion | Matériaux physiquement fondés qui conservent l'énergie, avec couches (vernis, tissu, diffusion sous la surface) décrites dans le graphe de matière (amendé, DEC-162) : OpenPBR à l'import, modèle interne plus large à nous, compensation de la multi-diffusion, test « four blanc » (T-RND-21) | P3, P3c | M |
| T-RND-16 | SHOULD | Sortie à grande plage dynamique et à large gamut de bout en bout, jusqu'à l'écran de la machine de référence (amendé, DEC-158) : blanc de papier donné par un écran de calibration, valeur du système sinon, réglable ; profils de sortie lus à chaud (T-LAT-12) | P3c | M `[à vérifier en P3c]` |
| T-RND-17 | SHOULD | Transparence indépendante de l'ordre de dessin (amendé, DEC-162) : transparence sans ordre à voxels adaptatifs en chemin principal, unifiée avec le brouillard local ; WBOIT en repli ; choix après le banc B7 | P3c | M |
| T-RND-18 | SHOULD | Rendu de référence hors temps réel par tracé de chemins, dans le moteur : il sert à vérifier les rendus temps réel. Il ne juge pas la comparaison : la référence de C-11 est le rendu hors temps réel d'Unreal (DEC-075) | P3c (première forme), P10 | M — accélération matérielle des rayons sur la machine de référence `[à vérifier en P10]` ; un rendu lent suffit à une vérification |
| T-RND-19 | SHOULD | Débruitage joint à l'upscaling pour les rendus par rayons, par l'outil du système quand il existe | P10 | A `[à vérifier en P10]` |

## Techniques retenues par le tour de recherche (DEC-150)

Le tour de recherche de DEC-150 a comparé les designs et les lots à ce qui se publie de
mieux. Cette section inscrit ce qu'il retient : chaque ligne a son identifiant, son niveau
(vocabulaire du haut de cette page), son chantier et la mesure qui dira si la technique
gagne. Quand le mainteneur a choisi autrement que l'étude, la décision fait foi ; une
recommandation qu'une décision écarte n'est pas inscrite. Les études sont alors
**verrouillées** (`docs/references/recherche-suivi.md`) et la relecture de conformité
refuse un design qui les ignore.

**Règles de lecture.**

- Une technique dont la mesure ne s'exécute pas sur la machine de mesure du moment est
  « conçue sans être mesurée » (DEC-142, DEC-148) : elle est écrite, validée à chaque
  contrôle, et mesurée dès qu'une machine qui la porte existe. Un chiffre d'une plateforme
  ne vaut pas pour une autre.
- Les bancs cités sont ceux que l'étude propose ; aucun chiffre de ces études n'est une
  mesure faite chez nous. La règle de décision est celle de DEC-130 : la technique qui
  gagne au-delà du bruit est adoptée, les autres sont écartées, mesure à l'appui.
- Les lignes existantes que ces études amendent sont changées en place plus haut, avec la
  mention « amendé » et la décision ; la liste est en bas de cette section.
- Familles d'identifiants nouvelles : `T-ECS` (données du monde), `T-IA` (PNJ, navigation et
  foules) et `T-NON` (à ne pas faire). `T-DOC-1` à `T-DOC-4` sont réservés aux lignes que `scene.md` propose pour sa
  validation ; les lignes de cette section continuent à partir de `T-DOC-5`.

**Études citées** (toutes dans `docs/references/`) :

| Sigle | Étude |
|-------|-------|
| SOCLE | `etude-p1-socle-memoire.md` |
| ORDO | `etude-p1-ordonnanceur-frame.md` |
| ECS | `etude-p1-ecs.md` |
| PIL | `etude-p1-commandes-reglages-scene.md` |
| GPU | `etude-gpu-shaders.md` |
| AFF | `etude-affichage-latence.md` |
| MAT | `etude-matieres-eclairage.md` |
| OMB | `etude-ombres.md` |
| IMG | `etude-image-temporelle.md` |
| AST | `etude-assets-streaming.md` |
| BRE | `etude-brevets-rendu.md` |
| PNJ | `etude-pnj-navigation.md` |

### CPU et mémoire

| Id | Niveau | Technique | Chantier | Mesure | Source |
|----|:---:|-----------|:---:|--------|--------|
| T-CPU-9 | MUST | Les gros blocs du moteur (blocs de pool, tampons de frame au-delà d'un seuil réglable) sont rendus directement au système par une voie sûre (`memmap2`, sans `unsafe`) ; tout `unsafe` n'est envisagé qu'après la mesure et la recherche écrite de DEC-083 | P1 (`core-L3`) | B3 « gros blocs directs » : retenu si la mémoire est rendue à 90 % ou plus pour un coût dans le bruit du banc d'allocation | SOCLE 2 ; DEC-154 |
| T-CPU-10 | SHOULD | Pré-chauffage des arènes : les pages sont touchées au chargement, sur le thread qui s'en sert, pour qu'aucun défaut de page ne tombe dans les premières frames | P1 | B2 « défauts de page » : défauts comptés sur 300 frames, avec et sans pré-chauffage | SOCLE 3 |
| T-CPU-11 | SHOULD | Handle compact de 32 bits pour les tables chaudes, à côté du handle de 64 bits, seulement si le banc le justifie | P1 (`core-L1`) | B6 `bench/pool` : lecture et parcours à 1 024, 65 536 et 1 048 576 places, éléments de 16, 64 et 256 octets | SOCLE 4 ; DEC-154 |
| T-CPU-12 | SHOULD | `fearless_simd` mis au banc des maths contre `wide` (choix du jeu d'instructions à l'exécution sur x86-64 et ARM), dans les seules séries de maths ; adopté seulement s'il gagne | P1 (`core-L2`) | B5 `prep-maths` lots : f32 et f64, quatre tailles ; NEON mesuré, x86-64 « conçu sans être mesuré » | SOCLE 5 ; DEC-154 |
| T-CPU-13 | MUST | L'option `deterministic` fige les chemins de calcul : même largeur de lot, pas de multiplication-addition fusionnée choisie par la machine, un seul chemin pour les fonctions transcendantes ; un test de CI compare les résultats sur ARM et x86-64 | P1 (`core-L2`) | T1 test d'identité des maths : un seul bit de différence est bloquant | SOCLE 6 ; DEC-154 |
| T-CPU-14 | SHOULD | Le journal publie ses latences par centile (p50, p99, p99,9), avec un lecteur qui suit en même temps, en plus de la mesure à saturation | P1 (`core-L5`) | B4 `journal` par centiles : 1, 4 et 8 écrivains ; x86-64 « conçu sans être mesuré » | SOCLE 7 |
| T-CPU-15 | SHOULD | Troisième puits de profilage, le traceur de la plateforme (Instruments, Perfetto, PIX), à côté de Tracy et derrière l'interface de `t3dd_profiling` | P1 | test de branchement ; coût du puits éteint nul | SOCLE 8 |
| T-CPU-16 | SHOULD | Ce que la machine de mesure ne peut pas tester s'exécute en CI sous forme de tests : pages de 4, 16 et 64 Kio, grandes pages | P1 | tests de CI (pas des mesures) | SOCLE 10 ; DEC-148 |
| T-BUILD-4 | SHOULD | Temps de build : l'éditeur de liens du système sous macOS, `lld` sous Windows et Linux, `wild` en option documentée sous Linux ; frontal parallèle et Cranelift remesurés sur le vrai code de P1 | P1 | B7 : séries `dev.build_time.run_series` sur `p1-simulation`, `cargo build --timings` ; Linux « conçu sans être mesuré » | SOCLE 9 ; DEC-154 |

### Ordonnanceur et frame

| Id | Niveau | Technique | Chantier | Mesure | Source |
|----|:---:|-----------|:---:|--------|--------|
| T-CPU-17 | SHOULD | Attente précise propre à chaque plateforme derrière un trait (minuteur haute résolution sous Windows, marge de minuterie sous Linux) ; le dossier d'`unsafe` de l'attente sous Windows est préparé en P1, le code de plateforme s'écrit en P2 | P1 (`frame-L2`), P2 | B1 `prep-frame-attente`, partie Windows et Linux : « conçu sans être mesuré » ; si le p99 du retard reste dans la tolérance sans dérive, l'attente seule suffit | ORDO 1 ; DEC-154 |
| T-CPU-18 | SHOULD | Cale `PerfHintSink` : conseil de performance au système (session de conseil d'Android, durée visée et durée réelle de travail), posée en P1, vide ailleurs | P1 | B10 session de conseil sur Android : « conçu sans être mesuré » | ORDO 2 ; DEC-154 |
| T-CPU-19 | SHOULD | Domaines de cache et de mémoire dans la topologie (complexes de cœurs, L3, nœuds NUMA), vol « domaine d'abord », groupes de workers par affinité souple ; la règle est écrite en P1, la mesure vient plus tard | P1 | règle pure testée sur topologies injectées ; B5 `bench/ordonnanceur` « domaines » : « conçu sans être mesuré » | ORDO 3 ; DEC-154 |
| T-CPU-20 | SHOULD | Lecture des CPU Sets sous Windows (classe d'efficacité, cœurs alloués) et chaîne de repli de la capacité sous Linux (noyau 6.16 pour Intel hybride) | P1 | test de lecture sur topologies injectées ; banc sur PC hybride dès qu'il existe | ORDO 4 |
| T-CPU-21 | SHOULD | Mode `follow_sim` ajouté à `auto` : sur écran à cadence variable, l'affichage suit la simulation (alpha = 1, latence minimale) ; le défaut se décide en P2 | P1, P2 | B7 `bench/frame-pipeline` « allure » : écart-type, centiles, erreur d'animation à 60, 120 et 240 Hz et sur cadence variable | ORDO 6 ; DEC-154 |
| T-CPU-22 | SHOULD | Bancs d'allure élargis : erreur d'animation, durée du premier pas après repos, profils à 2, 4 et beaucoup de cœurs, énergie par image ; la cadence de 120 reste la même partout jusqu'au banc d'énergie par image | P1 (`frame-L8`, `ordonnanceur-L6`) | B6 « après repos », B8 « énergie par image » | ORDO 7 ; DEC-154 |
| T-CPU-23 | NICE | Règle de fin de nœud pour cœurs inégaux : les derniers lots d'un nœud ne vont qu'aux workers de la famille rapide quand la famille lente aide la frame ; retirée si le banc ne la justifie pas | P1 | B4 `bench/ordonnanceur` « queue » (8 + 4 cœurs ici, PC hybride plus tard) | ORDO 8 |
| T-CPU-24 | SHOULD | Tolérance sur les minuteurs de service (réveils regroupés) et pause du travail de fond quand l'énergie ou la température le demandent, sur toutes les plateformes qui les donnent | P1 | banc « repos » ; test de pause | ORDO 9 |

### Données du monde

| Id | Niveau | Technique | Chantier | Mesure | Source |
|----|:---:|-----------|:---:|--------|--------|
| T-ECS-1 | SHOULD | Pas de ligne de cache écrite par chaque tâche : la version de type n'est écrite que si elle diffère, l'emprunt du magasin se prend une fois par nœud | P1 (`ecs-L3`, `L4`, `L6`) | B1 `prep-ecs-contention`, publié avec le nombre de fils atteint (12 ici : cela ne dit rien de 96) ; le passage à 64 cœurs et plus est « conçu sans être mesuré » | ECS R1 ; DEC-154, DEC-148 |
| T-ECS-2 | MUST | Relation entité–entité de première classe : cible unique ou liste, index inverse tenu par le monde, nettoyage déclaré, sans fragmenter les archétypes | P1 (`ecs-L3`, `L5`, `L7`) | B7 `prep-ecs-relations` : magasin par clé contre relation fragmentante | ECS R2 ; DEC-151 |
| T-ECS-3 | MUST | Opérations en masse par requête, au niveau du bloc : détruire, ajouter, retirer, créer N depuis un modèle | P1 (`ecs-L5`) | B2 `prep-ecs-masse` : 10⁵ et 10⁶ entités ; temps du pire pas publié | ECS R3 ; DEC-151 |
| T-ECS-4 | MUST | Groupement de requêtes par clé (`group_by`) et itération d'un seul groupe (cellules, profondeur, classes de détail) | P1 (`ecs-L4`, `L7`) | B4 `prep-ecs-groupes` : parcours d'un groupe contre parcours filtré | ECS R4 ; DEC-151 |
| T-ECS-5 | SHOULD | Photo du monde choisie par bloc ou par ligne selon une part étalonnée, avec un chemin « tout le bloc » (option `rollback`) | P1 (`ecs-L10`, `L11`) | B3 `prep-ecs-photo-grain` : de 0,1 à 100 % de lignes changées | ECS R5 |
| T-ECS-6 | MUST | Déterminisme d'une architecture à l'autre pour ce qui est prédit ou répliqué : positions en `f64` ordinaire, mais seules les fonctions de `t3dd_math` dans les systèmes `predicted` et `replicated` ; test de CI qui compare les empreintes sur x86-64 et arm64 | P1 (`ecs-L5`, `L10`) | B5 `prep-ecs-xarch` : test de CI ; échec bloquant ; B8 `prep-ecs-positions` pour la forme des positions | ECS R6 ; DEC-154 |
| T-ECS-7 | SHOULD | SIMD par plateforme sans `unsafe` chez nous : un niveau de build x86-64-v3 livré à côté du niveau de base et choisi au lancement, avec un constat du code machine en continu | P1 (`ecs-L4`, `L7`, `L9`) | B6 `prep-ecs-simd` : constat du code machine ; vitesse seulement sur un PC | ECS R7 ; DEC-154 |
| T-ECS-8 | MUST | Passage d'entités d'un monde à un autre (`World::extract`) pour les canaux, l'hôte apparié et les zones, avec `CreationBatch` et les colonnes détachées | P1 (`ecs-L5`) | test de passage avec identités conservées ; sert P5 et P9b | ECS R8 ; DEC-151 |
| T-ECS-9 | SHOULD | Stockage : pas de bascule vers une bibliothèque tierce avant d'avoir essayé les trois astuces qui lui donnent son avance ; un témoin « bibliothèque tierce + nos marques » est mesuré à côté | P1 (`ecs-L3`, `L9`) | B9 `prep-ecs-classique` : sept charges classiques, tableau publié sans seuil | ECS R9 |
| T-ECS-10 | SHOULD | Réflexion : un contrat de forme indépendant de la dérivation, pour qu'une réflexion du compilateur puisse la remplacer plus tard | P1 (`ecs-L1`, `L2`) | test de contrat sur les deux dérivations | ECS R10 |

### Pilotage et scènes

| Id | Niveau | Technique | Chantier | Mesure | Source |
|----|:---:|-----------|:---:|--------|--------|
| T-PIL-4 | MUST | `rmcp` épinglé à une version exacte derrière un trait à nous, avec un serveur minimal à nous (JSON-RPC sur l'entrée-sortie standard et HTTP) prêt en plan B | P1 (`commandes-L4`) | test de parité (T-PIL-3) passé avec les deux serveurs | PIL 1 ; DEC-154 |
| T-PIL-5 | MUST | Tout texte venu d'un document (noms d'objets, textes de scène, réglages exportés) est marqué « non fiable » (`untrusted`) dans les résultats ; jamais dans une description d'outil ; un outil apparu depuis la dernière liste vue par l'agent exige l'accord de l'utilisateur avant d'être appelé | P1 (`commandes-L1`, `L4`, `reglages-L4`) | tests de schéma (champ présent) et test d'approbation | PIL 2 ; DEC-152 |
| T-PIL-6 | SHOULD | Qualité de la recherche d'outils : pour 50 intentions écrites en mots courants, la bonne commande est dans les trois premiers résultats de `command.search` dans au moins 95 % des cas, sinon le classement est amendé | P1 (`commandes-L9`) | banc `prep-commandes-recherche`, catalogue réel et catalogue synthétique de 2 000 commandes | PIL 3 |
| T-PIL-7 | SHOULD | Le catalogue sort aussi en OpenAPI 3.1 ; la ligne de commande complète les noms depuis le catalogue | P1 (`commandes-L5`, `L6`) | test : le catalogue OpenAPI est valide et couvre le registre | PIL 4 |
| T-PIL-8 | MUST | Nombres de 64 bits sur toutes les surfaces (graines, tailles, identifiants) : ce qui dépasse 2⁵³ circule en texte ; un test le prouve | P1 (`commandes-L1`, `L8`) | test d'aller-retour sur les trois surfaces | PIL 5 |
| T-PIL-9 | SHOULD | Prise AF_UNIX sous Windows mesurée contre TCP, TCP en repli | P1 | banc `prep-commandes-socket-windows` : « conçu sans être mesuré » tant qu'aucun Windows n'est disponible | PIL §6 ; DEC-154 |
| T-REG-4 | SHOULD | Schéma JSON des réglages et des composants écrit dans le projet, avec une ligne `#:schema` dans les fichiers : coloration, complétion et erreurs dans tout éditeur de TOML | P1 (`reglages-L3`, `scene-L7`) | test : les fichiers d'or valident contre le schéma | PIL 6 ; DEC-154 |
| T-REG-5 | MUST | La lecture d'un réglage dans un système chaud ne coûte qu'un chargement de la copie publiée ; la preuve est publiée contre la lecture atomique, le verrou et `arc-swap` | P1 (`reglages-L7`) | banc `prep-reglages-lecture` : 1, 4 et 8 threads, avec et sans écritures concurrentes | PIL 10 |
| T-DOC-5 | MUST | Fusion de scènes à trois voies champ par champ (`scene.merge`, même parcours que `diff`) et pilote de fusion `t3dd merge-driver` branché dans git ; l'outil du commerce ne sert que d'étalon | P1 (`scene-L8`, `L9`) | banc `prep-scene-fusion` : zéro conflit sur les champs voisins du même bloc | PIL 7 ; DEC-143 |
| T-DOC-6 | MUST | Fichiers d'or : une scène réelle par version publiée du format et par type versionné, relue à chaque version ; écrire du TOML 1.0, lire le 1.1 ; test `canonical_output_is_toml_1_0_valid` avec un lecteur indépendant | P1 (`scene-L1`, `L9`) | test de CI sur les fichiers d'or | PIL 8 ; DEC-154 |
| T-DOC-7 | SHOULD | Le format cuit n'est pas choisi en P1 : seules la forme résolue et son empreinte sont garanties ; le choix se fait en P4 sur mesures | P1 (`scene-L7`), P4 | banc `prep-cuisson-formats` : blocs bruts alignés, `rkyv`, `bitcode`, `wincode`, `postcard` | PIL 9 ; DEC-154 |
| T-DOC-8 | SHOULD | Écriture d'un fichier sans le perdre : synchronisation complète (`F_FULLFSYNC` ou équivalent) et du dossier, renommage de remplacement ; la valeur par défaut de `persist.sync` reste `full` sauf dépassement publié | P1 | banc `prep-durable-plateforme` : « conçu sans être mesuré » sous Linux et Windows | PIL §6 (banc 5) |

### Couche GPU

| Id | Niveau | Technique | Chantier | Mesure | Source |
|----|:---:|-----------|:---:|--------|--------|
| T-GPU-9 | MUST | Pas de suivi d'état par ressource en production : le graphe sait, la couche exécute et émet des coupures groupées par passe ; un vérificateur strict tourne en développement | P2 (`gpu.md`, `render-graph.md`) | B-GPU-2 barrières : aucune, par passe, par ressource | GPU R2 ; DEC-158 |
| T-GPU-10 | MUST | Render graph compilé, gardé et réordonnant : alias des transitoires dans des tas placés sur les trois API, fusion des passes sur GPU à tuiles, rien d'alloué par image (scène immobile : presque rien) | P2, P3 | B-GPU-4 tuiles, B-GPU-5 alias, B-GPU-9 graphe immobile | GPU R4 ; DEC-158 |
| T-GPU-11 | MUST | Pilotage par le GPU, niveau 1 partout : dessin indirect avec compte écrit par le GPU | P2, P3 | B-GPU-6 : lots de 1 000 à 1 000 000 d'objets | GPU R5 ; DEC-158 |
| T-GPU-12 | SHOULD | Pilotage par le GPU, niveau 2 : commandes générées par le GPU là où le matériel les porte ; niveau 3 : graphes de travail, module optionnel D3D12, niveau indirect d'abord (voir T-RND-13) | P2, P3 | B-GPU-6 ; niveaux 2 et 3 « conçus sans être mesurés » hors matériel concerné | GPU R5 ; DEC-158 |
| T-GPU-13 | MUST | Slang en chaîne unique ; inventaire de pipelines à nous, exporté vers les caches des trois systèmes (base de pipelines de Windows, archive de Metal, cache de Vulkan) ; pipelines en morceaux ; objets de shader réservés à l'itération | P2 (`shaders-et-pipelines.md`) | B-GPU-7 pipelines, B-GPU-8 shaders (Slang vers MSL contre MSL écrit à la main) | GPU R7 ; DEC-158 |
| T-GPU-14 | SHOULD | Rust-GPU en option, vérifié en CI, sans promesse avant banc ; les convertisseurs de shaders d'Apple et de Microsoft ne servent que d'outils de build, après lecture de leurs licences | P2 | B-GPU-8 : couverture de Rust-GPU | GPU R7 ; DEC-158 |
| T-GPU-15 | SHOULD | Un device par GPU, ressources et compteurs partageables entre devices dès l'API de P2 ; un seul usage au départ (calcul peu couplé sur le second GPU), module éteint ; pas d'images alternées entre deux GPU | P2, P10 | B-GPU-10 : bloqué, exige deux GPU | GPU R8 ; DEC-158 |
| T-GPU-16 | MUST | Débogage en trois étages : marqueurs GPU maison toujours actifs, validation en test, crochets des outils des fabricants et des mécanismes d'API quand ils existent ; rapports de plantage écrits en local, partageables par commande, rien d'envoyé sans accord | P2 | B-GPU-11 : coût du tampon de marqueurs, rapport sur un plantage provoqué | GPU R9 ; DEC-158 |
| T-GPU-17 | SHOULD | Structures d'accélération comme ressource du graphe ; capacités de rayons lues séparément ; passes « rayons » et « mesh » séparées sur Metal | P2, P3c, P10 | B-GPU-12 : intersection en calcul sur Apple8, unité dédiée sur Apple9 (« bloqué » ici) | GPU R10 |

### Présentation et latence

| Id | Niveau | Technique | Chantier | Mesure | Source |
|----|:---:|-----------|:---:|--------|--------|
| T-LAT-8 | MUST | Pilote de rythme du moteur fondé sur l'heure d'affichage réelle de chaque plateforme : une horloge de présentation (`PresentationClock`) rend l'heure visée de l'image suivante, la fin GPU de la précédente et la fréquence de l'écran ; crochets seuls en P1 | P1 (crochets), P2 | B1 `bench/pilote-de-rythme` : latence médiane et p99, 1 et 2 images en vol ; Windows et Vulkan « conçus sans être mesurés » | AFF R1 ; ORDO 5 ; DEC-154 |
| T-LAT-9 | MUST | Présentation : attendre le système avant de lire l'entrée (objet d'attente DXGI, `present_wait` ou `present_timing`, lien d'affichage de Metal, Swappy) ; profondeur de file 1 ou 2 choisie à chaud d'après les temps CPU et GPU mesurés | P2 | B2 `bench/modes-de-presentation` : FIFO piloté, MAILBOX, IMMEDIATE ; latence, images jetées, énergie | AFF R2 ; DEC-158 |
| T-LAT-10 | MUST | Entrée sur un fil dédié : tampon sans verrou, chaque événement daté par le système et ordonné, consommé au nœud de frontière et relu au début de l'image pour la caméra ; aucun lissage par défaut ; test d'âge sur chaque plateforme | P2 | B6 `bench/entree-haute-frequence` : souris à 1 000 et 8 000 Hz, âge de l'entrée par type | AFF R4 |
| T-LAT-11 | MUST | Fréquence variable : plafond calculé à partir de la plage lue (jamais en dur), moins une marge mesurée sur la précision du limiteur ; jamais de présentation sous la plage minimale ; écrans de 240 à 480 Hz lus, aucun plafond en dur, pas de rendu entier du taux de l'écran | P2 | B4 `bench/regularite` avec et sans VRR ; B5 pour la marge | AFF R6 ; DEC-158 |
| T-LAT-12 | SHOULD | HDR : profils de sortie (SDR, scRGB ou EDR FP16, HDR10 PQ, HLG) lus au démarrage et à chaud, tonalité adaptée au pic réel, interface composée au blanc de papier ; blanc donné par un écran de calibration, valeur du système sinon, réglable ; repli SDR visible | P2, P3c | B7 `bench/hdr-sortie` : coût de la passe de sortie FP16 et PQ ; D3D12 « conçu sans être mesuré » | AFF R7 ; DEC-158 |
| T-LAT-13 | MUST | Une seule interface de « mode basse latence » : Reflex, Anti-Lag 2 et XeLL par le pilote (voir T-LAT-5), couche ouverte, et « aucun » (le pilote de rythme de T-LAT-8) ; marqueurs posés toujours, même éteint ; chaque chemin écrit et visible | P2 | B1 ; B9 `bench/generation-images` pour la latence ajoutée | AFF R3 ; DEC-156 |
| T-LAT-14 | SHOULD | Reprojection de rotation tardive, écrite en P2, éteinte par défaut : l'image est rendue avec une marge de bord et la dernière passe ne fait que tourner ; allumée seulement si son banc la valide ; aucun décalage de position avec remplissage avant avis d'un conseil | P2 | B3 `bench/reprojection-tardive` et B-repro-1 : coût, latence de rotation, largeur de marge, trous restants | AFF R5 ; BRE 3.5 ; DEC-158, DEC-167 |
| T-LAT-15 | MUST | Deux compteurs séparés : images rendues et images affichées ; les 120 images par seconde de C-10 se comptent en images rendues ; la génération d'images ne compte jamais | P2, P3 | publication systématique de la latence ajoutée avec le jeu et la carte | AFF R8 ; DEC-155 |
| T-LAT-16 | MUST | Mesure de latence sur tous les chemins graphiques par les marqueurs du moteur (de l'entrée datée par le système à l'heure d'affichage donnée par la présentation) ; erreur d'animation par image dans C-6 ; export compatible PresentMon sous Windows ; C-7 se publie comme latence mesurée par le moteur, jamais comme latence de bout en bout | P2 | B4 `bench/regularite` ; le banc `latence-materielle` (B8) est conçu, non lancé, faute de capteur | AFF R9 ; DEC-157 |

### Matières et éclairage

| Id | Niveau | Technique | Chantier | Mesure | Source |
|----|:---:|-----------|:---:|--------|--------|
| T-RND-20 | SHOULD | Lumières surfaciques par LTC, tables refaites par nous | P3 (`eclairage.md`) | B-lum et B5 (sheen LTC) ; brevets des LTC « non tranchés », à lire avant l'écriture | MAT 5 ; BRE 5.5 |
| T-RND-21 | MUST | Matière : OpenPBR comme contrat d'import, modèle interne plus large à nous ; multi-diffusion compensée ; test « four blanc » par lobe ; identifiant de matière sur 32 bits | P3 (`eclairage.md`), P3b (import) | B4 : sphères par famille, FLIP en HDR, énergie perdue, stabilité | MAT 1 ; DEC-162 |
| T-RND-22 | SHOULD | Peau : module à part (DEC-101), éteint par défaut jusqu'à l'avis d'un conseil ; noyau séparable à nous, tabulé, ajusté directement sur des profils mesurés (table de poids chargée), positions d'échantillons fixes ; peau préintégrée par la courbure et translucidité d'épaisseur simple comme voie par défaut | P3d | B5 (échantillons 7, 11, 21, FLIP, stabilité) ; B-peau-1 « noyau tabulé » | MAT 6 ; BRE 5.4 ; DEC-166 |
| T-RND-23 | SHOULD | Cheveux et fourrure : brins rastérisés en calcul pour les personnages principaux, bornes dures réglables, troncature de brins, auto-ombrage cuit ; cartes en repli de palier | P3d | B6 : ms par passe et par palier, mémoire | MAT 7 ; DEC-162 |
| T-RND-24 | SHOULD | Yeux : modèle analytique à réfraction de la calotte transparente | P3d | B4 et un banc d'œil à écrire par le design (ms, erreur FLIP) | MAT 9 |
| T-RND-25 | SHOULD | Tissu : duvet par sheen LTC à multi-diffusion compensée | P3d | B5 : ms, erreur FLIP, stabilité | MAT 9 |
| T-RND-26 | SHOULD | Eau et surfaces mouillées : océan par FFT en cascades ; mouillé = vernis d'eau sur la matière | P3c (vernis), P6c (océan, rivières) | B8 : ms, mémoire | MAT 8 |
| T-RND-27 | SHOULD | Décalques à grappes (un seul empaquetage, plafond par cellule) ; brouillard local sur le volume partagé avec la transparence | P3, P3c | B9 : 10 à 1 000 décalques ; ms, plafond par cellule | MAT 8 |
| T-RND-28 | MUST | Banc de calibration permanent (FLIP écrit en Rust par nous en BSD-3, l'outil d'origine gardé en contrôle ; four blanc ; tracé de chemins) et table « capacité, chemin, repli » avec un palier par technique ; l'enveloppe de 8,33 ms de l'étude est une cible de design à valider par bancs : une étape qui la dépasse descend d'un palier, pas l'image | P3, P3c | B4 et tous les bancs de matières | MAT 10 ; DEC-162, DEC-142 |

### Ombres

| Id | Niveau | Technique | Chantier | Mesure | Source |
|----|:---:|-----------|:---:|--------|--------|
| T-RND-29 | MUST | Rien ne bouge, rien ne coûte : un compteur de version des ombres et une interface de visibilité, réservés dès P3 ; sans changement, aucune passe d'ombre n'est enregistrée et le masque est relu | P3 (réserve), P3c | B-om-1 « gel » : coût d'une image où rien ne bouge, avec 1, 8 et 64 lumières à pages | OMB 1 ; DEC-162 |
| T-RND-30 | MUST | Toutes les lumières portent une ombre, à coût plafonné : atlas à cache puis un rayon stochastique par échantillon sous un budget réglable ; au-delà du budget, l'ombre de contact en espace écran reste | P3c, P10 | B-om-6 « foule » : 100 à 2 000 lumières ; le budget se fixe après B-om-1 et B-om-6 | OMB ; DEC-160 |
| T-RND-31 | MUST | Atlas à cache pour les lumières moyennes : parties statique et dynamique séparées, octaèdre pour les lumières omnidirectionnelles, mises à jour réparties dans le temps | P3c | B-om-6 | OMB 5 ; DEC-160 |
| T-RND-32 | SHOULD | Pages d'ombre sans atomiques 64 bits : le rendu d'une page n'écrit que de la profondeur ; chemin 32 bits écrit d'abord et base des pages, sous réserve de B-om-2 ; texture éparse matérielle en option, départagée par B-om-3 | P10 | B-om-2 « 32 bits » ; B-om-3 « éparse » | OMB 2 ; DEC-162 |
| T-RND-33 | SHOULD | Gestion de pages proportionnelle à l'occupation : table à deux niveaux, pages sales par compteurs de génération ; pages pour le soleil et un nombre borné de lumières principales, pas pour la foule | P10 | B-om-4 « pages » : taille de page de 64 à 256, mips, table dense ou à deux niveaux | OMB 3, 4 ; DEC-160 |
| T-RND-34 | SHOULD | Soleil mobile : direction quantifiée et pages rafraîchies en roulement | P3c, P10 | B-om-10 « soleil mobile » : ms moyen et au 1 %, artefacts | OMB 6 ; DEC-162 |
| T-RND-35 | SHOULD | Visibilité en trois segments (tracé d'écran, carte, rayon) ; une seule question de visibilité pour surfaces, brouillard, translucides et cheveux | P3c, P10 | B-om-7 « pénombre » ; B-om-11 « référence » (FLIP sur masque) | OMB 7 |
| T-RND-36 | SHOULD | Pénombre en étages : blocage sur les mips, rayons dans la carte aux seuls pixels incertains, rayons matériels pour les lumières héros ; bruit fixe et gel à l'arrêt ; rayons matériels « conçus sans être mesurés » ici | P10 | B-om-7 | OMB 8 |
| T-RND-37 | SHOULD | Débruiteur d'ombre à nous, par lumière, sans réservoir ; FidelityFX (MIT) comme étalon ; SIGMA écarté (licence) | P10 | B-om-12 « étalons » : ms, erreur | OMB 9 ; DEC-149, DEC-162 |
| T-RND-38 | SHOULD | Chaque matériau déclare son ombre (complète, simplifiée, proxy, rien) ; cheveux par visibilité cuite, volume de densité et proxy ; opacité profonde en cinématique seulement ; feuillage à transmission mince | P3c, P6b, P6c | B-om-8 « cheveux » | OMB 10 ; DEC-162 |
| T-RND-39 | SHOULD | Ombre lointaine par champ de distance global ou champ de hauteur, en demi-résolution ; grands mondes : tout calculé relativement à la caméra, pages adressées par entiers de 64 bits | P6, P10 | B-om-5 « loin », B-om-9 « loin de l'origine » : dérive du bord à 0, 10, 100 et 1 000 km | OMB 10, §2.7, §2.11 |
| T-RND-40 | SHOULD | Niveaux de qualité d'ombre par palier de matériel lu au démarrage (0 mini à 4 sans plafond), chaque cellule un réglage déclaré ; défauts par palier | P3 (`niveaux-de-rendu.md`), P3c | valeurs fixées après les bancs B-om | OMB §3.2 ; DEC-142, DEC-146 |

### Image dans le temps

| Id | Niveau | Technique | Chantier | Mesure | Source |
|----|:---:|-----------|:---:|--------|--------|
| T-RND-41 | MUST | Agrandissement, étage 1 : analytique, à nous, sur tous les matériels | P3 (`upscaling.md`) | B1 qualité (FLIP, ColorVideoVDP, stabilité) et B2 coût à 1080p, 1440p et 4K de sortie | IMG R1 ; DEC-163 |
| T-RND-42 | SHOULD | Agrandissement, étage 2 : réseau de poids à nous (tailles S, M, L), quantifié INT8, mêmes poids sur tous les chemins ; décidé après les bancs B1 à B3 | P3c (lot « réseau ») | B1, B2, B3 ; B4 pour la perte de la boîte min/max contre le réseau | IMG R1 ; DEC-163 |
| T-RND-43 | MUST | Vitesse universelle (vecteurs écrits pour tous les pixels, avec delta de profondeur) et masques de réactivité, de translucidité et d'animation de pixel exposés à tous les agrandisseurs | P3 (`renderer.md`, `upscaling.md`) | bande passante en plus, mesurée | IMG R3 ; DEC-163 |
| T-RND-44 | MUST | Un seul contrat d'agrandisseur (entrées communes, identité de l'historique, bornes de fraction publiées, règle explicite de conflit) ; DLSS, FSR, XeSS et MetalFX en adaptateurs de modules éteints par défaut, choisis à la mesure, DLSS d'abord | P3 | B1, B2 : l'agrandisseur d'un fabricant est adopté s'il gagne à la mesure (DEC-130) | IMG R4 ; DEC-163, DEC-146 |
| T-RND-45 | SHOULD | Le réseau se compile en trois variantes de multiplication (produit scalaire empaqueté, matrices coopératives sous Vulkan, D3D12 et Metal), choisies par capacité lue ; chaque variante validée à chaque contrôle sans le matériel | P2 (capacités), P3c | B3 produit scalaire contre matrices ; hors Metal « conçu sans être mesuré » | IMG R5 ; DEC-142 |
| T-RND-46 | SHOULD | Entraînement et données à nous : chaque scène rendue deux fois (petite résolution avec jitter, vecteurs et profondeur ; référence très suréchantillonnée), scènes à nous ou sous licence libre vérifiée, jamais des images d'autres jeux ; pertes L1 puis perceptuelle, entraînement conscient de la quantification ; GPU loué, le moment venu, sans priorité | P3c | B12 entraînement ; mesures FLIP, ColorVideoVDP, PSNR, LPIPS | IMG R6 ; DEC-163, DEC-165 |
| T-RND-47 | SHOULD | Chaîne finale : exposition par histogramme sur copies réduites, bloom pyramidal sans seuil avec pondération contre les points brillants, tonalité par table 3D portable avec une base neutre à nous et deux courbes prêtes (dont une adaptée à la crête de l'écran), bruit de lissage après l'agrandisseur ; exposition, bloom et tonalité actifs d'office | P3c (`image-finale.md`) | B6 chaîne finale, B8 bloom, B9 exposition ; budget de 0,8 ms à valider | IMG R8 ; DEC-163 |
| T-RND-48 | SHOULD | Flou de mouvement par tuiles, profondeur de champ, grain et éclats d'objectif : modules éteints par défaut, coût nul éteint, coût publié par palier ; aucun effet de style dans l'historique | P3c | B6 ; B7 « place de la profondeur de champ » (avant ou après l'agrandisseur) | IMG R8 ; DEC-163, DEC-101 |
| T-RND-49 | SHOULD | Résolution dynamique à tailles d'entrée dynamiques, sans réallouer, avec horodatages GPU, bornes publiées, hystérésis et garde-fou 120 (si le coût dépasse le budget deux images de suite, la résolution baisse sans remise à zéro de l'historique) | P3 | B11 résolution dynamique : oscillation et dépassements | IMG R9 |
| T-RND-50 | MUST | Scène immobile à coût quasi nul : l'historique converge puis se fige (jitter figé, passes sautées) ; réveil dès qu'un pixel bouge, qu'une lumière change ou que l'exposition dérive | P3 (D16) | B5 scène immobile : ms et énergie | IMG R10 |

### Assets et streaming

| Id | Niveau | Technique | Chantier | Mesure | Source |
|----|:---:|-----------|:---:|--------|--------|
| T-IO-3 | MUST | Identité d'asset indépendante du chemin (128 bits aléatoires en fichier d'accompagnement, index reconstruit, liens par identifiant, collision testée à la création) ; la forme exacte se tranche avec l'architecte de P4 avant que `scene.md` ne fige les liens | P1, P4 | test de collision et de reconstruction de l'index | AST 1 ; DEC-145 |
| T-IO-4 | MUST | Cuisson hermétique vérifiée : empreinte BLAKE3 sur sources, réglages canonisés, plateforme et code du cuiseur ; toute lecture non déclarée est une erreur ; résultat identique sur ARM et x86-64 | P4 | `prep-cuisson-cache` : débit BLAKE3, recuisson après un réglage, déterminisme ARM/x86-64 | AST 2 |
| T-IO-5 | SHOULD | Cache de cuisson à deux niveaux : local, et partagé par un petit protocole HTTP à nous (stockage par contenu et carte d'actions) rempli par la CI, compatible plus tard avec les serveurs du commerce | P4 | `prep-cuisson-cache` : taux de succès du cache | AST 3 ; DEC-167 |
| T-IO-6 | MUST | Conteneur à blocs de 64 Kio, un codec par bloc (aucun, LZ4, zstd, GDeflate), sans Oodle ; `zerocopy` pour les structures chaudes, `rkyv` validé pour les riches ; un seul conteneur pour textures, géométrie et sons ; place réservée au codec neuronal (voir T-RND-14) | P4 | `prep-codecs-blocs` et `prep-conteneur-structures` | AST 4 ; DEC-167 |
| T-IO-7 | MUST | Textures natives par plateforme (BC ou ASTC) avec RDO réglé par codec ; format universel Basis seulement pour le web ; encodeurs sous licence admise (astc-encoder, ISPC forké ou `intel_tex_2`, Basis) | P4, P8b | `prep-textures-qualite` : taille disque et erreur FLIP et PSNR à qualité égale | AST 5 ; DEC-167 |
| T-IO-8 | MUST | Interface de lecture unique (file profonde, priorités, annulation) remplie par DirectStorage, Metal IO ou io_uring, avec repli sur fil et `pread` ; tout `unsafe` en crate-frontière, après la recherche d'une dépendance qui le porte (DEC-083) | P2 (interface de fichiers de la plateforme), P4 | `prep-es-lecture` : profondeur 1 à 64, blocs de 16, 64 et 256 Kio, lectures pendant le rendu à 120 Hz ; DirectStorage et io_uring « conçus sans être mesurés » | AST 7 ; DEC-083 |
| T-IO-9 | MUST | Gestionnaire de résidence unique (textures, pages, géométrie, sons) à budget en millisecondes ; texture virtuelle à deux chemins dès P4 : éparse matérielle là où elle existe, table logicielle ailleurs | P2 (capacités), P4, P6, P6c | `prep-eparse-contre-table` ; `prep-streaming-coupure` : 99,9e centile du temps d'image à 120 Hz, streaming allumé et éteint | AST 8 ; DEC-167, DEC-142 |
| T-IO-10 | SHOULD | Rétroaction d'échantillonnage à coût nul au repos, mixte (matériel et shader), racines résidentes, aucune perte silencieuse ; les brevets du texturage éparse et du retour d'échantillonnage sont lus avant de valider ce morceau | P4 | `prep-retroaction` : coût GPU et CPU, retard en images, coût au repos | AST 9 ; DEC-167 |
| T-IO-11 | SHOULD | Rechargement à chaud par poignées et permutation à la frontière d'image, contrôle par empreinte, libération par compte d'images GPU ; liste de pipelines écrite au cook | P4 | `prep-rechargement` : délai « fichier enregistré → écran », aucun blocage d'image | AST 10 |

### PNJ, navigation et foules

| Id | Niveau | Technique | Chantier | Mesure | Source |
|----|:---:|-----------|:---:|--------|--------|
| T-IA-1 | MUST | Budget de temps d'IA par pas, réglable, sans cible fixe de nombre de PNJ : un marché de quatre niveaux de détail d'IA décide, jamais la seule distance ; au-delà du budget les PNJ passent à un niveau plus simple, le pas ne ralentit jamais ; le temps d'IA est mesuré et visible ; le nombre monte avec la machine | P6d | `bench/foule-120` : temps par pas et 99e centile, avec et sans marché de budget (budget de l'ordre d'une milliseconde, fixé par banc) | PNJ 10.2 ; DEC-171 |
| T-IA-2 | MUST | Décision étalée à 5-20 Hz au-dessus d'un mouvement à 120 Hz ; plafond de temps d'IA par pas | P6d | `bench/foule-120` | PNJ 10.3 ; DEC-171 |
| T-IA-3 | SHOULD | Pile de décision à trois étages, tous en données Rust et sans script : emplois du temps (foule), arbre plat avec utilité (PNJ proches), planificateur hiérarchique (héros) | P6d (`decision-et-perception.md`) | `bench/pnj-decision` : décisions par seconde et par cœur, zéro allocation prouvée | PNJ 10.4 |
| T-IA-4 | MUST | Navigation en tuiles du monde : `rerecast`, `polyanya` mesurés d'abord, les nôtres écrits s'ils perdent (licences vérifiées contre `deny.toml`) ; tuiles locales en `f32`, clé de contenu, génération de fond, chemins hiérarchiques et asynchrones ; tuiles cuites avec le monde | P6d (`navigation.md`), P4, P6 | `bench/nav-generation`, `bench/nav-chemins`, `bench/nav-mise-a-jour` | PNJ 10.5 ; DEC-172 |
| T-IA-5 | SHOULD | Évitement ORCA à nous à trois niveaux, formes en capsule ou rectangle ; chemin GPU écrit, son déclenchement attend la relecture des brevets ; `dodgy_2d` et RVO2 comme comparateurs | P6d (`foules-et-detail-ia.md`) | `bench/evitement` : pas par seconde, oscillations, collisions résiduelles ; GPU « conçu sans être mesuré » hors machine adaptée | PNJ 10.6 ; DEC-172 |
| T-IA-6 | SHOULD | Liens à état (portes, ascenseurs, sauts, grimpes) : un état est un drapeau de coût, jamais une regénération de tuile | P6d | `bench/nav-mise-a-jour` : effet sur un PNJ qui marche | PNJ 10.7 |
| T-IA-7 | SHOULD | Perception en lots à budget (rayons groupés), ouïe par événements et graphe de zones partagé avec l'audio, délai de réaction réglable | P6d, P5, P6b | `bench/perception` : rayons par pas, retard de détection | PNJ 10.8 |
| T-IA-8 | MUST | L'IA des PNJ est un système d'autorité (DEC-136) : graine par entité, état compact dans la photo du monde, foule ambiante répliquée par graine, pertinence sur l'index de cases ; déterminisme « même binaire, même machine » par défaut, bit à bit partout seulement à la demande du projet | P1 (amendements), P6d, P9 | `bench/pnj-photo` : 10 000 et 100 000 PNJ, avec et sans niveaux 2 et 3 | PNJ 10.9 ; DEC-172 |
| T-IA-9 | NICE | PNJ à modèle de langage : module facultatif éteint par défaut ; l'IA classique décide, le modèle propose, le résultat est enregistré ; interface conçue en P6d, mise en œuvre après P8c | P6d (`pnj-langage.md`), P8c | `bench/pnj-langage` : latence, débit, mémoire vidéo prise, perte d'images au rendu | PNJ 10.10 ; DEC-172 |
| T-IA-10 | SHOULD | Outils de débogage de l'IA : trace de décision, défilement par la photo, superpositions dans l'éditeur (maillage, chemins, cônes, niveaux) et test par scénarios | P6d, P8 | test de rejeu d'une trace | PNJ 3.12, 11 |

### À ne pas faire

Lignes de conception : ce que les décisions et la lecture des brevets interdisent d'écrire.
Les brevets sont lus dans leurs textes publics : ce n'est pas un avis juridique. Un conseil en
propriété industrielle relit la quinzaine de brevets relevés avant toute sortie commerciale
(DEC-163, DEC-167) ; la recherche de brevets reste à finir là où les études disent
« non tranché ».

| Id | Technique écartée | Chantier | Pourquoi | Source |
|----|-------------------|:---:|----------|--------|
| T-NON-1 | La famille ReSTIR et tout réservoir de choix de lumière gardé d'un pixel, d'une case ou d'une image à l'autre, y compris dans les ombres ; le cache neuronal de lumière et les kits fermés de NVIDIA | P3, P3c, P10 | brevets accordés et actifs ; on fait mieux par l'arbre de lumières, des caches de lumière en espace monde, les sondes, les passes à l'écran et notre filtre | DEC-149 ; BRE 7 |
| T-NON-2 | Tirage de lumières à deux étages avec un lot tiré par cellule puis un tirage dans ce lot (la forme décrite par HypeHype) | P3 | à contourner : listes déterministes par tuile ou par grappe (perte définie à la limite), ou arbre de lumières, puis un seul tirage par pixel à bruit bleu stratifié ; le filtre dans le temps accumule la couleur, jamais le choix ; culling stochastique avant le tirage pour les téléphones d'entrée | BRE 7.3 ; DEC-167 |
| T-NON-3 | Peau : profil normalisé à deux exponentielles (Disney, US 9,659,404, jusqu'en 2035) ; somme de gaussiennes (NVIDIA, US 8,064,726, jusqu'en 2030) ; échantillonnage par inverse de répartition | P3d | méthode à nous : noyau tabulé ajusté sur mesures, positions fixes ; module éteint par défaut jusqu'à l'avis d'un conseil ; le contournement n'est pas sûr, seul un conseil le dit | DEC-166 ; BRE 5.4 |
| T-NON-4 | Génération d'images : vecteurs « vers l'avant » ; deux masques binaires (occlusion et dés-occlusion) à poids imposés ; poids qui ne dépendent que du temps ; agrandissement des régions d'avant-plan ; vecteurs pris à l'encodeur vidéo du GPU ; réseau de flux optique appris ; décalage de position avec remplissage avant avis | P2, P3 | brevets actifs (NVIDIA, Meta, Valve, Microsoft) ; voie à nous : vecteurs « vers l'arrière » du jeu, un indice de confiance continu par pixel, poids venus de la confiance et de l'erreur de reprojection ; module éteint par défaut ; pas de génération à nous avant les bancs et la lecture des brevets | DEC-163, DEC-167 ; BRE 3.5 |
| T-NON-5 | Anti-crénelage temporel et agrandisseur : rejet d'historique par moyenne ± écart-type ; tampon de vecteurs basse résolution recalés par le jitter | P3, P3c | brevets NVIDIA actifs (US 10,116,916 et US 12,657,655) ; rejet par boîte min/max, tests de profondeur et de vitesse, jugement du réseau ; relecture par un conseil avant la sortie commerciale | DEC-163 ; IMG R2 |
| T-NON-6 | Transparence en trame par pointillés (US 8,633,948) | P3c | brevet actif jusqu'en 2030 ; ce n'est pas notre voie ; WBOIT, MBOIT et transparence adaptative à voxels sont « libres » à titre provisoire | BRE 6.3 |
| T-NON-7 | Ombres : SIGMA (licence) ; ombres hybrides qui gardent un choix entre pixels ; cartes à pages, cache d'ombres, cascades et débruiteurs d'ombre écrits sans que les brevets non tranchés aient été lus | P3c, P10 | un conseil en brevets relit les techniques d'ombre avant le design de P10 | DEC-161 ; BRE 4.3 |
| T-NON-8 | GPU : chemin maison en logiciel pour le réordonnancement d'appels de rayons, les micro-cartes d'opacité et les graphes de travail (l'usage par l'API seule est libre) ; graphes de travail comme cœur du moteur ; objets de shader comme chemin principal ; images alternées sur deux GPU ; Rust-GPU comme langage par défaut | P2, P3, P10 | non portables, plus lents hors d'un fabricant, ou brevets non lus | GPU 3.3 ; BRE 8.4 ; DEC-158 |
| T-NON-9 | Assets : Oodle ; décodeur audio sous licence MPL (`symphonia`) sans exception à DEC-061 ; compression neuronale « à l'échantillon » avant banc et lecture des brevets ; kits neuronaux fermés | P4, P6b | licences hors liste blanche ; brevets du neuronal à lire d'abord | DEC-167 ; AST 6 |
| T-NON-10 | Outils fermés de latence (Reflex, Anti-Lag 2, XeLL) liés au moteur ; génération d'images comptée dans C-10 ; capteur ou outil du commerce pour la latence de bout en bout | P2 | DEC-156 (par le pilote seulement), DEC-155 (images rendues seules), DEC-157 (marqueurs du moteur seuls pour l'instant) | DEC-155, DEC-156, DEC-157 |
| T-NON-11 | Ordonnanceur : changer Chase–Lev, la plage coupée ; fibres ; files à blocs (BWoS) ; battement par thread, sauf décision d'un banc élargi ; une fonction absente parce qu'une machine ne la porte pas | P1 | éviter une complexité sans gain ; DEC-142 | ORDO 10 |
| T-NON-12 | Matières : matières neuronales comme chemin principal ; extension d'un seul fabricant pour les cheveux comme chemin principal ; cartes de cheveux seules à la place des brins ; approximations de cheveux d'Unreal reprises | P3d | un seul fabricant, ou insuffisant pour « le plus beau jeu » | MAT 3.4 ; DEC-149, DEC-162 |
| T-NON-13 | PNJ : pipeline « transcription vers réseau de tâches puis directeur » ; regénération de tuile de navigation comme réponse à l'état d'un lien ; déclenchement du chemin GPU de foule avant relecture | P6d | brevets relevés (Bitpart AI US 12,403,402, Disney US 10,702,778, AMD US 8,810,590) ; un conseil en brevets les relit avant le design de P6d | DEC-172 ; PNJ 4 |

### Lignes existantes amendées en place par ce tour

| Domaine | Lignes | Décisions |
|---------|--------|-----------|
| CPU, build | T-CPU-3, T-CPU-4, T-CPU-7, T-BUILD-2 | DEC-153, DEC-154 |
| Couche GPU | T-GPU-1, T-GPU-2, T-GPU-3, T-GPU-4, T-GPU-5, T-GPU-7, T-GPU-8 | DEC-158 |
| Présentation et latence | T-LAT-1, T-LAT-2, T-LAT-3, T-LAT-4, T-LAT-5 | DEC-156, DEC-158 |
| Rendu | T-RND-1, T-RND-2, T-RND-3, T-RND-4, T-RND-5, T-RND-7, T-RND-8, T-RND-9, T-RND-11, T-RND-13, T-RND-14, T-RND-15, T-RND-16, T-RND-17 | DEC-149, DEC-155, DEC-158, DEC-160 à DEC-163, DEC-167 |
| Assets | T-IO-1, T-IO-2 | DEC-167 |

## État de l'art à chaque design (DEC-070)

Une liste écrite un jour vieillit. **Chaque design** comporte donc un **état de l'art à sa
date**, dans sa section « Techniques appliquées » (confirmé par le mainteneur le
2026-11-16 : tous les designs, pas seulement ceux du rendu). Un design que le sujet ne
concerne pas écrit « sans objet » et la raison. L'état de l'art dit :

- les publications et présentations récentes du domaine, la documentation à jour des
  constructeurs et de l'API graphique, les versions courantes des outils imposés ;
- ce que chaque technique plus récente apporterait ici, en images par seconde ou en
  qualité d'image, et ce qu'elle coûte ;
- ce que le design en retient, avec la mesure qui le justifie ou le banc qui le montrera.

Les sources sont citées. Une technique plus récente et meilleure que celle de cette page,
écartée sans mesure ni raison, est un écart de design. Une technique retenue reçoit un
identifiant : l'architecte propose l'identifiant et la ligne dans son design ; une fois le
design validé, la ligne est ajoutée à cette page, à la demande du mainteneur.

Les lectures se font dans des sources publiques. Rien n'y change pour Unreal : ce qu'on y
a lu reste une base d'étude, et aucune technique n'entre sous un nom ou une forme qui en
vient (règle n°1).

## Mesurer avant la porte

Un design qui choisit par la mesure ne fait écrire aucun code du moteur avant sa
validation. Deux voies, et deux seulement :

| Voie | Quand | Qui, où |
|------|-------|---------|
| **Banc préparatoire** | la mesure ne porte que sur des bibliothèques tierces ou des appels de la plateforme : deux bibliothèques candidates, une capacité du GPU | un agent de mesures l'écrit dans `bench/`, à la demande de l'architecte ; il ne contient aucune logique du moteur et n'entre dans aucune crate ; un seul banc à la fois |
| **Banc annoncé** | la mesure demande du code du moteur | le design écrit le banc qui la montrera ; le choix est confirmé après l'implémentation, et changé par amendement s'il le faut |

L'architecte n'écrit pas de code. Un banc préparatoire reste soumis au contrôle de
conformité : ni nom d'Unreal, ni `unsafe`. *Règle proposée par un agent le 2026-11-16,
confirmée par le mainteneur le même jour (DEC-088).*

## Trillion3D

Les techniques de Trillion3D ne sont pas listées ici : ce sont des notions, décrites
dans `docs/references/`. Le moteur natif vise plus haut ; chaque design dit ce qu'il en a
appris (`11-trillion3d.md`).

## Usage dans un design

La section « Techniques appliquées » liste **toutes** les techniques dont le chantier est
celui du design, plus celles des autres chantiers qu'il prépare. Pour chacune : appliquée
ou non, comment, et son statut. Elle contient aussi la table « État de l'art » (DEC-070).
Elle est suivie de la table « Notions tirées de Trillion3D » quand le design a des études
à lire. Une technique MUST du chantier absente de la première
version est un écart déclaré, jamais un oubli.
