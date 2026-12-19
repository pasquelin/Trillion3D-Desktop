# Étude de recherche — Textures virtuelles : état de l'art 2024-2026, chemins matériels, rétroaction, filtrage, brevets

| | |
|---|---|
| **Chantier** | P10 |
| **Date** | 2026-12-19 |
| **Pour** | la spec `textures-virtuelles` (`003-textures-virtuelles-sommaire-et-validation.md`) |
| **Règles suivies** | DEC-070 et DEC-313 (état de l'art vérifié sur internet), DEC-146 et DEC-167 (brevets lus avant de valider la rétroaction), DEC-061 (licences) |
| **Ce que l'étude ne répète pas** | le constat d'Unreal (`001-etude-reference.md`) ; l'étude du chargement en continu (`P4-…/017-…/003-…` §2.9, sources [S8] à [S33] et [S69] de cette étude), dont elle reprend les conclusions par renvoi |

Unreal est le concurrent à battre, jamais un modèle (DEC-069). Rien de cette étude ne vient de
son code. Chaque affirmation porte sa source. **[I]** marque une inférence de l'auteur. **[NV]**
marque un point non vérifié.

## 1. Ce que la recherche devait trancher

| Question de `001` | Ce que l'étude apporte | Section |
|---|---|---|
| Q-1 source du besoin | trois sources : écriture par le shader, retour matériel, prédiction ; mixte | §3 |
| Q-2 état stable | époques et écriture conditionnelle : rien n'est écrit quand tout est résident | §3.3 |
| Q-3 table de pages ou éparse matérielle | les trois API offrent l'éparse ; elle ne couvre ni le web ni les très grandes surfaces | §2 |
| Q-9 filtrage sans bruit | trilinéaire exact, ou filtrage stochastique amélioré (2024-2025) | §4 |
| Q-10 production par le GPU | composition en calcul, compression en calcul, sans lecture vers le processeur | §5 |
| Q-14 Metal sans tampon persistant | file de mise à jour des correspondances (Metal 4), copie tampon vers tuile | §2.2 |
| brevets (DEC-167) | quatre brevets lus : deux matériels, un sur la carte de résidence à fondu, un sur le retour natif | §6 |

## 2. Les ressources éparses matérielles

### 2.1 Ce que donnent les trois API

| API | Ce qui existe | Source |
|---|---|---|
| Direct3D 12 | ressources réservées, paliers 1 à 4 ; lecture avec code de résidence et borne de niveau minimal ; retour d'échantillonnage `MinMip` et `MipRegionUsed`, paliers 0,9 et 1,0 ; Microsoft conseille le palier 2 des ressources tuilées pour un streaming utile | [R7], [R8] ; `017` [S26] |
| Vulkan | images éparses (`sparseResidencyImage2D`), blocs standard de 64 Kio, queue de mips opaque ; les instructions `OpImageSparse*` rendent un code de résidence ; borne de niveau minimal héritée de `ARB_sparse_texture_clamp` ; aucune image n'est liée à sa création | [R9], [R10] ; `017` [S29] |
| Metal | textures éparses dès Apple6 (palier 1) ; palier 2 : **compteurs d'accès par tuile**, lus par l'encodeur de copie ; pages de 16, 64 ou 256 Kio ; Metal 4 : textures éparses « à placement » dont la **file de commandes** met à jour les correspondances | [R1], [R2], [R3], [R4] ; `017` [S8], [S9] |

**Compteurs d'accès de Metal (palier 2).** L'encodeur de copie lit un compteur par tuile d'une
région. Le GPU l'incrémente quand un échantillon manque dans ses caches internes. Apple propose de
lier une tuile quand le compte de sa région dépasse un seuil que l'application choisit [R1], [R2].
La lecture est un travail de la carte, puis une copie vers un tampon. Le compteur mesure les
**défauts de cache**, pas les pixels : il sous-estime une région bien mise en cache **[I]**.

**Mise à jour des correspondances.** Elle se fait sur la carte, de façon asynchrone, après la
soumission [R4]. Metal 4 la place sur la file (`updateTextureMappings`), avec un tas de type
« placement » ; un tas absent sert seulement à délier [R3], [R5]. Avant de libérer une texture
éparse, il faut délier toutes ses tuiles [R6].

### 2.2 Ce que l'éparse matérielle ne couvre pas

1. **Le web.** WebGPU n'a pas de ressource éparse (`017` §2.9, tableau des plateformes ; `374`
   partie 006 : « table de pages logicielle »).
