# Étude de l'image temporelle : anti-crénelage, agrandissement, génération d'images, effets de fin d'image (état de l'art au 18 novembre 2026)

| | |
|---|---|
| **Sujet** | tout ce qui se calcule sur plusieurs images ou en fin d'image : anti-crénelage temporel, agrandissement (upscaling) à nous et des fabricants, génération d'images, débruitage temporel, flou de mouvement, profondeur de champ, bloom, exposition automatique, tonalité et étalonnage, grain et effets de lentille |
| **Specs couvertes** | `docs/specs/upscaling-temporel.md` ; ce qui touche à la fin d'image dans `renderer-shading-et-eclairage.md` |
| **Chantiers** | P3 (design `upscaling.md`) et P3c (design `image-finale.md`) |
| **Étude écrite par** | agent de recherche (DEC-140, DEC-150, vague 2) |
| **Statut** | brouillon pour les architectes et pour le mainteneur ; ni design, ni spec, ni code |

## Comment lire ce document

- Chaque affirmation porte une marque. **source** : lu sur la page ou le document cité (le numéro
  `[S#]` renvoie à la liste de la section 13). **inférence** : mon raisonnement pour notre moteur.
  **non vérifié** : vu dans un résumé, de mémoire, ou page illisible.
- Aucun chiffre n'est une mesure de notre moteur. Chaque chiffre porte son matériel quand la
  source le donne ; quand elle ne le donne pas, je l'écris.
- Les doublons sont évités : la génération d'images **côté latence** et le HDR **côté écran** sont
  traités dans `etude-affichage-latence.md` ; le débruitage de la lumière indirecte et la
  lumière dans `etude-rendu.md`. Ici je ne reprends que ce qui touche l'image.
- Le 18 novembre 2026, les recherches sur internet ont été limitées : le quota de recherches de la
  session, partagé entre tous les agents, s'est épuisé après une vingtaine de requêtes. La suite
  s'est faite par lecture directe de pages connues (documentation, dépôts, brevets, présentations).
  Les sujets les moins documentés ici (flou de mouvement, profondeur de champ récente, grain,
  lentille) le disent. Voir la section 12.

## 1. Ce que le mainteneur a décidé, et la question que l'étude tranche

**Décisions qui cadrent le sujet.**

- DEC-148 (règle d'or) : la machine du mainteneur n'est pas une référence ; toutes les plateformes
  et tous les matériels à égalité (D3D12, Vulkan, Metal, PlayStation, mobile, web ; avec ou sans
  unités de calcul matriciel). Rien n'est supposé.
- DEC-142 : aucune fonction absente ; un chemin qui manque de matériel est écrit et bloqué,
  visible. Table « capacité, chemin, repli », et un niveau de qualité par palier de matériel.
- DEC-146 (4) : le débruiteur de MetalFX est une option à côté du nôtre. **Inférence** : même
  logique pour tous les produits des fabricants : notre agrandisseur existe partout ; ceux des
  fabricants sont des options, choisies quand elles gagnent à la mesure (DEC-130).
- DEC-149 : la famille ReSTIR est écartée à cause de brevets accordés. Même méthode ici : lire les
  brevets avant de choisir (section 3).
- DEC-069 : plus d'images par seconde qu'Unreal, pour une image plus belle. C-10 : cible de 120
  images par seconde ; C-11 : qualité d'image mesurée contre une référence.
- Étude d'affichage : la génération d'images est une option, comptée à part, jamais le moyen de
  tenir 120 (R8 de `etude-affichage-latence.md`).

**But posé par le mainteneur** : « les plus beaux jeux du monde », réalisme extrême, **120 images
par seconde**. À 120 images par seconde, une image dure 1000 / 120 ≈ **8,33 ms** (arithmétique).
Tout ce qui suit se juge dans cette durée : le moteur entier, ombres, lumière et chaîne finale
comprises.

**La question que l'étude tranche.** Comment obtenir une image réaliste et stable à 120 images par
seconde en rendant moins de pixels que l'écran n'en montre, **sans dépendre d'un fabricant, d'un
brevet ou d'un matériel** ; et que faut-il changer dans la spec et les briefs P3 et P3c.

## 2. Ce que nos documents prévoient aujourd'hui

**La spec `upscaling-temporel.md`** (lecture d'Unreal, brouillon) décrit un agrandisseur temporel
à jitter, vecteurs de mouvement, historique en deux étages, rejet par analyse de teinte,
anti-crénelage spatial des pixels rejetés, résolution dynamique, point d'insertion pour les
produits tiers. Elle relève onze défauts (TSR-F1 à TSR-F11), dont : interface tierce pauvre (pas
de masque de réactivité), travail complet quand rien ne change (D16), résolution dynamique à
mesure retardée, explosion de permutations de shaders, vitesse écrite seulement pour les objets
mobiles et liée au flou de mouvement, aucun point d'accroche pour la génération d'images. Elle
pose dix-huit exigences (EX-1 à EX-18) et douze questions (Q-1 à Q-12).

**Le brief P3** (`P3-renderer.md`) demande un « upscaler maison », l'intégration des upscalers des
constructeurs, la résolution dynamique et les vecteurs de mouvement ; statut : maison et MetalFX
mesurés, DLSS et XeSS « conçus sans être mesurés », un portage de FSR vers Metal « à évaluer ».
Il laisse la chaîne finale (au-delà de l'agrandissement) à P3c.

**Le brief P3c** (`P3c-image-complete.md`) range dans `image-finale.md` : transparence, exposition,
tonalité, bloom, effets d'image en option, composition ; techniques T-RND-16 (grande plage jusqu'à
l'écran) et T-RND-17 (transparence indépendante de l'ordre). Il ne dit rien de la profondeur de
champ, du flou de mouvement, du grain, de la lentille, ni d'un agrandisseur à réseau de neurones.

**Ce qui manque** (inférence, d'après ces trois documents) : un agrandisseur à réseau de neurones à
nous ; une analyse de brevets ; la génération d'images ; des coûts publiés pour la chaîne finale ;
une table « capacité, chemin, repli » ; une cible de budget à 120 images par seconde.

## 3. Les brevets : à lire avant de choisir

Méthode de DEC-146 et DEC-149. Les brevets lus l'ont été sur leur texte officiel (pages du bureau
américain des brevets) ; j'ai lu la page de titre et les revendications. **Ce n'est pas un avis
juridique.**

### 3.1 US 10,116,916 B2 : l'écrêtage par variance dans l'anti-crénelage temporel (NVIDIA)

- **Source** [S1] : titre « Method for data reuse and applications to spatio-temporal supersampling
  and de-noising » ; NVIDIA ; déposé le 7 mars 2017, provisoire du 17 mars 2016 ; accordé le 30
  octobre 2018 ; ajustement de durée de 28 jours ; 18 revendications.
- **Source** [S1] : la revendication 1 demande, pour chaque pixel : échantillonner la couleur résolue de
  l'image précédente ; calculer la **moyenne** et la **variance par composante** de la couleur sur le
  voisinage du pixel dans l'image courante ; construire une boîte alignée sur les axes à partir de la
  moyenne et de l'**écart-type** ; ajuster la couleur de l'historique sur cette boîte ; la mélanger
  avec la couleur courante. Les revendications dépendantes ajoutent l'écrêtage à la boîte, les
  vecteurs de mouvement et un filtre bicubique ; d'autres couvrent des images composites en couches
  et la stéréo.
- **Source** [S1] : le texte du brevet présente l'écrêtage par boîte min/max du voisinage (la
  « neighborhood clamping » de la littérature) comme **art antérieur**.
- **Inférence** : l'échéance nominale est vers mars 2037 plus 28 jours (vingt ans après le dépôt). La
  technique visée est le cœur de nombreux anti-crénelages temporels actuels. **Non vérifié** : la
  validité du brevet, d'éventuelles licences, son état de maintien.
- **Conséquence pour nous** (inférence) : le rejet d'historique **ne doit pas** construire une boîte
  « moyenne ± k écarts-types » par canal. Voies sans ce brevet : boîte min/max du voisinage (citée
  comme antérieure), tests de profondeur et de vitesse, jugement appris par le réseau. Une famille
  voisine, « History clamping for denoising dynamic ray-traced scenes » (US 11,783,455 B2 et
  ses sœurs), concerne le débruitage ; **non lue** (page illisible) : à lire avant tout filtre
  temporel de lumière.

### 3.2 US 12,039,694 B2 : agrandissement vidéo par réseaux de neurones (NVIDIA)

- **Source** [S2] : « Video upsampling using one or more neural networks » ; NVIDIA ; déposé le 6
  décembre 2021 comme continuation d'une demande du 9 septembre 2019 ; accordé le 16 juillet 2024 ;
  clause de renoncement terminale ; 33 revendications.
- **Source** [S2] : les revendications indépendantes (1, 12, 23) portent sur une **puce** ou un
  **processeur** comprenant un cœur graphique avec antémémoire d'instructions, mémoire partagée,
  unités à virgule flottante 16, 32 et 64 bits, unités entières **et unités de calcul matriciel**
  (demi-précision ou entiers 8 bits), plus un système qui agrandit une image basse résolution, la
  mélange avec des données d'une image précédente, l'agrandit par un réseau de neurones, et
  mélange la sortie avec une image précédente. Dépendantes : 1080p vers 4K, prise en compte du
  jitter, déformation de l'image précédente, mélange sur la luma.
- **Inférence** : la revendication est liée au **matériel** (la puce). Un moteur qui n'est pas un
  fabricant de puces n'est pas, à première lecture, celui qu'elle vise ; mais je n'ai pas lu la
  demande mère (16/565,088), qui peut avoir des revendications logicielles plus larges.
  **Non vérifié.**

### 3.3 US 12,657,655 B2 : mélange temporel d'images par réseaux de neurones (NVIDIA)

- **Source** [S3] : « Temporal image blending using one or more neural networks » ; déposé le 3
  décembre 2021 ; accordé le 16 juin 2026 ; ajustement de 326 jours ; 20 revendications.
- **Source** [S3] : la revendication 1 demande : obtenir les vecteurs de mouvement de l'image courante ;
  obtenir ceux de l'image précédente **depuis un tampon où ils sont stockés à une résolution plus
  basse** ; les **agrandir** à la résolution de sortie ; générer l'image à partir des deux, **en
  appliquant un décalage de jitter aux vecteurs de l'image précédente avant de s'en servir**. Les
  dépendantes précisent le jitter différent par image et l'échantillonnage des vecteurs courants
  aux emplacements du jitter ; la revendication 16 ajoute des réseaux de neurones.
- **Inférence** : le point caractéristique est l'**historique de vecteurs de mouvement stocké à basse
  résolution, agrandi et recalé par le jitter**. Notre agrandisseur n'a pas besoin de ce
  tampon : il reprojette l'historique de couleur avec les vecteurs de l'image courante. À garder
  comme règle de conception tant que le brevet n'est pas relu par un conseil.

### 3.4 Autres documents vus, non lus

- **Source (résumé de recherche)** : US 12,574,521 « Generating motion information of video frames »
  (réseau de neurones qui produit des informations de mouvement à partir de la profondeur et du flux
  optique) ; la famille NVIDIA « Video frame blending » (demande US 2024/0098216) ; une demande de
  Sony sur une génération d'images prédictive qui utiliserait aussi les entrées de la manette (US
  2026/0320740 A1) ; une demande d'Intel (EP 4738240 A1, mai 2026) qui réutilise des sorties
  intermédiaires du réseau de l'image précédente ; un brevet d'AMD sur un agrandisseur, déposé en
  2019. **Non vérifié** : leur état, leurs revendications ; le fichier de US 12,574,521 dépasse la
  taille de lecture.
