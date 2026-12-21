# Étude de recherche : les arbres et les buissons en temps réel et en cinéma — partie 2/3
Index : [etude-arbres.md](002-etudes-etude-arbres.md)

## 3. Ce qui fera de nous les meilleurs : l'architecture recommandée

Tout ce qui suit est une **recommandation** (inférence appuyée sur la partie 1) ; le design `docs/specs/P6-monde-animation-audio-terrain-foules-film/030-terrain-et-vegetation/026-vegetation-arbres-placement-et-lointain.md` tranchera et les bancs de la partie 7 départageront. Les noms sont les nôtres : le module s'appelle **`grove`** (bosquet), ses réglages `grove.*`. Il couvre les arbres et les buissons ; l'herbe garde `sward` (étude de l'herbe).

### 3.0 Ce qui est partagé avec l'herbe (à écrire une seule fois)

| Ce qui est partagé | Pourquoi (étude de l'herbe) | Ce que les arbres ajoutent |
|---|---|---|
| **Le vent du monde** : un champ de bruit avancé par l'horloge du monde (figé en pause), jamais à la cadence des images ; l'état de l'image précédente est gardé | EX-14, 2.10 de l'herbe ; vecteurs de mouvement exacts | une **hiérarchie** : le champ donne la force, `grove` l'applique au tronc, aux branches, aux feuilles |
| **La graine par hachage de la position** dans le monde | placement déterministe, aucun stockage par instance | graine par **arbre** puis par **grappe** : la même forêt revient à l'identique (comme le pinceau de Trillion3D web) |
| **Le tri sur le GPU** et le dessin indirect : cellule → élément → grappe | aucune relecture par le processeur (D13) | un étage de plus (arbre) et la compaction par niveau de représentation |
| **Les profils** `fast`, `game`, `high`, `cinema_live`, `cinema_frame`, `custom` | REG-11 ; un projet choisit un profil par plateforme (DEC-148) | un profil `grove.*` **qui suit** le profil `sward.*` du même nom par défaut |
| **Le régulateur de charge** facultatif et **le plafond dur** | borne le coût, dimensionne les listes (D4) | plafond en **arbres** et en **grappes** à la fois |
| **La taille réelle qui ne change jamais avec la distance** | la couverture constante ne grossit pas l'objet | voir 3.7 : un arbre ne grandit ni ne rétrécit pour « tenir » ; seul le nombre de feuilles change |
| **Le champ de déformation** (pousseurs) | l'herbe se couche sous les pas | les buissons et les branches basses s'y plient |
| **Le tampon de surfaces du moteur** (une seule écriture, pas de passe d'éclairage à part) | l'arbre reçoit ombres, brouillard, indirect comme le reste | drapeau « feuille mince », couleur de transmission |
| **Les couches d'ombre** (dynamique près, figée moyenne, contact au loin) | 3.4 de l'herbe | les seuils sont plus grands, la couche figée plus utile |

### 3.1 Les étages

| Étage | Rôle | Où | Coût quand rien ne change |
|---|---|---|---|
| 0. Données d'entrée | table d'**espèces** (courbes d'âge, enveloppes de taille, distributions), champs terrain (hauteur, couches, pente), champ de vent, champ de déformation, **graines** des cellules | GPU, streamé avec le terrain | 0 |
| 1. Peuplement | par cellule (par exemple 64 m) : tirage d'une **population** (espèce, âge, site, compétition) d'après la graine de la cellule ; ou lecture des **instances peintes** (position quantifiée, yaw, échelle : 16 octets visés au lieu de ≈ 100, TVG-F6) | compute, **une seule fois à l'arrivée de la cellule**, puis conservé | sauté |
| 2. Tri | cellule, puis arbre : hors champ, derrière l'horizon, caché (pyramide de profondeur de l'image précédente), taille à l'écran ; choix de la **représentation** (3.2) | compute | **sauté** si vue, vent, pousseurs et soleil n'ont pas changé : la liste est réutilisée |
| 3. Pose | état de vent par arbre (quelques os de tronc et de branches maîtresses) ; la fréquence de mise à jour baisse avec la distance ; l'état précédent est gardé | compute | sauté si le vent est nul |
| 4. Tri des grappes | grappes de l'arbre visible : frustum, occlusion, erreur de niveau de détail (par grappe, pas par arbre) ; **élagage stochastique** des feuilles du milieu et du loin | compute | sauté comme 2 |
| 5. Compaction | une liste par représentation (triangles, voxels, volume) ; compaction par groupe de threads ; arguments de dessin écrits par le GPU | compute | sauté comme 2 |
| 6. Dessin | chemin A, B ou C (3.3) vers le **tampon de surfaces** : profondeur, albédo, normale, drapeau mince, transmission, vecteur de mouvement exact ; **ni alpha-test ni mélange** (hors repli) | raster | un dessin indirect par représentation |
| 7. Éclairage | éclairage du moteur plus lobe de transmission et ombre de transmission ; occlusion de canopée | éclairage | — |
| 8. Ombres | couches (3.5) | ombres | pages intactes sans vent |
| 9. Image temporelle | masque « géométrie fine » | post | — |

**D16.** (a) `grove` éteint (module non choisi, DEC-101) : aucun étage n'existe ; (b) module choisi, caméra, vent, pousseurs, soleil immobiles : les étages 2 à 5 ne tournent pas ; (c) vent nul : aucune pose, aucune invalidation d'ombre ; (d) l'étage 1 ne tourne qu'à l'arrivée ou au départ d'une cellule. Prouvé par le banc de scène immobile (B-arbres-9).

### 3.2 Les représentations par distance (continues, emboîtées, sans saut)

| Représentation | Quand | Ce qui est dessiné | Source de l'idée |
|---|---|---|---|
| R0 : **géométrie pleine** | proche (≈ jusqu'à 30 à 60 m selon le profil) | tronc et branches en grappes ; feuilles en **pièces opaques d'un assemblage** (une feuille = 2 à 8 triangles) | L'app de référence (assemblages) ; mieux : deux couches, pièces partagées |
| R1 : **grappes simplifiées** | moyen | branches fines fusionnées ; feuilles regroupées en **bouquets opaques** dont le contour est découpé dans le maillage | L'app de référence (erreur par grappe) |
| R2 : **élagage stochastique** | moyen à loin, dans R1 | on retire des feuilles, toujours les mêmes (rang par hachage de l'instance, **ou rang précalculé par importance pour chaque modèle de base**), et on **agrandit les restantes dans la limite d'un facteur réglé** ; la couverture est conservée | Pixar 2007 ; Gasch 2018 (rang précalculé) ; BroadLeaf 2023 (hiérarchie de feuilles, statique) : fichier 04, T5 |
| R3 : **volume de feuilles** (voxels ou briques) | loin | briques de 4×4×4 rastérisées en compute (minimum atomique 64 bits d'une profondeur et d'un identifiant empaquetés : **Apple8, sous macOS seulement**, vérifié dans les tableaux d'Apple du 2026-10-23) ou par triangles ; **concurrent à mesurer** : forêt de niveaux de feuilles | L'app de référence (voxels, **meilleur non prouvé**) |
| R4 : **fusion au fond** | très loin | silhouette de couleur, puis rien : la couleur rejoint le brouillard et le ciel ; **jamais de trou** | Ghost of Tsushima (texture au loin), Unity |

**La taille réelle ne change jamais** : l'arbre garde sa hauteur et sa largeur dans toutes les représentations. Le tri ne le rétrécit pas et ne l'agrandit pas ; il retire des instances ou des feuilles. L'agrandissement des feuilles restantes (R2) a un **plafond réglé** (`grove.lod.leaf_grow_max`, départ 2,0) et ne touche que la feuille, jamais l'arbre. Cette règle vaut pour l'herbe de la même façon (**inférence**, cohérente avec le principe écrit dans les notes de la session web).

### 3.3 Les replis par matériel (DEC-142 : écrit partout, bloqué seulement là où le matériel manque)

| Chemin | Condition lue au démarrage | Principe | Statut |
|---|---|---|---|
| **B. Compute + dessin indirect** (base) | calcul + dessin indirect (toutes les cibles) | étages 2 à 5 en compute ; un dessin indirect par représentation ; voxels par rastérisation logicielle en compute | **chemin de référence**, le seul qui doit tourner sur la machine de mesure (Metal, Apple8) |
| **A. Mesh shaders** | maillage : D3D12, Vulkan avec l'extension ; Metal dès **Apple7** (accélérés par le matériel dès Apple9, au plus **1 024 groupes** par grille en Apple7 et Apple8) ; **dessin de maillage indirect** : Metal **Apple9 et plus seulement** (vérifié : le M2 est Apple8) ; sinon nombre de groupes fixé par le processeur, borné, sortie anticipée ; **incompatible avec les rayons en pipeline de rendu** (note 6 d'Apple) | un groupe fabrique un patch d'arbre | **banc prioritaire** sur tout matériel qui le porte (un mémoire de 2026 donne les meshlets gagnants, sans chiffre ; BroadLeaf et HPG les emploient) : adopté sur un matériel si le banc le montre plus rapide que B |
| **A'. Graphes de travail** | D3D12 niveau 1.1 avec nœuds de maillage ; Vulkan : expérimental | la **génération** d'arbre sur GPU sans retour au processeur (HPG 2025 : 3,13 ms pour 1 200 arbres uniques sur RX 7900 XTX, **repayé à chaque image** : contraire à D16, donc pas pour un arbre qui ne change pas) ; aussi le semis | **suivi, jamais base** ; mesuré seulement si un matériel existe |
| **C. Réduit** | GPU intégrés, mobiles, consoles portables | moins de grappes et de feuilles, R3 plus proche, pas d'ombre de feuille, **carte alpha ou imposteur en repli** | niveau de qualité, mêmes étages, autres réglages |
| **D. Rayons** | rayons matériels, grappes et TLAS partitionnée (D3D12 aperçu 2026-10, Vulkan NVIDIA seulement) ; OMM | cinéma et rendu hybride | **S** (propre à d'autres plateformes) jusqu'à une machine qui le mesure ; Apple : interface de rayons en calcul dès Apple6, intersecteur matériel dès Apple9 (M3), **ni TLAS partitionnée ni OMM trouvées** |
| **E. Export web** | cible du moteur web | chemin B de WebGPU, sans voxels en compute si le 64 bits manque (la session web l'a écarté) ; plafond de placements | l'export garde B et plafonne (DEC-060) |

**Pourquoi B est la base** (**inférence**) : (1) il tourne partout ; (2) **la comparaison publiée est mince** : un mémoire de 2026 (meshlets gagnants, sans chiffre ni matériel) et des systèmes qui emploient les mesh shaders (BroadLeaf, HPG) : B n'est donc pas « prouvé meilleur », seulement portable ; (3) sur Apple8, un dessin de maillage décidé par le GPU n'existe pas. A reste écrit et se mesure en premier là où il existe.

### 3.4 La combinaison qui bat l'existant (inférence)

1. **Feuilles en géométrie opaque** dans un tampon de surfaces unique, **sans test alpha** : le surdessin des cartes disparaît (l'app de référence le fait en 5.7+, expérimental ; nous en faisons le défaut du moteur).
2. **Assemblages à deux couches, pièces partagées, valeur par instance de pièce** : plus de mémoire gagnée et des feuilles qui vivent une à une (l'app de référence : une couche, aucune valeur par instance).
3. **Vent hiérarchique du monde, avec champ proche et collision** : un squelette léger, pivots dans les attributs, fréquence décroissante, vecteurs de mouvement exacts (l'app de référence : vent global seulement, sans collision).
4. **Tri GPU complet, sans parcours processeur** (l'app de référence : arbre de grappes parcouru sur CPU pour le feuillage ordinaire) ; **un seul registre d'instances** pour tout le monde (pas un composant par type et par cellule).
5. **Lointain continu** : grappes → élagage → voxels → fusion, **sans trou** ni saut (l'app de référence : voxels expérimentaux, ombres par rayons défaillantes en 5.7).
6. **Taille réelle statistique** : un arbre = une espèce × un âge × un site × un tirage ; contrôle automatique contre la plage de l'espèce (Tallo ; l'app de référence : aucune notion d'âge réel).
7. **Même générateur pour le jeu et le cinéma** : la différence est un jeu de réglages plus un ou deux étages (3.8).
8. **Buissons et arbres, une seule famille** : un buisson est un arbre à plusieurs troncs courts, sans tronc dominant ; pivot unique ou deux niveaux de vent, déformé par le champ de pousseurs.

**Ce qui reste un pari** : la part de feuilles écartée par l'élagage ; le coût de la compaction par niveau sur Apple ; le débit des petits triangles en R0 sur GPU à tuiles ; voxels contre imposteur à profondeur ; la couche d'ombre figée ; le rapport entre mémoire par arbre à deux couches et le coût de tri ; mesh shaders contre indirect.

### 3.5 Les ombres, couche par couche (inférence)

| Distance | Ce qui projette | Vent dans l'ombre |
|---|---|---|
| 0 à `grove.shadow.dynamic_distance` (départ 40 m) | tronc, branches, feuilles de R0 et R1 dans les pages du soleil | oui, quantifié en puissances de 2 |
| jusqu'à `grove.shadow.static_distance` (départ 150 m) | la **pose de repos** (sans vent), en cache | non : jamais invalidé par le vent |
| au-delà | volume de feuilles R3 en ombre grossière ; puis ombres de contact et occlusion de base | — |

Raisons : Unity coupe l'ombre de la petite végétation vers 15 m et la végétation vers 25 m (2018) ; l'app de référence dit que les ombres virtuelles demandent de couper l'animation au loin ; une couronne couvre beaucoup de pages, donc la figer rapporte plus que pour l'herbe. Les seuils sont des **réglages** (REG), pas des constantes.

### 3.6 Taille réaliste, variation, et garde-fous contre « tous pareils » et « tailles fausses » (inférence)

**La méthode** (chaque pas se mesure, partie 7) :

1. **Table d'espèces** (donnée, pas code) : par espèce, **hauteur adulte médiane**, **enveloppe** (min et max plausibles), **diamètre de tronc**, **rapport couronne/hauteur**, durée de vie, **courbe de croissance** (Chapman-Richards en âge ou en indice de site), **couleur** par saison, **type de vent**. Les valeurs de départ viennent de **Tallo (CC BY 4.0)** et d'inventaires cités (partie 1, 2.15 ; fichier 04, 15) ; **aucune valeur n'est inventée** : une espèce sans source est marquée « à renseigner » et refusée par le contrôle.
2. **Un peuplement** est un tirage : (a) une **distribution d'âge** par cellule (unimodale pour une plantation, étalée pour une forêt naturelle) ; (b) la hauteur suit l'âge par la courbe de l'espèce, **plus un écart log-normal** dont la dispersion se **mesure sur Tallo ou un inventaire, espèce par espèce** (le 0,35 à 0,45 de Jucker est l'erreur d'un modèle, **pas** une dispersion de peuplement : correction, fichier 04, 15.3) ; (c) la **compétition** retire ou réduit les voisins trop serrés (éclaircie : plus de petits arbres près des grands) ; (d) la **disposition spatiale** n'est pas uniforme : disque de Poisson + amas + clairières (une graine par hachage de la position).
3. **Variation par instance** (le remède à « tous pareils ») : parmi **N modèles de base par espèce** (départ 6 à 12, **à fixer par banc de perception**), chaque instance prend : échelle dans l'enveloppe ; **inclinaison** du tronc ; rotation ; **retrait de sous-ensembles de branches** par masque de hachage ; densité de feuilles ; décalage de teinte ; phase de vent ; âge de couleur. Ce que fait déjà l'éditeur de végétation de l'app de référence (graine, orientation, vide dans le feuillage) est **le minimum** ; nous y ajoutons la statistique du peuplement.
4. **Contrôle automatique de taille** : un arbre dont (H, D, CD) sort de la **plage plausible de son espèce** (par exemple du 5ᵉ au 95ᵉ centile de Tallo ; l'équation de Jucker ne sert qu'à contrôler les rapports) est **signalé** à la fabrication et **refusé** à l'export ; un modèle importé porte une **échelle réelle déclarée** (le mètre étalon) et l'éditeur y superpose un personnage de 1,8 m (partie 6).
5. **Jamais d'échelle pour économiser** : ni la distance, ni le profil ne modifie la hauteur d'un arbre.

**Ce qui n'est pas résolu** : les buissons (**aucune table de dimensions sous licence libre** ; sources et pistes : fichier 04, 15.4) ; les espèces tropicales et les arbres ornementaux ; les cultivars. **Non vérifié.**

### 3.7 Vent, interaction, saisons, chute (inférence)

- **Vent** : trois niveaux (tronc : modes lents à une ou deux fréquences ; branches : pivots hiérarchiques ; feuilles : tremblement), tous lus du champ de vent du monde avec une **phase par instance** ; le tronc se plie en **os** (≈ 8 à 40 par arbre selon le profil, **à fixer**) ; les feuilles par pivot dans les attributs. Au-delà d'une taille à l'écran réglable, **seul le tronc** s'anime puis plus rien (l'app de référence : 0,1). Les buissons : pivot unique plus pliage par pousseur.
- **Interaction** : le champ de déformation de l'herbe plie les buissons et les branches basses ; un volume de contact (capsule) du personnage écarte les feuilles (équivalent de la flexion au toucher de CryEngine, mais lu d'un champ, pas d'un proxy) ; la coupe d'un arbre retire un sous-squelette.
- **Saisons** : réglage de saison global (courbe) ; couleur de feuille par pigments ; chute par retrait de pièces ; neige par masque d'orientation (la normale vers le haut) ; fleurs et fruits comme pièces optionnelles (HPG 2025 les liste).
- **Rafales** : champ à l'horloge du monde ; variante en machine à états pour les rafales de gameplay.

### 3.8 Le mode cinéma (inférence)

Mêmes étages 0 à 9, avec : représentation R0 **verrouillée** (ou fondu à seuil de pixel très bas), élagage coupé, tous les os et toutes les pièces ; ombres sur toute la portée ; lumière indirecte **par rayons** (grappes et TLAS partitionnée, micro-cartes d'opacité pour les cartes importées) ; **flou de mouvement** par évaluation de la pose à plusieurs instants de l'obturateur (le vent est une fonction du temps, donc cela se tire) ; accumulation de N images ; aucun agrandisseur ; export optionnel en `PointInstancer` USD **non aplati** (arbre = prototype, feuilles = instances de pièces). Le séquenceur et le rendu image par image sont ceux de `docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/012-etudes-etude-usages-hors-jeu.md`.

## 4. Budget de frame chiffré par niveau

**Ce sont des cibles de conception (inférence), pas des mesures.** Elles valent pour une machine de la **classe cible du niveau** (à définir au design ; la machine de mesure n'est pas une référence, DEC-148). Les seuls repères **mesurés** (autres équipes, autre matériel, **non comparables entre eux**, voir fichier 04, 14.3) : (a) HPG 2025 : 1 200 arbres uniques régénérés à chaque image, 3,13 ms (G-buffer), 4,72 ms avec ombres, 7,74 ms l'image entière, RX 7900 XTX, 1080p ; (b) BroadLeaf (2023) : feuillage 2,5 ms contre 5,7 ms pour la géométrie virtualisée de l'app de référence, RTX 3090 (chiffres de l'auteur) ; (c) placement GPU de Guerrilla ≈ 250 µs (2017, matériel non indiqué) ; (d) 100 000 os ≈ 0,1 ms (doc de l'app de référence, matériel non nommé) ; (e) ≈ 60 000 éléments dessinés sur plus d'un million (Yōtei, relus par le processeur). **Aucun ne valide 2,25 ms pour 5 000 à 10 000 arbres : c'est une cible, non prouvée.**

**Exemple de calcul du nombre d'arbres** (**inférence**, densités d'hypothèse, **pas des mesures**) : forêt dense à 300 arbres par hectare (0,03 par m² ; **sans source** : les densités publiées sont ≈ 156/ha, diapositives de 2019, et ≈ 182/ha, HPG 2025), portée R = 1 000 m : disque de π·10⁶ m² = 314 ha → ≈ **94 000 arbres** avant tri ; un champ de 90° en garde le quart : ≈ **24 000** ; la distance (R3 puis R4) et l'occlusion en retirent une grande part, donc un ordre de **5 000 à 10 000 arbres dessinés en R0 à R3**. Un plafond dur à 30 000 arbres borne le pire cas.

| Niveau | Frame | Tri + peuplement | Dessin | Ombres | Éclairage en plus | Vent + interaction | **Total arbres et buissons** | Part |
|---|---|---|---|---|---|---|---|---|
| `fast` (jeu, 120 images/s) | 8,3 ms | 0,20 | 0,70 | 0,20 | 0,10 | 0,05 | **1,25 ms** | ≈ 15 % |
| `game` (jeu, 60 images/s) | 16,7 ms | 0,30 | 1,20 | 0,45 | 0,20 | 0,10 | **2,25 ms** | ≈ 13 % |
| `high` (jeu haut de gamme, 60) | 16,7 ms | 0,50 | 1,90 | 0,90 | 0,35 | 0,15 | **3,80 ms** | ≈ 23 % |
| `cinema_live` (30 à 60 images/s, très haut de gamme) | 16,7 à 33 ms | 0,90 | 3,50 | 2,00 | 1,00 | 0,30 | **7,70 ms** | ≈ 23 à 46 % |
| `cinema_frame` (image par image) | sans limite | — | — | — | — | — | sans plafond ; **temps par image** publié | — |

**Somme avec l'herbe** (`sward.*`, étude de l'herbe) : 1,5 + 2,25 ≈ **3,75 ms** en `game` ; la végétation entière garde ainsi la part de **≈ 22 %** de 16,7 ms, que le plan fixera. La part « 10 à 20 % du budget de géométrie » de l'herbe (diapositives 2025, rapporté) est à lire avec prudence : l'écran de la scène de 2025 est à 95 % de feuillage. Un **budget commun** pour toute la végétation est à décider au design (`docs/specs/P6-monde-animation-audio-terrain-foules-film/030-terrain-et-vegetation/026-vegetation-arbres-placement-et-lointain.md`).

Règles de garde (inférence) : (1) **plafond dur** d'arbres et de grappes par image (`grove.max_trees_per_frame`, `grove.max_clusters_per_frame`) qui dimensionne les listes (D4) ; (2) **régulateur** facultatif (`grove.budget.adaptive`) : si le temps GPU de l'ensemble dépasse le budget, on baisse la **distance de R0** puis la **densité de feuilles** en douceur, sur 2 à 3 images lues par requêtes de temps (aucune lecture bloquante, D13) ; (3) le panneau de mesure affiche l'écart au budget ; (4) **la taille réelle d'un arbre n'est jamais touchée par le régulateur**.

## 5. Profils et réglages

Un **profil** est un jeu nommé de valeurs (REG-11) : `fast`, `game`, `high`, `cinema_live`, `cinema_frame`, `custom`. Un projet choisit un profil **par plateforme** (DEC-148) ; l'export web le plafonne (DEC-060). Tout se surcharge (REG-5).

**Les valeurs sont des points de départ (inférence), à fixer par banc (REG-3).** Repères sourcés : Unity coupe l'ombre de la petite végétation à ≈ 15 m et la végétation à 25 m (2018, source) ; l'app de référence coupe l'animation sous 0,1 de taille à l'écran ; briques de 4×4×4 voxels, au plus 128 par grappe (doc de l'app de référence).

### 5.1 Valeurs par profil

| Réglage | `fast` | `game` (défaut) | `high` | `cinema_live` | `cinema_frame` |
|---|---|---|---|---|---|
| `grove.range.max_distance` (m) | 600 | 1 000 | 1 600 | 3 000 | 6 000 |
| `grove.lod.full_geometry_distance` (m) (R0) | 20 | 40 | 70 | 150 | portée |
| `grove.lod.leaf_density_near` (feuilles/arbre, ordre) | 6 000 | 20 000 | 60 000 | 300 000 | 1 000 000 et plus |
| `grove.lod.leaf_grow_max` (facteur) | 2,5 | 2,0 | 1,6 | 1,2 | 1,0 |
| `grove.lod.voxels` | oui | oui | oui | oui | non (R0 partout) |
| `grove.lod.error_px` (seuil d'erreur de grappe, px) | 1,5 | 1,0 | 0,75 | 0,5 | 0,25 |
| `grove.wind.bones_per_tree` | 8 | 16 | 24 | 40 | 64 |
| `grove.wind.quality` | `field` | `field_gust` | `field_gust` | `field_gust_fluid` | `field_gust_fluid` |
| `grove.wind.min_screen_size` (taille à l'écran) | 0,15 | 0,10 | 0,05 | 0,02 | 0 |
| `grove.shadow.dynamic_distance` (m) | 15 | 40 | 70 | 150 | portée |
| `grove.shadow.static_distance` (m) | 60 | 150 | 250 | 600 | portée |
| `grove.light.indirect_mode` | `canopy_probes` | `canopy_probes` | `canopy_probes` | `rays_clusters` | `rays_clusters` |
| `grove.interact.range_m` | 15 | 25 | 35 | 60 | 80 |
| `grove.motion_blur.shutter_samples` | 0 | 0 | 0 | 4 | 16 |
| `grove.accumulate_frames` | 1 | 1 | 1 | 4 | 64 et plus |
| `grove.budget.target_ms` | 1,25 | 2,25 | 3,8 | 7,7 | aucun |
| `grove.max_trees_per_frame` | 10 000 | 20 000 | 30 000 | 100 000 | 1 000 000 |

La transmission, l'ombre de transmission, l'occlusion de canopée, la taille réelle et le vent de monde sont **actifs dans tous les profils**.

### 5.2 Catalogue des réglages (défaut = `game`)

| Réglage | Type, unité | Défaut | Bornes | Effet |
|---|---|---|---|---|
| `grove.enabled` | bool | oui si le module est choisi | — | éteint = aucun étage, coût nul (DEC-101) |
| `grove.profile` | choix | `game` | les six profils | charge un jeu de valeurs |
| `grove.path` | choix | `auto` | `auto`, `indirect`, `mesh`, `workgraph`, `reduced` | force un chemin ; un chemin non porté est refusé avec sa raison |
| `grove.species.table` | donnée | table de départ | — | **table d'espèces** : hauteur adulte médiane, enveloppe, diamètre, couronne, courbe de croissance, saisons, vent |
| `grove.stand.age_mode` | choix | `natural` | `plantation`, `natural`, `custom` | forme de la distribution d'âge d'un peuplement |
| `grove.stand.height_sigma` | ratio (log) | 0,30 | 0,05 à 0,60 | dispersion log-normale de la taille autour de la courbe d'âge |
| `grove.stand.competition` | ratio | 0,5 | 0 à 1 | force de l'éclaircie par voisinage |
| `grove.stand.clustering` | ratio | 0,3 | 0 à 1 | agrégation spatiale (amas et clairières) |
| `grove.variants.per_species` | entier | 8 | 1 à 32 | modèles de base par espèce |
| `grove.variation.lean_deg` | degrés | 3 | 0 à 15 | inclinaison du tronc |
| `grove.variation.branch_dropout` | ratio | 0,1 | 0 à 0,5 | part de branches retirées par masque |
| `grove.variation.hue_jitter` | ratio | 0,06 | 0 à 0,3 | décalage de teinte par instance |
| `grove.size.guard` | choix | `warn` | `off`, `warn`, `refuse` | contrôle d'enveloppe à la fabrication et à l'export |
| `grove.size.percentile_band` | centiles | 5 à 95 | 1 à 25 (bas) | plage plausible par espèce, lue dans la table d'espèces (remplace un seuil en écarts-types : un seuil de 2 sigmas de Jucker laisserait passer un diamètre ×2,5, fichier 04, 15.3) |
| `grove.lod.levels` | entier | 4 | 2 à 6 | représentations emboîtées |
| `grove.lod.jitter` | ratio | 0,15 | 0 à 0,5 | bruit stable par instance sur la distance de bascule |
| `grove.lod.stochastic_pruning` | bool | oui | — | élagage stochastique des feuilles du milieu |
| `grove.lod.leaf_grow_max` | facteur | 2,0 | 1 à 4 | plafond d'agrandissement des feuilles restantes (jamais de l'arbre) |
| `grove.lod.fade_mode` | choix | `stochastic` | `stochastic`, `hashed_alpha`, `none` | fondu entre niveaux |
| `grove.leaf.geometry` | choix | `opaque_mesh` | `opaque_mesh`, `cards_alpha` | feuille en géométrie ou carte (repli) |
| `grove.wind.coupling` | ratio | 1,0 | 0 à 2 | force avec laquelle l'arbre suit le champ de vent |
| `grove.wind.trunk_freq_scale` | ratio | 1,0 | 0,25 à 4 | échelle de fréquence du tronc (par espèce aussi) |
| `grove.wind.leaf_flutter` | ratio | 0,5 | 0 à 1 | tremblement des feuilles |
| `grove.light.transmission` | ratio | 1,0 | 0 à 2 | force du lobe de transmission |
| `grove.light.canopy_occlusion` | ratio | 1,0 | 0 à 1 | occlusion de ciel par grappe |
| `grove.shadow.invalidate_quantum` | puissance de 2 | 1 | 1 à 8 | quantification de l'invalidation par le vent |
| `grove.season.value` | ratio | 0,0 | 0 à 1 | position dans l'année (courbe de saison) |
| `grove.season.leaf_fall` | ratio | 0,0 | 0 à 1 | part de pièces retirées |
| `grove.interact.enabled` | bool | oui | — | pliage au contact |
| `grove.budget.adaptive` | bool | non | — | régulateur de charge |
| `grove.budget.reaction_frames` | entier | 3 | 1 à 10 | vitesse du régulateur |
| `grove.shrub.enabled` | bool | oui | — | buissons de la même famille |
| `grove.shrub.stems` | entier | 5 | 1 à 20 | tiges d'un buisson |

Chaque réglage porte description et unité dans le schéma (REG-9), est lisible et modifiable par commande (règle 3) et apparaît dans l'éditeur (essai qui garde l'éditeur aligné sur le moteur).
