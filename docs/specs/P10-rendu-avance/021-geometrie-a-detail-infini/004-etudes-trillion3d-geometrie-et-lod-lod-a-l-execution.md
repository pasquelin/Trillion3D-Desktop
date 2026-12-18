# trillion3d-geometrie-et-lod — 3. LOD à l'exécution … 3.6 Dégradation sous pression
Index : [trillion3d-geometrie-et-lod.md](002-etudes-trillion3d-geometrie-et-lod.md)

## 3. LOD à l'exécution

### 3.1 Critère de sélection

- Seuil : `pixelError` du monde, **1 pixel par défaut** (`DEFAULT_PIXEL_ERROR`, `core/lod/policy.ts`).
  `0` garde les feuilles exactes (« source »). Préréglages `LOD_QUALITY` : `source` 0 px, `high` 1 px,
  `balanced` 4 px. Les niveaux de qualité du moteur (`smooth`, `balanced`, `fine`, `max`,
  `cinematic`) **ne touchent pas** `pixelError` : ils écrivent seulement `cutViewDistanceScale`
  (0,4 ; 0,6 ; 0,8 ; 1 ; 10 pour `cinematic`). Échelles de distance : classe 1, reprises de l'app de référence ; noms de niveaux : classe 2, origine à établir (table 10.0 de l'étude des niveaux de rendu).