- **Inférence** : la génération d'images à base de vecteurs de mouvement et de profondeur est un
  champ très breveté ; il faut le lire avant d'écrire notre génération d'images (recommandation 7).

### 3.5 Ce que cela change

1. Rien de P3 ne s'écrit qui calcule **moyenne ± écart-type** pour rejeter l'historique.
2. Aucun tampon de **vecteurs de l'image précédente à basse résolution, agrandi et recalé** pour
   l'agrandisseur.
3. Une relecture par un conseil en propriété industrielle avant la sortie commerciale, pays de vente
   à l'appui (comme DEC-149) ; d'ici là, ces deux règles de conception.
4. Le coût : aucune des deux ne coûte en qualité (section 4.1).

## 4. L'état de l'art, technique par technique

### 4.1 Anti-crénelage et reconstruction temporelle (TAA, TSR)

**Ce que c'est.** On décale un peu la caméra à chaque image (jitter) et on accumule les images
précédentes en les ramenant à la position actuelle avec les vecteurs de mouvement : c'est un
suréchantillonnage réparti dans le temps. Le défaut : une image ancienne peut être fausse
(désocclusion, ombre qui bouge, transparence). Toute la difficulté est de **décider ce qu'on garde**.

**Référence académique.** Yang, Liu et Salvi, « A Survey of Temporal Antialiasing Techniques »,
*Computer Graphics Forum*, juillet 2020 : définit le TAA comme un suréchantillonnage amorti dans
le temps, le sépare en accumulation et validation de l'historique, et l'étend à l'agrandissement
**source** [S4]. Le fichier du texte n'a pas pu être lu (certificat du serveur) ; le détail des méthodes
de validation (écrêtage, tests d'identité) vient de ma connaissance et du brevet [S1] :
**non vérifié** pour le texte même.

**Qui le fait le mieux, avec chiffres.**

- Agrandisseur d'Unreal (TSR), comparaison seulement. **Source** [S5] (documentation, page non datée) :
  sur PS5 et Xbox Series X, Fortnite chapitre 4, le coût de TSR est d'environ **1,5 ms** effectifs
  (environ 1,1 ms sur le chemin critique, le calcul asynchrone en économisant 0,1) ; la passe de mise
  à jour de l'historique est la plus chère, et un historique à 200 % la rend quatre fois plus chère ;
  niveaux de qualité Low à Cinematic ; sorties « identiques sur toutes les plateformes ». La page cite
  aussi 0,79 ms à 100 % de résolution d'écran sur une scène de démonstration sans nommer le matériel
  (**non vérifié** pour le matériel). Limites avouées : la translucidité sans vitesse traîne ; le moiré
  sur la géométrie dense sous incidence rasante.
- FSR 2 (agrandisseur analytique ouvert, licence permissive de type MIT) **source** [S6], DX12, millisecondes
  arrondies à 0,1, sans netteté : 4K mode Qualité, **0,7 ms** (RX 7900 XTX), 1,2 (RX 6800 XT), 2,8
  (RX 6650 XT), 5,4 (RX 590) ; 1440p Qualité : 0,3 / 0,5 / 1,2 / 2,3 ; 1080p Qualité : 0,2 / 0,3 / 0,6 /
  1,3. Le dépôt décrit un masque de réactivité (0 à 1, plafond conseillé vers 0,9), un masque de
  composition de la translucidité, des « verrous » sur les pixels stables.
- Version pour mobile d'ARM (Accuracy Super Resolution, dérivée de FSR 2, licence MIT) **source** [S7] :
  sur GPU Immortalis G715 et G720, 2800×1260 en mode Qualité 1,5× : **6,5 ms** et **4,1 ms** ;
  mode Performance 2× : 4,6 et 2,5 ms ; 2400×1080 Performance : 3,6 et 2,0 ms. Qualcomm propose
  SGSR 1 (un seul passage, filtre de 12 points) et SGSR 2 (temporel), licence BSD à 3 clauses
  **source** [S8] ; pas de chiffre sur la page.
- Plusieurs jeux utilisent l'agrandissement temporel de fabricant plutôt que le leur : **non vérifié**.

**Ce que fait mieux la recherche récente** (section 4.3) : remplacer les règles de rejet à la main
par un jugement appris, et laisser un réseau prédire le mélange.

**Pièges** (source : spec `upscaling-temporel.md` §9, §11, confirmés par [S5]) : première image sans
historique ; coupure de caméra ; translucidité ; vitesse manquante ; exposition qui change ;
travail intégral quand rien ne change ; permutations de shaders.

**Chez nous** : la spec établit la séquence de jitter (base 2 et 3), la vitesse jointe à la
profondeur, l'historique en deux étages. **Source** [S9] (WWDC 2022) : MetalFX conseille la séquence
de Halton (2,3), 32 décalages pour un agrandissement 2×, soit environ huit échantillons par pixel de
sortie ; le biais de mip vaut log2(largeur de rendu / largeur de sortie) moins un pour le temporel
(−2 pour 2×).

### 4.2 Les agrandisseurs des fabricants (options, DEC-146)

| Produit | Ce que c'est | Matériel | Plateformes et API | Licence et diffusion | Coût publié |
|---------|--------------|----------|--------------------|----------------------|-------------|
| **DLSS 4 / 4.5** (NVIDIA) | réseau de type « transformer » ; la 2e génération (4.5, annoncée au CES 2026) utilise **cinq fois** la puissance de calcul de la 1re, accélérée en virgule flottante 8 bits | cartes RTX ; le 8 bits natif seulement à partir de la série 40 ; sur les séries 20 et 30 le coût monte | Windows et Linux ; **Vulkan et D3D** ; infrastructure Streamline (v2.14.16, DX11 et Vulkan 1.2+) | SDK à licence propre, à télécharger ; dépôt public sans conditions lisibles ; la génération d'images en bibliothèques précompilées | voir ci-dessous |
| **FSR 4 / « Redstone »** (AMD) | agrandisseur ML 4.1.x ; génération d'images ML 4.0.x ; « Ray Regeneration » (débruiteur) ; cache de radiance (aperçu) | RX 9000 (modèle FP8) ; **RX 7000 et 6000 (modèle INT8)** ; certains APU (modèle INT8 léger) ; autre matériel : repli analytique FSR 3.1 | DX12 et Vulkan (pas Vulkan pour Ray Regeneration ni le cache) ; modèle de shader 6.6 | **DLL précompilées signées** ; les exemples sont sous MIT ; l'ancien FSR 2 est ouvert | voir ci-dessous |
| **XeSS 3** (Intel) | agrandisseur, génération d'images, réduction de latence (XeLL) | Intel Arc ; **tout GPU avec DP4a (modèle de shader 6.4)** pour l'agrandisseur | Windows ; greffons Unreal et Unity | « Intel Simplified Software License » : **binaire seul**, ni modification, ni rétro-ingénierie, aucun brevet concédé | non publié sur la page |
| **MetalFX** (Apple) | agrandisseur spatial, temporel, temporel **débruitant**, interpolation d'images | GPU Apple ; la version Metal 4 remaniée emploie le moteur neuronal et les accélérateurs neuronaux des M5 Pro et M5 Max | toutes les plateformes Apple | cadre système d'Apple, fermé | aucun chiffre dans les sessions lues |
| **PSSR 2** (Sony) | agrandisseur ML de la PS5 Pro, refait en réseau « prédicteur de noyaux » | PS5 Pro | interface Sony sous licence | fermé ; hors périmètre de ce dépôt (DEC-148 (4)) | aucun chiffre publié |

**Coûts publiés, avec matériel.**

- DLSS 4.5 : NVIDIA ne donne **aucun chiffre en millisecondes** sur sa page **source** [S10]. Des essais
  de presse donnent des écarts d'images par seconde : RTX 5090, 4K, jeu à tracé de chemin : de 175
  (DLSS 4 mode Performance) à 97 images par seconde avec le modèle M de 4.5, soit environ 4 à 5 ms
  ajoutées (**inférence** : conversion de 5,7 ms vers 10,3 ms, pas une mesure du fournisseur)
  **source** [S11] ; RTX 5070 Ti, 4K : 5 à 9 % plus lent que DLSS 4 ; RTX 3090, 4K : 19 à 26 % plus lent,
  assez pour que le mode Qualité devienne moins rapide que le rendu natif avec TAA **source** [S12].
  **Lecture** : un agrandisseur à gros réseau est un **achat de qualité qui se paie en millisecondes**,
  et se paie plus cher sur le matériel qui n'a pas le calcul 8 bits.
- FSR ML (4.1) mode Performance **source** [S13] : **~1,3 ms** à 4K sur RX 9070 XT, **~3,1 ms** à 4K sur
  RX 7900 XTX, ~0,35 ms à 1080p sur RX 9070 XT, ~2,2 ms à 1080p sur RX 6600 ; ~3,0 ms à 2K sur
  Ryzen AI Max+ 395, ~5,6 ms à 1080p sur Ryzen Z2 A ; mémoire de travail ~318 Mo à 4K, ~81 Mo à
  1080p. Un essai de communauté sur une carte RDNA 2 (BC-250) donne 12 à 26 ms à 4K pour
  l'agrandisseur seul **source** [S14] (matériel hors cible ; il montre où le modèle devient inutilisable).
- XeSS, MetalFX, PSSR : aucun chiffre lisible. **Non vérifié.**

**Ce que ces produits apprennent à notre contrat** (source) :

- MetalFX (WWDC 2022, 2025) **source** [S9, S15] : couleur jittérée, profondeur, mouvement en pixels de
  rendu pointant vers la position précédente, historique tenu par le système, indicateur de remise à
  zéro (première image, coupure), indicateur de profondeur inversée ; en Metal 4, tailles d'entrée
  **dynamiques**, **masque de réactivité**, outil de contrôle de l'exposition (damier gris). Le jitter est
  dans [−0,5 ; +0,5]. L'interpolation d'images vient **après** le tonage, prend couleur, couleur
  précédente, profondeur, mouvement, et peut partager l'objet de l'agrandisseur.
- FSR : couleur linéaire à la résolution de rendu, profondeur inversée conseillée, vecteurs 2D,
  jitter ; **plus besoin de masques de réactivité** avec le modèle ML ; sélection automatique du
  modèle selon le matériel ; intégration par une interface unique chargée dynamiquement **source** [S13].
- DLSS : Vulkan seulement dans Bevy aujourd'hui (crate `dlss_wgpu` 6.0.0 liée au SDK 310.9.1 et à wgpu
  30, SDK téléchargé à part, licence du SDK à respecter, bibliothèque fournie avec l'application) ;
  Bevy ne prévoit ni interpolation d'images ni réduction de latence **source** [S16, S17].

**Licences** (DEC-061) : DLSS, XeSS, PSSR et FSR ML sont des **binaires fermés**. **Inférence** : ils
n'entrent pas dans `deny.toml` (qui juge les crates Rust) ; ils se chargent à l'exécution depuis un
module optionnel, absent par défaut, avec sa licence lue avant diffusion (comme les brevets).

**Honnêteté.** Les agrandisseurs à réseau de fabricant **sont plus nets que les analytiques** et se
distinguent surtout par la stabilité de la géométrie fine ; l'analytique est moins cher et marche
partout. Ils sont fermés, liés à un matériel, et ils changent sous nos pieds avec les pilotes
(MetalFX et FSR se mettent à jour par système ou pilote **source** [S13]). D'où DEC-146 appliqué ici :
option, jamais chemin unique.

### 4.3 Un agrandisseur à nous : réseau de neurones, entraîné par nous, portable

C'est la demande centrale du mainteneur. Ce que la littérature publiée dit.

**Les travaux de référence.**

- **Xiao et coll., « Neural Supersampling for Real-time Rendering »**, SIGGRAPH 2020 (Meta) **source** [S18] :
  réseau temporel à profondeur et vecteurs denses, trouve des résultats stables jusqu'à 4×4.
  Pas de coût donné sur la page ; la référence de coût vient de [S19] : environ **13,9 ms** à 1080p de
  sortie sur RTX 3090 pour une réimplémentation (**source**, matériel nommé).
- **Mercier et coll. (Qualcomm), « Efficient neural supersampling on a novel gaming dataset »**,
  ICCV 2023 **source** [S19, S20] : réseau 4 fois plus efficace à précision égale. Détails lus :
  - Reprojection de l'historique par vecteurs sans jitter, dilatés par blocs de 8×8 (on garde
    l'avant-plan) ; déformation bilinéaire de la sortie précédente et des caractéristiques ; transformation
    espace-vers-profondeur pour revenir à la résolution d'entrée.
  - Réseau : convolutions 3×3 avec ReLU, **peu de couches et de canaux**, tourne à la résolution
    d'entrée ; sort un **masque de mélange**, une image candidate haute résolution et des
    caractéristiques récurrentes ; **le noyau de la première et de la dernière convolution est prédit
    par un petit réseau à partir du jitter** (pré-calculé pour chaque décalage à l'exécution). Trois
    tailles : S, M, L.
  - Mémoire d'historique : **4 canaux** à haute résolution, contre 48 pour Xiao.
  - Coût (RTX 3090, TensorRT, FP16, sortie 1080p, 2×) : **~1,08 ms** (S) à **~3,52 ms** (L),
    contre ~13,9 ms pour Xiao ; la déformation seule : 0,15 ms contre 0,92.
  - Qualité (2×, PSNR / SSIM / LPIPS) : bicubique 29,51 / 0,867 / 0,219 ; DLSS 2.2 30,21 / 0,882 / 0,187 ;
    Xiao 31,89 / 0,908 / 0,140 ; leur S 31,18 / 0,894 / 0,160 ; leur L 32,21 / 0,912 / 0,134. À 4× leur L
    29,42 / 0,840 / 0,238 contre bicubique 26,42. Retirer le jitter fait perdre ~2,3 dB sur scène
    statique ; remplacer les vecteurs du moteur par un flux optique appris perd ~0,7 dB : **les
    vecteurs du moteur valent mieux**.
  - Données : 13 scènes Unity, 8 760 images, 60 images par seconde, résolutions de 270p à 1080p, jitter de
    Halton (2,3) sur 16 positions, **cible** : rendu 2160p avec MSAA 8× réduit de moitié.
  - Entraînement : lots de huit clips de seize images, découpes de 264×264, perte L1, 500 000
    itérations, Adam ; une perte perceptuelle (SSIM et VGG) fait passer le LPIPS de 0,140 à 0,125.
  Ce sont des **mesures de papier** sur une carte de bureau, pas des mesures de notre moteur.
- **PSSR 2 (Sony), SIGGRAPH 2026, Advances in Real-Time Rendering**, « Upgrading PSSR on PlayStation 5
  Pro » **source** [S21, S22] : passage d'un réseau qui prédit la **couleur** à un réseau qui prédit des
  **noyaux** (poids de mélange) ; le réseau ne fait que reconnaître, détecter les bords et filtrer le
  bruit ; **le mélange en grande plage et la reconstruction finale restent en calcul classique** ; la
  plupart des opérations du réseau tournent à **540p ou moins** ; filtre de sortie elliptique de forme
  gaussienne ; entraînement ramené de **quatre mois à une semaine au plus** ; pas de module
  « transformer ». Aucun chiffre en millisecondes dans le résumé lu (**non vérifié** pour la
  présentation elle-même : le PDF des diapositives est illisible).
  **Leçon** : le réseau n'a pas à fabriquer des pixels, il fabrique des **poids** ; c'est plus
  stable, plus petit, plus facile à entraîner, et le gros du travail à haute résolution reste de
  l'arithmétique simple.
- **Arm, Neural Super Sampling (NSS)** et **Neural Frame Rate Upscaling (NFRU)** **source** [S23, S24, S25] :
  modèles pour GPU mobiles à accélérateurs neuronaux, 540p vers 1080p dans les démonstrations ;
  trois modes de qualité ; entrées : couleur, profondeur, mouvement, **historique** ; le modèle
  « prédit des paramètres » ; sortie en B10G11R11 ; « jusqu'à 50 % d'économie de GPU » (revendication
  du fournisseur). La licence des **poids** est « Arm AI Model Community License v1.0 », qui permet de
  réentraîner sur ses propres contenus ; le **code** est sous Apache-2.0. **Outil d'entraînement ouvert** :
  « Neural Graphics Model Gym », Apache-2.0, bêta, exporte en FP32, INT8 avec entraînement
  conscient de la quantification (QAT) ou après coup (PTQ) vers un format lu par les extensions
  de Vulkan pour le ML ; il demande CUDA 13.1+ et une carte NVIDIA pour entraîner **source** [S24].
  Plus utile encore : une **couche d'émulation** exécute ces extensions de Vulkan pour le ML sur
  **n'importe quel GPU Vulkan capable de calcul** (en traduisant en shaders de calcul) **source** [S26].
  NFRU produit une image intermédiaire entre T−1 et T+1 et utilise un flux optique pour les ombres et
  les particules qui n'ont pas de vecteurs **source** [S25].

**Comment un réseau tourne sur tous les matériels** (le cœur de DEC-148).

| Capacité | Chemin | Source |
|----------|--------|--------|
| produit scalaire entier 8 bits empaqueté (DP4a, modèle de shader 6.4, Vulkan : produit scalaire entier) | **plancher universel** ; XeSS et FSR l'emploient pour « tout matériel » | [S13, S46] ; XeSS : tout GPU en modèle 6.4 |
| matrices coopératives (Vulkan `VK_KHR_cooperative_matrix`, ratifiée ; D3D12 vecteurs coopératifs en modèle de shader 6.9, **aperçu** en juin 2025 ; Metal 4 tenseurs et primitives de performance) | chemin des cartes à unités matricielles ; formes et types **interrogés sur l'appareil** | [S27, S28, S29] |
| extensions ML de Vulkan (tenseurs, graphes de données) | mobiles ARM ; émulables ailleurs | [S25, S26] |
| accélérateurs neuronaux du M5 Pro et M5 Max | via Metal 4 et MetalFX | [S29] |
| rien de tout cela | agrandisseur analytique à nous (4.1), sans réseau | **inférence** |

**Inférence — architecture recommandée** (ce que je propose de construire et de mesurer, pas une
mesure) :

1. **Étage 1 analytique, partout** : agrandisseur temporel classique sans écart-type ni tampon de
   vecteurs bas-rés (section 3), avec jitter de Halton, masques de réactivité, historique à 4
   canaux en plus de la couleur. C'est le **palier sans matrice**, le repli de toutes les tables.
2. **Étage 2 : un petit réseau qui prédit des poids**, à la manière de PSSR 2 et du « S » de Qualcomm :
   convolutions 3×3, peu de canaux, à la résolution d'entrée, qui sort un masque de mélange, un
   candidat et des caractéristiques récurrentes. Les **mêmes poids** servent tous les chemins :
   entiers 8 bits quantifiés (entraînement conscient de la quantification) pour le produit
   scalaire empaqueté, et les mêmes entiers sur les unités matricielles. Un seul réseau par palier
   (S, M, L), choisi au démarrage d'après un petit banc de calibration, réglable.
3. **Entraînement par nous**, en PyTorch (licence permissive, **non vérifié** ici), sur des scènes de
   **notre** moteur (aucune donnée tierce), avec jitter de Halton, biais de mip, cibles à 8× de
   suréchantillonnage, perte L1 puis perceptuelle ; code ouvert d'Arm (Apache-2.0) comme point de départ
   possible et **non comme dépendance** (ses poids ont une licence propre).
4. **Portabilité** : les shaders sont écrits une fois en Slang (déjà prévu) ; trois variantes de
   multiplication (produit scalaire empaqueté, matrices coopératives, tenseurs) générées et
   compilées à chaque contrôle même sans le matériel (DEC-142 (3)).
5. **Mesure** : section 10.

**Pourquoi c'est faisable et pourquoi ça bat** (inférence, appuyée par [S19, S21]) : un réseau de cette
taille coûte environ 1 à 3,5 ms sur une carte de 2020 en FP16 ; le passage à des poids et des
entiers 8 bits réduit encore ; et il bat un agrandisseur analytique sur la stabilité de la géométrie
fine, au prix de millisecondes. Le gain n'est pas garanti sur nos scènes : **pari à mesurer**.

### 4.4 Génération d'images (côté image)

La latence et la présentation sont traitées dans `etude-affichage-latence.md` §2.4 ; je ne les reprends
pas.

**État de l'art.**

- **FSR 3 génération d'images** **source** [S30] : interpolation et flux optique ; peut tourner sur la file
  de présentation ou sur une file asynchrone ; **coût (FG seule), Ryzen 9 7950X, sans netteté, sans
  asynchrone** : 4K mode Qualité **1,7 ms** (RX 7900 XTX), 2,4 (RX 6800 XT), 5,0 (RX 5700 XT) ; 4K sans
  agrandissement : 2,4 / 3,8 / 7,3 ; 1440p Qualité : 0,9 / 1,3 / 2,4 ; 1080p : 0,6 / 0,9 / 1,6. Il faut une
  composition de l'interface avec **trois voies** : interface dans une cible à part, interface dessinée
  par le moteur sur les images générées, ou comparaison d'images avec et sans interface ;
  rythme régulier en prenant la main sur la chaîne d'échange ; il vaut mieux interpoler à partir
  d'au moins 60 images par seconde et éviter moins de 30.
- **DLSS 4** **source** [S31] : un modèle d'IA remplace le matériel de flux optique ; « 40 % plus
  rapide, 30 % de mémoire en moins » ; il ne s'exécute qu'une fois par image rendue ; la mesure du
  rythme d'affichage passe dans le moteur d'affichage de Blackwell (« flip metering »). Les multiples
  (jusqu'à 6×) sont annoncés en 2026 **source** [S10].
- **MetalFX interpolation** **source** [S15] : tout au long de la famille Apple, couleur, couleur
  précédente, profondeur, mouvement ; **après** le tonage ; trois voies pour l'interface (composée ;
  hors écran ; dessinée à chaque image) ; il ajuste les vecteurs au mouvement réel de la
  simulation, donc le pas de temps et la caméra doivent être justes ; au moins 30 images par seconde en entrée ;
  diagnostic du rythme par le HUD de Metal.
- **Arm NFRU** **source** [S25] : un réseau prédit des paramètres pour construire l'image T à
  partir de T−1 et T+1, avec un flux optique pour les effets sans vecteurs ; jusqu'à 2×.
- **Recherche** : « Motion Vector-Based Frame Generation for Real-Time Rendering » (Pacific Graphics
  2025) **source** [S32] : les vecteurs du moteur guident l'estimation du flux intermédiaire, avec un
  encodeur-décodeur ; **aucun chiffre sur la page**.

**Ce qui ressort** (inférence) : l'interface est partout la même (couleur, couleur précédente, profondeur,
mouvement, interface séparée, pas de temps) ; le coût est de l'ordre de 1 à 2,5 ms à 4K sur une carte
récente ; **tout le monde exige 30 à 60 images par seconde en entrée**. La génération d'images sert
à la fluidité vue, elle n'aide pas la latence ni ne remplace les 120 images rendues : c'est la conclusion
de l'étude d'affichage, confirmée. Elle exige un **point d'accroche** (spec Q-7).

### 4.5 Débruitage temporel (côté image)

Traité pour la lumière dans `etude-rendu.md`. Ici ce qui touche l'agrandisseur : **un seul historique**.

- **NRD** (NVIDIA Real-Time Denoisers v4.18.0) **source** [S33] : trois débruiteurs (ReBLUR, ReLAX, SIGMA),
  indépendants de l'API (le moteur lance les passes de calcul), **RTX 4080, 1440p natif** : ReBLUR
  diffus et spéculaire **2,55 ms**, ReLAX 3,25 ms, SIGMA (ombres seules) 0,40 ms ; mémoire de travail
  ~148 Mo à 1080p pour ReBLUR. **Licence : non lisible sur la page** (non vérifié).
- **SVGF** (HPG 2017) **source** [S34] : environ **10 ms ± 15 %** à 1080p « sur du matériel moderne de
  l'époque » (sans le nommer) ; 5 à 47 % de meilleure similarité structurelle que ses concurrents
  de l'époque.
- **OIDN** (Intel, Apache-2.0, v2.5.1) **source** [S35] : CPU x86 et ARM, CUDA, HIP, SYCL, **Metal** ;
  utilisable en temps réel selon le matériel, **pas stable dans le temps**.
- **MetalFX débruitant** **source** [S15] : fusionne débruitage et agrandissement ; entrées en plus :
  normales, albédo diffus, rugosité, albédo spéculaire ; optionnelles : distance de rebond, masque de
  force, calque de transparence.
- **FSR Ray Regeneration** (ML, v1.2.1) **source** [S36] : débruiteur appris d'AMD, DX12 seulement.

**Recommandation** (inférence) : l'agrandisseur reçoit un **tampon de données de débruitage**
(albédos, normales, rugosité) prévu depuis P3 comme le dit `etude-rendu.md` (reco. 9) ; un
agrandisseur-débruiteur à nous est un **troisième étage possible** du même réseau (mêmes entrées que
MetalFX) mais ne se décide qu'après les bancs de lumière indirecte (P3c, P10).

### 4.6 Flou de mouvement

- **Source** [S37] : Jimenez (Sledgehammer), SIGGRAPH 2014 : étend la couleur le long de la vitesse, avec
  un masque alpha pour les gradients de silhouette ; **vitesse par tuiles** ; une fonction décide quels
  échantillons contribuent à la reconstruction de l'arrière-plan ; la rotation de caméra n'est pas floutée
  dans leur cas de jeu à la première personne. Aucun coût par effet n'est publié dans la présentation.
- La spec (§4, étape 12 ; Unreal en comparaison) fait réutiliser à ce flou l'aplatissement de vitesse
  que produit l'agrandisseur : **source** (spec).
- **Page de McGuire (reconstruction pour flou plausible, I3D 2012)** : illisible ; **non vérifié**.
  **Inférence** : méthode par tuiles de vitesse maximale, voisinage maximal, puis collecte à échantillons
  pondérés, qui est la base de la plupart des jeux.
- **À éviter** : le seuil d'émission de vitesse lié au flou (TSR-F5) ; un flou qui change
  l'agrandissement.
- **À 120 images par seconde** (inférence) : le flou de mouvement perd de son rôle de lissage ; il
  reste un choix de style et d'obturateur, **éteint par défaut sur les paliers hauts ?** : question 6.

### 4.7 Profondeur de champ

- **Source** [S37] : Jimenez 2014 : « scatter-as-you-gather » qui approche une vraie floue de lentille ;
  gère la transparence au moyen d'un masque alpha ; pixels classés avant-plan et arrière-plan par le
  cercle de confusion maximal par tuile ; résultats demi- et pleine résolution mélangés ; **la
  translucidité reste un problème** (une passe séparée jugée trop chère pour le projet).
- **Source** [S38] (GPU Gems 3, Infinity Ward, 2007, **dépassé**) : une méthode à quatre étapes, **1 à
  1,5 ms à 1024×768 sur Radeon X1900 et GeForce 7900**, environ 9,6 lectures de texture par
  pixel ; limites : fuite des objets nets sur le flou, rayons de flou trop grands.
- **Source** (spec) : la profondeur de champ se calcule à la résolution de rendu, **avant**
  l'agrandisseur, et la translucidité d'après profondeur de champ reste séparée pour lui. **Source**
  [S9] : MetalFX conseille de lancer l'agrandisseur **avant** le post-traitement parce que celui-ci peut
  le gêner. **Les deux conseils se contredisent pour la profondeur de champ** : à trancher par un banc (section 10, B7).
- **Inférence** : pour le réalisme extrême, la profondeur de champ est un effet de **style** (objectif de
  cinéma) plus qu'un besoin de jeu ; un module optionnel (DEC-101), à coût nul éteint.

### 4.8 Bloom

- **Source** [S37] : pyramide de filtres plutôt que flous séparés, « meilleure stabilité temporelle » ;
  **pas de seuil de luminosité** (le bloom est mélangé à faible niveau, vers 0,04) ; pondération des
  échantillons par 1/(1 + luma) au premier sous-échantillonnage pour **supprimer les points brillants
  isolés** (« fireflies ») ; tente 3×3 au remontage.
- **Inférence** : c'est aujourd'hui la base de presque tous les bloom de jeu ; le bloom de Trillion3D à
  six flous vient d'Unreal (brief P3c) et ne se reprend pas. Les copies réduites à 1/2, 1/4, 1/8 existent
  déjà pour l'exposition ; les partager avec l'agrandisseur évite de les recalculer (spec EX-12).
- **Physique** : **non vérifié** ici : le bloom par convolution avec la forme de la pupille (diffraction)
  donne un halo plus réaliste mais coûte plus ; à mesurer en niveau haut.

### 4.9 Exposition automatique

- **Source** [S39] : histogramme de luminance en logarithme à **256 cases** en calcul (case 0 pour le
  presque noir sous 0,005), moyenne pondérée, exposition selon la méthode de Lagarde et de Rousiers
  (Lmax = 9,6 · Lavg, constantes S = 100, K = 12,5, q = 0,65), adaptation par interpolation
  exponentielle vers la cible ; passes en groupes de 16×16 avec fusion atomique dans la mémoire
  partagée ; l'auteur préfère l'histogramme à la moyenne géométrique (qui surpondère les valeurs
  extrêmes) ; non traité : écrans HDR ; pas de chiffre de temps.
- **Source** [S15] : MetalFX demande l'exposition comme **indication** et offre un outil de contrôle
  (damier gris) ; la spec fait de la **pré-exposition** une entrée de l'agrandisseur (EX-1, CL-12).
- **Inférence** : l'exposition se calcule à partir de l'image **agrandie et stable**, sur les copies
  réduites ; la valeur de l'image précédente sert de pré-exposition ; un histogramme avec zone centrale
  pondérée et percentiles est un bon défaut ; la vitesse d'adaptation est un réglage (règle n°4),
  différente vers le clair et vers le sombre (réglage par direction).

### 4.10 Tonalité et étalonnage

Le HDR côté écran est dans `etude-affichage-latence.md` §2.6. Ici : **quelle courbe**.

| Courbe | Ce que c'est | Licence ou diffusion | Source |
|--------|--------------|----------------------|--------|
| **Khronos PBR Neutral** | tonage pour sRGB, sans décalage de teinte, dérivées continues, **inversible analytiquement** ; fournie en code de shader, configuration OCIO et table 3D | licence non lue sur la page (**non vérifié**) | [S40] |
| **Tony McMapface** | table 3D « volontairement ennuyeuse », sans contraste ajouté ni saturation, sans réglage ; modèle de perception (compression de luminance, légère désaturation) | **Apache-2.0 ou MIT**, au choix ; le générateur n'est pas publié | [S41] |
| **AgX** | configuration OCIO et tables ; teinte plus stable que les courbes filmiques | licence non affichée (**non vérifié**) | [S42] |
| **ACES 2.0** | transformée de sortie avec tonage, compression de chroma et de gamme, limitation du blanc, codage d'affichage ; documentation en CC BY 4.0, système « libre et ouvert » | à lire (date de sortie non lue sur la page) | [S43] |

**Inférence** : un moteur « les plus beaux jeux du monde » n'impose pas une courbe : il offre un
**étalonnage par projet** (table 3D, comme le fait Tony McMapface) avec une **base neutre à nous**
et deux ou trois courbes prêtes, y compris une version qui s'adapte à la crête de l'écran en HDR
(l'étude d'affichage fixe la lecture de la crête). La courbe est un réglage (règle n°4) ; la table 3D
est la forme **portable** et **pas chère** (une lecture de texture). Le tonage vient **après**
l'agrandisseur et **avant** l'interpolation (MetalFX) ; le bloom reste en linéaire avant le tonage.
L'étude n'a pas pu lire un papier récent sur le tonage perceptuel pour HDR (**non vérifié**).

### 4.11 Grain, effets de lentille, bandes de couleur

- **Source** (page illisible, voir section 12) : « Banding in Games » (Playdead) et sa bibliographie recommandent
  un **bruit de lissage triangulaire** (dither) avant la quantification de sortie, et rappellent que
  les formats 8 bits bandent dans les dégradés sombres. Le texte lui-même n'a pas pu être lu ; **non
  vérifié** pour les recommandations exactes ; **inférence** : un bruit bleu ou triangulaire avant la
  conversion finale, appliqué **après** l'agrandisseur pour ne pas entrer dans l'historique.
- **Grain de film** : aucune source lue. **Non vérifié.** **Inférence** : le grain est un effet de style
  ajouté à la toute fin, à coût nul éteint ; **il ne doit jamais entrer dans l'historique** ni dans
  les masques.
- **Éclats d'objectif** : la page du papier de référence sur les éclats physiques (MPI, Hullin et
  coll.) était inaccessible. **Non vérifié.** **Inférence** : module optionnel à part, éteint par défaut.
