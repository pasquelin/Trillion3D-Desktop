# Spec — Ombres classiques, ciel, brouillard, transparence et image finale

| | |
|---|---|
| **Chantier** | P3 |
| **Statut** | BROUILLON |
| **Version de l'app de référence lue** | 5.8 |
| **Date** | 2026-12-05, relue et complétée le 2026-12-18 (ordre ciel/ombres et bascule des ombres vérifiés dans le source) |
| **Modules de l'app de référence parcourus** | Renderer, RenderCore, Engine (composants de lumière, de ciel, de nuages, de brouillard, réglages d'image), RHI Metal (sortie à grande plage), configuration livrée de qualité |
| **Design associé** | `docs/design/ombres.md`, `docs/design/ciel-et-atmosphere.md`, `docs/design/image-finale.md` (et `docs/design/lumiere-indirecte.md` pour ce que le ciel lui donne) |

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
7. Les profondeurs sont rendues dans l'atlas ; un biais de profondeur (code : 10, pente 3) est appliqué ; le biais est mis à l'échelle de la tranche (réglable de « par tranche » à « uniforme »).
8. À la projection, le masque d'ombre de la lumière est écrit à l'écran avec un noyau de filtrage dont la taille est ajustée par indice de tranche pour que la pénombre des tranches lointaines se raccorde à celle des proches. Cinq niveaux de qualité de filtrage existent, chacun une **permutation de shader**.

### 4.3 Les lumières locales, le cache et les objets mobiles

- **Résolution.** Pour un projecteur ou une ponctuelle : rayon à l'écran × texels par pixel (code : 1,27 pour ponctuelle et rect, 2,55 pour projecteur), clampé au plafond de qualité et multiplié par l'échelle de résolution de la lumière, puis **arrondi à la puissance de deux inférieure** pour que les changements de taille soient des doublements. Sous 64 texels l'ombre s'efface (exposant de fondu 0,25) ; sous 32 elle n'est plus créée ; sous 1/256 d'opacité elle est ignorée. Une ponctuelle utilise un cube rendu en une passe, avec cinq tailles possibles (la moitié du plafond, puis /2, /4, /8, et le minimum).
- **Cache.** Pour les projecteurs et ponctuelles mobiles, les profondeurs des primitives **statiques** sont conservées ; seules les primitives mobiles sont redessinées chaque frame, puis recopiées sur la carte (réglable). Plafond mémoire : **150 Mo** en tout. Un budget de mises à jour par frame existe (**illimité** par défaut) et ne vaut que pour les changements de résolution. Une garde empêche le va-et-vient de taille : réduire n'est accepté que si la taille désirée a chuté d'au moins la moitié de l'écart.
- **Invalidation.** Si **une primitive statique qui projette change d'interaction avec une lumière** (ajout, retrait, déplacement hors « souvent mobile »), **tout le cache de cette lumière** est jeté. Si la lumière bouge, il l'est aussi. Les entrées non utilisées sont expirées.
- **Cascades en cache.** Le cache des cascades existe, avec un défilement du contenu quand la caméra se déplace (réutilisation si le recouvrement dépasse 0,75), mais il est **éteint par défaut dans le code** (le texte d'aide du réglage annonce l'inverse), et il est **inactif quand les ombres virtuelles sont actives**.
- **Objets mobiles.** Un objet mobile éclairé par une lumière stationnaire peut avoir sa propre petite ombre (carte à 1,27 texel par pixel d'objet, minimum 32 texels), avec une **pré-ombre** pour le décor statique qui le surplombe (résolution multipliée par un facteur réglable, 0,5 par défaut ; volume étendu de 15 % ; mise en cache). Ces ombres sont des « interactions » mises à jour chaque frame pour chaque objet concerné. Elles ne sont **pas créées** avec les ombres virtuelles.
- **Translucides.** Un translucide qui projette une ombre le fait dans deux surfaces de profondeur à la moitié de la résolution de base [encodage des deux surfaces à vérifier].

### 4.4 Ombres de contact

Par lumière, une longueur (code : **0**, donc éteint), exprimée en espace monde ou en fraction de l'écran, et deux intensités (pour les surfaces qui projettent un contact, et pour celles qui n'en projettent pas). Un rayon court dans la profondeur de l'écran vers la lumière écrit un masque, par une des deux méthodes (jitter stochastique, ou une seconde méthode de balayage par tuiles dont le détail n'a pas été lu). Un mode d'intensité tient compte d'un drapeau par primitive, d'une approximation fondée sur la profondeur (fondu entre 16 m et 24 m par défaut) ou d'une valeur forcée. Le masque du chemin séparé est écrit à demi-résolution.

