# Étude des matières difficiles, de la scène de rendu et de l'éclairage direct — mise à jour du 18 décembre 2026 — partie 4/5
Index : [etude-matieres-eclairage.md](005-etudes-etude-matieres-eclairage.md)

Cette partie complète les parties 1 à 3 (état au 18 novembre 2026). Elle ne répète pas ce qui y est juste.
La partie 5 ([014](014-etudes-etude-matieres-eclairage-mise-a-jour-du-2026-12-18-suite.md)) donne les matières, la mémoire, le matériel, les bancs, les questions et les sources.

## 0. Comment lire cette mise à jour

- Marques : **source** (lu sur la page ou dans le fichier cité ; `[E#]` renvoie à la liste de 014 § 9), **inférence** (mon raisonnement pour notre moteur), **non vérifié** (résumé, source secondaire, ou page illisible).
- Méthode : environ 45 recherches et lectures de pages (budget DEC-164 : 90). Puis des lectures directes : API d'arXiv et de GitHub, fichiers PDF des présentations lus en texte, tables Metal d'Apple.
- Aucun chiffre ci-dessous n'est une mesure de notre moteur. Chaque chiffre porte son matériel quand la source le donne. Les chiffres d'Unreal sont ceux d'Epic ou de ses documents, sur le matériel qu'ils nomment.
- Règle d'arbitrage : DEC-149 prime sur DEC-303. Aucune technique ci-dessous ne garde un réservoir de choix de lumière entre pixels, entre cases ou entre images.
- Renvois : la visibilité (tampon de visibilité, culling) est validée dans `014-rendu-de-la-scene/` ; je n'y reviens pas. Les ombres vivent dans `024-ombres-ciel-et-image/` et `P10-rendu-avance/025-ombres-detaillees/`. L'illumination globale vit dans `P10-rendu-avance/022-eclairage-global/`.

## 1. Ce qui a changé, et ce que l'étude du 18 novembre n'avait pas lu

### 1.1 Faits postérieurs au 18 novembre 2026

| Date | Fait | Source | Effet |
|------|------|--------|-------|
| 2026-11-17 | brevet NVIDIA US 12,802,279 accordé : transcodage par réseau de neurones d'un jeu de textures vers un format matériel (BC) | [B7] (voir 015) | touche le chemin « à la charge » de T-RND-14 ; voir 014 § 3 |
| 2026-11-24 | brevet NVIDIA US 12,810,486 accordé : compression d'un jeu de textures en pyramide de grilles | [B8] | idem |
| 2026-12-02 | MaterialX 1.39.6 (Apache-2.0) | [E35] | version courante du contrat OpenPBR |
| 2026-12-04 | Vulkan 1.4.370 : `VK_EXT_cooperative_vector`, multi-fabricants | [E19] | un chemin portable pour les petits réseaux existe enfin (014 § 2.7) |
| 2026-12-05 | wgpu 31.0.1 ; Slang 2026.24.1 (2026-12-15) | [E35] | versions courantes |
| 2026-12-08 | arXiv 2612.12666 : grilles de traits compressibles pour la compression neuronale de textures | [E25] | piste « sans inférence au rendu » ; touchée par les brevets NVIDIA (014 § 3) |
| 2026-12-15 | arXiv 2612.25379 (LeafAlias) : échantillonnage de lumières texturées dynamiques ; arXiv 2612.25612 (Inferred Shading) : réseau qui éclaire à partir du tampon de visibilité | [E14], [E36] | pistes de recherche ; aucune n'entre dans le plan |

### 1.2 Faits antérieurs que l'étude du 18 novembre n'avait pas lus

