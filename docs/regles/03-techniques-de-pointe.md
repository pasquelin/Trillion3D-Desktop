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
| T-RND-4 | MUST | Éclairage clusterisé (milliers de lumières) (amendé, DEC-149, DEC-162, DEC-167, DEC-202) : une grille de lumières unique (opaque, translucide, décalques, brouillard, particules et lumières d'effets), un arbre de lumières au-delà d'un seuil, un tirage par pixel sans aucun réservoir conservé (B-lum) | P3 | M |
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
| T-RND-17 | SHOULD | Transparence indépendante de l'ordre de dessin (amendé, DEC-162, DEC-199) : transparence sans ordre à voxels adaptatifs en chemin principal, unifiée avec le brouillard local, **écrite seulement après la lecture du brevet d'Activision par le conseil (T-NON-34)** ; WBOIT en repli, prêt dès le départ et seul chemin en attendant l'avis ; choix après le banc B7 | P3c | M |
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
  foules), `T-PHY` (physique), `T-ANI` (animation), `T-FILM`, `T-CAO`, `T-PV` et `T-XR` (usages hors jeu : cinéma et vidéo, architecture et industrie, production virtuelle, réalité virtuelle et augmentée), `T-AUD` (audio), `T-UI` (interface en jeu), `T-MON` (grands mondes), `T-EFX` (effets visuels) et `T-NON` (à ne pas faire). `T-DOC-1` à `T-DOC-4` sont réservés aux lignes que `scene.md` propose pour sa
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
| PHY | `etude-physique.md` |
| ANI | `etude-animation.md` |
| HJ | `etude-usages-hors-jeu.md` |
| AUD | `etude-audio.md` |
| IHM | `etude-interface-jeu.md` |
| MON | `etude-monde-ouvert.md` |
| EFX | `etude-effets-visuels.md` |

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
| T-RND-27 | SHOULD | Décalques à grappes (amendé, DEC-199) : un seul empaquetage sur **un seul niveau de grille**, jamais de subdivision hiérarchique de la vue (T-NON-33), plafond par cellule ; brouillard local sur le volume partagé avec la transparence | P3, P3c | B9 : 10 à 1 000 décalques ; ms, plafond par cellule | MAT 8 |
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

### Physique