### 4.5 Ciel et atmosphère

1. **Tables à longue durée de vie.** La transmittance (256 × 64) et la diffusion multiple (32 × 32) ne sont recalculées que si la **version de l'état de l'atmosphère** change (rayon de planète, coefficients, densités) ; pas quand le soleil bouge, car la table de diffusion multiple est indexée par l'angle du soleil [à vérifier : le détail de la table et ce qui incrémente la version]. Le versionnement peut être coupé, et alors les tables sont refaites chaque frame.
2. **Tables rafraîchies à chaque frame.** Pour **chaque vue**, deux tables sont recalculées sans condition : la **vue du ciel** (192 × 104, 4 à 32 échantillons par rayon) et le **volume de perspective aérienne** (32 × 32 × 16 tranches sur **96 km**, 2 échantillons par tranche au plus ; chaque tranche vaut donc 6 km). Une petite table du **ciel lointain** (1 × 1, prise à 6 km d'altitude) sert la lumière du ciel. Des options d'échantillonnage les rendent sensibles à l'ombre du soleil (cascades ou ombres virtuelles) et à l'ombre ou à l'occlusion des nuages.
3. **Application.** Les pixels de profondeur lointaine lisent la table de vue du ciel. La perspective aérienne est appliquée aux opaques en lisant le volume (« application rapide », activée par défaut) ou en intégrant par pixel. Elle **commence à 100 m** par défaut (réglable), ce qui laisse le proche sans voile. La couleur de la lumière directe du soleil est teintée par la transmittance (une valeur par vue, ou par pixel sur option), ce qui lui donne sa couleur de coucher [à vérifier : le point où la valeur par vue est calculée].
4. **Paramètres du composant** (défauts du code, de la Terre) : planète 6 360 km, hauteur 60 km, albédo du sol 0,4 ; Rayleigh (échelle de hauteur 8 km) ; Mie (1,2 km, anisotropie 0,8) ; une couche d'absorption (ozone) en tente centrée à 25 km de largeur 15 km ; facteur de diffusion multiple 1 ; contribution du ciel au brouillard 1 ; disque solaire à couleur réglable.
5. **Deux lumières d'atmosphère** au plus (soleil et lune, ou deux soleils). Pas de phases de lune, pas de catalogue d'étoiles, pas de position astronomique dans ce système : ces éléments sont des matières de ciel posées par le créateur [à vérifier : pas de lecture de ces matières].
6. **Lumière du ciel.** Un composant de lumière du ciel donne l'ambiance : cube de 128 par défaut et harmoniques sphériques, soit capturés au cuit (statique), soit **en temps réel**. La capture en temps réel est **éteinte par défaut dans le code** ; allumée, elle est découpée en **12 tranches de temps**, avec 2 faces de ciel-plus-nuages par frame (réglable jusqu'à 6) et les nuages à demi-résolution ; la boucle s'exécute **sans condition de changement** [aucun saut lu].

### 4.6 Nuages volumétriques