2. **Les très grandes surfaces.** Une texture éparse reste une texture : son côté est borné par le
   côté maximal d'une texture de l'appareil. Une surface de terrain de 10 km à 10 texels par
   centimètre compte 10⁶ texels de côté [R11]. Il faut donc une indirection au-dessus de
   l'éparse **[I]**.
3. **Certains appareils Android** : éparse variable ou absente **[NV]** (`017` §2.9).
4. **Écrire un format à blocs depuis un calcul.** Metal n'expose pas l'aliasing d'une vue de calcul
   sur un format à blocs (`001` §4.6). Une page produite par le GPU s'encode dans un tampon, puis
   se copie dans la tuile **[I]**.

**Conclusion.** Deux chemins sous une seule interface : éparse matérielle là où elle existe ; table
de pages logicielle ailleurs. C'est DEC-167 et T-IO-9. Une **grille de zones** logicielle se pose
au-dessus des deux pour les surfaces plus grandes qu'une texture **[I]**.

### 2.3 Le surcoût de la bordure

Une page de 128 texels avec 4 texels de bordure coûte 12,9 % de texels en plus
((136² − 128²) / 128²) (`017` §2.9). L'éparse matérielle filtre entre tuiles voisines de la
même texture : **aucune bordure** **[I]**, et l'anisotropie n'est plus bornée par la bordure.

## 3. Le besoin : d'où vient la liste des pages voulues

### 3.1 Trois sources

| Source | Avantage | Limite | Source |
|---|---|---|---|
| écriture par le shader (identifiant de page, compteur atomique) | portable, exacte au pixel | dépend de l'échantillonnage, une image de retard au moins | van Waveren 2012 (`017` [S30]) ; Barrett 2008 [R12] |
| retour matériel (Direct3D 12 `MinMip`, compteurs de Metal) | aucun code dans le shader de matière | Direct3D 12 et Metal palier 2 seulement ; Metal compte les défauts de cache | [R7], [R1] |
| prédiction (taille projetée, mouvement de caméra) | aucune image de retard | grossière ; ne voit pas l'occlusion | `017` §3.27 |

**Conclusion.** Mixte. La prédiction de `017` fixe un plancher par texture. Le shader affine par
page. Le retour matériel remplace le shader là où un banc le montre moins cher (`017` §2.9, C).

### 3.2 Réduire les écritures : dédoublonnage par vague

Le modèle de shader 6.5 de Direct3D ajoute `WaveMatch` et `WaveMultiPrefix*`. La spécification les
présente pour « dédoublonner des flux de données » et « fusionner des accès mémoire » [R13].
Vulkan a des opérations de sous-groupe équivalentes ; Metal a des opérations SIMD **[NV pour la
forme exacte]**. Une vague de 32 à 64 pixels voisins demande souvent la même page : un seul pixel
écrit pour toute la vague **[I]**. Le travail « Collaborative Texture Filtering » (2025) emploie la
même communication par vague pour partager des texels entre pixels, « sans trafic mémoire » [R16].

### 3.3 N'écrire que ce qui manque

Le shader lit déjà l'entrée de la table de pages pour échantillonner. Cette entrée dit quel niveau
est résident. Le shader peut donc **n'écrire une demande que si le niveau voulu est plus fin que
le niveau résident** **[I]**. Quand tout est résident, le tampon reste vide. La compaction se lance
alors par un dispatch indirect à zéro groupe, et la lecture vers le processeur se réduit à un
compteur de 4 octets. Avec des époques (vue, visibilité, matières) immobiles, le shader saute même
le calcul (un uniforme). C'est la réponse à `VTX-F1` et à Q-2.

**L'âge des pages** se garde sur la carte : un tampon d'horodatage par page physique, écrit
seulement si sa valeur diffère de l'époque courante **[I]**. Le choix des pages à évincer devient
une sélection des plus vieilles sur la carte (tri par base de `333`), lue une image plus tard, et
seulement quand la réserve libre baisse. Cela retire la mise à jour LRU par page du processeur
(`VTX-F1`, `VTX-F9`).

## 4. Le filtrage