- **Aberration chromatique, vignettage, distorsion** : la spec lit une table de déformation d'objectif
  appliquée dans l'agrandisseur pour éviter un second agrandissement ; MetalFX 2026 annonce le support
  d'un champ de distorsion **source** [S29]. **Inférence** : la distorsion se plie dans l'agrandisseur.

### 4.12 Budget de 8,33 ms (proposition, inférence)

Tout est à mesurer. Repères publiés qui bornent le choix : agrandisseur ML d'AMD 1,3 à 3,1 ms à 4K
(mode Performance, RX 9070 XT et 7900 XTX) [S13] ; TSR d'Unreal ~1,5 ms sur PS5 [S5] ; génération
d'images 1,7 à 2,4 ms à 4K [S30] ; réseau de Qualcomm S 1,08 ms à 1080p sur RTX 3090 [S19].

| Poste | Cible proposée à 120 i/s, palier standard (**à mesurer**) |
|-------|------------------------------------------------------------|
| Rendu (géométrie, ombres, lumière) | ce qui reste |
| Agrandisseur | ≤ 1,5 ms |
| Exposition, bloom, tonage, grain, étalonnage | ≤ 0,8 ms au total |
| Profondeur de champ, flou de mouvement (modules) | ≤ 0,7 ms chacun quand allumés |

