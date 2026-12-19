# Textures virtuelles — 3.1 à 3.9 : chemins, zones, pages, réserves, table, échantillonnage, table des chemins

Index : [003-textures-virtuelles-sommaire-et-validation.md](003-textures-virtuelles-sommaire-et-validation.md)

## 3. Architecture

### 3.1 Vue d'ensemble : une image

Une **texture virtuelle** est une surface de `W × H` texels, rangée en **pages** carrées, à tous les
niveaux de détail. Seules les pages utiles sont en mémoire. Un **producteur** fournit chaque page.
Le tableau suit une image N, du point de service à la fin de la soumission.

| Étape | Qui | Où | Ce qui se passe | Coût au repos |
|---|---|---|---|---|
| 1. époques | processeur, point de service de N | `t3dd_virtual_texture` | compare six époques (§3.19) ; fixe le drapeau `feedback_on` des constantes de vue | une comparaison |
| 2. clôture | processeur | idem | sonde la clôture de la copie de N−1 (010 §3.13), sans attente ; si elle est franchie, lit le compteur et la liste des demandes **du disque** | rien : aucune copie n'est en vol |
| 3. demandes du disque | processeur, tranches sur les workers | idem, client de 017 | dédoublonne, pèse, rend les unités à 017 (§3.11.2) | rien |
| 4. pages arrivées | processeur, nœud exclusif du service | idem | les tuiles lues par 017 entrent dans la file de copie (§3.12.1) | rien |
| 5. `vt_produce` | carte | passe de calcul | lit les demandes **carte** de N−1 ; tire des pages libres ; lance les producteurs de calcul et de dessin ; encode ; copie (§3.11.1) | dispatch indirect à zéro groupe |
| 6. `vt_table_update` | carte | passe de calcul ; file de mise à jour des correspondances au chemin éparse | écrit les entrées neuves dans la table ou la carte de niveau (§3.7) | dispatch à zéro groupe |
| 7. passe de matière | carte | 014 (tampon de visibilité) | `vt_sample` lit et filtre ; écrit une demande **seulement** si la page voulue manque (§3.10) | aucune écriture |
| 8. `vt_compact` | carte | passe de calcul | sépare les demandes carte et disque, compacte, copie le compteur et la liste du disque vers l'anneau de lecture (§3.11) | dispatch à zéro groupe ; 4 octets copiés seulement si `feedback_on` |

Les étapes 5 à 8 sont des passes déclarées au graphe de rendu (012), dans cet ordre, avant et après
la passe de matière. Les étapes 1 à 4 tournent dans le lot de service de 017 (§5).

### 3.2 Module au choix (DEC-101)

**Module `virtual_texture`, crate `t3dd_virtual_texture`.** Il dépend de `gpu`, `render_graph`,
`renderer`, `material` et `streaming`. Il est **actif par défaut** dans un nouveau projet
(question Q-VT-4, §13.5 de la partie 008). Raison : sans texture virtuelle déclarée, il ne coûte
rien ; avec elles, le sol de 030 passe de douze lectures à deux ou trois par pixel.

| Situation | Ce qui se passe |
|---|---|
| module non choisi | ni compilé ni chargé. Une recette `cook.texture.virtual = true` se cuit en texture ordinaire, bornée par `cook.texture.max_size` (018), avec un avertissement de cuisson. Le sol prend son chemin direct (030 §3.26). Les commandes `vt.*` et les réglages `vt.*` n'existent pas. Une scène qui les nomme se charge ; la commande répond `module_absent`. |
| module choisi, aucune texture virtuelle | aucune passe déclarée, aucune réserve, aucune mémoire hors du code : `vt_off_costs_nothing` |
| module choisi, éteint en jeu (`vt.enabled = false`) | les textures virtuelles se servent à leur niveau résident, figées ; aucune passe ; aucune demande |
| poids dans le jeu livré | une crate, ses programmes Slang ; mesuré par le banc de poids de 023 |

### 3.3 Deux chemins sous une interface (T-RND-8, DEC-167, Q-3)

Chaque texture virtuelle prend **un chemin**, écrit dans son descripteur :