| Date | Fait | Source | Effet |
|------|------|--------|-------|
| 2025-08-26 (diapositives) | MegaLights : diapositives SIGGRAPH 2025 lues en entier | [E2] | chiffres et limites en § 2.1 |
| 2025-11-12 | UE 5.7 : MegaLights passe d'expérimental à bêta ; Substrate est « prêt pour la production » | [E4] | la barre à battre monte |
| 2026-06 (annonce lue le 2026-12-18) | UE 5.8 : MegaLights « prêt pour la production », cible 60 images par seconde sur consoles actuelles, ajouté sur PC ; UE 5.8 est la dernière version majeure d'UE5, UE6 suit | [E5] | l'étude de référence 001 écrit « expérimental » : c'est périmé |
| 2025 (GPC), 2026-03 (GDC) | id Software, *DOOM: The Dark Ages* : tampon de visibilité, calcul de matières par commandes de pixels, classification de tuiles, mise à jour du G-buffer à part | [E7], [E8], [E9] | § 2.2 |
| 2026-07-21 | SIGGRAPH 2026 « Advances » : aucune présentation sur les lumières ou les matières ; EA SEED (cache de radiance sans historique, ORCA), Infinity Ward (rayons à débit variable), IO Interactive (volumes) | [E1] | rien à reprendre ici ; ORCA relève de P10 022 |
| 2026-07-17 à 19 | HPG 2026 : aucun article sur l'éclairage de nombreuses lumières en raster ; prix du meilleur article à un ReSTIR | [E28] | ReSTIR reste écarté (DEC-149) |
| 2026-05-13 à 15 | I3D 2026 : aucun article sur l'éclairage direct ni sur les matières | [E28] | rien |
| 2026-10-23 | tables Metal d'Apple : familles Apple10 (A19, M5) et Apple11 (M6) | [E16] | § 2.7 de 014 |
| 2026-06-19 et 2026-10-08 | Bevy 0.19 : lumières rectangulaires par LTC, test du four blanc, ombres de contact ; Bevy 0.20 : nuanceurs de maillage, compression de textures | [E22] | code ouvert en Rust, voir 014 § 5 |
| 2026-11-05 | Rock, Giesa, Selgrad : éclairage par tuiles « tolérant au débruiteur » (DFTS) | [E6] | § 2.1, la technique la plus proche de notre contrainte |

### 1.3 Corrections à l'étude du 18 novembre et à l'étude de référence

| Où | Ce qui était écrit | Correction | Source |
|----|--------------------|------------|--------|
| 001 § 3 et § 4.4 | l'éclairage à très grand nombre de lumières est « expérimental » | bêta en UE 5.7, prêt pour la production en UE 5.8 ; le réglage de projet reste à allumer (non revérifié en 5.8) | [E4], [E5], [E3] |
| 001 § 4.4 et § 13 (filtre de Bloom de 128 bits par tuile) | l'historique des lumières vues est un filtre de Bloom | les diapositives de 2025 disent : « d'abord un filtre de Bloom, puis des listes explicites triées » par tuile de 8×8 ; **incohérence entre le code lu (5.8) et les diapositives** ; non tranchée | [E2] |
| 001 § 17.3 (Metal sans test de bornes de profondeur) | Metal ne pose jamais l'indicateur | vrai pour le RHI lu ; Apple annonce « Depth bounds testing » à partir d'Apple10 (A19, M5). Pas sur M2 Max (Apple8) | [E16] |
| 007 § 2.5 (sheen LTC) | « licence non indiquée » | code de Zeltner, Burley, Chiang : Apache-2.0 ; code LTC de Heitz et al. : licence de type BSD avec mention obligatoire de l'article | [E27] |
| 007 § 2.7 (Lipp et al.) | « environ quatre fois plus rapide » | le résumé d'arXiv ne donne aucun chiffre ; l'article est au programme de HPG 2026 | [E31], [E28] |
| 007 § 2.1 (OpenPBR 1.1.2 « 2026-10-28 ») | date de la spécification | spécification du 2026-10-28, publication de l'étiquette 1.1.2 le 2026-11-05 ; la 1.1.2 ne contient que des corrections | [E20] |
| 007 § 2.11 (AVBOIT) | mesures d'Activision | la page de recherche d'Activision est datée du 2026-05-13 ; aucun brevet trouvé de nouveau | [E32] |

## 2. L'état de l'art mis à jour, technique par technique

### 2.1 Éclairage direct de nombreuses lumières, sans réservoirs

**Ce qu'Unreal fait aujourd'hui (source).**