Ces cibles ne sont **pas** des mesures : elles sont dérivées des chiffres ci-dessus et servent de
budget d'essai pour les bancs de la section 10.

## 5. Par plateforme

| Plateforme | Agrandisseur à nous | Produits des fabricants (options) | Génération d'images | Notes |
|------------|---------------------|-----------------------------------|---------------------|-------|
| **Windows, D3D12** | étage 1 partout ; étage 2 : produit scalaire empaqueté (modèle 6.4) ou **vecteurs coopératifs** (modèle 6.9, aperçu en 2025 [S27]) | DLSS (cartes RTX), FSR ML (RDNA 2 et plus par INT8, RDNA 4 par FP8), XeSS (tout GPU en 6.4) | FSR, DLSS-G, XeSS-FG | pilotes différents selon fabricant ; FSR ML exige le modèle 6.6 [S13] |
| **Xbox** | même chemin D3D12 (kit de la console) | non vérifié (accord du constructeur) | non vérifié | DEC-148 (4) : dépôt à part sous licence ; **non vérifié** |
| **Linux et Android, Vulkan** | étage 1 ; étage 2 par produit scalaire, **matrices coopératives** (ratifiée [S28]) ou extensions ML (ARM) | DLSS (Vulkan), FSR (Vulkan pour l'agrandisseur), XeSS selon la version | FSR (Vulkan) | pas de FSR Ray Regeneration en Vulkan [S36] |
| **macOS, iOS, iPadOS, Metal** | étage 1 ; étage 2 par primitives de performance et tenseurs de Metal 4 | **MetalFX** (spatial, temporel, débruitant, interpolation) | MetalFX interpolation | les accélérateurs neuronaux sont une particularité des M5 Pro et M5 Max [S29] ; le M2 Max n'en a pas (**non vérifié** par page) |
| **PlayStation** | l'agrandisseur à nous reste possible | **PSSR** par l'interface de Sony | non vérifié | accord du constructeur |
| **Mobile (Android, iOS)** | étage 1 optimisé tuiles ; réseau seulement si accélérateurs | **ARM ASR** (MIT), **SGSR 1 et 2** (BSD-3), Arm NSS (poids sous licence propre) | NFRU (poids sous licence propre) | coûts publiés sur 2 GPU ARM [S7] |
| **Web (WebGPU)** | étage 1 ; étage 2 : **non vérifié** (aucune source lue sur les matrices ou le produit scalaire en WebGPU) | aucun produit connu | non | réduction à l'export (P8b) |

**Inférence** : sur toutes les lignes, l'étage 1 est écrit et mesuré partout ; l'étage 2 est **bloqué visible**
quand la capacité manque, jamais retiré (DEC-142).

## 6. Tables « capacité, chemin, repli » (DEC-142) et paliers de qualité

### 6.1 Par technique

| Technique | Capacité demandée | Chemin pris | Chemin de repli | État |
|-----------|-------------------|-------------|-----------------|------|
| Agrandissement, étage 1 | calcul de base | analytique à nous | pas d'agrandissement (résolution native) | à mesurer (M2 Max) |
| Agrandissement, étage 2 | produit scalaire entier empaqueté | réseau INT8 | étage 1 | à mesurer |
| idem | matrices coopératives, vecteurs, tenseurs | même réseau, grosse variante | produit scalaire | conçu sans être mesuré sauf Metal |
| Agrandisseur de fabricant | présence du produit, du pilote, de la licence | produit si gagnant à la mesure (DEC-130) | le nôtre | option |
| Génération d'images | file de présentation précise, vecteurs et profondeur propres, entrée ≥ 30 à 60 i/s | module optionnel | désactivée, visible | option, comptée à part |
| Débruitage | tampon de données | à nous ; MetalFX débruitant en option (DEC-146) | filtre de base | voir `etude-rendu.md` |
| Flou, profondeur de champ | calcul | à nous | éteint | module |
| Exposition, bloom, tonage | calcul | à nous | — | partout |

### 6.2 Niveaux de qualité par palier de matériel (proposition, inférence)

| Palier | Matériel typique | Agrandisseur | Historique | Effets |
|--------|------------------|--------------|------------|--------|
| **A, modeste** | GPU intégré, mobile sans accélérateur, web | étage 1 seul | 100 % de la sortie, 11-11-10 bits | bloom léger, tonage, pas de profondeur de champ |
| **B, courant** | GPU séparé de milieu de gamme, console | étage 1 + réseau S en produit scalaire INT8 | 100 % | + flou de mouvement par tuiles |
| **C, élevé** | unités matricielles (RTX, RDNA 4, M5, Arc) | réseau M en matrices | jusqu'à 150 % | + profondeur de champ, bloom de grande qualité |
| **D, sans plafond** | station de professionnel, plusieurs GPU | réseau L ; suréchantillonnage natif possible | 200 % | tout, y compris bloom physique et éclats |

La limite entre paliers est une **règle sur les capacités lues au démarrage**, jamais un nom de machine.

## 7. Ce que nos documents prévoient, l'écart, la recommandation

| Point | Spec ou brief | Écart | Recommandation |
|-------|---------------|-------|----------------|
| Rejet d'historique | analyse de teinte d'Unreal, réseau de convolutions de rejet | risque de brevet si on prend moyenne ± écart-type ; spec ne l'a pas lu | boîte min/max + profondeur/vitesse + réseau ; relecture par un conseil |
| Agrandisseur à réseau | « upscaler maison » sans réseau | aucune architecture, aucun entraînement, aucune licence de données | §4.3, recommandations 1, 5, 6 |
| Vitesse | écrite pour les objets mobiles, le reste déduit (TSR-F5) | vitesse hybride défectueuse | **universelle** (Q-3) : un tampon complet à chaque image |
| Masques | Q-1, Q-2, EX-3 | pas de masque produit | produire réactivité, translucidité, animation de pixel pour tous les agrandisseurs |
| Scène immobile | TSR-F2, Q-6 | coût constant | « converger puis geler » : au bout de N images identiques, plus de jitter ni de passes (D16) |
| Résolution dynamique | TSR-F3, EX-9, EX-10, INV-12 | retard d'une image ; règle des huit images | tailles d'entrée **dynamiques** (MetalFX le fait en Metal 4 [S15]) ; mesure GPU par horodatages |
| Fournisseurs | Q-10, EX-17 | contrats différents ; conflits par assertion (TSR-F10) | contrat unique à nous + adaptateurs (reco. 4) |
| Génération d'images | Q-7, TSR-F11 | aucun point d'accroche | point d'accroche **après le tonage**, interface séparée de l'agrandisseur (reco. 7) |
| Chaîne finale | P3c `image-finale.md` | pas de coût publié, pas de profondeur de champ, flou, grain | §4.6 à 4.11 |
| Cible de 120 i/s | C-10 | pas de budget par poste | §4.12 |
| Permutations | EX-15, TSR-F4 | taille d'onde × précision × alpha × qualité | **une seule** variante de shader par famille GPU, choisie au démarrage ; spécialisation par constantes |
| États d'échantillonneur | TSR-F9 | un état par fraction fine | quantifier le biais de mip en 16 pas, états créés à l'avance |

## 8. Les dix recommandations

**R1. Deux étages d'agrandissement à nous, sur tous les matériels** (P3 puis P3c). Étage 1 analytique
partout ; étage 2 réseau de poids (S, M, L) quantifié INT8, mêmes poids sur tous les chemins. Les
fabricants sont des options (DEC-146). *Pourquoi* : seule façon d'être « le meilleur partout » sans
dépendre d'un matériel (DEC-148). *Mesure* : bancs B1 à B3.

**R2. Aucun rejet d'historique par moyenne ± écart-type, aucun tampon de vecteurs bas-rés recalés**
(P3). Règle de conception issue de US 10,116,916 et US 12,657,655, avec relecture par un conseil
avant la sortie. *Pourquoi* : éviter un brevet actif jusqu'en 2037 et au-delà (§3). *Mesure* : B4
(la perte de qualité de la boîte min/max contre le réseau).

**R3. Vitesse universelle et masques de première classe** (P3, `renderer.md`, `upscaling.md`).
Vecteurs écrits pour tous les pixels avec delta de profondeur ; masques de réactivité, de
translucidité, d'animation de pixel exposés à tous les agrandisseurs, ignorables par ceux qui ne
les lisent pas. Résout TSR-F1, F5, Q-1 à Q-3. *Mesure* : bande passante en plus, mesurée.

**R4. Un seul contrat d'agrandisseur** (P3, `upscaling.md`) : entrées communes (couleur linéaire
pré-exposée, profondeur, vitesse, jitter, exposition, masques, coupure, tailles dynamiques),
identité de l'historique, bornes de fraction publiées, règle explicite de conflit (EX-6, EX-17,
INV-7), adaptateurs en modules pour DLSS, FSR, XeSS, MetalFX. *Pourquoi* : chaque fabricant a ses
propres conventions (profondeur inversée, sens du vecteur, plage du jitter) [S9, S13, S15].