| Chemin | Quand | Page | Bordure | Où vit la page | Ce qui traduit l'adresse |
|---|---|---|---|---|---|
| **éparse** | capacité `[sparse]` lue (010 §3.17), format admis par l'API, `vt.path` = `auto` ou `sparse`, et banc `prep-eparse-contre-table` favorable sur la plateforme | une tuile de l'API (forme par format, profil de 018) | aucune | la texture éparse de la zone, adossée aux tuiles d'un tas de la réserve | l'API ; une **carte de niveau résident** entière borne le niveau lu (§3.7.2) |
| **table** | partout ailleurs (web, appareils sans éparse) ; ou `vt.path = table` | `vt_page_texels` de la recette (défaut 128) | `vt_border_texels` (défaut 4) | un atlas de la réserve | une **table de pages** par zone (§3.7.1) |

**La règle `auto`** se fixe une fois au démarrage, par famille de format : le chemin éparse si la
capacité est là et si le banc `prep-eparse-contre-table` de la plateforme l'a désigné (le résultat
du banc est un fait de plateforme publié, `vt.path.measured`) ; sinon la table. Le choix est dit par
l'événement `vt.path_chosen` et lu par `vt.status`.

**Ce qui est commun aux deux chemins** : le registre, les zones, les producteurs, le besoin, la
réserve et son budget, l'éviction, l'invalidation, les commandes. Le chemin ne change que la
traduction d'adresse et la forme d'une page.

**Ce qui reste à 017.** Une texture **ordinaire** diffusée par mips entiers reste à 017 (§3.29) : ses
mips se lient en entier. Une texture **virtuelle** lie ses tuiles une à une, selon le besoin. Les
deux emploient la même liaison de tuiles de `t3dd_streaming` (demande `R-VT-1`, §13.3 de la partie
008).

### 3.4 Grille de zones : les surfaces plus grandes qu'une texture (Q-4, CL-9, D12)

Une texture éparse a le côté maximal d'une texture de l'appareil (lu au démarrage). Une surface de
terrain peut compter 10⁶ texels de côté (étude `002` §2.2). Une grille de **zones** se pose donc
au-dessus des deux chemins.

- **Côté d'une zone** `Z` = la plus petite des deux valeurs : côté maximal lu de l'appareil,
  `vt.zone.max_texels` (défaut 16 384). `Z` est une puissance de deux.
- **Zones** : `⌈W / Z⌉ × ⌈H / Z⌉`. Chaque zone a sa texture éparse ou sa table de pages, créée
  seulement quand une page de la zone est demandée.
- **Vue d'ensemble** : les niveaux où toute la surface tient dans `Z` forment une **zone racine**
  unique, toujours présente. Un niveau grossier ne passe jamais par l'indirection.
- **Indirection de zone** : un tampon de `u32` par texture, une entrée par zone ; valeur = index du
  descripteur de la zone dans la table des ressources (010 §3.8), ou « absente ». Une zone absente se
  sert par la zone racine.
- **Une seule zone** (`W` et `H` ≤ `Z`) : le descripteur le dit ; `vt_sample` saute la lecture de
  l'indirection, par une branche uniforme.
- **Précision** : une adresse est un couple (zone entière, coordonnée locale en `f32` dans la zone).
  Aucune coordonnée en `f32` ne dépasse une zone. Les producteurs et les appelants du monde (030)
  passent la position relative à la caméra ; `vt_sample_world` en tire la zone par division entière
  (essai `vt_zone_precision_at_100_km`).
- **Plafonds** : 2¹⁶ pages par axe dans une zone ; l'index de zone est un `u32`. Aucun plafond
  d'espaces : chaque table est une ressource de la table sans liaison (fin de CL-4).

#### 3.4.1 Textures UDIM : une tuile UDIM, une zone

