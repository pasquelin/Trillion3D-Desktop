# Spec — Ombres classiques, ciel, brouillard, transparence et image finale

| | |
|---|---|
| **Chantier** | P3 |
| **Statut** | BROUILLON |
| **Version de l'app de référence lue** | 5.8 |
| **Date** | 2026-12-05, relue et complétée le 2026-12-18 (ordre ciel/ombres et bascule des ombres vérifiés dans le source), puis relue une seconde fois le 2026-12-18 avec lecture des shaders (projection et filtrage des ombres, ciel, nuages, brouillard, exposition, tonalité, flou, bloom) et de l'éclairage précalculé |
| **Modules de l'app de référence parcourus** | Renderer, RenderCore, Engine (composants de lumière, de ciel, de nuages, de brouillard, réglages d'image), shaders du moteur (ombres, ciel, nuages, brouillard, post-traitement), RHI Metal, D3D12 et Vulkan (format des cartes d'ombre, sortie à grande plage), configuration livrée de qualité, modèles de projet |
| **Design associé** | `docs/specs/P3-rendu-3d-editeur-et-personnages/024-ombres-ciel-et-image/008-ombres-ciel-et-image-sommaire-et-validation.md`, `docs/specs/P3-rendu-3d-editeur-et-personnages/024-ombres-ciel-et-image/008-ombres-ciel-et-image-sommaire-et-validation.md`, `docs/specs/P3-rendu-3d-editeur-et-personnages/024-ombres-ciel-et-image/015-image-finale-exposition-tonalite-et-sortie.md` (et `docs/specs/P3-rendu-3d-editeur-et-personnages/370-lumiere-indirecte/003-lumiere-indirecte-sommaire-et-validation.md` pour ce que le ciel lui donne) |

## 1. Périmètre

Cette spec décrit ce que l'app de référence fait entre « la surface est éclairée » et « l'image est affichée », hors les trois systèmes déjà lus à part. Elle couvre :

- les **ombres classiques** : cartes d'ombre en cascades pour la lumière directionnelle, cartes pour projecteurs, lumières ponctuelles et lumières rectangulaires, ombres par objet et pré-ombres, cache, filtrage, ombres de contact, ombres de translucides, et la **façon dont elles cohabitent avec les ombres virtuelles** ;
- le **ciel** : atmosphère physique, perspective aérienne, lumière du ciel et sa capture ;
- les **nuages volumétriques** ;
- le **brouillard** : de hauteur, volumétrique, volumes locaux, rayons de lumière ;
- la **transparence** : passes, tri, résolution, éclairage, ce qu'elle perd face à l'opaque ;
- la **chaîne d'image finale** : exposition, tonalité, flou de mouvement, profondeur de champ, éblouissement, couleurs, sortie à grande plage dynamique ;
- en survol, **la lumière indirecte quand l'éclairage global de l'app de référence n'est pas là** (lumière du ciel, occlusion et reflets à l'écran).

Elle laisse à d'autres specs :

- les Virtual Shadow Maps, leur cache de pages et leur projection : `ombres-virtuelles` ;
- L'éclairage global de l'app de référence, le lancer de rayons et l'éclairage à très grand nombre de lumières de l'app de référence : `illumination-globale`, et pour la grille de lumières et le volume d'éclairage des translucides : `renderer-shading-et-eclairage` ;
- TSR, la résolution dynamique et la vitesse des matériaux : `upscaling-temporel` ;
- le graphe de rendu, le RHI, les permutations de shaders : `render-graph`, `rhi`, `shaders-et-pipelines` ;
- la météo, les précipitations, les étoiles et la lune comme données : aucune de ces notions n'est dans le système de ciel lu (voir section 15) ; l'étude `etude-rendu` (§ 2.3) les décrit côté état de l'art.

Hors cible : le chemin mobile et le rendu direct (forward) ne sont cités que pour dire ce qui les distingue ; le rendu stéréo, les cheveux, l'eau à couche unique et le tracé de chemin ne sont pas lus.

## 2. Rôle du système

Ces systèmes transforment une scène éclairée en image. Responsabilités :

1. **Créer** les ombres de chaque lumière visible : choisir la méthode, la résolution, les cascades.
2. **Rendre** les profondeurs d'ombre (atlas, cubes) et **réutiliser** celles qui n'ont pas changé.
3. **Projeter** les ombres sur l'écran (masque par lumière) et filtrer les bords.
4. **Calculer** la lumière du ciel et l'atmosphère : transmittance, diffusion, perspective aérienne.
5. **Tracer** les nuages dans un volume et les recomposer sur l'image.
6. **Voiler** la scène : brouillard de hauteur, brouillard volumétrique, volumes locaux, rayons de lumière.
7. **Dessiner** les surfaces transparentes dans le bon ordre et les composer avec l'agrandissement temporel.
8. **Mesurer** la luminance de la scène et fixer l'exposition.
9. **Appliquer** la chaîne de tonalité : flou de mouvement, profondeur de champ, bloom, éclats, couleurs, grain, vignette.
10. **Encoder** pour l'écran, SDR ou grande plage dynamique.

Le reste du moteur en dépend pour : l'éclairage direct (masques d'ombre), la lumière indirecte (lumière du ciel, ombres des nuages), TSR (couleur de scène avant tonalité, translucidité séparée), la présentation (format de sortie).

## 3. Vocabulaire

| Terme public de l'app de référence | Notion neutre | Remarque |
|---|---|---|
| Cascaded Shadow Maps (CSM) | Cartes d'ombre en tranches de distance pour la lumière du soleil | Une carte par tranche, découpe selon une loi géométrique |
| Whole-scene shadow | Carte d'ombre d'une lumière locale couvrant toute la scène | Spot : une carte 2D ; ponctuelle : un cube en une passe |
| Per-object shadow, inset shadow | Petite carte d'ombre propre à un objet mobile | Surtout pour les lumières stationnaires |
| Preshadow | Ombre d'un décor statique sur un objet mobile, mise en cache | Un objet qui traverse une zone ombrée |
| Contact shadows | Ombre de contact : rayon court dans la profondeur de l'écran | Longueur par lumière, désactivée par défaut |
| Distance field shadows | Ombres par champ de distance, pour très grande distance | Exige des champs de distance cuits par mesh |
| Sky Atmosphere | Atmosphère physique (Rayleigh, Mie, ozone) à petites tables | Deux lumières d'atmosphère au plus (soleil, lune) |
| Aerial perspective | Voile atmosphérique selon la distance, dans un petit volume 3D | Défaut : début à 100 m |
| Sky Light | Lumière ambiante du ciel (harmoniques sphériques et cube filtré) | Capture statique ou capture temps réel |
| Volumetric Clouds | Une couche de nuages décrite par une matière volumétrique | Marche de rayons, 1/16 des pixels par image |
| Exponential Height Fog | Brouillard dont la densité décroît avec l'altitude | Deux couches, forme fermée |
| Volumetric Fog | Grille 3D collée à la caméra avec lumière diffusée et ombres | Jusqu'à une distance réglable |
| Local Fog Volumes | Volumes de brouillard locaux (sphères, boîtes) | Culling par tuiles de 128 px |
| Light shafts | Rayons de lumière par flou radial à l'écran | Hérité, faux quand la source sort de l'écran |
| Separate translucency | Translucidité dessinée dans une cible à part | Composée après la profondeur de champ |
| OIT | Transparence sans ordre | Triangles triés par instance, et pixels triés (4 couches) |
| Eye adaptation, auto exposure | Exposition automatique, histogramme ou méthode basique | Résultat relu du GPU avec retard |
| Pre-exposure | Exposition de la frame précédente appliquée à l'éclairage | Évite le dépassement de plage des demi-flottants |
| Local exposure | Exposition par zone (haute lumière / ombre) | Prolonge l'exposition globale |
| Color grading LUT | Table 3D de couleurs : balance, courbe, grading | Recalculée seulement si un réglage change |
| ACES, filmic | Les deux courbes de tonalité | Réglage de la sortie SDR : sRGB ou BT.1886 |

## 4. Flux de bout en bout

### 4.1 L'ordre dans une frame, pour ces systèmes

