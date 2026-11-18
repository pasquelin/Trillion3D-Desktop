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
| T-CPU-3 | MUST | Allocateur global mimalloc, arènas par frame (bumpalo), pools par type | P1 | M |
| T-CPU-4 | MUST | Ordonnanceur conscient de la topologie : cœurs performance / efficacité, affinité des threads critiques, un worker par cœur physique | P1 | M pour la topologie (8 P + 4 E) ; A pour l'affinité : macOS n'expose pas d'épinglage strict sur Apple Silicon, l'orientation passe par les classes de qualité de service `[à vérifier en P1]` |
| T-CPU-5 | MUST | Files sans verrou pour les échanges entre threads, pas de mutex sur le chemin d'une frame | P1 | M |
| T-CPU-6 | MUST | Simulation à pas fixe découplée du rendu, avec interpolation des transformations | P1 | M |
| T-CPU-7 | SHOULD | Grandes pages mémoire pour les gros tas d'assets et de l'ECS | P1, P4 | S probable : pages de 16 Kio sur Apple Silicon, pas de grandes pages exposées `[à vérifier en P1]` |
| T-CPU-8 | SHOULD | Changements d'état ECS différés (command buffers) appliqués en lot, jamais de changement d'archétype au milieu d'un système | P1 | M |

## Build release

| Id | Niveau | Technique | Chantier | Statut |
|----|:---:|-----------|:---:|:---:|
| T-BUILD-1 | MUST | Profil release : `lto = "fat"`, `codegen-units = 1`, `panic = "abort"`, `opt-level = 3` | P0 | M |
| T-BUILD-2 | MUST | Builds par niveau de CPU (x86-64-v3 pour AVX2, apple-m1+ sur Mac), sélection au lancement | P0 | M pour Apple ; S pour x86-64-v3 |
| T-BUILD-3 | SHOULD | PGO à partir des scènes de banc, puis BOLT sur Linux | P3+ | M pour PGO ; S pour BOLT |

## Couche GPU

| Id | Niveau | Technique | Chantier | Statut |
|----|:---:|-----------|:---:|:---:|
| T-GPU-1 | MUST | Bindless complet : descriptor buffers / descriptor indexing (Vulkan), descriptor heaps (D3D12), argument buffers niveau 2 (Metal 3) | P2 | M pour Metal ; S pour Vulkan et D3D12 |
| T-GPU-2 | MUST | Vulkan 1.3+ (dynamic rendering, synchronization2, timeline semaphores, buffer device address) ; D3D12 enhanced barriers ; Metal 3 | P2 | M pour Metal ; S pour le reste. La machine annonce Metal 4 : à évaluer (DEC-049) |
| T-GPU-3 | MUST | Plusieurs files GPU : graphique, async compute, copie, avec synchronisation par timelines | P2 | A : Metal n'a pas de familles de files ; plusieurs files de commandes et événements partagés `[à vérifier en P2]` |
| T-GPU-4 | MUST | Un seul device GPU partagé par la scène et l'UI, pas de second contexte | P2, P3b, P8 | M |
| T-GPU-5 | MUST | Cache de pipelines sur disque, préchauffé au chargement | P2 | M — forme du cache Metal `[à vérifier en P2]` |
| T-GPU-6 | SHOULD | Lectures GPU→CPU toujours asynchrones, jamais d'attente bloquante | P2 | M |
| T-GPU-7 | SHOULD | Intégration RenderDoc, PIX, NVIDIA Aftermath | P2 | S ; A : outils Apple équivalents (débogueur Metal de Xcode, Instruments) |

## Rendu