Une texture UDIM est un groupe de fichiers nommés `nom.<1001 + u + 10 v>.ext` : chaque fichier couvre
le carré `[u, u+1] × [v, v+1]` des coordonnées de texture. Unreal l'importe en un seul asset de
texture virtuelle du disque, et admet des tuiles de tailles différentes (documentation publique
d'Unreal, « Streaming Virtual Texturing », lue le 2026-12-19).

- **La grille de zones la porte** : la tuile UDIM `(u, v)` est la zone `(u, v)`. Le côté de zone vaut
  la plus grande tuile du groupe, borné par `Z`.
- **Tuiles de tailles différentes** : une tuile plus petite a moins de niveaux ; sa zone sert son
  niveau le plus fin pour tous les niveaux plus fins, sans mémoire de plus (même règle que la
  résolution d'une zone adaptative, §3.17).
- **Tuile absente** : zone « absente » ; elle se sert par la couleur de repli de la couche, dite par
  `vt.get` (aucune donnée n'existe à cet endroit).
- **Échantillonnage** : `vt_sample` tire la zone de la partie entière des coordonnées ; la partie
  fractionnaire est la coordonnée locale. Aucune lecture de plus qu'une texture à plusieurs zones.
- **Import en groupe** : demande `R-VT-9` à 018 (partie 008 §13.3). Essai
  `vt_udim_tiles_map_to_zones`.

### 3.5 Pages et bordures (Q-5, `VTX-F14`, CL-11, CL-12)

| Chemin | Forme d'une page | Source de la forme | Changeable sans recuire ? |
|---|---|---|---|
| éparse | tuile standard de l'API pour le format : 64 Kio (256 × 256 texels en blocs de 16 octets ; 512 × 256 en blocs de 8 octets), ou la page de Metal lue au démarrage (017 §3.29) | profil de plateforme de 018 (`PlatformProfile::sparse_tile`) | non : elle suit le matériel ; la cuisson la suit déjà (018 §3.43.1) |
| table | `vt_page_texels` (puissance de deux, défaut 128) + 2 × `vt_border_texels` (défaut 4, multiple de 4 pour les blocs) | réglages de recette `cook.texture.vt_page_texels`, `cook.texture.vt_border_texels` par profil | non pour le disque (recuisson incrémentale de la seule recette, D10) ; oui pour une texture produite (réglage de son producteur) |

- **Alignement.** Une texture virtuelle n'est pas alignée dans un espace partagé : elle a ses tables
  à elle. Il n'y a ni fragmentation d'un allocateur d'adresses, ni rognage d'une couche étroite (fin
  de CL-12). Les couches d'une même texture ont la même taille de page : la recette le vérifie.
- **Tailles quelconques.** `W` et `H` n'ont pas besoin d'être des puissances de deux ; la dernière
  page d'une rangée est complétée par répétition du bord (octets fixés, 018 §3.43.1).
- **Anisotropie au chemin à table** : bornée par `vt.table.max_anisotropy` (défaut 4, égal à la
  bordure par défaut) ; la borne effective vaut le plus petit de ce réglage, de la bordure de la
  texture et de `material.texture.anisotropy` (015). Une borne réduite est dite par `vt.status`.

### 3.6 Réserves physiques (`VTX-F12b`, CL-5, CL-13)

- **Une réserve par famille de format** : blocs de 16 octets (BC7, BC6H, BC5, ASTC 4×4), blocs de
  8 octets (BC4, BC1), non compressés (`RGBA8`, `R16F`, pour les couches qui le demandent). La liste
  des familles vient du profil de 018 et de `vt.produce.formats`.
- **Mémoire par blocs** : une réserve est une suite de **blocs** de `stream.gpu.heap_block_bytes`
  (017, défaut 64 Mio). Elle grandit ou rend un bloc au point de service, jamais en entier.
  **Aucune recréation** d'une texture virtuelle quand la taille change (essai
  `vt_pool_resize_recreates_nothing`).
- **Chemin éparse** : un bloc est un tas éparse. Ses tuiles se lient à n'importe quelle texture
  éparse de la famille. Par plateforme :

  | Plateforme | Palier lu au démarrage | Forme du bloc | Mise à jour des correspondances |
  |---|---|---|---|
  | Metal 4, Apple8 et plus | textures éparses « à placement » (table des capacités d'Apple, lue le 2026-12-19) | tas `MTLHeapType.placement` | `MTL4CommandQueue.updateTextureMappings`, sur la file |
  | Metal, Apple6 et Apple7 | textures éparses classiques (dès Apple6) | tas `MTLHeapType.sparse` | encodeur d'état des ressources (`MTLResourceStateCommandEncoder`) |
  | Metal avant Apple6 | aucune | — | chemin à table |
  | Direct3D 12 | ressources réservées, palier ≥ 2 | tas pour ressources réservées | `UpdateTileMappings` sur la file de copie |
  | Vulkan | `sparseResidencyImage2D` | mémoire liée | `vkQueueBindSparse` |

  Le palier se lit au démarrage (DEC-148) ; aucun appareil n'est supposé.
- **Chemin à table** : un bloc porte un **atlas** (texture 2D placée dans le bloc) de
  `⌊√(octets du bloc / octets d'une page)⌋²` pages au plus, avec bordure. Un atlas neuf entre dans la
  table des ressources ; une adresse physique vaut (index d'atlas, x, y).
- **Couches.** Une texture a de 1 à `vt.layers.max` couches (défaut 4, borne 8 ; couleur, normale,
  rugosité-métal-occlusion, émission…). Les couches d'une même texture forment un **groupe** : leurs
  pages ont les mêmes coordonnées dans des atlas jumeaux, une lecture de table suffit (comme INV-9).
  Au chemin éparse, chaque couche est sa propre texture éparse ; une seule carte de niveau sert
  toutes les couches, parce qu'elles se lient ensemble.
- **Forme tassée à deux couches** (pour le sol de 030 et toute texture produite qui la choisit) :
  couche 0 en BC7 ou ASTC : couleur de base RVB, rugosité en A ; couche 1 en BC7 ou ASTC : normale X
  et Y en R et V, occlusion en B, hauteur de mélange en A. Le métal vaut 0. Une palette de sol qui
  porte du métal prend la forme à trois couches (couleur, normale en BC5, rugosité-métal-occlusion),
  dite par `vt.get`. L'écart de qualité d'une normale en BC7 face au BC5 se mesure par
  `prep-vt-compression`. C'est la forme qui tient la promesse de 030 (§3.8.5).
- **Budget** : 017 donne la cible du genre `Gpu` (017 §3.26). Ce design rend à 017, comme client,
  les octets voulus de chaque réserve (§3.14). Il ne prend jamais un pourcentage fixe de la mémoire.
- **Adresse 0 réservée** : la page physique 0 de chaque réserve à table vaut « non liée » (INV-1) ;
  elle porte la couleur de repli de la famille.

### 3.7 Traduction d'adresse

#### 3.7.1 Table de pages (chemin à table)

- Une **texture entière** `R32_UINT` par zone, avec une chaîne de niveaux : un texel par page et par
  niveau. Elle se crée à la taille de la zone (aucune croissance ni recréation, CL-2).
- **Entrée** (32 bits) : index d'atlas (8 bits), x de page (8), y de page (8), niveau servi (5),
  drapeaux (3 : « non liée », « en retard », « version périmée »). 0 = non liée (INV-1).
- **Règle de remplissage (INV-4)** : une entrée non liée d'un niveau fin porte l'entrée de son
  meilleur ancêtre résident. Une lecture rend toujours la meilleure page disponible.
- **Mise à jour** : la passe `vt_table_update` (calcul) lit la liste des changements de l'image
  (liaisons, retraits). Pour une liaison au niveau `l`, elle écrit l'entrée au niveau `l`, puis
  l'empreinte aux niveaux plus fins dont l'entrée sert un niveau plus grossier que `l`. L'empreinte
  vaut 4^Δ texels pour Δ niveaux. Au-delà de `vt.table.fill_max_levels` (défaut 6), le reste de
  l'empreinte se remplit aux images suivantes, sous budget ; entre-temps, ces entrées servent un
  ancêtre plus grossier, juste et compté (`vt.stats.fill_pending`).
- **Retrait** : les entrées qui servaient la page retirée reprennent l'entrée de son parent. Le
  parent est résident : il ne part jamais avant ses enfants (§3.14).
- Aucune passe par niveau ni par couche ; aucun quad dessiné.

#### 3.7.2 Carte de niveau résident (chemin éparse)

- Une texture `R8_UINT` par zone : un texel par tuile du niveau 0 ; valeur = niveau le plus fin
  **résident** à cet endroit, **entier**.
- La passe `vt_table_update` l'écrit avec la même règle d'empreinte que la table.
- **Aucune part fractionnaire** : aucune valeur de fondu n'est rangée dans cette carte (brevet
  US 10 388 058, étude `002` §6 ; question Q-VT-1).
- La mise à jour des correspondances se fait **avant** l'écriture de la carte, dans la même
  soumission : la carte ne promet jamais un niveau non encore lié.
- **Bord d'une tuile : dilatation entière.** Le filtre du matériel lit aussi les texels de la tuile
  voisine au même niveau. Si la voisine est moins résidente, ces texels sont faux. La carte range donc
  à chaque texel le **niveau le plus grossier** parmi la tuile et ses huit voisines (maximum entier des
  niveaux résidents). `vt_table_update` calcule ce maximum à l'écriture, pour la tuile changée et ses
  voisines. La lecture ne fait ni fondu ni filtre : une seule lecture entière, comme avant.
  - **Condition** : l'empreinte du filtre à son niveau tient dans une tuile voisine. Elle tient :
    l'anisotropie la plus forte (16) lit au plus quelques dizaines de texels, contre 128 à 256 texels
    de côté de tuile.
  - **Prix** : au bord d'une zone moins résidente, la tuile voisine sert un niveau plus grossier
    jusqu'à l'arrivée de sa voisine. La demande du shader porte toujours le niveau voulu, donc la
    voisine se demande.
  - **Brevet** : le conseil en brevets relit ce point face à US 10 388 058 avant la sortie (DEC-167).
    La carte reste entière, sans part fractionnaire ni fondu (§13.2 de la partie 008).
  - **Essai** `vt_sparse_tile_edge_no_wrong_texels` : une tuile résidente au niveau 0, sa voisine au
    niveau 2 ; aucun texel du bord ne diffère de l'image tout résident filtrée au niveau servi.

### 3.8 Échantillonnage et filtrage

#### 3.8.1 La fonction `vt_sample` (EX-1, demande de 015)

`sample_material_texture` (015 §3.19) appelle `vt_sample` quand l'indice de texture porte le bit
« virtuelle ». La fonction vit dans `shaders/virtual_texture.slang`, une seule fois.

1. **Niveau voulu** `λ` : log₂ de l'empreinte du pixel, depuis les **dérivées exactes** de 014, fois
   `mip_bias_scale` de 032, plus le biais de la classe de la texture (§3.15).
2. **Zone** : si la texture a plusieurs zones et si `λ` est sous la zone racine, lecture de
   l'indirection de zone (§3.4).
3. **Lecture** selon le chemin, par branche uniforme sur le champ `path` du descripteur :
   - table : une lecture entière (`Load`) de l'entrée au niveau `⌊λ⌋`, puis l'échantillon de
     l'atlas aux coordonnées de la page, avec le filtrage du §3.8.2 ;
   - éparse : une lecture de la carte de niveau, borne `λ' = max(λ, niveau résident)`, puis
     l'échantillon éparse borné à `λ'` ; si le code de résidence dit « non résident » (course rare
     avec une liaison), second échantillon à `λ' + 1`, compté (`vt.stats.sparse_retry`).
4. **Besoin** (§3.10) : si le niveau servi est plus grossier que `⌊λ⌋`, une demande, sous les
   conditions du §3.10.2.
5. **Âge** : marque d'usage de la page servie. Seuls les pixels du jeu échantillonné du besoin
   (§3.10.2) la lisent, et un seul écrivain par vague et par page l'écrit, seulement si `feedback_on`
   et si la marque diffère de l'époque courante (§3.14). Les autres pixels ne la lisent pas.

**Lecture une fois par vague.** L'entrée de table, la carte de niveau et l'indirection de zone se
lisent une fois par vague quand tous les pixels actifs de la vague visent la même page (test
d'égalité sur la vague, puis lecture par le premier pixel et diffusion). Sinon, chaque pixel lit.
Sans opérations de vague (table des chemins), chaque pixel lit.

**Aucune variante.** Le chemin, le nombre de zones, le mode de filtrage et le besoin sont des
champs de constantes ou de descripteur, lus par branche uniforme. La recette du programme de
matière ne gagne aucun axe (essai `vt_sampling_adds_no_variant`, D6).

#### 3.8.2 Filtrage (Q-9, `VTX-F13b`)

| Mode (`vt.filter.mode`) | Chemin | Lectures | Image | Défaut aux niveaux de rendu |
|---|---|---|---|---|
| `hardware` | éparse | 1 carte de niveau (en cache) + 1 échantillon filtré par le matériel, anisotropie entière | exacte | toujours au chemin éparse |
| `trilinear` | table | dans la bande de transition (`vt.filter.trilinear_band`) : 2 entrées + 2 échantillons bilinéaires ou anisotropes, fondus par `frac(λ)` ; hors bande : 1 entrée + 1 échantillon | exacte hors bande, stable en pause et en capture | `haut`, `sans plafond`, film (367 : bande = 1, trilinéaire entier) |
| `stochastic` | table | 1 entrée + 1 échantillon ; niveau tiré par un bruit Philox (socle) entrelacé dans le temps ; réemploi des texels voisins par vague (étude `002` [R15], [R16]) | bruit lissé par l'image temporelle (032) | `minimal`, `bas`, `moyen` |
| `bilinear` | table | 1 entrée + 1 échantillon au niveau `⌊λ⌋` | marche visible entre niveaux | aucun ; essai et diagnostic |

En pause et en capture d'image (`render.capture` de 014), le mode `stochastic` passe à
`trilinear` pour l'image capturée (`vt.filter.capture_exact`, défaut vrai).

#### 3.8.3 Appels sans dérivées (CL-10)

- `vt_sample_level(desc, uv, level)` et `vt_sample_grad(desc, uv, ddx, ddy)` existent pour le
  calcul, les sommets et les rayons.
- **Rayons** (022, reflets, ombres de 025 qui lisent une découpe) : niveau tiré de l'empreinte du
  cône du rayon donnée par l'appelant ; aucune demande par défaut ; `vt.feedback.from_rays` (défaut
  faux) les permet, comptées à part.
- Un appel sans dérivées ni niveau n'existe pas : le compilateur de 013 le refuse.

#### 3.8.4 Coût par échantillon d'une couche

« Par vague » : lecture faite une fois pour la vague quand ses pixels visent la même page (§3.8.1).
`s` = `vt.feedback.stride_px`.

| Texture | Lectures de traduction | Lectures de texels | Marque d'âge | Remarque |
|---|---|---|---|---|
| ordinaire (non virtuelle) | 0 | 1 | 0 | référence |
| éparse, `hardware` | 1 par vague (carte de niveau) | 1 (filtre matériel, trilinéaire et anisotrope compris) | 1/s² par pixel, une écriture par vague au plus | la carte tient en cache : 1 octet par tuile |
| table, `stochastic` | 1 par vague (entrée) | 1 | idem | comme Unreal, sans son bruit en pause |
| table, `trilinear` | 2 par vague (deux entrées) | 2 dans la bande de transition, 1 hors bande (§3.8.2) | idem | deux chaînes indépendantes |
| plusieurs zones ou UDIM | + 1 par vague (indirection) | — | — | seulement sous la zone racine |
| besoin | — | — | — | écriture seulement si la page manque, une par vague |

Les couches d'une même texture partagent la traduction : `n` couches coûtent une traduction et `n`
lectures de texels.

Mesure : `prep-eparse-contre-table` (ms par pixel à 120 Hz) et `prep-vt-filtrage`.

#### 3.8.5 Compte des lectures d'un pixel de sol (promesse de 030, DEC-264)

030 §3.26 promet « deux à trois lectures par pixel de sol au lieu de douze ». Forme retenue : la
**forme tassée à deux couches** (§3.6) et la **lecture une fois par vague** (§3.8.1). Compte par
pixel, sol d'une zone ou de plusieurs, en régime établi (vague cohérente) :

| Chemin et filtrage | Niveaux de rendu où il sert | Texels | Traduction (par vague, ramenée au pixel) | Total par pixel | Promesse tenue ? |
|---|---|---|---|---|---|
| éparse, `hardware` | tous, là où l'éparse existe | 2 | 1 à 2 lectures ÷ pixels de la vague (32 à 64) | 2 + moins de 0,1 | oui |
| table, `stochastic` | `minimal`, `bas`, `moyen` | 2 | idem | 2 + moins de 0,1 | oui |
| table, `trilinear`, hors bande | `haut`, `sans plafond` | 2 | 2 à 3 lectures par vague | 2 + moins de 0,1 | oui |
| table, `trilinear`, dans la bande de transition | `haut`, `sans plafond` | 4 | idem | 4 + moins de 0,1 | **non : écart** |
| vague incohérente (bord de page) | tous | comme ci-dessus | 1 à 3 par pixel | jusqu'à 5 (éparse) ou 7 (table, trilinéaire) | non, sur les pixels du bord seulement |
| forme à trois couches (sol à métal) | tous | 3 (6 en bande trilinéaire) | idem | 3 (6) | oui hors bande ; écart dans la bande |

**Bande de transition** : `vt.filter.trilinear_band` (défaut 0,25 de niveau) ; hors de la bande, le
mode `trilinear` lit un seul niveau. La part des pixels dans la bande se mesure par
`prep-terrain-matiere`.

**Écart et question.** Au chemin à table (web, appareils sans éparse), aux niveaux `haut` et `sans
plafond`, les pixels de la bande lisent 4 texels. La promesse de 030 n'est pas retirée (DEC-264) :
l'écart est écrit ici et au §13.1 de la partie 008, et la question Q-VT-6 est posée au mainteneur.

### 3.9 Table des chemins (DEC-142, DEC-148)

| Capacité demandée | Windows et Xbox (D3D12) | Linux et Android (Vulkan) | macOS, iOS et iPadOS (Metal) | PlayStation | Autres (web) | Chemin de repli | État |
|---|---|---|---|---|---|---|---|
| texture éparse liée tuile par tuile | ressources réservées, palier ≥ 2, `UpdateTileMappings` sur la file de copie | `sparseResidencyImage2D`, `vkQueueBindSparse` | Apple6 et Apple7 : textures éparses classiques, encodeur d'état ; Apple8 et plus avec Metal 4 : à placement, `MTL4CommandQueue.updateTextureMappings` sur la file (§3.6) | non lu | absent | table de pages | Metal : mesurable ; D3D12, Vulkan : conçus sans être mesurés |
| code de résidence et borne de niveau dans le shader | lecture avec état et borne (modèle de shader) | `OpImageSparse*`, opérande de niveau minimal | fonctions éparses du langage de Metal `[à vérifier par le lot textures-virtuelles-eparse : nom et forme exacts]` | non lu | absent | carte de niveau seule, sans second échantillon | conçu ; Metal à vérifier |
| retour matériel du besoin | retour d'échantillonnage `MinMip`, paliers 0,9 et 1,0 | absent | compteurs d'accès par tuile, palier 2 (défauts de cache) | non lu | absent | écriture par le shader (§3.10.2) | D3D12 : conçu ; Metal : à mesurer (Q-VT-3) |
| dédoublonnage par vague | `WaveMatch` (modèle 6.5) | opérations de sous-groupe | opérations SIMD | non lu | sous-groupes de WebGPU si offerts | un atomique par pixel échantillonné | mesurable |
| écrire un format à blocs depuis un calcul | vue de format compatible, selon le palier | vue « bloc compatible » | absent (aucun aliasing) | non lu | absent | encodage dans un tampon, copie tampon vers page | Metal : repli mesurable |
| lecture d'un fichier droit dans une tuile | DirectStorage | absent (anneau d'envoi) | file d'E/S de Metal | non lu | absent | anneau d'envoi de 017 | Metal : mesurable |
| lecture vers le processeur sans attente | clôture sondée (010 §3.13) | idem | idem ; jamais de verrou d'un tampon dont la clôture n'est pas franchie (`VTX-F13`) | idem | idem | — | mesurable |

**La forme de la table des chemins vit avec celle de 010** : ce design ne lit que des capacités que
010 publie déjà (`[sparse]`, `[sampler_feedback]`, file de copie, lecture directe). Deux capacités de
plus sont demandées à 010 : le palier des compteurs d'accès de Metal et la présence des opérations
de vague (demande `R-VT-3`, §13.3 de la partie 008).

#### 3.9.1 Très petite et très grosse machine (DEC-105, DEC-141)

| Machine | Ce que la règle donne |
|---|---|
| un à deux cœurs, carte intégrée modeste | chemin choisi par capacité ; réserve bornée par le budget de 017 (petit) ; `vt.feedback.stride_px` plus grand au niveau `minimal` ; production carte en part de période d'image, donc plus lente, jamais plus coûteuse |
| mémoire unifiée | 017 additionne `Gpu` et `Cpu` contre la mémoire permise ; rien de propre à ce design |
| beaucoup de cœurs | tranches de demandes du disque réparties sur plus de workers (§5) |
| plusieurs cartes | une réserve, une table et une carte de niveau par carte (`Gpu(appareil)` de 017) ; besoin écrit par la carte qui dessine ; une page produite pour une carte n'est pas copiée vers l'autre |
| écran à très haute définition | capacité du tampon de besoin ∝ pixels ÷ `vt.feedback.stride_px`², lue sur la taille de vue ; la dédoublonnage par vague tient l'écriture basse |
| haute cadence (240 Hz) | budgets en part de période : la production par image baisse, le débit par seconde reste |