- MegaLights remplace les ombres, l'éclairage différé, le brouillard et la projection des ombres virtuelles. Il tire un nombre fixe de rayons par pixel vers les lumières jugées importantes. Il débruite ensuite. [E3]
- Il exige le **ray tracing matériel**, le modèle de shader 6 et les opérations de vague. Il ne tourne pas sur mobile, Switch, ni consoles de l'ancienne génération. Il est incompatible avec le rendu « forward ». L'eau, les nuages et les volumes hétérogènes ne sont pas pris en charge. [E3]
- Coût publié : PlayStation 5, rendu en 1080p, 1 échantillon par pixel, calcul asynchrone coupé, 941 lumières à surface à l'écran, 20 à 80 lumières par pixel, toutes avec ombres : **5,51 ms** pour tout l'éclairage direct. [E2]

| Passe (PS5, 1080p, 1 échantillon par pixel) | Opaque | Translucides et brouillard |
|---|---|---|
| Échantillonnage | 0,70 ms | 0,11 ms |
| Traces d'écran | 0,47 ms | — |
| Rayons matériels | 1,35 ms | 0,48 ms |
| Éclairage des échantillons | 0,55 ms | 0,52 ms |
| Liste des lumières visibles | 0,05 ms | 0,10 ms |
| Débruitage | 0,96 ms | 0,22 ms |

- La grille de lumières est à froxels, construite en deux passes (grille grossière, puis grille fine), avec listes compactes et rejet par pyramide de profondeur. Sa construction est passée de plus de 0,6 ms à moins de 0,2 ms dans la démo (machine non précisée à cet endroit). [E2]
- Epic note que les lumières rectangulaires se découpent mieux avec leurs volets (« barn doors »). [E2]
- Epic dit que ReSTIR ajoute un coût constant élevé et brouille le motif d'échantillonnage que le débruiteur attend. Epic a donc choisi de se passer de la réutilisation spatiale et temporelle. Les *N* échantillons d'un pixel viennent d'un échantillonnage à réservoir pondéré **à l'intérieur du pixel**. Une liste triée de lumières visibles, par tuile de 8×8, guide l'image suivante. Jusqu'à 20 % des échantillons vont aux lumières cachées. [E2]
- **Point d'attention brevets (inférence) :** cette liste de lumières visibles, reprojetée d'une image à l'autre, ressemble à « garder le choix d'une lumière d'une image à l'autre » (US 11,948,246, voir 015). Nous ne la copions pas.
- Limites avouées par Epic : l'arbre de rayons (BVH) est « le facteur limitant principal » (mémoire, temps de construction, parcours) ; la géométrie animée fait exploser mémoire et temps ; le passage aux appareils bas de gamme reste ouvert. [E2]

**Ce qui est publié et qui convient à notre contrainte.**

- **DFTS** (Rock, Giesa, Selgrad, Eurographics STAG 2026, CC BY) : éclairage différé par tuiles de 32×32 pixels. Une liste de lumières par tuile, puis une **répartition des lumières entre les pixels d'une sous-tuile** : chaque pixel ne traite qu'une lumière sur *N*, par un parcours à pas fixe. Le résultat est multiplié par *N*. Les indices des pixels d'une sous-tuile sont **brouillés** par un hachage réversible, pour que le bruit soit décorrélé et plaise au débruiteur. **Aucun historique, aucun réservoir.** [E6]
  - Binning en deux étapes sur GPU (macro-tuiles de 256×256, puis tuiles de 32×32), comme dans *DOOM Eternal*. Capacité par tuile : 4096 lumières en mémoire partagée dans leur code. [E6]
  - Mesures : RTX 4090, DLSS Ray Reconstruction 4.0, Vulkan. Scènes : Bistro (7704 triangles émissifs), Sponza (2780), SciFi (40 895). À temps égal (environ 5,5 ms et 11,3 ms selon la scène), erreur FLIP **0,0714** pour DFTS contre **0,1210** pour leur ReSTIR sur la scène de la figure 5 (caméra fixe), et 0,1147 contre 0,1355 sur une autre. L'accélération est presque linéaire jusqu'au facteur 16 environ. [E6]
  - Limites dites : parcours linéaire de toutes les lumières à chaque image ; biais de noircissement quand le volume d'influence est coupé ; discontinuités aux bords de tuile ; avec des millions de lumières, ReSTIR reste plus simple. [E6]