| Id | Niveau | Technique | Chantier | Statut |
|----|:---:|-----------|:---:|:---:|
| T-RND-1 | MUST | Pipeline GPU-driven : culling GPU en deux passes (frustum + occlusion via HZB), multi-draw indirect, compaction GPU | P3 | M — forme des draws indirects sur Metal `[à vérifier en P3]` |
| T-RND-2 | MUST | Géométrie en meshlets (meshoptimizer), mesh shaders + task/amplification shaders quand disponibles, repli compute + indirect sinon | P3 | M — mesh shaders Metal `[à vérifier en P3]` |
| T-RND-3 | MUST | Visibility buffer + matériaux appliqués en passe différée (shading par tuiles ou bins de matériaux) | P3 | M |
| T-RND-4 | MUST | Éclairage clusterisé (milliers de lumières) | P3 | M |
| T-RND-5 | MUST | Upscaling temporel maison + intégration DLSS, FSR, XeSS, MetalFX via leurs SDK | P3 | M pour l'upscaler maison et MetalFX ; S pour DLSS et XeSS ; FSR : portage Metal à évaluer en P3 |
| T-RND-6 | SHOULD | Géométrie virtualisée : hiérarchie de clusters avec LOD continu, rastérisation logicielle des micro-triangles en compute (atomics 64 bits) | P10 | M — atomics 64 bits en shader sur Metal : la lecture d'Unreal les situe à partir de la génération de GPU du M2, donc présents sur cette machine et absents du M1. Dans Unreal, la porte est le niveau de shader le plus récent de Metal, qui exige à la fois cette génération de GPU et macOS 15 (`specs/geometrie-virtualisee.md`) ; à confirmer en P10 |
| T-RND-7 | SHOULD | Ombres virtuelles avec mise en cache des pages inchangées | P10 | M |
| T-RND-8 | SHOULD | Texturing virtuel / ressources éparses pour le streaming de textures | P10 | M — textures éparses Metal `[à vérifier en P10]` |
| T-RND-9 | SHOULD | Illumination globale et réflexions temps réel : ray queries matérielles avec un arbre de lumières, des caches de lumière en espace monde à nous et notre débruitage, sans la famille ReSTIR brevetée (DEC-149) ; chemin principal là où le matériel accélère les rayons, repli logiciel ailleurs (DEC-141, DEC-148) | P10 | A : sur la machine de mesure du moment (M2 Max), l'API de ray tracing Metal existe sans unité dédiée `[à vérifier en P10]` ; le repli logiciel y est le chemin mesuré, les autres chemins sont écrits (DEC-142) |
| T-RND-10 | SHOULD | Variable rate shading | P3, P3c, P10 | A : Metal propose un mécanisme différent `[à vérifier]` |
| T-RND-11 | SHOULD | Génération de frames (DLSS FG, FSR FG) en option, désactivée par défaut en compétitif | P3+ | S ; équivalent MetalFX `[à vérifier]` |
| T-RND-12 | SHOULD | Animation et skinning en compute sur GPU | P6b | M |
| T-RND-13 | NICE | Work graphs (D3D12 et extension Vulkan équivalente) | après P10 | S |
| T-RND-14 | NICE | Compression neuronale de textures et matériaux neuronaux | après P10 | à évaluer |

## Latence et régularité des frames

| Id | Niveau | Technique | Chantier | Statut |
|----|:---:|-----------|:---:|:---:|
| T-LAT-1 | MUST | Présentation Mailbox (ou Immediate + limiteur), jamais Fifo par défaut ; flip model DXGI sous Windows ; CAMetalLayer configuré pour faible latence sous macOS | P2 | M pour CAMetalLayer ; S pour le reste |
| T-LAT-2 | MUST | 2 frames en vol maximum, réglable | P2 | M |
| T-LAT-3 | MUST | Entrées brutes, lues le plus tard possible ; late latching de la caméra | P2 | M |
| T-LAT-4 | MUST | Limiteur de FPS précis (attente active fine + timer haute résolution), pacing régulier | P2 | M |
| T-LAT-5 | MUST | NVIDIA Reflex et AMD Anti-Lag 2 intégrés | P2 | S : aucun équivalent Apple ; la latence est mesurée ici par les marqueurs du moteur |
| T-LAT-6 | MUST | Aucune compilation, allocation système ou I/O bloquante pendant une frame | P1, P2 | M |
| T-LAT-7 | SHOULD | Thread audio dédié à faible latence, buffers courts | P6b | M |

## I/O et assets

| Id | Niveau | Technique | Chantier | Statut |
|----|:---:|-----------|:---:|:---:|
| T-IO-1 | MUST | io_uring (Linux), DirectStorage avec décompression GPU GDeflate (Windows), Metal IO (macOS) | P4 | M pour Metal IO ; S pour io_uring et DirectStorage |
| T-IO-2 | MUST | Formats runtime lisibles sans désérialisation (rkyv), assets cookés adressés par leur contenu, streaming par priorité de distance et de visibilité | P4 | M |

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
| T-GPU-8 | SHOULD | Exploiter l'architecture à tuiles des GPU Apple : cibles de rendu sans mémoire, lecture du contenu de la tuile, shaders de tuile, passes fusionnées pour éviter les allers-retours avec la mémoire | P2, P3 | M `[à vérifier en P2]` — d'après la lecture, le backend Mac d'Unreal ne se déclare pas « GPU à tuiles » et n'en tire pas parti (`specs/rhi.md`, `specs/render-graph.md`) : c'est un terrain où faire mieux |
| T-RND-15 | SHOULD | Matériaux physiquement fondés qui conservent l'énergie, avec couches (vernis, tissu, diffusion sous la surface) décrites dans le graphe de matière | P3, P3c | M |
| T-RND-16 | SHOULD | Sortie à grande plage dynamique et à large gamut de bout en bout, jusqu'à l'écran de la machine de référence | P3c | M `[à vérifier en P3c]` |
| T-RND-17 | SHOULD | Transparence indépendante de l'ordre de dessin | P3c | M |
| T-RND-18 | SHOULD | Rendu de référence hors temps réel par tracé de chemins, dans le moteur : il sert à vérifier les rendus temps réel. Il ne juge pas la comparaison : la référence de C-11 est le rendu hors temps réel d'Unreal (DEC-075) | P3c (première forme), P10 | M — accélération matérielle des rayons sur la machine de référence `[à vérifier en P10]` ; un rendu lent suffit à une vérification |
| T-RND-19 | SHOULD | Débruitage joint à l'upscaling pour les rendus par rayons, par l'outil du système quand il existe | P10 | A `[à vérifier en P10]` |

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