| Id | Niveau | Technique | Chantier | Mesure | Source |
|----|:---:|-----------|:---:|--------|--------|
| T-PHY-1 | MUST | Le moteur physique se choisit par un banc avant le design de P5 : Rapier, Box3D, Jolt et PhysX, sur nos scènes, la voie en Rust sûr d'abord ; écrire le nôtre reste ouvert si tous perdent ; une voie hors Rust passe par une crate-frontière, après la recherche de DEC-083 | P5 | `prep-physique-moteurs` : empilements, milliers de corps actifs, grand monde figé (10⁵ à 2·10⁶ statiques), ragdolls, requêtes, détection continue, montée de 1 à N cœurs | PHY 2.1, 2.7 ; DEC-175 |
| T-PHY-2 | MUST | Un pas de physique par image à 120 Hz, un sous-pas par défaut, sous-pas réglables par îlot, démarrage à chaud, détection continue par corps ; budget de physique en millisecondes tenu par des réglages qui dégradent doucement ; mode de pas variable borné pour l'éditeur seulement | P5, P1 (`frame.md`) | `prep-physique-solveur` (piles, chaînes, grands rapports de masse, 60 et 120 Hz) et `prep-physique-continu` | PHY 2.2, 2.4, 8 R3 ; DEC-176 |
| T-PHY-3 | MUST | Arbres statiques par cellule du monde, construits en arrière-plan, ajout par lots ; positions locales `f32` dans la cellule, `f64` pour le monde | P5, P6, P4 | `prep-physique-statique` (10⁵, 10⁶, 2·10⁶ statiques) et `prep-physique-cellules` (précision à 10, 100, 1 000 km) | PHY 2.3, 8 R4 ; DEC-176, DEC-154 |
| T-PHY-4 | MUST | Sommeil par îlot, à coût nul à chaque étage (solveur, copie vers l'ECS, arbre dynamique), prouvé par un test (D16) | P5 | `prep-physique-sommeil` : coût d'un monde endormi de 10⁶ corps, étage par étage | PHY 2.5, 8 R5 |
| T-PHY-5 | MUST | Parallélisme par les seules tâches de l'ordonnanceur ; tâches regroupées par domaine de cache ; plusieurs mondes ou cellules au-delà de 16 cœurs ; aucun nombre de cœurs supposé | P5, P1 (`ordonnanceur.md`) | `prep-physique-scaling` : 1 à N cœurs, un monde contre plusieurs cellules | PHY 2.7, 6 ; DEC-148 |
| T-PHY-6 | MUST | Photo complète du monde physique sans état caché, pour le retour en arrière ; hash d'état par pas, comparé en CI entre x86-64 et arm64 ; resimulation limitée aux îlots touchés | P1, P5, P9 | `prep-physique-retour` (photo, restauration, resimulation de 6 pas, 100 à 10 000 corps actifs) | PHY 2.6, 8 R6 ; DEC-136 |
| T-PHY-7 | SHOULD | Déterminisme « même binaire, même machine » par défaut ; identité entre architectures en option du projet (coût annoncé d'environ 8 %, à mesurer) | P5, P9 | `prep-physique-determinisme` : hash par pas, x86-64 et arm64, avec et sans l'option | PHY 2.6 ; DEC-176 |
| T-PHY-8 | MUST | Physique de jeu sur processeur, identique pour tous les joueurs ; aucun corps rigide de jeu sur GPU | P5 | test de rejeu ; `prep-physique-determinisme` | PHY 2.8, 8 R7 ; DEC-174 |
| T-PHY-9 | MUST | Physique d'effets (tissu, cheveux, débris, fluides) sur GPU, sans retour vers le processeur ; chaque effet a deux versions et passe par le répartiteur (DEC-173) ; repli processeur à budget réduit, visible | P2, P5, P6b | `prep-physique-effets-gpu` : GPU contre processeur, avec et sans relecture ; GPU « conçu sans être mesuré » hors machine adaptée | PHY 2.8, 2.12 ; DEC-174, DEC-173 |
| T-PHY-10 | MUST | Requêtes de scène en lots (rayons, formes, lancers) sur un instantané versionné publié à la fin du pas, sans verrou, avec un budget en rayons par image ; une seule porte pour la perception des PNJ, le contrôleur, les roues et le tissu | P5, P6d | `prep-physique-requetes` : rayons par ms et par cœur, instantané contre verrou | PHY 2.15, 8 R8 |
| T-PHY-11 | MUST | Contrôleur de personnage léger écrit par nous en Rust (lancer de capsule plus résolution de plans), groupable pour les foules de P6d | P5, P6d | `prep-physique-personnages` : capsules par ms (le nôtre, Jolt, Rapier) | PHY 2.9, 8 R9 ; DEC-176 |
| T-PHY-12 | SHOULD | Véhicules à lancers de formes, avec sous-pas et un modèle de pneu ; module livré en P5, éteint par défaut | P5 | `prep-physique-vehicules` : stabilité à haute vitesse, temps par véhicule | PHY 2.10 ; DEC-176 |
| T-PHY-13 | SHOULD | Destruction préfracturée avec graphe de support, plus fracture limitée à l'exécution ; débris à budget ; événements et graine pour le réseau ; module ; graphes cuits par P4 | P5, P4, P9 | `prep-physique-destruction` : morceaux par ms, mur de 1 000 morceaux | PHY 2.11 ; DEC-176 |
| T-PHY-14 | SHOULD | Flottaison par échantillons de la hauteur d'eau sous quelques points du corps (poussée et traînée) ; coût proportionnel aux seuls corps dans l'eau | P5, P6c | test de coût : monde sans eau contre monde plein de corps flottants | PHY 2.13 |
| T-PHY-15 | SHOULD | Ragdoll actif : moteurs à ressort amorti, interface « pose cible par articulation » sans copie par os, niveaux de détail de ragdoll, plafond de ragdolls actifs ; le contrôle appris reste un pari hors chemin critique | P5, P6b | `prep-physique-moteurs` (ragdolls avec moteurs actifs) ; `prep-anim-ik` | PHY 2.14 ; ANI 3.6 |
| T-PHY-16 | SHOULD | Enregistrement du monde physique (état et entrées par pas) relisible dans l'éditeur, pas à pas et en arrière ; affichage de débogage (formes, contacts, îlots, couleur « endormi ») commun avec P3b ; tout se pilote par commande | P3b, P5, P8 | test de rejeu d'un enregistrement | PHY 2.16 |

### Animation

| Id | Niveau | Technique | Chantier | Mesure | Source |
|----|:---:|-----------|:---:|--------|--------|
| T-ANI-1 | MUST | Format de clips compressés écrit par nous en Rust, erreur mesurée à la distance d'un sommet de la peau ; ACL (MIT) sert d'étalon de banc, jamais de dépendance ; cuit par P4 | P4, P6b | `prep-anim-codec` : rapport de compression, erreur au 99e centile, µs par pose, contre ACL | ANI 3.1, R1 ; DEC-179 |
| T-ANI-2 | MUST | Évaluation par lots en SoA et SIMD, graphe d'animation compilé en tableaux, inertialisation par défaut ; zéro allocation prouvée | P6b | `prep-anim-eval-lots` (1 à 1 000 personnages, 1 à N cœurs) et `prep-anim-melange` | ANI 3.2, R2 |
| T-ANI-3 | MUST | Un seul format de clip et de pose du héros à la foule | P6b, P6d | `prep-foule-anim` | ANI 5, R8 ; DEC-180 |
| T-ANI-4 | SHOULD | Motion matching classique en module pour les personnages principaux, recherche étalée à 5-20 Hz, sans variété de phases (voir T-NON-16) | P6b | `prep-mm-recherche` : arbre kd, SIMD exhaustif, GPU ; base d'une heure à 30 Hz ; µs et mémoire par personnage | ANI 3.3, R3 ; DEC-180 |
| T-ANI-5 | NICE | Modèles appris (Learned Motion Matching, diffusion, flux) en modules éteints, après P8c, sur des données admises par DEC-178 ; jamais une dépendance fermée | P8c, P6b | `prep-anim-appris` (comparateur) | ANI 3.4, R4 ; DEC-178, DEC-180 |
| T-ANI-6 | MUST | Solveurs de cinématique inverse écrits par nous ; verrouillage d'orteil par contacts de pied annotés au cook ; classe B (cosmétique, locale) | P6b, P5, P4 | `prep-anim-ik` : µs par solveur, glissement du pied en cm/s | ANI 3.5, R5 |
| T-ANI-7 | SHOULD | Ragdoll actif par moteurs avec mélange par os (voir T-PHY-15) ; boîtes de combat animées déterministes (classe A) et requêtes de sol en lots | P5, P6b | `prep-physique-moteurs` ; `prep-anim-identite` | ANI 3.6, R5 |
| T-ANI-8 | SHOULD | Visage : contrôles creux (FACS), correspondance ARKit et MediaPipe à l'import, visèmes cuits au cook par défaut ; interface de l'œil et du visage arrêtée avec P3d | P6b, P3d, P4 | `prep-face-morphs` : ms par visage à 50, 200, 800 morphs, GPU contre SIMD | ANI 3.7, R6 ; DEC-180 |
| T-ANI-9 | NICE | Voix vers visage appris, module éteint par défaut, jamais d'un seul fabricant comme chemin par défaut (voir T-NON-18) | P6b, P8c | `prep-face-morphs` ; test de qualité sur données admises | ANI 3.7 ; DEC-180 |
| T-ANI-10 | MUST | Déformation : skinning linéaire, quaternions duaux par région, os correctifs ; déformeur appris éteint | P6b, P3d | `prep-skin-qualite` : écart au maillage de référence en mm, LBS contre DQS | ANI 3.8, R7 |
| T-ANI-11 | MUST | Un seul chemin de skinning GPU, en calcul, pour toutes les passes : tampon persistant par plages, pose inchangée détectée et gratuite, chemin processeur écrit (serveurs, tests) ; passe déclarée au graphe de rendu ; vecteurs de mouvement par os | P2, P3, P6b | `prep-skin-gpu` : ms GPU par million de sommets, pose inchangée | ANI 3.9, R7 |
| T-ANI-12 | MUST | Foules évaluées sur GPU avec le format de clip des héros, quatre niveaux alignés sur ceux de l'IA (T-IA-1), déphasage par graine ; textures d'animation cuites seulement en repli | P6b, P6d | `bench/animation-foule` : ms GPU pour 1 000 puis 10 000 figurants, contre une texture d'animation cuite | ANI 3.10, R8 ; DEC-180 |
| T-ANI-13 | SHOULD | Reciblage entre squelettes fait au cook | P4, P6b | test d'écart de pose après reciblage | ANI 3.11, R8 |
| T-ANI-14 | MUST | Deux classes d'état d'animation inscrites dès P1 : classe A (autorité, identique entre machines : clip, temps, état, événements de jeu, boîtes de combat), classe B (cosmétique, locale : cinématique inverse, visage, foule, réseaux appris) ; aucune pose complète dans la photo ; test d'identité de la classe A entre x86-64 et ARM64 | P1, P6b, P9 | `prep-anim-identite` | ANI 3.12, R9 ; DEC-180, DEC-136 |
| T-ANI-15 | MUST | Budget d'animation en millisecondes lu par la boucle ; dégradation par niveaux avant tout ralentissement ; tâche « lot de personnages » avec version GPU déclarée (DEC-173) | P1, P6b | `prep-anim-budget` : le budget tient sous charge croissante, sans pic | ANI 5, 6 ; DEC-173 |
| T-ANI-16 | SHOULD | Outils de débogage d'animation dès le design : trace, diagnostic du motion matching, tampon de poses de classe A ; panneaux de coût dans l'éditeur | P6b, P8 | test de rejeu d'une trace | ANI 3.13, R10 |

### Usages hors jeu : cinéma et vidéo (T-FILM)

| Id | Niveau | Technique | Chantier | Mesure | Source |
|----|:---:|-----------|:---:|--------|--------|
| T-FILM-1 | MUST | Temps du cinéma posé dès P1 : cadence rationnelle (24000/1001), code temporel avec images sautées, horloge murale à côté de `Nanos`, source d'horloge extérieure | P1 | `prep-temps-rationnel` : coût par pas, images perdues sur 24 h, aller-retour du code temporel sur 10⁶ valeurs | HJ 4.4, 9, R1, R4 ; DEC-181 |
| T-FILM-2 | MUST | Mode d'horloge « image par image » : N sous-pas par image, aucun saut, aucune interpolation devinée, sortie fonction du numéro d'image ; extraction de la scène à un instant arbitraire du pas | P1, P3c, P6e | `prep-image-par-image` : empreinte de l'étage de sortie d'essai identique au bit près, aucun saut sur 10⁵ images | HJ 2.2, R2, R3 ; DEC-181 |
| T-FILM-3 | MUST | Séquenceur à pistes : temps en entiers (ticks) et cadence rationnelle de la séquence ; une piste vise une propriété par identité stable ; courbes à plusieurs interpolations et bords déclarés ; sous-séquences avec décalage et échelle ; plans avec caméra et surcharges ; pistes d'événements et de commandes datées sur le temps de la séquence | P1 (format), P6e | `prep-pistes` : ns par courbe pour 10⁵ courbes à 10 clés, erreur d'aller-retour du document | HJ 2.1, R5 ; DEC-181, DEC-182 |
| T-FILM-4 | SHOULD | Échange de montage et d'animation : OpenTimelineIO (Apache-2.0) en lecture et écriture, USD pour l'animation | P6e, P4 | test d'aller-retour sur des montages publics | HJ 2.1, 7 |
| T-FILM-5 | MUST | Rendu par accumulation : échantillons temporels dans l'obturateur et spatiaux sous le pixel, flou de mouvement et profondeur de champ exacts, repère de convergence contre l'image de référence (DEC-075) ; plancher sans débruiteur | P3c, P6e, P10 | `bench/film-accumulation` : erreur contre l'image de référence selon le nombre d'échantillons | HJ 2.2 ; DEC-182 |
| T-FILM-6 | SHOULD | Débruitage de film en option par Open Image Denoise (Apache-2.0, bibliothèque C++) : crate-frontière après la recherche de DEC-083 ; ou débruiteur à nous | P6e, P10 | erreur FLIP à nombre d'échantillons égal, avec et sans débruiteur | HJ 2.2, 7 ; DEC-083 |
| T-FILM-7 | MUST | Sorties d'image : EXR multicouche en 16 et 32 bits (crate `exr`, BSD-3-Clause), suites d'images | P6e | `bench/film-export` : débit d'écriture, lecture de relecture identique | HJ 2.3, R7 ; DEC-184 |
| T-FILM-8 | SHOULD | Sorties vidéo : AV1 (encodeur logiciel ou matériel du système), H.264 et H.265 par les codecs du système, jamais liés ; ProRes seulement par l'encodeur du système | P6e | `bench/film-export` : durée et débit par codec, taille à qualité égale | HJ 2.3, R7 ; DEC-184 |
| T-FILM-9 | MUST | Passes de composition (AOV) : profondeur, normales, vecteurs de mouvement, albédo, éclairage direct et indirect, ombre, identifiants d'objet et de matière, écrits depuis le visibility buffer ; ID par Cryptomatte | P3, P6e | `bench/film-passes` : coût GPU des passes à 4K | HJ 2.3, 10 ; DEC-182 |
| T-FILM-10 | MUST | Gestion des couleurs : espace colorimétrique déclarable sur chaque couleur dès P1 ; opérateurs (matrice, courbe, LUT) écrits en Rust, lecture des configurations OpenColorIO, ACES 2.0, HDR ; pas de dépendance C++ par défaut | P1, P2, P3c, P6e | test de conformité des transformations contre OpenColorIO ; `bench/film-couleur` | HJ 2.4, 9 ; DEC-181, DEC-155 |
| T-FILM-11 | SHOULD | File de rendu : travaux reprenables, annulables, avec progression (`render.job.*`) ; ferme de calcul sur les serveurs de P9b | P6e, P9b | `bench/film-ferme` : reprise après coupure, débit sur N nœuds | HJ 2.5 ; DEC-181, DEC-182 |
| T-FILM-12 | SHOULD | Caméra de cinéma physique : focale, ouverture, obturateur, sensibilité, mise au point, capteur, distorsion ; alignée sur les grandeurs d'OpenTrackIO | P3, P6e | test d'aller-retour des grandeurs d'une caméra suivie | HJ 3.5, 4.2 |

### Usages hors jeu : architecture et industrie (T-CAO)

| Id | Niveau | Technique | Chantier | Mesure | Source |
|----|:---:|-----------|:---:|--------|--------|
| T-CAO-1 | MUST | Import glTF 2.0 et OpenUSD en modules `gltf` et `usd` ; la licence TOSL 1.0 d'OpenUSD est admise (DEC-183), texte relu avec la première dépendance qui la porte | P4 | test d'import sur des scènes publiques ; `deny.toml` | HJ 3.1, 7 ; DEC-182, DEC-183 |
| T-CAO-2 | SHOULD | Import STEP (surfaces NURBS) et IFC 4.3 en modules `cao` et `bim` ; la crate de tessellation se choisit par banc, licence de chaque dépendance transitive lue contre `deny.toml` ; Open CASCADE est exclu | P4 | `prep-tessellation-cao` : durée, nombre de triangles à tolérance donnée, erreur de Hausdorff | HJ 3.1, 7, B5 ; DEC-182 |
| T-CAO-3 | MUST | Le cook garde la source exacte d'un objet de CAO et retessèle selon la distance de vue, avec le simplificateur et les niveaux de détail (DEC-146) | P4 | erreur de Hausdorff selon le niveau de détail | HJ 3.1 ; DEC-146, DEC-182 |
| T-CAO-4 | MUST | Grandes maquettes : un monde ne contient pas tout un document ; sous-arbre déclaré chargé à la demande, projection partielle ; instances pour les pièces répétées ; positions `f64` et rendu en `f32` relatif à la caméra | P1, P3, P6 | `prep-grande-maquette` : 10⁶ et 10⁷ entités en projection partielle, erreur de position à 10, 100, 6 400 km | HJ 3.2, R6 ; DEC-181 |
| T-CAO-5 | SHOULD | Métadonnées de BIM en composant libre `meta.properties` non projeté dans l'ECS sauf à la demande ; clé de la source (`source_key`) pour réimporter par différence | P1, P4, P11 | test de réimport sans doublon | HJ 3.3 |
| T-CAO-6 | SHOULD | Lecture de 3D Tiles 1.1 pour les très grands jeux de données (amendé, DEC-198) : lecteur écrit par nous en Rust, module `geo`, voir T-MON-18 ; cesium-native est refusé (T-NON-29) | P4, P6, P11 | `prep-grande-maquette`, `prep-monde-3dtiles` | HJ 3.1 ; DEC-198 |
| T-CAO-7 | SHOULD | Configurateurs : un changement de variante est une commande ; panneau de configuration et export de l'état choisi | P11 | test de bascule de variante sous budget | HJ 3.3 ; DEC-182 |
| T-CAO-8 | SHOULD | Jumeaux numériques : une valeur liée à une source externe (OPC UA, MQTT) est une liaison qui écrit une propriété adressable ; états datés, jamais confiance aveugle | P11 | `bench/jumeau-liaisons` : liaisons par seconde sans perte d'image | HJ 3.4 ; DEC-182 |
| T-CAO-9 | SHOULD | Rendu physiquement exact : unités photométriques (lumens, candelas, lux, nits) déclarables dès P1, profils IES (LM-63), ciel physique | P1, P3c, P10 | test de conformité des unités et d'un profil IES | HJ 3.5 |

### Usages hors jeu : production virtuelle et télévision (T-PV)

| Id | Niveau | Technique | Chantier | Mesure | Source |
|----|:---:|-----------|:---:|--------|--------|
| T-PV-1 | MUST | Projection hors axe pour chaque portion de mur, plusieurs vues par machine, frustum intérieur à pleine qualité et frustum extérieur à qualité réglable | P3, P9c | `bench/pv-frustum` : ms par vue, qualité intérieure et extérieure | HJ 4.1, R9 ; DEC-182 |
| T-PV-2 | MUST | Lecteur OpenTrackIO écrit en Rust sûr (UDP, JSON et CBOR, somme de contrôle, multicast) ; FreeD en second ; pose datée avec focale, mise au point, distorsion | P9c, P2 (entrées) | `prep-opentrackio` : paquets par seconde, perte, retard de la pose à l'image | HJ 4.2, R8 ; DEC-184 |
| T-PV-3 | MUST | Code temporel SMPTE ST 12-1 avec drop-frame, lecture et écriture de LTC en Rust sûr ; aucune bibliothèque LGPL | P1, P9c | aller-retour sur 10⁶ valeurs (voir T-FILM-1) ; décodage d'un signal LTC enregistré | HJ 4.4, R8 ; DEC-181 |
| T-PV-4 | MUST | Synchro de grappe en trois couches : horloge commune (PTP), pas daté sur cette horloge, barrière de présentation (matérielle si possible) ; sans matériel, repli visible et le retard est affiché | P9c, P2 | `prep-synchro-noeuds` : écart de départ des pas contre l'horloge commune, sans matériel de synchro | HJ 4.3, B7 ; DEC-142 |
| T-PV-5 | SHOULD | Genlock et framelock par le matériel (extensions de barrière de présentation, cartes de synchro) : module bloqué et visible sans le matériel | P9c, P2 | « conçu sans être mesuré » jusqu'à une machine qui les porte | HJ 4.3, R9 ; DEC-142 |
| T-PV-6 | SHOULD | Entrée et sortie NDI : kit chargé à l'exécution, jamais lié, module éteint par défaut ; mention de marque dans le manuel | P9c | `bench/pv-video-ip` : latence et débit d'une image 4K | HJ 4.5, R8 ; DEC-184 |
| T-PV-7 | SHOULD | Sortie SDI : un module par fabricant, chargé à l'exécution, éteint par défaut | P9c | « conçu sans être mesuré » | HJ 4.5, R9 ; DEC-184, DEC-142 |
| T-PV-8 | SHOULD | ST 2110 par Intel Media Transport Library (BSD-3-Clause) en crate-frontière après la recherche de DEC-083 ; repli par les sockets du noyau | P9c | « conçu sans être mesuré » ; essai d'un flux sur le noyau | HJ 4.5, 7 ; DEC-083 |
| T-PV-9 | SHOULD | Incrustation en direct : clé d'un fond uni ou clé externe (alpha fourni), sortie avec alpha (fill et key) | P3c, P9c | `bench/pv-incrustation` : ms GPU, qualité des bords | HJ 4.5 ; DEC-182 |
| T-PV-10 | NICE | Graphismes de diffusion (habillage, bandeaux) par l'interface en jeu de P6b, sortis avec alpha | P9c | essai de sortie avec alpha | HJ 4.5 |

### Usages hors jeu : réalité virtuelle et augmentée (T-XR)

| Id | Niveau | Technique | Chantier | Mesure | Source |
|----|:---:|-----------|:---:|--------|--------|
| T-XR-1 | MUST | Module `xr` : OpenXR 1.1 (crate `openxr`, API C : `unsafe` de frontière après la recherche de DEC-083), chaîne d'échange du runtime, boucle de pose pilotée par l'horloge extérieure ; « vues » au pluriel réservées dans le design de P2 | P2 | essai sur le simulateur du runtime ; « conçu sans être mesuré » sur casque | HJ 5.1, R4, R9 ; DEC-182 |
| T-XR-2 | MUST | Chemin visionOS écrit en même temps qu'OpenXR (Compositor Services, Metal), bloqué et visible sans l'appareil | P2 | « conçu sans être mesuré » | HJ 5.1 ; DEC-184, DEC-142 |
| T-XR-3 | MUST | Stéréo multivue : un seul tour de géométrie pour deux yeux (multivue, amplification de sommets, instanciation de vues) ; visibility buffer par vue ; culling et sommets mutualisés | P3 | `prep-stereo-multivue` : deux vues en un tour contre deux tours, ms par image | HJ 5.1, B8 ; DEC-182 |
| T-XR-4 | SHOULD | Rendu fovéal par la voie du matériel (densité de fragments, cadence de rastérisation variable, vues inset) et suivi du regard quand il existe ; relecture des brevets Intel et Meta avant le design | P3, P2 | `prep-stereo-multivue` (fovéation par cadence variable) | HJ 5.1, 6, B8 ; DEC-184 |
| T-XR-5 | SHOULD | Reprojection tardive de rotation seule (libre), éteinte par défaut tant que la reprojection à 6 degrés de liberté n'est pas tranchée (voir T-NON-4) | P2 | test de retard de pose entre prédiction et soumission | HJ 5.2 ; DEC-166, DEC-167 |
| T-XR-6 | MUST | Regard et mains : donnée sensible, jamais journalisée ni répliquée sans accord explicite | P2, P9 | test : aucun journal ni message de réplique ne contient ces données | HJ 5.1 ; DEC-184 |
| T-XR-7 | SHOULD | Latence d'un casque publiée de la pose prédite à la soumission, jamais comme « motion-to-photon » | P2 | marqueurs du moteur (DEC-157) | HJ 5.2 ; DEC-157 |
| T-XR-8 | SHOULD | Réalité augmentée sur téléphone : un module `ar` par plateforme derrière une interface commune (pose, plans, lumière, ancres) ; `unsafe` de frontière à étudier au design | P7, P8b | « conçu sans être mesuré » hors téléphone | HJ 5.3 ; DEC-182 |
| T-XR-9 | NICE | Passthrough (mélange des caméras du casque et du monde virtuel) | P2, P11 | à écrire avec le premier casque | HJ 5.1 |

### Audio (T-AUD)

| Id | Niveau | Technique | Chantier | Mesure | Source |
|----|:---:|-----------|:---:|--------|--------|
| T-AUD-1 | MUST | Mélangeur audio écrit par nous sur `cpal`, sans son option `realtime` ; ni kira ni Firewheel (leur dépendance `triple_buffer` est sous MPL-2.0) : on reprend leurs idées de graphe sans allocation, pas leur code | P6b | B-AUD-2 `prep-audio-rappel` : gigue du rappel, sous-alimentations et temps maximal d'un bloc, frame à pleine charge sur tous les cœurs à 120 images par seconde ; `rtsan` et compteur d'allocations en test | AUD 2.2, R1 ; DEC-185 |
| T-AUD-2 | MUST | Files sans attente un-à-un (`rtrb`) entre le jeu et le fil audio, dans les deux sens, pour de petites structures copiables ; l'audio ne détruit jamais ce qu'il a reçu ; la file est offerte par le socle | P1, P6b | test : aucune allocation ni verrou dans le rappel ; B-AUD-2 | AUD 2.2, R2 ; DEC-185 |
| T-AUD-3 | MUST | Rendu dans le rappel du périphérique, tout le lourd en fond avec tampon d'avance ; taille de bloc lue à l'ouverture, adaptée aux sous-alimentations, jamais figée ; un changement d'appareil en jeu ne coupe pas le moteur ; classe de fil temps réel déclarée à l'ordonnanceur ; dossier d'`unsafe` de la priorité temps réel écrit en P6b (DEC-083) ; « rappel contre fil séparé » tranché par le banc | P1, P6b | B-AUD-1 `bench/audio-latence` (de l'événement de jeu à l'échantillon remis, par taille de bloc, médiane, 95e centile, maximum), B-AUD-2, B-AUD-11 `prep-audio-appareils` ; x86-64, Android, consoles « conçus sans être mesurés » | AUD 2.1, 2.11, R3 ; DEC-185, DEC-083, DEC-148 |
| T-AUD-4 | MUST | Chaque commande sonore est datée (échantillon exact ou temps de séquence) ; l'horloge du périphérique fait foi et sert de source d'horloge extérieure ; la dérive avec l'horloge image se corrige sur le début des sons, jamais en rééchantillonnant en jeu ; durée de bloc en cadence rationnelle (suite 1602, 1601, 1602, 1601, 1602 à 30000/1001) | P1, P6b, P6e | B-AUD-10 `prep-audio-horloge` : dérive sur 24 h, échantillons perdus ou en trop, aller-retour du code temporel | AUD 2.15, R4, §4 ; DEC-185, DEC-181 |
| T-AUD-5 | MUST | Opus codec par défaut de la musique, des dialogues et de la voix en réseau ; PCM ou codec très court pour les impacts ; FLAC, WAV et Vorbis acceptés à l'import et recodés au cook ; décodeurs en Rust sûr dans un module `audio-codecs`, choisis par banc de conformité (vecteurs RFC 8251) : garder, corriger ou écrire le nôtre, jamais `symphonia` ; décodage hors du rappel ; segments audio dans le conteneur du cook | P4, P6b | B-AUD-5 `prep-audio-decodeurs` : conformité, débit, mémoire et bloc le plus lent contre la référence | AUD 2.3, R5 ; DEC-187, DEC-167, DEC-061 |
| T-AUD-6 | MUST | Spatial hybride : HRTF directe pour une trentaine de sources proches, ambisonique d'ordre 1 à 3 en champ commun avec rendu MagLS pour le reste, ordre choisi par l'écoute ; profils de HRTF ouverts et import de fichiers SOFA ; données de HRTF sous licence de données avec attribution (HUTUBS, SADIE II) après lecture des textes ; pas de personnalisation par photo ou mesure en première version | P6b | B-AUD-3 `prep-audio-voix` (coût par voix, voix à 50 % du budget du bloc), B-AUD-8 `prep-audio-ordre-ambisonique` (écoute à l'aveugle, hors machine) | AUD 2.4, R6 ; DEC-187 |
| T-AUD-7 | SHOULD | Objets de plateforme (Atmos, DTS:X, Windows Sonic, Apple) par les API du système, en modules qui s'allument seuls, sans SDK de Dolby ni de DTS ; le moteur garde son rendu HRTF et ambisonique pour tous ; consoles bloquées et visibles | P6b, P2 | « conçu sans être mesuré » hors plateforme concernée ; le spatial du système sous macOS se mesure ici | AUD 2.4, 2.11 ; DEC-187, DEC-142 |
| T-AUD-8 | MUST | Propagation en trois niveaux : graphe de zones et portails partagé avec les PNJ ; occlusion et diffraction par rayons groupés vers la physique ; réverbération FDN paramétrée par des rayons et des sondes cuites au cook ; cuisson des sondes sur GPU de fond ; ni simulation d'ondes ni codage paramétrique de champ d'ondes | P4, P5, P6b, P6d | B-AUD-6 `prep-audio-propagation` : rayons par seconde, latence de l'occlusion, FDN contre convolution en qualité (ABX) et en coût | AUD 2.5, R7 ; DEC-187 |
| T-AUD-9 | SHOULD | Audio sur GPU seulement pour ce qui tolère un bloc de retard ou hors temps réel (cuisson des sondes, queue de convolution longue, modal et granulaire massifs, rendu de cinéma), par la « version GPU déclarée » du répartiteur ; résultats par la file de retour, jamais relus dans la même frame ; mixage final, limiteur, sortie et décodage Opus restent sur CPU ; chemins à mémoire unifiée et séparée écrits | P2, P6b | B-AUD-7 `prep-audio-gpu` : lancement de noyau, 10⁶ modes, convolution longue, avec attente active ou par sommeil ; GPU séparé « conçu sans être mesuré » | AUD 2.13, R10 ; DEC-173, DEC-148 |
| T-AUD-10 | MUST | Milliers de voix : estimateur d'audibilité par émetteur hors du rappel (hystérésis) ; trois niveaux de voix (complète, légère, virtuelle) ; bus de zone pré-mixés pour les foules ; mélange SIMD des voix légères en tableaux séparés ; un son silencieux ne coûte qu'une entrée de liste ; budget de voix réglable par niveau de rendu, voix volées visibles par commande | P6b | B-AUD-3 ; B-AUD-4 `prep-audio-virtuel` : 10 000 émetteurs dont 40 audibles, CPU du rappel et du fond | AUD 2.6, R8 ; DEC-187 |
| T-AUD-11 | MUST | Mixage en données de projet : bus, instantanés, ducking, chaîne latérale évalués sur les niveaux mesurés du bloc précédent, sonie intégrée (ITU-R BS.1770) et limiteur à crête vraie en fin de chaîne ; cibles de sonie par plateforme en réglage (−24 LKFS console de salon, −18 portable, valeurs à relire) | P6b, P8 | test de sonie sur signaux de référence ; texte de Sony à relire avant le design | AUD 2.7, R9 ; DEC-186, DEC-187 |
| T-AUD-12 | MUST | Outils de conception sonore à nous, dans l'éditeur : éditeur de mixage, auditeur qui dit pourquoi un son est inaudible (rayons et voix virtuelles visibles), rechargement à chaud d'un son ou d'un bus, événements sonores en données ; jouer par événement nommé, jamais par fichier ; aucun pont vers Wwise ni FMOD | P8, P6b, P7 | test : l'auditeur donne la cause pour chacun de quatre cas (distance, occlusion, bus, voix volée) | AUD 2.12, R9, §7 ; DEC-186 |
| T-AUD-13 | SHOULD | Musique interactive : horloge musicale en échantillons dans le fil audio (tempo, mesure, temps) ; une transition est une commande datée (« à la prochaine mesure ») ; les couches sont des voix synchronisées démarrées à l'échantillon près | P6b | test d'alignement à l'échantillon sur 10⁴ transitions | AUD 2.8 ; DEC-185, DEC-181 |
| T-AUD-14 | MUST | Le son est de la présentation, jamais de l'autorité : événements de présentation datés au pas avec clé stable (entité, type, pas) ; clé déjà jouée : rien ; clé disparue après correction : fondu court ; l'audio lit la photo publiée par pas, n'écrit jamais dans l'état de jeu ; l'ouïe des PNJ passe par des événements de bruit dans le graphe de zones ; serveur dédié : module audio absent | P6b, P9, P6d | test de rattrapage : aucun double son ; mesure à l'écoute de `frame.effects.late_max_ms` (100 ms, au bord du seuil de détection) | AUD 2.14, §3, §4 ; DEC-185, T-IA-7 |
| T-AUD-15 | SHOULD | Rendu hors temps réel déterministe bit à bit : graphe sans dépendance au périphérique (source de blocs en entrée, récepteur en sortie), aléa semé par le pas, export multipiste par bus, code temporel LTC, IAMF | P6e | B-AUD-9 `prep-audio-hors-temps-reel` : débit en multiples du temps réel, identité bit à bit sur 1 h de son, 1 000 pistes | AUD 2.15, R10 ; DEC-181 |
| T-AUD-16 | SHOULD | « Mode repos » qui agrandit le bloc quand aucune voix n'est audible ; latence annoncée par le système (Bluetooth) lue et dite au-delà d'un seuil réglable | P6b | B-AUD-12 `prep-audio-repos` : réveils par seconde et énergie, avec et sans bloc agrandi ; sous Windows partagé, le changement de période peut être refusé | AUD 2.1, 2.11 ; DEC-187 |
| T-AUD-17 | SHOULD | Module `voice` éteint par défaut : Opus et RNNoise (BSD-3) en base, données d'entraînement de RNNoise relues, annulation d'écho à choisir ; la voix des autres joueurs suit le chemin spatial des sources du jeu ; canal dédié en P9b | P9b, P6b | essai d'aller-retour de voix ; banc d'écho à écrire au design | AUD 2.10 ; DEC-187 |
| T-AUD-18 | NICE | Synthèse procédurale : modale (impacts, glissements, roulements) avec paramètres cuits, granulaire pour les moteurs de véhicules, briques à nous ou `fundsp` (MIT ou Apache-2.0) ; le brevet US 12,243,510 se lit avant la synthèse de son de moteur | P6b, P4 | B-AUD-7 ; lecture du brevet par le conseil | AUD 2.9 ; DEC-187 |

### Interface en jeu (T-UI)

| Id | Niveau | Technique | Chantier | Mesure | Source |
|----|:---:|-----------|:---:|--------|--------|
| T-UI-1 | MUST | Arbre d'interface retenu dans l'ECS : relation parent-enfant de première classe (T-ECS-2), drapeaux sales par aspect (style, mise en page, texte, dessin, accessibilité), abonnements au suivi de changement par composant, jamais de sondage ; hors de la photo du monde ; le mode immédiat n'est qu'un module de débogage éteint (DEC-030) | P1 (`ecs`), P3b | `prep-ui-reactivite` : 10 000 liaisons dont 1 % changent, µs de propagation, zéro lecture à vide | IHM 2.1, R1 ; DEC-192 |
| T-UI-2 | MUST | Mise en page par Taffy derrière nos types, avec nos frontières de recalcul, coupée au repos ; comparée à une mise en page maison à arène avant de figer ; étape « interface » de la frame à budget en temps réglable, mises en forme et en page en tâches de fond | P3b, P1 (`frame`) | `prep-ui-mise-en-page` : 1 000, 10 000, 50 000 éléments, 0, 1 et 10 % modifiés ; budget de 1 ms pour 10 000 éléments à 1 % ; zéro allocation | IHM 2.2, R2, §5 ; DEC-192 |
| T-UI-3 | MUST | Pile de texte Parley (Fontique, HarfRust, Skrifa, ICU4X), mise en forme sur tâche de fond et mise en cache par contenu ; jeu minimal de polices livré, repli sur celles du système ; licence de chaque police validée par le mainteneur (`deny.toml` ne voit que les crates) | P3b, P4 | `prep-ui-ecritures` : arabe, hébreu, hindi, thaï, chinois, japonais, coréen, emoji, texte mélangé ; µs par 1 000 caractères ; exactitude contre une référence | IHM 2.3, R3 ; DEC-192 |
| T-UI-4 | MUST | Texte à deux chemins de rendu : atlas calé sur la grille de pixels pour le texte courant ; courbes exactes sur GPU (méthode Slug, brevet US 10,373,352 versé au domaine public le 2026-03-17, shaders écrits par nous d'après l'algorithme publié) pour les grandes tailles, les échelles fractionnaires, le monde 3D et la réalité virtuelle ; frontière fixée par le banc ; MSDF n'est pas le chemin par défaut | P3b, P3 | `prep-ui-texte` : netteté à 12, 14, 16, 24, 48 px et à 100, 150, 200 % d'échelle contre un rendu de référence, ms GPU pour 5 000 glyphes à 1080p et 4K, mémoire ; si les courbes seules suffisent, un seul chemin | IHM 2.4, R4 ; DEC-191 |
| T-UI-5 | MUST | Formes par instances en une passe, icônes comme glyphes ; interface composée à la résolution de l'écran, au blanc de papier (T-LAT-12), après la mise à l'échelle ; couche gardée (instances conservées ou texture d'interface) tranchée par banc | P3, P3b | `prep-ui-couche` : 1080p et 4K, HUD clairsemé et menu plein, énergie par image, ms GPU, écriture de mémoire | IHM 2.5, 2.10, R5, R9 ; DEC-192 |
| T-UI-6 | SHOULD | Vello en module facultatif, jamais sur le chemin du jeu : rendu CPU pour les captures et la CI sans carte graphique, GPU pour les panneaux vectoriels de l'éditeur | P3b, P8 | `prep-ui-vecteurs` : `vello_gpu`, `vello_cpu`, maillage en cache, courbes exactes, de 100 à 10 000 chemins | IHM 2.5, R5 ; DEC-192 |
| T-UI-7 | MUST | Accessibilité dans le modèle de données : sémantique de chaque élément, arbre AccessKit construit seulement quand une technologie d'assistance se connecte, portée de réglages « utilisateur » (taille de texte, contraste, daltonisme, réduction de mouvement, sous-titres) lue de la plateforme, minimums XAG 101 et 102 et Game Accessibility Guidelines comme valeurs par défaut, contrôles automatiques de contraste et de taille sur chaque écran | P1 (`reglages`), P2, P3b, P6b | `prep-ui-a11y` : 10 000 éléments, poussée complète, incrémentale, aucun client (coût zéro) ; test de contrôle XAG | IHM 2.8, R6, §5 ; DEC-192 |
| T-UI-8 | SHOULD | Lecteur d'écran intégré pour les consoles, écrit et bloqué visible jusqu'aux kits | P6b | « conçu sans être mesuré » | IHM 2.8, §4, R6 ; DEC-192, DEC-142 |
| T-UI-9 | MUST | Navigation à arêtes explicites puis spatiale, focus par joueur, saisie de texte (IME), tactile, manette ; chaque élément a un chemin stable et toute action, aide technique comprise, est une commande de l'espace `ui.*` (test de parité) ; interface en document à identifiants stables, clés de texte, jamais de chaîne en dur | P1 (`commandes`, `scene`), P2, P3b | test de déterminisme de la navigation spatiale et de l'ordre de focus ; test de parité des commandes ; iOS, Android, consoles « conçus sans être mesurés » | IHM 2.7, R7, §5 ; DEC-192 |
| T-UI-10 | SHOULD | Localisation par Fluent et ICU4X derrière nos types (MessageFormat 2 plus tard), mise en page « début/fin » pour les écritures de droite à gauche, pseudo-localisation en contrôle | P3b, P4 | test de pseudo-localisation sur chaque écran | IHM 2.9, R8 ; DEC-192 |
| T-UI-11 | MUST | Panneaux du monde à trois modes (texture rafraîchie seulement si sale, courbes directes, couche de compositeur en réalité virtuelle), coût nul au repos ; interface hors de la simulation | P6b, P3b | `prep-ui-monde` : 1, 16, 64 panneaux, immobiles et animés, scintillement en mouvement | IHM 2.11, 2.12, R10 ; DEC-192 |
| T-UI-12 | NICE | À l'export web, l'arbre d'interface se convertit en éléments de page avec ARIA ; aucun HTML dans le moteur natif | P8b | à étudier en P8b | IHM §4, §6 ; DEC-192 |

### Grands mondes (T-MON)

| Id | Niveau | Technique | Chantier | Mesure | Source |
|----|:---:|-----------|:---:|--------|--------|
| T-MON-1 | MUST | Clé de cellule entière hiérarchique (niveau, x, y, z) : 64 bits pour un monde de la taille de la Terre, 128 bits pour la plage complète, choisi à la compilation du jeu ; même type pour la clé de `group_by` (T-ECS-4) ; positions en `f64` absolues, sans origine mobile ; une seule conversion vers le repère relatif à la caméra, écrite dans `t3dd_math` | P1 (type), P6 | `prep-monde-cle` : 64 contre 128 bits, tableau contre table de hachage, 10⁶ cellules (recherche par seconde, mémoire, tri) | MON 2.1, 2.3, R1, §6 ; DEC-154, DEC-198 |
| T-MON-2 | MUST | Matrices en double sur CPU, une seule réduction vers `f32` relative à la caméra ; calculs GPU restés en repère monde (ombres lointaines, brouillard, océan) par décalage de cellule en entiers (T-RND-39) ; cas qui trahissent : reprojection temporelle, vecteurs de mouvement, ombres lointaines, décalques, particules ; trigonométrie et bruit calculés dans le repère de cellule | P3, P3c, P6 | `prep-monde-precision` : erreur en pixels et en mètres à 10, 100, 1 000, 6 400 km, avec et sans double-simple sur GPU | MON 2.3, R1 ; DEC-154, DEC-198 |
| T-MON-3 | SHOULD | Option d'origine flottante écrite pour les appareils modestes où `f64` coûte trop, mesurée avant d'être activée, éteinte par défaut | P6 | `prep-monde-precision` sur appareil modeste : « conçu sans être mesuré » | MON 2.3, R1 ; DEC-198, DEC-142 |
| T-MON-4 | MUST | Streaming par sources multiples (position, vitesse, cône), prédiction au rayon `v × L + r` avec `L` mesuré par type de disque, cellules voulues en fonction pure, file à priorité à budget en millisecondes, hystérésis, résidence unique ; dégradation en HLOD plutôt que gel | P6, P4 | `prep-monde-prediction` : taux de cellules en retard à 5, 55, 278 m/s sur profils NVMe, SATA, HDD, mobile, réseau | MON 2.2, R2 ; DEC-198 |
| T-MON-5 | MUST | Contenu d'une cellule en deux sortes : l'autorité (objets de jeu, physique statique, navigation) entre dans le monde simulé par un lot d'origine « cellule déterministe », rejoué par le retour en arrière comme une commande datée sans monter son plancher (chargement daté de DEC-169, cellule par cellule) ; la présentation (terrain visible, végétation, HLOD, eau) reste hors de la photo du monde ; événement « la cellule X, version H, entre au pas N » | P1 (origine de lot, clé), P6, P9 | test de rejeu : la cellule rechargée donne le même état ; `prep-monde-activation` | MON 2.1, §4, §7, R3 ; DEC-195, DEC-169 |
| T-MON-6 | MUST | Activation d'une cellule par lots de colonnes en parallèle, étalée sur plusieurs images, sans code par objet ni ramasse-miettes global ; descripteur léger de chaque cellule (limites, couches, empreinte, dépendances) dans un index en mémoire projetée ; couches activées par commande ; événements d'activation exposés à la navigation (T-IA-4) | P6, P4 | `prep-monde-activation` : cellules de 10³, 10⁴, 10⁵, 10⁶ entités, centile 99,9 du temps d'image à 120 Hz (visé : environ 1 ms par image) | MON 2.1, 2.2, §4 ; DEC-198 |
| T-MON-7 | MUST | Génération déterministe en deux étages : le lourd au cook (relief érodé, rivières, routes, villes), le léger sur GPU en jeu ; même graine, générateur aléatoire à compteur identique sur toutes les architectures (test de CI), clé de contenu des règles ; identité d'un objet généré = empreinte (graine, clé de cellule, règle, index) ; ce qui entre dans l'autorité est cuit ou généré sur CPU de façon déterministe | P1 (générateur), P4, P6, P6c | `prep-monde-genese` : identité bit à bit x86-64 et arm64 pour la part « autorité », temps par km² au cook et sur GPU ; `prep-monde-cook` : 100 km², entier et incrémental | MON 2.4, R4, §5, §6 ; DEC-196, T-ECS-6 |
| T-MON-8 | SHOULD | Placement de détail (herbe, cailloux), érosion de rafraîchissement local, FFT d'océan, déformation locale, carte de vent et remplissage des tuiles de hauteur sur GPU quand il a du temps libre : tout ce qui n'a pas d'effet sur l'autorité est présentation ; chemin CPU identique entre machines pour le reste | P6, P6c | `prep-monde-genese` ; mémoire unifiée et séparée écrites | MON §5 ; DEC-173, DEC-196 |
| T-MON-9 | NICE | Assemblage par règles de voisinage (effondrement de fonction d'onde) en module facultatif, déterministe par graine | P6c, P8 | test d'identité par graine | MON 2.4, R4 ; DEC-196 |
| T-MON-10 | MUST | Terrain : une carte de hauteurs par tuile de cellule (collision, navigation, hauteur d'eau, placement) et un maillage de rendu déduit par le GPU, jointures verrouillées bord à bord, trous par masque, déformation locale avec écriture permanente optionnelle dans l'écart de la cellule ; grottes en volumes voxel facultatifs (Transvoxel à relire avant adoption) ; même producteur que la texture virtuelle (T-IO-9) | P6c | `prep-monde-terrain` : quadtree piloté par le GPU contre clipmap, 100 km², jointures, mémoire, sur chaque famille de GPU | MON 2.5, R5 ; DEC-198 |
| T-MON-11 | SHOULD | Module `planete` facultatif : quadtree de cube dont la clé de cellule porte la face, une cellule est un petit plan tangent (physique, navigation et placement ignorent la sphère) ; repères emboîtés pour un système solaire | P6, P6c | `prep-monde-precision` et `prep-monde-terrain` ; à décider avec P6 | MON 2.6 ; DEC-198 |
| T-MON-12 | MUST | Eau : un seul champ de hauteur lu par la physique (T-PHY-14), le son, la navigation et le rendu ; océan par FFT en cascades avec repli de Gerstner sur CPU ; rivières par primitives ; l'océan en couches de fréquence n'est écrit qu'après la lecture du brevet par le conseil (voir T-NON-28) | P6c, P5 | `prep-monde-eau` : cascades 256² et 512², 3 et 4 cascades, temps GPU par image et sur l'image la plus lourde, mémoire ; par famille de GPU | MON 2.7, R6 ; DEC-197 |
| T-MON-13 | MUST | Météo, vent et temps du monde déterministes (graine et temps daté) : un client qui rejoint retrouve la même météo sans l'avoir reçue ; champ de vent en grille de cellules et vortex locaux, unique pour végétation, tissu, particules et son ; humidité et neige en couches par cellule | P6, P6c, P3c | test : deux machines à la même graine et au même temps donnent la même météo ; coût du champ de vent | MON 2.8, R7 ; DEC-198 |
| T-MON-14 | MUST | Circulation et population : graphe de routes et de trottoirs par cellule cuit avec elle ; quatre niveaux de circulation (flux, agrégé, simulé, physique) décidés par le budget, jamais par la seule distance ; population semée par (graine de cellule, heure du monde), seules les exceptions voyagent ; passage de niveau sans saut | P6d | `foule-120` de P6d (partagé) | MON 2.9, §7 ; DEC-198, T-IA-1, T-IA-8 |
| T-MON-15 | MUST | Sauvegarde par écarts de cellule, avec version de génération et migration déclarée ; fichiers par région écrits en fond sans bloquer une image | P4, P6, P9 | `prep-monde-ecarts` : 10⁴ et 10⁶ objets modifiés, taille, écriture en fond, relecture, migration de version | MON 2.10, R8 ; DEC-198 |
| T-MON-16 | MUST | Réseau : pertinence par clé de cellule, chargement daté (DEC-169), sauvegarde par écart côté serveur ; P9 reste « un serveur, des cellules » | P9 | test de pertinence sur la clé de cellule ; `bench/cmp-traversee` | MON 2.11, R9 ; DEC-198, DEC-169 |
| T-MON-17 | SHOULD | Serveurs par zones : une zone est un ensemble de cellules, la migration d'une cellule est l'extraction de ses entités (T-ECS-8) ; conçus en P9b, pas avant ; la demande de brevet US 2010/0113159 se lit avant ce design | P9b | à concevoir en P9b | MON 2.11, R9 ; DEC-198 |
| T-MON-18 | MUST | Module `geo` : lecteur de 3D Tiles 1.1 écrit par nous en Rust (complète T-CAO-6), sélection par erreur d'écran dans le même arbre de cellules, décodage en tâche de fond, passage par le gestionnaire de résidence (T-IO-9) ; repère WGS84 en `f64` et tuile en `f32` locale ; chaque source de données déclarée avec sa licence et sa mention obligatoire, montrées dans l'éditeur ; les données réelles servent d'entrée de génération | P11, P4, P6 | `prep-monde-3dtiles` : 10⁵ tuiles, débit, mémoire, temps d'image pendant un survol rapide | MON 2.13, R10 ; DEC-198 |
| T-MON-19 | SHOULD | Tuiles photoréalistes de Google seulement affichées en ligne, conditions d'usage visibles, jamais cuites ni mises en cache dans le cook | P11 | test : aucune tuile de cette source dans le cook | MON 2.13, R10 ; DEC-198 |
| T-MON-20 | SHOULD | Outils de monde dans l'éditeur : panneau de monde, cook par cellule en fond, verrous par région, aperçu par graine, outils de terrain ; l'IA générative du monde est un outil d'éditeur (P8c) qui propose un relief, jamais un chemin livré | P8, P8c | test : un relief proposé par l'IA passe par le cook et n'est pas dans le jeu livré | MON 2.12, 2.14, R10, §7 ; DEC-198 |

### Effets visuels (T-EFX)

Les effets sont purement visuels : ils n'ont aucune autorité sur le jeu (DEC-174). Les noms
« FLIP-image » (comparaison d'images) et « FLIP-fluide » (simulation) restent distincts dans
tous les documents (DEC-202).

| Id | Niveau | Technique | Chantier | Mesure | Source |
|----|:---:|-----------|:---:|--------|--------|
| T-EFX-1 | MUST | Un seul moteur de particules sur GPU : liste des mortes, listes des vivantes, arguments du dessin indirect écrits par le GPU lui-même (le processeur ne connaît jamais le nombre de particules vivantes), événements en liste ; ordre fixé : naissance, simulation, événements, dessin ; sa version processeur à grille réduite (même description) est la seconde version de la tâche sous le répartiteur (DEC-173) ; la future spec `particules.md` part de l'étude | P6b (spec, DEC-139), P2 (indirect) | `prep-particules-gpu` : listes mortes/vivantes à atomiques contre tri par préfixe, naissances en rafale, de 10⁴ à 10⁷ particules, un et 1 000 émetteurs ; `prep-effets-cpu-gpu` | EFX 3.1, 3.2, R1 ; DEC-202, DEC-173 |
| T-EFX-2 | MUST | Une particule n'est ni dans l'ECS ni dans la photo du monde : elle vit dans des tampons GPU ; un effet est une entité (type, graine, âge, paramètres) avec événement daté « naissance d'effet » ; la sauvegarde ne contient jamais l'état des particules (un effet à état se sauve par repère optionnel) | P1 (`ecs`, `scene`), P6b | test : une sauvegarde ne porte aucune particule ; zéro allocation dans le système chaud qui lance les effets | EFX 6.1 ; DEC-202, DEC-174 |
| T-EFX-3 | MUST | Une particule qui touche le jeu (étincelle qui allume un baril) est simulée deux fois : une version de jeu sur processeur, minuscule et déterministe, et une version visuelle sur GPU sans aucune autorité | P6b, P5 | test : la version de jeu donne le même résultat quel que soit le chemin visuel pris ; `prep-effets-cpu-gpu` | EFX 3.1 ; DEC-174, DEC-136 |
| T-EFX-4 | MUST | Contrat de collision unique « distance et normale en ce point », à quatre sources : profondeur de la vue (toujours là), carte de hauteur du dessus (pluie, neige), champ de distance mondial (si P3c le construit), rayons matériels (bloqués et visibles là où le matériel manque, DEC-142) ; purement visuel, jamais de retour vers le jeu | P3c, P6b | `prep-collision-effets` : profondeur de vue, carte du dessus, champ de distance, rayons ; ms, taux de particules perdues, erreur de position | EFX 3.3, R2 ; DEC-202, DEC-174 |
| T-EFX-5 | MUST | Trois chemins de rendu des particules, choisis par effet d'après le recouvrement attendu : A sprites rastérisés en lots instanciés (départ), B calcul par tuiles pour les nappes denses, C demi-résolution avec remise à l'échelle sensible aux bords ; le budget d'effets décide | P3, P6b | `prep-particules-rendu` : rastérisation contre tuiles contre demi-résolution, recouvrement 1×, 8× et 32×, surdessin, erreur FLIP-image | EFX 3.4 ; DEC-202 |
| T-EFX-6 | MUST | Les effets translucides s'écrivent dans la transparence sans ordre (T-RND-17) avec le repli WBOIT prêt dès le départ ; la version à voxels adaptatifs n'est écrite qu'après la lecture du brevet par le conseil (T-NON-34) | P3c, P6b | `prep-particules-transparence` : transparence à voxels adaptatifs contre WBOIT contre tri, fumée dense, ms et erreur FLIP-image ; partage avec B7 | EFX 2.2, 3.4, R4 ; DEC-199, DEC-162 |
| T-EFX-7 | MUST | Un effet qui bouge écrit un masque de réactivité et un vecteur de mouvement (celui de la particule, ou celui du champ de vitesse pour un volume) pour l'agrandisseur temporel | P3, P3c | `prep-particules-transparence` : fantômes et traînées sur une fumée en mouvement, erreur FLIP-image | EFX 3.4 ; DEC-202 |
| T-EFX-8 | SHOULD | Distorsion et chaleur : passe à part, après l'opaque et avant la translucidité sans ordre, copie de la scène faite avant les effets qui se distordent entre eux ; masque pour l'agrandisseur ; la réfraction « verre héros » suit T-RND-17 et MAT 2.11 | P3c | test d'image de référence : distorsion sur fumée, ms de la copie | EFX 3.13 ; DEC-202 |
| T-EFX-9 | MUST | Éclairage des particules par la grille de lumières partagée (T-RND-4), avec le même plafond par cellule que les décalques ; ombre reçue : un échantillon de la carte d'ombres par particule, pas par pixel pour les grands sprites ; ombre portée : densité écrite dans le volume de froxels, un seul volume pour brouillard, transparence et effets | P3, P6b | `prep-lumieres-effets` : ms, bruit, nombre de lumières ; reprise de B7 et B9 | EFX 3.5, R3 ; DEC-202 |
| T-EFX-10 | SHOULD | Lumières d'effets (feu, explosion, étincelle qui éclaire) : une particule émet une lumière dans la grille, plafond réglable, fusion en lumière de grappe au loin, tirage stochastique de P3c pour les milliers de petites lumières | P3c, P6b | `prep-lumieres-effets` : milliers de petites lumières, tirage stochastique, fusion | EFX 3.5, 3.12 ; DEC-202 |
| T-EFX-11 | MUST | Fumée et feu en trois paliers : flipbooks à textures de mouvement et cartes de lumière à six directions, cuits à l'import, avec mélange par vecteurs à l'exécution ; sprites éclairés à densité écrite dans les froxels ; grille 3D creuse autour du joueur (rayon réglable) | P4, P6b, P10 | `prep-flipbook-mouvement` : qualité FLIP-image, mémoire, coût du mélange | EFX 3.6, R6 ; DEC-202, DEC-200 |
| T-EFX-12 | MUST | Fumée et feu en grille 3D creuse (palier haut) écrits dès P6b, avec leur version processeur à grille réduite ; mémoire creuse **allouée par le GPU lui-même** (tuiles actives décidées par une passe de calcul de la grille précédente, sans prédiction du processeur) ; chemin bloqué et visible là où le matériel manque (DEC-142) | P6b | `prep-fumee-grille` : grilles de 64³ à 256³, ms par pas, mémoire, stabilité, rapport de coût à un flipbook ; texture éparse matérielle « conçue sans être mesurée » hors Metal | EFX 3.6, 2.3 ; DEC-200, DEC-199 |
| T-EFX-13 | SHOULD | Explosions héros : simulation précalculée à la cuisine d'assets, rejouée avec bruit procédural et lumière émise | P4, P10 | `prep-flipbook-mouvement` et `prep-fumee-grille` : mémoire et qualité contre la simulation en direct | EFX 3.6, R6 ; DEC-202 |
| T-EFX-14 | SHOULD | Fluides d'effet (gouttes, éclaboussures, liquide dans un récipient) par MLS-MPM et rendu de fluide en espace écran, en module éteint par défaut (DEC-101) : écrits en Rust, deux versions (GPU, processeur à budget réduit), sans retour vers le jeu ; pas de grand océan par particules (il est dans P6c) | P6b | `prep-fluide-mpm` : particules par ms, pas par image, taille de grille, repli processeur | EFX 3.7, R7 ; DEC-202 |
| T-EFX-15 | NICE | Éclairage neuronal de la fumée (cartes de lumière prédites par un réseau) : piste de recherche gardée hors du chemin principal, jamais livrée par défaut | après P10 | à évaluer : qualité et coût contre `prep-flipbook-mouvement` | EFX 3.7, R7 ; DEC-202 |
| T-EFX-16 | MUST | Décalques en trois étages : cuits dans la texture virtuelle pour le statique et le terrain ; à grappes sur **un seul niveau de grille** dans la passe de matière du tampon de visibilité, dérivées tirées de la projection du décalque (exactes), plafond par cellule signalé ; en espace UV pour les personnages animés (T-EFX-17) | P3, P4, P6b | `prep-decalques` : grappes à un niveau, plafond par cellule, 10 à 1 000 décalques, ms, mémoire (reprise de B9) | EFX 3.8, R5 ; DEC-199, DEC-202 |
| T-EFX-17 | MUST | Décalques sur personnages animés : rendu-cible en espace UV du personnage, positions avant peau, résolution réglable, réutilisation du rendu-cible le plus ancien, plafond de mémoire par personnage réglable et visible ; jamais de décalque attaché à un os (il glisse) | P6b | `prep-decalques` : décalques UV sur personnage, ms, mémoire par personnage, plafond | EFX 3.8, §5.3 ; DEC-202 |
| T-EFX-18 | SHOULD | Rubans et traînées construits en calcul : chaque particule garde son prédécesseur, orientation par transport parallèle, texture à abscisse constante, fondu selon l'âge et la vitesse ; traces persistantes (pneus, neige foulée) dans une carte de déformation locale | P6b | test d'image de référence (torsion, coudes aigus, étirement) ; banc à écrire par la spec `particules.md` | EFX 3.9 ; DEC-202 |
| T-EFX-19 | MUST | Destruction cosmétique : la physique écrit une fois une liste d'éclats (forme, vitesse, matière) que l'effet consomme, sans aucune autorité en retour ; les petits débris sont des particules maillées sur GPU, jamais des corps rigides ; fissures de surface en décalques animés | P5, P6b | test de contrat : aucune lecture de l'effet par le jeu ; `prep-collision-effets` | EFX 3.10, 6.5 ; DEC-174, DEC-202 |
| T-EFX-20 | MUST | Météo en trois étages : pluie lointaine en couches de textures, pluie proche en particules nées dans une boîte qui suit la caméra avec la carte de hauteur du dessus, éclaboussures, ondulations et humidité (vernis d'eau, T-RND-26) à l'impact ; neige avec carte d'accumulation et de foulage ; vent = champ unique du monde (T-MON-13) ; la carte du dessus ne se met à jour que si une cellule ou un objet mobile important change | P6b, P6c | `prep-meteo` : pluie par couches contre particules, carte du dessus, flaques ; ms, mémoire, qualité | EFX 3.11, R8 ; DEC-202 |
| T-EFX-21 | SHOULD | Éclairs : tracé ramifié généré d'après une graine, dessiné en ruban lumineux, lumière dans la grille (T-EFX-10) ; même forme à toute image rejouée | P6b | test d'identité par graine | EFX 3.12 ; DEC-202 |
| T-EFX-22 | SHOULD | Effets d'écran (vignette de dégâts, gouttes sur l'objectif, givre, flash, onde de choc) : passes sur l'image finale en modules séparés, coût borné, entrée par commande, avant l'affichage | P6b | test : coût mesuré plafonné, une commande par effet | EFX 3.14 ; DEC-202 |
| T-EFX-23 | MUST | Outil d'auteur à deux niveaux : modules (liste ordonnée et typée, ordre vérifié) plus graphe de valeurs (courbes, bruits, expressions) dans un module, compilé en shader au chargement et en arrière-plan, jamais pendant une image ; aucune logique de jeu dans un graphe d'effet ; l'effet réagit à des événements | P6b, P3b, P8 | test : aucune compilation sur le chemin d'une frame ; rechargement à chaud sans bloquer | EFX 3.15, R10 ; DEC-202 |
| T-EFX-24 | MUST | Budget d'effets par image en millisecondes GPU mesurées par horodatage (jamais en nombre de particules) ; quatre niveaux de détail par défaut, réglables (plein, demi-débit, demi-résolution, flipbook) avec hystérésis, bascule par distance, taille à l'écran et budget ; un émetteur invisible ne simule pas ; plafond par effet signalé, jamais caché | P2 (horodatages), P6b | `prep-budget-effets` : stabilité du temps d'image, nombre de bascules | EFX 3.16, R9 ; DEC-202 |
| T-EFX-25 | MUST | Effets déterministes : un générateur par instance d'effet, tirage par hachage (graine, indice de naissance) écrit à un seul endroit du socle ; pas de temps fixe d'effet avec accumulateur, séparé du pas de jeu et du pas de rendu ; graine d'un enfant = graine du parent + indice stable ; durées en secondes ; position sans historique (formule fermée de l'âge et de la graine) quand c'est possible, repères d'état sinon | P1 (`frame`, `core`), P6b | `prep-effets-determinisme` : effets sans état contre repères, identité entre deux exécutions, temps de saut | EFX 3.18, 6.1, R10 ; DEC-154, DEC-202 |
| T-EFX-26 | MUST | Rendu image par image d'un film : identique au bit près sur une même machine ; entre deux GPU, identité à tolérance mesurée et bornée (FLIP-image) ; chemin sans atomiques ordonnés (tri stable par indice de naissance) pour le film ; pistes d'effets (lancer, arrêter, régler) dans le séquenceur ; évaluation à plusieurs instants dans l'image pour le flou de mouvement des effets sans état | P6e, P6b | `prep-effets-determinisme` : écart en pixels (FLIP-image) entre deux exécutions et entre deux GPU, bornes publiées | EFX 3.18, 6.7 ; DEC-201, DEC-181 à DEC-184 |
| T-EFX-27 | MUST | Réseau : seul l'événement d'effet voyage (type, temps daté, position, graine), jamais une particule ; un effet n'a aucune autorité (ce qui blesse est un volume de jeu sur processeur qui commande l'effet) ; le serveur dédié ne contient aucun module d'effets (DEC-101) ; le retour en arrière coupe les effets déjà joués en fondu | P9, P9b | test : taille du message d'effet ; build du serveur dédié sans module d'effets | EFX 3.17, R10 ; DEC-136, DEC-174, DEC-202 |
| T-EFX-28 | MUST | Table « capacité demandée, chemin pris, repli, état » par effet dans chaque design (DEC-142) : sans calcul de fond, sans lancement indirect, sans atomiques 64 bits ou sans rayons, le chemin plus lent est écrit et visible | P2, P6b | test : chaque ligne de la table a un chemin écrit et un état lisible par commande | EFX 9 ; DEC-142, DEC-148 |
| T-EFX-29 | SHOULD | Effets de fond (poussière d'ambiance) confiés au calcul de fond à basse priorité quand le GPU a du temps libre, jamais avant l'image ; mémoire unifiée ou séparée lue au démarrage | P2, P6b | `prep-effets-cpu-gpu` : ms des deux côtés, coût de transfert | EFX 3.16, 6.2 ; DEC-173, DEC-148 |
| T-EFX-30 | NICE | Lancer de rayons sur les effets, éclairage global des volumes et fumée haute résolution pour les plans de cinéma | P10 | à évaluer en P10 ; « conçu sans être mesuré » hors matériel concerné | EFX 6.8 ; DEC-202 |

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
| T-NON-14 | Physique : l'AVBD pour les corps rigides (solveur primal, Roblox US 12,412,328) ; un solveur GPU « par contrainte » ou à masses efficaces modifiées (NVIDIA US 10,776,532 et US 11,256,835) ; un pipeline rigide réparti CPU/GPU au sens du brevet NVIDIA US 10,614,541 | P5 | brevets actifs relevés ; le solveur à coloration de graphe est une autre famille (inférence) ; aucun AVBD rigide avant l'avis d'un conseil, qui relit aussi la répartition « effets sur GPU, jeu sur processeur » avant le design de P5 | DEC-176 ; PHY 3 |
| T-NON-15 | Physique : des corps rigides de jeu sur GPU ; les ponts Rust actuels de Jolt (`joltc-sys`, `rolt`, Jolt 5.0) ; Havok ailleurs que comme comparaison | P5 | le jeu garde un résultat identique pour tous (DEC-174) ; ponts en retard sur la version de la bibliothèque (DEC-175) | DEC-174, DEC-175 |
| T-NON-16 | Animation : le motion matching à variété de phases (autoencodeur périodique, Electronic Arts US 12,403,400) ; la synchronisation des lèvres apprise des brevets relevés (US 12,154,204, US 12,518,455, US 11,887,238) avant lecture | P6b | brevets accordés ou relevés, revendications non lues ; la version classique est libre à titre provisoire ; un conseil les relit avec la liste de DEC-172 | DEC-180 ; ANI 3.3, 3.7 |
| T-NON-17 | Animation : toute base de mouvement dont la licence n'établit pas l'usage commercial (LAFAN1 en CC BY-NC-ND, AMASS non commerciale, BONES-SEED, les captures non commerciales d'AI4Animation) ; seules les bases libres à usage commercial sont admises (100STYLE, CC BY 4.0, avec mention) | P6b, P8c | DEC-178 : chaque base retenue a sa licence lue et sa mention écrite dans le manuel | DEC-178 |
| T-NON-18 | Animation : `ozz-animation-rs` (MPL-2.0) en dépendance ; ACL en dépendance (étalon de banc seulement) ; MotionBricks comme dépendance ; la voix vers visage d'un seul fabricant comme chemin par défaut | P6b | licence hors liste blanche (DEC-061) ; format de clips à nous (DEC-179) ; un seul fabricant ne fait pas un chemin par défaut | DEC-179, DEC-180 |
| T-NON-19 | Film : un codec propriétaire écrit par nous (dont un encodeur ProRes maison ou pris d'une bibliothèque non autorisée par son titulaire) ; un format de film fermé comme sortie par défaut | P6e | EXR, suites d'images, AV1 et codecs du système suffisent ; ProRes seulement par l'encodeur du système d'un fabricant qui l'autorise | DEC-184 ; HJ 2.3 |
| T-NON-20 | Vidéo professionnelle : les kits NDI et SDI liés au moteur ; `libltc` (LGPL) et Open CASCADE (LGPL 2.1) en dépendance ; le framelock matériel comme seul chemin | P9c, P4 | kits fermés ou licences hors liste blanche (DEC-061) ; chargés à l'exécution comme DEC-156, modules éteints ; sans matériel, repli visible (DEC-142) | DEC-184, DEC-142 ; HJ 7 |
| T-NON-21 | Fovéation pilotée par le regard (brevets Intel US 10,649,524, US 11,262,839, Meta US 11,176,637) et séquenceur à paires de clés (US 8,134,558) : ne pas écrire avant la lecture par le conseil ; reprojection à 6 degrés de liberté et extrapolation d'image avec vecteurs (voir T-NON-4) | P2, P3, P6e | brevets relevés, revendications non lues ; le conseil relit les brevets du rendu fovéal et du séquenceur avant les designs de P2 et P6e ; la production virtuelle n'a pas été recherchée (conseil avant le design de P9c) | DEC-184 ; HJ 6 |
| T-NON-22 | Audio : kira et Firewheel en dépendance (leur `triple_buffer` est sous MPL-2.0) ; l'option `realtime` de `cpal` (`audio_thread_priority`, MPL-2.0) ; `symphonia` ; les SDK de Dolby et de DTS ; un pont vers Wwise ou FMOD ; Steam Audio dans le moteur livré | P6b | licences hors liste blanche (DEC-061) sans exception ; les SDK fermés ne servent pas, le système rend ces formats ; Steam Audio reste un comparateur hors du moteur livré, et le moteur est tout en Rust | DEC-185, DEC-186, DEC-187 ; AUD 2.2, 2.12 |
| T-NON-23 | Audio : coder les champs d'ondes précalculés à la manière du codage paramétrique de Microsoft (US 9,510,125, actif jusqu'en 2034 environ) ; regrouper les rayons par séquences de morceaux de surface (US 10,679,407) ; personnaliser la HRTF par photo ou mesure (Dolby US 11,778,403 et US 12,096,200, US 10,659,908) en première version ; écrire la synthèse de son de moteur avant la lecture de US 12,243,510 | P6b | brevets actifs ou non lus ; la voie à nous : rayons groupés et sondes cuites, profils ouverts et import SOFA ; ils rejoignent la liste du conseil en brevets | DEC-187 ; AUD 2.4, 2.5, 2.9 |
| T-NON-24 | Audio : mixage final, limiteur, sortie ou décodage Opus sur GPU ; attendre un résultat GPU dans le rappel du périphérique ; rééchantillonner en jeu pour suivre l'horloge image ; un son qui écrit dans l'état de jeu ; un bloc de taille figée ; « maintenant » dit par le jeu (une commande sonore est toujours datée) | P6b, P2 | le 95e centile d'un cycle GPU se compte en millisecondes et ferait claquer le son ; l'audio est de la présentation (T-AUD-14) | DEC-185, DEC-173 ; AUD 2.1, 2.13, 2.14 |
| T-NON-25 | Interface : Slint (GPL-3.0, licence maison ou commerciale, langage à part) ; Blitz (dépend de `stylo`, `cssparser`, `selectors`, `app_units`, tous MPL-2.0) ; du HTML et du CSS dans le moteur natif | P3b | licences hors liste blanche (DEC-061) et langage à part contraire à « tout en Rust » ; à l'export web l'arbre se convertit en éléments de page (T-UI-12) | DEC-192 ; IHM 2.1 |
| T-NON-26 | Interface : le mode immédiat comme chemin du jeu ; le MSDF comme chemin de texte par défaut ; Vello sur le chemin du jeu ; un arbre d'accessibilité construit sans technologie connectée ; l'interface dans la photo du monde ; le brevet Loop-Blinn (US 7,564,459) utilisé avant que son échéance soit confirmée | P3b, P6b | coût au repos, netteté du corps de texte et budget d'image ; Loop-Blinn : date lue seulement dans un fil de discussion, à confirmer | DEC-191, DEC-192 ; IHM 2.4, 2.8, §11 |
| T-NON-27 | Monde : concevoir des « deltas de visibilité précalculés par région de vue » (US 9,489,762, Primal Space Systems, échéance estimée 2033) ; notre streaming par cellule et par distance est différent, et le conseil le confirme avec la liste des brevets | P6, P9 | brevet relevé, revendications non lues ; la demande US 2010/0113159 (partition de mondes par serveur) se lit avant le design de P9b | DEC-197 ; MON 3 |
| T-NON-28 | Monde : écrire l'océan en couches de fréquence primaire, secondaire et tertiaire (US 8,232,999, DreamWorks, échéance estimée 2031) avant que le conseil l'ait lu ; le repli de vagues de Gerstner reste prêt | P6c | brevet actif relevé ; le conseil le lit avant le design de P6c | DEC-197 ; MON 3 |
| T-NON-29 | Monde réel : cesium-native (C++) en dépendance ; les tuiles photoréalistes de Google cuites ou gardées dans le cook ; une source de données sans licence ni mention montrées ; l'IA générative du monde (relief, villes) comme chemin livré ; OpenVDB (C++) et Infinigen en dépendance directe (comparateurs de banc seulement) | P11, P4, P8c | règle « tout en Rust » ; conditions strictes des données de Google ; la génération livrée est déterministe et reproductible sur serveur (T-MON-7) | DEC-198, DEC-196 ; MON 2.13, 2.14, §3 |
| T-NON-30 | Monde : déplacer l'origine du monde par défaut ; tout générer à l'exécution (mondes infinis non reproductibles sur serveur) ; chaque cellule qui monte le plancher du retour en arrière ; une sauvegarde monolithique ; un générateur aléatoire de bibliothèque pour la génération | P1, P6, P9 | l'origine mobile coûte une réécriture de positions et une conversion réseau (DEC-154) ; contenu d'autorité en deux sortes (DEC-195) ; générateur à compteur identique sur toutes les architectures (DEC-196) | DEC-195, DEC-196, DEC-154 ; MON §4, §6 |
| T-NON-31 | Effets : simulation de fumée ou de fluide sur grille creuse dont la mémoire est allouée par **prédiction du processeur** (briques que le fluide occupera à l'image suivante, table virtuelle mise à jour avant le calcul) ; fluides en particules FLIP-fluide sur volumes creux au sens de la famille NVIDIA | P6b | brevets NVIDIA US 9,940,689 et US 12,651,098 (revendication 1 résumée seulement) ; notre voie : tuiles actives décidées par le GPU dans une passe de calcul de la grille précédente (T-EFX-12) ; le conseil les lit avant P3c | DEC-199 ; EFX 2.1, 2.3 |
| T-NON-32 | Effets : rendu d'un volume creux par briques triées en seaux de profondeur, dessinées seau par seau, avec écart des pixels qui ont atteint un seuil de transmittance | P6b, P10 | brevet NVIDIA US 10,580,198 ; notre rendu de volume passe par le volume de froxels (T-EFX-9), pas par des seaux de profondeur ; le conseil le lit | DEC-199 ; EFX 2.1, 2.3 |
| T-NON-33 | Décalques : subdivision hiérarchique de la vue en unités de plus en plus fines, chaque niveau fin ne testant que les décalques qui coupent le niveau grossier | P3 | brevet Activision US 12,064,688 (description lue, revendications non lues) ; notre grille de décalques n'a qu'un seul niveau (T-RND-27, T-EFX-16) ; le conseil la relit | DEC-199 ; EFX 2.1, 3.8 |
| T-NON-34 | Transparence sans ordre à voxels adaptatifs d'Activision (AVBOIT, SIGGRAPH 2025) écrite avant que le conseil ait relu les brevets éventuels de l'éditeur ; WBOIT reste le chemin en attendant | P3c | statut de brevet non cherché, et l'éditeur a déjà un brevet sur les décalques ; lecture par le conseil avant P3c | DEC-199, DEC-162 ; EFX 2.2 |
| T-NON-35 | Effets : pluie construite à partir d'échantillons d'images de vraie pluie (particules synthétiques de pluie et masque ombré) | P6b, P6c | brevet Microsoft US 7,692,647, faible risque ; notre pluie vient de couches de textures et de particules (T-EFX-20) | DEC-199 ; EFX 2.1 |
| T-NON-36 | Effets : un retour des effets vers le jeu (collision d'effet qui renvoie une information, effet qui blesse ou bloque) ; la réplication d'un effet particule par particule ; un effet qui écrit dans l'état de jeu | P6b, P9 | les effets sont de la présentation sans autorité (DEC-174) ; seul l'événement d'effet voyage (T-EFX-27) | DEC-174, DEC-136, DEC-202 ; EFX 3.3, 3.17 |
| T-NON-37 | Effets : particules dans l'ECS ou dans la photo du monde ; état de particules dans la sauvegarde ; générateur aléatoire à état partagé dans un shader | P1, P6b | les particules vivent dans des tampons GPU (T-EFX-2) ; le tirage se fait par hachage (T-EFX-25) | DEC-202 ; EFX 3.18, 6.1 |
| T-NON-38 | Effets : Bevy Hanabi (lié à l'ECS de Bevy), NVIDIA Flow (HLSL et C++, brevets hors licence de droit d'auteur), OpenVDB et NanoVDB (C++), Splash, WebGPU-Ocean et luma.gl en dépendance ; une copie de leur code | P6b, P4 | règle « tout en Rust » et DEC-061 ; lecture seule comme étalons d'architecture ; de OpenVDB, seul le format de fichier intéresse, par un lecteur écrit en Rust | DEC-202 ; EFX 4 |
| T-NON-39 | Effets : l'éclairage neuronal de la fumée comme chemin principal ; une dépendance à un entraînement ou à des tenseurs pour un effet de base | P6b | piste de recherche hors chemin principal (T-EFX-15) | DEC-202 ; EFX 3.7 |
| T-NON-40 | Effets : logique de jeu dans un graphe d'effet ; compilation d'un graphe pendant une image ; un effet dont le calcul est obligatoire sans repli processeur ; un budget compté en nombre de particules ; un plafond atteint en silence | P6b, P3b | tout en Rust, rien ne bloque une frame, repli écrit (DEC-142), budget en millisecondes (T-EFX-24) | DEC-202, DEC-142 ; EFX 3.15, 3.16 |
| T-NON-41 | Effets : promettre au film l'identité à l'octet entre deux GPU de familles différentes ; atomiques d'ordre non stable sur le chemin du film | P6e | l'ordre des fils n'est pas stable : identité à tolérance mesurée et bornée (FLIP-image), chemin sans atomiques ordonnés (T-EFX-26) | DEC-201 ; EFX 3.18 |

### Lignes existantes amendées en place par ce tour

| Domaine | Lignes | Décisions |
|---------|--------|-----------|
| CPU, build | T-CPU-3, T-CPU-4, T-CPU-7, T-BUILD-2 | DEC-153, DEC-154 |
| Couche GPU | T-GPU-1, T-GPU-2, T-GPU-3, T-GPU-4, T-GPU-5, T-GPU-7, T-GPU-8 | DEC-158 |
| Présentation et latence | T-LAT-1, T-LAT-2, T-LAT-3, T-LAT-4, T-LAT-5 | DEC-156, DEC-158 |
| Rendu | T-RND-1, T-RND-2, T-RND-3, T-RND-4, T-RND-5, T-RND-7, T-RND-8, T-RND-9, T-RND-11, T-RND-13, T-RND-14, T-RND-15, T-RND-16, T-RND-17, T-RND-27 | DEC-149, DEC-155, DEC-158, DEC-160 à DEC-163, DEC-167, DEC-199, DEC-202 |
| Assets | T-IO-1, T-IO-2 | DEC-167 |
| Usages hors jeu : architecture et industrie | T-CAO-6 | DEC-198 |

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