- **Arbre de lumières à importance précise** : Tokuyoshi, Ikeda, Kulkarni, Harada (AMD, SIGGRAPH Asia 2024) donnent à chaque nœud une lumière gaussienne sphérique. Sur 167 493 lumières, 4K, RX 7900 XTX, tracé de chemins de 10 s : erreur RMSPE 27,2 % contre 31,0 % pour Conty et Kulla. Code MIT (`VSGL`). **Source.** [E11] Cette méthode réduit la variance de **l'arbre**, donc elle sert au palier haut, après le seuil de la grille.
- **Cache de visibilité neuronal** (JCGT 2025) : petit réseau en ligne qui prédit la visibilité lumière-position, puis échantillonnage à réservoir pondéré. **Écarté** : il garde un état appris entre images, il passe par des réservoirs, et il est lié aux rayons. [E12]
- **Échantillonnage neuronal de nombreuses lumières** (SIGGRAPH 2025) : hors temps réel. **Écarté pour P3.** [E13]
- **Lumières texturées dynamiques** (LeafAlias, soumis à ACM TOG) et **émetteurs neuronaux pré-intégrés** (NEF, 2026-10-05) : recherche récente, non revue par les pairs pour LeafAlias ; ne pas planifier. [E14], [E15]

**Comment battre Unreal.**

| Axe | Unreal (source) | Notre voie (inférence) | À mesurer |
|-----|-----------------|------------------------|-----------|
| Matériel | rayons matériels obligatoires | grille + sous-tuiles brouillées + ombres par cartes ; aucune exigence de rayons | B-lum-2 |
| Mémoire | arbre de rayons dominant, BVH cité comme limite | aucune structure d'accélération des rayons pour l'éclairage direct | mémoire par palier |
| Vitesse | coût fixe par pixel, qualité variable (« qualité dépend de la complexité ») | coût proportionnel à lumières par tuile ÷ facteur de sous-échantillonnage, **réglable et lisible** | ms par facteur |
| Stabilité | débruiteur qui floute ou traîne quand la complexité monte | en dessous du seuil, **aucun bruit** : boucle exacte par pixel ; au-dessus, bruit décorrélé par construction | stabilité, FLIP |
| Image | lumières à surface par échantillonnage et rayons | lumières à surface par LTC, sans bruit, pour chaque lumière de la liste (T-RND-20) | erreur contre tracé de chemins |
| Index de lumière | 32 bits sur Metal (001 § 7) | indices de 16 bits **empaquetés à la main** par paires dans un mot de 32 bits : pas de conversion de format de tampon requise | mémoire de grille |

**Combinaison recommandée (inférence, à départager par banc).**

1. **Grille à deux niveaux pour les lumières seulement** : macro-tuile de 256×256, puis tuile fine de 32×32 (ou froxels). Données de lumières **persistantes** ; seule une lumière modifiée touche sa part (EX-5). Rien n'est gardé d'une image à l'autre sur *quelle* lumière éclaire *quel* pixel.
2. **Sous un seuil réglable** de lumières par tuile : boucle exacte par pixel. Aucun bruit. C'est le cas courant.
3. **Au-dessus du seuil** : sous-tuiles brouillées à la DFTS, facteur *N* réglable par palier et par tuile. Le débruiteur est le nôtre (T-RND-37), MetalFX en option (DEC-146).
4. **Palier haut, très grand nombre de lumières** : arbre de lumières à importance gaussienne sphérique (MIT), comparé à la sous-tuile.
5. **Variante « tête exacte, queue sous-échantillonnée »** : les *K* lumières de plus fort poids estimé de la tuile sont évaluées par tous les pixels ; le reste est réparti. Elle réduit la variance quand quelques lumières dominent. **Non tranchée côté brevets** (voir 015 § 3) : ne pas la formuler comme « un sous-ensemble choisi pour tenir dans le cache ».
6. **Découpe serrée** : volets des lumières rectangulaires, cône des projecteurs, portée fenêtrée (001 § 18.2).