- Seuil effectif = `pixelError / (biais d'upscale × échelle de qualité)`, avec :
  - biais d'upscale (`lodBiasFactor`, `cutLodBiasFollowsUpscale` vrai) : si le TAA reconstruit vers
    un affichage plus large, `min(largeur affichage / largeur rendue × 2^-cutLodBiasOffset,
    2^-cutLodBiasMin)` ; `cutLodBiasOffset` 0, `cutLodBiasMin` −2 (donc jusqu'à 4 fois plus fin) ;
  - échelle de qualité = `min(échelle de pression du pool, fraction du budget de temps GPU)`.
- Erreur projetée : l'erreur d'un cluster (mètres, échelle du placement par son **plus grand axe**,
  D-5) est transformée par sa sphère de LOD. Le shader compare `s · t <= F · échelle · E` où `s` est
  l'échelle d'arête projetée (profondeur × cosinus de l'angle à l'axe, minimale ou maximale sur la
  sphère, plan proche pris en compte, 1 en orthographique), `F` les pixels par unité à profondeur 1
  (moitié de l'échelle verticale de projection × hauteur de rendu), `t` le seuil. Écrit multiplié,
  pour qu'un seuil nul garde toute erreur non nulle. La version TypeScript de référence
  (`core/lod/screenErrorBound.ts`) donne un majorant certifié : `E = f·δ·√(w_m² + (p·(ℓ+ρ))²) /
  (w_m · w_{m−δ})` (δ erreur déformée, ρ rayon, ℓ distance de la sphère à l'axe), infini si la
  sphère atteint le plan proche ; la décroissance avec la distance garantit la monotonie de la coupe.
  `[à vérifier]` lequel des deux calculs fait foi côté GPU : la lecture montre `edgeScales` dans le
  shader et le majorant dans le miroir de test.

### 3.2 Parcours de la hiérarchie

1. **Arbre de placement** (groupes de `TREE_SPAN` placements, 64 d'après la description de
   `cutDrawDistanceCulling`, puis cellules) au-dessus de tous les placements ; boîtes du monde,
   refaites sur GPU par le bas.
2. Pour chaque placement, descente par **niveaux** de son arbre de culling (un arbre par niveau de
   DAG, 4 enfants par nœud, feuilles = parties de groupes sur une même page, un nœud porte boîte,
   boule de LOD, erreur de remplacement maximale, erreur propre minimale, premier enfant, nombre
   d'enfants, première page, nombre de pages). Les enfants d'un nœud n'entrent en file que si le nœud
   est gardé.
3. **Nœud gardé** si sa boîte (agrandie de la portée de déformation) rencontre le frustum et si
   l'erreur qu'il remplace se voit au seuil à sa boule de LOD.
4. **Feuille** : sa plus petite erreur propre ne se voit pas, même à sa plus proche, sauf si le
   groupe plus fin d'un cluster n'est pas résident (`cutMinLodCulling`) ; une feuille gardée et vue
   demande ses pages (première page, nombre, priorité).
5. **Cluster dessiné** : `résident && parentError > t && (ownError <= t || !résident(groupe fin))`.
   Le dernier terme garde le parent à l'écran tant que le groupe plus fin n'est pas arrivé : jamais de
   trou. La résidence est celle **fermée par groupe** (un groupe n'est résident que si tous ses
   clusters le sont).
6. Chaque vue (principale, ombres, cartes) a sa propre coupe ; les placements d'un même modèle
   partagent l'état de résidence (`PackedDag.shares`) : un million d'instances, un état.

### 3.3 Continuité entre niveaux : fissures et sauts visibles

- **Fissures** : impossibles entre clusters d'un même DAG puisque les arêtes partagées entre groupes
  sont verrouillées à chaque niveau ; entre deux maillages d'une même surface (tuiles, cellules
  fusionnées), le bord de coupe verrouillé joue ce rôle (2.6).
- **Recouvrement** : la règle de coupe couvre chaque surface exactement une fois ; une preuve « pas
  de trou » existe sur la coupe dessinée (`20814c9a2d`).
- **Sauts visibles** : aucun fondu entre niveaux. Le seuil de 1 pixel (`high`) rend la différence
  sous-pixel, et le TAA la lisse. Rien d'autre n'a été trouvé `[à vérifier]` : pas de dithering ni de
  morphing de sommets.
- **Bascule HLOD** : un acteur HLOD est dessiné « tant que sa cellule est visible et que la cellule
  qu'il remplace ne l'est pas » ; la bascule est **une image pour les deux côtés** (`worldFollow.ts`) :
  l'acteur d'un parent ne s'affiche jamais par-dessus ce que montre son enfant, aucune paire
  coplanaire n'est dessinée, et un acteur qui demande un échauffement (`hlodWarmupFrames` = 5)
  attend que sa géométrie et ses textures soient demandées pendant ces images avant d'être montré.

### 3.4 Culling

| Culling | Où | Réglage (défaut) |
|---------|----|------------------|
| Frustum (cellule, nœud, cluster) | GPU, descente | `cutFrustumCulling` (vrai) |
| Occlusion Hi-Z, **deux passes** | GPU | `cutTwoPassOcclusion` (vrai), `cutOcclusionCulling` (vrai) |
| Feuille trop grossière | GPU | `cutMinLodCulling` (vrai) |
| Distance de dessin par objet ou instance | GPU | `cutDrawDistanceCulling` (vrai), `cutViewDistanceScale` (1) |
| Plan de clip | GPU | `cutClipPlaneCulling` (vrai) |
| Boîte ne couvrant aucun centre de pixel | GPU, toutes passes | non réglable |
| Faces arrière | raster, par ligne de matériau à une face | pas de cône de normales (voir D-17) |

Occlusion en deux passes : (1) la passe principale teste cellules, nœuds, clusters contre la
**pyramide de profondeur de l'image précédente**, à la pose où cette image les a dessinés ; masqués,
ils sont gardés sur des listes « post » ; (2) le raster dessine les clusters de la passe principale,
la pyramide est reconstruite sur cette profondeur, la passe « post » reteste les éléments masqués à
la pose courante ; encore masqués, ils ne sont ni dessinés ni demandés. Première image, pyramide
refaite après redimensionnement, ou interrupteurs coupés : une passe, aucune occlusion. Une pyramide
« amorcée » (petit dessin de `hizPrime`, défaut `whenMissing`) évite l'image sans historique.

### 3.5 Où tourne chaque étape

| Étape | Lieu |
|-------|------|
| Seuil, uniformes de la coupe | CPU (fil principal), une fois par vue et par image |
| Descente, règle de coupe, occlusion, liste des visibles, demandes de pages, file d'éviction | GPU (compute) |
| Lecture du retour GPU (demandes triées, radix au-delà de quelques milliers de pages), priorités, victimes | CPU, un passage par image, en retard d'une ou plusieurs images |
| Décodage des paquets, contrôle de condensat | worker |
| Installation des pages | GPU, deux passes, un lot par tâche |
| Classement des clusters, raster matériel ou logiciel (groupes de 64 fils, 8 bits de sous-pixel, boîte de 64 pixels au plus par triangle) | GPU |
| Coupe CPU | **référence de test uniquement** (`geometry/cut/take.fixture.ts`) |

Choix du raster par cluster : matériel si sa boîte coupe le plan proche ou lointain, ou si son plus
long bord se projette à `hardwareRasterEdgePixels` = 32 pixels ou plus (au plus 64) à la plus proche
de sa sphère ; sinon logiciel. Faute d'atomique 64 bits dans le navigateur, le raster logiciel fait
deux phases (profondeur, puis identifiants).

### 3.6 Dégradation sous pression

- **Pool plein** : les demandes uniques en pourcentage des emplacements payés par le budget ; au-delà de
  `streamingQualityMaxPoolPercent` (85) deux mises à jour de suite, l'échelle chute de 3 % (×0,97) par
  mise à jour jusqu'à `streamingQualityMinScale` (0,3) ; en dessous de `streamingQualityMinPoolPercent`
  (70) trente mises à jour de suite, elle remonte de 1 % (×1,01). Au plancher, le pool saturé dessine
  les parents plus grossiers de ce qui ne tient pas.
- **Budget de temps GPU** : `cutEdgeScaleBudgetMs` (0 = aucun) et `cutEdgeScaleMinPercent` (30) font
  croître le seuil jusqu'à 3,33 fois.
- **Listes pleines** : `cutMaxNodes` 2 097 152, `cutMaxCandidateClusters` 16 777 216,
  `cutMaxVisibleClusters` 4 194 304 ; au-delà, le travail restant est abandonné, un avertissement nomme
  le haut-fond, et la vue coarsifie son seuil avec hystérésis jusqu'à tenir (`db75e4e8f6`, `913b13c527`).
- **Terrain** (hors DAG) : niveaux d'échantillonnage `2^L`, plus grossier niveau dont l'erreur est sous
  la distance de la boîte au seuil `pixelError`, remontée de niveau seulement au-delà de 10 % de plus
  (`COARSER_MARGIN`).

---