1. **Un seul composant** : une couche entre **5 et 15 km** d'altitude (hauteur 10 km), décrite par une matière volumétrique (densité, albédo, émission) ; les distances de départ (350 km max) et de tracé (50 km) bornent la marche. Un seul composant de nuages est pris en compte par scène (constat : l'accès à l'information de nuages est au singulier ; à vérifier).
2. **Tracé à fraction de pixels.** Mode par défaut : reconstruction à **demi-résolution**, rayons envoyés sur **un pixel sur quatre de cette demi-résolution**, soit **1/16 des pixels de l'écran par image**, selon un motif 2 × 2 qui se complète en 4 images ; les pixels manquants viennent de l'**historique reprojeté**. Autres modes : reconstruction pleine avec tracé au demi, puis reconstruction pleine avec tracé au quart (motif 4 × 4 sur 16 images ; les nuages ne peuvent alors pas s'intercaler avec les maillages opaques), puis tracé plein pour les nuages sur translucides. Un facteur d'échelle du tampon n'existe que pour le troisième mode (tracé au quart). La remontée vers l'écran est bilatérale (mode par défaut), tenant compte de la profondeur. Pas de saut d'espace vide par défaut.
3. **Nombre de pas.** Jusqu'à 768 pas de vue (80 pour les réflexions ; 80 pour les rayons d'ombre de la vue et 24 pour ceux des réflexions ; 128 pour la carte d'ombre), le nombre croissant avec la distance jusqu'à un maximum atteint à 15 km ; échelles par composant.
4. **Ombres.** Une **carte d'ombre des nuages** (rayon de 150 km autour de la caméra par défaut ; résolution de base de 512 texels multipliée par une échelle, plafonnée à 2 048) est rendue pour la lumière d'atmosphère qui le demande ; elle sert aux opaques, au ciel et au brouillard. Son lissage temporel a un poids de 1 (aucun mélange avec l'historique) sauf la coupure de 10° de rotation de la lumière. Une carte d'**occlusion du ciel par les nuages** (2 048 texels, 10 échantillons) assombrit la lumière du ciel.
5. **Réflexions et capture.** Une version à moins d'échantillons sert les réflexions et la capture du ciel.
6. **Le brouillard** de hauteur est appliqué aux nuages tard (par défaut) ; les nuages sur translucides ne sont pris qu'en mode plein.
7. **Qualité.** Plusieurs réglages des nuages portent le drapeau de qualité, mais **la configuration livrée n'en fixe aucune valeur par niveau** : la qualité des nuages ne change pas avec le niveau d'effets.

### 4.7 Brouillard

- **Brouillard de hauteur.** Densité exponentielle décroissante (défauts : densité 0,02, chute 0,2 par unité de hauteur), une seconde couche (densité 0), opacité maximale 1, distance de départ 0, lobe directionnel (exposant 4, début à 100 m). Appliqué comme une passe plein écran après l'éclairage (borné par la profondeur) ; pour les translucides, dans leur propre shader [à vérifier]. La contribution de l'atmosphère le colore (facteur 1) ; l'accord entre les deux est **réglé à la main**.
- **Brouillard volumétrique.** Grille 3D collée à la caméra, **16 px × 64 tranches** par défaut dans le code, **8 × 128** et **4 × 128 avec 16 échantillons de supersampling sur historique manquant** aux niveaux élevés (configuration livrée ; éteint aux deux niveaux les plus bas). Distance par défaut du composant : **60 m**. Étapes : profondeur conservative, fonction de lumière directionnelle, initialisation des attributs (voxélisation des matières de brouillard et des particules), **diffusion** (lumière du soleil avec ombre, lumières locales injectées avec leurs ombres ; l'apport de la lumière ambiante n'a pas été lu), **mélange avec l'historique** (poids 0,9, jitter à chaque image), **intégration finale** le long de la profondeur. La grille est **recalculée chaque frame** (aucun saut lu). L'ombre du soleil y est lue dans les cascades ou les pages virtuelles.
- **Volumes locaux.** Sphères et boîtes ; culling par tuiles de 128 px (32 instances au plus par tuile) ; rendus soit dans le brouillard volumétrique (densité plafonnée à 0,01), soit dans la passe de brouillard de hauteur ; départ à 10 m.
- **Rayons de lumière.** Flou radial en espace écran depuis la source, à demi-résolution, trois passes de douze échantillons, avec filtrage temporel optionnel ; activé par défaut (configuration livrée : 0 aux deux niveaux bas). Ils sont faux quand la lumière est hors de l'écran, d'où la préférence du brouillard volumétrique.

### 4.8 Transparence, puis post-traitement

**Transparence.** Voir `renderer-shading-et-eclairage` § 4.5 pour les sept types de passe et l'éclairage. Ajouts de cette lecture :

1. **Tri** : par objet, jamais par pixel, selon trois règles à choisir par vue : distance du centre de la sphère englobante (défaut), profondeur projetée, ou projection sur un axe fixe ; plus une priorité par objet. Un tri **des triangles d'une instance** (activé au niveau du projet) évite le désordre interne.
2. **Transparence sans ordre par pixels** : un mélange de couches triées (4 par pixel par défaut, arrêt sous 5 % de transmittance), **éteinte au niveau du projet par défaut** (le réglage d'exécution existe mais ne sert que si le projet l'a activé).
3. **Résolution** : la translucidité séparée est à **100 %** de la résolution par défaut ; elle peut baisser (borne minimale, maximale, budget de temps réglables) et est **agrandie** par un passage qui conserve un masque de réactivité pour TSR.
4. **Placement** : la translucidité séparée est composée **après** la profondeur de champ ; une variante est composée **après le flou de mouvement**. Une variante « holdout » compose la couverture dans l'alpha.
5. **Réfraction** : une copie de la couleur de scène sert à la distorsion ; le flou de réfraction est éteint par défaut.
6. **Ce que la transparence perd** : elle n'écrit pas de profondeur de scène ni de vitesse par défaut (certains matériaux le demandent, voir `upscaling-temporel` § 4) ; elle est éclairée par la grille de lumières, mais les ombres des lumières locales y sont limitées : seule la lumière « forward » porte son ombre par pixel, le reste passe par le volume d'éclairage (24 à 64 cellules par côté selon le niveau d'effets, configuration livrée), donc grossier [à vérifier] ; elle ne voit **pas** les nuages sauf en mode plein ; ses reflets d'écran et son occlusion ambiante n'ont pas été lus.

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

- **Table de couleurs.** Une table 3D de 32 côtés (64 à la qualité cinéma, et une table interne de 64) combine balance des blancs (6 500 K, teinte 0), saturation, contraste, gain, courbe de film (pente 0,88, pied 0,55, épaule 0,26, noir 0, blanc 0,04), correction du bleu (0,6), extension de gamut (1), quantité de courbe (1) et jusqu'à **5 mélanges** de tables. Elle est calculée par une passe asynchrone et **recalculée seulement si un réglage change** (sauf variable de forçage). La courbe est un choix : filmique ou ACES standard. La sortie SDR vise sRGB pour la courbe filmique et BT.1886 pour ACES.
- **Exposition automatique.** Histogramme de luminance par défaut : percentiles de 10 % à 90 %, plage de −10 à 20 diaphragmes pour la plage étendue, ou de −8 à 4 en log2 de luminance pour l'ancienne [la plage étendue est annoncée « par défaut de l'app de référence » dans l'aide du réglage, mais la valeur du code est l'ancienne plage ; les modèles de projet peuvent la régler, à vérifier]. Vitesse de montée 3, de descente 1 ; la transition est linéaire puis exponentielle à 1,5 diaphragme de la cible ; biais 1,0 (valeur de code). Les bornes de luminance : 0,03 à 8 (ancienne plage) ou −10 à 20 diaphragmes (plage étendue). Un ISO de 100, un obturateur de 1/60 s et une ouverture entrent dans l'exposition physique.
- **Pré-exposition.** L'exposition de la frame précédente est **lue du GPU vers le CPU par un tampon de relecture** (nombre borné de tampons en attente), puis multipliée par la teinte et l'exposition locale pour **pré-exposer** l'éclairage (évite le dépassement des demi-flottants) **et tous les historiques temporels**. La valeur utilisée est donc en retard de plusieurs images sur la scène.
- **Exposition locale** (réglable) : contraste hautes lumières 1, ombres 1, détail 1, mélange du flou 0,6.
- **Bloom.** Intensité 0,675 ; taille 4 ; seuil −1 (désactivé) ; première gaussienne 0,3 ; niveau de qualité livré : 4 aux deux niveaux bas, 5 ensuite ; pourcentage d'écran du bloom 25 %, 35 %, 50 %, 50 %, 100 % selon le niveau (configuration livrée). La convolution FFT (noyau en image) est un mode à part.
- **Éclats** : intensité 1, seuil 8 ; qualité 0, 0, 2, 2, 3 selon le niveau.
- **Vignette** 0,4 ; **grain** 0 (séquence de 97 images quand il est actif) ; **franges** 0.
- **Flou de mouvement.** Quantité 0,5 (équivalent d'un obturateur de 180° [à vérifier]), longueur maximale 5 % de la largeur, **images par seconde cibles : 30**. La vitesse est multipliée par le rapport entre le temps d'une image à 30 Hz et la durée réelle de l'image : le flou garde la même longueur apparente quelle que soit la cadence. Les vitesses sont aplaties dans des tuiles de 16 px ; un balayage de voisinage (gather) sert jusqu'à trois tuiles, une dispersion (scatter) au-delà ou en cinématique en pause ; entrée à demi-résolution par défaut.
- **Profondeur de champ.** Désactivée par défaut (distance focale 0). Physique : ouverture 4, ouverture minimale 1,2, capteur 24,576 mm, lames du diaphragme réglables ; une collecte (anneaux de 3 à 5, résolution divisée par 2 ou 1 selon la qualité) plus une dispersion des points brillants (jusqu'à 4, 10 ou 25 % des pixels en sprites).
- **Grande plage dynamique.** Dix modes de périphérique de sortie : SDR sRGB, Rec.709, gamma explicite, PQ à **1 000 ou 2 000 nits**, scRGB à 1 000 ou 2 000 nits, trois modes linéaires (image d'archive, sans courbe, avec courbe). Sur Mac, la sortie HDR passe par le drapeau d'« étendue dynamique » de la couche de l'écran ; le changement de taille ou de format attend que le GPU soit inactif.

### 4.10 Flux « rien ne change » : ce qui coûte quand même

Scène, caméra, soleil et lumières immobiles, un seul vue, ombres classiques :

- **cascades du soleil** : redessinées (cache éteint par défaut) ;
- **spots et ponctuelles mobiles, immobiles eux aussi** : seules les primitives mobiles sont redessinées et recopiées ; la carte statique reste ;
- **création des ombres** : la boucle CPU par lumière s'exécute (le coût est dans les lumières, pas dans le changement) ;
- **ciel** : les deux tables de vue et de perspective aérienne sont recalculées ; la table lointaine aussi ; la capture temps réel, si elle est active, continue de tourner ;
- **nuages** : 1/16 des pixels par image, plus la carte d'ombre et l'occlusion du ciel ;
- **brouillard volumétrique** : grille entière, diffusion et intégration, chaque image ;
- **exposition** : histogramme et copie en retard chaque image ;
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

- **Lumière du ciel.** Source ambiante : cube capturé, harmoniques sphériques pour le diffus, cube filtré par rugosité pour le spéculaire. Un hémisphère inférieur noir par défaut. L'occlusion du ciel par les nuages (4.6) la module.
- **Occlusion ambiante.** Méthode **SSAO par défaut** (occlusion à l'écran) ou **GTAO** (2 angles, rayon d'extinction 2 m) ; intensité 0,5, rayon 200 unités. Elle assombrit la lumière indirecte ambiante, **pas** l'éclairage direct [à vérifier].
- **Reflets.** Reflets d'écran (qualité de code 3, mais le texte d'aide du réglage annonce 0 comme défaut ; lissage temporel de code 0, aide : 1 par défaut ; configuration livrée : 0 à 4 selon le niveau) ; sinon captures de reflets (cubes statiques, plans) [non lu].
- **Éclairage précalculé** (cartes de lumière, volumes d'irradiance cuits) : existe pour les lumières statiques ; **non lu** [à vérifier].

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
| sortie | exposition (valeur relue) | pré-exposition, historiques | par frame, en retard | lecture asynchrone |
| sortie | image encodée pour l'écran | présentation | par frame | SDR ou HDR |

Le contrat à offrir : un masque d'ombre par lumière lisible par l'éclairage, le brouillard et les translucides ; un ciel qui donne sa luminance à l'indirect ; une couleur de scène avant tonalité en grande plage ; une exposition connue **avant** l'éclairage de la frame.

## 6. Modèle d'exécution

- **Thread de rendu.** Création des ombres (boucle sur les lumières, tâches parallèles pour la collecte et le culling des primitives par ombre), tri des lumières, construction du graphe. L'ordre est celui d'une grande fonction, avec des options mutuellement exclusives (ombres précoces en rendu direct, ciel avant ou après les ombres).
- **GPU.** Profondeurs d'ombre (rendu parallèle activé par défaut pour les ombres de scène entière, non parallèle pour les autres), tables du ciel (calcul, asynchrone **éteint** par défaut), nuages (calcul asynchrone **éteint**), table de couleurs et bloom (asynchrone **activé** par défaut), exposition (calcul, relecture).
- **Points de synchronisation.** Lecture de l'exposition par le CPU ; les tables du ciel produites avant les ombres ; le brouillard volumétrique qui attend les ombres ; les historiques extraits en fin de frame.
- **Parallèle.** Pré-passe en recouvrement avec les tables du ciel ; table de couleurs, bloom et nuages en calcul asynchrone possible ; création des ombres en tâches.
- **Plusieurs vues** (écran partagé, captures de scène) : chaque vue refait ses tables de ciel, son brouillard, son exposition ; les ombres de scène entière sont **partagées** quand elles le peuvent (ponctuelles : la vue où la lumière est la plus grande à l'écran ; cascades : par vue).

## 7. Mémoire

- **Atlas d'ombre classique** : un atlas 2D dont le côté vaut au plus le plafond de qualité (4 096 texels au maximum livré) et des cubes de cinq tailles pour les ponctuelles. Profondeur 32 bits en général [à vérifier]. Allocation à chaque frame sauf conservation du cache (150 Mo).
- **Cache CSM** (si activé) : une carte par cascade et par lumière, plus une bitmap des sujets statiques par primitive de la scène.
- **Tables du ciel** : transmittance, diffusion, vue du ciel, perspective aérienne, ciel lointain : petites (de l'ordre de la centaine de Ko pour le volume de perspective aérienne, calcul d'ordre de grandeur), par vue pour la vue du ciel et la perspective aérienne.
- **Nuages** : tampon de reconstruction (demi-résolution) et de tracé, deux exemplaires (courant et précédent), plus carte d'ombre et occlusion du ciel (2 048 au plus chacune) et cible de profondeur.
- **Brouillard volumétrique** : grille 3D (largeur et hauteur de l'écran divisées par 16, 8 ou 4 ; 64 à 128 tranches), deux exemplaires pour l'historique [format des cellules à vérifier].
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
- **INV-9.** L'exposition de la frame N est connue du CPU avec plusieurs images de retard.
- **INV-10.** La table de couleurs n'est refaite que si un réglage ou la qualité a changé.

## 9. Cas limites et pièges

- **CL-1. Plus d'une lumière directionnelle.** Une seule porte les cascades (ou une seule est « forward » pour les translucides, le brouillard et l'eau) ; l'éditeur avertit, le jeu non (voir `renderer-shading-et-eclairage`).
- **CL-2. Cache de cascades annoncé actif.** L'aide du réglage dit « activé par défaut » ; le code l'éteint. Quiconque se fie à l'aide paie la redessin de chaque frame.
- **CL-3. Statique qui change.** Un seul ajout ou retrait de décor statique qui projette jette tout le cache d'une lumière, même s'il est loin de la zone éclairée.
- **CL-4. Ciel avant ombres.** La table de vue du ciel est produite avant que les ombres classiques de la frame ne soient rendues : l'ombre du soleil qu'elle échantillonne est celle de la frame précédente (absente à la toute première frame).
- **CL-5. Chaque cascade a la même taille.** La première tranche est très dense, la dernière très étirée ; l'exposant les rééquilibre mais ne change pas le nombre de texels.
- **CL-6. Tables de ciel par vue.** Un écran partagé ou une capture de scène triple le coût des tables, sans partage.
- **CL-7. Perspective aérienne limitée.** Au-delà de 96 km, ou pour des tranches de 6 km, un monde miniature ou un monde immense trahit la résolution du volume ; le début à 100 m laisse le proche sans voile.
- **CL-8. Brouillard et atmosphère se superposent.** Les deux voilent le lointain ; le facteur de contribution est à régler à la main, faute de quoi le lointain est compté deux fois.
- **CL-9. Nuages sur translucides.** Absents sauf en mode plein ; un translucide devant un nuage le montre à travers lui sans voile.
- **CL-10. Nuages rapides ou caméra qui tourne.** La reconstruction par historique laisse des traînées ; la coupure de désocclusion n'agit qu'au-delà de 5 km.
- **CL-11. Exposition en retard.** Un saut de lumière (entrée dans un tunnel) laisse plusieurs images à mauvaise pré-exposition ; l'adaptation est lissée pour le masquer.
- **CL-12. Aides de réglage fausses.** Plusieurs réglages disent l'inverse de leur valeur (cache des cascades, qualité et lissage des reflets d'écran, plage de luminance étendue) : lire la valeur qui prend effet, pas l'aide.
- **CL-13. Une plateforme sans ombres virtuelles.** Elle retombe sur les cascades classiques avec, en cumul, la boucle CPU par lumière et par primitive.
- **CL-14. Tonalité HDR figée à 1 000 ou 2 000 nits.** Un écran dont la crête est autre ne voit que l'un des deux préréglages.
- **CL-15. Flou de mouvement à 30 images par seconde cibles.** À 120 images par seconde la vitesse est multipliée par 4 : le flou paraît exagéré si l'on s'attend à un obturateur physique.
- **CL-16. Ombre des nuages au sol.** Un rayon de 150 km autour de la caméra rendu dans au plus 2 048 texels donne des texels de l'ordre de 150 m : l'ombre d'un nuage est floue et ne peut pas porter de détail fin sans réduire le rayon.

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
| Exposition | GPU : histogramme sur copies réduites ; copie vers CPU | chaque frame | pixels réduits |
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
| `IMG-F6` | Permutations de shaders par qualité, par type de lumière et par option | cinq niveaux de filtrage de la projection × directionnelle ou volume × sous-pixel ; options du ciel (lumière d'atmosphère double, ombre, nuages) en permutations | explosion de variantes, compilations tardives | D6 | moyenne |
| `IMG-F7` | Le ciel est limité à une atmosphère, une couche de nuages, deux lumières d'atmosphère | un seul composant de nuages et d'atmosphère par scène ; ni lune ni étoiles dans le système | un monde à plusieurs couches de nuages, une planète à deux soleils ou une nuit étoilée demandent des détours | hors liste | moyenne |
| `IMG-F8` | La perspective aérienne est un petit volume à tranches de 6 km | 32 × 32 × 16 sur 96 km, début à 100 m par défaut | bandes et manque de voile au proche ; réglage manuel pour un monde petit ou grand | hors liste | moyenne |
| `IMG-F9` | Atmosphère et brouillard de hauteur se superposent sans arbitre | deux voiles calculés séparément, un facteur de contribution manuel | lointain compté deux fois, ou raccord visible | hors liste | moyenne |
| `IMG-F10` | La transparence est triée par objet et éclairée au rabais | tri par centre de sphère, sans tri par pixel par défaut ; volume d'éclairage de basse résolution ; pas de profondeur ni de vitesse par défaut | surfaces qui se croisent mal triées ; ombres grossières ; fantômes avec le temporel | hors liste | moyenne |
| `IMG-F11` | Le nombre de lumières à ombre n'est pas plafonné | aucun budget global de lumières à ombre ; plafond de mémoire de cache et budget de mises à jour désactivé (illimité) | coût GPU et mémoire imprévisibles à mesure que les lumières augmentent | hors liste | haute |
| `IMG-F12` | L'exposition arrive du GPU avec un retard de plusieurs images | relecture asynchrone vers le CPU, appliquée comme pré-exposition à tous les historiques | saut ou pompage d'exposition ; incohérence entre pré-exposition et exposition finale | hors liste | moyenne |
| `IMG-F13` | Le flou de mouvement n'est pas un obturateur | vitesse remise à l'échelle sur un temps d'image cible de 30 Hz ; amplitude 0,5, maximum 5 % | flou indépendant de la cadence, éloigné de la physique d'une caméra | hors liste | basse |
| `IMG-F14` | Les crêtes d'écran HDR sont figées à deux valeurs | préréglages à 1 000 et 2 000 nits dans un choix entier de périphérique | écran de crête différente mal adapté ; interface au blanc de l'image | hors liste | moyenne |
| `IMG-F15` | Des textes d'aide de réglage disent l'inverse du code | cache des cascades, qualité et lissage des reflets d'écran, plage de luminance étendue | réglages mal compris, mesure faussée | hors liste | basse |
| `IMG-F16` | Les ombres douces classiques sont un flou uniforme | filtrage par noyau fixe, ajusté par tranche ; pénombre physique par distance à la source seulement dans les chemins virtuel et par champ de distance | pénombre qui dépend de la résolution, pas de la source | hors liste | moyenne |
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
- **L'exposition relue au CPU** avec retard, pour des raisons de compatibilité avec les anciens chemins.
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
- **EX-10.** La perspective aérienne suit la caméra (profondeur et tranches adaptées à la taille du monde) et s'accorde avec le brouillard de hauteur : un seul arbitre du voile lointain.
- **EX-11.** Les nuages ont des **valeurs de qualité par niveau de rendu** (résolution du tracé, pas, couches), un historique rejeté quand la vitesse apparente est trop grande, une ombre au sol, et plusieurs couches possibles.
- **EX-12.** Le brouillard volumétrique reçoit les ombres et les lumières locales, réutilise son historique, et n'est pas recalculé quand rien ne change ; les rayons de lumière viennent de lui.
- **EX-13.** La transparence offre un **ordre indépendant des objets** (ou un repli prêt) activé d'office, sans coût quand rien n'est transparent ; elle écrit un masque de réactivité et un vecteur de mouvement pour l'agrandisseur.
- **EX-14.** Les ombres et le brouillard sont lisibles par les translucides à pleine qualité, pas par un volume grossier seul.
- **EX-15.** L'exposition est calculée **sur le GPU**, sans retard visible : l'éclairage de la frame est pré-exposé avec une valeur connue sans relecture CPU bloquante ; un banc de saut de lumière mesure le pompage.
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

**Lu en profondeur.** La création des ombres de scène entière et des cascades (boucle par lumière, résolutions, fondus, répartition, cache et ses invalidations), la loi de découpe des cascades, les défauts de la lumière directionnelle et de la lumière en général, le choix entre ombres virtuelles et classiques, les paramètres du ciel et ses tables (tailles, nombre d'échantillons, conditions de recalcul), la capture temps réel du ciel (découpage), les paramètres et les modes de la cible volumétrique des nuages, les réglages de brouillard, la séquence de post-traitement, les valeurs par défaut des réglages d'image, la logique de pré-exposition et de relecture, le calcul de l'échelle de temps du flou de mouvement, la sortie HDR sur Mac, les niveaux de qualité livrés pour les ombres, le brouillard et le post-traitement.

**Lu en surface ou non lu :**
- les formules : projection, filtrage, biais, tonalité, diffusion du ciel, marche des nuages, algorithme de l'exposition locale, noyau de bloom par FFT, profondeur de champ par diaphragme ; les ombres des translucides (encodage des deux surfaces), les capsules, les ombres par champ de distance (seulement les distances) ;
- les ombres de lumières rectangulaires, les cheveux, l'eau à couche unique, le rendu stéréo ;
- la période et les conditions exactes de capture de la lumière du ciel, et si un seuil existe [à vérifier] ;
- les matières de ciel (étoiles, lune, nuages de fond) et les textures de départ des nuages ;
- l'éclairage précalculé (cartes de lumière, volumes d'irradiance), les captures de reflets, les plans de réflexion, le SSGI : non lus ;
- la météo (pluie, neige, surfaces mouillées) : l'app de référence la porte hors de ces systèmes (particules, matières), non lue ici ;
- ACES version 2, tonalité détaillée, le chemin mobile ;
- ce que voit le joueur à un changement de méthode d'ombre : aucun lancement de l'app de référence (DEC-068) n'a été fait ;
- des points de détail restés en surface, marqués `[à vérifier]` à l'endroit où ils sont cités : ce qui incrémente la version de l'état de l'atmosphère et le détail exact des deux tables à longue durée de vie (§ 4.5.1) ; le point du calcul où la teinte du soleil par la transmittance passe d'une valeur par vue à une option par pixel (§ 4.5.3) ; si un seul composant de nuages par scène est une limite dure ou un choix de configuration (§ 4.6.1) ; si le brouillard de hauteur traite les translucides dans une passe à part ou dans leur propre matière (§ 4.7) ; la résolution exacte, en texels par lumière, du volume d'éclairage grossier qui remplace l'ombre par pixel pour la transparence (§ 4.8.6) ; si la plage de luminance étendue de l'exposition automatique peut être choisie par un modèle de projet (§ 4.9) ; si la quantité de flou de mouvement correspond à un angle d'obturateur précis (§ 4.9) ; si l'occlusion ambiante assombrit aussi l'éclairage direct ou seulement l'indirect (§ 4.12) ; la profondeur de bits des atlas d'ombre classique et le format des cellules de la grille de brouillard volumétrique (§ 7).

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
| Résolution et échantillons des tables du ciel | réglage | console | oui | valeurs en code |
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
| Lire l'exposition mesurée | lecture | console, visualisation | partiel | en retard |
| Capturer l'image avant et après la chaîne finale | action | visualisation de tampon, capture d'écran | partiel | pas d'API de rendu distante lue |
| Passes de visualisation (HDR, exposition locale, mouvement, atmosphère, brouillard local) | lecture | console, éditeur | partiel | surtout via l'interface |

Valeurs figées dans le code, qu'aucun réglage ne change : la bordure de 4 texels de chaque côté des cartes d'ombre, les cinq tailles de cubes d'ombre, les crêtes HDR à 1 000 et 2 000 nits, le nombre de tranches de temps de la capture du ciel (12), le nombre de mélanges de tables de couleurs (5), le facteur de réduction du masque d'ombre de contact (2), la taille de tuile du flou de mouvement (16 px) et le nombre d'échantillons des rayons de lumière (réglage en lecture seule).