| Méthode | Qualité | Coût | Source |
|---|---|---|---|
| trilinéaire exact : deux pages, deux niveaux | stable à l'arrêt et en capture | deux lectures de table, deux lectures d'atlas | classique |
| niveau tiré au hasard, lissé par l'image temporelle (Unreal) | bruit visible sans lissage temporel ; instable en pause | une lecture | `001` `VTX-F13` (second) ; `017` [S32] |
| filtrage stochastique « après le shading » | « plus exact » que filtrer avant la BSDF ; une seule lecture ; gains de 1,60× (trilinéaire) et 2,77× (tricubique) dans leur cas | une lecture par échantillon | Pharr, Wronski, Salvi, Fajardo, I3D 2024, meilleur article [R14] |
| filtrage stochastique avec réemploi d'échantillons | corrige le crénelage en agrandissement ; partage des texels entre pixels voisins | faible surcoût | Wronski, I3D 2025 [R15] |
| filtrage collaboratif par vague | partage des texels décodés dans la vague, sans trafic mémoire | opérations de vague | Akenine-Möller, Ebelin, Pharr, Wronski, 2025 [R16] |
| éparse matérielle | filtrage matériel complet, anisotropie entière | une lecture, plus la borne de niveau | [R8], [R9] |

**Conclusion.** Sur le chemin éparse : filtrage matériel. Sur le chemin à table : trilinéaire exact
aux niveaux de rendu `haut` et `sans plafond`, et en film ; stochastique avec réemploi aux niveaux
plus bas, pour une lecture de moins. Le banc `prep-vt-filtrage` le confirme **[I]**.

## 5. La production des pages par la carte graphique

### 5.1 Composer en calcul

Trois studios convergent vers une carte d'indices de matière plus une texture virtuelle pour le sol
(Ubisoft, Activision, Sucker Punch ; étude `017` de `030` §2.3). Far Cry 4 (GDC 2015) atteint 10
texels par centimètre sur 10 km × 10 km, « 20 fois » la résolution d'une texture virtuelle
classique, par une texture virtuelle **adaptative** [R11]. Frostbite (GDC 2012) cite la texture
virtuelle procédurale comme optimisation du terrain [R17]. Aucun exposé de 2023 à 2026 sur la
rétroaction n'a été trouvé par les requêtes de cette étude **[NV]**.

`030` §3.26 fixe déjà notre forme : le sol compose une page en un calcul. La composition sur la
carte, demandée par une liste de la carte, n'a pas besoin du processeur **[I]** : demande, tirage
d'une page libre dans une liste de la carte, composition par dispatch indirect, mise à jour de la
table, dans la même soumission.

### 5.2 Compresser en calcul

| Encodeur | Formats | Licence | Source |
|---|---|---|---|
| Betsy (Matías Goldberg, pour Godot) | BC1, BC3, BC4, BC5, BC6H, ETC1, ETC2, EAC ; vise la qualité | **non lue** **[NV]** | [R18] |
| `astc_encoder` (niepp) | ASTC 4×4 et 6×6 en calcul Direct3D | **non lue** **[NV]** | [R19] |
| `gputex` | BC7, BC5, BC1, ASTC 4×4 en calcul WebGPU | **non lue** **[NV]** | [R19] |
| Basis Universal | transcodage, pas d'encodage depuis les pixels | Apache-2.0 | [R19] |

**Conclusion.** Aucun encodeur sur la carte, sous licence lue et admise, ne couvre BC7, BC5, BC4
et ASTC 4×4 en même temps. Nous écrivons notre encodeur en Slang : sous-ensemble rapide de chaque
format (BC7 mode 6, BC5, BC4, ASTC 4×4 à une partition) **[I]**. Les encodeurs cités servent
d'étalon de qualité seulement, sans code repris. Le banc `prep-vt-compression` mesure l'écart
(FLIP) et le temps.

## 6. Brevets lus (DEC-146, DEC-167)

Lecture de l'auteur, pas un avis juridique. Le conseil en brevets de DEC-167 relit avant la sortie.

