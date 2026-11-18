# Étude de recherche : les ombres, de la carte virtuelle au rayon

Date de l'étude : 2026-11-18. Agent : recherche (DEC-140, vague 2 de DEC-150).
Spec couverte : `docs/specs/ombres-virtuelles.md`. Chantiers : P3, P3c, P10.
Lues avant : `docs/references/etude-rendu.md` (§2.1.14, nuages, brouillard),
`docs/references/etude-brevets-lumiere.md`, les briefs P3, P3c et P10, et la fiche
`docs/references/trillion3d-lumiere-et-reflets.md` (notions du moteur web).

Chaque affirmation porte une marque : **source** (page, présentation ou papier nommé),
**inférence** (mon raisonnement pour notre moteur) ou **non vérifié** (résumé, mémoire ou
page inaccessible). Aucun chiffre n'est une mesure de notre moteur. Les chiffres de
Trillion3D (le moteur web du mainteneur) sont donnés comme tels : ce sont des notions, pas
des plafonds, et ce moteur tient ses cartes virtuelles d'Unreal (DEC-071, DEC-060).

Un mot d'avance sur ce que cette étude ne contient pas : **aucun coût en millisecondes
publié pour les cartes d'ombre virtuelles elles-mêmes n'a été trouvé** (voir la
section 2.1). Ce n'est pas un oubli : la documentation d'Epic n'en donne pas, et le blog
qui en parlerait m'a refusé l'accès. C'est donc un banc à écrire.

---

## 1. Ce que le mainteneur a décidé, et la question tranchée