**Pièges.** DFTS suppose le tracé de rayons pour la visibilité ; chez nous, la visibilité vient des cartes d'ombre (T-RND-30, T-RND-35). Le coût d'un échantillon d'ombre par pixel doit être mesuré. **Inférence.**

### 2.2 Structure d'une image différée : commandes de pixels, classes de tuiles, mise à jour du G-buffer

**Ce que *DOOM: The Dark Ages* (id Tech 8) publie (source).** [E7], [E8], [E9]

- Chaîne : tampon de visibilité (identifiant de triangle écrit pendant la pré-passe de profondeur) → interpolation différée des attributs (barycentriques et leurs dérivées) → texturage différé en calcul (écrit un G-buffer) → **mise à jour du G-buffer** (décalques, humidité, sang triplanaire) → éclairage différé en calcul (lumières et décalques en grappes) → composition.
- **Commandes de pixels** : le tampon de visibilité est traité par tuiles de 256×256. Un passage compte les pixels par couple (pipeline, tuile, matière) avec des atomiques. Des sommes préfixes donnent les décalages. Les coordonnées de pixels sont écrites **complétées jusqu'à la taille de vague**, triées par shader, tuile et matière. La matière reste **uniforme dans une vague** : lectures de constantes et de textures uniformes. Un dispatch indirect multiple par pipeline lance toutes les vagues d'une tuile.
- La première version (un rectangle plein écran par matière avec test de profondeur « égal », en quads 2×2) ne gagne rien : 14,3 ms contre 14,26 ms (RTX 5080, 4K, fonctions de base). Le calcul par commandes de pixels donne 10,4 ms (0,6 de génération de dispatch + 9,8 de rendu).
- Xbox Series X, passe opaque : 9,43 ms en Forward+ à 1440p, 7,5 ms en différé ; à 1811×1019, 6,4 ms contre 3,9 ms. Gain moyen « jusqu'à environ 25 % » sur leurs cibles. Mais la mémoire monte : 268 MiB de tampons différés à 4K (330 MiB avec le taux de nuançage variable et la classification), 115 MiB (143 MiB au total) à 1440p. Ils disent que la mémoire est « relativement élevée » et qu'ils veulent plus d'alias de mémoire.
- **Classification de tuiles de 32×32** : chaque tuile garde un masque de 32 bits de fonctionnalités (opaque, tissu, peau, décalques…), rempli par `atomicOr` à travers la frame. Un dispatch indirect par variante de shader ne traite que les tuiles concernées. Raison : pression sur les registres des « ubershaders ». La taille de tuile correspond à celle des grappes de lumières et de décalques.
- **Mise à jour du G-buffer séparée de l'éclairage** : « combiné ou séparé », option par plateforme. Séparé : une lecture de plus du G-buffer, mais des shaders plus simples ; « sur la plupart des plateformes un gain net ».
- **Nuançage à taux variable en calcul (VRCS)** : image de taux 2×2 calculée par gradients de luminance, valable sur tous les fabricants ; environ 10 % de temps GPU en moins (1 à 2 ms). Autre mesure dans la présentation : Forward+ 17,5 ms, tampon de visibilité 14,8 ms (plateforme non relevée dans mon extrait).
- Ils notent : « pas toujours un gain net, jamais une perte » ; effort important huit mois avant la sortie ; **mémoire élevée**.

**Ce que fait Unreal (source : lecture 001 et diapositives de 2024).** Un dispatch indirect par « bac » de matière ; comptage, réservation et dispersion en trois passes ; enregistrement CPU parallèle à chaque image, proportionnel aux bacs visibles ; taux de nuançage logiciel 2×2 qui retire environ 45 % du nuançage dans la scène montrée. [E10] Le G-buffer est écrit en entier (20 octets par pixel en format « blendable », 80 par défaut en adaptatif, 001 § 7).

**Source secondaire.** Un billet de 2026-09 qui traduit la présentation de DOOM donne « jusqu'à 200 µs » gagnés par la classification de tuiles sur Xbox Series X|S. **Non vérifié** dans les diapositives. [E34]