| Brevet | Titulaire, état | Ce que dit la revendication 1 | Conséquence pour nous | Source |
|---|---|---|---|---|
| US 10 388 058 B2 « Texture residency hardware enhancements » | Microsoft ; **actif, fin estimée le 2037-09-15** | une **carte de résidence** échantillonnée donne le niveau résident **et une part fractionnaire** qui sert à **fondre** vers le niveau suivant ; la carte est mise à jour avec cette part | **ne pas** ranger de part fractionnaire de fondu dans une carte de résidence lue par le shader. Notre carte de niveau résident est **entière** ; l'arrivée d'un niveau ne se fond pas par la carte (Q-VT-1) | [R20] |
| US 12 106 418 B2 « Sampling for partially resident textures » | AMD ; actif, fin estimée le 2040-11-29 | une **instruction du processeur** porte un descripteur de carte de résidence et lit la texture partiellement résidente | procédé du matériel ; nous appelons l'API, nous n'écrivons pas d'instruction | [R21] |
| US 12 412 332 « retour d'échantillonnage natif » | Intel ; délivré le 2025-09-09 | titre seul lu (`017` [S69]) **[NV]** | parle du matériel ; notre écriture par shader est un autre procédé, à relire par le conseil | `017` [S69] |
| « Sparse texture systems and methods » (US 8 681 169, 8 823 724, 8 860 743) | NVIDIA (titulaire **[NV]**) ; état **[NV]** | lecture bornée au niveau résident le plus fin, puis seconde lecture bornée | procédé du matériel et de l'API ; notre borne passe par l'API | [R22] |

**Ce qui est antérieur à tous ces brevets.** La table de pages en texture, la bordure, la rétroaction
par le shader et le repli sur l'ancêtre résident sont publiés en 2008 et 2009 (Barrett, GDC 2008
[R12] ; van Waveren 2009 et 2012, `017` [S30]) **[I]**.

## 7. Ce que l'étude retient

| N° | Choix | Raison | Banc |
|---|---|---|---|
| R-1 | deux chemins sous une interface ; grille de zones logicielle au-dessus | §2.2 | `prep-eparse-contre-table` |
| R-2 | besoin mixte : plancher de `017`, écriture conditionnelle par le shader, retour matériel en option | §3 | `prep-retroaction` |
| R-3 | écriture seulement si le niveau voulu manque ; dédoublonnage par vague ; dispatch indirect | §3.2, §3.3 | `prep-retroaction` (coût au repos) |
| R-4 | âge des pages sur la carte, éviction choisie sur la carte | §3.3 | `prep-vt-eviction` |
| R-5 | filtrage matériel sur l'éparse ; trilinéaire exact ou stochastique avec réemploi sur la table | §4 | `prep-vt-filtrage` |
| R-6 | production et compression des pages sur la carte, sans processeur | §5 | `prep-vt-production`, `prep-vt-compression` |
| R-7 | carte de niveau résident entière, aucun fondu porté par elle | §6 | revue du conseil |

## 8. Ce qui n'a pas été vérifié

- La forme exacte des fonctions éparses du langage de Metal (`sparse_sample`, borne de niveau) : la
  spécification de 2026-06-04 n'a été vue que par sa table des matières [R23] **[NV]**.
- Le comportement des compteurs d'accès de Metal sur une tuile **non liée** **[NV]**.
- Les licences de Betsy, `astc_encoder` et `gputex` **[NV]**.
- Les brevets NVIDIA de 2012 : titulaire, état et revendications **[NV]**.
- Un exposé récent (2023-2026) sur la rétroaction d'une texture virtuelle dans un jeu publié :
  aucun trouvé **[NV]**.
- Tous les chiffres viennent des auteurs cités, sur leurs machines. Aucun n'est une mesure de notre
  moteur.

## 9. Sources (lues le 2026-12-19)