Les passes sont enregistrées dans un seul graphe de rendu par scène (voir `renderer-shading-et-eclairage` § 4.1 pour l'ordre complet). Pour les systèmes de cette spec :

1. **Thread de rendu, avant le graphe.** Pour **chaque lumière visible** qui peut avoir une ombre, une boucle crée les « ombres projetées » : une par cascade, une par carte de lumière locale, une par objet mobile concerné. C'est du travail CPU par lumière et par primitive (voir 4.2 et 4.3). Une tâche trie ensuite les lumières, puis le graphe est construit.
2. **Début du graphe.** Les tables du ciel sont produites avant la passe de base (ou, si leur calcul est passé en asynchrone, en recouvrement avec la pré-passe de profondeur) : c'est l'ordre par défaut. Les ombres classiques ne sont rendues qu'**après** la passe de base (sauf rendu direct ou réglage d'ombres précoces, hors du chemin par défaut). La table de vue du ciel, quand elle échantillonne l'ombre du soleil, lit donc la carte d'ombre **de la frame précédente** (les cartes d'ombre sont des cibles conservées d'une frame à l'autre, pas recréées vides) ; à la toute première frame, aucune carte n'existe encore et l'échantillon est absent.
3. **Après la passe de base.** Rendu des profondeurs d'ombre : atlas 2D pour les cascades et les projecteurs, cubes pour les ponctuelles, avec les mêmes dessins que les opaques et la géométrie virtualisée pour les ombres compatibles. Puis, par lumière, **projection** dans un masque d'écran, puis éclairage direct.
4. **Après l'éclairage.** Brouillard volumétrique (grille 3D), nuages (tracé à fraction de pixels, historique), ciel (pixels de profondeur lointaine, depuis la table de vue du ciel), perspective aérienne appliquée aux opaques, brouillard de hauteur, exposition de la frame (copie de la dernière valeur lue).
5. **Translucidité**, séparée ou non, puis **post-traitement** : voir 4.7 et 4.8.

### 4.2 Une lumière directionnelle mobile avec cascades

1. La lumière déclare : distance d'ombre dynamique (code : **400 m** pour une lumière mobile, **0** pour une stationnaire), nombre de cascades (code : **4**, borne haute 4 dans l'éditeur), exposant de distribution (code : **3**), fraction de transition (**0,1**), fraction de fondu final (**0,1**), cascades lointaines (code : **0**, jusqu'à **3 km** si on en demande), cascade par champ de distance (**512 m**, utilisée seulement si les champs de distance sont cuits, activés et le niveau de qualité d'ombre ≥ 2).
2. La distance totale est multipliée par un facteur de qualité (configuration livrée : 0,6 / 0,7 / 0,85 / 1 / 1 selon le niveau, borné à 2) ; le nombre de cascades est borné par la qualité (configuration livrée : 1 / 1 / 4 / 10 / 10).
3. La découpe suit une **loi géométrique** : la largeur de chaque tranche est celle de la précédente multipliée par l'exposant. Avec 4 cascades et l'exposant 3 par défaut, les fins de tranche tombent à 2,5 %, 10 %, 32,5 % et 100 % de la distance (soit environ 10 m, 40 m, 130 m et 400 m pour 400 m) [calcul à partir de la loi lue].
4. Chaque cascade a **la même résolution** : un carré dont le côté est le plafond de qualité (configuration livrée : 512 / 1024 / 2048 / 2048 / 4096 texels), moins 8 texels de bordure. La résolution d'une tranche n'est donc pas ajustée à son contenu : la densité de texels par pixel baisse avec la distance de la tranche.
5. Chaque tranche est **étendue** d'un fondu (largeur de tranche × fraction × facteur de qualité, 0 au plus bas niveau, donc coupure nette) pour mélanger avec la suivante. La dernière tranche fond vers rien dans les derniers 10 % de la distance.
6. Un test de culling CPU choisit les primitives qui projettent dans chaque tranche (volume convexe entre la lumière et le frustum), avec un seuil de taille (rayon écran minimal 0,01 par défaut, 0,05 à 0,06 aux niveaux bas). Le même travail est refait **pour chaque tranche et chaque vue**.
7. Les profondeurs sont rendues dans l'atlas, **en 16 bits** (le format de carte d'ombre est un entier normalisé de 16 bits sur Metal, D3D12 et Vulkan ; ce n'est pas du 32 bits). Un biais de profondeur (code : 10, pente 3) est appliqué à l'écriture ; il est divisé par l'épaisseur en profondeur de la tranche, puis mélangé entre « uniforme » (0) et « multiplié par la taille d'un texel en monde » (1) ; la valeur du code est 1, donc le biais grandit avec la tranche.
8. **Projection.** Chaque tranche est une passe plein écran, limitée à sa plage de profondeur (test de bornes de profondeur par défaut, sinon un masque de pochoir), qui écrit le masque d'ombre de la lumière. Le fondu avec la tranche voisine passe par un facteur écrit dans le canal alpha du masque. La visibilité d'un pixel est une **rampe douce** : elle passe de 0 à 1 sur une épaisseur de profondeur dérivée du biais (échelle de transition 60 dans le code, plus la même idée pour les lumières locales) ; cette échelle est réduite par un **biais de récepteur** selon l'angle entre la normale et la lumière (valeur du code pour le soleil : 0,9, donc jusqu'à dix fois plus douce en lumière rasante). Le résultat filtré est ensuite **mis au carré** (une correction qui « corrige » un flou jugé trop fort) puis passé par un réglage de netteté (facteur 1 + 7 × la netteté de la lumière, donc neutre par défaut). Les pixels à matière de sous-surface lisent la même carte avec une loi d'absorption (transmittance par distance de matière traversée) au lieu de la rampe.
   - **Cinq niveaux de qualité de filtrage**, chacun une permutation de shader : 1 = un échantillon sans filtrage ; 2 = un seul balayage groupé de 2 × 2 texels ; 3 = noyau 3 × 3 (16 texels, 4 lectures groupées) ; 4 et 5 = **le même** noyau 5 × 5 (36 texels, 9 lectures groupées). Le niveau livré est 0, 3, 5, 5, 5 selon la qualité (0 = ombres éteintes).
   - **Le noyau ne s'adapte pas à la tranche.** La lecture trouve bien un calcul de taille de noyau par indice de tranche (avec un facteur de 0,5 réglable), mais son résultat n'est jamais utilisé : c'est du code mort. La pénombre est donc un noyau de taille fixe en texels ; elle devient plus large en monde dans les tranches lointaines, car leurs texels couvrent plus d'espace. Seuls le fondu et l'échelle de transition adoucissent le raccord.
   - Un filtrage à pénombre variable (méthode expérimentale, éteinte) existe pour le soleil et les projecteurs ; il est limité à la qualité 5 et à un noyau de 40 pixels au plus.
   - Pour les ombres par objet et les pré-ombres, le niveau de qualité baisse quand la carte est petite (jusqu'à trois niveaux, jamais sous 3).

### 4.3 Les lumières locales, le cache et les objets mobiles

- **Résolution.** Pour un projecteur ou une ponctuelle : rayon à l'écran × texels par pixel (code : 1,27 pour ponctuelle et rect, 2,55 pour projecteur), clampé au plafond de qualité et multiplié par l'échelle de résolution de la lumière, puis **arrondi à la puissance de deux inférieure** pour que les changements de taille soient des doublements. Sous 64 texels l'ombre s'efface (exposant de fondu 0,25) ; sous 32 elle n'est plus créée ; sous 1/256 d'opacité elle est ignorée. Une ponctuelle utilise un cube rendu en une passe, avec cinq tailles possibles (la moitié du plafond, puis /2, /4, /8, et le minimum).
- **Cache.** Pour les projecteurs et ponctuelles mobiles, les profondeurs des primitives **statiques** sont conservées ; seules les primitives mobiles sont redessinées chaque frame, puis recopiées sur la carte (réglable). Plafond mémoire : **150 Mo** en tout. Un budget de mises à jour par frame existe (**illimité** par défaut) et ne vaut que pour les changements de résolution. Une garde empêche le va-et-vient de taille : réduire n'est accepté que si la taille désirée a chuté d'au moins la moitié de l'écart.
- **Invalidation.** Si **une primitive statique qui projette change d'interaction avec une lumière** (ajout, retrait, déplacement hors « souvent mobile »), **tout le cache de cette lumière** est jeté. Si la lumière bouge, il l'est aussi. Les entrées non utilisées sont expirées.
- **Cascades en cache.** Le cache des cascades existe, avec un défilement du contenu quand la caméra se déplace (réutilisation si le recouvrement dépasse 0,75), mais il est **éteint par défaut dans le code** (le texte d'aide du réglage annonce l'inverse), et il est **inactif quand les ombres virtuelles sont actives**.
- **Objets mobiles.** Un objet mobile éclairé par une lumière stationnaire peut avoir sa propre petite ombre (carte à 1,27 texel par pixel d'objet, minimum 32 texels), avec une **pré-ombre** pour le décor statique qui le surplombe (résolution multipliée par un facteur réglable, 0,5 par défaut ; volume étendu de 15 % ; mise en cache). Ces ombres sont des « interactions » mises à jour chaque frame pour chaque objet concerné. Elles ne sont **pas créées** avec les ombres virtuelles.
- **Lumières rectangulaires.** Elles prennent **le même chemin que les ponctuelles** : un cube d'ombre rendu en une passe, avec 1,27 texel par pixel, un biais propre (profondeur 0,025, pente 2,5, biais de récepteur 0,3). L'ombre n'est donc pas celle d'une surface étendue : la source est traitée comme un point pour la carte, la pénombre vient seulement du filtrage.
- **Filtrage des cubes.** Qualité 1 et 2 : un échantillon à comparaison matérielle ; qualité 3 : 5 échantillons sur un disque ; 4 : 12 ; 5 : 29. Le biais de pente d'une ponctuelle est appliqué **à la projection**, selon l'angle de la normale (pas à l'écriture) ; le biais de profondeur de base (0,02 pour une ponctuelle) est multiplié par 512 puis divisé par la résolution, et par deux fois le biais choisi sur la lumière.
- **Translucides.** Un translucide qui projette une ombre l'écrit dans une **carte d'opacité de Fourier** : deux surfaces couleur à demi-résolution de base, qui accumulent par addition, pour chaque translucide, une densité intégrée (premier canal de la première surface) et les trois premières harmoniques en cosinus (première surface) et en sinus (seconde surface). À la lecture, le récepteur reconstruit la densité cumulée jusqu'à sa profondeur et prend l'exponentielle négative ; un facteur d'amortissement réduit les oscillations. L'ombre d'un translucide est donc **douce, indépendante de l'ordre et en niveaux de gris** (aucune teinte), au prix de huit canaux par texel (sept utiles) et d'oscillations résiduelles autour des bords.
- **Cartes de profondeur : 16 bits.** Tous les atlas et cubes d'ombre classiques sont en profondeur 16 bits ; à 4 096 × 4 096 texels un atlas coûte 32 Mo (calcul à partir du format lu).

### 4.4 Ombres de contact

Par lumière, une longueur (code : **0**, donc éteint), exprimée en espace monde ou en fraction de l'écran, et deux intensités (pour les surfaces qui projettent un contact, et pour celles qui n'en projettent pas). Un rayon court dans la profondeur de l'écran vers la lumière écrit un masque, par une des deux méthodes. **Par défaut : le jitter stochastique** : 8 pas par pixel, décalés par un bruit propre au pixel qui change d'une image à l'autre (cycle de 8), avec une tolérance de comparaison de profondeur égale à deux pas ; le résultat est écrit à **demi-résolution** (deux pixels par texel) puis relevé à pleine résolution par un filtre qui respecte la profondeur. **Seconde méthode** (éteinte par défaut) : un balayage par groupes de 64 fils, **60 échantillons par rayon** (dont 4 de « dureté » et 8 de fondu de fin), à pleine résolution, avec une épaisseur de surface supposée de 0,005. Un mode d'intensité tient compte d'un drapeau par primitive, d'une approximation fondée sur la profondeur (l'intensité passe de la valeur « sans contact » à la valeur « avec contact » entre 16 m et 24 m, par défaut) ou d'une valeur forcée.

Deux autres chemins d'ombre existent. Les capsules sont éteintes au niveau de qualité 0 ; les champs de distance le sont aux niveaux 0 et 1 :
- **Ombres par champ de distance** (soleil au loin, distance par défaut 512 m) : un tracé de cône dans les champs de distance de chaque objet, 64 pas à la qualité par défaut (20 et 32 aux niveaux plus bas), à **demi-résolution** relevée par un filtre bilatéral, avec un culling des objets par tuiles de 2 m de côté. La pénombre vient de l'angle de la source (0,5357° pour le soleil, 10° au plus pour une ponctuelle). Elles exigent les champs de distance cuits par objet.
- **Ombres de capsules** (personnages) : des capsules simplifiées projettent une ombre directe à 4 m au plus et une ombre indirecte à 2 m au plus, à demi-résolution ; réservées aux maillages animés qui les demandent ; l'ombre indirecte s'estompe en dessous de 60° par rapport à la verticale.

### 4.5 Ciel et atmosphère

1. **Tables à longue durée de vie.** La transmittance (256 × 64) et la diffusion multiple (32 × 32) ne sont recalculées que si la **version de l'état de l'atmosphère** change. Cette version est une **somme de contrôle (CRC 32)** calculée sur : le rayon de la planète, le rayon du sommet de l'atmosphère, le facteur de diffusion multiple, les coefficients et l'échelle de hauteur de Rayleigh, les trois coefficients de Mie (diffusion, extinction, absorption), son échelle de hauteur et son anisotropie, les coefficients et la forme de la couche d'absorption (ozone) et l'albédo du sol. **Ni le soleil, ni la caméra, ni l'heure n'y entrent** : la table de diffusion multiple est indexée par l'angle du soleil par rapport à la verticale et par l'altitude, donc elle couvre déjà tous les angles ; la table de transmittance est indexée par l'altitude et l'angle de visée. Le calcul est fait au premier passage, puis seulement au changement de la somme. Trois échantillons de qualité entrent dans ces tables : 10 pas pour la transmittance (30 en cinéma), 15 pour la diffusion multiple (20 en cinéma ; une variante « haute qualité » en prend 64 au lieu de 2). Le versionnement peut être coupé, et alors les tables sont refaites chaque frame.
2. **Tables rafraîchies à chaque frame.** Pour **chaque vue**, deux tables sont recalculées sans condition : la **vue du ciel** (192 × 104 texels ; elle est tournée selon l'avant de la caméra, donc dépend de la vue) et le **volume de perspective aérienne** (32 × 32 texels × un nombre de tranches de profondeur, sur **96 km**). Une petite table du **ciel lointain** (1 × 1, intégrée à 6 km d'altitude) sert la lumière du ciel ; elle est aussi refaite chaque frame. **Valeurs du code, puis valeurs de la configuration livrée par niveau d'effets** (0 à 3, puis cinéma) :

   | Réglage | Code | 0 | 1 | 2 | 3 | Cinéma |
   |---|---|---|---|---|---|---|
   | Tranches du volume de perspective aérienne (sur 96 km) | 16 | 8 | 16 | 16 | 16 | 32 |
   | Échantillons par tranche, au plus | 2 | 1 | 1 | 2 | 4 | 8 |
   | Échantillons par rayon de la vue du ciel (min – max) | 4 – 32 | 2 – 16 | 4 – 32 | 4 – 64 | 4 – 128 | 4 – 256 (table coupée, voir plus bas) |
   | Échantillons par rayon sans table (min – max) | 2 – 32 | 2 – 16 | 4 – 32 | 4 – 64 | 4 – 128 | 8 – 256 |

   Une tranche vaut donc 96 / nombre de tranches : **12 km** au niveau 0, **6 km** aux niveaux 1 à 3 (et par défaut), **3 km** en cinéma. Le nombre d'échantillons grandit avec la distance du rayon jusqu'à un maximum atteint à 150 km, et les échantillons sont répartis **au carré** (plus serrés près de la caméra). La table de transmittance utilise un petit format (4 canaux de 8 bits) au niveau 0 seulement. En cinéma, la table de vue du ciel et l'application rapide de la perspective aérienne sont **éteintes** : le ciel et le voile sont alors intégrés par pixel. Des options d'échantillonnage rendent les tables sensibles à l'ombre du soleil et à l'ombre ou à l'occlusion des nuages ; l'ombre du soleil est lue avec la qualité de filtrage la plus basse (un seul échantillon de 2 × 2), en traitant la profondeur maximale comme non ombrée, **à chaque échantillon du rayon**. Cette lecture est coupée si le calcul de tables passe en asynchrone (éteint par défaut).
3. **Application.** Seuls les pixels de **profondeur lointaine** reçoivent le ciel : le passage est limité par un test de profondeur et rejette les autres pixels. Il lit la table de vue du ciel (si la caméra est sous le sommet de l'atmosphère et que la table est active) ou intègre le rayon (caméra dans l'espace). Le résultat est une luminance plus **une seule transmittance en niveaux de gris**, mélangée par transparence pré-multipliée avec ce qu'il y a dessous (par exemple une coupole de ciel dessinée avant). La perspective aérienne des opaques lit le volume (« application rapide », activée par défaut, sauf en cinéma) avec un fondu d'un centimètre au proche, ou intègre par pixel. Elle **commence à 100 m** par défaut (réglable, 0,1 km), ce qui laisse le proche sans voile. **La couleur de la lumière directe du soleil** est teintée par la transmittance **évaluée sur le processeur, une fois par image et par scène (pas par vue)** : on intègre en 15 pas l'épaisseur optique d'un rayon qui part d'un point à 500 m au-dessus de la surface de la planète, selon l'élévation du soleil (bornée par un angle minimal réglable, −90° par défaut), puis on prend l'exponentielle négative. Cette teinte est multipliée à l'éclairement de la lumière (une valeur unique pour toute la scène, quelle que soit la position de la caméra : un soleil sur une montagne et au fond d'une vallée ont la même teinte). Sur option par lumière, la transmittance est plutôt lue **par pixel** dans la table de transmittance (meilleure sur de grandes montagnes) et la lumière garde alors son éclairement hors atmosphère. Le disque du soleil est dessiné sur les pixels de profondeur lointaine, avec sa luminance déduite de l'éclairement et de l'angle solide.
4. **Paramètres du composant** (défauts du code, de la Terre) : planète 6 360 km, hauteur 60 km, albédo du sol 0,4 ; Rayleigh (échelle de hauteur 8 km) ; Mie (1,2 km, anisotropie 0,8) ; une couche d'absorption (ozone) en tente centrée à 25 km de largeur 15 km ; facteur de diffusion multiple 1 ; contribution du ciel au brouillard 1 ; disque solaire à couleur réglable.
5. **Deux lumières d'atmosphère** au plus (soleil et lune, ou deux soleils). **Pas de phases de lune, pas de catalogue d'étoiles, pas de position astronomique** : la lecture du code de l'atmosphère, de la lumière directionnelle et des shaders du ciel ne trouve aucune de ces notions. Le moteur offre seulement une **passe de ciel** : tout maillage dont la matière est marquée « ciel » est dessiné avant l'atmosphère, à la profondeur lointaine ; le créateur y pose lui-même des étoiles, une lune, des nuages de fond. Cette matière peut lire la table de vue du ciel. La **perspective aérienne et la table de ciel** tiennent compte de l'ombre de la planète (un test de rayon par échantillon).
6. **Lumière du ciel.** Un composant donne l'ambiance : cube de **128** par défaut (puissance de deux, au moins 8), harmoniques sphériques d'ordre 2 (neuf coefficients par canal) pour le diffus, cube filtré par rugosité pour le spéculaire, hémisphère inférieur noir par défaut, distance au-delà de laquelle une surface est considérée comme du ciel pour la capture de la scène : 1 500 m, occlusion de ciel (distance max 1 000 cm, minimum 0, exposant 1, teinte noire). Trois sources : **capture de la scène** (au cuit ou sur demande explicite à l'exécution : la capture n'est refaite que lorsque le composant est marqué sale, à l'ajout, au chargement, ou sur ordre ; elle n'est pas refaite quand le ciel change), **cube fourni**, ou **capture en temps réel**.
   - **La capture en temps réel** est **éteinte par défaut dans le composant** et autorisée par défaut au niveau projet (peut être coupée par la configuration de qualité). Allumée, elle suit **un cycle de 12 états, sans aucune condition de changement** (ni vitesse du soleil, ni seuil) : état 0 = le ciel (atmosphère et maillages de ciel) sur les 6 faces, état 1 = les nuages sur les 6 faces, état 2 = génération des niveaux de réduction, états 3 à 5 = filtrage spéculaire du niveau 0 (deux faces par état), états 6 à 10 = filtrage des autres niveaux, état 11 = harmoniques sphériques. Les états 0 et 1 traitent **2 faces par frame** (réglable de 1 à 6), donc 3 frames chacun : un cycle dure **16 frames** avec les réglages par défaut (environ 0,27 s à 60 Hz). Le résultat est écrit dans un second cube puis **échangé** à la fin du cycle (double tampon). À la **toute première frame** et chaque fois que la découpe est coupée, tout est fait en une seule frame (un commentaire du code d'origine range ce passage unique parmi les plus lourds ; ses chiffres ne sont pas repris ici). La découpe est **coupée dans la vue de l'éditeur**. Les nuages sont rendus à demi-résolution, avec la version à moins d'échantillons. Par défaut, la capture **ne reçoit pas l'ombre des opaques**, a un tampon de profondeur (le brouillard de hauteur s'applique selon cette profondeur) et le calcul de la table de vue du ciel de la capture est dédié (autre référentiel, centré sur la position de capture, sans ombre). Avec la lumière du ciel du temps réel, la table de perspective aérienne sur 360° est aussi produite si un ciel ou des nuages sont dessinés dans la capture.
   - **Intensité selon la qualité d'éclairage global** : la configuration livrée multiplie l'intensité de la lumière du ciel par 0,8 au niveau d'éclairage global le plus bas (où l'occlusion de ciel et les sondes sont absentes) et par 1 aux autres.

### 4.6 Nuages volumétriques

1. **Un seul composant** : une couche entre **5 et 15 km** d'altitude (hauteur 10 km), décrite par une matière volumétrique (densité, albédo, émission) ; les distances de départ (350 km max) et de tracé (50 km) bornent la marche. **Limite dure : un seul composant de nuages est pris en compte par scène.** Les composants ajoutés sont empilés ; seul **le dernier activé** est utilisé, les autres sont ignorés sans avertissement ; si on le retire, le précédent reprend. La couche est une **coquille sphérique** (altitude du bas, hauteur) autour de la planète, pas un plan : plusieurs couches superposées ou plusieurs planètes demandent donc un détour dans la matière unique.
2. **Tracé à fraction de pixels.** Mode par défaut : reconstruction à **demi-résolution**, rayons envoyés sur **un pixel sur quatre de cette demi-résolution**, soit **1/16 des pixels de l'écran par image**, selon un motif 2 × 2 qui se complète en 4 images ; les pixels manquants viennent de l'**historique reprojeté**. Autres modes : reconstruction pleine avec tracé au demi, puis reconstruction pleine avec tracé au quart (motif 4 × 4 sur 16 images ; les nuages ne peuvent alors pas s'intercaler avec les maillages opaques), puis tracé plein pour les nuages sur translucides. Un facteur d'échelle du tampon n'existe que pour le troisième mode (tracé au quart). La remontée vers l'écran est bilatérale (mode par défaut), tenant compte de la profondeur. Pas de saut d'espace vide par défaut.
3. **Nombre de pas.** Jusqu'à 768 pas de vue (80 pour les réflexions ; 80 pour les rayons d'ombre de la vue et 24 pour ceux des réflexions ; 128 pour la carte d'ombre), le nombre croissant avec la distance jusqu'à un maximum atteint à 15 km ; échelles par composant.
4. **Ombres.** Une **carte d'ombre des nuages** (rayon de 150 km autour de la caméra par défaut ; résolution de base de 512 texels multipliée par une échelle, plafonnée à 2 048) est rendue pour la lumière d'atmosphère qui le demande ; elle sert aux opaques, au ciel et au brouillard. Son lissage temporel a un poids de 1 (aucun mélange avec l'historique) sauf la coupure de 10° de rotation de la lumière. Une carte d'**occlusion du ciel par les nuages** (2 048 texels, 10 échantillons) assombrit la lumière du ciel.
5. **Réflexions et capture.** Une version à moins d'échantillons sert les réflexions et la capture du ciel.
6. **Le brouillard** de hauteur est appliqué aux nuages tard (par défaut) ; les nuages sur translucides ne sont pris qu'en mode plein.
7. **Qualité.** Plusieurs réglages des nuages portent le drapeau de qualité, mais **la configuration livrée n'en fixe aucune valeur par niveau** (recherche faite dans tout le fichier de configuration : aucune variable de nuage) : la qualité des nuages ne change pas avec le niveau d'effets. Le seul levier par niveau est indirect : la résolution de l'écran.
8. **Éclairage des nuages (ce que fait la marche de rayons).** À chaque pas de vue (au moins 2, jusqu'à 768, croissant avec la distance de marche jusqu'à 15 km ; arrêt quand la transmittance passe sous 0,005) : on échantillonne la matière du créateur (densité, albédo, émission, option de densité conservatrice pour sauter le vide) ; on estime la lumière **du soleil** (et de la seconde lumière d'atmosphère) transmise jusqu'au pas par l'un de **deux modes**, choisi dans la matière : par défaut **un rayon d'ombre secondaire** de 80 échantillons répartis au carré le long de la lumière (avec un décalage fixe de 0,5 : le décalage aléatoire est coupé car l'historique temporel ne le cache pas), ou, sur option de la matière, **la carte d'ombre des nuages** (moins cher, ombre infinie mais moins précise et en niveaux de gris). La lumière du ciel vient de la table du ciel lointain (échantillonnage activé par défaut) ; l'apport du sol sur le nuage est une option éteinte par défaut ; les lumières locales sont éteintes par défaut (12 échantillons d'ombre si allumées). **Diffusion multiple** : approximée par des octaves, **0 par défaut** (diffusion simple), 2 au plus ; chaque octave réduit l'extinction, la contribution et l'anisotropie de la phase (facteurs 0,5 par défaut). La phase est une somme de deux lobes de Henyey-Greenstein ; elle se calcule par pixel (par défaut) ou par échantillon (option plus chère). Le coût par pixel tracé est donc, dans le pire cas par défaut, 768 pas × 80 échantillons d'ombre ; c'est ce qui rend la fraction de 1/16 nécessaire.

### 4.7 Brouillard

- **Brouillard de hauteur.** Densité exponentielle décroissante (défauts : densité 0,02, chute 0,2 par unité de hauteur), une seconde couche (densité 0), opacité maximale 1, distance de départ 0, lobe directionnel (exposant 4, début à 100 m). Appliqué aux opaques comme une passe plein écran après l'éclairage (borné par la profondeur). **Les translucides ne passent pas par cette passe** : chacun calcule son brouillard dans son propre shader de passe de base, **par sommet par défaut** (interpolé) ou **par pixel** si la matière le demande ; ce calcul combine, dans cet ordre, le brouillard de hauteur, les volumes de brouillard locaux, **la lecture du volume de brouillard volumétrique** (une lecture 3D à la position du pixel, quand il est actif), puis la perspective aérienne (lue dans le volume de la caméra) et enfin les nuages sur translucides (seulement en mode plein). Un translucide **reçoit donc le brouillard volumétrique**, mais en une lecture pour toute sa surface, sans échantillonner les ombres ni les lumières par pixel. La contribution de l'atmosphère le colore (facteur 1) ; l'accord entre les deux est **réglé à la main**.
- **Brouillard volumétrique.** Grille 3D collée à la caméra, **16 px × 64 tranches** par défaut dans le code, **8 × 128** et **4 × 128 avec 16 échantillons de supersampling sur historique manquant** aux niveaux élevés (configuration livrée ; éteint aux deux niveaux les plus bas). Distance par défaut du composant : **60 m**. Étapes : profondeur conservative, fonction de lumière directionnelle, initialisation des attributs (voxélisation des matières de brouillard et des particules), **diffusion** (lumière du soleil avec ombre, lumières locales injectées avec leurs ombres ; l'apport ambiant est lu à partir de la lumière du ciel, voir plus bas), **mélange avec l'historique** (poids 0,9, jitter à chaque image), **intégration finale** le long de la profondeur. La grille est **recalculée chaque frame** (aucun saut). L'ombre du soleil y est lue dans les cascades ou les pages virtuelles, et celle des nuages dans la carte d'ombre des nuages.
  - **Répartition en profondeur.** Les tranches sont réparties de façon exponentielle (facteur de distribution 32 dans le code) entre la plus grande des deux valeurs « plan proche de la vue » et « distance de départ du brouillard » et la distance du composant (60 m par défaut) : beaucoup de tranches près de la caméra. Les valeurs de départ, d'opacité maximale et de coupure du brouillard de hauteur **ne sont pas gérées** par le brouillard volumétrique (la note du composant le dit).
  - **Formats et mémoire.** Toutes les grilles sont des volumes 3D en **demi-flottants à quatre canaux (8 octets par cellule)** : deux volumes d'attributs (diffusion + extinction, plus émission si elle est utilisée), le volume de diffusion lumineuse (qui sert d'historique à la frame suivante), le volume intégré, et, si des lumières à ombre sont injectées à part (par défaut), un volume de diffusion des lumières locales ombrées. Ordre de grandeur pour une image de 1 920 × 1 080 à 8 px et 128 tranches : 240 × 135 × 128 ≈ 4,1 millions de cellules, soit environ 33 Mo par volume (calcul à partir du format lu).
  - **Lumière ambiante dans le brouillard.** Trois sources, additionnées : la lumière du ciel en harmoniques (si l'intensité de diffusion volumétrique de la lumière du ciel est positive), les lumières précalculées du volume d'irradiance (intensité du composant, 1 par défaut), et l'éclairage global dynamique s'il y en a un. Une lumière locale compte avec son atténuation en inverse du carré, un biais pour éviter le pic proche, et un adoucissement optionnel de bord pour les projecteurs.
  - **Activation.** Le composant de brouillard de hauteur **n'active pas** le brouillard volumétrique par défaut (le champ n'a pas d'initialiseur ; il vaut faux) ; la configuration livrée l'éteint aux niveaux de qualité d'ombre 0 et 1.
- **Volumes locaux.** Sphères et boîtes ; culling par tuiles de 128 px (32 instances au plus par tuile) ; rendus soit dans le brouillard volumétrique (densité plafonnée à 0,01), soit dans la passe de brouillard de hauteur ; départ à 10 m.
- **Rayons de lumière.** Flou radial en espace écran depuis la source, à demi-résolution, trois passes de douze échantillons, avec filtrage temporel optionnel ; activé par défaut (configuration livrée : 0 aux deux niveaux bas). Ils sont faux quand la lumière est hors de l'écran, d'où la préférence du brouillard volumétrique.

### 4.8 Transparence, puis post-traitement

**Transparence.** Voir `renderer-shading-et-eclairage` § 4.5 pour les sept types de passe et l'éclairage. Ajouts de cette lecture :

1. **Tri** : par objet, jamais par pixel, selon trois règles à choisir par vue : distance du centre de la sphère englobante (défaut), profondeur projetée, ou projection sur un axe fixe ; plus une priorité par objet. Un tri **des triangles d'une instance** (activé au niveau du projet) évite le désordre interne.
2. **Transparence sans ordre par pixels** : un mélange de couches triées (4 par pixel par défaut, arrêt sous 5 % de transmittance), **éteinte au niveau du projet par défaut** (le réglage d'exécution existe mais ne sert que si le projet l'a activé).
3. **Résolution** : la translucidité séparée est à **100 %** de la résolution par défaut ; elle peut baisser (borne minimale, maximale, budget de temps réglables) et est **agrandie** par un passage qui conserve un masque de réactivité pour TSR.
4. **Placement** : la translucidité séparée est composée **après** la profondeur de champ ; une variante est composée **après le flou de mouvement**. Une variante « holdout » compose la couverture dans l'alpha.
5. **Réfraction** : une copie de la couleur de scène sert à la distorsion ; le flou de réfraction est éteint par défaut.
6. **Ce que la transparence perd.** Elle n'écrit pas de profondeur de scène ni de vitesse par défaut (certains matériaux le demandent, voir `upscaling-temporel` § 4). **Modes d'éclairage choisis par matériau** : volumétrique directionnel ou non directionnel (éclairage lu dans le volume, avec ou sans direction dominante), les mêmes en calcul par sommet, surface lue dans le volume, ou **surface en rendu direct** (lumières de la grille, par pixel, avec les ombres de la seule lumière directionnelle « forward » et celles lues dans les cartes). Le **volume d'éclairage des translucides** a **deux cascades** : la première finit à **15 m** de la caméra, la seconde à **50 m** ; son côté vaut **24, 32, 48, 64, 64** cellules selon le niveau d'effets (0 à 3, puis cinéma), flou activé à partir du niveau 2 ; la cascade du soleil y est injectée avec l'ombre des cascades (option activée par défaut), et il est filtré dans le temps (poids d'historique 0,9) ou dans l'espace. Les lumières locales y sont injectées par lot. L'ombre d'une lumière locale n'est donc évaluée **par pixel que pour la lumière « forward »** ; pour le reste, elle est celle de la grille : chaque cascade est un **cube qui englobe la tranche de frustum** de la caméra (de 0 à 15 m, puis de 15 à 50 m, avec un champ de vision minimal), donc une cellule fait de l'ordre du **mètre** (calcul d'ordre de grandeur : un cube d'environ 35 m de côté divisé par 24 à 64 cellules pour la cascade proche ; pas une mesure). Une **première couche** de translucide peut recevoir l'éclairage direct comme un opaque, mais seulement avec l'éclairage global dynamique de l'app de référence (non traité ici). Les translucides **ne voient pas** les nuages sauf en mode plein. **Reflets** : captures de reflets et lumière du ciel ; **pas de reflets d'écran ni d'occlusion ambiante d'écran** pour la translucidité standard, puisqu'elle n'écrit ni profondeur ni normale dans le tampon de scène.

**Post-traitement.** L'ordre lu, pour une vue :

1. matières de post-traitement avant profondeur de champ ;
2. **profondeur de champ** (par diaphragme : collecte à demi-résolution et dispersion des points brillants) ;
3. translucidité d'après profondeur de champ ;
4. **table de couleurs** (calcul asynchrone, voir 4.9) ;
5. **TSR** (ou lissage temporel, ou FXAA/SMAA après) : voir `upscaling-temporel` ;
6. **flou de mouvement** ;
7. matières avant bloom ;
8. réductions de la couleur à demi, quart et huitième de résolution ;
9. **exposition** : histogramme (par défaut) ou méthode basique ou manuelle ;
10. **exposition locale** ;
11. **bloom** : somme de gaussiennes (par défaut ; 4 à 6 niveaux de réduction selon la qualité) ou convolution par FFT ;
12. **éclats d'objectif** ;
13. **tonalité** : application de la table de couleurs, ajout du bloom et des éclats, vignette, grain, franges chromatiques, encodage de sortie ;
14. FXAA ou SMAA, matières après tonalité, mise à l'échelle secondaire.

Les passes sont une **séquence configurable** : les extensions de vue peuvent s'insérer entre elles. Le rendu du flou de mouvement et de la profondeur de champ sont éteints par les réglages de qualité et par les drapeaux de la vue.

### 4.9 Couleurs, exposition et sortie

- **Table de couleurs.** Une table 3D de 32 côtés (64 à la qualité cinéma, et une table interne de 64) combine balance des blancs (6 500 K, teinte 0), saturation, contraste, gain, courbe de film (pente 0,88, pied 0,55, épaule 0,26, noir 0, blanc 0,04), correction du bleu (0,6), extension de gamut (1), quantité de courbe (1) et jusqu'à **5 mélanges** de tables. Elle est calculée par une passe asynchrone et **recalculée seulement si un réglage change** (sauf variable de forçage). La courbe est un choix : filmique ou ACES standard ; la version d'ACES vaut **2 dans le code** (l'aide du réglage dit « 1.3 par défaut » : encore une aide fausse). La sortie SDR vise sRGB pour la courbe filmique et BT.1886 pour ACES. **Ce qui invalide la table** : tout réglage de grading, la méthode de tonalité, l'identité de la vue, la plateforme de shaders, la version d'ACES et l'espace de travail ; si rien de cela ne change, la passe est sautée. L'entrée de la table est encodée par une courbe logarithmique de mise en forme (SDR) ou par PQ (sorties grande plage). Le grading par zones (ombres, mi-tons, hautes lumières) pèse trois corrections complètes de saturation, contraste, gamma, gain et décalage avec des poids lissés par la luminance.
- **Exposition automatique.** Histogramme à **64 cases** de luminance (logarithmique) par défaut : on retient les percentiles de 10 % à 90 % pour écarter les extrêmes. Deux jeux de bornes : **plage historique** (valeur du code) de 0,03 à 8 en luminance, histogramme de −8 à 4 en log2 ; **plage étendue** de −10 à 20 diaphragmes (EV100), histogramme de −10 à 20. **Le réglage « plage étendue » vaut faux dans le code ; les modèles de projet livrés le mettent à vrai** (constat sur les modèles de projet) : un projet neuf d'un de ces modèles est donc en plage étendue, un projet vide non. L'aide du réglage annonce la plage étendue comme valeur d'origine, ce qui est vrai pour les modèles, faux pour le code. Vitesse de montée 3, de descente 1 ; la transition est linéaire puis exponentielle à 1,5 diaphragme de la cible ; biais 1,0 (valeur de code) ; atténuation d'objectif 0,78 (une luminance de 1 cd/m² vaut 1 à EV100). Un ISO de 100, un obturateur de 1/60 s et une ouverture entrent dans l'exposition physique. Deux méthodes de rechange : **basique** (moyenne de log-luminance lue dans la plus petite copie de la chaîne de réduction de la couleur) et **manuelle**. Le calcul se fait **sur le GPU, dans la frame courante**.
- **Pré-exposition.** Deux choses à ne pas confondre. (1) L'**exposition finale** appliquée à l'image est celle que le GPU vient de calculer **dans la même frame** : la tonalité la lit directement dans le tampon d'exposition (deux tampons en alternance), sans retard. (2) La **pré-exposition** est une valeur que le processeur lit avec retard : le tampon est copié vers le processeur (jusqu'à **4 copies en attente**) et la plus récente prête sert à multiplier tout l'éclairage de la frame à venir (teinte × exposition × exposition locale) pour que les demi-flottants ne dépassent pas leur plage ; la tonalité **divise** ensuite par cette même valeur, donc le **résultat visible ne subit pas ce retard**. Le retard ne change donc pas l'image finale : il réduit seulement la marge de plage des demi-flottants lors d'un saut de lumière, et oblige les historiques temporels (qui stockent la couleur pré-exposée) à être rééchelonnés quand la valeur change. Un réglage permet d'imposer une pré-exposition fixe ; en exposition manuelle elle est prise sans relecture. Le lecteur CPU reste un point de synchronisation (la relecture ne bloque pas : on garde la dernière valeur si aucune copie n'est prête).
- **Exposition locale** (méthode **bilatérale** par défaut ; une méthode par fusion existe) : contraste hautes lumières 1, ombres 1, détail 1, mélange du flou 0,6, biais de gris moyen 0. Elle construit une **grille bilatérale 3D** (une tuile de l'image × les cases de l'histogramme, en deux flottants de 32 bits) et une luminance floutée, puis l'applique dans la tonalité comme un multiplicateur d'exposition par pixel.
- **Éclats** : intensité 1, seuil 8 ; qualité 0, 0, 2, 2, 3 selon le niveau.
- **Vignette** 0,4 ; **franges chromatiques** 0 ; **grain** d'image 0 (quand il est actif : une texture de grain précalculée en séquence de 97 images, d'intensité réglable séparément pour les ombres, les mi-tons et les hautes lumières). Indépendamment, un **grain triangulaire de quantification** est toujours ajouté en fin de tonalité pour casser les bandes de couleur 8 bits.
- **Ordre dans la tonalité.** (1) franges chromatiques éventuelles ; (2) couleur de scène × teinte × (1/pré-exposition × exposition × vignette × exposition locale) ; (3) **ajout du bloom** (× exposition × vignette) ; (4) grain d'image ; (5) **lecture de la table de couleurs**, dont l'entrée est encodée par une courbe logarithmique de mise en forme (ou par la courbe PQ pour les sorties grande plage) ; (6) grain de quantification. Une netteté facultative peut être appliquée à l'entrée avant (2). La courbe de tonalité et la transformation vers le périphérique de sortie sont **dans la table**, pas dans le shader final. Les éclats d'objectif sont composés **dans la texture du bloom** (ils n'existent donc que si le bloom est actif) puis ajoutés avec lui.
- **Flou de mouvement.** Quantité 0,5, longueur maximale 5 % de la largeur, **images par seconde cibles : 30**. La vitesse en pixels est multipliée par **quantité × 0,5 × l'échelle de temps**, où l'échelle de temps vaut le temps d'une image à 30 Hz divisé par la durée réelle de l'image : le flou garde la même longueur apparente quelle que soit la cadence. **Équivalence avec un obturateur** : une quantité de 1 correspond à un obturateur de **180°** par rapport au déplacement d'une image à 30 Hz ; la valeur par défaut 0,5 correspond donc à **90°** (le facteur 0,5 fixe du calcul est ce que l'on lit comme un obturateur à demi-image). Les vitesses sont aplaties dans des tuiles de 16 px ; un balayage de voisinage (gather) sert jusqu'à trois tuiles, une dispersion (scatter) au-delà ou en cinématique en pause ; entrée à demi-résolution par défaut. La qualité livrée est 0, 3, 3, 4, 4 selon le niveau.
- **Bloom (somme de gaussiennes).** Un **filtre à six étages** : six gaussiennes de tailles 0,3 / 1 / 2 / 10 / 30 / 64 (en pourcentage de l'image, multipliées par un facteur de taille de 4) et de teintes 0,3465 / 0,138 / 0,1176 / 0,066 / 0,066 / 0,061 (somme 0,7881), chaque étage étant flouté sur un niveau de réduction de la couleur de scène et **ajouté** aux autres ; l'intensité est 0,675 × l'intensité gaussienne (1) divisée par 6 par étage. Le niveau de qualité retire les étages **les plus fins** : qualité 1 et 2 → trois étages (les trois plus larges), 3 → quatre, 4 → cinq, 5 → six. Par défaut la qualité livrée est 4 aux deux niveaux bas (cinq étages) et 5 ensuite (six) ; la chaîne de réduction part d'une copie de la couleur à **25 %, 35 %, 50 %, 50 % ou 100 %** de l'écran selon le niveau (configuration livrée). Un seuil de −1 désactive le seuil (toute la scène fait du bloom, à énergie conservée). Le bloom s'ajoute **avant** la table de couleurs, donc avant la courbe de tonalité. La version par **convolution** (noyau en image, FFT) prend une texture de noyau, sa taille, une dispersion et un préfiltre de luminance (7 à 15 par défaut), à une échelle de tampon réglable ; elle est à part.
- **Profondeur de champ par diaphragme.** **Désactivée par défaut** (distance focale 0 = invalide exprès). Physique : ouverture 4, ouverture minimale 1,2, capteur 24,576 mm (APS-C), lames réglables ; qualité livrée 0, 1, 2, 2, 4. Chaîne : préparation (cercle de confusion par pixel, depuis la focale, l'ouverture et le capteur) → carte de cercles de confusion par tuiles (aplatie puis dilatée) → réduction (jusqu'à 4 niveaux) → **collecte** séparée avant-plan et arrière-plan, à **demi-résolution** (réglable) avec un noyau en **5 anneaux** (3 à 5) dont la forme suit le diaphragme (lames réglables) → post-filtre → **dispersion** hybride : les pixels dont le rayon de flou dépasse **3 pixels** sont envoyés en sprites (**10 % des quarts de pixels au plus**, réglable ; 4, 10 ou 25 % selon la qualité) pour garder les points brillants nets → **recombinaison** pleine résolution avec le « presque net » (flou léger au pas du pixel). Un filtre temporel est présent dans la profondeur de champ elle-même (qualité 1) ; il n'est pas le lissage de TSR.
- **Grande plage dynamique.** Dix modes de périphérique de sortie : SDR sRGB, Rec.709, gamma explicite, PQ à **1 000 ou 2 000 nits**, scRGB à 1 000 ou 2 000 nits, trois modes linéaires (image d'archive, sans courbe, avec courbe). Sur Mac, la sortie HDR passe par le drapeau d'« étendue dynamique » de la couche de l'écran ; le changement de taille ou de format attend que le GPU soit inactif.

### 4.10 Flux « rien ne change » : ce qui coûte quand même

Scène, caméra, soleil et lumières immobiles, un seul vue, ombres classiques :

- **cascades du soleil** : redessinées (cache éteint par défaut) ;
- **spots et ponctuelles mobiles, immobiles eux aussi** : seules les primitives mobiles sont redessinées et recopiées ; la carte statique reste ;
- **création des ombres** : la boucle CPU par lumière s'exécute (le coût est dans les lumières, pas dans le changement) ;
- **ciel** : les deux tables de vue et de perspective aérienne sont recalculées ; la table lointaine aussi ; la capture temps réel, si elle est active, continue de tourner ;
- **nuages** : 1/16 des pixels par image, plus la carte d'ombre et l'occlusion du ciel ;
- **brouillard volumétrique** : grille entière, diffusion et intégration, chaque image ;
- **exposition** : histogramme, calcul de l'exposition et copie vers le processeur (pour la pré-exposition) chaque image ;
- **table de couleurs** : **non recalculée** (seul cas de saut propre).

### 4.11 La bascule entre ombres virtuelles et classiques

Comble le manque annoncé par `ombres-virtuelles` § 15.

- Le choix est **global au projet** et vaut pour **toutes** les lumières : un réglage de projet (« méthode de carte d'ombre ») ; la valeur du code est « classique » ; elle n'est effective que si la plateforme supporte les ombres virtuelles **et** la géométrie virtualisée avec atomiques 64 bits (voir `ombres-virtuelles` § 15 pour la condition sur Mac : GPU de la génération M2, macOS 15, niveau de shader récent).
- Le choix est lu **à la création de la représentation de rendu de chaque lumière**, pas à chaque frame ; changer la valeur en cours d'exécution force la recréation de ce qui en dépend (dessins en cache, états de profondeur) et se voit comme une **reconstruction complète** [constat de lecture ; durée non mesurée].
- **Aucune bascule par lumière, par distance ou par taille d'écran** : une lumière a l'une ou l'autre.
- **Ce qui reste du classique sous les ombres virtuelles** : seule la **cascade par champ de distance** d'une lumière directionnelle (très grande distance) et la **cascade lointaine** sont encore produites par le chemin classique (un réglage global permet de garder ces deux cascades même avec les ombres virtuelles actives). La distance de la dernière cascade proche, non virtuelle, est transmise à la représentation d'ombre virtuelle de la lumière : elle sert à exclure de l'ombre virtuelle (et de la distance de culling qui lui est propre) tout ce qui est déjà couvert par cette cascade proche classique, pour que le raccord entre les deux techniques se fasse à la bonne distance, sans zone ombrée deux fois ni trou. Les **ombres par objet** et pré-ombres ne sont **pas créées**. Les lumières stationnaires sont traitées comme mobiles. Les cubes de lumière ponctuelle ne sont **pas créés** (les pages du cube virtuel les remplacent).
- **Une plateforme sans support retombe sur le classique sans message ni avertissement** : la fonction qui décide d'utiliser les ombres virtuelles rend une simple valeur vraie ou fausse, sans consigner la raison du repli.
- **Ce que voit le joueur** à un changement de méthode n'a pas été observé (aucun lancement de l'app de référence).

### 4.12 La lumière indirecte quand l'éclairage global de l'app de référence n'est pas là (survol)

- **Lumière du ciel.** Source ambiante : cube capturé (voir 4.5.6), harmoniques sphériques pour le diffus, cube filtré par rugosité pour le spéculaire. Un hémisphère inférieur noir par défaut. L'occlusion du ciel par les nuages (4.6) la module. Un composant de ciel « fixe » n'a pas de coût d'exécution ; un composant mobile coûte le cycle de capture ou une relecture.
- **Occlusion ambiante.** Méthode **SSAO par défaut** (occlusion à l'écran, plusieurs niveaux de réduction de la profondeur, nombre d'étapes réglé par la qualité livrée : 0, 60, 100, 100, 100 %) ou **GTAO** (2 angles par pixel, filtre 5 × 5, mélange d'épaisseur 0,5, chute à 2 m qui commence à la moitié, relevage sensible à la profondeur) ; intensité 0,5, rayon 200 unités. Elle est **éteinte au niveau de qualité d'image le plus bas**. **Elle n'assombrit que l'éclairage indirect** : elle est appliquée dans la passe de composition de la lumière indirecte diffuse (et spéculaire rugueux), mélangée avec l'occlusion de la matière par une « fraction statique » ; l'éclairage direct n'est pas multiplié par elle (lecture du shader de composition ; l'éclairage direct a ses propres ombres).
- **Reflets.** Sans éclairage global dynamique, trois sources se combinent : (1) les **captures de reflets** : des cubes de **128** par défaut (puissance de deux, réglage de projet), **341 au plus par scène**, de forme sphère ou boîte avec une distance d'influence et un fondu ; capturées sur demande (à l'édition, ou par ordre ; pas à chaque frame sauf réglage de debug), elles sont mélangées avec l'éclairage précalculé selon la rugosité et la luminosité moyenne de la capture ; (2) la **lumière du ciel** en repli quand aucune capture ne couvre le pixel, avec fondu entre deux cubes de ciel ; (3) les **reflets d'écran** (voir ci-dessous) qui passent par-dessus. Les **plans de réflexion** sont une seconde scène rendue en miroir, avec une résolution réglable (en pourcentage de l'écran) et un champ de vision élargi ; ils coûtent presque un rendu de plus et sont réservés aux surfaces planes. **Reflets d'écran** : qualité de code 3, mais le texte d'aide du réglage annonce 0 comme défaut ; lissage temporel de code 0, aide : 1 par défaut ; configuration livrée : qualité 0, 2, 2, 3, 4 selon le niveau de qualité des reflets, couleur d'entrée à demi-résolution aux niveaux 0 à 2.
- **Éclairage précalculé.** Les lumières statiques (et le ciel statique) sont cuites hors ligne : (a) des **cartes de lumière 2D** par maillage, quatre coefficients par texel en haute qualité (deux directionnels et deux simples) ; (b) pour les lumières stationnaires, des **cartes d'ombre en champ de distance signé** par lumière, jusqu'à 4 lumières stationnaires qui se recouvrent par texel ; (c) un **volume de lumière à briques** (indirect pour les objets mobiles et pour le brouillard) : taille de cellule de détail 200 cm par défaut, 3 niveaux de détail, une brique de 4 échantillons de côté (5 avec la bordure), stockant un vecteur ambiant, six textures de coefficients d'harmoniques sphériques d'ordre 2, une normale courbée vers le ciel et l'ombrage de la lumière directionnelle. Ces données se lisent à l'exécution sans coût de calcul ; elles sont figées tant qu'un build d'éclairage n'est pas refait. Le réglage de projet qui les autorise est aussi lu au cuit : le projet décide s'il garde ce chemin.
- **Éclairage global à l'écran (SSGI).** Il existe encore, mais **tous ses réglages sont marqués obsolètes** dans cette version ; il n'est pas un chemin recommandé et n'est pas détaillé ici. La lecture de la configuration livrée montre que le niveau d'éclairage global le plus bas coupe l'éclairage global dynamique et réduit la lumière du ciel à 80 %.

## 5. Entrées, sorties, interfaces

| Sens | Quoi | Avec qui | Fréquence | Remarque |
|------|------|----------|-----------|----------|
| entrée | liste des lumières visibles, leurs réglages d'ombre | scène, éclairage | par frame | une boucle sur toutes les lumières |
| entrée | primitives qui projettent, leur interaction avec chaque lumière | scène | par frame et par lumière | invalide les caches |
| entrée | profondeur, G-buffer, vitesse | passe de base | par frame | pour la projection, le brouillard, le flou |
| entrée | composants de ciel, nuages, brouillard | jeu, éditeur | au changement, relu par frame | la version de l'atmosphère |
| entrée | réglages d'image de la vue, volumes de post-traitement, caméra | jeu | par frame | mélange pondéré |
| sortie | masque d'ombre par lumière | éclairage direct | par frame | écran à pleine résolution |
| sortie | ombres lues par le brouillard, le ciel, les nuages, les translucides | brouillard, ciel | par frame | cascades ou pages |
| sortie | luminance du ciel : table de vue, perspective aérienne, ciel lointain, capture | éclairage, indirect | par frame | dépend du soleil |
| sortie | couleur de scène avec nuages, ciel, brouillard | TSR, post-traitement | par frame | avant tonalité |
| sortie | exposition (valeur relue par le processeur) | pré-exposition de l'éclairage, historiques | par frame, en retard | copie asynchrone ; l'exposition finale n'a pas ce retard |
| sortie | image encodée pour l'écran | présentation | par frame | SDR ou HDR |

Le contrat à offrir : un masque d'ombre par lumière lisible par l'éclairage, le brouillard et les translucides ; un ciel qui donne sa luminance à l'indirect ; une couleur de scène avant tonalité en grande plage ; une exposition connue **avant** l'éclairage de la frame.

## 6. Modèle d'exécution

- **Thread de rendu.** Création des ombres (boucle sur les lumières, tâches parallèles pour la collecte et le culling des primitives par ombre), tri des lumières, construction du graphe. L'ordre est celui d'une grande fonction, avec des options mutuellement exclusives (ombres précoces en rendu direct, ciel avant ou après les ombres).
- **GPU.** Profondeurs d'ombre (rendu parallèle activé par défaut pour les ombres de scène entière, non parallèle pour les autres), tables du ciel (calcul, asynchrone **éteint** par défaut), nuages (calcul asynchrone **éteint**), table de couleurs et bloom (asynchrone **activé** par défaut), exposition (calcul, relecture).
- **Points de synchronisation.** Lecture de l'exposition par le processeur (pour la pré-exposition seulement) ; les tables du ciel produites avant les ombres ; le brouillard volumétrique qui attend les ombres ; les historiques extraits en fin de frame.
- **Parallèle.** Pré-passe en recouvrement avec les tables du ciel ; table de couleurs, bloom et nuages en calcul asynchrone possible ; création des ombres en tâches.
- **Plusieurs vues** (écran partagé, captures de scène) : chaque vue refait ses tables de ciel, son brouillard, son exposition ; les ombres de scène entière sont **partagées** quand elles le peuvent (ponctuelles : la vue où la lumière est la plus grande à l'écran ; cascades : par vue).

## 7. Mémoire

- **Atlas d'ombre classique** : un atlas 2D dont le côté vaut au plus le plafond de qualité (4 096 texels au maximum livré) et des cubes de cinq tailles pour les ponctuelles. **Profondeur 16 bits** (4 096² texels = 32 Mo ; un cube de 1 024 de côté = 12 Mo, six faces). Allocation à chaque frame sauf conservation du cache (150 Mo).
- **Cache CSM** (si activé) : une carte par cascade et par lumière, plus une bitmap des sujets statiques par primitive de la scène.
- **Tables du ciel** : transmittance, diffusion, vue du ciel, perspective aérienne, ciel lointain : petites (le volume de perspective aérienne fait 32 × 32 × 16 cellules de 8 octets en demi-flottants, soit environ 130 Ko, ou 260 Ko si les tables sont en 32 bits ; calcul à partir des tailles lues), par vue pour la vue du ciel et la perspective aérienne. **Capture temps réel de la lumière du ciel** : deux cubes filtrés (double tampon) plus un cube brut, à 128 de côté et sur tous les niveaux de réduction (quelques Mo au total, calcul d'ordre de grandeur) ; **captures de reflets** : un tableau de cubes (341 au plus) à 128 de côté en demi-flottants quatre canaux, soit environ 1 Mo par cube avec ses niveaux de réduction (calcul à partir du format).
- **Nuages** : tampon de reconstruction (demi-résolution) et de tracé, deux exemplaires (courant et précédent), plus carte d'ombre et occlusion du ciel (2 048 au plus chacune) et cible de profondeur.
- **Brouillard volumétrique** : grille 3D (largeur et hauteur de l'écran divisées par 16, 8 ou 4 ; 64 à 128 tranches), chaque cellule est un demi-flottant à quatre canaux (8 octets) ; trois à cinq volumes par vue (attributs, diffusion qui sert d'historique, intégré, et selon les options émission et lumières ombrées à part), soit de l'ordre de 33 Mo par volume pour 1 920 × 1 080 à 8 px et 128 tranches (calcul à partir du format lu).
- **Historiques de l'image** : exposition (tampon de quelques vecteurs, plusieurs exemplaires, tampons de relecture), table de couleurs, TSR (voir `upscaling-temporel`), nuages, brouillard.
- **Résolution dynamique** : les cibles de translucidité peuvent être dimensionnées sur la fraction courante.

## 8. Invariants

- **INV-1.** Une lumière sans ombre active ne crée aucune ombre ni aucune passe d'ombre.
- **INV-2.** Une ombre de scène entière dont l'opacité est sous 1/256 n'est pas créée.
- **INV-3.** Les résolutions d'ombre de scène entière sont des puissances de deux, moins la bordure.
- **INV-4.** Avec les ombres virtuelles actives, aucune cascade classique n'est créée pour la lumière directionnelle, hors cascade par champ de distance.
- **INV-5.** Les deux tables de l'atmosphère (transmittance, diffusion multiple) ne dépendent que de la version de l'état de l'atmosphère.
- **INV-6.** Au plus deux lumières d'atmosphère par scène.
- **INV-7.** Les nuages ne tracent jamais plus de 1/16 des pixels d'une image dans le mode par défaut.
- **INV-8.** La translucidité est triée par objet, jamais par pixel, hors l'option de pixels triés.
- **INV-9.** La valeur d'exposition connue du processeur pour pré-exposer l'éclairage de la frame N a plusieurs images de retard ; l'exposition finale appliquée à l'image N est celle de la frame N, calculée sur le GPU.
- **INV-10.** La table de couleurs n'est refaite que si un réglage ou la qualité a changé.

## 9. Cas limites et pièges

- **CL-1. Plus d'une lumière directionnelle.** Une seule porte les cascades (ou une seule est « forward » pour les translucides, le brouillard et l'eau) ; l'éditeur avertit, le jeu non (voir `renderer-shading-et-eclairage`).
- **CL-2. Cache de cascades annoncé actif.** L'aide du réglage dit « activé par défaut » ; le code l'éteint. Quiconque se fie à l'aide paie la redessin de chaque frame.
- **CL-3. Statique qui change.** Un seul ajout ou retrait de décor statique qui projette jette tout le cache d'une lumière, même s'il est loin de la zone éclairée.
- **CL-4. Ciel avant ombres.** La table de vue du ciel est produite avant que les ombres classiques de la frame ne soient rendues : l'ombre du soleil qu'elle échantillonne est celle de la frame précédente (absente à la toute première frame).
- **CL-5. Chaque cascade a la même taille.** La première tranche est très dense, la dernière très étirée ; l'exposant les rééquilibre mais ne change pas le nombre de texels.
- **CL-6. Tables de ciel par vue.** Un écran partagé ou une capture de scène triple le coût des tables, sans partage.
- **CL-7. Perspective aérienne limitée.** Au-delà de 96 km on réutilise la dernière tranche ; les tranches valent 12 km (niveau d'effets 0), 6 km (niveaux 1 à 3, défaut du code) ou 3 km (cinéma). Un monde miniature ou un monde immense trahit donc la résolution du volume (bandes) ; le début à 100 m laisse le proche sans voile. Rien n'adapte la profondeur du volume à la taille du monde ou à la visibilité.
- **CL-8. Brouillard et atmosphère se superposent.** Les deux voilent le lointain ; le facteur de contribution est à régler à la main, faute de quoi le lointain est compté deux fois.
- **CL-9. Nuages sur translucides.** Absents sauf en mode plein ; un translucide devant un nuage le montre à travers lui sans voile.
- **CL-10. Nuages rapides ou caméra qui tourne.** La reconstruction par historique laisse des traînées ; la coupure de désocclusion n'agit qu'au-delà de 5 km.
- **CL-11. Pré-exposition en retard.** Un saut de lumière (entrée dans un tunnel) laisse plusieurs images avec une pré-exposition périmée : l'image finale reste correctement exposée (la tonalité divise par la même valeur), mais la marge de plage des demi-flottants est réduite ; l'adaptation de l'exposition est lissée (montée 3, descente 1, linéaire puis exponentielle).
- **CL-12. Aides de réglage fausses.** Plusieurs réglages disent l'inverse de leur valeur : cache des cascades (aide : actif ; code : éteint), qualité et lissage des reflets d'écran, plage de luminance étendue (aide : valeur d'origine ; code : éteinte, mais les modèles de projet l'allument), **version d'ACES** (aide : 1.3 ; code : 2). Lire la valeur qui prend effet, pas l'aide.
- **CL-13. Une plateforme sans ombres virtuelles.** Elle retombe sur les cascades classiques avec, en cumul, la boucle CPU par lumière et par primitive.
- **CL-14. Tonalité HDR figée à 1 000 ou 2 000 nits.** Un écran dont la crête est autre ne voit que l'un des deux préréglages.
- **CL-15. Flou de mouvement à 30 images par seconde cibles.** À 120 images par seconde la vitesse est multipliée par 4 : le flou paraît exagéré si l'on s'attend à un obturateur physique.
- **CL-16. Ombre des nuages au sol.** Un rayon de 150 km autour de la caméra rendu dans au plus 2 048 texels donne des texels de l'ordre de 150 m : l'ombre d'un nuage est floue et ne peut pas porter de détail fin sans réduire le rayon.
- **CL-17. Filtrage identique dans toutes les tranches.** Le noyau de filtrage est de taille fixe en texels (5 × 5 au plus) ; la pénombre croît en monde avec la distance de la tranche. Le calcul d'ajustement du noyau par tranche existe mais n'est jamais lu : il ne faut pas croire que la pénombre se raccorde d'une tranche à l'autre.
- **CL-18. Teinte du soleil identique partout.** La couleur de coucher du soleil est une valeur unique par scène (calculée depuis un point à 500 m au-dessus de la planète) : un sommet et une vallée ont la même teinte, sauf si l'option par pixel est active. La table de vue du ciel, elle, suit la vue.
- **CL-19. Ombre des translucides en niveaux de gris.** La carte d'opacité de Fourier ne porte pas de teinte : un vitrail ne colore pas son ombre.
- **CL-20. Dernier nuage gagne.** Ajouter un second composant de nuages remplace silencieusement le premier à l'écran.

## 10. Coûts observés

Constats de lecture, pas mesures.

| Coût | Nature | Quand | Passe à l'échelle avec |
|------|--------|-------|------------------------|
| Création des ombres | CPU : boucle par lumière puis par primitive, culling par ombre et par vue | chaque frame | lumières × primitives × cascades × vues |
| Rendu des cascades | GPU : redessin des primitives qui projettent par cascade | chaque frame, cache éteint | cascades (jusqu'à 10) × primitives |
| Cubes de ponctuelles | GPU : six faces, une passe | chaque frame sauf cache | ponctuelles visibles |
| Copie du cache statique | GPU : recopie de la carte avant d'ajouter les mobiles | chaque frame | lumières en cache |
| Projection des ombres | GPU : un passage plein écran par lumière avec permutation par qualité | chaque frame | lumières × pixels éclairés |
| Ombres de contact | GPU : rayon à l'écran par lumière qui l'active | chaque frame | pixels × lumières à contact |
| Tables du ciel de vue | GPU : calcul par vue sans condition | chaque frame | vues |
| Capture temps réel du ciel | GPU : 12 tranches de temps, 2 faces ciel+nuages par frame | chaque frame si active | résolution du cube |
| Nuages | GPU : marche jusqu'à 768 pas sur 1/16 des pixels, reconstruction, carte d'ombre, occlusion | chaque frame | pixels / 16 × pas × complexité de la matière |
| Brouillard volumétrique | GPU : grille complète, diffusion avec lumières, intégration | chaque frame | pixels / (cellule²) × tranches × lumières à ombre |
| Rayons de lumière | GPU : 3 passes de flou en demi-résolution | chaque frame | pixels / 4 |
| Translucidité | CPU (tri) puis GPU (recouvrement × boucle de lumières) | chaque frame | translucides, surface écran |
| Exposition | GPU : histogramme (64 cases) et calcul d'exposition ; copie vers le processeur pour la pré-exposition | chaque frame | pixels lus |
| Table de couleurs | GPU : calcul, mais saut si rien n'a changé | au changement | non |
| Bloom | GPU : 4 à 6 niveaux de réduction puis remontée | chaque frame | pixels |
| Flou de mouvement | GPU : aplatissement des vitesses, balayage ou dispersion | chaque frame si actif | pixels × longueur |
| Profondeur de champ | GPU : collecte et dispersion | chaque frame si active | pixels × anneaux |

## 11. Défauts identifiés

| Id | Défaut | Mécanisme en cause | Conséquence | Réf. D1–D16 | Gravité |
|----|--------|--------------------|-------------|:---:|:---:|
| `IMG-F1` | Les ombres classiques se préparent par une boucle CPU par lumière et par primitive | pour chaque lumière visible, collecte des primitives qui projettent, culling par ombre et par vue, interactions de chaque objet mobile | coût CPU qui croît avec lumières × objets × cascades × vues ; aucune scène de milliers de lumières à ombre | D7 | haute |
| `IMG-F2` | Le soleil est redessiné chaque frame même immobile | cache des cascades éteint dans le code et inactif avec les ombres virtuelles ; invalidation par lumière entière pour les lumières locales | un soleil, des décors et une caméra immobiles coûtent la même chose qu'un monde animé | D16 | haute |
| `IMG-F3` | Les tables du ciel dépendantes de la vue sont recalculées chaque frame | vue du ciel, perspective aérienne et ciel lointain refaits sans test de changement ; capture temps réel qui boucle sans saut | un ciel immobile coûte ; le coût se multiplie par les vues | D16 | moyenne |
| `IMG-F4` | Les nuages ne peuvent pas être gratuits quand rien ne bouge, et rien ne les met à l'échelle | 1/16 des pixels tracés chaque frame, carte d'ombre et occlusion du ciel refaites ; aucune valeur de qualité livrée par niveau | même coût sur une machine modeste ou puissante ; traînées sur nuages rapides | D16 | haute |
| `IMG-F5` | Le brouillard volumétrique est recalculé en entier chaque frame | grille 3D complète avec diffusion et historique de poids 0,9 | coût fixe même immobile ; brouillard qui scintille si l'historique est rejeté | D16 | moyenne |
| `IMG-F6` | Permutations de shaders par qualité, par type de lumière et par option | cinq niveaux de filtrage déclarés (quatre noyaux distincts : 4 et 5 sont identiques pour les cascades) × directionnelle ou volume × sous-pixel ; options du ciel (lumière d'atmosphère double, ombre, nuages) en permutations | explosion de variantes, compilations tardives | D6 | moyenne |
| `IMG-F7` | Le ciel est limité à une atmosphère, une couche de nuages, deux lumières d'atmosphère | un seul composant de nuages (le dernier activé gagne, les autres sont ignorés sans message) et d'atmosphère par scène ; ni lune ni étoiles dans le système (passe de maillages de ciel à la place) | un monde à plusieurs couches de nuages, une planète à deux soleils ou une nuit étoilée demandent des détours | hors liste | moyenne |
| `IMG-F8` | La perspective aérienne est un petit volume à tranches de 3 à 12 km | 32 × 32 × 8 à 32 tranches sur 96 km (16 par défaut, soit 6 km), 1 à 8 échantillons par tranche selon le niveau, début à 100 m par défaut ; rien ne l'adapte à la taille du monde | bandes et manque de voile au proche ; réglage manuel pour un monde petit ou grand | hors liste | moyenne |
| `IMG-F9` | Atmosphère et brouillard de hauteur se superposent sans arbitre | deux voiles calculés séparément, un facteur de contribution manuel | lointain compté deux fois, ou raccord visible | hors liste | moyenne |
| `IMG-F10` | La transparence est triée par objet et éclairée au rabais | tri par centre de sphère, sans tri par pixel par défaut ; volume d'éclairage de basse résolution ; pas de profondeur ni de vitesse par défaut | surfaces qui se croisent mal triées ; ombres grossières ; fantômes avec le temporel | hors liste | moyenne |
| `IMG-F11` | Le nombre de lumières à ombre n'est pas plafonné | aucun budget global de lumières à ombre ; plafond de mémoire de cache et budget de mises à jour désactivé (illimité) | coût GPU et mémoire imprévisibles à mesure que les lumières augmentent | hors liste | haute |
| `IMG-F12` | La pré-exposition est lue du GPU avec un retard de plusieurs images | copie asynchrone vers le processeur (jusqu'à 4 en attente) ; l'exposition finale, elle, est celle de la frame courante | aucune erreur d'exposition visible ; seulement une marge de plage réduite lors d'un saut de lumière, des historiques à rééchelonner et un point de synchronisation avec le processeur | hors liste | basse |
| `IMG-F13` | Le flou de mouvement n'est pas un obturateur | vitesse remise à l'échelle sur un temps d'image cible de 30 Hz ; amplitude 0,5, maximum 5 % | flou indépendant de la cadence, éloigné de la physique d'une caméra | hors liste | basse |
| `IMG-F14` | Les crêtes d'écran HDR sont figées à deux valeurs | préréglages à 1 000 et 2 000 nits dans un choix entier de périphérique | écran de crête différente mal adapté ; interface au blanc de l'image | hors liste | moyenne |
| `IMG-F15` | Des textes d'aide de réglage disent l'inverse du code | cache des cascades, qualité et lissage des reflets d'écran, plage de luminance étendue, version d'ACES | réglages mal compris, mesure faussée | hors liste | basse |
| `IMG-F16` | Les ombres douces classiques sont un flou uniforme | noyau de pourcentage le plus proche de taille fixe en texels (5 × 5 au plus), carré du résultat, **aucun ajustement par tranche** (le calcul existe mais n'est pas lu) ; pénombre physique par distance à la source seulement dans les chemins virtuel et par champ de distance, et dans un filtrage expérimental éteint | pénombre qui dépend de la résolution et de la tranche, pas de la source | hors liste | moyenne |
| `IMG-F17` | Sept chemins d'ombre coexistent avec des exclusions éparpillées | cascades, cartes locales, ombres par objet, pré-ombres, champ de distance, capsules, contact, virtuelles ; règles d'exclusion dans les boucles de création | maintenance difficile, comportements surprenants à la bascule | hors liste | moyenne |
| `IMG-F18` | Les rayons de lumière à l'écran sont faux hors champ | flou radial en espace écran depuis la source | rayons qui disparaissent quand le soleil quitte l'écran ; double emploi avec le brouillard volumétrique | hors liste | basse |

## 12. Comportements discutables à ne pas reproduire

- **Un choix global d'ombres pour tout le projet** : tout ou rien, sans chemin par lumière ou par distance.
- **Le réglage de distance du soleil et le nombre de cascades** comme art-direction manuelle (distance, exposant, fraction de fondu) : la qualité dépend de réglages à ajuster à la main par scène.
- **Résolution identique pour chaque cascade**, au lieu de suivre la densité visée.
- **Le cache d'ombre du soleil comme option rarement activée**, avec une aide fausse.
- **Le tri par objet** comme seul vrai ordre, la transparence sans ordre étant optionnelle et réglée au niveau du projet.
- **Des tables de ciel à chaque vue chaque frame** : héritage d'un ciel conçu pour un soleil qui bouge toujours.
- **Un seul nuage par scène** sans chemin de qualité livré.
- **La pré-exposition relue par le processeur** avec retard, alors que l'exposition finale se calcule déjà sur le GPU : la copie sert seulement à garder les demi-flottants dans leur plage.
- **Deux crêtes HDR figées** : conséquence d'un choix d'énumération, pas d'une contrainte matérielle.
- **Le flou radial écran pour les rayons de lumière**, conservé pour la compatibilité.
- **Des aides de réglage qui contredisent la valeur**.

## 13. Ce que l'app de référence fait bien : la barre à dépasser

- **Une loi de cascades réglable avec un fondu entre tranches** et un fondu de bord : pas de coupure visible, un réglage compréhensible par l'artiste.
- **Un cache d'ombre de lumière locale séparant statique et mobile**, avec un plafond mémoire, une garde contre les va-et-vient de résolution et une expiration.
- **Des ombres lointaines par champ de distance** : un soleil qui projette à 500 m sans carte géante.
- **Une atmosphère à petites tables** : transmittance et diffusion multiple presque gratuites quand l'atmosphère ne change pas, vue du ciel de 192 × 104, perspective aérienne par volume ; ozone inclus ; lumière du soleil teintée par la transmittance.
- **Des nuages à historique** : 1/16 des pixels par image, remontée bilatérale, carte d'ombre au sol, occlusion du ciel, une matière décrit la densité.
- **Un brouillard volumétrique qui reçoit les ombres et les lumières locales**, avec historique et supersampling sur historique manquant, et des volumes locaux culled par tuiles.
- **Une chaîne de post-traitement en séquence configurable** avec points d'extension, des extensions de vue, et une table de couleurs recalculée seulement au changement.
- **Un flou de mouvement par tuiles** et une profondeur de champ physique (diaphragme, ouverture, capteur) avec dispersion des points brillants.
- **Un système d'exposition complet** : histogramme, exposition locale, exposition manuelle, compensation par courbe, pré-exposition de l'éclairage.
- **Une sortie HDR** sur Mac par la couche d'étendue dynamique, avec tonalité ACES.
- **Des niveaux de qualité** documentés dans la configuration livrée, pour les ombres, le post-traitement et le brouillard.

## 14. Exigences et questions pour le design

### Exigences

- **EX-1.** Toute lumière visible peut porter une ombre ; le **coût** de l'ensemble est plafonné par un budget lisible et réglable, avec repli ordonné (résolution, fréquence, méthode).
- **EX-2.** La création des ombres ne fait aucune boucle CPU par primitive : visibilité, culling et dessins des vues d'ombre sont pilotés par le GPU (D7).
- **EX-3.** Soleil, décor et caméra immobiles : **aucune passe d'ombre n'est enregistrée** et le masque est relu ; un seul décor qui change n'invalide que sa région (D16).
- **EX-4.** Le cache des lumières locales sépare statique et mobile, a un plafond mémoire, une garde contre le va-et-vient de résolution et une expiration.
- **EX-5.** Les cascades du soleil sont réglables (distance, nombre, exposant, fondu) avec des **valeurs par défaut par niveau de rendu** ; chaque tranche vise une densité de texels cible, pas une taille unique.
- **EX-6.** Une seule question de visibilité alimente surfaces, brouillard, nuages, translucides, ciel : même source d'ombre partout.
- **EX-7.** Le choix de la méthode d'ombre est **par lumière et par distance** ; un changement en cours de jeu ne reconstruit rien d'autre que ce qui change, sans hoquet visible.
- **EX-8.** Les ombres de contact sont un repli de coût plafonné au-delà du budget d'ombres, jamais une option oubliée.
- **EX-9.** L'atmosphère recalcule ses tables **seulement** quand ses paramètres ou le soleil au-delà d'un seuil réglable changent ; vue du ciel et perspective aérienne ne sont refaites que si le soleil, l'altitude de la caméra ou l'atmosphère bougent (D16).
- **EX-10.** La perspective aérienne suit la caméra (profondeur et tranches adaptées à la taille du monde ; l'app de référence fixe 96 km et 8 à 32 tranches selon le niveau) et s'accorde avec le brouillard de hauteur : un seul arbitre du voile lointain.
- **EX-11.** Les nuages ont des **valeurs de qualité par niveau de rendu** (résolution du tracé, pas, couches), un historique rejeté quand la vitesse apparente est trop grande, une ombre au sol, et plusieurs couches possibles.
- **EX-12.** Le brouillard volumétrique reçoit les ombres et les lumières locales, réutilise son historique, et n'est pas recalculé quand rien ne change ; les rayons de lumière viennent de lui.
- **EX-13.** La transparence offre un **ordre indépendant des objets** (ou un repli prêt) activé d'office, sans coût quand rien n'est transparent ; elle écrit un masque de réactivité et un vecteur de mouvement pour l'agrandisseur.
- **EX-14.** Les ombres et le brouillard sont lisibles par les translucides à pleine qualité, pas par un volume grossier seul.
- **EX-15.** L'exposition finale est calculée **sur le GPU dans la frame courante** (l'app de référence le fait déjà ainsi) ; la **pré-exposition** de l'éclairage doit aussi être connue **dans la même frame, sans copie vers le processeur** et sans retard sur les historiques ; un banc de saut de lumière mesure le pompage et la marge de plage.
- **EX-16.** La chaîne finale est en grande plage de bout en bout jusqu'à l'écran, avec une crête **lue de l'écran**, un blanc de papier réglable, et une table de couleurs recalculée seulement quand elle change.
- **EX-17.** Le flou de mouvement et la profondeur de champ sont des modules éteints par défaut, **coût nul éteints**, et sont physiques (obturateur, ouverture) en mode d'accumulation.
- **EX-18.** Chaque réglage de ces systèmes a un défaut par niveau de rendu, une valeur lisible et modifiable par commande, et une description exacte (jamais une aide qui contredit la valeur).
- **EX-19.** Les passes sont déclarées au graphe de rendu, sans barrière écrite à la main, sans allocation par frame, et sans compilation de pipeline au runtime.
- **EX-20.** Chaque matériau déclare comment il projette son ombre (complète, simplifiée, rien) et si le brouillard, les nuages et l'atmosphère l'éclairent.

### Questions

- **Q-1.** Quel budget d'ombres plafonne le coût : par nombre de lumières, par temps GPU, par mémoire ? Comment se replie-t-il ?
- **Q-2.** Combien de méthodes d'ombre le moteur offre-t-il, et comment une lumière change-t-elle de méthode sans saut visible ?
- **Q-3.** Quelle résolution de texels par pixel vise-t-on par tranche, plutôt qu'une taille unique ?
- **Q-4.** L'ombre du soleil mobile est-elle rafraîchie en roulement ? Avec quelle quantification de direction ?
- **Q-5.** Comment partager entre vues (écran partagé, captures) les tables du ciel, le brouillard et les ombres ?
- **Q-6.** Quel seuil de changement du soleil déclenche le recalcul de la vue du ciel et de la capture de la lumière du ciel ?
- **Q-7.** Combien de couches de nuages et quelle représentation du volume (2,5D, voxels, champ de distance) ?
- **Q-8.** Comment règle-t-on l'accord entre l'atmosphère, la perspective aérienne et le brouillard de hauteur pour qu'il n'y ait qu'un voile ?
- **Q-9.** Quelle transparence sans ordre en chemin principal, quel repli, et ce choix tient-il avec la lecture du brevet par le conseil ?
- **Q-10.** L'exposition peut-elle être connue avant l'éclairage de la frame sans lecture CPU, et comment limiter le pompage ?
- **Q-11.** La profondeur de champ et le flou de mouvement sont-ils placés avant ou après l'agrandisseur temporel ?
- **Q-12.** Quel espace de couleur et quelle courbe de tonalité de base, et comment s'adapter à la crête lue de l'écran ?
- **Q-13.** Quelle est la part de la lumière indirecte « sans rayons » que le ciel alimente, et quand la capture du ciel est-elle rafraîchie ?
- **Q-14.** Quel éclairage précalculé reste, pour le web et les appareils modestes, et comment est-il intégré aux ombres ?

## 15. Limites de cette spec

**Lu en profondeur (code et shaders).** La création des ombres de scène entière et des cascades (boucle par lumière, résolutions, fondus, répartition, cache et ses invalidations), la loi de découpe, **la projection et le filtrage des ombres (shader de projection, noyaux, biais, rampe douce, mise au carré, netteté, cubes)**, le format de profondeur des cartes (16 bits), la carte d'opacité de Fourier des translucides, les ombres de contact (deux méthodes), le choix entre ombres virtuelles et classiques, les paramètres du ciel et ses tables (tailles, nombre d'échantillons par niveau de qualité, somme de contrôle de version, teinte du soleil, intégration de la diffusion et sélection des échantillons), la capture temps réel de la lumière du ciel (cycle de 12 états), les paramètres, les modes et l'éclairage de la marche des nuages, les réglages de brouillard (hauteur, volumétrique : formats, répartition, sources d'éclairage ambiant ; application aux translucides), le volume d'éclairage des translucides, la séquence de post-traitement, l'ordre dans la tonalité, la table de couleurs et ce qui l'invalide, l'exposition (histogramme, valeurs, pré-exposition et relecture, exposition locale), le flou de mouvement (échelle et équivalence en obturateur), le bloom gaussien (étages, tailles, teintes), la chaîne de profondeur de champ (étapes et réglages), la sortie HDR sur Mac, les niveaux de qualité livrés, l'éclairage précalculé (formats et réglages), les captures de reflets et plans de réflexion (réglages), l'occlusion ambiante (étapes et destination).

**Lu en surface ou non lu (restes réels) :**
- [à vérifier : formules non lues, car inutiles pour décrire le comportement ; à relire seulement si un design veut les égaler] les **formules internes** de certains shaders : la diffusion multiple du ciel (seulement sa structure : une table de 32 × 32 et des échantillons), le noyau du bloom par FFT, l'algorithme exact de la fusion d'exposition locale, les fonctions de courbe de film et d'ACES 2 (leurs paramètres sont lus, pas leurs formules), la boucle intérieure de la collecte de profondeur de champ et sa loi de répartition des anneaux, le balayage par tuiles de la seconde méthode d'ombre de contact (réglages lus, pas la boucle) ;
- les **cheveux**, l'eau à couche unique, le rendu stéréo et le chemin mobile (hors cible) ;
- [à vérifier : aucune matière de ciel d'exemple n'a été ouverte ; les fichiers de matière sont des données binaires illisibles hors éditeur] les **matières de ciel** : ce sont des matières posées par le créateur (étoiles, lune, nuages de fond) ; le moteur ne les fournit pas, la lecture montre seulement la passe qui les dessine ; les textures de départ des nuages et les matières d'exemple de nuages ne sont pas lues ;
- la **météo** (pluie, neige, surfaces mouillées) : portée hors de ces systèmes (particules, matières), non lue ici ;
- ce que voit le joueur à un changement de méthode d'ombre : aucun lancement de l'app de référence (DEC-068) n'a été fait ;
- [à vérifier : décodage et cuisson non lus] les **cartes de lumière** : formats et coefficients lus, mais pas le shader de décodage ni la cuisson (hors périmètre : outil de cuisson hors ligne) ;
- l'**éclairage global à l'écran** (SSGI) : tous ses réglages sont obsolètes dans cette version ; non détaillé.

**Points tranchés par la seconde relecture** (ils ne portent plus `[à vérifier]`) : ce qui incrémente la version de l'atmosphère (somme de contrôle des paramètres du milieu, sans le soleil ni la caméra) ; le point où la teinte du soleil est calculée (processeur, une fois par image et par scène, 15 pas) ; le composant de nuages unique (limite dure : le dernier activé gagne) ; le brouillard de hauteur sur les translucides (calcul dans le shader de chaque matière, par sommet ou par pixel, avec lecture du volume volumétrique) ; la taille du volume d'éclairage des translucides (deux cascades, 24 à 64 cellules par côté) ; le choix de la plage de luminance étendue (faux dans le code, vrai dans les modèles de projet) ; l'angle d'obturateur du flou de mouvement (quantité 1 = 180° à 30 Hz, défaut 0,5 = 90°) ; l'occlusion ambiante (indirect seulement) ; la profondeur des cartes d'ombre (16 bits) ; le format des cellules de brouillard volumétrique (demi-flottants à quatre canaux) ; l'encodage des deux surfaces d'ombre des translucides (carte d'opacité de Fourier) ; la capture temps réel du ciel (cycle, déclencheurs, aucune condition de changement).

**Corrections apportées par cette relecture** (affirmations fausses de la version précédente, corrigées partout où elles apparaissaient) : le noyau de filtrage n'est **pas** ajusté par tranche ; la profondeur des cartes n'est **pas** 32 bits ; l'exposition finale n'a **pas** de retard (seule la pré-exposition en a) ; la teinte du soleil n'est **pas** calculée par vue ; la perspective aérienne n'a **pas** toujours 16 tranches de 6 km (8 à 32 selon le niveau d'effets) ; les rectangles utilisent un cube comme les ponctuelles ; le grain n'est pas seulement une séquence de 97 images (un grain de quantification s'ajoute) ; la capture temps réel est un cycle de 16 frames, non « 12 tranches de temps » seules.

**Chiffres.** Toutes les valeurs numériques sont des défauts du code ou de la configuration livrée de qualité ; **aucune mesure** n'a été faite.

**Manques annoncés ailleurs, comblés ici :** `ombres-virtuelles` § 15 (bascule entre ombres virtuelles et autres méthodes : section 4.11) ; `renderer-shading-et-eclairage` § 15 (ombres classiques, ciel, brouillard, transparence, post-traitement : sections 4.2 à 4.9, en partie) ; `illumination-globale` § 15 (lumière indirecte sans l'éclairage global de l'app de référence : survol en 4.12, peu profond).

**Dépend d'autres specs** : `ombres-virtuelles`, `illumination-globale`, `renderer-shading-et-eclairage`, `upscaling-temporel`, `render-graph`, `rhi` (formats de profondeur, sortie HDR), `shaders-et-pipelines`, `presentation-et-latence` (sortie).

## 16. Actions et états pilotables

Règle : `docs/regles/09-tout-pilotable.md`. Dans l'app de référence presque tout passe par des variables de console, des propriétés d'éditeur et des fonctions de script ; aucune API distante propre au rendu n'a été lue. Les valeurs figées sont signalées.

| Action ou état | Nature | Canal dans l'app de référence | Pilotable sans interface graphique ? | Remarque |
|----------------|--------|---------------|:---:|----------|
| Choisir la méthode d'ombre du projet | réglage | éditeur (réglage de projet), console | partiel | lu à la création de chaque lumière |
| Distance d'ombre, nombre de cascades, exposant, fondu d'une lumière | réglage | éditeur, script | oui par script | défauts du composant |
| Niveau de qualité d'ombre (résolution, cascades, distance, filtrage) | réglage | console, fichiers de qualité | oui | cinq niveaux livrés |
| Biais, pente, netteté, échelle de résolution d'une lumière | réglage | éditeur, script | oui par script | biais par type en console |
| Longueur et intensité des ombres de contact | réglage | éditeur, console | oui | longueur 0 = éteint |
| Activer le cache des cascades | réglage | console | oui | aide fausse |
| Plafond mémoire et budget de mises à jour du cache d'ombres | réglage | console | oui | 150 Mo ; illimité |
| Visualiser les ombres (cascades, cache, atlas) | lecture | console, modes de vue | partiel | l'interface en est le client principal |
| Position, couleur, disque du soleil / de la lune | réglage | éditeur, script | oui par script | via la lumière directionnelle |
| Paramètres de l'atmosphère (planète, Rayleigh, Mie, ozone, albédo, début de perspective aérienne) | réglage | éditeur, script | oui par script | défauts de la Terre |
| Résolution et échantillons des tables du ciel (vue du ciel, tranches et échantillons de la perspective aérienne) | réglage | console, configuration de qualité | oui | valeurs par niveau d'effets dans la configuration livrée |
| Teinte du soleil par la transmittance : par scène (défaut) ou par pixel | réglage | éditeur (par lumière) | oui par script | |
| Angle minimal d'élévation du soleil pour la teinte | réglage | éditeur | oui par script | −90° |
| Méthode d'ombre de contact (jitter ou balayage) | réglage | console | oui | |
| Version d'ACES | réglage | console | oui | aide fausse |
| Plage de luminance étendue | réglage | console, réglage de projet | partiel | faux dans le code, vrai dans les modèles de projet |
| Désactiver le versionnement des tables | réglage | console | oui | |
| Capture temps réel du ciel, nombre de faces par frame | réglage | éditeur, console | oui | éteint par défaut |
| Couche, hauteur, distance, échelles d'échantillons des nuages | réglage | éditeur, script | oui par script | un seul composant |
| Mode de la cible volumétrique, échelle, remontée | réglage | console | oui | aucune valeur par niveau livrée |
| Cartes d'ombre et d'occlusion des nuages (résolution, échantillons) | réglage | console | oui | |
| Brouillard de hauteur : densité, chute, couleur, distance, deuxième couche | réglage | éditeur, script | oui par script | |
| Brouillard volumétrique : taille de cellule, tranches, historique, distance | réglage | console, composant | oui | |
| Volumes de brouillard locaux | réglage | éditeur | partiel | culling par tuiles réglable |
| Rayons de lumière : qualité, passes, facteur de réduction | réglage | console | oui | |
| Tri de translucides, priorité, résolution de la translucidité séparée | réglage | éditeur, console | oui | |
| Transparence sans ordre : activation, couches, seuil | réglage | projet, console | partiel | l'activation est un réglage de projet |
| Exposition : méthode, bornes, vitesses, biais, compensation | réglage | volumes, caméra, console, script | oui | plage étendue : aide fausse |
| Exposition locale, bloom, éclats, vignette, grain, franges | réglage | volumes, caméra, console | oui | |
| Profondeur de champ (focale, ouverture, capteur) | réglage | volumes, caméra, script | oui | éteinte par défaut |
| Flou de mouvement : quantité, maximum, cadence cible | réglage | volumes, console | oui | cible 30 |
| Table de couleurs : balance, courbe, grading | réglage | volumes, console | oui | recalcul au changement |
| Périphérique de sortie (SDR, PQ, scRGB, linéaire) | réglage | console, éditeur | partiel | deux crêtes figées |
| Lire l'exposition mesurée | lecture | console, visualisation | partiel | la copie lisible par le processeur est en retard |
| Capturer l'image avant et après la chaîne finale | action | visualisation de tampon, capture d'écran | partiel | pas d'API de rendu distante lue |
| Passes de visualisation (HDR, exposition locale, mouvement, atmosphère, brouillard local) | lecture | console, éditeur | partiel | surtout via l'interface |

Valeurs figées dans le code, qu'aucun réglage ne change : le nombre de cases de l'histogramme d'exposition (64), les 15 pas de la teinte du soleil, les 4 copies d'exposition en attente, les 8 pas de l'ombre de contact par jitter et les 60 échantillons de la méthode par balayage, les six gaussiennes du bloom (tailles et teintes réglables, pas leur nombre), le nombre maximal de captures de reflets (341), le nombre de lumières d'atmosphère (2), la forme de la rampe douce de visibilité et la mise au carré du résultat des ombres, les harmoniques de la carte d'opacité de Fourier (3), et aussi : la bordure de 4 texels de chaque côté des cartes d'ombre, les cinq tailles de cubes d'ombre, les crêtes HDR à 1 000 et 2 000 nits, le nombre de tranches de temps de la capture du ciel (12), le nombre de mélanges de tables de couleurs (5), le facteur de réduction du masque d'ombre de contact (2), la taille de tuile du flou de mouvement (16 px) et le nombre d'échantillons des rayons de lumière (réglage en lecture seule).