**R5. Le réseau se compile en trois variantes de multiplication, choisies par capacité lue** (P2 pour
les capacités, P3 pour le réseau) : produit scalaire empaqueté, matrices coopératives
(Vulkan, D3D12, Metal). Validées à chaque contrôle sans le matériel (DEC-142 (3)). *Pourquoi* : c'est
le chemin de XeSS et de FSR pour « tout matériel » [S13] et celui des mobiles ARM par émulation [S26].

**R6. Entraînement et données à nous** (P3c, lot « réseau »). Données capturées de nos scènes (jitter
de Halton, biais de mip, cible 8×) ; pertes L1 puis perceptuelle ; entraînement conscient de la
quantification ; mesures de qualité par FLIP (BSD-3) [S44] et ColorVideoVDP (MIT) [S45] en plus de
PSNR et LPIPS. *Pourquoi* : la littérature donne la recette [S19, S21]. *Pari* : la qualité sur nos
scènes.

**R7. Génération d'images : module optionnel, compté à part, point d'accroche après le tonage**
(P2/P3, présentation). Interface : couleur, couleur précédente, profondeur, vitesse, interface
séparée, pas de temps ; trois voies d'interface prévues [S15, S30]. D'abord les produits de
fabricants en options ; la nôtre après les bancs et la relecture des brevets (§3.4). Les images
**rendues** et **affichées** sont comptées séparément (R8 de l'étude d'affichage).