- **But** : « les plus beaux jeux du monde », réalisme extrême, **120 images par seconde**
  (C-10 : cible le double d'Unreal ; C-11 : image plus proche de la référence). 120 images par
  seconde laissent 8,33 ms par image, pour tout. **inférence** (arithmétique).
- **DEC-148, règle d'or** : la machine du moment (M2 Max) n'est pas une référence. Toutes les
  plateformes à égalité, tous les matériels ; rien n'est supposé, tout se lit au démarrage.
- **DEC-142** : aucune fonction absente ; un chemin qui manque de matériel est écrit, puis
  bloqué et visible ; table « capacité, chemin, repli ».
- **DEC-141** : la machine est un plancher, jamais un plafond ; un niveau sans plafond
  existe pour les machines de pointe.
- **DEC-149** : la famille ReSTIR est écartée (brevets) ; aucun réservoir de choix de lumière
  d'une image à l'autre. Cela touche les ombres des très nombreuses lumières (§2.10).
- **DEC-146 (4)** : le débruiteur du système (MetalFX) est une option, jamais le seul chemin.
- **Briefs** : P3c écrit les ombres classiques (`ombres.md` : directionnelle, projecteurs,
  points, découpage en distance, cache, filtrage, contact, « raccord prévu » avec P10).
  P10 écrit les cartes virtuelles (`ombres-virtuelles.md`, T-RND-7 : « ombres virtuelles avec
  mise en cache des pages inchangées »). P3 n'a aucune ombre.

**La question que l'étude tranche** : quelle combinaison d'ombres donne l'image la plus
proche de la vérité, sur tout matériel, en gardant les ombres dans une fraction de
8,33 ms, et à coût quasi nul quand rien ne bouge ?

**Réponse courte** : pas une seule technique. Une **échelle de techniques choisie lumière
par lumière et pixel par pixel**, derrière une seule question posée par tous les
systèmes (« cette position est-elle éclairée par cette lumière ? ») :
cartes paginées pour le soleil et quelques lumières « héros » ; atlas à cache pour la
foule de lumières locales ; rayons là où le matériel les accélère ; ombres de contact à
l'écran pour le détail fin ; un gel complet quand rien ne change. Le détail et la
justification sont aux sections 3 à 5.

---

## 2. L'état de l'art, technique par technique

### 2.1 Cartes d'ombre virtuelles, paginées, avec cache

**Ce que c'est, en mots simples.** Une carte d'ombre est une photo de la scène vue depuis la
lumière (on garde seulement la distance). Une carte « virtuelle » est une photo gigantesque
que l'on ne développe jamais en entier : on la découpe en tuiles (« pages ») et on ne
développe que celles dont un pixel de l'écran a besoin. Une table dit où chaque page vit
dans une réserve de mémoire (« le pool »). Une page déjà développée et que rien n'a changé
est gardée : c'est le « cache ».

**Qui le fait le mieux.**
- *Unreal 5* : pages de 128 × 128, carte virtuelle de 16 384 × 16 384 par lumière ; soleil :
  niveaux emboîtés (clipmap) 6 à 22, « de 64 cm à 40 km » environ ; projecteur : une carte à
  mips ; point : six cartes. Sans Nanite, les cartes virtuelles sont « probablement un mauvais
  choix » ; avec beaucoup de petites lumières locales, c'est « un travail en cours » ; WPO et
  squelettes invalident leurs pages à chaque image ; déplacer une lumière invalide toutes ses
  pages ; exigence : SM 6.6 (atomiques 64 bits), `VK_KHR_shader_atomic_int64` ou Apple M2+.
  **source** (documentation Epic, consultée le 2026-11-18).
- *Fortnite chapitre 4* (blog d'Epic) : le soleil qui bouge provoque de gros changements de
  table ; une page ne se reconstruit que si toutes ses pages sources étaient présentes.
  **non vérifié** (le blog m'a répondu 403 ; résumé de moteur de recherche).
- *Forum Epic* : le chargement en flux des maillages n'invalide pas les pages par défaut.
  **non vérifié** (résumé). Pour nous : un changement de niveau de détail doit invalider.
- *Olsson et al., I3D 2014* : cartes en cube virtuelles, centaines de lumières ; Sponza, 65
  lumières à ombre, 16 ms en 1080p sur GeForce Titan (2013). **source** (diapositives Chalmers).

**Ce qui coûte.** La lecture de la spec (VSM-F1 à F12) montre que la gestion des pages
(effacement des tables, allocation, marquage depuis la profondeur) se refait chaque image et
dépend du nombre de cartes, pas de l'occupation. **source** (spec, non mesuré). Epic l'avoue à
sa manière dans MegaLights : cacher les cartes « ne change pas beaucoup le passage à
l'échelle » ; les robots volants de la démo créent « des centaines de lumières mobiles qui
cassent tout schéma de cache » ; les cartes virtuelles **remplissent les 4 Go maximum** du
cache de pages sans loger toutes les lumières ; elles ne servent finalement qu'à la lumière
directionnelle. **source** (Narkowicz et Costa, SIGGRAPH 2025).

**Coût publié.** Aucun en ms pour les cartes virtuelles, ni dans la documentation Epic ni dans
MegaLights. Le moteur web du mainteneur a des mesures (projection 1,2 à 1,5 ms ; culling de
rendu 0,31 à 3,61 ms ; débruitage 2,0 ms par itération, qualité max) : **source**
(`trillion3d-lumiere-et-reflets.md`) ; il copie l'architecture d'Unreal : un ordre de grandeur
de la famille, pas ce que nous ferons.

**Ce que prévoit la spec.** Elle décrit Unreal. Ses exigences EX-1 à EX-13 sont justes (coût
quasi nul à l'arrêt, coût proportionnel aux pages occupées, rien d'alloué sur le chemin chaud,
rendu piloté par le GPU, priorité au débordement, invalidation vérifiable). EX-13 (« défauts
choisis pour macOS/Metal ») est à corriger (DEC-148) en « choisis par palier lu au
démarrage ». Q-11 (sans atomiques 64 bits ?) est le point le plus lourd.

**Écart et recommandation.**

1. **Les atomiques 64 bits ne sont pas nécessaires pour une ombre.** Table Metal du
   2026-10-23 : atomiques 64 bits complets dès Apple9 (M3, A17 Pro) ; Apple8 (M2) : seulement
   min et max sur `ulong`, **et seulement sur macOS** ; atomiques sur textures 32 bits dès
   Apple6. **source** (Apple). Epic les exige parce que son rastériseur écrit, par atomique 64 bits,
   la profondeur (poids fort) et l'identité du triangle (poids faible). **source** (spec
   `geometrie-virtualisee.md`, étape 7). Une page d'ombre n'écrit que de la **profondeur** : un `min`
   atomique 32 bits suffit. **inférence**, à prouver par B-om-2. Si c'est exact, le plan B « deux
   écritures 32 bits » de DEC-146 est inutile ici et Q-11 se tranche : les pages tournent
   partout où existe un `min` 32 bits sur image ou tampon.
2. **Trois chemins de rendu de page, tous écrits** (DEC-142) : (a) rastériseur logiciel en
   calcul, `min` 32 bits dans le pool ; (b) rastérisation matérielle vers des vues multiples
   (une par page demandée ; Metal : amplification de sommets dès Apple6 ; `MULTIVIEW` dans
   wgpu 30 sur Vulkan, Metal, D3D12) ; (c) pages réelles d'une texture éparse. **source**
   (Apple ; wgpu 30.0.2).
3. **Texture éparse : option, pas base.** Apple : éparses couleur dès Apple6, profondeur dès
   Apple8, « par placement » avec Metal 4 dès Apple8 ; D3D12 : tuiles de 64 Kio (tiers 1 à 3).
   **source** (Apple ; Microsoft Learn). Vulkan : **non vérifié**. Une page 128 × 128 en 32 bits
   fait 64 Kio, une tuile (**inférence**). Gain : filtrage matériel sans table dans le shader.
   Prix : chaque changement de mappage est une opération de file, de coût inconnu
   (**inférence**). wgpu 30.0.2 n'expose, dans la partie lue, aucune ressource éparse : **non
   vérifié** (page tronquée) ; ce chemin demanderait du code de frontière. B-om-3 départage.
4. **Gestion proportionnelle à l'occupation** (EX-1, EX-2) : table de pages à deux niveaux
   (répertoire grossier, blocs de feuilles alloués à la demande) au lieu de 300 Kio denses par
   carte ; pages « sales » tenues par compteurs de génération (par lumière, page, objet), pas
   par balayage ; et un **compteur global de version des ombres** qui n'avance que si une
   lumière, un projeteur, la caméra ou un réglage change : sinon **aucune passe n'est
   enregistrée** et le masque précédent est relu. **inférence** (réponse à VSM-F1). Le moteur
   web tient déjà l'image entière (« held »). **source** (`trillion3d-lumiere-et-reflets.md`).
5. **Marquage temporel** (Q-4) : ne remarquer que les tuiles d'écran dont profondeur ou matière
   a changé, ou découvertes. **inférence**.
6. **Priorité au débordement** (EX-5) : pages grossières d'abord, puis par taille à l'écran ;
   le biais global asynchrone de la spec (CL-2) est remplacé par un budget **connu du CPU avant
   l'image** (pool fixe, demande bornée par pixels / taille de page). **inférence**.
7. **Soleil qui bouge** : toute nouvelle direction invalide tout (spec CL-6 ; doc Epic). Pour
   120 images par seconde : direction **quantifiée** (pas angulaire réglable) et pages
   rafraîchies **en roulement**, comme Ubisoft rafraîchit sa seconde carte (1 024², 128 m,
   4 × 4 tuiles, sur 16 images). **source** (AC Shadows) ; transfert aux clipmaps : **inférence**.
8. **Qui obtient des pages** : le soleil et un nombre **borné, réglable** de lumières « héros »
   (importance : énergie, taille à l'écran, déclaration de l'artiste) ; les autres : §2.3 et
   §2.10. Même raison que MegaLights : le coût fixe par lumière s'accumule. **source**.

**Brevets.** Aucun texte trouvé sur des brevets couvrant les cartes virtuelles à pages et à
cache (principe publié depuis 2001 et 2007). **non vérifié**. Voir §10.

### 2.2 Cascades, SDSM, cascades stables

**Ce que c'est.** On découpe la profondeur de la caméra en tranches ; chaque tranche a sa
carte d'ombre (« cascade ») : beaucoup de détail près, peu loin.

**Qui le fait le mieux, avec sa date.**
- *Parallel-split shadow maps* (GPU Gems 3, 2007) : découpe par mélange logarithmique et
  uniforme, poids 0,5 par défaut ; 31 images/s pour 3 cascades de 1 024² sur GeForce 7800 GTX.
  **source** (NVIDIA, chapitre 10). **Dépassé** pour le matériel, vivant pour le principe.
- *Sample Distribution Shadow Maps* (Lauritzen, Salvi, Lefohn, I3D 2011) : on mesure la
  profondeur réellement vue et on place les cascades là ; qualité supérieure aux découpes
  fixes ; réduction GPU d'environ 1 ms en 1080p sur les cartes de 2010 (notes de cours).
  **source** (Intel) pour la technique ; le chiffre vient d'un résumé, **non vérifié** ; le
  code d'exemple n'indique **aucune licence**.
- *Billet de MJP* : cascade stable par sphère englobante et calage sur les texels (plus de
  scintillement, un peu moins de résolution) ; ajustement par la profondeur vue avec lecture
  CPU = attente ou une image de retard ; PCF de 2 × 2 à 7 × 7 : environ 0,4 ms en 1080p sur AMD
  7950 ; EVSM4 : environ 11,5 ms de plus que le PCF 7 × 7 en 2048². **source** (page lue ; date
  **non vérifiée**, matériel ancien : ordres de grandeur seulement).
- *Arm, SIGGRAPH 2016* : profondeur de l'image précédente reprojetée avec marge pour éviter
  l'attente GPU. **non vérifié** (résumé).
- *Ubisoft, AC Shadows (2025)* : cascades pour le soleil et seconde carte basse résolution
  contenant tous les casseurs, car les cascades éliminent des objets cachés à l'écran ; hors
  des deux, « en ombre ». **source** (SIGGRAPH 2025).

**Nos briefs.** P3c : « découpage en distance, cache de ce qui n'a pas changé ». Rien sur
l'ajustement par la profondeur vue, ni sur la stabilité.

**Recommandation (inférence).** Cascades de P3c : bornes de profondeur par réduction GPU
**sans lecture CPU** (profondeur précédente reprojetée, marge réglable) ; calage sur les
texels ; mélange réglable entre cascades ; **cache statique par cascade** (une cascade qui
bouge de moins d'un texel ne redessine que le dynamique) ; nombre de cascades dérivé de la
profondeur vue. Ces cascades sont le chemin des paliers sans pages **et** le « raccord » avec
P10 (§5). Les ombres moments (MSM : quatre moments, 64 bits par texel, un seul échantillon)
restent un candidat de banc pour les cascades lointaines. **source** (page I3D 2015 ; ni ms ni
licence). Variance et EVSM sont écartées : fuite de lumière et coût.

### 2.3 Cartes pour beaucoup de lumières locales : l'atlas à cache

**Ce que c'est.** Plutôt que des pages virtuelles, une grande texture (« atlas ») où chaque
lumière a une case de taille choisie ; cases statiques gardées, dynamiques redessinées.

**Qui le fait.** HypeHype (SIGGRAPH 2025, jeu-plateforme **pour téléphones bon marché**) :
atlas persistant en 16 bits par texel ; projecteur : carte projetée ; lumière omnidirectionnelle :
carte à **projection octaédrique** (une seule texture au lieu de six faces) ; tailles
ajustées à la distance de la caméra ; cartes statiques (mises à jour seulement quand la
lumière change) et dynamiques (statique + dynamique, mises à jour constantes) ; mises à jour
**réparties** pour lisser la charge ; passage « d'ombre différée » qui évalue l'ombre par
quadrilatère 2 × 2 de pixels et la stocke sur 8 bits avec un bit de bruit temporel ; le soleil
reste en cascades. **source** (HypeHype, « Stochastic Tile-Based Lighting », SIGGRAPH 2025).
Le papier de 2014 (Olsson et al.) fournit la version « à très grand nombre ». **source**.

**Nos briefs.** P3c : ombres des projecteurs et des lumières ponctuelles, découpage, cache.
Aucune règle de budget par lumière.

**Recommandation.** C'est le **chemin du milieu**, celui de tout palier sans matériel de
rayons ni de pages. Écrire : atlas à cases carrées de puissance de deux, cases statique et
dynamique séparées, omni en octaèdre, taille par lumière dérivée de la taille à l'écran et de
l'importance, mises à jour réparties avec budget par image (en nombre de cases et en
millisecondes), éviction par importance. Les cases dynamiques redessinent **seulement ce qui
bouge dans leur portée**. **inférence** ; la structure vient de HypeHype.

### 2.4 Ombres de contact en espace écran

**Ce que c'est.** Pour chaque pixel, un rayon court est marché dans la profondeur de
l'écran vers la lumière ; il rattrape les petits détails que les cartes ratent (plis, doigts,
brins d'herbe) et protège des fuites au pied des objets.

**Qui le fait le mieux.**
- *Bend Studio, Days Gone (PS4, 2019)* : premier titre à l'employer pour le soleil ; le code
  est public, la page ne dit pas sa licence ; une présentation SIGGRAPH 2023 est liée. **source**
  (blog Bend, « Inside Bend: Screen Space Shadows »). **Aucun coût en ms** sur la page :
  **non vérifié** pour la présentation.
- *Epic, MegaLights* : les rayons d'écran évitent l'auto-ombrage où l'arbre de rayons
  (BVH) ne ressemble pas assez à la géométrie rastérisée ; ils sont **exacts au pixel**
  (pas quelques pas courts) et tracés par la hiérarchie de profondeur (HZB) ; coût :
  0,47 ms pour l'opaque dans la démo PS5 en 1080p, 1 échantillon par pixel, 941 lumières.
  **source** (MegaLights, SIGGRAPH 2025).
- *id Software (Sousa, idTech 8, SIGGRAPH 2025)* : « ombres de contact pour chaque lumière »
  dans la composition, par marche dans l'hémisphère, avec filtre temporel. **source** (« Fast
  as Hell : idTech 8 Global Illumination »).
- *Moteur web* : 8 pas, premier pas bruité, marge de profondeur double d'un pas, longueur
  par lumière. **source** (`trillion3d-lumiere-et-reflets.md`).

**Piège** : une profondeur d'écran n'a pas de face arrière ; l'épaisseur supposée est un
réglage qui fuit ou qui assombrit à tort. **source** (réglage `contactShadowSurfaceThickness` du
moteur web ; MegaLights note que le tracé d'écran « ne voit pas derrière la géométrie »).

**Recommandation.** Ombre de contact **dans tous les paliers**, à longueur et pas réglables :
soleil (méthode à la Bend, en ondes de calcul) ; lumières locales : tracé court, borné en
nombre de lumières par pixel. Elle est **la seule ombre qui reste quand une lumière n'a pas
de carte** (lumière trop lointaine ou sans budget), ce qui donne un repli visible, non nul.
**inférence**.

### 2.5 Pénombre physique : PCSS, rayons dans la carte, lumières surfaciques

**Ce que c'est.** Une vraie ombre est nette au contact et floue loin de l'objet, d'autant
plus que la source est grande. Une carte donne des bords durs : il faut estimer la pénombre.

**Qui le fait.**
- *PCSS* (Fernando, NVIDIA, 2005) : une recherche d'occulteurs estime leur distance, donne la
  largeur de pénombre, puis un filtre de taille variable. 4 × 4 ou 5 × 5 prises de recherche
  suffisent d'ordinaire, un échantillon peut rater un occulteur ; Hellgate : 16 + 16 prises.
  **source** (NVIDIA, GDC 2008). Variante par cohérence temporelle : TU Wien, 2013.
- *Epic, rayons dans la carte (SMRT)* : des rayons lancés **dans la carte** vers un disque de
  source ; 8 rayons par défaut au niveau « Epic », 4 à 8 échantillons par rayon ; rayon de
  source (locales) ou angle (soleil). **source** (documentation Epic). Résultat « plausible »
  et compatible avec des ombres tracées. **source** (MegaLights).
- *AMD, ombres hybrides (2021)* : une recherche d'occulteur dans les cascades **classe** les
  pixels par tuile 8 × 4 (éclairé sûr, ombre sûre, incertain) ; seuls les incertains lancent
  un rayon, sur l'intervalle utile ; masque de touche sur 32 bits (mémoire divisée par 32).
  **source** (« Hybrid Shadows », Jordan Logan). Aucun ms.
- *Heitz, Hill, McGuire (I3D 2018)* : éclairage d'une lumière surfacique **sans ombre, calculé
  de façon analytique** (sans bruit), plus un terme d'ombre estimé par rayons ; leur rapport
  redonne le bon résultat ; débruiter l'ombre seule ne floute plus les textures. **source**
  (page de l'auteur ; aucun brevet cité, **non vérifié** ailleurs).

**Écart.** Epic relance ses rayons à chaque image avec un bruit changeant et paie même à
l'arrêt (VSM-F11, spec).

**Recommandation (inférence sur l'assemblage, chaque brique est publiée).**
1. Trois étages : (a) estimation d'occulteur sur les mips de page + filtre variable ;
   (b) rayons dans la carte **aux seuls pixels « incertains »** (AMD) ; (c) rayons de la
   scène (matériel) pour les lumières héros du palier haut.
2. **Gel à l'arrêt** : bruit bleu **fixe** quand la scène est immobile, accumulation puis
   arrêt du calcul. NRD conseille déjà un bruit bleu fixe ou animé sur 4 à 8 images pour
   limiter le scintillement. **source** (NRD).
3. Lumières surfaciques : éclairage analytique, ombre séparée par l'estimateur par rapport.

### 2.6 Ombres par rayons et débruitage d'ombres

**Ce que c'est.** Un rayon par pixel vers la lumière dans un arbre d'accélération (BVH) :
exact en netteté, bruité en pénombre ; un filtre débruite.

**Débruiteurs.**
- *NRD SIGMA (NVIDIA)* : débruiteur **d'ombre seule**, par lumière ; **0,40 ms** (ombre) et
  **0,45 ms** (ombre translucide) sur RTX 4080, 1440p natif, réglages par défaut. **source**
  (README de NRD, 2026-11-18). **Licence « NVIDIA RTX SDKs License » (12 avril 2021)** :
  redistribution seulement dans une application de plus large fonction, pas de
  rétro-ingénierie, pas de mélange avec une licence ouverte. **source** (texte). Hors de
  l'esprit de la liste blanche (DEC-061) : **inférence** ; **ne pas inclure**, étalon de banc
  hors dépôt seulement.
- *FidelityFX Denoiser (AMD)* : débruite un masque d'ombre tiré de rayons jitterés vers une
  lumière ; classificateur de tuiles ; D3D12 et Vulkan, SM 6.0+ ; **MIT** ; version 1.3 (juin
  2023) dans le SDK 1.1.4 (mai 2025). **source** (GPUOpen). Aucun ms. Admissible : étalon et
  base d'écriture.
- *SVGF* (HPG 2017) : environ 10 ms ±15 % en 1080p, matériel de 2017, pensé pour la lumière
  indirecte ; trop lourd pour une ombre. **source** (NVIDIA Research). Licence du code : **non
  vérifié**.
- Le débruiteur de MetalFX existe dès Apple9 (M3) ; option seulement (DEC-146 (4)).
  **source** (tableau Apple).

**Ce que disent les jeux.** MegaLights : les ombres directes **exposent** les proxys de
l'arbre ; la géométrie dynamique est « un problème non résolu » à grande échelle ; le test
d'alpha du feuillage dans le traceur coûte trop ; les maillages en kit se chevauchent.
**source** (SIGGRAPH 2025). Ubisoft : rayon d'ombre ajouté seulement en haut de gamme PC et
seulement quand un point de sonde sort des deux cartes (reflets), **0,1 ms sur PC,
0,3 à 0,4 ms sur PS5 Pro**. **source** (AC Shadows).

**Recommandation (inférence).**
1. Débruiteur d'ombre **à nous**, par lumière, entrées « visibilité, distance à l'occulteur,
   rayon de pénombre » comme SIGMA, estimateur par rapport, **sans réservoir** (DEC-149).
   Étalons : FidelityFX (MIT) et SIGMA (hors dépôt).
2. Règle de composition : une méthode par **segment du rayon**, pas par lumière : (i) tracé
   d'écran d'abord (évite l'auto-ombrage), (ii) carte (page, cascade, case) pour le détail
   absent de l'arbre, (iii) rayon pour ce que la carte manque. **source** pour l'ordre
   (MegaLights), **inférence** pour la généralisation.
3. La carte reste la référence du détail fin ; l'arbre est le complément (loin, foule).

### 2.7 Ombres de distance : champs de distance signés

**Ce que c'est.** Un champ de distance dit, en chaque point, la distance au plus proche objet.
En marchant vers la lumière, la plus petite valeur croisée donne à bas prix une **pénombre
douce**.

**Ce que fait Unreal.** Des champs par maillage, **générés avant l'exécution** (impossible à
l'exécution), pénombre par angle de source ou rayon, ombre calculée à **demi-résolution** avec
suréchantillonnage sensible à la profondeur, utile **au-delà de la portée des cascades**
(exemple de la documentation : cascades jusqu'à 1 000 cm, champs jusqu'à environ 1,2 km) ;
coût qui croît avec l'angle de source. **source** (documentation Epic 5.9, consultée le
2026-11-18). Ses cartes virtuelles couvrent déjà jusqu'à 40 km (§2.1) : le champ de distance est donc
un chemin de comparaison, pas un modèle. **inférence**.

**Ce qu'on ne fait pas.** L'article de référence d'Inigo Quilez sur les ombres douces à
marche de rayons : lien mort (404), non lu. **non vérifié**.

**Recommandation.** Notre champ de distance **global** (étude de rendu §2.1 : sert déjà à la GI,
au brouillard et aux grands mondes) fournit une **ombre lointaine de soleil** (terrain,
bâtiments à distance) au-delà de la dernière cascade, à demi-résolution, avec filtre
profondeur-conscient, et des **ombres de pénombre bon marché** pour les lumières
lointaines. **inférence** ; à départager par B-om-5 contre « un niveau de plus de page »
(la page lointaine coûte peu de texels mais invalide souvent). Les champs par maillage
générés hors ligne n'entrent pas : le moteur a déjà un champ global.

### 2.8 Végétation et cheveux

**Végétation.**
- Un feuillage dense gonfle le coût de tout chemin : test d'alpha dans le traceur de
  rayons trop cher (MegaLights : repli sur les cartes) ; cartes d'Unreal bien plus chères
  sans Nanite et avec WPO. **source** (MegaLights ; documentation Epic).
- *AC Shadows* : feuilles en « translucidité mince » (face arrière = normale inversée),
  rayons d'ombre **biaisés vers la lumière** pour passer derrière la feuille, distance du dos
  au point d'impact = transmission. **source** (SIGGRAPH 2025). Coût non donné.

**Cheveux.**
- *Deep opacity maps* (Yuksel, Keyser, 2008) : peu de couches (3 en temps réel, contre 128
  pour la méthode précédente). **source** (page de l'auteur ; aucun ms).
- *Frostbite (Tafuri, 2019)* : 4 couches d'opacité profonde + 4 de transmittance ; PS4, 900p :
  cheveux longs (10 000 brins) 4,7 ms de physique et 4,5 ms de rendu ; courts 0,4 et 1,9 ms.
  **source** ; c'est **tout le système**, pas les ombres seules.
- *MachineGames, Indiana Jones (Kulikov, 2025)* : opacité profonde **écartée** (mémoire, et
  rastériser deux fois par lumière) ; auto-ombre par **visibilité cuite hors ligne** (presque
  gratuite, indépendante du nombre de lumières) ; ombre des cheveux sur la peau par **marche
  dans un volume de densité** (48³, 6 pas par lumière) : environ **0,3 ms sur Xbox Series S
  en cinématique** (avec l'occlusion) ; certaines coiffures demandaient 256 voxels par axe ;
  ombre sur les murs par **maillage proxy** dans les cartes ; limite : volume attaché à un
  seul os, inadapté à la fourrure d'animaux. **source** (diapositives).

**Recommandation (inférence).** Chemin standard : celui de MachineGames (visibilité cuite +
volume + proxy), économe et indépendant du nombre de lumières. Opacité profonde : chemin
« cinématique » pour les cheveux très déformés (B-om-8). Végétation : forme d'ombre
simplifiée à distance ; alpha dans la passe de profondeur des pages (matériel) ; transmission
mince ; **jamais** de test d'alpha dans le traceur sur le chemin chaud. Règle de registre :
**chaque matériau déclare ce qui projette de l'ombre** (forme complète, simplifiée, proxy,
rien).

### 2.9 Ombres de nuages et de volumes

- **Nuages** : l'étude de rendu a posé la carte de transmission de Beer, relue par le soleil,
  l'air et le brouillard ; le moteur web en a une dans la passe du soleil. **source**
  (`etude-rendu.md`). AC Shadows ajoute les ombres de nuages au calcul d'ombre du soleil.
  **source**. Nubis³ (Guerrilla) : voxels, marche accélérée par champ de distance compressé ;
  la page ne donne aucun chiffre. **source**.
- **Brouillard et volumes** : Unreal lit des pages grossières pour le brouillard et les
  translucides (spec §2) ; l'étude de rendu demande que les cartes de P3c soient lisibles par
  le brouillard. **source**. Fumée et particules (cartes d'opacité par couches, type « adaptive
  volumetric shadow maps », Salvi 2010) : **non vérifié**, non relu.

**Recommandation (inférence).** Une **question unique de visibilité**, appelée par surfaces,
brouillard, translucides, cheveux et particules : `visibilité(position, lumière, qualité)`
renvoie une transmission, pas un booléen. Le soleil multiplie trois facteurs : cartes, nuages,
atmosphère. Le brouillard lit des pages ou cases **grossières** et ne remet sa grille à jour
que si lumière, ombre ou caméra bougent (D16).

### 2.10 Ombres de très nombreuses lumières locales

**État de l'art.**
- *MegaLights* (Epic, 2025) : échantillonnage **stochastique** : quelques lumières par pixel
  selon leur importance, **un rayon d'ombre par échantillon**, débruité. PS5, 1080p, 1
  échantillon par pixel, **941 lumières rectangulaires** (20 à 80 par pixel), toutes à ombre :
  **5,51 ms** pour tout l'éclairage direct, dont (opaque) échantillonnage 0,7, tracé d'écran
  0,47, rayons matériels 1,35, ombrage 0,55, débruitage 0,96 ms. **source** (diapositives).
  L'équipe parle de « limites effrayantes » : nombre de lumières borné, instabilité avec des
  lumières grandes ou nombreuses. L'arbre de lumières vient de Conty Estevez et Kulla 2018
  (étude des brevets). **source**
- HypeHype (2025) : atlas sur téléphone (§2.3). Olsson et al. (2014) : cubes virtuels.
- **DEC-149** interdit un réservoir de choix de lumière d'un pixel ou d'une image à l'autre.
  Un tirage indépendant par image, débruité ensuite, reste permis : **inférence**, pas un avis
  juridique.

**Recommandation (inférence).** Trois zones de coût : (1) **lumières héros** : pages et
pénombre complète ; (2) **moyennes** (quelques dizaines visibles) : atlas à cache + contact
écran ; (3) **foule** (centaines) : sélection **par arbre de lumières**, **un** rayon par
échantillon (matériel s'il existe, sinon tracé d'écran + cartes d'atlas), débruitage par
lumière (§2.6). La répartition se fait **par importance calculée sur le GPU**, plafonnée par un
budget réglable. Banc B-om-6.

### 2.11 Ombres sur de très grands mondes

- Epic : une valeur « double » est émulée par **deux flottants de 32 bits** ; les shaders passent
  le plus tôt possible en **espace relatif à la caméra** ; avant la 5.4, des tuiles à décalage
  fixe faisaient trembler. Rien sur les ombres dans cette page. **source** (documentation Epic).
- AMD : profondeur **inversée** pour mieux reconstruire la position. **source** (« Hybrid
  Shadows »). Ubisoft : monde de 256 km², hors des deux cartes, « en ombre ». **source**.

**Recommandation (inférence).** (1) Calculs d'ombre **relatifs à la caméra** ; pages adressées
par **entiers 64 bits** côté CPU ; matrice de chaque niveau construite en double précision
puis ramenée à la caméra avant le GPU. (2) Profondeur de lumière inversée, plans adaptés à
chaque niveau. (3) Ombre **lointaine** par champ de distance global ou champ de hauteur (§2.7).
(4) Les pages statiques suivent le streaming du terrain (P4, P6, P6c) : son événement les
invalide. (5) Banc B-om-9 : dérive du bord d'ombre en texels à 0, 10, 100, 1 000 km.

### 2.12 Qualité contre un rendu de référence par traçage de chemins

- **Métrique** : FLIP (LDR-FLIP 2020, HDR-FLIP 2021, v1.7), **BSD-3**, Python, C++, CUDA, pour
  les images HDR. **source** (dépôt NVlabs/flip). Choisi parce qu'il est sous licence admise et
  publié, pas parce qu'il vient de NVIDIA.
- **Référence** : le rendu hors temps réel du moteur (T-RND-18 ; DEC-075), milliers
  d'échantillons par pixel. **source** (briefs, C-11).
- **À ajouter pour les ombres** (inférence) : comparer le **masque de visibilité par lumière**,
  pas l'image seule (l'erreur d'ombre se cache sous les textures) ; erreur moyenne et au 99e
  centile, **stabilité temporelle**, **fuites**, **auto-ombrage**.

---

## 3. Ce qui fera de nous les meilleurs : la combinaison

**Principe.** Epic a fait une très bonne architecture de cartes virtuelles, mais elle a trois
faiblesses structurelles que sa propre documentation et ses propres présentations avouent :
(1) un coût fixe de gestion qui ne dépend pas de l'occupation ; (2) un passage à l'échelle faible
avec le nombre de lumières locales ; (3) une dépendance au matériel d'atomiques 64 bits et à
sa géométrie virtualisée. Nous battons Unreal si nous traitons ces trois points **par
conception**.

**La combinaison** (sauf marque, **inférence** d'après les sources citées) :

| Étage | Rôle | Technique | Source principale |
|---|---|---|---|
| 0 | Rien ne change | Compteur de version des ombres ; aucune passe ; masque relu | D16 ; moteur web « held » |
| 1 | Soleil | Clipmap paginé, niveaux dimensionnés par la profondeur vue, cache statique/dynamique, rafraîchissement en roulement si le soleil bouge | Spec ; AC Shadows (roulement) |
| 2 | Lumières héros | Pages (carte à mips), nombre borné | Spec ; MegaLights (limite) |
| 3 | Lumières moyennes | Atlas à cache, octaèdre pour omni | HypeHype 2025 |
| 4 | Foule | Sélection par arbre, un rayon par échantillon, débruitage par lumière | MegaLights ; Conty/Kulla |
| 5 | Détail fin | Ombres de contact à l'écran, HZB, longueur réglable | Bend ; MegaLights ; idTech 8 |
| 6 | Pénombre | Estimation d'occulteur sur les mips, rayons dans la carte aux pixels incertains | PCSS ; AMD hybride ; SMRT |
| 7 | Loin | Champ de distance global / champ de hauteur, demi-résolution | Doc Epic (comparaison) |
| 8 | Milieux | Nuages (Beer), brouillard (pages grossières), cheveux (volume + cuit + proxy) | étude de rendu ; MachineGames 2025 |
| 9 | Contrôle qualité | FLIP + masque de visibilité vs référence | NVlabs/flip |

**Pourquoi ça bat ce qui existe.**
- À l'arrêt, nous ne payons **rien** (étage 0) quand Unreal paie la gestion complète (VSM-F1,
  F2, F11). **inférence** ; mesurée par B-om-1.
- Avec 100 à 1 000 lumières, nous évitons le piège où le cache de pages sature la mémoire
  (MegaLights cite 4 Go atteints). **source** pour le piège ; **inférence** pour notre évitement.
- Sans atomiques 64 bits, nous gardons des ombres de même type (chemin 32 bits). **inférence**.
- Nos ombres lointaines et notre pénombre sont économes, sans vingt niveaux de clipmap partout.
  **inférence**.

**Ce qui reste un pari** (à mesurer, B-om-x) : 32 bits suffisent partout (B-om-2) ; texture éparse
matérielle vs table dans le shader (B-om-3) ; la table à deux niveaux vaut-elle ses indirections
(B-om-4) ; champ de distance contre page lointaine (B-om-5) ; foule de lumières (B-om-6).

**Budget** : à 120 images par seconde, le budget des ombres est un **objectif à fixer après
B-om-1 et B-om-6**, pas une promesse (**inférence**, non mesuré).

### 3.1 Table « capacité, chemin, repli » (DEC-142)

| Technique | Capacité demandée | Chemin pris | Repli | État |
|---|---|---|---|---|
| Raster de page | `min` atomique 32 bits sur image/tampon | calcul logiciel, profondeur seule | vues multiples matérielles par page | conçu sans être mesuré |
| Raster de page | vues multiples, mesh shaders (Apple7+ ; lancement indirect : Apple9) | vues multiples matérielles | calcul logiciel | idem |
| Pages | ressources éparses (Apple6/8 ; D3D12 tuilé ; Vulkan éparse, non vérifié) | texture éparse en option | table dans le shader | idem |
| Pénombre | aucune | blocage + filtre variable | filtre fixe | à mesurer |
| Pénombre par rayons | calcul ordinaire | rayons dans la carte | filtre variable | à mesurer |
| Rayons d'ombre | matériel de rayons (API : Apple6+ ; matériel dédié non vérifié) | rayons matériels héros | tracé d'écran + carte | conçu sans être mesuré |
| Débruitage d'ombre | calcul | filtre à nous | filtre spatial seul | à mesurer |
| Ombre lointaine | champ de distance global (calcul) | champ global | page de niveau grossier | à mesurer |
| Atlas | texture 16 bits de profondeur | atlas à cache | cartes par lumière sans atlas | à mesurer |
| Visibilité des cheveux | volume 3D de densité | volume + cuit + proxy | proxy seul | à mesurer |

### 3.2 Niveaux de qualité par palier de matériel

Un niveau n'est pas un nom de machine : il se choisit d'après les capacités lues (DEC-142).

| Niveau | Cible de matériel (lue sur la machine) | Soleil | Locales | Contact | Pénombre | Rayons |
|---|---|---|---|---|---|---|
| 0 mini | GPU intégré modeste, mobile bas | 2 cascades stables, cache | atlas ≤ 4 cartes, octaèdre | court, soleil seul | filtre fixe | aucun |
| 1 standard | GPU mobile haut, console de base | 3 à 4 cascades dimensionnées par la profondeur | atlas, mises à jour réparties | oui | blocage + variable | aucun |
| 2 élevé | GPU séparé courant | clipmap paginé | héros paginés + atlas | oui | + rayons dans la carte | aucun |
| 3 cinématique | GPU de pointe avec rayons | clipmap + rayons au détail | héros + foule stochastique | oui | rayons matériels | matériels |
| 4 sans plafond | plusieurs GPU, pro | résolution et rayons au maximum | toutes les lumières stochastiques, cartes fines | oui | rayons | multi-GPU possible |

**inférence** pour la répartition ; les valeurs se fixent après les bancs (DEC-146 fait de
même pour les rendus au-delà de `cinematic`). Chaque cellule du tableau est un réglage
déclaré avec son défaut (règle 4).

---

## 4. Par plateforme

Ce que je sais, avec ses limites ; un chiffre d'une plateforme ne vaut pas pour une autre.

- **Windows et Xbox (D3D12).** Atomiques 64 bits en SM 6.6 (Epic exige ce niveau) ; ressources
  en tuiles de 64 Kio (tiers 1 à 3). **source** (documentation Epic ; Microsoft Learn). Aucun
  coût d'ombre publié sur Xbox, sauf 0,3 ms de cheveux en cinématique sur Series S
  (MachineGames). **source**. Le chemin 32 bits sert aussi les GPU anciens (**inférence**).
  Matériel de rayons DXR sur les machines modernes : **non vérifié**.
- **Linux et Android (Vulkan).** `VK_KHR_shader_atomic_int64` pour Epic ; `VK_EXT_shader_image_atomic_int64`
  pour les images (page de registre non lue après redirection : **non vérifié**). La résidence
  éparse existe en Vulkan : **non vérifié**. **Mobile** : GPU à tuiles, bande passante
  comptée, HypeHype tourne sur des téléphones à 99 dollars avec atlas de 16 bits et ombres
  évaluées par groupes de 2 × 2 pixels. **source** (HypeHype 2025). Ce chemin est donc le
  **plancher du palier 0 et 1**.
- **macOS, iOS, iPadOS (Metal).** Tableau Apple du 23 octobre 2026 : M1 = Apple7, M2 = Apple8,
  M3 et M4 = Apple9, M5 = Apple10, M6 = Apple11 ; A14 = Apple7, A15 et A16 = Apple8, A17 Pro et
  A18 = Apple9, A19 = Apple10. **source**. Pour les ombres : atomiques 64 bits
  complets dès Apple9, min/max seulement sur macOS en Apple8 ; mesh shaders dès Apple7, leur
  lancement indirect dès Apple9 ; textures éparses de profondeur dès Apple8 ; stockage de
  résultat d'intersection de rayon sur la puce dès Apple9 ; API de rayons dès Apple6 ;
  débruitage MetalFX dès Apple9. **source** (même tableau). **Corollaire** : le seuil
  « M2 + macOS 15 » du brief P10 vient d'Unreal ; le chemin 32 bits le ramène à Apple6.
  **inférence**. Un matériel de rayons dédié au M3 : **non vérifié** (le tableau ne le dit pas).
- **PlayStation.** Interface sous licence du constructeur (DEC-148) ; les chiffres PS5 cités
  (MegaLights 5,51 ms, AC Shadows 0,3 à 0,4 ms sur PS5 Pro) sont des **mesures d'autres
  moteurs**. **source**. Rien de plus que j'aie pu vérifier. **non vérifié** pour le reste.
- **GPU séparé et mémoire.** Le pool d'ombre est dimensionné d'après la mémoire dédiée lue
  au démarrage, jamais d'après une mémoire unifiée supposée : la spec cite 256 Mio par défaut
  (2 048 pages × 2 couches × 64 Kio) ; Epic cite jusqu'à 4 Go de cache de pages à saturation.
  **source** (spec §7 ; MegaLights). **inférence** pour la règle de dimensionnement.
- **Plusieurs GPU, intégré + séparé.** Aucune source trouvée sur les ombres multi-GPU.
  **non vérifié**. Idée de conception : un pool par GPU, une lumière dans un seul pool ;
  le soleil sur le GPU de rendu principal ; aucune copie de pages entre GPU dans l'image.
  **inférence**, à garder pour un banc de plateforme.

---

## 5. Ce que les designs doivent prévoir dès maintenant

Aucun design d'ombre n'existe encore ; ces notes valent pour leur rédaction.

- **`ombres.md` (P3c)** : cascades dimensionnées sans lecture CPU, cache statique par
  cascade ; atlas (cases statique/dynamique, octaèdre, mises à jour réparties) ; la **question
  unique** `visibilité(position, lumière, qualité)` et l'ordre écran / carte / rayon ; contact
  par HZB ; gel par compteur de version (D16) ; registre des projeteurs ; **même interface**
  de visibilité pour le raccord avec P10 ; réglages et commandes `shadow.*` ; statistiques
  lisibles sans interface (la spec §16 relève ce trou chez Epic).
- **`ombres-virtuelles.md` (P10)** : réponses aux Q-1 à Q-12 de §2.1 ; pas de dépendance dure à
  la géométrie virtualisée (trois chemins de rendu de page) ; aucune limite en dur (page,
  mips, 16 lumières par pixel : spec §12).
- **`illumination-globale.md`, `geometrie-virtualisee.md`** : la GI lit l'éclairage direct déjà
  calculé (étude de rendu §2.1.14) donc la même visibilité ; la géométrie accepte des vues
  d'ombre sans identifiant (profondeur seule).
- **Spec `ombres-virtuelles.md`** : EX-13 à reformuler ; §1 « hors cible » à rendre sans objet
  (DEC-148).

## 7. Bancs de préparation proposés

Sur la machine de mesure du moment ; chacun dit sa machine, sa commande, son commit (règle
d'or, DEC-148). Un chiffre d'ici ne vaut pas pour une autre plateforme.

| Banc | Question | Mesure | Décision |
|---|---|---|---|
| **B-om-1 « gel »** | Que coûte une image où rien ne bouge ? | ms GPU et CPU, passes enregistrées, avec 1, 8, 64 lumières à pages | valide EX-1 ; fixe le budget |
| **B-om-2 « 32 bits »** | Un `min` atomique 32 bits suffit-il pour une page ? | ms et exactitude des pages, comparées à un rendu matériel | lève ou non Q-11 |
| **B-om-3 « éparse »** | Texture éparse vs table dans le shader | ms de lecture, latence d'un changement de mappage | chemin de base |
| **B-om-4 « pages »** | Taille de page (64 à 256), mips, table dense vs à deux niveaux | ms de gestion, mémoire, vues par passe | taille et structure |
| **B-om-5 « loin »** | Champ de distance vs niveau grossier de page | ms, erreur, scintillement, 1 à 40 km | ombre lointaine |
| **B-om-6 « foule »** | 100 à 2 000 lumières : atlas, stochastique, rayons | ms, erreur contre référence, stabilité | répartition en zones |
| **B-om-7 « pénombre »** | Blocage+filtre vs rayons dans la carte vs rayons matériels | ms, erreur FLIP sur masque | étagement de §2.5 |
| **B-om-8 « cheveux »** | Volume + cuit + proxy vs opacité profonde | ms, erreur contre référence | palier standard / cinéma |
| **B-om-9 « loin de l'origine »** | Dérive du bord d'ombre à 0, 10, 100, 1 000 km | texels de dérive | règle de précision |
| **B-om-10 « soleil mobile »** | Cycle jour-nuit : quantification + roulement | ms moyen et au 1 %, artefacts | pas angulaire |
| **B-om-11 « référence »** | Erreur de masque par lumière contre N rayons | FLIP, centiles, stabilité | critère C-11 d'ombre |
| **B-om-12 « étalons »** | FidelityFX (MIT) et SIGMA (hors dépôt) vs notre filtre | ms, erreur | débruiteur à nous |

---

## 8. Les dix recommandations

1. **Rien ne bouge, rien ne coûte** : un compteur de version des ombres ; sans changement,
   aucune passe d'ombre n'est enregistrée et le masque est relu (EX-1, D16).
2. **Pages sans atomiques 64 bits** : le rendu d'une page d'ombre n'écrit que de la
   profondeur ; chemin 32 bits écrit d'abord, chemin matériel et éparse en option (B-om-2, B-om-3).
3. **Gestion de pages proportionnelle à l'occupation** : table à deux niveaux, pages sales
   par compteurs de génération, marquage temporel (VSM-F1, F2).
4. **Pages pour le soleil et quelques lumières héros, pas pour la foule** : budget borné,
   réglable ; le reste par atlas puis stochastique (MegaLights l'impose en pratique).
5. **Atlas à cache pour les lumières moyennes** : statique/dynamique séparés, omni
   octaédrique, mises à jour réparties (HypeHype).
6. **Soleil mobile traité** : direction quantifiée, pages rafraîchies en roulement.
7. **Visibilité en trois segments** : tracé d'écran, puis carte, puis rayon ; une seule question
   de visibilité pour surfaces, brouillard, translucides, cheveux (§2.6, §2.9).
8. **Pénombre en étages** : blocage sur les mips, rayons dans la carte aux seuls pixels
   incertains, rayons matériels pour les héros ; bruit fixe et gel à l'arrêt.
9. **Débruiteur d'ombre à nous**, par lumière, sans réservoir (DEC-149) ; SIGMA écarté
   (licence), FidelityFX comme étalon (MIT).
10. **Chaque matériau déclare son ombre** (complète, simplifiée, proxy, rien) ; cheveux par
    visibilité cuite + volume + proxy ; feuillage à transmission mince ; tout calculé relatif
    à la caméra avec pages adressées par entiers 64 bits (grands mondes).

---

## 9. Changements proposés, spec par spec et chantier par chantier

- `docs/specs/ombres-virtuelles.md` : EX-13 « défauts par palier lu au démarrage » ; §1 retirer
  consoles, mobiles, multi-GPU des exclusions ; Q-11 : « chemin 32 bits » sous réserve de B-om-2.
- `P10` : le seuil « M2 + macOS 15 » pour les ombres devient « atomique 32 bits sur image » (le
  seuil vient d'Unreal).
- `P3` : réserver le compteur de version et l'interface de visibilité (+ emplacement des
  ombres dans la frame). `P3b` : visualisations (pages, cases, cascades).
- `P3c` : cascades, atlas, contact, filtrage, gel, tracé d'écran, registre des projeteurs,
  lecture des nuages et du brouillard ; premiers bancs d'ombres.
- `P4` : invalidation par flux de maillages. `P6`, `P6c` : ombre lointaine et végétation.
  `P6b` : cheveux, ombres de PNJ nombreux.
- `P10` : pages (3 chemins), débruiteur à nous, rayons héros, foule par arbre.
- `P8b` : palier d'export (atlas, cascades, pas de rayons ; DEC-060).
- `docs/regles/03-techniques-de-pointe.md` : inscrire les dix recommandations avec chantier et
  mesure (condition de verrouillage de DEC-150) ; `decisions.md` : une décision par question
  de la section 10.

## 10. Questions pour le mainteneur (recommandation en premier)

1. **Les lumières « foule » ont-elles toutes une ombre ?**
   - **Recommandé** : oui, mais **une ombre à coût borné** (atlas puis un rayon stochastique
     par échantillon), plafonnée par un budget ; au-delà, contact écran seul.
   - Autre : seules les lumières héros ont une carte ; les autres n'ont pas d'ombre.
2. **Chemin 32 bits pour les pages : le prendre comme base ?**
   - **Recommandé** : oui, sous réserve de B-om-2 ; l'atomique 64 bits n'est qu'un chemin de plus.
   - Autre : exiger les 64 bits (suit Unreal, exclut M1 et la plupart des appareils).
3. **Texture éparse matérielle comme base ou option ?**
   - **Recommandé** : option, tranchée par B-om-3 ; la table dans le shader est la base.
   - Autre : base, avec table en repli.
4. **Débruiteur d'ombre** : le nôtre, avec FidelityFX (MIT) en étalon ?
   - **Recommandé** : oui ; SIGMA n'entre pas (licence NVIDIA non admise).
   - Autre : utiliser FidelityFX tel quel comme base.
5. **Cheveux : visibilité cuite + volume + proxy comme chemin standard ?**
   - **Recommandé** : oui ; opacité profonde seulement en cinématique.
   - Autre : opacité profonde partout.
6. **Soleil mobile : quantifier la direction ?**
   - **Recommandé** : oui, pas angulaire réglable, rafraîchissement en roulement.
   - Autre : invalidation totale à chaque changement (comme Unreal).
7. **Brevets** : faire vérifier par un conseil les familles possiblement couvertes (cartes
   virtuelles à pages et cache, ombres hybrides, débruiteurs d'ombre) avant le design P10 ?
   - **Recommandé** : oui, comme pour DEC-149 ; mon étude ne les a pas trouvés et ne le
     garantit pas.
   - Autre : s'appuyer sur l'ancienneté des publications (2001, 2005, 2007).
8. **Réserver dès P3 le compteur de version et l'interface de visibilité ?**
   - **Recommandé** : oui, deux lignes dans `P3-renderer.md`.
   - Autre : attendre P3c.

---

## 11. Ce qui n'est pas vérifié

- **Aucun coût en ms publié pour des cartes d'ombre virtuelles** : ni Epic ni d'autres.
  Le blog technique de Fortnite (Epic, 2022-2023) m'a refusé l'accès (403) ; ce qu'on en lit
  ci-dessus est un résumé de moteur de recherche. La présentation d'Epic sur Nanite
  (SIGGRAPH 2021) n'a pas été trouvée.
- **Jeux récents** : cartes d'ombre d'Alan Wake 2, Cyberpunk 2077, Horizon, Black Myth,
  Doom Eternal/The Dark Ages : non lues ; la limite de recherche en ligne de la session a été
  atteinte avant d'avoir pu les chercher. La présentation DOOM Eternal de 2020 n'a pas d'ombre.
- **Code de Bend** : licence non lue ; présentation de 2023 non lue ; aucun ms.
- **SDSM** : chiffre d'une milliseconde et présentation d'Arm : via résumé ; licence du code
  d'exemple : non indiquée.
- **Billet de MJP** : date inconnue ; matériel ancien.
- **Moment shadow maps** : cité d'après la page de l'auteur seulement.
- **Atomiques 32 bits suffisantes** : raisonnement appuyé sur la spec de géométrie ; aucun banc.
- **Vulkan** : résidence éparse, atomiques 64 bits sur images : de mémoire, page de registre
  non relue.
- **Matériel de rayons de M3** : le tableau Apple ne le dit pas ; seule mention de mémoire.
- **PlayStation, multi-GPU, mobile à matériel de rayons** : aucune source.
- **God of War 2019, adaptive volumetric shadow maps (2010), LTC** : cités sans relecture.
- **Brevets** : aucun examen des brevets sur les cartes d'ombre virtuelles, PCSS, SDSM, MSM,
  débruiteurs d'ombre. NRD est sous licence NVIDIA, lue ; aucune analyse de brevet. Pas un
  avis juridique.
- **Qualité contre référence** : méthode proposée, jamais exécutée.
- **Aucun chiffre de cette étude n'est une mesure de notre moteur.**

---

## Sources

Epic, documentation : [Virtual Shadow Maps](https://dev.epicgames.com/documentation/en-us/unreal-engine/virtual-shadow-maps-in-unreal-engine),
[Distance Field Soft Shadows](https://dev.epicgames.com/documentation/en-us/unreal-engine/distance-field-soft-shadows-in-unreal-engine),
[Large World Coordinates](https://dev.epicgames.com/documentation/en-us/unreal-engine/large-world-coordinates-rendering-in-unreal-engine-5).
Advances in Real-Time Rendering, SIGGRAPH 2025 ([programme](https://www.advances.realtimerendering.com/s2025/index.html)) :
[MegaLights](https://www.advances.realtimerendering.com/s2025/content/MegaLights_Stochastic_Direct_Lighting_2025.pdf),
AC Shadows, HypeHype, Indiana Jones (cheveux),
[idTech 8](https://www.advances.realtimerendering.com/s2025/content/SOUSA_SIGGRAPH_2025_Final.pdf) ;
[Frostbite, cheveux 2019](https://www.advances.realtimerendering.com/s2019/hair_presentation_final.pdf) ;
[DOOM Eternal 2020](https://advances.realtimerendering.com/s2020/RenderingDoomEternal.pdf).
Papiers : [Olsson et al. 2014](https://research.chalmers.se/en/publication/192178),
[SDSM 2011](https://www.intel.com/content/www/us/en/developer/articles/technical/sample-distribution-shadow-maps.html),
[PSSM 2007](https://developer.nvidia.com/gpugems/gpugems3/part-ii-light-and-shadows/chapter-10-parallel-split-shadow-maps-programmable-gpus),
[PCSS 2005](https://http.download.nvidia.com/developer/presentations/2005/SIGGRAPH/Percentage_Closer_Soft_Shadows.pdf),
[PCSS GDC 2008](https://developer.download.nvidia.com/presentations/2008/GDC/GDC08_SoftShadowMapping.pdf),
[PCSS temporel 2013](https://www.cg.tuwien.ac.at/research/publications/2013/SCHWAERZLER-2013-FPCSS/SCHWAERZLER-2013-FPCSS-draft.pdf),
[Moment Shadow Mapping 2015](https://momentsingraphics.de/I3D2015.html),
[Heitz et al. 2018](https://eheitzresearch.wordpress.com/705-2/),
[SVGF 2017](https://research.nvidia.com/publication/2017-07_spatiotemporal-variance-guided-filtering-real-time-reconstruction-path-traced),
[Deep Opacity Maps 2008](https://cemyuksel.com/research/deepopacity/).
Blogs et dépôts : [MJP](https://therealmjp.github.io/posts/shadow-maps),
[Bend](https://bendstudio.com/blog/inside-bend-screen-space-shadows),
[AMD Hybrid Shadows](https://gpuopen.com/download/GPUOpen_Hybrid_Shadows.pdf),
[FidelityFX Denoiser](https://gpuopen.com/fidelityfx-denoiser/) (licence MIT),
[NRD](https://github.com/NVIDIA-RTX/NRD) (licence NVIDIA RTX SDKs),
[FLIP](https://github.com/NVlabs/flip), [Nubis³](https://www.guerrilla-games.com/read/nubis-cubed).
Plateformes : [Metal Feature Set Tables, 2026-10-23](https://developer.apple.com/metal/Metal-Feature-Set-Tables.pdf),
[D3D12 tiled resources](https://learn.microsoft.com/en-us/windows/win32/direct3d12/volume-tiled-resources),
[wgpu 30.0.2](https://docs.rs/wgpu/latest/wgpu/struct.Features.html).
