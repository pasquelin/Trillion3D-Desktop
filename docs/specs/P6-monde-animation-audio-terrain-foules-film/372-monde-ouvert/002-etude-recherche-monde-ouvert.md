# Étude R&D : monde ouvert (partition, streaming sans saccade, lointain automatique, grande précision, objets posés par règles)

| | |
|---|---|
| **Chantier** | P6 |
| **Date** | 2026-12-19 |
| **Sources lues** | internet, le 2026-12-19 (liste en fin) ; règles `03-techniques-de-pointe/04-grands-mondes-t-mon.md` (T-MON-1 à T-MON-20) ; étude de Trillion3D sur le HLOD (`P10-rendu-avance/021-geometrie-a-detail-infini/005-…`) ; étude d'Unreal `001` de ce dossier |
| **Spec servie** | `003-monde-ouvert-sommaire-et-validation.md` |

Cette étude cherche, technique par technique, la meilleure méthode connue en 2024-2026 (DEC-313).
Elle dit ce que le moteur prend, avec la source. Elle ne conçoit pas : la spec le fait.

## 1. Ce qui est déjà décidé

| Décision | Contenu |
|---|---|
| DEC-195 | une cellule a deux sortes de contenu : l'autorité (dans le monde simulé, rejouée) et la présentation (hors de la photo du monde) |
| DEC-196 | génération déterministe en deux étages : lourd à la cuisson, léger en jeu |
| DEC-198 | origine flottante en option ; serveurs par zones en P9 ; lecteur 3D Tiles en P11 |
| DEC-217 | `CellKey` en 64 bits (6/20/18/20), option `cell-key-128` |
| DEC-169 | chargement daté d'une cellule en réseau |
| DEC-208 | édition à plusieurs sans verrou de région |
| DEC-360 | la spec « monde ouvert » existe, crate `t3dd_world` |

Les techniques T-MON-1 à T-MON-6, T-MON-13, T-MON-15 et T-MON-16 sont imposées au chantier
(`000-presentation-du-chantier/001-chantier-monde.md`). Cette étude vérifie qu'elles restent
l'état de l'art et ajoute ce qui est sorti depuis.

## 2. L'état de l'art, point par point

### 2.1 Le décor immobile sans objet de jeu

**Constat 2025.** Unreal 5.6 a ajouté un greffon expérimental de « géométrie rapide ». Il extrait à la
cuisson la géométrie statique des objets d'un monde partitionné. Le but déclaré : plus de géométrie
immobile, chargée plus vite, à cadence constante. La démonstration de The Witcher 4 (Unreal Fest
Orlando 2025) l'a montré à 60 images par seconde sur PlayStation 5. La même version crée les états
physiques en asynchrone, à l'entrée et à la sortie. Le greffon reste expérimental en 5.8, avec des
défauts signalés (textures, changement de qualité des matières).

**Ce que nous en tirons.** C'est la confirmation de DEC-195 : le décor immobile n'a pas à être un
objet de jeu. Chez nous, c'est le cas de base, pas un greffon : une instance dans les blocs d'instances
immobiles du rendu (014 §3.10), sans entité. Les corps fixes passent par les formes cuites de la
physique (027 §3.8.2), sans arbre construit à l'entrée.

**Ce qui nous met devant.** Unreal garde deux chemins (objets ou géométrie extraite). Nous en avons
un, et un passage à la demande d'instance à entité (`world.instance.promote`), noté dans l'écart
de la cellule. Unreal le fait par un autre greffon expérimental (objets en instances).

### 2.2 L'activation en lot, sans code par objet

**État de l'art.** Les moteurs à ECS chargent des sections de scène déjà cuites en colonnes. La
documentation des entités de Unity (1.0 à 1.4) décrit des sections chargées en asynchrone, en
plusieurs à la fois (4 par défaut). Les références entre sections sont limitées à la section 0.

**Ce que nous en tirons.** Une cellule cuite est un lot de création (`CreationBatch`, ECS P1) prêt à
copier en colonnes. Il entre par `BatchOrigin::Cell` (ECS §3.22), étalé sur plusieurs images sous
budget (T-MON-6). Aucun code par objet à l'entrée : les réactions passent par le journal des entrées
de l'ECS. Le nombre de cellules en vol vient du disque mesuré (017), pas de 4.

### 2.3 Les sources, la prédiction et l'hystérésis

**État de l'art.** Unreal : sources à forme, priorité, état visé, et position quantifiée ; aucune
portée de déchargement plus grande. Sa génération PCG à l'exécution, elle, nettoie à 1,1 fois le rayon
de génération (étude `001` §4.3). Trillion3D : cercle ou secteur, 4 cellules en vol, rayon 100 m
(étude 021/005 §4.5).