**R8. Chaîne finale, ordre et coûts** (P3c, `image-finale.md`) : exposition par histogramme sur copies
réduites ; bloom pyramidal sans seuil avec pondération anti-points-brillants [S37] ; tonage et
étalonnage par table 3D portable avec une base neutre à nous et deux ou trois courbes ; bruit de
lissage après l'agrandisseur ; aucun effet de style (grain, éclats) dans l'historique. Chaque effet
est un module (DEC-101), coût nul éteint, avec son coût publié par palier.

**R9. Résolution dynamique à l'entrée dynamique, avec horodatages** (P3) : tailles d'entrée variables sans
réallouer, bornes publiées, hystérésis, **garde-fou 120** : si le coût dépasse le budget deux images
de suite, la résolution baisse sans remise à zéro de l'historique. Remplace la règle des huit images
(TSR-F3, INV-12) par une règle mesurée.

**R10. Scène immobile à coût quasi nul** (P3, D16, Q-6) : accumuler jusqu'à convergence puis geler
l'historique (jitter figé, passes sautées) ; réveil dès qu'un pixel bouge, qu'une lumière change, ou
que l'exposition dérive. *Pourquoi* : TSR-F2 est le défaut le plus coûteux à l'immobilité, et un moteur « qui
ne recalcule rien quand rien ne change » (règle de code) ne doit pas faire exception ici.

