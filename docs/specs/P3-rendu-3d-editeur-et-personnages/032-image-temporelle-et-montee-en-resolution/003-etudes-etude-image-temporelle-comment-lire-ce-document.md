# Étude de l'image temporelle : anti-crénelage, agrandissement, génération d'images, effets de fin d'image (état de l'art au 18 novembre 2026) — partie 1/3
Index : [etude-image-temporelle.md](002-etudes-etude-image-temporelle.md)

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
- DEC-069 : plus d'images par seconde que l'app de référence, pour une image plus belle. C-10 : cible de 120
  images par seconde ; C-11 : qualité d'image mesurée contre une référence.
- Étude d'affichage : la génération d'images est une option, comptée à part, jamais le moyen de
  tenir 120 (R8 de `etude-affichage-latence.md`).

**But posé par le mainteneur** : « les plus beaux jeux du monde », réalisme extrême, **120 images
par seconde**. À 120 images par seconde, une image dure 1000 / 120 ≈ **8,33 ms** (arithmétique).
Tout ce qui suit se juge dans cette durée : le moteur entier, ombres, lumière et chaîne finale
comprises.

**La question que l'étude tranche.** Comment obtenir une image réaliste et stable à 120 images par
seconde en rendant moins de pixels que l'écran n'en montre, **sans dépendre d'un fabricant, d'un
brevet ou d'un matériel** ; et que faut-il changer dans la spec et les briefs P3 et P3.

## 2. Ce que nos documents prévoient aujourd'hui

**La spec `upscaling-temporel.md`** (lecture de l'app de référence, brouillon) décrit un agrandisseur temporel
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
Il laisse la chaîne finale (au-delà de l'agrandissement) à P3.

**Le brief P3** (`P3-image-complete.md`) range dans `docs/specs/P3-rendu-3d-editeur-et-personnages/024-ombres-ciel-et-image/015-image-finale-exposition-tonalite-et-sortie.md` : transparence, exposition,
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