**Ce que nous prenons** (T-MON-4) : sources multiples (position, vitesse, cône) ; rayon prédit
`r + v × L`, où `L` est la latence lue par 017 pour la classe de lecture ; cellules voulues en fonction
pure ; hystérésis en distance **et** en temps de présence ; file à priorité à budget en millisecondes ;
dégradation en lointain plutôt que gel. Aucune publication 2024-2026 trouvée ne fait mieux sur ce
point précis ; la mesure tranche (`prep-monde-prediction`).

### 2.4 Le lointain automatique

**État de l'art.**

| Méthode | Source | Ce qu'elle apporte | Limite |
|---|---|---|---|
| grappes hiérarchiques (DAG de grappes) | Karis, Nanite (SIGGRAPH 2021) ; meshoptimizer 1.0, exemple de hiérarchie de grappes (déc. 2025, MIT) ; billet « Billions of triangles in minutes » (zeux, sept. 2025) | même structure pour un objet et pour une cellule fusionnée ; bascule par erreur à l'écran ; construction rapide (une scène de milliards de triangles en minutes) | silhouettes fines et feuillage perdus à la simplification |
| voxels en briques 4³ | Unreal 5.7, feuillage Nanite (expérimental) : grappes d'au plus 128 briques de 4×4×4 voxels | garde la silhouette des parties disjointes (forêts) loin | trous signalés sur de petits objets |
| assemblages | Unreal 5.7 : partager les parties répétées d'un asset | tenir une forêt dans la mémoire de streaming | expérimental |
| imposteurs ré-éclairables avec niveaux | RiLoD, EGSR 2025 (CGF 44-4, DOI 10.1111/cgf.70183) | objets lointains ré-éclairés et à niveaux, moins d'artefacts que les imposteurs classiques | mémoire par niveau |
| coque approchée | Trillion3D (champ d'enroulement, marching cubes, atlas) | une coque fermée par cellule | atlas plafonné à 1 024 |

**Ce que nous prenons.**

1. **La fusion par grappes** comme constructeur par défaut. `t3dd_geometry` (014) fait déjà la
   hiérarchie de grappes hors ligne ; `meshopt` 0.7 (MIT) est déjà dans l'espace de travail. Une
   cellule fusionnée devient un maillage à grappes, dessiné par la géométrie virtualisée.
2. **Les voxels en briques** pour la végétation lointaine, quand 021 les fournit. Sinon, le lointain
   de 030 (§3.39, imposteurs d'arbres) reste la règle pour les plantes.
3. **La coque** pour les très hauts niveaux (villes vues de loin).
4. **Les imposteurs ré-éclairables** en SHOULD, après mesure de la mémoire.

**La bascule.** L'étude de Trillion3D relève une bascule par distance, et des niveaux fusionnés qui
redessinaient des millions de triangles. Les grappes permettent une bascule par **erreur projetée à
l'écran**, la même que la géométrie virtualisée : le lointain reste léger, quelle que soit la cellule.

**Le masquage par morceau.** Chaque grappe du lointain garde l'identité de la cellule fille d'où elle
vient (un index de 8 bits suffit pour les 8 filles d'un niveau en 3D, 4 en 2D). Le rendu masque les
grappes dont la cellule fille est active. Plus de recouvrement ni de trou quand une partie seulement
des cellules filles est là (`MO-F9`). Nous n'avons trouvé aucun moteur public qui le décrive : c'est
notre gain, à mesurer.

**La destruction.** Unreal a une destruction dans le HLOD (liste des fichiers, non lue en détail).
Nous gardons, par grappe, l'identité de l'objet d'origine. Un objet retiré (écart de cellule) masque
ses grappes, sans reconstruire.

### 2.5 La grande précision

**État de l'art.**

| Moteur | Méthode | Source |
|---|---|---|
| Unreal 5 | positions en double ; sur la carte, double émulé par deux simples (tuile et décalage) ; vue « traduite » | documentation des grandes coordonnées |
| Unity HDRP | rendu relatif à la caméra (l'origine du rendu est la caméra) | documentation HDRP |
| Godot 4 | version en double ; dans les shaders, seule la translation est émulée par deux simples ; origine mobile conseillée sur les petites machines ; le placage triplanaire reste imprécis | documentation des grandes coordonnées ; article « émuler la double précision sur la carte » |

**Ce que nous prenons** (T-MON-1, T-MON-2, déjà dans le socle) : `WorldPosition` en `f64` absolue,
une seule réduction vers `f32` relative à la caméra (`relative_to`, `t3dd_math`). Pour les calculs en
repère du monde sur la carte (bruit, triplanaire, ombres lointaines), un décalage de cellule en
entiers (T-RND-39, 014 et 024). L'origine mobile (T-MON-3) reste une option éteinte, mesurée avant
d'être activée. Elle déplace les **régions** de rendu et de physique, jamais les positions stockées.

### 2.6 Les objets posés par règles et leur sauvegarde

**État de l'art.** Unreal génère autour des sources (16 générations à la fois, rayon ×2, nettoyage
×1,1). Rien n'est sauvegardé ; un greffon expérimental garde l'état des niveaux. Une identité stable
par hachage (graine, cellule, règle, rang) est la méthode des mondes générés (T-MON-7) ; la spec 030
l'applique déjà au semis.

**Ce que nous prenons** (`R-TV-20`). La file du monde sert aussi la génération : un seul calcul
« qu'est-ce qui est près des sources » (`EX-18`). Un objet posé reçoit son identité de l'empreinte
(graine, cellule, règle, rang). L'écart de cellule (format de 006) garde : objets retirés par
identité, champs `saved` changés, objets ajoutés. Au retour, la cellule se génère, puis l'écart
s'applique.

### 2.7 L'édition d'un monde plus grand que la mémoire

**État de l'art.** Unreal : un fichier par objet, nom tiré d'un MD5 en base 36 (étude `001` CL-10) ;
descripteurs légers ; régions chargées ; carte réduite. Unity : sections de scène ouvertes ou
fermées dans l'éditeur.

**Ce que nous prenons.** Le fichier reste la tranche par identifiant de 006 (pas un fichier par
objet : 006 §11 le rejette, mesures à l'appui). La spec du monde ajoute l'**index des descripteurs**
(boîte, couches, sorte, nom lisible) de tout le monde, tiré des tranches, et la projection partielle
de 006 pour les régions. L'édition à plusieurs reste à 366 (DEC-208).

### 2.8 Le serveur

Unreal ne fait pas de streaming côté serveur par défaut. Les sources du serveur sont l'union des
sources de ses clients, plus les siennes. La pertinence par cellule est à 028 (`CellFilter`).
Les serveurs par zones (T-MON-17) attendent P9b.

### 2.9 La structure de rayons quand une cellule entre ou sort

**État de l'art.** La structure du niveau haut classique se reconstruit en entier dès qu'une instance
change. L'extension Vulkan `VK_NV_partitioned_acceleration_structure` (RTX Mega Geometry, NVIDIA)
découpe cette structure en partitions : seules les partitions touchées se reconstruisent, puis se
réunissent. Microsoft a annoncé le 2026-10-28 une préversion DirectX de la même idée. Metal n'offre
rien d'égal à ce jour.

**Ce que nous prenons.** Une partition par morceau actif et par cellule de lointain ; repli à deux
structures (immobile reconstruite en fond et échangée, mobiles à chaque image) là où l'extension
manque. La spec le décrit au §3.6.3 et le demande à 014.

## 3. Ce qui fera de nous les meilleurs : la combinaison

| Gain | Comment | Mesure |
|---|---|---|
| aucune saccade ni gel dus au streaming | lot en colonnes, étalé, dans une part de l'image | `bench/cmp-traversee` : zéro gel, pas plus de saccades qu'en traversée sans streaming ; `prep-monde-activation` : débit |
| aucun gel en retard | lointain montré, collision du lointain gardée | `bench/cmp-traversee` en disque lent : 0 gel contre les gels d'Unreal |
| décor immobile sans entité | instances de 014 ; corps cuits de 027 | temps d'entrée d'une cellule de 10⁴ rochers |
| lointain sans trou ni recouvrement | grappes marquées par cellule fille | `prep-monde-lointain` : pixels doubles ou vides pendant la traversée |
| serveur léger | streaming serveur par défaut | mémoire du serveur sur `cmp-traversee` à 16 clients |
| zéro travail à l'arrêt | cellules voulues recalculées seulement si une source change de quantum | C-5 : `idle_world_costs_nothing` |
| objets posés sauvegardés | identité stable et écart de cellule | test d'aller-retour : rocher cassé, cellule déchargée, rechargée |

## 4. Une recommandation pour chaque question de l'étude `001`

| Question | Recommandation | Raison |
|---|---|---|
| Q-1 taille de cellule | 64 m au niveau 0, portée 256 m ; chaque niveau double | aligné sur la tuile du terrain (030) ; le banc `prep-monde-cle` confirme |
| Q-2 cellule d'autorité en retard | ne jamais geler ; montrer le lointain ; garder la collision grossière du lointain ; ralentir seulement si le jeu le demande | D13, D15 ; `MO-F1` |
| Q-3 critère de bascule | erreur projetée à l'écran | leçon de Trillion3D ; même règle que la géométrie virtualisée |
| Q-4 source du lointain | niveau 0 depuis les objets d'origine ; niveau n+1 depuis les grappes du niveau n | construction en O(n) au lieu de O(n × niveaux) ; erreur bornée par la hiérarchie |
| Q-5 où vit la construction | dans un outil (`t3dd_world_build`), jamais dans le jeu livré | D10, règle « essais et outils hors du livré » |
| Q-6 décor vers objet de jeu | promotion à la demande : l'instance est masquée, l'entité naît à la même place, dans la même image | aucun saut ; noté dans l'écart |

## 5. Licences et brevets

- `meshopt` 0.7 (MIT) : déjà présent. Aucune dépendance neuve au jeu livré.
- Aucune bibliothèque tierce de streaming n'est prise.
- Brevets : la demande US 2010/0113159 (serveurs par zones) touche P9b, pas cette spec (T-MON-17).
  Aucune recherche de brevet sur la bascule du lointain ni sur la prédiction de streaming n'a été
  faite. **Non vérifié** : à porter au conseil avant les lots du lointain.

## 6. Ce qui n'est pas vérifié

- Le contenu détaillé de la présentation de The Witcher 4 (vidéo non lue).
- Le comportement réel d'Unreal en retard sur un disque lent (non lancé).
- Le gain du masquage par cellule fille : aucune source publique ; à mesurer.
- La mémoire des imposteurs ré-éclairables sur un monde entier.

## Sources (lues le 2026-12-19)

- Unreal Fest Orlando 2025, « Streaming Improvements for Dense Worlds in The Witcher 4 UE5 Tech Demo » :
  https://forums.unrealengine.com/t/talks-and-demos-streaming-improvements-for-dense-worlds-in-the-witcher-4-unreal-engine-5-tech-demo-unreal-fest-orlando-2025/2672458
- Documentation du greffon de géométrie rapide : https://dev.epicgames.com/documentation/unreal-engine/API/Plugins/FastGeoStreaming
- Unreal 5.6, annonce : https://forums.unrealengine.com/t/unreal-engine-5-6-released/2538952
- Feuillage Nanite (5.7) : https://dev.epicgames.com/documentation/en-us/unreal-engine/nanite-foliage
- Unreal 5.7, annonce : https://www.unrealengine.com/news/unreal-engine-5-7-is-now-available
- Grandes coordonnées d'Unreal : https://dev.epicgames.com/documentation/en-us/unreal-engine/large-world-coordinates-rendering-in-unreal-engine-5
- Modes de génération PCG : https://dev.epicgames.com/documentation/unreal-engine/using-pcg-generation-modes-in-unreal-engine
- meshoptimizer (exemple de hiérarchie de grappes dans le dossier de démonstration) : https://github.com/zeux/meshoptimizer
- A. Kapoulkine, « Billions of triangles in minutes », 2025-09-30 : https://zeux.io/2025/09/30/billions-of-triangles-in-minutes/
- X. Wu, Z. Zeng, J. Zhu, L. Wang, « Reshadable Impostors with Level-of-Detail for Real-Time Distant Objects Rendering », EGSR 2025 : https://diglib.eg.org/handle/10.1111/cgf70183
- Unity HDRP, rendu relatif à la caméra : https://docs.unity3d.com/Packages/com.unity.render-pipelines.high-definition@17.3/manual/Camera-Relative-Rendering.html
- Unity Entities, sections de scène : https://docs.unity3d.com/Packages/com.unity.entities@1.4/manual/streaming-scene-sections.html
- Godot, grandes coordonnées : https://docs.godotengine.org/en/stable/tutorials/physics/large_world_coordinates.html
- Godot, émuler la double précision sur la carte : https://godotengine.org/article/emulating-double-precision-gpu-render-large-worlds
- Vulkan, `VK_NV_partitioned_acceleration_structure` : https://docs.vulkan.org/features/latest/features/proposals/VK_NV_partitioned_acceleration_structure.html
- NVIDIA, RTX Mega Geometry, exemples Vulkan : https://developer.nvidia.com/blog/nvidia-rtx-mega-geometry-now-available-with-new-vulkan-samples
- Microsoft, préversion des structures partitionnées DirectX (2026-10-28) : https://devblogs.microsoft.com/directx/clas-ptlas-preview/
- M. Pharr, « Rendering in Camera Space(ish) », 2018 : https://pharr.org/matt/blog/2018/03/02/rendering-in-camera-space