## 9. Changements proposés, spec par spec et chantier par chantier

| Document | Changement (une ligne chacun) |
|----------|-------------------------------|
| `docs/specs/upscaling-temporel.md` | y ajouter, en observation d'Unreal, le seuil de nombre d'échantillons de jitter selon la fraction ; ne rien changer d'autre (lecture) ; les questions Q-1 à Q-12 sont reprises par `upscaling.md` |
| `docs/design/upscaling.md` (P3) | écrire R1 à R5, R9, R10 ; table « capacité, chemin, repli » du §6.1 ; règle R2 ; tailles dynamiques ; un état d'échantillonneur par pas de 16 ; une variante de shader par famille ; adaptateurs de fabricants en modules |
| `docs/design/renderer.md` (P3) | vitesse universelle, masques, tampon de données de débruitage, indicateur de pré-exposition |
| `docs/design/eclairage.md` (P3) | réserve de la place de l'agrandisseur après le rendu, avant le bloom ; vitesse et exposition fournies |
| `docs/design/niveaux-de-rendu.md` (P3) | paliers A à D du §6.2 ; une valeur de chaque réglage par palier |
| `docs/design/image-finale.md` (P3c) | R6 (lot réseau), R8 ; budget de 8,33 ms du §4.12 ; modules profondeur de champ, flou, grain, éclats ; tonage par table 3D |
| `docs/design/presentation-et-latence.md` (P2) | point d'accroche de génération d'images après le tonage ; compteurs « rendues » et « affichées » |
| `docs/regles/03-techniques-de-pointe.md` | y inscrire R1 à R10 à la verrouillage de l'étude |
| `docs/plan/P3-renderer.md`, `P3c-image-complete.md` | inscrire cette étude comme entrée obligatoire ; P3c : ajouter profondeur de champ, flou, grain, lentille, réseau |
| `docs/plan/risques.md` | ajouter le risque « brevets d'agrandissement et de génération d'images » (§3) |
| `docs/design/commandes.md`, `reglages.md` | commandes : choisir l'agrandisseur, la qualité, lire l'état de l'historique, forcer une coupure ; réglages : paliers, bornes, vitesses d'adaptation |

## 10. Bancs de préparation proposés

Tous sur la machine de mesure du moment (M2 Max) ; ce qui ne s'y exécute pas est « conçu sans être
mesuré » (DEC-148).