- [R1] Apple, `getTextureAccessCounters(_:region:mipLevel:slice:resetCounters:countersBuffer:countersBufferOffset:)`, https://developer.apple.com/documentation/metal/mtlblitcommandencoder/gettextureaccesscounters(_:region:miplevel:slice:resetcounters:countersbuffer:countersbufferoffset:)
- [R2] Apple, « Estimating how often a texture region is accessed », https://developer.apple.com/documentation/metal/estimating-how-often-a-texture-region-is-accessed ; `MTLTextureSparseTier`, https://developer.apple.com/documentation/metal/mtltexturesparsetier
- [R3] Apple, page de référence `MTL4CommandQueue.updateTextureMappings(_:heap:operations:count:)`, https://developer.apple.com/documentation/metal/mtl4commandqueue/updatetexturemappings:heap:operations:count: ; forme Swift `updateMappings(texture:heap:operations:)`, https://developer.apple.com/documentation/metal/mtl4commandqueue/updatemappings(texture:heap:operations:) ; le tas est de type `MTLHeapType.placement`
- [R4] Apple, « Assigning memory to sparse textures », https://developer.apple.com/documentation/metal/assigning-memory-to-sparse-textures
- [R24] Apple, table des capacités de Metal : textures éparses dès Apple6 ; textures éparses « à placement » de Metal 4 dès Apple8, https://developer.apple.com/metal/capabilities/ (lue le 2026-12-19)
- [R25] Unreal, documentation publique « Runtime Virtual Texturing » (volume, sortie et lecture par la matière, options par composant) et « Streaming Virtual Texturing » (UDIM), https://dev.epicgames.com/documentation/en-us/unreal-engine/runtime-virtual-texturing-in-unreal-engine , https://dev.epicgames.com/documentation/en-us/unreal-engine/streaming-virtual-texturing-in-unreal-engine (lues le 2026-12-19)
- [R5] Apple, WWDC 2025, séance 254 (Metal 4), https://developer.apple.com/videos/play/wwdc2025/254/
- [R6] Apple, forum « Sparse Texture Writes », https://developer.apple.com/forums/thread/785866 ; « Managing sparse texture memory », https://developer.apple.com/documentation/metal/managing-sparse-texture-memory
- [R7] Microsoft, « Sampler Feedback » (spécification), https://microsoft.github.io/DirectX-Specs/d3d/SamplerFeedback.html
- [R8] Microsoft, `D3D12_SAMPLER_FEEDBACK_TIER`, https://learn.microsoft.com/windows/win32/api/d3d12/ne-d3d12-d3d12_sampler_feedback_tier ; Intel, exemple « SamplerFeedbackStreaming », https://github.com/GameTechDev/SamplerFeedbackStreaming (licence **[NV]**)
- [R9] Khronos, Vulkan, « Sparse Resources », https://docs.vulkan.org/spec/latest/chapters/sparsemem.html
- [R10] Khronos, Vulkan, « Image Operations » (codes de résidence), https://docs.vulkan.org/spec/latest/chapters/textures.html ; `ARB_sparse_texture_clamp`
- [R11] Ka Chen (Ubisoft), « Adaptive Virtual Texture Rendering in Far Cry 4 », GDC 2015, https://gdcvault.com/play/1021761/Adaptive-Virtual-Texture-Rendering-in
- [R12] Sean Barrett, « Sparse Virtual Textures », GDC 2008 ; « Advanced virtual texture topics », SIGGRAPH 2008, https://www.advances.realtimerendering.com/s2008/
- [R13] Microsoft, HLSL Shader Model 6.5 (`WaveMatch`, `WaveMultiPrefix*`), https://microsoft.github.io/DirectX-Specs/d3d/HLSL_ShaderModel6_5.html
- [R14] M. Pharr, B. Wronski, M. Salvi, M. Fajardo, « Filtering After Shading With Stochastic Texture Filtering », I3D 2024, https://research.nvidia.com/labs/rtr/publication/pharr2024stochtex
- [R15] B. Wronski, « Improved Stochastic Texture Filtering Through Sample Reuse », I3D 2025, https://arxiv.org/abs/2504.05562
- [R16] T. Akenine-Möller, P. Ebelin, M. Pharr, B. Wronski, « Collaborative Texture Filtering », 2025, https://arxiv.org/abs/2506.17770
- [R17] EA Frostbite, « Terrain in Battlefield 3 », GDC 2012, https://media.contentapi.ea.com/content/dam/eacom/frostbite/files/gdc12-terrain-in-battlefield3.pdf
- [R18] Godot, « Betsy GPU texture compressor », https://godotengine.org/article/betsy-gpu-texture-compressor/
- [R19] https://github.com/niepp/astc_encoder ; https://github.com/verekia/gputex ; Basis Universal (README)
- [R20] US 10 388 058 B2, https://patents.google.com/patent/US10388058B2/en
- [R21] US 12 106 418 B2, https://patents.google.com/patent/US12106418B2/en
- [R22] résultats de l'office américain des brevets : US 8 681 169, US 8 823 724, US 8 860 743 (titres et extraits seulement)
- [R23] Apple, Metal Shading Language Specification (version de 2026-06-04), https://developer.apple.com/metal/Metal-Shading-Language-Specification.pdf