**Contre-exemple utile.** Un essai WebGPU sur Apple Silicon (blog, 2026-05-06, herbe, 200 000 instances) mesure qu'un « resolve » de tampon de visibilité perd contre le forward : environ 4 ms de lectures incohérentes des matrices d'instance. Source secondaire, une seule personne, pas notre cas, mais elle appuie les bancs B2 et B3 (014 § 7). [E33]

**Comment battre Unreal.**

| Axe | Unreal | Notre voie (inférence) | À mesurer |
|-----|--------|------------------------|-----------|
| CPU | un dispatch par bac visible ; enregistrement chaque image | **un dispatch indirect par permutation de shader** ; la matière est une donnée du pixel ; le CPU ne dépend plus du nombre de matières (EX-7) | CPU par nombre de matières, 10 à 1000 |
| Registres | un shader de matière par bac, pas de classes d'éclairage | classes de tuiles 32×32 sur matière **et** éclairage : peau, tissu, décalque, sous-surface | ms par classe, occupation |
| Mémoire | G-buffer large écrit puis relu | **fusion texturage + éclairage sans G-buffer** pour les tuiles de classe simple ; G-buffer mince seulement pour les classes complexes et pour ce que d'autres passes relisent | octets par pixel, ms (banc B-fusion) |
| Décalques | un dessin par décalque, plus DBuffer (SHG-F9) | décalques en grappes + mise à jour du G-buffer par tuiles marquées | ms, plafond par cellule |
| Plateformes | taux de nuançage logiciel 2×2 | taux de nuançage en calcul 2×2 (VRCS) lisible et réglable ; compression de tuiles de Metal | ms, FLIP |

**Pari honnête.** *DOOM* écrit « texturage, décalques et éclairage dans un seul shader » parmi ses **travaux futurs** à cause des registres et de la complexité. [E7] La fusion que je propose est donc un **pari à mesurer**, pas une pratique établie. Sur M3 et suivants, la « mise en cache dynamique » (Apple9) allège la pression des registres ; sur M2 Max (Apple8) elle n'existe pas. [E16], [E17] DEC-148 : lire les capacités au démarrage.

### 2.3 Décalcomanies

**État publié (source).**

- Décalques en grappes (MJP, 2016) : mêmes listes que les lumières, projetés dans la passe d'ombrage. Chiffre (GTX 970, 1080p, environ 11 décalques couvrant l'écran : 1,50 ms → 2,00 ms en différé) repris de `P6-…/026-particules/003-…`, § 3.8. [E30]
- *DOOM Eternal* (2020) : décalques « géométriques » par un tampon d'indices R8 après la pré-passe de profondeur, environ 50 µs ; décalques projetés dans un binning hybride tuiles + grappes. [E30]
- *DOOM: The Dark Ages* (2025-2026) : décalques géométriques et projetés **dans la passe de mise à jour du G-buffer**, grille de décalques en grappes, tuiles à bit « décalque » dans la classification. [E7], [E9]
- Wicked Engine (MIT) : décalques dans le rendu « Forward+ » avec dérivées explicites ; calcul de visibilité en calcul facultatif, plus lent sur GPU faibles, plus rapide sur grands GPU. [E29]

**Brevet (voir 015).** Activision US 12,064,688 : j'ai lu sa revendication 1. Elle décrit une division progressive du champ de vision en unités de plus en plus fines, avec un sous-ensemble de décalques par niveau. Elle est limitée à un jeu multijoueur exécuté par un serveur. **Contrainte de design (inférence) :** la liste de décalques d'une cellule fine **ne doit jamais être dérivée** de la liste d'une cellule grossière. Même si les lumières ont une grille à deux niveaux (§ 2.1), les décalques se rangent directement dans la grille fine, à un seul niveau (T-RND-27, T-NON-33).

**Comment battre Unreal.** Unreal dessine un cube par décalque et par étape (SHG-F9), avec DBuffer qui force la pré-passe complète. Nous n'avons aucun dessin CPU par décalque. Seules les tuiles marquées exécutent la mise à jour. Coût CPU nul par décalque ; coût GPU proportionnel aux tuiles marquées. **Inférence**, à mesurer au banc B9.