| Banc | Mesure | Compare |
|------|--------|---------|
| **B1 qualité d'agrandissement** | FLIP, ColorVideoVDP, PSNR, LPIPS, et mesure de **stabilité** entre images contre une référence 8× | étage 1 ; réseau S, M, L ; MetalFX temporel (option) ; résolution native avec notre anti-crénelage |
| **B2 coût d'agrandissement** | ms par passe à 1080p, 1440p, 4K de sortie, 2× et 3× | idem ; chaque variante de multiplication disponible (Metal) |
| **B3 produit scalaire contre matrices** | ms et énergie du même réseau en produit scalaire INT8 et en primitives Metal | où le gain de la matrice justifie le palier C (à confirmer sur d'autres matériels) |
| **B4 rejet** | qualité et fantômes : boîte min/max, tests de profondeur et de vitesse, jugement du réseau | pas de variante moyenne ± écart-type (brevet) |
| **B5 scène immobile** | ms et énergie : historique figé contre accumulation continue (D16) | seuils de convergence |
| **B6 chaîne finale** | ms par effet à 1440p et 4K : exposition, bloom pyramidal, flou par tuiles, profondeur de champ, grain, tonage par table | budget de 0,8 ms |
| **B7 place de la profondeur de champ** | avant ou après l'agrandisseur : ms et qualité | tranche la contradiction du §4.7 |
| **B8 bloom et points brillants** | stabilité d'une image à l'autre avec et sans la pondération 1/(1+luma) | [S37] |
| **B9 histogramme et pré-exposition** | stabilité et coût de l'exposition par histogramme contre moyenne géométrique ; sauts avec pré-exposition erronée | MetalFX outil de contrôle |
| **B10 génération d'images** | coût et artefacts : MetalFX interpolation avec nos vecteurs ; trois voies d'interface | pas de génération maison avant relecture des brevets |
| **B11 résolution dynamique** | oscillation et dépassements avec horodatages GPU ; garde-fou 120 | règle des huit images |
| **B12 entraînement** | temps et mémoire pour entraîner un réseau S sur une scène de test, sur une carte accessible | décide du matériel d'entraînement (question 4) |

## 11. Questions pour le mainteneur (recommandation en premier)

**Q1. Ordre de construction de l'agrandisseur.** *Recommandation* : **P3 livre l'étage 1 analytique et
le contrat ; le réseau arrive dans P3c comme lot du design `image-finale.md`, après les bancs B1 à B3.**
Autres options : (b) réseau dès P3 ; (c) jamais de réseau à nous, seulement les produits de fabricants.

**Q2. Brevets d'agrandissement et de génération d'images.** *Recommandation* : **suivre les deux règles
de conception du §3.5 ; faire relire US 10,116,916, US 12,039,694, US 12,657,655 et la famille de
génération d'images par un conseil en propriété industrielle avant la sortie commerciale.** Autre
option : ne rien faire de plus et accepter le risque.

**Q3. Produits des fabricants.** *Recommandation* : **modules optionnels, éteints par défaut, choisis à
la mesure (DEC-130, DEC-146), diffusés avec leur licence ; DLSS d'abord (la plus grande base),
puis FSR, MetalFX, XeSS.** Autre option : seulement MetalFX et FSR (les deux plus ouverts à
l'intégration).

**Q4. Matériel d'entraînement.** *Recommandation* : **louer du temps de GPU NVIDIA pour entraîner (l'outil
ouvert d'Arm exige une carte CUDA) ; l'ordinateur du mainteneur ne sert qu'aux bancs.** Autres options :
acheter une carte ; entraîner sur l'ordinateur actuel (non vérifié que ce soit assez rapide).

**Q5. Courbe de tonage par défaut.** *Recommandation* : **une base neutre à nous, par table 3D, plus
deux courbes prêtes (dont une adaptée à la crête de l'écran) ; le projet peut charger la sienne.**
Autres options : une seule courbe imposée ; ACES 2.0 par défaut.

**Q6. Effets de caméra par défaut.** *Recommandation* : **flou de mouvement, profondeur de champ, grain et
éclats : modules éteints par défaut, allumables par projet ; seuls exposition, bloom et tonage sont
actifs d'office.** Autre option : flou de mouvement actif par défaut.

**Q7. Génération d'images.** *Recommandation* : **module optionnel, compté à part ; nous n'écrivons pas la
nôtre avant les bancs et la relecture des brevets ; en attendant, MetalFX et ceux de fabricants.**
Autre option : écrire la nôtre en P3c.

## 12. Ce qui n'est pas vérifié

- **Quota de recherche épuisé** : une vingtaine de requêtes ont pu être faites ; le reste vient de
  lectures directes. Les points suivants reposent sur **peu de sources ou de la connaissance
  générale** : flou de mouvement (page de McGuire illisible), profondeur de champ récente, grain,
  éclats d'objectif, bruit de lissage (« Banding in Games » illisible), bloom physique, tonage
  perceptuel pour HDR.
- **DLSS 5** : des pages d'aperçu à faible fiabilité le mentionnent ; je n'ai rien lu de sûr.
- **Brevets** : les revendications de US 10,116,916, US 12,039,694 et US 12,657,655 ont été lues ; la
  demande mère 16/565,088, US 12,574,521, la famille de génération d'images, US 11,783,455 et les
  demandes de Sony et d'Intel : **non lues**. Validité, licences et durées : **non vérifiées**. Pas un avis juridique.
- **PSSR 2** : les diapositives (PDF) sont illisibles ; tout vient de résumés de presse.
- **Coûts** : aucun coût de MetalFX, XeSS, PSSR sur une machine nommée ; aucun coût de nos réseaux ; aucun
  coût sur Apple Silicon pour quoi que ce soit ici. Les 4 à 5 ms pour DLSS 4.5 sont une conversion de
  taux d'images (inférence).
- **Matériel** : l'absence d'accélérateurs neuronaux sur le M2 Max (déduite des pages, non lue
  explicitement) ; la prise en charge de matrices coopératives par wgpu et Slang (page du journal des
  modifications illisible) ; WebGPU : rien lu.
- **Licences** : NRD, DLSS SDK, Khronos PBR Neutral, AgX, FidelityFX (hors exemples), PyTorch : non lues
  sur les pages consultées.
- **Documentation d'Apple** : les pages du cadre MetalFX sont rendues par script et illisibles ; ce que
  je cite vient des textes des sessions de la WWDC 2022 et 2025 et de la page des nouveautés de Metal.
- **Aucune mesure de notre moteur** n'est donnée.

## 13. Sources

- **S1** Brevet US 10,116,916 B2 (NVIDIA, 30 oct. 2018), texte officiel (dépôt du 7 mars 2017). https://patentimages.storage.googleapis.com/68/ca/5c/d6b0a42ef0bee7/US10116916.pdf
- **S2** Brevet US 12,039,694 B2 (NVIDIA, 16 juil. 2024). https://image-ppubs.uspto.gov/dirsearch-public/print/downloadPdf/12039694
- **S3** Brevet US 12,657,655 B2 (NVIDIA, 16 juin 2026). https://image-ppubs.uspto.gov/dirsearch-public/print/downloadPdf/12657655
- **S4** Yang, Liu, Salvi, « A Survey of Temporal Antialiasing Techniques », CGF, juil. 2020. https://research.nvidia.com/labs/rtr/publication/yang2020survey/ ; DOI https://doi.org/10.1111/cgf.14018
- **S5** Documentation Unreal Engine, Temporal Super Resolution (comparaison). https://dev.epicgames.com/documentation/en-us/unreal-engine/temporal-super-resolution-in-unreal-engine
- **S6** AMD, FidelityFX FSR 2 (dépôt, tableau de coûts DX12). https://github.com/GPUOpen-Effects/FidelityFX-FSR2
- **S7** Arm, Accuracy Super Resolution. https://github.com/arm/accuracy-super-resolution-generic-library
- **S8** Qualcomm, Snapdragon Game Super Resolution. https://github.com/SnapdragonGameStudios/snapdragon-gsr
- **S9** Apple, WWDC 2022, session 10103 (MetalFX). https://developer.apple.com/videos/play/wwdc2022/10103/
- **S10** NVIDIA, DLSS 4.5 (6 janv. 2026). https://www.nvidia.com/en-us/geforce/news/dlss-4-5-dynamic-multi-frame-gen-6x-2nd-gen-transformer-super-res/
- **S11** Notebookcheck, analyse de DLSS 4.5. https://www.notebookcheck.net/DLSS-4-5-image-quality-and-performance-analysis-2nd-gen-Transformer-brings-improved-visual-fidelity-with-hidden-performance-penalty.1194908.0.html (lue par résumé de recherche)
- **S12** TechSpot, DLSS 4.5 contre 4.0. https://www.techspot.com/article/3080-nvidia-dlss-45-vs-40/ (lue par résumé de recherche)
- **S13** AMD GPUOpen, FSR Upscaling (ex-FSR 4). https://gpuopen.com/fidelityfx-super-resolution-4/ ; SDK 2.3 https://gpuopen.com/learn/amd-fsr-sdk-2-3-blog/ ; dépôt https://github.com/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK
- **S14** Tom's Hardware, FSR 4 sur BC-250. https://www.tomshardware.com/pc-components/modders-halve-fsr-4-render-times-on-amds-ps5-derived-bc-250-mining-apu-portable-fidelityfx-dll-cuts-1440p-upscaling-time-from-11-51-ms-to-5-92-ms (résumé de recherche)
- **S15** Apple, WWDC 2025, session 211 « Go further with Metal 4 games ». https://developer.apple.com/videos/play/wwdc2025/211/
- **S16** Bevy 0.17 (30 sept. 2025). https://bevy.org/news/bevy-0-17/
- **S17** Crate `dlss_wgpu` 6.0.0. https://docs.rs/dlss_wgpu/latest/dlss_wgpu/
- **S18** Xiao et al., Neural Supersampling for Real-time Rendering, SIGGRAPH 2020. https://research.facebook.com/publications/neural-supersampling-for-real-time-rendering/
- **S19** Mercier et al., Efficient neural supersampling on a novel gaming dataset, ICCV 2023. https://arxiv.org/abs/2308.01483 (texte via https://ar5iv.labs.arxiv.org/html/2308.01483)
- **S20** idem (résumé de la page arXiv).
- **S21** Advances in Real-Time Rendering, SIGGRAPH 2026 (programme). https://advances.realtimerendering.com/s2026/index.html ; diapositives de Daniel Craig (illisibles) https://advances.realtimerendering.com/s2026/content/siggraph2026_advances_dcraig_v1_0_publish.pdf
- **S22** GameGPU, PSSR 2.0. https://en.gamegpu.com/news/igry/sony-predstavila-detalnyj-razbor-vnutrennego-ustrojstva-apskejlera-pssr-2-0 ; Tweaktown (résumé de recherche).
- **S23** Arm, Neural Super Sampling (fiche du modèle). https://huggingface.co/Arm/neural-super-sampling
- **S24** Arm, Neural Graphics Model Gym (Apache-2.0). https://github.com/arm/neural-graphics-model-gym
- **S25** Arm, Neural Frame Rate Upscaling (fiche). https://huggingface.co/Arm/neural-frame-rate-upscaling
- **S26** Arm, couche d'émulation des extensions ML de Vulkan. https://github.com/arm/ai-ml-emulation-layer-for-vulkan
- **S27** Microsoft DirectX, Cooperative Vector (2 juin 2025). https://devblogs.microsoft.com/directx/cooperative-vector/
- **S28** Khronos, VK_KHR_cooperative_matrix. https://docs.vulkan.org/refpages/latest/refpages/source/VK_KHR_cooperative_matrix.html
- **S29** Apple, nouveautés de Metal (WWDC 2026). https://developer.apple.com/metal/whats-new/
- **S30** AMD GPUOpen, FSR 3. https://gpuopen.com/fidelityfx-super-resolution-3/
- **S31** NVIDIA, DLSS 4 (janv. 2025). https://www.nvidia.com/en-us/geforce/news/dlss4-multi-frame-generation-ai-innovations/
- **S32** Ha, Ahn, Yoon, Motion Vector-Based Frame Generation for Real-Time Rendering, Pacific Graphics 2025. https://sgvr.kaist.ac.kr/?p=4476
- **S33** NVIDIA, NRD v4.18.0. https://github.com/NVIDIA-RTX/NRD
- **S34** Schied et al., SVGF, HPG 2017. https://research.nvidia.com/publication/2017-07_spatiotemporal-variance-guided-filtering-real-time-reconstruction-path-traced
- **S35** Intel, Open Image Denoise 2.5.1 (Apache-2.0). https://github.com/RenderKit/oidn
- **S36** AMD, SDK 2.4.0 « Redstone » (liste des composants). https://github.com/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK
- **S37** Jimenez, Next Generation Post Processing in Call of Duty: Advanced Warfare, SIGGRAPH 2014. https://www.iryoku.com/next-generation-post-processing-in-call-of-duty-advanced-warfare
- **S38** GPU Gems 3, chapitre 28 (2007, dépassé). https://developer.nvidia.com/gpugems/gpugems3/part-iv-image-effects/chapter-28-practical-post-process-depth-field
- **S39** Opsenica, exposition par histogramme. https://bruop.github.io/exposure/
- **S40** Khronos PBR Neutral. https://github.com/KhronosGroup/ToneMapping/tree/main/PBR_Neutral
- **S41** Tony McMapface. https://github.com/h3r2tic/tony-mc-mapface
- **S42** AgX. https://github.com/sobotka/AgX
- **S43** ACES Central, documentation ACES 2 (CC BY 4.0). https://docs.acescentral.com/
- **S44** NVIDIA, FLIP (BSD-3, v1.7). https://github.com/NVlabs/flip
- **S45** ColorVideoVDP (MIT ; SIGGRAPH 2024 ; v0.5.7 du 2 août 2026). https://github.com/gfxdisp/ColorVideoVDP
- **S46** Intel, XeSS 3 et licence du SDK. https://github.com/intel/xess ; https://github.com/intel/xess/blob/main/LICENSE.txt
- **S47** NVIDIA, Streamline v2.14.16. https://github.com/NVIDIA-RTX/Streamline
